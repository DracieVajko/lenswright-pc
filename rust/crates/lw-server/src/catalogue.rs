use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::AppState;
use lw_engine::{discover, ModelFile, ModelKind};

#[derive(Clone, Debug, Default)]
pub struct CompatibilityProfile {
    pub total_ram_gb: f64,
    pub free_ram_gb: f64,
    pub free_disk_gb: f64,
    pub thermal: i32,
    pub runtimes: HashSet<String>,
}

const GIB: f64 = 1_073_741_824.0;

/// Drop Windows' verbatim `\\?\` prefix so a canonical path still starts
/// with its drive mount point (`E:\`).
fn logical_path(path: std::path::PathBuf) -> std::path::PathBuf {
    match path.to_str() {
        Some(text) if text.starts_with(r"\\?\") => std::path::PathBuf::from(&text[4..]),
        _ => path,
    }
}

/// Free space on the disk that holds `path`, in GiB.
fn disk_free_gib(path: &Path) -> f64 {
    let probe = logical_path(
        std::fs::canonicalize(path)
            .or_else(|_| std::fs::canonicalize(path.parent().unwrap_or(path)))
            .unwrap_or_else(|_| path.to_path_buf()),
    );
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return 0.0;
    };
    disks
        .iter()
        .filter(|disk| probe.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().components().count())
        .map(|disk| disk.available_space() as f64 / GIB)
        .unwrap_or(0.0)
}

impl CompatibilityProfile {
    pub fn local() -> Self {
        Self::local_for(Path::new("."))
    }

    /// Memory and the free disk that holds `models_dir`. The same code path
    /// runs on Windows, Linux and macOS through `sysinfo`.
    pub fn local_for(models_dir: &Path) -> Self {
        let (total_ram, free_ram) = match sysinfo::System::new() {
            Ok(mut system) => {
                system.refresh_memory();
                (system.total_memory(), system.available_memory())
            }
            Err(_) => (0, 0),
        };
        let mut profile = Self {
            total_ram_gb: total_ram as f64 / GIB,
            free_ram_gb: free_ram as f64 / GIB,
            free_disk_gb: disk_free_gib(models_dir),
            thermal: 0,
            runtimes: HashSet::new(),
        };
        if profile.total_ram_gb <= 0.0 {
            profile.total_ram_gb = 8.0;
            profile.free_ram_gb = 4.0;
        }
        profile
    }

    pub fn evaluate(&self, size_gb: Option<f64>, need_ram: Option<f64>, runtime: &str) -> Value {
        let size = size_gb.unwrap_or(0.0);
        let need = need_ram.unwrap_or(0.0);
        let mut warnings = Vec::new();
        let mut status = "READY";
        if !runtime.is_empty() && !self.runtimes.is_empty() && !self.runtimes.contains(runtime) {
            warnings.push(format!("runtime '{runtime}' is not installed"));
            status = "RUNTIME_MISSING";
        }
        if need > 0.0 && self.free_ram_gb > 0.0 && need > self.free_ram_gb {
            warnings.push(format!(
                "needs {} GB free RAM, only {} GB available",
                need, self.free_ram_gb
            ));
            status = "INSUFFICIENT_MEMORY";
        }
        if size > 0.0 && self.free_disk_gb > 0.0 && size * 1.2 > self.free_disk_gb {
            warnings.push(format!(
                "needs about {} GB free disk, only {} GB available",
                size * 1.2,
                self.free_disk_gb
            ));
            status = "INSUFFICIENT_DISK";
        }
        if self.thermal > 3 {
            warnings.push("device is thermally throttled".into());
        }
        json!({
            "status": status,
            "warnings": warnings,
            "evidence": {
                "total_ram_gb": self.total_ram_gb,
                "free_ram_gb": self.free_ram_gb,
                "free_disk_gb": self.free_disk_gb,
            },
        })
    }
}

#[derive(Clone, Debug)]
pub struct CatalogueEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub tier: String,
    pub size_gb: Option<f64>,
    pub free_ram_target_gb: Option<f64>,
    pub runtime: String,
    pub license: String,
    pub source: String,
    pub local_id: Option<String>,
}

impl CatalogueEntry {
    pub fn to_json(&self, profile: &CompatibilityProfile) -> Value {
        let fit = profile.evaluate(self.size_gb, self.free_ram_target_gb, &self.runtime);
        json!({
            "id": self.id,
            "model_id": self.id,
            "name": self.name,
            "category": self.category,
            "tier": self.tier,
            "download_gb": self.size_gb,
            "free_ram_target_gb": self.free_ram_target_gb,
            "runtime": self.runtime,
            "license": self.license,
            "source": self.source,
            "local_id": self.local_id,
            "catalogue_only": true,
            "installable": false,
            "installed": false,
            "compatibility": fit,
        })
    }
}

pub fn builtin(installed: &[ModelFile]) -> Vec<CatalogueEntry> {
    let ids: HashMap<&str, &ModelFile> = installed.iter().map(|m| (m.id.as_str(), m)).collect();
    let link = |id: &str| ids.get(id).map(|m| m.id.clone());
    vec![
        CatalogueEntry {
            id: "sd15-mobile".into(),
            name: "Stable Diffusion 1.5 (mobile)".into(),
            category: "image_generation".into(),
            tier: "A".into(),
            size_gb: Some(2.0),
            free_ram_target_gb: Some(4.0),
            runtime: "stable-diffusion.cpp".into(),
            license: "CreativeML OpenRAIL-M".into(),
            source: "OpenBMB snapshot".into(),
            local_id: link("lcm-sd15-onnx"),
        },
        CatalogueEntry {
            id: "sdxl-mobile".into(),
            name: "SDXL (mobile experimental)".into(),
            category: "image_generation".into(),
            tier: "C".into(),
            size_gb: Some(6.9),
            free_ram_target_gb: Some(10.0),
            runtime: "stable-diffusion.cpp".into(),
            license: "CreativeML OpenRAIL-M".into(),
            source: "OpenBMB snapshot".into(),
            local_id: link("minicpm-v47-35b-les"),
        },
        CatalogueEntry {
            id: "minicpm-v47-35b-a3b".into(),
            name: "MiniCPM-V 4.7 35B-A3B (LES)".into(),
            category: "vision_language".into(),
            tier: "A".into(),
            size_gb: Some(16.6),
            free_ram_target_gb: Some(12.0),
            runtime: "llama.cpp-omni".into(),
            license: "Apache-2.0".into(),
            source: "LComni/LCO-MiniCPM-V-4.7-35B-A3B-gguf".into(),
            local_id: link("minicpm-v47-35b-les"),
        },
        CatalogueEntry {
            id: "qwen4-35b-a3b".into(),
            name: "Qwen4-35B-A3B NVFP4 (research)".into(),
            category: "vision_language".into(),
            tier: "C".into(),
            size_gb: Some(46.9),
            free_ram_target_gb: Some(12.0),
            runtime: "llama.cpp-omni".into(),
            license: "Apache-2.0".into(),
            source: "RadixArk/Qwen4-35B-A3B-NVFP4".into(),
            local_id: None,
        },
        CatalogueEntry {
            id: "qwythos-9b-1m".into(),
            name: "Qwythos-9B 1M (research)".into(),
            category: "vision_language".into(),
            tier: "B".into(),
            size_gb: Some(5.5),
            free_ram_target_gb: Some(8.0),
            runtime: "llama.cpp-omni".into(),
            license: "Apache-2.0".into(),
            source: "empero-ai/Qwythos-9B-Claude-Mythos-5-1M".into(),
            local_id: None,
        },
    ]
}

pub fn device_profile(profile: &CompatibilityProfile) -> Value {
    json!({
        "device": "pc",
        "total_ram_gb": profile.total_ram_gb,
        "available_ram_gb": profile.free_ram_gb,
        "free_disk_gb": profile.free_disk_gb,
        "thermal": profile.thermal,
        "runtimes": profile.runtimes.iter().collect::<Vec<_>>(),
    })
}

pub fn catalogue_json(state: &AppState, profile: &CompatibilityProfile) -> Value {
    let installed = discover(&state.models_dir);
    let entries: Vec<Value> = builtin(&installed)
        .iter()
        .map(|e| e.to_json(profile))
        .collect();
    json!({
        "object": "list",
        "data": entries,
        "categories": ["image_generation", "vision_language"],
        "snapshot_date": "2026-12-09",
    })
}

pub fn installed_json(state: &AppState, profile: &CompatibilityProfile) -> Value {
    let files = discover(&state.models_dir);
    let data: Vec<Value> = files
        .iter()
        .map(|m| {
            let (need, runtime) = match m.kind {
                ModelKind::Les => (12.0, "llama.cpp-omni"),
                ModelKind::Diffusion => (8.0, "stable-diffusion.cpp"),
                ModelKind::Other => (1.0, ""),
            };
            let size = m.size_bytes as f64 / 1_000_000_000.0;
            json!({
                "id": m.id,
                "kind": m.kind.as_str(),
                "size_mb": m.size_bytes / 1_000_000,
                "installed": true,
                "engine": runtime,
                "compatibility": profile.evaluate(Some(size), Some(need), runtime),
            })
        })
        .collect();
    json!({"object": "list", "data": data})
}

/// One `/v1/models` row with the memory/fit fields the UI shows per model.
pub fn model_json(m: &ModelFile, profile: &CompatibilityProfile) -> Value {
    let (need_gb, runtime) = match m.kind {
        ModelKind::Les => (12.0, "llama.cpp-omni"),
        ModelKind::Diffusion => (8.0, "stable-diffusion.cpp"),
        ModelKind::Other => (1.0, ""),
    };
    let size_gb = m.size_bytes as f64 / 1_000_000_000.0;
    json!({
        "id": m.id,
        "object": "model",
        "kind": m.kind.as_str(),
        "size_mb": m.size_bytes / 1_000_000,
        "file": m.path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        "engine": runtime,
        "estimated_ram_gb": need_gb,
        "compatibility": profile.evaluate(Some(size_gb), Some(need_gb), runtime),
    })
}

pub fn find_path(root: &Path, local_id: &str) -> Option<PathBuf> {
    let safe = local_id.trim().trim_start_matches('/').replace('\\', "/");
    if safe.split('/').any(|c| c == ".." || c.is_empty()) {
        return None;
    }
    let path = root.join(&safe);
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> CompatibilityProfile {
        CompatibilityProfile {
            total_ram_gb: 16.0,
            free_ram_gb: 12.0,
            free_disk_gb: 100.0,
            thermal: 0,
            runtimes: HashSet::new(),
        }
    }

    #[test]
    fn evaluates_memory_disk_and_thermal() {
        let p = profile();
        assert_eq!(p.evaluate(Some(2.0), Some(4.0), "")["status"], "READY");
        assert_eq!(
            p.evaluate(Some(2.0), Some(20.0), "")["status"],
            "INSUFFICIENT_MEMORY"
        );
        assert_eq!(
            p.evaluate(Some(200.0), None, "")["status"],
            "INSUFFICIENT_DISK"
        );
        let mut with_runtime = profile();
        with_runtime.runtimes.insert("litertlm".into());
        assert_eq!(
            with_runtime.evaluate(None, None, "sd.cpp")["status"],
            "RUNTIME_MISSING"
        );
        let hot = CompatibilityProfile {
            thermal: 4,
            ..profile()
        };
        assert_eq!(hot.evaluate(None, None, "")["status"], "READY");
        assert!(hot.evaluate(None, None, "")["warnings"][0]
            .as_str()
            .unwrap()
            .contains("thermally"));
    }

    #[test]
    fn catalogue_links_to_installed_models() {
        let installed = vec![ModelFile {
            id: "lcm-sd15-onnx".into(),
            path: PathBuf::from("x"),
            kind: ModelKind::Diffusion,
            size_bytes: 100,
        }];
        let entries = builtin(&installed);
        let sd15 = entries.iter().find(|e| e.id == "sd15-mobile").unwrap();
        assert_eq!(sd15.local_id.as_deref(), Some("lcm-sd15-onnx"));
        let research = entries.iter().find(|e| e.id == "qwen4-35b-a3b").unwrap();
        assert!(research.local_id.is_none());
        assert_eq!(research.size_gb, Some(46.9));
    }

    #[test]
    fn model_rows_carry_memory_and_fit() {
        let m = ModelFile {
            id: "minicpm.gguf".into(),
            path: PathBuf::from("minicpm.gguf"),
            kind: ModelKind::Les,
            size_bytes: 15_500_000_000,
        };
        let row = model_json(&m, &profile());
        assert_eq!(row["kind"], "les");
        assert_eq!(row["engine"], "llama.cpp-omni");
        assert_eq!(row["estimated_ram_gb"], 12.0);
        assert_eq!(row["compatibility"]["status"], "READY");
        assert!(
            row["compatibility"]["evidence"]["free_ram_gb"]
                .as_f64()
                .unwrap()
                > 0.0
        );
    }

    #[test]
    fn find_path_rejects_traversal() {
        let dir = std::env::temp_dir().join("lw-catalog-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.gguf"), b"x").unwrap();
        assert!(find_path(&dir, "a.gguf").is_some());
        assert!(find_path(&dir, "../secret").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn verbatim_windows_paths_keep_their_drive() {
        let verbatim = std::path::PathBuf::from(r"\\?\E:\models\x.gguf");
        assert_eq!(
            logical_path(verbatim),
            std::path::PathBuf::from(r"E:\models\x.gguf")
        );
        let plain = std::path::PathBuf::from("/tmp/models");
        assert_eq!(logical_path(plain.clone()), plain);
    }

    #[test]
    fn local_for_reads_memory_and_disk_on_every_platform() {
        let profile = CompatibilityProfile::local_for(Path::new("."));
        assert!(profile.total_ram_gb > 0.0);
        assert!(profile.free_ram_gb >= 0.0);
        assert!(profile.free_ram_gb <= profile.total_ram_gb);
        assert!(profile.free_disk_gb >= 0.0);
    }
}
