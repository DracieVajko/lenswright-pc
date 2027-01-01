//! `lw agent …`: one entry point for agent harnesses (doctor, setup,
//! providers, integrate, mcp). Output is JSON on stdout; progress and logs go
//! to stderr.

pub mod backend;
pub mod doctor;
pub mod integrate;
pub mod jobs;
pub mod mcp;
pub mod providers;
pub mod safety;
pub mod setup;
pub mod tools;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::{Args, Subcommand};
use serde_json::{json, Value};

/// Folders the agent commands work in.
#[derive(Clone, Debug)]
pub struct Ctx {
    pub data_dir: PathBuf,
    pub models_dir: PathBuf,
    /// Home folder for harness configs (tests use a fake one).
    pub home: PathBuf,
}

impl Ctx {
    pub fn resolve(data_dir: Option<PathBuf>, models_dir: Option<PathBuf>) -> Self {
        let data_dir = data_dir
            .or_else(|| {
                std::env::var_os("LW_DATA_DIR")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            })
            .unwrap_or_else(|| {
                dirs_next::data_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("Lenswright")
            });
        let data_dir = lw_server::paths::absolute(&data_dir);
        let saved = saved_models_dir(&data_dir);
        let models_dir =
            lw_server::paths::models_dir(models_dir.as_deref(), saved.as_deref(), &data_dir);
        let home = std::env::var_os("LW_AGENT_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(dirs_next::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            data_dir,
            models_dir,
            home,
        }
    }

    #[cfg(test)]
    pub fn for_test(dir: &Path) -> Self {
        Self {
            data_dir: dir.join("data"),
            models_dir: dir.join("models"),
            home: dir.join("home"),
        }
    }
}

/// The models folder saved by the desktop app (`native.json`).
fn saved_models_dir(data_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(data_dir.join("native.json")).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    value["models_dir"].as_str().map(PathBuf::from)
}

#[derive(Args, Debug)]
pub struct AgentArgs {
    /// Data folder (default: %APPDATA%\Lenswright or LW_DATA_DIR).
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// Models folder (default: the one the desktop app uses).
    #[arg(long, global = true)]
    models_dir: Option<PathBuf>,
    /// JSON output (the default; kept for scripts that pass it).
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: AgentCommand,
}

#[derive(Subcommand, Debug)]
enum AgentCommand {
    /// System check with problems[] and a fix command for each.
    Doctor,
    /// First run: engines, models, config. Prints the plan without --yes.
    Setup {
        #[arg(long, default_value = "recommended", value_parser = ["minimal", "recommended", "full"])]
        profile: String,
        #[arg(long)]
        yes: bool,
    },
    /// API providers and tokens (keys never as arguments).
    Providers {
        #[command(subcommand)]
        command: ProvidersCommand,
    },
    /// Register the MCP server in agent harnesses.
    Integrate {
        /// claude-desktop, claude-code, codex, opencode, cursor, windsurf or all.
        #[arg(default_value = "all")]
        target: String,
        /// Write the config (with a backup) instead of printing the snippet.
        #[arg(long)]
        write: bool,
        /// Remove the entry again (with a backup).
        #[arg(long, conflicts_with = "write")]
        remove: bool,
    },
    /// MCP server on stdio, or streamable HTTP on loopback with --http.
    Mcp {
        #[arg(long)]
        http: bool,
        /// Loopback address for --http.
        #[arg(long, default_value = "127.0.0.1:8103")]
        bind: SocketAddr,
    },
}

#[derive(Subcommand, Debug)]
enum ProvidersCommand {
    /// What is configured (keys shown as true/false only).
    List,
    /// Save a provider: an id from `list`, `huggingface` or `api-token`.
    Set {
        name: String,
        /// Environment variable that holds the key.
        #[arg(long)]
        key_env: Option<String>,
        /// File that holds the key.
        #[arg(long)]
        key_file: Option<PathBuf>,
        /// Open the app's Settings page so the user types the key there.
        #[arg(long)]
        ask: bool,
        #[arg(long)]
        base_url: Option<String>,
        #[arg(long)]
        model: Option<String>,
    },
    /// Check a provider with one small request (uses the network).
    Test {
        #[arg(default_value = "llm")]
        name: String,
    },
    /// Forget a provider's key.
    Remove { name: String },
}

fn print(value: &Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    );
}

pub async fn run(args: AgentArgs) -> anyhow::Result<()> {
    let ctx = Ctx::resolve(args.data_dir, args.models_dir);
    let _ = args.json;
    match args.command {
        AgentCommand::Doctor => {
            let running = backend::Backend::find_running(&ctx).await;
            let report = doctor::report(&ctx, running.as_ref()).await;
            print(&report);
        }
        AgentCommand::Setup { profile, yes } => match setup::run(&ctx, &profile, yes).await {
            Ok(v) => print(&v),
            Err(e) => {
                print(&json!({"ok": false, "error": e}));
                std::process::exit(1);
            }
        },
        AgentCommand::Providers { command } => {
            let out = match command {
                ProvidersCommand::List => Ok(providers::list(&ctx)),
                ProvidersCommand::Set {
                    name,
                    key_env,
                    key_file,
                    ask,
                    base_url,
                    model,
                } => {
                    if ask {
                        let b = backend::Backend::connect(&ctx).await?;
                        let v = providers::ask(&b);
                        if b.source == "embedded" {
                            eprintln!("lw agent: keep this window open while you type the key; press Ctrl+C when done");
                            print(&v);
                            let _ = tokio::signal::ctrl_c().await;
                            return Ok(());
                        }
                        Ok(v)
                    } else {
                        let r = providers::set(
                            &ctx,
                            &providers::SetArgs {
                                name: name.clone(),
                                key_env,
                                key_file,
                                base_url,
                                model,
                            },
                        );
                        safety::audit(
                            &ctx.data_dir,
                            "providers set",
                            &json!({"name": name}),
                            if r.is_ok() { "ok" } else { "error" },
                        );
                        r
                    }
                }
                ProvidersCommand::Test { name } => {
                    let b = backend::Backend::connect(&ctx).await?;
                    Ok(providers::test(&b, &name).await)
                }
                ProvidersCommand::Remove { name } => {
                    let r = providers::remove(&ctx, &name);
                    safety::audit(
                        &ctx.data_dir,
                        "providers remove",
                        &json!({"name": name}),
                        if r.is_ok() { "ok" } else { "error" },
                    );
                    r
                }
            };
            match out {
                Ok(v) => print(&v),
                Err(e) => {
                    print(&json!({"ok": false, "error": e}));
                    std::process::exit(1);
                }
            }
        }
        AgentCommand::Integrate {
            target,
            write,
            remove,
        } => {
            let mode = if remove {
                integrate::Mode::Remove
            } else if write {
                integrate::Mode::Write
            } else {
                integrate::Mode::Print
            };
            let exe = std::env::current_exe()?.display().to_string();
            let mut mcp_args = vec!["agent".to_string()];
            if args_data_dir_explicit() {
                mcp_args.extend(["--data-dir".to_string(), ctx.data_dir.display().to_string()]);
            }
            mcp_args.push("mcp".into());
            let targets: Vec<&str> = if target == "all" {
                integrate::TARGETS
                    .iter()
                    .copied()
                    .filter(|t| {
                        mode == integrate::Mode::Print
                            || integrate::installed(&ctx.home, t)
                            || integrate::registered(&ctx.home, t)
                    })
                    .collect()
            } else if integrate::TARGETS.contains(&target.as_str()) {
                vec![target.as_str()]
            } else {
                anyhow::bail!(
                    "unknown target {target}; one of {} or all",
                    integrate::TARGETS.join(", ")
                );
            };
            let results: Vec<Value> = targets
                .iter()
                .map(|t| integrate::apply(&ctx.home, t, mode, &exe, &mcp_args))
                .collect();
            if mode != integrate::Mode::Print {
                safety::audit(
                    &ctx.data_dir,
                    "integrate",
                    &json!({"target": target, "mode": format!("{mode:?}")}),
                    &format!("{} targets", results.len()),
                );
            }
            print(
                &json!({"ok": results.iter().all(|r| r["ok"] == true), "results": results,
                "http": "for HTTP clients: lw agent mcp --http (http://127.0.0.1:8103/mcp, Bearer token in <data>/agent-token)"}),
            );
        }
        AgentCommand::Mcp { http, bind } => {
            let tools = Arc::new(tools::Tools::new(ctx));
            if http {
                mcp::http(tools, bind).await?;
            } else {
                mcp::stdio(tools).await?;
            }
        }
    }
    Ok(())
}

/// Whether the user named a data folder; then the harness entry keeps it.
fn args_data_dir_explicit() -> bool {
    std::env::args().any(|a| a == "--data-dir" || a.starts_with("--data-dir="))
}
