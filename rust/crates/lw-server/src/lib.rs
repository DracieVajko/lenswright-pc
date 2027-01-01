//! Lenswright PC Rust server: the OpenAI-shaped surface over process-backed
//! engines. This is the Rust core from `docs/RUST-ENGINE-PLAN.md`, running as a
//! sidecar; the Python app can keep its WebUI and agents while pointing local
//! inference here.

pub mod active;
pub mod agent_discovery;
pub mod audio;
pub mod auth;
pub mod autostart;
pub mod batch;
mod canvas;
pub mod catalogue;
mod doctags;
pub mod documents;
pub mod hardware;
pub mod image_ops;
pub mod jobs;
pub mod live;
pub mod llm;
pub mod management;
pub mod media;
pub mod model3d;
pub mod model_catalog;
pub mod models;
pub mod net;
pub mod origin;
pub mod outputs;
pub mod parity;
pub mod paths;
pub mod realtime;
pub mod registry;
pub mod runtime_catalog;
pub mod runtime_packages;
mod sculta;
pub mod settings;
mod speech;
pub mod svg;
pub mod tasks;
pub mod tempclean;
pub mod update;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use lw_engine::{discover, find_les_pair, find_sd_weights, les, run, LesRequest, SdRequest};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::AuthConfig;
use axum::http::Request;
use jobs::JobRegistry;
use outputs::OutputStore;
use settings::SecretsStore;

/// Security headers middleware.
async fn security_headers(req: Request<axum::body::Body>, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    // Other sites may not embed pictures or data from this server.
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    res
}

#[derive(Clone, Debug)]
pub struct AppState {
    pub models_dir: PathBuf,
    pub data_dir: PathBuf,
    pub sd_cli: Option<PathBuf>,
    pub les_cli: Option<PathBuf>,
    pub whisper_cli: Option<PathBuf>,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub outputs: OutputStore,
    pub jobs: JobRegistry,
    pub model_manager: std::sync::Arc<models::ModelManager>,
    pub batch: batch::BatchRegistry,
    pub live: live::LiveSessions,
    /// One permit per heavy engine process. Serializing model loads keeps peak
    /// RAM to one checkpoint instead of one per concurrent request.
    pub engine_gate: std::sync::Arc<tokio::sync::Semaphore>,
    pub task_registry: tasks::TaskRegistry,
    pub secrets: SecretsStore,
    pub timeout: Duration,
    /// Engines working right now, each with its model in memory.
    pub active: active::ActiveEngines,
    /// Runs as a background service: no desktop to show a window on and no
    /// right to replace its own program files.
    pub is_service: bool,
    /// Arguments registered with the login-autostart entry (host-specific:
    /// `--minimized` for the desktop app, `--headless` for lw-native).
    pub autostart_args: Vec<String>,
}

impl AppState {
    pub fn new(models_dir: impl Into<PathBuf>) -> Self {
        let data_dir = std::env::var_os("LW_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("data"));
        Self::with_data_dir(models_dir, data_dir)
    }

    /// Everything the server writes (outputs, jobs, tasks, settings) goes
    /// under `data_dir`.
    pub fn with_data_dir(models_dir: impl Into<PathBuf>, data_dir: impl Into<PathBuf>) -> Self {
        let models_root: PathBuf = models_dir.into();
        let data_dir: PathBuf = data_dir.into();
        Self {
            models_dir: models_root.clone(),
            sd_cli: std::env::var_os("LW_SD_CLI").map(PathBuf::from),
            les_cli: std::env::var_os("LW_LES_CLI").map(PathBuf::from),
            whisper_cli: std::env::var_os("LW_WHISPER_CLI").map(PathBuf::from),
            ffmpeg: std::env::var_os("LW_FFMPEG")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("ffmpeg")),
            ffprobe: std::env::var_os("LW_FFPROBE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("ffprobe")),
            outputs: OutputStore::new(data_dir.join("outputs")),
            jobs: JobRegistry::with_file(data_dir.join("jobs.jsonl")),
            batch: batch::BatchRegistry::default(),
            live: live::LiveSessions::new(data_dir.join("outputs")),
            engine_gate: std::sync::Arc::new(tokio::sync::Semaphore::new(
                std::env::var("LW_MAX_ENGINES")
                    .ok()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 4),
            )),
            model_manager: std::sync::Arc::new(models::ModelManager::new(
                models_root.clone(),
                data_dir.join("custom_models.json"),
            )),
            task_registry: tasks::TaskRegistry::new(
                std::env::var_os("LW_TASKS_FILE")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| tasks::default_file(&data_dir)),
            ),
            secrets: SecretsStore::new(data_dir.join("secrets.json")),
            data_dir,
            timeout: Duration::from_secs(lw_engine::DEFAULT_TIMEOUT_SECS),
            active: active::ActiveEngines::default(),
            is_service: false,
            autostart_args: vec!["--minimized".to_string()],
        }
    }
}

impl AppState {
    pub fn runtime_packages_dir(&self) -> PathBuf {
        self.data_dir.join("runtime-packages")
    }

    pub fn managed_binary(&self, names: &[&str]) -> Option<PathBuf> {
        runtime_packages::find_binary(&self.runtime_packages_dir(), names)
    }

    pub fn sd_cli_path(&self) -> Option<PathBuf> {
        self.sd_cli
            .clone()
            .or_else(|| self.managed_binary(&["sd-cli"]))
    }

    pub fn les_cli_path(&self) -> Option<PathBuf> {
        self.les_cli
            .clone()
            .or_else(|| self.managed_binary(&["llama-mtmd-cli"]))
    }

    pub fn voice_cli_path(&self) -> Option<PathBuf> {
        self.managed_binary(&["llama-tts"])
    }

    pub fn whisper_cli_path(&self) -> Option<PathBuf> {
        self.whisper_cli
            .clone()
            .or_else(|| self.managed_binary(&["whisper-cli"]))
    }

    pub fn sculta_path(&self) -> Option<PathBuf> {
        self.managed_binary(&["sculta"])
    }

    pub fn ffmpeg_path(&self) -> PathBuf {
        if self.ffmpeg != *"ffmpeg" {
            self.ffmpeg.clone()
        } else {
            self.managed_binary(&["ffmpeg"])
                .unwrap_or_else(|| self.ffmpeg.clone())
        }
    }

    pub fn ffprobe_path(&self) -> PathBuf {
        if self.ffprobe != *"ffprobe" {
            self.ffprobe.clone()
        } else {
            self.managed_binary(&["ffprobe"])
                .unwrap_or_else(|| self.ffprobe.clone())
        }
    }
}

#[derive(serde::Deserialize)]
struct SvgBody {
    svg: String,
    #[serde(default)]
    request_id: String,
}

/// Sanitize model-written SVG and store it as an image output.
async fn document_svg(
    State(state): State<AppState>,
    Json(body): Json<SvgBody>,
) -> Result<Json<Value>, ApiError> {
    let clean = svg::sanitize(&body.svg).map_err(ApiError::BadRequest)?;
    let rid = if body.request_id.trim().is_empty() {
        "svg"
    } else {
        body.request_id.trim()
    };
    let stored = state
        .outputs
        .store_with_meta(
            "image",
            "svg",
            clean.as_bytes(),
            rid,
            &json!({"elapsed": 0.0, "engine": "svg-sanitizer"}),
        )
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Json(json!({"sanitized": clean, "output": stored})))
}

/// A multipart route: the default axum body limit is 2 MB, which rejects real
/// audio/video/model uploads before they reach the spool.
fn upload<H, T>(handler: H) -> axum::routing::MethodRouter<AppState>
where
    H: axum::handler::Handler<T, AppState>,
    T: 'static,
{
    let limit = usize::try_from(media::max_upload_bytes()).unwrap_or(usize::MAX);
    post(handler).layer(axum::extract::DefaultBodyLimit::max(limit))
}

/// JSON requests carry whole pictures as base64. The same limit as the one of
/// the phone for a request it passes on.
const MAX_JSON_BYTES: usize = 128 * 1024 * 1024;

/// Requests that axum itself refuses (broken JSON, missing field) get the
/// same kind of answer as all other errors.
async fn json_errors(req: Request<axum::body::Body>, next: Next) -> Response {
    let res = next.run(req).await;
    let plain = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_none_or(|kind| kind.starts_with("text/plain"));
    if !res.status().is_client_error() || !plain {
        return res;
    }
    let status = match res.status() {
        StatusCode::UNPROCESSABLE_ENTITY | StatusCode::UNSUPPORTED_MEDIA_TYPE => {
            StatusCode::BAD_REQUEST
        }
        status => status,
    };
    let allow = res.headers().get(header::ALLOW).cloned();
    let body = axum::body::to_bytes(res.into_body(), 64 * 1024)
        .await
        .unwrap_or_default();
    let reason = String::from_utf8_lossy(&body).trim().to_string();
    let reason = if reason.is_empty() {
        status.canonical_reason().unwrap_or("error").to_string()
    } else {
        reason
    };
    let answer = Json(json!({"error": reason, "detail": reason}));
    let mut res = (status, answer).into_response();
    if let Some(allow) = allow {
        res.headers_mut().insert(header::ALLOW, allow);
    }
    res
}

pub(crate) fn is_form(request: &axum::extract::Request) -> bool {
    request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|kind| kind.to_ascii_lowercase().starts_with("multipart/form-data"))
}

pub fn router(state: AppState, listen_lan: bool) -> Router {
    let auth = AuthConfig::new(std::sync::Arc::new(state.secrets.clone()), listen_lan);
    Router::new()
        .route("/", get(webui))
        .route("/webui", get(webui))
        .route("/health", get(healthz))
        .route("/healthz", get(healthz))
        .route("/v1/images/progress/{id}", get(image_progress))
        .route("/v1/update/check", get(update_check))
        .route("/v1/update/apply", post(update_apply))
        .route("/v1/models", get(list_models))
        .route("/v1/models/resident", get(resident_models))
        .route("/v1/models/warm", get(warm_model_get).post(warm_model))
        .route("/v1/models/preflight", post(preflight_model))
        .route("/v1/models/find", get(find_models))
        .route("/v1/models/catalog", get(models_catalog))
        .route("/v1/models/transports", get(model_transports))
        .route("/v1/models/custom", get(list_custom_models))
        .route("/v1/models/add", post(add_custom_model))
        .route("/v1/models/import", upload(import_custom_model))
        .route("/v1/models/delete", post(delete_custom_model))
        .route("/v1/models/uninstall", post(uninstall_model))
        .route("/v1/models/release", post(release_model))
        .route("/v1/models/install", post(install_custom_model))
        .route("/v1/models/cancel", post(cancel_custom_model))
        .route("/v1/models/status/{id}", get(custom_model_status))
        .route("/v1/models/add/status/{id}", get(custom_model_status))
        .route("/v1/models/verify/{id}", post(verify_custom_model))
        .route("/v1/models/progress/{id}", get(custom_model_progress))
        .route("/v1/catalogue/models", get(get_catalogue))
        .route("/v1/catalogue/models/{model_id}", get(get_catalogue_model))
        .route("/v1/catalogue/categories", get(get_categories))
        .route("/v1/catalogue/resolve/{local_id}", get(resolve_catalogue))
        .route(
            "/v1/catalogue/models/{model_id}/compatibility",
            post(compatibility),
        )
        .route("/v1/device/profile", get(device_profile_route))
        .route("/v1/studios", get(management::studios_route))
        .route(
            "/v1/upscale/vendors",
            get(management::upscale_vendors_route),
        )
        .route("/v1/studios/{id}", get(studio_one))
        .route("/v1/studios/recommend", post(management::recommend_route))
        .route("/v1/doctor", get(management::doctor_route))
        .route(
            "/v1/diagnostics/preview",
            get(management::diagnostics_route),
        )
        .route("/v1/runtimes", get(runtimes))
        .route("/v1/runtimes/{id}", get(runtime_one))
        .route("/v1/runtimes/catalog", get(runtime_catalog))
        .route("/v1/runtime-catalog", get(runtime_catalog_list))
        .route(
            "/v1/runtime-catalog/{runtime_id}/install",
            post(runtime_catalog_install),
        )
        .route("/v1/runtime-packages", get(runtime_packages_list))
        .route(
            "/v1/runtime-packages/{runtime_id}/install",
            post(runtime_package_install),
        )
        .route(
            "/v1/runtime-packages/{runtime_id}",
            axum::routing::delete(runtime_package_delete),
        )
        .route("/v1/text/process", post(text_process))
        .route("/v1/moe/cache-plan", get(moe_cache_plan))
        .route("/v1/context/estimate", get(context_estimate))
        .route("/v1/cleanup", post(cleanup_temp))
        .route("/v1/batch", post(create_batch))
        .route("/v1/batch/{bid}", get(get_batch))
        .route("/v1/batch/{bid}/cancel", post(cancel_batch))
        .route("/v1/live/sessions", post(live_create))
        .route("/v1/live/sessions/{sid}", get(live_status))
        .route("/v1/live/sessions/{sid}/append", post(live_append))
        .route("/v1/live/sessions/{sid}/close", post(live_close))
        .route(
            "/v1/realtime",
            get(realtime::socket).post(realtime::not_a_socket),
        )
        .route(
            "/v1/benchmarks",
            get(list_benchmarks_route).post(create_benchmark),
        )
        .route("/v1/images/generations", post(generate_image))
        .route("/v1/images/edits", post(image_ops::edits))
        .route("/v1/images/inpaint", post(image_ops::inpaint))
        .route("/v1/images/outpaint", post(image_ops::outpaint))
        .route("/v1/images/harmonize", post(image_ops::harmonize))
        .route("/v1/images/restore", post(image_ops::restore))
        .route("/v1/images/upscale", post(image_ops::upscale))
        .route("/v1/images/colorize", post(image_ops::colorize))
        .route("/v1/images/face-restore", post(image_ops::face_restore))
        .route(
            "/v1/images/restore-upscale",
            post(image_ops::restore_upscale),
        )
        .route("/v1/images/caption", post(vision_caption))
        .route("/v1/images/ocr", post(vision_ocr))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/connections", get(connections))
        .route("/v1/3d/status", get(model3d::status))
        .route("/v1/3d/generate", post(model3d::generate))
        .route("/v1/3d/open", post(model3d::open_in_blender))
        .route("/v1/3d/send", post(model3d::send_to_blender))
        .route("/v1/audio/voices", get(audio::voices))
        .route("/v1/audio/speech", post(audio::speech))
        .route("/v1/audio/transcriptions", upload(audio::transcribe))
        .route("/v1/audio/translations", upload(audio::translate))
        .route("/v1/jobs", get(list_jobs))
        .route("/v1/jobs/{rid}", get(get_job))
        .route("/v1/jobs/{rid}/cancel", post(cancel_job))
        .route("/v1/settings", get(get_settings))
        .route("/v1/settings/secrets", get(get_secrets).put(put_secrets))
        .route("/v1/settings/secrets/test/llm", post(test_llm))
        .route("/v1/settings/secrets/test/hf", post(test_hf))
        .route("/v1/autostart", get(autostart_info).post(set_autostart))
        .route("/v1/ffmpeg/presets", get(media::presets))
        .route("/v1/ffmpeg/convert-video", upload(media::convert_video))
        .route("/v1/ffmpeg/convert-audio", upload(media::convert_audio))
        .route("/v1/ffmpeg/convert-image", upload(media::convert_image))
        .route("/v1/ffmpeg/extract-audio", upload(media::extract_audio))
        .route("/v1/ffmpeg/trim", upload(media::trim))
        .route("/v1/ffmpeg/compress", upload(media::compress))
        .route("/v1/ffmpeg/info", upload(media::info))
        .route("/v1/ffmpeg/run", upload(media::raw))
        .route("/v1/videos/upscale", upload(media::video_upscale))
        .route("/v1/documents/extract", upload(documents::document_extract))
        .route("/v1/documents/svg", post(document_svg))
        .route("/v1/tasks", get(tasks::list).post(tasks::create))
        .route(
            "/v1/tasks/{task_id}",
            axum::routing::put(tasks::update).delete(tasks::delete),
        )
        .route("/v1/tasks/{task_id}/run", post(tasks::run_now))
        .route("/v1/outputs", get(list_outputs))
        .route("/v1/outputs/open", post(open_output_folder))
        .route("/v1/outputs/open-file", post(open_output_file))
        .route("/v1/outputs/{*rel}", get(get_output).delete(delete_output))
        .fallback(parity::fallback)
        .layer(axum::extract::DefaultBodyLimit::max(MAX_JSON_BYTES))
        .layer(axum::Extension(auth.clone()))
        .layer(axum::middleware::from_fn(
            origin::reject_cross_origin_writes,
        ))
        .layer(axum::middleware::from_fn(origin::reject_foreign_hosts))
        .layer(axum::middleware::from_fn_with_state(
            auth.clone(),
            auth::auth_middleware,
        ))
        .layer(axum::middleware::from_fn(json_errors))
        .layer(axum::middleware::from_fn(security_headers))
        .with_state(state)
}

#[derive(Debug, Deserialize)]
struct OutputsQuery {
    kind: Option<String>,
    limit: Option<usize>,
}

async fn list_outputs(State(state): State<AppState>, Query(q): Query<OutputsQuery>) -> Json<Value> {
    let items = state
        .outputs
        .list(q.kind.as_deref(), q.limit.unwrap_or(200).clamp(1, 1000));
    Json(json!({
        "dir": state.outputs.root().display().to_string(),
        "outputs": items,
        "count": items.len(),
    }))
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "opus" => "audio/opus",
        "flac" => "audio/flac",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "glb" => "model/gltf-binary",
        "stl" => "model/stl",
        "json" => "application/json",
        "md" => "text/markdown",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

async fn get_output(
    State(state): State<AppState>,
    AxumPath(rel): AxumPath<String>,
) -> Result<Response, ApiError> {
    let path = state
        .outputs
        .path_for(&rel)
        .ok_or_else(|| ApiError::NotFound(format!("unknown output: {rel}")))?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot read output: {e}")))?;
    let mime = content_type(&path);
    Ok(([(header::CONTENT_TYPE, mime)], bytes).into_response())
}

async fn delete_output(
    State(state): State<AppState>,
    AxumPath(rel): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    if state.outputs.delete(&rel) {
        Ok(Json(json!({"path": rel, "deleted": true})))
    } else {
        Err(ApiError::NotFound(format!("unknown output: {rel}")))
    }
}

/// Open the outputs folder in the OS file manager (no request body).
async fn open_output_folder(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let root = state.outputs.root().to_path_buf();
    let _ = std::fs::create_dir_all(&root);
    open_target(&root, true).map_err(ApiError::Unavailable)?;
    Ok(Json(json!({
        "opened": true,
        "dir": root.display().to_string(),
    })))
}

#[derive(Debug, Deserialize)]
struct OpenFileRequest {
    path: String,
}

/// Open one output file with the default OS application.
async fn open_output_file(
    State(state): State<AppState>,
    Json(req): Json<OpenFileRequest>,
) -> Result<Json<Value>, ApiError> {
    let rel = req.path.trim().to_string();
    if rel.is_empty() {
        return Err(ApiError::BadRequest("path is required".into()));
    }
    let path = state
        .outputs
        .path_for(&rel)
        .ok_or_else(|| ApiError::NotFound(format!("unknown output: {rel}")))?;
    open_target(&path, false).map_err(ApiError::Unavailable)?;
    Ok(Json(json!({"opened": true, "path": rel})))
}

/// Open a file with its usual program, or a folder in the file manager.
///
/// Only pictures, sound, video, text and documents: opening a program would
/// start it.
fn open_target(path: &Path, folder: bool) -> Result<(), String> {
    if !folder && content_type(path) == "application/octet-stream" {
        return Err(
            "This type of file cannot be opened from here. Open the folder instead.".into(),
        );
    }
    lw_engine::open::path(path)
}

pub async fn serve(
    state: AppState,
    addr: std::net::SocketAddr,
    listen_lan: bool,
) -> anyhow::Result<()> {
    require_lan_auth(&state, listen_lan)?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    eprintln!(
        "lw-server: listening on http://{addr} (models: {})",
        state.models_dir.display()
    );
    spawn_scheduler(state.clone());
    let data_dir = state.data_dir.clone();
    announce(&state, listener.local_addr().unwrap_or(addr));
    let served = axum::serve(listener, router(state, listen_lan))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await;
    agent_discovery::remove_own(&data_dir);
    served?;
    Ok(())
}

/// Serve on an already-bound listener (the desktop app binds port 0 and hands
/// the socket over so it knows the real address before the window opens).
pub async fn serve_listener(
    state: AppState,
    listener: tokio::net::TcpListener,
    listen_lan: bool,
) -> anyhow::Result<()> {
    require_lan_auth(&state, listen_lan)?;
    spawn_scheduler(state.clone());
    if let Ok(addr) = listener.local_addr() {
        announce(&state, addr);
    }
    let data_dir = state.data_dir.clone();
    let served = axum::serve(listener, router(state, listen_lan)).await;
    agent_discovery::remove_own(&data_dir);
    served?;
    Ok(())
}

/// Write `<data>/agent.json` so local agent tools find this server.
fn announce(state: &AppState, addr: std::net::SocketAddr) {
    let auth = AuthConfig::new(std::sync::Arc::new(state.secrets.clone()), false);
    if let Err(e) = agent_discovery::write(&state.data_dir, addr, auth.effective_token().is_some())
    {
        tracing::warn!("cannot write the agent discovery file: {e}");
    }
}

/// Refuse an unauthenticated LAN bind unless the operator opted in.
fn require_lan_auth(state: &AppState, listen_lan: bool) -> anyhow::Result<()> {
    if listen_lan && !lan_ready(state) {
        anyhow::bail!(
            "refusing to listen on the LAN without an API token: set \
             LENSWRIGHT_API_TOKEN or the api_token setting, or opt into an \
             insecure network with LENSWRIGHT_ALLOW_INSECURE_LAN=1"
        );
    }
    Ok(())
}

/// Whether this server may listen on the LAN: it has an API token, or the
/// operator explicitly opted into an insecure network.
pub fn lan_ready(state: &AppState) -> bool {
    let auth = AuthConfig::new(std::sync::Arc::new(state.secrets.clone()), false);
    auth::lan_auth_ok(
        true,
        auth.effective_token().is_some(),
        auth::insecure_lan_allowed(),
    )
}

/// Background loop that runs scheduled tasks when they are due.
///
/// `tasks::tick` checks `next_run` for every task and executes the due ones;
/// without this loop nothing would ever run on a schedule.
fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(30));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            tasks::tick(&state).await;
        }
    });
}

async fn webui() -> Response {
    let html = include_str!("../../../../pc/webui_unified.html");
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        html,
    )
        .into_response()
}

/// Move a corrupt persisted state file aside (`.corrupt`) so it is never
/// silently overwritten on the next save. Returns a description for the log.
pub(crate) fn quarantine_corrupt(path: &Path) -> String {
    let mut backup = path.as_os_str().to_os_string();
    backup.push(".corrupt");
    let backup = PathBuf::from(backup);
    match std::fs::rename(path, &backup) {
        Ok(()) => backup.display().to_string(),
        Err(e) => format!("{} (could not move aside: {e})", path.display()),
    }
}

async fn healthz() -> Json<Value> {
    Json(json!({"status": "ok", "engine": "lw-server"}))
}

/// The job with the request id of the picture.
async fn image_progress(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Json<Value> {
    let Some(job) = state.jobs.get(&id) else {
        return Json(json!({"id": id, "status": "unknown", "step": 0, "total": 0, "percent": 0}));
    };
    let mut numbers = job
        .message
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<u64>().ok());
    let (step, total) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
    Json(json!({
        "id": id, "status": job.state, "step": step, "total": total,
        "percent": job.percent, "error": job.error,
    }))
}

/// Read "5/20" from the progress bar of sd-cli and tell the job. The bar of
/// loading the model looks the same but counts something else than `steps`.
pub(crate) fn painting_progress(
    state: &AppState,
    job: &str,
    printed: &[u8],
    steps: u32,
    index: u32,
    count: u32,
) {
    let tail = &printed[printed.len().saturating_sub(400)..];
    let Some(step) = painted_steps(&String::from_utf8_lossy(tail), steps) else {
        return;
    };
    let (all, done) = (u64::from(steps * count), u64::from(steps * index + step));
    state.jobs.update(job, |job| {
        job.percent = (done * 100 / all.max(1)).min(99);
        job.message = format!("step {done} of {all}");
    });
}

fn painted_steps(printed: &str, steps: u32) -> Option<u32> {
    let after = printed.rsplit('|').next()?;
    let (step, rest) = after.trim_start().split_once('/')?;
    let total: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (total.parse() == Ok(steps)).then(|| step.parse().ok())?
}

/// The wanted seed, or a new one: the same text gives another picture then.
pub(crate) fn seed_or_new(wanted: Option<i64>) -> i64 {
    wanted.filter(|seed| *seed >= 0).unwrap_or_else(|| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        (nanos / 100 % 2_147_483_647) as i64
    })
}

async fn update_check(State(state): State<AppState>) -> Json<Value> {
    Json(update::check(state.is_service).await)
}

async fn update_apply(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let (ok, value) = update::apply(&state.data_dir, state.is_service).await;
    let status = if ok {
        StatusCode::OK
    } else {
        StatusCode::CONFLICT
    };
    (status, Json(value))
}

/// Cheap upper-ish estimate for the context bar: the larger of a word count
/// and a 4-chars-per-token heuristic. It is an estimate, not a tokenizer.
pub fn estimate_tokens(text: &str) -> u32 {
    if text.trim().is_empty() {
        return 0;
    }
    let words = text.split_whitespace().count() as u32;
    let by_chars = ((text.chars().count() as f64) / 4.0).ceil() as u32;
    words.max(by_chars).max(1)
}

#[derive(Debug, Deserialize)]
struct ContextQuery {
    #[serde(default)]
    text: String,
    context: Option<u32>,
}

async fn context_estimate(Query(q): Query<ContextQuery>) -> Json<Value> {
    let tokens = estimate_tokens(&q.text);
    let context = q.context.unwrap_or(4096).clamp(128, 1_000_000);
    Json(json!({
        "tokens": tokens,
        "context": context,
        "percent": (tokens.min(context) * 100 / context),
        "fits": tokens <= context,
    }))
}

#[derive(Debug, Deserialize)]
struct FindQuery {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct WarmBody {
    #[serde(default)]
    pub(crate) model: String,
}

async fn warm_model(Json(body): Json<WarmBody>) -> Json<Value> {
    Json(json!({
        "model": body.model,
        "warmed": false,
        "reason": "engines are process-backed and load per request; there is no resident model to warm",
    }))
}

async fn warm_model_get() -> Json<Value> {
    Json(json!({
        "warmed": false,
        "reason": "engines are process-backed and load per request; there is no resident model to warm",
    }))
}

#[derive(Debug, Deserialize)]
struct PreflightBody {
    #[serde(default)]
    model: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    slots: Option<usize>,
    #[serde(default)]
    expert_mb: Option<usize>,
}

async fn preflight_model(
    State(state): State<AppState>,
    Json(body): Json<PreflightBody>,
) -> Result<Json<Value>, ApiError> {
    let requested = if body.model.trim().is_empty() {
        body.id.clone()
    } else {
        body.model.clone()
    };
    let path = catalogue::find_path(&state.models_dir, &requested).or_else(|| {
        let dir = catalogue::find_inside(&state.models_dir, &requested)?;
        discover(&dir)
            .into_iter()
            .max_by_key(|m| m.size_bytes)
            .map(|m| m.path)
    });
    let Some(path) = path else {
        let custom = state
            .model_manager
            .list_custom()
            .into_iter()
            .find(|c| c["id"].as_str() == Some(requested.as_str()));
        if let Some(entry) = custom {
            let installed = state.model_manager.status(&requested)["installed"] == true;
            return Ok(Json(json!({
                "id": requested,
                "ok": true,
                "installed": installed,
                "downloadable": true,
                "transport": "curl",
                "url": entry["url"],
                "note": "direct URL; the downloader verifies the stored SHA-256 after fetching",
            })));
        }
        return Ok(Json(json!({
            "ok": false,
            "error": format!("model not found: {requested}"),
        })));
    };
    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let profile = catalogue::CompatibilityProfile::for_state(&state);
    let kind = lw_engine::models::classify(&path);
    let runtime = match kind {
        lw_engine::ModelKind::Les => "llama.cpp-omni",
        lw_engine::ModelKind::Diffusion => "stable-diffusion.cpp",
        lw_engine::ModelKind::Other => "",
    };
    let size_gb = size as f64 / 1_000_000_000.0;
    let need = ((size_gb * 1.2 + if runtime.is_empty() { 0.5 } else { 2.0 }).max(2.0) * 10.0)
        .round()
        / 10.0;
    let gguf = if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("gguf"))
        .unwrap_or(false)
    {
        lw_gguf::Gguf::read(&path).ok().map(|g| {
            json!({
                "version": g.version,
                "quant": g.quant(),
                "architecture": g.architecture(),
                "context_length": g.context_length(),
                "parameter_count": g.parameter_count(),
                "tensor_count": g.tensors.len(),
            })
        })
    } else {
        None
    };
    let fit = profile.evaluate(Some(size as f64 / 1e9), Some(need), runtime);
    let moe = body.slots.map(|slots| {
        let config = lw_moe::CacheConfig {
            layers: 40,
            slots_per_layer: slots,
            expert_bytes: body.expert_mb.unwrap_or(2) * 1024 * 1024,
        };
        json!({
            "resident_mb": config.resident_bytes() / (1024 * 1024),
            "valid": config.validate(8).is_ok(),
        })
    });
    Ok(Json(json!({
        "ok": fit["status"] == "READY",
        "model": body.model,
        "size_mb": size / 1_000_000,
        "kind": kind.as_str(),
        "engine": runtime,
        "gguf": gguf,
        "compatibility": fit,
        "moe": moe,
    })))
}

async fn live_create(
    State(state): State<AppState>,
    Json(body): Json<live::CreateBody>,
) -> Json<Value> {
    Json(state.live.create(&body.language, &body.model, &body.label))
}

async fn live_status(
    State(state): State<AppState>,
    AxumPath(sid): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    state
        .live
        .status(&sid)
        .map(Json)
        .ok_or_else(|| ApiError::NotFound(format!("unknown live session: {sid}")))
}

async fn live_append(
    State(state): State<AppState>,
    AxumPath(sid): AxumPath<String>,
    Json(body): Json<live::AppendBody>,
) -> Result<Json<Value>, ApiError> {
    state
        .live
        .append(
            &sid,
            &body.source,
            &body.text,
            &body.item_id,
            body.elapsed_ms,
        )
        .map(Json)
        .map_err(live_error)
}

fn live_error(err: live::LiveError) -> ApiError {
    use live::LiveError;
    match err {
        LiveError::UnknownSession(m) => ApiError::NotFound(m),
        LiveError::Closed(m) => ApiError::Conflict(m),
        LiveError::BadSource(m) => ApiError::BadRequest(m),
        LiveError::Io(m) => ApiError::Internal(m),
    }
}

async fn live_close(
    State(state): State<AppState>,
    AxumPath(sid): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    state.live.close(&sid).map(Json).map_err(live_error)
}

#[derive(Debug, Deserialize)]
struct BatchBody {
    jobs: Vec<Value>,
    #[serde(default = "default_stop_on_error")]
    stop_on_error: bool,
    #[serde(default)]
    request_id: String,
}

fn default_stop_on_error() -> bool {
    true
}

async fn create_batch(
    State(state): State<AppState>,
    Json(body): Json<BatchBody>,
) -> Result<Json<Value>, ApiError> {
    if body.jobs.is_empty() {
        return Err(ApiError::BadRequest("no jobs".into()));
    }
    if body.jobs.len() > 256 {
        return Err(ApiError::BadRequest("too many jobs (max 256)".into()));
    }
    Ok(Json(state.batch.start(
        state.clone(),
        body.jobs,
        body.stop_on_error,
        body.request_id,
    )))
}

async fn get_batch(
    State(state): State<AppState>,
    AxumPath(bid): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    state
        .batch
        .get(&bid)
        .map(Json)
        .ok_or_else(|| ApiError::NotFound(format!("unknown batch: {bid}")))
}

async fn cancel_batch(
    State(state): State<AppState>,
    AxumPath(bid): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    if state.batch.get(&bid).is_none() {
        return Err(ApiError::NotFound(format!("unknown batch: {bid}")));
    }
    Ok(Json(
        json!({"id": bid, "cancelled": state.batch.cancel(&bid)}),
    ))
}

#[derive(Debug, serde::Deserialize)]
struct CleanupBody {
    #[serde(default)]
    dry_run: bool,
}

async fn cleanup_temp(Json(body): Json<CleanupBody>) -> Json<Value> {
    let root = tempclean::default_root();
    let age = tempclean::MANUAL_AGE;
    let (removed, would_remove, report) = if body.dry_run {
        let r = tempclean::measure(&root, age);
        (0, r.items, r)
    } else {
        let r = tempclean::clean(&root, age);
        (r.items, 0, r)
    };
    Json(json!({
        "dry_run": body.dry_run,
        "removed": removed,
        "would_remove": would_remove,
        "skipped": report.skipped,
        "bytes": report.bytes,
        "scope": "Lenswright temporary files only; outputs and models are untouched",
    }))
}

async fn resident_models(State(state): State<AppState>) -> Json<Value> {
    let resident = state.active.list();
    let loaded = !resident.is_empty();
    let note = if loaded {
        "This model is in memory while its job runs. The memory is free again right after."
    } else {
        "No model is in memory. The next job loads the model it needs and frees it at the end."
    };
    Json(json!({"loaded": loaded, "resident": resident, "note": note}))
}

/// Percent-encode one query value.
fn encode_query(text: &str) -> String {
    models::encode_repo_path(text).replace('/', "%2F")
}

fn hf_options(token: &Option<String>) -> net::Options<'_> {
    net::Options {
        https_only: true,
        hf_token: token.as_deref(),
        max_bytes: Some(32 * 1024 * 1024),
    }
}

async fn find_models(
    State(state): State<AppState>,
    Query(q): Query<FindQuery>,
) -> Result<Json<Value>, ApiError> {
    let needle = q.q.trim().to_string();
    let limit = q.limit.unwrap_or(15).clamp(1, 50).to_string();
    if needle.is_empty() {
        let items: Vec<Value> = discover(&state.models_dir)
            .into_iter()
            .take(limit.parse().unwrap_or(15))
            .map(|m| {
                json!({
                    "id": m.id, "kind": m.kind.as_str(), "size_mb": m.size_bytes / 1_000_000,
                })
            })
            .collect();
        return Ok(Json(
            json!({"models": items, "count": items.len(), "source": "local"}),
        ));
    }
    let token = state.secrets.hf_token();
    let value = net::get_json(
        &format!(
            "https://huggingface.co/api/models?search={}&limit={limit}",
            encode_query(&needle)
        ),
        &hf_options(&token),
    )
    .await
    .map_err(ApiError::Unavailable)?;
    let rows = value.as_array().ok_or_else(|| {
        ApiError::Unavailable("HuggingFace returned an unexpected response".into())
    })?;
    let models: Vec<Value> = rows
        .iter()
        .map(|m| {
            json!({
                "id": m["id"],
                "pipeline_tag": m["pipeline_tag"],
                "library": m["library_name"],
                "downloads": m["downloads"],
                "likes": m["likes"],
                "gated": m["gated"],
            })
        })
        .collect();
    Ok(Json(
        json!({"models": models, "count": models.len(), "source": "huggingface"}),
    ))
}

async fn models_catalog(State(state): State<AppState>) -> Json<Value> {
    Json(model_catalog::catalog_json(
        &state,
        &catalogue::CompatibilityProfile::for_state(&state),
    ))
}

async fn model_transports() -> Json<Value> {
    Json(json!({
        "http": {"available": true, "detail": "curl with resume and retries"},
        "xet": {"available": false, "reason": "Xet needs the HuggingFace client; direct URLs use HTTP"},
        "auto_resolves_to": "https",
        "partials_resumable": true,
        "transports": [
            {"id": "https", "label": "Direct URL (https)"},
            {"id": "local_import", "label": "Import a file from this PC"},
        ],
        "downloader": "curl",
    }))
}

async fn get_catalogue_model(
    AxumPath(model_id): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    let profile = catalogue::CompatibilityProfile::local();
    catalogue::builtin(&[])
        .into_iter()
        .find(|e| e.id == model_id)
        .map(|e| Json(e.to_json(&profile)))
        .ok_or_else(|| ApiError::NotFound(format!("unknown catalogue model: {model_id}")))
}

async fn studio_one(AxumPath(id): AxumPath<String>) -> Result<Json<Value>, ApiError> {
    management::studios()["studios"]
        .as_array()
        .and_then(|items| items.iter().find(|s| s["id"] == id.as_str()).cloned())
        .map(Json)
        .ok_or_else(|| ApiError::NotFound(format!("unknown studio: {id}")))
}

async fn runtime_one(AxumPath(id): AxumPath<String>) -> Result<Json<Value>, ApiError> {
    let catalog = registry::manifest_catalog();
    let entry = catalog["manifests"].as_array().and_then(|items| {
        items
            .iter()
            .find(|m| m["runtime_id"] == id.as_str())
            .cloned()
    });
    let manifest = entry.ok_or_else(|| ApiError::NotFound(format!("unknown runtime: {id}")))?;
    Ok(Json(json!({
        "manifest": manifest,
        "detected": false,
        "support_level": "NOT_DETECTED",
        "evidence": ["listed in the catalog; no manifest file was probed"],
    })))
}

#[derive(Debug, Deserialize)]
struct TextProcessBody {
    text: String,
    #[serde(default)]
    instruction: Option<String>,
    #[serde(default)]
    target_lang: Option<String>,
    #[serde(default)]
    operation: Option<String>,
}

/// Change a text with the connected text model.
pub(crate) async fn edit_text(
    state: &AppState,
    instruction: &str,
    text: &str,
) -> Result<String, ApiError> {
    let system = "You edit text. Return only the resulting text, no explanation.";
    let prompt = format!("Task: {instruction}\n\nText:\n{text}");
    text_model(state)?
        .ask(system, &prompt)
        .await
        .map_err(ApiError::Unavailable)
}

/// The connected program that writes text. Lenswright has no such model.
pub(crate) fn text_model(state: &AppState) -> Result<llm::Provider, ApiError> {
    llm::Provider::configured(&state.secrets, state.timeout).ok_or_else(|| {
        ApiError::Unavailable(
            "No text model is connected. Choose a program in Settings > Text model.".into(),
        )
    })
}

/// Programs on this PC that offer text models, and which one is chosen.
async fn connections(State(state): State<AppState>) -> Json<Value> {
    Json(llm::connections(&state.secrets).await)
}

async fn text_process(
    State(state): State<AppState>,
    Json(body): Json<TextProcessBody>,
) -> Result<Json<Value>, ApiError> {
    if body.text.trim().is_empty() {
        return Err(ApiError::BadRequest("text is required".into()));
    }
    let operation = body
        .operation
        .or(body.instruction)
        .unwrap_or_else(|| "cleanup".into());
    let lang = body.target_lang.unwrap_or_else(|| "sk".into());
    let started = Instant::now();
    let text = edit_text(
        &state,
        &format!("{operation}. Target language: {lang}."),
        &body.text,
    )
    .await?;
    Ok(Json(json!({
        "text": text,
        "operation": operation,
        "target_lang": lang,
        "elapsed": started.elapsed().as_secs_f64(),
    })))
}

async fn import_custom_model(
    State(state): State<AppState>,
    mp: axum::extract::Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = media::read_upload(mp).await?;
    let name = up.field("name", "");
    let kind = up.field("kind", "custom");
    let engine = up.field("engine", "custom");
    state
        .model_manager
        .import_file(&name, &kind, &engine, &up.filename, &up.file_path)
        .map(Json)
        .map_err(ApiError::BadRequest)
}

async fn uninstall_model(
    State(state): State<AppState>,
    Json(body): Json<IdBody>,
) -> Result<Json<Value>, ApiError> {
    let removed = models::ModelManager::uninstall(&state.models_dir, &body.id)
        .map_err(ApiError::BadRequest)?;
    // A custom registry entry must not survive its files.
    if !removed {
        return Err(ApiError::NotFound(format!("unknown model: {}", body.id)));
    }
    let _ = state.model_manager.remove(&body.id);
    Ok(Json(json!({"id": body.id, "removed": removed})))
}

async fn release_model(Json(body): Json<WarmBody>) -> Json<Value> {
    Json(json!({
        "model": body.model,
        "released": false,
        "reason": "Nothing to free: every engine gives its memory back when its job ends.",
    }))
}

#[derive(Debug, Deserialize)]
struct AddModelBody {
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    repo_id: String,
    /// A model of the built-in list (`ready` in /v1/catalogue/models).
    #[serde(default)]
    ready_id: String,
}

#[derive(Debug, Deserialize)]
struct IdBody {
    #[serde(default, alias = "name")]
    id: String,
}

async fn list_custom_models(State(state): State<AppState>) -> Json<Value> {
    let items = state.model_manager.list_custom();
    Json(json!({"models": items, "count": items.len()}))
}

fn valid_repo_id(repo: &str) -> bool {
    let parts: Vec<&str> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|p| {
            !p.is_empty()
                && !p.contains("..")
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        })
}

async fn add_custom_model(
    State(state): State<AppState>,
    Json(body): Json<AddModelBody>,
) -> Result<Json<Value>, ApiError> {
    if !body.ready_id.is_empty() {
        let manager = &state.model_manager;
        let entry = manager
            .add_ready(&body.ready_id)
            .map_err(ApiError::BadRequest)?;
        let started = manager
            .start_download(&body.ready_id, state.secrets.hf_token())
            .map_err(ApiError::BadRequest)?;
        return Ok(Json(json!({
            "id": body.ready_id,
            "name": entry["label"],
            "state": started["state"],
        })));
    }
    if !body.url.trim().is_empty() {
        let name = if body.name.trim().is_empty() {
            body.url
                .trim()
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("model")
                .to_string()
        } else {
            body.name.trim().to_string()
        };
        let entry = state
            .model_manager
            .add(&name, &body.kind, &body.url, &body.label)
            .map_err(ApiError::BadRequest)?;
        let id = entry["id"].as_str().unwrap_or("").to_string();
        let started = state
            .model_manager
            .start_download(&id, state.secrets.hf_token())
            .map_err(ApiError::BadRequest)?;
        return Ok(Json(json!({
            "id": id,
            "name": name,
            "url": body.url,
            "state": started["state"],
        })));
    }
    let repo = body.repo_id.trim();
    if repo.is_empty() {
        return Err(ApiError::BadRequest("url or repo_id is required".into()));
    }
    if !valid_repo_id(repo) {
        return Err(ApiError::BadRequest(format!("invalid repo_id: {repo}")));
    }
    let token = state.secrets.hf_token();
    let info = net::get_json(
        &format!(
            "https://huggingface.co/api/models/{}",
            models::encode_repo_path(repo)
        ),
        &hf_options(&token),
    )
    .await
    .map_err(ApiError::Unavailable)?;
    let files: Vec<String> = info["siblings"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row["rfilename"].as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    if files.is_empty() {
        return Err(ApiError::BadRequest(format!(
            "HuggingFace returned no files for {repo} (gated or missing)"
        )));
    }
    let file = models::pick_repo_file(&files).map_err(ApiError::BadRequest)?;
    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}",
        models::encode_repo_path(repo),
        models::encode_repo_path(&file)
    );
    let name = if body.name.trim().is_empty() {
        repo.rsplit('/').next().unwrap_or(repo).to_string()
    } else {
        body.name.trim().to_string()
    };
    let kind = if !body.kind.trim().is_empty() {
        body.kind.trim()
    } else {
        match info["pipeline_tag"].as_str().unwrap_or("") {
            "text-to-image" | "image-to-image" | "unconditional-image-generation" => "image",
            "automatic-speech-recognition" | "audio-classification" => "audio",
            "text-to-speech" => "tts",
            "image-text-to-text" => "vlm",
            _ => "custom",
        }
    };
    let entry = state
        .model_manager
        .add(&name, kind, &url, &body.label)
        .map_err(ApiError::BadRequest)?;
    let id = entry["id"].as_str().unwrap_or("").to_string();
    let state_value = state
        .model_manager
        .start_download(&id, token)
        .map_err(ApiError::BadRequest)?;
    Ok(Json(json!({
        "id": id,
        "name": name,
        "repo_id": repo, // gitleaks:allow
        "file": file,
        "url": url,
        "state": state_value["state"],
    })))
}

async fn delete_custom_model(
    State(state): State<AppState>,
    Json(body): Json<IdBody>,
) -> Result<Json<Value>, ApiError> {
    let removed = state.model_manager.remove(&body.id);
    if !removed {
        return Err(ApiError::NotFound(format!("unknown model: {}", body.id)));
    }
    Ok(Json(json!({"id": body.id, "removed": removed})))
}

async fn install_custom_model(
    State(state): State<AppState>,
    Json(body): Json<IdBody>,
) -> Result<Json<Value>, ApiError> {
    state
        .model_manager
        .start_download(&body.id, state.secrets.hf_token())
        .map(Json)
        .map_err(ApiError::BadRequest)
}

async fn cancel_custom_model(
    State(state): State<AppState>,
    Json(body): Json<IdBody>,
) -> Json<Value> {
    Json(json!({"id": body.id, "cancelled": state.model_manager.cancel(&body.id)}))
}

async fn custom_model_status(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Json<Value> {
    Json(state.model_manager.status(&id))
}

async fn verify_custom_model(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Json<Value> {
    Json(state.model_manager.verify(&id))
}

async fn custom_model_progress(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Json<Value> {
    Json(
        state
            .model_manager
            .progress(&id)
            .map(|p| p.to_json())
            .unwrap_or_else(|| json!({"state": "idle", "percent": 0})),
    )
}

#[derive(Debug, Deserialize)]
struct MoePlanQuery {
    layers: Option<u16>,
    slots: Option<usize>,
    expert_mb: Option<usize>,
}

async fn moe_cache_plan(Query(q): Query<MoePlanQuery>) -> Json<Value> {
    let config = lw_moe::CacheConfig {
        layers: q.layers.unwrap_or(40),
        slots_per_layer: q.slots.unwrap_or(16),
        expert_bytes: q.expert_mb.unwrap_or(2) * 1024 * 1024,
    };
    let resident = config.resident_bytes();
    let valid = config.validate(8);
    let available = catalogue::CompatibilityProfile::local().free_ram_gb;
    Json(json!({
        "layers": config.layers,
        "slots_per_layer": config.slots_per_layer,
        "expert_mb": config.expert_bytes / (1024 * 1024),
        "resident_mb": resident / (1024 * 1024),
        "available_ram_gb": available,
        "fits_available_ram": available <= 0.0 || resident as f64 / (1024.0 * 1024.0 * 1024.0) <= available,
        "valid": valid.is_ok(),
        "error": valid.err(),
    }))
}

async fn runtimes(State(state): State<AppState>) -> Json<Value> {
    let dir = state.data_dir.join("runtime-manifests");
    let mut paths = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) == Some("json") {
                paths.push(entry.path());
            }
        }
    }
    paths.sort();
    Json(registry::inventory(&paths))
}

fn packages_dir(state: &AppState) -> PathBuf {
    state.data_dir.join("runtime-packages")
}

async fn runtime_catalog_list(State(state): State<AppState>) -> Json<Value> {
    Json(runtime_catalog::list(&state.runtime_packages_dir()))
}

#[derive(Debug, Deserialize)]
struct RuntimeCatalogInstallBody {
    #[serde(default)]
    variant_id: String,
    #[serde(default)]
    confirm: bool,
}

async fn runtime_catalog_install(
    State(state): State<AppState>,
    AxumPath(runtime_id): AxumPath<String>,
    Json(body): Json<RuntimeCatalogInstallBody>,
) -> Result<Json<Value>, ApiError> {
    let variant = if body.variant_id.trim().is_empty() {
        None
    } else {
        Some(body.variant_id.trim().to_string())
    };
    install_engine(&state, runtime_id, variant, body.confirm).await
}

/// The work goes on when the client hangs up: an engine is up to 800 MB, longer
/// than many clients wait for an answer.
async fn install_engine(
    state: &AppState,
    id: String,
    variant: Option<String>,
    confirm: bool,
) -> Result<Json<Value>, ApiError> {
    let folder = state.runtime_packages_dir();
    tokio::spawn(async move {
        runtime_catalog::install(&folder, &id, variant.as_deref(), confirm).await
    })
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?
    .map(Json)
    .map_err(ApiError::BadRequest)
}

async fn runtime_packages_list(State(state): State<AppState>) -> Json<Value> {
    let items = runtime_packages::installed(&packages_dir(&state));
    Json(json!({"packages": items, "count": items.len()}))
}

/// Install an engine from an explicit artifact. The file is later executed, so
/// only downloads of the pinned catalogue are accepted.
async fn runtime_package_install(
    State(state): State<AppState>,
    AxumPath(runtime_id): AxumPath<String>,
    Json(artifact): Json<runtime_packages::Artifact>,
) -> Result<Json<Value>, ApiError> {
    let variant = runtime_catalog::variant_with(&runtime_id, &artifact.url, &artifact.sha256)
        .ok_or_else(|| {
            ApiError::BadRequest(
                "Only engines from the built-in list can be installed (see /v1/runtime-catalog)."
                    .into(),
            )
        })?;
    install_engine(&state, runtime_id, Some(variant), true).await
}

async fn runtime_package_delete(
    State(state): State<AppState>,
    AxumPath(runtime_id): AxumPath<String>,
) -> Json<Value> {
    Json(json!({
        "runtime_id": runtime_id,
        "removed": runtime_packages::delete(&packages_dir(&state), &runtime_id),
    }))
}

async fn runtime_catalog() -> Json<Value> {
    Json(registry::manifest_catalog())
}

#[derive(Debug, Deserialize)]
struct BenchmarkQuery {
    kind: Option<String>,
    limit: Option<usize>,
}

async fn list_benchmarks_route(
    State(state): State<AppState>,
    Query(q): Query<BenchmarkQuery>,
) -> Json<Value> {
    let records = registry::list_benchmarks(
        &state.data_dir.join("benchmarks.jsonl"),
        q.kind.as_deref(),
        q.limit.unwrap_or(100).clamp(1, 1000),
    );
    Json(json!({"benchmarks": records, "count": records.len()}))
}

async fn create_benchmark(
    State(state): State<AppState>,
    Json(record): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    registry::record_benchmark(&record, &state.data_dir.join("benchmarks.jsonl"))
        .map(Json)
        .map_err(ApiError::BadRequest)
}

async fn get_catalogue(State(state): State<AppState>) -> Json<Value> {
    let profile = catalogue::CompatibilityProfile::for_state(&state);
    Json(catalogue::catalogue_json(&state, &profile))
}

async fn get_categories() -> Json<Value> {
    // Categories come from the unified catalogue so the PC and the Android
    // app always list the same set.
    let mut categories: Vec<String> = catalogue::builtin(&[])
        .iter()
        .map(|e| e.category.clone())
        .collect();
    categories.sort();
    categories.dedup();
    Json(json!({"categories": categories}))
}

async fn resolve_catalogue(AxumPath(local_id): AxumPath<String>) -> Result<Json<Value>, ApiError> {
    let profile = catalogue::CompatibilityProfile::local();
    let entry = catalogue::builtin(&[])
        .into_iter()
        .find(|e| e.local_id.as_deref() == Some(local_id.as_str()))
        .ok_or_else(|| ApiError::BadRequest(format!("no catalogue entry for {local_id}")))?;
    Ok(Json(entry.to_json(&profile)))
}

#[derive(Debug, Deserialize)]
struct DeviceProfileBody {
    #[serde(default)]
    total_ram_gb: Option<f64>,
    #[serde(default)]
    available_ram_gb: Option<f64>,
    #[serde(default)]
    free_disk_gb: Option<f64>,
    #[serde(default)]
    thermal: Option<i32>,
    #[serde(default)]
    runtimes: Vec<String>,
}

fn profile_from_body(body: &DeviceProfileBody) -> catalogue::CompatibilityProfile {
    let mut p = catalogue::CompatibilityProfile::local();
    if let Some(v) = body.total_ram_gb {
        p.total_ram_gb = v;
    }
    if let Some(v) = body.available_ram_gb {
        p.free_ram_gb = v;
    }
    if let Some(v) = body.free_disk_gb {
        p.free_disk_gb = v;
    }
    if let Some(v) = body.thermal {
        p.thermal = v;
    }
    p.runtimes = body.runtimes.iter().cloned().collect();
    p
}

async fn compatibility(
    AxumPath(model_id): AxumPath<String>,
    Json(body): Json<DeviceProfileBody>,
) -> Result<Json<Value>, ApiError> {
    let profile = profile_from_body(&body);
    let entries = catalogue::builtin(&[]);
    let entry = entries
        .iter()
        .find(|e| e.id == model_id)
        .ok_or_else(|| ApiError::BadRequest(format!("unknown catalogue model: {model_id}")))?;
    Ok(Json(entry.to_json(&profile)))
}

async fn device_profile_route(State(state): State<AppState>) -> Json<Value> {
    Json(catalogue::device_profile(
        &catalogue::CompatibilityProfile::for_state(&state),
    ))
}

async fn list_models(State(state): State<AppState>) -> Json<Value> {
    let catalogue =
        model_catalog::catalog_json(&state, &catalogue::CompatibilityProfile::for_state(&state));
    let data = catalogue["models"].clone();
    let first = |kind: &str| {
        data.as_array()
            .and_then(|items| {
                items
                    .iter()
                    .find(|m| m["kind"] == kind && m["installed"] == true)
                    .and_then(|m| m["id"].as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_default()
    };
    Json(json!({
        "object": "list",
        "data": data,
        "default_image_model": first("image"),
        "default_audio_model": first("audio"),
    }))
}

#[derive(Debug, Deserialize)]
pub(crate) struct ImageRequest {
    pub(crate) prompt: String,
    #[serde(default)]
    pub(crate) negative_prompt: String,
    #[serde(default = "default_size")]
    pub(crate) size: String,
    #[serde(default)]
    pub(crate) steps: Option<u32>,
    #[serde(default, alias = "guidance")]
    pub(crate) cfg_scale: Option<f32>,
    #[serde(default)]
    pub(crate) seed: Option<i64>,
    /// Optional client request id; stored with the output.
    #[serde(default)]
    pub(crate) request_id: String,
    /// How many pictures, 1 to 4, each with the next seed.
    #[serde(default = "one")]
    pub(crate) n: u32,
    /// Model id (relative path) or a directory under the models root.
    #[serde(default)]
    model: String,
}

fn default_size() -> String {
    "512x512".into()
}

fn one() -> u32 {
    1
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: String,
    detail: String,
}

#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    NotFound(String),
    Conflict(String),
    Unavailable(String),
    Internal(String),
    /// Something the user can download in the app. `kind` is "engine" or
    /// "model" and `id` says which one, so the window can offer it.
    Missing {
        kind: &'static str,
        id: &'static str,
        detail: String,
    },
}

/// A program that does the work is not installed yet.
pub(crate) fn engine_missing(id: &'static str) -> ApiError {
    let (name, purpose) = match id {
        "sd-cpp" => ("stable-diffusion.cpp", "Working with pictures"),
        "llama-cpp" => ("llama.cpp", "Describing pictures and reading their text"),
        "whisper-cpp" => ("whisper.cpp", "Transcription"),
        "sand3d" => ("Sand3D", "Making 3D models"),
        "sculta" => ("Sculta", "Making 3D models"),
        _ => ("FFmpeg", "Working with audio and video"),
    };
    ApiError::Missing {
        kind: "engine",
        id,
        detail: format!("{purpose} needs the engine {name}. Download it in Models > Engines."),
    }
}

/// The engine is there but has no model to work with.
pub(crate) fn model_missing(id: &'static str) -> ApiError {
    let what = match id {
        "image" => "There is no image model yet.",
        "audio" => "There is no Whisper model yet.",
        "tts" => "This voice is not downloaded yet.",
        _ => "There is no model that sees pictures yet.",
    };
    ApiError::Missing {
        kind: "model",
        id,
        detail: format!("{what} Download one in Models > Catalogue."),
    }
}

impl ApiError {
    /// The text for the user.
    pub fn message(&self) -> String {
        match self {
            ApiError::BadRequest(d)
            | ApiError::NotFound(d)
            | ApiError::Conflict(d)
            | ApiError::Unavailable(d)
            | ApiError::Internal(d)
            | ApiError::Missing { detail: d, .. } => d.clone(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if let ApiError::Missing { kind, id, detail } = self {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "error": detail,
                    "detail": detail,
                    "missing": {"kind": kind, "id": id},
                })),
            )
                .into_response();
        }
        let (status, error) = match self {
            ApiError::BadRequest(d) => (StatusCode::BAD_REQUEST, d),
            ApiError::NotFound(d) => (StatusCode::NOT_FOUND, d),
            ApiError::Conflict(d) => (StatusCode::CONFLICT, d),
            ApiError::Unavailable(d) => (StatusCode::SERVICE_UNAVAILABLE, d),
            ApiError::Internal(d) => (StatusCode::INTERNAL_SERVER_ERROR, d),
            ApiError::Missing { detail, .. } => (StatusCode::SERVICE_UNAVAILABLE, detail),
        };
        (
            status,
            Json(ErrorBody {
                error: error.clone(),
                detail: error,
            }),
        )
            .into_response()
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
        match catalogue::find_inside(&state.models_dir, requested) {
            Some(path) if path.is_file() => return Some(path),
            Some(dir) => return find_sd_weights(&dir).into_iter().next(),
            None => {}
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
    generate_image_value(&state, req).await.map(Json)
}

pub(crate) async fn generate_image_value(
    state: &AppState,
    req: ImageRequest,
) -> Result<Value, ApiError> {
    let job = state.jobs.start_as("image", &req.request_id);
    let result = job_work(state, &job, paint(state, req, &job)).await;
    finish_job(state, &job, &result);
    result
}

async fn paint(state: &AppState, req: ImageRequest, job: &str) -> Result<Value, ApiError> {
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("engine gate closed".into()))?;
    if req.prompt.trim().is_empty() {
        return Err(ApiError::BadRequest("prompt is required".into()));
    }
    if !(1..=4).contains(&req.n) {
        return Err(ApiError::BadRequest("n must be 1 to 4".into()));
    }
    let cli = state
        .sd_cli_path()
        .ok_or_else(|| engine_missing("sd-cpp"))?;
    let model = resolve_sd_model(state, &req.model).ok_or_else(|| model_missing("image"))?;
    let _running = state.active.start("stable-diffusion.cpp", &model);
    let (width, height) = parse_size(&req.size)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out = std::env::temp_dir().join(format!("lenswright-sd-{stamp}.png"));
    let first = seed_or_new(req.seed);
    let mut sd = SdRequest {
        model: model.clone(),
        prompt: req.prompt.clone(),
        negative: req.negative_prompt.clone(),
        out: out.clone(),
        width,
        height,
        steps: req.steps.unwrap_or(20).clamp(1, 50),
        cfg: req.cfg_scale.unwrap_or(7.0).clamp(1.0, 20.0),
        seed: first,
        init_image: None,
        mask: None,
        strength: 0.75,
    };
    let model_name = model
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let rid = req.request_id.trim().to_string();
    let started = Instant::now();
    let (mut data, mut outputs, mut seeds) = (Vec::new(), Vec::new(), Vec::new());
    for index in 0..req.n {
        sd.seed = first.saturating_add(i64::from(index));
        let begun = Instant::now();
        let result = lw_engine::run_watched(&cli, &sd.args(), &[], state.timeout, |printed| {
            painting_progress(state, job, printed, sd.steps, index, req.n);
        })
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
        let extra = json!({
            "elapsed": begun.elapsed().as_secs_f64(),
            "prompt": sd.prompt,
            "model": model_name,
            "seed": sd.seed,
            "steps": sd.steps,
            "engine": "sd.cpp",
            "dims": format!("{width}x{height}"),
        });
        outputs.push(
            state
                .outputs
                .store_with_meta("image", ".png", &bytes, &rid, &extra)
                .map_err(|e| ApiError::Internal(e.to_string()))?,
        );
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        data.push(json!({"b64_json": b64}));
        seeds.push(sd.seed);
    }
    Ok(json!({
        "created": now_secs(),
        "data": data,
        "request_id": rid,
        "outputs": outputs,
        "engine": "sd.cpp",
        "model": model_name,
        "size": format!("{width}x{height}"),
        "steps": sd.steps,
        "seed": first,
        "seeds": seeds,
        "elapsed": started.elapsed().as_secs_f64(),
    }))
}

fn resolve_les_pair(state: &AppState, requested: &str) -> Option<(PathBuf, PathBuf)> {
    if let Some(dir) = catalogue::find_inside(&state.models_dir, requested) {
        if dir.is_dir() {
            if let Some(pair) = find_les_pair(&dir).filter(|(model, _)| answers_pictures(model)) {
                return Some(pair);
            }
        }
    }
    // A folder at a time first: a model must not get the projector of another.
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&state.models_dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        // A speech model answers only to sound.
        .filter(|path| answers_pictures(path))
        .collect();
    folders.sort();
    let pairs: Vec<_> = folders
        .iter()
        .filter_map(|folder| find_les_pair(folder))
        .collect();
    // A model that only reads pages is the last choice.
    pairs
        .iter()
        .find(|(model, _)| !doctags::is_docling(model))
        .or(pairs.first())
        .cloned()
        .or_else(|| find_les_pair(&state.models_dir))
        .filter(|(model, _)| answers_pictures(model))
}

/// Models that hear or speak come in the same two files as those that see.
fn answers_pictures(path: &Path) -> bool {
    !path.to_string_lossy().to_lowercase().contains("qwen3-asr") && !lw_engine::is_voice_model(path)
}

struct LesOutcome {
    text: String,
    elapsed: f64,
    model_name: String,
}

/// Ask a model that sees pictures about one picture.
async fn run_les(
    state: &AppState,
    model_id: &str,
    prompt: &str,
    system: Option<String>,
    max_tokens: u32,
    context: u32,
    image: PathBuf,
) -> Result<LesOutcome, ApiError> {
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("engine gate closed".into()))?;
    let cli = state
        .les_cli_path()
        .ok_or_else(|| engine_missing("llama-cpp"))?;
    let (model, mmproj) = resolve_les_pair(state, model_id).ok_or_else(|| model_missing("text"))?;
    let _running = state.active.start("llama.cpp", &model);
    let log = std::env::temp_dir().join(format!(
        "lenswright-les-{}.log",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let les_req = LesRequest {
        model: model.clone(),
        mmproj,
        image: Some(image),
        system,
        prompt: prompt.to_string(),
        max_tokens,
        context,
        threads: les::DEFAULT_THREADS,
        temperature: 0.2,
        slots: None,
        log_file: Some(log.clone()),
    };
    let started = Instant::now();
    let result = run(&cli, &les_req.args(), &LesRequest::env(1), state.timeout)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let _ = tokio::fs::remove_file(&log).await;
    if !result.success() {
        return Err(ApiError::Unavailable(result.error_detail()));
    }
    let text = les::clean_output(&result.stdout, prompt);
    if text.is_empty() {
        return Err(ApiError::Unavailable("engine returned no text".into()));
    }
    Ok(LesOutcome {
        text,
        elapsed: started.elapsed().as_secs_f64(),
        model_name: model
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("model")
            .to_string(),
    })
}

#[derive(Debug, Deserialize)]
struct VisionRequest {
    image: String,
    #[serde(default)]
    prompt: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    model: String,
    /// "ocr" or "describe", for the address that can do both.
    #[serde(default)]
    task: String,
}

fn decode_image_to_temp(image: &str) -> Result<PathBuf, ApiError> {
    if image.trim().is_empty() {
        return Err(ApiError::BadRequest("image is required (base64)".into()));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(image.trim())
        .map_err(|e| ApiError::BadRequest(format!("bad image base64: {e}")))?;
    if bytes.is_empty() {
        return Err(ApiError::BadRequest("image is empty".into()));
    }
    let path = std::env::temp_dir().join(format!(
        "lenswright-vision-{}.png",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&path, bytes)
        .map_err(|e| ApiError::Internal(format!("cannot stage image: {e}")))?;
    Ok(path)
}

async fn vision_generate(
    state: &AppState,
    req: VisionRequest,
    kind: &str,
    default_prompt: &str,
) -> Result<Json<Value>, ApiError> {
    let docling =
        resolve_les_pair(state, &req.model).is_some_and(|(model, _)| doctags::is_docling(&model));
    if docling && kind != "ocr" {
        return Err(ApiError::BadRequest(
            "This model only reads text. Choose another model to describe pictures.".into(),
        ));
    }
    let image = decode_image_to_temp(&req.image)?;
    let mut prompt = if docling {
        doctags::READ_PAGE.to_string()
    } else if req.prompt.trim().is_empty() {
        default_prompt.to_string()
    } else {
        req.prompt
    };
    if !docling && !matches!(req.language.trim(), "" | "auto") {
        prompt.push_str(&format!(" Language hint: {}.", req.language.trim()));
    }
    // A full page of text is longer than a description.
    let (tokens, context) = if kind == "ocr" {
        (4096, 8192)
    } else {
        (512, 4096)
    };
    let job = state.jobs.start(kind);
    let result = crate::job_work(
        state,
        &job,
        run_les(
            state,
            &req.model,
            &prompt,
            (!docling)
                .then(|| "Answer from the image. Return only the requested text.".to_string()),
            tokens,
            context,
            image.clone(),
        ),
    )
    .await;
    let _ = tokio::fs::remove_file(&image).await;
    finish_job(state, &job, &result);
    let mut outcome = result?;
    if docling {
        outcome.text = doctags::plain_text(&outcome.text);
    }
    let extra = json!({
        "elapsed": outcome.elapsed,
        "engine": "llama.cpp-omni-les",
        "kind": kind,
        "model": outcome.model_name,
    });
    let stored = state
        .outputs
        .store_with_meta("text", ".txt", outcome.text.as_bytes(), "", &extra)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let mut answer = json!({
        "text": outcome.text,
        "engine": "llama.cpp-omni-les",
        "model": outcome.model_name,
        "kind": kind,
        "elapsed": outcome.elapsed,
        "outputs": [stored],
    });
    if kind == "caption" {
        answer["caption"] = json!(outcome.text);
    }
    Ok(Json(answer))
}

/// A picture as JSON or as a file in a form, and whether to describe it.
async fn vision_request(
    request: axum::extract::Request,
    state: &AppState,
) -> Result<VisionRequest, ApiError> {
    use axum::extract::FromRequest as _;
    if !is_form(&request) {
        return Json::<VisionRequest>::from_request(request, state)
            .await
            .map(|Json(request)| request)
            .map_err(|e| ApiError::BadRequest(e.body_text()));
    }
    let form = axum::extract::Multipart::from_request(request, state)
        .await
        .map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let up = media::read_upload(form).await?;
    let bytes = tokio::fs::read(&up.file_path)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot read upload: {e}")))?;
    Ok(VisionRequest {
        image: base64::engine::general_purpose::STANDARD.encode(bytes),
        prompt: up.field("prompt", ""),
        language: up.field("language", ""),
        model: up.field("model", ""),
        task: up.field("task", ""),
    })
}

async fn vision_caption(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Json<Value>, ApiError> {
    let req = vision_request(request, &state).await?;
    vision_generate(&state, req, "caption", "Describe the image in detail.").await
}

async fn vision_ocr(
    State(state): State<AppState>,
    request: axum::extract::Request,
) -> Result<Json<Value>, ApiError> {
    let req = vision_request(request, &state).await?;
    if req.task == "describe" {
        return vision_generate(&state, req, "caption", "Describe the image in detail.").await;
    }
    vision_generate(
        &state,
        req,
        "ocr",
        "Extract all text from the image exactly.",
    )
    .await
}

/// Do the work of a job; cancelling the job ends its engine at once.
pub(crate) async fn job_work<T>(
    state: &AppState,
    job: &str,
    work: impl std::future::Future<Output = Result<T, ApiError>>,
) -> Result<T, ApiError> {
    state
        .jobs
        .work(job, work)
        .await
        .unwrap_or_else(|| Err(ApiError::Conflict(net::CANCELLED.into())))
}

pub(crate) fn finish_job<T>(state: &AppState, job: &str, result: &Result<T, ApiError>) {
    match result {
        Ok(_) => state.jobs.finish(job, "done", ""),
        Err(e) => state.jobs.finish(job, "error", &e.message()),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The OpenAI chat address, answered by the connected program. Everything the
/// caller sends goes on; only the model is filled in when it is missing.
async fn chat_completions(
    State(state): State<AppState>,
    Json(mut request): Json<Value>,
) -> Result<Response, ApiError> {
    if request["messages"].as_array().is_none_or(|m| m.is_empty()) {
        return Err(ApiError::BadRequest("messages is required".into()));
    }
    let provider = text_model(&state)?;
    let stream = request["stream"] == true;
    request["stream"] = json!(false);
    let job = state.jobs.start("chat");
    let result = crate::job_work(&state, &job, async {
        provider
            .complete(request)
            .await
            .map_err(ApiError::Unavailable)
    })
    .await;
    finish_job(&state, &job, &result);
    let answer = result?;
    if !stream {
        return Ok(Json(answer).into_response());
    }
    let chunk = json!({
        "id": answer["id"], "object": "chat.completion.chunk", "created": now_secs(),
        "model": answer["model"],
        "choices": [{
            "index": 0,
            "delta": answer["choices"][0]["message"],
            "finish_reason": answer["choices"][0]["finish_reason"],
        }],
    });
    let body = format!("data: {chunk}\n\ndata: [DONE]\n\n");
    Ok(([(header::CONTENT_TYPE, "text/event-stream")], body).into_response())
}

#[derive(Debug, Deserialize)]
struct JobsQuery {
    limit: Option<usize>,
}

async fn list_jobs(State(state): State<AppState>, Query(q): Query<JobsQuery>) -> Json<Value> {
    let jobs: Vec<Value> = state
        .jobs
        .list(q.limit.unwrap_or(50).clamp(1, 500))
        .iter()
        .map(|j| j.to_json())
        .collect();
    Json(json!({"jobs": jobs, "count": jobs.len()}))
}

async fn get_job(
    State(state): State<AppState>,
    AxumPath(rid): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    state
        .jobs
        .get(&rid)
        .map(|job| Json(job.detail()))
        .ok_or_else(|| ApiError::NotFound(format!("unknown job: {rid}")))
}

async fn cancel_job(
    State(state): State<AppState>,
    AxumPath(rid): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    if state.jobs.get(&rid).is_none() {
        return Err(ApiError::NotFound(format!("unknown job: {rid}")));
    }
    let cancelled = state.jobs.cancel(&rid);
    let now = state.jobs.get(&rid).map(|job| job.state);
    Ok(Json(
        json!({"id": rid, "state": now, "cancelled": cancelled}),
    ))
}

async fn get_settings(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Json<Value> {
    let path = |p: &Option<PathBuf>| {
        p.as_ref()
            .map(|p| Value::String(p.display().to_string()))
            .unwrap_or(Value::Null)
    };
    let port = headers
        .get("host")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.rsplit_once(':'))
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .unwrap_or(8101);
    let catalogue =
        model_catalog::catalog_json(&state, &catalogue::CompatibilityProfile::for_state(&state));
    let audio_models: Vec<String> = catalogue["models"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|m| m["kind"] == "audio" && m["installed"] == true)
                .filter_map(|m| m["id"].as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    Json(json!({
        "engine": "lw-server (Rust)",
        "version": env!("CARGO_PKG_VERSION"),
        "port": port,
        "whisper_url": "",
        "whisper_mode": if state.whisper_cli_path().is_some() { "local (whisper.cpp)" } else { "not configured" },
        "models_dir": state.models_dir.display().to_string(),
        "data_dir": state.data_dir.display().to_string(),
        "output_dir": state.outputs.root().display().to_string(),
        "outputs_dir": state.outputs.root().display().to_string(),
        "default_image_model": "",
        "audio_models": audio_models,
        "engines": {
            "torch": false,
            "cuda": false,
            "onnxruntime": false,
            "whisper_native": state.whisper_cli_path().is_some(),
            "ffmpeg": state.ffmpeg_path().display().to_string(),
            "ffprobe": state.ffprobe_path().display().to_string(),
            "ytdlp": "",
            "sd": {"available": state.sd_cli_path().is_some(), "cli": path(&state.sd_cli_path())},
            "sand3d": {"available": model3d::library(&state).is_some()},
            "sculta": {"available": state.sculta_path().is_some(), "cli": path(&state.sculta_path())},
            "les": {"available": state.les_cli_path().is_some(), "cli": path(&state.les_cli_path())},
            "whisper": {"available": state.whisper_cli_path().is_some(), "cli": path(&state.whisper_cli_path())},
        },
        "hardware": hardware::summary(),
    }))
}

async fn autostart_info(State(state): State<AppState>) -> Json<Value> {
    let args: Vec<&str> = state.autostart_args.iter().map(String::as_str).collect();
    Json(autostart::status(&args))
}

#[derive(Debug, Deserialize)]
struct AutostartBody {
    enabled: bool,
}

async fn set_autostart(
    State(state): State<AppState>,
    Json(body): Json<AutostartBody>,
) -> Result<Json<Value>, ApiError> {
    let args: Vec<&str> = state.autostart_args.iter().map(String::as_str).collect();
    autostart::set_enabled(body.enabled, &args)
        .map(Json)
        .map_err(ApiError::BadRequest)
}

async fn get_secrets(State(state): State<AppState>) -> Json<Value> {
    Json(state.secrets.public_view())
}

async fn put_secrets(
    State(state): State<AppState>,
    axum::Extension(auth): axum::Extension<AuthConfig>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    if auth.would_remove_required_token(&payload) {
        return Err(ApiError::BadRequest(
            "The API token protects this server on the local network. Switch off \
             \"Allow devices on my network\" and restart before you remove it."
                .to_string(),
        ));
    }
    state
        .secrets
        .save(&payload)
        .map(Json)
        .map_err(ApiError::BadRequest)
}

/// Ask the configured text model for one word.
async fn test_llm(State(state): State<AppState>) -> Json<Value> {
    let Some(provider) = llm::Provider::configured(&state.secrets, state.timeout) else {
        return Json(
            json!({"ok": false, "error": "No text model is set. Choose a provider and save first."}),
        );
    };
    let result = provider.ask("Answer with one word.", "Say OK.").await;
    Json(match result {
        Ok(text) => json!({"ok": true, "model": provider.model, "reply": text}),
        Err(error) => json!({"ok": false, "error": error}),
    })
}

/// Ask Hugging Face who the saved token belongs to.
async fn test_hf(State(state): State<AppState>) -> Json<Value> {
    let token = state.secrets.hf_token();
    if token.is_none() {
        return Json(json!({"ok": false, "error": "No Hugging Face token is saved."}));
    }
    let result = net::get_json("https://huggingface.co/api/whoami-v2", &hf_options(&token)).await;
    Json(match result {
        Ok(value) => json!({"ok": true, "user": value["name"]}),
        Err(_) => json!({"ok": false, "error": "Hugging Face did not accept the token."}),
    })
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
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        // Parallel tests can share one clock tick; the counter keeps the
        // directories distinct so state never leaks between tests.
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("lenswright-server-{stamp}-{seq}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sd15.gguf"), b"x").unwrap();
        dir
    }

    fn test_state(dir: &Path) -> AppState {
        let mut state = AppState::new(dir);
        state.jobs = JobRegistry::in_memory();
        state.outputs = OutputStore::new(dir.join("outputs"));
        state.secrets = SecretsStore::new(dir.join("secrets.json"));
        // AppState::new otherwise puts the model registry and task file in
        // the process working directory, which parallel tests would share.
        state.model_manager = std::sync::Arc::new(models::ModelManager::new(
            dir,
            dir.join("custom_models.json"),
        ));
        state.task_registry = tasks::TaskRegistry::new(dir.join("tasks.json"));
        state.data_dir = dir.to_path_buf();
        state
    }

    async fn body_json(response: Response) -> Value {
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn cross_origin_writes_are_rejected() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let request = |origin: &str| {
            Request::put("/v1/settings/secrets")
                .header("host", "127.0.0.1:8102")
                .header("origin", origin)
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap()
        };
        let blocked = app
            .clone()
            .oneshot(request("https://evil.example"))
            .await
            .unwrap();
        assert_eq!(blocked.status(), StatusCode::FORBIDDEN);
        let allowed = app.oneshot(request("http://127.0.0.1:8102")).await.unwrap();
        assert_ne!(allowed.status(), StatusCode::FORBIDDEN);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn svg_route_sanitizes_and_stores() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let payload = json!({
            "svg": "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script><path d=\"M0 0 L5 5\" onclick=\"x()\"/></svg>",
            "request_id": "svg-test"
        })
        .to_string();
        let res = app
            .clone()
            .oneshot(
                Request::post("/v1/documents/svg")
                    .header("content-type", "application/json")
                    .body(Body::from(payload))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        let clean = body["sanitized"].as_str().unwrap();
        assert!(clean.contains("<path"));
        assert!(!clean.contains("script"));
        assert!(!clean.contains("onclick"));
        assert!(body["output"]["name"].as_str().unwrap().ends_with(".svg"));

        let bad = json!({"svg": "not xml"}).to_string();
        let res = app
            .oneshot(
                Request::post("/v1/documents/svg")
                    .header("content-type", "application/json")
                    .body(Body::from(bad))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn large_multipart_upload_is_accepted_and_spooled() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let big = vec![7u8; 3 * 1024 * 1024];
        let (boundary, body) = multipart_body(
            &[("name", "big"), ("kind", "custom"), ("engine", "custom")],
            "big.gguf",
            &big,
        );
        let res = app
            .oneshot(
                Request::post("/v1/models/import")
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let body = body_json(res).await;
        assert_eq!(status, StatusCode::OK, "unexpected body: {body}");
        assert_eq!(body["id"], "big");
        let target = dir.join("big").join("big.gguf");
        assert_eq!(
            std::fs::metadata(target).unwrap().len(),
            big.len() as u64,
            "the whole upload must reach the model folder"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn healthz_and_models() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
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
        let app = router(test_state(&dir), false);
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
        let mut state = test_state(&dir);
        state.sd_cli = Some(dir.join("sd-cli"));
        let app = router(state, false);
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
    async fn text_needs_a_connected_program() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        for (path, body) in [
            (
                "/v1/chat/completions",
                json!({"messages": [{"role": "user", "content": "Hi"}]}),
            ),
            ("/v1/text/process", json!({"text": "Hi"})),
            ("/v1/3d/generate", json!({"prompt": "a stool"})),
        ] {
            let res = app
                .clone()
                .oneshot(
                    Request::post(path)
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
            let error = body_json(res).await["error"].as_str().unwrap().to_string();
            assert!(
                error.starts_with("No text model is connected"),
                "{path}: {error}"
            );
        }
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

    fn multipart_body(fields: &[(&str, &str)], file_name: &str, file: &[u8]) -> (String, Vec<u8>) {
        let boundary = "----lwtest";
        let mut body = Vec::new();
        for (key, value) in fields {
            body.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{key}\"\r\n\r\n{value}\r\n"
                )
                .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(file);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        (boundary.to_string(), body)
    }

    #[test]
    fn token_estimate_is_bounded_and_monotonic() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("   "), 0);
        assert!(estimate_tokens("hello world") >= 2);
        let long = "word ".repeat(1000);
        assert!(estimate_tokens(&long) > estimate_tokens("word"));
        // Never claims 0 tokens for non-empty text.
        assert_eq!(estimate_tokens("a"), 1);
    }

    #[tokio::test]
    async fn preflight_accepts_an_installed_model_folder() {
        let dir = temp_models();
        std::fs::create_dir_all(dir.join("DreamShaper_8")).unwrap();
        std::fs::write(
            dir.join("DreamShaper_8").join("model.safetensors"),
            b"weights",
        )
        .unwrap();
        let app = router(test_state(&dir), false);
        let res = app
            .clone()
            .oneshot(
                Request::post("/v1/models/preflight")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"model": "DreamShaper_8"}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = body_json(res).await;
        // `ok` depends on the machine's live free RAM/disk (READY only), so it
        // is not asserted: under parallel test load it legitimately flips.
        // The stable contract is the discovered model and its evidence.
        assert!(body["ok"].is_boolean());
        assert_eq!(body["kind"], "image");
        assert!(body["compatibility"]["status"].as_str().is_some());
        assert!(body["compatibility"]["evidence"]["free_ram_gb"].is_number());
        assert!(body["compatibility"]["evidence"]["free_disk_gb"].is_number());
        let res = app
            .oneshot(Request::get("/v1/models").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = body_json(res).await;
        assert_eq!(body["default_image_model"], "DreamShaper_8");
        assert_eq!(body["data"][0]["installed"], true);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn batch_routes_validate_and_report_unknown() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let res = app
            .clone()
            .oneshot(
                Request::post("/v1/batch")
                    .header("content-type", "application/json")
                    .body(Body::from(json!({"jobs": []}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let res = app
            .clone()
            .oneshot(Request::get("/v1/batch/nope").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let res = app
            .oneshot(
                Request::post("/v1/batch/nope/cancel")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn ffmpeg_presets_route_lists_every_group() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let res = app
            .oneshot(
                Request::get("/v1/ffmpeg/presets")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        assert!(body["audio"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["desc"].as_str().unwrap().contains("MP3 128")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn outputs_list_and_delete_round_trip() {
        let dir = temp_models();
        let store = OutputStore::new(dir.join("outputs"));
        let meta = store.store("text", ".txt", b"hello", "rid").unwrap();
        let rel = meta["path"].as_str().unwrap().to_string();
        let mut state = test_state(&dir);
        state.outputs = store;
        let app = router(state, false);
        let res = app
            .clone()
            .oneshot(Request::get("/v1/outputs").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = body_json(res).await;
        assert_eq!(body["count"], 1);
        assert!(body["dir"].as_str().is_some());
        assert!(body["outputs"][0]["mtime"].as_u64().is_some());
        let res = app
            .clone()
            .oneshot(
                Request::get(format!("/v1/outputs/{rel}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let res = app
            .oneshot(
                Request::delete(format!("/v1/outputs/{rel}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn ffmpeg_convert_audio_runs_and_stores_the_result() {
        let dir = temp_models();
        let fake_ffmpeg = dir.join("fake-ffmpeg.sh");
        write_script(
            &fake_ffmpeg,
            "#!/bin/sh\nfor last; do :; done\nprintf 'ID3fake-mp3' > \"$last\"\n",
        );
        let fake_ffprobe = dir.join("fake-ffprobe.sh");
        write_script(
            &fake_ffprobe,
            "#!/bin/sh\nprintf '{\"format\":{\"duration\":\"1.0\",\"size\":\"9\",\"format_name\":\"mp3\"}}'\n",
        );
        let mut state = test_state(&dir);
        state.ffmpeg = fake_ffmpeg;
        state.ffprobe = fake_ffprobe;
        state.outputs = OutputStore::new(dir.join("outputs"));
        let app = router(state, false);
        let (boundary, body) =
            multipart_body(&[("preset", "mp3-128")], "tone.wav", b"RIFFfake-wav");
        let res = app
            .oneshot(
                Request::post("/v1/ffmpeg/convert-audio")
                    .header(
                        "content-type",
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        assert!(!body["file"].as_str().unwrap().is_empty());
        assert_eq!(body["outputs"][0]["kind"], "audio");
        assert_eq!(body["info"]["format"], "mp3");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn settings_list_only_downloaded_speech_models() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let add = json!({"ready_id": "", "name": "Half", "kind": "audio", "url": "https://example.invalid/ggml-half.bin"});
        let res = app
            .clone()
            .oneshot(
                Request::post("/v1/models/add")
                    .header("content-type", "application/json")
                    .body(Body::from(add.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let res = app
            .oneshot(Request::get("/v1/settings").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let listed = body_json(res).await["audio_models"].to_string();
        assert!(!listed.contains("half"), "{listed}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn settings_and_secrets_routes() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let res = app
            .clone()
            .oneshot(Request::get("/v1/settings").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        assert!(body["engines"]["ffmpeg"].as_str().is_some());

        let payload = json!({"hf_token": "hf_secret1234"}).to_string(); // gitleaks:allow
        let res = app
            .clone()
            .oneshot(
                Request::put("/v1/settings/secrets")
                    .header("content-type", "application/json")
                    .body(Body::from(payload))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = body_json(res).await;
        assert_eq!(body["hf_token"], "****1234");
        assert_eq!(body["_configured"]["hf_token"], true);
        let res = app
            .oneshot(
                Request::get("/v1/settings/secrets")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let body = body_json(res).await;
        assert_eq!(body["hf_token"], "****1234");
        assert!(!body["hf_token"].as_str().unwrap().contains("hf_secret"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn jobs_routes_expose_and_cancel_a_job() {
        let dir = temp_models();
        let state = test_state(&dir);
        let id = state.jobs.start("test");
        let app = router(state, false);
        let res = app
            .clone()
            .oneshot(Request::get("/v1/jobs").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = body_json(res).await;
        assert_eq!(body["count"], 1);
        let res = app
            .clone()
            .oneshot(
                Request::get(format!("/v1/jobs/{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(res).await["state"], "running");
        let res = app
            .oneshot(
                Request::post(format!("/v1/jobs/{id}/cancel"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(body_json(res).await["cancelled"], true);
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
        let mut state = test_state(&dir);
        state.sd_cli = Some(fake);
        let app = router(state, false);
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

    async fn post_json(app: &Router, path: &str, body: Value) -> (StatusCode, Value) {
        let request = Request::post(path)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let res = app.clone().oneshot(request).await.unwrap();
        (res.status(), body_json(res).await)
    }

    fn encoded(picture: &image::RgbaImage) -> String {
        base64::engine::general_purpose::STANDARD.encode(canvas::png(picture).unwrap())
    }

    #[tokio::test]
    async fn a_colour_is_changed_without_any_model() {
        let dir = temp_models();
        let mut state = test_state(&dir);
        state.outputs = OutputStore::new(dir.join("outputs"));
        let app = router(state, false);
        let red = image::Rgba([200, 20, 20, 255]);
        // Larger than 2 MB as base64: a photo must fit into a request.
        let photo = image::RgbaImage::from_fn(1100, 1000, |x, y| {
            image::Rgba([
                (x * y % 251) as u8,
                (x * 7 % 253) as u8,
                (y * 13 % 255) as u8,
                255,
            ])
        });
        let mask = image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 0, 255]));
        let big = encoded(&photo);
        assert!(big.len() > 2 * 1024 * 1024, "{}", big.len());
        let body =
            json!({"image": big, "mask": encoded(&mask), "mode": "color", "color": "#0066FF"});
        let (status, answer) = post_json(&app, "/v1/images/inpaint", body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let done = base64::engine::general_purpose::STANDARD
            .decode(answer["image"].as_str().unwrap())
            .unwrap();
        assert_eq!(canvas::open(&done, "picture").unwrap(), photo);

        let small = image::RgbaImage::from_pixel(8, 8, red);
        let body = json!({"image": encoded(&small), "mask": encoded(&mask), "mode": "color", "color": "blue"});
        let (status, answer) = post_json(&app, "/v1/images/inpaint", body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(answer["error"].as_str().unwrap().contains("blue"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn every_refused_request_is_answered_in_json() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        let (status, answer) = post_json(&app, "/v1/images/generations", json!({"n": "x"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(!answer["error"].as_str().unwrap().is_empty());
        let (status, answer) = post_json(
            &app,
            "/v1/images/generations",
            json!({"prompt": "a", "n": 9}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(answer["error"], "n must be 1 to 4");
        let res = app
            .clone()
            .oneshot(
                Request::get("/v1/images/edits")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(body_json(res).await["error"].is_string());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn a_picture_may_come_as_a_file_in_a_form() {
        let dir = temp_models();
        let app = router(test_state(&dir), false);
        for path in ["/v1/images/edits", "/v1/images/ocr", "/v1/images/caption"] {
            let (boundary, body) = multipart_body(&[("prompt", "snow")], "a.png", b"picture");
            let res = app
                .clone()
                .oneshot(
                    Request::post(path)
                        .header(
                            "content-type",
                            format!("multipart/form-data; boundary={boundary}"),
                        )
                        .body(Body::from(body))
                        .unwrap(),
                )
                .await
                .unwrap();
            // Understood; only the engine is not there.
            assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
            assert_eq!(body_json(res).await["missing"]["kind"], "engine", "{path}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn steps_are_read_from_the_bar_of_the_engine() {
        assert_eq!(painted_steps("|==>   | 5/20 - 1.23s/it", 20), Some(5));
        assert_eq!(
            painted_steps("|==| 4/20 - 1s/it\r|===| 6/20 - 1s/it", 20),
            Some(6)
        );
        assert_eq!(painted_steps("|==| 900/1131 - 99it/s", 20), None);
        assert_eq!(painted_steps("nothing", 20), None);
        assert_eq!(seed_or_new(Some(7)), 7);
        assert!(seed_or_new(Some(-1)) >= 0);
    }
}
