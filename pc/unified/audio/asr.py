"""Registry for the optional, non-Whisper ASR engines.

Nemotron and Sherpa-ONNX used to be dispatched by an if/elif ladder in the HTTP
layer, and each module repeated the same install/init/transcribe skeleton. This
module gives them one small contract: resolve a request model name once, then
call ``installed()`` / ``transcribe()`` without knowing which module is behind
it.
"""

from dataclasses import dataclass
from typing import Protocol


class AsrEngineModule(Protocol):
    """The part of an engine module this registry depends on."""

    MODEL_ID: str

    def enabled(self) -> bool: ...

    def is_installed(self, model_id: str | None = None) -> bool: ...

    def transcribe(
        self,
        audio_path: str,
        language: str | None = None,
        model_id: str | None = None,
    ) -> tuple[str, str]: ...


@dataclass(frozen=True)
class AsrEngine:
    """A non-Whisper engine that can be selected by model id or environment."""

    name: str
    prefix: str
    install_hint: str
    module: AsrEngineModule

    @property
    def default_id(self) -> str:
        return self.module.MODEL_ID

    def installed(self, model_id: str | None = None) -> bool:
        return self.module.is_installed(model_id or self.default_id)

    def transcribe(
        self,
        audio_path: str,
        language: str | None = None,
        model_id: str | None = None,
    ) -> tuple[str, str]:
        return self.module.transcribe(
            audio_path, language, model_id or self.default_id)


_ENGINES: tuple[AsrEngine, ...] | None = None


def engines() -> tuple[AsrEngine, ...]:
    """Build the registry once; engine modules are only imported on first use."""
    global _ENGINES
    if _ENGINES is None:
        from unified.audio import hf_asr, sherpa_asr

        _ENGINES = (
            AsrEngine(
                name="sherpa-onnx",
                prefix="sherpa",
                install_hint="python pc/tools/download_sherpa_asr.py",
                module=sherpa_asr,
            ),
            AsrEngine(
                name="hf-cohere",
                prefix="cohere-transcribe",
                install_hint="python pc/download_models.py cohere-transcribe",
                module=hf_asr,
            ),
            AsrEngine(
                name="hf-granite-speech",
                prefix="granite-speech",
                install_hint="python pc/download_models.py granite-speech-470m",
                module=hf_asr,
            ),
            AsrEngine(
                name="hf-parakeet",
                prefix="parakeet",
                install_hint="python pc/download_models.py parakeet-v3",
                module=hf_asr,
            ),
            AsrEngine(
                name="hf-nb-whisper",
                prefix="nb-whisper",
                install_hint="python pc/download_models.py nb-whisper-medium",
                module=hf_asr,
            ),
            AsrEngine(
                name="hf-qwen3-asr",
                prefix="qwen3-asr",
                install_hint="python pc/download_models.py qwen3-asr-0.6b",
                module=hf_asr,
            ),
            AsrEngine(
                name="hf-qwencleo-asr",
                prefix="qwencleo",
                install_hint="python pc/download_models.py qwencleo-asr-1.7b",
                module=hf_asr,
            ),
        )
    return _ENGINES


_WHISPER_ALIASES = {
    "whisper-tiny": "tiny",
    "whisper-base": "base",
    "whisper-small": "small",
    "whisper-medium": "medium",
    "whisper-large": "large",
    "whisper-large-v3": "large",
    "large-v3": "large",
    "whisper-large-v3-turbo": "turbo",
    "whisper-large-v3-turbo-q5_0": "turbo",
    "large-v3-turbo": "turbo",
}


def resolve_engine(raw_model: str) -> tuple[AsrEngine | None, str]:
    """Resolve a request model name to ``(engine or None, model id)``.

    * ``sherpa-*`` selects that engine explicitly, so the caller must not
      silently fall back to Whisper when it is missing.
    * the generic ``whisper-1`` alias follows ``LENSWRIGHT_ASR_ENGINE`` when one of
      the optional engines is enabled, otherwise it means Whisper ``turbo``.
    * Android asset IDs such as ``whisper-large-v3-turbo`` alias to the PC
      faster-whisper IDs so remote mode works without a second model mapping.
    * any other name is returned unchanged for the Whisper allow-list check.
    """
    model = (raw_model or "").strip() or "whisper-1"
    model = _WHISPER_ALIASES.get(model.lower(), model)
    for engine in engines():
        if model.startswith(engine.prefix):
            return engine, model
    if model == "whisper-1":
        for engine in engines():
            if engine.module.enabled():
                return engine, engine.default_id
        return None, "turbo"
    return None, model
