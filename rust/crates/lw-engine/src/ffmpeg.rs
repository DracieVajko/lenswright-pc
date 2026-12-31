//! FFmpeg presets and command builders, ported from
//! `pc/unified/ffmpeg_tools.py` so the Rust server produces the same commands.

use std::path::Path;

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
pub struct VideoPreset {
    pub id: &'static str,
    pub desc: &'static str,
    pub vcodec: Option<&'static str>,
    pub acodec: Option<&'static str>,
    pub crf: Option<i32>,
    pub preset: Option<&'static str>,
    pub audio_bitrate: Option<&'static str>,
    pub ext: &'static str,
    pub max_size_mb: Option<u32>,
    pub max_duration: Option<u32>,
    pub scale: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub struct AudioPreset {
    pub id: &'static str,
    pub desc: &'static str,
    pub acodec: &'static str,
    pub audio_bitrate: Option<&'static str>,
    pub ar: Option<u32>,
    pub ac: Option<u32>,
    pub ext: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct ImagePreset {
    pub id: &'static str,
    pub desc: &'static str,
    pub vcodec: &'static str,
    pub qscale: Option<u32>,
    pub crf: Option<u32>,
    pub ext: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct ResizePreset {
    pub id: &'static str,
    pub width: u32,
    pub height: u32,
    pub desc: &'static str,
}

pub const VIDEO_PRESETS: &[VideoPreset] = &[
    VideoPreset {
        id: "mp4-h264",
        desc: "MP4 H.264 (universal, web/compatibility)",
        vcodec: Some("libx264"),
        acodec: Some("aac"),
        crf: Some(23),
        preset: Some("medium"),
        audio_bitrate: Some("128k"),
        ext: ".mp4",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "mp4-h265",
        desc: "MP4 H.265/HEVC (smaller files, newer devices)",
        vcodec: Some("libx265"),
        acodec: Some("aac"),
        crf: Some(28),
        preset: Some("medium"),
        audio_bitrate: Some("128k"),
        ext: ".mp4",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "mp4-small",
        desc: "MP4 small (CRF 32, slow, for sharing)",
        vcodec: Some("libx264"),
        acodec: Some("aac"),
        crf: Some(32),
        preset: Some("slow"),
        audio_bitrate: Some("96k"),
        ext: ".mp4",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "webm",
        desc: "WebM (web, VP9)",
        vcodec: Some("libvpx-vp9"),
        acodec: Some("libopus"),
        crf: Some(32),
        preset: None,
        audio_bitrate: Some("128k"),
        ext: ".webm",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "mp4-h264-hq",
        desc: "MP4 H.264 high quality (CRF 18, slow)",
        vcodec: Some("libx264"),
        acodec: Some("aac"),
        crf: Some(18),
        preset: Some("slow"),
        audio_bitrate: Some("192k"),
        ext: ".mp4",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "mp4-h264-fast",
        desc: "MP4 H.264 fast (CRF 28, veryfast)",
        vcodec: Some("libx264"),
        acodec: Some("aac"),
        crf: Some(28),
        preset: Some("veryfast"),
        audio_bitrate: Some("128k"),
        ext: ".mp4",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "mp4-h265-hq",
        desc: "MP4 H.265 high quality (CRF 24)",
        vcodec: Some("libx265"),
        acodec: Some("aac"),
        crf: Some(24),
        preset: Some("medium"),
        audio_bitrate: Some("192k"),
        ext: ".mp4",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "mp4-h265-fast",
        desc: "MP4 H.265 fast (CRF 30)",
        vcodec: Some("libx265"),
        acodec: Some("aac"),
        crf: Some(30),
        preset: Some("fast"),
        audio_bitrate: Some("128k"),
        ext: ".mp4",
        max_size_mb: None,
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "mp4-discord",
        desc: "MP4 for Discord (<10 MB)",
        vcodec: Some("libx264"),
        acodec: Some("aac"),
        crf: Some(30),
        preset: Some("fast"),
        audio_bitrate: Some("96k"),
        ext: ".mp4",
        max_size_mb: Some(10),
        max_duration: None,
        scale: None,
    },
    VideoPreset {
        id: "gif",
        desc: "GIF (animation, max 15s, 480px)",
        vcodec: Some("gif"),
        acodec: None,
        crf: None,
        preset: None,
        audio_bitrate: None,
        ext: ".gif",
        max_size_mb: None,
        max_duration: Some(15),
        scale: Some(480),
    },
];

pub const AUDIO_PRESETS: &[AudioPreset] = &[
    AudioPreset {
        id: "mp3-128",
        desc: "MP3 128 kbps (standard)",
        acodec: "libmp3lame",
        audio_bitrate: Some("128k"),
        ar: None,
        ac: None,
        ext: ".mp3",
    },
    AudioPreset {
        id: "mp3-192",
        desc: "MP3 192 kbps (balanced)",
        acodec: "libmp3lame",
        audio_bitrate: Some("192k"),
        ar: None,
        ac: None,
        ext: ".mp3",
    },
    AudioPreset {
        id: "mp3-320",
        desc: "MP3 320 kbps (high quality)",
        acodec: "libmp3lame",
        audio_bitrate: Some("320k"),
        ar: None,
        ac: None,
        ext: ".mp3",
    },
    AudioPreset {
        id: "aac-128",
        desc: "AAC 128 kbps (Apple/Android compatible)",
        acodec: "aac",
        audio_bitrate: Some("128k"),
        ar: None,
        ac: None,
        ext: ".m4a",
    },
    AudioPreset {
        id: "aac-192",
        desc: "AAC 192 kbps (high quality)",
        acodec: "aac",
        audio_bitrate: Some("192k"),
        ar: None,
        ac: None,
        ext: ".m4a",
    },
    AudioPreset {
        id: "wav-16k",
        desc: "WAV 16 kHz mono (for Whisper)",
        acodec: "pcm_s16le",
        audio_bitrate: None,
        ar: Some(16000),
        ac: Some(1),
        ext: ".wav",
    },
    AudioPreset {
        id: "opus",
        desc: "Opus (small, high quality)",
        acodec: "libopus",
        audio_bitrate: Some("96k"),
        ar: None,
        ac: None,
        ext: ".opus",
    },
    AudioPreset {
        id: "flac",
        desc: "FLAC (lossless)",
        acodec: "flac",
        audio_bitrate: None,
        ar: None,
        ac: None,
        ext: ".flac",
    },
];

pub const IMAGE_PRESETS: &[ImagePreset] = &[
    ImagePreset {
        id: "jpg-95",
        desc: "JPG quality 95 (max)",
        vcodec: "mjpeg",
        qscale: Some(2),
        crf: None,
        ext: ".jpg",
    },
    ImagePreset {
        id: "jpg-85",
        desc: "JPG quality 85 (smaller)",
        vcodec: "mjpeg",
        qscale: Some(4),
        crf: None,
        ext: ".jpg",
    },
    ImagePreset {
        id: "png",
        desc: "PNG (lossless)",
        vcodec: "png",
        qscale: None,
        crf: None,
        ext: ".png",
    },
    ImagePreset {
        id: "webp",
        desc: "WebP (small, high quality)",
        vcodec: "libwebp",
        qscale: Some(2),
        crf: None,
        ext: ".webp",
    },
    ImagePreset {
        id: "avif",
        desc: "AVIF (smallest)",
        vcodec: "libaom-av1",
        qscale: None,
        crf: Some(30),
        ext: ".avif",
    },
];

pub const RESIZE_PRESETS: &[ResizePreset] = &[
    ResizePreset {
        id: "480p",
        width: 854,
        height: 480,
        desc: "480p (SD)",
    },
    ResizePreset {
        id: "720p",
        width: 1280,
        height: 720,
        desc: "720p (HD)",
    },
    ResizePreset {
        id: "1080p",
        width: 1920,
        height: 1080,
        desc: "1080p (Full HD)",
    },
    ResizePreset {
        id: "2k",
        width: 2560,
        height: 1440,
        desc: "2K (QHD)",
    },
    ResizePreset {
        id: "4k",
        width: 3840,
        height: 2160,
        desc: "4K (UHD)",
    },
    ResizePreset {
        id: "square-512",
        width: 512,
        height: 512,
        desc: "512x512 (AI)",
    },
    ResizePreset {
        id: "square-768",
        width: 768,
        height: 768,
        desc: "768x768 (AI)",
    },
    ResizePreset {
        id: "square-1024",
        width: 1024,
        height: 1024,
        desc: "1024x1024 (AI)",
    },
];

fn opt(v: Option<&str>) -> Value {
    v.map(|s| json!(s)).unwrap_or(Value::Null)
}

fn opt_num<T: Into<Value> + Copy>(v: Option<T>) -> Value {
    v.map(|n| json!(n.into())).unwrap_or(Value::Null)
}

pub fn presets_json() -> Value {
    let video: Vec<Value> = VIDEO_PRESETS
        .iter()
        .map(|p| {
            json!({
                "id": p.id, "desc": p.desc, "vcodec": opt(p.vcodec), "acodec": opt(p.acodec),
                "crf": opt_num(p.crf), "preset": opt(p.preset),
                "audio_bitrate": opt(p.audio_bitrate), "ext": p.ext,
                "max_size_mb": opt_num(p.max_size_mb),
                "max_duration": opt_num(p.max_duration), "scale": opt_num(p.scale),
            })
        })
        .collect();
    let audio: Vec<Value> = AUDIO_PRESETS
        .iter()
        .map(|p| {
            json!({
                "id": p.id, "desc": p.desc, "acodec": p.acodec,
                "audio_bitrate": opt(p.audio_bitrate),
                "ar": opt_num(p.ar), "ac": opt_num(p.ac), "ext": p.ext,
            })
        })
        .collect();
    let image: Vec<Value> = IMAGE_PRESETS
        .iter()
        .map(|p| {
            json!({
                "id": p.id, "desc": p.desc, "vcodec": p.vcodec,
                "qscale": opt_num(p.qscale), "crf": opt_num(p.crf), "ext": p.ext,
            })
        })
        .collect();
    let resize: Vec<Value> = RESIZE_PRESETS
        .iter()
        .map(|p| json!({"id": p.id, "width": p.width, "height": p.height, "desc": p.desc}))
        .collect();
    json!({"video": video, "audio": audio, "image": image, "resize": resize})
}

fn base() -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
    ]
}

pub fn convert_video_args(
    input: &Path,
    output: &Path,
    preset_id: &str,
    resize: &str,
    trim_start: Option<f64>,
    trim_end: Option<f64>,
) -> Result<Vec<String>, String> {
    let p = VIDEO_PRESETS
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| format!("Unknown preset: {preset_id}"))?;
    let mut args = base();
    if let Some(start) = trim_start {
        args.push("-ss".into());
        args.push(start.to_string());
    }
    args.push("-i".into());
    args.push(input.display().to_string());
    if let Some(end) = trim_end {
        args.push("-t".into());
        args.push((end - trim_start.unwrap_or(0.0)).to_string());
    }
    if let Some(v) = p.vcodec {
        args.push("-c:v".into());
        args.push(v.into());
    }
    if let Some(crf) = p.crf {
        args.push("-crf".into());
        args.push(crf.to_string());
    }
    if let Some(preset) = p.preset {
        args.push("-preset".into());
        args.push(preset.into());
    }
    if let Some(max) = p.max_size_mb {
        args.push("-fs".into());
        args.push(format!("{max}M"));
    }
    if let Some(a) = p.acodec {
        args.push("-c:a".into());
        args.push(a.into());
    }
    if let Some(b) = p.audio_bitrate {
        args.push("-b:a".into());
        args.push(b.into());
    }
    let resize = resize.trim();
    if !resize.is_empty() {
        let (w, h) = if let Some(r) = RESIZE_PRESETS.iter().find(|r| r.id == resize) {
            (r.width, r.height)
        } else if let Some((w, h)) = resize.to_lowercase().split_once('x') {
            (
                w.parse::<u32>()
                    .map_err(|_| format!("bad resize width: {resize}"))?,
                h.parse::<u32>()
                    .map_err(|_| format!("bad resize height: {resize}"))?,
            )
        } else {
            return Err(format!("bad resize: {resize}"));
        };
        args.push("-vf".into());
        args.push(format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"
        ));
    }
    if p.id == "gif" {
        let duration = p.max_duration.unwrap_or(15);
        let scale = p.scale.unwrap_or(480);
        args.push("-vf".into());
        args.push(format!(
            "fps=10,scale={scale}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
        ));
        args.push("-loop".into());
        args.push("0".into());
        args.push("-t".into());
        args.push(duration.to_string());
    }
    args.push(output.display().to_string());
    Ok(args)
}

pub fn convert_audio_args(
    input: &Path,
    output: &Path,
    preset_id: &str,
    trim_start: Option<f64>,
    trim_end: Option<f64>,
) -> Result<Vec<String>, String> {
    let p = AUDIO_PRESETS
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| format!("Unknown preset: {preset_id}"))?;
    let mut args = base();
    if let Some(start) = trim_start {
        args.push("-ss".into());
        args.push(start.to_string());
    }
    args.push("-i".into());
    args.push(input.display().to_string());
    if let Some(end) = trim_end {
        args.push("-t".into());
        args.push((end - trim_start.unwrap_or(0.0)).to_string());
    }
    args.push("-c:a".into());
    args.push(p.acodec.into());
    if let Some(b) = p.audio_bitrate {
        args.push("-b:a".into());
        args.push(b.into());
    }
    if let Some(ar) = p.ar {
        args.push("-ar".into());
        args.push(ar.to_string());
    }
    if let Some(ac) = p.ac {
        args.push("-ac".into());
        args.push(ac.to_string());
    }
    args.push(output.display().to_string());
    Ok(args)
}

pub fn convert_image_args(
    input: &Path,
    output: &Path,
    preset_id: &str,
) -> Result<Vec<String>, String> {
    let p = IMAGE_PRESETS
        .iter()
        .find(|p| p.id == preset_id)
        .ok_or_else(|| format!("Unknown preset: {preset_id}"))?;
    let mut args = base();
    args.push("-i".into());
    args.push(input.display().to_string());
    args.extend([
        "-frames:v".into(),
        "1".into(),
        "-c:v".into(),
        p.vcodec.into(),
    ]);
    if let Some(q) = p.qscale {
        args.push("-q:v".into());
        args.push(q.to_string());
    }
    if let Some(crf) = p.crf {
        args.push("-crf".into());
        args.push(crf.to_string());
    }
    args.push(output.display().to_string());
    Ok(args)
}

pub fn extract_audio_args(input: &Path, output: &Path, format: &str) -> Vec<String> {
    let mut args = base();
    args.push("-i".into());
    args.push(input.display().to_string());
    args.push("-vn".into());
    match format {
        "wav" => args.extend([
            "-ar".into(),
            "16000".into(),
            "-ac".into(),
            "1".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
        ]),
        "mp3" => args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            "128k".into(),
        ]),
        "aac" | "m4a" => args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "128k".into()]),
        "opus" => args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), "96k".into()]),
        "flac" => args.extend(["-c:a".into(), "flac".into()]),
        _ => args.extend(["-c:a".into(), "pcm_s16le".into()]),
    }
    args.push(output.display().to_string());
    args
}

/// Portable, non-AI video scale (Lanczos). The AI frame upscalers remain a
/// separate engine; this keeps the endpoint useful without one.
/// File types FFmpeg may write for a custom command.
pub fn is_media_extension(ext: &str) -> bool {
    [
        "mp4", "mkv", "webm", "mov", "avi", "m4v", "ts", "mpg", "mpeg", "flv", "ogv", "gif", "png",
        "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "avif", "jxl", "wav", "mp3", "m4a", "aac",
        "opus", "ogg", "oga", "flac", "wma", "aiff", "ac3", "mka", "srt", "vtt", "ass", "txt",
        "json", "yuv", "raw", "pcm", "bin",
    ]
    .contains(&ext)
}

pub fn video_scale_args(input: &Path, output: &Path, scale: u32) -> Vec<String> {
    let scale = scale.clamp(1, 4);
    let mut args = base();
    args.extend([
        "-i".into(),
        input.display().to_string(),
        "-vf".into(),
        format!("scale=iw*{scale}:ih*{scale}:flags=lanczos"),
        "-c:v".into(),
        "libx264".into(),
        "-crf".into(),
        "20".into(),
        "-preset".into(),
        "medium".into(),
        "-c:a".into(),
        "copy".into(),
        output.display().to_string(),
    ]);
    args
}

pub fn trim_args(input: &Path, output: &Path, start: f64, end: f64) -> Vec<String> {
    let mut args = base();
    args.extend([
        "-ss".into(),
        start.to_string(),
        "-to".into(),
        end.to_string(),
        "-i".into(),
        input.display().to_string(),
        "-c".into(),
        "copy".into(),
        output.display().to_string(),
    ]);
    args
}

pub fn info_args(input: &Path) -> Vec<String> {
    vec![
        "-v".into(),
        "quiet".into(),
        "-print_format".into(),
        "json".into(),
        "-show_format".into(),
        "-show_streams".into(),
        input.display().to_string(),
    ]
}

pub fn compress_pass1(
    input: &Path,
    passlog: &Path,
    video_bitrate: i64,
    devnull: &str,
) -> Vec<String> {
    let mut args = base();
    args.extend([
        "-i".into(),
        input.display().to_string(),
        "-c:v".into(),
        "libx264".into(),
        "-b:v".into(),
        video_bitrate.to_string(),
        "-pass".into(),
        "1".into(),
        "-passlogfile".into(),
        passlog.display().to_string(),
        "-an".into(),
        "-f".into(),
        "null".into(),
        devnull.into(),
    ]);
    args
}

pub fn compress_pass2(
    input: &Path,
    output: &Path,
    passlog: &Path,
    video_bitrate: i64,
) -> Vec<String> {
    let mut args = base();
    args.extend([
        "-i".into(),
        input.display().to_string(),
        "-c:v".into(),
        "libx264".into(),
        "-b:v".into(),
        video_bitrate.to_string(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "128k".into(),
        "-pass".into(),
        "2".into(),
        "-passlogfile".into(),
        passlog.display().to_string(),
        output.display().to_string(),
    ]);
    args
}

/// The same command for a build of FFmpeg without x264 and x265 (they are GPL,
/// so the build that Lenswright downloads does not have them), best first.
/// H.264 always works; H.265 only with a graphics card, because the software
/// encoder in that build crashes.
pub fn without_x26x(args: &[String]) -> Vec<Vec<String>> {
    let Some(at) = args.iter().position(|a| a == "libx264" || a == "libx265") else {
        return Vec::new();
    };
    let mut quality = None;
    let mut fixed_rate = false;
    let mut rest = Vec::new();
    let mut all = args.iter().enumerate();
    while let Some((i, arg)) = all.next() {
        match arg.as_str() {
            "-crf" => quality = all.next().and_then(|(_, v)| v.parse::<u32>().ok()),
            "-preset" | "-pass" | "-passlogfile" => {
                all.next();
            }
            _ => {
                fixed_rate |= arg == "-b:v";
                rest.push((i, arg.clone()));
            }
        }
    }
    let with = |name: &str, options: &[&str]| {
        let mut out = Vec::new();
        for (i, arg) in &rest {
            if *i == at {
                out.push(name.to_string());
                if !fixed_rate {
                    out.extend(options.iter().map(|o| o.to_string()));
                }
            } else {
                out.push(arg.clone());
            }
        }
        out
    };
    if args[at] == "libx264" {
        // OpenH264 needs a higher number for a file of about the same size.
        let q = (quality.unwrap_or(23) + 7).min(51).to_string();
        return vec![with("libopenh264", &["-qmin", &q, "-qmax", &q])];
    }
    let q = quality.unwrap_or(28).min(51).to_string();
    vec![
        with("hevc_nvenc", &["-rc", "vbr", "-cq", &q, "-b:v", "0"]),
        with("hevc_amf", &["-rc", "cqp", "-qp_i", &q, "-qp_p", &q]),
        with("hevc_qsv", &["-global_quality", &q]),
    ]
}

/// Target video bitrate for a two-pass compression, in bits per second.
pub fn target_video_bitrate(duration_s: f64, target_size_mb: f64) -> Result<i64, String> {
    if duration_s <= 0.0 {
        return Err("Could not determine video duration".into());
    }
    let target_bits = target_size_mb * 1024.0 * 1024.0 * 8.0;
    let video = target_bits / duration_s - 128_000.0;
    Ok((video.max(100_000.0)) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_preset_builds_the_expected_command() {
        let args = convert_video_args(
            Path::new("in.mp4"),
            Path::new("out.mp4"),
            "mp4-h264",
            "720p",
            Some(1.0),
            Some(5.0),
        )
        .unwrap();
        assert_eq!(args[0], "-y");
        assert!(args.windows(2).any(|w| w[0] == "-c:v" && w[1] == "libx264"));
        assert!(args.windows(2).any(|w| w[0] == "-crf" && w[1] == "23"));
        assert!(args.windows(2).any(|w| w[0] == "-ss" && w[1] == "1"));
        assert!(args.windows(2).any(|w| w[0] == "-t" && w[1] == "4"));
        assert!(args.iter().any(|a| a.contains("scale=1280:720")));
        assert_eq!(args.last().unwrap(), "out.mp4");
    }

    #[test]
    fn a_build_without_x264_gets_another_encoder() {
        let build = |id| {
            convert_video_args(Path::new("a.mkv"), Path::new("b.mp4"), id, "", None, None).unwrap()
        };
        let other = without_x26x(&build("mp4-h264"));
        assert_eq!(other.len(), 1);
        let line = other[0].join(" ");
        assert!(line.contains("-c:v libopenh264 -qmin 30 -qmax 30 -c:a aac"));
        assert!(!line.contains("-crf") && !line.contains("-preset"));
        assert!(line.ends_with("b.mp4"));
        assert_eq!(without_x26x(&build("mp4-h265")).len(), 3);
        assert!(without_x26x(&build("webm")).is_empty());

        // A wanted size stays, in one pass.
        let pass2 = compress_pass2(
            Path::new("a"),
            Path::new("b.mp4"),
            Path::new("log"),
            900_000,
        );
        let line = without_x26x(&pass2)[0].join(" ");
        assert!(line.contains("-c:v libopenh264 -b:v 900000"));
        assert!(!line.contains("-pass") && !line.contains("-qmin"));
    }

    #[test]
    fn unknown_preset_is_an_error() {
        assert!(
            convert_video_args(Path::new("a"), Path::new("b"), "nope", "", None, None).is_err()
        );
        assert!(convert_audio_args(Path::new("a"), Path::new("b"), "nope", None, None).is_err());
        assert!(convert_image_args(Path::new("a"), Path::new("b"), "nope").is_err());
    }

    #[test]
    fn audio_preset_sets_codec_and_sample_rate() {
        let args = convert_audio_args(
            Path::new("a.wav"),
            Path::new("b.wav"),
            "wav-16k",
            None,
            None,
        )
        .unwrap();
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-c:a" && w[1] == "pcm_s16le"));
        assert!(args.windows(2).any(|w| w[0] == "-ar" && w[1] == "16000"));
        assert!(args.windows(2).any(|w| w[0] == "-ac" && w[1] == "1"));
        assert!(!args.iter().any(|a| a == "-t"));
    }

    #[test]
    fn audio_trim_adds_start_and_duration_once() {
        let args = convert_audio_args(
            Path::new("a.wav"),
            Path::new("b.mp3"),
            "mp3-128",
            Some(2.0),
            Some(6.0),
        )
        .unwrap();
        assert_eq!(args.iter().filter(|a| *a == "-ss").count(), 1);
        assert_eq!(args.iter().filter(|a| *a == "-t").count(), 1);
        assert!(args.windows(2).any(|w| w[0] == "-t" && w[1] == "4"));
    }

    #[test]
    fn image_preset_uses_one_frame() {
        let args = convert_image_args(Path::new("a.png"), Path::new("b.jpg"), "jpg-95").unwrap();
        assert!(args.windows(2).any(|w| w[0] == "-frames:v" && w[1] == "1"));
        assert!(args.windows(2).any(|w| w[0] == "-q:v" && w[1] == "2"));
    }

    #[test]
    fn extract_audio_formats_map_to_codecs() {
        let wav = extract_audio_args(Path::new("v.mp4"), Path::new("a.wav"), "wav");
        assert!(wav
            .windows(2)
            .any(|w| w[0] == "-c:a" && w[1] == "pcm_s16le"));
        let mp3 = extract_audio_args(Path::new("v.mp4"), Path::new("a.mp3"), "mp3");
        assert!(mp3
            .windows(2)
            .any(|w| w[0] == "-c:a" && w[1] == "libmp3lame"));
        assert!(mp3.iter().any(|a| a == "-vn"));
    }

    #[test]
    fn video_scale_is_bounded_and_uses_lanczos() {
        let args = video_scale_args(Path::new("in.mp4"), Path::new("out.mp4"), 2);
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-vf" && w[1] == "scale=iw*2:ih*2:flags=lanczos"));
        let clamped = video_scale_args(Path::new("in.mp4"), Path::new("out.mp4"), 99);
        assert!(clamped
            .windows(2)
            .any(|w| w[0] == "-vf" && w[1] == "scale=iw*4:ih*4:flags=lanczos"));
    }

    #[test]
    fn bitrate_has_a_floor_and_needs_duration() {
        assert_eq!(target_video_bitrate(10.0, 10.0).unwrap(), 8_260_608);
        assert_eq!(target_video_bitrate(10_000.0, 1.0).unwrap(), 100_000);
        assert!(target_video_bitrate(0.0, 10.0).is_err());
    }

    #[test]
    fn presets_json_has_every_group() {
        let json = presets_json();
        for key in ["video", "audio", "image", "resize"] {
            assert!(
                json[key].as_array().map(|a| !a.is_empty()).unwrap_or(false),
                "{key}"
            );
        }
    }
}
