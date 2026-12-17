"""Async AI-provider adapter for action extraction.

Provider configuration and transport live in ``unified.llm.llm_providers`` (the
single external-LLM client): this module only keeps the small async
``AIClient`` / ``AIResponse`` interface used by ``ActionExtractor``. Nothing
is snapshotted at import time or at first use — every call reads the current
``LENSWRIGHT_LLM_*`` settings, so saving settings applies immediately and the
singleton can never go stale.
"""

from __future__ import annotations

import asyncio
import logging
import time
from dataclasses import dataclass
from enum import Enum

from unified.llm import llm_providers

logger = logging.getLogger(__name__)


class AIProvider(Enum):
    OPENAI = "openai"
    ANTHROPIC = "anthropic"
    GOOGLE = "google"
    OLLAMA = "ollama"
    LM_STUDIO = "lm_studio"
    CUSTOM = "custom"


_PROVIDER_MAP = {
    "openai": AIProvider.OPENAI,
    "anthropic": AIProvider.ANTHROPIC,
    "gemini": AIProvider.GOOGLE,
    "google": AIProvider.GOOGLE,
    "ollama": AIProvider.OLLAMA,
    "lmstudio": AIProvider.LM_STUDIO,
    "lm_studio": AIProvider.LM_STUDIO,
    "custom": AIProvider.CUSTOM,
    "mistral": AIProvider.CUSTOM,
    "llamacpp": AIProvider.CUSTOM,
}


@dataclass
class AIProviderConfig:
    """Resolved configuration for the configured external LLM provider."""

    provider: AIProvider
    api_key: str | None = None
    base_url: str | None = None
    model: str | None = None
    temperature: float = 0.7
    max_tokens: int = 2048
    timeout: int = 60

    def is_configured(self) -> bool:
        return bool(self.base_url)


@dataclass
class AIResponse:
    text: str
    provider: str
    model: str | None = None
    tokens_in: int | None = None
    tokens_out: int | None = None
    latency_ms: int | None = None


def normalize_provider(name: str | None) -> AIProvider | None:
    """Map any accepted provider alias to its enum (None when unknown)."""
    return _PROVIDER_MAP.get((name or "").strip().lower())


def _aliases_for(provider: AIProvider) -> list[str]:
    return [alias for alias, value in _PROVIDER_MAP.items() if value is provider]


class AIClient:
    """Async facade over the single configured external LLM provider."""

    def _resolved(self) -> AIProviderConfig | None:
        cfg = llm_providers.get_config()
        name = cfg["provider"]
        if name in ("none", "", "disabled", "custom") and not cfg["base_url"]:
            return None
        if not cfg["base_url"]:
            return None
        provider = normalize_provider(name)
        if provider is None:
            return None
        return AIProviderConfig(
            provider=provider,
            api_key=cfg["api_key"] or None,
            base_url=cfg["base_url"],
            model=cfg["model"] or None,
        )

    def get_provider(self, name: str | None = None) -> AIProviderConfig | None:
        """Resolve a provider by alias; None/''/'lenswright' mean the default.

        Every alias accepted by the configuration (openai, ollama, lmstudio,
        gemini, mistral, ...) resolves here when it names the configured
        provider - one accepted set for get_provider, set_default and
        list_providers.
        """
        cfg = self._resolved()
        if cfg is None:
            return None
        if name in (None, "", "lenswright"):
            return cfg
        return cfg if normalize_provider(name) is cfg.provider else None

    def list_providers(self) -> list[str]:
        """Names that get_provider accepts for the current configuration."""
        cfg = self._resolved()
        if cfg is None:
            return []
        return ["lenswright"] + _aliases_for(cfg.provider)

    def set_default(self, name: str) -> bool:
        # There is exactly one provider configuration (LENSWRIGHT_LLM_*).
        cfg = self._resolved()
        if name in (None, "", "lenswright"):
            return cfg is not None
        if cfg is None:
            return False
        return normalize_provider(name) is cfg.provider

    async def complete(
        self,
        prompt: str,
        provider: str | None = None,
        model: str | None = None,
        temperature: float | None = None,
        max_tokens: int | None = None,
    ) -> AIResponse:
        """Generate a completion with the configured provider (off the event loop)."""
        if self.get_provider(provider) is None:
            raise ValueError(f"Unknown provider: {provider}")
        start = time.time()
        text, used_provider, used_model = await asyncio.to_thread(
            llm_providers.chat_completion,
            prompt,
            model=model,
            temperature=0.7 if temperature is None else temperature,
            max_tokens=max_tokens,
        )
        return AIResponse(
            text=text,
            provider=used_provider,
            model=used_model,
            latency_ms=int((time.time() - start) * 1000),
        )


_ai_client: AIClient | None = None


def get_ai_client() -> AIClient:
    """Return the shared stateless adapter (configuration is read per call)."""
    global _ai_client
    if _ai_client is None:
        _ai_client = AIClient()
    return _ai_client


def reset_ai_client() -> None:
    """Drop the shared adapter reference; the next call builds a fresh one."""
    global _ai_client
    _ai_client = None
