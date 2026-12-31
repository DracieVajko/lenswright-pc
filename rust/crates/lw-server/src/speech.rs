//! Speech recognition helpers shared by both engines: parts of a long recording,
//! repeated phrases and the files a transcript is saved as.

use std::path::{Path, PathBuf};

const RATE: usize = 16_000;
const FRAME: usize = RATE / 10;

/// Longest part for Qwen3-ASR; a longer one would run into the token limit.
pub const QWEN_PART_SECONDS: usize = 120;

/// Folder of an installed Qwen3-ASR model, when `requested` names one.
pub fn qwen_pair(root: &Path, requested: &str) -> Option<(PathBuf, PathBuf)> {
    if !requested.to_ascii_lowercase().contains("qwen3-asr") {
        return None;
    }
    let path = crate::catalogue::find_inside(root, requested)?;
    let folder = if path.is_dir() {
        path
    } else {
        path.parent()?.to_path_buf()
    };
    lw_engine::find_les_pair(&folder)
}

pub fn qwen_args(model: &Path, mmproj: &Path, wav: &Path) -> Vec<String> {
    [
        "-m",
        &model.display().to_string(),
        "--mmproj",
        &mmproj.display().to_string(),
        "--audio",
        &wav.display().to_string(),
        "-p",
        "Transcribe the audio.",
        "-n",
        "2048",
        "-c",
        "8192",
        "--temp",
        "0",
        "--no-warmup",
    ]
    .iter()
    .map(ToString::to_string)
    .collect()
}

/// Longest text a voice model reads at once; more would run into its limit.
const VOICE_PART_CHARS: usize = 400;

/// The two files of an installed voice model.
pub fn voice_pair(root: &Path, id: &str) -> Option<(PathBuf, PathBuf)> {
    let folder = crate::catalogue::find_inside(root, id).filter(|path| path.is_dir())?;
    lw_engine::find_les_pair(&folder).filter(|(model, _)| lw_engine::is_voice_model(model))
}

/// Folders with a complete voice model.
pub fn voice_models(root: &Path) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|id| voice_pair(root, id).is_some())
        .collect();
    ids.sort();
    ids
}

/// Cut a text after sentences, then after words, into parts of at most
/// [`VOICE_PART_CHARS`]. Nothing but the spaces between parts is lost.
pub fn voice_parts(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text.trim();
    while let Some((limit, _)) = rest.char_indices().nth(VOICE_PART_CHARS) {
        let head = &rest[..limit];
        let sentence = head
            .char_indices()
            .filter(|(at, c)| {
                let end = at + c.len_utf8();
                matches!(c, '.' | '!' | '?' | '…' | '\n' | '。' | '！' | '？')
                    && rest[end..].starts_with(char::is_whitespace)
            })
            .map(|(at, c)| at + c.len_utf8())
            .next_back();
        let cut = sentence
            .or_else(|| head.rfind(char::is_whitespace))
            .filter(|cut| *cut > 0)
            .unwrap_or(limit);
        parts.push(rest[..cut].trim().to_string());
        rest = rest[cut..].trim();
    }
    if !rest.is_empty() {
        parts.push(rest.to_string());
    }
    parts
}

/// Fish Audio models expect to be told who speaks; a part without a mark goes
/// on with the character that spoke last.
pub fn mark_speakers(model: &Path, parts: Vec<String>) -> Vec<String> {
    let name = model.to_string_lossy().to_ascii_lowercase();
    if !["drama3", "drama-3", "s2-pro"]
        .iter()
        .any(|n| name.contains(n))
    {
        return parts;
    }
    let mut speaker = "<|speaker:0|>".to_string();
    parts
        .into_iter()
        .map(|part| {
            let marked = if part.starts_with("<|speaker:") {
                part
            } else {
                format!("{speaker} {part}")
            };
            if let Some(at) = marked.rfind("<|speaker:") {
                if let Some(end) = marked[at..].find("|>") {
                    speaker = marked[at..at + end + 2].to_string();
                }
            }
            marked
        })
        .collect()
}

/// `like`: an earlier part and its text, so that the voice stays the same.
pub fn voice_args(
    (model, mmproj): &(PathBuf, PathBuf),
    text_file: &Path,
    out: &Path,
    like: Option<(&Path, &str)>,
) -> Vec<String> {
    let path = |p: &Path| p.display().to_string();
    let mut args = vec!["-m".into(), path(model), "-mm".into(), path(mmproj)];
    args.extend(["-f".into(), path(text_file), "-n".into(), "2000".into()]);
    args.extend(["-o".into(), path(out)]);
    if let Some((sound, text)) = like {
        args.extend(["--tts-speaker-file".into(), path(sound)]);
        args.extend(["--tts-speaker-text".into(), text.to_string()]);
    }
    args
}

/// Models without a voice of their own choose a new one in every run.
pub fn voice_changes(model: &Path) -> bool {
    let name = model.to_string_lossy().to_ascii_lowercase();
    !name.contains("zonos") && !name.contains("kokoro")
}

/// Put the parts together and change the speed without changing the pitch.
pub fn join_args(parts: &[PathBuf], speed: f32, out: &Path) -> Vec<String> {
    let mut args = vec!["-y".to_string()];
    for part in parts {
        args.extend(["-i".into(), part.display().to_string()]);
    }
    let inputs: String = (0..parts.len()).map(|i| format!("[{i}:a]")).collect();
    let filter = format!(
        "{inputs}concat=n={}:v=0:a=1,atempo={:.2}[a]",
        parts.len(),
        speed.clamp(0.5, 2.0)
    );
    args.extend(["-filter_complex".into(), filter]);
    args.extend([
        "-map".into(),
        "[a]".into(),
        "-c:a".into(),
        "pcm_s16le".into(),
    ]);
    args.push(out.display().to_string());
    args
}

/// `language Czech<asr_text>Dobry den` -> `Dobry den`
pub fn qwen_text(output: &str) -> String {
    output
        .rsplit("<asr_text>")
        .next()
        .unwrap_or("")
        .replace("</asr_text>", "")
        .trim()
        .to_string()
}

/// Sample ranges of at most `max_seconds`, cut in the quietest tenth of a second
/// within the last `search_seconds` of a part.
pub fn plan_parts(
    samples: &[i16],
    max_seconds: usize,
    search_seconds: usize,
) -> Vec<std::ops::Range<usize>> {
    let longest = max_seconds * RATE;
    let search = search_seconds.min(max_seconds / 2) * RATE;
    let mut parts = Vec::new();
    let mut start = 0;
    while samples.len() - start > longest {
        let from = start + longest - search;
        let quietest = samples[from..start + longest]
            .chunks(FRAME)
            .map(|frame| {
                frame
                    .iter()
                    .map(|s| i64::from(*s) * i64::from(*s))
                    .sum::<i64>()
            })
            .enumerate()
            // On a tie the later cut wins: fewer parts.
            .min_by_key(|(index, energy)| (*energy, usize::MAX - index))
            .map_or(start + longest, |(index, _)| {
                from + index * FRAME + FRAME / 2
            });
        parts.push(start..quietest);
        start = quietest;
    }
    if start < samples.len() {
        parts.push(start..samples.len());
    }
    parts
}

/// Samples of a 16-bit mono WAV file written by FFmpeg.
pub fn wav_samples(bytes: &[u8]) -> Option<Vec<i16>> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12;
    loop {
        let id = bytes.get(at..at + 4)?;
        let size = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        at += 8;
        if id == b"data" {
            let end = at.saturating_add(size).min(bytes.len());
            return Some(
                bytes[at..end]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| i16::from_le_bytes(*b))
                    .collect(),
            );
        }
        at = at.checked_add(size + size % 2)?;
    }
}

pub fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let size = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32 * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for sample in samples {
        out.extend(sample.to_le_bytes());
    }
    out
}

/// Whisper can get stuck and write one phrase dozens of times. A phrase of up to
/// twelve words that follows itself at least four times is kept once.
pub fn collapse_repeats(text: &str) -> String {
    text.lines()
        .map(collapse_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn collapse_line(line: &str) -> String {
    const LONGEST: usize = 12;
    const TIMES: usize = 4;
    let words: Vec<&str> = line.split_whitespace().collect();
    let same = |a: &str, b: &str| {
        let bare = |w: &str| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        };
        bare(a) == bare(b)
    };
    let mut out: Vec<&str> = Vec::new();
    let mut at = 0;
    'words: while at < words.len() {
        for length in 1..=LONGEST.min((words.len() - at) / TIMES) {
            let mut end = at + length;
            while end < words.len() && same(words[end], words[end - length]) {
                end += 1;
            }
            if (end - at) / length >= TIMES {
                out.extend(&words[at..at + length]);
                // A last, unfinished repetition goes too.
                at = end;
                continue 'words;
            }
        }
        out.push(words[at]);
        at += 1;
    }
    out.join(" ")
}

pub fn srt_time(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

/// Text and subtitles from the lines whisper-cli prints while it works,
/// `[00:00:00.000 --> 00:00:04.000]  text`. Its files appear only at the end.
pub fn whisper_lines(printed: &str) -> (String, String) {
    let (mut texts, mut srt) = (Vec::new(), String::new());
    for line in printed.lines() {
        let Some((times, text)) = line
            .trim()
            .strip_prefix('[')
            .and_then(|rest| rest.split_once(']'))
        else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() || !times.contains(" --> ") {
            continue;
        }
        texts.push(text);
        srt.push_str(&format!(
            "{}\n{}\n{text}\n\n",
            texts.len(),
            times.replace('.', ",")
        ));
    }
    (texts.join("\n"), srt)
}

/// Start, end (in seconds) and text of each subtitle.
pub fn segments(srt: &str) -> Vec<(f64, f64, String)> {
    let seconds = |time: &str| {
        time.trim()
            .replace(',', ".")
            .split(':')
            .try_fold(0.0, |sum, part| {
                part.parse::<f64>().ok().map(|value| sum * 60.0 + value)
            })
    };
    let mut list: Vec<(f64, f64, String)> = Vec::new();
    for block in srt.replace("\r\n", "\n").split("\n\n") {
        let mut lines = block.lines().skip_while(|line| !line.contains(" --> "));
        let times = lines.next().and_then(|line| line.split_once(" --> "));
        let Some((Some(start), Some(end))) = times.map(|(a, b)| (seconds(a), seconds(b))) else {
            continue;
        };
        let text = lines.map(str::trim).collect::<Vec<_>>().join(" ");
        list.push((start, end, text.trim().to_string()));
    }
    list
}

/// Files a transcript is saved as; the same names as on Android.
pub fn output_files(format: &str) -> &'static [&'static str] {
    match format {
        "both" => &["txt", "srt"],
        "srt" => &["srt"],
        "vtt" => &["vtt"],
        "md" => &["md"],
        _ => &["txt"],
    }
}

/// WebVTT from SRT.
pub fn vtt(srt: &str) -> String {
    let body: Vec<String> = srt
        .lines()
        .map(|line| {
            if line.contains(" --> ") {
                line.replace(',', ".")
            } else {
                line.to_string()
            }
        })
        .collect();
    format!("WEBVTT\n\n{}\n", body.join("\n").trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_cover_the_recording_and_cut_in_a_pause() {
        let mut samples = vec![8000i16; RATE * 300];
        samples[RATE * 110..RATE * 111].fill(0);
        let parts = plan_parts(&samples, 120, 15);
        assert_eq!(parts[0].start, 0);
        assert!((RATE * 110..RATE * 111).contains(&parts[0].end));
        assert_eq!(parts.last().unwrap().end, samples.len());
        assert!(parts.windows(2).all(|p| p[0].end == p[1].start));
        assert!(parts.iter().all(|p| p.len() <= RATE * 120));
        assert!(plan_parts(&[], 120, 15).is_empty());
    }

    #[test]
    fn wav_survives_a_round_trip() {
        let samples = vec![1i16, -2, 32767, -32768];
        assert_eq!(wav_samples(&wav_bytes(&samples)).unwrap(), samples);
        assert!(wav_samples(b"RIFF").is_none());
        assert!(wav_samples(b"not a wav file").is_none());
    }

    #[test]
    fn a_stuck_phrase_is_written_once() {
        let stuck = format!("Dobre. {}koniec", "ale často sa to rieši, ".repeat(25));
        assert_eq!(
            collapse_repeats(&stuck),
            "Dobre. ale často sa to rieši, koniec"
        );
        // Ordinary emphasis stays.
        let normal = "nie, nie, nie, to je veľmi, veľmi obmedzené";
        assert_eq!(collapse_repeats(normal), normal);
        assert_eq!(collapse_repeats("a b\nc d"), "a b\nc d");
    }

    #[test]
    fn qwen_answers_lose_their_label() {
        assert_eq!(
            qwen_text("\nlanguage Czech<asr_text>Dobrý den.\n"),
            "Dobrý den."
        );
        assert_eq!(qwen_text("language None<asr_text>"), "");
    }

    #[test]
    fn printed_lines_become_text_and_subtitles() {
        let (text, srt) = whisper_lines(
            "\n[00:00:00.000 --> 00:00:04.500]   Dobrý deň.\nnoise\n[00:00:04.500 --> 00:00:06.000]\n[00:00:06.000 --> 00:00:07.000]  Áno, [smiech] áno.\n[00:00",
        );
        assert_eq!(text, "Dobrý deň.\nÁno, [smiech] áno.");
        assert_eq!(
            srt,
            "1\n00:00:00,000 --> 00:00:04,500\nDobrý deň.\n\n2\n00:00:06,000 --> 00:00:07,000\nÁno, [smiech] áno.\n\n"
        );
        assert_eq!(whisper_lines(""), (String::new(), String::new()));
    }

    #[test]
    fn a_long_text_is_cut_after_sentences_and_nothing_is_lost() {
        assert!(voice_parts("  ").is_empty());
        assert_eq!(voice_parts(" Ahoj svet. "), ["Ahoj svet."]);
        let text = "Žltý kôň skáče cez plot. ".repeat(60);
        let parts = voice_parts(&text);
        assert!(parts.len() > 3);
        for part in &parts {
            assert!(part.ends_with("plot.") && part.chars().count() <= VOICE_PART_CHARS);
        }
        assert_eq!(parts.join(" "), text.trim());
        // One endless word still ends.
        let word = "ž".repeat(900);
        assert_eq!(voice_parts(&word).concat(), word);
    }

    #[test]
    fn characters_go_on_in_the_next_part() {
        let parts = || vec!["<|speaker:0|> A <|speaker:3|> B".to_string(), "C".into()];
        let marked = mark_speakers(Path::new("drama3-2bpw-k192.gguf"), parts());
        assert_eq!(marked[1], "<|speaker:3|> C");
        let plain = mark_speakers(Path::new("s2-pro-Q8_0.gguf"), vec!["Ahoj".into()]);
        assert_eq!(plain, ["<|speaker:0|> Ahoj"]);
        assert_eq!(mark_speakers(Path::new("VoxCPM2.gguf"), parts()), parts());
    }

    #[test]
    fn a_voice_model_needs_both_files() {
        let root = std::env::temp_dir().join(format!("lenswright-voices-{}", std::process::id()));
        let folder = root.join("zonos3-mini-tts");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("ZONOS3-Mini-Q8_0.gguf"), b"model").unwrap();
        assert!(voice_models(&root).is_empty());
        std::fs::write(folder.join("mmproj-ZONOS3-Mini-F32.gguf"), b"voice").unwrap();
        std::fs::create_dir_all(root.join("qwen3-vl-2b")).unwrap();
        for file in ["Qwen3-VL.gguf", "mmproj-Qwen3-VL.gguf"] {
            std::fs::write(root.join("qwen3-vl-2b").join(file), b"sees").unwrap();
        }
        assert_eq!(voice_models(&root), ["zonos3-mini-tts"]);
        assert!(voice_pair(&root, "../zonos3-mini-tts").is_none());
        let pair = voice_pair(&root, "zonos3-mini-tts").unwrap();
        let args = voice_args(&pair, Path::new("t.txt"), Path::new("o.wav"), None);
        assert!(!args.contains(&"--tts-speaker-file".to_string()));
        let like = Some((Path::new("0.wav"), "Ahoj"));
        let args = voice_args(&pair, Path::new("t.txt"), Path::new("o.wav"), like);
        assert_eq!(args[args.len() - 1], "Ahoj");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parts_are_joined_and_the_speed_is_changed() {
        let parts = [PathBuf::from("0.wav"), PathBuf::from("1.wav")];
        let args = join_args(&parts, 1.25, Path::new("whole.wav"));
        assert!(args.contains(&"[0:a][1:a]concat=n=2:v=0:a=1,atempo=1.25[a]".to_string()));
    }

    #[test]
    fn subtitles() {
        assert_eq!(srt_time(3725.5), "01:02:05,500");
        assert_eq!(
            vtt("1\n00:00:00,000 --> 00:00:01,500\na, b\n"),
            "WEBVTT\n\n1\n00:00:00.000 --> 00:00:01.500\na, b\n"
        );
        assert_eq!(output_files("both"), ["txt", "srt"]);
        assert_eq!(
            segments("1\n00:00:01,000 --> 00:01:02,500\na\nb\n\n2\nbroken\n"),
            [(1.0, 62.5, "a b".to_string())]
        );
        assert_eq!(output_files("json"), ["txt"]);
    }
}
