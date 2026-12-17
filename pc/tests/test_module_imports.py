"""Import smoke tests for modules that currently have no direct test.

These are intentionally shallow: they fail if a module stops importing, which
is the minimum useful coverage for lazy/optional dependencies. Behavioural
tests for the engines live in their own test files.
"""
import importlib

MODULES = [
    "unified.llm.action_extractor",
    "unified.llm.action_handlers",
    "unified.llm.ai_client",
    "unified.audio.asr_common",
    "unified.media.document_extract",
    "unified.audio.hf_asr",
    "unified.models.model_finder",
    "unified.audio.silero_vad",
    "unified.audio.tts_engine",
    "tools.download_gemma4",
    "legacy.run_diffusion_menu",
    "scripts.transcribe_income",
]


def test_modules_import():
    for name in MODULES:
        module = importlib.import_module(name)
        assert module.__name__ == name
