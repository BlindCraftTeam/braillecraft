//! The lists of an RTF file. wordcraft-formats reads of a list only whether it is numbered and its level, so each item
//! would count from one in a way of its own. Here the file's list tables are read, the items are counted as they say,
//! and a mark is put at the start of each item's text, by which the import (doc_import) finds its number and level.

use std::collections::{HashMap, HashSet};
use wordcraft_doc::numbering::{AbstractNum, Counters, Level, Num, Numbering};
use wordcraft_doc::section::NumFormat;

/// An item's number or bullet (empty for a paragraph that goes on in an item) and its level from 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub label: String,
    pub level: u8,
}

#[derive(Debug, Default)]
pub struct Items {
    mark: String,
    items: Vec<Item>,
}

impl Items {
    /// The item whose mark is in the text.
    pub fn of(&self, text: &str) -> Option<&Item> {
        self.next(text).map(|(_, n, _)| &self.items[n])
    }

    /// The first mark: its place, its item's place and its length.
    fn next(&self, text: &str) -> Option<(usize, usize, usize)> {
        if self.items.is_empty() {
            return None;
        }
        let at = text.find(&self.mark)?;
        let rest = &text[at + self.mark.len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let n = rest[..digits].parse().ok().filter(|&n| n < self.items.len() && rest[digits..].starts_with('n'))?;
        Some((at, n, self.mark.len() + digits + 1))
    }

    /// The text without its marks.
    pub fn without(&self, text: String) -> String {
        let mut out = text;
        while let Some((at, _, len)) = self.next(&out) {
            out.replace_range(at..at + len, "");
        }
        out
    }
}

/// What a group's text is for.
#[derive(Clone, Copy, Default, PartialEq)]
enum Place {
    #[default]
    Text,
    Skip,
    Styles,
    Lists,
    /// The text of a list level.
    Form,
    Overrides,
    /// The number the program that wrote the file put before the item.
    Written,
}

#[derive(Clone, Default)]
struct State {
    place: Place,
    list: i64,
    level: u8,
    style: i64,
    /// The left margin.
    left: i64,
    /// The bytes that stand for a \u character where it cannot be shown.
    fallback: usize,
    /// The paragraph around a header or note, begun or not.
    outer: Option<bool>,
}

#[derive(Default)]
struct Reader {
    numbering: Numbering,
    /// The abstract list of each list id, and the list of each \ls number.
    ids: HashMap<i64, u32>,
    lists: HashMap<i64, u32>,
    levels: Vec<Level>,
    own: Vec<(u8, Level)>,
    starts: Vec<(u8, u32)>,
    override_id: i64,
    override_level: i64,
    override_start: bool,
    counters: Counters,
    /// The styles for the items of lists, and the style being read.
    styles: HashSet<i64>,
    style: (i64, String),
    form: Vec<u32>,
    written: String,
    /// The level of the paragraph before, when it lies in a list.
    before: Option<u8>,
    /// The left margins of the items at each level of the list around.
    lefts: [i64; 9],
    items: Vec<Item>,
}

/// The file with a mark at the start of each item's text, and the items.
pub fn mark(bytes: &[u8]) -> (Vec<u8>, Items) {
    let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
    if !has(b"\\ls") && !has(b"\\pntext") {
        return (bytes.to_vec(), Items::default());
    }
    let mark = (0..).map(|n| format!("zql{}z", "x".repeat(n))).find(|m| !has(m.as_bytes())).unwrap_or_default();
    let mut r = Reader::default();
    let mut out = Vec::with_capacity(bytes.len() + 256);
    let mut stack: Vec<State> = Vec::new();
    let mut st = State { fallback: 1, ..State::default() };
    let mut begun = false;
    let mut i = 0;
    while i < bytes.len() {
        let from = i;
        // The character the token stands for, if any.
        let mut text: Option<u32> = None;
        match bytes[i] {
            b'{' => {
                i += 1;
                stack.push(st.clone());
                st.outer = None;
            }
            b'}' => {
                i += 1;
                if let Some(around) = st.outer.take() {
                    begun = around;
                }
                let was = st.place;
                st = stack.pop().unwrap_or_default();
                r.group_end(was, st.place);
            }
            b'\r' | b'\n' => i += 1,
            b'\\' => {
                i += 1;
                match bytes.get(i) {
                    Some(c) if c.is_ascii_alphabetic() => {
                        let end = i + bytes[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
                        let word = std::str::from_utf8(&bytes[i..end]).unwrap_or_default();
                        let sign = usize::from(bytes.get(end) == Some(&b'-'));
                        let digits = bytes[end + sign..].iter().take_while(|c| c.is_ascii_digit()).count();
                        let number = if digits > 0 { std::str::from_utf8(&bytes[end..end + sign + digits]).ok().and_then(|n| n.parse::<i64>().ok()) } else { None };
                        i = if digits > 0 { end + sign + digits } else { end };
                        i += usize::from(bytes.get(i) == Some(&b' '));
                        match word {
                            "bin" => i = (i + number.unwrap_or(0).max(0) as usize).min(bytes.len()),
                            "u" => {
                                let n = number.unwrap_or(0);
                                text = Some(if n < 0 { n + 65536 } else { n } as u32);
                                for _ in 0..st.fallback {
                                    match bytes.get(i) {
                                        Some(b'\\') if bytes.get(i + 1) == Some(&b'\'') => i = (i + 4).min(bytes.len()),
                                        Some(b'\\' | b'{' | b'}') | None => break,
                                        Some(_) => i += 1,
                                    }
                                }
                            }
                            "tab" | "line" | "emdash" | "endash" | "bullet" | "lquote" | "rquote" | "ldblquote" | "rdblquote" => text = Some(u32::from(b' ')),
                            "header" | "headerl" | "headerr" | "headerf" | "footer" | "footerl" | "footerr" | "footerf" | "footnote" | "annotation" if st.place == Place::Text => {
                                st.outer = Some(begun);
                                begun = false;
                            }
                            "par" | "sect" | "cell" | "nestcell" if st.place == Place::Text => {
                                if !begun {
                                    r.before = None;
                                }
                                begun = false;
                                r.written.clear();
                            }
                            _ => r.word(word, number, &mut st),
                        }
                    }
                    Some(b'\'') => {
                        let byte = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                        i = (i + 3).min(bytes.len());
                        text = byte.map(u32::from);
                    }
                    Some(b'*') => {
                        i += 1;
                        // The list tables are of this kind too.
                        if st.place == Place::Text {
                            st.place = Place::Skip;
                        }
                    }
                    Some(c) => {
                        i += 1;
                        text = Some(u32::from(*c));
                    }
                    None => {}
                }
            }
            c => {
                i += 1;
                text = Some(u32::from(c));
            }
        }
        if let Some(c) = text {
            match st.place {
                Place::Text if !begun => {
                    begun = true;
                    if let Some(item) = r.item(&st) {
                        r.before = Some(item.level);
                        out.extend_from_slice(format!("{mark}{}n", r.items.len()).as_bytes());
                        r.items.push(item);
                    } else {
                        r.before = None;
                    }
                    r.written.clear();
                }
                Place::Form => r.form.push(c),
                Place::Written => r.written.extend(windows(c)),
                Place::Styles => r.style.1.extend(windows(c)),
                _ => {}
            }
        }
        out.extend_from_slice(&bytes[from..i]);
    }
    (out, Items { mark, items: r.items })
}

/// A byte's character on code page 1252; anything above is a character already.
fn windows(c: u32) -> Option<char> {
    match u8::try_from(c) {
        Ok(b) => encoding_rs::WINDOWS_1252.decode_without_bom_handling(&[b]).0.chars().next(),
        Err(_) => char::from_u32(c),
    }
}

/// A bullet of a symbol font, or the round "o" of Courier New, as one every font has.
fn bullet(text: &str) -> String {
    if text.trim() == "o" {
        return "\u{2022}".into();
    }
    text.chars().map(|c| if c == '\u{b7}' || ('\u{e000}'..='\u{f8ff}').contains(&c) { '\u{2022}' } else { c }).collect()
}

impl Reader {
    fn word(&mut self, word: &str, number: Option<i64>, st: &mut State) {
        let n = number.unwrap_or(0);
        match word {
            "uc" => st.fallback = n.clamp(0, 9) as usize,
            "stylesheet" => st.place = Place::Styles,
            "listtable" => st.place = Place::Lists,
            "listoverridetable" => st.place = Place::Overrides,
            "leveltext" if matches!(st.place, Place::Lists | Place::Overrides) => {
                st.place = Place::Form;
                self.form.clear();
            }
            "levelnumbers" | "listname" | "liststylename" => st.place = Place::Skip,
            "pntext" | "listtext" if st.place == Place::Text => {
                st.place = Place::Written;
                self.written.clear();
            }
            "fonttbl" | "colortbl" | "info" | "pict" | "object" | "nonshppict" | "fldinst" | "xe" | "tc" | "txe" | "pn" | "pnseclvl" | "bkmkstart" | "bkmkend" | "do" | "sp" => {
                st.place = Place::Skip;
            }
            _ => match st.place {
                Place::Text => match word {
                    "pard" => (st.list, st.level, st.style, st.left) = (0, 0, 0, 0),
                    "ls" => st.list = n,
                    "ilvl" => st.level = n.clamp(0, 8) as u8,
                    "s" => st.style = n,
                    "li" | "lin" => st.left = n,
                    _ => {}
                },
                Place::Styles if word == "s" => self.style = (n, String::new()),
                Place::Lists | Place::Overrides => self.table_word(word, n),
                _ => {}
            },
        }
    }

    fn table_word(&mut self, word: &str, n: i64) {
        if word == "listlevel" {
            if self.levels.len() < 9 {
                self.levels.push(Level { text: String::new(), ..Level::default() });
            }
            return;
        }
        match (word, self.levels.last_mut()) {
            ("list", _) => self.levels.clear(),
            ("levelnfc" | "levelnfcn", Some(l)) => {
                l.format = match n {
                    1 => NumFormat::UpperRoman,
                    2 => NumFormat::LowerRoman,
                    3 => NumFormat::UpperLetter,
                    4 => NumFormat::LowerLetter,
                    5 => NumFormat::Ordinal,
                    6 => NumFormat::CardinalText,
                    7 => NumFormat::OrdinalText,
                    22 => NumFormat::DecimalZero,
                    23 => NumFormat::Bullet,
                    255 => NumFormat::None,
                    _ => NumFormat::Decimal,
                }
            }
            ("levelstartat", level) => {
                let start = n.clamp(0, 32767) as u32;
                if self.override_start {
                    self.starts.push((self.override_level.clamp(0, 8) as u8, start));
                    self.override_start = false;
                } else if let Some(l) = level {
                    l.start = start;
                }
            }
            ("levelnorestart", Some(l)) => l.restart = n != 1,
            ("levellegal", Some(l)) => l.legal = n == 1,
            ("listid", _) => self.override_id = n,
            ("listoverride", _) => {
                self.levels.clear();
                self.own.clear();
                self.starts.clear();
                (self.override_level, self.override_start) = (-1, false);
            }
            ("lfolevel", _) => {
                self.keep_level();
                self.override_level += 1;
            }
            ("listoverridestartat", _) => self.override_start = true,
            ("ls", _) => {
                self.keep_level();
                if let Some(&abstract_id) = self.ids.get(&self.override_id) {
                    let id = self.numbering.nums.len() as u32 + 1;
                    self.numbering.nums.push(Num { id, abstract_id, start_overrides: std::mem::take(&mut self.starts), level_overrides: std::mem::take(&mut self.own) });
                    self.lists.insert(n, id);
                }
            }
            _ => {}
        }
    }

    /// The level an override has of its own.
    fn keep_level(&mut self) {
        if let Some(l) = self.levels.pop() {
            self.own.push((self.override_level.clamp(0, 8) as u8, l));
        }
    }

    fn group_end(&mut self, was: Place, now: Place) {
        match (was, now) {
            (Place::Form, Place::Lists | Place::Overrides) => {
                // Its length, its characters (0 to 8 the number of that level) and a semicolon.
                let form = std::mem::take(&mut self.form);
                let length = form.first().map_or(0, |&n| n as usize);
                if let Some(l) = self.levels.last_mut() {
                    let text = form.iter().skip(1).take(length);
                    l.text = text.map(|&c| if c < 9 { format!("%{}", c + 1) } else { windows(c).map(String::from).unwrap_or_default() }).collect();
                    if l.format == NumFormat::Bullet {
                        l.text = bullet(&l.text);
                    }
                }
            }
            (Place::Lists, Place::Lists) if self.override_id != 0 && !self.levels.is_empty() => {
                // The end of a list: its id is its last word but its name.
                let id = self.numbering.abstracts.len() as u32;
                self.numbering.abstracts.push(AbstractNum { id, levels: std::mem::take(&mut self.levels), ..Default::default() });
                self.ids.insert(std::mem::take(&mut self.override_id), id);
            }
            (Place::Styles, Place::Styles) => {
                let (number, name) = std::mem::take(&mut self.style);
                if name.trim_start().to_ascii_lowercase().starts_with("list") {
                    self.styles.insert(number);
                }
            }
            _ => {}
        }
    }

    fn item(&mut self, st: &State) -> Option<Item> {
        let level = st.level;
        if self.before.is_none() {
            self.lefts = [0; 9];
        }
        if st.list != 0 {
            self.lefts[usize::from(level)] = st.left;
        }
        if let Some(&num) = self.lists.get(&st.list) {
            if let Some((label, _)) = self.counters.next_label(&self.numbering, num, level) {
                return Some(Item { label, level });
            }
            return Some(Item { label: String::new(), level });
        }
        let written = self.written.trim();
        if !written.is_empty() {
            return Some(Item { label: bullet(written), level });
        }
        // A paragraph in a style for lists, without a number, goes on in the item before it.
        let before = self.before.filter(|_| st.style != 0 && self.styles.contains(&st.style))?;
        // It stands under the text of the item it goes on in.
        let level = (0..=before).rev().find(|&l| st.left > 0 && self.lefts[usize::from(l)] == st.left).unwrap_or(before);
        Some(Item { label: String::new(), level })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLES: &str = "{\\stylesheet{\\s0 Normal;}{\\s34 List Paragraph;}}{\\*\\listtable{\\list\\listtemplateid1{\\listlevel\\levelnfc0\\levelstartat3{\\leveltext\\leveltemplateid7\\'02\\'00.;}{\\levelnumbers\\'01;}}{\\listlevel\\levelnfc4\\levelstartat1{\\leveltext\\'03(\\'01);}{\\levelnumbers\\'02;}}{\\listname x;}\\listid77}{\\list{\\listlevel\\levelnfc23{\\leveltext\\'01\\u-3913 ?;}{\\levelnumbers;}}\\listid78}}{\\*\\listoverridetable{\\listoverride\\listid77\\listoverridecount0\\ls1}{\\listoverride\\listid78\\listoverridecount0\\ls2}{\\listoverride\\listid77\\listoverridecount1{\\lfolevel\\listoverridestartat\\levelstartat9}\\ls3}}";

    fn labels(body: &str) -> Vec<(String, u8)> {
        let (_, items) = mark(format!("{{\\rtf1{TABLES}{body}}}").as_bytes());
        items.items.into_iter().map(|i| (i.label, i.level)).collect()
    }

    #[test]
    fn items_count_as_the_tables_say() {
        let got = labels(
            "\\pard plain\\par\\pard\\ls1\\li720{\\listtext 3.\\tab}Mix\\par\\ls1\\ilvl1\\li1440 fine\\par coarse\\par\\pard\\s34\\li720 then stir\\par\\pard\\ls1 Bake\\par\\pard\\ls2 dot\\par\\pard\\ls3 nine\\par\\pard\\s34\\par\\pard\\s34 alone\\par",
        );
        let want = [("3.", 0), ("(a)", 1), ("(b)", 1), ("", 0), ("4.", 0), ("\u{2022}", 0), ("9.", 0)];
        assert_eq!(got, want.map(|(l, n)| (l.to_string(), n)));
    }

    #[test]
    fn numbers_written_before_the_text() {
        assert_eq!(labels("\\pard{\\pntext\\f1\\'B7\\tab}{\\*\\pn\\pnlvlblt}one\\par{\\pntext 2)\\tab}two\\par three\\par"), [("\u{2022}".to_string(), 0), ("2)".to_string(), 0)]);
    }

    #[test]
    fn marks_go_again() {
        let (out, items) = mark(format!("{{\\rtf1{TABLES}\\pard\\ls1 Mix\\par}}").as_bytes());
        assert!(String::from_utf8(out).unwrap().contains("\\ls1 zqlz0nMix"));
        assert_eq!(items.of("zqlz0nMix").map(|i| i.label.as_str()), Some("3."));
        assert_eq!(items.without("a zqlz0nMix zqlz9n".into()), "a Mix zqlz9n");
    }
}
