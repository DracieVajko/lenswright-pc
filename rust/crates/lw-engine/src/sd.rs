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
        assert_eq!(args[args.iter().position(|a| a == "-n").unwrap() + 1], "blurry");
    }

    #[test]
    fn blank_negative_is_omitted() {
        let mut req = request();
        req.negative = "   ".into();
        assert!(!req.args().iter().any(|a| a == "-n"));
    }
}
