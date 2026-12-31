//! Per-user login autostart, cross-platform.
//!
//! - Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `Lenswright`
//! - macOS: `~/Library/LaunchAgents/eu.lenswright.app.plist` (launchd agent)
//! - Linux: `$XDG_CONFIG_HOME/autostart/lenswright.desktop` (XDG autostart)
//!
//! The registered command starts the binary that called this module with the
//! given arguments (desktop app: `--minimized`, lw-native: `--headless`).
//!
//! `status()` also reports the command that is *actually registered* next to
//! the one this build would register, so a stale entry left behind by an older
//! build path (or by the other binary) is visible in the UI instead of quietly
//! counting as "enabled". The desktop app heals such entries on launch; the
//! Settings screen offers a manual repair.

use std::path::Path;

use serde_json::{json, Value};

/// Human-readable description of the login autostart state.
pub fn info() -> Value {
    json!({
        "supported": true,
        "enabled": imp::is_enabled() && !imp::disabled_by_system(),
        "method": imp::method(),
        "location": imp::location(),
        "platform": std::env::consts::OS,
        "note": "Launch Lenswright automatically when you sign in (starts minimized).",
    })
}

/// Full autostart status for the current executable with `args`: the classic
/// [`info`] fields plus the registered and expected commands, whether the
/// entry is current, and the app-launcher registration state.
pub fn status(args: &[&str]) -> Value {
    let exe = std::env::current_exe().ok();
    let mut expected: Vec<String> = Vec::new();
    if let Some(exe) = &exe {
        expected.push(exe.display().to_string());
    }
    expected.extend(args.iter().map(|a| (*a).to_string()));
    let registered = imp::registered_tokens();
    let exists = imp::is_enabled();
    // Task Manager keeps the entry and only marks it as off.
    let disabled_by_system = exists && imp::disabled_by_system();
    let enabled = exists && !disabled_by_system;
    let current = exists && registered.is_some() && registered.as_ref() == Some(&expected);
    json!({
        "supported": true,
        "enabled": enabled,
        "current": current,
        "disabled_by_system": disabled_by_system,
        "method": imp::method(),
        "location": imp::location(),
        "platform": std::env::consts::OS,
        "note": "Launch Lenswright automatically when you sign in (starts minimized).",
        "exe": exe.map(|p| p.display().to_string()),
        "registered_command": registered.as_ref().map(|t| shell_join(t)),
        "expected_command": shell_join(&expected),
        "launcher": launcher_info(),
    })
}

/// Enable or disable login autostart for the current executable with `args`.
/// Returns the post-change [`status`].
pub fn set_enabled(enabled: bool, args: &[&str]) -> Result<Value, String> {
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("cannot resolve current executable: {e}"))?;
        enable_with(&exe, args)?;
        // An explicit "enable" also lifts an earlier Task Manager "off".
        // The startup heal never does: it must respect that choice.
        imp::clear_system_disable()?;
    } else {
        disable()?;
    }
    Ok(status(args))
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

/// Whether the existing entry already points at `exe` with exactly `args`.
/// A stale entry (older build path, the other binary, dropped `--models`)
/// returns false even though [`is_enabled`] is true.
pub fn is_current(exe: &Path, args: &[&str]) -> bool {
    let mut expected = vec![exe.display().to_string()];
    expected.extend(args.iter().map(|a| (*a).to_string()));
    imp::registered_tokens().as_ref() == Some(&expected)
}

/// Read-only description of the search/launcher registration (Windows Start
/// Menu entry, macOS app bundle, Linux `.desktop` entry): where it lives and
/// whether it exists. Creating/refreshing it is the desktop app's job.
pub fn launcher_info() -> Value {
    imp::launcher_info()
}

// ------------------------------------------------------- shared text helpers

/// Split a desktop entry `Exec=` value into tokens. Double quotes group (and
/// are removed); a backslash escapes the four characters the desktop entry
/// spec requires to be escaped (`"`, `` ` ``, `$` and the backslash itself).
/// Windows command lines follow other rules: [`split_windows_command_line`].
#[allow(dead_code)]
pub(crate) fn tokenize_command_line(s: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = s.chars().peekable();
    let mut has_token = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            '\\' => {
                let next = chars.peek().copied();
                if matches!(next, Some('"' | '\\' | '`' | '$')) {
                    cur.push(chars.next().unwrap());
                } else {
                    cur.push('\\');
                }
                has_token = true;
            }
            ' ' | '\t' => {
                if in_quotes {
                    cur.push(c);
                } else if has_token {
                    tokens.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            '\r' | '\n' => {}
            _ => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        tokens.push(cur);
    }
    tokens
}

/// Split a Windows command line the way `CommandLineToArgvW` does: a run of
/// backslashes is literal unless a quote follows it, in which case each pair
/// is one backslash and an odd one left over makes the quote literal. This
/// keeps UNC paths (`\\\\server\\share`) intact.
#[allow(dead_code)]
pub(crate) fn split_windows_command_line(s: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    let mut backslashes = 0usize;
    for c in s.chars() {
        if c == '\\' {
            backslashes += 1;
            has_token = true;
            continue;
        }
        if c == '"' {
            cur.extend(std::iter::repeat_n('\\', backslashes / 2));
            if backslashes % 2 == 1 {
                cur.push('"');
            } else {
                in_quotes = !in_quotes;
            }
            backslashes = 0;
            has_token = true;
            continue;
        }
        cur.extend(std::iter::repeat_n('\\', backslashes));
        backslashes = 0;
        if matches!(c, ' ' | '\t') && !in_quotes {
            if has_token {
                tokens.push(std::mem::take(&mut cur));
                has_token = false;
            }
        } else {
            cur.push(c);
            has_token = true;
        }
    }
    cur.extend(std::iter::repeat_n('\\', backslashes));
    if has_token {
        tokens.push(cur);
    }
    tokens
}

/// Quote one argument so [`split_windows_command_line`] (and the C runtime)
/// reads it back unchanged. Plain arguments stay unquoted.
#[allow(dead_code)]
pub(crate) fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes + 1));
                backslashes = 0;
            }
            _ => backslashes = 0,
        }
        out.push(c);
    }
    // Backslashes before the closing quote would otherwise escape it.
    out.extend(std::iter::repeat_n('\\', backslashes));
    out.push('"');
    out
}

/// Join tokens into a display command line, quoting tokens that contain
/// whitespace or quotes.
pub(crate) fn shell_join(tokens: &[String]) -> String {
    tokens
        .iter()
        .map(|t| {
            if t.is_empty() || t.contains(char::is_whitespace) || t.contains('"') {
                format!("\"{}\"", t.replace('"', "\\\""))
            } else {
                t.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Undo the five XML entities [`xml_escape`]-style writers produce.
#[allow(dead_code)]
pub(crate) fn xml_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let (replacement, len) = if tail.starts_with("&amp;") {
            ("&", 5)
        } else if tail.starts_with("&lt;") {
            ("<", 4)
        } else if tail.starts_with("&gt;") {
            (">", 4)
        } else if tail.starts_with("&quot;") {
            ("\"", 6)
        } else if tail.starts_with("&apos;") {
            ("'", 6)
        } else {
            ("&", 1)
        };
        out.push_str(replacement);
        rest = &tail[len..];
    }
    out.push_str(rest);
    out
}

/// Extract the `ProgramArguments` strings from a launchd plist.
#[allow(dead_code)]
pub(crate) fn parse_plist_program_arguments(text: &str) -> Vec<String> {
    let Some(key) = text.find("<key>ProgramArguments</key>") else {
        return Vec::new();
    };
    let after_key = &text[key..];
    let Some(array_start) = after_key.find("<array>") else {
        return Vec::new();
    };
    let body = &after_key[array_start..];
    let Some(array_end) = body.find("</array>") else {
        return Vec::new();
    };
    let body = &body[..array_end];
    let mut tokens = Vec::new();
    let mut rest = body;
    while let Some(start) = rest.find("<string>") {
        let after = &rest[start + "<string>".len()..];
        let Some(end) = after.find("</string>") else {
            break;
        };
        tokens.push(xml_unescape(&after[..end]));
        rest = &after[end + "</string>".len()..];
    }
    tokens
}

/// Extract and tokenize the `Exec=` line of a desktop entry.
#[allow(dead_code)]
pub(crate) fn parse_desktop_exec(text: &str) -> Vec<String> {
    for line in text.lines() {
        if let Some(exec) = line.trim().strip_prefix("Exec=") {
            return tokenize_command_line(exec);
        }
    }
    Vec::new()
}

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
mod imp {
    use super::*;

    const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const VALUE_NAME: &str = "Lenswright";

    const APPROVED_SUBKEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    pub fn method() -> &'static str {
        "windows-run-key"
    }

    pub fn location() -> String {
        format!("{RUN_KEY}\\{VALUE_NAME}")
    }

    /// `"C:\path with space\lenswright.exe" --minimized`
    pub(super) fn command_line(exe: &Path, args: &[&str]) -> String {
        let mut parts = vec![format!("\"{}\"", exe.display())];
        parts.extend(args.iter().map(|a| quote_windows_arg(a)));
        parts.join(" ")
    }

    /// Read a raw registry value of one type (an `RRF_RT_*` flag).
    fn read_registry_value(root: isize, subkey: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
        #[link(name = "advapi32")]
        extern "system" {
            fn RegGetValueW(
                key: isize,
                subkey: *const u16,
                value: *const u16,
                flags: u32,
                kind: *mut u32,
                data: *mut core::ffi::c_void,
                size: *mut u32,
            ) -> i32;
        }
        const ERROR_SUCCESS: i32 = 0;
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (subkey, name) = (wide(subkey), wide(name));
        let mut size = 0u32;
        // SAFETY: both names are NUL-terminated and outlive the calls. The
        // first call only asks for the size; the second writes at most
        // `size` bytes into a buffer of exactly that length.
        unsafe {
            let status = RegGetValueW(
                root,
                subkey.as_ptr(),
                name.as_ptr(),
                kind,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            );
            if status != ERROR_SUCCESS {
                return None;
            }
            let mut buffer = vec![0u8; size as usize];
            let status = RegGetValueW(
                root,
                subkey.as_ptr(),
                name.as_ptr(),
                kind,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            );
            if status != ERROR_SUCCESS {
                return None;
            }
            buffer.truncate(size as usize);
            Some(buffer)
        }
    }

    /// Read a string value through the wide-character registry API. `reg
    /// query` prints in the console code page, which mangles names such as
    /// `C:\Users\Ján` and made a correct entry look outdated.
    pub(super) fn read_registry_string(root: isize, subkey: &str, name: &str) -> Option<String> {
        const RRF_RT_REG_SZ: u32 = 0x2;
        let bytes = read_registry_value(root, subkey, name, RRF_RT_REG_SZ)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|unit| *unit != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }

    /// Task Manager's on/off switch for a startup entry: an odd first byte
    /// (03, 07) means off, an even one (02, 06) or no value means on.
    pub(super) fn approval_is_off(value: &[u8]) -> bool {
        value.first().is_some_and(|flag| flag & 1 == 1)
    }

    fn approval() -> Option<Vec<u8>> {
        const RRF_RT_REG_BINARY: u32 = 0x8;
        read_registry_value(
            HKEY_CURRENT_USER,
            APPROVED_SUBKEY,
            VALUE_NAME,
            RRF_RT_REG_BINARY,
        )
    }

    pub fn disabled_by_system() -> bool {
        approval().is_some_and(|value| approval_is_off(&value))
    }

    /// Remove Task Manager's "off" mark; Windows treats a missing mark as on.
    pub fn clear_system_disable() -> Result<(), String> {
        if !disabled_by_system() {
            return Ok(());
        }
        let key = format!(r"HKCU\{APPROVED_SUBKEY}");
        let out = lw_engine::quiet("reg")
            .args(["delete", &key, "/v", VALUE_NAME, "/f"])
            .output()
            .map_err(|e| format!("cannot start reg.exe: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "autostart is still switched off in Task Manager: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }

    pub fn enable_with(exe: &Path, args: &[&str]) -> Result<(), String> {
        let cmd = command_line(exe, args);
        let out = lw_engine::quiet("reg")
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
        let out = lw_engine::quiet("reg")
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
        lw_engine::quiet("reg")
            .args(["query", RUN_KEY, "/v", VALUE_NAME])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn registered_tokens() -> Option<Vec<String>> {
        let value = read_registry_string(HKEY_CURRENT_USER, RUN_SUBKEY, VALUE_NAME)?;
        let tokens = split_windows_command_line(&value);
        (!tokens.is_empty()).then_some(tokens)
    }

    /// The Start Menu entry: the all-users one of the system installer when it
    /// exists, otherwise the per-user one the app creates for itself.
    pub(super) fn start_menu_entry(
        all_users: Option<&Path>,
        per_user: Option<&Path>,
    ) -> Option<std::path::PathBuf> {
        let entry = |base: &Path| {
            base.join(r"Microsoft\Windows\Start Menu\Programs\Lenswright\Lenswright.lnk")
        };
        all_users
            .map(entry)
            .filter(|p| p.is_file())
            .or_else(|| per_user.map(entry))
    }

    pub fn launcher_info() -> Value {
        let base = |name: &str| std::env::var_os(name).map(std::path::PathBuf::from);
        let path = start_menu_entry(base("ProgramData").as_deref(), base("APPDATA").as_deref());
        let registered = path.as_ref().is_some_and(|p| p.is_file());
        json!({
            "type": "start-menu",
            "path": path.map(|p| p.display().to_string()),
            "registered": registered,
        })
    }
}

// ---------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    const LABEL: &str = "eu.lenswright.app";

    pub fn method() -> &'static str {
        "macos-launch-agent"
    }

    fn home() -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
    }

    fn plist_path() -> PathBuf {
        home()
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{LABEL}.plist"))
    }

    fn log_path() -> PathBuf {
        home()
            .join("Library")
            .join("Logs")
            .join(format!("{LABEL}.log"))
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
        let log = xml_escape(&log_path().display().to_string());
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
             \x20 <key>StandardOutPath</key>\n\
             \x20 <string>{log}</string>\n\
             \x20 <key>StandardErrorPath</key>\n\
             \x20 <string>{log}</string>\n\
             </dict>\n\
             </plist>\n"
        )
    }

    fn uid() -> String {
        lw_engine::quiet("id")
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
        if let Some(parent) = log_path().parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&path, plist_text(exe, args))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        // Best effort: (re)load now for the current GUI session. Boot out
        // first, otherwise `bootstrap` fails on an already-loaded agent and
        // the new plist (e.g. a moved executable) never takes effect.
        let target = format!("gui/{}", uid());
        let _ = lw_engine::quiet("launchctl")
            .args(["bootout", &format!("{target}/{LABEL}")])
            .output();
        let plist = path.display().to_string();
        let _ = lw_engine::quiet("launchctl")
            .args(["bootstrap", target.as_str(), plist.as_str()])
            .output();
        Ok(())
    }

    pub fn disable() -> Result<(), String> {
        let path = plist_path();
        let target = format!("gui/{}/{}", uid(), LABEL);
        let _ = lw_engine::quiet("launchctl")
            .args(["bootout", target.as_str()])
            .output();
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("cannot remove {}: {e}", path.display())),
        }
    }

    /// Only Windows has a separate system-level switch.
    pub fn disabled_by_system() -> bool {
        false
    }

    pub fn clear_system_disable() -> Result<(), String> {
        Ok(())
    }

    pub fn is_enabled() -> bool {
        plist_path().is_file()
    }

    pub fn registered_tokens() -> Option<Vec<String>> {
        let text = fs::read_to_string(plist_path()).ok()?;
        let tokens = parse_plist_program_arguments(&text);
        if tokens.is_empty() {
            None
        } else {
            Some(tokens)
        }
    }

    pub fn launcher_info() -> Value {
        // Inside a .app bundle, that bundle is the registration (Spotlight
        // indexes it). A bare binary registers via ~/Applications instead.
        let exe = std::env::current_exe().ok();
        let bundle = exe.and_then(|e| {
            e.ancestors()
                .find(|a| {
                    a.file_name()
                        .is_some_and(|n| n.to_string_lossy().ends_with(".app"))
                })
                .map(|a| a.to_path_buf())
        });
        let (path, registered) = match bundle {
            Some(b) => (Some(b), true),
            None => {
                let p = home().join("Applications").join("Lenswright.app");
                let registered = p.exists();
                (Some(p), registered)
            }
        };
        json!({
            "type": "app-bundle",
            "path": path.map(|p| p.display().to_string()),
            "registered": registered,
        })
    }
}

// ------------------------------------------------------- Linux / other Unix

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    pub fn method() -> &'static str {
        "linux-xdg-autostart"
    }

    fn config_home() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from(".config"))
    }

    fn desktop_path() -> PathBuf {
        config_home().join("autostart").join("lenswright.desktop")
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
             NoDisplay=true\n\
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

    /// Only Windows has a separate system-level switch.
    pub fn disabled_by_system() -> bool {
        false
    }

    pub fn clear_system_disable() -> Result<(), String> {
        Ok(())
    }

    pub fn is_enabled() -> bool {
        desktop_path().is_file()
    }

    pub fn registered_tokens() -> Option<Vec<String>> {
        let text = fs::read_to_string(desktop_path()).ok()?;
        let tokens = parse_desktop_exec(&text);
        if tokens.is_empty() {
            None
        } else {
            Some(tokens)
        }
    }

    pub fn launcher_info() -> Value {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|| PathBuf::from(".local/share"));
        let path = data_home
            .join("applications")
            .join("eu.lenswright.app.desktop");
        let registered = path.is_file();
        json!({
            "type": "desktop-entry",
            "path": path.display().to_string(),
            "registered": registered,
        })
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

    #[test]
    fn status_reports_registered_and_expected_commands() {
        let v = status(&["--minimized"]);
        assert_eq!(v["supported"], true);
        assert!(v["launcher"]["type"].as_str().is_some());
        // With nothing registered (fresh test process), current must be false
        // and registered_command null rather than a fabricated command.
        let off_in_system = v["disabled_by_system"].as_bool().unwrap_or(false);
        assert!(!(off_in_system && v["enabled"] == true));
        if !off_in_system && !v["enabled"].as_bool().unwrap_or(false) {
            assert_eq!(v["current"], false);
            assert!(v["registered_command"].is_null());
        }
        assert!(v["expected_command"]
            .as_str()
            .is_some_and(|s| !s.is_empty()));
    }

    #[test]
    fn tokenize_keeps_windows_paths_with_spaces_together() {
        let tokens = split_windows_command_line(
            r#""C:\Program Files\Lenswright\lenswright.exe" --minimized --models "D:\AI\Models""#,
        );
        assert_eq!(
            tokens,
            vec![
                r"C:\Program Files\Lenswright\lenswright.exe",
                "--minimized",
                "--models",
                r"D:\AI\Models",
            ]
        );
    }

    #[test]
    fn tokenize_handles_desktop_exec_quoting() {
        let tokens = tokenize_command_line(r#""/opt/Lenswright App/lenswright" "--minimized""#);
        assert_eq!(
            tokens,
            vec!["/opt/Lenswright App/lenswright", "--minimized"]
        );
    }

    #[test]
    fn windows_arguments_survive_quoting() {
        for arg in [
            "",
            "plain",
            "two words",
            r"D:\AI Models\",
            r"\\server\share",
            r#"a "b" c"#,
            r#"x\" y"#,
        ] {
            assert_eq!(
                split_windows_command_line(&quote_windows_arg(arg)),
                vec![arg]
            );
        }
    }

    #[test]
    fn tokenize_undoes_every_desktop_escape() {
        assert_eq!(
            tokenize_command_line(r#""/opt/a\$b\`c\\d\"e" "--minimized""#),
            vec![r#"/opt/a$b`c\d"e"#, "--minimized"]
        );
    }

    #[test]
    fn shell_join_quotes_only_when_needed() {
        let joined = shell_join(&[
            "/opt/Lenswright App/lenswright".to_string(),
            "--minimized".to_string(),
        ]);
        assert_eq!(joined, "\"/opt/Lenswright App/lenswright\" --minimized");
    }

    #[test]
    fn plist_parser_reads_program_arguments() {
        let text = "<plist><dict>\n<key>ProgramArguments</key>\n<array>\n\
                    <string>/Applications/Lenswright.app/Contents/MacOS/lenswright</string>\n\
                    <string>--minimized</string>\n<string>a &amp; b</string>\n</array>\n\
                    <key>RunAtLoad</key><true/></dict></plist>";
        assert_eq!(
            parse_plist_program_arguments(text),
            vec![
                "/Applications/Lenswright.app/Contents/MacOS/lenswright",
                "--minimized",
                "a & b",
            ]
        );
        assert!(parse_plist_program_arguments("<plist/>").is_empty());
    }

    #[test]
    fn desktop_exec_parser_reads_the_exec_line() {
        let text = "[Desktop Entry]\nType=Application\nExec=\"/opt/My App/lenswright\" \"--headless\"\nTerminal=false\n";
        assert_eq!(
            parse_desktop_exec(text),
            vec!["/opt/My App/lenswright", "--headless"]
        );
        assert!(parse_desktop_exec("[Desktop Entry]\n").is_empty());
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
        // The registered value must tokenize back to the same parts.
        let tokens = split_windows_command_line(&cmd);
        assert_eq!(tokens[1], "--minimized");
    }

    #[cfg(windows)]
    #[test]
    fn windows_command_line_round_trips_difficult_paths() {
        let exe = r"\\nas\apps\Lenswright\lenswright.exe";
        let args = [
            "--minimized",
            "--models",
            r"D:\AI Models\",
            "--data-dir",
            r"\\nas\Ján\data",
        ];
        let tokens = split_windows_command_line(&imp::command_line(Path::new(exe), &args));
        let mut expected = vec![exe];
        expected.extend(args);
        assert_eq!(tokens, expected);
    }

    #[cfg(windows)]
    #[test]
    fn a_system_wide_start_menu_entry_counts_as_registered() {
        let root =
            std::env::temp_dir().join(format!("lenswright-start-menu-{}", std::process::id()));
        let (system, user) = (root.join("system"), root.join("user"));
        let found = || imp::start_menu_entry(Some(&system), Some(&user)).unwrap();
        assert!(found().starts_with(&user));
        let link = system.join(r"Microsoft\Windows\Start Menu\Programs\Lenswright\Lenswright.lnk");
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::fs::write(&link, b"").unwrap();
        assert_eq!(found(), link);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn task_manager_switch_is_understood() {
        assert!(super::imp::approval_is_off(&[3, 0, 0, 0]));
        assert!(super::imp::approval_is_off(&[7, 0, 0, 0]));
        assert!(!super::imp::approval_is_off(&[2, 0, 0, 0]));
        assert!(!super::imp::approval_is_off(&[6, 0, 0, 0]));
        assert!(!super::imp::approval_is_off(&[]));
    }

    #[cfg(windows)]
    #[test]
    fn registry_strings_are_read_without_the_console() {
        const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
        let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let root = imp::read_registry_string(HKEY_LOCAL_MACHINE, key, "SystemRoot");
        assert!(root.is_some_and(|r| r.to_lowercase().contains("windows")));
        assert!(imp::read_registry_string(HKEY_LOCAL_MACHINE, key, "no-such-value").is_none());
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
        assert!(text.contains("<key>StandardOutPath</key>"));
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
        // Autostart entries must never show up as a second app in launchers.
        assert!(text.contains("NoDisplay=true"));
    }
}
