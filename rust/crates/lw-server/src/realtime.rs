//! OpenAI-style realtime transcription WebSocket (`/v1/realtime`).
//!
//! The client sends `session.update`, base64 PCM16 `input_audio_buffer.append`,
//! `input_audio_buffer.commit` and `session.finish`. Commits are transcribed
//! with whisper.cpp, which is the engine this server already uses for file
//! uploads; no model is loaded per socket, only per commit.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use serde_json::{json, Value};

use crate::audio::{find_whisper_model, whisper_args};
use crate::{ApiError, AppState};

const TARGET_RATE: u32 = 16_000;

/// Convert interleaved PCM16 to mono 16 kHz PCM16 with linear interpolation.
/// `from == 0` is treated as the default 24 kHz client rate.
pub fn resample_pcm16(pcm: &[u8], from: u32) -> Vec<u8> {
    let from = if from == 0 { 24_000 } else { from };
    if from == TARGET_RATE || pcm.len() < 4 {
        return pcm.to_vec();
    }
    let samples: Vec<i16> = pcm
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
        .collect();
    if samples.is_empty() {
        return Vec::new();
    }
    let out_len = (samples.len() as u64 * TARGET_RATE as u64 / from as u64).max(1) as usize;
    let ratio = from as f64 / TARGET_RATE as f64;
    let mut out = Vec::with_capacity(out_len * 2);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let left = pos.floor() as usize;
        let frac = pos - left as f64;
        let a = samples[left.min(samples.len() - 1)] as f64;
        let b = samples[(left + 1).min(samples.len() - 1)] as f64;
        let value = (a + (b - a) * frac)
            .round()
            .clamp(i16::MIN as f64, i16::MAX as f64) as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// A minimal mono 16-bit WAV container. whisper.cpp reads WAV directly, so the
/// realtime path never needs ffmpeg.
pub fn wav_bytes(pcm: &[u8], rate: u32) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM header size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Map OpenAI model aliases to a whisper.cpp model name.
pub fn normalize_model(requested: &str) -> String {
    let wanted = requested.trim().to_ascii_lowercase();
    match wanted.as_str() {
        ""
        | "whisper-1"
        | "gpt-4o-transcribe"
        | "gpt-4o-mini-transcribe"
        | "gpt-realtime-whisper" => "turbo".into(),
        "tiny" | "tiny.en" | "base" | "base.en" | "small" | "small.en" | "medium" | "medium.en"
        | "turbo" | "large" | "large-v1" | "large-v2" | "large-v3" | "large-v3-turbo" => wanted,
        _ => "turbo".into(),
    }
}

pub async fn transcribe_pcm(
    state: &AppState,
    pcm: &[u8],
    rate: u32,
    requested: &str,
    language: &str,
) -> Result<String, String> {
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| "engine gate closed".to_string())?;
    let cli = state
        .whisper_cli_path()
        .ok_or_else(|| crate::engine_missing("whisper-cpp").message())?;
    let model = find_whisper_model(&state.models_dir, requested)
        .ok_or_else(|| crate::model_missing("audio").message())?;
    let _running = state.active.start("whisper.cpp", &model);
    let audio = resample_pcm16(pcm, rate);
    if audio.is_empty() {
        return Ok(String::new());
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let wav = std::env::temp_dir().join(format!("lenswright-rt-{stamp}.wav"));
    let prefix = std::env::temp_dir().join(format!("lenswright-rt-{stamp}"));
    std::fs::write(&wav, wav_bytes(&audio, TARGET_RATE)).map_err(|e| e.to_string())?;
    let language = if language.trim().is_empty() {
        "auto"
    } else {
        language
    };
    let args = whisper_args(&model, &wav, language, false, &prefix);
    let result = lw_engine::run(&cli, &args, &[], state.timeout).await;
    let _ = std::fs::remove_file(&wav);
    let txt = prefix.with_extension("txt");
    let text = std::fs::read_to_string(&txt).unwrap_or_default();
    let _ = std::fs::remove_file(&txt);
    let _ = std::fs::remove_file(prefix.with_extension("srt"));
    match result {
        Ok(out) if !out.success() => Err(out.error_detail()),
        Ok(_) => {
            // Nobody spoke: that is not a failure.
            Ok(text.trim().to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

pub async fn socket(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    // A browser page can open a WebSocket to localhost even though CORS does
    // not apply; reject foreign origins before upgrading.
    if !crate::origin::handshake_allowed(&headers) {
        return (StatusCode::FORBIDDEN, "cross-origin websocket").into_response();
    }
    ws.on_upgrade(move |socket| handle(socket, state))
        .into_response()
}

fn item_id() -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("item_{:012x}", stamp & 0xffff_ffff_ffff)
}

async fn send(socket: &mut WebSocket, value: Value) {
    let _ = socket.send(Message::Text(value.to_string().into())).await;
}

async fn handle(mut socket: WebSocket, state: AppState) {
    let mut buf: Vec<u8> = Vec::new();
    let mut rate: u32 = 24_000;
    let mut model = "turbo".to_string();
    let mut language = String::new();

    while let Some(Ok(message)) = socket.recv().await {
        let text = match message {
            Message::Text(text) => text.to_string(),
            Message::Close(_) => break,
            _ => continue,
        };
        let Ok(msg) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        match msg.get("type").and_then(|t| t.as_str()).unwrap_or("") {
            "session.update" => {
                let session = msg.get("session").cloned().unwrap_or_else(|| json!({}));
                let audio = session.get("audio").cloned().unwrap_or_else(|| json!({}));
                let input = audio.get("input").cloned().unwrap_or_else(|| json!({}));
                let announced = input
                    .get("format")
                    .and_then(|f| f.get("rate"))
                    .or_else(|| session.get("sample_rate"))
                    .and_then(|r| r.as_u64())
                    .unwrap_or(rate as u64);
                rate = announced.clamp(1, 384_000) as u32;
                let transcription = input
                    .get("transcription")
                    .or_else(|| session.get("input_audio_transcription"));
                if let Some(name) = transcription
                    .and_then(|t| t.get("model"))
                    .and_then(|m| m.as_str())
                {
                    // An installed model by its own name, otherwise an alias.
                    let own = crate::catalogue::find_inside(&state.models_dir, name.trim());
                    model = if own.is_some() {
                        name.trim().to_string()
                    } else {
                        normalize_model(name)
                    };
                }
                if let Some(lang) = transcription
                    .and_then(|t| t.get("language"))
                    .or_else(|| session.get("language"))
                    .and_then(|l| l.as_str())
                {
                    language = lang.to_string();
                }
                send(
                    &mut socket,
                    json!({"type": "session.updated", "session": session}),
                )
                .await;
            }
            "input_audio_buffer.append" => {
                let audio = msg.get("audio").and_then(|a| a.as_str()).unwrap_or("");
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(audio) {
                    buf.extend_from_slice(&bytes);
                }
            }
            "input_audio_buffer.clear" => buf.clear(),
            "input_audio_buffer.commit" => {
                let id = item_id();
                send(
                    &mut socket,
                    json!({"type": "input_audio_buffer.committed", "item_id": id}),
                )
                .await;
                let raw = std::mem::take(&mut buf);
                let seconds = (raw.len() as f64 / 2.0 / rate.max(1) as f64 * 100.0).round() / 100.0;
                match transcribe_pcm(&state, &raw, rate, &model, &language).await {
                    Ok(text) => {
                        send(
                            &mut socket,
                            json!({
                                "type": "conversation.item.input_audio_transcription.completed",
                                "item_id": id,
                                "content_index": 0,
                                "transcript": text,
                                "usage": {"type": "duration", "seconds": seconds},
                            }),
                        )
                        .await;
                    }
                    Err(error) => {
                        send(
                            &mut socket,
                            json!({
                                "type": "conversation.item.input_audio_transcription.failed",
                                "item_id": id,
                                "error": {"type": "server_error", "message": error.chars().take(300).collect::<String>()},
                            }),
                        )
                        .await;
                    }
                }
            }
            "session.finish" | "session.close" => {
                send(&mut socket, json!({"type": "session.finished"})).await;
                break;
            }
            _ => {}
        }
    }
}

/// HTTP fallback used when a client opens the socket without an upgrade.
pub async fn not_a_socket() -> Result<axum::Json<Value>, ApiError> {
    Err(ApiError::BadRequest(
        "this endpoint speaks WebSocket; connect with a realtime client".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_aliases_fall_back_to_turbo() {
        assert_eq!(normalize_model(""), "turbo");
        assert_eq!(normalize_model("whisper-1"), "turbo");
        assert_eq!(normalize_model("gpt-4o-transcribe"), "turbo");
        assert_eq!(normalize_model("unknown-model"), "turbo");
        assert_eq!(normalize_model("tiny"), "tiny");
        assert_eq!(normalize_model("large-v3"), "large-v3");
    }

    #[test]
    fn wav_header_is_valid_mono_16_bit() {
        let wav = wav_bytes(&[1, 0, 2, 0], 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1);
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1);
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            16_000
        );
        assert_eq!(u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]), 4);
        assert_eq!(wav.len(), 48);
    }

    #[test]
    fn resampling_halves_sample_count_and_keeps_16k() {
        let pcm = vec![0u8; 48_000 * 2];
        assert_eq!(resample_pcm16(&pcm, 48_000).len(), 16_000 * 2);
        assert_eq!(resample_pcm16(&pcm, 16_000).len(), 48_000 * 2);
        assert!(resample_pcm16(&[], 24_000).is_empty());
        assert_eq!(resample_pcm16(&[1, 0], 0).len(), 2);
    }
}
