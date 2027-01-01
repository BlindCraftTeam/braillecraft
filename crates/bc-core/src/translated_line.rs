//! View, Translated Line (command 1310; the reference's dbtBackTranslator and its two views, 007d9960 and 007d9440).
//!
//! In the formatted view it is the laid-out line the caret is on, as it stands on the page: the line's cells in runs
//! parted by two spaces, a run of text by the part of the document it comes from, a run of cells the page brought
//! itself (a page number, a running head) by its cells, and a row of guide dots by full stops. The document's codes in
//! the line are not shown; those the tables write are, as Global, View Preferences says. In the coded view it is the
//! coded row the caret is on, with every code.
//!
//! Each piece is translated with the tables and the engine's states as the text before it left them (Memory), so a
//! passage or a language begun lines before is in force.

use std::hash::{Hash, Hasher};

use crate::doctext::{Shown, CLOSE, OPEN};
use crate::engine::{EngineError, Languages, Standing, StyleTable, Translator, INITIAL};
use crate::format::{locate, Line, Page};
use crate::fview::View;

/// The line of the page place `pos` is on.
pub fn page_line(pages: &[Page], pos: usize) -> Option<&Line> {
    if pages.is_empty() {
        return None;
    }
    let (p, l, _) = locate(pages, pos);
    pages.get(p - 1)?.lines.get(l - 1)
}

/// The document places of the coded view's row that place `pos` is on: from the place its first character stands
/// for to the place the next row starts at (the document's end after the last row).
pub fn coded_row_span(view: &View, doc_len: usize, pos: usize) -> (usize, usize) {
    let at = view.to_view(&[], pos);
    let Some((row, _)) = view.line_at(at) else { return (pos, pos) };
    let from = view.to_document(&[], view.lines[row].2);
    let to = if row + 1 < view.lines.len() { view.to_document(&[], view.lines[row + 1].2) } else { doc_len };
    (from.min(to), to)
}

/// How much text before a line is read for the state it leaves, when no line before it was translated: of the text
/// before that, only the codes. The reference reads all of it, which takes seconds in a book; a passage longer than
/// this is not known at a line the caret is taken to by one move.
const READ_BEFORE: usize = 20_000;

/// How far apart the places are at which the standing is remembered on the way to a line, and how many are kept.
const REMEMBER_EVERY: usize = 1_000;
const REMEMBERED: usize = 64;

/// Where the translation stood at the start of the last line translated and at places before it, in order; it goes on
/// from the nearest one before the line asked for, and starts anew when the text before it has changed or none is
/// near. To be cleared when the document's tables, styles or languages change.
#[derive(Default)]
pub struct Memory(Vec<(usize, u64, Standing)>);

impl Memory {
    /// The nearest place before `place` (or `place`) whose standing is still right. What stands after `place` or is not
    /// right any more is forgotten.
    fn nearest(&mut self, doc: &Shown, place: usize) -> Option<(usize, Standing)> {
        while let Some((p, h, at)) = self.0.last() {
            if *p <= place && place - p > READ_BEFORE {
                self.0.clear();
            } else if *p <= place && *h == before(doc, *p) {
                return Some((*p, at.clone()));
            } else {
                self.0.pop();
            }
        }
        None
    }

    fn remember(&mut self, doc: &Shown, place: usize, at: &Standing) {
        if self.0.last().is_some_and(|m| m.0 == place) {
            return;
        }
        if self.0.len() == REMEMBERED {
            self.0.remove(0);
        }
        self.0.push((place, before(doc, place), at.clone()));
    }
}

/// What a document's lines are translated with.
pub struct Translation<'a> {
    pub translator: &'a Translator,
    pub styles: &'a StyleTable,
    pub languages: Option<&'a Languages>,
    /// A piece of the document as the tables read it (a braille document in another encoding to North American).
    pub read: &'a dyn Fn(&Shown) -> Shown,
}

impl Translation<'_> {
    fn go_on(&self, at: &mut Standing, piece: &Shown) -> Result<String, EngineError> {
        self.translator.go_on(at, &(self.read)(piece).to_running(), Some(self.styles), self.languages)
    }

    /// The standing at the start of a document: its initial codes in force.
    fn start(&self) -> Result<Standing, EngineError> {
        let mut at = self.translator.begin();
        self.translator.go_on(&mut at, INITIAL, Some(self.styles), self.languages)?;
        Ok(at)
    }

    /// The standing at document place `place`.
    fn standing(&self, doc: &Shown, place: usize, memory: &mut Memory) -> Result<Standing, EngineError> {
        let (mut from, mut at) = match memory.nearest(doc, place) {
            Some(near) => near,
            None => {
                let mut at = self.start()?;
                let mut from = 0;
                if place > READ_BEFORE {
                    // From the start of a line of the text; of what stands before it, the codes.
                    let near = place - READ_BEFORE;
                    from = near + doc.text.chars().skip(near).take(READ_BEFORE).position(|c| c == '\n').map_or(READ_BEFORE, |n| n + 1);
                    self.go_on(&mut at, &codes_before(doc, from))?;
                }
                memory.remember(doc, from, &at);
                (from, at)
            }
        };
        // On the way, the standing at the start of a line of the text now and then: the next line up begins there.
        while place - from > REMEMBER_EVERY {
            let skip = from + REMEMBER_EVERY;
            let Some(n) = doc.text.chars().skip(skip).take(place - skip).position(|c| c == '\n') else { break };
            let to = skip + n + 1;
            self.go_on(&mut at, &doc.slice(from, to))?;
            memory.remember(doc, to, &at);
            from = to;
        }
        if from < place {
            self.go_on(&mut at, &doc.slice(from, place))?;
        }
        memory.remember(doc, place, &at);
        Ok(at)
    }

    /// The translated line of a line of the page, as running text; `drop` says which codes the tables write are left
    /// out (given a code's text).
    pub fn page_line(&self, doc: &Shown, line: &Line, memory: &mut Memory) -> Result<String, EngineError> {
        let chars: Vec<char> = doc.text.chars().collect();
        let cells: Vec<char> = line.text.trim_end().chars().collect();
        let code_at = |p: usize| {
            let k = doc.codes.partition_point(|c| c.1 <= p);
            doc.codes.get(k).copied().filter(|c| c.0 <= p)
        };
        // The place a cell comes from; the code it comes from, when its text stands on the page ([q~...], [d~...]).
        let place = |k: usize| line.sources.get(k);
        let code = |k: usize| place(k).and_then(code_at);
        let mut out = String::new();
        let mut k = 0;
        loop {
            while cells.get(k) == Some(&' ') {
                k += 1;
            }
            if k >= cells.len() {
                return Ok(out);
            }
            let mut end = k + 1;
            while end < cells.len() {
                let hyphen = end + 1 == cells.len() && matches!(cells[end], '-' | '\u{2011}') && place(end).is_none();
                let two_spaces = cells[end] == ' ' && cells.get(end + 1).map_or(true, |&c| c == ' ');
                // A single space goes with the cell after it: the layout gives most of them no place.
                let of = if cells[end] == ' ' { end + 1 } else { end };
                if two_spaces || code(of).is_some() != code(k).is_some() || (place(of).is_some() != place(k).is_some() && !hyphen) {
                    break;
                }
                end += 1;
            }
            if !out.is_empty() {
                out.push_str("  ");
            }
            let from = place(k).map(|p| code(k).map_or(p, |c| c.0));
            let to = place(end - 1).map(|p| code(end - 1).map_or(p + 1, |c| c.1));
            match (from, to) {
                (Some(from), Some(to)) if from < to => out.push_str(&self.text_run(doc, &chars, from, to, memory)?),
                _ => out.push_str(&self.cell_run(&cells[k..end])?),
            }
            k = end;
        }
    }

    /// The text of the document from place `from` to `to`: each code of it, then the text between them.
    fn text_run(&self, doc: &Shown, chars: &[char], from: usize, to: usize, memory: &mut Memory) -> Result<String, EngineError> {
        let mut at = self.standing(doc, from, memory)?;
        let mut out = String::new();
        let mut p = from;
        while p < to {
            let next = doc.codes.iter().find(|c| c.0 >= p).copied().filter(|c| c.0 < to);
            let (end, is_code) = match next {
                Some((s, e)) if s == p => (if doc.is_own_break(e) { e + 1 } else { e }, true),
                Some((s, _)) => (s, false),
                None => (to, false),
            };
            let mut piece = self.go_on(&mut at, &doc.slice(p, end))?;
            // The space the engine puts at the end of a piece that has none.
            if chars.get(end - 1) != Some(&' ') && piece.ends_with(' ') {
                piece.pop();
            }
            out.push_str(&if is_code { without_codes(&piece) } else { piece });
            p = end;
        }
        Ok(out)
    }

    /// Cells the page brought itself: a row of the same guide dots as full stops, else their translation.
    fn cell_run(&self, cells: &[char]) -> Result<String, EngineError> {
        if cells.len() > 1 && matches!(cells[0], '"' | '.') && cells.iter().all(|c| *c == cells[0]) {
            return Ok(".".repeat(cells.len()));
        }
        let mut out = self.go_on(&mut self.start()?, &Shown::plain(&cells.iter().collect::<String>()))?;
        if cells.last() != Some(&' ') && out.ends_with(' ') {
            out.pop();
        }
        Ok(out)
    }

    /// The translated line of a coded row, the document's places `from` to `to`, as running text.
    pub fn coded_row(&self, doc: &Shown, from: usize, to: usize, memory: &mut Memory) -> Result<String, EngineError> {
        let mut at = self.standing(doc, from, memory)?;
        self.go_on(&mut at, &doc.slice(from, to))
    }
}

/// The text and codes before `place`, as a number that changes when they do.
fn before(doc: &Shown, place: usize) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let end = doc.text.char_indices().nth(place).map_or(doc.text.len(), |(k, _)| k);
    doc.text.as_bytes()[..end].hash(&mut h);
    doc.codes.partition_point(|c| c.1 <= place).hash(&mut h);
    h.finish()
}

/// Every code of `doc` before `place`, with the line breaks between them.
fn codes_before(doc: &Shown, place: usize) -> Shown {
    // In one walk through the text: a book has thousands of codes.
    let mut out = Shown::default();
    let mut chars = doc.text.chars().enumerate().peekable();
    let mut inner = doc.inner.iter().peekable();
    let mut len = 0;
    for &(s, e) in doc.codes.iter().take_while(|c| c.1 <= place) {
        while chars.next_if(|c| c.0 < s).is_some() {}
        let (from, byte) = (len, out.text.len());
        while let Some((_, c)) = chars.next_if(|c| c.0 < e) {
            out.text.push(c);
            len += 1;
        }
        // The editor's own line break after the code goes with it.
        let mut name = out.text[byte..].chars();
        (name.next(), name.next_back());
        if crate::doctext::breaks_line(name.as_str()) && chars.next_if(|c| c.1 == '\n').is_some() {
            out.text.push('\n');
            len += 1;
        }
        out.codes.push((from, from + e - s));
        while inner.next_if(|c| c.0 < s).is_some() {}
        while let Some(c) = inner.next_if(|c| c.1 <= e) {
            out.inner.push((from + c.0 - s, from + c.1 - s));
        }
    }
    out
}

/// What the document's codes leave on the translated line: [q~text] its text, [d~text] its text and a space, a tab two
/// spaces, any other nothing.
fn without_codes(running: &str) -> String {
    let mut out = String::new();
    let mut rest = running;
    while let Some(open) = rest.find(OPEN) {
        out.push_str(&rest[..open]);
        let code = &rest[open + OPEN.len_utf8()..];
        let Some(close) = code.find(CLOSE) else { break };
        rest = &code[close + CLOSE.len_utf8()..];
        let code = &code[..close];
        let tab = |t: &str| code.strip_prefix(t).and_then(|r| r.chars().next()).is_some_and(|c| c.is_ascii() && !c.is_ascii_alphabetic());
        if let Some(text) = code.strip_prefix("q~").or(code.strip_prefix("Q~")) {
            out.push_str(text);
        } else if let Some(text) = code.strip_prefix("d~").or(code.strip_prefix("D~")) {
            out.push_str(text);
            out.push(' ');
        } else if code.starts_with(['#', '>']) || matches!(code, "taa" | "tab" | "tas") || ["taa", "tab", "tas"].iter().any(|t| tab(t)) {
            out.push_str("  ");
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::TableSet;
    use crate::format::{format, Layout};

    /// The translated line of each line of `doc` that has text, laid out `cells` wide, by a shipped table.
    fn lines(table: &str, doc: &Shown, layout: &Layout) -> Vec<String> {
        let set = TableSet::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tables")).unwrap();
        let translator = set.translator(table).unwrap();
        let styles = StyleTable::from_text([("initial", "", "")]);
        let t = Translation { translator: &translator, styles: &styles, languages: None, read: &|s| s.clone() };
        let mut memory = Memory::default();
        let mut out = Vec::new();
        for page in format(doc, layout, None) {
            for line in page.lines.iter().filter(|l| !l.text.trim().is_empty()) {
                let once = t.page_line(doc, line, &mut memory).unwrap();
                // The same line reached with nothing remembered reads the same.
                assert_eq!(once, t.page_line(doc, line, &mut Memory::default()).unwrap());
                out.push(once);
            }
        }
        out
    }

    #[test]
    fn a_line_is_read_with_what_the_text_before_it_left_in_force() {
        // A grade 1 passage begun on the first line: "c" on the second is the letter, not "can".
        let doc = Shown::marked("[p];;;ab cd ef gh ij c kl;' c");
        assert_eq!(lines("enuncb", &doc, &Layout::braille(16, 25)), ["ab cd ef gh", "ij c kl can"]);
        // A grade code in the paragraph.
        let doc = Shown::marked("[p]the [g1l]the the the the");
        assert_eq!(lines("enuncp", &doc, &Layout::braille(16, 25)), ["! the the", "the the"]);
    }

    #[test]
    fn codes_before_a_place_are_the_codes_with_their_own_line_breaks() {
        let doc = Shown::marked("[p]ab [g1]c[es~h1.]d[l]e\nf[p]g[q~x[g2]y]h[p]");
        let len = doc.text.chars().count();
        for place in 0..=len {
            let mut slow = Shown::default();
            for &(s, e) in doc.codes.iter().take_while(|c| c.1 <= place) {
                slow.push(&doc.slice(s, if doc.is_own_break(e) { e + 1 } else { e }));
            }
            let fast = codes_before(&doc, place);
            assert_eq!((fast.text, fast.codes, fast.inner), (slow.text, slow.codes, slow.inner), "{place}");
        }
    }

    #[test]
    fn a_line_far_down_reads_the_same_from_wherever_the_caret_came() {
        let set = TableSet::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tables")).unwrap();
        let translator = set.translator("enuncb").unwrap();
        let styles = StyleTable::from_text([("initial", "", "")]);
        let t = Translation { translator: &translator, styles: &styles, languages: None, read: &|s| s.clone() };
        let doc = Shown::marked(&(0..1500).map(|n| format!("[p],! cat{} sat on ! mat4", if n == 1400 { " ;;;c d" } else { "" })).collect::<String>());
        let pages = format(&doc, &Layout::braille(40, 25), None);
        let lines: Vec<&Line> = pages.iter().flat_map(|p| &p.lines).filter(|l| !l.text.trim().is_empty()).collect();
        let fresh = |l: &Line| t.page_line(&doc, l, &mut Memory::default()).unwrap();
        let mut memory = Memory::default();
        // Down to the end, up a good way, a jump to the start and back.
        let way = (1490..1500).chain((1380..1500).rev()).chain([0, 1, 1499, 1401, 1400]);
        for k in way {
            assert_eq!(t.page_line(&doc, lines[k], &mut memory).unwrap(), fresh(lines[k]), "{k}");
            assert!(memory.0.len() <= REMEMBERED);
        }
    }

    #[test]
    fn the_documents_codes_are_not_on_the_line() {
        let doc = Shown::marked("[p]ab[>]cd[q~xx]ef");
        let out = lines("enuncb", &doc, &Layout::braille(40, 25));
        assert!(!out[0].contains(OPEN), "{out:?}");
        assert_eq!(out, ["about  could  xx  ef"]);
        assert_eq!(without_codes("a\u{1c}d~bc\u{1f}\u{1c}q~d\u{1f}\u{1c}g1\u{1f}\u{1c}tab:5\u{1f}e"), "abc d  e");
    }

    #[test]
    fn the_coded_row_is_taken_in_the_coded_view() {
        let doc = Shown::marked("[p]first[p]second");
        let view = View::coded(&doc, 65);
        let len = doc.text.chars().count();
        let at = doc.text.find("second").unwrap() + 2;
        let (from, to) = coded_row_span(&view, len, at);
        let text = doc.slice(from, to).text;
        assert!(text.contains("second") && !text.contains("first"), "{text}");
    }
}
