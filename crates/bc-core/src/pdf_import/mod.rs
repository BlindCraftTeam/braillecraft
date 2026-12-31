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
    pub la: LaParams,
}

impl Default for PdfOptions {
    fn default() -> Self {
        PdfOptions { allow_tagged: true, header_height: 0.0, footer_height: 0.0, la: LaParams::default() }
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

/// map_elem_name_to_markup: inside a table, a tag of the map that does not start a table level gives no codes.
fn markup(tag: &str, table_depth: i32, styles: &HashSet<String>) -> (String, String, bool) {
    let in_map = matches!(
        tag,
        "H1" | "H2" | "P" | "NormalParagraphStyle" | "Title" | "Subtitle" | "Article" | "Figure" | "Lbl" | "LBody" | "Link"
            | "NonStruct" | "Span" | "Story" | "LI" | "TOCI" | "Table" | "TD" | "TH" | "TR"
    );
    let m = tag_markup(tag, styles);
    if in_map && table_depth > 0 && !m.2 {
        return (String::new(), String::new(), false);
    }
    m
}

// ------------------------------------------------------------------ reading the pages

/// One page as the importer needs it.
struct Page {
    object: ObjectId,
    /// The media box as the file gives it.
    media_box: Rect,
    /// The page's own characters (not those of figures), in device space from (0, 0).
    chars: Vec<Char>,
    /// The page box from (0, 0).
    bbox: Rect,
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
    figure_depth: usize,
    /// The text of each (page, MCID), as the tagged device collects it.
    spans: HashMap<(ObjectId, i64), String>,
    mcid: Option<i64>,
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
        self.pages.push(Page { object, media_box: mb, chars: Vec::new(), bbox, unknown: false, recognised: false });
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, trm: &Transform, width: f64, spacing: f64, font_size: f64, char: &str) -> Result<(), OutputError> {
        self.output_glyph(trm, width, spacing, font_size, 0.0, char)
    }
    fn output_glyph(&mut self, trm: &Transform, width: f64, _spacing: f64, font_size: f64, descent: f64, char: &str) -> Result<(), OutputError> {
        let Some(page) = self.pages.last_mut() else { return Ok(()) };
        page.unknown |= matches!(char, "" | "\0") && (self.mcid.is_some() || self.figure_depth == 0);
        // The tagged device adds every character to the current MCID's text, figures included.
        if let Some(m) = self.mcid {
            if let Some(s) = self.spans.get_mut(&(page.object, m)) {
                s.push_str(char);
            }
        }
        if self.figure_depth > 0 {
            return Ok(());
        }
        // pdfminer's LTChar box: (0, descent) to (advance, descent + size) in text space, which the text rendering
        // matrix (holding the rise and horizontal scaling already) takes to user space; then the page matrix.
        let d = descent * font_size;
        let m = [trm.m11, trm.m12, trm.m21, trm.m22, trm.m31, trm.m32];
        let p0 = apply(&m, 0.0, d);
        let p1 = apply(&m, width * font_size, d + font_size);
        let (ax, ay) = apply(&self.ctm, p0.0, p0.1);
        let (bx, by) = apply(&self.ctm, p1.0, p1.1);
        let rect = Rect::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by));
        page.chars.push(Char { rect, text: char.to_string(), vertical: false });
        Ok(())
    }
    fn output_glyph_vertical(&mut self, trm: &Transform, _width: f64, _font_size: f64, bbox: [f64; 4], char: &str) -> Result<(), OutputError> {
        let Some(page) = self.pages.last_mut() else { return Ok(()) };
        page.unknown |= matches!(char, "" | "\0") && (self.mcid.is_some() || self.figure_depth == 0);
        if let Some(m) = self.mcid {
            if let Some(s) = self.spans.get_mut(&(page.object, m)) {
                s.push_str(char);
            }
        }
        if self.figure_depth > 0 {
            return Ok(());
        }
        // The box the reader gives in text space (pdfminer's LTChar box of a vertical font), to the page.
        let m = [trm.m11, trm.m12, trm.m21, trm.m22, trm.m31, trm.m32];
        let (p0, p1) = (apply(&m, bbox[0], bbox[1]), apply(&m, bbox[2], bbox[3]));
        let (ax, ay) = apply(&self.ctm, p0.0, p0.1);
        let (bx, by) = apply(&self.ctm, p1.0, p1.1);
        let rect = Rect::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by));
        page.chars.push(Char { rect, text: char.to_string(), vertical: true });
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
    fn begin_marked_content(&mut self, _tag: &str, mcid: Option<i64>) -> Result<(), OutputError> {
        // Only an MCID changes the current one; it stays in force after EMC.
        if let (Some(m), Some(page)) = (mcid, self.pages.last()) {
            self.mcid = Some(m);
            self.spans.insert((page.object, m), String::new());
        }
        Ok(())
    }
    fn begin_figure(&mut self) -> Result<(), OutputError> {
        self.figure_depth += 1;
        Ok(())
    }
    fn end_figure(&mut self) -> Result<(), OutputError> {
        self.figure_depth = self.figure_depth.saturating_sub(1);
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
    let mut c = Collector { pages: Vec::new(), page_ids, ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], figure_depth: 0, spans: HashMap::new(), mcid: None };
    pdf_extract::output_doc(doc, &mut c).map_err(|e| format!("{e:?}"))?;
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
    spans: &'a HashMap<(ObjectId, i64), String>,
    styles: &'a HashSet<String>,
}

impl Tagged<'_> {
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
        let (mut out, end, starts_table) = match d.get(b"S") {
            Ok(Object::Name(n)) => markup(&String::from_utf8_lossy(n), table_depth, self.styles),
            _ => (String::new(), String::new(), false),
        };
        let mut any = false;
        for child in children(d) {
            let (m, t) = match &child {
                // The parent's own page is passed on, not the one this element names.
                Object::Reference(_) => self.convert(&child, pg, table_depth + i32::from(starts_table)),
                Object::Integer(mcid) => {
                    let s = page.and_then(|p| self.spans.get(&(p, *mcid))).cloned().unwrap_or_default();
                    let t = !s.replace(' ', "").is_empty();
                    (s, t)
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
            (out, true)
        } else {
            (String::new(), false)
        }
    }
}

/// The text of a tagged PDF, or None when the file is not read as tagged or its tree gives no text.
fn convert_tagged(doc: &Document, spans: &HashMap<(ObjectId, i64), String>, styles: &HashSet<String>) -> Option<String> {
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
    let t = Tagged { doc, spans, styles };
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
    p: (String, String),
    /// The page's words were recognised: they have no spaces at the ends of their lines to say where a paragraph goes on.
    recognised: bool,
    out: &'a mut String,
}

impl Scraper<'_> {
    fn item(&mut self, n: Node) {
        match n {
            Node::Box(b) => {
                let r = self.layout.boxes[b].rect;
                if r.is_voverlap(&self.header) || r.is_voverlap(&self.footer) {
                    return;
                }
                self.out.push_str(&self.p.0.clone());
                for k in 0..self.layout.boxes[b].lines.len() {
                    let lines = &self.layout.boxes[b].lines;
                    let goes_on = self.recognised && lines.get(k + 1).is_some_and(|&next| self.goes_on(r, lines[k], next));
                    self.line(lines[k], goes_on);
                }
                self.out.push_str(&self.p.1.clone());
            }
            Node::Group(g) => {
                for k in 0..self.layout.group_store[g].members.len() {
                    self.item(self.layout.group_store[g].members[k]);
                }
            }
        }
    }

    /// Whether a recognised line goes on in the next: that one's first word had no room left at its end.
    fn goes_on(&self, whole: Rect, line: usize, next: usize) -> bool {
        let next = &self.layout.lines[next];
        let first = next.items.iter().map_while(|i| if let layout::LineItem::Char(c) = i { Some(self.layout.chars[*c].rect) } else { None });
        let word = first.reduce(|a, b| a.union(&b)).map_or(0.0, |r| r.x1 - r.x0);
        // Beside the word, the space before it: about a third of the line's height.
        whole.x1 - self.layout.lines[line].rect.x1 < word + (next.rect.y1 - next.rect.y0) / 3.0
    }

    fn line(&mut self, l: usize, goes_on: bool) {
        match self.tables.table_of[l] {
            None => {
                let r = self.layout.lines[l].rect;
                if r.is_voverlap(&self.header) || r.is_voverlap(&self.footer) {
                    return;
                }
                let mut text = self.layout.line_text(l);
                let c: Vec<char> = text.chars().collect();
                if goes_on {
                    // A word parted at a hyphen keeps it.
                    let line = text.trim_end();
                    text = if line.ends_with('-') { line.to_string() } else { format!("{line} ") };
                }
                // A line that does not end in a space ends with a line break code.
                if c.last() == Some(&'\n') && (c.len() < 2 || c[c.len() - 2] != ' ') {
                    text = text.replace(" \n", " ").replace('\n', &code("l"));
                }
                self.out.push_str(&text);
            }
            Some(t) => {
                if self.done.insert(t) {
                    self.table(t);
                }
            }
        }
    }

    fn table(&mut self, t: usize) {
        self.out.push_str(&code("htbs"));
        for (r, row) in self.tables.tables[t].rows.iter().enumerate() {
            if r > 0 {
                self.out.push_str(&code("<"));
            }
            for (c, cell) in row.cells.iter().enumerate() {
                if c > 0 {
                    self.out.push_str(&code(">"));
                }
                self.out.push_str(&cell.text(self.layout));
            }
        }
        self.out.push_str(&code("htbe"));
    }
}

fn scrape(pages: Vec<Page>, opts: &PdfOptions, styles: &HashSet<String>) -> String {
    let mut out = String::new();
    let (p0, p1, _) = markup("P", 0, styles);
    for page in pages {
        let mb = page.media_box;
        // The bands, from the media box as the file gives it (header_height is always set by the program).
        let header = Rect::new(mb.x0, mb.y1 - opts.header_height, mb.x1, mb.y1);
        let footer = Rect::new(mb.x0, mb.y0, mb.x1, mb.y0 + opts.footer_height);
        let layout = layout::analyze(&opts.la, page.bbox, page.chars);
        let mut finder = TableFinder::new(&layout, mb, header, footer);
        finder.find_ledgers();
        let mut s = Scraper { layout: &layout, tables: &finder, header, footer, done: HashSet::new(), p: (p0.clone(), p1.clone()), recognised: page.recognised, out: &mut out };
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
        let tagged = if opts.allow_tagged { convert_tagged(&doc, &collected.spans, &styles) } else { None };
        let (text, report) = match tagged {
            Some(t) => (t, ocr::Report::default()),
            None => {
                let report = read_scanned(&doc, &mut collected.pages, reader, progress);
                (scrape(collected.pages, opts, &styles), report)
            }
        };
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
        if opts.allow_tagged && convert_tagged(&doc, &collected.spans, &HashSet::new()).is_some() {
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
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            font.to_string(),
        ];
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
