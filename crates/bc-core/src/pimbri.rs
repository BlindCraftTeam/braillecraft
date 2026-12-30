//! Formatted plain text (a page image laid out with spaces) into running text with style codes, as the formatted
//! text importer does it.
//!
//! The input is read as UTF-8 (without any validation) page by page into a grid of at most 100 rows of 200 cells: a
//! form feed or the end of the file ends a page, and so does the 100th line. Carriage returns and backspaces overprint
//! (an underscore over a letter underlines it), tabs count as one space, and box drawing characters become the
//! "+", "=" and "|" that stand for them. Lines of rule characters are recognised and then count as
//! blank. When the page looks double spaced the extra blank lines are taken out.
//!
//! The page is then cut into boxes: a running head or foot with a page number, the body, text columns, and in each
//! column the groups of lines between blank lines. Each group is tried, in a fixed order, as a centred heading, a
//! left heading, a table, a letter salutation or complimentary close, a blocked (poem-like) or outline block, and is a
//! paragraph otherwise. Each box is then written as lines of text between "$es~...." and "$ee~...." style codes (or
//! "$l", "$tls", "$leaf-" and similar codes), one output line per input line, each ended by a line feed. Underlined
//! letters get "_" marks, a dollar sign is doubled when it could be read as a code, and a hyphen at a line end is
//! doubled when it is a real hyphen rather than a word broken over the line.
//!
//! The output line width is 0 and the style mode is on, which is how this importer is called; the
//! width only matters for numbers inside codes that have no number in style mode, and for the layout of tables,
//! which with width 0 are always written in the stacked form. Nothing therefore depends on the braille translator
//! that would be consulted for line widths.
//!
//! What the importer recognises is steered by two factor files: the input factors (thresholds for headings, tables,
//! blocks and so on) and the output factors (which codes to write). Both ship in tables/import.

/// The two factor tables that steer the importer: the input factors (how the page is analysed) and the output
/// factors (which codes are written). Each holds factors 0 to 99; a factor the file does not set is 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Factors {
    genl: [i32; 100],
    book: [i32; 100],
}

impl Factors {
    /// Reads the input factor file and the output factor file.
    ///
    /// Each file is plain text. "|" followed by a space or the line end starts a comment that runs to the end of the
    /// line, "||" is a "|" and "|" followed by three digits is the character with that code; lines that hold only a
    /// comment are skipped and trailing spaces are dropped. The first remaining line must be "-pimbri i 1" (input
    /// factors) or "-pimbri o 1" (output factors). Then come lines "N V": factor N (0 to 99) gets the value V; any
    /// other N of 0 or more is ignored. A line whose N is -1 ends the list and the next line must be "***". A line of
    /// 81 or more characters is an error.
    pub fn parse(genl_pit: &[u8], book_pot: &[u8]) -> Result<Factors, String> {
        let genl = read_factor_file(genl_pit, b"-pimbri i 1").map_err(|e| format!("input factors: {e}"))?;
        let book = read_factor_file(book_pot, b"-pimbri o 1").map_err(|e| format!("output factors: {e}"))?;
        Ok(Factors { genl, book })
    }

    /// The factor files shipped in tables/import.
    pub fn shipped() -> Result<Factors, String> {
        Factors::parse(
            include_bytes!("../../../tables/import/text-input-factors.txt"),
            include_bytes!("../../../tables/import/text-output-factors.txt"),
        )
    }

    /// Input factor `n` (0 when `n` is out of range).
    pub fn input(&self, n: usize) -> i32 {
        self.genl.get(n).copied().unwrap_or(0)
    }

    /// Output factor `n` (0 when `n` is out of range).
    pub fn output(&self, n: usize) -> i32 {
        self.book.get(n).copied().unwrap_or(0)
    }
}

/// What the factor file reader returns for the end of the file and for a comment.
const END_OF_FILE: i32 = 0x100;
const COMMENT: i32 = 0x101;

/// Reads factor files a character at a time. They are opened as text files, so a carriage return and line
/// feed pair is read as one line feed.
pub(crate) struct FactorReader<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) at: usize,
}

impl FactorReader<'_> {
    fn byte(&mut self) -> i32 {
        let Some(&b) = self.data.get(self.at) else { return -1 };
        self.at += 1;
        if b == b'\r' && self.data.get(self.at) == Some(&b'\n') {
            self.at += 1;
            return 10;
        }
        b as i32
    }

    /// One character with the "|" forms worked out.
    fn char(&mut self) -> i32 {
        let c = self.byte();
        if c == -1 {
            return END_OF_FILE;
        }
        if c != b'|' as i32 {
            return c;
        }
        let d = self.byte();
        if d == b' ' as i32 {
            // A comment: the rest of the line, its line feed included, is skipped.
            loop {
                let x = self.byte();
                if x == 10 || x == -1 {
                    break;
                }
            }
            return COMMENT;
        }
        if d == 10 {
            return COMMENT;
        }
        if d == b'|' as i32 {
            return b'|' as i32;
        }
        // Three digits give a character code. Anything else (the three characters are used up all the same, up to
        // the end of the file or a 0xFF byte, which is taken for the end of the file) is a "|".
        if d == -1 || d == 0xff {
            return b'|' as i32;
        }
        let e = self.byte();
        if e == -1 || e == 0xff {
            return b'|' as i32;
        }
        let f = self.byte();
        if f == -1 || f == 0xff {
            return b'|' as i32;
        }
        let digit = |x: i32| (b'0' as i32..=b'9' as i32).contains(&x);
        if !(digit(d) && digit(e) && digit(f)) {
            return b'|' as i32;
        }
        let v = (d - 48) * 100 + (e - 48) * 10 + (f - 48);
        if v > 0xff {
            b'|' as i32
        } else {
            v
        }
    }

    /// The next line that is not only a comment, without its trailing spaces: None at the end of the file, an error
    /// when the line holds `max` characters or more.
    pub(crate) fn line(&mut self, max: usize) -> Result<Option<Vec<u8>>, ()> {
        loop {
            let mut buf: Vec<u8> = Vec::new();
            loop {
                if buf.len() >= max {
                    // The rest of the line is read and the line is reported as too long.
                    loop {
                        let c = self.char();
                        if c == 10 || c == END_OF_FILE || c == COMMENT {
                            break;
                        }
                    }
                    return Err(());
                }
                let c = self.char();
                if c == 10 {
                    return Ok(Some(trim_spaces(buf)));
                }
                if c == END_OF_FILE {
                    if buf.is_empty() {
                        return Ok(None);
                    }
                    return Ok(Some(trim_spaces(buf)));
                }
                if c == COMMENT {
                    break;
                }
                buf.push(c as u8);
            }
            // A comment after some text ends the line; a line holding only a comment is skipped.
            if !buf.is_empty() {
                return Ok(Some(trim_spaces(buf)));
            }
        }
    }
}

fn trim_spaces(mut v: Vec<u8>) -> Vec<u8> {
    while v.last() == Some(&b' ') {
        v.pop();
    }
    v
}

/// The C library's atoi: leading white space, an optional sign, digits (saturating on overflow).
fn atoi(s: &[u8]) -> i32 {
    let mut i = 0;
    while i < s.len() && (s[i] == b' ' || (9..=13).contains(&s[i])) {
        i += 1;
    }
    let mut negative = false;
    if i < s.len() && (s[i] == b'-' || s[i] == b'+') {
        negative = s[i] == b'-';
        i += 1;
    }
    let mut v: i64 = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        v = (v * 10 + (s[i] - b'0') as i64).min(1 << 40);
        i += 1;
    }
    if negative {
        v = -v;
    }
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// The value on a factor line: the digits at the start are skipped, then everything up to the next digit, and the
/// number there is read (so a minus sign before the value is lost).
fn second_number(s: &[u8]) -> i32 {
    let mut i = 0;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
    }
    while i < s.len() && !s[i].is_ascii_digit() {
        i += 1;
    }
    if i >= s.len() {
        return 0;
    }
    atoi(&s[i..])
}

fn read_factor_file(data: &[u8], header: &[u8]) -> Result<[i32; 100], String> {
    let mut r = FactorReader { data, at: 0 };
    match r.line(300) {
        Ok(Some(l)) if l == header => {}
        _ => return Err(format!("the first line is not \"{}\"", String::from_utf8_lossy(header))),
    }
    let mut f = [0i32; 100];
    loop {
        let line = match r.line(81) {
            Ok(Some(l)) => l,
            // Reading stops here rather than reading an empty line again and again without end.
            Ok(None) => return Err("the file ends before the line -1".to_string()),
            Err(()) => return Err("a line is too long".to_string()),
        };
        let n = atoi(&line);
        let v = second_number(&line);
        if n < 0 {
            if n == -1 {
                return match r.line(300) {
                    Ok(Some(l)) if l == b"***" => Ok(f),
                    _ => Err("the line after -1 is not ***".to_string()),
                };
            }
            return Err(format!("factor number {n} is below -1"));
        }
        if let Some(slot) = f.get_mut(n as usize) {
            *slot = v;
        }
    }
}

/// The class flags of U+0000 to U+007F: 0x1 digit, 0x2 letter, 0x4 lower case, 0x8 upper case, 0x10 ends a sentence,
/// 0x20 can draw a horizontal rule, 0x40 can draw a vertical rule, 0x80, 0x100 and 0x200 the three kinds of "computer
/// text" characters, 0x400 closing punctuation, 0x800 opening punctuation.
#[rustfmt::skip]
const CLASSES: [u16; 128] = [
    0, 0, 0, 0, 0, 0, 0, 0, // 00
    0, 0, 0, 0, 0, 0, 0, 0, // 08
    0, 0, 0, 0, 0, 0, 0, 0, // 10
    0, 0, 0, 0, 0, 0, 0, 0, // 18
    0, 0x0750, 0x0c10, 0x05e0, 0x0100, 0x0700, 0, 0, // 20
    0x0840, 0x0750, 0x0cf0, 0x0ce0, 0x0700, 0x0c20, 0x0570, 0x0200, // 28
    0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, 0x0001, // 30
    0x0001, 0x0001, 0x0730, 0x0700, 0x0080, 0x00a0, 0x0080, 0x0710, // 38
    0x0080, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, // 40
    0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, // 48
    0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, 0x000a, // 50
    0x000a, 0x000a, 0x000a, 0x0880, 0x00c0, 0x0490, 0x0080, 0x00a0, // 58
    0x0080, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, // 60
    0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, // 68
    0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, 0x0006, // 70
    0x0006, 0x0006, 0x0006, 0x0880, 0x00c0, 0x0490, 0x00a0, 0, // 78
];

/// The class flags of any character. BrailleCraft's own above U+007F: the original reads U+0080 to U+00FF as code page
/// 437 bytes, so it loses most accented letters, and tests only the low byte of the characters above them.
fn class(c: u32) -> u32 {
    if let Some(&k) = CLASSES.get(c as usize) {
        return k as u32;
    }
    match char::from_u32(c) {
        Some('\u{201c}' | '\u{2018}' | '\u{ab}' | '\u{a1}' | '\u{bf}' | '\u{300c}' | '\u{300e}' | '\u{ff08}') => 0x800,
        Some('\u{201d}' | '\u{2019}' | '\u{bb}' | '\u{2026}' | '\u{3002}' | '\u{ff01}' | '\u{ff1f}' | '\u{300d}' | '\u{300f}' | '\u{ff09}') => 0x410,
        Some(c) if c.is_uppercase() => 0xa,
        Some(c) if c.is_alphabetic() => 6,
        Some(c) if c.is_numeric() => 1,
        _ => 0,
    }
}

/// A box drawing or block character as the sign that stands for it and its rule attributes: 0x10 part of a horizontal
/// rule, 0x04 part of a vertical one.
fn rule_sign(c: i32) -> Option<(u32, u32)> {
    Some(match c {
        0x2500 | 0x2501 | 0x2504 | 0x2505 | 0x2508 | 0x2509 | 0x254c | 0x254d | 0x2550 | 0x2574 | 0x2576 | 0x2578 | 0x257a | 0x257c | 0x257e | 0x2580 => ('=' as u32, 0x10),
        0x2502 | 0x2503 | 0x2506 | 0x2507 | 0x250a | 0x250b | 0x254e | 0x254f | 0x2551 | 0x2575 | 0x2577 | 0x2579 | 0x257b | 0x257d | 0x257f | 0x258c | 0x2590 => ('|' as u32, 4),
        0x2500..=0x2593 => ('+' as u32, 0x14),
        _ => return None,
    })
}

/// Trailing byte counts and offsets for the UTF-8 decoder (no validation: a lone trailing byte is itself, a lead
/// byte takes the next bytes whatever they are).
pub(crate) const TRAILING: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut i = 0xc0;
    while i < 256 {
        t[i] = if i < 0xe0 {
            1
        } else if i < 0xf0 {
            2
        } else if i < 0xf8 {
            3
        } else if i < 0xfc {
            4
        } else {
            5
        };
        i += 1;
    }
    t
};
pub(crate) const UTF8_OFFSETS: [u32; 6] = [0, 0x3080, 0xE2080, 0x3C82080, 0xFA082080, 0x82082080];

const ROWS: usize = 100;
const COLS: usize = 200;
const BOXES: usize = 200;

// Box kinds.
const BLOCK: i32 = 0x28;
const COMPUTER: i32 = 0x32;
const CENTRED: i32 = 100;
const LEFT_HEADING: i32 = 0x6e;
const CLOSE: i32 = 0x72;
const SALUTATION: i32 = 0x74;
const PAGE: i32 = 0x78;
const BODY: i32 = 0x82;
const FOOTER: i32 = 0x8c;
const COLUMN: i32 = 0xa0;
const PAGE_NUMBER: i32 = 200;
const RUNNING_FOOT: i32 = 0xd2;
const RUNNING_HEAD: i32 = 0xd6;
const HEADER: i32 = 0xf0;
const TABLE: i32 = 0x104;
const TABLE_COLUMN: i32 = 0x118;
const PARAGRAPH: i32 = 0x140;

/// Codes that differ by the output language (output factor 10: 0 English, 1 French, 2 Spanish).
const CODE_RUN_END: [&str; 3] = [" $tle", " $htt", " $tlp"];
const CODE_RUN_START: [&str; 3] = ["$tls ", "$htc ", "$tlc "];
const CODE_INDENT: [&str; 3] = ["$ind", "$aln", "$ind"];
const CODE_INDENT_1: [&str; 3] = ["$ind1", "$aln1", "$ind1"];
const CODE_KEEP_END: [&str; 3] = ["$kpe", "$rnt", "$rnp"];
const CODE_KEEP_START: [&str; 3] = ["$kps", "$rnc", "$rnc"];
const CODE_SKIP: [&str; 3] = ["$l $sl1", "$l $sl1", "$l $pl1"];
const CODE_PAGE: [&str; 3] = ["$leaf- ", "$pof- ", "$leaf- "];

/// A rectangle of the page and its place in the box tree.
#[derive(Debug, Clone, Copy)]
struct Bx {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    kind: i32,
    /// Paragraph: continued from the previous page or column. Blocked text: an outline.
    flag: i32,
    parent: i32,
    first: i32,
    prev: i32,
    next: i32,
}

const NO_BOX: Bx = Bx { left: -1, right: -1, top: -1, bottom: -1, kind: -1, flag: -1, parent: -1, first: -1, prev: -1, next: -1 };

/// A rule line pattern: rows of up to five cells. 'c' the character found, 'h' any horizontal rule character, 'e'
/// any vertical rule character, 'r' a character that is both, ' ' a space, '?' anything.
struct Pattern {
    rows: usize,
    cols: usize,
    cells: [&'static [u8]; 4],
}

const fn pat(rows: usize, cols: usize, cells: [&'static [u8]; 4]) -> Pattern {
    Pattern { rows, cols, cells }
}

const HORIZONTAL_PLUS: [Pattern; 5] = [
    pat(1, 4, [b"cccc", b"", b"", b""]),
    pat(2, 3, [b"ccc", b"ccc", b"", b""]),
    pat(1, 5, [b"c c c", b"", b"", b""]),
    pat(1, 4, [b"chhh", b"", b"", b""]),
    pat(1, 4, [b"hhhc", b"", b"", b""]),
];
const HORIZONTAL_DOT: [Pattern; 3] = [
    pat(1, 5, [b"ccccc", b"", b"", b""]),
    pat(2, 4, [b"cccc", b"cccc", b"", b""]),
    pat(1, 5, [b"c c c", b"", b"", b""]),
];
const HORIZONTAL_OTHER: [Pattern; 5] = [
    pat(1, 4, [b"cccc", b"", b"", b""]),
    pat(2, 3, [b"ccc", b"ccc", b"", b""]),
    pat(1, 5, [b"c c c", b"", b"", b""]),
    pat(1, 4, [b"cccr", b"", b"", b""]),
    pat(1, 4, [b"rccc", b"", b"", b""]),
];
const VERTICAL_PLUS: [Pattern; 4] = [
    pat(4, 1, [b"c", b"c", b"c", b"c"]),
    pat(2, 2, [b"cc", b"cc", b"", b""]),
    pat(4, 1, [b"e", b"e", b"e", b"c"]),
    pat(4, 1, [b"c", b"e", b"e", b"e"]),
];
const VERTICAL_DOT: [Pattern; 5] = [
    pat(1, 5, [b"ccccc", b"", b"", b""]),
    pat(2, 3, [b"ccc", b"ccc", b"", b""]),
    pat(3, 2, [b"cc", b"cc", b"cc", b""]),
    pat(1, 5, [b"c c c", b"", b"", b""]),
    pat(2, 3, [b"c c", b"c c", b"", b""]),
];
const VERTICAL_OTHER: [Pattern; 4] = [
    pat(4, 1, [b"c", b"c", b"c", b"c"]),
    pat(2, 2, [b"cc", b"cc", b"", b""]),
    pat(4, 1, [b"c", b"c", b"c", b"r"]),
    pat(4, 1, [b"r", b"c", b"c", b"c"]),
];

struct Engine<'a> {
    /// Input factors (g) and output factors (b).
    g: [i32; 100],
    b: [i32; 100],
    lang: usize,
    /// Output line width: 0.
    out_width: i32,
    input: &'a [u8],
    at: usize,
    // Word reader: the word read ahead, the delimiter to give before it and the one after it.
    word: [i32; 200],
    word_len: i32,
    word_pos: i32,
    word_delim: i32,
    word_next: i32,
    // The page: characters, attributes from reading (bit 1 underlined or the same character struck over, which
    // sets 0x40 too, bit 2 a different character struck over, 0x20 accented letter, 0x10 and 0x04 horizontal and vertical rule) and output
    // marks (1 underline starts, 2 ends after it, 0x40 bold starts, 4 ends after it, 8 rule cell at a line edge, 0x10 accent prefix, 0x20 single quote to write as a backquote).
    chars: Vec<[u32; COLS]>,
    attrs: Vec<[u32; COLS]>,
    marks: Vec<[u32; COLS]>,
    depth: i32,
    width: i32,
    boxes: Vec<Bx>,
    free: i32,
    /// Text columns on this page, and whether the page's lines are often broken with hyphens.
    ncols: i32,
    hyphenated: bool,
    hyphen_lines: i32,
    hyphen_ends: i32,
    /// The last paragraph of the previous column: blank cells after its last line and whether it ended a sentence.
    prev_room: i32,
    prev_sentence: i32,
    salutation_seen: bool,
    /// What the last box written ended with: 1 a skipped line or block end, 2 a page number, 0 anything else.
    last_kind: i32,
    running_head_seen: bool,
    col_level: [i32; COLS + 1],
    row_item: [i32; ROWS + 1],
    out: Vec<u8>,
}

/// Turns a formatted text file into running text with style codes (UTF-8, one line feed after each line).
///
pub fn pimbri(input: &[u8], factors: &Factors) -> Vec<u8> {
    let mut e = Engine::new(input, factors);
    // The word reader is one word ahead: a last page of one word is still to be written when the input is read.
    while e.at < e.input.len() || e.word_pos < e.word_len {
        e.page();
    }
    e.out
}

/// A text whose lines are whole paragraphs as running text with style codes, as `pimbri` writes it: each line that is not
/// empty a paragraph of the "para." style, "$" doubled where it does not begin a sum.
pub fn paragraph_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        out.push_str("$es~para.\n");
        let mut rest = line.chars().peekable();
        while let Some(c) = rest.next() {
            out.push(c);
            if c == '$' && !rest.peek().is_some_and(|n| matches!(n, '0'..='9' | '.' | ',')) {
                out.push('$');
            }
        }
        if line.ends_with('-') {
            out.push('-');
        }
        out.push_str("\n$ee~para.\n");
    }
    out
}

impl<'a> Engine<'a> {
    fn new(input: &'a [u8], f: &Factors) -> Engine<'a> {
        let lang = if (0..=2).contains(&f.book[10]) { f.book[10] as usize } else { 0 };
        Engine {
            g: f.genl,
            b: f.book,
            lang,
            out_width: 0,
            input,
            at: 0,
            word: [0; 200],
            word_len: 0,
            word_pos: 0,
            word_delim: 0,
            word_next: 0,
            chars: vec![[0; COLS]; ROWS],
            attrs: vec![[0; COLS]; ROWS],
            marks: vec![[0; COLS]; ROWS],
            depth: 0,
            width: 0,
            boxes: vec![NO_BOX; BOXES],
            free: -1,
            ncols: 0,
            hyphenated: false,
            hyphen_lines: 0,
            hyphen_ends: 0,
            prev_room: i32::MAX,
            prev_sentence: 1,
            salutation_seen: false,
            last_kind: 0,
            running_head_seen: false,
            col_level: [-1; COLS + 1],
            row_item: [-1; ROWS + 1],
            out: Vec::new(),
        }
    }

    // ----- Cells -----

    fn ok(r: i32, c: i32) -> bool {
        (0..ROWS as i32).contains(&r) && (0..COLS as i32).contains(&c)
    }

    fn ch(&self, r: i32, c: i32) -> u32 {
        if Self::ok(r, c) {
            self.chars[r as usize][c as usize]
        } else {
            0
        }
    }

    /// A cell as most tests look at it: a character above U+007F is ink of no kind (0xFF).
    fn lo(&self, r: i32, c: i32) -> u8 {
        u8::try_from(self.ch(r, c)).ok().filter(u8::is_ascii).unwrap_or(0xff)
    }

    fn attr(&self, r: i32, c: i32) -> u32 {
        if Self::ok(r, c) {
            self.attrs[r as usize][c as usize]
        } else {
            0
        }
    }

    fn mark(&self, r: i32, c: i32) -> u32 {
        if Self::ok(r, c) {
            self.marks[r as usize][c as usize]
        } else {
            0
        }
    }

    fn add_mark(&mut self, r: i32, c: i32, bits: u32) {
        if Self::ok(r, c) {
            self.marks[r as usize][c as usize] |= bits;
        }
    }

    fn add_attr(&mut self, r: i32, c: i32, bits: u32) {
        if Self::ok(r, c) {
            self.attrs[r as usize][c as usize] |= bits;
        }
    }

    /// Class flags of a cell.
    fn class_full(&self, r: i32, c: i32) -> u32 {
        class(self.ch(r, c))
    }

    /// Class flags of a cell as `lo` gives it (0 above U+007F).
    fn class_low(b: u8) -> u32 {
        CLASSES.get(b as usize).map_or(0, |&k| k as u32)
    }

    fn bx(&self, i: usize) -> Bx {
        self.boxes.get(i).copied().unwrap_or(NO_BOX)
    }

    // ----- Reading -----

    fn read_byte(&mut self) -> i32 {
        match self.input.get(self.at) {
            Some(&b) => {
                self.at += 1;
                b as i32
            }
            None => -1,
        }
    }

    /// One UTF-8 character, or -1 at the end of the input (also when the end cuts a sequence short). Values above
    /// 0x7FFFFFFF become U+FFFD.
    fn decode(&mut self) -> i32 {
        let first = self.read_byte();
        if first < 0 {
            return -1;
        }
        let extra = TRAILING[first as usize] as usize;
        let mut acc: u32 = 0;
        let mut b = first as u32;
        for _ in 0..extra {
            acc = acc.wrapping_add(b).wrapping_mul(64);
            let next = self.read_byte();
            if next < 0 {
                return -1;
            }
            b = next as u32;
        }
        acc = acc.wrapping_add(b);
        let v = acc.wrapping_sub(UTF8_OFFSETS[extra]);
        if v > 0x7fff_ffff {
            0xfffd
        } else {
            v as i32
        }
    }

    /// The word reader: hands out the characters of a word, and before each word the delimiter that preceded it
    /// (space, line feed, carriage return, form feed, -1 at the end). A tab is one space; other control characters
    /// except backspace are dropped. A word holds at most 200 characters (a longer one goes on as a new word after a
    /// line feed); when the word does not fit in `room` cells its delimiter is given as a line feed.
    fn token(&mut self, room: i32) -> i32 {
        loop {
            if self.word_delim == -1 {
                return -1;
            }
            if self.word_next == 0 || self.word_len <= self.word_pos {
                self.word_delim = self.word_next;
                if self.word_delim == -1 {
                    return -1;
                }
                let mut n = 0usize;
                loop {
                    if n >= 200 {
                        self.word_next = 10;
                        break;
                    }
                    let c = self.decode();
                    if c < 0x21 && c != 8 {
                        if c == 0x20 || c == 10 || c == 13 || c == 12 || c == -1 {
                            self.word_next = c;
                            break;
                        }
                        if c == 9 {
                            self.word_next = 0x20;
                            break;
                        }
                        continue;
                    }
                    self.word[n] = c;
                    n += 1;
                }
                self.word_len = n as i32;
                self.word_pos = 0;
                if self.word_delim != 0 {
                    if room < self.word_len {
                        return 10;
                    }
                    return self.word_delim;
                }
            }
            if self.word_pos < self.word_len {
                let c = self.word[self.word_pos as usize];
                self.word_pos += 1;
                return c;
            }
        }
    }

    fn clear_row(&mut self, r: usize) {
        self.chars[r] = [0; COLS];
        self.attrs[r] = [0; COLS];
    }

    /// Reads one page into the grid, then sets the depth and width, removes double spacing and clears the marks.
    fn read_page(&mut self) {
        self.depth = 0;
        self.width = 0;
        let mut ink = [false; ROWS];
        self.clear_row(0);
        // The rows typed over: something printed after a carriage return or a backspace.
        let mut over = [false; ROWS];
        let mut back = false;
        let mut row = 0usize;
        let mut col: i32 = 0;
        loop {
            let t = self.token(COLS as i32 - col);
            if t < 0x20 {
                back = matches!(t, 13 | 8) && (back || col != 0);
                match t {
                    13 => col = 0,
                    10 => {
                        if row + 1 < ROWS {
                            row += 1;
                            self.clear_row(row);
                            col = 0;
                        } else {
                            break;
                        }
                    }
                    8 => {
                        if col != 0 {
                            col -= 1;
                        }
                    }
                    12 | -1 => break,
                    // 0x1A is ignored; nothing else below 0x20 comes from the word reader.
                    _ => {}
                }
                continue;
            }
            if col < COLS as i32 {
                over[row] |= back;
                let c = col as usize;
                let cell = self.chars[row][c];
                if t == 0x5f {
                    // An underscore underlines the cell.
                    self.attrs[row][c] |= 1;
                    if cell == 0 {
                        self.chars[row][c] = 0x20;
                    }
                } else if t == 0x20 {
                    if cell == 0 {
                        self.chars[row][c] = 0x20;
                    }
                } else {
                    ink[row] = true;
                    let (stored, at) = rule_sign(t).unwrap_or((t as u32, 0));
                    if cell == 0 || cell == 0x20 {
                        self.chars[row][c] = stored;
                        self.attrs[row][c] = at;
                    } else if cell == stored {
                        self.attrs[row][c] |= 0x41;
                    } else {
                        self.attrs[row][c] |= 2;
                    }
                }
                col += 1;
            }
            if self.width < col {
                self.width = col;
            }
        }
        // BrailleCraft's own: on a line that is not typed over an underscore is itself (the original takes it for the
        // underlining of a space, and an address or the room for an answer loses it).
        for r in (0..=row).filter(|&r| !over[r]) {
            for (cell, at) in self.chars[r].iter_mut().zip(&mut self.attrs[r]) {
                if *at & 1 != 0 && *cell == 0x20 {
                    (*cell, *at) = (0x5f, 0);
                    ink[r] = true;
                }
            }
        }
        let mut depth = row as i32;
        if self.chars[row][0] != 0 {
            depth += 1;
        }
        let width = self.width;
        for r in 0..depth as usize {
            let mut c = width - 1;
            while c >= 0 && self.chars[r][c as usize] == 0 {
                self.chars[r][c as usize] = 0x20;
                c -= 1;
            }
        }
        // Blank columns at the right and blank rows at the bottom are taken off.
        let mut width = width;
        while width > 0 && (0..depth as usize).all(|r| self.chars[r][(width - 1) as usize] == 0x20) {
            width -= 1;
        }
        while depth > 0 && (0..width as usize).all(|c| self.chars[(depth - 1) as usize][c] == 0x20) {
            depth -= 1;
        }
        // Double spacing: k blank rows go after every row that has text, k being the shortest run of blank rows
        // between two such rows (at most input factor 37; the run before the first counts as long enough).
        let mut k = self.g[37];
        if k > 0 && self.g[38] <= depth {
            let mut run = k;
            for &has_ink in ink.iter().take(depth as usize) {
                if !has_ink {
                    run = run.wrapping_add(1);
                } else {
                    if run < k {
                        k = run;
                        if run == 0 {
                            break;
                        }
                    }
                    run = 0;
                }
            }
            if k > 0 {
                let mut dest = 0usize;
                let mut r = 0usize;
                while r < depth as usize {
                    if dest != r {
                        for c in 0..width as usize {
                            self.chars[dest][c] = self.chars[r][c];
                            self.attrs[dest][c] = self.attrs[r][c];
                        }
                    }
                    dest += 1;
                    if ink[r] {
                        r = r.saturating_add(k as usize);
                    }
                    r = r.saturating_add(1);
                }
                depth = dest as i32;
            }
        }
        for r in 0..depth as usize {
            for c in 0..width as usize {
                self.marks[r][c] = 0;
            }
        }
        self.depth = depth;
        self.width = width;
    }

    // ----- Rule lines -----

    /// Marks the characters that form rule lines: horizontal ones get attribute 0x10, vertical ones 0x04.
    fn find_rules(&mut self) {
        for r in 0..self.depth {
            for c in 0..self.width {
                let b = self.lo(r, c);
                if b != b'_' && Self::class_low(b) & 0x20 != 0 && self.attr(r, c) & 0x10 == 0 {
                    let pats: &[Pattern] = match b {
                        b'+' => &HORIZONTAL_PLUS,
                        b'.' => &HORIZONTAL_DOT,
                        _ => &HORIZONTAL_OTHER,
                    };
                    for p in pats {
                        if self.rule_match(1, p, r, c, b) {
                            break;
                        }
                    }
                }
            }
        }
        for c in 0..self.width {
            for r in 0..self.depth {
                let b = self.lo(r, c);
                if Self::class_low(b) & 0x40 != 0 && self.attr(r, c) & 4 == 0 {
                    let pats: &[Pattern] = match b {
                        b'+' => &VERTICAL_PLUS,
                        b'.' => &VERTICAL_DOT,
                        _ => &VERTICAL_OTHER,
                    };
                    for p in pats {
                        if self.rule_match(2, p, r, c, b) {
                            break;
                        }
                    }
                }
            }
        }
    }

    /// Tries a pattern with each of its 'c' cells placed on (row, col); on a match marks its cells (direction 1
    /// horizontal, 2 vertical).
    fn rule_match(&mut self, dir: i32, p: &Pattern, row: i32, col: i32, b: u8) -> bool {
        let mut grid = [[b'?'; 5]; 5];
        for (i, line) in p.cells.iter().enumerate().take(p.rows.min(4)) {
            for (j, &x) in line.iter().enumerate().take(p.cols.min(5)) {
                grid[i][j] = x;
            }
        }
        for ar in 0..p.rows {
            for ac in 0..p.cols {
                if grid[ar][ac] != b'c' {
                    continue;
                }
                let mut ok = true;
                'rows: for (pr, prow) in grid.iter().enumerate().take(p.rows) {
                    for (pc, &want) in prow.iter().enumerate().take(p.cols) {
                        if !ok {
                            break 'rows;
                        }
                        if want == b'?' || (pr == ar && pc == ac) {
                            continue;
                        }
                        let rr = row + pr as i32 - ar as i32;
                        let cc = col + pc as i32 - ac as i32;
                        let x = if rr < 0 || rr >= self.depth || cc < 0 || cc >= self.width { 0x20 } else { self.lo(rr, cc) };
                        ok = match want {
                            b' ' => x == 0x20,
                            b'c' => x == b,
                            b'e' => Self::class_low(x) & 0x40 != 0,
                            b'h' => Self::class_low(x) & 0x20 != 0,
                            b'n' => x != 0x20,
                            b'r' => Self::class_low(x) & 0x60 == 0x60,
                            other => x == other,
                        };
                    }
                }
                if ok {
                    for (pr, prow) in grid.iter().enumerate().take(p.rows) {
                        for (pc, &want) in prow.iter().enumerate().take(p.cols) {
                            let rr = row + pr as i32 - ar as i32;
                            let cc = col + pc as i32 - ac as i32;
                            if rr < 0 || rr >= self.depth || cc < 0 || cc >= self.width {
                                continue;
                            }
                            match want {
                                b'c' => self.add_attr(rr, cc, if dir == 1 { 0x10 } else { 4 }),
                                b'e' => self.add_attr(rr, cc, 4),
                                b'h' => self.add_attr(rr, cc, 0x10),
                                b'r' => self.add_attr(rr, cc, 0x14),
                                _ => {}
                            }
                        }
                    }
                    return true;
                }
            }
        }
        false
    }

    // ----- Box tree -----

    fn alloc(&mut self) -> Option<usize> {
        if self.free < 0 {
            // Running out of the 200 boxes leaves the box out.
            return None;
        }
        let i = self.free as usize;
        self.free = self.bx(i).next;
        Some(i)
    }

    fn release(&mut self, i: usize) {
        if let Some(b) = self.boxes.get_mut(i) {
            b.next = self.free;
            self.free = i as i32;
        }
    }

    fn free_tree(&mut self, i: usize) {
        let mut c = self.bx(i).first;
        while c >= 0 {
            let next = self.bx(c as usize).next;
            self.free_tree(c as usize);
            c = next;
        }
        self.release(i);
    }

    /// Puts `child` under `parent`, after the sibling `after` (or first when `after` is below 0).
    fn link(&mut self, child: usize, parent: usize, after: i32) {
        if after < 0 {
            self.boxes[child].next = self.boxes[parent].first;
            self.boxes[parent].first = child as i32;
        } else {
            self.boxes[child].next = self.boxes[after as usize].next;
            self.boxes[after as usize].next = child as i32;
        }
        self.boxes[child].prev = after;
        let n = self.boxes[child].next;
        if n >= 0 {
            self.boxes[n as usize].prev = child as i32;
        }
        self.boxes[child].parent = parent as i32;
    }

    fn unlink(&mut self, child: usize) {
        let parent = self.boxes[child].parent;
        self.boxes[child].parent = -1;
        let prev = self.boxes[child].prev;
        let next = self.boxes[child].next;
        if next >= 0 {
            self.boxes[next as usize].prev = prev;
        }
        self.boxes[child].prev = -1;
        if prev < 0 {
            if parent >= 0 {
                self.boxes[parent as usize].first = next;
            }
        } else {
            self.boxes[prev as usize].next = next;
        }
        self.boxes[child].next = -1;
    }

    /// A new box with the given rectangle and kind, linked under `parent` after `after`.
    #[allow(clippy::too_many_arguments)]
    fn add_box(&mut self, parent: usize, after: i32, left: i32, right: i32, top: i32, bottom: i32, kind: i32) -> Option<usize> {
        let i = self.alloc()?;
        let b = &mut self.boxes[i];
        b.first = -1;
        b.left = left;
        b.right = right;
        b.top = top;
        b.bottom = bottom;
        b.kind = kind;
        self.link(i, parent, after);
        Some(i)
    }

    /// Adds a box and tests it as its kind; on failure takes it out again.
    #[allow(clippy::too_many_arguments)]
    fn attempt(&mut self, parent: usize, after: i32, left: i32, right: i32, top: i32, bottom: i32, kind: i32) -> Option<usize> {
        let i = self.add_box(parent, after, left, right, top, bottom, kind)?;
        if self.classify(i) {
            Some(i)
        } else {
            self.unlink(i);
            self.free_tree(i);
            None
        }
    }

    // ----- Measures -----

    /// Cells before the first visible character of a row of the box (the box width when there is none).
    fn first_ink(&self, i: usize, r: i32) -> i32 {
        let b = self.bx(i);
        let mut c = b.left;
        while c <= b.right && self.lo(r, c) < 0x21 {
            c += 1;
        }
        c - b.left
    }

    /// Blank cells after the last visible character of a row of the box.
    fn end_room(&self, i: usize, r: i32) -> i32 {
        let b = self.bx(i);
        let mut c = b.right;
        while c >= b.left && self.lo(r, c) < 0x21 {
            c -= 1;
        }
        b.right - c
    }

    /// Length of the visible run at the left edge of a row of the box.
    fn first_word(&self, i: usize, r: i32) -> i32 {
        let b = self.bx(i);
        let mut c = b.left;
        while c <= b.right && self.lo(r, c) > 0x20 {
            c += 1;
        }
        c - b.left
    }

    /// The last visible character of a row of the box ends a sentence.
    fn ends_sentence(&self, i: usize, r: i32) -> bool {
        let b = self.bx(i);
        let mut c = b.right;
        while c >= b.left {
            let x = self.lo(r, c);
            if x > 0x20 {
                return self.class_full(r, c) & 0x10 != 0;
            }
            c -= 1;
        }
        false
    }

    /// The low byte of the last visible character of a row of the box, 0 when there is none.
    fn last_ink(&self, i: usize, r: i32) -> u8 {
        let b = self.bx(i);
        let mut c = b.right;
        while c >= b.left {
            let x = self.lo(r, c);
            if x > 0x20 {
                return x;
            }
            c -= 1;
        }
        0
    }

    /// The first letter of a row of the box is a capital.
    fn row_starts_upper(&self, i: usize, r: i32) -> bool {
        let b = self.bx(i);
        for c in b.left..=b.right {
            let k = self.class_full(r, c);
            if k & 2 != 0 {
                return k & 8 != 0;
            }
        }
        false
    }

    /// The first letter of the box is a capital.
    fn box_starts_upper(&self, i: usize) -> bool {
        let b = self.bx(i);
        for r in b.top..=b.bottom {
            for c in b.left..=b.right {
                let k = self.class_full(r, c);
                if k & 2 != 0 {
                    return k & 8 != 0;
                }
            }
        }
        false
    }

    /// Capital letters per letters, times 10000.
    fn caps(&self, i: usize) -> i32 {
        let b = self.bx(i);
        let (mut letters, mut upper) = (0i32, 0i32);
        for r in b.top..=b.bottom {
            for c in b.left..=b.right {
                let k = self.class_full(r, c);
                if k & 2 != 0 {
                    letters += 1;
                    if k & 8 != 0 {
                        upper += 1;
                    }
                }
            }
        }
        if letters == 0 {
            0
        } else {
            upper * 10000 / letters
        }
    }

    /// The cells from `from` to `to` of a row are all blank.
    fn blank_span(&self, r: i32, from: i32, to: i32) -> bool {
        (from..=to).all(|c| self.lo(r, c) <= 0x20)
    }

    /// The text from `from` to `to` of a row starts with an enumerator: one letter, or digits and punctuation, with
    /// any non-alphanumeric characters before (a., A), 12., (b), 3). With `stop` the enumerator only has to be
    /// followed by a blank; without, nothing else may follow it.
    fn enumerator(&self, r: i32, from: i32, to: i32, stop: bool) -> bool {
        let mut state = 1;
        for c in from..=to {
            let x = self.lo(r, c);
            let k = Self::class_low(x);
            match state {
                1 => {
                    if x > 0x20 {
                        state = if k & 2 != 0 {
                            2
                        } else if k & 1 != 0 {
                            3
                        } else {
                            4
                        };
                    }
                }
                2 => {
                    if x < 0x21 {
                        if stop {
                            return true;
                        }
                        state = 5;
                    } else if k & 2 != 0 {
                        return false;
                    } else {
                        state = 3;
                    }
                }
                3 => {
                    if x < 0x21 {
                        if stop {
                            return true;
                        }
                        state = 5;
                    } else if k & 2 != 0 {
                        state = 2;
                    }
                }
                4 => {
                    if x < 0x21 {
                        return false;
                    }
                    if k & 2 != 0 {
                        state = 2;
                    } else if k & 1 != 0 {
                        state = 3;
                    }
                }
                _ => {
                    if x > 0x20 {
                        return false;
                    }
                }
            }
        }
        matches!(state, 2 | 3 | 5)
    }

    /// The column where a right margin is measured from: the box's right edge, or further right when the box is
    /// narrower than an assumed page width (input factor 42, divided among the text columns).
    fn right_limit(&self, i: usize) -> i32 {
        let b = self.bx(i);
        let mut v = self.g[42];
        if self.ncols > 1 {
            v /= self.ncols;
        }
        v = v.wrapping_sub(1).wrapping_add(b.left);
        v.max(b.right)
    }

    /// The column runs of the box separated by enough blank columns (input factor 33 for boxes less tall than factor
    /// 32, else factor 34) or by one column of vertical rule. The last run ends at the box's right edge.
    fn segments(&self, i: usize) -> Vec<(i32, i32)> {
        let b = self.bx(i);
        let gap = (if b.bottom - b.top < self.g[32] { self.g[33] } else { self.g[34] }).max(1);
        let mut segs: Vec<(i32, i32)> = Vec::new();
        let mut open = false;
        let mut last = 0;
        for c in b.left..=b.right {
            let mut empty = true;
            let mut rule = false;
            for r in b.top..=b.bottom {
                if self.lo(r, c) > 0x20 {
                    empty = false;
                    if self.attr(r, c) & 4 == 0 {
                        rule = false;
                        break;
                    }
                    rule = true;
                }
            }
            if empty || rule {
                if open && (rule || c - last >= gap) {
                    if let Some(s) = segs.last_mut() {
                        s.1 = last;
                    }
                    open = false;
                }
            } else {
                last = c;
                if !open {
                    segs.push((c, 0));
                    open = true;
                }
            }
        }
        if open {
            if let Some(s) = segs.last_mut() {
                s.1 = b.right;
            }
        }
        segs
    }

    /// The row runs of the box separated by blank rows (a row of horizontal rule counts as blank).
    fn row_groups(&self, i: usize) -> Vec<(i32, i32)> {
        let b = self.bx(i);
        let mut groups: Vec<(i32, i32)> = Vec::new();
        let mut open = false;
        let mut last = 0;
        for r in b.top..=b.bottom {
            let mut empty = true;
            let mut rule = false;
            for c in b.left..=b.right {
                if self.lo(r, c) > 0x20 {
                    empty = false;
                    if self.attr(r, c) & 0x10 == 0 {
                        rule = false;
                        break;
                    }
                    rule = true;
                }
            }
            if empty || rule {
                if open && (rule || r - last > 0) {
                    if let Some(g) = groups.last_mut() {
                        g.1 = last;
                    }
                    open = false;
                }
            } else {
                last = r;
                if !open {
                    groups.push((r, 0));
                    open = true;
                }
            }
        }
        if open {
            if let Some(g) = groups.last_mut() {
                g.1 = b.bottom;
            }
        }
        groups
    }

    fn col_has_ink(&self, b: &Bx, c: i32) -> bool {
        (b.top..=b.bottom).any(|r| self.lo(r, c) > 0x20)
    }

    fn row_has_ink(&self, b: &Bx, r: i32) -> bool {
        (b.left..=b.right).any(|c| self.lo(r, c) > 0x20)
    }

    /// Moves the box's left edge to its first column with text. The search
    /// stops at the page's last column and leaves the edge when nothing is found.
    fn trim_left(&mut self, i: usize) {
        let b = self.bx(i);
        let mut c = b.left.max(0);
        while c < COLS as i32 {
            if self.col_has_ink(&b, c) {
                self.boxes[i].left = c;
                return;
            }
            c += 1;
        }
    }

    fn trim_right(&mut self, i: usize) {
        let b = self.bx(i);
        let mut c = b.right.min(COLS as i32 - 1);
        while c >= 0 {
            if self.col_has_ink(&b, c) {
                self.boxes[i].right = c;
                return;
            }
            c -= 1;
        }
    }

    fn trim_top(&mut self, i: usize) {
        let b = self.bx(i);
        let mut r = b.top.max(0);
        while r < ROWS as i32 {
            if self.row_has_ink(&b, r) {
                self.boxes[i].top = r;
                return;
            }
            r += 1;
        }
    }

    fn trim_bottom(&mut self, i: usize) {
        let b = self.bx(i);
        let mut r = b.bottom.min(ROWS as i32 - 1);
        while r >= 0 {
            if self.row_has_ink(&b, r) {
                self.boxes[i].bottom = r;
                return;
            }
            r -= 1;
        }
    }

    // ----- Analysis -----

    fn classify(&mut self, i: usize) -> bool {
        match self.bx(i).kind {
            BLOCK => self.is_block(i),
            COMPUTER => self.is_computer_text(i),
            CENTRED => self.is_centred(i),
            LEFT_HEADING => self.is_left_heading(i),
            CLOSE => self.is_close(i),
            SALUTATION => self.is_salutation(i),
            PAGE => self.analyse_page(i),
            BODY => self.analyse_body(i),
            FOOTER => self.is_header(i, RUNNING_FOOT),
            COLUMN => self.analyse_column(i),
            PAGE_NUMBER => self.is_page_number(i),
            HEADER => self.is_header(i, RUNNING_HEAD),
            TABLE => self.is_table(i),
            _ => true,
        }
    }

    /// The page: a one-line first group may be a header and a one-line last group a footer (each must hold a page
    /// number); the rest is the body.
    fn analyse_page(&mut self, i: usize) -> bool {
        self.trim_top(i);
        self.trim_bottom(i);
        self.trim_left(i);
        self.trim_right(i);
        let groups = self.row_groups(i);
        let n = groups.len();
        if n == 0 {
            // Only rule lines: nothing is written.
            return false;
        }
        let b = self.bx(i);
        let mut header = false;
        let mut footer = false;
        let mut last: i32 = -1;
        if n > 1 {
            if self.g[46] == 0 && groups[0].0 == groups[0].1 {
                if let Some(h) = self.attempt(i, -1, b.left, b.right, groups[0].0, groups[0].1, HEADER) {
                    header = true;
                    last = h as i32;
                }
            }
            let g = groups[n - 1];
            if self.g[47] == 0 && (!header || n > 2) && g.0 == g.1 {
                if let Some(f) = self.attempt(i, last, b.left, b.right, g.0, g.1, FOOTER) {
                    footer = true;
                    last = f as i32;
                }
            }
        }
        let top = if header { groups[1].0 } else { groups[0].0 };
        let bottom = if footer { groups[n - 2].1 } else { groups[n - 1].1 };
        if let Some(body) = self.add_box(i, last, b.left, b.right, top, bottom, BODY) {
            self.classify(body);
        }
        true
    }

    /// A header or footer line: at most two parts, one of them a page number; the other becomes the running head or
    /// foot.
    fn is_header(&mut self, i: usize, running: i32) -> bool {
        self.trim_left(i);
        self.trim_right(i);
        let segs = self.segments(i);
        if segs.len() >= 3 {
            return false;
        }
        let b = self.bx(i);
        let mut found = None;
        for (k, s) in segs.iter().enumerate() {
            if self.attempt(i, -1, s.0, s.1, b.top, b.bottom, PAGE_NUMBER).is_some() {
                found = Some(k);
                break;
            }
        }
        let Some(k) = found else { return false };
        if segs.len() > 1 {
            let other = if k == 0 { 1 } else { 0 };
            self.add_box(i, -1, segs[other].0, segs[other].1, b.top, b.bottom, running);
        }
        true
    }

    /// A page number: "-...-", "(...)" or "[...]" around it is taken off; the text may hold one space, at column 4
    /// or before and after a word starting with "P" or "p" (the number follows it); it must hold a digit.
    fn is_page_number(&mut self, i: usize) -> bool {
        let b = self.bx(i);
        let r = b.top;
        let first = self.lo(r, b.left);
        let last = self.lo(r, b.right);
        if (first == b'-' && last == b'-') || (first == b'(' && last == b')') || (first == b'[' && last == b']') {
            self.boxes[i].left += 1;
            self.boxes[i].right -= 1;
            if self.boxes[i].right < self.boxes[i].left {
                return false;
            }
            self.trim_left(i);
            if self.boxes[i].right < self.boxes[i].left {
                return false;
            }
            self.trim_right(i);
            if self.boxes[i].right < self.boxes[i].left {
                return false;
            }
        }
        let b = self.bx(i);
        let mut space = -1;
        for c in b.left..=b.right {
            if self.lo(r, c) == b' ' {
                if space >= 0 {
                    return false;
                }
                space = c;
            }
        }
        if space >= 0 {
            // The column is counted from the page's left edge, not the box's.
            if space > 4 {
                return false;
            }
            let f = self.lo(r, b.left);
            if f != b'P' && f != b'p' {
                return false;
            }
            self.boxes[i].left = space + 1;
        }
        let b = self.bx(i);
        (b.left..=b.right).any(|c| self.class_full(r, c) & 1 != 0)
    }

    /// The body: text columns when it splits into 2 to factor 44 parts whose widths differ by at most factor 45 and
    /// it has at most factor 43 row groups; otherwise one column.
    fn analyse_body(&mut self, i: usize) -> bool {
        let b = self.bx(i);
        let segs = self.segments(i);
        let mut columns = false;
        if segs.len() > 1 && segs.len() as i64 <= self.g[44] as i64 {
            let widest = segs.iter().map(|s| s.1 - s.0 + 1).max().unwrap_or(0);
            let narrowest = segs.iter().map(|s| s.1 - s.0 + 1).min().unwrap_or(0);
            if (widest - narrowest) as i64 <= self.g[45] as i64 && self.row_groups(i).len() as i64 <= self.g[43] as i64 {
                columns = true;
            }
        }
        if !columns {
            self.ncols = 1;
            if let Some(c) = self.add_box(i, -1, b.left, b.right, b.top, b.bottom, COLUMN) {
                self.classify(c);
            }
        } else {
            self.ncols = segs.len() as i32;
            let mut prev: i32 = -1;
            for s in &segs {
                if let Some(c) = self.add_box(i, prev, s.0, s.1, b.top, b.bottom, COLUMN) {
                    self.classify(c);
                    prev = c as i32;
                }
            }
        }
        true
    }

    /// A column: each row group is classified in turn.
    fn analyse_column(&mut self, i: usize) -> bool {
        let col = self.bx(i);
        let groups = self.row_groups(i);
        let n = groups.len();
        let mut last: i32 = -1;
        let mut k = 0usize;
        while k < n {
            let (top, bottom) = groups[k];
            let mut found = self.attempt(i, last, col.left, col.right, top, bottom, COMPUTER);
            if k + 1 < n && found.is_none() {
                found = self.attempt(i, last, col.left, col.right, top, bottom, CENTRED);
                if found.is_none() {
                    found = self.attempt(i, last, col.left, col.right, top, bottom, LEFT_HEADING);
                }
            }
            if found.is_none() {
                found = self.attempt(i, last, col.left, col.right, top, bottom, TABLE);
            }
            if found.is_none() && top == bottom {
                if !self.salutation_seen {
                    // Every box before it in the column must be centred or blocked, short, and few.
                    let mut count: i32 = 0;
                    let mut c = self.bx(i).first;
                    while c >= 0 {
                        let s = self.bx(c as usize);
                        if !((s.kind == CENTRED || s.kind == BLOCK) && s.bottom - s.top < self.g[18]) {
                            break;
                        }
                        count += 1;
                        if count > self.g[17] {
                            break;
                        }
                        c = s.next;
                    }
                    if c < 0 {
                        found = self.attempt(i, last, col.left, col.right, top, bottom, SALUTATION);
                        if found.is_some() {
                            self.salutation_seen = true;
                        }
                    }
                } else {
                    // A complimentary close takes this group and the next; 1 to factor 19 groups must follow those,
                    // and every group from here on must be at most factor 20 lines.
                    let after = n as i64 - k as i64 - 2;
                    if after > 0 && after <= self.g[19] as i64 {
                        let all_short = groups[k..].iter().all(|g| g.1 - g.0 < self.g[20]);
                        if all_short {
                            let end = groups[k + 1].1;
                            found = self.attempt(i, last, col.left, col.right, top, end, CLOSE);
                            if found.is_some() {
                                self.salutation_seen = false;
                                k += 1;
                            }
                        }
                    }
                }
            }
            if found.is_none() {
                found = self.attempt(i, last, col.left, col.right, top, bottom, BLOCK);
            }
            if found.is_none() {
                if let Some(p) = self.add_box(i, last, col.left, col.right, top, bottom, PARAGRAPH) {
                    self.boxes[p].flag = 0;
                    // The first group of a column continues the last paragraph of the previous column when its first
                    // word would have fitted in the room left on that paragraph's last line (with a tolerance).
                    if k == 0 {
                        let w = self.first_word(p, top);
                        if w > 0 {
                            let tolerance = if self.prev_sentence == 0 { self.g[8] } else { self.g[7] };
                            if self.prev_room <= w.wrapping_add(tolerance) {
                                self.boxes[p].flag = 1;
                            }
                        }
                    }
                    found = Some(p);
                }
            }
            if let Some(f) = found {
                last = f as i32;
            }
            k += 1;
        }
        if last < 0 || self.bx(last as usize).kind != PARAGRAPH {
            self.prev_room = i32::MAX;
            self.prev_sentence = 1;
        } else {
            let b = self.bx(last as usize);
            self.prev_room = self.end_room(last as usize, b.bottom);
            self.prev_sentence = self.ends_sentence(last as usize, b.bottom) as i32;
        }
        true
    }

    /// Computer text (only when input factor 48 is 0): enough characters of the "computer" classes.
    fn is_computer_text(&mut self, i: usize) -> bool {
        if self.g[48] != 0 {
            return false;
        }
        let b = self.bx(i);
        let (mut total, mut hits) = (0i32, 0i32);
        for r in b.top..=b.bottom {
            let mut after_blank = true;
            for c in b.left..=b.right {
                let v = self.ch(r, c);
                if v == 0x20 || self.attr(r, c) & 0x1c != 0 {
                    after_blank = true;
                    continue;
                }
                total += 1;
                let k = self.class_full(r, c);
                let hit = k & 0x80 != 0
                    || (k & 0x200 != 0 && after_blank)
                    || (k & 0x100 != 0 && c < b.right && self.class_full(r, c + 1) & 2 != 0);
                if hit {
                    hits += 1;
                    after_blank = true;
                } else {
                    after_blank = false;
                }
            }
        }
        let pct = if total == 0 { 0 } else { hits * 10000 / total };
        if self.g[27] < total {
            self.g[29] <= pct
        } else {
            self.g[28] <= pct
        }
    }

    /// One part; margins at least factors 0 (left) and 1 (right) that differ by at most factor 2 (factor 6 when at
    /// least factor 5 of the letters are capitals).
    fn is_centred(&mut self, i: usize) -> bool {
        let caps = self.caps(i);
        let tolerance = if self.g[5] <= caps { self.g[6] } else { self.g[2] };
        let segs = self.segments(i);
        if segs.len() != 1 {
            return false;
        }
        let b = self.bx(i);
        let left = segs[0].0 - b.left;
        if left < self.g[0] {
            return false;
        }
        let right = self.right_limit(i) - segs[0].1;
        if self.g[1] <= right && left <= right.wrapping_add(tolerance) && right.wrapping_sub(tolerance) <= left {
            self.trim_left(i);
            self.trim_right(i);
            return true;
        }
        false
    }

    /// One part; left margin at most factor 3, right margin at least factor 4, a capital first letter and at least
    /// factor 9 capitals.
    fn is_left_heading(&mut self, i: usize) -> bool {
        let segs = self.segments(i);
        if segs.len() != 1 {
            return false;
        }
        let b = self.bx(i);
        if segs[0].0 - b.left <= self.g[3]
            && self.g[4] <= self.right_limit(i) - segs[0].1
            && self.box_starts_upper(i)
            && self.g[9] <= self.caps(i)
        {
            self.trim_left(i);
            self.trim_right(i);
            return true;
        }
        false
    }

    /// A complimentary close: one part with a margin of at least factor 23, a first line ending in a comma, every
    /// later line blank or starting with a capital.
    fn is_close(&mut self, i: usize) -> bool {
        let segs = self.segments(i);
        if segs.len() != 1 {
            return false;
        }
        let b = self.bx(i);
        let left = segs[0].0 - b.left;
        let right = self.right_limit(i) - segs[0].1;
        if self.g[23] > right.max(left) || self.last_ink(i, b.top) != b',' {
            return false;
        }
        let mut r = b.top;
        loop {
            r += 1;
            if r > b.bottom {
                self.boxes[i].flag = 0;
                self.trim_left(i);
                self.trim_right(i);
                return true;
            }
            if !(self.last_ink(i, r) == 0 || self.row_starts_upper(i, r)) {
                return false;
            }
        }
    }

    /// A salutation: one part, right margin at least factor 22, left margin at most factor 21, ending in a comma or
    /// colon, with a capital first letter.
    fn is_salutation(&mut self, i: usize) -> bool {
        let segs = self.segments(i);
        if segs.len() != 1 {
            return false;
        }
        let b = self.bx(i);
        let left = segs[0].0 - b.left;
        let right = self.right_limit(i) - segs[0].1;
        if self.g[22] <= right && left <= self.g[21] {
            let x = self.last_ink(i, b.top);
            if (x == b',' || x == b':') && self.box_starts_upper(i) {
                self.boxes[i].flag = 0;
                self.trim_left(i);
                self.trim_right(i);
                return true;
            }
        }
        false
    }

    /// Blocked text: a margin of at least factor 14, or an outline (flag 1): lines indented by different amounts,
    /// or in short blocks any indented line after the first, or in long blocks enough indented lines. A one-line
    /// group with a small left margin that ends a sentence is never blocked.
    fn is_block(&mut self, i: usize) -> bool {
        let segs = self.segments(i);
        let (Some(first), Some(lastseg)) = (segs.first().copied(), segs.last().copied()) else { return false };
        let b = self.bx(i);
        let height = b.bottom - b.top + 1;
        let left = first.0 - b.left;
        let right = self.right_limit(i) - lastseg.1;
        let widest = right.max(left);
        if height == 1 && left <= self.g[15] && self.ends_sentence(i, b.bottom) {
            return false;
        }
        self.boxes[i].flag = 0;
        let mut result = self.g[14] <= widest;
        let mut count = 0i32;
        let mut prev = 0;
        let mut later = false;
        for r in b.top..=b.bottom {
            let indent = self.first_ink(i, r) - left;
            if indent > 0 {
                if r != b.top {
                    later = true;
                }
                if prev > 0 && indent != prev {
                    self.boxes[i].flag = 1;
                    result = true;
                    break;
                }
                count += 1;
                prev = indent;
            }
        }
        if height < self.g[41] {
            if later {
                self.boxes[i].flag = 1;
                result = true;
            }
        } else if self.g[39] <= count {
            let pct = count * 10000 / height;
            if self.g[40] <= pct {
                self.boxes[i].flag = 1;
                result = true;
            }
        }
        if result {
            self.trim_left(i);
            self.trim_right(i);
        }
        result
    }

    /// A table: at least factor 26 lines in more than factor 31 + 1 parts, the first part filled on at least factor
    /// 30 of the lines; with two parts the first must not be all enumerators (that is a list). Each part becomes a
    /// table column.
    fn is_table(&mut self, i: usize) -> bool {
        self.trim_top(i);
        self.trim_bottom(i);
        self.trim_left(i);
        self.trim_right(i);
        let b = self.bx(i);
        let height = b.bottom - b.top + 1;
        if height < self.g[26] {
            return false;
        }
        let segs = self.segments(i);
        let n = segs.len() as i64;
        if n <= self.g[31] as i64 + 1 {
            return false;
        }
        let Some(&(from, to)) = segs.first() else { return false };
        let (mut filled, mut plain) = (0i32, 0i32);
        for r in b.top..=b.bottom {
            if !self.blank_span(r, from, to) {
                filled += 1;
                if n < 3 && !self.enumerator(r, from, to, false) {
                    plain += 1;
                }
            }
        }
        let pct = if height == 0 { 0 } else { filled * 10000 / height };
        if pct < self.g[30] {
            return false;
        }
        if n < 3 {
            let share = if filled == 0 { 0 } else { plain * 10000 / filled };
            if share <= self.g[35] {
                return false;
            }
        }
        let mut prev: i32 = -1;
        for s in &segs {
            if let Some(c) = self.add_box(i, prev, s.0, s.1, b.top, b.bottom, TABLE_COLUMN) {
                prev = c as i32;
            }
        }
        true
    }

    /// Counts, over the leaf boxes of the page, the lines whose last visible character is a hyphen; the page is
    /// hyphenated when they are at least factor 10 of the lines.
    fn hyphenation(&mut self, i: usize) {
        let b = self.bx(i);
        if b.kind == PAGE {
            self.hyphen_ends = 0;
            self.hyphen_lines = 0;
        }
        if b.first < 0 {
            for r in b.top..=b.bottom {
                let mut c = b.right;
                while c >= b.left {
                    let x = self.lo(r, c);
                    if x > 0x20 {
                        self.hyphen_lines += 1;
                        if x == b'-' {
                            self.hyphen_ends += 1;
                        }
                        break;
                    }
                    c -= 1;
                }
            }
        } else {
            let mut c = b.first;
            while c >= 0 {
                self.hyphenation(c as usize);
                c = self.bx(c as usize).next;
            }
        }
        if b.kind == PAGE {
            let pct = if self.hyphen_lines == 0 { 0 } else { self.hyphen_ends * 10000 / self.hyphen_lines };
            self.hyphenated = self.g[10] <= pct;
        }
    }

    // ----- Output marks -----

    /// Underlined letters and digits, and those struck over with themselves (bold), get marks where they start and end,
    /// over the spaces and punctuation between them. BrailleCraft's own: the original writes "_" before each such word,
    /// which its scan leaves in the text.
    fn emphasis_marks(&mut self, i: usize) {
        let b = self.bx(i);
        // The style of the run (0 none, 1 underlined, 0x40 bold) and its last letter.
        let mut run = (0, (0, 0));
        for r in b.top..=b.bottom {
            for c in b.left..=b.right {
                if self.class_full(r, c) & 3 == 0 {
                    continue;
                }
                let at = self.attr(r, c);
                let style = if at & 0x40 != 0 { 0x40 } else { at & 1 };
                if style != run.0 {
                    self.end_emphasis(run);
                    self.add_mark(r, c, style);
                }
                run = (style, (r, c));
            }
        }
        self.end_emphasis(run);
    }

    fn end_emphasis(&mut self, (style, (r, c)): (u32, (i32, i32))) {
        if style != 0 {
            self.add_mark(r, c, if style == 1 { 2 } else { 4 });
        }
    }

    /// Rule cells at the edges of each line are left out; a
    /// single quote at a word start paired with one at a word end are both written as backquotes.
    fn other_marks(&mut self, i: usize) {
        let b = self.bx(i);
        for r in b.top..=b.bottom {
            let mut c = b.left;
            while c <= b.right && self.attr(r, c) & 4 != 0 {
                self.add_mark(r, c, 8);
                c += 1;
            }
            if c < b.right {
                c = b.right;
                while c >= b.left && self.attr(r, c) & 4 != 0 {
                    self.add_mark(r, c, 8);
                    c -= 1;
                }
            }
        }
        let mut open: Option<(i32, i32)> = None;
        for r in b.top..=b.bottom {
            let mut state = 1;
            for c in b.left..=b.right {
                let v = self.ch(r, c);
                if v == 0x20 {
                    state = 1;
                } else if v == 0x27 {
                    if state == 1 {
                        open = Some((r, c));
                        state = 2;
                    } else if state == 2 {
                        let word_end = c == b.right || self.class_full(r, c + 1) & 3 == 0;
                        if let (true, Some((orow, ocol))) = (word_end, open) {
                            self.add_mark(orow, ocol, 0x20);
                            self.add_mark(r, c, 0x20);
                            open = None;
                        }
                        state = 0;
                    }
                } else if self.class_full(r, c) & 3 != 0 {
                    state = 2;
                } else if state == 1 {
                    if self.class_full(r, c) & 0x800 == 0 {
                        state = 0;
                    }
                } else if state == 2 && self.class_full(r, c) & 0x400 == 0 {
                    state = 0;
                }
            }
        }
    }

    // ----- Output -----

    fn put_char(&mut self, v: u32) {
        let c = char::from_u32(v).unwrap_or('\u{fffd}');
        self.out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }

    /// One output line: the prefix, the text of a row from `left` to `right` (none when `row` is below 0), the
    /// suffix and a line feed. Blank and rule-edge cells are cut at the right, and at the left when `trim` is set.
    /// A last character "-" gets a second one when the suffix is empty and the hyphen is a real one: `dash` is 1,
    /// or the page is not hyphenated, or the line has one character, or the character before is a hyphen or not a
    /// letter.
    #[allow(clippy::too_many_arguments)]
    fn emit(&mut self, prefix: &str, row: i32, left: i32, right: i32, trim: bool, dash: i32, suffix: &str) {
        self.out.extend_from_slice(prefix.as_bytes());
        if row >= 0 {
            let r = row;
            let cut = |e: &Engine, c: i32| e.lo(r, c) < 0x21 || e.mark(r, c) & 8 != 0;
            let mut end = right;
            while end >= left && cut(self, end) {
                end -= 1;
            }
            let mut start = left;
            if trim {
                while start <= end && cut(self, start) {
                    start += 1;
                }
            }
            if start <= end {
                for c in start..=end {
                    let mut v = self.ch(r, c);
                    let m = self.mark(r, c);
                    if m != 0 {
                        if m & 1 != 0 {
                            self.out.extend_from_slice(b"$fts~u`");
                        }
                        if m & 0x40 != 0 {
                            self.out.extend_from_slice(b"$fts~b`");
                        }
                        if m & 8 != 0 {
                            v = 0x20;
                        } else if m & 0x20 != 0 {
                            v = 0x60;
                        }
                    }
                    if v == 0x24 {
                        let n = self.ch(r, c + 1);
                        if c >= end || (!(0x30..=0x39).contains(&n) && n != 0x2e && n != 0x2c) {
                            self.out.push(b'$');
                        }
                    }
                    self.put_char(v);
                    if m & 2 != 0 {
                        self.out.extend_from_slice(b"$fte~u`");
                    }
                    if m & 4 != 0 {
                        self.out.extend_from_slice(b"$fte~b`");
                    }
                }
                if self.ch(r, end) == 0x2d && suffix.is_empty() {
                    let real = dash == 1 || !self.hyphenated || end <= start || {
                        self.lo(r, end - 1) == b'-' || self.class_full(r, end - 1) & 2 == 0
                    };
                    if real {
                        self.out.push(b'-');
                    }
                }
            }
        }
        self.out.extend_from_slice(suffix.as_bytes());
        self.out.push(b'\n');
    }

    /// A line holding only a code.
    fn code(&mut self, s: &str) {
        self.emit(s, -1, 0, 0, false, 1, "");
    }

    fn rows(&mut self, i: usize, dash: i32) {
        let b = self.bx(i);
        for r in b.top..=b.bottom {
            self.emit("", r, b.left, b.right, true, dash, "");
        }
    }

    fn output(&mut self, i: usize) {
        match self.bx(i).kind {
            PARAGRAPH => self.write_paragraph(i),
            BLOCK => self.write_block(i),
            COMPUTER => self.write_computer_text(i),
            CENTRED => self.write_centred(i),
            LEFT_HEADING => self.write_left_heading(i),
            CLOSE => self.write_close(i),
            SALUTATION => self.write_salutation(i),
            COLUMN => self.write_column(i),
            PAGE_NUMBER => self.write_page_number(i),
            RUNNING_FOOT | RUNNING_HEAD => self.write_running(i),
            TABLE => self.write_table(i),
            _ => self.write_other(i),
        }
    }

    /// Boxes with no output of their own write their children; a leaf writes its lines plainly.
    fn write_other(&mut self, i: usize) {
        let first = self.bx(i).first;
        if first < 0 {
            self.emphasis_marks(i);
            self.other_marks(i);
            self.rows(i, 0);
            self.last_kind = 0;
        } else {
            let mut c = first;
            while c >= 0 {
                self.output(c as usize);
                c = self.bx(c as usize).next;
            }
        }
    }

    /// A column: its boxes in order, with "$kps" before the box that comes before a complimentary close and "$kpe"
    /// at the end.
    fn write_column(&mut self, i: usize) {
        let first = self.bx(i).first;
        let mut kept = false;
        if first < 0 {
            self.emphasis_marks(i);
            self.other_marks(i);
            self.rows(i, 0);
            self.last_kind = 0;
        } else {
            let mut c = first;
            while c >= 0 {
                let next = self.bx(c as usize).next;
                if !kept && next >= 0 && self.bx(next as usize).kind == CLOSE {
                    self.code(CODE_KEEP_START[self.lang]);
                    kept = true;
                }
                self.output(c as usize);
                c = self.bx(c as usize).next;
            }
        }
        if kept {
            self.code(CODE_KEEP_END[self.lang]);
        }
    }

    /// "$es~para." (not when continued), the lines, "$ee~para."; a line indented two or more past the least indented
    /// line starts a new paragraph.
    fn write_paragraph(&mut self, i: usize) {
        self.emphasis_marks(i);
        self.other_marks(i);
        let b = self.bx(i);
        let least = (b.top..=b.bottom).map(|r| self.first_ink(i, r)).min().unwrap_or(0);
        if b.flag == 0 {
            self.code("$es~para.");
        }
        for r in b.top..=b.bottom {
            if self.first_ink(i, r) >= least.wrapping_add(2) {
                self.code("$ee~para.");
                self.code("$es~para.");
            }
            self.emit("", r, b.left, b.right, true, 0, "");
        }
        self.code("$ee~para.");
        self.last_kind = 0;
    }

    /// Blocked text as a poem ("$es~poem.", each line followed by " $l", "$ee~poem."), or an outline.
    fn write_block(&mut self, i: usize) {
        self.emphasis_marks(i);
        self.other_marks(i);
        let b = self.bx(i);
        if b.flag == 1 {
            self.write_outline(i);
        } else {
            self.code("$es~poem.");
            for r in b.top..=b.bottom {
                self.emit("", r, b.left, b.right, true, 1, " $l");
            }
            self.code("$ee~poem.");
        }
        self.last_kind = 1;
    }

    /// An outline: item lines get "$hlN " by the column their text starts in. A line is an item when it starts left
    /// of the line before, starts with an enumerator, or its first word would have fitted on the line before.
    fn write_outline(&mut self, i: usize) {
        let b = self.bx(i);
        let parent = if b.parent < 0 { i } else { b.parent as usize };
        for c in b.left..=b.right {
            if let Some(x) = self.col_level.get_mut(c as usize) {
                *x = -1;
            }
        }
        let mut prev = COLS as i32 + 1;
        for r in b.top..=b.bottom {
            let start = self.first_ink(i, r) + b.left;
            let item = if start < prev || self.enumerator(r, start, b.right, true) {
                true
            } else {
                let room = self.end_room(parent, r - 1);
                let mut c = start;
                while c <= b.right && self.lo(r, c) > 0x20 {
                    c += 1;
                }
                c - start < room
            };
            let slot = r as usize;
            if item {
                if let Some(x) = self.row_item.get_mut(slot) {
                    *x = start;
                }
                if let Some(x) = self.col_level.get_mut(start as usize) {
                    *x = 1;
                }
            } else if let Some(x) = self.row_item.get_mut(slot) {
                *x = -1;
            }
            prev = start;
        }
        // Item columns from left to right get levels 1, 3, 5... capped at the line width less 4 (with width 0 the
        // second and later all get -4).
        let mut level = 1i32;
        for c in b.left..=b.right {
            if let Some(x) = self.col_level.get_mut(c as usize) {
                if *x != -1 {
                    *x = level;
                    level += 2;
                    if self.out_width - 4 < level {
                        level = self.out_width - 4;
                    }
                }
            }
        }
        self.code("$es~outline.");
        for r in b.top..=b.bottom {
            let next_item = self.row_item.get((r + 1) as usize).copied().unwrap_or(-1);
            let dash = if r < b.bottom && next_item == -1 { 0 } else { 1 };
            let item = self.row_item.get(r as usize).copied().unwrap_or(-1);
            if item == -1 {
                self.emit("", r, b.left, b.right, true, dash, "");
            } else {
                let level = self.col_level.get(item as usize).copied().unwrap_or(-1);
                let prefix = format!("$hl{} ", (level - 1) / 2);
                self.emit(&prefix, r, b.left, b.right, true, dash, "");
            }
        }
        self.code("$ee~outline.");
    }

    fn write_computer_text(&mut self, i: usize) {
        let b = self.bx(i);
        self.code("$es~compdisplay.");
        for r in b.top..=b.bottom {
            self.emit("", r, b.left, b.right, false, 1, "");
        }
        self.code("$ee~compdisplay.");
        self.last_kind = 1;
    }

    /// A centred heading: "$es~h1. " before the first line, " $l" after each line but the last, " $ee~h1." after the
    /// last, then a skipped line. A skipped line also goes before it when a running head has been written and the
    /// last box did not end with one.
    fn write_centred(&mut self, i: usize) {
        self.emphasis_marks(i);
        self.other_marks(i);
        if self.b[7] == 1 && self.last_kind != 1 && self.last_kind != 2 && self.running_head_seen {
            self.code(CODE_SKIP[self.lang]);
        }
        let b = self.bx(i);
        for r in b.top..=b.bottom {
            let prefix = if r == b.top { "$es~h1. " } else { "" };
            let suffix = if r == b.bottom { " $ee~h1." } else { " $l" };
            self.emit(prefix, r, b.left, b.right, true, 1, suffix);
        }
        if self.b[8] == 1 {
            self.code(CODE_SKIP[self.lang]);
            self.last_kind = 1;
        } else {
            self.last_kind = 0;
        }
    }

    /// A left heading: "$l $cpN" (keep N lines together), a skipped line, "$ind5", the lines, "$ind1".
    fn write_left_heading(&mut self, i: usize) {
        self.emphasis_marks(i);
        self.other_marks(i);
        let b = self.bx(i);
        let mut d = self.out_width.wrapping_sub(self.b[5]).wrapping_add(1);
        if d < 2 {
            d = 2;
        }
        let n = ((b.bottom - b.top + 1) * (b.right - b.left + 1)) / d;
        if self.b[4] == 1 && self.last_kind != 1 {
            self.code(&format!("$l $cp{}", n.wrapping_add(2)));
            self.code(CODE_SKIP[self.lang]);
        } else {
            self.code(&format!("$l $cp{}", n.wrapping_add(1)));
        }
        self.code(&format!("{}{}", CODE_INDENT[self.lang], self.b[5]));
        self.rows(i, 0);
        self.code(CODE_INDENT_1[self.lang]);
        self.last_kind = 0;
    }

    /// A complimentary close as a poem block (blank lines left out).
    fn write_close(&mut self, i: usize) {
        self.emphasis_marks(i);
        self.other_marks(i);
        let b = self.bx(i);
        self.code("$es~poem.");
        for r in b.top..=b.bottom {
            if self.last_ink(i, r) != 0 {
                self.emit("", r, b.left, b.right, true, 1, " $l");
            }
        }
        self.code("$ee~poem.");
        self.last_kind = 1;
    }

    fn write_salutation(&mut self, i: usize) {
        self.emphasis_marks(i);
        self.other_marks(i);
        let b = self.bx(i);
        self.code("$es~poem.");
        for r in b.top..=b.bottom {
            self.emit("", r, b.left, b.right, true, 1, " $l");
        }
        self.code("$ee~poem.");
        self.last_kind = 0;
    }

    fn write_page_number(&mut self, i: usize) {
        self.other_marks(i);
        if self.b[6] == 1 {
            let b = self.bx(i);
            self.emit(CODE_PAGE[self.lang], b.top, b.left, b.right, true, 1, "");
            self.last_kind = 2;
        }
    }

    fn write_running(&mut self, i: usize) {
        if self.b[9] == 1 {
            self.other_marks(i);
            let b = self.bx(i);
            self.emit(CODE_RUN_START[self.lang], b.top, b.left, b.right, true, 1, CODE_RUN_END[self.lang]);
            self.running_head_seen = true;
        }
    }

    /// A table in the stacked form: per row, each cell on its own line followed by ":" (first column), ";" (middle)
    /// or "." (last), an empty cell as "$q-- $:", "$q-- ;" or "$q-- .", and "$l" after the row.
    fn write_table(&mut self, i: usize) {
        self.other_marks(i);
        let b = self.bx(i);
        let mut cols: Vec<(i32, i32)> = Vec::new();
        let mut c = b.first;
        while c >= 0 {
            let x = self.bx(c as usize);
            cols.push((x.left, x.right));
            c = x.next;
        }
        let n = cols.len();
        self.code("$es~poem.");
        for r in b.top..=b.bottom {
            for (k, &(l, rt)) in cols.iter().enumerate() {
                let k = k + 1;
                if !self.blank_span(r, l, rt) {
                    let suffix = if k == 1 {
                        ":"
                    } else if k == n {
                        "."
                    } else {
                        ";"
                    };
                    self.emit("", r, l, rt, true, 1, suffix);
                } else {
                    let suffix = if k == 1 {
                        "$q-- $:"
                    } else if k == n {
                        "$q-- ."
                    } else {
                        "$q-- ;"
                    };
                    self.emit("", -1, 0, 0, false, 1, suffix);
                }
            }
            self.code("$l");
        }
        self.code("$ee~poem.");
        if b.bottom - b.top < 2 {
            self.last_kind = 0;
        } else {
            self.last_kind = 1;
            self.code(CODE_SKIP[self.lang]);
        }
    }

    /// One page: read, find rules, analyse, measure hyphenation, write.
    fn page(&mut self) {
        self.ncols = 0;
        self.read_page();
        self.find_rules();
        if self.width <= 0 || self.depth <= 0 {
            return;
        }
        // A page whose cells are all blank gives nothing.
        let any = (0..self.depth).any(|r| (0..self.width).any(|c| self.lo(r, c) > 0x20));
        if !any {
            return;
        }
        self.boxes[0] = Bx {
            left: 0,
            right: self.width - 1,
            top: 0,
            bottom: self.depth - 1,
            kind: PAGE,
            flag: 0,
            parent: -1,
            first: -1,
            prev: -1,
            next: -1,
        };
        for k in 1..BOXES {
            self.boxes[k].next = if k + 1 < BOXES { k as i32 + 1 } else { -1 };
        }
        self.free = 1;
        self.classify(0);
        if self.bx(0).first < 0 {
            return;
        }
        self.hyphenation(0);
        self.output(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn factors() -> Factors {
        Factors::shipped().expect("the shipped factor files parse")
    }

    /// Runs the importer on lines joined with CR LF (and a final CR LF), as they would come from a
    /// Windows text file, with the shipped factors.
    fn run(lines: &[&str]) -> String {
        let mut text = String::new();
        for l in lines {
            text.push_str(l);
            text.push_str("\r\n");
        }
        String::from_utf8_lossy(&pimbri(text.as_bytes(), &factors())).into_owned()
    }

    /// The expected output: each line followed by a line feed.
    fn lines(v: &[&str]) -> String {
        v.iter().map(|l| format!("{l}\n")).collect()
    }

    const LONG: &str = "The rain had stopped by the time we reached the old stone bridge at last.";

    #[test]
    fn shipped_factor_files_parse() {
        // Values from the factor tables: centred heading margins, caps share, hyphenation share, substitution set,
        // assumed page width, computer text off; output gaps, page numbers, language, outline runover, tables.
        let f = factors();
        assert_eq!(f.input(0), 6);
        assert_eq!(f.input(1), 4);
        assert_eq!(f.input(5), 8500);
        assert_eq!(f.input(10), 1000);
        assert_eq!(f.input(12), 0);
        assert_eq!(f.input(36), 1);
        assert_eq!(f.input(42), 65);
        assert_eq!(f.input(48), 1);
        assert_eq!(f.output(1), 2);
        assert_eq!(f.output(3), 0);
        assert_eq!(f.output(6), 1);
        assert_eq!(f.output(10), 0);
        assert_eq!(f.output(12), 4);
        assert_eq!(f.output(13), 1);
    }

    #[test]
    fn factor_file_errors() {
        let book: &[u8] = include_bytes!("../../../tables/import/text-output-factors.txt");
        // The headers are checked: the output file is not an input file.
        assert!(Factors::parse(book, book).is_err());
        // "-1" must be followed by "***"; the end of the file before "-1" is an error.
        assert!(Factors::parse(b"-pimbri i 1\r\n0 6\r\n-1 0\r\n", book).is_err());
        assert!(Factors::parse(b"-pimbri i 1\r\n0 6\r\n", book).is_err());
        // Comments, a value after non-digits (the minus is lost), an index of 100 or more ignored, "|065" is "A".
        let f = Factors::parse(b"| c\r\n-pimbri i 1\r\n7 -3 | note\r\n150 9\r\n|0651 2\r\n-1\r\n*** |\r\n", book)
            .expect("parses");
        assert_eq!(f.input(7), 3);
        // "A1 2": atoi of "A1 2" is 0, so factor 0 gets the number after the first non-digits: 1.
        assert_eq!(f.input(0), 1);
    }

    #[test]
    fn worked_example_blocked_heading_and_indented_paragraph() {
        // "Chapter One" is one line, not last: left margin 0 rules out centring, 2 capitals of 10 letters a left
        // heading, one line a table; it does not end in "," or ":" (no salutation); its right margin (76 - 10) is
        // at least 10, so it is blocked text (a poem block). The paragraph's margins are 0 and only its first line
        // is indented (not an outline): a paragraph, with the first line indented 2 or more past the least indented
        // line, so an empty paragraph comes first.
        let out = run(&[
            "Chapter One",
            "",
            "    It was a bright cold day in April, and the clocks were striking thirteen.",
            "Winston Smith, his chin nuzzled into his breast in an effort to escape the",
            "vile wind, slipped quickly through the glass doors of Victory Mansions.",
        ]);
        assert_eq!(
            out,
            lines(&[
                "$es~poem.",
                "Chapter One $l",
                "$ee~poem.",
                "$es~para.",
                "$ee~para.",
                "$es~para.",
                "It was a bright cold day in April, and the clocks were striking thirteen.",
                "Winston Smith, his chin nuzzled into his breast in an effort to escape the",
                "vile wind, slipped quickly through the glass doors of Victory Mansions.",
                "$ee~para.",
            ])
        );
    }

    #[test]
    fn centred_heading() {
        // All capitals: centring tolerance 24; left margin 29 (at least 6), right margin 72 - 39 = 33 (at least 4).
        // No running head was written, so no skipped line before; one after (output factor 8). The last line is a
        // one-line group ending a sentence at the left edge: a paragraph.
        let centred = format!("{}CHAPTER ONE", " ".repeat(29));
        let out = run(&[centred.as_str(), "", LONG]);
        assert_eq!(out, lines(&["$es~h1. CHAPTER ONE $ee~h1.", "$l $sl1", "$es~para.", LONG, "$ee~para."]));
    }

    #[test]
    fn left_heading() {
        // Left margin 0, right margin 72 - 11 = 61 (at least 15), capitals: a left heading. Keep-together count:
        // 1 line x 12 cells / 2 (width 0 makes the divisor 2) + 2, then a skipped line (output factor 4), "$ind5",
        // the line, "$ind1".
        let out = run(&["INTRODUCTION", "", LONG]);
        assert_eq!(
            out,
            lines(&["$l $cp8", "$l $sl1", "$ind5", "INTRODUCTION", "$ind1", "$es~para.", LONG, "$ee~para."])
        );
    }

    #[test]
    fn two_column_table_stacked() {
        // Four lines in two parts (2 blank columns split a box of 4 lines); the first part is filled on every line
        // and is not a list of enumerators: a table. With width 0 it is written stacked: each cell with ":" (first
        // column) or "." (last), an empty last cell as "$q-- .", "$l" after each row, and a skipped line after a
        // table of more than 2 rows. The parts differ in width by more than 2, so they are not text columns.
        let out = run(&[
            "Apples          Red and round",
            "Bananas         Yellow and long",
            "Cherries",
            "Grapes          Green or purple",
        ]);
        assert_eq!(
            out,
            lines(&[
                "$es~poem.",
                "Apples:",
                "Red and round.",
                "$l",
                "Bananas:",
                "Yellow and long.",
                "$l",
                "Cherries:",
                "$q-- .",
                "$l",
                "Grapes:",
                "Green or purple.",
                "$l",
                "$ee~poem.",
                "$l $sl1",
            ])
        );
    }

    #[test]
    fn running_head_and_page_number_on_a_header_line() {
        // The first group is one line in two parts; "CHAPTER ONE" is not a page number (its space is past column
        // 4), "12" is (it holds a digit): the line is a header, the other part its running head, which comes first.
        let head = format!("CHAPTER ONE{}12", " ".repeat(34));
        let out = run(&[
            head.as_str(),
            "",
            "The rain had stopped by the time we reached the old stone bridge at last, and",
            "we sat down on the wet grass to wait for the others to catch up with us.",
        ]);
        assert_eq!(
            out,
            lines(&[
                "$tls CHAPTER ONE $tle",
                "$leaf- 12",
                "$es~para.",
                "The rain had stopped by the time we reached the old stone bridge at last, and",
                "we sat down on the wet grass to wait for the others to catch up with us.",
                "$ee~para.",
            ])
        );
    }

    #[test]
    fn underline_marks() {
        // Underscores overprinted after a carriage return underline the letters above them.
        let text = format!("This is important and unhappy news.\r{}{}{}__\r\n", " ".repeat(8), "_".repeat(9), " ".repeat(5));
        let out = String::from_utf8_lossy(&pimbri(text.as_bytes(), &factors())).into_owned();
        assert_eq!(out, lines(&["$es~para.", "This is $fts~u`important$fte~u` and $fts~u`un$fte~u`happy news.", "$ee~para."]));
        // Underlined words in a row are one run; a word struck twice is bold.
        let text = format!("One two three four five six.\r{}{}\r\n", " ".repeat(4), "_".repeat(19));
        let out = String::from_utf8_lossy(&pimbri(text.as_bytes(), &factors())).into_owned();
        assert_eq!(out, lines(&["$es~para.", "One $fts~u`two three four five$fte~u` six.", "$ee~para."]));
        let text = "Not so many words here, or so.\r            words\r\n";
        let out = String::from_utf8_lossy(&pimbri(text.as_bytes(), &factors())).into_owned();
        assert_eq!(out, lines(&["$es~para.", "Not so many $fts~b`words$fte~b` here, or so.", "$ee~para."]));
        // An underscore that nothing is typed over is itself.
        let text = "Write to a_b@example.com and give your name: ____ now.\r\n";
        let out = String::from_utf8_lossy(&pimbri(text.as_bytes(), &factors())).into_owned();
        assert_eq!(out, lines(&["$es~para.", "Write to a_b@example.com and give your name: ____ now.", "$ee~para."]));
    }

    #[test]
    fn outline_levels_with_width_zero() {
        // Lines indented by different amounts make an outline. An item starts left of the line before or with an
        // enumerator; item columns get levels 1, 3, ... capped at width - 4, so with width 0 the first column is
        // level 1 ("$hl0 ") and every other -4 ("$hl-2 ", (-4 - 1) / 2 rounded towards 0).
        let out = run(&[
            "I. Introduction to the subject of the report and its background",
            "   A. History of the problem as it was first described",
            "   B. Earlier attempts to solve it",
            "      1. The first attempt",
            "II. Method",
        ]);
        assert_eq!(
            out,
            lines(&[
                "$es~outline.",
                "$hl0 I. Introduction to the subject of the report and its background",
                "$hl-2 A. History of the problem as it was first described",
                "$hl-2 B. Earlier attempts to solve it",
                "$hl-2 1. The first attempt",
                "$hl0 II. Method",
                "$ee~outline.",
            ])
        );
    }

    #[test]
    fn dollar_doubling() {
        // "$" is doubled unless a digit, "." or "," follows.
        let out = run(&["It costs $5 or $ more and $$."]);
        assert_eq!(out, lines(&["$es~para.", "It costs $5 or $$ more and $$$.", "$ee~para."]));
    }

    #[test]
    fn line_final_hyphens() {
        // Two of three lines end in "-": the page is hyphenated. Paragraph lines pass 0, so "exam-" (a letter
        // before) stays a broken word, while "--" (a hyphen before) gets a third hyphen.
        let out = run(&[
            "The candidates were told that the written part of the final exam-",
            "ination would be long and difficult, and some of them laughed --",
            "but most of them did not think it was funny at all, not even a bit.",
        ]);
        assert_eq!(
            out,
            lines(&[
                "$es~para.",
                "The candidates were told that the written part of the final exam-",
                "ination would be long and difficult, and some of them laughed ---",
                "but most of them did not think it was funny at all, not even a bit.",
                "$ee~para.",
            ])
        );
        // One line of eleven ending in "-" (909 of 10000, below input factor 10): the page is not hyphenated and
        // the hyphen is a real one, written "--".
        let full = vec!["word"; 14].join(" ");
        let first = format!("{} co-", vec!["word"; 13].join(" "));
        let mut input: Vec<&str> = vec![first.as_str()];
        for _ in 0..10 {
            input.push(&full);
        }
        let out = run(&input);
        let mut expected = vec!["$es~para.".to_string(), format!("{} co--", vec!["word"; 13].join(" "))];
        for _ in 0..10 {
            expected.push(full.clone());
        }
        expected.push("$ee~para.".to_string());
        let expected: Vec<&str> = expected.iter().map(|s| s.as_str()).collect();
        assert_eq!(out, lines(&expected));
    }

    #[test]
    fn double_spacing_is_removed() {
        // Nine lines with one blank line after each: depth 17 (at least input factor 38), the shortest blank run is
        // 1, so one blank row is taken out after each line and the nine lines make one paragraph.
        let full = vec!["word"; 14].join(" ");
        let mut input: Vec<&str> = Vec::new();
        for k in 0..9 {
            if k > 0 {
                input.push("");
            }
            input.push(&full);
        }
        let out = run(&input);
        let mut expected = vec!["$es~para."];
        for _ in 0..9 {
            expected.push(&full);
        }
        expected.push("$ee~para.");
        assert_eq!(out, lines(&expected));
    }

    #[test]
    fn a_last_page_of_one_word_is_read() {
        // BrailleCraft's own: the original stops when the input ends inside the word reader's read-ahead.
        let f = factors();
        let out = String::from_utf8_lossy(&pimbri(b"first page\x0csecond", &f)).into_owned();
        assert_eq!(out, lines(&["$es~poem.", "first page $l", "$ee~poem.", "$es~poem.", "second $l", "$ee~poem."]));
        let out = String::from_utf8_lossy(&pimbri(b"first page\x0csecond page", &f)).into_owned();
        assert_eq!(out, lines(&["$es~poem.", "first page $l", "$ee~poem.", "$es~poem.", "second page $l", "$ee~poem."]));
    }

    #[test]
    fn arbitrary_bytes_do_not_panic() {
        // A simple generator: bytes weighted towards line ends, form feeds, backspaces, underscores, hyphens,
        // rule characters, digits and high bytes; also random factor values.
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let shipped = factors();
        let pool: &[u8] = b"\r\n\x0c\x08_-+.|=$', :()[]P12aAbB      \t\xc3\xa9\xe2\x80\x94\xff\x80";
        for round in 0..400i32 {
            let len = (next() % 4000) as usize;
            let mut input = Vec::with_capacity(len);
            for _ in 0..len {
                let r = next();
                input.push(if r % 3 == 0 { (r >> 8) as u8 } else { pool[(r >> 8) as usize % pool.len()] });
            }
            let mut f = shipped.clone();
            if round % 4 == 3 {
                for k in 0..100 {
                    let r = next();
                    f.genl[k] = match r % 5 {
                        0 => (r >> 8) as i32,
                        1 => -((r >> 40) as i32 % 50),
                        _ => ((r >> 8) % 40) as i32,
                    };
                    f.book[k] = ((next() >> 8) % 6) as i32 - 1;
                }
            }
            let _ = pimbri(&input, &f);
        }
    }
}
