//! Updates from GitHub releases.
//!
//! Nothing is downloaded by itself: checking and installing are separate,
//! explicit calls. How a copy is updated depends on how it was installed:
//!
//! * Windows installer: the new installer is downloaded and started,
//! * unpacked archive (Windows, Linux): the program files are replaced,
//! * macOS: the app is swapped for the new one,
//! * source checkout: fast-forward of the tracked branch.
//!
//! Security: HTTPS only, one fixed repository, and every file must match the
//! SHA-256 published next to it. The checksum protects against damaged and
//! swapped downloads; it lives in the same release, so it does not protect
//! against a stolen GitHub account. The route needs the API token on the
//! network and refuses other web sites (see `auth` and `origin`).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::net;

pub const REPOSITORY: &str = "DracieVajko/lenswright-pc";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const TAG_PREFIX: &str = "pc-v";
const MAX_BYTES: u64 = 400 * 1024 * 1024;

pub fn releases_page() -> String {
    format!("https://github.com/{REPOSITORY}/releases/latest")
}

/// How this copy was installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    /// Windows installer; Settings > Apps knows about it.
    Setup,
    /// Unpacked archive; the folder holds nothing but the program.
    Portable(PathBuf),
    /// A macOS app bundle.
    MacApp(PathBuf),
    /// Built from a source checkout.
    Source(PathBuf),
    /// Anything else, for example a package made by someone else.
    Unknown,
}

impl Install {
    fn id(&self) -> &'static str {
        match self {
            Install::Setup => "setup",
            Install::Portable(_) => "portable",
            Install::MacApp(_) => "macos",
            Install::Source(_) => "source",
            Install::Unknown => "unknown",
        }
    }
}

/// Decide by what lies around the running program. The current folder is
/// never used: it can be anybody's git repository.
pub fn install_of(exe: &Path) -> Install {
    let is_checkout = |dir: &Path| {
        dir.join(".git").exists() && dir.join("rust/crates/lw-server/Cargo.toml").is_file()
    };
    if let Some(root) = std::env::var_os("LW_REPO_DIR").map(PathBuf::from) {
        if is_checkout(&root) {
            return Install::Source(root);
        }
    }
    if let Some(root) = exe.ancestors().skip(1).find(|dir| is_checkout(dir)) {
        return Install::Source(root.to_path_buf());
    }
    let Some(dir) = exe.parent() else {
        return Install::Unknown;
    };
    if let Some(app) = exe
        .ancestors()
        .find(|a| a.extension().is_some_and(|ext| ext == "app"))
    {
        return Install::MacApp(app.to_path_buf());
    }
    if dir.join("unins000.exe").is_file() {
        return Install::Setup;
    }
    // README.txt is part of every archive and only of archives.
    if dir.join("README.txt").is_file() && dir.join("LICENSE").is_file() {
        return Install::Portable(dir.to_path_buf());
    }
    Install::Unknown
}

fn this_install() -> Install {
    std::env::current_exe()
        .map(|exe| install_of(&exe))
        .unwrap_or(Install::Unknown)
}

/// Name of the release file for this computer.
pub fn asset_name(version: &str, install: &Install) -> String {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let end = if cfg!(windows) {
        match install {
            Install::Portable(_) => "windows-x64-portable.zip".to_string(),
            _ => "windows-x64-setup.exe".to_string(),
        }
    } else if cfg!(target_os = "macos") {
        format!("macos-{arch}.zip")
    } else {
        format!("linux-{arch}.tar.gz")
    };
    format!("Lenswright-{version}-{end}")
}

/// Three numbers, so `0.10.0` is newer than `0.9.9`. `None` for anything else
/// (for example a pre-release), which is then never offered.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((numbers(candidate), numbers(current)), (Some(a), Some(b)) if a > b)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub file: String,
    pub file_url: String,
    pub checksum_url: String,
    pub size: u64,
}

/// Read GitHub's "latest release" answer for this computer.
pub fn parse_release(value: &Value, install: &Install) -> Result<Release, String> {
    let version = value["tag_name"]
        .as_str()
        .and_then(|tag| tag.strip_prefix(TAG_PREFIX))
        .filter(|version| numbers(version).is_some())
        .ok_or("GitHub returned an unexpected answer.")?
        .to_string();
    let file = asset_name(&version, install);
    // Only links into this repository, whatever the answer says.
    let prefix =
        format!("https://github.com/{REPOSITORY}/releases/download/{TAG_PREFIX}{version}/");
    let find = |name: &str| {
        value["assets"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|asset| {
                asset["name"] == name
                    && asset["browser_download_url"] == format!("{prefix}{name}").as_str()
            })
            .cloned()
            .unwrap_or(Value::Null)
    };
    let (asset, checksum) = (find(&file), find(&format!("{file}.sha256")));
    let url = |asset: &Value| {
        asset["browser_download_url"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    Ok(Release {
        notes: value["body"].as_str().unwrap_or("").to_string(),
        file_url: url(&asset),
        checksum_url: url(&checksum),
        size: asset["size"].as_u64().unwrap_or(0),
        file,
        version,
    })
}

async fn latest(install: &Install) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let options = net::Options {
        https_only: true,
        max_bytes: Some(4 * 1024 * 1024),
        ..Default::default()
    };
    let answer = net::get_json(&url, &options).await;
    #[cfg(test)]
    let answer = match answer {
        Err(text) if text.contains("(403)") || text.contains("(429)") => {
            prepared_release().ok_or(text)
        }
        other => other,
    };
    parse_release(&answer?, install)
}

/// Tests on GitHub's shared machines: the release description fetched by the
/// workflow, for the times when anonymous questions are over the limit.
#[cfg(test)]
fn prepared_release() -> Option<Value> {
    let path = std::env::var_os("UPDATE_TEST_RELEASE")?;
    println!("GitHub's limit is used up; the prepared release description is used");
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Why this copy cannot install a release by itself, or `None` when it can.
fn blocked(install: &Install, is_service: bool, release: &Release) -> Option<String> {
    if release.file_url.is_empty() || release.checksum_url.is_empty() {
        return Some("This release has no verified download for your system.".into());
    }
    if is_service {
        return Some(
            "This server runs as a background service. Update from the Lenswright window or with the new installer."
                .into(),
        );
    }
    match install {
        Install::Setup => None,
        Install::Portable(dir) => (!writable(dir)).then(|| {
            format!(
                "Lenswright may not write to {}. Download the new version and replace the folder.",
                dir.display()
            )
        }),
        Install::MacApp(app) => {
            // macOS runs an app that was never moved out of the download from
            // a read-only copy, which cannot be replaced.
            let copy = app
                .components()
                .any(|part| part.as_os_str() == "AppTranslocation");
            let fixed = copy || !app.parent().is_some_and(writable);
            fixed.then(|| {
                "Move Lenswright to the Applications folder first, then it can update itself."
                    .into()
            })
        }
        Install::Source(_) => None,
        Install::Unknown => Some("Download the new version from the release page.".into()),
    }
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".write-test-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Look for a newer version. Never fails: a problem is in `error`.
pub async fn check(is_service: bool) -> Value {
    let install = this_install();
    let base = |extra: Value| {
        let mut value = json!({
            "install": install.id(),
            "current_version": VERSION,
            "page": releases_page(),
            "git": matches!(install, Install::Source(_)),
            "update_available": false,
            "can_install": false,
            "commits_behind": 0,
            "commits_ahead": 0,
            "changelog": [],
        });
        if let (Some(all), Some(new)) = (value.as_object_mut(), extra.as_object()) {
            all.extend(new.clone());
        }
        value
    };
    if let Install::Source(root) = install.clone() {
        let result = tokio::task::spawn_blocking(move || git::check(&root)).await;
        return base(result.unwrap_or_else(|e| json!({"error": e.to_string()})));
    }
    match latest(&install).await {
        Err(error) => base(json!({ "error": error })),
        Ok(release) => {
            let blocked = blocked(&install, is_service, &release);
            base(json!({
                "latest_version": release.version,
                "update_available": is_newer(&release.version, VERSION),
                "can_install": blocked.is_none(),
                "reason": blocked,
                "notes": release.notes,
                "file": release.file,
                "size_bytes": release.size,
            }))
        }
    }
}

/// Install the newest version. Returns success and what to tell the user.
pub async fn apply(data_dir: &Path, is_service: bool) -> (bool, Value) {
    static RUNNING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Ok(_running) = RUNNING.try_lock() else {
        return (
            false,
            json!({"success": false, "message": "An update is already running."}),
        );
    };
    let install = this_install();
    if let Install::Source(root) = install {
        return tokio::task::spawn_blocking(move || git::apply(&root))
            .await
            .unwrap_or_else(|e| (false, json!({"success": false, "message": e.to_string()})));
    }
    match apply_release(&install, data_dir, is_service, VERSION).await {
        Ok(value) => (true, value),
        Err(message) => (
            false,
            json!({"success": false, "message": message, "page": releases_page()}),
        ),
    }
}

async fn apply_release(
    install: &Install,
    data_dir: &Path,
    is_service: bool,
    current: &str,
) -> Result<Value, String> {
    let release = latest(install).await?;
    if !is_newer(&release.version, current) {
        return Ok(json!({
            "success": true, "restart_required": false,
            "message": format!("Lenswright {current} is the newest version."),
        }));
    }
    if let Some(reason) = blocked(install, is_service, &release) {
        return Err(reason);
    }
    // A fresh folder every time: nothing left from before can be mistaken for
    // the download.
    let work = data_dir.join("updates");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("cannot write the update: {e}"))?;
    let file = work.join(&release.file);
    let options = net::Options {
        https_only: true,
        max_bytes: Some(MAX_BYTES),
        ..Default::default()
    };
    net::download(&release.file_url, &file, &options, None).await?;
    let checksum = net::get(&release.checksum_url, &options).await?;
    let checksum = String::from_utf8_lossy(&checksum).into_owned();
    let (install, version) = (install.clone(), release.version.clone());
    tokio::task::spawn_blocking(move || install_file(&install, &file, &checksum, &work, &version))
        .await
        .map_err(|e| e.to_string())?
}

fn install_file(
    install: &Install,
    file: &Path,
    checksum: &str,
    work: &Path,
    version: &str,
) -> Result<Value, String> {
    // On Windows the open file cannot be changed or replaced by another
    // program between the check and the start.
    let _locked = verify(file, checksum)?;
    match install {
        Install::Setup => {
            start_setup(file)?;
            Ok(json!({
                "success": true, "restart_required": false, "closing": true,
                "message": format!("The installer for {version} is starting. Lenswright closes and opens again by itself."),
            }))
        }
        Install::Portable(dir) => {
            let files = work.join("files");
            std::fs::create_dir(&files).map_err(|e| e.to_string())?;
            crate::runtime_packages::extract_archive(file, &files)?;
            let top = files.join("Lenswright");
            if !top.join("README.txt").is_file() {
                return Err("The update has an unexpected content; nothing was changed.".into());
            }
            overlay(&top, dir)?;
            let _ = std::fs::remove_dir_all(&files);
            Ok(json!({
                "success": true, "restart_required": true, "new_version": version,
                "message": format!("Lenswright {version} is installed. Restart to use it."),
            }))
        }
        Install::MacApp(app) => {
            install_app(file, app, work)?;
            Ok(json!({
                "success": true, "restart_required": true, "new_version": version,
                "message": format!("Lenswright {version} is installed. Restart to use it."),
            }))
        }
        _ => Err("This copy cannot update itself.".into()),
    }
}

/// Unpack the archive with the system's own tool, which keeps the signature
/// and the permissions of the app, then swap the two apps.
fn install_app(file: &Path, app: &Path, work: &Path) -> Result<(), String> {
    let ditto = |args: &[&str], from: &Path, to: &Path| {
        let out = lw_engine::quiet("/usr/bin/ditto")
            .args(args)
            .arg(from)
            .arg(to)
            .output()
            .map_err(|e| format!("cannot unpack the update: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let reason = String::from_utf8_lossy(&out.stderr);
            Err(format!("cannot unpack the update: {}", reason.trim()))
        }
    };
    let files = work.join("files");
    ditto(&["-x", "-k"], file, &files)?;
    let fresh = files.join("Lenswright.app");
    if !fresh.join("Contents/MacOS/lenswright").is_file() {
        return Err("The update has an unexpected content; nothing was changed.".into());
    }
    // Next to the installed app, so the swap is only two renames.
    let staged = with_suffix(app, ".new");
    let _ = std::fs::remove_dir_all(&staged);
    let result = ditto(&[], &fresh, &staged).and_then(|()| swap_app(&staged, app));
    let _ = std::fs::remove_dir_all(&files);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staged);
    }
    result
}

/// `app` becomes `app.old` and `staged` takes its place, or nothing changes.
/// A running app may be renamed; [`clean_up`] removes it at the next start.
fn swap_app(staged: &Path, app: &Path) -> Result<(), String> {
    let old = with_suffix(app, ".old");
    let _ = std::fs::remove_dir_all(&old);
    let failed = |e: std::io::Error| format!("cannot replace {}: {e}", app.display());
    std::fs::rename(app, &old).map_err(failed)?;
    std::fs::rename(staged, app).map_err(|error| {
        let _ = std::fs::rename(&old, app);
        format!("{}. The old version stays installed.", failed(error))
    })
}

#[cfg(windows)]
fn start_setup(file: &Path) -> Result<(), String> {
    lw_engine::open::installer(file, "/SILENT /SUPPRESSMSGBOXES /NORESTART /LWUPDATE=1")
}

#[cfg(not(windows))]
fn start_setup(_file: &Path) -> Result<(), String> {
    Err("The installer only exists for Windows.".into())
}

/// Compare the file with the text of a `sha256sum` file. Returns the open
/// file so that it stays locked while it is used.
pub fn verify(file: &Path, checksum: &str) -> Result<std::fs::File, String> {
    let mut words = checksum.split_whitespace();
    let expected = words.next().unwrap_or("").to_ascii_lowercase();
    let name = words.next().unwrap_or("").trim_start_matches('*');
    let right_file = file.file_name().is_some_and(|n| n == name);
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) || !right_file {
        return Err("The release has no valid checksum; nothing was installed.".into());
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        options.share_mode(FILE_SHARE_READ);
    }
    let handle = options.open(file).map_err(|e| e.to_string())?;
    let actual = crate::runtime_packages::sha256_file(file).map_err(|e| e.to_string())?;
    if actual == expected {
        Ok(handle)
    } else {
        Err("The download does not match its checksum; nothing was installed.".into())
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// Copy the new program files over the installed ones. All of them are
/// written next to the old ones first, so a full disk changes nothing. A
/// running program cannot be overwritten on Windows but can be renamed; the
/// `.old` file is removed on the next start. If a step fails, the files that
/// were already replaced are put back.
pub fn overlay(from: &Path, to: &Path) -> Result<usize, String> {
    let mut files = Vec::new();
    list_files(from, Path::new(""), &mut files)?;
    let result = files.iter().try_for_each(|name| {
        let target = to.join(name);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::copy(from.join(name), with_suffix(&target, ".new"))
            .map(|_| ())
            .map_err(|e| format!("cannot write {}: {e}", target.display()))
    });
    let clean = || {
        for name in &files {
            let _ = std::fs::remove_file(with_suffix(&to.join(name), ".new"));
        }
    };
    if let Err(error) = result {
        clean();
        return Err(error);
    }
    let mut replaced: Vec<PathBuf> = Vec::new();
    for name in &files {
        let target = to.join(name);
        let (fresh, old) = (with_suffix(&target, ".new"), with_suffix(&target, ".old"));
        let _ = std::fs::remove_file(&old);
        let moved = !target.exists() || std::fs::rename(&target, &old).is_ok();
        replaced.push(target.clone());
        let result = if moved {
            std::fs::rename(&fresh, &target)
        } else {
            Err(std::io::Error::other("the file is in use"))
        };
        if let Err(error) = result {
            for target in &replaced {
                let old = with_suffix(target, ".old");
                if old.exists() {
                    let _ = std::fs::remove_file(target);
                    let _ = std::fs::rename(&old, target);
                }
            }
            clean();
            return Err(format!(
                "cannot replace {}: {error}. The old version stays installed.",
                target.display()
            ));
        }
    }
    clean_old(to, &files);
    Ok(files.len())
}

fn list_files(root: &Path, inside: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let dir = root.join(inside);
    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let name = inside.join(entry.file_name());
        if kind.is_symlink() {
            return Err("The update contains a link; nothing was changed.".into());
        } else if kind.is_dir() {
            list_files(root, &name, files)?;
        } else {
            files.push(name);
        }
    }
    Ok(())
}

fn clean_old(dir: &Path, files: &[PathBuf]) {
    for name in files {
        let _ = std::fs::remove_file(with_suffix(&dir.join(name), ".old"));
    }
}

/// Remove what the previous update left behind. Call once at start.
pub fn clean_up(data_dir: &Path) {
    let _ = std::fs::remove_dir_all(data_dir.join("updates"));
    if let Ok(exe) = std::env::current_exe() {
        match install_of(&exe) {
            Install::Portable(dir) => {
                let programs = ["lenswright.exe", "lw-native.exe", "lenswright", "lw-native"];
                clean_old(&dir, &programs.map(PathBuf::from));
            }
            Install::MacApp(app) => {
                let _ = std::fs::remove_dir_all(with_suffix(&app, ".old"));
            }
            _ => {}
        }
    }
}

/// Source checkouts.
mod git {
    use super::*;

    fn is_dead_local_proxy(err: &str) -> bool {
        let e = err.to_ascii_lowercase();
        let proxyish = e.contains("proxy") || e.contains("tunnel");
        let failed = e.contains("could not connect")
            || e.contains("connection refused")
            || e.contains("failed to connect")
            || e.contains("timed out")
            || e.contains("can't connect")
            || e.contains("connect tunnel failed")
            || e.contains("502")
            || e.contains("503");
        // Any proxy/tunnel failure is a good reason to retry once direct.
        proxyish && failed
    }

    fn run_git(root: &Path, args: &[&str], no_proxy: bool) -> Result<String, String> {
        let mut cmd = lw_engine::quiet("git");
        cmd.args(args)
            .current_dir(root)
            // Never wait for a password in a window nobody sees.
            .env("GIT_TERMINAL_PROMPT", "0");
        if no_proxy {
            for k in [
                "HTTP_PROXY",
                "HTTPS_PROXY",
                "ALL_PROXY",
                "NO_PROXY",
                "http_proxy",
                "https_proxy",
                "all_proxy",
                "no_proxy",
            ] {
                cmd.env_remove(k);
            }
            // Keep git usable on networks that need no proxy but had a dead local one.
            cmd.env("GIT_TERMINAL_PROMPT", "0");
        }
        let out = cmd
            .output()
            .map_err(|e| format!("git is not available: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    fn git(root: &Path, args: &[&str]) -> Result<String, String> {
        match run_git(root, args, false) {
            Ok(v) => Ok(v),
            Err(e) if is_dead_local_proxy(&e) => {
                run_git(root, args, true).map_err(
                    |e2| {
                        if is_dead_local_proxy(&e2) {
                            e2
                        } else {
                            e2
                        }
                    },
                )
            }
            Err(e) => Err(e),
        }
    }

    fn branch(root: &Path) -> String {
        std::env::var("LW_UPDATE_BRANCH")
            .ok()
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty() && !b.starts_with('-'))
            .or_else(|| {
                git(root, &["rev-parse", "--abbrev-ref", "HEAD"])
                    .ok()
                    .filter(|b| !b.is_empty() && b != "HEAD")
            })
            .unwrap_or_else(|| "main".to_string())
    }

    fn count(root: &Path, range: &str) -> usize {
        git(root, &["rev-list", "--count", range])
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }

    fn is_dirty(root: &Path) -> bool {
        git(root, &["status", "--porcelain"]).is_ok_and(|s| !s.is_empty())
    }

    /// Compare the checkout with `origin/<branch>` after fetching it.
    pub fn check(root: &Path) -> Value {
        let branch = branch(root);
        if let Err(e) = git(root, &["fetch", "origin", &branch]) {
            return json!({"branch": branch, "error": format!("git fetch failed: {e}")});
        }
        let short = |name: &str| git(root, &["rev-parse", "--short=8", name]).unwrap_or_default();
        let range = format!("HEAD..origin/{branch}");
        let behind = count(root, &range);
        let changelog: Vec<String> = git(root, &["log", "--oneline", "-20", &range])
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect();
        json!({
            "current_sha": short("HEAD"),
            "latest_sha": short(&format!("origin/{branch}")),
            "branch": branch,
            "update_available": behind > 0,
            "can_install": behind > 0,
            "commits_behind": behind,
            "commits_ahead": count(root, &format!("origin/{branch}..HEAD")),
            "dirty": is_dirty(root),
            "changelog": changelog,
        })
    }

    /// Fast-forward to `origin/<branch>`, keeping local changes in a stash.
    pub fn apply(root: &Path) -> (bool, Value) {
        let failed = |message: String| (false, json!({"success": false, "message": message}));
        let branch = branch(root);
        if let Err(e) = git(root, &["fetch", "origin", &branch]) {
            return failed(format!("git fetch failed: {e}"));
        }
        let behind = count(root, &format!("HEAD..origin/{branch}"));
        let ahead = count(root, &format!("origin/{branch}..HEAD"));
        if behind == 0 {
            let message = if ahead > 0 {
                format!("Already up to date with origin/{branch}; the local branch has {ahead} unpushed commit(s).")
            } else {
                "Already up to date.".to_string()
            };
            return (
                true,
                json!({"success": true, "message": message, "restart_required": false}),
            );
        }
        if ahead > 0 {
            return failed(format!(
                "Local branch has {ahead} commit(s) not on origin/{branch}; refusing to overwrite them."
            ));
        }
        let stashed = is_dirty(root);
        if stashed {
            let stash = [
                "stash",
                "push",
                "--include-untracked",
                "-m",
                "lenswright auto-update",
            ];
            if let Err(e) = git(root, &stash) {
                return failed(format!("Could not stash local changes: {e}"));
            }
        }
        if let Err(e) = git(root, &["merge", "--ff-only", &format!("origin/{branch}")]) {
            if stashed {
                let _ = git(root, &["stash", "pop"]);
            }
            return failed(format!("Update failed: {e}"));
        }
        let mut note = String::new();
        if stashed {
            if let Err(e) = git(root, &["stash", "pop"]) {
                note = format!(
                    " Local changes are still in the stash ({e}). Resolve with 'git stash pop'."
                );
            }
        }
        let new_sha = git(root, &["rev-parse", "--short=8", "HEAD"]).unwrap_or_default();
        (
            true,
            json!({
                "success": true,
                "message": format!("Updated the source to {new_sha} on {branch}. Build it again (cargo build --release) and restart.{note}"),
                "new_sha": new_sha,
                "restart_required": true,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn temp_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "lenswright-update-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.9.3", "0.9.3"));
        assert!(!is_newer("0.9.2", "0.9.3"));
        assert!(!is_newer("1.0.0-beta", "0.9.3"));
        assert!(!is_newer("", "0.9.3"));
    }

    #[test]
    fn only_files_of_this_repository_are_accepted() {
        let install = Install::Portable(PathBuf::new());
        let file = asset_name("1.2.3", &install);
        let link = |name: &str| {
            format!("https://github.com/{REPOSITORY}/releases/download/pc-v1.2.3/{name}")
        };
        let mut answer = json!({"tag_name": "pc-v1.2.3", "body": "notes", "assets": [
            {"name": file, "size": 5, "browser_download_url": link(&file)},
            {"name": format!("{file}.sha256"),
             "browser_download_url": link(&format!("{file}.sha256"))},
        ]});
        let release = parse_release(&answer, &install).unwrap();
        assert_eq!(release.version, "1.2.3");
        assert_eq!(release.file_url, link(&file));
        assert!(blocked(&Install::Setup, false, &release).is_none());
        assert!(blocked(&Install::Setup, true, &release).is_some());
        let copy = Path::new("/private/var/AppTranslocation/X/d/Lenswright.app");
        assert!(blocked(&Install::MacApp(copy.into()), false, &release).is_some());
        let mine = std::env::temp_dir().join("Lenswright.app");
        assert_eq!(blocked(&Install::MacApp(mine), false, &release), None);

        answer["assets"][1]["browser_download_url"] = json!("https://evil.example/x.sha256");
        let release = parse_release(&answer, &install).unwrap();
        assert_eq!(release.checksum_url, "");
        assert!(blocked(&Install::Setup, false, &release).is_some());
        assert!(parse_release(&json!({"tag_name": "v1.2.3"}), &install).is_err());
        assert!(parse_release(&json!({"tag_name": "pc-v../../x"}), &install).is_err());
    }

    #[test]
    fn the_kind_of_installation_is_recognised() {
        let dir = temp_dir("kind");
        let exe = dir.join("lenswright");
        assert_eq!(install_of(&exe), Install::Unknown);
        std::fs::write(dir.join("README.txt"), "").unwrap();
        std::fs::write(dir.join("LICENSE"), "").unwrap();
        assert_eq!(install_of(&exe), Install::Portable(dir.clone()));
        std::fs::write(dir.join("unins000.exe"), "").unwrap();
        assert_eq!(install_of(&exe), Install::Setup);
        let bundle = dir.join("Lenswright.app/Contents/MacOS/lenswright");
        assert_eq!(
            install_of(&bundle),
            Install::MacApp(dir.join("Lenswright.app"))
        );
        // Somebody else's git repository around the program does not count.
        std::fs::create_dir(dir.join(".git")).unwrap();
        assert_eq!(install_of(&exe), Install::Setup);
        std::fs::create_dir_all(dir.join("rust/crates/lw-server")).unwrap();
        std::fs::write(dir.join("rust/crates/lw-server/Cargo.toml"), "").unwrap();
        assert_eq!(install_of(&exe), Install::Source(dir.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn the_checksum_must_match_and_name_the_file() {
        let dir = temp_dir("sum");
        let file = dir.join("a.zip");
        std::fs::write(&file, b"abc").unwrap();
        assert!(verify(&file, &format!("{ABC}  a.zip\n")).is_ok());
        assert!(verify(&file, &format!("{ABC} *a.zip")).is_ok());
        assert!(verify(&file, &format!("{ABC}  other.zip")).is_err());
        assert!(verify(&file, &format!("{}  a.zip", ABC.replace('b', "c"))).is_err());
        assert!(verify(&file, "").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The whole path of an unpacked copy, with an archive made here.
    /// Installs the newest published release over an old copy.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "downloads the newest release from GitHub"]
    async fn real_update_replaces_an_old_version() {
        let dir = temp_dir("real");
        let home = dir.join("Lenswright");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("mine.txt"), "mine").unwrap();
        let (install, program) = if cfg!(target_os = "macos") {
            let app = home.join("Lenswright.app");
            std::fs::create_dir(&app).unwrap();
            let program = app.join("Contents/MacOS/lenswright");
            (Install::MacApp(app), program)
        } else {
            let program = home.join(format!("lenswright{}", std::env::consts::EXE_SUFFIX));
            std::fs::write(&program, "old").unwrap();
            (Install::Portable(home.clone()), program)
        };
        let result = apply_release(&install, &dir.join("data"), false, "0.0.1")
            .await
            .unwrap();
        assert_eq!(result["restart_required"], true);
        let out = std::process::Command::new(&program)
            .arg("--version")
            .output()
            .unwrap();
        let version = result["new_version"].as_str().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains(version));
        assert_eq!(std::fs::read(home.join("mine.txt")).unwrap(), b"mine");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_swap_keeps_the_old_app() {
        let dir = temp_dir("swap-app");
        let (staged, app) = (dir.join("L.app.new"), dir.join("L.app"));
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("old"), "").unwrap();
        assert!(swap_app(&staged, &app).is_err());
        assert!(app.join("old").is_file());
        std::fs::create_dir(&staged).unwrap();
        swap_app(&staged, &app).unwrap();
        assert!(!app.join("old").exists() && dir.join("L.app.old/old").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Packed like scripts/release.sh does it.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_app_is_replaced_by_the_one_in_the_archive() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("mac-app");
        let programs = dir.join("source/Lenswright.app/Contents/MacOS");
        std::fs::create_dir_all(&programs).unwrap();
        let program = programs.join("lenswright");
        std::fs::write(&program, "new").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let packed = std::process::Command::new("zip")
            .args(["-qry", "../update.zip", "Lenswright.app"])
            .current_dir(dir.join("source"))
            .status()
            .unwrap();
        assert!(packed.success());
        let app = dir.join("Applications/Lenswright.app");
        std::fs::create_dir_all(&app).unwrap();
        install_app(&dir.join("update.zip"), &app, &dir).unwrap();
        let program = app.join("Contents/MacOS/lenswright");
        assert_eq!(std::fs::read(&program).unwrap(), b"new");
        let mode = std::fs::metadata(&program).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_portable_copy_is_replaced_and_foreign_files_stay() {
        let dir = temp_dir("portable");
        let app = dir.join("app");
        std::fs::create_dir_all(app.join("models")).unwrap();
        for (name, text) in [
            ("lenswright.exe", "old"),
            ("README.txt", "old"),
            ("LICENSE", "old"),
            ("models/mine.gguf", "mine"),
        ] {
            std::fs::write(app.join(name), text).unwrap();
        }
        let archive = dir.join("Lenswright-1.0.0-windows-x64-portable.zip");
        let pack = |names: &[&str]| {
            use std::io::Write;
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
            for name in names {
                zip.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(b"new").unwrap();
            }
            zip.finish().unwrap();
            let sum = crate::runtime_packages::sha256_file(&archive).unwrap();
            format!("{sum}  Lenswright-1.0.0-windows-x64-portable.zip")
        };
        let install = Install::Portable(app.clone());
        let run = |sum: &str| {
            let work = temp_dir("work");
            let result = install_file(&install, &archive, sum, &work, "1.0.0");
            std::fs::remove_dir_all(work).unwrap();
            result
        };
        let read = |name: &str| std::fs::read_to_string(app.join(name)).unwrap();

        for bad in [
            &["Lenswright/README.txt", "../escaped.txt"][..],
            &["Other/README.txt"][..],
        ] {
            let sum = pack(bad);
            assert!(run(&sum).is_err());
            assert_eq!(read("README.txt"), "old");
        }
        assert!(!dir.join("escaped.txt").exists());

        let sum = pack(&[
            "Lenswright/lenswright.exe",
            "Lenswright/README.txt",
            "Lenswright/share/icon.png",
        ]);
        assert!(run(&sum.replace(['0', '1'], "2")).is_err());
        assert_eq!(read("lenswright.exe"), "old");
        assert_eq!(run(&sum).unwrap()["restart_required"], true);
        assert_eq!(read("lenswright.exe"), "new");
        assert_eq!(read("share/icon.png"), "new");
        assert_eq!(read("LICENSE"), "old");
        assert_eq!(read("models/mine.gguf"), "mine");
        assert!(!app.join("lenswright.exe.new").exists());
        assert!(!app.join("lenswright.exe.old").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A program that is running can be replaced; its old file is only gone
    /// after the restart.
    #[cfg(windows)]
    #[test]
    fn a_running_program_is_replaced() {
        let dir = temp_dir("running");
        let (from, app) = (dir.join("from"), dir.join("app"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&app).unwrap();
        let system = std::env::var("SystemRoot").unwrap();
        std::fs::copy(format!("{system}\\System32\\PING.EXE"), app.join("p.exe")).unwrap();
        std::fs::write(from.join("p.exe"), "new").unwrap();
        let mut child = lw_engine::quiet(app.join("p.exe"))
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let result = overlay(&from, &app);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(result.unwrap(), 1);
        assert_eq!(std::fs::read(app.join("p.exe")).unwrap(), b"new");
        std::fs::remove_dir_all(dir).ok();
    }

    fn git_in(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git is required for this test");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn identify(dir: &Path) {
        git_in(dir, &["config", "user.email", "test@example.com"]);
        git_in(dir, &["config", "user.name", "Test"]);
        git_in(dir, &["config", "commit.gpgsign", "false"]);
        git_in(dir, &["config", "core.autocrlf", "false"]);
    }

    #[test]
    fn a_checkout_is_fast_forwarded_and_keeps_local_changes() {
        let tmp = temp_dir("git");
        let (origin, repo, other) = (tmp.join("origin.git"), tmp.join("repo"), tmp.join("other"));
        git_in(
            &tmp,
            &["init", "--bare", "-b", "main", origin.to_str().unwrap()],
        );
        std::fs::create_dir_all(&repo).unwrap();
        git_in(&repo, &["init", "-b", "main"]);
        identify(&repo);
        std::fs::write(repo.join("file.txt"), "one").unwrap();
        git_in(&repo, &["add", "."]);
        git_in(&repo, &["commit", "-m", "first"]);
        git_in(
            &repo,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git_in(&repo, &["push", "-u", "origin", "main"]);
        git_in(
            &tmp,
            &["clone", origin.to_str().unwrap(), other.to_str().unwrap()],
        );
        identify(&other);
        std::fs::write(other.join("file.txt"), "two").unwrap();
        git_in(&other, &["commit", "-am", "second"]);
        git_in(&other, &["push", "origin", "main"]);

        std::fs::write(repo.join("local.txt"), "mine").unwrap();
        let checked = git::check(&repo);
        assert_eq!(checked["commits_behind"], 1);
        assert_eq!(checked["update_available"], true);
        assert_eq!(checked["changelog"].as_array().unwrap().len(), 1);

        let (ok, applied) = git::apply(&repo);
        assert!(ok, "{applied}");
        let read = |name: &str| std::fs::read_to_string(repo.join(name)).unwrap();
        assert_eq!(read("file.txt"), "two");
        assert_eq!(read("local.txt"), "mine");

        // Own commits are not an update.
        git_in(&repo, &["commit", "--allow-empty", "-m", "own"]);
        let checked = git::check(&repo);
        assert_eq!(checked["update_available"], false);
        assert_eq!(checked["commits_ahead"], 1);
        std::fs::remove_dir_all(&tmp).ok();
    }
}
