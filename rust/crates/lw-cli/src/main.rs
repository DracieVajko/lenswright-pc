use std::net::SocketAddr;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

mod agent;
use lw_server::AppState;

/// Lenswright PC Rust engine.
#[derive(Parser, Debug)]
#[command(version, about = "Lenswright inference sidecar (Rust)")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Serve the OpenAI-compatible API.
    Serve {
        /// Address to bind, e.g. 127.0.0.1:8102.
        #[arg(long, default_value = "127.0.0.1:8102")]
        bind: SocketAddr,
        /// Models root (GGUF/ONNX checkpoints).
        #[arg(long, default_value = "models")]
        models: PathBuf,
        /// stable-diffusion.cpp binary (sd-cli).
        #[arg(long)]
        sd_cli: Option<PathBuf>,
        /// llama.cpp-omni binary (llama-mtmd-cli).
        #[arg(long)]
        les_cli: Option<PathBuf>,
    },
    /// List the models under a root.
    Models {
        #[arg(long, default_value = "models")]
        models: PathBuf,
    },
    /// Print the GGUF header summary for one file.
    Inspect { path: PathBuf },
    /// Agent interface: doctor, setup, providers, integrate, mcp.
    Agent(agent::AgentArgs),
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Serve {
            bind,
            models,
            sd_cli,
            les_cli,
        } => {
            let mut state = AppState::new(models);
            if sd_cli.is_some() {
                state.sd_cli = sd_cli;
            }
            if les_cli.is_some() {
                state.les_cli = les_cli;
            }
            // Any address other devices can reach needs the API token.
            let listen_lan = !bind.ip().is_loopback();
            lw_server::tempclean::sweep_at_start();
            lw_server::serve(state, bind, listen_lan).await
        }
        Command::Models { models } => {
            println!("{}", lw_server::models_json(&models));
            Ok(())
        }
        Command::Agent(args) => agent::run(args).await,
        Command::Inspect { path } => {
            let gguf = lw_gguf::Gguf::read(&path)?;
            let value = serde_json::json!({
                "path": path.display().to_string(),
                "version": gguf.version,
                "architecture": gguf.architecture(),
                "name": gguf.name(),
                "quant": gguf.quant(),
                "context_length": gguf.context_length(),
                "parameter_count": gguf.parameter_count(),
                "tensor_count": gguf.tensors.len(),
                "metadata_count": gguf.metadata.len(),
            });
            println!("{}", serde_json::to_string_pretty(&value)?);
            Ok(())
        }
    }
}
