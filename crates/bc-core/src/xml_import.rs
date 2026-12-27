//! The stylesheet steps of the OpenDocument, Excel and DAISY imports (specs B21, B23, B24), written as Rust over
//! the parsed parts, template by template: each function gives the tree the stylesheet would write, which the tag
//! processor (OpenDocument, DAISY) or the tag scanner (Excel) reads next (import_chain). Elements the stylesheets
//! have no template for follow XSLT's built-in rules: their text is copied and their children processed. Text is
//! kept as it reads; `escape_text` gives it the escaped form the serialised output has, for the tag processor.
//! The program's own elements are written in the bc: namespace (bc:hl1, bc:tcs ...), which the converted scripts
//! read. Also here: the Excel number formatter the tag scanner applies to a cell's number.

use crate::docx::{self, Element, Node};
use crate::latex::Text;
use crate::web_page::Kind;

const MATHML: &str = "http://www.w3.org/1998/Math/MathML";
const DTBOOK: &str = "http://www.daisy.org/z3986/2005/dtbook/";
const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
const DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
const SHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// The namespaces in force while a tree is walked: (prefix, URI), innermost last.
#[derive(Default)]
struct Ns(Vec<(String, String)>);

impl Ns {
    /// The element's own declarations taken in; the count to give back to `pop`.
    fn push(&mut self, e: &Element) -> usize {
        let before = self.0.len();
        for (n, v) in &e.attrs {
            let prefix = if n == "xmlns" { Some("") } else { n.strip_prefix("xmlns:") };
            if let Some(p) = prefix {
                self.0.push((p.to_string(), v.clone()));
            }
        }
        self.0.len() - before
    }

    fn pop(&mut self, n: usize) {
        self.0.truncate(self.0.len() - n);
    }

    /// An element name's namespace URI and local name.
    fn of<'a>(&self, name: &'a str) -> (&str, &'a str) {
        let (prefix, local) = name.split_once(':').unwrap_or(("", name));
        (self.0.iter().rev().find(|(p, _)| p == prefix).map_or("", |(_, u)| u.as_str()), local)
    }
}

fn el(name: &str) -> Element {
    Element { name: name.to_string(), ..Element::default() }
}

fn with(name: &str, children: Vec<Node>) -> Node {
    Node::Element(Element { name: name.to_string(), attrs: Vec::new(), children })
}

fn empty(name: &str) -> Node {
    Node::Element(el(name))
}

fn element_nodes(e: &Element) -> Vec<&Node> {
    e.children.iter().filter(|c| matches!(c, Node::Element(_))).collect()
}

/// Every text of the tree in the escaped form the stylesheet's serialised output has (&, < and > as entities), as
/// the tag processor reads it.
pub fn escape_text(e: &mut Element) {
    for c in &mut e.children {
        match c {
            Node::Text(t) if t.contains(['&', '<', '>']) => {
                let mut s = String::new();
                crate::word::escape(t, &mut s);
                *t = s;
            }
            Node::Element(child) => escape_text(child),
            _ => {}
        }
    }
}

// ------------------------------------------------------------------ mathml.xsl

/// mathml.xsl, included by od.xsl and daisy.xsl: the template of a MathML element; `apply` runs the templates on a
/// node.
fn mathml(local: &str, e: &Element, out: &mut Vec<Node>, apply: &mut dyn FnMut(&Node, &mut Vec<Node>)) {
    let kids = element_nodes(e);
    let mut nth = |k: usize, out: &mut Vec<Node>| {
        if let Some(n) = kids.get(k) {
            apply(n, out);
        }
    };
    let code = |name: &str, out: &mut Vec<Node>| out.push(empty(&format!("bc:{name}")));
    match local {
        "math" => {
            // Written as a code of the text's own, which leaves the space before it.
            out.push(empty("bcml:tcs"));
            for c in &e.children {
                apply(c, out);
            }
            out.push(empty("bcml:tce"));
        }
        "msup" => {
            nth(0, out);
            code("ps", out);
            nth(1, out);
            code("pe", out);
        }
        "msubsup" => {
            nth(0, out);
            code("bs", out);
            nth(1, out);
            code("be", out);
            code("ps", out);
            nth(2, out);
            code("pe", out);
        }
        "msub" => {
            nth(0, out);
            code("bs", out);
            nth(1, out);
            code("be", out);
        }
        "mover" | "munder" | "munderover" => {
            code("e", out);
            nth(0, out);
            if local == "mover" {
                code("os", out);
                nth(1, out);
                code("oe", out);
            } else {
                code("us", out);
                nth(1, out);
                code("ue", out);
                if local == "munderover" {
                    code("os", out);
                    nth(2, out);
                    code("oe", out);
                }
            }
        }
        "mfrac" => {
            code("fs", out);
            nth(0, out);
            code("fl", out);
            nth(1, out);
            code("fe", out);
        }
        "msqrt" => {
            code("ixrts", out);
            for c in &e.children {
                apply(c, out);
            }
            code("ixrte", out);
        }
        "mroot" => {
            code("ixrts", out);
            nth(0, out);
            code("ixrtd", out);
            nth(1, out);
            code("ixrte", out);
        }
        "annotation" => {}
        _ => {
            for c in &e.children {
                apply(c, out);
            }
        }
    }
}

// ------------------------------------------------------------------ od.xsl

/// A list item the paragraph is in: its start value, whether no list item comes before it, and whether its list
/// continues the numbering.
#[derive(Clone)]
struct Item {
    start: Option<String>,
    first: bool,
    continues: bool,
}

struct Od<'a> {
    parts: &'a [docx::Part],
    /// styles.xml's office:styles list styles, which come first for a list style name.
    list_styles: Vec<Element>,
    /// The document's office:automatic-styles (content.xml).
    automatic: Option<Element>,
    ns: Ns,
    /// The presentation:class of each draw:frame the walk is in.
    frames: Vec<String>,
    lists: usize,
    /// The list item whose child is being walked.
    item: Option<Item>,
    depth: usize,
    numbering: Numbering,
    /// The numbers of the headings.
    outline: Numbering,
    /// Walking a heading that is an item of a list.
    in_list: bool,
    /// The notes of the paragraph being read, which stand after it.
    notes: Vec<Node>,
}

/// What stands between two parts of a list, until the list is made.
const APART: &str = "#apart";

/// The numbers of the lists of a text, as the program that wrote it counts them.
#[derive(Default)]
struct Numbering {
    /// The number of the last item at each level of the list open.
    counts: Vec<i64>,
    /// The style of the list at each level open.
    styles: Vec<Option<Element>>,
    /// The counts lists ended with, by their xml:id and by the name of their style ("#" before it).
    ended: std::collections::HashMap<String, Vec<i64>>,
}

/// The OpenDocument stylesheet (od.xsl with mathml.xsl, spec B21.2) over content.xml of the package: the tree the
/// tag processor reads, under an unnamed root.
pub fn opendocument(bytes: &[u8]) -> Result<Element, String> {
    let parts = docx::parts(bytes)?;
    let content = docx::xml_part(&parts, "content.xml")?.ok_or("content.xml was not found in the OpenDocument file.")?;
    let styles = docx::xml_part(&parts, "styles.xml")?.and_then(|s| s.at(&["office:styles"]).cloned()).unwrap_or_default();
    let list_styles = styles.elements("text:list-style").cloned().collect();
    let outline = Numbering { styles: styles.element("text:outline-style").map(|s| Some(s.clone())).into_iter().collect(), ..Numbering::default() };
    let mut od = Od { parts: &parts, list_styles, automatic: None, ns: Ns::default(), frames: Vec::new(), lists: 0, item: None, depth: 0, numbering: Numbering::default(), outline, in_list: false, notes: Vec::new() };
    let mut root = Element::default();
    od.document(&content, &mut root.children);
    Ok(root)
}

impl Od<'_> {
    /// A document's root element (content.xml, or an embedded object's): `//office:automatic-styles` is that
    /// document's own.
    fn document(&mut self, root: &Element, out: &mut Vec<Node>) {
        let saved = std::mem::replace(&mut self.automatic, root.element("office:automatic-styles").cloned());
        self.walk(root, out);
        self.automatic = saved;
    }

    fn node(&mut self, n: &Node, out: &mut Vec<Node>) {
        match n {
            Node::Text(t) => out.push(Node::Text(t.clone())),
            Node::Element(e) => self.walk(e, out),
            Node::Pi(_) => {}
        }
    }

    /// The children in order; a table cell's level counts the cells before it (number-columns-repeated taken in). All its
    /// paragraphs are its text (the original's stylesheet wrote the first one only).
    fn children(&mut self, e: &Element, out: &mut Vec<Node>) {
        let saved = self.item.take();
        let mut cells = 0usize;
        for c in &e.children {
            if let Node::Element(cell) = c {
                if self.ns.of(&cell.name) == (TABLE, "table-cell") {
                    let pushed = self.ns.push(cell);
                    out.push(empty(&format!("bc:hl{}", cells + 1)));
                    let mut paragraphs = Vec::new();
                    outermost(cell, &|e| matches!(self.ns.of(&e.name), (TEXT, "p" | "h")), &mut paragraphs);
                    let mut begun = false;
                    for p in paragraphs {
                        let mut text = el("p");
                        self.style_or_children(p, &mut text);
                        if says(&text) {
                            if std::mem::replace(&mut begun, true) {
                                out.push(Node::Text(" ".into()));
                            }
                            out.append(&mut text.children);
                        }
                    }
                    self.ns.pop(pushed);
                    cells += cell.attr("table:number-columns-repeated").and_then(|n| n.parse().ok()).unwrap_or(1);
                    continue;
                }
            }
            self.node(c, out);
        }
        self.item = saved;
    }

    /// A list as the other imports write one: a level for each list in a list, an item's number (or the sign before it)
    /// and a space before its text. A heading or a table in it stands outside, between two parts of the list.
    /// BrailleCraft's own: the original wrote a number for some files only, and with no space.
    fn whole_list(&mut self, e: &Element, out: &mut Vec<Node>) {
        let mut inside = Vec::new();
        self.items(e, &mut inside);
        let mut list = el("list");
        let end = |list: &mut Element, out: &mut Vec<Node>| {
            if !list.children.is_empty() {
                out.push(Node::Element(std::mem::replace(list, el("list"))));
            }
        };
        for n in inside {
            match n {
                Node::Element(apart) if apart.name == APART => {
                    end(&mut list, out);
                    out.extend(apart.children);
                }
                n => list.children.push(n),
            }
        }
        end(&mut list, out);
    }

    fn items(&mut self, e: &Element, out: &mut Vec<Node>) {
        let level = self.numbering.styles.len() + 1;
        let name = e.attr("text:style-name");
        let style = match name {
            Some(n) => self.list_style(n),
            None => self.numbering.styles.last().cloned().flatten(),
        };
        if level == 1 {
            let goes_on = e.attr("text:continue-numbering") == Some("true");
            let key = e.attr("text:continue-list").map(str::to_string).or_else(|| Some(format!("#{}", name?)).filter(|_| goes_on));
            self.numbering.counts = key.and_then(|k| self.numbering.ended.get(&k).cloned()).unwrap_or_default();
        } else if e.attr("text:continue-numbering") != Some("true") {
            self.numbering.counts.truncate(level - 1);
        }
        self.numbering.styles.push(style);
        for item in e.element_children() {
            let kind = local(&item.name);
            if !matches!(kind, "list-item" | "list-header") {
                continue;
            }
            let pushed = self.ns.push(item);
            let (mut begun, mut inner) = (false, false);
            for c in item.element_children() {
                match local(&c.name) {
                    "list" => {
                        self.items(c, out);
                        inner = true;
                    }
                    "p" => {
                        let own = c.attr("text:style-name").and_then(|n| self.paragraph_list(n));
                        let label = if begun || kind == "list-header" { String::new() } else { self.label(level, item.attr("text:start-value"), own.as_ref()) };
                        let mut p = el("p");
                        self.style_or_children(c, &mut p);
                        if !says(&p) && label.is_empty() {
                            continue;
                        }
                        // After a list in the item, its own level again.
                        out.push(if begun && !std::mem::take(&mut inner) { empty("bc:l") } else { empty(&format!("bc:hl{level}")) });
                        if !label.is_empty() {
                            out.push(Node::Text(label + " "));
                        }
                        out.append(&mut p.children);
                        begun = true;
                        if !self.notes.is_empty() {
                            out.push(with(APART, std::mem::take(&mut self.notes)));
                            inner = true;
                        }
                    }
                    kind_of => {
                        let mut apart = el(APART);
                        let own = c.attr("text:style-name").and_then(|n| self.paragraph_list(n));
                        let label = if begun || kind == "list-header" || kind_of != "h" { String::new() } else { self.label(level, item.attr("text:start-value"), own.as_ref()) };
                        self.in_list = true;
                        self.walk(c, &mut apart.children);
                        self.in_list = false;
                        if let (Some(Node::Element(h)), false) = (apart.children.first_mut(), label.is_empty()) {
                            h.children.insert(0, Node::Text(label + " "));
                        }
                        if !apart.children.is_empty() {
                            out.push(Node::Element(apart));
                            (begun, inner) = (true, true);
                        }
                    }
                }
            }
            self.ns.pop(pushed);
        }
        self.numbering.styles.pop();
        if level == 1 {
            let counts = std::mem::take(&mut self.numbering.counts);
            for key in [e.attr("xml:id").map(str::to_string), name.map(|n| format!("#{n}"))].into_iter().flatten() {
                self.numbering.ended.insert(key, counts.clone());
            }
        }
    }

    /// The list style a paragraph's automatic style names.
    fn paragraph_list(&self, name: &str) -> Option<Element> {
        let style = self.automatic.as_ref()?.elements("style:style").find(|s| s.attr("style:name") == Some(name))?;
        self.list_style(style.attr("style:list-style-name").filter(|n| !n.is_empty())?)
    }

    /// The number of a heading outside a list, by the document's numbering of its chapters.
    fn heading_number(&mut self, e: &Element) -> String {
        let level = e.attr("text:outline-level").and_then(|l| l.parse::<usize>().ok()).unwrap_or(1).clamp(1, 10);
        if self.outline.styles.is_empty() || e.attr("text:is-list-header") == Some("true") {
            return String::new();
        }
        // A style of its own with no list has no number.
        let style = e.attr("text:style-name").and_then(|n| self.automatic.as_ref()?.elements("style:style").find(|s| s.attr("style:name") == Some(n)));
        if style.is_some_and(|s| s.attr("style:list-style-name") == Some("")) {
            return String::new();
        }
        std::mem::swap(&mut self.outline, &mut self.numbering);
        let start = e.attr("text:start-value").or((e.attr("text:restart-numbering") == Some("true")).then_some("1"));
        let label = self.label(level, start, None);
        std::mem::swap(&mut self.outline, &mut self.numbering);
        label
    }

    /// The number or sign of the item just begun at `level`, by the paragraph's list style or the list's.
    fn label(&mut self, level: usize, start: Option<&str>, own: Option<&Element>) -> String {
        let style = own.or_else(|| self.numbering.styles.last().and_then(Option::as_ref));
        let at = |level: usize| {
            let level = level.to_string();
            style.and_then(|s| s.element_children().find(|d| d.attr("text:level") == Some(level.as_str())))
        };
        let first = |level: usize| at(level).and_then(|d| d.attr("text:start-value")).and_then(|v| v.trim().parse().ok()).unwrap_or(1i64);
        let counts = &mut self.numbering.counts;
        counts.truncate(level);
        while counts.len() + 1 < level {
            counts.push(first(counts.len() + 1));
        }
        let next = start.and_then(|v| v.trim().parse().ok()).unwrap_or_else(|| counts.get(level - 1).map_or_else(|| first(level), |n| n.saturating_add(1)));
        counts.truncate(level - 1);
        counts.push(next);
        let Some(own) = at(level) else { return String::new() };
        if !matches!(local(&own.name), "list-level-style-number" | "outline-level-style") {
            // A sign of a symbol font has no meaning outside it.
            return match own.attr("text:bullet-char") {
                Some(c) if c.chars().any(|c| ('\u{e000}'..'\u{f900}').contains(&c)) => "\u{2022}".into(),
                Some(c) => c.trim().into(),
                None => String::new(),
            };
        }
        let written = |level: usize| {
            let kind = match at(level)?.attr("style:num-format").unwrap_or("") {
                "" => return None,
                f => Kind::of_type(f).unwrap_or(Kind::Decimal),
            };
            Some(kind.number(*counts.get(level - 1)?))
        };
        if written(level).is_none() {
            return String::new();
        }
        let shown = own.attr("text:display-levels").and_then(|d| d.parse::<usize>().ok()).unwrap_or(1).clamp(1, level);
        let numbers: Vec<String> = (level + 1 - shown..=level).filter_map(written).collect();
        let side = |n: &str| own.attr(n).unwrap_or("");
        format!("{}{}{}", side("style:num-prefix"), numbers.join("."), side("style:num-suffix")).trim().to_string()
    }

    /// A list's children: each list item knows whether one came before it.
    fn list(&mut self, e: &Element, out: &mut Vec<Node>) {
        self.lists += 1;
        let continues = e.attr("text:continue-numbering").is_some();
        let mut first = true;
        for c in &e.children {
            match c {
                Node::Element(item) if self.ns.of(&item.name) == (TEXT, "list-item") => {
                    let info = Item { start: item.attr("text:start-value").map(str::to_string), first, continues };
                    first = false;
                    let pushed = self.ns.push(item);
                    let saved = std::mem::replace(&mut self.item, Some(info));
                    for k in &item.children {
                        self.node(k, out);
                    }
                    self.item = saved;
                    self.ns.pop(pushed);
                }
                other => self.node(other, out),
            }
        }
        self.lists -= 1;
    }

    /// The notes of what was just written.
    fn notes_after(&mut self, out: &mut Vec<Node>) {
        out.append(&mut self.notes);
    }

    fn walk(&mut self, e: &Element, out: &mut Vec<Node>) {
        let pushed = self.ns.push(e);
        let (uri, local) = self.ns.of(&e.name);
        let uri = uri.to_string();
        match (uri.as_str(), local) {
            (MATHML, _) => {
                let mut kids = Vec::new();
                mathml(local, e, &mut kids, &mut |n, o| self.node(n, o));
                out.extend(kids);
            }
            (OFFICE, "body") => {
                let mut body = el("body");
                self.children(e, &mut body.children);
                out.push(Node::Element(body));
            }
            (TEXT, "p") => {
                let mut p = el("p");
                if self.frames.iter().any(|c| c == "title" || c == "subtitle") {
                    p.attrs.push(("class".into(), "title".into()));
                    self.children(e, &mut p.children);
                } else {
                    self.style_or_children(e, &mut p);
                }
                // One with nothing in it only keeps others apart. (The original wrote a code for it that no style has.)
                if says(&p) {
                    out.push(Node::Element(p));
                }
                self.notes_after(out);
            }
            (TEXT, "span") => {
                let mut span = el("span");
                self.style_or_children(e, &mut span);
                out.push(Node::Element(span));
            }
            (TEXT, "h") => {
                if !e.text().trim().is_empty() {
                    let mut h = el(&format!("h{}", e.attr("text:outline-level").unwrap_or("")));
                    let number = if self.in_list { String::new() } else { self.heading_number(e) };
                    if !number.is_empty() {
                        h.children.push(Node::Text(number + " "));
                    }
                    self.style_or_children(e, &mut h);
                    out.push(Node::Element(h));
                    self.notes_after(out);
                }
            }
            // A note: its number raised in the text, and the note after the paragraph, as in a Word document.
            (TEXT, "note") => {
                let part = |name: &str| e.element_children().find(|c| self::local(&c.name) == name);
                let number = part("note-citation").map(|c| c.text().trim().to_string()).unwrap_or_default();
                out.extend([empty("bcml:ps"), Node::Text(number.clone()), empty("bcml:pe")]);
                let outer = std::mem::take(&mut self.notes);
                let mut body = Vec::new();
                if let Some(b) = part("note-body") {
                    self.children(b, &mut body);
                }
                if let Some(Node::Element(p)) = body.first_mut().filter(|_| !number.is_empty()) {
                    p.children.insert(0, Node::Text(number + " "));
                }
                self.notes = outer;
                self.notes.push(with("bc:note", body));
            }
            // text:c (the count of spaces) is not read: the recipe's scripts leave one space of several, as for Word.
            (TEXT, "s") => out.push(Node::Text(" ".into())),
            // (The original's stylesheet writes nothing for a tab.)
            (TEXT, "tab") => out.push(empty("bc:tab")),
            (TEXT, "line-break") => out.push(empty("bc:l")),
            // The number written out for programs that do not count; what a change took out, and who changed what when;
            // a script put in the text, which LibreOffice does not show.
            (TEXT, "number" | "tracked-changes" | "script") => {}
            // A comment's writer and time stand on no page, nor does the comment, as in a Word document; the signs in
            // the formats of dates are not text either.
            (OFFICE, "annotation" | "automatic-styles" | "scripts" | "font-face-decls") => {}
            // How an index is made, before the index itself.
            (TEXT, l) if l.ends_with("-source") => {}
            (TEXT, "list") if self.frames.is_empty() && self.lists == 0 => {
                let outside = std::mem::take(&mut self.numbering.styles);
                let counts = std::mem::take(&mut self.numbering.counts);
                self.whole_list(e, out);
                self.numbering.styles = outside;
                self.numbering.counts = counts;
            }
            (TEXT, "list") => self.list(e, out),
            (TABLE, "table") => {
                let mut o = el("outline.");
                self.children(e, &mut o.children);
                out.push(Node::Element(o));
                self.notes_after(out);
            }
            (DRAW, "object") => {
                // document(href + "/content.xml"): an object in the package (the href's spaces written %20 are
                // spaces again in the part name).
                let href = e.attr("xlink:href").unwrap_or("");
                let name = format!("{}/content.xml", href.trim_start_matches("./"));
                if self.depth < 8 {
                    if let Ok(Some(root)) = docx::xml_part(self.parts, &name) {
                        self.depth += 1;
                        let saved_ns = std::mem::take(&mut self.ns);
                        self.document(&root, out);
                        self.ns = saved_ns;
                        self.depth -= 1;
                    }
                }
            }
            (DRAW, "frame") => {
                let class = e.attr("presentation:class");
                if let Some(c) = class {
                    self.frames.push(c.to_string());
                }
                let mut within = Vec::new();
                for c in &e.children {
                    // The words for a formula's picture: the formula itself is there.
                    let words = matches!(c, Node::Element(c) if matches!(self::local(&c.name), "title" | "desc"));
                    if !(words && within.iter().any(|n| matches!(n, Node::Element(m) if m.name == "bcml:tcs"))) {
                        self.node(c, &mut within);
                    }
                }
                out.append(&mut within);
                if class.is_some() {
                    self.frames.pop();
                }
            }
            _ => self.children(e, out),
        }
        self.ns.pop(pushed);
    }

    /// p, span and h: the template "style" when the element names a style, else its children.
    fn style_or_children(&mut self, e: &Element, into: &mut Element) {
        if e.attr("text:style-name").is_some() {
            self.style(e, into);
        } else {
            self.children(e, &mut into.children);
        }
    }

    /// The list style a name stands for: styles.xml's first, else the document's automatic one.
    fn list_style(&self, name: &str) -> Option<Element> {
        let named = |l: &&Element| l.attr("style:name") == Some(name);
        self.list_styles.iter().find(named).cloned().or_else(|| self.automatic.as_ref()?.elements("text:list-style").find(named).cloned())
    }

    /// The template "style" (od.xsl 113-185).
    fn style(&mut self, e: &Element, into: &mut Element) {
        let name = e.attr("text:style-name").unwrap_or("").to_string();
        let def = self.automatic.as_ref().and_then(|a| a.elements("style:style").find(|s| s.attr("style:name") == Some(name.as_str())).cloned());
        let Some(def) = def else {
            // Not an automatic style: a style of its own name.
            into.attrs.push(("class".into(), name));
            self.children(e, &mut into.children);
            return;
        };
        let mut has_child = false;
        let numbered = match &self.item {
            None => false,
            Some(_) if self.frames.iter().any(|c| c != "outline") => {
                def.element("style:paragraph-properties").and_then(|p| p.attr("text:enable-numbering")) == Some("true")
            }
            Some(_) => true,
        };
        if numbered {
            let lvl = self.lists;
            let listdef = self.list_style(def.attr("style:list-style-name").unwrap_or(""));
            let at_level = |kind: &str| listdef.as_ref().and_then(|l| l.elements(kind).find(|d| d.attr("text:level") == Some(lvl.to_string().as_str())).cloned());
            if let Some(lvldef) = at_level("text:list-level-style-number") {
                let mut num = el("bc:num");
                let a = |n: &str| lvldef.attr(n).unwrap_or("").to_string();
                num.attrs.push(("class".into(), "od".into()));
                num.attrs.push(("lvl".into(), lvl.saturating_sub(1).to_string()));
                num.attrs.push(("suffix".into(), a("style:num-suffix")));
                if let Some(d) = lvldef.attr("text:display-levels") {
                    num.attrs.push(("display-levels".into(), d.to_string()));
                }
                num.attrs.push(("num-format".into(), a("style:num-format")));
                let item = self.item.clone().expect("numbered");
                if let Some(v) = item.start {
                    num.attrs.push(("value".into(), v));
                } else if item.first && !item.continues {
                    if let Some(v) = lvldef.attr("text:start-value") {
                        num.attrs.push(("value".into(), v.to_string()));
                    }
                }
                into.children.push(Node::Element(num));
                has_child = true;
            } else {
                into.attrs.push(("class".into(), "list".into()));
                into.attrs.push(("level".into(), lvl.to_string()));
                let bullet = at_level("text:list-level-style-bullet").and_then(|b| b.attr("text:bullet-char").map(str::to_string)).unwrap_or_default();
                if !bullet.is_empty() {
                    into.children.push(Node::Text(bullet));
                    has_child = true;
                }
            }
        }
        let props = def.element("style:text-properties");
        let prop = |n: &str| props.and_then(|p| p.attr(n));
        // INFERENCE (STILL UNKNOWN B21-4): an attribute after a child is refused by the XSLT processor, so the
        // language is kept only on an element that has no child yet.
        if let (Some(lng), false) = (prop("fo:language"), has_child) {
            into.attrs.push(("lng".into(), lng.to_string()));
        }
        let mut inner = Vec::new();
        self.children(e, &mut inner);
        if prop("fo:font-style") == Some("italic") {
            inner = vec![with("i", inner)];
        }
        if prop("fo:font-weight") == Some("bold") {
            inner = vec![with("b", inner)];
        }
        if prop("style:text-underline-style").is_some_and(|u| u != "none") {
            inner = vec![with("u", inner)];
        }
        into.children.extend(inner);
    }
}

// ------------------------------------------------------------------ excel.xsl

struct Book<'a> {
    parts: &'a [docx::Part],
    rels: Option<Element>,
    shared: Vec<String>,
    xfs: Vec<Element>,
    formats: Vec<(String, String)>,
    ns: Ns,
}

/// The Excel stylesheet (excel.xsl, spec B23) over xl/workbook.xml of the package: the tree the tag scanner reads
/// (serialised), under an unnamed root.
pub fn excel(bytes: &[u8]) -> Result<Element, String> {
    let parts = docx::parts(bytes)?;
    let workbook = docx::xml_part(&parts, "xl/workbook.xml")?.ok_or("xl/workbook.xml was not found in the workbook.")?;
    let shared = docx::xml_part(&parts, "xl/sharedStrings.xml")?
        .map(|sst| sst.element_children().filter(|si| si.name.ends_with("si")).map(cell_text).collect())
        .unwrap_or_default();
    let styles = docx::xml_part(&parts, "xl/styles.xml")?;
    let child = |e: &Element, n: &str| e.element_children().find(|c| local(&c.name) == n).cloned();
    let xfs = styles.as_ref().and_then(|s| child(s, "cellXfs")).map(|x| x.element_children().cloned().collect()).unwrap_or_default();
    let formats = styles
        .as_ref()
        .and_then(|s| child(s, "numFmts"))
        .map(|f| f.element_children().map(|n| (n.attr("numFmtId").unwrap_or("").to_string(), n.attr("formatCode").unwrap_or("").to_string())).collect())
        .unwrap_or_default();
    let rels = docx::xml_part(&parts, "xl/_rels/workbook.xml.rels")?;
    let mut book = Book { parts: &parts, rels, shared, xfs, formats, ns: Ns::default() };
    let mut root = Element::default();
    book.walk(&workbook, &mut root.children);
    Ok(root)
}

/// The text of a shared or inline string: its own t, or those of its runs of formatting (r/t); not the readings of East
/// Asian text (rPh). (The original's stylesheet reads the first kind only.)
fn cell_text(string: &Element) -> String {
    let texts = |e: &Element| e.element_children().filter(|t| local(&t.name) == "t").map(|t| t.text()).collect::<String>();
    string.element_children().filter(|r| local(&r.name) == "r").fold(texts(string), |all, run| all + &texts(run))
}

/// The elements `keep` names in `e`, but none inside another of them, nor in a note or a comment.
fn outermost<'a>(e: &'a Element, keep: &dyn Fn(&Element) -> bool, out: &mut Vec<&'a Element>) {
    for c in e.element_children() {
        if keep(c) {
            out.push(c);
        } else if !matches!(local(&c.name), "note" | "annotation") {
            outermost(c, keep, out);
        }
    }
}

/// Whether an element of the tree has something to say: text, or an element other than a style's or a tab.
fn says(e: &Element) -> bool {
    e.children.iter().any(|c| match c {
        Node::Text(t) => !t.trim().is_empty(),
        Node::Element(e) if matches!(e.name.as_str(), "span" | "b" | "i" | "u") => says(e),
        Node::Element(e) => !matches!(e.name.as_str(), "bc:tab" | "bc:l"),
        Node::Pi(_) => true,
    })
}

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |p| p.1)
}

impl Book<'_> {
    fn children(&mut self, e: &Element, out: &mut Vec<Node>) {
        for c in &e.children {
            match c {
                Node::Text(t) => out.push(Node::Text(t.clone())),
                Node::Element(k) => self.walk(k, out),
                Node::Pi(_) => {}
            }
        }
    }

    fn walk(&mut self, e: &Element, out: &mut Vec<Node>) {
        let pushed = self.ns.push(e);
        let (uri, l) = self.ns.of(&e.name);
        match (uri == SHEET, l) {
            (true, "sheets") => {
                let mut body = el("body");
                let sheets: Vec<&Element> = e.element_children().collect();
                for (k, sheet) in sheets.iter().enumerate() {
                    if local(&sheet.name) != "sheet" {
                        continue;
                    }
                    let id = sheet.attrs.iter().find(|(n, _)| n.ends_with(":id")).map(|(_, v)| v.as_str()).unwrap_or("");
                    let target = self.rels.as_ref().and_then(|r| r.element_children().find(|x| x.attr("Id") == Some(id))).and_then(|x| x.attr("Target")).unwrap_or("").to_string();
                    if let Ok(Some(part)) = docx::xml_part(self.parts, &docx::target_name("xl/", &target)) {
                        let saved = std::mem::take(&mut self.ns);
                        self.walk(&part, &mut body.children);
                        self.ns = saved;
                    }
                    if k + 1 < sheets.len() {
                        body.children.push(empty("bc:pg"));
                    }
                }
                out.push(Node::Element(body));
            }
            (true, "definedNames") => {}
            (true, "sheetData") => {
                let mut data = el("bc:xlsheetData");
                data.children.push(empty("bc:htbs"));
                self.children(e, &mut data.children);
                data.children.push(empty("bc:htbe"));
                out.push(Node::Element(data));
            }
            (true, "c") => {
                let child = |name: &str| e.element_children().find(|c| local(&c.name) == name);
                if let Some(inline) = child("is") {
                    let mut cell = el("bc:xlc");
                    cell.attrs.push(("r".into(), e.attr("r").unwrap_or("").to_string()));
                    cell.children.push(Node::Text(cell_text(inline)));
                    out.push(Node::Element(cell));
                } else if let Some(v) = child("v").map(|v| v.text()) {
                    let mut cell = el("bc:xlc");
                    cell.attrs.push(("r".into(), e.attr("r").unwrap_or("").to_string()));
                    // xf[@s + 1]: no s, no style.
                    let id = e.attr("s").and_then(|s| s.trim().parse::<usize>().ok()).and_then(|s| self.xfs.get(s)).and_then(|xf| xf.attr("numFmtId")).unwrap_or("0");
                    if e.attr("t").is_none() && id.trim().parse::<f64>().is_ok_and(|n| n > 0.0) {
                        let format = self.formats.iter().find(|f| f.0 == id).map(|f| f.1.clone()).unwrap_or_default();
                        cell.attrs.push(("format".into(), format));
                        cell.attrs.push(("num".into(), v));
                    } else if e.attr("t") == Some("s") {
                        let n = v.trim().parse::<usize>().ok();
                        cell.children.push(Node::Text(n.and_then(|n| self.shared.get(n)).cloned().unwrap_or_default()));
                    } else {
                        cell.children.push(Node::Text(v));
                    }
                    out.push(Node::Element(cell));
                }
            }
            _ => self.children(e, out),
        }
        self.ns.pop(pushed);
    }
}

// ------------------------------------------------------------------ the Excel number format

/// Whether the locale's short date is month/day/year (spec B23: the constructor compares the locale's short date
/// with "%m/%d/%y"): set from the system locale by the desktop program and from the browser's by the web build.
static MONTH_FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Sets the locale short date the Excel import's built-in formats use: month first gives "m/d/yyyy", any other
/// order "yyyy-m-d".
pub fn set_month_first_date(month_first: bool) {
    MONTH_FIRST.store(month_first, std::sync::atomic::Ordering::Relaxed);
}

/// Whether a locale name (en_US, en-PH, fr_CA.UTF-8) has a month/day/year short date. INFERENCE (STILL UNKNOWN B23,
/// the exact text wx gives): the regions whose short date starts with the month.
pub fn month_first_locale(name: &str) -> bool {
    let region = name.split(['_', '-']).nth(1).unwrap_or("").split(['.', '@']).next().unwrap_or("");
    matches!(region.to_ascii_uppercase().as_str(), "US" | "PH" | "FM" | "MH" | "PW" | "BZ" | "AS" | "GU" | "MP" | "PR" | "UM" | "VI")
}

/// The short date when a cell's number format is a built-in one (excel.xsl reads only the workbook's own formats):
/// "m/d/yyyy" for a month-first locale, else "yyyy-m-d".
fn default_date() -> &'static str {
    date_for(MONTH_FIRST.load(std::sync::atomic::Ordering::Relaxed))
}

fn date_for(month_first: bool) -> &'static str {
    if month_first { "m/d/yyyy" } else { "yyyy-m-d" }
}

/// A cell's number in its format (excelNumFormatter, spec B23): the format section by the value's sign, then the
/// format's digit, date, time and literal parts.
pub fn excel_number(value: &str, format: &str) -> String {
    let format = if format.is_empty() { default_date().to_string() } else { section(value, format).replace("&quot;", "\"") };
    let v = leading_number(value);
    render(value.trim(), v, &format)
}

/// atof: the number at the start of the text (0 when there is none).
fn leading_number(s: &str) -> f64 {
    let s = s.trim_start();
    let end = s.char_indices().take_while(|&(i, c)| c.is_ascii_digit() || c == '.' || ((c == '-' || c == '+') && (i == 0 || s[..i].ends_with(['e', 'E']))) || c == 'e' || c == 'E').last().map_or(0, |(i, c)| i + c.len_utf8());
    (0..=end).rev().find_map(|k| s[..k].parse::<f64>().ok()).unwrap_or(0.0)
}

/// The format's section for the value: positive 0, negative 1, zero 2 (3 when the value's text does not start
/// with '0'); one section is used for all, two sections choose by the low bit; an empty section gives the whole
/// format. The ';' of an entity does not split.
fn section(value: &str, format: &str) -> String {
    let v = leading_number(value);
    let index = if v > 0.0 {
        0
    } else if v < 0.0 {
        1
    } else if value.trim_start().starts_with('0') {
        2
    } else {
        3
    };
    let mut parts = Vec::new();
    let mut start = 0;
    let mut entity = false;
    for (i, c) in format.char_indices() {
        match c {
            '&' => entity = true,
            ';' if entity => entity = false,
            ';' => {
                parts.push(&format[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&format[start..]);
    let chosen = match parts.len() {
        1 => parts[0],
        2 => parts[index & 1],
        // INFERENCE: three sections and the fourth case (undefined in the format's rules): the whole format.
        _ => parts.get(index).copied().unwrap_or(format),
    };
    if chosen.is_empty() { format.to_string() } else { chosen.to_string() }
}

/// The value's digits rounded half up to `decimals` places on its decimal text (no floating point), after
/// division by 1000 `thousands` times: (negative, integer digits, fraction digits).
fn digits(text: &str, v: f64, decimals: usize, thousands: usize) -> (bool, String, String) {
    let plain = if text.contains(['e', 'E']) || text.parse::<f64>().is_err() { format!("{v}") } else { text.to_string() };
    let negative = plain.starts_with('-');
    let plain = plain.trim_start_matches(['-', '+']);
    let (int, frac) = plain.split_once('.').unwrap_or((plain, ""));
    let mut all: Vec<u8> = format!("{}{}", "0".repeat(3 * thousands), int).bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
    let point = all.len() - frac.len() - 3 * thousands;
    let keep = point + decimals;
    if all.len() > keep {
        let up = all[keep] >= 5;
        all.truncate(keep);
        if up {
            let mut k = keep;
            loop {
                if k == 0 {
                    all.insert(0, 1);
                    break;
                }
                k -= 1;
                if all[k] == 9 {
                    all[k] = 0;
                } else {
                    all[k] += 1;
                    break;
                }
            }
        }
    }
    all.resize(all.len().max(keep), 0);
    let split = all.len() - decimals;
    let s = |d: &[u8]| d.iter().map(|b| (b + b'0') as char).collect::<String>();
    let int = s(&all[..split]).trim_start_matches('0').to_string();
    (negative, int, s(&all[split..]))
}

fn render(text: &str, v: f64, format: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    // The date and time of the serial number: day 1 is 1900-01-01, every fourth year a leap year (so 1900 has a
    // 29 February, serial 60).
    let serial = v.floor() as i64;
    let seconds = ((v - v.floor()) * 86400.0) as i64;
    let (mut y, mut d) = (1900i64, serial - 1);
    let leap = |y: i64| y % 4 == 0;
    while d >= if leap(y) { 366 } else { 365 } {
        d -= if leap(y) { 366 } else { 365 };
        y += 1;
    }
    let lengths = [31, if leap(y) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0;
    while month < 11 && d >= lengths[month] {
        d -= lengths[month];
        month += 1;
    }
    let (day, weekday) = (d + 1, ((serial - 1).rem_euclid(7)) as usize);
    let ampm = format.contains("AM/PM") || format.contains("A/P");
    let hour24 = seconds / 3600;
    let hour = if ampm { if hour24 % 12 == 0 { 12 } else { hour24 % 12 } } else { hour24 % 24 };
    let f: Vec<char> = format.chars().collect();
    let at = |k: usize, s: &str| s.chars().enumerate().all(|(j, c)| f.get(k + j) == Some(&c));
    let run = |k: usize, c: char| f[k..].iter().take_while(|&&x| x == c).count();
    let mut out = String::new();
    let mut k = 0;
    let mut after_hour = false;
    let mut dated = false;
    let mut number_done = false;
    while k < f.len() {
        let c = f[k];
        match c {
            '"' => {
                let end = f[k + 1..].iter().position(|&x| x == '"').map_or(f.len(), |p| k + 1 + p);
                out.extend(&f[k + 1..end]);
                k = end + 1;
                continue;
            }
            '\\' => {
                if let Some(&x) = f.get(k + 1) {
                    out.push(x);
                }
                k += 2;
                continue;
            }
            '[' => {
                k = f[k..].iter().position(|&x| x == ']').map_or(f.len(), |p| k + p + 1);
                continue;
            }
            '*' | '_' => {
                k += 2;
                continue;
            }
            '#' | '0' | '.' if !number_done && (c != '.' || matches!(f.get(k + 1), Some('0' | '#'))) => {
                let mut int = String::new();
                while k < f.len() && matches!(f[k], '#' | '0' | ',') {
                    int.push(f[k]);
                    k += 1;
                }
                let mut decimals = 0;
                let mut point = false;
                if f.get(k) == Some(&'.') {
                    point = true;
                    k += 1;
                    while k < f.len() && matches!(f[k], '#' | '0') {
                        decimals += usize::from(f[k] == '0');
                        k += 1;
                    }
                }
                let mut thousands = int.len() - int.trim_end_matches(',').len();
                while f.get(k) == Some(&',') {
                    thousands += 1;
                    k += 1;
                }
                let int_pattern = int.trim_end_matches(',');
                let zeros = int_pattern.matches('0').count();
                let (neg, mut whole, frac) = digits(text, v, decimals, thousands);
                if whole.len() < zeros {
                    whole = format!("{}{whole}", "0".repeat(zeros - whole.len()));
                }
                if int_pattern.contains(',') {
                    let b = whole.as_bytes();
                    whole = b.iter().enumerate().fold(String::new(), |mut s, (i, &d)| {
                        if i > 0 && (b.len() - i) % 3 == 0 {
                            s.push(',');
                        }
                        s.push(d as char);
                        s
                    });
                }
                // A '-' goes in front even when the negative section was chosen.
                if neg && (!whole.is_empty() || !frac.is_empty()) {
                    out.push('-');
                }
                out.push_str(&whole);
                if point && decimals > 0 {
                    out.push('.');
                    out.push_str(&frac);
                }
                // shortcut: exponents (E+, E-) and a second digit run are not formatted; upgrade if a workbook
                // needs them.
                number_done = true;
                continue;
            }
            'y' if run(k, 'y') >= 2 => {
                let n = run(k, 'y');
                out.push_str(&if n >= 4 { format!("{y:04}") } else { format!("{:02}", y % 100) });
                k += n;
                dated = true;
                continue;
            }
            'm' => {
                let n = run(k, 'm');
                if after_hour && n <= 2 {
                    let m = (seconds / 60) % 60;
                    out.push_str(&if n == 2 { format!("{m:02}") } else { m.to_string() });
                } else {
                    let name = MONTHS[month];
                    out.push_str(&match n {
                        1 => (month + 1).to_string(),
                        2 => format!("{:02}", month + 1),
                        3 => name[..3].to_string(),
                        4 => name.to_string(),
                        _ => name[..1].to_string(),
                    });
                }
                after_hour = false;
                k += n;
                dated = true;
                continue;
            }
            'd' => {
                let n = run(k, 'd');
                out.push_str(&match n {
                    1 => day.to_string(),
                    2 => format!("{day:02}"),
                    3 => DAYS[weekday][..3].to_string(),
                    _ => DAYS[weekday].to_string(),
                });
                k += n;
                dated = true;
                continue;
            }
            'h' => {
                let n = run(k, 'h');
                out.push_str(&if n >= 2 { format!("{hour:02}") } else { hour.to_string() });
                k += n;
                after_hour = true;
                dated = true;
                continue;
            }
            's' => {
                let n = run(k, 's');
                let s = seconds % 60;
                out.push_str(&if n >= 2 { format!("{s:02}") } else { s.to_string() });
                k += n;
                dated = true;
                continue;
            }
            'A' if at(k, "AM/PM") => {
                out.push_str(if hour24 < 12 { "AM" } else { "PM" });
                k += 5;
                continue;
            }
            'A' if at(k, "A/P") => {
                out.push(if hour24 < 12 { 'A' } else { 'P' });
                k += 3;
                continue;
            }
            // A slash is kept after a date part or at the start; elsewhere (a fraction) it gives nothing.
            '/' => {
                if dated || k == 0 {
                    out.push('/');
                }
            }
            ':' => out.push(':'),
            c => {
                after_hour = false;
                out.push(c);
            }
        }
        k += 1;
    }
    out
}

// ------------------------------------------------------------------ daisy.xsl

/// Puts a placeholder where each MathML element stands, its formula apart in `text`.
pub(crate) fn take_maths(e: &mut Element, text: &mut Text) {
    for c in &mut e.children {
        if let Node::Element(k) = c {
            if local(&k.name) == "math" {
                *c = Node::Text(crate::mathml::latex(k).map(|source| text.put(&source, false)).unwrap_or_else(|_| k.text()));
            } else {
                take_maths(k, text);
            }
        }
    }
}

/// Puts the numbers of the numbered lists (type "ol"), which a DTBook reader shows, into their items' text.
fn number_lists(e: &mut Element) {
    if local(&e.name) == "list" && e.attr("type") == Some("ol") {
        let kind = e.attr("enum").and_then(Kind::of_type).unwrap_or(Kind::Decimal);
        let mut next: i64 = e.attr("start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
        for c in &mut e.children {
            if let Node::Element(item) = c {
                if local(&item.name) == "li" {
                    let number = kind.number(next);
                    next = next.saturating_add(1);
                    // Some files have them in the text as well.
                    let text = item.text();
                    let typed = text.trim_start().trim_start_matches('(').strip_prefix(number.as_str()).is_some_and(|r| r.starts_with(['.', ')']));
                    if !typed {
                        begin(item, &format!("{number}. "));
                    }
                }
            }
        }
    }
    for c in &mut e.children {
        if let Node::Element(k) = c {
            number_lists(k);
        }
    }
}

/// Puts `words` before the first text of the element.
fn begin(e: &mut Element, words: &str) {
    let first = e.children.iter_mut().find(|c| !matches!(c, Node::Text(t) if t.trim().is_empty()) && !matches!(c, Node::Pi(_)));
    match first {
        Some(Node::Text(t)) => *t = format!("{words}{}", t.trim_start()),
        Some(Node::Element(k)) if matches!(local(&k.name), "p" | "lic" | "sent" | "w" | "span" | "line") => begin(k, words),
        _ => e.children.insert(0, Node::Text(words.to_string())),
    }
}

/// The DAISY stylesheet (daisy.xsl, spec B24) over a DTBook text: the tree the tag processor reads, under an unnamed
/// root, its formulas apart in `text`, as the program's own MathML step lost a fraction's line. The stylesheet's no-namespace templates match only elements in no
/// namespace, as the stylesheet is written: a DTBook 2005 file (in its namespace) keeps its elements as they are.
pub fn daisy(source: &str, text: &mut Text) -> Result<Element, String> {
    let mut doc = docx::read_xml(source)?;
    take_maths(&mut doc, text);
    number_lists(&mut doc);
    let mut root = Element::default();
    let mut d = Daisy { ns: Ns::default(), in_note: 0 };
    d.walk(&doc, &[], None, &mut root.children);
    Ok(root)
}

struct Daisy {
    ns: Ns,
    in_note: usize,
}

impl Daisy {
    fn is(&self, e: &Element, uri: &str, l: &str) -> bool {
        self.ns.of(&e.name) == (uri, l)
    }

    /// The children, each knowing the elements before it and its parent.
    fn children(&mut self, e: &Element, keep: &dyn Fn(&Self, &Element) -> bool, out: &mut Vec<Node>) {
        let els: Vec<&Element> = e.element_children().collect();
        let mut k = 0;
        for c in &e.children {
            match c {
                Node::Text(t) => out.push(Node::Text(t.clone())),
                Node::Element(child) => {
                    if keep(self, child) {
                        self.walk(child, &els[..k], Some(e), out);
                    }
                    k += 1;
                }
                Node::Pi(_) => {}
            }
        }
    }

    fn copy(&mut self, e: &Element, attrs: bool, out: &mut Vec<Node>) {
        let mut c = Element { name: e.name.clone(), attrs: if attrs { e.attrs.clone() } else { Vec::new() }, children: Vec::new() };
        self.children(e, &|_, _| true, &mut c.children);
        out.push(Node::Element(c));
    }

    fn walk(&mut self, e: &Element, before: &[&Element], parent: Option<&Element>, out: &mut Vec<Node>) {
        let pushed = self.ns.push(e);
        let (uri, l) = self.ns.of(&e.name);
        let (uri, l) = (uri.to_string(), l.to_string());
        let none = uri.is_empty();
        let prev = |k: usize| before.len().checked_sub(k).map(|i| before[i]);
        let all = |_: &Self, _: &Element| true;
        match (uri.as_str(), l.as_str()) {
            ("", "body") => {
                let mut body = el("body");
                self.children(e, &all, &mut body.children);
                out.push(Node::Element(body));
            }
            ("" | DTBOOK, "img") => {
                if let Some(alt) = e.attr("alt") {
                    out.push(with("note", vec![Node::Text(alt.to_string())]));
                }
            }
            (DTBOOK, "th") => self.copy(e, false, out),
            ("", "th") | ("", "td") => {
                if before.iter().any(|s| self.is(s, "", &l)) {
                    out.push(empty("bc:tab"));
                }
                self.children(e, &all, out);
            }
            ("" | DTBOOK, "p") if prev(1).is_some_and(|n| self.is(n, &uri, "note")) && prev(2).is_some_and(|p| self.is(p, &uri, "p")) => {
                let mut p = el("p");
                p.attrs.push(("class".into(), "bc-para-continue".into()));
                self.children(e, &all, &mut p.children);
                out.push(Node::Element(p));
            }
            ("", "p") if e.element_children().any(|c| self.is(c, "", "citation")) => self.children(e, &all, out),
            ("", "p" | "citation") => {
                if self.in_note > 0 {
                    self.children(e, &all, out);
                } else {
                    self.copy(e, true, out);
                }
            }
            ("", "table") => {
                out.push(empty("bc:htbs"));
                self.children(e, &all, out);
                out.push(empty("bc:htbe"));
            }
            ("", "caption") if parent.is_some_and(|p| self.is(p, "", "table")) => {
                out.push(empty("bc:htbcs"));
                self.children(e, &all, out);
                out.push(empty("bc:htbce"));
            }
            ("", "tr") => {
                if before.iter().any(|s| self.is(s, "", "tr")) {
                    out.push(empty("bc:newline"));
                }
                // Only the row's th and td children (the text between them is not copied).
                let cells: Vec<&Element> = e.element_children().collect();
                for (k, c) in cells.iter().enumerate() {
                    if self.is(c, "", "th") || self.is(c, "", "td") {
                        self.walk(c, &cells[..k], Some(e), out);
                    }
                }
            }
            _ => {
                let note = none && l == "note";
                self.in_note += usize::from(note);
                self.copy(e, true, out);
                self.in_note -= usize::from(note);
            }
        }
        self.ns.pop(pushed);
    }
}

// ------------------------------------------------------------------ pages2009.xsl

const SF: &str = "http://developer.apple.com/namespaces/sf";

/// What the import says for a Pages document saved by Pages 2013 or later (message 2660, its second sentence, about
/// converting on a Macintosh, left out: BrailleCraft does not convert).
pub const PAGES_IWA: &str = crate::mark!("This document must be converted to Pages 09 format. You can do this yourself with a Pages installation on a Macintosh computer.");

/// The Pages 2009 stylesheet (pages2009.xsl, spec B25) over index.xml: the body text storage as doc, head and body
/// with a para of each paragraph's whole text (its runs, styles, tabs and breaks lost), every other storage dropped,
/// and the text of anything else copied where it stands (XSLT's built-in rules); whitespace-only text is dropped
/// (strip-space). Then the run combining, which finds no runs and leaves the body's children under the body. The
/// bytes are the package (a zip holding index.xml), or index.xml itself as a folder bundle holds it (`pages_bundle`).
pub fn pages(bytes: &[u8]) -> Result<Element, String> {
    let index = if bytes.starts_with(b"PK") {
        let parts = docx::parts(bytes)?;
        match docx::xml_part(&parts, "index.xml")? {
            Some(index) => index,
            None if docx::part(&parts, "Index/Document.iwa").is_some() => return Err(PAGES_IWA.into()),
            None => return Err("index.xml was not found in the Pages document.".into()),
        }
    } else {
        let text = String::from_utf8_lossy(bytes);
        docx::read_xml(text.strip_prefix('\u{feff}').unwrap_or(&text))?
    };
    let mut root = Element::default();
    pages_walk(&index, &mut Ns::default(), &mut root.children);
    Ok(root)
}

fn pages_walk(e: &Element, ns: &mut Ns, out: &mut Vec<Node>) {
    let n = ns.push(e);
    let sf = |name: &str, ns: &Ns| -> Option<String> {
        let (uri, local) = ns.of(name);
        (uri == SF).then(|| local.to_string())
    };
    match sf(&e.name, ns).as_deref() {
        Some("text-storage") => {
            let kind = e.attrs.iter().find(|(a, _)| sf(a, ns).as_deref() == Some("kind")).map(|(_, v)| v.as_str());
            if kind.is_none() {
                // A storage that does not say its kind: its paragraphs stand where it does.
                for c in &e.children {
                    pages_node(c, ns, out);
                }
            } else if kind == Some("body") {
                let mut b = el("body");
                for c in &e.children {
                    pages_node(c, ns, &mut b.children);
                }
                // combineruns: the doc element becomes the body, the head dropped.
                out.push(Node::Element(b));
            }
        }
        Some("p") => {
            let mut text = String::new();
            pages_text(e, &mut text);
            out.push(with("para", vec![Node::Text(text)]));
        }
        _ => {
            for c in &e.children {
                pages_node(c, ns, out);
            }
        }
    }
    ns.pop(n);
}

fn pages_node(c: &Node, ns: &mut Ns, out: &mut Vec<Node>) {
    match c {
        Node::Element(e) => pages_walk(e, ns, out),
        Node::Text(t) if !t.trim().is_empty() => out.push(Node::Text(t.clone())),
        _ => {}
    }
}

/// value-of: the element's text, whitespace-only text nodes stripped.
fn pages_text(e: &Element, out: &mut String) {
    for c in &e.children {
        match c {
            Node::Text(t) if !t.trim().is_empty() => out.push_str(t),
            Node::Element(child) => pages_text(child, out),
            _ => {}
        }
    }
}

/// A Pages folder bundle's index (BrailleCraft's own: spec B25 leaves open whether a folder can be opened): its
/// index.xml, or index.xml.gz inflated.
pub fn pages_bundle(dir: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    match std::fs::read(dir.join("index.xml")) {
        Ok(b) => Ok(b),
        Err(_) => {
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(std::fs::File::open(dir.join("index.xml.gz"))?).read_to_end(&mut out)?;
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excel_dates_take_the_locale_short_date() {
        assert!(month_first_locale("en_US.UTF-8") && month_first_locale("en-PH") && !month_first_locale("en_GB") && !month_first_locale("de-DE") && !month_first_locale("C"));
        assert_eq!(render("45000", 45000.0, date_for(true)), "3/15/2023");
        assert_eq!(render("45000", 45000.0, date_for(false)), "2023-3-15");
    }

    /// The text of a tree, a tab element as a tab.
    fn text_of(e: &Element) -> String {
        let of = |n: &Node| match n {
            Node::Text(t) => t.clone(),
            Node::Element(e) if e.name == "bc:tab" => "\t".into(),
            Node::Element(e) => text_of(e),
            Node::Pi(_) => String::new(),
        };
        e.children.iter().map(of).collect()
    }

    #[test]
    fn excel_reads_formatted_and_inline_text_and_targets_from_the_root() {
        let ns = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main""#;
        let workbook = format!(r#"<workbook {ns} xmlns:r="r"><sheets><sheet name="A" r:id="rId1"/></sheets></workbook>"#);
        let shared = format!(r#"<sst {ns}><si><t>plain</t></si><si><r><t xml:space="preserve">Total </t></r><r><rPr><b/></rPr><t>due</t></r><rPh><t>x</t></rPh></si></sst>"#);
        let sheet = format!(r#"<worksheet {ns}><sheetData><row><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="inlineStr"><is><t>inside</t></is></c></row></sheetData></worksheet>"#);
        for target in ["/xl/worksheets/sheet1.xml", "worksheets/sheet1.xml"] {
            let rels = format!(r#"<Relationships><Relationship Id="rId1" Target="{target}"/></Relationships>"#);
            let file = docx::stored_zip(&[
                ("xl/workbook.xml", workbook.as_bytes()),
                ("xl/_rels/workbook.xml.rels", rels.as_bytes()),
                ("xl/sharedStrings.xml", shared.as_bytes()),
                ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ]);
            assert_eq!(text_of(&excel(&file).unwrap()), "plainTotal dueinside", "{target}");
        }
    }

    #[test]
    fn opendocument_keeps_tabs() {
        let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:text><text:p>Name<text:tab/>Age<text:s/>of</text:p></office:text></office:body></office:document-content>"#;
        let tree = opendocument(&docx::stored_zip(&[("content.xml", content.as_bytes())])).unwrap();
        assert_eq!(text_of(&tree), "Name\tAge of");
    }

    #[test]
    fn excel_numbers_take_their_formats() {
        assert_eq!(excel_number("1234.5", "#,##0.00"), "1,234.50");
        assert_eq!(excel_number("0.25", "0%"), "0%");
        assert_eq!(excel_number("45000", ""), "3/15/2023");
        assert_eq!(excel_number("45000.75", "h:mm AM/PM"), "6:00 PM");
        assert_eq!(excel_number("-3", "0;(0)"), "(-3)");
        assert_eq!(excel_number("60", "yyyy-mm-dd"), "1900-02-29");
        assert_eq!(excel_number("2.675", "0.00"), "2.68");
        assert_eq!(excel_number("1500000", "#,##0,\"K\""), "1,500K");
    }

    #[test]
    fn daisy_formulas_go_apart_and_numbered_lists_have_their_numbers() {
        let doc = r#"<dtbook><p>Use <math xmlns="http://www.w3.org/1998/Math/MathML"><mfrac><mi>a</mi><mn>2</mn></mfrac></math> cup</p><list type="ol" enum="a" start="3"><li>x</li><li><p>y</p></li><li>e. z</li></list></dtbook>"#;
        let mut text = Text::marked(doc);
        let tree = daisy(doc, &mut text).unwrap();
        let mut s = String::new();
        for c in &tree.children {
            if let Node::Element(e) = c {
                crate::word::serialize(e, &mut s);
            }
        }
        assert!(s.contains(&format!("Use {} cup", text.placeholder(0))), "{s}");
        assert_eq!(text.formulas[0].rows, [r"\(\frac{a}{2}\)"]);
        assert!(s.contains(">c. x<") && s.contains(">d. y<") && s.contains(">e. z<"), "{s}");
    }

    #[test]
    fn pages_body_paragraphs_as_para() {
        let bytes = include_bytes!("../tests/samples/sample.pages");
        assert_eq!(crate::filekind::detect("letter.pages", bytes), crate::filekind::FileKind::Pages);
        assert_eq!(crate::filekind::detect("letter.zip", bytes), crate::filekind::FileKind::Pages);
        let tree = pages(bytes).unwrap();
        let mut s = String::new();
        for c in &tree.children {
            match c {
                Node::Element(e) => crate::word::serialize(e, &mut s),
                Node::Text(t) => s.push_str(t),
                Node::Pi(_) => {}
            }
        }
        assert_eq!(s, "Letter<body><para>Dear Sam,</para><para>Bold words and more.</para></body>");
        let iwa = docx::stored_zip(&[("Index/Document.iwa", b"x")]);
        assert_eq!(pages(&iwa).unwrap_err(), PAGES_IWA);
    }
}
