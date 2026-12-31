//! Generate, edit, enlarge and describe pictures.

use egui::Ui;

use super::{file_field, file_or_folder_field, picture_result, run_button, Press};
use crate::app::{App, IMAGE_FILES, IMAGE_KINDS, VISION_KINDS};
use crate::theme;

const SIZES: [&str; 5] = ["512x512", "512x768", "768x512", "768x768", "1024x1024"];

const EXAMPLES: [&str; 4] = [
    "a red fox curled up beneath paper lanterns, ink wash style, gentle shadows",
    "a tiny moss garden on a windowsill, rain on the glass, warm film photography",
    "a neon sign reading OPEN LATE reflected in a puddle on a city street at night",
    "a glass terrarium with a miniature city, glowing shop windows, evening light",
];

impl App {
    /// Settings shared by the pages that paint with an image model.
    fn painting_options(&mut self, ui: &mut Ui) {
        let models = self.models_of(IMAGE_KINDS);
        theme::dropdown(
            ui,
            "Model",
            &mut self.image_model,
            "No image model yet",
            &models,
        );
        let sizes: Vec<(String, String)> = SIZES
            .iter()
            .map(|size| (size.to_string(), size.replace('x', " × ")))
            .collect();
        theme::dropdown(ui, "Size", &mut self.size, "512 × 512", &sizes);
        ui.add_space(6.0);
        theme::number(
            ui,
            "Steps",
            "More steps take longer and add detail. 20 is a good start.",
            &mut self.steps,
            1..=50,
            1.0,
        );
        theme::toggle(
            ui,
            "A different picture each time",
            "Switch it off to repeat a picture with its number.",
            &mut self.seed_new,
        );
        if !self.seed_new {
            theme::number(
                ui,
                "Seed",
                "The same number and text give the same picture.",
                &mut self.seed,
                0..=2_147_483_647,
                1.0,
            );
        }
    }

    pub fn generate_page(&mut self, ui: &mut Ui) {
        self.setup(ui, "sd-cpp", IMAGE_KINDS, "Image model");
        let mut save = false;
        // Two closures need the app, so it is shared through a cell.
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "Description", "", |ui| {
                    theme::text_field(
                        ui,
                        "What should be in the picture",
                        &mut app.prompt,
                        "a red fox in the snow, morning light",
                        4,
                        false,
                    );
                    theme::text_field(
                        ui,
                        "What should not be there (optional)",
                        &mut app.negative,
                        "blurry, text, watermark",
                        2,
                        false,
                    );
                    if theme::secondary(ui, "Insert an example").clicked() {
                        let next = EXAMPLES
                            .iter()
                            .position(|text| *text == app.prompt)
                            .map_or(0, |at| (at + 1) % EXAMPLES.len());
                        app.prompt = EXAMPLES[next].into();
                    }
                    match run_button(ui, "Make the picture", &app.generate) {
                        Press::Start => app.run_generate(),
                        Press::Stop => app.generate.cancel(),
                        Press::None => {}
                    }
                    let problem = app.generate.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
                theme::section(ui, "Options", "", |ui| {
                    app.painting_options(ui);
                    theme::number(ui, "Number of pictures", "", &mut app.count, 1..=4, 1.0);
                    theme::number(
                        ui,
                        "Guidance",
                        "How strictly the picture follows the text.",
                        &mut app.guidance,
                        1.0..=20.0,
                        0.5,
                    );
                });
            },
            |ui| save = picture_result(ui, &app.borrow().generate),
        );
        if save {
            self.save_picture(|app| app.generate.result.as_ref().map(|p| p.png.clone()));
        }
    }

    pub fn edit_page(&mut self, ui: &mut Ui) {
        // Another colour needs no model.
        if self.edit_mode != "color" {
            self.setup(ui, "sd-cpp", IMAGE_KINDS, "Image model");
        }
        let mut save = false;
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "What to do", "", |ui| {
                    theme::choice(
                        ui,
                        &mut app.edit_mode,
                        &[
                            ("edits", "Change"),
                            ("inpaint", "Fill a part"),
                            ("remove", "Remove a thing"),
                            ("color", "Change a colour"),
                            ("outpaint", "Extend the edges"),
                            ("restore", "Repair an old photo"),
                            ("colorize", "Add colour"),
                        ],
                    );
                    theme::hint(
                        ui,
                        match app.edit_mode.as_str() {
                            "inpaint" => "Only the part that is white in the mask is painted again.",
                            "remove" => "What is white in the mask disappears and the surroundings continue there.",
                            "color" => "What is white in the mask gets another colour, light and shadow stay.",
                            "outpaint" => "The picture moves to the middle and the space around it is painted.",
                            "restore" => "Removes scratches, stains and fading. The model repaints the photo, so check faces.",
                            "colorize" => "Guesses natural colours for a black and white photo.",
                            _ => "The whole picture is painted again to match your text.",
                        },
                    );
                    if file_field(ui, "Picture", &mut app.edit_file, "Pictures", IMAGE_FILES) {
                        app.edit.problem = None;
                    }
                    if matches!(app.edit_mode.as_str(), "inpaint" | "remove" | "color") {
                        file_field(ui, "Mask", &mut app.edit_mask, "Pictures", IMAGE_FILES);
                    }
                    if app.edit_mode == "outpaint" {
                        theme::number(
                            ui,
                            "Added on each side (%)",
                            "",
                            &mut app.edit_margin,
                            5..=100,
                            5.0,
                        );
                    }
                    if app.edit_mode == "color" {
                        let name = theme::field(ui, "New colour");
                        ui.color_edit_button_srgb(&mut app.edit_colour)
                            .labelled_by(name.id);
                    } else {
                        theme::text_field(
                            ui,
                            "What should be there",
                            &mut app.edit_prompt,
                            "the same garden in autumn, golden leaves",
                            3,
                            false,
                        );
                    }
                    match run_button(ui, "Start", &app.edit) {
                        Press::Start => app.run_edit(),
                        Press::Stop => app.edit.cancel(),
                        Press::None => {}
                    }
                    let problem = app.edit.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
                if app.edit_mode == "color" {
                    return;
                }
                theme::section(ui, "Options", "", |ui| {
                    app.painting_options(ui);
                    theme::number(
                        ui,
                        "Strength",
                        "Low keeps the original, 1 paints it completely new.",
                        &mut app.edit_strength,
                        0.05..=1.0,
                        0.05,
                    );
                });
            },
            |ui| save = picture_result(ui, &app.borrow().edit),
        );
        if save {
            self.save_picture(|app| app.edit.result.as_ref().map(|p| p.png.clone()));
        }
    }

    pub fn upscale_page(&mut self, ui: &mut Ui) {
        let mut save = false;
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "Picture", "", |ui| {
                    if file_or_folder_field(
                        ui,
                        "Picture",
                        &mut app.up_file,
                        "Pictures",
                        IMAGE_FILES,
                    ) {
                        app.upscale.problem = None;
                    }
                    theme::field(ui, "How much larger");
                    theme::choice(
                        ui,
                        &mut app.up_scale,
                        &[("2", "2 ×"), ("3", "3 ×"), ("4", "4 ×")],
                    );
                    theme::hint(
                        ui,
                        "With a Real-ESRGAN model on the disk the engine adds detail. Without one the picture is only enlarged smoothly.",
                    );
                    match run_button(ui, "Enlarge", &app.upscale) {
                        Press::Start => app.run_upscale(),
                        Press::Stop => app.upscale.cancel(),
                        Press::None => {}
                    }
                    let problem = app.upscale.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
            },
            |ui| save = picture_result(ui, &app.borrow().upscale),
        );
        if save {
            self.save_picture(|app| app.upscale.result.as_ref().map(|p| p.png.clone()));
        }
    }

    pub fn caption_page(&mut self, ui: &mut Ui) {
        self.setup(ui, "llama-cpp", VISION_KINDS, "Model that sees pictures");
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "Picture", "", |ui| {
                    theme::choice(
                        ui,
                        &mut app.cap_mode,
                        &[("caption", "Describe it"), ("ocr", "Read its text")],
                    );
                    if file_or_folder_field(
                        ui,
                        "Picture",
                        &mut app.cap_file,
                        "Pictures",
                        IMAGE_FILES,
                    ) {
                        app.caption.problem = None;
                    }
                    theme::text_field(
                        ui,
                        "Question or instruction (optional)",
                        &mut app.cap_prompt,
                        "How many people are in the picture?",
                        2,
                        false,
                    );
                    let models = app.models_of(VISION_KINDS);
                    theme::dropdown(
                        ui,
                        "Model",
                        &mut app.vision_model,
                        "No model that sees pictures yet",
                        &models,
                    );
                    match run_button(ui, "Start", &app.caption) {
                        Press::Start => app.run_caption(),
                        Press::Stop => app.caption.cancel(),
                        Press::None => {}
                    }
                    let problem = app.caption.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
            },
            |ui| {
                let app = &mut **app.borrow_mut();
                let text = app.caption.result.clone();
                app.text_result(ui, text.as_deref(), "picture.txt");
            },
        );
    }

    fn save_picture(&mut self, png: fn(&App) -> Option<Vec<u8>>) {
        if let Some(png) = png(self) {
            let name = chrono::Local::now().format("lenswright-%Y%m%d-%H%M%S.png");
            self.save_file(&png, &name.to_string(), "Pictures");
        }
    }
}
