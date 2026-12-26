//! Downloads from the internet.
//!
//! Everything goes through the `curl` that ships with Windows 10+, macOS and
//! nearly every Linux desktop, so the server needs no TLS library of its own.
//!
//! Security assumptions: an address can come from an API caller, so it must
//! never make this PC talk to itself or to the home network (SSRF). Every hop
//! of a redirect is checked separately: the name is resolved here, all its
//! addresses must be public, and curl is pinned to exactly those addresses, so
//! a second DNS answer cannot change the target. With a proxy configured in
//! the environment, the proxy decides where the connection goes.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use tokio::io::AsyncWriteExt;

const MAX_HOPS: usize = 8;
const USER_AGENT: &str = concat!("lenswright/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub https: bool,
}

/// Whether an address belongs to the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || a == 10
        || a == 127
        || a >= 224 // multicast, reserved, broadcast
        || (a == 100 && (64..128).contains(&b)) // carrier-grade NAT
        || (a == 169 && b == 254)
        || (a == 172 && (16..32).contains(&b))
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113))
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let embedded = |hi: u16, lo: u16| {
        let ([a, b], [c, d]) = (hi.to_be_bytes(), lo.to_be_bytes());
        is_public_v4(Ipv4Addr::new(a, b, c, d))
    };
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    match s {
        [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] => embedded(hi, lo), // NAT64
        [0x2002, hi, lo, ..] => embedded(hi, lo),               // 6to4
        [0x2001, 0xdb8, ..] => false,                           // documentation
        // Only 2000::/3 is assigned to the public internet.
        _ => (s[0] & 0xe000) == 0x2000,
    }
}

/// Split an address and refuse local names and literals. The name is resolved
/// and checked again right before every connection.
pub fn parse_url(url: &str) -> Result<Target, String> {
    if url.chars().any(|c| c.is_control() || c == ' ' || c == '\\') {
        return Err("The address contains characters that are not allowed.".into());
    }
    let (https, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Err("The address must start with https:// or http://.".into());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("The address must not contain a user name or password.".into());
    }
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (host, rest) = v6.split_once(']').ok_or("The address is not valid.")?;
        (host, rest.strip_prefix(':'))
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let port = match port {
        None | Some("") => {
            if https {
                443
            } else {
                80
            }
        }
        Some(text) => text.parse().map_err(|_| "The address has a wrong port.")?,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err("The address has no server name.".into());
    }
    let local = |host: &str| {
        format!("Downloads from this PC or the home network are not allowed ({host}).")
    };
    if host == "localhost"
        || [
            ".localhost",
            ".local",
            ".internal",
            ".lan",
            ".home",
            ".home.arpa",
        ]
        .iter()
        .any(|end| host.ends_with(end))
    {
        return Err(local(&host));
    }
    match host.parse::<IpAddr>() {
        Ok(ip) if !is_public(ip) => return Err(local(&host)),
        Ok(_) => {}
        // 2130706433, 0x7f000001 and 127.1 are other spellings of 127.0.0.1.
        Err(_) => {
            let last = host.rsplit('.').next().unwrap_or("");
            let number = last.bytes().all(|b| b.is_ascii_digit())
                || last
                    .strip_prefix("0x")
                    .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()));
            if number || host.contains(':') {
                return Err("The address is not valid.".into());
            }
        }
    }
    Ok(Target { host, port, https })
}

/// Resolve the name and require every address to be public.
async fn resolve(target: &Target) -> Result<Vec<IpAddr>, String> {
    let found: Vec<IpAddr> = tokio::net::lookup_host((target.host.as_str(), target.port))
        .await
        .map_err(|_| {
            format!(
                "Cannot find {}. Check the internet connection.",
                target.host
            )
        })?
        .map(|address| address.ip())
        .collect();
    if found.is_empty() {
        return Err(format!("{} has no address.", target.host));
    }
    if found.iter().any(|ip| !is_public(*ip)) {
        return Err(format!(
            "{} points to this PC or the home network; the download was refused.",
            target.host
        ));
    }
    Ok(found)
}

#[derive(Debug, Clone, Default)]
pub struct Options<'a> {
    /// Refuse plain http on every hop.
    pub https_only: bool,
    /// Sent to huggingface.co only, never to the servers it redirects to.
    pub hf_token: Option<&'a str>,
    /// Upper limit for the answer in bytes.
    pub max_bytes: Option<u64>,
}

fn token_for<'a>(target: &Target, options: &Options<'a>) -> Option<&'a str> {
    options
        .hf_token
        .filter(|t| target.https && target.host == "huggingface.co" && !t.is_empty())
        // It is written into a curl config line.
        .filter(|t| {
            t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
}

/// One request to one checked server, without following redirects.
async fn hop(
    url: &str,
    options: &Options<'_>,
    extra: &[&str],
    output: Option<&Path>,
    cancel: Option<&AtomicBool>,
) -> Result<Answer, String> {
    let target = parse_url(url)?;
    if options.https_only && !target.https {
        return Err("Only https:// addresses are allowed here.".into());
    }
    let addresses = resolve(&target)
        .await?
        .iter()
        .map(|ip| match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        })
        .collect::<Vec<_>>()
        .join(",");
    let mut command = tokio::process::Command::from(lw_engine::quiet("curl"));
    command
        .args(["-q", "-sS", "--proto", "=http,https", "--max-redirs", "0"])
        .args(["--connect-timeout", "20", "-A", USER_AGENT])
        .arg("--resolve")
        .arg(format!("{}:{}:{addresses}", target.host, target.port))
        // The answer code and the next address, after any body.
        .args(["-w", "\n%{http_code} %{redirect_url}"])
        .args(extra);
    if let Some(limit) = options.max_bytes {
        command.args(["--max-filesize", &limit.to_string()]);
    }
    if let Some(path) = output {
        command.arg("-o").arg(path);
    }
    let token = token_for(&target, options);
    if token.is_some() {
        // Through stdin: arguments are visible to every program on this PC.
        command.args(["-K", "-"]);
    }
    let mut child = command
        .arg("--url")
        .arg(url)
        .stdin(if token.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("The program curl is missing: {e}"))?;
    if let (Some(token), Some(mut stdin)) = (token, child.stdin.take()) {
        let line = format!("header = \"Authorization: Bearer {token}\"\n");
        let _ = stdin.write_all(line.as_bytes()).await;
    }
    let work = child.wait_with_output();
    tokio::pin!(work);
    let done = loop {
        tokio::select! {
            done = &mut work => break done.map_err(|e| e.to_string())?,
            _ = tokio::time::sleep(Duration::from_millis(200)) => {
                if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                    return Err(CANCELLED.into());
                }
            }
        }
    };
    if !done.status.success() {
        let reason = String::from_utf8_lossy(&done.stderr).trim().to_string();
        return Err(format!("The download failed. {reason}"));
    }
    let end = done.stdout.iter().rposition(|b| *b == b'\n').unwrap_or(0);
    let line = String::from_utf8_lossy(&done.stdout[end..])
        .trim()
        .to_string();
    let (code, next) = line.split_once(' ').unwrap_or((&line, ""));
    Ok(Answer {
        code: code.parse().unwrap_or(0),
        next: next.trim().to_string(),
        body: done.stdout[..end].to_vec(),
        host: target.host,
    })
}

pub const CANCELLED: &str = "cancelled";

struct Answer {
    code: u16,
    next: String,
    body: Vec<u8>,
    host: String,
}

impl Answer {
    fn redirect(&self) -> bool {
        (300..400).contains(&self.code) && !self.next.is_empty()
    }

    fn check(&self) -> Result<(), String> {
        match self.code {
            200..=299 => Ok(()),
            401 | 403 => Err(format!(
                "{} refused access ({}). A gated Hugging Face model needs a token in Settings and an accepted licence.",
                self.host, self.code
            )),
            404 => Err(format!("{} does not have this file (404).", self.host)),
            429 => Err(format!("{} asks to slow down (429). Try again later.", self.host)),
            code => Err(format!("{} answered with error {code}.", self.host)),
        }
    }
}

/// Download a small answer into memory.
pub async fn get(url: &str, options: &Options<'_>) -> Result<Vec<u8>, String> {
    let mut url = url.to_string();
    for _ in 0..MAX_HOPS {
        let answer = hop(&url, options, &["--max-time", "40"], None, None).await?;
        if answer.redirect() {
            url = answer.next;
            continue;
        }
        answer.check()?;
        return Ok(answer.body);
    }
    Err("The server redirects too many times.".into())
}

pub async fn get_json(url: &str, options: &Options<'_>) -> Result<Value, String> {
    serde_json::from_slice(&get(url, options).await?)
        .map_err(|_| "The server returned an unexpected answer.".to_string())
}

/// Follow redirects with header-only requests. Returns the final address and
/// the size when the server tells it.
pub async fn locate(url: &str, options: &Options<'_>) -> Result<(String, Option<u64>), String> {
    let mut url = url.to_string();
    for _ in 0..MAX_HOPS {
        let answer = hop(&url, options, &["-I", "--max-time", "40"], None, None).await?;
        if answer.redirect() {
            url = answer.next;
            continue;
        }
        // Signed storage links often refuse header-only requests; the real
        // download reports the error if there is one.
        let size = (200..300).contains(&answer.code).then(|| {
            String::from_utf8_lossy(&answer.body)
                .lines()
                .filter_map(|line| line.split_once(':'))
                .filter(|(key, _)| key.trim().eq_ignore_ascii_case("content-length"))
                .filter_map(|(_, value)| value.trim().parse().ok())
                .next_back()
        });
        return Ok((url, size.flatten()));
    }
    Err("The server redirects too many times.".into())
}

/// Download into a file. An existing part of the file is continued.
pub async fn download(
    url: &str,
    file: &Path,
    options: &Options<'_>,
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    let (mut url, _) = locate(url, options).await?;
    let extra = ["--retry", "5", "--speed-limit", "1", "--speed-time", "120"];
    for _ in 0..MAX_HOPS {
        let have = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        let mut args = extra.to_vec();
        if have > 0 {
            args.extend(["-C", "-"]);
        }
        let answer = match hop(&url, options, &args, Some(file), cancel).await {
            // The server cannot continue a download: start over.
            Err(error) if have > 0 && error.contains("range") => {
                let _ = std::fs::remove_file(file);
                continue;
            }
            other => other?,
        };
        // 416: the file on disk is already complete (or not from this server).
        if answer.redirect() || (answer.code == 416 && have > 0) {
            let _ = std::fs::remove_file(file);
            if answer.redirect() {
                url = answer.next;
            }
            continue;
        }
        if let Err(error) = answer.check() {
            let _ = std::fs::remove_file(file);
            return Err(error);
        }
        return Ok(());
    }
    Err("The server redirects too many times.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_targets_are_refused_in_every_spelling() {
        for bad in [
            "http://127.0.0.1:8101/v1/settings",
            "http://127.1/x",
            "http://2130706433/x",
            "http://0x7f000001/x",
            "http://0177.0.0.1/x",
            "http://10.0.0.5/model.gguf",
            "http://192.168.1.10/x.gguf",
            "http://172.20.0.1/x.gguf",
            "http://100.64.0.1/x.gguf",
            "http://169.254.169.254/latest/meta-data/",
            "http://localhost:9000/x",
            "http://LOCALHOST./x",
            "http://router.lan/x",
            "http://[::1]:8101/x",
            "http://[::ffff:127.0.0.1]/x",
            "http://[::ffff:7f00:1]/x",
            "http://[64:ff9b::7f00:1]/x",
            "http://[fe80::1]/x",
            "http://[fd00::1]/x",
            "http://0.0.0.0/x",
            "http://evil@localhost/x",
            "https://user:pass@example.com/x",
            "https://example.com\\@127.0.0.1/x",
            "https://example.com/a b",
            "ftp://example.com/x.gguf",
            "file:///C:/Windows/win.ini",
            "https://",
        ] {
            assert!(parse_url(bad).is_err(), "should reject {bad}");
        }
        for good in [
            "https://huggingface.co/org/model/resolve/main/model.gguf",
            "http://example.com/x.gguf",
            "https://1.1.1.1/x.gguf",
            "https://[2606:4700:4700::1111]:8443/x",
        ] {
            assert!(parse_url(good).is_ok(), "should accept {good}");
        }
    }

    #[tokio::test]
    async fn a_name_that_resolves_to_this_pc_is_refused() {
        let target = Target {
            host: "localhost".into(),
            port: 80,
            https: false,
        };
        assert!(resolve(&target).await.unwrap_err().contains("this PC"));
    }

    #[test]
    fn the_token_goes_to_hugging_face_only() {
        let options = Options {
            hf_token: Some("hf_example"),
            ..Options::default()
        };
        let sent = |url: &str| token_for(&parse_url(url).unwrap(), &options).is_some();
        assert!(sent("https://huggingface.co/a/b"));
        assert!(!sent("http://huggingface.co/a/b"));
        assert!(!sent("https://huggingface.co.example.com/a"));
        assert!(!sent("https://cdn-lfs.huggingface.co/a"));
        let broken = Options {
            hf_token: Some("a\"\nurl = \"file:///x"),
            ..Options::default()
        };
        assert!(token_for(&parse_url("https://huggingface.co/a").unwrap(), &broken).is_none());
    }
}
