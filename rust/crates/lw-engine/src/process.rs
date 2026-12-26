use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use tokio::process::Command;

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
///
/// The child is killed on timeout. Environment variables are added to (not
/// replacing) the inherited environment.
pub async fn run(
    bin: &Path,
    args: &[String],
    env: &[(String, String)],
    timeout: Duration,
) -> Result<CommandOutput> {
    let program = resolve_program(bin)
        .ok_or_else(|| anyhow::anyhow!("engine binary not found: {}", bin.display()))?;
    let mut command = Command::from(quiet(&program));
    command.args(args).kill_on_drop(true);
    for (key, value) in env {
        command.env(key, value);
    }
    let child = command.output();
    match tokio::time::timeout(timeout, child).await {
        Err(_) => Ok(CommandOutput {
            timed_out: true,
            ..CommandOutput::default()
        }),
        Ok(Err(e)) => Err(e).with_context(|| format!("could not start {}", program.display())),
        Ok(Ok(out)) => Ok(CommandOutput {
            status: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            timed_out: false,
        }),
    }
}

/// Like [`run`], but writes `input` to the child's stdin and closes it before
/// waiting for the output.
pub async fn run_with_stdin(
    bin: &Path,
    args: &[String],
    env: &[(String, String)],
    timeout: Duration,
    input: &str,
) -> Result<CommandOutput> {
    use tokio::io::AsyncWriteExt;
    let program = resolve_program(bin)
        .ok_or_else(|| anyhow::anyhow!("engine binary not found: {}", bin.display()))?;
    let mut command = Command::from(quiet(&program));
    command
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command
        .spawn()
        .with_context(|| format!("could not start {}", program.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        let bytes = input.as_bytes().to_vec();
        let _ = async {
            let _ = stdin.write_all(&bytes).await;
            let _ = stdin.shutdown().await;
        }
        .await;
    }
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Err(_) => Ok(CommandOutput {
            timed_out: true,
            ..CommandOutput::default()
        }),
        Ok(Err(e)) => Err(e).with_context(|| format!("could not start {}", program.display())),
        Ok(Ok(out)) => Ok(CommandOutput {
            status: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            timed_out: false,
        }),
    }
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
}
