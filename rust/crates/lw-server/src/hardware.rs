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

/// `LENSWRIGHT_NPU=0|false|off` disables NPU detection explicitly.
fn npu_disabled_by_env(value: Option<&str>) -> bool {
    matches!(
        value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("0") | Some("false") | Some("off") | Some("no")
    )
}

/// Whether an AMD Ryzen AI NPU is present on this machine.
///
/// The NPU is an optional helper accelerator: on Windows the Ryzen AI runtime
/// installs under `C:\Program Files\RyzenAI` (or `RYZEN_AI_INSTALLATION_PATH`),
/// on Linux the amdxdna driver exposes `/dev/accel`. Everything else reports
/// false, so no other platform changes behaviour.
pub fn npu_present() -> bool {
    if npu_disabled_by_env(std::env::var("LENSWRIGHT_NPU").ok().as_deref()) {
        return false;
    }
    if cfg!(windows) {
        let root = std::env::var("RYZEN_AI_INSTALLATION_PATH")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("C:/Program Files/RyzenAI"));
        root.is_dir()
    } else if cfg!(target_os = "linux") {
        std::path::Path::new("/dev/accel").is_dir() || std::path::Path::new("/dev/xdna").is_dir()
    } else {
        false
    }
}

pub fn summary() -> Value {
    json!({
        "platform": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "accelerator": accelerator(),
        "npu": npu_present(),
        "npu_hint": if npu_present() {
            "AMD Ryzen AI NPU found; ONNX INT8 models can use it with LENSWRIGHT_NPU=1 (see docs/AMD.md)"
        } else {
            ""
        },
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
    fn npu_env_disable_is_honored() {
        assert!(npu_disabled_by_env(Some("0")));
        assert!(npu_disabled_by_env(Some(" OFF ")));
        assert!(!npu_disabled_by_env(Some("1")));
        assert!(!npu_disabled_by_env(None));
    }

    #[test]
    fn summary_reports_this_machine_honestly() {
        let summary = summary();
        assert!(summary["accelerator"].is_string());
        assert!(summary["cpu_threads"].as_u64().unwrap() >= 1);
        assert_eq!(summary["platform"], std::env::consts::OS);
    }
}
