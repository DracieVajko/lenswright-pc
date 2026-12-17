"""Device selection rules, especially the AMD ones.

The ROCm test fakes the torch module on purpose: this machine has no ROCm, but
the rule "ROCm masquerades as torch.cuda, CTranslate2 still has no AMD backend"
must hold on every machine.
"""
from types import SimpleNamespace

from unified.runtime import hardware


class _FakeCuda:
    def __init__(self, available: bool):
        self._available = available

    def is_available(self) -> bool:
        return self._available


def _fake_torch(available: bool, hip: str | None = None):
    return SimpleNamespace(
        cuda=_FakeCuda(available),
        version=SimpleNamespace(hip=hip),
        backends=SimpleNamespace(mps=SimpleNamespace(is_available=lambda: False)),
    )


def test_rocm_is_reported_as_rocm_not_cuda(monkeypatch):
    monkeypatch.setattr(hardware, "_torch", lambda: _fake_torch(True, hip="6.4"))
    assert hardware.rocm_available() is True
    assert hardware.cuda_available() is False
    assert hardware.torch_device() == "cuda"  # the ROCm build uses the cuda API
    assert hardware.accelerator_label() == "amd-rocm"


def test_nvidia_is_not_mistaken_for_rocm(monkeypatch):
    monkeypatch.setattr(hardware, "_torch", lambda: _fake_torch(True, hip=None))
    assert hardware.rocm_available() is False
    assert hardware.cuda_available() is True
    assert hardware.accelerator_label() == "nvidia-cuda"


def test_amd_gpu_maps_ctranslate2_to_cpu(monkeypatch):
    monkeypatch.setattr(hardware, "_torch", lambda: _fake_torch(True, hip="6.4"))
    monkeypatch.delenv("WHISPER_DEVICE", raising=False)
    device, compute = hardware.ctranslate2_device()
    assert device == "cpu"
    assert compute == "int8"


def test_absent_nvidia_means_ctranslate2_cpu(monkeypatch):
    """The CTranslate2 probe can lie on AMD Windows; device presence comes first."""
    ct2 = __import__("pytest").importorskip("ctranslate2")
    monkeypatch.setattr(hardware, "_torch", lambda: _fake_torch(False, hip=None))
    monkeypatch.delenv("WHISPER_DEVICE", raising=False)
    monkeypatch.setattr(ct2, "get_supported_compute_types",
                        lambda device: {"float32"}, raising=False)
    assert hardware.ctranslate2_device() == ("cpu", "int8")


def test_no_torch_means_cpu(monkeypatch):
    monkeypatch.setattr(hardware, "_torch", lambda: None)
    assert hardware.rocm_available() is False
    assert hardware.cuda_available() is False
    assert hardware.torch_device() == "cpu"
    assert hardware.torch_dtype() is None


def test_cpu_threads_env_override(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_CPU_THREADS", "3")
    assert hardware.cpu_threads() == 3
    monkeypatch.setenv("LENSWRIGHT_CPU_THREADS", "not-a-number")
    assert hardware.cpu_threads() >= 1


def test_summary_has_the_keys_the_api_advertises():
    summary = hardware.summary()
    for key in ("platform", "accelerator", "torch_device", "rocm", "cuda",
                "mps", "cpu_threads", "asr_device", "asr_compute"):
        assert key in summary
    assert summary["platform"] in ("windows", "linux", "macos")
