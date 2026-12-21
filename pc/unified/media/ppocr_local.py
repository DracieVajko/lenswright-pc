"""PP-OCRv4 text detection + recognition with ONNX Runtime.

Detection runs on whatever provider the ONNX env picks (the AMD Ryzen AI NPU
when the VitisAI provider is installed, else DirectML/CUDA/CPU); the small
recognizer stays on the CPU - its dynamic width cannot be compiled for the NPU
and it is not faster there.

Model files live in ``pc/models/ppocr-npu/`` (gitignored, not bundled):

  det_int8_static.onnx   INT8 detector, 1x3x736x736   (required)
  rec_en_model.onnx      English recognizer           (required)
  en_dict.txt            English CTC dictionary       (required)
  rec_ch_model.onnx      Chinese recognizer           (optional)
  ch_dict.txt            Chinese CTC dictionary       (optional)

The detector input must be static: VitisAI on XDNA1 rejects dynamic shapes.
"""
from __future__ import annotations

import os
from pathlib import Path

import numpy as np
from PIL import Image

DET_SIZE = (736, 736)  # W, H
MEAN = np.array([0.485, 0.456, 0.406], dtype=np.float32)
STD = np.array([0.229, 0.224, 0.225], dtype=np.float32)
REC_HEIGHT = 48
REC_MAX_W = 640

DET_MODEL = "det_int8_static.onnx"
REC_MODELS = {
    "en": ("rec_en_model.onnx", "en_dict.txt"),
    "ch": ("rec_ch_model.onnx", "ch_dict.txt"),
}


def det_preprocess(img: Image.Image, size=DET_SIZE) -> np.ndarray:
    """RGB image -> (1, 3, H, W) normalized float32 (PaddleOCR detector)."""
    im = img.convert("RGB").resize(size, Image.BILINEAR)
    x = np.asarray(im, dtype=np.float32) / 255.0
    x = (x - MEAN) / STD
    return np.ascontiguousarray(x.transpose(2, 0, 1)[None, ...])


def det_postprocess(prob, orig_size, thresh=0.3, box_thresh=0.5, unclip_ratio=1.7,
                    min_size=3) -> list[dict]:
    """Probability map -> axis-aligned boxes (original image coords)."""
    from scipy import ndimage

    p = np.asarray(prob, dtype=np.float32).reshape(np.asarray(prob).shape[-2], np.asarray(prob).shape[-1])
    h, w = p.shape
    w0, h0 = orig_size
    labels, count = ndimage.label(p > thresh, structure=np.ones((3, 3)))
    boxes = []
    for index, sl in enumerate(ndimage.find_objects(labels), start=1):
        if sl is None:
            continue
        ys, xs = sl
        y1, y2, x1, x2 = ys.start, ys.stop, xs.start, xs.stop
        bw, bh = x2 - x1, y2 - y1
        if bw < min_size or bh < min_size:
            continue
        score = float(p[ys, xs][labels[ys, xs] == index].mean())
        if score < box_thresh:
            continue
        d = (bw * bh) * unclip_ratio / max(2 * (bw + bh), 1e-6)
        ux1, uy1 = max(0, x1 - d), max(0, y1 - d)
        ux2, uy2 = min(w, x2 + d), min(h, y2 + d)
        sx, sy = w0 / w, h0 / h
        boxes.append({"bbox": [ux1 * sx, uy1 * sy, ux2 * sx, uy2 * sy], "score": round(score, 3)})
    boxes.sort(key=lambda b: (round(b["bbox"][1] / 20), b["bbox"][0]))
    return boxes


def rec_preprocess(crop: Image.Image, height=REC_HEIGHT, max_w=REC_MAX_W) -> np.ndarray:
    im = crop.convert("RGB")
    w, h = im.size
    nw = min(max(8, int(round(w * height / max(h, 1)))), max_w)
    im = im.resize((nw, height), Image.BILINEAR)
    x = np.asarray(im, dtype=np.float32) / 255.0
    return np.ascontiguousarray(((x - 0.5) / 0.5).transpose(2, 0, 1)[None, ...])


def ctc_decode(output, chars) -> tuple[str, float]:
    pred = np.asarray(output)[0]
    idx = pred.argmax(axis=-1)
    probs = pred.max(axis=-1)
    out, confs, prev = [], [], -1
    for i, k in enumerate(idx):
        k = int(k)
        if k != 0 and k != prev:
            out.append(chars[k] if k < len(chars) else "?")
            confs.append(float(probs[i]))
        prev = k
    return "".join(out), (float(np.mean(confs)) if confs else 0.0)


def load_dict(path) -> list[str]:
    lines = open(path, encoding="utf-8", newline="").read().splitlines()
    return [""] + lines + [" "]  # blank + entries + space


def assets_dir(models_dir: str | Path) -> Path:
    return Path(models_dir) / "ppocr-npu"


def installed(models_dir: str | Path, lang: str = "en") -> bool:
    d = assets_dir(models_dir)
    rec = REC_MODELS.get(lang, REC_MODELS["en"])
    return (d / DET_MODEL).is_file() and (d / rec[0]).is_file() and (d / rec[1]).is_file()


class PpocrPipeline:
    """Lazily loaded detector (+ one recognizer per language)."""

    def __init__(self, models_dir: str | Path):
        self.dir = assets_dir(models_dir)
        self._det = None
        self._rec: dict[str, tuple] = {}
        self.provider = ""

    def _det_session(self):
        if self._det is None:
            import onnxruntime as ort
            from unified.models.onnx_env import pick_providers, provider_label

            providers = pick_providers("qdq")
            so = ort.SessionOptions()
            so.log_severity_level = 3
            self._det = ort.InferenceSession(str(self.dir / DET_MODEL), sess_options=so, providers=providers)
            self.provider = provider_label(providers)
        return self._det

    def _rec_session(self, lang: str):
        lang = lang if lang in REC_MODELS else "en"
        if lang not in self._rec:
            import onnxruntime as ort
            model, dictionary = REC_MODELS[lang]
            so = ort.SessionOptions()
            so.log_severity_level = 3
            sess = ort.InferenceSession(str(self.dir / model), sess_options=so, providers=["CPUExecutionProvider"])
            self._rec[lang] = (sess, load_dict(self.dir / dictionary))
        return self._rec[lang]

    def run(self, image: Image.Image, language: str = "en") -> dict:
        det = self._det_session()
        rec, chars = self._rec_session(language)
        import time
        t0 = time.perf_counter()
        x = det_preprocess(image)
        prob = det.run(None, {det.get_inputs()[0].name: x})[0]
        det_ms = (time.perf_counter() - t0) * 1000
        boxes = det_postprocess(prob, image.size)
        t1 = time.perf_counter()
        lines = []
        for b in boxes:
            x1, y1, x2, y2 = (int(round(v)) for v in b["bbox"])
            crop = image.crop((max(0, x1 - 2), max(0, y1 - 2), min(image.width, x2 + 2), min(image.height, y2 + 2)))
            if crop.width < 2 or crop.height < 2:
                continue
            out = rec.run(None, {rec.get_inputs()[0].name: rec_preprocess(crop)})[0]
            text, conf = ctc_decode(out, chars)
            if text.strip():
                lines.append({"text": text, "conf": round(conf, 3), "bbox": [round(v, 1) for v in b["bbox"]]})
        return {"lines": lines, "det_ms": round(det_ms, 2),
                "rec_ms": round((time.perf_counter() - t1) * 1000, 2), "provider": self.provider}
