use std::collections::HashMap;
use std::path::{Path, PathBuf};

use axum::extract::{Multipart, State};
use axum::Json;
use base64::Engine as _;
use lw_engine::ffmpeg;
use lw_engine::run;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::{ApiError, AppState};

/// Default cap for one streamed upload; override with LW_MAX_UPLOAD_BYTES.
pub(crate) const DEFAULT_MAX_UPLOAD_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// The effective multipart cap, shared by the body-limit layer and the spool.
pub(crate) fn max_upload_bytes() -> u64 {
    std::env::var("LW_MAX_UPLOAD_BYTES")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_UPLOAD_BYTES)
}

/// A multipart upload spooled to a temporary file.
///
/// The body is never held in memory: each chunk is appended to disk, and the
/// file is deleted when the request ends. Callers that need bytes (ZIP/PDF
/// parsing) read it explicitly; media callers pass the path to FFmpeg.
pub(crate) struct Upload {
    pub(crate) file_path: PathBuf,
    pub(crate) file_len: u64,
    pub(crate) filename: String,
    pub(crate) fields: HashMap<String, String>,
    pub(crate) args: Vec<String>,
}

impl Default for Upload {
    fn default() -> Self {
        Self {
            file_path: PathBuf::new(),
            file_len: 0,
            filename: String::new(),
            fields: HashMap::new(),
            args: Vec::new(),
        }
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if !self.file_path.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.file_path);
        }
    }
}

impl Upload {
    pub(crate) fn has_file(&self) -> bool {
        self.file_len > 0 && self.file_path.is_file()
    }

    pub(crate) fn field(&self, key: &str, default: &str) -> String {
        self.fields
            .get(key)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| default.to_string())
    }

    pub(crate) fn opt_f64(&self, key: &str) -> Result<Option<f64>, ApiError> {
        match self
            .fields
            .get(key)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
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
    let max_bytes = max_upload_bytes();
    while let Some(mut field) = mp
        .next_field()
        .await
        .map_err(|e| ApiError::BadRequest(format!("bad multipart: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        let is_file = field.file_name().is_some();
        // OpenAI clients call a recording "file" or "audio" and a picture "image".
        if name == "file" || (is_file && matches!(name.as_str(), "audio" | "image")) {
            if up.has_file() {
                return Err(ApiError::BadRequest("Send one file at a time.".into()));
            }
            up.filename = field.file_name().unwrap_or("file.bin").to_string();
            let path = std::env::temp_dir().join(format!(
                "lenswright-up-{}{}",
                nanos(),
                safe_suffix(&up.filename)
            ));
            let mut sink = tokio::fs::File::create(&path)
                .await
                .map_err(|e| ApiError::Internal(format!("cannot stage upload: {e}")))?;
            let mut total = 0u64;
            loop {
                let chunk = field
                    .chunk()
                    .await
                    .map_err(|e| ApiError::BadRequest(format!("cannot read file: {e}")))?;
                let Some(chunk) = chunk else { break };
                total += chunk.len() as u64;
                if total > max_bytes {
                    drop(sink);
                    let _ = tokio::fs::remove_file(&path).await;
                    return Err(ApiError::BadRequest(format!(
                        "upload exceeds {max_bytes} bytes (raise LW_MAX_UPLOAD_BYTES)"
                    )));
                }
                sink.write_all(&chunk)
                    .await
                    .map_err(|e| ApiError::Internal(format!("cannot stage upload: {e}")))?;
            }
            sink.flush()
                .await
                .map_err(|e| ApiError::Internal(format!("cannot stage upload: {e}")))?;
            up.file_path = path;
            up.file_len = total;
        } else if is_file && name == "mask" {
            let bytes = field
                .bytes()
                .await
                .map_err(|e| ApiError::BadRequest(format!("cannot read mask: {e}")))?;
            up.fields.insert(
                name,
                base64::engine::general_purpose::STANDARD.encode(bytes),
            );
        } else {
            let value = field.text().await.unwrap_or_default();
            if name == "arg" {
                up.args.push(value);
            } else {
                up.fields.insert(name, value);
            }
        }
    }
    if !up.has_file() {
        return Err(ApiError::BadRequest("Empty file".into()));
    }
    Ok(up)
}

fn safe_suffix(filename: &str) -> String {
    let suffix: String = Path::new(filename)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(16)
        .collect();
    if suffix.is_empty() {
        ".bin".into()
    } else {
        format!(".{suffix}")
    }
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
        ".mp3" | ".m4a" | ".aac" | ".wav" | ".opus" | ".ogg" | ".flac" => "audio",
        ".txt" | ".md" | ".json" | ".srt" | ".vtt" => "text",
        _ => "video",
    }
}

async fn probe(state: &AppState, path: &Path) -> Value {
    let args = ffmpeg::info_args(path);
    match run(
        &state.ffprobe_path(),
        &args,
        &[],
        std::time::Duration::from_secs(30),
    )
    .await
    {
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

/// Run FFmpeg; when it was built without x264 or x265, use what it has.
async fn run_ffmpeg(state: &AppState, args: &[String]) -> Result<(), ApiError> {
    let start = |args: Vec<String>| async move {
        run(&state.ffmpeg_path(), &args, &[], state.timeout)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))
    };
    let result = start(args.to_vec()).await?;
    if result.success() {
        return Ok(());
    }
    if no_x26x(&result.stderr) {
        for other in ffmpeg::without_x26x(args) {
            if start(other).await?.success() {
                return Ok(());
            }
        }
        if args.iter().any(|a| a == "libx265") {
            return Err(ApiError::Unavailable(
                "H.265 needs a supported graphics card with this FFmpeg. Choose H.264.".into(),
            ));
        }
    }
    Err(ApiError::Internal(result.error_detail()))
}

fn no_x26x(stderr: &str) -> bool {
    stderr.contains("Unknown encoder 'libx26")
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
    let input = up.file_path.clone();
    let output = std::env::temp_dir().join(format!("lenswright-out-{stamp}{out_ext}"));
    let args = match build(&input, &output) {
        Ok(args) => args,
        Err(message) => {
            let _ = tokio::fs::remove_file(&input).await;
            return Err(ApiError::BadRequest(message));
        }
    };
    let started = std::time::Instant::now();
    if let Err(problem) = run_ffmpeg(state, &args).await {
        let _ = tokio::fs::remove_file(&output).await;
        return Err(problem);
    }
    let data = tokio::fs::read(&output)
        .await
        .map_err(|e| ApiError::Internal(format!("ffmpeg wrote no output: {e}")))?;
    let info = probe(state, &output).await;
    let _ = tokio::fs::remove_file(&output).await;
    let rid = up.rid();
    let extra = json!({"elapsed": started.elapsed().as_secs_f64(), "engine": "ffmpeg"});
    let meta = state
        .outputs
        .store_with_meta(kind_for_ext(out_ext), out_ext, &data, &rid, &extra)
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
    // The presets of the phone: the same ones as for converting sound.
    let preset = up.field("preset", "");
    if !preset.is_empty() {
        let ext = ffmpeg::AUDIO_PRESETS
            .iter()
            .find(|p| p.id == preset)
            .map(|p| p.ext)
            .ok_or_else(|| ApiError::BadRequest(format!("Unknown preset: {preset}")))?;
        let out = run_transform(&state, &up, ext, |input, output| {
            let mut args = ffmpeg::convert_audio_args(input, output, &preset, None, None)?;
            args.insert(args.len() - 1, "-vn".into());
            Ok(args)
        })
        .await?;
        return Ok(Json(out));
    }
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

pub async fn trim(State(state): State<AppState>, mp: Multipart) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let start = up.opt_f64("start")?.unwrap_or(0.0);
    let end = up.opt_f64("end")?.unwrap_or(0.0);
    if end <= start {
        return Err(ApiError::BadRequest(
            "end must be greater than start".into(),
        ));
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
    let started = std::time::Instant::now();
    // The phone compresses to a quality, not to a size.
    let preset = up.field("preset", "");
    if !preset.is_empty() && up.field("target_size_mb", "").is_empty() {
        let (id, resize) = match preset.as_str() {
            "web-720p" => ("mp4-h264", "720p"),
            other => (other, ""),
        };
        let ext = ffmpeg::VIDEO_PRESETS
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.ext)
            .ok_or_else(|| ApiError::BadRequest(format!("Unknown preset: {preset}")))?;
        let out = run_transform(&state, &up, ext, |input, output| {
            ffmpeg::convert_video_args(input, output, id, resize, None, None)
        })
        .await?;
        return Ok(Json(out));
    }
    let target: f64 = up
        .field("target_size_mb", "10")
        .parse()
        .map_err(|_| ApiError::BadRequest("bad target_size_mb".into()))?;
    let stamp = nanos();
    let input = up.file_path.clone();
    let output = std::env::temp_dir().join(format!("lenswright-out-{stamp}.mp4"));
    let passlog = std::env::temp_dir().join(format!("lenswright-pass-{stamp}"));
    let info = probe(&state, &input).await;
    let duration = info["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);
    let bitrate = ffmpeg::target_video_bitrate(duration, target).map_err(ApiError::BadRequest)?;
    let devnull = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let first = ffmpeg::compress_pass1(&input, &passlog, bitrate, devnull);
    let second = ffmpeg::compress_pass2(&input, &output, &passlog, bitrate);
    let result = run(&state.ffmpeg_path(), &first, &[], state.timeout)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    // Without x264 the second pass is changed to a single one.
    let failed = if result.success() || no_x26x(&result.stderr) {
        run_ffmpeg(&state, &second).await.err()
    } else {
        Some(ApiError::Internal(result.error_detail()))
    };
    let _ = tokio::fs::remove_file(format!("{}-0.log", passlog.display())).await;
    let _ = tokio::fs::remove_file(format!("{}-0.log.mbtree", passlog.display())).await;
    if let Some(problem) = failed {
        let _ = tokio::fs::remove_file(&output).await;
        return Err(problem);
    }
    let data = tokio::fs::read(&output)
        .await
        .map_err(|e| ApiError::Internal(format!("ffmpeg wrote no output: {e}")))?;
    let _ = tokio::fs::remove_file(&output).await;
    let rid = up.rid();
    let extra = json!({"elapsed": started.elapsed().as_secs_f64(), "engine": "ffmpeg"});
    let meta = state
        .outputs
        .store_with_meta("video", ".mp4", &data, &rid, &extra)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Json(json!({
        "file": base64::engine::general_purpose::STANDARD.encode(&data),
        "outputs": [meta],
        "filename": "compressed.mp4",
        "request_id": rid,
    })))
}

pub async fn info(State(state): State<AppState>, mp: Multipart) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let mut value = probe(&state, &up.file_path).await;
    if value["format"].is_null() {
        return Err(ApiError::BadRequest("This file cannot be read.".into()));
    }
    // The short names of the phone, next to what ffprobe says.
    let number = |key: &str| {
        let text = value["format"][key].as_str().unwrap_or("");
        text.parse::<f64>().unwrap_or(0.0)
    };
    let short = json!({
        "duration_s": number("duration"),
        "bitrate": number("bit_rate") as u64,
        "size_bytes": up.file_len,
        "format_name": value["format"]["format_name"],
    });
    if let (Some(all), Some(short)) = (value.as_object_mut(), short.as_object()) {
        all.extend(short.clone());
    }
    Ok(Json(json!({"info": value, "request_id": up.rid()})))
}

/// Reject flags that turn the runner into an arbitrary file reader.
/// Mirrors the Python endpoint's guards: no second input, no path tokens,
/// no filters or options that open local files.
pub(crate) fn validate_raw_args(args: &[String]) -> Result<(), String> {
    for arg in args {
        let lower = arg.to_ascii_lowercase();
        for tok in lower.split_whitespace() {
            if tok == "-i" || tok.starts_with("-i=") {
                return Err("'-i' is not allowed (the uploaded file is the input)".into());
            }
            if tok.starts_with("-attach")
                || tok.starts_with("-dump_attachment")
                || tok.starts_with("-passlogfile")
                || tok.starts_with("-filter_script")
                || tok.starts_with("-filter_complex_script")
                || tok.starts_with("-stream_loop")
            {
                return Err(format!(
                    "option not allowed: {}",
                    tok.chars().take(40).collect::<String>()
                ));
            }
            let filter = tok
                .split(['=', ':'])
                .next()
                .unwrap_or("")
                .trim_start_matches([',', '[']);
            if matches!(
                filter,
                "movie" | "amovie" | "subtitles" | "textfile" | "fontfile" | "frei0r" | "ladspa"
            ) {
                return Err(format!("file-opening filter not allowed: {filter}="));
            }
            let drive = tok.len() > 1
                && tok.as_bytes()[0].is_ascii_alphabetic()
                && tok.as_bytes()[1] == b':';
            if tok.contains('/') || tok.contains('\\') || tok.contains("..") || drive {
                return Err(format!(
                    "paths are not allowed in flags: {}",
                    tok.chars().take(60).collect::<String>()
                ));
            }
        }
    }
    Ok(())
}

fn raw_args(up: &Upload, input: &Path, output: &Path) -> Result<Vec<String>, String> {
    let fill = |a: &str| {
        a.replace("{input}", &input.display().to_string())
            .replace("{output}", &output.display().to_string())
    };
    // Two clients: the WebUI sends `flags` (ffmpeg adds input and output),
    // power users send repeated `arg` fields with {input}/{output}.
    if up.args.is_empty() {
        let flags = up.field("flags", "");
        let toks: Vec<String> = flags.split_whitespace().map(str::to_string).collect();
        validate_raw_args(&toks)?;
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            input.display().to_string(),
        ];
        args.extend(toks);
        args.push(output.display().to_string());
        Ok(args)
    } else {
        // "-i {input}" is the uploaded file, any other input is refused.
        let mut own = Vec::new();
        let mut at = 0;
        while at < up.args.len() {
            if up.args[at] == "-i" && up.args.get(at + 1).is_some_and(|a| a == "{input}") {
                at += 2;
                continue;
            }
            own.push(up.args[at].clone());
            at += 1;
        }
        validate_raw_args(&own)?;
        let mut args = vec!["-y".to_string()];
        if own.len() == up.args.len() {
            args.extend(["-i".into(), input.display().to_string()]);
        }
        args.extend(up.args.iter().map(|a| fill(a)));
        if !up.args.iter().any(|a| a.contains("{output}")) {
            args.push(output.display().to_string());
        }
        Ok(args)
    }
}

pub async fn raw(State(state): State<AppState>, mp: Multipart) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let out_ext = {
        let mut ext = up.field("output_ext", "");
        if ext.is_empty() {
            let name = up.field("output_name", "output.bin");
            ext = Path::new(&name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("bin")
                .to_string();
        }
        let ext = ext.trim_start_matches('.').to_ascii_lowercase();
        // Results can be opened with one click, so never write a program.
        if !lw_engine::ffmpeg::is_media_extension(&ext) {
            return Err(ApiError::BadRequest(format!(
                "\"{ext}\" is not an audio, video, picture or text format."
            )));
        }
        format!(".{ext}")
    };
    let out = run_transform(&state, &up, &out_ext, |input, output| {
        raw_args(&up, input, output)
    })
    .await?;
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_args_reject_file_reads() {
        for bad in [
            vec!["-i".to_string(), "C:/Windows/win.ini".to_string()],
            vec!["-vf".to_string(), "subtitles=C:/x.srt".to_string()],
            vec!["-vf".to_string(), "movie=C:/x.png".to_string()],
            vec!["-attach".to_string(), "C:/x".to_string()],
            vec!["../../x".to_string()],
            vec!["-f".to_string(), "concat".to_string(), "C:/x".to_string()],
        ] {
            assert!(validate_raw_args(&bad).is_err(), "{bad:?}");
        }
        for good in [
            vec!["-vf".to_string(), "scale=320:240".to_string()],
            vec![
                "-crf".to_string(),
                "18".to_string(),
                "-c:v".to_string(),
                "libx264".to_string(),
            ],
            vec!["-frames:v".to_string(), "1".to_string()],
        ] {
            assert!(validate_raw_args(&good).is_ok(), "{good:?}");
        }
    }

    #[test]
    fn the_uploaded_file_may_be_named_as_input() {
        let args = |list: &[&str]| {
            let mut up = Upload::default();
            up.args = list.iter().map(|a| a.to_string()).collect();
            raw_args(&up, Path::new("in.wav"), Path::new("out.mp3"))
        };
        let whole = ["-y", "-i", "in.wav", "-b:a", "96k", "out.mp3"];
        assert_eq!(
            args(&["-i", "{input}", "-b:a", "96k", "{output}"]).unwrap(),
            whole
        );
        assert_eq!(args(&["-b:a", "96k"]).unwrap(), whole);
        assert!(args(&["-i", "{input}", "-i", "secret.wav", "{output}"]).is_err());
        assert!(args(&["-i", "secret.wav"]).is_err());
    }

    #[test]
    fn spool_file_is_deleted_on_drop() {
        let path = std::env::temp_dir().join(format!("lenswright-drop-{}", nanos()));
        std::fs::write(&path, b"x").unwrap();
        {
            let mut up = Upload::default();
            up.file_path = path.clone();
            up.file_len = 1;
            assert!(up.has_file());
        }
        assert!(!path.exists());
    }

    #[test]
    fn suffix_is_sanitized() {
        assert_eq!(safe_suffix("a.GGUF"), ".gguf");
        assert_eq!(safe_suffix("noext"), ".bin");
        assert_eq!(safe_suffix("x./../y"), ".bin");
    }
}
