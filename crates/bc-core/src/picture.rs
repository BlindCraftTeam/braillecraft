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

    /// The distance between dots as the menu and the dialogs give it.
    pub fn millimetres(self) -> &'static str {
        ["2.5", "2.0", "1.6"][self as usize]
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

    /// How wide a dot is drawn for a tactile printer, in hundredths of a millimetre: a braille dot's 1.5 mm at 2.5 mm
    /// apart, and as much smaller as the dots stand closer.
    pub fn dot(self) -> u32 {
        self.pitch() * 3 / 5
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

    /// The picture's rows in Unicode braille cells, for a preview that can be seen and read on a braille display.
    pub fn preview(&self) -> String {
        let cell = |&b: &u8| char::from_u32(0x2800 + u32::from(if b == b'{' { 0 } else { cell_dots(b) })).unwrap_or(' ');
        self.data.chunks(self.cols.max(1)).map(|r| r.iter().map(cell).collect::<String>()).collect::<Vec<_>>().join("\n")
    }

    /// What a screen reader and the status line give for the picture: its description, then its size.
    pub fn spoken(&self) -> String {
        let size = format!("{} cells by {} lines, {} mm dots", self.width_cells(), self.height_lines(), self.res.millimetres());
        if self.alt.trim().is_empty() {
            format!("Picture with no description, {size}")
        } else {
            format!("Picture: {}, {size}", self.alt.trim())
        }
    }
}

impl GdPicture {
    /// The picture as an SVG drawing for a tactile printer (BrailleCraft's own addition, plan line D24): in its size on
    /// paper, one filled circle for each raised dot, its description the drawing's title.
    pub fn svg(&self) -> String {
        let pitch = self.res.pitch() as usize;
        let mm = |hundredths: usize| format!("{}.{:02}", hundredths / 100, hundredths % 100);
        let (width, height) = (mm(self.cols * 2 * pitch), mm(self.rows * 3 * pitch));
        let mut title = String::new();
        crate::word::escape(if self.alt.trim().is_empty() { "Tactile picture" } else { self.alt.trim() }, &mut title);
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}mm\" height=\"{height}mm\" viewBox=\"0 0 {width} {height}\" role=\"img\">\n<title>{title}</title>\n<g fill=\"#000\">\n"
        );
        let radius = mm(self.res.dot() as usize / 2);
        for (place, &cell) in self.data.iter().take(self.cols * self.rows).enumerate() {
            let bits = if cell == b'{' { 0 } else { cell_dots(cell) };
            for k in (0..6).filter(|k| bits & (1 << k) != 0) {
                let (x, y) = (place % self.cols * 2 + k / 3, place / self.cols * 3 + k % 3);
                out.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"{radius}\"/>\n", mm(x * pitch + pitch / 2), mm(y * pitch + pitch / 2)));
            }
        }
        out + "</g>\n</svg>\n"
    }
}

/// The SVG drawings of the pictures of dots in a document, in their order.
pub fn svgs(shown: &Shown) -> Vec<String> {
    shown.code_names().iter().filter_map(|c| GdPicture::parse(c)).map(|p| p.svg()).collect()
}

/// What Save As says when a document has nothing to save as SVG.
pub const NO_TACTILE: &str = crate::mark!("The document has no tactile pictures to save.");

/// The name of file `n` (from 1) of `of` that one Save As writes: the name itself for one file, else with its number,
/// each as long as the last ("map-01").
pub fn numbered(stem: &str, n: usize, of: usize) -> String {
    if of <= 1 { stem.to_string() } else { format!("{stem}-{n:0w$}", w = of.to_string().len()) }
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

/// Whether the bytes are an ordinary image, which Layout, Picture, Add makes a picture of (`Drawing`, plan line D18).
pub fn is_image(bytes: &[u8]) -> bool {
    crate::filekind::is_picture(bytes) || is_svg(bytes)
}

/// Whether the bytes are an SVG drawing: XML whose root element is svg.
pub fn is_svg(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
    let mut rest = head.trim_start_matches('\u{feff}').trim_start();
    // The XML declaration, comments and the document type before the root element.
    loop {
        let end = match rest {
            r if r.starts_with("<?") => "?>",
            r if r.starts_with("<!--") => "-->",
            r if r.starts_with("<!") => if r.find('[') < r.find('>') && r.contains('[') { "]>" } else { ">" },
            _ => break,
        };
        let Some(at) = rest.find(end) else { return false };
        rest = rest[at + end.len()..].trim_start();
    }
    let name = rest.strip_prefix('<').unwrap_or("").split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
    name.rsplit(':').next() == Some("svg")
}

/// Whether an SVG drawing holds words, which its picture leaves out.
pub fn svg_has_words(bytes: &[u8]) -> bool {
    is_svg(bytes) && bytes.windows(5).any(|w| w == b"<text" || w == b":text")
}

/// The most cells of one row a job sends (`GdPicture::row`).
const MOST_COLS: usize = 119;

/// An ordinary image reduced to the dots of a picture (plan line D18, re/spec/D18-pictures-from-images.md): how dark
/// the part of the image under each dot is, 0 to 100.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawing {
    res: Resolution,
    cols: usize,
    rows: usize,
    dark: Vec<u8>,
}

impl Drawing {
    /// The image of `width` by `height` pixels (`grey`, 0 black to 255 white, row by row) at the largest size that
    /// keeps its shape within `cells` braille cells and `lines` braille lines.
    pub fn new(grey: &[u8], width: usize, height: usize, res: Resolution, cells: usize, lines: usize) -> Option<Drawing> {
        if width == 0 || height == 0 || grey.len() < width.checked_mul(height)? {
            return None;
        }
        let most = |fits: &dyn Fn(usize) -> bool, limit: usize| (1..=limit).take_while(|&n| fits(n)).last().unwrap_or(1);
        let most_cols = most(&|n| res.width_cells(n) <= cells, MOST_COLS);
        let most_rows = most(&|n| res.height_lines(n) <= lines, 1000);
        let (w, h) = (width as f64, height as f64);
        // Dots to the pixel, the dots of a row and of a column being the same distance apart.
        let scale = (2.0 * most_cols as f64 / w).min(3.0 * most_rows as f64 / h);
        let cols = ((w * scale / 2.0 - 1e-6).ceil() as usize).clamp(1, most_cols);
        let rows = ((h * scale / 3.0 - 1e-6).ceil() as usize).clamp(1, most_rows);
        let mut dark = Vec::with_capacity(cols * rows * 6);
        // The pixels under dot `n`: those from its left edge to the next dot's, one at least.
        let span = |n: usize, size: usize| {
            let from = (n as f64 / scale) as usize;
            let to = (((n + 1) as f64 / scale) as usize).max(from + 1);
            (from.min(size), to.min(size))
        };
        for y in 0..rows * 3 {
            let (top, bottom) = span(y, height);
            for x in 0..cols * 2 {
                let (left, right) = span(x, width);
                let count = (bottom - top) * (right - left);
                let light: usize = (top..bottom).map(|r| grey[r * width + left..r * width + right].iter().map(|&v| v as usize).sum::<usize>()).sum();
                // Past the image's edge there is nothing: white.
                dark.push(if count == 0 { 0 } else { 100 - ((light * 100 + count * 127) / (count * 255)).min(100) as u8 });
            }
        }
        Some(Drawing { res, cols, rows, dark })
    }

    /// The threshold and whether light and dark change places, to start with: Otsu's threshold, which parts the
    /// dots into the two groups furthest apart; reversed when it would raise more than half of them.
    pub fn suggested(&self) -> (u8, bool) {
        let t = self.threshold(false);
        if self.raised(t, false) * 2 > self.dark.len() { (self.threshold(true), true) } else { (t, false) }
    }

    /// Otsu's threshold, with light and dark changing places when `reverse`.
    pub fn threshold(&self, reverse: bool) -> u8 {
        let mut count = [0f64; 101];
        for &d in &self.dark {
            count[usize::from(if reverse { 100 - d } else { d })] += 1.0;
        }
        let all: f64 = count.iter().sum();
        let sum: f64 = count.iter().enumerate().map(|(d, n)| d as f64 * n).sum();
        let (mut below, mut sum_below, mut best, mut at) = (0.0, 0.0, 0.0, 50);
        for t in 1..=100usize {
            below += count[t - 1];
            sum_below += (t - 1) as f64 * count[t - 1];
            let above = all - below;
            if below == 0.0 || above == 0.0 {
                continue;
            }
            let apart = sum_below / below - (sum - sum_below) / above;
            let between = below * above * apart * apart;
            if between > best * (1.0 + 1e-9) {
                (best, at) = (between, t);
            }
        }
        at as u8
    }

    fn is_raised(&self, dot: usize, threshold: u8, reverse: bool) -> bool {
        let d = self.dark[dot];
        (if reverse { 100 - d } else { d }) >= threshold.max(1)
    }

    pub fn has_dots(&self, threshold: u8, reverse: bool) -> bool {
        (0..self.dark.len()).any(|k| self.is_raised(k, threshold, reverse))
    }

    fn raised(&self, threshold: u8, reverse: bool) -> usize {
        (0..self.dark.len()).filter(|&k| self.is_raised(k, threshold, reverse)).count()
    }

    /// The picture with the dots raised that are at least `threshold` percent dark (light, when `reverse`).
    pub fn picture(&self, threshold: u8, reverse: bool) -> GdPicture {
        let mut data = Vec::with_capacity(self.cols * self.rows);
        for row in 0..self.rows {
            for col in 0..self.cols {
                let at = |k: usize| (row * 3 + k % 3) * self.cols * 2 + col * 2 + k / 3;
                let bits = (0..6).filter(|&k| self.is_raised(at(k), threshold, reverse)).fold(0, |b, k| b | 1usize << k);
                data.push(if bits == 0 { b'{' } else { crate::emboss::NA_CELLS[bits].to_ascii_lowercase() });
            }
        }
        GdPicture { res: self.res, align: Align::Centre, cols: self.cols, rows: self.rows, data, alt: String::new() }
    }

    /// The size on the braille page and how much of the picture is raised, for the dialog.
    pub fn summary(&self, threshold: u8, reverse: bool) -> String {
        let (cells, lines) = (self.res.width_cells(self.cols), self.res.height_lines(self.rows));
        let raised = self.raised(threshold, reverse);
        if raised == 0 {
            return crate::tr!("{cells} cells by {lines} lines, no dots raised", cells, lines);
        }
        crate::tr!("{cells} cells by {lines} lines, {}% of the dots raised", (raised * 100 / self.dark.len()).max(1), cells, lines)
    }
}

/// What Layout, Picture, Add does with a file of this extension that is no ordinary image: None reads it as a picture
/// file; Some(message) refuses it (.jpg, .gif, .png and the other images' extensions with message 2420; .bpx, a
/// picture of another program's format, is not read by BrailleCraft).
pub fn refusal(path: &str) -> Option<String> {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "gif" | "png" | "svg" | "bmp" | "tif" | "tiff" => Some(UNSUPPORTED.to_string()),
        "bpx" => Some(crate::tr!("BrailleCraft cannot read the file {path}.  A .bpx picture needs the program that made it; save it as a braille graphics file (.brg) instead.", path)),
        _ => None,
    }
}

pub const UNSUPPORTED: &str = crate::mark!("This file format is not supported.");
pub const REPLACE_QUESTION: &str = crate::mark!("Are you sure you want to delete the selected text and replace it with the picture you've just chosen?");
pub const TITLE: &str = crate::mark!("Select picture file...");
pub const FILTER_NAME: &str = crate::mark!("Braille Graphics Files (*.bpx; *.brg; *.sig; *.vim)");
/// The file dialog's type for ordinary images (plan line D18), and the words of the dialog that makes a picture of one.
pub const IMAGE_FILTER_NAME: &str = crate::mark!("Images (*.png; *.jpg; *.jpeg; *.svg; *.gif; *.bmp; *.tif; *.tiff)");
pub const IMAGE_FILTER: &str = "*.png;*.jpg;*.jpeg;*.svg;*.gif;*.bmp;*.tif;*.tiff";
pub const WORDS_LEFT_OUT: &str = crate::mark!("The words in this drawing are left out. Add them to the document as braille.");
pub const NO_DOTS: &str = crate::mark!("No dots are raised.  Change the percent, or raise the light parts instead.");
pub const NO_PICTURES: &str = crate::mark!("No pictures found in file.");
pub const DESCRIBE: &str = crate::mark!("Describe the picture for readers who cannot see it:");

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

    /// The resolutions to offer for a picture made from an image: those the embosser has, or all when it has none.
    pub fn usable(self) -> Vec<Resolution> {
        let able = [self.vp, self.in20, self.in16];
        Resolution::ALL.into_iter().filter(|&r| able[r as usize] || !able.contains(&true)).collect()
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
                    out.extend(p.job_rows());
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

/// A picture a code lays out: a [gd~] tactile picture, or [lg~TEXT] letter graphics (rows of text the embosser
/// draws as large print letters, pgifmt case 0xa3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    Dots(GdPicture),
    Letters(Vec<String>),
}

/// A picture shared by the lines it is laid on.
pub type Shared = Arc<Picture>;

impl Picture {
    /// The picture of a code's text (between its brackets): [gd~...] or [lg~TEXT].
    pub fn parse(code: &str) -> Option<Picture> {
        GdPicture::parse(code).map(Picture::Dots).or_else(|| letter_rows(code).map(Picture::Letters))
    }

    /// The lines it takes: a [gd~] picture its height (spec 39 section 5), letter graphics two a row (FUN_00db9b10).
    pub fn height_lines(&self) -> usize {
        match self {
            Picture::Dots(p) => p.height_lines(),
            Picture::Letters(rows) => rows.len() * 2,
        }
    }

    /// What a screen reader and the status line give for it.
    pub fn spoken(&self) -> String {
        match self {
            Picture::Dots(p) => p.spoken(),
            Picture::Letters(rows) => format!("Letter graphics: {}", rows.join(" ")),
        }
    }

    /// The rows a job sends for it (FUN_0081af20): a [gd~] picture's rows in its mode and alignment, letter graphics
    /// rows in mode 0x10, aligned left.
    pub fn job_rows(&self) -> Vec<String> {
        match self {
            Picture::Dots(p) => (0..p.rows).map(|r| graphic_line(p.res.mode(), p.align.number(), &p.row(r))).collect(),
            Picture::Letters(rows) => rows.iter().map(|r| graphic_line(LETTERS_MODE, 0, r)).collect(),
        }
    }
}

/// The mode letter graphics rows are sent in (FUN_0081af20 L942424).
pub const LETTERS_MODE: u8 = 0x10;

/// The rows of a letter graphics code `lg~TEXT` (FUN_00db95b0, FUN_00db9b30, FUN_00db9ba0, FUN_00db9cb0; the text
/// as the inserter wrote it, a space as '~'): rows of at most 20 characters, '~' read as a space. A row that would be
/// longer breaks at the last '~' or '-' read: at a '~' the row keeps the characters before the one before it, at a
/// '-' the characters before it, and the next row starts after it (as the original reads it). None when the code
/// is not one.
pub fn letter_rows(code: &str) -> Option<Vec<String>> {
    let c: Vec<char> = code.strip_prefix("lg~")?.chars().collect();
    let mut rows = Vec::new();
    let mut at = 0;
    loop {
        // FUN_00db9ba0: the row's length and where the next row starts.
        let (mut n, mut brk, mut more) = (0usize, None::<(usize, usize)>, false);
        let mut p = at;
        loop {
            if n > 19 {
                more = true;
                if let Some((len, next)) = brk {
                    n = len;
                    p = next;
                }
                break;
            }
            let Some(&ch) = c.get(p) else { break };
            p += 1;
            if ch == '\u{1c}' || ch == '\u{1f}' {
                p -= 1;
                break;
            }
            if n >= 1 && ch == '~' {
                brk = Some((n - 1, p));
            } else if n >= 1 && ch == '-' {
                brk = Some((n, p));
            }
            n += 1;
        }
        if n == 0 {
            break;
        }
        rows.push(c[at..(at + n).min(c.len())].iter().map(|&ch| if ch == '~' { ' ' } else { ch }).collect());
        at = p;
        if !more {
            break;
        }
    }
    Some(rows)
}

/// A [gd~] picture as the formatted view and print draw it (FUN_0083bdd0, FUN_0083b8d0, FUN_0083b3b0), for a line
/// height of `h` and a text width of `avail`, in device units: the picture `width` by `height` (h times its lines,
/// its dots square), its left edge `x` from the text's left edge (left, centred or right), and each set dot's
/// ellipse box (left, top, right, bottom) from the picture's top left. The original draws them hollow: its brush is
/// style 1, LOGBRUSH BS_NULL (INFERENCE: the outline in the text colour, one unit wide).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DotLayout {
    pub x: i32,
    pub width: i32,
    pub height: i32,
    pub boxes: Vec<(i32, i32, i32, i32)>,
}

pub fn dot_layout(p: &GdPicture, h: i32, avail: i32) -> DotLayout {
    let (cols, rows) = (p.cols as i32, p.rows as i32);
    if cols == 0 || rows == 0 || h <= 0 {
        return DotLayout::default();
    }
    let d = [(h * 75 + 99) / 100, (h * 60 + 99) / 100, (h * 48 + 99) / 100][p.res as usize];
    let pitch = (d * 2 + 3) / 6;
    let height = h * p.height_lines() as i32;
    let width = cols * 2 * height / (rows * 3);
    let dot = ((pitch * 90 + 50) / 100).max(1);
    let (xstep, ystep) = (width * 100 / (cols * 2), height * 100 / (rows * 3));
    // The margins either side, moved one unit at a time until they and the dot make the pitch.
    let fit = || {
        let (mut a, mut b) = ((pitch * 5 + 50) / 100, (pitch * 5 + 50) / 100);
        while pitch < a + b + dot {
            if a == b { b -= 1 } else { a -= 1 }
        }
        while a + b + dot < pitch {
            if a == b { a += 1 } else { b += 1 }
        }
        (a, b)
    };
    let ((ml, mr), (mt, mb)) = (fit(), fit());
    let mut boxes = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let ch = p.data.get((r * cols + c) as usize).copied().unwrap_or(b' ');
            let bits = if ch == b'{' { 0 } else { cell_dots(ch) };
            for k in 0..6 {
                if bits & (1 << k) != 0 {
                    let (xi, yi) = (c * 2 + k / 3, r * 3 + k % 3);
                    let (l, t) = (xi * xstep / 100 + ml, yi * ystep / 100 + mt);
                    boxes.push((l, t, l - ml + dot - mr, t - mt + dot - mb));
                }
            }
        }
    }
    let x = match p.align {
        Align::Left => 0,
        Align::Centre => (avail - width) / 2,
        Align::Right => avail - width,
    };
    DotLayout { x, width, height, boxes }
}

/// What the drawn editing window is given for screen row `line` of `page` (its row function, `which` 3): "" for a
/// line without a picture; for a [gd~] picture's line "G k res align cols rows lines CELLS", k the line's place in
/// the picture, CELLS each cell's dots as the character '0' + its dot bits ('{' none); for letter graphics
/// "L k" and the rows, each after a tab. The window draws a picture from its first line shown.
pub fn editor_row(page: &Page, line: usize) -> String {
    let Some(Some((place, p))) = page.lines.get(line).map(|l| l.graphic.as_ref()) else { return String::new() };
    let k = page.lines[..line].iter().rev().take_while(|l| l.graphic.as_ref().is_some_and(|(q, _)| q == place)).count();
    match p.as_ref() {
        Picture::Dots(p) => {
            let cells: String = p.data.iter().map(|&b| char::from(b'0' + if b == b'{' { 0 } else { cell_dots(b) })).collect();
            format!("G {k} {} {} {} {} {} {cells}", p.res as u8, p.align.number(), p.cols, p.rows, p.height_lines())
        }
        Picture::Letters(rows) => rows.iter().fold(format!("L {k}"), |s, r| s + "\t" + r),
    }
}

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

    /// Each raised dot is a circle at its place, in the picture's size on paper.
    #[test]
    fn an_svg_of_the_dots() {
        // "c" is dots 1 and 4, "a" dot 1 below it.
        let svg = GdPicture::parse("gd~in20:c1x2~ca~alt:Map <1>").unwrap().svg();
        assert!(svg.contains("width=\"4.00mm\" height=\"12.00mm\" viewBox=\"0 0 4.00 12.00\"") && svg.contains("<title>Map &lt;1&gt;</title>"), "{svg}");
        let circles: Vec<&str> = svg.lines().filter(|l| l.starts_with("<circle")).collect();
        assert_eq!(circles, ["<circle cx=\"1.00\" cy=\"1.00\" r=\"0.60\"/>", "<circle cx=\"3.00\" cy=\"1.00\" r=\"0.60\"/>", "<circle cx=\"1.00\" cy=\"7.00\" r=\"0.60\"/>"]);
        assert_eq!(svgs(&Shown::marked("One [gd~vp:l1x1~a] two [p][gd~vp:l1x1~b]")).len(), 2);
        assert_eq!((numbered("map", 1, 1), numbered("map", 3, 12)), ("map".to_string(), "map-03".to_string()));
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
    fn letter_graphics_rows() {
        assert_eq!(letter_rows("lg~BIG~CAT").unwrap(), ["BIG CAT"]);
        // Past 20 characters a row breaks at the last '~' read, keeping what is before the character before it.
        assert_eq!(letter_rows("lg~ABCDEFGHIJ~KLMNOPQRSTUVWXY").unwrap(), ["ABCDEFGHI", "KLMNOPQRSTUVWXY"]);
        // At a '-', the characters before it; with no break, 20 characters.
        assert_eq!(letter_rows("lg~ABCDE-FGHIJKLMNOPQRSTU").unwrap(), ["ABCDE", "FGHIJKLMNOPQRSTU"]);
        assert_eq!(letter_rows("lg~ABCDEFGHIJKLMNOPQRSTUVW").unwrap(), ["ABCDEFGHIJKLMNOPQRST", "UVW"]);
        assert!(letter_rows("gd~vp:c1x1~a").is_none());
        let p = Picture::parse("lg~BIG~CAT").unwrap();
        assert_eq!((p.height_lines(), p.spoken().as_str()), (2, "Letter graphics: BIG CAT"));
    }

    #[test]
    fn dot_layout_follows_the_painter() {
        let p = GdPicture::parse("gd~vp:c1x1~b").unwrap();
        let d = dot_layout(&p, 20, 100);
        assert_eq!((d.x, d.width, d.height), (43, 13, 20));
        assert_eq!(d.boxes, [(0, 0, 5, 5), (0, 6, 5, 11)]);
        // '{' is a blank cell on screen.
        assert!(dot_layout(&GdPicture::parse("gd~vp:l1x1~{").unwrap(), 20, 100).boxes.is_empty());
        assert_eq!(dot_layout(&GdPicture::parse("gd~vp:r1x1~b").unwrap(), 20, 100).x, 87);
    }

    #[test]
    fn editor_rows_carry_the_picture() {
        let shared = Arc::new(Picture::parse("gd~vp:c3x2~ab{{c{").unwrap());
        let mut page = Page::default();
        page.lines.push(crate::format::Line::default());
        for _ in 0..2 {
            page.lines.push(crate::format::Line { graphic: Some((5, shared.clone())), ..Default::default() });
        }
        assert_eq!(editor_row(&page, 0), "");
        assert_eq!(editor_row(&page, 2), "G 1 0 1 3 2 2 130090");
        let mut lg = Page::default();
        lg.lines.push(crate::format::Line { graphic: Some((0, Arc::new(Picture::parse("lg~A~B").unwrap()))), ..Default::default() });
        assert_eq!(editor_row(&lg, 0), "L 0\tA B");
    }

    #[test]
    fn dots_of_cells() {
        assert_eq!(cell_dots(b'a'), 1);
        assert_eq!(cell_dots(b'A'), 1);
        assert_eq!(cell_dots(b'='), 0x3f);
        assert_eq!(cell_dots(b'{'), 0x2a);
        assert_eq!(cell_dots(b' '), 0);
    }

    /// A white image of `w` by `h` with the pixels `ink` says black.
    fn image(w: usize, h: usize, ink: impl Fn(usize, usize) -> bool) -> Vec<u8> {
        (0..w * h).map(|k| if ink(k % w, k / w) { 0 } else { 255 }).collect()
    }

    #[test]
    fn an_image_becomes_dots() {
        // One pixel to a dot: the left column of dots, and the top row.
        let grey = image(80, 60, |x, y| x == 0 || y == 0);
        let d = Drawing::new(&grey, 80, 60, Resolution::In20, 26, 25).unwrap();
        assert_eq!((d.cols, d.rows), (40, 20));
        let (t, reverse) = d.suggested();
        let p = d.picture(t, reverse);
        assert!(!reverse && p.width_cells() == 26 && p.height_lines() == 12);
        assert_eq!(&p.data[..3], b"pcc");
        assert_eq!(&p.data[40..42], b"l{");
        assert_eq!(d.picture(t, true).data[41], b'=');
        // It reads back as the picture it is.
        assert_eq!(GdPicture::parse(p.encode().trim_matches([OPEN, CLOSE])), Some(p.clone()));
        assert!(p.preview().starts_with("\u{280f}\u{2809}\u{2809}"));
        assert_eq!(d.summary(t, false), "26 cells by 12 lines, 2% of the dots raised");
        assert_eq!(d.summary(100, true).split(", ").last(), Some("97% of the dots raised"));
    }

    #[test]
    fn a_large_image_keeps_its_shape_its_thin_lines_and_the_page() {
        // A frame and a diagonal, two pixels thin, in an image of 1500 by 1000.
        let grey = image(1500, 1000, |x, y| x < 2 || y < 2 || x > 1497 || y > 997 || (x * 2).abs_diff(y * 3) < 4);
        for (res, cells, lines) in [(Resolution::Vp, 40, 25), (Resolution::In20, 32, 25), (Resolution::In16, 40, 27), (Resolution::Vp, 40, 5)] {
            let d = Drawing::new(&grey, 1500, 1000, res, cells, lines).unwrap();
            let (t, reverse) = d.suggested();
            let p = d.picture(t, reverse);
            assert!(!reverse && p.width_cells() <= cells && p.height_lines() <= lines, "{res:?} {}", d.summary(t, reverse));
            assert!(((p.cols * 2) as f64 / (p.rows * 3) as f64 - 1.5).abs() < 0.12, "{} by {}", p.cols, p.rows);
            // The frame's top and left, and the diagonal in every row of cells, are there.
            assert!(p.data[..p.cols].iter().all(|&b| b != b'{') && (0..p.rows).all(|r| p.data[r * p.cols] != b'{'), "{}", p.preview());
            assert!((1..p.rows - 1).all(|r| p.data[r * p.cols + 1..(r + 1) * p.cols - 1].iter().any(|&b| b != b'{')), "{}", p.preview());
        }
    }

    #[test]
    fn a_dark_image_is_reversed_and_an_empty_one_has_no_dots() {
        let light_on_dark = image(100, 60, |x, y| x.abs_diff(50) > 5 || y < 10);
        let d = Drawing::new(&light_on_dark, 100, 60, Resolution::Vp, 30, 25).unwrap();
        assert!(d.suggested().1);
        let blank = Drawing::new(&[255; 100], 10, 10, Resolution::Vp, 30, 25).unwrap();
        let (t, reverse) = blank.suggested();
        assert!(!reverse && blank.summary(t, reverse).ends_with("no dots raised"));
        assert_eq!(Drawing::new(&[], 0, 0, Resolution::Vp, 30, 25), None);
        assert_eq!(Drawing::new(&[0; 5], 10, 10, Resolution::Vp, 30, 25), None);
        // One pixel, and a page of no size.
        assert!(Drawing::new(&[0], 1, 1, Resolution::Vp, 0, 0).is_some());
    }

    #[test]
    fn images_by_their_content() {
        assert!(is_svg(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"));
        assert!(is_svg(b"\xef\xbb\xbf<?xml version=\"1.0\"?>\n<!-- a <b> -->\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"svg11.dtd\">\n<svg:svg>"));
        assert!(is_svg(b"<!DOCTYPE svg [<!ENTITY a \"b\">]><svg>"));
        assert!(!is_svg(b"<html><svg></svg></html>") && !is_svg(b"\x1b1 a svg") && !is_svg(b"<?xml"));
        assert!(svg_has_words(b"<svg><text>a</text></svg>") && !svg_has_words(b"<svg><path/></svg>"));
        assert!(is_image(b"\x89PNG\r\n\x1a\n") && !is_image(b"\x1b1 a"));
    }
}
