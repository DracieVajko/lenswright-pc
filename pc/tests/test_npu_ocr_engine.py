"""ppocr-npu: the local PP-OCR ONNX engine, without loading weights."""
import numpy as np
import pytest

from unified.media import ocr_engine as oe
from unified.media import ppocr_local as pl


def test_unavailable_without_model_files(tmp_path):
    assert pl.installed(tmp_path) is False
    assert pl.installed(tmp_path, "ch") is False


def test_installed_when_required_files_exist(tmp_path):
    d = tmp_path / "ppocr-npu"
    d.mkdir()
    (d / pl.DET_MODEL).write_bytes(b"x")
    (d / "rec_en_model.onnx").write_bytes(b"x")
    (d / "en_dict.txt").write_text("a\nb\n")
    assert pl.installed(tmp_path) is True
    assert pl.installed(tmp_path, "ch") is False  # ch recognizer missing


def test_engine_reports_missing_files_honestly(tmp_path, monkeypatch):
    monkeypatch.setattr(oe.runtime_paths, "models_dir", lambda: tmp_path)
    eng = oe.OCREngine("ppocr-npu")
    assert eng.is_installed() is False
    assert eng.init() is False
    assert "ppocr-npu" in eng.last_error


def test_det_preprocess_shape_and_normalisation():
    from PIL import Image
    x = pl.det_preprocess(Image.new("RGB", (300, 200), "white"))
    assert x.shape == (1, 3, 736, 736)
    assert x.dtype == np.float32
    # white -> (1 - mean) / std
    assert abs(float(x[0, 0, 0, 0]) - (1 - 0.485) / 0.229) < 1e-4


def test_det_postprocess_finds_regions():
    prob = np.zeros((1, 1, 100, 100), dtype=np.float32)
    prob[0, 0, 10:30, 10:40] = 0.9
    prob[0, 0, 60:80, 50:90] = 0.8
    boxes = pl.det_postprocess(prob, (200, 200))
    assert len(boxes) == 2
    for b in boxes:
        x1, y1, x2, y2 = b["bbox"]
        assert 0 <= x1 < x2 <= 200 and 0 <= y1 < y2 <= 200


def test_det_postprocess_ignores_low_confidence():
    prob = np.zeros((1, 1, 64, 64), dtype=np.float32)
    prob[0, 0, 10:20, 10:20] = 0.1
    assert pl.det_postprocess(prob, (64, 64)) == []


def test_ctc_decode_merges_repeats_and_drops_blanks():
    chars = ["", "a", "b", " "]
    logits = np.zeros((1, 7, len(chars)), dtype=np.float32)
    for t, idx in enumerate([0, 1, 1, 2, 0, 2, 3]):
        logits[0, t, idx] = 1.0
    text, conf = pl.ctc_decode(logits, chars)
    assert text == "abb "
    assert 0.0 <= conf <= 1.0


def test_rec_preprocess_shape():
    from PIL import Image
    x = pl.rec_preprocess(Image.new("RGB", (100, 40), "white"))
    assert x.shape[:3] == (1, 3, 48)
    assert -1.0 <= x.min() and x.max() <= 1.0


def test_load_dict_has_blank_first():
    path = oe._HERE / "models" / "ppocr-npu" / "en_dict.txt"
    if not path.exists():
        pytest.skip("ppocr-npu en_dict.txt not installed (model assets are optional)")
    chars = pl.load_dict(path)
    assert chars[0] == ""
    assert chars[-1] == " "


@pytest.mark.parametrize("lang", ["en", "ch"])
def test_pipeline_runs_end_to_end_when_assets_exist(lang):
    if not pl.installed(oe._HERE / "models", lang):
        pytest.skip(f"ppocr-npu {lang} assets not installed")
    from PIL import Image
    img = Image.new("RGB", (480, 160), "white")
    from PIL import ImageDraw
    ImageDraw.Draw(img).text((20, 50), "NPU OCR 123", fill="black")
    res = pl.PpocrPipeline(oe._HERE / "models").run(img, lang)
    assert "det_ms" in res and res["det_ms"] >= 0
    assert isinstance(res["lines"], list)
