use std::path::{Path, PathBuf};
use std::time::Instant;

use axum::extract::{FromRequest, Multipart, Request, State};
use axum::Json;
use base64::Engine as _;
use lw_engine::{run, run_watched, SdRequest};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{canvas, ApiError, AppState};

/// Body shared by edits/inpaint/outpaint/harmonize/restore. `image` and
/// `mask` are base64 PNG bytes, matching the Python server contract.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct ImageOpRequest {
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub mask: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub negative_prompt: String,
    #[serde(default = "default_size")]
    pub size: String,
    #[serde(default)]
    pub steps: Option<u32>,
    #[serde(default)]
    pub strength: Option<f64>,
    #[serde(default)]
    pub guidance: Option<f32>,
    #[serde(default)]
    pub seed: Option<i64>,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub request_id: String,
    /// Upscaling only: how many times larger, 2 to 4.
    #[serde(default)]
    pub scale: Option<u32>,
    /// Inpainting: "add" and "remove" paint, "color" only changes the colour.
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub color: String,
    /// The same as `size`.
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// Outpainting: a share of the shorter side, or pixels for each side.
    #[serde(default)]
    pub margin: f64,
    #[serde(default)]
    pub left: i64,
    #[serde(default)]
    pub right: i64,
    #[serde(default)]
    pub top: i64,
    #[serde(default)]
    pub bottom: i64,
}

impl ImageOpRequest {
    fn dimensions(&self) -> Result<(u32, u32), ApiError> {
        match (self.width, self.height) {
            (Some(w), Some(h)) => Ok((w.clamp(256, 1024), h.clamp(256, 1024))),
            _ if self.size.trim().is_empty() || self.size == "auto" => Ok((512, 512)),
            _ => parse_size(&self.size),
        }
    }

    fn edges(&self) -> Option<canvas::Edges> {
        let pixels = |size: i64| u32::try_from(size.max(0)).unwrap_or(u32::MAX);
        let edges = canvas::Edges {
            left: pixels(self.left),
            right: pixels(self.right),
            top: pixels(self.top),
            bottom: pixels(self.bottom),
        };
        (edges != canvas::Edges::default() || self.margin > 0.0).then_some(edges)
    }
}

fn default_size() -> String {
    "512x512".into()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Op {
    /// Text-guided image edit (`-i` only).
    Edits,
    /// Inpainting (`-i` + `--mask`).
    Inpaint,
    /// Outpainting: pad and mask the edges before calling sd-cli.
    Outpaint,
    /// Harmonize: prompt-guided restoration of a photo.
    Harmonize,
    /// Restore: fixed restoration prompt.
    Restore,
    /// Larger picture, see `upscale_image`.
    Upscale,
    /// Colorize: prompt-guided recoloring of a grayscale photo.
    Colorize,
}

impl Op {
    fn name(self) -> &'static str {
        match self {
            Op::Edits => "edits",
            Op::Inpaint => "inpaint",
            Op::Outpaint => "outpaint",
            Op::Harmonize => "harmonize",
            Op::Restore => "restore",
            Op::Upscale => "upscale",
            Op::Colorize => "colorize",
        }
    }

    fn default_prompt(self) -> &'static str {
        match self {
            Op::Harmonize => "place the subject naturally in the scene, consistent lighting, photorealistic",
            Op::Restore => "restore this old damaged photo, remove scratches, stains and fading, preserve identity",
            Op::Colorize => "realistic natural colors, detailed photo",
            _ => "",
        }
    }

    fn needs_mask(self) -> bool {
        matches!(self, Op::Inpaint | Op::Outpaint)
    }
}

fn parse_size(size: &str) -> Result<(u32, u32), ApiError> {
    let (w, h) = size_pair(size)?;
    Ok((w.clamp(256, 1024), h.clamp(256, 1024)))
}

fn size_pair(size: &str) -> Result<(u32, u32), ApiError> {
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
    Ok((w, h))
}

fn decode_b64(raw: &str, label: &str) -> Result<Vec<u8>, ApiError> {
    if raw.trim().is_empty() {
        return Err(ApiError::BadRequest(format!(
            "{label} is required (base64)"
        )));
    }
    base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|e| ApiError::BadRequest(format!("bad {label} base64: {e}")))
}

fn rid_of(req: &ImageOpRequest) -> String {
    if req.request_id.trim().is_empty() {
        format!("req-{:08x}", stamp() as u64 % 0xffff_ffff)
    } else {
        req.request_id.clone()
    }
}

/// Files of one operation, deleted when it ends, however it ends.
struct Temp(Vec<PathBuf>);

impl Temp {
    fn file(&mut self, name: String) -> PathBuf {
        let path = std::env::temp_dir().join(name);
        self.0.push(path.clone());
        path
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Run FFmpeg with one picture in and one picture out.
async fn picture_filter(
    state: &AppState,
    input: &Path,
    filter: &str,
    output: &Path,
) -> Result<(), ApiError> {
    let args: Vec<String> = [
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-i",
        &input.display().to_string(),
        "-vf",
        filter,
        "-frames:v",
        "1",
        &output.display().to_string(),
    ]
    .iter()
    .map(|a| a.to_string())
    .collect();
    let limit = std::time::Duration::from_secs(120);
    match run(&state.ffmpeg_path(), &args, &[], limit).await {
        Ok(out) if out.success() => Ok(()),
        Ok(out) => Err(ApiError::BadRequest(format!(
            "This picture cannot be read. {}",
            out.error_detail()
        ))),
        Err(_) => Err(crate::engine_missing("ffmpeg")),
    }
}

/// FFmpeg filters that put the picture in the middle of a larger canvas, and
/// the matching mask: white is painted new, black keeps the original.
fn outpaint_filters(width: u32, height: u32) -> (String, String) {
    let (w, h) = (width * 3 / 4, height * 3 / 4);
    let fit = format!("scale={w}:{h}:force_original_aspect_ratio=decrease");
    let pad = format!("pad={width}:{height}:(ow-iw)/2:(oh-ih)/2");
    (
        format!("{fit},{pad}:color=gray,format=rgb24"),
        format!("{fit},drawbox=color=black:t=fill,{pad}:color=white,format=rgb24"),
    )
}

/// A super-resolution model (ESRGAN family) under the models folder.
pub(crate) fn find_upscaler(root: &Path) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize) -> Option<PathBuf> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        entries
            .iter()
            .find(|p| is_upscaler(p))
            .cloned()
            .or_else(|| {
                entries
                    .iter()
                    .filter(|p| depth > 0 && p.is_dir())
                    .find_map(|p| walk(p, depth - 1))
            })
    }
    walk(root, 4)
}

fn is_upscaler(path: &Path) -> bool {
    let lower = |part: Option<&std::ffi::OsStr>| {
        part.map(|p| p.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    };
    path.is_file()
        && lower(path.file_name()).contains("esrgan")
        && ["pth", "gguf", "safetensors"].contains(&lower(path.extension()).as_str())
}

/// Make a picture larger: with an ESRGAN model when there is one, otherwise
/// with plain Lanczos scaling, and say which one it was.
async fn upscale_image(state: &AppState, req: &ImageOpRequest) -> Result<Value, ApiError> {
    const MAX_SIDE: u32 = 8192;
    let image = decode_b64(&req.image, "image")?;
    let mut temp = Temp(Vec::new());
    let stamp = stamp();
    let input = temp.file(format!("lenswright-img-{stamp}.png"));
    let output = temp.file(format!("lenswright-img-out-{stamp}.png"));
    tokio::fs::write(&input, &image)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot stage image: {e}")))?;
    let started = Instant::now();
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("engine gate closed".into()))?;

    // `times` is how much larger the engine already made it.
    let wanted = Some(req.model.trim())
        .filter(|id| !id.is_empty())
        .and_then(|id| crate::catalogue::find_inside(&state.models_dir, id))
        .and_then(|found| {
            if is_upscaler(&found) {
                Some(found)
            } else {
                find_upscaler(&found)
            }
        });
    let upscaler = wanted.or_else(|| find_upscaler(&state.models_dir));
    let (source, times, engine) = match (state.sd_cli_path(), upscaler) {
        (Some(cli), Some(model)) => {
            let large = temp.file(format!("lenswright-img-x4-{stamp}.png"));
            let args = lw_engine::sd::upscale_args(&model, &input, &large);
            let _running = state.active.start("stable-diffusion.cpp", &model);
            let result = run(&cli, &args, &[], state.timeout)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
            if !result.success() || !large.is_file() {
                return Err(ApiError::Unavailable(result.error_detail()));
            }
            let name = model.to_string_lossy().to_ascii_lowercase();
            (
                large,
                if name.contains("x2") { 2 } else { 4 },
                "real-esrgan",
            )
        }
        _ => (input.clone(), 1, "ffmpeg-lanczos"),
    };
    let side = |axis: &str, scale: u32| format!("min({MAX_SIDE}\\,i{axis}*{scale}/{times})");
    let target = match req.scale {
        Some(scale) => {
            let scale = scale.clamp(2, 4);
            format!("{}:{}", side("w", scale), side("h", scale))
        }
        None if req.size == default_size() => format!("{}:{}", side("w", 2), side("h", 2)),
        None => {
            let (w, h) = size_pair(&req.size)?;
            format!("{}:{}", w.clamp(16, MAX_SIDE), h.clamp(16, MAX_SIDE))
        }
    };
    let filter = format!("scale={target}:flags=lanczos");
    picture_filter(state, &source, &filter, &output).await?;
    let bytes = tokio::fs::read(&output)
        .await
        .map_err(|e| ApiError::Internal(format!("no picture was written: {e}")))?;
    let elapsed = started.elapsed().as_secs_f64();
    let rid = rid_of(req);
    let extra = json!({"elapsed": elapsed, "engine": engine, "operation": "upscale"});
    let meta = state
        .outputs
        .store_with_meta("image", ".png", &bytes, &rid, &extra)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(json!({
        "created": crate::now_secs(),
        "image": encoded,
        "data": [{"b64_json": encoded}],
        "outputs": [meta],
        "request_id": rid,
        "engine": engine,
        "ai": engine == "real-esrgan",
        "operation": "upscale",
        "elapsed": elapsed,
    }))
}

fn stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub(crate) async fn run_image_op(
    state: &AppState,
    op: Op,
    req: ImageOpRequest,
) -> Result<Value, ApiError> {
    let job = state.jobs.start_as(op.name(), &req.request_id);
    let result = crate::job_work(state, &job, async {
        if op == Op::Upscale {
            upscale_image(state, &req).await
        } else if op == Op::Inpaint && req.mode == "color" {
            change_colour(state, req).await
        } else {
            diffusion_op(state, op, req, &job).await
        }
    })
    .await;
    crate::finish_job(state, &job, &result);
    result
}

/// Another colour for the masked part; no model is needed.
async fn change_colour(state: &AppState, req: ImageOpRequest) -> Result<Value, ApiError> {
    let started = Instant::now();
    let colour = canvas::colour(if req.color.is_empty() {
        "#0066FF"
    } else {
        &req.color
    })?;
    let (image, mask) = (
        decode_b64(&req.image, "image")?,
        decode_b64(&req.mask, "mask")?,
    );
    let bytes = tokio::task::spawn_blocking(move || {
        let photo = canvas::open(&image, "picture")?;
        let mask = canvas::open(&mask, "mask")?;
        canvas::png(&canvas::recolour(&photo, &mask, colour))
    })
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))??;
    let elapsed = started.elapsed().as_secs_f64();
    let rid = rid_of(&req);
    let extra = json!({"elapsed": elapsed, "engine": "recolor", "operation": "inpaint"});
    let meta = state
        .outputs
        .store_with_meta("image", ".png", &bytes, &rid, &extra)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(json!({
        "created": crate::now_secs(),
        "image": encoded,
        "data": [{"b64_json": encoded}],
        "outputs": [meta],
        "request_id": rid,
        "engine": "recolor",
        "operation": "inpaint",
        "elapsed": elapsed,
    }))
}

async fn diffusion_op(
    state: &AppState,
    op: Op,
    mut req: ImageOpRequest,
    job: &str,
) -> Result<Value, ApiError> {
    if op == Op::Inpaint && req.mode == "remove" && req.prompt.trim().is_empty() {
        req.prompt = "clean natural background that continues the surroundings".into();
    }
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("engine gate closed".into()))?;
    let image = decode_b64(&req.image, "image")?;
    if op.needs_mask() && req.mask.trim().is_empty() && op != Op::Outpaint {
        return Err(ApiError::BadRequest("mask is required (base64)".into()));
    }
    let prompt_missing = req.prompt.trim().is_empty() && op.default_prompt().is_empty();
    if prompt_missing {
        return Err(ApiError::BadRequest("Describe what should change.".into()));
    }
    let cli = state
        .sd_cli_path()
        .ok_or_else(|| crate::engine_missing("sd-cpp"))?;
    let model =
        crate::resolve_sd_model(state, &req.model).ok_or_else(|| crate::model_missing("image"))?;
    let (mut width, mut height) = req.dimensions()?;
    let stamp = stamp();
    let mut temp = Temp(Vec::new());
    let mut input = temp.file(format!("lenswright-img-{stamp}.png"));
    let output = temp.file(format!("lenswright-img-out-{stamp}.png"));
    tokio::fs::write(&input, &image)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot stage image: {e}")))?;
    let mut mask = None;
    // The original and its mask, to put the painted part back into.
    let mut original = None;
    let edges = req.edges().filter(|_| op == Op::Outpaint);
    if edges.is_some() || op == Op::Inpaint {
        let drawn = if op == Op::Inpaint {
            decode_b64(&req.mask, "mask")?
        } else {
            Vec::new()
        };
        let (margin, most) = (req.margin, (width, height));
        let (photo, area, small, small_area, size) = tokio::task::spawn_blocking(move || {
            let photo = canvas::open(&image, "picture")?;
            let (photo, area) = match edges {
                Some(edges) => {
                    let edges = edges_with(edges, margin, photo.dimensions());
                    canvas::extended(&photo, edges)?
                }
                None => {
                    let area = canvas::open(&drawn, "mask")?;
                    let area = canvas::scaled(&area, photo.dimensions());
                    (photo, area)
                }
            };
            let size = canvas::work_size(photo.dimensions(), most);
            let small = canvas::png(&canvas::scaled(&photo, size))?;
            let small_area = canvas::png(&canvas::scaled(&area, size))?;
            Ok::<_, ApiError>((photo, area, small, small_area, size))
        })
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))??;
        (width, height) = size;
        let mask_file = temp.file(format!("lenswright-mask-{stamp}.png"));
        for (file, bytes) in [(&input, small), (&mask_file, small_area)] {
            tokio::fs::write(file, bytes)
                .await
                .map_err(|e| ApiError::Internal(format!("cannot stage image: {e}")))?;
        }
        mask = Some(mask_file);
        original = Some((photo, area));
    } else if op == Op::Outpaint {
        let padded = temp.file(format!("lenswright-img-pad-{stamp}.png"));
        let mask_file = temp.file(format!("lenswright-mask-{stamp}.png"));
        let (picture, white) = outpaint_filters(width, height);
        picture_filter(state, &input, &picture, &padded).await?;
        picture_filter(state, &input, &white, &mask_file).await?;
        input = padded;
        mask = Some(mask_file);
    } else if !req.mask.trim().is_empty() {
        let mask_file = temp.file(format!("lenswright-mask-{stamp}.png"));
        tokio::fs::write(&mask_file, decode_b64(&req.mask, "mask")?)
            .await
            .map_err(|e| ApiError::Internal(format!("cannot stage mask: {e}")))?;
        mask = Some(mask_file);
    }
    let prompt = if req.prompt.trim().is_empty() {
        op.default_prompt().to_string()
    } else {
        req.prompt.clone()
    };
    let sd = SdRequest {
        model,
        prompt,
        negative: req.negative_prompt.clone(),
        out: output.clone(),
        width,
        height,
        steps: req.steps.unwrap_or(20).clamp(1, 50),
        cfg: req.guidance.unwrap_or(7.0).clamp(1.0, 20.0),
        seed: crate::seed_or_new(req.seed),
        init_image: Some(input.clone()),
        mask,
        // New edges have nothing worth keeping.
        strength: req
            .strength
            .unwrap_or(if edges.is_some() { 0.99 } else { 0.75 })
            .clamp(0.05, 1.0) as f32,
    };
    let started = Instant::now();
    let running = state.active.start("stable-diffusion.cpp", &sd.model);
    let result = run_watched(&cli, &sd.args(), &[], state.timeout, |printed| {
        crate::painting_progress(state, job, printed, sd.steps, 0, 1);
    })
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;
    drop(running);
    if !result.success() {
        return Err(ApiError::Unavailable(result.error_detail()));
    }
    let bytes = tokio::fs::read(&output)
        .await
        .map_err(|e| ApiError::Internal(format!("the engine wrote no picture: {e}")))?;
    let bytes = match original {
        Some((photo, area)) => {
            (width, height) = photo.dimensions();
            tokio::task::spawn_blocking(move || {
                let painted = canvas::open(&bytes, "painted picture")?;
                canvas::png(&canvas::paste(&photo, &painted, &area))
            })
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))??
        }
        None => bytes,
    };
    let elapsed = started.elapsed().as_secs_f64();
    let model_name = sd
        .model
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let rid = rid_of(&req);
    let extra = json!({
        "elapsed": elapsed,
        "prompt": sd.prompt,
        "model": model_name,
        "seed": sd.seed,
        "steps": sd.steps,
        "engine": "sd.cpp",
        "operation": op.name(),
        "dims": format!("{width}x{height}"),
    });
    let meta = state
        .outputs
        .store_with_meta("image", ".png", &bytes, &rid, &extra)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(json!({
        "created": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "image": base64::engine::general_purpose::STANDARD.encode(&bytes),
        "data": [{"b64_json": base64::engine::general_purpose::STANDARD.encode(&bytes)}],
        "outputs": [meta],
        "request_id": rid,
        "engine": "sd.cpp",
        "model": model_name,
        "seed": sd.seed,
        "steps": sd.steps,
        "size": format!("{width}x{height}"),
        "operation": op.name(),
        "elapsed": elapsed,
    }))
}

fn edges_with(edges: canvas::Edges, margin: f64, size: (u32, u32)) -> canvas::Edges {
    if margin > 0.0 {
        edges.with_margin(margin, size)
    } else {
        edges
    }
}

/// JSON, or a form with the picture as a file as OpenAI clients send it.
async fn op_request(request: Request, state: &AppState) -> Result<ImageOpRequest, ApiError> {
    if !crate::is_form(&request) {
        let Json(request) = Json::<ImageOpRequest>::from_request(request, state)
            .await
            .map_err(|e| ApiError::BadRequest(e.body_text()))?;
        return Ok(request);
    }
    let form = Multipart::from_request(request, state)
        .await
        .map_err(|e| ApiError::BadRequest(e.body_text()))?;
    let up = crate::media::read_upload(form).await?;
    if up.field("n", "1") != "1" {
        return Err(ApiError::BadRequest(
            "edits supports n=1; use /v1/images/generations for variations".into(),
        ));
    }
    let bytes = tokio::fs::read(&up.file_path)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot read upload: {e}")))?;
    let whole = |key: &str| up.opt_f64(key).map(|v| v.map(|v| v as i64));
    Ok(ImageOpRequest {
        image: base64::engine::general_purpose::STANDARD.encode(bytes),
        mask: up.field("mask", ""),
        prompt: up.field("prompt", ""),
        negative_prompt: up.field("negative_prompt", ""),
        size: up.field("size", ""),
        steps: whole("steps")?.map(|v| v.clamp(1, 50) as u32),
        strength: up.opt_f64("strength")?,
        guidance: up.opt_f64("guidance")?.map(|v| v as f32),
        seed: whole("seed")?,
        model: up.field("model", ""),
        request_id: up.field("request_id", ""),
        ..ImageOpRequest::default()
    })
}

pub async fn edits(
    State(state): State<AppState>,
    request: Request,
) -> Result<Json<Value>, ApiError> {
    let request = op_request(request, &state).await?;
    run_image_op(&state, Op::Edits, request).await.map(Json)
}

macro_rules! op_handler {
    ($name:ident, $op:expr) => {
        pub async fn $name(
            State(state): State<AppState>,
            Json(req): Json<ImageOpRequest>,
        ) -> Result<Json<Value>, ApiError> {
            run_image_op(&state, $op, req).await.map(Json)
        }
    };
}

op_handler!(inpaint, Op::Inpaint);
op_handler!(outpaint, Op::Outpaint);
op_handler!(harmonize, Op::Harmonize);
op_handler!(restore, Op::Restore);
op_handler!(upscale, Op::Upscale);
op_handler!(colorize, Op::Colorize);

/// 503 with the same honest message as the Python server: GFPGAN was removed
/// after producing invalid output, so there is nothing to call.
pub async fn face_restore() -> (axum::http::StatusCode, Json<Value>) {
    (
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": "will not load",
            "detail": "GFPGAN v1.4 was removed after producing invalid output.",
            "hint": "Use /v1/images/restore or /v1/images/colorize.",
        })),
    )
}

/// Restore, then upscale the restored image through the same sd.cpp path.
pub async fn restore_upscale(
    state: axum::extract::State<AppState>,
    Json(req): Json<ImageOpRequest>,
) -> Result<Json<Value>, ApiError> {
    let state = state.0;
    let restored = run_image_op(&state, Op::Restore, req.clone()).await?;
    let image = restored["image"].as_str().unwrap_or("").to_string();
    if image.is_empty() {
        return Err(ApiError::Unavailable("restore produced no image".into()));
    }
    let mut upscale_req = req;
    upscale_req.image = image;
    upscale_req.mask = String::new();
    upscale_req.strength = None;
    run_image_op(&state, Op::Upscale, upscale_req)
        .await
        .map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outpainting_keeps_the_original_and_paints_the_border() {
        let (picture, mask) = outpaint_filters(512, 400);
        assert!(
            picture.starts_with("scale=384:300:force_original_aspect_ratio=decrease,pad=512:400")
        );
        assert!(mask.contains("drawbox=color=black:t=fill,pad=512:400"));
        assert!(mask.contains("color=white"));
    }

    #[test]
    fn an_upscaler_is_found_by_name_in_subfolders() {
        let root = std::env::temp_dir().join(format!("lenswright-esrgan-{}", stamp()));
        std::fs::create_dir_all(root.join("up")).unwrap();
        std::fs::write(root.join("sd15.gguf"), "x").unwrap();
        std::fs::write(root.join("up/RealESRGAN_x4plus.txt"), "x").unwrap();
        assert!(find_upscaler(&root).is_none());
        std::fs::write(root.join("up/RealESRGAN_x4plus.pth"), "x").unwrap();
        assert!(find_upscaler(&root)
            .unwrap()
            .ends_with("RealESRGAN_x4plus.pth"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn size_is_clamped() {
        assert_eq!(parse_size("512x384").unwrap(), (512, 384));
        assert_eq!(parse_size("64x99999").unwrap(), (256, 1024));
        assert!(parse_size("big").is_err());
    }

    #[test]
    fn defaults_depend_on_the_operation() {
        assert!(Op::Restore.default_prompt().len() > 20);
        assert!(Op::Colorize.default_prompt().len() > 10);
        assert!(Op::Edits.default_prompt().is_empty());
        assert!(Op::Inpaint.needs_mask());
        assert!(!Op::Edits.needs_mask());
    }

    #[test]
    fn mask_is_required_except_for_outpaint_placeholder() {
        let req = ImageOpRequest {
            image: "eA==".into(),
            prompt: "x".into(),
            ..ImageOpRequest::default()
        };
        assert_eq!(req.dimensions().unwrap(), (512, 512));
        assert!(req.edges().is_none());
        assert!(decode_b64(&req.mask, "mask").is_err());
        assert!(decode_b64(&req.image, "image").is_ok());
    }
}
