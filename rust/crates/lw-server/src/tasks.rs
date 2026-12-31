use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use axum::extract::{Path as AxumPath, State};
use axum::Json;
use serde_json::{json, Value};

use crate::{ApiError, AppState};

pub const SCHEDULE_INTERVAL: &str = "interval";
pub const SCHEDULE_DAILY: &str = "daily";
pub const SCHEDULE_HOURLY: &str = "hourly";
pub const SCHEDULE_MANUAL: &str = "manual";
pub const KNOWN_STEPS: &[&str] = &[
    "check_folder",
    "transcribe",
    "llm_process",
    "save_output",
    "delete_source",
];

/// Where tasks are kept: in the data folder. Versions up to 0.9.2 used the
/// current folder, which an installed copy may not write to; such a file is
/// taken over once.
pub fn default_file(data_dir: &Path) -> PathBuf {
    let file = data_dir.join("tasks.json");
    let old = Path::new("tasks.json");
    if !file.exists() {
        // The name is common (editors use it too), so look at the content.
        let ours = std::fs::read_to_string(old)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| value.as_array().cloned())
            .is_some_and(|tasks| {
                !tasks.is_empty()
                    && tasks
                        .iter()
                        .all(|t| t["id"].is_string() && TaskRegistry::validate(t).is_ok())
            });
        if ours {
            let _ = std::fs::create_dir_all(data_dir);
            let _ = std::fs::copy(old, &file);
        }
    }
    file
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[derive(Clone, Debug)]
struct TaskState {
    task: Value,
    next_run: f64,
    running: bool,
    last_run: Option<f64>,
}

#[derive(Clone)]
pub struct TaskRegistry {
    path: PathBuf,
    inner: Arc<Mutex<HashMap<String, TaskState>>>,
    running: Arc<Mutex<HashSet<String>>>,
}

impl std::fmt::Debug for TaskRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaskRegistry")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl TaskRegistry {
    pub fn new(path: PathBuf) -> Self {
        let registry = Self {
            path,
            inner: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(Mutex::new(HashSet::new())),
        };
        registry.load();
        registry
    }

    fn load(&self) {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return;
        };
        let value = match serde_json::from_str::<Value>(&text) {
            Ok(value) => value,
            Err(e) => {
                let backup = crate::quarantine_corrupt(&self.path);
                tracing::warn!(
                    "tasks file {} is invalid JSON ({e}); moved to {backup}",
                    self.path.display()
                );
                return;
            }
        };
        let Some(array) = value.as_array() else {
            let backup = crate::quarantine_corrupt(&self.path);
            tracing::warn!(
                "tasks file {} is not a JSON array; moved to {backup}",
                self.path.display()
            );
            return;
        };
        let mut inner = self.inner.lock().unwrap();
        for task in array {
            if let Some(id) = task.get("id").and_then(|v| v.as_str()) {
                inner.insert(
                    id.to_string(),
                    TaskState {
                        task: task.clone(),
                        next_run: Self::next_run(task, now() as f64),
                        running: false,
                        last_run: task.get("last_run").and_then(|v| v.as_f64()),
                    },
                );
            }
        }
    }

    fn persist(&self) -> Result<(), String> {
        let inner = self.inner.lock().unwrap();
        let tasks: Vec<Value> = inner.values().map(|s| s.task.clone()).collect();
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(
            &self.path,
            serde_json::to_string_pretty(&tasks).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }

    /// Reject malformed tasks before they reach the scheduler, like Python's
    /// `validate_task`.
    pub fn validate(task: &Value) -> Result<(), String> {
        let obj = task.as_object().ok_or("task must be an object")?;
        let schedule = obj
            .get("schedule")
            .and_then(|v| v.as_object())
            .ok_or("schedule must be an object")?;
        let stype = schedule
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or(SCHEDULE_MANUAL);
        if ![
            SCHEDULE_MANUAL,
            SCHEDULE_INTERVAL,
            SCHEDULE_DAILY,
            SCHEDULE_HOURLY,
        ]
        .contains(&stype)
        {
            return Err(format!("unknown schedule type: {stype}"));
        }
        if stype == SCHEDULE_INTERVAL {
            let minutes = schedule
                .get("minutes")
                .and_then(|v| v.as_i64())
                .unwrap_or(60);
            if minutes < 5 {
                return Err("interval minutes must be at least 5".into());
            }
        }
        let steps = task
            .get("steps")
            .and_then(|v| v.as_array())
            .ok_or("steps must be a list")?;
        for step in steps {
            let kind = step
                .as_object()
                .and_then(|o| o.get("type"))
                .and_then(|v| v.as_str())
                .ok_or("each step must be an object with a string type")?;
            if !KNOWN_STEPS.contains(&kind) {
                return Err(format!("unknown step type: {kind}"));
            }
        }
        Ok(())
    }

    pub fn add(&self, mut task: Value) -> Result<Value, String> {
        Self::validate(&task)?;
        let id = task
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("task-{:x}", nanos() as u64));
        let object = task.as_object_mut().unwrap();
        object.insert("id".into(), json!(id));
        object.insert("created".into(), json!(now()));
        object.insert(
            "enabled".into(),
            json!(object
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true)),
        );
        let next = Self::next_run(&task, now() as f64);
        let state = TaskState {
            task: task.clone(),
            next_run: next,
            running: false,
            last_run: None,
        };
        self.inner.lock().unwrap().insert(id.clone(), state);
        self.persist()?;
        Ok(task)
    }

    pub fn update(&self, id: &str, mut updates: Value) -> Result<Option<Value>, String> {
        let merged = {
            let inner = self.inner.lock().unwrap();
            let Some(existing) = inner.get(id) else {
                return Ok(None);
            };
            let mut merged = existing.task.clone();
            if let (Some(a), Some(b)) = (merged.as_object_mut(), updates.as_object_mut()) {
                for (key, value) in b.iter() {
                    a.insert(key.clone(), value.clone());
                }
            }
            merged
        };
        Self::validate(&merged)?;
        let next = Self::next_run(&merged, now() as f64);
        let mut inner = self.inner.lock().unwrap();
        if let Some(state) = inner.get_mut(id) {
            state.task = merged.clone();
            state.next_run = next;
        }
        drop(inner);
        self.persist()?;
        Ok(Some(merged))
    }

    pub fn delete(&self, id: &str) -> bool {
        let removed = self.inner.lock().unwrap().remove(id).is_some();
        if removed {
            let _ = self.persist();
        }
        removed
    }

    pub fn list(&self) -> Vec<Value> {
        self.inner
            .lock()
            .unwrap()
            .values()
            .map(|s| {
                let mut task = s.task.clone();
                if let Some(obj) = task.as_object_mut() {
                    obj.insert("next_run".into(), json!(s.next_run));
                    obj.insert("running".into(), json!(s.running));
                    obj.insert("last_run".into(), json!(s.last_run));
                }
                task
            })
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<Value> {
        self.inner.lock().unwrap().get(id).map(|s| s.task.clone())
    }

    pub fn due(&self) -> Vec<String> {
        let now = now() as f64;
        let mut inner = self.inner.lock().unwrap();
        let mut due = Vec::new();
        for (id, state) in inner.iter_mut() {
            let enabled = state
                .task
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            if enabled && !state.running && state.next_run > 0.0 && state.next_run <= now {
                state.running = true;
                due.push(id.clone());
            }
        }
        due
    }

    pub fn mark_done(&self, id: &str, result: &Value) {
        let next = self
            .get(id)
            .map(|t| Self::next_run(&t, now() as f64))
            .unwrap_or(0.0);
        // Scope the lock: persist() takes the same non-reentrant lock, so
        // holding it here would deadlock the scheduler after every run.
        {
            let mut inner = self.inner.lock().unwrap();
            if let Some(state) = inner.get_mut(id) {
                state.running = false;
                state.next_run = next;
                state.last_run = Some(now() as f64);
                if let Some(obj) = state.task.as_object_mut() {
                    obj.insert("last_result".into(), json!(result));
                    obj.insert("last_run".into(), json!(now()));
                }
            }
        }
        self.running.lock().unwrap().remove(id);
        let _ = self.persist();
    }

    pub fn is_manual(&self, id: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .get(id)
            .and_then(|s| {
                s.task
                    .get("schedule")
                    .and_then(|v| v.get("type"))
                    .and_then(|v| v.as_str())
            })
            .map(|s| s == SCHEDULE_MANUAL)
            .unwrap_or(false)
    }

    /// Pure schedule math, mirroring the Python implementation.
    pub fn next_run(task: &Value, now: f64) -> f64 {
        let schedule = match task.get("schedule").and_then(|v| v.as_object()) {
            Some(s) => s,
            None => return 0.0,
        };
        let stype = schedule
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or(SCHEDULE_MANUAL);
        let enabled = task
            .get("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        if !enabled || stype == SCHEDULE_MANUAL {
            return 0.0;
        }
        match stype {
            SCHEDULE_INTERVAL => {
                let minutes = schedule
                    .get("minutes")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(60);
                now + minutes.max(5) as f64 * 60.0
            }
            // The clock on the wall, not UTC. A time that does not exist on
            // the day the clocks change moves to the next day that has it.
            SCHEDULE_DAILY | SCHEDULE_HOURLY => {
                use chrono::{DateTime, Days, Local, NaiveTime, TimeDelta, Timelike};
                let part = |name: &str, limit: i64| {
                    schedule
                        .get(name)
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0)
                        .rem_euclid(limit) as u32
                };
                let Some(current) =
                    DateTime::from_timestamp(now as i64, 0).map(|time| time.with_timezone(&Local))
                else {
                    return 0.0;
                };
                let minute = part("minute", 60);
                if stype == SCHEDULE_HOURLY {
                    let start = current
                        - TimeDelta::seconds(i64::from(current.minute() * 60 + current.second()));
                    let candidate = start + TimeDelta::minutes(i64::from(minute));
                    let next = if candidate <= current {
                        candidate + TimeDelta::hours(1)
                    } else {
                        candidate
                    };
                    return next.timestamp() as f64;
                }
                let time = NaiveTime::from_hms_opt(part("hour", 24), minute, 0).unwrap_or_default();
                (0..3)
                    .filter_map(|days| current.date_naive().checked_add_days(Days::new(days)))
                    .filter_map(|day| day.and_time(time).and_local_timezone(Local).earliest())
                    .find(|candidate| *candidate > current)
                    .map_or(0.0, |next| next.timestamp() as f64)
            }
            _ => 0.0,
        }
    }
}

/// Execute one task's steps. This deliberately reuses the existing HTTP
/// handlers through an in-process registry of closures registered by the
/// server; unregistered step types are reported honestly.
pub async fn execute(state: &AppState, id: &str) -> Result<Value, ApiError> {
    let task = state
        .task_registry
        .get(id)
        .ok_or_else(|| ApiError::BadRequest(format!("unknown task: {id}")))?;
    let started = Instant::now();
    let mut results = Vec::new();
    let steps = task
        .get("steps")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut files: Vec<PathBuf> = Vec::new();
    // Text made from a file by an earlier step.
    let mut texts: Vec<(PathBuf, String)> = Vec::new();
    let mut saved_sources: Vec<PathBuf> = Vec::new();
    let mut had_error = false;
    for step in &steps {
        let kind = step.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "check_folder" => {
                let folder =
                    PathBuf::from(step.get("folder").and_then(|v| v.as_str()).unwrap_or(""));
                let exts: Vec<String> = step
                    .get("extensions")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_else(|| vec![".mp3".into(), ".wav".into(), ".m4a".into()]);
                files = list_files(&folder, &exts);
                // A repeated task transcribes only what is new or changed.
                let found = files.len();
                if steps.iter().any(|s| s["type"] == "transcribe") {
                    let done =
                        output_folder(state, steps.iter().find(|s| s["type"] == "save_output"));
                    files.retain(|file| !has_transcript(file, &done));
                }
                let mut result = json!({
                    "step": "check_folder",
                    "folder": folder.display().to_string(),
                    "files": files.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                    "already_done": found - files.len(),
                });
                if !folder.is_dir() {
                    had_error = true;
                    result["error"] =
                        json!(format!("The folder {} does not exist.", folder.display()));
                }
                results.push(result);
            }
            "save_output" => {
                let dir = output_folder(state, Some(step));
                let _ = std::fs::create_dir_all(&dir);
                let mut saved = Vec::new();
                if !texts.is_empty() {
                    for (file, text) in &texts {
                        let name = file.file_stem().unwrap_or_default().to_string_lossy();
                        let target = free_name(&dir, &name, "txt");
                        if std::fs::write(&target, text).is_ok() {
                            saved.push(target.display().to_string());
                            saved_sources.push(file.clone());
                        }
                    }
                    let ok = saved.len() == texts.len();
                    had_error |= !ok;
                    let mut result = json!({"step": "save_output", "saved": saved});
                    if !ok {
                        result["error"] = json!(format!("Cannot write to {}.", dir.display()));
                    }
                    results.push(result);
                    continue;
                }
                for file in &files {
                    let name = file.file_name().unwrap_or_default();
                    let target = dir.join(name);
                    if std::fs::copy(file, &target).is_ok() {
                        saved.push(target.display().to_string());
                        saved_sources.push(file.clone());
                    }
                }
                results.push(json!({"step": "save_output", "saved": saved}));
            }
            "delete_source" => {
                // Never delete sources when an earlier step failed, and only
                // delete files whose save_output copy succeeded.
                if had_error {
                    results.push(json!({
                        "step": "delete_source",
                        "deleted": [],
                        "skipped": "earlier step failed",
                    }));
                } else {
                    let mut deleted = Vec::new();
                    for file in &saved_sources {
                        if std::fs::remove_file(file).is_ok() {
                            deleted.push(file.display().to_string());
                        }
                    }
                    results.push(json!({"step": "delete_source", "deleted": deleted}));
                }
            }
            "transcribe" => {
                let text = |key: &str| step.get(key).and_then(|v| v.as_str()).unwrap_or("");
                texts.clear();
                let (mut error, mut failed) = (None, 0);
                for file in &files {
                    match crate::audio::transcribe_file(
                        state,
                        file,
                        text("model"),
                        text("language"),
                        false,
                        None,
                    )
                    .await
                    .and_then(crate::audio::Transcript::whole)
                    {
                        Ok(done) => texts.push((file.clone(), done.text)),
                        // Without the engine or model no other file would work.
                        Err(e @ crate::ApiError::Missing { .. }) => {
                            error = Some(e.message());
                            break;
                        }
                        // One unreadable recording must not cost the others.
                        Err(e) => {
                            failed += 1;
                            let name = file.file_name().unwrap_or_default().to_string_lossy();
                            error.get_or_insert(format!("{name}: {}", e.message()));
                        }
                    }
                }
                had_error |= error.is_some();
                let mut result =
                    json!({"step": "transcribe", "files": texts.len(), "failed": failed});
                if let Some(error) = error {
                    result["error"] = json!(error);
                }
                results.push(result);
            }
            "llm_process" => {
                let instruction = step
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .filter(|p| !p.trim().is_empty())
                    .unwrap_or("Clean up this transcript.");
                let mut error = None;
                for (_, text) in texts.iter_mut() {
                    match crate::edit_text(state, instruction, text).await {
                        Ok(edited) => *text = edited,
                        Err(e) => {
                            error = Some(e.message());
                            break;
                        }
                    }
                }
                had_error |= error.is_some();
                let mut result = json!({"step": "llm_process", "files": texts.len()});
                if let Some(error) = error {
                    result["error"] = json!(error);
                }
                results.push(result);
            }
            other => {
                had_error = true;
                results.push(json!({"step": other, "error": format!("unknown step type: {other}")}))
            }
        }
    }
    let result = json!({
        "task_id": id,
        "ok": results.iter().all(|r| r.get("error").is_none()),
        "steps": results,
        "elapsed": started.elapsed().as_secs_f64(),
    });
    state.task_registry.mark_done(id, &result);
    Ok(result)
}

/// Where a task saves. Only a full path is taken literally: what a relative
/// one means would depend on how the app was started.
fn output_folder(state: &AppState, step: Option<&Value>) -> PathBuf {
    step.and_then(|step| step.get("folder"))
        .and_then(|v| v.as_str())
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| state.outputs.root().join("text"))
}

/// Whether the folder has a transcript newer than the recording.
fn has_transcript(source: &Path, dir: &Path) -> bool {
    let changed = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let name = source.file_stem().unwrap_or_default().to_string_lossy();
    match (changed(source), changed(&dir.join(format!("{name}.txt")))) {
        (Some(source), Some(transcript)) => transcript >= source,
        _ => false,
    }
}

/// A file name that does not overwrite an earlier result.
fn free_name(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|path| !path.exists())
        .unwrap_or(first)
}

fn list_files(dir: &Path, exts: &[String]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| {
                        exts.iter()
                            .any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(e))
                    })
                    .unwrap_or(false)
        })
        .collect();
    out.sort();
    out
}

pub async fn list(State(state): State<AppState>) -> Json<Value> {
    let tasks = state.task_registry.list();
    Json(json!({"tasks": tasks, "count": tasks.len()}))
}

pub async fn create(
    State(state): State<AppState>,
    Json(task): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    state
        .task_registry
        .add(task)
        .map(Json)
        .map_err(ApiError::BadRequest)
}

pub async fn update(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    state
        .task_registry
        .update(&id, patch)
        .map_err(ApiError::BadRequest)?
        .map(Json)
        .ok_or_else(|| ApiError::BadRequest(format!("unknown task: {id}")))
}

pub async fn delete(State(state): State<AppState>, AxumPath(id): AxumPath<String>) -> Json<Value> {
    let removed = state.task_registry.delete(&id);
    Json(json!({"id": id, "removed": removed}))
}

pub async fn run_now(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<Value>, ApiError> {
    execute(&state, &id).await.map(Json)
}

/// Check due tasks and run them sequentially. Called from the server loop.
pub async fn tick(state: &AppState) {
    let due = state.task_registry.due();
    for id in due {
        let _ = execute(state, &id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(schedule: Value) -> Value {
        json!({
            "id": "t1",
            "name": "Daily cleanup",
            "enabled": true,
            "schedule": schedule,
            "steps": [{"type": "check_folder", "folder": "/tmp"}],
        })
    }

    #[test]
    fn validates_schedule_and_steps() {
        assert!(TaskRegistry::validate(&task(json!({"type": "daily", "hour": 7}))).is_ok());
        assert!(TaskRegistry::validate(&task(json!({"type": "weekly"}))).is_err());
        assert!(TaskRegistry::validate(&task(json!({"type": "interval", "minutes": 1}))).is_err());
        let mut bad = task(json!({"type": "manual"}));
        bad["steps"] = json!([{"type": "nope"}]);
        assert!(TaskRegistry::validate(&bad).is_err());
    }

    #[test]
    fn computes_next_runs() {
        let t = task(json!({"type": "interval", "minutes": 15}));
        assert_eq!(TaskRegistry::next_run(&t, 1000.0), 1000.0 + 900.0);
        let daily = task(json!({"type": "daily", "hour": 1, "minute": 0}));
        // One o'clock on this PC's clock, whatever its time zone is.
        let next = TaskRegistry::next_run(&daily, 0.0);
        let shown = chrono::DateTime::from_timestamp(next as i64, 0)
            .unwrap()
            .with_timezone(&chrono::Local);
        assert_eq!(shown.format("%H:%M").to_string(), "01:00");
        assert!(next > 0.0 && next <= 86_400.0);
        assert_eq!(TaskRegistry::next_run(&daily, next), next + 86_400.0);
        let manual = task(json!({"type": "manual"}));
        assert_eq!(TaskRegistry::next_run(&manual, 1000.0), 0.0);
    }

    #[test]
    fn a_recording_is_transcribed_once() {
        let dir = std::env::temp_dir().join(format!("lenswright-tasks-once-{}", nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let recording = dir.join("talk.mp3");
        std::fs::write(&recording, b"x").unwrap();
        assert!(!has_transcript(&recording, &dir));
        std::fs::write(dir.join("talk.txt"), b"hello").unwrap();
        assert!(has_transcript(&recording, &dir));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A saved schedule used to stay silent forever after a restart.
    #[test]
    fn a_schedule_survives_a_restart() {
        let path = std::env::temp_dir().join(format!("lenswright-tasks-restart-{}.json", nanos()));
        let registry = TaskRegistry::new(path.clone());
        registry
            .add(task(json!({"type": "interval", "minutes": 5})))
            .unwrap();
        let again = TaskRegistry::new(path.clone());
        let next = again.inner.lock().unwrap()["t1"].next_run;
        assert!(next > now() as f64, "{next}");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_daily_task_runs_at_the_local_time() {
        use chrono::{Local, TimeZone, Timelike};
        let from = Local.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap();
        let next = |hour: i64| {
            let next = TaskRegistry::next_run(
                &task(json!({"type": "daily", "hour": hour, "minute": 30})),
                from.timestamp() as f64,
            );
            Local.timestamp_opt(next as i64, 0).unwrap()
        };
        assert_eq!((next(2).hour(), next(2).minute()), (2, 30));
        assert_eq!((next(2) - from).num_hours(), 14);
        assert_eq!((next(13) - from).num_minutes(), 90);
    }

    #[test]
    fn registry_persists_and_deletes() {
        let path = std::env::temp_dir().join(format!("lenswright-tasks-{}.json", nanos()));
        let reg = TaskRegistry::new(path.clone());
        reg.add(task(json!({"type": "manual"}))).unwrap();
        assert_eq!(reg.list().len(), 1);
        let reloaded = TaskRegistry::new(path.clone());
        assert_eq!(reloaded.list().len(), 1);
        assert!(reg.delete("t1"));
        assert!(reg.list().is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn execute_runs_check_folder_and_save_output() {
        let dir = std::env::temp_dir().join(format!("lenswright-task-exec-{}", nanos()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("in").join("a.mp3"), b"a").unwrap();
        let mut state = crate::AppState::new(&dir);
        state.task_registry = TaskRegistry::new(dir.join("tasks.json"));
        state.data_dir = dir.clone();
        state.outputs = crate::outputs::OutputStore::new(dir.join("outputs"));
        state.task_registry
            .add(json!({
                "id": "exec-1",
                "schedule": {"type": "manual"},
                "steps": [
                    {"type": "check_folder", "folder": dir.join("in").display().to_string(), "extensions": [".mp3"]},
                    {"type": "save_output", "folder": dir.join("out").display().to_string()}
                ],
            }))
            .unwrap();
        let result = execute(&state, "exec-1").await.unwrap();
        assert_eq!(result["ok"], true, "{result}");
        assert!(dir.join("out").join("a.mp3").exists());
        assert!(state.task_registry.get("exec-1").unwrap()["last_result"].is_object());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn delete_source_skips_on_error_and_only_deletes_saved_sources() {
        let dir = std::env::temp_dir().join(format!("lenswright-task-del-{}", nanos()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("in").join("a.mp3"), b"a").unwrap();
        std::fs::write(dir.join("in").join("b.mp3"), b"b").unwrap();
        let mut state = crate::AppState::new(&dir);
        state.task_registry = TaskRegistry::new(dir.join("tasks.json"));
        state.data_dir = dir.clone();
        state.outputs = crate::outputs::OutputStore::new(dir.join("outputs"));
        state
            .task_registry
            .add(json!({
                "id": "exec-del",
                "schedule": {"type": "manual"},
                "steps": [
                    {"type": "check_folder", "folder": dir.join("in").display().to_string(), "extensions": [".mp3"]},
                    {"type": "save_output", "folder": dir.join("out").display().to_string()},
                    {"type": "delete_source"}
                ],
            }))
            .unwrap();
        let result = execute(&state, "exec-del").await.unwrap();
        assert_eq!(result["ok"], true, "{result}");
        assert!(dir.join("out").join("a.mp3").exists());
        assert!(!dir.join("in").join("a.mp3").exists());
        assert_eq!(result["steps"][2]["deleted"].as_array().unwrap().len(), 2);

        // With a failing step before delete_source, sources stay intact.
        std::fs::write(dir.join("in").join("a.mp3"), b"a").unwrap();
        state
            .task_registry
            .add(json!({
                "id": "exec-fail",
                "schedule": {"type": "manual"},
                "steps": [
                    {"type": "check_folder", "folder": dir.join("in").display().to_string(), "extensions": [".mp3"]},
                    {"type": "transcribe"},
                    {"type": "delete_source"}
                ],
            }))
            .unwrap();
        let result = execute(&state, "exec-fail").await.unwrap();
        assert_eq!(result["ok"], false);
        assert!(result["steps"][2]["deleted"].as_array().unwrap().is_empty());
        assert!(dir.join("in").join("a.mp3").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn check_folder_collects_matching_files() {
        let dir = std::env::temp_dir().join(format!("lenswright-task-files-{}", nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.mp3"), b"a").unwrap();
        std::fs::write(dir.join("b.txt"), b"b").unwrap();
        let found = list_files(&dir, &[".mp3".into()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].file_name().unwrap(), "a.mp3");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
