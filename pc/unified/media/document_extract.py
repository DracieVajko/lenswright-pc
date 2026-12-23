"""Extract text from documents (txt, md, docx, pdf) and images (OCR).

Used by /v1/documents/extract. PDF text extraction uses pdfminer when the PDF
has a text layer; scanned (image-only) PDFs fall back to rendering each page
with pypdfium2 and running the installed OCR engine on it.
"""

import logging
logger = logging.getLogger(__name__)
import os
import tempfile
from defusedxml import ElementTree as ET
import zipfile
from pathlib import Path
from unified.error_log import suppressed

HERE = Path(__file__).resolve().parent.parent.parent

# A .docx is a zip; a crafted one can expand to gigabytes. The document XML is
# read only when it is under this cap.
MAX_DOCX_XML_BYTES = 100 * 1024 * 1024


def _read_text_file(path: Path) -> str:
    for enc in ("utf-8", "utf-8-sig", "cp1250", "latin-1"):
        try:
            return path.read_text(encoding=enc)
        except UnicodeDecodeError:
            logger.debug("skipping after exception", exc_info=True)
            continue
    return path.read_bytes().decode("utf-8", errors="replace")


def _extract_docx(path: Path) -> str:
    """Extract paragraph text from a .docx without python-docx."""
    try:
        with zipfile.ZipFile(path) as z:
            info = z.getinfo("word/document.xml")
            if info.file_size > MAX_DOCX_XML_BYTES:
                return ""
            xml_bytes = z.read(info)
    except (KeyError, zipfile.BadZipFile, OSError):
        return ""
    try:
        # A .docx never carries a DTD; rejecting one blocks entity-expansion
        # attacks without changing behaviour for real documents.
        if b"<!DOCTYPE" in xml_bytes or b"<!ENTITY" in xml_bytes:
            return ""
        root = ET.fromstring(xml_bytes)
    except ET.ParseError:
        return ""
    ns = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
    parts = []
    for p in root.iter(f"{ns}p"):
        texts = [t.text or "" for t in p.iter(f"{ns}t")]
        line = "".join(texts).strip()
        if line:
            parts.append(line)
    return "\n".join(parts)


def _extract_pdf_text(path: Path, password: str = "") -> str:
    try:
        from pdfminer.high_level import extract_text
    except Exception as exc:
        logger.debug("pdfminer unavailable: %s", exc)
        return ""
    try:
        return extract_text(str(path), password=password) or ""
    except Exception as exc:
        logger.warning("pdf text extraction failed for %s: %s", path.name, exc)
        return ""


def _ocr_image_path(path: Path, language: str = "auto") -> str:
    try:
        from unified.media.ocr_engine import acquire_ocr_engine
    except Exception as exc:
        logger.debug("OCR engine unavailable: %s", exc)
        return ""
    try:
        engine = acquire_ocr_engine()
        if not engine.is_installed() or not engine.init():
            return ""
        return engine.transcribe(str(path), language=language) or ""
    except Exception as exc:
        logger.warning("OCR failed for %s: %s", path.name, exc)
        return ""


def _extract_pdf(path: Path, password: str = "", language: str = "auto"):
    """Return (text, method, page_count)."""
    text = _extract_pdf_text(path, password=password)
    method = "pdfminer"
    page_count = 0
    # Render pages for OCR fallback if text is (almost) empty.
    pdf = None
    try:
        import pypdfium2 as pdfium
        pdf = pdfium.PdfDocument(str(path), password=password) if password else pdfium.PdfDocument(str(path))
        page_count = len(pdf)
    except Exception as exc:
        logger.warning("PDF render backend unavailable for %s: %s", path.name, exc)
        pdf = None
        page_count = 0

    if len(text.strip()) < 50 and pdf is not None:
        # scanned PDF -> OCR each page
        ocr_parts = []
        try:
            for i in range(len(pdf)):
                page = pdf[i]
                bmp = page.render(scale=2.0)
                img = bmp.to_pil()
                fd, name = tempfile.mkstemp(suffix=".png")
                os.close(fd)
                tmp = Path(name)
                img.save(tmp)
                try:
                    page_text = _ocr_image_path(tmp, language=language)
                finally:
                    tmp.unlink(missing_ok=True)
                if page_text.strip():
                    ocr_parts.append(f"--- Page {i + 1} ---\n{page_text.strip()}")
            if ocr_parts:
                text = "\n\n".join(ocr_parts)
                method = "ocr"
        except Exception as exc:
            suppressed(logger, "_extract_pdf", exc)
    try:
        if pdf is not None:
            pdf.close()
    except Exception as exc:
        suppressed(logger, "_extract_pdf", exc)
    return text, method, page_count


def extract(path: Path, password: str = "", language: str = "auto") -> dict:
    path = Path(path)
    suffix = path.suffix.lower()
    if suffix in (".txt", ".md", ".markdown", ".csv", ".log", ".rtf"):
        return {"text": _read_text_file(path), "method": "text", "pages": 0}
    if suffix == ".docx":
        return {"text": _extract_docx(path), "method": "docx-xml", "pages": 0}
    if suffix == ".pdf":
        text, method, pages = _extract_pdf(path, password=password, language=language)
        return {"text": text, "method": method, "pages": pages}
    if suffix in (".jpg", ".jpeg", ".png", ".webp", ".bmp", ".tif", ".tiff"):
        return {"text": _ocr_image_path(path, language=language), "method": "ocr", "pages": 1}
    # Fallback: try reading as text.
    try:
        return {"text": _read_text_file(path), "method": "text", "pages": 0}
    except Exception:
        return {"text": "", "method": "none", "pages": 0}


def extract_bytes(data: bytes, filename: str, password: str = "",
                   language: str = "auto") -> dict:
    suffix = Path(filename).suffix.lower() or ".bin"
    fd, name = tempfile.mkstemp(suffix=suffix)
    tmp = Path(name)
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(data)
        return extract(tmp, password=password, language=language)
    finally:
        try:
            tmp.unlink(missing_ok=True)
        except PermissionError:
            import time
            time.sleep(0.5)
            try:
                tmp.unlink(missing_ok=True)
            except Exception as exc:
                suppressed(logger, "extract_bytes", exc)
