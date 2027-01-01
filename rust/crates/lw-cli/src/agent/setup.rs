//! `lw agent setup`: non-interactive first run.
//!
//! Without `--yes` it prints the plan (engines and models to download, sizes,
//! free disk) and changes nothing. With `--yes` it installs the engines from
//! the pinned catalogue, downloads the models (resumable; progress on stderr),
//! writes the agent token and runs doctor.

use std::time::Duration;

use serde_json::{json, Value};

use super::backend::Backend;
use super::Ctx;

pub fn profile_items(profile: &str) -> Result<(Vec<&'static str>, Vec<String>), String> {
    let ready = lw_server::models::ready_models();
    let recommended: Vec<String> = ready
        .iter()
        .filter(|m| m["recommended"] == true)
        .filter_map(|m| m["id"].as_str().map(str::to_string))
        .collect();
    Ok(match profile {
        "minimal" => (vec!["ffmpeg"], vec![]),
        "recommended" => (
            vec!["ffmpeg", "whisper-cpp", "sd-cpp", "llama-cpp"],
            recommended,
        ),
        "full" => {
            let mut models = recommended;
            for extra in ["granite-docling", "kokoro-82m-tts", "realesrgan-anime"] {
                if !models.iter().any(|m| m == extra) {
                    models.push(extra.to_string());
                }
            }
            (
                vec![
                    "ffmpeg",
                    "whisper-cpp",
                    "sd-cpp",
                    "llama-cpp",
                    "sand3d",
                    "sculta",
                ],
                models,
            )
        }
        other => {
            return Err(format!(
                "unknown profile {other}: minimal, recommended or full"
            ))
        }
    })
}

fn ready_size(id: &str) -> u64 {
    lw_server::models::ready_models()
        .iter()
        .find(|m| m["id"] == json!(id))
        .and_then(|m| m["files"].as_array())
        .map(|fs| fs.iter().filter_map(|f| f["size_bytes"].as_u64()).sum())
        .unwrap_or(0)
}

/// What setup would do, with sizes, against the current state.
pub async fn plan(b: &Backend, profile: &str) -> Result<Value, String> {
    let (engines, models) = profile_items(profile)?;
    let catalog = b.get("/v1/runtime-catalog").await?.into_result()?;
    let mut steps = Vec::new();
    let mut total: u64 = 0;
    for id in engines {
        let pkg = catalog["packages"]
            .as_array()
            .and_then(|ps| ps.iter().find(|p| p["id"] == json!(id)).cloned())
            .unwrap_or_default();
        if pkg.is_null() {
            continue;
        }
        let variant = pkg["recommended_variant"].clone();
        let size = pkg["variants"]
            .as_array()
            .and_then(|vs| vs.iter().find(|v| v["id"] == variant))
            .and_then(|v| v["size_bytes"].as_u64())
            .unwrap_or(0);
        let installed = pkg["installed"] == true;
        if !installed {
            total += size;
        }
        steps.push(json!({"kind": "engine", "id": id, "variant": variant, "size_gb": size as f64 / 1e9, "installed": installed}));
    }
    for id in models {
        let installed = b
            .get(&format!("/v1/models/status/{id}"))
            .await
            .map(|a| a.body["installed"] == true)
            .unwrap_or(false);
        let size = ready_size(&id);
        if !installed {
            total += size;
        }
        steps.push(json!({"kind": "model", "id": id, "size_gb": size as f64 / 1e9, "installed": installed}));
    }
    let free = lw_server::catalogue::CompatibilityProfile::local().free_disk_gb;
    let need = total as f64 / 1e9;
    Ok(json!({
        "profile": profile,
        "steps": steps,
        "download_gb": need,
        "free_disk_gb": free,
        "enough_disk": free <= 0.0 || free > need + 2.0,
    }))
}

async fn install_engine(b: &Backend, id: &str) -> Result<(), String> {
    b.post(
        &format!("/v1/runtime-catalog/{id}/install"),
        &json!({"confirm": true}),
    )
    .await?
    .into_result()?;
    let mut last = String::new();
    loop {
        let catalog = b.get("/v1/runtime-catalog").await?.body;
        let pkg = catalog["packages"]
            .as_array()
            .and_then(|ps| ps.iter().find(|p| p["id"] == json!(id)).cloned())
            .unwrap_or_default();
        if pkg["installed"] == true {
            eprintln!("setup: engine {id}: installed");
            return Ok(());
        }
        if pkg["installing"].is_null() {
            return Err(format!("engine {id} did not install"));
        }
        let line = format!("setup: engine {id}: {}", pkg["installing"]);
        if line != last {
            eprintln!("{line}");
            last = line;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn install_model(b: &Backend, id: &str) -> Result<(), String> {
    let started = b
        .post("/v1/models/add", &json!({"ready_id": id}))
        .await?
        .into_result()?;
    if !matches!(
        started["state"].as_str(),
        Some("queued" | "downloading" | "done")
    ) {
        b.post("/v1/models/install", &json!({"id": id}))
            .await?
            .into_result()?;
    }
    let mut last = -1i64;
    loop {
        let p = b.get(&format!("/v1/models/progress/{id}")).await?.body;
        match p["state"].as_str().unwrap_or("") {
            "done" => {
                eprintln!("setup: model {id}: done");
                return Ok(());
            }
            "error" | "failed" | "cancelled" => return Err(format!("model {id}: {}", p["error"])),
            _ => {}
        }
        let pct = p["percent"].as_i64().unwrap_or(0);
        if pct != last {
            eprintln!("setup: model {id}: {pct}%");
            last = pct;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

pub async fn run(ctx: &Ctx, profile: &str, yes: bool) -> Result<Value, String> {
    std::fs::create_dir_all(&ctx.data_dir).map_err(|e| e.to_string())?;
    let b = Backend::connect(ctx).await.map_err(|e| e.to_string())?;
    let plan = plan(&b, profile).await?;
    if !yes {
        return Ok(
            json!({"dry_run": true, "plan": plan, "next": format!("lw agent setup --profile {profile} --yes")}),
        );
    }
    if plan["enough_disk"] == false {
        return Err(format!(
            "not enough disk: need {:.1} GB, free {:.1} GB",
            plan["download_gb"].as_f64().unwrap_or(0.0),
            plan["free_disk_gb"].as_f64().unwrap_or(0.0)
        ));
    }
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for step in plan["steps"].as_array().cloned().unwrap_or_default() {
        if step["installed"] == true {
            continue;
        }
        let id = step["id"].as_str().unwrap_or("").to_string();
        let result = if step["kind"] == "engine" {
            install_engine(&b, &id).await
        } else {
            install_model(&b, &id).await
        };
        match result {
            Ok(()) => done.push(id),
            Err(e) => {
                eprintln!("setup: {e}");
                failed.push(json!({"id": id, "error": e}));
            }
        }
    }
    super::safety::mcp_token(&ctx.data_dir).map_err(|e| e.to_string())?;
    super::safety::audit(
        &ctx.data_dir,
        "setup",
        &json!({"profile": profile}),
        &format!("installed {done:?}, failed {}", failed.len()),
    );
    let doctor = super::doctor::report(ctx, Some(&b)).await;
    Ok(
        json!({"ok": failed.is_empty(), "installed": done, "failed": failed, "doctor": doctor, "next": "lw agent integrate all --write"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_grow() {
        let (e1, m1) = profile_items("minimal").unwrap();
        let (e2, m2) = profile_items("recommended").unwrap();
        let (e3, m3) = profile_items("full").unwrap();
        assert!(e1.len() < e2.len() && e2.len() < e3.len());
        assert!(m1.is_empty() && !m2.is_empty() && m3.len() > m2.len());
        assert!(profile_items("huge").is_err());
    }
}
