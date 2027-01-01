//! `lw agent doctor`: read-only system check with a fix command per problem.

use serde_json::{json, Value};

use super::backend::Backend;
use super::{integrate, providers, Ctx};

fn problem(id: &str, severity: &str, text: &str, fix: &str) -> Value {
    json!({"id": id, "severity": severity, "problem": text, "fix": fix})
}

/// Build the report. `running` is a server that already answers, if any;
/// doctor never starts one.
pub async fn report(ctx: &Ctx, running: Option<&Backend>) -> Value {
    let profile = lw_server::catalogue::CompatibilityProfile::local();
    let system = lw_server::management::doctor(&profile);
    let packages = lw_server::runtime_catalog::list(&ctx.data_dir.join("runtime-packages"));
    let models = lw_server::models_json(&ctx.models_dir);
    let mut problems = Vec::new();

    if profile.free_disk_gb > 0.0 && profile.free_disk_gb < 10.0 {
        problems.push(problem(
            "disk",
            "warning",
            &format!("only {:.1} GB free disk", profile.free_disk_gb),
            "free disk space before downloading models",
        ));
    }
    let runtimes: Vec<Value> = packages["packages"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|p| json!({"id": p["id"], "installed": p["installed"], "label": p["label"]}))
        .collect();
    for core in ["ffmpeg", "llama-cpp", "whisper-cpp", "sd-cpp"] {
        let installed = runtimes
            .iter()
            .any(|r| r["id"] == json!(core) && r["installed"] == true);
        let on_path = core == "ffmpeg" && super::tools::which("ffmpeg");
        if !installed && !on_path {
            problems.push(problem(
                &format!("runtime_{core}"),
                if core == "ffmpeg" { "error" } else { "warning" },
                &format!("engine {core} is not installed"),
                "lw agent setup --profile recommended --yes",
            ));
        }
    }
    let model_count = models["models"]
        .as_array()
        .map(Vec::len)
        .or_else(|| models["data"].as_array().map(Vec::len))
        .unwrap_or(0);
    if model_count == 0 {
        problems.push(problem(
            "models",
            "warning",
            "no models installed",
            "lw agent setup --profile recommended --yes",
        ));
    }
    let provs = providers::list(ctx);
    let service = match running {
        Some(b) => json!({"running": true, "url": b.base, "source": b.source}),
        None => {
            json!({"running": false, "note": "agent tools start an embedded server when needed"})
        }
    };
    let home = ctx.home.clone();
    let harnesses: Vec<Value> = integrate::TARGETS
        .iter()
        .map(|t| json!({"target": t, "installed": integrate::installed(&home, t), "registered": integrate::registered(&home, t)}))
        .collect();
    if !harnesses.iter().any(|h| h["registered"] == true) {
        problems.push(problem(
            "integrate",
            "info",
            "Lenswright is not registered in any agent harness",
            "lw agent integrate all --write",
        ));
    }
    let ok = !problems.iter().any(|p| p["severity"] == "error");
    json!({
        "ok": ok,
        "problems": problems,
        "version": env!("CARGO_PKG_VERSION"),
        "os": {"family": std::env::consts::OS, "arch": std::env::consts::ARCH},
        "hardware": {"total_ram_gb": profile.total_ram_gb, "free_ram_gb": profile.free_ram_gb, "free_disk_gb": profile.free_disk_gb, "accelerator": packages["hardware"]["accelerator"]},
        "paths": {"data_dir": ctx.data_dir, "models_dir": ctx.models_dir},
        "checks": system["checks"],
        "runtimes": runtimes,
        "models_installed": model_count,
        "providers": provs,
        "service": service,
        "harnesses": harnesses,
    })
}
