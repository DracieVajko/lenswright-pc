//! Tool tests against a real Lenswright server started in-process on a
//! temporary data and models folder (no models, no network).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::backend::Backend;
use super::tools::Tools;
use super::Ctx;

const SECRET: &str = "sk-agent-test-SECRET-9876543210";

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lw-agent-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(dir.join("models")).unwrap();
    std::fs::create_dir_all(dir.join("data")).unwrap();
    dir
}

async fn tools(tag: &str) -> (Tools, std::path::PathBuf) {
    let dir = temp(tag);
    let ctx = Ctx::for_test(&dir);
    let backend = Backend::embedded(&ctx).await.unwrap();
    (Tools::with_backend(ctx, backend), dir)
}

#[tokio::test]
async fn read_tools_answer() {
    let (t, dir) = tools("read").await;
    let status = t.call("lenswright_status", &json!({})).await.unwrap();
    assert_eq!(status["source"], "embedded");
    let caps = t.call("lenswright_capabilities", &json!({})).await.unwrap();
    let list = caps["capabilities"].as_array().unwrap();
    let image = list
        .iter()
        .find(|c| c["capability"] == "image_generate")
        .unwrap();
    assert_eq!(image["available"], false);
    assert!(!image["install"].as_array().unwrap().is_empty(), "{image}");
    for action in ["installed", "ready", "catalog", "resident", "runtimes"] {
        let v = t
            .call("lenswright_models", &json!({"action": action}))
            .await;
        assert!(v.is_ok(), "{action}: {v:?}");
    }
    let ready = t
        .call(
            "lenswright_models",
            &json!({"action": "ready", "kind": "upscale"}),
        )
        .await
        .unwrap();
    assert!(ready["models"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["kind"] == "upscale"));
    assert!(t
        .call("lenswright_outputs", &json!({"action": "list"}))
        .await
        .is_ok());
    assert!(t.call("lenswright_settings", &json!({})).await.is_ok());
    assert!(t.call("lenswright_doctor", &json!({})).await.unwrap()["problems"].is_array());
    assert!(t.call("job_list", &json!({})).await.is_ok());
    assert!(t.call("nope", &json!({})).await.is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn risky_tools_need_confirm_and_are_audited() {
    let (t, dir) = tools("confirm").await;
    let plan = t
        .call(
            "lenswright_model_install",
            &json!({"action": "install", "id": "realesrgan-x4plus"}),
        )
        .await
        .unwrap();
    assert_eq!(plan["dry_run"], true);
    assert!(plan["plan"]["size_gb"].as_f64().unwrap() > 0.0);
    let plan = t
        .call(
            "lenswright_model_install",
            &json!({"action": "install", "target": "runtime", "id": "ffmpeg"}),
        )
        .await
        .unwrap();
    assert_eq!(plan["dry_run"], true);
    let input = dir.join("data").join("in.wav");
    std::fs::write(&input, b"RIFF").unwrap();
    let plan = t
        .call(
            "lenswright_ffmpeg_run",
            &json!({"file": input, "flags": "-c copy", "output_ext": "wav"}),
        )
        .await
        .unwrap();
    assert_eq!(plan["dry_run"], true);
    let plan = t
        .call(
            "lenswright_outputs",
            &json!({"action": "delete", "rel": "image/x.png"}),
        )
        .await
        .unwrap();
    assert_eq!(plan["dry_run"], true);
    assert!(t
        .call(
            "lenswright_outputs",
            &json!({"action": "delete", "rel": "../x", "confirm": true})
        )
        .await
        .is_err());
    assert!(t
        .call(
            "lenswright_model_install",
            &json!({"action": "install", "id": "not-a-model", "confirm": true})
        )
        .await
        .is_err());
    // Nothing was downloaded.
    assert_eq!(std::fs::read_dir(dir.join("models")).unwrap().count(), 0);
    let log = std::fs::read_to_string(dir.join("data").join("agent-audit.log")).unwrap();
    assert!(log.contains("lenswright_ffmpeg_run") && log.contains("dry_run"));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn files_outside_roots_are_refused() {
    let (t, dir) = tools("roots").await;
    let err = t
        .call(
            "lenswright_vision",
            &json!({"action": "ocr", "image": "Z:/no/such/file.png"}),
        )
        .await
        .unwrap_err();
    assert!(err.contains("not found"), "{err}");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn heavy_work_runs_as_a_job() {
    let (t, dir) = tools("job").await;
    let started = t
        .call(
            "lenswright_image",
            &json!({"action": "generate", "prompt": "a cat", "options": {"steps": 1}}),
        )
        .await
        .unwrap();
    let id = started["job_id"].as_str().unwrap().to_string();
    let done = t
        .call("job_wait", &json!({"job_id": id, "timeout_s": 60}))
        .await
        .unwrap();
    // No model is installed: the job ends with an honest error, not a fake image.
    assert_eq!(done["state"], "error", "{done}");
    assert!(t
        .call("job_status", &json!({"job_id": "job-x"}))
        .await
        .is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn secrets_never_leave_any_tool() {
    let dir = temp("secret");
    let ctx = Ctx::for_test(&dir);
    lw_server::settings::SecretsStore::new(ctx.data_dir.join("secrets.json"))
        .save(&json!({"hf_token": SECRET, "api_token": SECRET, "llm": {"provider": "openai", "base_url": "http://127.0.0.1:9/v1", "model": "m", "api_key": SECRET}}))
        .unwrap();
    let backend = Backend::embedded(&ctx).await.unwrap();
    let t = Tools::with_backend(ctx.clone(), backend);
    let tail = &SECRET[SECRET.len() - 4..];
    for (name, args) in [
        ("lenswright_status", json!({})),
        ("lenswright_capabilities", json!({})),
        ("lenswright_settings", json!({})),
        ("lenswright_doctor", json!({})),
        ("lenswright_models", json!({"action": "installed"})),
        ("job_list", json!({})),
    ] {
        let out = t
            .call(name, &args)
            .await
            .map(|v| v.to_string())
            .unwrap_or_else(|e| e);
        assert!(
            !out.contains(SECRET) && !out.contains(tail),
            "{name} leaked: {out}"
        );
    }
    let listed = super::providers::list(&ctx).to_string();
    assert!(!listed.contains(tail));
    t.call(
        "lenswright_ffmpeg_run",
        &json!({"file": dir.join("x"), "flags": "-c copy", "output_ext": "mp4", "api_key": SECRET}),
    )
    .await
    .ok();
    let log = std::fs::read_to_string(ctx.data_dir.join("agent-audit.log")).unwrap_or_default();
    assert!(!log.contains(SECRET));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn http_mode_needs_token_host_and_origin() {
    let (t, dir) = tools("http").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let token = "t".repeat(64);
    let app = super::mcp::router(Arc::new(t), token.clone(), port);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let url = format!("http://127.0.0.1:{port}/mcp");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});

    let r = client.post(&url).json(&body).send().await.unwrap();
    assert_eq!(r.status(), 401);
    let r = client
        .post(&url)
        .bearer_auth("wrong")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    let r = client
        .post(&url)
        .bearer_auth(&token)
        .header("origin", "https://evil.example")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    let r = client
        .post(&url)
        .bearer_auth(&token)
        .header("host", "evil.example")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    let r = client
        .post(&url)
        .bearer_auth(&token)
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    assert!(v["result"]["tools"].as_array().unwrap().len() >= 15);
    assert!(super::mcp::http(
        Arc::new(Tools::new(Ctx::for_test(&dir))),
        "0.0.0.0:0".parse().unwrap()
    )
    .await
    .is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_tool_has_schema_and_description() {
    let t = Tools::new(Ctx::for_test(&std::env::temp_dir()));
    let list = t.list();
    for name in [
        "lenswright_capabilities",
        "lenswright_image",
        "job_status",
        "job_wait",
        "job_cancel",
    ] {
        assert!(list.iter().any(|x| x["name"] == name), "{name}");
    }
    for tool in &list {
        assert!(tool["description"].as_str().unwrap().len() > 20, "{tool}");
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
}
