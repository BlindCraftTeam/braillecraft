//! The equations of Equation Editor and MathType (MTEF, versions 1 to 5), which Word files hold as objects. Each is read
//! as MathML and goes the way of a Word document's formulas, so sums keep their signs and limits and a matrix its rows
//! (BrailleCraft's own: the original's reader leaves those out).

use crate::docx::Element;
use crate::mathml::{is_function, leaf, node, signs, with_attr};

/// The LaTeX source of an equation; nothing when it holds none.
pub fn latex(d: &[u8]) -> Option<String> {
    // Files differ in how long the number of an old version's line spacing is.
    let (mut row, sound) = read(d, 2);
    if !sound {
        let (other, sound) = read(d, 1);
        if sound {
            row = other;
        }
    }
    crate::mathml::latex(&node("math", row)).ok().filter(|l| !l.trim().is_empty())
}

/// The equation read with line spacings of so many bytes in versions 1 to 4, and whether every record was a known one.
fn read(d: &[u8], spacing: usize) -> (Vec<Element>, bool) {
    let first = d.first().copied().unwrap_or(0);
    let (ver, at) = match first {
        1 | 0x65 => (1, 1),
        2..=4 => (first, 5),
        // The program's key and the equation's options.
        _ => (5, d.iter().skip(5).position(|&b| b == 0).map_or(d.len(), |key| key + 7)),
    };
    // A letter is one byte before version 3 and in a Mac's file.
    let narrow = ver < 3 || (ver < 5 && d.get(1) == Some(&0));
    let mut reader = Reader { d, at, ver, narrow, spacing, sound: true, depth: 0, fonts: Vec::new(), styles: Vec::new() };
    let mut all = Vec::new();
    while reader.at < d.len() {
        all.extend(reader.records().row());
    }
    (all, reader.sound)
}

struct Reader<'a> {
    d: &'a [u8],
    at: usize,
    ver: u8,
    narrow: bool,
    spacing: usize,
    sound: bool,
    depth: usize,
    /// The names of the fonts, and the font of each typeface the equation defines for itself.
    fonts: Vec<String>,
    styles: Vec<u16>,
}

/// One letter: its typeface, itself, its kind of letter in MathML's words and the signs over it.
struct Letter {
    face: u8,
    c: char,
    variant: &'static str,
    over: Vec<u8>,
}

/// A record that shows something.
enum Item {
    /// A line of its own; nothing for a place left empty.
    Line(Option<List>),
    Letter(Letter),
    /// A big bracket, or nothing at its place.
    Bracket(bool),
    /// Room between letters, in hundredths of an em.
    Room(u32),
    /// Lines under each other.
    Pile(List),
    Matrix(usize, List),
    Template(Kind, List),
}

#[derive(Default)]
struct List(Vec<Item>);

const TEXT: u8 = 0x81;
const FUNCTION: u8 = 0x82;
const LOWER_GREEK: u8 = 0x84;
const SYMBOL: u8 = 0x86;
const VECTOR: u8 = 0x87;
const EXTRA: u8 = 0x8b;
const FAR_EAST: u8 = 0x8c;
const EXPAND: u8 = 0x96;
const MARKER: u8 = 0x97;
const SPACE: u8 = 0x98;

impl Reader<'_> {
    fn byte(&mut self) -> u8 {
        self.at += 1;
        self.d.get(self.at - 1).copied().unwrap_or(0)
    }

    fn word(&mut self) -> u16 {
        u16::from_le_bytes([self.byte(), self.byte()])
    }

    /// A number of version 5: one byte, or 255 and two.
    fn number(&mut self) -> u16 {
        match self.byte() {
            255 => self.word(),
            n => u16::from(n),
        }
    }

    fn string(&mut self) -> String {
        let start = self.at;
        while self.at < self.d.len() && self.byte() != 0 {}
        String::from_utf8_lossy(&self.d[start..self.at]).trim_end_matches('\0').to_string()
    }

    /// The dimensions of the preferences: a count, then half bytes, each dimension ended by 15.
    fn dimensions(&mut self) {
        let mut left = i32::from(self.byte());
        while left > 0 && self.at < self.d.len() {
            let b = self.byte();
            left -= i32::from(b >> 4 == 15);
            left -= i32::from(left > 0 && b & 15 == 15);
        }
    }

    fn ruler(&mut self) {
        if self.d.get(self.at).is_some_and(|b| b & 15 == 7) {
            self.at += 1;
        }
        self.at += 3 * usize::from(self.byte());
    }

    /// The records up to the end of the list they are in.
    fn records(&mut self) -> List {
        let mut out = Vec::new();
        self.depth += 1;
        while self.at < self.d.len() {
            let tag = self.byte();
            let new = self.ver == 5;
            // The options: the tag's high half, in version 5 a byte of their own.
            let kind = if new { tag } else { tag & 15 };
            let options = match kind {
                1..=6 if new => self.byte(),
                _ => tag >> 4,
            };
            if options & 8 != 0 && (1..=6).contains(&kind) {
                // How far it was moved.
                if (self.byte(), self.byte()) == (128, 128) {
                    self.at += 4;
                }
            }
            match kind {
                0 => break,
                // No equation is as deep as this.
                1 | 3..=5 if self.depth > 60 => {
                    self.at = self.d.len();
                    self.sound = false;
                }
                1 => {
                    if options & 4 != 0 {
                        self.at += if new { 2 } else { self.spacing };
                    }
                    if options & 2 != 0 {
                        self.ruler();
                    }
                    out.push(Item::Line(if options & 1 == 0 { Some(self.records()) } else { None }));
                }
                2 => out.extend(self.letter(options)),
                3 => {
                    let selector = self.byte();
                    let mut variation = u16::from(self.byte());
                    if new && variation & 0x80 != 0 {
                        variation = variation & 0x7f | u16::from(self.byte()) << 8;
                    }
                    self.at += 1;
                    out.push(Item::Template(if new { kind_5(selector, variation) } else { kind_3(selector, variation) }, self.records()));
                }
                4 => {
                    self.at += 2;
                    if options & 2 != 0 {
                        self.ruler();
                    }
                    out.push(Item::Pile(self.records()));
                }
                5 => {
                    self.at += 3;
                    let (rows, columns) = (usize::from(self.byte()), usize::from(self.byte()));
                    // The lines between rows and columns, two bits each.
                    self.at += (2 * (rows + 1)).div_ceil(8) + (2 * (columns + 1)).div_ceil(8);
                    out.push(Item::Matrix(columns, self.records()));
                }
                6 => self.at += 1,
                7 => self.at += 3 * usize::from(self.byte()),
                8 if new => {
                    let font = self.number();
                    self.styles.push(font);
                    self.at += 1;
                }
                8 => {
                    self.at += 2;
                    self.string();
                }
                9 => {
                    self.at += match self.byte() {
                        101 => 2,
                        100 => 3,
                        _ => 1,
                    }
                }
                10..=14 => {}
                15 if new => _ = self.number(),
                16 if new => {
                    let options = self.byte();
                    self.at += if options & 1 != 0 { 8 } else { 6 };
                    if options & 4 != 0 {
                        self.string();
                    }
                }
                17 => {
                    self.number();
                    let name = self.string();
                    self.fonts.push(name);
                }
                18 => {
                    self.at += 1;
                    self.dimensions();
                    self.dimensions();
                    for _ in 0..self.byte() {
                        if self.number() != 0 {
                            self.at += 1;
                        }
                    }
                }
                19 => _ = self.string(),
                100.. => self.at += usize::from(self.number()),
                _ => self.sound = false,
            }
        }
        self.sound &= self.at <= self.d.len();
        self.depth -= 1;
        List(out)
    }

    fn letter(&mut self, options: u8) -> Option<Item> {
        let face = self.byte();
        let new = self.ver == 5;
        // The place in the font stands for the letter only where the letter is not given.
        let mut code = None;
        if !new || options & 0x20 == 0 {
            code = Some(if self.narrow { u16::from(self.byte()) } else { self.word() });
        }
        let mut place = None;
        if new && options & 4 != 0 {
            place = Some(u16::from(self.byte()));
        }
        if new && options & 0x10 != 0 {
            place = Some(self.word());
        }
        let mut over = Vec::new();
        if options & if new { 1 } else { 2 } != 0 {
            while self.at < self.d.len() {
                let tag = self.byte();
                if tag & 15 != 6 {
                    break;
                }
                let moved = if new { self.byte() } else { tag >> 4 };
                if moved & 8 != 0 && (self.byte(), self.byte()) == (128, 128) {
                    self.at += 4;
                }
                over.push(self.byte());
            }
            // LibreOffice ends the list twice. Its objects are told by the numbers it always writes.
            if self.from_libreoffice() && self.d.get(self.at) == Some(&0) {
                self.at += 1;
            }
        }
        let in_font = code.is_none() || (!new && code.is_some_and(|c| c < 256 || c >= 0xf000));
        let code = code.or(place)?;
        match face {
            SPACE => return Some(Item::Room(match code & 0xff {
                4 => 50,
                5 => 100,
                _ => 0,
            })),
            // The template itself says which brackets it has, but LibreOffice leaves out one of them here.
            EXPAND => return Some(Item::Bracket(code != 0)),
            MARKER => return None,
            _ => {}
        }
        // A font of letters of one kind, whose own signs Unicode has no place for: the letter is the place in the font.
        let own = code >= 0xe000;
        if let (true, Some(place), Some(variant)) = (own, place, self.lettering(face)) {
            let c = u8::try_from(place).ok().map(char::from).filter(char::is_ascii_alphabetic)?;
            return Some(Item::Letter(Letter { face: 0, c, variant, over }));
        }
        let c = match face {
            LOWER_GREEK..=SYMBOL if in_font => symbol(code as u8),
            EXTRA if in_font => extra(code as u8),
            _ => char::from_u32(u32::from(code)),
        }?;
        // The places Unicode leaves to programs: marks for lining up, and signs no one else knows.
        (c >= ' ' && !('\u{e000}'..='\u{f8ff}').contains(&c)).then_some(Item::Letter(Letter { face, c, variant: if face == VECTOR { "bold" } else { "" }, over }))
    }

    /// The kind of letters of the font a typeface of the equation's own stands for (the first is 127, the next 126).
    fn lettering(&self, face: u8) -> Option<&'static str> {
        let font = *self.styles.get(usize::from(127u8.checked_sub(face)?))?;
        let name = self.fonts.get(usize::from(font).checked_sub(1)?)?;
        [("Fraktur", "fraktur"), ("Math One", "script"), ("Math Two", "double-struck")].into_iter().find(|(part, _)| name.contains(part)).map(|(_, kind)| kind)
    }

    fn from_libreoffice(&self) -> bool {
        self.d.starts_with(&[3, 1, 1, 3, 0, 10, 1, 10, 1])
    }
}

impl List {
    /// The parts in their order, those left empty too.
    fn lines(&self) -> Vec<Vec<Element>> {
        self.0
            .iter()
            .filter_map(|i| match i {
                Item::Line(l) => Some(l.as_ref().map(List::row).unwrap_or_default()),
                Item::Pile(l) => Some(vec![pile(l)]),
                Item::Matrix(columns, l) => Some(vec![matrix(*columns, l)]),
                _ => None,
            })
            .collect()
    }

    /// How many parts it has.
    fn places(&self) -> usize {
        self.0.iter().filter(|i| matches!(i, Item::Line(_) | Item::Pile(_) | Item::Matrix(..))).count()
    }

    /// Everything beside each other.
    fn row(&self) -> Vec<Element> {
        let mut out: Vec<Element> = Vec::new();
        let mut run = Run::default();
        for item in &self.0 {
            if let Item::Letter(l) = item {
                run.letter(l, &mut out);
                continue;
            }
            run.end(&mut out);
            match item {
                Item::Line(Some(l)) => out.extend(l.row()),
                Item::Line(None) | Item::Room(0) | Item::Letter(_) | Item::Bracket(_) => {}
                Item::Room(width) => out.push(with_attr(node("mspace", Vec::new()), "width", &format!("{}em", f64::from(*width) / 100.0))),
                Item::Pile(l) => out.push(pile(l)),
                Item::Matrix(columns, l) => out.push(matrix(*columns, l)),
                Item::Template(kind, parts) => match made(*kind, parts) {
                    Made::Parts(made) => out.extend(made),
                    Made::Scripts(sub, sup) => {
                        // It stands at what is before it.
                        while out.last().is_some_and(|e| e.name == "mspace") {
                            out.pop();
                        }
                        let base = out.pop().unwrap_or_else(|| node("mrow", Vec::new()));
                        out.push(match (sub.is_empty(), sup.is_empty()) {
                            (true, true) => base,
                            (false, true) => node("msub", vec![base, group(sub)]),
                            (true, false) => node("msup", vec![base, group(sup)]),
                            _ => node("msubsup", vec![base, group(sub), group(sup)]),
                        });
                    }
                },
            }
        }
        run.end(&mut out);
        out
    }

    /// The letters that stand in the list itself: a template's sign.
    fn sign(&self) -> String {
        self.0.iter().filter_map(|i| if let Item::Letter(l) = i { Some(l.c) } else { None }).collect()
    }
}

/// Letters that belong together, waiting for the end of their word or number.
#[derive(Default)]
struct Run {
    text: String,
    face: u8,
}

impl Run {
    fn letter(&mut self, l: &Letter, out: &mut Vec<Element>) {
        let word = l.c.is_alphabetic() || (l.c == ' ' && matches!(l.face, TEXT | FAR_EAST));
        // A number or a point in words is part of them, a sign of mathematics never; elsewhere those of every typeface belong together.
        let face = match l.face {
            TEXT | FAR_EAST if word || (self.face == TEXT && !self.text.is_empty() && !"=<>≤≥+−×÷±[]{}|/".contains(l.c)) => TEXT,
            FUNCTION if word => FUNCTION,
            _ => 0,
        };
        if face != self.face || !l.over.is_empty() || (word && face == 0) {
            self.end(out);
        }
        self.face = face;
        if word && face == 0 || !l.over.is_empty() {
            let one = leaf(if word { "mi" } else if l.c.is_ascii_digit() { "mn" } else { "mo" }, &l.c.to_string());
            let one = if l.variant.is_empty() { one } else { with_attr(one, "mathvariant", l.variant) };
            out.push(l.over.iter().fold(one, |e, sign| embellished(e, *sign)));
        } else {
            self.text.push(l.c);
        }
    }

    fn end(&mut self, out: &mut Vec<Element>) {
        let text = std::mem::take(&mut self.text);
        // Words: letters beside each other in one of them, unless that is a function's name and stands alone.
        let bare = text.trim();
        let start: String = bare.chars().take_while(|c| c.is_alphabetic()).collect();
        let words = bare.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() > 1) && !(is_function(&start) && bare.chars().all(|c| c.is_ascii_alphanumeric()));
        match self.face {
            _ if text.is_empty() => {}
            FUNCTION => out.push(leaf("mi", &text)),
            TEXT if words => out.push(leaf("mtext", &text)),
            _ => out.extend(signs(&text)),
        }
        self.face = 0;
    }
}

fn group(parts: Vec<Element>) -> Element {
    node("mrow", parts)
}

fn over(base: Element, sign: &str) -> Element {
    node("mover", vec![base, leaf("mo", sign)])
}

/// A letter with a sign over, under or through it.
fn embellished(e: Element, sign: u8) -> Element {
    let under = |sign: &str| node("munder", vec![e.clone(), leaf("mo", sign)]);
    let prime = |sign: &str| node("msup", vec![e.clone(), leaf("mo", sign)]);
    match sign {
        2 => over(e, "˙"),
        3 => over(e, "¨"),
        4 => over(e, "⋅⋅⋅"),
        24 => over(e, "⋅⋅⋅⋅"),
        5 => prime("′"),
        6 => prime("′′"),
        18 => prime("′′′"),
        7 => node("mmultiscripts", vec![e, node("mprescripts", Vec::new()), group(Vec::new()), leaf("mo", "‵")]),
        8 => over(e, "~"),
        9 => over(e, "^"),
        10 | 16 | 21..=23 => {
            let line = if sign == 16 { "horizontalstrike" } else { "updiagonalstrike" };
            with_attr(node("menclose", vec![e]), "notation", line)
        }
        11 => over(e, "→"),
        12 => over(e, "←"),
        13 => over(e, "↔"),
        14 => over(e, "⇀"),
        15 => over(e, "↼"),
        17 => over(e, "¯"),
        19 => over(e, "⌢"),
        20 => over(e, "⌣"),
        25 => under("."),
        26 => under(".."),
        27 => under("..."),
        28 => under("...."),
        29 => under("_"),
        30 => under("~"),
        31 => under("⌢"),
        32 => under("⌣"),
        33 => under("→"),
        34 => under("←"),
        35 => under("↔"),
        36 => under("⇀"),
        37 => under("↼"),
        _ => e,
    }
}

fn pile(l: &List) -> Element {
    node("mtable", l.lines().into_iter().map(|line| node("mtr", vec![node("mtd", line)])).collect())
}

fn matrix(columns: usize, l: &List) -> Element {
    let cells = l.lines();
    node("mtable", cells.chunks(columns.max(1)).map(|r| node("mtr", r.iter().map(|c| node("mtd", c.clone())).collect())).collect())
}

/// What a template gives: parts of the row, or scripts of what stands before it.
enum Made {
    Parts(Vec<Element>),
    Scripts(Vec<Element>, Vec<Element>),
}

/// What a template is, whichever version numbered it.
#[derive(Clone, Copy)]
enum Kind {
    /// The signs on the left and right.
    Fence(&'static str, &'static str),
    Root,
    Fraction,
    Slash,
    /// A line over or under, once or twice.
    Bar { under: bool, twice: bool },
    /// An arrow with a text over or under it.
    Arrow(&'static str, bool),
    /// A sign with limits beside it, or over and under it.
    /// The upper limit may be the only one with a place in the file.
    Big { sign: &'static str, limits: bool, upper: bool },
    Limit { upper: bool },
    /// A frame, or lines at some sides of it, in MathML's words.
    Frame(&'static str),
    /// A brace or bracket with a text beyond it.
    Brace { sign: &'static str, under: bool },
    Division,
    Script { before: bool, raised: bool },
    Dirac(bool, bool),
    /// A sign over or under all of it.
    Sign { sign: &'static str, under: bool },
    Strike(&'static str),
    Plain,
}

fn big(sign: &'static str, limits: bool) -> Kind {
    Kind::Big { sign, limits, upper: false }
}

/// The signs of the first eight templates.
const PAIRS: [(&str, &str); 8] = [("⟨", "⟩"), ("(", ")"), ("{", "}"), ("[", "]"), ("|", "|"), ("‖", "‖"), ("⌊", "⌋"), ("⌈", "⌉")];

/// A template of version 5: its variation is a set of bits.
fn kind_5(selector: u8, v: u16) -> Kind {
    let some = |on: u16, sign: &'static str| if v & on != 0 { sign } else { "" };
    match selector {
        s @ 0..=7 => Kind::Fence(some(1, PAIRS[s as usize].0), some(2, PAIRS[s as usize].1)),
        8 => Kind::Fence(some(1, "⟦"), some(2, "⟧")),
        9 => Kind::Fence(["(", ")", "[", "]"][usize::from(v & 3)], ["(", ")", "[", "]"][usize::from(v >> 4 & 3)]),
        10 => Kind::Root,
        11 => if v & 2 != 0 { Kind::Slash } else { Kind::Fraction },
        12 | 13 => Kind::Bar { under: selector == 12, twice: v & 1 != 0 },
        14 => {
            let sign = match (v & 3, v & 0x30) {
                (0, 0x10) => "←",
                (0, 0x30) => "↔",
                (0, _) => "→",
                (1, _) => "⇄",
                _ => "⇌",
            };
            Kind::Arrow(sign, v & 0xc == 8)
        }
        15 => {
            let signs = match v & 0xc {
                0 => ["∫", "∫", "∬", "∭"],
                // The way round.
                8 => ["∲", "∲", "∯", "∰"],
                0xc => ["∳", "∳", "∯", "∰"],
                _ => ["∮", "∮", "∯", "∰"],
            };
            big(signs[usize::from(v & 3)], v & 0x40 != 0)
        }
        s @ 16..=20 => big(["∑", "∏", "∐", "⋃", "⋂"][usize::from(s - 16)], v & 0x40 != 0),
        21 | 22 => Kind::Big { sign: "", limits: selector == 22, upper: false },
        23 => Kind::Limit { upper: false },
        24 | 25 => {
            let under = v & 1 == 0;
            Kind::Brace { sign: [["⏞", "⏟"], ["⎴", "⎵"]][usize::from(selector - 24)][usize::from(under)], under }
        }
        26 => Kind::Division,
        27..=29 => Kind::Script { before: v & 1 != 0, raised: selector == 28 },
        30 => Kind::Dirac(v & 1 != 0, v & 2 != 0),
        31 => {
            let sign = match (v & 3, v & 8 != 0) {
                (1, false) => "←",
                (3, _) => "↔",
                (1, true) => "↼",
                (_, true) => "⇀",
                _ => "→",
            };
            Kind::Sign { sign, under: v & 4 != 0 }
        }
        32 => Kind::Sign { sign: "~", under: false },
        33 => Kind::Sign { sign: "^", under: false },
        34 => Kind::Sign { sign: "⌢", under: false },
        35 => Kind::Sign { sign: "⎴", under: false },
        36 => Kind::Strike(if v & 1 != 0 { "horizontalstrike" } else { "updiagonalstrike" }),
        37 => Kind::Frame(match (v & 0x08 != 0, v & 0x10 != 0) {
            (true, true) => "box",
            (true, false) => "top",
            (false, true) => "bottom",
            _ => "left",
        }),
        _ => Kind::Plain,
    }
}

/// A template of the versions before it, whose variation is a number.
fn kind_3(selector: u8, v: u16) -> Kind {
    match selector {
        s @ 0..=7 => {
            let (left, right) = PAIRS[s as usize];
            Kind::Fence(if v == 2 { "" } else { left }, if v == 1 { "" } else { right })
        }
        8 => Kind::Fence("[", "["),
        9 => Kind::Fence("]", "]"),
        10 => Kind::Fence("]", "["),
        11 => Kind::Fence("[", ")"),
        12 => Kind::Fence("(", "]"),
        13 => Kind::Root,
        14 => Kind::Fraction,
        15 => Kind::Script { before: false, raised: v == 0 },
        16 | 17 => Kind::Bar { under: selector == 16, twice: v == 1 },
        s @ 18..=20 => Kind::Arrow(["←", "→", "↔"][usize::from(s - 18)], v == 1),
        21 => big(if v >= 3 { "∮" } else { "∫" }, false),
        22 => big(if v >= 2 { "∯" } else { "∬" }, false),
        23 => big(if v >= 2 { "∰" } else { "∭" }, false),
        24 => big(if v == 2 { "∮" } else { "∫" }, true),
        25 => big(if v == 0 { "∯" } else { "∬" }, true),
        26 => big(if v == 0 { "∰" } else { "∭" }, true),
        27 => Kind::Brace { sign: "⏞", under: false },
        28 => Kind::Brace { sign: "⏟", under: true },
        s @ 29..=38 => big(["∑", "∏", "∐", "⋃", "⋂"][usize::from((s - 29) / 2)], s % 2 == 1),
        39 => Kind::Limit { upper: v == 0 },
        40 => Kind::Division,
        41 => Kind::Slash,
        42 | 43 => Kind::Big { sign: "", limits: selector == 43, upper: v == 0 },
        44 => Kind::Script { before: true, raised: v == 0 },
        45 => Kind::Dirac(v != 2, v != 1),
        46 | 47 => Kind::Sign { sign: ["←", "→", "↔"][usize::from(v.min(2))], under: selector == 46 },
        48 => Kind::Sign { sign: "⌢", under: false },
        _ => Kind::Plain,
    }
}

/// What a template and its parts are.
fn made(kind: Kind, parts: &List) -> Made {
    let mut lines = parts.lines().into_iter();
    let mut next = || lines.next().unwrap_or_default();
    let mo = |sign: &str| leaf("mo", sign);
    Made::Parts(match kind {
        Kind::Fence(mut left, mut right) => {
            let shown: Vec<bool> = parts.0.iter().filter_map(|i| if let Item::Bracket(shown) = i { Some(*shown) } else { None }).collect();
            if let [on_left, on_right] = shown[..] {
                left = if on_left { left } else { "" };
                right = if on_right { right } else { "" };
            }
            let main = next();
            // Two lines under each other in round brackets are a binomial coefficient.
            let binomial = match &main[..] {
                [pile] if (left, right) == ("(", ")") && pile.name == "mtable" && holds_pile(parts) && pile.children.len() == 2 => {
                    Some(with_attr(node("mfrac", pile.element_children().map(|r| group(r.element_children().next().map(|c| c.element_children().cloned().collect()).unwrap_or_default())).collect()), "linethickness", "0"))
                }
                _ => None,
            };
            let mut out = Vec::new();
            out.extend((!left.is_empty()).then(|| mo(left)));
            match binomial {
                Some(b) => out.push(b),
                None => out.extend(main),
            }
            out.extend((!right.is_empty()).then(|| mo(right)));
            out
        }
        Kind::Root => {
            let (of, index) = (next(), next());
            vec![if index.is_empty() { node("msqrt", of) } else { node("mroot", vec![group(of), group(index)]) }]
        }
        Kind::Fraction => vec![node("mfrac", vec![group(next()), group(next())])],
        Kind::Slash => {
            let (a, b) = (next(), next());
            // The slash alone would not say where parts of more than one sign begin and end.
            if a.len() > 1 || b.len() > 1 {
                vec![node("mfrac", vec![group(a), group(b)])]
            } else {
                a.into_iter().chain([mo("/")]).chain(b).collect()
            }
        }
        Kind::Bar { under, twice } => {
            let line = |e| if under { node("munder", vec![e, mo("_")]) } else { over(e, "¯") };
            let once = line(group(next()));
            vec![if twice { line(once) } else { once }]
        }
        Kind::Arrow(sign, under) => {
            let (first, second) = (next(), next());
            vec![match (under, second.is_empty()) {
                (false, true) => node("mover", vec![mo(sign), group(first)]),
                (true, true) => node("munder", vec![mo(sign), group(first)]),
                (true, false) if first.is_empty() => node("munder", vec![mo(sign), group(second)]),
                _ => node("munderover", vec![mo(sign), group(second), group(first)]),
            }]
        }
        Kind::Big { sign, limits, upper } => {
            let main = next();
            let (mut low, mut high) = (next(), next());
            // An upper limit alone, where the lower one's place is not in the file.
            if upper && parts.places() == 2 {
                std::mem::swap(&mut low, &mut high);
            }
            // A sign of the writer's own stands in the list, or in a line after the limits.
            let sign = match (sign, parts.sign()) {
                ("", own) if own.is_empty() => group(next()),
                ("", own) => group(signs(&own)),
                _ => mo(sign),
            };
            let names = if limits { ["munder", "mover", "munderover"] } else { ["msub", "msup", "msubsup"] };
            let sign = match (low.is_empty(), high.is_empty()) {
                (true, true) => sign,
                (false, true) => node(names[0], vec![sign, group(low)]),
                (true, false) => node(names[1], vec![sign, group(high)]),
                _ => node(names[2], vec![sign, group(low), group(high)]),
            };
            std::iter::once(sign).chain(main).collect()
        }
        Kind::Limit { upper } => {
            let (main, mut low, mut high) = (group(next()), next(), next());
            if upper && high.is_empty() {
                std::mem::swap(&mut low, &mut high);
            }
            vec![match (low.is_empty(), high.is_empty()) {
                (true, true) => main,
                (false, true) => node("munder", vec![main, group(low)]),
                (true, false) => node("mover", vec![main, group(high)]),
                _ => node("munderover", vec![main, group(low), group(high)]),
            }]
        }
        Kind::Brace { sign, under } => {
            let (main, note) = (next(), next());
            let side = if under { "munder" } else { "mover" };
            let braced = node(side, vec![group(main), mo(sign)]);
            vec![if note.is_empty() { braced } else { node(side, vec![braced, group(note)]) }]
        }
        Kind::Division => {
            let (of, result) = (next(), next());
            let of = with_attr(node("menclose", of), "notation", "longdiv");
            vec![if result.is_empty() { of } else { node("mover", vec![of, group(result)]) }]
        }
        Kind::Script { before, raised } => {
            let (first, second) = (next(), next());
            let alone = parts.places() < 2;
            // One place alone is the one the template is for: the upper one of 28, and of version 3's first variation.
            let (sub, sup) = if alone && raised { (second, first) } else { (first, second) };
            if before {
                let empty = node("mrow", Vec::new());
                return Made::Parts(vec![node("mmultiscripts", vec![empty, node("mprescripts", Vec::new()), group(sub), group(sup)])]);
            }
            return Made::Scripts(sub, sup);
        }
        Kind::Dirac(left, right) => {
            let (bra, ket) = (next(), next());
            // One side alone may be the only place in the file.
            let (bra, ket) = if !left && ket.is_empty() { (ket, bra) } else { (bra, ket) };
            let mut out = Vec::new();
            if left {
                out.push(mo("⟨"));
                out.extend(bra);
            }
            out.push(mo("|"));
            if right {
                out.extend(ket);
                out.push(mo("⟩"));
            }
            out
        }
        Kind::Sign { sign, under } => vec![node(if under { "munder" } else { "mover" }, vec![group(next()), mo(sign)])],
        Kind::Frame(line) | Kind::Strike(line) => vec![with_attr(node("menclose", next()), "notation", line)],
        Kind::Plain => next(),
    })
}

/// Whether the first part is lines under each other and nothing more.
fn holds_pile(parts: &List) -> bool {
    fn only(l: &List) -> bool {
        let mut shown = l.0.iter().filter(|i| !matches!(i, Item::Line(None) | Item::Room(_)));
        match (shown.next(), shown.next()) {
            (Some(Item::Pile(_)), None) => true,
            (Some(Item::Line(Some(l))), None) => only(l),
            _ => false,
        }
    }
    match parts.0.iter().find(|i| matches!(i, Item::Line(_) | Item::Pile(_))) {
        Some(Item::Pile(_)) => true,
        Some(Item::Line(Some(l))) => only(l),
        _ => false,
    }
}

/// The sign at a place of the Symbol font.
fn symbol(place: u8) -> Option<char> {
    const LOW: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_¯αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
    const HIGH: &str = "ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…|—↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊⟨®©™∑";
    match place {
        0x20..=0x7e => LOW.chars().nth(usize::from(place - 0x20)),
        0xa1..=0xe5 => HIGH.chars().nth(usize::from(place - 0xa1)),
        0xf1 => Some('⟩'),
        0xf2 => Some('∫'),
        _ => None,
    }
}

/// The sign at a place of the MT Extra font.
fn extra(place: u8) -> Option<char> {
    const PLACES: &[(u8, char)] = &[
        (58, '∼'), (59, '≃'), (60, '⊲'), (61, '≪'), (62, '⊳'), (63, '≫'), (66, '≐'), (67, '∐'), (68, 'ƛ'), (73, '⋂'), (75, '…'), (76, '⋯'), (77, '⋮'),
        (78, '⋰'), (79, '⋱'), (81, '∵'), (85, '⋃'), (97, '↦'), (98, '↕'), (99, '⇕'), (102, '≻'), (104, 'ℏ'), (108, 'ℓ'), (109, '∓'), (111, '∘'), (112, '≺'),
    ];
    PLACES.iter().find(|(p, _)| *p == place).map(|(_, c)| *c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version 3 equation as LibreOffice writes it, from its records in hexadecimal.
    fn old(records: &str) -> String {
        let d: Vec<u8> = "03 01 01 03 00 0a 01 0a 01".split(' ').chain(records.split(' ')).chain(["00", "00"]).map(|h| u8::from_str_radix(h, 16).unwrap()).collect();
        latex(&d).unwrap_or_default()
    }

    #[test]
    fn equation_editor_objects_keep_all_their_parts() {
        // A sum from i = 1 to n.
        let sum = "03 1d 01 00 01 02 83 69 00 00 0b 01 02 83 69 00 02 83 3d 00 02 81 31 00 00 01 02 83 6e 00 00 0d 02 86 11 22 00";
        assert_eq!(old(sum), "\\sum _{i=1}^{n}i");
        // An integral with its limits beside it, the sign given only by the template.
        assert_eq!(old("03 15 02 00 01 02 83 78 00 00 01 02 81 30 00 00 01 02 81 31 00 00 00"), "\\int_{0}^{1}x");
        let cells = "05 00 00 00 02 02 00 00 01 02 83 61 00 00 01 02 83 62 00 00 11 01 02 83 64 00 00 00";
        assert_eq!(old(&format!("03 03 00 00 01 {cells} 00 02 96 5b 00 02 96 5d 00 00")), "\\left[\\begin{array}{cc}a & b\\\\ {} & d\\end{array}\\right]");
        assert_eq!(old("03 01 00 00 01 04 02 01 01 02 83 6e 00 00 01 02 83 6b 00 00 00 00 02 96 28 00 02 96 29 00 00"), "\\binom{n}{k}");
        assert_eq!(old("03 0d 01 00 01 02 83 78 00 00 01 02 83 6e 00 00 00"), "\\sqrt[{n}]{x}");
        assert_eq!(old("02 83 78 00 03 0f 02 00 0b 01 02 83 69 00 00 01 02 81 32 00 00 00"), "x_{i}^{2}");
        // Dotted letters, whose list LibreOffice ends twice, and a word.
        assert_eq!(old("22 83 78 00 06 02 00 00 02 81 73 00 02 81 69 00 02 81 6e 00 02 83 79 00"), "\\dot{x}\\sin y");
        // A Greek letter by its place in the Symbol font.
        assert_eq!(old("02 84 61 00 02 86 a3 00 02 88 33 00 02 88 2e 00 02 88 35 00"), old("02 84 b1 03 02 86 64 22 02 88 33 00 02 88 2e 00 02 88 35 00"));
    }

    #[test]
    fn mathtype_objects_keep_all_their_parts() {
        let of = |records: &[u8]| {
            let mut d = b"\x05\x01\x00\x06\x09DSMT6\0\x01".to_vec();
            // A font, the preferences and a colour, which show nothing.
            d.extend(b"\x13WinAllCodePages\0\x11\x05Times New Roman\0\x12\x00\x01\x21\x2f\x02\x45\x0f\x20\xf0\x02\x00\x01\x00\x0f\x01\x0a\x01\x00");
            d.extend(records);
            d.extend([0, 0]);
            latex(&d).unwrap_or_default()
        };
        let line = |c: u8| vec![1, 0, 2, 0, 0x83, c, 0, 0];
        let sum = [vec![3, 0, 16, 0x70, 0], line(b'i'), line(b'j'), line(b'n'), vec![2, 4, 0x86, 0x11, 0x22, 0xe5, 0]].concat();
        assert_eq!(of(&sum), "\\sum _{j}^{n}i");
        // A part left empty, a letter moved a little, and one that only its font's place tells.
        assert_eq!(of(&[vec![2, 0, 0x83, b'x', 0, 3, 0, 28, 0, 0, 11, 1, 1], line(b'2'), vec![0, 10]].concat()), "x^{2}");
        assert_eq!(of(&[2, 8, 130, 128, 0x83, b'x', 0, 2, 0x24, 0x84, 0x61]), "xα");
        // A sum whose sign stands in a line after its limits, and the loops that go one way round.
        let own = [vec![3, 0, 22, 0x70, 0, 1, 1, 11], line(b'i'), line(b'n'), vec![13, 1, 0, 2, 4, 0x86, 0x11, 0x22, 0xe5, 0, 0]].concat();
        assert_eq!(of(&own), "\\sum _{i}^{n}");
        for (variation, sign) in [(0x09, "∲a"), (0x0d, "∳a"), (0x05, "\\oint a")] {
            assert_eq!(of(&[vec![3, 0, 15, variation, 0], line(b'a'), vec![0]].concat()), sign);
        }
        // Lines at the sides, and a letter of a Fraktur font of the equation's own (the second font).
        assert_eq!(of(&[vec![3, 0, 37, 0x0a, 0], line(b'a'), vec![0]].concat()), "\\overline{a}");
        assert_eq!(of(&[&b"\x11\x05Euclid Fraktur\0\x08\x02\0"[..], &[2, 4, 0x7f, 0x0c, 0xf0, 0x4d]].concat()), "\\mathfrak{M}");
        // Words begin with their space and end at a sign; room at the end of a script is none.
        let text = |t: &[u8]| t.iter().flat_map(|c| [2, 0, 0x81, *c, 0]).collect::<Vec<u8>>();
        assert_eq!(of(&text(b"m = big  one [k]")), "m\\ =\\text{ big one }[k]");
        assert_eq!(of(&[vec![2, 0, 0x83, b'x', 0, 3, 0, 28, 0, 0, 11, 1, 1, 1, 0], text(b"2 "), vec![0, 0, 10]].concat()), "x^{2}");
        // Vectors, a bracket of its own on each side, and the end of a file cut off.
        assert_eq!(of(&[vec![3, 0, 31, 2, 0], line(b'v'), vec![0]].concat()), "\\vec{v}");
        assert_eq!(of(&[vec![3, 0, 9, 0x12, 0], line(b'a'), vec![0]].concat()), "[a)");
        assert_eq!(of(&[vec![3, 0, 11, 0, 0], line(b'a')].concat()), "\\frac{a}{}");
        assert_eq!(latex(b""), None);
        // Lines and roots in each other without an end.
        assert_eq!(latex(&[&[3, 1, 1, 3, 0][..], &[1; 4000]].concat()), None);
        assert_eq!(latex(&[&[3, 1, 1, 3, 0][..], &[3, 13, 0, 0, 1].repeat(4000)].concat()), None);
        assert_eq!(latex(&[&[3, 1, 1, 3, 0][..], &[3, 15, 0, 0, 1].repeat(4000)].concat()), None);
    }
}
