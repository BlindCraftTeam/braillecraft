//! What the editing keys and the clipboard do with the codes in a text: which codes go with a deleted selection, which
//! are left because the other one of their pair stays, what a copy gives other programs, and what pasted text becomes.

use crate::doctext::Shown;
use crate::unimap::UniMap;

/// The codes that come in pairs, start and end.
const PAIRS: [(&str, &str); 8] =
    [(":", ";"), ("es", "ee"), ("hds", "hde"), ("kps", "kpe"), ("ptys", "ptye"), ("tls", "tle"), ("rfs", "rfe"), ("fts", "fte")];

/// A code's own name: what is before a digit, a "~" or a ":" that is not its first character.
fn own_name(code: &str) -> &str {
    let end = code.char_indices().find(|&(i, c)| c.is_ascii_digit() || c == '~' || (c == ':' && i > 0)).map_or(code.len(), |(i, _)| i);
    &code[..end]
}

/// The name of the other code of `code`'s pair, and whether `code` is the start; None when it is not one of a pair.
fn pair_of(code: &str) -> Option<(&'static str, bool)> {
    let name = own_name(code);
    PAIRS.iter().find_map(|&(s, e)| {
        if s.eq_ignore_ascii_case(name) {
            Some((e, true))
        } else {
            e.eq_ignore_ascii_case(name).then_some((s, false))
        }
    })
}

/// The place in `names` of the other one of the pair code `k` is of. A code with a name after "~" (a style) goes with the
/// one of the same name. The search ends at another code like `k`: that one's pair comes first.
fn partner(names: &[String], k: usize) -> Option<usize> {
    let (other, start) = pair_of(&names[k])?;
    let (own, arg) = (own_name(&names[k]), names[k].split_once('~').map(|a| a.1));
    let step = |j: usize| if start { Some(j + 1).filter(|&j| j < names.len()) } else { j.checked_sub(1) };
    let mut at = k;
    while let Some(j) = step(at) {
        at = j;
        let name = own_name(&names[j]);
        let is_other = name.eq_ignore_ascii_case(other);
        if !is_other && !name.eq_ignore_ascii_case(own) {
            continue;
        }
        let its = names[j].split_once('~').map(|a| a.1);
        let same = match (arg, its) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (None, None) => true,
            // A code with a name and one without are not of one pair.
            _ => false,
        };
        if same {
            return is_other.then_some(j);
        }
    }
    None
}

/// The range from `from` to `to` with the codes it cuts into taken whole, and a [p] or [l] with the editor's line break.
pub fn whole_codes(doc: &Shown, from: usize, to: usize) -> (usize, usize) {
    let (mut from, mut to) = (from, to);
    for &(s, e) in &doc.codes {
        if s < from && e > from {
            from = s;
        }
        if s < to && e > to {
            to = e;
        }
    }
    if to > 0 && doc.is_own_break(to) {
        to += 1;
    }
    if doc.is_own_break(from) {
        if let Some(c) = doc.codes.iter().find(|c| c.1 == from) {
            from = c.0;
        }
    }
    (from, to)
}

/// What goes when the text from `from` to `to` is deleted, in order: all of it but the codes of a pair whose other one
/// is not in it. When it is one code of a pair, that code and the other one, wherever it is.
pub fn taken(doc: &Shown, from: usize, to: usize) -> Vec<(usize, usize)> {
    let (from, to) = whole_codes(doc, from, to);
    if from >= to {
        return Vec::new();
    }
    let inside: Vec<usize> = (0..doc.codes.len()).filter(|&k| doc.codes[k].0 >= from && doc.codes[k].1 <= to).collect();
    if inside.is_empty() {
        return vec![(from, to)];
    }
    let names = doc.code_names();
    if let [k] = inside[..] {
        if doc.codes[k] == (from, to) {
            let mut out = vec![(from, to)];
            out.extend(partner(&names, k).map(|p| doc.codes[p]));
            out.sort_unstable();
            return out;
        }
    }
    let mut out = Vec::new();
    let mut at = from;
    for &k in &inside {
        if pair_of(&names[k]).is_some() && !partner(&names, k).is_some_and(|p| inside.contains(&p)) {
            let (s, e) = doc.codes[k];
            if s > at {
                out.push((at, s));
            }
            at = e;
        }
    }
    if to > at {
        out.push((at, to));
    }
    out
}

/// The Korean syllable whose letters (a document holds it as its letters) hold the character at `at` of `chars`: the
/// caret passes over it, and Backspace and Delete take it, as one character. None for a letter in no whole syllable.
pub fn syllable(chars: &[char], at: usize) -> Option<(usize, usize)> {
    let is = |k: Option<usize>, letters: std::ops::RangeInclusive<char>| k.and_then(|k| chars.get(k)).is_some_and(|c| letters.contains(c));
    let start = (at.saturating_sub(2)..=at).rev().find(|&k| is(Some(k), '\u{1100}'..='\u{1112}'))?;
    if !is(Some(start + 1), '\u{1161}'..='\u{1175}') {
        return None;
    }
    let end = start + if is(Some(start + 2), '\u{11a8}'..='\u{11c2}') { 3 } else { 2 };
    (at < end).then_some((start, end))
}

/// Where Backspace at `at` deletes from: the start of the code that ends there, or the character before; with `word`,
/// the start of the word that character is in (a space alone, 00d9d2b0). A word ends at a space or a code.
pub fn back_to(doc: &Shown, at: usize, word: bool) -> usize {
    let chars: Vec<char> = doc.text.chars().take(at).collect();
    let code_end = |p: usize| doc.codes.iter().any(|c| c.1 == p) || doc.is_own_break(p.saturating_sub(1));
    if at == 0 {
        return 0;
    }
    let mut p = syllable(&chars, at - 1).map_or(at - 1, |s| s.0);
    if code_end(at) || !word || chars[p].is_whitespace() {
        return whole_codes(doc, p, at).0;
    }
    while p > 0 && !chars[p - 1].is_whitespace() && !code_end(p) {
        p -= 1;
    }
    p
}

/// Where Delete at `at` deletes to: the end of the code that starts there, or of the character; with `word`, the next
/// space or code, and that space too when the caret stood at a word's start.
pub fn on_to(doc: &Shown, at: usize, word: bool) -> usize {
    let chars: Vec<char> = doc.text.chars().collect();
    let code_start = |p: usize| doc.codes.iter().any(|c| c.0 == p);
    if at >= chars.len() {
        return at;
    }
    let mut p = syllable(&chars, at).map_or(at + 1, |s| s.1);
    if code_start(at) || !word || chars[at] == '\n' {
        return whole_codes(doc, at, p).1;
    }
    while p < chars.len() && !chars[p].is_whitespace() && !code_start(p) {
        p += 1;
    }
    if (at == 0 || chars[at - 1] == ' ') && chars.get(p) == Some(&' ') {
        p += 1;
    }
    p
}

/// What a copy of `from` to `to` holds: what deleting it would take.
pub fn copied(doc: &Shown, from: usize, to: usize) -> Shown {
    let mut out = Shown::default();
    for (s, e) in taken(doc, from, to) {
        out.push(&doc.slice(s, e));
    }
    out
}

/// A copy as other programs get it: the text without its codes. A code that starts a line gives a line break, some of
/// them only after text on the line (a [p] always, an [l] after text), and a tab code a tab (PORT CHOICE: the
/// reference drops it, which runs a table's cells into one word). Mathematics has the signs it is shown with in print.
pub fn plain_copy(part: &Shown) -> String {
    let part = &crate::format::math::written(part);
    let chars: Vec<char> = part.text.chars().collect();
    let names = part.code_names();
    let mut out = String::new();
    let mut text_on_line = false;
    let (mut at, mut k) = (0, 0);
    while at < chars.len() {
        if part.codes.get(k).is_some_and(|c| c.0 == at) {
            let (name, arg) = names[k].split_once('~').unwrap_or((&names[k], ""));
            let paragraph = arg.ends_with('.');
            let breaks = match name.to_ascii_lowercase().as_str() {
                "p" | "hds" | "tls" | "hde" | "tle" | "gd" => true,
                "l" | "ptye" | "ind" | "hl" | "ptys" => text_on_line,
                "es" => paragraph,
                "ee" => paragraph && text_on_line,
                _ => false,
            };
            if breaks {
                // A copy that starts with a paragraph does not start with an empty line (PORT CHOICE).
                if !out.is_empty() {
                    out.push('\n');
                }
                text_on_line = false;
            } else if name == ">" {
                out.push('\t');
            }
            at = part.codes[k].1;
            if part.is_own_break(at) {
                at += 1;
            }
            k += 1;
        } else {
            out.push(chars[at]);
            text_on_line = chars[at] != '\n';
            at += 1;
        }
    }
    out
}

/// Text from another program as it is put in a document: a tab becomes [>], a page break [pg], a line end the new-line
/// code; other control characters are left out. A closing curly quote with no opening one before it, or between letters,
/// is an apostrophe. In a braille document (`cells`: its 64 cell characters, by dots) a braille pattern becomes its cell
/// and a character the one of its cell. A character that has no code in a saved document is written by `map` in a print
/// document (`letter`), else "*". `WRITTEN` codes in it are codes.
pub fn pasted(text: &str, cells: Option<&[char; 64]>, map: Option<&UniMap>) -> Shown {
    if let Some((at, code)) = WRITTEN.iter().filter_map(|code| Some((text.find(code)?, code))).min() {
        let mut out = pasted(&text[..at], cells, map);
        out.push(&Shown::from_running(code));
        out.push(&pasted(&text[at + code.len()..], cells, map));
        return out;
    }
    let chars: Vec<char> = text.replace("\r\n", "\n").replace('\r', "\n").chars().collect();
    let mut out = Shown::default();
    let mut run = String::new();
    let mut open = 0i32;
    for (i, &c) in chars.iter().enumerate() {
        let code = match c {
            '\t' => ">",
            '\u{c}' => "pg",
            _ => "",
        };
        if !code.is_empty() {
            out.push(&Shown::plain(&std::mem::take(&mut run)));
            out.push(&Shown::from_running(&format!("\u{1c}{code}\u{1f}")));
            continue;
        }
        let is_letter = |k: Option<usize>| k.and_then(|k| chars.get(k)).is_some_and(|c| c.is_alphabetic());
        let c = match c {
            '\u{2019}' if open == 0 || (is_letter(i.checked_sub(1)) && is_letter(Some(i + 1))) => '\'',
            c => c,
        };
        match c {
            '\u{2018}' | '\u{201b}' => open += 1,
            '\u{2019}' => open -= 1,
            _ => {}
        }
        if c == '\n' || c >= ' ' {
            let c = cells.map_or(c, |cells| cell_character(c, cells));
            // Marks that join characters or take no room are nothing by themselves.
            if crate::internal::code_of(c).is_some() {
                run.push(c);
            } else if !matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{fe0e}' | '\u{fe0f}' | '\u{feff}') {
                out.push(&Shown::plain(&std::mem::take(&mut run)));
                out.push(&letter(c, map.filter(|_| cells.is_none())));
            }
        }
    }
    out.push(&Shown::plain(&run));
    out
}

/// The code before each Cantonese syllable written for a Chinese character, in running form: the syllables stand in a word
/// with no spaces between them (import_chain::han_written).
pub const SYLLABLE: &str = "\u{1c}skn0\u{1f}";

/// The codes that import_chain::han_written puts in the text it writes out.
pub const WRITTEN: [&str; 3] = [SYLLABLE, crate::japanese::NOTHING, crate::japanese::BLANK];

/// Whether typed or pasted text has a character with no code in a saved document, which `letter` needs the character map
/// for.
pub fn needs_map(text: &str) -> bool {
    text.chars().any(|c| c > ' ' && crate::internal::code_of(c).is_none())
}

/// A typed or pasted character as a print document takes it: itself, or with no code in a saved document what the
/// character map (tables/unimap/unimap.txt) writes for it, as when a file with it is opened: a Korean syllable as its
/// letters, a Greek vowel and its marks apart, a full-width letter as the letter. "*" for one the map does not have, and
/// without the map.
pub fn letter(c: char, map: Option<&UniMap>) -> Shown {
    if crate::internal::code_of(c).is_some() {
        return Shown::plain(&c.to_string());
    }
    let Some(map) = map else { return Shown::plain("*") };
    let written = map.map(c.to_string().as_bytes(), -1, 0);
    Shown::from_running(&crate::internal::held_text(&String::from_utf8_lossy(&written)))
}

/// Text with each character as `letter` gives it; `WRITTEN` codes in it are codes.
pub fn letters(text: &str, map: Option<&UniMap>) -> Shown {
    let mut out = Shown::default();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = match WRITTEN.iter().find(|code| rest.starts_with(**code)) {
            Some(code) => {
                out.push(&Shown::from_running(code));
                &rest[code.len()..]
            }
            None => {
                out.push(&letter(c, map));
                &rest[c.len_utf8()..]
            }
        };
    }
    out
}

/// The character a braille document gets for a typed or pasted one: a braille pattern's cell (dots 7 and 8 left out), a
/// capital that is a cell's letter as that letter, any other as it is.
pub fn cell_character(c: char, cells: &[char; 64]) -> char {
    if let 0x2800..=0x28ff = c as u32 {
        return cells[c as usize & 0x3f];
    }
    let small = c.to_ascii_lowercase();
    if small != c && !cells.contains(&c) && cells.contains(&small) {
        small
    } else {
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(text: &str, from: &str, to: &str) -> String {
        let doc = Shown::marked(text);
        let (a, b) = (doc.text.find(from).unwrap(), doc.text.find(to).unwrap() + to.len());
        let mut out = doc.text.clone();
        for &(s, e) in taken(&doc, a, b).iter().rev() {
            out.replace_range(s..e, "");
        }
        out
    }

    #[test]
    fn a_code_stays_when_the_other_one_of_its_pair_stays() {
        assert_eq!(left("[es~h1.]Title[ee~h1.][es~para.]Body[ee~para.]", "tle", "Bo"), "[es~h1.]Ti[ee~h1.][es~para.]dy[ee~para.]");
        assert_eq!(left("a[es~b]c[ee~b]d", "a", "d"), "");
        assert_eq!(left("a[hds]b[hde]c", "a", "b"), "[hds][hde]c");
        assert_eq!(left("one[p]\ntwo", "ne", "tw"), "oo");
    }

    #[test]
    fn a_single_code_takes_the_other_one_with_it() {
        assert_eq!(left("[hds]x[hde]y", "[hds]", "[hds]"), "xy");
        assert_eq!(left("[hds]x[hde]y", "[hde]", "[hde]"), "xy");
        assert_eq!(left("[es~a][es~b]x[ee~b][ee~a]", "[es~a]", "[es~a]"), "[es~b]x[ee~b]");
        // The next one like it comes first: that code has no pair of its own.
        assert_eq!(left("[es~a]x[es~a]y[ee~a]", "[es~a]", "[es~a]"), "x[es~a]y[ee~a]");
        assert_eq!(left("a[lea]b", "[lea]", "[lea]"), "ab");
    }

    #[test]
    fn a_word_ends_at_a_space_or_a_code() {
        let doc = Shown::marked("one two[hds]three  four\nfive");
        let at = |s: &str| doc.text.find(s).unwrap();
        assert_eq!(on_to(&doc, 0, true), 4);
        assert_eq!(on_to(&doc, 1, true), 3);
        assert_eq!(on_to(&doc, at("two"), true), at("[hds]"));
        assert_eq!(on_to(&doc, at("[hds]"), true), at("three"));
        assert_eq!(on_to(&doc, at("four"), true), at("\nfive"));
        assert_eq!(back_to(&doc, 4, true), 3);
        assert_eq!(back_to(&doc, 3, true), 0);
        assert_eq!(back_to(&doc, at("ree"), true), at("three"));
        assert_eq!(back_to(&doc, at("three"), true), at("[hds]"));
        assert_eq!(back_to(&doc, at("five"), true), at("\nfive"));
    }

    #[test]
    fn other_programs_get_the_text_without_codes() {
        let plain = |t: &str| plain_copy(&Shown::marked(t));
        assert_eq!(plain("[es~h1.]Title[ee~h1.][es~para.]Body[ee~para.]"), "Title\n\nBody\n");
        assert_eq!(plain("a[es~italic]b[ee~italic]c"), "abc");
        assert_eq!(plain("one[p]\ntwo[l]\nthree"), "one\ntwo\nthree");
        assert_eq!(plain("a[>]b"), "a\tb");
        assert_eq!(plain("[l]\nx"), "x");
    }

    #[test]
    fn pasted_text_takes_its_codes() {
        let doc = pasted("Name\tAge\r\nit\u{2019}s\u{7}\u{c}\u{2018}so\u{2019}", None, None);
        assert_eq!(doc.text, "Name[>]Age\nit's[pg]\u{2018}so\u{2019}");
        assert_eq!(doc.codes.len(), 2);
        let mut cells = ['?'; 64];
        (cells[1], cells[3]) = ('a', 'b');
        assert_eq!(pasted("\u{2801}\u{2803}AB1", Some(&cells), None).text, "abab1");
        assert_eq!(pasted("a\u{1f600}\u{fe0f} \u{20ac}", None, None).text, "a* \u{20ac}");
        // What has no code is written as when a file is opened.
        let table = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tables/unimap/unimap.txt")).unwrap();
        let map = UniMap::read(&[("unimap.txt", &table)]);
        let doc = pasted("\u{d55c}\u{ae00} \u{fb01}n\u{ff0c} \u{1f04}\u{2801}\u{1f600}\u{fe0f}", None, Some(&map));
        let codes: Vec<String> = doc.codes.iter().map(|&(a, b)| doc.text.chars().skip(a).take(b - a).collect()).collect();
        assert_eq!(doc.text, "\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af} fin, \u{3b1}\u{313}\u{301}[q~a]*");
        assert_eq!(codes, ["[q~a]"]);
        assert_eq!(pasted("\u{d55c}", Some(&cells), Some(&map)).text, "*");
        // A Korean syllable is one character to the keys, a letter in none is one by itself.
        let doc = pasted("a\u{d55c}\u{adf8}\u{1100}", None, Some(&map));
        assert_eq!((back_to(&doc, 4, false), on_to(&doc, 1, false)), (1, 4));
        assert_eq!((back_to(&doc, 6, false), on_to(&doc, 4, false)), (4, 6));
        assert_eq!((back_to(&doc, 7, false), on_to(&doc, 6, false), back_to(&doc, 1, false)), (6, 7, 0));
        let named = |at, verbose| crate::status::char_field(&doc, at, verbose);
        assert_eq!((named(1, false), named(4, true), named(6, false)), ("\u{1112}\u{1161}\u{11ab}".into(), "\u{1100}\u{1173} {U+1100 U+1173}".into(), "\u{1100}".into()));
        assert!(needs_map("\u{d55c}") && !needs_map("caf\u{e9}\t\u{20ac}\n"));
    }
}
