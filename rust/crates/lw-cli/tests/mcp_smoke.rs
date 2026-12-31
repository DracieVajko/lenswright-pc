//! End-to-end: the real `lw agent mcp` binary over stdio on a temporary data
//! and models folder: initialize, tools/list, one read tool, one job.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

#[test]
fn stdio_initialize_list_read_and_job() {
    let dir = std::env::temp_dir().join(format!("lw-mcp-smoke-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("models")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lw"))
        .args(["agent", "--data-dir"])
        .arg(dir.join("data"))
        .arg("--models-dir")
        .arg(dir.join("models"))
        .arg("mcp")
        .env_remove("LENSWRIGHT_URL")
        .env("LW_AGENT_HOME", dir.join("home"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |id: u64, method: &str, params: Value| -> Value {
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(stdin, "{msg}").unwrap();
        stdin.flush().unwrap();
        loop {
            let mut line = String::new();
            assert!(
                out.read_line(&mut line).unwrap() > 0,
                "server closed stdout"
            );
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == json!(id) {
                return v;
            }
        }
    };

    let init = ask(
        1,
        "initialize",
        json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "lenswright");
    let tools = ask(2, "tools/list", json!({}));
    assert!(tools["result"]["tools"].as_array().unwrap().len() >= 15);
    let status = ask(
        3,
        "tools/call",
        json!({"name": "lenswright_status", "arguments": {}}),
    );
    assert_eq!(status["result"]["isError"], false, "{status}");
    let job = ask(
        4,
        "tools/call",
        json!({"name": "lenswright_image", "arguments": {"action": "generate", "prompt": "x"}}),
    );
    let id = job["result"]["structuredContent"]["job_id"]
        .as_str()
        .unwrap()
        .to_string();
    let waited = ask(
        5,
        "tools/call",
        json!({"name": "job_wait", "arguments": {"job_id": id, "timeout_s": 60}}),
    );
    let state = waited["result"]["structuredContent"]["state"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(state == "error" || state == "done", "{waited}");
    let missing = ask(6, "nope/method", json!({}));
    assert_eq!(missing["error"]["code"], -32601);

    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
