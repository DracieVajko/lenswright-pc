//! Every page is painted off screen: no window, no graphics card needed for
//! the text checks. Set `LW_PICTURES` to a folder to also save pictures.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::json;

use crate::app::{App, Tab};
use crate::i18n;
use crate::native_settings::NativeSettings;
use crate::theme;

/// Theme and language are global, so these tests run one at a time.
pub(crate) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lenswright-ui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Example data; nothing here is real.
fn fill(app: &mut App) {
    app.settings = json!({"engines": {
        "sd": {"available": true}, "les": {"available": false}, "whisper": {"available": true}}});
    app.models = vec![
        json!({"id": "stable-diffusion-1.5", "kind": "image", "installed": true, "size_bytes": 1_763_578_176u64}),
        json!({"id": "whisper-small", "kind": "audio", "installed": true, "size_bytes": 190_085_487}),
    ];
    app.image_model = "stable-diffusion-1.5".into();
    app.audio_model = "whisper-small".into();
    app.catalogue = lw_server::models::ready_models()
        .iter()
        .cloned()
        .map(|mut m| {
            m["size_bytes"] = json!(1_500_000_000u64);
            m["installed"] = json!(m["id"] == "whisper-small");
            m
        })
        .collect();
    let variants = json!([{"id": "vulkan", "label": "Vulkan", "size_bytes": 45_000_000},
                          {"id": "cpu", "label": "CPU", "size_bytes": 20_000_000}]);
    app.engines = vec![
        json!({"id": "sd-cpp", "installed": true, "version": "master-1", "license": "MIT", "variants": variants}),
        json!({"id": "llama-cpp", "installed": false, "version": "b1", "license": "MIT",
               "recommended_variant": "vulkan", "variants": variants}),
        json!({"id": "ffmpeg", "installed": false, "version": "8", "license": "LGPL", "variants": []}),
    ];
    app.outputs = vec![
        json!({"name": "20261226-fox.png", "path": "image/fox.png", "kind": "image", "size": 412_000, "elapsed": 37.2}),
        json!({"name": "20261226-meeting.txt", "path": "text/meeting.txt", "kind": "text", "size": 2_100}),
    ];
    app.resident = vec![json!({"engine": "whisper.cpp", "model": "ggml-small-q5_1.bin"})];
    app.tasks = vec![
        json!({"id": "a", "name": "Example", "enabled": true, "last_run": 1_790_000_000.0, "next_run": 1_790_090_000.0,
            "schedule": {"type": "daily", "hour": 2, "minute": 0}}),
        json!({"id": "b", "name": "Example 2", "enabled": false, "schedule": {"type": "interval", "minutes": 60},
            "last_result": {"steps": [{"error": "The file is too large."}]}}),
        json!({"id": "c", "name": "Example 3", "schedule": {"type": "manual"}}),
    ];
    app.autostart = json!({"enabled": true, "current": true});
    app.voices = vec![("system".into(), "System voice".into())];
    app.keys.provider = "openai".into();
    app.saved_keys = app.keys.clone();
    app.update.result = Some(json!({"update_available": true, "latest_version": "9.9.9",
        "can_install": true, "size_bytes": 9_000_000, "notes": "Example"}));
    app.connections = json!({"programs": [
        {"id": "unsloth", "running": true, "models": ["example/dust-research-v1-9b-GGUF"]},
        {"id": "ollama", "running": false, "models": []}]});
    app.state3d = json!({"library": true, "blender": null, "stage": "Blender builds the object"});
}

struct Screen {
    app: App,
    ctx: egui::Context,
    _rt: tokio::runtime::Runtime,
    dir: PathBuf,
}

fn screen(name: &str, change: impl FnOnce(&mut NativeSettings)) -> Screen {
    let dir = folder(name);
    let (info, rt) = crate::server::start(dir.join("models"), dir.clone(), 0, false, 30).unwrap();
    let mut native = NativeSettings {
        theme: "dark".into(),
        language: "en".into(),
        ..Default::default()
    };
    change(&mut native);
    let ctx = egui::Context::default();
    let mut app = App::new(
        &ctx,
        info,
        rt.handle().clone(),
        false,
        native,
        dir.clone(),
        None,
    );
    // Let the first answers of the empty server arrive before the examples.
    std::thread::sleep(Duration::from_millis(700));
    app.handle_events(&ctx);
    fill(&mut app);
    Screen {
        app,
        ctx,
        _rt: rt,
        dir,
    }
}

fn visit(screen: &mut Screen, mut each: impl FnMut(&str, &mut Screen)) {
    for (_, tab) in Tab::ALL {
        screen.app.tab = tab;
        let views: &[&str] = match tab {
            Tab::Models => &["installed", "catalogue", "engines", "own"],
            _ => &[""],
        };
        for view in views {
            if !view.is_empty() {
                screen.app.models_view = (*view).into();
            }
            screen.app.new_task.open = tab == Tab::Tasks;
            screen.app.new_task.clean_up = true;
            let name = format!("{}{view}", tab.name().to_lowercase());
            each(&name, screen);
        }
    }
}

/// Paint without a graphics card and return the painted texts.
fn paint(screen: &mut Screen, size: [f32; 2]) -> Vec<String> {
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
        ..Default::default()
    };
    let ctx = screen.ctx.clone();
    let _ = ctx.run(input(), |ctx| screen.app.frame(ctx));
    let output = ctx.run(input(), |ctx| screen.app.frame(ctx));
    let mut texts = Vec::new();
    fn collect(shape: &egui::Shape, texts: &mut Vec<(String, f32)>) {
        match shape {
            egui::Shape::Text(text) => {
                let right = text.visual_bounding_rect().right();
                texts.push((text.galley.text().to_string(), right));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, texts)),
            _ => {}
        }
    }
    for shape in &output.shapes {
        collect(&shape.shape, &mut texts);
    }
    for (text, right) in texts.iter().filter(|(text, _)| !text.is_empty()) {
        let tab = screen.app.tab;
        assert!(
            *right <= size[0],
            "{tab:?}, {size:?}: cut off at {right}: {text}"
        );
    }
    texts.into_iter().map(|(text, _)| text).collect()
}

/// Texts painted over each other, as "first / second".
fn overlaps(screen: &mut Screen, size: [f32; 2]) -> Vec<String> {
    fn collect(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(text) => {
                for row in &text.galley.rows {
                    let rect = row.rect.translate(text.pos.to_vec2()).intersect(clip);
                    if !row.text().trim().is_empty() && rect.is_positive() {
                        out.push((row.text(), rect.shrink(2.0)));
                    }
                }
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, clip, out)),
            _ => {}
        }
    }
    let ctx = screen.ctx.clone();
    let mut texts = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| screen.app.frame(ctx));
        texts.clear();
        for shape in &output.shapes {
            collect(&shape.shape, shape.clip_rect, &mut texts);
        }
    }
    let mut found = Vec::new();
    for (i, (a, ra)) in texts.iter().enumerate() {
        for (b, rb) in &texts[i + 1..] {
            if ra.intersect(*rb).is_positive() {
                found.push(format!("{a} / {b}"));
            }
        }
    }
    found
}

#[test]
fn no_text_covers_another_while_downloading() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut found = Vec::new();
    for language in ["en", "sk", "de", "uk", "hu", "fr"] {
        let mut screen = screen("overlap", |n| {
            n.language = language.into();
            n.reduce_motion = true;
        });
        for (percent, engines) in [(0, false), (100, false), (0, true)] {
            let app = &mut screen.app;
            let ready = json!({"available": engines});
            app.settings = json!({"engines": {"sd": ready, "les": ready, "whisper": ready}});
            for engine in &mut app.engines {
                engine["installed"] = json!(engines);
                engine["installing"] = if engines { json!(null) } else { json!(percent) };
            }
            app.models = vec![
                json!({"id": "stable-diffusion-1.5", "kind": "image", "installed": false, "install_state": "downloading", "install_progress": percent}),
                json!({"id": "whisper-large-v3-turbo", "kind": "audio", "installed": false, "install_state": "downloading", "install_progress": percent}),
                json!({"id": "qwen3-vl-2b", "kind": "vlm", "installed": false, "install_state": "downloading", "install_progress": percent}),
            ];
            for size in [
                [480.0, 2400.0],
                [700.0, 2400.0],
                [1180.0, 820.0],
                [1920.0, 1017.0],
            ] {
                visit(&mut screen, |name, s| {
                    for pair in overlaps(s, size) {
                        found.push(format!("{language} {percent} {size:?} {name}: {pair}"));
                    }
                });
            }
        }
        let _ = std::fs::remove_dir_all(&screen.dir);
    }
    assert!(
        found.is_empty(),
        "{} overlaps:\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn the_overview_follows_downloads_started_anywhere() {
    use crate::app::{Readiness, AUDIO_KINDS, IMAGE_KINDS, VISION_KINDS};
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut screen = screen("ready", |_| {});
    let app = &mut screen.app;
    let engines = |on: bool| json!({"engines": {"sd": {"available": on}, "les": {"available": on}, "whisper": {"available": on}}});
    for (engine, kinds, model, kind) in [
        ("sd-cpp", IMAGE_KINDS, "stable-diffusion-1.5", "image"),
        ("llama-cpp", VISION_KINDS, "qwen3-vl-2b", "vlm"),
        ("whisper-cpp", AUDIO_KINDS, "whisper-large-v3", "audio"),
    ] {
        app.settings = engines(false);
        app.engines = vec![json!({"id": engine, "installed": false})];
        app.models = vec![];
        assert_eq!(app.readiness(engine, kinds), Readiness::Missing);
        // The engine comes from another window, then its model.
        app.engines = vec![json!({"id": engine, "installed": false, "installing": 12})];
        assert_eq!(app.readiness(engine, kinds), Readiness::Downloading(12));
        app.settings = engines(true);
        app.engines = vec![json!({"id": engine, "installed": true})];
        app.models = vec![
            json!({"id": model, "kind": kind, "installed": false, "install_state": "downloading", "install_progress": 40}),
        ];
        assert_eq!(app.readiness(engine, kinds), Readiness::Downloading(40));
        app.models =
            vec![json!({"id": model, "kind": kind, "installed": true, "install_state": "done"})];
        assert_eq!(app.readiness(engine, kinds), Readiness::Ready);
    }
    // 3D needs its engine but no model, reading aloud needs neither.
    app.settings = json!({"engines": {"sand3d": {"available": false}}});
    app.engines = vec![json!({"id": "sand3d", "installed": false})];
    assert_eq!(app.readiness("sand3d", &[]), Readiness::Missing);
    app.engines = vec![json!({"id": "sand3d", "installed": false, "installing": 7})];
    assert_eq!(app.readiness("sand3d", &[]), Readiness::Downloading(7));
    app.settings = json!({"engines": {"sand3d": {"available": true}}});
    assert_eq!(app.readiness("sand3d", &[]), Readiness::Ready);
    assert_eq!(app.readiness("", &[]), Readiness::Ready);
    // Qwen3-ASR hears with llama.cpp, so whisper.cpp alone is not enough.
    app.models = vec![json!({"id": "qwen3-asr-1.7b", "kind": "audio", "installed": true})];
    app.settings =
        json!({"engines": {"les": {"available": false}, "whisper": {"available": true}}});
    assert_eq!(
        app.readiness("whisper-cpp", AUDIO_KINDS),
        Readiness::Missing
    );
    let _ = std::fs::remove_dir_all(&screen.dir);
}

#[test]
fn every_text_has_a_slovak_translation() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut screen = screen("slovak", |n| n.language = "sk".into());
    i18n::MISSING.lock().unwrap().clear();
    // Very tall, so nothing is left out because it is below the edge.
    visit(&mut screen, |_, s| {
        paint(s, [1200.0, 6000.0]);
        paint(s, [480.0, 6000.0]);
    });
    for mode in [
        "inpaint", "remove", "color", "outpaint", "restore", "colorize",
    ] {
        screen.app.tab = Tab::Edit;
        screen.app.edit_mode = mode.into();
        paint(&mut screen, [1200.0, 3000.0]);
    }
    for mode in ["video", "image", "extract", "trim", "info"] {
        screen.app.tab = Tab::Convert;
        screen.app.conv_mode = mode.into();
        paint(&mut screen, [1200.0, 3000.0]);
    }
    screen.app.tab = Tab::Transcribe;
    for ended in [None, Some(Duration::from_secs(65))] {
        screen.app.recording = Some(crate::app::Recording {
            sources: vec![Default::default()],
            since: std::time::Instant::now(),
            ended,
            live: true,
            text: String::new(),
        });
        paint(&mut screen, [1200.0, 3000.0]);
        paint(&mut screen, [480.0, 6000.0]);
    }
    screen.app.recording = None;
    screen.app.audio_model = "qwen3-asr".into();
    paint(&mut screen, [1200.0, 3000.0]);
    // Names of the examples and programs, and texts that were already put together in
    // Slovak before a widget got them.
    let known = [
        "Example",
        "Example 2",
        "Example 3",
        "whisper.cpp",
        "Blender",
        "Sculta",
    ];
    let done = |text: &str| {
        text.contains("  ·  ")
            || crate::slovak::TEXTS.iter().any(|(_, sk)| {
                let (start, end) = sk.split_once("{}").unwrap_or((sk, ""));
                text.starts_with(start) && text.ends_with(end) && start.len() + end.len() > 4
            })
    };
    let mut missing = std::mem::take(&mut *i18n::MISSING.lock().unwrap());
    missing
        .retain(|t| !known.contains(&t.as_str()) && !done(t) && t.chars().any(char::is_alphabetic));
    assert!(missing.is_empty(), "no Slovak text for: {missing:#?}");
    let _ = std::fs::remove_dir_all(&screen.dir);
}

/// The live transcript reaches the server; without an engine it says why.
#[test]
fn a_live_transcript_talks_to_the_server() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let screen = screen("live", |_| {});
    let api = screen.app.api.clone();
    let (tx, sound) = tokio::sync::mpsc::unbounded_channel();
    tx.send(vec![0; 16_000]).unwrap();
    drop(tx);
    let (tx, loud) = tokio::sync::mpsc::unbounded_channel();
    tx.send(vec![9_000; 16_000]).unwrap();
    drop(tx);
    let problems = std::sync::Mutex::new(Vec::new());
    screen._rt.block_on(async {
        for sound in [sound, loud] {
            crate::record::write_down(
                &api,
                "none",
                crate::record::Source::Microphone,
                ("whisper-small", "sk"),
                sound,
                |line| panic!("{line}"),
                |problem| problems.lock().unwrap().push(problem.text),
            )
            .await
            .unwrap();
        }
    });
    let problems = problems.into_inner().unwrap();
    // Silence is not sent at all.
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("whisper"), "{problems:?}");
    let _ = std::fs::remove_dir_all(&screen.dir);
}

/// Needs sound devices: `LW_RECORD=mic` or `computer`, and a stand-in for
/// whisper.cpp in `LW_WHISPER_CLI`.
#[test]
#[ignore]
fn a_real_recording() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut screen = screen("real", |_| {});
    let which = std::env::var("LW_RECORD").unwrap();
    let model = screen.dir.join("models/whisper-small");
    std::fs::create_dir_all(&model).unwrap();
    std::fs::write(model.join("ggml-small.bin"), vec![0; 2_000_000]).unwrap();
    // Another one, so that the text shows whether the chosen one was used.
    std::fs::write(screen.dir.join("models/ggml-turbo.bin"), vec![0; 3_000_000]).unwrap();
    screen.app.rec_microphone = which.contains("mic");
    screen.app.rec_computer = which.contains("computer");
    screen.app.start_recording();
    let (mut top, begun) = (0, std::time::Instant::now());
    while screen.app.recording.is_some() && begun.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(50));
        let ctx = screen.ctx.clone();
        screen.app.handle_events(&ctx);
        if let Some(recording) = &screen.app.recording {
            for shared in &recording.sources {
                top = top.max(shared.level.load(std::sync::atomic::Ordering::Relaxed));
            }
            if recording.ended.is_none() && begun.elapsed() > Duration::from_secs(8) {
                screen.app.stop_recording();
            }
        }
    }
    println!("loudest {top}, problem {:?}", screen.app.rec_problem);
    println!("text {:?}", screen.app.transcribe.result);
    for kind in ["audio", "text"] {
        let files = std::fs::read_dir(screen.dir.join("outputs").join(kind));
        for file in files.into_iter().flatten().flatten() {
            println!("{:?} {}", file.path(), file.metadata().unwrap().len());
            if kind == "text" {
                println!("{}", std::fs::read_to_string(file.path()).unwrap());
            }
        }
    }
    assert!(screen.app.recording.is_none(), "did not end");
    assert!(screen.app.tr_file.is_some());
    std::fs::remove_dir_all(&screen.dir).unwrap();
}

#[test]
fn a_dropped_file_stays_on_the_convert_page() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut screen = screen("dropped", |_| {});
    for file in ["a.mp3", "b.png"] {
        screen.app.tab = Tab::Convert;
        screen.app.handle_dropped(PathBuf::from(file));
        assert!(screen.app.tab == Tab::Convert);
        assert_eq!(screen.app.conv_file, Some(PathBuf::from(file)));
    }
    let _ = std::fs::remove_dir_all(&screen.dir);
}

/// Texts of rare messages are not painted above, so look into the code.
#[test]
fn fixed_messages_in_the_code_are_translated() {
    let table: std::collections::HashSet<&str> =
        crate::slovak::TEXTS.iter().map(|(en, _)| *en).collect();
    let mut missing = Vec::new();
    for source in [
        include_str!("app.rs"),
        include_str!("api.rs"),
        include_str!("record.rs"),
        include_str!("shell.rs"),
        include_str!("tray.rs"),
        include_str!("screens/mod.rs"),
        include_str!("screens/library.rs"),
        include_str!("screens/convert.rs"),
        include_str!("screens/model3d.rs"),
        include_str!("screens/pictures.rs"),
        include_str!("screens/settings.rs"),
        include_str!("screens/sound.rs"),
    ] {
        let source = source.split("mod tests").next().unwrap();
        for call in ["tr(", "trf(", "Problem::new(", "Self::new("] {
            for part in source.split(call).skip(1) {
                let Some(rest) = part.trim_start().strip_prefix('"') else {
                    continue;
                };
                let text = rest.split('"').next().unwrap();
                if text.replace("\\n", "").contains(char::is_alphabetic) && !table.contains(text) {
                    missing.push(text.to_string());
                }
            }
        }
    }
    assert!(missing.is_empty(), "no Slovak text for: {missing:#?}");
}

#[test]
fn colours_are_readable() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    fn light(c: egui::Color32) -> f64 {
        let part = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
    }
    let contrast = |a, b| {
        let (a, b) = (light(a), light(b));
        (f64::max(a, b) + 0.05) / (f64::min(a, b) + 0.05)
    };
    for dark in [true, false] {
        for (accent, ..) in theme::ACCENTS {
            theme::select(dark, accent, false);
            let texts = [
                ("ink", theme::ink()),
                ("ink_soft", theme::ink_soft()),
                ("muted", theme::muted()),
                ("accent", theme::accent()),
                ("ok", theme::ok()),
                ("warn", theme::warn()),
                ("err", theme::err()),
            ];
            let backs = [
                ("bg", theme::bg()),
                ("sidebar", theme::sidebar_bg()),
                ("surface", theme::surface()),
                ("surface_alt", theme::surface_alt()),
                ("input", theme::input_bg()),
                ("accent_bg", theme::accent_bg()),
            ];
            for (name, text) in texts {
                for (place, back) in backs {
                    let c = contrast(text, back);
                    assert!(c >= 4.5, "{name} on {place}, {accent}, dark {dark}: {c:.2}");
                }
            }
            for color in [theme::ok(), theme::warn(), theme::err(), theme::accent()] {
                let badge = theme::mix(theme::surface(), color, 0.12);
                assert!(
                    contrast(color, badge) >= 4.5,
                    "badge, {accent}, dark {dark}"
                );
            }
            assert!(
                contrast(theme::on_accent(), theme::accent()) >= 4.5,
                "{accent} {dark}"
            );
            assert!(contrast(theme::border_strong(), theme::surface()) >= 3.0);
        }
    }
}

#[test]
fn the_look_changes_at_once_and_is_kept() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut screen = screen("look", |_| {});
    let ctx = screen.ctx.clone();
    screen.app.tab = Tab::Overview;
    assert!(paint(&mut screen, [1200.0, 900.0]).contains(&"Overview".to_string()));
    screen.app.native.language = "sk".into();
    screen.app.native.theme = "light".into();
    screen.app.native.accent = "plum".into();
    screen.app.save_native();
    screen.app.apply_look(&ctx);
    assert!(paint(&mut screen, [1200.0, 900.0]).contains(&"Prehľad".to_string()));
    assert!(!theme::is_dark());
    let saved = NativeSettings::load(&screen.dir);
    assert_eq!(
        (saved.theme.as_str(), saved.accent.as_str()),
        ("light", "plum")
    );
    assert!(!screen.app.restart_needed(), "the look needs no restart");
    screen.app.native.port = 9001;
    assert!(screen.app.restart_needed());
    screen.app.reset_look();
    assert_eq!(NativeSettings::load(&screen.dir).accent, "sage");
    let _ = std::fs::remove_dir_all(&screen.dir);
}

/// Fill triangles on the processor, good enough to look at a page.
struct Painter {
    pixels: image::RgbaImage,
    textures: std::collections::HashMap<egui::TextureId, egui::ColorImage>,
}

impl Painter {
    fn load(&mut self, delta: &egui::TexturesDelta) {
        for (id, part) in &delta.set {
            let new = match &part.image {
                egui::ImageData::Color(image) => (**image).clone(),
                egui::ImageData::Font(image) => egui::ColorImage {
                    size: image.size,
                    pixels: image.srgba_pixels(None).collect(),
                },
            };
            let Some([left, top]) = part.pos else {
                self.textures.insert(*id, new);
                continue;
            };
            let whole = self.textures.get_mut(id).unwrap();
            for y in 0..new.size[1] {
                for x in 0..new.size[0] {
                    whole[(left + x, top + y)] = new[(x, y)];
                }
            }
        }
    }

    fn draw(&mut self, clip: egui::Rect, mesh: &egui::Mesh) {
        let Some(texture) = self.textures.get(&mesh.texture_id) else {
            return;
        };
        let (w, h) = self.pixels.dimensions();
        for corner in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[corner[i] as usize]);
            let area = (b.pos - a.pos).rot90().dot(c.pos - a.pos);
            if area == 0.0 {
                continue;
            }
            let bounds = egui::Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
            let range = |from: f32, to: f32, max: u32| {
                (from.floor().max(0.0) as u32)..(to.ceil().clamp(0.0, max as f32) as u32)
            };
            for y in range(bounds.top(), bounds.bottom(), h) {
                for x in range(bounds.left(), bounds.right(), w) {
                    let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                    if !clip.contains(p) {
                        continue;
                    }
                    let part =
                        |from: egui::Pos2, to: egui::Pos2| (to - from).rot90().dot(p - from) / area;
                    let (u, v, t) = (part(b.pos, c.pos), part(c.pos, a.pos), part(a.pos, b.pos));
                    if u < 0.0 || v < 0.0 || t < 0.0 {
                        continue;
                    }
                    let at = |i: usize| {
                        let uv = [a, b, c].map(|c| [c.uv.x, c.uv.y][i]);
                        let place = uv[0] * u + uv[1] * v + uv[2] * t;
                        ((place * texture.size[i] as f32) as usize).min(texture.size[i] - 1)
                    };
                    let texel = texture[(at(0), at(1))];
                    let mut source = [0.0; 4];
                    for (i, value) in source.iter_mut().enumerate() {
                        let [ca, cb, cc] = [a, b, c].map(|c| f32::from(c.color[i]));
                        *value = (ca * u + cb * v + cc * t) * f32::from(texel[i]) / 255.0;
                    }
                    let pixel = self.pixels.get_pixel_mut(x, y);
                    for i in 0..3 {
                        let under = f32::from(pixel[i]) * (1.0 - source[3] / 255.0);
                        pixel[i] = (source[i] + under).round().min(255.0) as u8;
                    }
                }
            }
        }
    }
}

/// `LW_PICTURES=folder cargo test -p lw-gui pictures -- --ignored`
#[test]
#[ignore = "only for looking at the pages"]
fn pictures() {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let out = PathBuf::from(std::env::var_os("LW_PICTURES").expect("LW_PICTURES"));
    std::fs::create_dir_all(&out).unwrap();
    for (label, dark, language, size) in [
        ("dark-en", true, "en", [1280.0_f32, 900.0_f32]),
        ("light-sk", false, "sk", [1280.0, 900.0]),
        ("small-sk", true, "sk", [520.0, 900.0]),
        ("small-de", false, "de", [520.0, 900.0]),
        ("dark-uk", true, "uk", [1280.0, 900.0]),
        ("light-hu", false, "hu", [1280.0, 900.0]),
    ] {
        let mut screen = screen(label, |n| {
            n.language = language.into();
            n.theme = if dark { "dark" } else { "light" }.into();
            n.reduce_motion = true;
        });
        screen.app.server.open_to_lan = true;
        screen.app.server.refresh_addresses();
        let black = image::Rgba([0, 0, 0, 255]);
        let mut painter = Painter {
            pixels: image::RgbaImage::from_pixel(size[0] as u32, size[1] as u32, black),
            textures: Default::default(),
        };
        visit(&mut screen, |name, s| {
            let ctx = s.ctx.clone();
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| s.app.frame(ctx));
                painter.load(&output.textures_delta);
                painter.pixels.pixels_mut().for_each(|p| *p = black);
                for part in ctx.tessellate(output.shapes, 1.0) {
                    if let egui::epaint::Primitive::Mesh(mesh) = &part.primitive {
                        painter.draw(part.clip_rect, mesh);
                    }
                }
            }
            painter
                .pixels
                .save(out.join(format!("{label}-{name}.png")))
                .unwrap();
        });
        let _ = std::fs::remove_dir_all(&screen.dir);
    }
}
