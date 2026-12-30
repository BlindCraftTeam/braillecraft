//! The BrailleCraft translation engine. It translates with BrailleCraft's own table sources (tables/*.bmt, compiled
//! by `compile`, found by code through `TableSet`), or with binary rule tables (.btb) and scan tables (.sct) read
//! from a folder at run time.
//!
//! The text goes through three stages:
//! - the scanner (`scanner.rs`), set up by the scan table: it reads the text (runs of spaces, line ends,
//!   paragraphs), builds words, writes them in small letters with capital signs in front (capital letter, capital
//!   word, capital passage and its end) and passes codes through;
//! - the rule engine (`rules.rs`), set up by the rule table: it finds the matching rule at each place and writes
//!   its output; it expands styles through the style table and switches tables at a language code;
//! - the writer (`writer.rs`): format commands, line ends, the final text.
//!
//! Codes are written in documents as [code]. For print input "[" and "]" are taken as the code marks (0x1C and
//! 0x1F); for braille input they stay braille cells ("]" is the er sign). The output keeps 0x1C and 0x1F.
//!
//! ```no_run
//! use bc_core::engine::{Languages, StyleTable, Translator};
//! let folder = "/path/to/tables";
//! let t = Translator::open(folder, "enuncp.btb", "enudxp.sct")?
//!     .with_styles(StyleTable::from_template(format!("{folder}/enuncp.dxt"))?)
//!     .with_languages(Languages::from_folder(folder)?);
//! assert_eq!(t.translate("The cat sat.")?, ",! cat sat4");
//! # Ok::<(), bc_core::engine::EngineError>(())
//! ```

mod callbacks;
pub(crate) mod chars;
pub mod compile;
mod rules;
mod scan_table;
mod scanner;
mod table;
mod tableset;
mod ueb_signs;
mod writer;

use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::doctext::Shown;

pub use callbacks::{LanguageSource, Languages, LoadedTables, StyleTable};
pub use scan_table::{Font, ScanTable};
pub use table::RuleTable;
pub use tableset::{TableEntry, TableSet};
pub use writer::Chitab;

use chars::EOF;

/// The output mode used when a document or the translated line is translated: every byte as it comes.
pub const OUTPUT_MODE_DOCUMENT: i64 = 3;
/// At most this many tables are open at once through language switches.
const MAX_TABLE_DEPTH: usize = 8;

/// The import scan of a file's bytes with a scan table given as its file's bytes (tables/scan): line ends, spaces,
/// paragraphs and format words read as the table says; each code the scanner gives is written as one byte.
pub fn import_scan(table: &[u8], file: &[u8]) -> Result<Vec<u8>, EngineError> {
    scanner::scan_file(&ScanTable::read(table)?, file)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// A file could not be read: its path and the reason.
    Read(String),
    /// A table file is not in the expected layout.
    BadTable(String),
    /// The text holds a character with no code page 437 form.
    NotEncodable(char),
    /// A table source (.bmt) has a mistake: the line and what is wrong.
    Source(String),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::Read(s) => write!(f, "A translation table could not be read: {s}"),
            EngineError::BadTable(s) => write!(f, "A translation table is damaged or of an unknown kind: {s}"),
            EngineError::NotEncodable(c) => write!(f, "The character {c} (U+{:04X}) cannot be translated.", *c as u32),
            EngineError::Source(s) => write!(f, "A translation table source has a mistake: {s}"),
        }
    }
}

impl std::error::Error for EngineError {}

/// A file in a folder by name, whatever the case of its letters; the name in small letters when none is there.
pub(crate) fn find_file(folder: &Path, name: &str) -> PathBuf {
    let wanted = name.to_lowercase();
    if let Ok(dir) = std::fs::read_dir(folder) {
        for entry in dir.flatten() {
            if let Some(f) = entry.file_name().to_str() {
                if f.to_lowercase() == wanted {
                    return folder.join(f);
                }
            }
        }
    }
    folder.join(wanted)
}

pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>, EngineError> {
    std::fs::read(path).map_err(|e| EngineError::Read(format!("{}: {e}", path.display())))
}

/// The code that puts a document's initial codes in force: the begin code of its "initial" style.
pub const INITIAL: &str = "\u{1c}es~initial\u{1f}";

/// Where a translation stands between two pieces of a text: the tables in use and the engine's states.
#[derive(Clone)]
pub struct Standing {
    /// The tables in use, one per language name (spec 07 section A9b): the document's own first; the stack of at most 8
    /// places in that list, the count going on past 8.
    tables: Vec<(String, Rc<RuleTable>, ScanTable)>,
    depth: usize,
    places: [usize; MAX_TABLE_DEPTH],
    current: usize,
    states: Option<rules::States>,
}

/// The scan table with this name (data/scan-tables.txt), whatever the case of its letters.
pub fn named_scan_table(name: &str) -> Option<ScanTable> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static TABLES: OnceLock<HashMap<String, ScanTable>> = OnceLock::new();
    TABLES
        .get_or_init(|| compile::scan_tables(include_str!("../../data/scan-tables.txt")).unwrap_or_default())
        .get(&name.trim().to_lowercase())
        .cloned()
}

/// A rule table and its scan table, ready to translate.
pub struct Translator {
    rules: Rc<RuleTable>,
    scan: ScanTable,
    chitab: Chitab,
    styles: Option<StyleTable>,
    languages: Option<Languages>,
    /// The writer's output mode; -1 uses the rule table's own.
    pub output_mode: i64,
    /// Bit 0: write real line ends instead of spaces.
    pub line_flags: i64,
    /// Whether "[" and "]" in the text are code marks; None decides from the rule table (print input: yes).
    pub bracket_codes: Option<bool>,
}

impl Translator {
    /// Opens the rule table and scan table named, from `folder` (names match whatever the case). The character
    /// table chitab.txt is read from the same folder when it is there.
    pub fn open(folder: impl AsRef<Path>, rule_table: &str, scan_table: &str) -> Result<Translator, EngineError> {
        let folder = folder.as_ref();
        let rules = RuleTable::read(&read_file(&find_file(folder, rule_table))?)?;
        let scan = ScanTable::read(&read_file(&find_file(folder, scan_table))?)?;
        Ok(Translator {
            rules: Rc::new(rules),
            scan,
            chitab: Chitab::read_folder(folder),
            styles: None,
            languages: None,
            output_mode: OUTPUT_MODE_DOCUMENT,
            line_flags: 0,
            bracket_codes: None,
        })
    }

    /// Compiles a table source (.bmt, see `compile`) and makes a translator from it, with the built-in character
    /// table; no table files are needed.
    pub fn from_source(source: &str) -> Result<Translator, EngineError> {
        let c = compile::compile(&ueb_signs::added(source))?;
        let rules = RuleTable::read(&c.table)?;
        Ok(Translator {
            rules: Rc::new(rules),
            scan: c.scan,
            chitab: Chitab::builtin(),
            styles: None,
            languages: None,
            output_mode: OUTPUT_MODE_DOCUMENT,
            line_flags: 0,
            bracket_codes: None,
        })
    }

    /// The same rule table reading its text through the scan table a document names beside it; through its own scan table
    /// when no scan table has that name. (The learning steps of two table sets are the same rules with two scan tables.)
    pub fn with_scan_named(&self, name: &str) -> Translator {
        Translator {
            rules: self.rules.clone(),
            scan: named_scan_table(name).unwrap_or_else(|| self.scan.clone()),
            chitab: self.chitab.clone(),
            styles: self.styles.clone(),
            languages: self.languages.clone(),
            ..*self
        }
    }

    /// Uses this character table (codes, cases and Unicode forms) in place of the one the translator has.
    pub fn with_chitab(mut self, chitab: Chitab) -> Translator {
        self.chitab = chitab;
        self
    }

    pub fn with_styles(mut self, styles: StyleTable) -> Translator {
        self.styles = Some(styles);
        self
    }

    pub fn with_languages(mut self, languages: Languages) -> Translator {
        self.languages = Some(languages);
        self
    }

    pub fn rule_table(&self) -> &RuleTable {
        &self.rules
    }

    /// The rule table, shared (for a language switch to it).
    pub fn rules(&self) -> Rc<RuleTable> {
        self.rules.clone()
    }

    /// The scan table the rule table reads its text through.
    pub fn scan_table(&self) -> &ScanTable {
        &self.scan
    }

    /// Translates a text.
    pub fn translate(&self, text: &str) -> Result<String, EngineError> {
        self.translate_with(text, self.styles.as_ref(), self.languages.as_ref())
    }

    /// Translates a text with a document's styles and language table switches in place of the translator's own;
    /// one compiled table serves every document that uses it.
    pub fn translate_with(
        &self,
        text: &str,
        styles: Option<&StyleTable>,
        languages: Option<&Languages>,
    ) -> Result<String, EngineError> {
        let brackets = self.bracket_codes.unwrap_or(self.rules.writer_mode() != 2);
        self.run(text, styles, languages, brackets)
    }

    /// Translates a document's running text, whose codes are marked 0x1C code
    /// 0x1F; "[" and "]" are text (bc_core::doctext).
    pub fn translate_marked(
        &self,
        text: &str,
        styles: Option<&StyleTable>,
        languages: Option<&Languages>,
    ) -> Result<String, EngineError> {
        self.run(text, styles, languages, false)
    }

    /// Translates a document (or a part of one) in the editor's form, its initial codes in force from the start: the
    /// begin code of its "initial" style stands before the text and is taken off the result. The start of the word the
    /// caret, at place `caret`, is in goes through as the pair 0x17 "0", which the engine hands on; its place in the
    /// result comes back (0 when it is not found there). Within a word the pair would change how the word is written.
    pub fn translate_document(&self, text: &Shown, caret: Option<usize>, styles: &StyleTable, languages: Option<&Languages>) -> Result<(Shown, usize), EngineError> {
        const CARET: &str = "\u{17}0";
        let mut running = INITIAL.to_string();
        match caret {
            Some(at) => {
                let len = text.text.chars().count();
                // Not inside a code.
                let at = text.codes.iter().find(|c| c.0 < at && at < c.1).map_or(at.min(len), |c| c.0);
                let code_end = text.codes.iter().map(|c| c.1).filter(|&e| e <= at).max().unwrap_or(0);
                let at = text.text.chars().take(at).skip(code_end).collect::<Vec<_>>().iter().rposition(|c| c.is_whitespace()).map_or(code_end, |k| code_end + k + 1);
                running.push_str(&text.slice(0, at).to_running());
                running.push_str(CARET);
                let mut rest = text.slice(at, len);
                if text.is_own_break(at) {
                    // The line break the editor shows after a [p] or [l] code is no part of the text.
                    rest = text.slice(at + 1, len);
                }
                running.push_str(&rest.to_running());
            }
            None => running.push_str(&text.to_running()),
        }
        let out = self.translate_marked(&running, Some(styles), languages)?;
        let out = out.strip_prefix(INITIAL).unwrap_or(&out);
        let (out, place) = match out.find(CARET).filter(|_| caret.is_some()) {
            Some(b) => (out[..b].to_string() + &out[b + CARET.len()..], out[..b].chars().count()),
            None => (out.to_string(), 0),
        };
        let place = if place == 0 { 0 } else { Shown::shown_place(&out, place) };
        Ok((Shown::from_running(&out), place))
    }

    /// The standing at the start of a text.
    pub fn begin(&self) -> Standing {
        Standing { tables: vec![(String::new(), self.rules.clone(), self.scan.clone())], depth: 1, places: [0; MAX_TABLE_DEPTH], current: 0, states: None }
    }

    /// Translates the next piece of a document's running text from where the last one left off, as the translated line
    /// does (spec 27, dbtBackTranslator): the piece is read on its own, with the tables and the engine's states as the
    /// text before it left them.
    pub fn go_on(&self, at: &mut Standing, text: &str, styles: Option<&StyleTable>, languages: Option<&Languages>) -> Result<String, EngineError> {
        self.written(at, text, styles, languages, false, self.output_mode)
    }

    /// The text export step of Save As LaTeX and HTML with MathJax (spec 22, A15.9): a document's running text with
    /// its styles and language table switches, written in the rule table's own output mode (-1); the result as
    /// bytes, one for each character the engine writes.
    pub fn text_export(
        &self,
        running: &str,
        styles: Option<&StyleTable>,
        languages: Option<&Languages>,
    ) -> Result<Vec<u8>, EngineError> {
        let text = self.run_in_mode(running, styles, languages, false, -1)?;
        Ok(text.chars().map(|c| c as u32 as u8).collect())
    }

    fn run(
        &self,
        text: &str,
        styles: Option<&StyleTable>,
        languages: Option<&Languages>,
        brackets: bool,
    ) -> Result<String, EngineError> {
        self.run_in_mode(text, styles, languages, brackets, self.output_mode)
    }

    fn run_in_mode(
        &self,
        text: &str,
        styles: Option<&StyleTable>,
        languages: Option<&Languages>,
        brackets: bool,
        output_mode: i64,
    ) -> Result<String, EngineError> {
        self.written(&mut self.begin(), text, styles, languages, brackets, output_mode)
    }

    fn written(
        &self,
        at: &mut Standing,
        text: &str,
        styles: Option<&StyleTable>,
        languages: Option<&Languages>,
        brackets: bool,
        output_mode: i64,
    ) -> Result<String, EngineError> {
        let mut w = writer::Writer::new(
            &self.chitab,
            self.rules.tail[2],
            self.rules.tail[3],
            self.scan.flag,
            self.line_flags,
            output_mode,
        );
        // The engine's codes go to the writer as they come: no vector of the whole output between them.
        self.engine_run(at, text, styles, languages, brackets, &mut |c| w.put(c))?;
        w.put(EOF);
        Ok(w.text())
    }

    /// The scanner and the rule engine, with table switches: each code handed to `out` as it comes.
    fn engine_run(
        &self,
        at: &mut Standing,
        text: &str,
        style: Option<&StyleTable>,
        languages: Option<&Languages>,
        brackets: bool,
        out: &mut dyn FnMut(i64),
    ) -> Result<(), EngineError> {
        let text: std::borrow::Cow<str> =
            if brackets { std::borrow::Cow::Owned(text.replace('[', "\u{1c}").replace(']', "\u{1f}")) } else { std::borrow::Cow::Borrowed(text) };
        // Roman numeral signs and the like, which no table has rules for.
        let text = if text.contains(|c| ueb_signs::read_as(c).is_some()) {
            let letters = text.chars().map(|c| ueb_signs::read_as(c).unwrap_or(c.to_string()));
            std::borrow::Cow::Owned(letters.collect::<String>())
        } else {
            text
        };
        // Internal text, two-byte codes as their two bytes, first byte first, as the scanner reads them; the scanner
        // gets the document's styles too (the same style lookup).
        let bytes = crate::internal::encode(&text).map_err(EngineError::NotEncodable)?;
        drop(text);
        let Standing { tables, depth, places, current, states } = at;
        let (codes, mut stop) = scanner::scan_bytes(&tables[*current].2, &bytes, style, &self.chitab)?;
        let mut read = 0usize;
        let mut e = rules::Engine::new(tables[*current].1.clone(), codes, style, &self.chitab, out);
        if let Some(s) = states.take() {
            e.set_states(s);
        }
        let mut r = e.run();
        while r == 0x15 {
            if e.name_len < 1 {
                // A bare switch code goes back to the table before the latest switch.
                if *depth > 1 {
                    *depth -= 1;
                    *current = if *depth <= MAX_TABLE_DEPTH { places[*depth - 1] } else { 0 };
                }
            } else {
                let name = &e.name[..e.name_len as usize];
                // A name not known, or tables that cannot be read (a new context then fails to
                // open and the first in the list is taken), go back to the document's own tables.
                let found = match languages {
                    Some(l) => l.tables(name).unwrap_or(None),
                    None => None,
                };
                let target = match found {
                    None => 0,
                    Some((rules, scan)) => {
                        let key: String = chars::latin1(name).to_lowercase().chars().take(30).collect();
                        match tables.iter().position(|t| t.0 == key) {
                            Some(k) => k,
                            None => {
                                tables.push((key, rules, scan));
                                tables.len() - 1
                            }
                        }
                    }
                };
                *depth += 1;
                if *depth <= MAX_TABLE_DEPTH {
                    places[*depth - 1] = target;
                    *current = target;
                }
            }
            // The next table reads on from where the input ended, with its own scan table; a style's codes running at
            // the switch go on first.
            let rest = match stop {
                Some(p) => {
                    read += p;
                    let (codes, next) = scanner::scan_bytes(&tables[*current].2, &bytes[read..], style, &self.chitab)?;
                    stop = next;
                    codes
                }
                None => Vec::new(),
            };
            let carry = e.expansion();
            let out = e.out;
            e = rules::Engine::new(tables[*current].1.clone(), rest, style, &self.chitab, out);
            if let Some(x) = carry {
                e.carry(x);
            }
            r = e.run();
        }
        *states = Some(e.states());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paired(rules: &str, scan: &str) -> Rc<Translator> {
        TableSet::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tables")).unwrap().translator_with_scan(rules, scan).unwrap()
    }

    #[test]
    fn the_initial_codes_are_in_force_and_not_in_the_result() {
        let t = paired("enuncp", "enudxp");
        // Codes that hold text and capitals, which come out changed.
        let styles = StyleTable::from_text([("initial", "[g1l][rfs]My Book[rfe][SVPNP2]", "")]);
        let (out, at) = t.translate_document(&Shown::marked("The cat"), None, &styles, None).unwrap();
        assert_eq!((out.text.as_str(), at), (",the cat", 0));
        let (out, _) = t.translate_document(&Shown::marked("The cat"), None, &StyleTable::from_text([]), None).unwrap();
        assert_eq!(out.text, ",! cat");
    }

    #[test]
    fn the_caret_goes_along_with_the_text() {
        let t = paired("enuncp", "enudxp");
        let styles = StyleTable::from_text([("initial", "", "")]);
        let text = Shown::marked("[p]The cat with[i]x THE BIG RED DOG[p]and [ts]x=3[te] mother. ");
        let (whole, _) = t.translate_document(&text, None, &styles, None).unwrap();
        let mut last = 0;
        for at in 0..=text.text.chars().count() {
            let (out, place) = t.translate_document(&text, Some(at), &styles, None).unwrap();
            assert_eq!(out.text, whole.text, "{at}");
            assert!(place >= last, "{at}: {place} after {last}");
            last = place;
        }
        assert_eq!(last, whole.text.chars().count());
        let before_cat = text.text.find("cat").unwrap();
        assert!(whole.text[t.translate_document(&text, Some(before_cat), &styles, None).unwrap().1..].starts_with("cat"));
    }

    /// The tables, when a folder holding them is named in BC_TABLES.
    fn folder() -> Option<String> {
        std::env::var("BC_TABLES").ok()
    }

    fn english(folder: &str) -> Translator {
        Translator::open(folder, "enuncp.btb", "enudxp.sct")
            .unwrap()
            .with_styles(StyleTable::from_template(format!("{folder}/enuncp.dxt")).unwrap())
            .with_languages(Languages::from_folder(folder).unwrap())
    }

    #[test]
    fn english_print_to_braille() {
        let Some(f) = folder() else { return };
        let t = english(&f);
        let cases = [
            ("The", ",!"),
            ("The cat sat.", ",! cat sat4"),
            ("THE CAT", ",,! ,,cat"),
            ("THE BIG RED DOG ran", ",,,! big r$ dog,' ran"),
            ("He said 123 and 4.5", ",he sd #abc & #d4e"),
            ("café", "caf^/e"),
        ];
        for (text, braille) in cases {
            assert_eq!(t.translate(text).unwrap(), braille, "{text}");
        }
    }

    #[test]
    fn styles_and_language_switch() {
        let Some(f) = folder() else { return };
        let t = english(&f);
        let cases = [
            (
                "the cat [es~G1Passage]the cat[ee~G1Passage] the cat",
                "! cat \u{1c}es~g1passage\u{1f}the cat\u{1c}ee~g1passage\u{1f} ! cat",
            ),
            ("[es~h1.]Chapter One[ee~h1.]", "\u{1c}es~h1.\u{1f},*apt] ,\"o\u{1c}ee~h1.\u{1f}"),
            ("a cat [lnb~qip]ab[lnb] the cat", "a cat \u{1c}lnb~qip\u{1f}\";2ab;;\u{1c}lnb\u{1f} ! cat"),
        ];
        for (text, braille) in cases {
            assert_eq!(t.translate(text).unwrap(), braille, "{text}");
        }
        let plain = Translator::open(&f, "enuncp.btb", "enudxp.sct").unwrap();
        assert_eq!(
            plain.translate("[es~h1.]Chapter One[ee~h1.]").unwrap(),
            "\u{1c}es~h1.\u{1f},*apt] ,\"o\u{1c}ee~h1.\u{1f}"
        );
    }

    #[test]
    fn unknown_characters_are_escaped() {
        let Some(f) = folder() else { return };
        let t = english(&f);
        // The code 0xAB has no Unicode form, so it is escaped by its code; a typed ½ is the fraction code F53D.
        assert_eq!(t.translate(&crate::internal::decode(&[0xab])).unwrap(), "@$d\"6ab ");
        assert_eq!(t.translate("½").unwrap(), "#a/b");
        assert_eq!(t.translate("ª").unwrap(), "@$u\"6aa ");
    }

    #[test]
    fn english_braille_to_print() {
        let Some(f) = folder() else { return };
        let t = Translator::open(&f, "enuncb.btb", "gendxb.sct").unwrap();
        assert_eq!(t.translate(",! cat sat4").unwrap(), "The cat sat.");
    }

    /// Emphasis fonts (the older American scan table): the italic sign in front of each word of a short stretch, two
    /// in front of the first word and one in front of the last of a stretch of 4 words or more; bold its own sign;
    /// no sign when the next word starts with "_".
    #[test]
    fn emphasis_fonts() {
        let Some(f) = folder() else { return };
        let t = Translator::open(&f, "amerc.btb", "amedxp.sct").unwrap();
        let cases = [
            ("a [fts~i]big[fte~i] dog", "a .big dog"),
            ("a [fts~i]one two three[fte~i] dog", "a .\"o .two .?ree dog"),
            ("a [fts~i]one two three four five[fte~i] dog", "a ..\"o two ?ree f\\r .five dog"),
            ("[fts~b]Bold words here[fte~b] end", "_.,bold _.^ws _.\"h 5d"),
            ("THE [fts~i]BIG RED DOG RAN[fte~i] home", ",,! ..,,big ,,r$ ,,dog .,,ran home"),
            ("[fts~i]_under score[fte~i] x", ".\"u score ;x"),
        ];
        for (text, braille) in cases {
            assert_eq!(t.translate(text).unwrap(), braille, "{text}");
        }
    }

    /// Doubled words (the Indonesian scan table): the scanner marks the two copies and the rule table writes the
    /// doubling sign.
    #[test]
    fn doubled_words() {
        let Some(f) = folder() else { return };
        let t = Translator::open(&f, "idaacp.btb", "idndxp.sct").unwrap();
        let cases = [
            ("anak-anak main bola", ">ak< m*n bola"),
            ("Anak-Anak", ",>ak-,>ak"),
            ("buah-buahan", "b+h<>"),
            ("lari-lari-lari", "lari<-lari"),
            ("anak anak", ">ak >ak"),
        ];
        for (text, braille) in cases {
            assert_eq!(t.translate(text).unwrap(), braille, "{text}");
        }
    }

    /// A sample document translated with its own tables (the older American pair, which uses fonts) and its own
    /// styles, when BC_DX_SAMPLES names the sample folder; with BC_DX_EXPECTED naming a folder of expected results
    /// (FILE.txt), the result must be the same.
    #[test]
    fn a_sample_document_with_fonts_translates() {
        let (Some(f), Ok(dir)) = (folder(), std::env::var("BC_DX_SAMPLES")) else { return };
        let path = std::path::Path::new(&dir).join("dochow.dxp");
        let d = crate::dxfile::read(&std::fs::read(&path).unwrap()).unwrap();
        let bytes = |s: &str| s.chars().map(|c| c as u32 as u8).collect::<Vec<u8>>();
        let styles = StyleTable::new(d.styles.iter().map(|(n, b, e)| (n.clone(), bytes(b), bytes(e))).collect());
        let t = Translator::open(&f, &format!("{}.btb", d.tables[0]), &format!("{}.sct", d.tables[1])).unwrap();
        let out = t.translate_marked(&d.text, Some(&styles), Some(&Languages::from_folder(&f).unwrap())).unwrap();
        // The heading style h1. holds heading codes, so "HOW-TO" is contracted by the American table, its "to" sign
        // joined to the next word as EBAE writes it. (Before the style codes were paired by their index, h1. was read
        // as a switch to Italian and the words were left uncontracted.)
        assert!(out.starts_with("\u{1c}svpnp2:2:0:0\u{1f}\u{1c}es~h1.\u{1f},,topical ,,h[-6,,guide"), "{}", &out[..80]);
        if let Ok(expected) = std::env::var("BC_DX_EXPECTED") {
            let want = std::fs::read_to_string(std::path::Path::new(&expected).join("dochow.txt")).unwrap();
            assert!(out == want, "differs from the expected result at {:?}", out.chars().zip(want.chars()).position(|(a, b)| a != b));
        }
    }

    /// BrailleCraft's own table source from the repository's tables folder.
    fn shipped(name: &str) -> Translator {
        let path = format!("{}/../../tables/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        Translator::from_source(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    #[test]
    fn builtin_character_table_matches_the_binary_one() {
        let Some(f) = folder() else { return };
        assert_eq!(Chitab::builtin(), Chitab::read_folder(std::path::Path::new(&f)));
    }

    /// Mandarin: an apostrophe that parts two syllables takes no cell, and a word's final r is an r.
    #[test]
    fn shipped_mandarin_table() {
        let forward = shipped("chinese-mandarin-basic-forward.bmt");
        for (text, braille) in [
            ("fāng'àn", "f8v"),
            ("fāng’àn", "f8v"),
            ("xī'ān", "hiv"),
            ("nǚ'ér lǚxíng", "n+r l+h*"),
            ("huār, nǎr rén", "h=r\" n9r j0"),
            ("‘ài’", "^^[^^"),
        ] {
            assert_eq!(forward.translate(text).unwrap(), braille, "{text}");
        }
    }

    #[test]
    fn shipped_english_tables() {
        let forward = shipped("en-ueb-g2-forward.bmt");
        let cases = [
            ("The", ",!"),
            ("The cat sat.", ",! cat sat4"),
            ("THE CAT", ",,! ,,cat"),
            ("THE BIG RED DOG ran", ",,,! big r$ dog,' ran"),
            ("He said 123 and 4.5", ",he sd #abc & #d4e"),
            ("café", "caf^/e"),
            ("[es~h1.]Chapter One[ee~h1.]", "\u{1c}es~h1.\u{1f},*apt] ,\"o\u{1c}ee~h1.\u{1f}"),
        ];
        for (text, braille) in cases {
            assert_eq!(forward.translate(text).unwrap(), braille, "{text}");
        }
        let back = shipped("en-ueb-g2-back.bmt");
        assert_eq!(back.translate(",! cat sat4").unwrap(), "The cat sat.");
    }

    fn shipped_set() -> TableSet {
        TableSet::open(format!("{}/../../tables", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    /// The text export runs txxtxa in the table's own output mode with the document's styles, and a LaTeX file
    /// keeps a line feed from the input as a bare LF (the LaTeX script reads and writes bytes as they are).
    #[test]
    fn text_export_runs_in_the_table_output_mode_with_the_document_styles() {
        let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
        let set = shipped_set();
        let t = set.translator_with_scan("txxtxa", "binary").unwrap();
        let templates = crate::templates::Templates::open(format!("{root}/templates")).unwrap();
        let text = templates.text(templates.by_name(crate::templates::BUILT_IN_DEFAULT).unwrap()).unwrap();
        let styles = crate::templates::styles(&text);
        let body = "\u{1c}es~para.\u{1f}One line\u{1c}ee~para.\u{1f}\nnext";
        let source = std::fs::read_to_string(format!("{root}/tables/table-txxtxa-binary-forward.bmt")).unwrap();
        let mut own = Translator::from_source(&source).unwrap();
        own.output_mode = -1;
        let translated = own.translate_marked(body, Some(&styles), None).unwrap();
        let want: Vec<u8> = translated.chars().map(|c| c as u8).collect();
        assert_eq!(t.text_export(body, Some(&styles), None).unwrap(), want);
        let script = std::fs::read(format!("{root}/tables/rule-scripts/latex.rules")).unwrap();
        let middle = t.text_export("a\nb", None, None).unwrap();
        let latex = crate::rule_script::RuleScript::from_bytes(&script, None).unwrap().run(&middle).unwrap();
        // The script's own line ends are CR LF; the input's line feed stays bare.
        assert!(latex.windows(3).any(|w| w == b"a\nb"), "{:?}", String::from_utf8_lossy(&latex));
        assert!(latex.windows(2).any(|w| w == b"\r\n"), "{:?}", String::from_utf8_lossy(&latex));
    }

    /// The shipped template's styles and the table list's language codes, with the shipped tables: the same
    /// results as the binary tables give (styles_and_language_switch).
    #[test]
    fn shipped_template_styles_and_language_switches() {
        let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
        let set = Rc::new(shipped_set());
        let list = crate::table_list::TableList::read(format!("{root}/tables/languages.tsv")).unwrap();
        let templates = crate::templates::Templates::open(format!("{root}/templates")).unwrap();
        let text = templates.text(templates.by_name(crate::templates::BUILT_IN_DEFAULT).unwrap()).unwrap();
        let styles = crate::templates::styles(&text);
        let languages = Languages::from_list(&list, LanguageSource::Shipped(set.clone()));
        let t = set.translator("enuncp").unwrap();
        let cases = [
            (
                "the cat [es~G1Passage]the cat[ee~G1Passage] the cat",
                "! cat \u{1c}es~g1passage\u{1f}the cat\u{1c}ee~g1passage\u{1f} ! cat",
            ),
            ("a cat [lnb~qip]ab[lnb] the cat", "a cat \u{1c}lnb~qip\u{1f}\";2ab;;\u{1c}lnb\u{1f} ! cat"),
        ];
        for (text, braille) in cases {
            assert_eq!(t.translate_with(text, Some(&styles), Some(&languages)).unwrap(), braille, "{text}");
        }
        // Without them the style and the switch do nothing.
        assert_eq!(t.translate("a cat [lnb~qip]ab[lnb] the cat").unwrap(), "a cat \u{1c}lnb~qip\u{1f};ab\u{1c}lnb\u{1f} ! cat");
    }

    /// Table switches (spec 07 section A9b): a name not known goes back to the
    /// document's own table, a bare [lnb] to the table before the latest switch, and switches nest.
    #[test]
    fn table_switches_nest_and_an_unknown_name_goes_back_to_the_document_table() {
        let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
        let set = Rc::new(shipped_set());
        let list = crate::table_list::TableList::read(format!("{root}/tables/languages.tsv")).unwrap();
        let languages = Languages::from_list(&list, LanguageSource::Shipped(set.clone()));
        let t = set.translator("enuncp").unwrap();
        let cases = [
            (
                "the cat [lnb~qip]ab[lnb~zzz]the cat[lnb]ab[lnb] the cat",
                "! cat \u{1c}lnb~qip\u{1f}\";2ab;;\u{1c}lnb~zzz\u{1f}! cat\u{1c}lnb\u{1f}\";2ab;;\u{1c}lnb\u{1f} ! cat",
            ),
            (
                "the [lnb~qip]a[lnb~qip]b[lnb]c[lnb] the",
                "! \u{1c}lnb~qip\u{1f}\";2a;;\u{1c}lnb~qip\u{1f}\";2b;;\u{1c}lnb\u{1f}\";2c;;\u{1c}lnb\u{1f} !",
            ),
            ("the [lnb~fra]chat[lnb] the cat", "! \u{1c}lnb~fra\u{1f}*at\u{1c}lnb\u{1f} ! cat"),
            ("the [lnb~qip]ab", "! \u{1c}lnb~qip\u{1f}\";2ab"),
        ];
        for (text, braille) in cases {
            assert_eq!(t.translate_with(text, None, Some(&languages)).unwrap(), braille, "{text}");
        }
    }

    #[test]
    fn shipped_tables_are_found_by_the_codes_a_document_names() {
        let set = shipped_set();
        assert_eq!(set.entry("ENUNCP").map(|e| e.table.as_str()), Some("en-ueb-g2-forward"));
        assert_eq!(set.translator("enuncp").unwrap().translate("The cat sat.").unwrap(), ",! cat sat4");
        assert_eq!(set.translator("enuncb").unwrap().translate(",! cat sat4").unwrap(), "The cat sat.");
        assert!(set.translator("nosuch").is_err());
    }

    /// The end of bold right after one letter takes the word sign's end with it (a rule action finds the code after a
    /// look-ahead); after two letters the bold ends inside the word.
    #[test]
    fn an_emphasis_end_is_found_where_the_look_ahead_met_it() {
        let set = shipped_set();
        let t = set.translator("enuncp").unwrap();
        let plain = |text: &str| t.translate(text).unwrap().split('\u{1c}').map(|p| p.split_once('\u{1f}').map_or(p, |s| s.1)).collect::<String>();
        assert_eq!(plain("[fts~b]x[fte~b] y"), "^2;x ;y");
        assert_eq!(plain("[fts~b]cat[fte~b] y"), "^1cat ;y");
        assert_eq!(plain("[fts~b]cat[fte~b]s y"), "^1cat^'s ;y");
    }

    /// Two-byte codes reach the scanner whole, so a two-byte capital gets the capital sign and is written small.
    #[test]
    fn two_byte_capitals_get_the_capital_sign() {
        let set = shipped_set();
        let t = set.translator("enuncp").unwrap();
        assert_eq!(t.translate("\u{100}b \u{101}b \u{100}\u{100}").unwrap(), ",@\u{2011}ab @\u{2011}ab ,,@\u{2011}a@\u{2011}a");
        assert_eq!(set.translator("russup").unwrap().translate("\u{410}\u{431} \u{430}").unwrap(), "^ab a");
    }

    /// Accented capitals are capitals to the scanner (the character table tells it): the capital sign goes in front
    /// and the letter is written small, as for A to Z.
    #[test]
    fn accented_capitals_get_the_capital_sign() {
        let set = shipped_set();
        let cases = [
            ("enuncp", "École ÉCOLE Ñandú éa", ",^/ecole ,,^/ecole ,^]n&^/u ^/ea"),
            ("enuncp", "the ÉCOLE IS big", "! ,,^/ecole ,,is big"),
            ("amerc", "École Ñ", ",@ecole ,@n"),
        ];
        for (code, text, braille) in cases {
            assert_eq!(set.translator(code).unwrap().translate(text).unwrap(), braille, "{code} {text}");
        }
    }

    #[test]
    fn every_shipped_table_compiles() {
        let set = shipped_set();
        // The 656 tables a document can name, and the text export table with its other scan table.
        assert!(set.entries().len() >= 657);
        for e in set.entries() {
            set.translator_with_scan(&e.rules, &e.scan).unwrap_or_else(|err| panic!("{}: {err}", e.table));
        }
        // A rules code listed twice is found by its first line.
        assert_eq!(set.entry("txxtxa").map(|e| e.scan.as_str()), Some("gendxp"));
    }

    /// A rule here asks for a table switch where the text holds no switch code, so the input had not ended there and
    /// the scanner had read it to the end: the table that takes over reads on from the stream and finds nothing, so
    /// the gamma after the switch is not written (spec 07 section A9b). Before table switches were built,
    /// BrailleCraft went on with the first scanner's codes and a rule that takes no characters matched at the gamma
    /// again and again; BrailleCraft's stop for that repeat (rules.rs, run) stays.
    #[test]
    fn a_switch_without_a_switch_code_reads_nothing_more() {
        let semitic = shipped("semitic-language-transcription-basic-forward.bmt");
        assert_eq!(semitic.translate(&crate::internal::decode(&[0xbd, 0x20, 0xe2])).unwrap(), "\u{1c}lng~am\u{1f}***dbd??* ");
    }

    /// The Albanian table's unknown-character mode is 0, which the reference's loader reads as 1: a character the
    /// table does not know is taken as the table's default character, with that character's rules.
    #[test]
    fn unknown_character_mode_0_tries_the_default_characters_rules() {
        let albanian = shipped("albanian-basic-forward.bmt");
        assert_eq!(albanian.translate("a \u{a2} b").unwrap(), "a 9 b");
    }

    #[test]
    fn missing_tables_and_characters_are_reported() {
        let dir = std::env::temp_dir().join("bc-engine-no-tables");
        assert!(matches!(Translator::open(&dir, "none.btb", "none.sct"), Err(EngineError::Read(_))));
        let english = shipped("en-ueb-g2-forward.bmt");
        assert!(matches!(english.translate("x \u{10fffd}"), Err(EngineError::NotEncodable('\u{10fffd}'))));
        // Characters outside code page 437, and the two-byte code 9C83 as a back-translation hands it back.
        for text in ["£5 œuvre \u{2014} \u{201c}Âme\u{201d} €", &crate::internal::decode(&[0x9c, 0x83, b'm', b'e'])] {
            assert!(english.translate(text).is_ok(), "{text}");
        }
    }
}
