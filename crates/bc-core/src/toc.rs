//! Layout, Table of Contents (command 1413, dialog 1055; spec B14): the contents styles of tocdef.txt, a document's
//! Table of Contents settings (document file settings +64 to +87), and the table generated from the formatter's reference points
//! ([rpsN] ... [rpeN]) the page formatter records. The table goes in at the caret between [es~TOC:marker.] and
//! [ee~TOC:marker.], and a later run replaces the table found between those two codes.

use crate::doctext::{breaks_line, Shown, CLOSE, OPEN};
use crate::format::{Page, ReferencePoint};

/// The style name of the codes around a generated table; the formatter lays the table out with the "contents."
/// style when the document has no style of this name.
pub const MARKER: &str = "TOC:marker.";
/// The name the dialog's style list ends with: the document's own settings.
pub const CUSTOM: &str = "Custom";
/// The heading styles whose ending codes hold the table's centred heading and its two column headings, and the
/// styles of a Custom table's place for page numbers and its end codes.
pub const TITLE_STYLE: &str = "TOC:title";
pub const LEFT_STYLE: &str = "TOC:left";
pub const RIGHT_STYLE: &str = "TOC:right";
pub const END_STYLE: &str = "TOC:end";
pub const NUMPOS_STYLE: &str = "TOC:numpos";
/// The beginning codes the dialog gives the three heading styles (the names they are shown under).
pub const TITLE_BEGIN: &str = "Contents";
pub const LEFT_BEGIN: &str = "Chapter";
pub const RIGHT_BEGIN: &str = "Page";
/// The heading text when the document has no TOC:title style, and the dialog's column headings for a document
/// without TOC:left or TOC:right (in braille ASCII: "Contents", "Chapter", "Page").
pub const DEFAULT_TITLE: &str = ",3t5ts";
pub const DEFAULT_LEFT: &str = ",*apt]";
pub const DEFAULT_RIGHT: &str = ",page";

/// The guide dot characters, in the order of the dialog's list and of tocdef's GuideDots values (Dot 3, Dot 5,
/// Dot 6, Dots 3-6): the braille character the leader repeats.
pub const GUIDE_CHARS: [u8; 4] = [b'\'', b'"', b',', b'-'];
pub const GUIDE_NAMES: [&str; 4] = [crate::mark!("Dot 3"), crate::mark!("Dot 5"), crate::mark!("Dot 6"), crate::mark!("Dots 3-6")];
/// The dialog's Use list (Braille or print page numbers; tocdef also knows "both").
pub const USE_NAMES: [&str; 2] = [crate::mark!("Braille Page Numbers"), crate::mark!("Print Page Numbers")];
/// The dialog's number fields with their ranges, in the order OK checks them (Custom only), then Include Levels.
pub const RANGES: [(i32, i64, i64); 7] = [(18, 0, 8), (27, 0, 8), (16, 1, 8), (23, 1, 8), (25, 0, 8), (20, 0, 10), (30, 0, 10)];
pub const LEVELS_RANGE: (i32, i64, i64) = (11, 1, 99);
/// The longest text of a codes field (32, 34, 36 and 44).
pub const CODES_MAX: usize = 98;

/// A contents style: an entry of tocdef.txt, or a document's own (Custom) settings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TocStyle {
    pub name: String,
    pub suspend: bool,
    pub remove_newlines: bool,
    pub center_top: bool,
    pub number_top: bool,
    pub one_left: i64,
    pub one_runover: i64,
    pub one_right: i64,
    pub multi_left: i64,
    pub multi_increment: i64,
    pub multi_runover: i64,
    pub max_runover: bool,
    pub multi_right: i64,
    /// The guide dot character (one of GUIDE_CHARS).
    pub guide: u8,
    /// 0 braille page numbers, 1 print page numbers, 2 both.
    pub page_numbers: i64,
    /// The lowest level included (Include Levels One Through); 0 includes every level.
    pub lowest: i64,
    /// "Right" or "Last<N>": where the page numbers go.
    pub numpos: String,
    /// Codes put after a newly inserted table (running text).
    pub end_codes: String,
}

impl Default for TocStyle {
    /// The values an entry has before its keys are read (spec B14.2), which are also a new document's.
    fn default() -> TocStyle {
        TocStyle {
            name: String::new(),
            suspend: false,
            remove_newlines: false,
            center_top: false,
            number_top: true,
            one_left: 1,
            one_runover: 4,
            one_right: 6,
            multi_left: 1,
            multi_increment: 2,
            multi_runover: 2,
            max_runover: false,
            multi_right: 6,
            guide: b'"',
            page_numbers: 0,
            lowest: 99,
            numpos: String::new(),
            end_codes: String::new(),
        }
    }
}

// ------------------------------------------------------------------ tocdef.txt

/// Why tocdef.txt could not be read: 2842 (a syntax error) or 2846 (any other, with its number), each with the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TocError {
    Syntax(usize),
    Unknown(i32, usize),
}

impl TocError {
    /// The message (2842 or 2846) for file `file`.
    pub fn message(&self, file: &str) -> String {
        match self {
            TocError::Syntax(line) => crate::tr!("Syntax error in {file} at or near line {line}.", file, line),
            TocError::Unknown(n, line) => crate::tr!("Unknown error {n} in {file} at line {line}.", n, file, line),
        }
    }
}

/// The keys of an entry, in the order of the program's keyword table (its case number is the place here).
const KEYS: [&str; 19] = [
    "CenterTopLevel", "NumberTopLevel", "OneLevelLeft", "OneLevelRunover", "OneLevelRight", "MultiLevelLeft",
    "MultiLevelLeftIncrement", "MultiLevelRunover", "MultiLevelUseMaxRunover", "MultiLevelRight", "GuideDots", "Use",
    "CenteredHeading", "LeftColumnHeading", "RightColumnHeading", "NumPos", "EndCodes", "SuspendRefPageNums",
    "RemoveInternalNewlines",
];

#[derive(Debug, PartialEq)]
enum Token {
    Str(String),
    Word(String),
    Punct(char),
}

/// The tokens of tocdef.txt with their lines: "#" to the end of the line is a comment; a string is in double quotes,
/// a backslash taking the next character as it is (INFERENCE: the file escapes its quotes so).
fn tokens(text: &str) -> Result<Vec<(Token, usize)>, TocError> {
    let mut out = Vec::new();
    let mut line = 1;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\n' => line += 1,
            '#' => {
                while it.peek().is_some_and(|&c| c != '\n') {
                    it.next();
                }
            }
            '"' => {
                let start = line;
                let mut s = String::new();
                loop {
                    match it.next() {
                        None => return Err(TocError::Syntax(start)),
                        Some('"') => break,
                        Some('\\') => s.extend(it.next()),
                        Some(c) => {
                            if c == '\n' {
                                line += 1;
                            }
                            s.push(c)
                        }
                    }
                }
                out.push((Token::Str(s), start));
            }
            '{' | '}' | '=' => out.push((Token::Punct(c), line)),
            c if c.is_whitespace() => {}
            c => {
                let mut w = c.to_string();
                while let Some(&n) = it.peek().filter(|&&n| !n.is_whitespace() && !matches!(n, '{' | '}' | '=' | '"' | '#')) {
                    w.push(n);
                    it.next();
                }
                out.push((Token::Word(w), line));
            }
        }
    }
    Ok(out)
}

/// The code text of an EndCodes value: "[" and "]" mark a code (spec B14.2).
fn codes_of(text: &str) -> String {
    text.chars().map(|c| match c {
        '[' => OPEN,
        ']' => CLOSE,
        c => c,
    }).collect()
}

/// The contents styles of tocdef.txt, numbered from 0 in the file's order: `"name" { key = value ... }`. Keys match
/// whatever the case of their letters, and so do the false/true and list values. A retired entry ("" with nothing
/// between its braces) keeps its number. The three heading keys are read and not used. An unknown key, a value
/// of the wrong kind or a missing brace is a syntax error (INFERENCE: the program's parser then meets a token it
/// does not expect); the file ending inside braces is error 1.
pub fn parse(text: &str) -> Result<Vec<TocStyle>, TocError> {
    let toks = tokens(text)?;
    let mut out = Vec::new();
    let mut k = 0;
    let last_line = toks.last().map_or(1, |t| t.1);
    let eof = TocError::Unknown(1, last_line);
    while k < toks.len() {
        let (Token::Str(name), line) = &toks[k] else { return Err(TocError::Syntax(toks[k].1)) };
        k += 1;
        match toks.get(k) {
            Some((Token::Punct('{'), _)) => k += 1,
            Some((_, l)) => return Err(TocError::Syntax(*l)),
            None => return Err(TocError::Syntax(*line)),
        }
        let mut s = TocStyle { name: name.clone(), ..TocStyle::default() };
        loop {
            let Some((tok, line)) = toks.get(k) else { return Err(eof) };
            let line = *line;
            k += 1;
            let key = match tok {
                Token::Punct('}') => break,
                Token::Word(w) => KEYS.iter().position(|key| key.eq_ignore_ascii_case(w)).ok_or(TocError::Syntax(line))?,
                _ => return Err(TocError::Syntax(line)),
            };
            if !matches!(toks.get(k), Some((Token::Punct('='), _))) {
                return Err(toks.get(k).map_or(eof.clone(), |t| TocError::Syntax(t.1)));
            }
            let Some((value, vline)) = toks.get(k + 1) else { return Err(eof) };
            k += 2;
            let bad = TocError::Syntax(*vline);
            let word = match value {
                Token::Word(w) => Some(w.as_str()),
                _ => None,
            };
            let string = match value {
                Token::Str(s) => Some(s.as_str()),
                _ => None,
            };
            let flag = || match word.map(str::to_ascii_lowercase).as_deref() {
                Some("false") => Ok(false),
                Some("true") => Ok(true),
                _ => Err(bad.clone()),
            };
            let number = || word.and_then(|w| w.parse::<i64>().ok()).ok_or(bad.clone());
            let pick = |list: &[&str]| word.and_then(|w| list.iter().position(|i| i.eq_ignore_ascii_case(w))).ok_or(bad.clone());
            match key {
                0 => s.center_top = flag()?,
                1 => s.number_top = flag()?,
                2 => s.one_left = number()?,
                3 => s.one_runover = number()?,
                4 => s.one_right = number()?,
                5 => s.multi_left = number()?,
                6 => s.multi_increment = number()?,
                7 => s.multi_runover = number()?,
                8 => s.max_runover = flag()?,
                9 => s.multi_right = number()?,
                10 => {
                    // Item 1 (Dot_5) and any other give '"', as the program's switch does.
                    s.guide = match pick(&["Dot_3", "Dot_5", "Dot_6", "Dots_36"])? {
                        0 => b'\'',
                        2 => b',',
                        3 => b'-',
                        _ => b'"',
                    }
                }
                11 => s.page_numbers = pick(&["braille", "print", "both"])? as i64,
                12..=14 => {
                    string.ok_or(bad.clone())?;
                }
                15 => s.numpos = string.ok_or(bad.clone())?.chars().take(9).collect(),
                16 => s.end_codes = codes_of(string.ok_or(bad.clone())?).chars().take(99).collect(),
                17 => s.suspend = flag()?,
                _ => s.remove_newlines = flag()?,
            }
        }
        out.push(s);
    }
    Ok(out)
}

// ------------------------------------------------------------------ a document's settings

/// The settings block of a document file, or a new document's when `s` is not one. A block whose lowest level (+86) is
/// 0 comes from before the contents settings: it takes a new document's, with contents style 2 for the French tables
/// (FUN_008800a0, FUN_00882560).
fn block(s: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if s.len() < 88 {
        return std::borrow::Cow::Owned(crate::dxfile::new_settings());
    }
    if s[86..88] != [0, 0] {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut own = s.to_vec();
    own[64..88].copy_from_slice(&crate::dxfile::new_settings()[64..88]);
    let table = s[32..40].split(|&b| b == 0).next().unwrap_or_default();
    if table.eq_ignore_ascii_case(b"franc") || table.eq_ignore_ascii_case(b"francu") {
        own[65] = 2;
    }
    std::borrow::Cow::Owned(own)
}

/// A document's Table of Contents settings from its settings block (+64 to +87, spec 05-B): its contents style
/// number (1 for tocdef's first entry; -1 Custom) and its own values (the Custom ones). Its NumPos and EndCodes are
/// the ending codes of its TOC:numpos and TOC:end styles, which the caller adds.
pub fn from_settings(s: &[u8]) -> (i64, TocStyle) {
    let s = block(s);
    let w = |at: usize| i64::from(u16::from_be_bytes([s[at], s[at + 1]]));
    let number = i64::from(i16::from_be_bytes([s[64], s[65]]));
    let t = TocStyle {
        name: CUSTOM.into(),
        center_top: s[66] & 1 != 0,
        suspend: s[66] & 2 != 0,
        remove_newlines: s[66] & 4 != 0,
        number_top: s[67] != 0,
        one_runover: w(68),
        multi_runover: w(70),
        one_left: w(72),
        multi_left: w(74),
        multi_increment: w(76),
        one_right: w(78),
        multi_right: w(80),
        guide: s[82],
        max_runover: s[83] != 0,
        page_numbers: w(84),
        lowest: w(86),
        numpos: String::new(),
        end_codes: String::new(),
    };
    (number, t)
}

/// Puts the contents style number in a settings block, and with `own` the document's own values: all but the page
/// numbers kind (+84), which the dialog never stores (B14.7). An empty block becomes a new document's first.
pub fn put_settings(s: &mut Vec<u8>, number: i64, own: Option<&TocStyle>) {
    if let std::borrow::Cow::Owned(own) = block(s) {
        *s = own;
    }
    s[64..66].copy_from_slice(&(number.clamp(-1, 0x7fff) as i16).to_be_bytes());
    let Some(t) = own else { return };
    let mut put = |at: usize, v: i64| s[at..at + 2].copy_from_slice(&(v.clamp(0, 0xffff) as u16).to_be_bytes());
    put(68, t.one_runover);
    put(70, t.multi_runover);
    put(72, t.one_left);
    put(74, t.multi_left);
    put(76, t.multi_increment);
    put(78, t.one_right);
    put(80, t.multi_right);
    put(86, t.lowest);
    s[66] = u8::from(t.center_top) | u8::from(t.suspend) << 1 | u8::from(t.remove_newlines) << 2;
    s[67] = u8::from(t.number_top);
    s[82] = t.guide;
    s[83] = u8::from(t.max_runover);
}

/// The tocdef entry a style number names (from 1), when it is there and not retired.
pub fn entry(number: i64, styles: &[TocStyle]) -> Option<&TocStyle> {
    usize::try_from(number - 1).ok().and_then(|i| styles.get(i)).filter(|s| !s.name.is_empty())
}

/// The ContentsStyle name of a style number (spec B13.2): the entry's name, or "Custom".
pub fn style_name(number: i64, styles: &[TocStyle]) -> String {
    entry(number, styles).map_or(CUSTOM.to_string(), |s| s.name.clone())
}

/// The style a document's table is made with (spec B14.7): the tocdef entry its number names, else its own
/// values with NumPos and EndCodes from the ending codes of its TOC:numpos and TOC:end styles.
pub fn effective(number: i64, own: &TocStyle, styles: &[TocStyle], numpos: &str, end_codes: &str) -> TocStyle {
    entry(number, styles).cloned().unwrap_or_else(|| TocStyle { name: CUSTOM.into(), numpos: numpos.into(), end_codes: end_codes.into(), ..own.clone() })
}

/// A template's Contents* keys as a document's settings: the style number of its ContentsStyle (the tocdef entry
/// of that name, any case; else -1 Custom) and its values. INFERENCE (B13 STILL UNKNOWN 8): ContentsGuideDotBraille's
/// item is taken as the guide character of the same place in GUIDE_CHARS.
pub fn from_header(h: &crate::templates::DxtHeader, styles: &[TocStyle]) -> (i64, TocStyle) {
    let number = styles.iter().position(|s| !s.name.is_empty() && s.name.eq_ignore_ascii_case(&h.contents_style)).map_or(-1, |i| i as i64 + 1);
    let t = TocStyle {
        name: CUSTOM.into(),
        suspend: h.suspend_ref_page_nums != 0,
        remove_newlines: h.remove_internal_newlines != 0,
        center_top: h.center_top_level != 0,
        number_top: h.number_top_level != 0,
        one_left: h.initial_indent_one_level,
        one_runover: h.runover_one_level,
        one_right: h.right_margin_one_level,
        multi_left: h.initial_indent_multi_level,
        multi_increment: h.incremental_indent,
        multi_runover: h.runover_multi_level,
        max_runover: h.add_max_indent != 0,
        multi_right: h.right_margin_multi_level,
        guide: usize::try_from(h.guide_dot).ok().and_then(|i| GUIDE_CHARS.get(i).copied()).unwrap_or(b'"'),
        page_numbers: h.page_num_style,
        lowest: h.lowest_level,
        numpos: String::new(),
        end_codes: String::new(),
    };
    (number, t)
}

/// The dialog's Place Numbers item of a NumPos value: "Last<N>" with N from 2 to 7 is item N - 1, anything else
/// item 0 (Right-Aligned).
pub fn numpos_item(numpos: &str) -> usize {
    match last_n(numpos) {
        Some(n) => n - 1,
        None => 0,
    }
}

/// The NumPos value of a Place Numbers item.
pub fn numpos_of_item(item: usize) -> String {
    if item == 0 { "Right".into() } else { format!("Last{}", item + 1) }
}

/// The Place Numbers list: "Right-Aligned", then "In Last N Cells" for N from 2 to 7.
pub fn numpos_items() -> Vec<String> {
    std::iter::once("Right-Aligned".to_string()).chain((2..8).map(|n| crate::tr!("In Last {n} Cells", n))).collect()
}

/// N of "Last<N>" (sscanf "Last%d": digits after "Last", anything after them ignored) when it is 2 to 7.
fn last_n(numpos: &str) -> Option<usize> {
    let digits: String = numpos.strip_prefix("Last")?.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|n| (2..8).contains(n))
}

// ------------------------------------------------------------------ the rp codes of the heading styles

/// The heading styles the rp codes go in: "h1", "h2", "h3" when the document has no "h1." style, else "h1.", "h2.",
/// "h3.".
pub const RP_STYLES: [[&str; 3]; 2] = [["h1", "h2", "h3"], ["h1.", "h2.", "h3."]];

/// Whether the document's heading styles lack the rp codes a table needs (spec B14.3, message 3809): its "h1."
/// style, else its "h1" style, has beginning codes without "rps1". Answers the RP_STYLES family to add them to.
/// `begin` gives a style's beginning codes (running text), None when there is no such style.
pub fn missing_rp_codes(begin: impl Fn(&str) -> Option<String>) -> Option<usize> {
    let (k, codes) = begin("h1.").map(|b| (1, b)).or_else(|| begin("h1").map(|b| (0, b)))?;
    (!codes.contains("rps1")).then_some(k)
}

/// A heading style's codes with the rp codes of level `level` (1 to 3) added: [rpsN] after its beginning codes and
/// [rpeN] before its ending codes.
pub fn with_rp_codes(level: usize, begin: &str, end: &str) -> (String, String) {
    (format!("{begin}{OPEN}rps{level}{CLOSE}"), format!("{OPEN}rpe{level}{CLOSE}{end}"))
}

/// The message asking to add them (3809).
pub const RP_QUESTION: &str = crate::mark!("This document does not have the rp codes in the header styles needed to generate a table of contents. Choose Yes to have BrailleCraft add them.");
/// The question when the caret is inside a style and no table was generated before (3811).
pub const INSIDE_STYLE_QUESTION: &str = crate::mark!("The cursor is inside a style. The table of contents will be inserted above the style.");
/// The note after a table whose last print page number was missing (2838).
pub const NO_PRINT_NUMBERS: &str = crate::mark!("BrailleCraft has no recorded print page numbers for this document, so the table of contents will not include them. If you imported this document from Microsoft Word, then try checking the \"Mark print page breaks\" option.");

// ------------------------------------------------------------------ the patterns of an entry

/// The two patterns of a table's lines: the top level's (used for level 1 when not empty) and every other level's.
/// "^t" is the entry's text, "^i" its braille page number, "^r" its print page number, "^n" the code [hlN] of its
/// level N, "^m" [hlN-1]; "[" and "]" mark codes. `cells` is the cells per line, for a "Last<N>" leader.
pub fn patterns(t: &TocStyle, cells: usize) -> (String, String) {
    let top = match (t.center_top, t.number_top, t.page_numbers) {
        (false, false, _) => "^m^t",
        (false, true, _) => "",
        (true, false, _) => "[hds]^t[hde]",
        (true, true, 1) => "[hds]^t ^r[hde]",
        (true, true, 2) => "[hds]^t [:]^i ^r[;][hde]",
        (true, true, _) => "[hds]^t ^i[hde]",
    };
    let numbers = match t.page_numbers {
        1 => "^r",
        2 => "[:]^i ^r[;]",
        _ => "^i",
    };
    let general = format!("^{}^t{}{numbers}", if t.center_top { 'm' } else { 'n' }, leader(t, cells));
    (top.to_string(), general)
}

/// The guide dot leader to the page number (spec B14.4): "[fr;p~X.]", or with NumPos "Last<N>" (N 2 to 7) a tab to
/// the cell N - 1 before the line's last, "[tabWlp~X.]" with W the cells per line less N - 1.
pub fn leader(t: &TocStyle, cells: usize) -> String {
    let g = t.guide as char;
    match last_n(&t.numpos) {
        Some(n) => format!("[tab{}lp~{g}.]", cells as i64 - (n as i64 - 1)),
        None => format!("[fr;p~{g}.]"),
    }
}

/// The [hi] code of a table with `levels` levels (spec B14.5).
pub fn hi_code(t: &TocStyle, levels: i64) -> String {
    let v = if levels < 2 {
        [t.one_left, t.one_left + t.one_runover, t.one_right, t.multi_increment, t.multi_increment, 0]
    } else if !t.max_runover {
        [t.multi_left, t.multi_left + t.multi_runover, t.multi_right, t.multi_increment, t.multi_increment, 0]
    } else {
        [t.multi_left, t.multi_left + t.multi_runover + (levels - 1) * t.multi_increment, t.multi_right, t.multi_increment, 0, 0]
    };
    format!("hi{}:{}:{}:{}:{}:{}", v[0], v[1], v[2], v[3], v[4], v[5])
}

/// The headings of a table: the ending codes of TOC:title (None: no such style), TOC:left and TOC:right.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headings {
    pub title: Option<String>,
    pub left: String,
    pub right: String,
}

/// The heading of a table (spec B14.5), running text: [led] when reference page numbering is suspended, the
/// title between [hds] and [hde], then [l][<] when there are no column headings, else the left one, the right one
/// flush right between [:] and [;], and [l].
pub fn heading(t: &TocStyle, h: &Headings) -> String {
    let code = |c: &str| format!("{OPEN}{c}{CLOSE}");
    let mut out = String::new();
    if t.suspend {
        out += &code("led");
    }
    out += &code("hds");
    out += h.title.as_deref().unwrap_or(DEFAULT_TITLE);
    out += &code("hde");
    if h.left.is_empty() && h.right.is_empty() {
        out += &code("l");
        out += &code("<");
    } else {
        out += &h.left;
        if !h.right.is_empty() {
            out += &code("fr");
            out += &code(":");
            out += &h.right;
            out += &code(";");
        }
        out += &code("l");
    }
    out
}

// ------------------------------------------------------------------ the entries

/// A forward-only walk over a document's characters by place, so the text of every entry is read in one pass
/// over a long document (reference points come in document order); a place before the last one starts again.
struct Walker<'a> {
    doc: &'a Shown,
    chars: std::str::Chars<'a>,
    at: usize,
    code: usize,
}

impl<'a> Walker<'a> {
    fn new(doc: &'a Shown) -> Walker<'a> {
        Walker { doc, chars: doc.text.chars(), at: 0, code: 0 }
    }

    fn seek(&mut self, pos: usize) {
        if pos < self.at {
            *self = Walker::new(self.doc);
        }
        while self.at < pos && self.chars.next().is_some() {
            self.at += 1;
        }
        while self.doc.codes.get(self.code).is_some_and(|c| c.0 < pos) {
            self.code += 1;
        }
    }

    fn next(&mut self) -> Option<char> {
        let c = self.chars.next()?;
        self.at += 1;
        Some(c)
    }

    /// The code that starts here, if any.
    fn code_here(&self) -> Option<(usize, usize)> {
        self.doc.codes.get(self.code).filter(|c| c.0 == self.at).copied()
    }

    /// Reads the code that starts here: its name, with the brackets of codes inside it as code marks.
    fn read_code(&mut self, (start, end): (usize, usize)) -> String {
        let mut name = String::new();
        for p in start..end {
            let Some(c) = self.next() else { break };
            if p == start || p + 1 == end {
                continue;
            }
            let inner = matches!(c, '[' | ']') && self.doc.inner.iter().any(|s| s.0 == p || s.1 == p + 1);
            name.push(match c {
                '[' if inner => OPEN,
                ']' if inner => CLOSE,
                c => c,
            });
        }
        self.code += 1;
        name
    }
}

/// The text of an entry, from after the code its reference point starts at to the place it ends (spec B14.4),
/// running text. Codes are kept except: a code ending at the entry's end, or not ended before it; [sk1] before any
/// of the entry's text; [vss] and [vse]; with `remove_newlines`, [<] and [l] become a space. A code longer than 99
/// characters goes in as text. The editor's own line break after [p] or [l] is no character.
fn entry_text(w: &mut Walker, r: &ReferencePoint, remove_newlines: bool, out: &mut String) {
    w.seek(r.start);
    if let Some(span) = w.code_here() {
        w.read_code(span);
    }
    let begun = out.len();
    let mut after_break = false;
    while w.at < r.end {
        let name = if let Some(span) = w.code_here() {
            let name = w.read_code(span);
            after_break = breaks_line(&name);
            if span.1 >= r.end {
                continue;
            }
            name
        } else {
            let Some(c) = w.next() else { break };
            if c == '\n' && std::mem::take(&mut after_break) {
                continue;
            }
            after_break = false;
            if c != '\n' {
                out.push(c);
                continue;
            }
            "<".to_string()
        };
        if (name == "sk1" && out.len() == begun) || name == "vss" || name == "vse" {
            continue;
        }
        if remove_newlines && (name == "<" || name == "l") {
            out.push(' ');
        } else if name.chars().count() > 98 {
            out.push('[');
            out.push_str(&name);
            out.push(']');
        } else {
            out.push(OPEN);
            out.push_str(&name);
            out.push(CLOSE);
        }
    }
}

/// The table's lines (spec B14.4), running text, from each reference point of the laid-out pages whose level is
/// at most `t.lowest` (every level when it is 0): the top pattern for level 1 when it is not empty, the general one
/// for the rest. Answers the lines, the highest level included, the number of entries, and whether the last entry
/// given a print page number had none (message 2838).
pub fn entries(doc: &Shown, pages: &[Page], t: &TocStyle, cells: usize) -> (String, i64, usize, bool) {
    let (top, general) = patterns(t, cells);
    let mut out = String::new();
    let mut levels = 0;
    let mut count = 0;
    let mut missing = false;
    let mut w = Walker::new(doc);
    for r in pages.iter().flat_map(|p| &p.references) {
        if t.lowest != 0 && r.value > t.lowest {
            continue;
        }
        levels = levels.max(r.value);
        count += 1;
        let pattern = if r.value == 1 && !top.is_empty() { &top } else { &general };
        let mut cs = pattern.chars();
        while let Some(c) = cs.next() {
            match c {
                '^' => match cs.next() {
                    Some('i') => out.push_str(&r.first_page),
                    Some('r') => {
                        missing = r.first_print.is_empty();
                        out.push_str(&r.first_print);
                    }
                    Some('n') => out.push_str(&format!("{OPEN}hl{}{CLOSE}", r.value)),
                    Some('m') => out.push_str(&format!("{OPEN}hl{}{CLOSE}", r.value - 1)),
                    Some('t') => entry_text(&mut w, r, t.remove_newlines, &mut out),
                    _ => {}
                },
                '[' => out.push(OPEN),
                ']' => out.push(CLOSE),
                c => out.push(c),
            }
        }
    }
    (out, levels, count, missing)
}

/// The whole table as it goes in (spec B14.5), running text: [es~TOC:marker.], the [hi] code, the heading, the
/// lines, [hi] and [ee~TOC:marker.].
pub fn table(t: &TocStyle, levels: i64, h: &Headings, lines: &str) -> String {
    format!("{OPEN}es~{MARKER}{CLOSE}{OPEN}{}{CLOSE}{}{lines}{OPEN}hi{CLOSE}{OPEN}ee~{MARKER}{CLOSE}", hi_code(t, levels), heading(t, h))
}

/// The span of a table generated before: from the start of the last [es~TOC:marker.] to the end of the last
/// [ee~TOC:marker.] (the program notes each as its formatter meets them); None when there is none or the end comes
/// first.
pub fn find_marker(doc: &Shown) -> Option<(usize, usize)> {
    let (begin, end) = (format!("es~{MARKER}"), format!("ee~{MARKER}"));
    let (mut s, mut e) = (None, None);
    for (name, span) in doc.code_names().iter().zip(&doc.codes) {
        if *name == begin {
            s = Some(span.0);
        } else if *name == end {
            e = Some(span.1);
        }
    }
    let (s, e) = (s?, e?);
    (e >= s).then_some((s, e))
}

/// The style place `pos` is inside (spec B14.5): the start of the innermost [es~name] before it whose [ee~name]
/// is not before it.
fn style_start_around(doc: &Shown, pos: usize) -> Option<usize> {
    let mut open: Vec<(String, usize)> = Vec::new();
    for (name, span) in doc.code_names().iter().zip(&doc.codes) {
        if span.1 > pos {
            break;
        }
        if let Some(n) = name.strip_prefix("es~") {
            open.push((n.to_string(), span.0));
        } else if let Some(n) = name.strip_prefix("ee~") {
            if let Some(k) = open.iter().rposition(|o| o.0 == n) {
                open.remove(k);
            }
        }
    }
    open.last().map(|o| o.1)
}

/// Whether generating asks message 3811 first: no table was generated before and the caret is inside a style.
pub fn asks_inside_style(doc: &Shown, caret: usize) -> bool {
    find_marker(doc).is_none() && style_start_around(doc, caret).is_some()
}

/// What generating does to the document: places `from` to `to` (the earlier table, or none) become `insert`; the
/// caret's new place; whether the 2838 note is due; how many entries the table has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    pub from: usize,
    pub to: usize,
    pub insert: Shown,
    pub caret: usize,
    pub missing_print: bool,
    pub entries: usize,
}

fn splice(doc: &Shown, from: usize, to: usize, put: &Shown) -> Shown {
    let mut out = doc.slice(0, from);
    out.push(put);
    out.push(&doc.slice(to, doc.text.chars().count()));
    out
}

/// Generates the table after the dialog (spec B14.5). The entries are read from `layout` of the document; a table
/// generated before is replaced, else the table goes in at the caret, above the style the caret is inside (the
/// caller has asked 3811 first, asks_inside_style), followed by the style's end codes. The document with that first
/// table is laid out again and the table made again from it, so its page numbers allow for the table's own pages
/// (INFERENCE, B14.5: a table that changes its own page count then is not corrected a third time).
pub fn generate(doc: &Shown, caret: usize, t: &TocStyle, h: &Headings, cells: usize, layout: &mut dyn FnMut(&Shown) -> Vec<Page>) -> Generated {
    let (lines, levels, _, _) = entries(doc, &layout(doc), t, cells);
    let marker = find_marker(doc);
    let (from, to, end_codes) = match marker {
        Some((s, e)) => (s, e, String::new()),
        None => {
            let mut place = caret;
            while place > 0 {
                match style_start_around(doc, place) {
                    Some(s) if s < place => place = s,
                    _ => break,
                }
            }
            (place, place, t.end_codes.clone())
        }
    };
    let first = Shown::from_running(&(table(t, levels, h, &lines) + &end_codes));
    let doc2 = splice(doc, from, to, &first);
    let pages = layout(&doc2);
    let (lines, levels, count, missing) = entries(&doc2, &pages, t, cells);
    drop(pages);
    let insert = Shown::from_running(&(table(t, levels, h, &lines) + &end_codes));
    let mut c = caret;
    if from < c {
        c = if to < c { c - (to - from) } else { from };
    }
    if from < c {
        c += insert.text.chars().count();
    }
    Generated { from, to, insert, caret: c, missing_print: missing, entries: count }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{format, Layout};

    fn shipped() -> Vec<TocStyle> {
        let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/tocdef.txt")).unwrap();
        parse(&text).unwrap()
    }

    #[test]
    fn parse_shipped_tocdef() {
        let s = shipped();
        assert_eq!(s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["BANA Textbook", "Francais standard", "UK Basic", "UK Book"]);
        assert_eq!((s[0].guide, s[0].page_numbers, s[0].end_codes.as_str(), s[0].numpos.as_str()), (b'"', 1, "\u{1c}top\u{1f}", "Right"));
        assert_eq!((s[2].numpos.as_str(), s[2].max_runover, s[2].guide, s[2].one_runover), ("Last4", true, b'-', 3));
        assert_eq!((s[1].suspend, s[1].remove_newlines, s[1].multi_runover, s[1].guide), (true, true, 4, b'\''));
        assert_eq!(s[3].end_codes, "\u{1c}hds\u{1f}\u{1c}q~\"33333333333\u{1f}\u{1c}hde\u{1f}\u{1c}top\u{1f}");
    }

    #[test]
    fn parse_defaults_and_retired_entries() {
        let s = parse("\"A\" { }\n\"\" { }\n\"C\" { use = BOTH guidedots = dot_6 }").unwrap();
        assert_eq!(s[0], TocStyle { name: "A".into(), ..TocStyle::default() });
        let d = &s[0];
        assert_eq!((d.center_top, d.number_top, d.one_runover, d.multi_runover, d.max_runover, d.one_left), (false, true, 4, 2, false, 1));
        assert_eq!((d.multi_left, d.multi_increment, d.one_right, d.multi_right, d.guide, d.page_numbers, d.lowest), (1, 2, 6, 6, b'"', 0, 99));
        assert_eq!(style_name(2, &s), CUSTOM);
        assert_eq!(style_name(3, &s), "C");
        assert_eq!((s[2].page_numbers, s[2].guide), (2, b','));
    }

    #[test]
    fn parse_unknown_key_is_syntax_error_with_line() {
        assert_eq!(parse("# x\n\"A\"\n{\n  Colour = red\n}\n"), Err(TocError::Syntax(4)));
        assert_eq!(parse("\"A\" { CenterTopLevel = 3 }"), Err(TocError::Syntax(1)));
        assert_eq!(parse("\"A\" {\n CenterTopLevel = true\n"), Err(TocError::Unknown(1, 2)));
        assert_eq!(TocError::Syntax(4).message("tocdef.txt"), "Syntax error in tocdef.txt at or near line 4.");
    }

    #[test]
    fn patterns_table() {
        let t = |c, n, u| TocStyle { center_top: c, number_top: n, page_numbers: u, guide: b'\'', ..TocStyle::default() };
        assert_eq!(patterns(&t(false, false, 0), 40).0, "^m^t");
        assert_eq!(patterns(&t(false, true, 0), 40).0, "");
        assert_eq!(patterns(&t(true, false, 1), 40).0, "[hds]^t[hde]");
        assert_eq!(patterns(&t(true, true, 0), 40).0, "[hds]^t ^i[hde]");
        assert_eq!(patterns(&t(true, true, 1), 40).0, "[hds]^t ^r[hde]");
        assert_eq!(patterns(&t(true, true, 2), 40).0, "[hds]^t [:]^i ^r[;][hde]");
        assert_eq!(patterns(&t(true, true, 7), 40).0, "[hds]^t ^i[hde]");
        assert_eq!(patterns(&t(false, true, 0), 40).1, "^n^t[fr;p~'.]^i");
        assert_eq!(patterns(&t(true, true, 2), 40).1, "^m^t[fr;p~'.][:]^i ^r[;]");
    }

    #[test]
    fn leader_right_and_last4() {
        let t = TocStyle { guide: b'\'', numpos: "Right".into(), ..TocStyle::default() };
        assert_eq!(leader(&t, 40), "[fr;p~'.]");
        let t = TocStyle { guide: b'-', numpos: "Last4".into(), ..TocStyle::default() };
        assert_eq!(leader(&t, 40), "[tab37lp~-.]");
        assert_eq!((numpos_item("Last4"), numpos_item("Last8"), numpos_item("Right"), numpos_of_item(3)), (3, 0, 0, "Last4".to_string()));
    }

    #[test]
    fn hi_single_multi_max() {
        let t = TocStyle::default();
        assert_eq!(hi_code(&t, 1), "hi1:5:6:2:2:0");
        assert_eq!(hi_code(&t, 3), "hi1:3:6:2:2:0");
        let t = TocStyle { max_runover: true, ..TocStyle::default() };
        assert_eq!(hi_code(&t, 3), "hi1:7:6:2:0:0");
    }

    #[test]
    fn heading_forms() {
        let t = TocStyle::default();
        let h = Headings { title: None, left: String::new(), right: String::new() };
        assert_eq!(Shown::from_running(&heading(&t, &h)).to_running(), heading(&t, &h));
        assert_eq!(heading(&t, &h), "\u{1c}hds\u{1f},3t5ts\u{1c}hde\u{1f}\u{1c}l\u{1f}\u{1c}<\u{1f}");
        let h = Headings { title: Some("X".into()), left: "L".into(), right: "R".into() };
        let s = TocStyle { suspend: true, ..t };
        assert_eq!(heading(&s, &h), "\u{1c}led\u{1f}\u{1c}hds\u{1f}X\u{1c}hde\u{1f}L\u{1c}fr\u{1f}\u{1c}:\u{1f}R\u{1c};\u{1f}\u{1c}l\u{1f}");
    }

    fn doc_of(marked: &str) -> Shown {
        Shown::marked(marked)
    }

    fn lay(d: &Shown) -> Vec<Page> {
        format(d, &Layout::braille(40, 25), None)
    }

    #[test]
    fn entries_filter_lowest() {
        let d = doc_of("[rps1]Aa[rpe1] x [rps2]Bb[rpe2] y [rps3]Cc[rpe3] z");
        let t = TocStyle { lowest: 2, ..TocStyle::default() };
        let (lines, levels, count, _) = entries(&d, &lay(&d), &t, 40);
        assert_eq!((levels, count), (2, 2));
        let shown = Shown::from_running(&lines).text;
        assert!(shown.contains("Aa") && shown.contains("Bb") && !shown.contains("Cc"), "{shown}");
        assert!(shown.starts_with("[hl1]Aa[fr;p~\".]"), "{shown}");
    }

    #[test]
    fn entry_text_drops_codes_as_the_program_does() {
        let d = doc_of("[rps1][sk1]A[vss]b[l]c[rpe1]");
        let t = TocStyle { number_top: false, center_top: true, ..TocStyle::default() };
        let (lines, ..) = entries(&d, &lay(&d), &t, 40);
        assert_eq!(Shown::from_running(&lines).text, "[hds]Ab[l]\nc[hde]");
        let t = TocStyle { remove_newlines: true, ..t };
        let (lines, ..) = entries(&d, &lay(&d), &t, 40);
        assert_eq!(Shown::from_running(&lines).text, "[hds]Ab c[hde]");
    }

    #[test]
    fn missing_print_follows_last_entry() {
        let d = doc_of("[rps1]A[rpe1] [lea]5 [rps1]B[rpe1]");
        let t = TocStyle { page_numbers: 1, ..TocStyle::default() };
        let (_, _, _, missing) = entries(&d, &lay(&d), &t, 40);
        assert!(!missing);
        let d = doc_of("[lea]5 [rps1]A[rpe1] [rps2]B[rpe2]");
        let pages = lay(&d);
        let refs: Vec<_> = pages.iter().flat_map(|p| &p.references).collect();
        let (_, _, _, missing) = entries(&d, &pages, &t, 40);
        assert_eq!(missing, refs.last().unwrap().first_print.is_empty());
    }

    #[test]
    fn marker_found_and_replaced_end_codes_only_once() {
        let t = TocStyle { end_codes: "\u{1c}top\u{1f}".into(), ..TocStyle::default() };
        let h = Headings::default();
        let mut d = doc_of("[rps1]One[rpe1] text [rps2]Two[rpe2]");
        for _ in 0..2 {
            let g = generate(&d, 0, &t, &h, 40, &mut lay);
            assert_eq!(g.entries, 2);
            d = splice(&d, g.from, g.to, &g.insert);
        }
        let running = d.to_running();
        assert_eq!(running.matches("es~TOC:marker.").count(), 1);
        assert_eq!(running.matches("ee~TOC:marker.\u{1f}\u{1c}top\u{1f}").count(), 1);
        assert_eq!(running.matches("top").count(), 1);
        assert!(running.starts_with("\u{1c}es~TOC:marker.\u{1f}\u{1c}hi1:3:6:2:2:0\u{1f}"), "{running:?}");
    }

    #[test]
    fn generate_moves_above_the_style_and_keeps_the_caret() {
        let t = TocStyle::default();
        let d = doc_of("ab [es~para.]cd[rps1]X[rpe1][ee~para.]");
        let caret = 15;
        assert!(asks_inside_style(&d, caret));
        let g = generate(&d, caret, &t, &Headings::default(), 40, &mut lay);
        assert_eq!((g.from, g.to), (3, 3));
        assert_eq!(g.caret, caret + g.insert.text.chars().count());
        assert!(!asks_inside_style(&d, 2));
    }

    #[test]
    fn settings_round_trip_and_rp_codes() {
        let mut s = Vec::new();
        let own = TocStyle { center_top: true, remove_newlines: true, guide: b'-', lowest: 3, one_left: 2, ..TocStyle::default() };
        put_settings(&mut s, -1, Some(&own));
        let (n, back) = from_settings(&s);
        assert_eq!(n, -1);
        assert_eq!(back, TocStyle { name: CUSTOM.into(), ..own });
        assert_eq!(from_settings(&[]).0, 1);
        // A file from before these settings holds zeros in their place.
        let mut before = vec![0u8; s.len()];
        assert_eq!(from_settings(&before), from_settings(&[]));
        before[32..38].copy_from_slice(b"francu");
        assert_eq!(from_settings(&before).0, 2);
        put_settings(&mut before, 1, None);
        assert_eq!(from_settings(&before), from_settings(&[]));
        let begin = |n: &str| (n == "h1").then(|| "\u{1c}hds\u{1f}".to_string());
        assert_eq!(missing_rp_codes(begin), Some(0));
        assert_eq!(missing_rp_codes(|n| (n == "h1.").then(|| "\u{1c}rps1\u{1f}".to_string())), None);
        assert_eq!(with_rp_codes(2, "a", "b"), ("a\u{1c}rps2\u{1f}".into(), "\u{1c}rpe2\u{1f}b".into()));
    }

    #[test]
    fn guide_dot_written_as_dot_3() {
        // A Custom table with Dot 6 kept in the settings, then the text template: the writer's out-of-range rule.
        let mut doc = crate::dxfile::DxDocument {
            kind: crate::DocumentKind::Braille,
            version: 1,
            page_numbering: [4, 4, 2, 2, 1],
            translated_line: false,
            six_key: false,
            tables: Default::default(),
            text: String::new(),
            styles: Vec::new(),
            style_index: Vec::new(),
            coded_view: false,
            hyphenation: 2,
            view_font: 1202,
            settings: crate::dxfile::new_settings(),
            embosser: String::new(),
            sections: Vec::new(),
            layout: None,
            print_page: (0, 0),
            caret: 0,
            ebraille: None,
        };
        put_settings(&mut doc.settings, -1, Some(&TocStyle { guide: b',', ..TocStyle::default() }));
        let out = String::from_utf8(crate::templates::write_dxt(&crate::templates::dxt_header(&doc, CUSTOM), &[], "x.dxt")).unwrap();
        assert!(out.contains("\nContentsGuideDotBraille: Dot_3\n") && out.contains("\nContentsStyle: Custom\n"));
    }
}
