//! BrailleBlaster files, .bbx and .bbz (BrailleCraft's own addition, plan line D17), read two ways:
//!
//! - `print`: the print text and its structure as DTBook XML for the DAISY import chain: the styles BrailleBlaster
//!   names give headings, lists and block quotes; tables, print page numbers, emphasis, pictures' alternative text and
//!   MathML come with them.
//! - `braille`: the braille the file holds. BrailleBlaster 2 kept it beside the text (`utd:brl`), so it comes with its
//!   styles, as a page the eBraille reader takes; later versions leave it out of the .bbx, but a .bbz may hold the
//!   finished braille as a PEF or BRF file.
//!
//! A .bbz is a zip: its entry bbx_location names the .bbx in it. The element and attribute names are matched without
//! their prefix.

use std::fmt::Write as _;

use crate::docx::{self, Element, Node, Part};

/// What `braille` found.
#[derive(Debug, Clone, PartialEq)]
pub enum Braille {
    /// A page body with ASCII braille text, for `ebraille_import::page`.
    Body(String),
    /// A PEF file.
    Pef(String),
    /// A BRF file.
    Brf(Vec<u8>),
}

/// Said when the braille of a file without any is asked for.
const NO_BRAILLE: &str = "This BrailleBlaster file holds no braille. Open it again and choose BrailleBlaster as its kind: its print text opens as a print document, which can be translated.";

/// Whether the text is a .bbx: its root element is bbdoc.
pub fn is_bbx(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(2048)];
    head.windows(7).any(|w| w == b"<bbdoc " || w == b"<bbdoc>")
}

/// Whether the zip is a .bbz: it has the entry that says where its .bbx is, or a .bbx.
pub fn is_bbz(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") && (bytes.windows(12).any(|w| w == b"bbx_location") || bytes.windows(8).any(|w| w == b".bbxPK\x01\x02" || w == b".bbxPK\x05\x06"))
}

/// Whether the .bbx itself holds braille (a BrailleBlaster 2 file).
pub fn holds_braille(bytes: &[u8]) -> bool {
    let tag = |b: &[u8]| b.windows(8).any(|w| w == b"utd:brl " || w == b"utd:brl>");
    if is_bbx(bytes) {
        return tag(bytes);
    }
    docx::parts(bytes).ok().and_then(|parts| document(&parts).map(|p| tag(&p.bytes))).unwrap_or(false)
}

/// The .bbx of a .bbz: where bbx_location says, else the first there is.
fn document(parts: &[Part]) -> Option<&Part> {
    let clean = |n: &str| n.trim().trim_start_matches('/').to_string();
    let named = parts.iter().find(|p| clean(&p.name) == "bbx_location").map(|p| clean(&String::from_utf8_lossy(&p.bytes)));
    named.and_then(|n| parts.iter().find(|p| clean(&p.name) == n)).or_else(|| parts.iter().find(|p| p.name.to_ascii_lowercase().ends_with(".bbx")))
}

/// The document's root element, and the zip's entries.
fn load(bytes: &[u8]) -> Result<(Element, Vec<Part>), String> {
    let fail = |e: String| format!("This BrailleBlaster file could not be read: {e}.");
    let parts = if bytes.starts_with(b"PK") { docx::parts(bytes).map_err(fail)? } else { Vec::new() };
    let xml = if parts.is_empty() { bytes } else { &document(&parts).ok_or_else(|| fail("it holds no .bbx document".into()))?.bytes };
    let text = String::from_utf8_lossy(xml);
    let root = docx::read_xml(text.strip_prefix('\u{feff}').unwrap_or(&text)).map_err(fail)?;
    if local(&root.name) != "bbdoc" {
        return Err(fail("its document is not a bbdoc".into()));
    }
    Ok((root, parts))
}

/// The print text as DTBook.
pub fn print(bytes: &[u8]) -> Result<String, String> {
    let (root, _) = load(bytes)?;
    let mut w = Writer { braille: false, ..Writer::default() };
    w.children(&root, false);
    w.end_lists(0);
    Ok(format!("<dtbook><book><bodymatter>\n{}</bodymatter></book></dtbook>", w.out))
}

/// Turns the no-break spaces `print` wrote before maths back into spaces, in the DAISY chain's result.
pub fn space_before_maths(text: &[u8]) -> Vec<u8> {
    let (from, to) = (crate::internal::encode_lossy("\u{a0}\u{1c}tcs\u{1f}", b'?'), b" \x1ctcs\x1f");
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.windows(from.len()).position(|w| w == from) {
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(to);
        rest = &rest[at + from.len()..];
    }
    out.extend_from_slice(rest);
    out
}

/// The braille the file holds.
pub fn braille(bytes: &[u8]) -> Result<Braille, String> {
    let (root, parts) = load(bytes)?;
    let mut held = Vec::new();
    root.find_all(&|e| local(&e.name) == "brl", &mut held);
    if held.iter().any(|b| !b.text().trim().is_empty()) {
        let mut w = Writer { braille: true, ..Writer::default() };
        w.children(&root, false);
        w.end_lists(0);
        return Ok(Braille::Body(w.out));
    }
    let entry = |name: &str| parts.iter().find(|p| p.name.trim_start_matches('/') == name);
    if let Some(p) = entry("document.pef") {
        return Ok(Braille::Pef(String::from_utf8_lossy(&p.bytes).into_owned()));
    }
    entry("document.brf").map(|p| Braille::Brf(p.bytes.clone())).ok_or_else(|| NO_BRAILLE.to_string())
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn attr<'a>(e: &'a Element, name: &str) -> &'a str {
    e.attrs.iter().find(|(n, _)| local(n) == name).map_or("", |(_, v)| v)
}

/// What a block is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Heading(u8),
    Item(usize),
    Quote,
    Paragraph,
}

/// What BrailleBlaster's style `name` makes a block; None for a style that says nothing (or no style).
fn kind_of_style(name: &str) -> Option<Kind> {
    let name = name.replace('_', " ");
    let name = name.strip_prefix("TOC ").unwrap_or(&name);
    Some(match name {
        "Centered Heading" | "Centered Heading NB" | "TPage Heading" | "Special Symbol Heading" => Kind::Heading(1),
        "Cell 5 Heading" => Kind::Heading(2),
        "Cell 7 Heading" => Kind::Heading(3),
        "Blocked Text" | "Blocked Text Skip" | "Displayed Blocked Text" | "Displayed Body Text" | "Displayed 3-5" => Kind::Quote,
        "" | "DEFAULT" => return None,
        _ => {
            // "L3-5", "P1-3", "1-3": the cell the text starts in and the cell its other lines do.
            let cells = name.strip_prefix(|c: char| "LPGEIT".contains(c)).unwrap_or(name);
            match cells.split_once('-').and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?))) {
                Some((first, runover)) if cells.len() < name.len() || runover > first => Kind::Item(first.div_ceil(2).max(1)),
                _ => Kind::Paragraph,
            }
        }
    })
}

#[derive(Default)]
struct Writer {
    /// The braille beside the text is written, else the text.
    braille: bool,
    out: String,
    /// The lists open.
    lists: usize,
}

impl Writer {
    fn children(&mut self, e: &Element, quote: bool) {
        let all: Vec<&Element> = e.element_children().collect();
        let mut k = 0;
        while k < all.len() {
            // BrailleBlaster 2 writes a table as blocks with a row and a column.
            let cells = all[k..].iter().take_while(|b| local(&b.name) == "block" && attr(b, "type") == "TABLE").count();
            if cells > 0 {
                self.blocks_table(&all[k..k + cells]);
                k += cells;
                continue;
            }
            self.element(all[k], quote);
            k += 1;
        }
    }

    fn element(&mut self, e: &Element, quote: bool) {
        match (local(&e.name), attr(e, "type")) {
            ("head", _) => {}
            ("CONTAINER", "TABLE") => self.table(e),
            ("CONTAINER", "BLOCKQUOTE") => self.children(e, true),
            ("BLOCK", "PAGE_NUM") => self.page(&clean(&e.text_without_braille())),
            ("BLOCK" | "block", _) => self.block(e, quote),
            _ => self.children(e, quote),
        }
    }

    fn block(&mut self, e: &Element, quote: bool) {
        // A BrailleBlaster 2 page number, alone in its block.
        if e.element_children().any(|t| attr(t, "type") == "pageind") {
            return self.page(&clean(&e.text_without_braille()));
        }
        let level = |name: &str| attr(e, name).parse::<usize>().unwrap_or(0) + 1;
        let kind = kind_of_style(attr(e, "overrideStyle")).unwrap_or_else(|| match attr(e, "type") {
            "LIST_ITEM" => Kind::Item(level("itemLevel")),
            "MARGIN" => Kind::Item(level("marginIndent")),
            "LIST" => Kind::Item(1),
            _ if quote => Kind::Quote,
            _ => Kind::Paragraph,
        });
        let text = self.inline(e);
        if text.is_empty() {
            return;
        }
        if let Kind::Item(level) = kind {
            return self.item(level, &text);
        }
        self.end_lists(0);
        let _ = match kind {
            Kind::Heading(n) => writeln!(self.out, "<h{n}>{text}</h{n}>"),
            Kind::Quote if self.braille => writeln!(self.out, "<blockquote class=\"blockquote\">{text}</blockquote>"),
            Kind::Quote => writeln!(self.out, "<blockquote><p>{text}</p></blockquote>"),
            _ => writeln!(self.out, "<p>{text}</p>"),
        };
    }

    /// A list item. The eBraille reader takes one list whose items name their levels, DTBook lists inside lists.
    fn item(&mut self, level: usize, text: &str) {
        if self.braille {
            if self.lists == 0 {
                self.out.push_str("<ul class=\"list\">\n");
                self.lists = 1;
            }
            let _ = writeln!(self.out, "<li class=\"lvl{level}of{level}\">{text}</li>");
            return;
        }
        self.end_lists(level);
        while self.lists < level {
            self.out.push_str("<list type=\"pl\">\n");
            self.lists += 1;
        }
        let _ = writeln!(self.out, "<li>{text}</li>");
    }

    fn end_lists(&mut self, level: usize) {
        while self.lists > level {
            self.out.push_str(if self.braille { "</ul>\n" } else { "</list>\n" });
            self.lists -= 1;
        }
    }

    fn page(&mut self, label: &str) {
        if label.is_empty() {
            return;
        }
        self.end_lists(0);
        let label = escaped(label);
        let _ = if self.braille { writeln!(self.out, "<div role=\"doc-pagebreak\">{label}</div>") } else { writeln!(self.out, "<pagenum>{label}</pagenum>") };
    }

    fn table(&mut self, e: &Element) {
        let mut rows = Vec::new();
        e.find_all(&|r| attr(r, "type") == "TABLE_ROW", &mut rows);
        let rows: Vec<Vec<&Element>> = rows.iter().map(|r| r.element_children().filter(|c| local(&c.name) == "BLOCK").collect()).collect();
        self.rows(&rows);
    }

    fn blocks_table(&mut self, blocks: &[&Element]) {
        let mut rows: Vec<Vec<&Element>> = Vec::new();
        let mut last = None;
        for b in blocks {
            let row = Some((attr(b, "gid"), attr(b, "row")));
            // Another table starts where the group changes.
            if last.is_some_and(|l: (&str, &str)| Some(l.0) != row.map(|r| r.0)) {
                self.rows(&std::mem::take(&mut rows));
            }
            if row != last || rows.is_empty() {
                rows.push(Vec::new());
            }
            if let Some(r) = rows.last_mut() {
                r.push(b);
            }
            last = row;
        }
        self.rows(&rows);
    }

    fn rows(&mut self, rows: &[Vec<&Element>]) {
        if rows.iter().all(|r| r.is_empty()) {
            return;
        }
        self.end_lists(0);
        self.out.push_str("<table>");
        for row in rows {
            self.out.push_str("<tr>");
            for cell in row {
                let _ = write!(self.out, "<td>{}</td>", self.inline(cell));
            }
            self.out.push_str("</tr>");
        }
        self.out.push_str("</table>");
    }

    /// A block's text with its emphasis, white space made one space and cut at both ends.
    fn inline(&self, e: &Element) -> String {
        let mut run = Run::default();
        self.run(e, &mut run);
        // The number of a poem's line follows it.
        for n in std::mem::take(&mut run.line_numbers) {
            run.text(" ");
            run.text(&n);
        }
        run.out.truncate(run.out.trim_end().len());
        run.out
    }

    fn run(&self, e: &Element, run: &mut Run) {
        if self.braille {
            if local(&e.name) == "brl" {
                for c in &e.children {
                    match c {
                        Node::Text(t) => run.text(t),
                        Node::Element(k) if !matches!(local(&k.name), "brlPageNum" | "printPageNum") => self.run_braille(k, run),
                        _ => {}
                    }
                }
                return;
            }
            for k in e.element_children() {
                self.run(k, run);
            }
            return;
        }
        for c in &e.children {
            match c {
                // BrailleBlaster 2 files are laid out by hand: a line end beside a text is no space of it.
                Node::Text(t) if local(&e.name) == "tme" => run.text(without_layout(t)),
                Node::Text(t) => run.text(t),
                Node::Element(k) => self.part(k, run),
                Node::Pi(_) => {}
            }
        }
    }

    fn run_braille(&self, e: &Element, run: &mut Run) {
        for c in &e.children {
            match c {
                Node::Text(t) => run.text(t),
                Node::Element(k) => self.run_braille(k, run),
                Node::Pi(_) => {}
            }
        }
    }

    /// An element inside a block's text.
    fn part(&self, e: &Element, run: &mut Run) {
        let name = local(&e.name);
        let kind = attr(e, "type");
        match (name, kind) {
            ("brl", _) => {}
            ("math", _) => run.element(e),
            ("tme", "imgref") | ("SPAN", "IMAGE") | ("BLOCK", "IMAGE_PLACEHOLDER") => {
                let alt = clean(attr(e, "alt"));
                run.text(&if alt.is_empty() { "[Picture]".to_string() } else { format!("[Picture: {alt}]") });
                if name != "tme" {
                    self.run(e, run);
                }
            }
            ("INLINE", "LINE_BREAK") => run.tag("<br />"),
            ("SPAN", "TAB") => run.text(" "),
            ("SPAN", "PROSE_LINE_NUMBER") => {}
            ("SPAN", "POEM_LINE_NUMBER") => run.line_numbers.push(clean(&e.text_without_braille())),
            ("SPAN", "SUPERSCRIPT" | "NOTEREF") => self.wrapped(e, &["sup"], run),
            ("SPAN", "SUBSCRIPT") => self.wrapped(e, &["sub"], run),
            // A contents entry's page number stands apart from its title.
            ("SPAN", _) if attr(e, "toc-type") == "page" => {
                run.text(" ");
                self.run(e, run);
            }
            ("INLINE" | "tme", _) => {
                let emphasis = attr(e, "emphasis").to_ascii_uppercase();
                let has = |a: &str| emphasis.split([' ', ',']).any(|w| w == a);
                let mut tags = Vec::new();
                if has("BOLD") {
                    tags.push("strong");
                }
                if has("ITALICS") || has("ITALIC") {
                    tags.push("em");
                }
                if has("UNDERLINE") {
                    tags.push("u");
                }
                self.wrapped(e, &tags, run);
            }
            _ => self.run(e, run),
        }
    }

    fn wrapped(&self, e: &Element, tags: &[&str], run: &mut Run) {
        let at = run.out.len();
        for t in tags {
            let _ = write!(run.out, "<{t}>");
        }
        let start = run.out.len();
        self.run(e, run);
        if run.out.len() == start {
            run.out.truncate(at);
            return;
        }
        for t in tags.iter().rev() {
            let _ = write!(run.out, "</{t}>");
        }
    }
}

/// A text of a BrailleBlaster 2 file without the line ends, and the indents at them, of the file's own layout.
fn without_layout(t: &str) -> &str {
    let t = match t.trim_end().len() {
        end if t[end..].contains('\n') => &t[..end],
        _ => t,
    };
    let start = t.len() - t.trim_start().len();
    if t[..start].contains('\n') { &t[start..] } else { t }
}

/// A block's text being written.
#[derive(Default)]
struct Run {
    out: String,
    /// The poem line numbers met.
    line_numbers: Vec<String>,
}

impl Run {
    /// Whether the text written so far ends in white space (tags looked through) or is empty.
    fn at_space(&self) -> bool {
        let mut rest = self.out.as_str();
        while rest.ends_with('>') {
            // A line break ends a line: no space follows it.
            if rest.ends_with("<br />") {
                return true;
            }
            rest = &rest[..rest.rfind('<').unwrap_or(0)];
        }
        rest.is_empty() || rest.ends_with(' ')
    }

    fn text(&mut self, t: &str) {
        for c in t.chars() {
            if c.is_whitespace() && c != '\u{a0}' {
                if !self.at_space() {
                    self.out.push(' ');
                }
            } else if !c.is_control() {
                crate::word::escape(c.encode_utf8(&mut [0; 4]), &mut self.out);
            }
        }
    }

    fn tag(&mut self, tag: &str) {
        self.out.push_str(tag);
    }

    /// A MathML element as it is, without prefixes, under the MathML namespace.
    fn element(&mut self, e: &Element) {
        // The DAISY chain's rules drop a space before maths: a no-break space stays, and `space_before_maths` makes it
        // the space it was.
        if self.out.ends_with(' ') {
            self.out.pop();
            self.out.push('\u{a0}');
        }
        let _ = write!(self.out, "<math xmlns=\"{MATHML}\">");
        self.math(e);
        self.out.push_str("</math>");
    }

    fn math(&mut self, e: &Element) {
        for c in &e.children {
            match c {
                Node::Text(t) => crate::word::escape(t.trim(), &mut self.out),
                Node::Element(k) if local(&k.name) != "brl" => {
                    let _ = write!(self.out, "<{}", local(&k.name));
                    for (n, v) in k.attrs.iter().filter(|(n, _)| !n.contains(':') && n != "xmlns") {
                        let _ = write!(self.out, " {n}=\"{}\"", escaped(v));
                    }
                    self.out.push('>');
                    self.math(k);
                    let _ = write!(self.out, "</{}>", local(&k.name));
                }
                _ => {}
            }
        }
    }
}

const MATHML: &str = "http://www.w3.org/1998/Math/MathML";

fn escaped(t: &str) -> String {
    let mut out = String::new();
    crate::word::escape(t, &mut out);
    out.replace('"', "&quot;")
}

fn clean(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

trait PrintText {
    fn text_without_braille(&self) -> String;
}

impl PrintText for Element {
    /// The element's text without the braille beside it.
    fn text_without_braille(&self) -> String {
        self.children
            .iter()
            .map(|c| match c {
                Node::Text(t) => t.clone(),
                Node::Element(e) if local(&e.name) != "brl" => e.text_without_braille(),
                _ => String::new(),
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A document as BrailleBlaster 3 and later save one.
    pub(crate) const NOW: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<bbdoc xmlns="http://brailleblaster.org/ns/bb" xmlns:bb="http://brailleblaster.org/ns/bb" xmlns:m="http://www.w3.org/1998/Math/MathML" xmlns:utd="http://brailleblaster.org/ns/utd"><head><version>6</version></head><SECTION bb:type="ROOT">
<BLOCK bb:type="PAGE_NUM">iv</BLOCK>
<BLOCK bb:type="STYLE" utd:overrideStyle="Centered Heading">Birds &amp; bees</BLOCK>
<BLOCK bb:type="DEFAULT">A <INLINE bb:type="EMPHASIS" bb:emphasis="BOLD ITALICS">big</INLINE> nest
 of H<SPAN bb:type="SUBSCRIPT">2</SPAN>O.<INLINE bb:type="LINE_BREAK"/>Next line</BLOCK>
<CONTAINER bb:type="LIST" bb:listType="NORMAL"><BLOCK bb:type="LIST_ITEM" bb:itemLevel="0">One</BLOCK><BLOCK bb:type="LIST_ITEM" bb:itemLevel="1">Inner</BLOCK><BLOCK bb:type="LIST_ITEM" bb:itemLevel="0">Two</BLOCK></CONTAINER>
<CONTAINER bb:type="BLOCKQUOTE"><BLOCK bb:type="DEFAULT">Quoted</BLOCK></CONTAINER>
<CONTAINER bb:type="TABLE" format="simple"><CONTAINER bb:type="TABLE_ROW"><BLOCK bb:type="TABLE_CELL">Exit</BLOCK><BLOCK bb:type="TABLE_CELL">North</BLOCK></CONTAINER><CONTAINER bb:type="TABLE_ROW"><BLOCK bb:type="TABLE_CELL">1</BLOCK><BLOCK bb:type="TABLE_CELL">2</BLOCK></CONTAINER></CONTAINER>
<BLOCK bb:type="DEFAULT">Half <INLINE bb:type="MATHML"><m:math><m:mfrac><m:mn>1</m:mn><m:mn>2</m:mn></m:mfrac></m:math></INLINE></BLOCK>
<BLOCK bb:type="STYLE" utd:overrideStyle="P3-5">A line<SPAN bb:type="POEM_LINE_NUMBER">5</SPAN></BLOCK>
</SECTION></bbdoc>"#;

    /// A document as BrailleBlaster 2 saved one, its braille beside the text.
    pub(crate) const TWO: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<bbdoc xmlns="http://brailleblaster.org/ns/bb" xmlns:utd="http://brailleblaster.org/ns/utd">
  <head><version>2.3</version></head>
  <blocklist>
    <block type="DEFAULT" overrideStyle="Page"><tme type="pageind">3<utd:brl>#c</utd:brl></tme></block>
    <block type="DEFAULT" overrideStyle="Centered_Heading">
      <tme type="text">The nest
        <utd:brl xml:space="preserve" index="0 0"><utd:newPage brlnum="1" transbrlnum="#a"/><utd:moveTo hPos="80.6" vPos="0"/>,! ne/</utd:brl>
      </tme>
    </block>
    <block type="DEFAULT" overrideStyle="Body Text">
      <tme type="text">A </tme><tme type="text" emphasis="bold">big<utd:brl>^1big</utd:brl></tme>
      <tme type="text"> cat.<utd:brl> cat4<utd:moveTo hPos="235.6" vPos="240"/><utd:brlPageNum untranslated="1">#a</utd:brlPageNum></utd:brl></tme>
    </block>
    <block type="TABLE" gid="t" row="0" col="0"><tme type="tablecell">Exit<utd:brl>,exit</utd:brl></tme></block>
    <block type="TABLE" gid="t" row="0" col="1"><tme type="tablecell">North<utd:brl>,nor?</utd:brl></tme></block>
    <block type="TABLE" gid="t" row="1" col="0"><tme type="tablecell">1<utd:brl>#a</utd:brl></tme></block>
    <block type="LIST" overrideStyle="L1-3"><tme type="text">Yes<utd:brl>,yes</utd:brl></tme></block>
  </blocklist>
</bbdoc>"##;

    #[test]
    fn the_print_text_comes_with_its_structure() {
        let got = print(NOW.as_bytes()).unwrap();
        for part in [
            "<pagenum>iv</pagenum>\n<h1>Birds &amp; bees</h1>",
            "<p>A <strong><em>big</em></strong> nest of H<sub>2</sub>O.<br />Next line</p>",
            "<list type=\"pl\">\n<li>One</li>\n<list type=\"pl\">\n<li>Inner</li>\n</list>\n<li>Two</li>\n</list>",
            "<blockquote><p>Quoted</p></blockquote>",
            "<table><tr><td>Exit</td><td>North</td></tr><tr><td>1</td><td>2</td></tr></table>",
            "Half\u{a0}<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mfrac><mn>1</mn><mn>2</mn></mfrac></math>",
            "<li>A line 5</li>",
        ] {
            assert!(got.contains(part), "{part}\n---\n{got}");
        }
    }

    #[test]
    fn a_version_2_file_reads_both_ways() {
        let got = print(TWO.as_bytes()).unwrap();
        for part in ["<pagenum>3</pagenum>\n<h1>The nest</h1>\n<p>A <strong>big</strong> cat.</p>", "<tr><td>Exit</td><td>North</td></tr><tr><td>1</td></tr>", "<li>Yes</li>"] {
            assert!(got.contains(part), "{part}\n---\n{got}");
        }
        assert!(holds_braille(TWO.as_bytes()) && !holds_braille(NOW.as_bytes()));
        let Ok(Braille::Body(body)) = braille(TWO.as_bytes()) else { panic!() };
        for part in ["<div role=\"doc-pagebreak\">3</div>\n<h1>,! ne/</h1>\n<p>^1big cat4</p>", "<tr><td>,exit</td><td>,nor?</td></tr>", "<li class=\"lvl1of1\">,yes</li>"] {
            assert!(body.contains(part), "{part}\n---\n{body}");
        }
    }

    #[test]
    fn a_bbz_gives_its_document_and_its_finished_braille() {
        let pef = b"<pef><page><row>\xe2\xa0\x81</row></page></pef>";
        let zip = |more: &[(&str, &[u8])]| {
            let mut all: Vec<(&str, &[u8])> = vec![("bbx_location", b"/OPS/book.bbx\n"), ("OPS/book.bbx", NOW.as_bytes())];
            all.extend_from_slice(more);
            docx::deflated_zip(&all)
        };
        let plain = zip(&[]);
        assert!(is_bbz(&plain) && !is_bbx(&plain) && !holds_braille(&plain));
        assert_eq!(print(&plain), print(NOW.as_bytes()));
        assert_eq!(braille(&plain), Err(NO_BRAILLE.to_string()));
        assert!(matches!(braille(&zip(&[("document.pef", pef)])), Ok(Braille::Pef(_))));
        assert_eq!(braille(&zip(&[("document.brf", b",a\r\n")])), Ok(Braille::Brf(b",a\r\n".to_vec())));
        assert!(print(b"PK\x03\x04broken").is_err() && print(b"<html/>").is_err());
    }
}
