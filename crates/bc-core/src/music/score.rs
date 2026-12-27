//! A printed score as the braille music engine takes it (plan line D20; spec D20): parts, their measures, and on each
//! staff the voices with their notes. `musicxml` reads one from a file.

use std::collections::BTreeMap;

/// The length of a quarter note. 256th notes, their dots, and tuplets of 3, 5, 7, 9 and 11 come out whole.
pub const QUARTER: i64 = 887_040;

/// A note's written value: 0 whole, 1 half, 2 quarter, 3 eighth ... 8 a 256th; -1 a breve; and its dots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Value {
    pub power: i8,
    pub dots: u8,
}

impl Value {
    pub fn new(power: i8, dots: u8) -> Value {
        Value { power, dots }
    }

    pub fn ticks(self) -> i64 {
        let whole = if self.power < 0 { QUARTER * 4 << -self.power } else { QUARTER * 4 >> self.power };
        (0..=self.dots).map(|d| whole >> d).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accidental {
    Sharp,
    DoubleSharp,
    Flat,
    DoubleFlat,
    Natural,
    QuarterSharp,
    QuarterFlat,
    ThreeQuarterSharp,
    ThreeQuarterFlat,
}

impl Accidental {
    pub fn cells(self) -> &'static str {
        match self {
            Accidental::Sharp => "%",
            Accidental::DoubleSharp => "%%",
            Accidental::Flat => "<",
            Accidental::DoubleFlat => "<<",
            Accidental::Natural => "*",
            Accidental::QuarterSharp => "@%",
            Accidental::QuarterFlat => "@<",
            Accidental::ThreeQuarterSharp => "_%",
            Accidental::ThreeQuarterFlat => "_<",
        }
    }

    /// The accidental that gives a note this many half steps from its plain letter.
    pub fn of_alter(alter: i32) -> Accidental {
        match alter {
            2 => Accidental::DoubleSharp,
            1 => Accidental::Sharp,
            -1 => Accidental::Flat,
            -2 => Accidental::DoubleFlat,
            _ => Accidental::Natural,
        }
    }
}

/// An accidental as print shows it, and whether it stands in parentheses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Printed {
    pub sign: Accidental,
    pub parentheses: bool,
}

/// One note of a chord.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    /// 7 for each octave and one for each letter from C: middle C is 28.
    pub step: i32,
    pub accidental: Option<Printed>,
    /// Half steps from the plain letter, where the file says so; accidentals the braille needs beside print's come from it.
    pub alter: Option<i32>,
    /// Tied to the next note, tied from the one before, or left to ring.
    pub tie: bool,
    pub tied: bool,
    pub rings: bool,
    /// Finger signs, an open string or a natural harmonic, as braille cells.
    pub fingers: String,
    /// The braille prefix of a head that is not the usual one.
    pub shape: Option<&'static str>,
}

/// Signs that say how a note is played, in the order braille writes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nuance {
    ArpeggioBothUp,
    ArpeggioBothDown,
    ArpeggioUp,
    ArpeggioDown,
    Staccato,
    Staccatissimo,
    MezzoStaccato,
    Accent,
    ExpressiveAccent,
    ReversedAccent,
    Martellato,
    Tenuto,
    Swell,
}

impl Nuance {
    pub fn cells(self) -> &'static str {
        match self {
            Nuance::ArpeggioBothUp => "\">K",
            Nuance::ArpeggioBothDown => "\">KK",
            Nuance::ArpeggioUp => ">K",
            Nuance::ArpeggioDown => ">KK",
            Nuance::Staccato => "8",
            Nuance::Staccatissimo => ",8",
            Nuance::MezzoStaccato => "\"8",
            Nuance::Accent => ".8",
            Nuance::ExpressiveAccent => "^8",
            Nuance::ReversedAccent => "@8",
            Nuance::Martellato => ";8",
            Nuance::Tenuto => "_8",
            Nuance::Swell => "*'",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuplet {
    /// So many notes in the time of so many.
    pub actual: u32,
    pub normal: u32,
    /// Where the file marks the group's ends.
    pub start: bool,
    pub stop: bool,
}

/// A word sign before a note, as braille cells without the sign itself: a dynamic, a word, a hairpin's start.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub cells: String,
    /// Tempo words 0, manner 1, a dynamic 2, a hairpin 3: the more general stands first.
    pub rank: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tremolo {
    /// Two notes alternating, this being the first; else one repeated.
    pub alternating: bool,
    /// 1 for eighths, 2 for 16ths ...
    pub strokes: u8,
}

/// The words sung to a note in one verse.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyric {
    pub verse: String,
    pub text: String,
    /// The word goes on after this syllable.
    pub goes_on: bool,
    /// The number of syllables on the note, when more than one.
    pub syllables: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    /// The rest of a whole measure.
    pub measure: bool,
    /// Not in print: put in so that the voice fills its time.
    pub added: bool,
}

/// A note, chord or rest of one voice, with everything that belongs to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    /// Its measure's place in the part.
    pub measure: usize,
    /// Where it begins in the measure, and how long it sounds (0 for a small note).
    pub at: i64,
    pub len: i64,
    pub value: Value,
    pub rest: Option<Rest>,
    /// The notes from the lowest to the highest.
    pub heads: Vec<Head>,
    /// A small note, and whether it has a stroke.
    pub grace: Option<bool>,
    pub tuplet: Option<Tuplet>,
    /// The slurs that begin and end here, by a number of their own.
    pub slurs: Vec<u32>,
    pub slurred: Vec<u32>,
    pub nuances: Vec<Nuance>,
    /// Trills, turns and mordents as braille cells, their accidentals included.
    pub ornaments: Vec<String>,
    pub bow: Option<&'static str>,
    pub string: Option<u8>,
    pub artificial_harmonic: bool,
    pub tremolo: Option<Tremolo>,
    pub fermata: Option<&'static str>,
    /// A breath mark or caesura after the note.
    pub breath: Option<&'static str>,
    /// A slide to the next note; a curve into or out of the note.
    pub slides: bool,
    pub into: Option<&'static str>,
    pub out_of: Option<&'static str>,
    pub pedal_down: Option<&'static str>,
    pub pedal_up: bool,
    pub words: Vec<Word>,
    /// Ends of hairpins and of lines after words.
    pub ends: Vec<&'static str>,
    pub lyrics: Vec<Lyric>,
    /// The figures of a figured bass under it, as braille cells. A last K sets an accidental off from what follows.
    pub figures: String,
}

impl Event {
    pub fn is_note(&self) -> bool {
        self.rest.is_none()
    }

    pub fn end(&self) -> i64 {
        self.at + self.len
    }
}

/// A chord symbol, as braille cells, at its place in the measure.
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub at: i64,
    pub cells: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Time {
    /// The upper numbers ("2+3+2" has three) and the lower one.
    pub beats: Vec<u32>,
    pub unit: u32,
    /// Shown as C or as a cut C.
    pub common: Option<bool>,
}

impl Time {
    pub fn len(&self) -> i64 {
        self.beats.iter().map(|&b| i64::from(b)).sum::<i64>() * QUARTER * 4 / i64::from(self.unit.max(1))
    }

    /// The beat: a quarter in x/4, a half in x/2, a dotted quarter in 3/8, 6/8, 9/8 and 12/8; None in additive and /16
    /// metres.
    pub fn beat(&self) -> Option<i64> {
        let [n] = self.beats[..] else { return None };
        match self.unit {
            1 => Some(QUARTER * 4),
            2 => Some(QUARTER * 2),
            4 => Some(QUARTER),
            8 if n % 3 == 0 => Some(QUARTER * 3 / 2),
            8 if n % 2 == 0 => Some(QUARTER),
            _ => None,
        }
    }

    pub fn cells(&self) -> String {
        match self.common {
            Some(false) => return ".C".to_string(),
            Some(true) => return "_C".to_string(),
            None => {}
        }
        let upper: Vec<String> = self.beats.iter().map(|&b| super::encode::upper(b)).collect();
        format!("#{}{}", upper.join("+"), super::encode::lower(self.unit))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key {
    /// Sharps above 0, flats below.
    pub fifths: i32,
    /// The naturals print shows first, as the fifths of the key they take away.
    pub cancel: i32,
}

impl Key {
    pub fn cells(&self) -> String {
        let signs = |n: u32, sign: &str| match n {
            0 => String::new(),
            1..=3 => sign.repeat(n as usize),
            n => format!("#{}{sign}", super::encode::upper(n)),
        };
        signs(self.cancel.unsigned_abs(), "*") + &signs(self.fifths.unsigned_abs(), if self.fifths < 0 { "<" } else { "%" })
    }

    /// Half steps this key gives the letter (0 is C).
    pub fn alter(&self, letter: i32) -> i32 {
        // The order in which sharps come: F C G D A E B.
        let order = [3, 0, 4, 1, 5, 2, 6];
        let place = order.iter().position(|&l| l == letter.rem_euclid(7)).unwrap_or(0) as i32;
        if self.fifths > 0 {
            i32::from(place < self.fifths)
        } else {
            -i32::from(6 - place < -self.fifths)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bar {
    #[default]
    Plain,
    /// A light double bar, and the final one.
    Double,
    Final,
    Repeat,
}

/// What a part has at a measure beside its notes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measure {
    /// Its printed number; empty for one that is not counted.
    pub number: String,
    pub len: i64,
    /// Not as long as its time signature says: a pickup, or a measure cut in two by a repeat.
    pub short: bool,
    pub key: Option<Key>,
    pub time: Option<Time>,
    /// A repeat begins here; the endings that begin here, as print has them ("1, 3").
    pub repeat: bool,
    pub ending: String,
    pub bar: Bar,
    pub bar_fermata: bool,
    pub segno: bool,
    pub coda: bool,
    /// "D.C.", "Fine", "To Coda": words after the bar.
    pub jumps: Vec<String>,
    pub rehearsal: String,
    /// Words that head a section: a new tempo, and its metronome mark as braille cells.
    pub tempo: String,
    pub metronome: String,
    /// The print page that begins here, where the file says so.
    pub page: Option<u32>,
    pub symbols: Vec<Symbol>,
}

/// One staff's voices, by their numbers in the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Staff {
    pub voices: BTreeMap<u32, Vec<Event>>,
    /// Its first clef is a low one: chords are read upwards.
    pub low: bool,
}

impl Staff {
    /// Whether it is a figured bass.
    pub fn figured(&self) -> bool {
        self.voices.values().flatten().any(|e| !e.figures.is_empty())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Instrument,
    Keyboard,
    Voice,
    Percussion,
    /// Strings whose string numbers stand nearer the note (guitar and its like).
    Plucked,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub short_name: String,
    pub kind: Kind,
    pub staves: Vec<Staff>,
    pub measures: Vec<Measure>,
    /// Octaves its first clef moves the written notes away from their sound (-1 for the guitar's).
    pub octaves: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Score {
    pub title: String,
    pub subtitle: String,
    pub composer: String,
    pub lyricist: String,
    pub rights: String,
    pub parts: Vec<Part>,
    /// What could not be brought in.
    pub notices: Vec<String>,
}
