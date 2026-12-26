//! Open a file, a folder or a web page with the program the user chose for it.
//!
//! Nothing here goes through a shell, so a file name or an address can never
//! become a command.

use std::ffi::OsStr;
use std::path::Path;

/// Open a web page in the default browser. Only http(s) addresses.
pub fn url(address: &str) -> Result<(), String> {
    if !(address.starts_with("https://") || address.starts_with("http://")) {
        return Err(format!("not a web address: {address}"));
    }
    launch(OsStr::new(address), None)
}

/// Open a file or a folder.
pub fn path(target: &Path) -> Result<(), String> {
    if !target.exists() {
        return Err(format!("{} does not exist", target.display()));
    }
    launch(target.as_os_str(), None)
}

/// Start a Windows installer. It goes through the shell API on purpose: only
/// that can show the administrator prompt an all-users installation needs.
#[cfg(windows)]
pub fn installer(program: &Path, arguments: &str) -> Result<(), String> {
    launch(program.as_os_str(), Some(arguments))
}

#[cfg(windows)]
fn launch(target: &OsStr, arguments: Option<&str>) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            window: isize,
            verb: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    const SW_SHOWNORMAL: i32 = 1;
    let wide = |text: &OsStr| text.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, file) = (wide(OsStr::new("open")), wide(target));
    let parameters = arguments.map(|a| wide(OsStr::new(a)));
    // SAFETY: every string is NUL-terminated and outlives the call; null is
    // allowed for the parameters, the folder and the parent window.
    let code = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values up to 32 are errors; 5 also means "the user said no".
    match code {
        33.. => Ok(()),
        5 => Err("Windows did not allow it (the permission prompt was declined).".into()),
        code => Err(format!("Windows could not open it (error {code}).")),
    }
}

#[cfg(not(windows))]
fn launch(target: &OsStr, _arguments: Option<&str>) -> Result<(), String> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = crate::quiet(opener)
        .arg(target)
        .spawn()
        .map_err(|e| format!("cannot start {opener}: {e}"))?;
    // Collect the exit status later, otherwise it stays as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_and_existing_paths_are_opened() {
        assert!(url("file:///etc/passwd").is_err());
        assert!(url("calc.exe").is_err());
        assert!(path(Path::new("does-not-exist-lw")).is_err());
    }
}
