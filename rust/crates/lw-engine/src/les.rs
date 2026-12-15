use std::path::PathBuf;

pub const DEFAULT_CONTEXT: u32 = 4096;
pub const DEFAULT_THREADS: u32 = 4;
pub const DEFAULT_SLOTS: u32 = 16;

/// One call for `llama-mtmd-cli` from OpenBMB's `llama.cpp-omni` (LES).
#[derive(Clone, Debug)]
pub struct LesRequest {
    pub model: PathBuf,
    pub mmproj: PathBuf,
    pub image: Option<PathBuf>,
    /// Chat system instruction (`-sys`), when the caller has one.
    pub system: Option<String>,
    pub prompt: String,
    pub max_tokens: u32,
    pub context: u32,
    pub threads: u32,
    pub temperature: f32,
    /// `Some(n)` for a MoE model; `None` for dense (the flag is rejected there).
    pub slots: Option<u32>,
    pub log_file: Option<PathBuf>,
}

impl LesRequest {
    pub fn args(&self) -> Vec<String> {
        let mut args = vec![
            "-m".into(),
            self.model.display().to_string(),
            "--mmproj".into(),
            self.mmproj.display().to_string(),
        ];
        if let Some(image) = &self.image {
            args.push("--image".into());
            args.push(image.display().to_string());
        }
        if let Some(system) = self.system.as_ref().filter(|s| !s.trim().is_empty()) {
            args.push("-sys".into());
            args.push(system.clone());
        }
        args.extend([
            "-p".into(),
            self.prompt.clone(),
            "-n".into(),
            self.max_tokens.clamp(1, 4096).to_string(),
            "-c".into(),
            self.context.clamp(512, 32768).to_string(),
            "-t".into(),
            self.threads.clamp(1, 8).to_string(),
            "--temp".into(),
            self.temperature.clamp(0.0, 2.0).to_string(),
        ]);
        if let Some(slots) = self.slots.filter(|s| *s > 0) {
            args.push("--moe-slot-bank".into());
            args.push(slots.clamp(8, 128).to_string());
            // Expert streaming reads into host-visible slots; mmap of a
            // multi-GB expert file would defeat the memory budget.
            args.push("--no-mmap".into());
            args.push("--no-repack".into());
        }
        args.push("--no-warmup".into());
        if let Some(log) = &self.log_file {
            args.push("--log-file".into());
            args.push(log.display().to_string());
        }
        args
    }

    /// Environment that arms Lookahead Expert Scheduling.
    pub fn env(depth: u32) -> Vec<(String, String)> {
        vec![
            ("LLAMA_MOE_LOOKAHEAD_PREFETCH".into(), "1".into()),
            (
                "LLAMA_MOE_LOOKAHEAD_PREFETCH_DEPTH".into(),
                depth.clamp(1, 8).to_string(),
            ),
        ]
    }
}

/// The last `N tokens per second` in a llama.cpp log is decode speed; the
/// earlier one is prompt processing.
pub fn parse_decode_tps(log: &str) -> Option<f64> {
    let mut last = None;
    for (idx, _) in log.match_indices(" tokens per second") {
        let prefix = &log[..idx];
        let number: String = prefix
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if let Ok(value) = number.parse::<f64>() {
            last = Some(value);
        }
    }
    last
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

const THINK_OPEN: &str = concat!("<", "think", ">");
const THINK_CLOSE: &str = concat!("</", "think", ">");

fn strip_think(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(close) = rest.find(THINK_CLOSE) {
        // Keep what came before an opening tag. A closing tag with no
        // opening one in this chunk is the tail of the prompt's own block,
        // which llama.cpp does not echo.
        match rest[..close].rfind(THINK_OPEN) {
            Some(open) => out.push_str(&rest[..open]),
            None => out.push_str(&rest[..close]),
        }
        rest = &rest[close + THINK_CLOSE.len()..];
    }
    // An unfinished block means the token budget ran out; dropping it is
    // better than returning half a scratchpad as the answer.
    if let Some(open) = rest.find(THINK_OPEN) {
        rest = &rest[..open];
    }
    out.push_str(rest);
    out
}

/// Turn CLI stdout into the answer only.
pub fn clean_output(raw: &str, prompt: &str) -> String {
    let mut text = strip_ansi(raw);
    let mut had_assistant_marker = false;
    if let Some(pos) = text.rfind("assistant") {
        let after = &text[pos + "assistant".len()..];
        if after.starts_with('\n') || after.starts_with('\r') {
            text = after.trim_start().to_string();
            had_assistant_marker = true;
        }
    }
    text = text
        .lines()
        .filter(|l| !l.trim_start().starts_with("> EOF"))
        .collect::<Vec<_>>()
        .join("\n");
    text = strip_think(&text);
    let mut trimmed = text.trim();
    // Completion mode echoes the prompt; strip it only when the rest is a
    // real answer. Never do this after an assistant marker: an answer that
    // happens to start with the prompt words would lose them.
    if !had_assistant_marker && !prompt.trim().is_empty() {
        if let Some(rest) = trimmed.strip_prefix(prompt.trim()) {
            if !rest.trim().is_empty() {
                trimmed = rest.trim();
            }
        }
    }
    trimmed.trim().to_string()
}

/// Pull the reply out of a `llama-mtmd-cli` chat-mode transcript.
///
/// Upstream llama.cpp builds only run single-shot when a prompt *and* an image
/// are both present; a text-only call drops into the interactive REPL. The
/// server feeds the prompt on stdin in that case, and the transcript looks
/// like:
///
/// ```text
///  Running in chat mode, available commands:
///    /quit or /exit   exit the program
/// >
/// Hello, how can I help?
/// >
/// ```
pub fn parse_chat_transcript(raw: &str) -> Option<String> {
    let text = strip_ansi(raw).replace('\r', "");
    let mut started = false;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('>') {
            if rest.is_empty() || rest.starts_with(' ') {
                let rest = rest.trim_start();
                if started {
                    break;
                }
                started = true;
                if !rest.is_empty() {
                    out.push(rest.to_string());
                }
                continue;
            }
        }
        if started {
            out.push(line.to_string());
        }
    }
    if !started {
        return None;
    }
    let joined = strip_think(&out.join("\n"));
    let cleaned = joined.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> LesRequest {
        LesRequest {
            model: PathBuf::from("LCO-model.gguf"),
            mmproj: PathBuf::from("mmproj-f16.gguf"),
            image: None,
            system: None,
            prompt: "hello".into(),
            max_tokens: 64,
            context: 4096,
            threads: 4,
            temperature: 0.2,
            slots: Some(12),
            log_file: Some(PathBuf::from("les.log")),
        }
    }

    #[test]
    fn chat_transcript_parses_reply_after_prompt_marker() {
        let raw = "\r\n Running in chat mode, available commands:\r\n   /quit or /exit   exit the program\r\n\r\n> \u{1b}[1m\u{1b}[32m\u{1b}[0m\r\nHello there.\r\n\r\n> \u{1b}[1m\u{1b}[32m\u{1b}[0m\r\n";
        assert_eq!(parse_chat_transcript(raw).as_deref(), Some("Hello there."));
        assert!(parse_chat_transcript("plain output").is_none());
    }

    #[test]
    fn moe_args_include_slot_bank_and_streaming_flags() {
        let args = request().args();
        assert_eq!(
            args[args.iter().position(|a| a == "--moe-slot-bank").unwrap() + 1],
            "12"
        );
        assert!(args.iter().any(|a| a == "--no-mmap"));
        assert!(args.iter().any(|a| a == "--no-repack"));
        assert!(args.iter().any(|a| a == "--log-file"));
    }

    #[test]
    fn dense_args_omit_slot_bank_and_keep_mmap() {
        let mut req = request();
        req.slots = None;
        let args = req.args();
        assert!(!args.iter().any(|a| a == "--moe-slot-bank"));
        assert!(!args.iter().any(|a| a == "--no-mmap"));
        assert!(!args.iter().any(|a| a == "--no-repack"));
    }

    #[test]
    fn system_prompt_is_forwarded_when_set() {
        let mut req = request();
        req.system = Some("Answer briefly.".into());
        let args = req.args();
        assert_eq!(
            args[args.iter().position(|a| a == "-sys").unwrap() + 1],
            "Answer briefly."
        );
        req.system = Some("   ".into());
        assert!(!req.args().iter().any(|a| a == "-sys"));
    }

    #[test]
    fn image_is_forwarded() {
        let mut req = request();
        req.image = Some(PathBuf::from("page.png"));
        let args = req.args();
        assert_eq!(
            args[args.iter().position(|a| a == "--image").unwrap() + 1],
            "page.png"
        );
    }

    #[test]
    fn les_environment_is_armed() {
        let env = LesRequest::env(3);
        assert_eq!(env[0].1, "1");
        assert_eq!(env[1].1, "3");
    }

    #[test]
    fn decode_tps_uses_the_last_rate() {
        let log = "prompt eval time = 22.55 ms / 15 tokens ( 1.50 ms per token, 665.13 tokens per second)\n\
                   eval time = 82.19 ms / 14 runs ( 5.87 ms per token, 170.33 tokens per second)";
        assert_eq!(parse_decode_tps(log), Some(170.33));
        assert_eq!(parse_decode_tps("no timings"), None);
    }

    #[test]
    fn clean_output_extracts_the_answer() {
        let raw = "user\nSay hello in one sentence.\nassistant\nHello from a tiny model.\n\n> EOF by user\n";
        assert_eq!(
            clean_output(raw, "Say hello in one sentence."),
            "Hello from a tiny model."
        );
    }

    #[test]
    fn clean_output_hides_think_blocks() {
        let raw = format!("{THINK_CLOSE}\n\nLENSWRIGHT 2026\nTEST IMAGE");
        assert_eq!(
            clean_output(&raw, "Read the text."),
            "LENSWRIGHT 2026\nTEST IMAGE"
        );
        let unfinished = format!("{THINK_OPEN}unfinished");
        assert_eq!(clean_output(&unfinished, ""), "");
    }

    #[test]
    fn clean_output_does_not_eat_an_answer_that_starts_with_the_prompt() {
        let raw = "assistant\nHello from chat.\n";
        assert_eq!(clean_output(raw, "Hello"), "Hello from chat.");
    }

    #[test]
    fn clean_output_strips_ansi() {
        assert_eq!(clean_output("\u{1b}[32mgreen\u{1b}[0m", ""), "green");
    }
}
