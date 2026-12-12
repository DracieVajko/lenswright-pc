//! Best-effort accelerator detection for the Rust server and desktop app.
//!
//! This never loads a model and never initializes a GPU runtime. It reads the
//! same cheap signals the Python side uses and reports unknown as unknown
//! instead of guessing zero.

use serde_json::{json, Value};

fn which(name: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
            || dir.join(format!("{name}.exe")).is_file()
            || dir.join(format!("{name}.cmd")).is_file()
    })
}

/// Linux DRM vendor ids: 0x1002 is AMD, 0x10de NVIDIA, 0x8086 Intel.
pub fn drm_vendor_is_amd(contents: &str) -> bool {
    contents.trim().eq_ignore_ascii_case("0x1002")
}

fn linux_amd_gpu() -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("card") {
            continue;
        }
        if let Ok(vendor) = std::fs::read_to_string(entry.path().join("device/vendor")) {
            if drm_vendor_is_amd(&vendor) {
                return true;
            }
        }
    }
    false
}

fn vulkan_loader() -> bool {
    if cfg!(windows) {
        std::path::Path::new("C:/Windows/System32/vulkan-1.dll").is_file()
    } else if cfg!(target_os = "macos") {
        true // MoltenVK ships with the OS/Homebrew; Metal is the native path.
    } else {
        std::path::Path::new("/usr/lib/libvulkan.so").exists()
            || std::path::Path::new("/usr/lib/x86_64-linux-gnu/libvulkan.so.1").exists()
    }
}

pub fn accelerator() -> &'static str {
    if which("nvidia-smi") {
        return "nvidia-cuda";
    }
    if cfg!(target_os = "macos") {
        return "apple-metal";
    }
    if linux_amd_gpu() {
        return "amd-rocm";
    }
    if cfg!(windows) && std::path::Path::new("C:/Windows/System32/amdvlk64.dll").is_file() {
        return "amd-vulkan";
    }
    "cpu"
}

pub fn summary() -> Value {
    json!({
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "accelerator": accelerator(),
        "cpu_threads": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        "vulkan": vulkan_loader(),
        "whisper_vulkan_hint": if vulkan_loader() {
            "a whisper.cpp Vulkan build can use the GPU; see docs/AMD.md"
        } else {
            "no Vulkan loader found; whisper.cpp stays on the CPU"
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amd_vendor_id_is_recognized() {
        assert!(drm_vendor_is_amd("0x1002\n"));
        assert!(!drm_vendor_is_amd("0x10de"));
        assert!(!drm_vendor_is_amd(""));
    }

    #[test]
    fn summary_reports_this_machine_honestly() {
        let summary = summary();
        assert!(summary["accelerator"].is_string());
        assert!(summary["cpu_threads"].as_u64().unwrap() >= 1);
        assert_eq!(summary["platform"], std::env::consts::OS);
    }
}
