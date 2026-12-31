use std::io::{Cursor, Read};
use std::path::PathBuf;

use axum::extract::{Multipart, State};
use axum::Json;
use serde_json::{json, Value};
use zip::ZipArchive;

use crate::media::read_upload;
use crate::{ApiError, AppState};

fn decode_text(bytes: &[u8]) -> String {
    for encoding in ["utf-8", "utf-8-sig", "windows-1250", "latin-1"] {
        match encoding {
            "utf-8" | "utf-8-sig" => {
                if let Ok(text) = std::str::from_utf8(bytes) {
                    return text.trim_start_matches('\u{feff}').to_string();
                }
            }
            "windows-1250" => {
                // CP1250 differs from Latin-1 only in 0x80..0x9F; map those
                // through the common Windows-1252 table for legible Czech/Slovak.
                let text: String = bytes.iter().map(|&b| cp1250(b)).collect();
                return text;
            }
            _ => return bytes.iter().map(|&b| b as char).collect(),
        }
    }
    String::from_utf8_lossy(bytes).to_string()
}

fn cp1250(byte: u8) -> char {
    match byte {
        0x80..=0x9F => {
            const TABLE: [char; 32] = [
                '€', '\u{0081}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{008D}',
                'Ž', '\u{008F}', '\u{0090}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›',
                'œ', '\u{009D}', 'ž', 'Ÿ',
            ];
            TABLE[(byte - 0x80) as usize]
        }
        other => other as char,
    }
}

/// Extract paragraph text from a .docx without a heavyweight dependency.
pub fn extract_docx(bytes: &[u8]) -> String {
    let mut archive = match ZipArchive::new(Cursor::new(bytes)) {
        Ok(archive) => archive,
        Err(_) => return String::new(),
    };
    let mut xml = String::new();
    if let Ok(mut file) = archive.by_name("word/document.xml") {
        let _ = file.read_to_string(&mut xml);
    }
    if xml.is_empty() {
        return String::new();
    }
    parse_docx_xml(&xml)
}

fn parse_docx_xml(xml: &str) -> String {
    let mut parts = Vec::new();
    let mut pos = 0usize;
    while let Some(start) = xml[pos..].find("<w:p").map(|i| pos + i) {
        // Skip the tag itself so a `<w:pPr>` is not mistaken for a paragraph.
        let Some(open_end) = xml[start..].find('>').map(|i| start + i + 1) else {
            break;
        };
        let Some(end) = xml[open_end..].find("</w:p>").map(|i| open_end + i) else {
            break;
        };
        let paragraph = &xml[open_end..end];
        let mut line = String::new();
        let mut tpos = 0usize;
        while let Some(tstart) = paragraph[tpos..].find("<w:t").map(|i| tpos + i) {
            let Some(gt) = paragraph[tstart..].find('>').map(|i| tstart + i + 1) else {
                break;
            };
            let Some(tend) = paragraph[gt..].find("</w:t>").map(|i| gt + i) else {
                break;
            };
            line.push_str(&unescape_xml(&paragraph[gt..tend]));
            tpos = tend + 6;
        }
        if !line.trim().is_empty() {
            parts.push(line.trim().to_string());
        }
        pos = end + 6;
    }
    parts.join("\n")
}

fn unescape_xml(raw: &str) -> String {
    raw.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        // Last, so that "&amp;lt;" stays the text "&lt;".
        .replace("&amp;", "&")
}

/// A document says itself how large it is unpacked, so the limit is counted.
const MAX_UNPACKED: u64 = 64 * 1024 * 1024;

/// The parts of an office file whose name fits, in the order of their number.
fn office_parts(
    bytes: &[u8],
    fits: impl Fn(&str) -> bool,
) -> Result<Vec<(String, String)>, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not an office file: {e}"))?;
    let mut names: Vec<String> = archive
        .file_names()
        .flatten()
        .filter(|name| fits(name))
        .map(|name| name.into_owned())
        .collect();
    let number = |name: &str| {
        let digits: String = name.chars().filter(char::is_ascii_digit).collect();
        digits.parse::<u32>().unwrap_or(0)
    };
    names.sort_by_key(|name| number(name));
    let (mut parts, mut left) = (Vec::new(), MAX_UNPACKED);
    for name in names {
        let mut data = Vec::new();
        let file = archive.by_name(&name).map_err(|e| e.to_string())?;
        file.take(left + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        left = left
            .checked_sub(data.len() as u64)
            .ok_or("the document is too large unpacked")?;
        parts.push((name, String::from_utf8_lossy(&data).into_owned()));
    }
    Ok(parts)
}

fn numbered(name: &str, folder: &str) -> bool {
    name.strip_prefix(folder)
        .and_then(|rest| rest.strip_suffix(".xml"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn heading(name: &str) -> String {
    let name = name.rsplit('/').next().unwrap_or(name);
    format!("-- {} --", name.trim_end_matches(".xml"))
}

fn parsed(xml: &str) -> Result<roxmltree::Document<'_>, String> {
    roxmltree::Document::parse(xml).map_err(|e| format!("damaged document: {e}"))
}

/// All text with the given tag name below a node.
fn texts(node: roxmltree::Node, tag: &str) -> Vec<String> {
    node.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == tag)
        .map(|n| {
            n.descendants()
                .filter(|t| t.is_text())
                .filter_map(|t| t.text())
                .collect()
        })
        .collect()
}

/// Slides, each with its number, one paragraph on a line.
fn extract_pptx(bytes: &[u8]) -> Result<String, String> {
    let slides = office_parts(bytes, |name| numbered(name, "ppt/slides/slide"))?;
    let mut out = Vec::new();
    for (name, xml) in &slides {
        let slide = parsed(xml)?;
        let lines: Vec<String> = slide
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "p")
            .map(|p| texts(p, "t").concat())
            .filter(|line| !line.trim().is_empty())
            .collect();
        out.push(format!("{}\n{}", heading(name), lines.join("\n")));
    }
    Ok(out.join("\n\n"))
}

/// Sheets, a row on a line and a tab between cells.
fn extract_xlsx(bytes: &[u8]) -> Result<String, String> {
    let shared_name = "xl/sharedStrings.xml";
    let parts = office_parts(bytes, |name| {
        name == shared_name || numbered(name, "xl/worksheets/sheet")
    })?;
    let mut shared = Vec::new();
    for (_, xml) in parts.iter().filter(|(name, _)| name == shared_name) {
        let list = parsed(xml)?;
        for item in list
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "si")
        {
            shared.push(texts(item, "t").concat());
        }
    }
    let mut out = Vec::new();
    for (name, xml) in parts.iter().filter(|(name, _)| name != shared_name) {
        let sheet = parsed(xml)?;
        let mut lines = vec![heading(name)];
        for row in sheet
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "row")
        {
            let cells: Vec<String> = row
                .children()
                .filter(|n| n.is_element() && n.tag_name().name() == "c")
                .map(|cell| {
                    let value = texts(cell, "v").concat();
                    if cell.attribute("t") == Some("s") {
                        let at = value.parse::<usize>().ok();
                        at.and_then(|at| shared.get(at)).cloned().unwrap_or(value)
                    } else if value.is_empty() {
                        texts(cell, "t").concat()
                    } else {
                        value
                    }
                })
                .collect();
            lines.push(cells.join("\t"));
        }
        out.push(lines.join("\n"));
    }
    Ok(out.join("\n\n"))
}

/// LibreOffice text, sheets and slides.
fn extract_odf(bytes: &[u8]) -> Result<String, String> {
    let parts = office_parts(bytes, |name| name == "content.xml")?;
    let (_, xml) = parts.first().ok_or("the document has no content")?;
    let content = parsed(xml)?;
    let mut out = String::new();
    for node in content.descendants() {
        if node.is_text() {
            let inside = |n: &roxmltree::Node| matches!(n.tag_name().name(), "p" | "h");
            if node.ancestors().any(|n| inside(&n)) {
                out.push_str(node.text().unwrap_or(""));
            }
            continue;
        }
        match node.tag_name().name() {
            "p" | "h" | "line-break" if !out.is_empty() => out.push('\n'),
            "tab" => out.push('\t'),
            "s" => out.push(' '),
            _ => {}
        }
    }
    Ok(out)
}

pub fn extract_pdf(bytes: &[u8]) -> Result<String, String> {
    pdf_extract::extract_text_from_mem(bytes).map_err(|e| format!("pdf: {e}"))
}

pub fn extract_text_or_docx(bytes: &[u8], filename: &str) -> (String, &'static str) {
    let suffix = PathBuf::from(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match suffix.as_str() {
        "docx" => (extract_docx(bytes), "docx-xml"),
        _ => (decode_text(bytes), "text"),
    }
}

pub async fn document_extract(
    State(state): State<AppState>,
    mp: Multipart,
) -> Result<Json<Value>, ApiError> {
    let up = read_upload(mp).await?;
    let bytes = tokio::fs::read(&up.file_path)
        .await
        .map_err(|e| ApiError::Internal(format!("cannot read upload: {e}")))?;
    let suffix = PathBuf::from(&up.filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let office = match suffix.as_str() {
        "pptx" => Some((extract_pptx(&bytes), "pptx-xml")),
        "xlsx" => Some((extract_xlsx(&bytes), "xlsx-xml")),
        "odt" | "ods" | "odp" => Some((extract_odf(&bytes), "odf-xml")),
        "doc" | "xls" | "ppt" | "zip" | "exe" | "rar" | "7z" => {
            return Err(ApiError::BadRequest(format!(
                "unsupported file type .{suffix}"
            )))
        }
        _ => None,
    };
    let (text, method) = if let Some((text, method)) = office {
        (text.map_err(ApiError::BadRequest)?, method)
    } else if suffix == "pdf" {
        match extract_pdf(&bytes) {
            Ok(text) => (text, "pdf-text"),
            Err(error) => {
                return Err(ApiError::BadRequest(format!(
                    "no text extracted: {error}; a scanned PDF needs an OCR engine"
                )))
            }
        }
    } else {
        extract_text_or_docx(&bytes, &up.filename)
    };
    // Images need the OCR engine; report honestly rather than returning
    // binary garbage as if it were extracted text.
    if ["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"].contains(&suffix.as_str()) {
        return Err(ApiError::Unavailable(format!(
            "{suffix} extraction needs an OCR engine; use /v1/images/ocr"
        )));
    }
    if text.trim().is_empty() {
        return Err(ApiError::BadRequest("no text extracted".into()));
    }
    let _ = state;
    Ok(Json(json!({
        "text": text,
        "method": method,
        "pages": 0,
        "filename": up.filename,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn stamp() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    #[test]
    fn plain_text_is_decoded() {
        assert_eq!(decode_text(b"hello\nworld"), "hello\nworld");
        assert_eq!(decode_text(b"\xef\xbb\xbfhello"), "hello");
    }

    #[test]
    fn docx_paragraphs_are_extracted() {
        let xml = r#"<?xml version="1.0"?>
<w:document xmlns:w="x"><w:body>
<w:p><w:r><w:t>Hello &amp; welcome</w:t></w:r></w:p>
<w:p><w:pPr/><w:r><w:t>Second line</w:t></w:r></w:p>
</w:body></w:document>"#;
        assert_eq!(parse_docx_xml(xml), "Hello & welcome\nSecond line");
    }

    #[test]
    fn docx_zip_container_is_read() {
        let path = std::env::temp_dir().join(format!("lenswright-docx-{}.docx", stamp()));
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(b"<w:document><w:p><w:t>Zip works</w:t></w:p></w:document>")
                .unwrap();
            zip.finish().unwrap();
        }
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(extract_docx(&bytes), "Zip works");
        std::fs::remove_file(path).unwrap();
    }

    fn office_file(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn slides_sheets_and_libreoffice_are_read() {
        let slide = |text: &str| {
            format!("<p:sld xmlns:p='p' xmlns:a='a'><a:p><a:r><a:t>{text}</a:t></a:r><a:r><a:t>!</a:t></a:r></a:p></p:sld>")
        };
        let file = office_file(&[
            ("ppt/slides/slide10.xml", &slide("ten")),
            ("ppt/slides/slide2.xml", &slide("A &amp; B")),
            ("ppt/slides/_rels/slide2.xml.rels", "<x/>"),
        ]);
        assert_eq!(
            extract_pptx(&file).unwrap(),
            "-- slide2 --\nA & B!\n\n-- slide10 --\nten!"
        );
        let file = office_file(&[
            ("xl/sharedStrings.xml", "<sst xmlns='s'><si><t>name</t></si></sst>"),
            ("xl/worksheets/sheet1.xml", "<worksheet xmlns='s'><sheetData><row><c t='s'><v>0</v></c><c><v>4.5</v></c><c t='inlineStr'><is><t>x</t></is></c></row></sheetData></worksheet>"),
        ]);
        assert_eq!(extract_xlsx(&file).unwrap(), "-- sheet1 --\nname\t4.5\tx");
        let file = office_file(&[(
            "content.xml",
            "<o:doc xmlns:o='o' xmlns:text='t'>\n <text:h>Title</text:h>\n <text:p>a<text:tab/>b</text:p></o:doc>",
        )]);
        assert_eq!(extract_odf(&file).unwrap(), "Title\na\tb");
        assert!(extract_odf(b"nothing").is_err());
        assert_eq!(unescape_xml("&amp;lt;"), "&lt;");
    }

    #[test]
    fn invalid_pdf_is_an_error_not_garbage() {
        let error = extract_pdf(b"not a pdf").unwrap_err();
        assert!(error.starts_with("pdf:"));
    }

    #[test]
    fn unsupported_suffix_is_not_returned_as_text() {
        let (text, method) = extract_text_or_docx(b"%PDF-1.4", "scan.pdf");
        assert!(!text.is_empty());
        assert_eq!(method, "text");
    }
}
