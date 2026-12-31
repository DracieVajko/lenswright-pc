//! Recording from the microphone and of what the computer plays.
//!
//! Each source is saved as its own WAV file while it is recorded, so a crash
//! costs nothing. For a live transcript the same sound goes, a part at a time,
//! over `/v1/realtime`, as on the phone. Nothing is thrown away when the model
//! is slower than the speech: the next part is only longer.

use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::tungstenite::Message;

use crate::api::{Answer, Api, Problem};

/// What speech models work with: 16 kHz, one channel.
pub const RATE: u32 = 16_000;
/// Shortest and longest part sent to the model.
const PART: usize = RATE as usize * 5;
const LONGEST_PART: usize = RATE as usize * 30;
/// Below this peak there is no speech; a model would invent words.
const SILENCE: u16 = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Microphone,
    Computer,
}

impl Source {
    /// Name of the source in `/v1/live/sessions`.
    pub fn id(self) -> &'static str {
        match self {
            Source::Microphone => "mic",
            Source::Computer => "device",
        }
    }
}

/// What the window and the recording thread share.
#[derive(Default)]
pub struct Shared {
    pub stop: AtomicBool,
    /// Loudness now and the highest so far, as a peak of 0 to 32767.
    pub level: AtomicU32,
    pub loudest: AtomicU32,
    /// Do not wait for the rest of the text.
    pub hurry: tokio::sync::Notify,
    lost: AtomicBool,
}

/// Record until `shared.stop`. `ready` is told once the device runs. Blocks,
/// so it needs its own thread; a sound stream may not change threads either.
pub fn record(
    source: Source,
    path: &Path,
    shared: &Arc<Shared>,
    speech: Option<UnboundedSender<Vec<i16>>>,
    ready: tokio::sync::oneshot::Sender<()>,
) -> Answer<()> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (stream, rate) = open(source, tx, shared.clone())?;
    stream.play().map_err(not_started)?;
    let _ = ready.send(());
    // Windows sends nothing while the computer is silent.
    let gaps = source == Source::Computer;
    let written = pump(&rx, rate, path, shared, speech.as_ref(), gaps).map_err(|error| {
        tracing::warn!("{}: {error}", path.display());
        Problem::new("The recording could not be saved. Check the free space on the disk.")
    })?;
    if written == 0 {
        let _ = std::fs::remove_file(path);
        return Err(Problem::new("Nothing was recorded."));
    }
    if shared.lost.load(Ordering::Relaxed) {
        return Err(Problem::new(
            "The sound device was disconnected. What was recorded before is saved.",
        ));
    }
    Ok(())
}

fn not_started(error: impl std::fmt::Display) -> Problem {
    tracing::warn!("recording: {error}");
    Problem::new(
        "Recording did not start. Another app may be using the microphone, or the system does not allow it.",
    )
}

fn open(source: Source, tx: Sender<Vec<f32>>, shared: Arc<Shared>) -> Answer<(cpal::Stream, u32)> {
    let host = cpal::default_host();
    let (device, config) = match source {
        Source::Microphone => {
            let device = host
                .default_input_device()
                .ok_or_else(|| Problem::new("No microphone was found."))?;
            let config = device.default_input_config().map_err(not_started)?;
            (device, config)
        }
        // On Windows an output opened for input gives what it plays.
        Source::Computer => {
            let device = host
                .default_output_device()
                .ok_or_else(|| Problem::new("No sound output was found."))?;
            let config = device.default_output_config().map_err(not_started)?;
            (device, config)
        }
    };
    let rate = config.sample_rate().0;
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config.into(), tx, shared),
        SampleFormat::I16 => build::<i16>(&device, &config.into(), tx, shared),
        SampleFormat::U16 => build::<u16>(&device, &config.into(), tx, shared),
        SampleFormat::I32 => build::<i32>(&device, &config.into(), tx, shared),
        SampleFormat::U8 => build::<u8>(&device, &config.into(), tx, shared),
        other => return Err(not_started(format!("sound format {other}"))),
    };
    Ok((stream.map_err(not_started)?, rate))
}

fn build<T: SizedSample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    tx: Sender<Vec<f32>>,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mono = data
                .chunks(channels)
                .map(|all| {
                    all.iter().map(|s| f32::from_sample_(*s)).sum::<f32>() / all.len() as f32
                })
                .collect();
            let _ = tx.send(mono);
        },
        move |error| {
            tracing::warn!("sound device: {error}");
            if matches!(error, cpal::StreamError::DeviceNotAvailable) {
                shared.lost.store(true, Ordering::Relaxed);
            }
        },
        None,
    )
}

/// Save and pass on the sound until the end; the number of samples written.
fn pump(
    rx: &Receiver<Vec<f32>>,
    rate: u32,
    path: &Path,
    shared: &Shared,
    speech: Option<&UnboundedSender<Vec<i16>>>,
    fill_gaps: bool,
) -> std::io::Result<u64> {
    let mut file = Wav::create(path)?;
    let mut resampler = Resampler::new(rate);
    let begun = Instant::now();
    loop {
        // Read before the sound, so the last sound before Stop is kept.
        let mut last = shared.stop.load(Ordering::Relaxed) || shared.lost.load(Ordering::Relaxed);
        let mut sound = Vec::new();
        match rx.recv_timeout(Duration::from_millis(if last { 0 } else { 100 })) {
            Ok(block) => {
                resampler.feed(&block, &mut sound);
                while let Ok(block) = rx.try_recv() {
                    resampler.feed(&block, &mut sound);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => last = true,
        }
        if fill_gaps {
            // Half a second of delay is normal, more is silence.
            let due = (begun.elapsed().as_secs_f64() - 0.5).max(0.0) * f64::from(RATE);
            let missing = (due as u64).saturating_sub(file.samples + sound.len() as u64);
            if missing > 0 {
                let mut padded = vec![0; missing as usize];
                padded.append(&mut sound);
                sound = padded;
            }
        }
        let peak = u32::from(peak(&sound));
        shared.level.store(peak, Ordering::Relaxed);
        shared.loudest.fetch_max(peak, Ordering::Relaxed);
        if !sound.is_empty() {
            file.add(&sound)?;
            if let Some(speech) = speech {
                let _ = speech.send(sound);
            }
        }
        if last {
            return Ok(file.samples);
        }
    }
}

fn peak(sound: &[i16]) -> u16 {
    sound.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0)
}

/// A WAV file that is complete after every write.
struct Wav {
    file: std::fs::File,
    samples: u64,
}

impl Wav {
    fn create(path: &Path) -> std::io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Never over another recording.
        let mut file = std::fs::File::create_new(path)?;
        file.write_all(&lw_server::realtime::wav_bytes(&[], RATE))?;
        Ok(Self { file, samples: 0 })
    }

    fn add(&mut self, sound: &[i16]) -> std::io::Result<()> {
        let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.file.write_all(&bytes)?;
        self.samples += sound.len() as u64;
        let size = u32::try_from(self.samples * 2).unwrap_or(u32::MAX - 36);
        for (at, value) in [(4, size.saturating_add(36)), (40, size)] {
            self.file.seek(SeekFrom::Start(at))?;
            self.file.write_all(&value.to_le_bytes())?;
        }
        self.file.seek(SeekFrom::End(0))?;
        Ok(())
    }
}

/// Any rate to 16 kHz. Each new sample is the average of the old ones it
/// covers, which also takes out most of what is too high for the new rate.
struct Resampler {
    /// Old samples for one new one.
    ratio: f64,
    sum: f64,
    filled: f64,
}

impl Resampler {
    fn new(from: u32) -> Self {
        Self {
            ratio: f64::from(from.max(1)) / f64::from(RATE),
            sum: 0.0,
            filled: 0.0,
        }
    }

    fn feed(&mut self, sound: &[f32], out: &mut Vec<i16>) {
        for sample in sound {
            let sample = f64::from(*sample);
            let mut left = 1.0;
            while self.filled + left >= self.ratio {
                let part = self.ratio - self.filled;
                let value = (self.sum + sample * part) / self.ratio;
                out.push((value * 32767.0).round().clamp(-32768.0, 32767.0) as i16);
                left -= part;
                self.sum = 0.0;
                self.filled = 0.0;
            }
            self.sum += sample * left;
            self.filled += left;
        }
    }
}

/// Have the sound written down while it is recorded. Every part goes to the
/// file of the live session and to `line`; a part that failed goes to `failed`.
pub async fn write_down(
    api: &Api,
    session: &str,
    source: Source,
    (model, language): (&str, &str),
    mut sound: UnboundedReceiver<Vec<i16>>,
    line: impl Fn(String),
    failed: impl Fn(Problem),
) -> Answer<()> {
    let mut socket = api.realtime().await?;
    let broken = |error: &dyn std::fmt::Display| {
        tracing::warn!("live transcript: {error}");
        Problem::new(
            "The live transcript stopped. The recording goes on; write it down afterwards.",
        )
    };
    let hello = json!({"type": "session.update", "session": {
        "type": "transcription",
        "audio": {"input": {
            "format": {"type": "audio/pcm", "rate": RATE},
            "transcription": {"model": model, "language": language},
        }},
    }});
    let text = |value: Value| Message::Text(value.to_string().into());
    socket.send(text(hello)).await.map_err(|e| broken(&e))?;
    let (mut waiting, mut open, mut done) = (Vec::new(), true, 0u64);
    loop {
        while open && waiting.len() < PART {
            match sound.recv().await {
                Some(block) => waiting.extend(block),
                None => open = false,
            }
        }
        while let Ok(block) = sound.try_recv() {
            waiting.extend(block);
        }
        if waiting.is_empty() {
            break;
        }
        let part: Vec<i16> = waiting.drain(..waiting.len().min(LONGEST_PART)).collect();
        done += part.len() as u64;
        if peak(&part) < SILENCE {
            continue;
        }
        let bytes: Vec<u8> = part.iter().flat_map(|s| s.to_le_bytes()).collect();
        let audio = base64::engine::general_purpose::STANDARD.encode(bytes);
        for message in [
            json!({"type": "input_audio_buffer.append", "audio": audio}),
            json!({"type": "input_audio_buffer.commit"}),
        ] {
            socket.send(text(message)).await.map_err(|e| broken(&e))?;
        }
        loop {
            let message = match socket.next().await {
                Some(Ok(message)) => message,
                Some(Err(error)) => return Err(broken(&error)),
                None => return Err(broken(&"closed")),
            };
            let Message::Text(message) = message else {
                continue;
            };
            let message: Value = serde_json::from_str(&message).unwrap_or_default();
            let kind = message["type"].as_str().unwrap_or("");
            if kind.ends_with("transcription.completed") {
                let words = message["transcript"].as_str().unwrap_or("");
                let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
                if !words.is_empty() {
                    let body = json!({"source": source.id(), "text": words,
                        "item_id": message["item_id"],
                        "elapsed_ms": done * 1000 / u64::from(RATE)});
                    let path = format!("/v1/live/sessions/{session}/append");
                    if let Err(problem) = api.post(&path, &body).await {
                        failed(problem);
                    }
                    line(words);
                }
                break;
            }
            if kind.ends_with("transcription.failed") {
                let why = message["error"]["message"].as_str().unwrap_or("");
                failed(Problem::new(why));
                break;
            }
        }
    }
    let _ = socket.send(text(json!({"type": "session.finish"}))).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("lenswright-record-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn any_rate_becomes_16_khz_across_blocks() {
        for rate in [8_000, 16_000, 44_100, 48_000, 96_000] {
            let mut resampler = Resampler::new(rate);
            let mut out = Vec::new();
            // Two seconds in uneven blocks.
            for block in vec![0.5f32; rate as usize * 2].chunks(441) {
                resampler.feed(block, &mut out);
            }
            assert!(out.len().abs_diff(32_000) <= 2, "{rate}: {}", out.len());
            assert!(out.iter().all(|s| s.abs_diff(16_384) <= 2), "{rate}");
        }
    }

    #[test]
    fn a_recording_is_a_valid_file_at_any_moment() {
        let dir = place("wav");
        let path = dir.join("audio").join("a.wav");
        let mut wav = Wav::create(&path).unwrap();
        for n in 1..=2u32 {
            wav.add(&[1, -1, 300]).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let number = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!((number(40), number(4)), (n * 6, n * 6 + 36));
            assert_eq!(bytes.len() as u32, 44 + n * 6);
        }
        assert!(Wav::create(&path).is_err(), "must not replace a recording");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sound_before_stop_is_kept_and_silence_is_filled() {
        let dir = place("pump");
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(vec![0.5; 1600]).unwrap();
        let shared = Shared::default();
        shared.stop.store(true, Ordering::Relaxed);
        let (speech, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let saved = pump(&rx, RATE, &dir.join("a.wav"), &shared, Some(&speech), false).unwrap();
        assert_eq!(saved, 1600);
        assert_eq!(heard.try_recv().unwrap().len(), 1600);
        assert!(shared.loudest.load(Ordering::Relaxed) > 16_000);

        // Nothing is played for over a second.
        let shared = Arc::new(Shared::default());
        let (path, other) = (dir.join("b.wav"), shared.clone());
        let thread = std::thread::spawn(move || pump(&rx, RATE, &path, &other, None, true));
        std::thread::sleep(Duration::from_millis(1300));
        shared.stop.store(true, Ordering::Relaxed);
        let saved = thread.join().unwrap().unwrap();
        assert!((8_000..24_000).contains(&saved), "{saved}");
        drop(tx);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
