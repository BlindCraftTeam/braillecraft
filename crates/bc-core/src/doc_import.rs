//! Word 6 to 2003 import (.doc, spec B20): the file is read by WordCraft's reader of the binary format into its
//! document model (paragraphs with their styles, runs, lists, tables, notes, fields, sections), and that model is
//! written as the internal text the .doc reader of the Word recipe gives: style codes from the Word style map (its
//! text form), emphasis, superscript and subscript, font and language codes, tabs and line codes, tables, notes,
//! hyperlink marks, page marks and the headers and footers. The recipe's steps from the character map on follow
//! (import_chain, Recipe::Doc).
//!
//! The model is read as it is: what it does not keep (the formatting boundaries of the file, the field
//! instructions it has resolved) is not seen here. Pictures give their alt text; MathType and Equation Editor objects
//! are read from the file's ObjectPool (the `ole` module below). Each rule that had to be guessed is marked
//! INFERENCE.

use crate::rtf_lists::Items;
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
    /// An item of a list, whose level is written.
    item: bool,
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
    /// The formats of the note numbers and of each section's page numbers, and the section being written.
    numbers: ole::Numbers,
    section: usize,
    counters: wordcraft_doc::numbering::Counters,
    /// The items of an RTF file's lists.
    items: Items,
    page: i64,
    font: String,
    lang: String,
    in_table: bool,
    /// The file's OLE objects by story, and the story being written (0 main text, 1 footnotes, 2 headers and
    /// footers, 3 comments, 4 endnotes, 5 text boxes).
    ole: ole::Objects,
    story: usize,
    /// An equation field was met (+0x9c4): the text is put between [tcs] and [tce].
    equation: bool,
    /// The fields written out as start, result and end that are open: whether each is a table of contents.
    fields: Vec<bool>,
}

/// The internal text of a .doc file (UTF-8, codes as 0x1C name 0x1F), with the style map's text form.
pub fn import(bytes: &[u8], map_text: &str, opt: &Options) -> Result<Vec<u8>, String> {
    if wordcraft_docbin::is_encrypted(bytes) {
        return Err(crate::mark!("This Word document is encrypted (password protected) and cannot be imported.").into());
    }
    let doc = wordcraft_docbin::read(bytes).map_err(|e| crate::tr!("Cannot read this Word file: {e}", e))?;
    let map = if map_text.is_empty() { HashMap::new() } else { read_map(map_text)? };
    Ok(write(&doc, map, opt, ole::Objects::read(bytes), ole::Numbers::read(bytes), Items::default()).into_bytes())
}

/// The internal text of an RTF file (plan line D7, BrailleCraft's own addition: the original refuses RTF): the file
/// read by WordCraft's RTF reader into the document model a .doc file is read into, then written as a .doc file's
/// model is. The RTF reader leaves out headers, footers and notes, which `rtf_notes` puts in, and embedded objects.
pub fn import_rtf(bytes: &[u8], map_text: &str, opt: &Options) -> Result<Vec<u8>, String> {
    let (bytes, parts) = crate::rtf_notes::take(bytes);
    let (bytes, items) = crate::rtf_lists::mark(&bytes);
    let mut doc = wordcraft_formats::rtf::import(&bytes).map_err(|e| crate::tr!("Cannot read this RTF file: {e}", e))?;
    crate::rtf_notes::without_deleted(&mut doc.body);
    parts.put(&mut doc);
    let map = if map_text.is_empty() { HashMap::new() } else { read_map(map_text)? };
    Ok(write(&doc, map, opt, ole::Objects::default(), rtf_numbers(&doc, &parts), items).into_bytes())
}

fn write(doc: &Document, map: HashMap<String, Entry>, opt: &Options, ole: ole::Objects, numbers: ole::Numbers, items: Items) -> String {
    let mut w = Writer {
        doc,
        map,
        opt,
        out: String::new(),
        pending: None,
        after_ignored: true,
        endnotes: String::new(),
        notes: numbers.starts.map(|n| n.max(1) - 1),
        numbers,
        section: 0,
        counters: Default::default(),
        items,
        page: 1,
        font: String::new(),
        // A Word 97-2003 document starts in English.
        lang: "en".into(),
        in_table: false,
        ole,
        story: 0,
        equation: false,
        fields: Vec::new(),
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
    // Trailing line codes go, [l][<] pairs as a whole; the endnotes follow at the very end.
    let (line, pair) = (code("l"), code("l") + &code("<"));
    while let Some(end) = [&pair, &line].iter().find(|c| w.out.ends_with(c.as_str())).map(|c| w.out.len() - c.len()) {
        w.out.truncate(end);
    }
    let endnotes = std::mem::take(&mut w.endnotes);
    w.out.push_str(&endnotes);
    // Spec B20.2 step 8 (O L2141823-2141826): after an equation [tce] at the end, then the position set to 0 and
    // [tcs] written there.
    if w.equation {
        w.out.push_str(&code("tce"));
        w.out.insert_str(0, &code("tcs"));
    }
    w.items.without(w.out)
}

/// The formats of an RTF file's note and page numbers.
fn rtf_numbers(doc: &Document, parts: &crate::rtf_notes::Parts) -> ole::Numbers {
    ole::Numbers { notes: parts.formats, starts: parts.starts, pages: doc.sections().into_iter().map(|(_, s)| s.page_num_format).collect() }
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
                let start = self.out.len();
                self.out.push_str(&code("htbs"));
                let mut first = true;
                for row in &t.rows {
                    for (k, cell) in row.cells.iter().enumerate() {
                        if k > 0 {
                            self.out.push_str(&code(">"));
                        }
                        for (j, b) in cell.blocks.iter().enumerate() {
                            if let Block::Para(p) = &**b {
                                // A paragraph after a row end or a paragraph mark in a cell; the first one of a later
                                // cell follows its tab code instead.
                                let opens = if first { start } else { self.out.len() };
                                if !first && !self.out.ends_with(&code(">")) {
                                    self.out.push_str(&code("<"));
                                }
                                first = false;
                                let label = self.label(p).0;
                                self.out.push_str(&label);
                                let text = self.runs(p, None);
                                self.out.push_str(&text);
                                // A paragraph with text that ends at a paragraph mark, not at its cell's end, has a
                                // line code before the code that opened it (FUN_00dfec80 with its in-table flag).
                                if j + 1 < cell.blocks.len() && !(label.is_empty() && text.is_empty()) {
                                    self.out.insert_str(opens, &code("l"));
                                }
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

    /// A list paragraph's number and a space, counted on, empty for any other; and its level from 1.
    fn label(&mut self, p: &Paragraph) -> (String, Option<u8>) {
        let spaced = |l: String| if l.is_empty() { l } else { l + " " };
        if let Some(item) = self.items.of(&p.text) {
            return (spaced(item.label.clone()), Some(item.level + 1));
        }
        let Some(n) = self.doc.styles.resolve_para(&p.props).numbering.filter(|n| n.num != 0) else { return (String::new(), None) };
        let label = self.counters.next_label(&self.doc.numbering, n.num, n.level);
        (label.map_or_else(String::new, |(l, _)| spaced(l)), Some(n.level + 1))
    }

    /// A paragraph of the main text (spec B20.2 step 7): its text, then joined to the waiting paragraph or written
    /// after it.
    fn paragraph(&mut self, p: &Paragraph) {
        let resolved = self.doc.styles.resolve_para(&p.props);
        let mut word_name = self.style_name(p.props.style.as_deref());
        if p.props.style.is_none() && self.items.of(&p.text).is_some() {
            word_name = "List Paragraph".into();
        }
        let mut entry = self.entry(&word_name).cloned();
        // An item in a style for plain text (LibreOffice and Google Docs write them so) is one of a list all the same.
        let plain = entry.as_ref().is_none_or(|e| matches!(e.mapped.to_ascii_lowercase().as_str(), "" | "none" | "para."));
        if plain && resolved.numbering.is_some_and(|n| n.num != 0) {
            entry = self.entry("List Paragraph").cloned().or(entry);
        }
        let mut deferred = String::new();
        let mut text = self.runs(p, Some(&mut deferred));
        let (label, level) = self.label(p);
        text.insert_str(0, &label);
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
            item: false,
            empty,
            space_before: resolved.space_before > 0.0,
        };
        // An item stands at the level of its list, unless the map says which.
        if let Some(level) = level.filter(|_| para.entry.level == 0 && para.name == "list.") {
            para.entry.level = i64::from(level);
            para.item = true;
        }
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
            // A note or a page break after the waiting paragraph keeps the two apart.
            if prev.deferred.is_empty() && allows(prev.entry.forward) && allows(para.entry.backward) {
                let sep = if para.entry.level > 0 { code(&format!("hl{}", para.entry.level)) } else { code("l") };
                prev.text.push_str(&sep);
                prev.text.push_str(&para.text);
                prev.deferred = para.deferred;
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
            if p.entry.level > 1 || p.item {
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
    /// text) or are written in place (`None`: a note, a table cell, a header).
    fn runs(&mut self, p: &Paragraph, mut deferred: Option<&mut String>) -> String {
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
            (b, i, u, r.vert_align, r.caps)
        };
        let (mut b, mut i, mut u) = (false, false, false);
        let mut vert = VertAlign::Baseline;
        let mut char_style = String::new();
        let mut link: Option<String> = None;
        let mut objects = p.objects.iter();
        let mut breaks = 0;
        let tabs = p.text.matches('\t').count();
        let mut tab_no = 0;
        for (k, &(ch, cp)) in props.iter().enumerate() {
            let (fb, fi, fu, fv, caps) = flags(cp);
            if ch != '\n' {
                breaks = 0;
            }
            // Codes change only before a character above the space.
            if ch > ' ' {
                // A link to a place in the document itself is not one here.
                let to = cp.link.clone().filter(|l| !l.starts_with('#'));
                if to != link {
                    if link.is_some() {
                        out.push(DLE);
                    }
                    if let Some(url) = &to {
                        out.push(DLE);
                        out.push_str(url);
                        out.push(DLE);
                    }
                    link = to;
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
                // The language is the run's own or its styles'; a run with none keeps the one before, and a switch
                // waits for a character above '@' (FUN_00e02850, and the loop that calls it).
                let lang = if (ch as u32) > 0x40 { self.doc.styles.resolve_char(style_id, cp).lang } else { None };
                let lang = lang.as_deref().map(|l| l.split('-').next().unwrap_or("").to_string()).unwrap_or_default();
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
                '\t' if self.fields.contains(&true) => {
                    tab_no += 1;
                    out.push_str(&if tab_no == tabs { code("fr;p~\".") } else { " ".into() });
                }
                '\t' => out.push_str(&code(">")),
                LINE_BREAK => {
                    breaks += 1;
                    out.push_str(&code(if breaks > 1 { "<" } else { "l" }));
                }
                PAGE_BREAK => {
                    let mut mark = String::new();
                    self.page_break(&mut mark, false);
                    // In the main text a break before the paragraph's text goes after the paragraph before it, one after
                    // the text after this one.
                    match deferred.as_deref_mut() {
                        Some(_) if out.is_empty() => match &mut self.pending {
                            Some(before) => before.deferred.push_str(&mark),
                            None => self.out.push_str(&mark),
                        },
                        Some(after) if props[k + 1..].iter().all(|n| n.0 <= ' ') => after.push_str(&mark),
                        _ => out.push_str(&mark),
                    }
                }
                NB_HYPHEN => out.push('-'),
                OBJ => match objects.next() {
                    Some(InlineObject::NoteRef { kind, id, custom }) => {
                        self.note(*kind, *id, custom, &mut out, deferred.as_deref_mut());
                        // A space after the mark when a letter follows.
                        if custom.is_empty() && props.get(k + 1).is_some_and(|n| n.0.is_alphabetic()) {
                            out.push(' ');
                        }
                    }
                    // A table of contents' tabs are read as such in all its paragraphs.
                    Some(InlineObject::FieldStart { instr, .. }) => self.fields.push(instr.trim_start().starts_with("TOC")),
                    Some(InlineObject::FieldEnd) => {
                        self.fields.pop();
                    }
                    Some(InlineObject::Field { instr, result, .. }) => {
                        // An OLE object's field (EMBED) takes the story's next object. INFERENCE: the objects are
                        // matched to the EMBED fields by their order in the story; the reader takes the object's
                        // storage from the field's own character properties, which the model does not keep.
                        let object = if instr.trim_start().starts_with("EMBED") { self.ole.next(self.story) } else { None };
                        if instr.contains("EMBED Equation") {
                            // Spec B20.4 (O FUN_00e0a3b0 L2147203-2147220): the object converted, or the message.
                            // BrailleCraft's own: the message stands for an object that cannot be read, too.
                            self.equation |= object.is_some();
                            match object.and_then(|id| self.ole.equation(id, !instr.contains('.'))) {
                                Some(eq) => {
                                    // A paragraph with text before the equation gets a line code first.
                                    if !out.is_empty() {
                                        out.push_str(&code("l"));
                                    }
                                    out.push_str(&code("ts"));
                                    out.push_str(&eq);
                                    out.push_str(&code("te"));
                                }
                                None => out.push_str(EQUATION_MISSING),
                            }
                        } else if !instr.trim_start().starts_with("FILENAME") {
                            out.push_str(result);
                        }
                    }
                    // Spec B20.2 step 5 (O FUN_00e0d330, FUN_00e0d960, FUN_00e0dab0 L2148606-2148940): an inline
                    // picture's alt text (the shape's wzDescription, property 0x381), between the AltText block's
                    // MappedName codes when it has one. A floating picture (0x08) gives nothing.
                    Some(obj @ InlineObject::Image { alt, .. }) if !obj.is_floating() && !alt.is_empty() => {
                        let name = self.entry("AltText").map(|e| e.mapped.clone()).unwrap_or_default();
                        if name.is_empty() {
                            out.push_str(alt);
                        } else {
                            out.push_str(&format!("{}{alt}{}", code(&format!("es~{name}")), code(&format!("ee~{name}"))));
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
                    // Other objects write nothing.
                    _ => {}
                },
                c if (c as u32) < 0x20 || c == '\u{ad}' || c == '\u{e}' => {}
                c if caps => out.extend(c.to_uppercase()),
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
        out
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
        use wordcraft_doc::PartKind;
        let Some(part) = self.doc.parts.get(&id) else { return String::new() };
        let story = std::mem::replace(
            &mut self.story,
            match part.kind {
                PartKind::Footnote => 1,
                PartKind::Header | PartKind::Footer => 2,
                PartKind::Comment => 3,
                PartKind::Endnote => 4,
                PartKind::TextBox => 5,
            },
        );
        let paras: Vec<&Paragraph> = part.blocks.iter().filter_map(|b| b.as_para()).collect();
        let texts: Vec<String> = paras.iter().map(|p| self.runs(p, None)).filter(|t| !t.is_empty()).collect();
        self.story = story;
        texts.join(&code("l"))
    }

    /// A footnote or endnote mark (spec B20.3): its number at the mark; the note's text after the paragraph (a
    /// footnote) or at the end of the document (an endnote), or in place when the map names both reference and
    /// text styles and the text style is not a paragraph style.
    fn note(&mut self, kind: NoteKind, id: u32, custom: &str, out: &mut String, deferred: Option<&mut String>) {
        let which = usize::from(kind != NoteKind::Footnote);
        // A mark typed by the user is not counted, and stands in the note's text too.
        self.notes[which] += u32::from(custom.is_empty());
        let mark = if custom.is_empty() { self.numbers.notes[which].format(self.notes[which]) } else { custom.to_string() };
        let (r, t) = if kind == NoteKind::Footnote { ("Footnote Reference", "Footnote Text") } else { ("Endnote Reference", "Endnote Text") };
        let reference = self.entry(r).map(|e| e.mapped.clone()).unwrap_or_default();
        let style = self.entry(t).map(|e| e.mapped.clone()).unwrap_or_default();
        let body = self.part_text(id);
        if !reference.is_empty() && !style.is_empty() && !style.ends_with('.') {
            let refd = format!("{}{mark}{}", code(&format!("es~{reference}")), code(&format!("ee~{reference}")));
            out.push_str(&format!("{refd}{}{}{body}{}", code(&format!("es~{style}")), if custom.is_empty() { &refd } else { "" }, code(&format!("ee~{style}"))));
            return;
        }
        out.push_str(&mark);
        let style = if style.is_empty() { "note.".to_string() } else { style };
        let note = format!("{}{}{body}{}", code(&format!("es~{style}")), if custom.is_empty() { format!("{mark} ") } else { String::new() }, code(&format!("ee~{style}")));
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
            let format = self.numbers.pages.get(self.section).copied().unwrap_or_default();
            out.push_str(&format!("{}{} ", code("lea"), format.format(self.page.max(0) as u32)));
        }
    }

    /// A new section (spec B20.5): page numbering restarted or the parity kept, the break written unless the
    /// section runs on, and the section's header and footer.
    fn section_break(&mut self, s: &SectionProps) {
        self.section += 1;
        if s.start != SectionStart::Continuous {
            self.page += 1;
        }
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

/// What stands in the text for an equation object that is missing or cannot be read.
pub(crate) const EQUATION_MISSING: &str = "[MathType-Related Error: Math object missing or invalid]";

pub(crate) use ole::embedded_equation;
#[cfg(test)]
pub(crate) use tests::equation_file;

/// The OLE objects of a Word 97-2003 file and the equations among them (spec B20.4, B20-3 settled from FUN_00e0ddd0,
/// FUN_00e0ea80, FUN_00e0ece0, FUN_00e0dfe0 L2149032-2149330).
mod ole {
    use std::collections::VecDeque;
    use wordcraft_doc::section::NumFormat;
    use std::io::{Cursor, Read};

    /// Each story's OLE objects in text order: their ObjectPool storage numbers.
    #[derive(Default)]
    pub(super) struct Objects {
        stories: [VecDeque<u32>; 6],
        file: Option<cfb::CompoundFile<Cursor<Vec<u8>>>>,
    }

    fn u16_at(d: &[u8], at: usize) -> u32 {
        d.get(at..at + 2).map_or(0, |b| u32::from(u16::from_le_bytes([b[0], b[1]])))
    }

    fn u32_at(d: &[u8], at: usize) -> u32 {
        d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn stream(file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>, name: &str) -> Option<Vec<u8>> {
        let mut s = file.open_stream(name).ok()?;
        let mut v = Vec::new();
        s.read_to_end(&mut v).ok()?;
        Some(v)
    }

    /// The numbers' formats a Word 97-2003 file gives, which its reader does not carry: footnotes and endnotes with
    /// their first numbers, and each section's pages.
    #[derive(Default)]
    pub(super) struct Numbers {
        pub(super) notes: [NumFormat; 2],
        pub(super) starts: [u32; 2],
        pub(super) pages: Vec<NumFormat>,
    }

    /// A number format by Word's code for it (nfc); the others are written as plain numbers.
    fn number_format(nfc: u32) -> NumFormat {
        match nfc {
            1 => NumFormat::UpperRoman,
            2 => NumFormat::LowerRoman,
            3 => NumFormat::UpperLetter,
            4 => NumFormat::LowerLetter,
            _ => NumFormat::Decimal,
        }
    }

    impl Numbers {
        pub(super) fn read(bytes: &[u8]) -> Numbers {
            let read = || {
                let mut file = cfb::CompoundFile::open(Cursor::new(bytes.to_vec())).ok()?;
                let word = stream(&mut file, "/WordDocument").filter(|w| u16_at(w, 0) == 0xA5EC)?;
                let table = stream(&mut file, if u16_at(&word, 0x0A) & 0x0200 != 0 { "/1Table" } else { "/0Table" })?;
                Some(numbers(&word, &table))
            };
            read().unwrap_or_default()
        }
    }

    /// The document properties' note formats (FUN_00e0db90: 0x1EC and 0x1EE) and first numbers, and the page number
    /// format of each section (sprmSNfcPgn in the property list its descriptor names).
    pub(super) fn numbers(word: &[u8], table: &[u8]) -> Numbers {
        let part = |i: usize| {
            let at = u32_at(word, 0x9A + i * 8) as usize;
            table.get(at..at.saturating_add(u32_at(word, 0x9A + i * 8 + 4) as usize)).unwrap_or_default()
        };
        let (properties, sections) = (part(31), part(6));
        let count = sections.len().saturating_sub(4) / 16;
        let page_format = |i: usize| {
            let at = u32_at(sections, (count + 1) * 4 + i * 12 + 2) as usize;
            let list = word.get(at.saturating_add(2)..).unwrap_or_default();
            let list = &list[..list.len().min(u16_at(word, at) as usize)];
            let nfc = sprms(list).filter(|(op, _)| *op == 0x300E).last().and_then(|(_, v)| v.first().copied());
            number_format(nfc.unwrap_or(0).into())
        };
        Numbers {
            notes: [0x1EC, 0x1EE].map(|at| number_format(u16_at(properties, at))),
            starts: [0x02, 0x34].map(|at| u16_at(properties, at) >> 2),
            pages: (0..count).map(page_format).collect(),
        }
    }

    /// The changes of a property list: (operation, operand).
    fn sprms(list: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
        let mut k = 0;
        std::iter::from_fn(move || {
            if k + 2 > list.len() {
                return None;
            }
            let op = u16_at(list, k);
            k += 2;
            let len = match op >> 13 {
                0 | 1 => 1,
                2 | 4 | 5 => 2,
                3 => 4,
                7 => 3,
                _ => 1 + *list.get(k).unwrap_or(&0) as usize,
            };
            let operand = list.get(k..(k + len).min(list.len())).unwrap_or_default();
            k += len;
            Some((op, operand))
        })
    }

    impl Objects {
        /// The objects found by the character runs that are OLE objects (sprmCFOle2) and name their storage
        /// (sprmCPicLocation), placed in the text by the piece table. A Word 6/95 file, or one that cannot be read
        /// this way, has none.
        pub(super) fn read(bytes: &[u8]) -> Objects {
            let Ok(mut file) = cfb::CompoundFile::open(Cursor::new(bytes.to_vec())) else { return Objects::default() };
            let mut o = Objects::default();
            if let Some(word) = stream(&mut file, "/WordDocument") {
                if u16_at(&word, 0) == 0xA5EC {
                    let table = if u16_at(&word, 0x0A) & 0x0200 != 0 { "/1Table" } else { "/0Table" };
                    if let Some(table) = stream(&mut file, table) {
                        let mut found = objects(&word, &table);
                        found.sort_unstable();
                        found.dedup();
                        // The stories' lengths (FibRgLw97): main, footnotes, headers, (reserved), comments, endnotes,
                        // text boxes, header text boxes.
                        let mut ends = [0u32; 6];
                        let mut at = 0u32;
                        for (k, off) in [0x4C, 0x50, 0x54, 0x5C, 0x60, 0x64].into_iter().enumerate() {
                            at = at.saturating_add(u32_at(&word, off));
                            ends[k] = at;
                        }
                        ends[5] = ends[5].saturating_add(u32_at(&word, 0x68));
                        for (cp, id) in found {
                            if let Some(k) = ends.iter().position(|&e| cp < e) {
                                o.stories[k].push_back(id);
                            }
                        }
                    }
                }
            }
            o.file = Some(file);
            o
        }

        #[cfg(test)]
        pub(super) fn queued(main: &[u32]) -> Objects {
            let mut o = Objects::default();
            o.stories[0].extend(main);
            o
        }

        pub(super) fn next(&mut self, story: usize) -> Option<u32> {
            self.stories.get_mut(story)?.pop_front()
        }

        /// The equation in storage ObjectPool/_N converted to codes: "Equation Native" (an instruction with a '.',
        /// as Equation.3 and Equation.DSMT4) or "\x01Ole10Native" (FUN_00e0ddd0). The specified reader first hands the
        /// object to MathType's own translator (+0x1b, always set) and uses this walker when that fails and the
        /// EqnEditor setting (default 1, FUN_008209a0 L980741) is on. BrailleCraft has no MathType translator: the
        /// walker always runs (INFERENCE: as the specified reader does on a machine without MathType, whose
        /// "[MathType Conversion Error: ...]" message is left out). `None` when the object cannot be read
        /// (spec B20.12: nothing is written then).
        pub(super) fn equation(&mut self, id: u32, ole10: bool) -> Option<String> {
            let file = self.file.as_mut()?;
            let name = if ole10 { "\u{1}Ole10Native" } else { "Equation Native" };
            let data = stream(file, &format!("/ObjectPool/_{id}/{name}"))?;
            let mtef = native(&data, ole10)?;
            Some(walk_equation(mtef))
        }
    }

    /// The codes of an equation object kept as a file of its own (the word/embeddings parts of a .docx file); `None` when
    /// it cannot be read.
    pub(crate) fn embedded_equation(object: &[u8]) -> Option<String> {
        let mut file = cfb::CompoundFile::open(Cursor::new(object.to_vec())).ok()?;
        let codes = match stream(&mut file, "/Equation Native") {
            Some(data) => walk_equation(native(&data, false)?),
            None => walk_equation(native(&stream(&mut file, "/\u{1}Ole10Native")?, true)?),
        };
        Some(codes).filter(|c| !c.is_empty())
    }

    /// The MTEF bytes of a native stream (FUN_00e0ea80): after the 28-byte header with its size at 8, or after an
    /// Ole10Native's 4-byte size with trailing 0xFF bytes dropped.
    pub(super) fn native(data: &[u8], ole10: bool) -> Option<&[u8]> {
        let (head, at) = if ole10 { (4, 0) } else { (0x1c, 8) };
        if data.len() < head {
            return None;
        }
        let size = u32_at(data, at) as usize;
        let mut m = data.get(head..head.checked_add(size)?)?;
        if ole10 {
            while let [rest @ .., 0xFF] = m {
                m = rest;
            }
        }
        Some(m)
    }

    /// Every OLE object run of the text: (character position, storage number). The CHPX runs (PlcBteChpx, FIB
    /// pair 12) that carry sprmCFOle2 on and sprmCPicLocation are placed through the pieces (Clx, pair 33).
    pub(super) fn objects(word: &[u8], table: &[u8]) -> Vec<(u32, u32)> {
        let pair = |i: usize| (u32_at(word, 0x9A + i * 8) as usize, u32_at(word, 0x9A + i * 8 + 4) as usize);
        // The pieces: (first cp, cp count, fc, 8-bit).
        let mut pieces = Vec::new();
        let (fc, lcb) = pair(33);
        if let Some(clx) = table.get(fc..fc.saturating_add(lcb)) {
            let mut k = 0;
            while clx.get(k) == Some(&1) {
                k += 3 + u16_at(clx, k + 1) as usize;
            }
            if clx.get(k) == Some(&2) {
                let plc = clx.get(k + 5..).unwrap_or_default();
                let n = (u32_at(clx, k + 1) as usize).saturating_sub(4) / 12;
                for i in 0..n {
                    let (a, b) = (u32_at(plc, i * 4), u32_at(plc, i * 4 + 4));
                    let raw = u32_at(plc, (n + 1) * 4 + i * 8 + 2);
                    let small = raw & 0x4000_0000 != 0;
                    let fc = if small { (raw & !0x4000_0000) / 2 } else { raw };
                    pieces.push((a, b.saturating_sub(a), fc, small));
                }
            }
        }
        let mut out = Vec::new();
        let (fc, lcb) = pair(12);
        let Some(bte) = table.get(fc..fc.saturating_add(lcb)) else { return out };
        let n = lcb.saturating_sub(4) / 8;
        for i in 0..n {
            let pn = (u32_at(bte, (n + 1) * 4 + i * 4) & 0x3F_FFFF) as usize;
            let Some(page) = word.get(pn * 512..pn * 512 + 512) else { continue };
            let crun = page[511] as usize;
            for r in 0..crun {
                let (start, end) = (u32_at(page, r * 4), u32_at(page, r * 4 + 4));
                let b = *page.get(4 * (crun + 1) + r).unwrap_or(&0) as usize;
                if b == 0 {
                    continue;
                }
                let cb = *page.get(b * 2).unwrap_or(&0) as usize;
                let Some(grpprl) = page.get(b * 2 + 1..(b * 2 + 1 + cb).min(511)) else { continue };
                let (mut ole, mut pic) = (false, None);
                for (op, operand) in sprms(grpprl) {
                    match op {
                        0x080A => ole = operand.first().is_some_and(|&v| v != 0),
                        0x6A03 => pic = Some(u32_at(operand, 0)),
                        _ => {}
                    }
                }
                let (true, Some(id)) = (ole, pic) else { continue };
                for &(cp, count, pfc, small) in &pieces {
                    let width = if small { 1 } else { 2 };
                    let pend = pfc.saturating_add(count.saturating_mul(width));
                    if start < pend && end > pfc {
                        out.push((cp + (start.max(pfc) - pfc) / width, id));
                    }
                }
            }
        }
        out
    }

    const O: char = '\x1c';
    const C: char = '\x1f';

    fn code(out: &mut String, name: &str) {
        out.push(O);
        out.push_str(name);
        out.push(C);
    }

    /// An MTEF equation's codes (FUN_00e0ece0): the header skipped by the MTEF version, then records walked until
    /// the end.
    pub(super) fn walk_equation(d: &[u8]) -> String {
        let ver = *d.first().unwrap_or(&0) as i8;
        let mut p = match ver {
            1 | 0x65 => 1,
            2..=4 => 5,
            _ => {
                let key = d.get(5..).unwrap_or_default().iter().position(|&b| b == 0).unwrap_or(d.len());
                5 + (key + 2).min(d.len().saturating_sub(5))
            }
        };
        let mut out = String::new();
        while p < d.len() {
            walk(&mut out, ver, d, &mut p, 0);
        }
        out
    }

    fn byte(d: &[u8], p: usize) -> u8 {
        *d.get(p).unwrap_or(&0)
    }

    /// A record's options (FUN_00e0e8a0): MTEF 2-4 the tag's own high bits, MTEF 5 the next byte; a nudge (8) is
    /// skipped (2 bytes, or 6 after 0x80 0x80).
    fn options(d: &[u8], p: &mut usize, ver: i8) -> i32 {
        let o = if ver < 5 {
            byte(d, p.wrapping_sub(1)) as i8
        } else {
            *p += 1;
            byte(d, *p - 1) as i8
        };
        if o & 8 != 0 {
            if d.len() <= *p + 2 {
                return 0;
            }
            *p += if byte(d, *p) == 0x80 && byte(d, *p + 1) == 0x80 { 6 } else { 2 };
        }
        *p = (*p).min(d.len());
        i32::from(o)
    }

    /// A template's selector and variation (FUN_00e0e960); MTEF 2-4 selectors 13, 14, 15 are read as 10 (root),
    /// 11 (fraction) and 27-29 (subscript, superscript, both by the variation).
    fn template(d: &[u8], p: &mut usize, ver: i8) -> (i32, u32) {
        if d.len() <= *p + 2 {
            return (-1, 0);
        }
        let mut sel = i32::from(byte(d, *p));
        let mut var = u32::from(byte(d, *p + 1));
        *p += 2;
        if var > 0x7f {
            var &= 0x7f;
            *p += 1;
        }
        if ver <= 4 {
            match sel {
                0xd => sel = 10,
                0xe => sel = 0xb,
                0xf => {
                    sel = match var {
                        1 => 0x1c,
                        2 => 0x1d,
                        _ => 0x1b,
                    };
                    var = 0;
                }
                _ => {}
            }
        }
        *p += 1;
        (sel, var)
    }

    /// Records from `p` until the END that closes a line opened here (FUN_00e0dfe0): characters, and the codes of
    /// parentheses, roots, fractions, sub- and superscripts and matrices; other records are passed over.
    /// The nesting is cut at 64 (BrailleCraft's guard against a hostile file; spec B20.12 has none).
    fn walk(out: &mut String, ver: i8, d: &[u8], p: &mut usize, nest: u32) {
        if nest > 64 {
            *p = d.len();
            return;
        }
        let mut depth = 0i32;
        let ch = |out: &mut String, c: u32| out.extend(char::from_u32(c));
        while *p < d.len() {
            let b = byte(d, *p);
            *p += 1;
            let tag = if ver < 5 { b & 0xf } else { b };
            if tag >= 100 {
                *p += byte(d, *p + 1) as usize;
                continue;
            }
            match tag {
                0 => {
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                1 => {
                    options(d, p, ver);
                    depth += 1;
                }
                2 => {
                    let o = options(d, p, ver);
                    *p += 1;
                    if ver < 5 {
                        ch(out, u32::from(byte(d, *p)));
                        *p += 1;
                    } else {
                        if o & 0x20 == 0 {
                            let c = u16_at(d, *p);
                            *p += 2;
                            // Typefaces 0x96 and 0x98 (the embellishment and space faces) give no character.
                            if !matches!(byte(d, *p - 3), 0x96 | 0x98) {
                                ch(out, c);
                            }
                        }
                        if o & 4 != 0 {
                            *p += 1;
                        }
                        if o & 0x10 != 0 {
                            *p += 2;
                        }
                    }
                }
                3 => {
                    options(d, p, ver);
                    let (sel, var) = template(d, p, ver);
                    match sel {
                        1 => {
                            out.push('(');
                            walk(out, ver, d, p, nest + 1);
                            out.push(')');
                            walk(out, ver, d, p, nest + 1);
                        }
                        4 => return,
                        10 if var == 0 => {
                            code(out, "sqrts");
                            walk(out, ver, d, p, nest + 1);
                            code(out, "sqrte");
                            *p += 1;
                        }
                        10 => {
                            // The radicand is read first and put after the index: [ixrts] index [ixrtd] radicand
                            // [ixrte] (spec B20.12: it is written, stepped back over and the index written there).
                            code(out, "ixrts");
                            let at = out.len();
                            walk(out, ver, d, p, nest + 1);
                            let radicand = out.split_off(at);
                            walk(out, ver, d, p, nest + 1);
                            code(out, "ixrtd");
                            out.push_str(&radicand);
                            code(out, "ixrte");
                            *p += 1;
                        }
                        // INFERENCE: with a variation the specified walker advances its pointer variable itself (a slip
                        // in the code), which changes nothing here.
                        0xb | 0x29 => {
                            code(out, "fs");
                            walk(out, ver, d, p, nest + 1);
                            code(out, "fl");
                            walk(out, ver, d, p, nest + 1);
                            code(out, "fe");
                            *p += 1;
                        }
                        0x1b => {
                            code(out, "bs");
                            walk(out, ver, d, p, nest + 1);
                            code(out, "be");
                        }
                        0x1c => {
                            code(out, "ps");
                            walk(out, ver, d, p, nest + 1);
                            code(out, "pe");
                        }
                        _ => {}
                    }
                }
                5 => {
                    let first = byte(d, *p);
                    *p += 1;
                    if first == 1 {
                        let (rows, cols) = (byte(d, *p + 2) as i8, byte(d, *p + 3) as i8);
                        *p += 6;
                        for _ in 0..rows {
                            for c in 0..cols {
                                walk(out, ver, d, p, nest + 1);
                                if c < cols - 1 {
                                    code(out, ">");
                                }
                            }
                            code(out, "l");
                        }
                        *p += 0xd;
                    }
                }
                6 => {
                    options(d, p, ver);
                    *p += 1;
                }
                0x11 => {
                    *p += 1;
                    skip_string(d, p);
                }
                0x12 => {
                    *p += 1;
                    skip_nibbles(d, p);
                    skip_nibbles(d, p);
                    skip_pairs(d, p);
                }
                0x13 => skip_string(d, p),
                _ => {}
            }
        }
    }

    /// FUN_00e0e750: past the next NUL.
    fn skip_string(d: &[u8], p: &mut usize) {
        while *p < d.len() && d[*p] != 0 {
            *p += 1;
        }
        *p += 1;
    }

    /// FUN_00e0e790: a count, then nibbles until that many 0xF nibbles were seen.
    fn skip_nibbles(d: &[u8], p: &mut usize) {
        if *p >= d.len() {
            return;
        }
        let mut n = i32::from(d[*p]);
        loop {
            *p += 1;
            if n <= 0 || *p >= d.len() {
                break;
            }
            if d[*p] & 0xf0 == 0xf0 {
                n -= 1;
            }
            if d[*p] & 0x0f == 0x0f {
                n -= 1;
            }
        }
    }

    /// FUN_00e0e820: a count, then that many entries of one byte, two when the byte after it is not 0.
    fn skip_pairs(d: &[u8], p: &mut usize) {
        if *p >= d.len() {
            return;
        }
        let mut n = i32::from(d[*p]);
        loop {
            let prev = *p;
            *p += 1;
            if n < 1 || *p >= d.len() {
                break;
            }
            n -= 1;
            if d[*p] != 0 {
                *p = prev + 2;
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
        assert_eq!(got, "[es~para.]First paragraph[ee~para.][es~para.]Tab[>]here[l]and a line[ee~para.][pg]");
    }

    #[test]
    fn doc_import_writes_a_line_code_before_a_table_paragraph_that_ends_at_a_paragraph_mark() {
        let got = String::from_utf8(import(&sample("word-97-table.doc"), MAP, &Options::default()).unwrap()).unwrap().replace(O, "[").replace(C, "]");
        assert_eq!(got, "[es~para.]Before[ee~para.][l][htbs]One[<]Two[>]Three[l][<]A[<]B[>]C[htbe][es~para.]After[ee~para.]");
    }

    /// A real file (LibreOffice 26, "MS Word 97"): numbered items in the first and in later cells of a row, and the
    /// list going on after the table. Word and LibreOffice show every number; so does the import, and the count
    /// runs on.
    #[test]
    fn doc_import_keeps_the_list_number_in_every_table_cell() {
        let got = String::from_utf8(import(&sample("word-97-list-cells.doc"), MAP, &Options::default()).unwrap()).unwrap().replace(O, "[").replace(C, "]");
        assert_eq!(got, "[es~para.]Before[ee~para.][htbs]A[>]1. Item one[<]2. Item two[>][l]3. Item three[<]4. Item four[htbe][es~list.][hl1]5. After the table[ee~list.]");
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
        let got = write(&doc, read_map(MAP).unwrap(), &Options::default(), ole::Objects::default(), ole::Numbers::default(), Items::default()).replace(O, "[").replace(C, "]");
        assert_eq!(got, "[es~h1.]Title[ee~h1.][es~para.]a [fts~b]bold[fte~b]1 word[ee~para.][es~note.]1 The note[ee~note.]");
    }

    #[test]
    fn rtf_notes_headers_and_deleted_text() {
        let file = br"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\stylesheet{\s0 Normal;}}\aftnnrlc\sectd{\header\pard Top\par}{\footerr\pard The foot\par}\pard One{\super\chftn{\footnote\pard\plain{\super\chftn} First {\b note}.\par}} and{\deleted gone} two{\super\chftn{\*\footnote\ftnalt \chftn\tab Last.}}, star{\super *{\footnote * Typed.}}.\par\sect\sectd{\header\pard Second\par}\pard End.\par}";
        let got = String::from_utf8(import_rtf(file, MAP, &Options::default()).unwrap()).unwrap().replace(O, "[").replace(C, "]");
        assert_eq!(
            got,
            "[tls]Top[tle][rfs]The foot[rfe][es~para.]One1 and twoi, star*.[ee~para.][es~note.]1 First [fts~b]note[fte~b].[ee~note.][es~note.]* Typed.[ee~note.]\
             [pg][tls]Second[tle][es~para.]End.[ee~para.][es~note.]i Last.[ee~note.]"
        );
    }

    #[test]
    fn doc_import_writes_contents_typed_marks_caps_and_page_breaks() {
        let mut doc = wordcraft_docbin::read(&sample("word-97.doc")).unwrap();
        let para = |text: &str, objects: Vec<InlineObject>, props: CharProps| {
            let mut p = Paragraph::new();
            p.text = text.into();
            p.runs = vec![wordcraft_doc::para::Run { len: text.len(), props }];
            p.objects = objects;
            std::sync::Arc::new(Block::Para(p))
        };
        let toc = InlineObject::FieldStart { instr: "TOC \\o".into(), locked: false, dirty: false };
        let mark = InlineObject::NoteRef { kind: NoteKind::Footnote, id: 900, custom: "*".into() };
        doc.parts.insert(900, wordcraft_doc::Part { kind: wordcraft_doc::PartKind::Footnote, blocks: vec![para("* A note", vec![], CharProps::default())], body: Default::default() });
        doc.body = vec![
            para("\u{FFFC}1.\tOne\t3", vec![toc], CharProps::default()),
            para("2.\tTwo\t5", vec![], CharProps::default()),
            para("\u{FFFC}x\u{FFFC}y", vec![InlineObject::FieldEnd, mark], CharProps::default()),
            para("\u{C}Chapter one", vec![], CharProps { caps: Some(true), ..CharProps::default() }),
            para("H2O", vec![], CharProps { lang: Some("fr".into()), ..CharProps::default() }),
            // Digits and signs do not switch the language; the first letter does.
            para("12 (a)", vec![], CharProps { lang: Some("de".into()), ..CharProps::default() }),
        ];
        doc.last_section = SectionProps::default();
        let opt = Options { hard_pages: true, ignore_lang: false, ..Options::default() };
        let got = write(&doc, read_map(MAP).unwrap(), &opt, ole::Objects::default(), ole::Numbers::default(), Items::default()).replace(O, "[").replace(C, "]");
        assert_eq!(
            got,
            "[es~para.]1. One[fr;p~\".]3[ee~para.][es~para.]2. Two[fr;p~\".]5[ee~para.][es~para.]x*y[ee~para.][es~note.]* A note[ee~note.][pg]\
             [es~para.]CHAPTER ONE[ee~para.][es~para.][lng~fr]H2O[ee~para.][es~para.]12 ([lng~de]a)[ee~para.]"
        );
    }

    #[test]
    fn doc_import_writes_picture_alt_text_and_equation_fields() {
        let mut doc = wordcraft_docbin::read(&sample("word-97.doc")).unwrap();
        let mut p = Paragraph::new();
        p.text = "See \u{FFFC} and \u{FFFC}\u{FFFC}".into();
        p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: CharProps::default() }];
        let field = |instr: &str| InlineObject::Field { instr: instr.into(), result: String::new(), locked: false, dirty: false, code: false, form: String::new() };
        p.objects = vec![
            InlineObject::Image { media: String::new(), w: 1.0, h: 1.0, alt: "A map".into(), float: Default::default(), crop: [0.0; 4], ole: None },
            field("EMBED Equation.DSMT4"),
            field("EMBED Equation.3"),
        ];
        doc.body = vec![std::sync::Arc::new(Block::Para(p))];
        doc.last_section = SectionProps::default();
        // The first equation field has an object that cannot be read here, the second none: the message for both.
        let got = write(&doc, read_map(MAP).unwrap(), &Options::default(), ole::Objects::queued(&[7]), ole::Numbers::default(), Items::default()).replace(O, "[").replace(C, "]");
        assert_eq!(got, "[tcs][es~para.]See [es~note.]A map[ee~note.] and [MathType-Related Error: Math object missing or invalid][MathType-Related Error: Math object missing or invalid][ee~para.][tce]");
    }

    /// An OLE file with a MathType equation (x over y), as word/embeddings holds it.
    pub(crate) fn equation_file() -> Vec<u8> {
        use std::io::Write;
        let mut d = vec![5, 1, 0, 6, 9];
        d.extend(b"DSMT6\0\x01");
        d.extend([1, 0, 3, 0, 11, 0, 0, 1, 0, 2, 0, 0x81, b'x', 0, 0, 1, 0, 2, 0, 0x81, b'y', 0, 0, 0, 0]);
        let mut native = vec![0u8; 28];
        native[8] = d.len() as u8;
        native.extend(d);
        let mut file = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
        file.create_stream("/Equation Native").unwrap().write_all(&native).unwrap();
        file.into_inner().into_inner()
    }

    #[test]
    fn doc_import_reads_mathtype_equations() {
        assert_eq!(embedded_equation(&equation_file()).unwrap().replace(O, "[").replace(C, "]"), "[fs]x[fl]y[fe]");
        let mut d = vec![5, 1, 0, 6, 9];
        d.extend(b"DSMT6\0\x01");
        d.extend([1, 0, 3, 0, 11, 0, 0, 1, 0, 2, 0, 0x81, b'x', 0, 0, 1, 0, 2, 0, 0x81, b'y', 0, 0, 0]);
        d.extend([3, 0, 10, 0, 0, 1, 0, 2, 0, 0x81, b'2', 0, 0, 0]);
        d.extend([3, 0, 10, 1, 0, 1, 0, 2, 0, 0x81, b'a', 0, 0, 1, 0, 2, 0, 0x81, b'3', 0, 0, 0, 0]);
        let got = ole::walk_equation(&d).replace(O, "[").replace(C, "]");
        assert_eq!(got, "[fs]x[fl]y[fe][sqrts]2[sqrte][ixrts]3[ixrtd]a[ixrte]");
        // The native stream's header: the MTEF after 28 bytes, its size at 8; an Ole10Native's trailing 0xFF dropped.
        let mut native = vec![0u8; 28];
        native[8] = 3;
        native.extend([5, 6, 7, 8]);
        assert_eq!(ole::native(&native, false), Some(&[5u8, 6, 7][..]));
        assert_eq!(ole::native(&[3, 0, 0, 0, 1, 0xFF, 0xFF], true), Some(&[1u8][..]));
    }

    #[test]
    fn doc_import_finds_ole_objects_by_their_runs() {
        let mut word = vec![0u8; 1536];
        let put = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        word[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes());
        put(&mut word, 0x4C, 10);
        put(&mut word, 0xFA, 0);
        put(&mut word, 0xFE, 12);
        put(&mut word, 0x1A2, 100);
        put(&mut word, 0x1A6, 21);
        // One FKP page (pn 2): one run, fc 0x805-0x806, with sprmCFOle2 1 and sprmCPicLocation 4242.
        put(&mut word, 1024, 0x805);
        put(&mut word, 1028, 0x806);
        word[1024 + 8] = 0x80;
        word[1024 + 511] = 1;
        let chpx = [10, 0x0A, 0x08, 1, 0x03, 0x6A, 0x92, 0x10, 0, 0];
        word[1024 + 0x100..1024 + 0x100 + 10].copy_from_slice(&chpx);
        let mut table = vec![0u8; 121];
        put(&mut table, 0, 0x800);
        put(&mut table, 4, 0x900);
        put(&mut table, 8, 2);
        table[100] = 2;
        put(&mut table, 101, 16);
        put(&mut table, 105, 0);
        put(&mut table, 109, 10);
        put(&mut table, 115, (0x800 * 2) | 0x4000_0000);
        assert_eq!(ole::objects(&word, &table), vec![(5, 4242)]);
    }

    #[test]
    fn doc_import_writes_numbers_in_their_formats() {
        let put = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        // Two sections (PlcfSed at 0): the first has no properties, the second capital roman page numbers.
        let mut word = vec![0u8; 0x400];
        put(&mut word, 0x9A + 6 * 8 + 4, 36);
        word[0x300..0x309].copy_from_slice(&[7, 0, 0x44, 0x50, 1, 0, 0x0E, 0x30, 1]);
        let mut table = vec![0u8; 40 + 500];
        put(&mut table, 12 + 2, 0x3FE);
        put(&mut table, 24 + 2, 0x300);
        // The document properties at 40: footnotes from 3 in letters, endnotes in small roman.
        put(&mut word, 0x9A + 31 * 8, 40);
        put(&mut word, 0x9A + 31 * 8 + 4, 500);
        table[40 + 2] = 3 << 2;
        table[40 + 0x1EC] = 4;
        table[40 + 0x1EE] = 2;
        let numbers = ole::numbers(&word, &table);
        assert_eq!((numbers.starts, numbers.pages.len()), ([3, 0], 2));
        assert_eq!([numbers.notes[0], numbers.notes[1], numbers.pages[0], numbers.pages[1]].map(|f| f.format(4)), ["d", "iv", "4", "IV"]);

        let mut doc = wordcraft_docbin::read(&sample("word-97.doc")).unwrap();
        let mut p = Paragraph::new();
        p.text = format!("a{PAGE_BREAK}b");
        p.runs = vec![wordcraft_doc::para::Run { len: p.text.len(), props: CharProps::default() }];
        doc.body = vec![std::sync::Arc::new(Block::Para(p))];
        doc.last_section = SectionProps::default();
        let numbers = ole::Numbers { pages: vec![ole::numbers(&word, &table).pages[1]], ..Default::default() };
        let opt = Options { print_pages: PrintPages::Internal, ..Options::default() };
        let got = write(&doc, read_map(MAP).unwrap(), &opt, ole::Objects::default(), numbers, Items::default()).replace(O, "[").replace(C, "]");
        assert!(got.contains("[lea]II "), "{got}");
    }
}
