//! Per-user login autostart, cross-platform.
//!
//! - Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `Lenswright`
//! - macOS: `~/Library/LaunchAgents/eu.lenswright.app.plist` (launchd agent)
//! - Linux: `$XDG_CONFIG_HOME/autostart/lenswright.desktop` (XDG autostart)
//!
//! The registered command starts the binary that called this module with the
//! given arguments (desktop app: `--minimized`, lw-native: `--headless`).

use std::path::Path;

use serde_json::{json, Value};

/// Human-readable description of the login autostart state.
pub fn info() -> Value {
    json!({
        "supported": true,
        "enabled": imp::is_enabled(),
        "method": imp::method(),
        "location": imp::location(),
        "platform": std::env::consts::OS,
        "note": "Launch Lenswright automatically when you sign in (starts minimized).",
    })
}

/// Enable or disable login autostart for the current executable with `args`.
pub fn set_enabled(enabled: bool, args: &[&str]) -> Result<Value, String> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("cannot resolve current executable: {e}"))?;
        enable_with(&exe, args)?;
    } else {
        disable()?;
    }
    Ok(info())
}

/// Register `exe args...` to start at login on this OS.
pub fn enable_with(exe: &Path, args: &[&str]) -> Result<(), String> {
    imp::enable_with(exe, args)
}

/// Remove any login autostart entry.
pub fn disable() -> Result<(), String> {
    imp::disable()
}

/// Whether a login autostart entry currently exists.
pub fn is_enabled() -> bool {
    imp::is_enabled()
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
mod imp {
    use super::*;
    use std::process::Command;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE_NAME: &str = "Lenswright";

    pub fn method() -> &'static str {
        "windows-run-key"
    }

    pub fn location() -> String {
        format!("{RUN_KEY}\\{VALUE_NAME}")
    }

    /// `"C:\path with space\lenswright.exe" --minimized`
    pub(super) fn command_line(exe: &Path, args: &[&str]) -> String {
        let mut parts = vec![format!("\"{}\"", exe.display())];
        parts.extend(args.iter().map(|a| (*a).to_string()));
        parts.join(" ")
    }

    pub fn enable_with(exe: &Path, args: &[&str]) -> Result<(), String> {
        let cmd = command_line(exe, args);
        let out = Command::new("reg")
            .args([
                "add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &cmd, "/f",
            ])
            .output()
            .map_err(|e| format!("cannot start reg.exe: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "reg add failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    pub fn disable() -> Result<(), String> {
        if !is_enabled() {
            return Ok(());
        }
        let out = Command::new("reg")
            .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
            .output()
            .map_err(|e| format!("cannot start reg.exe: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "reg delete failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    pub fn is_enabled() -> bool {
        Command::new("reg")
            .args(["query", RUN_KEY, "/v", VALUE_NAME])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

// ---------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    const LABEL: &str = "eu.lenswright.app";

    pub fn method() -> &'static str {
        "macos-launch-agent"
    }

    fn plist_path() -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join("Library")
            .join("LaunchAgents")
            .join(format!("{LABEL}.plist"))
    }

    pub fn location() -> String {
        plist_path().display().to_string()
    }

    fn xml_escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }

    pub(super) fn plist_text(exe: &Path, args: &[&str]) -> String {
        let mut items = vec![xml_escape(&exe.display().to_string())];
        items.extend(args.iter().map(|a| xml_escape(a)));
        let program = items
            .iter()
            .map(|a| format!("    <string>{a}</string>"))
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
             \x20 <key>Label</key>\n\
             \x20 <string>{LABEL}</string>\n\
             \x20 <key>ProgramArguments</key>\n\
             \x20 <array>\n{program}\n  </array>\n\
             \x20 <key>RunAtLoad</key>\n\
             \x20 <true/>\n\
             \x20 <key>ProcessType</key>\n\
             \x20 <string>Interactive</string>\n\
             </dict>\n\
             </plist>\n"
        )
    }

    fn uid() -> String {
        Command::new("id")
            .arg("-u")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    }

    pub fn enable_with(exe: &Path, args: &[&str]) -> Result<(), String> {
        let path = plist_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create LaunchAgents dir: {e}"))?;
        }
        fs::write(&path, plist_text(exe, args))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        // Best effort: load now for the current GUI session. It also loads at
        // the next login via RunAtLoad.
        let target = format!("gui/{}", uid());
        let plist = path.display().to_string();
        let _ = Command::new("launchctl")
            .args(["bootstrap", target.as_str(), plist.as_str()])
            .output();
        Ok(())
    }

    pub fn disable() -> Result<(), String> {
        let path = plist_path();
        let target = format!("gui/{}/{}", uid(), LABEL);
        let _ = Command::new("launchctl")
            .args(["bootout", target.as_str()])
            .output();
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("cannot remove {}: {e}", path.display())),
        }
    }

    pub fn is_enabled() -> bool {
        plist_path().is_file()
    }
}

// ---------------------------------------------------------------- Linux / other Unix

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    pub fn method() -> &'static str {
        "linux-xdg-autostart"
    }

    fn desktop_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from(".config"));
        base.join("autostart").join("lenswright.desktop")
    }

    pub fn location() -> String {
        desktop_path().display().to_string()
    }

    fn quote_exec(s: &str) -> String {
        let escaped = s
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('`', "\\`")
            .replace('$', "\\$");
        format!("\"{escaped}\"")
    }

    pub(super) fn desktop_text(exe: &Path, args: &[&str]) -> String {
        let mut parts = vec![quote_exec(&exe.display().to_string())];
        parts.extend(args.iter().map(|a| quote_exec(a)));
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Lenswright\n\
             Comment=Lenswright local AI workbench\n\
             Exec={}\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n",
            parts.join(" ")
        )
    }

    pub fn enable_with(exe: &Path, args: &[&str]) -> Result<(), String> {
        let path = desktop_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("cannot create autostart dir: {e}"))?;
        }
        fs::write(&path, desktop_text(exe, args))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        Ok(())
    }

    pub fn disable() -> Result<(), String> {
        let path = desktop_path();
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("cannot remove {}: {e}", path.display())),
        }
    }

    pub fn is_enabled() -> bool {
        desktop_path().is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_reports_a_method_and_platform() {
        let v = info();
        assert_eq!(v["supported"], true);
        assert!(v["method"].as_str().is_some_and(|m| !m.is_empty()));
        assert_eq!(v["platform"], std::env::consts::OS);
    }

    #[cfg(windows)]
    #[test]
    fn windows_command_line_quotes_the_exe() {
        let cmd = imp::command_line(
            Path::new(r"C:\Program Files\Lenswright\lenswright.exe"),
            &["--minimized"],
        );
        assert_eq!(
            cmd,
            r#""C:\Program Files\Lenswright\lenswright.exe" --minimized"#
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launch_agent_plist_contains_label_and_args() {
        let text = imp::plist_text(
            Path::new("/Applications/Lenswright.app/Contents/MacOS/lenswright"),
            &["--minimized"],
        );
        assert!(text.contains("<string>eu.lenswright.app</string>"));
        assert!(text.contains("<string>--minimized</string>"));
        assert!(text.contains("<key>RunAtLoad</key>"));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_entry_quotes_exec_and_args() {
        let text = imp::desktop_text(
            Path::new("/opt/Lenswright App/lenswright"),
            &["--minimized"],
        );
        assert!(text.contains("Exec=\"/opt/Lenswright App/lenswright\" \"--minimized\""));
        assert!(text.contains("X-GNOME-Autostart-enabled=true"));
    }
}
