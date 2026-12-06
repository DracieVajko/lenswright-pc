"""The settings LLM namespace must drive action extraction."""
from unified.ai_client import AIClient, AIProvider


def test_lenswright_llm_env_registers_and_defaults(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "ollama")
    monkeypatch.setenv("LENSWRIGHT_LLM_BASE_URL", "http://localhost:11434")
    monkeypatch.setenv("LENSWRIGHT_LLM_MODEL", "gemma4:12b")
    monkeypatch.delenv("LENSWRIGHT_AI_PROVIDER", raising=False)
    client = AIClient()
    provider = client.get_provider()
    assert provider is not None
    assert provider.provider is AIProvider.OLLAMA
    assert provider.base_url == "http://localhost:11434"
    assert provider.model == "gemma4:12b"
    assert "lenswright" in client.list_providers()
