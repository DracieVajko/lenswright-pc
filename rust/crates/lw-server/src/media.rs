use std::collections::HashMap;
use std::path::Path;

use axum::extract::{Multipart, State};
use axum::Json;
use base64::Engine as _;
use lw_engine::ffmpeg;
use lw_engine::run;
use serde_json::{json, Value};

use crate::{ApiError, AppState};

#[derive(Default)]
pub(crate) struct Upload {
    pub(crate) file: Vec<u8>,
    pub(crate) filename: String,
    pub(crate) fields: HashMap<String, String>,
    pub(crate) args: Vec<String>,
}

impl Upload {
    pub(crate) fn field(&self, key: &str, default: &str) -> String {
        self.fields
            .get(key)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default.to_string())
    }

    pub(crate) fn opt_f64(&self, key: &str) -> Result<Option<f64>, ApiError> {
        match self.fields.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            Some(raw) => raw
                .parse::<f64>()
                .map(Some)
                .map_err(|_| ApiError::BadRequest(format!("bad {key}: '{raw}'"))),
            None => Ok(None),
        }
    }

    pub(crate) fn rid(&self) -> String {
        let rid = self.fields.get("request_id").cloned().unwrap_or_default();
        if rid.is_empty() {
            format!("req-{:08x}", nanos() & 0xffff_ffff)
        } else {
            rid
        }
    }

    pub(crate) fn suffix(&self) -> String {
        Path::new(&self.filename)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_else(|| ".bin".into())
    }
}

pub(crate) async fn read_upload(mut mp: Multipart) -> Result<Upload, ApiError> {
    let mut up = Upload::default();
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|e| ApiError::BadRequest(format!("bad multipart: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "file" {
            up.filename = field.file_name().unwrap_or("file.bin").to_string();
            up.file = field
                .bytes()
                .await
                .map_err(|e| ApiError::BadRequest(format!("cannot read file: {e}")))?
                .to_vec();
        } else {
            let value = field.text().await.unwrap_or_default();
            if name == "arg" {
                up.args.push(value);
            } else {
                up.fields.insert(name, value);
            }
        }
    }
    if up.file.is_empty() {
        return Err(ApiError::BadRequest("Empty file".into()));
    }
    Ok(up)
}

fn nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn kind_for_ext(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        ".jpg" | ".jpeg" | ".png" | ".webp" | ".avif" => "image",
        ".mp3" | ".m4a" | ".aac" | ".wav" | ".opus" | ".flac" => "audio",
        ".txt" | ".md" | ".json" => "text",
        _ => "video",
    }
}

async fn probe(state: &AppState, path: &Path) -> Value {
    let args = ffmpeg::info_args(path);
    match run(&state.ffprobe, &args, &[], std::time::Duration::from_secs(30)).await {
        Ok(out) if out.success() => serde_json::from_str(&out.stdout).unwrap_or_else(|_| json!({})),
        _ => json!({}),
    }
}

fn summary(info: &Value) -> Value {
    let format = &info["format"];
    json!({
        "duration": format.get("duration").cloned().unwrap_or(Value::Null),
        "size": format.get("size").cloned().unwrap_or(Value::Null),
        "format": format.get("format_name").cloned().unwrap_or(Value::Null),
    })
}

async fn run_transform<F>(
    state: &AppState,
    up: &Upload,
    out_ext: &str,
    build: F,
) -> Result<Value, ApiError>
where
    F: FnOnce(&Path, &Path) -> Result<Vec<String>, String>,
{
    let stamp = nanos();
    let input = std::env::temp_dir().join(format!("lw-in-{stamp}{}", up.suffix()));
    let output = std::env::temp_dir().join(format!("lw-out-{stamp}{out_ext}"));
    tokio::fs::write(&input, &up.file)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot stage upload: {e}")))?;
    let args = match build(&input, &output) {
        Ok(args) => args,
        Err(message) => {
            let _ = tokio::fs::remove_file(&input).await;
            return Err(ApiError::BadRequest(message));
        }
    };
    let result = run(&state.ffmpeg, &args, &[], state.timeout)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let _ = tokio::fs::remove_file(&input).await;
    if !result.success() {
        let _ = tokio::fs::remove_file(&output).await;
        return Err(ApiError::Internal(result.error_detail()));
    }
    let data = tokio::fs::read(&output)
        .await
        .map_err(|e| ApiError::Internal(format!("ffmpeg wrote no output: {e}")))?;
    let info = probe(state, &output).await;
    let _ = tokio::fs::remove_file(&output).await;
    let rid = up.rid();
    let meta = state
        .outputs
        .store(kind_for_ext(out_ext), out_ext, &data, &rid)
        .map_err(|e| ApiError::Internal(format!("cannot store output: {e}")))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
    let name = Path::new(&up.filename)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".into());
    Ok(json!({
        "file": b64,
        "outputs": [meta],
        "filename": format!("{name}{out_ext}"),
        "request_id": rid,
        "info": summary(&info),
    }))
}

pub async fn presets() -> Json<Value> {
    Json(ffmpeg::presets_json())
}

pub async fn convert_video(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let preset = up.field("preset", "mp4-h264");
    let resize = up.field("resize", "");
    let start = up.opt_f64("trim_start")?;
    let end = up.opt_f64("trim_end")?;
    let ext = ffmpeg::VIDEO_PRESETS
        .iter()
        .find(|p| p.id == preset)
        .map(|p| p.ext)
        .ok_or_else(|| ApiError::BadRequest(format!("Unknown preset: {preset}")))?;
    let out = run_transform(&state, &up, ext, |input, output| {
        ffmpeg::convert_video_args(input, output, &preset, &resize, start, end)
    })
    .await?;
    Ok(Json(out))
}

pub async fn convert_audio(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let preset = up.field("preset", "mp3-128");
    let start = up.opt_f64("trim_start")?;
    let end = up.opt_f64("trim_end")?;
    let ext = ffmpeg::AUDIO_PRESETS
        .iter()
        .find(|p| p.id == preset)
        .map(|p| p.ext)
        .ok_or_else(|| ApiError::BadRequest(format!("Unknown preset: {preset}")))?;
    let out = run_transform(&state, &up, ext, |input, output| {
        ffmpeg::convert_audio_args(input, output, &preset, start, end)
    })
    .await?;
    Ok(Json(out))
}

pub async fn convert_image(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let preset = up.field("preset", "jpg-95");
    let ext = ffmpeg::IMAGE_PRESETS
        .iter()
        .find(|p| p.id == preset)
        .map(|p| p.ext)
        .ok_or_else(|| ApiError::BadRequest(format!("Unknown preset: {preset}")))?;
    let out = run_transform(&state, &up, ext, |input, output| {
        ffmpeg::convert_image_args(input, output, &preset)
    })
    .await?;
    Ok(Json(out))
}

pub async fn extract_audio(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let format = up.field("format", "wav");
    let ext = match format.as_str() {
        "mp3" => ".mp3",
        "aac" | "m4a" => ".m4a",
        "opus" => ".opus",
        "flac" => ".flac",
        _ => ".wav",
    };
    let out = run_transform(&state, &up, ext, |input, output| {
        Ok(ffmpeg::extract_audio_args(input, output, &format))
    })
    .await?;
    Ok(Json(out))
}

pub async fn video_upscale(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let scale = up
        .field("scale", "2")
        .parse::<u32>()
        .map_err(|_| ApiError::BadRequest("bad scale".into()))?
        .clamp(1, 4);
    let mut out = run_transform(&state, &up, ".mp4", |input, output| {
        Ok(ffmpeg::video_scale_args(input, output, scale))
    })
    .await?;
    if let Some(obj) = out.as_object_mut() {
        obj.insert("engine".into(), json!("ffmpeg-lanczos"));
        obj.insert("scale".into(), json!(scale));
        obj.insert(
            "note".into(),
            json!("non-AI Lanczos scale; AI frame upscalers are a separate engine"),
        );
    }
    Ok(Json(out))
}

pub async fn trim(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let start = up.opt_f64("start")?.unwrap_or(0.0);
    let end = up.opt_f64("end")?.unwrap_or(0.0);
    if end <= start {
        return Err(ApiError::BadRequest("end must be greater than start".into()));
    }
    let ext = up.suffix();
    let out = run_transform(&state, &up, &ext, |input, output| {
        Ok(ffmpeg::trim_args(input, output, start, end))
    })
    .await?;
    Ok(Json(out))
}

pub async fn compress(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let target: f64 = up
        .field("target_size_mb", "10")
        .parse()
        .map_err(|_| ApiError::BadRequest("bad target_size_mb".into()))?;
    let stamp = nanos();
    let input = std::env::temp_dir().join(format!("lw-in-{stamp}{}", up.suffix()));
    let output = std::env::temp_dir().join(format!("lw-out-{stamp}.mp4"));
    let passlog = std::env::temp_dir().join(format!("lw-pass-{stamp}"));
    tokio::fs::write(&input, &up.file)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot stage upload: {e}")))?;
    let info = probe(&state, &input).await;
    let duration = info["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);
    let bitrate = ffmpeg::target_video_bitrate(duration, target).map_err(ApiError::BadRequest)?;
    let devnull = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut failed = None;
    for args in [
        ffmpeg::compress_pass1(&input, &passlog, bitrate, devnull),
        ffmpeg::compress_pass2(&input, &output, &passlog, bitrate),
    ] {
        let result = run(&state.ffmpeg, &args, &[], state.timeout)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        if !result.success() {
            failed = Some(result.error_detail());
            break;
        }
    }
    let _ = tokio::fs::remove_file(&input).await;
    if let Some(detail) = failed {
        let _ = tokio::fs::remove_file(&output).await;
        return Err(ApiError::Internal(detail));
    }
    let data = tokio::fs::read(&output)
        .await
        .map_err(|e| ApiError::Internal(format!("ffmpeg wrote no output: {e}")))?;
    let _ = tokio::fs::remove_file(&output).await;
    let rid = up.rid();
    let meta = state
        .outputs
        .store("video", ".mp4", &data, &rid)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Json(json!({
        "file": base64::engine::general_purpose::STANDARD.encode(&data),
        "outputs": [meta],
        "filename": "compressed.mp4",
        "request_id": rid,
    })))
}

pub async fn info(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let input = std::env::temp_dir().join(format!("lw-info-{}{}", nanos(), up.suffix()));
    tokio::fs::write(&input, &up.file)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    let value = probe(&state, &input).await;
    let _ = tokio::fs::remove_file(&input).await;
    Ok(Json(value))
}

pub async fn raw(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let out_ext = {
        let ext = up.field("output_ext", "bin");
        if ext.starts_with('.') { ext } else { format!(".{ext}") }
    };
    let out = run_transform(&state, &up, &out_ext, |input, output| {
        Ok(up
            .args
            .iter()
            .map(|a| {
                a.replace("{input}", &input.display().to_string())
                    .replace("{output}", &output.display().to_string())
            })
            .collect())
    })
    .await?;
    Ok(Json(out))
}
