//! Pictures (re/spec/39-pictures.md): the [gd~] code that holds a tactile picture as rows of braille cells, the
//! picture file reader (.brg, .sig, .vim and any other text file), Layout, Picture's Align and dot resolution
//! items, the text a screen reader and the status line give for a picture, and the picture rows a job sends.
//!
//! The code, between its brackets: `gd~RES:ALIGN COLSxROWS~DATA`, RES "vp", "in20" or "in16", ALIGN one character
//! (l left, r right, anything else centre), DATA COLS * ROWS braille ASCII characters row by row ('{' a blank cell).
//! Alternatives may follow (`~in16:...~DATA`); the one of the highest resolution is used. BrailleCraft adds the
//! picture's description after the data as `~alt:TEXT`, which a reader of the code that does not know it stops at
//! (it is not a resolution name), so the code stays readable there.

use std::sync::Arc;

use crate::doctext::{Shown, CLOSE, OPEN};
use crate::format::Page;

/// The dot pitch of a picture: 2.5 mm (vp), 2.0 mm (in20), 1.6 mm (in16), in the order of the code's name table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Resolution {
    Vp,
    In20,
    In16,
}

impl Resolution {
    pub const ALL: [Resolution; 3] = [Resolution::Vp, Resolution::In20, Resolution::In16];

    pub fn name(self) -> &'static str {
        ["vp", "in20", "in16"][self as usize]
    }

    /// The menu item of the resolution: 2507, 2508, 2509.
    pub fn item(self) -> i32 {
        2507 + self as i32
    }

    /// The mode a job sends the picture's rows in: 2, 4, 8.
    pub fn mode(self) -> u8 {
        2 << self as u8
    }

    /// Dot pitch in hundredths of a millimetre.
    pub fn pitch(self) -> u32 {
        [250, 200, 160][self as usize]
    }

    /// Width in braille cells of `cols` picture columns (FUN_00db9620).
    pub fn width_cells(self, cols: usize) -> usize {
        match self {
            Resolution::Vp => (3 * cols + 2) >> 2,
            Resolution::In20 => (cols * 65 + 50) / 100,
            Resolution::In16 => (cols * 52 + 50) / 100,
        }
    }

    /// Height in braille lines of `rows` picture rows (FUN_00db9680), the formulas as written there.
    #[allow(clippy::manual_div_ceil)]
    pub fn height_lines(self, rows: usize) -> usize {
        match self {
            Resolution::Vp => (rows * 75 + 99) / 100,
            Resolution::In20 => (rows * 60 + 99) / 100,
            Resolution::In16 => (rows * 48 + 99) / 100,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
}

impl Align {
    fn from_char(c: char) -> Align {
        match c {
            'L' | 'l' => Align::Left,
            'R' | 'r' => Align::Right,
            _ => Align::Centre,
        }
    }

    /// 0 left, 1 centre, 2 right, as a job takes it.
    pub fn number(self) -> u8 {
        self as u8
    }
}

/// One picture of a [gd~] code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GdPicture {
    pub res: Resolution,
    pub align: Align,
    pub cols: usize,
    pub rows: usize,
    /// COLS * ROWS braille ASCII characters, row by row.
    pub data: Vec<u8>,
    /// The picture's description (BrailleCraft's `~alt:` part), empty when it has none.
    pub alt: String,
}

/// Reads one record at `at` (the '~' before its name): FUN_00db9480. Answers it and the place after its data.
fn record(c: &[char], at: usize) -> Option<(GdPicture, usize)> {
    if c.get(at) != Some(&'~') {
        return None;
    }
    let rest = &c[at + 1..];
    let res = Resolution::ALL.into_iter().find(|r| {
        let n = r.name();
        rest.len() > n.len() && rest[..n.len()].iter().zip(n.chars()).all(|(a, b)| a.to_ascii_lowercase() == b) && rest[n.len()] == ':'
    })?;
    let mut k = at + 1 + res.name().len() + 1;
    let align = Align::from_char(*c.get(k)?);
    k += 1;
    let mut number = |end: char| -> Option<usize> {
        let mut n = 0usize;
        loop {
            let ch = *c.get(k)?;
            k += 1;
            match ch.to_digit(10) {
                Some(d) => n = n.checked_mul(10)?.checked_add(d as usize)?,
                None if ch == end => return Some(n),
                None => return None,
            }
        }
    };
    let cols = number('x')?;
    let rows = number('~')?;
    let len = cols.checked_mul(rows)?;
    let data: Vec<u8> = c.get(k..k + len)?.iter().map(|&ch| if ch.is_ascii() { ch as u8 } else { b' ' }).collect();
    Some((GdPicture { res, align, cols, rows, data, alt: String::new() }, k + len))
}

impl GdPicture {
    /// The picture of a code's text (between its brackets), or None when it is not a [gd~] picture: the records one
    /// after another while they read, the one of the highest resolution kept (FUN_00db93c0), then the description.
    pub fn parse(code: &str) -> Option<GdPicture> {
        if !code.starts_with("gd~") {
            return None;
        }
        let c: Vec<char> = code.chars().collect();
        let mut at = 2;
        let mut best: Option<GdPicture> = None;
        while let Some((p, next)) = record(&c, at) {
            if best.as_ref().map_or(true, |b| p.res > b.res) {
                best = Some(p);
            }
            at = next;
        }
        let mut best = best?;
        let rest: String = c[at..].iter().collect();
        if let Some(alt) = rest.strip_prefix("~alt:") {
            best.alt = alt.to_string();
        }
        Some(best)
    }

    /// The code as the document holds it, brackets included.
    pub fn encode(&self) -> String {
        let a = ['l', 'c', 'r'][self.align as usize];
        let mut s = format!("{OPEN}gd~{}:{a}{}x{}~", self.res.name(), self.cols, self.rows);
        s.extend(self.data.iter().map(|&b| b as char));
        if !self.alt.is_empty() {
            s.push_str("~alt:");
            s.push_str(&self.alt);
        }
        s.push(CLOSE);
        s
    }

    /// The code as one code of the editor's text.
    pub fn shown(&self) -> Shown {
        let text = self.encode();
        let n = text.chars().count();
        Shown { text, codes: vec![(0, n)], inner: Vec::new() }
    }

    pub fn width_cells(&self) -> usize {
        self.res.width_cells(self.cols)
    }

    pub fn height_lines(&self) -> usize {
        self.res.height_lines(self.rows)
    }

    /// Row `r` as a job sends it: '{' back to a space, at most 119 characters (FUN_0081af20).
    pub fn row(&self, r: usize) -> String {
        let from = (r * self.cols).min(self.data.len());
        let to = (from + self.cols).min(self.data.len());
        self.data[from..to].iter().take(119).map(|&b| if b == b'{' { ' ' } else { b as char }).collect()
    }

    /// What a screen reader and the status line give for the picture: its description, then its size.
    pub fn spoken(&self) -> String {
        let size = format!("{} cells by {} lines, {} mm dots", self.width_cells(), self.height_lines(), ["2.5", "2.0", "1.6"][self.res as usize]);
        if self.alt.trim().is_empty() {
            format!("Picture with no description, {size}")
        } else {
            format!("Picture: {}, {size}", self.alt.trim())
        }
    }
}

/// The dots of a braille ASCII character (bit 0 dot 1 to bit 5 dot 6), lower case and the high punctuation as
/// their North American cells (the 256-byte table at 0x0168c528); 0 for control characters and above 0x7e.
pub fn cell_dots(c: u8) -> u8 {
    let c = match c {
        b'`' => b'@',
        b'a'..=b'z' | b'{'..=b'~' => c - 0x20,
        _ => c,
    };
    crate::emboss::NA_CELLS.iter().position(|&x| x == c).map_or(0, |p| p as u8)
}

/// A picture file's bytes as a text-mode C stream reads them: CR LF becomes LF and a Ctrl-Z ends the file.
fn text_mode(bytes: &[u8]) -> Vec<u8> {
    let end = bytes.iter().position(|&b| b == 0x1a).unwrap_or(bytes.len());
    let mut out = Vec::with_capacity(end);
    for (i, &b) in bytes[..end].iter().enumerate() {
        if !(b == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
            out.push(b);
        }
    }
    out
}

struct Stream<'a> {
    b: &'a [u8],
    at: usize,
}

impl Stream<'_> {
    fn raw(&mut self) -> Option<u8> {
        let b = self.b.get(self.at).copied();
        self.at += 1;
        b
    }

    /// The next significant character (FUN_0083c110): SO skips to SI, ESC or the end (an ESC that ends it is
    /// answered); FF and SI are dropped; CR is a line end.
    fn next(&mut self) -> Option<u8> {
        loop {
            let mut c = self.raw()?;
            if c == 0x0e {
                loop {
                    c = self.raw()?;
                    if c == 0x1b || c == 0x0f {
                        break;
                    }
                }
            }
            match c {
                0x0f | 0x0c | 0x1a => continue,
                0x0d => return Some(0x0a),
                c => return Some(c),
            }
        }
    }
}

/// The measure of one picture (pass 1 of FUN_0083c180).
struct Measure {
    first_row: usize,
    last_row: usize,
    lead: usize,
    end: usize,
    res: Resolution,
}

/// Reads one picture's body from the stream (FUN_0083c180): measured when `range` is None, else its rows in the
/// row range and cells in the column range written to `data`.
fn body(s: &mut Stream, range: Option<(usize, usize, usize, usize)>, data: &mut Vec<u8>) -> Measure {
    let (mut row, mut col, mut widest) = (0usize, 0usize, 0usize);
    let (mut min_lead, mut max_end) = (usize::MAX, None::<usize>);
    let (mut lead, mut trail) = (0usize, 0usize);
    let (mut first_row, mut last_row) = (usize::MAX, None::<usize>);
    let mut res = Resolution::Vp;
    // At a line end or an ESC (not at the file's end): the widest row, the fewest leading spaces of a row that is not
    // empty, and the furthest column after a mark.
    fn close_row(col: usize, lead: usize, trail: usize, widest: &mut usize, min_lead: &mut usize, max_end: &mut Option<usize>) {
        *widest = (*widest).max(col);
        if lead < *min_lead && col > 0 {
            *min_lead = lead;
        }
        *max_end = Some(max_end.map_or(col - trail, |e| e.max(col - trail)));
    }
    while let Some(c) = s.next() {
        if c == 0x1b {
            close_row(col, lead, trail, &mut widest, &mut min_lead, &mut max_end);
            // The end tag ESC [ or ESC ] (value 0, the start tag's): the resolution goes up by the picture's size.
            match s.raw() {
                Some(b'[' | b']') => {
                    if widest > 59 || row > 39 {
                        res = Resolution::In20;
                    }
                    if widest > 74 || row > 49 {
                        res = Resolution::In16;
                    }
                }
                Some(_) => s.at -= 1,
                None => {}
            }
            break;
        }
        if c == b'\n' {
            close_row(col, lead, trail, &mut widest, &mut min_lead, &mut max_end);
            if let Some((r0, r1, c0, c1)) = range {
                if (r0..r1).contains(&row) {
                    for _ in col.max(c0)..c1 {
                        data.push(b'{');
                    }
                }
            }
            row += 1;
            col = 0;
            lead = 0;
            trail = 0;
            continue;
        }
        if c == b' ' {
            if lead == col {
                lead += 1;
            }
            trail += 1;
        } else {
            trail = 0;
            first_row = first_row.min(row);
            last_row = Some(last_row.map_or(row, |l| l.max(row)));
        }
        if let Some((r0, r1, c0, c1)) = range {
            if (r0..r1).contains(&row) && (c0..c1).contains(&col) {
                data.push(if c == b' ' { b'{' } else { c.to_ascii_lowercase() });
            }
        }
        col += 1;
    }
    // BrailleCraft's choice: a last row that the file's end or an ESC ends without a line end is padded to the
    // picture's width as the other rows are, so the code's data is whole (the reader this follows leaves it short).
    if let Some((r0, r1, c0, c1)) = range {
        if col > 0 && (r0..r1).contains(&row) {
            for _ in col.max(c0)..c1 {
                data.push(b'{');
            }
        }
    }
    Measure { first_row, last_row: last_row.unwrap_or(0), lead: if min_lead == usize::MAX { 0 } else { min_lead }, end: max_end.unwrap_or(0), res }
}

/// The pictures of a picture file (.brg, .sig, .vim or any text file; FUN_0083aab0, FUN_0083b290): each starts
/// with ESC 1, or with a printable character or space (which is lost: the reader takes it as the start), and ends
/// with ESC [ or ESC ], another ESC or the file's end. Each comes in centred. A file with no picture gives none.
pub fn read_picture_file(bytes: &[u8]) -> Vec<GdPicture> {
    let b = text_mode(bytes);
    let mut s = Stream { b: &b, at: 0 };
    let mut out = Vec::new();
    loop {
        let start = s.at;
        let begins = |s: &mut Stream| match s.next() {
            Some(0x1b) => s.raw() == Some(b'1'),
            Some(c) => c < 0x80 && (c.is_ascii_graphic() || c == b' '),
            None => false,
        };
        if !begins(&mut s) {
            break;
        }
        let m = body(&mut s, None, &mut Vec::new());
        // A picture with no mark in it ends the reading (BrailleCraft's choice: the reader this follows writes a
        // code of negative size).
        if m.first_row == usize::MAX {
            break;
        }
        // One blank column more than the marks reach, on the right, as the reader this follows stores it.
        let (cols, rows) = (m.end + 1 - m.lead.min(m.end + 1), m.last_row + 1 - m.first_row);
        s.at = start;
        begins(&mut s);
        let mut data = Vec::with_capacity(cols * rows);
        body(&mut s, Some((m.first_row, m.last_row + 1, m.lead, m.end + 1)), &mut data);
        data.resize(cols * rows, b'{');
        out.push(GdPicture { res: m.res, align: Align::Centre, cols, rows, data, alt: String::new() });
    }
    out
}

/// What Layout, Picture, Add does with a file of this extension: None reads it as a picture file; Some(message)
/// refuses it (.jpg, .gif and .png with message 2420; .bpx, a picture of another program's format, is not
/// read by BrailleCraft).
pub fn refusal(path: &str) -> Option<String> {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "gif" | "png" => Some(UNSUPPORTED.to_string()),
        "bpx" => Some(format!("BrailleCraft cannot read the file {path}.  A .bpx picture needs the program that made it; save it as a braille graphics file (.brg) instead.")),
        _ => None,
    }
}

pub const UNSUPPORTED: &str = "This file format is not supported.";
pub const REPLACE_QUESTION: &str = "Are you sure you want to delete the selected text and replace it with the picture you've just chosen?";
pub const TITLE: &str = "Select picture file...";
pub const FILTER_NAME: &str = "Braille Graphics Files (*.bpx; *.brg; *.sig; *.vim)";
pub const NO_PICTURES: &str = "No pictures found in file.";
pub const DESCRIBE: &str = "Describe the picture for readers who cannot see it:";

/// Layout, Picture, Align Left, Center and Right (2503 to 2505) on the code `code` at the caret (its text between
/// brackets): the code with its alignment character changed (FUN_0083ad50), None when the caret is not on a
/// [gd~] picture.
pub fn align_command(code: &str, id: i32) -> Option<String> {
    let new = match id {
        2503 => 'l',
        2505 => 'r',
        _ => 'c',
    };
    let c: Vec<char> = code.chars().collect();
    record(&c, 2)?;
    let res = Resolution::ALL.into_iter().find(|r| code[3..].to_ascii_lowercase().starts_with(&format!("{}:", r.name())))?;
    let at = 3 + res.name().len() + 1;
    let mut out: String = c[..at].iter().collect();
    out.push(new);
    out.extend(&c[at + 1..]);
    Some(out)
}

/// Layout, Picture, 2.5, 2.0 and 1.6 mm dot resolution (2507 to 2509) on the code at the caret: its resolution name
/// replaced; the rows and columns stay, so the picture's size changes (FUN_0083af70). 2510 and 2511 do nothing on a
/// [gd~] picture.
pub fn resolution_command(code: &str, id: i32) -> Option<String> {
    let new = *Resolution::ALL.get(usize::try_from(id - 2507).ok()?)?;
    let c: Vec<char> = code.chars().collect();
    record(&c, 2)?;
    let old = Resolution::ALL.into_iter().find(|r| code[3..].to_ascii_lowercase().starts_with(&format!("{}:", r.name())))?;
    Some(format!("gd~{}{}", new.name(), &code[3 + old.name().len()..]))
}

/// The resolutions the embosser model can emboss (FUN_0081f1f0 to FUN_0081f280): 2.5 mm with VPGraphics, 2.0 mm with
/// Index20Graphics or ETMediumResGraphics, 1.6 mm with Index16Graphics or ETHighResGraphics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Caps {
    pub vp: bool,
    pub in20: bool,
    pub in16: bool,
}

impl Caps {
    pub fn of(model: &crate::embossers::Model) -> Caps {
        Caps {
            vp: model.flag("VPGraphics"),
            in20: model.flag("Index20Graphics") || model.flag("ETMediumResGraphics"),
            in16: model.flag("Index16Graphics") || model.flag("ETHighResGraphics"),
        }
    }
}

/// Each picture item 2503 to 2505 and 2507 to 2511 with whether it is enabled and checked, for the code at the
/// caret (FUN_0085da50): on a [gd~] picture the Align items and the resolutions the embosser can emboss, the
/// picture's own checked; elsewhere all of them greyed and unchecked. Add (2501) is always enabled.
pub fn menu_state(code: Option<&str>, caps: Caps) -> Vec<(i32, bool, bool)> {
    let p = code.and_then(GdPicture::parse);
    let mut out = Vec::new();
    for (id, a) in [(2503, Align::Left), (2504, Align::Centre), (2505, Align::Right)] {
        out.push((id, p.is_some(), p.as_ref().is_some_and(|p| p.align == a)));
    }
    for (k, can) in [caps.vp, caps.in20, caps.in16, false, false].into_iter().enumerate() {
        let id = 2507 + k as i32;
        out.push((id, p.is_some() && can, p.as_ref().is_some_and(|p| p.res.item() == id)));
    }
    out
}

/// The text of a screen row for a laid-out line: a picture's first line gives the picture's description; any
/// other line its own text.
pub fn line_access_text(page: &Page, line: usize) -> Option<String> {
    let l = page.lines.get(line)?;
    let (place, p) = l.graphic.as_ref()?;
    let first = line == 0 || page.lines[line - 1].graphic.as_ref().map_or(true, |(q, _)| q != place);
    first.then(|| p.spoken())
}

/// A picture row in a job's line list: a line starting with the code opening character, then the mode (2, 4, 8)
/// and the alignment (0 to 2) each as a character, then the row's characters.
pub fn graphic_line(mode: u8, align: u8, row: &str) -> String {
    format!("{OPEN}{}{}{row}", mode as char, align as char)
}

/// A job line read back: Some((mode, align, row)) for a picture row.
pub fn read_graphic_line(line: &str) -> Option<(u8, u8, &str)> {
    let rest = line.strip_prefix(OPEN)?;
    let mut ch = rest.chars();
    let mode = ch.next()? as u8;
    let align = ch.next()? as u8;
    Some((mode, align, ch.as_str()))
}

/// The lines of a page as a job takes them: each text line through `text`, and a picture as its rows once, on its
/// first line, its other lines left out (FUN_0081a080).
pub fn side_lines(page: &Page, text: impl Fn(&str) -> String) -> Vec<String> {
    let mut out = Vec::new();
    let mut last: Option<usize> = None;
    for l in &page.lines {
        match &l.graphic {
            Some((place, p)) => {
                if last != Some(*place) {
                    for r in 0..p.rows {
                        out.push(graphic_line(p.res.mode(), p.align.number(), &p.row(r)));
                    }
                }
                last = Some(*place);
            }
            None => {
                out.push(text(&l.text));
                last = None;
            }
        }
    }
    out
}

/// A picture shared by the lines it is laid on.
pub type Shared = Arc<GdPicture>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_file_worked_example() {
        let p = read_picture_file(b"\x1b1ab\n c\n\x1b]");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].encode(), "\u{1c}gd~vp:c3x2~ab{{c{\u{1f}");
        // CR LF reads as LF.
        assert_eq!(read_picture_file(b"\x1b1ab\r\n c\r\n\x1b]"), p);
    }

    #[test]
    fn picture_file_size_promotes_the_resolution() {
        let body = |w: usize, h: usize| {
            let mut b = b"\x1b1".to_vec();
            for _ in 0..h {
                b.extend(std::iter::repeat(b'a').take(w));
                b.push(b'\n');
            }
            b
        };
        let mut f = body(61, 40);
        f.extend(b"\x1b]");
        assert_eq!(read_picture_file(&f)[0].res, Resolution::In20);
        // Without the end tag it stays 2.5 mm.
        assert_eq!(read_picture_file(&body(61, 40))[0].res, Resolution::Vp);
        let mut f = body(75, 10);
        f.extend(b"\x1b[");
        assert_eq!(read_picture_file(&f)[0].res, Resolution::In16);
        let mut f = body(59, 39);
        f.extend(b"\x1b[");
        assert_eq!(read_picture_file(&f)[0].res, Resolution::Vp);
    }

    #[test]
    fn picture_file_two_pictures_skips_and_lost_first_character() {
        let p = read_picture_file(b"\x1b1a\n\x1b]\x1b1\x0eignored\x0fb\n\x1b]");
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].data, b"b{");
        // A picture that starts with a printable character loses it.
        let p = read_picture_file(b"xab\ncd\n");
        assert_eq!((p[0].cols, p[0].rows, p[0].data.as_slice()), (3, 2, &b"ab{cd{"[..]));
        assert!(read_picture_file(b"\x01").is_empty());
    }

    #[test]
    fn code_reads_alternatives_and_description() {
        let p = GdPicture::parse("gd~vp:c2x1~ab~IN16:R1x1~c~alt:A house").unwrap();
        assert_eq!((p.res, p.align, p.cols, p.rows, p.data.as_slice()), (Resolution::In16, Align::Right, 1, 1, &b"c"[..]));
        assert_eq!(p.alt, "A house");
        assert!(GdPicture::parse("gd~xx:c1x1~a").is_none());
        assert!(GdPicture::parse("gd~vp:c2x2~ab").is_none());
        assert_eq!(GdPicture::parse("gd~vp:c3x2~ab{{c{").unwrap().spoken(), "Picture with no description, 2 cells by 2 lines, 2.5 mm dots");
        let mut q = GdPicture::parse("gd~vp:c3x2~ab{{c{").unwrap();
        q.alt = "A cat".into();
        assert_eq!(GdPicture::parse(q.encode().trim_matches(['\u{1c}', '\u{1f}'])).unwrap(), q);
    }

    #[test]
    fn sizes_follow_the_formulas() {
        assert_eq!((Resolution::Vp.width_cells(3), Resolution::Vp.height_lines(2)), (2, 2));
        assert_eq!((Resolution::In20.width_cells(10), Resolution::In20.height_lines(10)), (7, 6));
        assert_eq!((Resolution::In16.width_cells(10), Resolution::In16.height_lines(10)), (5, 5));
    }

    #[test]
    fn align_and_resolution_items() {
        assert_eq!(align_command("gd~vp:c3x2~ab{{c{", 2503).unwrap(), "gd~vp:l3x2~ab{{c{");
        assert_eq!(resolution_command("gd~vp:c3x2~ab{{c{", 2509).unwrap(), "gd~in16:c3x2~ab{{c{");
        assert_eq!(resolution_command("gd~in16:c3x2~ab{{c{", 2507).unwrap(), "gd~vp:c3x2~ab{{c{");
        assert!(resolution_command("gd~vp:c3x2~ab{{c{", 2510).is_none());
        assert!(align_command("p", 2503).is_none());
        let caps = Caps { vp: true, in20: false, in16: true };
        let s = menu_state(Some("gd~in16:r3x2~ab{{c{"), caps);
        assert_eq!(s[2], (2505, true, true));
        assert_eq!(s[4], (2508, false, false));
        assert_eq!(s[5], (2509, true, true));
        assert_eq!(s[6], (2510, false, false));
        assert!(menu_state(None, caps).iter().all(|&(_, e, c)| !e && !c));
    }

    #[test]
    fn status_line_gives_the_description() {
        let mut p = GdPicture::parse("gd~vp:c3x2~ab{{c{").unwrap();
        p.alt = "A cat".into();
        assert_eq!(crate::status::char_field(&p.shown(), 0, false), "[gd] Picture: A cat, 2 cells by 2 lines, 2.5 mm dots");
    }

    #[test]
    fn dots_of_cells() {
        assert_eq!(cell_dots(b'a'), 1);
        assert_eq!(cell_dots(b'A'), 1);
        assert_eq!(cell_dots(b'='), 0x3f);
        assert_eq!(cell_dots(b'{'), 0x2a);
        assert_eq!(cell_dots(b' '), 0);
    }
}
