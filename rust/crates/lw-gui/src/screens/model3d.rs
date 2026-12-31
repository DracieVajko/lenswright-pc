//! 3D models from a description: another program writes the object, Blender
//! or Sculta builds it.

use egui::Ui;
use serde_json::Value;

use super::settings::PROVIDERS;
use super::{run_button, Press};
use crate::app::App;
use crate::i18n::tr;
use crate::theme::{self, Icon};

const EXAMPLES: [&str; 4] = [
    "A small wooden stool with three legs and a round seat.",
    "A desk lamp with a round base, a thin bent arm and a cone shade.",
    "A coffee mug with a round handle.",
    "A bookshelf with four shelves and a back panel.",
];

impl App {
    pub fn model3d_page(&mut self, ui: &mut Ui) {
        let blender = self.obj_engine == "blender";
        self.setup(ui, if blender { "sand3d" } else { "sculta" }, &[], "");
        if blender && self.state3d["blender"].is_null() && !self.state3d.is_null() {
            theme::section(ui, "Blender is missing", "", |ui| {
                theme::hint(
                    ui,
                    "Lenswright builds 3D models in Blender, which is free. Install it, then come back.",
                );
                if theme::secondary(ui, "Open blender.org").clicked() {
                    if let Err(error) = lw_engine::open::url("https://www.blender.org/download/") {
                        self.say(error);
                    }
                }
            });
        }
        // Two closures need the app, so it is shared through a cell.
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "Description", "", |ui| {
                    theme::text_field(
                        ui,
                        "What to make",
                        &mut app.obj_prompt,
                        "a small stool with three legs",
                        4,
                        false,
                    );
                    if theme::secondary(ui, "Insert an example").clicked() {
                        let next = EXAMPLES
                            .iter()
                            .position(|text| *text == app.obj_prompt)
                            .map_or(0, |at| (at + 1) % EXAMPLES.len());
                        app.obj_prompt = EXAMPLES[next].into();
                    }
                    theme::hint(
                        ui,
                        "English works best. Clear shapes such as furniture, tools and parts turn out better than people or animals.",
                    );
                    theme::number(
                        ui,
                        "Longest side in mm",
                        "0 leaves the size to the model.",
                        &mut app.obj_size,
                        0..=10_000,
                        5.0,
                    );
                    theme::field(ui, "How it is built");
                    let ways = [("blender", "Blender"), ("sculta", "Sculta")];
                    theme::choice(ui, &mut app.obj_engine, &ways);
                    theme::hint(
                        ui,
                        "Blender also gives a Blender file. Sculta is small and fast and needs no Blender.",
                    );
                    let dust = app.saved_keys.model.to_ascii_lowercase().contains("dust");
                    if app.obj_engine == "sculta" && dust {
                        theme::note(
                            ui,
                            tr("Dust Research can write only for Blender. Choose Blender or another text model."),
                            theme::ink(),
                        );
                    }
                    ui.add_space(4.0);
                    match run_button(ui, "Make the 3D model", &app.object) {
                        Press::Start => app.run_3d(),
                        Press::Stop => app.object.cancel(),
                        Press::None => {}
                    }
                    let stage = app.state3d["stage"].as_str().unwrap_or("");
                    if app.object.busy() && !stage.is_empty() {
                        theme::hint(ui, stage);
                    }
                    let problem = app.object.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
                app.text_model_choice(ui);
            },
            |ui| app.borrow_mut().object_result(ui),
        );
    }

    /// The program and model that write the object.
    fn text_model_choice(&mut self, ui: &mut Ui) {
        theme::section(
            ui,
            "Who writes the object",
            "A text model in another program. Dust Research is made for this; its licence allows only non-commercial use.",
            |ui| {
                let name = |id: &str| {
                    PROVIDERS
                        .iter()
                        .find(|(known, _)| *known == id)
                        .map_or("", |(_, name)| name)
                };
                let mut options = Vec::new();
                let running = |row: &&Value| row["running"] == true;
                let programs = self.connections["programs"].as_array();
                for row in programs.into_iter().flatten().filter(running) {
                    let id = row["id"].as_str().unwrap_or("");
                    for (model, _) in self.program_models(id) {
                        options.push((format!("{id} {model}"), format!("{}  ·  {model}", name(id))));
                    }
                }
                let saved = &self.saved_keys;
                let mut chosen = format!("{} {}", saved.provider, saved.model);
                if saved.provider != "none" && !options.iter().any(|(id, _)| *id == chosen) {
                    let mut label = tr(name(&saved.provider)).to_string();
                    if !saved.model.is_empty() {
                        label = format!("{label}  ·  {}", saved.model);
                    }
                    options.push((chosen.clone(), label));
                }
                if options.is_empty() && !self.connecting.busy() {
                    theme::hint(
                        ui,
                        "No program with a text model is running. Start for example Unsloth, LM Studio or Ollama and search again.",
                    );
                } else if theme::dropdown(ui, "Program and model", &mut chosen, "Choose a model", &options)
                {
                    if let Some((program, model)) = chosen.split_once(' ') {
                        self.choose_text_model(program, model);
                    }
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if self.connecting.busy() {
                        ui.spinner();
                    } else if theme::secondary(ui, "Search again").clicked() {
                        self.find_programs();
                    }
                    if theme::secondary(ui, "Other programs and services").clicked() {
                        self.open(crate::app::Tab::Settings);
                    }
                });
            },
        );
    }

    fn object_result(&mut self, ui: &mut Ui) {
        let Some(object) = &self.object.result else {
            theme::card(ui, |ui| {
                theme::empty(ui, Icon::Shape, "The 3D model will appear here.");
            });
            return;
        };
        let (path, program) = (object.path.clone(), object.program.clone());
        let blend = object.blend;
        theme::section(ui, "Result", "", |ui| {
            let size = object.picture.texture.size_vec2();
            let scale = (ui.available_width() / size.x).min(560.0 / size.y).min(1.0);
            let picture = (object.picture.texture.id(), size * scale);
            ui.add(egui::Image::new(picture).rounding(theme::RADIUS_CTRL));
            theme::note(ui, &object.picture.info, theme::muted());
            theme::hint(
                ui,
                if blend {
                    "It is already kept in Outputs, also as STL and Blender files."
                } else {
                    "It is already kept in Outputs, also as an STL file."
                },
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let blender = !self.state3d["blender"].is_null();
                if blender && theme::primary(ui, "Open in Blender").clicked() {
                    self.open_in_blender(path.clone());
                }
                // Only an open Blender with the add-on can take it.
                if self.state3d["blender_open"] == true
                    && theme::secondary(ui, "Add to the open Blender").clicked()
                {
                    self.send_to_blender(path.clone());
                }
                for (label, part) in [("Save as GLB", "glb"), ("Save as STL", "stl")] {
                    if theme::secondary(ui, label).clicked() {
                        let file = format!("{}{part}", path.trim_end_matches("glb"));
                        let name = file.rsplit('/').next().unwrap_or("model").to_string();
                        self.save_output(format!("/v1/outputs/{file}"), name, "3D models");
                    }
                }
            });
            egui::CollapsingHeader::new(tr("Program that made it"))
                .id_salt("program")
                .show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(program).monospace()).wrap());
                });
        });
    }
}
