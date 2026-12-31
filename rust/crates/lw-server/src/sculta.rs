//! 3D models with Sculta: a small program without Blender and graphics card.
//!
//! Security assumptions: the program comes from a text model, so it is not
//! trusted. Sculta's language cannot start programs, and `--no-fs` forbids it
//! to read files. It limits lists, faces and nesting itself; the time limit
//! here is for the rest. The process still has the rights of the user, so a
//! flaw in Sculta could be used.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};

use crate::model3d::{only_needed_environment, work_folder, Built};
use crate::ApiError;

const LIMIT: Duration = Duration::from_secs(60);

const GUIDE: &str = "\
You write a program in the language Sculta-Pipe that builds one 3D object. Answer with the program only, without explanation.
Units are millimetres, Z is up and the object stands on z = 0. Give each part of the object its own name and its own mat(...) with a colour from 0 to 1.
Names that start with _ are helpers and are not in the result. Parts that belong together must touch. Do not load files.
Example:
seat = cyl(150, 30, z0=420) | mat(\"wood\", color=(0.63, 0.44, 0.25))
_leg = cyl(16, 420, z0=0) | mat(\"dark\", color=(0.2, 0.15, 0.1))
leg = inst(_leg, at=[(110, 0, 0), (-55, 95, 0), (-55, -95, 0)])
The whole language:
";

fn command(cli: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::from(lw_engine::quiet(cli));
    only_needed_environment(&mut command);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command
}

async fn run(mut command: tokio::process::Command) -> Result<Vec<u8>, ApiError> {
    let done = tokio::time::timeout(LIMIT, command.output())
        .await
        .map_err(|_| ApiError::Unavailable("Sculta did not finish the object in time.".into()))?
        .map_err(|e| ApiError::Unavailable(format!("Sculta could not be started: {e}")))?;
    Ok(done.stdout)
}

/// System and user text. The language is described by the installed Sculta.
pub async fn question(
    cli: &Path,
    prompt: &str,
    largest_mm: Option<u32>,
) -> Result<(String, String), ApiError> {
    let mut spec = command(cli);
    spec.arg("spec");
    let spec = run(spec).await?;
    let size = largest_mm.map_or(String::new(), |mm| {
        format!("\nThe longest side is {mm} mm.")
    });
    Ok((
        format!("{GUIDE}{}", String::from_utf8_lossy(&spec)),
        format!("Make this object: {prompt}{size}"),
    ))
}

/// The inner error says what is wrong with the program, for the text model.
pub async fn build(
    cli: &Path,
    program: &str,
    largest_mm: Option<u32>,
) -> Result<Result<Built, String>, ApiError> {
    let internal = |e: std::io::Error| ApiError::Internal(e.to_string());
    let folder = work_folder().map_err(internal)?;
    let mut built = Built {
        folder: folder.clone(),
        facts: Value::Null,
    };
    std::fs::write(folder.join("program.txt"), program).map_err(internal)?;
    let mut eval = command(cli);
    eval.args(["eval", "--no-fs", "--unit", "mm", "--scene", "--json"])
        .args(["--view", "iso", "--size", "1024", "--aa"])
        .args(["--out", "model.glb", "--out", "model.stl"])
        .args(["--render", "model.png", "program.txt"])
        .current_dir(&folder);
    let answer: Value = serde_json::from_slice(&run(eval).await?)
        .unwrap_or_else(|_| json!({"error": "Sculta ended early"}));
    if answer["ok"] != true {
        let why = answer["error"].as_str().unwrap_or("unknown reason");
        return Ok(Err(why.chars().take(600).collect()));
    }
    let (glb, stl) = (folder.join("model.glb"), folder.join("model.stl"));
    let mut mesh = std::fs::read(&stl).map_err(internal)?;
    let mut scene = std::fs::read(&glb).map_err(internal)?;
    let Some(mut size) = extent(&mesh) else {
        return Ok(Err("the object is empty".into()));
    };
    let longest = size.iter().copied().fold(0.0, f32::max);
    if let Some(mm) = largest_mm {
        let factor = mm as f32 / longest;
        let scaled = resize_glb(&scene, factor)
            .ok_or_else(|| ApiError::Internal("Sculta wrote an unknown GLB file.".into()))?;
        scene = scaled;
        resize_stl(&mut mesh, factor);
        size = size.map(|side| side * factor);
        std::fs::write(&stl, &mesh).map_err(internal)?;
        std::fs::write(&glb, &scene).map_err(internal)?;
    }
    let nodes = scene_of(&scene).map(|(scene, _)| scene["nodes"].clone());
    let parts = nodes.as_ref().and_then(Value::as_array).map_or(0, |nodes| {
        nodes.iter().filter(|n| n["mesh"].is_u64()).count()
    });
    built.facts = json!({
        "size_mm": size.map(|side| (f64::from(side) * 10.0).round() / 10.0),
        "parts": parts,
        "faces": triangles(&mesh).count(),
    });
    Ok(Ok(built))
}

/// Triangles of a binary STL file: a normal, three corners and two bytes.
fn triangles(stl: &[u8]) -> std::slice::Iter<'_, [u8; 50]> {
    stl.get(84..).unwrap_or(&[]).as_chunks().0.iter()
}

/// Width, depth and height. None without a real object.
fn extent(stl: &[u8]) -> Option<[f32; 3]> {
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for triangle in triangles(stl) {
        for (at, bytes) in triangle[12..48].as_chunks().0.iter().enumerate() {
            let value = f32::from_le_bytes(*bytes);
            low[at % 3] = low[at % 3].min(value);
            high[at % 3] = high[at % 3].max(value);
        }
    }
    let size = [0, 1, 2].map(|axis| high[axis] - low[axis]);
    let longest = size.iter().copied().fold(0.0, f32::max);
    (longest.is_finite() && longest > 0.0 && size.iter().all(|side| *side >= 0.0)).then_some(size)
}

fn resize_stl(stl: &mut [u8], factor: f32) {
    let Some(body) = stl.get_mut(84..) else {
        return;
    };
    for triangle in body.as_chunks_mut::<50>().0 {
        for bytes in triangle[12..48].as_chunks_mut().0 {
            *bytes = (f32::from_le_bytes(*bytes) * factor).to_le_bytes();
        }
    }
}

/// The description in a GLB file and the bytes that follow it.
fn scene_of(glb: &[u8]) -> Option<(Value, &[u8])> {
    if glb.get(..4)? != b"glTF" || glb.get(16..20)? != b"JSON" {
        return None;
    }
    let length = u32::from_le_bytes(glb.get(12..16)?.try_into().ok()?) as usize;
    let end = length.checked_add(20)?;
    let scene = serde_json::from_slice(glb.get(20..end)?).ok()?;
    Some((scene, &glb[end..]))
}

/// The same file with everything below one node that sets the size.
fn resize_glb(glb: &[u8], factor: f32) -> Option<Vec<u8>> {
    let (mut scene, rest) = scene_of(glb)?;
    let at = scene["nodes"].as_array()?.len();
    let shown = scene["scene"].as_u64().unwrap_or(0) as usize;
    let children = scene["scenes"].get_mut(shown)?["nodes"].take();
    children.as_array()?;
    scene["scenes"][shown]["nodes"] = json!([at]);
    scene["nodes"].as_array_mut()?.push(json!({
        "name": "object",
        "scale": [factor, factor, factor],
        "children": children,
    }));
    let mut text = serde_json::to_vec(&scene).ok()?;
    text.resize(text.len().next_multiple_of(4), b' ');
    let whole = u32::try_from(20 + text.len() + rest.len()).ok()?;
    let mut out = b"glTF\x02\0\0\0".to_vec();
    out.extend(whole.to_le_bytes());
    out.extend(u32::try_from(text.len()).ok()?.to_le_bytes());
    out.extend(b"JSON");
    out.extend(text);
    out.extend(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stl(corners: [[f32; 3]; 3]) -> Vec<u8> {
        let mut file = vec![0; 84 + 12];
        for value in corners.iter().flatten() {
            file.extend(value.to_le_bytes());
        }
        file.extend([0, 0]);
        file
    }

    #[test]
    fn the_size_of_a_mesh_is_changed_exactly() {
        let mut file = stl([[-1.0, 0.0, 0.0], [3.0, 0.0, 0.0], [0.0, 2.0, 1.0]]);
        assert_eq!(extent(&file), Some([4.0, 2.0, 1.0]));
        resize_stl(&mut file, 25.0);
        assert_eq!(extent(&file), Some([100.0, 50.0, 25.0]));
        assert_eq!(extent(&[0; 84]), None);
        assert_eq!(extent(b"short"), None);
    }

    #[test]
    fn a_glb_gets_one_node_that_sets_the_size() {
        let text = br#"{"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}]}   "#;
        let mut file = b"glTF\x02\0\0\0\0\0\0\0".to_vec();
        file.extend((text.len() as u32).to_le_bytes());
        file.extend(b"JSON");
        file.extend(text);
        file.extend(b"rest");
        let done = resize_glb(&file, 2.0).unwrap();
        let (scene, rest) = scene_of(&done).unwrap();
        assert_eq!(scene["scenes"][0]["nodes"], json!([1]));
        assert_eq!(scene["nodes"][1]["children"], json!([0]));
        assert_eq!(scene["nodes"][1]["scale"], json!([2.0, 2.0, 2.0]));
        assert_eq!((rest, done.len() % 4), (&b"rest"[..], 0));
        assert_eq!(done[8..12], (done.len() as u32).to_le_bytes());
        assert!(resize_glb(b"no", 2.0).is_none());
    }

    /// Needs the program: LW_SCULTA=path cargo test -- --ignored sculta
    #[tokio::test]
    #[ignore]
    async fn the_real_sculta_builds_and_refuses() {
        let cli = std::path::PathBuf::from(std::env::var_os("LW_SCULTA").unwrap());
        let (system, user) = question(&cli, "a stool", Some(90)).await.unwrap();
        assert!(system.contains("cyl(r,h") && user.contains("90 mm"));
        let stool = "seat = cyl(150, 30, z0=420)\n_leg = cyl(16, 420, z0=0)\nleg = inst(_leg, at=[(110,0,0),(-55,95,0),(-55,-95,0)])\n";
        let built = build(&cli, stool, Some(90)).await.unwrap().ok().unwrap();
        assert_eq!(built.facts["size_mm"], json!([60.0, 60.0, 90.0]));
        assert_eq!(built.facts["parts"], 4);
        for part in ["glb", "stl", "png"] {
            assert!(built.folder.join(format!("model.{part}")).is_file());
        }
        if let Some(keep) = std::env::var_os("LW_KEEP") {
            std::fs::copy(built.folder.join("model.glb"), keep).unwrap();
        }
        let folder = built.folder.clone();
        drop(built);
        assert!(!folder.exists());
        for bad in [
            "a = load(\"program.txt\")",
            "a = load_csv(\"C:/Windows/win.ini\")",
            "a = box(1,",
            "",
        ] {
            assert!(build(&cli, bad, None).await.unwrap().is_err(), "{bad}");
        }
    }
}
