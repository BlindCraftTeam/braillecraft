//! TEI and DocBook documents (plan line D22, BrailleCraft's own addition) written as HTML with their formulas apart
//! (`latex::Text`), which goes through the HTML import chain (`Recipe::XmlDoc`).
//!
//! Both are walked the same way: an element that stands on its own ends the paragraph being written and writes its
//! block, any other adds to the paragraph. What an element means is said by `tei` and `docbook`.

use std::collections::HashMap;

use crate::web_page::Kind;
use crate::docx::{Element, Node};
use crate::ebraille::Metadata;
use crate::epub;
use crate::latex::Text;

/// What a document gives: its text, its metadata, and what could not be brought in.
pub struct Read {
    pub text: Text,
    pub metadata: Metadata,
    pub warnings: Vec<String>,
}

/// An element or attribute name without its namespace prefix.
fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

fn attr<'a>(e: &'a Element, name: &str) -> &'a str {
    e.attrs.iter().find(|(n, _)| local(n) == name).map_or("", |(_, v)| v.trim())
}

fn children<'a>(e: &'a Element, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
    e.element_children().filter(move |c| local(&c.name) == name)
}

fn all<'a>(e: &'a Element, name: &str) -> Vec<&'a Element> {
    let mut out = Vec::new();
    e.find_all(&|c| local(&c.name) == name, &mut out);
    out
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    crate::word::escape(text, &mut out);
    out
}

fn is_tei_root(name: &str) -> bool {
    matches!(name, "TEI" | "TEI.2" | "teiCorpus" | "teiCorpus.2")
}

/// Whether the bytes are a TEI document.
pub fn is_tei(bytes: &[u8]) -> bool {
    crate::mathml::first_element(bytes).is_some_and(|n| is_tei_root(&n))
}

/// Whether the bytes are a DocBook document: its document type or its namespace near the start.
pub fn is_docbook(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(8192)]);
    head.trim_start_matches('\u{feff}').trim_start().starts_with('<') && ["DTD DocBook", "docbook.org/ns/docbook"].iter().any(|m| head.contains(m)) && !head.contains("<xsl:")
}

/// Reads the document.
pub fn read(bytes: &[u8]) -> Result<Read, String> {
    let mut missing = Vec::new();
    let source = expanded(&crate::fb2::decoded(bytes), &mut missing)?;
    let source = with_names(&source);
    let root = crate::docx::read_xml(&source).map_err(|e| crate::tr!("The document could not be read: {e}.", e))?;
    let tei = is_tei_root(local(&root.name));
    let mut w = Writer { text: Text::marked(&source), out: String::new(), run: String::new(), titles: titles(&root), tei, missing, numbered: 0, counted: 0, undefined: Vec::new() };
    let mut warnings = Vec::new();
    let metadata = if tei { tei_metadata(&root) } else { docbook_metadata(&root) };
    w.element(&root, 0);
    w.end();
    warnings.extend(left_out(std::mem::take(&mut w.missing)));
    if !w.undefined.is_empty() {
        warnings.push(crate::tr!("The document uses names that are defined in other files, and they stand in the text as they are: {}.", listed(&w.undefined)));
    }
    if epub::strip_tags(&w.out).trim().is_empty() {
        return Err(crate::mark!("The document has no text.").into());
    }
    w.text.html = w.out;
    Ok(Read { text: w.text, metadata, warnings })
}

/// The first of them, and how many more there are.
/// The message that names the files a document takes in, which are not read.
pub(crate) fn left_out(mut names: Vec<String>) -> Option<String> {
    names.dedup();
    (!names.is_empty()).then(|| crate::tr!("The document takes in parts that are not in its file, and they are left out: {}.", listed(&names)))
}

fn listed(names: &[String]) -> String {
    const SHOWN: usize = 20;
    let more = names.len().saturating_sub(SHOWN);
    let shown = names[..names.len() - more].join(", ");
    if more == 0 { shown } else { crate::tr!("{shown} and {more} more", shown, more) }
}

/// The title of every element that has an id, for the references that show it.
fn titles(root: &Element) -> HashMap<String, String> {
    let mut found = Vec::new();
    root.find_all(&|e| !attr(e, "id").is_empty(), &mut found);
    let title = |e: &Element| {
        let own = e.element_children().find(|c| matches!(local(&c.name), "title" | "head"));
        let info = e.element_children().filter(|c| local(&c.name).ends_with("info")).find_map(|i| children(i, "title").next());
        Some(match attr(e, "xreflabel") {
            "" => words(&own.or(info)?.text()),
            label => label.to_string(),
        })
    };
    found.into_iter().filter_map(|e| Some((attr(e, "id").to_string(), title(e)?))).collect()
}

// ------------------------------------------------------------------ entities

/// The text with the entities its document type declares written out. Those of other files go to `missing`. Text marked as CDATA stays as it is.
fn expanded(source: &str, missing: &mut Vec<String>) -> Result<String, String> {
    let mut entities = HashMap::new();
    let mut body = source;
    let mut kept = String::with_capacity(source.len());
    if let Some(at) = source.find("<!DOCTYPE") {
        let end = at + doctype(&source[at..], &mut entities, missing);
        kept.push_str(&source[..at]);
        body = &source[end..];
    }
    let limit = source.len() * 4 + (1 << 20);
    while let Some(at) = body.find("<![CDATA[") {
        kept.push_str(&with_entities(&body[..at], &entities, missing, 0, limit)?);
        let end = body[at..].find("]]>").map_or(body.len(), |e| at + e + 3);
        kept.push_str(&body[at..end]);
        body = &body[end..];
    }
    kept.push_str(&with_entities(body, &entities, missing, 0, limit)?);
    Ok(kept)
}

/// Reads the entities a document type declares (Some: its text; None: another file); its length.
fn doctype(text: &str, entities: &mut HashMap<String, Option<String>>, missing: &mut Vec<String>) -> usize {
    let mut at = 9;
    let mut inside = false;
    while let Some(step) = text[at..].find(['[', ']', '>', '<', '"', '\'']) {
        at += step;
        let rest = &text[at..];
        let mark = rest.as_bytes()[0];
        match mark {
            b'"' | b'\'' => at += rest[1..].find(char::from(mark)).map_or(rest.len(), |e| e + 2),
            b'[' => (inside, at) = (true, at + 1),
            b']' => (inside, at) = (false, at + 1),
            b'>' if !inside => return at + 1,
            b'<' if rest.starts_with("<!--") => at += rest.find("-->").map_or(rest.len(), |e| e + 3),
            b'<' => {
                let end = epub::tag_end(rest, 0);
                if let Some(declared) = rest[..end].strip_prefix("<!ENTITY").map(str::trim_start).filter(|d| !d.starts_with('%')) {
                    let name: String = declared.chars().take_while(|c| !c.is_whitespace()).collect();
                    let value = declared[name.len()..].trim_start();
                    let quoted = |v: &str| v.chars().next().filter(|c| matches!(c, '"' | '\'')).and_then(|q| v[1..].split(q).next().map(str::to_string));
                    if value.starts_with(['"', '\'']) {
                        // The first declaration of a name counts.
                        entities.entry(name).or_insert(quoted(value));
                    } else if let Some(file) = value.trim_end_matches(['>', ' ', '\n']).rsplit_once(char::is_whitespace).and_then(|(_, f)| quoted(f)) {
                        entities.entry(name.clone()).or_insert(None);
                        if text.contains(&format!("&{name};")) {
                            missing.push(file);
                        }
                    }
                }
                at += end;
            }
            _ => at += 1,
        }
        if at >= text.len() {
            break;
        }
    }
    text.len()
}

fn with_entities(text: &str, entities: &HashMap<String, Option<String>>, missing: &mut Vec<String>, depth: usize, limit: usize) -> Result<String, String> {
    if entities.is_empty() {
        return Ok(text.to_string());
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let name = rest[1..].split_once(';').map_or("", |(name, _)| name);
        match entities.get(name) {
            Some(value) => {
                if let Some(value) = value.as_ref().filter(|_| depth < 16) {
                    out.push_str(&with_entities(value, entities, missing, depth + 1, limit)?);
                }
                rest = &rest[name.len() + 2..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
        if out.len() > limit {
            return Err(crate::mark!("The document's entities write out to more text than a document holds.").into());
        }
    }
    out.push_str(rest);
    Ok(out)
}

/// The text with named characters as characters, and the entities nothing defines as their names, each an element of its
/// own (`NAME`) in text.
fn with_names(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    let mut in_tag = false;
    while let Some(at) = rest.find(['&', '<', '>']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("<![CDATA[") {
            let end = rest.find("]]>").map_or(rest.len(), |e| e + 3);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let mark = rest.as_bytes()[0];
        let name = rest[1..].split_once(';').map_or("", |(name, _)| name);
        let named = name.starts_with(|c: char| c.is_alphabetic()) && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if mark == b'&' && named && !matches!(name, "amp" | "lt" | "gt" | "quot" | "apos") {
            let entity = &rest[..name.len() + 2];
            let character = crate::mathml::named_characters(entity);
            rest = &rest[entity.len()..];
            if !character.ends_with(&entity[1..]) {
                out.push_str(&character);
                continue;
            }
            // In an attribute (a language, an address) a name says nothing.
            if in_tag {
                continue;
            }
            out.push_str(&format!("<{NAME}>{name}</{NAME}>"));
        } else {
            in_tag = if mark == b'&' { in_tag } else { mark == b'<' };
            out.push(char::from(mark));
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------ writing

/// The element a name defined in another file becomes.
const NAME: &str = "bcname";

/// A line break of the printed page: a space in a paragraph, a line break in a title.
const LINE: &str = "<lb/>";

const NEW_PAGE: &str = "<bc:hardpage/>";

/// A list's item: its terms, and what is said of them.
type Item<'a> = (Vec<&'a Element>, Option<&'a Element>);

struct Writer {
    text: Text,
    /// The blocks written.
    out: String,
    /// The paragraph being written.
    run: String,
    titles: HashMap<String, String>,
    tei: bool,
    missing: Vec<String>,
    /// How many numbered lists the text lies in, and the last number of the one written last.
    numbered: usize,
    counted: i64,
    /// The names defined in other files that stand in the text.
    undefined: Vec<String>,
}

impl Writer {
    /// An element inside a section of `level` (its title's heading; 0 in a box, whose title is a bold line).
    fn element(&mut self, e: &Element, level: usize) {
        match local(&e.name) {
            "math" => match crate::mathml::latex(e) {
                Ok(latex) => {
                    let place = self.text.put(&latex, attr(e, "display") == "block");
                    self.run.push_str(&place);
                }
                Err(error) => self.missing.push(error.trim_end_matches('.').to_string()),
            },
            "include" => self.missing.push(attr(e, "href").to_string()),
            NAME => self.flow(e, level),
            _ if self.tei => self.tei(e, level),
            _ => self.docbook(e, level),
        }
    }

    fn flow(&mut self, e: &Element, level: usize) {
        if e.name == NAME && !self.undefined.contains(&e.text()) {
            self.undefined.push(e.text());
        }
        for c in &e.children {
            match c {
                Node::Text(t) => crate::word::escape(t, &mut self.run),
                Node::Element(c) => self.element(c, level),
                Node::Pi(_) => {}
            }
        }
    }

    /// Ends the paragraph being written.
    fn end(&mut self) {
        let run = std::mem::take(&mut self.run);
        if !run.trim().is_empty() {
            self.out.push_str(&format!("<p>{}</p>\n", run.trim().replace(LINE, " ")));
        }
    }

    /// The element's content between ends of paragraphs.
    fn blocks(&mut self, e: &Element, level: usize) {
        self.end();
        self.flow(e, level);
        self.end();
    }

    /// What `write` writes, by itself.
    fn apart(&mut self, write: impl FnOnce(&mut Self)) -> String {
        let (out, run) = (std::mem::take(&mut self.out), std::mem::take(&mut self.run));
        write(self);
        self.end();
        self.run = run;
        std::mem::replace(&mut self.out, out)
    }

    /// The element's content as one run of text.
    fn inline(&mut self, e: &Element) -> String {
        let (out, run) = (std::mem::take(&mut self.out), std::mem::take(&mut self.run));
        self.flow(e, 0);
        let blocks = std::mem::replace(&mut self.out, out).replace("</p>\n<p>", " ").replace("<p>", "").replace("</p>\n", " ");
        blocks + &std::mem::replace(&mut self.run, run)
    }

    fn block(&mut self, name: &str, inside: &str) {
        self.end();
        if !inside.trim().is_empty() {
            self.out.push_str(&format!("<{name}>{}</{}>\n", inside.trim(), name.split(' ').next().unwrap_or(name)));
        }
    }

    fn title(&mut self, e: &Element, level: usize) {
        let text = self.inline(e).trim().replace(LINE, "<br/>");
        if level == 0 && !text.is_empty() {
            self.block("p", &format!("<strong>{text}</strong>"));
        } else {
            self.block(&format!("h{}", level.min(6)), &text);
        }
    }

    /// A new braille page, when there is text before it.
    fn new_page(&mut self) {
        self.end();
        if !self.out.is_empty() && !self.out.ends_with(NEW_PAGE) {
            self.out.push_str(NEW_PAGE);
        }
    }

    fn wrapped(&mut self, tag: &str, e: &Element) {
        let inside = self.inline(e);
        if !inside.trim().is_empty() {
            self.run.push_str(&format!("<{tag}>{inside}</{tag}>"));
        }
    }

    fn quoted(&mut self, e: &Element) {
        let inside = self.inline(e);
        // Many documents have the marks in their text.
        let marked = |c: char| matches!(c, '"' | '\'' | '\u{2018}'..='\u{201f}' | '«' | '»' | '‹' | '›');
        if inside.trim_start().starts_with(marked) || self.run.ends_with(marked) {
            self.run.push_str(&inside);
        } else {
            self.run.push_str(&format!("\u{201c}{inside}\u{201d}"));
        }
    }

    fn quotation(&mut self, e: &Element) {
        let inside = self.apart(|w| w.flow(e, 0));
        self.block("blockquote", &inside);
    }

    /// A link: its text, with the address when it leads to the web.
    fn link(&mut self, e: &Element, address: &str) {
        let inside = self.inline(e);
        let inside = if inside.trim().is_empty() { escaped(address) } else { inside };
        if address.contains("://") || address.starts_with("mailto:") {
            self.run.push_str(&format!("<a href=\"{}\">{inside}</a>", escaped(address).replace('"', "&quot;")));
        } else {
            self.run.push_str(&inside);
        }
    }

    /// A list of items: each a term, if it has one, and what is said of it.
    fn list(&mut self, tag: &str, items: Vec<Item>) {
        self.end();
        let mut inside = String::new();
        for (terms, e) in items {
            let terms: Vec<String> = terms.into_iter().map(|t| self.inline(t).trim().to_string()).filter(|t| !t.is_empty()).collect();
            let term = if terms.is_empty() { String::new() } else { format!("<strong>{}</strong> ", terms.join(", ")) };
            let text = e.map(|e| self.apart(|w| w.flow(e, 0))).unwrap_or_default();
            // The number the document gives the item.
            let own = e.map(|e| attr(e, if self.tei { "n" } else { "override" }).trim()).filter(|n| !n.is_empty() && self.numbered > 0 && tag.starts_with("ol"));
            let begin = own.map_or_else(
                || "<li>".to_string(),
                |n| match n.parse::<i64>() {
                    // DocBook's list counts on from it.
                    Ok(n) if !self.tei => format!("<li value=\"{n}\">"),
                    _ => crate::web_page::item_tag(&if n.ends_with(|c: char| c.is_alphanumeric()) { format!("{n}.") } else { n.to_string() }),
                },
            );
            inside.push_str(&format!("{begin}{term}{}</li>\n", unwrapped(&text).trim_end()));
        }
        self.block(tag, &inside);
    }

    /// A numbered list: how it counts is said by the document, else by its depth, as DocBook's own style sheets do.
    fn numbered(&mut self, tag: &str, items: Vec<Item>) {
        self.numbered += 1;
        self.list(tag, items);
        self.numbered -= 1;
    }

    /// The start tag of a DocBook numbered list.
    fn counted(&mut self, e: &Element, items: usize) -> String {
        let kind = match attr(e, "numeration") {
            "arabic" => Kind::Decimal,
            "loweralpha" => Kind::Lower,
            "upperalpha" => Kind::Upper,
            "lowerroman" => Kind::LowerRoman,
            "upperroman" => Kind::UpperRoman,
            _ => [Kind::Decimal, Kind::Lower, Kind::LowerRoman, Kind::Upper, Kind::UpperRoman][self.numbered % 5],
        };
        let start = if attr(e, "continuation") == "continues" { self.counted + 1 } else { attr(e, "startingnumber").trim().parse().unwrap_or(1) };
        self.counted = start + items as i64 - 1;
        crate::web_page::numbered(kind, "%.", start)
    }

    /// `text` before the first paragraph of the blocks.
    fn led(&mut self, text: &str, blocks: &str) {
        self.end();
        match blocks.strip_prefix("<p>") {
            Some(rest) if !text.trim().is_empty() => self.out.push_str(&format!("<p>{} {rest}", text.trim())),
            _ => {
                self.block("p", text);
                self.out.push_str(blocks);
            }
        }
    }

    /// The table rows inside `e`; a cell that spans others is followed, or has below it, empty ones.
    fn table(&mut self, e: &Element) {
        let mut rows = Vec::new();
        table_rows(e, &mut rows);
        let columns: Vec<&str> = all(e, "colspec").into_iter().map(|c| attr(c, "colname")).collect();
        let mut below: Vec<usize> = Vec::new();
        let mut inside = String::new();
        for (row, head) in rows {
            let mut cells = Vec::new();
            let covered = |cells: &mut Vec<String>, below: &mut Vec<usize>| {
                while let Some(left) = below.get_mut(cells.len()).filter(|n| **n > 0) {
                    *left -= 1;
                    cells.push("<td></td>".to_string());
                }
            };
            for cell in row.element_children().filter(|c| matches!(local(&c.name), "entry" | "td" | "th" | "cell" | "entrytbl")) {
                covered(&mut cells, &mut below);
                let place = |name: &str| columns.iter().position(|c| !c.is_empty() && *c == attr(cell, name));
                let wide = match (place("namest"), place("nameend")) {
                    (Some(from), Some(to)) if to > from => to - from + 1,
                    _ => attr(cell, "colspan").parse().or_else(|_| attr(cell, "cols").parse()).unwrap_or(1),
                };
                let more: usize = attr(cell, "morerows").parse().unwrap_or(0);
                let deep = more.max(attr(cell, "rowspan").parse().or_else(|_| attr(cell, "rows").parse()).unwrap_or(1usize).saturating_sub(1));
                let head = head || local(&cell.name) == "th" || attr(cell, "role") == "label" || attr(row, "role") == "label";
                let tag = if head { "th" } else { "td" };
                let text = self.apart(|w| w.flow(cell, 0));
                let text = text.trim().replace("</p>\n<p>", "<br/>").replace("<p>", "").replace("</p>", "");
                for k in 0..wide.clamp(1, 100) {
                    let at = cells.len();
                    below.resize(below.len().max(at + 1), 0);
                    below[at] = deep.min(10_000);
                    cells.push(format!("<{tag}>{}</{tag}>", if k == 0 { text.as_str() } else { "" }));
                }
            }
            covered(&mut cells, &mut below);
            inside.push_str(&format!("<tr>{}</tr>\n", cells.concat()));
        }
        self.block("table", &inside);
    }

    // -------------------------------------------------------------- DocBook

    fn docbook(&mut self, e: &Element, level: usize) {
        let name = local(&e.name);
        let nested = |e: &Element, names: &[&str]| e.element_children().filter(|c| names.contains(&local(&c.name))).cloned().collect::<Vec<_>>();
        match name {
            "set" | "book" | "part" | "article" | "chapter" | "appendix" | "preface" | "reference" | "refentry" | "glossary" | "glossdiv" | "bibliography"
            | "bibliodiv" | "colophon" | "dedication" | "acknowledgements" | "topic" | "section" | "simplesect" | "sect1" | "sect2" | "sect3" | "sect4" | "sect5"
            | "refsection" | "refsect1" | "refsect2" | "refsect3" | "refsynopsisdiv" | "partintro" => {
                let level = level + 1;
                let begins_page = !name.contains("sect") && !matches!(name, "topic" | "refsynopsisdiv" | "partintro" | "glossdiv" | "bibliodiv");
                if level == 2 && begins_page {
                    self.new_page();
                }
                self.end();
                let titled = children(e, "title").next().is_some();
                if name == "refsynopsisdiv" && !titled {
                    self.block(&format!("h{}", level.min(6)), "Synopsis");
                }
                // The title may come after or in the information about the section; it is written first.
                // A manual page's title is the name it gives with its purpose.
                let named = children(e, "refnamediv").next().is_some();
                let info = e.element_children().find(|c| local(&c.name).ends_with("info")).filter(|_| !named);
                let own = |e: &Element, name: &str| children(e, name).next().cloned();
                for (kind, level) in [("title", level), ("subtitle", level + 1)] {
                    if let Some(title) = own(e, kind).or_else(|| own(info?, kind)) {
                        self.title(&title, level);
                    }
                }
                for c in &e.children {
                    match c {
                        Node::Element(c) if matches!(local(&c.name), "title" | "subtitle" | "titleabbrev") => {}
                        Node::Element(c) => self.element(c, level),
                        _ => {}
                    }
                }
                self.end();
            }
            "info" | "bookinfo" | "articleinfo" | "setinfo" | "chapterinfo" | "sectioninfo" | "refentryinfo" | "sect1info" | "sect2info" | "partinfo" | "appendixinfo"
            | "prefaceinfo" | "blockinfo" | "objectinfo" | "glossaryinfo" | "bibliographyinfo" | "referenceinfo" => {
                for c in e.element_children() {
                    match local(&c.name) {
                        "author" | "corpauthor" | "editor" | "collab" => self.block("p", &escaped(&person(c))),
                        "authorgroup" => c.element_children().filter(|c| local(&c.name) != "othercredit").for_each(|a| self.block("p", &escaped(&person(a)))),
                        "copyright" => {
                            let years = children(c, "year").map(|y| words(&y.text())).collect::<Vec<_>>().join(", ");
                            let holders = children(c, "holder").map(|y| words(&y.text())).collect::<Vec<_>>().join(", ");
                            self.block("p", &escaped(&format!("© {years} {holders}")));
                        }
                        "abstract" | "legalnotice" => self.blocks(c, 0),
                        _ => {}
                    }
                }
            }
            "title" | "bridgehead" => self.title(e, if name == "title" { level } else { level + 1 }),
            "indexterm" | "index" | "toc" | "lot" | "remark" | "refmeta" | "titleabbrev" | "footnoteref" | "colspec" | "spanspec" | "revhistory" | "keywordset"
            | "subjectset" | "areaspec" | "anchor" | "co" | "coref" | "imageobject" | "videoobject" | "audioobject" | "imageobjectco" => {}
            "para" | "simpara" | "caption" | "attribution" | "refpurpose" | "legalnotice" | "abstract" | "answer" | "question" | "lineannotation" => self.blocks(e, 0),
            "formalpara" => {
                let title: String = children(e, "title").map(|t| self.inline(t)).collect();
                let rest = self.apart(|w| e.element_children().filter(|c| local(&c.name) != "title").for_each(|c| w.element(c, 0)));
                self.led(&format!("<strong>{}</strong>", title.trim()), &rest);
            }
            "blockquote" | "epigraph" => self.quotation(e),
            "note" | "tip" | "warning" | "caution" | "important" | "danger" | "notice" => {
                if children(e, "title").next().is_none() {
                    let kind = name[..1].to_uppercase() + &name[1..];
                    self.block("p", &format!("<strong>{kind}</strong>"));
                }
                self.blocks(e, 0);
            }
            "itemizedlist" | "orderedlist" | "procedure" | "substeps" | "stepalternatives" | "calloutlist" => {
                for c in e.element_children().filter(|c| !matches!(local(&c.name), "listitem" | "step" | "callout")) {
                    self.element(c, 0);
                }
                let items: Vec<Item> = e.element_children().filter(|c| matches!(local(&c.name), "listitem" | "step" | "callout")).map(|c| (Vec::new(), Some(c))).collect();
                if matches!(name, "itemizedlist" | "calloutlist") {
                    self.list("ul", items);
                } else {
                    let tag = self.counted(e, items.len());
                    self.numbered(&tag, items);
                }
            }
            "simplelist" if attr(e, "type") == "inline" => {
                let members: Vec<String> = children(e, "member").map(|m| self.inline(m)).collect();
                self.run.push_str(&members.join(", "));
            }
            "simplelist" => self.list("ul", children(e, "member").map(|m| (Vec::new(), Some(m))).collect()),
            "variablelist" | "glosslist" => {
                children(e, "title").for_each(|t| self.title(t, 0));
                let entries = e.element_children().filter(|c| matches!(local(&c.name), "varlistentry" | "glossentry"));
                self.list("ul", entries.map(term_and_text).collect());
            }
            "glossentry" => {
                let (terms, text) = term_and_text(e);
                let terms: Vec<String> = terms.into_iter().map(|t| self.inline(t).trim().to_string()).collect();
                let text = text.map(|t| self.apart(|w| w.flow(t, 0))).unwrap_or_default();
                self.led(&format!("<strong>{}</strong>", terms.join(", ")), &text);
            }
            "table" | "informaltable" => {
                children(e, "title").chain(children(e, "caption")).for_each(|t| self.title(t, 0));
                self.table(e);
            }
            "programlisting" | "screen" | "synopsis" | "classsynopsisinfo" | "funcsynopsisinfo" => {
                self.end();
                self.out.push_str(&crate::web_page::kept_lines(&escaped(&e.text()), true));
            }
            "literallayout" | "address" => {
                let text = self.inline(e);
                self.end();
                self.out.push_str(&crate::web_page::kept_lines(&text, false));
            }
            "cmdsynopsis" | "funcsynopsis" => self.blocks(e, 0),
            "arg" | "group" => {
                let parts: Vec<String> = if name == "group" { e.element_children().map(|c| self.inline(c).trim().to_string()).collect() } else { vec![self.inline(e)] };
                let inside = parts.join(" | ");
                let more = if attr(e, "rep") == "repeat" { "..." } else { "" };
                let (open, close) = match attr(e, "choice") {
                    "plain" => ("", ""),
                    "req" => ("{", "}"),
                    _ => ("[", "]"),
                };
                self.run.push_str(&format!(" {open}{}{close}{more} ", inside.trim()));
            }
            "funcprototype" => {
                self.end();
                let first: String = children(e, "funcdef").map(|d| self.inline(d)).collect();
                let given: Vec<String> = nested(e, &["paramdef", "void", "varargs"]).iter().map(|p| if local(&p.name) == "paramdef" { self.inline(p).trim().to_string() } else if local(&p.name) == "void" { "void".into() } else { "...".into() }).collect();
                self.block("p", &format!("<code>{}({})</code>", words(&first), words(&given.join(", "))));
            }
            "refnamediv" => {
                let names: Vec<String> = children(e, "refname").map(|n| self.inline(n).trim().to_string()).collect();
                self.block(&format!("h{}", level.clamp(1, 6)), &names.join(", "));
                nested(e, &["refpurpose"]).iter().for_each(|p| self.element(p, level));
            }
            "footnote" => {
                let inside = self.inline(e);
                self.run.push_str(&format!(" ({})", inside.trim()));
            }
            "mediaobject" | "inlinemediaobject" | "mediaobjectco" | "graphic" | "inlinegraphic" => {
                let alt = all(e, "alt").into_iter().chain(all(e, "textobject")).map(|a| self.inline(a)).find(|a| !a.trim().is_empty()).unwrap_or_default();
                if name.starts_with("inline") {
                    self.run.push_str(alt.trim());
                } else {
                    self.block("p", &alt);
                    nested(e, &["caption"]).iter().for_each(|c| self.element(c, 0));
                }
            }
            "biblioentry" => {
                let parts: Vec<String> = e.element_children().map(|c| if matches!(local(&c.name), "author" | "editor") { escaped(&person(c)) } else { self.inline(c) }).map(|t| words(&t)).filter(|t| !t.is_empty()).collect();
                self.block("p", &parts.join(". "));
            }
            "bibliomixed" | "example" | "informalexample" | "figure" | "informalfigure" | "sidebar" | "equation" | "informalequation" | "qandaset" | "qandaentry"
            | "qandadiv" | "msgset" | "task" => self.blocks(e, 0),
            "xref" => {
                let title = self.titles.get(attr(e, "endterm")).or_else(|| self.titles.get(attr(e, "linkend")));
                let title = escaped(title.map_or(attr(e, "linkend"), String::as_str));
                self.run.push_str(&title);
            }
            "ulink" => self.link(e, attr(e, "url")),
            "link" => self.link(e, attr(e, "href")),
            "keycombo" | "menuchoice" => {
                let keys: Vec<String> = e.element_children().filter(|c| local(&c.name) != "shortcut").map(|k| self.inline(k).trim().to_string()).collect();
                self.run.push_str(&keys.join(if name == "keycombo" { "+" } else { " &gt; " }));
                if let Some(shortcut) = children(e, "shortcut").next() {
                    let keys = self.inline(shortcut);
                    self.run.push_str(&format!(" ({})", keys.trim()));
                }
            }
            "quote" => self.quoted(e),
            "emphasis" if ["bold", "strong"].contains(&attr(e, "role")) => self.wrapped("strong", e),
            "emphasis" | "citetitle" | "replaceable" | "firstterm" | "foreignphrase" => self.wrapped("em", e),
            "superscript" => self.wrapped("sup", e),
            "subscript" => self.wrapped("sub", e),
            "code" | "literal" | "command" | "filename" | "option" | "parameter" | "function" | "varname" | "userinput" | "computeroutput" | "constant" | "envar"
            | "systemitem" | "markup" | "tag" | "sgmltag" | "prompt" | "classname" | "methodname" | "type" | "structname" | "structfield" | "property" | "symbol"
            | "errorname" | "returnvalue" | "uri" | "package" | "keysym" => {
                // Code inside code stays one piece of code.
                let inside = self.inline(e).replace("<code>", "").replace("</code>", "");
                if !inside.trim().is_empty() {
                    self.run.push_str(&format!("<code>{}</code>", inside.trim()));
                }
            }
            "email" => {
                let inside = self.inline(e);
                self.run.push_str(&format!("&lt;{}&gt;", inside.trim()));
            }
            // Elements within a line, and any other: their content.
            _ => self.flow(e, level),
        }
    }

    // -------------------------------------------------------------- TEI

    fn tei(&mut self, e: &Element, level: usize) {
        let name = local(&e.name);
        let rend = format!("{} {}", attr(e, "rend"), attr(e, "rendition")).to_lowercase();
        let has = |names: &[&str]| e.element_children().any(|c| names.contains(&local(&c.name)));
        match name {
            "TEI" | "TEI.2" => {
                self.new_page();
                // Without a title page the header's title and authors begin the document.
                if all(e, "docTitle").is_empty() && all(e, "titlePart").is_empty() {
                    let m = tei_metadata(e);
                    m.titles.iter().take(1).for_each(|t| self.block("h1", &escaped(t)));
                    m.creators.iter().for_each(|c| self.block("p", &escaped(c)));
                }
                self.flow(e, 0);
                self.end();
            }
            "text" | "floatingText" => self.blocks(e, level.max(1)),
            "front" | "body" | "back" | "group" => {
                // The body goes on after the header's title.
                if name == "back" || (name == "body" && self.out.contains("</p>\n") && self.out.contains(NEW_PAGE)) {
                    self.new_page();
                }
                self.blocks(e, level);
            }
            "div" | "div1" | "div2" | "div3" | "div4" | "div5" | "div6" | "div7" | "div0" => {
                if level == 1 && self.out.contains("</p>") {
                    self.new_page();
                }
                self.blocks(e, level + 1);
            }
            "teiHeader" | "facsimile" | "sourceDoc" | "standOff" | "fw" | "del" | "graphic" | "cb" | "gb" | "milestone" | "anchor" | "index" | "rdg" | "handShift" | "divGen" => {}
            "head" => self.title(e, level),
            "docTitle" if has(&["titlePart"]) => self.flow(e, level),
            "docTitle" => self.title(e, 1),
            "titlePart" => self.title(e, if matches!(attr(e, "type"), "sub" | "desc" | "alt" | "short") { 2 } else { 1 }),
            "p" | "ab" | "titlePage" | "docAuthor" | "byline" | "docImprint" | "docEdition" | "docDate" | "imprimatur" | "opener" | "closer" | "salute" | "signed" | "dateline"
            | "trailer" | "argument" | "postscript" | "castItem" | "performance" | "prologue" | "epilogue" | "set" | "listBibl" | "biblStruct" | "figure" | "lg" => self.blocks(e, 0),
            "l" => {
                if !self.run.trim().is_empty() {
                    self.run.push_str("<br/>");
                }
                let line = self.inline(e);
                self.run.push_str(line.trim());
            }
            "sp" => {
                let speaker: String = children(e, "speaker").map(|s| self.inline(s)).collect();
                let said = self.apart(|w| e.element_children().filter(|c| local(&c.name) != "speaker").for_each(|c| w.element(c, 0)));
                let speaker = if speaker.trim().is_empty() { String::new() } else { format!("<strong>{}</strong>", speaker.trim()) };
                self.led(&speaker, &said);
            }
            "stage" => {
                let inside = self.inline(e);
                if self.run.trim().is_empty() {
                    self.block("p", &format!("<em>{}</em>", inside.trim()));
                } else {
                    self.run.push_str(&format!(" <em>{}</em> ", inside.trim()));
                }
            }
            // A play's characters are lists, each group under its name.
            "castList" | "castGroup" => {
                self.end();
                let mut items: Vec<Item> = Vec::new();
                for c in e.element_children() {
                    if local(&c.name) == "castItem" {
                        // One without words only names a character for the file's own use.
                        if !words(&c.text()).is_empty() {
                            items.push((Vec::new(), Some(c)));
                        }
                        continue;
                    }
                    if !items.is_empty() {
                        self.list("ul", std::mem::take(&mut items));
                    }
                    self.element(c, 0);
                }
                if !items.is_empty() {
                    self.list("ul", items);
                }
                self.end();
            }
            "epigraph" | "cit" => self.quotation(e),
            "quote" | "q" | "said" if has(&["p", "lg", "l", "ab", "list", "sp"]) => self.quotation(e),
            "quote" | "q" | "said" | "soCalled" => self.quoted(e),
            "list" => {
                children(e, "head").for_each(|t| self.title(t, 0));
                let mut items = Vec::new();
                let mut terms = Vec::new();
                for c in e.element_children() {
                    match local(&c.name) {
                        "label" => terms.push(c),
                        "item" => items.push((std::mem::take(&mut terms), Some(c))),
                        _ => {}
                    }
                }
                if !terms.is_empty() {
                    items.push((terms, None));
                }
                // Labels are the numbers, or the terms, of the items they stand before.
                if ["ordered", "numbered"].iter().any(|o| attr(e, "type") == *o || rend.contains(o)) && items.iter().all(|(terms, _)| terms.is_empty()) {
                    self.numbered("ol", items);
                } else {
                    self.list("ul", items);
                }
            }
            "table" => {
                children(e, "head").for_each(|t| self.title(t, 0));
                self.table(e);
            }
            "address" => {
                let lines: Vec<String> = e.element_children().map(|l| self.inline(l).trim().to_string()).collect();
                self.block("p", &lines.join("<br/>"));
            }
            "note" => {
                if self.run.trim().is_empty() {
                    self.blocks(e, 0);
                } else {
                    let inside = self.inline(e);
                    self.run.push_str(&format!(" ({})", inside.trim()));
                }
            }
            "pb" => {
                let page = epub::page_label_element(attr(e, "n")).unwrap_or_default();
                if self.run.trim().is_empty() {
                    self.out.push_str(&page);
                } else {
                    self.run.push_str(&page);
                }
            }
            "lb" if attr(e, "break") == "no" => self.run.truncate(self.run.trim_end().len()),
            "lb" => self.run.push_str(LINE),
            "space" => self.run.push(' '),
            "gap" => self.run.push_str("[...]"),
            // The reading a reader is meant to have.
            "choice" => {
                let best = ["corr", "reg", "expan"].iter().find_map(|n| children(e, n).next()).or_else(|| e.element_children().next());
                if let Some(best) = best {
                    self.flow(best, level);
                }
            }
            "formula" if ["tex", "latex"].contains(&attr(e, "notation").to_lowercase().as_str()) => {
                let source = e.text();
                let source = source.trim();
                let bare = [("$$", "$$"), ("\\[", "\\]"), ("\\(", "\\)"), ("$", "$")].iter().find_map(|(a, b)| source.strip_prefix(a)?.strip_suffix(b));
                let place = self.text.put(bare.unwrap_or(source), false);
                self.run.push_str(&place);
            }
            "ref" | "ptr" => {
                let target = attr(e, "target");
                match self.titles.get(target.trim_start_matches('#')).filter(|_| name == "ptr") {
                    Some(title) => self.run.push_str(&escaped(title)),
                    None if name == "ptr" && !target.contains("://") => {}
                    None => self.link(e, target),
                }
            }
            "bibl" if self.run.trim().is_empty() => self.blocks(e, 0),
            "hi" | "emph" | "title" | "foreign" | "term" | "mentioned" | "gloss" => {
                let is = |words: &[&str]| words.iter().any(|w| rend.contains(w));
                let tag = if is(&["sup"]) {
                    "sup"
                } else if is(&["sub"]) {
                    "sub"
                } else if is(&["bold", "strong"]) || rend.trim() == "b" {
                    "strong"
                } else if is(&["ital"]) || rend.trim() == "i" || matches!(name, "emph" | "foreign") || (name == "title" && !["a", "u"].contains(&attr(e, "level"))) {
                    "em"
                } else if is(&["underline"]) {
                    "u"
                } else {
                    ""
                };
                if tag.is_empty() {
                    self.flow(e, level);
                } else {
                    self.wrapped(tag, e);
                }
            }
            "code" => self.wrapped("code", e),
            "eg" => {
                self.end();
                self.out.push_str(&crate::web_page::kept_lines(&escaped(&e.text()), true));
            }
            _ => self.flow(e, level),
        }
    }
}

/// Blocks as a list item holds them: the first paragraph is the item's own text.
pub(crate) fn unwrapped(blocks: &str) -> String {
    match blocks.strip_prefix("<p>") {
        Some(rest) => rest.replacen("</p>\n", "", 1),
        None => blocks.to_string(),
    }
}

/// The terms of a list entry and the element that explains them.
fn term_and_text(e: &Element) -> (Vec<&Element>, Option<&Element>) {
    let named = |names: &'static [&'static str]| e.element_children().filter(move |c| names.contains(&local(&c.name)));
    (named(&["term", "glossterm"]).collect(), named(&["listitem", "glossdef", "glosssee"]).next())
}

/// The rows of a table, and whether each is a heading; a table in a cell keeps its own.
fn table_rows<'a>(e: &'a Element, out: &mut Vec<(&'a Element, bool)>) {
    for c in e.element_children() {
        match local(&c.name) {
            "row" | "tr" => out.push((c, local(&e.name) == "thead")),
            "tgroup" | "thead" | "tbody" | "tfoot" => table_rows(c, out),
            _ => {}
        }
    }
}

/// A person's or organization's name.
fn person(e: &Element) -> String {
    let part = |names: &[&str]| {
        let mut found = Vec::new();
        e.find_all(&|c| names.contains(&local(&c.name)), &mut found);
        found.first().map(|f| words(&f.text())).unwrap_or_default()
    };
    let name = [part(&["honorific"]), part(&["firstname", "givenname", "forename"]), part(&["othername"]), part(&["surname"]), part(&["lineage"])].join(" ");
    let name = words(&name);
    if !name.is_empty() {
        return name;
    }
    let name = part(&["personname", "orgname", "corpauthor", "persName"]);
    if name.is_empty() { words(&e.text()) } else { name }
}

fn docbook_metadata(root: &Element) -> Metadata {
    let mut m = Metadata::default();
    let info = root.element_children().find(|c| local(&c.name).ends_with("info"));
    let title = children(root, "title").next().or_else(|| children(info?, "title").next());
    m.titles.extend(title.map(|t| words(&t.text())).filter(|t| !t.is_empty()));
    m.languages.extend(Some(attr(root, "lang").to_string()).filter(|l| !l.is_empty()));
    let Some(info) = info else { return m };
    let groups = children(info, "authorgroup").flat_map(|g| children(g, "author"));
    m.creators = children(info, "author").chain(groups).map(person).collect();
    m.publishers.extend(all(info, "publishername").first().map(|p| words(&p.text())));
    m.description = children(info, "abstract").next().map(|a| words(&a.text())).unwrap_or_default();
    m.subjects = all(info, "keyword").into_iter().map(|k| words(&k.text())).collect();
    m.source = children(info, "isbn").chain(children(info, "biblioid")).next().map(|i| words(&i.text())).unwrap_or_default();
    m
}

fn tei_metadata(root: &Element) -> Metadata {
    let mut m = Metadata::default();
    let Some(header) = children(root, "teiHeader").next() else { return m };
    let texts = |e: &Element, name: &str| children(e, name).map(|t| words(&t.text())).filter(|t| !t.is_empty()).collect::<Vec<_>>();
    if let Some(statement) = all(header, "titleStmt").first() {
        m.titles = texts(statement, "title");
        m.creators = children(statement, "author").map(person).filter(|a| !a.is_empty()).collect();
    }
    if let Some(statement) = all(header, "publicationStmt").first() {
        m.publishers = texts(statement, "publisher");
        m.source = texts(statement, "idno").into_iter().next().unwrap_or_default();
    }
    m.languages = all(header, "language").into_iter().map(|l| attr(l, "ident").to_string()).filter(|l| !l.is_empty()).collect();
    if m.languages.is_empty() {
        m.languages.extend(Some(attr(root, "lang").to_string()).filter(|l| !l.is_empty()));
    }
    m.description = all(header, "abstract").first().map(|a| words(&a.text())).unwrap_or_default();
    m.subjects = all(header, "keywords").into_iter().flat_map(|k| all(k, "term")).map(|t| words(&t.text())).collect();
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(source: &str) -> String {
        read(source.as_bytes()).expect("a document").text.html
    }

    fn docbook(inside: &str) -> String {
        html(&format!("<article xmlns=\"http://docbook.org/ns/docbook\" version=\"5.0\">{inside}</article>"))
    }

    fn tei(inside: &str) -> String {
        html(&format!("<TEI xmlns=\"http://www.tei-c.org/ns/1.0\"><text><body>{inside}</body></text></TEI>"))
    }

    /// Numbered lists count as the document says, else by their depth.
    #[test]
    fn numbered_lists() {
        let item = |t: &str| format!("<listitem><para>{t}</para></listitem>");
        let doc = format!(
            "<article><orderedlist>{}<listitem override=\"7\"><orderedlist numeration=\"upperroman\">{}</orderedlist><orderedlist>{}</orderedlist></listitem></orderedlist>\
             <orderedlist startingnumber=\"4\">{}</orderedlist><orderedlist continuation=\"continues\">{}</orderedlist></article>",
            item("a"), item("b"), item("c"), item("d"), item("e")
        );
        let got = html(&doc);
        let tags: Vec<&str> = got.split('<').filter(|t| t.starts_with("ol") || t.starts_with("li ")).map(|t| t.split('>').next().unwrap_or("")).collect();
        assert_eq!(tags, ["ol", "li value=\"7\"", "ol type=\"I\"", "ol type=\"a\"", "ol start=\"4\"", "ol start=\"5\""]);
        assert_eq!(tei("<list type=\"ordered\"><item n=\"3\">a</item><item>b</item></list>"), "<ol><li bc:number=\"3.\">a</li>\n<li>b</li></ol>\n");
    }

    #[test]
    fn known_by_their_start() {
        assert!(is_tei(b"<?xml version=\"1.0\"?><!-- x --><TEI xmlns=\"http://www.tei-c.org/ns/1.0\"/>"));
        assert!(is_tei(b"<!DOCTYPE TEI.2 PUBLIC \"a\" \"b\" [\n<!ENTITY % TEI.XML \"INCLUDE\">\n%P;\n]>\n<TEI.2/>"));
        assert!(is_docbook(b"<!DOCTYPE book PUBLIC \"-//OASIS//DTD DocBook XML V4.5//EN\" \"x\"><book/>"));
        assert!(is_docbook(b"<article xmlns=\"http://docbook.org/ns/docbook\"/>"));
        assert!(!is_docbook(b"<html/>") && !is_tei(b"<html/>"));
    }

    /// Entities of the document type, its own text kept from being markup, a part in another file named.
    #[test]
    fn entities() {
        let source = "<!DOCTYPE article PUBLIC \"-//OASIS//DTD DocBook XML V4.5//EN\" \"d\" [\n<!-- > ] -->\n<!ENTITY who \"<emphasis>B &amp; C</emphasis>\">\n\
            <!ENTITY both '&who; &who;'>\n<!ENTITY far SYSTEM \"far.xml\">\n<!ENTITY unused SYSTEM \"unused.xml\">\n]><article><title>T</title><para>&both; caf&eacute; <![CDATA[&who; <b>]]></para>&far;</article>";
        let read = read(source.as_bytes()).expect("a document");
        assert_eq!(read.text.html, "<h1>T</h1>\n<p><em>B &amp; C</em> <em>B &amp; C</em> caf\u{e9} &amp;who; &lt;b&gt;</p>\n");
        assert_eq!(read.warnings, ["The document takes in parts that are not in its file, and they are left out: far.xml."]);
        // Entities that grow without end are refused, one that holds itself comes to an end.
        let bomb: String = (1..12).map(|n| format!("<!ENTITY e{n} \"{}\">", format!("&e{};", n - 1).repeat(10))).collect();
        assert!(super::read(format!("<!DOCTYPE article [<!ENTITY e0 \"lol\">{bomb}]><article><para>&e11;</para></article>").as_bytes()).is_err());
        // Names of another file stand as they are, each a key of its own.
        let names = super::read(b"<article xmlns=\"http://docbook.org/ns/docbook\"><para role=\"&r;\">&kde; <menuchoice><shortcut><keycombo>&Ctrl;&Shift;<keycap>N</keycap></keycombo></shortcut><guimenu>File</guimenu><guimenuitem>New</guimenuitem></menuchoice></para></article>").expect("a document");
        assert_eq!(names.text.html, "<p>kde File &gt; New (Ctrl+Shift+N)</p>\n");
        assert_eq!(names.warnings, ["The document uses names that are defined in other files, and they stand in the text as they are: kde, Ctrl, Shift."]);
        assert!(super::read(b"<!DOCTYPE article [<!ENTITY a \"x&a;\">]><article><para>&a;</para></article>").is_ok());
    }

    #[test]
    fn docbook_sections_and_blocks() {
        assert_eq!(
            docbook(
                "<info><title>The <emphasis>title</emphasis></title><author><personname><firstname>Ann</firstname><surname>Bee</surname></personname></author></info>\
                <section xml:id=\"s\"><title>One</title><para>Text<footnote><para>A note.</para></footnote> and <xref linkend=\"s\"/>.</para>\
                <note><para>Mind.</para></note><formalpara><title>Run in</title><para>here</para></formalpara>\
                <section><title>Deeper</title><para>See <link xlink:href=\"https://a.b/\">this</link>, <link linkend=\"s\">that</link>, <keycombo><keycap>Ctrl</keycap><keycap>C</keycap></keycombo>.</para></section></section>"
            ),
            "<h1>The <em>title</em></h1>\n<p>Ann Bee</p>\n<h2>One</h2>\n<p>Text (A note.) and One.</p>\n<p><strong>Note</strong></p>\n<p>Mind.</p>\n\
            <p><strong>Run in</strong> here</p>\n<h3>Deeper</h3>\n<p>See <a href=\"https://a.b/\">this</a>, that, Ctrl+C.</p>\n"
        );
    }

    #[test]
    fn docbook_lists_tables_and_code() {
        assert_eq!(
            docbook(
                "<title>T</title><orderedlist><listitem><para>one</para><para>more</para></listitem><listitem><para>two</para><itemizedlist><listitem><para>in</para></listitem></itemizedlist></listitem></orderedlist>\
                <variablelist><varlistentry><term>a</term><term>b</term><listitem><para>what</para></listitem></varlistentry></variablelist>"
            ),
            "<h1>T</h1>\n<ol><li>one<p>more</p></li>\n<li>two<ul><li>in</li></ul></li></ol>\n<ul><li><strong>a, b</strong> what</li></ul>\n"
        );
        assert_eq!(
            docbook(
                "<title>T</title><informaltable><tgroup cols=\"3\"><colspec colname=\"x\"/><colspec colname=\"y\"/><colspec colname=\"z\"/><thead><row><entry namest=\"x\" nameend=\"y\">H</entry><entry>I</entry></row></thead>\
                <tbody><row><entry morerows=\"1\">a</entry><entry>b</entry><entry><para>c</para><para>d</para></entry></row><row><entry>e</entry><entry>f</entry></row></tbody></tgroup></informaltable>"
            ),
            "<h1>T</h1>\n<table><tr><th>H</th><th></th><th>I</th></tr>\n<tr><td>a</td><td>b</td><td>c<br/>d</td></tr>\n<tr><td></td><td>e</td><td>f</td></tr></table>\n"
        );
        assert_eq!(
            docbook("<title>T</title><programlisting>int a;\n  b(&lt;1);\n</programlisting><literallayout>one\ntwo</literallayout>"),
            "<h1>T</h1>\n<p><code>int a;</code><br/><code>&#160;&#160;b(&lt;1);</code></p>\n<p>one<br/>two</p>\n"
        );
    }

    #[test]
    fn tei_prose_verse_and_drama() {
        assert_eq!(
            tei("<div><head>Of<lb/>things</head><p>One <hi rend=\"italic\">two</hi>, <q>three</q> <choice><sic>teh</sic><corr>the</corr></choice> end<note n=\"1\">Aside.</note>.<lb/>On.</p>\
                <lg><l>First line</l><l>second line</l></lg><sp><speaker>Ham.</speaker><p>Words.</p></sp><stage>Exit</stage></div>"),
            "<h2>Of<br/>things</h2>\n<p>One <em>two</em>, \u{201c}three\u{201d} the end (Aside.). On.</p>\n<p>First line<br/>second line</p>\n<p><strong>Ham.</strong> Words.</p>\n<p><em>Exit</em></p>\n"
        );
        assert_eq!(
            tei("<list type=\"gloss\"><label>a</label><item>what</item></list><list type=\"ordered\"><item>x</item></list><table><row role=\"label\"><cell cols=\"2\">H</cell></row><row><cell>1</cell><cell>2</cell></row></table>"),
            "<ul><li><strong>a</strong> what</li></ul>\n<ol><li>x</li></ol>\n<table><tr><th>H</th><th></th></tr>\n<tr><td>1</td><td>2</td></tr></table>\n"
        );
    }

    #[test]
    fn a_play_begins_with_lists_of_its_characters() {
        assert_eq!(
            tei("<castList><head>Persons</head><castGroup><head>lovers</head><castItem><role>Hermia</role></castItem>\n<castItem><role>Lysander</role> <roleDesc>a youth</roleDesc></castItem></castGroup><castItem>Attendants</castItem><castItem corresp='#x'/></castList>"),
            "<p><strong>Persons</strong></p>\n<p><strong>lovers</strong></p>\n<ul><li>Hermia</li>\n<li>Lysander a youth</li></ul>\n<ul><li>Attendants</li></ul>\n"
        );
    }

    /// The header's title and author begin the document; print pages keep their numbers; metadata.
    #[test]
    fn tei_header_and_pages() {
        let source = "<TEI><teiHeader><fileDesc><titleStmt><title>The Book</title><author>Ann Bee</author></titleStmt><publicationStmt><publisher>P</publisher></publicationStmt></fileDesc>\
            <profileDesc><langUsage><language ident=\"en\">English</language></langUsage></profileDesc></teiHeader><text><body><pb n=\"12\"/><p>Text <pb n=\"13\"/>goes on.</p></body></text></TEI>";
        let read = read(source.as_bytes()).expect("a document");
        assert!(read.text.html.starts_with("<h1>The Book</h1>\n<p>Ann Bee</p>\n"), "{}", read.text.html);
        assert!(read.text.html.contains(">12<") && read.text.html.contains(">13<"));
        assert_eq!((read.metadata.titles, read.metadata.creators, read.metadata.languages), (vec!["The Book".into()], vec!["Ann Bee".into()], vec!["en".into()]));
    }

    #[test]
    fn formulas() {
        let read = read(b"<TEI><text><body><p>So <formula notation=\"TeX\">$x^2$</formula> and <formula><math><mi>y</mi></math></formula>.</p></body></text></TEI>").expect("a document");
        assert_eq!(read.text.formulas.len(), 2);
    }

    /// Text cut short at any place is refused or read, never a crash.
    #[test]
    fn damaged_documents() {
        let source = "<!DOCTYPE book PUBLIC \"-//OASIS//DTD DocBook XML V4.5//EN\" 'x' [<!ENTITY a \"b\"> <!ENTITY c SYSTEM \"d\">]><book><title>T &a;</title><chapter><para>\u{e9}<![CDATA[x]]></para></chapter></book>";
        for k in (0..source.len()).filter(|k| source.is_char_boundary(*k)) {
            let _ = read(&source.as_bytes()[..k]);
        }
        assert!(read(b"<TEI/>").is_err());
        let deep = format!("<TEI><text>{}x", "<div>".repeat(100_000));
        assert!(read(deep.as_bytes()).is_err());
    }
}
