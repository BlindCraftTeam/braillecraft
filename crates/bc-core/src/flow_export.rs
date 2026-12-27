//! Save As OpenDocument Text (.odt) and Rich Text Format (.rtf) of a print document (plan line D15, BrailleCraft's own
//! addition): the paragraphs, lists and tables Save As Word writes (docx_export), written in the two formats. The three
//! exports of a document so hold the same, in the same type: Times New Roman 12, headings in falling sizes.
//! (wordcraft-formats has writers for both, but they leave out paragraph indents.)

use crate::docx::{Element, Node};
use crate::docx_export::List;
use crate::web_page::Kind;
use std::fmt::Write as _;

/// The half points of headings 1 to 6, as in the Word file.
const HEADING_SIZES: [u32; 6] = [48, 36, 28, 24, 20, 16];

/// The .rtf file of the HTML `html_export::docx_html` writes.
pub fn rtf(html: &[u8]) -> Result<Vec<u8>, String> {
    // The bullets, and a list for each numbered one, so that each counts from its own first number.
    let (blocks, numbered) = read(html)?;
    let lists = numbered.len() + 1;
    let mut out = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1{\\fonttbl{\\f0\\froman Times New Roman;}}{\\colortbl;\\red5\\green99\\blue193;}\n{\\stylesheet{\\fs24 Normal;}");
    for (n, size) in (1..).zip(HEADING_SIZES) {
        let _ = write!(out, "{{\\s{n}\\sbasedon0\\snext0\\keepn\\outlinelevel{}\\fs{size} heading {n};}}", n - 1);
    }
    out.push_str("{\\s7\\sbasedon0\\snext7\\fs24 List Paragraph;}}\n{\\*\\listtable");
    for id in 1..=lists {
        let _ = write!(out, "{{\\list\\listtemplateid{id}\\listhybrid");
        for level in 0..9 {
            let left = 720 * (level + 1);
            // Bullets; numbers, letters and small Roman numbers by turns.
            let (format, start, text) = match numbered.get(usize::wrapping_sub(id, 2)) {
                None => (23, 1, "\\'01\\u8226 ?;}{\\levelnumbers;}".to_string()),
                Some(list) => {
                    let (kind, start) = list.at(level);
                    let format = match kind {
                        Kind::UpperRoman => 1,
                        Kind::LowerRoman => 2,
                        Kind::Upper => 3,
                        Kind::Lower => 4,
                        _ => 0,
                    };
                    (format, start, format!("\\'02\\'{level:02x}.;}}{{\\levelnumbers\\'01;}}"))
                }
            };
            let _ = write!(out, "{{\\listlevel\\levelnfc{format}\\leveljc0\\levelfollow0\\levelstartat{start}{{\\leveltext{text}\\fi-360\\li{left}}}");
        }
        let _ = write!(out, "\\listid{id}}}");
    }
    out.push_str("}{\\*\\listoverridetable");
    for id in 1..=lists {
        let _ = write!(out, "{{\\listoverride\\listid{id}\\listoverridecount0\\ls{id}}}");
    }
    out.push_str("}\n");
    out.push_str("\\paperw12240\\paperh15840\\margl1440\\margr1440\\margt1440\\margb1440\n");
    for (i, block) in blocks.iter().enumerate() {
        match block {
            Block::Para(p) => {
                rtf_paragraph(p, "", &mut out);
                out.push_str("\\par\n");
            }
            Block::Table(rows) => {
                rtf_table(rows, &mut out);
                // A paragraph between two tables, which would be one without it, and after the last.
                if !matches!(blocks.get(i + 1), Some(Block::Para(_))) {
                    out.push_str("\\pard\\plain\\fs24 \\par\n");
                }
            }
        }
    }
    out.push('}');
    Ok(out.into_bytes())
}

fn rtf_paragraph(p: &Para, table: &str, out: &mut String) {
    let _ = write!(out, "\\pard\\plain{table}");
    if let Some(n) = p.heading {
        let _ = write!(out, "\\s{n}\\keepn\\outlinelevel{}\\fs{}", n - 1, HEADING_SIZES[n - 1]);
    } else {
        out.push_str("\\fs24");
    }
    if p.page_break {
        out.push_str("\\pagebb");
    }
    if p.centered {
        out.push_str("\\qc");
    }
    if let Some((id, level)) = p.list {
        out.push_str("\\s7");
        if id > 0 {
            let _ = write!(out, "\\ls{id}\\ilvl{level}\\fi-360\\li{}", 720 * (level + 1));
        }
    }
    if let Some(left) = p.left {
        let _ = write!(out, "\\li{left}");
    }
    if let Some(first) = p.first {
        let _ = write!(out, "\\fi{first}");
    }
    out.push(' ');
    for f in &p.runs {
        let mut run = String::from("{");
        for (on, word) in [(f.bold, "\\b"), (f.italic, "\\i"), (f.underline || f.link.is_some(), "\\ul"), (f.link.is_some(), "\\cf1"), (f.sup, "\\super"), (f.sub, "\\sub")] {
            if on {
                run.push_str(word);
            }
        }
        if run.len() > 1 {
            run.push(' ');
        }
        run.push_str(&wordcraft_formats::rtf::esc(&f.text));
        run.push('}');
        match &f.link {
            Some(url) => {
                let _ = write!(out, "{{\\field{{\\*\\fldinst{{HYPERLINK \"{}\"}}}}{{\\fldrslt{run}}}}}", wordcraft_formats::rtf::esc(&url.replace('"', "%22")));
            }
            None => out.push_str(&run),
        }
    }
}

/// The paragraphs of a cell; those of a table in the cell come one after another, as RTF readers differ on such tables.
fn cell_paragraphs(cell: &[Block]) -> Vec<&Para> {
    let mut out = Vec::new();
    for b in cell {
        match b {
            Block::Para(p) => out.push(p),
            Block::Table(rows) => out.extend(rows.iter().flatten().flat_map(|c| cell_paragraphs(c))),
        }
    }
    out
}

fn rtf_table(rows: &[Vec<Vec<Block>>], out: &mut String) {
    let columns = columns(rows);
    for row in rows {
        out.push_str("\\trowd\\trgaph108");
        for k in 1..=columns {
            for side in ["t", "l", "b", "r"] {
                let _ = write!(out, "\\clbrdr{side}\\brdrs\\brdrw10");
            }
            // The columns share the 6.5 inches between the margins.
            let _ = write!(out, "\\cellx{}", 9360 * k / columns);
        }
        out.push('\n');
        for cell in row {
            let paragraphs = cell_paragraphs(cell);
            for (i, p) in paragraphs.iter().enumerate() {
                if i > 0 {
                    out.push_str("\\par\n");
                }
                rtf_paragraph(p, "\\intbl", out);
            }
            if paragraphs.is_empty() {
                out.push_str("\\pard\\plain\\intbl ");
            }
            out.push_str("\\cell\n");
        }
        out.push_str("\\row\n");
    }
}

const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3""#;
const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
const MANIFEST: &str = r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;

/// The .odt file of the HTML `html_export::docx_html` writes.
pub fn odt(html: &[u8]) -> Result<Vec<u8>, String> {
    let mut w = Odt::default();
    let (blocks, numbered) = read(html)?;
    w.blocks(&blocks);
    let mut styles = String::new();
    for (i, (parent, props)) in w.paragraphs.iter().enumerate() {
        let _ = write!(styles, r#"<style:style style:name="P{}" style:family="paragraph" style:parent-style-name="{parent}"><style:paragraph-properties{props}/></style:style>"#, i + 1);
    }
    for (i, props) in w.texts.iter().enumerate() {
        let _ = write!(styles, r#"<style:style style:name="T{}" style:family="text"><style:text-properties{props}/></style:style>"#, i + 1);
    }
    let content = format!(
        r#"{XML}<office:document-content {NAMESPACES}><office:automatic-styles>{styles}<style:style style:name="Cell" style:family="table-cell"><style:table-cell-properties fo:border="0.5pt solid #000000" fo:padding="0.04in"/></style:style>{}</office:automatic-styles><office:body><office:text>{}</office:text></office:body></office:document-content>"#,
        odt_lists(&numbered),
        w.out
    );
    let meta = format!(r#"{XML}<office:document-meta {NAMESPACES}><office:meta><meta:generator>BrailleCraft</meta:generator></office:meta></office:document-meta>"#);
    let manifest = format!("{XML}{MANIFEST}");
    Ok(crate::docx::deflated_zip(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text".as_slice()),
        ("META-INF/manifest.xml", manifest.as_bytes()),
        ("content.xml", content.as_bytes()),
        ("styles.xml", odt_styles().as_bytes()),
        ("meta.xml", meta.as_bytes()),
    ]))
}

/// Bullets (L1) and a style for each numbered list (L2 on), nine levels each, indented half an inch a level.
fn odt_lists(numbered: &[List]) -> String {
    let mut s = String::new();
    for id in 1..=numbered.len() + 1 {
        let _ = write!(s, r#"<text:list-style style:name="L{id}">"#);
        for level in 1..=9usize {
            let open = match numbered.get(usize::wrapping_sub(id, 2)) {
                None => r#"list-level-style-bullet text:bullet-char="•""#.to_string(),
                Some(list) => {
                    let (kind, start) = list.at(level - 1);
                    let format = match kind {
                        Kind::Lower => "a",
                        Kind::Upper => "A",
                        Kind::LowerRoman => "i",
                        Kind::UpperRoman => "I",
                        _ => "1",
                    };
                    format!(r#"list-level-style-number style:num-suffix="." style:num-format="{format}" text:start-value="{start}""#)
                }
            };
            let close = open.split(' ').next().unwrap_or(&open);
            let left = level as f32 * 0.5;
            let _ = write!(s, r#"<text:{open} text:level="{level}"><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="{left}in" fo:text-indent="-0.25in" fo:margin-left="{left}in"/></style:list-level-properties></text:{close}>"#);
        }
        s.push_str("</text:list-style>");
    }
    s
}

/// Letter pages with an inch of margin, the standard paragraph and headings 1 to 6.
fn odt_styles() -> String {
    let mut s = format!(r#"{XML}<office:document-styles {NAMESPACES}><office:font-face-decls><style:font-face style:name="Times New Roman" svg:font-family="'Times New Roman'" style:font-family-generic="roman"/></office:font-face-decls><office:styles><style:default-style style:family="paragraph"><style:text-properties style:font-name="Times New Roman" fo:font-size="12pt"/></style:default-style><style:style style:name="Standard" style:family="paragraph" style:class="text"/>"#);
    for (n, size) in (1..).zip(HEADING_SIZES) {
        let _ = write!(s, r#"<style:style style:name="Heading_20_{n}" style:display-name="Heading {n}" style:family="paragraph" style:parent-style-name="Standard" style:next-style-name="Standard" style:default-outline-level="{n}" style:class="text"><style:paragraph-properties fo:keep-with-next="always"/><style:text-properties fo:font-size="{}pt"/></style:style>"#, size / 2);
    }
    s.push_str(r#"</office:styles><office:automatic-styles><style:page-layout style:name="Page"><style:page-layout-properties fo:page-width="8.5in" fo:page-height="11in" fo:margin-top="1in" fo:margin-bottom="1in" fo:margin-left="1in" fo:margin-right="1in"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="Page"/></office:master-styles></office:document-styles>"#);
    s
}

#[derive(Default)]
struct Odt {
    out: String,
    /// The automatic paragraph styles P1, P2, ...: the style each builds on and its properties.
    paragraphs: Vec<(String, String)>,
    /// The properties of the automatic text styles T1, T2, ...
    texts: Vec<String>,
    tables: usize,
}

/// The one-based place of `item` in `list`, added when it is not there.
fn place<T: PartialEq>(list: &mut Vec<T>, item: T) -> usize {
    list.iter().position(|x| *x == item).unwrap_or_else(|| {
        list.push(item);
        list.len() - 1
    }) + 1
}

impl Odt {
    fn blocks(&mut self, blocks: &[Block]) {
        // The lists open around the last paragraph, outermost first, each with an item open (a level left out gets one of its own).
        let mut open: Vec<usize> = Vec::new();
        for b in blocks {
            let list = if let Block::Para(p) = b { p.list } else { None };
            let depth = list.map_or(0, |(_, level)| level + 1);
            // A paragraph that goes on in an item (list 0) stays in the item open.
            let goes_on = list.is_some_and(|l| l.0 == 0) && open.len() >= depth;
            while open.len() > depth || (!goes_on && open.len() == depth && open.last() != list.map(|l| l.0).as_ref()) {
                if open.pop().is_none() {
                    break;
                }
                self.out.push_str("</text:list-item></text:list>");
            }
            if let Some((id, _)) = list {
                if open.len() == depth && !goes_on {
                    self.out.push_str("</text:list-item><text:list-item>");
                }
                while open.len() < depth {
                    let _ = write!(self.out, r#"<text:list text:style-name="L{}"><text:list-item>"#, id.max(1));
                    open.push(id);
                }
            }
            match b {
                Block::Para(p) => self.paragraph(p),
                Block::Table(rows) => self.table(rows),
            }
        }
        self.out.push_str(&"</text:list-item></text:list>".repeat(open.len()));
    }

    fn table(&mut self, rows: &[Vec<Vec<Block>>]) {
        self.tables += 1;
        let _ = write!(self.out, r#"<table:table table:name="Table{}"><table:table-column table:number-columns-repeated="{}"/>"#, self.tables, columns(rows));
        for row in rows {
            self.out.push_str("<table:table-row>");
            for cell in row {
                self.out.push_str(r#"<table:table-cell table:style-name="Cell" office:value-type="string">"#);
                self.blocks(cell);
                self.out.push_str("</table:table-cell>");
            }
            self.out.push_str("</table:table-row>");
        }
        self.out.push_str("</table:table>");
    }

    fn paragraph(&mut self, p: &Para) {
        let (parent, tag) = match p.heading {
            Some(n) => (format!("Heading_20_{n}"), format!(r#"text:h text:outline-level="{n}""#)),
            None => ("Standard".to_string(), "text:p".to_string()),
        };
        let mut props = String::new();
        if p.centered {
            props.push_str(r#" fo:text-align="center""#);
        }
        // Twips, 20 to the point.
        // The list gives the margin of a paragraph in it.
        if let Some(left) = p.left.filter(|_| p.list.is_none()) {
            let _ = write!(props, r#" fo:margin-left="{}pt""#, f64::from(left) / 20.0);
        }
        if let Some(first) = p.first {
            let _ = write!(props, r#" fo:text-indent="{}pt""#, f64::from(first) / 20.0);
        }
        if p.page_break {
            props.push_str(r#" fo:break-before="page""#);
        }
        let style = if props.is_empty() { parent } else { format!("P{}", place(&mut self.paragraphs, (parent, props))) };
        let _ = write!(self.out, r#"<{tag} text:style-name="{style}">"#);
        for f in &p.runs {
            let text = crate::docx_export::xml_escape(&f.text).replace('\n', "<text:line-break/>");
            let mut props = String::new();
            for (on, prop) in [
                (f.bold, r#" fo:font-weight="bold""#),
                (f.italic, r#" fo:font-style="italic""#),
                (f.underline, r#" style:text-underline-style="solid" style:text-underline-width="auto""#),
                (f.sup, r#" style:text-position="super 58%""#),
                (f.sub, r#" style:text-position="sub 58%""#),
            ] {
                if on {
                    props.push_str(prop);
                }
            }
            let text = if props.is_empty() { text } else { format!(r#"<text:span text:style-name="T{}">{text}</text:span>"#, place(&mut self.texts, props)) };
            match &f.link {
                Some(url) => {
                    let _ = write!(self.out, r#"<text:a xlink:type="simple" xlink:href="{}">{text}</text:a>"#, crate::docx_export::xml_escape(url));
                }
                None => self.out.push_str(&text),
            }
        }
        let _ = write!(self.out, "</{}>", tag.split(' ').next().unwrap_or("text:p"));
    }
}

/// A run of text ("\n" a line break) and its formatting.
#[derive(Clone, Debug, Default, PartialEq)]
struct Run {
    text: String,
    bold: bool,
    italic: bool,
    underline: bool,
    sup: bool,
    sub: bool,
    link: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Para {
    /// Heading 1 to 6.
    heading: Option<usize>,
    /// The list, 1 for bullets and one number for each numbered list, and the level from 0.
    list: Option<(usize, usize)>,
    centered: bool,
    /// The left margin and the first line's indent, in twips.
    left: Option<i32>,
    first: Option<i32>,
    page_break: bool,
    runs: Vec<Run>,
}

#[derive(Debug, PartialEq)]
enum Block {
    Para(Para),
    /// Rows of cells.
    Table(Vec<Vec<Vec<Block>>>),
}

fn read(html: &[u8]) -> Result<(Vec<Block>, Vec<List>), String> {
    let (document, links, lists) = crate::docx_export::document(html);
    let document = crate::docx::read_xml(&document)?;
    Ok((blocks(document.element("w:body").ok_or("no body")?, &links), lists))
}

/// The paragraphs and tables in `parent`. A page break, a paragraph of its own in the Word file, starts the paragraph
/// after it on a new page; before a table or at the end, an empty paragraph takes it.
fn blocks(parent: &Element, links: &[String]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut page_break = false;
    let broken = || Block::Para(Para { page_break: true, ..Para::default() });
    for e in parent.element_children() {
        match e.name.as_str() {
            "w:p" if e.at(&["w:r", "w:br"]).is_some_and(|b| value(b, "w:type") == Some("page")) => {
                if std::mem::replace(&mut page_break, true) {
                    out.push(broken());
                }
            }
            "w:p" => out.push(Block::Para(Para { page_break: std::mem::take(&mut page_break), ..paragraph(e, links) })),
            "w:tbl" => {
                if std::mem::take(&mut page_break) {
                    out.push(broken());
                }
                out.push(Block::Table(e.elements("w:tr").map(|r| r.elements("w:tc").map(|c| blocks(c, links)).collect()).collect()));
            }
            _ => {}
        }
    }
    if page_break {
        out.push(broken());
    }
    out
}

fn value<'a>(e: &'a Element, name: &str) -> Option<&'a str> {
    e.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

fn number<T: std::str::FromStr>(e: &Element, name: &str) -> Option<T> {
    value(e, name)?.parse().ok()
}

fn paragraph(e: &Element, links: &[String]) -> Para {
    let mut p = Para::default();
    if let Some(props) = e.element("w:pPr") {
        let of = |name: &str| props.element(name);
        p.heading = of("w:pStyle").and_then(|s| value(s, "w:val")?.strip_prefix("Heading")?.parse().ok());
        p.list = of("w:numPr").and_then(|n| Some((number(n.element("w:numId")?, "w:val")?, number(n.element("w:ilvl")?, "w:val")?)));
        if let Some(ind) = of("w:ind") {
            p.left = number(ind, "w:left");
            p.first = number(ind, "w:firstLine").or(number::<i32>(ind, "w:hanging").map(|h| -h));
        }
        p.centered = of("w:jc").is_some();
    }
    for child in e.element_children() {
        match child.name.as_str() {
            "w:r" => p.runs.push(run(child, None)),
            "w:hyperlink" => {
                let link = value(child, "r:id").and_then(|id| links.get(id.strip_prefix("rIdLink")?.parse::<usize>().ok()?.checked_sub(1)?));
                p.runs.extend(child.elements("w:r").map(|r| run(r, link)));
            }
            _ => {}
        }
    }
    p
}

fn run(r: &Element, link: Option<&String>) -> Run {
    let props = r.element("w:rPr");
    let has = |name: &str| props.is_some_and(|x| x.element(name).is_some());
    let align = props.and_then(|x| value(x.element("w:vertAlign")?, "w:val"));
    let mut text = String::new();
    for e in r.element_children() {
        match e.name.as_str() {
            "w:br" => text.push('\n'),
            _ => e.children.iter().for_each(|n| {
                if let Node::Text(t) = n {
                    // XML and RTF have no place for the other control characters.
                    text.extend(t.chars().filter(|c| !c.is_control()));
                }
            }),
        }
    }
    Run { text, bold: has("w:b"), italic: has("w:i"), underline: has("w:u"), sup: align == Some("superscript"), sub: align == Some("subscript"), link: link.cloned() }
}

/// The most cells a row of the table has.
fn columns(rows: &[Vec<Vec<Block>>]) -> usize {
    rows.iter().map(Vec::len).max().unwrap_or(0).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wordcraft_doc::Align;
    use wordcraft_formats::model::{FBlock, Flow, Inline, Kind, Para};

    const HTML: &str = "<html>\n<body>\n<h1><center>Title</center></h1><p style=\"margin-left: 50px; text-indent: -25px\">A <b>bold</b>\r\nword &#x00e9; &amp; <a href=\"http://x.y\">link</a><br/>second line x<sup>2</sup></p>\n<ul><li>one</li></ul><ol><li>first</li><li>next<ol><li>inner</li></ol></li><li>last</li></ol><ol><li>again</li></ol><table><tr><td>c1</td><td>c2</td></tr></table><br clear=\"all\" style=\"page-break-before:always\"/><p>After</p>\n</body>\n</html>\n";

    fn check(back: &Flow) {
        let paras: Vec<&Para> = back.blocks.iter().filter_map(|b| if let FBlock::Para(p) = b { Some(p) } else { None }).collect();
        let find = |t: &str| *paras.iter().find(|p| p.text().starts_with(t)).unwrap_or_else(|| panic!("no {t:?} in {back:?}"));
        assert_eq!((find("Title").kind, find("Title").align), (Kind::Heading(1), Some(Align::Center)));
        let a = find("A bold");
        assert_eq!(a.text(), "A bold word é & link\nsecond line x2");
        let fmt = |t: &str| a.inlines.iter().find_map(|i| match i {
            Inline::Text(s, f) if s.trim() == t => Some(f),
            _ => None,
        });
        assert!(fmt("bold").unwrap().bold && fmt("2").unwrap().sup);
        assert_eq!(fmt("link").unwrap().link.as_deref().map(|l| l.trim_end_matches('/')), Some("http://x.y"));
        assert_eq!(find("one").list.map(|l| l.ordered), Some(false));
        for (item, level) in [("first", 0), ("next", 0), ("inner", 1), ("last", 0), ("again", 0)] {
            assert_eq!(find(item).list.map(|l| (l.ordered, l.level)), Some((true, level)), "{item}");
        }
        assert!(find("After").page_break);
        let table = back.blocks.iter().find_map(|b| if let FBlock::Table(t) = b { Some(t) } else { None }).expect("a table");
        assert_eq!(table.rows[0].iter().map(|c| c.text()).collect::<Vec<_>>(), ["c1", "c2"]);
    }

    #[test]
    fn odt_holds_what_the_word_file_holds() {
        let file = odt(HTML.as_bytes()).unwrap();
        assert_eq!(crate::filekind::detect("a.odt", &file), crate::filekind::FileKind::OpenDocument);
        check(&wordcraft_formats::odt::parse(&file).unwrap());
        let parts = crate::docx::parts(&file).unwrap();
        let content = String::from_utf8_lossy(crate::docx::part(&parts, "content.xml").unwrap()).into_owned();
        // One list of three items with one inside its second, then a list that counts anew.
        let shape: String = content.split(['<', '>']).filter_map(|t| match t {
            t if t.starts_with("text:list text:style-name") => Some(&t[28..29]),
            "text:list-item" => Some("("),
            "/text:list-item" => Some(")"),
            _ => None,
        }).collect();
        assert_eq!(shape, "1()2()(3())()4()", "{content}");
        assert!(content.contains("fo:margin-left=\"37.5pt\" fo:text-indent=\"-18.75pt\""), "{content}");
    }

    #[test]
    fn rtf_holds_what_the_word_file_holds() {
        let file = rtf(HTML.as_bytes()).unwrap();
        assert_eq!(crate::filekind::detect("a.rtf", &file), crate::filekind::FileKind::Rtf);
        check(&wordcraft_formats::rtf::parse(&file).unwrap());
        let text = String::from_utf8_lossy(&file);
        assert_eq!((text.matches("\\ls2\\ilvl0").count(), text.matches("\\ls3\\ilvl1").count(), text.matches("\\ls4\\ilvl0").count()), (3, 1, 1), "{text}");
        assert!(text.contains("\\li750") && text.contains("\\fi-375"), "{text}");
    }
}
