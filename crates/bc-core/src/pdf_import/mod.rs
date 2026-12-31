//! PDF import: the PDF front end (the import step and table finder, run with the values the Global PDF Options
//! give, spec 29), followed by the steps the import recipe runs after it (character mapping, letter and accent
//! composition, and the final text clean-up). The Han step is not run: it starts in state 1 unless its text holds a
//! character U+3400 to U+9FFF (import_chain::han_start_state), and the character mapping before it has made every
//! such character "*", so it would pass the text through unchanged.
//!
//! A tagged PDF (its catalog's MarkInfo says Marked and it has a structure tree) is read through the structure tree:
//! each element's text is the text drawn inside its marked content, and the element's tag gives the codes around it.
//! Any other PDF, and a tagged one whose tree gives no text, is "scraped": the characters of each page are laid out
//! into lines and boxes (layout.rs, pdfminer's analysis), each box becomes a paragraph, and ledger tables are found
//! (table.rs). PDF text comes from the vendored pdf-extract. A page with no text that draws a picture (a scanned
//! page) is read by text recognition (ocr.rs, plan line D10) when the caller gives an OCR engine, and its words go
//! through the same scrape path.
//!
//! The result is running text with codes marked 0x1C ... 0x1F (doctext::OPEN and CLOSE), as a document holds it.

pub mod layout;
pub mod look;
pub mod ocr;
pub mod table;

use std::collections::{HashMap, HashSet};

use pdf_extract::{Dictionary, Document, Object, ObjectId, OutputDev, OutputError, Transform};

use crate::doctext::{CLOSE, OPEN};
use layout::{Char, LaParams, Layout, Node, Rect};
use table::TableFinder;

/// The Global PDF Options values the importer uses (spec 29 section 2): the stored values are thousandths, here as
/// the numbers the script receives.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PdfOptions {
    /// Read tagged PDFs through their structure tree (PDF/A in the dialog).
    pub allow_tagged: bool,
    /// Bands at the top and bottom of each page left out, in points.
    pub header_height: f64,
    pub footer_height: f64,
    pub header: look::Band,
    pub footer: look::Band,
    /// Find ledger tables on pages read by their layout.
    pub detect_ledgers: bool,
    /// Rows of dots to a page number become the code for guide dots.
    pub fix_leader_dots: bool,
    /// Lines in larger letters than the text's are headings.
    pub heading_hints: bool,
    pub retain_bold: bool,
    pub retain_italic: bool,
    pub retain_underline: bool,
    pub la: LaParams,
}

impl Default for PdfOptions {
    fn default() -> Self {
        PdfOptions {
            allow_tagged: true,
            header_height: 0.0,
            footer_height: 0.0,
            header: look::Band::default(),
            footer: look::Band::default(),
            detect_ledgers: true,
            fix_leader_dots: true,
            heading_hints: true,
            retain_bold: true,
            retain_italic: true,
            retain_underline: true,
            la: LaParams::default(),
        }
    }
}

fn code(text: &str) -> String {
    format!("{OPEN}{text}{CLOSE}")
}

/// What a structure tag becomes: codes before, codes after, and whether it starts a table level (spec 29 4a).
fn tag_markup(tag: &str, styles: &HashSet<String>) -> (String, String, bool) {
    let style = |long: &str, short: &str| {
        let name = if styles.contains(long) { long } else { short };
        (code(&format!("es~{name}")), code(&format!("ee~{name}")), false)
    };
    match tag {
        "H1" | "Title" | "Subtitle" => style("H1-HeadingCentered.", "h1."),
        "H2" => style("H2-HeadingCell5.", "h2."),
        "H3" => style("H3-HeadingCell7.", "h3."),
        "P" | "NormalParagraphStyle" => style("B-BodyText.", "para."),
        "Article" | "Figure" | "Lbl" | "LBody" | "Link" | "NonStruct" | "Span" | "Story" => (String::new(), String::new(), false),
        "LI" | "TOCI" => (String::new(), code("l"), false),
        "Table" => (code("htbs"), code("htbe"), true),
        "TD" | "TH" => (String::new(), code(">"), true),
        "TR" => (String::new(), code("<"), true),
        other => {
            let t = other.to_lowercase();
            (code(&format!("es~{t}")), code(&format!("ee~{t}")), false)
        }
    }
}

/// The tags the map of codes has.
const TAGS: [&str; 21] = [
    "H1", "H2", "H3", "P", "NormalParagraphStyle", "Title", "Subtitle", "Article", "Figure", "Lbl", "LBody", "Link", "NonStruct", "Span",
    "Story", "LI", "TOCI", "Table", "TD", "TH", "TR",
];

fn in_map(tag: &str) -> bool {
    TAGS.contains(&tag)
}

/// The map of codes as a custom script is given it (spec 29 section 4): each tag with the codes before and after its
/// text and whether it starts a table level.
pub fn element_map(styles: &[String]) -> Vec<(&'static str, (String, String, bool))> {
    let styles = styles.iter().cloned().collect();
    TAGS.iter().map(|&t| (t, tag_markup(t, &styles))).collect()
}

/// map_elem_name_to_markup: inside a table, a tag of the map that does not start a table level gives no codes.
fn markup(tag: &str, table_depth: i32, styles: &HashSet<String>) -> (String, String, bool) {
    let m = tag_markup(tag, styles);
    if in_map(tag) && table_depth > 0 && !m.2 {
        return (String::new(), String::new(), false);
    }
    m
}

// ------------------------------------------------------------------ reading the pages

/// One page as the importer needs it.
struct Page {
    object: ObjectId,
    /// The page's own characters (not those of figures), in device space from (0, 0).
    chars: Vec<Char>,
    /// The characters of its figures, which stand for its text when it has none of its own.
    figures: Vec<Char>,
    /// The page box from (0, 0).
    bbox: Rect,
    /// The level lines and thin bars drawn on it, which may underline words.
    rules: Vec<Rect>,
    /// Whether the page has characters the PDF gives no letters for.
    unknown: bool,
    /// Whether its words were read by text recognition.
    recognised: bool,
}

/// The output device: characters with their boxes per page, and the text of each marked-content id.
struct Collector {
    pages: Vec<Page>,
    page_ids: Vec<(ObjectId, Rect, i64)>,
    ctm: [f64; 6],
    /// The figures (form XObjects) the text is in now, and whether each stands apart from the page's text: one that covers
    /// half of the page or more is the page itself (BrailleCraft's own; pdfminer leaves out every one).
    figures: Vec<bool>,
    /// The text of each (page, MCID), as the tagged device collects it.
    spans: Spans,
    mcid: Option<i64>,
    /// The style of the font in force, and its name.
    style: u8,
    font: String,
}

/// The text of each marked content of a page: its characters, each with its style.
type Spans = HashMap<(ObjectId, i64), Vec<Drawn>>;

struct Drawn {
    text: String,
    style: u8,
    /// Its place among the page's own characters (a figure's have none).
    at: Option<usize>,
}

impl Collector {
    /// A character, for the marked content it is in and for its page.
    fn character(&mut self, char: &str, rect: impl Fn(&[f64; 6]) -> Rect, size: f64, style: u8, vertical: bool) {
        // The signs of a font of signs (Symbol, Wingdings); a piece of a tall bracket may be nothing.
        let sign = crate::sign_fonts::text(&self.font, char);
        if sign.as_deref() == Some("") {
            return;
        }
        let char = sign.as_deref().unwrap_or(char);
        let own = !self.figures.contains(&true);
        let Some(page) = self.pages.last_mut() else { return };
        page.unknown |= matches!(char, "" | "\0") && (self.mcid.is_some() || own);
        // The tagged device adds every character to the current MCID's text, figures included.
        if let Some(s) = self.mcid.and_then(|m| self.spans.get_mut(&(page.object, m))) {
            s.push(Drawn { text: char.to_string(), style, at: own.then_some(page.chars.len()) });
        }
        let list = if own { &mut page.chars } else { &mut page.figures };
        list.push(Char { rect: rect(&self.ctm), text: char.to_string(), vertical, size, style });
    }

    /// A drawn line or bar from one corner to the other, in the page's own space.
    fn rule(&mut self, ctm: &Transform, a: (f64, f64), b: (f64, f64)) {
        let m = [ctm.m11, ctm.m12, ctm.m21, ctm.m22, ctm.m31, ctm.m32];
        let Some(page) = self.pages.last_mut().filter(|_| !self.figures.contains(&true)) else { return };
        let r = boxed(&self.ctm, apply(&m, a.0, a.1), apply(&m, b.0, b.1));
        if r.height() <= 3.0 && r.width() >= 3.0 {
            page.rules.push(r);
        }
    }

    /// The lines of a painted path that are level: bars, and lines from point to point.
    fn rules_of(&mut self, ctm: &Transform, path: &pdf_extract::Path) {
        use pdf_extract::PathOp::*;
        let mut from = (0.0, 0.0);
        for op in &path.ops {
            match *op {
                Rect(x, y, w, h) => self.rule(ctm, (x, y), (x + w, y + h)),
                MoveTo(x, y) => from = (x, y),
                LineTo(x, y) => {
                    self.rule(ctm, from, (x, y));
                    from = (x, y);
                }
                CurveTo(_, _, _, _, x, y) => from = (x, y),
                Close => {}
            }
        }
    }
}

/// The box between two points, moved by a matrix.
fn boxed(m: &[f64; 6], p0: (f64, f64), p1: (f64, f64)) -> Rect {
    let (ax, ay) = apply(m, p0.0, p0.1);
    let (bx, by) = apply(m, p1.0, p1.1);
    Rect::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
}

/// The style of text with this matrix: letters leaned over by it are slanted ones.
fn leaned(style: u8, m: &[f64; 6]) -> u8 {
    if m[1] == 0.0 && m[2].abs() > 0.1 * m[3].abs() { style | look::ITALIC } else { style }
}

fn apply(m: &[f64; 6], x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

impl OutputDev for Collector {
    fn begin_page(&mut self, _page_num: u32, _media_box: &pdf_extract::MediaBox, _art: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        let (object, mb, rotate) = self.page_ids[self.pages.len()];
        // pdfminer's page matrix: the media box to (0, 0), turned by the page's rotation.
        let (x0, y0, x1, y1) = (mb.x0, mb.y0, mb.x1, mb.y1);
        self.ctm = match rotate {
            90 => [0.0, -1.0, 1.0, 0.0, -y0, x1],
            180 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
            270 => [0.0, 1.0, -1.0, 0.0, y1, -x0],
            _ => [1.0, 0.0, 0.0, 1.0, -x0, -y0],
        };
        let (a, b) = (apply(&self.ctm, x0, y0), apply(&self.ctm, x1, y1));
        let bbox = Rect::new(0.0, 0.0, (a.0 - b.0).abs(), (a.1 - b.1).abs());
        self.pages.push(Page { object, chars: Vec::new(), figures: Vec::new(), bbox, rules: Vec::new(), unknown: false, recognised: false });
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        if let Some(page) = self.pages.last_mut() {
            let figures = std::mem::take(&mut page.figures);
            if page.chars.iter().all(|c| c.text.trim().is_empty()) {
                // In place after the page's own, which the marked contents name by their number.
                page.chars.extend(figures);
            }
        }
        Ok(())
    }
    fn output_character(&mut self, trm: &Transform, width: f64, spacing: f64, font_size: f64, char: &str) -> Result<(), OutputError> {
        self.output_glyph(trm, width, spacing, font_size, 0.0, char)
    }
    fn output_glyph(&mut self, trm: &Transform, width: f64, _spacing: f64, font_size: f64, descent: f64, char: &str) -> Result<(), OutputError> {
        // pdfminer's LTChar box: (0, descent) to (advance, descent + size) in text space, which the text rendering
        // matrix (holding the rise and horizontal scaling already) takes to user space; then the page matrix.
        let d = descent * font_size;
        let m = [trm.m11, trm.m12, trm.m21, trm.m22, trm.m31, trm.m32];
        let (p0, p1) = (apply(&m, 0.0, d), apply(&m, width * font_size, d + font_size));
        let style = leaned(self.style, &m);
        self.character(char, |page| boxed(page, p0, p1), (font_size * m[2].hypot(m[3])).abs(), style, false);
        Ok(())
    }
    fn output_glyph_vertical(&mut self, trm: &Transform, _width: f64, font_size: f64, bbox: [f64; 4], char: &str) -> Result<(), OutputError> {
        // The box the reader gives in text space (pdfminer's LTChar box of a vertical font), to the page.
        let m = [trm.m11, trm.m12, trm.m21, trm.m22, trm.m31, trm.m32];
        let (p0, p1) = (apply(&m, bbox[0], bbox[1]), apply(&m, bbox[2], bbox[3]));
        self.character(char, |page| boxed(page, p0, p1), (font_size * m[2].hypot(m[3])).abs(), self.style, true);
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn text_look(&mut self, bold: bool, slanted: bool) -> Result<(), OutputError> {
        self.style = if bold { look::BOLD } else { 0 } | if slanted { look::ITALIC } else { 0 };
        Ok(())
    }
    fn text_font(&mut self, name: &str) -> Result<(), OutputError> {
        self.font.clear();
        self.font.push_str(name);
        Ok(())
    }
    fn stroke(&mut self, ctm: &Transform, _: &pdf_extract::ColorSpace, _: &[f64], path: &pdf_extract::Path) -> Result<(), OutputError> {
        self.rules_of(ctm, path);
        Ok(())
    }
    fn fill(&mut self, ctm: &Transform, _: &pdf_extract::ColorSpace, _: &[f64], path: &pdf_extract::Path) -> Result<(), OutputError> {
        self.rules_of(ctm, path);
        Ok(())
    }
    fn begin_marked_content(&mut self, _tag: &str, mcid: Option<i64>) -> Result<(), OutputError> {
        // Only an MCID changes the current one; it stays in force after EMC.
        if let (Some(m), Some(page)) = (mcid, self.pages.last()) {
            self.mcid = Some(m);
            self.spans.insert((page.object, m), Vec::new());
        }
        Ok(())
    }
    fn begin_figure(&mut self, matrix: &Transform, bbox: Option<[f64; 4]>) -> Result<(), OutputError> {
        let m = [matrix.m11, matrix.m12, matrix.m21, matrix.m22, matrix.m31, matrix.m32];
        let whole = bbox.zip(self.pages.last()).is_some_and(|(b, page)| {
            // The box's four corners, as the matrix may turn it.
            let corners = [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])].map(|(x, y)| {
                let (x, y) = apply(&m, x, y);
                apply(&self.ctm, x, y)
            });
            let side = |at: fn(&(f64, f64)) -> f64, end: f64| {
                let (low, high) = corners.iter().map(at).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
                (high.min(end) - low.max(0.0)).max(0.0)
            };
            side(|c| c.0, page.bbox.width()) * side(|c| c.1, page.bbox.height()) >= 0.5 * page.bbox.width() * page.bbox.height()
        });
        self.figures.push(!whole);
        Ok(())
    }
    fn end_figure(&mut self) -> Result<(), OutputError> {
        self.figures.pop();
        Ok(())
    }
}

fn number(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(pdf_extract::real_f64(*r)),
        _ => None,
    }
}

/// A page attribute, inherited from the page tree.
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut d = page;
    for _ in 0..64 {
        if let Ok(o) = d.get(key) {
            return Some(match o {
                Object::Reference(r) => doc.get_object(*r).ok()?,
                o => o,
            });
        }
        d = doc.get_dictionary(d.get(b"Parent").ok()?.as_reference().ok()?).ok()?;
    }
    None
}

fn read_pages(doc: &Document) -> Result<Collector, String> {
    let mut page_ids = Vec::new();
    for (_, id) in doc.get_pages() {
        let page = doc.get_dictionary(id).map_err(|e| e.to_string())?;
        let mb: Vec<f64> = match inherited(doc, page, b"MediaBox") {
            Some(Object::Array(a)) => a.iter().filter_map(number).collect(),
            _ => Vec::new(),
        };
        let mb = if mb.len() == 4 { Rect::new(mb[0], mb[1], mb[2], mb[3]) } else { Rect::new(0.0, 0.0, 612.0, 792.0) };
        let rotate = inherited(doc, page, b"Rotate").and_then(number).map_or(0, |r| ((r as i64) + 360).rem_euclid(360));
        page_ids.push((id, mb, rotate));
    }
    let mut c = Collector { pages: Vec::new(), page_ids, ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], figures: Vec::new(), spans: HashMap::new(), mcid: None, style: 0, font: String::new() };
    pdf_extract::output_doc(doc, &mut c).map_err(|e| format!("{e:?}"))?;
    for p in &mut c.pages {
        look::underline(&mut p.chars, &std::mem::take(&mut p.rules));
    }
    // The marked contents' characters have the underlines too.
    let places: HashMap<ObjectId, usize> = c.pages.iter().enumerate().map(|(i, p)| (p.object, i)).collect();
    for ((page, _), drawn) in &mut c.spans {
        let chars = &c.pages[places[page]].chars;
        for d in drawn {
            d.style = d.at.map_or(d.style, |i| chars[i].style);
        }
    }
    Ok(c)
}

// ------------------------------------------------------------------ the tagged path

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(r) => doc.get_object(*r).unwrap_or(o),
        o => o,
    }
}

/// iterable_children: the K entry as a list of children (a single child as one).
fn children(d: &Dictionary) -> Vec<Object> {
    match d.get(b"K") {
        Ok(Object::Array(a)) => a.clone(),
        Ok(o) => vec![o.clone()],
        Err(_) => Vec::new(),
    }
}

struct Tagged<'a> {
    doc: &'a Document,
    spans: &'a Spans,
    styles: &'a HashSet<String>,
    /// The styles that become emphasis codes.
    kept: u8,
    /// The document's own tags and what each stands for (the tree's RoleMap).
    roles: Option<&'a Dictionary>,
}

impl Tagged<'_> {
    /// The tag an element's own name stands for, by the RoleMap; a tag of the map of codes is what it is. (BrailleCraft's
    /// own: LibreOffice names an element by its paragraph style, "Text body", and maps it to P.)
    fn role(&self, name: &[u8]) -> String {
        // "Heading 1", which LibreOffice maps to P in some files.
        let words = String::from_utf8_lossy(name).to_lowercase();
        if let Some(n @ ("1" | "2" | "3" | "4" | "5" | "6")) = words.strip_prefix("heading").map(str::trim) {
            return format!("H{n}");
        }
        let mut tag = name.to_vec();
        for _ in 0..8 {
            if in_map(&String::from_utf8_lossy(&tag)) {
                break;
            }
            match self.roles.and_then(|r| r.get(&tag).ok()) {
                Some(Object::Name(n)) if *n != tag => tag = n.clone(),
                _ => break,
            }
        }
        String::from_utf8_lossy(&tag).into_owned()
    }

    /// convert_tag: an element's codes and text, and whether it has any text (spaces do not count).
    fn convert(&self, elemref: &Object, pg: Option<ObjectId>, table_depth: i32) -> (String, bool) {
        // Only a reference resolves; anything else gives nothing.
        let elem = match elemref {
            Object::Reference(r) => match self.doc.get_object(*r) {
                Ok(o) => o,
                Err(_) => return (String::new(), false),
            },
            _ => return (String::new(), false),
        };
        if let Object::Array(list) = elem {
            let mut out = String::new();
            let mut any = false;
            for child in list {
                let (m, t) = self.convert(child, pg, table_depth);
                if t {
                    out.push_str(&m);
                    any = true;
                }
            }
            return (out, any);
        }
        let Object::Dictionary(d) = elem else { return (String::new(), false) };
        // An object reference (OBJR) leads to an annotation or an XObject, which has no text here.
        if d.get(b"Obj").is_ok() && matches!(d.get(b"Type"), Ok(Object::Name(n)) if n.as_slice() == b"OBJR") {
            return (String::new(), false);
        }
        let page = match d.get(b"Pg") {
            Ok(Object::Reference(r)) => Some(*r),
            _ => pg,
        };
        let tag = match d.get(b"S") {
            Ok(Object::Name(n)) => Some(self.role(n)),
            _ => None,
        };
        let (mut out, end, starts_table) = tag.as_ref().map_or_else(Default::default, |t| markup(t, table_depth, self.styles));
        let mut any = false;
        for child in children(d) {
            let (m, t) = match &child {
                // The parent's own page is passed on, not the one this element names.
                Object::Reference(_) => self.convert(&child, pg, table_depth + i32::from(starts_table)),
                Object::Integer(mcid) => {
                    let mut s = look::Styled::default();
                    let mut t = false;
                    for d in page.and_then(|p| self.spans.get(&(p, *mcid))).into_iter().flatten() {
                        s.push(&d.text, d.style & self.kept);
                        t |= d.text.chars().any(|c| c != ' ');
                    }
                    (s.finish(), t)
                }
                _ => (String::new(), false),
            };
            if t {
                out.push_str(&m);
                any = true;
            }
        }
        if any {
            out.push_str(&end);
            if tag.is_some_and(|t| t.starts_with('H') || matches!(t.as_str(), "Title" | "Subtitle")) {
                out = plain_heading(&out);
            }
            (out, true)
        } else {
            (String::new(), false)
        }
    }
}

/// A heading's text without a style that all its words have: its place says it is a heading.
fn plain_heading(text: &str) -> String {
    let mut out = text.to_string();
    for name in ["b", "i", "u"] {
        let (start, end) = (code(&format!("fts~{name}")), code(&format!("fte~{name}")));
        let (mut styled, mut outside, mut in_code) = (false, false, false);
        let mut rest = out.as_str();
        while let Some(c) = rest.chars().next() {
            if rest.starts_with(&start) {
                styled = true;
            } else if rest.starts_with(&end) {
                styled = false;
            }
            match c {
                OPEN => in_code = true,
                CLOSE => in_code = false,
                c => outside |= !in_code && !styled && c.is_alphanumeric(),
            }
            rest = &rest[c.len_utf8()..];
        }
        if !outside {
            out = out.replace(&start, "").replace(&end, "");
        }
    }
    out
}

/// The text of a tagged PDF, or None when the file is not read as tagged or its tree gives no text.
fn convert_tagged(doc: &Document, spans: &Spans, styles: &HashSet<String>, kept: u8) -> Option<String> {
    let catalog = doc.catalog().ok()?;
    // MarkInfo must be given in the catalog itself, with Marked true; the tree root must be a reference.
    let marked = matches!(catalog.get(b"MarkInfo"), Ok(Object::Dictionary(m)) if matches!(m.get(b"Marked"), Ok(Object::Boolean(true))));
    if !marked {
        return None;
    }
    let root = match catalog.get(b"StructTreeRoot") {
        Ok(Object::Reference(r)) => doc.get_dictionary(*r).ok()?,
        _ => return None,
    };
    let roles = match root.get(b"RoleMap").map(|r| resolve(doc, r)) {
        Ok(Object::Dictionary(r)) => Some(r),
        _ => None,
    };
    let t = Tagged { doc, spans, styles, kept, roles };
    let mut out = String::new();
    let mut any = false;
    for kref in children(root) {
        let Object::Reference(r) = kref else { return None };
        let Ok(k) = doc.get_object(r) else { return None };
        let Object::Dictionary(k) = resolve(doc, k) else { continue };
        for elemref in children(k) {
            let (m, has) = t.convert(&elemref, None, 0);
            if has && !m.is_empty() {
                out.push_str(&m);
                any = true;
            }
        }
    }
    any.then_some(out)
}

// ------------------------------------------------------------------ the scrape path

struct Scraper<'a> {
    layout: &'a Layout,
    tables: &'a TableFinder<'a>,
    header: Rect,
    footer: Rect,
    done: HashSet<usize>,
    styles: &'a HashSet<String>,
    headings: &'a look::Headings,
    /// The styles that become emphasis codes.
    kept: u8,
    /// The page's words were recognised: they have no spaces at the ends of their lines to say where a paragraph goes on.
    recognised: bool,
    out: &'a mut String,
}

impl Scraper<'_> {
    fn item(&mut self, n: Node) {
        match n {
            Node::Box(b) => {
                // The lines outside the head and the foot; those of one heading, or of the text, together.
                let (header, footer) = (self.header, self.footer);
                let outside = |l: &&usize| {
                    let r = self.layout.lines[**l].rect;
                    self.tables.table_of[**l].is_some() || !(r.is_voverlap(&header) || r.is_voverlap(&footer))
                };
                let lines: Vec<usize> = self.layout.boxes[b].lines.iter().filter(outside).copied().collect();
                let level = |l: usize| if self.tables.table_of[l].is_some() { 0 } else { self.headings.level(self.layout, l) };
                let runs: Vec<(usize, Vec<usize>)> = lines.chunk_by(|&a, &b| level(a) == level(b)).map(|run| (level(run[0]), run.to_vec())).collect();
                let column = self.column(b, &lines);
                for (level, run) in runs {
                    self.run((self.box_ink(b), column), level, &run);
                }
            }
            Node::Group(g) => {
                for k in 0..self.layout.group_store[g].members.len() {
                    self.item(self.layout.group_store[g].members[k]);
                }
            }
        }
    }

    /// The place of a line's letters: the spaces at its end take no room.
    fn ink(&self, line: usize) -> Rect {
        let line = &self.layout.lines[line];
        let chars = line.items.iter().filter_map(|i| if let layout::LineItem::Char(c) = i { Some(&self.layout.chars[*c]) } else { None });
        chars.filter(|c| !c.text.trim().is_empty()).map(|c| c.rect).reduce(|a, b| a.union(&b)).unwrap_or(line.rect)
    }

    fn box_ink(&self, b: usize) -> Rect {
        let b = &self.layout.boxes[b];
        b.lines.iter().map(|&l| self.ink(l)).reduce(|a, b| a.union(&b)).unwrap_or(b.rect)
    }

    /// The column a box stands in, for the room its lines have. The box is as wide as its longest line, so where some of its lines end by
    /// themselves (an address, a list), that longest one may too: its room is then that of the column, the boxes that
    /// begin at the same place, unless other text stands beside the box.
    fn column(&self, b: usize, lines: &[usize]) -> Rect {
        let whole = self.box_ink(b);
        let wrapped = lines.windows(2).filter(|w| self.goes_on(whole, w[0], w[1]).is_some()).count();
        if lines.len() < 2 || (lines.len() > 2 && wrapped == lines.len() - 1) {
            return whole;
        }
        let others = || (0..self.layout.boxes.len()).filter(|&o| !self.layout.boxes[o].lines.is_empty()).map(|o| self.box_ink(o));
        if others().any(|o| o.x0 >= whole.x1 - 1.0 && o.is_voverlap(&whole)) {
            return whole;
        }
        let near = self.layout.lines[lines[0]].rect.height();
        let x1 = others().filter(|o| (o.x0 - whole.x0).abs() < near).fold(whole.x1, |x, o| x.max(o.x1));
        Rect { x1, ..whole }
    }

    /// Lines of a box as a heading of a level, or as a paragraph (level 0).
    fn run(&mut self, (own, column): (Rect, Rect), level: usize, lines: &[usize]) {
        let (start, end, _) = markup(["P", "H1", "H2", "H3"][level], 0, self.styles);
        let mut s = look::Styled::default();
        let mut text = String::new();
        for (k, &l) in lines.iter().enumerate() {
            if let Some(t) = self.tables.table_of[l] {
                text.push_str(&std::mem::take(&mut s).finish());
                if self.done.insert(t) {
                    text.push_str(&self.table(t));
                }
                continue;
            }
            let across = self.recognised || !self.layout.lines[l].vertical;
            let next = lines.get(k + 1).filter(|n| across && self.tables.table_of[**n].is_none());
            self.line(
                &mut s,
                l,
                next.map(|&next| {
                    // A line that begins with a small letter goes on from the one before, however narrow the box is.
                    let small = self.layout.line_text(next).trim_start().starts_with(char::is_lowercase);
                    let text = self.layout.line_text(l);
                    let text = text.trim_end();
                    // One as long as a line of a book that stops in the middle of a sentence does so too, a little short
                    // of the edge.
                    let mid = small && text.chars().count() >= 55 && text.ends_with(|c: char| c.is_alphabetic() || c == ',');
                    self.goes_on(if small { own } else { column }, l, next).or(mid.then_some(" "))
                }),
            );
        }
        text.push_str(&s.finish());
        self.out.push_str(&start);
        self.out.push_str(&if level > 0 { plain_heading(&text) } else { text });
        self.out.push_str(&end);
    }

    /// Whether a line goes on in the next, that one's first word having had no room left at its end, and with what
    /// between the two; None when it ends there.
    fn goes_on(&self, whole: Rect, line: usize, next: usize) -> Option<&'static str> {
        let text = |l: usize| self.layout.line_text(l);
        let last = text(line).trim_end().chars().next_back();
        let next_first = text(next).trim_start().chars().next();
        let next = &self.layout.lines[next];
        // A Chinese or Japanese character is a word by itself, with no space before it.
        let alone = next_first.is_some_and(look::no_spaces);
        let chars = next.items.iter().map_while(|i| if let layout::LineItem::Char(c) = i { Some(&self.layout.chars[*c]) } else { None });
        // A space that parts no lines (U+00A0) is within the word.
        let blank = |c: &&Char| c.text != "\u{a0}" && c.text.trim().is_empty();
        let word = chars.skip_while(blank).take_while(|c| !blank(c)).take(if alone { 1 } else { usize::MAX });
        let word = word.map(|c| c.rect).reduce(|a, b| a.union(&b)).map_or(0.0, |r| r.width());
        // Beside the word, the space before it: about a third of the line's height.
        let space = if alone { 0.0 } else { next.rect.height() / 3.0 };
        // A line in the middle has room on both of its sides.
        let own = self.ink(line);
        let (left, right) = (own.x0 - whole.x0, whole.x1 - own.x1);
        let room = if left > space && (left - right).abs() < own.height() / 2.0 { left + right } else { right };
        // A word parted at a hyphen keeps it.
        (room < word + space).then_some(if last == Some('-') || (alone && last.is_some_and(look::no_spaces)) { "" } else { " " })
    }

    /// A line's words with their styles.
    fn words(&self, s: &mut look::Styled, l: usize) {
        for item in &self.layout.lines[l].items {
            match item {
                layout::LineItem::Char(i) => s.push(&self.layout.chars[*i].text, self.layout.chars[*i].style & self.kept),
                layout::LineItem::Anno(a) => s.push(a, 0),
            }
        }
    }

    /// A line and what ends it: `next` is what `goes_on` says of the line after it, None where there is none.
    fn line(&self, s: &mut look::Styled, l: usize, next: Option<Option<&str>>) {
        self.words(s, l);
        let text = self.layout.line_text(l);
        let c: Vec<char> = text.chars().collect();
        let tail = s.tail();
        if let Some(next) = next {
            *tail = match next {
                Some(between) if !look::has_leader(&text) => between.into(),
                _ => code("l"),
            };
        } else if c.last() == Some(&'\n') && (c.len() < 2 || c[c.len() - 2] != ' ') {
            // A line that does not end in a space ends with a line break code.
            *tail = tail.replace('\n', &code("l"));
        }
    }

    fn table(&self, t: usize) -> String {
        let mut out = code("htbs");
        for (r, row) in self.tables.tables[t].rows.iter().enumerate() {
            if r > 0 {
                out.push_str(&code("<"));
            }
            for (c, cell) in row.cells.iter().enumerate() {
                if c > 0 {
                    out.push_str(&code(">"));
                }
                let mut s = look::Styled::default();
                for &l in &cell.lines {
                    self.words(&mut s, l);
                }
                out.push_str(&s.finish());
            }
        }
        out.push_str(&code("htbe"));
        out
    }
}

/// Reads pages by their layout. `kept` are the styles that become emphasis codes.
fn scrape(pages: Vec<Page>, opts: &PdfOptions, styles: &HashSet<String>, kept: u8) -> String {
    let mut out = String::new();
    let mut pages: Vec<(Rect, bool, Layout)> = pages.into_iter().map(|p| (p.bbox, p.recognised, layout::analyze(&opts.la, p.bbox, p.chars))).collect();
    if opts.fix_leader_dots {
        for (.., layout) in &mut pages {
            look::join_leaders(layout);
        }
    }
    let headings = if opts.heading_hints { look::Headings::of(&pages.iter().map(|p| &p.2).collect::<Vec<_>>()) } else { look::Headings::none() };
    for (page, recognised, layout) in &pages {
        let header = look::band(layout, *page, opts.header_height, true, &opts.header);
        let footer = look::band(layout, *page, opts.footer_height, false, &opts.footer);
        let mut finder = TableFinder::new(layout, *page, header, footer);
        if opts.detect_ledgers {
            finder.find_ledgers();
        }
        let mut s = Scraper { layout, tables: &finder, header, footer, done: HashSet::new(), styles, headings: &headings, kept, recognised: *recognised, out: &mut out };
        for &g in layout.groups.as_deref().unwrap_or(&[]) {
            s.item(g);
        }
    }
    out
}

// ------------------------------------------------------------------ after the script

/// u8kdkc.sbt: a letter followed by combining marks becomes the one precomposed character whose decomposition it
/// is, where there is one.
pub(crate) fn compose(text: &str) -> String {
    use unicode_normalization::char::is_combining_mark;
    use unicode_normalization::UnicodeNormalization;
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let mut j = i + 1;
        while j < chars.len() && is_combining_mark(chars[j]) {
            j += 1;
        }
        let run: String = chars[i..j].iter().collect();
        if j > i + 1 {
            let nfc: Vec<char> = run.nfc().collect();
            if nfc.len() == 1 && nfc[0].to_string().nfkd().collect::<String>() == run {
                out.push(nfc[0]);
                i = j;
                continue;
            }
        }
        out.push_str(&run);
        i = j;
    }
    out
}

/// For checks against expected output: the text lines of one page (0-based) after layout analysis, in group order,
/// with their boxes.
pub fn page_lines(bytes: &[u8], opts: &PdfOptions, page: usize) -> Result<Vec<(Rect, String)>, String> {
    let doc = Document::load_mem(bytes).map_err(|e| e.to_string())?;
    let mut collected = read_pages(&doc)?;
    if page >= collected.pages.len() {
        return Err("no such page".into());
    }
    let p = collected.pages.swap_remove(page);
    let layout = layout::analyze(&opts.la, p.bbox, p.chars);
    Ok(table::group_lines(&layout).into_iter().map(|l| (layout.lines[l].rect, layout.line_text(l))).collect())
}

const PROTECTED: &str = crate::mark!("This PDF is protected by a password. Open it in its own program, remove the password, save it, and import it again.");

/// What [`import_with`] gives: the text in Unicode with codes marked 0x1C ... 0x1F, which
/// [`crate::import_chain::Recipe::Pdf`] makes a document's text, and how its scanned pages were read.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub text: String,
    pub ocr: ocr::Report,
}

/// Reads a PDF. `styles` are the names of the styles of the document the text goes into (they decide between the long
/// and short heading and paragraph style names). Its scanned pages are read with `reader` (bc-ocr's, asked only for scanned
/// pages). A PDF read through its structure tree is not recognised. `progress` is told
/// (pages read, scanned pages) before each scanned page and once at the end; when it answers false the pages not yet
/// read are left without text.
pub fn import_with(
    bytes: &[u8],
    opts: &PdfOptions,
    styles: &[String],
    reader: Option<ocr::Reader>,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Imported, String> {
    let styles: HashSet<String> = styles.iter().cloned().collect();
    // The PDF reader stops with a panic on some damaged files; that is reported as an error, not a crash.
    let run = crate::crash::guarded(|| -> Result<Imported, String> {
        let doc = Document::load_mem(bytes).map_err(|e| crate::tr!("This file could not be read as a PDF: {e}", e))?;
        // The reader tries the empty password; a file that needs another stays locked.
        if doc.trailer.has(b"Encrypt") {
            return Err(PROTECTED.into());
        }
        let mut collected = read_pages(&doc)?;
        let unknown = collected.pages.iter().enumerate().filter(|(_, p)| p.unknown).map(|(i, _)| i + 1).collect();
        let kept = look::kept_styles(opts, collected.pages.iter().flat_map(|p| &p.chars));
        let tagged = if opts.allow_tagged { convert_tagged(&doc, &collected.spans, &styles, kept) } else { None };
        let (text, report) = match tagged {
            Some(t) => (t, ocr::Report::default()),
            None => {
                let report = read_scanned(&doc, &mut collected.pages, reader, progress);
                (scrape(collected.pages, opts, &styles, kept), report)
            }
        };
        let text = if opts.fix_leader_dots { look::fix_leaders(&text) } else { text };
        Ok(Imported { text, ocr: ocr::Report { unknown, ..report } })
    });
    match run {
        Ok(r) => r,
        Err(_) => Err(crate::mark!("This PDF could not be read: the file is damaged or uses something the PDF reader does not handle.").into()),
    }
}

/// The 0-based pages with no text of their own that draw a picture: the pages text recognition reads.
fn scanned_pages(doc: &Document, pages: &[Page]) -> Vec<usize> {
    pages.iter().enumerate().filter(|(_, p)| p.chars.is_empty() && ocr::draws_picture(doc, p.object)).map(|(i, _)| i).collect()
}

/// The scanned pages of a PDF (0-based), the pages [`import_with`] asks its reader for: the web build reads them
/// with its text recognition module, fetched only when there are some.
pub fn scanned_page_list(bytes: &[u8], opts: &PdfOptions) -> Vec<usize> {
    crate::crash::guarded(|| {
        let Ok(doc) = Document::load_mem(bytes) else { return Vec::new() };
        let Ok(collected) = read_pages(&doc) else { return Vec::new() };
        if opts.allow_tagged && convert_tagged(&doc, &collected.spans, &HashSet::new(), 0).is_some() {
            return Vec::new();
        }
        scanned_pages(&doc, &collected.pages)
    })
    .unwrap_or_default()
}

/// Reads the scanned pages: each one's recognised words become its characters.
fn read_scanned(doc: &Document, pages: &mut [Page], reader: Option<ocr::Reader>, progress: &mut dyn FnMut(usize, usize) -> bool) -> ocr::Report {
    let scanned = scanned_pages(doc, pages);
    let mut report = ocr::Report::default();
    let numbers = |v: &[usize]| v.iter().map(|i| i + 1).collect::<Vec<_>>();
    let (Some(reader), false) = (reader, scanned.is_empty()) else {
        if !scanned.is_empty() {
            report.failed = Some(("text recognition is not available here.".into(), numbers(&scanned)));
        }
        return report;
    };
    let mut failed = Vec::new();
    let mut why = None;
    let total = scanned.len();
    for (n, &i) in scanned.iter().enumerate() {
        if !progress(n, total) {
            report.stopped = numbers(&scanned[n..]);
            break;
        }
        match reader(i) {
            Ok(words) if words.is_empty() => report.empty.push(i + 1),
            Ok(words) => {
                pages[i].chars = ocr::chars_of(words);
                pages[i].recognised = true;
                report.read.push(i + 1);
            }
            Err(e) => {
                failed.push(i + 1);
                why.get_or_insert(e);
            }
        }
    }
    if report.stopped.is_empty() {
        progress(total, total);
    }
    if let Some(why) = why {
        report.failed = Some((why, failed));
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_map_and_styles() {
        let none = HashSet::new();
        let bana: HashSet<String> = ["B-BodyText.".to_string()].into_iter().collect();
        assert_eq!(tag_markup("P", &none).0, "\u{1c}es~para.\u{1f}");
        assert_eq!(tag_markup("P", &bana).1, "\u{1c}ee~B-BodyText.\u{1f}");
        assert_eq!(tag_markup("Sect", &none).0, "\u{1c}es~sect\u{1f}");
        assert_eq!(markup("P", 1, &none), (String::new(), String::new(), false));
        assert_eq!(markup("TD", 1, &none).1, "\u{1c}>\u{1f}");
        // Not in the map: codes even inside a table.
        assert_eq!(markup("Sect", 1, &none).0, "\u{1c}es~sect\u{1f}");
    }

    #[test]
    fn steps_after_the_script() {
        let steps = |text: &str, language: u8| {
            let opt = crate::word::Options { han_auto: false, han_language: language, ..Default::default() };
            let got = crate::import_chain::run(text.as_bytes(), &crate::import_chain::Recipe::Pdf(opt, 0), &crate::import_chain::tests::Shipped);
            assert!(got.errors.is_empty(), "{:?}", got.errors);
            crate::internal::decode(&got.text)
        };
        assert_eq!(steps("\u{feff}cafe\u{301} a\u{200d}b \u{d4d}\u{200d}", 0), "café ab \u{d4d}\u{200d}");
        assert_eq!(steps("x\u{10fffd}y", 0), "x*y");
        assert_eq!(steps("\u{1c}es~para.\u{1f}“It’s” a\n b\u{1c}ee~para.\u{1f}", 0), "\u{1c}es~para.\u{1f}“It’s” a\n b\u{1c}ee~para.\u{1f}");
        // Chinese characters by the language: their Korean reading, or Pinyin.
        assert!(!steps("日本", 3).contains('*') && !steps("日本", 0).contains('*') && steps("日本", 3) != steps("日本", 0));
    }

    /// The scanned sample (one page, a 200-dot picture of a heading and two paragraphs, no text) read with the
    /// models packaging/ocr-models.sh puts in target/ocr-models.
    #[test]
    fn a_scanned_page_is_read_by_text_recognition() {
        let models = crate::paths::resource_dir("models", "target/ocr-models", bc_ocr::DETECTION_MODEL).expect("run packaging/ocr-models.sh target/ocr-models");
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/scanned.pdf")).unwrap();
        assert_eq!(scanned_page_list(&bytes, &PdfOptions::default()), [0]);
        assert_eq!(import(&bytes, &PdfOptions::default(), &[]).unwrap(), "", "without an engine the page has no text");
        let calls = std::cell::Cell::new(0);
        let mut reader = bc_ocr::reader(&bytes, || {
            calls.set(calls.get() + 1);
            bc_ocr::load_dir(&models).map(std::sync::Arc::new)
        });
        let mut told = Vec::new();
        let got = import_with(&bytes, &PdfOptions::default(), &[], Some(&mut reader), &mut |n, of| {
            told.push((n, of));
            true
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(told, [(0, 1), (1, 1)]);
        assert_eq!(got.ocr, ocr::Report { read: vec![1], ..Default::default() });
        // Recognition misreads a word now and then ("a" as "d"), and its arithmetic may differ by processor, so the
        // words are checked as a whole: nine in ten of them found, the heading first and the numbers last.
        let mut plain = String::new();
        let mut in_code = false;
        for c in got.text.chars() {
            match c {
                OPEN => in_code = true,
                CLOSE => {
                    in_code = false;
                    plain.push(' ');
                }
                c if !in_code => plain.push(c),
                _ => {}
            }
        }
        let norm = |s: &str| s.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        let read: Vec<String> = plain.split_whitespace().map(norm).filter(|w| !w.is_empty()).collect();
        let expected = "Reading Scanned Pages This page was printed and scanned so the file holds a picture of the page and no \
                        text BrailleCraft reads the words in the picture and turns them into text The second paragraph \
                        has a few more words in it with numbers such as 1993 and 42 to check that digits are read";
        let mut left = read.clone();
        let mut found = 0;
        let all: Vec<String> = expected.split_whitespace().map(norm).collect();
        for w in &all {
            if let Some(i) = left.iter().position(|r| r == w) {
                left.remove(i);
                found += 1;
            }
        }
        assert!(found * 10 >= all.len() * 9, "{found} of {} words in {plain:?}", all.len());
        let at = |w: &str| read.iter().position(|r| r == w);
        assert_eq!(at("reading"), Some(0), "{plain:?}");
        assert!(at("1993") > at("braillecraft") && at("42") > at("1993"), "{plain:?}");
        // The heading and the two paragraphs: three boxes, each a paragraph.
        assert_eq!(got.text.matches(&code("es~para.")).count(), 3, "{:?}", got.text);
        // Each runs on from line to line, with a line break only at its end.
        assert_eq!(got.text.matches(&code("l")).count(), 3, "{:?}", got.text);
    }

    /// A one-page PDF drawing `content` with Helvetica as /F1.
    fn one_page(content: &str) -> Vec<u8> {
        with_font(content, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    }

    fn with_font(content: &str, font: &str) -> Vec<u8> {
        with_objects(content, &[font])
    }

    /// As `with_font`, with objects of the font's own after it (6 0 and on).
    fn with_objects(content: &str, more: &[&str]) -> Vec<u8> {
        let mut objs = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ];
        objs.extend(more.iter().map(|o| o.to_string()));
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut at = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            at.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for a in at {
            out.extend_from_slice(format!("{a:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }

    /// A PDF whose page has text, and one whose page is blank, never ask for the engine.
    #[test]
    fn pages_with_text_or_nothing_are_not_recognised() {
        let mut reader = |_: usize| -> Result<Vec<ocr::Word>, String> { panic!("the reader was asked") };
        for (content, text) in [("BT /F1 12 Tf 72 700 Td (Some text) Tj ET", "Some text"), ("", "")] {
            let bytes = one_page(content);
            assert!(scanned_page_list(&bytes, &PdfOptions::default()).is_empty());
            let got = import_with(&bytes, &PdfOptions::default(), &[], Some(&mut reader), &mut |_, _| true).unwrap();
            assert_eq!(got.ocr, ocr::Report::default());
            assert!(got.text.contains(text), "{:?}", got.text);
        }
    }

    /// Without the models, the scanned page is named in the notice and the import goes on.
    #[test]
    fn missing_models_are_said_in_the_notice() {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/scanned.pdf")).unwrap();
        let mut reader = bc_ocr::reader(&bytes, || Err("no models".into()));
        let got = import_with(&bytes, &PdfOptions::default(), &[], Some(&mut reader), &mut |_, _| true).unwrap();
        assert_eq!(got.ocr.failed, Some(("no models".to_string(), vec![1])));
        assert_eq!(got.ocr.notice().unwrap(), "Page 1 had no text, and text recognition could not read it: no models");
    }

    fn import(bytes: &[u8], opts: &PdfOptions, styles: &[String]) -> Result<String, String> {
        import_with(bytes, opts, styles, None, &mut |_, _| true).map(|i| i.text)
    }

    #[test]
    fn a_font_with_a_named_character_map_is_read() {
        let font = |map: &str| format!("<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /{map} /DescendantFonts [<< /Subtype /CIDFontType2 >>] >>");
        for (map, codes) in [("UniJIS-UCS2-H", "65E5672C"), ("UniJIS-UTF16-H", "65E5672C"), ("90ms-RKSJ-H", "93FA967B"), ("GBK-EUC-H", "C8D5B1BE"), ("EUC-H", "C6FCCBDC"), ("ETen-B5-V", "A4E9A5BB"),
            // Maps of 7-bit codes, and the UTF-8 and UTF-32 ones.
            ("GB-H", "4855313E"), ("H", "467C4B5C"), ("KSC-V", "6C6D5C62"), ("UniJIS-UTF8-H", "E697A5E69CAC"), ("UniGB-UTF32-V", "000065E50000672C")] {
            let bytes = with_font(&format!("BT /F1 12 Tf 72 700 Td <{codes}> Tj ET"), &font(map));
            let got = import_with(&bytes, &PdfOptions::default(), &[], None, &mut |_, _| true).unwrap();
            assert!(got.text.contains("日本"), "{map}: {:?}", got.text);
            assert_eq!(got.ocr.notice(), None);
        }
        // Maps read from Adobe's files alone: older and extended Japanese sets, traditional Chinese in GB and CNS codes,
        // Korean Johab.
        for (map, codes) in [("78-H", "467C4B5C"), ("Ext-RKSJ-H", "93FA967B"), ("Add-V", "467C4B5C"), ("NWP-H", "467C4B5C"), ("GBT-H", "4855313E"), ("GBT-EUC-V", "C8D5B1BE"),
            ("CNS1-H", "454A465B"), ("CNS-EUC-H", "C5CAC6DB"), ("HKscs-B5-H", "A4E9A5BB"), ("KSC-Johab-H", "F17DE972"), ("KSCms-UHC-H", "ECEDDCE2"), ("UniAKR-UTF8-H", "E697A5E69CAC")] {
            let bytes = with_font(&format!("BT /F1 12 Tf 72 700 Td <{codes}> Tj ET"), &font(map));
            let got = import_with(&bytes, &PdfOptions::default(), &[], None, &mut |_, _| true).unwrap();
            assert!(got.text.contains("日本"), "{map}: {:?}", got.text);
        }
        // The font's own numbers with no map to Unicode: Adobe's collection, named by the font, gives the text.
        for (ordering, codes) in [("Japan1", "0CD40E8A"), ("GB1", "0CB00427"), ("CNS1", "02DA0349"), ("Korea1", "194013E3"), ("KR", "3DC53E43")] {
            let font = format!("<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /Identity-H /DescendantFonts [<< /Subtype /CIDFontType0 /CIDSystemInfo << /Registry (Adobe) /Ordering ({ordering}) /Supplement 0 >> >>] >>");
            let bytes = with_font(&format!("BT /F1 12 Tf 72 700 Td <{codes}> Tj ET"), &font);
            let got = import_with(&bytes, &PdfOptions::default(), &[], None, &mut |_, _| true).unwrap();
            assert!(got.text.contains("日本"), "{ordering}: {:?}", got.text);
        }
        // A named map's widths go by the collection's numbers: with 日 (3284) half as wide as the default, 本 set half
        // a width on follows at once, and set three quarters on is a word of its own.
        let narrow = "<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /H /DescendantFonts [<< /Subtype /CIDFontType0 /DW 1000 /W [3284 [500]] >>] >>";
        for (step, text) in [("6.2", "日本"), ("9.5", "日 本")] {
            let bytes = with_font(&format!("BT /F1 12 Tf 72 700 Td <467C> Tj {step} 0 Td <4B5C> Tj ET"), narrow);
            let got = import_with(&bytes, &PdfOptions::default(), &[], None, &mut |_, _| true).unwrap();
            assert!(got.text.contains(text), "{step}: {:?}", got.text);
        }
        // Codes without letters: the page is read, and the notice names it.
        let bytes = with_font("BT /F1 12 Tf 72 700 Td <00030004> Tj ET", &font("Identity-H"));
        let got = import_with(&bytes, &PdfOptions::default(), &[], None, &mut |_, _| true).unwrap();
        assert_eq!(got.ocr.unknown, vec![1]);
        assert!(got.ocr.notice().unwrap().contains("on page 1."));
    }

    /// A font of vertical writing (a -V map): the columns, drawn right to left, are read in that order, each from
    /// the top, whether they stand apart or close; the same text in the -H map stays three lines one under another.
    #[test]
    fn a_page_of_vertical_writing_is_read_in_its_columns() {
        let font = |map: &str| format!("<< /Type /Font /Subtype /Type0 /BaseFont /X /Encoding /{map} /DescendantFonts [<< /Subtype /CIDFontType0 /DW 1000 >>] >>");
        let hex = |t: &str| t.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>();
        let columns = ["吾輩は猫である。", "名前はまだ無い。", "どこで生れたか。"];
        for step in [18, 28] {
            let content: String = columns.iter().enumerate().map(|(i, c)| format!("1 0 0 1 {} 500 Tm <{}> Tj ", 300 - step * i as i32, hex(c))).collect();
            let bytes = with_font(&format!("BT /F1 14 Tf {content}ET"), &font("UniJIS-UCS2-V"));
            let got = import(&bytes, &PdfOptions::default(), &[]).unwrap();
            let at: Vec<usize> = columns.iter().map(|c| got.find(c).unwrap_or_else(|| panic!("{step}: {c} not in {got:?}"))).collect();
            assert!(at[0] < at[1] && at[1] < at[2], "{step}: {got:?}");
        }
        // Lines of horizontal writing, top to bottom.
        let content: String = columns.iter().enumerate().map(|(i, c)| format!("1 0 0 1 72 {} Tm <{}> Tj ", 500 - 20 * i, hex(c))).collect();
        let got = import(&with_font(&format!("BT /F1 14 Tf {content}ET"), &font("UniJIS-UCS2-H")), &PdfOptions::default(), &[]).unwrap();
        let at: Vec<usize> = columns.iter().map(|c| got.find(c).unwrap()).collect();
        assert!(at[0] < at[1] && at[1] < at[2], "{got:?}");
    }

    /// A Type 3 font's widths are in its own glyph space: with a matrix of 0.01, a width of 50 at size 10 is 5, so
    /// a letter placed 5.2 on follows at once, and one placed 7.5 after that is a word of its own.
    #[test]
    fn a_type_3_font_s_widths_go_by_its_matrix() {
        let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 100 100] /FontMatrix [0.01 0 0 0.01 0 0] /CharProcs << >> \
                    /Encoding << /Type /Encoding /Differences [65 /A /B /C] >> /FirstChar 65 /LastChar 67 /Widths [50 50 50] >>";
        let bytes = with_font("BT /F1 10 Tf 72 700 Td (A) Tj 5.2 0 Td (B) Tj 7.5 0 Td (C) Tj ET", font);
        let got = import(&bytes, &PdfOptions::default(), &[]).unwrap();
        assert!(got.contains("AB C"), "{got:?}");
    }

    /// A width the font does not list is its descriptor's MissingWidth.
    #[test]
    fn a_missing_width_is_the_font_descriptor_s() {
        let font = "<< /Type /Font /Subtype /TrueType /BaseFont /X /Encoding /WinAnsiEncoding /FirstChar 65 /LastChar 65 /Widths [500] \
                    /FontDescriptor << /Type /FontDescriptor /FontName /X /Flags 32 /MissingWidth 500 /Descent 200 >> >>";
        let bytes = with_font("BT /F1 10 Tf 72 700 Td (B) Tj 5.2 0 Td (A) Tj 7.5 0 Td (A) Tj ET", font);
        let got = import(&bytes, &PdfOptions::default(), &[]).unwrap();
        assert!(got.contains("BA A"), "{got:?}");
    }

    /// The Fonts, Headers and General settings on a page read by its layout: a larger line is a heading, bold and
    /// underlined words keep their style, the head is cut after its text, and each does nothing when it is off.
    #[test]
    fn the_look_of_a_page_goes_by_the_settings() {
        let bytes = one_page(
            "BT /F1 12 Tf 72 770 Td (Weekly Report) Tj ET BT /F1 20 Tf 72 720 Td (Apples) Tj ET \
             BT /F1 12 Tf 72 690 Td (Red ones are ) Tj 2 Tr (sweet) Tj 0 Tr ( and the green ones are not, as we all know.) Tj ET \
             BT /F1 12 Tf 72 660 Td (green) Tj ET \
             BT /F1 12 Tf 72 640 Td (Pears ........ 7) Tj ET 72 658 30.7 0.6 re f*",
        );
        let shown = |o: &PdfOptions| import(&bytes, o, &[]).unwrap().replace(OPEN, "[").replace(CLOSE, "]");
        let got = shown(&PdfOptions::default());
        assert!(got.contains("[es~h1.]Apples[l][ee~h1.]") && got.contains("are [fts~b]sweet[fte~b] and ") && got.contains("[fts~u]green[fte~u]") && got.contains("Pears[fr;p~\".]7") && got.contains("Weekly"), "{got}");
        let off = PdfOptions { heading_hints: false, retain_bold: false, retain_underline: false, fix_leader_dots: false, ..Default::default() };
        let got = shown(&off);
        assert!(!got.contains("h1.") && !got.contains("fts") && got.contains("Pears ........ 7"), "{got}");
        let head = |triggers: &[&str], required| PdfOptions {
            header_height: 90.0,
            header: look::Band { triggers: triggers.iter().map(|t| t.to_string()).collect(), required, ..Default::default() },
            ..Default::default()
        };
        let got = shown(&head(&["report"], false));
        assert!(!got.contains("Weekly") && got.contains("Apples"), "{got}");
        assert!(!shown(&head(&[], false)).contains("Apples"));
        assert!(shown(&head(&["monthly"], true)).contains("Weekly"));
    }

    /// Lines that end by themselves stay lines, wrapped ones run on, and two of one length are told by their column.
    #[test]
    fn short_lines_stay_apart_and_wrapped_ones_run_on() {
        let at = |y: i32, s: &str| format!("BT /F1 12 Tf 72 {y} Td ({s}) Tj ET ");
        let page = [
            at(740, "ISBN of the print book: 123 "),
            at(726, "ISBN of the braille one: 456 "),
            at(690, "This paragraph is as wide as the column and it runs on over "),
            at(676, "the end of the line, as text does. "),
            at(640, "The Press "),
            at(626, "1 Long Street and Some More of It "),
            at(612, "Town "),
        ]
        .concat();
        let got = import(&one_page(&page), &PdfOptions::default(), &[]).unwrap().replace(OPEN, "[").replace(CLOSE, "]");
        assert!(got.contains("book: 123[l]ISBN") && got.contains("on over the end") && got.contains("Press[l]1 Long") && got.contains("of It[l]Town"), "{got}");
    }

    /// The text of a form XObject that is the whole page, or all the page has, is the page's; a small one beside the
    /// page's own text is a figure, left out; a form that draws itself ends.
    #[test]
    fn a_page_drawn_through_a_form_is_read() {
        let file = |own: &str, size: &str| {
            let form = "BT /F1 12 Tf 10 20 Td (Inside) Tj ET /Fm Do";
            let form = format!("<< /Type /XObject /Subtype /Form /BBox [0 0 {size}] /Matrix [1 0 0 1 5 5] /Length {} >>\nstream\n{form}\nendstream", form.len());
            let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
            let resources = "<< /Font << /F1 5 0 R >> /XObject << /Fm 6 0 R >> >>";
            let page = with_objects(&format!("{own} q 1 0 0 1 0 0 cm /Fm Do Q"), &[font, &form, resources]);
            // The page's resources with the form, in as many bytes.
            let from = "/Resources << /Font << /F1 5 0 R >> >>";
            String::from_utf8(page).unwrap().replace(from, &format!("{:<width$}", "/Resources 7 0 R", width = from.len())).into_bytes()
        };
        let read = |own: &str, size: &str| import(&file(own, size), &PdfOptions::default(), &[]).unwrap();
        let own = "BT /F1 12 Tf 72 700 Td (Outside) Tj ET";
        assert!(read("", "100 50").contains("Inside"));
        let whole = read(own, "612 700");
        assert!(whole.contains("Inside") && whole.contains("Outside"), "{whole:?}");
        let figure = read(own, "100 50");
        assert!(!figure.contains("Inside") && figure.contains("Outside"), "{figure:?}");
    }

    /// A character whose text is its place in the Symbol font is the sign it shows.
    #[test]
    fn signs_of_the_symbol_font_are_read() {
        let map = "begincodespacerange <00> <FF> endcodespacerange 1 beginbfchar <B4> <F0B4> endbfchar";
        let map = format!("<< /Length {} >>\nstream\n{map}\nendstream", map.len());
        let font = "/Type /Font /Subtype /TrueType /BaseFont /ABCDEF+SymbolMT /FirstChar 180 /LastChar 180 /Widths [549]";
        for more in [" /ToUnicode 6 0 R", "", " /Encoding /WinAnsiEncoding"] {
            let font = format!("<< {font}{more} >>");
            let got = import(&with_objects("BT /F1 12 Tf 72 700 Td (\\264) Tj ET", &[&font, &map]), &PdfOptions::default(), &[]).unwrap();
            assert!(got.contains('×'), "{more}: {got:?}");
        }
    }

    #[test]
    fn a_missing_font_and_the_next_line_operators_do_not_stop_the_page() {
        let bytes = one_page("BT /F9 12 Tf 72 700 Td (lost) Tj /F1 12 Tf 14 TL (One) Tj (Two) ' 0 0 (Three) \" ET /Nothing gs /No Do 1 cm");
        let got = import(&bytes, &PdfOptions::default(), &[]).unwrap();
        for word in ["One", "Two", "Three"] {
            assert!(got.contains(word), "{got:?}");
        }
        assert!(!got.contains("lost"));
    }

    #[test]
    fn a_pdf_that_needs_a_password_says_so() {
        use pdf_extract::encryption::{EncryptionState, EncryptionVersion, Permissions};
        for (password, text) in [("secret", None), ("", Some("Some text"))] {
            let mut doc = Document::load_mem(&one_page("BT /F1 12 Tf 72 700 Td (Some text) Tj ET")).unwrap();
            doc.trailer.set("ID", Object::Array(vec![Object::string_literal(&b"0123456789abcdef"[..]), Object::string_literal(&b"0123456789abcdef"[..])]));
            let state = EncryptionState::try_from(EncryptionVersion::V2 { document: &doc, owner_password: "owner", user_password: password, key_length: 128, permissions: Permissions::all() }).unwrap();
            doc.encrypt(&state).unwrap();
            let mut bytes = Vec::new();
            doc.save_to(&mut bytes).unwrap();
            match (import(&bytes, &PdfOptions::default(), &[]), text) {
                (Ok(got), Some(text)) => assert!(got.contains(text), "{got:?}"),
                (got, _) => assert_eq!(got, Err(PROTECTED.to_string())),
            }
        }
    }

    #[test]
    fn not_a_pdf() {
        assert!(import(b"hello", &PdfOptions::default(), &[]).is_err());
    }
}
