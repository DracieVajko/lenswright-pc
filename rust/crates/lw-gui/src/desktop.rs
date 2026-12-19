//! Desktop integration: Start Menu shortcut and window behavior.
//!
//! A full system-tray icon needs its own winit event loop, which eframe owns;
//! instead the window minimizes on close (the server keeps running) and a
//! Start Menu entry lets the user relaunch it from Windows search.

/// Ensure a Start Menu shortcut exists so Lenswright shows up in Windows
/// search and the apps list (Windows only).
#[cfg(target_os = "windows")]
pub fn ensure_start_menu_shortcut() -> anyhow::Result<()> {
    use std::path::PathBuf;

    let exe_path = std::env::current_exe()?;
    let start_menu: PathBuf = dirs_next::data_dir()
        .ok_or_else(|| anyhow::anyhow!("no APPDATA directory"))?
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs");
    std::fs::create_dir_all(&start_menu)?;
    let shortcut_path = start_menu.join("Lenswright.lnk");
    if shortcut_path.exists() {
        return Ok(());
    }

    // Create the .lnk through the Windows Script Host (no extra crate).
    let exe_str = exe_path.display().to_string().replace('\'', "''");
    let work_dir = exe_path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
        .replace('\'', "''");
    let lnk_str = shortcut_path.display().to_string().replace('\'', "''");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk_str}');\
         $s.TargetPath='{exe_str}';\
         $s.WorkingDirectory='{work_dir}';\
         $s.Arguments='--minimized';\
         $s.Description='Lenswright - Local AI Server';\
         $s.IconLocation='{exe_str},0';\
         $s.Save()"
    );
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .map_err(|e| anyhow::anyhow!("cannot run powershell: {e}"))?;
    if !status.success() {
        return Err(anyhow::anyhow!(
            "powershell exit {} while creating the Start Menu shortcut",
            status.code().unwrap_or(-1)
        ));
    }
    tracing::info!("Created Start Menu shortcut at {}", shortcut_path.display());
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn ensure_start_menu_shortcut() -> anyhow::Result<()> {
    Ok(())
}

/// Minimize the main window (used at startup with --minimized and on close).
#[cfg(windows)]
pub fn minimize_own_window(_ctx: &egui::Context) {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut core::ffi::c_void;
        fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd: i32) -> i32;
    }
    let title: Vec<u16> = "Lenswright\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            // SW_SHOWMINNOACTIVE minimizes without stealing focus.
            ShowWindow(hwnd, 7);
        }
    }
}

#[cfg(not(windows))]
pub fn minimize_own_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
}

/// Re-register the login autostart entry when it is enabled, so it points at
/// this executable (an entry from an older build path starts a stale app that
/// ignores `--minimized`).
#[cfg(target_os = "windows")]
pub fn heal_autostart() {
    if !lw_server::autostart::is_enabled() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Err(e) = lw_server::autostart::enable_with(&exe, &["--minimized"]) {
        tracing::warn!("could not refresh the autostart entry: {e}");
    } else {
        tracing::info!("autostart entry points at {}", exe.display());
    }
}

#[cfg(not(target_os = "windows"))]
pub fn heal_autostart() {}
