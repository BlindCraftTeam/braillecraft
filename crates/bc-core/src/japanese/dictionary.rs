//! The Japanese dictionary (tables/japanese/words.dic, made by tools/japanese/build_dictionary.py) and the reading of a
//! text by it: of all the ways to cut the text into the dictionary's words, the one whose words and whose neighbours
//! cost least, as MeCab does with the same data.

use std::io::Read;

/// A word of a text, with what the dictionary says of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Word {
    /// Where it stands in the text, in characters.
    pub start: usize,
    pub end: usize,
    /// As it is written in the text.
    pub written: String,
    /// The part of speech, its three finer classes, the kind of inflection and the inflected form.
    pub speech: [String; 6],
    /// The base form.
    pub base: String,
    /// The reading as kana spell it, and as it sounds. Both are empty for a word the dictionary does not have.
    pub kana: String,
    pub sound: String,
    /// The reading as braille writes it, for the words that have one of their own.
    pub braille: String,
    /// Whether the dictionary does not have the word.
    pub unknown: bool,
}

struct Unknown {
    kind: u16,
    class: u16,
    cost: i32,
    speech: usize,
}

pub struct Dictionary {
    costs: Vec<i16>,
    classes: usize,
    speech: Vec<[String; 6]>,
    unknown: Vec<Unknown>,
    text: String,
    /// Where each word's line begins, and the end of the text.
    lines: Vec<u32>,
}

/// The kinds of character an unknown word is made of, as bits: char.def of the dictionary.
mod kind {
    pub const DEFAULT: u16 = 1;
    pub const SPACE: u16 = 2;
    pub const KANJI: u16 = 4;
    pub const SYMBOL: u16 = 8;
    pub const NUMERIC: u16 = 16;
    pub const ALPHA: u16 = 32;
    pub const HIRAGANA: u16 = 64;
    pub const KATAKANA: u16 = 128;
    pub const KANJINUMERIC: u16 = 256;
    pub const GREEK: u16 = 512;
    pub const CYRILLIC: u16 = 1024;
}

const KINDS: [(&str, u16); 11] = [
    ("DEFAULT", kind::DEFAULT),
    ("SPACE", kind::SPACE),
    ("KANJI", kind::KANJI),
    ("SYMBOL", kind::SYMBOL),
    ("NUMERIC", kind::NUMERIC),
    ("ALPHA", kind::ALPHA),
    ("HIRAGANA", kind::HIRAGANA),
    ("KATAKANA", kind::KATAKANA),
    ("KANJINUMERIC", kind::KANJINUMERIC),
    ("GREEK", kind::GREEK),
    ("CYRILLIC", kind::CYRILLIC),
];

/// A character's first kind and all its kinds.
fn kinds(c: char) -> (u16, u16) {
    use kind::*;
    let one = match c as u32 {
        0x4e00 | 0x4e8c | 0x4e09 | 0x56db | 0x4e94 | 0x516d | 0x4e03 | 0x516b | 0x4e5d | 0x5341 | 0x767e | 0x5343 | 0x4e07 | 0x5104 | 0x5146 => {
            return (KANJINUMERIC, KANJINUMERIC | KANJI)
        }
        0x3007 => return (SYMBOL, SYMBOL | KANJINUMERIC),
        0x20 | 0xd0 | 0x09..=0x0b => SPACE,
        0x30..=0x39 | 0xff10..=0xff19 | 0x2070..=0x209f | 0x2150..=0x218f => NUMERIC,
        0x41..=0x5a | 0x61..=0x7a | 0xc0..=0x236 | 0x1e00..=0x1ef9 | 0xff21..=0xff3a | 0xff41..=0xff5a => ALPHA,
        0x400..=0x50f => CYRILLIC,
        0x374..=0x3fb => GREEK,
        0x3041..=0x309f => HIRAGANA,
        0x30a1..=0x30ff | 0x31f0..=0x31ff | 0xff66..=0xff9f => KATAKANA,
        0x2e80..=0x2fd5 | 0x3005 | 0x3400..=0x4db5 | 0x4e01..=0x9fa5 | 0xf900..=0xfa6a => KANJI,
        0x21..=0x7e | 0xa1..=0xbf | 0x2000..=0x2bff | 0x3000..=0x303f | 0x3200..=0x33ff | 0xfe30..=0xfe6b | 0xff01..=0xffef => SYMBOL,
        _ => DEFAULT,
    };
    (one, one)
}

/// How a kind makes unknown words: beside the dictionary's own, of a whole run, and of one to so many characters.
fn making(first: u16) -> (bool, bool, usize) {
    match first {
        kind::DEFAULT | kind::SPACE => (false, true, 0),
        kind::KANJI => (false, false, 2),
        kind::HIRAGANA => (false, true, 2),
        kind::KATAKANA => (true, true, 2),
        _ => (true, true, 0),
    }
}

/// The longest run MeCab makes one unknown word of, counted after its first character.
const LONGEST_RUN: usize = 24;

struct Node {
    start: usize,
    end: usize,
    class: usize,
    total: i32,
    before: usize,
    /// The word's line, or the unknown word's part of speech.
    line: Result<usize, usize>,
}

impl Dictionary {
    pub fn read(file: &[u8]) -> Result<Dictionary, String> {
        let mut all = Vec::new();
        flate2::read::ZlibDecoder::new(file).read_to_end(&mut all).map_err(|e| e.to_string())?;
        let mut rest = all.as_slice();
        let mut part = || -> Result<&[u8], String> {
            let (n, after) = rest.split_first_chunk::<4>().ok_or("the dictionary is cut short")?;
            let n = u32::from_le_bytes(*n) as usize;
            let part = after.get(..n).ok_or("the dictionary is cut short")?;
            rest = &after[n..];
            Ok(part)
        };
        let costs: Vec<i16> = part()?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let classes = costs.len().isqrt();
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).map_err(|e| e.to_string());
        let speech: Vec<[String; 6]> = text(part()?)?
            .lines()
            .map(|l| {
                let mut fields = l.split('\t').map(String::from);
                std::array::from_fn(|_| fields.next().unwrap_or_default())
            })
            .collect();
        let mut unknown = Vec::new();
        for line in text(part()?)?.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let [name, class, cost, of] = f[..] else { return Err(format!("the dictionary's line \"{line}\"")) };
            let kind = KINDS.iter().find(|k| k.0 == name).ok_or_else(|| format!("the dictionary's kind \"{name}\""))?.1;
            let number = |s: &str| s.parse::<i32>().map_err(|e| format!("{line}: {e}"));
            unknown.push(Unknown { kind, class: number(class)? as u16, cost: number(cost)?, speech: number(of)? as usize });
        }
        let text = text(part()?)?;
        let mut lines = vec![0];
        lines.extend(text.bytes().enumerate().filter(|(_, b)| *b == b'\n').map(|(i, _)| i as u32 + 1));
        lines.push(text.len() as u32 + 1);
        Ok(Dictionary { costs, classes, speech, unknown, text, lines })
    }

    fn line(&self, i: usize) -> &str {
        &self.text[self.lines[i] as usize..self.lines[i + 1] as usize - 1]
    }

    fn written(&self, i: usize) -> &str {
        self.line(i).split('\t').next().unwrap_or_default()
    }

    /// The lines of each word `rest` begins with, with its length in characters.
    fn begins(&self, rest: &[char], found: &mut Vec<(usize, usize)>) {
        found.clear();
        let (mut low, mut high) = (0, self.lines.len() - 1);
        let mut word = String::new();
        for (n, c) in rest.iter().enumerate() {
            word.push(*c);
            let among = |mut a: usize, mut b: usize, before: &dyn Fn(&str) -> bool| {
                while a < b {
                    let middle = (a + b) / 2;
                    if before(self.written(middle)) {
                        a = middle + 1;
                    } else {
                        b = middle;
                    }
                }
                a
            };
            low = among(low, high, &|w| w < word.as_str());
            high = among(low, high, &|w| w.starts_with(word.as_str()));
            if low == high {
                return;
            }
            found.extend((low..high).take_while(|i| self.written(*i) == word).map(|i| (i, n + 1)));
        }
    }

    /// The words of `text`.
    pub fn words(&self, text: &str) -> Vec<Word> {
        let chars: Vec<char> = text.chars().collect();
        let mut nodes = vec![Node { start: 0, end: 0, class: 0, total: 0, before: 0, line: Err(0) }];
        let mut ending: Vec<Vec<usize>> = vec![Vec::new(); chars.len() + 1];
        ending[0].push(0);
        let mut found = Vec::new();
        for at in 0..chars.len() {
            if ending[at].is_empty() {
                continue;
            }
            let mut put = |end: usize, class: usize, cost: i32, line: Result<usize, usize>| {
                let best = ending[at]
                    .iter()
                    .map(|b| (nodes[*b].total + i32::from(self.costs[nodes[*b].class * self.classes + class]), *b))
                    .min_by_key(|(total, _)| *total);
                if let Some((total, before)) = best {
                    nodes.push(Node { start: at, end, class, total: total + cost, before, line });
                    ending[end].push(nodes.len() - 1);
                }
            };
            self.begins(&chars[at..], &mut found);
            for (line, n) in &found {
                let mut fields = self.line(*line).split('\t').skip(1).map(|f| f.parse::<i32>().unwrap_or_default());
                let (class, cost) = (fields.next().unwrap_or_default(), fields.next().unwrap_or_default());
                put(at + n, class as usize, cost, Ok(*line));
            }
            let (first, all) = kinds(chars[at]);
            let (always, run, up_to) = making(first);
            if !found.is_empty() && !always {
                continue;
            }
            let made = std::cell::Cell::new(false);
            let mut make = |end: usize| {
                made.set(true);
                for u in self.unknown.iter().filter(|u| u.kind == first) {
                    put(end, u.class as usize, u.cost, Err(u.speech));
                }
            };
            let mut whole = None;
            if run {
                let (mut end, mut last) = (at + 1, all);
                while let Some(next) = chars.get(end).map(|c| kinds(*c).1).filter(|k| k & last != 0) {
                    (end, last) = (end + 1, next);
                }
                if end - at - 1 <= LONGEST_RUN {
                    make(end);
                }
                whole = Some(end);
            }
            for end in at + 1..=at + up_to {
                if end > chars.len() {
                    break;
                }
                if whole == Some(end) {
                    continue;
                }
                make(end);
                if !chars.get(end).is_some_and(|c| kinds(*c).1 & all != 0) {
                    break;
                }
            }
            if !made.get() {
                make(at + 1);
            }
        }
        // The end of the text is of class 0, as its start is.
        let last = ending[chars.len()].iter().min_by_key(|i| nodes[**i].total + i32::from(self.costs[nodes[**i].class * self.classes]));
        let mut words = Vec::new();
        let mut at = last.copied().unwrap_or(0);
        while at != 0 {
            words.push(self.word(&nodes[at], &chars));
            at = nodes[at].before;
        }
        words.reverse();
        words
    }

    fn word(&self, node: &Node, chars: &[char]) -> Word {
        let written: String = chars[node.start..node.end].iter().collect();
        let place = Word { start: node.start, end: node.end, ..Word::default() };
        match node.line {
            Err(speech) => Word { written, speech: self.speech[speech].clone(), base: "*".into(), unknown: true, ..place },
            Ok(line) => {
                let f: Vec<&str> = self.line(line).split('\t').collect();
                let or = |field: &str, same: &str| if field.is_empty() { same.to_string() } else { field.to_string() };
                let speech = self.speech[f[3].parse::<usize>().unwrap_or_default()].clone();
                Word { speech, base: or(f[4], &written), kana: f[5].into(), sound: or(f[6], f[5]), braille: f[7].into(), written, ..place }
            }
        }
    }
}
