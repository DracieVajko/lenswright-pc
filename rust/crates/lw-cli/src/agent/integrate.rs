//! Register the Lenswright MCP server (stdio) in installed agent harnesses.
//!
//! Without `--write` only the plan and snippets are printed. With it every
//! file is backed up to `<file>.bak-lenswright-<time>` first, and only the
//! `lenswright` entry is added or replaced; other entries stay as they are.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

pub const NAME: &str = "lenswright";
pub const TARGETS: &[&str] = &[
    "claude-desktop",
    "claude-code",
    "codex",
    "opencode",
    "cursor",
    "windsurf",
];
pub const SKILL: &str = include_str!("../../../../../skills/lenswright/SKILL.md");

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Print,
    Write,
    Remove,
}

/// The config file of a harness, relative to the home folder.
pub fn config_path(home: &Path, target: &str) -> Option<PathBuf> {
    Some(match target {
        "claude-desktop" => {
            if cfg!(windows) {
                home.join("AppData/Roaming/Claude/claude_desktop_config.json")
            } else if cfg!(target_os = "macos") {
                home.join("Library/Application Support/Claude/claude_desktop_config.json")
            } else {
                home.join(".config/Claude/claude_desktop_config.json")
            }
        }
        "claude-code" => home.join(".claude.json"),
        "codex" => home.join(".codex/config.toml"),
        "opencode" => home.join(".config/opencode/opencode.json"),
        "cursor" => home.join(".cursor/mcp.json"),
        "windsurf" => home.join(".codeium/windsurf/mcp_config.json"),
        _ => return None,
    })
}

/// Where the skill goes for harnesses that read skills.
fn skill_path(home: &Path, target: &str) -> Option<PathBuf> {
    match target {
        "claude-code" => Some(home.join(".claude/skills/lenswright/SKILL.md")),
        "opencode" => Some(home.join(".config/opencode/skills/lenswright/SKILL.md")),
        _ => None,
    }
}

/// A harness counts as installed when its config folder exists.
pub fn installed(home: &Path, target: &str) -> bool {
    match target {
        "claude-code" => home.join(".claude.json").is_file() || home.join(".claude").is_dir(),
        _ => config_path(home, target)
            .and_then(|p| p.parent().map(Path::is_dir))
            .unwrap_or(false),
    }
}

/// Is the lenswright entry present in this harness's config?
pub fn registered(home: &Path, target: &str) -> bool {
    let Some(path) = config_path(home, target) else {
        return false;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return false;
    };
    if target == "codex" {
        return text
            .lines()
            .any(|l| l.trim() == format!("[mcp_servers.{NAME}]"));
    }
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return false;
    };
    let key = if target == "opencode" {
        "mcp"
    } else {
        "mcpServers"
    };
    value[key].get(NAME).is_some()
}

fn entry(target: &str, exe: &str, args: &[String]) -> Value {
    match target {
        "opencode" => {
            let mut command = vec![exe.to_string()];
            command.extend(args.iter().cloned());
            json!({"type": "local", "command": command, "enabled": true})
        }
        "claude-code" => json!({"type": "stdio", "command": exe, "args": args, "env": {}}),
        _ => json!({"command": exe, "args": args}),
    }
}

fn toml_string(s: &str) -> String {
    let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn codex_block(exe: &str, args: &[String]) -> String {
    let args: Vec<String> = args.iter().map(|a| toml_string(a)).collect();
    format!(
        "[mcp_servers.{NAME}]\ncommand = {}\nargs = [{}]\n",
        toml_string(exe),
        args.join(", ")
    )
}

/// Remove `[mcp_servers.lenswright]` (and its sub-tables) from TOML text.
fn codex_without(text: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    let own = format!("[mcp_servers.{NAME}]");
    let own_sub = format!("[mcp_servers.{NAME}.");
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            skipping = t == own || t.starts_with(&own_sub);
        }
        if !skipping {
            out.push(line);
        }
    }
    let mut s = out.join("\n");
    while s.ends_with("\n\n") {
        s.pop();
    }
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

fn backup(path: &Path) -> std::io::Result<Option<PathBuf>> {
    if !path.is_file() {
        return Ok(None);
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let name = format!(
        "{}.bak-{NAME}-{stamp}",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let bak = path.with_file_name(name);
    std::fs::copy(path, &bak)?;
    Ok(Some(bak))
}

/// Merge (or remove) the entry for one target. Returns a report.
pub fn apply(home: &Path, target: &str, mode: Mode, exe: &str, args: &[String]) -> Value {
    let Some(path) = config_path(home, target) else {
        return json!({"target": target, "ok": false, "error": "unknown target"});
    };
    let snippet = if target == "codex" {
        Value::String(codex_block(exe, args))
    } else {
        let key = if target == "opencode" {
            "mcp"
        } else {
            "mcpServers"
        };
        json!({key: {NAME: entry(target, exe, args)}})
    };
    let mut report = json!({
        "target": target,
        "file": path.display().to_string(),
        "installed": installed(home, target),
        "snippet": snippet,
    });
    if mode == Mode::Print {
        report["ok"] = json!(true);
        report["action"] = json!("print");
        return report;
    }
    match write_one(home, target, &path, mode, exe, args) {
        Ok(bak) => {
            report["ok"] = json!(true);
            report["action"] = json!(if mode == Mode::Write {
                "written"
            } else {
                "removed"
            });
            report["backup"] = json!(bak.map(|b| b.display().to_string()));
        }
        Err(e) => {
            report["ok"] = json!(false);
            report["error"] = json!(e);
        }
    }
    report
}

fn write_one(
    home: &Path,
    target: &str,
    path: &Path,
    mode: Mode,
    exe: &str,
    args: &[String],
) -> Result<Option<PathBuf>, String> {
    let existing = std::fs::read_to_string(path).ok();
    if mode == Mode::Remove && existing.is_none() {
        remove_skill(home, target);
        return Ok(None);
    }
    let new_text = if target == "codex" {
        let base = codex_without(existing.as_deref().unwrap_or(""));
        if mode == Mode::Write {
            let sep = if base.is_empty() { "" } else { "\n" };
            format!("{base}{sep}{}", codex_block(exe, args))
        } else {
            base
        }
    } else {
        let mut root: Value = match existing.as_deref().map(str::trim) {
            None | Some("") => json!({}),
            Some(text) => serde_json::from_str(text).map_err(|e| {
                format!(
                    "{} is not plain JSON ({e}); add the snippet by hand",
                    path.display()
                )
            })?,
        };
        if !root.is_object() {
            return Err(format!("{} does not hold a JSON object", path.display()));
        }
        let key = if target == "opencode" {
            "mcp"
        } else {
            "mcpServers"
        };
        if target == "opencode" && root.get("$schema").is_none() && existing.is_none() {
            root["$schema"] = json!("https://opencode.ai/config.json");
        }
        let servers = root
            .as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert_with(|| Value::Object(Map::new()));
        let servers = servers
            .as_object_mut()
            .ok_or_else(|| format!("{key} is not an object"))?;
        if mode == Mode::Write {
            servers.insert(NAME.into(), entry(target, exe, args));
        } else {
            servers.remove(NAME);
        }
        serde_json::to_string_pretty(&root).unwrap_or_default() + "\n"
    };
    let bak = backup(path).map_err(|e| format!("backup failed: {e}"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, new_text).map_err(|e| e.to_string())?;
    if mode == Mode::Write {
        install_skill(home, target).map_err(|e| format!("skill: {e}"))?;
    } else {
        remove_skill(home, target);
    }
    Ok(bak)
}

fn install_skill(home: &Path, target: &str) -> std::io::Result<()> {
    if let Some(path) = skill_path(home, target) {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(path, SKILL)?;
    }
    Ok(())
}

fn remove_skill(home: &Path, target: &str) {
    if let Some(path) = skill_path(home, target) {
        // Only our own copy: a changed skill stays.
        if std::fs::read_to_string(&path).is_ok_and(|t| t == SKILL) {
            let _ = std::fs::remove_file(&path);
            if let Some(dir) = path.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lw-int-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn args() -> Vec<String> {
        vec!["agent".into(), "mcp".into()]
    }

    #[test]
    fn merges_backs_up_and_removes_json_targets() {
        let home = home("json");
        let path = config_path(&home, "claude-desktop").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"{"mcpServers":{"other":{"command":"x"}},"theme":"dark"}"#,
        )
        .unwrap();

        let r = apply(&home, "claude-desktop", Mode::Write, "C:/lw.exe", &args());
        assert_eq!(r["ok"], true, "{r}");
        assert!(Path::new(r["backup"].as_str().unwrap()).is_file());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"]["lenswright"]["args"][1], "mcp");
        assert_eq!(v["theme"], "dark");
        assert!(registered(&home, "claude-desktop"));

        apply(&home, "claude-desktop", Mode::Remove, "C:/lw.exe", &args());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v["mcpServers"].get("lenswright").is_none());
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn opencode_and_claude_code_get_skill() {
        let home = home("oc");
        let r = apply(&home, "opencode", Mode::Write, "/usr/bin/lw", &args());
        assert_eq!(r["ok"], true, "{r}");
        let v: Value = serde_json::from_str(
            &std::fs::read_to_string(config_path(&home, "opencode").unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(v["mcp"]["lenswright"]["type"], "local");
        assert_eq!(v["mcp"]["lenswright"]["command"][0], "/usr/bin/lw");
        assert!(home
            .join(".config/opencode/skills/lenswright/SKILL.md")
            .is_file());

        apply(&home, "claude-code", Mode::Write, "/usr/bin/lw", &args());
        assert!(home.join(".claude/skills/lenswright/SKILL.md").is_file());
        apply(&home, "claude-code", Mode::Remove, "/usr/bin/lw", &args());
        assert!(!home.join(".claude/skills/lenswright/SKILL.md").exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn codex_toml_keeps_other_tables() {
        let home = home("codex");
        let path = config_path(&home, "codex").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            "model = \"x\"\n\n[mcp_servers.other]\ncommand = \"o\"\n",
        )
        .unwrap();
        apply(&home, "codex", Mode::Write, r"C:\lw\lw.exe", &args());
        apply(&home, "codex", Mode::Write, r"C:\lw\lw.exe", &args());
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            text.matches("[mcp_servers.lenswright]").count(),
            1,
            "{text}"
        );
        assert!(text.contains("[mcp_servers.other]"));
        assert!(text.contains(r#"command = "C:\\lw\\lw.exe""#));
        apply(&home, "codex", Mode::Remove, "", &[]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("lenswright"));
        assert!(text.contains("model = \"x\""));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn refuses_jsonc_instead_of_overwriting() {
        let home = home("jsonc");
        let path = config_path(&home, "cursor").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ // comment\n}").unwrap();
        let r = apply(&home, "cursor", Mode::Write, "lw", &args());
        assert_eq!(r["ok"], false);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ // comment\n}");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn print_mode_changes_nothing() {
        let home = home("print");
        let r = apply(&home, "windsurf", Mode::Print, "lw", &args());
        assert_eq!(r["action"], "print");
        assert!(!config_path(&home, "windsurf").unwrap().exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}
