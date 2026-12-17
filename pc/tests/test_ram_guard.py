"""Free-RAM pre-flight for heavy checkpoints — no models are loaded.

The guard exists because an oversized load can fault inside `torch_cpu.dll`
(0xc0000005) and kill the server process instead of raising a Python error.
"""
import pytest

from unified.runtime import ram


def test_checkpoint_gb_counts_weight_files_only(tmp_path):
    (tmp_path / "model.safetensors").write_bytes(b"x" * 2048)
    (tmp_path / "sub").mkdir()
    (tmp_path / "sub" / "shard-2.safetensors").write_bytes(b"x" * 1024)
    (tmp_path / "README.md").write_text("docs", encoding="utf-8")
    (tmp_path / "tokenizer.json").write_text("{}", encoding="utf-8")
    assert ram.checkpoint_gb(tmp_path) == pytest.approx(3072 / 1024 ** 3, rel=1e-3)


def test_checkpoint_gb_of_a_single_file(tmp_path):
    f = tmp_path / "weights.bin"
    f.write_bytes(b"x" * 4096)
    assert ram.checkpoint_gb(f) == pytest.approx(4096 / 1024 ** 3, rel=1e-3)


def test_checkpoint_gb_is_zero_for_an_empty_dir(tmp_path):
    assert ram.checkpoint_gb(tmp_path) == 0.0


def test_requirement_scales_with_the_weights():
    assert ram.requirement_gb(4.0) == 7.0            # 4 * 1.5 + 1
    assert ram.requirement_gb(4.0, factor=2.2) == 9.8


def test_refusal_when_free_ram_is_short(tmp_path, monkeypatch):
    (tmp_path / "model.safetensors").write_bytes(b"x" * (1024 ** 3))  # 1 GB
    monkeypatch.setattr(ram, "free_ram_gb", lambda: 1.0)
    msg = ram.refusal(tmp_path, what="Test model")
    assert msg and "not enough free RAM for Test model" in msg
    assert "Stop another model" in msg


def test_no_refusal_when_ram_fits(tmp_path, monkeypatch):
    (tmp_path / "model.safetensors").write_bytes(b"x" * (1024 ** 3))
    monkeypatch.setattr(ram, "free_ram_gb", lambda: 64.0)
    assert ram.refusal(tmp_path) is None


def test_no_refusal_when_free_ram_is_unknown(tmp_path, monkeypatch):
    (tmp_path / "model.safetensors").write_bytes(b"x" * (1024 ** 3))
    monkeypatch.setattr(ram, "free_ram_gb", lambda: None)
    assert ram.refusal(tmp_path) is None


def test_no_refusal_for_a_checkpoint_without_weights(tmp_path, monkeypatch):
    monkeypatch.setattr(ram, "free_ram_gb", lambda: 0.5)
    assert ram.refusal(tmp_path) is None


def test_zimage_refuses_before_touching_diffusers(monkeypatch):
    """The guard must run before any pipeline import or from_pretrained call."""
    import sys
    import types

    from unified.media import zimage

    fake_torch = types.SimpleNamespace(
        cuda=types.SimpleNamespace(is_available=lambda: True))
    monkeypatch.setitem(sys.modules, "torch", fake_torch)
    monkeypatch.setattr(zimage, "_pipe", None)
    monkeypatch.setattr(ram, "refusal", lambda *a, **k: "not enough free RAM for Z-Image")
    with pytest.raises(RuntimeError, match="not enough free RAM"):
        zimage._load()


def test_qwen_asr_refuses_before_importing_qwen_asr(monkeypatch):
    from unified.audio import hf_asr

    monkeypatch.setattr(hf_asr, "_models", {})
    monkeypatch.setattr(ram, "refusal", lambda *a, **k: "not enough free RAM for ASR")
    with pytest.raises(RuntimeError, match="not enough free RAM"):
        hf_asr._qwen_model("qwen3-asr-0.6b")
