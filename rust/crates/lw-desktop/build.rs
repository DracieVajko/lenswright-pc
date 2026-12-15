//! Windows: put WebView2Loader.dll next to the built executable.
//!
//! wry links against WebView2Loader.dll at load time, but the WebView2 runtime
//! installed with Windows 11 does not expose it in the search path. The
//! webview2-com-sys build script produces the x64 DLL inside target/; copying
//! it beside lw-desktop.exe makes `cargo run -p lw-desktop` work directly.

use std::path::{Path, PathBuf};

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out_dir = match std::env::var("OUT_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => return,
    };
    // OUT_DIR = <target>/<profile>/build/lw-desktop-<hash>/out
    let profile_dir = match out_dir.ancestors().nth(3) {
        Some(dir) => dir.to_path_buf(),
        None => return,
    };
    let build_dir = profile_dir.join("build");
    let dll = find_loader(&build_dir);
    match dll {
        Some(source) => {
            let target = profile_dir.join("WebView2Loader.dll");
            if !target.is_file() {
                match std::fs::copy(&source, &target) {
                    Ok(_) => {
                        println!("cargo:warning=WebView2Loader.dll copied next to the executable")
                    }
                    Err(e) => println!("cargo:warning=could not copy WebView2Loader.dll: {e}"),
                }
            }
        }
        None => println!(
            "cargo:warning=WebView2Loader.dll not found in target/; \
             copy it next to lw-desktop.exe before running"
        ),
    }
}

fn find_loader(build_dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(build_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("webview2-com-sys-") {
            continue;
        }
        let candidate = entry
            .path()
            .join("out")
            .join("x64")
            .join("WebView2Loader.dll");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
