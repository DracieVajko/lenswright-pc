//! Process-backed inference engines and model discovery for Lenswright PC.
//!
//! The heavy runtimes (stable-diffusion.cpp, llama.cpp-omni, FFmpeg) stay as
//! native executables. This crate builds their command lines, runs them with a
//! timeout, and parses what comes back. Keeping the engines out of process is
//! the same rule the Android app follows: a native abort cannot take the
//! server with it.

pub mod ffmpeg;
pub mod les;
pub mod models;
pub mod open;
pub mod process;
pub mod sd;

pub use les::LesRequest;
pub use models::{discover, find_les_pair, find_sd_weights, is_voice_model, ModelFile, ModelKind};
pub use process::{quiet, run, run_watched, CommandOutput};
pub use sd::SdRequest;

/// Default timeout for a single engine call (30 min, like the Android app).
pub const DEFAULT_TIMEOUT_SECS: u64 = 30 * 60;
