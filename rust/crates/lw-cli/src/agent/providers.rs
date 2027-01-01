//! `lw agent providers list|set|test|remove`: API providers and tokens.
//!
//! A key is read from an environment variable (`--key-env VAR`) or a file
//! (`--key-file PATH`), or typed by the user into the app's own Settings page
//! (`--ask`). It is never a CLI argument, never printed and never returned.

use serde_json::{json, Value};

use lw_server::settings::SecretsStore;

use super::backend::Backend;
use super::Ctx;

fn store(ctx: &Ctx) -> SecretsStore {
    SecretsStore::new(ctx.data_dir.join("secrets.json"))
}

/// What is configured: names, addresses and models, keys as true/false.
pub fn list(ctx: &Ctx) -> Value {
    let view = store(ctx).public_view();
    let configured = &view["_configured"];
    json!({
        "text_model": {
            "provider": view["llm"]["provider"],
            "base_url": view["llm"]["base_url"],
            "model": view["llm"]["model"],
            "key_set": configured["llm_api_key"],
        },
        "huggingface": {"key_set": configured["hf_token"]},
        "api_token": {"set": configured["api_token"]},
        "known_providers": lw_server::llm::PROVIDERS.iter().map(|(id, url)| json!({"id": id, "base_url": url})).collect::<Vec<_>>(),
        "special": ["huggingface (download token)", "api-token (token of this server's /v1 API)"],
    })
}

pub struct SetArgs {
    pub name: String,
    pub key_env: Option<String>,
    pub key_file: Option<std::path::PathBuf>,
    pub base_url: Option<String>,
    pub model: Option<String>,
}

fn read_key(args: &SetArgs) -> Result<Option<String>, String> {
    let key = match (&args.key_env, &args.key_file) {
        (Some(_), Some(_)) => return Err("use either --key-env or --key-file".into()),
        (Some(var), None) => {
            Some(std::env::var(var).map_err(|_| format!("environment variable {var} is not set"))?)
        }
        (None, Some(path)) => Some(
            std::fs::read_to_string(path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?,
        ),
        (None, None) => None,
    };
    let key = key.map(|k| k.trim().to_string());
    if key.as_deref() == Some("") {
        return Err("the key is empty".into());
    }
    Ok(key)
}

pub fn set(ctx: &Ctx, args: &SetArgs) -> Result<Value, String> {
    let key = read_key(args)?;
    let name = args.name.to_ascii_lowercase();
    let payload = match name.as_str() {
        "huggingface" | "hf" => {
            json!({"hf_token": key.ok_or("--key-env or --key-file is required")?})
        }
        "api-token" | "api_token" => {
            json!({"api_token": key.ok_or("--key-env or --key-file is required")?})
        }
        provider => {
            let known = lw_server::llm::PROVIDERS
                .iter()
                .find(|(id, _)| *id == provider);
            let Some((_, default_url)) = known else {
                return Err(format!(
                    "unknown provider {provider}; see `lw agent providers list`"
                ));
            };
            let base_url = args
                .base_url
                .clone()
                .unwrap_or_else(|| default_url.to_string());
            if base_url.is_empty() {
                return Err("--base-url is required for the custom provider".into());
            }
            let mut llm = json!({"provider": provider, "base_url": base_url, "model": args.model.clone().unwrap_or_default()});
            if let Some(key) = key {
                llm["api_key"] = json!(key);
            }
            json!({"llm": llm})
        }
    };
    store(ctx).save(&payload)?;
    Ok(json!({"ok": true, "saved": name, "providers": list(ctx)}))
}

pub fn remove(ctx: &Ctx, name: &str) -> Result<Value, String> {
    let payload = match name {
        "huggingface" | "hf" => json!({"hf_token": ""}),
        "api-token" | "api_token" => json!({"api_token": ""}),
        _ => json!({"llm": {"provider": "none", "base_url": "", "model": "", "api_key": ""}}),
    };
    store(ctx).save(&payload)?;
    Ok(json!({"ok": true, "removed": name, "providers": list(ctx)}))
}

/// Ask the provider for a one-word answer (text model) or who owns the
/// token (Hugging Face). Calls the provider over the network.
pub async fn test(backend: &Backend, name: &str) -> Value {
    let path = if matches!(name, "huggingface" | "hf") {
        "/v1/settings/secrets/test/hf"
    } else {
        "/v1/settings/secrets/test/llm"
    };
    match backend.post(path, &json!({})).await {
        Ok(a) => super::safety::redact(&a.body),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// Open the app's Settings page so the user types the key there.
pub fn ask(backend: &Backend) -> Value {
    let url = format!("{}/#settings", backend.base);
    let opened = open_url(&url);
    json!({"ok": opened, "url": url, "note": "Type the key into Lenswright's Settings > Secrets page; it is saved by the app, not by the agent."})
}

fn open_url(url: &str) -> bool {
    let status = if cfg!(windows) {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .status()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).status()
    } else {
        std::process::Command::new("xdg-open").arg(url).status()
    };
    status.is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_never_appears_in_output() {
        let dir = std::env::temp_dir().join(format!("lw-prov-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = Ctx::for_test(&dir);
        let secret = "sk-test-NEVER-PRINT-4242424242";
        let file = dir.join("key.txt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, secret).unwrap();
        let out = set(
            &ctx,
            &SetArgs {
                name: "openai".into(),
                key_env: None,
                key_file: Some(file),
                base_url: None,
                model: Some("gpt-x".into()),
            },
        )
        .unwrap();
        let text = out.to_string();
        assert!(!text.contains(secret));
        assert!(!text.contains("4242"), "not even the masked tail: {text}");
        assert_eq!(out["providers"]["text_model"]["key_set"], true);
        assert!(!list(&ctx).to_string().contains("4242"));
        // Stored for the app.
        assert!(std::fs::read_to_string(ctx.data_dir.join("secrets.json"))
            .unwrap()
            .contains(secret));
        remove(&ctx, "openai").unwrap();
        assert_eq!(list(&ctx)["text_model"]["key_set"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_unknown_and_empty() {
        let dir = std::env::temp_dir().join(format!("lw-prov2-{}", std::process::id()));
        let ctx = Ctx::for_test(&dir);
        let args = |name: &str| SetArgs {
            name: name.into(),
            key_env: Some("LW_TEST_SURELY_UNSET_VAR".into()),
            key_file: None,
            base_url: None,
            model: None,
        };
        assert!(set(&ctx, &args("nope")).is_err());
        assert!(set(&ctx, &args("openai")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
