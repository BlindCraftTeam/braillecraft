//! Formatted braille made before Unified English Braille, read as coded braille whose styles name what each part of a
//! page is, so that it can be translated back to print and then to UEB (the import filter "Formatted Pre-UEB to
//! Print"). The reader goes page by page: it tells American from British layout as it goes, finds page numbers,
//! running heads, headings, paragraphs, lists, tables of contents, boxes, title pages and preliminary pages by where
//! their lines stand, and takes the emphasis signs of the old codes as typeforms.
//!
//! The result says which back-translation table fits: American (EBAE) or British.

/// The rules tables the braille is translated back with.
pub const AMERICAN: &str = "amebpc";
pub const BRITISH: &str = "enbrcb";

/// The coded braille read, and the table it is translated back with.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub coded: Vec<u8>,
    pub table: &'static str,
    /// The file has lines too wide for a braille page, so nothing was read.
    pub too_wide: bool,
}

/// Lines wider than this are no braille page: nothing is read.
const WIDEST: usize = 45;

/// What the reader made of a line (0 a line of a paragraph, 1 one that could have held the next line's first word).
mod kind {
    pub const TEXT: i32 = 0;
    pub const SHORT: i32 = 1;
    pub const RUNNING_HEAD: i32 = 0x28;
    pub const CONTENTS: i32 = 0x32;
    pub const CONTENTS_FIRST: i32 = 0x33;
    pub const NOTE: i32 = 0x48;
    pub const SPACED: i32 = 0x49;
    pub const BOXED_TEXT: i32 = 0xe7;
    pub const BOX_TOP: i32 = 0xe8;
    pub const BOX_BOTTOM: i32 = 0xe9;
    pub const PRINT_PAGE: i32 = 0xeb;
    pub const LINE_TOP: i32 = 0xec;
    pub const LINE_BOTTOM: i32 = 0xed;
    pub const BLANK: i32 = 0xf0;
    pub const PAGE_END: i32 = 0xf1;
    pub const TITLE: i32 = 0xfe;
    pub const CENTERED: i32 = 0xff;
}

/// The styles the reader opens.
mod style {
    pub const NONE: i32 = 0;
    pub const CENTERED_HEADING: i32 = 1;
    pub const CELL_5_HEADING: i32 = 2;
    pub const BODY: i32 = 3;
    pub const LIST: i32 = 4;
    pub const CELL_7_HEADING: i32 = 8;
    pub const CAPTION: i32 = 9;
    /// Contents, by the line's indent: 10 with none, 11 at cell 3 and so on.
    pub const CONTENTS: i32 = 10;
    pub const ATTRIBUTION: i32 = 0x13;
    pub const CENTERED: i32 = 0x19;
    pub const QUOTE: i32 = 0x1d;
    pub const NINE_FIVE: i32 = 0x1f;
    pub const FOOTNOTE: i32 = 0x20;
    pub const RUNNING_HEAD: i32 = 0x28;
    pub const NOTE: i32 = 0x48;
    pub const SPACED: i32 = 0x49;
    pub const OTHER: i32 = 99;
}

/// A style's name, as the American templates have it.
fn style_name(id: i32) -> Option<&'static str> {
    Some(match id {
        style::CENTERED_HEADING | style::OTHER => "h1-headingcentered.",
        style::CELL_5_HEADING => "h2-headingcell5.",
        style::CELL_7_HEADING => "h3-headingcell7.",
        style::BODY => "b-bodytext.",
        style::LIST => "l-list.",
        style::CAPTION => "c-caption.",
        style::FOOTNOTE => "footnote.",
        style::ATTRIBUTION => "attribution.",
        style::QUOTE => "quote.",
        style::NINE_FIVE => "9-5.",
        10..=15 => "c-contents.",
        style::CENTERED => "centered.",
        style::NOTE => "7-5.",
        style::SPACED => "leftflush.",
        style::RUNNING_HEAD => "runninghead.",
        _ => return None,
    })
}

/// The style names of the American templates and those the British ones have for the same parts.
const BRITISH_STYLES: [(&str, &str); 7] = [
    ("c-contents.", "contents."),
    ("cbcinline", "compinline"),
    ("l-list.", "list."),
    ("b-bodytext.", "para."),
    ("h1-headingcentered.", "h1."),
    ("h2-headingcell5.", "h2."),
    ("h3-headingcell7.", "h3."),
];

/// Punctuation an emphasis sign can stand after, tried in this order.
const BEFORE_EMPHASIS: [&[&[u8]]; 2] = [&[b"7", b",7", b"8", b"08"], &[b"6", b"96", b"0"]];

fn has(line: &[u8], what: &[u8]) -> bool {
    find(line, what).is_some()
}

fn find(line: &[u8], what: &[u8]) -> Option<usize> {
    line.windows(what.len()).position(|w| w == what)
}

/// One line of a page, with what the reader measures of it.
#[derive(Default, Clone)]
struct Line {
    text: Vec<u8>,
    /// Leading blanks, the length without trailing blanks, the first word's length, and the cells left at the right.
    indent: i32,
    length: i32,
    first_word: i32,
    margin: i32,
    kind: i32,
    /// The print page number the line gives, and the one before a hyphen in it.
    page: i32,
    page_from: i32,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    /// The byte read last, for a carriage return after a line feed.
    before: Option<u8>,
    out: Vec<u8>,
    /// Lines often end in a hyphen: the file divides words.
    divides_words: bool,
    /// Carriage returns end lines (the file has no line feeds).
    returns_end_lines: bool,
    /// How pages end: 1 a form feed, 2 a form feed on a line of its own, 3 after 25 lines.
    pages_by: u8,
    width: i32,
    /// The page's lines from 1 on (0 is unused); `count` is one past the last.
    lines: Vec<Line>,
    count: usize,
    american: i32,
    british: i32,
    /// Lines with Nemeth code switched on in them (the American code then).
    nemeth: i32,
    in_nemeth: bool,
    in_paragraph: bool,
    page_end_pending: bool,
    after_leader: bool,
    runover: i32,
    in_computer_braille: bool,
    title_page: bool,
    preliminary: bool,
    /// Braille page numbers stand at the foot of the page.
    numbers_at_foot: bool,
    top_number: i32,
    foot_number: i32,
    foot_word: Vec<u8>,
    page: i32,
    page_from: i32,
    needs_space: bool,
    has_running_head: bool,
    /// The running head just found: 0 none, 1 one as before, 2 a new one.
    running_head: u8,
    running_text: Vec<u8>,
    pages: i32,
    number_from: i32,
    last: u8,
    /// What was written since the last style ended.
    written: i32,
    open: i32,
    italic: u8,
    bold: u8,
}

/// Reads `bytes`, formatted braille in North American braille ASCII.
pub fn read(bytes: &[u8]) -> Read {
    let mut r = Reader::new(bytes);
    let mut commas_per_line = r.measure();
    // A file with each paragraph, or the whole book, on one line is set out in lines first (BrailleCraft's own).
    let paragraphs;
    if r.width as usize > crate::braide::WIDEST {
        paragraphs = crate::braide::folded(bytes, 40).0;
        r = Reader::new(&paragraphs);
        commas_per_line = r.measure();
    }
    let too_wide = r.width as usize > WIDEST;
    if !too_wide {
        loop {
            let more = r.next_page();
            // The last page counts when it holds anything: a file may end without a form feed.
            if more || r.lines[1..r.count.max(1)].iter().any(|l| !l.text.is_empty()) {
                r.study_page();
                r.write_page();
            }
            if !more {
                break;
            }
        }
    }
    r.close(r.open);
    r.put("\n");
    // Few commas: the old British code left capitals out.
    if commas_per_line < 20 {
        r.british += 250;
    }
    let british = r.nemeth == 0 && r.british > r.american;
    let mut coded = r.out;
    if british {
        let mut text = String::from_utf8_lossy(&coded).into_owned();
        for (from, to) in BRITISH_STYLES {
            for code in ["es", "ee"] {
                text = text.replace(&format!("|{code}~{from}`"), &format!("|{code}~{to}`"));
            }
        }
        coded = text.into_bytes();
    }
    Read { coded, table: if british { BRITISH } else { AMERICAN }, too_wide }
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Reader {
            bytes,
            at: 0,
            before: None,
            out: Vec::with_capacity(bytes.len() * 2),
            divides_words: false,
            returns_end_lines: false,
            pages_by: 1,
            width: 0,
            lines: vec![Line::default(); 40],
            count: 1,
            american: 0,
            british: 0,
            nemeth: 0,
            in_nemeth: false,
            in_paragraph: false,
            page_end_pending: false,
            after_leader: false,
            runover: 0,
            in_computer_braille: false,
            title_page: false,
            preliminary: false,
            numbers_at_foot: false,
            top_number: 0,
            foot_number: 0,
            foot_word: Vec::new(),
            page: 0,
            page_from: 0,
            needs_space: false,
            has_running_head: false,
            running_head: 0,
            running_text: Vec::new(),
            pages: 0,
            number_from: 0,
            last: 0,
            written: 0,
            open: style::NONE,
            italic: 0,
            bold: 0,
        }
    }

    fn put(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
    }

    fn put_byte(&mut self, b: u8) {
        self.out.push(b);
    }

    /// The next byte, a carriage return after a line feed left out.
    fn byte(&mut self) -> Option<u8> {
        let mut b = self.bytes.get(self.at).copied();
        self.at += 1;
        if b == Some(b'\r') && self.before == Some(b'\n') {
            b = self.bytes.get(self.at).copied();
            self.at += 1;
        }
        self.before = b;
        b
    }

    /// Reads the file through for its line width, how its lines and pages end, and how many commas (the capital
    /// sign) it has for every hundred lines, which it returns.
    fn measure(&mut self) -> usize {
        let (mut feeds, mut returns, mut forms, mut forms_after_line) = (0usize, 0usize, 0usize, 0usize);
        let (mut commas, mut lines, mut widest, mut hyphens) = (0usize, 0usize, 0i32, 0usize);
        let (mut column, mut inked, mut previous, mut returned) = (0i32, 0i32, 0u8, false);
        while let Some(mut b) = self.byte() {
            // A carriage return with its line feed ends one line, not two.
            if b == b'\n' && std::mem::take(&mut returned) {
                feeds += 1;
                previous = b;
                continue;
            }
            returned = b == b'\r';
            match b {
                b'\n' => feeds += 1,
                b'\r' => returns += 1,
                0x0c => forms += 1,
                b',' => commas += 1,
                0x1a => continue,
                _ => {}
            }
            if matches!(b, b'\n' | 0x0c | b'\r') {
                hyphens += usize::from(previous == b'-');
                if b == b'\r' {
                    b = b'\n';
                }
                if b == 0x0c && previous == b'\n' {
                    forms_after_line += 1;
                }
                widest = widest.max(inked);
                lines += 1;
                (column, inked) = (0, 0);
            } else {
                column += 1;
                if b > b' ' {
                    inked = column;
                }
            }
            previous = b;
        }
        (self.at, self.before) = (0, None);
        // A file need not end with a line feed.
        self.width = widest.max(inked);
        self.divides_words = hyphens * 1000 / lines.max(1) >= 6;
        self.returns_end_lines = returns != 0 && feeds == 0;
        self.pages_by = match forms {
            0 => 3,
            _ if forms_after_line * 10 > forms => 2,
            _ => 1,
        };
        commas * 100 / lines.max(1)
    }

    /// Reads the next page's lines, in capitals and without trailing blanks. False at the end of the file.
    fn next_page(&mut self) -> bool {
        let mut line = Vec::new();
        self.count = 1;
        loop {
            let mut b = self.byte();
            if self.returns_end_lines && b == Some(b'\r') {
                b = Some(b'\n');
            }
            let end = matches!(b, None | Some(0x1a));
            match b {
                None | Some(b'\n' | 0x0c | 0x1a) => {
                    if self.pages_by != 3 || b != Some(0x0c) {
                        let inked = line.iter().rposition(|&c| c > b' ').map_or(0, |i| i + 1);
                        line.truncate(inked);
                        if self.lines.len() < self.count + 4 {
                            self.lines.resize(self.count + 4, Line::default());
                        }
                        self.lines[self.count].text = std::mem::take(&mut line);
                        self.count += 1;
                    }
                    if end || b == Some(0x0c) || (self.pages_by == 3 && self.count == 26) {
                        // The empty line before a form feed on its own line, or after the file's last line feed.
                        if (self.pages_by == 2 || end) && self.lines[self.count - 1].text.is_empty() {
                            self.count -= 1;
                        }
                        return !end;
                    }
                }
                Some(c) => line.push(if (0x60..0x7f).contains(&c) { c - 0x20 } else { c }),
            }
        }
    }

    /// The byte at `column` of line `l`, 0 past its end.
    fn cell(&self, l: usize, column: i32) -> u8 {
        usize::try_from(column).ok().and_then(|c| self.lines[l].text.get(c).copied()).unwrap_or(0)
    }

    /// Takes a page number that ends line `l` at the right margin, three blanks or more after the text, off the
    /// line: the number, 0 for another word standing there, -1 for none. `word` gets the word itself.
    fn number_at_end(&mut self, l: usize, word: &mut Vec<u8>) -> i32 {
        word.clear();
        if l == 0 || self.width > self.lines[l].length + 1 {
            return -1;
        }
        self.number_from = 0;
        let mut k = self.width;
        while k >= 0 && self.cell(l, k) != b' ' {
            k -= 1;
        }
        if k <= 5 || self.cell(l, k - 1) != b' ' || self.cell(l, k - 2) != b' ' {
            return -1;
        }
        let blank = k;
        word.extend_from_slice(&self.lines[l].text[k as usize + 1..]);
        let (number, from) = number_of(word);
        self.number_from = from;
        while k > 0 && self.cell(l, k) == b' ' {
            k -= 1;
        }
        let line = &mut self.lines[l];
        if k == 0 {
            (line.kind, line.indent) = (kind::BLANK, 0);
            line.text.clear();
        }
        line.text.truncate(k as usize + 1);
        if (line.indent - line.margin).abs() > 2 || line.indent < 3 {
            line.margin = blank - k;
        }
        line.length = k;
        if word.first() == Some(&b'#') { number } else { 0 }
    }

    /// The print page number on line `l`, after its last number sign.
    fn print_page(&mut self, l: usize) -> i32 {
        let text = &self.lines[l].text;
        let (number, from) = number_of(&text[text.iter().rposition(|&c| c == b'#').unwrap_or(0)..]);
        self.number_from = from;
        number
    }

    /// Measures the page's lines, finds its page numbers and running head, and says what each line is.
    fn study_page(&mut self) {
        self.pages += 1;
        for l in 1..self.count {
            let width = self.width;
            let line = &mut self.lines[l];
            line.length = line.text.len() as i32;
            line.indent = line.text.iter().take_while(|&&c| c == b' ').count() as i32;
            line.first_word = line.text[line.indent as usize..].iter().take_while(|&&c| c != b' ').count() as i32;
            line.margin = if line.text.is_empty() { 0 } else { width - line.length };
        }
        let last = self.count - 1;
        let mut word = Vec::new();
        self.top_number = self.number_at_end(1, &mut word);
        self.page_from = self.number_from;
        self.foot_number = self.number_at_end(last, &mut word);
        self.foot_word = word;
        if !self.preliminary && self.numbers_at_foot && self.top_number > 0 {
            self.page = self.top_number;
        }
        if !self.preliminary && !self.numbers_at_foot && self.foot_number > 0 && self.top_number > 0 && self.pages < 3 {
            self.page = self.top_number;
            self.numbers_at_foot = true;
            self.american += 10;
        }
        if self.preliminary && (if self.numbers_at_foot { self.foot_number > 0 } else { self.top_number > 0 }) {
            self.close(self.open);
            self.open = style::NONE;
            self.put("|es~mainbody.`|ee~mainbody.`");
            if self.numbers_at_foot {
                if self.foot_number > 1 {
                    self.put(&format!("|pv{}`", self.foot_number));
                }
                if self.top_number > 0 {
                    self.page = self.top_number;
                }
            }
            self.has_running_head = false;
            self.preliminary = false;
            self.page_end_pending = false;
            self.written += 1;
        }
        self.find_running_head();
        // Preliminary pages are numbered t#a, p#a at the foot.
        if matches!(self.foot_word.first(), Some(b'P' | b'T')) && self.foot_word.get(1) == Some(&b'#') {
            self.preliminary = true;
            self.numbers_at_foot = true;
        }
        for l in self.first_line()..self.count {
            self.study_line(l);
        }
        if self.foot_number != 0 && self.lines[last].indent > 0x21 {
            self.lines[last].kind = kind::BLANK;
        }
        // A page that ends in blank lines ends where its text does.
        let mut l = if self.numbers_at_foot && self.preliminary { last.saturating_sub(1) } else { last };
        while l > 0 && self.lines[l].kind == kind::BLANK {
            l -= 1;
        }
        if l + 4 < self.count {
            self.lines[l + 1].kind = kind::PAGE_END;
        }
        if self.title_page && self.preliminary {
            self.new_page();
        }
        self.find_title_page();
    }

    /// The first line that is not the running head.
    fn first_line(&self) -> usize {
        1 + usize::from(self.has_running_head)
    }

    fn new_page(&mut self) {
        self.close(self.open);
        self.open = style::NONE;
        self.put("|es~leftflush.`|top`|ee~leftflush.`\n");
        self.page_end_pending = false;
        self.written += 1;
    }

    /// Says what line `l` is, and what it tells of the code the braille is in.
    fn study_line(&mut self, l: usize) {
        let text = self.lines[l].text.clone();
        let line = self.lines[l].clone();
        let next = self.lines[l + 1].clone();
        let mut kind = kind::TEXT;
        let (mut page, mut page_from) = (0, 0);
        // Signs of the British layout and of the American one.
        self.british += 20 * [&b"N\\R "[..], b"L\\R ", b"V\\R "].iter().filter(|w| has(&text, w)).count() as i32;
        if find(&text, b",+").is_some_and(|i| has(&text[i + 2..], b",+") || has(&text[i + 2..], b"\"")) {
            self.british += 50;
        }
        if find(&text, b"_+").is_some_and(|i| has(&text[i + 2..], b"_:")) {
            self.american += 50;
        }
        let uneven = (line.indent - line.margin).abs();
        if (l == 1 && uneven < 3 && line.indent > 3) || (l > 1 && self.lines[l - 1].kind != kind::TEXT && uneven < 2 && line.indent > 3) {
            kind = kind::CENTERED;
        } else if l == 1 && text.is_empty() {
            kind = kind::BLANK;
        }
        if line.indent > 10 && text[line.indent as usize..].starts_with(b"\"3") {
            kind = kind::PRINT_PAGE;
            self.british += 100;
            page = self.print_page(l);
            page_from = self.number_from;
        }
        if line.indent == 5 && next.indent == 5 {
            kind = kind::TEXT;
        }
        if kind == kind::TEXT && next.first_word >= line.margin && l + 1 < self.count {
            kind = kind::SHORT;
        }
        if line.first_word == 0 {
            kind = kind::BLANK;
        }
        // Leader dots: a table of contents, back to where its entry starts.
        let british = self.british > self.american;
        if has(&text, b"\"\"") || (british && (has(&text, b"''''") || has(&text, b" ---"))) {
            kind = kind::CONTENTS;
            let mut j = l - 1;
            while j > 0 && !matches!(self.lines[j].kind, kind::BLANK | kind::CENTERED | kind::CONTENTS | kind::CONTENTS_FIRST) {
                self.lines[j].kind = kind::CONTENTS;
                j -= 1;
            }
            if j + 1 == l {
                kind = kind::CONTENTS_FIRST;
            } else {
                self.lines[j + 1].kind = kind::CONTENTS_FIRST;
            }
        }
        if has(&text, b",'") && line.indent == 6 {
            kind = kind::NOTE;
        }
        if has(&text, &[b' '; 20]) && line.indent == 0 && line.length == self.width {
            kind = kind::SPACED;
        }
        if self.numbers_at_foot && line.indent == 0 && self.width < line.length + 2 && has(&text, b"--------") {
            page = self.print_page(l);
            page_from = self.number_from;
            kind = kind::PRINT_PAGE;
            self.american += 100;
        }
        if has(&text, b"99 99 99") {
            kind = kind::BOXED_TEXT;
        }
        if has(&text, b" 333333333333") {
            kind = kind::BOX_TOP;
            self.british += 4;
        }
        if has(&text, b" 111111111111") {
            kind = kind::BOX_BOTTOM;
            self.british += 2;
        }
        if line.indent == 0 && has(&text, &[b'7'; 21]) {
            kind = kind::LINE_TOP;
        }
        if line.indent == 0 && has(&text, &[b'G'; 21]) {
            kind = kind::LINE_BOTTOM;
        }
        if has(&text, b"63333333333333333334") {
            kind = kind::LINE_TOP;
            self.british += 4;
        }
        if has(&text, b"H333333333333333333J") {
            kind = kind::LINE_BOTTOM;
            self.british += 4;
        }
        let line = &mut self.lines[l];
        (line.kind, line.page, line.page_from) = (kind, page, page_from);
    }

    /// A page of nothing but centered lines is a title page: it starts the preliminary pages.
    fn find_title_page(&mut self) {
        let last = self.count - 1;
        let start = if self.american < self.british {
            self.lines[1].kind = kind::RUNNING_HEAD;
            2
        } else {
            self.first_line()
        };
        self.title_page = self.is_centered(start);
        if self.title_page {
            let first = self.first_line();
            self.new_page();
            self.preliminary = true;
            self.has_running_head = false;
            for line in self.lines[first.min(last)..=last].iter_mut().filter(|l| l.kind != kind::BLANK) {
                line.kind = if line.text.is_empty() { kind::BLANK } else { kind::TITLE };
            }
        }
    }

    /// Whether every line from `start` to the one before the page's last is centered, and more than one is set in.
    fn is_centered(&self, start: usize) -> bool {
        let last = self.count - 1;
        let body = || self.lines[start.min(last)..last].iter().filter(|l| l.first_word > 0);
        body().filter(|l| l.indent > 5).count() > 1 && body().all(|l| (l.indent - l.margin).abs() <= 2)
    }

    /// Looks at the first lines of the next two pages: the same text on both is a running head.
    fn find_running_head(&mut self) {
        let start = self.lines[1].text.iter().position(|&c| c != b' ').unwrap_or(0);
        let this = self.lines[1].text[start..].to_vec();
        self.running_head = 0;
        self.running_text.clear();
        let (at, before, count, lines) = (self.at, self.before, self.count, std::mem::take(&mut self.lines));
        self.lines = vec![Line::default(); 40];
        let first = |r: &mut Reader| {
            let more = r.next_page();
            let text = &r.lines[1].text;
            more.then(|| text[text.iter().position(|&c| c != b' ').unwrap_or(0)..].to_vec())
        };
        let next = first(self);
        let after = next.as_ref().and_then(|_| first(self));
        (self.at, self.before, self.count, self.lines) = (at, before, count, lines);
        let Some(next) = next else { return };
        // The head goes as far as two blanks.
        let head = |t: &[u8]| find(t, b"  ").map_or(t.len(), |i| i).min(50);
        self.running_text = next[..head(&next)].to_vec();
        let Some(after) = after else { return };
        if next.is_empty() {
            return;
        }
        let same = |t: &[u8]| t[..head(t)] == self.running_text[..];
        if !same(&after) {
            return;
        }
        if self.has_running_head {
            self.running_head = if same(&this) { 1 } else { 2 };
        } else if same(&this) && !self.is_centered(1) {
            // It starts here, but for a title page, whose first line may be the same title.
            self.running_head = 2;
            self.has_running_head = true;
        }
    }

    /// Writes the page's lines with their styles.
    fn write_page(&mut self) {
        if self.running_head == 2 && self.british <= self.american {
            // The print page number goes with the text that follows, not into the head.
            let page = (std::mem::take(&mut self.page), std::mem::take(&mut self.page_from));
            self.start(style::RUNNING_HEAD);
            self.write_line(1);
            (self.page, self.page_from) = page;
            self.running_head = 0;
            self.has_running_head = true;
            self.american += 10;
        }
        let mut l = self.first_line();
        if self.american < self.british && self.cell(1, 0) == b'#' {
            l = 2;
            self.lines[1].kind = kind::RUNNING_HEAD;
        }
        while l < self.count {
            self.style_line(l);
            l += 1;
        }
    }

    /// Starts `style`, writes line `l`, and notes the indent the paragraph's further lines have.
    fn paragraph(&mut self, l: usize, style: i32, runover: i32) {
        self.start(style);
        self.write_line(l);
        self.in_paragraph = true;
        self.runover = runover;
    }

    /// Chooses line `l`'s style by its kind and by the indents of it and the lines after it, and writes it.
    fn style_line(&mut self, l: usize) {
        let kind = self.lines[l].kind;
        let (here, next, third) = (self.lines[l].indent, self.lines[l + 1].indent, self.lines[l + 2].indent);
        // A preliminary page's number at its foot.
        if self.preliminary && self.numbers_at_foot && l + 2 >= self.count && here > 0x22 {
            return;
        }
        if kind == kind::TEXT && self.cell(l, here) == 0 {
            if (10..=15).contains(&self.open) {
                self.lines[l].kind = kind::BLANK;
                self.in_paragraph = true;
                self.runover = 500;
            } else {
                self.in_paragraph = false;
            }
            return;
        }
        if std::mem::take(&mut self.after_leader) && here <= 12 && !self.lines[l].text.is_empty() {
            return self.paragraph(l, here / 2 + style::CONTENTS, -1);
        }
        let british = self.american < self.british;
        let american = self.british < self.american;
        match kind {
            kind::NOTE => return self.paragraph(l, style::NOTE, 4),
            kind::SPACED => {
                self.in_paragraph = false;
                self.start(style::SPACED);
                return self.write_line(l);
            }
            kind::PRINT_PAGE => return self.print_page_line(l),
            kind::LINE_TOP if american => return self.figure("leftflush.", &"7".repeat(40)),
            kind::LINE_BOTTOM if american => return self.figure("leftflush.", &"g".repeat(40)),
            kind::LINE_TOP if british => return self.figure("centered.", "63333333333333333334"),
            kind::LINE_BOTTOM if british => return self.figure("centered.", "h333333333333333333j"),
            kind::BOXED_TEXT => {
                self.put("|es~leftflush.`7,text ,box7|ee~leftflush.`\n");
                self.in_paragraph = false;
                return;
            }
            kind::BOX_TOP | kind::BOX_BOTTOM => {
                let cells = if kind == kind::BOX_TOP { "333333333333" } else { "111111111111" };
                self.put(&format!("|es~h1-headingcentered.`|es~brlinline`{cells}|ee~brlinline`|ee~h1-headingcentered.`\n"));
                self.in_paragraph = false;
                return;
            }
            kind::PAGE_END => {
                self.page_end_pending = true;
                self.in_paragraph = false;
                return;
            }
            kind::BLANK => {
                self.close(self.open);
                self.open = style::NONE;
                self.in_paragraph = false;
                self.written = 0;
                return;
            }
            _ => {}
        }
        if self.in_paragraph {
            return self.further_line(l, kind, [here, next, third], british, american);
        }
        let (margin, next_margin) = (self.lines[l].margin, self.lines[l + 1].margin);
        let (style, runover) = match (here, next) {
            (0, 0) if third == 0 && margin < 8 && next_margin < 8 => (style::BODY, 0),
            (4, 6) => (style::CAPTION, 6),
            _ if kind == kind::CENTERED => (style::CENTERED_HEADING, -1),
            _ if kind == kind::TITLE => (style::CENTERED, -1),
            _ if kind == kind::CONTENTS_FIRST => (here / 2 + style::CONTENTS, -1),
            _ if kind == kind::CONTENTS => return self.write_line(l),
            (0, n) if kind == kind::TEXT && n != 2 => (style::BODY, 0),
            (4, _) => (style::CELL_5_HEADING, 4),
            (6, _) => (style::CELL_7_HEADING, 6),
            (2, _) => (style::BODY, 0),
            (8, 4) if british => (style::NINE_FIVE, 0),
            (0, 0 | 2) => (style::LIST, 2),
            _ => (style::OTHER, 0),
        };
        self.paragraph(l, style, runover);
    }

    /// A line of a paragraph already begun: one more line of it, or the start of the next.
    fn further_line(&mut self, l: usize, kind: i32, [here, next, third]: [i32; 3], british: bool, american: bool) {
        if self.runover == 500 {
            return self.write_line(l);
        }
        if british && (here, next, third) == (2, 0, 0) {
            return self.paragraph(l, style::BODY, 0);
        }
        if self.runover >= 0 && self.runover == here {
            return self.write_line(l);
        }
        let hanging = self.runover == 4;
        match here {
            4 if british && self.open == style::LIST => self.paragraph(l, style::LIST, 0),
            4 if next == 6 => self.paragraph(l, style::CAPTION, 6),
            6 if british && (next == 4 || hanging) => self.paragraph(l, style::QUOTE, 4),
            4 if !british && next == 0 && third == 0 => self.paragraph(l, style::BODY, 0),
            6 if next == 4 || has(&self.lines[l].text, b"      77 ") => self.paragraph(l, style::FOOTNOTE, 4),
            0 if next == 2 => self.paragraph(l, style::LIST, 2),
            4 if british && (next == 0 || (next == 4 && third == 0)) => self.paragraph(l, style::LIST, 0),
            8 if british && (next == 4 || hanging) => self.paragraph(l, style::NINE_FIVE, 4),
            4 if american && self.open == style::ATTRIBUTION => {
                self.write_line(l);
                self.runover = 4;
            }
            4 if american && next == 4 => self.paragraph(l, style::ATTRIBUTION, 4),
            _ if kind == kind::CENTERED => self.paragraph(l, style::CENTERED_HEADING, -1),
            _ if kind == kind::TITLE => {
                self.put("|l`");
                self.write_line(l);
                self.runover = -1;
                self.written += 1;
            }
            _ if kind == kind::CONTENTS_FIRST => self.paragraph(l, here / 2 + style::CONTENTS, -1),
            _ if kind == kind::CONTENTS => self.write_line(l),
            4 => self.paragraph(l, style::CAPTION, 6),
            2 => self.paragraph(l, style::BODY, 0),
            0 if next == 0 => self.paragraph(l, style::LIST, 2),
            _ => self.paragraph(l, style::OTHER, 0),
        }
    }

    /// A print page change: within a paragraph when it has text, else on its own.
    fn print_page_line(&mut self, l: usize) {
        self.page = self.lines[l].page;
        if self.written == 0 {
            self.close(self.open);
            self.put("\n");
            self.reference_page("refpagenumber.", None);
        } else {
            self.reference_page("refpagenumberembed", None);
            self.needs_space = false;
        }
        (self.page, self.page_from) = (0, 0);
    }

    fn reference_page(&mut self, style: &str, from: Option<i32>) {
        let from = from.map_or(String::new(), |n| format!("{}|lec`", braille_number(n)));
        self.put(&format!("|es~{style}`{from}{}|ee~{style}`", braille_number(self.page)));
    }

    /// A line of a box or a rule, drawn at the template's own width.
    fn figure(&mut self, style: &str, cells: &str) {
        self.close(self.open);
        self.open = style::NONE;
        self.put(&format!("\n|es~{style}`|es~brlinline`{cells}|ee~brlinline`|ee~{style}`\n"));
        self.in_paragraph = false;
    }

    /// Ends the emphasis and the style open, and starts `style`; a list item after another stays in its list.
    fn start(&mut self, style: i32) {
        if self.page_end_pending {
            self.new_page();
        }
        self.needs_space = false;
        if self.british < self.american && self.running_head == 2 && !matches!(style, style::CENTERED_HEADING | style::OTHER | style::RUNNING_HEAD) {
            self.running_head = 0;
            self.written += 1;
            self.put("|es~runninghead.`");
            self.out.extend_from_slice(&self.running_text);
            self.put("|ee~runninghead.`\n");
        }
        self.end_emphasis();
        if self.open == style::LIST && style == style::LIST {
            return self.put("|<");
        }
        self.close(self.open);
        self.open = style;
        let Some(name) = style_name(style) else { return };
        if style == style::SPACED {
            self.put(" ");
            self.written += 1;
        }
        let (before, after) = match style {
            10 => ("|l ", String::new()),
            11..=15 => ("|l ", format!("|hl{}`", style - 9)),
            style::NINE_FIVE => ("", "|'|'".into()),
            _ => ("", String::new()),
        };
        self.put(&format!("{before}|es~{name}`{after}"));
    }

    fn end_emphasis(&mut self) {
        if std::mem::take(&mut self.italic) != 0 {
            self.put("|fte~i`");
        }
        if std::mem::take(&mut self.bold) != 0 {
            self.put("|fte~b`");
        }
    }

    /// Ends `style` (none for `style::NONE`).
    fn close(&mut self, style: i32) {
        if style == style::NONE {
            return;
        }
        self.end_emphasis();
        if let Some(name) = style_name(style) {
            let before = if style == style::SPACED { " " } else { "" };
            let after = if style == style::CENTERED { "|l`" } else { "" };
            self.put(&format!("{before}|ee~{name}`{after}"));
        }
        self.written = 0;
    }

    /// The emphasis signs at `column` of line `l`, a blank or a hyphen: a typeform starts, goes on for a word more
    /// or ends. Returns the column to go on from.
    fn emphasis(&mut self, l: usize, column: i32) -> i32 {
        let text = self.lines[l].text[(column as usize).min(self.lines[l].text.len())..].to_vec();
        let lead = if text.first() == Some(&b'-') { 1 } else { text.iter().take_while(|&&c| c == b' ').count() };
        let mut at = lead;
        for signs in BEFORE_EMPHASIS {
            at += signs.iter().find(|s| text[at..].starts_with(s)).map_or(0, |s| s.len());
        }
        let signs: [(&[u8], u8, u8); 4] = [(b"_..", 0, 2), (b"_.", 0, 1), (b"..", 2, 0), (b".", 1, 0)];
        let (length, italic, bold) = signs.iter().find(|s| text[at..].starts_with(s.0)).map_or((0, 0, 0), |s| (s.0.len(), s.1, s.2));
        if length == 0 {
            at = lead;
        }
        // The text before the sign, then the code in the sign's place.
        let taken = |r: &mut Self, code: &str| {
            r.out.extend_from_slice(&text[..at]);
            r.put(code);
            column + (at + length) as i32
        };
        if self.italic == 0 && italic != 0 {
            self.italic = italic;
            return taken(self, "|fts~i`");
        }
        if self.bold == 0 && bold != 0 {
            self.bold = bold;
            return taken(self, "|fts~b`");
        }
        match (self.italic, self.bold) {
            (1, _) if italic == 2 => {
                self.put("|fte~i`");
                self.italic = 2;
                taken(self, "|fts~i`")
            }
            (1, _) if italic == 1 => taken(self, ""),
            (1, _) => {
                self.italic = 0;
                self.put("|fte~i`");
                column
            }
            (_, 1) if bold == 2 => {
                self.put("|fte~b`");
                self.bold = 2;
                taken(self, "|fts~b`")
            }
            (_, 1) if bold == 1 => taken(self, ""),
            (_, 1) => {
                self.bold = 0;
                self.put("|fte~b`");
                column
            }
            // One sign before the last word ends emphasis that two signs began.
            (2, _) if italic == 1 => {
                self.italic = 1;
                taken(self, "")
            }
            (_, 2) if bold != 0 => {
                self.bold = 1;
                taken(self, "")
            }
            _ => column,
        }
    }

    /// Writes line `l`'s text, with the print page number still to be told before it.
    fn write_line(&mut self, l: usize) {
        let mut wrote = false;
        if self.page > 0 {
            if self.page_from != 0 {
                self.reference_page("refpagenumber.", Some(self.page_from));
            } else if self.written != 0 {
                self.reference_page("refpagenumberembed", None);
                self.needs_space = false;
            } else {
                self.reference_page("refpagenumber.", None);
            }
            self.written += 1;
            wrote = true;
        }
        (self.page, self.page_from) = (0, 0);
        if self.needs_space {
            self.put(" ");
        }
        self.needs_space = true;
        let kind = self.lines[l].kind;
        let mut at = self.lines[l].indent;
        if !self.in_nemeth {
            at = self.emphasis(l, at);
        }
        if self.at_cells(l, at, b"55 ") {
            self.put("--");
            at += 2;
        }
        if self.at_cells(l, at, b"77 ") {
            self.put("|es~brlinline`77|ee~brlinline`");
            at += 2;
        }
        if has(&self.lines[l].text, b"_%_:") {
            self.nemeth += 1;
            self.british -= 500;
        }
        while self.cell(l, at) != 0 {
            self.written += 1;
            let british = self.american < self.british;
            if matches!(kind, kind::CONTENTS | kind::CONTENTS_FIRST) {
                at = self.leader(l, at, british);
            }
            if kind == kind::SPACED && self.at_cells(l, at, b"  ") {
                self.put(" ");
                while self.cell(l, at) == b' ' {
                    at += 1;
                }
            }
            let (c, next) = (self.cell(l, at), self.cell(l, at + 1));
            if !self.in_nemeth && (c == b' ' || (c == b'-' && if self.italic != 0 { next == b'.' } else { self.bold == 0 })) {
                at = self.emphasis(l, at);
            }
            if self.italic == 2 && self.at_cells(l, at, b".'") {
                self.put("|fte~i`");
                at += 2;
                self.italic = 0;
                self.british += 10;
            }
            if self.last == b'6' && self.cell(l, at) == b'.' && self.italic != 0 {
                at += 1;
            }
            if self.nemeth != 0 {
                if self.at_cells(l, at, b"_%_:") {
                    at += 4;
                }
                if self.at_cells(l, at, b"_% ") {
                    self.put("|es~math`");
                    at += 3;
                    self.in_nemeth = true;
                } else if self.at_cells(l, at, b" _:") {
                    self.put("|ee~math`");
                    at += 3;
                    self.in_nemeth = false;
                }
            }
            let (c, next) = (self.cell(l, at), self.cell(l, at + 1));
            if !self.in_nemeth && !self.in_computer_braille && c == b'_' && matches!(next, b'>' | b'+' | b'*') {
                self.in_computer_braille = true;
                self.put("|es~cbcinline`");
            }
            if c == b'-' && next == 0 {
                self.needs_space = false;
                // The import takes a hyphen at a line end for a divided word and joins it. In a file that does not
                // divide words it is the word's own, and a second one keeps it.
                if self.last != b'-' && !self.divides_words {
                    self.put("-");
                }
            }
            if c == b',' && next == b'\'' && matches!(kind, kind::NOTE | kind::TEXT) {
                self.put("|es~brlinline`,'|ee~brlinline`");
                at += 2;
            }
            let c = self.cell(l, at);
            wrote = true;
            if c == 0 {
                break;
            }
            self.put_byte(c);
            if !self.in_nemeth && self.in_computer_braille && c == b':' && at > 0 && self.cell(l, at - 1) == b'_' {
                self.in_computer_braille = false;
                self.put("|ee~cbcinline`");
            }
            self.last = c;
            // Computer braille carried over to the next line.
            if self.in_computer_braille && self.lines[l].text.get(at as usize + 1..) == Some(b"_&") {
                at += 2;
            }
            at += 1;
        }
        if wrote {
            self.put("\n");
        }
    }

    fn at_cells(&self, l: usize, at: i32, what: &[u8]) -> bool {
        self.lines[l].text.get(at as usize..).is_some_and(|t| t.starts_with(what))
    }

    /// Leader dots at `at`, after a blank: a leader code stands for them. Returns the column to go on from.
    fn leader(&mut self, l: usize, at: i32, british: bool) -> i32 {
        // Past the dots; past the British ones and the blank after them.
        let skip = |r: &Self, sign: u8| {
            let mut end = at + 1;
            while r.cell(l, end) == sign {
                end += 1;
            }
            end
        };
        let past = |r: &Self, sign: u8| {
            let end = skip(r, sign);
            end + i32::from(r.cell(l, end) != 0)
        };
        let (code, end) = if self.british < self.american && self.at_cells(l, at, b"  #") {
            ("\"", at + 1)
        } else if self.at_cells(l, at, b" \"\"") {
            self.american += 2;
            ("\"", skip(self, b'"'))
        } else if british && self.at_cells(l, at, b" ''") {
            ("''", past(self, b'\''))
        } else if british && self.at_cells(l, at, b" --") {
            ("--", past(self, b'-'))
        } else {
            return at;
        };
        self.put(&format!(" |fr;p~{code}{}`", if code == "\"" { "." } else { "" }));
        self.after_leader = true;
        end
    }
}

/// The number a word of braille gives, and the one before a hyphen in it.
fn number_of(word: &[u8]) -> (i32, i32) {
    let (mut number, mut from) = (0i32, 0);
    for &c in word {
        match c {
            b'A'..=b'I' => number = number.saturating_mul(10).saturating_add((c - b'@') as i32),
            b'J' => number = number.saturating_mul(10),
            b'-' => (from, number) = (number, 0),
            _ => {}
        }
    }
    (number, from)
}

/// A number in braille, with its number sign.
fn braille_number(n: i32) -> String {
    let digits = n.to_string().bytes().map(|d| if d == b'0' { 'J' } else { (d + 0x10) as char }).collect::<String>();
    format!("#{digits}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SENTENCE: &str = ",! riv] ran pa/ ! mill4";

    /// A 40-cell page of 25 lines with a number at the right of its first and last lines.
    fn page(lines: &[&str], top: &str, foot: &str) -> String {
        let mut all: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        all.resize(25, String::new());
        for (l, number) in [(0, top), (24, foot)] {
            if !number.is_empty() {
                all[l] = format!("{:<w$}{number}", all[l], w = 40 - number.len());
            }
        }
        all.join("\n") + "\n"
    }

    fn coded(pages: &[String]) -> (String, &'static str) {
        let r = read(pages.join("\u{c}").as_bytes());
        assert!(!r.too_wide);
        (String::from_utf8(r.coded).unwrap(), r.table)
    }

    #[test]
    fn a_book_on_one_line_is_read() {
        let book = ",9 ! 2g9n+ ,god cr1t$ ! h1v5 &! e>?4 ".repeat(30);
        let got = read(book.as_bytes());
        let text = String::from_utf8(got.coded).unwrap();
        assert!(!got.too_wide && text.matches("CR1T$").count() == 30, "{text}");
    }

    #[test]
    fn headings_paragraphs_and_emphasis() {
        let (text, table) = coded(&[page(
            &["            ,*apt] #a", "", "  ,m>y sd .n\"e ag1 & ..%e m1nt e s+le", ".^w ( x4 ,", "", "    ,0! wat]", "  ,! end4"],
            "",
            "#a",
        )]);
        assert_eq!(table, AMERICAN);
        assert_eq!(
            text,
            "|es~h1-headingcentered.`,*APT] #A\n|ee~h1-headingcentered.`|es~b-bodytext.`,M>Y SD |fts~i`N\"E|fte~i` AG1 & |fts~i`%E M1NT E S+LE\n \
             ^W|fte~i` ( X4 ,\n|ee~b-bodytext.`|es~h2-headingcell5.`,0! WAT]\n|ee~h2-headingcell5.`|es~b-bodytext.`,! END4\n|ee~b-bodytext.`\n"
        );
    }

    #[test]
    fn british_braille_takes_its_table_and_style_names() {
        let (text, table) = coded(&[page(&["            *apt] #a", "", "  ! riv]", "", "    0! wat]"], "", "")]);
        assert_eq!(table, BRITISH);
        assert_eq!(text, "|es~h1.`*APT] #A\n|ee~h1.`|es~para.`! RIV]\n|ee~para.`|es~h2.`0! WAT]\n|ee~h2.`\n");
    }

    #[test]
    fn a_contents_page_gives_leaders() {
        let (text, _) = coded(&[page(&["               ,3t5ts", "", ",*apt] #a \"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\" #a", "  ,! mill \"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\" #i"], "  ,,,,", "")]);
        assert!(text.contains("|l |es~c-contents.`,*APT] #A |fr;p~\".` #A\n|ee~c-contents.`|l |es~c-contents.`|hl2`,! MILL |fr;p~\".` #I\n|ee~c-contents.`"), "{text}");
    }

    #[test]
    fn title_page_running_head_and_print_pages() {
        let title = page(&["            ,! ,riv] ,book", "", "                  by", "", "              ,m>y ,jones"], "", "t#a");
        let head = "            ,! ,riv] ,book";
        let body = |top: &str, foot: &str| page(&[head, "  ,! riv] ran pa/ ! mill &", SENTENCE], top, foot);
        let split = page(&[head, "  ,! riv] ran", "--------------------------------------#c", ",! mill4"], "#b", "#c");
        let (text, _) = coded(&[title, body("#a", "#a"), body("#b", "#b"), split, body("#d", "#d")]);
        assert_eq!(text.matches("|es~runninghead.`,! ,RIV] ,BOOK\n|ee~runninghead.`").count(), 1, "{text}");
        assert!(text.starts_with("|es~leftflush.`|top`|ee~leftflush.`\n|es~centered.`,! ,RIV] ,BOOK\n|ee~centered.`|l`|es~centered.`BY\n"), "{text}");
        assert!(text.contains("|es~mainbody.`|ee~mainbody.`"), "{text}");
        for page in ["|es~refpagenumber.`#A|", "|es~refpagenumber.`#B|", "|es~refpagenumberembed`#C|", "|es~refpagenumber.`#D|"] {
            assert!(text.contains(page), "{page} {text}");
        }
        // The braille page numbers are not text.
        assert!(!text.contains("#D\n"), "{text}");
    }

    #[test]
    fn a_hyphen_at_a_line_end() {
        // One in a long file is the word's own; many are divided words, joined by the import.
        let whole = ["  ,! well-", "\"kn riv]"];
        let long: Vec<String> = (0..10).map(|n| if n == 0 { page(&whole, "", "") } else { page(&["  ,! riv]"], "", "") }).collect();
        assert!(coded(&long).0.contains(",! WELL--\n\"KN"));
        assert!(coded(&long[..1]).0.contains(",! WELL-\n\"KN"));
    }

    #[test]
    fn nothing_is_read_from_lines_too_wide_for_braille() {
        let r = read(&[b'a'; 60]);
        assert!(r.too_wide && r.coded == b"\n");
        assert_eq!(read(b"").coded, b"\n");
    }
}
