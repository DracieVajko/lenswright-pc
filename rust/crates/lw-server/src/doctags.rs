//! Granite Docling: a small model that only reads pages. It knows its own
//! instruction and answers in DocTags, a markup with positions. People want
//! the text.

use std::path::Path;

/// The instruction the model was trained with.
pub const READ_PAGE: &str = "Convert this page to docling.";

pub fn is_docling(model: &Path) -> bool {
    model
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().contains("docling"))
}

const CELLS: [&str; 8] = [
    "fcel", "ecel", "lcel", "ucel", "xcel", "ched", "rhed", "srow",
];
const BLOCKS: [&str; 19] = [
    "doctag",
    "text",
    "title",
    "otsl",
    "page_header",
    "page_footer",
    "page_break",
    "paragraph",
    "caption",
    "footnote",
    "formula",
    "code",
    "list_item",
    "ordered_list",
    "unordered_list",
    "picture",
    "chart",
    "document_index",
    "other",
];

/// Plain text of a DocTags answer: a line for every block, tabs between the
/// cells of a table. Any other answer stays as it is.
pub fn plain_text(answer: &str) -> String {
    if !answer.contains("<doctag>") && !answer.contains("<loc_") {
        return answer.to_string();
    }
    let mut out = String::new();
    let mut rest = answer;
    let mut row_started = false;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let name = rest[1..].split('>').next().unwrap_or("");
        let tag = name.strip_prefix('/').unwrap_or(name);
        let known = rest.len() > name.len() + 1;
        if known && tag == "nl" {
            out.push('\n');
            row_started = false;
        } else if known && CELLS.contains(&tag) {
            if row_started {
                out.push('\t');
            }
            row_started = true;
        } else if known && (BLOCKS.contains(&tag) || tag.starts_with("section_header_level_")) {
            out.push('\n');
            row_started = false;
        } else if !(known && tag.starts_with("loc_")) {
            // Not markup but a character of the page.
            out.push('<');
            rest = &rest[1..];
            continue;
        }
        rest = &rest[name.len() + 2..];
    }
    out.push_str(rest);
    out.lines()
        .map(|line| line.trim_matches(' '))
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_and_tables_become_plain_text() {
        let answer = "<doctag><section_header_level_1><loc_1><loc_2>Invoice 4711</section_header_level_1>\n\
            <text><loc_30><loc_95><loc_187><loc_117>Total: 5 < 6 EUR</text>\n\
            <otsl><loc_1><ched>Item<ched>Price<nl><fcel>Paper<fcel>20.90<nl><fcel>Žltá<ecel><nl></otsl>\n</doctag>";
        assert_eq!(
            plain_text(answer),
            "Invoice 4711\nTotal: 5 < 6 EUR\nItem\tPrice\nPaper\t20.90\nŽltá\t"
        );
        assert_eq!(plain_text("a <b> c"), "a <b> c");
        // Cut off in the middle of a tag.
        assert_eq!(plain_text("<doctag><text>One<lo"), "One<lo");
    }

    #[test]
    fn the_model_is_known_by_its_file() {
        assert!(is_docling(Path::new("x/granite-docling-258M-Q8_0.gguf")));
        assert!(!is_docling(Path::new(
            "docling/Qwen3VL-2B-Instruct-Q4_K_M.gguf"
        )));
    }
}
