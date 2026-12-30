//! The editing area's model (spec 27 section 5): the caret is a place in
//! the document, not in the text on the screen, and the screen shows either the formatted page lines (each page's
//! lines, then a separator row) or the coded rows. Where a place shows is found through the laid-out pages: the cell
//! that came from it, or where the formatter's pen stood at it (format::Line::marks), so a caret can stand on a space
//! the line does not show or on an empty last line, and what is typed goes in at that place.
//!
//! A code is one unit for the caret and for deleting: the caret goes over it at once, and Backspace after it or
//! Delete before it takes the whole code (with the editor's own line break after a [p] or [l]), though the formatted
//! view does not show it (spec 27 5a).

use crate::doctext::{Hunk, Shown};
use crate::engine::StyleTable;
use crate::format::{format_traced, locate, position_of, reformat, Layout, Page, Trail};
use crate::fview::View;

/// A caret movement (spec 27 5a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Right,
    Left,
    Up,
    Down,
    /// To the first cell of the line (the row in the coded view).
    Home,
    /// To just after the last cell of the line (the row's end in the coded view).
    End,
    WordRight,
    WordLeft,
    /// The start of the document, past the codes at its start.
    DocStart,
    DocEnd,
    /// To the previous or next paragraph code.
    ParagraphUp,
    ParagraphDown,
}

/// What a screen row shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Line `line` (0-based) of page `page`.
    Line { page: usize, line: usize },
    /// The page break row after page `page`'s lines (formatted view).
    Break { page: usize },
    /// Row `row` of the coded view.
    Coded { row: usize },
}

#[derive(Debug, Clone)]
pub struct Editor {
    pub doc: Shown,
    pub layout: Layout,
    pub styles: Option<StyleTable>,
    /// The coded view (View, Codes) and its row width (65 for a print document, 42 for a braille one).
    pub coded: bool,
    pub coded_width: usize,
    /// The laid-out pages (formatted view; empty in the coded view).
    pub pages: std::rc::Rc<Vec<Page>>,
    /// The text screen readers get: the formatted page lines, or the coded rows (spec 27 section 6).
    pub view: View,
    pub caret: usize,
    pub anchor: usize,
    /// The column Up and Down keep to (spec 27 5a, view+0x50).
    want: Option<usize>,
    /// The first screen row of each page (formatted view): its lines, then its page break row.
    page_rows: Vec<usize>,
    len: usize,
    /// What lets the formatted view be laid out again from the page an edit is on.
    trail: Trail,
    /// What takes back each change of the text since this was last emptied, for Edit, Undo (crate::undo).
    pub log: Vec<crate::undo::Change>,
}

impl Editor {
    pub fn new(doc: Shown, layout: Layout, styles: Option<StyleTable>, coded: bool, coded_width: usize) -> Editor {
        let mut e = Editor {
            doc,
            layout,
            styles,
            coded,
            coded_width,
            pages: std::rc::Rc::new(Vec::new()),
            view: View::default(),
            caret: 0,
            anchor: 0,
            want: None,
            page_rows: Vec::new(),
            len: 0,
            trail: Trail::default(),
            log: Vec::new(),
        };
        e.relayout();
        e
    }

    /// An editor over pages laid out already (the web page keeps them itself); with none, the coded view.
    pub fn over(doc: Shown, layout: Layout, pages: Option<std::rc::Rc<Vec<Page>>>, coded_width: usize) -> Editor {
        let mut e = Editor {
            len: doc.text.chars().count(),
            doc,
            layout,
            styles: None,
            coded: pages.is_none(),
            coded_width,
            pages: std::rc::Rc::new(Vec::new()),
            view: View::default(),
            caret: 0,
            anchor: 0,
            want: None,
            page_rows: Vec::new(),
            trail: Trail::default(),
            log: Vec::new(),
        };
        match pages {
            Some(pages) => e.take_pages(pages),
            None => e.view = View::coded(&e.doc, coded_width),
        }
        e
    }

    /// `pages` are the formatted view's.
    fn take_pages(&mut self, pages: std::rc::Rc<Vec<Page>>) {
        self.pages = pages;
        self.view = View::new(&self.pages);
        let mut at = 0;
        self.page_rows = self
            .pages
            .iter()
            .map(|p| {
                let first = at;
                at += p.lines.len() + 1;
                first
            })
            .collect();
    }

    /// The place of the caret and the selection's other end, set as they are (Up and Down keep their column when
    /// nothing moved).
    pub fn stand(&mut self, caret: usize, anchor: usize) {
        if (self.caret, self.anchor) != (caret, anchor) {
            (self.caret, self.anchor) = (caret.min(self.len), anchor.min(self.len));
            self.want = None;
        }
    }

    /// Lays the document out again (or its coded rows) after a change.
    pub fn relayout(&mut self) {
        self.relayout_edit(None);
    }

    /// Lays the document out again; after an edit that replaced places `from` to `old_to` with `from` to `new_to`,
    /// from the page the edit is on (spec 27 5d).
    fn relayout_edit(&mut self, edit: Option<(usize, usize, usize)>) {
        self.len = self.doc.text.chars().count();
        if self.coded {
            self.pages = std::rc::Rc::new(Vec::new());
            self.trail = Trail::default();
            self.view = View::coded(&self.doc, self.coded_width);
            self.page_rows = Vec::new();
        } else {
            let (pages, trail) = match edit {
                Some((from, old_to, new_to)) => reformat(
                    std::rc::Rc::try_unwrap(std::mem::take(&mut self.pages)).unwrap_or_else(|p| (*p).clone()),
                    std::mem::take(&mut self.trail),
                    &self.doc,
                    &self.layout,
                    self.styles.as_ref(),
                    from,
                    old_to,
                    new_to,
                ),
                None => {
                    // The old pages and trail go before the new ones are made, so a book is not held twice (L1).
                    self.pages = std::rc::Rc::new(Vec::new());
                    self.trail = Trail::default();
                    format_traced(&self.doc, &self.layout, self.styles.as_ref())
                }
            };
            self.take_pages(std::rc::Rc::new(pages));
            self.trail = trail;
        }
        self.caret = self.caret.min(self.len);
        self.anchor = self.anchor.min(self.len);
    }

    /// Puts another document in, the caret at `caret`.
    pub fn set_doc(&mut self, doc: Shown, caret: usize) {
        self.doc = doc;
        self.log.clear();
        self.relayout();
        self.set_caret(caret);
    }

    /// Makes the document `doc`, an edit: what differs is changed and laid out again, and the rest stays as it is.
    pub fn put_doc(&mut self, doc: &Shown) {
        let hunks = self.doc.changes_to(doc);
        self.change(&hunks);
        self.want = None;
    }

    /// Puts `put` in at each of `places` (none inside a code), the caret after the first.
    pub fn put_at(&mut self, places: &[usize], put: &Shown) {
        let mut places = places.to_vec();
        places.sort_unstable();
        let hunks: Vec<Hunk> = places.iter().map(|&at| Hunk { at, len: 0, put: put.clone() }).collect();
        self.change(&hunks);
        if let Some(first) = places.first() {
            self.set_caret(first + put.text.chars().count());
        }
    }

    /// Puts `hunks` in the document and lays it out again from there.
    fn change(&mut self, hunks: &[Hunk]) {
        if hunks.is_empty() {
            return;
        }
        let (doc, back) = self.doc.splice(hunks);
        self.doc = doc;
        self.relayout_edit(crate::undo::stretch_of(&back));
        if hunks.iter().zip(&back).any(|(h, b)| h.put != b.put) {
            self.log.push(back);
        }
    }

    /// Takes back changes this logged, last first, and lays the document out again once; what takes each of these
    /// back, in the order they were applied.
    pub(crate) fn take_back(&mut self, changes: Vec<crate::undo::Change>) -> Vec<crate::undo::Change> {
        let (back, stretch) = crate::undo::take_back(&mut self.doc, changes);
        if stretch.is_some() {
            self.relayout_edit(stretch);
        }
        back
    }

    pub fn set_view(&mut self, coded: bool) {
        self.coded = coded;
        self.want = None;
        self.relayout();
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The selection, start before end (equal when there is none).
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn set_caret(&mut self, pos: usize) {
        self.caret = self.out_of_code(pos.min(self.len));
        self.anchor = self.caret;
        self.want = None;
    }

    pub fn select(&mut self, from: usize, to: usize) {
        self.anchor = self.out_of_code(from.min(self.len));
        self.caret = self.out_of_code(to.min(self.len));
        self.want = None;
    }

    /// The number of screen rows.
    pub fn rows(&self) -> usize {
        if self.coded {
            self.view.lines.len()
        } else {
            self.pages.iter().map(|p| p.lines.len() + 1).sum()
        }
    }

    /// What screen row `row` shows.
    pub fn row(&self, row: usize) -> Option<Row> {
        if self.coded {
            return (row < self.view.lines.len()).then_some(Row::Coded { row });
        }
        let page = self.page_rows.partition_point(|&r| r <= row).checked_sub(1)?;
        let line = row - self.page_rows[page];
        let lines = self.pages[page].lines.len();
        match line.cmp(&lines) {
            std::cmp::Ordering::Less => Some(Row::Line { page, line }),
            std::cmp::Ordering::Equal => Some(Row::Break { page }),
            std::cmp::Ordering::Greater => None,
        }
    }

    /// The text of screen row `row` (empty for a page break row).
    pub fn row_text(&self, row: usize) -> String {
        match self.row(row) {
            Some(Row::Line { page, line }) => self.pages[page].lines[line].text.clone(),
            Some(Row::Coded { row }) => self.view.line_text(row).chars().filter(|&c| c != '\n').collect(),
            _ => String::new(),
        }
    }

    /// The length in characters of screen row `row`'s text (0 for a page break row).
    pub fn row_len(&self, row: usize) -> usize {
        match self.row(row) {
            Some(Row::Line { page, line }) => self.pages[page].lines[line].text.chars().count(),
            Some(Row::Coded { row }) => self.view.line_text(row).chars().filter(|&c| c != '\n').count(),
            _ => 0,
        }
    }

    /// The most characters a screen row can hold: the coded view's row width, or the layout's cells per line.
    pub fn row_width(&self) -> usize {
        if self.coded {
            self.coded_width
        } else {
            self.layout.cells
        }
    }

    /// The column ranges of screen row `row` that show a code in its display form (coded view), drawn in the code
    /// font inside a box (spec 27 4a); none in the formatted view, where codes are hidden.
    pub fn row_codes(&self, row: usize) -> Vec<(usize, usize)> {
        match self.row(row) {
            Some(Row::Coded { row }) => {
                let start = self.view.lines[row].2;
                let end = self.view.line_end(row);
                let from = self.view.codes.partition_point(|c| c.0 < start);
                self.view.codes[from..].iter().take_while(|c| c.0 < end).map(|c| (c.0 - start, c.1.min(end) - start)).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The document place that each character of row `row` came from (None for cells the formatter added). In the
    /// coded view every character stands for a document place (the characters showing a code for the code's start).
    pub fn row_sources(&self, row: usize) -> Vec<Option<usize>> {
        match self.row(row) {
            Some(Row::Line { page, line }) => self.pages[page].lines[line].sources.iter().collect(),
            Some(Row::Coded { row }) => {
                let start = self.view.lines[row].2;
                let n = self.row_text(row).chars().count();
                (0..n).map(|k| Some(self.view.to_document(&[], start + k))).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The first screen row of page `page` (formatted view).
    pub fn page_row(&self, page: usize) -> usize {
        self.page_rows.get(page).copied().unwrap_or(0)
    }

    /// Where document place `pos` shows: its screen row and column (0-based).
    pub fn place(&self, pos: usize) -> (usize, usize) {
        if self.coded {
            let at = self.view.to_view(&[], pos);
            return self.view.line_at(at).unwrap_or((0, 0));
        }
        if self.pages.is_empty() {
            return (0, 0);
        }
        let (p, l, c) = locate(&self.pages, pos);
        (self.page_rows[p - 1] + l - 1, c - 1)
    }

    /// The caret's screen row and column.
    pub fn caret_place(&self) -> (usize, usize) {
        self.place(self.caret)
    }

    /// The blanks around place `pos` that a line ends with in the formatted view, before and after `pos`: the page does
    /// not show them until something follows on the line, so they have no cell of their own. (0, 0) anywhere else, and
    /// where a line was only broken at the blank.
    pub fn end_blanks(&self, pos: usize) -> (usize, usize) {
        let (row, col) = self.place(pos);
        if self.coded || col != self.row_len(row) {
            return (0, 0);
        }
        let from = pos.saturating_sub(self.layout.cells);
        let around: Vec<char> = self.doc.text.chars().skip(from).take(pos - from + self.layout.cells + 1).collect();
        let (ahead, behind) = around.split_at((pos - from).min(around.len()));
        let after = behind.iter().take_while(|&&c| c == ' ').count();
        let end = pos + after;
        if end < self.len && behind.get(after) != Some(&'\n') && !self.doc.codes.iter().any(|c| c.0 == end) {
            return (0, 0);
        }
        let before = ahead.iter().rev().take_while(|&&c| c == ' ').count();
        // A blank that shows (after a tab, or in a fill) has a cell, and counts as the text it is.
        let before = (1..=before).take_while(|&k| self.place(pos - k) == (row, col)).count();
        (before, after)
    }

    /// The document place at screen row `row`, column `col` (a click, or Up and Down to the wanted column, spec 27
    /// 5c): the cell there, else the first cell after it on the row, else where the line ends. A page break row
    /// counts as the line above it.
    pub fn pos_at(&self, row: usize, col: usize) -> usize {
        match self.row(row) {
            Some(Row::Coded { row }) => {
                let start = self.view.lines[row].2;
                let n = self.row_text(row).chars().count();
                self.view.to_document(&[], start + col.min(n))
            }
            Some(Row::Line { page, line }) => position_of(&self.pages, page + 1, line + 1, col + 1).unwrap_or(self.len),
            Some(Row::Break { page }) => {
                let line = self.pages[page].lines.len().saturating_sub(1);
                position_of(&self.pages, page + 1, line + 1, col + 1).unwrap_or(self.len)
            }
            None => self.len,
        }
    }

    /// The code (range from its opening bracket to just after its closing one, with the editor's own line break
    /// after a [p] or [l]) that starts at `pos`.
    fn unit_from(&self, pos: usize) -> Option<(usize, usize)> {
        let &(s, e) = self.doc.codes.iter().find(|c| c.0 == pos)?;
        Some((s, if self.doc.is_own_break(e) { e + 1 } else { e }))
    }

    /// The code that ends at `pos` (its own line break included).
    fn unit_to(&self, pos: usize) -> Option<(usize, usize)> {
        if self.doc.is_own_break(pos.checked_sub(1)?) {
            let &(s, _) = self.doc.codes.iter().find(|c| c.1 == pos - 1)?;
            return Some((s, pos));
        }
        let &(s, e) = self.doc.codes.iter().find(|c| c.1 == pos)?;
        Some((s, e))
    }

    /// A place inside a code goes to the code's start (the caret never stands inside a code).
    fn out_of_code(&self, pos: usize) -> usize {
        if let Some(&(s, _)) = self.doc.codes.iter().find(|c| c.0 < pos && pos < c.1) {
            return s;
        }
        // Between a [p] or [l] and the editor's own line break after it: the code's start.
        if self.doc.is_own_break(pos) {
            if let Some(&(s, _)) = self.doc.codes.iter().find(|c| c.1 == pos) {
                return s;
            }
        }
        pos
    }

    /// The formatted view's places a running head or foot takes off the text, each from its start code to after its end
    /// code: none of them shows where it stands in the document, so the caret passes over them as one.
    fn heads(&self) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        if self.coded {
            return out;
        }
        let mut open: Option<(usize, &str)> = None;
        let mut codes = self.doc.codes.iter().peekable();
        let mut name = String::new();
        for (i, c) in self.doc.text.chars().enumerate() {
            let Some(&&(s, e)) = codes.peek() else { break };
            if i > s && i + 1 < e && name.len() < 4 {
                name.push(c);
            }
            if i + 1 == e {
                match (name.as_str(), open) {
                    ("tls", _) => open = Some((s, "tle")),
                    ("rfs", _) => open = Some((s, "rfe")),
                    (n, Some((from, end))) if n == end => {
                        out.push((from, e));
                        open = None;
                    }
                    _ => {}
                }
                name.clear();
                codes.next();
            }
        }
        out
    }

    /// `pos`, or the end of the running head or foot it is inside (its start when going back).
    fn past_head(&self, pos: usize, back: bool) -> usize {
        self.heads().iter().find(|h| h.0 < pos && pos < h.1).map_or(pos, |h| if back { h.0 } else { h.1 })
    }

    /// The document's places on formatted row `row`, each with its column and whether a code stands there, in order.
    fn row_places(&self, page: usize, line: usize) -> Vec<(usize, usize, bool)> {
        let ln = &self.pages[page].lines[line];
        let cells = ln.sources.iter().enumerate().filter_map(|(c, s)| Some((s?, c, false)));
        let marks = ln.marks.iter().map(|(p, c)| (p, c, self.doc.codes.iter().any(|k| k.0 == p)));
        let mut out: Vec<_> = cells.chain(marks).collect();
        out.sort_unstable();
        out
    }

    /// The place of row `row` nearest to column `want` for Up (`up`) and Down, text before a code (spec 27 5c).
    fn nearest_on_row(&self, row: usize, want: usize, up: bool) -> usize {
        let Some(Row::Line { page, line }) = self.row(row) else { return self.pos_at(row, want) };
        let places = self.row_places(page, line);
        let far = |x: &&(usize, usize, bool)| x.1.abs_diff(want) * 2 + usize::from(x.2);
        let best = if up { places.iter().rev().min_by_key(far) } else { places.iter().min_by_key(far) };
        best.map_or_else(|| self.pos_at(row, want), |x| x.0)
    }

    fn step_right(&self, pos: usize) -> usize {
        match self.unit_from(pos) {
            Some((_, e)) => e,
            None => self.syllable(pos).map_or((pos + 1).min(self.len), |s| s.1),
        }
    }

    /// The Korean syllable the character at `pos` is in (edit_rules::syllable).
    fn syllable(&self, pos: usize) -> Option<(usize, usize)> {
        let first = pos.saturating_sub(2);
        let near: Vec<char> = self.doc.text.chars().skip(first).take(5).collect();
        crate::edit_rules::syllable(&near, pos - first).map(|(s, e)| (s + first, e + first))
    }

    fn step_left(&self, pos: usize) -> usize {
        match self.unit_to(pos) {
            Some((s, _)) => s,
            None if pos == 0 => 0,
            None => self.syllable(pos - 1).map_or(pos - 1, |s| s.0),
        }
    }

    fn char_at(&self, pos: usize) -> Option<char> {
        self.doc.text.chars().nth(pos)
    }

    fn is_code(&self, pos: usize) -> bool {
        self.doc.codes.iter().any(|c| c.0 <= pos && pos < c.1)
    }

    /// Whether row `row` holds a place of the document, a blank line's too (Up and Down pass over the others, spec 27 5a).
    fn row_has_text(&self, row: usize) -> bool {
        match self.row(row) {
            Some(Row::Line { page, line }) => self.pages[page].lines[line].sources.any() || !self.pages[page].lines[line].marks.is_empty(),
            Some(Row::Coded { .. }) => true,
            _ => false,
        }
    }

    /// Moves the caret; with `extend`, the selection's other end stays where it was (Shift).
    pub fn move_caret(&mut self, m: Move, extend: bool) {
        let keep_want = matches!(m, Move::Up | Move::Down);
        let to = match m {
            Move::Right => self.past_head(self.step_right(self.caret), false),
            Move::Left => self.past_head(self.step_left(self.caret), true),
            Move::Up | Move::Down => {
                let (row, col) = self.caret_place();
                let want = *self.want.get_or_insert(col);
                let rows = self.rows();
                let mut r = row as i64;
                let target = loop {
                    r += if m == Move::Up { -1 } else { 1 };
                    if r < 0 || r as usize >= rows {
                        break None;
                    }
                    if self.row_has_text(r as usize) {
                        break Some(r as usize);
                    }
                };
                match target {
                    Some(r) => self.nearest_on_row(r, want, m == Move::Up),
                    None => self.caret,
                }
            }
            Move::Home => {
                let (row, _) = self.caret_place();
                match self.row(row) {
                    // Back from the caret as long as the place is on the row, codes and spaces too.
                    Some(Row::Line { page, line }) => {
                        let on: Vec<usize> = self.row_places(page, line).iter().map(|x| x.0).collect();
                        let mut at = self.caret;
                        loop {
                            let next = self.past_head(self.step_left(at), true);
                            if next == at || on.binary_search(&next).is_err() {
                                break at;
                            }
                            at = next;
                        }
                    }
                    _ => self.pos_at(row, 0),
                }
            }
            Move::End => {
                let (row, _) = self.caret_place();
                let to = self.pos_at(row, self.row_text(row).chars().count());
                // A row that ends inside a word: its last cell, as the place after it is on the next row.
                if self.place(to).0 > row {
                    self.step_left(to)
                } else {
                    to
                }
            }
            Move::WordRight => self.past_head(self.word_right(self.caret), false),
            Move::WordLeft => self.past_head(self.word_left(self.caret), true),
            Move::DocStart => {
                let mut p = 0;
                while let Some((_, e)) = self.unit_from(p) {
                    p = e;
                }
                p
            }
            Move::DocEnd => self.len,
            Move::ParagraphDown => self.paragraph_down(),
            Move::ParagraphUp => self.paragraph_up(),
        };
        self.caret = to.min(self.len);
        if !extend {
            self.anchor = self.caret;
        }
        if !keep_want {
            self.want = None;
        }
    }

    /// Page Up and Page Down (spec 27 section 7), `mode` 0 a screen of `rows` rows, 1 the same line and column on the page
    /// before or after, 2 the top of that page. `kept` is what the last of these keys answered: the caret it left, and the
    /// line and column the first of them was pressed at, past a page that is too short for them.
    pub fn move_page(&mut self, mode: usize, down: bool, extend: bool, rows: usize, kept: Option<(usize, usize, usize)>) -> Option<(usize, usize, usize)> {
        let (row, col) = self.caret_place();
        if let Some(Row::Line { page, line }) = self.row(row).filter(|_| mode != 0) {
            let last = self.pages.len().saturating_sub(1);
            let p = if down { (page + 1).min(last) } else { page.saturating_sub(1) };
            let mut place = None;
            let to = if mode == 1 {
                let (line, col) = kept.filter(|k| k.0 == self.caret).map_or((line, col), |k| (k.1, k.2));
                place = Some((line, col));
                let lines = self.pages[p].lines.len();
                self.pos_at(self.page_row(p) + line.min(lines.saturating_sub(1)), col)
            } else {
                let first = self.pages[p].lines.iter().flat_map(|l| l.sources.iter().flatten()).next();
                first.unwrap_or_else(|| self.pos_at(self.page_row(p), 0))
            };
            if extend {
                self.select(self.anchor, to);
            } else {
                self.set_caret(to);
            }
            return place.map(|(line, col)| (self.caret, line, col));
        }
        for _ in 0..rows.saturating_sub(1).max(1) {
            let before = self.caret_place().0;
            self.move_caret(if down { Move::Down } else { Move::Up }, extend);
            if self.caret_place().0 == before {
                break;
            }
        }
        None
    }

    /// Selects the word under document place `pos`, as a double click does (spec 30 section
    /// 12 unknown 9, closed): spaces at the place are skipped forward; the word runs back to a space, a code's end
    /// or a code's start, and forward to a space, a code's start or a code's end; the selection holds the word's
    /// characters alone, with the caret at its end.
    pub fn select_word_at(&mut self, pos: usize) {
        let pos = pos.min(self.len);
        let text = &self.doc.text;
        let byte_of = |place: usize| text.char_indices().nth(place).map_or(text.len(), |(b, _)| b);
        // A code's start and end as the text has them (every code is a run of the document's codes list).
        let code_start = |place: usize| self.doc.codes.iter().any(|c| c.0 == place);
        let code_end = |place: usize| self.doc.codes.iter().any(|c| c.1 == place);
        let mut at = pos;
        let mut forward = text[byte_of(at)..].chars();
        while let Some(' ') = forward.clone().next() {
            at += 1;
            forward.next();
        }
        let mut start = at;
        let before: Vec<char> = text[..byte_of(at)].chars().rev().take_while(|&c| c != ' ').collect();
        for c in before {
            if code_start(start) || code_end(start) || c == '\n' {
                break;
            }
            start -= 1;
        }
        let mut end = at;
        for c in text[byte_of(at)..].chars() {
            if c == ' ' || c == '\n' || code_start(end) || code_end(end) {
                break;
            }
            end += 1;
        }
        self.anchor = start;
        self.caret = end;
        self.want = None;
    }

    /// Ctrl+U (spec 30 section 12 unknown 7, closed): the character at the caret is replaced
    /// by its capital form from the character table when it has one; a code or the end of the text is left alone.
    pub fn capitalize_at_caret(&mut self) -> Option<Shown> {
        let pos = self.caret;
        if pos >= self.len || self.doc.codes.iter().any(|c| c.0 <= pos && pos < c.1) {
            return None;
        }
        let c = self.doc.text.chars().nth(pos)?;
        let bytes = crate::internal::encode(&c.to_string()).ok()?;
        let code = match bytes.len() {
            1 => bytes[0] as i64,
            2 => (bytes[0] as i64) << 8 | bytes[1] as i64,
            _ => return None,
        };
        let capital = crate::engine::Chitab::builtin().capital(code);
        if capital == code {
            return None;
        }
        let out = if capital < 0x100 { vec![capital as u8] } else { vec![(capital >> 8) as u8, (capital & 0xff) as u8] };
        let replacement = crate::internal::decode(&out);
        Some(self.replace(pos, pos + 1, &Shown::plain(&replacement)))
    }

    /// Whether a word move stops at `p`, just after a move by one: after white space; in the formatted view at the first
    /// place of a line; in the coded view at a code and after one that no space follows.
    fn word_stop(&self, p: usize) -> bool {
        let space = |at: usize| self.char_at(at).is_some_and(char::is_whitespace);
        if p == 0 || p >= self.len {
            return true;
        }
        if self.coded {
            let after_code = self.unit_to(p).is_some();
            return self.is_code(p) || (after_code && !space(p)) || (!after_code && space(p - 1));
        }
        if space(p - 1) {
            return true;
        }
        let first = match self.row(self.place(p).0) {
            Some(Row::Line { page, line }) => self.pages[page].lines[line].sources.first(),
            _ => None,
        };
        first == Some(p)
    }

    /// Ctrl+Right: the start of the next word (00d9d7e0).
    fn word_right(&self, from: usize) -> usize {
        let mut p = from;
        while p < self.len {
            p = self.step_right(p);
            while !self.word_stop(p) {
                p = self.step_right(p);
            }
            if !self.char_at(p).is_some_and(char::is_whitespace) {
                break;
            }
        }
        self.past_codes(p)
    }

    /// Ctrl+Left: the start of the word before.
    fn word_left(&self, from: usize) -> usize {
        // Where only codes are between the caret and the word it stands at, the word is the one before.
        let mut p = from;
        while !self.coded && self.unit_to(p).is_some() {
            p = self.step_left(p);
        }
        while p > 0 {
            p = self.step_left(p);
            while !self.word_stop(p) {
                p = self.step_left(p);
            }
            if !self.char_at(p).is_some_and(char::is_whitespace) {
                break;
            }
        }
        self.past_codes(p)
    }

    /// In the formatted view, the place after the codes at `p`, which show nothing there.
    fn past_codes(&self, p: usize) -> usize {
        let mut p = p;
        while !self.coded && p < self.len && self.is_code(p) {
            p = self.step_right(p);
        }
        p
    }

    /// Whether the code or new line that starts at `p` ends a line or a paragraph. A [p] counts here too (PORT CHOICE:
    /// the reference passes over it, but its manual calls these the moves by paragraph).
    fn paragraph_ends(&self, p: usize) -> bool {
        match self.doc.code_at(p) {
            Some(name) => name == "p" || crate::fview::ends_line(&name),
            None => self.char_at(p) == Some('\n'),
        }
    }

    /// Whether a code, or a new line (which is one), starts at `p`.
    fn code_or_line(&self, p: usize) -> bool {
        self.is_code(p) || self.char_at(p) == Some('\n')
    }

    /// Ctrl+Down (00810d00): past the next code that ends a line or paragraph, and the codes that follow it.
    fn paragraph_down(&self) -> usize {
        let mut p = self.caret;
        while p < self.len && !self.paragraph_ends(p) {
            p = self.step_right(p);
        }
        while p < self.len && self.code_or_line(p) {
            p = self.step_right(p);
        }
        p
    }

    /// Ctrl+Up (00810e10): back over text to a code that ends a line or paragraph, then past it and the codes after it.
    fn paragraph_up(&self) -> usize {
        let mut p = self.caret;
        let mut text = false;
        while p > 0 {
            p = self.step_left(p);
            if self.code_or_line(p) {
                if text && self.paragraph_ends(p) {
                    break;
                }
            } else {
                text = true;
            }
        }
        while p < self.len && self.code_or_line(p) {
            p = self.step_right(p);
        }
        p
    }

    /// Replaces document places `from` to `to` with `put`; a code the range cuts into goes as a whole, with its own
    /// line break. The caret goes after `put`. Returns what was taken out.
    pub fn replace(&mut self, from: usize, to: usize, put: &Shown) -> Shown {
        let (from, to) = crate::edit_rules::whole_codes(&self.doc, from.min(self.len), to.min(self.len));
        let removed = self.doc.slice(from, to);
        self.change(&[Hunk { at: from, len: to.saturating_sub(from), put: put.clone() }]);
        self.caret = from + put.text.chars().count();
        self.anchor = self.caret;
        self.want = None;
        removed
    }

    /// Deletes the text from `from` to `to` as the editing keys do, and puts `put` in its place: a code of a pair whose
    /// other one is not in it stays, and one such code alone takes the other one with it (edit_rules). The caret goes
    /// after `put`. Returns what was taken out.
    pub fn replace_text(&mut self, from: usize, to: usize, put: &Shown) -> Shown {
        let (from, to) = (from.min(self.len), to.min(self.len));
        let taken = crate::edit_rules::taken(&self.doc, from, to);
        let from = crate::edit_rules::whole_codes(&self.doc, from, to).0;
        let mut removed = Shown::default();
        let mut hunks: Vec<Hunk> = Vec::with_capacity(taken.len() + 1);
        for &(s, e) in &taken {
            removed.push(&self.doc.slice(s, e));
            hunks.push(Hunk { at: s, len: e - s, put: Shown::default() });
        }
        match hunks.iter_mut().find(|h| h.at == from) {
            Some(h) => h.put = put.clone(),
            None if put.text.is_empty() => {}
            None => {
                hunks.push(Hunk { at: from, len: 0, put: put.clone() });
                hunks.sort_by_key(|h| h.at);
            }
        }
        // The other code of the pair, when it stood before.
        let before: usize = taken.iter().filter(|t| t.1 <= from).map(|t| t.1 - t.0).sum();
        self.change(&hunks);
        self.caret = from - before + put.text.chars().count();
        self.anchor = self.caret;
        self.want = None;
        removed
    }

    /// Types `put` at the caret, over the selection.
    pub fn insert(&mut self, put: &Shown) -> Shown {
        let (from, to) = self.selection();
        self.replace_text(from, to, put)
    }

    /// Whether Backspace does nothing here but sound the bell: in the formatted view, right after a code of a table
    /// that is not shown, its cell, row or start code (00810900).
    pub fn backspace_refused(&self) -> bool {
        if self.coded || self.caret == 0 || self.caret != self.anchor {
            return false;
        }
        let of_table = match self.unit_to(self.caret) {
            Some((s, _)) => self.doc.code_at(s).is_some_and(|n| {
                let n = n.to_ascii_lowercase();
                n == ">" || n.strip_prefix("htbs").is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphabetic()))
            }),
            None => self.char_at(self.caret - 1) == Some('\n'),
        };
        let at = |p: usize| self.doc.running_place(p);
        of_table && crate::table_cmd::table_at(&self.doc.to_running(), at(self.caret)).is_some()
    }

    /// Backspace (spec 27 5a): the selection; else the code ending at the caret, whole, and the other one of its pair;
    /// else the character before it; with `word`, the word before the caret.
    pub fn backspace(&mut self, word: bool) -> Shown {
        let (from, to) = self.selection();
        if from != to {
            return self.replace_text(from, to, &Shown::default());
        }
        if self.caret == 0 {
            return Shown::default();
        }
        let start = crate::edit_rules::back_to(&self.doc, self.caret, word);
        self.replace_text(start, self.caret, &Shown::default())
    }

    /// Delete (spec 27 5a): the selection; else the code starting at the caret, whole, and the other one of its pair;
    /// else the character there; with `word`, the word from the caret on.
    pub fn delete(&mut self, word: bool) -> Shown {
        let (from, to) = self.selection();
        if from != to {
            return self.replace_text(from, to, &Shown::default());
        }
        if self.caret >= self.len {
            return Shown::default();
        }
        let end = crate::edit_rules::on_to(&self.doc, self.caret, word);
        self.replace_text(self.caret, end, &Shown::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(text: &str, cells: usize, lines: usize) -> Editor {
        let mut e = Editor::new(Shown::marked(text), Layout::braille(cells, lines), None, false, 42);
        e.set_caret(e.len());
        e
    }

    fn typed(e: &mut Editor, s: &str) {
        for c in s.chars() {
            e.insert(&Shown::plain(&c.to_string()));
        }
    }

    #[test]
    fn a_line_after_a_line_code_is_entered_after_the_code() {
        // [l] and [p] are followed by a line break of the editor's own, which no caret stands before: typed text goes
        // on the line the caret is on, and the code before it stays.
        let doc = "a[l]b[l][hl1]c[l]";
        for coded in [false, true] {
            for row in 0..4 {
                for how in 0..3 {
                    let mut e = Editor::new(Shown::marked(doc), Layout::braille(10, 9), None, coded, 4);
                    let rows = if coded { e.rows() } else { 4 };
                    if row >= rows {
                        continue;
                    }
                    match how {
                        0 => (0..row).for_each(|_| e.move_caret(Move::Down, false)),
                        1 => {
                            e.move_caret(Move::DocEnd, false);
                            (row + 1..rows).for_each(|_| e.move_caret(Move::Up, false));
                        }
                        _ => e.set_caret(e.pos_at(row, 0)),
                    }
                    let at = e.caret_place().0;
                    assert_eq!(at, row, "row {row} way {how} coded {coded}");
                    e.insert(&Shown::plain("x"));
                    assert_eq!(e.doc.to_running().matches("l").count(), 4, "row {row} way {how} coded {coded}: {:?}", e.doc.text);
                    if !coded {
                        assert_eq!(e.caret_place().0, row);
                    }
                }
            }
        }
    }

    #[test]
    fn page_keys_go_over_pages_laid_out_elsewhere() {
        // Pages of 4 lines of 5 cells: a to d, e and f, then g to j.
        let doc = Shown::marked("a[l]b[l]c[l]d[l]e[l]f[pg]g[l]h[l]i[l]j");
        let layout = Layout::braille(5, 4);
        let pages = std::rc::Rc::new(crate::format::format(&doc, &layout, None));
        let mut e = Editor::over(doc.clone(), layout.clone(), Some(pages), 42);
        let at = |c: char| doc.text.chars().position(|x| x == c).unwrap();
        let on = |e: &Editor| doc.text.chars().nth(e.caret).unwrap();
        e.stand(at('d'), at('d'));
        // The same line: with no text there on the next page, the first text after it; the line is kept for the next key.
        let kept = e.move_page(1, true, false, 10, None);
        assert_eq!(on(&e), 'g');
        e.move_page(1, true, false, 10, kept);
        assert_eq!(on(&e), 'j');
        // The top of the page before, and a selection from where the caret stood.
        e.move_page(2, false, true, 10, None);
        assert_eq!((on(&e), e.anchor), ('e', at('j')));
        // A screen of three rows moves two.
        e.stand(at('a'), at('a'));
        e.move_page(0, true, false, 3, None);
        assert_eq!(e.caret_place(), (2, 0));
        // The coded view has no pages: the keys move by the screen there.
        let mut e = Editor::over(Shown::plain("one two six"), layout, None, 4);
        e.stand(0, 0);
        assert_eq!(e.move_page(1, true, false, 3, None), None);
        assert_eq!(e.caret, 8);
    }

    #[test]
    fn spaces_typed_at_a_line_end_stay() {
        // Lines of 5 cells: "one" fills the first line and the space after it is not shown.
        let mut e = ed("", 5, 4);
        typed(&mut e, "one two three");
        assert_eq!(e.doc.text, "one two three");
        // After typing "one ", the caret stands after "one" on its line, and the next word goes after the space.
        let mut e = ed("", 5, 4);
        typed(&mut e, "one ");
        assert_eq!(e.caret_place(), (0, 3));
        assert_eq!(e.end_blanks(e.caret), (1, 0));
        assert_eq!(e.end_blanks(3), (0, 1));
        assert_eq!(e.end_blanks(2), (0, 0));
        typed(&mut e, "xy");
        // The blank the line is broken at is no line end's.
        assert_eq!(e.end_blanks(3), (0, 0));
        assert_eq!(e.doc.text, "one xy");
        assert_eq!(e.row_text(1), "xy");
        // The caret moved away and back to the space keeps it: Left from the "x" stands on the space, at the end
        // of the first line, and what is typed goes before the space.
        e.move_caret(Move::Left, false);
        e.move_caret(Move::Left, false);
        assert_eq!(e.caret, 4);
        assert_eq!(e.caret_place(), (1, 0));
        e.move_caret(Move::Left, false);
        assert_eq!(e.caret, 3);
        assert_eq!(e.caret_place(), (0, 3));
        typed(&mut e, "z");
        assert_eq!(e.doc.text, "onez xy");
    }

    #[test]
    fn an_empty_last_line_takes_the_caret() {
        let mut e = ed("abc", 10, 3);
        typed(&mut e, "\n");
        assert_eq!(e.doc.text, "abc\n");
        assert_eq!(e.caret_place(), (1, 0));
        typed(&mut e, "d");
        assert_eq!(e.doc.text, "abc\nd");
        // Two empty lines at the end.
        let mut e = ed("abc", 10, 4);
        typed(&mut e, "\n\n");
        assert_eq!(e.caret_place(), (2, 0));
    }

    #[test]
    fn a_code_is_one_unit() {
        // "a[p]\nb": the [p] code with the editor's own line break after it.
        let mut e = ed("a[p]\nb", 10, 3);
        e.set_caret(1);
        e.move_caret(Move::Right, false);
        assert_eq!(e.caret, 5);
        e.move_caret(Move::Left, false);
        assert_eq!(e.caret, 1);
        // Backspace after it takes the code and its line break; Delete before it the same.
        e.set_caret(5);
        e.backspace(false);
        assert_eq!(e.doc.text, "ab");
        let mut e = ed("a[p]\nb", 10, 3);
        e.set_caret(1);
        e.delete(false);
        assert_eq!(e.doc.text, "ab");
        // Typing over a selection that cuts into a code takes the whole code.
        let mut e = ed("a[hds]b", 10, 3);
        e.replace(0, 3, &Shown::plain("x"));
        assert_eq!(e.doc.text, "xb");
    }

    #[test]
    fn word_moves_stop_at_line_starts_and_at_codes() {
        let moves = |e: &mut Editor, m: Move| -> Vec<usize> {
            let mut out = Vec::new();
            loop {
                let was = e.caret;
                e.move_caret(m, false);
                if e.caret == was {
                    return out;
                }
                out.push(e.caret);
            }
        };
        let text = "one two[es~x]three[ee~x] four[l]\nfive six";
        let mut e = ed(text, 20, 5);
        let at = |s: &str| text.find(s).unwrap();
        e.set_caret(0);
        assert_eq!(moves(&mut e, Move::WordRight), [at("two"), at("four"), at("five"), at("six"), text.len()]);
        assert_eq!(moves(&mut e, Move::WordLeft), [at("six"), at("five"), at("four"), at("two"), 0]);
        e.coded = true;
        e.relayout();
        e.set_caret(0);
        assert_eq!(moves(&mut e, Move::WordRight)[..4], [at("two"), at("[es~x]"), at("three"), at("[ee~x]")]);
        // A deleted word leaves the paragraph after it.
        let mut e = ed("one[p]\ntwo three", 20, 5);
        e.set_caret(0);
        e.delete(true);
        assert_eq!(e.doc.text, "[p]\ntwo three");
    }

    #[test]
    fn paragraph_moves_stop_at_paragraph_and_line_codes() {
        let text = "[es~para.]One [es~italic]two[ee~italic] three[ee~para.][es~para.]Four\nfive[p]\nsix";
        let mut e = ed(text, 40, 9);
        let at = |s: &str| text.find(s).unwrap();
        e.set_caret(at("One"));
        for to in ["Four", "five", "six"] {
            e.move_caret(Move::ParagraphDown, false);
            assert_eq!(e.caret, at(to));
        }
        e.move_caret(Move::Right, false);
        for to in ["six", "five", "Four", "One"] {
            e.move_caret(Move::ParagraphUp, false);
            assert_eq!(e.caret, at(to));
        }
    }

    #[test]
    fn backspace_leaves_the_codes_of_a_table() {
        let text = "[htbs]a[>]b\nc[>]d[htbe]x[>]y";
        let mut e = ed(text, 40, 9);
        for (s, refused) in [("a[", true), ("b\n", true), ("c[", true), ("d[", true), ("[>]b", false), ("y", false)] {
            e.set_caret(text.find(s).unwrap());
            assert_eq!(e.backspace_refused(), refused, "{s}");
        }
    }

    #[test]
    fn typing_over_a_selection_keeps_a_code_whose_pair_stays() {
        let text = "[es~h.]Title[ee~h.][es~p.]Body[ee~p.]";
        let mut e = ed(text, 40, 9);
        e.select(text.find("tle").unwrap(), text.find("dy").unwrap());
        e.insert(&Shown::plain("x"));
        assert_eq!((e.doc.text.as_str(), e.caret), ("[es~h.]Tix[ee~h.][es~p.]dy[ee~p.]", 10));
        assert_eq!(e.doc.codes.len(), 4);
        // A code before the caret goes with the one deleted.
        e.set_caret("[es~h.]Tix".len());
        e.delete(false);
        assert_eq!((e.doc.text.as_str(), e.caret), ("Tix[es~p.]dy[ee~p.]", 3));
    }

    #[test]
    fn up_and_down_keep_the_column_and_stop_on_blank_lines() {
        // Lines "aaa bbb", "ccc", then a blank line before "ddd" ([<] twice).
        let mut e = ed("aaa bbb ccc\n\nddd", 8, 5);
        e.set_caret(5);
        assert_eq!(e.caret_place(), (0, 5));
        e.move_caret(Move::Down, false);
        // "ccc" is shorter: the caret goes to its end.
        assert_eq!(e.caret_place(), (1, 3));
        e.move_caret(Move::Down, false);
        // The blank line has a place of its own; the wanted column 5 is kept, past the end of "ddd".
        assert_eq!(e.caret_place(), (2, 0));
        e.move_caret(Move::Down, false);
        assert_eq!(e.caret_place(), (3, 3));
        for _ in 0..3 {
            e.move_caret(Move::Up, false);
        }
        assert_eq!(e.caret_place(), (0, 5));
    }

    #[test]
    fn a_double_click_selects_the_word_alone_and_stops_at_codes() {
        let mut ed = Editor::new(Shown::marked("one two[p]three four"), Layout::print(40, 25), None, true, 65);
        // In "two", at its second letter: the word's characters, the caret at its end.
        ed.select_word_at(5);
        assert_eq!(ed.selection(), (4, 7));
        assert_eq!(ed.caret, 7);
        // On the space before "two": the spaces are skipped first.
        ed.select_word_at(3);
        assert_eq!(ed.selection(), (4, 7));
        // "three" after the code and its own line break: the break bounds it on the left, the space on the right.
        ed.select_word_at(12);
        assert_eq!(ed.selection(), (11, 16));
        // "four" at the end of the text.
        ed.select_word_at(18);
        assert_eq!(ed.selection(), (17, 21));
    }

    #[test]
    fn ctrl_u_makes_the_character_at_the_caret_its_capital() {
        let mut ed = Editor::new(Shown::marked("ab[p]c"), Layout::print(40, 25), None, true, 65);
        ed.set_caret(1);
        assert!(ed.capitalize_at_caret().is_some());
        assert_eq!(ed.doc.text, "aB[p]\nc");
        // Already capital, or a code, or the end: nothing changes.
        ed.set_caret(1);
        assert!(ed.capitalize_at_caret().is_none());
        ed.set_caret(2);
        assert!(ed.capitalize_at_caret().is_none());
        ed.set_caret(7);
        assert!(ed.capitalize_at_caret().is_none());
    }

    #[test]
    fn rows_include_a_page_break_row() {
        let e = ed("a\nb\nc", 10, 2);
        // Two lines per page: page 1 "a" "b", break, page 2 "c" "", break.
        assert_eq!(e.rows(), 6);
        assert_eq!(e.row(2), Some(Row::Break { page: 0 }));
        assert_eq!(e.row_text(3), "c");
        assert_eq!(e.place(4), (3, 0));
    }

    #[test]
    fn the_coded_view_moves_on_document_places() {
        let mut e = Editor::new(Shown::marked("aaa bbb ccc ddd"), Layout::braille(40, 25), None, true, 10);
        assert_eq!(e.row_text(0), "aaa bbb ");
        e.set_caret(0);
        e.move_caret(Move::Down, false);
        assert_eq!(e.caret, 8);
        e.move_caret(Move::End, false);
        assert_eq!(e.caret, 15);
        assert_eq!(e.pos_at(0, 2), 2);
        // A code shown in its display form: the row's code columns, its characters' sources, and the caret moving
        // over it as one unit.
        let mut e = Editor::new(Shown::marked("ab[es~h1.]cd"), Layout::braille(40, 25), None, true, 42);
        assert_eq!(e.row_text(1), "<h1.>cd");
        assert_eq!(e.row_codes(1), vec![(0, 5)]);
        assert_eq!(e.row_sources(1), vec![Some(2), Some(2), Some(2), Some(2), Some(2), Some(10), Some(11)]);
        e.set_caret(2);
        assert_eq!(e.caret_place(), (1, 0));
        e.move_caret(Move::Right, false);
        assert_eq!(e.caret, 10);
        assert_eq!(e.caret_place(), (1, 5));
        assert_eq!(e.pos_at(1, 3), 2);
    }

    /// In Highlight, Shift with a move starts the selection again from the caret (the editing area does this before
    /// the move): a selection of 0..3 with the caret at 3, then Shift+Right, selects 3..4 only.
    #[test]
    fn highlight_shift_move_starts_again_at_the_caret() {
        let mut e = ed("abcdef", 40, 25);
        e.select(0, 3);
        let caret = e.caret;
        e.select(caret, caret);
        e.move_caret(Move::Right, true);
        assert_eq!(e.selection(), (3, 4));
    }

    /// Formatted pages always have the layout's lines, holding no document text after the text (a page number may
    /// stand there), and the rows are the pages' lines with a page break row after each page.
    #[test]
    fn short_pages_are_padded_to_the_layout_lines() {
        let e = ed("one[pg]two", 10, 4);
        assert_eq!(e.pages.len(), 2);
        let last = e.pages.last().unwrap();
        assert_eq!(last.lines.len(), 4);
        assert!(last.lines[1..].iter().all(|l| l.sources.iter().flatten().next().is_none()));
        assert_eq!(e.rows(), e.pages.len() * (4 + 1));
    }

    #[test]
    fn a_space_and_a_cut_word_keep_the_caret_where_it_was_put() {
        let mut e = ed("one two", 40, 25);
        assert_eq!(e.pos_at(0, 3), 3);
        // "a well-known" on lines of 8 cells: the first ends inside the word.
        e = ed("a well-known", 8, 25);
        assert_eq!(e.row_text(0), "a well--");
        e.set_caret(3);
        e.move_caret(Move::End, false);
        assert_eq!((e.caret, e.caret_place()), (6, (0, 6)));
        e = ed("[es~x]Text", 40, 25);
        e.set_caret(8);
        e.move_caret(Move::Home, false);
        assert_eq!(e.caret, 0);
        // The end of a short row, the blank row between two [<] too.
        e = ed("one two[<][<]three four", 40, 25);
        e.set_caret(6);
        e.move_caret(Move::Down, false);
        assert_eq!(e.caret_place().0, 1);
        e.move_caret(Move::Down, false);
        assert_eq!(e.caret_place(), (2, 6));
        e.move_caret(Move::Up, false);
        e.move_caret(Move::Up, false);
        assert_eq!(e.caret_place(), (0, 6));
    }

    #[test]
    fn left_and_right_pass_over_a_korean_syllable() {
        let mut e = ed("a\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}b", 40, 25);
        e.set_caret(0);
        let mut at = Vec::new();
        for m in [Move::Right, Move::Right, Move::Right, Move::Right, Move::Left, Move::Left, Move::Left, Move::Left] {
            e.move_caret(m, false);
            at.push(e.caret);
        }
        assert_eq!(at, [1, 4, 6, 7, 6, 4, 1, 0]);
    }

    #[test]
    fn left_and_right_pass_over_a_running_head() {
        let mut e = ed("one[tls]Title[tle]two", 40, 25);
        e.set_caret(3);
        e.move_caret(Move::Right, false);
        assert_eq!(e.caret, 18);
        e.move_caret(Move::Left, false);
        assert_eq!(e.caret, 3);
    }
}
