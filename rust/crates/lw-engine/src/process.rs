use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};

/// A command that never flashes a console window.
///
/// The desktop app has no console, so on Windows every console program it
/// starts (curl, tar, reg, the engines) would open its own for a moment.
pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Resolve a bare program name through PATH (and PATHEXT on Windows), or
/// accept an explicit path as-is. `Command::new("ffmpeg")` would work on its
/// own, but we check existence first to return a clear error.
fn resolve_program(bin: &Path) -> Option<PathBuf> {
    let explicit = bin.components().count() > 1 || bin.is_absolute();
    if explicit {
        return bin.is_file().then(|| bin.to_path_buf());
    }
    let candidates = |dir: &Path| {
        let base = dir.join(bin);
        #[allow(unused_mut)]
        let mut out = vec![base.clone()];
        #[cfg(windows)]
        for ext in ["exe", "cmd", "bat"] {
            out.push(base.with_extension(ext));
        }
        out
    };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| candidates(&dir))
        .find(|candidate| candidate.is_file())
}

#[derive(Clone, Debug, Default)]
pub struct CommandOutput {
    /// `None` when the child was killed by a signal.
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        !self.timed_out && self.status == Some(0)
    }

    /// Short error text for an HTTP 503 body.
    pub fn error_detail(&self) -> String {
        if self.timed_out {
            return "engine timed out".to_string();
        }
        let reason = match self.status {
            Some(code) => format!("exit {code}"),
            None => "killed by a signal".to_string(),
        };
        let tail: String = self
            .stderr
            .lines()
            .chain(self.stdout.lines())
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        if tail.is_empty() {
            reason
        } else {
            format!("{reason}: {tail}")
        }
    }
}

/// Run `bin` with `args`, capturing stdout/stderr and enforcing a timeout.
pub async fn run(
    bin: &Path,
    args: &[String],
    env: &[(String, String)],
    timeout: Duration,
) -> Result<CommandOutput> {
    run_watched(bin, args, env, timeout, |_| {}).await
}

/// Like [`run`]; `watch` gets everything printed to stdout so far, each time
/// more of it arrives.
///
/// The child is killed on timeout. Environment variables are added to (not
/// replacing) the inherited environment.
pub async fn run_watched(
    bin: &Path,
    args: &[String],
    env: &[(String, String)],
    timeout: Duration,
    watch: impl FnMut(&[u8]),
) -> Result<CommandOutput> {
    let program = resolve_program(bin)
        .ok_or_else(|| anyhow::anyhow!("engine binary not found: {}", bin.display()))?;
    let mut command = Command::from(quiet(&program));
    // Nothing to read: an engine that asks for more input must end instead of
    // waiting for a keyboard that a windowed app does not have.
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    for (key, value) in env {
        command.env(key, value);
    }
    let child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .with_context(|| format!("could not start {}", program.display()))?;
    collect(child, timeout, watch)
        .await
        .with_context(|| format!("could not read {}", program.display()))
}

/// Wait for the child and read what it prints. When the time runs out the
/// child is killed, and what it printed until then is kept: an hour of
/// transcription must not be lost with it.
async fn collect(
    mut child: Child,
    timeout: Duration,
    watch: impl FnMut(&[u8]),
) -> std::io::Result<CommandOutput> {
    let (out_pipe, err_pipe) = (child.stdout.take(), child.stderr.take());
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let ended = tokio::time::timeout(timeout, async {
        let (out, err, status) = tokio::join!(
            read_all(out_pipe, &mut stdout, watch),
            read_all(err_pipe, &mut stderr, |_| {}),
            child.wait()
        );
        out?;
        err?;
        status
    })
    .await;
    let timed_out = ended.is_err();
    let status = match ended {
        Ok(status) => status?.code(),
        Err(_) => {
            let _ = child.kill().await;
            None
        }
    };
    Ok(CommandOutput {
        status,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        timed_out,
    })
}

async fn read_all(
    pipe: Option<impl AsyncRead + Unpin>,
    into: &mut Vec<u8>,
    mut watch: impl FnMut(&[u8]),
) -> std::io::Result<()> {
    if let Some(mut pipe) = pipe {
        while pipe.read_buf(into).await? > 0 {
            watch(into);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reports_a_missing_binary() {
        let err = run(
            Path::new("definitely-not-here"),
            &[],
            &[],
            Duration::from_secs(1),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("not found"));
    }

    #[tokio::test]
    async fn keeps_what_was_printed_before_the_time_ran_out() {
        #[cfg(windows)]
        let (shell, flag, script) = ("cmd", "/C", "echo heard& ping -n 8 127.0.0.1 >NUL 2>&1");
        #[cfg(not(windows))]
        let (shell, flag, script) = ("sh", "-c", "echo heard; exec sleep 8");
        let mut seen = String::new();
        let out = run_watched(
            Path::new(shell),
            &[flag.to_string(), script.to_string()],
            &[],
            Duration::from_secs(3),
            |printed| seen = String::from_utf8_lossy(printed).into_owned(),
        )
        .await
        .unwrap();
        assert_eq!(seen.trim(), "heard");
        assert!(out.timed_out && !out.success());
        assert_eq!(out.stdout.trim(), "heard");
        assert_eq!(out.error_detail(), "engine timed out");
    }
}
