//! MusicXML, plain or packed (.musicxml, .xml, .mxl), read as a score (plan line D20). Both ways of ordering a file are
//! read: parts holding measures, and measures holding parts.

use std::collections::{BTreeMap, BTreeSet};

use super::encode::{expression, lower, upper, PLAIN, SYLLABLE};
use super::score::*;
use crate::docx::{self, Element};

/// Whether the bytes are a MusicXML score, plain or packed.
pub fn is_musicxml(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"PK\x03\x04") {
        return bytes.windows(9).any(|w| w == b".musicxml") && docx::parts(bytes).is_ok_and(|p| packed(&p).is_some());
    }
    let head = &bytes[..bytes.len().min(4096)];
    crate::mathml::first_element(crate::fb2::decoded(head).as_bytes()).is_some_and(|n| n.starts_with("score-"))
}

/// The score inside a package: the one its container names, else the first that is one.
fn packed(parts: &[docx::Part]) -> Option<&docx::Part> {
    let score = |p: &&docx::Part| crate::mathml::first_element(&p.bytes).is_some_and(|n| n.starts_with("score-"));
    let named = docx::xml_part(parts, "META-INF/container.xml").ok().flatten().and_then(|c| {
        let mut files = Vec::new();
        c.find_all(&|e| e.name == "rootfile", &mut files);
        files.iter().find_map(|f| f.attr("full-path").map(str::to_string))
    });
    named.and_then(|n| parts.iter().find(|p| p.name == n)).filter(score).or_else(|| parts.iter().find(score))
}

fn number(e: &Element, name: &str) -> Option<i64> {
    // No number of a score comes near these limits; a damaged file's may.
    e.element(name)?.text().trim().parse::<f64>().ok().map(|n| n.round().clamp(-1e6, 1e6) as i64)
}

fn text(e: &Element, path: &[&str]) -> String {
    e.at(path).map(|t| t.text().split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// The score a file holds.
pub fn read(bytes: &[u8]) -> Result<Score, String> {
    let parts;
    let xml = if bytes.starts_with(b"PK\x03\x04") {
        parts = docx::parts(bytes)?;
        &packed(&parts).ok_or("the package holds no score")?.bytes
    } else {
        bytes
    };
    let root = docx::read_xml(&crate::fb2::decoded(xml))?;
    let mut score = Score {
        title: text(&root, &["work", "work-title"]),
        subtitle: text(&root, &["movement-title"]),
        rights: text(&root, &["identification", "rights"]),
        ..Score::default()
    };
    if score.title.is_empty() {
        score.title = std::mem::take(&mut score.subtitle);
    }
    for c in root.element("identification").iter().flat_map(|i| i.elements("creator")) {
        let name = c.text().split_whitespace().collect::<Vec<_>>().join(" ");
        match c.attr("type").unwrap_or_default() {
            "composer" => score.composer = name,
            "lyricist" | "poet" => score.lyricist = name,
            _ => {}
        }
    }
    for credit in root.elements("credit") {
        let words = credit.elements("credit-words").map(|w| w.text()).collect::<Vec<_>>().join(" ");
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        match text(credit, &["credit-type"]).as_str() {
            "title" if score.title.is_empty() => score.title = words,
            "subtitle" if score.subtitle.is_empty() => score.subtitle = words,
            "composer" if score.composer.is_empty() => score.composer = words,
            _ => {}
        }
    }
    // Some programs give the work's number again beside a title that ends in it.
    if score.title == score.subtitle || score.title.ends_with(&format!(", {}", score.subtitle)) {
        score.subtitle.clear();
    }
    let mut measures: BTreeMap<String, Vec<(&Element, &Element)>> = BTreeMap::new();
    if root.name == "score-timewise" {
        for m in root.elements("measure") {
            for p in m.elements("part") {
                measures.entry(p.attr("id").unwrap_or_default().to_string()).or_default().push((m, p));
            }
        }
    } else {
        for p in root.elements("part") {
            measures.entry(p.attr("id").unwrap_or_default().to_string()).or_default().extend(p.elements("measure").map(|m| (m, m)));
        }
    }
    let mut left_out = BTreeSet::new();
    let mut broken = 0;
    for p in root.element("part-list").iter().flat_map(|l| l.elements("score-part")) {
        let id = p.attr("id").unwrap_or_default();
        let Some(list) = measures.get(id) else { continue };
        let name = text(p, &["part-name"]).to_lowercase();
        let sounds = p.elements("score-instrument").any(|i| text(i, &["instrument-sound"]).starts_with("strings"));
        let mut reader = Reader {
            strings: sounds || ["violin", "viola", "cello", "contrabass", "double bass"].iter().any(|n| name.contains(n)),
            left_out: &mut left_out,
            broken: 0,
            voices: BTreeMap::new(),
            directions: Vec::new(),
            starts: Vec::new(),
            stops: Vec::new(),
            measures: Vec::new(),
            columns: Vec::new(),
            again: Vec::new(),
        };
        let mut part = reader.part(list);
        broken += reader.broken;
        part.name = text(p, &["part-name"]);
        part.short_name = text(p, &["part-abbreviation"]);
        if part.name == "MusicXML Part" {
            // Finale's name for a part that has none in print. Its instrument says what it is, but not the sound chosen
            // for a singer.
            part.name = if part.kind == Kind::Voice { "Voice".to_string() } else { text(p, &["score-instrument", "instrument-name"]) };
        }
        if part.kind == Kind::Instrument && ["guitar", "lute", "ukulele", "banjo", "mandolin"].iter().any(|n| name.contains(n)) {
            part.kind = Kind::Plucked;
        }
        if part.kind == Kind::Plucked {
            // Guitar music is written as print shows it, an octave above its sound.
            part.staves.iter_mut().flat_map(|s| s.voices.values_mut()).flatten().flat_map(|e| &mut e.heads).for_each(|h| h.step -= 7 * part.octaves);
        }
        score.parts.push(part);
    }
    if score.parts.iter().all(|p| p.measures.is_empty()) {
        return Err(crate::mark!("The file holds no music.").to_string());
    }
    blank_beginning(&mut score);
    blank_end(&mut score);
    if broken > 0 {
        score.notices.push(crate::tr!("Slurs without a beginning or an end were left out: {}.", broken));
    }
    if !left_out.is_empty() {
        let names: Vec<&str> = left_out.iter().map(String::as_str).collect();
        score.notices.push(crate::tr!("These signs of the score have no braille here and were left out: {}.", names.join(", ")));
    }
    Ok(score)
}

/// Takes the empty time before the first note out of the first measure, when no part has a sign there: print begins with
/// that note, whether the file counts the time before it or not.
fn blank_beginning(score: &mut Score) {
    let first = |e: &&mut Event| e.measure == 0;
    let events = |p: &Part| p.staves.iter().flat_map(|s| s.voices.values().flatten()).filter(|e| e.measure == 0 && !e.rest.is_some_and(|r| r.added)).map(|e| e.at).min();
    let Some(blank) = score.parts.iter().filter_map(events).min().filter(|&b| b > 0) else { return };
    for p in &mut score.parts {
        let Some(m) = p.measures.first_mut().filter(|m| m.len > blank) else { continue };
        m.len -= blank;
        m.short = true;
        m.symbols.iter_mut().for_each(|s| s.at = (s.at - blank).max(0));
        for v in p.staves.iter_mut().flat_map(|s| s.voices.values_mut()) {
            v.retain(|e| e.measure > 0 || !e.rest.is_some_and(|r| r.added) || e.end() > blank);
            for e in v.iter_mut().filter(first) {
                let at = (e.at - blank).max(0);
                e.len = (e.end() - blank - at).max(0);
                e.at = at;
            }
        }
    }
}

/// The same for empty time after the last note.
fn blank_end(score: &mut Score) {
    let ends = |p: &Part| {
        let last = p.measures.len().checked_sub(1)?;
        p.staves.iter().flat_map(|s| s.voices.values().flatten()).filter(|e| e.measure == last && !e.rest.is_some_and(|r| r.added)).map(Event::end).max()
    };
    let Some(end) = score.parts.iter().filter_map(ends).max().filter(|&e| e > 0) else { return };
    for p in &mut score.parts {
        let last = p.measures.len().saturating_sub(1);
        let Some(m) = p.measures.last_mut().filter(|m| m.len > end) else { continue };
        m.len = end;
        m.short = true;
        for v in p.staves.iter_mut().flat_map(|s| s.voices.values_mut()) {
            v.retain(|e| e.measure < last || e.at < end || e.len == 0);
            v.iter_mut().filter(|e| e.measure == last).for_each(|e| e.len = e.len.min(end - e.at).max(0));
        }
    }
}

/// Something between the notes: where it stands and what it is.
struct Direction {
    measure: usize,
    at: i64,
    staff: usize,
    what: What,
}

enum What {
    Word(Word),
    /// A hairpin or a line of dashes, with its number, and its end.
    Line(String, Word),
    LineEnd(String),
    PedalDown,
    PedalUp,
}

/// A slur's start or end: its number in the file, the staff and voice, the note's place in that voice.
struct SlurEnd {
    number: String,
    time: (usize, i64),
    key: (usize, u32),
    index: usize,
}

/// One figure of a figured bass: its braille (empty where print has none), and the line of continuation after or in
/// place of it.
#[derive(Clone, Default)]
struct Figure {
    cells: String,
    line: Option<Line>,
    /// It has a number or a sign and not the line alone.
    printed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    GoesOn,
    Stops,
}

/// Figures over each other, the highest first: where they stand, the time they last where the file says so, and the
/// staff and voice of the note they are for.
#[derive(Clone)]
struct Column {
    measure: usize,
    at: i64,
    len: Option<i64>,
    key: Option<(usize, u32)>,
    parentheses: bool,
    figures: Vec<Figure>,
}

struct Reader<'a> {
    /// The part is for violins or their like.
    strings: bool,
    left_out: &'a mut BTreeSet<String>,
    broken: usize,
    voices: BTreeMap<(usize, u32), Vec<Event>>,
    directions: Vec<Direction>,
    starts: Vec<SlurEnd>,
    stops: Vec<SlurEnd>,
    measures: Vec<Measure>,
    columns: Vec<Column>,
    /// Measures that are the one before once more, by a sign of the file.
    again: Vec<usize>,
}

fn accidental(name: &str) -> Option<Accidental> {
    Some(match name.trim() {
        "sharp" | "natural-sharp" => Accidental::Sharp,
        "flat" | "natural-flat" => Accidental::Flat,
        "natural" => Accidental::Natural,
        "double-sharp" | "sharp-sharp" => Accidental::DoubleSharp,
        "flat-flat" | "double-flat" => Accidental::DoubleFlat,
        "quarter-sharp" => Accidental::QuarterSharp,
        "quarter-flat" => Accidental::QuarterFlat,
        "three-quarters-sharp" => Accidental::ThreeQuarterSharp,
        "three-quarters-flat" => Accidental::ThreeQuarterFlat,
        _ => return None,
    })
}

fn power(name: &str) -> Option<i8> {
    ["whole", "half", "quarter", "eighth", "16th", "32nd", "64th", "128th", "256th"]
        .iter()
        .position(|n| *n == name.trim())
        .map(|p| p as i8)
        .or(match name.trim() {
            "breve" => Some(-1),
            "long" => Some(-2),
            _ => None,
        })
}

/// The written value nearest to a length, for a note that does not say its own.
fn value_of(len: i64) -> Value {
    let all = (-1..=8).flat_map(|p| (0..=2).map(move |d| Value::new(p, d)));
    all.min_by_key(|v| ((v.ticks() - len).abs(), v.dots)).unwrap_or_default()
}

fn letter(name: &str) -> i32 {
    "CDEFGAB".find(name.trim()).unwrap_or(0) as i32
}

impl Reader<'_> {
    fn part(&mut self, list: &[(&Element, &Element)]) -> Part {
        let mut part = Part::default();
        let mut divisions = 1;
        let mut time: Option<Time> = None;
        let mut fifths = None;
        let mut clefs: BTreeMap<usize, (String, i64)> = BTreeMap::new();
        let mut octaves = 0;
        let mut staves = 1;
        let mut lyrics = false;
        let mut unpitched = false;
        let mut repeated = false;
        for (m, (outer, inner)) in list.iter().enumerate() {
            let mut info = Measure::default();
            let implicit = outer.attr("implicit") == Some("yes");
            if !implicit {
                info.number = outer.attr("number").unwrap_or_default().to_string();
            }
            let (mut at, mut longest) = (0i64, 0i64);
            // The notes between two moves of the file's place belong to one staff.
            let mut stream: Option<(usize, u32)> = None;
            let mut before = 0;
            // The time of the figures since the last note, and where the measure's own begin.
            let mut figured = 0;
            let columns = self.columns.len();
            let mut latest = None;
            for e in inner.element_children() {
                let length = |e: &Element| (number(e, "duration").unwrap_or(0) * QUARTER / divisions.max(1)).clamp(0, QUARTER * 256);
                match e.name.as_str() {
                    "attributes" => {
                        divisions = number(e, "divisions").unwrap_or(divisions).max(1);
                        staves = number(e, "staves").map_or(staves, |n| n.clamp(1, 9) as usize);
                        if let Some(k) = e.element("key").filter(|k| k.element("fifths").is_some()) {
                            let now = number(k, "fifths").unwrap_or(0).clamp(-7, 7) as i32;
                            if fifths != Some(now) {
                                let cancel = number(k, "cancel").map_or(if now == 0 { fifths.unwrap_or(0) } else { 0 }, |c| c.clamp(-7, 7) as i32);
                                info.key = Some(Key { fifths: now, cancel });
                                fifths = Some(now);
                            }
                        }
                        if let Some(t) = e.element("time").filter(|t| t.element("beats").is_some()) {
                            let beats: Vec<u32> = text(t, &["beats"]).split('+').filter_map(|b| b.trim().parse().ok()).map(|b: u32| b.clamp(1, 256)).collect();
                            let unit = number(t, "beat-type").unwrap_or(4).clamp(1, 128) as u32;
                            let common = match t.attr("symbol") {
                                Some("common") => Some(false),
                                Some("cut") => Some(true),
                                _ => None,
                            };
                            let now = Time { beats, unit, common };
                            if time.as_ref() != Some(&now) && !now.beats.is_empty() {
                                info.time = Some(now.clone());
                                time = Some(now);
                            }
                        }
                        for c in e.elements("clef") {
                            let staff = c.attr("number").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).max(1) - 1;
                            clefs.entry(staff).or_insert_with(|| (text(c, &["sign"]), number(c, "line").unwrap_or(0)));
                            if staff == 0 && m == 0 {
                                octaves = number(c, "clef-octave-change").unwrap_or(0) as i32;
                            }
                        }
                        for s in e.elements("measure-style").filter_map(|s| s.element("measure-repeat")) {
                            repeated = s.attr("type") == Some("start");
                        }
                    }
                    "backup" => {
                        figured = 0;
                        at = (at - length(e)).max(0);
                        stream = None;
                    }
                    "forward" => {
                        figured = 0;
                        at += length(e);
                        longest = longest.max(at);
                    }
                    "note" => {
                        let chord = e.element("chord").is_some();
                        let grace = e.element("grace");
                        let len = if grace.is_some() { 0 } else { length(e) };
                        if !chord {
                            before = at;
                            at += len;
                            longest = longest.max(at);
                        }
                        let hidden = e.attr("print-object") == Some("no");
                        if hidden && e.element("rest").is_none() {
                            continue;
                        }
                        lyrics |= e.element("lyric").is_some();
                        unpitched |= e.element("unpitched").is_some();
                        // The notes of a chord after its first may come without their voice (Sibelius).
                        let voice = number(e, "voice").map(|v| v.max(0) as u32);
                        let voice = voice.or(stream.filter(|_| chord).map(|k| k.1)).unwrap_or(1);
                        let staff = number(e, "staff").unwrap_or(1).clamp(1, 9) as usize - 1;
                        let key = match stream {
                            Some(k) if k.1 == voice => k,
                            _ => (staff, voice),
                        };
                        stream = Some(key);
                        latest = stream;
                        if !chord && grace.is_none() {
                            figured = 0;
                            self.columns[columns..].iter_mut().filter(|c| c.key.is_none()).for_each(|c| c.key = Some(key));
                        }
                        staves = staves.max(staff + 1);
                        self.note(e, m, before, len, key, chord, hidden);
                    }
                    "direction" => self.direction(e, m, at, divisions, &mut info),
                    "harmony" => {
                        let offset = number(e, "offset").unwrap_or(0) * QUARTER / divisions.max(1);
                        info.symbols.push(Symbol { at: (at + offset).max(0), cells: harmony(e) });
                    }
                    "barline" => {
                        let right = e.attr("location").unwrap_or("right") == "right";
                        match e.element("repeat").and_then(|r| r.attr("direction")) {
                            Some("forward") => info.repeat = true,
                            Some(_) => info.bar = Bar::Repeat,
                            None if right => match text(e, &["bar-style"]).as_str() {
                                "light-heavy" => info.bar = Bar::Final,
                                "light-light" | "heavy-heavy" | "heavy-light" => info.bar = Bar::Double,
                                _ => {}
                            },
                            None => {}
                        }
                        if let Some(n) = e.element("ending").filter(|n| n.attr("type") == Some("start")) {
                            info.ending = n.attr("number").unwrap_or("1").to_string();
                        }
                        info.bar_fermata |= right && e.element("fermata").is_some();
                    }
                    "print" if e.attr("new-page") == Some("yes") => {
                        info.page = e.attr("page-number").and_then(|n| n.parse().ok());
                    }
                    "figured-bass" if e.attr("print-object") != Some("no") => {
                        let len = Some(length(e)).filter(|&l| l > 0);
                        let figures: Vec<Figure> = e.elements("figure").map(figure).collect();
                        self.columns.push(Column { measure: m, at: at + figured, len, key: None, parentheses: e.attr("parentheses") == Some("yes"), figures });
                        figured += len.unwrap_or(0);
                    }
                    _ => {}
                }
            }
            // Figures after the last note are for it.
            self.columns[columns..].iter_mut().filter(|c| c.key.is_none()).for_each(|c| c.key = latest);
            let full = time.as_ref().map_or(longest, Time::len);
            let ends = m == 0 || m + 1 == list.len() || implicit || list.get(m + 1).is_some_and(|n| n.0.attr("implicit") == Some("yes"));
            info.short = longest > 0 && longest < full && ends;
            info.len = if longest > full || info.short { longest } else { full };
            if repeated && m > 0 && !self.voices.values().flatten().any(|e| e.measure == m) {
                self.again.push(m);
                for events in self.voices.values_mut() {
                    let again: Vec<Event> = events.iter().filter(|e| e.measure + 1 == m).map(|e| Event { measure: m, words: Vec::new(), ends: Vec::new(), ..e.clone() }).collect();
                    events.extend(again);
                }
            }
            self.measures.push(info);
        }
        let bass = clefs.get(&0).is_some_and(|c| c.0 == "F");
        lyrics &= !(staves == 1 && bass && self.typed_figures());
        self.close_rests();
        self.join_slurs();
        self.place_directions();
        self.arpeggios();
        self.place_figures();
        let tab: Vec<usize> = clefs.iter().filter(|(_, c)| c.0 == "TAB").map(|(&s, _)| s).collect();
        for staff in 0..staves {
            if tab.contains(&staff) && tab.len() < staves {
                continue;
            }
            let voices = self.voices.iter().filter(|(k, _)| k.0 == staff).map(|(k, v)| (k.1, v.clone())).collect();
            let low = match clefs.get(&staff) {
                Some((sign, line)) => match sign.as_str() {
                    "F" | "percussion" => true,
                    "C" => *line >= 4,
                    _ => false,
                },
                None => staff > 0,
            };
            part.staves.push(Staff { voices, low });
        }
        part.kind = match () {
            _ if part.staves.len() > 1 => Kind::Keyboard,
            _ if unpitched || clefs.get(&0).is_some_and(|c| c.0 == "percussion") => Kind::Percussion,
            _ if lyrics => Kind::Voice,
            _ if !tab.is_empty() => Kind::Plucked,
            _ => Kind::Instrument,
        };
        if part.kind == Kind::Percussion {
            // The file counts the staff's lines as in a treble clef; braille takes them as in a bass clef.
            for e in part.staves.iter_mut().flat_map(|s| s.voices.values_mut()).flatten() {
                for h in &mut e.heads {
                    h.step -= 12;
                    h.shape = None;
                }
            }
        }
        if part.kind == Kind::Voice {
            part.staves.iter_mut().flat_map(|s| s.voices.values_mut()).for_each(|v| syllables(v));
        }
        part.measures = std::mem::take(&mut self.measures);
        part.octaves = octaves;
        part
    }

    #[allow(clippy::too_many_arguments)]
    fn note(&mut self, e: &Element, m: usize, at: i64, len: i64, key: (usize, u32), chord: bool, hidden: bool) {
        let events = self.voices.entry(key).or_default();
        let index = if chord && !events.is_empty() { events.len() - 1 } else { events.len() };
        if index == events.len() {
            let value = e.element("type").and_then(|t| power(&t.text())).map(|p| Value::new(p, e.elements("dot").count().min(3) as u8));
            let mut event = Event { measure: m, at, len, ..Event::default() };
            if let Some(rest) = e.element("rest") {
                let whole = rest.attr("measure") == Some("yes") || value.is_none();
                event.rest = Some(Rest { measure: whole, added: hidden });
            }
            let modified = e.element("time-modification");
            let (actual, normal) = modified.map_or((1, 1), |t| (number(t, "actual-notes").unwrap_or(1).max(1), number(t, "normal-notes").unwrap_or(1).max(1)));
            event.value = value.unwrap_or_else(|| value_of(len * actual / normal));
            if let Some(g) = e.element("grace") {
                event.grace = Some(g.attr("slash") == Some("yes"));
            }
            if actual != normal && event.grace.is_none() {
                event.tuplet = Some(Tuplet { actual: actual as u32, normal: normal as u32, start: false, stop: false });
            }
            events.push(event);
        }
        let event = &mut events[index];
        if event.rest.is_none() {
            let mut head = Head::default();
            if let Some(p) = e.element("pitch") {
                head.step = number(p, "octave").unwrap_or(4).clamp(0, 9) as i32 * 7 + letter(&text(p, &["step"]));
                let alter = p.element("alter").and_then(|a| a.text().trim().parse::<f64>().ok()).unwrap_or(0.0);
                // Quarter tones are said by their printed signs only.
                head.alter = (alter.fract() == 0.0).then_some(alter as i32);
            } else if let Some(u) = e.element("unpitched") {
                // One line is C in the fourth octave, which lies 12 steps higher until the part is known to be drums.
                head.step = if u.element("display-step").is_some() { number(u, "display-octave").unwrap_or(4).clamp(0, 9) as i32 * 7 + letter(&text(u, &["display-step"])) } else { 40 };
            }
            if let Some(a) = e.element("accidental") {
                head.accidental = accidental(&a.text()).map(|sign| Printed { sign, parentheses: a.attr("parentheses") == Some("yes") });
            }
            head.shape = match text(e, &["notehead"]).as_str() {
                "x" | "cross" | "circle-x" => Some("5B"),
                "diamond" => Some("5L"),
                _ => None,
            };
            let ties = |kind: &str| e.elements("tie").any(|t| t.attr("type") == Some(kind)) || e.elements("notations").flat_map(|n| n.elements("tied")).any(|t| t.attr("type") == Some(kind));
            (head.tie, head.tied, head.rings) = (ties("start"), ties("stop"), ties("let-ring"));
            for t in e.elements("notations").flat_map(|n| n.elements("technical")).flat_map(Element::element_children) {
                match t.name.as_str() {
                    "fingering" => {
                        let finger = match t.text().trim() {
                            "1" => "A",
                            "2" => "B",
                            "3" => "L",
                            "4" => "1",
                            "5" => "K",
                            _ => "",
                        };
                        if t.attr("substitution") == Some("yes") && !finger.is_empty() {
                            head.fingers.push('C');
                        }
                        head.fingers.push_str(finger);
                    }
                    "open-string" => head.fingers.push('K'),
                    // The same circle over a note is an open string here, and an open horn or cymbal elsewhere.
                    "open" if self.strings => head.fingers.push('K'),
                    "thumb-position" => head.fingers.push_str("*K"),
                    "harmonic" if t.element("artificial").is_none() => head.fingers.push('K'),
                    _ => {}
                }
            }
            event.heads.push(head);
            event.heads.sort_by_key(|h| h.step);
        }
        for l in e.elements("lyric") {
            let parts: Vec<String> = l.elements("text").map(|t| t.text()).collect();
            if parts.is_empty() {
                continue;
            }
            let syllabic = l.elements("syllabic").last().map(|s| s.text()).unwrap_or_default();
            event.lyrics.push(Lyric {
                verse: l.attr("number").unwrap_or("1").to_string(),
                syllables: if l.element("elision").is_some() { parts.len() as u8 } else { 1 },
                text: parts.join(if l.element("elision").is_some() { " " } else { "" }),
                goes_on: matches!(syllabic.trim(), "begin" | "middle"),
            });
        }
        for n in e.elements("notations").flat_map(Element::element_children) {
            match n.name.as_str() {
                "slur" => {
                    let end = SlurEnd { number: n.attr("number").unwrap_or("1").to_string(), time: (m, at), key, index };
                    match n.attr("type") {
                        Some("start") => self.starts.push(end),
                        Some("stop") => self.stops.push(end),
                        _ => {}
                    }
                }
                "tuplet" => {
                    if let Some(t) = &mut event.tuplet {
                        t.start |= n.attr("type") == Some("start");
                        t.stop |= n.attr("type") == Some("stop");
                    }
                }
                "fermata" => {
                    event.fermata = Some(match n.text().trim() {
                        "angled" | "double-angled" => "^<L",
                        "square" | "double-square" => ";<L",
                        _ => "<L",
                    });
                }
                "arpeggiate" if n.attr("direction") == Some("down") => event.nuances.push(Nuance::ArpeggioDown),
                "arpeggiate" => event.nuances.push(Nuance::ArpeggioUp),
                "glissando" | "slide" => event.slides |= n.attr("type") == Some("start"),
                "articulations" => {
                    for a in n.element_children() {
                        match a.name.as_str() {
                            "staccato" => event.nuances.push(Nuance::Staccato),
                            "staccatissimo" | "spiccato" => event.nuances.push(Nuance::Staccatissimo),
                            "detached-legato" => event.nuances.push(Nuance::MezzoStaccato),
                            "tenuto" => event.nuances.push(Nuance::Tenuto),
                            "accent" => event.nuances.push(Nuance::Accent),
                            "strong-accent" => event.nuances.push(Nuance::Martellato),
                            "breath-mark" => event.breath = Some(">1"),
                            "caesura" => event.breath = Some(",/"),
                            "scoop" => event.into = Some("<'C"),
                            "falloff" => event.out_of = Some("C<B"),
                            other => {
                                self.left_out.insert(other.to_string());
                            }
                        }
                    }
                }
                "technical" => {
                    for t in n.element_children() {
                        match t.name.as_str() {
                            "up-bow" => event.bow = Some("<'"),
                            "down-bow" => event.bow = Some("<B"),
                            "string" => event.string = t.text().trim().parse().ok().filter(|s| (1..=7).contains(s)),
                            "harmonic" => event.artificial_harmonic |= t.element("artificial").is_some(),
                            // Written with the note, or left to the print's tablature.
                            "fingering" | "open-string" | "thumb-position" | "fret" | "pluck" => {}
                            "open" if self.strings => {}
                            other => {
                                self.left_out.insert(other.to_string());
                            }
                        }
                    }
                }
                "ornaments" => ornaments(n, event, self.left_out),
                "dynamics" => {
                    let cells: String = n.element_children().filter(|d| d.name != "other-dynamics").map(|d| d.name.to_uppercase()).collect();
                    if !cells.is_empty() {
                        event.words.push(Word { cells, rank: 2 });
                    }
                }
                "non-arpeggiate" => {
                    self.left_out.insert(n.name.clone());
                }
                _ => {}
            }
        }
        event.nuances.sort();
        event.nuances.dedup();
        // A line and a dot on one note are one sign.
        if event.nuances.contains(&Nuance::Staccato) && event.nuances.contains(&Nuance::Tenuto) {
            event.nuances.retain(|n| !matches!(n, Nuance::Staccato | Nuance::Tenuto));
            event.nuances.push(Nuance::MezzoStaccato);
            event.nuances.sort();
        }
        if event.tremolo.is_some_and(|t| t.alternating) || e.elements("notations").flat_map(|n| n.elements("ornaments")).flat_map(|o| o.elements("tremolo")).any(|t| t.attr("type") == Some("stop")) {
            // The two notes of an alternating tremolo are written at half their value by some programs.
            event.tuplet = None;
        }
    }

    fn direction(&mut self, e: &Element, m: usize, at: i64, divisions: i64, info: &mut Measure) {
        let at = (at + number(e, "offset").unwrap_or(0) * QUARTER / divisions.max(1)).max(0);
        let staff = number(e, "staff").unwrap_or(1).clamp(1, 9) as usize - 1;
        let sound = e.element("sound");
        let jumps = sound.is_some_and(|s| ["dacapo", "dalsegno", "fine", "tocoda"].iter().any(|a| s.attr(a).is_some()));
        let tempo = sound.is_some_and(|s| s.attr("tempo").is_some());
        let mut words = String::new();
        let mut dynamics = String::new();
        let mut metronome = String::new();
        let mut dashes: Option<String> = None;
        let mut push = |what: What| self.directions.push(Direction { measure: m, at, staff, what });
        for kind in e.elements("direction-type").flat_map(Element::element_children) {
            let line = |name: &str| format!("{name}{}", kind.attr("number").unwrap_or("1"));
            match kind.name.as_str() {
                "words" => {
                    words.push(' ');
                    words.push_str(&kind.text());
                }
                "dynamics" => {
                    for d in kind.element_children() {
                        dynamics.push_str(if d.name == "other-dynamics" { String::new() } else { d.name.to_uppercase() }.as_str());
                        if d.name == "other-dynamics" {
                            words.push(' ');
                            words.push_str(&d.text());
                        }
                    }
                }
                "wedge" => match kind.attr("type") {
                    Some("crescendo") => push(What::Line(line("w"), Word { cells: "C".into(), rank: 3 })),
                    Some("diminuendo") => push(What::Line(line("w"), Word { cells: "D".into(), rank: 3 })),
                    Some("stop") => push(What::LineEnd(line("w"))),
                    _ => {}
                },
                "dashes" => match kind.attr("type") {
                    Some("start") => dashes = Some(line("d")),
                    Some("stop") => push(What::LineEnd(line("d"))),
                    _ => {}
                },
                "pedal" => match kind.attr("type") {
                    Some("start" | "change" | "resume") => push(What::PedalDown),
                    Some("stop" | "discontinue") => push(What::PedalUp),
                    _ => {}
                },
                "metronome" => metronome = metronome_cells(kind),
                "rehearsal" => info.rehearsal = kind.text().trim().to_string(),
                "segno" => info.segno = true,
                "coda" => info.coda = true,
                "harp-pedals" | "string-mute" | "scordatura" | "accordion-registration" | "percussion" | "image" => {
                    self.left_out.insert(kind.name.clone());
                }
                _ => {}
            }
        }
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if jumps && !words.is_empty() {
            info.jumps.push(expression(&words));
            return;
        }
        // A new tempo heads a section where a bar sets it off; elsewhere it stands in the line.
        let heads = m == 0 || self.measures[m - 1].bar != Bar::Plain;
        if heads && at == 0 && (tempo || !metronome.is_empty()) && (!words.is_empty() || !metronome.is_empty()) && info.tempo.is_empty() && info.metronome.is_empty() {
            (info.tempo, info.metronome) = (words, metronome);
            return;
        }
        if !metronome.is_empty() {
            push(What::Word(Word { cells: format!("{PLAIN}{metronome}"), rank: 0 }));
        }
        let mut cells = expression(&words);
        if !cells.is_empty() && !dynamics.is_empty() {
            // Words beside a dynamic make one expression with it.
            push(What::Word(Word { cells: format!("{cells} {dynamics}'"), rank: 2 }));
        } else if !cells.is_empty() {
            let rank = if tempo { 0 } else { 1 };
            match dashes {
                Some(name) => {
                    cells.push_str(if cells.ends_with('\'') { "'" } else { "''" });
                    push(What::Line(name, Word { cells, rank }));
                }
                None => push(What::Word(Word { cells, rank })),
            }
        } else if !dynamics.is_empty() {
            push(What::Word(Word { cells: dynamics, rank: 2 }));
        }
    }

    /// A rest that fills its voice's measure is the rest of a measure.
    fn close_rests(&mut self) {
        for events in self.voices.values_mut() {
            for i in 0..events.len() {
                let m = events[i].measure;
                let alone = (i == 0 || events[i - 1].measure != m) && events.get(i + 1).is_none_or(|n| n.measure != m);
                let e = &mut events[i];
                if let Some(r) = &mut e.rest {
                    let full = e.len >= self.measures[m].len;
                    r.measure = alone && full && e.fermata.is_none();
                }
            }
        }
    }

    /// Gives each slur's two ends a number of their own.
    fn join_slurs(&mut self) {
        let mut stops = std::mem::take(&mut self.stops);
        let mut starts = std::mem::take(&mut self.starts);
        starts.sort_by_key(|s| s.time);
        stops.sort_by_key(|s| s.time);
        let mut id = 0;
        // The last start before an end with the same number is its own.
        let mut used = vec![false; starts.len()];
        for stop in &stops {
            let place = (stop.time, stop.key, stop.index);
            // Hands and voices may use one number at once: the same voice first, then the same staff.
            let near = |s: &SlurEnd| if s.key == stop.key { 0 } else { 1 + usize::from(s.key.0 != stop.key.0) };
            let found = (0..starts.len()).rev().filter(|&i| {
                let s = &starts[i];
                !used[i] && s.number == stop.number && s.time <= stop.time && (s.time, s.key, s.index) != place && (s.key != stop.key || s.index < stop.index)
            }).min_by_key(|&i| near(&starts[i]));
            let Some(i) = found else {
                self.broken += 1;
                continue;
            };
            used[i] = true;
            id += 1;
            let s = &starts[i];
            if let Some(e) = self.voices.get_mut(&s.key).and_then(|v| v.get_mut(s.index)) {
                e.slurs.push(id);
            }
            if let Some(e) = self.voices.get_mut(&stop.key).and_then(|v| v.get_mut(stop.index)) {
                e.slurred.push(id);
            }
        }
        self.broken += used.iter().filter(|u| !**u).count();
    }

    /// The voices of a staff, the one with the highest notes first.
    fn voices_of(&self, staff: usize) -> Vec<(usize, u32)> {
        let mut keys: Vec<(usize, u32)> = self.voices.keys().copied().filter(|k| k.0 == staff).collect();
        keys.sort_by_key(|k| k.1);
        keys
    }

    /// The note a sign before it goes to: at its place, else the next in the staff.
    fn note_at(&self, staff: usize, time: (usize, i64), notes: bool) -> Option<((usize, u32), usize)> {
        let mut best: Option<((usize, i64), (usize, u32), usize)> = None;
        for key in self.voices_of(staff) {
            let fits = |e: &Event| (e.measure, e.at) >= time && (e.is_note() || (!notes && !e.rest.is_some_and(|r| r.added)));
            if let Some(i) = self.voices[&key].iter().position(fits) {
                let e = &self.voices[&key][i];
                if best.is_none_or(|b| (e.measure, e.at) < b.0) {
                    best = Some(((e.measure, e.at), key, i));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// The last note of the staff that begins before `time`.
    fn note_before(&self, staff: usize, time: (usize, i64)) -> Option<((usize, u32), usize)> {
        let mut best: Option<((usize, i64), (usize, u32), usize)> = None;
        for key in self.voices_of(staff) {
            if let Some(i) = self.voices[&key].iter().rposition(|e| (e.measure, e.at) < time && e.is_note() && e.grace.is_none()) {
                let e = &self.voices[&key][i];
                if best.is_none_or(|b| (e.measure, e.at) > b.0) {
                    best = Some(((e.measure, e.at), key, i));
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    fn event(&mut self, place: ((usize, u32), usize)) -> Option<&mut Event> {
        self.voices.get_mut(&place.0)?.get_mut(place.1)
    }

    fn place_directions(&mut self) {
        let list = std::mem::take(&mut self.directions);
        let last_staff = self.voices.keys().map(|k| k.0).max().unwrap_or(0);
        let mut open: BTreeMap<(usize, String), (&'static str, ((usize, u32), usize))> = BTreeMap::new();
        for d in &list {
            let time = (d.measure, d.at);
            match &d.what {
                What::Word(w) | What::Line(_, w) => {
                    let notes = w.rank >= 2 || matches!(d.what, What::Line(..));
                    let Some(place) = self.note_at(d.staff, time, notes) else { continue };
                    if let What::Line(name, _) = &d.what {
                        let end = match w.cells.as_str() {
                            "C" => ">3",
                            "D" => ">4",
                            _ => ">'",
                        };
                        open.insert((d.staff, name.clone()), (end, place));
                    }
                    if let Some(e) = self.event(place) {
                        e.words.push(w.clone());
                    }
                }
                What::LineEnd(name) => {
                    let Some((end, start)) = open.remove(&(d.staff, name.clone())) else { continue };
                    // A dynamic or another line at the same place says that this one is over; so does the end.
                    let next = list.iter().any(|o| o.staff == d.staff && (o.measure, o.at) == time && matches!(&o.what, What::Word(w) | What::Line(_, w) if w.rank >= 2));
                    let over = !self.voices.iter().any(|(k, v)| k.0 == d.staff && v.iter().any(|e| (e.measure, e.at) >= time && e.is_note()));
                    if next || over {
                        continue;
                    }
                    let Some(place) = self.note_before(d.staff, time) else { continue };
                    let began = self.voices[&start.0][start.1].clone();
                    if let Some(e) = self.event(place).filter(|e| (e.measure, e.at) >= (began.measure, began.at)) {
                        e.ends.push(end);
                    }
                }
                What::PedalDown => {
                    let at = [last_staff, 0].into_iter().find_map(|s| {
                        let place = self.note_at(s, time, false)?;
                        let e = &self.voices[&place.0][place.1];
                        ((e.measure, e.at) == time).then_some(place)
                    });
                    let place = at.or_else(|| self.note_at(last_staff, time, false));
                    if let Some(e) = place.and_then(|p| self.event(p)) {
                        // Up and down again at one place is the sign for down alone.
                        e.pedal_down = Some("<C");
                    }
                }
                What::PedalUp => {
                    let again = list.iter().any(|o| matches!(o.what, What::PedalDown) && (o.measure, o.at) == time);
                    let over = !self.voices.values().flatten().any(|e| (e.measure, e.at) >= time);
                    if again || over {
                        continue;
                    }
                    if let Some(e) = self.note_before(last_staff, time).and_then(|p| self.event(p)) {
                        e.pedal_up = true;
                    }
                }
            }
        }
    }

    /// The note that sounds at the column's place: in the voice it is for, else in another of the staff, the lowest first.
    fn note_of(&self, c: &Column) -> Option<((usize, u32), usize)> {
        let key = c.key?;
        let lowest = |k: &(usize, u32)| self.voices[k].iter().filter(|e| e.measure == c.measure).flat_map(|e| &e.heads).map(|h| h.step).min().unwrap_or(i32::MAX);
        let mut keys: Vec<(usize, u32)> = self.voices_of(key.0);
        keys.sort_by_key(|k| (*k != key, lowest(k)));
        let find = |sounds: &dyn Fn(&Event) -> bool| {
            keys.iter().find_map(|k| self.voices[k].iter().rposition(|e| e.measure == c.measure && e.grace.is_none() && !e.rest.is_some_and(|r| r.added) && sounds(e)).map(|i| (*k, i)))
        };
        // Lengths that do not come out whole may put the same place a little earlier or later.
        find(&|e| e.at <= c.at + NEAR && e.end() > c.at + NEAR).or_else(|| find(&|e| e.at <= c.at + NEAR)).or_else(|| find(&|_| true))
    }

    /// The figures of a bass typed as the words under its notes become figures: `6/5` or verses for figures over each
    /// other, words after each other on one note for figures after each other. Numbers with none over another may be
    /// fingers, beats or steps of the scale: those stay words.
    fn typed_figures(&mut self) -> bool {
        // The figures of an event, column by column, from the top down; a column may be empty.
        let of = |e: &Event| -> Vec<Vec<String>> {
            let mut lyrics: Vec<&Lyric> = e.lyrics.iter().collect();
            lyrics.sort_by_key(|l| l.verse.parse().unwrap_or(0u32));
            let mut columns: Vec<Vec<String>> = Vec::new();
            for l in lyrics {
                for (i, word) in l.text.split(' ').enumerate() {
                    if columns.len() <= i {
                        columns.push(Vec::new());
                    }
                    columns[i].extend(word.split('/').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()));
                }
            }
            columns
        };
        let is_figure = |t: &String| t.chars().any(|c| c.is_ascii_digit() || "#bn\u{266d}\u{266e}\u{266f}".contains(c)) && t.chars().all(|c| c.is_ascii_digit() || "#bnx+-\\\u{266d}\u{266e}\u{266f}".contains(c));
        let all: Vec<Vec<String>> = self.voices.values().flatten().flat_map(of).collect();
        let figures = all.iter().flatten().filter(|t| is_figure(t)).count();
        // A slip of the typist's here and there does not make them words.
        if !self.columns.is_empty() || figures * 10 < all.iter().flatten().count() * 9 || !all.iter().any(|t| t.len() > 1 && t.iter().all(is_figure)) {
            return false;
        }
        // An accidental alone stands for the third.
        let number = |t: &String| t.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(3i32);
        for (&key, events) in &mut self.voices {
            for e in events.iter_mut().filter(|e| !e.lyrics.is_empty()) {
                let typed = of(e);
                let mut above: &[String] = &[];
                for (i, column) in typed.iter().enumerate().filter(|(_, c)| !c.is_empty()) {
                    if !column.iter().all(is_figure) {
                        self.left_out.insert("lyric".to_string());
                    }
                    // One figure after several follows the nearest of them: the 3 after 5/4 the 4, the 6 after 7/3 the 7.
                    let row = if let [one] = &column[..] { (0..above.len()).min_by_key(|&r| (number(&above[r]) - number(one)).abs()).unwrap_or(0) } else { 0 };
                    let mut figures = vec![Figure::default(); row];
                    figures.extend(column.iter().map(|t| written(&[], t, None)));
                    let at = e.at + (e.end() - e.at) * i as i64 / typed.len() as i64;
                    self.columns.push(Column { measure: e.measure, at, len: None, key: Some(key), parentheses: false, figures });
                    above = column;
                }
                e.lyrics.clear();
            }
        }
        true
    }

    /// Writes the figures of a figured bass to their notes (Par. 30.2).
    fn place_figures(&mut self) {
        let mut columns = std::mem::take(&mut self.columns);
        let signs = |c: &Column| c.figures.iter().any(|f| f.printed || f.line.is_some());
        columns.retain(signs);
        columns.sort_by_key(|c| (c.key.map(|k| k.0), c.measure, c.at));
        let mut placed: BTreeMap<((usize, u32), usize), Vec<Column>> = BTreeMap::new();
        for (i, c) in columns.iter().enumerate() {
            let Some(place) = self.note_of(c) else {
                self.left_out.insert("figured-bass".to_string());
                continue;
            };
            placed.entry(place).or_default().push(c.clone());
            // Lines that go on under the notes up to the next figures that say so, or for the time the file gives.
            let next = columns.get(i + 1).filter(|n| n.key.map(|k| k.0) == c.key.map(|k| k.0));
            let said = next.filter(|n| n.figures.iter().any(|f| !f.printed && f.line.is_some())).map(|n| (n.measure, n.at));
            let until = said.or(c.len.map(|l| (c.measure, c.at + l)));
            let goes_on = c.figures.iter().any(|f| f.line == Some(Line::GoesOn));
            let mut under = 0;
            if let Some((m, at)) = until.filter(|_| goes_on) {
                let line = |f: &Figure| Figure { cells: if f.line == Some(Line::GoesOn) { "A".into() } else { String::new() }, printed: f.line == Some(Line::GoesOn), line: None };
                let within = |e: &Event| (e.measure, e.at) > (c.measure, c.at + NEAR) && (e.measure, e.at + NEAR) < (m, at) && e.is_note() && e.grace.is_none();
                for (k, e) in self.voices[&place.0].iter().enumerate().filter(|(_, e)| within(e)) {
                    under += 1;
                    placed.entry((place.0, k)).or_default().push(Column { measure: e.measure, at: e.at, figures: c.figures.iter().map(line).collect(), ..c.clone() });
                }
            }
            // A line that ends under the note it began with.
            let own = |f: &Figure| f.printed && (f.line == Some(Line::Stops) || f.line.is_some() && said.is_none() && under == 0);
            if c.figures.iter().any(own) {
                let line = |f: &Figure| Figure { cells: if own(f) { "A".into() } else { String::new() }, printed: own(f), line: None };
                placed.entry(place).or_default().push(Column { figures: c.figures.iter().map(line).collect(), ..c.clone() });
            }
        }
        for (place, list) in placed {
            if let Some(e) = self.event(place) {
                e.figures = figures_cells(e.at, list);
            }
        }
        for m in std::mem::take(&mut self.again) {
            for events in self.voices.values_mut() {
                let before: Vec<(i64, String)> = events.iter().filter(|e| e.measure + 1 == m && !e.figures.is_empty()).map(|e| (e.at, e.figures.clone())).collect();
                for e in events.iter_mut().filter(|e| e.measure == m && e.grace.is_none()) {
                    e.figures = before.iter().find(|b| b.0 == e.at).map(|b| b.1.clone()).unwrap_or_default();
                }
            }
        }
    }

    /// An arpeggio in both hands at once goes through both.
    fn arpeggios(&mut self) {
        let has = |e: &Event| e.nuances.contains(&Nuance::ArpeggioUp);
        let places: Vec<(usize, (usize, i64))> = self.voices.iter().flat_map(|(k, v)| v.iter().filter(|e| has(e)).map(|e| (k.0, (e.measure, e.at)))).collect();
        for (key, events) in &mut self.voices {
            for e in events.iter_mut().filter(|e| e.nuances.contains(&Nuance::ArpeggioUp)) {
                if places.iter().any(|p| p.0 != key.0 && p.1 == (e.measure, e.at)) {
                    e.nuances.iter_mut().filter(|n| **n == Nuance::ArpeggioUp).for_each(|n| *n = Nuance::ArpeggioBothUp);
                    e.nuances.sort();
                }
            }
        }
    }
}

/// Places nearer to each other than this are one.
const NEAR: i64 = QUARTER / 128;

/// One figure of a figured bass (Par. 30.2.1, Table 26): signs before the number wherever print has them, a stroke
/// through it as dots 5-6, an accidental alone with dots 1-3 after it.
fn figure(e: &Element) -> Figure {
    let line = e.element("extend").map(|x| if x.attr("type") == Some("stop") { Line::Stops } else { Line::GoesOn });
    written(&[text(e, &["prefix"]), text(e, &["suffix"])], &text(e, &["figure-number"]), line)
}

/// A figure from the names of its signs, its number, which may have signs typed with it, and its line.
fn written(names: &[String], number: &str, line: Option<Line>) -> Figure {
    let mut signs = String::new();
    let mut crossed = false;
    let mut dash = false;
    for name in names {
        match name.as_str() {
            "plus" => signs.push('+'),
            "slash" | "back-slash" | "vertical" | "cross" => crossed = true,
            name => signs.push_str(accidental(name).map(Accidental::cells).unwrap_or_default()),
        }
    }
    let mut digits = String::new();
    for c in number.chars() {
        match c {
            '0'..='9' => digits.push(c),
            '#' | '\u{266f}' => signs.push('%'),
            'b' | '\u{266d}' => signs.push('<'),
            'n' | '\u{266e}' => signs.push('*'),
            '\u{1d12a}' | 'x' => signs.push_str("%%"),
            '\u{1d12b}' => signs.push_str("<<"),
            '+' => signs.push('+'),
            '/' | '\\' | '|' => crossed = true,
            '-' | '_' | '\u{2013}' | '\u{2014}' => dash = true,
            _ => {}
        }
    }
    let alone = if signs.ends_with(['%', '<', '*']) { "K" } else { "" };
    let cells = match () {
        _ if !digits.is_empty() => format!("{signs}{}{digits}", if crossed { ";" } else { "" }),
        _ if crossed => format!("{signs}/"),
        _ if !signs.is_empty() => format!("{signs}{alone}"),
        _ if dash => "A".to_string(),
        _ => String::new(),
    };
    Figure { printed: !cells.is_empty(), cells: if cells.is_empty() && line.is_some() { "A".to_string() } else { cells }, line }
}

/// The figures under one note that begins at `at`: each column from the lowest figure up after a numeric indicator, and
/// a dot 3 for a figure that one column lacks and another has (Par. 30.2).
fn figures_cells(at: i64, mut columns: Vec<Column>) -> String {
    columns.sort_by_key(|c| c.at);
    if let [one] = &mut columns[..] {
        while one.figures.last().is_some_and(|f| f.cells.is_empty()) {
            one.figures.pop();
        }
        let blank = one.figures.iter().take_while(|f| f.cells.is_empty()).count();
        one.figures.drain(..blank);
    }
    let rows = columns.iter().map(|c| c.figures.len()).max().unwrap_or(0);
    let mut out = String::new();
    // Print puts the first figures after the note's beginning.
    if columns.first().is_some_and(|c| c.at > at + NEAR) {
        out.push_str("#'");
    }
    for c in &mut columns {
        c.figures.resize(rows, Figure::default());
        let cells: String = c.figures.iter().rev().map(|f| if f.cells.is_empty() { "'" } else { &f.cells }).collect();
        let marks = if c.parentheses { ",'" } else { "" };
        out.push_str(&format!("{marks}#{cells}{marks}"));
    }
    out
}

fn ornaments(list: &Element, event: &mut Event, left_out: &mut BTreeSet<String>) {
    let all: Vec<&Element> = list.element_children().collect();
    for (i, o) in all.iter().enumerate() {
        // Accidentals follow the ornament they change: the upper note's, then the lower one's.
        let changes: String = all[i + 1..]
            .iter()
            .take_while(|a| a.name == "accidental-mark")
            .filter_map(|a| Some(format!("{}{}", if a.attr("placement") == Some("below") { "," } else { "" }, accidental(&a.text())?.cells())))
            .collect();
        let long = o.attr("long") == Some("yes");
        let cells = match o.name.as_str() {
            "trill-mark" | "shake" => "6",
            "turn" => ",4",
            "delayed-turn" => "4",
            "inverted-turn" => ",4L",
            "delayed-inverted-turn" => "4L",
            "mordent" if long => ";6L",
            "mordent" => "\"6L",
            "inverted-mordent" if long => ";6",
            "inverted-mordent" => "\"6",
            "tremolo" => {
                let strokes = o.text().trim().parse().unwrap_or(3);
                match o.attr("type") {
                    Some("stop" | "unmeasured") => {}
                    kind => event.tremolo = Some(Tremolo { alternating: kind == Some("start"), strokes }),
                }
                continue;
            }
            "accidental-mark" | "wavy-line" => continue,
            other => {
                left_out.insert(other.to_string());
                continue;
            }
        };
        event.ornaments.push(format!("{changes}{cells}"));
    }
}

fn metronome_cells(e: &Element) -> String {
    let mut out = String::new();
    for c in e.element_children() {
        match c.name.as_str() {
            "beat-unit" => {
                if !out.is_empty() {
                    out.push('7');
                }
                out.push(match power(&c.text()) {
                    Some(0) => 'Y',
                    Some(1) => 'N',
                    Some(3) => 'D',
                    Some(4) => 'Y',
                    _ => '?',
                });
            }
            "beat-unit-dot" => out.push('\''),
            "per-minute" => {
                let digits: String = c.text().chars().map(|d| if d.is_ascii_digit() { upper(d.to_digit(10).unwrap_or(0)) } else if matches!(d, '-' | '\u{2013}') { "-".into() } else { String::new() }).collect();
                let about = if c.text().to_lowercase().contains("c") { "CA4 " } else { "" };
                out = format!("{about}{out}7#{digits}");
            }
            _ => {}
        }
    }
    out
}

/// A chord symbol without contractions (Par. 23.1).
fn harmony(e: &Element) -> String {
    let named = |root: &Element, step: &str, alter: &str| {
        let sign = match number(root, alter).unwrap_or(0) {
            1 => "%",
            -1 => "<",
            2 => "%%",
            -2 => "<<",
            _ => "",
        };
        format!(",{}{sign}", text(root, &[step]).to_uppercase())
    };
    let kind = e.element("kind");
    let name = kind.map(|k| k.text().trim().to_string()).unwrap_or_default();
    if name == "none" {
        return ",,NC".to_string();
    }
    let mut out = e.element("root").map(|r| named(r, "root-step", "root-alter")).unwrap_or_default();
    let printed = |t: &str| {
        let mut cells = String::new();
        let mut number = false;
        for c in t.chars() {
            if c.is_ascii_digit() {
                if !number {
                    cells.push('#');
                }
                cells.push_str(&upper(c.to_digit(10).unwrap_or(0)));
            } else {
                cells.push_str(&match c {
                    '#' | '\u{266f}' => "%".to_string(),
                    '\u{266d}' => "<".to_string(),
                    '\u{b0}' | '\u{25cb}' => "4".to_string(),
                    '\u{f8}' | '\u{d8}' => "4'".to_string(),
                    '\u{394}' | '\u{25b3}' => "0".to_string(),
                    '(' | ')' => "7".to_string(),
                    '+' | '-' | '/' => c.to_string(),
                    c if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
                    _ => String::new(),
                });
            }
            number = c.is_ascii_digit();
        }
        cells
    };
    out.push_str(&match kind.and_then(|k| k.attr("text")) {
        Some(t) => printed(t),
        None => match name.as_str() {
            "minor" => "M",
            "augmented" => "+",
            "diminished" => "4",
            "dominant" => "#G",
            "major-seventh" => "MAJ#G",
            "minor-seventh" => "M#G",
            "diminished-seventh" => "4#G",
            "augmented-seventh" => "+#G",
            "half-diminished" => "4'#G",
            "major-minor" => "MMAJ#G",
            "major-sixth" => "#F",
            "minor-sixth" => "M#F",
            "dominant-ninth" => "#I",
            "major-ninth" => "MAJ#I",
            "minor-ninth" => "M#I",
            "dominant-11th" => "#AA",
            "dominant-13th" => "#AC",
            "suspended-second" => "SUS#B",
            "suspended-fourth" => "SUS",
            "power" => "#E",
            _ => "",
        }
        .to_string(),
    });
    for d in e.elements("degree") {
        let sign = match number(d, "degree-alter").unwrap_or(0) {
            1 => "%",
            -1 => "<",
            _ => "",
        };
        let what = match text(d, &["degree-type"]).as_str() {
            "add" if sign.is_empty() => "ADD",
            "subtract" => "OMIT",
            _ => "",
        };
        out.push_str(&format!("{what}{sign}#{}", upper(number(d, "degree-value").unwrap_or(0).max(0) as u32)));
    }
    if let Some(b) = e.element("bass") {
        out.push('/');
        out.push_str(&named(b, "bass-step", "bass-alter"));
    }
    out
}

/// Slurs over the notes of one syllable (Par. 35.2): braille has them whether print does or not. A slur of the file that
/// covers just these notes is the same one.
fn syllables(events: &mut [Event]) {
    let mut id = SYLLABLE;
    let mut i = 0;
    while i < events.len() {
        if events[i].lyrics.is_empty() {
            i += 1;
            continue;
        }
        let mut end = i;
        let mut j = i + 1;
        while j < events.len() && events[j].is_note() && events[j].lyrics.is_empty() {
            // A tied note is the same note.
            if !events[j].heads.iter().all(|h| h.tied) {
                end = j;
            }
            j += 1;
        }
        if end > i {
            let same: Vec<u32> = events[i].slurs.iter().copied().filter(|s| events[end].slurred.contains(s)).collect();
            events[i].slurs.retain(|s| !same.contains(s));
            events[end].slurred.retain(|s| !same.contains(s));
            events[i].slurs.push(id);
            events[end].slurred.push(id);
            id += 1;
        }
        i = j;
    }
}

/// The numbers of an ending as braille has them ("1, 3" is `#1#3`, "1-3" is `#1-3`).
pub fn ending(text: &str) -> String {
    let mut out = String::new();
    for part in text.split([',', ' ']).filter(|p| !p.trim().is_empty()) {
        let numbers: Vec<String> = part.split('-').filter_map(|n| n.trim().trim_end_matches('.').parse().ok()).map(lower).collect();
        if !numbers.is_empty() {
            out.push('#');
            out.push_str(&numbers.join("-"));
        }
    }
    out
}
