//! Embossers that print ink themselves, and the jobs of the three drivers that send whole pages of their own form:
//! Gemini, BMP-320 and Dot & Print (audit final-print-emboss, findings 4 and 7).
//!
//! The print of a braille line is its runs, each at the cell it starts at (bc_core::ink). An Index model with
//! Interline (ATC Braille & Print) takes each line's print as one text after the line; the page drivers put the print
//! in rows of their own; a Tiger has it drawn above the braille (emboss::tiger_pages and the program's own drawing).

use crate::emboss::{JobPieces, LineEnd, Options, Sides};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{LocationRef, Size};
use skrifa::MetadataProvider;

/// The print of a job whose interline print is on: for each side, for each of its lines, the runs of print with the
/// cell each starts at.
#[derive(Debug, Clone, Default)]
pub struct Ink {
    pub sides: Vec<Vec<Vec<(usize, String)>>>,
    /// For a Super Gemini, which takes the print as a picture: each line's rows ready to send (draw_line).
    pub drawn: Vec<Vec<Vec<u8>>>,
}

impl Ink {
    fn runs(&self, side: usize, line: usize) -> &[(usize, String)] {
        self.sides.get(side).and_then(|s| s.get(line)).map_or(&[], |l| l.as_slice())
    }

    /// The Index's ink text for a line (FUN_1003f1a0): ESC C0, the length low byte first, the text with each run
    /// at its cell, at most 200 characters; nothing for a line with no print.
    pub(crate) fn index_line(&self, side: usize, line: usize) -> Vec<u8> {
        let mut text = String::new();
        let mut len = 0;
        for (at, run) in self.runs(side, line) {
            while len < *at {
                text.push(' ');
                len += 1;
            }
            text.push_str(run);
            len += run.chars().count();
        }
        if text.is_empty() {
            return Vec::new();
        }
        let mut bytes = bytes_in("WINDOWS-1252", &text);
        bytes.truncate(200);
        let mut out = vec![0x1b, 0xc0, bytes.len() as u8, (bytes.len() >> 8) as u8];
        out.extend(bytes);
        out
    }
}

/// `text` in a code page, `*` for a character it does not have (FUN_103066f0).
fn bytes_in(page: &str, text: &str) -> Vec<u8> {
    text.chars().map(|c| crate::codepages::encode_char(page, c).filter(|b| b.len() == 1).map_or(b'*', |b| b[0])).collect()
}

/// The print as Latin 1, `*` for any other character (FUN_10306d00).
fn latin1(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'*')).collect()
}

/// A driver with a page form of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Own {
    /// Emb_Gemini_EmbosserDriver: the model's SubModel (0 Gemini, 1 Super Gemini, 2 Gemini Super2) and Customize, the
    /// form's width and length (tenths of an inch) and its most cells, and whether the model takes interline print
    /// and turns its sheets by hand.
    Gemini { sub_model: u32, customize: u32, width: u32, length: u32, form_cells: u32, interline: bool, manual: bool },
    /// Emb_BMP_EmbosserDriver, with the form's length; `blank_backs` on an embosser set for interpoint in a one-sided
    /// job.
    Bmp { length: u32, blank_backs: bool },
    /// Emb_DotnPrint_EmbosserDriver, with the form's length.
    DotPrint { length: u32 },
}

/// One side ready for its driver: the braille rows, each with the place of its line in the side.
struct Page {
    rows: Vec<(usize, Vec<u8>)>,
    side: Option<usize>,
}

impl Own {
    /// The most rows and cells the driver keeps of a page.
    fn grid(&self) -> (usize, usize) {
        match self {
            Own::Gemini { .. } => (30, 32),
            Own::Bmp { .. } => (22, 32),
            Own::DotPrint { .. } => (20, 40),
        }
    }

    /// A Super Gemini: its print goes as a picture.
    fn draws(&self) -> bool {
        matches!(self, Own::Gemini { sub_model, interline: true, .. } if *sub_model > 0)
    }

    /// The strips of 24 dots a line's print picture has, for a driver that takes one.
    pub fn strips(&self) -> Option<usize> {
        match self {
            Own::Gemini { customize, .. } if self.draws() => Some(if *customize == 2 { 1 } else { 2 }),
            _ => None,
        }
    }

    /// The start of a job; `custom` is the setup's own start codes.
    fn start(&self, o: &Options, which: Sides, custom: &[u8]) -> Vec<u8> {
        let ink = o.ink.is_some();
        match self {
            Own::Gemini { sub_model, customize, width, length, form_cells, manual, .. } => {
                // FUN_1003c8b0.
                let printer = *sub_model == 0 && (ink || o.interpoint);
                let double = self.draws() && *customize != 2;
                let mode = match (o.interpoint && !manual, which == Sides::Backs, ink) {
                    (true, ..) => 4,
                    (_, false, false) => 0,
                    (_, false, true) => 2,
                    (_, true, false) => 1,
                    (_, true, true) => 6,
                };
                let cells = if *sub_model == 2 { o.binding + o.cells } else { *form_cells };
                let spacing = if *customize == 0 { 2 } else { customize.wrapping_sub(2) as u8 };
                let count = 24 + custom.len() + if double { 3 } else { 0 };
                let mut out = vec![1, count as u8, if printer { 0x13 } else { 0 }];
                for (letter, value) in [(b'C', cells as u8), (b'H', *width as u8), (b'V', *length as u8), (b'I', spacing), (b'B', 2), (b'M', mode)] {
                    out.extend([0x1b, 0x1b, letter, value]);
                }
                if double {
                    out.extend(b"\x1b\x1bD");
                }
                out.extend(custom);
                if printer {
                    out.extend(b"\x1b@\x1c.\x1bt\x01\x1bP\x1bl\x0f\x1bQ");
                    out.push(width.wrapping_sub(10) as u8);
                    out.extend(b"\x1cS\x00\r");
                }
                out
            }
            Own::Bmp { length, .. } => {
                // FUN_10019840.
                let mut out = Vec::new();
                if ink {
                    let long = *length == 110;
                    out.extend(b"\x1b\x1bU\x1b\x1bL");
                    out.push(if long { b'1' } else { b'0' });
                    out.extend(b"\x1b\x1bL2\x1b\x1bP");
                    out.push(if long { b'5' } else { b'3' });
                }
                out.extend(custom);
                out
            }
            Own::DotPrint { length } => {
                // FUN_1001a620.
                let mut out = b"\x1bb".to_vec();
                out.push(if *length == 120 { b'3' } else { b'1' });
                out.extend(b"\x1bc0\x1bd0\x1ba");
                out.push(if ink { b'4' } else { b'2' });
                out.extend(custom);
                out
            }
        }
    }

    /// The end of a job, after the setup's own end codes. INFERENCE: that a Gemini's 03 comes after those.
    fn end(&self) -> &'static [u8] {
        match self {
            Own::Gemini { .. } => b"\x03",
            Own::Bmp { .. } => b"",
            Own::DotPrint { .. } => b"\x1b1",
        }
    }

    /// One side; `number` counts the sides of the job from 1.
    fn page(&self, o: &Options, page: &Page, number: usize) -> Vec<u8> {
        let none = Ink::default();
        let ink = o.ink.as_ref();
        let runs = |line: usize| page.side.map_or(&[][..], |s| ink.unwrap_or(&none).runs(s, line));
        let top = o.top_margin.saturating_sub(o.device_top) as usize;
        let mut out = Vec::new();
        let line_end = |out: &mut Vec<u8>| {
            out.extend_from_slice(match o.line_end {
                LineEnd::CrLf => b"\r\n",
                LineEnd::Cr => b"\r",
                LineEnd::Lf => b"\n",
                LineEnd::Puma => b"\x81",
            });
        };
        match self {
            Own::Gemini { width, .. } => {
                // FUN_1003be80, the page feed from FUN_1003b890.
                if number > 1 {
                    out.push(0x0c);
                }
                if ink.is_some() {
                    let strips = self.strips().unwrap_or(1);
                    out.extend([2, 0, ((page.rows.len() + top) * strips) as u8]);
                    for _ in 0..top * strips {
                        out.extend(b"\x02\x00\r\n");
                    }
                    let left = if o.interpoint { 0 } else { o.binding.saturating_sub(o.device_left) as usize };
                    for (line, _) in &page.rows {
                        if self.draws() {
                            let drawn = page.side.and_then(|s| ink?.drawn.get(s)?.get(*line)).cloned();
                            out.extend(drawn.unwrap_or_else(|| b"\x02\x00\r\n".repeat(strips)));
                            continue;
                        }
                        let text = gemini_text(runs(*line), left, width.saturating_sub(25) as usize);
                        out.extend(((text.len() + 2) as u16).to_le_bytes());
                        out.extend(text);
                        out.extend(b"\r\n");
                    }
                }
                out.extend([2, 1, (page.rows.len() + top) as u8]);
                for _ in 0..top {
                    out.extend(b"\x02\r\n");
                }
                for (_, row) in &page.rows {
                    out.push((row.len() + 2) as u8);
                    out.extend(row);
                    out.extend(b"\r\n");
                }
            }
            Own::Bmp { blank_backs, .. } => {
                // FUN_1001a080.
                for _ in 0..top {
                    line_end(&mut out);
                }
                if ink.is_some() {
                    out.push(2);
                    if number == 1 {
                        out.extend(b"\x1c.\x1b \x07\x1bl\x05\x1bQ5\x1b \x00\x1cS\x04\x09\x1c&\x1c.");
                    }
                }
                if number > 1 {
                    out.extend(if *blank_backs { &b"\x0c\x0c"[..] } else { b"\x0c" });
                }
                let rows = self.grid().0;
                if ink.is_some() {
                    let mut feeds = 0;
                    for n in 0..rows {
                        let text = page.rows.get(n).map(|(line, _)| spaced(runs(*line), 0, 32, 207, 0)).unwrap_or_default();
                        if !text.is_empty() {
                            for _ in 0..std::mem::take(&mut feeds) {
                                line_end(&mut out);
                            }
                            out.extend(bytes_in("WINDOWS-437", &text));
                        }
                        feeds += 1;
                    }
                    line_end(&mut out);
                    out.push(1);
                }
                for n in 0..rows {
                    if let Some((_, row)) = page.rows.get(n) {
                        out.extend(row);
                    }
                    line_end(&mut out);
                }
                if ink.is_some() {
                    out.push(3);
                }
            }
            Own::DotPrint { .. } => {
                // FUN_1001afb0.
                for _ in 0..top {
                    line_end(&mut out);
                }
                for (line, row) in &page.rows {
                    if ink.is_some() {
                        let text = spaced(runs(*line), 0, 40, 240, 2);
                        out.extend(bytes_in("WINDOWS-437", &text));
                        line_end(&mut out);
                    }
                    out.extend(row);
                    line_end(&mut out);
                }
                line_end(&mut out);
                out.push(0x0c);
            }
        }
        out
    }

    /// A job, piece by piece, as emboss::job_pieces gives it.
    pub(crate) fn pieces(&self, o: &Options, pages: &[Option<Vec<String>>], copies: u32, which: Sides) -> JobPieces {
        let t = crate::emboss::char_table(o);
        let (rows, cells) = self.grid();
        let blank = o.interpoint && pages.len() % 2 == 1;
        // Only a Gemini that turns its sheets by hand gets the backs' own margin: any other turns the page itself.
        let turned = !matches!(self, Own::Gemini { manual: false, .. });
        let mut sides = Vec::new();
        let mut number = 0;
        // The banner side, with a blank back on both sides, then the copies.
        let banner = [o.banner.clone()];
        let runs = o.banner.iter().map(|_| (&banner[..], o.interpoint, false)).chain((0..copies.max(1)).map(|_| (pages, blank, true)));
        for (pages, blank, printed) in runs {
            for n in 1..=pages.len() + usize::from(blank) {
                let back = o.interpoint && n % 2 == 0;
                if matches!((which, back), (Sides::Fronts, true) | (Sides::Backs, false)) {
                    continue;
                }
                let lines = pages.get(n - 1).and_then(|p| p.as_deref()).unwrap_or(&[]);
                let lines = &lines[..lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |l| l + 1)];
                let left = if back && turned {
                    (o.device_right + o.device_left).saturating_sub(o.cells + o.binding)
                } else {
                    o.binding.saturating_sub(o.device_left)
                };
                let page = Page {
                    // A picture's rows are dropped: these embossers have no picture codes.
                    rows: lines
                        .iter()
                        .enumerate()
                        .filter(|(_, l)| crate::picture::read_graphic_line(l).is_none())
                        .take(rows)
                        .map(|(i, l)| {
                            let mut row = vec![t[b' ' as usize]; left as usize];
                            row.extend(l.trim_end().chars().map(|c| t[if c.is_ascii() { c as usize } else { 0x20 }]));
                            if row.is_empty() {
                                row.push(t[b' ' as usize]);
                            }
                            row.truncate(cells);
                            (i, row)
                        })
                        .collect(),
                    side: (printed && n <= pages.len()).then(|| n - 1),
                };
                number += 1;
                sides.push((number, self.page(o, &page, number)));
            }
        }
        let mut end = o.end.clone();
        end.extend_from_slice(self.end());
        JobPieces { start: self.start(o, which, &o.start), sides, end }
    }
}

/// The print of a line with each run at its cell, a cell being `per_cell` hundredths of a print character wide, after
/// `lead` spaces; runs from cell `limit` on are left out.
/// PORT CHOICE: the BMP-320 driver this follows counts a second run's place from the end of the first; here it is
/// counted from the start of the line.
fn spaced(runs: &[(usize, String)], left: usize, limit: usize, per_cell: usize, lead: usize) -> String {
    let mut text = String::new();
    let mut len = 0;
    for (at, run) in runs.iter().filter(|(at, _)| at + left < limit) {
        if text.is_empty() {
            text.extend(std::iter::repeat_n(' ', lead));
        }
        while len < (at + left) * per_cell / 100 {
            text.push(' ');
            len += 1;
        }
        text.push_str(run);
        len += run.chars().count();
    }
    text
}

/// A Gemini's print line: the runs at 2.07 print characters a cell, one space at least between two; a line longer
/// than `width` loses spaces from its last double space back, then a space at its start, then its end.
fn gemini_text(runs: &[(usize, String)], left: usize, width: usize) -> Vec<u8> {
    let mut text: Vec<u8> = Vec::new();
    for (at, run) in runs.iter().filter(|(at, _)| at + left < 32) {
        if !text.is_empty() {
            text.push(b' ');
        }
        while text.len() < (at + left) * 207 / 100 {
            text.push(b' ');
        }
        text.extend(latin1(run));
    }
    while text.len() > width {
        let Some(double) = text.windows(2).rposition(|w| w == b"  ") else { break };
        text.remove(double);
    }
    if text.len() > width && text.first() == Some(&b' ') {
        text.remove(0);
    }
    text.truncate(width);
    text
}

/// The width of a Super Gemini's print picture, in dots, and a cell's part of it.
const PICTURE_WIDTH: usize = 1280;
const PICTURE_CELL: usize = 40;

/// The print of one line as a Super Gemini takes it (FUN_10029ce0, FUN_1002a260): a black on white picture `strips` times
/// 24 dots high, each run 32 dots in and 40 dots a cell from the left, in the largest whole size of the font that
/// fits the height; for each strip its length (2 bytes, low first), its columns up to the last with ink as 3 bytes
/// each, the top dot first, and CR LF. `font` is a font file's bytes and the place of the face in it.
pub fn draw_line(font: Option<(&[u8], u32)>, runs: &[(usize, String)], strips: usize) -> Vec<u8> {
    let height = strips * 24;
    let mut dots = vec![false; PICTURE_WIDTH * height];
    if let Some(font) = font.and_then(|(b, i)| skrifa::FontRef::from_index(b, i).ok()) {
        let metrics = |size: f32| font.metrics(Size::new(size), LocationRef::default());
        let size = (height / 2..=height * 2).rev().find(|s| {
            let m = metrics(*s as f32);
            m.ascent - m.descent <= height as f32
        });
        let size = size.unwrap_or(height / 2) as f32;
        let base = metrics(size).ascent;
        let advances = font.glyph_metrics(Size::new(size), LocationRef::default());
        let outlines = font.outline_glyphs();
        for (at, run) in runs {
            let mut x = (at * PICTURE_CELL + 32) as f32;
            for c in run.chars() {
                let glyph = font.charmap().map(c).unwrap_or_default();
                let mut path = Path { x, base, ..Path::default() };
                if let Some(outline) = outlines.get(glyph) {
                    let _ = outline.draw(DrawSettings::unhinted(Size::new(size), LocationRef::default()), &mut path);
                }
                path.fill(&mut dots, height);
                x += advances.advance_width(glyph).unwrap_or(size / 2.0);
            }
        }
    }
    let mut out = Vec::new();
    for strip in 0..strips {
        let row = |x: usize, y: usize| dots[(strip * 24 + y) * PICTURE_WIDTH + x];
        let used = (0..PICTURE_WIDTH).rev().find(|&x| (0..24).any(|y| row(x, y))).map_or(0, |x| x + 1);
        out.extend(((used * 3 + 2) as u16).to_le_bytes());
        for x in 0..used {
            for part in 0..3 {
                out.push((0..8).fold(0u8, |b, bit| b << 1 | u8::from(row(x, part * 8 + bit))));
            }
        }
        out.extend(b"\r\n");
    }
    out
}

/// A glyph's outline as line pieces in the picture's own dots, its start at `x` and its baseline at `base`.
#[derive(Default)]
struct Path {
    x: f32,
    base: f32,
    lines: Vec<[(f32, f32); 2]>,
    start: (f32, f32),
    at: (f32, f32),
}

impl Path {
    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x, self.base - y)
    }

    fn to(&mut self, p: (f32, f32)) {
        self.lines.push([self.at, p]);
        self.at = p;
    }

    /// Blackens the dots whose middle is inside the outline (the winding number not 0).
    fn fill(&self, dots: &mut [bool], height: usize) {
        for y in 0..height {
            let mid = y as f32 + 0.5;
            let mut cuts: Vec<(f32, i32)> = self
                .lines
                .iter()
                .filter(|[a, b]| (a.1 <= mid) != (b.1 <= mid))
                .map(|[a, b]| (a.0 + (mid - a.1) / (b.1 - a.1) * (b.0 - a.0), if a.1 < b.1 { 1 } else { -1 }))
                .collect();
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            for pair in cuts.windows(2) {
                winding += pair[0].1;
                if winding != 0 {
                    let first = (pair[0].0 - 0.5).ceil().max(0.0) as usize;
                    let end = ((pair[1].0 - 0.5).ceil().max(0.0) as usize).min(PICTURE_WIDTH);
                    if first < end {
                        dots[y * PICTURE_WIDTH + first..y * PICTURE_WIDTH + end].fill(true);
                    }
                }
            }
        }
    }
}

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.place(x, y);
        self.start = self.at;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.place(x, y);
        self.to(p);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, c, b) = (self.at, self.place(cx, cy), self.place(x, y));
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            let part = |a: f32, c: f32, b: f32| (1.0 - t) * (1.0 - t) * a + 2.0 * (1.0 - t) * t * c + t * t * b;
            self.to((part(a.0, c.0, b.0), part(a.1, c.1, b.1)));
        }
    }

    fn curve_to(&mut self, cx: f32, cy: f32, dx: f32, dy: f32, x: f32, y: f32) {
        let (a, c, d, b) = (self.at, self.place(cx, cy), self.place(dx, dy), self.place(x, y));
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            let u = 1.0 - t;
            let part = |a: f32, c: f32, d: f32, b: f32| u * u * u * a + 3.0 * u * u * t * c + 3.0 * u * t * t * d + t * t * t * b;
            self.to((part(a.0, c.0, d.0, b.0), part(a.1, c.1, d.1, b.1)));
        }
    }

    fn close(&mut self) {
        let p = self.start;
        self.to(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emboss::{job, job_sides};

    fn gemini(sub_model: u32, customize: u32) -> Own {
        Own::Gemini { sub_model, customize, width: 85, length: 110, form_cells: 32, interline: sub_model != 2, manual: sub_model != 2 }
    }

    fn options(own: Own) -> Options {
        Options { cells: 32, lines: 20, device_right: 32, own: Some(own), ..Options::default() }
    }

    fn sides(texts: &[&[&str]]) -> Vec<Option<Vec<String>>> {
        texts.iter().map(|t| Some(t.iter().map(|l| l.to_string()).collect())).collect()
    }

    fn ink(lines: &[&[(usize, &str)]]) -> Option<Ink> {
        Some(Ink { sides: vec![lines.iter().map(|l| l.iter().map(|(a, t)| (*a, t.to_string())).collect()).collect()], drawn: Vec::new() })
    }

    const HEAD: &[u8] = b"\x1b\x1bC\x20\x1b\x1bH\x55\x1b\x1bV\x6e\x1b\x1bI\x02\x1b\x1bB\x02\x1b\x1bM";

    #[test]
    fn a_gemini_job() {
        let o = options(gemini(0, 0));
        // The start, each page as 02 01 and its rows, each row with its length; FF between two; 03 at the end.
        let mut want = b"\x01\x18\x00".to_vec();
        want.extend(HEAD);
        want.extend(b"\x00\x02\x01\x02\x04ab\r\n\x03c\r\n\x0c\x02\x01\x01\x03d\r\n\x03");
        assert_eq!(job(&o, &sides(&[&["ab", "c", ""], &["d"]]), 1), want);
        // With print: the printer's codes at the start, and the print's rows before the braille.
        let mut want = b"\x01\x18\x13".to_vec();
        want.extend(HEAD);
        want.extend(b"\x02\x1b@\x1c.\x1bt\x01\x1bP\x1bl\x0f\x1bQ\x4b\x1cS\x00\r");
        want.extend(b"\x02\x00\x02\x0c\x00    the cat\r\n\x02\x00\r\n\x02\x01\x02\x04ab\r\n\x03c\r\n\x03".iter().copied());
        let mut with = o.clone();
        with.ink = ink(&[&[(2, "the cat")]]);
        // 4 spaces and 7 letters, and 2 for the line end.
        want[3 + 24 + 19 + 3] = 13;
        assert_eq!(job(&with, &sides(&[&["ab", "c"]]), 1), want);
        // The backs' pass of a job on both sides, the count made even, with the mode of a second pass.
        let two = Options { interpoint: true, ..o };
        let backs = job_sides(&two, &sides(&[&["a"], &["b"], &["c"]]), 1, Sides::Backs);
        assert_eq!(backs[3 + 23], 1);
        assert!(backs.ends_with(b"\x02\x01\x01\x03b\r\n\x0c\x02\x01\x00\x03"));
        // Super2 takes both sides in one pass, and its spacing from the model.
        let both = job(&Options { interpoint: true, ..options(gemini(2, 6)) }, &sides(&[&["a"], &["b"]]), 1);
        assert_eq!((both[3 + 15], both[3 + 23]), (4, 4));
    }

    #[test]
    fn a_gemini_print_line_is_cut_to_the_paper() {
        let runs = [(0, "one".to_string()), (10, "two".to_string())];
        assert_eq!(gemini_text(&runs, 0, 60), b"one                 two");
        // Too long: the double spaces close up from the right, then the end goes.
        assert_eq!(gemini_text(&runs, 0, 10), b"one    two");
        assert_eq!(gemini_text(&runs, 0, 5), b"one t");
        assert_eq!(gemini_text(&[(1, "caf\u{e9} \u{2013}".into())], 0, 60), b"  caf\xe9 *");
    }

    #[test]
    fn a_super_gemini_draws_its_print() {
        let o = Options { ink: ink(&[&[]]), ..options(gemini(1, 0)) };
        let out = job(&o, &sides(&[&["ab"]]), 1);
        assert_eq!(&out[..3], b"\x01\x1b\x00");
        assert!(out[27..].starts_with(b"\x1b\x1bD\x02\x00\x02\x02\x00\r\n\x02\x00\r\n\x02\x01\x01\x04ab\r\n"));
        // No font, no ink: two empty strips.
        assert_eq!(draw_line(None, &[(0, "a".into())], 2), b"\x02\x00\r\n\x02\x00\r\n");
        // A square in place of a letter: columns of dots from the top down.
        let mut path = Path { x: 32.0, base: 20.0, ..Path::default() };
        path.move_to(0.0, 0.0);
        path.line_to(0.0, 12.0);
        path.line_to(2.0, 12.0);
        path.line_to(2.0, 0.0);
        path.close();
        let mut dots = vec![false; PICTURE_WIDTH * 24];
        path.fill(&mut dots, 24);
        let column = |x: usize| (0..24).filter(|y| dots[y * PICTURE_WIDTH + x]).collect::<Vec<_>>();
        assert_eq!((column(31).len(), column(32), column(33).len(), column(34).len()), (0, (8..20).collect(), 12, 0));
    }

    #[test]
    fn a_bmp_320_job() {
        let own = Own::Bmp { length: 100, blank_backs: false };
        let out = job(&options(own.clone()), &sides(&[&["ab", "c"], &["d"]]), 1);
        let mut want = b"ab\r\nc\r\n".to_vec();
        want.extend(b"\r\n".repeat(20));
        want.extend(b"\x0cd\r\n");
        want.extend(b"\r\n".repeat(21));
        assert_eq!(out, want);
        let o = Options { ink: ink(&[&[(1, "x"), (4, "y")], &[], &[(0, "z")]]), ..options(own) };
        let out = job(&o, &sides(&[&["ab", "c", "d"]]), 1);
        let head = b"\x1b\x1bU\x1b\x1bL0\x1b\x1bL2\x1b\x1bP3\x02\x1c.\x1b \x07\x1bl\x05\x1bQ5\x1b \x00\x1cS\x04\x09\x1c&\x1c.";
        assert!(out.starts_with(head));
        assert!(out[head.len()..].starts_with(b"  x     y\r\n\r\nz\r\n\x01ab\r\nc\r\nd\r\n"));
        assert!(out.ends_with(b"\r\n\x03"));
    }

    #[test]
    fn a_dot_and_print_job() {
        let own = Own::DotPrint { length: 110 };
        let out = job(&options(own.clone()), &sides(&[&["ab", "c"]]), 1);
        assert_eq!(out, b"\x1bb1\x1bc0\x1bd0\x1ba2ab\r\nc\r\n\r\n\x0c\x1b1");
        let o = Options { ink: ink(&[&[(0, "x"), (5, "y")]]), ..options(own) };
        let out = job(&o, &sides(&[&["ab", "c"]]), 1);
        assert_eq!(out, b"\x1bb1\x1bc0\x1bd0\x1ba4  x           y\r\nab\r\n\r\nc\r\n\r\n\x0c\x1b1");
    }

    #[test]
    fn an_index_takes_the_print_after_its_line() {
        let o = Options { ink: ink(&[&[(0, "the"), (5, "cat")], &[]]), ..Options::default() };
        let out = job(&o, &sides(&[&["ab", "c"]]), 1);
        assert_eq!(out, b"ab\r\n\x1b\xc0\x08\x00the  catc\r\n\x0c");
    }
}
