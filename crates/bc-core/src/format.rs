//! The page formatter: a document laid out into pages of lines of cells, from its codes (spec 19).
//!
//! BrailleCraft keeps a document as running text with codes and lays it out page by page when the view,
//! Print or Emboss asks for a page. This formatter reads the document in the editor's form (bc_core::doctext: codes
//! in brackets, [<] shown as a line break) and records, for every cell it places, the character position in that
//! text it came from, so a caret position in the editor can be found on its page, line and column.
//!
//! Rules (spec 19 unless marked):
//! - margins: left (where a line starts after a forced new line), runover (where it starts after a word wrap) and a
//!   right margin counted in from the full width; at first left = runover = the first cell, right margin 0.
//!   [indP:F:J] new line if not at the start of one, left margin at cell P counted from 1 (1 when not given; from the
//!   current margin when F is 1 or 3), runover keeping its offset, lines centred or flush right with J; [inmP:F:J] the
//!   same without a new line; [ptysN] new line, runover = left + N (2 when not given); [ptye] new line, runover = left;
//!   [rmN] right margin.
//! - [<] new line always (a blank line when already at the start of one); [l] new line unless at the start of one;
//!   [p] new paragraph: new line, then (print documents) one blank line, the first line starting at the third cell of
//!   a braille document and the first of a print document, counted from the edge of the page (F0b, from the braille
//!   and print formatting files); [skN] [l] then N blank lines (0 when not given; a negative N to the line -N from
//!   the page end); [svsblN] N blank lines after every line (1 when not given).
//! - Words that do not fit go to the next line at the runover margin. A space at the start of a word (after a space, a
//!   code or a line start) is a cell of it, but not on a runover line; [:] ... [;] is one word with its spaces.
//! - Skipped lines are counted and only laid before the next text or line code, so that [sknL:M] can take them back.
//! - [pg] new page always (two in a row give a blank page); [top] new page once the page is started; [cpN:L] new
//!   page if fewer than N + 1 lines remain, else a new line and L blank lines (braille 1 and 0, print 2 and 1, F0b).
//! - [hdsN:L] ... [hde] centred heading: on a new page if fewer than N + 1 lines remain (braille 1, print 2), else
//!   after L blank lines (braille 0, print 1); each heading line is centred on the whole line, (cells - length) / 2.
//! - [fr;F~X] the next word flush right, [tabP:A:F~X] at cell P justified A, [run] at the runover margin, with a
//!   fill of kind F from the pen; a tab or flush right behind the pen goes to the next line.
//! - The codes of the document's "initial" style act before its first piece.
//! - [es~name] ... [ee~name]: the style's begin and end codes from the document's styles, in place.
//! - Braille page numbers: in the corner the document's page numbering names for even and odd pages, on the first
//!   or last line beside the text, which keeps three cells clear of them; [pgN~X] numbers the next page.
//! - A word that does not fit breaks after its last hyphen that does; one longer than a line starts on the line.
//! - [tls] ... [tle] a running head on the first lines of later pages, [rfs] ... [rfe] a running foot on the last
//!   line (spec 19 7.1, 7.2).
//! - [kps] ... [kpeL:M] a block kept on one page (with L lines after it): a page that fills inside a block that
//!   started on it is laid out again, ending before the block (spec 19 7.4); [hi] and [hlN] level margins (7.3).
//! - [lea] the next word is the print page number: in its corner (with a, b, ... on later braille pages of the same
//!   print page), and a print page change line (dots 3-6, then the number) where it begins in the middle of a page.
//!   Within [svlesN:M:L:P]'s bottom tolerance L of the page end, with the next page's corner at the top, the page is
//!   filled out and the print page begins on the next page; N 1 the British line (centred, after dots 5 and 2-5), M 1
//!   no continuation letters, P where the text after the line starts (spec 19 section 8).
//! - [pntr] and [pnta] roman and arabic page numbers, [svgan~X...] the number sign and digits, [svgrnN~X] the roman
//!   indicator (doubled before a numeral of more than one letter when N is not 0), [pvN~X] the page number without a
//!   new page; a page's number is taken when the page opens (spec 19 section 8).
//! Codes this formatter does not lay out take no room.

use crate::doctext::Shown;
use crate::engine::StyleTable;

pub mod math;
mod table;
pub use table::TableRegion;

/// Where a page number goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Corner {
    #[default]
    None,
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
}

impl Corner {
    /// The value a document file and the Page Numbering dialog use: 0 none, 1 upper left, 2 upper right, 3 lower
    /// left, 4 lower right.
    pub fn from_code(n: u32) -> Corner {
        match n {
            1 => Corner::UpperLeft,
            2 => Corner::UpperRight,
            3 => Corner::LowerLeft,
            4 => Corner::LowerRight,
            _ => Corner::None,
        }
    }

    fn top(self) -> bool {
        matches!(self, Corner::UpperLeft | Corner::UpperRight)
    }

    fn bottom(self) -> bool {
        matches!(self, Corner::LowerLeft | Corner::LowerRight)
    }

    fn right(self) -> bool {
        matches!(self, Corner::UpperRight | Corner::LowerRight)
    }
}

/// The page a document is laid out on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub cells: usize,
    pub lines: usize,
    /// A braille document (paragraphs start at the third cell, page numbers in braille).
    pub braille: bool,
    /// Braille page numbers on even pages and on odd pages.
    pub numbers_even: Corner,
    pub numbers_odd: Corner,
    /// The first page whose number is shown.
    pub first_number_shown: usize,
    /// Print page numbers (from [lea]) on even pages and on odd pages.
    pub print_numbers_even: Corner,
    pub print_numbers_odd: Corner,
    /// The document's hyphenation table (Document, Hyphen Table; spec 36); none breaks words only where the text
    /// marks a break, as the None table does.
    pub hyphen: Option<crate::hyphen::HyphenTable>,
    /// The embosser setup's SeparateGraphics (1 a new page before a picture, 2 after it) and whether the embosser
    /// is driven as an Index, which gives each picture one line more (spec 39 section 5).
    pub separate_graphics: u8,
    pub index_graphics: bool,
    /// The document is embossed in interpoint: a picture's dots leave no room for braille on the other side, so a
    /// picture goes on the front of a sheet only.
    pub interpoint_graphics: bool,
}

impl Layout {
    pub fn braille(cells: usize, lines: usize) -> Layout {
        Layout {
            cells,
            lines,
            braille: true,
            numbers_even: Corner::None,
            numbers_odd: Corner::None,
            first_number_shown: 1,
            print_numbers_even: Corner::None,
            print_numbers_odd: Corner::None,
            hyphen: None,
            separate_graphics: 0,
            index_graphics: false,
            interpoint_graphics: false,
        }
    }

    pub fn print(cells: usize, lines: usize) -> Layout {
        Layout { braille: false, ..Layout::braille(cells, lines) }
    }
}

/// The document place each cell of a line came from, four bytes a cell: the pages of a large document are mostly
/// these, and a place fits in 32 bits (a document under four thousand million characters). A cell the formatter
/// added (indentation, the space between words, page numbers) has no place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources(Vec<u32>);

const NO_SOURCE: u32 = u32::MAX;

fn pack_place(s: Option<usize>) -> u32 {
    s.map_or(NO_SOURCE, |s| s as u32)
}

fn unpack_place(s: u32) -> Option<usize> {
    (s != NO_SOURCE).then_some(s as usize)
}

impl Sources {
    /// `n` cells with no place.
    pub fn none(n: usize) -> Sources {
        Sources(vec![NO_SOURCE; n])
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    /// The place of cell `i`: None past the line's end or for a cell with no place.
    pub fn get(&self, i: usize) -> Option<usize> {
        self.0.get(i).copied().and_then(unpack_place)
    }

    pub fn set(&mut self, i: usize, s: Option<usize>) {
        self.0[i] = pack_place(s);
    }

    pub fn push(&mut self, s: Option<usize>) {
        self.0.push(pack_place(s));
    }

    pub fn pop(&mut self) -> Option<Option<usize>> {
        self.0.pop().map(unpack_place)
    }

    /// `n` cells, the ones added with no place.
    pub fn resize(&mut self, n: usize) {
        self.0.resize(n, NO_SOURCE);
    }

    /// The place of each cell in order.
    pub fn iter(&self) -> impl Iterator<Item = Option<usize>> + '_ {
        self.0.iter().map(|&s| unpack_place(s))
    }

    /// Whether any cell has a place.
    pub fn any(&self) -> bool {
        self.0.iter().any(|&s| s != NO_SOURCE)
    }

    /// The first place on the line.
    pub fn first(&self) -> Option<usize> {
        self.iter().flatten().next()
    }

    /// Every place moved by `map`; None when one has nowhere to go.
    pub fn map_places(&mut self, map: &impl Fn(usize) -> Option<usize>) -> Option<()> {
        for s in &mut self.0 {
            if *s != NO_SOURCE {
                *s = pack_place(Some(map(*s as usize)?));
            }
        }
        Some(())
    }
}

impl Extend<Option<usize>> for Sources {
    fn extend<I: IntoIterator<Item = Option<usize>>>(&mut self, iter: I) {
        self.0.extend(iter.into_iter().map(pack_place));
    }
}

impl FromIterator<Option<usize>> for Sources {
    fn from_iter<I: IntoIterator<Item = Option<usize>>>(iter: I) -> Sources {
        Sources(iter.into_iter().map(pack_place).collect())
    }
}

/// Document positions that have no cell (a space, a line break, a code, the end of the document), each with the
/// column (0-based) where the formatter's pen stood when it came to it, eight bytes a mark.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks(Vec<(u32, u32)>);

impl Marks {
    pub fn push(&mut self, mark: (usize, usize)) {
        self.0.push((mark.0 as u32, mark.1 as u32));
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    /// Each mark as (position, column).
    pub fn iter(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.0.iter().map(|&(p, c)| (p as usize, c as usize))
    }

    /// Every position moved by `map`; None when one has nowhere to go.
    pub fn map_places(&mut self, map: &impl Fn(usize) -> Option<usize>) -> Option<()> {
        for m in &mut self.0 {
            m.0 = map(m.0 as usize)? as u32;
        }
        Some(())
    }
}

impl Extend<(usize, usize)> for Marks {
    fn extend<I: IntoIterator<Item = (usize, usize)>>(&mut self, iter: I) {
        self.0.extend(iter.into_iter().map(|(p, c)| (p as u32, c as u32)));
    }
}

impl FromIterator<(usize, usize)> for Marks {
    fn from_iter<I: IntoIterator<Item = (usize, usize)>>(iter: I) -> Marks {
        Marks(iter.into_iter().map(|(p, c)| (p as u32, c as u32)).collect())
    }
}

/// One line of a page: its cells, and for each cell the character position in the document it came from (none for
/// cells the formatter added: indentation, the space between words, page numbers).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub sources: Sources,
    /// Document positions that have no cell, each with the column where the formatter's pen stood when it came to
    /// it: the same is recorded for a position the formatter is asked about (spec 27 5b), so a caret
    /// can stand after the last letter of a line on a space the line does not show, or on an empty last line.
    pub marks: Marks,
    /// A picture's line (spec 39 section 5): the place of its [gd~] code and the picture. The line has no cells.
    pub graphic: Option<(usize, crate::picture::Shared)>,
}

/// One laid-out page: all its lines (blank ones included, up to the lines per page) and the document position its
/// text starts at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub lines: Vec<Line>,
    pub start: usize,
    /// The print page numbers ([lea]) met on this page, as laid out, with the document place of each (Edit, Goto by
    /// reference page).
    pub print_labels: Vec<(String, usize)>,
    /// The page's own number (its counter and prefix letter), as File Print and File Emboss match typed page
    /// numbers against it ([pntr] makes it roman).
    pub number: crate::range::PageNumber,
    /// The tables that start on this page (spec 35 section 7): the editor's table regions.
    pub tables: Vec<TableRegion>,
    /// The reference points ([rps] ... [rpe]) that end on this page (spec 19 section 10.6), for a table of contents.
    pub references: Vec<ReferencePoint>,
}

/// A deferred note or a placement mark (spec 19 section 10.9): its collection (lower case), its kind (0 a note, 1 a
/// recurring note, 2 a [kdtxp] placement, 3 a placement at [lea]), the piece it starts at and, for a note, the piece
/// after its [kdtxe].
#[derive(Debug, Clone, PartialEq, Eq)]
struct Note {
    name: String,
    kind: u8,
    start: usize,
    end: usize,
}

/// What follows a [wb-cb] word (spec 36 section 15): whether a space ended it, the mode at its end, and the items after
/// it (words with their cells and modes, then the code that ends the run).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CbAhead {
    ended_space: bool,
    end_mode: u8,
    items: Vec<CbItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CbItem {
    word: bool,
    start_mode: u8,
    end_mode: u8,
    ended_space: bool,
    cells: Vec<(char, Option<usize>)>,
}

/// The [wb-cb] look-ahead (spec 36 section 15.6): what to do with word `w` (0 the word being
/// laid out, k the item k - 1 after it) at pen `pen` in `room`, with `next_room` the room of a following line and `c`
/// the continuation string's length. 1 lay it whole, 2 lay it whole then a space and the continuation string, 3 and 5
/// end the line first, 4 split it (the first part's length beside).
#[allow(clippy::too_many_arguments)]
fn cb_look(
    cur: &CbItem,
    items: &[CbItem],
    w: usize,
    room: i64,
    pen: i64,
    next_room: i64,
    c: i64,
    memo: &mut std::collections::HashMap<(usize, i64, i64), (u8, i64)>,
) -> (u8, i64) {
    if let Some(&r) = memo.get(&(w, room, pen)) {
        return r;
    }
    let n = cur.cells.len() as i64;
    let sp = i64::from(pen > 0);
    let avail = room - pen - sp;
    let r = 'r: {
        if n <= avail && (!cur.ended_space || cur.end_mode != 2) {
            break 'r (1, 0);
        }
        let next = items.get(w);
        let next_cb = next.is_some_and(|x| x.word && x.start_mode == 2);
        if n <= avail {
            let Some(nx) = next.filter(|_| next_cb) else { break 'r (1, 0) };
            if n + nx.cells.len() as i64 + 2 + c <= avail {
                break 'r (1, 0);
            }
            if matches!(cb_look(nx, items, w + 1, room, pen + sp + n, next_room, c, memo).0, 1 | 2 | 4) {
                break 'r (1, 0);
            }
        }
        if n + 1 + c <= avail && cur.ended_space && cur.end_mode == 2 && next_cb {
            let nx = &items[w];
            if matches!(cb_look(nx, items, w + 1, room, pen + sp + n + 1 + c, next_room, c, memo).0, 3 | 5) {
                break 'r (2, 0);
            }
        }
        if pen > 0 {
            let r = cb_look(cur, items, w, next_room, 0, next_room, c, memo);
            if matches!(r.0, 1 | 2) {
                break 'r (3, r.1);
            }
        }
        let b = crate::hyphen::cb_split(&cur.cells, (avail - c).max(0) as usize);
        if b > 0 && n - b + 1 + c <= next_room {
            break 'r (4, b);
        }
        if pen == 0 {
            break 'r (4, if b < 0 { -b } else if b == 0 { avail - c } else { b });
        }
        (5, crate::hyphen::cb_split(&cur.cells, (next_room - c).max(0) as usize).abs())
    };
    memo.insert((w, room, pen), r);
    r
}

/// The word-break mode a [wb...] code sets (spec 36 section 3): [wb-no] 1, [wb-cb] 2 (1 on a line narrower than
/// five cells), [wb] 0.
fn wb_mode(code: &str, cells: usize) -> Option<u8> {
    match code {
        "wb-no" => Some(1),
        "wb-cb" => Some(if cells < 5 { 1 } else { 2 }),
        c if c.starts_with("wb") => Some(0),
        _ => None,
    }
}

/// What follows a [wb-cb] word ended at piece `at` (spec 36 section 15): the run of items after it, each read as the
/// item reader reads it (a space ends a word, a word-break code changes the mode, another code
/// ends the word or is an item of its own), up to the first item that is not a [wb-cb] word.
fn cb_scan(pieces: &Pieces, at: usize, mode: u8, cells_per_line: usize) -> CbAhead {
    let ended_space = matches!(pieces.get(at), Piece::Space);
    let mut i = if ended_space { at + 1 } else { at };
    let mut running = mode;
    let mut items = Vec::new();
    while items.len() < 16 && i < pieces.len() {
        let mut item = CbItem { word: true, start_mode: running, ..Default::default() };
        while i < pieces.len() {
            match pieces.get(i) {
                Piece::Space if item.cells.is_empty() => {}
                Piece::Space => {
                    item.ended_space = true;
                    i += 1;
                    break;
                }
                Piece::Char(ch, place) => item.cells.push((if ch == '\u{a0}' { ' ' } else { ch }, Some(place))),
                Piece::Mark(_) | Piece::Break => {}
                Piece::Code(code) => {
                    if let Some(m) = wb_mode(&code, cells_per_line) {
                        if item.cells.is_empty() {
                            item.start_mode = m;
                        }
                        running = m;
                    } else if ends_word(&code) {
                        if item.cells.is_empty() {
                            item.word = false;
                        }
                        break;
                    }
                }
            }
            i += 1;
        }
        item.end_mode = running;
        let go_on = item.word && item.start_mode == 2 && !item.cells.is_empty();
        items.push(item);
        if !go_on {
            break;
        }
    }
    CbAhead { ended_space, end_mode: mode, items }
}

/// A reference point ([rpsN] ... [rpe]): the document places of its two codes, N, and the braille page number and
/// print page number of its first word and of its last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReferencePoint {
    pub start: usize,
    pub end: usize,
    pub value: i64,
    pub first_page: String,
    pub first_print: String,
    pub last_page: String,
    pub last_print: String,
}

/// The table holding document place `pos` among the laid-out pages, when the place is after the table's first
/// cell starts (the standard "in the table" test for the status line and Style Level).
pub fn table_at(pages: &[Page], pos: usize) -> Option<&TableRegion> {
    pages.iter().flat_map(|p| p.tables.iter()).find(|t| t.holds(pos) && t.first_cell_start().is_some_and(|s| pos >= s))
}

/// Whether a table's start code comes before document place `pos` with no end code after it that is passed by then: a
/// quick look before a document is laid out for `table_at`.
pub fn table_codes_around(doc: &Shown, pos: usize) -> bool {
    let mut inside = false;
    for (name, span) in doc.code_names().iter().zip(&doc.codes).take_while(|(_, span)| span.0 < pos) {
        if name.starts_with("htbs") {
            inside = true;
        } else if name.starts_with("htbe") && span.1 <= pos {
            inside = false;
        }
    }
    inside
}

/// The table regions of a document from its codes alone (no layout): what Table Properties and the cell moves
/// read when the pages are not at hand.
pub fn table_regions(doc: &Shown) -> Vec<TableRegion> {
    table::regions(pieces(doc, None, Pieces::default(), false).iter(), false)
}

/// The font attribute of each character position of the document (bit 1 bold, 2 italic, 4 underline): set by
/// [fts~b], [fts~i] and [fts~u] and cleared by the [fte~] with the same letter, small or capital; any other changes
/// nothing (spec 19 section 9.4). File Print draws each run of one attribute in that style.
pub fn text_attributes(doc: &Shown) -> Vec<u8> {
    let chars: Vec<char> = doc.text.chars().collect();
    let mut out = vec![0u8; chars.len()];
    let mut attr = 0u8;
    let mut spans = doc.codes.iter().peekable();
    let mut i = 0;
    while i < chars.len() {
        if let Some(&&(start, end)) = spans.peek().filter(|s| s.0 == i) {
            spans.next();
            let end = end.min(chars.len());
            let code: String = chars[(start + 1).min(end)..end.saturating_sub(1).max(start + 1).min(end)].iter().collect();
            let bit = |rest: &str| match rest.chars().next() {
                Some('b' | 'B') => 1,
                Some('i' | 'I') => 2,
                Some('u' | 'U') => 4,
                _ => 0,
            };
            match code.split_once('~') {
                Some((name, font)) if name.eq_ignore_ascii_case("fts") => attr |= bit(font),
                Some((name, font)) if name.eq_ignore_ascii_case("fte") => attr &= !bit(font),
                _ => {}
            }
            for a in &mut out[start..end] {
                *a = attr;
            }
            i = end;
            continue;
        }
        out[i] = attr;
        i += 1;
    }
    out
}

/// Whether two pages carry the same page number (number, letter and kind): File Print and File Emboss then offer no
/// page-number range.
pub fn numbers_repeat(pages: &[Page]) -> bool {
    pages.iter().enumerate().any(|(k, p)| pages[..k].iter().any(|q| q.number == p.number))
}

/// A piece of the document: a character with its position (in characters), a space, or a code.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Char(char, usize),
    Space,
    Code(String),
    /// A document position that gets no cell: where the formatter's pen stands there is recorded (Line::marks).
    Mark(usize),
    /// The character U+001D: a hyphenation break may follow the cell before it.
    Break,
}

/// The pieces of a document, packed eight bytes each: a large document has a piece per character, and a layout
/// keeps its pieces for the next edit (reformat), so a piece as an enum of thirty-two bytes would be the largest
/// thing a document holds. The top three bits are the kind; a character piece holds the character and its place,
/// a mark its place, a code the index of its text in the list of code texts.
#[derive(Debug, Clone, Default)]
pub struct Pieces {
    packed: Vec<u64>,
    codes: Vec<String>,
    code_index: std::collections::HashMap<String, u32>,
    /// The furthest piece `get` gave (Checkpoint::read).
    furthest: std::cell::Cell<usize>,
}

const KIND_CHAR: u64 = 0;
const KIND_SPACE: u64 = 1;
const KIND_CODE: u64 = 2;
const KIND_MARK: u64 = 3;
const KIND_BREAK: u64 = 4;
const PLACE_BITS: u64 = 0xffff_ffff;

impl Pieces {
    fn pack(&mut self, p: Piece) -> u64 {
        match p {
            Piece::Char(c, at) => (KIND_CHAR << 61) | (u64::from(c as u32) << 32) | (at as u64 & PLACE_BITS),
            Piece::Space => KIND_SPACE << 61,
            Piece::Code(code) => {
                let k = match self.code_index.get(&code) {
                    Some(&k) => k,
                    None => {
                        let k = self.codes.len() as u32;
                        self.codes.push(code.clone());
                        self.code_index.insert(code, k);
                        k
                    }
                };
                (KIND_CODE << 61) | u64::from(k)
            }
            Piece::Mark(at) => (KIND_MARK << 61) | (at as u64 & PLACE_BITS),
            Piece::Break => KIND_BREAK << 61,
        }
    }

    fn push(&mut self, p: Piece) {
        let v = self.pack(p);
        self.packed.push(v);
    }

    fn pop(&mut self) {
        self.packed.pop();
    }

    /// Piece `i`, as an enum.
    fn get(&self, i: usize) -> Piece {
        self.furthest.set(self.furthest.get().max(i));
        let v = self.packed[i];
        match v >> 61 {
            KIND_CHAR => Piece::Char(char::from_u32(((v >> 32) & 0x1f_ffff) as u32).unwrap_or('\u{fffd}'), (v & PLACE_BITS) as usize),
            KIND_SPACE => Piece::Space,
            KIND_CODE => Piece::Code(self.codes[(v & PLACE_BITS) as usize].clone()),
            KIND_MARK => Piece::Mark((v & PLACE_BITS) as usize),
            _ => Piece::Break,
        }
    }

    /// The place of piece `i` when it has one (a character or a mark).
    fn place(&self, i: usize) -> Option<usize> {
        let v = self.packed[i];
        matches!(v >> 61, KIND_CHAR | KIND_MARK).then(|| (v & PLACE_BITS) as usize)
    }

    pub fn len(&self) -> usize {
        self.packed.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packed.is_empty()
    }

    fn iter(&self) -> impl Iterator<Item = Piece> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }

    /// Moves the places of the pieces from `from` on by `delta`.
    fn shift_places(&mut self, from: usize, delta: isize) {
        for v in &mut self.packed[from..] {
            if matches!(*v >> 61, KIND_CHAR | KIND_MARK) {
                let at = ((*v & PLACE_BITS) as isize + delta) as u64;
                *v = (*v & !PLACE_BITS) | (at & PLACE_BITS);
            }
        }
    }

    /// The pieces in `range` replaced by `other`'s.
    fn splice(&mut self, range: std::ops::Range<usize>, other: &Pieces) {
        let packed: Vec<u64> = other.iter().map(|p| self.pack(p)).collect();
        self.packed.splice(range, packed);
    }
}

impl PartialEq for Pieces {
    fn eq(&self, other: &Pieces) -> bool {
        self.len() == other.len() && self.iter().zip(other.iter()).all(|(a, b)| a == b)
    }
}

impl Eq for Pieces {}

/// The document in pieces: its codes (the ranges the document marks as codes; a bracket elsewhere is text), with
/// style codes as their begin or end codes; the editor's line breaks become [<] codes, or nothing after [p] and [l].
/// The text is read once, character by character; no vector of its characters is made. The pieces go after
/// those in `out`; `in_table` says that the text starts inside a table.
fn pieces(doc: &Shown, styles: Option<&StyleTable>, mut out: Pieces, mut in_table: bool) -> Pieces {
    let total = doc.text.chars().count();
    let mut spans = doc.codes.iter().peekable();
    let mut chars = doc.text.chars().enumerate().peekable();
    let mut after_break_code = false;
    // Inside a table ([htbs] to [htbe]) places are found through the table's cells (spec 27 5b), and the table's
    // regions are read from the marks after its codes.
    // The code that stands just before the next one, and the one just before the last paragraph style's begin code:
    // [skn~X] in a style asks for the style before it.
    let mut before: Option<String> = None;
    let mut prior: Option<String> = None;
    while let Some(&(i, c)) = chars.peek() {
        if let Some(&&(start, end)) = spans.peek().filter(|s| s.0 == i) {
            spans.next();
            // The code's text: the characters between its brackets.
            let mut code = String::new();
            while let Some(&(k, ch)) = chars.peek() {
                if k >= end {
                    break;
                }
                chars.next();
                if k > start && k + 1 < end {
                    code.push(ch);
                }
            }
            after_break_code = crate::doctext::breaks_line(&code);
            // A code under another of its names in the code list is the same code (spec 19 section 10).
            let code = canonical_code(&code);
            // A code's place is where the pen stands before the code does its work: the asked-for place is recorded
            // before the code switch (spec 19 section 9). Table codes keep theirs after them.
            let table_code = in_table || code.starts_with("htbs");
            in_table = table_edge(&code).unwrap_or(in_table);
            if !table_code {
                out.push(Piece::Mark(start));
            }
            if code.starts_with("es~") && code.ends_with('.') {
                prior = before.take();
            }
            expand(&code, styles, &mut out, 0, start, prior.as_deref());
            before = Some(code);
            if table_code {
                out.push(Piece::Mark(start));
            }
            continue;
        }
        chars.next();
        // The line end the editor shows after a code that breaks the line is not in the document, and no caret stands
        // before it: it has no place.
        if c == '\n' && after_break_code {
            after_break_code = false;
            continue;
        }
        before = None;
        if c == '\n' || c == ' ' {
            out.push(Piece::Mark(i));
        }
        match c {
            '\n' => out.push(Piece::Code("<".to_string())),
            ' ' => {
                out.push(Piece::Space);
                after_break_code = false;
            }
            '\u{1d}' => out.push(Piece::Break),
            c => {
                out.push(Piece::Char(c, i));
                after_break_code = false;
            }
        }
    }
    out.push(Piece::Mark(total));
    out
}

/// Whether a code starts a table (true) or ends one (false).
fn table_edge(code: &str) -> Option<bool> {
    match &code[..name_end(code)] {
        "htbs" => Some(true),
        "htbe" => Some(false),
        _ => None,
    }
}

/// The pieces that stand before a document's own: the codes of its "initial" style.
fn initial(styles: Option<&StyleTable>) -> Pieces {
    let mut out = Pieces::default();
    if let Some(table) = styles.filter(|t| t.lookup(b"initial", 0).is_some()) {
        expand("es~initial", Some(table), &mut out, 0, 0, None);
    }
    out
}

/// The fragments of style names [skn~X] looks for in the style before the one it stands in, by X (skndefs.txt).
const SKIP_CONTEXTS: [(&str, &[&str]); 5] = [
    ("bana.between.h2.and.h3", &["h2"]),
    ("bana.after.h2", &["h2"]),
    ("bana.after.box.top", &["boxtop", "boxbegin"]),
    ("bana.after.directions", &["directions"]),
    ("bana.before.directions", &["h2", "h3"]),
];

/// Whether a [skn~X] of a style acts after the code `prior`: only when that is the begin or end code of a paragraph
/// style (its name ends in ".") with one of the fragments of context X in its name.
fn skip_context(context: &str, prior: Option<&str>) -> bool {
    let name = prior.and_then(|c| c.strip_prefix("es~").or_else(|| c.strip_prefix("ee~"))).filter(|n| n.ends_with('.'));
    let fragments = SKIP_CONTEXTS.iter().find(|c| c.0.eq_ignore_ascii_case(context)).map_or(&[][..], |c| c.1);
    name.is_some_and(|n| fragments.iter().any(|f| n.contains(f)))
}

/// A code as pieces: a style code becomes its begin or end codes (themselves codes in brackets); the text of a [q~X]
/// code is cells of the word it is in, and that of a [d~X] code cells that end the word (the word
/// reader takes both into the word); anything else stays a code. `depth` stops a style that names itself; `pos` is
/// the code's place in the document, which its cells come from; `prior` the code before the paragraph style.
fn expand(code: &str, styles: Option<&StyleTable>, out: &mut Pieces, depth: usize, pos: usize, prior: Option<&str>) {
    if let Some(text) = code.strip_prefix("q~").or_else(|| code.strip_prefix("d~")) {
        for c in text.chars() {
            out.push(Piece::Char(c, pos));
        }
        if code.starts_with('d') {
            out.push(Piece::Space);
        }
        return;
    }
    let style = code.strip_prefix("es~").map(|n| (n, 0)).or_else(|| code.strip_prefix("ee~").map(|n| (n, 1)));
    if let (Some((name, which)), Some(table), true) = (style, styles, depth < 4) {
        // A style the document does not have named TOC:marker. (the codes around a generated table of contents) is
        // looked up as "contents." (spec B14.5).
        let codes = table.lookup(name.as_bytes(), which).or_else(|| (name == crate::toc::MARKER).then(|| table.lookup(b"contents.", which)).flatten());
        let codes: String = codes.unwrap_or_default().iter().map(|&b| b as char).collect();
        for inner in codes_in(&codes) {
            let inner = canonical_code(&inner);
            if inner.starts_with("skn") {
                if let Some(context) = Code::read(&inner).text {
                    if !skip_context(&context, prior) {
                        continue;
                    }
                }
            }
            expand(&inner, styles, out, depth + 1, pos, prior);
        }
        return;
    }
    out.push(Piece::Code(code.to_string()));
}

/// The codes in the text of a style (each from its start character U+001C to its end U+001F; a bracket inside one is
/// its text).
fn codes_in(text: &str) -> Vec<String> {
    text.split('\u{1c}').skip(1).filter_map(|c| c.split_once('\u{1f}').map(|(code, _)| code.to_string())).collect()
}

/// The names the code list (dolcn.xml) gives a code beside the one this formatter reads, each with that one: the
/// French and Spanish names and the degree sign for [#] (spec 19 section 10).
const CODE_ALIASES: [(&str, &str); 37] = [
    ("pl", "sl"), ("\u{b0}", "#"), ("cd", "fr"), ("rd", "fr"), ("aln", "ind"), ("rtb", "ctb"), ("cbc", "hds"),
    ("ttc", "hds"), ("cbp", "hde"), ("ttt", "hde"), ("htc", "tls"), ("tlc", "tls"), ("htt", "tle"), ("tlp", "tle"),
    ("etb", "stb"), ("ftb", "stb"), ("psac", "ptys"), ("psc", "ptys"), ("psap", "ptye"), ("pst", "ptye"), ("po", "lea"),
    ("md", "rm"), ("fc", "sd"), ("ld", "sd"), ("siimp", "ifprt"), ("sibrl", "ifbrl"), ("mf", "wb"), ("vp", "wb"),
    ("mf-no", "wb-no"), ("vp-no", "wb-no"), ("mf-cb", "wb-cb"), ("vp-cb", "wb-cb"), ("rnc", "kps"), ("rnp", "kpe"),
    ("rnt", "kpe"), ("cu", "pi"), ("im", "pi"),
];

/// Where a code's name ends: at a digit (or the "-" before it), ':', ';', '~' or '='.
fn name_end(code: &str) -> usize {
    let end = code.find(|c: char| c.is_ascii_digit() || matches!(c, ':' | ';' | '~' | '=')).unwrap_or(code.len());
    let number = code[end..].starts_with(|c: char| c.is_ascii_digit());
    if number && code[..end].ends_with('-') {
        end - 1
    } else {
        end
    }
}

/// A code with its name in the form this formatter reads: in small letters, and replaced when it is another name of
/// the same code.
fn canonical_code(code: &str) -> String {
    let (name, rest) = code.split_at(name_end(code));
    let name = name.to_lowercase();
    let name = CODE_ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name.as_str(), |(_, real)| real);
    format!("{name}{rest}")
}

/// One parameter of a code: a number or a letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Param {
    Number(i64),
    Letter(char),
}

/// A code read as the reference reads it: its name, its parameters (none where one is left out) and the text after "~".
/// Numbers and letters are parameters of their own, so "-1c" is -1 and c; ":" starts the next one, and a ";" stands
/// between the name and the first; any other character begins the text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Code {
    name: String,
    params: Vec<Option<Param>>,
    text: Option<String>,
}

impl Code {
    /// The most parameters a code has.
    const MOST: usize = 14;

    fn read(code: &str) -> Code {
        let end = name_end(code);
        let (name, rest) = (code[..end].to_string(), &code[end..]);
        let mut sign = 1;
        let mut params: Vec<Option<Param>> = vec![None];
        let mut text = None;
        let mut after_letter = false;
        let next = |params: &mut Vec<Option<Param>>| {
            if params.len() < Code::MOST {
                params.push(None);
            }
        };
        for (i, c) in rest.char_indices() {
            match c {
                '0'..='9' => {
                    if std::mem::take(&mut after_letter) {
                        next(&mut params);
                        sign = 1;
                    }
                    let last = params.last_mut().expect("a parameter");
                    let before = if let Some(Param::Number(n)) = *last { n } else { 0 };
                    let digit = i64::from(c as u32 - '0' as u32) * sign;
                    *last = Some(Param::Number(before.saturating_mul(10).saturating_add(digit).clamp(-0x3333_3333, 0x3333_3333)));
                }
                '-' => {
                    if std::mem::take(&mut after_letter) {
                        next(&mut params);
                    }
                    sign = -1;
                }
                // The first one ends the name.
                ':' | ';' if i == 0 => {}
                ':' => {
                    next(&mut params);
                    sign = 1;
                    after_letter = false;
                }
                c if c.is_ascii_alphabetic() => {
                    if params.last().is_some_and(|p| p.is_some()) {
                        next(&mut params);
                    }
                    *params.last_mut().expect("a parameter") = Some(Param::Letter(c.to_ascii_lowercase()));
                    after_letter = true;
                }
                c => {
                    text = Some(rest[if matches!(c, '~' | '=') { i + 1 } else { i }..].to_string());
                    break;
                }
            }
        }
        Code { name, params, text }
    }

    /// Parameter `k` (from 0) when it is given and a number.
    fn number(&self, k: usize) -> Option<i64> {
        match self.params.get(k) {
            Some(Some(Param::Number(n))) => Some(*n),
            _ => None,
        }
    }

    /// Parameter `k` when it is given and a letter, in capitals.
    fn letter(&self, k: usize) -> Option<char> {
        match self.params.get(k) {
            Some(Some(Param::Letter(c))) => Some(c.to_ascii_uppercase()),
            _ => None,
        }
    }

    /// Whether no parameter is given.
    fn bare(&self) -> bool {
        self.params.iter().all(Option::is_none)
    }

    /// The first character of the text.
    fn first_char(&self) -> Option<char> {
        self.text.as_ref().and_then(|t| t.chars().next())
    }
}

/// Which fold of `n` (from `k`) line `y` of `l` lines is, for folds of `w` lines with the positions given in `at`
/// (spec 19 section 10.7): one fold in the middle of an odd number of lines, halving, when n is odd, w is 1, l is odd
/// and no position is given; else spread evenly, the remainder going to the last folds (`last`) or the first.
fn fold_index(n: i64, l: i64, y: i64, k: i64, last: bool, w: i64, at: &[i64; 9]) -> Option<usize> {
    if n > 1 && w == 1 && at[0] == 0 && (n + 1) % 2 == 0 && (l + 1) % 2 == 0 {
        if y == (l + 1) / 2 - 1 {
            return Some(((n + 1) / 2 + k) as usize);
        }
        let half = l / 2;
        let (mut y, mut k, mut last) = (y, k, last);
        if half < y {
            y -= half + 1;
            k += 1 + n / 2;
            last = !last;
        }
        return fold_index(n / 2, half, y, k, last, w, at);
    }
    let r = (n + 1) - (l + w) % (n + 1);
    let mut pos = -((w + 2) / 2);
    for c in 0..n {
        if let Some(&p) = at.get((k + c) as usize).filter(|&&p| p != 0) {
            pos = p - 1;
        }
        pos += (l + w) / (n + 1);
        if (last && c >= r) || (!last && c < (n + 1) - r) {
            pos += 1;
        }
        if y == pos {
            return Some((k + c) as usize);
        }
    }
    None
}

/// The length of the word after a [>] or [fr] that is the next item from piece `at` (the piece ending a word): none
/// when the next item is a word, or another code, or no word follows the code (spec 36 section 13).
fn right_word_after(pieces: &Pieces, at: usize) -> Option<usize> {
    let mut i = at;
    while i < pieces.len() && matches!(pieces.get(i), Piece::Space | Piece::Mark(_)) {
        i += 1;
    }
    if i >= pieces.len() || !matches!(pieces.get(i), Piece::Code(c) if matches!(&c[..name_end(&c)], ">" | "fr")) {
        return None;
    }
    i += 1;
    while i < pieces.len() && matches!(pieces.get(i), Piece::Space | Piece::Mark(_)) {
        i += 1;
    }
    let mut len = 0;
    while i < pieces.len() {
        match pieces.get(i) {
            Piece::Char(..) => len += 1,
            Piece::Break | Piece::Mark(_) => {}
            _ => break,
        }
        i += 1;
    }
    (len > 0).then_some(len)
}

/// The piece after the first [kdtxe] from piece `from` (the end of the document when none): the end of a deferred
/// note (spec 19 section 10.9; no nesting is counted).
fn note_end(pieces: &Pieces, from: usize) -> usize {
    for i in from..pieces.len() {
        if let Piece::Code(c) = pieces.get(i) {
            if c == "kdtxe" {
                return i + 1;
            }
        }
    }
    pieces.len()
}

/// The levels of a major formatting context from piece `from`: 1, or the largest [hlN] (N 1 to 256) before the next
/// [mfce] or the end (spec 19 section 10.8).
fn mfc_levels(pieces: &Pieces, from: usize) -> i64 {
    let mut levels = 1;
    for i in from..pieces.len() {
        if let Piece::Code(c) = pieces.get(i) {
            let code = Code::read(&c);
            if code.name == "mfce" {
                break;
            }
            if code.name == "hl" {
                levels = levels.max(code.number(0).unwrap_or(1).clamp(1, 256));
            }
        }
    }
    levels
}

/// The line fill styles that ship (linefill.xml, spec 19 section 10.10): name (empty for the default),
/// fill cell (a braille pattern is written as the encoding's ASCII cell) and its left, centre and right fields (all three
/// when the style lists none).
const LINE_FILLS: [(&str, char, [bool; 3]); 3] = [
    ("", '=', [true, true, true]),
    ("banaboxtop", '\u{2836}', [true, false, false]),
    ("banaboxbottom", '\u{281b}', [false, false, true]),
];

/// A roman numeral, lower case (the braille and print tables both show it in small letters
/// here, as the digits are); "?" outside 1 to 3999 (spec 19 section 8.1).
pub(crate) fn roman_numeral(n: usize) -> String {
    if !(1..=3999).contains(&n) {
        return "?".into();
    }
    const PARTS: [(usize, &str); 13] = [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"),
        (9, "ix"), (5, "v"), (4, "iv"), (1, "i"),
    ];
    let mut n = n;
    let mut s = String::new();
    for (value, letters) in PARTS {
        while n >= value {
            s.push_str(letters);
            n -= value;
        }
    }
    s
}

/// How a word given a place meets what is on the line already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Put {
    /// On the next line when its column is not after the pen and the minimum spacing ([svmts]).
    Normal,
    /// At its column whatever is there ([taa], [run]).
    Over,
    /// The minimum spacing after the pen when its column is behind that and the word still fits ([tas]).
    Spaced,
    /// [pm]: at its column when the word fits there, else on the next line at this one.
    Magazine(i64),
}

/// Where the next word goes (a tab, flush right, [run], a paragraph): column `col` (1-based), justified 'L' (starting
/// there), 'R' (ending there), 'C' (centred on it) or 'D' (its decimal point on it); the cells from the pen to it are
/// blank (fill kind ' '), all `fill`, `fill` with a blank at each end ('P') or the two lead cells before the word ('R').
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    col: i64,
    just: char,
    kind: char,
    fill: char,
    put: Put,
}

impl Place {
    fn at(col: i64, just: char) -> Place {
        Place { col, just, kind: ' ', fill: ' ', put: Put::Normal }
    }

    fn at_stop(stop: &Stop) -> Place {
        Place { kind: stop.kind, fill: stop.fill, ..Place::at(stop.col, stop.just) }
    }
}

/// What is done with a line when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Left,
    /// Moved to the right edge, or centred ([hds], and [ind] and [inm] with J).
    Right,
    Centre,
    /// Kept as a running head line ([tls]) or the running foot ([rfs]), not put on the page.
    Head,
    Foot,
}

/// Text a pair of codes takes to itself: a centred heading, a running head or a running foot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Capture {
    None,
    Heading,
    Head,
    Foot,
}

/// What stands on the line above the pen's: what [sc] asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Above {
    Blank,
    Text,
    /// A print page change line.
    Leaf,
    /// The running head.
    Head,
}

/// A tab stop (spec 19 section 9): its cell (from 1), justification, fill kind and fill character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stop {
    col: i64,
    just: char,
    kind: char,
    fill: char,
}

impl Stop {
    /// The formatter's stops at the start: 1 to 8 at cells 3, 5 ... 17 justified left, 9 at cell 160 justified right,
    /// none with a fill (the state initialiser).
    fn defaults() -> [Stop; 9] {
        std::array::from_fn(|k| {
            if k < 8 {
                Stop { col: k as i64 * 2 + 3, just: 'L', kind: ' ', fill: ' ' }
            } else {
                Stop { col: 160, just: 'R', kind: ' ', fill: ' ' }
            }
        })
    }
}

/// The side room a running head or foot keeps ([svrhsM:N:J], [svrfsM:N:J]): M cells at the left, N at the right, and
/// where the line goes: 'l' after M, 'r' ending N before the end, else centred on the whole line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Side {
    left: usize,
    right: usize,
    align: char,
}

impl Default for Side {
    fn default() -> Side {
        Side { left: 8, right: 8, align: 'c' }
    }
}

impl Side {
    /// From a code's parameters M:N:J on lines of `cells` cells: M 8 and N = M when not given; centred, only the
    /// total counts.
    fn read(code: &Code, cells: usize) -> Side {
        let number = |k: usize| code.number(k).map(|n| n.max(0) as usize);
        let m = number(0).unwrap_or(8);
        let n = number(1).unwrap_or(m);
        let align = code.letter(2).map_or('c', |c| c.to_ascii_lowercase());
        let most = cells.saturating_sub(1);
        match align {
            'l' | 'r' => {
                let left = m.min(cells / 2);
                Side { left, right: n.min(cells.saturating_sub(left + 1)), align }
            }
            _ => {
                let left = ((m + n) / 2).min(most);
                Side { left, right: ((left + 1 + n) / 2).min(most), align: 'c' }
            }
        }
    }

    /// Where a line of `len` cells starts.
    fn start(self, len: usize, cells: usize) -> usize {
        match self.align {
            'l' => self.left,
            'r' => cells.saturating_sub(self.right + len),
            _ => cells.saturating_sub(len) / 2,
        }
    }
}

/// A head or foot line of `text` placed on a line of `cells` cells by `side`.
fn side_line(text: &str, side: Side, cells: usize) -> Line {
    let pad = side.start(text.chars().count(), cells);
    let text: String = format!("{}{text}", " ".repeat(pad)).chars().take(cells).collect();
    Line { sources: Sources::none(text.chars().count()), text, marks: Marks::default(), graphic: None }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Formatter {
    layout: Layout,
    pages: Vec<Page>,
    /// Lines of the page being filled (its number is put on its line when the page is finished).
    page: Vec<Line>,
    /// The page counter: the number of the page being filled; [pgN] sets the next page's; the prefix [pgN~X] sets.
    counter: usize,
    next_counter: Option<usize>,
    prefix: Option<char>,
    /// [pntr] roman page numbers ([pnta] arabic); the number sign and digits of arabic numbers ([svgan], from the
    /// format table's digit line: braille "#" and "jabcdefghi", print none and "0123456789"); the roman indicator
    /// ([svgrn], braille ";", print none; "}" puts ";" only before 5, 10, 50, 100, 400, 500, 605, 650 and 1000) and
    /// whether it is doubled before a numeral of more than one letter; the page's number as it was when the page
    /// opened, and whether it is roman.
    roman: bool,
    number_sign: Option<char>,
    digits: Vec<char>,
    roman_sign: Option<char>,
    roman_double: bool,
    page_text: Option<(String, bool)>,
    /// [svlesN:M:L:P]: the British print page line (N 1), no continuation letters (M 1), the bottom tolerance L and
    /// where the text after the line starts (P 0 the left margin, 1 the runover, 2 the runover when the line had text
    /// at the [lea]).
    leaf: (bool, bool, usize, i64),
    /// An anticipatory head ([svant1]) whose line count changed while the page was filled: the page is laid out again
    /// once with the head's rows at the new count (Formatter::run_from); a second change leaves it as laid.
    head_reserve: Option<usize>,
    head_retried: bool,
    head_overflow: bool,
    /// [vcsD:N] vertical centering (spec 19 section 10): N / D of a page's free lines go above its text, the page laid
    /// out again once with them (center_top) when it closes with lines free; [vce] ends it.
    vcenter: Option<(usize, usize)>,
    center_top: Option<usize>,
    center_done: bool,
    center_overflow: Option<usize>,
    /// Where page numbers go on odd and even pages and the first number shown; [svpnp] and [svpfd] change them, and a page
    /// keeps those it opened with.
    numbers_odd: Corner,
    numbers_even: Corner,
    first_number_shown: usize,
    /// The corners of the braille and print page numbers as they were when the page opened.
    page_corners: (Corner, Corner),
    /// Print page numbers: where they go on odd and even pages, the current print page number (the word after
    /// [lea]), how many braille pages it has gone on to (its continuation letter), the text this page shows, and a
    /// [lea] waiting for its word.
    print_odd: Corner,
    print_even: Corner,
    print_number: Option<String>,
    print_since: usize,
    /// Print page numbers met since the last page was finished, with their places (Page::print_labels).
    labels: Vec<(String, usize)>,
    page_print: Option<String>,
    lea: bool,
    /// The fill of the American print page line [lea;F~X] asked for (spec 19 section 8.2): F 'n' none, 'p' partial
    /// (a blank cell at each end), else full; X the fill character (dots 3-6 when not given).
    lea_fill: (char, char),
    page_start: Option<usize>,
    /// Where the last page finished starts (a page with no text starts there too).
    last_start: usize,
    line: Line,
    /// What is done with the line at its end, the kind the next line opened takes, and the text a pair of codes is
    /// taking to itself.
    mode: Mode,
    next_mode: Option<Mode>,
    capture: Capture,
    /// The pen: the column (0-based) the next cell goes to; whether a word has been put on the line; whether a space
    /// is due before the next word; whether the line ends before the next word ([l], [ind] ...), and is opened again
    /// then when it is empty (a new margin); whether the next line opened starts at the runover.
    pen: usize,
    text: bool,
    space: bool,
    end_next: bool,
    reopen: bool,
    run_on: bool,
    /// Lines still to end before the next word ([sk], [sl], [sc], [st]); below 0, lines the next skip leaves out ([skn]).
    pending: i64,
    /// Whether the line is a print page change line, and what stands on the line above the pen's.
    leaf_line: bool,
    above: Above,
    /// Document places met while the line was due to end or lines due to be skipped: they stand where the pen goes.
    waiting: Vec<usize>,
    /// The places on the body's line while a running head or foot is taken.
    body_marks: Marks,
    /// Between [:] and [;] (spaces are cells of the word), and between [vss] and [vse] (text left out).
    group: bool,
    hidden: bool,
    left: usize,
    /// Where runover lines start, counted from the left margin (a level's runover may be left of it).
    runover_offset: i64,
    /// The level margins [hi...] set (left, runover, right, their increments per level, the most levels and the
    /// limits; spec 19 7.3) and the current level (1-based).
    levels: [i64; 10],
    level: i64,
    right: usize,
    blank_between: usize,
    /// Where the next word goes, set by [tab], [fr], [run], [p] and [pm].
    place: Option<Place>,
    /// The running head's lines (at most two) and the running foot (one line), the pages they go on ([svrhp],
    /// [svrfp]: 1 odd, 2 even, 3 both, 0 none) and the side room they keep ([svrhs], [svrfs]).
    head: Vec<String>,
    foot: Option<String>,
    head_pages: i64,
    foot_pages: i64,
    head_side: Side,
    foot_side: Side,
    /// [svrlbN] lines kept blank at the bottom of every page; [svprgN:L:M] where a paragraph starts (cell N counted
    /// from 1, from the left margin when M is not 0) and the lines it skips; [kiN] keep blocks broken at [<] and [hl].
    reserve: usize,
    paragraph: (i64, i64, bool),
    /// What [svprg] set, which each [hi] goes back to.
    paragraph_default: (i64, i64, bool),
    keep_interrupt: bool,
    /// The page being filled is an odd page (the page parity flips at every page).
    odd: bool,
    /// The page has been opened (its first content came), the head lines laid on it, and the foot it carries.
    opened: bool,
    head_rows: usize,
    /// The line the page's text starts on: below its running head and the blank lines after it.
    body_top: usize,
    page_foot: Option<String>,
    /// Marks met while a word was being collected, each with the index in the word of the cell after it: they are
    /// placed with the word (Formatter::word).
    word_marks: Vec<(usize, usize)>,
    /// Keep blocks (spec 19 7.4), kept per page: how deep in blocks, the piece the outermost block on this page
    /// started at (and that one just opened), the line below which a block opened is attached to the last one, and the
    /// second pass of the page that ends it before its block. A [kbs1] block keeps the whole line it starts on with it:
    /// the lines from there to the page end (keep_need) stay blank on the second pass (keep_reserve).
    keep_depth: usize,
    keep_start: Option<usize>,
    keep_opened: bool,
    attach: usize,
    keep_need: usize,
    keep_reserve: usize,
    retried: bool,
    keep_stop: Option<usize>,
    /// The page just finished filled inside a block that started on it: the piece the block started at, and its keep_need.
    keep_overflow: Option<(usize, usize)>,
    /// Tab stops [stbS:A:P] (stop number, justification, column), the minimum spacing of [tas] ([svmtsN]), the
    /// decimal character of 'D' justification ([svdac~X]), what [lps] saved for [lpr] (the
    /// pen, 0 after a line end, and whether the line had text and a space was due).
    stops: [Stop; 9],
    min_spacing: usize,
    decimal: char,
    saved: (usize, bool, bool),
    /// [svlmaN], added to later [ind] and [hi] margins.
    lma: i64,
    /// The word break mode of the word being collected ([wb-no] 1, [wb-cb] 2).
    word_break: u8,
    /// [linenumC:A] (spec 19 section 10.5): the next word is a line number at cell C (from the right edge when
    /// negative; -1 when not given), aligned A ('R' when not given); the number waiting to be drawn at the line end
    /// (its first cell and its cells), then on the line the next word's first cell went on (with the pen there);
    /// [svpalS:N] the word after it (3 and -3); whether text has been put since the last [l], [p], [pg], [hl], [st]
    /// or paragraph start; the right reserve the numbers keep, the override
    /// margin of [rmN:O] (0), the section of the page the reserve is kept for ([rmN:O] starts one), the reserve each
    /// section needed (at most 40, kept over the layouts of a page) and whether the page is laid out again with a
    /// wider reserve.
    line_number: Option<(i64, char)>,
    number_drawn: Option<(i64, Vec<char>)>,
    number_bound: Option<(i64, Vec<char>, usize)>,
    svpal: (i64, i64),
    line_ended: bool,
    number_room: usize,
    override_margin: usize,
    room_section: usize,
    room_table: Vec<((usize, usize), usize)>,
    room_restart: bool,
    /// The reference point open since its [rps] (the point with its first and last word's page numbers once a word
    /// came), the points ended on the page being filled, and the document place of the last code or mark met.
    ref_open: Option<ReferencePoint>,
    ref_first: bool,
    page_refs: Vec<ReferencePoint>,
    last_place: usize,
    /// The parts of a formula open, for the signs they are shown with in print.
    signs: math::Signs,
    /// [foldsN:W:P1:...~X] (spec 19 section 10.7): N folds (0 none) of W lines each, the fold positions given (0 where
    /// none) and the characters that fill a fold's lines (by fold, the first for the rest; none leaves them blank).
    folds: (usize, usize, [i64; 9], Vec<char>),
    /// The levels of the major formatting context an [mfcs] opens: the largest [hlN] before its [mfce] (1 at least).
    mfc_levels: i64,
    /// Whether an [mfcs] has been met in the document, and the length of the word after a [>] or [fr] that follows
    /// the word being ended (spec 36 section 13): with a right margin of 6 that word's room is its length and one.
    mfc_met: bool,
    next_right_word: Option<usize>,
    /// The word-break mode in force (0 [wb], 1 [wb-no], 2 [wb-cb]; a word takes the mode at its first cell, spec 36
    /// section 3), and for a [wb-cb] word being ended what follows it (spec 36 section 15).
    wb_running: u8,
    cb_ahead: Option<CbAhead>,
    /// [wlf~X] (spec 19 section 10.10): the line being filled is a whole-line fill: its style's fill cell, its left,
    /// centre and right fields, and the columns [>] marked on it (two at most).
    fill: Option<(char, [bool; 3], Vec<i64>)>,
    /// Keep-deferred text (spec 19 section 10.9): the notes and placement marks met ([kdtxs] ... [kdtxe] and
    /// [kdtxp]), the note being placed and how (2 at [kdtxp], 3 at a [lea]), the piece the placing code stands at, the
    /// piece to go back to and the [lea] to lay after the notes; the collections placed at the next [lea]
    /// ("name~name~", 159 characters at most); the piece being laid out, the end of the note its [kdtxs] opens (after
    /// its [kdtxe]) and the piece to go on from.
    notes: Vec<Note>,
    placing: Option<(usize, u8, usize, usize, Option<String>)>,
    auto_notes: String,
    piece_at: usize,
    note_end: usize,
    jump: Option<usize>,
    /// [svantN]: 1 or 3 the head as it stands when the page closes; 2 or 3 the print page number likewise.
    anticipatory: i64,
    /// The table being collected (from [htbs] to [htbe], spec 35), the [htbfmtN:FFF] values for the next table
    /// (the options pair and the automatic layout letters), and the regions of the tables that started on the page
    /// being filled.
    table: Option<Box<table::Collector>>,
    htbfmt: (i64, String),
    page_tables: Vec<TableRegion>,
    /// Hyphenation (spec 36): the cells of the word being collected after which a marked break (U+001D) may come;
    /// the [wbN] override of the cells before an automaton break (-1 for the table's); the [wb-cb] continuation
    /// string and the [svcbh] hyphen override; the last word's characters, which [svcbh] reads.
    word_breaks: Vec<usize>,
    wb_min: i64,
    cb_cont: String,
    hyphen_override: Option<char>,
    last_word: Vec<char>,
    /// [ifprt] in a braille document or [ifbrl] in a print document: the next item (a word or a code) is dropped
    /// (pgifmt cases 0x68, 0x69; the document object's +0x94 is 1 for a print document).
    skip_next: bool,
    /// A code that takes the next word (spec 19 section 10.4): 'r' [remw] drops it, 'l' [lec] the print page number
    /// continuation pages show, 'c' [mec] the guide-word continuation text, 'g' [meg] a main entry, 'd' [med] the dash
    /// between guide words.
    next_word: Option<char>,
    /// The guide-word footer: its mode (0 none, 1 carried from a page before, 2 one entry on this page, 3 more), the
    /// first and last entries, the continuation and dash texts, an entry waiting for the next line end, and the print
    /// page continuation number from [lec].
    guide_mode: u8,
    guide_first: String,
    guide_last: String,
    guide_cont: String,
    guide_dash: String,
    guide_pending: Option<String>,
    print_cont: Option<String>,
}

/// The file's [p]: the cell a paragraph starts at, the lines it skips and whether the cell is counted from the margin.
fn paragraph_of(layout: &Layout) -> (i64, i64, bool) {
    if layout.braille {
        (3, 0, false)
    } else {
        (1, 1, false)
    }
}

impl Formatter {
    /// The state a document starts in.
    fn new(layout: &Layout) -> Formatter {
        Formatter {
            layout: layout.clone(),
            pages: Vec::new(),
            page: Vec::new(),
            counter: 1,
            next_counter: None,
            prefix: None,
            roman: false,
            number_sign: layout.braille.then_some('#'),
            digits: if layout.braille { "jabcdefghi" } else { "0123456789" }.chars().collect(),
            roman_sign: layout.braille.then_some(';'),
            roman_double: false,
            page_text: None,
            leaf: (false, false, 2, 0),
            head_reserve: None,
            head_retried: false,
            head_overflow: false,
            vcenter: None,
            center_top: None,
            center_done: false,
            center_overflow: None,
            numbers_odd: layout.numbers_odd,
            numbers_even: layout.numbers_even,
            first_number_shown: layout.first_number_shown,
            page_corners: (Corner::None, Corner::None),
            print_odd: layout.print_numbers_odd,
            print_even: layout.print_numbers_even,
            print_number: None,
            print_since: 0,
            labels: Vec::new(),
            page_print: None,
            lea: false,
            lea_fill: ('F', '-'),
            page_start: None,
            last_start: 0,
            line: Line::default(),
            mode: Mode::Left,
            next_mode: None,
            capture: Capture::None,
            pen: 0,
            text: false,
            space: false,
            end_next: false,
            reopen: false,
            run_on: false,
            pending: 0,
            leaf_line: false,
            above: Above::Blank,
            waiting: Vec::new(),
            body_marks: Marks::default(),
            group: false,
            hidden: false,
            left: 0,
            runover_offset: 0,
            levels: [0, 0, 0, 0, 0, 0, -1, -1, -1, -1],
            level: 1,
            right: 0,
            blank_between: 0,
            place: None,
            head: Vec::new(),
            foot: None,
            head_pages: 3,
            foot_pages: 3,
            head_side: Side::default(),
            foot_side: Side::default(),
            odd: true,
            reserve: 0,
            paragraph: paragraph_of(layout),
            paragraph_default: paragraph_of(layout),
            keep_interrupt: false,
            opened: false,
            head_rows: 0,
            body_top: 0,
            page_foot: None,
            word_marks: Vec::new(),
            keep_depth: 0,
            keep_start: None,
            keep_opened: false,
            attach: 0,
            keep_need: 0,
            keep_reserve: 0,
            retried: false,
            keep_stop: None,
            keep_overflow: None,
            stops: Stop::defaults(),
            min_spacing: 1,
            decimal: '.',
            saved: (0, false, false),
            lma: 0,
            word_break: 0,
            line_number: None,
            number_drawn: None,
            number_bound: None,
            svpal: (3, -3),
            line_ended: false,
            number_room: 0,
            override_margin: 0,
            room_section: 0,
            room_table: Vec::new(),
            room_restart: false,
            ref_open: None,
            ref_first: false,
            page_refs: Vec::new(),
            last_place: 0,
            signs: math::Signs::default(),
            folds: (0, 1, [0; 9], Vec::new()),
            mfc_levels: 1,
            mfc_met: false,
            next_right_word: None,
            wb_running: 0,
            cb_ahead: None,
            fill: None,
            notes: Vec::new(),
            placing: None,
            auto_notes: String::new(),
            piece_at: 0,
            note_end: 0,
            jump: None,
            anticipatory: 0,
            table: None,
            htbfmt: (0, String::new()),
            page_tables: Vec::new(),
            word_breaks: Vec::new(),
            wb_min: -1,
            cb_cont: "_&".into(),
            hyphen_override: None,
            last_word: Vec::new(),
            skip_next: false,
            next_word: None,
            guide_mode: 0,
            guide_first: String::new(),
            guide_last: String::new(),
            guide_cont: String::new(),
            guide_dash: String::new(),
            guide_pending: None,
            print_cont: None,
        }
    }

    /// The page geometry a table starting now is laid into (spec 35 2.1): the lines left on this page below the pen, and
    /// the lines of a further page, whose top line (at least one, or the running head with the lines after it and
    /// [svsbl]) and bottom line (at least one, or the running foot and [svsbl]) stay free. A table on a full page
    /// starts on the next page.
    fn table_geometry(&self) -> table::Geometry {
        let foot = usize::from(self.foot.is_some());
        let bottom = (usize::from(self.page_foot.is_some()) + self.blank_between).max(foot).max(1);
        let other_depth = self.usable().saturating_sub(foot + self.table_top() + bottom).max(1);
        let first_depth = match self.page_room().saturating_sub(self.page.len()) {
            0 => other_depth,
            n => n,
        };
        table::Geometry { first_depth, other_depth, width: self.layout.cells, first_below_head: self.page.len() > self.head_rows }
    }

    /// The line a table starts on where it goes on to a further page.
    fn table_top(&self) -> usize {
        (self.body_top + self.blank_between).max(self.head.len()).max(1)
    }

    /// [htbs...]: the current line ends, the page is open, and a table object takes every piece up to [htbe].
    fn start_table(&mut self, code: &str) {
        self.flush();
        self.end_if_text();
        self.begin();
        let geometry = self.table_geometry();
        let braille = self.layout.braille;
        self.table = Some(Box::new(table::Collector::new(code, &self.htbfmt, braille, geometry)));
    }

    /// A piece while a table is being collected: the table takes it; at [htbe] (its mark, which gives the code's
    /// place) the table is laid out and the mark then stands after it.
    fn table_step(&mut self, p: &Piece) {
        let Some(t) = self.table.as_mut() else { return };
        if t.take(p) {
            return;
        }
        let end = match p {
            Piece::Mark(pos) => *pos + 6,
            _ => t.last_mark().map_or(0, |m| m + 1),
        };
        self.lay_table(end);
        if let Piece::Mark(pos) = p {
            self.mark(*pos);
        }
    }

    /// Lays out the collected table (spec 35 1.4): its page images go on this page and on new pages after it; a
    /// tainted table's text is laid out as ordinary text (the failsafe) and its region keeps the reason.
    fn lay_table(&mut self, end: usize) {
        let Some(t) = self.table.take() else { return };
        let pieces = t.pieces.clone();
        let laid = t.finish(end);
        self.page_tables.push(laid.region);
        if laid.tainted.is_some() {
            let mut word = Vec::new();
            for p in &pieces {
                self.step(p, &mut word);
            }
            if !word.is_empty() {
                self.word(&word);
            }
            return;
        }
        let top = self.table_top();
        for (k, lines) in laid.images.into_iter().enumerate() {
            if k > 0 {
                if self.opened {
                    self.finish_page();
                }
                self.begin();
                while self.page.len() < top {
                    self.page.push(Line::default());
                }
            }
            for line in lines {
                if self.page_start.is_none() {
                    self.page_start = line.sources.first();
                }
                self.push_line(line);
            }
        }
        if self.opened {
            self.open_line();
        }
    }

    /// The cell of the first character of the line above that is not blank: the nearest such line when `nearest`,
    /// else the line just above (0 when it is blank). For the relative form of [hi].
    fn above_cell(&self, nearest: bool) -> i64 {
        let first = |l: &Line| l.text.chars().position(|c| c != ' ').map(|p| p as i64);
        if nearest {
            self.page.iter().rev().find_map(first).unwrap_or(0)
        } else {
            self.page.last().and_then(first).unwrap_or(0)
        }
    }

    /// Records document position `pos` at the pen: after the line's last cell, or where the line's text will start. A
    /// place met when the line is due to end, or lines to be skipped, waits for where the pen goes then.
    fn mark(&mut self, pos: usize) {
        if self.taking() {
            return;
        }
        self.waiting.push(pos);
        self.release();
    }

    /// Puts the places that wait for the pen on the line, when nothing is due before the next word.
    fn release(&mut self) {
        if self.waiting.is_empty() || (self.end_next && self.text) || self.pending > 0 {
            return;
        }
        let col = match self.place {
            Some(Place { col, just: 'L', kind: ' ', put: Put::Normal, .. }) if !self.text => (col.max(1) - 1) as usize,
            _ if self.opened || self.taking() => self.pen,
            _ => self.line_start(),
        };
        let waiting = std::mem::take(&mut self.waiting);
        self.line.marks.extend(waiting.into_iter().map(|p| (p, col)));
    }

    /// Places the marks of the word being placed whose cell index is `k`, at column `col`.
    fn place_word_marks(&mut self, k: usize, col: usize) {
        let marks = &mut self.word_marks;
        let mut i = 0;
        while i < marks.len() {
            if marks[i].1 == k {
                let (pos, _) = marks.remove(i);
                self.line.marks.push((pos, col));
            } else {
                i += 1;
            }
        }
    }

    /// The left margin a [indP:F] or [inmP:F] sets: cell P counted from 1 (1 when not given), from the current
    /// margin when F is 1 or 3, within the line.
    fn margin(&self, p: Option<i64>, f: Option<i64>) -> usize {
        let mut cell = p.unwrap_or(1) - 1;
        // The [svlma] adjustment goes in below F 2.
        if f.unwrap_or(0) < 2 {
            cell += self.lma;
        }
        if matches!(f, Some(1) | Some(3)) {
            cell += self.left as i64 + 1;
        }
        cell.clamp(0, self.layout.cells.saturating_sub(1) as i64) as usize
    }

    /// Where a runover line starts.
    fn runover(&self) -> usize {
        (self.left as i64 + self.runover_offset).clamp(0, self.layout.cells.saturating_sub(1) as i64) as usize
    }

    /// Runs `end` (a [<] or [hl] line end, true when it filled the page); while [ki] is on, the keep block is closed
    /// before it and a new one opened after it.
    fn interrupt_keep(&mut self, end: impl FnOnce(&mut Formatter) -> bool) {
        if self.keep_interrupt {
            self.keep_depth = self.keep_depth.saturating_sub(1);
        }
        if !end(self) && self.keep_interrupt {
            self.open_keep(false);
        }
    }

    /// A keep block opens (spec 19 7.4); one at the top of a page's text is not counted. The outermost block on the page
    /// is where the page ends when it fills, unless it is attached to the block before it; `line` ([kbs1]) keeps the
    /// line it starts on with it.
    fn open_keep(&mut self, line: bool) {
        let at = self.page.len();
        if !self.opened || (at <= self.body_top && !self.text) {
            return;
        }
        self.keep_depth += 1;
        if self.keep_depth == 1 && self.attach <= at {
            if line && (at < 1 || self.usable() <= at) {
                self.keep_depth = 0;
                return;
            }
            self.keep_need = if line { self.usable() - at } else { 0 };
            self.keep_opened = true;
        }
    }

    /// [hlN]: level N's margins (the current level when N is not given), from the level margins [hi] set: left
    /// n * I + (L - 1), runover n * J + (V - 1), right n * K + R for n = N - 1, each held by its limit (an upper limit
    /// for a positive increment, a lower one otherwise), then within the line; [svlma] moves the left margin.
    fn set_level(&mut self, level: Option<i64>) {
        let [l, v, r, i, j, k, most, nl, ol, pl] = self.levels;
        let mut n = level.unwrap_or(self.level) - 1;
        if most > 0 {
            n = n.min(most - 1);
        }
        let n = n.clamp(0, 255);
        let limit = |value: i64, inc: i64, limit: i64, least: i64| match limit {
            lim if lim > 0 && inc > 0 => value.min(lim - least),
            lim if lim > 0 => value.max(lim - least),
            _ => value,
        };
        let cells = self.layout.cells.saturating_sub(1) as i64;
        let left = limit(n * i + l, i, nl, 1).clamp(0, cells);
        let runover = limit(n * j + v, j, ol, 1).clamp(0, cells);
        self.left = (left + self.lma).clamp(0, cells) as usize;
        self.runover_offset = runover - left;
        self.right = limit(n * k + r, k, pl, 0).clamp(0, 159) as usize;
        self.level = n + 1;
    }

    /// Whether a running head or foot is being taken: its lines are not the page's.
    fn taking(&self) -> bool {
        matches!(self.mode, Mode::Head | Mode::Foot)
    }

    /// The cells kept clear at the right of the line: a page number's room; twice the larger room on a centred line, so
    /// that it stays centred on the whole line; the side room of a running head or foot.
    fn right_room(&self) -> usize {
        let most = self.layout.cells.saturating_sub(1);
        match self.mode {
            Mode::Left | Mode::Right => self.rooms().1,
            Mode::Centre => {
                let (l, r) = self.rooms();
                (2 * l.max(r)).min(most)
            }
            Mode::Head => (self.head_side.left + self.head_side.right).min(most),
            Mode::Foot => (self.foot_side.left + self.foot_side.right).min(most),
        }
    }

    /// The cells kept clear at the left of the line for a page number.
    fn left_room(&self) -> usize {
        match self.mode {
            Mode::Left | Mode::Right => self.rooms().0,
            _ => 0,
        }
    }

    /// The column a line opened now starts at.
    fn line_start(&self) -> usize {
        match self.next_mode.unwrap_or(self.mode) {
            Mode::Left | Mode::Right => {
                let margin = if self.run_on { self.runover() } else { self.left };
                margin.max(self.rooms().0).min(self.layout.cells.saturating_sub(1))
            }
            _ => 0,
        }
    }

    /// Where the line's words end: before the right margin (`right`, else the margin in force) or the room a page
    /// number on the line keeps.
    fn width(&self, right: Option<usize>) -> usize {
        let margin = right.unwrap_or(self.right.max(self.number_room));
        self.layout.cells.saturating_sub(margin.max(self.right_room())).max(1)
    }

    /// The corner the number of the page being filled goes in (none before the first page shown), by the page
    /// parity.
    fn corner(&self) -> Corner {
        if self.opened {
            return self.page_corners.0;
        }
        if self.counter < self.first_number_shown {
            Corner::None
        } else if self.odd {
            self.numbers_odd
        } else {
            self.numbers_even
        }
    }

    /// Whether a head or foot set for `pages` (1 odd, 2 even, 3 both) goes on the page being filled.
    fn on_this_page(&self, pages: i64) -> bool {
        pages == 3 || (pages == 1 && self.odd) || (pages == 2 && !self.odd)
    }

    /// Opens the page when its first content comes: the running head goes on its first lines, then the blank lines
    /// after titles (braille 0, print 2) and the line spacing; the running foot is kept for its last line.
    fn open_page(&mut self) {
        if self.opened {
            return;
        }
        self.room_section = 0;
        self.number_room = self.room_lookup(self.override_margin);
        // A space due before the page ended is not carried on to this one.
        self.space = false;
        self.page_corners = (self.corner(), if self.odd { self.print_odd } else { self.print_even });
        self.opened = true;
        self.above = Above::Blank;
        self.page_text = Some((self.page_number_text(), self.roman));
        // [lec]: a page that continues a print page shows the number [lec] gave from then on (spec 19 10.4).
        if self.print_since > 0 && !self.leaf.1 {
            if let Some(n) = self.print_cont.take() {
                self.print_number = Some(n);
            }
        }
        self.page_print = self.print_text().filter(|_| self.print_corner() != Corner::None);
        if self.foot.is_some() && self.on_this_page(self.foot_pages) {
            self.page_foot = self.foot.clone();
        }
        // A page laid out again for its anticipatory head reserves the rows the head had when it closed.
        let rows = self.head_reserve.take().unwrap_or(self.head.len());
        if rows > 0 && self.on_this_page(self.head_pages) {
            let cells = self.layout.cells;
            for k in 0..rows {
                let line = self.head.get(k).map_or_else(Line::default, |h| side_line(h, self.head_side, cells));
                self.page.push(line);
            }
            self.head_rows = rows;
            self.above = Above::Head;
            let after = if self.layout.braille { 0 } else { 2 };
            self.body_top = rows + after;
            for _ in 0..(after + self.blank_between).min(self.capacity().saturating_sub(self.page.len() + 1)) {
                self.page.push(Line::default());
            }
        }
        // A page laid out again for vertical centering: its blank lines above the text.
        if let Some(k) = self.center_top.take() {
            for _ in 0..k.min(self.capacity().saturating_sub(self.page.len() + 1)) {
                self.page.push(Line::default());
            }
        }
        self.open_line();
    }

    /// Opens the page unless the text is a running head's or foot's.
    fn begin(&mut self) {
        if !self.taking() {
            self.open_page();
        }
    }

    /// The pen goes to the start of an empty line, which takes the kind waiting for it.
    fn open_line(&mut self) {
        if let Some(m) = self.next_mode.take() {
            self.mode = m;
        }
        self.text = false;
        self.end_next = false;
        self.reopen = false;
        self.line.text.clear();
        self.line.sources = Sources::default();
        self.pen = self.line_start();
    }

    /// The page number of the page being filled, as shown: as it was when the page opened (it is
    /// written then, spec 19 section 8.1), else as it stands.
    fn number_text(&self) -> String {
        match &self.page_text {
            Some((text, _)) => text.clone(),
            None => self.page_number_text(),
        }
    }

    /// The page number as the settings make it now (spec 19 section 8.1): the prefix, then the number sign and the digits,
    /// or the roman indicator (twice before a numeral of more than one letter with [svgrn1]) and the numeral.
    fn page_number_text(&self) -> String {
        self.number_text_for(self.counter)
    }

    /// Page number `n` as the settings make it (page_number_text).
    fn number_text_for(&self, n: usize) -> String {
        let mut s: String = self.prefix.into_iter().collect();
        if self.roman {
            let numeral = roman_numeral(n);
            match self.roman_sign {
                Some('}') => {
                    if matches!(n, 5 | 10 | 50 | 100 | 400 | 500 | 605 | 650 | 1000) {
                        s.push(';');
                    }
                }
                Some(c) => {
                    if self.roman_double && numeral.chars().count() > 1 {
                        s.push(c);
                    }
                    s.push(c);
                }
                None => {}
            }
            s.push_str(&numeral);
        } else {
            s.extend(self.number_sign);
            for d in n.to_string().chars() {
                let k = d.to_digit(10).unwrap_or(0) as usize;
                s.push(self.digits.get(k).copied().unwrap_or(d));
            }
        }
        s
    }

    /// The lines a page holds. A page number takes no line of its own: it goes on the first or last line, beside the
    /// text (rooms).
    fn capacity(&self) -> usize {
        self.usable().saturating_sub(usize::from(self.page_foot.is_some()).max(self.keep_reserve)).max(1)
    }

    /// The lines of the page above its running foot.
    fn page_room(&self) -> usize {
        self.usable().saturating_sub(usize::from(self.page_foot.is_some()))
    }

    /// The lines left on the page after the pen's.
    fn lines_after(&self) -> i64 {
        self.page_room() as i64 - (self.page.len() as i64 + 1)
    }

    /// The lines of a page in use: all but the [svrlb] reserve at the bottom.
    fn usable(&self) -> usize {
        self.layout.lines.saturating_sub(self.reserve).max(1)
    }

    /// The cells the page number keeps on the line being filled, at its start and at its end: the number's length
    /// and three more on the first line for a number at the top, on the last line for one at the bottom.
    fn rooms(&self) -> (usize, usize) {
        let at = self.page.len();
        let mut rooms = (0, 0);
        let numbers = [(self.corner(), Some(self.number_text())), (self.print_corner(), self.page_print.clone())];
        for (k, (c, text)) in numbers.into_iter().enumerate() {
            let Some(text) = text else { continue };
            if (c.top() && at == 0) || (c.bottom() && at + 1 == self.usable()) {
                // A print page number written when the page closes ([svant] 2 or 3) is not known yet: the reference
                // keeps half the running head's side room for it, three cells less, at least one cell and at most
                // half the line (FUN_00dda350).
                let ahead = k == 1 && self.anticipatory & 2 != 0;
                let length = if ahead {
                    ((self.head_side.left + self.head_side.right) / 2).saturating_sub(3).clamp(1, (self.layout.cells / 2).max(1))
                } else {
                    text.chars().count()
                };
                let room = length + 3;
                if c.right() {
                    rooms.1 = rooms.1.max(room);
                } else {
                    rooms.0 = rooms.0.max(room);
                }
            }
        }
        rooms
    }

    /// The corner the print page number goes in on the page being filled: none before the first [lea], and none
    /// where the braille page number goes.
    fn print_corner(&self) -> Corner {
        let c = if self.opened { self.page_corners.1 } else if self.odd { self.print_odd } else { self.print_even };
        if self.print_number.is_none() || c == self.corner() {
            Corner::None
        } else {
            c
        }
    }

    /// The print page number as a page shows it in its corner: with a continuation letter (a, b, ...) on the braille
    /// pages after the one its print page began on.
    fn print_text(&self) -> Option<String> {
        let n = self.print_number.as_ref()?;
        Some(match self.print_since {
            _ if self.leaf.1 => n.clone(),
            0 => n.clone(),
            // A capital letter: small in a braille document's own characters.
            k => format!("{}{n}", ((if self.layout.braille { b'a' } else { b'A' }) + ((k - 1) % 26) as u8) as char),
        })
    }

    /// The word after [lea]: the new print page number. At the top of a page whose print number goes at the top (or
    /// on the last line when the next page's does) it only goes to the corner; else a print page change line is laid
    /// (dots 3-6 across the line, then the number at its end), and it is true.
    fn print_page(&mut self, cells: &[(char, Option<usize>)]) -> bool {
        self.word_marks.clear();
        let text: String = cells.iter().take(36.min(self.layout.cells.saturating_sub(1))).map(|c| c.0).collect();
        if let Some(place) = cells.iter().find_map(|c| c.1) {
            self.labels.push((text.trim().to_string(), place));
        }
        // A running head or foot begun after the [lea] ends here: the page line is the page's.
        if self.taking() {
            self.close_capture();
        }
        let british = self.leaf.0;
        let mut had_text = self.text;
        // Each time a page ends on the way the code is met again at the top of the next.
        for _ in 0..4 {
            if self.end_if_text() {
                had_text = false;
            }
            // Within the bottom tolerance L ([svles], 2) of the page's end with the next page's number at the top: the
            // page is filled out, so that the change shows in the next page's corner and the print page begins there
            // (spec 19 section 8.2).
            let next_top = if self.odd { self.print_even } else { self.print_odd }.top();
            let bottom = self.page_room();
            if next_top && !self.page.is_empty() && self.page.len() + self.leaf.2 >= bottom {
                let mut full = false;
                while !full && self.page.len() + 2 <= bottom {
                    full = self.end_line();
                }
                if full {
                    had_text = false;
                    continue;
                }
            }
            self.print_number = Some(text.clone());
            self.print_since = 0;
            self.print_cont = None;
            // The British line has no corner-only case.
            if !british {
                let own_top = if self.opened { self.page_corners.1 } else if self.odd { self.print_odd } else { self.print_even }.top();
                let last = next_top && self.page.len() + 1 >= bottom;
                if last && !self.page.is_empty() {
                    self.end_line();
                    had_text = false;
                    continue;
                }
                if last || (self.page.is_empty() && own_top) {
                    if self.opened {
                        self.page_print = self.print_text().filter(|_| self.print_corner() != Corner::None);
                        self.open_line();
                    }
                    return false;
                }
            }
            break;
        }
        self.begin();
        let width = self.layout.cells;
        let len = cells.len().min(width);
        // American: dots 3-6 across the line to the number flush right. British ([svles1]): the number
        // centred on cell (W - 1) / 2 + 2, after dots 5 and 2-5 in the two cells before it.
        let lead = if british {
            let target = (width as i64 - 1) / 2 + 2;
            let start = (target + 1 - (len as i64 + 1) / 2).clamp(1, (width - len + 1) as i64) as usize - 1;
            let mut lead = " ".repeat(start.saturating_sub(2));
            lead.push_str(&"\"3"[2usize.saturating_sub(start)..]);
            lead
        } else {
            // [lea;F~X]: 'N' blank, 'P' a blank cell after the margin and before the number, else the fill throughout.
            let (kind, fill) = self.lea_fill;
            let n = width - len;
            match kind {
                'N' => " ".repeat(n),
                'P' if n >= 2 => format!(" {} ", fill.to_string().repeat(n - 2)),
                _ => fill.to_string().repeat(n),
            }
        };
        self.pen = 0;
        for c in lead.chars() {
            self.write(c, None);
        }
        self.begin_text(cells.first().and_then(|c| c.1));
        for &(c, s) in cells.iter().take(len) {
            self.write(c, s);
        }
        self.text = true;
        self.space = false;
        self.leaf_line = true;
        // Where the text after the line starts ([svles] P): the left margin for P 0, and for P 2 when the line had no text
        // at the [lea]; else the runover (where the American line, full as it is, sends the next word).
        let runover = match self.leaf.3 {
            0 => false,
            2 => had_text,
            _ => true,
        };
        self.run_on = british && runover;
        self.end_next = british || !runover;
        true
    }

    /// Puts `c` at column `at` of the line: over what is there, or at the end after blank cells up to it.
    fn put_at(&mut self, at: usize, c: char, source: Option<usize>) {
        let used = self.line.sources.len();
        if at < used {
            self.line.text = self.line.text.chars().enumerate().map(|(k, old)| if k == at { c } else { old }).collect();
            self.line.sources.set(at, source);
        } else {
            for _ in used..at {
                self.line.text.push(' ');
                self.line.sources.push(None);
            }
            self.line.text.push(c);
            self.line.sources.push(source);
        }
    }

    /// Puts `c` at the pen, which moves on. A running head's or foot's text has no place on the page.
    fn write(&mut self, c: char, source: Option<usize>) {
        let source = if self.taking() { None } else { source };
        self.put_at(self.pen, c, source);
        self.pen += 1;
    }

    /// The pen passes the space due before a word: a blank cell at the line's end, over what is there otherwise.
    fn write_space(&mut self) {
        if std::mem::take(&mut self.space) {
            if self.pen >= self.line.sources.len() {
                self.write(' ', None);
            } else {
                self.pen += 1;
            }
        }
    }

    /// The first cell of a word is put on the line: a waiting line number goes with it, and the word counts as text since
    /// the last forced line break (spec 19 section 10.5).
    fn begin_text(&mut self, source: Option<usize>) {
        if self.taking() {
            return;
        }
        if let Some((start, cells)) = self.number_drawn.take() {
            self.number_bound = Some((start, cells, self.pen));
        }
        self.line_ended = true;
        if self.page_start.is_none() {
            self.page_start = source;
        }
    }

    /// Ends the line, with text on it or not; true when that filled the page, which is then finished.
    fn end_line(&mut self) -> bool {
        self.space = false;
        if self.taking() {
            // At most two head lines and one foot line, together fewer than the page's.
            let text = std::mem::take(&mut self.line.text).trim_end().to_string();
            let rows = self.head.len() + usize::from(self.foot.is_some());
            if rows < self.usable() {
                if self.mode == Mode::Head && self.head.len() < 2 {
                    self.head.push(text);
                } else if self.mode == Mode::Foot && self.foot.is_none() {
                    self.foot = Some(text);
                }
            }
            self.open_line();
            return false;
        }
        self.begin();
        self.saved = (0, false, false);
        self.draw_line_number();
        self.fill_line();
        // A main entry ([meg]) takes effect at the line end: the first of a page is its first and last guide word,
        // a later one its last; the page keeps a foot line for them when there is room (spec 19 10.4).
        if let Some(entry) = self.guide_pending.take() {
            if self.guide_mode < 2 {
                self.guide_first = entry.clone();
                self.guide_mode = 2;
            } else {
                self.guide_mode = 3;
            }
            self.guide_last = entry;
            if self.foot.is_none() {
                self.foot = Some(String::new());
            }
            if self.page_foot.is_none() && self.on_this_page(self.foot_pages) && self.page.len() + 2 < self.usable() {
                self.page_foot = Some(String::new());
            }
        }
        let room = self.layout.cells.saturating_sub(self.right_room());
        let mut line = std::mem::take(&mut self.line);
        let len = line.sources.len();
        let shift = match self.mode {
            Mode::Centre => self.layout.cells.saturating_sub(len) / 2,
            Mode::Right => (room + usize::from(line.text.ends_with(' '))).saturating_sub(len),
            _ => 0,
        };
        while line.text.ends_with(' ') {
            line.text.pop();
            line.sources.pop();
        }
        // A place on a line with no text stays where the pen was.
        if shift > 0 && !line.text.is_empty() {
            line.text.insert_str(0, &" ".repeat(shift));
            let sources = std::mem::replace(&mut line.sources, Sources::none(shift));
            line.sources.extend(sources.iter());
            line.marks = line.marks.iter().map(|(p, c)| (p, c + shift)).collect();
        }
        self.above = match (self.leaf_line, self.text) {
            (true, _) => Above::Leaf,
            (_, true) => Above::Text,
            _ => Above::Blank,
        };
        self.leaf_line = false;
        self.text = false;
        self.end_next = false;
        self.page.push(line);
        // Line spacing follows every line end, a blank line's too, but never past the end of the page.
        if self.blank_between > 0 {
            self.above = Above::Blank;
            for _ in 0..self.blank_between.min(self.usable().saturating_sub(self.page.len())) {
                self.page.push(Line::default());
            }
        }
        if self.after_line() {
            return true;
        }
        self.open_line();
        false
    }

    /// After a line is put on the page: true when the page is full, and then finished.
    fn after_line(&mut self) -> bool {
        if self.page.len() < self.capacity() {
            self.fold_lines();
        }
        if self.page.len() >= self.capacity() {
            self.finish_page();
            return true;
        }
        false
    }

    /// Ends the line when it has text; an empty one is only opened again when a new margin waits for it.
    fn end_if_text(&mut self) -> bool {
        self.end_next = false;
        let mut full = false;
        if self.text {
            full = self.end_line();
        } else if self.reopen {
            self.open_line();
        }
        self.release();
        full
    }

    /// Ends the line when a code asked for that before the next word.
    fn settle(&mut self) -> bool {
        self.end_next && self.end_if_text()
    }

    /// Ends the lines the skip codes left to do, on through the pages after.
    fn flush(&mut self) {
        if self.taking() {
            return;
        }
        while self.pending > 0 {
            self.pending -= 1;
            self.end_line();
        }
        self.pending = 0;
        self.release();
    }

    /// Ends the text a code pair was taking (and its last line); the lines after it are the page's again.
    fn close_capture(&mut self) -> bool {
        if self.capture == Capture::None {
            return false;
        }
        let full = self.end_if_text();
        let taken = self.taking();
        self.capture = Capture::None;
        self.mode = Mode::Left;
        self.next_mode = None;
        self.open_line();
        if taken {
            self.line.marks = std::mem::take(&mut self.body_marks);
        }
        full
    }

    /// The text to come is a running head ([tls]) or foot ([rfs]).
    fn take_running(&mut self, capture: Capture, mode: Mode) {
        self.body_marks = std::mem::take(&mut self.line.marks);
        self.capture = capture;
        self.mode = mode;
        self.next_mode = None;
        self.open_line();
    }

    /// Ends the page after ending its line, blank or not.
    fn break_page(&mut self) {
        if !self.end_line() {
            self.finish_page();
        }
    }

    /// The space and the place given to the next word are off: most codes begin so.
    fn clear(&mut self) {
        self.space = false;
        self.place = None;
    }

    /// [kdtxs~X] (case 0xb3), [kdtxe] (0xb4), [kdtxpN~X] (0xb5), spec 19 section 10.9.
    fn deferred_text(&mut self, code: &str) {
        let (head, name) = code.split_once('~').map_or((code, ""), |(a, b)| (a, b));
        let name = name.to_lowercase();
        let numbered = head[5.min(head.len())..].chars().next().is_some_and(|c| c.is_ascii_digit() || c == '-');
        match &head[..5.min(head.len())] {
            "kdtxs" => {
                if self.placing.is_some() {
                    return;
                }
                // A number makes the note recurring: the code's own number (0xb3) is tested, not the
                // parameter, so any number does.
                let kind = u8::from(numbered);
                let start = self.piece_at + 1;
                let end = self.note_end;
                if !self.notes.iter().any(|n| n.start == start) {
                    self.notes.push(Note { name, kind, start, end });
                }
                let end = self.notes.iter().find(|n| n.start == start).map_or(end, |n| n.end);
                self.jump = Some(end);
            }
            "kdtxe" => {
                let Some((cur, mode, hi, back, lea)) = self.placing.take() else { return };
                let name = self.notes[cur].name.clone();
                let lo = self.notes_floor(hi, &name);
                if let Some(next) = (cur + 1..self.notes.len()).find(|&k| self.note_taken(k, &name, lo, hi, true)) {
                    self.placing = Some((next, mode, hi, back, lea));
                    self.jump = Some(self.notes[next].start);
                    return;
                }
                self.jump = Some(back);
                if let Some(lea) = lea {
                    // Its notes are placed: it does not ask for them again.
                    self.placing = Some((cur, mode, hi, back, None));
                    self.code(&lea, &Code::read(&lea));
                    self.placing = None;
                }
            }
            "kdtxp" if numbered => {
                // With a number the collection goes on the list placed at [lea] (again at its end: the
                // code's own number, 0xb5, is tested, so every number puts it on).
                let entry = format!("{name}~");
                let mut list = self.auto_notes.replace(&entry, "");
                list.push_str(&entry);
                self.auto_notes = list.chars().take(159).collect();
            }
            "kdtxp" => {
                if self.placing.is_some() {
                    return;
                }
                let hi = self.piece_at;
                self.start_placing(&name, hi, 2, None);
            }
            _ => {}
        }
    }

    /// Starts placing the notes of collection `name` deferred since its last placement, from the placing code at piece
    /// `hi`; false when there is none to place.
    fn start_placing(&mut self, name: &str, hi: usize, mode: u8, lea: Option<String>) -> bool {
        let lo = self.notes_floor(hi, name);
        let count = (0..self.notes.len()).filter(|&k| self.note_taken(k, name, lo, hi, false)).count();
        if count == 0 {
            return false;
        }
        let Some(first) = (0..self.notes.len()).find(|&k| self.note_taken(k, name, lo, hi, true)) else { return false };
        // Once from each place: a table that took a note's end in would bring the code here again and again.
        if self.notes.iter().any(|n| n.start == hi) {
            return false;
        }
        self.notes.push(Note { name: name.to_string(), kind: mode, start: hi, end: hi });
        self.placing = Some((first, mode, hi, hi + 1, lea));
        self.jump = Some(self.notes[first].start);
        true
    }

    /// At [lea]: the first collection on the [kdtxpN] list, when it has notes to place; the [lea] is laid after them.
    fn place_notes_at_lea(&mut self, lea: &str) -> bool {
        let name = self.auto_notes.split('~').next().unwrap_or("").to_string();
        if name.is_empty() {
            return false;
        }
        let hi = self.piece_at;
        self.start_placing(&name, hi, 3, Some(lea.to_string()))
    }

    /// The piece the last placement of collection `name` before piece `hi` stands at (0 when none).
    fn notes_floor(&self, hi: usize, name: &str) -> usize {
        let mut lo = 0;
        for n in &self.notes {
            if (n.kind == 2 || n.kind == 3) && n.name == name {
                if hi <= n.start {
                    break;
                }
                lo = n.start;
            }
        }
        lo
    }

    /// Whether note `k` is placed with collection `name` (every collection when empty) between pieces `lo` and `hi`:
    /// a recurring note always (when `recurring`), a note when it lies between them.
    fn note_taken(&self, k: usize, name: &str, lo: usize, hi: usize, recurring: bool) -> bool {
        let n = &self.notes[k];
        (name.is_empty() || n.name == name)
            && ((n.kind == 1 && recurring) || (n.kind == 0 && lo <= n.start && n.end <= hi))
    }

    /// Lays out a whole-line fill at the line end (spec 19 section 10.10): the text of a right field goes to the right
    /// margin, of a centre field to the middle, and the rest of the line within the margins is the fill cell; a line
    /// with no word is all fill.
    fn fill_line(&mut self) {
        let Some((cell, [left, center, right], marked)) = self.fill.take() else { return };
        let w = self.layout.cells as i64;
        let total = self.width(None) as i64;
        let has_text = self.text;
        let mut cells: Vec<(char, Option<usize>)> =
            self.line.text.chars().enumerate().map(|(i, c)| (c, self.line.sources.get(i))).collect();
        let pen = cells.len() as i64;
        let mut len = pen;
        cells.resize(w.max(pen) as usize, (' ', None));
        let fields = if has_text { marked.len() as i64 + 1 } else { 0 };
        let mut stops = [0, pen, pen];
        for (k, &c) in marked.iter().enumerate() {
            stops[k + 1] = c;
        }
        let mut from = if has_text { pen } else { 0 };
        let mut end = total;
        let copy = |cells: &mut Vec<(char, Option<usize>)>, len: &mut i64, src: i64, dst: i64, n: i64| {
            if n > 0 && src >= 0 && dst >= 0 && src + n <= w && dst + n <= w {
                let part: Vec<_> = cells[src as usize..(src + n) as usize].to_vec();
                cells[dst as usize..(dst + n) as usize].copy_from_slice(&part);
                *len = (*len).max(dst + n);
            }
        };
        let fill = |cells: &mut Vec<(char, Option<usize>)>, len: &mut i64, a: i64, b: i64| {
            if a >= 0 && b >= 0 && a < w && b <= w && a < b {
                for k in a..b {
                    cells[k as usize] = (cell, None);
                }
                *len = (*len).max(b);
            }
        };
        if right {
            let k = i64::from(left) + i64::from(center);
            if k < fields {
                from = stops[k as usize];
                end = total - (pen - from);
                copy(&mut cells, &mut len, from, end, pen - from);
            }
        }
        if center {
            let k = i64::from(left);
            if k < fields {
                from = stops[k as usize];
                let n = stops[k as usize + 1] - from;
                let at = (total - n) / 2;
                copy(&mut cells, &mut len, from, at, n);
                fill(&mut cells, &mut len, at + n, end);
                end = at;
            }
        }
        fill(&mut cells, &mut len, if left { from } else { 0 }, end);
        cells.truncate(len.max(0) as usize);
        let mut line = Line { marks: std::mem::take(&mut self.line.marks), ..Line::default() };
        for (c, source) in cells {
            line.text.push(c);
            line.sources.push(source);
        }
        self.line = line;
    }

    /// Takes the word after [linenum] as the number (at most 36 cells and one less than the line) and where it goes:
    /// at the right edge less C when C is negative, keeping room for it and two more cells on the right of the
    /// page section (at most the line less 4); the page is laid out again when the room grows.
    fn take_line_number(&mut self, cells: &[(char, Option<usize>)], col: i64, just: char) {
        let w = self.layout.cells as i64;
        let len = (cells.len() as i64).min(36).min(w - 1).max(0);
        let mut col = col;
        if col < 0 {
            col += w;
            let room = self.room_lookup((len + 2).min(w - 4).max(0) as usize);
            // Laid out again only when the kept room grows (a page state already opened keeps the older reserve).
            let key = (self.pages.len(), self.room_section);
            let known = self.room_table.iter().any(|e| e.0 == key && e.1 >= room);
            if room > self.number_room && self.room_store(room) && !known {
                self.room_restart = true;
            }
            self.number_room = room;
        }
        let start = match just {
            'C' => (col - len + 1) / 2,
            'L' => col - 1,
            _ => col - len + 1,
        };
        self.number_drawn = Some((start, cells.iter().take(len as usize).map(|c| c.0).collect()));
    }

    /// The reserve kept for the page section being filled, or `room` when it is wider.
    fn room_lookup(&self, room: usize) -> usize {
        let key = (self.pages.len(), self.room_section);
        self.room_table.iter().find(|e| e.0 == key).map_or(room, |e| e.1.max(room))
    }

    /// Keeps `room` for the page section being filled; false when 40 sections are kept already.
    fn room_store(&mut self, room: usize) -> bool {
        let key = (self.pages.len(), self.room_section);
        if let Some(e) = self.room_table.iter_mut().find(|e| e.0 == key) {
            e.1 = room;
            return true;
        }
        if self.room_table.len() < 40 {
            self.room_table.push((key, room));
            return true;
        }
        false
    }

    /// Draws the line number the line took: spaces up to its first cell (when the pen had already reached it, the
    /// cells up to there become spaces), then the number, cut at the line end.
    fn draw_line_number(&mut self) {
        let Some((start, cells, pen)) = self.number_bound.take() else { return };
        if cells.is_empty() || start < 0 {
            return;
        }
        let full = self.layout.cells as i64;
        let to = start.min(full) as usize;
        if pen >= to {
            for at in 0..to {
                self.put_at(at, ' ', None);
            }
        }
        for (k, &c) in cells.iter().enumerate() {
            let at = start + k as i64;
            if at < full {
                self.put_at(at as usize, c, None);
            }
        }
    }

    /// When the line the page goes on to is a fold line ([folds]), its W lines are filled with the fold's character
    /// across the page (or left blank) and passed, after each line.
    fn fold_lines(&mut self) {
        let (n, w) = (self.folds.0 as i64, self.folds.1);
        if n == 0 {
            return;
        }
        let l = self.capacity() as i64;
        let y = self.page.len() as i64;
        if y >= l || l / (n + 1) == 0 {
            return;
        }
        let Some(k) = fold_index(n, l, y, 0, true, w as i64, &self.folds.2) else { return };
        if (y + 1) / (l / (n + 1)) == n + 1 {
            return;
        }
        let marker = &self.folds.3;
        let c = marker.get(k).filter(|_| k < 10).or(marker.first()).copied();
        for _ in 0..w {
            if self.page.len() >= self.capacity() {
                break;
            }
            let mut line = Line::default();
            if let Some(c) = c {
                for _ in 0..self.layout.cells {
                    line.text.push(c);
                    line.sources.push(None);
                }
            }
            self.page.push(line);
        }
    }

    /// Puts a line made elsewhere (a table's, a picture's) on the page.
    fn push_line(&mut self, line: Line) {
        self.begin();
        self.above = Above::Text;
        self.page.push(line);
        self.after_line();
    }

    fn finish_page(&mut self) {
        let corner = self.corner();
        let number = self.number_text();
        let mut lines = std::mem::take(&mut self.page);
        let room = self.usable();
        // Vertical centering (pgifmt at the page's close): with lines free above the foot, (usable lines - the
        // lines used - 1) * N / D blank lines go at the top when the page is laid out again; once per page.
        if let Some((num, den)) = self.vcenter.filter(|_| !self.center_done) {
            let used = lines.iter().rposition(|l| !l.text.is_empty() || l.sources.any()).map_or(0, |k| k + 1);
            let avail = room.saturating_sub(usize::from(self.page_foot.is_some()));
            if avail > used + 1 {
                let skip = (room - (used + 1)) * num / den;
                if skip >= 1 {
                    self.center_overflow = Some(skip);
                }
            }
        }
        self.center_done = false;
        lines.resize(self.layout.lines.max(room), Line::default());
        // An anticipatory head ([svant] 1 or 3) is written as it stands when the page closes, over the rows it was
        // given at the opening. When its line count changed, the page is laid out again once with that many rows
        // (spec 19 section 8.3); a second change (error 16) leaves the page as laid,
        // a line that went away blank and one that came not shown.
        if self.anticipatory & 1 != 0 && self.opened && self.on_this_page(self.head_pages) {
            if self.head.len() != self.head_rows && !self.head_retried {
                self.head_overflow = true;
            }
        }
        self.head_retried = false;
        if self.anticipatory & 1 != 0 && self.head_rows > 0 {
            let cells = self.layout.cells;
            for k in 0..self.head_rows.min(lines.len()) {
                lines[k] = match self.head.get(k) {
                    Some(h) => side_line(h, self.head_side, cells),
                    None => Line::default(),
                };
            }
        }
        if self.anticipatory & 2 != 0 && self.opened {
            self.page_print = self.print_text().filter(|_| self.print_corner() != Corner::None);
        }
        // The number goes on the first line (at the top) or the last (at the bottom), at its start or its end; the
        // text on that line was kept clear of it.
        let at = if corner.top() { Some(0) } else if corner.bottom() { Some(room - 1) } else { None };
        if let Some(line) = at.and_then(|k| lines.get_mut(k)) {
            let len = number.chars().count().min(self.layout.cells);
            let col = if corner.right() { self.layout.cells.saturating_sub(len) } else { 0 };
            let mut text: Vec<char> = line.text.chars().collect();
            if text.len() < col + len {
                text.resize(col + len, ' ');
                line.sources.resize(col + len);
            }
            for (k, c) in number.chars().take(len).enumerate() {
                text[col + k] = c;
                line.sources.set(col + k, None);
            }
            line.text = text.into_iter().collect();
        }
        // The print page number in its corner.
        let print_corner = self.print_corner();
        if let Some(text) = self.page_print.take() {
            let at = if print_corner.top() { Some(0) } else if print_corner.bottom() { Some(room - 1) } else { None };
            if let Some(line) = at.and_then(|k| lines.get_mut(k)) {
                let len = text.chars().count().min(self.layout.cells);
                let col = if print_corner.right() { self.layout.cells.saturating_sub(len) } else { 0 };
                let mut cells: Vec<char> = line.text.chars().collect();
                if cells.len() < col + len {
                    cells.resize(col + len, ' ');
                    line.sources.resize(col + len);
                }
                for (k, c) in text.chars().take(len).enumerate() {
                    cells[col + k] = c;
                    line.sources.set(col + k, None);
                }
                line.text = cells.into_iter().collect();
            }
        }
        if self.print_number.is_some() && self.opened {
            self.print_since = self.print_since.wrapping_add(1);
        }
        // The guide-word footer composed (spec 19 10.4): two or more entries on the page give the first, the dash text
        // and the last; one gives it; none gives the last entry before, a space and the continuation text; cut at the
        // width less the foot's side room. The next page carries on in mode 1.
        if self.guide_mode > 0 {
            if let Some(foot) = &mut self.page_foot {
                let text = match self.guide_mode {
                    3 => format!("{}{}{}", self.guide_first, self.guide_dash, self.guide_last),
                    2 => self.guide_first.clone(),
                    _ => format!("{} {}", self.guide_last, self.guide_cont),
                };
                let room = self.layout.cells.saturating_sub(self.foot_side.left + self.foot_side.right);
                *foot = text.chars().take(room).collect();
            }
            self.guide_mode = 1;
        }
        // The running foot on the last line, sharing it with a page number at the bottom.
        if let Some(foot) = self.page_foot.take() {
            let placed = side_line(&foot, self.foot_side, self.layout.cells);
            let line = &mut lines[room - 1];
            let mut text: Vec<char> = line.text.chars().collect();
            let width = placed.text.chars().count();
            if text.len() < width {
                text.resize(width, ' ');
                line.sources.resize(width);
            }
            for (k, c) in placed.text.chars().enumerate() {
                if c != ' ' {
                    text[k] = c;
                    line.sources.set(k, None);
                }
            }
            line.text = text.into_iter().collect();
        }
        self.opened = false;
        self.head_rows = 0;
        self.body_top = 0;
        self.odd = !self.odd;
        // A page that filled inside a block that started on it is laid out again, once, and again when a [kbs1] block
        // needs more lines than it was given then (Formatter::run_from).
        let again = self.keep_depth > 0 && (!self.retried || self.keep_reserve < self.keep_need);
        self.keep_overflow = self.keep_start.filter(|_| again).map(|at| (at, self.keep_need));
        self.keep_depth = 0;
        self.keep_start = None;
        self.keep_need = 0;
        self.keep_reserve = 0;
        self.attach = 0;
        self.retried = false;
        let start = self.page_start.take().unwrap_or(self.last_start);
        self.last_start = start;
        let print_labels = std::mem::take(&mut self.labels);
        let roman = self.page_text.take().map_or(self.roman, |(_, roman)| roman);
        let number = crate::range::PageNumber { number: self.counter as u32, letter: self.prefix, roman };
        let tables = std::mem::take(&mut self.page_tables);
        let references = std::mem::take(&mut self.page_refs);
        // A hard hyphen (code EC41, which the tables write for a minus sign) is a word's own while lines are broken, and
        // the plain hyphen on the finished page, which is what is shown, embossed and exported (specs 19, 25, 04d).
        for line in &mut lines {
            if line.text.contains('\u{2011}') {
                line.text = line.text.replace('\u{2011}', "-");
            }
        }
        self.pages.push(Page { lines, start, print_labels, number, tables, references });
        // The next page: its counter, and the number settings changed on this one.
        self.counter = self.next_counter.take().unwrap_or(self.counter + 1);
    }

    /// A [gd~] picture (pgifmt case 0x9a, spec 39 section 5): a new page before it when the setup asks and the page
    /// has begun; its height in lines (one more on an Index), cut to a page at a page's top; to the next page whole
    /// when it does not fit; its lines, which carry the picture and no cells; a new page after it when the setup asks.
    /// In interpoint a picture that would stand on the back of a sheet goes to the next front, the text after it too.
    /// [lg~TEXT] letter graphics (case 0xa3) the same way, two lines a row, without the setup's new pages and the
    /// Index line. (The reference drops letter graphics that come on a back; ours are kept, on the next front.)
    fn picture(&mut self, code: &str) {
        let Some(p) = crate::picture::Picture::parse(code) else { return };
        let dots = matches!(p, crate::picture::Picture::Dots(_));
        let separate = if dots { self.layout.separate_graphics } else { 0 };
        let place = self.last_place;
        self.flush();
        self.end_if_text();
        if !self.page.is_empty() && separate & 1 != 0 {
            self.finish_page();
        }
        if self.layout.interpoint_graphics && self.pages.len() % 2 == 1 {
            self.finish_page();
        }
        let mut count = p.height_lines() + usize::from(dots && self.layout.index_graphics);
        if self.page.is_empty() {
            count = count.min(self.capacity());
        } else if count > self.capacity().saturating_sub(self.page.len()) {
            self.finish_page();
            if self.layout.interpoint_graphics {
                self.finish_page();
            }
        }
        let shared = std::sync::Arc::new(p);
        for _ in 0..count {
            self.push_line(Line { graphic: Some((place, shared.clone())), ..Line::default() });
        }
        if !self.page.is_empty() && separate & 2 != 0 {
            self.finish_page();
        }
        if self.opened {
            self.open_line();
        }
    }

    /// Lays a word where a tab, flush right, a paragraph or [pm] put it: the column from the justification, within the
    /// line; the line ends first when the column is not after the pen and the minimum spacing, or is in a page number's
    /// room; the fill runs from the pen to the word, which is then laid as any word is, without the right margin.
    fn placed_word(&mut self, cells: &[(char, Option<usize>)], mut place: Place) {
        let width = self.layout.cells as i64;
        let len = cells.len() as i64;
        let mut start = 1;
        // A page that fills on the way has the word placed again at the top of the next.
        for _ in 0..4 {
            self.begin();
            if let Put::Magazine(other) = place.put {
                let fits = !self.on_line_number() && place.col - 1 + len <= self.width(None) as i64;
                if !fits {
                    place.col = other;
                    if self.end_if_text() {
                        continue;
                    }
                }
            }
            start = match place.just {
                'R' => place.col + 1 - len,
                'C' => place.col + 1 - (len + 1) / 2,
                'D' => place.col - cells.iter().position(|c| c.0 == self.decimal).map_or(len, |k| k as i64),
                _ => place.col,
            };
            start = start.min(width - len + 1).max(1);
            let after_pen = (self.pen + 1 + if self.text { self.min_spacing } else { 0 }) as i64;
            let edge = width - self.right_room() as i64;
            if place.put == Put::Spaced && start < after_pen && after_pen + len <= edge {
                start = after_pen;
            }
            if matches!(place.put, Put::Normal | Put::Spaced) {
                if start < after_pen && self.end_line() {
                    continue;
                }
                let at = self.page.len();
                let blocked = start < self.left_room() as i64 + 1 || start - 1 + len > width - self.right_room() as i64;
                if (at == 0 || at + 1 == self.usable()) && blocked && self.end_line() {
                    continue;
                }
            }
            break;
        }
        self.begin();
        let start = (start - 1) as usize;
        let edge = start.min(self.layout.cells.saturating_sub(self.right_room()));
        match place.kind {
            ' ' => {}
            'R' if start >= 2 => {
                self.put_at(start - 2, '"', None);
                self.put_at(start - 1, '3', None);
            }
            'R' => {}
            // A blank after the pen and one before the word; a single cell between them stays blank too.
            'P' if self.pen + 2 >= start => {}
            'P' if self.pen + 3 == start => {}
            'P' => (self.pen + 1..start - 1).for_each(|at| self.put_at(at, place.fill, None)),
            _ => (self.pen..edge).for_each(|at| self.put_at(at, place.fill, None)),
        }
        self.pen = start;
        self.space = false;
        self.lay_word(cells, Some(0));
    }

    /// Whether the line number last taken stands on something of the line ([pm] then goes to the next line).
    fn on_line_number(&self) -> bool {
        let number = self.number_drawn.as_ref().map(|n| (n.0, n.1.len())).or(self.number_bound.as_ref().map(|n| (n.0, n.1.len())));
        number.is_some_and(|(start, len)| {
            start >= 0 && self.line.text.chars().skip(start as usize).take(len).any(|c| c != ' ')
        })
    }

    /// [pmN:C], and the word after a line number when text came since the last forced line break: the word goes `spaces`
    /// on in the line when it fits there, else on the next line at cell `other` (-1 the paragraph's, -2 the left
    /// margin's, -3 the runover's).
    fn magazine(&mut self, spaces: i64, other: i64) -> bool {
        self.settle();
        self.begin();
        self.flush();
        self.space = false;
        if self.close_capture() {
            return true;
        }
        self.begin();
        let left = self.left as i64;
        let other = match other {
            -3 => left + 1 + self.runover_offset,
            -2 => left + 1,
            -1 => self.paragraph.0 + if self.paragraph.2 { left } else { 0 },
            c => c,
        };
        let col = (self.pen + usize::from(self.text)) as i64 + spaces;
        let other = other.min(self.layout.cells as i64).max(1);
        self.place = Some(Place { put: Put::Magazine(other), ..Place::at(col, 'L') });
        false
    }

    /// A word of the document: a code may take it, or say where it goes; else it is laid at the pen. False when it was not
    /// laid as text.
    fn word(&mut self, cells: &[(char, Option<usize>)]) -> bool {
        if std::mem::take(&mut self.skip_next) {
            self.word_marks.clear();
            return false;
        }
        // A word a code took (the positioned-word modes 0, 4, 6, 7, 8): not laid out.
        if let Some(kind) = self.next_word.take() {
            let text: String = cells.iter().take(36).map(|c| c.0).collect();
            match kind {
                'l' => self.print_cont = Some(text),
                'c' => self.guide_cont = text,
                'g' => self.guide_pending = Some(text),
                'd' => self.guide_dash = text,
                _ => {}
            }
            self.word_marks.clear();
            return false;
        }
        if self.ref_open.is_some() && !self.taking() {
            let page = self.page_number_text();
            let print = self.print_number.clone().unwrap_or_default();
            if let Some(r) = &mut self.ref_open {
                if !std::mem::replace(&mut self.ref_first, true) {
                    r.first_page = page.clone();
                    r.first_print = print.clone();
                }
                r.last_page = page;
                r.last_print = print;
            }
        }
        if let Some((col, just)) = self.line_number.take() {
            self.begin();
            self.take_line_number(cells, col, just);
            self.word_marks.clear();
            self.space = false;
            // Text since the last forced line break: the next word follows as after [pm] with the [svpal] values.
            if self.line_ended {
                self.magazine(self.svpal.0, self.svpal.1);
            }
            return false;
        }
        if std::mem::take(&mut self.lea) {
            return self.print_page(cells);
        }
        self.begin();
        self.flush();
        match self.place.take() {
            Some(place) => self.placed_word(cells, place),
            None => self.lay_word(cells, None),
        }
        true
    }

    /// Puts a word at the pen (spec 36 section 4), before the right margin `right` (the margin in force when not given):
    /// whole when it fits after the pending space; else the first piece up to a break point the hyphenation table finds
    /// (a marked break, a dash, an internal hyphen, or an automaton break with a hyphen inserted); else, for a word
    /// longer than a whole line, cut at the line end with no mark when at least one cell is free; else the whole word
    /// goes to the next line. The remainder goes on from the runover margin, searched and cut again while it is longer
    /// than a line. [wb-no] searches for no break; [wb-cb] breaks a computer-braille word after punctuation (or at the
    /// room less the continuation string) and writes the continuation string after the first part. After an [mfcs], a
    /// word laid with a right margin of 6 that a [>] or [fr] and a word follow keeps only that word's length and one on
    /// the right (spec 36 section 13: the page number of a contents line).
    fn lay_word(&mut self, cells: &[(char, Option<usize>)], right: Option<usize>) {
        let follower = self.next_right_word.take().filter(|&len| self.mfc_met && len > 0);
        let right = match follower {
            Some(len) if right.unwrap_or(self.right.max(self.number_room)) == 6 => Some(len + 1),
            _ => right,
        };
        self.settle();
        self.begin();
        let word_break = std::mem::take(&mut self.word_break);
        let mut cells: Vec<(char, Option<usize>)> = cells.to_vec();
        let mut flags = vec![false; cells.len()];
        for k in std::mem::take(&mut self.word_breaks) {
            if k < flags.len() {
                flags[k] = true;
            }
        }
        // A space at the start of a word is not carried to a runover line.
        if self.run_on && !self.text && cells.first().is_some_and(|c| c.0 == ' ') {
            self.mark_dropped(cells[0].1);
            cells.remove(0);
            flags.remove(0);
            for m in &mut self.word_marks {
                m.1 = m.1.saturating_sub(1);
            }
        }
        // Without the document's table the None table applies: marked breaks only.
        let table = self.layout.hyphen.clone().unwrap_or_else(crate::hyphen::HyphenTable::none);
        // A [wb-cb] word goes through the look-ahead before the fit test (0xdd4235).
        if word_break == 2 {
            self.computer_braille_word(cells, right);
            return;
        }
        self.cb_ahead = None;
        let n = cells.len();
        let width = self.width(right);
        let from = self.pen + usize::from(self.space);
        let mut placed = 0usize;
        let mut k = 0usize;
        if from + n <= width {
            self.put_piece(&cells, 0, n, &mut k);
            placed = n;
        } else if word_break == 0 {
            let before = cells.len();
            // The fourth value is the whole room (spec 36 section 14): a word longer than a whole line with no break
            // point gets a hyphen after its last cell that is not a prefix indicator.
            let word = crate::hyphen::Word { cells: &mut cells, flags: &mut flags };
            let bp = crate::hyphen::break_point(&table, word, 0, width as i64 - from as i64, width as i64, self.wb_min, self.hyphen_override);
            if cells.len() > before {
                self.shift_word_marks(bp.saturating_sub(1));
            }
            if bp > 0 {
                placed = bp.min(width.saturating_sub(from));
                self.put_piece(&cells, 0, placed, &mut k);
            }
        }
        if placed == 0 && n > 0 && cells.len() > width && from < width {
            placed = width - from;
            self.put_piece(&cells, 0, placed, &mut k);
        }
        while placed < cells.len() {
            let dropped = cells[placed].0 == ' ';
            if dropped {
                self.mark_dropped(cells[placed].1);
            }
            self.run_on = true;
            self.end_line();
            self.begin();
            if dropped {
                placed += 1;
                k += 1;
                if placed >= cells.len() {
                    break;
                }
            }
            let width = self.width(right);
            let left = cells.len() - placed;
            let mut piece = width.saturating_sub(self.pen).min(left);
            // Every remainder longer than the line is searched again, in [wb-no] too (the mode is
            // tested only before the first piece, spec 36 section 14).
            if width < self.pen + left {
                let before = cells.len();
                let word = crate::hyphen::Word { cells: &mut cells, flags: &mut flags };
                let bp = crate::hyphen::break_point(&table, word, placed, (width as i64 - self.pen as i64).max(0), width as i64, self.wb_min, self.hyphen_override);
                if cells.len() > before {
                    self.shift_word_marks(bp.saturating_sub(1));
                }
                if bp > placed {
                    piece = (bp - placed).min(width.saturating_sub(self.pen).max(1));
                }
            }
            if piece == 0 {
                piece = left.min(1);
            }
            self.put_piece(&cells, placed, piece, &mut k);
            placed += piece;
        }
        self.word_laid(k);
    }

    /// The word whose cells up to index `k` are on the line is laid.
    fn word_laid(&mut self, k: usize) {
        self.place_word_marks(k, self.pen);
        self.word_marks.clear();
        self.text = true;
        self.run_on = false;
        self.space = false;
    }

    /// The place of a space that a line end takes away stands at the pen.
    fn mark_dropped(&mut self, source: Option<usize>) {
        if let Some(place) = source.filter(|_| !self.taking()) {
            self.line.marks.push((place, self.pen));
        }
    }

    /// Puts `count` cells of `cells` from `from` at the pen, after the space due.
    fn put_piece(&mut self, cells: &[(char, Option<usize>)], from: usize, count: usize, k: &mut usize) {
        if count == 0 {
            return;
        }
        self.write_space();
        self.begin_text(cells[from].1);
        for &(c, s) in &cells[from..from + count] {
            self.place_word_marks(*k, self.pen);
            self.write(c, s);
            *k += 1;
        }
        self.text = true;
    }

    /// A hyphen was inserted into the word after cell index `at`: the marks of the cells after it move up one.
    fn shift_word_marks(&mut self, at: usize) {
        for m in &mut self.word_marks {
            if m.1 > at {
                m.1 += 1;
            }
        }
    }

    /// A [wb-cb] word (spec 36 sections 6, 14, 15): the look-ahead decides whether it goes whole on this line, whole
    /// with a space and the continuation string after it (the next computer-braille word then starts the next
    /// line), on the next line, or split with the continuation string after the first part.
    fn computer_braille_word(&mut self, cells: Vec<(char, Option<usize>)>, right: Option<usize>) {
        let ahead = self.cb_ahead.take().unwrap_or_default();
        let cont = self.cb_cont.clone();
        let c = cont.chars().count() as i64;
        let mut rest: &[(char, Option<usize>)] = &cells;
        let mut k = 0usize;
        loop {
            let width = self.width(right);
            let n = rest.len();
            let from = self.pen + usize::from(self.space);
            let (room, pen) = if self.space { (width as i64 + 1, from as i64) } else { (width as i64 - from as i64, 0) };
            let next_room = self.next_line_room() as i64;
            let cur = CbItem { word: true, start_mode: 2, end_mode: ahead.end_mode, ended_space: ahead.ended_space, cells: rest.to_vec() };
            let (r, split) = cb_look(&cur, &ahead.items, 0, room, pen, next_room, c, &mut std::collections::HashMap::new());
            match r {
                1 | 2 if from + n <= width => {
                    self.put_piece(rest, 0, n, &mut k);
                    if r == 2 {
                        // The space that ended the word, then the continuation string; the line goes on.
                        self.write_continuation(&format!(" {cont}"));
                    }
                    break;
                }
                3 | 5 if self.text => {
                    self.run_on = true;
                    self.end_line();
                    self.begin();
                }
                _ => {
                    let most = (width as i64 - c - self.pen as i64).clamp(0, n as i64);
                    let mut count = if split > 0 && split < most { split } else { most } as usize;
                    if count == 0 && !self.text {
                        count = 1;
                    }
                    let count = count.min(n);
                    self.put_piece(rest, 0, count, &mut k);
                    self.write_continuation(&cont);
                    rest = &rest[count..];
                    self.run_on = true;
                    self.end_line();
                    self.begin();
                    if rest.is_empty() {
                        break;
                    }
                }
            }
        }
        self.word_laid(k);
    }

    /// Writes the computer-braille continuation string, as far as the line goes.
    fn write_continuation(&mut self, cont: &str) {
        for ch in cont.chars() {
            if self.pen < self.layout.cells {
                self.write(ch, None);
            }
        }
    }

    /// The room of the next line as foreseen (spec 36 section 15.3): the line
    /// width less the wider of the right margin and a page number's room at the right, and less the wider of the
    /// runover margin and a page number's room at the left, at least 1. The page numbers count on the page's last
    /// line, or on the first line of the next page when the next line is there (its number one more, its side the
    /// other).
    fn next_line_room(&self) -> usize {
        let at = self.page.len() + 1;
        let (mut left, mut right) = (self.runover(), self.right.max(self.number_room));
        let mut take = |c: Corner, text: Option<String>, top: bool| {
            let Some(text) = text else { return };
            if (top && c.top()) || (!top && c.bottom()) {
                let room = text.chars().count() + 3;
                if c.right() {
                    right = right.max(room);
                } else {
                    left = left.max(room);
                }
            }
        };
        if at < self.capacity() {
            if at + 1 == self.usable() {
                take(self.corner(), Some(self.number_text()), false);
                take(self.print_corner(), self.page_print.clone(), false);
            }
        } else {
            let counter = self.next_counter.unwrap_or(self.counter + 1);
            let odd = !self.odd;
            let corner = if counter < self.first_number_shown {
                Corner::None
            } else if odd {
                self.numbers_odd
            } else {
                self.numbers_even
            };
            take(corner, Some(self.number_text_for(counter)), true);
            let print = if odd { self.print_odd } else { self.print_even };
            if self.print_number.is_some() && print != corner {
                take(print, self.print_text(), true);
            }
        }
        self.layout.cells.saturating_sub(right).saturating_sub(left).max(1)
    }

    /// Runs a layout code: `text` its text in the document, `code` the same read.
    fn code(&mut self, text: &str, code: &Code) {
        if std::mem::take(&mut self.skip_next) {
            return;
        }
        let first = code.number(0);
        let name = code.name.as_str();
        // These end a running head, a running foot or a heading that is still open, and leave the next word no place.
        if matches!(name, "svpnp" | "svpfd" | "svrhp" | "svrfp" | "svrhs" | "svrfs" | "svant" | "svsbl" | "svles" | "led" | "tld" | "rfd") {
            self.place = None;
            if self.close_capture() {
                return;
            }
        }
        match name {
            // [ifprt] keeps the next item only in a print document, [ifbrl] only in a braille one.
            "ifprt" | "ifbrl" => self.skip_next = (name == "ifprt") == self.layout.braille,
            // [htbfmtN:FFF] the options pair N and the automatic layout letters FFF of the next table (spec 35 1.1);
            // [htbs...] starts a table; [htbe] outside a table is nothing.
            "htbfmt" => self.htbfmt = (first.unwrap_or(0), (0..Code::MOST).filter_map(|k| code.letter(k)).collect::<String>().to_lowercase()),
            "htbs" => self.start_table(text),
            "gd" | "lg" => self.picture(text),
            // [svcbhN~X]: 0 or 2 the first ten characters of X become the computer-braille continuation string; 1 or 2
            // its first character the hyphen for inserted breaks; 3 resets that to the table's.
            "svcbh" => {
                let n = first.unwrap_or(0);
                if n == 0 || n == 2 {
                    self.cb_cont = code.text.iter().flat_map(|x| x.chars()).take(10).collect();
                }
                if n == 1 || n == 2 {
                    if let Some(c) = code.first_char().filter(|&c| (0x20..0x80).contains(&(c as u32))) {
                        self.hyphen_override = Some(c);
                    }
                }
                if n == 3 {
                    self.hyphen_override = None;
                }
            }
            // [tabP:A:F~X] the next word at cell P (1 when not given; -1 the middle of the line), justified A (L, R,
            // C or D), with fill kind F of character X; [taaP] at cell P whatever is there; [tasP] at cell P, or the
            // minimum spacing after the pen.
            "tab" | "taa" | "tas" => {
                self.settle();
                self.begin();
                self.flush();
                self.space = false;
                let put = match name {
                    "taa" => Put::Over,
                    "tas" => Put::Spaced,
                    _ => Put::Normal,
                };
                self.place = Some(Place {
                    col: self.cell(first.unwrap_or(1)),
                    just: code.letter(1).unwrap_or('L'),
                    kind: code.letter(2).unwrap_or(' '),
                    fill: code.first_char().unwrap_or(' '),
                    put,
                });
            }
            // [fr;F~X] the next word flush right (before a page number's room), with fill kind F of the first
            // character of X (the second in a print document).
            "fr" => {
                self.settle();
                self.begin();
                self.flush();
                self.space = false;
                self.begin();
                self.place = Some(Place {
                    kind: code.letter(0).unwrap_or(' '),
                    fill: self.fill_char(code),
                    ..Place::at(self.layout.cells.saturating_sub(self.right_room()) as i64, 'R')
                });
            }
            // [run] the next word at the runover margin, on this line.
            "run" => {
                self.settle();
                self.begin();
                self.flush();
                self.space = false;
                let col = (self.left as i64 + 1 + self.runover_offset).min(self.layout.cells as i64);
                self.place = Some(Place { put: Put::Over, ..Place::at(col, 'L') });
            }
            // [stbS:A:P:F~X] tab stop S (1 to 9, 1 when not given) justified A (L) at cell P (1; -1 the middle of the
            // line), clamped to the line, with fill kind F (none) and fill character X (the second character in a print
            // document, as [fr]); pgifmt case 0x5d.
            "stb" => {
                let s = first.unwrap_or(1).clamp(1, 9) as usize;
                self.stops[s - 1] = Stop {
                    col: self.cell(code.number(2).unwrap_or(1)).clamp(1, self.layout.cells.max(1) as i64),
                    just: code.letter(1).unwrap_or('L'),
                    kind: code.letter(3).unwrap_or(' '),
                    fill: self.fill_char(code),
                };
            }
            // [ctb] every stop at the line end, justified right, no fill (case 0x4c).
            "ctb" => {
                let col = self.layout.cells as i64;
                self.stops = [Stop { col, just: 'R', kind: ' ', fill: ' ' }; 9];
            }
            // [#S:F~X] the next word at stop S (1 to 9), with fill kind F and character X in place of the stop's (case
            // 0x48).
            "#" => {
                self.settle();
                self.begin();
                self.flush();
                self.space = false;
                let mut stop = self.stops[first.unwrap_or(0).clamp(1, 9) as usize - 1];
                if let Some(k) = code.letter(1) {
                    stop.kind = k;
                }
                if let Some(c) = code.first_char() {
                    stop.fill = c;
                }
                self.place = Some(Place::at_stop(&stop));
            }
            // [>] the next word at the nearest stop at or past the cell after the pen and the minimum spacing (and past
            // a tab already pending); with none, flush right at the right margin, no fill (case 0x49). In a whole-line
            // fill it marks the column after the pen (and the space to come) as a field's edge.
            ">" => {
                self.settle();
                self.begin();
                self.flush();
                self.begin();
                let pen = self.pen as i64;
                let edge = (pen + i64::from(self.space)).min(self.layout.cells as i64 - 1);
                self.space = false;
                if let Some((_, _, stops)) = &mut self.fill {
                    if stops.len() < 2 {
                        stops.push(edge);
                    }
                    return;
                }
                let spacing = self.min_spacing as i64;
                let mut from = pen + 1 + spacing;
                if let Some(Place { col, put: Put::Normal, .. }) = self.place {
                    from = from.max(col + spacing);
                }
                let next = self.stops.iter().rev().filter(|st| st.col >= from).min_by_key(|st| st.col);
                self.place = Some(match next {
                    Some(stop) => Place::at_stop(stop),
                    None => {
                        let margin = self.right.max(self.number_room).max(self.right_room());
                        Place::at(self.layout.cells.saturating_sub(margin) as i64, 'R')
                    }
                });
            }
            // [svmtsN] the least cells between the pen and a tabbed word; [svdac~X] the decimal character of 'D'.
            "svmts" => self.min_spacing = first.unwrap_or(1).clamp(0, self.layout.cells as i64 - 1) as usize,
            "svdac" => {
                self.place = None;
                if let Some(c) = code.first_char() {
                    self.decimal = c;
                }
            }
            // [lps] saves the pen; [lpr] moves it back there, so what follows is written over what is there (cases 0x74,
            // 0x75: the pen, not a positioned word; the saved column is 0 again at every line end).
            "lps" | "lpr" => {
                self.settle();
                self.begin();
                self.flush();
                self.begin();
                self.place = None;
                if name == "lps" {
                    self.saved = (self.pen, self.text, self.space);
                } else {
                    (self.pen, self.text, self.space) = self.saved;
                }
            }
            // [svganN~X...] the number sign X ("{" none) and the ten digits after it (pgifmt case 0xa1); [svgrnN~X] the
            // roman indicator X ("{" none) and, N not 0, doubled before a numeral of more than one letter (case 0xa2).
            "svgan" => {
                self.place = None;
                let mut chars = code.text.iter().flat_map(|x| x.chars());
                if let Some(sign) = chars.next() {
                    self.number_sign = (sign != '{').then_some(sign);
                }
                for (k, c) in chars.take(10).enumerate() {
                    self.digits[k] = c;
                }
            }
            "svgrn" => {
                self.place = None;
                self.roman_double = first.unwrap_or(0) != 0;
                if let Some(sign) = code.first_char() {
                    self.roman_sign = (sign != '{').then_some(sign);
                }
            }
            "kdtxs" | "kdtxe" | "kdtxp" => self.deferred_text(text),
            // [lea;F:I:S~X] the next word is the print page number (pgifmt case 99): F the fill kind (a letter, 'F' when
            // not given), X the fill character (dots 3-6 when not given). With I not 0 no word is taken: the number is the
            // last one and I more, S 'R' reading it as a roman numeral when it is one.
            "lea" => {
                // The notes of the first collection [kdtxpN~X] put on the list go before the print page number.
                if self.placing.is_none() && self.place_notes_at_lea(text) {
                    return;
                }
                self.settle();
                self.flush();
                self.space = false;
                self.place = None;
                if self.capture >= Capture::Head && self.close_capture() {
                    return;
                }
                self.lea_fill = (code.letter(0).unwrap_or('F'), code.first_char().unwrap_or('-'));
                match code.number(1).filter(|&n| n != 0) {
                    Some(more) => {
                        let place = Some(self.last_place);
                        let number: Vec<_> = self.next_print_number(more, code.letter(2) == Some('R')).chars().map(|c| (c, place)).collect();
                        self.print_page(&number);
                    }
                    None => self.lea = true,
                }
            }
            // [pvN~X] the page number N (the page being filled when it has not opened, else the next), with X before it
            // ("{" or a space none) when a text is given (case 0x89).
            "pv" => {
                if let Some(n) = first {
                    if self.opened {
                        self.next_counter = Some(n.max(0) as usize);
                    } else {
                        self.counter = n.max(0) as usize;
                    }
                }
                if code.text.is_some() {
                    self.prefix = code.first_char().filter(|&c| c != ' ' && c != '{');
                }
            }
            // [svlmaN:F], added to later margins ([ind], [hi], [hl]); F 1 adds N to what is there.
            "svlma" => {
                let base = if code.number(1) == Some(1) { self.lma } else { 0 };
                self.lma = base + first.unwrap_or(0);
            }
            // [sknL:M] takes back L (1) of the lines still to be skipped; M more leave out lines of the next skip too.
            "skn" => {
                self.place = None;
                self.pending = (self.pending - first.unwrap_or(1)).max(0) - code.number(1).unwrap_or(0);
            }
            // [sdN] goes on on an odd page (N 1) or an even one (0, or not given).
            "sd" => {
                self.begin();
                self.flush();
                self.clear();
                if self.capture >= Capture::Head && self.close_capture() {
                    return;
                }
                if self.end_if_text() || (first.unwrap_or(0) != 0) == self.odd {
                    return;
                }
                self.break_page();
            }
            // [pmN:C]: N 3 when not given (case 0x71).
            "pm" => {
                self.magazine(first.unwrap_or(3), code.number(1).unwrap_or(-1));
            }
            // [linenumC:A] (case 0xaa) and [svpalS:N] (case 0xb7).
            "linenum" => {
                self.settle();
                self.line_number = Some((first.unwrap_or(-1), code.letter(1).unwrap_or('R')));
            }
            "svpal" => self.svpal = (first.unwrap_or(3), code.number(1).unwrap_or(-3)),
            // [mfcs~X] (case 0xb1) sets the level margins as [hi] would for the levels to its [mfce]: first cell 1,
            // runover two cells past the last level ("exercisenemeth" at most 2 levels, "contents" its own third
            // and seventh values); [mfce] (0xb2) sets them back to [hi1:1] (spec 19 section 10.8).
            "mfcs" => {
                self.mfc_met = true;
                let mut levels = self.mfc_levels;
                let (third, seventh) = match code.text.as_deref().unwrap_or("") {
                    "contents" => (6, 6),
                    "exercisenemeth" => {
                        levels = levels.min(2);
                        (0, 2)
                    }
                    _ => (0, 6),
                };
                self.level_margins(&Code::read(&format!("hi1:{}:{third}:2:0:0:{seventh}:-1:-1:-1:0", levels * 2 + 1)));
            }
            "mfce" => self.level_margins(&Code::read("hi1:1:0:0:0:0:-1:-1:-1:-1:0")),
            // [wlf~X] (case 0xba): the line is filled at its end with style X of the line fill styles (the default
            // style when X is not one of them); [>] marks its fields instead of tabbing.
            "wlf" => {
                self.end_if_text();
                self.flush();
                self.begin();
                let name: String = code.text.iter().flat_map(|x| x.chars()).take(19).collect();
                let (_, cell, fields) = LINE_FILLS.iter().find(|f| f.0 == name).unwrap_or(&LINE_FILLS[0]);
                let c = match *cell as u32 {
                    0x2800..=0x28ff => crate::emboss::NA_CELLS[(*cell as u32 & 0x3f) as usize].to_ascii_lowercase() as char,
                    _ => *cell,
                };
                self.mode = Mode::Left;
                self.next_mode = None;
                self.fill = Some((c, *fields, Vec::new()));
            }
            // [foldsN:W:P...~X] (case 0xa5): N 2 when not given, 0 to (lines - 4) / 2; W 1, 0 to (lines - 4) / N; the
            // fold positions up to the first one not given.
            "folds" => {
                let most = (self.layout.lines as i64 - 4).max(0) / 2;
                let folds = first.unwrap_or(2).clamp(0, most);
                let mut w = self.folds.1 as i64;
                if folds != 0 {
                    w = code.number(1).unwrap_or(1).clamp(0, (self.layout.lines as i64 - 4).max(0) / folds);
                }
                let mut at = [0; 9];
                for (k, p) in at.iter_mut().enumerate() {
                    match code.number(k + 2) {
                        Some(n) => *p = n,
                        None => break,
                    }
                }
                let marker = code.text.iter().flat_map(|x| x.chars()).take(9).collect();
                self.folds = (folds as usize, w as usize, at, marker);
            }
            // [rpsN] (case 0x9b) opens a reference point when none is open; [rpe] (0x9c) keeps it when a word came in
            // it; [svrpt] (0x9d) does nothing here.
            "rps" => {
                if self.ref_open.is_none() {
                    self.ref_open = Some(ReferencePoint { start: self.last_place, value: first.unwrap_or(0), ..Default::default() });
                    self.ref_first = false;
                }
            }
            "rpe" => {
                if let Some(mut r) = self.ref_open.take() {
                    if std::mem::take(&mut self.ref_first) {
                        r.end = self.last_place;
                        self.page_refs.push(r);
                    }
                }
            }
            "svant" => self.anticipatory = first.unwrap_or(0).clamp(0, 3),
            // [<] ends the line, blank or not.
            "<" => {
                self.settle();
                self.begin();
                self.flush();
                self.clear();
                self.interrupt_keep(Formatter::end_line);
            }
            // [l] ends the line before the next word, unless it is at the start of one.
            "l" => {
                self.line_ended = false;
                self.clear();
                self.end_next = true;
            }
            // [p]: the lines a paragraph skips (print 1, braille 0, or [svprg]), at the top of a page too, and its first
            // cell: braille the third, print the first, counted from the edge of the page (or from the left
            // margin when [svprg] says so). A page that fills on the way ends the skip.
            "p" => {
                self.line_ended = false;
                self.begin();
                self.flush();
                self.clear();
                if self.close_capture() {
                    return;
                }
                let (col, skip, from_margin) = self.paragraph;
                self.place = Some(Place::at(col + if from_margin { self.left as i64 } else { 0 }, 'L'));
                if self.end_if_text() {
                    return;
                }
                for _ in 0..skip {
                    if self.end_line() {
                        return;
                    }
                }
            }
            // [cpN:L]: a new page if fewer than N + 1 lines remain, else a new line and L blank lines (braille 1 and 0,
            // print 2 and 1).
            "cp" => {
                self.begin();
                self.flush();
                self.clear();
                if (self.capture >= Capture::Head && self.close_capture()) || self.end_if_text() {
                    return;
                }
                let (need, skip) = if self.layout.braille { (1, 0) } else { (2, 1) };
                if self.fits(first.unwrap_or(need)) {
                    self.pending = self.pending.max(0) + code.number(1).unwrap_or(skip).max(0);
                } else {
                    self.break_page();
                }
            }
            // [skN]: [l], then N lines (none when not given, at most three pages' lines); a negative N goes to the
            // line -N from the page end. [slN]: N lines, the first ending a line with text.
            "sk" | "sl" => {
                self.settle();
                if self.pending > 0 {
                    self.flush();
                }
                self.clear();
                let n = first.unwrap_or(0);
                if name == "sl" {
                    self.line_ended = false;
                } else if self.end_if_text() {
                    self.pending += n.max(0);
                    return;
                }
                let count = if n < 0 { self.page_room() as i64 - self.page.len() as i64 + n } else { n };
                self.pending = (self.pending + count.min(3 * self.layout.lines as i64)).max(0);
            }
            // [stL] to line L of the page.
            "st" => {
                self.line_ended = false;
                self.begin();
                self.flush();
                self.clear();
                self.end_if_text();
                self.pending = first.unwrap_or(1).clamp(1, self.layout.lines as i64) - 1 - self.page.len() as i64;
            }
            // [indP:F:J] a new line at left margin P; J centres the lines from there (C), moves them to the right (R) or
            // lays them at the left (L). [inmP:F:J] the same from the next line on, without ending this one.
            // The reference's [inm] (its case 0x73) only sets the margin and J: lines skipped before it are ended at
            // the next word with the new margin, and the space due, the place given by [p], [fr] or a tab and a
            // heading being read all stay.
            "ind" | "inm" => {
                if name == "ind" {
                    self.begin();
                    self.flush();
                    self.clear();
                    if self.close_capture() {
                        return;
                    }
                }
                self.left = self.margin(first, code.number(1));
                self.next_mode = match code.letter(2) {
                    Some('C') => Some(Mode::Centre),
                    Some('L') => Some(Mode::Left),
                    Some('R') => Some(Mode::Right),
                    // Without a letter the lines go on as they are now.
                    _ => self.next_mode.map(|_| self.mode),
                };
                if name == "ind" {
                    self.reopen = true;
                    self.end_next = true;
                }
            }
            // [ptysN] a new line, runover lines N cells further in (2 when not given); [ptye] a new line, no further in.
            "ptys" | "ptye" => {
                self.begin();
                self.flush();
                self.clear();
                if self.close_capture() {
                    return;
                }
                self.runover_offset = if name == "ptys" { first.unwrap_or(2) } else { 0 };
                self.end_next = true;
            }
            "hi" => self.level_margins(code),
            // [hlN] level N: acts as [l], then the level's margins.
            "hl" => {
                self.line_ended = false;
                self.flush();
                self.clear();
                self.set_level(first);
                self.interrupt_keep(Formatter::end_if_text);
                if self.opened {
                    self.open_line();
                }
            }
            // [svrlbN] keep N lines blank at the bottom of the page.
            "svrlb" => {
                let most = self.layout.lines as i64 - self.head.len() as i64 - i64::from(self.foot.is_some()) - 1;
                self.reserve = first.unwrap_or(0).min(most).max(0) as usize;
                if self.opened && self.page.len() >= self.usable() {
                    self.finish_page();
                }
            }
            // [svprgN:L:M] where paragraphs start and the lines they skip; alone, the document kind's; what is left out
            // stays as it is.
            "svprg" => {
                self.place = None;
                self.paragraph = if code.bare() {
                    paragraph_of(&self.layout)
                } else {
                    let (col, skip, margin) = self.paragraph;
                    (first.unwrap_or(col).max(1), code.number(1).unwrap_or(skip).clamp(0, 50), code.number(2).map_or(margin, |m| m != 0))
                };
                self.paragraph_default = self.paragraph;
            }
            "ki" => self.keep_interrupt = first.unwrap_or(0) != 0,
            // [rmN:O] (case 0x66): O at least 0 is an override margin (at most the line less 4) the line number
            // reserve does not go below, and starts a section of the page for that reserve.
            "rm" => {
                self.right = first.unwrap_or(0).clamp(0, 159) as usize;
                if let Some(o) = code.number(1).filter(|&o| o >= 0) {
                    let o = o.min(self.layout.cells as i64 - 4).max(0) as usize;
                    self.override_margin = o;
                    self.room_section += 1;
                    self.number_room = self.room_lookup(o);
                }
            }
            // [svsblN]: N blank lines after every line (1 when not given), at most (lines - 4) / 2.
            "svsbl" => {
                let most = (self.layout.lines as i64 - self.reserve as i64 - 4).max(0) / 2;
                self.blank_between = first.unwrap_or(1).clamp(0, most) as usize;
            }
            // [pgN~X] ends the page, a page with nothing on it too; the next one is numbered N, with X before its number.
            // [top] does so once the page has been started.
            "pg" | "top" => {
                self.line_ended = false;
                if name == "top" && !self.opened {
                    return;
                }
                self.begin();
                self.flush();
                self.begin();
                self.clear();
                self.keep_depth = 0;
                if self.capture >= Capture::Head && self.close_capture() {
                    return;
                }
                if name == "pg" {
                    if let Some(n) = first {
                        self.next_counter = Some(n.max(0) as usize);
                    }
                }
                self.break_page();
                if name == "pg" && code.text.is_some() {
                    self.prefix = code.first_char().filter(|&c| c != ' ' && c != '{');
                }
            }
            // [svpnpA:B:C:D] where page numbers go, A on odd and B on even pages (0 none, 1 upper left, 2 upper right,
            // 3 lower left, 4 lower right), and print page numbers, C and D; alone, lower right on both and upper right.
            // A page keeps the corners it opened with.
            "svpnp" => {
                let value = |k: usize| code.number(k).unwrap_or(0).clamp(0, 4);
                let (odd, even, p_odd, p_even) = if first.is_none() { (4, 4, 2, 2) } else { (value(0), value(1), value(2), value(3)) };
                let corner = |v: i64| Corner::from_code(v as u32);
                self.numbers_odd = corner(odd);
                self.numbers_even = corner(even);
                // A print position equal to the braille one on the same pages is off.
                self.print_odd = corner(if p_odd == odd { 0 } else { p_odd });
                self.print_even = corner(if p_even == even { 0 } else { p_even });
            }
            // [svpfdN] the first page whose number is shown.
            "svpfd" => self.first_number_shown = first.unwrap_or(1).max(1) as usize,
            // [pntr] roman and [pnta] arabic page numbers, from the next number taken (case 0x76, 0x77).
            "pntr" => self.roman = true,
            "pnta" => self.roman = false,
            // [remw] drops the next word; [lec], [mec], [meg], [med] take it (cases 100, 0x78, 0x82, 0x83, 0xb8).
            "remw" | "lec" | "mec" | "meg" | "med" => {
                self.settle();
                self.next_word = Some(match name {
                    "remw" => 'r',
                    "lec" => 'l',
                    "mec" => 'c',
                    "meg" => 'g',
                    _ => 'd',
                });
                self.place = None;
            }
            // [led] ends the print page number (case 0x7f): none is shown from then.
            "led" => self.print_number = None,
            // [vcsD:N] vertical centering, N of D parts of a page's free lines above its text (D 2, N 1, N at most
            // D); [vce] ends it (cases 0xa8, 0xa7).
            "vcs" => {
                let den = first.unwrap_or(2).max(1) as usize;
                let num = (code.number(1).unwrap_or(1).max(1) as usize).min(den);
                self.vcenter = Some((num, den));
            }
            "vce" => self.vcenter = None,
            // [svlesN:M:L:P] the print page line (N 0 American, 1 British), continuation letters (M 1 none), the bottom
            // tolerance L and where the text after the line starts (P 0, 1, 2); alone, the file's values 0:0:2:0
            // (case 0x8a: N and M 0..1, L 0..4, P 0..2; a value not given stays).
            "svles" => {
                if code.bare() {
                    self.leaf = (false, false, 2, 0);
                }
                if let Some(v) = first {
                    self.leaf.0 = v >= 1;
                }
                if let Some(v) = code.number(1) {
                    self.leaf.1 = v >= 1;
                }
                if let Some(v) = code.number(2) {
                    self.leaf.2 = v.clamp(0, 4) as usize;
                }
                if let Some(v) = code.number(3) {
                    self.leaf.3 = v.clamp(0, 2);
                }
            }
            // [kps] ... [kpe] keep a block together on a page (new lines at both ends); [kbs] ... [kbe] the same within
            // a line, [kbs1] with the whole of the line it starts on (spec 19 7.4).
            "kps" | "kbs" => {
                self.flush();
                self.place = None;
                if name == "kps" {
                    self.space = false;
                }
                if self.capture >= Capture::Head && self.close_capture() {
                    return;
                }
                if name == "kps" && self.end_if_text() {
                    return;
                }
                self.open_keep(name == "kbs" && first == Some(1));
            }
            // [kpeL:M] (or [kbe]; [kpf] closing every block): the block keeps L lines after it on its page, and a
            // block opened within M lines is kept with it.
            "kpe" | "kbe" | "kpf" => {
                self.begin();
                self.flush();
                self.begin();
                if name != "kbe" {
                    self.clear();
                    if self.capture >= Capture::Head && self.close_capture() {
                        return;
                    }
                }
                if name == "kpf" {
                    self.keep_depth = self.keep_depth.min(1);
                }
                if self.keep_depth == 1 {
                    let (mut l, mut m) = (first.unwrap_or(0), code.number(1).unwrap_or(0));
                    if !self.text && l > 0 {
                        l -= 1;
                        m -= 1;
                    }
                    let m = m.min(l);
                    // With no lines asked for, the lines an earlier block keeps blocks with it for stand.
                    if l > 0 {
                        if self.lines_after() < l {
                            self.break_page();
                            return;
                        }
                        self.attach = if m < 1 { 0 } else { self.page.len() + 1 + m as usize };
                    }
                }
                self.keep_depth = self.keep_depth.saturating_sub(1);
                if name != "kbe" || self.end_next {
                    self.end_if_text();
                }
            }
            // [scL:M:N:P] skips lines by what is above, when none are to be skipped already: L (1 when not given) after a
            // line with text; M (L when not given) after a print page change line; N (L when not given) after a running
            // head or at the top of a page that carries one; P (0 when not given) after a blank line or at the top of a
            // page. A negative number goes to that line from the page end.
            "sc" => {
                self.clear();
                self.end_next = true;
                if self.pending > 0 {
                    return;
                }
                let l = first.unwrap_or(1);
                let (leaf, after_head, after_blank) = (code.number(1).unwrap_or(l), code.number(2).unwrap_or(l), code.number(3).unwrap_or(0));
                let has_head = |pages: i64| !self.head.is_empty() && pages != 0;
                let next_pages = [2, 1][usize::from(!self.odd)];
                let mut count = if !self.opened {
                    if has_head(1) && self.on_this_page(self.head_pages) { after_head } else { after_blank }
                } else if !self.text {
                    match self.above {
                        Above::Leaf => leaf,
                        Above::Head => after_head,
                        Above::Blank => after_blank,
                        Above::Text => l,
                    }
                } else if self.lines_after() < 1 {
                    if has_head(1) && (self.head_pages == 3 || self.head_pages == next_pages) { after_head } else { after_blank }
                } else if self.leaf_line {
                    leaf
                } else {
                    l
                };
                if count > 0 {
                    count = (count + i64::from(self.text)).min(3 * self.layout.lines as i64);
                } else if count < 0 {
                    count += self.lines_after() + i64::from(!self.text);
                }
                self.pending = (self.pending + count).max(0);
            }
            // [tls] ... [tle] the running head, [rfs] ... [rfe] the running foot: the line ends, the old one is
            // cleared and the words are captured (spec 19 7.1, 7.2).
            "tls" | "rfs" => {
                self.close_capture();
                self.clear();
                self.end_if_text();
                if name == "tls" {
                    self.head.clear();
                    self.take_running(Capture::Head, Mode::Head);
                } else {
                    self.foot = None;
                    self.take_running(Capture::Foot, Mode::Foot);
                }
            }
            "tle" | "rfe" => {
                self.clear();
                let foot = self.capture == Capture::Foot;
                if self.capture < Capture::Head {
                    return;
                }
                self.close_capture();
                // On this page too, when its text has not come to the foot's line.
                if foot && self.foot.is_some() && self.opened && self.on_this_page(self.foot_pages) && self.page.len() + 2 < self.usable() {
                    self.page_foot = self.foot.clone();
                }
            }
            "tld" => self.head.clear(),
            // [rfd] no foot from here, on this page too when its text has not come to the foot's line.
            "rfd" => {
                self.foot = None;
                if self.page.len() + 2 < self.usable() {
                    self.page_foot = None;
                }
            }
            "svrhp" => self.head_pages = first.unwrap_or(3).clamp(0, 3),
            "svrfp" => self.foot_pages = first.unwrap_or(3).clamp(0, 3),
            "svrhs" => self.head_side = Side::read(code, self.layout.cells),
            "svrfs" => self.foot_side = Side::read(code, self.layout.cells),
            // [hdsN:L] ... [hde] a centred heading: on a new page when fewer than N + 1 lines remain (braille 1, print 2),
            // else after L blank lines (braille 0, print 1).
            "hds" => {
                self.begin();
                if self.pending > 0 {
                    self.flush();
                }
                self.clear();
                if self.close_capture() {
                    return;
                }
                self.capture = Capture::Heading;
                let full = self.end_if_text();
                self.mode = Mode::Centre;
                self.next_mode = None;
                if full {
                    return;
                }
                self.open_line();
                let (need, skip) = if self.layout.braille { (1, 0) } else { (2, 1) };
                if self.fits(first.unwrap_or(need)) {
                    self.pending += code.number(1).unwrap_or(skip);
                } else {
                    self.break_page();
                }
            }
            "hde" => {
                self.clear();
                self.close_capture();
            }
            // A music file (bc_core::music), which is not translated: only the line ends (engine case 0xa6).
            "music" => {
                self.end_if_text();
            }
            _ => {}
        }
    }

    /// Whether `need` lines are left after the pen's, or the text is in a keep block, which moves whole.
    fn fits(&self, need: i64) -> bool {
        need == 0 || need <= self.lines_after() || self.keep_depth > 0
    }

    /// The cell a tab code names: -1 is the middle of the line.
    fn cell(&self, n: i64) -> i64 {
        if n == -1 {
            (self.layout.cells as i64 + 1) / 2
        } else {
            n
        }
    }

    /// The fill character of a code's text: the first, or the second of two in a print document.
    fn fill_char(&self, code: &Code) -> char {
        let second = if self.layout.braille { None } else { code.text.as_ref().and_then(|x| x.chars().nth(1)) };
        second.or(code.first_char()).unwrap_or(' ')
    }

    /// [hiL:V:R:I:J:K:M:N:O:P:Q:S:T:U] level margins, level 1 at once (spec 19 7.3): L and V the first cells
    /// (1-based) of a level-1 first line and runover line, R its right margin, I J K the increments per level,
    /// M the most levels, N O P limits; with Q not 0, L and V are added to the cell of the first character of
    /// the line above (Q 1: the nearest line with text; else the line just above, 0 when blank) and the
    /// [svlma] adjustment is left out; S, T and U are the [p] settings (start cell, lines skipped, from the
    /// margin), those of [svprg] when not given.
    fn level_margins(&mut self, code: &Code) {
        self.line_ended = false;
        // Lines waiting to be skipped end the line too: a line end before them would be one line more.
        if self.pending == 0 {
            if self.fill.is_some() {
                self.end_line();
            }
            self.settle();
        }
        self.begin();
        self.flush();
        self.clear();
        if self.close_capture() {
            return;
        }
        let get = |k: usize, default: i64| code.number(k).unwrap_or(default);
        let cells = self.layout.cells.saturating_sub(1) as i64;
        let relative = get(10, 0);
        let base = if relative != 0 { self.above_cell(relative == 1) } else { -1 };
        let l = (get(0, 1) + base).clamp(0, cells);
        let v = (get(1, 1) + base).clamp(0, cells);
        let right = get(2, 0).clamp(0, 159);
        self.levels = [l, v, right, get(3, 0), get(4, 0), get(5, 0), get(6, -1), get(7, -1), get(8, -1), get(9, -1)];
        self.level = 1;
        self.left = if relative != 0 { l } else { (l + self.lma).clamp(0, cells) } as usize;
        self.runover_offset = v - l;
        self.right = right as usize;
        let (col, skip, margin) = self.paragraph_default;
        self.paragraph = (get(11, col), get(12, skip), code.number(13).map_or(margin, |m| m != 0));
        self.reopen = true;
        self.end_next = true;
    }

    /// The print page number `more` after the last one ([lea] with an increment): a roman numeral when `roman` and the
    /// number ends in one, else the digits it ends in (ordinary digits; in braille the letters j a ... i, or the
    /// lower-cell signs); "2" when there is no last one.
    fn next_print_number(&self, more: i64, roman: bool) -> String {
        let last: Vec<char> = self.print_number.iter().flat_map(|n| n.trim().chars()).collect();
        if last.is_empty() {
            return if self.layout.braille { "#b" } else { "2" }.to_string();
        }
        if roman {
            for at in 0..last.len() {
                let numeral: String = last[at..].iter().collect();
                let lower = numeral.to_lowercase();
                if let Some(n) = (1..=3999).find(|&n| roman_numeral(n) == lower) {
                    let next = roman_numeral((n as i64 + more).max(0) as usize);
                    let next = if last[at].is_uppercase() { next.to_uppercase() } else { next };
                    return last[..at].iter().collect::<String>() + &next;
                }
            }
        }
        let sets: &[&str] = if self.layout.braille { &["0123456789", "jabcdefghi", "#*<%?:$]\\["] } else { &["0123456789"] };
        for digits in sets {
            let digits: Vec<char> = digits.chars().collect();
            let value = |c: &char| digits.iter().position(|d| d == c);
            let from = last.iter().rposition(|c| value(c).is_none()).map_or(0, |k| k + 1);
            if from == last.len() {
                continue;
            }
            let n = last[from..].iter().fold(0i64, |n, c| n.saturating_mul(10).saturating_add(value(c).unwrap_or(0) as i64));
            let next = (n + more).max(0).to_string();
            let next = next.chars().map(|d| digits[d.to_digit(10).unwrap_or(0) as usize]);
            return last[..from].iter().copied().chain(next).collect();
        }
        last.into_iter().collect()
    }

    /// Lays out one piece; `word` is the word being collected.
    fn step(&mut self, p: &Piece, word: &mut Vec<(char, Option<usize>)>) {
        if self.table.is_some() {
            match p {
                Piece::Char(..) | Piece::Space if self.hidden => {}
                Piece::Space if self.group => self.table_step(&Piece::Char(' ', self.last_place)),
                _ => {
                    if let Piece::Code(code) = p {
                        match &code[..name_end(code)] {
                            "vss" => self.hidden = true,
                            "vse" => self.hidden = false,
                            _ if ends_word(code) => {
                                self.group = false;
                                self.hidden = false;
                            }
                            _ => self.group |= code.starts_with(':'),
                        }
                    }
                    self.table_step(p);
                }
            }
            return;
        }
        match p {
            Piece::Char(c, at) => {
                if self.hidden {
                    return;
                }
                // A word takes the word-break mode in force at its first cell.
                if word.is_empty() {
                    self.word_break = self.wb_running;
                }
                word.push((if *c == '\u{a0}' { ' ' } else { *c }, Some(*at)))
            }
            // A space ends a word; before the word's first letter, and between [:] and [;], it is a cell of it.
            Piece::Space => {
                if self.hidden {
                } else if word.iter().all(|c| c.0 == ' ') || (self.group && word.len() < 160) {
                    if word.is_empty() {
                        self.word_break = self.wb_running;
                    }
                    word.push((' ', Some(self.last_place)));
                    // The place is the cell's, not the pen's.
                    let at = self.last_place;
                    self.word_marks.retain(|m| m.0 != at);
                    self.waiting.retain(|&m| m != at);
                    self.line.marks = self.line.marks.iter().filter(|m| m.0 != at).collect();
                } else {
                    // A word a code took, or a line number, leaves the space due before the next word as it was.
                    if self.word(&std::mem::take(word)) {
                        self.space = true;
                    }
                }
            }
            Piece::Code(text) => {
                let code = Code::read(text);
                match code.name.as_str() {
                    _ if text.starts_with(':') => self.group = true,
                    "vss" => self.hidden = true,
                    "vse" => self.hidden = false,
                    _ => {}
                }
                // The word-break mode in force from here: [wb-no] none, [wb-cb] computer braille (as [wb-no] on a
                // line narrower than five cells), [wb] normal; before a word's first cell it is that word's mode too.
                // [wbP] is also the cells before an automaton hyphenation break (P - 1; the table's when not given).
                if let Some(m) = wb_mode(&code.name, self.layout.cells) {
                    self.wb_running = m;
                    if word.is_empty() {
                        self.word_break = m;
                    }
                    if code.name == "wb" {
                        self.wb_min = code.number(0).map_or(-1, |p| p - 1);
                    }
                }
                // A code that is the translator's, or none, does nothing here: the word goes on over it.
                if !ends_word(text) {
                    return;
                }
                self.group = false;
                self.hidden = false;
                if !word.is_empty() {
                    self.word(&std::mem::take(word));
                }
                self.code(text, &code);
            }
            Piece::Mark(pos) => {
                self.last_place = *pos;
                if !word.is_empty() {
                    self.word_marks.push((*pos, word.len()));
                } else {
                    self.mark(*pos);
                }
            }
            // A marked hyphenation break (U+001D, the old assisted-hyphen code): the word may break after the cell
            // before it (spec 36 section 3).
            Piece::Break => {
                if let Some(k) = word.len().checked_sub(1) {
                    self.word_breaks.push(k);
                }
            }
        }
    }

    /// The formatter as it stands with every document place in it moved by `map`; None when a place has nowhere to
    /// go (it was in the text an edit replaced).
    fn moved(&self, map: &impl Fn(usize) -> Option<usize>, piece: &impl Fn(usize) -> Option<usize>) -> Option<Formatter> {
        // Kept states have no pages, so the copy is small.
        let mut f = self.clone();
        f.pages = Vec::new();
        // Deferred notes hold piece numbers.
        for n in &mut f.notes {
            n.start = piece(n.start)?;
            n.end = piece(n.end)?;
        }
        if let Some((_, _, hi, back, _)) = &mut f.placing {
            *hi = piece(*hi)?;
            *back = piece(*back)?;
        }
        for line in f.page.iter_mut().chain(std::iter::once(&mut f.line)) {
            move_line(line, map)?;
        }
        if let Some(s) = f.page_start {
            f.page_start = Some(map(s)?);
        }
        f.last_start = map(f.last_start)?;
        f.last_place = map(f.last_place).unwrap_or(f.last_place);
        if let Some(r) = &mut f.ref_open {
            r.start = map(r.start)?;
        }
        for r in &mut f.page_refs {
            r.start = map(r.start)?;
            r.end = map(r.end)?;
        }
        for t in &mut f.page_tables {
            t.move_places(map)?;
        }
        for p in &mut f.waiting {
            *p = map(*p)?;
        }
        f.body_marks.map_places(map)?;
        for l in &mut f.labels {
            l.1 = map(l.1)?;
        }
        for m in &mut f.word_marks {
            m.0 = map(m.0)?;
        }
        Some(f)
    }

    /// The formatter with no pages, to keep beside the pages it has made.
    fn snapshot(&mut self) -> Formatter {
        let pages = std::mem::take(&mut self.pages);
        let copy = Formatter { piece_at: 0, note_end: 0, ..self.clone() };
        self.pages = pages;
        copy
    }

    /// Lays out `pieces` from piece `from`, `word` being the word collected so far. After each piece that finished a
    /// page, the state is kept in `checkpoints`; with `join`, a state that matches the old layout's at the same page
    /// past the edit takes the old layout's later pages and stops.
    fn run_from(
        mut self,
        pieces: &Pieces,
        from: usize,
        mut word: Vec<(char, Option<usize>)>,
        checkpoints: &mut Vec<Checkpoint>,
        mut join: Option<Join>,
    ) -> Vec<Page> {
        let mut made = self.pages.len();
        // Where the page being filled started, to lay it out again when it fills inside a keep block.
        let mut page_from = (from, self.snapshot(), word.clone(), made);
        let mut retry = Retry::default();
        let mut i = from;
        loop {
        while i < pieces.len() {
            if self.keep_stop == Some(i) {
                // The second pass of a page ends it before its keep block, which goes to the next page (after the word
                // the block's code ended).
                self.keep_stop = None;
                if !word.is_empty() {
                    self.word(&std::mem::take(&mut word));
                }
                self.flush();
                self.break_page();
            }
            let mut piece = pieces.get(i);
            // Mathematics shows its signs in print (math.rs).
            if !self.layout.braille && !self.hidden {
                match &mut piece {
                    Piece::Code(code) => {
                        let before = word.last().map(|c| c.0);
                        let ahead = &mut |n: usize| (i + 1 + n < pieces.len()).then(|| pieces.get(i + 1 + n));
                        for c in self.signs.code(code, before, ahead).unwrap_or_default().chars() {
                            self.step(&Piece::Char(c, self.last_place), &mut word);
                        }
                    }
                    Piece::Char(c, _) => *c = self.signs.character(*c),
                    _ => {}
                }
            }
            if let Piece::Code(c) = &piece {
                if &c[..name_end(c)] == "mfcs" {
                    self.mfc_levels = mfc_levels(pieces, i + 1);
                }
                if c.starts_with("kdtxs") {
                    self.note_end = note_end(pieces, i + 1);
                }
            }
            self.piece_at = i;
            if self.mfc_met && !word.is_empty() && matches!(piece, Piece::Space | Piece::Code(_)) {
                self.next_right_word = right_word_after(pieces, i);
            }
            if self.word_break == 2 && !word.is_empty() {
                let ends = match &piece {
                    Piece::Space => true,
                    Piece::Code(c) => ends_word(c),
                    _ => false,
                };
                if ends {
                    self.cb_ahead = Some(cb_scan(pieces, i, self.wb_running, self.layout.cells));
                }
            }
            self.step(&piece, &mut word);
            if std::mem::take(&mut self.keep_opened) {
                self.keep_start = Some(i);
            }
            i += 1;
            if let Some(to) = self.jump.take() {
                // Deferred text: reading goes on elsewhere (the word in progress ends first).
                if !word.is_empty() {
                    self.word(&std::mem::take(&mut word));
                }
                i = to;
            }
            let restart = if std::mem::take(&mut self.room_restart) {
                retry.rooms = Some(std::mem::take(&mut self.room_table));
                true
            } else if self.pages.len() == made {
                continue;
            } else if let Some((block, need)) = self.keep_overflow.take() {
                // A [kbs1] block takes the line it starts on with it; another begins where its code stands.
                retry.keep = Some((need, (need == 0).then_some(block)));
                true
            } else if std::mem::take(&mut self.head_overflow) {
                retry.head = Some(self.head.len());
                true
            } else if let Some(skip) = self.center_overflow.take() {
                retry.center = Some(skip);
                true
            } else {
                false
            };
            if restart && retry.again() {
                (i, self, word, made) = retry.start(&page_from, std::mem::take(&mut self.pages));
                continue;
            }
            retry = Retry::default();
            made = self.pages.len();
            let at = i;
            page_from = (at, self.snapshot(), word.clone(), made);
            checkpoints.push(Checkpoint { piece: at, read: pieces.furthest.get(), pages: made, state: self.snapshot(), word: word.clone() });
            if let Some(j) = &mut join {
                if let Some(tail) = j.try_join(at, made, &self.snapshot(), &word) {
                    let mut pages = self.pages;
                    pages.extend(tail.0);
                    checkpoints.extend(tail.1);
                    return pages;
                }
            }
        }
        // The last page closes in `end`: when its anticipatory head changed its line count, it is laid out again.
        let (pages, head, center) = self.end(word);
        if head.is_none() && center.is_none() || !retry.again() {
            return pages;
        }
        if head.is_some() {
            retry.head = head;
        } else {
            retry.center = center;
        }
        (i, self, word, made) = retry.start(&page_from, pages);
        join = None;
        }
    }

    /// Lays out the last word and what is still open, and gives the pages, with the head's line count when the last
    /// page's anticipatory head changed it (Formatter::run_from lays that page out again).
    fn end(mut self, word: Vec<(char, Option<usize>)>) -> (Vec<Page>, Option<usize>, Option<usize>) {
        // A table without [htbe] runs to the end of the document (spec 35 1.3).
        if let Some(end) = self.table.as_ref().map(|t| t.last_mark().map_or(0, |m| m + 1)) {
            self.lay_table(end);
        }
        if !word.is_empty() {
            self.word(&word);
        }
        self.close_capture();
        // Lines still to be skipped are not written; the places that wait for a line end stand on the next line.
        self.pending = 0;
        if !self.waiting.is_empty() {
            self.settle();
        }
        self.release();
        // A line holding only marks is kept too (the end of a document whose last line is empty), but never so as to
        // start a page: marks do not change the pages. On a page not yet started they go on the last line before it.
        let started = self.opened && self.page.len() > self.head_rows;
        if !self.text && self.fill.is_none() && !started && !self.pages.is_empty() {
            self.page.clear();
            let marks = std::mem::take(&mut self.line.marks);
            // The last line of the last page that has text (or the page's first line).
            if let Some(page) = self.pages.last_mut() {
                let at = page.lines.iter().rposition(|l| l.sources.any()).unwrap_or(0);
                if let Some(last) = page.lines.get_mut(at) {
                    let col = last.text.chars().count();
                    last.marks.extend(marks.iter().map(|(pos, _)| (pos, col)));
                }
            }
        }
        if self.text || self.fill.is_some() || !self.line.marks.is_empty() {
            self.end_line();
        }
        if !self.page.is_empty() || self.pages.is_empty() {
            self.finish_page();
        }
        let change = std::mem::take(&mut self.head_overflow).then(|| self.head.len());
        let center = self.center_overflow.take();
        (self.pages, change, center)
    }
}

/// What the passes over a page so far found out for the next one: a page is laid out again when it fills inside a keep
/// block (the lines to keep free at its end, or the piece it stops before), when its anticipatory head changed its
/// line count, when its text is centred down the page (the blank lines on top), and when a line number needs more room.
#[derive(Debug, Default)]
struct Retry {
    keep: Option<(usize, Option<usize>)>,
    head: Option<usize>,
    center: Option<usize>,
    rooms: Option<Vec<((usize, usize), usize)>>,
    passes: usize,
}

impl Retry {
    /// Counts one more pass; false when the page has had enough and stays as it is (a section of line numbers may ask
    /// for more room again and again as wider ones come).
    fn again(&mut self) -> bool {
        self.passes += 1;
        self.passes <= 100
    }

    /// The piece, state, word and page count to start the page from again, `pages` being those made.
    fn start(&self, from: &PageStart, mut pages: Vec<Page>) -> PageStart {
        let (at, state, word, made) = from.clone();
        pages.truncate(made);
        let mut f = Formatter { pages, ..state };
        if let Some((need, stop)) = self.keep {
            f.retried = true;
            f.keep_reserve = need;
            f.keep_stop = stop;
        }
        if self.head.is_some() {
            f.head_reserve = self.head;
            f.head_retried = true;
        }
        if self.center.is_some() {
            f.center_top = self.center;
            f.center_done = true;
        }
        if let Some(rooms) = &self.rooms {
            f.room_table = rooms.clone();
        }
        (at, f, word, made)
    }
}

/// The piece, state, word being collected and count of pages made where a page starts.
type PageStart = (usize, Formatter, Vec<(char, Option<usize>)>, usize);

/// The codes with a formatter number in the code list (dolcn.xml): each ends the word before it. The others are the
/// translator's, and a word goes on over them.
const LAYOUT_CODES: [&str; 92] = [
    "#", "<", ">", "byw", "cp", "ctb", "folds", "fr", "gd", "hde", "hds", "hi", "hl", "htbce", "htbcs", "htbe", "htbfmt",
    "htbs", "ifbrl", "ifprt", "ind", "inm", "kbe", "kbs", "kdtxe", "kdtxp", "kdtxs", "ki", "kpe", "kpf", "kps", "l", "lea",
    "lec", "led", "lg", "linenum", "lpr", "lps", "mec", "med", "meg", "mfce", "mfcs", "music", "p", "pg", "pi", "pm",
    "pnta", "pntr", "ptye", "ptys", "pv", "remw", "rfd", "rfe", "rfs", "rm", "rpe", "rps", "run", "sc", "sd", "sk", "skn",
    "sl", "st", "stb", "svant", "svcbh", "svdac", "svgan", "svgrn", "svles", "svlma", "svmts", "svpal", "svpfd", "svpnp",
    "svprg", "svrfp", "svrfs", "svrhp", "svrhs", "svrlb", "svrpt", "svsbl", "taa", "tab", "tas", "tld",
];

/// Whether a code ends the word before it: a formatter code, and [;], the end of a group.
fn ends_word(code: &str) -> bool {
    let name = &code[..name_end(code)];
    LAYOUT_CODES.contains(&name) || matches!(name, ";" | "tle" | "tls" | "top" | "vce" | "vcs" | "wlf")
        // ";" and ":" are where a name ends.
        || code.starts_with(';')
}

/// Lays out a document (in the editor's form) into pages, with the document's styles.
pub fn format(doc: &Shown, layout: &Layout, styles: Option<&StyleTable>) -> Vec<Page> {
    format_traced(doc, layout, styles).0
}

/// Moves every document place on a line by `map`; None when one has nowhere to go.
fn move_line(line: &mut Line, map: &impl Fn(usize) -> Option<usize>) -> Option<()> {
    line.sources.map_places(map)?;
    line.marks.map_places(map)
}

/// The formatter's state after the piece that finished a page: the piece to go on from, the furthest piece read so far
/// (a page can end early for a block further on that does not fit), the pages made, the state and the word being
/// collected.
#[derive(Debug, Clone)]
struct Checkpoint {
    piece: usize,
    read: usize,
    pages: usize,
    state: Formatter,
    word: Vec<(char, Option<usize>)>,
}

/// What a layout keeps so that it can be laid out again after an edit from the page the edit is on (spec 27 5d: the
/// reference drops its pages from the edit on and lays them out again; the ones before are kept).
#[derive(Debug, Clone, Default)]
pub struct Trail {
    pieces: Pieces,
    checkpoints: Vec<Checkpoint>,
    layout: Option<Layout>,
}

/// The old layout's pages and states after the edit, to take over once the new layout comes to the same state at
/// the same page.
struct Join {
    /// The first piece the edit changed; where the pieces after the edit start, in the new pieces; the new index less the
    /// old one.
    same_before: usize,
    same_from: usize,
    shift: isize,
    /// The old pages from `base` on, and the old checkpoints after the restart.
    base: usize,
    pages: Vec<Page>,
    checkpoints: Vec<Checkpoint>,
    total_pages: usize,
    map: Box<dyn Fn(usize) -> Option<usize>>,
}

impl Join {
    /// When the new layout, at piece `at` with `made` pages, stands where the old one stood: the old pages after
    /// `made` and the old checkpoints after it, moved into the new document.
    fn try_join(
        &mut self,
        at: usize,
        made: usize,
        state: &Formatter,
        word: &[(char, Option<usize>)],
    ) -> Option<(Vec<Page>, Vec<Checkpoint>)> {
        // Only past the edit, and not at the old layout's last page (the end of the layout can still change it).
        if at < self.same_from || made >= self.total_pages {
            return None;
        }
        // A deferred note the edit is in may still be laid on a later page.
        if state.notes.iter().any(|n| n.start < self.same_from && n.end > self.same_before) {
            return None;
        }
        let k = self.checkpoints.iter().position(|c| c.pages == made)?;
        let old = &self.checkpoints[k];
        if old.piece as isize + self.shift != at as isize {
            return None;
        }
        let map = &self.map;
        let (before, from, shift) = (self.same_before, self.same_from as isize - self.shift, self.shift);
        let piece = |i: usize| match i as isize {
            _ if i <= before => Some(i),
            k if k >= from => Some((k + shift) as usize),
            _ => None,
        };
        if old.state.moved(map, &piece).as_ref() != Some(state) {
            return None;
        }
        let old_word: Option<Vec<_>> = old.word.iter().map(|&(c, s)| Some((c, match s {
            Some(s) => Some(map(s)?),
            None => None,
        }))).collect();
        if old_word.as_deref() != Some(word) {
            return None;
        }
        // The old pages are used up from here: when a place in them has nowhere to go, there is no second try.
        self.total_pages = 0;
        let mut pages: Vec<Page> = self.pages.split_off(made - self.base);
        for page in &mut pages {
            page.start = map(page.start)?;
            for line in &mut page.lines {
                move_line(line, map)?;
            }
            for l in &mut page.print_labels {
                l.1 = map(l.1)?;
            }
            for t in &mut page.tables {
                t.move_places(map)?;
            }
            for r in &mut page.references {
                r.start = map(r.start)?;
                r.end = map(r.end)?;
            }
        }
        let mut later = self.checkpoints.split_off(k + 1);
        for c in &mut later {
            c.piece = (c.piece as isize + self.shift) as usize;
            c.read = (c.read as isize + self.shift) as usize;
            c.state = c.state.moved(map, &piece)?;
            for w in c.word.iter_mut() {
                if let Some(s) = w.1 {
                    w.1 = Some(map(s)?);
                }
            }
        }
        Some((pages, later))
    }
}

/// Whether document place `p` is inside a code (`codes` in order).
fn in_code(codes: &[(usize, usize)], p: usize) -> bool {
    let k = codes.partition_point(|c| c.0 <= p);
    k > 0 && p < codes[k - 1].1
}

/// The index of the first piece at or after document place `pos`; a piece with no place of its own (a code, a
/// space) counts at the place of the piece before it.
fn first_at(pieces: &Pieces, pos: usize) -> usize {
    let key = |mut i: usize| loop {
        match pieces.place(i) {
            Some(at) => return at,
            None if i == 0 => return 0,
            None => i -= 1,
        }
    };
    let (mut lo, mut hi) = (0, pieces.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if key(mid) < pos {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Lays out a document and keeps what lets it be laid out again quickly after an edit (reformat).
pub fn format_traced(doc: &Shown, layout: &Layout, styles: Option<&StyleTable>) -> (Vec<Page>, Trail) {
    let pieces = pieces(doc, styles, initial(styles), false);
    let mut checkpoints = Vec::new();
    let pages = Formatter::new(layout).run_from(&pieces, 0, Vec::new(), &mut checkpoints, None);
    (pages, Trail { pieces, checkpoints, layout: Some(layout.clone()) })
}

/// Lays a document out again after an edit replaced its places `from` to `old_to` with what is now `from` to
/// `new_to`: from the last page finished before the edit, the pages before it kept, and stopping at the first page
/// after the edit where the layout stands as it stood before, the old pages after it kept with their places moved.
/// The result is the same as format gives.
pub fn reformat(
    pages: Vec<Page>,
    trail: Trail,
    doc: &Shown,
    layout: &Layout,
    styles: Option<&StyleTable>,
    from: usize,
    old_to: usize,
    new_to: usize,
) -> (Vec<Page>, Trail) {
    if trail.layout.as_ref() != Some(layout) || trail.pieces.is_empty() {
        return format_traced(doc, layout, styles);
    }
    let delta = new_to as isize - old_to as isize;
    // Only the stretch around the edit is cut into pieces again: from the last plain letter before the edit (the
    // same letter in the old text) to the first plain letter at or after its end. A letter's piece does not depend
    // on what came before it, so the pieces before and after that stretch are the old ones (those after it with
    // their places moved).
    let len = doc.text.chars().count();
    let plain = |c: char, p: usize| c != ' ' && c != '\n' && !in_code(&doc.codes, p);
    let lo = from.saturating_sub(64);
    let before = |lo: usize| {
        doc.text.chars().enumerate().skip(lo).take(from - lo).filter(|&(p, c)| plain(c, p)).last().map(|(p, _)| p)
    };
    let start = before(lo).or_else(|| before(0)).unwrap_or(0);
    let end = doc.text.chars().enumerate().skip(new_to).find(|&(p, c)| plain(c, p)).map_or(len, |(p, _)| p);
    let mut old = trail.pieces;
    let cut_from = if start == 0 { 0 } else { first_at(&old, start) };
    let cut_to = if end == len { old.len() } else { first_at(&old, (end as isize - delta) as usize) };
    let in_table = ["htb", "HTB"].iter().any(|t| doc.text.contains(t))
        && doc.codes.iter().zip(doc.code_names()).take_while(|(c, _)| c.1 <= start).filter_map(|(_, name)| table_edge(&name.to_lowercase())).last().unwrap_or(false);
    let before = if start == 0 { initial(styles) } else { Pieces::default() };
    let mut mid = pieces(&doc.slice(start, end), styles, before, in_table);
    // A table begun or ended by the edit changes the pieces after it.
    let edge = |p: Piece| matches!(p, Piece::Code(c) if table_edge(&c).is_some());
    if mid.iter().any(edge) || (cut_from..cut_to).any(|k| edge(old.get(k))) {
        return format_traced(doc, layout, styles);
    }
    if end < len {
        mid.pop();
    }
    mid.shift_places(0, start as isize);
    let mid_len = mid.len();
    old.splice(cut_from..cut_to, &mid);
    if delta != 0 {
        old.shift_places(cut_from + mid_len, delta);
    }
    let new = old;
    let same_before = cut_from;
    let same_from = cut_from + mid_len;
    let shift = mid_len as isize - (cut_to - cut_from) as isize;
    let map = move |p: usize| -> Option<usize> {
        if p < from {
            Some(p)
        } else if p >= old_to {
            Some((p as isize + delta) as usize)
        } else {
            None
        }
    };
    // The last state kept that has read nothing from the first changed piece on, never at the last page (the end of a layout changes it).
    let restart = trail
        .checkpoints
        .iter()
        .rposition(|c| c.piece <= same_before && c.read < same_before && c.pages < pages.len());
    let mut checkpoints = trail.checkpoints;
    let later = match restart {
        Some(k) => checkpoints.split_off(k + 1),
        None => std::mem::take(&mut checkpoints),
    };
    let total_pages = pages.len();
    let (formatter, start, word, base) = match restart.map(|k| checkpoints[k].clone()) {
        Some(c) => {
            new.furthest.set(c.read);
            let mut f = c.state;
            f.pages = pages;
            (f, c.piece, c.word, c.pages)
        }
        None => {
            new.furthest.set(0);
            let mut f = Formatter::new(layout);
            f.pages = pages;
            (f, 0, Vec::new(), 0)
        }
    };
    let mut formatter = formatter;
    let old_pages = formatter.pages.split_off(base);
    let join = Join {
        same_before,
        same_from,
        shift,
        base,
        pages: old_pages,
        checkpoints: later,
        total_pages,
        map: Box::new(map),
    };
    let pages = formatter.run_from(&new, start, word, &mut checkpoints, Some(join));
    (pages, Trail { pieces: new, checkpoints, layout: Some(layout.clone()) })
}

/// Edit, Goto: the document place of the cell at page, line and column (1-based), only
/// when that cell is there and came from a place in the document; None otherwise.
pub fn exact_position(pages: &[Page], page: usize, line: usize, column: usize) -> Option<usize> {
    let ln = pages.get(page.checked_sub(1)?)?.lines.get(line.checked_sub(1)?)?;
    ln.sources.get(column.checked_sub(1)?)
}

/// Edit, Goto, "go to the closest location": lines are counted through the document
/// (`lines_per_page` to a page) and tried outward from the one asked for (that line, the one before, the one after,
/// two before, ...); on the first line that has one, the cell with a document place nearest the column (that column,
/// one left, one right, ...). Answers the place and its page, line and column (1-based), or None.
pub fn closest_position(
    pages: &[Page],
    page: usize,
    line: usize,
    column: usize,
    lines_per_page: usize,
) -> Option<(usize, (usize, usize, usize))> {
    let lpp = lines_per_page.max(1);
    let total = pages.len() * lpp;
    let want = (page.max(1) - 1).saturating_mul(lpp).saturating_add(line.max(1) - 1) as i64;
    let col = (column.max(1) - 1) as i64;
    let cell = |g: i64, c: i64| -> Option<usize> {
        if g < 0 || c < 0 || g as usize >= total {
            return None;
        }
        let ln = pages.get(g as usize / lpp)?.lines.get(g as usize % lpp)?;
        ln.sources.get(c as usize)
    };
    let width = |g: i64| -> Option<usize> {
        (g >= 0 && (g as usize) < total).then(|| pages.get(g as usize / lpp).and_then(|p| p.lines.get(g as usize % lpp)))?.map(|l| l.sources.len())
    };
    let mut d = 0i64;
    loop {
        let lines = if d == 0 { vec![want] } else { vec![want - d, want + d] };
        if lines.iter().all(|&g| g < 0 || g as usize >= total) && d > 0 {
            return None;
        }
        for g in lines {
            let Some(w) = width(g) else { continue };
            let mut e = 0i64;
            while col - e >= 0 || col + e < w as i64 {
                for c in if e == 0 { vec![col] } else { vec![col - e, col + e] } {
                    if let Some(place) = cell(g, c) {
                        let g = g as usize;
                        return Some((place, (g / lpp + 1, g % lpp + 1, c as usize + 1)));
                    }
                }
                e += 1;
            }
        }
        d += 1;
    }
}

/// Edit, Goto with "Use reference page number": the place of the first print page number laid out
/// as `number` would be (in a braille document the braille number sign and the letters a to j for the digits, in a
/// print document the digits).
pub fn reference_page_position(pages: &[Page], number: u32, braille: bool) -> Option<usize> {
    let label: String = if braille {
        std::iter::once('#').chain(number.to_string().chars().map(|d| if d == '0' { 'j' } else { (d as u8 + 0x30) as char })).collect()
    } else {
        number.to_string()
    };
    pages.iter().flat_map(|p| &p.print_labels).find(|(l, _)| l.eq_ignore_ascii_case(&label)).map(|(_, place)| *place)
}

/// The character position at page `page`, line `line`, column `column` (all 1-based): the cell there, a space's own
/// place, else the first cell after it on that line, else where the line ends; on a line with no text, the first
/// text after it. None for a page or line the document does not have.
pub fn position_of(pages: &[Page], page: usize, line: usize, column: usize) -> Option<usize> {
    let pg = pages.get(page.checked_sub(1)?)?;
    let ln = pg.lines.get(line.checked_sub(1)?)?;
    let col = column.saturating_sub(1);
    // Between two words the space there, not the word after it.
    if ln.sources.iter().nth(col).flatten().is_none() && ln.sources.iter().take(col).flatten().next().is_some() {
        if let Some(m) = ln.marks.iter().filter(|m| m.1 == col).min() {
            return Some(m.0);
        }
    }
    if let Some(s) = ln.sources.iter().skip(col).flatten().next() {
        return Some(s);
    }
    // After a cut word's last cell, when no place with no cell stands further right.
    let last = ln.sources.iter().enumerate().filter_map(|(c, s)| Some((c, s?))).last();
    if let Some((_, s)) = last.filter(|l| ln.marks.iter().all(|m| m.1 <= l.0)) {
        return Some(s + 1);
    }
    // A place with no cell where the pen stood at or after the column (the first such), else the line's last.
    let mark = ln.marks.iter().filter(|m| m.1 >= col).min_by_key(|m| (m.1, m.0)).or_else(|| ln.marks.iter().max_by_key(|m| (m.1, m.0)));
    if let Some(m) = mark {
        return Some(m.0);
    }
    let later = pages[page - 1].lines[line..].iter().chain(pages[page..].iter().flat_map(|p| &p.lines));
    later.flat_map(|l| l.sources.iter().flatten()).next()
}

/// The page, line and column (all 1-based, the line counted on its page) of a character position in the document:
/// the cell that came from that position; for a position that is no cell (a space, a line end, a code, the end), where
/// the formatter's pen stood at it (Line::marks); failing both, the place just after the last cell before it, as a
/// caret at the end of a line stands after its last cell; before any cell, the first cell.
pub fn locate(pages: &[Page], pos: usize) -> (usize, usize, usize) {
    let mut before: Option<(usize, usize, usize)> = None;
    for (p, page) in pages.iter().enumerate() {
        for (l, line) in page.lines.iter().enumerate() {
            // A place with no cell: where the formatter's pen stood (spec 27 5b).
            if let Some((_, col)) = line.marks.iter().find(|m| m.0 == pos) {
                return (p + 1, l + 1, col + 1);
            }
            for (c, s) in line.sources.iter().enumerate() {
                match s {
                    Some(s) if s == pos => return (p + 1, l + 1, c + 1),
                    Some(s) if s < pos => before = Some((p + 1, l + 1, c + 2)),
                    Some(_) => return before.unwrap_or((p + 1, l + 1, c + 1)),
                    None => {}
                }
            }
        }
    }
    before.unwrap_or((1, 1, 1))
}

/// The text of a formatted file (.brf, .prf) from laid-out pages, as the page writer writes it
/// (spec 04d-B): every line of every page with its trailing spaces left off and a line end after it, and a form feed
/// after every page, the last one included; nothing before the first page or after the last form feed. The line end
/// is CR LF: the file is opened in Windows text mode, which writes each line end as CR LF (spec 04d-B
/// item 1, inferred from the open mode). The characters are the cells as the pages hold them; the caller maps them
/// to the chosen encoding.
pub fn formatted_text(pages: &[Page]) -> String {
    let mut out = String::new();
    for page in pages {
        for line in &page.lines {
            out.push_str(line.text.trim_end_matches(' '));
            out.push_str("\r\n");
        }
        out.push('\u{c}');
    }
    out
}

/// The bytes of a formatted text file (.prf) in `code_page`: each line with "\n"
/// and a form feed after every page, a hard space as a space, encoded in the code page ('#' for a character it cannot
/// hold), through a text-mode file stream, which puts a carriage return before every line feed byte. In a one-byte or
/// multi-byte code page that is CR LF per line; in UTF-16 and UTF-32 it is also what such files hold (a CR
/// byte before the 0x0A byte of each line end, and of any character holding a 0x0A byte).
pub fn formatted_text_file(pages: &[Page], code_page: &str) -> Vec<u8> {
    let mut text = formatted_text(pages).replace("\r\n", "\n").replace('\u{a0}', " ");
    // In UTF-8, Korean letters that make a syllable are written as the syllable.
    if code_page.eq_ignore_ascii_case("UTF-8") {
        text = korean_syllables(&text);
    }
    text = math::in_code_page(&text, |c| crate::codepages::encode(code_page, &c.to_string()) != b"#");
    let mut out = Vec::new();
    for b in crate::codepages::encode(code_page, &text) {
        if b == b'\n' {
            out.push(b'\r');
        }
        out.push(b);
    }
    out
}

/// The text with its Korean initial, medial and final letters (U+1100, U+1161, U+11A8 on) joined into syllables.
pub(crate) fn korean_syllables(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        let next = letters.peek().map_or(0, |v| *v as u32);
        if !('\u{1100}'..='\u{1112}').contains(&c) || !(0x1161..=0x1175).contains(&next) {
            out.push(c);
            continue;
        }
        letters.next();
        let mut syllable = 0xAC00 + ((c as u32 - 0x1100) * 21 + next - 0x1161) * 28;
        if let Some(last) = letters.peek().map(|t| *t as u32).filter(|t| (0x11A8..=0x11C2).contains(t)) {
            letters.next();
            syllable += last - 0x11A7;
        }
        out.extend(char::from_u32(syllable));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_letters_are_written_as_syllables() {
        assert_eq!(korean_syllables("\u{1112}\u{1161}\u{11ab}\u{1100}\u{1173}\u{11af} \u{1100}\u{1161}a\u{1100}"), "한글 가a\u{1100}");
    }

    fn texts(page: &Page) -> Vec<&str> {
        page.lines.iter().map(|l| l.text.as_str()).collect()
    }

    /// A document whose bracketed runs are codes.
    fn m(text: &str) -> Shown {
        Shown::marked(text)
    }

    /// The minus sign of UEB math (a hard hyphen in the translated text) is dots 3-6 on the page and in a .brf.
    #[test]
    fn a_hard_hyphen_is_a_hyphen_on_the_page() {
        let pages = format(&m("x\"7\"\u{2011}b \"\u{2011}#c"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0]), ["x\"7\"-b", "\"-#c"]);
        assert_eq!(locate(&pages, 5), (1, 1, 6));
        assert!(formatted_text(&pages).is_ascii());
    }

    /// How many the test below makes.
    const RANDOM_DOCUMENTS: usize = 400;

    /// The page's lines that have text, the page's end left out.
    fn shown(text: &str, layout: &Layout) -> Vec<Vec<String>> {
        let page = |p: &Page| {
            let mut lines: Vec<String> = texts(p).iter().map(|t| t.to_string()).collect();
            while lines.last().is_some_and(|t| t.is_empty()) {
                lines.pop();
            }
            lines
        };
        format(&m(text), layout, None).iter().map(page).collect()
    }

    fn first_page(text: &str, cells: usize, lines: usize) -> Vec<String> {
        shown(text, &Layout::braille(cells, lines)).swap_remove(0)
    }

    /// [inm] sets the margin for the lines opened after it and nothing else (the reference's case 0x73): the space
    /// before it, lines skipped before it, a paragraph's indent and a heading being read all stay.
    #[test]
    fn inm_only_sets_the_margin() {
        let page = |text: &str| first_page(text, 10, 25);
        assert_eq!(page("x[<][inm5]abc def ghi jkl")[..3], ["x", "abc def", "    ghi"]);
        assert_eq!(page("x [inm5]abc def ghi")[..2], ["x abc def", "    ghi"]);
        assert_eq!(page("x[sk2][inm5]abc def ghi")[..6], ["x", "", "", "    abc", "    def", "    ghi"]);
        assert_eq!(page("x[p][inm5]abc def ghi jkl")[..3], ["x", "  abc def", "    ghi"]);
        assert_eq!(page("x [fr][inm5]abc")[0], "x      abc");
        let head = first_page("[hds]One[inm3] two[hde]x", 20, 25);
        assert!(head.iter().any(|l| l.trim() == "One two") && head.iter().any(|l| l.trim() == "x"), "{head:?}");
    }

    #[test]
    fn tables_keep_the_page_s_end_lines_free_and_turn_only_when_that_helps() {
        // Rows on the lines but the first and the last of each further page.
        let rows: String = (0..12).map(|k| format!("r{k}[>]x[<]")).collect();
        let pages = shown(&format!("[htbs;r:0:0:b:n:c]{rows}[htbe]"), &Layout::braille(20, 6));
        for page in &pages[1..] {
            assert!(page[0].is_empty() && page.len() <= 5, "{pages:?}");
        }
        assert_eq!(pages.iter().flatten().filter(|l| l.starts_with('r')).count(), 12);
        // Fits both ways: left as it is written ("a" allows turning). ":" may stand after the name.
        for code in ["[htbs;r:0:0:b:a:c]", "[htbs:r:0:0:b:a:c]"] {
            let table = first_page(&format!("{code}a[>]b[>]c[>]d[>]e[<]f[>]g[>]h[>]i[>]j[htbe]"), 38, 25);
            assert_eq!(table.iter().filter(|l| l.contains('a') && l.contains('e')).count(), 1, "{table:?}");
        }
        // The space beside a code in a cell stays.
        let table = first_page("[htbs;r:0:0:b:n:c]a [fts~b]bold[fte~b] word[>]b[htbe]", 38, 25);
        assert!(table.iter().any(|l| l.starts_with("a bold word")), "{table:?}");
    }

    /// Documents made of any codes and words, on pages of many sizes: every one is laid out to its end, no line is
    /// longer than a page of eight cells or more is wide, and after an edit the quick layout is the same as a new one.
    #[test]
    fn any_mix_of_codes_is_laid_out_and_laid_out_again_the_same() {
        const CODES: &str = "[<] [l] [p] [sk1] [sk2] [sk-2] [sl1] [sl2] [sl-1] [st3] [sc1:2:0:3] [sc-2] [cp2:1] [cp] [pg] [top] [pg7~a] \
            [tab5] [tab-1c] [tab12rf~-] [taa3] [tas4] [fr] [fr;f~g] [fr:p~\"] [run] [stb1:l:7] [#1] [>] [ctb] [svmts0] \
            [ind3] [ind1:1:c] [ind1:1:r] [inm2:4] [ptys2] [ptye] [hi1:3] [hi1:5:0:2:2:0:3] [hl1] [hl2] [hds] [hde] \
            [tls] [tle] [tld] [rfs] [rfe] [rfd] [svrhp1] [svrhs2:2:l] [svant1] [svant3] [svsbl1] [svsbl0] [svrlb2] [svrlb0] [rm4] [rm0] \
            [svpnp4:3:2:1] [svpnp1:1:0:0] [svpfd2] [pnta] [pntr] [pv5] [lea] [lea;f1] [lea;p~=] [svles1:1:1:2] [svles] [led] [lec] \
            [kps] [kpe2:2] [kpe] [kbs] [kbs1] [kbe] [kpf] [ki1] [ki0] [lps] [lpr] [pm] [sd] [sd1] [linenum] [linenum1:l] [svpal2:3] \
            [skn1] [skn2:1] [svprg5:1] [svprg] [svlma2] [svlma-1:1] [:] [;] [vss] [vse] [remw] [mec] [meg] [med] [wb-no] [wb] [wb-cb] \
            [vcs2] [vce] [folds1] [folds0] [rps1] [rpe] [kdtxs~footnote] [kdtxe] [kdtxp~footnote] [kdtxp1~footnote] [wlf] [mfcs] [mfce] \
            [htbs;r:0:0:b:a:c] [htbe] [svcbh2~\"] [ifprt] [ifbrl] [g1] [es~x] [ee~x] [es~list.] [ee~list.] [es~boxtop.] [ee~boxtop.] [q~&] [d~!]";
        let codes: Vec<&str> = CODES.split_whitespace().collect();
        let words = ["a", "of", "the", "word", "another", "over-long", "abcdefghijklmnopqrstuvwxyz", "12"];
        let mut seed = 7u32;
        let mut pick = move |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % n
        };
        let sizes = [(40, 25), (12, 6), (8, 4), (30, 3), (4, 2), (1, 1), (20, 9)];
        for turn in 0..RANDOM_DOCUMENTS {
            let mut piece = |out: &mut String| match pick(10) {
                0..=2 => out.push_str(codes[pick(codes.len())]),
                3 => out.push('\n'),
                4..=6 => out.push(' '),
                _ => out.push_str(words[pick(words.len())]),
            };
            let mut parts: Vec<String> = Vec::new();
            for _ in 0..60 + turn % 200 {
                let mut s = String::new();
                piece(&mut s);
                parts.push(s);
            }
            let (cells, lines) = sizes[turn % sizes.len()];
            let mut layout = if turn % 5 == 4 { Layout::print(cells, lines) } else { Layout::braille(cells, lines) };
            layout.numbers_odd = Corner::from_code((turn % 5) as u32);
            layout.numbers_even = Corner::from_code((turn % 3) as u32);
            layout.print_numbers_odd = Corner::from_code((turn / 2 % 5) as u32);
            layout.print_numbers_even = Corner::from_code((turn / 3 % 5) as u32);
            let mut at = pick(parts.len());
            let now = ["", "x", "y z", "[sk1]", "\n"][pick(5)];
            if laid_out_wrong(&parts, at, now, &layout).is_some() {
                // The least document that shows it.
                let mut k = 0;
                while k < parts.len() {
                    let mut fewer = parts.clone();
                    fewer.remove(k);
                    if k != at && laid_out_wrong(&fewer, at - usize::from(k < at), now, &layout).is_some() {
                        parts = fewer;
                        at -= usize::from(k < at);
                        k = 0;
                    } else {
                        k += 1;
                    }
                }
                panic!("{cells} by {lines}, {parts:?} with {at} now {now:?}: {}", laid_out_wrong(&parts, at, now, &layout).unwrap_or_default());
            }
        }
    }

    /// What is wrong with the layout of a document, or with laying it out again after its part `at` became `now`.
    fn laid_out_wrong(parts: &[String], at: usize, now: &str, layout: &Layout) -> Option<String> {
        let styles = StyleTable::from_text([
            ("initial", "[svles0:0:1:2][kdtxs1~footnote][l][q~\"333][l][kdtxe]", ""),
            ("x", "[fr;f~g]", "[l]"),
            ("list.", "[sc1:1:1][skn1:0~bana.after.box.top][mfcs~list]", "[mfce][sc1:0:0]"),
            ("boxtop.", "[l][kps]", "[l][kpe1:2]"),
        ]);
        let styles = Some(&styles);
        let (pages, trail) = format_traced(&m(&parts.concat()), layout, styles);
        for line in pages.iter().flat_map(|p| &p.lines).filter(|l| l.graphic.is_none()) {
            let len = line.text.chars().count();
            if (layout.cells >= 8 && len > layout.cells) || len != line.sources.len() {
                return Some(format!("the line {:?}", line.text));
            }
        }
        let mut new = parts.to_vec();
        new[at] = now.to_string();
        let len = |s: &str| m(s).text.chars().count();
        // A new line after a code that ends the line anyway is the code's own: the parts are not places then.
        if [parts, &new].iter().any(|p| len(&p.concat()) != p.iter().map(|s| len(s)).sum::<usize>()) {
            return None;
        }
        let from = len(&parts[..at].concat());
        let new_doc = m(&new.concat());
        let (again, _) = reformat(pages, trail, &new_doc, layout, styles, from, from + len(&parts[at]), from + len(now));
        let (fresh, _) = format_traced(&new_doc, layout, styles);
        (again != fresh).then(|| {
            let Some(p) = again.iter().zip(&fresh).position(|(a, b)| a != b) else {
                return format!("{} pages and not {}", again.len(), fresh.len());
            };
            let (a, b) = (&again[p], &fresh[p]);
            let brief = |l: &Line| format!("{:?} from {:?} marks {:?}", l.text, l.sources.iter().flatten().collect::<Vec<_>>(), l.marks);
            match a.lines.iter().zip(&b.lines).position(|(a, b)| a != b) {
                Some(l) => format!("page {p} line {l}: {} and not {}", brief(&a.lines[l]), brief(&b.lines[l])),
                None => format!("page {p}: {:?} and not {:?}", Page { lines: Vec::new(), ..a.clone() }, Page { lines: Vec::new(), ..b.clone() }),
            }
        })
    }

    #[test]
    fn code_parameters_are_read_one_by_one() {
        let code = Code::read("tab-1c");
        assert_eq!((code.name.as_str(), code.number(0), code.letter(1)), ("tab", Some(-1), Some('C')));
        let code = Code::read("sc1::2");
        assert_eq!((code.number(0), code.number(1), code.number(2)), (Some(1), None, Some(2)));
        let code = Code::read("fr:p~\"");
        assert_eq!((code.name.as_str(), code.letter(0), code.first_char()), ("fr", Some('P'), Some('"')));
        let code = Code::read("tab38lp~'.");
        assert_eq!((code.number(0), code.letter(1), code.letter(2), code.text.as_deref()), (Some(38), Some('L'), Some('P'), Some("'.")));
        // A place counted from the middle, and names in capitals.
        assert_eq!(first_page("[tab-1c]abc", 11, 2), ["    abc"]);
        assert_eq!(first_page("a[SK1]b", 11, 4), ["a", "", "b"]);
    }

    #[test]
    fn fills_run_from_the_pen_and_need_a_kind() {
        // The line of a box: a full line of the character.
        assert_eq!(first_page("[fr;f~g][q~g]g[l]ab", 8, 3), ["gggggggg", "ab"]);
        assert_eq!(first_page("[fr;f~g]g[l]ab", 8, 3), ["gggggggg", "ab"]);
        // The page number of a contents line, with its leader; no kind, no fill.
        assert_eq!(first_page("one[fr:p~\"]12", 12, 2), ["one \"\"\"\"\" 12"]);
        assert_eq!(first_page("one[fr~\"]12", 12, 2), ["one       12"]);
        // Kind R: dots 5 and 2-5 before the word.
        assert_eq!(first_page("one[fr;r]12", 12, 2), ["one     \"312"]);
    }

    #[test]
    fn a_group_is_one_word_and_spaces_at_a_word_start_are_kept() {
        assert_eq!(first_page("a[fr][:]two words[;]", 16, 3), ["a      two words"]);
        assert_eq!(first_page("one  two", 16, 3), ["one  two"]);
        assert_eq!(first_page("a[vss]b c[vse]d e", 16, 3), ["ad e"]);
    }

    #[test]
    fn the_next_stop_is_past_the_least_space() {
        assert_eq!(first_page("ab[>]c", 16, 3), ["ab  c"]);
        assert_eq!(first_page("[svmts0]ab[>]c", 16, 3), ["abc"]);
    }

    #[test]
    fn a_heading_takes_codes_and_ends_at_a_new_paragraph() {
        assert_eq!(first_page("[hds]One[l]Two[hde]x", 11, 5), ["    One", "    Two", "x"]);
        assert_eq!(first_page("[hds]One[p]Two three", 11, 5), ["    One", "  Two three"]);
        // A word longer than the line is divided.
        assert_eq!(first_page("[hds]abcdefgh[hde]", 6, 5), ["abcde-", " fgh"]);
    }

    #[test]
    fn codes_act_where_they_stand() {
        // [sd1]: on to an odd page, at once.
        let layout = Layout::braille(10, 3);
        assert_eq!(shown("a[sd1]b", &layout), [vec!["a", "b"]]);
        assert_eq!(shown("a[pg]b[sd1]c", &layout), [vec!["a"], vec!["b"], vec!["c"]]);
        assert_eq!(first_page("a[ptys2]b", 10, 3), ["a", "b"]);
        assert_eq!(first_page("[ind1:1:r]ab", 10, 3), ["        ab"]);
        assert_eq!(first_page("[ind1:1:c]ab", 10, 3), ["    ab"]);
        // [lpr] moves the pen; [taa] lays over what is there.
        assert_eq!(first_page("ab[lps]cdef[lpr]x y", 10, 3), ["abxdyf"]);
        assert_eq!(first_page("abcdef[taa3]x", 10, 3), ["abxdef"]);
        // [sl] ends no line by itself; a negative number counts from the page end.
        assert_eq!(first_page("a[sl]b", 10, 3), ["ab"]);
        assert_eq!(first_page("a[sl2]b", 10, 4), ["a", "", "b"]);
        assert_eq!(first_page("a[sl-1]b", 10, 5), ["a", "", "", "", "b"]);
        // The [p] settings of an earlier [hi] are not kept; the missing ones of [svprg] are.
        assert_eq!(first_page("[hi1:3:0:0:0:0:-1:-1:-1:-1:0:5:0:0]a[hi1:3][p]b", 10, 4), ["a", "  b"]);
        assert_eq!(first_page("[svprg5:1]a[svprg3][p]b", 10, 4), ["a", "", "  b"]);
        // [pm] adds no blank line.
        let print = Layout { braille: false, ..Layout::braille(10, 5) };
        assert_eq!(shown("abcdefg[pm]hij", &print)[0], ["abcdefg", "hij"]);
        // [svlmaN:1] adds to the margin there is.
        assert_eq!(first_page("[svlma2][svlma1:1][ind1]a", 10, 3), ["   a"]);
        // [sc]: lines already due stay as they are; [cp] skips at the top of a page too.
        assert_eq!(first_page("a[sk1][sc3]b", 10, 6), ["a", "", "b"]);
        assert_eq!(shown("a[pg][cp]x", &print)[1], ["", "x"]);
    }

    #[test]
    fn a_page_corner_set_before_the_page_opens_is_that_page_s() {
        let pages = shown("[svpnp3:3]a[svpnp4:4]b", &Layout::braille(10, 3));
        assert_eq!(pages[0], ["ab", "", "#a"]);
    }

    #[test]
    fn a_block_moves_when_the_lines_it_keeps_do_not_fit() {
        let layout = Layout::braille(10, 5);
        let pages = shown("a\nb\nc\n[kps]H[kpe2:2]d", &layout);
        assert_eq!(pages[0][..3], ["a", "b", "c"]);
        assert_eq!(pages[1][..2], ["H", "d"]);
    }

    #[test]
    fn a_print_page_code_makes_the_next_number() {
        let l = Layout::braille(20, 8);
        let last = |text: &str| first_page(text, 20, 8).iter().filter_map(|t| t.rsplit('-').next().filter(|_| t.starts_with("--")).map(str::to_string)).last();
        assert_eq!(shown("x[lea;f0a]12 y", &l)[0], ["x", "------------------12", "y"]);
        assert_eq!(last("x[lea]12 y[lea;f1]z").as_deref(), Some("13"));
        assert_eq!(last("x[lea]ac y[lea;f1]z").as_deref(), Some("ad"));
        assert_eq!(last("x[lea]xi y[lea;f1r]z").as_deref(), Some("xii"));
        assert_eq!(last("x[lea;f1]z").as_deref(), Some("#b"));
    }

    #[test]
    fn a_style_takes_back_a_line_only_after_the_style_it_names() {
        let styles = StyleTable::from_text([
            ("h1.", "[l][sk1]", "[l]"),
            ("boxtop.", "[l]", "[l]"),
            ("list.", "[sc2:2:2][skn1:0~bana.after.box.top]", "[l]"),
        ]);
        let laid = |text: &str| format(&m(text), &Layout::braille(12, 8), Some(&styles))[0].lines.iter().rposition(|l| !l.text.is_empty());
        assert_eq!(laid("a[es~h1.]H[ee~h1.][es~list.]x[ee~list.]"), Some(5));
        assert_eq!(laid("a[es~boxtop.]H[ee~boxtop.][es~list.]x[ee~list.]"), Some(3));
    }

    #[test]
    fn the_initial_style_s_codes_act_first() {
        let mut layout = Layout::braille(20, 6);
        let page = |text: &str, layout: &Layout, codes: &str| {
            let styles = StyleTable::from_text([("Initial", codes, "")]);
            texts(&format(&m(text), layout, Some(&styles))[0]).iter().map(|t| t.to_string()).collect::<Vec<_>>()
        };
        assert_eq!(page("a[lea]12 b", &layout, "[svles1:1][svprg3:0:1][lng~fra]")[..3], ["a", "        \"312", "b"]);
        // A note kept there is laid where a note is placed, not at the start of the document.
        let note = "[kdtxs1~n][l][q~\"333][l][kdtxe]";
        assert_eq!(page("a b", &layout, note)[..2], ["a b", ""]);
        assert_eq!(page("a[kdtxs~n]c[l][kdtxe] b[l][kdtxp~n]", &layout, note)[..3], ["a b", "\"333", "c"]);
        layout.numbers_odd = Corner::LowerRight;
        // A bracket in a code's text does not end it.
        let styles = StyleTable::new(vec![("initial".to_string(), b"\x1csvgan2~]abcdefghi\x1f".to_vec(), Vec::new())]);
        assert_eq!(texts(&format(&m("a"), &layout, Some(&styles))[0]).last(), Some(&"                  ]b"));
    }

    #[test]
    fn places_with_no_cell_stand_where_the_pen_was() {
        // A space at the end of a line (the line does not show it) stands after the line's last letter; so does a
        // second space; the next word is on the next line.
        let pages = format(&m("one  two"), &Layout::braille(5, 4), None);
        assert_eq!(texts(&pages[0]), ["one", "two", "", ""]);
        assert_eq!(locate(&pages, 3), (1, 1, 4));
        assert_eq!(locate(&pages, 4), (1, 1, 4));
        assert_eq!(locate(&pages, 5), (1, 2, 1));
        assert_eq!(position_of(&pages, 1, 1, 4), Some(3));
        // The end of a document whose last line is empty stands on that empty line, and back.
        let pages = format(&m("abc\n"), &Layout::braille(10, 3), None);
        assert_eq!(texts(&pages[0]), ["abc", "", ""]);
        assert_eq!(locate(&pages, 3), (1, 1, 4));
        assert_eq!(locate(&pages, 4), (1, 2, 1));
        assert_eq!(position_of(&pages, 1, 2, 1), Some(4));
        // A code inside a word stands before the letter after it.
        let pages = format(&m("ab[x]cd"), &Layout::braille(10, 3), None);
        assert_eq!(texts(&pages[0])[0], "abcd");
        assert_eq!(locate(&pages, 2), (1, 1, 3));
        assert_eq!(locate(&pages, 7), (1, 1, 5));
        // Marks never add a page: a document ending at a page code keeps its one page.
        let pages = format(&m("a[pg]"), &Layout::braille(10, 3), None);
        assert_eq!(pages.len(), 1);
        assert_eq!(locate(&pages, 5), (1, 1, 2));
    }

    #[test]
    fn a_fraction_shows_its_line_in_print_only() {
        let text = m("Use [ts][fs]3[fl]4[fe][te] cup, [fs1][fs]a[fl]b[fe][fl1]c[fe1]");
        assert_eq!(texts(&format(&text, &Layout::print(40, 3), None)[0])[0], "Use 3/4 cup, a/b/c");
        assert_eq!(texts(&format(&text, &Layout::braille(40, 3), None)[0])[0], "Use 34 cup, abc");
    }

    #[test]
    fn words_wrap_at_the_width_and_a_new_line_code_ends_a_line() {
        let pages = format(&m("aaa bbb ccc\nddd"), &Layout::braille(8, 4), None);
        assert_eq!(pages.len(), 1);
        assert_eq!(texts(&pages[0]), ["aaa bbb", "ccc", "ddd", ""]);
    }

    #[test]
    fn a_braille_paragraph_starts_at_the_third_cell_and_runover_follows_the_margin() {
        let pages = format(&m("[p]\naaa bbb ccc"), &Layout::braille(9, 3), None);
        assert_eq!(texts(&pages[0]), ["  aaa bbb", "ccc", ""]);
        // Margins count cells from 1: [ind3] is the third cell; [ptys] alone runs over two cells further in.
        let pages = format(&m("[ind3][ptys2]aaa bbb ccc"), &Layout::braille(9, 3), None);
        assert_eq!(texts(&pages[0]), ["  aaa bbb", "    ccc", ""]);
        let pages = format(&m("[ind1][ptys]aaa bbb ccc"), &Layout::braille(8, 3), None);
        assert_eq!(texts(&pages[0]), ["aaa bbb", "  ccc", ""]);
        // [ind2:1] is two cells on from the current margin.
        let pages = format(&m("[ind3]a[ind2:1]b"), &Layout::braille(9, 3), None);
        assert_eq!(texts(&pages[0])[..2], ["  a", "    b"]);
    }

    #[test]
    fn pages_break_when_full_and_at_a_page_code_with_the_number_in_its_corner() {
        let mut layout = Layout::braille(10, 3);
        layout.numbers_odd = Corner::LowerRight;
        layout.numbers_even = Corner::LowerRight;
        // The number shares the last line with text, which keeps three cells clear of it.
        let pages = format(&m("a\nb\nc[pg]d"), &layout, None);
        assert_eq!(pages.len(), 2);
        assert_eq!(texts(&pages[0]), ["a", "b", "c       #a"]);
        assert_eq!(texts(&pages[1]), ["d", "", "        #b"]);
        let pages = format(&m("a\nb\nccc dd"), &layout, None);
        assert_eq!(texts(&pages[0]), ["a", "b", "ccc     #a"]);
        assert_eq!(texts(&pages[1])[0], "dd");
        // At the upper left, text on the first line starts three cells after the number; [pgN~X] numbers the next
        // page N with X before it; a print document's number is in digits.
        layout.numbers_odd = Corner::UpperLeft;
        layout.numbers_even = Corner::UpperLeft;
        let pages = format(&m("a[pg9~p]b"), &layout, None);
        assert_eq!(texts(&pages[0])[0], "#a   a");
        assert_eq!(texts(&pages[1])[0], "p#i   b");
        let mut print = Layout::print(10, 2);
        print.numbers_odd = Corner::LowerRight;
        assert_eq!(texts(&format(&m("a"), &print, None)[0]), ["a", "         1"]);
        // [svpnp] changes where numbers go from the next page.
        let pages = format(&m("a [svpnp0:0]b[pg]c"), &layout, None);
        assert_eq!(texts(&pages[0])[0], "#a   a b");
        assert_eq!(texts(&pages[1])[0], "c");
    }

    #[test]
    fn a_heading_is_centred_and_a_word_longer_than_a_line_is_broken() {
        let pages = format(&m("[hds]ab[hde]abcdefghij"), &Layout::braille(6, 4), None);
        // Longer than the line: a hyphen after the last ordinary cell that leaves room for it (spec 36 section 14).
        assert_eq!(texts(&pages[0]), ["  ab", "abcde-", "fghij", ""]);
    }

    #[test]
    fn styles_expand_to_their_codes() {
        let styles = StyleTable::from_text([("para.", "[p]", ""), ("h1.", "[hds]", "[hde]")]);
        let pages = format(&m("[es~h1.]Title[ee~h1.][es~para.]aa bb[ee~para.]"), &Layout::braille(9, 3), Some(&styles));
        assert_eq!(texts(&pages[0]), ["  Title", "  aa bb", ""]);
    }

    #[test]
    fn a_bracket_cell_is_text_and_a_paragraph_column_ignores_the_margin_and_centring_rounds_down() {
        // Brackets in the text, even ones that look like a code, are text.
        let pages = format(&Shown::plain("d[n by] \"[hds2]\" x"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "d[n by] \"[hds2]\" x");
        let pages = format(&m("[ind4][p]\nab"), &Layout::braille(10, 2), None);
        // The paragraph's cell is left of the pen, so the line ends first.
        assert_eq!(texts(&pages[0]), ["", "  ab"]);
        let pages = format(&m("[hds]abc[hde]"), &Layout::braille(6, 2), None);
        assert_eq!(texts(&pages[0])[0], " abc");
        // Centred on the whole line, not inside the right margin.
        let pages = format(&m("[rm4][hds]ab[hde]"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "    ab");
    }

    /// The shipped sample documents (when a folder of them is named in BC_DX_SAMPLES) lay out, as print and as
    /// braille, with every character of their text in one cell, in order, on full pages no wider than the page.
    #[test]
    fn every_sample_document_lays_out_with_all_its_text_in_order() {
        let Ok(dir) = std::env::var("BC_DX_SAMPLES") else { return };
        let mut count = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if ext != "dxp" && ext != "dxb" {
                continue;
            }
            let doc = crate::dxfile::read(&std::fs::read(&p).unwrap()).unwrap();
            let doc = Shown::from_running(&doc.text);
            // Every character of the text, except a running head's or foot's, which is not body text.
            let mut running = false;
            let expected: Vec<usize> = pieces(&doc, None, Pieces::default(), false)
                .iter()
                .filter_map(|piece| match piece {
                    Piece::Code(c) if matches!(&c[..name_end(&c)], "tls" | "rfs") => {
                        running = true;
                        None
                    }
                    Piece::Code(c) if matches!(&c[..name_end(&c)], "tle" | "rfe") => {
                        running = false;
                        None
                    }
                    Piece::Char(_, at) if !running => Some(at),
                    _ => None,
                })
                .collect();
            for layout in [Layout::print(80, 50), Layout::braille(40, 25)] {
                let pages = format(&doc, &layout, None);
                let placed: Vec<usize> =
                    pages.iter().flat_map(|pg| &pg.lines).flat_map(|l| l.sources.iter().flatten()).collect();
                if placed != expected {
                    let k = placed.iter().zip(&expected).position(|(a, b)| a != b).unwrap_or(placed.len().min(expected.len()));
                    let at = expected.get(k).or(placed.get(k)).copied().unwrap_or(0);
                    let around: String = doc.text.chars().skip(at.saturating_sub(40)).take(80).collect();
                    panic!(
                        "{}: {} placed, {} expected; first difference at item {k} (placed {:?}, expected {:?}) near {around:?}",
                        p.display(),
                        placed.len(),
                        expected.len(),
                        placed.get(k),
                        expected.get(k)
                    );
                }
                for page in &pages {
                    assert_eq!(page.lines.len(), layout.lines, "{}", p.display());
                    assert!(page.lines.iter().all(|l| l.text.chars().count() <= layout.cells), "{}", p.display());
                }
            }
            count += 1;
        }
        assert!(count > 0);
    }

    #[test]
    fn a_position_is_found_on_its_page_line_and_column() {
        let pages = format(&m("aaa bbb ccc\nddd"), &Layout::braille(8, 2), None);
        assert_eq!(locate(&pages, 0), (1, 1, 1));
        assert_eq!(locate(&pages, 3), (1, 1, 4));
        assert_eq!(locate(&pages, 5), (1, 1, 6));
        assert_eq!(locate(&pages, 8), (1, 2, 1));
        // The line end after "ccc": after its last cell, not at the start of the next page.
        assert_eq!(locate(&pages, 11), (1, 2, 4));
        assert_eq!(locate(&pages, 12), (2, 1, 1));
        assert_eq!(locate(&pages, 99), (2, 1, 4));
        // A code stands where the pen was before it acted: a [p] at the start stands at the first cell.
        let pages = format(&m("[p]\nab"), &Layout::braille(8, 2), None);
        assert_eq!(locate(&pages, 0), (1, 1, 1));
    }

    #[test]
    fn a_formatted_file_has_trimmed_lines_and_a_form_feed_after_every_page() {
        let pages = format(&m("[p]\nab cd[pg]ef"), &Layout::braille(8, 2), None);
        assert_eq!(formatted_text(&pages), "  ab cd\r\n\r\n\u{c}ef\r\n\r\n\u{c}");
        // The file: CR LF in a one-byte code page; in UTF-16 the CR byte goes before the line end's 0x0A byte.
        assert_eq!(formatted_text_file(&pages[1..], "ISO-8859-1"), b"ef\r\n\r\n\x0c".to_vec());
        assert_eq!(formatted_text_file(&pages[1..], "UTF-16LE"), b"e\0f\0\r\n\0\r\n\0\x0c\0".to_vec());
    }

    #[test]
    fn keep_blocks_start_and_end_lines_and_skip_follows_text_only() {
        let pages = format(&m("ab[kps]cd[kpe]ef"), &Layout::braille(20, 5), None);
        assert_eq!(&texts(&pages[0])[..3], ["ab", "cd", "ef"]);
        // [sc1] skips a line after text, none after a blank line or at the top.
        let pages = format(&m("[sc1]ab[sc1]cd[sk1][sc1]ef"), &Layout::braille(20, 8), None);
        assert_eq!(&texts(&pages[0])[..5], ["ab", "", "cd", "", "ef"]);
    }

    /// Edits laid out again from their page give the same pages as laying the whole document out.
    fn check_edits(doc: &Shown, layout: &Layout, edits: usize) {
        let (mut pages, mut trail) = format_traced(doc, layout, None);
        let mut doc = doc.clone();
        let puts = ["x", " ", "\n", "[p]\n", "[pg]", "word ", "[hds]Head[hde]", "", "  ", "[ind4]a b c d e f g"];
        let mut seed: u64 = 12345;
        for k in 0..edits {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let len = doc.text.chars().count();
            let from = (seed >> 33) as usize % (len + 1);
            let take = if k % 3 == 0 { (seed >> 20) as usize % 6 } else { 0 };
            let mut to = (from + take).min(len);
            // Keep the codes whole, as the editor does.
            let mut from = from;
            for &(s, e) in &doc.codes {
                if s < from && e > from {
                    from = s;
                }
                if s < to && e > to {
                    to = e;
                }
            }
            let put = Shown::marked(puts[k % puts.len()]);
            let mut next = doc.slice(0, from);
            next.push(&put);
            next.push(&doc.slice(to, len));
            let new_to = from + put.text.chars().count();
            let (p, t) = reformat(pages, trail, &next, layout, None, from, to, new_to);
            let whole = format(&next, layout, None);
            assert_eq!(t.pieces, pieces(&next, None, Pieces::default(), false), "edit {k}: {from}..{to} -> {:?}", put.text);
            assert_eq!(p, whole, "edit {k}: {from}..{to} -> {:?}", put.text);
            pages = p;
            trail = t;
            doc = next;
        }
    }

    #[test]
    fn an_edit_laid_out_from_its_page_gives_the_whole_layout() {
        let text: String = (0..300)
            .map(|i| match i % 17 {
                0 => "[p]\n".to_string(),
                5 => "[hds]Part[hde]".to_string(),
                9 => "[sk1]".to_string(),
                _ => format!("word{} ", i % 7),
            })
            .collect();
        let mut layout = Layout::braille(20, 6);
        layout.numbers_odd = Corner::LowerRight;
        layout.numbers_even = Corner::UpperLeft;
        check_edits(&m(&text), &layout, 300);
        check_edits(&m(&text), &Layout::print(30, 8), 200);
        // Formulas that go over the pages' ends, whose signs depend on what follows them.
        let text: String = (0..60).map(|i| format!("[fs]a[ps]{i}[pe]+b word [fl][sqrts]{i} c[sqrte][fe] x[bs]{i}[be] ")).collect();
        check_edits(&m(&text), &Layout::print(20, 4), 300);
        let Ok(dir) = std::env::var("BC_DX_SAMPLES") else { return };
        for entry in std::fs::read_dir(dir).unwrap().flatten().take(3) {
            let p = entry.path();
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxb") || e.eq_ignore_ascii_case("dxp")) {
                continue;
            }
            let doc = crate::dxfile::read(&std::fs::read(&p).unwrap()).unwrap();
            check_edits(&Shown::from_running(&doc.text), &Layout::braille(40, 25), 30);
        }
    }

    #[test]
    fn a_word_that_does_not_fit_breaks_after_a_hyphen_and_a_long_word_starts_on_the_line() {
        // With the Dashes and Hyphens table (the templates' default) the word breaks after its hyphen.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tables/hyphenation/dashes-hyphens.hct");
        let mut layout = Layout::braille(8, 3);
        layout.hyphen = Some(crate::hyphen::HyphenTable::parse(&std::fs::read_to_string(path).unwrap()).unwrap());
        let pages = format(&m("aaa bbb-ccc"), &layout, None);
        assert_eq!(texts(&pages[0])[..2], ["aaa bbb-", "ccc"]);
        // Without a table (None) the word goes whole to the next line; a marked break (U+001D) still breaks it,
        // with a hyphen inserted.
        let pages = format(&m("aaa bbb-ccc"), &Layout::braille(8, 3), None);
        assert_eq!(texts(&pages[0])[..2], ["aaa", "bbb-ccc"]);
        let pages = format(&m("aaa bbb\u{1d}ccc"), &Layout::braille(8, 3), None);
        assert_eq!(texts(&pages[0])[..2], ["aaa bbb-", "ccc"]);
        // Longer than a line: as much as fits after the space with a hyphen, the rest on the next lines the same way
        // (spec 36 section 14).
        let pages = format(&m("ab cdefghijk"), &Layout::braille(6, 3), None);
        assert_eq!(texts(&pages[0])[..3], ["ab cd-", "efghi-", "jk"]);
        // Shorter than a line: to the next line whole.
        let pages = format(&m("abcd efgh"), &Layout::braille(6, 3), None);
        assert_eq!(texts(&pages[0])[..2], ["abcd", "efgh"]);
    }

    #[test]
    fn picture_lines() {
        let graphic = |p: &Page| p.lines.iter().map(|l| l.graphic.as_ref().map(|g| g.0)).collect::<Vec<_>>();
        // A 2.5 mm picture of 2 rows takes 2 lines after the text line; its lines carry the code's place.
        let pages = format(&m("ab\n[gd~vp:c3x2~ab{{c{]cd"), &Layout::braille(10, 5), None);
        assert_eq!(graphic(&pages[0])[..4], [None, Some(3), Some(3), None]);
        assert_eq!(texts(&pages[0])[3], "cd");
        // It goes whole to the next page when it does not fit, and an Index gives it one line more.
        let mut l = Layout::braille(10, 3);
        l.index_graphics = true;
        let pages = format(&m("a\nb\n[gd~vp:c3x2~ab{{c{]"), &l, None);
        assert_eq!(graphic(&pages[1]), [Some(4), Some(4), Some(4)]);
        // SeparateGraphics 2: a new page after the picture.
        let mut l = Layout::braille(10, 5);
        l.separate_graphics = 2;
        let pages = format(&m("[gd~vp:c3x2~ab{{c{]cd"), &l, None);
        assert_eq!(texts(&pages[1])[0], "cd");
        // In interpoint a picture stays off the back of a sheet: from page 1 it goes to page 3 when it does not fit,
        // and from page 2 to page 3.
        let mut l = Layout::braille(10, 3);
        l.interpoint_graphics = true;
        for text in ["a\nb\n[gd~vp:c3x2~ab{{c{]cd", "a\n[pg]b\n[gd~vp:c3x2~ab{{c{]cd"] {
            let laid = format(&m(text), &l, None);
            assert_eq!(laid.len(), 3, "{text}");
            assert!(laid[..2].iter().all(|p| p.lines.iter().all(|x| x.graphic.is_none())), "{text}");
            assert!(laid[2].lines[..2].iter().all(|x| x.graphic.is_some()), "{text}");
            assert_eq!(texts(&laid[2])[2], "cd", "{text}");
        }
        // The rows a job sends: once, on the picture's first line.
        let rows = crate::picture::side_lines(&pages[0], |t| t.to_string());
        assert_eq!(rows[..2], [crate::picture::graphic_line(2, 1, "ab "), crate::picture::graphic_line(2, 1, " c ")]);
        // Letter graphics: two lines a row, the rows sent in mode 0x10, aligned left.
        let pages = format(&m("[lg~BIG~CAT]x"), &Layout::braille(10, 5), None);
        assert_eq!(graphic(&pages[0])[..3], [Some(0), Some(0), None]);
        let rows = crate::picture::side_lines(&pages[0], |t| t.to_string());
        assert_eq!(rows[0], crate::picture::graphic_line(0x10, 0, "BIG CAT"));
    }

    #[test]
    fn blank_lines_are_kept_at_the_top_of_a_page() {
        // A blank line that does not fit on a page starts the next one.
        let pages = format(&m("a\nb\n\nc"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[1]), ["", "c"]);
        // A print paragraph skips a line at the top of a page too.
        let pages = format(&m("[p]\na"), &Layout::print(10, 3), None);
        assert_eq!(texts(&pages[0]), ["", "a", ""]);
        // [sc] at the top of a page skips its fourth value, 0 when not given.
        let pages = format(&m("a\nb[sc1]c"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[1]), ["c", ""]);
        let pages = format(&m("a\nb[sc1:0:0:1]c"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[1]), ["", "c"]);
        // Line spacing stops at the end of the page.
        let pages = format(&m("[svsbl]a\nb\nc\nd"), &Layout::braille(10, 6), None);
        assert_eq!(texts(&pages[0]), ["a", "", "b", "", "c", ""]);
        assert_eq!(texts(&pages[1])[0], "d");
    }

    #[test]
    fn code_text_is_laid_out_and_a_code_ends_a_word() {
        // [q~X] is cells of its word, [d~X] cells that end the word.
        let pages = format(&m("aa [q~,']b [d~xx]yy"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "aa ,'b xx yy");
        // A code that is none does not end the word.
        let pages = format(&m("abc[x]de"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "abcde");
        let pages = format(&m("abc[x]de"), &Layout::braille(4, 3), None);
        assert_eq!(texts(&pages[0])[..2], ["abc-", "de"]);
    }

    #[test]
    fn page_and_line_codes() {
        // [svrlb1] keeps the last line blank; the page number goes on the last line in use.
        let mut layout = Layout::braille(10, 4);
        layout.numbers_odd = Corner::LowerRight;
        layout.numbers_even = Corner::LowerRight;
        let pages = format(&m("[svrlb1]a\nb\nc\nd"), &layout, None);
        assert_eq!(texts(&pages[0]), ["a", "b", "c       #a", ""]);
        assert_eq!(texts(&pages[1])[0], "d");
        // [st3] goes to the third line; [sl2] ends the line and skips one more.
        let pages = format(&m("a[st3]b"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0])[..3], ["a", "", "b"]);
        let pages = format(&m("a[sl2]b"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0])[..3], ["a", "", "b"]);
        // [svprg5:0] paragraphs start at the fifth cell.
        let pages = format(&m("[svprg5:0][p]\nab"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "    ab");
        // [ki1]: a new line in a keep block closes it and opens another, so only the last part moves.
        let pages = format(&m("a\nb\n[kps][ki1]c\nd\ne[kpe]"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0])[..3], ["a", "b", "c"]);
    }

    #[test]
    fn goto_exact_and_closest_as_specified() {
        let line = |s: &[Option<usize>]| Line { sources: s.iter().copied().collect(), ..Line::default() };
        // Two pages of three lines; page 1 line 2 is blank; page 2 line 1 has a page number cell (no place).
        let pages = vec![
            Page { lines: vec![line(&[Some(0), Some(1), Some(2)]), line(&[]), line(&[Some(4), None, Some(6)])], ..Page::default() },
            Page { lines: vec![line(&[None, None]), line(&[Some(8)]), line(&[])], start: 8, ..Page::default() },
        ];
        assert_eq!(exact_position(&pages, 1, 1, 2), Some(1));
        assert_eq!(exact_position(&pages, 1, 3, 2), None);
        assert_eq!(exact_position(&pages, 1, 2, 1), None);
        assert_eq!(exact_position(&pages, 3, 1, 1), None);
        // A cell with no place: the nearest on the line, left first.
        assert_eq!(closest_position(&pages, 1, 3, 2, 3), Some((4, (1, 3, 1))));
        // A blank line: the line before it first.
        assert_eq!(closest_position(&pages, 1, 2, 1, 3), Some((0, (1, 1, 1))));
        // A column past the line's end: back along the line.
        assert_eq!(closest_position(&pages, 2, 2, 9, 3), Some((8, (2, 2, 1))));
        // A page past the end: no line, no place.
        assert_eq!(closest_position(&pages, 9, 1, 1, 3), None);
    }

    #[test]
    fn print_page_numbers_from_lea() {
        let mut layout = Layout::braille(20, 4);
        layout.print_numbers_odd = Corner::UpperRight;
        layout.print_numbers_even = Corner::UpperRight;
        // In the middle of a page: a print page change line; the next braille page shows the number with a letter.
        let pages = format(&m("a [lea]5 b c\nd\ne"), &layout, None);
        assert_eq!(texts(&pages[0]), ["a", &format!("{}5", "-".repeat(19)), "b c", "d"]);
        assert_eq!(texts(&pages[1])[0], format!("e{}a5", " ".repeat(17)));
        // The letter is a capital in a print document.
        let pages = format(&m("a [lea]5 b c\nd\ne"), &Layout { braille: false, ..layout.clone() }, None);
        assert!(texts(&pages[1])[0].ends_with("A5"), "{:?}", texts(&pages[1]));
        // At the top of a page whose print number goes at the top: only in the corner.
        let pages = format(&m("[lea]7 x"), &layout, None);
        assert_eq!(texts(&pages[0])[0], format!("x{}7", " ".repeat(18)));
    }

    /// A print page number written when the page closes ([svant2]) keeps half the running head's side room, three
    /// cells less and three more, whatever its length (the reference's FUN_00dda350).
    #[test]
    fn a_print_page_number_written_at_the_page_s_end_keeps_the_head_s_side_room() {
        let mut layout = Layout::braille(30, 3);
        layout.print_numbers_odd = Corner::UpperRight;
        layout.print_numbers_even = Corner::UpperRight;
        let words = "x ".repeat(80);
        let first_line_words = |codes: &str| {
            let pages = format(&m(&format!("{codes}[lea]5 {words}")), &layout, None);
            texts(&pages[1])[0].matches('x').count()
        };
        // The number's own length and three more: "a5" keeps 5 cells, 25 are left.
        assert_eq!(first_line_words(""), 13);
        // Side room 8 and 8: 8 cells kept, 22 left.
        assert_eq!(first_line_words("[svant2]"), 11);
        // Side room 20 and 20: 17, at most half the line (15), and three more.
        assert_eq!(first_line_words("[svant2][svrhs20:20]"), 6);
    }

    #[test]
    fn tabs_and_flush_right_place_the_next_word() {
        let pages = format(&m("[ind5][tab7]note"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "      note");
        // Flush right with partial leaders: a space, the fill, a space, the word at the end of the line.
        let pages = format(&m("Chapter[fr;p~\".]5"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], format!("Chapter {} 5", "\"".repeat(10)));
        let pages = format(&m("a [fr]b"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "a        b");
        // A tab behind the pen goes to the next line.
        let pages = format(&m("abcdef [tab3]x"), &Layout::braille(10, 3), None);
        assert_eq!(texts(&pages[0])[..2], ["abcdef", "  x"]);
        // Right justified at a cell.
        let pages = format(&m("a [tab8:R]xyz"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "a    xyz");
    }

    #[test]
    fn tab_stops_and_the_tab_variants() {
        // [#1] goes to stop 1, [>] to the nearest stop past the pen (the default stop 3 at cell 7).
        let pages = format(&m("[stb1:L:5][stb2:L:10]a[#1]b[>]c"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "a   b c");
        // After [ctb] every stop is the line end, justified right; a stop's fill goes from the pen.
        let pages = format(&m("[ctb]a[>]b"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "a        b");
        let pages = format(&m("[stb1:L:8:f~-]a[#1]b"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "a------b");
        // [tas]: at the cell, or the minimum spacing after the pen when the cell is behind it.
        let pages = format(&m("[tas3]ab[tas2]cd"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "  ab cd");
        // [taa] writes over what is there; [lps] and [lpr] go back to the saved column.
        let pages = format(&m("abcdef[taa2]XY"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "aXYdef");
        let pages = format(&m("ab[lps]cd[lpr]XY"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "abXY");
    }

    #[test]
    fn skips_taken_back_margin_adjustment_magazine_paragraph_parity_and_word_break() {
        // [skn2] takes back two of the three lines [sk3] skipped.
        let pages = format(&m("a[sk3][skn2]b"), &Layout::braille(10, 6), None);
        assert_eq!(texts(&pages[0])[..3], ["a", "", "b"]);
        // [svlma] moves later [ind] margins.
        let pages = format(&m("[svlma2][ind1]a"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "  a");
        // A magazine paragraph: the word three spaces on when it fits, else a new paragraph.
        let pages = format(&m("ab[pm3]cd"), &Layout::braille(10, 2), None);
        assert_eq!(texts(&pages[0])[0], "ab   cd");
        let pages = format(&m("abcdef[pm3]ghij"), &Layout::braille(10, 3), None);
        assert_eq!(texts(&pages[0])[..2], ["abcdef", "  ghij"]);
        // [sd1] after a page break leaves the even page blank.
        let pages = format(&m("a[pg][sd1]b"), &Layout::braille(10, 2), None);
        assert_eq!(pages.len(), 3);
        assert!(pages[1].lines.iter().all(|l| l.text.trim().is_empty()));
        assert_eq!(texts(&pages[2])[0], "b");
        // [wb-no]: the word moves whole to the next line instead of breaking at its hyphen (with the Dashes and
        // Hyphens table).
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tables/hyphenation/dashes-hyphens.hct");
        let mut layout = Layout::braille(6, 3);
        layout.hyphen = Some(crate::hyphen::HyphenTable::parse(&std::fs::read_to_string(path).unwrap()).unwrap());
        let pages = format(&m("xy ab-cd"), &layout, None);
        assert_eq!(texts(&pages[0])[..2], ["xy ab-", "cd"]);
        let pages = format(&m("xy [wb-no]ab-cd"), &layout, None);
        assert_eq!(texts(&pages[0])[..2], ["xy", "ab-cd"]);
        // An anticipatory head shows as it stands when the page closes.
        let pages = format(&m("[tls]one[tle][svant1]a[tls]two[tle]b"), &Layout::braille(20, 4), None);
        assert_eq!(texts(&pages[0])[0], "        two");
    }

    #[test]
    fn a_keep_block_that_would_cross_a_page_starts_the_next_page() {
        let pages = format(&m("a\nb\n[kps]c\nd\ne[kpe]f"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0]), ["a", "b", "", ""]);
        assert_eq!(texts(&pages[1]), ["c", "d", "e", "f"]);
        // [kpe2:2]: a heading kept with the two lines after it.
        let pages = format(&m("a\nb\nc[kps]H[kpe2:2]d\ne"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0]), ["a", "b", "c", ""]);
        assert_eq!(texts(&pages[1])[..3], ["H", "d", "e"]);
        // A block at the top of a page is not moved; one longer than a page flows on.
        let pages = format(&m("[kps]a\nb\nc\nd\ne[kpe]"), &Layout::braille(10, 3), None);
        assert_eq!(texts(&pages[0]), ["a", "b", "c"]);
        // A block that fits stays.
        let pages = format(&m("a[kps]b[kpe]c"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0]), ["a", "b", "c", ""]);
        // The blocks within four lines of a heading are kept with it, the second one too when the first asks for no
        // lines of its own: all go to the next page together.
        let pages = format(&m("a\nb\n[kps]H[kpe4:4][kps]c[kpe][kps]d\ne\nf[kpe]"), &Layout::braille(10, 6), None);
        assert_eq!(texts(&pages[0])[..3], ["a", "b", ""]);
        assert_eq!(texts(&pages[1])[..5], ["H", "c", "d", "e", "f"]);
    }

    #[test]
    fn level_margins_set_each_level_first_line_and_runover() {
        // A list: level 1 starts at cell 1 and runs over to cell 3, each level two cells further in.
        let pages = format(&m("[hi1:3:0:2:2][hl1]aaa bbb ccc[hl2]aaa bbb ccc[hi]x"), &Layout::braille(9, 8), None);
        assert_eq!(texts(&pages[0])[..6], ["aaa bbb", "  ccc", "  aaa bbb", "    ccc", "x", ""]);
    }

    #[test]
    fn a_table_with_no_room_for_a_row_starts_on_the_next_page() {
        // Six lines, the last of them the page number's: after `n` lines of text the table has less and less room.
        for n in 1..6 {
            let doc = format!("{}[htbs;r:1:1:b:n:c]Name[>]Age[<]Ann[>]12[<]Bob[>]9[htbe]", "x[l]".repeat(n));
            let pages = shown(&doc, &Layout::braille(20, 6));
            let has = |p: &[String], w: &str| p.iter().any(|l| l.starts_with(w));
            assert!(pages.iter().all(|p| !has(p, "Name") || (has(p, "\"333") && (has(p, "Ann") || has(p, "Bob")))), "after {n} lines: {pages:?}");
            assert_eq!(pages.concat().iter().filter(|l| l.starts_with("Ann") || l.starts_with("Bob")).count(), 2, "after {n} lines: {pages:?}");
        }
    }

    /// Every word of a long table is on the pages once, in order, with a caption or without, whatever its place.
    #[test]
    fn a_long_table_loses_no_cell_and_writes_none_over_another() {
        let words = |n: usize, k: usize| (0..k).map(|i| format!("w{n}x{i}")).collect::<Vec<_>>().join(" ");
        for (rows, first, second) in [(7, 5, 9), (8, 7, 4), (12, 3, 6), (5, 9, 12), (10, 6, 3)] {
            let cells: Vec<String> = (0..rows).map(|r| format!("{}[>]{}", words(2 * r, first + r % 3), words(2 * r + 1, second + r % 4))).collect();
            let all: Vec<String> = cells.iter().flat_map(|c| c.replace("[>]", " ").split(' ').map(str::to_string).collect::<Vec<_>>()).collect();
            for caption in ["", "[htbcs]The[l]title[l][l][htbce]"] {
                for before in [0, 1, 9, 17] {
                    let doc = format!("{}[htbs;r:1:1:b:n:a]{caption}Name[>]Use[<]{}[htbe]", "a[l]".repeat(before), cells.join("[<]"));
                    let text = shown(&doc, &Layout::braille(40, 25)).concat().join(" ");
                    for w in &all {
                        assert_eq!(text.split(' ').filter(|x| x == w).count(), 1, "{w}, {rows} rows, {caption:?}, after {before} lines: {text}");
                    }
                    // No line holds words of two rows.
                    for line in shown(&doc, &Layout::braille(40, 25)).concat() {
                        let of: std::collections::HashSet<usize> = line.split(' ').filter_map(|w| w.strip_prefix('w')?.split('x').next()?.parse::<usize>().ok()).map(|n| n / 2).collect();
                        assert!(of.len() < 2, "{line:?}, {rows} rows, {caption:?}, after {before} lines");
                    }
                }
            }
        }
    }

    #[test]
    fn level_margins_after_a_skip_add_no_line() {
        for margins in ["", "[hi1:3]", "[mfcs~list]"] {
            let pages = format(&m(&format!("a[hi][sc1:1:1]{margins}b[mfce][sc1]{margins}c")), &Layout::braille(9, 8), None);
            assert_eq!(texts(&pages[0])[..5], ["a", "", "b", "", "c"], "{margins}");
        }
    }

    #[test]
    fn guide_words_go_in_the_foot() {
        // Two entries on page 1: first, dash, last; page 2 with none: the last entry, a space, the continuation.
        let doc = m("[med]- [mec]cont. [meg]apple a\n[meg]bear b\nc\nd\ne\nf\ng");
        // (The words are cut at the width less the foot's side room, 8 and 8.)
        let pages = format(&doc, &Layout::braille(40, 4), None);
        assert_eq!(texts(&pages[0])[3].trim(), "apple-bear");
        assert_eq!(texts(&pages[1])[3].trim(), "bear cont.");
        // [remw] drops the next word.
        let pages = format(&m("a [remw]b c"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&pages[0])[0], "a c");
    }

    #[test]
    fn line_numbers_go_at_the_line_end_with_room_kept_on_the_right() {
        let l = Layout::braille(20, 6);
        // At the last cell, with the number and two more cells kept on the right (width 17).
        let pages = format(&m("[linenum]5 one two three four five six"), &l, None);
        assert_eq!(texts(&pages[0])[..2], ["one two three      5", "four five six"]);
        // A wider number later on the page lays the page out again with its room (16); after text the next word
        // goes on three spaces on ([svpal] 3).
        let pages = format(&m("[linenum]1 aaa bbb ccc ddd eee fff [linenum]12 ggg hhh"), &l, None);
        assert_eq!(texts(&pages[0])[..3], ["aaa bbb ccc ddd    1", "eee fff   ggg     12", "hhh"]);
        // [linenum1:l] at the first cell, over what is there and with no room kept.
        let pages = format(&m("[linenum1:l]7 aaa bbb"), &l, None);
        assert_eq!(texts(&pages[0])[0], "7aa bbb");
        // [svpal1:-2]: when the word does not fit after one space it starts the next line at the margin, with its
        // number.
        let pages = format(&m("[svpal1:-2][linenum]1 aaa bbb ccc ddd [linenum]2 eee"), &l, None);
        assert_eq!(texts(&pages[0])[..2], ["aaa bbb ccc ddd    1", "eee                2"]);
        // [rm0:0] starts a new section of the page with no room kept.
        let pages = format(&m("[linenum]9 aaa[l][rm0:0]bbb ccc ddd eee fff"), &l, None);
        assert_eq!(texts(&pages[0])[1], "bbb ccc ddd eee fff");
    }

    #[test]
    fn a_reference_point_keeps_its_places_and_page_numbers() {
        let doc = m("[rps2]Ch one[rpe] a[pg]b [rps]c[pg]d[rpe] [rps][rpe]");
        let pages = format(&doc, &Layout::braille(20, 4), None);
        let points: Vec<&ReferencePoint> = pages.iter().flat_map(|p| &p.references).collect();
        // The empty point has no word and is not kept; the second runs from page 2 to page 3.
        assert_eq!(points.len(), 2);
        assert_eq!((points[0].start, points[0].end, points[0].value), (0, 12, 2));
        assert_eq!((points[0].first_page.as_str(), points[0].last_page.as_str()), ("#a", "#a"));
        assert_eq!((points[1].start, points[1].end, points[1].value), (25, 36, 0));
        assert_eq!((points[1].first_page.as_str(), points[1].last_page.as_str()), ("#b", "#c"));
    }

    #[test]
    fn folds_leave_their_lines_for_the_fold() {
        let l = Layout::braille(1, 25);
        let blank = |doc: &str| -> Vec<usize> {
            let pages = format(&m(doc), &l, None);
            texts(&pages[0]).iter().enumerate().take(20).filter(|(_, t)| !t.chars().any(|c| c.is_ascii_lowercase())).map(|(k, _)| k).collect()
        };
        let letters = "a b c d e f g h i j k l m n o p q r s t u v w";
        // Two folds of one line in 25: lines 8 and 17 (the remainder to the last fold).
        assert_eq!(blank(&format!("[folds]{letters}")), [7, 16]);
        // Three: the middle line, then the middle of each half.
        assert_eq!(blank(&format!("[folds3]{letters}")), [5, 12, 19]);
        // One, filled with the fold character.
        let pages = format(&m(&format!("[folds1:1~-]{letters}")), &l, None);
        assert_eq!(texts(&pages[0])[12], "-");
        assert_eq!(fold_index(1, 25, 12, 0, true, 1, &[0; 9]), Some(0));
    }

    #[test]
    fn a_major_formatting_context_sets_its_margins_from_its_levels() {
        let same = |a: &str, b: &str| {
            let l = Layout::braille(12, 8);
            assert_eq!(texts(&format(&m(a), &l, None)[0]), texts(&format(&m(b), &l, None)[0]), "{a}");
        };
        // Two levels: as [hi1:5:0:2:0:0:6:-1:-1:-1:0].
        same("[mfcs~list][hl1]aa bb cc dd[hl2]ee ff gg hh[mfce]ii jj kk ll", "[hi1:5:0:2:0:0:6:-1:-1:-1:0][hl1]aa bb cc dd[hl2]ee ff gg hh[hi1:1:0:0:0:0:-1:-1:-1:-1:0]ii jj kk ll");
        same("[mfcs~contents][hl3]aa bb cc dd ee ff[mfce]", "[hi1:7:6:2:0:0:6:-1:-1:-1:0][hl3]aa bb cc dd ee ff");
        same("[mfcs~exercisenemeth][hl4]aa bb cc dd ee ff[mfce]", "[hi1:5:0:2:0:0:2:-1:-1:-1:0][hl4]aa bb cc dd ee ff");
    }

    #[test]
    fn a_whole_line_fill_places_its_fields_and_fills_the_rest() {
        let l = Layout::braille(12, 4);
        let line = |doc: &str| {
            let pages = format(&m(doc), &l, None);
            texts(&pages[0])[0].to_string()
        };
        // The default style (=, all three fields): a line of fill alone, or text then fill.
        assert_eq!(line("[wlf]"), "============");
        assert_eq!(line("[wlf~none]x"), "x===========");
        // The box styles: a left field then the fill (dots 2356), the fill then a right field (dots 1245).
        assert_eq!(line("[wlf~banaboxtop]Note"), "Note77777777");
        assert_eq!(line("[wlf~banaboxbottom]End"), "gggggggggEnd");
        // [>] marks the fields: left, centred, right.
        assert_eq!(line("[wlf]ab[>]cd[>]ef"), "ab===cd===ef");
    }

    #[test]
    fn a_tab_in_a_centred_heading_is_laid_before_the_heading_is_centred() {
        // abc, then de at the stop at cell 5 (the first past the cell after the pen): "abc de" centred on 20 cells.
        let pages = format(&m("[hds]abc[>]de[hde]ef"), &Layout::braille(20, 4), None);
        assert_eq!(texts(&pages[0])[..2], ["       abc de", "ef"]);
        // ab, then cd at the stop past it and the least space between; the word after the heading is not moved.
        let pages = format(&m("[hds]ab[>]cd[hde]ef"), &Layout::braille(20, 4), None);
        assert_eq!(texts(&pages[0])[..2], ["       ab  cd", "ef"]);
    }

    #[test]
    fn deferred_notes_go_where_they_are_placed() {
        let l = Layout::braille(30, 10);
        let lines = |doc: &str| {
            let pages = format(&m(doc), &l, None);
            texts(&pages[0]).iter().take_while(|t| !t.is_empty()).map(|t| t.to_string()).collect::<Vec<_>>()
        };
        // The note is skipped where it is written and laid where [kdtxp] stands.
        assert_eq!(lines("Text one[kdtxs~footnote][l]note A[l][kdtxe] more.[kdtxp~footnote] after."), ["Text one more.", "note A", " after."]);
        // A second placement lays only the notes since the first.
        let doc = "a[kdtxs~footnote][l]n1[l][kdtxe] b[kdtxs~footnote][l]n2[l][kdtxe] c[kdtxp~footnote] d[kdtxs~footnote][l]n3[l][kdtxe] e[kdtxp~footnote] f";
        assert_eq!(lines(doc), ["a b c", "n1", "n2", " d e", "n3", " f"]);
        // [kdtxp1~X]: the notes go before the next print page number.
        let doc = "[kdtxp1~footnote]a[kdtxs~footnote][l]n1[l][kdtxe] b[lea]12 c";
        assert_eq!(lines(doc)[..2], ["a b", "n1"]);
        assert!(lines(doc)[2].ends_with("12"));
    }

    #[test]
    fn a_contents_line_keeps_only_its_page_number_room_on_the_right() {
        let l = Layout::braille(20, 4);
        // 16 cells: past the margin of 6 (14), within the page number's 2 and one (17), only after an [mfcs].
        let pages = format(&m("[mfcs~contents][rm6]aaaa bbbb ccc dd[fr]12"), &l, None);
        assert_eq!(texts(&pages[0])[0], "aaaa bbbb ccc dd  12");
        let pages = format(&m("[rm6]aaaa bbbb ccc dd[fr]12"), &l, None);
        assert_eq!(texts(&pages[0])[..2], ["aaaa bbbb ccc", "dd                12"]);
    }

    #[test]
    fn computer_braille_words_look_ahead() {
        let l = Layout::braille(20, 6);
        let two = |doc: &str| {
            let pages = format(&m(doc), &l, None);
            texts(&pages[0])[..2].iter().map(|t| t.to_string()).collect::<Vec<_>>()
        };
        // The worked example of spec 36 section 15.7: B cannot be followed by D on its line, so B ends the line with a
        // space and the continuation string; [wb-cb] stays in force until [wb].
        assert_eq!(two("[wb-cb]AAAAAAAA BBBBBB DDDDDDDDDD[wb] e"), ["AAAAAAAA BBBBBB _&", "DDDDDDDDDD e"]);
        // Split after the last punctuation that leaves the rest room on the next line.
        assert_eq!(two("[wb-cb]www.example.com/path/to/a/page[wb]"), ["www.example.com/_&", "path/to/a/page"]);
        // Whole on the next line when it fits there.
        assert_eq!(two("xxxxxxxxxxxx [wb-cb]abcdefghijklmno"), ["xxxxxxxxxxxx", "abcdefghijklmno"]);
    }

    #[test]
    fn vertical_centering_puts_part_of_the_free_lines_above() {
        // Ten lines, two used: (10 - 2 - 1) / 2 = 3 blank lines above, a later page not centred after [vce].
        let pages = format(&m("[vcs]a\nb[pg][vce]c"), &Layout::braille(10, 10), None);
        assert_eq!(texts(&pages[0])[..6], ["", "", "", "a", "b", ""]);
        assert_eq!(texts(&pages[1])[0], "c");
        // [vcs3:2]: two thirds above.
        let pages = format(&m("[vcs3:2]a"), &Layout::braille(10, 10), None);
        assert_eq!(texts(&pages[0])[5], "a");
    }

    #[test]
    fn ifprt_and_ifbrl_keep_the_next_item_for_one_kind_of_document() {
        let braille = format(&m("a [ifprt]b [ifbrl]c d"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&braille[0])[0], "a c d");
        let print = format(&m("a [ifprt]b [ifbrl]c d"), &Layout::print(20, 2), None);
        assert_eq!(texts(&print[0])[0], "a b d");
    }

    #[test]
    fn a_code_under_another_name_is_the_same_code() {
        // [ttc] and [ttt] are the French names of [hds] and [hde]; [md] of [rm].
        let a = format(&m("[ttc]Title[ttt]"), &Layout::braille(20, 2), None);
        let b = format(&m("[hds]Title[hde]"), &Layout::braille(20, 2), None);
        assert_eq!(texts(&a[0]), texts(&b[0]));
        assert_eq!(canonical_code("md5"), "rm5");
        assert_eq!(canonical_code("vp-no"), "wb-no");
        assert_eq!(canonical_code("\u{b0}2"), "#2");
        assert_eq!(canonical_code("rm2"), "rm2");
    }

    #[test]
    fn a_table_caption_is_drawn_above_its_rows() {
        // [htbcs] ... [htbce]: the caption's words from the first cell, [l] a new line, then the rows.
        let doc = m("[htbs;r:1:1:b:n:a][htbcs]Ages of[l]people[htbce]Name[>]Age[<]Ann[>]12[htbe]After.");
        let pages = format(&doc, &Layout::print(40, 25), None);
        assert_eq!(&texts(&pages[0])[..6], ["Ages of", "people", "Name  Age", "----  ---", "Ann   12", "After."]);
    }

    #[test]
    fn a_table_is_laid_out_in_columns_with_its_header_underlined() {
        // Two rows, two columns: the header row is underlined, the data row below it; the text after the table
        // follows on the next line. The table's region knows its cells and the status text.
        let doc = m("[htbs;r:1:1:b:n:a]Name[>]Age[<]Ann[>]12[htbe]After.");
        let pages = format(&doc, &Layout::print(40, 25), None);
        assert_eq!(&texts(&pages[0])[..4], ["Name  Age", "----  ---", "Ann   12", "After."]);
        let region = &pages[0].tables[0];
        assert_eq!((region.rows.len(), region.cols, region.kind, region.layout, region.auto), (2, 2, 0, table::COLUMNAR, true));
        let twelve = doc.text.find("12").unwrap();
        assert_eq!(region.place(twelve), (0, Some((1, 1))));
        assert_eq!(region.status(twelve), "Columnar Table (Auto) Row 2/2 Col 2/2");
        // The codes alone tell whether a place is worth the layout: at every place table_at finds the table.
        for pos in 0..=doc.text.chars().count() {
            assert!(table_at(&pages, pos).is_none() || table_codes_around(&doc, pos), "place {pos}");
        }
        assert!(!table_codes_around(&doc, 0) && !table_codes_around(&doc, doc.text.find("After").unwrap()));
        assert_eq!(table_at(&pages, twelve).map(|r| r.start), Some(0));
        // The caret finds its cell: the "12" lands on the third line at column 7 (page, line, column from 1).
        assert_eq!(locate(&pages, twelve), (1, 3, 7));
        // The regions from the codes alone agree.
        let regions = table_regions(&doc);
        assert_eq!(regions.len(), 1);
        assert_eq!((regions[0].rows.len(), regions[0].cols), (2, 2));
        // In braille the underline is dots 25 led by dot 5 (a one-cell column shows the dot 5 alone), and an empty
        // body cell gets the guide-dot lead (dot 5, dot 5), which is the width an empty cell measures as.
        let b = m("[htbs]a[>]b[<]c[>][htbe]");
        let pages = format(&b, &Layout::braille(40, 25), None);
        assert_eq!(&texts(&pages[0])[..3], ["a  b", "\"  \"3", "c  \"\""]);
    }

    #[test]
    fn running_heads_and_feet_go_on_the_pages() {
        // A head defined before the page's first text is on that page, centred; the foot reserves the last line.
        // The head wraps inside its side room (8 cells each side when not set).
        let pages = format(&m("[tls]Head Line[tle]ab cd[pg]ef[rfs]Foot[rfe]"), &Layout::braille(40, 5), None);
        assert_eq!(texts(&pages[0]), ["               Head Line", "ab cd", "", "", ""]);
        assert_eq!(texts(&pages[1]), ["               Head Line", "ef", "", "", "                  Foot"]);
        let pages = format(&m("[tls]Head Line[tle]ab"), &Layout::braille(20, 5), None);
        assert_eq!(texts(&pages[0])[..3], ["        Head", "        Line", "ab"]);
        // Head text is not body text; a head after the page has text starts on the next page.
        let pages = format(&m("ab [tls]Head[tle]cd\ne\nf"), &Layout::braille(20, 3), None);
        assert_eq!(texts(&pages[0]), ["ab", "cd", "e"]);
        assert_eq!(texts(&pages[1])[..2], ["        Head", "f"]);
        // [svrhp1] heads on odd pages only; a print page has two blank lines after its head.
        let pages = format(&m("[svrhp1][tls]H[tle]a[pg]b[pg]c"), &Layout::print(10, 5), None);
        assert_eq!(texts(&pages[0])[..4], ["    H", "", "", "a"]);
        assert_eq!(texts(&pages[1])[0], "b");
        assert_eq!(texts(&pages[2])[3], "c");
        // [svrhs0:0:l] puts the head at the left.
        let pages = format(&m("[svrhs0:0:l][tls]H[tle]a"), &Layout::braille(10, 3), None);
        assert_eq!(texts(&pages[0])[0], "H");
    }


    #[test]
    fn roman_page_numbers_and_their_indicators() {
        let mut layout = Layout::braille(20, 2);
        layout.numbers_odd = Corner::UpperRight;
        layout.numbers_even = Corner::UpperRight;
        // [pntr]: the roman indicator and the numeral; [pv] sets the number without a new page.
        let pages = format(&m("[pv4][pntr]a"), &layout, None);
        assert_eq!(texts(&pages[0])[0], format!("a{};iv", " ".repeat(16)));
        assert_eq!(pages[0].number, crate::range::PageNumber { number: 4, letter: None, roman: true });
        // [svgrn1] doubles the indicator before a numeral of more than one letter; "{" none.
        let pages = format(&m("[svgrn1~;][pv4][pntr]a"), &layout, None);
        assert_eq!(texts(&pages[0])[0], format!("a{};;iv", " ".repeat(15)));
        let pages = format(&m("[svgrn~{][pntr]a"), &layout, None);
        assert_eq!(texts(&pages[0])[0], format!("a{}i", " ".repeat(18)));
        // The number is taken when the page opens: [pntr] in the middle of a page shows from the next page.
        let pages = format(&m("a [pntr]b[pg]c"), &layout, None);
        assert_eq!(texts(&pages[0])[0], format!("a b{}#a", " ".repeat(15)));
        assert_eq!(texts(&pages[1])[0], format!("c{};ii", " ".repeat(16)));
        // [pnta] goes back to arabic; [svgan] sets the sign and digits.
        let pages = format(&m("[pntr]a[pg][pnta]b[pg][svgan~*0123456789]c"), &layout, None);
        assert_eq!(texts(&pages[1])[0], format!("b{}#b", " ".repeat(17)));
        assert_eq!(texts(&pages[2])[0], format!("c{}*3", " ".repeat(17)));
        // Print: small letters, no indicator.
        let mut layout = Layout::print(20, 2);
        layout.numbers_odd = Corner::UpperRight;
        let pages = format(&m("[pv9][pntr]a"), &layout, None);
        assert_eq!(texts(&pages[0])[0], format!("a{}ix", " ".repeat(17)));
    }

    #[test]
    fn print_page_lines_follow_svles() {
        let mut layout = Layout::braille(20, 6);
        layout.print_numbers_odd = Corner::UpperRight;
        layout.print_numbers_even = Corner::UpperRight;
        // Within the bottom tolerance (2) of the page end, with the next corner at the top: the page is filled out.
        let pages = format(&m("a\nb\nc\nd\n[lea]5 e"), &layout, None);
        assert_eq!(texts(&pages[0]), ["a", "b", "c", "d", "", ""]);
        assert_eq!(texts(&pages[1])[0], format!("e{}5", " ".repeat(18)));
        // With tolerance 1 the print page line goes on the page.
        let pages = format(&m("[svles0:0:1]a\nb\nc\nd\n[lea]5 e"), &layout, None);
        assert_eq!(texts(&pages[0])[4], format!("{}5", "-".repeat(19)));
        assert_eq!(texts(&pages[0])[5], "e");
        // British: the number centred after dots 5 and 2-5; no continuation letters with M 1.
        let pages = format(&m("[svles1:1]a [lea]5 b\nc\nd\ne\nf\ng\nh"), &layout, None);
        assert_eq!(texts(&pages[0])[1], format!("{}\"35", " ".repeat(8)));
        assert_eq!(texts(&pages[1])[0], format!("f{}5", " ".repeat(18)));
        // P 1: the text after the line starts at the runover.
        let pages = format(&m("[ind1][ptys3][svles0:0:2:1]a [lea]5 b"), &layout, None);
        assert_eq!(texts(&pages[0])[2], "   b");
    }

    #[test]
    fn the_print_page_line_takes_its_fill_from_lea() {
        let mut layout = Layout::braille(12, 6);
        layout.print_numbers_odd = Corner::UpperRight;
        layout.print_numbers_even = Corner::UpperRight;
        let pages = format(&m("a [lea;n]5 b"), &layout, None);
        assert_eq!(texts(&pages[0])[1], format!("{}5", " ".repeat(11)));
        let pages = format(&m("a [lea;p~=]5 b"), &layout, None);
        assert_eq!(texts(&pages[0])[1], format!(" {} 5", "=".repeat(9)));
        let pages = format(&m("a [lea~*]5 b"), &layout, None);
        assert_eq!(texts(&pages[0])[1], format!("{}5", "*".repeat(11)));
        // The British line is laid at the top of a page too.
        let pages = format(&m("[svles1][lea]5 b"), &layout, None);
        // (the number is taken before the page opens, so its corner shows it too).
        assert_eq!(texts(&pages[0])[0], format!("{}\"35{}5", " ".repeat(4), " ".repeat(4)));
    }

    #[test]
    fn an_anticipatory_head_that_changes_its_line_count_lays_the_page_out_again() {
        // The head set in the middle of the page: the page is laid out again with a row for it.
        let pages = format(&m("[svant1]a[tls]H[tle] b"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0]), ["    H", "a", " b", ""]);
        // Without [svant] the head starts on the next page.
        let pages = format(&m("a[tls]H[tle] b[pg]c"), &Layout::braille(10, 4), None);
        assert_eq!(texts(&pages[0]), ["a", " b", "", ""]);
        assert_eq!(texts(&pages[1])[0], "    H");
    }
}
