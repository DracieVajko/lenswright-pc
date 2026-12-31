//! Model catalogue: one unified list for PC and Android.
//!
//! The curated metadata lives in `data/catalogue/` as JSON snapshots
//! (`pc_catalogue.json`, `android_catalogue.json`), an `additions.json`
//! overlay and `aliases.json`. This module embeds those files at build time,
//! merges them by id and exposes the union through `/v1/catalogue/models`, so
//! the PC server and the Android app describe the same models with the same
//! ids, sizes, licences and download links.
//!
//! Each entry is rated against the current machine with
//! [`CompatibilityProfile`]: RAM, free disk and the runtime it needs, so a
//! model shows whether it fits *this* device instead of claiming it always
//! runs.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::AppState;
use lw_engine::{discover, ModelFile, ModelKind};

/// Curated catalogue snapshots, merged at runtime.
const PC_CATALOGUE: &str = include_str!("../../../../data/catalogue/pc_catalogue.json");
const ANDROID_CATALOGUE: &str = include_str!("../../../../data/catalogue/android_catalogue.json");
const ADDITIONS: &str = include_str!("../../../../data/catalogue/additions.json");
const ALIASES: &str = include_str!("../../../../data/catalogue/aliases.json");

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

/// Addresses of this computer in its networks, with the name of the network
/// card. Which one another device can reach depends on the network it is in.
pub fn network_addresses() -> Vec<(std::net::Ipv4Addr, String)> {
    let Ok(networks) = sysinfo::Networks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut found: Vec<_> = networks
        .iter()
        .flat_map(|(card, data)| {
            data.ip_networks().iter().filter_map(|net| match net.addr {
                std::net::IpAddr::V4(ip) => Some((ip, card.to_string_lossy().into_owned())),
                std::net::IpAddr::V6(_) => None,
            })
        })
        .filter(|(ip, _)| !ip.is_loopback() && !ip.is_unspecified() && !ip.is_link_local())
        .collect();
    found.sort();
    found.dedup();
    found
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

    /// Profile for a running server: marks the engines it is configured with
    /// (sd-cli, llama-mtmd-cli, whisper-cli) as available runtimes.
    pub fn for_state(state: &AppState) -> Self {
        let mut profile = Self::local_for(&state.models_dir);
        if state.sd_cli_path().is_some() {
            profile.runtimes.insert("stable-diffusion.cpp".into());
        }
        if state.les_cli_path().is_some() {
            profile.runtimes.insert("llama.cpp-omni".into());
        }
        if state.whisper_cli_path().is_some() {
            profile.runtimes.insert("whisper.cpp".into());
        }
        profile
    }

    pub fn evaluate(&self, size_gb: Option<f64>, need_ram: Option<f64>, runtime: &str) -> Value {
        let size = size_gb.unwrap_or(0.0);
        let need = need_ram.unwrap_or(0.0);
        let mut warnings = Vec::new();
        let mut status = "READY";
        // Catalogue `runtime` fields are free-text (e.g. "Diffusers; CUDA..."),
        // so only single-token runtime ids are checked against the installed set.
        let runtime_id = !runtime.is_empty()
            && runtime.len() <= 40
            && !runtime
                .chars()
                .any(|c| c.is_whitespace() || c == ',' || c == ';');
        if runtime_id && !self.runtimes.is_empty() && !self.runtimes.contains(runtime) {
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

/// One record as stored in the catalogue JSON files. Every field except `id`
/// is optional because the PC and Android snapshots carry different keys.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
struct RawRecord {
    id: String,
    name: Option<String>,
    category: Option<String>,
    tier: Option<String>,
    role: Option<String>,
    params: Option<String>,
    download_gb: Option<f64>,
    download_note: Option<String>,
    ram_min_gb: Option<f64>,
    ram_recommended_gb: Option<f64>,
    vram_min_gb: Option<f64>,
    vram_recommended_gb: Option<f64>,
    free_ram_target_gb: Option<f64>,
    total_ram_class: Option<String>,
    runtime: Option<String>,
    license: Option<String>,
    source: Option<String>,
    download_url: Option<String>,
    code_url: Option<String>,
    compatibility: Option<String>,
    recommendation: Option<String>,
    platform: Option<String>,
    installable: Option<bool>,
    catalogue_only: Option<bool>,
    runtime_state: Option<String>,
    verified: Option<Value>,
    verified_bool: Option<bool>,
    verified_date: Option<String>,
    pc_fit: Option<String>,
    android_fit: Option<String>,
    /// Human-readable purpose of the model (what it is for).
    description: Option<String>,
    /// Languages supported / notes about language coverage.
    languages: Option<String>,
    /// Short "good for" summary.
    use_for: Option<String>,
    /// Extra practical notes (hardware, caveats).
    notes: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
struct CatalogueFile {
    records: Vec<RawRecord>,
    updated: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
struct AliasFile {
    aliases: Vec<AliasRecord>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(default)]
struct AliasRecord {
    local_id: String,
    catalogue_id: String,
    platform: Option<String>,
    relation: Option<String>,
}

/// A merged catalogue entry with the fields the API exposes.
#[derive(Clone, Debug)]
pub struct CatalogueEntry {
    pub id: String,
    pub name: String,
    pub category: String,
    pub tier: String,
    pub role: Option<String>,
    pub params: Option<String>,
    pub size_gb: Option<f64>,
    pub download_note: Option<String>,
    pub ram_min_gb: Option<f64>,
    pub ram_recommended_gb: Option<f64>,
    pub vram_min_gb: Option<f64>,
    pub vram_recommended_gb: Option<f64>,
    pub free_ram_target_gb: Option<f64>,
    pub total_ram_class: Option<String>,
    pub runtime: String,
    pub license: String,
    pub source: String,
    pub download_url: Option<String>,
    pub code_url: Option<String>,
    /// "pc", "android" or both.
    pub platforms: Vec<String>,
    pub compatibility_text: Option<String>,
    pub recommendation: Option<String>,
    pub runtime_state: Option<String>,
    pub verified: Option<Value>,
    pub verified_date: Option<String>,
    pub pc_fit: Option<String>,
    pub android_fit: Option<String>,
    /// Human-readable purpose of the model.
    pub description: Option<String>,
    /// Languages supported / language-coverage notes.
    pub languages: Option<String>,
    /// Short "good for" summary.
    pub use_for: Option<String>,
    /// Extra practical notes.
    pub notes: Option<String>,
    pub installable: bool,
    pub catalogue_only: bool,
    /// Installed model folder linked through `aliases.json`.
    pub local_id: Option<String>,
    pub local_relation: Option<String>,
}

impl CatalogueEntry {
    pub fn to_json(&self, profile: &CompatibilityProfile) -> Value {
        let fit = profile.evaluate(self.size_gb, self.need_ram_gb(), &self.runtime);
        let runs_on_pc = self.platforms.iter().any(|p| p == "pc");
        let runs_on_android = self.platforms.iter().any(|p| p == "android");
        json!({
            "id": self.id,
            "model_id": self.id,
            "name": self.name,
            "category": self.category,
            "tier": self.tier,
            "role": self.role,
            "params": self.params,
            "download_gb": self.size_gb,
            "download_note": self.download_note,
            "free_ram_target_gb": self.free_ram_target_gb,
            "ram_min_gb": self.ram_min_gb,
            "ram_recommended_gb": self.ram_recommended_gb,
            "vram_min_gb": self.vram_min_gb,
            "vram_recommended_gb": self.vram_recommended_gb,
            "total_ram_class": self.total_ram_class,
            "runtime": self.runtime,
            "runtime_state": self.runtime_state,
            "license": self.license,
            "source": self.source,
            "download_url": self.download_url,
            "code_url": self.code_url,
            "platforms": self.platforms,
            "runs_on_pc": runs_on_pc,
            "runs_on_android": runs_on_android,
            "compatibility_note": self.compatibility_text,
            "recommendation": self.recommendation,
            "pc_fit": self.pc_fit,
            "android_fit": self.android_fit,
            "description": self.description,
            "languages": self.languages,
            "use_for": self.use_for,
            "notes": self.notes,
            "verified": self.verified,
            "verified_date": self.verified_date,
            "installable": self.installable && self.download_url.is_some(),
            "catalogue_only": self.catalogue_only,
            "installed": false,
            "local_id": self.local_id,
            "local_relation": self.local_relation,
            "runs_on_this_device": fit["status"] == "READY",
            "compatibility": fit,
        })
    }

    /// RAM to plan for: the catalogue's free-RAM target, else the minimum.
    fn need_ram_gb(&self) -> Option<f64> {
        self.free_ram_target_gb.or(self.ram_min_gb)
    }
}

/// The merged catalogue, loaded once.
struct Catalogue {
    entries: Vec<CatalogueEntry>,
    aliases: Vec<AliasRecord>,
    updated: Option<String>,
}

impl Catalogue {
    fn load() -> Self {
        let pc: CatalogueFile = serde_json::from_str(PC_CATALOGUE).unwrap_or_default();
        let android: CatalogueFile = serde_json::from_str(ANDROID_CATALOGUE).unwrap_or_default();
        let additions: CatalogueFile = serde_json::from_str(ADDITIONS).unwrap_or_default();
        let aliases: AliasFile = serde_json::from_str(ALIASES).unwrap_or_default();

        let mut by_id: HashMap<String, CatalogueEntry> = HashMap::new();
        let mut order: Vec<String> = Vec::new();

        // PC first, then Android (fills gaps), then the additions overlay.
        let sources = [
            (&pc.records, "pc"),
            (&android.records, "android"),
            (&additions.records, "both"),
        ];
        for (records, platform) in sources {
            for record in records {
                if record.id.trim().is_empty() {
                    continue;
                }
                let platform_tag = record
                    .platform
                    .clone()
                    .filter(|p| !p.trim().is_empty())
                    .unwrap_or_else(|| platform.to_string());
                let platforms: Vec<&str> = match platform_tag.as_str() {
                    "both" | "all" => vec!["pc", "android"],
                    "android" => vec!["android"],
                    _ => vec!["pc"],
                };
                match by_id.get_mut(&record.id) {
                    Some(existing) => {
                        for p in platforms {
                            if !existing.platforms.iter().any(|x| x == p) {
                                existing.platforms.push(p.to_string());
                            }
                        }
                        existing.fill_from(record);
                    }
                    None => {
                        order.push(record.id.clone());
                        by_id.insert(
                            record.id.clone(),
                            CatalogueEntry::from_record(record, platforms),
                        );
                    }
                }
            }
        }

        let updated = [pc.updated, android.updated, additions.updated]
            .into_iter()
            .flatten()
            .max();

        let mut entries: Vec<CatalogueEntry> = order
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .collect();
        for entry in &mut entries {
            entry.platforms.sort();
            entry.platforms.dedup();
        }

        Self {
            entries,
            aliases: aliases.aliases,
            updated,
        }
    }
}

impl CatalogueEntry {
    fn from_record(record: &RawRecord, platforms: Vec<&str>) -> Self {
        Self {
            id: record.id.clone(),
            name: record.name.clone().unwrap_or_else(|| record.id.clone()),
            category: record.category.clone().unwrap_or_else(|| "custom".into()),
            tier: record.tier.clone().unwrap_or_default(),
            role: record.role.clone(),
            params: record.params.clone(),
            size_gb: record.download_gb,
            download_note: record.download_note.clone(),
            ram_min_gb: record.ram_min_gb,
            ram_recommended_gb: record.ram_recommended_gb,
            vram_min_gb: record.vram_min_gb,
            vram_recommended_gb: record.vram_recommended_gb,
            free_ram_target_gb: record.free_ram_target_gb,
            total_ram_class: record.total_ram_class.clone(),
            runtime: record.runtime.clone().unwrap_or_default(),
            license: record.license.clone().unwrap_or_default(),
            source: record.source.clone().unwrap_or_default(),
            download_url: record.download_url.clone(),
            code_url: record.code_url.clone(),
            platforms: platforms.into_iter().map(str::to_string).collect(),
            compatibility_text: record.compatibility.clone(),
            recommendation: record.recommendation.clone(),
            runtime_state: record.runtime_state.clone(),
            verified: record
                .verified
                .clone()
                .or_else(|| record.verified_bool.map(Value::Bool)),
            verified_date: record.verified_date.clone(),
            pc_fit: record.pc_fit.clone(),
            android_fit: record.android_fit.clone(),
            description: record.description.clone(),
            languages: record.languages.clone(),
            use_for: record.use_for.clone(),
            notes: record.notes.clone(),
            installable: record.installable.unwrap_or(record.download_url.is_some()),
            catalogue_only: record
                .catalogue_only
                .unwrap_or(record.download_url.is_none()),
            local_id: None,
            local_relation: None,
        }
    }

    /// Fill missing fields from a later snapshot/overlay record.
    fn fill_from(&mut self, record: &RawRecord) {
        macro_rules! fill {
            ($($field:ident),* $(,)?) => {$(
                if self.$field.is_none() { self.$field = record.$field.clone(); }
            )*};
        }
        fill!(
            role,
            params,
            download_note,
            ram_min_gb,
            ram_recommended_gb,
            vram_min_gb,
            vram_recommended_gb,
            free_ram_target_gb,
            total_ram_class,
            download_url,
            code_url,
            recommendation,
            runtime_state,
            verified,
            verified_date,
            pc_fit,
            android_fit,
            description,
            languages,
            use_for,
            notes,
        );
        if self.size_gb.is_none() {
            self.size_gb = record.download_gb;
        }
        if self.compatibility_text.is_none() {
            self.compatibility_text = record.compatibility.clone();
        }
        if let Some(runtime) = &record.runtime {
            if self.runtime.is_empty() {
                self.runtime = runtime.clone();
            }
        }
        if let Some(license) = &record.license {
            if self.license.is_empty() {
                self.license = license.clone();
            }
        }
        if let Some(source) = &record.source {
            if self.source.is_empty() {
                self.source = source.clone();
            }
        }
        if let Some(installable) = record.installable {
            self.installable = installable;
        }
        if let Some(catalogue_only) = record.catalogue_only {
            self.catalogue_only = catalogue_only;
        }
    }
}

fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(Catalogue::load)
}

/// The unified catalogue, linked to whatever is installed under the models
/// root through `aliases.json`.
pub fn builtin(installed: &[ModelFile]) -> Vec<CatalogueEntry> {
    let cat = catalogue();
    let installed_groups: HashSet<String> = installed
        .iter()
        .filter_map(|m| m.id.split('/').next().map(str::to_string))
        .chain(installed.iter().map(|m| m.id.clone()))
        .collect();

    cat.entries
        .iter()
        .map(|entry| {
            let mut entry = entry.clone();
            if let Some(alias) = cat
                .aliases
                .iter()
                .find(|a| a.catalogue_id == entry.id && installed_groups.contains(&a.local_id))
            {
                entry.local_id = Some(alias.local_id.clone());
                entry.local_relation = alias.relation.clone();
            }
            entry
        })
        .collect()
}

/// Look up one entry by id.
pub fn find(id: &str) -> Option<CatalogueEntry> {
    catalogue().entries.iter().find(|e| e.id == id).cloned()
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
    let mut categories: Vec<String> = builtin(&[]).iter().map(|e| e.category.clone()).collect();
    categories.sort();
    categories.dedup();
    let updated = catalogue().updated.clone();
    // Models that run here as they are; the rest of the list is an overview.
    let ready: Vec<Value> = crate::models::ready_models()
        .iter()
        .map(|model| {
            let mut model = model.clone();
            let id = model["id"].as_str().unwrap_or("").to_string();
            let size: u64 = model["files"]
                .as_array()
                .map(|files| files.iter().filter_map(|f| f["size_bytes"].as_u64()).sum())
                .unwrap_or(0);
            model["size_bytes"] = json!(size);
            model["installed"] = state.model_manager.status(&id)["installed"].clone();
            model
        })
        .collect();
    json!({
        "object": "list",
        "data": entries,
        "count": entries.len(),
        "ready": ready,
        "categories": categories,
        "platforms": ["pc", "android"],
        "snapshot_date": updated,
        "source": "data/catalogue (pc + android + additions, aliases)",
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
    find_inside(root, local_id).filter(|path| path.is_file())
}

/// A model file or folder under the models root, or `None` when the name
/// leads anywhere else.
pub fn find_inside(root: &Path, local_id: &str) -> Option<PathBuf> {
    let raw = local_id.trim();
    if raw.is_empty() {
        return None;
    }
    let safe = raw.replace('\\', "/");
    // Reject absolute paths, drive-letter prefixes and any non-normal path
    // component; only plain relative names under the models root are allowed.
    if safe.starts_with('/') || safe.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let rel = Path::new(&safe);
    if rel
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let path = root.join(rel);
    let root_canon = std::fs::canonicalize(root).ok()?;
    let path_canon = std::fs::canonicalize(&path).ok()?;
    path_canon.starts_with(&root_canon).then_some(path)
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
    fn catalogue_merges_pc_android_and_additions() {
        let entries = builtin(&[]);
        // 31 PC + 19 Android + 20 additions, merged by id.
        assert!(entries.len() >= 60, "got {}", entries.len());
        // No duplicate ids after the merge.
        let ids: HashSet<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids.len(), entries.len());

        let sd15 = entries.iter().find(|e| e.id == "sd15-mobile").unwrap();
        assert!(sd15.platforms.contains(&"android".to_string()));

        let flux = entries.iter().find(|e| e.id == "flux2-klein-4b").unwrap();
        assert!(flux.platforms.contains(&"pc".to_string()));

        let liquid = entries
            .iter()
            .find(|e| e.id == "liquid-fusion-vl-2b")
            .unwrap();
        assert_eq!(
            liquid.platforms,
            vec!["android".to_string(), "pc".to_string()]
        );
    }

    #[test]
    fn entries_carry_download_and_fit_fields() {
        let value = catalogue_json_for_test();
        let data = value["data"].as_array().unwrap();
        let with_url = data
            .iter()
            .filter(|e| e["download_url"].as_str().is_some())
            .count();
        assert!(
            with_url >= 10,
            "only {with_url} entries have a download URL"
        );
        for entry in data {
            assert!(entry["id"].as_str().is_some());
            assert!(entry["name"].as_str().is_some());
            assert!(entry["compatibility"]["status"].as_str().is_some());
            assert!(!entry["platforms"].as_array().unwrap().is_empty());
        }
        let categories = value["categories"].as_array().unwrap();
        assert!(categories.len() >= 3);
    }

    fn catalogue_json_for_test() -> Value {
        let dir = std::env::temp_dir().join("lenswright-catalogue-empty-models");
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::new(&dir);
        let value = catalogue_json(&state, &profile());
        let _ = std::fs::remove_dir_all(&dir);
        value
    }

    #[test]
    fn aliases_link_installed_models() {
        let installed = vec![ModelFile {
            id: "DreamShaper_8/model.safetensors".into(),
            path: PathBuf::from("x"),
            kind: ModelKind::Diffusion,
            size_bytes: 100,
        }];
        let entries = builtin(&installed);
        let sd15 = entries.iter().find(|e| e.id == "sd15").unwrap();
        assert_eq!(sd15.local_id.as_deref(), Some("DreamShaper_8"));
        assert_eq!(sd15.local_relation.as_deref(), Some("finetune"));
    }

    #[test]
    fn find_returns_known_ids() {
        assert!(find("sd15-mobile").is_some());
        assert!(find("does-not-exist").is_none());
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
        let dir = std::env::temp_dir().join("lenswright-catalog-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.gguf"), b"x").unwrap();
        assert!(find_path(&dir, "a.gguf").is_some());
        assert!(find_path(&dir, "../secret").is_none());
        assert!(find_path(&dir, "/etc/passwd").is_none());
        assert!(find_path(&dir, r"C:\Windows\win.ini").is_none());
        assert!(find_path(&dir, "a\\b/../c").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn for_state_marks_configured_engines_and_checks_known_runtime_ids() {
        let dir = std::env::temp_dir().join(format!(
            "lenswright-catalog-profile-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = AppState::new(&dir);
        state.sd_cli = Some(dir.join("sd-cli"));
        let profile = CompatibilityProfile::for_state(&state);
        assert!(profile.runtimes.contains("stable-diffusion.cpp"));
        assert!(!profile.runtimes.contains("whisper.cpp"));
        assert_ne!(
            profile.evaluate(Some(0.01), Some(0.1), "stable-diffusion.cpp")["status"],
            "RUNTIME_MISSING"
        );
        assert_eq!(
            profile.evaluate(Some(0.01), Some(0.1), "whisper.cpp")["status"],
            "RUNTIME_MISSING"
        );
        // Free-text catalogue runtime labels are not treated as missing ids.
        assert_ne!(
            profile.evaluate(Some(0.01), Some(0.1), "Diffusers; CUDA best-supported")["status"],
            "RUNTIME_MISSING"
        );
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
