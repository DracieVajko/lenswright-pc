use std::path::{Path, PathBuf};
use std::time::Instant;

use axum::extract::{Multipart, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::Json;
use lw_engine::{run, run_watched, CommandOutput};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::media::read_upload;
use crate::{speech, ApiError, AppState};

fn stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Find a whisper.cpp GGML model: the file or model folder that `requested`
/// names, else a file with that in its name, else the largest one.
pub fn find_whisper_model(root: &Path, requested: &str) -> Option<PathBuf> {
    let requested = requested.trim();
    if let Some(named) = crate::catalogue::find_inside(root, requested) {
        if named.is_file() {
            return Some(named);
        }
        // An installed model is a folder with the id as its name.
        if let Some(model) = largest(whisper_files(&named)) {
            return Some(model);
        }
    }
    let files = whisper_files(root);
    let key = requested.to_ascii_lowercase();
    let key = key.strip_prefix("whisper-").unwrap_or(&key);
    let file_name = |p: &PathBuf| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    };
    if !key.is_empty() {
        // The shortest name, so that "large-v3" is not "large-v3-turbo".
        let found = files
            .iter()
            .filter(|p| file_name(p).contains(key))
            .min_by_key(|p| file_name(p).len());
        if let Some(found) = found {
            return Some(found.clone());
        }
    }
    largest(files)
}

fn whisper_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = walk(dir, 0).unwrap_or_default();
    files.retain(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("ggml-") && n.ends_with(".bin"))
    });
    files
}

fn largest(files: Vec<PathBuf>) -> Option<PathBuf> {
    files
        .into_iter()
        .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
}

fn walk(dir: &Path, depth: usize) -> Option<Vec<PathBuf>> {
    if depth > 8 || !dir.is_dir() {
        return None;
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            if let Some(mut nested) = walk(&path, depth + 1) {
                out.append(&mut nested);
            }
        } else {
            out.push(path);
        }
    }
    Some(out)
}

pub fn whisper_args(
    model: &Path,
    wav: &Path,
    language: &str,
    translate: bool,
    out_prefix: &Path,
) -> Vec<String> {
    let mut args = vec![
        "-m".to_string(),
        model.display().to_string(),
        "-f".to_string(),
        wav.display().to_string(),
        "-l".to_string(),
        language.to_string(),
        // Not `-nt`: without time stamps Whisper skipped a fifth of the words.
        // Text of the previous window as context lets one mistake repeat for minutes.
        "-mc".to_string(),
        "0".to_string(),
        "-otxt".to_string(),
        "-osrt".to_string(),
        "-of".to_string(),
        out_prefix.display().to_string(),
    ];
    if translate {
        args.push("-tr".into());
    }
    args
}

pub fn wav_normalize_args(input: &Path, output: &Path) -> Vec<String> {
    vec![
        "-y".into(),
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-i".into(),
        input.display().to_string(),
        "-ar".into(),
        "16000".into(),
        "-ac".into(),
        "1".into(),
        "-c:a".into(),
        "pcm_s16le".into(),
        output.display().to_string(),
    ]
}

/// Voices installed in the system: name and language.
fn parse_voices(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_end();
            if let Some((name, language)) = line.split_once('\t') {
                return Some((name.trim().to_string(), language.trim().to_string()));
            }
            // macOS `say -v ?`: "Laura               sk_SK    # Ahoj! ..."
            let (left, _) = line.split_once('#')?;
            let (name, language) = left.trim_end().rsplit_once(char::is_whitespace)?;
            Some((name.trim().to_string(), language.replace('_', "-")))
        })
        .filter(|(name, _)| !name.is_empty())
        .collect()
}

/// Voices of espeak-ng, a table with the language in the second column.
fn parse_espeak(text: &str) -> Vec<(String, String)> {
    text.lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().nth(1))
        .map(|language| (language.to_string(), language.to_string()))
        .collect()
}

async fn system_voices() -> Vec<(String, String)> {
    let limit = std::time::Duration::from_secs(20);
    let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    let (program, args) = if cfg!(windows) {
        let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; \
            (New-Object System.Speech.Synthesis.SpeechSynthesizer).GetInstalledVoices() | \
            Where-Object Enabled | ForEach-Object { \"$($_.VoiceInfo.Name)`t$($_.VoiceInfo.Culture)\" }";
        ("powershell", args(&["-NoProfile", "-Command", script]))
    } else if cfg!(target_os = "macos") {
        ("say", args(&["-v", "?"]))
    } else {
        ("espeak-ng", args(&["--voices"]))
    };
    match run(Path::new(program), &args, &[], limit).await {
        Ok(out) if out.success() && program == "espeak-ng" => parse_espeak(&out.stdout),
        Ok(out) if out.success() => parse_voices(&out.stdout),
        _ => Vec::new(),
    }
}

pub async fn voices(State(state): State<AppState>) -> Json<Value> {
    let mut voices = vec![json!({"id": "system", "label": "System voice", "source": "device"})];
    voices.extend(system_voices().await.into_iter().map(|(name, language)| {
        json!({"id": name, "label": name, "language": language, "source": "device"})
    }));
    if state.voice_cli_path().is_some() {
        voices.extend(
            speech::voice_models(&state.models_dir)
                .into_iter()
                .map(|id| {
                    let ready = crate::models::ready_models();
                    let label = ready
                        .iter()
                        .find(|m| m["id"] == id.as_str())
                        .and_then(|m| m["name"].as_str())
                        .unwrap_or(&id);
                    json!({"id": id, "label": label, "source": "model"})
                }),
        );
    }
    Json(json!({
        "voices": voices,
        "supports_clone": false,
        "reason": "The voices of this system and downloaded voice models are used. Copying a voice is not supported.",
        "emotions": [],
        "engine": "system-tts",
    }))
}

pub(crate) struct Transcript {
    pub text: String,
    pub srt: String,
    pub model: String,
    pub engine: &'static str,
    /// Length of the recording.
    pub seconds: f64,
    /// Why the work ended early; the text then covers only the beginning.
    pub stopped: Option<String>,
}

impl Transcript {
    /// The whole recording, or an error for callers that cannot use a part.
    pub fn whole(self) -> Result<Self, ApiError> {
        match self.stopped {
            Some(reason) => Err(ApiError::Unavailable(reason)),
            None => Ok(self),
        }
    }
}

/// Why an engine did not finish, with the way out when it was the time limit.
fn stop_reason(result: &CommandOutput, limit: std::time::Duration) -> String {
    if result.timed_out {
        format!(
            "The transcription did not finish within the time limit ({} min). Choose a smaller model or raise the time limit in Settings.",
            limit.as_secs().div_ceil(60)
        )
    } else {
        result.error_detail()
    }
}

/// What does the work: the program, the model, and the second file of a Qwen model.
fn speech_tools(
    state: &AppState,
    requested: &str,
    translate: bool,
) -> Result<(PathBuf, PathBuf, Option<PathBuf>), ApiError> {
    let qwen = crate::speech::qwen_pair(&state.models_dir, requested);
    let (cli, model) = match &qwen {
        Some((model, _)) => (
            state
                .les_cli_path()
                .ok_or_else(|| crate::engine_missing("llama-cpp"))?,
            model.clone(),
        ),
        None => (
            state
                .whisper_cli_path()
                .ok_or_else(|| crate::engine_missing("whisper-cpp"))?,
            find_whisper_model(&state.models_dir, requested)
                .ok_or_else(|| crate::model_missing("audio"))?,
        ),
    };
    if qwen.is_some() && translate {
        return Err(ApiError::BadRequest(
            "Qwen3-ASR cannot translate. Choose a Whisper model.".into(),
        ));
    }
    Ok((cli, model, qwen.map(|(_, mmproj)| mmproj)))
}

/// Tell the job how far the transcription is. Never 100: that is the end.
fn heard(state: &AppState, job: Option<&str>, done: f64, whole: f64, text: String) {
    let Some(job) = job else { return };
    let percent = (done / whole.max(0.1) * 100.0).clamp(0.0, 99.0) as u64;
    state.jobs.update(job, |job| {
        job.percent = percent;
        job.message = "transcribing".into();
        job.text = text;
    });
}

/// Turn one audio or video file into text; `job` is told how far it is.
pub(crate) async fn transcribe_file(
    state: &AppState,
    input: &Path,
    requested: &str,
    language: &str,
    translate: bool,
    job: Option<&str>,
) -> Result<Transcript, ApiError> {
    let say = |message: &str| {
        if let Some(job) = job {
            state.jobs.update(job, |job| job.message = message.into());
        }
    };
    say("waiting");
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("engine gate closed".into()))?;
    let (cli, model, mmproj) = speech_tools(state, requested, translate)?;
    say("reading the recording");
    // Removed with everything in it when the work ends or is stopped.
    let work = WorkFolder::new().map_err(|e| ApiError::Internal(e.to_string()))?;
    let wav = work.0.join("sound.wav");
    let convert = run(
        &state.ffmpeg_path(),
        &wav_normalize_args(input, &wav),
        &[],
        std::time::Duration::from_secs(300),
    )
    .await;
    match convert {
        Ok(out) if out.success() => {}
        Ok(out) => {
            return Err(ApiError::BadRequest(format!(
                "This file has no sound that can be read. {}",
                out.error_detail()
            )));
        }
        Err(_) => return Err(crate::engine_missing("ffmpeg")),
    }
    let name = model
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    // 16 kHz, one channel, two bytes a sample.
    let seconds = std::fs::metadata(&wav).map_or(0, |m| m.len()) as f64 / 32_000.0;
    heard(state, job, 0.0, seconds, String::new());
    let running = state.active.start(
        if mmproj.is_some() {
            "llama.cpp"
        } else {
            "whisper.cpp"
        },
        &model,
    );
    let (text, srt, stopped) = match &mmproj {
        Some(mmproj) => qwen_transcript(state, &cli, &model, mmproj, &wav, &work.0, job).await?,
        None => {
            let language = if language.trim().is_empty() {
                "auto"
            } else {
                language
            };
            let prefix = work.0.join("text");
            let args = whisper_args(&model, &wav, language, translate, &prefix);
            let result = run_watched(&cli, &args, &[], state.timeout, |printed| {
                if printed.ends_with(b"\n") {
                    let (text, srt) =
                        crate::speech::whisper_lines(&String::from_utf8_lossy(printed));
                    if let Some((_, end, _)) = crate::speech::segments(&srt).last() {
                        heard(state, job, *end, seconds, text);
                    }
                }
            })
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
            if !result.success() {
                let reason = stop_reason(&result, state.timeout);
                let (text, srt) = crate::speech::whisper_lines(&result.stdout);
                if text.is_empty() {
                    return Err(ApiError::Unavailable(reason));
                }
                let tidy = crate::speech::collapse_repeats;
                return Ok(Transcript {
                    text: tidy(&text),
                    srt: tidy(&srt),
                    model: name,
                    engine: "whisper.cpp",
                    seconds,
                    stopped: Some(reason),
                });
            }
            let read = |ext: &str| {
                let bytes = std::fs::read(prefix.with_extension(ext)).unwrap_or_default();
                crate::speech::collapse_repeats(&String::from_utf8_lossy(&bytes))
            };
            (read("txt"), read("srt"), None)
        }
    };
    drop(running);
    if text.trim().is_empty() {
        return Err(ApiError::Unavailable(
            "No speech was found in the recording.".into(),
        ));
    }
    Ok(Transcript {
        text: text.trim().to_string(),
        srt,
        model: name,
        engine: if mmproj.is_some() {
            "llama.cpp"
        } else {
            "whisper.cpp"
        },
        seconds,
        stopped,
    })
}

struct WorkFolder(PathBuf);

impl WorkFolder {
    fn new() -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("lenswright-asr-{}", stamp()));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Qwen3-ASR hears one part at a time; it has no time stamps of its own, so a
/// subtitle covers a whole part.
async fn qwen_transcript(
    state: &AppState,
    cli: &Path,
    model: &Path,
    mmproj: &Path,
    wav: &Path,
    work: &Path,
    job: Option<&str>,
) -> Result<(String, String, Option<String>), ApiError> {
    let samples = std::fs::read(wav)
        .ok()
        .and_then(|bytes| speech::wav_samples(&bytes))
        .ok_or_else(|| ApiError::Internal("the converted sound cannot be read".into()))?;
    let (mut texts, mut srt) = (Vec::new(), String::new());
    for part in speech::plan_parts(&samples, speech::QWEN_PART_SECONDS, 15) {
        let file = work.join("part.wav");
        std::fs::write(&file, speech::wav_bytes(&samples[part.clone()]))
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        let result = run(
            cli,
            &speech::qwen_args(model, mmproj, &file),
            &[],
            state.timeout,
        )
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;
        if !result.success() {
            let reason = stop_reason(&result, state.timeout);
            if texts.is_empty() {
                return Err(ApiError::Unavailable(reason));
            }
            return Ok((texts.join("\n"), srt, Some(reason)));
        }
        let text = speech::collapse_repeats(&speech::qwen_text(&result.stdout));
        if text.is_empty() {
            continue;
        }
        let time = |sample: usize| speech::srt_time(sample as f64 / 16_000.0);
        srt.push_str(&format!(
            "{}\n{} --> {}\n{text}\n\n",
            texts.len() + 1,
            time(part.start),
            time(part.end)
        ));
        texts.push(text);
        let (done, whole) = (part.end as f64, samples.len() as f64);
        heard(state, job, done, whole, texts.join("\n"));
    }
    Ok((texts.join("\n"), srt, None))
}

/// How the client wants its transcript; the same words as on Android.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Format {
    /// Name for the saved files.
    files: &'static str,
    /// Answer with the text itself instead of JSON.
    plain: bool,
    segments: bool,
}

fn format_of(output: &str, response: &str) -> Format {
    let wanted = if output.is_empty() { response } else { output };
    let files = match wanted.to_ascii_lowercase().as_str() {
        "txt" | "text" => "txt",
        "md" => "md",
        "srt" => "srt",
        "vtt" => "vtt",
        "both" => "both",
        _ => "json",
    };
    Format {
        files,
        plain: !matches!(files, "json" | "both"),
        segments: files == "both" || response.eq_ignore_ascii_case("verbose_json"),
    }
}

async fn transcribe_impl(
    state: &AppState,
    mp: Multipart,
    translate: bool,
) -> Result<Response, ApiError> {
    let up = read_upload(mp).await?;
    let format = format_of(
        &up.field("output_format", ""),
        &up.field("response_format", ""),
    );
    let background = matches!(
        up.field("background", "").to_ascii_lowercase().as_str(),
        "true" | "1" | "yes" | "on"
    );
    // Say it now, not in a job that somebody may never look at.
    let (_, model, _) = speech_tools(state, &up.field("model", ""), translate)?;
    let job = state
        .jobs
        .start_as("transcribe", &up.field("request_id", ""));
    state
        .jobs
        .update(&job, |entry| entry.source = up.filename.clone());
    if background {
        let answer = json!({
            "id": job, "request_id": job, "state": "running",
            "model": model.file_name().map(|n| n.to_string_lossy().into_owned()),
            "job_url": format!("/v1/jobs/{job}"),
        });
        let state = state.clone();
        tokio::spawn(async move {
            // The job itself remembers how it ended.
            let _ = transcribe_job(&state, up, translate, format, &job).await;
        });
        return Ok((axum::http::StatusCode::ACCEPTED, Json(answer)).into_response());
    }
    let answer = transcribe_job(state, up, translate, format, &job).await?;
    if !format.plain {
        return Ok(Json(answer).into_response());
    }
    let path = answer["outputs"][0]["path"].as_str().unwrap_or("");
    let body = state
        .outputs
        .path_for(path)
        .and_then(|file| std::fs::read(file).ok())
        .ok_or_else(|| ApiError::Internal("the transcript was not saved".into()))?;
    let mut response =
        ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], body).into_response();
    // Header values are ASCII only, a name may not be.
    let path: String = path
        .bytes()
        .map(|b| match b {
            b'/' | b'.' | b'-' | b'_' => char::from(b).to_string(),
            _ if b.is_ascii_alphanumeric() => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    if let Ok(value) = path.parse() {
        response.headers_mut().insert("x-output-path", value);
    }
    Ok(response)
}

/// Do the work of a transcription job and write the result into it.
async fn transcribe_job(
    state: &AppState,
    up: crate::media::Upload,
    translate: bool,
    format: Format,
    job: &str,
) -> Result<Value, ApiError> {
    let started = Instant::now();
    let language = up.field("language", "auto");
    let requested = up.field("model", "");
    let result = crate::job_work(
        state,
        job,
        transcribe_file(
            state,
            &up.file_path,
            &requested,
            &language,
            translate,
            Some(job),
        ),
    )
    .await;
    // The name of the recording, so the transcript can be found among the others.
    let name = Path::new(&up.filename)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    // The same ending as on Android; cut first so that a long name keeps it.
    let partial = || format!("{}-partial", name.chars().take(70).collect::<String>());
    let done = match result {
        Ok(done) => done,
        Err(error) => {
            // Stopped by the user: keep what is ready.
            let text = state.jobs.get(job).map(|job| job.text).unwrap_or_default();
            if state.jobs.is_cancelled(job) && !text.trim().is_empty() {
                let extra = json!({"engine": "partial", "language": language});
                match state
                    .outputs
                    .store_named("text", "txt", text.as_bytes(), &partial(), &extra)
                {
                    Ok(row) => state.jobs.update(job, |job| job.outputs = vec![row]),
                    Err(e) => tracing::warn!("the partial transcript was not saved: {e}"),
                }
            }
            state.jobs.finish(job, "error", &error.message());
            return Err(error);
        }
    };
    let elapsed = started.elapsed().as_secs_f64();
    let extra = json!({
        "elapsed": elapsed,
        "engine": done.engine,
        "model": done.model,
        "language": language,
        "task": if translate { "translate" } else { "transcribe" },
    });
    let name = if done.stopped.is_some() {
        partial()
    } else {
        name.clone()
    };
    let mut outputs = Vec::new();
    for ext in crate::speech::output_files(format.files) {
        let data = match *ext {
            "srt" => done.srt.clone(),
            "vtt" => crate::speech::vtt(&done.srt),
            _ => done.text.clone(),
        };
        match state
            .outputs
            .store_named("text", ext, data.as_bytes(), &name, &extra)
        {
            Ok(row) => outputs.push(row),
            Err(e) => {
                let error = ApiError::Internal(format!("The transcript could not be saved: {e}"));
                // The text is still in the job.
                state.jobs.update(job, |job| job.text = done.text.clone());
                state.jobs.finish(job, "error", &error.message());
                return Err(error);
            }
        }
    }
    if let Some(reason) = &done.stopped {
        let files: Vec<&str> = outputs.iter().filter_map(|o| o["name"].as_str()).collect();
        let reason = format!(
            "{reason} The part written so far is saved: {}",
            files.join(", ")
        );
        state.jobs.update(job, |job| {
            job.text = done.text.clone();
            job.outputs = outputs;
        });
        state.jobs.finish(job, "error", &reason);
        return Err(ApiError::Unavailable(reason));
    }
    let segments: Vec<Value> = if format.segments {
        crate::speech::segments(&done.srt)
            .into_iter()
            .map(|(start, end, text)| json!({"start": start, "end": end, "text": text}))
            .collect()
    } else {
        Vec::new()
    };
    let answer = json!({
        "text": done.text,
        "engine": done.engine,
        "model": done.model,
        "requested_model": requested,
        "language": language,
        "duration": done.seconds,
        "elapsed": elapsed,
        "segments": segments,
        "outputs": outputs,
        "request_id": job,
    });
    state.jobs.update(job, |job| {
        job.text = done.text.clone();
        job.outputs = outputs;
        job.result = answer.clone();
    });
    state.jobs.finish(job, "done", "");
    Ok(answer)
}

pub async fn transcribe(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Response, ApiError> {
    transcribe_impl(&state, mp, false).await
}

pub async fn translate(State(state): State<AppState>, mp: Multipart) -> Result<Response, ApiError> {
    transcribe_impl(&state, mp, true).await
}

#[derive(Debug, Deserialize)]
pub struct SpeechRequest {
    #[serde(alias = "text")]
    pub input: String,
    #[serde(default)]
    pub voice: String,
    /// A voice model can be named here too, as OpenAI clients do.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub language: String,
    #[serde(default = "default_speed")]
    pub speed: f32,
}

fn default_speed() -> f32 {
    1.0
}

/// PowerShell script for the Windows built-in voice. Text travels through a
/// UTF-8 file so no user text is ever interpolated into the script.
pub fn windows_tts_script(text_file: &Path, out: &Path, rate: i32, voice: &str) -> String {
    // PowerShell also ends a string at the typographic quotes.
    let escape = |text: &str| {
        text.chars()
            .flat_map(|c| {
                let twice = matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}');
                std::iter::repeat_n(c, if twice { 2 } else { 1 })
            })
            .collect::<String>()
    };
    let quote = |p: &Path| escape(&p.display().to_string());
    let select = if voice.is_empty() {
        String::new()
    } else {
        format!("$s.SelectVoice('{}')\r\n", escape(voice))
    };
    format!(
        "Add-Type -AssemblyName System.Speech\r\n\
         $s = New-Object System.Speech.Synthesis.SpeechSynthesizer\r\n\
         $s.Rate = {rate}\r\n\
         {select}\
         $text = Get-Content -Raw -Encoding UTF8 -LiteralPath '{text}'\r\n\
         $s.SetOutputToWaveFile('{out}')\r\n\
         $s.Speak($text)\r\n\
         $s.Dispose()\r\n",
        text = quote(text_file),
        out = quote(out),
    )
}

pub fn espeak_args(text_file: &Path, out: &Path, speed: f32, voice: &str) -> Vec<String> {
    let wpm = (120.0 * speed.clamp(0.5, 2.0)).round() as i64;
    let mut args = vec![
        "-f".into(),
        text_file.display().to_string(),
        "-w".into(),
        out.display().to_string(),
        "-s".into(),
        wpm.to_string(),
    ];
    if !voice.is_empty() {
        args.extend(["-v".into(), voice.to_string()]);
    }
    args
}

/// The voice model a request names, or `None` for a voice of the system.
fn wanted_voice_model(state: &AppState, req: &SpeechRequest) -> Result<Option<String>, ApiError> {
    for name in [req.voice.trim(), req.model.trim()] {
        if speech::voice_pair(&state.models_dir, name).is_some() {
            return Ok(Some(name.to_string()));
        }
        let known = |m: &&Value| m["id"] == name && m["kind"] == "tts";
        if crate::models::ready_models().iter().any(|m| known(&m)) {
            return Err(crate::model_missing("tts"));
        }
    }
    Ok(None)
}

/// Read a text with a voice model, one part after another.
async fn model_speech(
    state: &AppState,
    id: &str,
    req: &SpeechRequest,
) -> Result<Vec<u8>, ApiError> {
    let internal = |e: std::io::Error| ApiError::Internal(e.to_string());
    let cli = state
        .voice_cli_path()
        .ok_or_else(|| crate::engine_missing("llama-cpp"))?;
    let pair =
        speech::voice_pair(&state.models_dir, id).ok_or_else(|| crate::model_missing("tts"))?;
    let _permit = state
        .engine_gate
        .acquire()
        .await
        .map_err(|_| ApiError::Internal("engine gate closed".into()))?;
    let _running = state.active.start("llama.cpp", &pair.0);
    let work = WorkFolder::new().map_err(internal)?;
    let texts = speech::mark_speakers(&pair.0, speech::voice_parts(&req.input));
    let mut sounds: Vec<PathBuf> = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let text_file = work.0.join(format!("{index}.txt"));
        let out = work.0.join(format!("{index}.wav"));
        tokio::fs::write(&text_file, text).await.map_err(internal)?;
        let like = sounds
            .first()
            .filter(|_| speech::voice_changes(&pair.0))
            .map(|sound| (sound.as_path(), texts[0].as_str()));
        let args = speech::voice_args(&pair, &text_file, &out, like);
        let result = run(&cli, &args, &[], state.timeout)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        if !result.success() || !out.is_file() {
            return Err(ApiError::Unavailable(format!(
                "The voice model did not finish. {}",
                result.error_detail()
            )));
        }
        sounds.push(out);
    }
    let mut out = sounds[0].clone();
    if sounds.len() > 1 || (req.speed - 1.0).abs() > 0.01 {
        out = work.0.join("whole.wav");
        let args = speech::join_args(&sounds, req.speed, &out);
        let result = run(&state.ffmpeg_path(), &args, &[], state.timeout)
            .await
            .map_err(|_| crate::engine_missing("ffmpeg"))?;
        if !result.success() {
            return Err(ApiError::Unavailable(result.error_detail()));
        }
    }
    tokio::fs::read(&out).await.map_err(internal)
}

pub async fn speech(
    State(state): State<AppState>,
    Json(req): Json<SpeechRequest>,
) -> Result<Response, ApiError> {
    if req.input.trim().is_empty() {
        return Err(ApiError::BadRequest("input is required".into()));
    }
    if let Some(id) = wanted_voice_model(&state, &req)? {
        let bytes = model_speech(&state, &id, &req).await?;
        return Ok(([(header::CONTENT_TYPE, "audio/wav")], bytes).into_response());
    }
    // Only a voice that is really installed; the name goes to a program.
    let voice = match req.voice.trim() {
        "" | "system" => String::new(),
        name => system_voices()
            .await
            .into_iter()
            .map(|(installed, _)| installed)
            .find(|installed| installed == name)
            .ok_or_else(|| {
                ApiError::BadRequest(format!("The voice \"{name}\" is not installed."))
            })?,
    };
    let stamp = stamp();
    let text_file = std::env::temp_dir().join(format!("lenswright-tts-{stamp}.txt"));
    let out = std::env::temp_dir().join(format!("lenswright-tts-{stamp}.wav"));
    tokio::fs::write(&text_file, &req.input)
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?;

    let result = if cfg!(windows) {
        let script = std::env::temp_dir().join(format!("lenswright-tts-{stamp}.ps1"));
        let rate = ((req.speed.clamp(0.5, 2.0) - 1.0) * 5.0).round() as i32;
        // Windows PowerShell reads a script as UTF-8 only with this mark.
        let text = format!(
            "\u{feff}{}",
            windows_tts_script(&text_file, &out, rate, &voice)
        );
        tokio::fs::write(&script, text)
            .await
            .map_err(|e| ApiError::Internal(e.to_string()))?;
        let args = vec![
            "-NoProfile".to_string(),
            "-ExecutionPolicy".to_string(),
            "Bypass".to_string(),
            "-File".to_string(),
            script.display().to_string(),
        ];
        let r = run(Path::new("powershell"), &args, &[], state.timeout).await;
        let _ = tokio::fs::remove_file(&script).await;
        r
    } else if cfg!(target_os = "macos") {
        let mut args = vec![
            "-f".to_string(),
            text_file.display().to_string(),
            "-o".to_string(),
            out.display().to_string(),
            "--data-format=LEI16@22050".to_string(),
            "-r".to_string(),
            format!("{:.0}", 175.0 * req.speed.clamp(0.5, 2.0)),
        ];
        if !voice.is_empty() {
            args.extend(["-v".to_string(), voice.clone()]);
        }
        run(Path::new("say"), &args, &[], state.timeout).await
    } else {
        let args = espeak_args(&text_file, &out, req.speed, &voice);
        run(Path::new("espeak-ng"), &args, &[], state.timeout).await
    };
    let _ = tokio::fs::remove_file(&text_file).await;

    match result {
        Ok(r) if r.success() && out.is_file() => {
            let bytes = tokio::fs::read(&out)
                .await
                .map_err(|e| ApiError::Internal(e.to_string()))?;
            let _ = tokio::fs::remove_file(&out).await;
            Ok(([(header::CONTENT_TYPE, "audio/wav")], bytes).into_response())
        }
        Ok(r) => {
            let _ = tokio::fs::remove_file(&out).await;
            Err(ApiError::Unavailable(format!(
                "TTS failed: {}",
                r.error_detail()
            )))
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&out).await;
            Err(ApiError::Unavailable(format!(
                "Reading aloud needs a system voice (on Linux install espeak-ng). {e}"
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_are_the_ones_of_the_phone() {
        let format = |files, plain, segments| Format {
            files,
            plain,
            segments,
        };
        assert_eq!(format_of("", ""), format("json", false, false));
        assert_eq!(format_of("", "verbose_json"), format("json", false, true));
        assert_eq!(format_of("both", ""), format("both", false, true));
        assert_eq!(format_of("", "srt"), format("srt", true, false));
        assert_eq!(format_of("vtt", "json"), format("vtt", true, false));
    }

    #[test]
    fn the_chosen_whisper_model_is_the_one_that_runs() {
        let dir = std::env::temp_dir().join(format!("lenswright-whisper-pick-{}", stamp()));
        for (id, file, size) in [
            ("whisper-large-v3", "ggml-large-v3.bin", 30),
            ("whisper-large-v3-turbo", "ggml-large-v3-turbo-q5_0.bin", 5),
            ("my-model", "ggml-custom.bin", 3),
            ("whisper-medium", "ggml-medium.bin.part", 90),
        ] {
            std::fs::create_dir_all(dir.join(id)).unwrap();
            std::fs::write(dir.join(id).join(file), vec![0u8; size]).unwrap();
        }
        let pick = |id: &str| {
            let path = find_whisper_model(&dir, id).unwrap();
            path.file_name().unwrap().to_string_lossy().into_owned()
        };
        for id in ["whisper-large-v3-turbo", "large-v3-turbo", "turbo"] {
            assert_eq!(pick(id), "ggml-large-v3-turbo-q5_0.bin", "{id}");
        }
        for id in ["whisper-large-v3", "large-v3", "", "whisper-1"] {
            assert_eq!(pick(id), "ggml-large-v3.bin", "{id}");
        }
        assert_eq!(pick("my-model"), "ggml-custom.bin");
        // Half of a download is never loaded.
        assert_eq!(pick("whisper-medium"), "ggml-large-v3.bin");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn whisper_args_carry_model_input_and_prefix() {
        let args = whisper_args(
            Path::new("ggml-base.bin"),
            Path::new("in.wav"),
            "sk",
            false,
            Path::new("/tmp/out"),
        );
        assert_eq!(
            args[args.iter().position(|a| a == "-m").unwrap() + 1],
            "ggml-base.bin"
        );
        assert_eq!(
            args[args.iter().position(|a| a == "-f").unwrap() + 1],
            "in.wav"
        );
        assert_eq!(args[args.iter().position(|a| a == "-l").unwrap() + 1], "sk");
        assert_eq!(
            args[args.iter().position(|a| a == "-of").unwrap() + 1],
            "/tmp/out"
        );
        assert!(!args.iter().any(|a| a == "-tr"));
        let translated = whisper_args(Path::new("m"), Path::new("i"), "auto", true, Path::new("p"));
        assert!(translated.iter().any(|a| a == "-tr"));
    }

    #[test]
    fn wav_normalization_is_16k_mono_pcm() {
        let args = wav_normalize_args(Path::new("a.mp4"), Path::new("b.wav"));
        assert!(args.windows(2).any(|w| w[0] == "-ar" && w[1] == "16000"));
        assert!(args.windows(2).any(|w| w[0] == "-ac" && w[1] == "1"));
        assert!(args
            .windows(2)
            .any(|w| w[0] == "-c:a" && w[1] == "pcm_s16le"));
    }

    #[test]
    fn installed_voices_are_read_on_every_system() {
        let windows = parse_voices("Microsoft Filip\tsk-SK\r\nMicrosoft Zira Desktop\ten-US\r\n");
        assert_eq!(windows[0], ("Microsoft Filip".into(), "sk-SK".into()));
        assert_eq!(windows.len(), 2);
        let mac = parse_voices("Eddy (English (UK)) en_GB    # Hello!\nLaura   sk_SK    # Ahoj!\n");
        assert_eq!(mac[0], ("Eddy (English (UK))".into(), "en-GB".into()));
        assert_eq!(mac[1], ("Laura".into(), "sk-SK".into()));
        let espeak =
            "Pty Language       Age/Gender VoiceName\n 5  sk              --/M      Slovak\n";
        assert_eq!(parse_espeak(espeak)[0].0, "sk");
    }

    #[test]
    fn windows_script_quotes_paths_and_reads_the_text_file() {
        let script = windows_tts_script(
            Path::new("C:/tmp/a.txt"),
            Path::new("C:/tmp/o.wav"),
            2,
            "Vicki's \u{2019} voice",
        );
        assert!(script.contains("System.Speech"));
        assert!(script.contains("Get-Content -Raw -Encoding UTF8 -LiteralPath 'C:/tmp/a.txt'"));
        assert!(script.contains("SelectVoice('Vicki''s \u{2019}\u{2019} voice')"));
        assert!(script.contains("SetOutputToWaveFile('C:/tmp/o.wav')"));
        assert!(script.contains("$s.Rate = 2"));
    }

    #[test]
    fn espeak_speed_maps_to_words_per_minute() {
        let args = espeak_args(Path::new("t.txt"), Path::new("o.wav"), 1.0, "sk");
        assert!(args.windows(2).any(|w| w[0] == "-s" && w[1] == "120"));
        let fast = espeak_args(Path::new("t.txt"), Path::new("o.wav"), 2.0, "");
        assert!(fast.windows(2).any(|w| w[0] == "-s" && w[1] == "240"));
    }

    #[test]
    fn whisper_model_search_prefers_an_explicit_name() {
        let dir = std::env::temp_dir().join(format!("lenswright-asr-{}", stamp()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ggml-tiny.bin"), b"t").unwrap();
        std::fs::write(dir.join("ggml-large.bin"), vec![0u8; 8]).unwrap();
        assert_eq!(
            find_whisper_model(&dir, "").unwrap().file_name().unwrap(),
            "ggml-large.bin"
        );
        assert_eq!(
            find_whisper_model(&dir, "tiny")
                .unwrap()
                .file_name()
                .unwrap(),
            "ggml-tiny.bin"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
