use std::path::Path;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tokio::process::Command;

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
    if !bin.is_file() {
        bail!("engine binary not found: {}", bin.display());
    }
    let mut command = Command::new(bin);
    command.args(args).kill_on_drop(true);
    for (key, value) in env {
        command.env(key, value);
    }
    let child = command
        .output();
    match tokio::time::timeout(timeout, child).await {
        Err(_) => Ok(CommandOutput {
            timed_out: true,
            ..CommandOutput::default()
        }),
        Ok(Err(e)) => Err(e).with_context(|| format!("could not start {}", bin.display())),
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
