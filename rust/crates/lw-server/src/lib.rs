//! Lenswright PC Rust server: the OpenAI-shaped surface over process-backed
//! engines. This is the Rust core from `docs/RUST-ENGINE-PLAN.md`, running as a
//! sidecar; the Python app can keep its WebUI and agents while pointing local
//! inference here.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use lw_engine::{
    discover, find_les_pair, find_sd_weights, les, run, LesRequest, SdRequest,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct AppState {
    pub models_dir: PathBuf,
    pub sd_cli: Option<PathBuf>,
    pub les_cli: Option<PathBuf>,
    pub timeout: Duration,
}

impl AppState {
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        Self {
            models_dir: models_dir.into(),
            sd_cli: std::env::var_os("LW_SD_CLI").map(PathBuf::from),
            les_cli: std::env::var_os("LW_LES_CLI").map(PathBuf::from),
            timeout: Duration::from_secs(lw_engine::DEFAULT_TIMEOUT_SECS),
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/v1/models", get(list_models))
        .route("/v1/images/generations", post(generate_image))
        .route("/v1/les/generate", post(generate_les))
        .with_state(state)
}

pub async fn serve(state: AppState, addr: std::net::SocketAddr) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    eprintln!(
        "lw-server: listening on http://{addr} (models: {})",
        state.models_dir.display()
    );
    axum::serve(listener, router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

async fn healthz() -> Json<Value> {
    Json(json!({"status": "ok", "engine": "lw-server"}))
}

async fn list_models(State(state): State<AppState>) -> Json<Value> {
    let data: Vec<Value> = discover(&state.models_dir)
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "object": "model",
                "kind": m.kind.as_str(),
                "size_mb": m.size_bytes / 1_000_000,
                "file": m.path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
            })
        })
        .collect();
    Json(json!({"object": "list", "data": data}))
}

#[derive(Debug, Deserialize)]
struct ImageRequest {
    prompt: String,
    #[serde(default)]
    negative_prompt: String,
    #[serde(default = "default_size")]
    size: String,
    #[serde(default)]
    steps: Option<u32>,
    #[serde(default)]
    cfg_scale: Option<f32>,
    #[serde(default)]
    seed: Option<i64>,
    /// Model id (relative path) or a directory under the models root.
    #[serde(default)]
    model: String,
}

fn default_size() -> String {
    "512x512".into()
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: String,
    detail: String,
}

enum ApiError {
    BadRequest(String),
    Unavailable(String),
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            ApiError::BadRequest(d) => (StatusCode::BAD_REQUEST, d),
            ApiError::Unavailable(d) => (StatusCode::SERVICE_UNAVAILABLE, d),
            ApiError::Internal(d) => (StatusCode::INTERNAL_SERVER_ERROR, d),
        };
        (status, Json(ErrorBody { error: error.clone(), detail: error })).into_response()
    }
}

fn parse_size(size: &str) -> Result<(u32, u32), ApiError> {
    let (w, h) = size
        .split_once('x')
        .ok_or_else(|| ApiError::BadRequest(format!("bad size '{size}', expected WxH")))?;
    let w: u32 = w
        .trim()
        .parse()
        .map_err(|_| ApiError::BadRequest(format!("bad width in '{size}'")))?;
    let h: u32 = h
        .trim()
        .parse()
        .map_err(|_| ApiError::BadRequest(format!("bad height in '{size}'")))?;
    Ok((w.clamp(256, 1024), h.clamp(256, 1024)))
}

fn resolve_sd_model(state: &AppState, requested: &str) -> Option<PathBuf> {
    if !requested.is_empty() {
        let direct = state.models_dir.join(requested);
        if direct.is_file() {
            return Some(direct);
        }
        let dir = state.models_dir.join(requested);
        if dir.is_dir() {
            return find_sd_weights(&dir).into_iter().next();
        }
        return find_sd_weights(&state.models_dir)
            .into_iter()
            .find(|p| p.to_string_lossy().contains(requested));
    }
    find_sd_weights(&state.models_dir).into_iter().next()
}

async fn generate_image(
    State(state): State<AppState>,
    Json(req): Json<ImageRequest>,
) -> Result<Json<Value>, ApiError> {
    if req.prompt.trim().is_empty() {
        return Err(ApiError::BadRequest("prompt is required".into()));
    }
    let cli = state
        .sd_cli
        .clone()
        .ok_or_else(|| ApiError::Unavailable(
            "sd-cli is not configured (set LW_SD_CLI to the stable-diffusion.cpp binary)".into(),
        ))?;
    let model = resolve_sd_model(&state, &req.model)
        .ok_or_else(|| ApiError::Unavailable("no diffusion checkpoint under the models root".into()))?;
    let (width, height) = parse_size(&req.size)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out = std::env::temp_dir().join(format!("lw-sd-{stamp}.png"));
    let sd = SdRequest {
        model: model.clone(),
        prompt: req.prompt.clone(),
        negative: req.negative_prompt.clone(),
        out: out.clone(),
        width,
        height,
        steps: req.steps.unwrap_or(20).clamp(1, 50),
        cfg: req.cfg_scale.unwrap_or(7.0).clamp(1.0, 20.0),
        seed: req.seed.unwrap_or(42).max(0),
    };
    let started = Instant::now();
    let result = run(&cli, &sd.args(), &[], state.timeout)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    if !result.success() {
        let _ = tokio::fs::remove_file(&out).await;
        return Err(ApiError::Unavailable(result.error_detail()));
    }
    let bytes = tokio::fs::read(&out)
        .await
        .map_err(|e| ApiError::Internal(format!("sd-cli wrote no image: {e}")))?;
    let _ = tokio::fs::remove_file(&out).await;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(Json(json!({
        "created": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "data": [{"b64_json": b64}],
        "engine": "sd.cpp",
        "model": model.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        "size": format!("{width}x{height}"),
        "steps": sd.steps,
        "seed": sd.seed,
        "elapsed": started.elapsed().as_secs_f64(),
    })))
}

#[derive(Debug, Deserialize)]
struct LesApiRequest {
    #[serde(default)]
    model: String,
    prompt: String,
    #[serde(default = "default_les_tokens")]
    max_tokens: u32,
    #[serde(default = "default_les_context")]
    context: u32,
    #[serde(default = "default_les_threads")]
    threads: u32,
    #[serde(default = "default_les_temperature")]
    temperature: f32,
    #[serde(default)]
    slots: Option<u32>,
    #[serde(default = "default_les_depth")]
    depth: u32,
}

fn default_les_tokens() -> u32 {
    256
}
fn default_les_context() -> u32 {
    les::DEFAULT_CONTEXT
}
fn default_les_threads() -> u32 {
    les::DEFAULT_THREADS
}
fn default_les_temperature() -> f32 {
    0.2
}
fn default_les_depth() -> u32 {
    1
}

fn resolve_les_pair(state: &AppState, requested: &str) -> Option<(PathBuf, PathBuf)> {
    let dir = if requested.is_empty() {
        None
    } else {
        Some(state.models_dir.join(requested))
    };
    if let Some(dir) = dir {
        if dir.is_dir() {
            if let Some(pair) = find_les_pair(&dir) {
                return Some(pair);
            }
        }
    }
    if let Some(pair) = find_les_pair(&state.models_dir) {
        return Some(pair);
    }
    let entries = std::fs::read_dir(&state.models_dir).ok()?;
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            if let Some(pair) = find_les_pair(&entry.path()) {
                return Some(pair);
            }
        }
    }
    None
}

async fn generate_les(
    State(state): State<AppState>,
    Json(req): Json<LesApiRequest>,
) -> Result<Json<Value>, ApiError> {
    if req.prompt.trim().is_empty() {
        return Err(ApiError::BadRequest("prompt is required".into()));
    }
    let cli = state
        .les_cli
        .clone()
        .ok_or_else(|| ApiError::Unavailable(
            "llama.cpp-omni is not configured (set LW_LES_CLI to llama-mtmd-cli)".into(),
        ))?;
    let (model, mmproj) = resolve_les_pair(&state, &req.model)
        .ok_or_else(|| ApiError::Unavailable("no GGUF + mmproj pair under the models root".into()))?;
    let log = std::env::temp_dir().join(format!(
        "lw-les-{}.log",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let les_req = LesRequest {
        model,
        mmproj,
        image: None,
        prompt: req.prompt.clone(),
        max_tokens: req.max_tokens,
        context: req.context,
        threads: req.threads,
        temperature: req.temperature,
        slots: req.slots,
        log_file: Some(log.clone()),
    };
    let started = Instant::now();
    let result = run(&cli, &les_req.args(), &LesRequest::env(req.depth), state.timeout)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let log_text = tokio::fs::read_to_string(&log).await.unwrap_or_default();
    let _ = tokio::fs::remove_file(&log).await;
    if !result.success() {
        return Err(ApiError::Unavailable(result.error_detail()));
    }
    let text = les::clean_output(&result.stdout, &req.prompt);
    if text.is_empty() {
        return Err(ApiError::Unavailable("engine returned no text".into()));
    }
    Ok(Json(json!({
        "text": text,
        "decode_tps": les::parse_decode_tps(&log_text),
        "elapsed": started.elapsed().as_secs_f64(),
        "engine": "llama.cpp-omni-les",
    })))
}

/// Small helper for the CLI: print the models root as JSON.
pub fn models_json(root: &Path) -> Value {
    let data: Vec<Value> = discover(root)
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "kind": m.kind.as_str(),
                "size_mb": m.size_bytes / 1_000_000,
            })
        })
        .collect();
    json!({"root": root.display().to_string(), "models": data})
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn temp_models() -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("lw-server-{stamp}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sd15.gguf"), b"x").unwrap();
        dir
    }

    async fn body_json(response: Response) -> Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn healthz_and_models() {
        let dir = temp_models();
        let app = router(AppState::new(&dir));
        let res = app
            .clone()
            .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let res = app
            .oneshot(Request::get("/v1/models").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = body_json(res).await;
        assert_eq!(body["data"][0]["id"], "sd15.gguf");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn image_without_engine_is_503() {
        let dir = temp_models();
        let app = router(AppState::new(&dir));
        let body = json!({"prompt": "a cube"}).to_string();
        let res = app
            .oneshot(
                Request::post("/v1/images/generations")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn bad_size_is_400() {
        let dir = temp_models();
        let mut state = AppState::new(&dir);
        state.sd_cli = Some(dir.join("sd-cli"));
        let app = router(state);
        let body = json!({"prompt": "a cube", "size": "big"}).to_string();
        let res = app
            .oneshot(
                Request::post("/v1/images/generations")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn les_without_engine_is_503() {
        let dir = temp_models();
        let app = router(AppState::new(&dir));
        let body = json!({"prompt": "hello"}).to_string();
        let res = app
            .oneshot(
                Request::post("/v1/les/generate")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    fn write_script(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(path, body).unwrap();
        let mut perms = std::fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(path, perms).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn les_route_runs_the_engine_and_parses_its_reply() {
        let dir = temp_models();
        std::fs::write(dir.join("model.gguf"), b"x").unwrap();
        std::fs::write(dir.join("mmproj-model-f16.gguf"), b"x").unwrap();
        let fake = dir.join("fake-les.sh");
        write_script(
            &fake,
            "#!/bin/sh\n\
             log=\"\"\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in --log-file) log=\"$2\"; shift 2 ;; *) shift ;; esac\n\
             done\n\
             printf 'assistant\\nHello from the fake engine.\\n'\n\
             printf 'eval time = 10 ms / 1 run ( 10.0 ms per token, 55.5 tokens per second)\\n' > \"$log\"\n",
        );
        let mut state = AppState::new(&dir);
        state.les_cli = Some(fake);
        let app = router(state);
        let body = json!({"prompt": "hi"}).to_string();
        let res = app
            .oneshot(
                Request::post("/v1/les/generate")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        assert_eq!(body["text"], "Hello from the fake engine.");
        assert_eq!(body["decode_tps"], 55.5);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn image_route_runs_the_engine_and_returns_base64() {
        let dir = temp_models();
        let fake = dir.join("fake-sd.sh");
        // The last -o argument is the output path.
        write_script(
            &fake,
            "#!/bin/sh\n\
             out=\"\"\n\
             while [ $# -gt 0 ]; do\n\
               case \"$1\" in -o) out=\"$2\"; shift 2 ;; *) shift ;; esac\n\
             done\n\
             printf '\\211PNG\\r\\n\\032\\n' > \"$out\"\n",
        );
        let mut state = AppState::new(&dir);
        state.sd_cli = Some(fake);
        let app = router(state);
        let body = json!({"prompt": "a cube"}).to_string();
        let res = app
            .oneshot(
                Request::post("/v1/images/generations")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        assert_eq!(body["engine"], "sd.cpp");
        assert!(!body["data"][0]["b64_json"].as_str().unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
