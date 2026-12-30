//! The bytes an embossing job sends (re/spec/25-emboss.md section 4): the job start, each copy's sides (pages) line
//! by line through a 128-entry character table, the page ends, and the job end. The pages come in as North American
//! ASCII braille (the program's braille text), one string per line, None for a blank side.

/// North American ASCII braille: the character for each cell, by dot pattern (dot 1 = 1, dot 2 = 2, dot 3 = 4,
/// dot 4 = 8, dot 5 = 16, dot 6 = 32). The published standard order.
pub const NA_CELLS: &[u8; 64] = b" A1B'K2L@CIF/MSP\"E3H9O6R^DJG>NTQ,*5<-U8V.%[$+X!&;:4\\0Z7(_?W]#Y)=";

/// How a line ends (End of line indicator; the Puma encoding has its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnd {
    #[default]
    CrLf,
    Cr,
    Lf,
    Puma,
}

use crate::emboss_braillo::Braillo;

/// Everything a job needs from the embosser setup and model.
#[derive(Debug, Clone)]
pub struct Options {
    /// Cells per line and lines per page of the braille (without the binding margin and the top margin).
    pub cells: u32,
    pub lines: u32,
    /// Blank lines before each page's first line.
    pub top_margin: u32,
    /// Cells of binding margin (the form's cell offset included).
    pub binding: u32,
    pub interpoint: bool,
    /// The paper is a folded booklet.
    pub booklet: bool,
    /// The setup is "automated" (escape codes allowed, the model uses escape codes, or an Index at level 4 or
    /// above): its margins are not reduced by the device margins.
    pub automated: bool,
    /// No left padding at all (Index level 5 and above, an Index booklet at level 4 and above, Thiel advanced).
    pub no_pad: bool,
    /// The embosser's own margins as the Device Settings page gives them: its leftmost cell placement, its rightmost
    /// cell placement (a new setup takes the model's MaximumCells) and its top margin setting.
    pub device_left: u32,
    pub device_right: u32,
    pub device_top: u32,
    /// North American output: letters sent upper case; punctuation sent high (` { | } ~ for @ [ \ ] ^).
    pub letters_upper: bool,
    pub high_punctuation: bool,
    /// Another encoding: the byte sent for each cell.
    pub encoding: Option<[u8; 64]>,
    pub line_end: LineEnd,
    /// End of page indicator, 0 to 6 (section 4d).
    pub end_of_page: u8,
    /// Send the line end after a full line.
    pub eol_on_full_line: bool,
    /// A single-sided job on an embosser set for interpoint with no escape codes to tell it: each side's page end goes
    /// twice, so the back of the sheet stays blank (FUN_1003d7b0).
    pub blank_backs: bool,
    /// Add a blank side to an odd number of interpoint sides.
    pub make_up_sides: bool,
    /// The job start sequence (the driver's, then the custom codes) and the custom end codes.
    pub start: Vec<u8>,
    pub end: Vec<u8>,
    pub control_d: bool,
    pub control_z: bool,
    /// Bytes sent after the job before the output closes.
    pub close_sync: Vec<u8>,
    /// The embosser makes the copies itself: the pages are sent once.
    pub copies_by_embosser: bool,
    /// The Typewriter driver (spec 25 section 21): the job goes as messages (typewriter_job), not as a byte stream.
    pub typewriter: bool,
    /// The lines the form holds (FUN_1001d380) and the setup's PageWrap (its full page choice off): a page that fills
    /// the form gets no page end on an embosser that wraps pages itself.
    pub form_lines: u32,
    pub page_wrap: bool,
    /// What the embosser does with a picture's rows (spec 06 section 9).
    pub graphics: Graphics,
    /// The Braillo driver's own job, page and copy codes.
    pub braillo: Option<Braillo>,
    /// A driver that sends whole pages of its own form.
    pub own: Option<crate::emboss_ink::Own>,
    /// The print between the braille lines, on an embosser that prints it itself; none when it is off.
    pub ink: Option<crate::emboss_ink::Ink>,
    /// The banner side's lines (emboss_banner), embossed once before the first copy.
    pub banner: Option<Vec<String>>,
}

/// The model's picture flags and the driver's picture behaviour (spec 06 section 9, spec 39 section 8). A model with
/// none of the seven flags drops a picture's rows without a word, as the driver this follows does; the lines the
/// formatter left for the picture go out as blank lines or the page end.
#[derive(Debug, Clone, Default)]
pub struct Graphics {
    pub vp: bool,
    pub index20: bool,
    pub index16: bool,
    pub et_medium: bool,
    pub et_high: bool,
    pub braillo_hgap: bool,
    pub braillo_vgap: bool,
    /// The Mountbatten driver: any mode change is {GF}.
    pub mountbatten: bool,
    /// The Index driver at this IndexModel level: 4 and above the ESC DGD resolution form, 6 and above a page with
    /// a picture as dot coordinates.
    pub index_level: Option<u32>,
    /// The Enabling driver (an empty 1.6 mm row's extra byte).
    pub enabling: bool,
    /// What an empty 1.6 mm row is sent as on an Enabling embosser (FUN_1003aaa0): 7F in the North American and the
    /// Italian encoding, a space in the Spanish one, else nothing.
    pub empty_row: Option<u8>,
    /// The setup's Customize (setup+0x3f0, the model's Customize line copied in on a change of model, spec 25
    /// 18.3): for the Index SI form, the low byte the place of the resolution (27 when 0) and byte 1 the count of
    /// places (40 when 0); a low byte of 1 sends the one byte 0x05 instead (the string at 0x1050a00e is 05 00).
    pub customize: u32,
}

impl Graphics {
    pub fn of(model: &crate::embossers::Model, driver: &str, index_level: u32, encoding: &str) -> Graphics {
        Graphics {
            vp: model.flag("VPGraphics"),
            index20: model.flag("Index20Graphics"),
            index16: model.flag("Index16Graphics"),
            et_medium: model.flag("ETMediumResGraphics"),
            et_high: model.flag("ETHighResGraphics"),
            braillo_hgap: model.flag("BrailloHGapGraphics"),
            braillo_vgap: model.flag("BrailloVGapGraphics"),
            mountbatten: driver == "Emb_MountbattenEmbosserDriver",
            index_level: driver.contains("Index").then_some(index_level),
            enabling: driver.contains("Enabling"),
            empty_row: match encoding.to_ascii_lowercase().as_str() {
                "north american english" | "italian" if driver.contains("Enabling") => Some(0x7f),
                "spanish" if driver.contains("Enabling") => Some(b' '),
                _ => None,
            },
            customize: model.number("Customize").map_or(0, |n| n as u32),
        }
    }

    /// Any of the seven model flags (the Generic send line's test).
    pub fn any(&self) -> bool {
        self.vp || self.index20 || self.index16 || self.et_medium || self.et_high || self.braillo_hgap || self.braillo_vgap
    }
}

/// The dot pitch, character width and row height of a line in `mode`, in hundredths of a millimetre
/// (FUN_1003ece0, FUN_1003ebc0, FUN_1003ec50): text 2.5 mm dots in 6.0 mm cells on 10.0 mm lines; a picture row
/// its resolution's pitch, two dots wide and three high.
pub fn dot_geometry(mode: u8) -> (u32, u32, u32) {
    match mode {
        2 => (250, 500, 750),
        4 => (200, 400, 600),
        8 => (160, 320, 480),
        _ => (250, 600, 1000),
    }
}

/// The dots of a side as points (x, y) in hundredths of a millimetre from the first cell's top left: each line's
/// characters as their cells' dots, a picture row placed left, centred or right on the page width
/// (cells - 1) * 6.0 mm + 2.5 mm (the Index dot mode, FUN_1003eda0).
/// INFERENCE: the point order (x, y) inside FUN_1003eda0 (spec 39 STILL UNKNOWN 7).
pub fn side_dots(cells: u32, lines: &[String]) -> Vec<(u32, u32)> {
    dots_of(cells, lines, &dot_geometry, false)
}

/// side_dots with the dot distance, character width and row height that `geometry` gives for each graphics mode (1
/// text). With `whole_lines` the text after a picture starts on a whole line, the first below it.
fn dots_of(cells: u32, lines: &[String], geometry: &dyn Fn(u8) -> (u32, u32, u32), whole_lines: bool) -> Vec<(u32, u32)> {
    let (pitch, cell, line_height) = geometry(1);
    let width = (cells.max(1) - 1) * cell + pitch;
    let mut out = Vec::new();
    let mut y = 0u32;
    for l in lines {
        let (mode, align, row) = crate::picture::read_graphic_line(l).unwrap_or((1, 0, l.as_str()));
        let (pitch, charw, rowh) = geometry(mode);
        if whole_lines && mode == 1 {
            y = y.next_multiple_of(line_height);
        }
        let len = row.chars().count() as u32 * charw;
        let mut x = match align {
            1 => width.saturating_sub(len) / 2,
            2 => width.saturating_sub(len),
            _ => 0,
        };
        for c in row.chars() {
            let bits = if c.is_ascii() { crate::picture::cell_dots(c as u8) } else { 0 };
            for d in 0..6 {
                if bits & (1 << d) != 0 {
                    out.push((x + pitch * (d / 3), y + pitch * (d % 3)));
                }
            }
            x += charw;
        }
        y += rowh;
    }
    out
}

impl Default for Options {
    fn default() -> Self {
        Options {
            cells: 40,
            lines: 25,
            top_margin: 0,
            binding: 0,
            interpoint: false,
            booklet: false,
            automated: false,
            no_pad: false,
            device_left: 0,
            device_right: 0,
            device_top: 0,
            letters_upper: false,
            high_punctuation: false,
            encoding: None,
            line_end: LineEnd::CrLf,
            end_of_page: 0,
            eol_on_full_line: true,
            blank_backs: false,
            make_up_sides: true,
            start: Vec::new(),
            end: Vec::new(),
            control_d: false,
            control_z: false,
            close_sync: Vec::new(),
            copies_by_embosser: false,
            typewriter: false,
            form_lines: 25,
            page_wrap: false,
            graphics: Graphics::default(),
            braillo: None,
            own: None,
            ink: None,
            banner: None,
        }
    }
}

/// The 128-entry table every byte goes through (section 4b): North American output with its letter case and
/// punctuation settings, or each character's cell sent as the chosen encoding's byte. Control codes pass unchanged.
pub fn char_table(o: &Options) -> [u8; 128] {
    let mut t = [0u8; 128];
    for (i, b) in t.iter_mut().enumerate() {
        *b = i as u8;
    }
    match &o.encoding {
        None => {
            for c in b'a'..=b'z' {
                if o.letters_upper {
                    t[c as usize] = c.to_ascii_uppercase();
                }
            }
            for c in b'A'..=b'Z' {
                if !o.letters_upper {
                    t[c as usize] = c.to_ascii_lowercase();
                }
            }
            let pairs = [(b'@', b'`'), (b'[', b'{'), (b'\\', b'|'), (b']', b'}'), (b'^', b'~')];
            for (low, high) in pairs {
                if o.high_punctuation {
                    t[low as usize] = high;
                } else {
                    t[high as usize] = low;
                }
            }
            if !o.high_punctuation {
                t[0x7f] = b'_';
            }
        }
        Some(codes) => {
            for c in 0x20u8..0x80 {
                // 0x60 to 0x7f fold onto 0x40 to 0x5f, as lower case onto upper case.
                let k = if c >= 0x60 { c - 0x20 } else { c };
                if let Some(cell) = NA_CELLS.iter().position(|&n| n == k) {
                    t[c as usize] = codes[cell];
                }
            }
        }
    }
    t
}

/// Custom job codes as the embosser setup takes them: text with <esc> <lf> <ff> <cr> <ctrl-@> <ctrl-A> to
/// <ctrl-Z> <lt> <gt> standing for those bytes. An unknown <...> is sent as written.
pub fn parse_codes(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.extend_from_slice(rest[..start].as_bytes());
        let after = &rest[start..];
        let Some(end) = after.find('>') else {
            out.extend_from_slice(after.as_bytes());
            return out;
        };
        let name = after[1..end].to_ascii_lowercase();
        let byte = match name.as_str() {
            "esc" => Some(0x1b),
            "lf" => Some(0x0a),
            "ff" => Some(0x0c),
            "cr" => Some(0x0d),
            "lt" => Some(b'<'),
            "gt" => Some(b'>'),
            "ctrl-@" => Some(0),
            n => n.strip_prefix("ctrl-").and_then(|l| {
                let b = l.as_bytes();
                (b.len() == 1 && b[0].is_ascii_lowercase()).then(|| b[0] - b'a' + 1)
            }),
        };
        match byte {
            Some(b) => out.push(b),
            None => out.extend_from_slice(after[..=end].as_bytes()),
        }
        rest = &after[end + 1..];
    }
    out.extend_from_slice(rest.as_bytes());
    out
}

struct Writer<'a> {
    o: &'a Options,
    t: [u8; 128],
    out: Vec<u8>,
    /// End of page mode 1: the line end of the last line is held back until another line follows, with the byte that
    /// goes before it, if any.
    held: Option<Option<u8>>,
    /// The lines sent on this side, and the sides of this copy so far with this one (job[0xa0] and job[0xa1]).
    sent: u32,
    opened: u32,
    /// The text sides (all but blank ones made up at the end) of a copy.
    count: u32,
    /// The mode the embosser is in (1 text, 2, 4, 8 a picture's resolution) and whether the Index resolution
    /// command went out (once a job).
    mode: u8,
    index_sent: bool,
    /// Braillo: the kind of the sheet's front page.
    kind: u8,
}

impl Writer<'_> {
    fn byte(&mut self, b: u8) {
        self.out.push(self.t[(b & 0x7f) as usize]);
    }

    fn line_end(&mut self) {
        match self.o.line_end {
            LineEnd::CrLf => {
                self.byte(0x0d);
                self.byte(0x0a);
            }
            LineEnd::Cr => self.byte(0x0d),
            LineEnd::Lf => self.byte(0x0a),
            LineEnd::Puma => self.out.push(0x81),
        }
    }

    fn release(&mut self) {
        if let Some(before) = self.held.take() {
            self.out.extend(before);
            self.line_end();
        }
    }

    /// The end of a line that reaches to `column`: held back in end of page mode 1; else sent, but not after a line
    /// that reaches the rightmost cell when the embosser wraps lines itself. `before` goes just before it.
    fn end_line(&mut self, column: u32, before: Option<u8>) {
        let o = self.o;
        if o.end_of_page == 1 {
            self.held = Some(before);
        } else if column + o.device_left < self.rightmost() || o.eol_on_full_line {
            self.out.extend(before);
            self.line_end();
        }
        self.sent += 1;
    }

    /// The rightmost cell the embosser places: the setup's setting as it is, 0 included (spec A17.1).
    fn rightmost(&self) -> u32 {
        self.o.device_right
    }

    /// The left padding of a line (the Generic driver's send line): none when the job sets no padding; on a
    /// single-sided job (and a booklet the Index does not lay out itself), and on the odd sides of an interpoint job,
    /// the binding margin, less the embosser's own left margin when the setup is not automated; on the even sides of
    /// an interpoint job, nothing when automated, else what is left on the right: rightmost - cells - binding.
    fn pad(&self, odd: bool) -> u32 {
        let o = self.o;
        if o.no_pad {
            return 0;
        }
        let front = if o.automated { o.binding } else { o.binding.saturating_sub(o.device_left) };
        if !(o.interpoint || o.booklet) || odd {
            front
        } else if o.automated {
            0
        } else {
            self.rightmost().saturating_sub(o.cells + o.binding)
        }
    }

    /// One line of a side; `odd` is an odd (front) side.
    fn line(&mut self, text: &str, odd: bool) {
        self.release();
        self.switch(1);
        let pad = self.pad(odd);
        for _ in 0..pad {
            self.byte(b' ');
        }
        let cells: Vec<u8> = text.chars().map(|c| if c.is_ascii() { c as u8 } else { b' ' }).collect();
        // A line is never sent as a bare line end: an empty line with no padding is one space. That is the only
        // padding the line gets; the setup's Pad lines choice is kept with the setup but changes no byte (spec
        // A17.2; INFERENCE: whether a part of the send line not seen tests it is not known).
        if pad + cells.len() as u32 == 0 {
            self.byte(b' ');
        }
        for &c in &cells {
            self.byte(c);
        }
        let len = cells.len() as u32;
        self.end_line(pad + len, None);
    }

    /// The page end code (FUN_1001cd50): a side with no line gets two spaces and a line end first, so the embosser
    /// feeds the sheet.
    fn page_code(&mut self) {
        if self.sent < 1 {
            self.out.extend_from_slice(b"  ");
            self.line_end();
        }
        match self.o.end_of_page {
            2 | 4 => {}
            3 => self.byte(0x0b),
            5 => self.out.push(0x83),
            6 => self.out.push(0x12),
            _ => self.byte(0x0c),
        }
    }

    /// The end of a side (FUN_1003d7b0); `picture` is a side with a picture on it.
    fn page_end(&mut self, picture: bool) {
        self.held = None;
        // A page never ends in a picture's mode.
        self.switch(1);
        let o = self.o;
        let enabling = o.graphics.enabling;
        if matches!(o.end_of_page, 2 | 6) {
            while o.top_margin + self.sent < o.form_lines {
                self.line_end();
                self.sent += 1;
            }
            if o.end_of_page == 6 {
                self.page_code();
            }
        } else if o.page_wrap && o.top_margin + self.sent == o.form_lines && !(enabling && !o.interpoint && picture) {
            // The embosser goes to the next page by itself.
        } else {
            if o.braillo.as_ref().is_some_and(|b| b.serial_after(self.opened, self.count, o)) {
                self.out.extend_from_slice(b"\x1b4");
            }
            if o.interpoint && picture && enabling {
                self.out.extend_from_slice(b"\x1bi@\x1bSA");
            } else {
                // PORT CHOICE: the reference sends no page end after a picture side of an interpoint job on any other
                // embosser either (Braillo apart), which would run the next page on; BrailleCraft sends it.
                self.page_code();
            }
            if o.blank_backs && !o.interpoint {
                if o.braillo.is_some() {
                    self.sent = 0;
                }
                self.page_code();
            }
        }
        self.sent = 0;
    }

    /// A side opened, for the page `kind` (1 text, 2 with a picture, 0 a Braillo separator).
    fn open(&mut self, kind: u8) {
        let o = self.o;
        if o.interpoint && kind > 1 && o.graphics.enabling {
            self.out.extend_from_slice(b"\x1biA\x1bS@");
        }
        // The top margin is blank lines, less the embosser's own top margin setting (the Generic driver's open
        // page).
        for _ in 0..o.top_margin.saturating_sub(o.device_top) {
            self.line_end();
        }
        self.opened += 1;
        self.sent = 0;
    }

    /// One side: page `number` (from 1, 0 a blank side) with its lines.
    fn side(&mut self, page: Option<&[String]>, number: u32, odd: bool) {
        let o = self.o;
        // Trailing blank lines are not sent; a page with no text is a blank side.
        let lines = page.unwrap_or(&[]);
        let lines = &lines[..lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |l| l + 1)];
        let picture = lines.iter().any(|l| crate::picture::read_graphic_line(l).is_some());
        if let Some(b) = &o.braillo {
            return self.braillo_page(b, lines, odd, if picture { 2 } else { 1 });
        }
        self.open(if picture { 2 } else { 1 });
        if picture && o.graphics.index_level.is_some_and(|v| v >= 6) {
            self.dot_side(lines);
            self.sent = 0;
            return;
        }
        self.lines(lines, odd, number);
        if o.graphics.index_level.is_some_and(|v| v >= 6) {
            // From level 6 an Index page always ends in a form feed (FUN_1003eb30).
            self.held = None;
            self.out.push(0x0c);
            self.sent = 0;
            return;
        }
        self.page_end(picture);
    }

    fn lines(&mut self, lines: &[String], odd: bool, number: u32) {
        for (n, l) in lines.iter().enumerate() {
            match crate::picture::read_graphic_line(l) {
                Some((mode, align, row)) => self.graphic(mode, align, row, odd),
                None => self.line(l.trim_end(), odd),
            }
            // The line's print, for an Index that prints it (FUN_1003e5a0).
            if let (Some(ink), Some(side)) = (&self.o.ink, (number as usize).checked_sub(1)) {
                self.out.extend(ink.index_line(side, n));
            }
        }
    }

    /// The mode switch (FUN_1001cef0): nothing when the mode is unchanged. An Index (Index16Graphics or
    /// Index20Graphics) entering a picture sends its resolution once a job (ESC DGD n ; from level 4, else the SI
    /// form with n at place 27 of 40), then ESC 1; leaving it, ESC ]. A Mountbatten sends {GF} at any change. A
    /// VersaPoint, Paragon or ET (VPGraphics or ETMediumResGraphics) sends ESC 1 for 2.5 and 2.0 mm, ESC 6 for 1.6 mm
    /// with ETHighResGraphics (else ESC 1), ESC ] for text. Any other model sends nothing.
    /// The Customize dialog has no field for another place and count of the SI form, so its defaults are used.
    fn switch(&mut self, mode: u8) {
        let g = &self.o.graphics;
        let old = std::mem::replace(&mut self.mode, mode);
        if old == mode {
            return;
        }
        if g.index20 || g.index16 {
            if old < 2 && mode > 1 {
                if !std::mem::replace(&mut self.index_sent, true) {
                    let n = match mode {
                        2 => b'1',
                        4 => b'0',
                        8 => b'2',
                        _ => 0,
                    };
                    if g.index_level.unwrap_or(0) >= 4 {
                        self.out.extend_from_slice(b"\x1bDGD");
                        if n != 0 {
                            self.out.extend_from_slice(&[n, b';']);
                        }
                    } else if g.customize & 0xff == 1 {
                        self.out.push(0x05);
                    } else {
                        // Signed characters, as the driver holds them: a count above 127 gives no places.
                        let count = match (g.customize >> 8) as u8 as i8 { 0 => 40, c => c };
                        let place = match g.customize as u8 as i8 { 0 => 27, p => p };
                        self.out.extend_from_slice(b"\x1b\x0f\x02");
                        for i in 1..=count {
                            if i == place {
                                // "%c," with a 0 resolution character ([lg]) writes a NUL that the next part is
                                // written over: the place is left out.
                                if n != 0 {
                                    self.out.extend_from_slice(&[n, b',']);
                                }
                            } else {
                                self.out.extend_from_slice(b"x,");
                            }
                        }
                        self.out.extend_from_slice(b"\x1b\x0f");
                    }
                }
                self.out.extend_from_slice(b"\x1b1");
            } else if old >= 2 && mode <= 1 {
                self.out.extend_from_slice(b"\x1b]");
            }
        } else if g.vp && g.mountbatten {
            self.out.extend_from_slice(b"{GF}");
        } else if g.vp || g.et_medium {
            self.out.extend_from_slice(match mode {
                2 | 4 => b"\x1b1",
                8 if g.et_high => b"\x1b6",
                8 => b"\x1b1",
                _ => b"\x1b]",
            });
        }
    }

    /// One picture row (the Generic send line with a mode above 1): dropped, nothing sent, when the model has no
    /// picture flag; else the mode switch, the line's padding with the alignment on 1.5 picture characters a cell
    /// added (it may go below none), the row through the character table, and the line end as a text line has it.
    fn graphic(&mut self, mode: u8, align: u8, row: &str, odd: bool) {
        self.release();
        let o = self.o;
        if !o.graphics.any() {
            return;
        }
        self.switch(mode);
        let len = row.chars().count() as i64;
        let avail = i64::from(o.cells) * 3 / 2;
        let pad = i64::from(self.pad(odd))
            + match align {
                1 => (avail - len) / 2,
                2 => avail - len,
                _ => 0,
            };
        for _ in 0..pad.max(0) {
            self.byte(b' ');
        }
        for c in row.chars() {
            self.byte(if c.is_ascii() { c as u8 } else { b' ' });
        }
        // An empty 1.6 mm row on an Enabling embosser gets one byte before its line end (FUN_1003aaa0).
        let before = if mode == 8 && len == 0 { o.graphics.empty_row } else { None };
        self.end_line(pad.max(0) as u32 + len as u32, before);
    }

    /// An Index page with a picture at level 6 and above (FUN_1003eda0, FUN_1003eb30): ESC F, every dot of the page
    /// as "x.xx:y.yy" in millimetres, the first after ';' and the others after a line feed, then ';' and a form feed.
    fn dot_side(&mut self, lines: &[String]) {
        self.out.extend_from_slice(b"\x1bF");
        for (k, (x, y)) in side_dots(self.o.cells, lines).into_iter().enumerate() {
            let sep = if k == 0 { ';' } else { '\n' };
            self.out.extend(format!("{sep}{}.{:02}:{}.{:02}", x / 100, x % 100, y / 100, y % 100).bytes());
        }
        self.out.extend_from_slice(b";\x0c");
    }

    /// A Braillo page of `kind` 1 text, 2 with a picture or 0 the separator sheet (FUN_1002ea10, FUN_1002ed90,
    /// FUN_1002ee80): with signatures, the sheets of the signature that starts here; on a front (or any side of a
    /// single-sided job) of a BrailloHGapGraphics model, the line spacing codes: the setup's for text, else ESC N0
    /// ESC M08. A back side goes the way its front went, as the spacing holds for the sheet.
    fn braillo_page(&mut self, b: &Braillo, lines: &[String], odd: bool, kind: u8) {
        let o = self.o;
        if let Some(sheets) = b.signature_starting(self.opened, self.count, o) {
            self.out.extend(format!("\x1bP{sheets:02}").bytes());
        }
        if self.opened % 2 == 0 || !o.interpoint {
            self.kind = kind;
            if o.graphics.braillo_hgap {
                let codes = if kind == 1 { format!("\x1bN{}\x1bM{:02}", b.double, b.spacing) } else { "\x1bN0\x1bM08".into() };
                self.out.extend(codes.bytes());
            }
        }
        self.open(self.kind);
        if self.kind == 1 {
            self.lines(lines, odd != b.page_1_down, 0);
        } else {
            self.braillo_dots(lines, odd != b.page_1_down);
        }
        self.page_end(self.kind > 1);
    }

    /// The lines of a Braillo page with a picture on it: each
    /// character's dots set in a page bitmap (text 2 dots wide plus the vertical gap, on lines 3 dots plus the
    /// horizontal gap apart; a picture row 2 by 3 dots), then the bitmap cut back into cells, at most 100 a row,
    /// sent as text lines (trailing spaces dropped, an empty row as two spaces, trailing empty rows dropped).
    /// INFERENCE: a gap of 1 dot row between text lines with BrailloHGapGraphics and 1 dot column with
    /// BrailloVGapGraphics (spec 39 section 8.7: the Braillo text lines are 4 dot rows apart).
    fn braillo_dots(&mut self, lines: &[String], odd: bool) {
        let g = &self.o.graphics;
        let (hgap, vgap) = (usize::from(g.braillo_hgap), usize::from(g.braillo_vgap));
        let mut dots: Vec<Vec<bool>> = Vec::new();
        let mut set = |x: usize, y: usize| {
            if dots.len() <= y {
                dots.resize(y + 1, Vec::new());
            }
            if dots[y].len() <= x {
                dots[y].resize(x + 1, false);
            }
            dots[y][x] = true;
        };
        let mut y = 0;
        for l in lines {
            let (picture, row) = match crate::picture::read_graphic_line(l) {
                Some((_, _, row)) => (true, row),
                None => (false, l.as_str()),
            };
            let mut x = 0;
            for c in row.chars() {
                let bits = if c.is_ascii() { crate::picture::cell_dots(c as u8) } else { 0 };
                for d in 0..6 {
                    if bits & (1 << d) != 0 {
                        set(x + d / 3, y + d % 3);
                    }
                }
                x += if picture { 2 } else { 2 + vgap };
            }
            y += if picture { 3 } else { 3 + hgap };
        }
        let mut rows: Vec<String> = (0..dots.len().div_ceil(3))
            .map(|r| {
                let width = (0..3).filter_map(|k| dots.get(3 * r + k)).map(Vec::len).max().unwrap_or(0);
                let cells: String = (0..width.div_ceil(2).min(100))
                    .map(|c| {
                        let on = |dx: usize, dy: usize| dots.get(3 * r + dy).and_then(|row| row.get(2 * c + dx)).copied().unwrap_or(false);
                        let bits = (0..6).filter(|&d| on(d / 3, d % 3)).fold(0u8, |b, d| b | 1 << d);
                        NA_CELLS[bits as usize] as char
                    })
                    .collect();
                let cells = cells.trim_end().to_string();
                if cells.is_empty() { "  ".to_string() } else { cells }
            })
            .collect();
        while rows.last().is_some_and(|r| r.trim().is_empty()) {
            rows.pop();
        }
        for r in &rows {
            self.line(r, odd);
        }
    }

    /// The end of a copy (FUN_1003dc80): an odd side of a job on both sides or on folded sheets gets a blank one,
    /// then a folded sheet with only one half used gets two more; not for a model that makes them up itself. The
    /// blank sides made here are given by themselves, each its own piece.
    fn end_copy(&mut self) -> Vec<Vec<u8>> {
        let o = self.o;
        let mut blanks = Vec::new();
        if o.make_up_sides && (o.interpoint || o.booklet) {
            let mut n = self.opened % 2;
            if o.booklet && (self.opened + n + 1) / 2 % 2 == 1 {
                n += 2;
            }
            for _ in 0..n {
                self.page_code();
                self.opened += 1;
                blanks.push(std::mem::take(&mut self.out));
            }
        }
        blanks
    }
}

/// Which sides one braille pass sends (spec 25 19.2). A manual interpoint embosser takes the fronts on one pass and,
/// after the stack is put back in, the backs on a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sides {
    All,
    Fronts,
    Backs,
}

/// The bytes of a job: `pages` (each a list of lines; None for a blank side) embossed `copies` times.
pub fn job(o: &Options, pages: &[Option<Vec<String>>], copies: u32) -> Vec<u8> {
    job_sides(o, pages, copies, Sides::All)
}

/// The bytes of one braille pass that sends `which` sides. Every side goes through the writer and
/// the bytes of a side the pass does not send are dropped, so the line and page state runs on as in a whole job; the
/// side flag turns over after each side through all the copies (spec 25). The start and end codes are sent
/// on every pass.
pub fn job_sides(o: &Options, pages: &[Option<Vec<String>>], copies: u32, which: Sides) -> Vec<u8> {
    job_pieces(o, pages, copies, which).joined()
}

/// A braille pass in the pieces it is sent in, so the job goes to the embosser a page at a time (the progress
/// window shows each page and the job can be cancelled between pages): the start codes, each side sent with its
/// page number (from 1; a side the pass drops is not listed), and the end codes. Joined, they are `job_sides`.
pub struct JobPieces {
    pub start: Vec<u8>,
    pub sides: Vec<(usize, Vec<u8>)>,
    pub end: Vec<u8>,
}

impl JobPieces {
    /// A job in one piece.
    pub fn whole(job: Vec<u8>) -> JobPieces {
        JobPieces { start: job, sides: Vec::new(), end: Vec::new() }
    }

    pub fn joined(self) -> Vec<u8> {
        let mut out = self.start;
        self.sides.into_iter().for_each(|(_, side)| out.extend(side));
        out.extend(self.end);
        out
    }
}

pub fn job_pieces(o: &Options, pages: &[Option<Vec<String>>], copies: u32, which: Sides) -> JobPieces {
    if let Some(own) = &o.own {
        return own.pieces(o, pages, copies, which);
    }
    let count = pages.len() as u32;
    let mut w = Writer { o, t: char_table(o), out: Vec::new(), held: None, sent: 0, opened: 0, count, mode: 1, index_sent: false, kind: 1 };
    w.out.extend_from_slice(&o.start);
    let start = std::mem::take(&mut w.out);
    let mut out_sides = Vec::new();
    // The order the sides go in: page numbers from 1, 0 a blank side.
    let order_of = |count: u32| -> Vec<u32> {
        match &o.braillo {
            Some(b) => b.order(count, o),
            None => {
                let blank = o.interpoint && count % 2 == 1 && o.make_up_sides;
                (1..=count).chain(blank.then_some(0)).collect()
            }
        }
    };
    let order = order_of(count);
    let copies = if o.copies_by_embosser { 1 } else { copies.max(1) };
    let mut front = true;
    let mut push = |front: &mut bool, number: usize, piece: Vec<u8>| {
        let dropped = match which {
            Sides::All => false,
            Sides::Fronts => !*front,
            Sides::Backs => *front,
        };
        if !dropped {
            out_sides.push((number, piece));
        }
        *front = !*front;
    };
    if let Some(banner) = &o.banner {
        // A copy of its own with one page, on a sheet of its own: with interpoint the back is blank on an embosser that
        // makes up no sides too.
        w.count = 1;
        if let Some(b) = &o.braillo {
            w.out.extend(b.copy_start(1, o));
        }
        let mut order = order_of(1);
        if o.interpoint && order.len() % 2 == 1 {
            order.push(0);
        }
        for (i, &n) in order.iter().enumerate() {
            w.side((n == 1).then_some(banner.as_slice()), 0, i % 2 == 0);
            let piece = std::mem::take(&mut w.out);
            push(&mut front, 0, piece);
        }
        for blank in w.end_copy() {
            push(&mut front, 0, blank);
        }
        w.count = count;
        front = true;
    }
    for _ in 0..copies {
        w.opened = 0;
        w.sent = 0;
        if let Some(b) = &o.braillo {
            w.out.extend(b.copy_start(count, o));
        }
        for (i, &n) in order.iter().enumerate() {
            let page = (n as usize).checked_sub(1).and_then(|n| pages.get(n)).and_then(|p| p.as_deref());
            w.side(page, n, i % 2 == 0);
            let piece = std::mem::take(&mut w.out);
            push(&mut front, n as usize, piece);
        }
        for blank in w.end_copy() {
            push(&mut front, 0, blank);
        }
        if let Some(b) = o.braillo.as_ref().filter(|b| b.separator) {
            // The separator sheet: a blank page of a form a little longer, then the form again (FUN_1002ef60).
            w.out.extend(b.start(o, true));
            let odd = w.opened % 2 == 0;
            w.braillo_page(b, &[], odd, 0);
            let mut piece = std::mem::take(&mut w.out);
            piece.extend(w.end_copy().concat());
            piece.extend(b.start(o, false));
            push(&mut front, 0, piece);
        }
    }
    w.out.extend_from_slice(&o.end);
    if o.control_d {
        w.out.push(0x04);
    }
    if o.control_z {
        w.out.push(0x1a);
    }
    w.out.extend_from_slice(&o.close_sync);
    JobPieces { start, sides: out_sides, end: w.out }
}

/// The status line of the embossing progress window (dialog 28000) for message `msgid`: 28000 "Starting
/// Document", 28002 "Embossing Page %d" with the page number (or the page's label when one is given; page 0 is a
/// blank side), 28004 "Cancelling..."; empty for any other id.
pub fn progress_text(msgid: u32, page: usize, label: Option<&str>) -> String {
    match msgid {
        28000 => crate::tr!("Starting Document"),
        28002 => match label {
            Some(l) => crate::tr!("Embossing Page {}", l),
            None if page == 0 => crate::tr!("Embossing a Blank Side"),
            None => crate::tr!("Embossing Page {}", page),
        },
        28004 => crate::tr!("Cancelling..."),
        _ => String::new(),
    }
}

/// One Typewriter message: 0x00, the command, the line's cells as dot patterns (at most 62), 0xFF (spec 25 21.2).
fn typewriter_message(command: u8, line: &str) -> Vec<u8> {
    let mut m = vec![0x00, command];
    for c in line.chars().take(62) {
        let dots = match c {
            '\u{2800}'..='\u{28ff}' => (c as u32 & 0x3f) as u8,
            // Letters in either case, and the high forms of @ [ \ ] ^ (` { | } ~), are the same cells.
            _ => {
                let c = match c {
                    '`' => '@',
                    '{' => '[',
                    '|' => '\\',
                    '}' => ']',
                    '~' => '^',
                    c => c.to_ascii_uppercase(),
                };
                NA_CELLS.iter().position(|&b| char::from(b) == c).unwrap_or(0) as u8
            }
        };
        m.push(dots);
    }
    m.push(0xff);
    m
}

/// The messages of one braille pass for the Typewriter driver (the EBrailler Cosmo, spec 25 section 21): each is sent
/// as one write, with the status check before it and the answer after it. A side: a blank line for each top margin
/// line less the embosser's own top margin setting (none when that leaves less than one), each line of text (blank
/// lines too, trailing ones left off), then the page end by the End of Page setting: 2, blank lines until three past
/// the form's lines; 4, nothing; else command 10 when the setup does not wrap pages or the page is not full. The
/// lines counted are the top lines (top margin less the setting, which may be below 0) and the lines sent (spec
/// A17.9). No job start bytes; the custom end codes, if any, go as a last message.
pub fn typewriter_job(o: &Options, pages: &[Option<Vec<String>>], copies: u32, which: Sides) -> Vec<Vec<u8>> {
    let blank = || typewriter_message(0x08, "");
    let mut out = Vec::new();
    let copies = copies.max(1);
    let mut front = true;
    let top = o.top_margin as i64 - o.device_top as i64;
    let form_lines = i64::from(o.form_lines);
    let banner = [o.banner.clone(), None];
    let banner = &banner[..if o.banner.is_none() { 0 } else if o.interpoint { 2 } else { 1 }];
    for pages in std::iter::once(banner).chain((0..copies).map(|_| pages)) {
        for page in pages {
            let mut side = Vec::new();
            for _ in 0..top.max(0) {
                side.push(blank());
            }
            // The Typewriter has no picture flag: a picture's rows are dropped.
            let lines: Vec<String> = page.as_deref().unwrap_or(&[]).iter().filter(|l| crate::picture::read_graphic_line(l).is_none()).cloned().collect();
            let last = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |n| n + 1);
            for l in &lines[..last] {
                side.push(typewriter_message(0x08, l.trim_end()));
            }
            let mut used = top + last as i64;
            match o.end_of_page {
                2 => {
                    while used < form_lines + 3 {
                        side.push(blank());
                        used += 1;
                    }
                }
                4 => {}
                _ => {
                    if !o.page_wrap || used < form_lines {
                        side.push(typewriter_message(0x0a, ""));
                    }
                }
            }
            let send = match which {
                Sides::All => true,
                Sides::Fronts => front,
                Sides::Backs => !front,
            };
            if send {
                out.extend(side);
            }
            front = !front;
        }
    }
    if !o.end.is_empty() {
        out.push(o.end.clone());
    }
    out
}

/// The paper a Tiger job is drawn for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TigerSheet {
    /// The form's width and length (tenths of an inch) and the most cells it takes.
    pub width: u32,
    pub length: u32,
    pub cells: u32,
    /// A Columbia or BrailleTrac, which cannot emboss at the top edge: with no top margin its first line stands half
    /// an inch down, with a margin of one line a quarter of an inch.
    pub top_edge: bool,
    /// The Tiger's own settings that no dialog shows (TigerOwn), in hundredths of a millimetre: how far each page is moved
    /// in from the binding edge and down, and how far below the top of its line the print starts.
    pub extra_binding: u32,
    pub extra_top: u32,
    pub ink_shift: i32,
}

/// The settings a Tiger job takes that no dialog shows (FUN_10042010): extra_binding, extra_top and ink_vshift in
/// hundredths of an inch, ink_font_name, and ink_font_size in tenths of a point. The original's braille_font_name and
/// braille_font_size have no counterpart, as the dots are drawn without a font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TigerOwn {
    pub binding: u32,
    pub top: u32,
    pub ink_shift: i32,
    pub face: String,
    pub size: i32,
}

impl TigerOwn {
    /// The section of the settings they are in.
    pub const SECTION: &str = "Embosser\\Tiger";

    /// They are read by `setting`; one that is not set, or no number, is as usual.
    pub fn read(setting: impl Fn(&str) -> Option<String>) -> TigerOwn {
        let number = |key: &str| setting(key).and_then(|v| v.trim().parse::<i32>().ok());
        let extra = |key: &str| number(key).and_then(|n| u32::try_from(n).ok()).unwrap_or(0).min(10_000);
        TigerOwn {
            binding: extra("extra_binding"),
            top: extra("extra_top"),
            ink_shift: number("ink_vshift").unwrap_or(10).clamp(-10_000, 10_000),
            face: setting("ink_font_name").filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "Times New Roman".into()),
            size: number("ink_font_size").unwrap_or(120).clamp(1, 10_000),
        }
    }
}

impl TigerSheet {
    const CELL: u32 = 635;
    const LINE: u32 = 1016;
    /// Where a cell's first dot stands in its cell and line. INFERENCE: from the room the driver leaves for the print,
    /// whose box starts a tenth of an inch down and ends as much below the line.
    const DOT: (u32, u32) = (127, 254);

    /// The place of the first dot of a front and of a back, and of the first line; and how far down every line is moved.
    fn place(&self, o: &Options) -> (u32, u32, u32, u32) {
        // On a back the binding margin is what the page leaves of the form's width.
        let mirrored = (self.cells + o.device_left).saturating_sub(o.cells + o.binding) * Self::CELL;
        let edge = match o.top_margin {
            0 if self.top_edge => 1270,
            1 if self.top_edge => 635,
            _ => 0,
        };
        (
            o.binding.saturating_sub(o.device_left) * Self::CELL + Self::DOT.0 + self.extra_binding,
            (mirrored + Self::DOT.0).saturating_sub(self.extra_binding),
            o.top_margin.saturating_sub(o.device_top) * Self::LINE + Self::DOT.1,
            edge.max(self.extra_top),
        )
    }
}

/// dot_geometry on a Tiger.
fn tiger_geometry(mode: u8) -> (u32, u32, u32) {
    match mode {
        1 => (254, TigerSheet::CELL, TigerSheet::LINE),
        _ => {
            let pitch = dot_geometry(mode).0 * 254 / 250;
            (pitch, 2 * pitch, 3 * pitch)
        }
    }
}

/// The print of a Tiger job's sides (Options::ink), in twips, for a Tiger that prints ink (FUN_10042a00): each run from
/// its cell, against the bottom of a box a line high that starts a tenth of an inch (ink_shift) below the top of its line. No
/// Tiger that prints ink takes folded sheets; those get none.
pub fn tiger_prints(o: &Options, sheet: &TigerSheet, pages: &[Option<Vec<String>>]) -> Vec<Vec<crate::ink::Item>> {
    let Some(ink) = o.ink.as_ref().filter(|_| !o.booklet) else { return Vec::new() };
    let twips = |v: u32| (i64::from(v) * 1440 / 2540) as i32;
    let (binding, mirrored, top, down) = sheet.place(o);
    let top = top + down;
    let shift = (i64::from(sheet.ink_shift - TigerSheet::DOT.1 as i32) * 1440 / 2540) as i32;
    pages
        .iter()
        .enumerate()
        .map(|(n, page)| {
            let left = if o.interpoint && n % 2 == 1 { mirrored } else { binding };
            let mut items = Vec::new();
            let mut y = top;
            for (i, line) in page.as_deref().unwrap_or(&[]).iter().enumerate() {
                let mode = crate::picture::read_graphic_line(line).map_or(1, |g| g.0);
                if mode == 1 {
                    y = top + (y - top).next_multiple_of(TigerSheet::LINE);
                }
                for (at, text) in ink.sides.get(n).and_then(|s| s.get(i)).into_iter().flatten() {
                    // y is the first dot's height.
                    let top = twips(y) + shift;
                    items.push(crate::ink::Item {
                        x: twips(left.saturating_sub(TigerSheet::DOT.0) + *at as u32 * TigerSheet::CELL),
                        top,
                        bottom: top + twips(TigerSheet::LINE),
                        width: sheet.width as i32 * 144,
                        text: text.clone(),
                    });
                }
                y += tiger_geometry(mode).2;
            }
            items
        })
        .collect()
}

/// The sheets of a whole Tiger job, copies and all, with its banner before the first copy: tiger_pages and tiger_prints
/// for `copies` copies.
#[allow(clippy::type_complexity)]
pub fn tiger_job(o: &Options, sheet: &TigerSheet, pages: &[Option<Vec<String>>], copies: u32) -> (Vec<Vec<(u32, u32)>>, Vec<Vec<crate::ink::Item>>) {
    let mut dots = Vec::new();
    if let Some(banner) = &o.banner {
        let mut side = vec![Some(banner.clone())];
        side.extend(o.interpoint.then_some(None));
        dots.extend(tiger_pages(&Options { ink: None, ..o.clone() }, sheet, &side));
    }
    let mut prints = vec![Vec::new(); dots.len()];
    let (page_dots, page_prints) = (tiger_pages(o, sheet, pages), tiger_prints(o, sheet, pages));
    for _ in 0..copies.max(1) {
        dots.extend(page_dots.iter().cloned());
        prints.extend(page_prints.iter().cloned());
        prints.resize_with(dots.len(), Vec::new);
    }
    (dots, prints)
}

/// A Tiger job (spec 06 section 9.6): the Tiger is driven through the system's printer driver, which embosses what
/// is drawn, so each printed side is drawn as its dots, text and pictures alike (no picture flag is looked at), in
/// hundredths of a millimetre from the printable area's top left. A cell is a quarter of an inch wide and a line 0.4
/// inch high (FUN_10043d20, FUN_10043d50). The binding margin is on the left of a front and on the right of a back
/// (FUN_10043d80). A folded sheet takes two pages a side (FUN_10043010): the last page beside the first, and on the
/// back, turned over the short edge and so drawn half a turn round, the second beside the last but one.
/// INFERENCE: the dots of a cell and of a picture on a grid of a tenth of an inch (the driver this follows draws text
/// in its braille font and the picture's characters 20 by 30 device units apart; spec 39 STILL UNKNOWN 8). The text after
/// a picture starts on a whole line (FUN_100433d0), the line the page's layout gives it.
/// PORT CHOICE: a one-sided job on folded sheets puts its pages side by side too, all upright; the driver this
/// follows draws them over each other.
pub fn tiger_pages(o: &Options, sheet: &TigerSheet, pages: &[Option<Vec<String>>]) -> Vec<Vec<(u32, u32)>> {
    const CELL: u32 = TigerSheet::CELL;
    const LINE: u32 = TigerSheet::LINE;
    let (binding, mirrored, from_top, down) = sheet.place(o);
    let top = from_top + down;
    let dots = |n: usize| {
        let lines: &[String] = n.checked_sub(1).and_then(|n| pages.get(n)).and_then(|p| p.as_deref()).unwrap_or(&[]);
        dots_of(o.cells, lines, &tiger_geometry, true)
    };
    if !o.booklet {
        let blank = o.interpoint && pages.len() % 2 == 1 && o.make_up_sides;
        return (1..=pages.len() + usize::from(blank))
            .map(|n| {
                let left = if o.interpoint && n % 2 == 0 { mirrored } else { binding };
                dots(n).into_iter().map(|(x, y)| (x + left, y + top)).collect()
            })
            .collect();
    }
    let half = sheet.width * 254 / 2;
    let whole = pages.len().div_ceil(4) * 4;
    (0..whole / 4)
        .flat_map(|k| {
            let (first, last) = (2 * k + 1, whole - 2 * k);
            // The front: the last page on the left, the first on the right.
            let mut front: Vec<(u32, u32)> = dots(last).into_iter().map(|(x, y)| (x + binding, y + top)).collect();
            front.extend(dots(first).into_iter().map(|(x, y)| (x + binding + half, y + top)));
            // The back as it is read: the second page on the left, the last but one on the right; then half a turn.
            let mut back: Vec<(u32, u32)> = Vec::new();
            for (n, at) in [(first + 1, half), (last - 1, 0)] {
                for (x, y) in dots(n) {
                    if o.interpoint {
                        let x = ((o.cells.max(1) - 1) * CELL + 254).saturating_sub(x);
                        let y = (sheet.length * 254 + 508 + 2 * TigerSheet::DOT.1).saturating_sub(y + from_top + LINE) + down;
                        back.push((x + mirrored + at, y));
                    } else {
                        back.push((x + binding + (half - at), y + top));
                    }
                }
            }
            [front, back]
        })
        .collect()
}

/// What the Index job start is built from (spec 25 section 8.1).
#[derive(Debug, Clone, Default)]
pub struct IndexStart {
    /// The driver level, the setup's Index version number (V1 1, V2 2, V3_early 3, V3 4, V4 5, V5 6; 0 unspecified):
    /// below 4 no parameter string is built.
    pub level: u8,
    /// The form's width and length (tenths of an inch), its largest cells per line, its paper id and whether it is
    /// a folded booklet.
    pub form_width: u32,
    pub form_length: u32,
    pub form_cells: u32,
    pub form_id: String,
    pub booklet: bool,
    /// Width and length are swapped (the model's RotatePaperSizings).
    pub rotated: bool,
    /// The dimensions go out in millimetres (the model's IndexPagemm).
    pub to_mm: bool,
    /// Sideways paper names (_side, _landscape) choose their own double page codes at level 5 and above (the
    /// model's IndexZfold).
    pub sideways_codes: bool,
    /// The alternative double page codes 3 and 5 (the setup's Z-fold).
    pub z_fold: bool,
    /// The 8-dot line spacing (LS100).
    pub eight_dot: bool,
    pub cells: u32,
    pub binding: u32,
    pub lines: u32,
    /// The document's top margin: added to LP at levels 5 and 6; a booklet's TM is one more.
    pub top_margin: u32,
    pub interpoint: bool,
    pub copies: u32,
    /// The model's field list (InitSequence), empty for none.
    pub sequence: String,
}

/// A form dimension as the Index start sends it.
fn index_dimension(v: u32, to_mm: bool) -> u32 {
    if to_mm {
        match (v * 254 + 50) / 100 {
            147 => 148,
            211 => 210,
            419 => 420,
            mm => mm,
        }
    } else if v % 10 == 5 {
        v - 2
    } else {
        v
    }
}

/// The Index parameter fields, in the driver's own order.
pub fn index_fields(s: &IndexStart) -> Vec<String> {
    if !(4..=6).contains(&s.level) {
        return Vec::new();
    }
    let double = s.interpoint;
    let sideways = s.form_id.contains("_side") || s.form_id.contains("_landscape");
    let dp = if s.booklet {
        if !double && s.level >= 5 { '8' } else { '4' }
    } else if s.sideways_codes && s.level >= 5 && sideways {
        if double { '6' } else { '7' }
    } else if s.z_fold {
        if double { '3' } else { '5' }
    } else if double {
        '2'
    } else {
        '1'
    };
    let (w, l) = if s.rotated { (s.form_length, s.form_width) } else { (s.form_width, s.form_length) };
    let (pw, pl) = (index_dimension(w, s.to_mm), index_dimension(l, s.to_mm));
    let mut f = vec![format!("DP{dp}")];
    if s.level == 4 {
        let (im, om, tm) = if s.booklet {
            // The booklet's outer margin is always worked out from the width in millimetres.
            let om = (index_dimension(s.form_width, true) / 12).saturating_sub(2 + s.binding + s.cells);
            (s.binding + 2, om, s.top_margin + 1)
        } else {
            (0, s.form_cells.saturating_sub(s.cells + s.binding), 0)
        };
        f.extend([format!("PW{pw}"), format!("PL{pl}"), format!("IM{im}"), format!("OM{om}"), format!("TM{tm}"), "BM0".into()]);
    } else {
        let ls = if s.eight_dot { 100 } else { 50 };
        f.extend([
            format!("LS{ls}"),
            format!("CH{}", s.cells),
            format!("BI{}", s.binding),
            format!("LP{}", s.lines + s.top_margin),
            "TM0".into(),
        ]);
    }
    if s.copies > 1 {
        f.push(format!("MC{}", s.copies));
    }
    f
}

/// The Index job start: ESC D, the fields separated by commas, and a semicolon (spec A17.3). The built fields and
/// the model's field list are each split at the commas; the fields go out in the list's order. A field of the list
/// with nothing after its first two characters (a bare name) takes the built field whose first two characters are
/// the same, the last one if more than one is; a bare name with no built field is sent as written; any other field
/// is sent as written. Fields MC and MC1 are never sent. A model with no field list sends "BT0" and then the built
/// fields (INFERENCE: its list is taken to be "BT0," and the built list).
pub fn index_start(s: &IndexStart) -> Vec<u8> {
    let built = index_fields(s);
    if built.is_empty() {
        return Vec::new();
    }
    let first_two = |f: &str| f.chars().take(2).collect::<String>();
    let fields: Vec<String> = if s.sequence.trim().is_empty() {
        std::iter::once("BT0".to_string()).chain(built).collect()
    } else {
        s.sequence
            .split(',')
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .map(|f| {
                if f.chars().count() <= 2 {
                    built.iter().rev().find(|b| first_two(b) == first_two(f)).cloned().unwrap_or_else(|| f.to_string())
                } else {
                    f.to_string()
                }
            })
            .collect()
    };
    let fields: Vec<&String> = fields.iter().filter(|f| *f != "MC" && *f != "MC1").collect();
    if fields.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0x1b, b'D'];
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push(b',');
        }
        out.extend_from_slice(f.as_bytes());
    }
    out.push(b';');
    out
}

/// What the Enabling job start is built from (spec 25 section 8.2).
#[derive(Debug, Clone, Default)]
pub struct EnablingStart {
    /// The start of a braille pass (the whole set); false only to choose the side again after a graphic, which
    /// sends again the codes that do not need a pass start, and the side (spec A17.4).
    pub full: bool,
    /// The ESC i argument.
    pub side: u8,
    /// The setup's Seek Top of Form.
    pub seek_top_of_form: bool,
    /// Escape codes allowed and the setup's Manage ET Speaks; and its Leave ET Speaks On.
    pub voice: bool,
    pub voice_on: bool,
    /// TranSend SE interline: an ink printer named and interline print on.
    pub dot_table: bool,
    /// TranSend SE large interline font: TranSend SE interline with the Large Interline font size.
    pub eight_dot: bool,
    /// The model's CanDoInterpoint (perforation skip and the interpoint side choice), and interpoint itself.
    pub perforation_skip: bool,
    pub interpoint: bool,
    /// The model's LabellerROM.
    pub label_mode: bool,
    /// Form length (tenths of an inch), lines per page, cells and binding margin.
    pub form_length: u32,
    pub lines: u32,
    pub cells: u32,
    pub binding: u32,
    /// The setup's custom start codes when it uses them, as typed (<esc> and the like); a <Tag> in them takes that
    /// code's place.
    pub init: String,
}

/// The Enabling job start: each code in the driver's order, sent when its condition holds, or put in place of its
/// <Tag> where the init string holds that tag (whether or not its condition holds); then the init string, its
/// named bytes turned into those bytes.
pub fn enabling_start(e: &EnablingStart) -> Vec<u8> {
    const ESC: u8 = 0x1b;
    let pick = |on: bool, a: u8, b: u8| if on { b } else { a };
    // An unknown <...> such as a tag comes through parse_codes as written, so the tags are found in its bytes.
    let mut init = parse_codes(&e.init);
    let mut out = Vec::new();
    let items: [(&str, bool, Vec<u8>); 18] = [
        ("SeekTOF", e.full && e.seek_top_of_form, vec![ESC, b'g']),
        ("VoiceOff", e.full && e.voice, vec![ESC, b'X', b'@']),
        ("BrailleMode", e.full, vec![ESC, b'K', pick(e.eight_dot, b'@', b'A')]),
        ("IgnoreDot7And8", e.dot_table, vec![ESC, pick(e.eight_dot, b'[', b'2')]),
        ("WordWrap", true, vec![ESC, b'W', b'@']),
        ("HotZone", true, vec![ESC, b'H', b'@']),
        ("ASCII", true, vec![ESC, b'&', b'@']),
        ("PerfSkip", e.full && e.perforation_skip, vec![ESC, b'S', pick(e.interpoint, b'@', b'A')]),
        ("LabelMode", e.full && e.label_mode, vec![ESC, b'j', b'A']),
        ("DBSMode", e.dot_table, vec![ESC, b's', b'@']),
        ("FormLength", true, vec![ESC, b'T', (e.form_length / 10 + 0x40) as u8]),
        ("LinesPerPage", true, vec![ESC, b'Q', (e.lines + 0x40) as u8]),
        ("LeftMargin", true, vec![ESC, b'L', b'A']),
        ("RightMargin", true, vec![ESC, b'R', (e.cells + e.binding + 0x40) as u8]),
        ("Interpoint", e.full && e.perforation_skip, vec![ESC, b'i', e.side]),
        ("SideSelection", !e.full, vec![ESC, b'i', e.side]),
        ("VoiceOff", e.full && e.voice && !e.voice_on, vec![ESC, b'X', b'@']),
        ("VoiceOn", e.full && e.voice && e.voice_on, vec![ESC, b'X', b'A']),
    ];
    for (tag, send, code) in items {
        let tag = format!("<{tag}>").into_bytes();
        if let Some(at) = init.windows(tag.len()).position(|w| w == tag.as_slice()) {
            init.splice(at..at + tag.len(), code);
        } else if send {
            out.extend_from_slice(&code);
        }
    }
    out.extend_from_slice(&init);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typewriter_messages() {
        let o = Options { typewriter: true, form_lines: 26, page_wrap: true, top_margin: 1, ..Options::default() };
        let pages = vec![Some(vec!["ab".to_string(), "`".to_string(), String::new()])];
        let m = typewriter_job(&o, &pages, 1, Sides::All);
        assert_eq!(
            m,
            vec![
                vec![0x00, 0x08, 0xff],             // top margin: a blank line
                vec![0x00, 0x08, 0x01, 0x03, 0xff], // a = dot 1, b = dots 1 2
                vec![0x00, 0x08, 0x08, 0xff],       // ` (high @) = dot 4
                vec![0x00, 0x0a, 0xff],             // a page not full: command 10
            ]
        );
        // A full page on a model that wraps pages gets no command 10; End of Page 2 fills to three past the form.
        let full = vec![Some(vec!["a".to_string(); 25])];
        assert_eq!(typewriter_job(&o, &full, 1, Sides::All).len(), 26);
        let fill = Options { end_of_page: 2, ..o.clone() };
        assert_eq!(typewriter_job(&fill, &full, 1, Sides::All).len(), 29);
    }

    #[test]
    fn typewriter_top_lines_and_setup_page_wrap() {
        let blank = vec![0x00, 0x08, 0xff];
        let pages = vec![Some(vec!["a".to_string()])];
        // The embosser's own top margin setting comes off the top lines.
        let o = Options { typewriter: true, form_lines: 26, top_margin: 1, device_top: 1, ..Options::default() };
        assert_ne!(typewriter_job(&o, &pages, 1, Sides::All)[0], blank);
        let o = Options { top_margin: 2, ..o };
        let m = typewriter_job(&o, &pages, 1, Sides::All);
        assert_eq!((m[0].clone(), m[1].clone()), (blank, vec![0x00, 0x08, 0x01, 0xff]));
        // A setup that does not wrap pages ends a full page with command 10 too.
        let full = vec![Some(vec!["a".to_string(); 26])];
        let o = Options { top_margin: 0, device_top: 0, page_wrap: false, ..o };
        assert_eq!(typewriter_job(&o, &full, 1, Sides::All).last(), Some(&vec![0x00, 0x0a, 0xff]));
    }

    #[test]
    fn rightmost_cell_setting_decides_the_line_end() {
        let forty = "A".repeat(40);
        let o = Options { cells: 40, binding: 0, device_right: 42, eol_on_full_line: false, ..Options::default() };
        let mut want = b"a".repeat(40);
        want.extend_from_slice(b"\r\n\x0c");
        assert_eq!(job(&o, &[page(&[&forty])], 1), want);
        // At the rightmost cell the line end is left off.
        let at = Options { device_right: 40, ..o.clone() };
        let mut want = b"a".repeat(40);
        want.push(0x0c);
        assert_eq!(job(&at, &[page(&[&forty])], 1), want);
        // A setting of 0 leaves it off every line.
        let zero = Options { device_right: 0, ..o };
        assert_eq!(job(&zero, &[page(&["A"])], 1), vec![0x61, 0x0c]);
    }

    #[test]
    fn index_fields_merge_with_the_model_list() {
        let v3 = IndexStart {
            level: 4,
            form_width: 115,
            form_length: 110,
            form_cells: 42,
            form_id: "11_w".into(),
            to_mm: true,
            cells: 40,
            lines: 25,
            copies: 1,
            sequence: "BT0,DP,XY,MC".into(),
            ..IndexStart::default()
        };
        // A bare name with no built field is sent as written; MC is never sent.
        assert_eq!(index_start(&v3), esc_d(b"BT0,DP1,XY;"));
        let none = IndexStart { copies: 2, interpoint: true, sequence: String::new(), ..v3 };
        assert_eq!(index_start(&none), esc_d(b"BT0,DP2,PW292,PL279,IM0,OM2,TM0,BM0,MC2;"));
    }

    #[test]
    fn enabling_ink_interline_codes() {
        let e = EnablingStart {
            full: true,
            dot_table: true,
            form_length: 110,
            lines: 25,
            cells: 40,
            binding: 2,
            ..EnablingStart::default()
        };
        let want: Vec<u8> = [
            &b"\x1bK@"[..],
            b"\x1b[",
            b"\x1bW@",
            b"\x1bH@",
            b"\x1b&@",
            b"\x1bs@",
            b"\x1bTK",
            b"\x1bQY",
            b"\x1bLA",
            b"\x1bRj",
        ]
        .concat();
        assert_eq!(enabling_start(&e), want);
    }

    #[test]
    fn enabling_custom_start_takes_the_tag_codes() {
        let e = EnablingStart {
            full: true,
            form_length: 110,
            lines: 25,
            cells: 40,
            binding: 2,
            init: "<FormLength><esc>Z".into(),
            ..EnablingStart::default()
        };
        let out = enabling_start(&e);
        assert_eq!(out, b"\x1bK@\x1bW@\x1bH@\x1b&@\x1bQY\x1bLA\x1bRj\x1bTK\x1bZ".to_vec());
        assert!(out.ends_with(&[0x1b, 0x54, 0x4b, 0x1b, 0x5a]));
    }

    #[test]
    fn progress_texts() {
        assert_eq!(progress_text(28000, 1, None), "Starting Document");
        assert_eq!(progress_text(28002, 3, None), "Embossing Page 3");
        assert_eq!(progress_text(28002, 3, Some("c4")), "Embossing Page c4");
        assert_eq!(progress_text(28002, 0, None), "Embossing a Blank Side");
        assert_eq!(progress_text(28004, 3, None), "Cancelling...");
        assert_eq!(progress_text(28001, 3, None), "");
    }

    #[test]
    fn pieces_join_to_the_job() {
        let page = |t: &str| Some(vec![t.to_string(), String::new()]);
        let pages = vec![page("ab"), None, page("cd"), page("ef"), page("")];
        for o in [
            Options::default(),
            Options { interpoint: true, make_up_sides: true, ..Options::default() },
            Options { end_of_page: 6, control_d: true, ..Options::default() },
        ] {
            for which in [Sides::All, Sides::Fronts, Sides::Backs] {
                let p = job_pieces(&o, &pages, 2, which);
                let mut joined = p.start.clone();
                for (_, s) in &p.sides {
                    joined.extend(s);
                }
                joined.extend(&p.end);
                assert_eq!(joined, job_sides(&o, &pages, 2, which), "{which:?}");
            }
        }
        let p = job_pieces(&Options::default(), &pages, 1, Sides::All);
        assert_eq!(p.sides.iter().map(|s| s.0).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
    }

    /// ESC D and the Index fields after it.
    fn esc_d(fields: &[u8]) -> Vec<u8> {
        let mut v = vec![0x1b, b'D'];
        v.extend_from_slice(fields);
        v
    }

    #[test]
    fn index_start_levels() {
        // V3 (level 4) on 11.5 by 11 inch paper, 40 cells of 42, single sided, with the model's field list.
        let v3 = IndexStart {
            level: 4,
            form_width: 115,
            form_length: 110,
            form_cells: 42,
            form_id: "11_w".into(),
            to_mm: true,
            cells: 40,
            lines: 25,
            copies: 1,
            sequence: "BT0,DP,PW,PL,IM,OM,TM,BM,MC".into(),
            ..IndexStart::default()
        };
        assert_eq!(index_start(&v3), esc_d(b"BT0,DP1,PW292,PL279,IM0,OM2,TM0,BM0;"));
        // Two copies add MC2; interpoint is DP2; without a field list "BT0" and the built order are sent.
        let two = IndexStart { copies: 2, interpoint: true, sequence: String::new(), ..v3.clone() };
        assert_eq!(index_start(&two), esc_d(b"BT0,DP2,PW292,PL279,IM0,OM2,TM0,BM0,MC2;"));
        // V5 (level 6): line spacing, cells, binding, lines; LS50 written in the list is sent as written.
        let v5 = IndexStart { level: 6, binding: 2, sequence: "BT0,TD0,PN0,DP,LS50,TM,BI,CH,LP,MC".into(), ..v3.clone() };
        assert_eq!(index_start(&v5), esc_d(b"BT0,TD0,PN0,DP1,LS50,TM0,BI2,CH40,LP25;"));
        // A booklet single sided at level 5 is DP8; V1 and V2 build nothing.
        assert_eq!(index_fields(&IndexStart { booklet: true, ..v5.clone() })[0], "DP8");
        assert!(index_start(&IndexStart { level: 3, ..v3 }).is_empty());
        // Millimetre fixes and the tenths rule.
        assert_eq!((index_dimension(58, true), index_dimension(83, true), index_dimension(165, true)), (148, 210, 420));
        assert_eq!((index_dimension(115, false), index_dimension(110, false)), (113, 110));
    }

    #[test]
    fn enabling_start_codes() {
        let e = EnablingStart { full: true, form_length: 110, lines: 25, cells: 40, binding: 2, ..EnablingStart::default() };
        let out = enabling_start(&e);
        assert_eq!(out, b"\x1bK@\x1bW@\x1bH@\x1b&@\x1bTK\x1bQY\x1bLA\x1bRj".to_vec());
        // A tag in the init string takes its code's place there; a later copy only chooses the side.
        let tagged = EnablingStart { init: "<FormLength>!".into(), ..e.clone() };
        assert_eq!(enabling_start(&tagged), b"\x1bK@\x1bW@\x1bH@\x1b&@\x1bQY\x1bLA\x1bRj\x1bTK!".to_vec());
        let later = EnablingStart { full: false, side: b'A', ..e };
        assert!(enabling_start(&later).ends_with(b"\x1biA"));
    }

    fn picture_page(rows: &[(u8, u8, &str)]) -> Vec<Option<Vec<String>>> {
        vec![Some(rows.iter().map(|&(m, a, r)| crate::picture::graphic_line(m, a, r)).chain(["ab".to_string()]).collect())]
    }

    #[test]
    fn graphics_encoders() {
        let o = |g: Graphics| Options { cells: 4, graphics: g, ..Options::default() };
        // VersaPoint (VPGraphics): ESC 1, the row centred on 1.5 picture characters a cell ((6 - 3) / 2 = 1 space),
        // ESC ] before the next text line.
        let vp = job(&o(Graphics { vp: true, ..Graphics::default() }), &picture_page(&[(2, 1, "ab ")]), 1);
        assert_eq!(vp, b"\x1b1 ab \r\n\x1b]ab\r\n\x0c");
        // ET with ETHighResGraphics: ESC 6 for a 1.6 mm row; right aligned (6 - 2 = 4 spaces).
        let et = job(&o(Graphics { et_medium: true, et_high: true, ..Graphics::default() }), &picture_page(&[(8, 2, "ab")]), 1);
        assert!(et.starts_with(b"\x1b6    ab\r\n\x1b]"));
        // Index below level 4: the SI form with the resolution at place 27 of 40, once a job, then ESC 1.
        let mut si = b"\x1b\x0f\x02".to_vec();
        for i in 1..=40 {
            si.extend_from_slice(if i == 27 { b"1," } else { b"x," });
        }
        si.extend_from_slice(b"\x1b\x0f\x1b1");
        assert_eq!(si.len(), 87);
        let index = |level| Graphics { vp: true, index20: true, index16: true, index_level: Some(level), ..Graphics::default() };
        let two = vec![picture_page(&[(2, 0, "a")])[0].clone(), picture_page(&[(2, 0, "a")])[0].clone()];
        let v2 = job(&o(index(2)), &two, 1);
        assert!(v2.starts_with(&si));
        assert_eq!(v2.windows(si.len()).filter(|w| *w == &si[..]).count(), 1);
        assert_eq!(v2.windows(2).filter(|w| *w == b"\x1b1").count(), 2);
        // Customize: place 2 of 3; a low byte of 1, the one byte 0x05.
        let custom = |c| Graphics { customize: c, ..index(2) };
        assert!(job(&o(custom(0x0302)), &two, 1).starts_with(b"\x1b\x0f\x02x,1,x,\x1b\x0f\x1b1a"));
        assert!(job(&o(custom(1)), &two, 1).starts_with(b"\x05\x1b1a"));
        // Index at levels 4 and 5: ESC DGD 1 ; then ESC 1.
        assert!(job(&o(index(4)), &two, 1).starts_with(b"\x1bDGD1;\x1b1a\r\n\x1b]"));
        // Mountbatten: {GF} at each change.
        let mb = job(&o(Graphics { vp: true, mountbatten: true, ..Graphics::default() }), &picture_page(&[(2, 0, "a")]), 1);
        assert_eq!(mb, b"{GF}a\r\n{GF}ab\r\n\x0c");
        // No picture flag: the rows are dropped with nothing sent.
        assert_eq!(job(&o(Graphics::default()), &picture_page(&[(2, 0, "a")]), 1), b"ab\r\n\x0c");
        // Index at level 6: the page as dots, ESC F, ";x:y" then "\nx:y", then ";" and a form feed.
        let dots = job(&o(index(6)), &picture_page(&[(2, 0, "a")]), 1);
        assert_eq!(dots, b"\x1bF;0.00:0.00\n0.00:7.50\n6.00:7.50\n6.00:10.00;\x0c");
        // Braillo: ESC N0 ESC M08, then the page bitmap cut back into cells: the row "a" (dot 1 at 0,0) and the text
        // "ab" a dot row lower (dots 1 at 3, 1-2 at 3..4 of the second cell), cut on 3-dot rows.
        let br = job(&Options { braillo: Some(Braillo::default()), ..o(Graphics { braillo_hgap: true, ..Graphics::default() }) }, &picture_page(&[(2, 0, "a")]), 1);
        assert_eq!(br, b"\x1bN0\x1bM08a\r\nab\r\n\x0c");
    }

    #[test]
    fn tiger_sides() {
        let sheet = TigerSheet { width: 85, length: 110, cells: 34, top_edge: false, extra_binding: 0, extra_top: 0, ink_shift: 254 };
        let o = Options { cells: 30, binding: 1, booklet: false, interpoint: false, make_up_sides: true, ..Options::default() };
        let pages = |n: usize| vec![Some(vec!["a".to_string(), "l".into()]); n];
        // The picture's rows, then the text: a cell to the left of it as binding margin.
        assert_eq!(tiger_pages(&o, &sheet, &picture_page(&[(2, 0, "a")]))[0][0], (635 + 127, 254));
        // The text after two rows of a picture, 15.24 mm high, starts on the third line.
        let after = tiger_pages(&o, &sheet, &picture_page(&[(2, 0, "a"), (2, 0, "a")]));
        assert_eq!(after[0][1..3], [(762, 254 + 762), (762, 254 + 2 * 1016)]);
        // Dot 1 of "a", then dots 1, 2 and 3 of "l" a line lower.
        let one = tiger_pages(&o, &sheet, &pages(2));
        assert_eq!(one[0], [(762, 254), (762, 1270), (762, 1524), (762, 1778)]);
        assert_eq!(one[1], one[0]);
        // Both sides: the binding margin on the right of a back, and an odd job made up to whole sheets.
        let both = tiger_pages(&Options { interpoint: true, ..o.clone() }, &sheet, &pages(3));
        assert_eq!((both.len(), both[0][0], both[1][0], both[2][0], both[3].len()), (4, (762, 254), (3 * 635 + 127, 254), (762, 254), 0));
        // The print of a line, from its cell, a tenth of an inch below the line's top and against the bottom.
        let ink = crate::emboss_ink::Ink { sides: vec![vec![vec![], vec![(2, "cat".into())]]], drawn: Vec::new() };
        let prints = tiger_prints(&Options { ink: Some(ink), ..o.clone() }, &sheet, &pages(2));
        assert_eq!((prints[0].len(), prints[0][0].x, prints[0][0].top, prints[0][0].bottom, prints[1].len()), (1, 1080, 720, 1296, 0));
        // The top edge a Columbia cannot reach.
        let columbia = TigerSheet { top_edge: true, ..sheet };
        assert_eq!(tiger_pages(&o, &columbia, &pages(1))[0][0], (762, 1524));
        assert_eq!(tiger_pages(&Options { top_margin: 1, ..o.clone() }, &columbia, &pages(1))[0][0], (762, 1905));
        // A folded sheet, 32 cells a page: 4 and 1 on the front; 2 and 3 on the back, half a turn round.
        // The settings no dialog shows: a tenth of an inch in from the binding, on fronts and backs, and down.
        let own = TigerOwn::read(|k| Some(match k { "extra_binding" | "extra_top" => "10", "ink_vshift" => "20", _ => "x" }.to_string()));
        assert_eq!((own.binding, own.top, own.ink_shift, own.size), (10, 10, 20, 120));
        assert_eq!(TigerOwn::read(|_| Some("-1".into())).binding, 0);
        let moved = TigerSheet { extra_binding: 254, extra_top: 254, ..sheet };
        let both = Options { interpoint: true, ..o.clone() };
        let at = |s: &TigerSheet, n: usize| tiger_pages(&both, s, &pages(2))[n][0];
        assert_eq!((at(&moved, 0).0 - at(&sheet, 0).0, at(&moved, 0).1 - at(&sheet, 0).1), (254, 254));
        assert_eq!((at(&sheet, 1).0 - at(&moved, 1).0, at(&moved, 1).1 - at(&sheet, 1).1), (254, 254));
        let folded = TigerSheet { width: 170, cells: 32, ..sheet };
        let named: Vec<Option<Vec<String>>> = (1..=4).map(|n| Some(vec![" ".repeat(n) + "a"])).collect();
        let f = tiger_pages(&Options { booklet: true, interpoint: true, ..o.clone() }, &folded, &named);
        let half = 170 * 254 / 2;
        assert_eq!(f[0], [(635 * 5 + 127, 254), (half + 635 * 2 + 127, 254)]);
        let turned = |cell: u32| 127 + 635 + 29 * 635 + 254 - 635 * cell;
        assert_eq!(f[1], [(half + turned(2), 110 * 254 + 254 + 508 - 1016), (turned(3), 110 * 254 + 254 + 508 - 1016)]);
        // One side only: all upright, still side by side.
        let f = tiger_pages(&Options { booklet: true, ..o }, &folded, &named);
        assert_eq!(f[1], [(635 * 3 + 127, 254), (half + 635 * 4 + 127, 254)]);
    }

    fn page(lines: &[&str]) -> Option<Vec<String>> {
        Some(lines.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn table_cases_and_punctuation() {
        let o = Options::default();
        let t = char_table(&o);
        assert_eq!((t[b'A' as usize], t[b'a' as usize], t[b'`' as usize], t[b'{' as usize], t[0x0c]), (b'a', b'a', b'@', b'[', 0x0c));
        let t = char_table(&Options { letters_upper: true, high_punctuation: true, ..o.clone() });
        assert_eq!((t[b'a' as usize], t[b'@' as usize], t[b']' as usize]), (b'A', b'`', b'}'));
        // Another encoding: each character's cell, as that encoding's byte (here the cell value plus 0x80).
        let mut codes = [0u8; 64];
        for (i, c) in codes.iter_mut().enumerate() {
            *c = 0x80 + i as u8;
        }
        let t = char_table(&Options { encoding: Some(codes), ..o });
        assert_eq!((t[b' ' as usize], t[b'A' as usize], t[b'a' as usize], t[b'=' as usize]), (0x80, 0x81, 0x81, 0x80 + 63));
    }

    #[test]
    fn codes_with_names() {
        assert_eq!(parse_codes("<esc>A<ctrl-z><lt>x<gt><bad>"), vec![0x1b, b'A', 0x1a, b'<', b'x', b'>', b'<', b'b', b'a', b'd', b'>']);
    }

    #[test]
    fn plain_job() {
        let o = Options { cells: 10, lines: 3, binding: 2, ..Options::default() };
        let out = job(&o, &[page(&["AB", "", "C", ""])], 1);
        // A blank line is padded like any other; with no padding it is one space, never a bare line end.
        assert_eq!(out, b"  ab\r\n  \r\n  c\r\n\x0c".to_vec());
        let none = Options { no_pad: true, ..o.clone() };
        assert_eq!(job(&none, &[page(&["A", "", "B"])], 1), b"a\r\n \r\nb\r\n\x0c".to_vec());
        // Not automated: the embosser's own left margin comes off the binding; its top margin off the top lines.
        let device = Options { device_left: 1, top_margin: 2, device_top: 1, ..o.clone() };
        assert_eq!(job(&device, &[page(&["A"])], 1), b"\r\n a\r\n\x0c".to_vec());
        // Two copies send the pages twice; Control-Z and closing bytes end the job.
        let o2 = Options { control_z: true, close_sync: vec![0, 0], ..o.clone() };
        assert_eq!(job(&o2, &[page(&["A"])], 2), b"  a\r\n\x0c  a\r\n\x0c\x1a\x00\x00".to_vec());
    }

    #[test]
    fn interpoint_sides() {
        let o = Options { cells: 10, lines: 3, binding: 1, interpoint: true, ..Options::default() };
        // Three pages: the back side has no binding margin padding, and a blank side makes up the last sheet.
        let out = job(&o, &[page(&["A"]), page(&["B"]), page(&["C"])], 1);
        assert_eq!(out, b" a\r\n\x0cb\r\n\x0c c\r\n\x0c  \r\n\x0c".to_vec());
    }

    #[test]
    fn manual_interpoint_passes() {
        let o = Options { cells: 10, lines: 3, binding: 1, interpoint: true, start: b"S".to_vec(), end: b"E".to_vec(), ..Options::default() };
        let pages = [page(&["A"]), page(&["B"]), page(&["C"])];
        // The first pass sends the fronts, the second the backs with the makeup side; start and end codes on both.
        assert_eq!(job_sides(&o, &pages, 1, Sides::Fronts), b"S a\r\n\x0c c\r\n\x0cE".to_vec());
        assert_eq!(job_sides(&o, &pages, 1, Sides::Backs), b"Sb\r\n\x0c  \r\n\x0cE".to_vec());
        // With no makeup side the flag runs on through the copies: copy 2 starts on a back.
        let o = Options { make_up_sides: false, ..o };
        assert_eq!(job_sides(&o, &pages, 2, Sides::Fronts), b"S a\r\n\x0c c\r\n\x0cb\r\n\x0cE".to_vec());
        assert_eq!(job_sides(&o, &pages, 2, Sides::Backs), b"Sb\r\n\x0c a\r\n\x0c c\r\n\x0cE".to_vec());
        // A line end held back by end of page mode 1 goes with the side it belongs to.
        let o = Options { end_of_page: 1, make_up_sides: true, ..o };
        assert_eq!(job_sides(&o, &[page(&["A"]), page(&["B"])], 1, Sides::Backs), b"Sb\x0cE".to_vec());
    }

    #[test]
    fn full_lines_and_page_end_modes() {
        let base = Options { cells: 2, lines: 2, form_lines: 2, device_right: 2, ..Options::default() };
        // A full line without the line end; a page that fills the form without the page end, the top margin counted.
        let o = Options { eol_on_full_line: false, page_wrap: true, ..base.clone() };
        assert_eq!(job(&o, &[page(&["AB", "C"])], 1), b"abc\r\n".to_vec());
        assert_eq!(job(&Options { top_margin: 1, ..o.clone() }, &[page(&["C"])], 1), b"\r\nc\r\n".to_vec());
        // A page that fills the document's lines and not the form's keeps its page end.
        assert_eq!(job(&Options { form_lines: 3, ..o }, &[page(&["AB", "C"])], 1), b"abc\r\n\x0c".to_vec());
        // Mode 1: no line end before the form feed; a full line's too waits for the next line.
        let o = Options { end_of_page: 1, ..base.clone() };
        assert_eq!(job(&o, &[page(&["A", "B"])], 1), b"a\r\nb\x0c".to_vec());
        assert_eq!(job(&Options { eol_on_full_line: false, ..o }, &[page(&["AB", "B"])], 1), b"ab\r\nb\x0c".to_vec());
        // Mode 2: line ends to the form's length, no form feed; a blank side is only line ends.
        let o = Options { end_of_page: 2, form_lines: 3, ..base.clone() };
        assert_eq!(job(&o, &[page(&["A"])], 1), b"a\r\n\r\n\r\n".to_vec());
        assert_eq!(job(&o, &[None], 1), b"\r\n\r\n\r\n".to_vec());
        // Mode 3 Control-K; mode 5 the Puma byte with the Puma line end.
        assert_eq!(job(&Options { end_of_page: 3, ..base.clone() }, &[page(&["A"])], 1), b"a\r\n\x0b".to_vec());
        let o = Options { end_of_page: 5, line_end: LineEnd::Puma, ..base.clone() };
        assert_eq!(job(&o, &[page(&["A"])], 1), b"a\x81\x83".to_vec());
        // Mode 6: Control-R after the padded page.
        let o = Options { end_of_page: 6, ..base };
        assert_eq!(job(&o, &[page(&["A"])], 1), b"a\r\n\r\n\x12".to_vec());
    }

    #[test]
    fn backs_left_blank_and_folded_sheets_filled() {
        // One side of an embosser set for interpoint: the page end twice, and a blank side's two spaces with each.
        let o = Options { blank_backs: true, ..Options::default() };
        assert_eq!(job(&o, &[page(&["A"]), None], 1), b"a\r\n\x0c\x0c  \r\n\x0c  \r\n\x0c".to_vec());
        // Folded sheets: a copy ends on a whole sheet, four sides.
        let o = Options { booklet: true, ..Options::default() };
        let blanks = |n: usize| job(&o, &vec![page(&["A"]); n], 1).windows(5).filter(|w| w == b"  \r\n\x0c").count();
        assert_eq!([1, 2, 3, 4, 5].map(blanks), [3, 2, 1, 0, 3]);
        assert_eq!(job(&Options { make_up_sides: false, ..o.clone() }, &[page(&["A"])], 1), b"a\r\n\x0c".to_vec());
        // Each copy fills its own sheets.
        assert_eq!(job_pieces(&o, &[page(&["A"]), page(&["B"])], 2, Sides::All).sides.iter().map(|s| s.0).collect::<Vec<_>>(), [1, 2, 0, 0, 1, 2, 0, 0]);
    }

    #[test]
    fn index_from_level_6_ends_a_page_with_a_form_feed() {
        let g = Graphics { index_level: Some(6), ..Graphics::default() };
        let o = Options { graphics: g, end_of_page: 1, ..Options::default() };
        assert_eq!(job(&o, &[page(&["A"]), None], 1), b"a\x0c\x0c".to_vec());
    }
}
