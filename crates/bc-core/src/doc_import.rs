//! Word 6 to 2003 import (.doc, spec B20): the file is read by WordCraft's reader of the binary format into its
//! document model (paragraphs with their styles, runs, lists, tables, notes, fields, sections), and that model is
//! written as the internal text the .doc reader of the Word recipe gives: style codes from the Word style map (its
//! text form), emphasis, superscript and subscript, font and language codes, tabs and line codes, tables, notes,
//! hyperlink marks, page marks and the headers and footers. The recipe's steps from the character map on follow
//! (import_chain, Recipe::Doc).
//!
//! The model is read as it is: what it does not keep (the formatting boundaries of the file, the field
//! instructions it has resolved, pictures, equations) is not seen here. Each rule that had to be guessed is marked
//! INFERENCE.

use std::collections::HashMap;

use wordcraft_doc::para::{InlineObject, NoteKind, Paragraph, LINE_BREAK, NB_HYPHEN, OBJ, PAGE_BREAK};
use wordcraft_doc::props::{Align, CharProps, Underline, VertAlign};
use wordcraft_doc::section::{SectionProps, SectionStart};
use wordcraft_doc::{Block, Document};

use crate::word::{Options, PrintPages};

const O: char = '\x1c';
const C: char = '\x1f';
const DLE: char = '\x10';

/// How a paragraph may join its neighbour (AggregateForward, AggregateBackward): Never, Always, IfSameName,
/// IfSameCategory.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Join {
    #[default]
    Never,
    Always,
    SameName,
    SameCategory,
}

/// One block of the style map's text form as the .doc reader keeps it (spec B20.2, the style map).
#[derive(Debug, Clone, Default)]
struct Entry {
    mapped: String,
    level: i64,
    category: String,
    forward: Join,
    backward: Join,
    /// Ignore: 0 never, 1 when empty, 2 when it holds no letter or digit, 3 always (the reader's default is 2).
    ignore: u8,
    /// IgnoreContents: 2 when it holds no letter or digit, 3 always.
    ignore_contents: u8,
    ignore_superscript: bool,
    ignore_centering: bool,
}

/// A style name as the map compares it: spaces and underscores alike, case ignored. INFERENCE: the reader finds
/// a BuiltIn block through its table of the 300 built-in style names, which the model's names stand for here.
fn key(name: &str) -> String {
    name.trim().replace(' ', "_").to_lowercase()
}

/// The style map's text form (spec 28 6e) read for the .doc reader: BuiltIn, User and AltText blocks by name.
fn read_map(text: &str) -> Result<HashMap<String, Entry>, String> {
    let mut map = HashMap::new();
    let mut lines = text.lines().map(|l| l.split('#').next().unwrap_or("").trim()).filter(|l| !l.is_empty());
    while let Some(line) = lines.next() {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        if !matches!(kind, "BuiltIn" | "User" | "AltText") {
            return Err(format!("style map: unknown block {kind}"));
        }
        let name = if kind == "AltText" { "AltText".to_string() } else { rest.trim().trim_matches('"').to_string() };
        if lines.next() != Some("{") {
            return Err(format!("style map: {{ expected after {name}"));
        }
        let mut e = Entry { ignore: 2, ..Entry::default() };
        loop {
            let Some(l) = lines.next() else { return Err("style map: block not closed".into()) };
            if l == "}" {
                break;
            }
            let Some((k, v)) = l.split_once('=') else { return Err(format!("style map: {l}")) };
            let v = v.trim().trim_matches('"');
            let join = || match v {
                "Always" => Join::Always,
                "IfSameName" => Join::SameName,
                "IfSameCategory" => Join::SameCategory,
                _ => Join::Never,
            };
            let when = || match v {
                "Never" => 0,
                "IfEmpty" => 1,
                "IfOrnamental" => 2,
                "Always" => 3,
                _ => 0,
            };
            match k.trim() {
                "MappedName" => e.mapped = v.to_string(),
                "Level" => e.level = v.parse().unwrap_or(0),
                "Category" => e.category = v.to_string(),
                "AggregateForward" => e.forward = join(),
                "AggregateBackward" => e.backward = join(),
                "Ignore" => e.ignore = when(),
                "IgnoreContents" => e.ignore_contents = when(),
                "IgnoreSuperscript" => e.ignore_superscript = crate::word::boolean(v, false),
                "IgnoreCentering" => e.ignore_centering = crate::word::boolean(v, false),
                "IgnoreEmphases" | "DisableInToc" | "MappedNameInNote" | "AggregationStyle" => {}
                other => return Err(format!("style map: unknown key {other}")),
            }
        }
        map.insert(key(&name), e);
    }
    Ok(map)
}

/// A paragraph made, waiting for the next one (the reader writes one paragraph late, to join neighbours).
#[derive(Debug, Default)]
struct Para {
    name: String,
    entry: Entry,
    text: String,
    /// Written after the paragraph's end code: its footnotes.
    deferred: String,
    /// Direct formatting: the paragraph's own alignment other than left or justified.
    direct: Option<Align>,
    /// The tentative para. of an unnamed paragraph (cleared when the next one is unnamed too).
    tentative: bool,
    empty: bool,
    space_before: bool,
}

struct Writer<'a> {
    doc: &'a Document,
    map: HashMap<String, Entry>,
    opt: &'a Options,
    out: String,
    pending: Option<Para>,
    /// The previous paragraph was dropped by the map (or there was none).
    after_ignored: bool,
    endnotes: String,
    notes: [u32; 2],
    counters: wordcraft_doc::numbering::Counters,
    page: i64,
    font: String,
    lang: String,
    in_table: bool,
}

/// The internal text of a .doc file (UTF-8, codes as 0x1C name 0x1F), with the style map's text form.
pub fn import(bytes: &[u8], map_text: &str, opt: &Options) -> Result<Vec<u8>, String> {
    if wordcraft_docbin::is_encrypted(bytes) {
        return Err("This Word document is encrypted (password protected) and cannot be imported.".into());
    }
    let doc = wordcraft_docbin::read(bytes).map_err(|e| format!("Cannot read this Word file: {e}"))?;
    let map = if map_text.is_empty() { HashMap::new() } else { read_map(map_text)? };
    Ok(write(&doc, map, opt).into_bytes())
}

fn write(doc: &Document, map: HashMap<String, Entry>, opt: &Options) -> String {
    let mut w = Writer {
        doc,
        map,
        opt,
        out: String::new(),
        pending: None,
        after_ignored: true,
        endnotes: String::new(),
        notes: [0, 0],
        counters: Default::default(),
        page: 1,
        font: String::new(),
        lang: String::new(),
        in_table: false,
    };
    // The sections in order: each paragraph that ends one carries its properties, the last section's are the
    // document's.
    let mut sections: Vec<&SectionProps> = doc.body.iter().filter_map(|b| b.as_para().and_then(|p| p.section.as_deref())).collect();
    sections.push(&doc.last_section);
    w.headers(sections[0]);
    let mut next = 1;
    for block in &doc.body {
        w.block(block);
        if let Some(Some(_)) = block.as_para().map(|p| p.section.as_ref()) {
            w.flush();
            if let Some(s) = sections.get(next) {
                w.section_break(s);
            }
            next += 1;
        }
    }
    w.flush();
    // Trailing line codes go; the endnotes follow at the very end.
    let line = format!("{O}l{C}");
    while w.out.ends_with(&line) {
        w.out.truncate(w.out.len() - line.len());
    }
    let endnotes = std::mem::take(&mut w.endnotes);
    w.out.push_str(&endnotes);
    w.out
}

fn code(name: &str) -> String {
    format!("{O}{name}{C}")
}

fn has_letters(s: &str) -> bool {
    let mut in_code = false;
    s.chars().any(|c| {
        match c {
            O => in_code = true,
            C => in_code = false,
            _ => {}
        }
        !in_code && c.is_alphanumeric()
    })
}

impl Writer<'_> {
    fn entry(&self, name: &str) -> Option<&Entry> {
        self.map.get(&key(name))
    }

    /// A Word style's name by its id.
    fn style_name(&self, id: Option<&str>) -> String {
        id.and_then(|id| self.doc.styles.get(id)).map(|s| s.name.clone()).unwrap_or_else(|| "Normal".into())
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Para(p) => self.paragraph(p),
            Block::Table(t) => {
                // Spec B20.2 step 6: [htbs], a line code before each later paragraph of the table, a tab code
                // between cells, [htbe]. INFERENCE: paragraphs in a table are written as their text, without
                // style codes.
                self.flush();
                let outer = self.in_table;
                self.in_table = true;
                self.out.push_str(&code("htbs"));
                let mut first = true;
                for row in &t.rows {
                    for (k, cell) in row.cells.iter().enumerate() {
                        if k > 0 {
                            self.out.push_str(&code(">"));
                        }
                        for b in &cell.blocks {
                            if let Block::Para(p) = &**b {
                                // A paragraph after a row end or a paragraph mark in a cell; the first one of a later
                                // cell follows its tab code instead.
                                if !first && !self.out.ends_with(&code(">")) {
                                    self.out.push_str(&code("<"));
                                }
                                first = false;
                                let text = self.runs(p, None).0;
                                self.out.push_str(&text);
                            } else {
                                self.block(b);
                            }
                        }
                    }
                }
                self.out.push_str(&code("htbe"));
                self.in_table = outer;
            }
        }
    }

    /// A paragraph of the main text (spec B20.2 step 7): its text, then joined to the waiting paragraph or written
    /// after it.
    fn paragraph(&mut self, p: &Paragraph) {
        let resolved = self.doc.styles.resolve_para(&p.props);
        let word_name = self.style_name(p.props.style.as_deref());
        let entry = self.entry(&word_name).cloned();
        let mut deferred = String::new();
        let (mut text, _) = self.runs(p, Some(&mut deferred));
        // A list paragraph starts with its number and a space.
        if let Some(n) = resolved.numbering.filter(|n| n.num != 0) {
            if let Some((label, _)) = self.counters.next_label(&self.doc.numbering, n.num, n.level) {
                text.insert_str(0, &format!("{label} "));
            }
        }
        let empty = text.is_empty();
        if empty && self.opt.skipped_lines {
            self.flush();
            self.out.push_str(&code("l"));
            self.out.push_str(&code("<"));
        }
        let entry_or = entry.clone().unwrap_or(Entry { ignore: 2, ..Entry::default() });
        let dropped = match entry_or.ignore {
            1 => empty,
            2 => entry.is_some() && !has_letters(&text),
            3 => true,
            _ => false,
        };
        if dropped {
            self.flush();
            self.after_ignored = true;
            return;
        }
        if entry_or.ignore_contents == 3 || (entry_or.ignore_contents == 2 && !has_letters(&text)) {
            text = code("idle~stripped_by_wrdpost.sbt");
        }
        let direct = p.props.align.filter(|a| !matches!(a, Align::Left | Align::Justify));
        let mut para = Para {
            name: entry_or.mapped.clone(),
            entry: entry_or,
            text,
            deferred,
            direct,
            tentative: false,
            empty,
            space_before: resolved.space_before > 0.0,
        };
        if para.name.is_empty() || para.name.eq_ignore_ascii_case("none") {
            para.name.clear();
            // INFERENCE (spec B20.2 step 7): an unnamed paragraph after a dropped or named one, or the first, takes
            // para. (h1., joined to same-named neighbours, when centred); a second unnamed one in a row is plain
            // text and the first loses its tentative name.
            let prev_unnamed = self.pending.as_ref().is_some_and(|q| q.tentative || q.name.is_empty());
            if prev_unnamed && !self.after_ignored {
                if let Some(q) = self.pending.as_mut() {
                    if q.tentative {
                        q.name.clear();
                        q.tentative = false;
                    }
                }
            } else if direct == Some(Align::Center) {
                para.name = "h1.".into();
                para.entry.forward = Join::SameName;
                para.entry.backward = Join::SameName;
                para.direct = None;
            } else {
                para.name = "para.".into();
                para.tentative = true;
            }
        }
        if para.entry.ignore_centering && para.direct == Some(Align::Center) {
            para.direct = None;
        }
        self.after_ignored = false;
        if let Some(prev) = self.pending.as_mut() {
            let same = !prev.name.is_empty() && prev.name == para.name && prev.direct.is_none() && para.direct.is_none();
            let allows = |j: Join| match j {
                Join::Never => false,
                Join::Always => true,
                Join::SameName => same,
                // INFERENCE: the category is the map's Category value.
                Join::SameCategory => !prev.entry.category.is_empty() && prev.entry.category == para.entry.category,
            };
            if allows(prev.entry.forward) && allows(para.entry.backward) {
                let sep = if para.entry.level > 0 { code(&format!("hl{}", para.entry.level)) } else { code("l") };
                prev.text.push_str(&sep);
                prev.text.push_str(&para.text);
                prev.deferred.push_str(&para.deferred);
                prev.entry.forward = para.entry.forward;
                return;
            }
        }
        self.flush();
        self.pending = Some(para);
    }

    /// The waiting paragraph written (spec B20.2 step 7).
    fn flush(&mut self) {
        let Some(p) = self.pending.take() else { return };
        if !p.name.is_empty() && p.direct.is_none() {
            self.out.push_str(&code(&format!("es~{}", p.name)));
            if p.entry.level > 1 {
                self.out.push_str(&code(&format!("hl{}", p.entry.level)));
            }
            self.out.push_str(&p.text);
            self.out.push_str(&code(&format!("ee~{}", p.name)));
        } else if p.direct == Some(Align::Center) {
            self.out.push_str(&code("hds"));
            self.out.push_str(&p.text);
            self.out.push_str(&code("hde"));
        } else {
            if p.space_before && p.empty {
                self.out.push_str(&code("sk1"));
            }
            self.out.push_str(&p.text);
            self.out.push_str(&code("l"));
        }
        self.out.push_str(&p.deferred);
    }

    /// A paragraph's text with its character codes (spec B20.2 steps 4 and 5); notes go to `deferred` (the main
    /// text) or are written in place (`None`: a note, a table cell, a header). The second value says whether the
    /// paragraph held a tab inside a table of contents.
    fn runs(&mut self, p: &Paragraph, mut deferred: Option<&mut String>) -> (String, bool) {
        let opt = self.opt;
        let style_id = p.props.style.as_deref();
        let style_chr = style_id.map(|s| self.doc.styles.para_style_props(s).1).unwrap_or_default();
        let style_entry = self.entry(&self.style_name(style_id)).cloned().unwrap_or_default();
        let base = self.doc.styles.resolve_char(style_id, &CharProps::default());
        let mut out = String::new();
        // Each character with the run it is in.
        let mut props: Vec<(char, &CharProps)> = Vec::with_capacity(p.text.len());
        let mut at = 0;
        for run in &p.runs {
            let end = (at + run.len).min(p.text.len());
            if let Some(s) = p.text.get(at..end) {
                props.extend(s.chars().map(|c| (c, &run.props)));
            }
            at = end;
        }
        if let Some(rest) = p.text.get(at..) {
            static NONE: std::sync::OnceLock<CharProps> = std::sync::OnceLock::new();
            let none = NONE.get_or_init(CharProps::default);
            props.extend(rest.chars().map(|c| (c, none)));
        }
        let flags = |c: &CharProps| {
            let r = self.doc.styles.resolve_char(style_id, c);
            let b = !opt.ignore_bold && r.bold && !(base.bold || style_chr.bold == Some(true));
            let i = !opt.ignore_italics && r.italic && !(base.italic || style_chr.italic == Some(true));
            let u = !opt.ignore_underline && r.underline != Underline::None && base.underline == Underline::None;
            (b, i, u, r.vert_align)
        };
        let (mut b, mut i, mut u) = (false, false, false);
        let mut vert = VertAlign::Baseline;
        let mut char_style = String::new();
        let mut link: Option<String> = None;
        let mut objects = p.objects.iter();
        let mut breaks = 0;
        let mut toc = false;
        let tabs = p.text.matches('\t').count();
        let mut tab_no = 0;
        for (k, &(ch, cp)) in props.iter().enumerate() {
            let (fb, fi, fu, fv) = flags(cp);
            if ch != '\n' {
                breaks = 0;
            }
            // Codes change only before a character above the space.
            if ch > ' ' {
                if cp.link != link {
                    if link.is_some() {
                        out.push(DLE);
                    }
                    if let Some(url) = &cp.link {
                        out.push(DLE);
                        out.push_str(url);
                        out.push(DLE);
                    }
                    link = cp.link.clone();
                }
                if fv != vert {
                    match vert {
                        VertAlign::Superscript => out.push_str(&code("pe")),
                        VertAlign::Subscript => out.push_str(&code("be")),
                        VertAlign::Baseline => {}
                    }
                    match fv {
                        VertAlign::Superscript if !style_entry.ignore_superscript => out.push_str(&code("ps")),
                        VertAlign::Subscript => out.push_str(&code("bs")),
                        _ => {}
                    }
                    vert = if fv == VertAlign::Superscript && style_entry.ignore_superscript { VertAlign::Baseline } else { fv };
                }
                let name = self.char_style_name(cp.style.as_deref());
                if name != char_style {
                    if !char_style.is_empty() {
                        let open = code(&format!("es~{char_style}"));
                        if out.ends_with(&open) {
                            out.truncate(out.len() - open.len());
                        } else {
                            out.push_str(&code(&format!("ee~{char_style}")));
                        }
                    }
                    if !name.is_empty() {
                        out.push_str(&code(&format!("es~{name}")));
                    }
                    char_style = name;
                }
                // INFERENCE: a font named on the run itself, as the docx chain writes it ([font] when the run has
                // none after one that had); the font of the style is not written.
                let font = cp.font.clone().unwrap_or_default();
                if font != self.font {
                    out.push_str(&if font.is_empty() { code("font") } else { code(&format!("font~{font}")) });
                    self.font = font;
                }
                // INFERENCE (STILL UNKNOWN B20-3, the language name table): the model's language tag, its first
                // part, as the docx chain writes it.
                let lang = cp.lang.as_deref().map(|l| l.split('-').next().unwrap_or("").to_string()).unwrap_or_default();
                if !opt.ignore_lang && !lang.is_empty() && lang != self.lang {
                    out.push_str(&code(&format!("lng~{lang}")));
                    self.lang = lang;
                }
                for (on, open, name) in [(fb, &mut b, "b"), (fi, &mut i, "i"), (fu, &mut u, "u")] {
                    if on && !*open {
                        out.push_str(&code(&format!("fts~{name}")));
                        *open = true;
                    }
                }
            }
            match ch {
                '\t' if toc => {
                    tab_no += 1;
                    out.push_str(&if tab_no == tabs { code("fr;p~\".") } else { " ".into() });
                }
                '\t' => out.push_str(&code(">")),
                LINE_BREAK => {
                    breaks += 1;
                    out.push_str(&code(if breaks == 2 { "<" } else { "l" }));
                }
                PAGE_BREAK => self.page_break(&mut out, false),
                NB_HYPHEN => out.push('-'),
                OBJ => match objects.next() {
                    Some(InlineObject::NoteRef { kind, id, custom }) => {
                        self.note(*kind, *id, custom, &mut out, deferred.as_deref_mut());
                        // A space after the mark when a letter follows.
                        if props.get(k + 1).is_some_and(|n| n.0.is_alphabetic()) {
                            out.push(' ');
                        }
                    }
                    Some(InlineObject::FieldStart { instr, .. }) if instr.trim_start().starts_with("TOC") => toc = true,
                    Some(InlineObject::FieldEnd) => toc = false,
                    Some(InlineObject::Field { instr, result, .. }) => {
                        if !instr.trim_start().starts_with("FILENAME") {
                            out.push_str(result);
                        }
                    }
                    Some(InlineObject::Shape { story: Some(id), .. }) => {
                        let t = self.part_text(*id);
                        if !t.is_empty() {
                            out.push_str(&code("es~box."));
                            out.push_str(&t);
                            out.push_str(&code("ee~box."));
                        }
                    }
                    Some(InlineObject::CommentStart { id }) => {
                        // A comment that starts "bc:code" is a code; any other comment is dropped.
                        if let Some(c) = self.doc.comments.get(id) {
                            let t = self.part_text(c.part);
                            if t.len() > 8 && t[..8].eq_ignore_ascii_case("bc:code ") {
                                out.push_str(&code(t[8..].trim()));
                            }
                        }
                    }
                    // INFERENCE (STILL UNKNOWN B20-3): pictures and other objects write nothing.
                    _ => {}
                },
                c if (c as u32) < 0x20 || c == '\u{ad}' || c == '\u{e}' => {}
                c => out.push(c),
            }
            // Emphasis closes after the last character that has it (looking one character ahead).
            let next = props.get(k + 1);
            let (nb, ni, nu) = match next {
                Some(&(nc, np)) if (nc as u32) >= 0x1b => {
                    let f = flags(np);
                    (f.0, f.1, f.2)
                }
                _ => (false, false, false),
            };
            for (still, open, name) in [(nu, &mut u, "u"), (ni, &mut i, "i"), (nb, &mut b, "b")] {
                if *open && !still {
                    out.push_str(&code(&format!("fte~{name}")));
                    *open = false;
                }
            }
        }
        if link.is_some() {
            out.push(DLE);
        }
        match vert {
            VertAlign::Superscript => out.push_str(&code("pe")),
            VertAlign::Subscript => out.push_str(&code("be")),
            VertAlign::Baseline => {}
        }
        if !char_style.is_empty() {
            out.push_str(&code(&format!("ee~{char_style}")));
        }
        (out, toc)
    }

    /// A character style's code name (spec B20.2, name lookup): the map's name, else the Word name with spaces as
    /// '_'; "none" gives none; and only a style the document going in has.
    fn char_style_name(&self, id: Option<&str>) -> String {
        let Some(style) = id.and_then(|id| self.doc.styles.get(id)) else { return String::new() };
        let name = match self.entry(&style.name) {
            Some(e) if !e.mapped.is_empty() => e.mapped.clone(),
            _ => style.name.replace(' ', "_"),
        };
        if name.eq_ignore_ascii_case("none") || !self.opt.styles.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
            return String::new();
        }
        name
    }

    /// A story's text (a note, a comment, a text box, a header): its paragraphs joined by line codes.
    fn part_text(&mut self, id: u32) -> String {
        let Some(part) = self.doc.parts.get(&id) else { return String::new() };
        let paras: Vec<&Paragraph> = part.blocks.iter().filter_map(|b| b.as_para()).collect();
        let texts: Vec<String> = paras.iter().map(|p| self.runs(p, None).0).filter(|t| !t.is_empty()).collect();
        texts.join(&code("l"))
    }

    /// A footnote or endnote mark (spec B20.3): its number at the mark; the note's text after the paragraph (a
    /// footnote) or at the end of the document (an endnote), or in place when the map names both reference and
    /// text styles and the text style is not a paragraph style.
    fn note(&mut self, kind: NoteKind, id: u32, custom: &str, out: &mut String, deferred: Option<&mut String>) {
        let n = &mut self.notes[if kind == NoteKind::Footnote { 0 } else { 1 }];
        *n += 1;
        let mark = if custom.is_empty() { n.to_string() } else { custom.to_string() };
        let (r, t) = if kind == NoteKind::Footnote { ("Footnote Reference", "Footnote Text") } else { ("Endnote Reference", "Endnote Text") };
        let reference = self.entry(r).map(|e| e.mapped.clone()).unwrap_or_default();
        let style = self.entry(t).map(|e| e.mapped.clone()).unwrap_or_default();
        let body = self.part_text(id);
        if !reference.is_empty() && !style.is_empty() && !style.ends_with('.') {
            let refd = format!("{}{mark}{}", code(&format!("es~{reference}")), code(&format!("ee~{reference}")));
            out.push_str(&format!("{refd}{}{refd}{body}{}", code(&format!("es~{style}")), code(&format!("ee~{style}"))));
            return;
        }
        out.push_str(&mark);
        let style = if style.is_empty() { "note.".to_string() } else { style };
        let note = format!("{}{mark} {body}{}", code(&format!("es~{style}")), code(&format!("ee~{style}")));
        match (kind, deferred) {
            (NoteKind::Footnote, Some(d)) => d.push_str(&note),
            (NoteKind::Footnote, None) => out.push_str(&note),
            (NoteKind::Endnote, _) => self.endnotes.push_str(&note),
        }
    }

    /// A hard page break (spec B20.5): [pg] with Preserve hard page breaks; a print page mark "[lea]N " with
    /// print pages internal or scanned. INFERENCE: Internal pages come from Word's own page breaks, which
    /// BrailleCraft cannot ask Word for; the marks come from the hard breaks only, as when Word is not there.
    fn page_break(&mut self, out: &mut String, section: bool) {
        if self.opt.hard_pages {
            out.push_str(&code("pg"));
        }
        if !section {
            self.page += 1;
        }
        if matches!(self.opt.print_pages, PrintPages::Internal | PrintPages::Scanned) {
            out.push_str(&format!("{}{} ", code("lea"), self.page));
        }
    }

    /// A new section (spec B20.5): page numbering restarted or the parity kept, the break written unless the
    /// section runs on, and the section's header and footer.
    fn section_break(&mut self, s: &SectionProps) {
        self.page += 1;
        if let Some(start) = s.page_num_start {
            self.page = i64::from(start);
        }
        match s.start {
            SectionStart::EvenPage if self.page % 2 == 1 => self.page += 1,
            SectionStart::OddPage if self.page % 2 == 0 => self.page += 1,
            _ => {}
        }
        if s.start != SectionStart::Continuous {
            let mut t = String::new();
            self.page_break(&mut t, true);
            self.out.push_str(&t);
        }
        self.headers(s);
    }

    /// A section's header [tls]...[tle] when it has text and its footer [rfs]...[rfe] when it is longer than three
    /// characters.
    fn headers(&mut self, s: &SectionProps) {
        if let Some(h) = s.headers.default {
            let t = self.part_text(h);
            if !t.is_empty() {
                self.out.push_str(&format!("{}{t}{}", code("tls"), code("tle")));
            }
        }
        if let Some(f) = s.footers.default {
            let t = self.part_text(f);
            if t.chars().count() > 3 {
                self.out.push_str(&format!("{}{t}{}", code("rfs"), code("rfe")));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = include_str!("../../../tables/word-styles/default.map");

    fn sample(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/samples/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn doc_import_reads_a_word_97_file() {
        let opt = Options { hard_pages: true, ..Options::default() };
        let got = String::from_utf8(import(&sample("word-97.doc"), MAP, &opt).unwrap()).unwrap().replace(O, "[").replace(C, "]");
        assert_eq!(got, "[es~para.]First paragraph[ee~para.][es~para.]Tab[>]here[l]and a line[pg][ee~para.]");
    }

    #[test]
    fn doc_import_writes_styles_emphasis_and_notes() {
        use wordcraft_doc::para::Run;
        let mut doc = wordcraft_docbin::read(&sample("word-97.doc")).unwrap();
        doc.styles.styles.push(wordcraft_doc::styles::Style { id: "H1".into(), name: "heading 1".into(), ..Default::default() });
        let heading = Some("H1".to_string());
        let mut h = Paragraph::new();
        h.text = "Title".into();
        h.props.style = heading;
        let mut p = Paragraph::new();
        p.text = "a bold\u{FFFC} word".into();
        p.runs = vec![
            Run { len: 2, props: CharProps::default() },
            Run { len: 4, props: CharProps { bold: Some(true), ..CharProps::default() } },
            Run { len: "\u{FFFC} word".len(), props: CharProps::default() },
        ];
        p.objects = vec![InlineObject::NoteRef { kind: NoteKind::Footnote, id: 900, custom: String::new() }];
        let mut note = Paragraph::new();
        note.text = "The note".into();
        doc.parts.insert(900, wordcraft_doc::Part { kind: wordcraft_doc::PartKind::Footnote, blocks: vec![std::sync::Arc::new(Block::Para(note))], body: Default::default() });
        doc.body = vec![std::sync::Arc::new(Block::Para(h)), std::sync::Arc::new(Block::Para(p))];
        doc.last_section = SectionProps::default();
        let got = write(&doc, read_map(MAP).unwrap(), &Options::default()).replace(O, "[").replace(C, "]");
        assert_eq!(got, "[es~h1.]Title[ee~h1.][es~para.]a [fts~b]bold[fte~b]1 word[ee~para.][es~note.]1 The note[ee~note.]");
    }
}
