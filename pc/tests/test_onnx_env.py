"""ONNX provider selection without loading onnxruntime."""
import unified.models.onnx_env as oe


def test_override_cpu(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_ONNX_PROVIDER", "cpu")
    monkeypatch.setattr(oe, "available_providers", lambda: ["CUDAExecutionProvider"])
    assert oe.pick_providers("generic") == ["CPUExecutionProvider"]


def test_qdq_skips_directml(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_ONNX_PROVIDER", "auto")
    monkeypatch.setattr(oe, "available_providers", lambda: ["DmlExecutionProvider"])
    assert oe.pick_providers("qdq") == ["CPUExecutionProvider"]
    assert oe.pick_providers("generic") == [
        "DmlExecutionProvider", "CPUExecutionProvider"]


def test_cuda_preferred(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_ONNX_PROVIDER", "auto")
    monkeypatch.setattr(oe, "available_providers",
                        lambda: ["CUDAExecutionProvider", "CPUExecutionProvider"])
    providers = oe.pick_providers("generic")
    assert providers[-1] == "CPUExecutionProvider"
    assert providers[0][0] == "CUDAExecutionProvider"


def test_provider_label():
    assert oe.provider_label([]) == "unknown"
    assert oe.provider_label(["CUDAExecutionProvider", "CPUExecutionProvider"]) == "cuda"
    assert oe.provider_label([("CUDAExecutionProvider", {})]) == "cuda"


def test_npu_override_when_provider_present(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_ONNX_PROVIDER", "npu")
    monkeypatch.setattr(oe, "available_providers",
                        lambda: ["VitisAIExecutionProvider", "CPUExecutionProvider"])
    providers = oe.pick_providers("qdq")
    assert providers[-1] == "CPUExecutionProvider"
    assert providers[0][0] == "VitisAIExecutionProvider"
    assert providers[0][1]["target"] == "X1"


def test_npu_override_falls_back_without_provider(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_ONNX_PROVIDER", "npu")
    monkeypatch.setattr(oe, "available_providers", lambda: ["CPUExecutionProvider"])
    assert oe.pick_providers("qdq") == ["CPUExecutionProvider"]


def test_npu_never_auto_without_flag(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_ONNX_PROVIDER", "auto")
    monkeypatch.delenv("LENSWRIGHT_NPU", raising=False)
    monkeypatch.setattr(oe, "available_providers",
                        lambda: ["VitisAIExecutionProvider", "CPUExecutionProvider"])
    assert oe.pick_providers("qdq") == ["CPUExecutionProvider"]


def test_npu_auto_with_flag(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_ONNX_PROVIDER", "auto")
    monkeypatch.setenv("LENSWRIGHT_NPU", "1")
    monkeypatch.setattr(oe, "available_providers",
                        lambda: ["VitisAIExecutionProvider", "CPUExecutionProvider"])
    providers = oe.pick_providers("qdq")
    assert providers[0][0] == "VitisAIExecutionProvider"


def test_npu_available_respects_disable(monkeypatch):
    monkeypatch.setenv("LENSWRIGHT_NPU", "0")
    monkeypatch.setattr(oe, "available_providers",
                        lambda: ["VitisAIExecutionProvider"])
    assert oe.npu_available() is False


def test_npu_label():
    assert oe.provider_label([("VitisAIExecutionProvider", {})]) == "npu"
