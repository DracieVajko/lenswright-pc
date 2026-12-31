//! Hardware-matched optional engine packages.
//!
//! Nothing in the base Lenswright app embeds an inference engine. The catalog
//! lists pinned upstream release archives per platform, architecture and
//! accelerator; the app detects the machine and downloads only the matching
//! variant when the user asks for it.

use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::hardware;
use crate::runtime_packages;

const CATALOG_JSON: &str = include_str!("../../../../data/runtime-catalog/catalog.json");

#[derive(Debug, Deserialize, Clone)]
pub struct Download {
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Variant {
    pub id: String,
    pub platform: String,
    pub arch: String,
    pub accelerator: String,
    #[serde(default)]
    pub label: String,
    pub downloads: Vec<Download>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Package {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub binaries: Vec<String>,
    #[serde(default)]
    pub variants: Vec<Variant>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Catalog {
    pub schema_version: String,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub note: String,
    pub packages: Vec<Package>,
}

pub fn parsed_catalog() -> Result<Catalog, String> {
    serde_json::from_str(CATALOG_JSON).map_err(|e| format!("runtime catalog invalid: {e}"))
}

fn current_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn current_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        "arm" => "arm",
        other => other,
    }
}

/// Accelerator preference order for this machine. Falls back to `cpu`, which
/// every package offers for desktop platforms.
pub fn preferred_accelerators() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    if hardware::npu_present() {
        out.push("amd-ryzenai-npu");
    }
    match hardware::accelerator() {
        "nvidia-cuda" => out.extend(["nvidia-cuda", "vulkan"]),
        "amd-rocm" => out.extend(["amd-rocm", "vulkan"]),
        "amd-vulkan" => out.extend(["amd-vulkan", "vulkan"]),
        "apple-metal" => out.push("apple-metal"),
        "intel-openvino" => out.extend(["intel-openvino", "vulkan"]),
        _ => {}
    }
    if !out.contains(&"cpu") {
        out.push("cpu");
    }
    out
}

fn choose<'a>(
    package: &'a Package,
    platform: &str,
    arch: &str,
    accelerators: &[&str],
) -> Option<&'a Variant> {
    let matching: Vec<&Variant> = package
        .variants
        .iter()
        .filter(|v| v.platform == platform && v.arch == arch)
        .collect();
    for wanted in accelerators {
        if let Some(found) = matching.iter().find(|v| v.accelerator == *wanted) {
            return Some(found);
        }
    }
    matching.first().copied()
}

pub fn list(packages_dir: &Path) -> Value {
    let catalog = match parsed_catalog() {
        Ok(c) => c,
        Err(e) => return json!({"error": e, "packages": []}),
    };
    let platform = current_platform();
    let arch = current_arch();
    let prefs = preferred_accelerators();
    let mut rows = Vec::new();
    for package in &catalog.packages {
        let recommended = choose(package, platform, arch, &prefs);
        let installed = runtime_packages::is_installed(packages_dir, &package.id);
        let installed_variant = installed
            .then(|| {
                std::fs::read_to_string(packages_dir.join(&package.id).join("record.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .and_then(|v| {
                        v.get("variant_id")
                            .and_then(|s| s.as_str())
                            .map(str::to_string)
                    })
            })
            .flatten();
        let binaries: Vec<String> = package
            .binaries
            .iter()
            .filter_map(|name| {
                runtime_packages::find_binary(packages_dir, &[name.as_str()])
                    .map(|p| p.display().to_string())
            })
            .collect();
        let variants: Vec<Value> = package
            .variants
            .iter()
            .filter(|v| v.platform == platform && v.arch == arch)
            .map(|v| {
                let size: u64 = v.downloads.iter().map(|d| d.size_bytes).sum();
                json!({
                    "id": v.id,
                    "label": v.label,
                    "accelerator": v.accelerator,
                    "size_bytes": size,
                    "size_gb": ((size as f64 / 1e9) * 100.0).round() / 100.0,
                    "downloads": v.downloads.iter().map(|d| json!({
                        "url": d.url,
                        "sha256": d.sha256,
                        "size_bytes": d.size_bytes,
                        "label": d.label,
                    })).collect::<Vec<_>>(),
                    "recommended": recommended.map(|r| r.id == v.id).unwrap_or(false),
                })
            })
            .collect();
        rows.push(json!({
            "id": package.id,
            "label": package.label,
            "license": package.license,
            "version": package.version,
            "installed": installed,
            "installing": runtime_packages::progress(packages_dir, &package.id),
            "installed_variant": installed_variant,
            "recommended_variant": recommended.map(|v| v.id.clone()),
            "recommended_accelerator": recommended.map(|v| v.accelerator.clone()),
            "platform": platform,
            "arch": arch,
            "binaries_expected": package.binaries,
            "binaries_found": binaries,
            "variants": variants,
        }));
    }
    json!({
        "schema_version": catalog.schema_version,
        "generated_at": catalog.generated_at,
        "note": catalog.note,
        "hardware": {
            "platform": platform,
            "arch": arch,
            "accelerator": hardware::accelerator(),
            "npu": hardware::npu_present(),
            "preferred_accelerators": prefs,
        },
        "packages": rows,
        "count": rows.len(),
    })
}

pub async fn install(
    packages_dir: &Path,
    id: &str,
    variant_id: Option<&str>,
    confirm: bool,
) -> Result<Value, String> {
    if !confirm {
        return Err("install requires confirm=true".into());
    }
    let catalog = parsed_catalog()?;
    let package = catalog
        .packages
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("unknown runtime package: {id}"))?;
    let platform = current_platform();
    let arch = current_arch();
    let prefs = preferred_accelerators();
    let variant = match variant_id.map(str::trim).filter(|v| !v.is_empty()) {
        Some(wanted) => package
            .variants
            .iter()
            .find(|v| v.id == wanted && v.platform == platform && v.arch == arch)
            .ok_or_else(|| format!("variant {wanted} is not available on {platform}/{arch}"))?,
        None => choose(package, platform, arch, &prefs).ok_or_else(|| {
            format!("no runtime variant supports this platform/architecture ({platform}/{arch})")
        })?,
    };
    let downloads: Vec<runtime_packages::Artifact> = variant
        .downloads
        .iter()
        .map(|d| runtime_packages::Artifact {
            url: d.url.clone(),
            sha256: d.sha256.clone(),
            size_bytes: d.size_bytes,
            label: d.label.clone(),
        })
        .collect();
    let record = runtime_packages::install_bundle(
        packages_dir,
        &package.id,
        &variant.id,
        &downloads,
        &package.version,
        &variant.label,
    )
    .await?;
    Ok(json!({
        "installed": record,
        "variant": variant.id,
        "accelerator": variant.accelerator,
        "binaries_found": package.binaries.iter().filter_map(|name| {
            runtime_packages::find_binary(packages_dir, &[name.as_str()])
                .map(|p| (name.clone(), json!(p.display().to_string())))
        }).collect::<serde_json::Map<String, Value>>(),
    }))
}

/// The variant that contains exactly this pinned download.
pub fn variant_with(package: &str, url: &str, sha256: &str) -> Option<String> {
    let catalog: Catalog = serde_json::from_str(CATALOG_JSON).ok()?;
    catalog
        .packages
        .into_iter()
        .find(|p| p.id == package)?
        .variants
        .into_iter()
        .find(|v| {
            v.downloads
                .iter()
                .any(|d| d.url == url && d.sha256.eq_ignore_ascii_case(sha256.trim()))
        })
        .map(|v| v.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_and_has_pinned_https_assets() {
        let catalog = parsed_catalog().expect("catalog parses");
        assert!(!catalog.packages.is_empty());
        for pkg in &catalog.packages {
            assert!(!pkg.variants.is_empty(), "{} has variants", pkg.id);
            for v in &pkg.variants {
                assert!(!v.downloads.is_empty(), "{} {} downloads", pkg.id, v.id);
                for d in &v.downloads {
                    assert!(d.url.starts_with("https://"), "https only: {}", d.url);
                    // The file behind /latest/ changes, so its pinned hash stops matching.
                    assert!(!d.url.contains("/latest/"), "moving link: {}", d.url);
                    assert_eq!(d.sha256.len(), 64, "pinned sha for {}", d.url);
                    assert!(d.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
                }
            }
        }
    }

    #[test]
    fn selection_prefers_cuda_then_vulkan_then_cpu() {
        let catalog = parsed_catalog().unwrap();
        let llama = catalog
            .packages
            .iter()
            .find(|p| p.id == "llama-cpp")
            .unwrap();
        let cuda = choose(
            llama,
            "windows",
            "x86_64",
            &["nvidia-cuda", "vulkan", "cpu"],
        );
        assert_eq!(cuda.unwrap().accelerator, "nvidia-cuda");
        let vulkan = choose(llama, "windows", "x86_64", &["vulkan", "cpu"]);
        assert_eq!(vulkan.unwrap().accelerator, "vulkan");
        let cpu = choose(llama, "windows", "x86_64", &["cpu"]);
        assert_eq!(cpu.unwrap().accelerator, "cpu");
        assert!(choose(llama, "windows", "arm64", &["nvidia-cuda", "vulkan", "cpu"]).is_some());
        assert!(choose(llama, "solaris", "sparc", &["cpu"]).is_none());
    }

    #[test]
    fn install_requires_confirmation_before_download() {
        let dir = std::env::temp_dir().join(format!("lenswright-cat-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let err = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(install(&dir, "llama-cpp", None, false))
            .unwrap_err();
        assert!(err.contains("confirm=true"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_reports_packages_without_downloading() {
        let dir = std::env::temp_dir().join(format!("lenswright-cat-list-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let value = list(&dir);
        let packages = value["packages"].as_array().unwrap();
        assert!(packages.iter().any(|p| p["id"] == "llama-cpp"));
        assert!(packages
            .iter()
            .all(|p| p["installed"] == false || p["installed"] == true));
        let _ = std::fs::remove_dir_all(dir);
    }
}
