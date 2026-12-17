"""The settings LLM namespace must drive action extraction."""
from unified.llm.ai_client import AIClient, AIProvider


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


def test_alias_names_agree_across_the_api(monkeypatch):
    """get_provider/set_default/list_providers accept the same alias set."""
    monkeypatch.setenv("LENSWRIGHT_LLM_PROVIDER", "ollama")
    monkeypatch.setenv("LENSWRIGHT_LLM_BASE_URL", "http://localhost:11434")
    client = AIClient()
    # Every listed name resolves, and set_default accepts it too.
    names = client.list_providers()
    assert "lenswright" in names and "ollama" in names
    for name in names:
        assert client.get_provider(name) is not None, name
        assert client.set_default(name) is True, name
    # A name for a different provider is rejected consistently.
    for name in ("openai", "gemini", "mistral"):
        assert client.get_provider(name) is None, name
        assert client.set_default(name) is False, name
