use std::path::PathBuf;

/// One text-to-image call for stable-diffusion.cpp's `sd-cli`.
#[derive(Clone, Debug)]
pub struct SdRequest {
    pub model: PathBuf,
    pub prompt: String,
    pub negative: String,
    pub out: PathBuf,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg: f32,
    pub seed: i64,
    /// img2img / inpaint source.
    pub init_image: Option<PathBuf>,
    /// Inpainting mask (white = repaint); only used with init_image.
    pub mask: Option<PathBuf>,
    pub strength: f32,
}

impl SdRequest {
    pub fn args(&self) -> Vec<String> {
        let mut args = vec![
            "-m".into(),
            self.model.display().to_string(),
            "-p".into(),
            self.prompt.clone(),
        ];
        if !self.negative.trim().is_empty() {
            args.push("-n".into());
            args.push(self.negative.clone());
        }
        if let Some(init) = &self.init_image {
            args.push("-i".into());
            args.push(init.display().to_string());
            if let Some(mask) = &self.mask {
                args.push("--mask".into());
                args.push(mask.display().to_string());
            }
            args.push("--strength".into());
            args.push(self.strength.clamp(0.05, 1.0).to_string());
        }
        args.extend([
            "-o".into(),
            self.out.display().to_string(),
            "-W".into(),
            self.width.to_string(),
            "-H".into(),
            self.height.to_string(),
            "--steps".into(),
            self.steps.to_string(),
            "--cfg-scale".into(),
            self.cfg.to_string(),
            "--seed".into(),
            self.seed.to_string(),
        ]);
        args
    }
}

/// Make a picture larger with an ESRGAN model.
pub fn upscale_args(
    model: &std::path::Path,
    input: &std::path::Path,
    output: &std::path::Path,
) -> Vec<String> {
    vec![
        "-M".into(),
        "upscale".into(),
        "--upscale-model".into(),
        model.display().to_string(),
        "-i".into(),
        input.display().to_string(),
        "-o".into(),
        output.display().to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> SdRequest {
        SdRequest {
            model: PathBuf::from("sd15.gguf"),
            prompt: "a red cube, studio light".into(),
            negative: "blurry".into(),
            out: PathBuf::from("out.png"),
            width: 512,
            height: 384,
            steps: 6,
            cfg: 7.0,
            seed: 42,
            init_image: None,
            mask: None,
            strength: 0.75,
        }
    }

    #[test]
    fn prompt_stays_one_argument() {
        let args = request().args();
        let i = args.iter().position(|a| a == "-p").unwrap();
        assert_eq!(args[i + 1], "a red cube, studio light");
    }

    #[test]
    fn includes_size_steps_cfg_and_seed() {
        let args = request().args();
        for flag in ["-W", "-H", "--steps", "--cfg-scale", "--seed", "-o"] {
            assert!(args.iter().any(|a| a == flag), "missing {flag}");
        }
        assert_eq!(
            args[args.iter().position(|a| a == "-n").unwrap() + 1],
            "blurry"
        );
    }

    #[test]
    fn init_image_and_mask_are_forwarded() {
        let mut req = request();
        req.init_image = Some(PathBuf::from("start.png"));
        req.mask = Some(PathBuf::from("mask.png"));
        req.strength = 0.6;
        let args = req.args();
        assert_eq!(
            args[args.iter().position(|a| a == "-i").unwrap() + 1],
            "start.png"
        );
        assert_eq!(
            args[args.iter().position(|a| a == "--mask").unwrap() + 1],
            "mask.png"
        );
        assert_eq!(
            args[args.iter().position(|a| a == "--strength").unwrap() + 1],
            "0.6"
        );
    }

    #[test]
    fn text_to_image_has_no_init_flags() {
        let args = request().args();
        for flag in ["-i", "--mask", "--strength"] {
            assert!(!args.iter().any(|a| a == flag), "{flag}");
        }
    }

    #[test]
    fn blank_negative_is_omitted() {
        let mut req = request();
        req.negative = "   ".into();
        assert!(!req.args().iter().any(|a| a == "-n"));
    }
}
