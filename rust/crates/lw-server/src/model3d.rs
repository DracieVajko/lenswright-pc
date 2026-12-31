//! 3D models from a description.
//!
//! The connected text model writes a short program for the library Sand3D, and
//! a Blender of its own turns it into a model. Dust Research is trained for
//! exactly this; other models get a short guide with the question.
//!
//! Security assumptions: the program is written by a model, so it is not
//! trusted. `blender/build.py` lets it use only Sand3D, math and random, and
//! it runs in a separate Blender without network access for its scripts,
//! without this program's environment and with a time limit. That is not a
//! sandbox: the process has the rights of the user, so a flaw in Blender or
//! Sand3D could still be used.
//!
//! `sculta.rs` is the second way, without Blender.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::{ApiError, AppState};

const BUILD: &str = include_str!("blender/build.py");
const BUILD_LIMIT: Duration = Duration::from_secs(300);
/// Where the Blender add-on "MCP for Blender" listens.
const ADDON: &str = "127.0.0.1:9876";
/// How often the text model may correct a program that Sculta refuses.
const CORRECTIONS: usize = 2;
const NO_BLENDER: &str = "Blender is not installed. Get it from blender.org and try again.";

/// One model at a time: each needs a Blender of its own.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// What is being done now, for the window.
static STAGE: Mutex<&str> = Mutex::new("");

fn stage(text: &'static str) {
    *STAGE.lock().unwrap_or_else(|e| e.into_inner()) = text;
}

/// Clears the stage also when the work is stopped.
struct Stage;
impl Drop for Stage {
    fn drop(&mut self) {
        stage("");
    }
}

/// Folder with the library Sand3D, once it is installed.
pub fn library(state: &AppState) -> Option<PathBuf> {
    let folder = state.runtime_packages_dir().join("sand3d");
    folder
        .join("sand3d/__init__.py")
        .is_file()
        .then_some(folder)
}

/// The newest Blender on this computer.
pub fn blender() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LW_BLENDER").map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    let mut found = Vec::new();
    if cfg!(windows) {
        for folder in ["ProgramFiles", "LOCALAPPDATA"]
            .iter()
            .filter_map(std::env::var_os)
        {
            let folder = Path::new(&folder);
            for folder in [folder.to_path_buf(), folder.join("Programs")] {
                let versions = std::fs::read_dir(folder.join("Blender Foundation"));
                for version in versions.into_iter().flatten().flatten() {
                    found.push(version.path().join("blender.exe"));
                }
            }
        }
    } else if cfg!(target_os = "macos") {
        found.push("/Applications/Blender.app/Contents/MacOS/Blender".into());
    }
    found.retain(|path: &PathBuf| path.is_file());
    found.sort_by_key(|path| version_of(path));
    found.pop().or_else(|| {
        let name = if cfg!(windows) {
            "blender.exe"
        } else {
            "blender"
        };
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|folder| folder.join(name))
            .find(|path| path.is_file())
    })
}

/// "Blender 5.3" as numbers, so 5.10 is newer than 5.9.
fn version_of(program: &Path) -> Vec<u32> {
    let folder = program.parent().and_then(Path::file_name);
    folder
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

pub async fn status(State(state): State<AppState>) -> Json<Value> {
    let blender = blender();
    let open = tokio::time::timeout(
        Duration::from_millis(400),
        tokio::net::TcpStream::connect(ADDON),
    )
    .await
    .is_ok_and(|answer| answer.is_ok());
    let version = blender.as_deref().map(|path| {
        let parts: Vec<String> = version_of(path).iter().map(u32::to_string).collect();
        parts.join(".")
    });
    Json(json!({
        "library": library(&state).is_some(),
        "blender": blender,
        "blender_version": version,
        // An open Blender with the add-on switched on.
        "blender_open": open,
        "stage": *STAGE.lock().unwrap_or_else(|e| e.into_inner()),
    }))
}

#[derive(Debug, Deserialize)]
pub struct Generate {
    prompt: String,
    /// Longest side in millimetres.
    #[serde(default)]
    largest_mm: Option<u32>,
    /// Another model of the connected program.
    #[serde(default)]
    model: String,
    #[serde(default)]
    engine: Engine,
    /// The file the caller wants to get: "glb" (default) or "stl".
    #[serde(default)]
    format: String,
}

/// What turns the program of the text model into an object.
#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Engine {
    #[default]
    Blender,
    Sculta,
}

/// Dust Research is trained to write Sand3D and nothing else.
fn only_sand3d(model: &str) -> bool {
    model.to_ascii_lowercase().contains("dust")
}

/// The question in the form the model expects: system and user text.
fn question(model: &str, prompt: &str, largest_mm: Option<u32>) -> (String, String) {
    if only_sand3d(model) {
        // Its model card fixes the order of the keys and forbids spaces.
        let size = largest_mm.map_or(String::new(), |mm| format!(",\"largest_dimension\":{mm}"));
        let head = format!(
            "{{\"task\":\"generate\",\"lang\":\"sand3d\",\"version\":\"1.x.x\",\"form\":\"parts\",\"joints\":false{size}}}"
        );
        return (
            "You are a Sandflow 3D model.".into(),
            format!("{head}\n\n{prompt}"),
        );
    }
    let size = largest_mm.map_or(String::new(), |mm| {
        format!("\nThe longest side is {mm} mm.")
    });
    (GUIDE.into(), format!("Make this object: {prompt}{size}"))
}

const GUIDE: &str = "\
You write a Python program that builds one 3D object with the library sand3d. Answer with the program only.
Rules: start with `import sand3d as s3d`. Only sand3d, math and random may be imported. Units are millimetres, Z is up.
Every solid starts at z = 0 and is centred in x and y. Each solid needs its own name as the first argument.
Solids: s3d.box(name, w, d, h); s3d.cylinder(name, d, h); s3d.tube(name, d, d_in, h); s3d.cone(name, d, h, d2=0); s3d.sphere(name, d); s3d.torus(name, d, d_wire); s3d.dome(name, d, h).
Profiles: s3d.rect(w, d, r=0); s3d.circle(d); s3d.poly([(x, y), ...]). s3d.extrude(name, profile, h); s3d.revolve(name, profile) turns (radius, height) points around Z.
Place: ob = s3d.at(ob, x=0, y=0, z=0, rx=0, ry=0, rz=0) in degrees. Always use what is returned.
Edit: s3d.join(a, b); s3d.cut(a, tool); s3d.fillet(ob, r); s3d.chamfer(ob, d); s3d.copy(ob, \"new name\").
Colour: s3d.material(ob, \"wood\", color=\"#a07040\").
End with: s3d.assembly(\"object\", part1, part2, ...).";

/// The program in an answer: without thoughts and without the code fence.
fn program_in(answer: &str) -> String {
    let answer = answer.rsplit("</think>").next().unwrap_or(answer);
    let code = match answer.split_once("```") {
        Some((_, rest)) => {
            let rest = rest.split("```").next().unwrap_or(rest);
            rest.split_once('\n').map_or(rest, |(_, code)| code)
        }
        None => answer,
    };
    format!("{}\n", code.trim())
}

pub async fn generate(
    State(state): State<AppState>,
    Json(request): Json<Generate>,
) -> Result<Json<Value>, ApiError> {
    let prompt = request.prompt.trim().to_string();
    if prompt.is_empty() {
        return Err(ApiError::BadRequest("Describe the object first.".into()));
    }
    let format = match request.format.trim().to_ascii_lowercase().as_str() {
        "" | "glb" => "glb",
        "stl" => "stl",
        other => {
            return Err(ApiError::BadRequest(format!(
                "\"{other}\" cannot be made. Choose GLB or STL."
            )))
        }
    };
    let mut provider = crate::text_model(&state)?;
    if !request.model.trim().is_empty() {
        provider.model = request.model.trim().to_string();
    }
    let builder = match request.engine {
        Engine::Sculta => Builder::Sculta(
            state
                .sculta_path()
                .ok_or_else(|| crate::engine_missing("sculta"))?,
        ),
        Engine::Blender => Builder::Blender {
            library: library(&state).ok_or_else(|| crate::engine_missing("sand3d"))?,
            blender: blender().ok_or_else(|| ApiError::Unavailable(NO_BLENDER.into()))?,
        },
    };
    let job = state.jobs.start("3d");
    let largest = request.largest_mm.filter(|mm| *mm > 0);
    let result = crate::job_work(&state, &job, async {
        let _turn = ONE.lock().await;
        let _stage = Stage;
        let started = Instant::now();
        if provider.model.is_empty() {
            let models = provider.models().await.map_err(ApiError::Unavailable)?;
            provider.model = models.into_iter().next().unwrap_or_default();
        }
        let (program, built) = builder.make(&provider, &prompt, largest).await?;
        let facts = json!({
            "prompt": prompt,
            "model": provider.model,
            "engine": builder.name(),
            "elapsed": started.elapsed().as_secs_f64(),
            "size_mm": built.facts["size_mm"],
            "parts": built.facts["parts"],
            "faces": built.facts["faces"],
        });
        let row = built
            .keep(&state, &prompt, &program, &facts)
            .map_err(|e| ApiError::Internal(format!("The model could not be saved: {e}")))?;
        let part = |key: &str| {
            let glb = row[key].as_str().unwrap_or("");
            format!("{}{format}", glb.trim_end_matches("glb"))
        };
        let artifact = json!({
            "path": part("path"), "url": part("url"), "name": part("name"), "format": format,
        });
        Ok(json!({"output": row, "artifact": artifact, "program": program}))
    })
    .await;
    crate::finish_job(&state, &job, &result);
    result.map(Json)
}

enum Builder {
    Blender { library: PathBuf, blender: PathBuf },
    Sculta(PathBuf),
}

impl Builder {
    fn name(&self) -> &'static str {
        match self {
            Self::Blender { .. } => "Sand3D + Blender",
            Self::Sculta(_) => "Sculta",
        }
    }

    /// The program of the text model and what was built from it.
    async fn make(
        &self,
        provider: &crate::llm::Provider,
        prompt: &str,
        largest: Option<u32>,
    ) -> Result<(String, Built), ApiError> {
        let ask = |system: String, user: String| async move {
            let settings = json!({"temperature": 0, "max_tokens": 15000});
            let answer = provider.ask_with(&system, &user, settings).await;
            answer
                .map(|text| program_in(&text))
                .map_err(ApiError::Unavailable)
        };
        match self {
            Self::Blender { library, blender } => {
                stage("The text model writes the object");
                let (system, user) = question(&provider.model, prompt, largest);
                let program = ask(system, user).await?;
                stage("Blender builds the object");
                let built = build(blender, library, &program, largest).await?;
                Ok((program, built))
            }
            Self::Sculta(cli) => {
                if only_sand3d(&provider.model) {
                    return Err(ApiError::BadRequest(
                        "Dust Research can write only for Blender. Choose Blender or another text model.".into(),
                    ));
                }
                stage("The text model writes the object");
                let (system, user) = crate::sculta::question(cli, prompt, largest).await?;
                let mut program = ask(system.clone(), user.clone()).await?;
                let mut corrections = 0;
                loop {
                    stage("Sculta builds the object");
                    let why = match crate::sculta::build(cli, &program, largest).await? {
                        Ok(built) => return Ok((program, built)),
                        Err(why) => why,
                    };
                    if corrections == CORRECTIONS {
                        return Err(cannot_build(&why));
                    }
                    corrections += 1;
                    stage("The text model corrects the object");
                    let again = format!(
                        "{user}\n\nYour last program:\n{program}\nSculta refused it: {why}\nWrite the whole corrected program."
                    );
                    program = ask(system.clone(), again).await?;
                }
            }
        }
    }
}

fn cannot_build(why: &str) -> ApiError {
    ApiError::Unavailable(format!(
        "The object could not be built ({why}). Try again or describe it more simply."
    ))
}

/// The finished files in a folder that is removed with this value.
pub(crate) struct Built {
    pub folder: PathBuf,
    pub facts: Value,
}

impl Drop for Built {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Built {
    fn keep(
        &self,
        state: &AppState,
        prompt: &str,
        program: &str,
        facts: &Value,
    ) -> std::io::Result<Value> {
        let name: String = prompt.chars().take(40).collect();
        let glb = std::fs::read(self.folder.join("model.glb"))?;
        let mut row = state
            .outputs
            .store_named("model", ".glb", &glb, &name, facts)?;
        let rel = row["path"].as_str().unwrap_or("").to_string();
        let target = state
            .outputs
            .path_for(&rel)
            .ok_or(std::io::ErrorKind::NotFound)?;
        for part in ["blend", "stl", "png"] {
            let file = self.folder.join(format!("model.{part}"));
            // Sculta makes no Blender file.
            if part != "blend" || file.is_file() {
                std::fs::copy(file, target.with_extension(part))?;
            }
        }
        // As text: a .py file would run when somebody opens it.
        std::fs::write(target.with_extension("txt"), program)?;
        let picture = rel.trim_end_matches("glb").to_string() + "png";
        row["picture"] = json!(format!("/v1/outputs/{picture}"));
        Ok(row)
    }
}

/// A new folder that nobody else can guess or have prepared.
pub(crate) fn work_folder() -> std::io::Result<PathBuf> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = format!("lenswright-3d-{}-{nanos}-{count}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    // Fails when it already exists.
    std::fs::create_dir(&folder)?;
    Ok(folder)
}

/// Keys and tokens in the environment are none of its business.
pub(crate) fn only_needed_environment(command: &mut tokio::process::Command) {
    command.env_clear();
    for name in [
        "SystemRoot",
        "SystemDrive",
        "windir",
        "PATH",
        "TEMP",
        "TMP",
        "TMPDIR",
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "ProgramData",
        "NUMBER_OF_PROCESSORS",
        "DISPLAY",
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "LANG",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
}

async fn build(
    blender: &Path,
    library: &Path,
    program: &str,
    largest_mm: Option<u32>,
) -> Result<Built, ApiError> {
    let internal = |e: std::io::Error| ApiError::Internal(e.to_string());
    let folder = work_folder().map_err(internal)?;
    let mut built = Built {
        folder: folder.clone(),
        facts: Value::Null,
    };
    let script = folder.join("build.py");
    let source = folder.join("program.txt");
    std::fs::write(&script, BUILD).map_err(internal)?;
    std::fs::write(&source, program).map_err(internal)?;
    let mut command = tokio::process::Command::from(lw_engine::quiet(blender));
    only_needed_environment(&mut command);
    command
        .args(["-b", "--factory-startup", "-Y", "--offline-mode", "-P"])
        .arg(&script)
        .arg("--")
        .arg(library)
        .arg(&source)
        .arg(folder.join("model"))
        .arg(largest_mm.unwrap_or(0).to_string())
        .current_dir(&folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let run = command.output();
    let done = tokio::time::timeout(BUILD_LIMIT, run)
        .await
        .map_err(|_| ApiError::Unavailable("Blender did not finish the object in time.".into()))?
        .map_err(|e| ApiError::Unavailable(format!("Blender could not be started: {e}")))?;
    let answer = std::fs::read(folder.join("model.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .unwrap_or_else(|| json!({"error": format!("Blender ended early ({})", done.status)}));
    if let Some(what) = answer["refused"].as_str() {
        return Err(ApiError::Unavailable(format!(
            "The text model used something that is not allowed ({what}). Try again or describe it differently."
        )));
    }
    if answer["ok"] != true {
        return Err(cannot_build(
            answer["error"].as_str().unwrap_or("unknown reason"),
        ));
    }
    built.facts = answer;
    Ok(built)
}

#[derive(Debug, Deserialize)]
pub struct Which {
    /// Path of the .glb file as listed in the outputs.
    path: String,
}

/// The files of a finished model. Only what Lenswright itself has made.
fn finished(state: &AppState, rel: &str, part: &str) -> Result<PathBuf, ApiError> {
    let unknown = || ApiError::NotFound(format!("unknown output: {rel}"));
    if !rel.starts_with("model/") || !rel.ends_with(".glb") {
        return Err(unknown());
    }
    let path = state.outputs.path_for(rel).ok_or_else(unknown)?;
    let path = std::path::absolute(path.with_extension(part)).map_err(|_| unknown())?;
    path.is_file().then_some(path).ok_or_else(unknown)
}

/// Start Blender with the model.
pub async fn open_in_blender(
    State(state): State<AppState>,
    Json(which): Json<Which>,
) -> Result<Json<Value>, ApiError> {
    let glb = finished(&state, &which.path, "glb")?;
    let program = blender().ok_or_else(|| ApiError::Unavailable(NO_BLENDER.into()))?;
    let mut command = lw_engine::quiet(&program);
    command.arg("-Y");
    match finished(&state, &which.path, "blend") {
        Ok(file) => command.arg(file),
        Err(_) => command.arg("--python-expr").arg(import_alone(&glb)),
    };
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| ApiError::Unavailable(format!("Blender could not be started: {e}")))?;
    Ok(Json(json!({"opened": true})))
}

/// Add the model to the scene that is open in Blender.
pub async fn send_to_blender(
    State(state): State<AppState>,
    Json(which): Json<Which>,
) -> Result<Json<Value>, ApiError> {
    let file = finished(&state, &which.path, "glb")?;
    send(ADDON, &file).await.map_err(ApiError::Unavailable)?;
    Ok(Json(json!({"sent": true})))
}

/// Python that adds a file to the scene.
fn import(file: &Path) -> String {
    // A JSON string is also a Python string. The path is the only thing in it.
    let path = json!(file.display().to_string());
    format!("bpy.ops.import_scene.gltf(filepath={path})")
}

/// The same in a new Blender, without the cube it starts with.
fn import_alone(file: &Path) -> String {
    format!(
        "import bpy\nfor thing in list(bpy.data.objects): bpy.data.objects.remove(thing)\n{}",
        import(file)
    )
}

async fn send(address: &str, file: &Path) -> Result<(), String> {
    const CLOSED: &str = "No open Blender answers. Start Blender, switch on the add-on MCP for Blender and connect it.";
    let code = import(file);
    let request = json!({"type": "execute_code", "params": {"code": code}}).to_string();
    let connect = tokio::net::TcpStream::connect(address);
    let mut stream = tokio::time::timeout(Duration::from_secs(3), connect)
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or(CLOSED)?;
    stream
        .write_all(request.as_bytes())
        .await
        .map_err(|_| CLOSED)?;
    let mut answer = Vec::new();
    let read = async {
        let mut part = [0u8; 8192];
        loop {
            let count = stream.read(&mut part).await.unwrap_or(0);
            answer.extend_from_slice(&part[..count]);
            if let Ok(value) = serde_json::from_slice::<Value>(&answer) {
                return Some(value);
            }
            if count == 0 || answer.len() > 1_000_000 {
                return None;
            }
        }
    };
    let answer = tokio::time::timeout(Duration::from_secs(60), read)
        .await
        .ok()
        .flatten()
        .ok_or(CLOSED)?;
    if answer["status"] == "success" {
        return Ok(());
    }
    let why = answer["message"].as_str().unwrap_or("").lines().next();
    Err(format!(
        "Blender did not take the object: {}",
        why.unwrap_or("")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dust_gets_exactly_its_own_format() {
        let (system, user) = question("mradermacher/dust-research-v1-9b-GGUF", "a cup", Some(90));
        assert_eq!(system, "You are a Sandflow 3D model.");
        assert_eq!(user, "{\"task\":\"generate\",\"lang\":\"sand3d\",\"version\":\"1.x.x\",\"form\":\"parts\",\"joints\":false,\"largest_dimension\":90}\n\na cup");
        let (system, user) = question("qwen3", "a cup", Some(90));
        assert!(system.contains("import sand3d") && user.contains("90 mm"));
    }

    #[test]
    fn blender_stays_the_choice_when_none_is_given() {
        let of = |body: Value| serde_json::from_value::<Generate>(body).map(|r| r.engine);
        assert_eq!(of(json!({"prompt": "a"})).unwrap(), Engine::Blender);
        let sculta = json!({"prompt": "a", "engine": "sculta"});
        assert_eq!(of(sculta).unwrap(), Engine::Sculta);
        assert!(of(json!({"prompt": "a", "engine": "x"})).is_err());
    }

    #[test]
    fn the_program_is_found_in_the_answer() {
        assert_eq!(program_in("import sand3d"), "import sand3d\n");
        assert_eq!(
            program_in("<think>```no```</think>Here:\n```python\nx = 1\n```\nDone"),
            "x = 1\n"
        );
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        let of = |v: &str| version_of(&Path::new(v).join("blender.exe"));
        assert!(of("Blender 5.10") > of("Blender 5.9"));
        assert!(of("Blender 5.3") > of("Blender 4.5"));
    }

    #[test]
    fn only_finished_models_are_opened() {
        let dir = std::env::temp_dir().join(format!("lenswright-3d-test-{}", std::process::id()));
        let state = AppState::with_data_dir(dir.join("models"), dir.join("data"));
        let row = state.outputs.store("model", ".glb", b"x", "a").unwrap();
        let rel = row["path"].as_str().unwrap();
        assert!(finished(&state, rel, "glb").unwrap().is_absolute());
        assert!(finished(&state, rel, "blend").is_err());
        for bad in [
            "model/../../x.glb",
            "C:/x.glb",
            "image/x.glb",
            "model/x.blend",
        ] {
            assert!(finished(&state, bad, "glb").is_err(), "{bad}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn the_open_blender_gets_only_the_path() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0; 4096];
            let count = stream.read(&mut buffer).await.unwrap();
            stream
                .write_all(b"{\"status\": \"success\", \"result\": {}}")
                .await
                .unwrap();
            serde_json::from_slice::<Value>(&buffer[..count]).unwrap()
        });
        send(&address, Path::new("C:\\a\\it's.glb")).await.unwrap();
        let asked = server.await.unwrap();
        assert_eq!(asked["type"], "execute_code");
        assert_eq!(
            asked["params"]["code"],
            "bpy.ops.import_scene.gltf(filepath=\"C:\\\\a\\\\it's.glb\")"
        );
        assert!(send("127.0.0.1:9", Path::new("x")).await.is_err());
    }
}
