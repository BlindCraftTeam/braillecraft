//! Scribus documents (.sla, .sla.gz; plan line D22, BrailleCraft's own addition) written as HTML, which goes through
//! the HTML import chain (`Recipe::Scribus`): the stories in the order of their frames on the pages, with the page
//! order, styles and lists of the InDesign reader (`idml`).
//!
//! In the file a paragraph's `para` element, with its style, comes after its text; the last paragraph's is `trail`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Read as _;

use crate::docx::Element;
use crate::web_page::Kind;
use crate::idml::{LOCAL, self, Content, Counts, Lists, Look, Numbers, Para, Placed, Rect, Run};

const GZIP: &[u8] = &[0x1f, 0x8b];

/// How deep objects in objects are followed.
const DEPTH: usize = 16;

/// The file's text, unpacked when it is compressed, as far as `limit` bytes.
fn unpacked(bytes: &[u8], limit: u64) -> Result<Vec<u8>, String> {
    if !bytes.starts_with(GZIP) {
        return Ok(bytes.to_vec());
    }
    let mut out = Vec::new();
    match flate2::read::GzDecoder::new(bytes).take(limit).read_to_end(&mut out) {
        Err(e) if out.is_empty() => Err(crate::tr!("The Scribus document could not be unpacked: {e}.", e)),
        _ => Ok(out),
    }
}

/// Whether the bytes are a Scribus document.
pub fn is_scribus(bytes: &[u8]) -> bool {
    unpacked(&bytes[..bytes.len().min(4096)], 1024).is_ok_and(|head| crate::mathml::first_element(&head).is_some_and(|n| n.starts_with("SCRIBUSUTF8") || n == "SCRIBUS"))
}

/// The document as HTML.
pub fn read(bytes: &[u8]) -> Result<String, String> {
    let bytes = unpacked(bytes, 1 << 30)?;
    let root = crate::docx::read_xml(&String::from_utf8_lossy(&bytes)).map_err(|e| crate::tr!("The Scribus document could not be read: {e}.", e))?;
    let mut version = at(&root, "Version").split('.').map(|v| v.trim().parse::<u32>().unwrap_or(0));
    let before_1_7 = (version.next().unwrap_or(0), version.next().unwrap_or(0)) < (1, 7);
    let doc = Doc::load(root.element("DOCUMENT").unwrap_or(&root), before_1_7);
    let mut out = String::from("<html><body>\n");
    doc.write(&mut out);
    if crate::epub::strip_tags(&out).trim().is_empty() {
        return Err(crate::mark!("The Scribus document has no text.").into());
    }
    out.push_str("</body></html>\n");
    Ok(out)
}

fn at<'a>(e: &'a Element, name: &str) -> &'a str {
    e.attr(name).unwrap_or("")
}

fn number(e: &Element, name: &str) -> Option<f64> {
    e.attr(name)?.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

fn whole(e: &Element, name: &str) -> Option<i64> {
    number(e, name).map(|n| n as i64)
}

fn is_set(e: &Element, name: &str) -> bool {
    matches!(at(e, name), "1" | "true")
}

// ------------------------------------------------------------------ styles

/// The look a style, a paragraph or a stretch of text sets itself, and where its text stands ("sup", "sub").
fn own_look(e: &Element, before_1_7: bool) -> (Look, &'static str) {
    let mut look = Look::default();
    if let Some(font) = e.attr("FONT").or(e.attr("CFONT")) {
        look.face(font);
    }
    let mut position = "";
    if let Some(features) = e.attr("FEATURES") {
        let has = |w: &str| features.split_whitespace().any(|f| f == w);
        if has("underline") || has("underlinewords") {
            look.underline = Some(true);
        } else if has("-underline") || !has("inherit") {
            look.underline = Some(false);
        }
        position = if has("superscript") { "sup" } else if has("subscript") { "sub" } else { "" };
    } else if let Some(bits) = ["EFFECTS", "EFFECT", "CSTYLE"].iter().find_map(|n| whole(e, n)) {
        look.underline = Some(bits & 8 != 0);
        position = if bits & 1 != 0 { "sup" } else if bits & 2 != 0 { "sub" } else { "" };
    }
    look.list = if is_set(e, "Bullet") {
        Some("ul")
    } else if is_set(e, "Numeration") {
        Some("ol")
    } else {
        (e.attr("Bullet").is_some() || e.attr("Numeration").is_some()).then_some("")
    };
    look.level = whole(e, "NumerationLevel").map(|l| l.clamp(0, 8) as usize + 1);
    // "^" would be a sign in the form.
    let around = |name: &str| at(e, name).replace('^', "^^");
    look.numbers = Numbers {
        kind: whole(e, "NumerationFormat").map(|f| match f {
            0 => Kind::Decimal,
            2 => Kind::LowerRoman,
            3 => Kind::UpperRoman,
            // The versions before 1.7 have fewer forms, and one of them, 9, writes nothing there.
            1 if before_1_7 => Kind::Scribus(PERSIAN),
            10 if before_1_7 => Kind::Scribus(HEBREW),
            1 | 4..=8 => Kind::Scribus(f as u8),
            9..=25 if !before_1_7 => Kind::Scribus(f as u8),
            _ => Kind::None,
        }),
        form: (e.attr("NumerationPrefix").is_some() || e.attr("NumerationSuffix").is_some()).then(|| format!("{}^#{}", around("NumerationPrefix"), around("NumerationSuffix"))),
        start: whole(e, "NumerationStart"),
        goes_on: None,
        side_by_side: e.attr("NumerationOther").map(|_| is_set(e, "NumerationOther")),
        under: e.attr("NumerationHigher").map(|_| is_set(e, "NumerationHigher")),
        after_above: Some(true),
        list: e.attr("NumerationName").map(str::to_string),
    };
    (look, position)
}

const HEBREW: u8 = 16;
/// The digits Scribus 1.5 and 1.6 write for its Arabic numbers (no number of a form of its own).
const PERSIAN: u8 = 100;

/// A number of a list in the forms of Scribus 1.7 (NumFormat in its numeration.h), as `getStringFromSequence` writes it.
pub(crate) fn list_number(form: u8, n: usize) -> String {
    let digits = |zero: u32| n.to_string().bytes().filter_map(|d| char::from_u32(zero + u32::from(d - b'0'))).collect();
    match form {
        1 => digits(0x660),
        PERSIAN => digits(0x6F0),
        4 => lettered("abcdefghijklmnopqrstuvwxyz", n),
        5 => lettered("ABCDEFGHIJKLMNOPQRSTUVWXYZ", n),
        6 => lettered("أبتثجحخدذرزسشصضطظعغفقكلمنهوي", n),
        7 => lettered("أبجدهوزحطيكلمنسعفصقرشتثخذضظغ", n),
        8 => "*".repeat(n.min(1000)),
        9 => digits(0x9E6),
        10 => digits(0x1040),
        11 => chinese(n),
        12 => digits(0x966),
        13 => greek(n),
        14 => digits(0xAE6),
        15 => digits(0xA66),
        HEBREW => hebrew(n),
        17 => digits(0xCE6),
        18 => digits(0x17E0),
        19 => digits(0xED0),
        20 => digits(0xD66),
        21 => digits(0xB66),
        22 => digits(0xBE6),
        23 => digits(0xC66),
        24 => digits(0xE50),
        25 => digits(0xF20),
        _ => String::new(),
    }
}

/// Letters by the count Scribus keeps: it takes every alphabet to have 28 letters before the second letter comes, so
/// after z come a and b again, then aa.
fn lettered(alphabet: &str, n: usize) -> String {
    let alphabet: Vec<char> = alphabet.chars().collect();
    let (mut at, mut limit, mut count) = (n.saturating_sub(1), 28, 1);
    while at >= limit {
        at -= limit;
        limit *= alphabet.len();
        count += 1;
    }
    let mut out = Vec::new();
    for _ in 0..count {
        out.push(alphabet[at % alphabet.len()]);
        at /= alphabet.len();
    }
    out.iter().rev().collect()
}

fn hebrew(n: usize) -> String {
    let letter = |i: usize| "אבגדהוזחטיכלמנסעפצקרשת".chars().nth(i).unwrap_or_default();
    let mut out = if n > 999 { hebrew(n / 1000) + "\u{5F3}" } else { String::new() };
    let (mut hundreds, tens, ones) = (n % 1000 / 100, n % 100 / 10, n % 10);
    while hundreds > 4 {
        out.push(letter(21));
        hundreds -= 4;
    }
    if hundreds > 0 {
        out.push(letter(hundreds + 17));
    }
    match n % 100 {
        15 => out.push_str("טו"),
        16 => out.push_str("טז"),
        _ => {
            if tens > 0 {
                out.push(letter(tens + 8));
            }
            if ones > 0 {
                out.push(letter(ones - 1));
            }
        }
    }
    out
}

fn greek(n: usize) -> String {
    let below = |n: usize| {
        let mut out = String::new();
        for (row, digit) in [("ρστυφχψωϡ", n / 100 % 10), ("ικλμνξοπϟ", n / 10 % 10), ("αβγδεϛζηθ", n % 10)] {
            out.extend(digit.checked_sub(1).and_then(|d| row.chars().nth(d)));
        }
        out
    };
    let thousands = if n > 999 { format!("\u{375}{}", below(n / 1000)) } else { String::new() };
    format!("{thousands}{}\u{374}", below(n % 1000))
}

/// Up to 999, as there.
fn chinese(n: usize) -> String {
    let digit = |d: usize| "零一二三四五六七八九".chars().nth(d).unwrap_or_default();
    let (hundreds, tens, ones) = (n / 100, n / 10 % 10, n % 10);
    let mut out = String::new();
    if n > 999 {
        return out;
    }
    if hundreds > 0 {
        out.extend([digit(hundreds), '百']);
    }
    match tens {
        0 if hundreds > 0 && ones > 0 => out.push('零'),
        0 => {}
        1 if hundreds == 0 => out.push('十'),
        _ => out.extend([digit(tens), '十']),
    }
    if ones > 0 {
        out.push(digit(ones));
    }
    out
}

/// Each style's look by its name, the styles it is based on taken in.
fn looks(doc: &Element, kind: &str, name: &str, parent: &str, before_1_7: bool) -> HashMap<String, Look> {
    let by_name: HashMap<&str, &Element> = doc.elements(kind).map(|s| (at(s, name), s)).collect();
    let mut out = HashMap::new();
    for first in by_name.keys() {
        let mut look = Look::default();
        let mut seen = HashSet::new();
        let mut next = by_name.get(first);
        while let Some(style) = next.filter(|s| seen.insert(at(s, name))) {
            let mut own = own_look(style, before_1_7).0;
            if kind == "STYLE" {
                own.tag = idml::tag_of_name(at(style, name));
            }
            look = look.over(&own);
            next = by_name.get(at(style, parent));
        }
        out.insert(first.to_string(), look);
    }
    out
}

// ------------------------------------------------------------------ the document

/// A stretch of text and its look, until its paragraph's end tells the style.
struct Piece {
    text: String,
    look: Look,
    position: &'static str,
}

struct Page<'a> {
    label: String,
    bounds: Rect,
    items: Vec<Placed<'a>>,
}

struct Doc<'a> {
    pages: Vec<(Rect, String)>,
    objects: Vec<&'a Element>,
    /// The objects that stand in text, by their number.
    inline: HashMap<&'a str, &'a Element>,
    paragraphs: HashMap<String, Look>,
    characters: HashMap<String, Look>,
    unprinted_layers: HashSet<&'a str>,
    /// The notes and other marks by their label.
    notes: HashMap<&'a str, String>,
    marks: HashMap<&'a str, &'a str>,
    note_frames: HashSet<&'a str>,
    /// The numberings that begin again in each story, and the last numbers.
    story_lists: HashSet<String>,
    counts: RefCell<Counts>,
    /// The numberings before their first item: a level not used yet stands before a deeper one all the same.
    unused: Counts,
    /// Whether an older Scribus wrote the file: its forms of numbers are others.
    before_1_7: bool,
}

/// What a page shows: a chain of text frames, a table, or the cells of a table of Scribus 1.4.
enum Item<'a> {
    Frames(Vec<&'a Element>),
    Table(&'a Element),
    Cells(Vec<(Rect, &'a Element)>),
}

impl<'a> Doc<'a> {
    fn load(doc: &'a Element, before_1_7: bool) -> Doc<'a> {
        let pages = doc
            .elements("PAGE")
            // A master page has a name.
            .filter(|p| at(p, "NAM").is_empty())
            .enumerate()
            .map(|(k, p)| {
                let n = whole(p, "NUM").unwrap_or(k as i64);
                let (left, top) = (number(p, "PAGEXPOS").unwrap_or(0.0), number(p, "PAGEYPOS").unwrap_or(0.0));
                let size = |a: &str, b: &str| number(p, a).or_else(|| number(p, b)).or_else(|| number(doc, a)).or_else(|| number(doc, b)).unwrap_or(800.0);
                let bounds = Rect { left, top, right: left + size("PAGEWIDTH", "PAGEWITH"), bottom: top + size("PAGEHEIGHT", "PAGEHEIGHT") };
                (bounds, page_label(doc, n))
            })
            .collect();
        let part = |name: &str, entry: &'a str| doc.elements(name).flat_map(move |p| p.elements(entry)).collect::<Vec<_>>();
        let paragraphs = looks(doc, "STYLE", "NAME", "PARENT", before_1_7);
        let mut unused = Counts::new();
        for look in doc.elements("STYLE").filter_map(|s| paragraphs.get(at(s, "NAME"))).filter(|l| l.list == Some("ol")) {
            let n = &look.numbers;
            let count = unused.entry(n.list.clone().unwrap_or_default()).or_default();
            let level = look.level.unwrap_or(1).clamp(1, 9) - 1;
            for k in 0..=level {
                if k == level || count.levels[k].is_none() {
                    count.levels[k] = Some((n.start.unwrap_or(1).saturating_sub(1), n.kind.unwrap_or(Kind::Decimal)));
                    count.forms[k] = n.form.clone().unwrap_or_else(|| "^#".into());
                }
            }
        }
        Doc {
            before_1_7,
            unused,
            pages,
            objects: doc.elements("PAGEOBJECT").collect(),
            inline: doc.elements("FRAMEOBJECT").map(|o| (at(o, "InID"), o)).collect(),
            paragraphs,
            characters: looks(doc, "CHARSTYLE", "CNAME", "CPARENT", before_1_7),
            unprinted_layers: doc.elements("LAYERS").filter(|l| at(l, "DRUCKEN") == "0" || at(l, "SICHTBAR") == "0").map(|l| at(l, "NUMMER")).collect(),
            notes: part("Notes", "Note").into_iter().map(|n| (at(n, "Master"), note_text(at(n, "Text")))).collect(),
            marks: part("Marks", "Mark").into_iter().map(|m| (at(m, "label"), at(m, "str"))).collect(),
            note_frames: ["FOOTNOTEFRAME", "ENDNOTEFRAME"].iter().flat_map(|k| part("NotesFrames", k)).map(|f| at(f, "myID")).filter(|i| !i.is_empty()).collect(),
            // The ranges: the document, a section, a story, a page and a frame.
            story_lists: doc.elements("STYLE").filter(|s| whole(s, "NumerationRestart").is_some_and(|r| r >= 2)).map(|s| at(s, "NumerationName").to_string()).collect(),
            counts: RefCell::default(),
        }
    }

    fn shown(&self, o: &Element) -> bool {
        at(o, "PRINTABLE") != "0" && !self.unprinted_layers.contains(at(o, "LAYER")) && !is_set(o, "isNoteFrame") && !self.note_frames.contains(at(o, "ItemID"))
    }

    fn write(&self, out: &mut String) {
        // The frames a frame's text runs on from are not places where a story begins. An object is named by its
        // ItemID, or, before Scribus 1.5, by its place among the objects.
        let mut by_id: HashMap<String, &Element> = HashMap::new();
        let mut found = Vec::new();
        for (k, o) in self.objects.iter().enumerate() {
            by_id.insert(if at(o, "ItemID").is_empty() { k.to_string() } else { at(o, "ItemID").to_string() }, o);
            collect(o, None, 0, &mut found);
        }
        for (_, o) in &found {
            by_id.entry(at(o, "ItemID").to_string()).or_insert(o);
        }
        let next = |o: &Element| by_id.get(at(o, "NEXTITEM")).copied().filter(|n| is_text(n));
        let later: HashSet<*const Element> = found.iter().filter(|(_, o)| is_text(o)).filter_map(|(_, o)| next(o)).map(std::ptr::from_ref).collect();
        // Each item's name, and the boxes it takes.
        let mut items: Vec<(String, Vec<&Element>, Item)> = Vec::new();
        let boxes: HashMap<*const Element, Rect> = found.iter().map(|(r, o)| (std::ptr::from_ref(*o), *r)).collect();
        for (bounds, o) in found.iter().filter(|(_, o)| self.shown(o)) {
            let name = items.len().to_string();
            if at(o, "PTYPE") == "16" {
                items.push((name, vec![o], Item::Table(o)));
            } else if is_text(o) && is_set(o, "isTableItem") {
                // The cells of one table lie side by side in one group.
                if let Some((_, places, Item::Cells(cells))) = items.last_mut() {
                    if cells.iter().any(|(r, c)| at(c, "GROUPS") == at(o, "GROUPS") && touches(r, bounds)) {
                        cells.push((*bounds, o));
                        places.push(o);
                        continue;
                    }
                }
                items.push((name, vec![o], Item::Cells(vec![(*bounds, o)])));
            } else if is_text(o) && !later.contains(&std::ptr::from_ref(*o)) {
                let mut chain: Vec<&Element> = vec![o];
                let mut seen = HashSet::from([std::ptr::from_ref(*o)]);
                while let Some(n) = chain.last().and_then(|o| next(o)).filter(|n| seen.insert(std::ptr::from_ref(*n))) {
                    chain.push(n);
                }
                items.push((name, chain.clone(), Item::Frames(chain)));
            }
        }
        let mut pages: Vec<Page> = self.pages.iter().map(|(bounds, label)| Page { label: label.clone(), bounds: *bounds, items: Vec::new() }).collect();
        if pages.is_empty() {
            let everywhere = Rect { left: f64::MIN / 4.0, top: f64::MIN / 4.0, right: f64::MAX / 4.0, bottom: f64::MAX / 4.0 };
            pages.push(Page { label: String::new(), bounds: everywhere, items: Vec::new() });
        }
        for (name, places, _) in &items {
            for o in places {
                let Some(bounds) = boxes.get(&std::ptr::from_ref(*o)) else { continue };
                // The first of the pages it lies on most; beside the pages it is not printed.
                let on = pages.iter().enumerate().filter_map(|(k, p)| Some((k, p.bounds.shares(bounds)?)));
                if let Some((k, _)) = on.reduce(|a, b| if b.1 > a.1 { b } else { a }) {
                    pages[k].items.push(Placed { content: Content::Story(name), bounds: *bounds });
                }
            }
        }
        let pages: Vec<(&str, Vec<Placed>)> = pages.iter_mut().map(|p| (p.label.as_str(), std::mem::take(&mut p.items))).collect();
        let mut noted = 0;
        idml::in_order(&pages, out, |name, text| {
            if let Some((_, _, item)) = name.parse::<usize>().ok().and_then(|n| items.get(n)) {
                self.item(item, 0, &mut noted, text);
            }
        });
    }

    fn item(&self, item: &Item, depth: usize, noted: &mut usize, out: &mut String) {
        match item {
            Item::Frames(chain) => self.story(chain, depth, noted, out),
            Item::Table(table) => {
                let mut cells = HashMap::new();
                for cell in table.elements("TableData").flat_map(|d| d.elements("Cell")) {
                    let (Some(row), Some(column)) = (whole(cell, "Row"), whole(cell, "Column")) else { continue };
                    if (0..20_000).contains(&row) && (0..500).contains(&column) {
                        cells.insert((row as usize, column as usize), self.cell(cell, depth, noted));
                    }
                }
                write_table(&cells, out);
            }
            Item::Cells(found) => {
                // The rows and columns are the places where cells begin.
                let places = |of: fn(&Rect) -> f64| {
                    let mut all: Vec<f64> = found.iter().map(|(r, _)| of(r)).collect();
                    all.sort_by(f64::total_cmp);
                    all.dedup_by(|b, a| *b - *a < 1.0);
                    all
                };
                let (rows, columns) = (places(|r| r.top), places(|r| r.left));
                let place = |all: &[f64], v: f64| all.iter().rposition(|a| *a <= v).unwrap_or(0);
                let cells = found.iter().map(|(r, o)| ((place(&rows, r.top), place(&columns, r.left)), self.cell(o, depth, noted))).collect();
                write_table(&cells, out);
            }
        }
    }

    fn cell(&self, cell: &Element, depth: usize, noted: &mut usize) -> String {
        let mut inner = String::new();
        self.story(&[cell], depth + 1, noted, &mut inner);
        idml::flat(&inner)
    }

    /// The text of the frames of one story.
    fn story(&self, frames: &[&Element], depth: usize, noted: &mut usize, out: &mut String) {
        let mut lists = Lists { counts: self.counts.take(), ..Default::default() };
        lists.counts.retain(|name, _| !self.story_lists.contains(name) && name != LOCAL);
        for (name, count) in self.unused.iter().filter(|(name, _)| *name != LOCAL) {
            lists.counts.entry(name.clone()).or_insert_with(|| count.clone());
        }
        let mut pieces: Vec<Piece> = Vec::new();
        let mut after = String::new();
        // Before Scribus 1.5 the text lies in the frame itself.
        for e in frames.iter().flat_map(|f| f.element("StoryText").unwrap_or(f).element_children()) {
            let (own, position) = own_look(e, self.before_1_7);
            let look = own.clone().over(self.characters.get(at(e, "CPARENT")).unwrap_or(&Look::default()));
            let mut add = |text: &str| pieces.push(Piece { text: text.to_string(), look: look.clone(), position });
            match e.name.as_str() {
                "ITEXT" => {
                    let object = e.attr("COBJ").and_then(|n| self.inline.get(n)).filter(|_| depth < DEPTH);
                    if let Some(object) = object {
                        self.anchored(object, depth, noted, &mut after);
                        continue;
                    }
                    let text = match whole(e, "Unicode") {
                        Some(13) => "\r".to_string(),
                        Some(28) => "\u{2028}".into(),
                        Some(26 | 27) => " ".into(),
                        Some(24) => "-".into(),
                        Some(29) => "\u{a0}".into(),
                        Some(n) => u32::try_from(n).ok().and_then(char::from_u32).map(String::from).unwrap_or_default(),
                        None => at(e, "CH").to_string(),
                    };
                    for (k, line) in text.split(['\r', '\n']).enumerate() {
                        if k > 0 {
                            let style = e.attr("PSTYLE").unwrap_or("");
                            self.paragraph(std::mem::take(&mut pieces), std::mem::take(&mut after), style, &Look::default(), &mut lists, out);
                        }
                        pieces.push(Piece { text: line.to_string(), look: look.clone(), position });
                    }
                }
                "tab" | "breakcol" | "breakframe" => add(" "),
                "breakline" => add("\u{2028}"),
                "nbhyphen" => add("-"),
                "nbspace" => add("\u{a0}"),
                "MARK" => {
                    let label = at(e, "label");
                    if let Some(note) = self.notes.get(label) {
                        *noted += 1;
                        pieces.push(Piece { text: noted.to_string(), look: Look::default(), position: "sup" });
                        after.push_str(&idml::numbered(&format!("<p>{note}</p>"), *noted));
                    } else if let Some(text) = self.marks.get(label) {
                        add(text);
                    }
                }
                "para" | "trail" => {
                    let style = Some(at(e, "PARENT")).filter(|s| !s.is_empty()).unwrap_or(at(e, "NAME"));
                    self.paragraph(std::mem::take(&mut pieces), std::mem::take(&mut after), style, &own, &mut lists, out);
                }
                _ => {}
            }
        }
        self.paragraph(pieces, after, "", &Look::default(), &mut lists, out);
        idml::close(&mut lists, 0, out);
        self.counts.replace(lists.counts);
    }

    /// A paragraph written, its style and own look known.
    fn paragraph(&self, pieces: Vec<Piece>, after: String, style: &str, own: &Look, lists: &mut Lists, out: &mut String) {
        let style = self.paragraphs.get(style).or_else(|| self.paragraphs.get("Default Paragraph Style")).cloned().unwrap_or_default();
        let base = own.clone().over(&style);
        let mut para = Para::default();
        para.look = base.clone();
        para.after = after;
        for p in &pieces {
            let run = Run { own: &p.look, look: &base, base: &base, position: p.position, link: "" };
            idml::put(&p.text, &run, &mut para, lists, out);
        }
        idml::end(&mut para, lists, out);
    }

    /// An object that stands in the text: its text follows the paragraph.
    fn anchored(&self, object: &'a Element, depth: usize, noted: &mut usize, out: &mut String) {
        let mut found = Vec::new();
        collect(object, None, depth, &mut found);
        for (_, o) in found.into_iter().filter(|(_, o)| self.shown(o)) {
            if at(o, "PTYPE") == "16" {
                self.item(&Item::Table(o), depth + 1, noted, out);
            } else if is_text(o) {
                self.item(&Item::Frames(vec![o]), depth + 1, noted, out);
            }
        }
    }
}

/// Whether the object holds text: a text frame, or text on a path.
fn is_text(o: &Element) -> bool {
    matches!(at(o, "PTYPE"), "4" | "8")
}

/// An object, and those inside it when it is a group, with their boxes.
fn collect<'a>(o: &'a Element, group: Option<Rect>, depth: usize, out: &mut Vec<(Rect, &'a Element)>) {
    if depth > DEPTH {
        return;
    }
    // An object in a group has its place in the group beside its own.
    let place = |own: &str, inside: &str, from: fn(&Rect) -> f64| match (&group, number(o, inside)) {
        (Some(g), Some(v)) => from(g) + v,
        _ => number(o, own).unwrap_or(0.0),
    };
    let (left, top) = (place("XPOS", "gXpos", |r| r.left), place("YPOS", "gYpos", |r| r.top));
    let bounds = Rect { left, top, right: left + number(o, "WIDTH").unwrap_or(0.0).max(0.0), bottom: top + number(o, "HEIGHT").unwrap_or(0.0).max(0.0) };
    out.push((bounds, o));
    for c in o.element_children().filter(|c| matches!(c.name.as_str(), "PAGEOBJECT" | "ITEM" | "FRAMEOBJECT")) {
        collect(c, Some(bounds), depth + 1, out);
    }
}

fn touches(a: &Rect, b: &Rect) -> bool {
    a.left <= b.right + 1.0 && b.left <= a.right + 1.0 && a.top <= b.bottom + 1.0 && b.top <= a.bottom + 1.0
}

fn write_table(cells: &HashMap<(usize, usize), String>, out: &mut String) {
    if cells.values().all(|t| t.is_empty()) {
        return;
    }
    let rows = cells.keys().map(|k| k.0 + 1).max().unwrap_or(0);
    let columns = cells.keys().map(|k| k.1 + 1).max().unwrap_or(0);
    out.push_str("<table>\n");
    for r in 0..rows {
        out.push_str("<tr>");
        for c in 0..columns {
            let _ = write!(out, "<td>{}</td>", cells.get(&(r, c)).map_or("", String::as_str));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>\n");
}

/// The number the page shows, by the document's sections; `n` counts from 0.
fn page_label(doc: &Element, n: i64) -> String {
    let sections = doc.elements("Sections").flat_map(|s| s.elements("Section"));
    let Some(s) = sections.filter(|s| !matches!(at(s, "Active"), "0" | "false")).find(|s| whole(s, "From").is_some_and(|f| f <= n) && whole(s, "To").is_some_and(|t| n <= t)) else {
        return (n + 1).to_string();
    };
    let from = whole(s, "From").unwrap_or(0);
    let count = if is_set(s, "Reversed") { whole(s, "To").unwrap_or(n) - n } else { n - from };
    let value = whole(s, "Start").unwrap_or(1).saturating_add(count);
    match at(s, "Type") {
        "Type_i_ii_iii" if (1..4000).contains(&value) => crate::word::roman(value).to_lowercase(),
        "Type_I_II_III" if (1..4000).contains(&value) => crate::word::roman(value).to_uppercase(),
        "Type_a_b_c" if value > 0 => lettered("abcdefghijklmnopqrstuvwxyz", value as usize),
        "Type_A_B_C" if value > 0 => lettered("ABCDEFGHIJKLMNOPQRSTUVWXYZ", value as usize),
        "Type_None" => String::new(),
        _ => value.to_string(),
    }
}

/// A note's text: XML of its own, its words in elements or in CH attributes.
fn note_text(xml: &str) -> String {
    fn walk(e: &Element, out: &mut String) {
        out.push_str(at(e, "CH"));
        for c in &e.children {
            match c {
                crate::docx::Node::Text(t) => out.push_str(t),
                crate::docx::Node::Element(c) => walk(c, out),
                crate::docx::Node::Pi(_) => {}
            }
        }
        if matches!(e.name.as_str(), "p" | "para" | "tab" | "breakline") {
            out.push(' ');
        }
    }
    let mut text = String::new();
    match crate::docx::read_xml(xml) {
        Ok(root) => walk(&root, &mut text),
        Err(_) => text.push_str(xml),
    }
    let mut out = String::new();
    crate::word::escape(text.split_whitespace().collect::<Vec<_>>().join(" ").as_str(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(document: &str) -> String {
        let html = read(format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><SCRIBUSUTF8NEW Version=\"1.5.8\"><DOCUMENT>{document}</DOCUMENT></SCRIBUSUTF8NEW>").as_bytes()).expect("a document");
        html.replace("<html><body>\n", "").replace("</body></html>\n", "")
    }

    fn page(n: usize) -> String {
        format!("<PAGE NUM=\"{n}\" NAM=\"\" PAGEXPOS=\"100\" PAGEYPOS=\"{}\" PAGEWIDTH=\"600\" PAGEHEIGHT=\"800\"/>", 20 + n * 840)
    }

    fn frame(id: &str, next: &str, [x, y, w, h]: [i32; 4], text: &str) -> String {
        format!("<PAGEOBJECT PTYPE=\"4\" ItemID=\"{id}\" NEXTITEM=\"{next}\" XPOS=\"{x}\" YPOS=\"{y}\" WIDTH=\"{w}\" HEIGHT=\"{h}\"><StoryText><DefaultStyle/>{text}</StoryText></PAGEOBJECT>")
    }

    /// Frames in the order they stand on the page, a story whole at its first frame, what does not print left out.
    #[test]
    fn stories_in_the_order_of_their_frames() {
        let doc = [
            "<LAYERS NUMMER=\"0\" SICHTBAR=\"1\" DRUCKEN=\"1\"/><LAYERS NUMMER=\"1\" SICHTBAR=\"1\" DRUCKEN=\"0\"/>".to_string(),
            page(0),
            page(1),
            frame("3", "-1", [420, 200, 200, 300], "<ITEXT CH=\"Right\"/><trail/>"),
            frame("1", "4", [120, 200, 200, 300], "<ITEXT CH=\"Left \"/><ITEXT CH=\"goes on\"/><trail/>"),
            frame("2", "-1", [120, 40, 500, 60], "<ITEXT CH=\"Top\"/><trail/>"),
            frame("4", "-1", [120, 900, 500, 60], ""),
            frame("5", "-1", [120, 1100, 500, 60], "<ITEXT CH=\"Page two\"/>"),
            frame("6", "-1", [-900, 40, 500, 60], "<ITEXT CH=\"Beside the page\"/>"),
            frame("7", "-1", [120, 1200, 500, 60], "<ITEXT CH=\"Hidden\"/>").replace("PTYPE", "LAYER=\"1\" PTYPE"),
            frame("8", "-1", [120, 1300, 500, 60], "<ITEXT CH=\"Not printed\"/>").replace("PTYPE", "PRINTABLE=\"0\" PTYPE"),
        ]
        .concat();
        assert_eq!(crate::epub::strip_tags(&body(&doc)).split_whitespace().collect::<Vec<_>>().join(" "), "1 Top Left goes on Right Page two");
    }

    /// A paragraph's style comes after its text; emphasis, lists, a line break and a hyphenation point.
    #[test]
    fn styles_emphasis_and_lists() {
        let doc = "<CHARSTYLE CNAME=\"Strong\" FONT=\"Arial Bold\"/><STYLE NAME=\"Default Paragraph Style\" FONT=\"Arial Regular\"/>\
            <STYLE NAME=\"Heading 2\" FONT=\"Arial Bold\"/><STYLE NAME=\"My section\" PARENT=\"Heading 2\"/><STYLE NAME=\"Item\" Bullet=\"1\"/>"
            .to_string()
            + &page(0)
            + &frame(
                "1",
                "-1",
                [120, 40, 500, 700],
                "<ITEXT FONT=\"Arial Bold\" CH=\"The section\"/><para PARENT=\"My section\"/>\
                <ITEXT CH=\"Plain, \"/><ITEXT CPARENT=\"Strong\" CH=\"bold\"/><ITEXT CH=\", \"/><ITEXT FONT=\"Arial Italic\" CH=\"slanted\"/><ITEXT CH=\", x\"/>\
                <ITEXT FEATURES=\"inherit superscript\" CH=\"2\"/><breakline/><ITEXT CH=\"hy&#xad;phen &amp; more\"/><para/>\
                <ITEXT CH=\"one\"/><para PARENT=\"Item\"/><ITEXT CH=\"two\"/><para PARENT=\"Item\"/><para/><ITEXT CH=\"End\"/><trail PARENT=\"Nowhere\"/>",
            );
        let html = body(&doc);
        let html = &html[html.find("<h2>").expect("the heading")..];
        assert_eq!(
            html,
            "<h2>The section</h2>\n<p>Plain, <b>bold</b>, <i>slanted</i>, x<sup>2</sup><br/>hyphen &amp; more</p>\n<ul><li>one</li>\n<li>two</li></ul>\n<p>End</p>\n"
        );
    }

    /// Numbers with their format, prefix and suffix, begun again after other text or in the next story.
    #[test]
    fn numbered_paragraphs() {
        let doc = "<STYLE NAME=\"N\" Numeration=\"1\" NumerationName=\"x\" NumerationFormat=\"4\" NumerationPrefix=\"(\" NumerationSuffix=\")\" NumerationStart=\"2\" NumerationRestart=\"0\"/>\
            <STYLE NAME=\"O\" Numeration=\"1\" NumerationName=\"y\" NumerationSuffix=\".\" NumerationOther=\"1\" NumerationRestart=\"2\"/>"
            .to_string()
            + &page(0)
            + &frame("1", "-1", [120, 40, 500, 300], "<ITEXT CH=\"a\"/><para PARENT=\"N\"/><ITEXT CH=\"b\"/><para PARENT=\"O\"/><ITEXT CH=\"c\"/><para PARENT=\"O\"/><ITEXT CH=\"t\"/><para/><ITEXT CH=\"d\"/><para PARENT=\"O\"/><ITEXT CH=\"e\"/><trail PARENT=\"N\"/>")
            + &frame("2", "-1", [120, 440, 500, 300], "<ITEXT CH=\"f\"/><para PARENT=\"N\"/><ITEXT CH=\"g\"/><trail PARENT=\"O\"/>");
        let html = body(&doc);
        let numbers: Vec<String> = html.split("bc:number=\"").skip(1).map(|p| p.replace("\">", " ").split('<').next().unwrap_or("").trim().to_string()).collect();
        assert_eq!(numbers, ["(b) a", "1. b", "2. c", "1. d", "(c) e", "(d) f", "1. g"]);
    }

    /// The numbers Scribus 1.6.5 prints for the same styles and paragraphs.
    #[test]
    fn numbers_of_more_levels() {
        let style = |name: &str, list: &str, look: [u8; 4], other: u8, higher: u8, prefix: &str, suffix: &str| {
            let [format, level, start, restart] = look;
            format!("<STYLE NAME=\"{name}\" Numeration=\"1\" NumerationName=\"{list}\" NumerationFormat=\"{format}\" NumerationLevel=\"{level}\" NumerationStart=\"{start}\" NumerationRestart=\"{restart}\" NumerationOther=\"{other}\" NumerationHigher=\"{higher}\" NumerationPrefix=\"{prefix}\" NumerationSuffix=\"{suffix}\"/>")
        };
        let styles = [
            style("A0", "A", [0, 0, 3, 0], 0, 1, "", "."),
            style("A1", "A", [2, 1, 1, 0], 0, 1, "(", ")"),
            style("A2", "A", [3, 2, 1, 0], 0, 1, "-", "-"),
            style("B0", "B", [0, 0, 1, 0], 0, 0, "", "."),
            style("B1", "B", [4, 1, 1, 0], 0, 0, "", ")"),
            style("C0", "C", [0, 0, 1, 0], 0, 1, "[", "]"),
            style("C1", "C", [0, 1, 1, 1], 1, 1, "", ""),
        ]
        .concat();
        let order = ["A0", "A1", "A1", "A2", "A2", "A0", "A1", "A2", "B0", "B1", "B1", "B0", "B1", "C0", "C1", "C1", "C0", "C1", "", "A0", "A1"];
        let text: String = order.iter().map(|s| format!("<ITEXT CH=\"x\"/><para PARENT=\"{s}\"/>")).collect();
        let html = body(&(styles + &page(0) + &frame("1", "-1", [120, 40, 500, 300], &text)));
        let numbers: Vec<&str> = html.split("bc:number=\"").skip(1).filter_map(|p| p.split('"').next()).collect();
        assert_eq!(
            numbers,
            ["3.", "3.(i)", "3.(ii)", "3.(ii)-I-", "3.(ii)-II-", "4.", "4.(i)", "4.(i)-I-", "1.", "1.a)", "1.b)", "2.", "2.c)", "[1]", "[1]1", "[1]2", "[2]", "[2]3", "5.", "5.(i)"]
        );
    }

    /// Lists of no name count by themselves, as `ScribusDoc::updateLocalNums` does; numbers in Greek letters,
    /// asterisks and none.
    #[test]
    fn local_lists_and_other_numbers() {
        let style = |name: &str, format: u8, level: u8, start: u8, suffix: &str| format!("<STYLE NAME=\"{name}\" Numeration=\"1\" NumerationName=\"&lt;local block&gt;\" NumerationFormat=\"{format}\" NumerationLevel=\"{level}\" NumerationStart=\"{start}\" NumerationSuffix=\"{suffix}\"/>");
        let styles = [style("a", 0, 0, 1, "."), style("b", 0, 1, 1, ")"), style("g", 10, 0, 1, "."), style("s", 8, 0, 1, ""), style("n", 99, 0, 1, "-")].concat();
        let order = ["a", "a", "b", "b", "a", "g", "g", "", "a", "s", "s", "n"];
        let text: String = order.iter().map(|s| format!("<ITEXT CH=\"x\"/><para PARENT=\"{s}\"/>")).collect();
        let html = body(&(styles + &page(0) + &frame("1", "-1", [120, 40, 500, 300], &text)));
        let numbers: Vec<&str> = html.split("bc:number=\"").skip(1).filter_map(|p| p.split('"').next()).collect();
        assert_eq!(numbers, ["1.", "2.", "2.1)", "2.2)", "3.", "א.", "ב.", "1.", "*", "**", "-"]);
    }

    /// As Scribus 1.6.5 prints them (its PDF read back), and the forms of 1.7 by its `getStringFromSequence`.
    #[test]
    fn numbers_in_other_letters() {
        let of = |form: u8, numbers: &[usize]| numbers.iter().map(|&n| list_number(form, n)).collect::<Vec<_>>().join(" ");
        assert_eq!(of(4, &[1, 26, 27, 28, 29, 30]), "a z a b aa ab");
        assert_eq!(of(6, &[1, 28, 29, 30]), "أ ي أأ أب");
        assert_eq!(of(7, &[1, 3, 28, 29]), "أ ج غ أأ");
        assert_eq!(of(PERSIAN, &[1, 23]), "۱ ۲۳");
        assert_eq!(of(HEBREW, &[1, 10, 11, 15, 16, 17, 20, 33]), "א י יא טו טז יז כ לג");
        assert_eq!(of(HEBREW, &[500, 1002]), "תק א׳ב".replace('׳', "\u{5F3}"));
        assert_eq!(of(13, &[1, 6, 12, 241]), "αʹ ϛʹ ιβʹ σμαʹ".replace('ʹ', "\u{374}"));
        assert_eq!(of(11, &[1, 10, 12, 20, 105, 110, 321]), "一 十 十二 二十 一百零五 一百一十 三百二十一");
        assert_eq!(of(12, &[10]), "१०");
    }

    /// The text of Scribus 1.4 lies in the frame itself, frames are linked by their place, tables are frames.
    #[test]
    fn scribus_1_4() {
        let old = |next: i32, x: i32, y: i32, more: &str, text: &str| format!("<PAGEOBJECT PTYPE=\"4\" NEXTITEM=\"{next}\" XPOS=\"{x}\" YPOS=\"{y}\" WIDTH=\"100\" HEIGHT=\"20\" {more}>{text}</PAGEOBJECT>");
        let cell = |x: i32, y: i32, text: &str| old(-1, x, y, "isTableItem=\"1\" GROUPS=\"3 \"", &format!("<ITEXT CH=\"{text}\"/>"));
        let doc = page(0) + &old(1, 120, 40, "", "<ITEXT CH=\"First\"/><para/>") + &old(-1, 120, 70, "", "<ITEXT CH=\"Second\"/>") + &cell(120, 200, "a") + &cell(220, 200, "b") + &cell(120, 220, "c") + &cell(220, 220, "d");
        assert!(body(&doc).ends_with("<p>First</p>\n<p>Second</p>\n<table>\n<tr><td>a</td><td>b</td></tr>\n<tr><td>c</td><td>d</td></tr>\n</table>\n"), "{}", body(&doc));
    }

    /// A table, an object in the text, a group, a note, and the numbers of the pages.
    #[test]
    fn tables_groups_and_notes() {
        let cell = |r: usize, c: usize, t: &str| format!("<Cell Row=\"{r}\" Column=\"{c}\"><StoryText><ITEXT CH=\"{t}\"/><trail/></StoryText></Cell>");
        let table = format!("<PAGEOBJECT PTYPE=\"16\" ItemID=\"9\" XPOS=\"120\" YPOS=\"300\" WIDTH=\"300\" HEIGHT=\"90\"><TableData>{}{}{}</TableData></PAGEOBJECT>", cell(0, 0, "a"), cell(0, 1, "b"), cell(1, 1, "d"));
        let inside = frame("11", "-1", [0, 0, 100, 20], "<ITEXT CH=\"In the group\"/>").replace("PTYPE", "gXpos=\"5\" gYpos=\"5\" PTYPE");
        let doc = "<Sections><Section From=\"0\" To=\"0\" Type=\"Type_i_ii_iii\" Start=\"4\" Active=\"1\"/></Sections>\
            <Notes><Note Master=\"n1\" NStyle=\"Default\" Text=\"&lt;SaxedText&gt;&lt;p&gt;See &lt;c&gt;below&lt;/c&gt;&lt;/p&gt;&lt;/SaxedText&gt;\"/></Notes>\
            <NotesFrames><FOOTNOTEFRAME NSname=\"Default\" myID=\"77\" MasterID=\"1\"/></NotesFrames>"
            .to_string()
            + &page(0)
            + &frame("1", "-1", [120, 40, 500, 60], "<ITEXT CH=\"Text\"/><MARK label=\"n1\" type=\"3\"/><ITEXT CH=\" more\"/><ITEXT Unicode=\"25\" COBJ=\"0\"/><trail/>")
            + &frame("77", "-1", [120, 700, 500, 60], "<ITEXT CH=\"The note's frame\"/>")
            + &table
            + &format!("<PAGEOBJECT PTYPE=\"12\" ItemID=\"10\" XPOS=\"120\" YPOS=\"500\" WIDTH=\"300\" HEIGHT=\"90\">{inside}</PAGEOBJECT>")
            + "<FRAMEOBJECT InID=\"0\" PTYPE=\"4\" ItemID=\"12\"><StoryText><ITEXT CH=\"In the text\"/></StoryText></FRAMEOBJECT>";
        let html = body(&doc);
        assert!(html.contains("<bc:pageNumLRStart>4<"), "{html}");
        assert!(
            html.ends_with("<p>Text<sup>1</sup> more</p>\n<p>1 See below</p>\n<p>In the text</p>\n<table>\n<tr><td>a</td><td>b</td></tr>\n<tr><td></td><td>d</td></tr>\n</table>\n<p>In the group</p>\n"),
            "{html}"
        );
    }

    /// Compressed files, files cut short at every place, and frames linked in a ring.
    #[test]
    fn compressed_and_damaged_files() {
        use std::io::Write as _;
        let doc = format!("<SCRIBUSUTF8NEW Version=\"1.5.8\"><DOCUMENT>{}{}{}</DOCUMENT></SCRIBUSUTF8NEW>", page(0), frame("1", "2", [120, 40, 500, 60], "<ITEXT CH=\"Words\"/>"), frame("2", "2", [120, 140, 500, 60], ""));
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(doc.as_bytes()).expect("packed");
        let packed = e.finish().expect("packed");
        assert!(is_scribus(&packed) && is_scribus(doc.as_bytes()) && !is_scribus(b"<html/>"));
        assert!(read(&packed).is_ok_and(|h| h.contains("<p>Words</p>")));
        for k in 0..packed.len() {
            let _ = read(&packed[..k]);
        }
        for k in 0..doc.len() {
            let _ = read(&doc.as_bytes()[..k]);
        }
    }
}
