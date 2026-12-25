//! The Braillo driver's own codes and page order (dxemb FUN_1002e530, FUN_1002f6e0, FUN_1002e8a0, FUN_1002e7b0,
//! FUN_1002ff80): the job start by the embosser's sub-model, the sheet count of each copy, folded sheets in the order
//! the embosser takes their pages, binding signatures, the serial number and the separator sheet.

use crate::emboss::Options;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Braillo {
    /// The model's SubModel.
    pub sub_model: u32,
    /// The form's length in tenths of an inch, and whether it is a folded sheet.
    pub form_length: u32,
    pub booklet: bool,
    /// The model's name ends in SW (saddle stitch and fold differ in where the serial number goes).
    pub sw: bool,
    /// Device Settings: Page 1 facing down, Emboss Serial Number, Include separator sheet, Line space and Line
    /// single/double, and the binding signatures' target and least sheet count when output is divided so.
    pub page_1_down: bool,
    pub serial: bool,
    pub separator: bool,
    pub spacing: u32,
    pub double: u32,
    pub signatures: Option<(u32, u32)>,
}

/// What a sub-model does (FUN_1002f320): the low four bits say which start codes it takes.
fn traits(sub_model: u32) -> u32 {
    match sub_model {
        1 | 5 | 6 => 0x200,
        2 | 3 => 1,
        4 => 0x220,
        7 => 2,
        8 => 0x12,
        9 => 0xd2,
        10 => 0x320,
        11 => 0xc2,
        _ => 0,
    }
}

/// Pages in whole folded sheets.
fn sheets_of_4(pages: u32) -> u32 {
    pages.div_ceil(4) * 4
}

impl Braillo {
    fn kind(&self) -> u32 {
        traits(self.sub_model) & 0xf
    }

    /// The sub-model makes the copies itself: their number goes in the start, and the pages of every copy still go
    /// (FUN_1002e690, FUN_1002e530).
    fn counts_copies(&self) -> bool {
        traits(self.sub_model) & 0x80 != 0
    }

    /// The job start codes: paper length and width, interpoint, line spacing. `separator` gives the longer form the
    /// separator sheet is embossed on (SubModel 4 and 10).
    pub fn start(&self, o: &Options, separator: bool) -> Vec<u8> {
        let bits = traits(self.sub_model);
        let width = o.cells + o.binding;
        let mut length = self.form_length;
        if separator && matches!(self.sub_model, 4 | 10) {
            length = if length == 117 { 120 } else { (length + 5).clamp(40, 140) };
        }
        let both = u32::from(o.interpoint);
        match bits & 0xf {
            0 if length % 5 == 0 || length == 117 => {
                let paper = if bits & 0x20 != 0 && length == 117 { 2 } else { length / 5 };
                format!("\x1bS1\x1bC{both}\x1bJ0\x1bA{paper:02}\x1bB{width:02}\x1bN{}\x1bM{:02}\x1bR0", self.double, self.spacing).into_bytes()
            }
            1 => {
                let mut out = b"\x1b6\x1bA".to_vec();
                let w = match width {
                    27..=36 => width + 0x15,
                    37..=42 => width + 0x1c,
                    _ => 0,
                };
                if w != 0 {
                    out.extend([0x1b, 0x1f, w as u8]);
                }
                let l = match length {
                    40 | 50 | 60 | 70 | 80 | 90 => b'0' + (length / 10 - 4) as u8,
                    95 | 100 | 105 | 110 => b'6' + ((length - 95) / 5) as u8,
                    115 | 120 | 125 | 130 | 135 | 140 => b'A' + ((length - 115) / 5) as u8,
                    _ => 0,
                };
                if l != 0 {
                    out.extend([0x1b, 0x1e, l]);
                }
                out.extend_from_slice(b"\x1bE");
                out
            }
            2 => format!("\x1bA{}\x1bH{}\x1bB{width:02}", u32::from(self.booklet), u32::from(o.interpoint || self.booklet)).into_bytes(),
            _ => Vec::new(),
        }
    }

    /// The number of copies, for a sub-model that takes it.
    pub fn copies(&self, copies: u32) -> Vec<u8> {
        if self.counts_copies() && (2..1000).contains(&copies) { format!("\x1bU{copies:03}").into_bytes() } else { Vec::new() }
    }

    /// The start of a copy of `count` pages: its sheet count, unless the signatures give their own.
    pub(crate) fn copy_start(&self, count: u32, o: &Options) -> Vec<u8> {
        if self.kind() != 2 || (self.booklet && self.signatures.is_some()) {
            return Vec::new();
        }
        let sheets = match (self.booklet, o.interpoint) {
            (false, false) => count,
            (false, true) => count.div_ceil(2),
            (true, false) => sheets_of_4(count * 2) / 4,
            (true, true) => sheets_of_4(count) / 4,
        };
        if (1..100).contains(&sheets) { format!("\x1bP{sheets:02}").into_bytes() } else { Vec::new() }
    }

    /// The sheet count of the signature that starts at the side after `opened` sides, if one does.
    pub(crate) fn signature_starting(&self, opened: u32, count: u32, o: &Options) -> Option<u32> {
        if self.kind() != 2 || !self.booklet {
            return None;
        }
        let (target, least) = self.signatures?;
        signature_at(sides(count, o), target, least, opened).filter(|s| s.start == opened).map(|s| s.sheets)
    }

    /// The serial number goes after this side (FUN_1003d7b0): the last of the copy, or on folded sheets the first
    /// side of the last sheet (the fourth side on an SW model).
    pub(crate) fn serial_after(&self, opened: u32, count: u32, o: &Options) -> bool {
        self.serial
            && if self.booklet {
                opened == if self.sw { 4 } else { (sheets_of_4(count) + 1).saturating_sub(4) }
            } else if o.interpoint && o.make_up_sides {
                opened == count.div_ceil(2) * 2
            } else {
                opened == count
            }
    }

    /// The pages of a copy in the order they go, 0 a blank side.
    pub(crate) fn order(&self, count: u32, o: &Options) -> Vec<u32> {
        if self.kind() != 2 || !self.booklet {
            let blank = o.interpoint && count % 2 == 1 && o.make_up_sides;
            return (1..=count).chain(blank.then_some(0)).collect();
        }
        let sides = sides(count, o);
        // One page of the folded sheets, from side numbers to page numbers: with one side embossed, each page is the
        // odd one of two sides.
        let page = |side: u32| {
            let page = if o.interpoint { side } else { side.div_ceil(2) };
            if page > count { 0 } else { page }
        };
        let mut out = Vec::new();
        let mut at = 0;
        loop {
            let (start, pages) = match self.signatures {
                Some((target, least)) => match signature_at(sides, target, least, at) {
                    Some(s) => (s.start, s.sheets * 4),
                    None => break,
                },
                None if at == 0 => (0, sides),
                None => break,
            };
            for k in 1..=sheets_of_4(pages) {
                let side = self.fold(sheets_of_4(pages), k);
                let blank = side > pages || (!o.interpoint && k % 2 == 0);
                out.push(if blank { 0 } else { page(start + side) });
            }
            at = start + pages;
            if pages == 0 {
                break;
            }
        }
        out
    }

    /// Which of `n` sides on folded sheets goes in place `k`, from 1 (FUN_1002f3d0): from the outside in, or for the
    /// models that fold inwards (trait 0x10) from the middle out.
    fn fold(&self, n: u32, k: u32) -> u32 {
        let z = k - 1;
        if traits(self.sub_model) & 0x10 == 0 {
            match z % 4 {
                0 => z / 2 + 1,
                1 => z / 2 + 2,
                2 => n - z / 2,
                _ => n + 1 - z / 2,
            }
        } else {
            let pair = z / 4 * 2;
            match z % 4 {
                0 => n / 2 + 2 + pair,
                1 => n / 2 + 1 + pair,
                2 => n / 2 - pair,
                _ => n / 2 - pair - 1,
            }
        }
    }
}

/// The sides `count` pages of a folded job take. PORT CHOICE: with one side embossed the reference works the signatures
/// out from the pages, not the sides, and so would leave out the second half of the document; BrailleCraft takes the
/// sides.
fn sides(count: u32, o: &Options) -> u32 {
    if o.interpoint { count } else { count * 2 }
}

struct Signature {
    start: u32,
    sheets: u32,
}

/// The signature the side `at` (from 0) falls in, for `sides` sides in signatures of `target` sheets and at least
/// `least` (FUN_1002ff80): whole ones of the target first; when the rest would be short, sheets are taken from the
/// others, one from each, so the last ones come out near the same. None after the last.
fn signature_at(sides: u32, target: u32, least: u32, at: u32) -> Option<Signature> {
    if sides == 0 {
        return None;
    }
    let (target, least) = (target.max(1) as i64, least as i64);
    let total = (sides as i64 - 1) / 4 + 1;
    let (mut a_sheets, mut a_n) = (target, (sides as i64 - 1) / (target * 4));
    let (mut b_sheets, mut b_n) = (0, 0);
    let mut last = total - a_sheets * a_n;
    if last < a_sheets && a_n > 0 {
        let mut short = a_sheets - 1 - last;
        while a_n <= short && least < a_sheets {
            last += a_n;
            short -= a_n;
            a_sheets -= 1;
        }
        if short > 0 && least < a_sheets {
            b_n = if a_n <= short { a_n - 1 } else { short };
            b_sheets = a_sheets - 1;
            a_n -= b_n;
            last += b_n;
        }
    }
    let last = last.max(least);
    let at = at as i64;
    let (a, b) = (a_sheets * a_n * 4, b_sheets * b_n * 4);
    let (from, sheets) = if at < a {
        (0, a_sheets)
    } else if at < a + b {
        (a, b_sheets)
    } else if at < a + b + last * 4 {
        (a + b, last)
    } else {
        return None;
    };
    Some(Signature { start: (at - (at - from) % (sheets * 4)) as u32, sheets: sheets as u32 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emboss::job;

    fn page(s: &str) -> Option<Vec<String>> {
        Some(vec![s.to_string()])
    }

    #[test]
    fn start_codes_by_sub_model() {
        let o = Options { cells: 40, binding: 2, interpoint: true, ..Options::default() };
        let b = Braillo { sub_model: 1, form_length: 110, spacing: 16, ..Braillo::default() };
        assert_eq!(b.start(&o, false), b"\x1bS1\x1bC1\x1bJ0\x1bA22\x1bB42\x1bN0\x1bM16\x1bR0");
        // A length of 11.7 inches is 02 for the sub-models that know it; one that is no half inch sends nothing.
        assert!(Braillo { sub_model: 4, form_length: 117, ..b.clone() }.start(&o, false).windows(4).any(|w| w == b"\x1bA02"));
        assert!(Braillo { sub_model: 4, form_length: 117, ..b.clone() }.start(&o, true).windows(4).any(|w| w == b"\x1bA24"));
        assert!(Braillo { form_length: 113, ..b.clone() }.start(&o, false).is_empty());
        assert_eq!(Braillo { sub_model: 3, form_length: 110, ..b.clone() }.start(&o, false), b"\x1b6\x1bA\x1b\x1fF\x1b\x1e9\x1bE");
        assert_eq!(Braillo { sub_model: 7, booklet: true, ..b.clone() }.start(&o, false), b"\x1bA1\x1bH1\x1bB42");
        assert_eq!(Braillo { sub_model: 9, ..b.clone() }.copies(3), b"\x1bU003");
        assert!(b.copies(3).is_empty());
    }

    #[test]
    fn folded_sheets_go_in_the_embossers_order() {
        let both = Options { interpoint: true, booklet: true, ..Options::default() };
        let one = Options { booklet: true, ..Options::default() };
        let sw = Braillo { sub_model: 7, booklet: true, ..Braillo::default() };
        let sf = Braillo { sub_model: 8, booklet: true, ..Braillo::default() };
        assert_eq!(sw.order(8, &both), [1, 2, 7, 8, 3, 4, 5, 6]);
        assert_eq!(sf.order(8, &both), [6, 5, 4, 3, 8, 7, 2, 1]);
        // Pages past the end are blank sides; one side embossed leaves every second side blank.
        assert_eq!(sw.order(5, &both), [1, 2, 0, 0, 3, 4, 5, 0]);
        assert_eq!(sw.order(2, &one), [1, 0, 2, 0]);
        // A copy starts with its number of sheets.
        assert_eq!(sw.copy_start(5, &both), b"\x1bP02");
        assert_eq!(sw.copy_start(2, &one), b"\x1bP01");
    }

    #[test]
    fn signatures_share_out_the_sheets() {
        let o = Options { interpoint: true, booklet: true, ..Options::default() };
        let sizes = |count, target, least| {
            let mut out = Vec::new();
            let mut at = 0;
            while let Some(s) = signature_at(count, target, least, at) {
                out.push(s.sheets);
                at = s.start + s.sheets * 4;
            }
            out
        };
        // 9 sheets in signatures of 4: 4, 4, 1 becomes 3, 3, 3; kept whole when the least is the target.
        assert_eq!(sizes(36, 4, 1), [3, 3, 3]);
        assert_eq!(sizes(36, 4, 4), [4, 4, 4]);
        assert_eq!(sizes(40, 4, 1), [4, 3, 3]);
        assert_eq!(sizes(16, 4, 1), [4]);
        let b = Braillo { sub_model: 9, booklet: true, signatures: Some((1, 1)), ..Braillo::default() };
        assert_eq!(b.order(8, &o), [4, 3, 2, 1, 8, 7, 6, 5]);
        assert_eq!((b.signature_starting(0, 8, &o), b.signature_starting(1, 8, &o), b.signature_starting(4, 8, &o)), (Some(1), None, Some(1)));
        assert!(b.copy_start(8, &o).is_empty());
    }

    #[test]
    fn serial_number_and_separator_sheet() {
        let b = Braillo { sub_model: 4, form_length: 110, serial: true, spacing: 8, ..Braillo::default() };
        let o = Options { cells: 10, device_right: 42, braillo: Some(b.clone()), ..Options::default() };
        assert_eq!(job(&o, &[page("a"), page("b")], 1), b"a\r\n\x0cb\r\n\x1b4\x0c");
        let o = Options { interpoint: true, ..o };
        assert_eq!(job(&o, &[page("a")], 1), b"a\r\n\x0c\x1b4  \r\n\x0c");
        // The separator sheet: the longer form, a blank sheet, the form again.
        let b = Braillo { serial: false, separator: true, ..b };
        let o = Options { interpoint: false, braillo: Some(b.clone()), ..o };
        let mut want = b"a\r\n\x0c".to_vec();
        want.extend(b.start(&o, true));
        want.extend(b"  \r\n\x0c");
        want.extend(b.start(&o, false));
        assert_eq!(job(&o, &[page("a")], 1), want);
    }
}
