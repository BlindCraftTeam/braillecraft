//! Spell check (spec 37): the word list (tables/spelling/en.words), the user dictionary (user.words), the check of
//! one word with its case rules, the suggestions for a misspelled word, and the walk through a document's text that
//! finds the next misspelled word. No user interface: Edit, Spell Check and Edit, Find Misspelling in the desktop
//! program and the web build call these.
//!
//! A word is looked up exactly as written (case and apostrophes count); the case rules of `Speller::correct` decide
//! which other forms are tried. Places given to and answered by `Speller::next_misspelling` are character places in
//! the editor's text (doctext::Shown), whose code ranges are skipped.

use std::collections::{BTreeMap, BTreeSet};

/// The letters suggestions are made from, in the order they are tried (spec 37 4; accented letters are never tried).
const ALPHA: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// The longest token (run of text between spaces and codes) that is checked: 79 characters (spec 37 3.1).
const TOKEN_MAX: usize = 80;

/// The word list: every word of the list file, kept as one text with the words' places in it in byte order, so a
/// lookup is a binary search and the list takes little more memory than its file.
#[derive(Debug, Default)]
pub struct WordList {
    text: String,
    words: Vec<(u32, u32)>,
    longest: usize,
}

impl WordList {
    /// The list from its file's text: one word per line; empty lines and lines starting "#" are left out.
    pub fn parse(text: String) -> WordList {
        let mut words = Vec::new();
        let mut longest = 0;
        let mut at = 0usize;
        for line in text.split_inclusive('\n') {
            let w = line.trim_end_matches(['\n', '\r']);
            if !w.is_empty() && !w.starts_with('#') {
                words.push((at as u32, (at + w.len()) as u32));
                longest = longest.max(w.chars().count());
            }
            at += line.len();
        }
        let mut list = WordList { text, words, longest };
        // The file is kept in byte order; sorting a sorted list costs one pass.
        let t = std::mem::take(&mut list.text);
        list.words.sort_unstable_by(|a, b| t[a.0 as usize..a.1 as usize].cmp(&t[b.0 as usize..b.1 as usize]));
        list.words.dedup_by(|a, b| t[a.0 as usize..a.1 as usize] == t[b.0 as usize..b.1 as usize]);
        list.text = t;
        list
    }

    pub fn contains(&self, w: &str) -> bool {
        self.words.binary_search_by(|&(s, e)| self.text[s as usize..e as usize].cmp(w)).is_ok()
    }

    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The number of characters of the longest word.
    pub fn longest(&self) -> usize {
        self.longest
    }
}

/// What the user dictionary says of a word: `+` accepted (Add to dictionary), `-` always misspelled (written in the
/// file by hand), `*` accepted for this session (Ignore all; never written).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Accept,
    Reject,
    Session,
}

/// The user dictionary (spec 37 5): words by their exact text, in byte order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UserWords {
    words: BTreeMap<String, Flag>,
}

impl UserWords {
    /// The dictionary from its file: one word per line, `word` or `+word` accepted, `-word` always misspelled; lines
    /// that are empty or start with a space, `;` or `|` are comments. A word given twice keeps its first line.
    pub fn parse(text: &str) -> UserWords {
        let mut words = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            let (flag, w) = match line.chars().next() {
                None | Some(' ' | ';' | '|') => continue,
                Some('+') => (Flag::Accept, &line[1..]),
                Some('-') => (Flag::Reject, &line[1..]),
                _ => (Flag::Accept, line),
            };
            words.entry(w.to_string()).or_insert(flag);
        }
        UserWords { words }
    }

    /// The file's text: the `+` words as `word` and the `-` words as `-word`, one per line in byte order; session
    /// words are left out.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (w, f) in &self.words {
            match f {
                Flag::Accept => out.push_str(w),
                Flag::Reject => {
                    out.push('-');
                    out.push_str(w);
                }
                Flag::Session => continue,
            }
            out.push('\n');
        }
        out
    }

    /// Puts `word` in with `flag`, or changes the flag of the word already there.
    /// A typographic apostrophe is written as `'`, the form words are looked up in.
    pub fn add(&mut self, word: &str, flag: Flag) {
        self.words.insert(word.replace('\u{2019}', "'"), flag);
    }

    pub fn get(&self, word: &str) -> Option<Flag> {
        self.words.get(word).copied()
    }

    fn longest(&self) -> usize {
        self.words.keys().map(|w| w.chars().count()).max().unwrap_or(0)
    }
}

/// A word taken from a token (spec 37 3.2): its text, its place in the token (start, and the end of what was read),
/// and its case pattern: 1 all small, 2 a capital then small letters, 3 capitals only, 4 small then a capital, 5
/// other mixtures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: Vec<char>,
    pub start: usize,
    pub end: usize,
    pub class: u8,
}

/// A misspelled word found in the text: its place (characters, and the byte place of its end), the text there (what
/// the dialog shows and Add puts in the user dictionary) and the word as looked up (what the suggestions are made
/// from); the two differ only for a word ended by two apostrophes, whose first apostrophe is in the place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub end_byte: usize,
    pub text: String,
    pub word: String,
}

// INFERENCE: Unicode's letter cases stand in for the internal-code class table of spec 37 3.2 (the same for the
// letters of the one-byte code); a one-byte letter with no case counts as small. A character of a two-byte code is
// a letter only through the character table's case pairs (O FUN_00d8e830 / FUN_00d8e890 read the maps the "-chitab
// 2" lines fill): small when it has a capital, capital when it has a small form, else no letter (spec 37 14.9);
// Unicode's one-character case mappings stand in for those pairs.
fn two_byte(c: char) -> bool {
    !c.is_ascii() && crate::internal::code_of(c).is_some_and(|k| k >= 0x100)
}

fn is_capital(c: char) -> bool {
    if two_byte(c) {
        return to_small(c) != c;
    }
    c.is_uppercase()
}

fn is_small(c: char) -> bool {
    if two_byte(c) {
        return to_capital(c) != c;
    }
    c.is_alphabetic() && !c.is_uppercase()
}

fn one_char(mut it: impl Iterator<Item = char>, c: char) -> char {
    match (it.next(), it.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

fn to_small(c: char) -> char {
    one_char(c.to_lowercase(), c)
}

fn to_capital(c: char) -> char {
    one_char(c.to_uppercase(), c)
}

/// The word in `token` (spec 37 3.2): leading characters other than letters and apostrophes are passed over; the
/// word is letters and apostrophes, ends at the first other character or before a second apostrophe in a row, and
/// is cut at `max_len` characters. None when there is no word of two characters or more (one letter counts).
pub fn extract(token: &[char], max_len: usize) -> Option<Word> {
    let mut buf: Vec<char> = Vec::new();
    let mut start = None;
    let mut letters = 0;
    let mut class = 1u8;
    let mut apostrophe = false;
    let mut i = 0;
    let word = |buf: Vec<char>, start: Option<usize>, end: usize, class: u8| start.map(|start| Word { text: buf, start, end, class });
    while i < token.len() && buf.len() < max_len {
        // The typographic apostrophe (U+2019, as Word files have it) is the apostrophe (owner's rule, spec 37 14.8).
        let c = if token[i] == '\u{2019}' { '\'' } else { token[i] };
        if is_small(c) || is_capital(c) {
            if buf.is_empty() {
                start = Some(i);
            }
            apostrophe = false;
            letters += 1;
            class = match (class, is_capital(c)) {
                (3, false) if letters == 2 => 2,
                (3, false) => 5,
                (1, true) if letters == 1 => 3,
                (1, true) => 4,
                (2, true) => 5,
                (k, _) => k,
            };
            buf.push(c);
        } else if c == '\'' {
            if !apostrophe {
                if buf.is_empty() {
                    start = Some(i);
                }
                apostrophe = true;
                buf.push(c);
            } else if buf.len() > 1 {
                // Two apostrophes end the word before the first of them; what was read runs to the second.
                buf.pop();
                return word(buf, start, i, class);
            } else {
                // The word so far is one apostrophe: there is none in this token unless another character ends it.
                start = None;
            }
        } else {
            if !buf.is_empty() {
                if buf.len() > 1 || buf[0] != '\'' {
                    return word(buf, start, i, class);
                }
                buf.clear();
                start = None;
            }
            apostrophe = false;
        }
        i += 1;
    }
    if buf.len() < 2 && (buf.len() != 1 || buf[0] == '\'') {
        return None;
    }
    word(buf, start, i, class)
}

/// The spell checker: the word list and the user dictionary.
#[derive(Debug, Default)]
pub struct Speller {
    pub list: WordList,
    pub user: UserWords,
    /// Words are cut to this many characters: the longest of the list and of the user dictionary as loaded (words
    /// added later do not change it, spec 37 2).
    max_len: usize,
}

impl Speller {
    pub fn new(list: WordList, user: UserWords) -> Speller {
        let max_len = list.longest().max(user.longest());
        Speller { list, user, max_len }
    }

    /// 1 when `w` is accepted as written (the user dictionary first, then the list), 2 when the user dictionary
    /// marks it misspelled, 0 when it is in neither.
    pub fn exact(&self, w: &str) -> u8 {
        match self.user.get(w) {
            Some(Flag::Reject) => 2,
            Some(_) => 1,
            None => self.list.contains(w) as u8,
        }
    }

    fn exact_chars(&self, c: &[char]) -> u8 {
        self.exact(&c.iter().collect::<String>())
    }

    /// Whether word `w` is spelled right (spec 37 3.3): one letter always is; else the word as written, then by its
    /// case pattern: all small or small then a capital, nothing more; a capital then small letters (or a mixture)
    /// with the first capital made small; capitals only, all small, then the first letter a capital, then each
    /// later letter a capital in turn.
    pub fn correct(&self, w: &Word) -> bool {
        if w.text.len() < 2 {
            return true;
        }
        let r = self.exact_chars(&w.text);
        if r >= 1 {
            return r == 1;
        }
        let mut c = w.text.clone();
        match w.class {
            2 | 5 => {
                if let Some(i) = c.iter().position(|&x| is_capital(x)) {
                    c[i] = to_small(c[i]);
                }
                self.exact_chars(&c) == 1
            }
            3 => {
                for x in c.iter_mut() {
                    *x = to_small(*x);
                }
                let r = self.exact_chars(&c);
                if r >= 1 {
                    return r == 1;
                }
                let Some(k) = c.iter().position(|&x| is_small(x)) else { return false };
                c[k] = to_capital(c[k]);
                let r = self.exact_chars(&c);
                if r >= 1 {
                    return r == 1;
                }
                for i in k + 1..c.len() {
                    if is_small(c[i]) {
                        c[i] = to_capital(c[i]);
                        let r = self.exact_chars(&c);
                        if r > 0 {
                            return r == 1;
                        }
                        c[i] = to_small(c[i]);
                    }
                }
                false
            }
            _ => false,
        }
    }

    /// Whether the first word of `text` (a token) is spelled right; true when it has no word.
    pub fn check(&self, text: &str) -> bool {
        let t: Vec<char> = text.chars().collect();
        extract(&t, self.max_len).is_none_or(|w| self.correct(&w))
    }

    /// One candidate of the suggestions (spec 37 4, test): the form looked up when found. With a capital first and a
    /// small letter at `p` (1 or more), the first letter is made small, and it STAYS small for the later candidates
    /// when that form is found or no other letter is a capital (spec 37 4); then the first a capital and
    /// the rest small, then all small, the word put back as it was.
    fn candidate(&self, c: &mut [char], p: isize) -> Option<String> {
        let w: String = c.iter().collect();
        if self.exact(&w) > 0 {
            return Some(w);
        }
        if c.is_empty() || !is_capital(c[0]) || p < 1 || c.get(p as usize).is_none_or(|&x| is_capital(x)) {
            return None;
        }
        c[0] = to_small(c[0]);
        let w: String = c.iter().collect();
        if self.exact(&w) > 0 {
            return Some(w);
        }
        if !c[1..].iter().any(|&x| is_capital(x)) {
            return None;
        }
        c[0] = to_capital(c[0]);
        let save = c.to_vec();
        for x in c[1..].iter_mut() {
            *x = to_small(*x);
        }
        let mut found = None;
        for first_small in [false, true] {
            if first_small {
                c[0] = to_small(c[0]);
            }
            let w: String = c.iter().collect();
            if self.exact(&w) > 0 {
                found = Some(w);
                break;
            }
        }
        c.copy_from_slice(&save);
        found
    }

    /// The suggestions for `word` (spec 37 4): every word one change away (a letter changed, two letters swapped, a
    /// letter taken out, a letter put in, two letters made one), in byte order, each once. One working copy of the
    /// word is changed and put back for each candidate (see `candidate`).
    pub fn suggestions(&self, word: &str) -> Vec<String> {
        let mut c: Vec<char> = word.chars().collect();
        let mut out = BTreeSet::new();
        let alpha: Vec<char> = ALPHA.chars().collect();
        for i in 0..c.len() {
            for &a in &alpha {
                if a == c[i] {
                    continue;
                }
                let s = std::mem::replace(&mut c[i], a);
                let r = self.candidate(&mut c, i as isize);
                c[i] = s;
                out.extend(r);
            }
        }
        for i in 0..c.len().saturating_sub(1) {
            c.swap(i, i + 1);
            let r = self.candidate(&mut c, -1);
            c.swap(i, i + 1);
            out.extend(r);
        }
        for i in 0..c.len() {
            let s = c.remove(i);
            let r = self.candidate(&mut c, -1);
            c.insert(i, s);
            out.extend(r);
        }
        // INFERENCE: spec 37 4 has the last letter of a word already at the length limit dropped before a letter is
        // put in; a word that long is taken whole here (spec 37 unknown 8).
        for i in 0..=c.len() {
            for &a in &alpha {
                c.insert(i, a);
                let r = self.candidate(&mut c, i as isize);
                c.remove(i);
                out.extend(r);
            }
        }
        let mut i = 0;
        while i + 1 < c.len() {
            for &a in &alpha {
                if a == c[i] || a == c[i + 1] {
                    continue;
                }
                let u1 = c.remove(i);
                let u2 = std::mem::replace(&mut c[i], a);
                let r = self.candidate(&mut c, i as isize);
                c[i] = u2;
                c.insert(i, u1);
                out.extend(r);
            }
            i += 1;
        }
        out.into_iter().collect()
    }

    /// The first misspelled word from character place `from` up to `to` in `text` (the editor's text, `codes` its
    /// code ranges in order) (spec 37 3.1): the text is read in tokens, runs between spaces, line breaks and codes;
    /// a start inside a token goes back to the token's start; a token starting at or after `to` ends the search;
    /// only the first word of a token is checked; a misspelled word ending at `from` is passed over, so the word just
    /// found is not found again. The text is read in place: nothing is copied but the token being checked.
    pub fn next_misspelling(&self, text: &str, codes: &[(usize, usize)], from: usize, to: usize) -> Option<Found> {
        let at = Cursor::at(text, from);
        self.next_misspelling_at(text, codes, (at.p, at.b), to)
    }

    /// As `next_misspelling`, from a character place given with its byte place (`Found::end`, `Found::end_byte` of
    /// the word found before, while the text is unchanged), so a pass through a whole book reads the text once.
    pub fn next_misspelling_at(&self, text: &str, codes: &[(usize, usize)], (from, from_byte): (usize, usize), to: usize) -> Option<Found> {
        let code_at = |p: usize| codes.get(codes.partition_point(|c| c.1 <= p)).filter(|c| c.0 <= p).map(|c| c.1);
        let code_ends_at = |p: usize| codes.binary_search_by(|c| c.1.cmp(&p)).is_ok();
        let mut cur = Cursor { text, b: from_byte, p: from };
        let mut token: Vec<char> = Vec::with_capacity(TOKEN_MAX);
        loop {
            loop {
                let ch = cur.peek()?;
                if let Some(end) = code_at(cur.p) {
                    while cur.p < end && cur.peek().is_some() {
                        cur.next();
                    }
                } else if ch == ' ' || ch == '\n' {
                    cur.next();
                } else {
                    break;
                }
            }
            while cur.p > 0 && !matches!(cur.prev(), Some(' ' | '\n')) && !code_ends_at(cur.p) {
                cur.back();
            }
            if cur.p >= to {
                return None;
            }
            let start = cur.p;
            let next_code = codes.get(codes.partition_point(|c| c.0 < start)).map_or(usize::MAX, |c| c.0);
            token.clear();
            while let Some(ch) = cur.peek() {
                if ch == ' ' || ch == '\n' || cur.p >= next_code {
                    break;
                }
                token.push(ch);
                cur.next();
            }
            // A token of 80 characters or more (a long web address) is passed over. INFERENCE: BrailleCraft
            // difference; spec 37 3.1 has the whole check end there as if no word were left.
            if token.len() >= TOKEN_MAX {
                continue;
            }
            if let Some(w) = extract(&token, self.max_len) {
                if start + w.end != from && !self.correct(&w) {
                    // The cursor is at the token's end; the word's end is that many characters back.
                    let end_byte = cur.b - token[w.end..].iter().map(|c| c.len_utf8()).sum::<usize>();
                    return Some(Found { start: start + w.start, end: start + w.end, end_byte, text: token[w.start..w.end].iter().collect(), word: w.text.iter().collect() });
                }
            }
        }
    }
}

/// A character place in a text with its byte place, moved one character at a time.
struct Cursor<'a> {
    text: &'a str,
    b: usize,
    p: usize,
}

impl<'a> Cursor<'a> {
    fn at(text: &'a str, p: usize) -> Cursor<'a> {
        let b = text.char_indices().nth(p).map_or(text.len(), |(b, _)| b);
        Cursor { text, b, p: if b == text.len() { text.chars().count() } else { p } }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.b..].chars().next()
    }

    fn prev(&self) -> Option<char> {
        self.text[..self.b].chars().next_back()
    }

    fn next(&mut self) {
        if let Some(c) = self.peek() {
            self.b += c.len_utf8();
            self.p += 1;
        }
    }

    fn back(&mut self) {
        if let Some(c) = self.prev() {
            self.b -= c.len_utf8();
            self.p -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speller(words: &str, user: &str) -> Speller {
        Speller::new(WordList::parse(words.replace(' ', "\n")), UserWords::parse(user))
    }

    #[test]
    fn a_word_is_taken_from_its_token() {
        let w = |t: &str| extract(&t.chars().collect::<Vec<_>>(), 28).map(|w| (w.text.iter().collect::<String>(), w.start, w.end, w.class));
        assert_eq!(w("(teh,"), Some(("teh".into(), 1, 4, 1)));
        assert_eq!(w("well-knwn"), Some(("well".into(), 0, 4, 1)));
        assert_eq!(w("'tis"), Some(("'tis".into(), 0, 4, 1)));
        assert_eq!(w("dogs'"), Some(("dogs'".into(), 0, 5, 1)));
        assert_eq!(w("ab''cd"), Some(("ab".into(), 0, 3, 1)));
        assert_eq!(w("3rd"), Some(("rd".into(), 1, 3, 1)));
        assert_eq!(w("Paris"), Some(("Paris".into(), 0, 5, 2)));
        assert_eq!(w("NASA"), Some(("NASA".into(), 0, 4, 3)));
        assert_eq!(w("iPhone"), Some(("iPhone".into(), 0, 6, 4)));
        assert_eq!(w("PARis"), Some(("PARis".into(), 0, 5, 5)));
        assert_eq!(w("''tis"), None);
        assert_eq!(w("isn\u{2019}t."), Some(("isn't".into(), 0, 5, 1)));
        assert_eq!(w("ab\u{2019}'cd"), Some(("ab".into(), 0, 3, 1)));
        assert_eq!(w("'"), None);
        assert_eq!(w("1234"), None);
        assert_eq!(w("abcdef").map(|x| x.0), Some("abcdef".into()));
        assert_eq!(extract(&"abcdef".chars().collect::<Vec<_>>(), 4).map(|w| (w.text.len(), w.end)), Some((4, 4)));
    }

    #[test]
    fn the_user_dictionary_reads_and_writes_its_lines() {
        let mut u = UserWords::parse("zeta\r\n+alpha\n-teh\n; a comment\n| another\n starts with a space\n\nalpha\n");
        assert_eq!(u.get("alpha"), Some(Flag::Accept));
        assert_eq!(u.get("teh"), Some(Flag::Reject));
        assert_eq!(u.get("a comment"), None);
        u.add("mid", Flag::Session);
        u.add("beta", Flag::Accept);
        assert_eq!(u.to_text(), "alpha\nbeta\n-teh\nzeta\n");
        assert_eq!(UserWords::parse(&u.to_text()).to_text(), u.to_text());
    }

    #[test]
    fn a_minus_word_is_misspelled_and_a_session_word_accepted() {
        let s = speller("the dog", "-dog\nzork\n");
        assert!(!s.check("dog"));
        assert!(s.check("zork"));
        assert!(!s.check("blrg"));
        let mut s = s;
        s.user.add("blrg", Flag::Session);
        assert!(s.check("blrg"));
    }

    #[test]
    fn a_two_byte_letter_is_a_letter_only_with_a_case_pair() {
        let two = |c: char| two_byte(c);
        // Find a cased and a caseless letter that internal text holds as two-byte codes.
        let cased = ('\u{100}'..'\u{2000}').find(|&c| two(c) && c.is_lowercase() && to_capital(c) != c);
        let caseless = ('\u{100}'..'\u{3000}').find(|&c| two(c) && c.is_alphabetic() && to_capital(c) == c && to_small(c) == c);
        if let Some(c) = cased {
            assert!(is_small(c) && is_capital(to_capital(c)));
        }
        if let Some(c) = caseless {
            assert!(!is_small(c) && !is_capital(c));
            let t: Vec<char> = format!("ab{c}cd").chars().collect();
            assert_eq!(extract(&t, 28).map(|w| w.text.into_iter().collect::<String>()), Some("ab".into()));
        }
        assert!(cased.is_some() && caseless.is_some());
        // One-byte letters keep the class table's rule.
        assert!(is_small('é') && is_capital('É') && is_small('a'));
    }

    #[test]
    fn a_typographic_apostrophe_is_the_apostrophe() {
        let mut s = speller("isn't the wouldn't", "");
        let text = "the isn\u{2019}t isnt\u{2019}d";
        assert!(s.check("isn\u{2019}t"));
        let f = s.next_misspelling(text, &[], 0, usize::MAX).unwrap();
        assert_eq!((f.text.as_str(), f.word.as_str()), ("isnt\u{2019}d", "isnt'd"));
        s.user.add(&f.text, Flag::Accept);
        assert_eq!(s.next_misspelling(text, &[], 0, usize::MAX), None);
        assert_eq!(s.user.to_text(), "isnt'd\n");
    }

    #[test]
    fn the_walk_passes_over_codes_and_the_word_just_found() {
        let s = speller("the cat sat on mat", "");
        let text = "the [hd]cat sat [p]\nteh mat";
        let codes = crate::doctext::Shown::marked(text).codes;
        let shown = crate::doctext::Shown::marked(text).text;
        let f = s.next_misspelling(&shown, &codes, 0, usize::MAX).unwrap();
        assert_eq!(&shown.chars().skip(f.start).take(f.end - f.start).collect::<String>(), "teh");
        // From the word's end it is passed over; from inside it the walk goes back to its start and finds it.
        assert_eq!(s.next_misspelling(&shown, &codes, f.end, usize::MAX), None);
        assert_eq!(s.next_misspelling(&shown, &codes, f.start + 1, usize::MAX).map(|g| g.start), Some(f.start));
        // A range ending before it finds nothing.
        assert_eq!(s.next_misspelling(&shown, &codes, 0, f.start), None);
        // The code's letters are not a word.
        let codes2 = crate::doctext::Shown::marked("[zzqx] cat").codes;
        assert_eq!(s.next_misspelling("[zzqx] cat", &codes2, 0, usize::MAX), None);
    }
}
