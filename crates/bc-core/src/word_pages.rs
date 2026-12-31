//! The pages of a Word document as Word last laid them out, for Print Page Breaks, Mark from Word document. Word writes
//! where its pages began into the file (w:lastRenderedPageBreak); the original asks Word itself for them.

use crate::docx::{Element, Node};
use crate::word::number_text;

/// The element that stands where a page begins; its text is the page's number as the document shows it.
pub const PAGE: &str = "bc:printpage";

/// Puts a `PAGE` element in the main text (w:body) where each page begins: in the paragraph itself when the page begins
/// with it, else in the run. Pages are those Word wrote down, with the document's own page and section breaks.
pub fn mark(body: &mut Element) {
    let mut sections = Vec::new();
    for c in body.element_children() {
        let own = if c.name == "w:sectPr" { Some(c) } else { c.at(&["w:pPr", "w:sectPr"]) };
        sections.extend(own.map(Section::read));
    }
    let mut pages = Pages { page: 1, highest: 0, format: String::new(), fresh: true, begins: None, begun: false, first: None };
    pages.section(sections.first(), true);
    let mut at = 0;
    for c in &mut body.children {
        let Node::Element(c) = c else { continue };
        let ends = c.at(&["w:pPr", "w:sectPr"]).is_some();
        pages.walk(c);
        if ends {
            at += 1;
            pages.section(sections.get(at), false);
        }
    }
}

struct Section {
    kind: String,
    start: Option<i64>,
    format: String,
}

impl Section {
    fn read(e: &Element) -> Section {
        let number = |name: &str| e.element("w:pgNumType").and_then(|n| n.attr(name));
        Section {
            kind: e.element("w:type").and_then(|t| t.attr("w:val")).unwrap_or("nextPage").to_string(),
            start: number("w:start").and_then(|s| s.trim().parse().ok()),
            format: number("w:fmt").unwrap_or("decimal").to_string(),
        }
    }
}

struct Pages {
    page: i64,
    /// The highest page of the section that has its mark: the cells of a table's row pass over the same pages.
    highest: i64,
    format: String,
    /// The page has begun and has nothing on it.
    fresh: bool,
    /// The number of a page whose mark waits for what the page begins with.
    begins: Option<String>,
    /// The paragraph being read has had something in it, and the number of the page that began before that.
    begun: bool,
    first: Option<String>,
}

impl Pages {
    fn next(&mut self) {
        self.page += 1;
        self.begin();
    }

    fn begin(&mut self) {
        self.fresh = true;
        if self.page > self.highest {
            self.highest = self.page;
            self.begins = Some(number_text(self.page, &self.format));
        }
    }

    fn section(&mut self, section: Option<&Section>, first: bool) {
        let Some(section) = section else {
            if first {
                self.begin();
            }
            return;
        };
        self.format.clone_from(&section.format);
        let runs_on = !first && matches!(section.kind.as_str(), "continuous" | "nextColumn");
        if !first && !runs_on {
            self.page += 1;
        }
        if let Some(start) = section.start {
            self.page = start;
            self.highest = if runs_on { start } else { start - 1 };
        }
        match section.kind.as_str() {
            "evenPage" if self.page % 2 != 0 && !first => self.page += 1,
            "oddPage" if self.page % 2 == 0 && !first => self.page += 1,
            _ => {}
        }
        if !runs_on {
            self.highest = self.highest.min(self.page - 1);
            self.begin();
        }
    }

    fn walk(&mut self, e: &mut Element) {
        match e.name.as_str() {
            "w:p" => self.paragraph(e),
            "w:tr" => self.row(e),
            "w:r" => self.run(e),
            // What is not shown, and text boxes, which are in the file twice.
            "w:pPr" | "w:rPr" | "w:tblPr" | "w:tblGrid" | "w:trPr" | "w:tcPr" | "w:sectPr" | "w:del" | "w:moveFrom" => {}
            _ => self.walk_children(e),
        }
    }

    fn walk_children(&mut self, e: &mut Element) {
        for c in &mut e.children {
            if let Node::Element(c) = c {
                self.walk(c);
            }
        }
    }

    fn paragraph(&mut self, p: &mut Element) {
        let before = p.at(&["w:pPr", "w:pageBreakBefore"]).is_some_and(|b| !matches!(b.attr("w:val"), Some("0" | "false" | "off")));
        if before && !self.fresh {
            self.next();
        }
        self.begun = false;
        self.first = self.begins.take();
        self.walk_children(p);
        if let Some(number) = self.first.take() {
            let at = p.children.iter().position(|c| !matches!(c, Node::Element(e) if e.name == "w:pPr")).unwrap_or(p.children.len());
            p.children.insert(at, page(number));
        }
    }

    fn run(&mut self, r: &mut Element) {
        let mut out = Vec::with_capacity(r.children.len());
        for c in std::mem::take(&mut r.children) {
            let Node::Element(e) = &c else {
                out.push(c);
                continue;
            };
            match e.name.as_str() {
                "w:lastRenderedPageBreak" => {
                    // After a break of the document's own it is that break's page.
                    if !self.fresh {
                        self.next();
                    }
                    continue;
                }
                "w:br" if e.attr("w:type") == Some("page") => {
                    out.push(c);
                    self.next();
                    continue;
                }
                "w:rPr" | "w:fldChar" | "w:instrText" | "w:delText" => {}
                "w:t" if e.text().is_empty() => {}
                _ => {
                    let begins = self.begins.take();
                    if self.begun {
                        out.extend(begins.map(page));
                    } else {
                        self.first = begins.or(self.first.take());
                    }
                    (self.begun, self.fresh) = (true, false);
                }
            }
            out.push(c);
        }
        r.children = out;
    }

    /// A row's cells stand side by side: each begins on the page the row begins on.
    fn row(&mut self, row: &mut Element) {
        let (page, fresh) = (self.page, self.fresh);
        let mut last = page;
        for c in &mut row.children {
            let Node::Element(cell) = c else { continue };
            (self.page, self.fresh) = (page, fresh);
            self.walk(cell);
            last = last.max(self.page);
        }
        (self.page, self.fresh) = (last, false);
        // A page that begins with the row is marked before it.
        let first = row.children.iter_mut().find_map(|c| match c {
            Node::Element(cell) if cell.name == "w:tc" => Some(cell),
            _ => None,
        });
        let paragraph = first.and_then(|cell| {
            cell.children.iter_mut().find_map(|c| match c {
                Node::Element(p) if p.name == "w:p" => Some(p),
                _ => None,
            })
        });
        if let Some(p) = paragraph {
            if let Some(k) = p.children.iter().position(|c| matches!(c, Node::Element(e) if e.name == PAGE)) {
                // A mark further in stands in a run.
                let mark = p.children.remove(k);
                row.children.insert(0, mark);
            }
        }
    }
}

fn page(number: String) -> Node {
    Node::Element(Element { name: PAGE.into(), children: vec![Node::Text(number)], ..Element::default() })
}
