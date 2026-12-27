//! Test cases for the encoder, one line of music each, in a notation of our own (spec D20 section 29):
//! `C#4q.` a note with its accidental as print has it, octave, value (w h q e s t x z) and dots; `C5/A4/F4q` a chord;
//! `Rq` a rest; `|` a bar line; ` //` a new braille line, `-//` one inside a measure. After a note: `~` a tie, `(` and
//! `)` a slur, `:1` a finger, `!ferm` and its like. Before it, in braces, nuances and ornaments. `T3( ... )T` a tuplet,
//! `[p]` a word, `=7` the passage before once more, text in backquotes stands in the braille as it is.

use std::collections::{BTreeMap, BTreeSet};

use super::encode::{self, Style};
use super::score::*;

const DERIVED: &str = include_str!("cases.txt");

struct Case {
    name: String,
    about: String,
    notes: String,
    braille: Vec<String>,
}

fn cases(text: &str) -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    let mut part = 0;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("**T") {
            let (n, about) = rest.split_once("**").unwrap_or((rest, ""));
            out.push(Case { name: format!("T{n}"), about: about.to_string(), notes: String::new(), braille: Vec::new() });
            part = 0;
        }
        let Some(case) = out.last_mut() else { continue };
        if let Some(n) = line.strip_prefix("notes:") {
            case.notes = n.trim().to_string();
            part = 1;
        } else if line.starts_with("braille:") {
            part = 2;
        } else if line.starts_with("```") {
            part = 0;
        } else if part == 1 {
            case.notes.push(' ');
            case.notes.push_str(line.trim());
        } else if let (2, Some(b)) = (part, line.strip_prefix("  |")) {
            case.braille.push(b.to_string());
        }
    }
    out.retain(|c| !c.notes.is_empty());
    out
}

#[derive(Default)]
struct Read {
    voices: BTreeMap<u32, Vec<Event>>,
    measures: Vec<Measure>,
    before: Vec<String>,
    after: Vec<String>,
    /// Line ends: (measure, place in it); a place of 0 is the bar line before the measure.
    breaks: Vec<(usize, i64)>,
    hand: String,
}

fn read(case: &Case) -> Read {
    let mut r = Read::default();
    let mut tokens: Vec<String> = Vec::new();
    let mut rest = case.notes.as_str();
    while !rest.is_empty() {
        rest = rest.trim_start();
        if let Some(t) = rest.strip_prefix('`') {
            let end = t.find('`').unwrap();
            tokens.push(format!("`{}", &t[..end]));
            rest = &t[end + 1..];
        } else {
            let end = rest.find([' ', '`']).unwrap_or(rest.len());
            tokens.push(rest[..end].to_string());
            rest = &rest[end..];
        }
    }
    tokens.retain(|t| !t.is_empty());
    let time = |text: &str| -> Option<Time> {
        let at = text.find('/')?;
        let from = text[..at].rfind(|c: char| !c.is_ascii_digit() && c != '+').map_or(0, |p| p + 1);
        let unit: String = text[at + 1..].chars().take_while(char::is_ascii_digit).collect();
        let beats: Vec<u32> = text[from..at].split('+').filter_map(|n| n.parse().ok()).collect();
        Some(Time { beats, unit: unit.parse().ok()?, common: None })
    };
    let mut now = case.about.match_indices('/').find_map(|(i, _)| time(&case.about[case.about[..i].rfind(' ').map_or(0, |p| p + 1)..]));
    r.measures.push(Measure { time: now.clone(), ..Measure::default() });
    r.before.push(String::new());
    r.after.push(String::new());
    let (mut voice, mut at) = (1, 0);
    let mut tuplet: Option<(u32, bool)> = None;
    let mut slur = 0;
    let mut open: Vec<u32> = Vec::new();
    let mut tied: Vec<i32> = Vec::new();
    let mut pending: Vec<Word> = Vec::new();
    let mut since = 0;
    let close = |r: &mut Read, now: &Option<Time>, next: bool| {
        let m = r.measures.len() - 1;
        let sum = r.voices.values().flatten().filter(|e| e.measure == m).map(Event::end).max().unwrap_or(0);
        let full = now.as_ref().map_or(sum, Time::len);
        r.measures[m].len = if sum == 0 { full } else { sum };
        r.measures[m].short = m == 0 && sum < full;
        if r.after[m].starts_with('<') {
            r.measures[m].bar = Bar::Final;
        }
        if next {
            r.measures.push(Measure::default());
            r.before.push(String::new());
            r.after.push(String::new());
        }
    };
    for (n, t) in tokens.iter().enumerate() {
        let m = r.measures.len() - 1;
        match t.as_str() {
            "|" | "//" => {
                if t == "//" {
                    r.breaks.push((m + 1, 0));
                }
                close(&mut r, &now, true);
                (voice, at, since) = (1, 0, 0);
            }
            "-//" => r.breaks.push((m, at)),
            "<>" | "\"1" => {
                voice += 1;
                at = 0;
            }
            ")T" => tuplet = None,
            "=7" => {
                // The passage since the last one, or the measure before.
                let list = r.voices.entry(voice).or_default();
                let (from, whole) = if at == 0 { (m - 1, true) } else { (m, false) };
                let mut copy: Vec<Event> = list.iter().filter(|e| e.measure == from && (whole || e.at >= since)).cloned().collect();
                let len = copy.last().map_or(0, Event::end) - copy[0].at;
                // A tie out of the passage is not repeated.
                copy.last_mut().unwrap().heads.iter_mut().for_each(|h| h.tie = false);
                let shift = if whole { 0 } else { at - copy[0].at };
                for mut e in copy {
                    e.measure = m;
                    e.at += shift;
                    e.words = std::mem::take(&mut pending);
                    list.push(e);
                }
                since = at;
                at += len;
            }
            t if t.starts_with('=') => {
                r.before[m] = t[1..].to_string();
                close(&mut r, &now, true);
                (voice, at, since) = (1, 0, 0);
            }
            t if t.starts_with('T') && t.ends_with('(') => tuplet = Some((t[1..t.len() - 1].parse().unwrap(), true)),
            t if t.starts_with('[') => {
                let mut word = t.to_string();
                for more in &tokens[n + 1..] {
                    if word.ends_with(']') {
                        break;
                    }
                    word = format!("{word} {more}");
                }
                let word = word.trim_matches(['[', ']']);
                match word {
                    "/<" => r.voices.get_mut(&voice).unwrap().last_mut().unwrap().ends.push(">3"),
                    "/>" => r.voices.get_mut(&voice).unwrap().last_mut().unwrap().ends.push(">4"),
                    w => pending.push(Word { cells: match w {
                        "<" => "C".to_string(),
                        ">" => "D".to_string(),
                        w => encode::expression(w),
                    }, rank: if matches!(w, "<" | ">") { 3 } else { 2 } }),
                }
            }
            t if t.starts_with('`') => {
                let text = &t[1..];
                let ends = text.starts_with("<K") || text.starts_with("<2") || text.starts_with('>') && text.len() > 3;
                if text == ".>" || text == "_>" || text.starts_with('>') && text.len() == 3 {
                    r.hand = text.to_string();
                } else if ends {
                    r.after[m] += text;
                } else {
                    r.before[m] += text;
                    r.measures[m].ending = "1".to_string();
                    if let Some(p) = text.trim().strip_prefix('#').and_then(|x| x.find(|c: char| c.is_ascii_digit()).map(|p| (x[..p].to_string(), x[p..].to_string()))) {
                        let beats = p.0.bytes().fold(0, |n, b| n * 10 + u32::from(b - b'A' + 1) % 10);
                        now = p.1.parse().ok().map(|unit| Time { beats: vec![beats], unit, common: None });
                        r.measures[m].time = now.clone();
                    }
                    if text.contains('M') {
                        close(&mut r, &now, true);
                        r.measures.last_mut().unwrap().ending = "1".to_string();
                    }
                }
            }
            t => {
                let mut e = Event { measure: m, at, words: std::mem::take(&mut pending), ..Event::default() };
                let mut text = t;
                while let Some(p) = text.strip_prefix('{') {
                    let end = p.find('}').unwrap();
                    match &p[..end] {
                        "stacc" => e.nuances.push(Nuance::Staccato),
                        "staccmo" => e.nuances.push(Nuance::Staccatissimo),
                        "mezzo" => e.nuances.push(Nuance::MezzoStaccato),
                        "ten" => e.nuances.push(Nuance::Tenuto),
                        "acc" => e.nuances.push(Nuance::Accent),
                        "marc" => e.nuances.push(Nuance::Martellato),
                        "arp" => e.nuances.push(Nuance::ArpeggioUp),
                        "swell" => e.nuances.push(Nuance::Swell),
                        "tr" => e.ornaments.push("6".into()),
                        "trb" => e.ornaments.push("<6".into()),
                        "turn" => e.ornaments.push("4".into()),
                        "iturn" => e.ornaments.push("4L".into()),
                        "turn^" => e.ornaments.push(",4".into()),
                        "iturn^" => e.ornaments.push(",4L".into()),
                        "um" => e.ornaments.push("\"6".into()),
                        "lm" => e.ornaments.push("\"6L".into()),
                        "um+" => e.ornaments.push(";6".into()),
                        "lm+" => e.ornaments.push(";6L".into()),
                        "app" => e.grace = Some(true),
                        "lapp" => e.grace = Some(false),
                        "down" => e.bow = Some("<B"),
                        "up" => e.bow = Some("<'"),
                        // The encoder finds these itself.
                        "big" | "small" | "," | ",'" => {}
                        other => panic!("{other}"),
                    }
                    text = &p[end + 1..];
                }
                // The notes, then the value.
                let mut chars = text.chars().peekable();
                loop {
                    let c = chars.next().unwrap();
                    if c == 'R' {
                        e.rest = Some(Rest { measure: false, added: false });
                        break;
                    }
                    let letter = "CDEFGAB".find(c).unwrap_or_else(|| panic!("{} {t}", case.name)) as i32;
                    let mut h = Head::default();
                    let mut sign = None;
                    while let Some(&s) = chars.peek().filter(|c| "#bnxd".contains(**c)) {
                        sign = Some(match s {
                            '#' => Accidental::Sharp,
                            'b' => Accidental::Flat,
                            'n' => Accidental::Natural,
                            'x' => Accidental::DoubleSharp,
                            _ => Accidental::DoubleFlat,
                        });
                        chars.next();
                    }
                    h.accidental = sign.map(|sign| Printed { sign, parentheses: false });
                    let octave = chars.next().unwrap().to_digit(10).unwrap() as i32;
                    h.step = octave * 7 + letter;
                    h.tied = tied.contains(&h.step);
                    if chars.peek() == Some(&':') {
                        chars.next();
                        let finger = chars.next().unwrap().to_digit(10).unwrap() as usize;
                        h.fingers = ["", "A", "B", "L", "1", "K"][finger].to_string();
                    }
                    if chars.peek() == Some(&'~') {
                        chars.next();
                        h.tie = true;
                    }
                    e.heads.push(h);
                    if chars.peek() != Some(&'/') {
                        break;
                    }
                    chars.next();
                }
                let value = chars.next().unwrap();
                let mut v = Value::new("whqestxz".find(value).unwrap() as i8, 0);
                while chars.peek() == Some(&'.') {
                    chars.next();
                    v.dots += 1;
                }
                e.value = v;
                e.len = v.ticks();
                if let Some((actual, start)) = tuplet {
                    let normal = if actual == 3 { 2 } else { actual.next_power_of_two() / 2 };
                    e.tuplet = Some(Tuplet { actual, normal, start, stop: false });
                    e.len = e.len * i64::from(normal) / i64::from(actual);
                    tuplet = Some((actual, false));
                }
                if e.grace.is_some() {
                    e.len = 0;
                }
                let tail: String = chars.collect();
                for (i, c) in tail.char_indices() {
                    match c {
                        '(' => {
                            slur += 1;
                            open.push(slur);
                            e.slurs.push(slur);
                        }
                        ')' => e.slurred.extend(open.pop()),
                        '~' => e.heads.iter_mut().for_each(|h| h.tie = true),
                        '!' => match tail[i + 1..].split('!').next().unwrap() {
                            "ferm" => e.fermata = Some("<L"),
                            "breath" => e.breath = Some(">1"),
                            "caesura" => e.breath = Some(",/"),
                            "gliss" => e.slides = true,
                            s if s.starts_with("trem") => e.tremolo = Some(Tremolo { alternating: false, strokes: (s[4..].parse::<u32>().unwrap().ilog2() - 2) as u8 }),
                            s if s.starts_with("alt") => e.tremolo = Some(Tremolo { alternating: true, strokes: (s[3..].parse::<u32>().unwrap().ilog2() - 2) as u8 }),
                            other => panic!("{other}"),
                        },
                        _ => {}
                    }
                }
                if e.is_note() {
                    tied = e.heads.iter().filter(|h| h.tie).map(|h| h.step).collect();
                }
                e.heads.sort_by_key(|h| h.step);
                at += e.len;
                r.voices.entry(voice).or_default().push(e);
            }
        }
    }
    close(&mut r, &now, false);
    r
}

fn write(case: &Case, r: &Read) -> Vec<String> {
    let up = r.hand == "_>" || case.about.contains("bass") || case.about.contains("left hand");
    let keyboard = matches!(r.hand.as_str(), ".>" | "_>");
    let style = Style { up, each_measure: keyboard, doubled_slurs: case.about.contains("doubled slurs") || case.name == "T33", repeats: true, ..Style::default() };
    let staff = Staff { voices: r.voices.clone(), low: up };
    let cells = encode::staff(&staff, &r.measures, &style, &BTreeSet::new(), &BTreeSet::new());
    let start = case.about.split("line starts with `").nth(1).and_then(|s| s.split('`').next()).map(|s| format!("{s} ")).unwrap_or_default();
    let mut lines = vec![start];
    let mut first = true;
    let mut fresh = true;
    for (m, c) in cells.iter().enumerate() {
        if r.breaks.contains(&(m, 0)) {
            lines.push("  ".to_string());
            (first, fresh) = (true, true);
        }
        let line = lines.last_mut().unwrap();
        if !fresh {
            line.push(' ');
        }
        line.push_str(&r.before[m]);
        let empty = !r.voices.values().flatten().any(|e| e.measure == m);
        let atoms: Vec<_> = if empty && !r.before[m].is_empty() { Vec::new() } else { c.repeat.clone().map_or(c.atoms.clone(), |a| vec![a]) };
        let cut = r.breaks.iter().find(|b| b.0 == m && b.1 > 0).map(|b| atoms.iter().position(|a| a.at >= b.1).unwrap_or(atoms.len()));
        let text = encode::join(&atoms[..cut.unwrap_or(atoms.len())], first, false);
        if m == 0 {
            line.push_str(&r.hand);
            if !r.hand.is_empty() && text.starts_with(encode::low_dots) {
                line.push('\'');
            }
        }
        line.push_str(&text);
        if let Some(cut) = cut {
            line.push('"');
            lines.push(format!("  {}", encode::join(&atoms[cut..], true, false)));
        }
        lines.last_mut().unwrap().push_str(&r.after[m]);
        (first, fresh) = (false, false);
    }
    lines.iter().map(|l| l.trim_end().to_string()).collect()
}

/// The cases whose braille differs, and how many there are. Those of `skip` use signs a score does not say.
fn differing(text: &str, skip: &[&str]) -> (Vec<String>, usize) {
    let list = cases(text);
    let mut wrong = Vec::new();
    for case in list.iter().filter(|c| !skip.contains(&c.name.as_str())) {
        let got = write(case, &read(case));
        let trimmed: Vec<String> = case.braille.iter().map(|l| l.trim_end().to_string()).collect();
        if got.iter().map(|l| l.trim_start()).ne(trimmed.iter().map(|l| l.trim_start())) {
            wrong.push(format!("{}{}\n  notes {}\n  is    {got:?}\n  want  {trimmed:?}", case.name, case.about, case.notes));
        }
    }
    (wrong, list.len())
}

#[test]
fn notes_are_written_as_the_music_braille_code_says() {
    let (wrong, count) = differing(DERIVED, &[]);
    assert!(wrong.is_empty() && count >= 20, "{count} cases\n{}", wrong.join("\n"));
}

/// The same over the examples of the code itself, which are not part of the project: BC_MUSIC_CASES names their file.
/// Left out are those with signs this notation has no way to say (a bar line within a measure, a stem sign, a comma of
/// irregular beaming).
#[test]
#[ignore]
fn the_examples_of_the_code() {
    let path = std::env::var("BC_MUSIC_CASES").expect("BC_MUSIC_CASES");
    let (wrong, count) = differing(&std::fs::read_to_string(path).unwrap(), &["T3", "T7", "T19", "T36", "T47", "T48", "T60", "T65"]);
    assert!(wrong.is_empty() && count >= 90, "{} of {count} differ\n{}", wrong.len(), wrong.join("\n"));
}

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/music").join(name)).unwrap()
}

fn in_ascii(pages: &[Vec<String>]) -> String {
    let cell = |c: char| crate::emboss::NA_CELLS[(c as usize - 0x2800) & 0x3f] as char;
    pages.iter().map(|p| p.iter().map(|l| l.chars().map(cell).collect::<String>() + "\n").collect::<String>() + "-----\n").collect()
}

/// Whole scores in every layout: keyboard music both ways, a song with chord symbols and two verses, a measure that is
/// divided, a score of three instruments and one of four voices with the same words.
#[test]
fn scores_become_braille_pages() {
    for (file, result, score, keyboard) in [
        ("minuet", "minuet", "", ""),
        ("minuet", "minuet-sections", "", "sections"),
        ("elise", "elise", "", ""),
        ("twinklec", "twinklec", "", ""),
        ("dense", "dense", "", ""),
        ("trio", "trio-full", "full", ""),
        ("satb", "satb-full", "full", ""),
    ] {
        let options = super::layout::Options::kept(40, 25, score, keyboard, "");
        let (pages, notices) = super::transcribe(&sample(&format!("{file}.musicxml")), &options).unwrap();
        assert_eq!(in_ascii(&pages), String::from_utf8(sample(&format!("{result}.txt"))).unwrap(), "{result}");
        assert_eq!(notices, Vec::<String>::new());
    }
}

/// Every line fits at any size, and pages hold no more lines than they may.
#[test]
fn pages_keep_their_size() {
    for file in ["minuet", "elise", "twinklec", "dense", "trio", "satb"] {
        for (cells, lines) in [(20, 10), (28, 25), (32, 27), (42, 11)] {
            for score in ["parts", "full"] {
                let options = super::layout::Options::kept(cells, lines, score, "", "");
                let (pages, _) = super::transcribe(&sample(&format!("{file}.musicxml")), &options).unwrap();
                assert!(pages.iter().all(|p| p.len() <= lines && p.iter().all(|l| l.chars().count() <= cells)), "{file} {cells} {lines} {score}");
            }
        }
    }
}

#[test]
fn a_score_is_found_and_read_in_each_of_its_forms() {
    use crate::filekind::{detect, FileKind};
    let plain = sample("elise.musicxml");
    let options = super::layout::Options::default();
    let read = |bytes: &[u8]| super::transcribe(bytes, &options).unwrap().0;
    // Packed, with the container that names the score, under any name.
    let container = b"<container><rootfiles><rootfile full-path=\"music/s.musicxml\"/></rootfiles></container>";
    let packed = crate::docx::deflated_zip(&[("META-INF/container.xml", container), ("music/s.musicxml", &plain)]);
    assert_eq!(read(&packed), read(&plain));
    for (name, bytes) in [("a.xml", &plain), ("a.musicxml", &plain), ("a.mxl", &packed), ("a", &packed)] {
        assert_eq!(detect(name, bytes), FileKind::MusicXml, "{name}");
    }
    // UTF-16, as some programs write it.
    let text = String::from_utf8(plain.clone()).unwrap().replace("UTF-8", "UTF-16");
    let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!((detect("a.xml", &wide), read(&wide)), (FileKind::MusicXml, read(&plain)));
    // Measures that hold parts.
    let part = |body: &str| format!("<score-partwise><part-list><score-part id=\"A\"><part-name/></score-part></part-list><part id=\"A\"><measure number=\"1\">{body}</measure></part></score-partwise>");
    let time = |body: &str| format!("<score-timewise><part-list><score-part id=\"A\"><part-name/></score-part></part-list><measure number=\"1\"><part id=\"A\">{body}</part></measure></score-timewise>");
    let body = "<attributes><divisions>1</divisions><time><beats>1</beats><beat-type>4</beat-type></time></attributes><note><pitch><step>G</step><octave>4</octave></pitch><duration>1</duration><type>quarter</type></note>";
    assert_eq!(read(part(body).as_bytes()), read(time(body).as_bytes()));
    assert!(in_ascii(&read(part(body).as_bytes())).ends_with("#A \"\\<K\n-----\n"));
    // Broken files say so and end nothing.
    assert!(super::transcribe(b"<score-partwise><part-list>", &options).is_err());
    assert!(super::transcribe(b"<score-partwise/>", &options).is_err());
    assert!(super::transcribe(&packed[..packed.len() / 2], &options).is_err());
}

#[test]
fn chord_symbols_stand_under_their_notes() {
    let (pages, _) = super::transcribe(&sample("lead.musicxml"), &Default::default()).unwrap();
    let text = in_ascii(&pages);
    let lines: Vec<&str> = text.lines().collect();
    let first = lines.iter().position(|l| l.starts_with("#A \"")).unwrap();
    assert_eq!(&lines[first..first + 2], ["#A \"??\\\\ [[R  ]]$$ ::\" \"N \\\\]] $$O", "   ,C    ,F,C ,F,C ,G#G,C ,C,F ,C,G#G"]);
}

/// What programs leave out or add in their files: found with scores from Sibelius, Finale and MuseScore.
#[test]
fn scores_as_other_programs_write_them() {
    let part = |name: &str, body: &str| {
        format!("<score-partwise><work><work-title>Song, Op. 1</work-title></work><credit><credit-type>subtitle</credit-type><credit-words>Op. 1</credit-words></credit><part-list><score-part id=\"A\"><part-name>{name}</part-name><score-instrument id=\"I\"><instrument-name>Grand Piano</instrument-name></score-instrument></score-part></part-list><part id=\"A\">{body}</part></score-partwise>")
    };
    let read = |xml: &str| super::musicxml::read(xml.as_bytes()).unwrap();
    let note = |step: &str, octave: u8, rest: &str| format!("<note>{rest}<pitch><step>{step}</step><octave>{octave}</octave></pitch><duration>1</duration>");
    let time = "<attributes><divisions>1</divisions><time><beats>2</beats><beat-type>4</beat-type></time></attributes>";
    let quarter = "<type>quarter</type>";
    // Sibelius gives a chord's voice with its first note only.
    let left = |step, octave| format!("{}<voice>3</voice>{quarter}<staff>2</staff></note>", note(step, octave, ""));
    let chord = |step, octave| format!("{}{quarter}<staff>2</staff></note>", note(step, octave, "<chord/>"));
    let body = format!("<measure number=\"1\">{time}{0}{0}<backup><duration>2</duration></backup>{1}{2}{3}{4}</measure>", format!("{}<voice>1</voice>{quarter}<staff>1</staff></note>", note("G", 4, "")), left("C", 3), chord("E", 3), left("A", 2), chord("C", 3));
    let score = read(&part("MusicXML Part", &body));
    let voices: Vec<Vec<usize>> = score.parts[0].staves.iter().flat_map(|s| s.voices.values()).map(|v| v.iter().map(|e| e.heads.len()).collect()).collect();
    assert_eq!(voices, [[1, 1], [2, 2]]);
    // Finale's name for a part without one; a title that has the work's number in it already.
    assert_eq!((score.parts[0].name.as_str(), score.title.as_str(), score.subtitle.as_str()), ("Grand Piano", "Song, Op. 1", ""));
    // Time without a sign before the first note and after the last one is not in print.
    let one = format!("{}<voice>1</voice>{quarter}</note>", note("G", 4, ""));
    let body = format!("<measure number=\"1\">{time}<forward><duration>1</duration></forward>{one}</measure><measure number=\"2\">{one}<forward><duration>1</duration></forward></measure>");
    let pages = |score: &Score| super::layout::pages(score, &Default::default()).concat().join("\n");
    assert!(pages(&read(&part("Flute", &body))).ends_with("#A \"\\ \\<K") , "{}", pages(&read(&part("Flute", &body))));
    // A circle over a note is an open string for a violin; of what has no braille here, the user is told.
    let circle = format!("<measure number=\"1\">{time}{}<voice>1</voice>{quarter}<notations><technical><open/></technical></notations></note></measure>", note("G", 4, ""));
    assert!(pages(&read(&part("Violin", &circle))).contains("\"\\K"));
    assert_eq!(read(&part("Violin", &circle)).notices, Vec::<String>::new());
    assert!(read(&part("Horn", &circle)).notices[0].ends_with(": open."));
}

/// Figured bass in the horizontal mode (Par. 30.2, Table 26).
#[test]
fn a_figured_bass_has_its_figures_after_the_notes() {
    // A figure as in "#6", "/7" (crossed), "" (none here), "6-" (a line begins), "~" (goes on), "." (ends).
    let figure = |f: &str| {
        let sign = |c| match c {
            '#' => "sharp",
            'b' => "flat",
            'n' => "natural",
            '+' => "plus",
            '/' => "slash",
            _ => "",
        };
        let prefix: String = f.chars().map(sign).filter(|s| !s.is_empty()).map(|s| format!("<prefix>{s}</prefix>")).collect();
        let digits: String = f.chars().filter(char::is_ascii_digit).collect();
        let line = [('-', "start"), ('~', "continue"), ('.', "stop")].iter().find(|l| f.ends_with(l.0)).map(|l| format!("<extend type=\"{}\"/>", l.1)).unwrap_or_default();
        format!("<figure>{prefix}<figure-number>{digits}</figure-number>{line}</figure>")
    };
    // Columns "6,4", each with its length after ";" where it has one, before the note "G3q" and its other elements.
    let bass = |columns: &[&str], note: &str, more: &str| {
        let mut out = String::new();
        for c in columns {
            let (figures, len) = c.split_once(';').unwrap_or((c, ""));
            out += &format!("<figured-bass>{}{}</figured-bass>", figures.split(',').map(figure).collect::<String>(), if len.is_empty() { String::new() } else { format!("<duration>{len}</duration>") });
        }
        let (len, kind) = match &note[2..] {
            "h" => (4, "half"),
            "q" => (2, "quarter"),
            _ => (1, "eighth"),
        };
        let pitch = if note.starts_with('R') { "<rest/>".to_string() } else { format!("<pitch><step>{}</step><octave>{}</octave></pitch>", &note[..1], &note[1..2]) };
        format!("{out}<note>{}{pitch}<duration>{len}</duration><voice>1</voice><type>{kind}</type>{}</note>", if more == "chord" { "<chord/>" } else { "" }, if more == "chord" { "" } else { more })
    };
    let score = |measures: &[String], staves: &str, upper: &str| {
        let body: String = measures.iter().enumerate().map(|(i, m)| {
            let start = if i == 0 { format!("<attributes><divisions>2</divisions><time><beats>2</beats><beat-type>4</beat-type></time>{staves}<clef><sign>F</sign><line>4</line></clef></attributes>") } else { String::new() };
            format!("<measure number=\"{}\">{start}{upper}{m}</measure>", i + 1)
        }).collect();
        format!("<score-partwise><part-list><score-part id=\"A\"><part-name>Cello</part-name></score-part></part-list><part id=\"A\">{body}</part></score-partwise>")
    };
    let braille = |xml: &str, how: &str| {
        let options = super::layout::Options::kept(40, 25, how, "", "");
        let (pages, notices) = super::transcribe(xml.as_bytes(), &options).unwrap();
        assert_eq!(notices, Vec::<String>::new());
        in_ascii(&pages).lines().filter(|l| l.contains(";>") || l.starts_with("  ") && l.len() < 38 && !l.starts_with("     ")).map(|l| l.trim().to_string()).collect::<Vec<_>>().join(" / ")
    };
    let line = |measures: &[String]| braille(&score(measures, "", ""), "");
    let notes = |list: &[(&[&str], &str)]| list.iter().map(|(c, n)| bass(c, n, "")).collect::<String>();
    // The lowest figure first; no octave mark for the note after them; signs before the number, a stroke as dots 5-6.
    assert_eq!(line(&[notes(&[(&["6,4,3"], "G2q"), (&["#6"], "A2q")]), notes(&[(&["/7,b5"], "B2q"), (&["10"], "C3q")])]), "#A ;>^\\#346[#%6 W#<5;7?#10<K");
    // An accidental alone is set off by dots 1-3, but not before a blank; a plus and a stroke stand alone.
    assert_eq!(line(&[notes(&[(&["#"], "G2q"), (&["n"], "A2q")]), notes(&[(&["+"], "G2e"), (&["/"], "A2e"), (&["b"], "G2q")])]), "#A ;>^\\#%K[#* H#+I#/\\#<K<K");
    // Figures that change under one note: dot 3 for those a column lacks, and before figures that begin after the note.
    assert_eq!(line(&[notes(&[(&["7,5,3;2", "6;2"], "G2h")]), notes(&[(&[";2", "6;2"], "A2h")])]), "#A ;>^R#357#''6 S#'#6<K");
    let late = format!("{}<backup><duration>2</duration></backup><figured-bass>{}</figured-bass><forward><duration>2</duration></forward>", bass(&[], "G2h", ""), figure("6"));
    assert_eq!(line(&[late]), "#A ;>^R#'#6<K");
    // Lines of continuation: said by the file note by note, over notes it passes, and under one note.
    assert_eq!(line(&[notes(&[(&["6-,4-"], "G2q"), (&["~,~"], "A2e"), (&[".,."], "B2e")])]), "#A ;>^\\#46I#AAJ#AA<K");
    assert_eq!(line(&[notes(&[(&["6-"], "G2q"), (&[], "A2e"), (&["."], "B2e")])]), "#A ;>^\\#6I#AJ#A<K");
    assert_eq!(line(&[notes(&[(&["6-;4"], "G2q"), (&[], "A2q")])]), "#A ;>^\\#6[#A<K");
    assert_eq!(line(&[notes(&[(&["6."], "G2q"), (&["5"], "A2q")])]), "#A ;>^\\#6#A[#5<K");
    // After the slur; a separator before a sign that looks like a figure; under a rest; dot 3 after the sign.
    let slur = |kind: &str| format!("<notations><slur type=\"{kind}\" number=\"1\"/></notations>");
    let dot = "<notations><articulations><staccato/></articulations></notations>";
    assert_eq!(line(&[bass(&["6"], "G2q", &slur("start")) + &bass(&["6"], "A2q", &slur("stop")), bass(&["5"], "R0q", "") + &bass(&[], "G2q", dot)]), "#A ;>^\\C#6[#6 V#5-8\\<K");
    assert_eq!(line(&[bass(&["6"], "R0q", "") + &bass(&[], "G2q", "")]), "#A ;>'V#6^\\<K");
    let resting = |c: &[&str]| bass(c, "R0h", "").replace("<rest/>", "<rest measure=\"yes\"/>");
    assert_eq!(line(&[resting(&["6"]), resting(&["5"]), bass(&[], "G2h", "")]), "#A ;>'M#6 M#5 ^R<K");
    // Notes above the bass are a voice of their own and not intervals, one of which is the number sign.
    let chord = bass(&["6"], "G2q", "") + &bass(&[], "C3q", "chord") + &bass(&[], "A2q", "");
    assert_eq!(line(std::slice::from_ref(&chord)), "#A ;>^\\#6\"1_?.K^[<K");
    // Figures typed as words under a bass are figures, and its notes have no slurs of syllables; numbers alone are words.
    let typed = |n: &str, texts: &[&str]| bass(&[], n, &texts.iter().enumerate().map(|(i, t)| format!("<lyric number=\"{}\"><text>{t}</text></lyric>", i + 1)).collect::<String>());
    assert_eq!(line(&[typed("G2q", &["6/5"]) + &typed("A2q", &[]), typed("B2q", &["6", "#"]) + &typed("C3q", &["5"])]), "#A ;>^\\#56[ W#%K6?#5<K");
    assert!(!line(&[typed("G2q", &["1"]) + &typed("A2q", &["2"])]).contains(";>"));
    // Words after each other on one note are figures after each other, each under the one it follows.
    let after = |n: &str, texts: &[&str]| bass(&[], n, &format!("<lyric number=\"1\">{}</lyric>", texts.iter().map(|t| format!("<text>{t}</text>")).collect::<Vec<_>>().join("<elision>\u{a0}</elision>")));
    let got = line(&[after("G2q", &["5/4", "3"]) + &after("A2q", &["7/3", "6"]), after("B2q", &["9", "", "8"]) + &after("C3q", &["", "3"])]);
    assert!(got.contains("#45#3'") && got.contains("#37#'6") && got.contains("#9#8") && got.contains("#'#3"), "{got}");
    // In keyboard music its sign stands for the left hand's; in a score it follows the instrument.
    let right = "<note><pitch><step>G</step><octave>4</octave></pitch><duration>4</duration><voice>5</voice><type>half</type><staff>1</staff></note><backup><duration>4</duration></backup>";
    let left = notes(&[(&["6"], "G2q"), (&["5"], "A2q")]).replace("</type>", "</type><staff>2</staff>");
    assert!(braille(&score(&[left], "<staves>2</staves><clef number=\"1\"><sign>G</sign><line>2</line></clef>", right), "").contains(";>^\\#6[#5<K"));
    let one = score(&[notes(&[(&["6"], "G2q"), (&["b"], "A2q")]), notes(&[(&["5"], "G2h")])], "", "");
    let two = one.replace("</score-part>", "</score-part><score-part id=\"B\"><part-name>Flute</part-name></score-part>").replace("</part></score", "</part><part id=\"B\"><measure number=\"1\"/></part></score");
    let full = braille(&two, "full");
    assert!(full.contains(">VC';> ^\\#6[#< ") && full.contains("R#5<K"), "{full}");
    // No line is too long at any size.
    let many: Vec<String> = (0..12).map(|_| notes(&[(&["7-,5,#3", "6,4"], "G2q"), (&["~", "#"], "A3e"), (&["."], "B1e")])).collect();
    for (cells, how) in [(20, "parts"), (28, "parts"), (40, "parts"), (20, "full"), (32, "full")] {
        let xml = score(&many, "", "").replace("</part></score", "</part><part id=\"B\"><measure number=\"1\"/></part></score").replace("</score-part>", "</score-part><score-part id=\"B\"><part-name>Flute</part-name></score-part>");
        let (pages, _) = super::transcribe(xml.as_bytes(), &super::layout::Options::kept(cells, 25, how, "", "")).unwrap();
        assert!(pages.iter().flatten().all(|l| l.chars().count() <= cells), "{cells} {how}\n{}", in_ascii(&pages));
    }
}
