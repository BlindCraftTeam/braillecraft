//! Save As Word (.docx, spec B29): the HTML the Save As Word recipe writes (`html_export::docx_html`) packed as a
//! WordprocessingML document. The recipe's last step hands that HTML to a word processor's own HTML import; what
//! that import makes of it is STILL UNKNOWN (spec B29 section 8), so the mapping here is BrailleCraft's own
//! (INFERENCE throughout): paragraphs, headings h1 to h6 as the styles Heading 1 to 6, centring, the left margin and
//! first-line indent of a paragraph's style attribute (pixels at 96 per inch), bold, italic, underline, superscript
//! and subscript, line breaks and page breaks, bulleted and numbered lists, tables and links. Other elements are
//! passed through: their text is kept (the recipe writes no head, and a document's own text that reads as a tag,
//! such as "<script>", is not taken as one that hides text).

use crate::web_page::Kind;

/// The paragraphs and tables of an HTML text as WordprocessingML, the addresses of its links (rIdLink1 is the first)
/// and its numbered lists.
fn body(html: &[u8]) -> (String, Vec<String>, Vec<List>) {
    let mut w = Writer::default();
    w.run(&String::from_utf8_lossy(html));
    w.flush();
    // Tables left open (a document's own text can read as a table tag) are ended, so no text is lost.
    while !w.tables.is_empty() {
        w.end_table();
    }
    (w.out, w.links, w.numbered)
}

/// An empty paragraph after each table that ends the document or a cell or has another table right after it, as Word
/// writes one: LibreOffice hangs on a document that ends in a table, and two tables with nothing between are one.
fn after_tables(body: &str) -> String {
    let mut parts = body.split("</w:tbl>");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        out.push_str("</w:tbl>");
        if part.is_empty() || part.starts_with("<w:tbl>") || part.starts_with("</w:tc>") {
            out.push_str("<w:p/>");
        }
        out.push_str(part);
    }
    out
}

/// The w:document of an HTML text without its section, and the addresses of its links, for the ODT and RTF exports
/// (flow_export).
pub(crate) fn document(html: &[u8]) -> (String, Vec<String>, Vec<List>) {
    let (out, links, lists) = body(html);
    (format!("<w:document><w:body>{out}</w:body></w:document>"), links, lists)
}

/// A numbered list: its level from 0, how it counts and its first number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct List {
    pub level: usize,
    pub kind: Kind,
    pub start: i64,
}

impl List {
    /// How a level of it counts: the list's own, numbers, letters and small Roman numbers by turns for the others.
    pub fn at(&self, level: usize) -> (Kind, i64) {
        if level == self.level { (self.kind, self.start) } else { ([Kind::Decimal, Kind::Lower, Kind::LowerRoman][level % 3], 1) }
    }
}

/// The .docx file of an HTML text (ASCII with numeric character references, as the recipe writes it).
pub fn docx(html: &[u8]) -> Vec<u8> {
    let (out, links, numbered) = body(html);
    let mut document = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        "\r\n",
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>"#
    ));
    document.push_str(&after_tables(&out));
    document.push_str(r#"<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#);
    let mut rels = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        "\r\n",
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#
    ));
    for (i, url) in links.iter().enumerate() {
        rels.push_str(&format!(
            r#"<Relationship Id="rIdLink{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{}" TargetMode="External"/>"#,
            i + 1,
            xml_escape(url)
        ));
    }
    rels.push_str("</Relationships>");
    crate::docx::deflated_zip(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", PACKAGE_RELS.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/styles.xml", styles().as_bytes()),
        ("word/numbering.xml", numbering(&numbered).as_bytes()),
    ])
}

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    "\r\n",
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
    r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
    r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#,
    "</Types>"
);

const PACKAGE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    "\r\n",
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
    "</Relationships>"
);

/// Nine levels of bullets (abstract list 0) and of numbers (1), indented 720 twips a level; list 1 is the bullets and
/// lists 2 on are the document's numbered lists, each with its own first number and way of counting.
fn numbering(numbered: &[List]) -> String {
    let mut s = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        "\r\n",
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#
    ));
    for id in 0..2 {
        s.push_str(&format!(r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="hybridMultilevel"/>"#));
        for level in 0..9 {
            let (format, text) = match (id, level % 3) {
                (0, _) => ("bullet", "&#8226;".to_string()),
                (_, 0) => ("decimal", format!("%{}.", level + 1)),
                (_, 1) => ("lowerLetter", format!("%{}.", level + 1)),
                _ => ("lowerRoman", format!("%{}.", level + 1)),
            };
            s.push_str(&format!(r#"<w:lvl w:ilvl="{level}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#, 720 * (level + 1)));
        }
        s.push_str("</w:abstractNum>");
    }
    s.push_str(r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    for (id, list) in (2..).zip(numbered) {
        s.push_str(&format!(r#"<w:num w:numId="{id}"><w:abstractNumId w:val="1"/>"#));
        for level in 0..9 {
            let (kind, start) = list.at(level);
            s.push_str(&format!(r#"<w:lvlOverride w:ilvl="{level}"><w:startOverride w:val="{start}"/>"#));
            if level == list.level {
                let format = match kind {
                    Kind::Lower => "lowerLetter",
                    Kind::Upper => "upperLetter",
                    Kind::LowerRoman => "lowerRoman",
                    Kind::UpperRoman => "upperRoman",
                    _ => "decimal",
                };
                s.push_str(&format!(r#"<w:lvl w:ilvl="{level}"><w:start w:val="{start}"/><w:numFmt w:val="{format}"/><w:lvlText w:val="%{}."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="{}" w:hanging="360"/></w:pPr></w:lvl>"#, level + 1, 720 * (level + 1)));
            }
            s.push_str("</w:lvlOverride>");
        }
        s.push_str("</w:num>");
    }
    s.push_str("</w:numbering>");
    s
}

/// Normal, Heading 1 to 6 (in falling sizes; not bold, which the import would read back as bold text), List Paragraph and the hyperlink character style.
fn styles() -> String {
    let mut s = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        "\r\n",
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/></w:style>"#,
        r#"<w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style>"#
    ));
    for (n, size) in (1..=6).zip([48, 36, 28, 24, 20, 16]) {
        s.push_str(&format!(
            r#"<w:style w:type="paragraph" w:styleId="Heading{n}"><w:name w:val="heading {n}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:pPr><w:keepNext/><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:sz w:val="{size}"/></w:rPr></w:style>"#,
            n - 1
        ));
    }
    s.push_str("</w:styles>");
    s
}

pub(crate) fn xml_escape(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            c => s.push(c),
        }
    }
    s
}

/// A table being written: its rows of cells, each cell the paragraphs written into it.
#[derive(Default)]
struct Table {
    rows: Vec<Vec<String>>,
    /// The writer's output before the table started, put back when it ends.
    outer: String,
}

#[derive(Default)]
struct Writer {
    /// The body written so far (inside the innermost open table cell, that cell's paragraphs).
    out: String,
    /// The open paragraph's runs, and its properties.
    runs: String,
    open: bool,
    style: Option<String>,
    centered: bool,
    indent: Option<(i64, i64)>,
    numbering: Option<(u32, u32)>,
    /// The open paragraph goes on in an item of this level.
    goes_on: Option<u32>,
    /// Inline formatting depths: bold, italic, underline, superscript, subscript.
    bold: u32,
    italic: u32,
    underline: u32,
    sup: u32,
    sub: u32,
    center_depth: u32,
    /// The open block quotations, each an indent of 720 twips.
    quotes: i64,
    /// Whitespace seen and not yet written (HTML collapses a run of it into one space), with the formatting and link
    /// it stands in.
    space: Option<(String, Option<usize>)>,
    /// The open lists' numbers: 1 for bullets.
    lists: Vec<u32>,
    /// The tables open where the outermost list began.
    list_tables: usize,
    /// The numbered lists so far.
    numbered: Vec<List>,
    tables: Vec<Table>,
    links: Vec<String>,
    link: Option<usize>,
    /// The formatting and link of the last text run of the open paragraph (None after anything else).
    last: Option<(String, Option<usize>)>,
}

impl Writer {
    fn run(&mut self, html: &str) {
        let mut rest = html;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('<') {
                if let Some(end) = after.find('>') {
                    self.tag(&after[..end]);
                    rest = &after[end + 1..];
                    continue;
                }
                self.text("<");
                rest = after;
                continue;
            }
            let end = rest.find('<').unwrap_or(rest.len());
            self.text(&decode(&rest[..end]));
            rest = &rest[end..];
        }
    }

    fn text(&mut self, text: &str) {
        for piece in text.split_inclusive(|c: char| c.is_ascii_whitespace()) {
            let word = piece.trim_end_matches(|c: char| c.is_ascii_whitespace());
            if !word.is_empty() {
                // The space before a word is written when the paragraph already has text.
                if let Some((props, link)) = self.space.take().filter(|_| self.open && !self.runs.is_empty()) {
                    self.put(" ", props, link);
                }
                self.put(word, self.props(), self.link);
            }
            if word.len() < piece.len() && self.space.is_none() {
                self.space = Some((self.props(), self.link));
            }
        }
    }

    /// The run properties of the formatting in force.
    fn props(&self) -> String {
        let mut props = String::new();
        if self.link.is_some() {
            props.push_str(r#"<w:rStyle w:val="Hyperlink"/>"#);
        }
        if self.bold > 0 {
            props.push_str("<w:b/>");
        }
        if self.italic > 0 {
            props.push_str("<w:i/>");
        }
        if self.underline > 0 {
            props.push_str(r#"<w:u w:val="single"/>"#);
        }
        if self.sup > 0 {
            props.push_str(r#"<w:vertAlign w:val="superscript"/>"#);
        } else if self.sub > 0 {
            props.push_str(r#"<w:vertAlign w:val="subscript"/>"#);
        }
        props
    }

    fn put(&mut self, text: &str, props: String, link: Option<usize>) {
        if !self.open {
            self.start(None);
        }
        // Text with the same formatting as the run before it goes into that run.
        let key = (props.clone(), link);
        if self.last.as_ref() == Some(&key) {
            let end = if link.is_some() { "</w:t></w:r></w:hyperlink>" } else { "</w:t></w:r>" };
            self.runs.truncate(self.runs.len() - end.len());
            self.runs.push_str(&xml_escape(text));
            self.runs.push_str(end);
            return;
        }
        self.last = Some(key);
        let run = format!(
            r#"<w:r>{}<w:t xml:space="preserve">{}</w:t></w:r>"#,
            if props.is_empty() { String::new() } else { format!("<w:rPr>{props}</w:rPr>") },
            xml_escape(text)
        );
        match link {
            Some(i) => self.runs.push_str(&format!(r#"<w:hyperlink r:id="rIdLink{}">{run}</w:hyperlink>"#, i + 1)),
            None => self.runs.push_str(&run),
        }
    }

    /// Opens a paragraph with this style (the list item's numbering, when in a list item, is set by the caller).
    fn start(&mut self, style: Option<&str>) {
        self.flush();
        self.open = true;
        self.style = style.map(str::to_string);
        self.centered = self.center_depth > 0;
        self.space = None;
    }

    /// Ends the open paragraph, writing it.
    fn flush(&mut self) {
        if !self.open {
            return;
        }
        self.open = false;
        // An empty paragraph shows nothing in HTML (the recipe writes one after each list item); an empty item keeps
        // its bullet or number.
        if self.runs.is_empty() && self.numbering.is_none() {
            (self.style, self.indent, self.goes_on) = (None, None, None);
            return;
        }
        let mut props = String::new();
        if let Some(s) = self.style.take() {
            props.push_str(&format!(r#"<w:pStyle w:val="{s}"/>"#));
        }
        // List 0 is no number: the paragraph stands under its item's text.
        if let Some(level) = self.goes_on.take() {
            props.push_str(&format!(r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="0"/></w:numPr>"#));
            self.indent = self.indent.or(Some((720 * (i64::from(level) + 1), 0)));
        }
        if let Some((level, id)) = self.numbering.take() {
            props.push_str(&format!(r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{id}"/></w:numPr>"#));
        }
        if let Some((left, first)) = self.indent.take() {
            let first = match first {
                f if f < 0 => format!(r#" w:hanging="{}""#, -f),
                0 => String::new(),
                f => format!(r#" w:firstLine="{f}""#),
            };
            props.push_str(&format!(r#"<w:ind w:left="{left}"{first}/>"#));
        }
        if self.centered {
            props.push_str(r#"<w:jc w:val="center"/>"#);
        }
        self.out.push_str("<w:p>");
        if !props.is_empty() {
            self.out.push_str(&format!("<w:pPr>{props}</w:pPr>"));
        }
        self.out.push_str(&std::mem::take(&mut self.runs));
        self.last = None;
        self.out.push_str("</w:p>");
    }

    fn tag(&mut self, tag: &str) {
        let tag = tag.trim();
        if tag.starts_with('!') || tag.starts_with('?') {
            return;
        }
        let (closing, tag) = match tag.strip_prefix('/') {
            Some(t) => (true, t),
            None => (false, tag),
        };
        let name_end = tag.find(|c: char| c.is_ascii_whitespace() || c == '/').unwrap_or(tag.len());
        let name = tag[..name_end].to_ascii_lowercase();
        let attrs = &tag[name_end..];
        let depth = |n: &mut u32| {
            if closing {
                *n = n.saturating_sub(1);
            } else {
                *n += 1;
            }
        };
        match name.as_str() {
            "b" | "strong" => depth(&mut self.bold),
            "i" | "em" | "it" => depth(&mut self.italic),
            "u" => depth(&mut self.underline),
            "sup" => depth(&mut self.sup),
            "sub" => depth(&mut self.sub),
            "center" => {
                depth(&mut self.center_depth);
                if !closing && self.open && self.runs.is_empty() {
                    self.centered = true;
                }
            }
            "p" | "div" | "blockquote" | "pre" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if name == "blockquote" {
                    self.quotes = if closing { (self.quotes - 1).max(0) } else { self.quotes + 1 };
                }
                if closing {
                    self.flush();
                    return;
                }
                // An item's first paragraph is the item.
                if matches!(name.as_str(), "p" | "div") && self.open && self.runs.is_empty() && self.numbering.is_some() {
                    return;
                }
                let style = name.strip_prefix('h').and_then(|n| n.parse::<u8>().ok()).map(|n| format!("Heading{n}"));
                self.start(style.as_deref());
                if name == "p" && !self.lists.is_empty() && self.tables.len() == self.list_tables {
                    self.style = Some("ListParagraph".into());
                    self.goes_on = Some(self.lists.len().saturating_sub(1).min(8) as u32);
                }
                let px = |key: &str| -> Option<i64> {
                    let at = attrs.find(key)? + key.len();
                    let v = attrs[at..].trim_start().trim_start_matches(':').trim_start();
                    let end = v.find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.')).unwrap_or(v.len());
                    v[..end].parse::<f64>().ok().map(|n| (n * 15.0).round() as i64)
                };
                let (left, first) = (px("margin-left"), px("text-indent"));
                if left.is_some() || first.is_some() || self.quotes > 0 {
                    self.indent = Some((left.unwrap_or(0) + 720 * self.quotes, first.unwrap_or(0)));
                }
            }
            "ul" | "ol" => {
                if closing {
                    self.flush();
                    self.lists.pop();
                } else {
                    if name == "ol" {
                        let kind = attr(attrs, "type").and_then(|t| Kind::of_type(&t)).unwrap_or(Kind::Decimal);
                        let start = attr(attrs, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
                        self.numbered.push(List { level: self.lists.len().min(8), kind, start });
                    }
                    if self.lists.is_empty() {
                        self.list_tables = self.tables.len();
                    }
                    self.lists.push(if name == "ol" { self.numbered.len() as u32 + 1 } else { 1 });
                }
            }
            "li" => {
                if closing {
                    self.flush();
                    return;
                }
                self.start(Some("ListParagraph"));
                let level = self.lists.len().saturating_sub(1).min(8) as u32;
                self.numbering = Some((level, self.lists.last().copied().unwrap_or(1)));
            }
            "br" => {
                if attrs.contains("page-break-before") {
                    self.flush();
                    self.out.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
                } else {
                    if !self.open {
                        self.start(None);
                    }
                    self.runs.push_str("<w:r><w:br/></w:r>");
                    self.last = None;
                    self.space = None;
                }
            }
            "a" => {
                if closing {
                    self.link = None;
                } else if let Some(url) = attr(attrs, "href") {
                    self.links.push(url);
                    self.link = Some(self.links.len() - 1);
                }
            }
            "table" => {
                self.flush();
                if closing {
                    self.end_table();
                } else {
                    let outer = std::mem::take(&mut self.out);
                    self.tables.push(Table { rows: Vec::new(), outer });
                }
            }
            "tr" if !closing => {
                self.flush();
                if let Some(t) = self.tables.last_mut() {
                    t.rows.push(Vec::new());
                }
            }
            "td" | "th" => {
                self.flush();
                if closing && !self.tables.is_empty() {
                    let cell = std::mem::take(&mut self.out);
                    let t = self.tables.last_mut().expect("a table");
                    if t.rows.is_empty() {
                        t.rows.push(Vec::new());
                    }
                    t.rows.last_mut().expect("a row").push(cell);
                } else if !closing && name == "th" {
                    self.bold += 1;
                }
                if closing && name == "th" {
                    self.bold = self.bold.saturating_sub(1);
                }
            }
            _ => {}
        }
    }

    /// The innermost table written as w:tbl into the output it interrupted; a cell needs at least one paragraph.
    fn end_table(&mut self) {
        let Some(t) = self.tables.pop() else { return };
        // Paragraphs written in the table but in no cell come after it.
        let stray = std::mem::replace(&mut self.out, t.outer);
        if t.rows.iter().all(Vec::is_empty) {
            self.out.push_str(&stray);
            return;
        }
        let columns = t.rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        self.out.push_str(r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblBorders>"#);
        for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
            self.out.push_str(&format!(r#"<w:{side} w:val="single" w:sz="4" w:space="0" w:color="auto"/>"#));
        }
        self.out.push_str("</w:tblBorders></w:tblPr><w:tblGrid>");
        for _ in 0..columns {
            self.out.push_str(r#"<w:gridCol w:w="2000"/>"#);
        }
        self.out.push_str("</w:tblGrid>");
        for row in t.rows.iter().filter(|r| !r.is_empty()) {
            self.out.push_str("<w:tr>");
            for k in 0..columns {
                let cell = row.get(k).map(String::as_str).unwrap_or("");
                self.out.push_str("<w:tc>");
                self.out.push_str(if cell.is_empty() { "<w:p/>" } else { cell });
                self.out.push_str("</w:tc>");
            }
            self.out.push_str("</w:tr>");
        }
        self.out.push_str("</w:tbl>");
        self.out.push_str(&stray);
    }
}

/// An attribute's value (quoted with " or ', or bare).
fn attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let at = lower.find(&format!("{name}="))? + name.len() + 1;
    let v = &attrs[at..];
    let value = match v.chars().next()? {
        q @ ('"' | '\'') => v[1..].split(q).next()?,
        _ => v.split(|c: char| c.is_ascii_whitespace() || c == '>').next()?,
    };
    Some(decode(value))
}

/// The text with its character references and the five named entities (and &nbsp;) decoded.
fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|&e| e <= 10);
        let decoded = end.and_then(|e| {
            let name = &rest[1..e];
            let c = if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
            } else if let Some(dec) = name.strip_prefix('#') {
                char::from_u32(dec.parse().ok()?)?
            } else {
                match name {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => '\u{a0}',
                    _ => return None,
                }
            };
            Some((c, e + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document_xml(html: &str) -> String {
        let bytes = docx(html.as_bytes());
        let parts = crate::docx::parts(&bytes).unwrap();
        String::from_utf8(crate::docx::part(&parts, "word/document.xml").unwrap().to_vec()).unwrap()
    }

    #[test]
    fn docx_writer_maps_the_html() {
        let x = document_xml("<html>\n<body>\n<h1><center>Title</center></h1><p style=\"margin-left: 50px; text-indent: -25px\">A <b>bold</b>\r\nword &#x00e9; &amp; <a href=\"http://x.y\">link</a></p>\n<ul><li>one</li></ul><table><tr><td>c1</td><td>c2</td></tr></table><br clear=\"all\" style=\"page-break-before:always\"/>\n</body>\n</html>\n");
        assert!(x.contains(r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/><w:jc w:val="center"/></w:pPr><w:r><w:t xml:space="preserve">Title</w:t></w:r></w:p>"#), "{x}");
        assert!(x.contains(r#"<w:ind w:left="750" w:hanging="375"/>"#), "{x}");
        assert!(x.contains(r#"<w:r><w:t xml:space="preserve">A </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">bold</w:t></w:r><w:r><w:t xml:space="preserve"> word é &amp; </w:t></w:r><w:hyperlink"#), "{x}");
        assert!(x.contains(r#"<w:hyperlink r:id="rIdLink1">"#), "{x}");
        assert!(x.contains(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#), "{x}");
        assert!(x.contains("<w:tc><w:p><w:r><w:t xml:space=\"preserve\">c2</w:t></w:r></w:p></w:tc>"), "{x}");
        assert!(x.contains(r#"<w:br w:type="page"/>"#), "{x}");
    }

    /// A document or cell that ends in a table, and two tables in a row, have a paragraph after the table.
    #[test]
    fn a_paragraph_follows_a_table() {
        let table = "<table><tr><td>a</td></tr></table>";
        let x = document_xml(&format!("{table}{table}<p>b</p><table><tr><td>{table}</td></tr></table>"));
        assert_eq!(x.matches("</w:tbl>").count(), 4, "{x}");
        assert_eq!(x.matches("</w:tbl><w:p/><w:tbl>").count(), 1, "{x}");
        assert_eq!(x.matches("</w:tbl><w:p>").count(), 1, "{x}");
        assert_eq!(x.matches("</w:tbl><w:p/></w:tc>").count(), 1, "{x}");
        assert!(x.contains("</w:tbl><w:p/><w:sectPr>"), "{x}");
    }

    /// The recipe's own form of lists and quotations: an empty paragraph after each item, a paragraph in a quotation.
    #[test]
    fn lists_and_quotations_of_the_recipe() {
        let html = "<ol>\n<li style=\"text-indent: 0px\">one</p><p>\n<li>two</p><p></ol><p>mid</p><ol><li>uno</p><p></ol><blockquote>\n<p>quoted</p></blockquote><p>after</p>";
        let x = document_xml(html);
        assert_eq!(x.matches("<w:p>").count(), 6, "{x}");
        let numbers: Vec<&str> = x.split("w:numId w:val=\"").skip(1).map(|t| &t[..1]).collect();
        assert_eq!(numbers, ["2", "2", "3"]);
        assert!(x.contains(r#"<w:pPr><w:ind w:left="720"/></w:pPr><w:r><w:t xml:space="preserve">quoted"#), "{x}");
        assert!(x.contains(r#"<w:p><w:r><w:t xml:space="preserve">after"#), "{x}");
    }
}
