//! Read-only management surfaces: creative studios, Doctor checks and
//! diagnostics. Nothing here downloads, loads or repairs anything; unknown
//! stays unknown instead of being presented as healthy.

use std::path::Path;

use axum::Json;
use serde_json::{json, Value};

use crate::catalogue::CompatibilityProfile;

fn arr(items: &[&str]) -> Value {
    Value::Array(items.iter().map(|s| json!(s)).collect())
}

// A table-like record builder: the arguments are one JSON row, not a
// behavioural API, so named fields would only add ceremony.
#[allow(clippy::too_many_arguments)]
fn studio(
    id: &str,
    label: &str,
    description: &str,
    keywords: &[&str],
    categories: &[&str],
    models: &[&str],
    local_models: &[&str],
    tools: &[&str],
    exports: &[&str],
) -> Value {
    json!({
        "id": id,
        "label": label,
        "description": description,
        "keywords": arr(keywords),
        "categories": arr(categories),
        "models": arr(models),
        "local_model_ids": arr(local_models),
        "tools": arr(tools),
        "export": arr(exports),
    })
}

pub fn studios() -> Value {
    let all = vec![
        studio(
            "anime",
            "Anime Studio",
            "Illustration, manga panels and stylised characters.",
            &["anime", "manga", "illustration", "character", "cel"],
            &["image_generation", "image_generation_editing"],
            &["sdxl-base", "sd15", "flux2-klein-4b"],
            &["AnimagineXL_3.1", "NoobAI-XL-Vpred", "DreamShaper_8"],
            &["upscale", "inpaint", "face_restore"],
            &["1:1", "2:3", "16:9", "PNG"],
        ),
        studio(
            "realism",
            "Realism Studio",
            "Photoreal portraits, products and interiors.",
            &["photo", "realistic", "portrait", "product", "cinematic"],
            &["image_generation", "image_generation_editing"],
            &["z-image-turbo", "flux2-klein-4b", "sdxl-base"],
            &["JuggernautXL_v9", "AbsoluteReality_1.8"],
            &["upscale", "face_restore", "inpaint"],
            &["1:1", "4:5", "16:9", "PNG"],
        ),
        studio(
            "brand",
            "Brand Studio",
            "Logos, packaging, campaign keys and typography-aware art.",
            &["logo", "brand", "packaging", "campaign", "typography"],
            &["image_generation_editing", "vision_language"],
            &["flux2-klein-4b", "z-image-turbo", "qwen3-vl-8b"],
            &["amazing-logos-v3"],
            &["upscale", "background_removal"],
            &["1:1", "4:5", "A4", "SVG", "PNG", "PDF"],
        ),
        studio(
            "graphic",
            "Graphic Studio",
            "Posters, banners, ads and social formats.",
            &["poster", "banner", "ad", "social", "flyer", "cover"],
            &["image_generation", "image_generation_editing", "ocr"],
            &["z-image-turbo", "flux2-klein-4b", "ppocrv6"],
            &[],
            &["upscale", "background_removal", "ocr"],
            &["1:1", "4:5", "16:9", "A4", "A3", "PNG", "PDF"],
        ),
        studio(
            "architecture",
            "Architecture Studio",
            "Interiors, exteriors, gardens and material studies.",
            &["interior", "exterior", "architecture", "building", "garden"],
            &["image_generation", "image_generation_editing"],
            &["z-image-turbo", "flux2-klein-4b", "sdxl-base"],
            &[],
            &["inpaint", "outpaint", "upscale"],
            &["4:3", "16:9", "A3", "PNG", "PDF"],
        ),
        studio(
            "uiux",
            "UI/UX Studio",
            "Dashboards, web pages, app screens and empty states.",
            &["ui", "ux", "dashboard", "app", "web", "wireframe", "screen"],
            &["image_generation", "vision_language"],
            &["z-image-turbo", "flux2-klein-4b", "qwen3-vl-4b"],
            &[],
            &["upscale", "ocr"],
            &["16:9", "9:16", "1:1", "PNG"],
        ),
        studio(
            "gameart",
            "Game Art Studio",
            "Characters, props, textures and pixel art.",
            &["game", "character", "asset", "texture", "pixel", "sprite"],
            &["image_generation", "segmentation"],
            &["sdxl-base", "sd15", "sam2"],
            &["DreamShaper_8", "AnimagineXL_3.1"],
            &["upscale", "background_removal", "segmentation"],
            &["1:1", "2:3", "PNG"],
        ),
    ];
    json!({"studios": all, "count": all.len()})
}

pub fn recommend(query: &str) -> Value {
    let needle = query.trim().to_ascii_lowercase();
    let mut scored: Vec<(usize, Value)> = Vec::new();
    if let Value::Array(items) = studios()["studios"].clone() {
        for studio in items {
            let score = studio["keywords"]
                .as_array()
                .map(|keywords| {
                    keywords
                        .iter()
                        .filter_map(|k| k.as_str())
                        .filter(|k| needle.contains(*k))
                        .count()
                })
                .unwrap_or(0);
            scored.push((score, studio));
        }
    }
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    match scored.into_iter().next() {
        Some((score, studio)) if score > 0 => json!({
            "studio": studio,
            "status": "SUGGESTION",
            "note": "A suggestion, not a compatibility verdict. Check the model catalogue before loading.",
        }),
        _ => json!({"studio": Value::Null, "status": "NO_MATCH"}),
    }
}

fn check(id: &str, label: &str, status: &str, evidence: Vec<String>) -> Value {
    json!({
        "id": id, "label": label, "status": status,
        "evidence": evidence.into_iter().map(|e| json!(e)).collect::<Vec<_>>(),
    })
}

fn binary_available(name: &str) -> bool {
    if name.contains(std::path::MAIN_SEPARATOR) || name.contains('/') {
        return Path::new(name).is_file();
    }
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path_var)
        .map(|dir| {
            if cfg!(windows) {
                dir.join(format!("{name}.exe"))
            } else {
                dir.join(name)
            }
        })
        .any(|p| p.is_file())
}

pub fn doctor(profile: &CompatibilityProfile) -> Value {
    let mut checks = Vec::new();
    let evidence = vec![
        format!("total RAM {:.1} GB", profile.total_ram_gb),
        format!("available RAM {:.1} GB", profile.free_ram_gb),
        format!("free disk {:.1} GB", profile.free_disk_gb),
    ];
    let status = if profile.total_ram_gb <= 0.0 {
        "WARNING"
    } else {
        "PASS"
    };
    checks.push(check("device_profile", "Device profile", status, evidence));

    let mut installed = Vec::new();
    for binary in [
        "ffmpeg",
        "ffprobe",
        "sd-cli",
        "llama-mtmd-cli",
        "whisper-cli",
    ] {
        if binary_available(binary) {
            installed.push(binary.to_string());
        }
    }
    checks.push(check(
        "runtimes",
        "Optional runtimes",
        if installed.is_empty() {
            "WARNING"
        } else {
            "PASS"
        },
        if installed.is_empty() {
            vec!["no optional runtime detected; the Core still starts".into()]
        } else {
            vec![format!("found: {}", installed.join(", "))]
        },
    ));

    let disk_status = if profile.free_disk_gb <= 0.0 {
        "NOT_CHECKED"
    } else if profile.free_disk_gb < 10.0 {
        "WARNING"
    } else {
        "PASS"
    };
    checks.push(check(
        "disk",
        "Disk space",
        disk_status,
        vec![format!("free disk {:.1} GB", profile.free_disk_gb)],
    ));

    let ffmpeg = binary_available("ffmpeg");
    checks.push(check(
        "ffmpeg",
        "FFmpeg",
        if ffmpeg { "PASS" } else { "NOT_CHECKED" },
        vec![format!(
            "ffmpeg {}",
            if ffmpeg {
                "found on PATH or override"
            } else {
                "not on PATH; LW_FFMPEG may point to it"
            }
        )],
    ));

    json!({
        "checks": checks,
        "summary": {
            "pass": checks.iter().filter(|c| c["status"] == "PASS").count(),
            "warning": checks.iter().filter(|c| c["status"] == "WARNING").count(),
            "not_checked": checks.iter().filter(|c| c["status"] == "NOT_CHECKED").count(),
        },
        "note": "Doctor is read-only and never repairs anything.",
    })
}

pub fn diagnostics() -> Value {
    let mut evidence = Vec::new();
    if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
        let model = text
            .lines()
            .find(|line| line.starts_with("model name"))
            .and_then(|line| line.split_once(':'))
            .map(|(_, v)| v.trim().to_string());
        if let Some(model) = model {
            evidence.push(format!("cpu: {model}"));
        }
    }
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    evidence.push(format!("os: {os}"));
    evidence.push(format!("arch: {}", std::env::consts::ARCH));
    json!({"diagnostics": evidence, "sensitive": false})
}

pub fn upscale_vendors(state: &crate::AppState) -> Value {
    let ai = state.sd_cli_path().is_some()
        && crate::image_ops::find_upscaler(&state.models_dir).is_some();
    json!({
        "vendors": [
            {"id": "realesrgan", "label": "Real-ESRGAN", "available": ai,
             "needs": "the engine stable-diffusion.cpp and a Real-ESRGAN model"},
            {"id": "lanczos", "label": "Lanczos (no AI)", "available": true,
             "needs": "FFmpeg"},
        ],
        "best": if ai { "realesrgan" } else { "lanczos" },
        "note": "Real-ESRGAN adds detail; Lanczos only enlarges.",
    })
}

pub async fn upscale_vendors_route(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
) -> Json<Value> {
    Json(upscale_vendors(&state))
}

pub async fn studios_route() -> Json<Value> {
    Json(studios())
}

#[derive(serde::Deserialize)]
pub struct RecommendBody {
    #[serde(default)]
    pub query: String,
}

pub async fn recommend_route(Json(body): Json<RecommendBody>) -> Json<Value> {
    Json(recommend(&body.query))
}

pub async fn doctor_route() -> Json<Value> {
    Json(doctor(&CompatibilityProfile::local()))
}

pub async fn diagnostics_route() -> Json<Value> {
    Json(diagnostics())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> CompatibilityProfile {
        CompatibilityProfile {
            total_ram_gb: 16.0,
            free_ram_gb: 8.0,
            free_disk_gb: 50.0,
            thermal: 0,
            runtimes: Default::default(),
        }
    }

    #[test]
    fn ai_upscaling_is_offered_only_when_it_can_run() {
        let dir = std::env::temp_dir().join(format!("lenswright-vendors-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = crate::AppState::with_data_dir(&dir, dir.join("data"));
        state.sd_cli = Some(dir.join("sd-cli"));
        assert_eq!(upscale_vendors(&state)["best"], "lanczos");
        std::fs::write(dir.join("RealESRGAN_x4plus.pth"), "x").unwrap();
        assert_eq!(upscale_vendors(&state)["best"], "realesrgan");
        state.sd_cli = None;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn studios_have_ids_and_exports() {
        let value = studios();
        let items = value["studios"].as_array().unwrap();
        assert!(items.len() >= 7);
        assert!(items.iter().all(|s| s["id"].as_str().is_some()));
        assert!(items.iter().all(|s| s["export"].as_array().is_some()));
    }

    #[test]
    fn recommendation_never_claims_compatibility() {
        let r = recommend("anime character");
        assert_eq!(r["studio"]["id"], "anime");
        assert_eq!(r["status"], "SUGGESTION");
        assert_eq!(recommend("zzzzzz")["status"], "NO_MATCH");
    }

    #[test]
    fn doctor_reports_unknown_and_facts_separately() {
        let d = doctor(&profile());
        let ids: Vec<&str> = d["checks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["id"].as_str())
            .collect();
        assert!(ids.contains(&"device_profile"));
        assert!(ids.contains(&"disk"));
        assert!(d["note"].as_str().unwrap().contains("read-only"));
        let zero = doctor(&CompatibilityProfile::default());
        assert!(zero["checks"][0]["status"] == "WARNING");
    }

    #[test]
    fn diagnostics_never_includes_secrets() {
        let d = diagnostics();
        let text = d.to_string();
        assert!(!text.to_ascii_lowercase().contains("api_key"));
        assert!(!text.to_ascii_lowercase().contains("token"));
    }
}
