//! Desktop integration: app registration and window behavior.
//!
//! Registration makes Lenswright findable by name in the OS search/launcher
//! (Windows Start Menu search, macOS Spotlight, Linux app launcher) and
//! clicking the entry opens the app window — visibly, as a normal launch.
//! Login autostart is a separate entry (`lw_server::autostart`) that starts
//! minimized; the two must not be confused, and a stale launcher entry left
//! behind by an older build path is refreshed here on every launch.

use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "Lenswright";
pub const APP_ID: &str = "eu.lenswright.app";

/// Register (or refresh) the search/launcher entry for this executable and
/// return the registered path. Per platform:
///
/// - Windows: the Start Menu entry under `Programs\Lenswright\`. The system
///   installer registers it in the all-users menu (`%ProgramData%\…`); when
///   that entry already targets this exe it is adopted instead of creating
///   a per-user duplicate, so search shows exactly one entry. Portable /
///   cargo-built copies get the per-user entry (`%APPDATA%\…`). Plus
///   `App Paths` so `lenswright` also resolves by exe name.
/// - Linux: `~/.local/share/applications/eu.lenswright.app.desktop` with
///   hicolor icons, so GNOME/KDE launchers find it.
/// - macOS: a bare binary gets a `~/Applications/Lenswright.app` bundle whose
///   executable is a symlink to this binary (Spotlight finds it); a binary
///   already inside a `.app` bundle is registered by that bundle itself.
pub fn ensure_app_registration(data_dir: &Path) -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "windows")]
    {
        let programs = dirs_next::data_dir()
            .ok_or_else(|| anyhow::anyhow!("no APPDATA directory"))?
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        let system_programs = std::env::var_os("ProgramData").map(|d| {
            PathBuf::from(d)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
        });
        let stamp = data_dir.join("registration.stamp");
        ensure_start_menu_shortcut(&programs, system_programs.as_deref(), &exe, &stamp)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
            })
            .unwrap_or_else(|| PathBuf::from(".local/share"));
        ensure_desktop_entry_at(&data_home, &exe)
    }
    #[cfg(target_os = "macos")]
    {
        let applications = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("Applications");
        ensure_app_bundle_at(&applications, &exe)
    }
    #[cfg(not(any(target_os = "windows", unix)))]
    {
        let _ = data_dir;
        Ok(exe)
    }
}

/// Window class of every winit window. Matching it together with the title
/// keeps other windows called "Lenswright" (an Explorer window showing the
/// install folder, an editor) from being mistaken for the running app.
#[cfg(windows)]
const WINDOW_CLASS: [u16; 13] = {
    let name = *b"Window Class\0";
    let mut wide = [0u16; 13];
    let mut i = 0;
    while i < name.len() {
        wide[i] = name[i] as u16;
        i += 1;
    }
    wide
};

#[cfg(windows)]
fn window_title() -> Vec<u16> {
    APP_NAME.encode_utf16().chain(Some(0)).collect()
}

/// If a Lenswright window already exists (e.g. hidden in the tray), show and
/// focus it instead of starting a second instance. Windows only; other
/// platforms keep the historical behavior.
#[cfg(windows)]
pub fn focus_existing_window() -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut core::ffi::c_void;
        fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
        fn IsWindow(hwnd: *mut core::ffi::c_void) -> i32;
    }
    let hwnd = unsafe { FindWindowW(WINDOW_CLASS.as_ptr(), window_title().as_ptr()) };
    if hwnd.is_null() || unsafe { IsWindow(hwnd) } == 0 {
        return false;
    }
    unsafe {
        // SW_RESTORE (9) for a minimized window, then SW_SHOW (5) for one
        // hidden to the tray, then bring it to the front.
        ShowWindow(hwnd, 9);
        ShowWindow(hwnd, 5);
        SetForegroundWindow(hwnd);
    }
    true
}

#[cfg(not(windows))]
pub fn focus_existing_window() -> bool {
    false
}

/// Whether another copy is running but has no window yet. The window only
/// appears once the server is up, so opening the app twice in a row used to
/// start two copies. Waits for the other copy's window and shows it. When
/// that copy exits meanwhile, this one takes over and returns false.
#[cfg(windows)]
pub fn another_copy_is_starting() -> bool {
    let shown = wait_for_other_copy(
        "Local\\LenswrightDesktop",
        std::time::Duration::from_secs(20),
        focus_existing_window,
    );
    if shown {
        // A copy that starts in the tray hides itself right after creating
        // its window; the user asked to see it, so show it once more.
        std::thread::sleep(std::time::Duration::from_millis(900));
        focus_existing_window();
    }
    shown
}

#[cfg(not(windows))]
pub fn another_copy_is_starting() -> bool {
    false
}

/// Claim the named mutex for the lifetime of this process (Windows releases
/// it on exit, also after a crash). Returns true when another copy owns it.
#[cfg(windows)]
fn wait_for_other_copy(name: &str, limit: std::time::Duration, focus: impl Fn() -> bool) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            attributes: *const core::ffi::c_void,
            owned: i32,
            name: *const u16,
        ) -> *mut core::ffi::c_void;
        fn WaitForSingleObject(handle: *mut core::ffi::c_void, millis: u32) -> u32;
    }
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_ABANDONED: u32 = 0x80;
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the name is NUL-terminated and outlives the call. The handle is
    // kept open on purpose: it is what marks this process as running.
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if mutex.is_null() {
        return false;
    }
    let deadline = std::time::Instant::now() + limit;
    loop {
        // SAFETY: `mutex` is a valid handle owned by this process.
        let wait = unsafe { WaitForSingleObject(mutex, 100) };
        if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
            return false;
        }
        if focus() || std::time::Instant::now() >= deadline {
            return true;
        }
    }
}

/// Minimize the main window (used at startup with --minimized and on close).
#[cfg(windows)]
pub fn minimize_own_window(_ctx: &egui::Context) {
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut core::ffi::c_void;
        fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd: i32) -> i32;
    }
    unsafe {
        let hwnd = FindWindowW(WINDOW_CLASS.as_ptr(), window_title().as_ptr());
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

/// Set once the user picked Quit: from then on closing really closes.
static QUITTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the app is quitting, so a close request must not be cancelled.
pub fn is_quitting() -> bool {
    QUITTING.load(std::sync::atomic::Ordering::SeqCst)
}

/// Mark the app as quitting.
pub fn begin_quit() {
    QUITTING.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Whether closing the window leaves the server running (a setting).
static KEEP_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn keep_running(on: bool) {
    KEEP_RUNNING.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Whether a close request ends the app instead of hiding the window.
pub fn close_ends() -> bool {
    is_quitting() || !KEEP_RUNNING.load(std::sync::atomic::Ordering::SeqCst)
}

static RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Open the app again after it has closed, see [`restart_if_asked`].
pub fn request_restart() {
    RESTART.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Start `exe` again when a restart was asked for. Called last, when the
/// server is stopped and its port is free. `exe` is the path from before an
/// update replaced the file.
pub fn restart_if_asked(exe: &Path, data_dir: &Path) {
    if !RESTART.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let started = std::process::Command::new(exe)
        .arg("--data-dir")
        .arg(data_dir)
        .arg("--restarted")
        .spawn();
    if let Err(e) = started {
        tracing::error!("could not start again: {e}");
    }
}

/// Whether the window is hidden or minimized. Known only on Windows.
static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn hidden() -> bool {
    HIDDEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Native window control. Windows does not repaint a minimized or hidden
/// window, so the egui update loop never sees a close request or a tray click
/// made in that state. These calls work without a repaint.
#[cfg(windows)]
pub mod native_window {
    use core::ffi::c_void;

    use std::sync::atomic::Ordering;

    const WM_SIZE: u32 = 0x05;
    const WM_PAINT: u32 = 0x0F;
    const WM_CLOSE: u32 = 0x10;
    const WM_SHOWWINDOW: u32 = 0x18;
    const WM_TIMER: u32 = 0x0113;
    const SIZE_MINIMIZED: usize = 1;
    const TIMER_ID: usize = 0x4C58;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_SHOWMINNOACTIVE: i32 = 7;
    const SW_RESTORE: i32 = 9;
    const SUBCLASS_ID: usize = 0x4C57;

    type SubclassProc =
        unsafe extern "system" fn(*mut c_void, u32, usize, isize, usize, usize) -> isize;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn IsIconic(hwnd: *mut c_void) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn SetTimer(hwnd: *mut c_void, id: usize, ms: u32, f: *const c_void) -> usize;
        fn KillTimer(hwnd: *mut c_void, id: usize) -> i32;
    }
    #[link(name = "comctl32")]
    extern "system" {
        fn SetWindowSubclass(hwnd: *mut c_void, f: SubclassProc, id: usize, data: usize) -> i32;
        fn DefSubclassProc(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    }

    fn own_window() -> Option<*mut c_void> {
        // SAFETY: both strings are NUL-terminated and outlive the call.
        let hwnd =
            unsafe { FindWindowW(super::WINDOW_CLASS.as_ptr(), super::window_title().as_ptr()) };
        (!hwnd.is_null()).then_some(hwnd)
    }

    /// While the window is hidden or minimized Windows never asks it to paint,
    /// and eframe then waits for the paint without a pause, which takes half a
    /// processor core. So a slow timer asks for it instead.
    unsafe fn follow_visibility(hwnd: *mut c_void, msg: u32, wparam: usize) {
        let hidden = match msg {
            WM_SHOWWINDOW => wparam == 0,
            WM_SIZE => wparam == SIZE_MINIMIZED,
            _ => return,
        };
        if super::HIDDEN.swap(hidden, Ordering::Relaxed) == hidden {
            return;
        }
        if hidden {
            SetTimer(hwnd, TIMER_ID, 1000, std::ptr::null());
        } else {
            KillTimer(hwnd, TIMER_ID);
        }
    }

    /// Closing hides to the tray (`data` = 1) or minimizes, unless quitting.
    unsafe extern "system" fn on_message(
        hwnd: *mut c_void,
        msg: u32,
        wparam: usize,
        lparam: isize,
        _id: usize,
        data: usize,
    ) -> isize {
        if msg == WM_CLOSE && !super::close_ends() {
            ShowWindow(
                hwnd,
                if data == 1 {
                    SW_HIDE
                } else {
                    SW_SHOWMINNOACTIVE
                },
            );
            return 0;
        }
        if msg == WM_TIMER && wparam == TIMER_ID {
            SendMessageW(hwnd, WM_PAINT, 0, 0);
            return 0;
        }
        follow_visibility(hwnd, msg, wparam);
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    /// Handle closing of `hwnd` natively. Must run on the window's thread.
    pub(super) fn handle_close(hwnd: *mut c_void, has_tray: bool) -> bool {
        // SAFETY: Windows rejects invalid handles and other threads' windows.
        unsafe { SetWindowSubclass(hwnd, on_message, SUBCLASS_ID, usize::from(has_tray)) != 0 }
    }

    /// Handle closing of the main window natively.
    pub fn install(has_tray: bool) -> bool {
        own_window().is_some_and(|hwnd| handle_close(hwnd, has_tray))
    }

    pub fn show() {
        if let Some(hwnd) = own_window() {
            // SAFETY: plain window calls; a stale handle only makes them fail.
            unsafe {
                // Restoring a window that is not minimized would un-maximize it.
                let minimized = IsIconic(hwnd) != 0;
                ShowWindow(hwnd, if minimized { SW_RESTORE } else { SW_SHOW });
                SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn hide() {
        if let Some(hwnd) = own_window() {
            // SAFETY: see `show`.
            unsafe { ShowWindow(hwnd, SW_HIDE) };
        }
    }

    /// Quit the app. The window is shown first because eframe only finishes
    /// closing while it can repaint.
    pub fn quit() {
        super::begin_quit();
        show();
        if let Some(hwnd) = own_window() {
            // SAFETY: see `show`.
            unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[link(name = "user32")]
        extern "system" {
            #[allow(clippy::too_many_arguments)]
            fn CreateWindowExW(
                ex_style: u32,
                class: *const u16,
                title: *const u16,
                style: u32,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                parent: *mut c_void,
                menu: *mut c_void,
                instance: *mut c_void,
                param: *mut c_void,
            ) -> *mut c_void;
            fn IsWindow(hwnd: *mut c_void) -> i32;
            fn IsWindowVisible(hwnd: *mut c_void) -> i32;
        }

        #[test]
        fn closing_a_minimized_window_hides_it_and_quit_closes_it() {
            const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let title: Vec<u16> = "lw-close-test\0".encode_utf16().collect();
            let null = std::ptr::null_mut();
            unsafe {
                let hwnd = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    200,
                    100,
                    null,
                    null,
                    null,
                    null,
                );
                assert!(!hwnd.is_null());
                assert!(handle_close(hwnd, true));
                ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
                assert_ne!(IsWindowVisible(hwnd), 0);

                SendMessageW(hwnd, WM_CLOSE, 0, 0);
                assert_ne!(IsWindow(hwnd), 0, "closing must keep the app alive");
                assert_eq!(IsWindowVisible(hwnd), 0, "closing must hide the window");

                super::super::begin_quit();
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
                assert_eq!(IsWindow(hwnd), 0, "quitting must really close");
            }
        }
    }
}

/// Re-register the login autostart entry when it exists but does not match
/// this executable + arguments (an entry from an older build path would
/// start a stale app). Runs on every platform; `args` must be the same list
/// the Settings toggle registers (see `server::autostart_args`).
pub fn heal_autostart(exe: &Path, args: &[String]) {
    if !lw_server::autostart::is_enabled() {
        return;
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    if lw_server::autostart::is_current(exe, &refs) {
        return;
    }
    match lw_server::autostart::enable_with(exe, &refs) {
        Ok(()) => tracing::info!("autostart entry refreshed → {}", exe.display()),
        Err(e) => tracing::warn!("could not refresh the autostart entry: {e}"),
    }
}

// ------------------------------------------------------------------ Windows

/// What the shortcut must point at, for the stamp comparison.
#[allow(dead_code)]
pub(crate) fn shortcut_stamp(exe: &Path) -> String {
    format!("{}|", exe.display())
}

/// Whether the stamp file matches `want` (i.e. a previous launch already
/// verified/created the entry for exactly this executable).
#[allow(dead_code)]
pub(crate) fn stamp_matches(stamp_file: &Path, want: &str) -> bool {
    match std::fs::read_to_string(stamp_file) {
        Ok(have) => have.trim() == want.trim(),
        Err(_) => false,
    }
}

/// Whether the Start Menu shortcut must be (re)created: missing, or the
/// stamp does not match the current executable.
#[allow(dead_code)]
pub(crate) fn shortcut_needs_update(lnk: &Path, stamp_file: &Path, want: &str) -> bool {
    !lnk.is_file() || !stamp_matches(stamp_file, want)
}

#[cfg(target_os = "windows")]
fn register_app_paths(exe: &Path) {
    let Some(file_name) = exe.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };
    let key = format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\{file_name}");
    let exe_str = exe.display().to_string();
    let dir_str = exe
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    for args in [
        vec!["add", &key, "/ve", "/t", "REG_SZ", "/d", &exe_str, "/f"],
        vec![
            "add", &key, "/v", "Path", "/t", "REG_SZ", "/d", &dir_str, "/f",
        ],
    ] {
        match lw_engine::quiet("reg").args(&args).output() {
            Ok(out) if out.status.success() => {}
            Ok(out) => tracing::warn!(
                "App Paths registration failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
            Err(e) => tracing::warn!("cannot run reg.exe: {e}"),
        }
    }
}

#[cfg(target_os = "windows")]
fn write_stamp(stamp_file: &Path, want: &str) -> anyhow::Result<()> {
    if let Some(parent) = stamp_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(stamp_file, want)?;
    Ok(())
}

/// Read a shortcut's target path via the Windows Script Host. Only called
/// when the stamp is stale (first launch after a system-wide install, or
/// after the exe moved) — never on the hot path of an unchanged install.
#[cfg(target_os = "windows")]
fn read_lnk_target(lnk: &Path) -> Option<String> {
    let lnk_str = lnk.display().to_string().replace('\'', "''");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk_str}'); $s.TargetPath"
    );
    let out = lw_engine::quiet("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let target = text.trim();
    if target.is_empty() {
        None
    } else {
        Some(target.to_string())
    }
}

#[cfg(target_os = "windows")]
pub fn ensure_start_menu_shortcut(
    programs: &Path,
    system_programs: Option<&Path>,
    exe: &Path,
    stamp_file: &Path,
) -> anyhow::Result<PathBuf> {
    // Migrate the pre-folder entry: older builds dropped the .lnk directly
    // in Programs, which would show up in search as a duplicate.
    let legacy = programs.join(format!("{APP_NAME}.lnk"));
    if legacy.is_file() {
        let _ = std::fs::remove_file(&legacy);
        tracing::info!("removed legacy Start Menu shortcut at {}", legacy.display());
    }
    let user_lnk = programs.join(APP_NAME).join(format!("{APP_NAME}.lnk"));
    let system_lnk = system_programs.map(|p| p.join(APP_NAME).join(format!("{APP_NAME}.lnk")));
    let want = shortcut_stamp(exe);
    let exe_plain = exe.display().to_string();

    // The stamp matches this exe: a previous launch already verified or
    // created the entry for exactly this path. Reuse whichever entry exists
    // (system-wide installer entry, or our per-user one) — no duplicate.
    if stamp_matches(stamp_file, &want) {
        if user_lnk.is_file() {
            register_app_paths(exe);
            return Ok(user_lnk);
        }
        if let Some(sys) = &system_lnk {
            if sys.is_file() {
                register_app_paths(exe);
                return Ok(sys.clone());
            }
        }
    }

    // No valid stamp yet: if the system-wide installer entry already targets
    // this exe, adopt it (and stamp it) instead of adding a second per-user
    // entry that would duplicate it in Windows search.
    if let Some(sys) = &system_lnk {
        if sys.is_file() {
            if let Some(target) = read_lnk_target(sys) {
                if target.to_lowercase() == exe_plain.to_lowercase() {
                    // Upgrade path: a per-user shortcut from a previous
                    // per-user install (old exe path) would duplicate this
                    // entry in search — remove it when it points elsewhere.
                    if user_lnk.is_file() {
                        if let Some(old) = read_lnk_target(&user_lnk) {
                            if old.to_lowercase() != exe_plain.to_lowercase() {
                                let _ = std::fs::remove_file(&user_lnk);
                                tracing::info!(
                                    "removed outdated per-user shortcut {}",
                                    user_lnk.display()
                                );
                            }
                        }
                    }
                    write_stamp(stamp_file, &want)?;
                    register_app_paths(exe);
                    return Ok(sys.clone());
                }
            }
        }
    }

    // Create (or refresh) the per-user shortcut.
    let group = programs.join(APP_NAME);
    std::fs::create_dir_all(&group)?;
    let shortcut_path = user_lnk;

    // Create the .lnk through the Windows Script Host (no extra crate).
    // No arguments: clicking the entry in search opens the app window.
    // (Login autostart is the separate --minimized entry.)
    let exe_str = exe.display().to_string().replace('\'', "''");
    let work_dir = exe
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
        .replace('\'', "''");
    let icon_str = {
        let ico = exe
            .parent()
            .map(|p| p.join("lenswright.ico"))
            .filter(|p| p.is_file());
        match ico {
            Some(p) => p.display().to_string().replace('\'', "''"),
            None => format!("{exe_str},0"),
        }
    };
    let lnk_str = shortcut_path.display().to_string().replace('\'', "''");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk_str}');\
         $s.TargetPath='{exe_str}';\
         $s.WorkingDirectory='{work_dir}';\
         $s.Arguments='';\
         $s.Description='Lenswright - Local AI workbench';\
         $s.IconLocation='{icon_str}';\
         $s.Save()"
    );
    let status = lw_engine::quiet("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .map_err(|e| anyhow::anyhow!("cannot run powershell: {e}"))?;
    if !status.success() {
        return Err(anyhow::anyhow!(
            "powershell exit {} while creating the Start Menu shortcut",
            status.code().unwrap_or(-1)
        ));
    }
    write_stamp(stamp_file, &want)?;
    tracing::info!(
        "Start Menu shortcut → {} (opens {})",
        shortcut_path.display(),
        exe.display()
    );
    register_app_paths(exe);
    Ok(shortcut_path)
}

// ------------------------------------------------------------------- Linux

/// Desktop-entry quoting for `Exec=` (mirrors the autostart entry writer).
#[allow(dead_code)]
fn quote_exec(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$");
    format!("\"{escaped}\"")
}

/// The launcher `.desktop` entry: searchable by name/keywords in GNOME, KDE
/// and other launchers, and clicking it opens the app window.
#[allow(dead_code)]
pub(crate) fn launcher_desktop_text(exe: &Path, icon: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name={APP_NAME}\n\
         GenericName=Local AI Workbench\n\
         Comment=Local AI workbench: image generation, OCR, transcription, upscaling\n\
         Exec={}\n\
         Icon={}\n\
         Terminal=false\n\
         Categories=Utility;Graphics;\n\
         Keywords=lenswright;ai;image;ocr;transcription;upscale;chat;\n\
         StartupNotify=true\n\
         StartupWMClass=lenswright\n",
        quote_exec(&exe.display().to_string()),
        icon.display(),
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
const HICOLOR_ICONS: &[(u32, &[u8])] = &[
    (
        16,
        include_bytes!("../../../../assets/icon/lenswright.16.png"),
    ),
    (
        32,
        include_bytes!("../../../../assets/icon/lenswright.32.png"),
    ),
    (
        48,
        include_bytes!("../../../../assets/icon/lenswright.48.png"),
    ),
    (
        64,
        include_bytes!("../../../../assets/icon/lenswright.64.png"),
    ),
    (
        128,
        include_bytes!("../../../../assets/icon/lenswright.128.png"),
    ),
    (
        256,
        include_bytes!("../../../../assets/icon/lenswright.256.png"),
    ),
    (
        512,
        include_bytes!("../../../../assets/icon/lenswright.512.png"),
    ),
];

#[cfg(all(unix, not(target_os = "macos")))]
pub fn ensure_desktop_entry_at(data_home: &Path, exe: &Path) -> anyhow::Result<PathBuf> {
    let applications = data_home.join("applications");
    std::fs::create_dir_all(&applications)?;
    let mut icon256: Option<PathBuf> = None;
    for (size, bytes) in HICOLOR_ICONS {
        let dir = data_home
            .join("icons")
            .join("hicolor")
            .join(format!("{size}x{size}"))
            .join("apps");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("lenswright.png");
        let stale = std::fs::read(&path)
            .map(|b| b.as_slice() != *bytes)
            .unwrap_or(true);
        if stale {
            std::fs::write(&path, bytes)?;
        }
        if *size == 256 {
            icon256 = Some(path);
        }
    }
    let icon = icon256.unwrap_or_else(|| exe.with_extension("png"));
    let desktop_path = applications.join(format!("{APP_ID}.desktop"));
    let text = launcher_desktop_text(exe, &icon);
    let stale = std::fs::read_to_string(&desktop_path)
        .map(|have| have != text)
        .unwrap_or(true);
    if stale {
        std::fs::write(&desktop_path, &text)?;
        tracing::info!(
            "launcher entry → {} (opens {})",
            desktop_path.display(),
            exe.display()
        );
    }
    // Refresh the launcher/icon caches so the entry appears without a
    // re-login. Best effort: missing tools are fine.
    let _ = lw_engine::quiet("gtk-update-icon-cache")
        .args(["-f", "-t"])
        .arg(data_home.join("icons").join("hicolor"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let _ = lw_engine::quiet("update-desktop-database")
        .arg(&applications)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    Ok(desktop_path)
}

// ------------------------------------------------------------------- macOS

/// The `.app` bundle containing `exe` (`.../Lenswright.app/Contents/MacOS/…`),
/// if any.
#[allow(dead_code)]
pub(crate) fn bundle_containing(exe: &Path) -> Option<PathBuf> {
    exe.ancestors().find_map(|a| {
        let name = a.file_name()?.to_string_lossy();
        if name.ends_with(".app") {
            Some(a.to_path_buf())
        } else {
            None
        }
    })
}

/// Minimal, complete Info.plist for the registered bundle. `with_icon`
/// references `Resources/Lenswright.icns` (copied next to the executable by
/// the release packaging, or the `.app` the user downloaded).
#[allow(dead_code)]
pub(crate) fn app_info_plist(version: &str, with_icon: bool) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let icon = if with_icon {
        "  <key>CFBundleIconFile</key>\n  <string>Lenswright</string>\n"
    } else {
        ""
    };
    let version = esc(version);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20 <key>CFBundleDisplayName</key>\n\
         \x20 <string>{APP_NAME}</string>\n\
         \x20 <key>CFBundleName</key>\n\
         \x20 <string>{APP_NAME}</string>\n\
         \x20 <key>CFBundleIdentifier</key>\n\
         \x20 <string>{APP_ID}</string>\n\
         \x20 <key>CFBundleShortVersionString</key>\n\
         \x20 <string>{version}</string>\n\
         \x20 <key>CFBundleVersion</key>\n\
         \x20 <string>{version}</string>\n\
         \x20 <key>CFBundlePackageType</key>\n\
         \x20 <string>APPL</string>\n\
         \x20 <key>CFBundleExecutable</key>\n\
         \x20 <string>lenswright</string>\n{icon}\
         \x20 <key>LSMinimumSystemVersion</key>\n\
         \x20 <string>10.15</string>\n\
         \x20 <key>NSHighResolutionCapable</key>\n\
         \x20 <true/>\n\
         </dict>\n\
         </plist>\n",
    )
}

#[cfg(target_os = "macos")]
pub fn ensure_app_bundle_at(applications: &Path, exe: &Path) -> anyhow::Result<PathBuf> {
    use std::os::unix::fs::symlink;

    // Already inside a real bundle (official download): Spotlight finds it
    // wherever it lives; nothing to register.
    if let Some(bundle) = bundle_containing(exe) {
        return Ok(bundle);
    }
    let bundle = applications.join(format!("{APP_NAME}.app"));
    let macos_dir = bundle.join("Contents").join("MacOS");
    let resources_dir = bundle.join("Contents").join("Resources");
    std::fs::create_dir_all(&macos_dir)?;
    std::fs::create_dir_all(&resources_dir)?;

    // The bundle executable is a symlink to the running binary, so moving
    // or rebuilding the binary only needs this link refreshed.
    let link = macos_dir.join("lenswright");
    let current = std::fs::read_link(&link).ok();
    if current.as_deref() != Some(exe) {
        if link.symlink_metadata().is_ok() {
            std::fs::remove_file(&link)?;
        }
        symlink(exe, &link)?;
    }

    // Icon: copy lenswright.icns from beside the binary when packaging put
    // it there (the release .app carries it in Resources already).
    let mut with_icon = false;
    if let Some(dir) = exe.parent() {
        let icns = dir.join("lenswright.icns");
        if icns.is_file() {
            let dest = resources_dir.join("Lenswright.icns");
            let bytes = std::fs::read(&icns)?;
            let stale = std::fs::read(&dest).map(|b| b != bytes).unwrap_or(true);
            if stale {
                std::fs::write(&dest, &bytes)?;
            }
            with_icon = true;
        }
    }

    let plist_path = bundle.join("Contents").join("Info.plist");
    let plist = app_info_plist(env!("CARGO_PKG_VERSION"), with_icon);
    let stale = std::fs::read_to_string(&plist_path)
        .map(|have| have != plist)
        .unwrap_or(true);
    if stale {
        std::fs::write(&plist_path, &plist)?;
        tracing::info!(
            "app bundle → {} (opens {})",
            bundle.display(),
            exe.display()
        );
    }
    // Nudge LaunchServices so Spotlight picks the bundle up immediately.
    let lsregister = "/System/Library/Frameworks/CoreServices.framework/\
                      Frameworks/LaunchServices.framework/Support/lsregister";
    let _ = lw_engine::quiet(lsregister)
        .args(["-f"])
        .arg(&bundle)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_second_copy_waits_for_the_first_ones_window() {
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::time::Duration;
        let name = format!("Local\\LenswrightTest{}", std::process::id());
        let (locked_tx, locked) = std::sync::mpsc::channel();
        let (quit, quit_rx) = std::sync::mpsc::channel::<()>();
        let first = std::thread::spawn({
            let name = name.clone();
            move || {
                assert!(!wait_for_other_copy(&name, Duration::from_secs(1), || {
                    false
                }));
                locked_tx.send(()).unwrap();
                quit_rx.recv().unwrap();
            }
        });
        locked.recv().unwrap();
        // The window shows up only on the third look.
        let looks = AtomicU32::new(0);
        let window = || looks.fetch_add(1, Ordering::SeqCst) == 2;
        assert!(wait_for_other_copy(&name, Duration::from_secs(5), window));
        assert_eq!(looks.load(Ordering::SeqCst), 3);
        // The first copy exits before showing one: this copy takes over.
        quit.send(()).unwrap();
        first.join().unwrap();
        assert!(!wait_for_other_copy(&name, Duration::from_secs(5), || {
            false
        }));
    }

    #[test]
    fn desktop_text_is_searchable_and_opens_the_exe() {
        let text = launcher_desktop_text(
            Path::new("/opt/Lenswright App/lenswright"),
            Path::new("/home/u/.local/share/icons/hicolor/256x256/apps/lenswright.png"),
        );
        assert!(text.contains("Name=Lenswright"));
        assert!(text.contains("Exec=\"/opt/Lenswright App/lenswright\""));
        assert!(
            text.contains("Icon=/home/u/.local/share/icons/hicolor/256x256/apps/lenswright.png")
        );
        assert!(text.contains("Categories=Utility;Graphics;"));
        assert!(text.contains("Keywords=lenswright;"));
        // No file arguments: the app takes none, and launchers must not pass
        // one it would reject.
        assert!(!text.contains("%f") && !text.contains("%F") && !text.contains("%U"));
    }

    #[test]
    fn info_plist_has_identity_keys() {
        let plist = app_info_plist("0.9.3", true);
        assert!(plist.contains("<string>eu.lenswright.app</string>"));
        assert!(plist.contains("<string>Lenswright</string>"));
        assert!(plist.contains("<string>APPL</string>"));
        assert!(plist.contains("<string>0.9.3</string>"));
        assert!(plist.contains("CFBundleIconFile"));
        let no_icon = app_info_plist("0.9.3", false);
        assert!(!no_icon.contains("CFBundleIconFile"));
    }

    #[test]
    fn bundle_containing_finds_the_app_component() {
        let exe = Path::new("/Applications/Lenswright.app/Contents/MacOS/lenswright");
        assert_eq!(
            bundle_containing(exe),
            Some(PathBuf::from("/Applications/Lenswright.app"))
        );
        assert_eq!(bundle_containing(Path::new("/opt/bin/lenswright")), None);
    }

    #[test]
    fn shortcut_stamp_tracks_the_exe_path() {
        let stamp = shortcut_stamp(Path::new(r"C:\Apps\lenswright.exe"));
        assert!(stamp.contains("lenswright.exe"));
        let dir =
            std::env::temp_dir().join(format!("lenswright-desktop-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lnk = dir.join("Lenswright.lnk");
        let stamp_file = dir.join("stamp.txt");
        // Missing shortcut always needs creation.
        assert!(shortcut_needs_update(&lnk, &stamp_file, &stamp));
        std::fs::write(&lnk, b"fake").unwrap();
        std::fs::write(&stamp_file, &stamp).unwrap();
        assert!(!shortcut_needs_update(&lnk, &stamp_file, &stamp));
        // A moved/rebuilt exe (different stamp) must refresh the shortcut.
        let other = shortcut_stamp(Path::new(r"D:\New\lenswright.exe"));
        assert!(shortcut_needs_update(&lnk, &stamp_file, &other));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
