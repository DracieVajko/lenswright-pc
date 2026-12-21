"""Generic transformers ASR engines for Lenswright PC.

Transformers 5.x ships the classes for these models, so one pipeline covers
several families that would otherwise need NeMo/FunASR:

  qwen3-asr-0.6b / 1.7b   Qwen3ASRForConditionalGeneration (30 languages)
  qwencleo-asr-1.7b       Qwen3-ASR fine-tune (Egyptian Arabic + English)
  cohere-transcribe       CohereAsrForConditionalGeneration (14 languages)
  granite-speech-470m     GraniteSpeech5ForCTC (7 languages, fast)
  granite-speech-2b       GraniteSpeechForConditionalGeneration
  parakeet-v3 / v2        ParakeetForTDT (25 European / English)
  nb-whisper-medium       WhisperForConditionalGeneration (Norwegian)

Weights live in pc/models/<model_id>; sizes and licences are in ASR-MODELS.md.
The engine is explicit: `model=qwen3-asr-0.6b` etc. on /v1/audio/transcriptions.
"""
from __future__ import annotations


import logging
import os
from pathlib import Path
from unified.error_log import suppressed
from .. import runtime_paths

logger = logging.getLogger(__name__)

MODEL_ID = "qwen3-asr-0.6b"
_HERE = Path(__file__).resolve().parent.parent.parent  # pc/

SPECS = {
    "qwen3-asr-0.6b": {
        "label": "Qwen3-ASR 0.6B (30 languages)",
        "license": "Apache-2.0", "size_gb": 1.9,
    },
    "qwen3-asr-1.7b": {
        "label": "Qwen3-ASR 1.7B (30 languages)",
        "license": "Apache-2.0", "size_gb": 4.1,
    },
    "qwencleo-asr-1.7b": {
        "label": "QwenCleo ASR 1.7B (Egyptian Arabic + English)",
        "license": "Apache-2.0", "size_gb": 4.1,
    },
    "cohere-transcribe": {
        "label": "Cohere Transcribe (14 languages)",
        "license": "Apache-2.0", "size_gb": 4.1,
    },
    "granite-speech-470m": {
        "label": "Granite Speech 5.0 470M CTC (7 languages, fast)",
        "license": "Apache-2.0", "size_gb": 0.95,
    },
    "granite-speech-2b": {
        "label": "Granite Speech 5.0 2B (7 languages)",
        "license": "Apache-2.0", "size_gb": 5.0,
    },
    "parakeet-v3": {
        "label": "Parakeet TDT 0.6B v3 (25 European languages)",
        "license": "CC-BY-4.0", "size_gb": 5.7,
    },
    "parakeet-v2": {
        "label": "Parakeet TDT 0.6B v2 (English)",
        "license": "CC-BY-4.0", "size_gb": 2.5,
    },
    "parakeet-unified-en": {
        "label": "Parakeet Unified English (streaming)",
        "license": "see repo card", "size_gb": 2.5,
    },
    "nb-whisper-medium": {
        "label": "NB-Whisper Medium (Norwegian)",
        "license": "Apache-2.0", "size_gb": 3.1,
    },
}

_pipes: dict = {}
_models: dict = {}

LANG_NAMES = {
    "en": "English", "sk": "Slovak", "cs": "Czech", "de": "German",
    "fr": "French", "es": "Spanish", "it": "Italian", "pl": "Polish",
    "ru": "Russian", "uk": "Ukrainian", "zh": "Chinese", "ja": "Japanese",
    "ko": "Korean", "ar": "Arabic", "pt": "Portuguese", "nl": "Dutch",
    "tr": "Turkish", "hi": "Hindi", "th": "Thai", "vi": "Vietnamese",
}

QWEN_ASR_IDS = {"qwen3-asr-0.6b", "qwen3-asr-1.7b", "qwencleo-asr-1.7b"}


def _qwen_model(model_id: str):
    cached = _models.get(model_id)
    if cached is not None:
        return cached
    # Refuse rather than fault: a load that does not fit can kill the process.
    from unified.runtime.ram import refusal as _ram_refusal
    msg = _ram_refusal(_dir(model_id), what=f"{model_id} (ASR)")
    if msg:
        raise RuntimeError(msg)
    import torch
    from transformers import AutoModelForMultimodalLM, AutoProcessor

    from unified.runtime.hardware import torch_device, torch_dtype

    device = torch_device()
    processor = AutoProcessor.from_pretrained(str(_dir(model_id)))
    # Load on the CPU first, then move: device_map strings are not portable
    # across CUDA/ROCm/MPS, and a 1.7B checkpoint fits in RAM.
    model = AutoModelForMultimodalLM.from_pretrained(
        str(_dir(model_id)),
        dtype=torch_dtype() or torch.float32,
    )
    model = model.to(device)
    logger.info("loaded HF ASR %s on %s", model_id, device)
    pair = (processor, model)
    _models[model_id] = pair
    return pair


def _dir(model_id: str) -> Path:
    return runtime_paths.models_dir() / model_id


def is_installed(model_id: str | None = None) -> bool:
    mid = model_id or MODEL_ID
    d = _dir(mid)
    if not (d / "config.json").exists():
        return False
    return (d / "model.safetensors").exists() or any(d.glob("*.safetensors"))


def enabled() -> bool:
    mode = (os.environ.get("LENSWRIGHT_ASR_ENGINE") or "").lower()
    return mode in ("hf", "transformers") or mode.startswith("qwen3-asr")


def release() -> bool:
    had = bool(_pipes or _models)
    _pipes.clear()
    _models.clear()
    try:
        import gc

        import torch
        gc.collect()
        if torch.cuda.is_available():
            torch.cuda.empty_cache()
    except Exception as exc:
        suppressed(logger, "release", exc)
    return had


def _pipeline(model_id: str):
    pipe = _pipes.get(model_id)
    if pipe is not None:
        return pipe
    import torch
    from transformers import pipeline

    from unified.runtime.hardware import torch_device, torch_dtype

    d = _dir(model_id)
    if not d.is_dir():
        raise FileNotFoundError(f"{model_id} not installed in {d}")
    device_name = torch_device()
    device = 0 if device_name == "cuda" else (device_name if device_name == "mps" else -1)
    dtype = torch_dtype() or torch.float32
    logger.info("loading HF ASR %s on %s", model_id, device_name)
    pipe = pipeline("automatic-speech-recognition", model=str(d),
                    device=device, torch_dtype=dtype)
    _pipes[model_id] = pipe
    return pipe


def transcribe(audio_path: str, language: str | None = None,
               model_id: str | None = None) -> tuple[str, str]:
    mid = model_id or MODEL_ID
    if mid in QWEN_ASR_IDS:
        # Native Transformers API (transformers >= 5.13): the processor builds
        # the chat prompt and decodes the language tag + transcription.
        import torch

        processor, model = _qwen_model(mid)
        lang_name = None
        if language and language not in ("auto", ""):
            lang_name = LANG_NAMES.get(language.lower(), language)
        inputs = processor.apply_transcription_request(
            audio=str(audio_path), language=lang_name)
        inputs = inputs.to(model.device, model.dtype)
        with torch.inference_mode():
            output_ids = model.generate(**inputs, max_new_tokens=512, do_sample=False)
        generated = output_ids[:, inputs["input_ids"].shape[1]:]
        parsed = processor.decode(generated, return_format="parsed")[0]
        text = (parsed.get("transcription") or "").strip()
        lang = parsed.get("language") or language or ""
        return text, str(lang)
    pipe = _pipeline(mid)
    kwargs = {"chunk_length_s": 30}
    if language and language not in ("auto", ""):
        kwargs["generate_kwargs"] = {"language": language}
    try:
        out = pipe(audio_path, **kwargs)
    except TypeError:
        out = pipe(audio_path, chunk_length_s=30)
    if isinstance(out, dict):
        text = (out.get("text") or "").strip()
    elif isinstance(out, list) and out and isinstance(out[0], dict):
        text = " ".join((x.get("text") or "").strip() for x in out).strip()
    else:
        text = str(out).strip()
    return text, language or ""
