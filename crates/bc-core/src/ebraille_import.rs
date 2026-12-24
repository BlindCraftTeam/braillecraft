//! eBraille import (plan lines D6 and A19, BrailleCraft's own addition: the original reads no eBraille files): an
//! eBraille package opened as a braille document. The package is read as an EPUB package is (`epub::package`); each
//! content document's body is walked as the eBraille save writes it (`ebraille::page`), so a file BrailleCraft saved
//! opens with its styles and codes, and another program's file opens with its structure:
//! - text: each Unicode braille cell (U+2800 to U+28FF; dots 7 and 8 are not kept) becomes its North American braille
//!   ASCII character, the blank cell and white space a space, runs of spaces one space; any other character is kept;
//! - a block element (div, p, h1 to h6, blockquote, pre, figure, aside) with a class: the template's style whose
//!   class that is (`ebraille::class_of`), else the class with a full stop as the style name; h1 to h6 with no class
//!   the style h1. to h6.; p with no class para.; any other element with no class writes no style. A styled element
//!   inside another ends the outer style first (the save writes no styles inside styles);
//! - a list (ol, ul) with a class: that style, its first item at level 1 with no code; every other item (li, its
//!   level from class lvlNofM, else 1) a level code hlN;
//! - a table: the table start and end codes, a new cell the tab code, a new row the line code; br the line code;
//! - a print page break (role doc-pagebreak): the style RefPage. when the template has it, else the new reference
//!   page code, with its text (or its aria-label) as the page number;
//! - a mark (a with name) the reference point code rps:a, a link to a mark (an href with no folder, file or scheme
//!   in it, as the save writes them) rps:h ... rpe:h; any other link only its text;
//! - scripts and style sheets are left out.
//!
//! Content documents follow each other with nothing between them. The metadata is the package's
//! (`ebraille::metadata_from_opf`), so a saved file's metadata comes back as it was.

use crate::ebraille::{class_of, metadata_from_opf, Metadata};
use crate::epub::{self, element_end, is_page_marker, tag_attr, tag_end, tag_name};

/// The document read from an eBraille package: running text (codes marked 0x1C ... 0x1F) and the metadata.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Read {
    pub running: String,
    pub metadata: Metadata,
}

/// Block elements a class makes a style.
const BLOCKS: [&str; 12] = ["div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "pre", "figure", "aside"];

/// Reads the package with the style names of the template the document is made with.
pub fn read(bytes: &[u8], styles: &[String]) -> Result<Read, String> {
    let package = epub::package(bytes)?;
    let mut w = Walker { styles, ..Default::default() };
    for doc in &package.documents {
        w.body(epub::body_of(doc));
    }
    w.close_style();
    Ok(Read { running: w.out.trim().to_string(), metadata: metadata_from_opf(&package.opf_text) })
}

/// Reads one page body on its own (the braille of a BrailleBlaster file, `bbx::braille`).
pub(crate) fn page(body: &str, styles: &[String]) -> String {
    let mut w = Walker { styles, ..Default::default() };
    w.body(body);
    w.close_style();
    w.out.trim().to_string()
}

/// A braille cell's North American braille ASCII character (lower case, as braille documents keep their text).
fn ascii_of(c: char) -> char {
    match c as u32 {
        0x2800..=0x28ff => crate::emboss::NA_CELLS[(c as u32 & 0x3f) as usize].to_ascii_lowercase() as char,
        _ => c,
    }
}

/// A print page number in braille: the number sign and the digits as the letters a to j; any other label as it is.
fn braille_number(label: &str) -> String {
    if label.is_empty() || !label.bytes().all(|b| b.is_ascii_digit()) {
        return label.to_lowercase();
    }
    let letters: String = label.bytes().map(|b| if b == b'0' { 'j' } else { (b'a' + b - b'1') as char }).collect();
    format!("#{letters}")
}

#[derive(Default)]
struct Walker<'a> {
    styles: &'a [String],
    out: String,
    /// The open elements: name, and the style each opened (None when it opened none or its style was ended early).
    open: Vec<(String, Option<String>)>,
    /// Just after a block code: white space is not text here.
    at_block: bool,
    /// Table state: inside a table, rows begun, cells begun in the current row.
    tables: Vec<(usize, usize)>,
    /// Lists: whether the next item is the first of a list its style opened.
    first_item: Vec<bool>,
}

impl Walker<'_> {
    /// A code; a block code (style starts and ends, tables, cells, rows, line breaks, levels, page breaks) takes no
    /// space before it and none after it, a reference code (rps, rpe) keeps the spaces around it.
    fn code(&mut self, code: &str) {
        let block = !(code.starts_with("rps") || code.starts_with("rpe"));
        if block {
            let kept = self.out.trim_end_matches(' ').len();
            self.out.truncate(kept);
        }
        self.at_block = block;
        self.out.push('\u{1c}');
        self.out.push_str(code);
        self.out.push('\u{1f}');
    }

    fn text(&mut self, raw: &str) {
        let decoded = crate::docx::decode_entities(raw);
        for c in decoded.chars().map(ascii_of) {
            if c.is_whitespace() {
                if !self.out.is_empty() && !self.at_block && !self.out.ends_with(' ') {
                    self.out.push(' ');
                }
                continue;
            }
            // A control character in the file (0x1C to 0x1F would read as code marks) is not text.
            if c.is_control() {
                continue;
            }
            self.at_block = false;
            self.out.push(c);
        }
    }

    /// Whether an open element's entry holds a style (a link's entry holds an empty one: its end is rpe:h).
    fn styled(entry: &Option<String>) -> bool {
        entry.as_deref().is_some_and(|s| !s.is_empty())
    }

    /// The style an element with this class (or none) and name stands for.
    fn style_for(&self, name: &str, class: Option<&str>) -> Option<String> {
        match class.and_then(|c| c.split_whitespace().next()) {
            Some(class) => Some(self.styles.iter().find(|s| class_of(s) == class).cloned().unwrap_or_else(|| format!("{class}."))),
            None if name.len() == 2 && name.starts_with('h') && name.as_bytes()[1].is_ascii_digit() => Some(format!("{name}.")),
            None if name == "p" => Some("para.".to_string()),
            None => None,
        }
    }

    /// Ends the innermost open style, if any (a styled element inside a styled one).
    fn close_style(&mut self) {
        if let Some(i) = self.open.iter().rposition(|(_, s)| Self::styled(s)) {
            let style = self.open[i].1.take().unwrap_or_default();
            self.code(&format!("ee~{style}"));
        }
    }

    fn start_style(&mut self, style: &str) {
        if self.open.iter().any(|(_, s)| Self::styled(s)) {
            self.close_style();
        }
        self.code(&format!("es~{style}"));
    }

    fn end_element(&mut self, name: &str) {
        let Some(i) = self.open.iter().rposition(|(n, _)| n == name) else { return };
        while self.open.len() > i {
            let (n, style) = self.open.pop().unwrap_or_default();
            if n == "table" {
                self.tables.pop();
                self.code("htbe");
            }
            if n == "ol" || n == "ul" {
                self.first_item.pop();
            }
            match style {
                Some(style) if style.is_empty() => self.code("rpe:h"),
                Some(style) => self.code(&format!("ee~{style}")),
                None => {}
            }
        }
    }

    fn body(&mut self, body: &str) {
        let mut pos = 0;
        while let Some(k) = body[pos..].find('<').map(|k| pos + k) {
            self.text(&body[pos..k]);
            if body[k..].starts_with("<!--") {
                pos = body[k..].find("-->").map_or(body.len(), |e| k + e + 3);
                continue;
            }
            let e = tag_end(body, k);
            let tag = &body[k..e];
            let name = tag_name(tag);
            pos = e;
            if name.is_empty() {
                continue;
            }
            if tag.starts_with("</") {
                self.end_element(&name);
                continue;
            }
            let closes = tag.ends_with("/>");
            let class = tag_attr(tag, "class");
            match name.as_str() {
                "script" | "style" => {
                    pos = element_end(body, k, tag, &name);
                    continue;
                }
                _ if is_page_marker(tag) => {
                    let end = element_end(body, k, tag, &name);
                    let inner = epub::strip_tags(&body[e.min(end)..end]);
                    // Its text, else its aria-label, else its title (where eBraille's page list takes the print number
                    // from; ABL Reader reads it there too). A label of print digits is written as a braille number.
                    let label = Some(inner)
                        .filter(|l| !l.trim().is_empty())
                        .or_else(|| tag_attr(tag, "aria-label").filter(|l| !l.trim().is_empty()))
                        .or_else(|| tag_attr(tag, "title"))
                        .map(|l| braille_number(l.trim()))
                        .unwrap_or_default();
                    let style = self.styles.iter().find(|s| s.as_str() == "RefPage.").cloned();
                    match &style {
                        Some(s) => self.start_style(s),
                        None => self.code("lea"),
                    }
                    self.text(label.trim());
                    if let Some(s) = style {
                        self.code(&format!("ee~{s}"));
                    }
                    pos = end;
                    continue;
                }
                "br" => self.code("<"),
                "table" => {
                    self.code("htbs");
                    self.tables.push((0, 0));
                    if !closes {
                        self.open.push((name, None));
                    }
                }
                "tr" => {
                    if let Some(t) = self.tables.last_mut() {
                        t.0 += 1;
                        t.1 = 0;
                        if t.0 > 1 {
                            self.code("<");
                        }
                    }
                }
                "td" | "th" => {
                    if let Some(t) = self.tables.last_mut() {
                        t.1 += 1;
                        if t.1 > 1 {
                            self.code(">");
                        }
                    }
                }
                "ol" | "ul" => {
                    let style = class.as_deref().and_then(|c| self.style_for(&name, Some(c)));
                    if let Some(s) = &style {
                        self.start_style(s);
                    }
                    self.first_item.push(style.is_some());
                    if !closes {
                        self.open.push((name, style));
                    }
                }
                "li" => {
                    let level = class
                        .as_deref()
                        .and_then(|c| c.strip_prefix("lvl"))
                        .and_then(|r| r.split("of").next())
                        .and_then(|n| n.parse::<u32>().ok())
                        .unwrap_or(1);
                    let first = self.first_item.last_mut().map(std::mem::take).unwrap_or(false);
                    if !(first && level == 1) {
                        self.code(&format!("hl{level}"));
                    }
                    if !closes {
                        self.open.push((name, None));
                    }
                }
                "a" => {
                    if let Some(mark) = tag_attr(tag, "name").filter(|m| !m.is_empty()) {
                        self.code(&format!("rps:a~{}", crate::docx::decode_entities(&mark)));
                    } else if let Some(href) = tag_attr(tag, "href").filter(|h| !h.is_empty() && !h.contains(['/', ':', '.', '#'])) {
                        self.code(&format!("rps:h~{}", crate::docx::decode_entities(&href)));
                        if !closes {
                            self.open.push(("a".into(), Some(String::new())));
                        }
                        continue;
                    }
                    if !closes {
                        self.open.push((name, None));
                    }
                }
                n if BLOCKS.contains(&n) => {
                    let style = self.style_for(n, class.as_deref());
                    if let Some(s) = &style {
                        self.start_style(s);
                    }
                    if !closes {
                        self.open.push((name, style));
                    } else if let Some(s) = style {
                        self.code(&format!("ee~{s}"));
                    }
                }
                _ => {
                    if !closes {
                        self.open.push((name, None));
                    }
                }
            }
        }
        self.text(&body[pos..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles() -> Vec<String> {
        ["para.", "h1.", "H2-HeadingCentered.", "RefPage.", "Poetry."].iter().map(|s| s.to_string()).collect()
    }

    /// A document saved as eBraille reads back with its styles, codes and text.
    #[test]
    fn our_own_ebraille_reads_back() {
        let kinds = |name: &str| crate::ebraille::kind_of(name, if name == "RefPage." { "\u{1c}lea\u{1f}" } else { "" });
        let cell = |c: char| crate::emboss::NA_CELLS.iter().position(|&b| b == c.to_ascii_uppercase() as u8).unwrap_or(0) as u8;
        let meta = Metadata { titles: vec!["Round Trip".into()], ..Default::default() };
        let running = "\u{1c}es~h1.\u{1f},title\u{1c}ee~h1.\u{1f}\u{1c}es~H2-HeadingCentered.\u{1f}sub\u{1c}ee~H2-HeadingCentered.\u{1f}\u{1c}es~para.\u{1f},! dog is \"o\u{1c}<\u{1f}next\u{1c}ee~para.\u{1f}\u{1c}es~RefPage.\u{1f}#b\u{1c}ee~RefPage.\u{1f}\u{1c}es~para.\u{1f}more\u{1c}ee~para.\u{1f}";
        let input = crate::ebraille::Input { running, braille: true, kinds: &kinds, cell: &cell, meta: &meta, default_language: None, default_system: None, name: "book" };
        let bytes = crate::ebraille::package(&input);
        let got = read(&bytes, &styles()).unwrap();
        assert_eq!(got.running, running);
        assert_eq!(got.metadata.titles, ["Round Trip"]);
    }

    /// Lists, tables and marks as the save writes them.
    #[test]
    fn lists_tables_and_links() {
        let mut w = Walker { styles: &styles(), ..Default::default() };
        w.body(r#"<ol class="poetry" bc:maxdepth="2"><li class="lvl1of2">⠁</li><li class="lvl2of2">⠃</li></ol><table><tr><td>⠉</td><td>⠙</td></tr><tr><td>⠑</td><td>⠋</td></tr></table><p><a name="x"/>⠛ <a href="x">⠓</a> <a href="https://example.org/">⠊</a></p>"#);
        assert_eq!(
            w.out,
            "\u{1c}es~Poetry.\u{1f}a\u{1c}hl2\u{1f}b\u{1c}ee~Poetry.\u{1f}\u{1c}htbs\u{1f}c\u{1c}>\u{1f}d\u{1c}<\u{1f}e\u{1c}>\u{1f}f\u{1c}htbe\u{1f}\u{1c}es~para.\u{1f}\u{1c}rps:a~x\u{1f}g \u{1c}rps:h~x\u{1f}h\u{1c}rpe:h\u{1f} i\u{1c}ee~para.\u{1f}"
        );
    }

    /// Another program's file: unknown classes become styles of their own name, a page marker's label is the page
    /// number, nested blocks do not nest styles, and spacing between tags is not text.
    #[test]
    fn another_programs_file() {
        let mut w = Walker { styles: &[], ..Default::default() };
        w.body("<section>\n  <h1>⠠⠞</h1>\n  <div class=\"note extra\"><p>⠁⠀⠃</p></div>\n  <span role=\"doc-pagebreak\" aria-label=\"⠼⠃\"/>\n</section>");
        assert_eq!(w.out.trim_end(), "\u{1c}es~h1.\u{1f},t\u{1c}ee~h1.\u{1f}\u{1c}es~note.\u{1f}\u{1c}ee~note.\u{1f}\u{1c}es~para.\u{1f}a b\u{1c}ee~para.\u{1f}\u{1c}lea\u{1f}#b");
    }

    #[test]
    fn a_page_marker_with_only_a_print_number() {
        let mut w = Walker { styles: &[], ..Default::default() };
        w.body(r#"<p>⠁</p><span role="doc-pagebreak" title="120"/><span role="doc-pagebreak" aria-label="3"></span>"#);
        assert_eq!(w.out, "\u{1c}es~para.\u{1f}a\u{1c}ee~para.\u{1f}\u{1c}lea\u{1f}#abj\u{1c}lea\u{1f}#c");
    }

    /// Through the import chain as a braille document's text.
    #[test]
    fn through_the_import_chain() {
        let kinds = |name: &str| crate::ebraille::kind_of(name, "");
        let cell = |c: char| crate::emboss::NA_CELLS.iter().position(|&b| b == c.to_ascii_uppercase() as u8).unwrap_or(0) as u8;
        let meta = Metadata::default();
        let input = crate::ebraille::Input { running: "\u{1c}es~para.\u{1f},text\u{1c}ee~para.\u{1f}", braille: true, kinds: &kinds, cell: &cell, meta: &meta, default_language: None, default_system: None, name: "book" };
        let bytes = crate::ebraille::package(&input);
        let opt = crate::word::Options { styles: styles(), ..Default::default() };
        let got = crate::import_chain::run(&bytes, &crate::import_chain::Recipe::Ebraille(opt), &crate::import_chain::tests::Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        assert_eq!(crate::internal::decode(&got.text), "\u{1c}es~para.\u{1f},text\u{1c}ee~para.\u{1f}");
        assert!(got.metadata.is_some());
    }
}
