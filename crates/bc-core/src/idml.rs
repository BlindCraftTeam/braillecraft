//! Adobe InDesign documents (BrailleCraft's own addition, plan line D13): an IDML package written as HTML for the HTML
//! import chain, as an EPUB book's content is. An .indd or .indt file is converted to IDML first (indd-utils).
//!
//! - The pages come in order and the items of a page in reading order (`order`): rows cut apart by the empty space
//!   between them, then columns. A threaded story comes whole at its first frame. What does not print is left out:
//!   the pasteboard, hidden and nonprinting layers and items; so are the master pages' items (running heads).
//! - A page's number is marked (`bc:pageNumStart`) only when no story already written runs on to it: the package does
//!   not say where a story breaks between its frames.
//! - Paragraph styles give headings, block quotes and lists; bold, italic and underline come through where they differ
//!   from the paragraph's own style; footnotes follow their paragraph, as in the Word import.
//! - A table comes in as a table, a picture as its alt text, an anchored frame after the paragraph it is anchored in.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use crate::web_page::Kind;
use crate::docx::{self, Element, Part};

/// The first bytes of an InDesign database (.indd, .indt).
const INDD: [u8; 16] = [0x06, 0x06, 0xED, 0xF5, 0xD8, 0x1D, 0x46, 0xE5, 0xBD, 0x31, 0xEF, 0xE7, 0xFE, 0x74, 0xB7, 0x1D];

/// How deep frames anchored in frames and tables in tables are followed.
const DEPTH: usize = 24;

/// Whether the bytes are an InDesign document (.indd, .indt).
pub fn is_indd(bytes: &[u8]) -> bool {
    bytes.starts_with(&INDD)
}

/// Whether the bytes are an IDML package: a zip with a designmap.xml.
pub fn is_idml(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") && bytes.windows(13).any(|w| w == b"designmap.xml")
}

/// The document as HTML.
pub fn read(bytes: &[u8]) -> Result<String, String> {
    let fail = |e: String| crate::tr!("This InDesign document could not be read: {e}.", e);
    if is_indd(bytes) {
        return html(&converted(bytes).map_err(fail)?).map_err(fail);
    }
    html(bytes).map_err(fail)
}

#[cfg(feature = "indesign")]
fn converted(indd: &[u8]) -> Result<Vec<u8>, String> {
    indd::convert(indd, "document.indd").map(|c| c.idml).map_err(|e| e.to_string())
}

/// The web core is given the IDML its page had the converter's module make.
#[cfg(not(feature = "indesign"))]
fn converted(_: &[u8]) -> Result<Vec<u8>, String> {
    Err("it was not converted to IDML".into())
}

fn html(bytes: &[u8]) -> Result<String, String> {
    let parts = docx::parts(bytes)?;
    let map = docx::xml_part(&parts, "designmap.xml")?.ok_or("it has no designmap.xml")?;
    let doc = Doc::load(&parts, &map)?;
    let mut out = String::from("<html><body>\n");
    doc.write(&mut out);
    out.push_str("</body></html>\n");
    Ok(out)
}

/// An attribute's value, "" when it is not there.
fn at<'a>(e: &'a Element, name: &str) -> &'a str {
    e.attr(name).unwrap_or("")
}

fn number(e: &Element, name: &str) -> Option<usize> {
    e.attr(name)?.trim().parse().ok()
}

// ------------------------------------------------------------------ styles

/// What a paragraph or character style, with the styles it is based on, says of its text.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Look {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    /// "ul", "ol" or "" (no list).
    pub list: Option<&'static str>,
    pub level: Option<usize>,
    /// The block's element: h1 to h6, blockquote or p.
    pub tag: Option<&'static str>,
    pub numbers: Numbers,
}

/// The list of Scribus that each story counts by itself.
pub(crate) const LOCAL: &str = "<local block>";

/// How a numbered paragraph's number is made.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Numbers {
    pub kind: Option<Kind>,
    /// What is written: "^#" stands for the number, "^1" to "^9" for the last number of a level.
    pub form: Option<String>,
    pub start: Option<i64>,
    /// Whether it goes on from the number before, else it begins at `start`.
    pub goes_on: Option<bool>,
    /// Whether it begins again after a paragraph that has no number in its list.
    pub side_by_side: Option<bool>,
    /// Whether it begins again after an item of a level above.
    pub under: Option<bool>,
    /// Whether it is written after the numbers of the levels above, and begins again only after one (Scribus).
    pub after_above: Option<bool>,
    /// The list it counts in.
    pub list: Option<String>,
}

impl Look {
    /// The attributes an element (a style or a text range) sets itself.
    fn of(e: &Element) -> Look {
        let mut look = Look::default();
        if let Some(face) = e.attr("FontStyle") {
            look.face(face);
        }
        look.underline = e.attr("Underline").map(|v| v == "true");
        look.list = e.attr("BulletsAndNumberingListType").map(|v| match v {
            "BulletList" => "ul",
            "NumberedList" => "ol",
            _ => "",
        });
        look.level = number(e, "NumberingLevel");
        let property = |name: &str| e.element("Properties").and_then(|p| p.element(name));
        look.numbers = Numbers {
            kind: property("NumberingFormat").map(Element::text).or(e.attr("NumberingFormat").map(str::to_string)).map(|f| {
                let f = f.trim();
                if f.starts_with("01") || f.starts_with("001") {
                    Kind::Zero
                } else if let Some(k) = ["i,", "I,", "a,", "A,"].iter().position(|p| f.starts_with(p)) {
                    [Kind::LowerRoman, Kind::UpperRoman, Kind::Lower, Kind::Upper][k]
                } else {
                    Kind::Decimal
                }
            }),
            form: e.attr("NumberingExpression").map(str::to_string),
            start: e.attr("NumberingStartAt").and_then(|v| v.trim().parse().ok()),
            goes_on: e.attr("NumberingContinue").map(|v| v != "false"),
            side_by_side: None,
            after_above: None,
            under: e.attr("NumberingApplyRestartPolicy").map(|v| v != "false"),
            list: property("AppliedNumberingList").map(Element::text).or(e.attr("AppliedNumberingList").map(str::to_string)),
        };
        look
    }

    /// The weight and slant a font's name tells.
    pub fn face(&mut self, face: &str) {
        let face = face.to_lowercase();
        self.bold = Some(["bold", "black", "heavy", "fett"].iter().any(|w| face.contains(w)));
        self.italic = Some(["italic", "oblique", "kursiv"].iter().any(|w| face.contains(w)));
    }

    /// This look over `base`: what it does not set comes from there.
    pub fn over(self, base: &Look) -> Look {
        Look {
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            underline: self.underline.or(base.underline),
            list: self.list.or(base.list),
            level: self.level.or(base.level),
            tag: self.tag.or(base.tag),
            numbers: Numbers {
                kind: self.numbers.kind.or(base.numbers.kind),
                form: self.numbers.form.or_else(|| base.numbers.form.clone()),
                start: self.numbers.start.or(base.numbers.start),
                goes_on: self.numbers.goes_on.or(base.numbers.goes_on),
                side_by_side: self.numbers.side_by_side.or(base.numbers.side_by_side),
                under: self.numbers.under.or(base.numbers.under),
                after_above: self.numbers.after_above.or(base.numbers.after_above),
                list: self.numbers.list.or_else(|| base.numbers.list.clone()),
            },
        }
    }
}

const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];

/// The element a style's export tag names, when it is one the import uses.
fn export_tag(style: &Element) -> Option<String> {
    let mut maps = Vec::new();
    style.find_all(&|e| e.name == "StyleExportTagMap", &mut maps);
    maps.iter().map(|m| at(m, "ExportTag").trim().to_lowercase()).find(|t| !t.is_empty())
}

/// The block a paragraph style's name stands for: the last part of its group path ("Body Content:H1 Title").
pub(crate) fn tag_of_name(name: &str) -> Option<&'static str> {
    let name = name.replace("%3a", ":").replace("%3A", ":");
    let last = name.rsplit(':').next().unwrap_or("").trim_matches(['\\', ' ']).to_lowercase();
    if last == "title" {
        return Some("h1");
    }
    if last.contains("quote") {
        return Some("blockquote");
    }
    const WORDS: [&str; 10] = ["heading", "head", "header", "h", "überschrift", "titre", "título", "titulo", "titolo", "kop"];
    let word: String = last.chars().take_while(|c| c.is_alphabetic()).collect();
    if !WORDS.contains(&word.as_str()) {
        return None;
    }
    let rest = last[word.len()..].trim_start_matches([' ', '-', '_']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let level: usize = digits.parse().ok()?;
    HEADINGS.get(level.checked_sub(1)?).copied()
}

/// Each style's look by its Self, the styles it is based on taken in.
fn looks(styles: &Element, kind: &str) -> HashMap<String, Look> {
    let mut found = Vec::new();
    styles.find_all(&|e| e.name == kind, &mut found);
    let by_id: HashMap<&str, &Element> = found.iter().map(|e| (at(e, "Self"), *e)).collect();
    let mut out = HashMap::new();
    for style in &found {
        let mut look = Look::default();
        let mut seen = HashSet::new();
        let mut next = Some(*style);
        while let Some(s) = next {
            if !seen.insert(at(s, "Self")) {
                break;
            }
            let mut own = Look::of(s);
            let tag = export_tag(s);
            if kind == "ParagraphStyle" {
                own.tag = match tag.as_deref() {
                    Some("p") => Some("p"),
                    Some("blockquote") => Some("blockquote"),
                    Some(t) if HEADINGS.contains(&t) => HEADINGS.iter().find(|h| **h == t).copied(),
                    _ => tag_of_name(at(s, "Name")),
                };
            } else {
                match tag.as_deref() {
                    Some("strong" | "b") => own.bold = Some(true),
                    Some("em" | "i") => own.italic = Some(true),
                    _ => {}
                }
            }
            look = look.over(&own);
            // BasedOn is the style's Self, or its name alone for the program's own styles ("$ID/[No paragraph style]").
            let base = s.element("Properties").and_then(|p| p.element("BasedOn")).map(|b| b.text()).unwrap_or_default();
            let base = base.trim().to_string();
            next = by_id.get(base.as_str()).or_else(|| by_id.get(format!("{kind}/{base}").as_str())).copied();
        }
        out.insert(at(style, "Self").to_string(), look);
    }
    out
}

// ------------------------------------------------------------------ geometry

/// An ItemTransform: a b c d tx ty.
#[derive(Debug, Clone, Copy)]
struct Matrix([f64; 6]);

impl Matrix {
    const SAME: Matrix = Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    fn of(e: &Element) -> Matrix {
        let n: Vec<f64> = at(e, "ItemTransform").split_whitespace().filter_map(|v| v.parse().ok()).collect();
        <[f64; 6]>::try_from(n).map_or(Matrix::SAME, Matrix)
    }

    fn point(self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, tx, ty] = self.0;
        (a * x + c * y + tx, b * x + d * y + ty)
    }

    /// This transform, then `outer`.
    fn then(self, outer: Matrix) -> Matrix {
        let [a, b, c, d, tx, ty] = self.0;
        let [oa, ob, oc, od, _, _] = outer.0;
        let (x, y) = outer.point(tx, ty);
        Matrix([a * oa + b * oc, a * ob + b * od, c * oa + d * oc, c * ob + d * od, x, y])
    }
}

/// A box in the spread's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    fn around(points: impl Iterator<Item = (f64, f64)>) -> Option<Rect> {
        points.fold(None, |r: Option<Rect>, (x, y)| {
            Some(match r {
                None => Rect { left: x, top: y, right: x, bottom: y },
                Some(r) => Rect { left: r.left.min(x), top: r.top.min(y), right: r.right.max(x), bottom: r.bottom.max(y) },
            })
        })
    }

    /// The area of `other` that lies on this box; None when they do not meet. A line (a box with no width or height)
    /// has no area, so each side counts at least a point.
    pub fn shares(&self, other: &Rect) -> Option<f64> {
        let w = self.right.min(other.right) - self.left.max(other.left);
        let h = self.bottom.min(other.bottom) - self.top.max(other.top);
        (w >= 0.0 && h >= 0.0).then(|| w.max(1.0) * h.max(1.0))
    }
}

/// The box of a page item: the anchor points of its path.
fn item_box(item: &Element, m: Matrix) -> Option<Rect> {
    let path = item.element("Properties")?.element("PathGeometry")?;
    let mut points = Vec::new();
    path.find_all(&|e| e.name == "PathPointType", &mut points);
    Rect::around(points.iter().filter_map(|p| pair(at(p, "Anchor"))).map(|(x, y)| m.point(x, y)))
}

fn pair(text: &str) -> Option<(f64, f64)> {
    let mut n = text.split_whitespace().map(str::parse::<f64>);
    Some((n.next()?.ok()?, n.next()?.ok()?))
}

/// The reading order of boxes: cut into rows where no box crosses, each row into columns, each column into rows again;
/// boxes that cannot be cut apart come by their top, then their left. Boxes that overlap by up to 3 points (a hairline
/// or a frame's inset) are still cut apart.
fn order(boxes: &[Rect]) -> Vec<usize> {
    fn cut(boxes: &[Rect], mut set: Vec<usize>, span: fn(&Rect) -> (f64, f64)) -> Vec<Vec<usize>> {
        set.sort_by(|a, b| span(&boxes[*a]).0.total_cmp(&span(&boxes[*b]).0));
        let mut out: Vec<Vec<usize>> = Vec::new();
        let mut end = f64::NEG_INFINITY;
        for i in set {
            let (from, to) = span(&boxes[i]);
            match out.last_mut() {
                Some(group) if from < end - 3.0 => group.push(i),
                _ => out.push(vec![i]),
            }
            end = end.max(to);
        }
        out
    }
    fn part(boxes: &[Rect], set: Vec<usize>, out: &mut Vec<usize>) {
        if set.len() < 2 {
            out.extend(set);
            return;
        }
        for span in [(|r: &Rect| (r.top, r.bottom)) as fn(&Rect) -> (f64, f64), |r: &Rect| (r.left, r.right)] {
            let groups = cut(boxes, set.clone(), span);
            if groups.len() > 1 {
                for g in groups {
                    part(boxes, g, out);
                }
                return;
            }
        }
        let mut set = set;
        set.sort_by(|a, b| boxes[*a].top.total_cmp(&boxes[*b].top).then(boxes[*a].left.total_cmp(&boxes[*b].left)));
        out.extend(set);
    }
    let mut out = Vec::with_capacity(boxes.len());
    part(boxes, (0..boxes.len()).collect(), &mut out);
    out
}

// ------------------------------------------------------------------ the document

/// What a page item brings: a story, or a picture's alt text.
pub(crate) enum Content<'a> {
    Story(&'a str),
    Alt(&'a str),
}

struct Doc {
    spreads: Vec<Element>,
    stories: HashMap<String, Element>,
    paragraphs: HashMap<String, Look>,
    characters: HashMap<String, Look>,
    unprinted_layers: HashSet<String>,
    /// The web and mail addresses by the Self of the link's source.
    links: HashMap<String, String>,
    first_note: usize,
    page_size: (f64, f64),
    /// The numbers given to the endnotes so far, by the Self of their text's range: in the order they are met, as the
    /// endnotes themselves come at the end.
    endnotes: RefCell<HashMap<String, usize>>,
    /// The lists that count on from story to story, and the last numbers.
    running: HashSet<String>,
    counts: RefCell<Counts>,
}

pub(crate) struct Placed<'a> {
    pub content: Content<'a>,
    pub bounds: Rect,
}

impl Doc {
    fn load(parts: &[Part], map: &Element) -> Result<Doc, String> {
        // The parts the design map names, by the element that names them.
        let named = |kind: &str| -> Result<Vec<Element>, String> {
            let mut out = Vec::new();
            for e in map.elements(kind) {
                out.extend(docx::xml_part(parts, at(e, "src"))?);
            }
            Ok(out)
        };
        let styles = named("idPkg:Styles")?;
        let mut paragraphs = HashMap::new();
        let mut characters = HashMap::new();
        for s in &styles {
            paragraphs.extend(looks(s, "ParagraphStyle"));
            characters.extend(looks(s, "CharacterStyle"));
        }
        let mut stories = HashMap::new();
        for part in named("idPkg:Story")? {
            for s in part.element_children().filter(|e| e.name == "Story") {
                stories.insert(at(s, "Self").to_string(), s.clone());
            }
        }
        let mut spreads = Vec::new();
        for part in named("idPkg:Spread")? {
            spreads.extend(part.element_children().filter(|e| e.name == "Spread").cloned());
        }
        if spreads.is_empty() {
            return Err("it has no pages".into());
        }
        let unprinted_layers = map.elements("Layer").filter(|l| at(l, "Visible") == "false" || at(l, "Printable") == "false").map(|l| at(l, "Self").to_string()).collect();
        let addresses: HashMap<&str, &str> = map.elements("HyperlinkURLDestination").map(|d| (at(d, "Self"), at(d, "DestinationURL"))).collect();
        let mut links = HashMap::new();
        for link in map.elements("Hyperlink") {
            let to = link.element("Properties").and_then(|p| p.element("Destination")).map(Element::text);
            let to = to.as_deref().or(link.attr("Destination")).unwrap_or("").trim().to_string();
            if let Some(url) = addresses.get(to.as_str()) {
                if ["http:", "https:", "mailto:"].iter().any(|p| url.to_lowercase().starts_with(p)) {
                    links.insert(at(link, "Source").to_string(), url.to_string());
                }
            }
        }
        let running = map.elements("NumberingList").filter(|l| at(l, "ContinueNumbersAcrossStories") == "true").map(|l| at(l, "Self").to_string()).collect();
        let mut options = Vec::new();
        let mut page_size = (612.0, 792.0);
        for p in named("idPkg:Preferences")?.iter().chain([map]) {
            let mut found = Vec::new();
            p.find_all(&|e| e.name == "FootnoteOption", &mut found);
            options.extend(found.first().and_then(|o| number(o, "StartAt")));
            let size = |d: &Element| Some((at(d, "PageWidth").parse().ok()?, at(d, "PageHeight").parse().ok()?));
            page_size = p.element("DocumentPreference").and_then(size).unwrap_or(page_size);
        }
        Ok(Doc { spreads, stories, paragraphs, characters, unprinted_layers, links, first_note: options.first().copied().unwrap_or(1), page_size, endnotes: RefCell::default(), running, counts: RefCell::default() })
    }

    /// Whether an item prints.
    fn shown(&self, item: &Element) -> bool {
        at(item, "Visible") != "false" && at(item, "Nonprinting") != "true" && !self.unprinted_layers.contains(at(item, "ItemLayer"))
    }

    /// The page items inside `parent`, groups opened.
    fn items<'a>(&'a self, parent: &'a Element, m: Matrix, depth: usize, out: &mut Vec<Placed<'a>>) {
        if depth > DEPTH {
            return;
        }
        for item in parent.element_children() {
            if !matches!(item.name.as_str(), "TextFrame" | "Rectangle" | "Oval" | "Polygon" | "GraphicLine" | "Group" | "Button" | "MultiStateObject" | "EndnoteTextFrame")
                || !self.shown(item)
            {
                continue;
            }
            let here = Matrix::of(item).then(m);
            let alt = alt_text(item);
            if matches!(item.name.as_str(), "Group" | "Button" | "MultiStateObject") {
                let before = out.len();
                // A multi-state object shows its first state.
                let inside = if item.name == "MultiStateObject" { item.element("State").unwrap_or(item) } else { item };
                self.items(inside, here, depth + 1, out);
                // A group's own alt text stands for the drawing it holds, unless the group holds text.
                let text = out[before..].iter().any(|p| matches!(p.content, Content::Story(_)));
                if let (Some(alt), false) = (alt, text) {
                    if let Some(bounds) = group_box(item, here, 0) {
                        out.truncate(before);
                        out.push(Placed { content: Content::Alt(alt), bounds });
                    }
                }
                continue;
            }
            // An item whose path is not given is at its own origin.
            let (x, y) = here.point(0.0, 0.0);
            let bounds = item_box(item, here).unwrap_or(Rect { left: x, top: y, right: x, bottom: y });
            for story in item_stories(item) {
                out.push(Placed { content: Content::Story(story), bounds });
            }
            if let Some(alt) = alt {
                out.push(Placed { content: Content::Alt(alt), bounds });
            }
        }
    }

    fn write(&self, out: &mut String) {
        // Each page's items.
        let mut pages: Vec<(&str, Vec<Placed>)> = Vec::new();
        for spread in &self.spreads {
            let mut here: Vec<(Rect, &str, Vec<Placed>)> = Vec::new();
            let binding = number(spread, "BindingLocation").unwrap_or(0);
            for (k, page) in spread.elements("Page").enumerate() {
                // GeometricBounds: top left bottom right.
                let b: Vec<f64> = at(page, "GeometricBounds").split_whitespace().filter_map(|v| v.parse().ok()).collect();
                let m = Matrix::of(page);
                let bounds = if let [top, left, bottom, right] = b[..] {
                    Rect::around([m.point(left, top), m.point(right, bottom)].into_iter())
                } else {
                    // InDesign CS4 gives a page no bounds: the pages lie side by side in the document's page size,
                    // the binding at 0 and the middle of the page height at 0.
                    let (w, h) = self.page_size;
                    let left = (k as f64 - binding as f64) * w;
                    Some(Rect { left, top: -h / 2.0, right: left + w, bottom: h / 2.0 })
                };
                here.extend(bounds.map(|r| (r, at(page, "Name"), Vec::new())));
            }
            here.sort_by(|a, b| a.0.left.total_cmp(&b.0.left));
            let mut items = Vec::new();
            self.items(spread, Matrix::SAME, 0, &mut items);
            for item in items {
                let on = here.iter().enumerate().filter_map(|(k, p)| Some((k, p.0.shares(&item.bounds)?)));
                // The first of the pages it lies on most.
                let best = on.reduce(|a, b| if b.1 > a.1 { b } else { a });
                if let Some((k, _)) = best {
                    here[k].2.push(item);
                }
            }
            pages.extend(here.into_iter().map(|(_, name, items)| (name, items)));
        }
        in_order(&pages, out, |id, text| {
            if let Some(story) = self.stories.get(id) {
                self.story(story, 0, text);
            }
        });
    }

    /// The number of the endnote whose text is in the range `id`.
    fn endnote(&self, id: &str) -> usize {
        let mut given = self.endnotes.borrow_mut();
        let next = given.len() + 1;
        *given.entry(id.to_string()).or_insert(next)
    }

    fn story(&self, story: &Element, depth: usize, out: &mut String) {
        let mut notes = self.first_note;
        Flow { doc: self, depth, notes: &mut notes }.blocks(story, out);
    }
}

/// The items of the pages (each with its number) written in reading order, a story whole at its first frame, by
/// `story`. A page's number stands before its first text, unless a story of an earlier page runs on to it.
pub(crate) fn in_order(pages: &[(&str, Vec<Placed>)], out: &mut String, mut story: impl FnMut(&str, &mut String)) {
    // The last page each story reaches.
    let mut reach: HashMap<&str, usize> = HashMap::new();
    for (n, (_, items)) in pages.iter().enumerate() {
        for i in items {
            if let Content::Story(id) = i.content {
                reach.insert(id, n);
            }
        }
    }
    let mut written: HashSet<&str> = HashSet::new();
    // One past the last page the stories written so far reach.
    let mut covered = 0;
    for (n, (name, items)) in pages.iter().enumerate() {
        let boxes: Vec<Rect> = items.iter().map(|i| i.bounds).collect();
        let mut marked = false;
        for i in order(&boxes) {
            let mut text = String::new();
            match items[i].content {
                Content::Story(id) => {
                    if !written.insert(id) {
                        continue;
                    }
                    story(id, &mut text);
                }
                Content::Alt(alt) => {
                    let _ = writeln!(text, "<p>{}</p>", escape(alt));
                }
            }
            if text.is_empty() {
                continue;
            }
            if !marked && n >= covered {
                if let Some(number) = crate::epub::page_label_element(name) {
                    out.push_str(&number);
                    out.push('\n');
                }
            }
            marked = true;
            out.push_str(&text);
            if let Content::Story(id) = items[i].content {
                covered = covered.max(reach.get(id).map_or(0, |r| r + 1));
            }
        }
    }
}

/// The box around everything in a group.
fn group_box(item: &Element, m: Matrix, depth: usize) -> Option<Rect> {
    if depth > DEPTH {
        return None;
    }
    let mut points = Vec::new();
    for c in item.element_children() {
        let here = Matrix::of(c).then(m);
        if let Some(r) = item_box(c, here).or_else(|| if c.name == "Group" { group_box(c, here, depth + 1) } else { None }) {
            points.extend([(r.left, r.top), (r.right, r.bottom)]);
        }
    }
    Rect::around(points.into_iter())
}

/// The stories an item shows: a text frame's, and those that run on its path.
fn item_stories(item: &Element) -> impl Iterator<Item = &str> {
    let paths = item.elements("TextPath").filter_map(|t| t.attr("ParentStory"));
    item.attr("ParentStory").into_iter().chain(paths)
}

/// The alt text written for an item, unless it is marked as decoration (an artifact).
fn alt_text(item: &Element) -> Option<&str> {
    let inside = item.element_children().filter(|c| c.element("ObjectExportOption").is_some());
    for e in std::iter::once(item).chain(inside) {
        if let Some(o) = e.element("ObjectExportOption") {
            if at(o, "ApplyTagType") == "TagArtifact" {
                return None;
            }
            let alt = at(o, "CustomAltText").trim();
            if at(o, "AltTextSourceType") == "SourceCustom" && !alt.is_empty() && !alt.starts_with("$ID/") {
                return Some(alt);
            }
        }
    }
    None
}

// ------------------------------------------------------------------ a story's text

/// A paragraph being put together.
#[derive(Default)]
pub(crate) struct Para {
    pub look: Look,
    text: String,
    /// What follows it: its footnotes, and the frames and pictures anchored in it.
    pub after: String,
    /// Something was put in it: its look is set.
    started: bool,
    /// Only an endnote's number is in it yet: the separator after the note's own number is not needed.
    numbered: bool,
}

struct Flow<'a> {
    doc: &'a Doc,
    depth: usize,
    /// The number of the story's next footnote.
    notes: &'a mut usize,
}

/// The look and place of a stretch of text.
#[derive(Clone, Copy)]
pub(crate) struct Run<'a> {
    /// The text's own look.
    pub own: &'a Look,
    /// Its paragraph range's look, which the next paragraph of the range takes.
    pub look: &'a Look,
    /// Its paragraph style's look.
    pub base: &'a Look,
    /// "sup", "sub" or "".
    pub position: &'static str,
    /// The address of the link it is in, or "".
    pub link: &'a str,
}

/// The lists of a story.
#[derive(Default)]
pub(crate) struct Lists {
    /// The levels open in the output: each its element.
    pub open: Vec<&'static str>,
    pub counts: Counts,
}

/// The last numbers of each list by its name, and how each level writes its number.
pub(crate) type Counts = HashMap<String, Count>;

#[derive(Default, Clone)]
pub(crate) struct Count {
    pub levels: [Option<(i64, Kind)>; 9],
    /// How each level writes its number, where a level below writes it too, and the level of the last item.
    pub forms: [String; 9],
    before: Option<usize>,
    kind: Option<Kind>,
    /// The last paragraph was one of its items.
    last: bool,
}

/// The number of the next paragraph of its look, as it is written.
fn next_number(look: &Look, level: usize, counts: &mut Counts) -> String {
    let n = &look.numbers;
    let name = n.list.clone().unwrap_or_default();
    for (_, c) in counts.iter_mut().filter(|(k, _)| **k != name) {
        c.last = false;
    }
    let count = counts.entry(name).or_default();
    let at = level.clamp(1, 9) - 1;
    let goes_on = n.goes_on.unwrap_or(true) && (count.last || !n.side_by_side.unwrap_or(false));
    let start = n.start.unwrap_or(1);
    if n.after_above == Some(true) {
        let kind = n.kind.unwrap_or(Kind::Decimal);
        let form = n.form.clone().unwrap_or_else(|| "^#".into());
        let local = n.list.as_deref() == Some(LOCAL);
        if local {
            for k in 0..at {
                if count.levels[k].is_none() {
                    (count.levels[k], count.forms[k]) = (Some((0, kind)), form.clone());
                }
            }
        }
        let another = count.kind.replace(kind) != Some(kind);
        let again = match count.before.replace(at) {
            None => true,
            Some(before) if local => !count.last || before < at || another,
            Some(_) if n.side_by_side == Some(true) => !count.last,
            Some(before) => n.under == Some(true) && at > before,
        };
        let value = count.levels[at].filter(|_| !again).map_or(start, |(v, _)| v.saturating_add(1));
        count.levels[at] = Some((value, kind));
        count.forms[at] = form;
        count.last = true;
        let written = count.levels.iter().zip(&count.forms).take(at + 1).filter_map(|(l, form)| {
            let (v, k) = (*l)?;
            let number = if k == Kind::None { String::new() } else { k.number(v) };
            Some(form.replace("^#", &number).replace("^^", "^"))
        });
        return written.collect::<String>().trim().to_string();
    }
    let value = count.levels[at].filter(|_| goes_on).map_or(start, |(v, _)| v.saturating_add(1));
    let kind = n.kind.unwrap_or(Kind::Decimal);
    count.levels[at] = Some((value, kind));
    count.last = true;
    if n.under.unwrap_or(true) {
        count.levels[at + 1..].fill(None);
    }
    let mut out = String::new();
    let mut form = n.form.as_deref().unwrap_or("^#.^t").chars();
    while let Some(c) = form.next() {
        if c != '^' {
            out.push(c);
            continue;
        }
        match form.next() {
            Some('#') => out.push_str(&kind.number(value)),
            Some(d @ '1'..='9') => {
                if let Some((v, k)) = count.levels[d as usize - '1' as usize] {
                    out.push_str(&k.number(v));
                }
            }
            Some('_') => out.push('\u{2014}'),
            Some('=') => out.push('\u{2013}'),
            Some('~' | '-') => out.push('-'),
            Some('^') => out.push('^'),
            Some('t' | 's' | 'm' | '>' | '<' | '|' | 'S' | 'f' | '%' | '/') => out.push(' '),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Flow<'_> {
    /// The paragraphs, lists and tables of `parent` (a story, a cell or a footnote).
    fn blocks(&mut self, parent: &Element, out: &mut String) {
        let mut para = Para::default();
        let mut lists = Lists { counts: self.doc.counts.take(), ..Default::default() };
        lists.counts.retain(|name, _| self.doc.running.contains(name));
        self.ranges(parent, &mut para, &mut lists, out);
        end(&mut para, &mut lists, out);
        close(&mut lists, 0, out);
        self.doc.counts.replace(lists.counts);
    }

    /// The paragraph ranges of `parent`; text ranges that are in none (an endnote's) take no paragraph style.
    fn ranges(&mut self, parent: &Element, para: &mut Para, lists: &mut Lists, out: &mut String) {
        for e in parent.element_children() {
            match e.name.as_str() {
                "ParagraphStyleRange" => self.range(e, para, lists, out),
                // XML structure around the text.
                "XMLElement" => self.ranges(e, para, lists, out),
                _ => {}
            }
        }
    }

    fn range(&mut self, e: &Element, para: &mut Para, lists: &mut Lists, out: &mut String) {
        let base = self.doc.paragraphs.get(at(e, "AppliedParagraphStyle")).cloned().unwrap_or_default();
        let look = Look::of(e).over(&base);
        // A paragraph takes the look of the range it starts in.
        if !para.started {
            para.look = look.clone();
        }
        self.run(e, &Run { own: &base, look: &look, base: &base, position: "", link: "" }, para, lists, out);
    }

    /// The text inside a paragraph range, a character range, a link or an XML element.
    fn run(&mut self, parent: &Element, run: &Run, para: &mut Para, lists: &mut Lists, out: &mut String) {
        for e in parent.element_children() {
            match e.name.as_str() {
                "ParagraphStyleRange" => self.range(e, para, lists, out),
                "CharacterStyleRange" => {
                    let style = self.doc.characters.get(at(e, "AppliedCharacterStyle")).cloned().unwrap_or_default();
                    let own = Look::of(e).over(&style).over(run.base);
                    let position = match at(e, "Position") {
                        "Superscript" | "OTSuperscript" => "sup",
                        "Subscript" | "OTSubscript" => "sub",
                        _ => "",
                    };
                    self.run(e, &Run { own: &own, position, ..*run }, para, lists, out);
                }
                "HyperlinkTextSource" | "CrossReferenceSource" => {
                    let doc = self.doc;
                    let link = doc.links.get(at(e, "Self")).map_or(run.link, String::as_str);
                    self.run(e, &Run { link, ..*run }, para, lists, out);
                }
                "XMLElement" => self.run(e, run, para, lists, out),
                "Change" if at(e, "ChangeType") != "DeletedText" => self.run(e, run, para, lists, out),
                "Content" => put(&e.text(), run, para, lists, out),
                "TextVariableInstance" => put(at(e, "ResultText"), run, para, lists, out),
                "Br" => {
                    end(para, lists, out);
                    para.look = run.look.clone();
                }
                "Footnote" => {
                    let n = *self.notes;
                    *self.notes += 1;
                    para.started = true;
                    let _ = write!(para.text, "<sup>{n}</sup>");
                    let mut note = String::new();
                    if self.depth < DEPTH {
                        Flow { doc: self.doc, depth: self.depth + 1, notes: self.notes }.blocks(e, &mut note);
                    }
                    para.after.push_str(&numbered(&note, n));
                }
                "Endnote" => {
                    para.started = true;
                    let _ = write!(para.text, "<sup>{}</sup>", self.doc.endnote(at(e, "EndnoteTextRange")));
                }
                // The text of an endnote, in the endnotes' own story.
                "EndnoteRange" => {
                    para.started = true;
                    para.numbered = true;
                    let _ = write!(para.text, "{} ", self.doc.endnote(at(e, "Self")));
                    self.run(e, run, para, lists, out);
                }
                "Table" => {
                    // The text before the table is a paragraph of its own.
                    end(para, lists, out);
                    para.look = run.look.clone();
                    close(lists, 0, out);
                    self.table(e, out);
                }
                "TextFrame" | "Rectangle" | "Oval" | "Polygon" | "GraphicLine" | "Group" | "Button" | "MultiStateObject" => self.anchored(e, para),
                _ => {}
            }
        }
    }

    /// A frame, picture or group anchored in the text: after the paragraph.
    fn anchored(&mut self, item: &Element, para: &mut Para) {
        if self.depth >= DEPTH || !self.doc.shown(item) {
            return;
        }
        para.started = true;
        let mut text = false;
        for id in item_stories(item) {
            if let Some(story) = self.doc.stories.get(id) {
                self.doc.story(story, self.depth + 1, &mut para.after);
                text = true;
            }
        }
        let before = para.after.len();
        for child in item.element_children().filter(|c| matches!(c.name.as_str(), "TextFrame" | "Rectangle" | "Oval" | "Polygon" | "Group")) {
            self.depth += 1;
            self.anchored(child, para);
            self.depth -= 1;
        }
        if let (Some(alt), false) = (alt_text(item), text || para.after.len() > before) {
            let _ = writeln!(para.after, "<p>{}</p>", escape(alt));
        }
    }

    fn table(&mut self, table: &Element, out: &mut String) {
        if self.depth >= DEPTH {
            return;
        }
        // A cell's Name is "column:row".
        let mut cells: HashMap<(usize, usize), String> = HashMap::new();
        let (mut rows, mut columns) = (0, 0);
        for cell in table.elements("Cell") {
            let Some((c, r)) = at(cell, "Name").split_once(':') else { continue };
            let (Ok(c), Ok(r)) = (c.parse::<usize>(), r.parse::<usize>()) else { continue };
            // More than a table can have: a damaged file.
            if c > 500 || r > 20_000 {
                continue;
            }
            let mut inner = String::new();
            Flow { doc: self.doc, depth: self.depth + 1, notes: self.notes }.blocks(cell, &mut inner);
            rows = rows.max(r + number(cell, "RowSpan").unwrap_or(1).clamp(1, 1000));
            columns = columns.max(c + number(cell, "ColumnSpan").unwrap_or(1).clamp(1, 200));
            cells.insert((r, c), flat(&inner));
        }
        if cells.values().all(|t| t.is_empty()) {
            return;
        }
        let headers = number(table, "HeaderRowCount").unwrap_or(0);
        out.push_str("<table>\n");
        for r in 0..rows {
            let tag = if r < headers { "th" } else { "td" };
            out.push_str("<tr>");
            for c in 0..columns {
                let _ = write!(out, "<{tag}>{}</{tag}>", cells.get(&(r, c)).map_or("", String::as_str));
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>\n");
    }
}

/// Text put into the paragraph, with its emphasis where it differs from the paragraph style's.
pub(crate) fn put(text: &str, run: &Run, para: &mut Para, lists: &mut Lists, out: &mut String) {
    let on = |own: Option<bool>, base: Option<bool>| own == Some(true) && base != Some(true);
    let mut tags: Vec<&str> = Vec::new();
    if on(run.own.bold, run.base.bold) {
        tags.push("b");
    }
    if on(run.own.italic, run.base.italic) {
        tags.push("i");
    }
    // A link is underlined as a link.
    if on(run.own.underline, run.base.underline) && run.link.is_empty() {
        tags.push("u");
    }
    if !run.position.is_empty() {
        tags.push(run.position);
    }
    for (k, piece) in text.split('\u{2029}').enumerate() {
        if k > 0 {
            end(para, lists, out);
            para.look = run.look.clone();
        }
        let mut piece = escape(piece);
        if para.numbered {
            piece = piece.trim_start().to_string();
        }
        if piece.is_empty() {
            continue;
        }
        para.started = true;
        para.numbered = false;
        if piece.trim().is_empty() {
            para.text.push_str(&piece);
            continue;
        }
        if !run.link.is_empty() {
            let _ = write!(para.text, "<a href=\"{}\">", escape(run.link));
        }
        for t in &tags {
            let _ = write!(para.text, "<{t}>");
        }
        para.text.push_str(&piece);
        for t in tags.iter().rev() {
            let _ = write!(para.text, "</{t}>");
        }
        if !run.link.is_empty() {
            para.text.push_str("</a>");
        }
    }
}

/// The paragraph written, with what follows it, and a new one begun.
pub(crate) fn end(para: &mut Para, lists: &mut Lists, out: &mut String) {
    let done = std::mem::take(para);
    let text = trimmed(&done.text);
    if !text.is_empty() {
        // Neighbouring runs of the same emphasis read as one.
        let text = joined(text);
        match done.look.list {
            Some(list) if !list.is_empty() => {
                let level = done.look.level.unwrap_or(1).clamp(1, 9);
                let number = (list == "ol").then(|| next_number(&done.look, level, &mut lists.counts));
                if number.is_none() {
                    lists.counts.values_mut().for_each(|c| c.last = false);
                }
                open(lists, level, list, number.as_deref(), out);
                out.push_str(&text);
            }
            _ => {
                close(lists, 0, out);
                lists.counts.values_mut().for_each(|c| c.last = false);
                let tag = done.look.tag.unwrap_or("p");
                if tag == "blockquote" {
                    let _ = writeln!(out, "<blockquote>\n<p>{text}</p>\n</blockquote>");
                } else {
                    let _ = writeln!(out, "<{tag}>{text}</{tag}>");
                }
            }
        }
    }
    if !done.after.is_empty() {
        close(lists, 0, out);
        out.push_str(&done.after);
    }
}

/// Opens and closes lists so that the next item is at `level` in a `list`, and begins the item, with its number.
fn open(lists: &mut Lists, level: usize, list: &'static str, number: Option<&str>, out: &mut String) {
    let item = number.map_or("<li>".to_string(), crate::web_page::item_tag);
    // A level is not skipped: a deeper item opens one list only.
    let level = level.min(lists.open.len() + 1);
    close(lists, level, out);
    if lists.open.len() == level {
        if lists.open[level - 1] == list {
            let _ = write!(out, "</li>\n{item}");
            return;
        }
        close(lists, level - 1, out);
    }
    if !lists.open.is_empty() {
        out.push('\n');
    }
    let _ = write!(out, "<{list}>{item}");
    lists.open.push(list);
}

/// Closes the lists deeper than `level`.
pub(crate) fn close(lists: &mut Lists, level: usize, out: &mut String) {
    while lists.open.len() > level {
        let list = lists.open.pop().unwrap_or("ul");
        let _ = write!(out, "</li></{list}>");
        if lists.open.is_empty() {
            out.push('\n');
        }
    }
}

/// Emphasis closed and opened again at once is one stretch of emphasis.
fn joined(text: &str) -> String {
    let mut text = text.to_string();
    for t in ["sup", "sub", "u", "i", "b"] {
        text = text.replace(&format!("</{t}><{t}>"), "");
    }
    text
}

/// A paragraph's text without the spaces and line breaks at its ends.
fn trimmed(text: &str) -> &str {
    let mut text = text.trim();
    while let Some(t) = text.strip_prefix("<br/>").or_else(|| text.strip_suffix("<br/>")) {
        text = t.trim();
    }
    text
}

/// A note's blocks with its number before the first one's text.
pub(crate) fn numbered(note: &str, n: usize) -> String {
    let note = note.trim_end();
    match note.find('>') {
        Some(k) if note.starts_with("<p>") => format!("<p>{n} {}\n", &note[k + 1..]),
        Some(_) => format!("<p>{n}</p>\n{note}\n"),
        None => format!("<p>{n}</p>\n"),
    }
}

/// A cell's paragraphs as one run of text with line breaks between them.
pub(crate) fn flat(blocks: &str) -> String {
    let mut out = String::new();
    let blocks = blocks.replace('\n', "");
    let mut rest = blocks.as_str();
    let block = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "ul", "ol", "blockquote", "table", "tr", "td", "th"];
    while let Some(k) = rest.find('<') {
        out.push_str(&rest[..k]);
        let end = rest[k..].find('>').map_or(rest.len(), |e| k + e + 1);
        let tag = &rest[k..end];
        let name = tag.trim_matches(['<', '>', '/']);
        if !block.contains(&name) {
            out.push_str(tag);
        } else if !out.is_empty() && !out.ends_with("<br/>") {
            out.push_str("<br/>");
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    while let Some(s) = out.strip_suffix("<br/>") {
        out.truncate(s.len());
    }
    out
}

/// Text for HTML: InDesign's own characters given as what they stand for, or left out.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Forced line break.
            '\u{2028}' => out.push_str("<br/>"),
            // Discretionary hyphen, zero width marks, the anchors of objects.
            '\u{AD}' | '\u{200B}' | '\u{200C}' | '\u{FEFF}' | '\u{FFFC}' => {}
            '\t' | '\n' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PKG: &str = "xmlns:idPkg=\"http://ns.adobe.com/AdobeInDesign/idml/1.0/packaging\"";

    /// A package of the design map's and the spread's content, the styles and the stories (id, content).
    fn package(map: &str, spread: &str, styles: &str, stories: &[(&str, &str)]) -> Vec<u8> {
        let mut files = vec![
            ("mimetype".to_string(), "application/vnd.adobe.indesign-idml-package".to_string()),
            ("Resources/Styles.xml".into(), format!("<idPkg:Styles {PKG}>{styles}</idPkg:Styles>")),
            ("Spreads/Spread_s.xml".into(), format!("<idPkg:Spread {PKG}><Spread Self=\"s\">{spread}</Spread></idPkg:Spread>")),
        ];
        let mut list = String::new();
        for (id, content) in stories {
            let _ = write!(list, "<idPkg:Story src=\"Stories/Story_{id}.xml\"/>");
            files.push((format!("Stories/Story_{id}.xml"), format!("<idPkg:Story {PKG}><Story Self=\"{id}\">{content}</Story></idPkg:Story>")));
        }
        files.push((
            "designmap.xml".into(),
            format!("<Document {PKG}><idPkg:Styles src=\"Resources/Styles.xml\"/>{map}<idPkg:Spread src=\"Spreads/Spread_s.xml\"/>{list}</Document>"),
        ));
        let entries: Vec<(&str, &[u8])> = files.iter().map(|(n, c)| (n.as_str(), c.as_bytes())).collect();
        docx::stored_zip(&entries)
    }

    /// A 600 by 800 page whose left edge is at `x`.
    fn page(name: &str, x: i32) -> String {
        format!("<Page Self=\"p{name}\" Name=\"{name}\" GeometricBounds=\"0 0 800 600\" ItemTransform=\"1 0 0 1 {x} 0\"/>")
    }

    /// The path of a box: left, top, right, bottom.
    fn path([l, t, r, b]: [i32; 4]) -> String {
        format!(
            "<Properties><PathGeometry><GeometryPathType><PathPointArray><PathPointType Anchor=\"{l} {t}\"/><PathPointType Anchor=\"{r} {b}\"/>\
             </PathPointArray></GeometryPathType></PathGeometry></Properties>"
        )
    }

    fn frame(story: &str, bounds: [i32; 4], more: &str) -> String {
        format!("<TextFrame Self=\"f{story}{}\" ParentStory=\"{story}\" {more}>{}</TextFrame>", bounds[0], path(bounds))
    }

    fn para(style: &str, runs: &str) -> String {
        format!("<ParagraphStyleRange AppliedParagraphStyle=\"ParagraphStyle/{style}\">{runs}</ParagraphStyleRange>")
    }

    fn text(t: &str) -> String {
        format!("<CharacterStyleRange><Content>{t}</Content></CharacterStyleRange>")
    }

    fn body(bytes: &[u8]) -> String {
        assert!(is_idml(bytes));
        let html = read(bytes).expect("read");
        html.trim_start_matches("<html><body>\n").trim_end_matches("</body></html>\n").to_string()
    }

    /// The items of a page come in rows, then columns; what does not print is left out; a story threaded over two
    /// pages comes whole, and the page it runs on to gets no number of its own.
    #[test]
    fn the_pages_read_in_order() {
        let one = |t: &str| para("B", &text(t));
        let stories = [("right", one("Right")), ("left", one("Left")), ("head", one("Head")), ("low", one("Low")), ("off", one("Off")), ("side", one("Side")), ("hidden", one("Hidden")), ("last", one("Last"))];
        let stories: Vec<(&str, &str)> = stories.iter().map(|(a, b)| (*a, b.as_str())).collect();
        let spread = [
            page("8", -600),
            page("9", 0),
            page("x", 600),
            page("xi", 1200),
            frame("right", [-280, 100, -20, 600], ""),
            frame("left", [-580, 110, -300, 610], ""),
            frame("head", [-580, 20, -20, 90], ""),
            frame("low", [-580, 700, -20, 780], ""),
            frame("low", [20, 20, 280, 780], ""),
            frame("side", [300, 20, 580, 780], ""),
            frame("off", [-900, 0, -700, 100], ""),
            frame("hidden", [620, 20, 900, 80], "Visible=\"false\""),
            frame("hidden", [620, 20, 900, 80], "ItemLayer=\"notes\""),
            frame("last", [1220, 20, 1400, 80], ""),
        ]
        .concat();
        let got = body(&package("<Layer Self=\"notes\" Printable=\"false\"/>", &spread, "", &stories));
        assert_eq!(
            got,
            "<bc:pageNumStart>8</bc:pageNumStart>\n<p>Head</p>\n<p>Left</p>\n<p>Right</p>\n<p>Low</p>\n<p>Side</p>\n\
             <bc:pageNumLRStart>11</bc:pageNumLRStart>\n<p>Last</p>\n"
        );
    }

    /// Styles by name and by export tag, emphasis only where it differs from the paragraph style, lists by level, a
    /// link, footnotes after their paragraph, a deletion, a note and an endnote.
    #[test]
    fn the_text_of_a_story() {
        let styles = "<RootParagraphStyleGroup>\
            <ParagraphStyle Self=\"ParagraphStyle/H\" Name=\"Text%3aHeading 2\" FontStyle=\"Bold\"/>\
            <ParagraphStyle Self=\"ParagraphStyle/HS\" Name=\"Small\"><Properties><BasedOn type=\"object\">ParagraphStyle/H</BasedOn></Properties></ParagraphStyle>\
            <ParagraphStyle Self=\"ParagraphStyle/T\" Name=\"Opening\"><StyleExportTagMap ExportType=\"EPUB\" ExportTag=\"h1\"/></ParagraphStyle>\
            <ParagraphStyle Self=\"ParagraphStyle/L\" Name=\"Points\" BulletsAndNumberingListType=\"BulletList\"/>\
            <ParagraphStyle Self=\"ParagraphStyle/Q\" Name=\"Pull Quote\"/>\
            <ParagraphStyle Self=\"ParagraphStyle/B\" Name=\"Body\"/></RootParagraphStyleGroup>\
            <RootCharacterStyleGroup><CharacterStyle Self=\"CharacterStyle/E\" Name=\"Stress\" FontStyle=\"Semibold Italic\"/></RootCharacterStyleGroup>";
        let map = "<Hyperlink Self=\"h\" Source=\"src\"><Properties><Destination type=\"object\">url</Destination></Properties></Hyperlink>\
            <HyperlinkURLDestination Self=\"url\" DestinationURL=\"https://example.org/\"/>";
        let story = [
            para("T", &text("Birds &amp; bees<Br/>".trim_end_matches("<Br/>")).replace("</Content>", "</Content><Br/>")),
            para("H", "<CharacterStyleRange FontStyle=\"Bold\"><Content>Nests</Content><Br/></CharacterStyleRange>"),
            para("HS", "<CharacterStyleRange><Content>Small</Content><Br/></CharacterStyleRange>"),
            para(
                "B",
                "<CharacterStyleRange><Content>Look </Content></CharacterStyleRange>\
                 <CharacterStyleRange AppliedCharacterStyle=\"CharacterStyle/E\"><Content>up</Content></CharacterStyleRange>\
                 <CharacterStyleRange Position=\"Superscript\"><Footnote><ParagraphStyleRange AppliedParagraphStyle=\"ParagraphStyle/B\">\
                 <CharacterStyleRange><Content><?ACE 4?>\t<!-- -->Not at the sun.</Content></CharacterStyleRange></ParagraphStyleRange></Footnote></CharacterStyleRange>\
                 <HyperlinkTextSource Self=\"src\"><CharacterStyleRange Underline=\"true\"><Content> here</Content></CharacterStyleRange></HyperlinkTextSource>\
                 <Change ChangeType=\"DeletedText\"><CharacterStyleRange><Content>gone</Content></CharacterStyleRange></Change>\
                 <CharacterStyleRange><Note><ParagraphStyleRange><CharacterStyleRange><Content>editor</Content></CharacterStyleRange></ParagraphStyleRange></Note>\
                 <Content>.\u{2028}Then\u{AD} down.</Content><Endnote EndnoteTextRange=\"en\"/><Br/></CharacterStyleRange>",
            ),
            para("L", "<CharacterStyleRange><Content>Wren</Content><Br/></CharacterStyleRange>"),
            para("L", "<CharacterStyleRange><Content>Its egg</Content><Br/></CharacterStyleRange>").replace("AppliedP", "NumberingLevel=\"2\" AppliedP"),
            para("L", "<CharacterStyleRange><Content>Owl</Content><Br/></CharacterStyleRange>"),
            para("Q", "<CharacterStyleRange><Content>\u{a0}Who?\u{2028} \u{2028}</Content><Br/></CharacterStyleRange>"),
            para("B", "<CharacterStyleRange><EndnoteRange Self=\"en\"><Content><?ACE 4?>\tMind the step.</Content></EndnoteRange></CharacterStyleRange>"),
        ]
        .concat();
        let bytes = package(map, &(page("1", 0) + &frame("a", [20, 20, 580, 780], "")), styles, &[("a", &story)]);
        assert_eq!(
            body(&bytes),
            "<bc:pageNumStart>1</bc:pageNumStart>\n<h1>Birds &amp; bees</h1>\n<h2>Nests</h2>\n<h2>Small</h2>\n\
             <p>Look <b><i>up</i></b><sup>1</sup><a href=\"https://example.org/\"> here</a>.<br/>Then down.<sup>1</sup></p>\n\
             <p>1 Not at the sun.</p>\n<ul><li>Wren\n<ul><li>Its egg</li></ul></li>\n<li>Owl</li></ul>\n\
             <blockquote>\n<p>Who?</p>\n</blockquote>\n<p>1 Mind the step.</p>\n"
        );
    }

    /// Numbers of two levels, across other text, begun again, and in a list that runs from story to story.
    #[test]
    fn numbered_paragraphs() {
        let list = |l: &str| format!("<AppliedNumberingList type=\"object\">NumberingList/{l}</AppliedNumberingList>");
        let style = |name: &str, more: &str, inside: &str| {
            format!("<ParagraphStyle Self=\"ParagraphStyle/{name}\" Name=\"{name}\" BulletsAndNumberingListType=\"NumberedList\" {more}><Properties>{inside}</Properties></ParagraphStyle>")
        };
        let styles = style("N", "NumberingExpression=\"^#.^t\"", &list("own"))
            + &style("S", "NumberingLevel=\"2\" NumberingExpression=\"^1.^#)^t\"", &format!("<NumberingFormat type=\"string\">a, b, c, d...</NumberingFormat>{}", list("own")))
            + &style("F", "NumberingExpression=\"Figure ^#:^t\" NumberingStartAt=\"5\"", &list("run"))
            + "<ParagraphStyle Self=\"ParagraphStyle/B\" Name=\"Body\"/>";
        let map = "<NumberingList Self=\"NumberingList/own\" ContinueNumbersAcrossStories=\"false\"/><NumberingList Self=\"NumberingList/run\" ContinueNumbersAcrossStories=\"true\"/>";
        let p = |s: &str, t: &str| para(s, &format!("<CharacterStyleRange><Content>{t}</Content><Br/></CharacterStyleRange>"));
        let one = [p("N", "a"), p("S", "b"), p("S", "c"), p("N", "d"), p("S", "e"), p("B", "text"), p("N", "f"), p("N", "g").replace("AppliedP", "NumberingContinue=\"false\" NumberingStartAt=\"7\" AppliedP"), p("F", "h")].concat();
        let two = [p("N", "i"), p("F", "j")].concat();
        let spread = [page("1", 0), frame("a", [20, 20, 580, 380], ""), frame("b", [20, 420, 580, 780], "")].concat();
        let html = body(&package(map, &spread, &styles, &[("a", &one), ("b", &two)]));
        let numbers: Vec<String> = html.split("bc:number=\"").skip(1).map(|p| p.replace("\">", " ").split('<').next().unwrap_or("").trim().to_string()).collect();
        assert_eq!(numbers, ["1. a", "1.a) b", "1.b) c", "2. d", "2.a) e", "3. f", "7. g", "Figure 5: h", "1. i", "Figure 6: j"]);
    }

    /// A table splits its paragraph, a cell under a merge is empty, an anchored frame and a picture's alt text follow
    /// the paragraph; a picture on the page comes in as its alt text, one marked as an artifact not at all.
    #[test]
    fn tables_and_pictures() {
        let cell = |name: &str, span: &str, t: &str| format!("<Cell Name=\"{name}\" {span}>{}</Cell>", para("B", &text(t)));
        let alt = |t: &str, tag: &str| format!("<ObjectExportOption AltTextSourceType=\"SourceCustom\" CustomAltText=\"{t}\" ApplyTagType=\"{tag}\"/>");
        let table = ["<Table HeaderRowCount=\"1\">", &cell("0:0", "ColumnSpan=\"2\"", "Exits"), &cell("0:1", "", "1"), &cell("1:1", "", "North"), "</Table>"].concat();
        let anchored = format!("<Rectangle>{}</Rectangle><TextFrame ParentStory=\"note\"/>", alt("A door", "TagFromStructure"));
        let story = para("B", &format!("<CharacterStyleRange><Content>Before</Content>{table}<Content>After</Content>{anchored}</CharacterStyleRange>"));
        let picture = |t: &str, tag: &str, b: [i32; 4]| format!("<Rectangle Self=\"r\">{}{}</Rectangle>", path(b), alt(t, tag));
        let spread = [page("1", 0), picture("A map", "TagFromStructure", [20, 500, 580, 700]), picture("A line", "TagArtifact", [20, 710, 580, 720]), frame("a", [20, 20, 580, 480], "")].concat();
        let bytes = package("", &spread, "", &[("a", &story), ("note", &para("B", &text("Mind")))]);
        assert_eq!(
            body(&bytes),
            "<bc:pageNumStart>1</bc:pageNumStart>\n<p>Before</p>\n<table>\n<tr><th>Exits</th><th></th></tr>\n<tr><td>1</td><td>North</td></tr>\n</table>\n\
             <p>After</p>\n<p>A door</p>\n<p>Mind</p>\n<p>A map</p>\n"
        );
    }

    /// An .indd file converted to IDML and read (NOTICE names the sample); one cut short is refused, not a crash.
    #[cfg(feature = "indesign")]
    #[test]
    fn an_indesign_file_reads() {
        use std::io::Read as _;
        let packed = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.indd.gz")).expect("sample.indd.gz");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(&packed[..]).read_to_end(&mut bytes).expect("unpacked");
        assert!(is_indd(&bytes) && !is_idml(&bytes));
        assert_eq!(crate::filekind::detect("a.indd", &bytes), crate::filekind::FileKind::InDesign);
        let html = read(&bytes).expect("read");
        assert!(html.contains("<bc:pageNumStart>2</bc:pageNumStart>\n<p>ÀÁÂÃÄÅĀĂĄǼ<br/>ÇĆĊČĎĐ<br/>"), "{html}");
        for part in [20, 5000, bytes.len() / 3, bytes.len() - 4096] {
            let _ = read(&bytes[..part]);
        }
        assert!(read(&bytes[..5000]).is_err());
    }

    #[test]
    fn names_that_are_headings() {
        for (name, tag) in [("Title", Some("h1")), ("A%3aH3 Title", Some("h3")), ("Head-2", Some("h2")), ("\u{dc}berschrift 1", Some("h1")), ("Header", None), ("Heading 9", None), ("Body 1", None), ("Harry 2", None), ("Block quotes", Some("blockquote"))] {
            assert_eq!(tag_of_name(name), tag, "{name}");
        }
    }

    #[test]
    fn not_an_indesign_document() {
        assert!(!is_idml(b"PK\x03\x04word/document.xml") && !is_indd(b"PK\x03\x04"));
        assert!(read(b"PK\x03\x04designmap.xml").is_err());
        assert!(read(&package("", "", "", &[])).is_ok());
    }
}
