//! The Interpoint NV Elekul 55 (re/spec/B-batch/B30-B31-B39.md, B30). The driver renders the braille itself: each
//! page's cells become dots on a sheet bitmap in motor steps, each sheet becomes its dot columns, and the columns go
//! to the embosser in its escape protocol, the whole job at once. Written to a file named .x55, .xml or .txt, the
//! sheets go as P55 XML text instead. A setup that names the Interpoint 55 tool (PRINT55.EXE) has its job run
//! through that tool (desktop only): the job's text is written to a file and the tool's output is sent.
//!
//! The tool's conversion tables (.tbl) are read here too (embossers/print55); USA1_6 is the one every shipped form
//! names, and the driver's own cell table is the same table.

use crate::emboss::{JobPieces, Options};
use crate::emboss_setup::{find_model, Layout, Output, Setup};
use crate::embossers::{Catalog, Form, Model};

/// The driver name in embossers.txt.
pub const DRIVER: &str = "Emb_ElekulEmbosserDriver";

/// The table every shipped form names (TableName=USA1_6.TBL).
pub const USA1_6: &str = include_str!("../../../embossers/print55/USA1_6.TBL");

/// A conversion table: for each byte the dot pattern it is embossed as (bit 0 dot 1 ... bit 5 dot 6, bit 6 dot 7,
/// bit 7 dot 8), and whether it is an 8-dot table (C/M : 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub eight_dot: bool,
    pub to_braille: [u8; 256],
}

/// Reads a .tbl as the tool does (B30.7): the table starts as the identity; the first line must start with the type
/// "CON"; a line with C at its first place and M at its third ("C/M : n") sets 8-dot for n = 1; the line ">" starts
/// the ASCII to braille table, whose lines are split at " :,.\r\n\t": the first number of a line is the entry it
/// starts at, each later number the next entry, until all 256 are filled. The "<" table (braille keyboard) is only
/// read for the type "DEV", which no shipped table has. None for a file that is not a CON table.
pub fn read_table(text: &str) -> Option<Table> {
    let mut lines = text.lines();
    if !lines.next()?.starts_with("CON") {
        return None;
    }
    let mut t = Table { eight_dot: false, to_braille: std::array::from_fn(|i| i as u8) };
    let mut filled = 0usize;
    let mut in_table = false;
    for line in lines {
        let b = line.as_bytes();
        if !in_table {
            if b.first() == Some(&b'C') && b.get(2) == Some(&b'M') {
                t.eight_dot = line.get(5..).map(|r| r.trim()).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse::<u32>().ok()) == Some(1);
            } else if b.first() == Some(&b'>') {
                in_table = true;
            }
            continue;
        }
        if filled >= 256 || b.first() == Some(&b'<') {
            break;
        }
        let mut numbers = line.split([' ', ':', ',', '.', '\r', '\n', '\t']).filter(|s| !s.is_empty()).filter_map(|s| s.parse::<u32>().ok());
        let Some(start) = numbers.next() else { continue };
        let mut at = start as usize;
        for v in numbers {
            if at < 256 {
                t.to_braille[at] = v as u8;
                filled += 1;
            }
            at += 1;
        }
    }
    Some(t)
}

/// The driver's cell table (the braille encoder's ASCII to dots table, the same bytes as USA1_6's).
fn cell_table() -> &'static [u8; 256] {
    static T: std::sync::OnceLock<[u8; 256]> = std::sync::OnceLock::new();
    T.get_or_init(|| read_table(USA1_6).map_or([0; 256], |t| t.to_braille))
}

/// A character's dots: a braille pattern character its low byte, any other character below 256 by the cell table.
fn dots_of(c: char) -> u8 {
    match c as u32 {
        n @ 0x2800..=0x28ff => (n & 0xff) as u8,
        n if n < 0x100 => cell_table()[n as usize],
        _ => 0,
    }
}

/// The sheet geometry of a job (B30.3): the bitmap width in motor steps (16 to a cell), its height in dot rows (4 to
/// a line), and the mode: 1 single sided, 2 interpoint, 4 quires (a DoublePage form).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub mode: u32,
    /// The form's largest number of cells (the mirrored margin of an even interpoint page is measured from it).
    pub form_cells: u32,
    pub cells: u32,
    pub binding: u32,
    pub top: u32,
    pub vshift: u32,
    pub interpoint: bool,
}

/// The bitmap width for a form `width` tenths of an inch wide: width x 2.54 (halved on a DoublePage form) / 0.4,
/// rounded; 730 becomes 704 and 540 becomes 528, the 44-cell and 33-cell carriages.
pub fn bitmap_width(width: u32, double_page: bool) -> u32 {
    let mut w = f64::from(width) * 2.54;
    if double_page {
        w /= 2.0;
    }
    match (w / 0.4 + 0.5) as u32 {
        730 => 704,
        540 => 528,
        n => n,
    }
}

/// The bitmap height in dot rows for a form `length` tenths of an inch long: length x 2.54 / 2.4, rounded.
pub fn bitmap_height(length: u32) -> u32 {
    (f64::from(length) * 2.54 / 2.4 + 0.5) as u32
}

impl Geometry {
    pub fn new(o: &Options, form: &Form, vshift: u32) -> Geometry {
        Geometry {
            width: bitmap_width(form.width, form.double_page),
            height: bitmap_height(form.length),
            mode: if form.double_page { 4 } else if o.interpoint { 2 } else { 1 },
            form_cells: form.maximum.0,
            cells: o.cells,
            binding: o.binding,
            top: o.top_margin,
            vshift,
            interpoint: o.interpoint,
        }
    }
}

/// The Device Settings VSHIFT list (46) in its order (FUN_10017ff0): Auto Rotate (string 10030), then 0 to 3.
pub const VSHIFTS: &[&str] = &[crate::mark!("Auto Rotate"), "0", "1", "2", "3"];

/// The vertical shift in dot rows (FUN_10031f20): the setup's VSHIFT list choice 1 to 4 gives 0 to 3; Auto Rotate
/// (0) gives the month (0 January) modulo 4, as the page's note says ("0 in January/May/September").
pub fn vertical_shift(choice: usize, month0: u32) -> u32 {
    match choice {
        1..=4 => choice as u32 - 1,
        _ => month0 % 4,
    }
}

/// The page sent at each place of the job (FUN_10032020), None for a blank page. On a DoublePage form (not through
/// the tool) the quire order (FUN_10036600): with N4 the pages rounded up to 4 and k = (i - 1) / 4, place i gives
/// N4/2 - 2k - 1, N4/2 - 2k, N4/2 + 1 + 2k, N4/2 + 2 + 2k by (i - 1) % 4, a page past the last a blank. Else with
/// Reverse Page Order the pages last first; with interpoint and an odd count a blank comes first, so the pairs stay.
/// INFERENCE: the reverse order runs over the pages and that blank (the decompile gives page count + 1 - i + 1).
pub fn page_order(n: usize, quires: bool, reverse: bool, interpoint: bool) -> Vec<Option<usize>> {
    if quires {
        let n4 = n.div_ceil(4) * 4;
        return (1..=n4)
            .map(|i| {
                let k = (i - 1) / 4;
                let page = match (i - 1) % 4 {
                    0 => n4 / 2 - 2 * k - 1,
                    1 => n4 / 2 - 2 * k,
                    2 => n4 / 2 + 1 + 2 * k,
                    _ => n4 / 2 + 2 + 2 * k,
                };
                (page >= 1 && page <= n).then(|| page - 1)
            })
            .collect();
    }
    if !reverse {
        return (0..n).map(Some).collect();
    }
    let c = usize::from(interpoint && n % 2 == 1);
    (1..=n + c).map(|i| if c == 1 && i == 1 { None } else { Some(n + c - i) }).collect()
}

/// One dot bitmap: `width` columns of `height` rows.
struct Bitmap {
    width: u32,
    height: u32,
    dots: Vec<bool>,
}

impl Bitmap {
    fn new(width: u32, height: u32) -> Bitmap {
        Bitmap { width, height, dots: vec![false; (width * height) as usize] }
    }

    /// A dot set or cleared; a place off the bitmap is left alone.
    fn put(&mut self, x: i64, y: i64, on: bool) {
        if (0..i64::from(self.width)).contains(&x) && (0..i64::from(self.height)).contains(&y) {
            self.dots[(y as u32 * self.width + x as u32) as usize] = on;
        }
    }

    fn get(&self, x: u32, y: u32) -> bool {
        x < self.width && y < self.height && self.dots[(y * self.width + x) as usize]
    }

    /// Column `x` as ColData bytes: byte k holds rows 8k to 8k+7, row 8k in bit 0; rows 0 to 127 only. None for a
    /// column with no dots (FUN_100341e0).
    fn column(&self, x: u32) -> Option<[u8; 16]> {
        let mut c = [0u8; 16];
        for row in 0..128u32 {
            if self.get(x, row) {
                c[(row / 8) as usize] |= 1 << (row % 8);
            }
        }
        (c != [0; 16]).then_some(c)
    }
}

/// One sheet: its height attribute and the dot columns of each side by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub height: u32,
    pub recto: Vec<(i64, [u8; 16])>,
    pub verso: Vec<(i64, [u8; 16])>,
}

/// The columns of `b` from position `start` on, one position per column, last column first when `reverse`; columns
/// with no dots left out (FUN_10034140).
fn columns(out: &mut Vec<(i64, [u8; 16])>, start: i64, b: &Bitmap, reverse: bool) {
    let order: Vec<u32> = if reverse { (0..b.width).rev().collect() } else { (0..b.width).collect() };
    for (k, x) in order.into_iter().enumerate() {
        if let Some(c) = b.column(x) {
            out.push((start + k as i64, c));
        }
    }
}

/// The sheets of a job (B30.3): each page at its place in the job (`pages` in job order, None a blank page) drawn on
/// its sheet's bitmap, cell by cell 16 steps apart, dots 4 to 6 six steps right of dots 1 to 3, four dot rows to a
/// line, from the vertical shift and the top margin; the left margin mirrored on an even page with interpoint; a
/// picture's rows left out (the driver has no picture flag). A sheet is made each time `mode` pages are drawn: the
/// recto from the bitmaps at +0x120 and +0xec reversed from position -35 (and W + 4 - 35 in quires), the verso from
/// +0x188 and +0x154 from 22 (and W + 4 + 22), with the fold column (every dot) at W - 4 between them in quires.
/// INFERENCE: pages past the last whole sheet are not sent (the driver makes a sheet only on its mode's last page;
/// the job adds a blank side to an odd number of interpoint sides).
pub fn sheets(g: &Geometry, pages: &[Option<Vec<String>>], copies: u32) -> Vec<Sheet> {
    let (w, mode) = (g.width, g.mode.max(1));
    let blank = || [Bitmap::new(w, g.height), Bitmap::new(w, g.height), Bitmap::new(w, g.height), Bitmap::new(w, g.height)];
    // The four bitmaps: 0 at +0xec, 1 at +0x120, 2 at +0x154, 3 at +0x188.
    let mut maps = blank();
    let mut out = Vec::new();
    let mut drawn = 0u32;
    for _ in 0..copies.max(1) {
        for (i, page) in pages.iter().enumerate() {
            let number = i as u32 + 1;
            let place = match number % mode {
                0 => mode,
                p => p,
            };
            let map = match (mode, place) {
                (1, _) => 0,
                (2, 2) => 2,
                (2, _) => 0,
                (_, 2) => 0,
                (_, 3) => 1,
                (_, 4) => 3,
                _ => 2,
            };
            let left = if g.interpoint && number % 2 == 0 {
                i64::from(g.form_cells) - i64::from(g.cells) - i64::from(g.binding)
            } else {
                i64::from(g.binding)
            };
            let lines: Vec<&String> = page.iter().flatten().filter(|l| crate::picture::read_graphic_line(l).is_none()).collect();
            for (n, line) in lines.iter().enumerate() {
                let y = i64::from(g.vshift) + (i64::from(g.top) + n as i64) * 4;
                for (k, c) in line.chars().enumerate() {
                    let x = (left + k as i64) * 16;
                    let d = dots_of(c);
                    let b = &mut maps[map];
                    for dot in 0..6 {
                        let (dx, dy) = if dot < 3 { (0, dot) } else { (6, dot - 3) };
                        b.put(x + dx, y + dy, d & (1 << dot) != 0);
                    }
                }
            }
            drawn += 1;
            if drawn % mode == 0 {
                out.push(sheet(g, &maps));
                maps = blank();
            }
        }
    }
    out
}

fn sheet(g: &Geometry, maps: &[Bitmap; 4]) -> Sheet {
    let w = i64::from(g.width);
    let quires = g.mode == 4;
    let (second, gap) = if quires { (w, 4) } else { (0, 0) };
    let mut recto = Vec::new();
    columns(&mut recto, -35, &maps[1], true);
    columns(&mut recto, second + gap - 35, &maps[0], true);
    let mut verso = Vec::new();
    columns(&mut verso, 22, &maps[3], false);
    let height = if quires { 2 * g.width } else { g.width };
    if quires {
        verso.push((i64::from(height) / 2 - 4, [0xff; 16]));
    }
    columns(&mut verso, second + gap + 22, &maps[2], false);
    Sheet { height, recto, verso }
}

/// ESC c a [b]: 1B, c - 0x40, then the arguments.
fn esc(out: &mut Vec<u8>, c: u8, args: &[u8]) {
    out.push(0x1b);
    out.push(c - 0x40);
    out.extend_from_slice(args);
}

/// The 16 bytes a column is sent as (FUN_10034e70): source row r (bit r % 8 of ColData byte r / 8) goes to byte
/// PLACE[(r / 16) * 2 + r % 2] under mask MASK[r % 16]; so bytes 0 to 7 carry the odd rows, most significant bit
/// first, and bytes 8 to 15 the even rows in reverse group order, least significant bit first. A data byte 0x1B is
/// sent twice.
const PLACE: [u8; 16] = [0x0f, 0x00, 0x0e, 0x01, 0x0d, 0x02, 0x0c, 0x03, 0x0b, 0x04, 0x0a, 0x05, 0x09, 0x06, 0x08, 0x07];
const MASK: [u8; 16] = [0x01, 0x80, 0x02, 0x40, 0x04, 0x20, 0x08, 0x10, 0x10, 0x08, 0x20, 0x04, 0x40, 0x02, 0x80, 0x01];

fn column_bytes(out: &mut Vec<u8>, c: Option<&[u8; 16]>) {
    let mut o = [0u8; 16];
    if let Some(c) = c {
        for r in 0..128usize {
            if c[r / 8] & (1 << (r % 8)) != 0 {
                o[PLACE[(r / 16) * 2 + r % 2] as usize] |= MASK[r % 16];
            }
        }
    }
    for b in o {
        out.push(b);
        if b == 0x1b {
            out.push(0x1b);
        }
    }
}

/// The bytes of a job (FUN_100346c0, B30.4): ESC I 1, ESC F 0 0, ESC H 0 10, a blank column pair, ESC H 0 2, then 19
/// blank pairs each followed by ESC H 0 6 or 10 in turn, ESC R 2 'p'; for each sheet the recto and verso columns by
/// position (the lower first, equal positions together), each pair followed by ESC H and the step from the last
/// position (a step below 1 is not sent), then ESC R 2 'p'; at the end ESC H 2 'q' and ESC I 0.
/// They come in the pieces the progress window follows: what goes before the sheets, each sheet, and the end.
fn job_pieces(sheets: &[Sheet]) -> JobPieces {
    let mut out = Vec::new();
    esc(&mut out, b'I', &[1]);
    esc(&mut out, b'F', &[0, 0]);
    esc(&mut out, b'H', &[0, 10]);
    column_bytes(&mut out, None);
    column_bytes(&mut out, None);
    esc(&mut out, b'H', &[0, 2]);
    for i in 0..19 {
        column_bytes(&mut out, None);
        column_bytes(&mut out, None);
        esc(&mut out, b'H', &[0, if i % 2 == 0 { 6 } else { 10 }]);
    }
    esc(&mut out, b'R', &[2, 0x70]);
    let mut job = JobPieces { start: std::mem::take(&mut out), sides: Vec::new(), end: Vec::new() };
    for (n, s) in sheets.iter().enumerate() {
        let mut last = 0i64;
        let (mut r, mut v) = (s.recto.iter().peekable(), s.verso.iter().peekable());
        loop {
            let (pos, rc, vc) = match (r.peek(), v.peek()) {
                (None, None) => break,
                (Some(a), Some(b)) if a.0 == b.0 => {
                    let (a, b) = (r.next().unwrap(), v.next().unwrap());
                    (a.0, Some(&a.1), Some(&b.1))
                }
                (Some(a), Some(b)) if a.0 < b.0 => (a.0, r.next().map(|c| &c.1), None),
                (Some(_), None) => {
                    let a = r.next().unwrap();
                    (a.0, Some(&a.1), None)
                }
                _ => {
                    let b = v.next().unwrap();
                    (b.0, None, Some(&b.1))
                }
            };
            column_bytes(&mut out, rc);
            column_bytes(&mut out, vc);
            let step = pos - last;
            if step >= 1 {
                esc(&mut out, b'H', &[(step >> 8) as u8, step as u8]);
                last = pos;
            }
        }
        esc(&mut out, b'R', &[2, 0x70]);
        job.sides.push((n + 1, std::mem::take(&mut out)));
    }
    esc(&mut out, b'H', &[2, 0x71]);
    esc(&mut out, b'I', &[0]);
    job.end = out;
    job
}

/// The P55 XML text of a job (FUN_10032980): the form's document shell (the 12 shipped shells are the same, and
/// their sample sheets are taken out: FUN_10032620 calls wxXmlNode slot +0x10, RemoveChild, on each), each sheet with
/// its two sides, a side with no columns written as an empty element, "UTF-8" in the declaration. INFERENCE: lines
/// end with LF (the code's empty-side replacement looks for "\n").
pub fn job_xml(sheets: &[Sheet]) -> String {
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<P55Document Type=\"raw\" Version=\"1.0.0\">\n<P55Sheets>\n");
    for s in sheets {
        x += &format!("<P55Sheet height=\"{}\">\n", s.height);
        for (side, cols) in [("recto", &s.recto), ("verso", &s.verso)] {
            if cols.is_empty() {
                x += &format!("<P55DotColumns side=\"{side}\"/>\n");
                continue;
            }
            x += &format!("<P55DotColumns side=\"{side}\">\n");
            for (pos, c) in cols {
                let hex: String = c.iter().map(|b| format!("{b:02X}")).collect();
                x += &format!("<ColData position=\"{pos}\">{hex}</ColData>\n");
            }
            x += "</P55DotColumns>\n";
        }
        x += "</P55Sheet>\n";
    }
    x + "</P55Sheets>\n</P55Document>\n"
}

/// Whether a job to output `name` is written as P55 XML (FUN_100327d0): a file whose name ends ".x55", ".xml" or
/// ".txt". INFERENCE: the ending is compared without regard to case.
pub fn writes_xml(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    [".x55", ".xml", ".txt"].iter().any(|e| n.ends_with(e))
}

/// The tool's location the setup gives (Device Settings field 43, PRINT55.EXE Location); None when empty.
pub fn tool_location(s: &Setup) -> Option<String> {
    s.device_other.iter().find(|(c, _)| *c == 43).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// The tool's arguments after its own name (FUN_10036900, read from its assembly): /FILE: and the quoted output
/// file, /X: the copies, /VSHIFT: the vertical shift, /BATCH, the quoted text file, then @ and the form's name (the
/// tool adds the .ini).
pub fn tool_arguments(output: &str, copies: u32, vshift: u32, input: &str, form: &str) -> String {
    format!(" /FILE:\"{output}\" /X:{copies} /VSHIFT:{vshift} /BATCH \"{input}\" @{form}")
}

/// Message 10082, shown when the tool cannot be found or run.
pub const TOOL_MESSAGE: &str =
    "PRINT55.EXE wasn't found or will not run. Delete the embosser configuration and create a new one. If you still get this error, then re-install your software.";

/// The job the native or XML writer sends: the sheets of `sides` (in document order) in the driver's page order, as
/// the escape protocol, or as XML text when `output` names an XML file. `month0` is this month (0 January), for Auto
/// Rotate.
pub fn job(s: &Setup, form: &Form, o: &Options, sides: &[Option<Vec<String>>], copies: u32, output: Option<&str>, month0: u32) -> JobPieces {
    let g = Geometry::new(o, form, vertical_shift(s.vshift, month0));
    let mut ordered: Vec<Option<Vec<String>>> =
        page_order(sides.len(), form.double_page, s.reverse_order, o.interpoint).into_iter().map(|p| p.and_then(|i| sides[i].clone())).collect();
    if g.mode == 2 && ordered.len() % 2 == 1 && o.make_up_sides {
        ordered.push(None);
    }
    // The banner on a sheet of its own first.
    let mut all = Vec::new();
    if let Some(banner) = &o.banner {
        let mut side = vec![Some(banner.clone())];
        side.resize(g.mode.max(1) as usize, None);
        all = sheets(&g, &side, 1);
    }
    all.extend(sheets(&g, &ordered, copies));
    let sheets = all;
    if output.is_some_and(writes_xml) {
        JobPieces::whole(job_xml(&sheets).into_bytes())
    } else {
        job_pieces(&sheets)
    }
}

/// The form of `layout` on the setup's model in `cat`, when the setup's model is an Interpoint 55.
pub fn elekul_form<'a>(cat: &'a Catalog, s: &Setup, layout: &Layout) -> Option<(&'a Model, &'a Form)> {
    let model = find_model(cat, &s.model).filter(|m| m.driver() == DRIVER)?;
    let form = model.forms.iter().find(|f| f.id.eq_ignore_ascii_case(&layout.form)).or(model.forms.first())?;
    Some((model, form))
}

/// The file name of a setup's output, when it writes to a named file.
pub fn output_file(s: &Setup) -> Option<&str> {
    match &s.output {
        Output::File(f) if !f.trim().is_empty() => Some(f.trim()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emboss::NA_CELLS;

    fn geometry(mode: u32) -> Geometry {
        Geometry { width: 704, height: 116, mode, form_cells: 40, cells: 40, binding: 0, top: 0, vshift: 0, interpoint: mode == 2 }
    }

    #[test]
    fn p55_tables_parse_and_usa_is_the_driver_table() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../embossers/print55");
        let mut n = 0;
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            let t = read_table(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            assert_eq!(t.eight_dot, name.contains("_8"), "{name}");
            n += 1;
        }
        assert_eq!(n, 16);
        // USA1_6 is North American ASCII braille: each cell's character gives that cell, lower case and the high
        // punctuation folded, controls and DEL blank.
        let t = cell_table();
        for (cell, &c) in NA_CELLS.iter().enumerate() {
            assert_eq!(t[c as usize], cell as u8);
            if c >= 0x40 && c != b'_' {
                assert_eq!(t[(c + 0x20) as usize], cell as u8);
            }
        }
        assert_eq!((t[0x0d], t[0x7f], t[0xa0]), (0, 0, 0));
        assert_eq!(read_table("DEV TABLE\n"), None);
    }

    #[test]
    fn p55_geometry_and_order() {
        assert_eq!((bitmap_width(115, false), bitmap_width(230, true), bitmap_width(85, false)), (704, 704, 528));
        assert_eq!((bitmap_height(110), bitmap_height(100)), (116, 106));
        assert_eq!((vertical_shift(1, 7), vertical_shift(4, 7), vertical_shift(0, 0), vertical_shift(0, 5)), (0, 3, 0, 1));
        // Quires of 6 pages: 8 places, pages 3 4 5 6 / 1 2 and two blanks.
        assert_eq!(page_order(6, true, false, false), vec![Some(2), Some(3), Some(4), Some(5), Some(0), Some(1), None, None]);
        assert_eq!(page_order(3, false, true, true), vec![None, Some(2), Some(1), Some(0)]);
        assert_eq!(page_order(2, false, true, false), vec![Some(1), Some(0)]);
        assert_eq!(tool_arguments("o.prn", 2, 1, "i.txt", "11_w"), " /FILE:\"o.prn\" /X:2 /VSHIFT:1 /BATCH \"i.txt\" @11_w");
        assert!(writes_xml("C:\\out\\job.X55") && writes_xml("a.txt") && !writes_xml("a.brl"));
    }

    #[test]
    fn p55_one_cell_sheet() {
        // A full cell at the first place of page 1: dots 1-3 at x 0 rows 0-2, dots 4-6 at x 6.
        let s = sheets(&geometry(1), &[Some(vec!["=".to_string()])], 1);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].height, 704);
        assert!(s[0].verso.is_empty());
        // Recto from bitmap +0xec reversed from -35: column x is at -35 + 703 - x.
        assert_eq!(s[0].recto, vec![(-35 + 703 - 6, [0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), (-35 + 703, [0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])]);
        let x = job_xml(&s);
        assert!(x.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<P55Document Type=\"raw\" Version=\"1.0.0\">\n<P55Sheets>\n<P55Sheet height=\"704\">\n<P55DotColumns side=\"recto\">\n<ColData position=\"662\">07000000000000000000000000000000</ColData>\n"));
        assert!(x.ends_with("</P55DotColumns>\n<P55DotColumns side=\"verso\"/>\n</P55Sheet>\n</P55Sheets>\n</P55Document>\n"));
    }

    #[test]
    fn p55_job_bytes() {
        let lead = {
            let mut v = vec![0x1b, 0x09, 0x01, 0x1b, 0x06, 0x00, 0x00, 0x1b, 0x08, 0x00, 0x0a];
            v.extend([0u8; 32]);
            v.extend([0x1b, 0x08, 0x00, 0x02]);
            for i in 0..19 {
                v.extend([0u8; 32]);
                v.extend([0x1b, 0x08, 0x00, if i % 2 == 0 { 6 } else { 10 }]);
            }
            v.extend([0x1b, 0x12, 0x02, 0x70]);
            v
        };
        let end = [0x1b, 0x08, 0x02, 0x71, 0x1b, 0x09, 0x00];
        let mut want = lead.clone();
        want.extend(end);
        assert_eq!(job_pieces(&[]).joined(), want);
        // Rows 0, 1, 2 (dots 1-3): row 0 to byte 15 bit 0x01, row 1 to byte 0 bit 0x80, row 2 to byte 15 bit 0x02.
        let mut col = [0u8; 16];
        col[0] = 0x07;
        let sheet = Sheet { height: 704, recto: vec![(5, col)], verso: vec![(5, col), (300, [0x1b, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])] };
        let mut want = lead;
        let one = {
            let mut v = vec![0u8; 16];
            v[0] = 0x80;
            v[15] = 0x03;
            v
        };
        want.extend(&one);
        want.extend(&one);
        want.extend([0x1b, 0x08, 0x00, 0x05]);
        // 0x1B: rows 0, 1, 3, 4: byte 0 = 0x80 | 0x40, byte 15 = 0x01 | 0x04.
        want.extend([0u8; 16]);
        let mut v = vec![0u8; 16];
        v[0] = 0xc0;
        v[15] = 0x05;
        want.extend(&v);
        want.extend([0x1b, 0x08, 0x01, 0x27]);
        want.extend([0x1b, 0x12, 0x02, 0x70]);
        want.extend(end);
        assert_eq!(job_pieces(&[sheet]).joined(), want);
        // A data byte 0x1B is sent twice.
        let mut out = Vec::new();
        // Byte 0 = 0x1B needs odd rows with masks 0x10, 0x08, 0x02, 0x01: rows 7, 9, 13, 15.
        let mut c = [0u8; 16];
        for r in [7usize, 9, 13, 15] {
            c[r / 8] |= 1 << (r % 8);
        }
        column_bytes(&mut out, Some(&c));
        assert_eq!(&out[..2], &[0x1b, 0x1b]);
        assert_eq!(out.len(), 17);
    }

    #[test]
    fn p55_interpoint_and_quires() {
        // Interpoint: page 1 to the recto (+0xec), page 2 to the verso (+0x154) from position 22 with the margins
        // mirrored (form 40 cells, 38 cells, binding 1: page 2 starts at cell 1, page 1 at cell 1 too).
        let g = Geometry { cells: 38, binding: 1, ..geometry(2) };
        let s = sheets(&g, &[Some(vec!["a".to_string()]), Some(vec!["a".to_string()])], 1);
        assert_eq!(s.len(), 1);
        let dot1 = [0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(s[0].recto, vec![(-35 + 703 - 16, dot1)]);
        assert_eq!(s[0].verso, vec![(22 + 16, dot1)]);
        // Quires: page 2 to +0xec, 3 to +0x120, 4 to +0x188, 1 to +0x154; the fold column at W - 4.
        let q = Geometry { interpoint: false, ..geometry(4) };
        let pages: Vec<Option<Vec<String>>> = (0..4).map(|_| Some(vec!["a".to_string()])).collect();
        let s = sheets(&q, &pages, 1);
        assert_eq!(s[0].height, 1408);
        assert_eq!(s[0].recto, vec![(-35 + 703, dot1), (704 + 4 - 35 + 703, dot1)]);
        assert_eq!(s[0].verso, vec![(22, dot1), (700, [0xff; 16]), (704 + 4 + 22, dot1)]);
    }
}
