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
