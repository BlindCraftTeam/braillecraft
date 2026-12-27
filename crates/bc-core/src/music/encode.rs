//! Notes to braille music signs (plan line D20; spec D20 sections 4 to 14): one staff, measure by measure, as pieces
//! that a line may end after. Where the lines break is the layout's business (`layout`); a piece knows how it is
//! written at the start of a line and elsewhere.
//!
//! Braille is in North American ASCII. "Par." numbers are those of the Music Braille Code 2015.

use std::collections::{BTreeMap, BTreeSet};

use super::score::*;

/// A number in upper digits (A to J), without its indicator.
pub fn upper(n: u32) -> String {
    n.to_string().bytes().map(|b| if b == b'0' { 'J' } else { char::from(b - b'1' + b'A') }).collect()
}

/// A number in lower digits.
pub fn lower(n: u32) -> String {
    n.to_string()
}

/// Words in the music without their word signs (Par. 22.3): no contractions and no capitals, dot 3 for a period, and
/// the usual short forms.
pub fn expression(text: &str) -> String {
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            let bare = w.trim_end_matches(['.', ',']).to_lowercase();
            match bare.as_str() {
                "cresc" => return "CR'".to_string(),
                "decresc" => return "DECR'".to_string(),
                "dim" => return "DIM'".to_string(),
                _ => {}
            }
            let mut out = String::new();
            let mut number = false;
            for c in w.chars().flat_map(super::literal::plain) {
                if c.is_ascii_digit() {
                    if !number {
                        out.push('#');
                    }
                    out.push_str(&upper(c.to_digit(10).unwrap_or(0)));
                    number = true;
                    continue;
                }
                number = false;
                match c {
                    'a'..='z' | 'A'..='Z' => out.push(c.to_ascii_uppercase()),
                    '.' | '\'' => out.push('\''),
                    '(' | ')' => out.push('7'),
                    ',' => out.push('1'),
                    ';' => out.push('2'),
                    ':' => out.push('3'),
                    '-' => out.push('-'),
                    '!' => out.push('6'),
                    '?' => out.push('8'),
                    '/' => out.push_str("_/"),
                    '&' => out.push_str("@&"),
                    _ => {}
                }
            }
            out
        })
        .collect();
    words.join(" ").trim().to_string()
}

/// Whether a cell has dot 1, 2 or 3.
pub fn low_dots(cell: char) -> bool {
    !matches!(cell, '@' | '^' | '_' | '"' | '.' | ';' | ',' | ' ')
}

/// The octave mark of a step (Table 3).
fn octave_mark(step: i32) -> &'static str {
    ["@@", "@", "^", "_", "\"", ".", ";", ",", ",,"][step.div_euclid(7).clamp(0, 8) as usize]
}

/// Whether the melody asks for an octave mark on `step` after `before` (Par. 3.2.2).
fn leaps(before: i32, step: i32) -> bool {
    match (step - before).abs() {
        0..=2 => false,
        3 | 4 => before.div_euclid(7) != step.div_euclid(7),
        _ => true,
    }
}

/// The sign of an interval of `steps` letters (0 is a unison).
fn interval(steps: i32) -> &'static str {
    if steps == 0 { "-" } else { ["/", "+", "#", "9", "0", "3", "-"][((steps - 1) % 7) as usize] }
}

fn note_cell(step: i32, power: i8) -> char {
    let row = match power {
        i8::MIN..=0 | 4 | 8.. => "YZ&=(!)",
        1 | 5 => "NOPQRST",
        2 | 6 => "?:$]\\[W",
        _ => "DEFGHIJ",
    };
    row.as_bytes()[step.rem_euclid(7) as usize] as char
}

fn rest_cell(power: i8) -> char {
    match power {
        i8::MIN..=0 | 4 | 8.. => 'M',
        1 | 5 => 'U',
        2 | 6 => 'V',
        _ => 'X',
    }
}

/// How a staff is written.
#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    /// Chords are read from the lowest note up; else from the highest down.
    pub up: bool,
    /// The first note of every measure has its octave mark (keyboard music).
    pub each_measure: bool,
    /// Long slurs as doubled slurs in place of brackets.
    pub doubled_slurs: bool,
    /// String numbers stand after an opening bracket slur (plucked strings).
    pub plucked: bool,
    /// Vocal music: slurs are phrase slurs, those from SYLLABLE on belong to a syllable.
    pub vocal: bool,
    /// The braille repeat is used.
    pub repeats: bool,
}

/// Before the cells of a `Word` that is no word: a metronome mark, which stands between blanks without word signs.
pub const PLAIN: char = '\u{1}';

/// Slur numbers from here on are slurs over the notes of one syllable.
pub const SYLLABLE: u32 = 1 << 30;

/// A piece of a measure that is not broken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Atom {
    /// What stands before the octave mark, the mark, and what follows it. A piece without a note has no mark.
    pub before: String,
    pub octave: &'static str,
    /// The mark is written wherever the piece stands.
    pub marked: bool,
    pub after: String,
    /// An expression of more than one word, which stands before it between blanks.
    pub long: String,
    /// How many cells of `before` are words and pedal signs, and how many come before the first sign that belongs to the
    /// sound itself (an ornament, a nuance, an accidental).
    pub lead: usize,
    pub sign: usize,
    /// The tie and the text to write where the braille starts anew at this piece: ties and accidentals are said again.
    pub tied: &'static str,
    pub anew: Option<(String, String)>,
    /// It ends in a word sign, which takes a dot 3 before a cell with dot 1, 2 or 3.
    pub word_end: bool,
    /// It ends in the figures of a figured bass, which a separator keeps from signs that look like more of them.
    pub figures: bool,
    /// Where it begins in the measure.
    pub at: i64,
    /// How good a line break after it is: 0 none, 1 within a beat, 2 at a beat, 3 at a strong beat, 4 after an in-accord
    /// sign, which needs no hyphen.
    pub rest_after: u8,
}

impl Atom {
    pub fn text(&self, first: bool) -> String {
        let mark = if self.marked || first { self.octave } else { "" };
        format!("{}{mark}{}", self.before, self.after)
    }
}

/// Whether cells that follow figures would read as one more of them and so take dots 3-6 before them (Par. 30.2.5):
/// ornaments, nuances, small notes, tuplets and the bracket of a slur.
pub fn like_figures(text: &str) -> bool {
    text.trim_start_matches(['@', '^', '_', '"', '.', ';', ',']).starts_with(|c: char| c.is_ascii_digit())
}

/// One measure of a staff.
#[derive(Clone, Debug, Default)]
pub struct Cells {
    pub atoms: Vec<Atom>,
    /// The measure as a repeat of the one before.
    pub repeat: Option<Atom>,
    /// Nothing but its rest.
    pub silent: bool,
}

/// Joins pieces; the first has its octave mark when `first` is set, and its tie and accidentals once more when `anew` is.
pub fn join(atoms: &[Atom], first: bool, anew: bool) -> String {
    place(atoms, first, anew).0
}

/// The same, with the place of each piece's first sign of the sound itself.
pub fn place(atoms: &[Atom], first: bool, anew: bool) -> (String, Vec<usize>) {
    let mut out = String::new();
    let mut places = Vec::new();
    let mut first = first;
    let mut word_end = false;
    for (i, a) in atoms.iter().enumerate() {
        if !a.long.is_empty() {
            if i > 0 {
                if atoms[i - 1].rest_after != 4 {
                    out.push('"');
                }
                out.push(' ');
            }
            out.push_str(&a.long);
            out.push(' ');
            word_end = false;
        }
        let mut sign = a.sign;
        let text = match &a.anew {
            _ if i > 0 || !anew => a.text(first),
            again => {
                sign += a.tied.len();
                let (before, after) = again.as_ref().map_or((&a.before, &a.after), |(b, c)| (b, c));
                format!("{}{before}{}{after}", a.tied, if a.marked || first { a.octave } else { "" })
            }
        };
        if word_end && text.starts_with(low_dots) && !text.starts_with('>') && !out.ends_with('\'') {
            out.push('\'');
        }
        if i > 0 && atoms[i - 1].figures && a.long.is_empty() && a.rest_after != 4 && like_figures(&text) {
            out.push('-');
        }
        places.push(out.chars().count() + sign);
        out.push_str(&text);
        first &= a.octave.is_empty();
        word_end = a.word_end;
    }
    (out, places)
}

/// Which measures of the staff repeat the one before, by their notes.
fn repeats(sides: &[Vec<Vec<Event>>], measures: &[Measure]) -> Vec<bool> {
    let plain = |events: &[Event], again: bool| -> Option<Vec<Event>> {
        let mut out = events.to_vec();
        let mut open: Vec<u32> = Vec::new();
        for (i, e) in out.iter_mut().enumerate() {
            e.measure = 0;
            e.lyrics.clear();
            if i == 0 && (again || e.words.iter().all(|w| w.rank == 2)) {
                e.words.clear();
            }
            // Slurs must begin and end inside; their numbers do not matter.
            for s in &mut e.slurred {
                let at = open.iter().position(|o| o == s)?;
                *s = at as u32;
            }
            for s in &mut e.slurs {
                open.push(*s);
                *s = open.len() as u32 - 1;
            }
        }
        // One note alone may be tied from the note it repeats.
        let alone = out.len() == 1;
        let last = out.last_mut()?;
        if again || alone {
            last.heads.iter_mut().for_each(|h| h.tie = false);
        }
        if again {
            last.breath = None;
        }
        let stops: usize = out.iter().map(|e| e.slurred.len()).sum();
        let first = out.first_mut()?;
        let tied = !alone && first.heads.iter().any(|h| h.tied);
        first.heads.iter_mut().for_each(|h| h.tied = false);
        (open.len() == stops && !tied && out.iter().any(Event::is_note) && out.iter().all(|e| e.pedal_down.is_none() && !e.pedal_up)).then_some(out)
    };
    let mut out = vec![false; measures.len()];
    for m in 1..measures.len() {
        let (a, b) = (&sides[m - 1], &sides[m]);
        let (from, to) = (&measures[m - 1], &measures[m]);
        let fresh = to.key.is_some() || to.time.is_some() || to.repeat || from.bar != Bar::Plain || !to.ending.is_empty() || from.short || to.short;
        if fresh || a.len() != b.len() || a.is_empty() {
            continue;
        }
        out[m] = a.iter().zip(b).all(|(x, y)| matches!((plain(x, false), plain(y, true)), (Some(x), Some(y)) if x == y));
    }
    out
}

/// How often a sign is written on each of the notes that bear it: from four on twice on the first, once on the last
/// (Par. 22.1.1). `key` is None for a note without it; notes `skip` passes over do not end a run.
fn runs<K: PartialEq>(events: &[Event], cut: &dyn Fn(usize, usize) -> bool, skip: &dyn Fn(&Event) -> bool, key: &dyn Fn(usize) -> Option<K>) -> Vec<u8> {
    let mut out = vec![0; events.len()];
    let mut run: Vec<usize> = Vec::new();
    let mut held: Option<K> = None;
    let mut close = |run: &mut Vec<usize>| {
        for (n, &i) in run.iter().enumerate() {
            out[i] = match n {
                _ if run.len() < 4 => 1,
                0 => 2,
                n if n + 1 == run.len() => 1,
                _ => 0,
            };
        }
        run.clear();
    };
    for (i, e) in events.iter().enumerate() {
        if skip(e) {
            continue;
        }
        let k = key(i);
        if k.is_none() || k != held || run.last().is_some_and(|&l| cut(l, i)) {
            close(&mut run);
        }
        if k.is_some() {
            run.push(i);
        }
        held = k;
    }
    close(&mut run);
    out
}

/// What belongs to a note through its neighbours: slurs, tuplets, doubled signs.
#[derive(Clone, Debug, Default)]
struct Signs {
    opens: String,
    arrives: &'static str,
    tuplet: String,
    grace: String,
    ornaments: String,
    nuances: String,
    tremolo: String,
    slur: String,
    tie: String,
    /// Ties written after each tied note, not once for the chord.
    single_ties: bool,
    /// How often the intervals are written.
    intervals: u8,
    /// Accidentals are written for notes tied from the one before, too.
    tied_too: bool,
    /// In a tuplet, which its number shows and which a line does not break.
    group: Option<usize>,
}

/// The notes of a chord as braille takes them: the written one first.
fn ordered(e: &Event, up: bool) -> Vec<&Head> {
    let mut heads: Vec<&Head> = e.heads.iter().collect();
    heads.sort_by_key(|h| if up { h.step } else { -h.step });
    heads
}

/// The intervals of a chord: steps from the written note, and whether the interval has an octave mark (Par. 9.1.1).
fn intervals(heads: &[&Head]) -> Vec<(i32, bool)> {
    let mut out: Vec<(i32, bool)> = Vec::new();
    for (i, h) in heads.iter().enumerate().skip(1) {
        let steps = (h.step - heads[0].step).abs();
        let before = (heads[i - 1].step - heads[0].step).abs();
        let mark = steps == 0 || (i == 1 && steps > 7) || (i > 1 && steps - before >= 7) || heads[1..i].iter().any(|o| o.step == h.step);
        out.push((steps, mark));
    }
    out
}

/// Doubled intervals: only where every chord of the run has the same ones, and accidentals stand on the first and the
/// last at most, but with octaves alone, which take none (Par. 9.3).
fn doubled_intervals(events: &[Event], up: bool, cut: &dyn Fn(usize, usize) -> bool) -> Vec<u8> {
    let mut out = vec![1; events.len()];
    let notes: Vec<usize> = (0..events.len()).filter(|&i| events[i].is_note()).collect();
    let signs = |i: usize| -> Option<Vec<i32>> {
        let heads = ordered(&events[i], up);
        let list = intervals(&heads);
        let free = heads.iter().skip(1).all(|h| h.fingers.is_empty() && h.shape.is_none() && !h.rings);
        (!list.is_empty() && free && list.iter().all(|&(_, mark)| !mark)).then(|| list.iter().map(|&(s, _)| (s - 1) % 7).collect())
    };
    let altered = |i: usize| ordered(&events[i], up).iter().skip(1).any(|h| h.accidental.is_some());
    let mut n = 0;
    while n < notes.len() {
        let Some(first) = signs(notes[n]) else {
            n += 1;
            continue;
        };
        let octaves = first == [6];
        let mut to = n + 1;
        while to < notes.len() && !cut(notes[to - 1], notes[to]) && signs(notes[to]).as_ref() == Some(&first) {
            to += 1;
            if !octaves && altered(notes[to - 1]) {
                break;
            }
        }
        if to - n >= 4 {
            out[notes[n]] = 2;
            notes[n + 1..to - 1].iter().for_each(|&i| out[i] = 0);
            n = to;
        } else {
            n += 1;
        }
    }
    out
}

/// Slurs of one line of notes, and those that go to another line of the staff or to another staff (Par. 13).
fn slurs(lines: &[Vec<Event>], signs: &mut [Vec<Signs>], style: &Style, elsewhere: &BTreeSet<u32>) {
    #[derive(Clone, Copy, PartialEq)]
    struct Slur {
        line: usize,
        from: usize,
        to: usize,
        bracket: bool,
        syllable: bool,
    }
    let mut ends: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
    for (l, line) in lines.iter().enumerate() {
        for (i, e) in line.iter().enumerate() {
            e.slurred.iter().for_each(|&s| {
                ends.insert(s, (l, i));
            });
        }
    }
    let mut all: Vec<Slur> = Vec::new();
    for (l, line) in lines.iter().enumerate() {
        for (i, e) in line.iter().enumerate() {
            for &s in &e.slurs {
                match ends.get(&s) {
                    Some(&(m, to)) if m == l => {
                        let syllable = s >= SYLLABLE;
                        let slur = Slur { line: l, from: i, to, bracket: to - i.min(to) >= 4 || (style.vocal && !syllable), syllable };
                        if to > i && !all.iter().any(|o| o.line == l && (o.from, o.to) == (i, to)) {
                            all.push(slur);
                        }
                    }
                    Some(&(m, to)) => {
                        signs[l][i].slur.push_str("_C");
                        signs[m][to].arrives = "._C";
                    }
                    None if elsewhere.contains(&s) => signs[l][i].slur.push_str("\"C"),
                    None => {}
                }
            }
        }
    }
    let begun: BTreeSet<u32> = lines.iter().flatten().flat_map(|e| e.slurs.iter().copied()).collect();
    for (l, line) in lines.iter().enumerate() {
        for (i, e) in line.iter().enumerate() {
            if e.slurred.iter().any(|s| !begun.contains(s) && elsewhere.contains(s)) {
                signs[l][i].arrives = "\"C'";
            }
        }
    }
    // A slur that holds another takes brackets, and so do two that overlap.
    for a in 0..all.len() {
        for b in 0..all.len() {
            let (x, y) = (all[a], all[b]);
            if a == b || x.line != y.line || y.syllable {
                continue;
            }
            let holds = x.from <= y.from && x.to >= y.to;
            let overlaps = x.from < y.from && y.from < x.to && x.to < y.to;
            if holds || overlaps {
                all[a].bracket = true;
            }
            if overlaps {
                all[b].bracket = true;
            }
        }
    }
    for s in &all {
        let long = s.to - s.from >= 4;
        let line = &mut signs[s.line];
        if s.bracket && !(s.syllable || style.doubled_slurs && long) {
            if all.iter().any(|o| o.line == s.line && o.bracket && o.to == s.from && !o.syllable) {
                line[s.from].opens.push_str(";B^2");
            } else {
                line[s.from].opens.push_str(";B");
            }
            if !all.iter().any(|o| o.line == s.line && o.bracket && o.from == s.to && !o.syllable) {
                line[s.to].slur.push_str("^2");
            }
            continue;
        }
        let shared = all.iter().any(|o| o.line == s.line && o.from == s.to && (!o.bracket || style.doubled_slurs) && o.to - o.from < 4 && !long);
        for i in s.from..s.to {
            line[i].slur.push_str(match i {
                _ if long && i == s.from => "CC",
                _ if long && i + 1 < s.to => "",
                _ if shared && i + 1 == s.to => ",C",
                _ => "C",
            });
        }
    }
}

/// The numbers of tuplets (Par. 8.4 to 8.6): groups from the file's marks, or by filling their time.
fn tuplets(events: &[Event], signs: &mut [Signs], cut: &dyn Fn(usize, usize) -> bool) {
    struct Group {
        from: usize,
        to: usize,
        actual: u32,
        unit: i64,
        mixed: bool,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut i = 0;
    while i < events.len() {
        let Some(t) = events[i].tuplet else {
            i += 1;
            continue;
        };
        let from = i;
        let measure = events[i].measure;
        let marked = t.start;
        let mut sum = 0;
        let mut least = i64::MAX;
        while i < events.len() {
            let e = &events[i];
            let Some(u) = e.tuplet else {
                if e.grace.is_some() {
                    i += 1;
                    continue;
                }
                break;
            };
            if e.measure != measure || (u.actual, u.normal) != (t.actual, t.normal) || (i > from && u.start) {
                break;
            }
            sum += e.value.ticks();
            least = least.min(e.value.ticks());
            i += 1;
            // The group is full when it holds `actual` of a plain value no smaller than its smallest note's.
            let one = sum / i64::from(t.actual.max(1));
            let whole = sum % i64::from(t.actual.max(1)) == 0 && one >= least && (QUARTER * 8) % one == 0;
            if u.stop || (!marked && whole) {
                break;
            }
        }
        groups.push(Group { from, to: i, actual: t.actual, unit: sum, mixed: false });
    }
    for g in 0..groups.len() {
        let measure = events[groups[g].from].measure;
        let mixed = groups.iter().any(|o| o.actual != groups[g].actual && events[o.from].measure == measure);
        groups[g].mixed = mixed;
    }
    let mut g = 0;
    while g < groups.len() {
        let mut to = g + 1;
        while to < groups.len()
            && groups[to].from == groups[to - 1].to
            && !cut(groups[to - 1].from, groups[to].from)
            && (groups[to].actual, groups[to].unit, groups[to].mixed) == (groups[g].actual, groups[g].unit, groups[g].mixed)
        {
            to += 1;
        }
        let count = to - g;
        for (n, group) in groups[g..to].iter().enumerate() {
            let one = if group.actual == 3 && !group.mixed { "2".to_string() } else { format!("_{}'", lower(group.actual)) };
            let twice = if group.actual == 3 && !group.mixed { "22".to_string() } else { format!("_{0}_{0}'", lower(group.actual)) };
            signs[group.from].tuplet = match n {
                _ if count < 4 => one,
                0 => twice,
                n if n + 1 == count => one,
                _ => String::new(),
            };
            for i in group.from..group.to {
                signs[i].group = Some(group.from);
            }
        }
        g = to;
    }
}

/// Everything about a line's notes that depends on their neighbours, but slurs.
fn neighbours(events: &[Event], style: &Style, cut: &dyn Fn(usize, usize) -> bool) -> Vec<Signs> {
    let mut signs = vec![Signs::default(); events.len()];
    let silent = |e: &Event| !e.is_note() || e.grace.is_some();
    let never = |_: &Event| false;
    let mut nuances: Vec<Nuance> = events.iter().flat_map(|e| e.nuances.iter().copied()).collect();
    nuances.sort();
    nuances.dedup();
    for n in nuances {
        let times = runs(events, cut, &silent, &|i| (n != Nuance::Swell && events[i].nuances.contains(&n)).then_some(()));
        for (i, e) in events.iter().enumerate() {
            if e.nuances.contains(&n) {
                let times = if n == Nuance::Swell || silent(e) { 1 } else { times[i] };
                signs[i].nuances.push_str(&n.cells().repeat(times as usize));
            }
        }
    }
    let trills = runs(events, cut, &silent, &|i| (events[i].ornaments == ["6"]).then_some(()));
    let tremolos = runs(events, cut, &silent, &|i| events[i].tremolo.filter(|t| !t.alternating).map(|t| t.strokes));
    let graces = runs(events, cut, &never, &|i| events[i].grace.map(|_| ()));
    let chords = doubled_intervals(events, style.up, cut);
    // Which chords are tied as a whole.
    let next = |i: usize| events[i + 1..].iter().find(|e| e.grace.is_none());
    let whole = |i: usize| -> bool {
        let e = &events[i];
        let tied = e.heads.iter().filter(|h| h.tie).count();
        let again = next(i).is_some_and(|n| e.heads.iter().any(|h| !h.tie && n.heads.iter().any(|o| o.step == h.step)));
        tied >= 2 && !again
    };
    let ties = runs(events, cut, &silent, &|i| whole(i).then_some(()));
    for (i, e) in events.iter().enumerate() {
        let s = &mut signs[i];
        if e.ornaments == ["6"] {
            s.ornaments = "6".repeat(if silent(e) { 1 } else { trills[i] } as usize);
        } else {
            s.ornaments = e.ornaments.concat();
        }
        if let Some(t) = e.tremolo {
            let cell = ["B", "B", "L", "1", if t.alternating { "." } else { "K" }, if t.alternating { "," } else { "'" }][t.strokes.min(5) as usize];
            s.tremolo = if t.alternating {
                format!(".{cell}")
            } else {
                match tremolos[i] {
                    0 => String::new(),
                    n => format!("^{}", cell.repeat(n as usize)),
                }
            };
        }
        if let Some(stroke) = e.grace {
            let alone = !(i > 0 && events[i - 1].grace.is_some()) && events.get(i + 1).is_none_or(|n| n.grace.is_none());
            s.grace = if alone && !stroke { "\"5".to_string() } else { "5".repeat(graces[i] as usize) };
        }
        s.intervals = chords[i];
        let tied = e.heads.iter().filter(|h| h.tie).count();
        if whole(i) {
            s.tie = match if silent(e) { 1 } else { ties[i] } {
                0 => String::new(),
                2 => ".CC".to_string(),
                _ => ".C".to_string(),
            };
        } else if e.heads.len() > 1 {
            s.single_ties = tied > 0;
        } else if tied > 0 {
            s.tie = "@C".to_string();
        }
        if e.heads.len() == 1 && e.heads[0].rings {
            s.tie.push_str(";C");
        }
    }
    tuplets(events, &mut signs, cut);
    signs
}

/// The notes of a measure in the order they are written, with the signs between voices.
enum Piece {
    Notes(usize, Vec<usize>),
    Sign(&'static str),
}

/// Rests that fill the time from `from` to `to`, on their beats.
fn added_rests(measure: usize, from: i64, to: i64, beat: i64) -> Vec<Event> {
    let mut out = Vec::new();
    let mut at = from;
    while at < to {
        // The longest value that begins where it may and does not pass the end.
        let fits = |v: &Value| {
            let t = v.ticks();
            at + t <= to && (at % t == 0 || (t <= beat && at % (t.min(beat)) == 0) || (v.dots == 1 && at % beat == 0 && t % beat == 0))
        };
        let mut values: Vec<Value> = (0..=8).flat_map(|p| [Value::new(p, 1), Value::new(p, 0)]).collect();
        values.retain(|v| v.dots == 0 || beat % 3 == 0 && (beat / (QUARTER / 2)) % 3 == 0);
        let Some(v) = values.iter().copied().find(|v| fits(v)).or_else(|| (0..=8).map(|p| Value::new(p, 0)).find(|v| at + v.ticks() <= to)) else {
            break;
        };
        out.push(Event { measure, at, len: v.ticks(), value: v, rest: Some(Rest { measure: false, added: true }), ..Event::default() });
        at += v.ticks();
    }
    out
}

fn fill(events: Vec<Event>, measure: usize, from: i64, to: i64, beat: i64) -> Vec<Event> {
    let mut out = Vec::new();
    let mut at = from;
    for e in events {
        if e.at > at {
            out.extend(added_rests(measure, at, e.at, beat));
        }
        at = at.max(e.end());
        out.push(e);
    }
    out.extend(added_rests(measure, at, to, beat));
    out
}

/// A figured bass with the notes above its own in a voice of their own (Par. 30.2.4), in the measures that have figures.
fn without_chords(staff: &Staff) -> Staff {
    let mut out = staff.clone();
    let mut free = staff.voices.keys().max().map_or(1, |k| k.saturating_add(1));
    for (key, events) in &staff.voices {
        let figured: BTreeSet<usize> = events.iter().filter(|e| !e.figures.is_empty()).map(|e| e.measure).collect();
        let chord = |e: &Event| e.heads.len() > 1 && e.grace.is_none();
        let split: BTreeSet<usize> = events.iter().filter(|e| chord(e) && figured.contains(&e.measure)).map(|e| e.measure).collect();
        if split.is_empty() {
            continue;
        }
        let mut upper = Vec::new();
        for e in out.voices.get_mut(key).into_iter().flatten().filter(|e| split.contains(&e.measure) && e.grace.is_none()) {
            let plain = Event { measure: e.measure, at: e.at, len: e.len, value: e.value, tuplet: e.tuplet, ..Event::default() };
            if chord(e) {
                let mut nuances = e.nuances.clone();
                nuances.retain(|n| *n > Nuance::ArpeggioDown);
                upper.push(Event { heads: e.heads.split_off(1), nuances, tremolo: e.tremolo, fermata: e.fermata, ..plain });
            } else if e.tuplet.is_some() {
                upper.push(Event { rest: Some(Rest { measure: false, added: true }), ..plain });
            }
        }
        out.voices.insert(free, upper);
        free = free.saturating_add(1);
    }
    out
}

/// Whether the second voice has the rhythm of the first, so that the two are chords, and the chords.
fn as_chords(a: &[Event], b: &[Event]) -> Option<Vec<Event>> {
    if a.len() != b.len() || a.iter().chain(b).any(|e| e.grace.is_some()) {
        return None;
    }
    let mut out = Vec::new();
    for (x, y) in a.iter().zip(b) {
        let same = (x.at, x.len, x.value, x.tuplet.map(|t| t.actual), x.rest.is_some()) == (y.at, y.len, y.value, y.tuplet.map(|t| t.actual), y.rest.is_some());
        let marks = (y.nuances.is_empty() || y.nuances == x.nuances)
            && (y.ornaments.is_empty() || y.ornaments == x.ornaments)
            && (y.tremolo.is_none() || y.tremolo == x.tremolo)
            && (y.words.is_empty() && y.ends.is_empty() && y.pedal_down.is_none() && !y.pedal_up)
            && (y.slurs.is_empty() || y.slurs.len() == x.slurs.len())
            && (y.slurred.is_empty() || y.slurred.len() == x.slurred.len());
        if !same || !marks {
            return None;
        }
        let mut e = x.clone();
        for h in &y.heads {
            match e.heads.iter_mut().find(|o| o.step == h.step && o.alter == h.alter) {
                Some(o) => {
                    o.tie |= h.tie;
                    o.tied |= h.tied;
                }
                None => e.heads.push(h.clone()),
            }
        }
        e.heads.sort_by_key(|h| h.step);
        e.fermata = e.fermata.or(y.fermata);
        out.push(e);
    }
    Some(out)
}

/// A note's cells, in the parts that a repeat compares and a line start changes.
struct Built {
    long: String,
    words: String,
    /// How much of `pre` stands before the signs of the sound itself.
    sign: usize,
    /// Signs before the note without its accidental; the accidental; the note and what belongs to it.
    pre: String,
    accidental: String,
    octave: &'static str,
    step: Option<i32>,
    body: String,
    /// What a repeat of the note does not repeat: tie, figures, breath, pedal, ends of lines.
    tail: String,
    /// Whether it has figures, and whether it ends in them.
    figured: bool,
    ends_in_figures: bool,
    /// The accidentals of the whole chord as they sound.
    sounds: Vec<(i32, Option<i32>)>,
    ends_in_word: bool,
}

struct Writer<'a> {
    style: &'a Style,
    key: Key,
    /// The accidentals in force on this side of the measure.
    said: BTreeMap<i32, i32>,
    /// Print's own accidentals are in the file; the others are the transcriber's.
    printed: bool,
}

impl Writer<'_> {
    fn accidental(&mut self, h: &Head, tied_too: bool) -> String {
        let known = self.said.get(&h.step).copied().unwrap_or_else(|| self.key.alter(h.step));
        let cells = match (h.accidental, h.alter) {
            (Some(p), _) if p.parentheses => format!(",'{},'", p.sign.cells()),
            (Some(p), _) => p.sign.cells().to_string(),
            (None, Some(a)) if a != known && (tied_too || !h.tied) => format!("{}{}", if self.printed { "\"" } else { "" }, Accidental::of_alter(a).cells()),
            _ => String::new(),
        };
        if let Some(a) = h.alter {
            if !cells.is_empty() {
                self.said.insert(h.step, a);
            }
        }
        cells
    }

    /// `tail` is a grouped note after the first, written as an eighth.
    fn note(&mut self, e: &Event, s: &Signs, value_sign: &str, tail: bool) -> Built {
        let up = self.style.up;
        let mut words = e.words.clone();
        words.sort_by_key(|w| w.rank);
        let (long, short) = expressions(&words);
        let mut b = Built {
            long,
            words: short,
            sign: 0,
            pre: String::new(),
            accidental: String::new(),
            octave: "",
            step: None,
            body: String::new(),
            tail: String::new(),
            sounds: e.heads.iter().map(|h| (h.step, h.alter)).collect(),
            ends_in_word: !e.ends.is_empty(),
            figured: !e.figures.is_empty(),
            ends_in_figures: !e.figures.is_empty() && e.breath.is_none() && !e.pedal_up && e.ends.is_empty(),
        };
        let string = e.string.map(|n| format!("%{}", ["A", "B", "L", "1", "K", "2", ","][usize::from(n.clamp(1, 7)) - 1])).unwrap_or_default();
        if !self.style.plucked {
            b.pre += &string;
        }
        b.pre += &s.opens;
        if self.style.plucked {
            b.pre += &string;
        }
        b.pre += &s.tuplet;
        b.pre += s.arrives;
        b.pre += &s.grace;
        b.pre += value_sign;
        let power = if tail { 3 } else { e.value.power };
        let dots = "'".repeat(usize::from(e.value.dots));
        if let Some(rest) = e.rest {
            if rest.added {
                b.body.push('"');
            }
            b.sign = b.pre.len();
            if e.value.power < 0 && !rest.measure {
                b.body += "MK";
            } else {
                b.body.push(if rest.measure { 'M' } else { rest_cell(power) });
            }
            if !rest.measure {
                b.body += &dots;
            }
            b.body += e.fermata.unwrap_or_default();
            b.body += &s.slur;
        } else {
            let heads = ordered(e, up);
            let first = heads[0];
            b.pre += first.shape.unwrap_or_default();
            b.pre += e.bow.unwrap_or_default();
            b.sign = b.pre.len();
            b.pre += &s.ornaments;
            b.pre += &s.nuances;
            if e.artificial_harmonic {
                b.pre += "*L";
            }
            b.pre += e.into.unwrap_or_default();
            b.accidental = self.accidental(first, s.tied_too);
            b.octave = octave_mark(first.step);
            b.step = Some(first.step);
            b.body.push(note_cell(first.step, power));
            if e.value.power < 0 {
                b.body.push('K');
            }
            b.body += &dots;
            b.body += &first.fingers;
            if heads.len() > 1 {
                if s.single_ties && first.tie {
                    b.body += "@C";
                }
                if first.rings {
                    b.body += ";C";
                }
            }
            for (h, (steps, mark)) in heads[1..].iter().zip(intervals(&heads)) {
                let accidental = self.accidental(h, s.tied_too);
                if s.intervals > 0 {
                    b.body += h.shape.unwrap_or_default();
                    b.body += &accidental;
                    if mark {
                        b.body += octave_mark(h.step);
                    }
                    b.body += &interval(steps).repeat(usize::from(s.intervals));
                    b.body += &h.fingers;
                }
                if s.single_ties && h.tie {
                    b.body += "@C";
                }
                if h.rings {
                    b.body += ";C";
                }
            }
            if let Some(l) = e.lyrics.first() {
                b.body += match l.syllables {
                    2 => "B",
                    3.. => "L",
                    _ => "",
                };
            }
            b.body += &s.tremolo;
            b.body += e.fermata.unwrap_or_default();
            b.body += &s.slur;
            b.body += e.out_of.unwrap_or_default();
            if e.slides {
                b.body += "@A";
            }
            b.tail += &s.tie;
        }
        b.tail += &e.figures;
        b.tail += e.breath.unwrap_or_default();
        if e.pedal_up {
            b.tail += "*C";
        }
        b.tail += &e.ends.concat();
        if let Some(p) = e.pedal_down {
            b.words.insert_str(0, p);
        }
        b
    }
}

impl Built {
    /// Whether this note is `other` once more; `last` for the last note of the passage, whose tie and breath are its own.
    fn repeats(&self, other: &Built, first: bool, last: bool) -> bool {
        self.long.is_empty()
            && other.long.is_empty()
            && !(self.figured || other.figured)
            && (self.words.is_empty() || first)
            && (other.words.is_empty() || first)
            && self.pre == other.pre
            && self.octave == other.octave
            && self.body == other.body
            && self.sounds == other.sounds
            && (self.accidental.is_empty() || self.accidental == other.accidental)
            && other.tail.is_empty()
            && (last || self.tail.is_empty())
    }
}

/// Words before a note: those of more than one word, with their signs and blanks, and the others.
fn expressions(words: &[Word]) -> (String, String) {
    let mut long: Vec<String> = Vec::new();
    let mut short = String::new();
    for w in words {
        match w.cells.strip_prefix(PLAIN) {
            Some(cells) => long.push(cells.to_string()),
            None if w.cells.contains(' ') => long.push(format!(">{}>", w.cells)),
            None => {
                short.push('>');
                short.push_str(&w.cells);
            }
        }
    }
    (long.join(" "), short)
}

/// Which notes of a measure are written as eighths because the group's first shows the value (Par. 8.1), and which
/// belong to such a group.
fn grouping(events: &[&Event], signs: &[&Signs], beat: Option<i64>, offset: i64) -> Vec<Option<usize>> {
    let mut out = vec![None; events.len()];
    let timed: Vec<usize> = (0..events.len()).filter(|&i| events[i].grace.is_none()).collect();
    let mut n = 0;
    while n < timed.len() {
        let i = timed[n];
        let e = events[i];
        let power = e.value.power;
        let count = match (signs[i].group, beat) {
            _ if !(4..=7).contains(&power) || e.value.dots > 0 || e.rest.is_some_and(|r| r.measure) => 0,
            (Some(g), _) => {
                let size = timed[n..].iter().take_while(|&&j| signs[j].group == Some(g)).count();
                // Only from the group's first note.
                if n > 0 && signs[timed[n - 1]].group == Some(g) { 0 } else { size }
            }
            (None, Some(beat)) => {
                let span = match power {
                    4 if beat == QUARTER * 2 => QUARTER,
                    4 => beat,
                    5 => QUARTER / 2,
                    _ => QUARTER / 4,
                };
                if (e.at + offset) % span == 0 { (span / e.value.ticks()) as usize } else { 0 }
            }
            (None, None) => 0,
        };
        let fits = count >= 3
            && n + count <= timed.len()
            && timed[n..n + count].iter().enumerate().all(|(k, &j)| {
                let o = events[j];
                o.value == e.value && signs[j].group == signs[i].group && (k == 0 || o.is_note()) && (k == 0 || o.at == events[timed[n + k - 1]].end())
            })
            && timed.get(n + count).is_none_or(|&j| events[j].value.power != 3 || events[j].rest.is_some_and(|r| r.measure));
        if fits {
            (i..=timed[n + count - 1]).for_each(|j| out[j] = Some(i));
            n += count;
        } else {
            n += 1;
        }
    }
    out
}

/// Where a sign must say whether the larger or the smaller of a note's two values is meant (Par. 2.4, 8.1.2).
fn value_signs(events: &[&Event], groups: &[Option<usize>], measure: &Measure, beat: Option<i64>, alone: bool) -> Vec<&'static str> {
    let mut out = vec![""; events.len()];
    let sign = |power: i8| match power {
        i8::MIN..=3 => "^<1",
        4..=7 => ",<1",
        _ => ";<1",
    };
    let row = |power: i8| power.max(0) % 4;
    let shown: Vec<usize> = (0..events.len())
        .filter(|&i| events[i].grace.is_none() && groups[i].is_none_or(|g| g == i) && !events[i].rest.is_some_and(|r| r.measure))
        .collect();
    for (n, &i) in shown.iter().enumerate() {
        let power = events[i].value.power;
        let Some(before) = n.checked_sub(1).map(|p| events[shown[p]].value.power) else {
            if power >= 8 || (measure.short && alone && power >= 4) {
                out[i] = sign(power);
            }
            continue;
        };
        let confused = row(power) == row(before) && (power < 4) != (before < 4) && power < 8 && before < 8;
        let small = power != before && (power >= 8 || before >= 8 || (power >= 6 && before >= 6));
        if confused || small {
            out[i] = sign(power);
        }
    }
    // A short note at a beat and eighths after it look like a group.
    if let Some(beat) = beat {
        for w in shown.windows(3) {
            let [a, b, c] = [events[w[0]], events[w[1]], events[w[2]]];
            if a.value.power >= 4 && a.value.dots == 0 && groups[w[0]].is_none() && a.at % beat == 0 && b.value.power == 3 && c.value.power == 3 && b.is_note() && c.is_note() && b.tuplet.is_none() {
                out[w[1]] = "^<1";
            }
        }
    }
    // A reader who finds the measure full in more ways than one needs a sign at the first change.
    if alone && out.iter().all(|s| s.is_empty()) && shown.iter().any(|&i| events[i].value.power < 4) && shown.iter().any(|&i| events[i].value.power >= 4) {
        let total: i64 = events.iter().map(|e| e.len).sum();
        let mut ways: BTreeMap<i64, u32> = BTreeMap::from([(0, 1)]);
        for e in events {
            let grouped = groups.iter().zip(events).any(|(g, o)| g.is_some() && std::ptr::eq(*o, *e));
            let other = if e.value.power < 4 { e.len / 16 } else { e.len * 16 };
            let mut next: BTreeMap<i64, u32> = BTreeMap::new();
            for (&sum, &n) in &ways {
                for add in if grouped || e.len == 0 { vec![e.len] } else { vec![e.len, other] } {
                    if sum + add <= total {
                        let entry = next.entry(sum + add).or_default();
                        *entry = entry.saturating_add(n);
                    }
                }
            }
            if next.len() > 20_000 {
                return out;
            }
            ways = next;
        }
        if ways.get(&total).copied().unwrap_or(0) > 1 {
            if let Some(w) = shown.windows(2).find(|w| (events[w[0]].value.power < 4) != (events[w[1]].value.power < 4)) {
                out[w[1]] = sign(events[w[1]].value.power);
            }
        }
    }
    out
}

/// One staff as braille, measure by measure. `starts` are measures before which doubled signs end and begin anew (the
/// first of a braille page); `elsewhere` the slurs of the other staves.
pub fn staff(staff: &Staff, measures: &[Measure], style: &Style, starts: &BTreeSet<usize>, elsewhere: &BTreeSet<u32>) -> Vec<Cells> {
    let apart;
    let staff = if staff.figured() {
        apart = without_chords(staff);
        &apart
    } else {
        staff
    };
    let printed = staff.voices.values().flatten().flat_map(|e| &e.heads).any(|h| h.accidental.is_some());
    // The voices in the order braille takes them: the highest first where chords are read downwards.
    let mut order: Vec<(u32, i64)> = staff
        .voices
        .iter()
        .map(|(&v, events)| {
            let steps: Vec<i64> = events.iter().flat_map(|e| &e.heads).map(|h| i64::from(h.step)).collect();
            (v, steps.iter().sum::<i64>() * 100 / steps.len().max(1) as i64)
        })
        .collect();
    order.sort_by_key(|&(v, height)| (if style.up { height } else { -height }, v));
    let mut by_measure: Vec<Vec<Vec<Event>>> = vec![Vec::new(); measures.len()];
    for (v, _) in &order {
        let mut held: Vec<Vec<Event>> = vec![Vec::new(); measures.len()];
        for e in &staff.voices[v] {
            if let Some(m) = held.get_mut(e.measure) {
                m.push(e.clone());
            }
        }
        for (m, events) in held.into_iter().enumerate() {
            // A voice that print leaves empty here is not there.
            if events.iter().any(|e| e.is_note() || e.rest.is_some_and(|r| !r.added)) {
                by_measure[m].push(events);
            }
        }
    }
    let mut time: Option<Time> = None;
    let mut plans: Vec<Option<(usize, i64, i64)>> = Vec::new();
    let mut beats: Vec<Option<i64>> = Vec::new();
    for (m, sides) in by_measure.iter_mut().enumerate() {
        time = measures[m].time.clone().or(time);
        let beat = time.as_ref().and_then(Time::beat);
        beats.push(beat);
        let len = measures[m].len;
        let step = beat.unwrap_or(QUARTER);
        // Voices that move together are chords.
        let mut i = 0;
        let figured = sides.iter().flatten().any(|e| !e.figures.is_empty());
        while i + 1 < sides.len() && !figured {
            match as_chords(&sides[i], &sides[i + 1]) {
                Some(chords) => {
                    sides[i] = chords;
                    sides.remove(i + 1);
                }
                None => i += 1,
            }
        }
        if sides.is_empty() {
            let rest = Rest { measure: true, added: false };
            sides.push(vec![Event { measure: m, len, rest: Some(rest), ..Event::default() }]);
        }
        let mut plan = None;
        if sides.len() > 1 {
            // The one voice that is always there, and the part of the measure in which the others are.
            let reach = |side: &[Event]| {
                let real = side.iter().filter(|e| !e.rest.is_some_and(|r| r.added));
                (real.clone().map(|e| e.at).min().unwrap_or(0), real.map(Event::end).max().unwrap_or(len))
            };
            for main in 0..sides.len() {
                let others = sides.iter().enumerate().filter(|&(i, _)| i != main).map(|(_, s)| reach(s));
                let (from, to) = others.fold((i64::MAX, 0), |(a, b), (c, d)| (a.min(c), b.max(d)));
                let bounds = |at: i64| at == 0 || at == len || sides[main].iter().any(|e| e.at == at && e.grace.is_none());
                if from % step == 0 && to % step == 0 && (to - from) * 2 <= len && bounds(from) && bounds(to) {
                    plan = Some((main, from, to));
                    break;
                }
            }
            if plan.is_none() && measures[m].short {
                plan = Some((0, 0, len));
            }
        }
        for (i, side) in sides.iter_mut().enumerate() {
            let (from, to) = match plan {
                Some((main, from, to)) if i != main => (from, to),
                _ => (0, len),
            };
            let mut events = std::mem::take(side);
            if plan.is_some_and(|(main, ..)| i != main) {
                events.retain(|e| !e.rest.is_some_and(|r| r.added));
            }
            let whole = events.len() == 1 && events[0].rest.is_some_and(|r| r.measure);
            *side = if whole { events } else { fill(events, m, from, to, step) };
        }
        plans.push(plan);
    }
    let again = if style.repeats { repeats(&by_measure, measures) } else { vec![false; measures.len()] };
    // Where doubled signs may not run on.
    let mut fresh: Vec<bool> = vec![false; measures.len()];
    for m in 1..measures.len() {
        fresh[m] = starts.contains(&m)
            || by_measure[m].len() != by_measure[m - 1].len()
            || measures[m - 1].bar != Bar::Plain
            || measures[m].repeat
            || !measures[m].ending.is_empty()
            || again[m]
            || again[m - 1]
            || again.get(m + 1).copied().unwrap_or(false);
    }
    // The voices as lines through the whole staff.
    let depth = by_measure.iter().map(Vec::len).max().unwrap_or(0);
    let mut lines: Vec<Vec<Event>> = vec![Vec::new(); depth];
    let mut places: Vec<Vec<Vec<usize>>> = Vec::new();
    for sides in by_measure {
        places.push(
            sides
                .into_iter()
                .enumerate()
                .map(|(l, events)| {
                    let from = lines[l].len();
                    lines[l].extend(events);
                    (from..lines[l].len()).collect()
                })
                .collect(),
        );
    }
    let mut signs: Vec<Vec<Signs>> = lines
        .iter()
        .map(|events| neighbours(events, style, &|a, b| (events[a].measure + 1..=events[b].measure).any(|m| fresh[m])))
        .collect();
    slurs(&lines, &mut signs, style, elsewhere);
    let mut key = Key::default();
    let mut out: Vec<Cells> = Vec::new();
    let mut last: Option<i32> = None;
    let mut force = true;
    for (m, sides) in places.iter().enumerate() {
        key = measures[m].key.unwrap_or(key);
        let info = &measures[m];
        force |= style.each_measure || info.key.is_some() || info.time.is_some() || info.repeat || !info.ending.is_empty() || info.segno || info.coda || info.page.is_some();
        let mut pieces: Vec<Piece> = Vec::new();
        match plans[m] {
            Some((main, from, to)) => {
                let within = |l: usize, a: i64, b: i64| -> Vec<usize> { sides[l].iter().copied().filter(|&i| (a..b).contains(&lines[l][i].at)).collect() };
                if from > 0 {
                    pieces.extend([Piece::Notes(main, within(main, 0, from)), Piece::Sign(".K")]);
                }
                for l in 0..sides.len() {
                    if l > 0 {
                        pieces.push(Piece::Sign("\"1"));
                    }
                    pieces.push(Piece::Notes(l, within(l, from, to)));
                }
                if to < info.len {
                    pieces.extend([Piece::Sign(".K"), Piece::Notes(main, within(main, to, i64::MAX))]);
                }
            }
            None => {
                for (l, side) in sides.iter().enumerate() {
                    if l > 0 {
                        pieces.push(Piece::Sign("<>"));
                    }
                    pieces.push(Piece::Notes(l, side.clone()));
                }
            }
        }
        // Grouping and value signs look over the signs between the voices.
        let flat: Vec<(usize, usize)> = pieces.iter().flat_map(|p| match p {
            Piece::Notes(l, list) => list.iter().map(|&i| (*l, i)).collect::<Vec<_>>(),
            Piece::Sign(_) => Vec::new(),
        }).collect();
        let events: Vec<&Event> = flat.iter().map(|&(l, i)| &lines[l][i]).collect();
        let marks: Vec<&Signs> = flat.iter().map(|&(l, i)| &signs[l][i]).collect();
        let full = time_len(measures, m);
        let offset = if info.short && m == 0 { (full - info.len).max(0) } else { 0 };
        let groups = grouping(&events, &marks, beats[m], offset);
        let values = value_signs(&events, &groups, info, beats[m], pieces.len() == 1);
        let mut cells = Cells { silent: events.iter().all(|e| e.rest.is_some_and(|r| r.measure) && e.figures.is_empty()), ..Cells::default() };
        if again[m] {
            let first = events[0];
            let tail = events.last().zip(marks.last()).map(|(e, s)| format!("{}{}", s.tie, e.breath.unwrap_or_default())).unwrap_or_default();
            let mut words = first.words.clone();
            words.sort_by_key(|w| w.rank);
            let (long, said) = expressions(&words);
            let octave = if said.is_empty() { "" } else { first.heads.first().map_or("", |_| octave_mark(ordered(first, style.up)[0].step)) };
            cells.repeat = Some(Atom { lead: said.len(), sign: said.len(), long, before: said, octave, marked: true, after: format!("7{tail}"), ..Atom::default() });
        }
        let beat = beats[m].unwrap_or(QUARTER);
        let mut writer = Writer { style, key, said: BTreeMap::new(), printed };
        let mut place = 0;
        for piece in &pieces {
            let (l, list) = match piece {
                Piece::Sign(sign) => {
                    if let Some(a) = cells.atoms.last_mut() {
                        a.rest_after = 0;
                    }
                    let at = cells.atoms.last().map_or(0, |a: &Atom| a.at);
                    cells.atoms.push(Atom { before: sign.to_string(), at, rest_after: 4, ..Atom::default() });
                    writer.said.clear();
                    force = true;
                    continue;
                }
                Piece::Notes(l, list) => (*l, list),
            };
            let built: Vec<Built> = list
                .iter()
                .enumerate()
                .map(|(n, &i)| {
                    let f = place + n;
                    writer.note(&lines[l][i], &signs[l][i], values[f], groups[f].is_some_and(|g| g != f))
                })
                .collect();
            let anew: Vec<Option<(String, String)>> = list
                .iter()
                .enumerate()
                .map(|(n, &i)| {
                    let mut again = Writer { style, key, said: BTreeMap::new(), printed: false };
                    let f = place + n;
                    let b = again.note(&lines[l][i], &Signs { tied_too: true, ..signs[l][i].clone() }, values[f], groups[f].is_some_and(|g| g != f));
                    ((&b.accidental, &b.body) != (&built[n].accidental, &built[n].body)).then(|| (format!("{}{}", b.pre, b.accidental), format!("{}{}", b.body, b.tail)))
                })
                .collect();
            let mut n = 0;
            let mut repeated_to = -1;
            while n < list.len() {
                let e = &lines[l][list[n]];
                // Half of a measure or a beat that is the one before it once more (Par. 18.3).
                let mut skip = 0;
                for unit in [info.len / 2, beat] {
                    if !style.repeats || info.short || unit <= 0 || e.at % unit != 0 || e.at < unit || e.grace.is_some() || (unit != beat && repeated_to >= 0) {
                        continue;
                    }
                    let from = list[..n].iter().position(|&i| lines[l][i].at >= e.at - unit);
                    let count = list[n..].iter().take_while(|&&i| lines[l][i].at < e.at + unit).count();
                    let Some(from) = from.filter(|f| n - f == count) else { continue };
                    let inside = (0..count).all(|k| {
                        let (x, y) = (&lines[l][list[from + k]], &lines[l][list[n + k]]);
                        x.at + unit == y.at && x.len == y.len && y.end() <= e.at + unit && built[n + k].repeats(&built[from + k], k == 0, k + 1 == count)
                    });
                    let chord = count == 1 && e.heads.len() > 1 && e.value.power <= 2;
                    if inside && (count >= 2 && list[n..n + count].iter().any(|&i| lines[l][i].is_note()) || chord) {
                        skip = count;
                        break;
                    }
                }
                if skip > 0 {
                    let end = &lines[l][list[n + skip - 1]];
                    let b = &built[n];
                    if let Some(a) = cells.atoms.last_mut() {
                        a.rest_after = 0;
                    }
                    let forced = !b.words.is_empty();
                    let octave = if forced { b.octave } else { "" };
                    let tail = &built[n + skip - 1].tail;
                    cells.atoms.push(Atom {
                        before: b.words.clone(),
                        octave,
                        marked: true,
                        after: format!("7{tail}"),
                        word_end: built[n + skip - 1].ends_in_word,
                        at: e.at,
                        rest_after: rest_after(end.end(), info.len, beat),
                        lead: b.words.len(),
                        sign: b.words.len(),
                        ..Atom::default()
                    });
                    force = forced || built[n + skip - 1].ends_in_word;
                    repeated_to = end.end();
                    n += skip;
                    continue;
                }
                let b = &built[n];
                force |= !b.long.is_empty();
                force |= !b.words.is_empty() && !b.words.starts_with("<C") && !b.words.starts_with("*<C") || b.words.contains('>');
                let marked = b.step.is_some_and(|s| force || last.is_none_or(|l| leaps(l, s)));
                let next = place + n + 1;
                let kept = groups[place + n].is_some() && groups.get(next).copied().flatten() == groups[place + n]
                    || signs[l][list[n]].group.is_some() && list.get(n + 1).is_some_and(|&i| signs[l][i].group == signs[l][list[n]].group)
                    || e.grace.is_some();
                let start = format!("{}{}", b.pre, b.accidental);
                let follows = start.chars().next().or_else(|| if marked { b.octave.chars().next() } else { b.body.chars().next() });
                let dot = if b.words.contains('>') && !b.words.ends_with('\'') && !b.words.ends_with('>') && follows.is_some_and(low_dots) { "'" } else { "" };
                let lead = b.words.len() + dot.len();
                cells.atoms.push(Atom {
                    before: format!("{}{dot}{start}", b.words),
                    long: b.long.clone(),
                    lead,
                    sign: lead + b.sign,
                    tied: match e.heads.iter().filter(|h| h.tied).count() {
                        0 => "",
                        1 => "@C",
                        _ => ".C",
                    },
                    anew: anew[n].as_ref().map(|(start, after)| (format!("{}{dot}{start}", b.words), after.clone())),
                    octave: b.octave,
                    marked,
                    after: format!("{}{}", b.body, b.tail),
                    word_end: b.ends_in_word,
                    figures: b.ends_in_figures,
                    at: e.at,
                    rest_after: if kept { 0 } else { rest_after(e.end(), info.len, beat) },
                });
                if b.step.is_some() {
                    last = b.step;
                    force = false;
                }
                force |= b.ends_in_word;
                n += 1;
            }
            place += list.len();
        }
        force |= pieces.len() > 1 || info.bar != Bar::Plain || !info.jumps.is_empty();
        if again[m] && cells.repeat.as_ref().is_some_and(|r| !r.octave.is_empty()) {
            force = true;
        }
        out.push(cells);
    }
    out
}

fn rest_after(end: i64, len: i64, beat: i64) -> u8 {
    if end % beat != 0 {
        1
    } else if len % 2 == 0 && end * 2 == len {
        3
    } else {
        2
    }
}

/// How long a measure should be: by the time signature in force there.
fn time_len(measures: &[Measure], m: usize) -> i64 {
    measures[..=m].iter().rev().find_map(|x| x.time.as_ref()).map_or(measures[m].len, Time::len)
}
