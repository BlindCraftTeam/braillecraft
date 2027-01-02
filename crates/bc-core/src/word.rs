//! Word import: the .docx package turned into internal text with codes
//! (spec 28 sections 3, 6 to 8, 12 and 14): the stylesheet's rules (element by element, from its 76
//! templates), the page-break fix, the run combining (font attribute runs joined and written as code instructions),
//! the style map (the text form of the shipped files and the XML form a document may carry), the tag processor
//! (a scanner over the stylesheet's output text that writes the style codes) and the scrub rules it leaves for the
//! step after it. The recipe's rule scripts and the shared steps run on the result (import_chain).

use crate::docx::{self, Element, Node, Part};
use crate::word_pages;
use std::collections::HashMap;

// ------------------------------------------------------------------ settings

/// How hard page breaks are read: as the document's own pages, as the print pages of a scanned book, or from the
/// publisher's own page-break marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PrintPages {
    /// Hard page breaks ignored (the Print Page Breaks list's first choice).
    Ignore,
    Internal,
    Scanned,
    Publishers,
}

impl PrintPages {
    /// The Print Page Breaks list's choices in order: Ignore, Mark from Word document, Treat hard page breaks as
    /// print page breaks, Use publishers' reference page tags.
    pub fn from_choice(n: usize) -> PrintPages {
        [PrintPages::Ignore, PrintPages::Internal, PrintPages::Scanned, PrintPages::Publishers][n.min(3)]
    }
}

/// The Word importer's settings, with their defaults (the Global, Word Importer values).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    /// Text in a braille or SimBraille font is braille (brlinline, brlinline-fr in a French one); text in a Courier font is computer braille.
    pub braille_fonts: bool,
    pub cbc: bool,
    pub ignore_bold: bool,
    pub ignore_italics: bool,
    pub ignore_underline: bool,
    pub ignore_lang: bool,
    pub ignore_typeforms: bool,
    /// Preserve hard page breaks; preserve skipped lines (empty paragraphs).
    pub hard_pages: bool,
    pub skipped_lines: bool,
    pub print_pages: PrintPages,
    pub internal_hyperlinks: bool,
    pub defer_footnotes: bool,
    pub defer_endnotes: bool,
    /// Hyperlinks: 0 the URL, 1 the text, 2 both, 3 a hyperlink code pair; duplicates removed; URLs in plain text
    /// tagged as computer braille.
    pub hyperlinks: u8,
    pub remove_duplicates: bool,
    pub auto_tag_cbc: bool,
    /// Codes typed in the Word document are read as codes (Allow embedded codes).
    pub codes: bool,
    /// Global, Import Options: spaces around math signs of comparison; spaces around dashes removed.
    pub add_spaces: bool,
    pub remove_dash_spaces: bool,
    /// Global, Import Options: the Han characters' language is chosen by the document's print-to-braille table
    /// (HanScriptAuto), else it is `han_language` (HanScriptLanguage: 0 Mandarin, 1 Cantonese, 2 Japanese, 3
    /// Korean, 4 Zhuyin); spec A15.11.
    pub han_auto: bool,
    pub han_language: u8,
    /// The print-to-braille table name of the document the import goes into, for `han_auto`.
    pub forward_table: String,
    /// The style names of the document the import goes into (its template's styles): the Word recipe's math steps
    /// run by whether it has the styles math and math-NLE.
    pub styles: Vec<String>,
    /// A PowerPoint presentation's speaker notes come in after each slide (BrailleCraft's own, plan line D8).
    pub slide_notes: bool,
    /// Global, Word Importer, UEB Typeform Mappings: what stands for Script and Transcriber-defined #1 to #5, each
    /// "font:", "fontContains:", "highlight:" or "textColor:" and a value, "dropShadow" or "outline"; empty for none.
    pub typeforms: [String; 6],
}

/// The attribute letter of each typeform mapping, in the order of `Options::typeforms`.
const TYPEFORM_LETTERS: [char; 6] = ['c', '1', '2', '3', '4', '5'];

/// The names the typeform mappings may give for colors, and what a Word file holds for them.
const TYPEFORM_NAMES: &str = include_str!("../../../tables/word-styles/typeform-attributes.txt");

/// A typeform mapping as (kind, value), a color's name turned into what the file holds.
fn typeform_rule(mapping: &str) -> (String, String) {
    let named = TYPEFORM_NAMES
        .lines()
        .filter_map(|l| l.split_once("->"))
        .find(|(name, _)| name.trim().eq_ignore_ascii_case(mapping.trim()))
        .map_or(mapping.trim(), |(_, value)| value.trim());
    let (kind, value) = named.split_once(':').unwrap_or((named, ""));
    (kind.to_string(), value.trim().to_string())
}

/// Whether a run or style with the properties `pr` has the typeform of a rule. The font kinds are looked at when
/// the runs are combined (`font_bits`).
fn has_typeform((kind, value): &(String, String), pr: Option<&Element>) -> bool {
    let val = |name: &str| pr.and_then(|p| p.element(name)).and_then(|e| e.attr("w:val"));
    match kind.as_str() {
        "textColor" => val("w:color") == Some(value),
        // Word's standard red became a darker one in 2025, so red is a range.
        "textColorIsRed" => val("w:color").and_then(|c| u32::from_str_radix(c, 16).ok().filter(|_| c.len() == 6)).is_some_and(|c| c >> 16 >= 220 && (c >> 8) & 255 <= 5 && c & 255 <= 5),
        "highlight" => val("w:highlight") == Some(value),
        "dropShadow" => pr.is_some_and(|p| p.element("w14:shadow").is_some()),
        "outline" => pr.is_some_and(|p| p.element("w14:textOutline").is_some()),
        _ => false,
    }
}

impl Default for Options {
    fn default() -> Options {
        Options {
            braille_fonts: false,
            cbc: false,
            ignore_bold: false,
            ignore_italics: false,
            ignore_underline: false,
            ignore_lang: true,
            ignore_typeforms: false,
            hard_pages: true,
            skipped_lines: false,
            // The defaults, from the settings descriptor table (spec 28 section 19): section Word,
            // PrintPages "none", the embedded codes key "yes", PreserveHardPageBreaks "yes", IgnoreLanguageSwitches "yes",
            // the rest "no"; section Hyperlinks, Action "both", RemoveDuplicates "yes", AutoTagCBC "yes"; section
            // ImportOptions, AddSpaces "no", RemoveDashSpaces "no".
            print_pages: PrintPages::Ignore,
            internal_hyperlinks: false,
            defer_footnotes: true,
            defer_endnotes: true,
            hyperlinks: 2,
            remove_duplicates: true,
            auto_tag_cbc: true,
            codes: true,
            add_spaces: false,
            remove_dash_spaces: false,
            // Section Word, HanScriptAuto "yes" and HanScriptLanguage "Mandarin".
            han_auto: true,
            han_language: 0,
            forward_table: String::new(),
            styles: Vec::new(),
            typeforms: Default::default(),
            slide_notes: false,
        }
    }
}

/// The program data file of a template's Word style map name (the "word:mws" pseudo-style's text; the standard
/// file names are kept as data under the program's own names).
pub fn map_file_name(name: &str) -> String {
    match name.trim().to_lowercase().as_str() {
        "aussie" | "australian" => "australian".into(),
        "bana" => "bana".into(),
        "francais" | "french" => "french".into(),
        "rus" | "russian" => "russian".into(),
        "ukbasic" | "uk-basic" => "uk-basic".into(),
        // The program's own map, an empty name and any name with no map shipped.
        _ => "default".into(),
    }
}

/// The control characters step (the recipe's control-character script, run on the stylesheet's output before the
/// tag processor): in every text node, a tab or a line feed becomes a space and every other character below a
/// space is dropped.
pub(crate) fn strip_controls(e: &mut Element) {
    for c in &mut e.children {
        match c {
            Node::Text(t) => {
                if let std::borrow::Cow::Owned(s) = controls_stripped(t) {
                    *t = s;
                }
            }
            Node::Element(child) => strip_controls(child),
            Node::Pi(_) => {}
        }
    }
}

/// The control characters step over one text: the text itself when it has none to change.
fn controls_stripped(t: &str) -> std::borrow::Cow<'_, str> {
    if t.chars().any(|ch| (ch as u32) < 0x20) {
        std::borrow::Cow::Owned(t.chars().filter_map(|ch| match ch as u32 { 9 | 10 => Some(' '), 0..=31 => None, _ => Some(ch) }).collect())
    } else {
        std::borrow::Cow::Borrowed(t)
    }
}

/// The hyperlinks step (spec 28 section 10): a link arrives as 0x10 URL 0x10 TEXT 0x10; `action` 0 writes the URL,
/// 1 the text, 2 the text then " (URL)" unless `remove_duplicates` and the text equals the URL, 3 the link codes
/// rps:h and rpe:h around the text; an internal link (URL starting "#") under any action but 3 writes the text
/// only. With `tag_mode` 1 or 2, URLs and e-mail addresses in plain text are wrapped in computer braille codes
/// (mode 1: cbi and wb-cb before, txi and wb after; mode 2: the compinline style).
///
/// Spaces at the end of a link's text (a Word or RTF link takes the space after it, as its codes change only before
/// a character above the space) are written after what the link becomes, so "the site (URL) today" keeps its
/// space: BrailleCraft's own rule (OWNER 2026-12-21), where the text with " (URL)" after it lost it.
pub fn hyperlinks(text: &[u8], action: u8, remove_duplicates: bool, tag_mode: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    let mut plain_start = 0;
    let flush_plain = |out: &mut Vec<u8>, plain: &[u8]| {
        if tag_mode == 0 {
            out.extend_from_slice(plain);
        } else {
            auto_tag(plain, tag_mode, out);
        }
    };
    while i < text.len() {
        if text[i] == 0x10 {
            flush_plain(&mut out, &text[plain_start..i]);
            let rest = &text[i + 1..];
            let Some(u) = rest.iter().position(|&b| b == 0x10) else {
                out.extend_from_slice(&text[i..]);
                plain_start = text.len();
                break;
            };
            let url = &rest[..u];
            let after = &rest[u + 1..];
            let Some(t) = after.iter().position(|&b| b == 0x10) else {
                out.extend_from_slice(&text[i..]);
                plain_start = text.len();
                break;
            };
            let whole = &after[..t];
            let kept = whole.iter().rposition(|b| !b.is_ascii_whitespace()).map_or(0, |p| p + 1);
            let (link_text, trailing) = whole.split_at(kept);
            let internal = url.first() == Some(&b'#');
            match action {
                3 => {
                    out.extend_from_slice(b"\x1crps:h~");
                    out.extend_from_slice(url);
                    out.push(0x1f);
                    out.extend_from_slice(link_text);
                    out.extend_from_slice(b"\x1crpe:h\x1f");
                }
                _ if internal => flush_plain(&mut out, link_text),
                0 => flush_plain(&mut out, url),
                1 => flush_plain(&mut out, link_text),
                _ => {
                    flush_plain(&mut out, link_text);
                    if !(remove_duplicates && same_link(link_text, url)) {
                        out.extend_from_slice(b" (");
                        flush_plain(&mut out, url);
                        out.push(b')');
                    }
                }
            }
            out.extend_from_slice(trailing);
            i += 1 + u + 1 + t + 1;
            plain_start = i;
        } else {
            i += 1;
        }
    }
    if plain_start < text.len() {
        flush_plain(&mut out, &text[plain_start..]);
    }
    out
}

impl Options {
    /// How addresses are tagged ([`hyperlinks`]): not at all, with codes, or with the compinline style where the
    /// document has it.
    pub fn tag_mode(&self) -> u8 {
        match self.auto_tag_cbc {
            false => 0,
            true if self.styles.iter().any(|s| s.eq_ignore_ascii_case("compinline")) => 2,
            true => 1,
        }
    }
}

/// Whether a link's text equals its URL: the text's codes skipped, upper-cased, and
/// equal when the text runs out and the URL has no further letter or digit.
fn same_link(text: &[u8], url: &[u8]) -> bool {
    let mut t = 0;
    let mut u = 0;
    loop {
        while t < text.len() && text[t] == 0x1c {
            t = text[t..].iter().position(|&b| b == 0x1f).map_or(text.len(), |p| t + p + 1);
        }
        if t >= text.len() {
            return !url[u..].iter().any(|b| b.is_ascii_alphanumeric());
        }
        if u >= url.len() || text[t].to_ascii_uppercase() != url[u].to_ascii_uppercase() {
            return false;
        }
        t += 1;
        u += 1;
    }
}

/// Addresses in plain text wrapped in the computer braille codes of `mode`: "http://", "https://" or "mailto:" and a
/// name with a dot in it (and what follows its "/"), and e-mail addresses. Punctuation that ends a sentence, and
/// brackets, stay outside; "<" and ">" around an address go inside with it. BrailleCraft's own: "#", "~", "+" and ":"
/// belong to an address too, and a dot at its end does not.
fn auto_tag(plain: &[u8], mode: u8, out: &mut Vec<u8>) {
    let (open, close): (&[u8], &[u8]) = if mode == 1 { (b"\x1ccbi\x1f\x1cwb-cb\x1f", b"\x1ctxi\x1f\x1cwb\x1f") } else { (b"\x1ces~compinline\x1f", b"\x1cee~compinline\x1f") };
    let is_name = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_');
    let mut i = 0;
    let mut copied = 0;
    while i < plain.len() {
        if plain[i] == 0x1c {
            i = plain[i..].iter().position(|&b| b == 0x1f).map_or(plain.len(), |p| i + p + 1);
            continue;
        }
        let rest = &plain[i..];
        let prefix = [&b"http://"[..], b"https://", b"mailto:"].iter().find(|p| rest.len() >= p.len() && rest[..p.len()].eq_ignore_ascii_case(p)).map(|p| p.len());
        let web = prefix.is_some_and(|n| plain[i + n - 1] == b'/');
        let (mut start, name) = match prefix {
            Some(n) => (i, i + n),
            None if plain[i] == b'@' => (copied + plain[copied..i].iter().rposition(|&b| !is_name(b)).map_or(0, |p| p + 1), i + 1),
            None => {
                i += 1;
                continue;
            }
        };
        let run = |from: usize, more: &[u8]| from + plain[from..].iter().position(|&b| !is_name(b) && !more.contains(&b)).unwrap_or(plain.len() - from);
        let mut end = run(name, if web { b":" } else if prefix.is_some() { b"@" } else { b"" });
        let dotted = plain[name..end].contains(&b'.') && (prefix.is_some() || start < i);
        // An e-mail address with a "/" after its name is none (the reference tags nothing there); after "mailto:"
        // what follows the "/" belongs to the address, as on the web (FUN_00e3ed50).
        if prefix.is_none() && dotted && plain.get(end) == Some(&b'/') {
            i = end;
            continue;
        }
        if (web && matches!(plain.get(end), Some(b'/' | b'?' | b'#'))) || (prefix.is_some() && plain.get(end) == Some(&b'/')) {
            end = run(end, b"/%?&=#~+:@");
        }
        while end > name && matches!(plain[end - 1], b'.' | b':' | b'?') {
            end -= 1;
        }
        if !dotted || !plain[name..end].contains(&b'.') {
            i = end.max(i + 1);
            continue;
        }
        if start > copied && plain[start - 1] == b'<' && plain.get(end) == Some(&b'>') {
            start -= 1;
            end += 1;
        }
        out.extend_from_slice(&plain[copied..start]);
        out.extend_from_slice(open);
        out.extend_from_slice(&plain[start..end]);
        out.extend_from_slice(close);
        copied = end;
        i = end;
    }
    out.extend_from_slice(&plain[copied..]);
}

/// The apostrophe and quote forms of the character step (spec 28 section 11, step 3, run when the quotes script
/// follows): U+0027, U+2018 and U+2019 each take an override when one is given; otherwise the character is classed
/// by its neighbours (a letter or digit before only: U+2019; after only: U+2018, or U+02BC when it was U+2019;
/// both or neither: U+0027).
pub fn quote_forms(text: &str, apostrophe: Option<char>, left: Option<char>, right: Option<char>) -> String {
    quote_forms_chars(text, apostrophe, left, right).collect()
}

/// The characters of the text with their quote forms, one at a time: a window of the character before and the one
/// after, not a vector of every character of the text.
pub fn quote_forms_chars(text: &str, apostrophe: Option<char>, left: Option<char>, right: Option<char>) -> impl Iterator<Item = char> + '_ {
    let mut chars = text.chars().peekable();
    let mut prev: Option<char> = None;
    std::iter::from_fn(move || {
        let c = chars.next()?;
        let replaced = match c {
            '\u{27}' => apostrophe,
            '\u{2018}' => left,
            '\u{2019}' => right,
            _ => {
                prev = Some(c);
                return Some(c);
            }
        };
        if let Some(r) = replaced {
            prev = Some(c);
            return Some(r);
        }
        let before = prev.is_some_and(|p| p.is_alphanumeric());
        let after = chars.peek().is_some_and(|n| n.is_alphanumeric());
        prev = Some(c);
        Some(match (before, after) {
            (true, false) => '\u{2019}',
            (false, true) => {
                if c == '\u{2019}' {
                    '\u{2bc}'
                } else {
                    '\u{2018}'
                }
            }
            _ => '\u{27}',
        })
    })
}

// ------------------------------------------------------------------ the package's parts

/// The parts the stylesheet reads: the main document, its relationships, the notes, comments, styles and numbering.
pub struct Package {
    pub document: Element,
    pub rels: Option<Element>,
    pub footnotes: Option<Element>,
    pub endnotes: Option<Element>,
    pub comments: Option<Element>,
    pub styles: Option<Element>,
    pub numbering: Option<Element>,
    pub settings: Option<Element>,
    pub parts: Vec<Part>,
}

/// A part without the text deleted or moved away with changes tracked, as a .doc and an .odt file are read. My choice:
/// the original's stylesheet has no rule for it, so the text would stand in the document again.
fn without_deleted(mut e: Element) -> Element {
    e.children.retain(|c| !matches!(c, Node::Element(e) if matches!(e.name.as_str(), "w:del" | "w:moveFrom")));
    e.children = e.children.into_iter().map(|c| if let Node::Element(e) = c { Node::Element(without_deleted(e)) } else { c }).collect();
    e
}

/// A part with the signs of fonts of signs (Symbol, Wingdings) as text: those of w:sym, and those typed in such a font.
fn with_signs(mut e: Element) -> Element {
    let font = e.at(&["w:rPr", "w:rFonts"]).and_then(|f| f.attr("w:ascii").or_else(|| f.attr("w:hAnsi"))).unwrap_or("").to_string();
    for c in &mut e.children {
        let Node::Element(c) = c else { continue };
        let sign = match c.name.as_str() {
            "w:t" => crate::sign_fonts::text(&font, &c.text()),
            "w:sym" => {
                let place = c.attr("w:char").and_then(|c| u32::from_str_radix(c, 16).ok()).map(|c| if c < 0x100 { c + 0xf000 } else { c });
                let own = place.and_then(char::from_u32).map(String::from).unwrap_or_default();
                Some(crate::sign_fonts::text(c.attr("w:font").unwrap_or(""), &own).unwrap_or(own))
            }
            _ => {
                *c = with_signs(std::mem::take(c));
                None
            }
        };
        if let Some(sign) = sign {
            c.name = "w:t".into();
            c.attrs = vec![("xml:space".into(), "preserve".into())];
            c.children = vec![Node::Text(sign)];
        }
    }
    e
}

/// Puts the part's name before each relationship its elements name.
fn rename_links(e: &mut Element, part: &str) {
    e.attrs.iter_mut().filter(|(k, _)| k == "r:id").for_each(|(_, id)| *id = format!("{part}:{id}"));
    for c in &mut e.children {
        if let Node::Element(c) = c {
            rename_links(c, part);
        }
    }
}

impl Package {
    pub fn open(bytes: &[u8]) -> Result<Package, String> {
        let parts = docx::parts(bytes)?;
        let text = |name: &str| docx::xml_part(&parts, name).map(|p| p.map(|p| with_signs(without_deleted(p))));
        let document = text("word/document.xml")?.ok_or(crate::mark!("This is not a Word document (no word/document.xml)."))?;
        let mut rels = docx::xml_part(&parts, "word/_rels/document.xml.rels")?;
        // The notes name their links and objects in lists of their own: joined to the document's under names of their own.
        let mut notes = |name: &str| -> Result<Option<Element>, String> {
            let mut part = text(&format!("word/{name}.xml"))?;
            if let (Some(part), Some(own)) = (&mut part, docx::xml_part(&parts, &format!("word/_rels/{name}.xml.rels"))?) {
                rename_links(part, name);
                let all = rels.get_or_insert_with(Element::default);
                all.children.extend(own.children.into_iter().map(|c| match c {
                    Node::Element(mut rel) => {
                        rel.attrs.iter_mut().filter(|(k, _)| k == "Id").for_each(|(_, id)| *id = format!("{name}:{id}"));
                        Node::Element(rel)
                    }
                    other => other,
                }));
            }
            Ok(part)
        };
        let (footnotes, endnotes) = (notes("footnotes")?, notes("endnotes")?);
        Ok(Package {
            rels,
            footnotes,
            endnotes,
            comments: docx::xml_part(&parts, "word/comments.xml")?,
            styles: docx::xml_part(&parts, "word/styles.xml")?,
            numbering: docx::xml_part(&parts, "word/numbering.xml")?,
            settings: docx::xml_part(&parts, "word/settings.xml")?,
            document,
            parts,
        })
    }

    /// A relationship by id: (Target, TargetMode).
    fn rel(&self, id: &str) -> Option<(&str, &str)> {
        let rels = self.rels.as_ref()?;
        rels.elements("Relationship").find(|r| r.attr("Id") == Some(id)).map(|r| (r.attr("Target").unwrap_or(""), r.attr("TargetMode").unwrap_or("")))
    }

    /// A part named by a relationship, under word/.
    fn rel_part(&self, id: &str) -> Option<Element> {
        let (target, _) = self.rel(id)?;
        docx::xml_part(&self.parts, &docx::target_name("word/", target)).ok().flatten().map(|p| with_signs(without_deleted(p)))
    }

    /// The name of a style by its id (styles.xml), else the id.
    pub fn style_name(&self, id: &str) -> String {
        self.styles
            .as_ref()
            .and_then(|s| s.elements("w:style").find(|st| st.attr("w:styleId") == Some(id)))
            .and_then(|st| st.element("w:name").and_then(|n| n.attr("w:val")).map(str::to_string))
            .unwrap_or_else(|| id.to_string())
    }

    fn style(&self, id: &str) -> Option<&Element> {
        self.styles.as_ref()?.elements("w:style").find(|st| st.attr("w:styleId") == Some(id))
    }

    /// The numbering of a style, through the styles it is based on.
    fn style_num_pr(&self, id: &str, depth: usize) -> Option<&Element> {
        let style = self.style(id)?;
        if let Some(n) = style.at(&["w:pPr", "w:numPr"]) {
            return Some(n);
        }
        let base = style.element("w:basedOn")?.attr("w:val")?;
        if base == id || depth > 20 {
            return None;
        }
        self.style_num_pr(base, depth + 1)
    }
}

// ------------------------------------------------------------------ the stylesheet's rules

/// The stylesheet's output tree: elements named as it names them (p, text, br, box, doc, head, styles, style,
/// body, and the bc: elements) with their attributes, and text.
struct Transform<'a> {
    pkg: &'a Package,
    opt: &'a Options,
    /// Whether the paragraph being written has a right tab stop with dot leaders (its tabs are leader tabs).
    leader: std::cell::Cell<bool>,
    /// The typeform mappings (`typeform_rule`).
    typeforms: [(String, String); 6],
    /// The numbers of the notes' marks by the notes' ids (`note_numbers`), and that of the note being written.
    footnote_numbers: HashMap<String, String>,
    endnote_numbers: HashMap<String, String>,
    note_number: std::cell::RefCell<String>,
    /// Whether the paragraph being written has had no text yet: a page break there stands before the paragraph.
    leading: std::cell::Cell<bool>,
    /// In a link to an entry of the table of contents: its runs have no style of their own.
    toc_link: std::cell::Cell<bool>,
    /// In a table's cell, whose paragraphs are written without a style.
    in_cell: std::cell::Cell<bool>,
    /// The document's own pages are marked in its text (`word_pages::mark`).
    own_pages: bool,
}

/// The print page mark for the page a `word_pages::PAGE` element names.
fn print_page(page: &Element) -> Node {
    Node::Element(Element { children: vec![Node::Text(page.text())], ..el("bc:pagebreak") })
}

/// Whether the document has its print pages marked by comments, as the original's Word macro leaves them.
fn has_page_comments(pkg: &Package) -> bool {
    pkg.comments.as_ref().is_some_and(|c| c.elements("w:comment").any(|c| c.text().contains("PageBreak")))
}

/// Whether a paragraph has a page break before any text.
fn starts_with_page_break(p: &Element) -> bool {
    for c in p.elements("w:r").flat_map(|r| r.element_children()) {
        match c.name.as_str() {
            "w:br" if c.attr("w:type") == Some("page") => return true,
            "w:t" if !c.text().is_empty() => return false,
            _ => {}
        }
    }
    false
}

/// The numbers the marks of footnotes (`kind` "w:footnote") or endnotes ("w:endnote") show, by the note's id: counted in
/// the document's order, in the format and from the start its section gives (else the settings; footnotes 1, 2, 3 and
/// endnotes i, ii, iii), again from the start in each section when that is set. A mark with characters of its own takes
/// no number. INFERENCE: numbers that start again on every page go on, as the pages are not in the file. (The original
/// writes the note's id, which is not its number once notes were moved or taken out.)
fn note_numbers(body: &Element, settings: Option<&Element>, kind: &str) -> HashMap<String, String> {
    let (properties, reference) = (format!("{kind}Pr"), format!("{kind}Reference"));
    let children: Vec<&Element> = body.element_children().collect();
    let section_of = |c: &&Element| if c.name == "w:sectPr" { Some(*c) } else { c.at(&["w:pPr", "w:sectPr"]) }.cloned();
    let mut out = HashMap::new();
    let mut count: Option<i64> = None;
    let mut from = 0;
    while from < children.len() {
        let end = (from..children.len()).find(|&k| section_of(&children[k]).is_some()).unwrap_or(children.len() - 1);
        let section = section_of(&children[end]);
        let value = |name: &str| {
            let own = section.as_ref().and_then(|s| s.at(&[&properties, name]));
            own.or_else(|| settings.and_then(|s| s.at(&[&properties, name]))).and_then(|v| v.attr("w:val")).map(str::to_string)
        };
        let start = value("w:numStart").and_then(|v| v.parse().ok()).unwrap_or(1);
        let format = value("w:numFmt").unwrap_or_else(|| if kind == "w:endnote" { "lowerRoman" } else { "decimal" }.to_string());
        if value("w:numRestart").as_deref() == Some("eachSect") {
            count = None;
        }
        let mut next = count.unwrap_or(start);
        for c in &children[from..=end] {
            let mut references = Vec::new();
            c.find_all(&|e| e.name == reference, &mut references);
            for r in references.iter().filter(|r| matches!(r.attr("w:customMarkFollows"), None | Some("0" | "false" | "off"))) {
                let id = r.attr("w:id").unwrap_or("").to_string();
                if !out.contains_key(&id) {
                    out.insert(id, number_text(next, &format));
                    next += 1;
                }
            }
        }
        count = Some(next);
        from = end + 1;
    }
    out
}

/// A number in a numbering format (spec 28 8a). (The original's alphabet for the letter formats ends "xzy".)
pub(crate) fn number_text(value: i64, fmt: &str) -> String {
    let letters = |upper: bool| {
        let alphabet: Vec<char> = ('a'..='z').collect();
        let v = value.max(1) as usize;
        let c = alphabet[(v - 1) % 26];
        let s: String = std::iter::repeat(c).take((v - 1) / 26 + 1).collect();
        if upper { s.to_uppercase() } else { s }
    };
    match fmt {
        "bullet" => "\u{2022}".to_string(),
        "decimalEnclosedCircle" | "decimalEnclosedParen" => format!("( {value} )"),
        "decimalEnclosedFullstop" => format!("{value}."),
        "lowerLetter" => letters(false),
        "upperLetter" => letters(true),
        "lowerRoman" => roman(value).to_lowercase(),
        "upperRoman" => roman(value),
        "none" => String::new(),
        _ => format!("{value}"),
    }
}

fn el(name: &str) -> Element {
    Element { name: name.to_string(), ..Element::default() }
}

fn with_attr(mut e: Element, name: &str, value: &str) -> Element {
    e.attrs.push((name.to_string(), value.to_string()));
    e
}

/// Whether an element is an equation object (Equation Editor's Equation.3, MathType's Equation.DSMT4 and the like).
fn is_equation(e: &Element) -> bool {
    e.name == "o:OLEObject" && e.attr("ProgID").is_some_and(|p| p.starts_with("Equation."))
}

fn enabled(e: Option<&Element>) -> bool {
    e.is_some_and(|e| e.attr("w:val") != Some("0") && e.attr("w:val") != Some("false"))
}

fn disabled(e: Option<&Element>) -> bool {
    e.is_some_and(|e| e.attr("w:val") == Some("0") || e.attr("w:val") == Some("false"))
}

impl<'a> Transform<'a> {
    /// The whole document: the stylesheet's w:body rule.
    fn body(&self, body: &Element) -> Element {
        let mut doc = el("doc");
        let mut head = el("head");
        let mut styles = el("styles");
        if let Some(s) = &self.pkg.styles {
            for st in s.elements("w:style").filter(|st| matches!(st.attr("w:type"), Some("paragraph") | Some("character"))) {
                let mut style = with_attr(el("style"), "id", st.attr("w:styleId").unwrap_or(""));
                if let Some(f) = st.at(&["w:rPr", "w:rFonts"]).and_then(|f| f.attr("w:ascii")) {
                    style = with_attr(style, "font", f);
                }
                self.add_attributes(&mut style, st);
                styles.children.push(Node::Element(style));
            }
        }
        head.children.push(Node::Element(styles));
        doc.children.push(Node::Element(head));
        let mut out = el("body");
        // With the document's own pages, the first has its mark in the text.
        if let Some(num) = body.at(&["w:sectPr", "w:pgNumType"]).filter(|_| !self.own_pages) {
            if let Some(start) = num.attr("w:start") {
                let name = match num.attr("w:fmt") {
                    Some("lowerRoman") => "bc:pageNumLRStart",
                    Some("upperRoman") => "bc:pageNumURStart",
                    _ => "bc:pageNumStart",
                };
                let mut e = el(name);
                e.children.push(Node::Text(start.to_string()));
                out.children.push(Node::Element(e));
            }
        }
        let has_math = body.elements("w:p").any(Self::has_equation);
        if has_math {
            out.children.push(Node::Element(el("bc:tcs")));
        }
        let children = body.element_children().collect::<Vec<_>>();
        for (k, c) in children.iter().enumerate() {
            self.apply(c, &children, k, &mut out);
        }
        self.endnotes(body, &mut out);
        if has_math {
            out.children.push(Node::Element(el("bc:tce")));
        }
        doc.children.push(Node::Element(out));
        doc
    }

    fn has_equation(p: &Element) -> bool {
        let mut found = Vec::new();
        p.find_all(&is_equation, &mut found);
        !found.is_empty()
    }

    /// The deferred endnotes at the end of the body.
    fn endnotes(&self, body: &Element, out: &mut Element) {
        if !self.opt.defer_endnotes {
            return;
        }
        let mut references = Vec::new();
        body.find_all(&|e| e.name == "w:endnoteReference", &mut references);
        let mut done: Vec<&str> = Vec::new();
        for id in references.iter().filter_map(|r| r.attr("w:id")) {
            // Text boxes are in the file twice.
            if !done.contains(&id) {
                done.push(id);
                let mut note = el("bc:note");
                self.note("w:endnote", id, &mut note);
                out.children.push(Node::Element(note));
            }
        }
    }

    /// The content of a note (`kind` w:footnote or w:endnote), with the number its mark has.
    fn note(&self, kind: &str, id: &str, out: &mut Element) {
        let (part, numbers) = if kind == "w:footnote" { (&self.pkg.footnotes, &self.footnote_numbers) } else { (&self.pkg.endnotes, &self.endnote_numbers) };
        let Some(note) = part.as_ref().and_then(|p| p.elements(kind).find(|n| n.attr("w:id") == Some(id))) else { return };
        let (outer, cell) = (self.note_number.replace(numbers.get(id).cloned().unwrap_or_default()), self.in_cell.replace(false));
        self.apply_children(note, out);
        self.note_number.replace(outer);
        self.in_cell.set(cell);
    }

    /// apply-templates over the children of `e`.
    fn apply_children(&self, e: &Element, out: &mut Element) {
        let children: Vec<&Element> = e.element_children().collect();
        let mut k = 0;
        for c in &e.children {
            match c {
                Node::Text(t) => out.children.push(Node::Text(t.clone())),
                Node::Element(child) => {
                    self.apply(child, &children, k, out);
                    k += 1;
                }
                Node::Pi(text) => out.children.push(Node::Pi(text.clone())),
            }
        }
    }

    /// One element through the rule that matches it; `siblings` and `k` give its element siblings and its place.
    fn apply(&self, e: &Element, siblings: &[&Element], k: usize, out: &mut Element) {
        match e.name.as_str() {
            "w:p" => self.paragraph(e, siblings, k, out),
            "w:r" => self.run(e, out),
            "w:t" => {
                let text = e.text();
                self.leading.set(self.leading.get() && text.is_empty());
                out.children.push(Node::Text(text));
            }
            "w:tab" => {
                // A right tab stop with dot leaders in the paragraph makes its tabs leader tabs.
                out.children.push(Node::Element(el(if self.leader.get() { "bc:ltab" } else { "bc:tab" })));
            }
            "w:br" => match e.attr("w:type") {
                // The page break after text in the paragraph: a hard page. (One before it is written by the paragraph.)
                Some("page") if !self.leading.get() => self.simple_hardpage(out),
                None => out.children.push(Node::Element(el("bc:l"))),
                _ => {}
            },
            // At the start of a paragraph it is written before it.
            word_pages::PAGE if self.leading.get() || siblings.iter().any(|s| s.name == "w:tc") => {}
            word_pages::PAGE => out.children.push(print_page(e)),
            "w:footnoteReference" => {
                let id = e.attr("w:id").unwrap_or("");
                out.children.push(Node::Text(self.footnote_numbers.get(id).cloned().unwrap_or_default()));
                if !self.opt.defer_footnotes {
                    let mut note = el("bc:note");
                    self.note("w:footnote", id, &mut note);
                    out.children.push(Node::Element(note));
                }
            }
            "w:endnoteReference" => {
                let id = e.attr("w:id").unwrap_or("");
                out.children.push(Node::Text(self.endnote_numbers.get(id).cloned().unwrap_or_default()));
                if !self.opt.defer_endnotes {
                    let mut note = el("bc:note");
                    self.note("w:endnote", id, &mut note);
                    out.children.push(Node::Element(note));
                }
            }
            // The note's own number, at its start.
            "w:footnoteRef" | "w:endnoteRef" => out.children.push(Node::Text(self.note_number.borrow().clone())),
            "w:commentReference" => {
                let id = e.attr("w:id").unwrap_or("");
                let whole: String = self
                    .pkg
                    .comments
                    .as_ref()
                    .and_then(|c| c.elements("w:comment").find(|c| c.attr("w:id") == Some(id)))
                    .map(|c| c.elements("w:p").flat_map(|p| p.elements("w:r")).flat_map(|r| r.elements("w:t")).map(|t| t.text()).collect())
                    .unwrap_or_default();
                if let Some((start, number)) = whole.split_once(':') {
                    if start.ends_with("PageBreak") {
                        let mut pb = el("bc:pagebreak");
                        pb.children.push(Node::Text(number.to_string()));
                        out.children.push(Node::Element(pb));
                    }
                } else if whole.ends_with("PageBreak") {
                    out.children.push(Node::Element(el("bc:pagebreak")));
                }
            }
            "w:bookmarkStart" => {
                if self.opt.internal_hyperlinks {
                    out.children.push(Node::Element(with_attr(el("bc:rps_a"), "name", e.attr("w:name").unwrap_or(""))));
                }
            }
            "w:bookmarkEnd" => {
                if self.opt.internal_hyperlinks {
                    out.children.push(Node::Element(el("bc:rpe_a")));
                }
            }
            "w:hyperlink" => {
                let rel = e.attr("r:id").and_then(|id| self.pkg.rel(id));
                let outer = self.toc_link.replace(e.attr("w:anchor").is_some_and(|a| a.starts_with("_Toc")));
                match rel {
                    Some((target, "External")) => {
                        out.children.push(Node::Element(el("bc:hyperlink-byte")));
                        out.children.push(Node::Text(target.to_string()));
                        out.children.push(Node::Element(el("bc:hyperlink-byte")));
                        self.apply_children(e, out);
                        out.children.push(Node::Element(el("bc:hyperlink-byte")));
                    }
                    _ => {
                        if self.opt.internal_hyperlinks {
                            out.children.push(Node::Element(el("bc:hyperlink-byte")));
                            out.children.push(Node::Text(format!("#{}", e.attr("w:anchor").unwrap_or(""))));
                            out.children.push(Node::Element(el("bc:hyperlink-byte")));
                        }
                        self.apply_children(e, out);
                        if self.opt.internal_hyperlinks {
                            out.children.push(Node::Element(el("bc:hyperlink-byte")));
                        }
                    }
                }
                self.toc_link.set(outer);
            }
            "w:instrText" => {}
            // The reading printed over a text.
            "w:ruby" => {
                let part = |name: &str| e.element(name).map(|p| p.elements("w:r").flat_map(|r| r.elements("w:t")).map(|t| t.text()).collect::<String>()).unwrap_or_default();
                out.children.push(Node::Text(crate::japanese::annotated(&part("w:rubyBase"), &part("w:rt"))));
            }
            "wp:anchor" => {
                if let Some(d) = e.elements("wp:docPr").find(|d| d.attr("descr").is_some()) {
                    let mut alt = el("bc:alttext");
                    alt.children.push(Node::Text(d.attr("descr").unwrap_or("").to_string()));
                    out.children.push(Node::Element(alt));
                }
            }
            "wp:docPr" => {
                if let Some(descr) = e.attr("descr") {
                    let mut alt = el("bc:alttext");
                    alt.children.push(Node::Text(descr.to_string()));
                    out.children.push(Node::Element(alt));
                }
            }
            "w:tbl" => {
                let headers = e.elements("w:tr").filter(|tr| tr.at(&["w:trPr", "w:tblHeader"]).is_some()).count();
                // A page that begins with a row is marked before the row, with the first row before the table.
                out.children.extend(e.element("w:tr").and_then(|tr| tr.element(word_pages::PAGE)).map(print_page));
                let mut start = el("bc:htbs");
                start.children.push(Node::Text(format!("r:{headers}:0:b:n:a")));
                out.children.push(Node::Element(start));
                self.apply_children(e, out);
                out.children.push(Node::Element(el("bc:htbe")));
                if self.opt.defer_footnotes {
                    for tr in e.elements("w:tr") {
                        for tc in tr.elements("w:tc") {
                            for p in tc.elements("w:p") {
                                self.deferred_footnotes(p, out);
                            }
                        }
                    }
                }
            }
            "w:tr" => {
                if k > 0 && siblings[..k].iter().any(|s| s.name == "w:tr") {
                    out.children.extend(e.element(word_pages::PAGE).map(print_page));
                    out.children.push(Node::Element(el("bc:newline")));
                }
                self.apply_children(e, out);
            }
            "w:tc" => {
                if k > 0 && siblings[..k].iter().any(|s| s.name == "w:tc") {
                    out.children.push(Node::Element(el("bc:tab")));
                }
                let outer = self.in_cell.replace(true);
                self.apply_children(e, out);
                self.in_cell.set(outer);
            }
            "o:OLEObject" if is_equation(e) => {
                let alt = siblings.iter().find(|s| s.name == "v:shape").and_then(|s| s.attr("alt")).filter(|a| !a.trim().is_empty());
                // The equations that can be read were taken out before (`take_equations`). This one gives its shape's alt
                // text, else the message.
                out.children.push(Node::Text(alt.unwrap_or(crate::doc_import::EQUATION_MISSING).to_string()));
            }
            "w:checkBox" => {
                let mut cb = el("bc:checkbox");
                let checked = e.element("w:checked").is_some() || e.element("w:default").and_then(|d| d.attr("w:val")) == Some("1");
                cb.children.push(Node::Text(if checked { "(*)" } else { "( )" }.to_string()));
                out.children.push(Node::Element(cb));
            }
            "w:sectPr" | "w:pPr" | "w:rPr" | "w:tblPr" | "w:tblGrid" | "w:trPr" | "w:tcPr" | "w:proofErr" | "w:lastRenderedPageBreak" => {}
            _ => self.apply_children(e, out),
        }
    }

    fn simple_hardpage(&self, out: &mut Element) {
        if self.opt.hard_pages {
            out.children.push(Node::Element(el("bc:hardpage")));
        }
        if self.opt.print_pages == PrintPages::Scanned {
            out.children.push(Node::Element(el("bc:scannedpagebreak")));
        }
    }

    /// The footnotes a paragraph refers to, after it.
    fn deferred_footnotes(&self, p: &Element, out: &mut Element) {
        // The runs of the paragraph itself and those in a link, an insertion or the like.
        let runs = p.element_children().flat_map(|c| if c.name == "w:r" { vec![c] } else { c.elements("w:r").collect() });
        for reference in runs.flat_map(|r| r.elements("w:footnoteReference")) {
            let mut note = el("bc:note");
            self.note("w:footnote", reference.attr("w:id").unwrap_or(""), &mut note);
            out.children.push(Node::Element(note));
        }
    }

    /// The section properties of a paragraph: its own, the next paragraph's that holds them, or the body's.
    fn section<'b>(&self, p: &'b Element, siblings: &[&'b Element], k: usize) -> Option<&'b Element> {
        if let Some(s) = p.at(&["w:pPr", "w:sectPr"]) {
            return Some(s);
        }
        for s in &siblings[k + 1..] {
            if let Some(sect) = s.at(&["w:pPr", "w:sectPr"]) {
                return Some(sect);
            }
        }
        siblings[k + 1..].iter().find(|s| s.name == "w:sectPr").copied()
    }

    /// The stylesheet's sectPr rule: a hard page between sections, and the header and footer of the section.
    fn section_start(&self, sect: Option<&Element>, page_break: bool, out: &mut Element) {
        let break_type = sect.and_then(|s| s.element("w:type")).and_then(|t| t.attr("w:val"));
        if page_break && break_type != Some("continuous") && self.opt.hard_pages {
            let mut hp = el("bc:hardpage");
            if let Some(t) = break_type {
                hp = with_attr(hp, "type", t);
            }
            out.children.push(Node::Element(hp));
        }
        let Some(sect) = sect else { return };
        for (reference, root, open, close) in [("w:headerReference", "w:hdr", "bc:tls", "bc:tle"), ("w:footerReference", "w:ftr", "bc:rfs", "bc:rfe")] {
            let Some(id) = sect.element(reference).and_then(|h| h.attr("r:id")) else { continue };
            let part = self.pkg.rel_part(id);
            let runs: Vec<String> = part
                .as_ref()
                .filter(|p| p.name == root)
                .map(|p| p.elements("w:p").flat_map(|p| p.elements("w:r")).filter(|r| r.element_children().next().is_some()).map(|r| r.elements("w:t").map(|t| t.text()).collect::<String>()).collect())
                .unwrap_or_default();
            if page_break || !runs.is_empty() {
                out.children.push(Node::Element(el(open)));
                for r in runs {
                    out.children.push(Node::Text(r));
                }
                out.children.push(Node::Element(el(close)));
            }
        }
    }

    /// The stylesheet's w:p rule.
    fn paragraph(&self, p: &Element, siblings: &[&Element], k: usize, out: &mut Element) {
        let first = k == 0;
        let previous_sect = k > 0 && siblings[k - 1].at(&["w:pPr", "w:sectPr"]).is_some();
        if first || previous_sect {
            let page_break = siblings[..k].iter().any(|s| s.name == "w:p");
            self.section_start(self.section(p, siblings, k), page_break, out);
        } else if starts_with_page_break(p) {
            self.simple_hardpage(out);
        }
        let outer = self.leading.replace(true);
        // A page that begins with the paragraph.
        if let Some(page) = p.element(word_pages::PAGE) {
            out.children.push(print_page(page));
        }
        self.paragraph_text(p, siblings, k, out);
        self.leading.set(outer);
    }

    /// The paragraph after its page break: a p element, or its content alone in a table's cell.
    fn paragraph_text(&self, p: &Element, siblings: &[&Element], k: usize, out: &mut Element) {
        self.leader.set(p.at(&["w:pPr", "w:tabs"]).is_some_and(|tabs| tabs.elements("w:tab").any(|t| t.attr("w:val") == Some("right") && t.attr("w:leader") == Some("dot"))));
        let has_text = p.elements("w:r").any(|r| r.element("w:t").is_some())
            || p.element_children().any(|c| c.elements("w:r").any(|r| r.element("w:t").is_some()))
            || p.element("w:smartTag").is_some()
            || Self::has_equation(p);
        if self.in_cell.get() {
            // A cell's paragraphs have no style: a line code stands between them. BrailleCraft's own addition: the
            // number of a list item stays.
            if siblings[..k].iter().any(|s| s.name == "w:p") && p.element("w:r").is_some() {
                out.children.push(Node::Element(el("bc:l")));
            }
            if has_text {
                self.list_number(p, out);
            }
            self.apply_children(p, out);
            return;
        }
        if has_text {
            let mut pe = el("p");
            if let Some(jc) = p.at(&["w:pPr", "w:jc"]).and_then(|j| j.attr("w:val")) {
                pe = with_attr(pe, "jc", jc);
            }
            if let Some(class) = p.at(&["w:pPr", "w:pStyle"]).and_then(|s| s.attr("w:val")) {
                pe = with_attr(pe, "class", class);
            }
            if self.num_id(p).is_some_and(|id| id != "0") {
                pe = with_attr(pe, "item", "1");
            }
            self.list_number(p, &mut pe);
            self.apply_children(p, &mut pe);
            out.children.push(Node::Element(pe));
            if self.opt.defer_footnotes {
                self.deferred_footnotes(p, out);
            }
        } else if p.element("w:sectPr").is_some() {
        } else if Self::has_equation(p) || p.elements("w:r").any(|r| r.at(&["w:pict", "v:shape", "v:textbox"]).is_some() || r.at(&["mc:AlternateContent", "mc:Fallback", "w:pict", "v:shape", "v:textbox"]).is_some() || r.element("w:drawing").is_some()) {
            if Self::has_equation(p) {
                let mut pe = el("p");
                self.apply_children(p, &mut pe);
                out.children.push(Node::Element(pe));
            } else {
                self.apply_children(p, out);
            }
        } else if self.opt.skipped_lines {
            out.children.push(Node::Element(el("br")));
        }
    }

    fn num_pr<'b>(&'b self, p: &'b Element) -> Option<&'b Element> {
        if let Some(n) = p.at(&["w:pPr", "w:numPr"]) {
            return Some(n);
        }
        let style = p.at(&["w:pPr", "w:pStyle"])?.attr("w:val")?;
        self.pkg.style_num_pr(style, 0)
    }

    /// The number of a list item, as the bc:num element the tag processor counts.
    fn list_number(&self, p: &Element, out: &mut Element) {
        if let Some(num) = self.num_pr(p) {
            let ilvl = num.element("w:ilvl").and_then(|l| l.attr("w:val")).unwrap_or("0");
            let numid = self.num_id(p).unwrap_or_default();
            let n = with_attr(with_attr(with_attr(el("bc:num"), "id", &numid), "lvl", ilvl), "class", "word");
            out.children.push(Node::Element(n));
        }
    }

    fn num_id(&self, p: &Element) -> Option<String> {
        self.num_pr(p)?.element("w:numId")?.attr("w:val").map(str::to_string)
    }

    /// The stylesheet's w:r rule: a text box as a box, else a text element with the run's class, language, font
    /// and attributes.
    fn run(&self, r: &Element, out: &mut Element) {
        let boxes = [r.at(&["w:pict", "v:shape", "v:textbox", "w:txbxContent"]), r.at(&["mc:AlternateContent", "mc:Fallback", "w:pict", "v:shape", "v:textbox", "w:txbxContent"])];
        let mut any_box = false;
        for content in boxes.into_iter().flatten() {
            any_box = true;
            let mut b = el("box");
            let cell = self.in_cell.replace(false);
            self.apply_children(content, &mut b);
            self.in_cell.set(cell);
            out.children.push(Node::Element(b));
        }
        if any_box {
            return;
        }
        let mut text = el("text");
        if let Some(t) = r.element("w:t") {
            for (n, v) in &t.attrs {
                text.attrs.push((n.clone(), v.clone()));
            }
        }
        if let Some(class) = r.at(&["w:rPr", "w:rStyle"]).and_then(|s| s.attr("w:val")).filter(|_| !self.toc_link.get()) {
            text = with_attr(text, "class", class);
        }
        if !self.opt.ignore_lang {
            if let Some(lang) = r.at(&["w:rPr", "w:lang"]) {
                if let Some(v) = lang.attr("w:val").or_else(|| lang.attr("w:bidi")) {
                    text = with_attr(text, "lng", v);
                }
            }
        }
        if let Some(f) = r.at(&["w:rPr", "w:rFonts"]).and_then(|f| f.attr("w:ascii")) {
            text = with_attr(text, "font", f);
        }
        self.add_attributes(&mut text, r);
        self.apply_children(r, &mut text);
        out.children.push(Node::Element(text));
    }

    /// The attribset and attribreset attributes: the attributes the run or style turns on and off.
    fn add_attributes(&self, target: &mut Element, e: &Element) {
        let pr = e.element("w:rPr");
        let b = pr.and_then(|p| p.element("w:b"));
        let i = pr.and_then(|p| p.element("w:i"));
        let u = pr.and_then(|p| p.element("w:u"));
        let vertical = pr.and_then(|p| p.element("w:vertAlign")).and_then(|v| v.attr("w:val"));
        let mut set = String::new();
        if !self.opt.ignore_bold && enabled(b) {
            set.push('b');
        }
        if !self.opt.ignore_italics && enabled(i) {
            set.push('i');
        }
        if !self.opt.ignore_underline && enabled(u) {
            set.push('u');
        }
        if vertical == Some("superscript") {
            set.push('S');
        }
        if vertical == Some("subscript") {
            set.push('s');
        }
        // Each typeform is turned on or off by every run (a placeholder with no mapping gives off).
        let typeform = |i: usize| has_typeform(&self.typeforms[i], pr);
        if !self.opt.ignore_typeforms {
            set.extend((0..6).filter(|i| typeform(*i)).map(|i| TYPEFORM_LETTERS[i]));
        }
        if !set.is_empty() {
            target.attrs.push(("attribset".into(), set));
        }
        let mut reset = String::new();
        if !self.opt.ignore_bold && disabled(b) {
            reset.push('b');
        }
        if !self.opt.ignore_italics && disabled(i) {
            reset.push('i');
        }
        if !self.opt.ignore_underline && disabled(u) {
            reset.push('u');
        }
        if vertical.is_some_and(|v| v != "superscript") {
            reset.push('S');
        }
        if vertical.is_some_and(|v| v != "subscript") {
            reset.push('s');
        }
        if !self.opt.ignore_typeforms {
            reset.extend((0..6).filter(|i| !typeform(*i)).map(|i| TYPEFORM_LETTERS[i]));
        }
        if !reset.is_empty() {
            target.attrs.push(("attribreset".into(), reset));
        }
    }
}

/// The page-break fix (spec 28 14a): a paragraph whose first element holds only a page break has the break moved
/// before it; a RefPageNumber paragraph between two paragraphs of one List class is folded into the one before.
fn fix_page_breaks(e: &mut Element) {
    let mut k = 0;
    while k < e.children.len() {
        let is_p = matches!(&e.children[k], Node::Element(c) if c.name == "p");
        if !is_p {
            if let Node::Element(c) = &mut e.children[k] {
                fix_page_breaks(c);
            }
            k += 1;
            continue;
        }
        let Node::Element(p) = &e.children[k] else { unreachable!() };
        let first_child_pagebreak = p.element_children().next().filter(|f| {
            let inner: Vec<&Element> = f.element_children().collect();
            inner.len() == 1 && inner[0].name == "bc:pagebreak"
        });
        if let Some(first) = first_child_pagebreak {
            let pb = first.element_children().next().cloned().unwrap_or_default();
            let Node::Element(p) = &mut e.children[k] else { unreachable!() };
            let at = p.children.iter().position(|c| matches!(c, Node::Element(_))).unwrap_or(0);
            p.children.remove(at);
            e.children.insert(k, Node::Element(pb));
            k += 2;
            continue;
        }
        let class = p.attr("class").map(str::to_string);
        if class.as_deref() == Some("RefPageNumber") && k > 0 && k + 1 < e.children.len() {
            let prev_class = match &e.children[k - 1] {
                Node::Element(c) if c.name == "p" => c.attr("class").map(str::to_string),
                _ => None,
            };
            let next_class = match &e.children[k + 1] {
                Node::Element(c) if c.name == "p" => c.attr("class").map(str::to_string),
                _ => None,
            };
            if prev_class.as_deref().is_some_and(|c| c.starts_with("List")) && next_class == prev_class {
                let Node::Element(p) = &e.children[k] else { unreachable!() };
                let first = p.element_children().next().cloned();
                if let Some(mut first) = first {
                    first.attrs.retain(|(n, _)| n != "class");
                    first.attrs.push(("class".into(), "RefPageNumberEmbed".into()));
                    if let Node::Element(prev) = &mut e.children[k - 1] {
                        prev.children.push(Node::Element(first));
                    }
                }
                e.children.remove(k);
                continue;
            }
        }
        k += 1;
    }
}

// ------------------------------------------------------------------ combineruns

/// The attribute bits of a run (spec 28 section 12): bold 8, italic 0x10, underline 0x20, superscript 0x40,
/// subscript 0x80, the typeforms 0x100 to 0x1000 and script 0x2000; computer braille 4, braille 1 and 2.
fn attribute_bits(letters: &str) -> u32 {
    letters
        .chars()
        .map(|c| match c {
            'b' => 0x08,
            'i' => 0x10,
            'u' => 0x20,
            'S' => 0x40,
            's' => 0x80,
            'c' => 0x2000,
            '1' => 0x100,
            '2' => 0x200,
            '3' => 0x400,
            '4' => 0x800,
            '5' => 0x1000,
            _ => 0,
        })
        .fold(0, |a, b| a | b)
}

/// The code instructions written when attribute bits turn on and off, in their orders.
fn attribute_codes(from: u32, to: u32, braille_fonts: bool, out: &mut Vec<Node>) {
    let off = from & !to;
    let on = to & !from;
    let closers: [(u32, &str); 13] = [
        (0x20, "$fte~u`"),
        (0x10, "$fte~i`"),
        (0x08, "$fte~b`"),
        (0x40, "$pe`"),
        (0x80, "$be`"),
        (0x2000, "$fte~s`"),
        (0x100, "$fte~1`"),
        (0x200, "$fte~2`"),
        (0x400, "$fte~3`"),
        (0x800, "$fte~4`"),
        (0x1000, "$fte~5`"),
        (0x02, "$compress`$ee~brlinline-fr`"),
        (0x04, "$ee~compinline`"),
    ];
    for (bit, code) in closers {
        if off & bit != 0 && (bit > 0x04 || braille_fonts || bit == 0x04) {
            out.push(Node::Pi(code.to_string()));
        }
    }
    if off & 0x01 != 0 && off & 0x02 == 0 && braille_fonts {
        out.push(Node::Pi("$compress`$ee~brlinline`".to_string()));
    }
    let openers: [(u32, &str); 13] = [
        (0x04, "$es~compinline`"),
        (0x02, "$es~brlinline-fr`$as-is`"),
        (0x1000, "$fts~5`"),
        (0x800, "$fts~4`"),
        (0x400, "$fts~3`"),
        (0x200, "$fts~2`"),
        (0x100, "$fts~1`"),
        (0x2000, "$fts~s`"),
        (0x80, "$bs`"),
        (0x40, "$ps`"),
        (0x08, "$fts~b`"),
        (0x10, "$fts~i`"),
        (0x20, "$fts~u`"),
    ];
    if on & 0x01 != 0 && on & 0x02 == 0 && braille_fonts {
        out.push(Node::Pi("$es~brlinline`$as-is`".to_string()));
    }
    for (bit, code) in openers {
        if on & bit != 0 && (bit > 0x04 || braille_fonts || bit == 0x04) {
            out.push(Node::Pi(code.to_string()));
        }
    }
}

/// What a style turns on and off (attribute bits), by its id.
type StyleBits = HashMap<String, (u32, u32)>;

/// The run combining step (spec 28 section 12): in each paragraph the runs' attribute bits are followed (the
/// paragraph style's, then the run's character style's, then the run's own set and reset letters, and the font: Courier
/// gives computer braille when that setting is on, a braille font braille), the codes for the changes are written as code
/// instructions, and adjacent runs of the same character style and language are joined, the codes inside them, so that
/// they nest in the style's codes. Then the body's children stand under the root.
fn combine_runs(doc: &mut Element, pkg: &Package, opt: &Options) {
    let own: StyleBits = doc
        .element("head")
        .and_then(|h| h.element("styles"))
        .map(|s| s.elements("style").map(|st| (st.attr("id").unwrap_or("").to_string(), run_bits(st, opt))).collect())
        .unwrap_or_default();
    // A character style has what the styles it is based on have, too. (The original takes each style alone.)
    let mut styles = own.clone();
    for (id, bits) in styles.iter_mut() {
        let mut base = pkg.style(id).filter(|s| s.attr("w:type") == Some("character"));
        for _ in 0..20 {
            let Some(name) = base.and_then(|s| s.element("w:basedOn")).and_then(|b| b.attr("w:val")) else { break };
            let (on, off) = own.get(name).copied().unwrap_or_default();
            *bits = (bits.0 | (on & !bits.1), bits.1 | (off & !bits.0));
            base = pkg.style(name);
        }
    }
    let body = doc.children.iter_mut().find_map(|c| match c {
        Node::Element(e) if e.name == "body" => Some(e),
        _ => None,
    });
    let Some(body) = body else { return };
    combine_in(body, 0, &styles, opt);
    let children = std::mem::take(&mut body.children);
    let name = body.name.clone();
    doc.children = children;
    doc.name = name;
}

/// The bits a run or a style turns on and off: its set and reset letters, and its font's. What it sets wins over what it
/// resets; a font of its own turns off what another font gave.
fn run_bits(e: &Element, opt: &Options) -> (u32, u32) {
    let font = e.attr("font").unwrap_or("");
    let on = attribute_bits(e.attr("attribset").unwrap_or("")) | font_bits(font, opt);
    let off = attribute_bits(e.attr("attribreset").unwrap_or("")) | if font.is_empty() { 0 } else { 0x07 };
    (on, off & !on)
}

fn font_bits(font: &str, opt: &Options) -> u32 {
    let f = font.to_lowercase();
    let mut bits = 0;
    if opt.cbc && f.contains("courier") {
        bits |= 0x04;
    }
    if opt.braille_fonts && f.contains("braille") {
        // The French faces ("Braille Français", "SimBraille Français", and BrailleCraft's own) hold French braille.
        let french = ["braille fran", "braillecraft french", "braillecraft sim french"].iter().any(|n| f.contains(n));
        bits |= if french { 0x02 } else { 0x01 };
    }
    if !font.is_empty() && !opt.ignore_typeforms {
        for (mapping, letter) in opt.typeforms.iter().zip(TYPEFORM_LETTERS) {
            let on = match mapping.split_once(':') {
                Some(("font", face)) => !face.trim().is_empty() && f == face.trim().to_lowercase(),
                Some(("fontContains", part)) => !part.trim().is_empty() && f.contains(&part.trim().to_lowercase()),
                _ => false,
            };
            if on {
                bits |= attribute_bits(letter.encode_utf8(&mut [0; 4]));
            }
        }
    }
    bits
}

fn combine_in(e: &mut Element, inherited: u32, styles: &StyleBits, opt: &Options) {
    let with_style = |bits: u32, class: Option<&str>| {
        let (on, off) = class.and_then(|c| styles.get(c)).copied().unwrap_or_default();
        (bits & !off) | on
    };
    let flags = if e.name == "p" { with_style(inherited, e.attr("class")) } else { inherited };
    let mut out: Vec<Node> = Vec::with_capacity(e.children.len());
    // The codes follow the attribute state from the enclosing element's state: a paragraph whose style is bold
    // starts its first run with the bold code.
    let mut current = inherited;
    let mut last: (Option<String>, Option<String>) = (None, None);
    for child in std::mem::take(&mut e.children) {
        match child {
            Node::Element(mut run) if run.name == "text" => {
                let (on, off) = run_bits(&run, opt);
                let bits = (with_style(flags, run.attr("class")) & !off) | on;
                run.attrs.retain(|(n, _)| n != "attribset" && n != "attribreset" && n != "font");
                let kind = (run.attr("class").map(str::to_string), run.attr("lng").map(str::to_string));
                // A run of tabs only changes nothing.
                let tabs_only = !run.children.is_empty() && run.children.iter().all(|c| matches!(c, Node::Element(t) if t.name == "bc:tab"));
                // Emphasis goes on over a change of language alone (the original ends it and starts it again).
                if !tabs_only && (kind.0 != last.0 || (kind != last && kind.0.is_some())) {
                    close_codes(&mut out, &mut current, inherited, opt);
                }
                let mut codes = Vec::new();
                if !tabs_only {
                    attribute_codes(current, bits, opt.braille_fonts, &mut codes);
                    current = bits;
                }
                match out.last_mut() {
                    Some(Node::Element(prev)) if prev.name == "text" && (tabs_only || kind == last) => {
                        prev.children.append(&mut codes);
                        prev.children.append(&mut run.children);
                    }
                    _ => {
                        codes.append(&mut run.children);
                        run.children = codes;
                        last = kind;
                        out.push(Node::Element(run));
                    }
                }
            }
            Node::Element(mut other) => {
                // The emphasis of a link's words ends inside the link.
                if other.name == "bc:hyperlink-byte" && matches!(out.last(), Some(Node::Element(e)) if e.name == "text") {
                    close_codes(&mut out, &mut current, inherited, opt);
                }
                combine_in(&mut other, flags, styles, opt);
                out.push(Node::Element(other));
            }
            other => out.push(other),
        }
    }
    close_codes(&mut out, &mut current, inherited, opt);
    e.children = out;
}

/// Ends the attributes that are on beside the enclosing element's: inside the run written last when it stands last.
fn close_codes(out: &mut Vec<Node>, current: &mut u32, inherited: u32, opt: &Options) {
    let mut codes = Vec::new();
    attribute_codes(*current, inherited, opt.braille_fonts, &mut codes);
    *current = inherited;
    match out.last_mut() {
        Some(Node::Element(prev)) if prev.name == "text" => prev.children.append(&mut codes),
        _ => out.append(&mut codes),
    }
}

// ------------------------------------------------------------------ the output text

pub(crate) fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

/// The tree as the text the tag processor scans: start and end tags with their attributes, the text with its
/// three markup characters as entities, and the code instructions as processing instructions.
pub fn serialize(e: &Element, out: &mut String) {
    out.push('<');
    out.push_str(&e.name);
    for (n, v) in &e.attrs {
        out.push(' ');
        out.push_str(n);
        out.push_str("=\"");
        escape(v, out);
        out.push('"');
    }
    if e.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for c in &e.children {
        match c {
            Node::Text(t) => escape(t, out),
            Node::Element(child) => serialize(child, out),
            Node::Pi(text) => {
                out.push_str("<?bc ");
                out.push_str(text);
                out.push_str("?>");
            }
        }
    }
    out.push_str("</");
    out.push_str(&e.name);
    out.push('>');
}

// ------------------------------------------------------------------ the style map

/// One entry of the style map (spec 28 6b and the text form's reader): what it matches (the element, or any; the
/// class, the Word style name) and what it gives.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MapEntry {
    pub element: String,
    pub class: String,
    pub style: String,
    pub code_start: String,
    pub code_end: String,
    pub continue_class: String,
    pub note_style: String,
    pub append: String,
    pub level: i64,
    pub despace: bool,
    pub no_center: bool,
    /// The entry's aggregation field: 0, so that each paragraph stays one, unless the AggregationStyle key gives the
    /// paragraph entry's value (None 0, SingleLevel 1, MultiLevel 2, Paragraphs 3); at the block's end a 0 with a
    /// forward or backward flag becomes 1 (level below 1) or 2. The XML form sets 2 for aggregate. The scrub rules are
    /// written by this value.
    pub aggregate: i64,
    /// The text form's AggregateForward and AggregateBackward flags (the paragraph entry only).
    pub forward: bool,
    pub backward: bool,
    /// 2 when the element's content is skipped (no style, no codes).
    pub mode: u8,
}

/// The style map: its entries in order, first match wins.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StyleMap {
    pub entries: Vec<MapEntry>,
    /// Read from the XML form (docProps/custom.xml), whose loader also writes the closing run-lea rule; the text
    /// form's loader does not.
    pub xml_form: bool,
}

pub(crate) fn boolean(value: &str, default: bool) -> bool {
    match value.trim().to_lowercase().as_str() {
        "true" | "yes" | "1" => true,
        "false" | "no" | "0" => false,
        _ => default,
    }
}

/// The scrub rules of a continued style (spec 28 6b): its end followed by its tmp: start becomes a paragraph and a
/// runover code, tmp: end and tmp: start a line and a runover code, with the aggregate rule also tmp: end and the
/// plain start a paragraph code; then the tmp: forms become the style's own codes.
fn continue_rules(out: &mut String, s: &str, aggregate: bool) {
    const O: char = '\x1c';
    const C: char = '\x1f';
    out.push_str(&format!("{O}ee|~{s}{C}{O}es|~tmp:{s}{C}~{O}p{C}{O}run{C}~\n"));
    out.push_str(&format!("{O}ee|~tmp:{s}{C}{O}es|~tmp:{s}{C}~{O}l{C}{O}run{C}~\n"));
    if aggregate {
        out.push_str(&format!("{O}ee|~tmp:{s}{C}{O}es|~{s}{C}~{O}p{C}~\n"));
    }
    out.push_str(&format!("{O}es|~tmp:{s}{C}~{O}es|~{s}{C}~\n"));
    out.push_str(&format!("{O}ee|~tmp:{s}{C}~{O}ee|~{s}{C}~\n"));
}

impl StyleMap {
    /// The text form of the shipped style map files: blocks "BuiltIn", "User" or "AltText" with a quoted name and
    /// { Key = Value } lines, read: each block gives two entries, one for the paragraph
    /// element and one for any element; MappedName takes a trailing dot; MappedNameInNote, Level, IgnoreCentering,
    /// AggregateForward, AggregateBackward, AggregationStyle and IgnoreContents = Always are kept; Category,
    /// Ignore, IgnoreEmphases, DisableInToc and IgnoreSuperscript are read and not kept. The two alt text entries
    /// come first with the style "note.".
    pub fn from_text(text: &str) -> Result<StyleMap, String> {
        let mut map = StyleMap::default();
        // The reader's own first two entries: the alt text element with the styles "note." and
        // "note"; an AltText block changes these two instead of adding entries.
        for style in ["note.", "note"] {
            map.entries.push(MapEntry { element: "bc:alttext".into(), style: style.into(), despace: style.ends_with('.'), ..MapEntry::default() });
        }
        let mut lines = text.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty()).peekable();
        while let Some(line) = lines.next() {
            // An AltText block has no name.
            let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
            if !matches!(kind, "BuiltIn" | "User" | "AltText") {
                return Err(format!("style map: unknown block {kind}"));
            }
            let name = rest.trim().trim_matches('"').to_string();
            let mut p = MapEntry { element: "p".into(), class: name.clone(), ..MapEntry::default() };
            let mut any = MapEntry { class: name.clone(), ..MapEntry::default() };
            if kind == "AltText" {
                // The block's keys go to the two alt text entries already in the list.
                p = map.entries[0].clone();
                any = map.entries[1].clone();
            }
            match lines.next() {
                Some("{") => {}
                other => return Err(format!("style map: {{ expected after {name}, found {other:?}")),
            }
            loop {
                let Some(l) = lines.next() else { return Err("style map: block not closed".into()) };
                if l == "}" {
                    break;
                }
                let Some((key, value)) = l.split_once('=') else { return Err(format!("style map: {l}")) };
                let value = value.trim().trim_matches('"').to_string();
                match key.trim() {
                    // The paragraph entry's style takes a trailing dot when it has none (an empty name becomes
                    // "."); the any-element entry keeps the name as written (the key parser, its first key).
                    "MappedName" => {
                        any.style = value.clone();
                        let mut s = value;
                        if !s.ends_with('.') {
                            s.push('.');
                        }
                        p.style = s;
                    }
                    "MappedNameInNote" => {
                        p.note_style = value.clone();
                        any.note_style = value;
                    }
                    "Level" => {
                        let n = value.parse::<i64>().unwrap_or(0);
                        p.level = n;
                        any.level = n;
                    }
                    "AggregateForward" => p.forward = value != "Never",
                    "AggregateBackward" => p.backward = value != "Never",
                    "IgnoreCentering" => p.no_center = boolean(&value, false),
                    "IgnoreContents" => {
                        if value == "Always" {
                            p.mode = 2;
                            any.mode = 2;
                        }
                    }
                    "AggregationStyle" => p.aggregate = ["None", "SingleLevel", "MultiLevel", "Paragraphs"].iter().position(|v| *v == value).unwrap_or(0) as i64,
                    "Category" | "Ignore" | "IgnoreEmphases" | "DisableInToc" | "IgnoreSuperscript" => {}
                    other => return Err(format!("style map: unknown key {other}")),
                }
            }
            if (p.forward || p.backward) && p.aggregate == 0 {
                p.aggregate = if p.level < 1 { 1 } else { 2 };
            }
            for e in [&mut p, &mut any] {
                e.despace = e.style.ends_with('.');
            }
            // A FootnoteText or EndnoteText block's paragraph entry takes the any-element entry's style.
            if p.class == "FootnoteText" || p.class == "EndnoteText" {
                p.style = any.style.clone();
            }
            if kind == "AltText" {
                map.entries[0] = p;
                map.entries[1] = any;
            } else {
                map.entries.push(p);
                map.entries.push(any);
            }
        }
        // The loader's own five entries after the blocks (the names read from the loader's machine code): the
        // box, paragraph, note, body and text elements; the paragraph one takes the style of the "Body Text" block
        // when there is one, else "para.", so an unmapped paragraph is still a paragraph; body and text have no
        // style, so those tags write nothing.
        let body_text = map.entries.iter().find(|e| e.class == "Body Text").map(|e| e.style.clone()).unwrap_or_else(|| "para.".into());
        for (element, style) in [("box", "box".to_string()), ("p", body_text), ("note", "note.".into()), ("body", String::new()), ("text", String::new())] {
            map.entries.push(MapEntry { element: element.into(), despace: style.ends_with('.'), style, ..MapEntry::default() });
        }
        Ok(map)
    }

    /// The XML form a document may carry in docProps/custom.xml (spec 28 6b): each child of the root is an entry
    /// with the attributes element (or name), class, style, code_start, code_end, continue, notestyle, level,
    /// despace, append, aggregate and center.
    pub fn from_xml(root: &Element) -> StyleMap {
        let mut map = StyleMap { xml_form: true, ..StyleMap::default() };
        for c in root.element_children() {
            let a = |n: &str| c.attr(n).unwrap_or("").to_string();
            let style = a("style");
            let despace = style.ends_with('.') || boolean(c.attr("despace").unwrap_or(""), false);
            map.entries.push(MapEntry {
                element: if c.attr("element").is_some() { a("element") } else { a("name") },
                class: a("class"),
                code_start: a("code_start"),
                code_end: a("code_end"),
                continue_class: a("continue"),
                note_style: a("notestyle"),
                append: a("append"),
                level: c.attr("level").and_then(|l| l.trim().parse().ok()).unwrap_or(0),
                despace,
                no_center: !boolean(c.attr("center").unwrap_or(""), true),
                aggregate: if boolean(c.attr("aggregate").unwrap_or(""), false) { 2 } else { 0 },
                style,
                ..MapEntry::default()
            });
        }
        map
    }

    /// The scrub rules the map leaves for the step after the tag processor (spec 28 6b): for an aggregated style,
    /// its end followed by its start becomes a line code; for a continued style the tmp: forms become paragraph and
    /// runover codes; and a [run] before [lea] is dropped.
    pub fn scrub_rules(&self) -> String {
        const O: char = '\x1c';
        const C: char = '\x1f';
        let mut out = String::new();
        for e in &self.entries {
            let s = &e.style;
            if !e.continue_class.is_empty() {
                // The XML form: aggregate gives the line code rule, continue the tmp: rules.
                let aggregate_rule = e.aggregate == 2;
                if aggregate_rule {
                    out.push_str(&format!("{O}ee|~{s}{C}{O}es|~{s}{C}~{O}l{C}~\n"));
                }
                continue_rules(&mut out, s, aggregate_rule);
            } else {
                match e.aggregate {
                    // The text form: the end followed by the start of the style becomes a line code,
                    // unless the block aggregates forward only, which gives the continue rules (the tmp: form).
                    1 | 2 => {
                        if !e.forward || e.backward {
                            out.push_str(&format!("{O}ee|~{s}{C}{O}es|~{s}{C}~{O}l{C}~\n"));
                        } else {
                            // Forward-only aggregation (no shipped map sets it): the loader formats
                            // "[ee~S][es~S][hlN]" (aggregate 2) or "[ee~S][es~S][l]" (aggregate 1) and makes the
                            // match and the replacement from that same text (spec A15.7), so the rule writes back
                            // the three codes it matched and changes nothing.
                            let last = if e.aggregate == 2 { format!("hl{}", e.level) } else { "l".to_string() };
                            let codes = format!("{O}ee|~{s}{C}{O}es|~{s}{C}{O}{last}{C}");
                            out.push_str(&format!("{codes}~{codes}~\n"));
                        }
                    }
                    // Paragraphs: the end followed by the start becomes a
                    // paragraph code.
                    3 => out.push_str(&format!("{O}ee|~{s}{C}{O}es|~{s}{C}~{O}p{C}~\n")),
                    _ => {}
                }
            }
            // Contents ignored (mode 2): the style's start enters the dropping state until its end.
            if e.mode == 2 {
                out.push_str(&format!("{O}es|~{s}{C}~{O}es|~{s}{C}~1~-1~\n"));
                out.push_str(&format!("{O}ee|~{s}{C}~{O}ee|~{s}{C}~-1~1~\n"));
            }
        }
        if self.xml_form {
            out.push_str(&format!("{O}run{C}{O}lea{C}~{O}lea{C}~\n"));
        }
        out
    }

    /// Whether an entry continues itself: the XML form's continue attribute (the text form never sets it, spec 28
    /// 6c; the entry constructor clears it and no key writes it).
    fn continues(e: &MapEntry) -> bool {
        !e.continue_class.is_empty()
    }
}

// ------------------------------------------------------------------ numbering

/// The numbering of the document (word/numbering.xml), for the list numbers the bc:num elements ask for (spec 28
/// 8a): each num's abstract definition, its levels' formats and texts, and the counters as the numbers are given.
pub struct Numbering {
    nums: Vec<Num>,
    abstracts: Vec<(String, Vec<Level>)>,
    /// The counters of each abstract definition: the lists that share one go on counting.
    counters: HashMap<String, [Option<i64>; 9]>,
}

/// A list: its abstract definition, and the levels and starts it has of its own (w:lvlOverride). A start of its own
/// counts once, at the list's first number of that level.
struct Num {
    id: String,
    definition: String,
    levels: Vec<Level>,
    starts: [Option<i64>; 9],
}

#[derive(Debug, Clone, Default)]
struct Level {
    ilvl: usize,
    start: i64,
    fmt: String,
    text: String,
    /// The level (from 1) whose numbers start this one again (w:lvlRestart); 0 none.
    restart: Option<usize>,
}

impl Level {
    fn read(l: &Element) -> Level {
        let value = |name: &str| l.element(name).and_then(|s| s.attr("w:val"));
        Level {
            ilvl: l.attr("w:ilvl").and_then(|v| v.parse().ok()).unwrap_or(0),
            start: value("w:start").and_then(|v| v.parse().ok()).unwrap_or(1),
            fmt: value("w:numFmt").unwrap_or("decimal").to_string(),
            text: value("w:lvlText").unwrap_or("").to_string(),
            restart: value("w:lvlRestart").and_then(|v| v.parse().ok()),
        }
    }
}

impl Numbering {
    pub fn new(numbering: Option<&Element>) -> Numbering {
        let mut n = Numbering { nums: Vec::new(), abstracts: Vec::new(), counters: HashMap::new() };
        let Some(root) = numbering else { return n };
        for a in root.elements("w:abstractNum") {
            // A definition with no levels names the list style that has them.
            let link = a.element("w:numStyleLink").and_then(|l| l.attr("w:val"));
            let styled = link.and_then(|name| root.elements("w:abstractNum").find(|b| b.element("w:styleLink").and_then(|l| l.attr("w:val")) == Some(name)));
            let levels = styled.unwrap_or(a).elements("w:lvl").map(Level::read).collect();
            n.abstracts.push((a.attr("w:abstractNumId").unwrap_or("").to_string(), levels));
        }
        for num in root.elements("w:num") {
            let mut starts = [None; 9];
            let mut levels = Vec::new();
            for o in num.elements("w:lvlOverride") {
                let ilvl: usize = o.attr("w:ilvl").and_then(|v| v.parse().ok()).unwrap_or(0);
                if let Some(s) = starts.get_mut(ilvl) {
                    *s = o.element("w:startOverride").and_then(|s| s.attr("w:val")).and_then(|v| v.parse().ok());
                }
                levels.extend(o.element("w:lvl").map(|l| Level { ilvl, ..Level::read(l) }));
            }
            n.nums.push(Num {
                id: num.attr("w:numId").unwrap_or("").to_string(),
                definition: num.element("w:abstractNumId").and_then(|a| a.attr("w:val")).unwrap_or("").to_string(),
                levels,
                starts,
            });
        }
        n
    }

    fn level(&self, num: &str, ilvl: usize) -> Option<&Level> {
        let num = self.nums.iter().find(|n| n.id == num)?;
        let of = |levels: &'_ [Level]| levels.iter().position(|l| l.ilvl == ilvl);
        if let Some(k) = of(&num.levels) {
            return num.levels.get(k);
        }
        let levels = &self.abstracts.iter().find(|(id, _)| *id == num.definition)?.1;
        of(levels).and_then(|k| levels.get(k))
    }

    /// The next number of list `num` at level `ilvl`, formatted; nothing when the list is not defined (list 0 is Word's
    /// way to say a paragraph has no number). Deeper levels start again.
    pub fn format(&mut self, num: &str, ilvl: usize) -> String {
        let ilvl = ilvl.min(8);
        let Some(level) = self.level(num, ilvl).cloned() else { return String::new() };
        let Some(at) = self.nums.iter().position(|n| n.id == num) else { return String::new() };
        let own_start = self.nums[at].starts[ilvl].take();
        let restarts: Vec<usize> = (ilvl + 1..9).filter(|&k| self.level(num, k).and_then(|l| l.restart).is_none_or(|r| ilvl < r)).collect();
        let values = self.counters.entry(self.nums[at].definition.clone()).or_default();
        values[ilvl] = Some(own_start.unwrap_or_else(|| values[ilvl].map_or(level.start, |v| v + 1)));
        for k in restarts {
            values[k] = None;
        }
        let values = *values;
        let mut out = String::new();
        let text: Vec<char> = level.text.chars().collect();
        let mut k = 0;
        while k < text.len() {
            if text[k] == '%' && k + 1 < text.len() && text[k + 1].is_ascii_digit() && text[k + 1] != '0' {
                let n = text[k + 1].to_digit(10).unwrap_or(1) as usize - 1;
                let shown = self.level(num, n);
                let value = values[n].or(shown.map(|l| l.start)).unwrap_or(1);
                out.push_str(&number_text(value, shown.map_or("decimal", |l| &l.fmt)));
                k += 2;
            } else {
                out.push(text[k]);
                k += 1;
            }
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out
    }
}

pub(crate) fn roman(mut n: i64) -> String {
    if n <= 0 {
        return format!("{n}");
    }
    let table = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut out = String::new();
    for (v, s) in table {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

// ------------------------------------------------------------------ the tag processor

const O: char = '\x1c';
const C: char = '\x1f';

struct Open {
    name: String,
    entry: Option<MapEntry>,
    mode: u8,
    style: String,
}

/// The tag processor's state (spec 28 6c).
struct Processor<'a> {
    map: &'a StyleMap,
    /// The Word package, for the style names a class is mapped through.
    pkg: Option<&'a Package>,
    numbering: Numbering,
    opt: &'a Options,
    out: String,
    stack: Vec<Open>,
    text_seen: bool,
    after_tag: bool,
    pending_newline: bool,
    pending_spaces: usize,
    note_mode: bool,
    scanned: bool,
    parity: i64,
    last_lng: String,
    last_font: String,
    level_written: bool,
    table_row: usize,
    table_col: usize,
    /// The counters of the OpenDocument list numbers (bc:num class="od"), by level.
    od_counts: Vec<i64>,
    /// The last tag's entry has despace (spec 28 6c: a space straight after such a tag is dropped).
    despace_tag: bool,
}

/// What the tag processor reads of an element: its name, its attributes, and whether it has content (children in
/// the tree).
struct TagView<'a> {
    name: &'a str,
    attrs: &'a [(String, String)],
    has_content: bool,
}

impl TagView<'_> {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

impl<'a> Processor<'a> {
    fn flush_pending(&mut self) {
        if self.pending_newline {
            self.out.push('\n');
            self.pending_newline = false;
        }
        for _ in 0..self.pending_spaces {
            self.out.push(' ');
        }
        self.pending_spaces = 0;
    }

    fn write(&mut self, text: &str) {
        self.flush_pending();
        self.out.push_str(text);
    }

    fn code(&mut self, name: &str) {
        self.write(&format!("{O}{name}{C}"));
    }

    /// The style in force on the innermost open element that has one.
    fn open_style(&self) -> Option<&str> {
        self.stack.iter().rev().find(|o| !o.style.is_empty()).map(|o| o.style.as_str())
    }

    fn text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\r' | '\n' => {
                    if self.text_seen && !self.after_tag {
                        self.pending_newline = true;
                    }
                }
                ' ' => {
                    let exact = self.open_style().is_some_and(|s| s.eq_ignore_ascii_case("exacttranslation"));
                    let drop = !self.text_seen || (self.after_tag && self.despace_tag);
                    if !drop || exact {
                        self.pending_spaces += 1;
                    }
                }
                c => {
                    self.flush_pending();
                    // Its own signs of markup are characters of the text, not tags: the codes script makes them so again.
                    match c {
                        '<' => self.out.push_str("&lt;"),
                        '>' => self.out.push_str("&gt;"),
                        '&' => self.out.push_str("&amp;"),
                        c => self.out.push(c),
                    }
                    self.text_seen = true;
                    self.after_tag = false;
                }
            }
        }
    }

    /// The first entry the element matches: the same element or any, the same class or any.
    fn find_entry(&self, name: &str, class: &str) -> Option<MapEntry> {
        self.map.entries.iter().find(|e| (e.element.is_empty() || e.element.eq_ignore_ascii_case(name)) && (e.class.is_empty() || e.class.eq_ignore_ascii_case(class))).cloned()
    }

    /// An element's start; `content` gives the text inside the element, for the few elements read whole here.
    fn start(&mut self, e: &TagView, content: &dyn Fn() -> String) {
        let name = e.name;
        self.after_tag = true;
        self.despace_tag = false;
        match name {
            "bc:checkbox" => {}
            "bc:note" => self.note_mode = !self.note_mode,
            "bc:num" => {
                let lvl: usize = e.attr("lvl").and_then(|l| l.parse().ok()).unwrap_or(0);
                // In a Word document a level is written only in a style that is aggregated by level.
                let by_level = self.pkg.is_none() || self.stack.last().and_then(|o| o.entry.as_ref()).is_some_and(|e| e.aggregate == 2);
                if by_level && !self.level_written {
                    self.code(&format!("hl{}", lvl + 1));
                    self.level_written = true;
                }
                let text = if e.attr("class") == Some("od") {
                    self.od_number(e, lvl)
                } else {
                    let id = e.attr("id").unwrap_or("").to_string();
                    self.numbering.format(&id, lvl)
                };
                self.write(&text);
            }
            "bc:hardpage" => {
                let wanted = match e.attr("type") {
                    Some("evenPage") => Some(0),
                    Some("oddPage") => Some(1),
                    _ => None,
                };
                self.parity += 1;
                if let Some(w) = wanted {
                    if self.parity % 2 != w {
                        self.parity += 1;
                    }
                }
                self.code("pg");
                if self.stack.iter().any(|o| o.style.ends_with('.')) {
                    self.code("run");
                }
            }
            "bc:scannedpagebreak" => self.scanned = true,
            "bc:pagebreak" => {
                if self.scanned {
                    if !e.has_content {
                        self.code("lea;f1");
                    } else {
                        self.code("lea");
                    }
                }
            }
            "bc:pageNumStart" | "bc:pageNumLRStart" | "bc:pageNumURStart" => {
                if self.scanned {
                    let digits: String = content().chars().filter(|c| c.is_ascii_digit()).collect();
                    let n: i64 = digits.parse().unwrap_or(0);
                    match name {
                        "bc:pageNumStart" => self.write(&format!("{O}lea;f0a{C}{n}")),
                        "bc:pageNumLRStart" => self.write(&format!("{O}lea;f0r{C}{}", roman(n).to_lowercase())),
                        _ => self.write(&format!("{O}lea;f0r{C}{}", roman(n))),
                    }
                }
            }
            "bc:rps_a" => self.code(&format!("rps:a~{}", e.attr("name").unwrap_or(""))),
            "bc:rpe_a" => self.code("rpe:a"),
            "bc:tab" => self.code(">"),
            "bc:ltab" => self.write(&format!("{O}fr;p~\".{C}")),
            "bc:newline" => self.write(&format!("{O}&lt;{C}")),
            "bc:DX_CHSPH" => self.write("\x1e"),
            "bc:xlsheetData" => {
                self.table_row = 1;
                self.table_col = 1;
            }
            n if n.starts_with("bcml:") => self.code(&n[5..]),
            _ => self.mapped_start(e),
        }
    }

    /// The elements the tag processor handles by name (spec 28 6c); every other element, the bc: ones included,
    /// goes through the style map and is copied as raw text when no entry matches (the recipe's later scripts turn
    /// those tags into codes).
    fn by_name(name: &str) -> bool {
        matches!(
            name,
            "bc:checkbox"
                | "bc:note"
                | "bc:num"
                | "bc:hardpage"
                | "bc:scannedpagebreak"
                | "bc:pagebreak"
                | "bc:pageNumStart"
                | "bc:pageNumLRStart"
                | "bc:pageNumURStart"
                | "bc:rps_a"
                | "bc:rpe_a"
                | "bc:tab"
                | "bc:ltab"
                | "bc:newline"
                | "bc:DX_CHSPH"
                | "bc:xlsheetData"
        ) || name.starts_with("bcml:")
    }

    /// A mapped element's start (spec 28 6c): the class is the Word style name; the entry's mode decides what is
    /// written.
    fn mapped_start(&mut self, e: &TagView) {
        let name = e.name.to_string();
        let mut class = e.attr("class").unwrap_or("").to_string();
        if class.is_empty() && name == "p" {
            class = "Normal".into();
        }
        if let (false, Some(pkg)) = (class.is_empty(), self.pkg) {
            class = pkg.style_name(&class);
        }
        let mut entry = self.find_entry(&name, &class);
        // An item in a style for plain text (LibreOffice and Google Docs write them so) is one of a list all the same.
        if e.attr("item").is_some() && entry.as_ref().is_none_or(|e| matches!(e.style.to_ascii_lowercase().as_str(), "" | "." | "none." | "para.")) {
            entry = self.map.entries.iter().find(|e| e.element == name && e.class.eq_ignore_ascii_case("List Paragraph")).cloned().or(entry);
        }
        let Some(entry) = entry else {
            // No entry: the start tag is copied as text, as it was written (a self-closing tag whole, with no end
            // tag to follow).
            let mut raw = String::new();
            let shallow = Element { name: name.clone(), attrs: e.attrs.to_vec(), children: Vec::new() };
            serialize(&shallow, &mut raw);
            if e.has_content {
                // The element has content: its start tag alone, not the self-closing form.
                raw.truncate(raw.len() - 2);
                raw.push('>');
            }
            self.write(&raw);
            if e.has_content {
                self.stack.push(Open { name, entry: None, mode: 3, style: String::new() });
            }
            return;
        };
        self.despace_tag = entry.despace;
        let mut style = if entry.style == "%class%" { class.clone() } else { entry.style.clone() };
        if self.note_mode && !entry.note_style.is_empty() {
            style = entry.note_style.clone();
        }
        if StyleMap::continues(&entry) && (entry.continue_class.is_empty() || entry.continue_class.eq_ignore_ascii_case(&class)) {
            style = format!("tmp:{class}");
        }
        let jc_center = e.attr("jc") == Some("center");
        let mode = if entry.mode == 2 {
            2
        } else if style.ends_with('.') && jc_center && !entry.no_center {
            1
        } else {
            0
        };
        match mode {
            2 => {}
            1 => self.code("hds"),
            _ => {
                if !style.is_empty() {
                    self.code(&format!("es~{style}"));
                }
                if !entry.code_start.is_empty() {
                    let s = entry.code_start.clone();
                    self.write(&s);
                }
            }
        }
        if !entry.append.is_empty() {
            let a = entry.append.clone();
            self.write(&a);
        }
        if name == "p" {
            self.level_written = false;
        }
        let level: i64 = e.attr("level").and_then(|l| l.parse().ok()).unwrap_or(entry.level);
        if level >= 1 && !self.level_written && if self.pkg.is_some() { entry.aggregate == 2 } else { entry.aggregate != 1 } {
            self.code(&format!("hl{level}"));
            self.level_written = true;
        }
        if name == "text" {
            let lng = e.attr("lng").map(|l| l.split('-').next().unwrap_or("").to_string()).unwrap_or_default();
            if lng != self.last_lng {
                if lng.is_empty() {
                    self.code("lng");
                } else {
                    self.code(&format!("lng~{lng}"));
                }
                self.last_lng = lng;
            }
            let font = e.attr("font").unwrap_or("").to_string();
            if font != self.last_font {
                if font.is_empty() {
                    self.code("font");
                } else {
                    self.code(&format!("font~{font}"));
                }
                self.last_font = font;
            }
        }
        self.stack.push(Open { name, entry: Some(entry), mode, style });
    }

    fn end(&mut self, e: &TagView) {
        let name = e.name;
        self.after_tag = true;
        self.despace_tag = false;
        match name {
            "bc:note" => self.note_mode = !self.note_mode,
            "bc:pagebreak" => {
                if self.scanned {
                    self.code("run");
                    self.scanned = self.opt.print_pages == PrintPages::Internal;
                }
            }
            "bc:pageNumStart" | "bc:pageNumLRStart" | "bc:pageNumURStart" => {
                if self.scanned {
                    self.code("run");
                    self.scanned = self.opt.print_pages == PrintPages::Internal;
                }
            }
            n if Self::by_name(n) => {}
            _ => {
                if !e.has_content && self.stack.last().is_none_or(|o| o.name != name) {
                    // A self-closing tag with no entry was copied whole and opened nothing.
                    return;
                }
                let Some(open) = self.stack.pop() else { return };
                self.despace_tag = open.entry.as_ref().is_some_and(|e| e.despace);
                match open.mode {
                    3 => self.write(&format!("</{}>", open.name)),
                    2 => {}
                    1 => self.code("hde"),
                    _ => {
                        if let Some(entry) = &open.entry {
                            if !entry.code_end.is_empty() {
                                let s = entry.code_end.clone();
                                self.write(&s);
                            }
                        }
                        if !open.style.is_empty() {
                            self.code(&format!("ee~{}", open.style));
                        }
                    }
                }
            }
        }
    }

    /// An OpenDocument list number (bc:num class="od", spec B21.2). INFERENCE (STILL UNKNOWN B21-1, the generic
    /// number formatter not read): the level's counter is the value attribute when there is one, else one more than
    /// the last number at that level; the deeper levels start again; display-levels numbers are joined by "."; the
    /// num-format 1, a, A, i or I gives the form (any other, none); the suffix follows.
    fn od_number(&mut self, e: &TagView, lvl: usize) -> String {
        if self.od_counts.len() <= lvl {
            self.od_counts.resize(lvl + 1, 0);
        }
        self.od_counts.truncate(lvl + 1);
        self.od_counts[lvl] = e.attr("value").and_then(|v| v.trim().parse().ok()).unwrap_or(self.od_counts[lvl] + 1);
        let form = e.attr("num-format").unwrap_or("");
        let shown: usize = e.attr("display-levels").and_then(|d| d.parse().ok()).unwrap_or(1).clamp(1, lvl + 1);
        let letters = |n: i64| {
            let c = (b'A' + ((n - 1) % 26) as u8) as char;
            std::iter::repeat_n(c, ((n - 1) / 26 + 1) as usize).collect::<String>()
        };
        let one = |n: i64| match form {
            "1" => n.to_string(),
            "a" => letters(n).to_lowercase(),
            "A" => letters(n),
            "i" => roman(n).to_lowercase(),
            "I" => roman(n),
            _ => String::new(),
        };
        let numbers: Vec<String> = self.od_counts[lvl + 1 - shown..].iter().map(|&n| one(n.max(1))).collect();
        format!("{}{}", numbers.join("."), e.attr("suffix").unwrap_or(""))
    }

    /// The elements handled whole at their start, whose content is not walked.
    fn whole_at_start(name: &str) -> bool {
        name.starts_with("bc:pageNum")
    }

    /// An element of the tree (the Word chain).
    fn element(&mut self, e: &Element) {
        let view = TagView { name: &e.name, attrs: &e.attrs, has_content: !e.children.is_empty() };
        self.start(&view, &|| e.text());
        if e.name == "bc:pagebreak" && self.scanned && view.has_content {
            // The content is the print page number, as text.
            self.text(&e.text());
        } else if Self::whole_at_start(&e.name) {
            // Handled whole at the start.
        } else {
            for c in &e.children {
                match c {
                    Node::Text(t) => self.text(t),
                    Node::Element(child) => self.element(child),
                    Node::Pi(text) => {
                        // The code instruction: $ and ` are the code marks, &quot; a quote.
                        let t = text.replace('$', "\x1c").replace('`', "\x1f").replace("&quot;", "\"");
                        self.write(&t);
                        self.after_tag = true;
                    }
                }
            }
        }
        if view.has_content || !Self::by_name(&e.name) {
            self.end(&view);
        }
    }
}

// ------------------------------------------------------------------ the import

/// What the Word import gives before the recipe's rule scripts: the text with codes (UTF-8, codes as 0x1C name
/// 0x1F) and the scrub rules of the style map, which the step after the tag processor applies.
pub struct Processed {
    pub text: String,
    pub scrub_rules: String,
    /// The formulas, whose placeholders stand in the text.
    pub formulas: crate::latex::Text,
}

fn plain_run(text: String) -> Element {
    let mut words = el("w:t");
    words.children.push(Node::Text(text));
    let mut run = el("w:r");
    run.children.push(Node::Element(words));
    run
}

/// Puts a run with a placeholder after each EQ field among the children of `e`: a formula written as the field's code.
fn written_formulas(e: &mut Element, text: &mut crate::latex::Text) {
    let mut found = Vec::new();
    let mut place = |code: &str| crate::eq_field::reading(code).or_else(|| crate::eq_field::latex(code).map(|source| text.put(&source, false)));
    // The code of the field being read, how many fields are open, and whether its result has begun.
    let (mut code, mut open, mut result) = (String::new(), 0usize, false);
    for (k, c) in e.children.iter().enumerate() {
        let Node::Element(run) = c else { continue };
        if run.name == "w:fldSimple" {
            found.extend(run.attr("w:instr").and_then(&mut place).map(|text| (k, text)));
        }
        for part in run.element_children().filter(|_| run.name == "w:r") {
            match (part.name.as_str(), part.attr("w:fldCharType")) {
                ("w:fldChar", Some("begin")) => {
                    if open == 0 {
                        (code, result) = (String::new(), false);
                    }
                    open += 1;
                }
                ("w:fldChar", Some("separate")) if open == 1 => result = true,
                ("w:fldChar", Some("end")) if open > 0 => {
                    open -= 1;
                    if open == 0 {
                        found.extend(place(&code).map(|text| (k, text)));
                    }
                }
                ("w:instrText", _) if !result => code.push_str(&part.text()),
                _ => {}
            }
        }
    }
    for (k, text) in found.into_iter().rev() {
        e.children.insert(k + 1, Node::Element(plain_run(text)));
    }
}

/// Puts a run with a placeholder where each formula (m:oMath) stands, the formula apart in `text`: it goes the way of
/// a LaTeX file's, so its codes are the same. BrailleCraft's own: the original's stylesheet left out the signs of sums
/// and integrals, the rows of a matrix and what is under or over a part.
fn take_formulas(e: &mut Element, display: bool, text: &mut crate::latex::Text) {
    written_formulas(e, text);
    for c in &mut e.children {
        let Node::Element(k) = c else { continue };
        if k.name == "m:oMath" {
            let place = crate::mathml::latex(&crate::mathml::from_word(k)).map(|source| text.put(&source, display));
            *k = plain_run(place.unwrap_or_else(|_| k.text()));
        } else {
            take_formulas(k, display || k.name == "m:oMathPara", text);
        }
    }
}

/// Puts a placeholder where each equation object stands that can be read, the equation in `text`.
fn take_equations(e: &mut Element, sources: &dyn Fn(&str) -> Option<String>, text: &mut crate::latex::Text) {
    for c in &mut e.children {
        let Node::Element(k) = c else { continue };
        if k.name != "w:object" {
            take_equations(k, sources, text);
            continue;
        }
        let mut found = Vec::new();
        k.find_all(&is_equation, &mut found);
        if let Some(source) = found.first().and_then(|o| o.attr("r:id")).and_then(sources) {
            *k = Element { name: "w:t".into(), attrs: Vec::new(), children: vec![Node::Text(text.put(&source, false))] };
        }
    }
}

/// The stylesheet's output for a package, the page-break fix and the run combining applied, as the tree the tag
/// processor reads.
pub fn transform(pkg: &Package, opt: &Options) -> Element {
    let mut body = pkg.document.element("w:body").cloned().unwrap_or_default();
    let own_pages = opt.print_pages == PrintPages::Internal && !has_page_comments(pkg);
    if own_pages {
        word_pages::mark(&mut body);
    }
    let t = Transform {
        pkg,
        opt,
        leader: Default::default(),
        typeforms: std::array::from_fn(|i| typeform_rule(&opt.typeforms[i])),
        footnote_numbers: note_numbers(&body, pkg.settings.as_ref(), "w:footnote"),
        endnote_numbers: note_numbers(&body, pkg.settings.as_ref(), "w:endnote"),
        note_number: Default::default(),
        leading: Default::default(),
        toc_link: Default::default(),
        in_cell: Default::default(),
        own_pages,
    };
    let mut doc = t.body(&body);
    fix_page_breaks(&mut doc);
    combine_runs(&mut doc, pkg, opt);
    doc
}

/// The whole import up to the scrub rules: the package's document through the stylesheet's rules, the run
/// combining, the style map (`map_text`, the text form of a shipped map, unless the document carries its own XML
/// map in docProps/custom.xml) and the tag processor.
pub fn import(bytes: &[u8], map_text: &str, opt: &Options) -> Result<Processed, String> {
    let mut pkg = Package::open(bytes)?;
    let mut formulas = crate::latex::Text::marked(&pkg.document.text());
    for part in [Some(&mut pkg.document), pkg.footnotes.as_mut(), pkg.endnotes.as_mut()].into_iter().flatten() {
        take_formulas(part, false, &mut formulas);
    }
    let (mut document, mut footnotes, mut endnotes) = (std::mem::take(&mut pkg.document), pkg.footnotes.take(), pkg.endnotes.take());
    let source = |id: &str| pkg.rel(id).and_then(|(target, _)| docx::part(&pkg.parts, &docx::target_name("word/", target))).and_then(crate::doc_import::embedded_equation);
    for part in [Some(&mut document), footnotes.as_mut(), endnotes.as_mut()].into_iter().flatten() {
        take_equations(part, &source, &mut formulas);
    }
    (pkg.document, pkg.footnotes, pkg.endnotes) = (document, footnotes, endnotes);
    let own_map = docx::xml_part(&pkg.parts, "docProps/custom.xml")?.and_then(|custom| {
        custom.elements("property").find_map(|p| {
            let value = p.element("vt:lpwstr")?.text();
            let trimmed = value.trim();
            trimmed.starts_with('<').then(|| docx::read_xml(trimmed).ok()).flatten().map(|root| StyleMap::from_xml(&root))
        })
    });
    let map = match own_map {
        Some(m) => m,
        None => StyleMap::from_text(map_text)?,
    };
    let mut tree = transform(&pkg, opt);
    strip_controls(&mut tree);
    Ok(Processed { formulas, ..process_in(&tree, &map, Some(&pkg), opt) })
}

/// The tag processor over a stylesheet's output tree (its text already escaped as the serialised output would be)
/// with a style map and no Word package: the OpenDocument and DAISY chains (spec B21, B24). The scrub rules are the
/// map's.
pub fn process(tree: &Element, map: &StyleMap, opt: &Options) -> Processed {
    process_in(tree, map, None, opt)
}

fn process_in(tree: &Element, map: &StyleMap, pkg: Option<&Package>, opt: &Options) -> Processed {
    let numbering = Numbering::new(pkg.and_then(|p| p.numbering.as_ref()));
    let mut p = Processor {
        map,
        pkg,
        numbering,
        opt,
        out: String::new(),
        stack: Vec::new(),
        text_seen: false,
        after_tag: false,
        pending_newline: false,
        pending_spaces: 0,
        note_mode: false,
        scanned: matches!(opt.print_pages, PrintPages::Internal | PrintPages::Scanned),
        parity: 1,
        last_lng: String::new(),
        last_font: String::new(),
        level_written: false,
        table_row: 1,
        table_col: 1,
        od_counts: Vec::new(),
        despace_tag: false,
    };
    for c in &tree.children {
        match c {
            Node::Text(t) => p.text(t),
            Node::Element(e) => p.element(e),
            Node::Pi(text) => {
                let t = text.replace('$', "\x1c").replace('`', "\x1f").replace("&quot;", "\"");
                p.write(&t);
            }
        }
    }
    let text = if pkg.is_some() { join_emphasis(&p.out) } else { p.out };
    Processed { text, scrub_rules: map.scrub_rules(), formulas: Default::default() }
}

/// Takes out an emphasis end directly followed by the same emphasis's start, which runs of two styles leave.
/// (BrailleCraft's own: the original writes both.)
fn join_emphasis(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\x1cfts~") {
        out.push_str(&rest[..at]);
        let end = rest[at..].find(C).map_or(rest.len(), |e| at + e + C.len_utf8());
        let start = &rest[at..end];
        let ending = start.replacen("fts~", "fte~", 1);
        if out.ends_with(&ending) {
            out.truncate(out.len() - ending.len());
        } else {
            out.push_str(start);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link whose text ends with the space after it keeps that space after what the link becomes, for every
    /// hyperlink setting; one with no space is written as before.
    #[test]
    fn a_link_keeps_the_space_after_it() {
        let text = b"Visit \x10https://example.org/\x10the site \x10today.";
        let got = |action| String::from_utf8(hyperlinks(text, action, false, 0)).unwrap();
        assert_eq!(got(0), "Visit https://example.org/ today.");
        assert_eq!(got(1), "Visit the site today.");
        assert_eq!(got(2), "Visit the site (https://example.org/) today.");
        assert_eq!(got(3), "Visit \x1crps:h~https://example.org/\x1fthe site\x1crpe:h\x1f today.");
        let tight = b"a \x10http://x.org/\x10link\x10, b";
        assert_eq!(String::from_utf8(hyperlinks(tight, 2, false, 0)).unwrap(), "a link (http://x.org/), b");
    }

    #[test]
    fn addresses_are_tagged_without_the_punctuation_around_them() {
        let tag = |text: &str| String::from_utf8(hyperlinks(text.as_bytes(), 2, true, 2)).unwrap().replace("\x1ces~compinline\x1f", "{").replace("\x1cee~compinline\x1f", "}");
        for (text, tagged) in [
            ("(see http://a.org/b)", "(see {http://a.org/b})"),
            ("Go to https://www.a.org/b?c=d&e=1#f. Then", "Go to {https://www.a.org/b?c=d&e=1#f}. Then"),
            ("mail <me.you@a.org>, please", "mail {<me.you@a.org>}, please"),
            ("mailto:me@a.org now", "{mailto:me@a.org} now"),
            // What follows a "/" belongs to a mailto address; a bare e-mail address with a "/" after it is none.
            ("mailto:me@a.org/x?y now", "{mailto:me@a.org/x?y} now"),
            ("see me@a.org/x now", "see me@a.org/x now"),
            ("a@b, http://localhost and mailto", "a@b, http://localhost and mailto"),
            ("\x10http://a.org/\x10http://a.org\x10 on", "{http://a.org} on"),
            ("\x10http://a.org/\x10the site\x10 on", "the site ({http://a.org/}) on"),
        ] {
            assert_eq!(tag(text), tagged);
        }
    }

    /// Text in a braille font is braille, in a French one French braille, SimBraille or not; only when asked for.
    #[test]
    fn braille_fonts_are_braille_and_french_ones_french() {
        let opt = Options { braille_fonts: true, ..Options::default() };
        for (font, code) in [
            ("Braille", "brlinline"),
            ("SimBraille", "brlinline"),
            ("BrailleCraft Sim North American", "brlinline"),
            ("Braille Fran\u{e7}ais", "brlinline-fr"),
            ("SimBraille Fran\u{e7}ais", "brlinline-fr"),
            ("BrailleCraft Sim French", "brlinline-fr"),
        ] {
            let doc = format!(
                r#"<w:document><w:body><w:p><w:r><w:t xml:space="preserve">See </w:t></w:r><w:r><w:rPr><w:rFonts w:ascii="{font}"/></w:rPr><w:t>,hello</w:t></w:r></w:p></w:body></w:document>"#
            );
            let has = |opt: &Options| {
                let out = import(&docx(&doc), MAP, opt).unwrap();
                (out.text.contains(&format!("es~{code}\x1f")), out.text.contains("es~brlinline"))
            };
            assert_eq!(has(&opt), (true, true), "{font}");
            assert!(!has(&Options::default()).1, "{font}");
        }
    }

    /// Global, Word Importer's typeform mappings: colors by the names the dialog takes, fonts, shadow and outline.
    #[test]
    fn typeform_mappings_mark_their_runs() {
        let run = |properties: &str, mapping: &str| {
            let doc = format!(r#"<w:document><w:body><w:p><w:r><w:t xml:space="preserve">a </w:t></w:r><w:r><w:rPr>{properties}</w:rPr><w:t>b</w:t></w:r></w:p></w:body></w:document>"#);
            let mut opt = Options::default();
            opt.typeforms[1] = mapping.into();
            import(&docx(&doc), MAP, &opt).unwrap().text
        };
        for (properties, mapping) in [
            (r#"<w:color w:val="C00000"/>"#, "textColor:Dark Red"),
            (r#"<w:color w:val="123456"/>"#, "textColor:123456"),
            (r#"<w:color w:val="EE0000"/>"#, "textColor:red"),
            (r#"<w:highlight w:val="cyan"/>"#, "highlight:turquoise"),
            (r#"<w:rFonts w:ascii="Comic Sans MS"/>"#, "font:comic sans ms"),
            (r#"<w:rFonts w:ascii="Comic Sans MS"/>"#, "fontContains:Comic"),
            (r#"<w14:shadow/>"#, "dropShadow"),
            (r#"<w14:textOutline/>"#, "outline"),
        ] {
            assert!(run(properties, mapping).contains("a \x1cfts~1\x1fb\x1cfte~1\x1f"), "{mapping}: {:?}", run(properties, mapping));
            assert!(!run("", mapping).contains("fts"), "{mapping}");
        }
        assert!(!run(r#"<w:color w:val="C00000"/>"#, "").contains("fts"));
        assert!(!run(r#"<w:rFonts w:ascii="Comic Sans MS"/>"#, "font:comic").contains("fts"));
    }

    const STYLES: &str = r#"<w:styles><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:rPr><w:b/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal"/></w:style></w:styles>"#;

    fn docx(document: &str) -> Vec<u8> {
        docx::stored_zip(&[("word/document.xml", document.as_bytes()), ("word/styles.xml", STYLES.as_bytes())])
    }

    const MAP: &str = "BuiltIn \"Normal\"\n{\n  MappedName = \"para.\"\n}\nBuiltIn \"heading 1\"\n{\n  MappedName = \"h1.\"\n  IgnoreCentering = false\n}\n";

    #[test]
    fn signs_of_a_font_of_signs_are_text() {
        let doc = "<w:document><w:body><w:p><w:r><w:t xml:space=\"preserve\">2 </w:t></w:r><w:r><w:sym w:font=\"Symbol\" w:char=\"F0B4\"/></w:r><w:r><w:rPr><w:rFonts w:ascii=\"Symbol\"/></w:rPr><w:t>\u{f0d0}</w:t></w:r></w:p></w:body></w:document>";
        assert!(import(&docx(doc), MAP, &Options::default()).unwrap().text.contains("2 ×∠"));
    }

    #[test]
    fn text_deleted_with_changes_tracked_is_left_out() {
        let doc = r#"<w:document><w:body><w:p><w:r><w:t xml:space="preserve">Kept </w:t></w:r><w:del><w:r><w:delText>gone</w:delText></w:r></w:del><w:moveFrom><w:r><w:t>moved</w:t></w:r></w:moveFrom><w:ins><w:r><w:t>new</w:t></w:r></w:ins></w:p></w:body></w:document>"#;
        assert_eq!(import(&docx(doc), MAP, &Options::default()).unwrap().text, "\x1ces~para.\x1fKept new\x1cee~para.\x1f");
    }

    #[test]
    fn paragraphs_take_their_mapped_styles_and_runs_their_codes() {
        let doc = r#"<w:document><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Plain </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r><w:r><w:t> end</w:t></w:r></w:p></w:body></w:document>"#;
        let out = import(&docx(doc), MAP, &Options::default()).unwrap();
        // The heading's style carries bold, so its run is bold; the second paragraph's bold run is marked.
        assert_eq!(out.text, "\x1ces~h1.\x1f\x1cfts~b\x1fTitle\x1cfte~b\x1f\x1cee~h1.\x1f\x1ces~para.\x1fPlain \x1cfts~b\x1fbold\x1cfte~b\x1f end\x1cee~para.\x1f");
        // No block joins its paragraphs, so there is no rule; the run-lea rule is the XML form's.
        assert_eq!(out.scrub_rules, "");
    }

    #[test]
    fn unmapped_tags_pass_as_text_and_tables_and_breaks_give_their_codes() {
        let doc = r#"<w:document><w:body><w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>x</w:t><w:br/><w:t>y</w:t></w:r></w:p></w:body></w:document>"#;
        let out = import(&docx(doc), MAP, &Options::default()).unwrap();
        // Table codes and the line element are not in the processor's own table, so they pass as raw tags for the
        // recipe's scripts; the cell paragraphs take no style.
        assert_eq!(
            out.text,
            "<bc:htbs>r:0:0:b:n:a</bc:htbs>a\x1c>\x1fb\x1c&lt;\x1fc<bc:htbe/>\x1ces~para.\x1fx<bc:l/>y\x1cee~para.\x1f"
        );
    }

    #[test]
    fn numbering_formats_as_specified() {
        let numbering = docx::read_xml(r#"<w:numbering><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%1.%2"/></w:lvl></w:abstractNum><w:num w:numId="5"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#).unwrap();
        let mut n = Numbering::new(Some(&numbering));
        assert_eq!(n.format("5", 0), "1. ");
        assert_eq!(n.format("5", 1), "1.a ");
        assert_eq!(n.format("5", 1), "1.b ");
        assert_eq!(n.format("5", 0), "2. ");
        assert_eq!((25..28).map(|n| number_text(n, "lowerLetter")).collect::<String>(), "yzaa");
        assert_eq!(number_text(4, "upperRoman"), "IV");
        assert_eq!(n.format("9", 0), "");
    }

    #[test]
    fn lists_of_one_definition_go_on_counting() {
        let numbering = docx::read_xml(r#"<w:numbering>
<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:lvlText w:val="%1."/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="3"/><w:lvlText w:val="%1.%2"/></w:lvl><w:lvl w:ilvl="2"><w:lvlText w:val="(%3)"/><w:lvlRestart w:val="0"/></w:lvl><w:styleLink w:val="Mine"/></w:abstractNum>
<w:abstractNum w:abstractNumId="1"><w:numStyleLink w:val="Mine"/></w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="0"/></w:num>
<w:num w:numId="3"><w:abstractNumId w:val="0"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="7"/></w:lvlOverride></w:num>
<w:num w:numId="4"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:lvl w:ilvl="0"><w:numFmt w:val="upperLetter"/><w:lvlText w:val="%1)"/></w:lvl></w:lvlOverride></w:num>
</w:numbering>"#).unwrap();
        let mut n = Numbering::new(Some(&numbering));
        let mut all = |items: &[(&str, usize)]| items.iter().map(|(num, lvl)| n.format(num, *lvl)).collect::<String>();
        assert_eq!(all(&[("1", 0), ("1", 0), ("1", 0), ("2", 0), ("2", 0)]), "1. 2. 3. 4. 5. ");
        // A start of the list's own counts once.
        assert_eq!(all(&[("3", 0), ("3", 0), ("3", 1), ("3", 1), ("3", 0), ("3", 1)]), "7. 8. 8.3 8.4 9. 9.3 ");
        // A level that does not start again, and a definition by the name of its list style with a level of its own.
        assert_eq!(all(&[("1", 2), ("1", 0), ("1", 2)]), "(1) 10. (2) ");
        assert_eq!(all(&[("4", 1), ("4", 0), ("4", 0)]), "A.3 A) B) ");
    }

    /// The text of a document with styles, notes, lists and relationships of its own; codes in brackets.
    fn whole(body: &str, more: &[(&str, &[u8])], map: &str, opt: &Options) -> String {
        let document = format!("<w:document><w:body>{body}</w:body></w:document>");
        let styles = STYLES.replace("</w:styles>", r#"<w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style><w:style w:type="character" w:styleId="Fr"><w:name w:val="French Words"/><w:basedOn w:val="Strong"/><w:rPr><w:i/></w:rPr></w:style></w:styles>"#);
        let mut parts: Vec<(&str, &[u8])> = vec![("word/document.xml", document.as_bytes()), ("word/styles.xml", styles.as_bytes())];
        parts.extend(more);
        import(&docx::stored_zip(&parts), map, opt).unwrap().text.replace(O, "[").replace(C, "]")
    }

    #[test]
    fn a_links_emphasis_ends_inside_it() {
        let rels = br#"<Relationships><Relationship Id="rId1" Type="t/hyperlink" Target="https://example.org/" TargetMode="External"/></Relationships>"#;
        let run = |text: &str| format!(r#"<w:r><w:rPr><w:rStyle w:val="Strong"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#);
        let map = format!("{MAP}User \"Strong\"\n{{\n  MappedName = \"Link\"\n}}\n");
        let body = format!(r#"<w:p><w:r><w:t xml:space="preserve">See </w:t></w:r><w:hyperlink r:id="rId1">{}</w:hyperlink><w:r><w:t>.</w:t></w:r></w:p>"#, run("the site"));
        let got = whole(&body, &[("word/_rels/document.xml.rels", rels)], &map, &Options::default());
        assert!(got.contains("<bc:hyperlink-byte/>[es~Link][fts~b]the site[fte~b][ee~Link]<bc:hyperlink-byte/>."), "{got}");
    }

    #[test]
    fn character_styles_give_emphasis_and_keep_to_their_runs() {
        let map = format!("{MAP}User \"French Words\"\n{{\n  MappedName = \"french\"\n}}\n");
        let run = |class: &str, properties: &str, text: &str| format!(r#"<w:r><w:rPr>{}{properties}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#, if class.is_empty() { String::new() } else { format!(r#"<w:rStyle w:val="{class}"/>"#) });
        let text = |runs: &[String]| whole(&format!("<w:p>{}</w:p>", runs.concat()), &[], &map, &Options::default()).replace("<text class=\"Strong\">", "").replace("</text>", "").replace("<text>", "");
        assert!(text(&[run("", "", "a "), run("Strong", "", "b"), run("", "", " c")]).contains("a [fts~b]b[fte~b] c"), "{}", text(&[run("", "", "a "), run("Strong", "", "b"), run("", "", " c")]));
        // Its own properties win; a style has what the style it is based on has; the codes stand inside the style's.
        assert!(!text(&[run("Strong", r#"<w:b w:val="0"/>"#, "b")]).contains("fts"));
        let got = text(&[run("", "", "The "), run("Fr", "", "mots "), run("Fr", "", "deux"), run("", "", " end")]);
        assert!(got.contains("The [es~french][fts~b][fts~i]mots deux[fte~i][fte~b][ee~french] end"), "{got}");
        // The runs of a link to a table of contents entry have no style.
        let toc = format!(r#"<w:p><w:hyperlink w:anchor="_Toc1">{}</w:hyperlink>{}</w:p>"#, run("Fr", "", "One"), run("Fr", "", "two"));
        let got = whole(&toc, &[], &map, &Options::default());
        assert!(got.contains("One") && got.matches("es~french").count() == 1, "{got}");
    }

    #[test]
    fn emphasis_goes_on_over_a_change_of_style() {
        let codes = |s: &str| s.replace('[', "\x1c").replace(']', "\x1f");
        assert_eq!(join_emphasis(&codes("[fts~b][fts~i]a[fte~i][fte~b][fts~b][fts~i]b[fte~i][fts~u]c[fte~u] [fts~u]d")), codes("[fts~b][fts~i]ab[fte~i][fts~u]c[fte~u] [fts~u]d"));
    }

    #[test]
    fn notes_have_the_numbers_of_their_marks() {
        let mark = |kind: &str, id: u32| format!(r#"<w:p><w:r><w:t>t</w:t></w:r><w:r><w:{kind}Reference w:id="{id}"/></w:r></w:p>"#);
        let note = |kind: &str, id: u32| format!(r#"<w:{kind} w:id="{id}"><w:p><w:r><w:{kind}Ref/></w:r><w:r><w:t xml:space="preserve"> note {id}</w:t></w:r></w:p></w:{kind}>"#);
        let footnotes = format!("<w:footnotes>{}{}</w:footnotes>", note("footnote", 4), note("footnote", 9));
        let endnotes = format!("<w:endnotes>{}{}</w:endnotes>", note("endnote", 1), note("endnote", 2));
        let body = [mark("footnote", 9), mark("footnote", 4), mark("endnote", 2), mark("endnote", 1)].concat();
        let parts: [(&str, &[u8]); 2] = [("word/footnotes.xml", footnotes.as_bytes()), ("word/endnotes.xml", endnotes.as_bytes())];
        let got = whole(&body, &parts, MAP, &Options { defer_footnotes: true, defer_endnotes: true, ..Options::default() });
        let places: Vec<usize> = ["t1", "1 note 9", "t2", "2 note 4", "ti[", "tii[", "i note 2", "ii note 1"].iter().map(|s| got.find(s).unwrap_or_else(|| panic!("{s}: {got}"))).collect();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{got}");
    }

    #[test]
    fn a_page_break_before_the_text_is_one_page_break() {
        let opt = Options { hard_pages: true, ..Options::default() };
        let first = "<w:p><w:r><w:t>a</w:t></w:r></w:p>";
        for runs in [
            r#"<w:r><w:br w:type="page"/><w:t>b</w:t></w:r>"#,
            r#"<w:r><w:br w:type="page"/></w:r><w:r><w:t>b</w:t></w:r>"#,
            r#"<w:r><w:rPr/></w:r><w:r><w:br w:type="page"/></w:r><w:r><w:t>b</w:t></w:r>"#,
        ] {
            assert_eq!(whole(&format!("{first}<w:p>{runs}</w:p>"), &[], MAP, &opt), "[es~para.]a[ee~para.][pg][es~para.]b[ee~para.]", "{runs}");
        }
        let after = r#"<w:p><w:r><w:t>b</w:t><w:br w:type="page"/></w:r><w:r><w:t>c</w:t></w:r></w:p>"#;
        assert_eq!(whole(&format!("{first}{after}"), &[], MAP, &opt), "[es~para.]a[ee~para.][es~para.]b[pg][run]c[ee~para.]");
    }

    #[test]
    fn print_page_marks_follow_the_setting() {
        let comments = r#"<w:comments><w:comment w:id="1"><w:p><w:r><w:t>PageBreak:12</w:t></w:r></w:p></w:comment><w:comment w:id="2"><w:p><w:r><w:t>PageBreak:13</w:t></w:r></w:p></w:comment></w:comments>"#;
        let mark = |id: u32| format!(r#"<w:p><w:r><w:commentReference w:id="{id}"/></w:r><w:r><w:t>text</w:t></w:r></w:p>"#);
        let body = format!(r#"{}{}<w:sectPr><w:pgNumType w:start="7"/></w:sectPr>"#, mark(1), mark(2));
        let marks = |print_pages: PrintPages| whole(&body, &[("word/comments.xml", comments.as_bytes())], MAP, &Options { print_pages, ..Options::default() }).matches("[lea").count();
        // The document's own pages: every mark; a scanned book: one after each hard page.
        assert_eq!((marks(PrintPages::Internal), marks(PrintPages::Scanned)), (3, 1));
    }

    #[test]
    fn the_pages_word_wrote_down_are_marked() {
        let opt = Options { print_pages: PrintPages::Internal, hard_pages: false, ..Options::default() };
        let got = |body: &str| whole(body, &[], MAP, &opt).replace("es~para.", "p").replace("ee~para.", "/p").replace("[run]", "|");
        let r = |t: &str| format!("<w:r><w:t>{t}</w:t></w:r>");
        let p = |t: &str| format!("<w:p>{t}</w:p>");
        let new = "<w:lastRenderedPageBreak/>";
        // A page that begins in a paragraph, and one that begins with one.
        let body = format!("{}<w:p><w:r>{new}<w:t>c</w:t></w:r></w:p>", p(&format!("{}<w:r>{new}<w:t>b</w:t></w:r>", r("a"))));
        assert_eq!(got(&body), "[lea]1|[p]a[lea]2|b[/p][lea]3|[p]c[/p]");
        // The mark after a break of the document's own is that break's page.
        let br = r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#;
        assert_eq!(got(&format!("{}{br}<w:p><w:r>{new}<w:t>b</w:t></w:r></w:p>", p(&r("a")))), "[lea]1|[p]a[/p][lea]2|[p]b[/p]");
        // A section with numbers of its own.
        let front = format!(r#"<w:p><w:pPr><w:sectPr><w:pgNumType w:fmt="lowerRoman"/></w:sectPr></w:pPr>{}<w:r>{new}<w:t>b</w:t></w:r></w:p>"#, r("a"));
        assert_eq!(got(&format!(r#"{front}<w:p><w:r>{new}<w:t>c</w:t></w:r></w:p><w:sectPr><w:pgNumType w:start="1"/></w:sectPr>"#)), "[lea]i|[p]a[lea]ii|b[/p][lea]1|[p]c[/p]");
        // The cells of a row pass over the same page.
        let cell = |t: &str| format!("<w:tc>{}</w:tc>", p(&format!("{}<w:r>{new}<w:t>{t}</w:t></w:r>", r("x"))));
        let table = got(&format!("{}<w:tbl><w:tr>{}{}</w:tr></w:tbl><w:p><w:r>{new}<w:t>z</w:t></w:r></w:p>", p(&r("a")), cell("1"), cell("2")));
        assert_eq!((table.matches("[lea]2|").count(), table.matches("[lea]3|[p]z").count(), table.matches("[lea").count()), (1, 1, 3), "{table}");
        // A page that begins with a row is marked before the row.
        let row = |t: &str, b: &str| format!("<w:tr><w:tc><w:p><w:r>{b}<w:t>{t}</w:t></w:r></w:p></w:tc></w:tr>");
        let table = got(&format!("<w:tbl>{}{}</w:tbl>", row("a", ""), row("b", new)));
        assert!(table.starts_with("[lea]1|<bc:htbs>") && table.contains("a[lea]2|[&lt;]b"), "{table}");
        let ignored = whole(&body, &[], MAP, &Options::default());
        assert!(!ignored.contains("lea"), "{ignored}");
    }

    #[test]
    fn links_and_equations_in_notes_are_their_own() {
        let rels = |target: &str, more: &str| format!(r#"<Relationships><Relationship Id="rId1" Target="{target}"{more}/></Relationships>"#);
        let notes = r#"<w:footnotes><w:footnote w:id="2"><w:p><w:hyperlink r:id="rId1"><w:r><w:t>site</w:t></w:r></w:hyperlink></w:p></w:footnote></w:footnotes>"#;
        let ends = r#"<w:endnotes><w:endnote w:id="2"><w:p><w:r><w:object><o:OLEObject ProgID="Equation.3" r:id="rId1"/></w:object></w:r></w:p></w:endnote></w:endnotes>"#;
        let (data, external) = (crate::doc_import::equation_file(), r#" TargetMode="External""#);
        let (own, note, end) = (rels("https://wrong.example/", external), rels("https://right.example/", external), rels("embeddings/oleObject1.bin", ""));
        let parts: [(&str, &[u8]); 6] = [
            ("word/_rels/document.xml.rels", own.as_bytes()),
            ("word/footnotes.xml", notes.as_bytes()),
            ("word/_rels/footnotes.xml.rels", note.as_bytes()),
            ("word/endnotes.xml", ends.as_bytes()),
            ("word/_rels/endnotes.xml.rels", end.as_bytes()),
            ("word/embeddings/oleObject1.bin", &data),
        ];
        let body = r#"<w:p><w:r><w:t>a</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r><w:r><w:endnoteReference w:id="2"/></w:r></w:p>"#;
        let got = whole(body, &parts, MAP, &Options::default());
        assert!(got.contains("https://right.example/") && !got.contains("wrong") && got.contains("zqfz0q"), "{got}");
    }

    #[test]
    fn equation_objects_are_read_or_said() {
        let object = |prog: &str, alt: &str| format!(r#"<w:p><w:r><w:t xml:space="preserve">Solve </w:t></w:r><w:r><w:object><v:shape{alt}/><o:OLEObject ProgID="{prog}" r:id="rId4"/></w:object></w:r><w:r><w:t xml:space="preserve"> now</w:t></w:r></w:p>"#);
        let rels = br#"<Relationships><Relationship Id="rId4" Target="embeddings/oleObject1.bin"/></Relationships>"#;
        let data = crate::doc_import::equation_file();
        let parts: [(&str, &[u8]); 2] = [("word/_rels/document.xml.rels", rels), ("word/embeddings/oleObject1.bin", &data)];
        let got = whole(&object("Equation.DSMT4", r#" alt="x over y""#), &parts, MAP, &Options::default());
        assert!(got.contains("Solve zqfz0q now") && !got.contains("x over y"), "{got}");
        assert!(whole(&object("Equation.3", r#" alt="x over y""#), &parts[..1], MAP, &Options::default()).contains("Solve x over y now"));
        assert!(whole(&object("Equation.3", ""), &[], MAP, &Options::default()).contains("Math object missing or invalid"));
    }

    #[test]
    fn check_boxes_and_lists_in_cells_are_kept() {
        let numbering = br#"<w:numbering><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:lvlText w:val="%1."/></w:lvl></w:abstractNum><w:num w:numId="5"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#;
        let item = |text: &str| format!(r#"<w:p><w:pPr><w:numPr><w:numId w:val="5"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#);
        let body = format!("<w:tbl><w:tr><w:tc>{}{}</w:tc></w:tr></w:tbl>{}<w:p><w:r><w:fldChar><w:ffData><w:checkBox><w:checked/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:t>yes</w:t></w:r></w:p>", item("one"), item("two"), item("three"));
        let got = whole(&body, &[("word/numbering.xml", numbering)], MAP, &Options::default());
        assert!(got.contains("1. one<bc:l/>2. two<bc:htbe/>") && got.contains("[es~para.]3. three[ee~para.]") && got.contains("(*)yes"), "{got}");
    }

    #[test]
    fn formulas_go_apart_with_all_their_parts() {
        let run = |t: &str| format!("<m:r><m:t>{t}</m:t></m:r>");
        let part = |name: &str, inner: &str| format!("<m:{name}>{inner}</m:{name}>");
        let sum = part("nary", &format!(r#"<m:naryPr><m:chr m:val="∑"/><m:limLoc m:val="undOvr"/></m:naryPr>{}{}{}"#, part("sub", &run("i=1")), part("sup", &run("n")), part("e", &run("i"))));
        let row = |a: &str, b: &str| part("mr", &(part("e", &run(a)) + &part("e", &run(b))));
        let matrix = part("d", &format!(r#"<m:dPr><m:begChr m:val="["/><m:endChr m:val="]"/></m:dPr>{}"#, part("e", &part("m", &(row("a", "b") + &row("c", "d"))))));
        let limit = part("func", &(part("fName", &part("limLow", &(part("e", &run("lim")) + &part("lim", &run("x→0"))))) + &part("e", &run("f(x)"))));
        let binomial = part("d", &part("e", &part("f", &format!(r#"<m:fPr><m:type m:val="noBar"/></m:fPr>{}{}"#, part("num", &run("n")), part("den", &run("k"))))));
        let vector = part("acc", &format!(r#"<m:accPr><m:chr m:val="&#x20d7;"/></m:accPr>{}"#, part("e", &run("v"))));
        let cases = part("d", &format!(r#"<m:dPr><m:begChr m:val="{{"/><m:endChr m:val=""/></m:dPr>{}"#, part("e", &part("eqArr", &(part("e", &run("&amp;x=1")) + &part("e", &run("&amp;y=2")))))));
        let field = r#"<w:p><w:r><w:t>eq </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> EQ \f(1</w:instrText></w:r><w:r><w:instrText>,2) </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r><w:r><w:t> on</w:t></w:r></w:p>"#;
        let all: String = [&sum, &matrix, &limit, &binomial, &vector, &cases].iter().map(|m| format!("<w:p><w:r><w:t>x</w:t></w:r><m:oMath>{m}</m:oMath></w:p>")).collect();
        let doc = format!("<w:document><w:body>{all}<w:p><m:oMathPara><m:oMath>{}</m:oMath></m:oMathPara></w:p>{field}</w:body></w:document>", run("a+2.5"));
        let out = import(&docx(&doc), MAP, &Options::default()).unwrap();
        let got: Vec<(String, bool)> = out.formulas.formulas.iter().map(|f| (f.rows.join("|").trim_matches(['\\', '(', ')']).to_string(), f.display)).collect();
        let want = [
            ("sum_{i=1}^{n}i", false),
            ("left[\\begin{array}{cc}a & b\\\\ c & d\\end{array}\\right]", false),
            ("lim_{x→0}f(x", false),
            ("binom{n}{k}", false),
            ("vec {v}", false),
            ("left\\{ \\begin{array}{c}x=1\\\\ y=2\\end{array}\\right.", false),
            ("a+2.5", true),
            ("frac{1}{2}", false),
        ];
        assert_eq!(got.iter().map(|(s, d)| (s.as_str(), *d)).collect::<Vec<_>>(), want);
        let text = (0..8).fold(out.text, |t, n| t.replace(&out.formulas.placeholder(n), &format!("({n})"))).replace(O, "[").replace(C, "]");
        assert!(text.starts_with("[es~para.]x(0)[ee~para.][es~para.]x(1)[ee~para.]") && text.ends_with("[es~para.](6)[ee~para.][es~para.]eq (7) on[ee~para.]"), "{text}");
    }

    #[test]
    fn the_text_form_style_map_reads_as_specified() {
        let m = StyleMap::from_text("# a comment\nUser \"Quote\"\n{\n  MappedName = \"quote\"\n  AggregateForward = Always\n  Level = 2\n  IgnoreContents = Always\n}\nBuiltIn \"heading 1\"\n{\n  MappedName = \"h1.\"\n}\n").unwrap();
        // The alt text defaults come first; a level with a forward flag aggregates by level.
        assert_eq!((m.entries[0].element.as_str(), m.entries[0].style.as_str(), m.entries[1].style.as_str()), ("bc:alttext", "note.", "note"));
        let p = &m.entries[2];
        assert_eq!((p.element.as_str(), p.class.as_str(), p.style.as_str(), p.level, p.mode), ("p", "Quote", "quote.", 2, 2));
        assert!(p.forward && !p.backward && p.aggregate == 2);
        // The any-element entry keeps the name without the dot and the ignored contents.
        assert_eq!((m.entries[3].element.as_str(), m.entries[3].style.as_str(), m.entries[3].mode, m.entries[3].aggregate), ("", "quote", 2, 0));
        let rules = m.scrub_rules();
        assert!(rules.contains("\x1ces|~quote\x1f~\x1ces|~quote\x1f~1~-1~\n"), "{rules:?}");
        // A block that says nothing of it keeps its paragraphs apart; one with both flags joins them with a line code.
        assert!(!rules.contains("h1"), "{rules:?}");
        let joined = StyleMap::from_text("BuiltIn \"heading 1\"\n{\n  MappedName = \"h1.\"\n  AggregateForward = IfSameName\n  AggregateBackward = IfSameName\n}\n").unwrap();
        assert_eq!(joined.scrub_rules(), "\x1cee|~h1.\x1f\x1ces|~h1.\x1f~\x1cl\x1f~\n");
    }

    #[test]
    fn forward_only_aggregation_rule_leaves_the_text_unchanged() {
        let entry = MapEntry {
            element: "p".into(),
            style: "x".into(),
            aggregate: 2,
            level: 3,
            forward: true,
            ..MapEntry::default()
        };
        let rules = StyleMap { entries: vec![entry], xml_form: false }.scrub_rules();
        assert_eq!(rules, "\x1cee|~x\x1f\x1ces|~x\x1f\x1chl3\x1f~\x1cee|~x\x1f\x1ces|~x\x1f\x1chl3\x1f~\n");
        let text = b"\x1cee~x\x1f\x1ces~x\x1f\x1chl3\x1ftext".to_vec();
        let mut script = crate::rule_script::RuleScript::from_bytes(rules.as_bytes(), None).unwrap();
        assert_eq!(script.run(&text).unwrap(), text);
    }
}
