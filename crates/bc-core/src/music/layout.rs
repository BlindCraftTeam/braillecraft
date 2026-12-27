//! Lines and pages of braille music (plan line D20; spec D20 sections 15 to 24): each part alone, as single-line
//! segments, keyboard parallels, a song or a lead sheet; or all parts under each other as a score.

use std::collections::BTreeSet;

use super::encode::{self, join, low_dots, lower, upper, Atom, Cells, Style};
use super::literal;
use super::musicxml::ending;
use super::score::*;

/// How keyboard music is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hands {
    /// The hands under each other, measure under measure.
    #[default]
    BarOverBar,
    /// Some measures of the right hand, then the same measures of the left hand.
    Sections,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub width: usize,
    pub height: usize,
    pub hands: Hands,
    /// All parts under each other in place of each part alone.
    pub full_score: bool,
    pub pedal: bool,
}

impl Options {
    /// The options as Global, Music Importer keeps them: "full" or "parts", "sections" or "bars", and "no" for no pedal
    /// marks. Anything else is the first choice of each.
    pub fn kept(width: usize, height: usize, score: &str, keyboard: &str, pedal: &str) -> Options {
        let is = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b);
        Options {
            width,
            height,
            hands: if is(keyboard, "sections") { Hands::Sections } else { Hands::BarOverBar },
            full_score: is(score, "full"),
            pedal: !is(pedal, "no"),
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options { width: 40, height: 25, hands: Hands::BarOverBar, full_score: false, pedal: true }
    }
}

/// Lines that stay on one page.
#[derive(Clone, Debug, Default)]
struct Block {
    lines: Vec<String>,
    /// An empty line before it, but at the top of a page.
    apart: bool,
    /// It stays on the page of the block after it.
    keep: bool,
    /// The first measure of its music.
    measure: Option<usize>,
    /// It begins a page.
    page: bool,
}

fn len(text: &str) -> usize {
    text.chars().count()
}

fn blanks(n: usize) -> String {
    " ".repeat(n)
}

fn centered(text: &str, width: usize) -> String {
    format!("{}{text}", blanks(width.saturating_sub(len(text)) / 2))
}

/// Text in lines of at most `first` and then `rest` cells, broken at blanks.
fn fold(text: &str, first: usize, rest: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        let mut word = word;
        loop {
            let room = if out.len() == 1 { first } else { rest }.max(1);
            let last = out.last_mut().expect("a line");
            let gap = usize::from(!last.is_empty());
            if len(last) + gap + len(word) <= room {
                last.push_str(&blanks(gap));
                last.push_str(word);
                break;
            }
            if last.is_empty() {
                last.push_str(&word[..room]);
                word = &word[room..];
            }
            out.push(String::new());
        }
    }
    out
}

/// One line of notes through a part: a staff as braille, with what stands before it.
struct Row {
    label: String,
    cells: Vec<Cells>,
}

/// What the measures of a part have beside the notes, as cells.
struct Frame<'a> {
    measures: &'a [Measure],
    width: usize,
    /// Measures that begin a braille page, so that nothing in them leans on the page before.
    starts: &'a BTreeSet<usize>,
    /// The measure that is cut at the end of the music shown: a hyphen stands after it.
    hyphen: Option<usize>,
    /// A single line that is a figured bass: its sign stands before the first measure (Par. 30.2).
    figured: bool,
}

impl Frame<'_> {
    /// Whether the measure has a heading of its own.
    fn headed(&self, m: usize) -> bool {
        m == 0 || !self.measures[m].tempo.is_empty() || !self.measures[m].metronome.is_empty()
    }

    /// Whether the measure begins a coda set off from the rest.
    fn coda(&self, m: usize) -> bool {
        self.measures[m].coda && m > 0 && self.measures[m - 1].bar != Bar::Plain
    }

    /// Whether the braille starts anew here.
    fn boundary(&self, m: usize) -> bool {
        let info = &self.measures[m];
        self.headed(m) || !info.rehearsal.is_empty() || info.repeat || info.segno || self.coda(m) || matches!(self.measures[m - 1].bar, Bar::Double | Bar::Final)
    }

    fn key_and_time(&self, m: usize) -> String {
        let info = &self.measures[m];
        info.key.map(|k| k.cells()).unwrap_or_default() + &info.time.as_ref().map(Time::cells).unwrap_or_default()
    }

    /// The heading's lines: words, metronome mark, key and time (Par. 1.7).
    fn heading(&self, m: usize) -> Vec<String> {
        if !self.headed(m) {
            return Vec::new();
        }
        let info = &self.measures[m];
        let mut words = literal::ueb(&info.tempo).replace("\"<", "7").replace("\">", "7");
        if !words.is_empty() && !words.ends_with(['4', '6', '8']) {
            words.push('4');
        }
        let signs = [info.metronome.clone(), self.key_and_time(m)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        let whole = format!("{words} {signs}").trim().to_string();
        let room = self.width.saturating_sub(6).max(1);
        let lines = if len(&whole) <= room { vec![whole] } else { fold(&words, room, room).into_iter().chain([signs]).collect() };
        lines.into_iter().filter(|l| !l.is_empty()).map(|l| centered(&l, self.width)).collect()
    }

    /// The lines above the music of a measure where the braille starts anew.
    fn above(&self, m: usize) -> Vec<String> {
        let mut out = self.heading(m);
        if self.coda(m) {
            out.push(">CODA>".to_string());
        }
        let mark = expression_of(&self.measures[m].rehearsal);
        if !mark.is_empty() {
            out.push(format!(">{mark}>"));
        }
        out
    }

    /// Signs before the measure's first note: those between blanks, then those that touch it.
    fn before(&self, m: usize) -> (String, String) {
        let info = &self.measures[m];
        let mut words = Vec::new();
        if !self.headed(m) {
            words.push(self.key_and_time(m));
        }
        if info.segno {
            words.push("+".to_string());
        }
        if info.coda && !self.coda(m) {
            words.push("+L".to_string());
        }
        if let Some(page) = info.page.filter(|_| m > 0) {
            words.push(format!("\"3#{}", upper(page)));
        }
        words.retain(|w| !w.is_empty());
        let blank = if words.is_empty() { "" } else { " " };
        (words.join(" ") + blank, ending(&info.ending) + if info.repeat { "<7" } else { "" })
    }

    fn after(&self, m: usize) -> String {
        if self.hyphen == Some(m) {
            return "\"".to_string();
        }
        let info = &self.measures[m];
        let last = m + 1 == self.measures.len();
        let mut out = match info.bar {
            Bar::Repeat => "<2",
            Bar::Final => "<K",
            _ if last => "<K",
            Bar::Double => "<K'",
            Bar::Plain => "",
        }
        .to_string();
        if info.bar_fermata {
            out.push_str(if out.is_empty() { "_<L" } else { "<L" });
        }
        for jump in &info.jumps {
            out.push_str(&format!(" >{jump}>"));
        }
        out
    }

    /// The sign of a figured bass where it stands before `next`, the first cells of the measure.
    fn sign(&self, m: usize, next: &str) -> String {
        if self.figured && m == 0 { format!("{FIGURED}{}", if next.starts_with(low_dots) { "'" } else { "" }) } else { String::new() }
    }

    /// Writes what stands after the measure's last piece. An accidental among figures needs no sign after it to set it
    /// off where a blank follows (Par. 30.2.1).
    fn finish(&self, m: usize, last: &Atom, out: &mut String) {
        let after = self.after(m);
        if last.figures && out.ends_with('K') && (after.is_empty() || after.starts_with(' ')) {
            out.pop();
        }
        out.push_str(&after);
    }

    /// Nothing but rests may stand here, so that the measure can be counted together with others.
    fn bare(&self, m: usize) -> bool {
        let (words, signs) = self.before(m);
        words.is_empty() && signs.is_empty() && self.after(m).is_empty()
    }

    /// Whether a tie into the measure is said again though the line goes on.
    fn anew(&self, m: usize) -> bool {
        m > 0 && (!self.measures[m].ending.is_empty() || self.measures[m - 1].bar != Bar::Plain)
    }

    /// The pieces `from..to` of a measure with what stands around them.
    fn text(&self, m: usize, atoms: &[Atom], from: usize, to: usize, first: bool, anew: bool) -> String {
        let mut out = String::new();
        if from == 0 {
            let (words, signs) = self.before(m);
            out = words + &signs;
        }
        let notes = join(&atoms[from..to], first, anew || from == 0 && self.anew(m));
        if from == 0 && !self.measures[m].ending.is_empty() && !self.measures[m].repeat && notes.starts_with(low_dots) {
            out.push('\'');
        }
        if from == 0 && !self.measures[m].ending.is_empty() && self.measures[m].repeat {
            out = out.replacen("<7", "'<7", 1);
        }
        out.push_str(&notes);
        if from == 0 {
            out.insert_str(0, &self.sign(m, &out));
        }
        if to == atoms.len() {
            self.finish(m, &atoms[to - 1], &mut out);
        } else if to > 0 && atoms[to - 1].rest_after != 4 {
            out.push('"');
        }
        out
    }

    /// The places where a measure may be cut so that what stands before the cut takes at most `room` cells: the best one.
    fn cut(&self, m: usize, atoms: &[Atom], from: usize, room: usize, first: bool, anew: bool) -> Option<usize> {
        let mut best: Option<(u8, usize)> = None;
        for to in from + 1..atoms.len() {
            let good = atoms[to - 1].rest_after;
            if good > 0 && best.is_none_or(|b| good >= b.0) && len(&self.text(m, atoms, from, to, first, anew)) <= room {
                best = Some((good, to));
            }
        }
        best.map(|b| b.1)
    }

    /// Measures of a row in lines: the first after `head`, the others `indent` cells in.
    fn wrap(&self, row: &Row, measures: std::ops::Range<usize>, head: &str, indent: usize) -> Vec<String> {
        let mut lines = vec![head.to_string()];
        // Nothing stands in the line yet; the next note is the first of its line and takes its octave mark.
        let mut empty = true;
        let mut first = true;
        let mut m = measures.start;
        let start = measures.start;
        while m < measures.end {
            let cells = &row.cells[m];
            // Rests of several measures, and a measure repeated several times.
            let count = |fits: &dyn Fn(usize) -> bool| {
                let mut n = 1;
                while m + n < measures.end && self.bare(m + n) && self.bare(m + n - 1) && fits(m + n) {
                    n += 1;
                }
                n
            };
            let mut n = 1;
            let mut whole: Option<Vec<Atom>> = None;
            let plain = |a: &Atom| a.before.is_empty() && a.long.is_empty() && a.after == "7";
            if cells.silent {
                n = count(&|k| row.cells[k].silent);
                if n > 1 {
                    whole = Some(vec![Atom { before: if n < 4 { "M".repeat(n) } else { format!("#{}M", upper(n as u32)) }, ..Atom::default() }]);
                }
            } else if let Some(repeat) = cells.repeat.as_ref().filter(|_| m > start) {
                if plain(repeat) {
                    n = count(&|k| row.cells[k].repeat.as_ref().is_some_and(plain));
                }
                if n < 3 {
                    n = 1;
                    whole = Some(vec![repeat.clone()]);
                } else {
                    whole = Some(vec![Atom { before: format!("7#{}", upper(n as u32)), ..Atom::default() }]);
                }
            }
            let forced = n > 1;
            let atoms = whole.as_ref().unwrap_or(&cells.atoms);
            // Signs before the first of them, bars after the last.
            let bars = if n > 1 { self.after(m + n - 1) } else { String::new() };
            let mut from = 0;
            while from < atoms.len() {
                let line = lines.last_mut().expect("a line");
                let gap = usize::from(!empty);
                let anew = m == start && from == 0;
                let room = self.width.saturating_sub(len(line) + gap);
                let text = self.text(m, atoms, from, atoms.len(), first, anew) + &bars;
                if len(&text) <= room {
                    line.push_str(&blanks(gap));
                    line.push_str(&text);
                    empty = false;
                    first = forced || first && !noted(&atoms[from..]);
                    break;
                }
                // A cut, where the line would stay a third empty or the measure needs more than a line.
                let alone = len(&self.text(m, atoms, from, atoms.len(), true, anew)) > self.width - indent;
                let cut = if empty || room * 3 > self.width || alone { self.cut(m, atoms, from, room, first, anew) } else { None };
                match cut {
                    Some(to) if room * 3 > self.width || empty => {
                        let text = self.text(m, atoms, from, to, first, anew);
                        line.push_str(&blanks(gap));
                        line.push_str(&text);
                        from = to;
                    }
                    _ if empty => {
                        // Nothing here may be cut: the pieces that fit, else as many cells.
                        let to = (from + 1..atoms.len()).rev().find(|&to| len(&self.text(m, atoms, from, to, true, anew)) <= room);
                        match to {
                            Some(to) => {
                                let text = self.text(m, atoms, from, to, true, anew);
                                line.push_str(&text);
                                from = to;
                            }
                            None => {
                                let text = self.text(m, atoms, from, from + 1, true, anew);
                                let mut parts = fold(&text, room, self.width - indent).into_iter();
                                line.push_str(&parts.next().unwrap_or_default());
                                lines.extend(parts.map(|p| blanks(indent) + &p));
                                from += 1;
                                (empty, first) = (false, first && !noted(&atoms[from - 1..from]));
                            }
                        }
                    }
                    _ => {}
                }
                if from < atoms.len() {
                    lines.push(blanks(indent));
                    (empty, first) = (true, true);
                }
            }
            m += n;
        }
        lines
    }

    fn number(&self, m: usize) -> String {
        let digits: String = self.measures[m].number.chars().take_while(char::is_ascii_digit).collect();
        match digits.parse::<u32>() {
            Ok(n) => upper(n),
            Err(_) if m == 0 && self.measures[m].short => "J".to_string(),
            // Print gives none: the one counted from the last that has one.
            Err(_) => {
                let last = (0..m).rev().find_map(|k| self.measures[k].number.parse::<u32>().ok().map(|n| (k, n)));
                upper(last.map_or(m as u32 + 1, |(k, n)| n + self.measures[k + 1..m].iter().filter(|x| !x.short).count() as u32))
            }
        }
    }
}

/// Whether there is a note among the pieces.
fn noted(atoms: &[Atom]) -> bool {
    atoms.iter().any(|a| !a.octave.is_empty())
}

/// Words as they stand between word signs, with their capitals: a rehearsal mark.
fn expression_of(text: &str) -> String {
    let letters = text.chars().any(char::is_alphabetic);
    if letters { literal::ueb(text) } else { text.trim().parse().map(|n: u32| format!("#{}", upper(n))).unwrap_or_default() }
}

/// Whether a line of music may well end after this measure: a rest, a long note or the end of a slur.
fn rests(staff: &Staff, m: usize) -> bool {
    let last = staff.voices.values().flat_map(|v| v.iter().rfind(|e| e.measure == m));
    last.into_iter().any(|e| e.rest.is_some() || e.value.power <= 1 || !e.slurred.is_empty())
}

/// The staff without its pedal signs, when they are not asked for.
fn prepared(staff: &Staff, options: &Options) -> Staff {
    let mut staff = staff.clone();
    if !options.pedal {
        for e in staff.voices.values_mut().flatten() {
            (e.pedal_down, e.pedal_up) = (None, false);
        }
    }
    staff
}

/// The slurs of every staff but one.
fn slurs_beside(part: &Part, staff: usize) -> BTreeSet<u32> {
    let others = part.staves.iter().enumerate().filter(|(i, _)| *i != staff);
    others.flat_map(|(_, s)| s.voices.values().flatten()).flat_map(|e| e.slurs.iter().chain(&e.slurred).copied()).collect()
}

fn row(part: &Part, staff: usize, label: String, style: Style, starts: &BTreeSet<usize>, options: &Options) -> Row {
    Row { label, cells: encode::staff(&prepared(&part.staves[staff], options), &part.measures, &style, starts, &slurs_beside(part, staff)) }
}

/// Single-line music in segments (Par. 24).
fn single(part: &Part, frame: &Frame, options: &Options) -> Vec<Block> {
    let mut out = Vec::new();
    for (s, staff) in part.staves.iter().enumerate() {
        let style = Style { up: staff.low, plucked: part.kind == Kind::Plucked, repeats: true, ..Style::default() };
        let row = row(part, s, String::new(), style, frame.starts, options);
        let frame = &Frame { figured: staff.figured(), ..*frame };
        let mut m = 0;
        while m < part.measures.len() {
            let above = frame.above(m);
            let head = format!("#{} ", frame.number(m));
            let mut end = m + 1;
            let mut lines = frame.wrap(&row, m..end, &head, 2);
            while end < part.measures.len() && !frame.boundary(end) {
                let more = frame.wrap(&row, m..end + 1, &head, 2);
                if more.len() > 5 {
                    break;
                }
                lines = more;
                end += 1;
                let full = lines.len() == 5 || lines.len() == 4 && (rests(staff, end - 1) || len(&lines[3]) * 2 > frame.width);
                if full || lines.len() == 3 && len(&lines[2]) * 4 > frame.width * 3 && rests(staff, end - 1) {
                    break;
                }
            }
            push_with(&mut out, above, lines, m);
            m = end;
        }
    }
    out
}

/// Music with the lines above it: on one page where they fit on one.
fn push_with(out: &mut Vec<Block>, above: Vec<String>, lines: Vec<String>, measure: usize) {
    if !above.is_empty() {
        out.push(Block { lines: above, keep: true, ..Block::default() });
    }
    out.push(Block { lines, measure: Some(measure), ..Block::default() });
}

/// Fills the hole up to `column`: with guide dots where it is wide (Par. 28.1.3).
fn fill(line: &mut String, column: usize) {
    let hole = column.saturating_sub(len(line));
    if hole >= 7 {
        line.push_str(&format!(" {} ", "'".repeat(hole - 2)));
    } else {
        line.push_str(&blanks(hole));
    }
}

/// What a set of parallels is made of.
struct Parallels<'a> {
    rows: Vec<Row>,
    /// Measure numbers stand at the margin, else above the music.
    numbers: bool,
    /// Rows that only rest through a parallel are left out.
    drop_silent: bool,
    /// Lines of song words, each with its name, and the parts' chord symbols.
    words: Vec<(String, Vec<String>)>,
    frame: &'a Frame<'a>,
}

impl Parallels<'_> {
    /// The pieces of a row's measure: its repeat sign where it may stand.
    fn atoms(&self, row: usize, m: usize) -> std::borrow::Cow<'_, [Atom]> {
        let cells = &self.rows[row].cells[m];
        match &cells.repeat {
            Some(r) if !self.frame.starts.contains(&m) && !self.frame.boundary(m) => vec![r.clone()].into(),
            _ => cells.atoms.as_slice().into(),
        }
    }

    fn symbols(&self, m: usize) -> String {
        let mut out = String::new();
        if self.numbers {
            for s in &self.frame.measures[m].symbols {
                out.push_str(&s.cells);
                if s.cells.contains('/') {
                    out.push(' ');
                }
            }
        }
        out.trim_end().to_string()
    }

    fn blocks(&self) -> Vec<Block> {
        let frame = self.frame;
        let count = frame.measures.len();
        let digits = if self.numbers { (0..count).map(|m| len(&frame.number(m))).max().unwrap_or(1) + 1 } else { 0 };
        let mut out = Vec::new();
        // Where the next parallel begins: a measure, and how many of each row's pieces are written already.
        let mut m = 0;
        let mut done = vec![0usize; self.rows.len()];
        while m < count {
            let label = |rows: &[usize]| rows.iter().map(|&r| len(&self.rows[r].label)).max().unwrap_or(0) + usize::from(!self.numbers);
            let every: Vec<usize> = (0..self.rows.len()).collect();
            let divided = done.iter().any(|&d| d > 0);
            let above = if divided { Vec::new() } else { frame.above(m) };
            // The measures that fit beside each other when every row is there.
            let mut end = m + 1;
            while end < count && !frame.boundary(end) && !every.iter().any(|&r| self.atoms(r, end).first().is_some_and(|a| !a.long.is_empty())) {
                if !self.fits(&every, digits + label(&every), m, end + 1, &done) {
                    break;
                }
                end += 1;
            }
            let mut rows = every.clone();
            if self.drop_silent {
                rows.retain(|&r| (m..end).any(|k| !self.rows[r].cells[k].silent));
                if rows.is_empty() {
                    rows.push(0);
                }
            }
            let start = digits + label(&rows);
            let mut lines = Vec::new();
            for (name, words) in &self.words {
                let mut text = words[m..end].concat().trim().to_string();
                if !text.is_empty() {
                    if words[m..end].last().is_some_and(|w| !w.ends_with(' ')) && end < count && words[end..].iter().any(|w| !w.is_empty()) {
                        text.push('-');
                    }
                    let mut folded = fold(&format!("{name}{text}"), frame.width, frame.width - 4).into_iter();
                    lines.extend(folded.next());
                    lines.extend(folded.map(|l| blanks(4) + &l));
                }
            }
            if !self.numbers {
                lines.insert(0, format!("{}#{}{}", blanks(start + 1), frame.number(m), if divided { "'" } else { "" }));
            }
            let number = if self.numbers { format!("{:>w$}{}", frame.number(m), if divided { "'" } else { " " }, w = digits - 1) } else { String::new() };
            let mut next = vec![0; self.rows.len()];
            let mut to = end;
            if end == m + 1 && !self.fits(&rows, start, m, end, &done) {
                match self.divide(&rows, start, m, &done) {
                    Some(cuts) => {
                        for (&r, cut) in rows.iter().zip(cuts) {
                            next[r] = cut;
                        }
                        to = m;
                    }
                    None => {
                        // Each row by itself, its further lines two cells in from the label.
                        for (n, &r) in rows.iter().enumerate() {
                            let head = self.head(r, n, &number, digits, start);
                            let atoms = self.atoms(r, m).to_vec();
                            let one = Row { label: String::new(), cells: (0..=m).map(|k| if k == m { Cells { atoms: atoms[done[r]..].to_vec(), ..Cells::default() } } else { Cells::default() }).collect() };
                            let mut wrapped = frame.wrap(&one, m..m + 1, &head, digits + 2);
                            if wrapped[0].get(len(&head)..).is_some_and(|t| t.starts_with(low_dots)) && self.numbers && len(&wrapped[0]) < frame.width {
                                wrapped[0].insert(len(&head), '\'');
                            }
                            lines.extend(wrapped);
                        }
                        push_with(&mut out, above, lines, m);
                        done = vec![0; self.rows.len()];
                        m = end;
                        continue;
                    }
                }
            }
            let grid = self.grid(&rows, m, end, &done, (to == m).then_some(&next));
            // Expressions that begin the parallel stand on lines of their own.
            for (n, &r) in rows.iter().enumerate() {
                if let Some(long) = self.atoms(r, m).get(done[r]).map(|a| a.long.clone()).filter(|l| !l.is_empty()) {
                    let place = if n == 0 { digits + 2 } else { start };
                    lines.extend(fold(&long, frame.width - place, frame.width - place).into_iter().map(|l| blanks(place) + &l));
                }
                lines.push((self.head(r, n, &number, digits, start) + &grid.0[n]).trim_end().to_string());
            }
            if !grid.1.trim().is_empty() {
                lines.push((blanks(start) + &grid.1).trim_end().to_string());
            }
            let mut block = Block { lines, measure: Some(m), apart: !self.numbers, ..Block::default() };
            if !above.is_empty() {
                out.push(Block { lines: above, keep: true, apart: !self.numbers && m > 0, ..Block::default() });
                block.apart = false;
            }
            out.push(block);
            done = next;
            m = to;
        }
        out
    }

    fn head(&self, r: usize, n: usize, number: &str, digits: usize, start: usize) -> String {
        let number = if n == 0 { number.to_string() } else { blanks(digits) };
        format!("{:<start$}", number + &self.rows[r].label)
    }

    /// The columns of a parallel. `cut` says how many pieces of the one measure are written, where it is divided. The
    /// lines without their heads, and the line of chord symbols.
    fn grid(&self, rows: &[usize], m: usize, end: usize, done: &[usize], cut: Option<&Vec<usize>>) -> (Vec<String>, String) {
        let frame = self.frame;
        let mut lines = vec![String::new(); rows.len()];
        let mut symbols = String::new();
        let mut column = 0;
        let same = |k: usize| rows.iter().all(|&r| self.rows[r].cells[k].repeat.as_ref().is_some_and(|a| a.before.is_empty() && a.long.is_empty() && a.after == "7"));
        let mut waiting = vec![true; rows.len()];
        let mut k = m;
        while k < end {
            // The same measure three times and more in every row.
            let mut n = 1;
            if k > m && same(k) && !frame.starts.contains(&k) {
                while k + n < end && same(k + n) && frame.bare(k + n) && frame.bare(k + n - 1) && frame.measures[k + n].symbols.is_empty() {
                    n += 1;
                }
            }
            if n < 3 {
                n = 1;
            }
            let mut texts: Vec<String> = Vec::new();
            let mut leads = Vec::new();
            for (&r, first) in rows.iter().zip(&mut waiting) {
                let mut atoms = self.atoms(r, k).to_vec();
                let from = if k == m { done[r] } else { 0 };
                if n > 1 {
                    atoms = vec![Atom { before: format!("7#{}", upper(n as u32)), ..Atom::default() }];
                } else if k == m {
                    atoms[from].long.clear();
                }
                let to = cut.map_or(atoms.len(), |c| c[r]);
                let mut text = frame.text(k, &atoms, from, to, *first, k == m);
                *first = *first && !noted(&atoms[from..to]) || n > 1;
                if n > 1 {
                    text += &frame.after(k + n - 1);
                }
                let signs = if from == 0 { let (a, b) = frame.before(k); len(&a) + len(&b) } else { 0 };
                let mut lead = atoms[from].lead;
                if k == m && self.numbers && text.starts_with(low_dots) {
                    text.insert(0, '\'');
                    lead += usize::from(lead > 0);
                }
                leads.push(if k == m && signs == 0 { lead } else { 0 });
                texts.push(text);
            }
            // At the start the first signs of the sound stand under each other (Par. 29.3.3).
            if k == m && self.numbers && leads.contains(&0) {
                let most = leads.iter().copied().max().unwrap_or(0);
                for (text, lead) in texts.iter_mut().zip(&leads) {
                    if *lead == 0 && most > 0 {
                        // The dot 3 after the hand sign is taken by the blanks.
                        let own = usize::from(text.starts_with('\'') && most >= 1);
                        *text = blanks(most) + &text[own..];
                    }
                }
            }
            for (line, text) in lines.iter_mut().zip(&texts) {
                fill(line, column);
                line.push_str(text);
            }
            let chords = self.symbols(k);
            if !chords.is_empty() {
                symbols.push_str(&blanks(column.saturating_sub(len(&symbols))));
                symbols.push_str(&chords);
            }
            column += texts.iter().map(|t| len(t)).max().unwrap_or(0).max(len(&chords)) + 1;
            k += n;
        }
        (lines, symbols)
    }

    fn fits(&self, rows: &[usize], start: usize, m: usize, end: usize, done: &[usize]) -> bool {
        let (lines, symbols) = self.grid(rows, m, end, done, None);
        // The words run over only where all voices have the same.
        let room = if self.words.len() == 1 { self.frame.width * 2 - 8 } else { self.frame.width };
        let words = self.words.iter().all(|(name, words)| end == m + 1 || len(&words[m..end].concat()) + len(name) < room);
        words && lines.iter().chain([&symbols]).all(|l| start + len(l) <= self.frame.width)
    }

    /// Cuts the measure at a place in time that every row has (Par. 28.1.1).
    fn divide(&self, rows: &[usize], start: usize, m: usize, done: &[usize]) -> Option<Vec<usize>> {
        let mut best: Option<(u8, i64, Vec<usize>)> = None;
        let first = self.atoms(rows[0], m);
        for k in done[rows[0]] + 1..first.len() {
            let at = first[k].at;
            let cuts: Option<Vec<(usize, u8)>> = rows
                .iter()
                .map(|&r| {
                    let atoms = self.atoms(r, m);
                    let to = atoms.iter().position(|a| a.at >= at)?;
                    let whole = atoms[to].at == at && to > done[r] && atoms[to..].iter().all(|a| a.at >= at && a.rest_after != 4) && atoms[..to].iter().all(|a| a.rest_after != 4);
                    (whole && atoms[to - 1].rest_after > 0).then(|| (to, atoms[to - 1].rest_after))
                })
                .collect();
            let Some(cuts) = cuts else { continue };
            let good = cuts.iter().map(|c| c.1).min().unwrap_or(0);
            let mut full = vec![0; self.rows.len()];
            for (&r, c) in rows.iter().zip(&cuts) {
                full[r] = c.0;
            }
            let (lines, _) = self.grid(rows, m, m + 1, done, Some(&full));
            let fits = lines.iter().all(|l| start + len(l) <= self.frame.width);
            if fits && best.as_ref().is_none_or(|b| (good, at) >= (b.0, b.1)) {
                best = Some((good, at, cuts.iter().map(|c| c.0).collect()));
            }
        }
        best.map(|b| b.2)
    }
}

const SIGNS: [&str; 3] = [".>", "_>", "^>"];
const FIGURED: &str = ";>";

/// The sign before a hand's or the pedals' line; a figured bass has its own in their place.
fn side(part: &Part, staff: usize) -> String {
    if part.staves[staff].figured() { FIGURED } else { SIGNS[staff.min(2)] }.to_string()
}

/// Keyboard music, bar over bar (Par. 28, 29); a third staff is an organ's pedals.
fn keyboard(part: &Part, frame: &Frame, options: &Options) -> Vec<Block> {
    let rows = (0..part.staves.len())
        .map(|s| row(part, s, side(part, s), Style { up: s > 0, each_measure: true, repeats: true, ..Style::default() }, frame.starts, options))
        .collect();
    Parallels { rows, numbers: true, drop_silent: false, words: Vec::new(), frame }.blocks()
}

/// Keyboard music, some measures of one hand and then of the other (Appendix, 40).
fn sections(part: &Part, frame: &Frame, options: &Options) -> Vec<Block> {
    let rows: Vec<Row> = (0..part.staves.len())
        .map(|s| row(part, s, side(part, s), Style { up: s > 0, repeats: true, ..Style::default() }, frame.starts, options))
        .collect();
    let hand = |row: &Row, measures: std::ops::Range<usize>| {
        let mut lines = frame.wrap(row, measures.clone(), &row.label, 2);
        if lines[0][row.label.len()..].starts_with(low_dots) {
            lines = frame.wrap(row, measures, &format!("{}'", row.label), 2);
        }
        lines
    };
    let mut out = Vec::new();
    let mut m = 0;
    while m < part.measures.len() {
        let mut end = m + 1;
        while end < part.measures.len() && !frame.boundary(end) && rows.iter().all(|r| hand(r, m..end + 1).len() <= 5) {
            end += 1;
        }
        let digits = |k: usize| {
            let n = &part.measures[k].number;
            n.parse::<u32>().map(lower).unwrap_or_else(|_| if k == 0 { "0".into() } else { lower(k as u32 + 1) })
        };
        let range = if end == m + 1 { format!("#{}", digits(m)) } else { format!("#{}-{}", digits(m), digits(end - 1)) };
        let mut above = frame.above(m);
        above.push(centered(&range, frame.width));
        let mut lines = Vec::new();
        for r in &rows {
            lines.extend(hand(r, m..end));
        }
        push_with(&mut out, above, lines, m);
        m = end;
    }
    out
}

/// A syllable of a song: where its note is, its letters, and whether its word goes on.
struct Syllable {
    place: (usize, i64),
    text: String,
    goes_on: bool,
}

/// The words of one verse as they are sung.
fn sung(staff: &Staff, verse: &str) -> Vec<Syllable> {
    let mut out: Vec<Syllable> = Vec::new();
    let mut events: Vec<&Event> = staff.voices.values().flatten().collect();
    events.sort_by_key(|e| (e.measure, e.at));
    for e in events {
        for l in e.lyrics.iter().filter(|l| l.verse == verse) {
            let place = (e.measure, e.at);
            if out.last().is_some_and(|s| s.place == place) {
                continue;
            }
            let mut text = literal::ueb(l.text.trim_end_matches(['-', '_']));
            if l.syllables > 1 {
                // Several syllables on one note stand between signs, their last punctuation outside.
                let end = text.trim_end_matches(['1', '2', '3', '4', '6', '8']).len();
                text = format!("8{}0{}", &text[..end], &text[end..]);
            }
            if !text.is_empty() {
                out.push(Syllable { place, text, goes_on: l.goes_on });
            }
        }
    }
    if let Some(last) = out.last_mut() {
        last.goes_on = false;
    }
    out
}

fn verses(part: &Part) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in part.staves.iter().flat_map(|s| s.voices.values()).flatten().flat_map(|e| &e.lyrics) {
        if !out.contains(&l.verse) {
            out.push(l.verse.clone());
        }
    }
    out.sort();
    out
}

fn joined(syllables: &[Syllable]) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut inside = false;
    for s in syllables {
        match words.last_mut().filter(|_| inside) {
            Some(w) => w.push_str(&s.text),
            None => words.push(s.text.clone()),
        }
        inside = s.goes_on;
    }
    words
}

/// Words sung again at once are written once (Par. 35.4).
fn said_again(words: &[String]) -> String {
    let bare = |w: &str| w.trim_end_matches(['1', '2', '3', '4', '6', '8']).trim_start_matches(',').to_string();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    'words: while i < words.len() {
        for n in (1..=(words.len() - i) / 2).rev() {
            let same = |k: usize| (0..n).all(|j| words.get(i + k * n + j).is_some_and(|w| bare(w) == bare(&words[i + j]) && !bare(w).is_empty()));
            let times = (1..).take_while(|&k| same(k)).count();
            if times > 0 {
                let sign = match times {
                    1 => "9".to_string(),
                    2 => "99".to_string(),
                    t => format!("#{}9", upper(t as u32)),
                };
                let mut passage = words[i..i + n].to_vec();
                let last = &words[i + times * n + n - 1];
                let end = passage.len() - 1;
                passage[end] = format!("{}{}", passage[end].trim_end_matches(['1', '2', '3', '4', '6', '8']), &last[last.trim_end_matches(['1', '2', '3', '4', '6', '8']).len()..]);
                out.push(format!("{sign}{}9", passage.join(" ")));
                i += n * (times + 1);
                continue 'words;
            }
        }
        out.push(words[i].clone());
        i += 1;
    }
    out.join(" ")
}

/// A song: words, chord symbols if it has any, and music, line by line (Par. 35, 36).
fn song(part: &Part, frame: &Frame, options: &Options) -> Vec<Block> {
    let mut out = Vec::new();
    let all = verses(part);
    let chords = part.measures.iter().any(|m| !m.symbols.is_empty());
    for (s, staff) in part.staves.iter().enumerate() {
        let row = row(part, s, String::new(), Style { up: staff.low, vocal: true, repeats: true, ..Style::default() }, frame.starts, options);
        let frame = &Frame { figured: staff.figured(), ..*frame };
        let syllables = all.first().map(|v| sung(staff, v)).unwrap_or_default();
        // Where a pair of lines may begin: the note of a word's first syllable, or the barline before it.
        let mut places: Vec<(usize, (usize, usize))> = Vec::new();
        for (i, y) in syllables.iter().enumerate() {
            if i > 0 && syllables[i - 1].goes_on {
                continue;
            }
            let atoms = &row.cells[y.place.0].atoms;
            let k = atoms.iter().position(|a| a.at >= y.place.1).unwrap_or(0);
            let sung_before = i > 0 && syllables[i - 1].place.0 == y.place.0;
            let held = i > 0 && atoms[..k].iter().any(|a| !a.octave.is_empty());
            let k = if sung_before || held { k } else { 0 };
            if k > 0 && atoms[k - 1].rest_after == 0 {
                continue;
            }
            places.push((i, (y.place.0, k)));
        }
        if let Some(first) = places.first_mut() {
            // What stands before the first word is played from there.
            first.1 = (0, 0);
        } else {
            places.push((0, (0, 0)));
        }
        let end = (syllables.len(), (part.measures.len(), 0));
        let mut p = 0;
        while p < places.len() {
            let start = places[p];
            // The furthest place whose words and music fit, phrases first.
            let mut fit: Vec<(usize, bool, bool, usize)> = Vec::new();
            for q in p + 1..=places.len() {
                let to = places.get(q).copied().unwrap_or(end);
                if (start.1 .0 + 1..=to.1 .0).any(|m| m < part.measures.len() && frame.boundary(m) && (m, 0) != to.1 && (m, 0) > start.1) {
                    break;
                }
                let words = said_again(&joined(&syllables[start.0..to.0]));
                let music = verse_music(frame, &row, start.1, to.1);
                let wide = chords && with_symbols(&syllables[start.0..to.0], part, start.1, to.1, &row).iter().any(|l| len(l) > frame.width);
                if wide || len(&words) > frame.width || music.len() > 2 {
                    break;
                }
                let phrase = words.ends_with(['1', '2', '3', '4', '6', '8']) || q == places.len();
                fit.push((q, phrase, music.len() == 1, len(&words)));
                if to.1 .0 < part.measures.len() && to.1 .1 == 0 && frame.boundary(to.1 .0) {
                    break;
                }
            }
            let long = |f: &&(usize, bool, bool, usize)| f.3 * 3 >= frame.width;
            let bar = |f: &&(usize, bool, bool, usize)| places.get(f.0).is_none_or(|p| p.1 .1 == 0);
            let choice = fit
                .iter()
                .rev()
                .find(|f| f.1 && long(f) && bar(f))
                .or_else(|| fit.iter().rev().find(|f| f.1 && long(f)))
                .or_else(|| fit.last().filter(|f| places.get(f.0).is_none_or(|p| p.1 .1 == 0 && p.1 .0 < part.measures.len() && frame.boundary(p.1 .0))))
                .or_else(|| fit.iter().rev().find(|f| f.2 && long(f)))
                .or_else(|| fit.last());
            let q = choice.map_or(p + 1, |f| f.0);
            let to = places.get(q).copied().unwrap_or(end);
            let mut lines = Vec::new();
            let sung = &syllables[start.0..to.0];
            if chords {
                for line in with_symbols(sung, part, start.1, to.1, &row) {
                    let mut folded = fold(&line, frame.width, frame.width - 4).into_iter();
                    if len(&line) <= frame.width {
                        lines.push(line);
                    } else {
                        lines.extend(folded.next());
                        lines.extend(folded.map(|l| blanks(4) + &l));
                    }
                }
            } else if !sung.is_empty() {
                let mut folded = fold(&said_again(&joined(sung)), frame.width, frame.width - 4).into_iter();
                lines.extend(folded.next());
                lines.extend(folded.map(|l| blanks(4) + &l));
            }
            lines.extend(verse_music(frame, &row, start.1, to.1));
            let above = if start.1 .1 == 0 { frame.above(start.1 .0) } else { Vec::new() };
            push_with(&mut out, above, lines, start.1 .0);
            p = q;
        }
        for (n, verse) in all.iter().enumerate().skip(1) {
            let words = joined(&sung(staff, verse));
            if words.is_empty() {
                continue;
            }
            let number = verse.parse().unwrap_or(n as u32 + 1);
            let text = format!("\"<#{}\"> {}", upper(number), words.join(" "));
            let mut folded = fold(&text, frame.width, frame.width - 2).into_iter();
            let mut lines: Vec<String> = folded.next().into_iter().collect();
            lines.extend(folded.map(|l| blanks(2) + &l));
            out.push(Block { lines, ..Block::default() });
        }
    }
    out
}

/// The music of a pair of lines, from cell 3 with its further lines from cell 5.
fn verse_music(frame: &Frame, row: &Row, from: (usize, usize), to: (usize, usize)) -> Vec<String> {
    // A row of its own with the first and the last measure cut.
    let last = if to.1 > 0 { to.0 + 1 } else { to.0 };
    let mut hyphen = None;
    let cells = (0..last)
        .map(|m| {
            let mut c = if m < from.0 { Cells::default() } else { row.cells[m].clone() };
            let (a, b) = (if m == from.0 { from.1 } else { 0 }, if m == to.0 && to.1 > 0 { to.1 } else { c.atoms.len() });
            if (a, b) != (0, c.atoms.len()) {
                if m == to.0 && b < c.atoms.len() && c.atoms[b - 1].rest_after != 4 {
                    hyphen = Some(m);
                }
                c = Cells { atoms: c.atoms[a..b].to_vec(), ..Cells::default() };
            }
            c
        })
        .collect();
    let mut measures = frame.measures.to_vec();
    if from.1 > 0 {
        measures[from.0] = Measure { bar: measures[from.0].bar, bar_fermata: measures[from.0].bar_fermata, jumps: measures[from.0].jumps.clone(), ..Measure::default() };
    }
    if to.1 > 0 {
        let m = &mut measures[to.0];
        (m.bar, m.bar_fermata, m.jumps) = (Bar::Plain, false, Vec::new());
        measures.push(Measure::default());
    }
    let part = Frame { measures: &measures, hyphen, ..*frame };
    part.wrap(&Row { label: String::new(), cells }, from.0..last, "  ", 4)
}

/// Words with their chord symbols on the line below, each under its syllable (Par. 36.3).
fn with_symbols(sung: &[Syllable], part: &Part, from: (usize, usize), to: (usize, usize), row: &Row) -> Vec<String> {
    let time = |p: (usize, usize)| (p.0, row.cells.get(p.0).and_then(|c| c.atoms.get(p.1)).map_or(0, |a| a.at));
    let (from, to) = (time(from), time(to));
    let mut symbols: Vec<((usize, i64), &str)> = Vec::new();
    for (m, info) in part.measures.iter().enumerate() {
        symbols.extend(info.symbols.iter().map(|s| ((m, s.at), s.cells.as_str())).filter(|s| s.0 >= from && s.0 < to));
    }
    let mut words = String::new();
    let mut line = String::new();
    let put = |line: &mut String, column: usize, text: &str| {
        // One symbol may touch the next, but not hide it.
        line.push_str(&blanks(column.saturating_sub(len(line))));
        line.push_str(text);
    };
    let mut next = symbols.iter().peekable();
    if let Some(first) = sung.first() {
        // Chords before the first word.
        while let Some((_, cells)) = next.next_if(|s| s.0 < first.place) {
            put(&mut line, 0, cells);
        }
        if !line.is_empty() {
            words.push_str(&"-".repeat(len(&line).max(2)));
            words.push(' ');
        }
    }
    for (i, y) in sung.iter().enumerate() {
        let until = sung.get(i + 1).map_or(to, |n| n.place);
        let own: Vec<&((usize, i64), &str)> = std::iter::from_fn(|| next.next_if(|s| s.0 < until)).collect();
        let inside = i > 0 && sung[i - 1].goes_on;
        let gap = (len(&line) + usize::from(!line.is_empty())).saturating_sub(len(&words));
        if !own.is_empty() && gap > 0 && !line.is_empty() {
            match (inside, gap) {
                (true, 1..=3) => words.push_str(&format!("-{}", blanks(gap - 1))),
                (_, 4..) => {
                    let blank = usize::from(!words.ends_with(' '));
                    words.push_str(&format!("{}{} ", blanks(if inside { 0 } else { blank }), "-".repeat(gap - 1 - if inside { 0 } else { blank })));
                }
                _ => words.push_str(&blanks(gap)),
            }
        }
        let column = len(&words);
        for s in own {
            let during = s.0 != y.place;
            put(&mut line, column, &if during { format!("-{}", s.1) } else { s.1.to_string() });
        }
        words.push_str(&y.text);
        if !y.goes_on {
            words.push(' ');
        }
    }
    if sung.is_empty() {
        for s in next {
            put(&mut line, 0, s.1);
        }
        words = "-- ".to_string();
    }
    [words, line].iter().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty()).collect()
}

/// Music with chord symbols below it (Par. 27).
fn lead_sheet(part: &Part, frame: &Frame, options: &Options) -> Vec<Block> {
    let row = row(part, 0, String::new(), Style { up: part.staves[0].low, repeats: true, ..Style::default() }, frame.starts, options);
    let frame = &Frame { figured: part.staves[0].figured(), ..*frame };
    let mut out = Vec::new();
    let mut m = 0;
    while m < part.measures.len() {
        let head = format!("#{} ", frame.number(m));
        let mut music = head.clone();
        let mut below = String::new();
        let mut end = m;
        let mut waiting = true;
        while end < part.measures.len() && (end == m || !frame.boundary(end)) {
            let cells = &row.cells[end];
            let info = &part.measures[end];
            // Where the measure's symbols do not change a repeat may stand.
            let repeat = cells.repeat.clone().filter(|_| end > m && info.symbols.iter().all(|s| s.at == 0));
            let atoms = repeat.map_or(cells.atoms.clone(), |r| vec![r]);
            let (mut a, mut b) = (music.clone(), below.clone());
            let mut first = waiting;
            if end > m {
                let column = len(&a).max(len(&b)) + 1;
                fill(&mut a, column);
            }
            let (words, signs) = frame.before(end);
            let before = words + &signs;
            a.push_str(&frame.sign(end, &(before.clone() + &encode::place(&atoms[..1], first, end == m).0)));
            a.push_str(&before);
            for (k, atom) in atoms.iter().enumerate() {
                let until = atoms.get(k + 1).map_or(i64::MAX, |n| n.at);
                let own: Vec<&Symbol> = info.symbols.iter().filter(|s| s.at >= atom.at && s.at < until || k == 0 && s.at < atom.at).collect();
                let alone = std::slice::from_ref(atom);
                let anew = k == 0 && end == m;
                let mut cells = encode::place(alone, first, anew);
                if k > 0 && !atom.long.is_empty() {
                    a.push_str("\" ");
                }
                if k > 0 && atoms[k - 1].word_end && cells.0.starts_with(low_dots) {
                    a.push('\'');
                }
                if k > 0 && atoms[k - 1].figures && atom.long.is_empty() && atom.rest_after != 4 && encode::like_figures(&cells.0) {
                    a.push('-');
                }
                if !own.is_empty() {
                    let free = if b.is_empty() { 0 } else { len(&b) + usize::from(below_needs_blank(&b)) };
                    let hole = free.saturating_sub(len(&a) + cells.1[0]);
                    if hole > 0 {
                        match hole {
                            1 => a.push(' '),
                            2..=6 => a.push_str(&format!("\"{}", blanks(hole - 1))),
                            _ => a.push_str(&format!("\" {} ", "'".repeat(hole - 3))),
                        }
                        cells = encode::place(alone, true, anew);
                    }
                    b.push_str(&blanks((len(&a) + cells.1[0]).saturating_sub(len(&b))));
                    for s in &own {
                        if s.at > atom.at {
                            b.push('-');
                        }
                        b.push_str(&s.cells);
                    }
                }
                a.push_str(&cells.0);
                first &= !noted(alone);
            }
            frame.finish(end, &atoms[atoms.len() - 1], &mut a);
            if end > m && len(&a).max(len(&b)) > frame.width {
                break;
            }
            (music, below, waiting) = (a, b, first);
            end += 1;
        }
        if len(&music).max(len(&below)) > frame.width {
            // One measure that is longer than a line: its music in lines, its symbols below them.
            let mut lines = frame.wrap(&row, m..end, &head, 2);
            let all: Vec<&str> = part.measures[m].symbols.iter().map(|s| s.cells.as_str()).collect();
            lines.extend(fold(&all.join(" "), frame.width - len(&head), frame.width - len(&head)).into_iter().map(|l| blanks(len(&head)) + &l));
            push_with(&mut out, frame.above(m), lines, m);
        } else {
            let lines = [music, below].into_iter().filter(|l| !l.is_empty()).collect();
            push_with(&mut out, frame.above(m), lines, m);
        }
        m = end;
    }
    out
}

/// A symbol of two note names takes a blank after it (Par. 27.3).
fn below_needs_blank(line: &str) -> bool {
    line.rsplit(' ').next().is_some_and(|s| s.contains("/,"))
}

/// The abbreviation of an instrument (Par. 33.2, Table 29).
fn abbreviation(part: &Part) -> String {
    let name = part.name.to_lowercase();
    let known = [
        ("piccolo", "PC"),
        ("flute", "FL"),
        ("oboe", "O"),
        ("english horn", "EH"),
        ("bass clarinet", "BCL"),
        ("clarinet", "CL"),
        ("contrabassoon", "BB"),
        ("double bassoon", "BB"),
        ("bassoon", "B"),
        ("horn", "HN"),
        ("trumpet", "TP"),
        ("trombone", "TB"),
        ("tuba", "TU"),
        ("timpani", "DR"),
        ("cymbal", "CYM"),
        ("triangle", "TRI"),
        ("snare", "SDR"),
        ("bass drum", "BDR"),
        ("harp", "H"),
        ("piano", "P"),
        ("violoncello", "VC"),
        ("cello", "VC"),
        ("contrabass", "DB"),
        ("double bass", "DB"),
        ("viola", "VL"),
        ("violin", "V"),
        ("soprano", "S"),
        ("alto", "A"),
        ("tenor", "T"),
        ("baritone", "BAR"),
        ("bass", "B"),
    ];
    let letters = |t: &str| t.chars().flat_map(literal::plain).filter(char::is_ascii_alphabetic).take(3).collect::<String>().to_uppercase();
    let short = known.iter().find(|k| name.contains(k.0)).map(|k| k.1.to_string()).unwrap_or_else(|| if part.short_name.is_empty() { letters(&part.name) } else { letters(&part.short_name) });
    let number: Option<u32> = part.name.split_whitespace().skip(1).find_map(|w| w.trim_end_matches('.').parse().ok().or_else(|| ["I", "II", "III", "IV"].iter().position(|r| *r == w).map(|p| p as u32 + 1)));
    format!("{}{}", if short.is_empty() { "X" } else { &short }, number.map(lower).unwrap_or_default())
}

/// All parts under each other (Par. 33, 37).
fn full_score(score: &Score, frame: &Frame, options: &Options) -> Vec<Block> {
    let mut names: Vec<String> = Vec::new();
    for p in &score.parts {
        let mut name = abbreviation(p);
        if names.contains(&name) {
            let n = (2..).find(|n| !names.contains(&format!("{name}{n}"))).unwrap_or(2);
            name = format!("{name}{n}");
        }
        names.push(name);
    }
    let keys: Vec<Option<Key>> = score.parts.iter().map(|p| p.measures.first().and_then(|m| m.key)).collect();
    let own_keys = keys.iter().any(|k| k.map(|k| k.fifths) != keys[0].map(|k| k.fifths));
    let mut rows = Vec::new();
    let mut words: Vec<(String, Vec<String>)> = Vec::new();
    for (i, p) in score.parts.iter().enumerate() {
        let voice = p.kind == Kind::Voice;
        for s in 0..p.staves.len() {
            let side = if p.staves.len() < 2 { "" } else { ["R", "L", "PED"][s.min(2)] };
            let key = if own_keys { p.measures.iter().take(1).filter_map(|m| m.key).map(|k| Key { cancel: 0, ..k }.cells()).collect() } else { String::new() };
            let style = Style { up: !voice || p.staves[s].low, vocal: voice, repeats: true, ..Style::default() };
            let sign = if p.staves[s].figured() { FIGURED } else { "" };
            rows.push(row(p, s, format!(">{}{side}'{key}{sign}", names[i]), style, frame.starts, options));
            if let Some(verse) = verses(p).first() {
                let mut text = vec![String::new(); p.measures.len()];
                for y in sung(&p.staves[s], verse) {
                    text[y.place.0].push_str(&y.text);
                    if !y.goes_on {
                        text[y.place.0].push(' ');
                    }
                }
                match words.iter_mut().find(|w| w.1 == text) {
                    Some(w) => w.0.insert_str(w.0.len() - 1, &format!("{}'", names[i])),
                    None => words.push((format!("{}' ", names[i]), text)),
                }
            }
        }
    }
    if let [one] = &mut words[..] {
        // The same words in every voice need no names.
        one.0.clear();
    }
    let longest = frame.measures.len();
    for r in &mut rows {
        r.cells.resize(longest, Cells { atoms: vec![Atom { before: "M".into(), ..Atom::default() }], silent: true, ..Cells::default() });
    }
    words.iter_mut().for_each(|w| w.1.resize(longest, String::new()));
    let mut out = instruments(&score.parts, &names, frame.width);
    out.extend(Parallels { rows, numbers: false, drop_silent: true, words, frame }.blocks());
    out
}

/// The list of instruments and their abbreviations (Par. 33.2).
fn instruments(parts: &[Part], names: &[String], width: usize) -> Vec<Block> {
    let full: Vec<String> = parts.iter().map(|p| literal::ueb(&p.name)).collect();
    let column = (full.iter().map(|n| len(n)).max().unwrap_or(0) + 2).min(width.saturating_sub(8));
    let lines: Vec<String> = full
        .iter()
        .zip(names)
        .flat_map(|(name, short)| {
            let hole = column.saturating_sub(len(name));
            let gap = if hole >= 4 { format!(" {} ", "\"".repeat(hole - 2)) } else { blanks(hole.max(1)) };
            let line = format!("{name}{gap}>{short}'");
            if len(&line) <= width { vec![line] } else { fold(&format!("{name} >{short}'"), width, width - 2).into_iter().enumerate().map(|(i, l)| if i == 0 { l } else { format!("  {l}") }).collect() }
        })
        .collect();
    lines.chunks(12).enumerate().map(|(i, c)| Block { lines: c.to_vec(), apart: i == 0, ..Block::default() }).collect()
}

fn part_blocks(part: &Part, frame: &Frame, options: &Options) -> Vec<Block> {
    match part.kind {
        Kind::Keyboard if options.hands == Hands::Sections => sections(part, frame, options),
        Kind::Keyboard => keyboard(part, frame, options),
        Kind::Voice => song(part, frame, options),
        _ if part.staves.len() == 1 && part.measures.iter().any(|m| !m.symbols.is_empty()) => lead_sheet(part, frame, options),
        _ => single(part, frame, options),
    }
}

/// The title lines of the first page.
fn title(score: &Score, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for text in [&score.title, &score.subtitle, &score.composer, &score.lyricist] {
        let cells = literal::ueb(text);
        if !cells.is_empty() {
            out.extend(fold(&cells, width - 10, width - 10).into_iter().map(|l| centered(&l, width)));
        }
    }
    out
}

/// Puts blocks on pages, whose first line has the title and the page number (Par. 1.6). The pages, and the measures that
/// begin one, by part.
fn paged(blocks: &[(usize, Block)], score: &Score, options: &Options) -> (Vec<Vec<String>>, Vec<(usize, usize)>) {
    let heading = literal::ueb(&score.title);
    let shown = score.parts.iter().any(|p| p.measures.iter().any(|m| m.page.is_some()));
    let head = |n: usize, place: Option<(usize, usize)>| {
        let number = format!("#{}", upper(n as u32));
        let print = place.filter(|_| shown).map(|(p, m)| score.parts[p].measures[..=m.min(score.parts[p].measures.len() - 1)].iter().rev().find_map(|x| x.page).unwrap_or(1));
        let mut line = print.map(|n| format!("\"3#{}", upper(n))).unwrap_or_default();
        let from = options.width.saturating_sub(len(&heading)) / 2;
        if n > 1 && from >= len(&line) + 3 && from + len(&heading) + 3 + len(&number) <= options.width {
            line.push_str(&blanks(from - len(&line)));
            line.push_str(&heading);
        }
        line.push_str(&blanks(options.width.saturating_sub(len(&line) + len(&number))));
        line + &number
    };
    let mut pages: Vec<Vec<String>> = Vec::new();
    let mut page: Vec<String> = vec![head(1, None)];
    let mut begun = Vec::new();
    let mut music = false;
    for (i, (part, block)) in blocks.iter().enumerate() {
        // The lines this block must have with it on its page.
        let mut need = 0;
        for (_, b) in &blocks[i..] {
            need += b.lines.len() + usize::from(b.apart && need > 0);
            if !b.keep {
                break;
            }
        }
        let apart = usize::from(block.apart && page.len() > 1);
        let place = blocks[i..].iter().find_map(|(p, b)| b.measure.map(|m| (*p, m)));
        if page.len() > 1 && (block.page || page.len() + apart + need > options.height && need < options.height) {
            pages.push(std::mem::take(&mut page));
            page.push(head(pages.len() + 1, place));
            music = false;
        } else if apart > 0 {
            page.push(String::new());
        }
        if let Some(m) = block.measure.filter(|_| !music) {
            if !pages.is_empty() {
                begun.push((*part, m));
            }
            music = true;
        }
        for line in &block.lines {
            if page.len() >= options.height {
                pages.push(std::mem::take(&mut page));
                page.push(head(pages.len() + 1, place));
            }
            page.push(line.clone());
        }
    }
    // A short title stands in the first line, beside the number.
    pages.push(page);
    if let Some(first) = pages.first_mut().filter(|p| p.len() > 1) {
        let number = first[0].trim_start().to_string();
        if !heading.is_empty() && len(&first[1]) + 3 + len(&number) <= options.width {
            let line = first.remove(1);
            first[0] = format!("{line}{}{number}", blanks(options.width - len(&line) - len(&number)));
        }
    }
    (pages, begun)
}

/// The pages of a score in North American braille ASCII, each a list of lines.
pub fn pages(score: &Score, options: &Options) -> Vec<Vec<String>> {
    let options = Options { width: options.width.max(20), height: options.height.max(6), ..*options };
    let mut starts: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); score.parts.len().max(1)];
    // The pages say which measures begin one, and those are written a little differently: until nothing new comes up.
    let mut last = Vec::new();
    for _ in 0..8 {
        let mut blocks: Vec<(usize, Block)> = Vec::new();
        blocks.push((0, Block { lines: title(score, options.width), ..Block::default() }));
        if options.full_score && score.parts.len() > 1 {
            let longest = score.parts.iter().max_by_key(|p| p.measures.len()).expect("a part");
            let mut measures = longest.measures.clone();
            let keys: BTreeSet<Option<i32>> = score.parts.iter().map(|p| p.measures.first().and_then(|m| m.key).map(|k| k.fifths)).collect();
            if keys.len() > 1 {
                measures.iter_mut().for_each(|m| m.key = None);
            }
            for p in &score.parts {
                // Words over the score stand in the part that has them.
                for (m, own) in measures.iter_mut().zip(&p.measures) {
                    if m.tempo.is_empty() && m.metronome.is_empty() {
                        (m.tempo, m.metronome) = (own.tempo.clone(), own.metronome.clone());
                    }
                    if m.rehearsal.is_empty() {
                        m.rehearsal = own.rehearsal.clone();
                    }
                }
            }
            let frame = Frame { measures: &measures, width: options.width, starts: &starts[0], hyphen: None, figured: false };
            blocks.extend(full_score(score, &frame, &options).into_iter().map(|b| (0, b)));
        } else {
            for (i, part) in score.parts.iter().enumerate().filter(|(_, p)| !p.measures.is_empty()) {
                let frame = Frame { measures: &part.measures, width: options.width, starts: &starts[i], hyphen: None, figured: false };
                let mut list = part_blocks(part, &frame, &options);
                if score.parts.len() > 1 {
                    let name = literal::ueb(&part.name);
                    let lines = fold(&name, options.width - 10, options.width - 10).into_iter().filter(|l| !l.is_empty()).map(|l| centered(&l, options.width)).collect();
                    blocks.push((i, Block { lines, keep: true, apart: true, page: i > 0, ..Block::default() }));
                }
                if let Some(first) = list.first_mut() {
                    first.apart = true;
                }
                blocks.extend(list.into_iter().map(|b| (i, b)));
            }
        }
        let (pages, begun) = paged(&blocks, score, &options);
        let new = begun.iter().any(|(p, m)| !starts[*p].contains(m));
        begun.into_iter().for_each(|(p, m)| {
            starts[p].insert(m);
        });
        if !new {
            return pages;
        }
        last = pages;
    }
    last
}
