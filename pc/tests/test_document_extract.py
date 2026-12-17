"""DOCX extraction stays bounded; temp files are created safely."""
import zipfile

from unified.media import document_extract as de

NS = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'


def _docx(path, xml: bytes):
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("word/document.xml", xml)
    return path


def test_docx_text_is_extracted(tmp_path):
    xml = (f"<w:document {NS}><w:body><w:p><w:r><w:t>Hello</w:t></w:r></w:p>"
           "</w:body></w:document>").encode()
    assert de._extract_docx(_docx(tmp_path / "a.docx", xml)) == "Hello"


def test_oversized_document_xml_is_refused(tmp_path, monkeypatch):
    monkeypatch.setattr(de, "MAX_DOCX_XML_BYTES", 10)
    xml = f"<w:document {NS}><w:p><w:r><w:t>Hello there</w:t></w:r></w:p></w:document>".encode()
    assert de._extract_docx(_docx(tmp_path / "big.docx", xml)) == ""


def test_extract_bytes_round_trips_through_a_temp_file():
    out = de.extract_bytes(b"hello text", "note.txt")
    assert out["method"] == "text"
    assert out["text"].strip() == "hello text"
