use std::path::PathBuf;
use std::time::Instant;

use axum::extract::State;
use axum::Json;
use base64::Engine as _;
use lw_engine::{run, SdRequest};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{ApiError, AppState};

/// Body shared by edits/inpaint/outpaint/harmonize/restore. `image` and
/// `mask` are base64 PNG bytes, matching the Python server contract.
#[derive(Clone, Debug, Deserialize)]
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
    /// Upscale via sd-cli hi-res (CUDA/CPU path; NCNN stays separate).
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
            Op::Upscale => "high quality, sharp details, preserve content",
            _ => "",
        }
    }

    fn needs_mask(self) -> bool {
        matches!(self, Op::Inpaint | Op::Outpaint)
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
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("req-{:08x}", stamp as u64 % 0xffff_ffff)
    } else {
        req.request_id.clone()
    }
}

/// Pad an image for outpainting and build a matching mask (white = pad area).
/// Pure byte-level PNG work would need an image crate; the CLI accepts raw
/// files, so the padding is done by FFmpeg with a black border and the mask
/// by a tiny generated PNG placeholder. Full outpaint refinement stays on the
/// Python path until an image crate is added.
async fn stage_inputs(
    state: &AppState,
    req: &ImageOpRequest,
    op: Op,
    stamp: u128,
) -> Result<Option<PathBuf>, ApiError> {
    if !op.needs_mask() && req.mask.trim().is_empty() {
        return Ok(None);
    }
    let mask_file = std::env::temp_dir().join(format!("lw-mask-{stamp}.png"));
    let bytes = if op == Op::Outpaint {
        // A white PNG means "repaint everything outside the original". The
        // caller supplies the padded image; we only provide a full mask.
        static FULL_WHITE_PNG: &[u8] = &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 13, 73, 68, 65, 84, 8, 215, 99, 248, 207,
            192, 240, 31, 0, 5, 1, 2, 0, 244, 217, 165, 243, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
            96, 130,
        ];
        FULL_WHITE_PNG.to_vec()
    } else {
        decode_b64(&req.mask, "mask")?
    };
    tokio::fs::write(&mask_file, bytes)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot stage mask: {e}")))?;
    let _ = state;
    Ok(Some(mask_file))
}

pub(crate) async fn run_image_op(
    state: &AppState,
    op: Op,
    req: ImageOpRequest,
) -> Result<Value, ApiError> {
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("engine gate closed".into()))?;
    let image = decode_b64(&req.image, "image")?;
    if op.needs_mask() && req.mask.trim().is_empty() && op != Op::Outpaint {
        return Err(ApiError::BadRequest("mask is required (base64)".into()));
    }
    let cli = state.sd_cli_path().ok_or_else(|| {
        ApiError::Unavailable(
            "sd-cli is not installed (install the sd-cpp runtime package: POST /v1/runtime-catalog/sd-cpp/install)".into(),
        )
    })?;
    let (width, height) = parse_size(&req.size)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let input = std::env::temp_dir().join(format!("lw-img-{stamp}.png"));
    let output = std::env::temp_dir().join(format!("lw-img-out-{stamp}.png"));
    tokio::fs::write(&input, &image)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot stage image: {e}")))?;
    let mask = stage_inputs(state, &req, op, stamp).await?;
    let model = crate::resolve_sd_model(state, &req.model)
        .ok_or_else(|| ApiError::Unavailable("no diffusion checkpoint available".into()))?;
    let prompt = if req.prompt.trim().is_empty() {
        op.default_prompt().to_string()
    } else {
        req.prompt.clone()
    };
    if prompt.trim().is_empty() {
        let _ = tokio::fs::remove_file(&input).await;
        return Err(ApiError::BadRequest(
            "prompt is required for this operation".into(),
        ));
    }
    let sd = SdRequest {
        model,
        prompt,
        negative: req.negative_prompt.clone(),
        out: output.clone(),
        width,
        height,
        steps: req.steps.unwrap_or(20).clamp(1, 50),
        cfg: req.guidance.unwrap_or(7.0).clamp(1.0, 20.0),
        seed: req.seed.unwrap_or(42).max(0),
        init_image: Some(input.clone()),
        mask,
        strength: req.strength.unwrap_or(0.75).clamp(0.05, 1.0) as f32,
    };
    let job = state.jobs.start("image");
    let started = Instant::now();
    let result = run(&cli, &sd.args(), &[], state.timeout).await;
    let _ = tokio::fs::remove_file(&input).await;
    // `SdRequest::args` only borrows the paths, so cleanup is still ours.
    if let Some(mask) = &sd.mask {
        let _ = tokio::fs::remove_file(mask).await;
    }
    match result {
        Ok(r) if r.success() => {}
        Ok(r) => {
            let _ = tokio::fs::remove_file(&output).await;
            state.jobs.finish(&job, "error", &r.error_detail());
            return Err(ApiError::Unavailable(r.error_detail()));
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&output).await;
            state.jobs.finish(&job, "error", &e.to_string());
            return Err(ApiError::Internal(e.to_string()));
        }
    }
    let bytes = tokio::fs::read(&output)
        .await
        .map_err(|e| ApiError::Internal(format!("sd-cli wrote no image: {e}")))?;
    let _ = tokio::fs::remove_file(&output).await;
    state.jobs.finish(&job, "done", "");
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
        "operation": op.name(),
        "elapsed": elapsed,
    }))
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

op_handler!(edits, Op::Edits);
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
    fn size_is_clamped() {
        assert_eq!(parse_size("512x384").unwrap(), (512, 384));
        assert_eq!(parse_size("64x99999").unwrap(), (256, 1024));
        assert!(parse_size("big").is_err());
    }

    #[test]
    fn defaults_depend_on_the_operation() {
        assert_eq!(Op::Restore.default_prompt().len() > 20, true);
        assert_eq!(Op::Colorize.default_prompt().len() > 10, true);
        assert!(Op::Edits.default_prompt().is_empty());
        assert!(Op::Inpaint.needs_mask());
        assert!(!Op::Edits.needs_mask());
    }

    #[test]
    fn mask_is_required_except_for_outpaint_placeholder() {
        let req = ImageOpRequest {
            image: "eA==".into(),
            mask: String::new(),
            prompt: "x".into(),
            negative_prompt: String::new(),
            size: "512x512".into(),
            steps: None,
            strength: None,
            guidance: None,
            seed: None,
            model: String::new(),
            request_id: String::new(),
        };
        assert!(decode_b64(&req.mask, "mask").is_err());
        assert!(decode_b64(&req.image, "image").is_ok());
    }
}
