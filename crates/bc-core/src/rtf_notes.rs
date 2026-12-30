//! The notes, headers and footers of an RTF file. wordcraft-formats leaves them out, so each is taken out of the file
//! here, read as a file of its own with the main file's tables of fonts and styles, and put into the document model
//! where a .doc file's are: a note at its mark in the text, a header and footer in its section.

use std::sync::Arc;
use wordcraft_doc::para::{InlineObject, NoteKind, Paragraph};
use wordcraft_doc::props::VertAlign;
use wordcraft_doc::section::NumFormat;
use wordcraft_doc::{Block, Document, Part, PartKind};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// The note's text has no mark of its own ("\chftn"): the mark is typed.
    Note(NoteKind, bool),
    /// Of the section with this number, counted from 0.
    Header(usize),
    Footer(usize),
}

#[derive(Debug, Default)]
pub struct Parts {
    mark: String,
    parts: Vec<(Kind, Vec<u8>)>,
    /// The formats and the first numbers of the footnotes and the endnotes.
    pub formats: [NumFormat; 2],
    pub starts: [u32; 2],
}

/// One token of the file: an opening or closing brace, a control word with its number, or anything else.
pub(crate) enum Token<'a> {
    Open,
    Close,
    Star,
    Word(&'a str, Option<i64>),
    Other,
}

/// The token at `i` and where the next one begins.
pub(crate) fn token(bytes: &[u8], i: usize) -> (Token<'_>, usize) {
    match bytes[i] {
        b'{' => (Token::Open, i + 1),
        b'}' => (Token::Close, i + 1),
        b'\\' => match bytes.get(i + 1) {
            Some(c) if c.is_ascii_alphabetic() => {
                let end = i + 1 + bytes[i + 1..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
                let word = std::str::from_utf8(&bytes[i + 1..end]).unwrap_or_default();
                let sign = usize::from(bytes.get(end) == Some(&b'-'));
                let digits = bytes.get(end + sign..).unwrap_or_default().iter().take_while(|c| c.is_ascii_digit()).count();
                let (number, mut next) = match digits {
                    0 => (None, end),
                    _ => (std::str::from_utf8(&bytes[end..end + sign + digits]).ok().and_then(|n| n.parse().ok()), end + sign + digits),
                };
                next += usize::from(bytes.get(next) == Some(&b' '));
                if word == "bin" {
                    next = next.saturating_add(usize::try_from(number.unwrap_or(0)).unwrap_or(0)).min(bytes.len());
                }
                (Token::Word(word, number), next)
            }
            Some(b'*') => (Token::Star, i + 2),
            _ => (Token::Other, (i + 2).min(bytes.len())),
        },
        _ => (Token::Other, i + 1),
    }
}

/// The end of the group that opens at `open`, after its closing brace.
pub(crate) fn group_end(bytes: &[u8], open: usize) -> usize {
    let (mut depth, mut i) = (0usize, open);
    while i < bytes.len() {
        let (t, next) = token(bytes, i);
        match t {
            Token::Open => depth += 1,
            Token::Close => depth -= 1,
            _ => {}
        }
        i = next;
        if depth == 0 {
            break;
        }
    }
    i
}

/// The word a group that opens at `open` begins with, and where its contents go on.
pub(crate) fn first_word(bytes: &[u8], open: usize) -> Option<(&str, usize)> {
    let mut i = open + 1;
    while i < bytes.len() {
        let (t, next) = token(bytes, i);
        match t {
            Token::Star => {}
            Token::Other if matches!(bytes[i], b'\r' | b'\n') => {}
            Token::Word(w, _) => return Some((w, next)),
            _ => return None,
        }
        i = next;
    }
    None
}

/// The file with a mark in place of each note and nothing in place of its headers and footers, and what was taken.
pub fn take(bytes: &[u8]) -> (Vec<u8>, Parts) {
    let has = |what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
    let mut found = Parts { starts: [1, 1], ..Parts::default() };
    if ![&b"\\footnote"[..], b"\\header", b"\\footer"].iter().any(|w| has(w)) {
        return (bytes.to_vec(), found);
    }
    found.mark = (0..).map(|n| format!("zqn{}z", "x".repeat(n))).find(|m| !has(m.as_bytes())).unwrap_or_default();
    let mut out = Vec::with_capacity(bytes.len());
    // The file up to the end of its tables, which every part begins with.
    let mut tables = 0;
    let (mut depth, mut section, mut i) = (0usize, 0, 0);
    while i < bytes.len() {
        let (t, next) = token(bytes, i);
        match t {
            Token::Open => {
                if let Some((word, contents)) = first_word(bytes, i) {
                    let kind = match word {
                        "footnote" => Some(Kind::Note(NoteKind::Footnote, false)),
                        "header" | "headerr" => Some(Kind::Header(section)),
                        "footer" | "footerr" => Some(Kind::Footer(section)),
                        _ => None,
                    };
                    if let Some(kind) = kind {
                        let end = group_end(bytes, i);
                        let mut inner = &bytes[contents.min(end)..end];
                        let kind = match kind {
                            Kind::Note(..) => {
                                let mut kind = NoteKind::Footnote;
                                if let (Token::Word("ftnalt", _), next) = inner.first().map_or((Token::Other, 0), |_| token(inner, 0)) {
                                    (kind, inner) = (NoteKind::Endnote, &inner[next.min(inner.len())..]);
                                }
                                Kind::Note(kind, !inner.windows(6).any(|w| w == b"\\chftn"))
                            }
                            other => other,
                        };
                        if matches!(kind, Kind::Note(..)) {
                            out.extend_from_slice(format!("{{{}{}n}}", found.mark, found.parts.len()).as_bytes());
                        }
                        let mut part = if tables > 0 { bytes[..tables].to_vec() } else { b"{\\rtf1\\ansi ".to_vec() };
                        part.extend_from_slice(b"\\pard\\plain ");
                        part.extend_from_slice(inner);
                        found.parts.push((kind, part));
                        i = end;
                        continue;
                    }
                    if depth == 1 && matches!(word, "fonttbl" | "colortbl" | "stylesheet" | "listtable" | "listoverridetable") {
                        let end = group_end(bytes, i);
                        out.extend_from_slice(&bytes[i..end]);
                        (tables, i) = (end, end);
                        continue;
                    }
                }
                depth += 1;
            }
            Token::Close => depth = depth.saturating_sub(1),
            Token::Word("sect", _) => section += 1,
            Token::Word(word, number) => found.numbering(word, number),
            _ => {}
        }
        out.extend_from_slice(&bytes[i..next]);
        i = next;
    }
    (out, found)
}

impl Parts {
    /// How the notes are numbered (\ftnnar, \aftnstart1 and their like).
    fn numbering(&mut self, word: &str, number: Option<i64>) {
        let (which, rest) = match (word.strip_prefix("aftn"), word.strip_prefix("ftn")) {
            (Some(rest), _) => (1, rest),
            (_, Some(rest)) => (0, rest),
            _ => return,
        };
        self.formats[which] = match rest {
            "nar" => NumFormat::Decimal,
            "nalc" => NumFormat::LowerLetter,
            "nauc" => NumFormat::UpperLetter,
            "nrlc" => NumFormat::LowerRoman,
            "nruc" => NumFormat::UpperRoman,
            "start" => {
                self.starts[which] = number.and_then(|n| u32::try_from(n).ok()).unwrap_or(1).max(1);
                return;
            }
            _ => return,
        };
    }

    /// Puts what was taken into the document read from the rest of the file.
    pub fn put(&self, doc: &mut Document) {
        let first = doc.parts.keys().next_back().map_or(1, |k| k + 1);
        for (n, (kind, bytes)) in self.parts.iter().enumerate() {
            let Ok(mut read) = wordcraft_formats::rtf::import(bytes) else { continue };
            without_deleted(&mut read.body);
            if let (Kind::Note(..), Some(Block::Para(p))) = (kind, read.body.first_mut().map(Arc::make_mut)) {
                // The space or tab between the note's mark and its text.
                let lead = p.text.len() - p.text.trim_start_matches([' ', '\t', '\u{a0}']).len();
                let _ = p.delete(0, lead);
            }
            let kind = match kind {
                Kind::Note(NoteKind::Footnote, _) => PartKind::Footnote,
                Kind::Note(..) => PartKind::Endnote,
                Kind::Header(_) => PartKind::Header,
                Kind::Footer(_) => PartKind::Footer,
            };
            doc.parts.insert(first + n as u32, Part { kind, blocks: read.body, body: Default::default() });
        }
        if !self.parts.is_empty() {
            self.marks(&mut doc.body, first);
        }
        // The sections: the paragraph that ends each has its settings, the last section's are the document's.
        let mut sections: Vec<_> = doc.body.iter_mut().filter(|b| matches!(&***b, Block::Para(p) if p.section.is_some())).filter_map(|b| match Arc::make_mut(b) {
            Block::Para(p) => p.section.as_deref_mut(),
            Block::Table(_) => None,
        }).collect();
        sections.push(&mut doc.last_section);
        for (n, (kind, _)) in self.parts.iter().enumerate() {
            let id = Some(first + n as u32).filter(|id| doc.parts.contains_key(id));
            match *kind {
                Kind::Header(s) if s < sections.len() => sections[s].headers.default = id,
                Kind::Footer(s) if s < sections.len() => sections[s].footers.default = id,
                _ => {}
            }
        }
    }

    /// Puts a note in place of each mark.
    fn marks(&self, blocks: &mut [Arc<Block>], first: u32) {
        for block in blocks {
            match Arc::make_mut(block) {
                Block::Para(p) => {
                    while let Some((from, to, n)) = self.next(&p.text) {
                        let _ = p.delete(from, to);
                        let Some((Kind::Note(kind, typed), _)) = self.parts.get(n) else { continue };
                        let mark = if *typed { typed_mark(p, from) } else { String::new() };
                        let at = from - mark.len();
                        let _ = p.delete(at, from);
                        let _ = p.insert_object(at, InlineObject::NoteRef { kind: *kind, id: first + n as u32, custom: mark }, &Default::default());
                    }
                }
                Block::Table(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| self.marks(&mut c.blocks, first)),
            }
        }
    }

    /// The first mark in a text: its place and the part it stands for.
    fn next(&self, text: &str) -> Option<(usize, usize, usize)> {
        let at = text.find(&self.mark)?;
        let rest = &text[at + self.mark.len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let n = rest[..digits].parse().ok().filter(|_| rest[digits..].starts_with('n'))?;
        Some((at, at + self.mark.len() + digits + 1, n))
    }
}

/// The mark a user typed for the note at `at`: the raised characters before it, else the one sign before it.
fn typed_mark(p: &Paragraph, at: usize) -> String {
    let raised = p.run_ranges().find(|(r, _)| r.start < at && at <= r.end).filter(|(_, c)| c.vert_align == Some(VertAlign::Superscript)).map(|(r, _)| p.text[r.start..at].trim_start().to_string());
    raised.unwrap_or_else(|| p.text[..at].chars().next_back().filter(|c| !c.is_alphanumeric() && !c.is_whitespace()).map(String::from).unwrap_or_default())
}

/// Takes out the text deleted with changes tracked; its paragraph marks stay, as in a .doc file.
pub fn without_deleted(blocks: &mut [Arc<Block>]) {
    for block in blocks {
        match Arc::make_mut(block) {
            Block::Para(p) => {
                for r in p.deleted_ranges().into_iter().rev() {
                    let _ = p.delete(r.start, r.end);
                }
            }
            Block::Table(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| {
                without_deleted(&mut c.blocks);
                // Some programs end the last paragraph of a cell before the cell, which leaves an empty one after it.
                while c.blocks.len() > 1 && c.blocks.last().and_then(|b| b.as_para()).is_some_and(|p| p.text.is_empty()) {
                    c.blocks.pop();
                }
            }),
        }
    }
}
