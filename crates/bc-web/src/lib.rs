//! BrailleCraft in the browser (queue line 11): the core's translation, document files, braille page layout and
//! embossing, called from the web interface. The browser has no folder of tables to open, so the page fetches the
//! shipped table sources and hands them in as text.

use bc_core::doctext::Shown;
use bc_core::undo::{History, Kind};
use bc_core::dxfile::{self, DxDocument};
use bc_core::engine::{LanguageSource, Languages, Translator};
use bc_core::printer_setup::{parse_margin, PrinterSetup, PAPERS};
use bc_core::DocumentKind;
use wasm_bindgen::prelude::*;

fn error(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

// ------------------------------------------------------------------ the editor's codes

/// The editor's text with its codes kept apart from it, as the desktop program keeps them (bc_core::doctext): a code
/// is a code because the program put it in (a menu code, a style, a document file's codes), never because the text
/// has brackets in it. `known` holds text taken out or copied with codes, as the desktop's
/// own. The browser counts positions in UTF-16 units; they are converted here.
type Styles = Vec<(String, String, String)>;

#[derive(Default)]
struct Tracker {
    shown: Shown,
    known: Vec<Shown>,
    /// The steps of Edit, Undo and Edit, Redo, and the text as the last of them left it.
    history: History<Styles>,
    stepped: Shown,
    /// The editor's text converted cell for cell (`editor_alias`).
    alias: Option<String>,
    /// Texts made from the editor's since its last change, with its codes: a line of it (`editor_slice`) and braille
    /// conversions of a known text (`convert_braille`), newest last.
    derived: Vec<Shown>,
}

thread_local! {
    /// The font file a Super Gemini's print is drawn with (Embossers::set_ink_font).
    static INK_FONT: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    static EDITOR: std::cell::RefCell<Tracker> = std::cell::RefCell::new(Tracker::default());
    /// What a banner page says: the document's name and the date and time (Embossers::set_banner).
    static BANNER: std::cell::RefCell<(String, String)> = const { std::cell::RefCell::new((String::new(), String::new())) };
}

thread_local! {
    /// The trackers of the documents that are open but not active, by the page's number for each (plan line B38: the
    /// page holds several documents and one editing area, so the active one's codes are put aside on a switch).
    static PARKED: std::cell::RefCell<std::collections::HashMap<u32, Tracker>> = Default::default();
}

/// The active document's codes put aside under `slot` (another document becomes active); the editor starts empty.
#[wasm_bindgen]
pub fn editor_park(slot: u32) {
    let t = EDITOR.with(|e| std::mem::take(&mut *e.borrow_mut()));
    PARKED.with(|p| p.borrow_mut().insert(slot, t));
}

/// The codes put aside under `slot` taken back into the editor (that document is active again); none kept leaves
/// the editor as it is.
#[wasm_bindgen]
pub fn editor_resume(slot: u32) {
    if let Some(t) = PARKED.with(|p| p.borrow_mut().remove(&slot)) {
        EDITOR.with(|e| *e.borrow_mut() = t);
    }
}

/// The codes put aside under `slot` dropped (that document was closed).
#[wasm_bindgen]
pub fn editor_drop(slot: u32) {
    PARKED.with(|p| p.borrow_mut().remove(&slot));
}

/// A UTF-16 position in `text` as a character position.
fn char_pos(text: &str, utf16: u32) -> usize {
    let mut units = 0u32;
    for (i, c) in text.chars().enumerate() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16() as u32;
    }
    text.chars().count()
}

/// A character position in `text` as a UTF-16 position.
fn utf16_pos(text: &str, chars: usize) -> u32 {
    text.chars().take(chars).map(|c| c.len_utf16() as u32).sum()
}

/// The character ranges of `text` in `ranges`, which go on from start to end, as UTF-16 [from, to] pairs.
fn utf16_pairs(text: &str, ranges: &[(usize, usize)]) -> Vec<u32> {
    let mut chars = text.chars();
    let (mut at, mut units) = (0usize, 0u32);
    let places = ranges.iter().flat_map(|&(from, to)| [from, to]);
    places
        .map(|place| {
            units += chars.by_ref().take(place - at).map(|c| c.len_utf16() as u32).sum::<u32>();
            at = place;
            units
        })
        .collect()
}

/// `text` (editor form) with the editor's codes when it is the editor's text or the conversion of it declared with
/// `editor_alias`; else every bracketed run in it is a code (text the program wrote itself).
fn shown_of(text: &str) -> Shown {
    tracked(text).unwrap_or_else(|| Shown::marked(text))
}

/// `text` with the editor's codes, when it is the editor's text, its declared conversion, or a text made from it
/// (`derived`).
fn tracked(text: &str) -> Option<Shown> {
    EDITOR.with(|e| {
        let e = e.borrow();
        let ours = &e.shown;
        if ours.text == text {
            Some(ours.clone())
        } else if e.alias.as_deref() == Some(text) {
            Some(Shown { text: text.to_string(), codes: ours.codes.clone(), inner: ours.inner.clone() })
        } else {
            e.derived.iter().rev().find(|d| d.text == text).cloned()
        }
    })
}

/// Keeps a text made from the editor's, with its codes (the last few).
fn derive(s: Shown) {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        e.derived.retain(|d| d.text != s.text);
        e.derived.push(s);
        if e.derived.len() > 8 {
            e.derived.remove(0);
        }
    })
}

// ------------------------------------------------------------------ importing files

thread_local! {
    /// The files the import chains read, as the page fetched them, by name.
    static IMPORT_FILES: std::cell::RefCell<std::rc::Rc<std::collections::HashMap<String, Vec<u8>>>> = Default::default();
}

/// The files the import chains read, for the page to fetch and hand in with `import_add_file`: "scan/<name>",
/// "rule-scripts/<name>" and "unimap/<name>" under tables/.
#[wasm_bindgen]
pub fn import_file_names() -> Vec<String> {
    let scan = bc_core::import_chain::SCAN_TABLES.iter().map(|n| format!("scan/{n}"));
    let maps = bc_core::import_chain::UNIMAP_TABLES.iter().map(|n| format!("unimap/{n}"));
    let word = bc_core::import_chain::WORD_RULE_SCRIPTS.iter().map(|n| format!("rule-scripts/{n}"));
    let styles = bc_core::import_chain::WORD_MAPS.iter().map(|n| format!("word-styles/{n}.map"));
    let sgml = bc_core::import_chain::SGML_RULE_SCRIPTS.iter().chain(&bc_core::import_chain::DAISY_RULE_SCRIPTS).chain(&bc_core::import_chain::TEX_RULE_SCRIPTS).map(|n| format!("rule-scripts/{n}"));
    scan.chain(bc_core::import_chain::RULE_SCRIPTS.iter().map(|n| format!("rule-scripts/{n}"))).chain(maps).chain(word).chain(styles).chain(sgml).collect()
}

/// A Markdown file through the HTML recipe (the Markdown turned into HTML first): the Word importer's settings as
/// JSON of bc_core::word::Options (its hyperlink settings apply) and the Unknown Characters setting.
#[wasm_bindgen]
pub fn import_markdown(bytes: &[u8], options: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Markdown(opt, unknown), &Fetched);
    Ok(imported_of(got))
}

/// An EPUB book through the HTML recipe (its content documents joined in reading order first, plan line D6), with
/// the settings import_markdown takes; the book's metadata comes with the result.
#[wasm_bindgen]
pub fn import_epub(bytes: &[u8], options: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Epub(opt, unknown), &Fetched);
    Ok(imported_of(got))
}

/// A PowerPoint presentation through the HTML recipe (its slides written as HTML first, plan line D8), with the
/// settings import_markdown takes (their slide_notes bringing in the speaker notes).
#[wasm_bindgen]
pub fn import_pptx(bytes: &[u8], options: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Pptx(opt, unknown), &Fetched);
    Ok(imported_of(got))
}

/// An InDesign document through the HTML recipe (its stories written as HTML first, plan line D13), with the settings
/// import_markdown takes: an .idml file, or the IDML bc-web-indesign makes of an .indd or .indt file.
#[wasm_bindgen]
pub fn import_idml(bytes: &[u8], options: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Idml(opt, unknown), &Fetched);
    Ok(imported_of(got))
}

/// An eBraille package read back as a braille document's text (plan lines D6 and A19): the Word importer's settings
/// as JSON of bc_core::word::Options, whose style names are the template's; the package's metadata comes with the
/// result.
#[wasm_bindgen]
pub fn import_ebraille(bytes: &[u8], options: &str) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Ebraille(opt), &Fetched);
    Ok(imported_of(got))
}

/// An HTML or SGML file through the HTML recipe, with the settings import_markdown takes.
#[wasm_bindgen]
pub fn import_html(bytes: &[u8], options: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Html(opt, unknown), &Fetched);
    Ok(imported_of(got))
}

/// An OpenDocument, Excel, other spreadsheet, DAISY, BrailleBlaster, HWP or LaTeX file (`kind` "OpenDocument", "Xlsx",
/// "Xls", "Xlsb", "Ods", "Csv", "Tsv", "Daisy", "Bbx", "MathMl", "AsciiMath", "Mobi", "Fb2",
/// "XmlDoc", "Scribus", "AsciiDoc", "Rst", "Hangul" or "Tex", as `detect_file` names them) through its recipe, with the settings import_markdown takes.
#[wasm_bindgen]
pub fn import_xml(bytes: &[u8], kind: &str, options: &str, unknown: u8) -> Result<Imported, JsError> {
    use bc_core::import_chain::Recipe;
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let recipe = match kind {
        "OpenDocument" => Recipe::OpenDocument(opt, unknown),
        "Xlsx" => Recipe::Excel(opt, unknown),
        "Xls" | "Xlsb" => Recipe::Xls(opt, unknown),
        "Ods" => Recipe::Ods(opt, unknown),
        "Csv" => Recipe::Csv(opt, unknown, false),
        "Tsv" => Recipe::Csv(opt, unknown, true),
        "Daisy" => Recipe::Daisy(opt, unknown),
        "Bbx" => Recipe::Bbx(opt, unknown),
        "MathMl" => Recipe::MathMl(opt, unknown),
        "Mobi" => Recipe::Mobi(opt, unknown),
        "Fb2" => Recipe::Fb2(opt, unknown),
        "XmlDoc" => Recipe::XmlDoc(opt, unknown),
        "Scribus" => Recipe::Scribus(opt, unknown),
        "AsciiDoc" => Recipe::AsciiDoc(opt, unknown),
        "Rst" => Recipe::Rst(opt, unknown),
        "AsciiMath" => Recipe::AsciiMath(opt, unknown),
        "Hangul" => Recipe::Hangul(opt, unknown),
        "Tex" => Recipe::tex(bytes, opt, unknown),
        other => return Err(JsError::new(&format!("not an XML import kind: {other}"))),
    };
    let mut got = bc_core::import_chain::run(bytes, &recipe, &Fetched);
    if kind == "Tex" {
        // The page has one file: a message names the parts that stand in others.
        got.errors.extend(bc_core::latex::joined(bytes, "", &|_| None).1);
    }
    Ok(imported_of(got))
}

/// The Word style map a template text names (its "word:mws" pseudo-style), as a program data file name.
#[wasm_bindgen]
pub fn word_map_name(template_text: &str) -> String {
    let named = bc_core::templates::styles(template_text).lookup(b"word:mws", 0).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    bc_core::word::map_file_name(&named)
}

/// A Word document through the Word recipe (spec 28): the Word importer's settings as JSON of
/// bc_core::word::Options, the style map's program name and the Unknown Characters setting.
#[wasm_bindgen]
pub fn import_docx(bytes: &[u8], options: &str, map: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Docx(opt, map.to_string(), unknown), &Fetched);
    Ok(imported_of(got))
}

/// A Word 6 to 2003 document (.doc) through its recipe (spec B20), with the settings import_docx takes.
#[wasm_bindgen]
pub fn import_doc(bytes: &[u8], options: &str, map: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Doc(opt, map.to_string(), unknown), &Fetched);
    Ok(imported_of(got))
}

/// An RTF file through the .doc import's writer and the Word recipe's steps (plan line D7), with the settings
/// import_docx takes.
#[wasm_bindgen]
pub fn import_rtf(bytes: &[u8], options: &str, map: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Rtf(opt, map.to_string(), unknown), &Fetched);
    Ok(imported_of(got))
}

/// A Pages 2009 document through its recipe (spec B25), with the settings import_docx takes.
#[wasm_bindgen]
pub fn import_pages(bytes: &[u8], options: &str, map: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::Pages(opt, map.to_string(), unknown), &Fetched);
    Ok(imported_of(got))
}

/// A WordPerfect document through its recipe (spec B26): the WordPerfect Importer's settings as JSON of
/// bc_core::wp_import::Options, and the Word importer's settings as import_markdown takes them.
#[wasm_bindgen]
pub fn import_wordperfect(bytes: &[u8], wordperfect: &str, options: &str) -> Result<Imported, JsError> {
    let wp: bc_core::wp_import::Options = serde_json::from_str(wordperfect).map_err(error)?;
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::WordPerfect(wp, opt), &Fetched);
    Ok(imported_of(got))
}

/// A file the import chains read (a name from `import_file_names`, without its folder) and its bytes.
#[wasm_bindgen]
pub fn import_add_file(name: &str, bytes: &[u8]) {
    let name = name.rsplit('/').next().unwrap_or(name).to_string();
    IMPORT_FILES.with(|f| {
        std::rc::Rc::make_mut(&mut f.borrow_mut()).insert(name, bytes.to_vec());
    });
}

struct Fetched;

impl bc_core::import_chain::Files for Fetched {
    fn scan_table(&self, name: &str) -> Result<Vec<u8>, String> {
        IMPORT_FILES.with(|f| f.borrow().get(name).cloned()).ok_or_else(|| format!("{name} was not found."))
    }
    fn rule_script(&self, name: &str) -> Result<bc_core::rule_script::RuleScript, String> {
        let bytes = self.scan_table(name)?;
        // The files a script names (the Han scripts of word-han-chars.rules) come from the same store.
        let files = IMPORT_FILES.with(|f| f.borrow().clone());
        bc_core::rule_script::RuleScript::from_bytes_with(&bytes, None, Some(files)).map_err(|e| e.to_string())
    }
    fn unimap_tables(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        bc_core::import_chain::UNIMAP_TABLES.iter().map(|n| self.scan_table(n).map(|b| (n.to_string(), b))).collect()
    }
    fn word_map(&self, name: &str) -> Result<String, String> {
        self.scan_table(&format!("{name}.map")).map(|b| String::from_utf8_lossy(&b).into_owned())
    }
    fn japanese_words(&self) -> Result<Vec<u8>, String> {
        let words = self.scan_table(bc_core::japanese::FILE);
        WANTS_WORDS.set(words.is_err());
        words
    }
}

thread_local! {
    /// Whether a text with Japanese kanji was read without the dictionary.
    static WANTS_WORDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The file the last import was in want of, for the page to fetch and hand in with `import_add_file`, then to import
/// again: the Japanese dictionary, too large to be among `import_file_names`. Empty when it had all.
#[wasm_bindgen]
pub fn import_wants() -> String {
    if WANTS_WORDS.take() { japanese_file() } else { String::new() }
}

fn japanese_file() -> String {
    format!("{}/{}", bc_core::japanese::FOLDER, bc_core::japanese::FILE)
}

/// The import filters in the order the import dialog lists them, one per line: the kind (as `detect_file` names it),
/// a tab, the name, a tab, and its marks: "c" asks for a code page, "e" for a braille encoding, "b" makes a braille
/// document.
#[wasm_bindgen]
pub fn import_filters() -> String {
    use bc_core::filekind::FileKind;
    FileKind::filters()
        .iter()
        .map(|(k, name)| {
            let marks = [(k.asks_code_page(), 'c'), (k.asks_braille_encoding(), 'e'), (k.is_braille(), 'b')];
            format!("{k:?}\t{name}\t{}", marks.iter().filter(|m| m.0).map(|m| m.1).collect::<String>())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The code page a text file is imported in when none has been chosen: on Windows the one Windows has for the browser's
/// `language`, when it is one the desktop program takes from the system, else ISO-8859-1.
#[wasm_bindgen]
pub fn default_import_code_page(windows: bool, language: &str) -> String {
    let system = windows.then(|| bc_core::codepages::windows_page_of(language)).flatten();
    bc_core::codepages::default_import(system).to_string()
}

/// The kind of a file from its name and its first bytes, as File, Open finds it ("Document", "Pef", "CodedText",
/// "FormattedBraille", "Rtf" and so on).
#[wasm_bindgen]
pub fn detect_file(name: &str, bytes: &[u8]) -> String {
    format!("{:?}", bc_core::filekind::detect(name, bytes))
}

/// The setup dialog's Device Settings fields ([[control, text]]) with the Braillo numbers in their ranges.
#[wasm_bindgen]
pub fn clamp_device_numbers(device: &str) -> Result<String, JsError> {
    let mut device: Vec<(i32, String)> = serde_json::from_str(device).map_err(error)?;
    bc_core::emboss_setup::clamp_device_numbers(&mut device);
    serde_json::to_string(&device).map_err(error)
}

/// The ink text of a run's back-translation (running text with codes): its codes as the ink shows them
/// (bc_core::ink::without_codes, spec 25 20.4).
#[wasm_bindgen]
pub fn ink_text(running: &str) -> String {
    bc_core::ink::without_codes(&Shown::from_running(running))
}

/// When this build was made (seconds since 1970, UTC; build.rs), for the About box's build date.
#[wasm_bindgen]
pub fn build_epoch() -> f64 {
    env!("BC_BUILD_EPOCH").parse().unwrap_or(0.0)
}

/// The Global, Fonts list (bc_core::font_list) of `names` (JSON list of the fonts found), for the print font
/// (`print`) or the status line font, as JSON.
#[wasm_bindgen]
pub fn font_list(names: &str, print: bool) -> Result<String, JsError> {
    let names: Vec<String> = serde_json::from_str(names).map_err(error)?;
    Ok(serde_json::to_string(&bc_core::font_list::font_list(&names, print)).unwrap_or_default())
}

/// What the eBraille Metadata form offers (bc_core::ebraille_form), as JSON: languages and systems as [[name, what is
/// written], ...], and the property names.
#[wasm_bindgen]
pub fn ebraille_choices() -> String {
    use bc_core::ebraille_form::{language_value, languages, systems, PROPERTY_NAMES};
    let languages: Vec<_> = languages().into_iter().map(|(name, _)| (name, language_value(name))).collect();
    serde_json::json!({ "languages": languages, "systems": systems(), "properties": PROPERTY_NAMES.as_slice() }).to_string()
}

/// What OK refuses in the metadata `meta` (JSON of bc_core::ebraille::Metadata): [the field's name, the message], or
/// nothing when it is complete (bc_core::ebraille_form::problem).
#[wasm_bindgen]
pub fn ebraille_problem(meta: &str) -> Result<Vec<String>, JsError> {
    let m: bc_core::ebraille::Metadata = serde_json::from_str(meta).map_err(error)?;
    Ok(bc_core::ebraille_form::problem(&m).map(|(field, text)| vec![field.to_string(), text.to_string()]).unwrap_or_default())
}

/// The metadata `meta` as typed over `old`, its lines with the attributes they had (Metadata::carry_attributes), the
/// braille systems taken apart from their `systems` lines; JSON in and out.
#[wasm_bindgen]
pub fn ebraille_typed(meta: &str, systems: Vec<String>, old: &str) -> Result<String, JsError> {
    use bc_core::ebraille::{BrailleSystem, Metadata};
    let (mut m, old): (Metadata, Metadata) = (serde_json::from_str(meta).map_err(error)?, serde_json::from_str(old).map_err(error)?);
    m.braille_systems = systems.iter().map(|s| BrailleSystem::from_value(s)).collect();
    m.carry_attributes(&old);
    serde_json::to_string(&m).map_err(error)
}

/// The eBraille Metadata dialog's XML Preview of `meta` (JSON of bc_core::ebraille::Metadata): the metadata element
/// as made from the fields, as the desktop dialog shows it.
#[wasm_bindgen]
pub fn ebraille_xml(meta: &str) -> Result<String, JsError> {
    let mut m: bc_core::ebraille::Metadata = serde_json::from_str(meta).map_err(error)?;
    m.edited_xml = None;
    Ok(bc_core::ebraille::metadata_xml(&m, &bc_core::ebraille::identifier_text(&m)))
}

/// A PEF file (Portable Embosser Format, bc_core::pef) as a braille document's running text, as the desktop program opens
/// one: its rows in North American ASCII braille, a page code between its pages.
#[wasm_bindgen]
pub fn pef_open(xml: &str) -> Result<String, JsError> {
    let pages = bc_core::pef::read(xml).map_err(|e| JsError::new(&e))?;
    Ok(bc_core::pef::running(&pages, |c| bc_core::emboss::NA_CELLS[c] as char))
}

/// A MusicXML score as braille music for pages of `cells` by `lines` (bc_core::music), by the settings Global, Music
/// Importer keeps: the running text, as `pef_open` gives it, and lines the user should know about.
#[wasm_bindgen]
pub fn music_open(bytes: &[u8], cells: usize, lines: usize, score: &str, keyboard: &str, pedal: &str) -> Result<Vec<String>, JsError> {
    let options = bc_core::music::layout::Options::kept(cells, lines, score, keyboard, pedal);
    let (pages, notices) = bc_core::music::transcribe(bytes, &options).map_err(|e| JsError::new(&e))?;
    Ok(vec![bc_core::pef::running(&pages, |c| bc_core::emboss::NA_CELLS[c] as char), notices.join("\n")])
}

/// A file read through the import chain of its kind.
#[wasm_bindgen]
pub struct Imported {
    running: String,
    errors: String,
    long_page: bool,
    /// The kind the file asked for: 1 braille, 0 print, -1 nothing (import_chain::forced_kind).
    forced_braille: i8,
    /// The file's metadata for the document's eBraille metadata (JSON of bc_core::ebraille::Metadata; empty when the
    /// file carries none: every kind but EPUB).
    metadata: String,
    /// The rules table the text, braille, is still to be translated back to print with (pre-UEB braille); empty for the
    /// other kinds.
    back_table: String,
}

/// The chain's result for the page, the forced-kind step applied to the running text.
fn imported_of(got: bc_core::import_chain::Imported) -> Imported {
    let mut running = bc_core::internal::decode(&got.text);
    let forced_braille = match bc_core::import_chain::forced_kind(&mut running) {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    };
    let metadata = got.metadata.as_ref().and_then(|m| serde_json::to_string(m).ok()).unwrap_or_default();
    Imported { running, errors: got.errors.join("\n"), long_page: got.warnings.long_page, forced_braille, metadata, back_table: got.back_table.unwrap_or_default().to_string() }
}

#[wasm_bindgen]
impl Imported {
    /// The kind the file itself asked for: 1 braille, 0 print, -1 nothing (the file's kind decides then).
    #[wasm_bindgen(getter)]
    pub fn forced_braille(&self) -> i8 {
        self.forced_braille
    }
    /// The file's metadata for the document's eBraille metadata (JSON of bc_core::ebraille::Metadata; empty when
    /// the file carries none).
    #[wasm_bindgen(getter)]
    pub fn metadata(&self) -> String {
        self.metadata.clone()
    }
    /// The rules table to translate the text back to print with, empty when it is ready as it is.
    #[wasm_bindgen(getter)]
    pub fn back_table(&self) -> String {
        self.back_table.clone()
    }
    /// The document text in running form (codes marked 0x1C ... 0x1F).
    #[wasm_bindgen(getter)]
    pub fn running(&self) -> String {
        self.running.clone()
    }
    /// The steps that failed, one per line (empty when none did).
    #[wasm_bindgen(getter)]
    pub fn errors(&self) -> String {
        self.errors.clone()
    }
    /// A formatted braille page had more lines than the importer's lines per page.
    #[wasm_bindgen(getter)]
    pub fn long_page(&self) -> bool {
        self.long_page
    }
}

/// The formatted braille importer's settings as import_file takes them.
fn braide_settings(braide: &[i32]) -> bc_core::braide::Settings {
    let at = |k: usize, d: i32| braide.get(k).copied().unwrap_or(d);
    let mut s = bc_core::braide::Settings::default();
    s.odd_main = at(0, s.odd_main);
    s.even_main = at(1, s.even_main);
    s.odd_reference = at(2, s.odd_reference);
    s.even_reference = at(3, s.even_reference);
    s.header = at(4, s.header);
    s.footer = at(5, s.footer);
    s.lines = at(6, s.lines as i32).max(1) as usize;
    s.cells = at(7, s.cells as i32).max(1) as usize;
    s.preserve = at(8, 0) != 0;
    s
}

/// The braille of a BrailleBlaster file (plan line D17) with the settings import_ebraille takes; the formatted
/// braille importer's settings (`braide`, as import_file takes them) for finished pages in it.
#[wasm_bindgen]
pub fn import_bbx_braille(bytes: &[u8], options: &str, braide: Vec<i32>) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(bytes, &bc_core::import_chain::Recipe::BbxBraille(opt, braide_settings(&braide)), &Fetched);
    Ok(imported_of(got))
}

/// Whether the file is text in Unicode braille patterns, which import_file reads whatever the braille encoding.
#[wasm_bindgen]
pub fn is_unicode_braille(bytes: &[u8]) -> bool {
    bc_core::filekind::unicode_braille(bytes).is_some()
}

/// A coded text, coded braille, formatted braille or Orbit file through its import chain (the files from
/// `import_file_names` handed in first). `kind` is the kind as `detect_file` names it; `options` (as import_docx takes
/// them), `code_page` and `unknown` (0 "*", 1 nothing, 2 "{U+XXXX}") are for text; formatted braille comes in North American braille ASCII with
/// `braide` = odd and even main page corners, odd and even reference page corners, header, footer, lines, cells and
/// 1 to keep its formatting.
#[wasm_bindgen]
pub fn import_file(bytes: &[u8], kind: &str, options: &str, code_page: &str, unknown: u8, braide: Vec<i32>) -> Result<Imported, JsError> {
    use bc_core::filekind::FileKind;
    use bc_core::import_chain::Recipe;
    let kind = FileKind::filters().iter().find(|f| format!("{:?}", f.0) == kind).map(|f| f.0);
    let options = || serde_json::from_str(options).map_err(error);
    let recipe = match kind {
        Some(FileKind::CodedText) => Recipe::CodedText(options()?, code_page.to_string(), unknown),
        Some(FileKind::FormattedText) => Recipe::FormattedText(options()?, code_page.to_string(), unknown),
        Some(FileKind::CodedBraille) => Recipe::CodedBraille,
        Some(FileKind::Orbit) => Recipe::Orbit,
        Some(FileKind::PreUebBraille) => Recipe::PreUeb,
        Some(FileKind::FormattedBraille) => {
            Recipe::FormattedBraille(braide_settings(&braide))
        }
        // A kind with no import chain is refused as an unsupported file is (bc_core::filekind::UNSUPPORTED).
        _ => return Err(JsError::new(bc_core::filekind::UNSUPPORTED)),
    };
    let out = bc_core::import_chain::run(bytes, &recipe, &Fetched);
    Ok(imported_of(out))
}

/// The program's version, for the About box.
/// The help page (under help/) of menu command or heading `id` (bc_core::help_map), for F1 on a menu item.
#[wasm_bindgen]
pub fn help_page_for_command(id: i32) -> String {
    bc_core::help_map::page_for_command(id).to_string()
}

/// The help page of dialog `id`, empty for a dialog with none, for its Help button and F1 in it.
#[wasm_bindgen]
pub fn help_page_for_dialog(id: i32) -> String {
    bc_core::help_map::page_for_dialog(id).unwrap_or("").to_string()
}

#[wasm_bindgen]
pub fn ui_language(base: &str, catalog: &str) -> String {
    bc_core::ui_text::set_catalogs(base, catalog);
    serde_json::to_string(&bc_core::ui_text::all_texts()).unwrap_or_default()
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// A translated line (running text) with the codes Global, View Preferences hides taken out, each with the
/// editor's own line break after it (`mode`: 0 every code, 1 the idle code only, 2 none), as the desktop program's
/// translated line shows it (spec 24 2d.2).
#[wasm_bindgen]
pub fn line_codes_running(running: &str, mode: u8) -> String {
    if mode >= 2 {
        return running.to_string();
    }
    let s = Shown::from_running(running);
    let len = s.text.chars().count();
    let mut out = Shown::default();
    let mut at = 0;
    for &(start, end) in &s.codes {
        if start < at || end > len {
            continue;
        }
        let name: String = s.text.chars().skip(start + 1).take(end.saturating_sub(start + 2)).collect();
        if mode == 0 || bc_core::doctext::is_idle_code(&name) {
            out.push(&s.slice(at, start));
            at = if s.is_own_break(end) { end + 1 } else { end };
        }
    }
    out.push(&s.slice(at, len));
    out.to_running()
}

/// Running text (a translation's result) as the editor shows it, its codes kept for the calls given it (a braille
/// conversion for display), so braille brackets in it stay cells.
#[wasm_bindgen]
pub fn running_text(running: &str) -> String {
    let s = Shown::from_running(running);
    let text = s.text.clone();
    derive(s);
    text
}

/// Text with no codes (a laid-out line), kept as such for the calls given it.
#[wasm_bindgen]
pub fn plain_text(text: &str) -> String {
    derive(Shown::plain(text));
    text.to_string()
}

/// The editor's text from UTF-16 `from` to `to` (a line, for the translated line), with its codes kept for the
/// calls given it.
#[wasm_bindgen]
pub fn editor_slice(from: u32, to: u32) -> String {
    let part = EDITOR.with(|e| {
        let e = e.borrow();
        let t = &e.shown.text;
        e.shown.slice(char_pos(t, from), char_pos(t, to))
    });
    let text = part.text.clone();
    derive(part);
    text
}

/// Whether `text` is the editor's text with only cells outside its codes changed (braille converted between
/// encodings, cell for cell).
fn converts(ours: &Shown, text: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (ours.text.chars().collect(), text.chars().collect());
    a.len() == b.len() && ours.codes.iter().all(|&(s, t)| a[s..t] == b[s..t])
}

/// `text` is the editor's text converted cell for cell (braille in North American braille for the core, while the
/// editor shows another encoding): calls given it read the editor's codes. Answers whether it is such a conversion.
#[wasm_bindgen]
pub fn editor_alias(text: &str) -> bool {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let ok = converts(&e.shown, text);
        e.alias = ok.then(|| text.to_string());
        ok
    })
}

/// The editor shows `text`, its text converted cell for cell (another braille encoding): the codes stay where they
/// are. Answers whether it was such a conversion; otherwise nothing changes.
#[wasm_bindgen]
pub fn editor_convert(text: &str) -> bool {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        if !converts(&e.shown, text) {
            return false;
        }
        e.shown.text = text.to_string();
        e.stepped = e.shown.clone();
        e.alias = None;
        e.derived.clear();
        true
    })
}

fn remember(t: &mut Tracker, s: Shown) {
    if s.codes.is_empty() {
        return;
    }
    t.known.retain(|k| k.text != s.text);
    t.known.push(s);
    if t.known.len() > 32 {
        t.known.remove(0);
    }
}

/// The style commands on the editor's text (bc_core style_apply, spec 31), with the selection's anchor and
/// the caret as UTF-16 places: `what` is "apply" (style `name`), "join-lines", "join-styles" or "new-paragraph".
/// The document is laid out `cells` by `lines` for the open style search, which keeps to the page of the place
/// searched from. Answers JSON {"text": the editor's new text, "caret": UTF-16 place}, or an empty string when
/// nothing changes.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn editor_style_command(
    what: &str,
    name: &str,
    anchor: u32,
    caret: u32,
    cells: u32,
    lines: u32,
    braille: bool,
) -> String {
    use bc_core::style_apply as sa;
    let text = EDITOR.with(|e| e.borrow().shown.text.clone());
    let pages = laid_out(&text, cells, lines, braille);
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let t = e.shown.text.clone();
        let to_running = |u: u32| e.shown.slice(0, char_pos(&t, u)).to_running().chars().count();
        let (a, c) = (to_running(anchor), to_running(caret));
        let running = e.shown.to_running();
        // The first running place of the formatted page a running place is on (0 on the first page).
        let page_start = |p: usize| -> usize {
            let page = bc_core::format::locate(&pages, Shown::shown_place(&running, p)).0;
            match pages.get(page.saturating_sub(1)) {
                Some(pg) if page > 1 => e.shown.running_place(pg.start),
                _ => 0,
            }
        };
        let out = match what {
            "apply" => Some(sa::apply_style(&running, a, c, c, name)),
            "join-lines" => sa::join_lines(&running, a, c, &page_start),
            "join-styles" => sa::join_styles(&running, a, c, &page_start),
            "new-paragraph" => Some(sa::new_paragraph(&running, a, c, &page_start)),
            _ => None,
        };
        let Some((new, caret_r)) = out else { return String::new() };
        e.shown = Shown::from_running(&new);
        let caret_chars = Shown::from_running(&new.chars().take(caret_r).collect::<String>()).text.chars().count();
        let text = e.shown.text.clone();
        serde_json::json!({ "text": text, "caret": utf16_pos(&text, caret_chars) }).to_string()
    })
}

/// Edit, Find and Replace on the editor's text (bc_core find, spec 32). `spec` is the search as JSON (bc_core find
/// Search, places in running text). With `begin` the search starts from the selection (`anchor`, `caret`, UTF-16
/// places): no wrap, nothing found yet. It starts at running place `from` (the search's own caret when negative),
/// moved `step` units first (Find Again's step, the step past a declined match). The questions are answered from
/// `answers` in turn ("y" or "n" each); a question past them is answered {"ask": "rest" | "start" | "end"} for the
/// page to ask and call again with its answer added. Else {"spec", "match": [start, end, spans] in running places,
/// "from" and "to": the UTF-16 places of the match (to after the style's end code for a style search), "after":
/// the UTF-16 place after the style's start code}, or {"spec"} when nothing is found.
#[wasm_bindgen]
pub fn editor_find(spec: &str, begin: bool, anchor: u32, caret: u32, from: i32, step: i32, print: bool, replace_all: bool, answers: &str) -> String {
    use bc_core::find;
    EDITOR.with(|e| {
        let e = e.borrow();
        let t = e.shown.text.clone();
        let running = e.shown.to_running();
        let to_running = |u: u32| e.shown.slice(0, char_pos(&t, u)).to_running().chars().count();
        let shown_u16 = |r: usize| {
            let s = Shown::from_running(&running.chars().take(r).collect::<String>()).text;
            s.encode_utf16().count() as u32
        };
        let mut s: find::Search = serde_json::from_str(spec).unwrap_or_default();
        if begin {
            s.had_selection = anchor != caret;
            s.caret = to_running(caret);
            s.anchor = to_running(anchor);
            s.wrapped = false;
            s.selection_done = false;
            s.found = false;
        }
        let u = find::Units::new(&running);
        let k = u.unit_of(if from < 0 { s.caret } else { from as usize });
        let k = (k as i64 + step as i64).clamp(0, u.u.len() as i64) as usize;
        let start = u.at[k];
        let mut given = answers.chars();
        let mut asked = None;
        let mut ask = |q: find::Question| match given.next() {
            Some(a) => a == 'y',
            None => {
                asked.get_or_insert(q);
                false
            }
        };
        let found = find::find(&running, start, &mut s, print, replace_all, &mut ask);
        if let Some(q) = asked {
            let q = match q {
                find::Question::RestOfDocument => "rest",
                find::Question::WrapToStart => "start",
                find::Question::WrapToEnd => "end",
            };
            return serde_json::json!({ "ask": q }).to_string();
        }
        match found {
            Some(m) => {
                let to = if s.style { find::style_end_after(&running, m.1, &s.text).map_or(m.1, |x| x.1) } else { m.1 };
                serde_json::json!({ "spec": s, "match": m, "from": shown_u16(m.0), "to": shown_u16(to), "after": shown_u16(m.1) }).to_string()
            }
            None => serde_json::json!({ "spec": s }).to_string(),
        }
    })
}

/// One replacement of a match `editor_find` answered (`m` its "match"), by `with` (running text; a braille document
/// puts it in lower case) on the editor's text: answers {"text": the editor's new text, "spec": the search with its
/// selection moved by the change, "caret": the running place to search on from}.
#[wasm_bindgen]
pub fn editor_replace(spec: &str, m: &str, with: &str, braille: bool) -> String {
    use bc_core::find;
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let mut s: find::Search = serde_json::from_str(spec).unwrap_or_default();
        let Ok(m) = serde_json::from_str::<(usize, usize, Vec<(usize, usize)>)>(m) else { return String::new() };
        let done = find::replace_match(&e.shown.to_running(), &m, &s, with, braille);
        s.caret = done.moved(s.caret);
        s.anchor = done.moved(s.anchor);
        e.shown = Shown::from_running(&done.text);
        serde_json::json!({ "text": e.shown.text, "spec": s, "caret": done.caret }).to_string()
    })
}

/// Where Find Again searches from: one unit on from UTF-16 place `caret` in the direction of the search `spec`
/// (JSON), past a hyphen code when its text has none (bc_core find step_from); a running place.
#[wasm_bindgen]
pub fn editor_find_again_from(spec: &str, caret: u32) -> u32 {
    let s: bc_core::find::Search = serde_json::from_str(spec).unwrap_or_default();
    EDITOR.with(|e| {
        let e = e.borrow();
        let p = e.shown.slice(0, char_pos(&e.shown.text, caret)).to_running().chars().count();
        bc_core::find::step_from(&e.shown.to_running(), p, &s, s.backward) as u32
    })
}

/// Table, Create and Table Properties (bc_core table_cmd, spec 33), with the selection's `anchor` and the `caret`
/// (UTF-16 places): {"refused": true} for a selection holding a table code, else {"create": bool, "table": the table
/// as the dialog shows it}.
#[wasm_bindgen]
pub fn editor_table_info(anchor: u32, caret: u32) -> String {
    use bc_core::table_cmd::{self, Table};
    EDITOR.with(|e| {
        let e = e.borrow();
        let t = &e.shown.text;
        let to_running = |u: u32| e.shown.slice(0, char_pos(t, u)).to_running().chars().count();
        let (a, c) = (to_running(anchor), to_running(caret));
        let running = e.shown.to_running();
        if table_cmd::selection_has_table_code(&running, a, c) {
            return serde_json::json!({ "refused": true }).to_string();
        }
        let table = match table_cmd::table_at(&running, c) {
            Some((open, after, rows, cols)) => {
                let name: String = running.chars().skip(open + 1).take(after - open - 2).collect();
                Table { rows, cols, ..Table::parse(&name) }
            }
            None => Table::default(),
        };
        let create = table_cmd::table_at(&running, c).is_none();
        serde_json::json!({ "create": create, "table": table, "types": table_cmd::TYPES.iter().map(|t| t.0).collect::<Vec<_>>(), "swaps": table_cmd::SWAPS.iter().map(|s| s.0).collect::<Vec<_>>(), "type_index": table.type_index(), "swap_index": table.swap_index() }).to_string()
    })
}

/// Table, Create or Table Properties carried out with `table` (JSON, as editor_table_info answered it, changed by
/// the dialog: "type_index" the type chosen; the swap letter set only when the swap list was changed; the four
/// number fields as typed, their digits read): answers {"text": the editor's new text, "anchor", "caret": UTF-16
/// places}.
#[wasm_bindgen]
pub fn editor_table_apply(table: &str, type_index: u32, swap_index: i32, rows: &str, header_rows: &str, cols: &str, header_cols: &str, anchor: u32, caret: u32) -> String {
    use bc_core::table_cmd::{self, Table};
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let Ok(mut t) = serde_json::from_str::<Table>(table) else { return String::new() };
        t.set_type(type_index as usize);
        if swap_index >= 0 {
            t.set_swap(swap_index as usize);
        }
        t.rows = table_cmd::digits(rows).clamp(0, u32::MAX as i64) as u32;
        t.header_rows = table_cmd::digits(header_rows);
        t.cols = table_cmd::digits(cols).clamp(0, u32::MAX as i64) as u32;
        t.header_cols = table_cmd::digits(header_cols);
        let text = e.shown.text.clone();
        let to_running = |u: u32| e.shown.slice(0, char_pos(&text, u)).to_running().chars().count();
        let (a, c) = (to_running(anchor), to_running(caret));
        let running = e.shown.to_running();
        let (new, a2, c2) = match table_cmd::table_at(&running, c) {
            None => {
                let (codes, after) = t.new_table();
                let r: Vec<char> = running.chars().collect();
                let mut s: String = r[..c].iter().collect();
                s.push_str(&codes);
                s.extend(&r[c..]);
                (s, c + after, c + after)
            }
            Some((open, after, _, _)) => {
                let (s, delta) = table_cmd::set_start_code(&running, open, after, &t);
                let moved = |p: usize| (p as isize + delta).max(0) as usize;
                (s, moved(a), moved(c))
            }
        };
        e.shown = Shown::from_running(&new);
        let shown_u16 = |r: usize| Shown::from_running(&new.chars().take(r).collect::<String>()).text.encode_utf16().count();
        serde_json::json!({ "text": e.shown.text, "anchor": shown_u16(a2), "caret": shown_u16(c2) }).to_string()
    })
}

/// UTF-16 places `from` to `to` of the editor's text, kept with their codes as a text made from it, as File Print and
/// File Emboss lay out a selection as a document of its own (audit print-emboss E1).
#[wasm_bindgen]
pub fn editor_part(from: u32, to: u32) -> String {
    let part = EDITOR.with(|e| {
        let e = e.borrow();
        let t = &e.shown.text;
        e.shown.slice(char_pos(t, from.min(to)), char_pos(t, from.max(to)))
    });
    let text = part.text.clone();
    derive(part);
    text
}

/// The UTF-16 place in the editor's text of running place `r`.
#[wasm_bindgen]
pub fn editor_running_place(r: u32) -> u32 {
    EDITOR.with(|e| {
        let running: String = e.borrow().shown.to_running().chars().take(r as usize).collect();
        Shown::from_running(&running).text.encode_utf16().count() as u32
    })
}

/// The Find and Replace fields: the message shown about one (empty when nothing; `replace` for the replace
/// field), a field as running text, and a remembered text as the field shows it.
#[wasm_bindgen]
pub fn find_field_problem(field: &str, replace: bool) -> String {
    bc_core::find::field_problem(field, replace).unwrap_or_default()
}

#[wasm_bindgen]
pub fn find_field_to_running(field: &str) -> String {
    bc_core::find::field_to_running(field)
}

#[wasm_bindgen]
pub fn find_running_to_field(running: &str, codes: bool) -> String {
    bc_core::find::running_to_field(running, codes)
}

/// The style name of a running text that is one whole style start or end code, else empty.
#[wasm_bindgen]
pub fn find_style_code_name(running: &str) -> String {
    bc_core::find::style_code_name(running).unwrap_or_default()
}

/// The editor takes a document's running text (codes marked 0x1C ... 0x1F, as a document file keeps them); answers
/// the text as the editor shows it.
#[wasm_bindgen]
pub fn editor_load(running: &str) -> String {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        e.shown = Shown::from_running(running);
        e.history = History::default();
        e.stepped = e.shown.clone();
        e.alias = None;
        e.derived.clear();
        e.shown.text.clone()
    })
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    // The page's function for the end of the core (ui-web/app.js); `catch`, as a page without it is no reason to fail
    // a second time.
    #[wasm_bindgen(js_namespace = globalThis, js_name = brailleCraftStopped, catch)]
    fn page_stopped(report: &str) -> Result<(), JsValue>;
}

/// Has a panic tell the page (plan line B48): the module cannot go on after one. The page calls it for the core, not for
/// the copy of the module that reads PDF files, whose panics on damaged files are answers (ui-web/app.js, pdfReader).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn watch_for_crash(build: &str) {
    let heading = bc_core::crash::heading(env!("CARGO_PKG_VERSION"), build, "web");
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map(|l| l.to_string()).unwrap_or_default();
        let message = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned());
        let _ = page_stopped(&format!("{heading}Error: {}\nAt: {place}\n", message.unwrap_or_default()));
    }));
}

/// The text import_pdf read, through the PDF recipe, with the settings import_docx takes.
#[wasm_bindgen]
pub fn import_pdf_text(text: &str, options: &str, unknown: u8) -> Result<Imported, JsError> {
    let opt: bc_core::word::Options = serde_json::from_str(options).map_err(error)?;
    let got = bc_core::import_chain::run(text.as_bytes(), &bc_core::import_chain::Recipe::Pdf(opt, unknown), &Fetched);
    Ok(imported_of(got))
}

/// A PDF read (bc_core::pdf_import, the PDF front end) as JSON: `text`, what import_pdf_text takes, and
/// `notice`, what to tell the user about its scanned pages (or null). `styles` are the style names of the document it
/// goes into, one per line; `options` the importer's options as JSON of bc_core::pdf_import::PdfOptions (Global, PDF
/// Importer), empty for the defaults. `words` are the scanned pages' words the text recognition module read, as JSON
/// {"<page>": [[text, [x0, y0, x1, y1]], ...] or "<why it could not be read>"}, empty when there are none.
#[wasm_bindgen]
pub fn import_pdf(bytes: &[u8], styles: &str, options: &str, words: &str) -> Result<String, JsError> {
    let styles: Vec<String> = styles.lines().map(str::to_string).collect();
    let options = pdf_options(options)?;
    let mut read: std::collections::HashMap<String, serde_json::Value> = if words.trim().is_empty() { Default::default() } else { serde_json::from_str(words).map_err(error)? };
    let mut reader = |page: usize| -> Result<Vec<bc_core::pdf_import::ocr::Word>, String> {
        match read.remove(&page.to_string()) {
            Some(serde_json::Value::String(why)) => Err(why),
            Some(v) => serde_json::from_value(v).map_err(|e| e.to_string()),
            None => Err("its module could not be loaded.".into()),
        }
    };
    let got = bc_core::pdf_import::import_with(bytes, &options, &styles, Some(&mut reader), &mut |_, _| true).map_err(error)?;
    Ok(serde_json::json!({"text": got.text, "notice": got.ocr.notice()}).to_string())
}

fn pdf_options(options: &str) -> Result<bc_core::pdf_import::PdfOptions, JsError> {
    if options.trim().is_empty() {
        Ok(Default::default())
    } else {
        serde_json::from_str(options).map_err(error)
    }
}

/// The scanned pages of a PDF (0-based), as JSON: the pages the page reads with the text recognition module (fetched
/// only when there are some) before `import_pdf`.
#[wasm_bindgen]
pub fn pdf_scanned_pages(bytes: &[u8], options: &str) -> Result<String, JsError> {
    Ok(serde_json::to_string(&bc_core::pdf_import::scanned_page_list(bytes, &pdf_options(options)?)).map_err(error)?)
}

/// The editor takes text with no codes (a text or braille file, a new document).
#[wasm_bindgen]
pub fn editor_load_plain(text: &str) {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        e.shown = Shown::plain(text);
        e.history = History::default();
        e.stepped = e.shown.clone();
        e.alias = None;
        e.derived.clear();
    })
}

/// The editor's text became `text` (an edit): its codes follow it (bc_core::doctext::after_edit). Answers what is
/// left of codes the edit broke, as UTF-16 [from, to] pairs, last first: they are taken out, since a code goes as a
/// whole.
#[wasm_bindgen]
pub fn editor_edit(text: &str) -> Vec<u32> {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        if e.shown.text == text {
            return Vec::new();
        }
        let edited = bc_core::doctext::after_edit(&e.shown, text, &e.known);
        e.shown = edited.shown;
        e.alias = None;
        e.derived.clear();
        if let Some(r) = edited.removed {
            remember(&mut e, r);
        }
        edited.remains.iter().flat_map(|&(s, t)| [utf16_pos(text, s), utf16_pos(text, t)]).collect()
    })
}

/// What the editor's text became since its last step is a step of Edit, Undo (bc_core::undo), when it differs. `kind`
/// is "typed", "composed" (an input method's text put in place of what it put in), "backspace" or, for anything else,
/// empty; `caret` and `anchor` the places before the change, and `now` the caret after it (UTF-16, -1 when not
/// known). `styles` is the document's style list before it (DocumentFile styles_json) when that changed too, else
/// empty.
#[wasm_bindgen]
pub fn editor_step(kind: &str, caret: i32, anchor: i32, now: i32, styles: &str) {
    EDITOR.with(|e| {
        let e = &mut *e.borrow_mut();
        let kind = match kind {
            "typed" => Kind::Typed,
            "composed" => Kind::Composed,
            "backspace" => Kind::Backspace,
            _ => Kind::Other,
        };
        let one = (kind != Kind::Other && now >= 0)
            .then(|| bc_core::doctext::change_at_caret(&e.stepped, &e.shown, char_pos(&e.shown.text, now as u32)))
            .flatten();
        let mut hunks = one.map_or_else(|| e.stepped.changes_to(&e.shown), |h| vec![h]);
        hunks.retain(|h| h.len > 0 || !h.put.text.is_empty());
        // Where the caret was is not known: at the end of what was taken out, or of the selection it was.
        let end = hunks.last().map_or(0, |h| h.at + h.len);
        let start = if kind == Kind::Backspace { end } else { hunks.first().map_or(0, |h| h.at) };
        let place = |p: i32, other: usize| if p >= 0 { char_pos(&e.stepped.text, p as u32) } else { other };
        let (caret, anchor) = (place(caret, end), place(anchor, start));
        let changes = if hunks.is_empty() {
            Vec::new()
        } else {
            let (now, back) = e.stepped.splice(&hunks);
            e.stepped = now;
            vec![back]
        };
        match serde_json::from_str::<Styles>(styles) {
            Ok(before) => {
                e.history.begin(caret, anchor);
                e.history.record(kind, changes, caret, anchor);
                e.history.record_styles(before, caret, anchor);
                e.history.end();
            }
            Err(_) => e.history.record(kind, changes, caret, anchor),
        }
    })
}

/// A key that moved the caret, or a command: what is typed next is a step of its own.
#[wasm_bindgen]
pub fn editor_run_ends() {
    EDITOR.with(|e| e.borrow_mut().history.close())
}

/// Whether there is something to undo (or, with `redo`, to redo).
#[wasm_bindgen]
pub fn editor_can_undo(redo: bool) -> bool {
    EDITOR.with(|e| {
        let h = &e.borrow().history;
        if redo { h.can_redo() } else { h.can_undo() }
    })
}

/// Edit, Undo (or Redo with `redo`): the last step taken back, the caret and anchor being where given and `styles` the
/// document's style list (styles_json, empty when it has none). Answers JSON: "from", "to" and "text", the UTF-16
/// stretch of the text to replace and what goes there (left out when only the styles changed), "caret" and "anchor",
/// and "styles", the style list when it changed; an empty string when there is no step.
#[wasm_bindgen]
pub fn editor_undo(redo: bool, caret: u32, anchor: u32, styles: &str) -> String {
    EDITOR.with(|e| {
        let e = &mut *e.borrow_mut();
        let mut list: Styles = serde_json::from_str(styles).unwrap_or_default();
        let before = list.clone();
        let old = e.shown.text.clone();
        let (caret, anchor) = (char_pos(&old, caret), char_pos(&old, anchor));
        let Some(((caret, anchor), stretch)) = e.history.turn_text(redo, &mut e.shown, &mut list, caret, anchor) else { return String::new() };
        e.stepped = e.shown.clone();
        e.alias = None;
        e.derived.clear();
        let new = &e.shown.text;
        let mut out = serde_json::json!({ "caret": utf16_pos(new, caret), "anchor": utf16_pos(new, anchor) });
        if let Some((from, old_to, new_to)) = stretch {
            out["from"] = utf16_pos(&old, from).into();
            out["to"] = utf16_pos(&old, old_to).into();
            out["text"] = new.chars().skip(from).take(new_to - from).collect::<String>().into();
        }
        if list != before {
            out["styles"] = serde_json::to_string(&list).unwrap_or_default().into();
        }
        out.to_string()
    })
}

/// The braille document put aside under `slot` (the active one when it is negative) shown in another encoding, cell
/// for cell: its text and what its steps hold. `from` and `to` as `convert_braille` takes them. Answers its text.
#[wasm_bindgen]
pub fn editor_change_encoding(slot: i32, from: &str, to: &str) -> Result<String, JsError> {
    let from: Vec<String> = serde_json::from_str(from).map_err(error)?;
    let to: Vec<String> = serde_json::from_str(to).map_err(error)?;
    let change = |t: &mut Tracker| {
        t.shown = convert_cells(&t.shown, &from, &to);
        t.stepped = t.shown.clone();
        t.history.change_texts(|s| convert_cells(s, &from, &to));
        t.alias = None;
        t.derived.clear();
        t.shown.text.clone()
    };
    Ok(match u32::try_from(slot) {
        Ok(slot) => PARKED.with(|p| p.borrow_mut().get_mut(&slot).map(change)).unwrap_or_default(),
        Err(_) => EDITOR.with(|e| change(&mut e.borrow_mut())),
    })
}

/// Text put in at UTF-16 position `at` from running text (an inserted file): `shown` is what the editor got (the
/// running text's editor form, converted cell for cell for a braille display), and the running text's codes become
/// codes at the same places. Nothing is marked when the editor does not hold `shown` there.
#[wasm_bindgen]
pub fn editor_mark_running(at: u32, running: &str, shown: &str) {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let from = char_pos(&e.shown.text, at);
        let put = Shown::from_running(running);
        let len = shown.chars().count();
        if put.text.chars().count() != len || e.shown.text.chars().skip(from).take(len).ne(shown.chars()) {
            return;
        }
        let codes: Vec<(usize, usize)> = put.codes.iter().map(|c| (c.0 + from, c.1 + from)).collect();
        let inner: Vec<(usize, usize)> = put.inner.iter().map(|c| (c.0 + from, c.1 + from)).collect();
        e.shown.codes.extend(codes);
        e.shown.inner.extend(inner);
        e.shown.codes.sort_unstable();
        e.shown.codes.dedup();
        e.shown.inner.sort_unstable();
        e.shown.inner.dedup();
        e.alias = None;
        e.derived.clear();
    })
}

/// The text the program put in at UTF-16 position `at` (editor form, `marked`: its bracketed runs are codes) is
/// known as codes; the editor's text already holds it.
#[wasm_bindgen]
pub fn editor_mark(at: u32, marked: &str) {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let from = char_pos(&e.shown.text, at);
        let put = Shown::marked(marked);
        let len = put.text.chars().count();
        if e.shown.text.chars().skip(from).take(len).ne(put.text.chars()) {
            return;
        }
        let codes: Vec<(usize, usize)> = put.codes.iter().map(|c| (c.0 + from, c.1 + from)).collect();
        let inner: Vec<(usize, usize)> = put.inner.iter().map(|c| (c.0 + from, c.1 + from)).collect();
        e.shown.codes.extend(codes);
        e.shown.inner.extend(inner);
        e.shown.codes.sort_unstable();
        e.shown.codes.dedup();
        e.shown.inner.sort_unstable();
        e.shown.inner.dedup();
        e.alias = None;
        e.derived.clear();
    })
}

/// Code text the program puts in ("[p]", "[hds2]") as the editor shows it: a [p] or [l] code takes the editor's own
/// line break after it, as the desktop program's editor puts it in.
#[wasm_bindgen]
pub fn marked_text(codes: &str) -> String {
    Shown::marked(codes).text
}

thread_local! {
    /// What Cut or Copy last took: the text the clipboard got, and the same with its codes, which Paste puts in.
    static COPIED: std::cell::RefCell<Option<(String, Shown)>> = const { std::cell::RefCell::new(None) };
}

/// Copy or cut of UTF-16 `from` to `to`: the text for the clipboard, without its codes (bc_core::edit_rules). The part is
/// kept with its codes, so pasting that text brings them back.
#[wasm_bindgen]
pub fn editor_copy(from: u32, to: u32) -> String {
    let part = EDITOR.with(|e| {
        let e = e.borrow();
        bc_core::edit_rules::copied(&e.shown, char_pos(&e.shown.text, from), char_pos(&e.shown.text, to))
    });
    let plain = bc_core::edit_rules::plain_copy(&part);
    COPIED.with(|c| *c.borrow_mut() = Some((plain.clone(), part)));
    plain
}

/// The characters of an encoding's 64 cells, from what each is written as.
fn cell_chars(cells: &str) -> Option<[char; 64]> {
    let cells: Vec<String> = serde_json::from_str(cells).ok()?;
    (cells.len() >= 64).then(|| std::array::from_fn(|p| cells[p].chars().next().unwrap_or(' ')))
}

/// The clipboard's `text` as the editor gets it: what was last copied, with its codes, when it is that text; else
/// bc_core::edit_rules::pasted, with `cells` the shown encoding's for a braille document (empty for a print one). Its
/// codes are codes once the editor has it.
#[wasm_bindgen]
pub fn editor_paste(text: &str, cells: &str) -> String {
    let same = |t: &str| t.replace("\r\n", "\n") == text.replace("\r\n", "\n");
    let put = COPIED
        .with(|c| c.borrow().as_ref().filter(|c| same(&c.0)).map(|c| c.1.clone()))
        .unwrap_or_else(|| with_letter_map(|map| bc_core::edit_rules::pasted(text, cell_chars(cells).as_ref(), map)));
    let shown = put.text.clone();
    EDITOR.with(|e| remember(&mut e.borrow_mut(), put));
    shown
}

/// The files `text` needs when it is typed or pasted into a print document, for the page to fetch and hand in with
/// `import_add_file` first (all but the Japanese dictionary are among `import_file_names`): the files `han_text` reads, and the
/// character map for characters no saved document has a code for.
#[wasm_bindgen]
pub fn typed_file_names(text: &str, table: &str) -> Vec<String> {
    let mut names = Vec::new();
    if written_out(text, table) {
        let scripts = ["han-japanese.rules", "han-korean.rules", "han-pinyin.rules", "han-cantonese.rules", "han-zhuyin.rules"];
        names.extend(scripts.iter().chain([&bc_core::import_chain::HAN_SCRIPT]).map(|n| format!("rule-scripts/{n}")));
        if bc_core::import_chain::is_japanese(text, &typed_options(table)) {
            names.push(japanese_file());
        }
    }
    if text.chars().any(|c| !bc_core::import_chain::has_han(&c.to_string()) && bc_core::edit_rules::needs_map(&c.to_string())) {
        names.push(format!("unimap/{}", bc_core::import_chain::UNIMAP_TABLES[0]));
    }
    names
}

/// `f` with the character map, when the page has handed it in; it is read once and kept.
fn with_letter_map<R>(f: impl FnOnce(Option<&bc_core::unimap::UniMap>) -> R) -> R {
    use bc_core::import_chain::{Files, UNIMAP_TABLES};
    LETTER_MAP.with(|m| {
        let mut m = m.borrow_mut();
        if m.is_none() {
            let table = Fetched.scan_table(UNIMAP_TABLES[0]).ok();
            *m = table.map(|b| bc_core::unimap::UniMap::read(&[(UNIMAP_TABLES[0], &b)]));
        }
        f(m.as_ref())
    })
}

thread_local! {
    /// The Han rule script, made at the first Chinese character put in a document and kept.
    static HAN_SCRIPT: std::cell::RefCell<Option<bc_core::rule_script::RuleScript>> = const { std::cell::RefCell::new(None) };
    /// The character map, made at the first character that needs it and kept.
    static LETTER_MAP: std::cell::RefCell<Option<bc_core::unimap::UniMap>> = const { std::cell::RefCell::new(None) };
}

/// Whether text typed into a print document has something `han_text` writes out, by the document's print-to-braille
/// `table`.
#[wasm_bindgen]
pub fn written_out(text: &str, table: &str) -> bool {
    bc_core::import_chain::is_written_out(text, &typed_options(table))
}

fn typed_options(table: &str) -> bc_core::word::Options {
    bc_core::word::Options { forward_table: table.to_string(), ..bc_core::word::Options::default() }
}

/// Text typed or pasted into a print document with its Chinese characters written out as a file's are when it is
/// opened (bc_core::import_chain::han_written): `options` is the Word importer's settings as JSON (the Han script's
/// two settings and the document's print-to-braille table are read), `at` is the UTF-16 place in the editor's text it goes
/// in at. The text as it is while the rule files are not there.
#[wasm_bindgen]
pub fn han_text(text: &str, options: &str, at: u32) -> String {
    use bc_core::import_chain::{self, Files};
    let Ok(opt) = serde_json::from_str::<bc_core::word::Options>(options) else { return text.to_string() };
    if !import_chain::is_written_out(text, &opt) {
        return text.to_string();
    }
    let before = EDITOR.with(|e| {
        let doc = &e.borrow().shown;
        doc.char_before(char_pos(&doc.text, at))
    });
    HAN_SCRIPT.with(|s| {
        let mut s = s.borrow_mut();
        if s.is_none() {
            *s = Fetched.rule_script(import_chain::HAN_SCRIPT).ok();
        }
        match s.as_mut() {
            Some(script) => import_chain::han_written(text, &opt, script, before, &Fetched),
            None => text.to_string(),
        }
    })
}

/// Typed text as a document takes it: in a braille document (`cells`: the shown encoding's, else empty) a capital is its
/// cell's letter; in a print one a character that has no code in a saved document is written by the character map
/// (edit_rules::letter), when the page has handed it in (`typed_file_names`). Else it is "*". Its codes are codes once
/// the editor has it.
#[wasm_bindgen]
pub fn cell_text(text: &str, cells: &str) -> String {
    match cell_chars(cells) {
        Some(cells) => text.chars().map(|c| bc_core::internal::held(bc_core::edit_rules::cell_character(c, &cells))).collect(),
        None if !bc_core::edit_rules::needs_map(text) && !bc_core::edit_rules::WRITTEN.iter().any(|code| text.contains(code)) => text.to_string(),
        None => {
            let put = with_letter_map(|map| bc_core::edit_rules::letters(text, map));
            let shown = put.text.clone();
            EDITOR.with(|e| remember(&mut e.borrow_mut(), put));
            shown
        }
    }
}

/// What an editing key takes out of the editor's text, as UTF-16 places [from, to, ...] in order (bc_core::edit_rules):
/// the selection `from` to `to`, or with none, for `key` "back", "back-word", "forward" or "forward-word", what that key
/// deletes at the caret. The first number is the place the caret goes to, once they are out.
#[wasm_bindgen]
pub fn editor_taken(from: u32, to: u32, key: &str) -> Vec<u32> {
    use bc_core::edit_rules as rules;
    EDITOR.with(|e| {
        let doc = &e.borrow().shown;
        let (mut from, mut to) = (char_pos(&doc.text, from), char_pos(&doc.text, to));
        if from == to {
            match key {
                "back" | "back-word" => from = rules::back_to(doc, to, key == "back-word"),
                "forward" | "forward-word" => to = rules::on_to(doc, from, key == "forward-word"),
                _ => {}
            }
        }
        let from = rules::whole_codes(doc, from, to).0;
        let taken = rules::taken(doc, from, to);
        let before: usize = taken.iter().filter(|t| t.1 <= from).map(|t| t.1 - t.0).sum();
        // The caret's place is after what went before it, so it is counted in the text left there.
        let left: u32 = doc
            .text
            .chars()
            .enumerate()
            .take(from)
            .filter(|&(i, _)| before == 0 || !taken.iter().any(|t| t.0 <= i && i < t.1))
            .map(|(_, c)| c.len_utf16() as u32)
            .sum();
        std::iter::once(left).chain(taken.iter().flat_map(|&(s, e)| [utf16_pos(&doc.text, s), utf16_pos(&doc.text, e)])).collect()
    })
}

/// The editor's codes, as UTF-16 [from, to] pairs (Change Case leaves them as they are).
#[wasm_bindgen]
pub fn editor_codes() -> Vec<u32> {
    EDITOR.with(|e| {
        let e = e.borrow();
        utf16_pairs(&e.shown.text, &e.shown.codes)
    })
}

/// Edit, Change Case on the editor's UTF-16 range `from`..`to` (the word at the caret when they are equal), as the
/// desktop program: [range start, range end, then place and new character code for each letter that changes], all in
/// UTF-16 units; empty when nothing changes.
#[wasm_bindgen]
pub fn editor_change_case(from: u32, to: u32) -> Vec<u32> {
    EDITOR.with(|e| {
        let e = e.borrow();
        let t = &e.shown.text;
        let Some((s, end, changes)) = e.shown.change_case(char_pos(t, from), char_pos(t, to)) else { return Vec::new() };
        let mut out = vec![utf16_pos(t, s), utf16_pos(t, end)];
        for (p, c) in changes {
            out.push(utf16_pos(t, p));
            out.push(c as u32);
        }
        out
    })
}

/// Layout, Apply Last Style: the paragraph style ended last before UTF-16 position `at` in the editor, read from its
/// codes; empty when there is none.
#[wasm_bindgen]
pub fn editor_last_paragraph_style(at: u32) -> String {
    EDITOR.with(|e| {
        let e = e.borrow();
        e.shown.last_paragraph_style_before(char_pos(&e.shown.text, at)).unwrap_or_default()
    })
}

/// The editor's text in running form (codes marked 0x1C ... 0x1F), as a document file keeps it.
#[wasm_bindgen]
pub fn editor_running() -> String {
    EDITOR.with(|e| e.borrow().shown.to_running())
}

/// Document, Modify Style, Rename with "everywhere": the style's codes are renamed in the editor's text, where
/// codes are marked; text that only reads like the code is left as it is. Answers the new editor text.
#[wasm_bindgen]
pub fn editor_rename_style(old: &str, new: &str) -> String {
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let (o, c) = (bc_core::doctext::OPEN, bc_core::doctext::CLOSE);
        let running = e.shown.to_running().replace(&format!("{o}es~{old}{c}"), &format!("{o}es~{new}{c}")).replace(&format!("{o}ee~{old}{c}"), &format!("{o}ee~{new}{c}"));
        e.shown = Shown::from_running(&running);
        e.alias = None;
        e.derived.clear();
        e.shown.text.clone()
    })
}

// ------------------------------------------------------------------ spell check (spec 37)

thread_local! {
    static SPELLER: std::cell::RefCell<Option<bc_core::spelling::Speller>> = const { std::cell::RefCell::new(None) };
}

/// The spell checker takes the word list (tables/spelling/en.words, as fetched) and the user dictionary's text.
#[wasm_bindgen]
pub fn spelling_load(words: String, user: &str) {
    use bc_core::spelling::{Speller, UserWords, WordList};
    let s = Speller::new(WordList::parse(words), UserWords::parse(user));
    SPELLER.with(|p| *p.borrow_mut() = Some(s));
}

/// The first misspelled word in the editor's text from UTF-16 place `from` up to `to` (bc_core::spelling,
/// next_misspelling; the text is read in place): {"from", "to": its UTF-16 places, "text": the text there, "word":
/// the word as looked up}, or an empty text when there is none.
#[wasm_bindgen]
pub fn spelling_next(from: u32, to: u32) -> String {
    EDITOR.with(|e| {
        let e = e.borrow();
        let t = &e.shown.text;
        SPELLER.with(|p| {
            let p = p.borrow();
            let Some(f) = p.as_ref().and_then(|s| s.next_misspelling(t, &e.shown.codes, char_pos(t, from), char_pos(t, to))) else { return String::new() };
            let start = utf16_pos(t, f.start);
            let end = start + f.text.encode_utf16().count() as u32;
            serde_json::json!({ "from": start, "to": end, "text": f.text, "word": f.word }).to_string()
        })
    })
}

/// The suggestions for a misspelled word, in their order.
#[wasm_bindgen]
pub fn spelling_suggestions(word: &str) -> Vec<String> {
    SPELLER.with(|p| p.borrow().as_ref().map(|s| s.suggestions(word)).unwrap_or_default())
}

/// Ignore all (`session`) or Add to dictionary: the word goes in the user dictionary; answers the dictionary's text
/// to keep.
#[wasm_bindgen]
pub fn spelling_add(word: &str, session: bool) -> String {
    use bc_core::spelling::Flag;
    SPELLER.with(|p| {
        let mut p = p.borrow_mut();
        let Some(s) = p.as_mut() else { return String::new() };
        s.user.add(word, if session { Flag::Session } else { Flag::Accept });
        s.user.to_text()
    })
}

/// A translator made from one table source (a shipped .bmt file's text), and the same rules with the other scan tables
/// that documents name beside them.
#[wasm_bindgen]
pub struct Engine(Translator, std::cell::RefCell<std::collections::HashMap<String, std::rc::Rc<Translator>>>);

/// A translation: its text in running form (codes marked 0x1C ... 0x1F), for the editor to take with its codes
/// (`editor_load`), and the place in it (UTF-16, as the editor shows it) of the caret given.
#[wasm_bindgen]
pub struct Translation {
    running: String,
    caret: u32,
}

#[wasm_bindgen]
impl Translation {
    #[wasm_bindgen(getter)]
    pub fn running(&self) -> String {
        self.running.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn caret(&self) -> u32 {
        self.caret
    }
}

#[wasm_bindgen]
impl Engine {
    #[wasm_bindgen(constructor)]
    pub fn new(source: &str) -> Result<Engine, JsError> {
        Translator::from_source(source).map(|t| Engine(t, Default::default())).map_err(error)
    }

    /// Translates a text (codes written in square brackets, as the editor shows them), giving the result in the
    /// same form: codes in brackets, a line break after each new-line and paragraph code.
    pub fn translate(&self, text: &str) -> Result<String, JsError> {
        self.0.translate(&shown_of(text).to_running()).map(|out| Shown::from_running(&out).text).map_err(error)
    }

    /// Translates a document's text (editor form) as the desktop program does, read through the scan table named
    /// `scan` (the rules' own when there is none of that name): the document's initial codes in force from the start,
    /// its styles looked up by the engine, and the language switches of the table list, from the tables the list has
    /// loaded (`LanguageList::add_table`); a table asked for and not loaded is given by `LanguageList::missing`, to be
    /// loaded before translating again. `caret` is a place of `text` to be followed.
    pub fn translate_document(&self, text: &str, doc: &Document, scan: &str, list: &LanguageList, braille_document: bool, caret: Option<u32>) -> Result<Translation, JsError> {
        let caret = caret.map(|c| char_pos(text, c));
        let languages = languages_of(list, braille_document);
        let (out, at) = self.through(scan).translate_document(&shown_of(text), caret, &style_table(&doc.0), Some(&languages)).map_err(error)?;
        Ok(Translation { caret: utf16_pos(&out.text, at), running: out.to_running() })
    }

    /// The translated line `line` was last moved to, as running text; `cells` and `na` are the 64 cells of the shown
    /// braille encoding and of North American (JSON lists; empty when no change is needed), for a braille document.
    #[allow(clippy::too_many_arguments)]
    pub fn translated_line(&self, line: &mut TranslatedLine, doc: &Document, scan: &str, list: &LanguageList, braille_document: bool, cells: &str, na: &str) -> Result<String, JsError> {
        let change: Option<(Vec<String>, Vec<String>)> = match cells {
            "" => None,
            _ => Some((serde_json::from_str(cells).map_err(error)?, serde_json::from_str(na).map_err(error)?)),
        };
        let read = |s: &Shown| change.as_ref().map_or_else(|| s.clone(), |(from, to)| convert_cells(s, from, to));
        let (translator, styles, languages) = (self.through(scan), style_table(&doc.0), languages_of(list, braille_document));
        let t = bc_core::translated_line::Translation { translator: &translator, styles: &styles, languages: Some(&languages), read: &read };
        let shown = EDITOR.with(|e| e.borrow().shown.clone());
        match (line.row, &line.line) {
            (Some((from, to)), _) => t.coded_row(&shown, from, to, &mut line.memory),
            (None, Some(l)) => t.page_line(&shown, l, &mut line.memory),
            (None, None) => Ok(String::new()),
        }
        .map_err(error)
        // With a table still to be loaded the line is to be read again from its start.
        .inspect(|_| {
            if list.1.borrow().any_missing() {
                line.memory = Default::default();
            }
        })
    }
}

impl Engine {
    fn through(&self, scan: &str) -> std::rc::Rc<Translator> {
        self.1.borrow_mut().entry(scan.to_lowercase()).or_insert_with_key(|name| std::rc::Rc::new(self.0.with_scan_named(name))).clone()
    }
}

fn languages_of(list: &LanguageList, braille_document: bool) -> Languages {
    let mut languages = Languages::from_list(&list.0, LanguageSource::Loaded(list.1.clone()));
    languages.print_document = !braille_document;
    languages
}

/// A document's styles as the engine looks them up (the desktop program's own).
fn style_table(doc: &DxDocument) -> bc_core::engine::StyleTable {
    let bytes = |t: &str| -> Vec<u8> {
        t.chars()
            .filter(|&c| (c as u32) < 256)
            .map(|c| match c {
                bc_core::doctext::OPEN => 0x1c,
                bc_core::doctext::CLOSE => 0x1f,
                c => c as u8,
            })
            .collect()
    };
    bc_core::engine::StyleTable::new(doc.styles.iter().map(|s| (s.0.clone(), bytes(&s.1), bytes(&s.2))).collect())
}

/// The initial codes with every grade code taken out and `code` put at their end (Document, Learning Tables).
#[wasm_bindgen]
pub fn regrade(initial: &str, code: &str) -> String {
    bc_core::table_list::regrade(initial, code)
}

/// The translation table sets by language (tables/languages.tsv), for Document, Translation Tables and Learning
/// Tables.
#[wasm_bindgen]
pub struct LanguageList(bc_core::table_list::TableList, std::rc::Rc<std::cell::RefCell<bc_core::engine::LoadedTables>>);

#[wasm_bindgen]
impl LanguageList {
    #[wasm_bindgen(constructor)]
    pub fn new(text: &str) -> Result<LanguageList, JsError> {
        bc_core::table_list::TableList::parse(text).map(|l| LanguageList(l, Default::default())).map_err(|e| JsError::new(&e))
    }

    /// The region bit of a region item of Document, Translation Tables (0 Western Hemisphere to 4 Pacific); all
    /// regions for any other.
    pub fn region_bit(item: usize) -> u32 {
        if item < 5 {
            bc_core::table_list::TableList::region_bit(item)
        } else {
            bc_core::table_list::ALL_REGIONS
        }
    }

    /// The regions a template belongs to, for File, New's region filter: those of the language whose tables include
    /// the template's table `code` (the index's first column, the table its documents name); every region for a
    /// template whose table no language lists, as the desktop program lists one.
    pub fn template_regions(&self, code: &str) -> u32 {
        let code = code.trim().to_lowercase();
        self.0
            .entries
            .iter()
            .find(|e| e.tables.iter().any(|t| t.eq_ignore_ascii_case(&code)))
            .map_or(bc_core::table_list::ALL_REGIONS, |e| e.regions)
    }

    /// What the two menus show for a document with `tables` and `initial` codes, as the desktop program fills them,
    /// as JSON: "languages" [[entry, name]...] listed for `region` (and the document's own), "active" its entry (or
    /// null), "courses" the names of its language's learning courses, "hasSteps", and "checked" the item to mark in
    /// Learning Tables: a course number, or 2801 (Uncontracted, when the initial codes hold a grade 1 code) or 2802.
    pub fn menus(&self, region: u32, tables: Vec<String>, initial: &str) -> String {
        let l = &self.0;
        let used = <[String; 4]>::try_from(tables).ok().and_then(|t| l.entry_for(&t));
        let languages: Vec<(usize, &str)> = l.listed(region, |e| used.map(|u| u.0) == Some(e)).into_iter().map(|e| (e, l.entries[e].name.as_str())).collect();
        let (courses, has_steps, step) = match used {
            Some((entry, step)) => (l.courses(entry), !l.entries[entry].steps.is_empty(), step),
            None => (Vec::new(), false, None),
        };
        let checked = match step.and_then(|s| courses.iter().position(|c| c.steps.contains(&s))) {
            Some(c) => serde_json::json!(c),
            None if initial.contains("[g1") => serde_json::json!(2801),
            None => serde_json::json!(2802),
        };
        let names: Vec<&str> = courses.iter().map(|c| c.name.as_str()).collect();
        serde_json::json!({"languages": languages, "active": used.map(|u| u.0), "courses": names, "hasSteps": has_steps, "checked": checked})
            .to_string()
    }

    /// Loads the tables a rules table code is recreated as (a shipped .bmt file's text), for language switches: the
    /// rule table and the scan table the switched-to text is read through.
    pub fn add_table(&self, code: &str, source: &str) -> Result<(), JsError> {
        let t = Translator::from_source(source).map_err(error)?;
        self.1.borrow_mut().add(code, t.rules(), t.scan_table().clone());
        Ok(())
    }

    /// Notes that a rules table code has no table here; a switch to it stays on the current table.
    pub fn add_absent(&self, code: &str) {
        self.1.borrow_mut().add_absent(code);
    }

    /// The rules table codes language switches asked for, since the last call, that are not loaded.
    pub fn missing(&self) -> Vec<String> {
        self.1.borrow_mut().take_missing()
    }

    /// The eBraille language and braille system of the entry a document with `tables` belongs to, as JSON
    /// ["eng-Brai", "EBAE grade2"], each null when the entry sets none.
    pub fn ebraille_defaults(&self, tables: Vec<String>) -> String {
        let l = &self.0;
        let entry = <[String; 4]>::try_from(tables).ok().and_then(|t| l.entry_for(&t)).map(|(e, _)| &l.entries[e]);
        serde_json::json!([entry.and_then(|e| e.ebraille_language()), entry.and_then(|e| e.ebraille_system())]).to_string()
    }

    /// Gives a document just opened the companions its first table has in the list, whatever its file names beside it;
    /// whether the list has its first table.
    pub fn settle(&self, doc: &mut Document) -> bool {
        self.0.settled(&doc.0.tables).map(|t| doc.0.tables = t).is_some()
    }

    /// The four tables of entry `entry`.
    pub fn tables(&self, entry: usize) -> Vec<String> {
        self.0.entries.get(entry).map(|e| e.tables.to_vec()).unwrap_or_default()
    }

    /// The name of every language entry, in the list's order (the choice of another table for a document whose own
    /// table this copy does not have).
    pub fn entry_names(&self) -> Vec<String> {
        self.0.entries.iter().map(|e| e.name.clone()).collect()
    }

    /// The learning steps of course `course` of the language of a document with `tables`, as JSON: "names",
    /// "tables" (each step's print-to-braille rules table) and "selected" (the step the document uses, else the
    /// first), for dialog 1052; empty when there is no such course.
    pub fn steps(&self, tables: Vec<String>, course: usize) -> String {
        let l = &self.0;
        let Some((entry, step)) = <[String; 4]>::try_from(tables).ok().and_then(|t| l.entry_for(&t)) else { return String::new() };
        let courses = l.courses(entry);
        let Some(c) = courses.get(course) else { return String::new() };
        let e = &l.entries[entry];
        let names: Vec<&str> = c.steps.iter().map(|&s| e.steps[s].name.as_str()).collect();
        let step_tables: Vec<&str> = c.steps.iter().map(|&s| e.steps[s].table.as_str()).collect();
        let selected = step.and_then(|s| c.steps.iter().position(|&x| x == s)).unwrap_or(0);
        serde_json::json!({"names": names, "tables": step_tables, "selected": selected, "language": e.tables}).to_string()
    }
}

/// A print or braille document file (.dxp, .dxb), as the web interface shows it.
#[wasm_bindgen]
pub struct Document(DxDocument);

#[wasm_bindgen]
impl Document {
    /// Gives a document opened with an older table's name the table that took its place; true when it had one.
    pub fn take_newer_tables(&mut self) -> bool {
        self.0.take_newer_tables()
    }

    /// True for a braille document, false for a print document.
    #[wasm_bindgen(getter)]
    pub fn braille(&self) -> bool {
        self.0.kind == DocumentKind::Braille
    }

    /// The text as the editor shows it: codes in square brackets.
    #[wasm_bindgen(getter)]
    pub fn text(&self) -> String {
        Shown::from_running(&self.0.text).text
    }

    /// The text in running form (codes marked 0x1C ... 0x1F), for the editor to take with its codes.
    #[wasm_bindgen(getter)]
    pub fn running(&self) -> String {
        self.0.text.clone()
    }

    /// The four table names: print to braille, its scan table, braille to print, its scan table.
    #[wasm_bindgen(getter)]
    pub fn tables(&self) -> Vec<String> {
        self.0.tables.to_vec()
    }

    /// The names of the document's styles, in its order.
    #[wasm_bindgen(getter)]
    pub fn style_names(&self) -> Vec<String> {
        self.0.styles.iter().map(|s| s.0.clone()).collect()
    }

    /// The document's style list, as Edit, Undo keeps it (`editor_step`, `editor_undo`), and set again.
    #[wasm_bindgen(getter)]
    pub fn styles_json(&self) -> String {
        serde_json::to_string(&self.0.styles).unwrap_or_default()
    }

    #[wasm_bindgen(setter)]
    pub fn set_styles_json(&mut self, styles: &str) {
        if let Ok(s) = serde_json::from_str(styles) {
            self.0.styles = s;
        }
    }

    /// Whether the document's translated line shows, as the file keeps it.
    #[wasm_bindgen(getter)]
    pub fn translated_line(&self) -> bool {
        self.0.translated_line
    }

    /// The view font the file was saved in (+30), as the file keeps it.
    #[wasm_bindgen(getter)]
    pub fn view_font(&self) -> u16 {
        self.0.view_font
    }

    /// The same as `set_view` takes it (0 to 2); -1 when the file holds no valid one.
    #[wasm_bindgen(getter)]
    pub fn font(&self) -> i32 {
        dxfile::view_font_id(self.0.view_font).map_or(-1, |id| i32::from(id) - 1201)
    }

    /// Whether six-key entry was on when the document was saved, for either kind of document, as the file keeps it.
    #[wasm_bindgen(getter)]
    pub fn six_key(&self) -> bool {
        self.0.six_key
    }

    /// Whether the document was saved in the coded view.
    #[wasm_bindgen(getter)]
    pub fn coded_view(&self) -> bool {
        self.0.coded_view
    }

    /// The document's hyphenation table by its number, 0 to 4 (Document, Hyphen Table); any other is Dashes and Hyphens.
    #[wasm_bindgen(getter)]
    pub fn hyphenation(&self) -> u16 {
        if self.0.hyphenation > 4 { 2 } else { self.0.hyphenation }
    }

    #[wasm_bindgen(setter)]
    pub fn set_hyphenation(&mut self, table: u16) {
        self.0.hyphenation = table;
    }

    /// The view the document is saved with: its translated line, six-key entry, coded view and view font (0 print, 1
    /// braille, 2 SimBraille).
    pub fn set_view(&mut self, translated_line: bool, six_key: bool, codes: bool, font: u16) {
        self.0.translated_line = translated_line;
        self.0.six_key = six_key;
        self.0.coded_view = codes;
        self.0.view_font = 1201 + font.min(2);
    }

    /// The document's eBraille metadata as the file keeps it (its version 2 section's ebraille/package.opf), as
    /// JSON of bc_core::ebraille::Metadata; empty when the file holds none.
    #[wasm_bindgen(getter)]
    pub fn ebraille_metadata(&self) -> String {
        self.0.ebraille.as_deref().map(|t| serde_json::to_string(&bc_core::ebraille::metadata_from_opf(t)).unwrap_or_default()).unwrap_or_default()
    }

    /// The eBraille metadata the document is saved with (JSON of bc_core::ebraille::Metadata; empty or empty
    /// metadata for none), kept in the file's version 2 section.
    pub fn set_ebraille(&mut self, meta: &str) -> Result<(), JsError> {
        let meta: bc_core::ebraille::Metadata = if meta.trim().is_empty() { Default::default() } else { serde_json::from_str(meta).map_err(error)? };
        self.0.ebraille = (meta != bc_core::ebraille::Metadata::default()).then(|| bc_core::ebraille::opf_text(&meta));
        Ok(())
    }

    /// A style dialog's list for Show choice `show` (bc_core::doctext::style_list): the style names in list order,
    /// those the choice lets through; a style is in use when the editor's text has a start or end code of it.
    pub fn style_list(&self, show: u32) -> Vec<String> {
        let styles: Vec<(String, String)> = self.0.styles.iter().map(|s| (s.0.clone(), s.1.clone())).collect();
        let running = EDITOR.with(|e| e.borrow().shown.to_running());
        let in_use = bc_core::doctext::styles_in_use(&running);
        bc_core::doctext::style_list(&styles, show as usize, &in_use)
    }

    /// Add Style's basis item `k` (0 "(No Style)") with Show choice `show`: the name of the style whose codes it puts
    /// in the code fields (bc_core::doctext::basis_style), empty for none.
    pub fn basis_style(&self, k: u32, show: u32) -> String {
        let names = self.style_names();
        bc_core::doctext::basis_style(&names, &self.style_list(show), k as usize).unwrap_or_default()
    }

    /// Whether the document has a style named `name`, case ignored (Add Style then asks to replace it).
    pub fn has_style(&self, name: &str) -> bool {
        bc_core::doctext::style_index_ignoring_case(&self.style_names(), name).is_some()
    }

    /// The codes in force from the start of the document, in brackets: the beginning codes of its style named
    /// "initial" (case ignored), as a template gives them and Document, Learning Tables changes them (spec 05
    /// section A10); empty when the document has no such style.
    #[wasm_bindgen(getter)]
    pub fn initial_codes(&self) -> String {
        self.0.styles.iter().find(|s| s.0.eq_ignore_ascii_case("initial")).map(|s| Shown::from_running(&s.1).text).unwrap_or_default()
    }

    /// Puts `codes` (in brackets) as the beginning codes of the document's "initial" style, adding the style at the
    /// end of its list when it has none.
    pub fn set_initial_codes(&mut self, codes: &str) {
        let begin = Shown::marked(codes).to_running();
        match self.0.styles.iter_mut().find(|s| s.0.eq_ignore_ascii_case("initial")) {
            Some(s) => s.1 = begin,
            None => self.0.styles.push(("initial".to_string(), begin, String::new())),
        }
    }

    /// The editor place of the caret where the document was saved (settings +22, spec 05 section A10).
    #[wasm_bindgen(getter)]
    pub fn caret(&self) -> u32 {
        Shown::shown_place(&self.0.text, self.0.caret as usize) as u32
    }

    /// The name of the document's embosser setup, empty for none.
    #[wasm_bindgen(getter)]
    pub fn embosser(&self) -> String {
        self.0.embosser.clone()
    }

    /// The file's bytes with `text` (editor form) in place of the document's text; everything else as read.
    pub fn save(&self, text: &str) -> Vec<u8> {
        let doc = DxDocument { text: shown_of(text).to_running(), ..self.0.clone() };
        dxfile::write(&doc)
    }

    /// The document's embosser page layout as the file keeps it (spec 25 section 10), as JSON
    /// {"layout": {form, top_margin, binding, interpoint, banner, interline, double_size}, "cells", "lines",
    /// "double_size"} (the last the DoubleSizePrint byte, +11, which the layout carries as a flag for the form
    /// check); empty when the file holds none.
    #[wasm_bindgen(getter)]
    pub fn embosser_layout(&self) -> String {
        let Some(l) = &self.0.layout else { return String::new() };
        let layout = Layout {
            form: l.form.clone(),
            top_margin: u32::from(l.top_margin),
            binding: u32::from(l.binding),
            interpoint: l.interpoint,
            banner: l.banner != 0,
            interline: u32::from(l.interline),
            double_size: l.double_size != 0,
        };
        let (cells, lines, double_size) = (l.cells, l.lines, l.double_size);
        serde_json::json!({"layout": layout, "cells": cells, "lines": lines, "double_size": double_size}).to_string()
    }

    /// The document's Printer Setup page size as the file keeps it, [lines per page, characters per line], for
    /// either kind of document; the Global, Printer Setup page size (`lines`, `chars`) when the file holds none
    /// (spec A16.2, A16.4 unknown 6).
    pub fn print_page(&self, lines: u32, chars: u32) -> Vec<u32> {
        let (l, c) = dxfile::print_page_or(self.0.print_page, (lines, chars));
        vec![l, c]
    }

    /// As `save`, with the document's embosser setup name and page layout (JSON as `embosser_layout` gives it, the
    /// layout written only when it names a form), as the desktop program saves them.
    pub fn save_with(&self, text: &str, embosser: &str, layout: &str, cells: u32, lines: u32) -> Result<Vec<u8>, JsError> {
        let (print_lines, print_chars) = (u32::from(self.0.print_page.0), u32::from(self.0.print_page.1));
        self.save_version(text, embosser, layout, cells, lines, 1, cells, lines, 0, print_lines, print_chars, print_lines != 0 && print_chars != 0)
    }

    /// As `save_with`, in file format `version`: 1, or 0 for the older format, which names the print-to-braille
    /// tables by their older names where they have them and their code is in the document's initial codes
    /// (spec 04d-C, A15.1). `cells` and `lines` are the document's page; `emb_cells` and `emb_lines` a print
    /// document's embosser page; `caret` the editor's caret, kept in the file (settings +22); `print_lines` and
    /// `print_chars` a braille document's own Printer Setup page (settings +129 and +131, spec A16.2).
    #[allow(clippy::too_many_arguments)]
    pub fn save_version(
        &self,
        text: &str,
        embosser: &str,
        layout: &str,
        cells: u32,
        lines: u32,
        version: u16,
        emb_cells: u32,
        emb_lines: u32,
        caret: u32,
        print_lines: u32,
        print_chars: u32,
        own_print_page: bool,
    ) -> Result<Vec<u8>, JsError> {
        let tables = if version == 0 {
            let initial = self.initial_codes();
            dxfile::older_table_names(&self.0.tables, |code| dxfile::codes_hold(&initial, code))
        } else {
            self.0.tables.clone()
        };
        let shown = shown_of(text);
        let place = shown.running_place(caret as usize).min(u32::MAX as usize) as u32;
        let mut doc = DxDocument { text: shown.to_running(), embosser: embosser.to_string(), version, tables, caret: place, ..self.0.clone() };
        let short = |n: u32| n.min(u32::from(u16::MAX)) as u16;
        // A braille document's cells and lines are its embosser page, and its Printer Setup page is given apart; a
        // print document's are its Printer Setup page (settings +129 and +131), and its embosser page is given apart.
        let braille = self.0.kind == DocumentKind::Braille;
        // None (0, 0) for a document never given one (`own_print_page`): it follows Global, Printer Setup where it is
        // opened, as the reference's does.
        doc.print_page = match (own_print_page, braille) {
            (false, _) => (0, 0),
            (true, true) => (short(print_lines), short(print_chars)),
            (true, false) => (short(lines), short(cells)),
        };
        let (emb_lines, emb_cells) = if braille { (short(lines), short(cells)) } else { (short(emb_lines), short(emb_cells)) };
        if !layout.is_empty() {
            let l: Layout = serde_json::from_str(layout).map_err(error)?;
            if !l.form.is_empty() {
                doc.layout = Some(dxfile::DxLayout {
                    lines: emb_lines,
                    top_margin: short(l.top_margin),
                    cells: emb_cells,
                    binding: short(l.binding),
                    interpoint: l.interpoint,
                    banner: u8::from(l.banner),
                    interline: l.interline.min(2) as u8,
                    double_size: self.0.settings.get(108 + 11).copied().unwrap_or(0),
                    form: l.form,
                });
            }
        }
        Ok(dxfile::write(&doc))
    }

    /// Save As refreshable braille (.lbf): `text` (editor form) with the document's styles (bc_core::lbf).
    /// Save As eBraille (a braille document) or EPUB 3 (a print one), spec 23: the package from the editor text,
    /// this document's styles (bc_core::ebraille::kind_of), the metadata (JSON of bc_core::ebraille::Metadata),
    /// the braille encoding's 64 cell characters (a JSON list, cell by position), and the document's translation
    /// table's eBraille language and braille system (empty for none; LanguageList::ebraille_defaults), and the
    /// document's file name (the package's title when the metadata has none and the document has no heading).
    pub fn ebraille(&self, text: &str, braille: bool, meta: &str, cells: &str, language: &str, system: &str, name: Option<String>) -> Result<Vec<u8>, JsError> {
        let meta: bc_core::ebraille::Metadata = serde_json::from_str(meta).map_err(error)?;
        let cells: Vec<String> = serde_json::from_str(cells).map_err(error)?;
        let running = shown_of(text).to_running();
        let styles = &self.0.styles;
        // A style the document does not define is known by its name alone.
        let kinds = |name: &str| bc_core::ebraille::kind_of(name, styles.iter().find(|s| s.0 == name).map_or("", |s| s.1.as_str()));
        let cell = |c: char| -> u8 {
            match c as u32 {
                n @ 0x2800..=0x283F => (n - 0x2800) as u8,
                _ => cells.iter().position(|s| s.chars().any(|x| x == c)).map_or(0, |p| p as u8),
            }
        };
        let some = |v: &str| Some(v.trim()).filter(|v| !v.is_empty()).map(str::to_string);
        let (language, system) = (some(language), some(system));
        Ok(bc_core::ebraille::package(&bc_core::ebraille::Input {
            running: &running,
            braille,
            kinds: &kinds,
            cell: &cell,
            meta: &meta,
            default_language: language.as_deref(),
            default_system: system.as_deref(),
            name: name.as_deref().unwrap_or(""),
        }))
    }

    pub fn refreshable(&self, text: &str) -> Vec<u8> {
        bc_core::lbf::write(&shown_of(text).to_running(), &self.0.styles)
    }

    /// A style's start and end codes as the style dialogs show them (each code in brackets), as JSON [begin, end];
    /// empty when the document has no style of that name.
    pub fn style_codes(&self, name: &str) -> String {
        match self.0.styles.iter().find(|s| s.0 == name) {
            Some(s) => serde_json::json!([codes_for_dialog(&s.1), codes_for_dialog(&s.2)]).to_string(),
            None => String::new(),
        }
    }

    /// Document, Add Style (dialog 1025): a style named `name` (checked in the dialog), its codes typed in the
    /// dialog, or those of the style `base` it is based on where a field is left empty. A style of the same name
    /// (case ignored) is replaced; the page asks first. Answers an empty string.
    pub fn add_style(&mut self, name: &str, base: &str, begin: &str, end: &str) -> String {
        let based = self.0.styles.iter().find(|s| s.0 == base).cloned();
        if let Some(at) = bc_core::doctext::style_index_ignoring_case(&self.style_names(), name) {
            self.0.styles.remove(at);
        }
        let take = |typed: &str, kept: Option<&String>| if typed.is_empty() { kept.cloned().unwrap_or_default() } else { Shown::marked(typed).to_running() };
        let style = (name.to_string(), take(begin, based.as_ref().map(|s| &s.1)), take(end, based.as_ref().map(|s| &s.2)));
        self.0.styles.push(style);
        String::new()
    }

    /// Document, Modify Style (dialog 1026): the style's codes from the dialog fields. A field is taken back only
    /// when it was changed, so text in a style that reads like a bracket is not made into a code by showing it.
    pub fn set_style_codes(&mut self, name: &str, begin: &str, end: &str) {
        if let Some(s) = self.0.styles.iter_mut().find(|s| s.0 == name) {
            if begin != codes_for_dialog(&s.1) {
                s.1 = Shown::marked(begin).to_running();
            }
            if end != codes_for_dialog(&s.2) {
                s.2 = Shown::marked(end).to_running();
            }
        }
    }

    /// Modify Style's Rename (dialog 1027): the style takes the name `new`.
    pub fn rename_style(&mut self, old: &str, new: &str) {
        if let Some(s) = self.0.styles.iter_mut().find(|s| s.0 == old) {
            s.0 = new.to_string();
        }
    }

    /// The document's page numbering (Document, Page Numbering): the position of braille page numbers on even and
    /// odd pages and of print page numbers on even and odd pages (0 none, then upper left, upper right, lower left,
    /// lower right), then the first page number.
    #[wasm_bindgen(getter)]
    pub fn page_numbers(&self) -> Vec<u32> {
        self.0.page_numbering.to_vec()
    }

    /// The document takes four tables (Document, Translation Tables and Learning Tables).
    pub fn set_tables(&mut self, tables: Vec<String>) {
        if let Ok(t) = <[String; 4]>::try_from(tables) {
            self.0.tables = t;
        }
    }

    /// File, Translate's new document: this document's tables, styles and page numbering, as a braille document or
    /// a print document, with `text` (editor form).
    pub fn as_kind(&self, braille: bool, text: &str) -> Document {
        Document(DxDocument {
            kind: if braille { DocumentKind::Braille } else { DocumentKind::Print },
            text: shown_of(text).to_running(),
            embosser: String::new(),
            layout: None,
            ..self.0.clone()
        })
    }

    /// Puts the music file `name` into the document (bc_core::music); its code in running text.
    pub fn insert_music(&mut self, name: &str, bytes: &[u8]) -> String {
        bc_core::music::insert(&mut self.0.sections, name, bytes).to_running()
    }

    /// Takes in the music of a document put into this one; that document's running text, its codes naming the music here.
    pub fn join_music(&mut self, from: &Document) -> String {
        bc_core::music::join(&mut self.0.sections, &from.0.sections, &from.0.text)
    }

    /// After a save: the music of the document as it was open, so that undoing a deletion finds it.
    pub fn keep_music(&mut self, before: &Document) {
        self.0.sections = bc_core::music::after_save(std::mem::take(&mut self.0.sections), &before.0.sections);
    }

    /// Whether the document's text holds a [music] code.
    #[wasm_bindgen(getter)]
    pub fn holds_music(&self) -> bool {
        bc_core::music::holds_music(&self.0.text)
    }

    pub fn set_page_numbers(&mut self, numbers: Vec<u32>) {
        if let Ok(n) = <[u32; 5]>::try_from(numbers) {
            self.0.page_numbering = n;
        }
    }

    /// Document, Delete Style (dialog 1047): the style leaves the document.
    pub fn remove_style(&mut self, name: &str) {
        self.0.styles.retain(|s| s.0 != name);
    }

    /// The Word style map the document names (its "word:mws" style's begin codes), "" when none.
    #[wasm_bindgen(getter)]
    pub fn word_map(&self) -> String {
        self.0.styles.iter().find(|s| s.0.eq_ignore_ascii_case("word:mws")).map(|s| s.1.clone()).unwrap_or_default()
    }

    /// The ending codes of style `name` (running text), None when the document has none.
    fn style_end(&self, name: &str) -> Option<String> {
        self.0.styles.iter().find(|s| s.0.eq_ignore_ascii_case(name)).map(|s| s.2.clone())
    }

    /// Sets style `name` (added at the end when missing); both codes empty removes it.
    fn put_style(&mut self, name: &str, begin: &str, end: &str) {
        self.0.styles.retain(|s| !s.0.eq_ignore_ascii_case(name));
        if !begin.is_empty() || !end.is_empty() {
            self.0.styles.push((name.to_string(), begin.to_string(), end.to_string()));
        }
    }

    /// Layout, Table of Contents' dialog 1055 (spec B14.7), as the desktop program fills it, from tocdef.txt's text:
    /// JSON {"error" (tocdef's message, empty when it was read), "items" (names, Custom last), "numbers" (each
    /// item's style number, -1 Custom), "selected", "values" (each item's bc_core::toc::TocStyle, codes as the
    /// dialog shows them), "headings" (fields 32, 34, 36), "guide", "places", "uses" (the three lists)}.
    pub fn toc_dialog(&self, tocdef: &str) -> String {
        use bc_core::toc;
        let (tocdef, error) = match toc::parse(tocdef) {
            Ok(t) => (t, String::new()),
            Err(e) => (Vec::new(), e.message("tocdef.txt")),
        };
        let (number, own) = toc::from_settings(&self.0.settings);
        let own = toc::effective(-1, &own, &[], &self.style_end(toc::NUMPOS_STYLE).unwrap_or_default(), &self.style_end(toc::END_STYLE).unwrap_or_default());
        let mut items: Vec<(String, i64)> = tocdef.iter().enumerate().filter(|(_, s)| !s.name.is_empty()).map(|(i, s)| (s.name.clone(), i as i64 + 1)).collect();
        items.push((toc::CUSTOM.into(), -1));
        let selected = items.iter().position(|i| i.1 == number).unwrap_or(items.len() - 1);
        let values: Vec<toc::TocStyle> = items
            .iter()
            .map(|i| {
                let t = toc::entry(i.1, &tocdef).cloned().unwrap_or_else(|| own.clone());
                toc::TocStyle { end_codes: codes_for_dialog(&t.end_codes), ..t }
            })
            .collect();
        let heading = |style: &str, default: &str| self.style_end(style).map(|e| codes_for_dialog(&e)).unwrap_or_else(|| default.to_string());
        serde_json::json!({
            "error": error,
            "items": items.iter().map(|i| &i.0).collect::<Vec<_>>(),
            "numbers": items.iter().map(|i| i.1).collect::<Vec<_>>(),
            "selected": selected,
            "values": values,
            "headings": [heading(toc::TITLE_STYLE, toc::DEFAULT_TITLE), heading(toc::LEFT_STYLE, toc::DEFAULT_LEFT), heading(toc::RIGHT_STYLE, toc::DEFAULT_RIGHT)],
            "guide": toc::GUIDE_NAMES,
            "guide_chars": toc::GUIDE_CHARS,
            "places": toc::numpos_items(),
            "uses": toc::USE_NAMES,
        })
        .to_string()
    }

    /// The heading styles family (0 "h1".., 1 "h1."..) whose rp codes are missing (message 3809); -1 when none are.
    pub fn toc_rp_family(&self) -> i32 {
        bc_core::toc::missing_rp_codes(|n| self.0.styles.iter().find(|s| s.0.eq_ignore_ascii_case(n)).map(|s| s.1.clone())).map_or(-1, |k| k as i32)
    }

    /// Adds [rpsN] and [rpeN] to the three heading styles of `family`.
    pub fn add_rp_codes(&mut self, family: usize) {
        for (i, name) in bc_core::toc::RP_STYLES[family.min(1)].iter().enumerate() {
            if let Some(s) = self.0.styles.iter_mut().find(|s| s.0.eq_ignore_ascii_case(name)) {
                (s.1, s.2) = bc_core::toc::with_rp_codes(i + 1, &s.1, &s.2);
            }
        }
    }

    /// Dialog 1055's OK: the style number (-1 Custom) and, for Custom, the values (`own`, a TocStyle as JSON, codes
    /// as the dialog shows them) kept in the document with TOC:end and TOC:numpos; the three heading fields as the
    /// TOC:title, TOC:left and TOC:right styles.
    pub fn set_toc(&mut self, number: i64, own: &str, headings: Vec<String>) -> Result<(), JsError> {
        use bc_core::toc;
        let own: toc::TocStyle = serde_json::from_str(own).map_err(|e| JsError::new(&e.to_string()))?;
        let own = toc::TocStyle { end_codes: Shown::marked(&own.end_codes).to_running(), ..own };
        let custom = number < 0;
        self.put_style(toc::END_STYLE, "", if custom { &own.end_codes } else { "" });
        self.put_style(toc::NUMPOS_STYLE, "", if custom { &own.numpos } else { "" });
        for ((style, begin), end) in [(toc::TITLE_STYLE, toc::TITLE_BEGIN), (toc::LEFT_STYLE, toc::LEFT_BEGIN), (toc::RIGHT_STYLE, toc::RIGHT_BEGIN)].into_iter().zip(&headings) {
            self.put_style(style, begin, &Shown::marked(end).to_running());
        }
        toc::put_settings(&mut self.0.settings, number, custom.then_some(&own));
        Ok(())
    }

    /// Whether generating asks 3811 first (the caret, a UTF-16 place in `text`, inside a style, no table yet).
    pub fn toc_asks_inside_style(&self, text: &str, caret: u32) -> bool {
        bc_core::toc::asks_inside_style(&shown_of(text), char_pos(text, caret))
    }

    /// Generates the table of contents of `text` (editor form) with the style `style` (TocStyle JSON, codes as the
    /// dialog shows them; the style the dialog answered), laid out `cells` by `lines` with the document's styles.
    /// JSON {"running" (the new text, running form), "caret" (UTF-16), "missing" (the 2838 note), "entries"}.
    pub fn table_of_contents(&self, text: &str, caret: u32, style: &str, cells: u32, lines: u32) -> Result<String, JsError> {
        use bc_core::toc;
        let t: toc::TocStyle = serde_json::from_str(style).map_err(|e| JsError::new(&e.to_string()))?;
        let t = toc::TocStyle { end_codes: Shown::marked(&t.end_codes).to_running(), ..t };
        let doc = shown_of(text);
        let headings = toc::Headings {
            title: self.style_end(toc::TITLE_STYLE),
            left: self.style_end(toc::LEFT_STYLE).unwrap_or_default(),
            right: self.style_end(toc::RIGHT_STYLE).unwrap_or_default(),
        };
        let (layout, styles) = (page_layout(cells, lines, true), style_table(&self.0));
        let g = toc::generate(&doc, char_pos(text, caret), &t, &headings, cells as usize, &mut |s| bc_core::format::format(s, &layout, Some(&styles)));
        let mut out = doc.slice(0, g.from);
        out.push(&g.insert);
        out.push(&doc.slice(g.to, doc.text.chars().count()));
        Ok(serde_json::json!({ "caret": utf16_pos(&out.text, g.caret), "missing": g.missing_print, "entries": g.entries, "running": out.to_running() }).to_string())
    }

    /// Document, Create Template's file (B13): with `flags` 0x32 (no printer setup, no embosser setup, no text) the
    /// text template, else the document file with what the flags leave in (bit 0x20 set: no printer setup, 0x10: no
    /// embosser setup, 0x01: the text, `text` in editor form). `word_map` is the Word style map the template names
    /// (its "word:mws" style, added at the end; "" none); the document's own styles are left as they are.
    pub fn template_bytes(&self, text: &str, name: &str, flags: u32, tocdef: &str, word_map: &str) -> Vec<u8> {
        let mut doc = DxDocument { text: shown_of(text).to_running(), ..self.0.clone() };
        doc.styles.retain(|s| !s.0.eq_ignore_ascii_case("word:mws"));
        if !word_map.is_empty() {
            doc.styles.push(("word:mws".to_string(), word_map.to_string(), String::new()));
        }
        if flags == 0x32 {
            let tocdef = bc_core::toc::parse(tocdef).unwrap_or_default();
            let number = bc_core::toc::from_settings(&doc.settings).0;
            let header = bc_core::templates::dxt_header(&doc, &bc_core::toc::style_name(number, &tocdef));
            return bc_core::templates::write_dxt(&header, &doc.styles, &format!("{name}.dxt"));
        }
        if flags & 1 == 0 {
            doc.text.clear();
            doc.caret = 0;
        }
        if flags & 0x10 != 0 {
            doc.embosser.clear();
            doc.layout = None;
        }
        if flags & 0x20 != 0 {
            doc.print_page = dxfile::PRINT_PAGE_DEFAULT;
        }
        dxfile::write(&doc)
    }

    /// A new document takes its template's Contents* settings (B14), the template's text and tocdef.txt's.
    pub fn set_template_contents(&mut self, template: &str, tocdef: &str) {
        let tocdef = bc_core::toc::parse(tocdef).unwrap_or_default();
        let (number, own) = bc_core::toc::from_header(&bc_core::templates::DxtHeader::from_text(template), &tocdef);
        bc_core::toc::put_settings(&mut self.0.settings, number, Some(&own));
        self.0.settings[84..86].copy_from_slice(&(own.page_numbers.clamp(0, 2) as u16).to_be_bytes());
    }
}

/// Style codes in running text as a dialog shows them, each code in brackets (the desktop program's own).
fn codes_for_dialog(running: &str) -> String {
    running
        .chars()
        .map(|c| match c {
            bc_core::doctext::OPEN => '[',
            bc_core::doctext::CLOSE => ']',
            c => c,
        })
        .collect()
}

/// A user's template file as a template's text (bc_core::templates::template_text): a document-file template as
/// the text template of its settings and styles.
#[wasm_bindgen]
pub fn template_file_text(bytes: &[u8], tocdef: &str, name: &str) -> String {
    bc_core::templates::template_text(bytes, &bc_core::toc::parse(tocdef).unwrap_or_default(), name)
}

/// The Word style maps (tables/word-styles/<name>.map) by name, sorted, as Create Template's list 17 shows them.
#[wasm_bindgen]
pub fn word_map_names() -> Vec<String> {
    let mut names: Vec<String> = bc_core::import_chain::WORD_MAPS.iter().map(|n| n.to_string()).collect();
    names.sort();
    names
}

/// Create Template's name check (2828, 2830, 2416); empty when the name is accepted.
#[wasm_bindgen]
pub fn template_name_problem(name: &str) -> String {
    bc_core::templates::name_problem(name).unwrap_or_default()
}

/// Delete Template refuses this name (2720).
#[wasm_bindgen]
pub fn template_is_default(name: &str) -> bool {
    bc_core::templates::is_default_name(name)
}

/// Document, Add Style: the message shown about the name typed (empty when it is accepted); with `bypass`
/// (BypassStyleNameValidityCheck) the characters are not checked.
#[wasm_bindgen]
pub fn style_name_problem(name: &str, bypass: bool) -> String {
    bc_core::doctext::style_name_problem_with(name, bypass).unwrap_or_default()
}

/// Add Style: whether the name, with the period added, runs into the beginning codes (they are then empty).
#[wasm_bindgen]
pub fn style_name_overruns_codes(name: &str) -> bool {
    bc_core::doctext::style_name_overruns_codes(name)
}

/// The Show choices of the style dialogs, in their order, and the one a dialog opens with (its place).
#[wasm_bindgen]
pub fn style_show_choices() -> Vec<String> {
    bc_core::doctext::STYLE_SHOW.iter().map(|s| s.to_string()).collect()
}

#[wasm_bindgen]
pub fn style_show_default() -> u32 {
    bc_core::doctext::STYLE_SHOW_DEFAULT as u32
}

/// Global, View Preferences: message 2768 for a six-key set refused, empty when it is taken.
#[wasm_bindgen]
pub fn six_key_set_problem(keys: &str) -> String {
    bc_core::sixkey::six_key_set_problem(keys).unwrap_or_default().to_string()
}

/// View, Translated Line turned on (`on_now` false) or off: whether the editing area of height `area_h`, less the
/// line's height `line_h`, keeps a row `row_h` high (turning the line off is never refused); the same rule keeps a
/// row for a view or font change (`line_h` 0).
#[wasm_bindgen]
pub fn translated_line_allowed(on_now: bool, area_h: i32, row_h: i32, line_h: i32) -> bool {
    bc_core::fview::translated_line_allowed(on_now, area_h, row_h, line_h)
}

/// Six-key entry (bc_core::sixkey) for the page's keys: the chord held and the keys down.
/// The braille keyboard's byte reader (bc_core::cosmo, spec B31), for the bytes Web Serial reads: it starts waiting
/// for the answer to the version command (`hello`), which the page sends once the port is open.
#[wasm_bindgen]
pub struct BrailleKeyboard(bc_core::cosmo::Reader);

#[wasm_bindgen]
impl BrailleKeyboard {
    #[wasm_bindgen(constructor)]
    pub fn new() -> BrailleKeyboard {
        let mut r = bc_core::cosmo::Reader::default();
        r.answer = bc_core::cosmo::VERSION_ANSWER;
        BrailleKeyboard(r)
    }

    /// One byte read: the key data of a whole key packet, else -1.
    pub fn feed(&mut self, b: u8) -> i32 {
        match self.0.feed(b) {
            bc_core::cosmo::Byte::Key(d) => i32::from(d),
            _ => -1,
        }
    }

    /// The version command sent once the device is open.
    pub fn hello() -> Vec<u8> {
        bc_core::cosmo::command(bc_core::cosmo::VERSION, &[])
    }
}

impl Default for BrailleKeyboard {
    fn default() -> Self {
        Self::new()
    }
}

/// What braille keyboard key `data` does (bc_core::cosmo::action), as JSON: {"char": c} a character typed,
/// {"key": name} a key pressed (ArrowUp, ArrowLeft, ArrowDown, ArrowRight, Tab, Escape, Backspace, Enter), {"altF":
/// true} the File menu, {"command": id} a menu command; {} nothing. `document` is whether it goes to the document
/// (bit 0x100 outside a dialog). A Control chord takes the command with that Ctrl+letter shortcut; the page checks
/// whether it can be chosen when it runs it.
#[wasm_bindgen]
pub fn braille_key_action(data: u16, dialog: bool) -> String {
    use bc_core::cosmo::{action, ctrl_command, to_document, Action, Key};
    let mut v = match action(data, dialog, |c| ctrl_command(c).map(|id| (id, true))) {
        Action::Char(c) => serde_json::json!({ "char": c.to_string() }),
        Action::Key(k) => serde_json::json!({ "key": match k {
            Key::Up => "ArrowUp",
            Key::Left => "ArrowLeft",
            Key::Down => "ArrowDown",
            Key::Right => "ArrowRight",
            Key::Tab => "Tab",
            Key::Escape => "Escape",
            Key::Back => "Backspace",
            Key::Enter => "Enter",
        } }),
        Action::AltF => serde_json::json!({ "altF": true }),
        Action::Command(id) => serde_json::json!({ "command": id }),
        Action::Nothing => serde_json::json!({}),
    };
    v["document"] = serde_json::json!(to_document(data, dialog));
    v.to_string()
}

#[wasm_bindgen]
#[derive(Default)]
pub struct SixKey {
    chord: bc_core::sixkey::Chord,
}

#[wasm_bindgen]
impl SixKey {
    #[wasm_bindgen(constructor)]
    pub fn new() -> SixKey {
        SixKey::default()
    }

    /// A key pressed with Control, Alt and Meta up, named by its KeyboardEvent.code; `set` the six keys, `braille`
    /// and `six_key` the document's kind and View, Six-Key Entry. Answers -1 when the key goes on as usual, -2 when
    /// it does nothing, 64 for a space typed, else the dots (bit 0 dot 1) of the cell typed. INFERENCE: the page
    /// cannot read the keyboard layout, so the key at the US "M" place is a letter key on every layout.
    pub fn key_down(&mut self, code: &str, set: &str, braille: bool, six_key: bool, shift: bool, repeat: bool) -> i32 {
        use bc_core::sixkey::{dot_of, key_of_browser_code, Mode};
        let mode = Mode::of(braille, six_key);
        if mode == Mode::Off {
            return -1;
        }
        let result = if code == "Space" {
            self.chord.space_down()
        } else {
            let Some(p) = key_of_browser_code(code) else { return -1 };
            self.chord.key_down(dot_of(set, p), p.is_ascii_lowercase(), shift, repeat, mode)
        };
        six_key_answer(result)
    }

    /// A key let go, named by its KeyboardEvent.code; answered as key_down.
    pub fn key_up(&mut self, code: &str, set: &str) -> i32 {
        use bc_core::sixkey::{dot_of, key_of_browser_code};
        let Some(p) = key_of_browser_code(code) else { return -1 };
        six_key_answer(self.chord.key_up(dot_of(set, p), p.is_ascii_lowercase()))
    }
}

fn six_key_answer(r: bc_core::sixkey::KeyResult) -> i32 {
    use bc_core::sixkey::{KeyResult, Typed};
    match r {
        KeyResult::Pass => -1,
        KeyResult::Swallow => -2,
        KeyResult::Type(Typed::Space) => 64,
        KeyResult::Type(Typed::Cell(d)) => i32::from(d),
    }
}

thread_local! {
    /// The coded view of the editor's text last made for the translated line, with the text it was made from.
    static CODED_VIEW: std::cell::RefCell<Option<(String, std::rc::Rc<bc_core::fview::View>)>> = Default::default();
}

/// View, Translated Line (bc_core::translated_line): the line the caret is on, and where the translation stood before
/// it. A new one is made when the document's tables, styles or languages change.
#[wasm_bindgen]
#[derive(Default)]
pub struct TranslatedLine {
    row: Option<(usize, usize)>,
    line: Option<bc_core::format::Line>,
    key: Option<u64>,
    memory: bc_core::translated_line::Memory,
}

#[wasm_bindgen]
impl TranslatedLine {
    #[wasm_bindgen(constructor)]
    pub fn new() -> TranslatedLine {
        TranslatedLine::default()
    }

    /// The caret at UTF-16 place `position` of the editor's text: in the formatted view the laid-out page line (the
    /// document laid out `cells` by `lines`), in the coded view (`codes`) the coded row (`coded_width` wide). Whether
    /// the line is another one, or the text up to its end has changed.
    pub fn move_to(&mut self, position: u32, cells: u32, lines: u32, braille: bool, codes: bool, coded_width: u32) -> bool {
        use bc_core::translated_line::{coded_row_span, page_line};
        use std::hash::{Hash, Hasher};
        let shown = EDITOR.with(|e| e.borrow().shown.clone());
        let at = char_pos(&shown.text, position);
        if codes {
            let view = CODED_VIEW.with(|c| {
                let mut c = c.borrow_mut();
                match c.as_ref() {
                    Some((t, v)) if *t == shown.text => v.clone(),
                    _ => {
                        let v = std::rc::Rc::new(bc_core::fview::View::coded(&shown, coded_width.max(1) as usize));
                        *c = Some((shown.text.clone(), v.clone()));
                        v
                    }
                }
            });
            (self.row, self.line) = (Some(coded_row_span(&view, shown.text.chars().count(), at)), None);
        } else {
            (self.row, self.line) = (None, page_line(&laid_out(&shown.text, cells, lines, braille), at).cloned());
        }
        let end = self.row.map(|r| r.1).or_else(|| self.line.as_ref().and_then(|l| l.sources.iter().flatten().max()).map(|p| p + 1)).unwrap_or(at);
        let end = shown.text.char_indices().nth(end).map_or(shown.text.len(), |(k, _)| k);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&shown.text.as_bytes()[..end], &shown.codes, self.row, self.line.as_ref().map(|l| &l.text)).hash(&mut h);
        let key = Some(h.finish());
        std::mem::replace(&mut self.key, key) != key
    }
}

/// Edit Style Codes: the message shown about a codes field (empty when it is accepted).
#[wasm_bindgen]
pub fn style_codes_problem(text: &str) -> String {
    bc_core::doctext::style_codes_problem(text).unwrap_or_default()
}

/// A new document from a template's text, as File, New makes one in the desktop program: the template's four
/// tables, page numbering and styles, `text` (editor form) as its text. The built-in default template's tables when
/// the template names none.
#[wasm_bindgen]
pub fn new_document(braille: bool, text: &str, template: &str) -> Document {
    use bc_core::templates;
    let styles = templates::styles(template)
        .entries()
        .map(|(name, begin, end)| (name.to_string(), Shown::marked(&begin).to_running(), Shown::marked(&end).to_running()))
        .collect();
    Document(DxDocument {
        kind: if braille { DocumentKind::Braille } else { DocumentKind::Print },
        version: 1,
        page_numbering: templates::page_numbers(template),
        translated_line: true,
        six_key: false,
        tables: templates::tables(template).unwrap_or_else(|| ["enuncp", "enudxp", "enuncb", "gendxb"].map(String::from)),
        text: shown_of(text).to_running(),
        styles,
        style_index: Vec::new(),
        coded_view: false,
        hyphenation: templates::hyphenation(template),
        view_font: if braille { 1203 } else { 1201 },
        settings: Vec::new(),
        embosser: String::new(),
        sections: Vec::new(),
        layout: None,
        print_page: (0, 0),
        caret: 0,
        ebraille: None,
    })
}

/// The code pages Save As offers for formatted text, the first chosen every time (spec 04d-E).
#[wasm_bindgen]
pub fn code_pages() -> Vec<String> {
    bc_core::codepages::NAMES.iter().map(|s| s.to_string()).collect()
}

/// Save As formatted text (.prf): a print document laid out `cells` by `lines`, its formatted text in `code_page`; a
/// character the code page cannot hold is written '#', a hard space as a space (spec 04d-B, 04d-F).
#[wasm_bindgen]
pub fn formatted_text(text: &str, cells: u32, lines: u32, code_page: &str) -> Vec<u8> {
    let pages = laid_out(text, cells, lines, false);
    bc_core::format::formatted_text_file(&pages, code_page)
}

/// Save As Markdown for a print document (BrailleCraft's own addition): the HTML export turned into Markdown.
#[wasm_bindgen]
pub fn markdown(text: &str, tags: &[u8], italics: &[u8], styles: &[u8], fix: &[u8]) -> Result<Vec<u8>, JsError> {
    let page = html(text, tags, italics, styles, fix)?;
    Ok(bc_core::markdown::from_html(&page).into_bytes())
}

/// Save As Markdown for a braille document (BrailleCraft's own addition): the laid-out pages as Unicode braille in
/// fenced code blocks; the shown cells name the character of each pattern in the document's encoding.
#[wasm_bindgen]
pub fn markdown_braille(text: &str, cells: u32, lines: u32, shown_cells: &str) -> Result<Vec<u8>, JsError> {
    let shown: Vec<String> = serde_json::from_str(shown_cells).map_err(error)?;
    let cell_of = |c: char| shown.iter().position(|s| s.contains(c));
    let pages: Vec<Vec<String>> = laid_out(text, cells, lines, true)
        .iter()
        .map(|p| p.lines.iter().map(|l| l.text.chars().map(|c| cell_of(c).map_or('\u{2800}', |p| char::from_u32(0x2800 + p as u32).unwrap_or('\u{2800}'))).collect()).collect())
        .collect();
    Ok(bc_core::markdown::braille_pages(&pages).into_bytes())
}

/// Save As PEF for a braille document (as the desktop's write_pef): its laid-out pages as Unicode braille, through
/// the encoding it is shown in (`shown_cells`, a list of 64 strings), the page size and `duplex` (interpoint) of its
/// layout, `title` (the name without its extension), `identifier` and `date` (YYYY-MM-DD) given by the page.
#[wasm_bindgen]
pub fn pef(text: &str, cells: u32, lines: u32, shown_cells: &str, duplex: bool, title: &str, identifier: &str, date: &str) -> Result<String, JsError> {
    let shown: Vec<String> = serde_json::from_str(shown_cells).map_err(error)?;
    let cell = |c: char| shown.iter().position(|s| s.contains(c)).map_or(0, |p| p as u8);
    Ok(bc_core::pef::write(&laid_out(text, cells, lines, true), cells as usize, lines as usize, duplex, title, identifier, date, cell))
}

/// Save As formatted braille (.brf): a braille document laid out `cells` by `lines` (spec 04d-B). Each line loses its
/// trailing spaces; each character goes to its cell through `shown_cells` (JSON: the 64 cells' characters as the
/// shown encoding lists them, "aA" for a cell shown as a or A), a space and a hard space being the blank cell and a
/// character with no cell that of '*'; each cell is written as `codes` gives it (one code point per cell, written as
/// one byte when it is 0 to 255 and '#' otherwise), or as Unicode braille in UTF-8 when `codes` is empty; CR LF ends
/// each line and a form feed each page.
#[wasm_bindgen]
pub fn formatted_braille(text: &str, cells: u32, lines: u32, shown_cells: &str, codes: Vec<u32>) -> Result<Vec<u8>, JsError> {
    let shown: Vec<String> = serde_json::from_str(shown_cells).map_err(error)?;
    let cell_of = |c: char| shown.iter().position(|s| s.contains(c));
    let mut out = Vec::new();
    for page in laid_out(text, cells, lines, true).iter() {
        for line in &page.lines {
            for c in line.text.trim_end_matches(' ').chars() {
                let cell = if c == ' ' || c == '\u{a0}' { 0 } else { cell_of(c).unwrap_or(0x21) };
                match cell {
                    p if codes.is_empty() => {
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(char::from_u32(0x2800 + p as u32).unwrap_or(' ').encode_utf8(&mut buf).as_bytes());
                    }
                    p => out.push(codes.get(p).copied().filter(|c| *c <= 0xFF).map_or(b'#', |c| c as u8)),
                }
            }
            out.extend_from_slice(b"\r\n");
        }
        out.push(0x0C);
    }
    Ok(out)
}

/// Save As coded braille (.bru) or coded text (.txt): the body as the document file stores it through the coding
/// script (`script`, coded-braille.rules or coded-text.rules) and the line wrapping script (`wrap`,
/// coded-wrap.rules) (spec 04d-C, spec 20).
#[wasm_bindgen]
pub fn coded(text: &str, script: &[u8], wrap: &[u8]) -> Result<Vec<u8>, JsError> {
    use bc_core::rule_script::{run_all, RuleScript};
    let body = dxfile::body_bytes(&shown_of(text).to_running());
    let mut scripts = [RuleScript::from_bytes(script, None).map_err(error)?, RuleScript::from_bytes(wrap, None).map_err(error)?];
    run_all(&mut scripts, &body).map_err(error)
}

/// Save As SGML/ICADD (.sgm) for a print document: the body as the document file stores it through the scripts of
/// bc_core::html_export::SGML_SCRIPTS (`tags`, `italics`, `wrap`).
#[wasm_bindgen]
pub fn sgml(text: &str, tags: &[u8], italics: &[u8], wrap: &[u8]) -> Result<Vec<u8>, JsError> {
    use bc_core::rule_script::RuleScript;
    let body = dxfile::body_bytes(&shown_of(text).to_running());
    let mut scripts = [RuleScript::from_bytes(tags, None).map_err(error)?, RuleScript::from_bytes(italics, None).map_err(error)?, RuleScript::from_bytes(wrap, None).map_err(error)?];
    bc_core::html_export::sgml(&body, &mut scripts).map_err(error)
}

/// Save As LaTeX (.tex) for a print document (spec 22): the text through the text export table (`table`, the
/// source of table-txxtxa-binary-forward.bmt) in the table's own output mode, with the document's styles and the
/// language switches of the table list (the tables it has loaded; spec A15.9); when the table cannot be used, the
/// body as the document file stores it goes on unchanged; then the LaTeX rule script (`script`, latex.rules).
#[wasm_bindgen]
pub fn latex(text: &str, table: &str, script: &[u8], doc: &Document, list: &LanguageList) -> Result<Vec<u8>, JsError> {
    Ok(bc_core::html_export::with_lists(&marked_export(text, table, script, doc, list)?, true))
}

/// What the LaTeX or MathJax rule script writes, with the marks of `mark_lists`.
fn marked_export(text: &str, table: &str, script: &[u8], doc: &Document, list: &LanguageList) -> Result<Vec<u8>, JsError> {
    let running = shown_of(text).to_running();
    let languages = Languages::from_list(&list.0, LanguageSource::Loaded(list.1.clone()));
    let styles = style_table(&doc.0);
    let tr = Translator::from_source(table).ok();
    let translated = tr.and_then(|t| t.text_export(&running, Some(&styles), Some(&languages)).ok());
    let middle = translated.unwrap_or_else(|| dxfile::body_bytes(&running));
    bc_core::rule_script::RuleScript::from_bytes(script, None).map_err(error)?.run(&bc_core::html_export::mark_lists(&middle)).map_err(error)
}

/// Save As HTML with MathJax (.htm) for a print document (spec 21): as `latex` with the MathJax rule script
/// (mathjax.rules), between a fixed head and foot.
#[wasm_bindgen]
pub fn mathjax(
    text: &str,
    table: &str,
    script: &[u8],
    doc: &Document,
    list: &LanguageList,
) -> Result<Vec<u8>, JsError> {
    let body = marked_export(text, table, script, doc, list)?;
    Ok(bc_core::html_export::with_mathjax(&bc_core::html_export::with_lists(&body, false)))
}

/// Save As HTML (.htm) for a print document (spec 21): the body as the document file stores it through the HTML
/// recipe (bc_core::html_export) with its four rule scripts in `bc_core::html_export::SCRIPTS` order.
#[wasm_bindgen]
pub fn html(text: &str, tags: &[u8], italics: &[u8], styles: &[u8], fix: &[u8]) -> Result<Vec<u8>, JsError> {
    let body = dxfile::body_bytes(&shown_of(text).to_running());
    let open = |b: &[u8]| bc_core::rule_script::RuleScript::from_bytes(b, None).map_err(error);
    let mut scripts = [open(tags)?, open(italics)?, open(styles)?, open(fix)?];
    bc_core::html_export::html(&body, &mut scripts).map_err(error)
}

/// Save As Word (.docx) for a print document (spec B29): the HTML recipe with the line wrapping script
/// (coded-wrap.rules) after the italics script, packed as WordprocessingML (bc_core::docx_export); as OpenDocument Text
/// or Rich Text Format for `kind` "odt" or "rtf" (plan line D15, bc_core::flow_export).
#[wasm_bindgen]
pub fn docx(kind: &str, text: &str, tags: &[u8], italics: &[u8], styles: &[u8], fix: &[u8], wrap: &[u8]) -> Result<Vec<u8>, JsError> {
    let body = dxfile::body_bytes(&shown_of(text).to_running());
    let open = |b: &[u8]| bc_core::rule_script::RuleScript::from_bytes(b, None).map_err(error);
    let mut scripts = [open(tags)?, open(italics)?, open(styles)?, open(fix)?];
    let html = bc_core::html_export::docx_html(&body, &mut scripts, &mut open(wrap)?).map_err(error)?;
    match kind {
        "odt" => bc_core::flow_export::odt(&html).map_err(error),
        "rtf" => bc_core::flow_export::rtf(&html).map_err(error),
        _ => Ok(bc_core::docx_export::docx(&html)),
    }
}

/// Braille text (editor form) from one encoding to another, cell for cell, as Global, Internationalization changes
/// the encoding of braille documents; the codes keep their text. `from` and `to` are JSON lists of the 64 cells'
/// characters as each encoding lists them ("aA" for a cell shown as a or A); a Unicode braille cell is a cell too, and
/// a cell with no character in `to` is written as Unicode braille.
#[wasm_bindgen]
pub fn convert_braille(text: &str, from: &str, to: &str) -> Result<String, JsError> {
    let from: Vec<String> = serde_json::from_str(from).map_err(error)?;
    let to: Vec<String> = serde_json::from_str(to).map_err(error)?;
    let known = tracked(text);
    let out = convert_cells(&known.clone().unwrap_or_else(|| Shown::marked(text)), &from, &to);
    let text = out.text.clone();
    // A conversion of the editor's text (or of a text made from it) keeps its codes for the calls given it.
    if known.is_some() {
        derive(out);
    }
    Ok(text)
}

/// `shown` with its cells written as the encoding `to` writes them instead of `from`; its codes stay as they are.
fn convert_cells(shown: &Shown, from: &[String], to: &[String]) -> Shown {
    let convert = |c: char| {
        let cell = match c as u32 {
            n @ 0x2800..=0x283F => Some((n - 0x2800) as usize),
            _ => from.iter().position(|s| s.contains(c)),
        };
        match cell {
            Some(p) => to.get(p).and_then(|s| s.chars().next()).unwrap_or_else(|| char::from_u32(0x2800 + p as u32).unwrap_or(' ')),
            None => c,
        }
    };
    let chars: Vec<char> = shown.text.chars().collect();
    let mut out = String::with_capacity(shown.text.len());
    let mut at = 0;
    for &(start, end) in &shown.codes {
        out.extend(chars[at.min(start)..start].iter().map(|&c| convert(c)));
        out.extend(&chars[start..end.min(chars.len())]);
        at = end;
    }
    out.extend(chars[at.min(chars.len())..].iter().map(|&c| convert(c)));
    Shown { text: out, codes: shown.codes.clone(), inner: shown.inner.clone() }
}

/// The status line for the caret at `position` of a document (editor form) laid out `cells` by `lines`, as the
/// desktop program shows it: the current style, Page, Line and Column on the laid-out pages (left out in coded view,
/// `codes`), the character at the caret (with its Unicode value when `verbose`), and Keys (with H when highlighting,
/// else + when a braille keyboard is connected, `keyboard`).
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn status_line(text: &str, cells: u32, lines: u32, braille: bool, position: usize, codes: bool, verbose: bool, six_key: bool, highlight: bool, keyboard: bool) -> String {
    use bc_core::status::{char_field, style_text, StatusLine};
    let shown = shown_of(text);
    let pos = position as i64;
    let pages = laid_out(text, cells, lines, braille);
    // Inside a table the style text gives way to the table's text (spec 35 7.5).
    let style = bc_core::format::table_at(&pages, position).map_or_else(|| style_text(&shown, pos), |t| t.status(position));
    StatusLine {
        style,
        location: (!codes).then(|| bc_core::format::locate(&pages, position)),
        character: char_field(&shown, pos, verbose),
        six_key,
        highlight,
        keyboard,
    }
    .text()
}

/// Edit, Goto: the character position of a page, line and column (from 1) on a document's laid-out pages, as the
/// status line counts them; -1 when the document has no such place.
#[allow(clippy::too_many_arguments)]
#[wasm_bindgen]
pub fn position_of(text: &str, cells: u32, lines: u32, braille: bool, page: usize, line: usize, column: usize) -> i64 {
    bc_core::format::position_of(&laid_out(text, cells, lines, braille), page, line, column).map_or(-1, |p| p as i64)
}

/// Edit, Goto: the page, line and column (from 1) of a character position on a document's laid-out pages, as
/// [page, line, column]; the dialog's fields start there.
#[wasm_bindgen]
pub fn locate(text: &str, cells: u32, lines: u32, braille: bool, position: usize) -> Vec<u32> {
    let (p, l, c) = bc_core::format::locate(&laid_out(text, cells, lines, braille), position);
    vec![p as u32, l as u32, c as u32]
}

/// Edit, Goto: the place of the cell at page, line and column (from 1), only when that cell is there and came from
/// a place in the document; -1 otherwise (the dialog then asks to go to the closest location).
#[wasm_bindgen]
pub fn exact_position(text: &str, cells: u32, lines: u32, braille: bool, page: usize, line: usize, column: usize) -> i64 {
    bc_core::format::exact_position(&laid_out(text, cells, lines, braille), page, line, column).map_or(-1, |p| p as i64)
}

/// Edit, Goto, "go to the closest location" (bc_core::format::closest_position); -1 when there is none.
#[wasm_bindgen]
pub fn closest_position(text: &str, cells: u32, lines: u32, braille: bool, page: usize, line: usize, column: usize) -> i64 {
    bc_core::format::closest_position(&laid_out(text, cells, lines, braille), page, line, column, lines.max(1) as usize)
        .map_or(-1, |(p, _)| p as i64)
}

/// Edit, Goto with "Use reference page number": the place of that print page number; -1 when it is not there.
#[wasm_bindgen]
pub fn reference_page_position(text: &str, cells: u32, lines: u32, braille: bool, number: u32) -> i64 {
    bc_core::format::reference_page_position(&laid_out(text, cells, lines, braille), number, braille).map_or(-1, |p| p as i64)
}

/// The message for a file the import refuses (bc_core::filekind::refusal), by its kind as detect_file names it; empty
/// when the kind is not refused.
#[wasm_bindgen]
pub fn import_refusal(kind: &str) -> String {
    use bc_core::filekind::FileKind;
    let kind = match kind {
        "Unsupported" => FileKind::Unsupported,
        "Music" => FileKind::Music,
        _ => return String::new(),
    };
    bc_core::filekind::refusal(kind).unwrap_or_default()
}

/// What a Layout menu code item inserts (bc_core::menu_codes), as JSON: {"text": codes}, {"pair": [before, after]}
/// around the selection ("" after for a code before it), or {"setting": name} for one taken from Shortcut Preferences or the document (grade0, cbc,
/// flush_right_leader, new_page, new_ref_page, termination_sign, hard_space); empty for no code item.
#[wasm_bindgen]
pub fn menu_code(id: i32) -> String {
    use bc_core::menu_codes::{insert, Dynamic, Insert};
    match insert(id) {
        Some(Insert::Text(s)) => serde_json::json!({ "text": s }).to_string(),
        Some(Insert::Pair(a, b)) => serde_json::json!({ "pair": [a, b] }).to_string(),
        Some(Insert::Before(s)) => serde_json::json!({ "pair": [s, ""] }).to_string(),
        Some(Insert::EachWord(s)) => serde_json::json!({ "each_word": s }).to_string(),
        Some(Insert::Setting(d)) => {
            let name = match d {
                Dynamic::Grade0 => "grade0",
                Dynamic::Cbc => "cbc",
                Dynamic::FlushRightLeader => "flush_right_leader",
                Dynamic::NewPage => "new_page",
                Dynamic::NewReferencePage => "new_ref_page",
                Dynamic::TerminationSign => "termination_sign",
                Dynamic::HardSpace => "hard_space",
            };
            serde_json::json!({ "setting": name }).to_string()
        }
        None => String::new(),
    }
}

/// Asked before a code item replaces the selection.
#[wasm_bindgen]
pub fn replace_question() -> String {
    bc_core::menu_codes::REPLACE_QUESTION.to_string()
}

/// The codes of Layout, Code List, as JSON [[code, category bit, label, is a code], ...].
#[wasm_bindgen]
pub fn code_list() -> String {
    serde_json::to_string(bc_core::menu_codes::CODE_LIST).unwrap_or_default()
}

/// The places in the code list of the codes Code List shows with All `all` and the category boxes `mask`.
#[wasm_bindgen]
pub fn code_list_shown(all: bool, mask: u32) -> Vec<u32> {
    bc_core::menu_codes::code_list_shown(all, mask).into_iter().map(|i| i as u32).collect()
}

/// The chosen place of the code list as the dialog shows it; `flush_right` is the Flush Right with Leader code of
/// Global, Shortcut Preferences.
#[wasm_bindgen]
pub fn code_list_chosen(chosen: u32, flush_right: &str) -> String {
    bc_core::menu_codes::code_list_chosen(chosen as usize, flush_right)
}

/// OK (or a double-click) in Code List with the chosen place in the code list (none when nothing is chosen), the
/// parameters typed and the Flush Right with Leader code of Global, Shortcut Preferences, as JSON {"close": bool,
/// "message": text or null, "insert": [text, is a code] or null}.
#[wasm_bindgen]
pub fn code_list_ok(chosen: Option<u32>, params: &str, flush_right: &str) -> String {
    let o = bc_core::menu_codes::code_list_ok(chosen.map(|i| i as usize), params, flush_right);
    serde_json::json!({ "close": o.close, "message": o.message, "insert": o.insert }).to_string()
}

/// Document, Page Numbering: the corners greyed in each group for the chosen corners (four groups in order), as
/// JSON [[bool; 5]; 4].
#[wasm_bindgen]
pub fn page_number_disabled(chosen: Vec<u32>) -> String {
    let c: [u32; 4] = std::array::from_fn(|g| chosen.get(g).copied().unwrap_or(0));
    serde_json::to_string(&bc_core::page_numbering::disabled_corners(c)).unwrap_or_default()
}

/// A dialog number field read by the whole-number rule after its first `width` characters (0 for no cut); None
/// when it is not a number.
#[wasm_bindgen]
pub fn number_field(text: &str, width: usize) -> Option<f64> {
    use bc_core::number_field::{read_number, whole_number};
    let n = if width == 0 { whole_number(text) } else { read_number(text, width) };
    n.map(|n| n as f64)
}

/// Whether the editor's caret (a UTF-16 place) counts as in a table for the Table menu: Create is enabled when it
/// does not, Table Properties when it does.
#[wasm_bindgen]
pub fn editor_in_table(caret: u32) -> bool {
    EDITOR.with(|e| {
        let e = e.borrow();
        let at = e.shown.slice(0, char_pos(&e.shown.text, caret)).to_running().chars().count();
        bc_core::table_cmd::in_table_for_menu(&e.shown.to_running(), at)
    })
}

/// The insert-code prompt's default for the editor's caret (a UTF-16 place) in the coded view or not, as JSON
/// {"text", "from", "to"} (UTF-16 places of the code the answer replaces; null for none).
#[wasm_bindgen]
pub fn editor_prompt_default(style: bool, caret: u32, coded_view: bool) -> String {
    EDITOR.with(|e| {
        let e = e.borrow();
        let t = &e.shown.text;
        let pos = char_pos(t, caret);
        let (text, range) = if style {
            bc_core::doctext::style_prompt_default(&e.shown, pos)
        } else {
            bc_core::doctext::code_prompt_default(&e.shown, pos, coded_view)
        };
        let units = |p: usize| t.chars().take(p).map(char::len_utf16).sum::<usize>();
        let (from, to) = (range.map(|r| units(r.0)), range.map(|r| units(r.1)));
        serde_json::json!({ "text": text, "from": from, "to": to }).to_string()
    })
}

/// A prompt's answer ("code", "style" or "char"), as JSON {"put": the codes to put in (bracketed) or the character,
/// or null for nothing; "code": whether it is codes; "message": the refusal or null}.
#[wasm_bindgen]
pub fn prompt_answer(which: &str, answer: &str) -> String {
    use bc_core::doctext as t;
    let (put, code) = match which {
        "code" => (t::code_from_answer(answer), true),
        "style" => (t::style_code_from_answer(answer), true),
        _ => (t::char_from_hex_answer(answer).map(|c| c.map(String::from)), false),
    };
    match put {
        Ok(p) => serde_json::json!({ "put": p, "code": code, "message": null }).to_string(),
        Err(m) => serde_json::json!({ "put": null, "code": code, "message": m }).to_string(),
    }
}

/// The prompts' texts and longest answers, as JSON {"code": [prompt, max], "style": ..., "char": ...}.
#[wasm_bindgen]
pub fn prompt_texts() -> String {
    use bc_core::doctext as t;
    serde_json::json!({
        "code": [t::PROMPT_CODE, t::PROMPT_CODE_MAX],
        "style": [t::PROMPT_STYLE, t::PROMPT_STYLE_MAX],
        "char": [t::PROMPT_CHAR, t::PROMPT_CHAR_MAX],
    })
    .to_string()
}

/// The embossing progress window's status for message `msgid` and page `page`.
#[wasm_bindgen]
pub fn progress_text(msgid: u32, page: usize, label: Option<String>) -> String {
    bc_core::emboss::progress_text(msgid, page, label.as_deref())
}

/// Whether an opened file's saved view and caret are used: only for a file reopened from the recent documents list
/// with a valid view font.
#[wasm_bindgen]
pub fn restores_view(in_recent: bool, view_font: u16) -> bool {
    bc_core::dxfile::restores_view(in_recent, view_font)
}

/// The page (from 1) on which a character position of a document laid out `cells` by `lines` falls.
#[wasm_bindgen]
pub fn page_of(text: &str, cells: u32, lines: u32, braille: bool, position: usize) -> usize {
    bc_core::format::locate(&laid_out(text, cells, lines, braille), position).0
}

/// The lines of a document's chosen pages (indexes, -1 for a blank page; empty for every page), as JSON
/// [[line, ...] or null for a blank page], for File Print.
#[wasm_bindgen]
pub fn page_lines(text: &str, cells: u32, lines: u32, braille: bool, pages: Vec<i32>) -> String {
    let laid = laid_out(text, cells, lines, braille);
    let side = |p: &bc_core::format::Page| serde_json::json!(p.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>());
    let out: Vec<serde_json::Value> = if pages.is_empty() {
        laid.iter().map(side).collect()
    } else {
        pages.iter().map(|&i| usize::try_from(i).ok().and_then(|i| laid.get(i)).map_or(serde_json::Value::Null, side)).collect()
    };
    serde_json::Value::Array(out).to_string()
}

/// The bold, italic and underline of those pages, as JSON: for each page, [[line, [[text, attribute], ...]], ...] of the
/// lines that have any, in runs of one attribute (1 bold, 2 italic, 4 underline together), as File, Print draws them.
#[wasm_bindgen]
pub fn page_runs(text: &str, cells: u32, lines: u32, braille: bool, pages: Vec<i32>) -> String {
    let laid = laid_out(text, cells, lines, braille);
    let attributes = bc_core::format::text_attributes(&shown_of(text));
    let side = |p: &bc_core::format::Page| -> serde_json::Value {
        let mut out = Vec::new();
        for (i, line) in p.lines.iter().enumerate() {
            let mut runs: Vec<(String, u8)> = Vec::new();
            for (k, c) in line.text.chars().enumerate() {
                let attr = line.sources.get(k).and_then(|s| attributes.get(s).copied()).unwrap_or(0);
                match runs.last_mut().filter(|r| r.1 == attr) {
                    Some(run) => run.0.push(c),
                    None => runs.push((c.to_string(), attr)),
                }
            }
            if runs.iter().any(|r| r.1 != 0) {
                out.push(serde_json::json!([i, runs]));
            }
        }
        out.into()
    };
    let out: Vec<serde_json::Value> = if pages.is_empty() {
        laid.iter().map(side).collect()
    } else {
        pages.iter().map(|&i| usize::try_from(i).ok().and_then(|i| laid.get(i)).map_or_else(|| serde_json::json!([]), side)).collect()
    };
    serde_json::Value::Array(out).to_string()
}

/// Save As PDF (`kind` "pdf") and Save As Word of a braille document ("docx"), plan line D9: the document's pages
/// as File, Print draws them (bc_core::pdf_export, docx_braille), laid out `cells` by `lines`. `options` is JSON:
/// "title", "view" (the view font: 0 print, 1 braille, 2 SimBraille), "face" (the printing face), "size" (points; 0
/// for the size found for the page), "line_numbers", "number_face" and "number_size" (the window font),
/// "interline" (for each page, each line's print or null; empty for none), "setup" (the printer setup as Printer
/// Setup keeps it), "language" (the translation table's eBraille language). `fonts` holds the font files the page
/// fetched one after another, `lengths` their sizes: the braille fonts of the display encoding and the Liberation
/// families, with DejaVu Sans and Noto Sans Math for signs they lack (a browser page cannot read the computer's fonts).
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn page_file(text: &str, cells: u32, lines: u32, braille: bool, kind: &str, options: &str, fonts: &[u8], lengths: Vec<u32>) -> Result<Vec<u8>, JsError> {
    use craft_font_catalog::{Catalog, FontEnv, Limits, Os, Source};
    let o: serde_json::Value = serde_json::from_str(options).map_err(error)?;
    let text_of = |k: &str| o.get(k).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
    let number = |k: &str| o.get(k).and_then(serde_json::Value::as_i64).unwrap_or(0);
    let catalog = Catalog::new(FontEnv { os: Os::None, ..FontEnv::default() }).with_font_service(false);
    let mut at = 0usize;
    for n in lengths {
        let end = (at + n as usize).min(fonts.len());
        catalog.add_bytes(fonts[at..end].to_vec(), Source::Bundled, &Limits::default()).map_err(error)?;
        at = end;
    }
    let shown = shown_of(text);
    let pages = laid_out(text, cells, lines, braille);
    let view = number("view").clamp(0, 2) as u8;
    let interline: Vec<Vec<Option<String>>> = o
        .get("interline")
        .and_then(serde_json::Value::as_array)
        .map(|pages| pages.iter().map(|p| p.as_array().map(|l| l.iter().map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()).collect())
        .unwrap_or_default();
    let setup = printer_setup_of(&text_of("setup"));
    let job = bc_core::page_draw::Job {
        title: text_of("title"),
        pages: pages.iter().map(|p| Some(std::rc::Rc::new(p.clone()))).collect(),
        interline,
        page_font: bc_core::print_geometry::PageFont::of(view, "", false),
        face: text_of("face"),
        size: Some(number("size") as i32).filter(|&s| s > 0),
        lines: lines.max(1) as usize,
        chars: cells.max(1) as usize,
        line_numbers: o.get("line_numbers").and_then(serde_json::Value::as_bool).unwrap_or(false),
        number_face: text_of("number_face"),
        number_size: number("number_size").max(1) as i32,
        margins: setup.margins_stored.then_some(setup.margins),
        attributes: bc_core::format::text_attributes(&shown),
        structure: bc_core::structure::Structure::of(&shown),
        language: bc_core::table_list::language_tag(&text_of("language"), braille),
    };
    let made = if kind == "docx" { bc_core::docx_braille::docx(&job, &setup, &catalog) } else { bc_core::pdf_export::pdf(&job, &setup, &catalog) };
    made.map(|(bytes, _)| bytes).map_err(|e| JsError::new(&e))
}

/// What is said once when music comes into a document.
#[wasm_bindgen]
pub fn music_notice() -> String {
    bc_core::music::NOT_TRANSLATED.to_string()
}

/// Reads a .dxp or .dxb file.
#[wasm_bindgen]
pub fn read_document(bytes: &[u8]) -> Result<Document, JsError> {
    dxfile::read(bytes).map(Document).map_err(error)
}

/// What is said when Document::take_newer_tables changed a document's tables.
#[wasm_bindgen]
pub fn older_table_notice() -> String {
    dxfile::OLDER_TABLE_NOTICE.to_string()
}

thread_local! {
    /// The active document's page numbering (the five values of Document, Page Numbering), which its pages are laid
    /// out with.
    static NUMBERING: std::cell::Cell<[u32; 5]> = const { std::cell::Cell::new([0; 5]) };
    /// The active document's hyphenation table (Document, Hyphen Table), which its pages are laid out with.
    static HYPHEN: std::cell::RefCell<Option<bc_core::hyphen::HyphenTable>> = const { std::cell::RefCell::new(None) };
    /// What the active document's embosser setup says of a braille document's pictures (Setup::picture_layout), which
    /// its pages are laid out with (spec 39 section 5).
    static PICTURES: std::cell::Cell<(u8, bool, bool)> = const { std::cell::Cell::new((0, false, false)) };
}

/// Layout, Picture, Add (spec 39 section 1.3): the pictures of picture file `name`'s bytes, each with description
/// `alt`, as JSON {"codes": [code text, brackets included, ...]}, or {"message": text} when the file is refused or
/// holds no picture.
#[wasm_bindgen]
pub fn picture_file(name: &str, bytes: &[u8], alt: &str) -> String {
    if let Some(m) = bc_core::picture::refusal(name) {
        return serde_json::json!({ "message": m }).to_string();
    }
    let pictures = bc_core::picture::read_picture_file(bytes);
    if pictures.is_empty() {
        return serde_json::json!({ "message": bc_core::picture::NO_PICTURES }).to_string();
    }
    let alt: String = alt.chars().filter(|c| *c != bc_core::doctext::OPEN && *c != bc_core::doctext::CLOSE && *c != '\n').collect();
    let codes: Vec<String> = pictures.into_iter().map(|mut p| {
        p.alt = alt.clone();
        p.encode()
    }).collect();
    serde_json::json!({ "codes": codes }).to_string()
}

/// Save As SVG (plan line D24): the document's pictures of dots as drawings for a tactile printer.
#[wasm_bindgen]
pub fn tactile_svgs(text: &str) -> Vec<String> {
    bc_core::picture::svgs(&shown_of(text))
}

/// What Save As says when a document has nothing to save as SVG.
#[wasm_bindgen]
pub fn no_tactile() -> String {
    bc_core::picture::NO_TACTILE.to_string()
}

/// Files gathered on their way to one zip file (Save As PNG and SVG give several, plan line D24), under numbered names.
#[wasm_bindgen]
#[derive(Default)]
pub struct FileBundle(Vec<Vec<u8>>);

#[wasm_bindgen]
impl FileBundle {
    #[wasm_bindgen(constructor)]
    pub fn new() -> FileBundle {
        FileBundle::default()
    }

    pub fn add(&mut self, bytes: Vec<u8>) {
        self.0.push(bytes);
    }

    /// The zip file of the files, named by `stem`, their number and `ext`.
    pub fn zip(&self, stem: &str, ext: &str) -> Vec<u8> {
        let names: Vec<String> = (1..=self.0.len()).map(|n| format!("{}.{ext}", bc_core::picture::numbered(stem, n, self.0.len()))).collect();
        let entries: Vec<(&str, &[u8])> = names.iter().map(String::as_str).zip(self.0.iter().map(Vec::as_slice)).collect();
        bc_core::docx::stored_zip(&entries)
    }
}

/// Whether the file is an ordinary image, which Layout, Picture, Add makes dots of (`ImageDrawing`, plan line D18).
#[wasm_bindgen]
pub fn is_image(bytes: &[u8]) -> bool {
    bc_core::picture::is_image(bytes)
}

/// An SVG drawing that holds words: what the dialog says of them; empty for any other file.
#[wasm_bindgen]
pub fn image_note(bytes: &[u8]) -> String {
    if bc_core::picture::svg_has_words(bytes) { bc_core::picture::WORDS_LEFT_OUT.to_string() } else { String::new() }
}

/// An ordinary image the browser decoded, on its way to a picture of dots (Layout, Picture, Add, plan line D18).
#[wasm_bindgen]
pub struct ImageDrawing {
    grey: Vec<u8>,
    width: usize,
    height: usize,
    drawing: Option<bc_core::picture::Drawing>,
}

#[wasm_bindgen]
impl ImageDrawing {
    /// The image's pixels as a canvas gives them (red, green, blue and alpha), drawn on white.
    #[wasm_bindgen(constructor)]
    pub fn new(rgba: &[u8], width: u32, height: u32) -> ImageDrawing {
        let grey = rgba.chunks_exact(4).map(|p| ((u32::from(p[0]) * 2126 + u32::from(p[1]) * 7152 + u32::from(p[2]) * 722) / 10000) as u8).collect();
        ImageDrawing { grey, width: width as usize, height: height as usize, drawing: None }
    }

    /// The image made into dots of resolution `res` (0 for 2.5 mm, 1 for 2.0, 2 for 1.6) within `cells` and `lines`;
    /// answers the percent and whether to reverse, to start with, as JSON [percent, reverse].
    pub fn draw(&mut self, res: usize, cells: usize, lines: usize) -> String {
        let res = bc_core::picture::Resolution::ALL.get(res).copied().unwrap_or(bc_core::picture::Resolution::Vp);
        self.drawing = bc_core::picture::Drawing::new(&self.grey, self.width, self.height, res, cells, lines);
        serde_json::json!(self.drawing.as_ref().map_or((50, false), |d| d.suggested())).to_string()
    }

    /// The percent that suits the image, reversed or not.
    pub fn threshold(&self, reverse: bool) -> u8 {
        self.drawing.as_ref().map_or(50, |d| d.threshold(reverse))
    }

    /// The preview and the size line as JSON {"rows", "size", "message"}, the message when no dot is raised.
    pub fn preview(&self, percent: u8, reverse: bool) -> String {
        let Some(d) = &self.drawing else { return "{}".into() };
        let message = if d.has_dots(percent, reverse) { "" } else { bc_core::picture::NO_DOTS };
        serde_json::json!({ "rows": d.picture(percent, reverse).preview(), "size": d.summary(percent, reverse), "message": message }).to_string()
    }

    /// The picture's code, brackets included, with description `alt`.
    pub fn code(&self, percent: u8, reverse: bool, alt: &str) -> String {
        let Some(d) = &self.drawing else { return String::new() };
        let mut p = d.picture(percent, reverse);
        p.alt = alt.chars().filter(|c| *c != bc_core::doctext::OPEN && *c != bc_core::doctext::CLOSE && *c != '\n').collect();
        p.encode()
    }
}

/// Layout, Picture, Align (2503 to 2505) and dot resolution (2507 to 2511) on code `code` at the caret (its text
/// between brackets): the new code text, brackets included, or empty when the command does nothing there.
#[wasm_bindgen]
pub fn picture_command(id: i32, code: &str) -> String {
    let new = if (2503..=2505).contains(&id) { bc_core::picture::align_command(code, id) } else { bc_core::picture::resolution_command(code, id) };
    new.map(|c| format!("{}{c}{}", bc_core::doctext::OPEN, bc_core::doctext::CLOSE)).unwrap_or_default()
}

/// A picture as the screen and the print draw it (spec 39 section 6, bc_core::picture::dot_layout), for code text
/// `code` (between brackets), a line height `h` and a text width `avail` (pixels): JSON {"lines", "x", "width",
/// "height", "boxes": [left, top, right, bottom, ...]} for [gd~], {"lines", "rows": [...]} for [lg~]; empty when the
/// code is not a picture.
#[wasm_bindgen]
pub fn picture_drawing(code: &str, h: i32, avail: i32) -> String {
    bc_core::picture::Picture::parse(code).map(|p| drawing(&p, h, avail).to_string()).unwrap_or_default()
}

fn drawing(p: &bc_core::picture::Picture, h: i32, avail: i32) -> serde_json::Value {
    match p {
        bc_core::picture::Picture::Dots(g) => {
            let d = bc_core::picture::dot_layout(g, h, avail);
            let boxes: Vec<i32> = d.boxes.iter().flat_map(|&(l, t, r, b)| [l, t, r, b]).collect();
            serde_json::json!({ "lines": p.height_lines(), "x": d.x, "width": d.width, "height": d.height, "boxes": boxes })
        }
        bc_core::picture::Picture::Letters(rows) => serde_json::json!({ "lines": p.height_lines(), "rows": rows }),
    }
}

/// The pictures of laid-out pages as `page_lines` takes them: for each page, [[first line, drawing], ...] with the
/// drawing of `picture_drawing` at line height `h` and text width `avail`.
#[wasm_bindgen]
pub fn page_pictures(text: &str, cells: u32, lines: u32, braille: bool, pages: Vec<i32>, h: i32, avail: i32) -> String {
    let laid = laid_out(text, cells, lines, braille);
    let side = |p: &bc_core::format::Page| {
        let mut out = Vec::new();
        for (i, l) in p.lines.iter().enumerate() {
            if let Some((place, pic)) = &l.graphic {
                if i == 0 || p.lines[i - 1].graphic.as_ref().map_or(true, |(q, _)| q != place) {
                    out.push(serde_json::json!([i, drawing(pic, h, avail)]));
                }
            }
        }
        serde_json::Value::Array(out)
    };
    let out: Vec<serde_json::Value> = if pages.is_empty() {
        laid.iter().map(side).collect()
    } else {
        pages.iter().map(|&i| usize::try_from(i).ok().and_then(|i| laid.get(i)).map_or(serde_json::Value::Null, side)).collect()
    };
    serde_json::Value::Array(out).to_string()
}

/// The code at the editor's caret (a UTF-16 place), its text between brackets; empty when the caret is not at a
/// code's start.
#[wasm_bindgen]
pub fn editor_code_at(caret: u32) -> String {
    EDITOR.with(|e| {
        let e = e.borrow();
        e.shown.code_at(char_pos(&e.shown.text, caret)).unwrap_or_default()
    })
}

/// The hyphenation table file (under tables/hyphenation, without ".hct") for a document's Hyphen Table choice (0
/// None to 4 French 113) in a print or braille document (spec 36 1.2).
#[wasm_bindgen]
pub fn hyphenation_file(choice: u32, print: bool) -> String {
    bc_core::hyphen::file_name(choice.min(4) as u8, print).to_string()
}

/// Sets the short date order the Excel import's built-in formats use, from the browser locale (spec B23).
#[wasm_bindgen]
pub fn set_month_first_date(month_first: bool) {
    bc_core::xml_import::set_month_first_date(month_first);
}

/// Sets the hyphenation table the active document's pages are laid out with, from the table's text (empty: none);
/// false when the text is not a table.
#[wasm_bindgen]
pub fn set_hyphenation(text: &str) -> bool {
    let table = if text.trim().is_empty() { None } else { bc_core::hyphen::HyphenTable::parse(text).ok() };
    let ok = table.is_some() || text.trim().is_empty();
    HYPHEN.with(|h| *h.borrow_mut() = table);
    ok
}

/// Sets the page numbering the active document's pages are laid out with: braille page numbers on even pages and
/// on odd pages, print page numbers on even and odd pages, and the first page whose number is shown.
#[wasm_bindgen]
pub fn set_page_numbering(numbers: Vec<u32>) {
    let mut n = [0u32; 5];
    for (k, v) in numbers.into_iter().take(5).enumerate() {
        n[k] = v;
    }
    NUMBERING.with(|c| c.set(n));
}

/// The active document's styles, as its file has them and as the formatter reads them.
struct LayoutStyles {
    of: Vec<(String, String, String)>,
    table: std::rc::Rc<bc_core::engine::StyleTable>,
}

thread_local! {
    static STYLES: std::cell::RefCell<Option<LayoutStyles>> = const { std::cell::RefCell::new(None) };
}

/// The styles the active document's pages are laid out with.
fn layout_styles() -> Option<std::rc::Rc<bc_core::engine::StyleTable>> {
    STYLES.with(|s| s.borrow().as_ref().map(|s| s.table.clone()))
}

#[wasm_bindgen]
impl Document {
    /// Makes this the document whose styles the pages are laid out with (a new layout when they are not the last ones).
    pub fn set_layout_styles(&self) {
        if !STYLES.with(|s| s.borrow().as_ref().is_some_and(|s| s.of == self.0.styles)) {
            let of = self.0.styles.clone();
            STYLES.with(|s| *s.borrow_mut() = Some(LayoutStyles { of, table: std::rc::Rc::new(style_table(&self.0)) }));
            LAYOUT.with(|kept| *kept.borrow_mut() = None);
        }
    }
}

/// No document's styles: the pages of a document whose file is still being made.
#[wasm_bindgen]
pub fn clear_layout_styles() {
    if STYLES.with(|s| s.borrow_mut().take()).is_some() {
        LAYOUT.with(|kept| *kept.borrow_mut() = None);
    }
}

/// The pages last laid out, kept with the document they came from: the status line asks for the layout at every
/// caret move and key, and a textbook-sized document takes seconds to lay out whole, so the same document gives
/// the same pages back, and an edited one is laid out again only from the page the edit is on (bc_core::format::
/// reformat, as the desktop editor does), with the trail that makes that possible.
struct KeptLayout {
    doc: Shown,
    layout: bc_core::format::Layout,
    pages: std::rc::Rc<Vec<bc_core::format::Page>>,
    trail: bc_core::format::Trail,
}

thread_local! {
    static LAYOUT: std::cell::RefCell<Option<KeptLayout>> = const { std::cell::RefCell::new(None) };
}

/// The one edit that turns `old` into `new`, as character positions: the places `from` to `old_to` of `old` became
/// `from` to `new_to` of `new` (the longest common start and end kept).
fn edit_span(old: &str, new: &str) -> (usize, usize, usize) {
    let (ob, nb) = (old.as_bytes(), new.as_bytes());
    let mut start = ob.iter().zip(nb).take_while(|(a, b)| a == b).count();
    while start > 0 && (!old.is_char_boundary(start) || !new.is_char_boundary(start)) {
        start -= 1;
    }
    let most = ob.len().min(nb.len()) - start;
    let mut end = ob.iter().rev().zip(nb.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
    while end > 0 && (!old.is_char_boundary(ob.len() - end) || !new.is_char_boundary(nb.len() - end)) {
        end -= 1;
    }
    let from = old[..start].chars().count();
    let old_to = from + old[start..ob.len() - end].chars().count();
    let new_to = from + new[start..nb.len() - end].chars().count();
    (from, old_to, new_to)
}

/// A document's pages: a braille document in braille pages, a print document in print pages, with the active
/// document's styles and page numbering (as the desktop program lays them out for the view, File Print and File Emboss).
/// The pages of the document last laid out are kept (KeptLayout).
fn laid_out(text: &str, cells: u32, lines: u32, braille: bool) -> std::rc::Rc<Vec<bc_core::format::Page>> {
    let shown = shown_of(text);
    let layout = page_layout(cells, lines, braille);
    let table = layout_styles();
    let styles = table.as_deref();
    LAYOUT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some(k) = kept.as_mut() {
            if k.layout == layout && k.doc == shown {
                return k.pages.clone();
            }
            if k.layout == layout {
                // The same document with one edit: laid out again from the page the edit is on, when the codes
                // outside the edit are the old ones moved (a code that changed its place or extent elsewhere, as a
                // bracket run becoming text, is a whole new layout).
                let (from, old_to, new_to) = edit_span(&k.doc.text, &shown.text);
                let delta = new_to as isize - old_to as isize;
                let moved = |&(s, e): &(usize, usize)| if s >= old_to { ((s as isize + delta) as usize, (e as isize + delta) as usize) } else { (s, e) };
                let outside = |c: &&(usize, usize)| c.1 <= from || c.0 >= old_to;
                let old_outside: Vec<(usize, usize)> = k.doc.codes.iter().filter(outside).map(moved).collect();
                let new_outside: Vec<(usize, usize)> = shown.codes.iter().filter(|c| c.1 <= from || c.0 >= new_to).copied().collect();
                if old_outside == new_outside {
                    let old = std::mem::take(&mut *kept);
                    let (pages, trail) = match old {
                        Some(KeptLayout { pages, trail, .. }) => {
                            let pages = std::rc::Rc::try_unwrap(pages).unwrap_or_else(|rc| (*rc).clone());
                            bc_core::format::reformat(pages, trail, &shown, &layout, styles, from, old_to, new_to)
                        }
                        None => bc_core::format::format_traced(&shown, &layout, styles),
                    };
                    let pages = std::rc::Rc::new(pages);
                    *kept = Some(KeptLayout { doc: shown, layout, pages: pages.clone(), trail });
                    return pages;
                }
            }
        }
        let (pages, trail) = bc_core::format::format_traced(&shown, &layout, styles);
        let pages = std::rc::Rc::new(pages);
        *kept = Some(KeptLayout { doc: shown, layout, pages: pages.clone(), trail });
        pages
    })
}

thread_local! {
    /// The editing area as it is shown: the active document over its laid-out pages, or its coded rows.
    static AREA: std::cell::RefCell<Option<bc_core::editor::Editor>> = const { std::cell::RefCell::new(None) };
    /// What the last Page Up or Page Down keeps for the next (Editor::move_page).
    static PAGE_PLACE: std::cell::Cell<Option<(usize, usize, usize)>> = const { std::cell::Cell::new(None) };
}

/// The editing area's text, as the desktop program shows it (bc_core::fview): the document's laid-out page lines, its
/// codes hidden, or in the coded view (`codes`) its rows with the codes in their display forms. Nothing when it is what
/// the last call gave. The functions `area_...` below are about this text.
#[wasm_bindgen]
pub fn area_text(text: &str, cells: u32, lines: u32, braille: bool, codes: bool) -> Option<String> {
    let width = if braille { 42 } else { 65 };
    let shown = shown_of(text);
    AREA.with(|area| {
        let mut area = area.borrow_mut();
        let same = area.as_ref().is_some_and(|e| e.coded == codes && e.coded_width == width && e.doc == shown);
        if same && codes {
            return None;
        }
        // The pages kept here would have to be copied for an edit.
        if !same {
            *area = None;
        }
        let pages = (!codes).then(|| laid_out(text, cells, lines, braille));
        if let (Some(e), Some(p)) = (area.as_ref(), &pages) {
            if std::rc::Rc::ptr_eq(&e.pages, p) {
                return None;
            }
        }
        let e = bc_core::editor::Editor::over(shown, page_layout(cells, lines, braille), pages, width);
        // The line feed after the last page line would show as a line more.
        let text = if codes { e.view.text.as_str() } else { e.view.text.strip_suffix('\n').unwrap_or(&e.view.text) };
        let text = text.to_string();
        *area = Some(e);
        Some(text)
    })
}

/// The codes the coded view shows, as UTF-16 [from, to] pairs in the area's text.
#[wasm_bindgen]
pub fn area_codes() -> Vec<u32> {
    AREA.with(|area| {
        let area = area.borrow();
        area.as_ref().map_or_else(Vec::new, |e| utf16_pairs(&e.view.text, &e.view.codes))
    })
}

/// The lines of the area's text (from 0) that a page after the first begins with.
#[wasm_bindgen]
pub fn area_page_lines() -> Vec<u32> {
    AREA.with(|area| {
        let area = area.borrow();
        let Some(e) = area.as_ref().filter(|e| !e.coded) else { return Vec::new() };
        let mut line = 0;
        e.pages
            .iter()
            .map(|p| {
                line += p.lines.len() as u32;
                line
            })
            .take(e.pages.len().saturating_sub(1))
            .collect()
    })
}

/// The number on its page of each line of the area's text from `first` to `last`, 0 for one that holds nothing of the
/// document.
#[wasm_bindgen]
pub fn area_line_numbers(first: usize, last: usize) -> Vec<u32> {
    AREA.with(|area| {
        let area = area.borrow();
        let Some(e) = area.as_ref().filter(|e| !e.coded) else { return Vec::new() };
        let lines = e.pages.iter().flat_map(|p| p.lines.iter().enumerate());
        let number = |(l, line): (usize, &bc_core::format::Line)| if line.sources.any() || !line.marks.is_empty() { l as u32 + 1 } else { 0 };
        lines.skip(first).take((last + 1).saturating_sub(first)).map(number).collect()
    })
}

/// The pictures on lines `first` to `last` of the area's text, as JSON [[line it starts on, its drawing], ...] with the
/// drawing of `picture_drawing` at line height `h` and text width `avail`.
#[wasm_bindgen]
pub fn area_pictures(first: usize, last: usize, h: i32, avail: i32) -> String {
    AREA.with(|area| {
        let area = area.borrow();
        let Some(e) = area.as_ref().filter(|e| !e.coded) else { return "[]".to_string() };
        let mut out = Vec::new();
        let mut before = None;
        for (row, line) in e.pages.iter().flat_map(|p| &p.lines).enumerate().take(last + 1) {
            let here = line.graphic.as_ref().map(|g| g.0);
            if let Some((_, picture)) = line.graphic.as_ref().filter(|_| here != before) {
                if row + picture.height_lines() as usize > first {
                    out.push(serde_json::json!([row, drawing(picture, h, avail)]));
                }
            }
            before = here;
        }
        serde_json::Value::Array(out).to_string()
    })
}

/// The document's UTF-16 place that place `at` of the area's text stands for.
#[wasm_bindgen]
pub fn area_to_document(at: u32) -> u32 {
    AREA.with(|area| {
        let area = area.borrow();
        let Some(e) = area.as_ref() else { return at };
        utf16_pos(&e.doc.text, e.view.to_document(&e.pages, char_pos(&e.view.text, at)))
    })
}

/// The UTF-16 place of the area's text where the document's place `at` shows.
#[wasm_bindgen]
pub fn area_place(at: u32) -> u32 {
    AREA.with(|area| {
        let area = area.borrow();
        let Some(e) = area.as_ref() else { return at };
        utf16_pos(&e.view.text, e.view.to_view(&e.pages, char_pos(&e.doc.text, at)))
    })
}

/// A key that moves the caret from the document's UTF-16 place `caret`, the selection's other end at `anchor`, with
/// `extend` for Shift, as the desktop program moves it (bc_core::editor::Move): "right", "word-left" and so on. Answers the new caret and anchor.
#[wasm_bindgen]
pub fn area_move(key: &str, caret: u32, anchor: u32, extend: bool) -> Vec<u32> {
    use bc_core::editor::Move;
    AREA.with(|area| {
        let mut area = area.borrow_mut();
        let to = match key {
            "right" => Move::Right,
            "left" => Move::Left,
            "up" => Move::Up,
            "down" => Move::Down,
            "home" => Move::Home,
            "end" => Move::End,
            "word-right" => Move::WordRight,
            "word-left" => Move::WordLeft,
            "paragraph-up" => Move::ParagraphUp,
            "paragraph-down" => Move::ParagraphDown,
            "document-start" => Move::DocStart,
            "document-end" => Move::DocEnd,
            _ => return vec![caret, anchor],
        };
        let Some(e) = area.as_mut() else { return vec![caret, anchor] };
        e.stand(char_pos(&e.doc.text, caret), char_pos(&e.doc.text, anchor));
        e.move_caret(to, extend);
        vec![utf16_pos(&e.doc.text, e.caret), utf16_pos(&e.doc.text, e.anchor)]
    })
}

/// The word a double click at the document's place `at` selects (bc_core::editor::Editor::select_word_at), [from, to].
#[wasm_bindgen]
pub fn area_word(at: u32) -> Vec<u32> {
    AREA.with(|area| {
        let mut area = area.borrow_mut();
        let Some(e) = area.as_mut() else { return vec![at, at] };
        e.select_word_at(char_pos(&e.doc.text, at));
        vec![utf16_pos(&e.doc.text, e.anchor), utf16_pos(&e.doc.text, e.caret)]
    })
}

/// Page Up and Page Down in the area (bc_core::editor::Editor::move_page), the places as for area_move; `rows` is the
/// number of rows in sight.
#[wasm_bindgen]
pub fn area_page(mode: usize, down: bool, extend: bool, rows: usize, caret: u32, anchor: u32) -> Vec<u32> {
    AREA.with(|area| {
        let mut area = area.borrow_mut();
        let Some(e) = area.as_mut() else { return vec![caret, anchor] };
        e.stand(char_pos(&e.doc.text, caret), char_pos(&e.doc.text, anchor));
        PAGE_PLACE.with(|k| k.set(e.move_page(mode, down, extend, rows, k.get())));
        vec![utf16_pos(&e.doc.text, e.caret), utf16_pos(&e.doc.text, e.anchor)]
    })
}

/// Whether Backspace at the document's place `caret` is refused with a beep: after a table's code, in the formatted view.
#[wasm_bindgen]
pub fn area_backspace_refused(caret: u32) -> bool {
    AREA.with(|area| {
        let mut area = area.borrow_mut();
        let Some(e) = area.as_mut() else { return false };
        let caret = char_pos(&e.doc.text, caret);
        e.stand(caret, caret);
        e.backspace_refused()
    })
}

/// The page layout a document is laid out with: its page size and the active document's page numbering.
fn page_layout(cells: u32, lines: u32, braille: bool) -> bc_core::format::Layout {
    let (c, l) = (cells.max(1) as usize, lines.max(1) as usize);
    let mut layout = if braille { bc_core::format::Layout::braille(c, l) } else { bc_core::format::Layout::print(c, l) };
    let n = NUMBERING.with(|c| c.get());
    layout.numbers_even = bc_core::format::Corner::from_code(n[0]);
    layout.numbers_odd = bc_core::format::Corner::from_code(n[1]);
    layout.print_numbers_even = bc_core::format::Corner::from_code(n[2]);
    layout.print_numbers_odd = bc_core::format::Corner::from_code(n[3]);
    layout.first_number_shown = n[4].max(1) as usize;
    layout.hyphen = HYPHEN.with(|h| h.borrow().clone());
    if braille {
        (layout.separate_graphics, layout.index_graphics, layout.interpoint_graphics) = PICTURES.with(|p| p.get());
    }
    layout
}

/// Tab and Shift+Tab in the editor (bc_core style_level::tab_move): in a table the place of the next cell, or of the
/// one before, as a UTF-16 place; -1 outside a table's cells, where Tab types the tab code.
#[wasm_bindgen]
pub fn editor_tab_move(caret: u32, back: bool) -> i32 {
    EDITOR.with(|e| {
        let e = e.borrow();
        let t = &e.shown.text;
        let c = e.shown.slice(0, char_pos(t, caret)).to_running().chars().count();
        let running = e.shown.to_running();
        match bc_core::style_level::tab_move(&running, c, back) {
            Some(r) => utf16_pos(t, Shown::from_running(&running.chars().take(r).collect::<String>()).text.chars().count()) as i32,
            None => -1,
        }
    })
}

/// Alt+Up and Alt+Down in the editor (bc_core style_level::row_move): in a table the place of the cell above, or
/// `down` of the one below, as a UTF-16 place; -1 with no such cell, -2 outside a table's cells.
#[wasm_bindgen]
pub fn editor_row_move(caret: u32, down: bool) -> i32 {
    EDITOR.with(|e| {
        let e = e.borrow();
        let running = e.shown.to_running();
        let at = e.shown.running_place(char_pos(&e.shown.text, caret));
        match bc_core::style_level::row_move(&running, at, down) {
            Some(Some(r)) => utf16_pos(&e.shown.text, Shown::shown_place(&running, r)) as i32,
            Some(None) => -1,
            None => -2,
        }
    })
}

/// Layout, Style Level + and - on the editor's text (bc_core style_level, spec 34), with the selection's anchor and
/// the caret as UTF-16 places and the document laid out `cells` by `lines`. Answers JSON {"text", "anchor",
/// "caret" (UTF-16), "beep", "changed"}; inside a table {"caret", "beep"} for the cell move.
#[wasm_bindgen]
pub fn editor_style_level(step: i32, anchor: u32, caret: u32, cells: u32, lines: u32, braille: bool) -> String {
    use bc_core::style_level as sl;
    EDITOR.with(|e| {
        let mut e = e.borrow_mut();
        let t = e.shown.text.clone();
        let to_running = |u: u32| e.shown.slice(0, char_pos(&t, u)).to_running().chars().count();
        let (a, c) = (to_running(anchor), to_running(caret));
        let running = e.shown.to_running();
        let place = |r: usize, text: &str| Shown::from_running(&text.chars().take(r).collect::<String>()).text.chars().count();
        // In a table from its first cell on (the reference's FUN_00d9f5c0): before the table's start code the caret
        // is in the text.
        if bc_core::table_cmd::table_at(&running, c).is_some_and(|t| c >= t.1) {
            return match sl::cell_move(&running, c, step > 0) {
                Some(r) => serde_json::json!({ "caret": utf16_pos(&t, place(r, &running)), "beep": false }).to_string(),
                None => serde_json::json!({ "beep": true }).to_string(),
            };
        }
        let pages = bc_core::format::format(&e.shown, &page_layout(cells, lines, braille), layout_styles().as_deref());
        let at = char_pos(&t, caret);
        let (page, line, _) = bc_core::format::locate(&pages, at);
        let page_start = pages.get(page.saturating_sub(1)).map_or(0, |p| p.start);
        let start_r = e.shown.slice(0, page_start).to_running().chars().count();
        // The [hi] limit in force is read at the first place of the caret's formatted line (spec 34 8.1).
        let line_start = pages
            .get(page.saturating_sub(1))
            .and_then(|p| p.lines.get(line.saturating_sub(1)))
            .and_then(|l| l.sources.first())
            .map_or(at, |s| s.min(at));
        let line_r = e.shown.slice(0, line_start).to_running().chars().count();
        let (page_style, max) = (sl::page_style(&running, start_r), sl::max_level_with(&running, line_r, layout_styles().as_deref()));
        let out = sl::change(&running, a, c, anchor != caret, step, start_r, page_style, max);
        if out.changed {
            e.shown = Shown::from_running(&out.running);
        }
        let text = e.shown.text.clone();
        serde_json::json!({
            "text": text,
            "anchor": utf16_pos(&text, place(out.anchor, &out.running)),
            "caret": utf16_pos(&text, place(out.caret, &out.running)),
            "beep": out.beep,
            "changed": out.changed,
        })
        .to_string()
    })
}

/// How many pages a document takes laid out `cells` by `lines`.
#[wasm_bindgen]
pub fn page_count(text: &str, cells: u32, lines: u32, braille: bool) -> usize {
    laid_out(text, cells, lines, braille).len()
}

/// Printer Setup's typed page size checked: JSON [lines, chars, corrected field (0 none,
/// 1 lines, 2 chars)].
#[wasm_bindgen]
pub fn printer_page_check(lines: &str, chars: &str) -> String {
    let (l, c, f) = bc_core::printer_setup::page_size_check(lines, chars);
    serde_json::json!([l, c, f]).to_string()
}

/// Question 1000 for a corrected page size.
#[wasm_bindgen]
pub fn printer_page_question(lines: u32, chars: u32) -> String {
    bc_core::printer_setup::page_size_question(lines, chars)
}

/// Whether two of a document's pages carry the same page number (File Print and File Emboss then offer no
/// page-number range).
#[wasm_bindgen]
pub fn page_numbers_repeat(text: &str, cells: u32, lines: u32, braille: bool) -> bool {
    bc_core::format::numbers_repeat(&laid_out(text, cells, lines, braille))
}

/// A page range as the Print and Emboss dialogs take it ("1-7,b,9"), for a document of `page_count` pages, as JSON:
/// {"kind": "pages" | "malformed" | "empty" | "none", "pages": [index or -1 for a blank page], "missing", "repeated"}.
#[wasm_bindgen]
pub fn parse_range(text: &str, page_count: usize) -> String {
    range_json(bc_core::range::parse_range(text, page_count, None))
}

/// A page range of page numbers (Print or Braille page numbers), matched against the pages' own numbers of
/// `document` laid out `cells` by `lines`; JSON as parse_range.
#[wasm_bindgen]
pub fn parse_page_numbers(text: &str, document: &str, cells: u32, lines: u32, braille: bool) -> String {
    let numbers: Vec<_> = laid_out(document, cells, lines, braille).iter().map(|p| p.number).collect();
    range_json(bc_core::range::parse_range(text, numbers.len(), Some(&numbers)))
}

fn range_json((range, missing, repeated): (bc_core::range::Range, bool, bool)) -> String {
    use bc_core::range::Range;
    let (kind, pages) = match range {
        Range::Pages(p) => ("pages", p.iter().map(|x| x.map_or(-1, |n| n as i64)).collect()),
        Range::Malformed => ("malformed", Vec::new()),
        Range::Empty => ("empty", Vec::new()),
        Range::NoneFound => ("none", Vec::new()),
    };
    serde_json::json!({"kind": kind, "pages": pages, "missing": missing, "repeated": repeated}).to_string()
}

/// The embosser models (embossers.txt, and the user's own models if any), for Embosser Setup and File Emboss.
#[wasm_bindgen]
pub struct Embossers(bc_core::embossers::Catalog);

#[wasm_bindgen]
impl Embossers {
    #[wasm_bindgen(constructor)]
    pub fn new(shipped: &str, user: Option<String>) -> Result<Embossers, JsError> {
        bc_core::embossers::Catalog::from_texts(shipped, user.as_deref()).map(Embossers).map_err(error)
    }

    /// Every model as the setup lists it, sort-to-top models first.
    pub fn names(&self) -> Vec<String> {
        self.0.names()
    }

    /// A new setup of a listed model with the model's own values, as JSON (the shape the desktop program keeps).
    pub fn new_setup(&self, label: &str, european: bool) -> String {
        serde_json::to_string(&Setup::for_model(&self.0, label, european)).unwrap_or_default()
    }

    /// The forms of a listed model as JSON: [{"id", "name", "cells", "lines"}], cells and lines being the most the
    /// form takes.
    pub fn forms(&self, label: &str) -> String {
        let forms: Vec<_> = find_model(&self.0, label)
            .map(|m| m.forms.iter().map(|f| serde_json::json!({"id": f.id, "name": form_name(&f.id), "cells": f.maximum.0, "lines": f.maximum.1})).collect())
            .unwrap_or_default();
        serde_json::Value::Array(forms).to_string()
    }

    /// A model's driver name (Generic, Index, Enabling and the like).
    pub fn driver(&self, label: &str) -> String {
        find_model(&self.0, label).map(|m| m.driver().to_string()).unwrap_or_default()
    }

    /// The driver a setup of a model uses with Legacy Mode `tiger_legacy` (bc_core::emboss_setup::driver_for).
    pub fn setup_driver(&self, label: &str, tiger_legacy: bool) -> String {
        let model = find_model(&self.0, label);
        model.map(|m| bc_core::emboss_setup::driver_for(m, tiger_legacy).to_string()).unwrap_or_default()
    }

    /// Whether a model has a flag (CanDoInterpoint, TranSend and the like).
    pub fn flag(&self, label: &str, key: &str) -> bool {
        find_model(&self.0, label).is_some_and(|m| m.flag(key))
    }

    /// The Picture items for the code at the caret (its text between brackets, empty for none) and the model `label`:
    /// JSON [[id, enabled, checked], ...] (bc_core::picture::menu_state).
    pub fn picture_menu(&self, label: &str, code: &str) -> String {
        let caps = find_model(&self.0, label).map(bc_core::picture::Caps::of).unwrap_or_default();
        serde_json::json!(bc_core::picture::menu_state(Some(code).filter(|c| !c.is_empty()), caps)).to_string()
    }

    /// The dot resolutions a picture made from an image can take with model `label`, as their places in the list (0
    /// for 2.5 mm, 1 for 2.0, 2 for 1.6): those it can emboss, or all when it has none or is not known.
    pub fn picture_resolutions(&self, label: &str) -> Vec<u32> {
        let caps = find_model(&self.0, label).map(bc_core::picture::Caps::of).unwrap_or_default();
        caps.usable().into_iter().map(|r| r as u32).collect()
    }

    /// A model's number property (SubModel and the like); 0 when it has none.
    pub fn number(&self, label: &str, key: &str) -> i32 {
        find_model(&self.0, label).and_then(|m| m.number(key)).unwrap_or(0) as i32
    }

    /// The Device Settings version list for a model, as JSON {items, first, single}
    /// (bc_core::emboss_setup::version_list).
    pub fn version_list(&self, label: &str) -> String {
        let (items, first, single) = bc_core::emboss_setup::version_list(&self.0, label);
        serde_json::json!({ "items": items, "first": first, "single": single }).to_string()
    }

    /// A setup given as JSON after a change of its model to `label` on the setup sheet (spec 25 18.3), as JSON.
    pub fn with_model(&self, setup: &str, label: &str, european: bool) -> Result<String, JsError> {
        let s: Setup = serde_json::from_str(setup).map_err(|e| JsError::new(&e.to_string()))?;
        Ok(serde_json::to_string(&s.with_model(&self.0, label, european)).unwrap_or_default())
    }

    /// The ports Write to Port lists for a model (spec 25 16.1); none for an unknown model.
    pub fn ports(&self, label: &str) -> Vec<String> {
        bc_core::emboss_setup::ports(find_model(&self.0, label))
    }

    /// The output encodings a model offers.
    pub fn encodings(&self, label: &str) -> Vec<String> {
        find_model(&self.0, label).map(|m| m.encodings().iter().map(|s| s.to_string()).collect()).unwrap_or_default()
    }

    /// The checks before an embossing job (spec 25 9.1) for a setup and a document layout given as JSON: "" when the
    /// job may go ahead, else "stop:" or "ask:" and the message (2364 stops the job, 2362 is a Yes/No question).
    pub fn check(&self, setup: &str, layout: &str, cells: u32, lines: u32) -> Result<String, JsError> {
        use bc_core::emboss_setup::{check, does_not_fit_message, form_not_defined_message, Check};
        let (s, l) = parse(setup, layout)?;
        let Some(model) = find_model(&self.0, &s.model) else { return Ok("stop:Embosser not found.".into()) };
        let (setup_name, form) = (s.shown_name(), form_name(&l.form));
        Ok(match check(&s, model, &l, cells, lines) {
            Check::Ready => String::new(),
            Check::FormNotDefined => format!("stop:{}", form_not_defined_message(&setup_name, &form, cells, lines)),
            Check::DoesNotFit => format!("ask:{}", does_not_fit_message(&setup_name, &form, cells, lines)),
        })
    }

    /// The bytes of an embossing job: a document (`braille` or print) laid out `cells` by `lines`, the chosen pages (indexes, -1 for a
    /// blank page; empty for every page), `copies` times, through a setup and layout given as JSON. `encoding` is the
    /// byte for each of the 64 cells in the setup's output encoding, or empty for North American English. `pass_sides` is
    /// the braille pass's sides (spec 25 19.2): 0 every side, 1 the fronts, 2 the backs. `month` is this month (0
    /// January), which the Interpoint 55's Auto Rotate vertical shift follows.
    #[allow(clippy::too_many_arguments)]
    pub fn job(&self, setup: &str, layout: &str, text: &str, braille: bool, cells: u32, lines: u32, copies: u32, pages: Vec<i32>, encoding: Vec<u8>, pass_sides: u8, month: u32, ink: &str) -> Result<Vec<u8>, JsError> {
        let (options, sides, which) =
            self.job_input(setup, layout, text, braille, (cells, lines, copies), pages, encoding, pass_sides, ink)?;
        if let Some(bytes) = self.elekul_job(setup, layout, &options, &sides, copies, month)? {
            return Ok(bytes);
        }
        // The Typewriter driver's messages go as their bytes, without the status and answer: a browser has no FTDI
        // library to answer them (spec 25 21), which is BrailleCraft's own choice (spec A17.9).
        if options.typewriter {
            return Ok(bc_core::emboss::typewriter_job(&options, &sides, copies, which).concat());
        }
        Ok(bc_core::emboss::job_sides(&options, &sides, copies, which))
    }

    /// A Tiger setup (not in Legacy Mode) whose output is a printer is driven through the system's printer driver,
    /// which embosses what is drawn (spec 06 section 9.6), as the desktop program draws it: JSON {"pages": [[x, y,
    /// ...] for each side, in hundredths of a millimetre from the printable area's top left], "dot": the dot's
    /// width, "ink": the print of each side, on a Tiger that prints it, "face" and "size" its font and tenths of a
    /// point}, with the Tiger's settings that no dialog shows (`own`, an object of texts), which the page draws and prints through the
    /// browser; empty for any other setup.
    #[allow(clippy::too_many_arguments)]
    pub fn tiger_job(&self, setup: &str, layout: &str, text: &str, braille: bool, cells: u32, lines: u32, copies: u32, pages: Vec<i32>, encoding: Vec<u8>, pass_sides: u8, _month: u32, ink: &str, own: &str) -> Result<String, JsError> {
        let (s, l) = parse(setup, layout)?;
        let model = find_model(&self.0, &s.model).ok_or_else(|| JsError::new("Embosser not found."))?;
        let own: std::collections::HashMap<String, String> = serde_json::from_str(own).unwrap_or_default();
        let own = bc_core::emboss::TigerOwn::read(|k| own.get(k).cloned());
        if s.driver(model) != bc_core::emboss_setup::TIGER_DRIVER || !matches!(s.output, bc_core::emboss_setup::Output::Printer(_)) {
            return Ok(String::new());
        }
        let (options, sides, _) = self.job_input(setup, layout, text, braille, (cells, lines, copies), pages, encoding, pass_sides, ink)?;
        // With a banner page the copies are drawn, as it goes before the first alone.
        let drawn = if options.banner.is_some() { copies.max(1) } else { 1 };
        let (pages, prints) = bc_core::emboss::tiger_job(&options, &bc_core::emboss_setup::tiger_sheet(model, &l, &own), &sides, drawn);
        let pages: Vec<Vec<u32>> = pages.into_iter().map(|p| p.into_iter().flat_map(|(x, y)| [x, y]).collect()).collect();
        // The print, on a Tiger that prints ink, in twips.
        let ink: Vec<Vec<serde_json::Value>> = prints
            .into_iter()
            .map(|side| side.into_iter().map(|i| serde_json::json!({ "x": i.x, "top": i.top, "bottom": i.bottom, "width": i.width, "text": i.text })).collect())
            .collect();
        // INFERENCE: 1.5 mm dots, as the desktop program draws them; the driver turns what is drawn into its own dots.
        Ok(serde_json::json!({ "pages": pages, "ink": ink, "face": own.face, "size": own.size, "dot": 150, "copies": copies.max(1) / drawn }).to_string())
    }

    /// The same job as `job`, in the pieces it is sent in a page at a time (the progress window shows each page and
    /// Cancel stops the job between pages): JSON {"pages": the page number of each page piece, "labels": each one's
    /// own number as the page shows it, "pieces": the start
    /// codes, each page, the end codes, as byte arrays}. A Typewriter job is one piece with no page.
    #[allow(clippy::too_many_arguments)]
    pub fn job_pieces(
        &self,
        setup: &str,
        layout: &str,
        text: &str,
        braille: bool,
        cells: u32,
        lines: u32,
        copies: u32,
        pages: Vec<i32>,
        encoding: Vec<u8>,
        pass_sides: u8,
        month: u32,
        ink: &str,
    ) -> Result<String, JsError> {
        let chosen = pages.clone();
        let (options, sides, which) =
            self.job_input(setup, layout, text, braille, (cells, lines, copies), pages, encoding, pass_sides, ink)?;
        // The Interpoint 55 job is built whole and sent in one piece (spec B30).
        if let Some(all) = self.elekul_job(setup, layout, &options, &sides, copies, month)? {
            return Ok(serde_json::json!({ "pages": [], "pieces": [all] }).to_string());
        }
        if options.typewriter {
            let all = bc_core::emboss::typewriter_job(&options, &sides, copies, which).concat();
            return Ok(serde_json::json!({ "pages": [], "pieces": [all] }).to_string());
        }
        let p = bc_core::emboss::job_pieces(&options, &sides, copies, which);
        let numbers: Vec<usize> = p.sides.iter().map(|s| s.0).collect();
        // Each page piece's page by its own number (p2, III), for the progress window; none for a blank side.
        let laid = laid_out(text, cells, lines, braille);
        let own = |k: usize| if chosen.is_empty() { laid.get(k) } else { chosen.get(k).and_then(|&i| usize::try_from(i).ok()).and_then(|i| laid.get(i)) };
        let labels: Vec<Option<String>> = numbers.iter().map(|n| n.checked_sub(1).and_then(own).map(|page| page.number.label())).collect();
        let mut pieces = vec![p.start];
        pieces.extend(p.sides.into_iter().map(|s| s.1));
        pieces.push(p.end);
        Ok(serde_json::json!({ "pages": numbers, "labels": labels, "pieces": pieces }).to_string())
    }

    /// An Interpoint 55 setup's job (spec B30): the driver's own rendering, as P55 XML text to a file named .x55,
    /// .xml or .txt, else the escape protocol. None for any other driver. The Interpoint 55 tool is not run in a
    /// browser.
    fn elekul_job(&self, setup: &str, layout: &str, options: &bc_core::emboss::Options, sides: &[Option<Vec<String>>], copies: u32, month: u32) -> Result<Option<Vec<u8>>, JsError> {
        use bc_core::emboss_p55 as p55;
        let (s, l) = parse(setup, layout)?;
        Ok(p55::elekul_form(&self.0, &s, &l).map(|(_, form)| p55::job(&s, form, options, sides, copies, p55::output_file(&s), month).joined()))
    }

    /// What a job is made from: its options, its sides and the sides the pass sends.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn job_input(
        &self,
        setup: &str,
        layout: &str,
        text: &str,
        braille: bool,
        (cells, lines, copies): (u32, u32, u32),
        pages: Vec<i32>,
        encoding: Vec<u8>,
        pass_sides: u8,
        ink: &str,
    ) -> Result<(bc_core::emboss::Options, Vec<Option<Vec<String>>>, bc_core::emboss::Sides), JsError> {
        let (s, l) = parse(setup, layout)?;
        let model = find_model(&self.0, &s.model).ok_or_else(|| JsError::new("Embosser not found."))?;
        PICTURES.with(|p| p.set(s.picture_layout(model, l.interpoint)));
        let laid = laid_out(text, cells, lines, braille);
        let side = |p: &bc_core::format::Page| bc_core::picture::side_lines(p, |t| t.to_string());
        let sides: Vec<Option<Vec<String>>> = if pages.is_empty() {
            laid.iter().map(|p| Some(side(p))).collect()
        } else {
            pages.iter().map(|&i| usize::try_from(i).ok().and_then(|i| laid.get(i)).map(side)).collect()
        };
        let encoding = <[u8; 64]>::try_from(encoding.as_slice()).ok();
        let mut options = bc_core::emboss_setup::job_options(&s, model, &l, cells, lines, copies, encoding);
        if options.ink.is_some() && !ink.is_empty() {
            // Each side's lines, each run of print with its cell (own_ink in the page).
            let sides: Vec<Vec<Vec<(usize, String)>>> = serde_json::from_str(ink).map_err(error)?;
            let drawn = options.own.as_ref().and_then(|o| o.strips()).map_or_else(Vec::new, |strips| {
                INK_FONT.with_borrow(|font| {
                    let font = (!font.is_empty()).then_some((font.as_slice(), 0));
                    sides.iter().map(|side| side.iter().map(|line| bc_core::emboss_ink::draw_line(font, line, strips)).collect()).collect()
                })
            });
            options.ink = Some(bc_core::emboss_ink::Ink { sides, drawn });
        }
        if l.banner {
            let (title, date) = BANNER.with_borrow(Clone::clone);
            options.banner = Some(bc_core::emboss_banner::side(&title, &date, copies, cells, lines));
        }
        let which = match pass_sides {
            1 => bc_core::emboss::Sides::Fronts,
            2 => bc_core::emboss::Sides::Backs,
            _ => bc_core::emboss::Sides::All,
        };
        Ok((options, sides, which))
    }

    /// Whether File, Emboss shows the TranSend SE dialog (1038, spec 25 17.1): a TranSend model whose setup names an
    /// ink printer (audit print-emboss E13).
    pub fn transend(&self, setup: &str) -> Result<bool, JsError> {
        let s: Setup = serde_json::from_str(setup).map_err(error)?;
        Ok(find_model(&self.0, &s.model).is_some_and(|m| m.flag("TranSend")) && !s.ink_printer.trim().is_empty())
    }

    /// The ink pass of an embossing job (spec 25 14.3, 14.5, 17.4 and 17.7), as the desktop program places it: for each
    /// chosen page (`pages`, from 0; empty for all), in the job's order, each run of cells of its lines placed in twips
    /// by the setup's ink adjustments and the page layout; with interpoint, even-numbered pages are back pages. JSON
    /// {"face": the setup's interline font, "height": the font's cell height in twips, "pages": [[{"x", "top",
    /// "bottom", "width", "fill": a fill row's full stops or null, "source": what its print is made from as running
    /// text (its span of the text with codes, or its cells for a run with no span), "spaced": whether the text has a
    /// space before the span's end}]]}.
    /// The page back-translates each run (bc_core::ink::page_items, made in two halves here because the page's
    /// translation is asynchronous). `text` is the document's text as files keep it; `font_size` and `vshift` are the
    /// ink_font_size and ink_vshift settings of the setup's TranSend SE font size (-1 when not set).
    #[allow(clippy::too_many_arguments)]
    pub fn ink_pass(&self, setup: &str, layout: &str, text: &str, braille: bool, cells: u32, lines: u32, pages: Vec<i32>, font_size: i32, vshift: i32) -> Result<String, JsError> {
        use bc_core::ink;
        let (s, l) = parse(setup, layout)?;
        let model = find_model(&self.0, &s.model).ok_or_else(|| JsError::new("Embosser not found."))?;
        let laid = laid_out(text, cells, lines, braille);
        let shown = shown_of(text);
        let chars: Vec<char> = shown.text.chars().collect();
        let set = |v: i32| (v >= 0).then_some(v);
        let (height, vshift) = ink::ink_font(s.transend_font_size, model.driver() == "Emb_IndexEmbosserDriver", set(font_size), set(vshift));
        let prog = |cid: i32| s.device_other.iter().find(|(c, _)| *c == cid).and_then(|(_, v)| v.trim().parse::<i32>().ok()).unwrap_or(0);
        let form = model.forms.iter().find(|f| f.id == l.form);
        let place = ink::Placement {
            binding: l.binding as i32,
            left_prog: prog(27),
            top_margin: l.top_margin as i32,
            top_prog: prog(33),
            cells: cells as i32,
            form_cells: form.map_or(cells as i32, |f| f.maximum.0 as i32),
            form_width: form.map_or(85, |f| f.width as i32),
            adjust_h: s.ink_adjust_h,
            adjust_v: s.ink_adjust_v,
            vshift,
        };
        // A side with no page (a blank one of a chosen range) keeps its place, with no ink.
        let chosen: Vec<Option<usize>> = if pages.is_empty() { (0..laid.len()).map(Some).collect() } else { pages.iter().map(|&i| usize::try_from(i).ok()).collect() };
        let end_of = |p: usize| Some((p + 1).min(chars.len()));
        let out: Vec<serde_json::Value> = chosen
            .iter()
            .enumerate()
            .map(|(k, &p)| {
                let Some(page) = p.and_then(|p| laid.get(p)) else { return serde_json::json!([]) };
                let back = l.interpoint && (k + 1) % 2 == 0;
                let side = bc_core::picture::side_lines(page, |t| t.to_string());
                let mut items = Vec::new();
                for (n, line) in side.iter().enumerate() {
                    for run in ink::runs_mapped(line, page.lines.get(n).map(|l| &l.sources), end_of) {
                        let (top, bottom) = place.rows(n as i32);
                        let fill = run.fill().filter(|_| run.source.is_none());
                        let spaced = run.source.and_then(|(_, e)| e.checked_sub(1)).and_then(|i| chars.get(i)) == Some(&' ');
                        items.push(serde_json::json!({
                            "line": n, "cell": run.start,
                            "x": place.x(place.column(run.start as i32, back)), "top": top, "bottom": bottom, "width": place.width(),
                            "fill": fill, "source": run.source.map_or_else(|| Shown::plain(&run.cells), |(a, b)| shown.slice(a, b)).to_running(), "spaced": spaced,
                        }));
                    }
                }
                serde_json::Value::Array(items)
            })
            .collect();
        Ok(serde_json::json!({ "face": s.interline_font, "height": height, "pages": out }).to_string())
    }

    /// How the embosser prints each braille line's print itself with this setup and layout (bc_core::emboss_ink): 0 it
    /// does not, 1 it does, 2 it takes the print as a picture, drawn with the font given to set_ink_font.
    pub fn own_ink(&self, setup: &str, layout: &str) -> Result<u8, JsError> {
        let (s, l) = parse(setup, layout)?;
        let Some(model) = find_model(&self.0, &s.model) else { return Ok(0) };
        let options = bc_core::emboss_setup::job_options(&s, model, &l, 0, 0, 1, None);
        Ok(match options.own.as_ref().and_then(|o| o.strips()) {
            _ if options.ink.is_none() => 0,
            Some(_) => 2,
            None => 1,
        })
    }

    /// The font file the print is drawn with.
    pub fn set_ink_font(&self, font: Vec<u8>) {
        INK_FONT.set(font);
    }

    /// The document's name and the date and time (the month from 1) a banner page has.
    pub fn set_banner(&self, title: &str, year: i32, month: u32, day: u32, hour: u32, minute: u32) {
        BANNER.set((title.to_string(), bc_core::emboss_banner::date(year, month, day, hour, minute)));
    }

    /// Gives the core the active document's embosser setup (empty for none) and its interpoint choice, which a braille
    /// document's pictures are laid out by.
    pub fn set_pictures(&self, setup: &str, interpoint: bool) {
        let of = serde_json::from_str::<Setup>(setup).ok();
        let now = of.as_ref().and_then(|s| Some(s.picture_layout(find_model(&self.0, &s.model)?, interpoint)));
        PICTURES.with(|p| p.set(now.unwrap_or_default()));
    }

    /// Whether a job through this setup and layout is embossed in two passes, fronts then backs (spec 25 19.1): a
    /// ManualInterpoint model with interpoint on (the web File Emboss dialog leaves every pass flag set).
    pub fn manual_interpoint(&self, setup: &str, layout: &str) -> Result<bool, JsError> {
        let (s, l) = parse(setup, layout)?;
        let Some(model) = find_model(&self.0, &s.model) else { return Ok(false) };
        let options = bc_core::emboss_setup::job_options(&s, model, &l, 0, 0, 1, None);
        Ok(model.flag("ManualInterpoint") && options.interpoint)
    }

    /// The byte a setup's embosser sends over a serial port when a new sheet is in, waited for before each page; none
    /// where the message asks for the sheet.
    pub fn sheet_byte(&self, setup: &str) -> Option<u8> {
        let s: Setup = serde_json::from_str(setup).ok()?;
        s.sheet_byte(find_model(&self.0, &s.model)?)
    }

    /// Embosser Setup's page block corrected to a setup (an empty `setup` for "(No Target Embosser)") as the
    /// reference corrects it: JSON { layout, cells, lines }, as `block` is.
    pub fn fit_block(&self, setup: &str, block: &str) -> Result<String, JsError> {
        self.with_block(setup, block, |target, b| bc_core::emboss_setup::fit_block(target, b))
    }

    /// The page with the lines and cells its paper is meant for (emboss_sheet::page_of_form).
    pub fn page_of_form(&self, setup: &str, block: &str) -> Result<String, JsError> {
        self.with_block(setup, block, |target, b| match target {
            Some(target) => bc_core::emboss_sheet::page_of_form(target, b),
            None => b.clone(),
        })
    }

    /// The page on the setup's embosser, on the setup's own paper when the embosser does not have the page's
    /// (emboss_sheet::page_on).
    pub fn page_on(&self, setup: &str, block: &str) -> Result<String, JsError> {
        self.with_block(setup, block, |target, b| match target {
            Some((s, m)) => bc_core::emboss_sheet::page_on(s, m, b),
            None => bc_core::emboss_setup::fit_block(None, b),
        })
    }

    /// The page a new setup starts with (emboss_sheet::new_page); "null" for a setup of an unknown model.
    pub fn new_page(&self, setup: &str) -> Result<String, JsError> {
        let s: Setup = serde_json::from_str(setup).map_err(error)?;
        let page = find_model(&self.0, &s.model).map(|m| bc_core::emboss_sheet::new_page(&s, m));
        serde_json::to_string(&page).map_err(error)
    }

    /// The margin rows of Device Settings for a setup's kept margins (emboss_sheet::margins), as JSON.
    pub fn margins(&self, label: &str, left: &str, right: &str) -> String {
        let m = find_model(&self.0, label).map(|m| bc_core::emboss_sheet::margins(&self.0, m, left, right));
        serde_json::to_string(&m).unwrap_or_default()
    }

    /// The [left, right] margins a setup keeps for what the two fields show (emboss_sheet::kept_margins).
    pub fn kept_margins(&self, label: &str, left: &str, right: &str) -> Vec<String> {
        match find_model(&self.0, label).map(|m| bc_core::emboss_sheet::kept_margins(&self.0, m, left, right)) {
            Some((left, right)) => vec![left, right],
            None => vec![left.to_string(), right.to_string()],
        }
    }

    /// The control delay of an Ohtsuki that is sent one character at a time (emboss_sheet::ohtsuki_pace), `output` as
    /// JSON; undefined when that does not apply.
    pub fn ohtsuki_delay(&self, label: &str, output: &str, baud: u32, control_delay: u32) -> Result<Option<u32>, JsError> {
        let output = serde_json::from_str(output).map_err(error)?;
        let pace = find_model(&self.0, label).and_then(|m| bc_core::emboss_sheet::ohtsuki_pace(m, &output, baud, control_delay));
        Ok(pace.map(|(_, delay)| delay))
    }

    /// OK's message when the setup's Index model has no version chosen (emboss_sheet::lacks_version), else undefined.
    pub fn version_missing(&self, setup: &str) -> Result<Option<String>, JsError> {
        use bc_core::emboss_sheet::{lacks_version, NO_INDEX_VERSION};
        let s: Setup = serde_json::from_str(setup).map_err(error)?;
        Ok(find_model(&self.0, &s.model).filter(|m| lacks_version(&s, m)).map(|_| NO_INDEX_VERSION.to_string()))
    }
}

impl Embossers {
    /// Runs `f` on a page block and the setup (none for an empty `setup`) with its model; the block it gives, as JSON.
    fn with_block(&self, setup: &str, block: &str, f: impl FnOnce(Option<(&Setup, &Model)>, &Block) -> Block) -> Result<String, JsError> {
        let block: Block = serde_json::from_str(block).map_err(error)?;
        let s: Option<Setup> = if setup.is_empty() { None } else { Some(serde_json::from_str(setup).map_err(error)?) };
        let target = s.as_ref().and_then(|s| find_model(&self.0, &s.model).map(|m| (s, m)));
        serde_json::to_string(&f(target, &block)).map_err(error)
    }
}

/// The name a setup is kept under beside the setups `taken` (emboss_sheet::kept_name); undefined when it is taken.
#[wasm_bindgen]
pub fn kept_setup_name(setup: &str, taken: Vec<String>) -> Result<Option<String>, JsError> {
    let s: Setup = serde_json::from_str(setup).map_err(error)?;
    Ok(bc_core::emboss_sheet::kept_name(&s, &taken))
}

/// The table of old and new values messages 3771 and 3773 end with (with `margins`, the two margins too); empty when
/// none differs. Each block is JSON { layout, cells, lines }.
#[wasm_bindgen]
pub fn embosser_change_table(old: &str, new: &str, margins: bool) -> Result<String, JsError> {
    let (old, new): (Block, Block) = (serde_json::from_str(old).map_err(error)?, serde_json::from_str(new).map_err(error)?);
    Ok(bc_core::emboss_setup::change_table(&old, &new, margins))
}

use bc_core::emboss_setup::{find_model, form_name, Block, Layout, Setup};
use bc_core::embossers::Model;

fn parse(setup: &str, layout: &str) -> Result<(Setup, Layout), JsError> {
    Ok((serde_json::from_str(setup).map_err(error)?, serde_json::from_str(layout).map_err(error)?))
}

/// Message 2892: no embosser setup chosen for the document.
#[wasm_bindgen]
pub fn no_setup_message() -> String {
    bc_core::emboss_setup::NO_SETUP_MESSAGE.to_string()
}

/// The TCP port typed for Send to Network (bc_core::emboss_net::parse_port): undefined when it is not one.
#[wasm_bindgen]
pub fn network_port(text: &str) -> Option<u16> {
    bc_core::emboss_net::parse_port(text)
}

/// What is wrong with the address and port typed for Send to Network (bc_core::emboss_net::setup_error), or undefined.
#[wasm_bindgen]
pub fn network_setup_error(host: &str, port: &str) -> Option<String> {
    bc_core::emboss_net::setup_error(host, port).map(str::to_string)
}

/// A form's description as the setup lists it.
#[wasm_bindgen(js_name = formName)]
pub fn form_name_of(id: &str) -> String {
    form_name(id)
}

/// Whether region `region` (ISO 3166 two letters) takes the European order of default forms (spec 25 12.3).
#[wasm_bindgen(js_name = a4Region)]
pub fn a4_region_of(region: &str) -> bool {
    bc_core::emboss_setup::a4_region(region)
}

/// The choice lists of the embosser setup sheet, as JSON: bauds, parities, handshaking, versions, line ends, page
/// ends, letter cases and the TranSend SE printer choices (the ports follow the model: the catalog's `ports`).
#[wasm_bindgen]
pub fn setup_lists() -> String {
    use bc_core::emboss_setup::*;
    serde_json::json!({
        "bauds": BAUDS, "parities": PARITIES, "handshaking": HANDSHAKING, "versions": VERSIONS,
        "lineEnds": LINE_ENDS, "pageEnds": PAGE_ENDS, "cases": CASES, "spacings": SPACINGS, "transendFilters": TRANSEND_FILTERS,
    })
    .to_string()
}

/// A kept Printer Setup (its settings text; empty for the defaults).
fn printer_setup_of(text: &str) -> PrinterSetup {
    PrinterSetup::from_text(text).unwrap_or_default()
}

/// Printer Setup (dialog 1071) filled from a kept setup, as JSON: the papers in the box's sorted order (a paper not
/// in the list is added by its size), the chosen one, the orientation, the four margins as shown (left, top, right,
/// bottom), and the formatted page size.
#[wasm_bindgen]
pub fn printer_setup_view(setup: &str) -> String {
    let s = printer_setup_of(setup);
    let mut papers: Vec<String> = PAPERS.iter().map(|p| p.0.to_string()).collect();
    let name = s.paper_name();
    if !papers.contains(&name) {
        papers.push(name.clone());
    }
    papers.sort();
    let margins: Vec<String> = s.margins.iter().map(|m| s.margin_text(*m)).collect();
    serde_json::json!({"papers": papers, "paper": name, "landscape": s.landscape, "margins": margins, "lines": s.lines, "chars": s.chars})
        .to_string()
}

/// The setup as Printer Setup's OK reads it: the paper by name, the orientation, and the margins as typed (the unit
/// becomes millimetres when the left margin is typed in them). The new settings text, or the message shown when
/// a margin is not a number of 0 or more.
#[wasm_bindgen]
pub fn printer_setup_read(setup: &str, paper: &str, landscape: bool, margins: Vec<String>) -> Result<String, JsError> {
    read_printer_setup(setup, paper, landscape, &margins).map_err(|m| JsError::new(m))
}

fn read_printer_setup(setup: &str, paper: &str, landscape: bool, margins: &[String]) -> Result<String, &'static str> {
    let mut s = printer_setup_of(setup);
    if let Some(p) = PAPERS.iter().find(|p| p.0 == paper) {
        s.paper = (p.1, p.2);
    }
    s.landscape = landscape;
    let read: Option<Vec<i32>> = margins.iter().map(|m| parse_margin(m, s.metric)).collect();
    match read {
        Some(m) if m.len() == 4 => {
            s.margins = [m[0], m[1], m[2], m[3]];
            if !s.margins_fit() {
                return Err(PrinterSetup::MARGINS_MESSAGE);
            }
            s.metric = margins[0].to_lowercase().contains("mm");
            s.margins_stored = true;
            Ok(s.to_text())
        }
        _ => Err("Each margin must be a number of 0 or more, in inches (for example 1\") or in millimetres (for example 25 mm)."),
    }
}

/// Keeps the formatted page size in a setup (Global, Printer Setup): lines 5 to 160 and characters 10 to 100;
/// a value out of range is left as it was.
#[wasm_bindgen]
pub fn printer_setup_page(setup: &str, lines: u32, chars: u32) -> String {
    let mut s = printer_setup_of(setup);
    if (5..=160).contains(&lines) {
        s.lines = lines;
    }
    if (10..=100).contains(&chars) {
        s.chars = chars;
    }
    s.to_text()
}

/// The page rule the browser prints with for a setup: the paper size turned by the orientation. The margins are kept on
/// the pages themselves (printer_page_box), so that the first line can stand with its baseline on the top margin.
#[wasm_bindgen]
pub fn printer_page_css(setup: &str) -> String {
    let s = printer_setup_of(setup);
    let (w, h) = if s.landscape { (s.paper.1, s.paper.0) } else { (s.paper.0, s.paper.1) };
    format!("@page {{ size: {}mm {}mm; margin: 0; }}", w as f64 / 10.0, h as f64 / 10.0)
}

/// The page of a kept setup in CSS pixels: the paper's width and height, turned as the orientation asks, and the margins
/// (left, top, right, bottom).
#[wasm_bindgen]
pub fn printer_page_box(setup: &str) -> Vec<f64> {
    let s = printer_setup_of(setup);
    let (w, h) = if s.landscape { (s.paper.1, s.paper.0) } else { (s.paper.0, s.paper.1) };
    let mut v = vec![w as f64 * 96.0 / 254.0, h as f64 * 96.0 / 254.0];
    v.extend(s.margins.map(|t| t as f64 * 96.0 / 1000.0));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_word_map_goes_in_the_template_only() {
        let mut doc = new_document(false, "text", "");
        doc.put_style("word:mws", "french", "");
        assert_eq!(doc.word_map(), "french");
        let file = dxfile::read(&doc.template_bytes("text", "t", 0x03, "", "bana")).unwrap();
        assert_eq!(file.styles.iter().filter(|s| s.0 == "word:mws").map(|s| s.1.as_str()).collect::<Vec<_>>(), ["bana"]);
        assert!(!dxfile::read(&doc.template_bytes("text", "t", 0x03, "", "")).unwrap().styles.iter().any(|s| s.0 == "word:mws"));
        // The document keeps its own map, and its text is what the new document takes from the template.
        assert_eq!(doc.word_map(), "french");
        assert_eq!(Shown::from_running(&file.text).text, "text");
        assert!(word_map_names().windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn translated_line_codes_follow_view_preferences() {
        let running = Shown::marked("[idle]a[g1]b").to_running();
        assert_eq!(Shown::from_running(&line_codes_running(&running, 0)).text, "ab");
        assert_eq!(Shown::from_running(&line_codes_running(&running, 1)).text, "a[g1]b");
        assert_eq!(line_codes_running(&running, 2), running);
    }

    #[test]
    fn parked_documents_keep_their_codes() {
        editor_load(&Shown::marked("one[g1]").to_running());
        editor_park(7);
        assert_eq!(EDITOR.with(|e| e.borrow().shown.text.clone()), "");
        editor_load(&Shown::marked("two").to_running());
        editor_park(8);
        editor_resume(7);
        assert_eq!(EDITOR.with(|e| e.borrow().shown.codes.len()), 1);
        editor_drop(8);
        assert!(PARKED.with(|p| p.borrow().is_empty()));
    }

    #[test]
    fn undo_gives_text_codes_styles_and_places_back() {
        editor_load(&Shown::marked("ab[ind5]cd").to_running());
        let step = |text: &str, kind: &str, caret: i32, now: i32| {
            editor_edit(text);
            editor_step(kind, caret, caret, now, "");
        };
        assert!(!editor_can_undo(false));
        // Letters typed beside the same letters are one run.
        step("aab[ind5]cd", "typed", 1, 2);
        step("aaab[ind5]cd", "typed", 2, 3);
        // The code taken out, with a style list changed in the same command.
        editor_edit("aaabcd");
        editor_step("", 4, 10, -1, r#"[["a","b","c"]]"#);
        let undone = |styles: &str| -> serde_json::Value { serde_json::from_str(&editor_undo(false, 4, 4, styles)).unwrap() };
        let u = undone("[]");
        assert_eq!(u, serde_json::json!({"caret": 4, "anchor": 10, "from": 4, "to": 4, "text": "[ind5]", "styles": r#"[["a","b","c"]]"#}));
        assert_eq!(EDITOR.with(|e| e.borrow().shown.codes.clone()), [(4, 10)]);
        assert_eq!(undone("[]"), serde_json::json!({"caret": 1, "anchor": 1, "from": 1, "to": 3, "text": ""}));
        assert_eq!(editor_undo(false, 0, 0, ""), "");
        assert!(editor_can_undo(true));
        // Typed at the end of a line of emoji: places are UTF-16.
        editor_load_plain("\u{1F600}x");
        step("\u{1F600}xy", "typed", 3, 4);
        assert_eq!(undone(""), serde_json::json!({"caret": 3, "anchor": 3, "from": 3, "to": 4, "text": ""}));
    }

    #[test]
    fn learning_steps_select_the_step_in_use() {
        let text = String::from_utf8(shipped("tables/languages.tsv")).unwrap();
        let list = LanguageList::new(&text).ok().unwrap();
        let with_steps = |i: &usize| list.0.courses(*i).iter().any(|c| c.steps.len() > 1);
        let (entry, e) = list.0.entries.iter().enumerate().find(|(i, _)| with_steps(i)).unwrap();
        let courses = list.0.courses(entry);
        let (c, course) = courses.iter().enumerate().find(|(_, c)| c.steps.len() > 1).unwrap();
        let mut tables = e.tables.to_vec();
        tables[0] = e.steps[course.steps[1]].table.clone();
        let s: serde_json::Value = serde_json::from_str(&list.steps(tables, c)).unwrap();
        assert_eq!(s["selected"], 1);
        assert!(s.get("title").is_none());
        let s: serde_json::Value = serde_json::from_str(&list.steps(e.tables.to_vec(), c)).unwrap();
        assert_eq!(s["selected"], 0);
    }

    #[test]
    fn spelling_finds_words_by_utf16_places() {
        spelling_load(String::from_utf8(shipped("tables/spelling/en.words")).unwrap(), "-dog\n");
        // A character outside the BMP (two UTF-16 units) before the word, and a code whose letters are no word.
        editor_load("\u{1d11e} the \u{1c}xqzk\u{1f}zzqx teh dog");
        let f: serde_json::Value = serde_json::from_str(&spelling_next(0, 1000)).unwrap();
        let text: String = EDITOR.with(|e| e.borrow().shown.text.clone());
        let u: Vec<u16> = text.encode_utf16().collect();
        let at = |v: &serde_json::Value| String::from_utf16(&u[v["from"].as_u64().unwrap() as usize..v["to"].as_u64().unwrap() as usize]).unwrap();
        assert_eq!(at(&f), "zzqx");
        let g: serde_json::Value = serde_json::from_str(&spelling_next(f["to"].as_u64().unwrap() as u32, 1000)).unwrap();
        assert_eq!((at(&g), g["word"].as_str()), ("teh".to_string(), Some("teh")));
        assert!(spelling_suggestions("teh").contains(&"the".to_string()));
        assert_eq!(spelling_add("teh", false), "-dog\nteh\n");
        let h: serde_json::Value = serde_json::from_str(&spelling_next(f["to"].as_u64().unwrap() as u32, 1000)).unwrap();
        assert_eq!(at(&h), "dog");
        assert_eq!(spelling_add("zzqx", true), "-dog\nteh\n");
    }

    #[test]
    fn goto_exact_and_closest() {
        // Two pages of 3 lines of 10 cells: "ab" then an empty line and "cd" on the first page.
        let text = "ab\n\ncd\nef\ngh";
        let at = |p, l, c| exact_position(text, 10, 3, false, p, l, c);
        assert_eq!(at(1, 1, 1), 0);
        assert_eq!(at(1, 1, 5), -1);
        let closest = closest_position(text, 10, 3, false, 1, 1, 5);
        assert_eq!(closest, 1);
        assert_eq!(locate(text, 10, 3, false, 0), vec![1, 1, 1]);
        assert_eq!(import_refusal("Docx"), "");
        assert_eq!(import_refusal("Unsupported"), bc_core::filekind::UNSUPPORTED);
    }

    #[test]
    fn dialog_rule_exports() {
        assert_eq!(code_list_shown(false, 0).len(), 0);
        let o: serde_json::Value = serde_json::from_str(&code_list_ok(None, "abc", "")).unwrap();
        assert_eq!(o["insert"], serde_json::json!(["abc", false]));
        let d: serde_json::Value = serde_json::from_str(&page_number_disabled(vec![2, 0, 0, 0])).unwrap();
        assert_eq!(d[2][2], true);
        assert_eq!(number_field("123456", 5), Some(12345.0));
        assert_eq!(number_field(" 5", 0), None);
        let p: serde_json::Value = serde_json::from_str(&prompt_answer("style", "/h1.")).unwrap();
        assert_eq!(p["put"], "[ee~h1.]");
        let p: serde_json::Value = serde_json::from_str(&prompt_answer("code", "ff x")).unwrap();
        assert_eq!(p["message"], bc_core::doctext::NO_SPACES);
        let p: serde_json::Value = serde_json::from_str(&prompt_answer("char", "U+0041")).unwrap();
        assert_eq!(p["put"], "A");
        assert_eq!(progress_text(28002, 3, None), "Embossing Page 3");
        assert_eq!(progress_text(28002, 3, Some("p3".into())), "Embossing Page p3");
        assert!(!restores_view(false, 1202));
    }

    #[test]
    fn a_document_reads_and_saves() {
        let doc = DxDocument {
            kind: DocumentKind::Braille,
            version: 1,
            page_numbering: [0; 5],
            translated_line: false,
            six_key: false,
            tables: ["amerc".into(), "AMEDXP".into(), "AMEBPC".into(), "AMEDXB".into()],
            text: ",! cat".into(),
            styles: Vec::new(),
            style_index: Vec::new(),
            coded_view: false,
            hyphenation: 2,
            view_font: 1203,
            settings: Vec::new(),
            embosser: "Index Everest-D V5".into(),
            sections: Vec::new(),
            layout: None,
            print_page: (0, 0),
            caret: 0,
            ebraille: None,
        };
        let read = read_document(&dxfile::write(&doc)).ok().unwrap();
        assert!(read.braille());
        assert_eq!((read.text(), read.embosser()), (",! cat".to_string(), "Index Everest-D V5".to_string()));
        let again = read_document(&read.save(",! dog")).ok().unwrap();
        assert_eq!(again.text(), ",! dog");
    }

    fn shipped(path: &str) -> Vec<u8> {
        std::fs::read(format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    /// A print document with the tables NLAACP, its "initial" style holding [g1l].
    fn print_document_for_test() -> Document {
        Document(DxDocument {
            kind: DocumentKind::Print,
            version: 1,
            page_numbering: [0; 5],
            translated_line: false,
            six_key: false,
            tables: ["NLAACP".into(), "".into(), "".into(), "".into()],
            text: "Tekst".into(),
            styles: vec![("initial".into(), Shown::marked("[g1l]").to_running(), String::new())],
            style_index: Vec::new(),
            coded_view: false,
            hyphenation: 2,
            view_font: 1201,
            settings: Vec::new(),
            embosser: String::new(),
            sections: Vec::new(),
            layout: None,
            print_page: (0, 0),
            caret: 0,
            ebraille: None,
        })
    }

    #[test]
    fn web_older_format_save_uses_the_initial_codes() {
        let file = print_document_for_test();
        let older = |d: &Document| {
            let bytes = d.save_version("Tekst", "", "", 65, 54, 0, 40, 25, 0, 0, 0, true).ok().unwrap();
            read_document(&bytes).ok().unwrap()
        };
        assert_eq!(older(&file).0.tables[0], "NLAAUP");
        let mut plain = print_document_for_test();
        plain.0.styles.clear();
        assert_eq!(older(&plain).0.tables[0], "NLAACP");
    }

    #[test]
    fn web_braille_document_saves_its_own_print_page() {
        let mut file = print_document_for_test();
        file.0.kind = DocumentKind::Braille;
        let bytes = file.save_version("abc", "", "", 40, 25, 1, 40, 25, 0, 30, 60, true).ok().unwrap();
        // A document never given a page of its own is saved with none, and follows the Global page where it is opened.
        let none = read_document(&file.save_version("abc", "", "", 40, 25, 1, 40, 25, 0, 30, 60, false).ok().unwrap()).ok().unwrap();
        assert_eq!(none.print_page(50, 70), vec![50, 70]);
        let saved = read_document(&bytes).ok().unwrap();
        assert_eq!(saved.print_page(54, 65), vec![30, 60]);
        // A file with no print page takes the Global, Printer Setup page size.
        assert_eq!(file.print_page(50, 70), vec![50, 70]);
    }

    #[test]
    fn coded_and_latex_match_the_desktop_path() {
        use bc_core::rule_script::{run_all, RuleScript};
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tables");
        let text = "[p]The cat [hds2]sat[hde] here.[l]\nNext line.";
        for (braille, script) in [(true, "coded-braille.rules"), (false, "coded-text.rules")] {
            let web = coded(text, &shipped(&format!("tables/rule-scripts/{script}")), &shipped("tables/rule-scripts/coded-wrap.rules")).ok().unwrap();
            let mut scripts = [RuleScript::open(&folder.join("rule-scripts").join(script)).unwrap(), RuleScript::open(&folder.join("rule-scripts/coded-wrap.rules")).unwrap()];
            let desktop = run_all(&mut scripts, &dxfile::body_bytes(&Shown::marked(text).to_running())).unwrap();
            assert_eq!(web, desktop, "braille {braille}");
            assert!(!web.is_empty());
        }
        let table = String::from_utf8(shipped("tables/table-txxtxa-binary-forward.bmt")).unwrap();
        let file = print_document_for_test();
        let list = LanguageList::new(&String::from_utf8(shipped("tables/languages.tsv")).unwrap()).ok().unwrap();
        let web = latex(text, &table, &shipped("tables/rule-scripts/latex.rules"), &file, &list).ok().unwrap();
        let set = bc_core::engine::TableSet::open(&folder).unwrap();
        let running = Shown::marked(text).to_running();
        let styles = style_table(&file.0);
        let tr = set.translator_with_scan("txxtxa", "binary").unwrap();
        let middle: Vec<u8> = tr.text_export(&running, Some(&styles), None).unwrap();
        let desktop = RuleScript::open(&folder.join("rule-scripts/latex.rules")).unwrap().run(&bc_core::html_export::mark_lists(&middle)).unwrap();
        let desktop = bc_core::html_export::with_lists(&desktop, true);
        assert_eq!(web, desktop);
        assert!(String::from_utf8_lossy(&web).contains("cat"), "{}", String::from_utf8_lossy(&web));
    }

    #[test]
    fn formatted_braille_writes_cells_in_the_chosen_encoding() {
        let na: Vec<String> = bc_core::emboss::NA_CELLS.iter().map(|&b| format!("{}{}", (b as char).to_ascii_lowercase(), b as char)).collect();
        let shown = serde_json::to_string(&na).unwrap();
        let caps: Vec<u32> = bc_core::emboss::NA_CELLS.iter().map(|&b| u32::from(b)).collect();
        // A page is written whole: its 25 lines, blank ones too, then a form feed.
        let out = formatted_braille("ab c", 40, 25, &shown, caps).ok().unwrap();
        assert!(out.starts_with(b"AB C\r\n\r\n"));
        assert_eq!((out.windows(2).filter(|w| w == b"\r\n").count(), out.last()), (25, Some(&0x0c)));
        let unicode = String::from_utf8(formatted_braille("ab", 40, 25, &shown, Vec::new()).ok().unwrap()).unwrap();
        assert!(unicode.starts_with("\u{2801}\u{2803}\r\n"), "{unicode:?}");
    }

    #[test]
    fn a_new_document_from_the_default_template_saves_in_both_formats() {
        let template = String::from_utf8(shipped("templates/english-ueb-basic.template")).unwrap_or_default();
        let doc = new_document(false, "The cat.", &template);
        for version in [1, 0] {
            let bytes = doc.save_version("The dog.", "Everest", "", 40, 25, version, 40, 25, 0, 0, 0, true).ok().unwrap();
            let back = read_document(&bytes).ok().unwrap();
            assert_eq!((back.text(), back.embosser(), back.braille()), ("The dog.".to_string(), "Everest".to_string(), false));
        }
    }

    #[test]
    fn the_status_line_reads_as_the_desktop_one() {
        let text = "[es~h1.]ab[ee~h1.]\ncd";
        assert_eq!(status_line(text, 40, 25, true, 8, false, false, false, false, false), "Current Style: h1.  Page:1  Line:1  Column:1  a  Keys:1");
        assert_eq!(status_line(text, 40, 25, true, 8, true, true, true, true, false), "Current Style: h1.  a {U+0061}  Keys:6H");
        assert!(status_line(text, 40, 25, true, 21, false, false, false, false, false).ends_with("(end)  Keys:1"));
    }

    #[test]
    fn menu_codes_and_goto() {
        assert_eq!(menu_code(1904), r#"{"pair":["[hds]","[hde]"]}"#);
        assert_eq!(menu_code(1910), r#"{"text":"[p]"}"#);
        assert_eq!(menu_code(1701), r#"{"setting":"grade0"}"#);
        assert_eq!(menu_code(1), "");
        assert!(code_list().starts_with(r##"[["#",4,"# (Go to tab stop, by number)",true]"##));
        let text = "ab[l]\ncd[l]\nef";
        assert_eq!(position_of(text, 40, 2, true, 2, 1, 1), 12);
        assert_eq!(position_of(text, 40, 2, true, 9, 1, 1), -1);
    }

    #[test]
    fn translation_gives_the_editor_form() {
        let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tables/en-ueb-g2-forward.bmt")).unwrap();
        let e = Engine::new(&source).ok().unwrap();
        let out = e.translate("The cat.\nThe mat.").ok().unwrap();
        assert!(!out.chars().any(|c| ('\u{1c}'..='\u{1f}').contains(&c)), "{out:?}");
        assert_eq!(out.lines().count(), 2, "{out:?}");
    }

    #[test]
    fn an_index_setup_checks_and_embosses_the_chosen_pages() {
        let shipped = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../embossers/embossers.txt")).unwrap();
        let emb = Embossers::new(&shipped, None).ok().unwrap();
        assert!(emb.names().iter().any(|n| n == "Index Everest-D V5"));
        let setup = emb.new_setup("Index Everest-D V5", false);
        let layout = r#"{"form":"11_w","top_margin":0,"binding":0,"interpoint":false,"banner":false,"interline":0}"#;
        assert_eq!(emb.check(&setup, layout, 40, 25).ok().unwrap(), "");
        assert!(emb.check(&setup, layout, 60, 25).ok().unwrap().starts_with("ask:"));
        let range: serde_json::Value = serde_json::from_str(&parse_range("2,b", 2)).unwrap();
        assert_eq!(range["pages"], serde_json::json!([1, -1]));
        let text = "ab[l]cd[l]ef";
        assert_eq!(page_count(text, 40, 2, true), 2);
        // Positions are the editor's: a line break follows each [l], so "e" is at 12.
        let shown = "ab[l]\ncd[l]\nef";
        assert_eq!(page_of(shown, 40, 2, true, 12), 2);
        assert_eq!(page_of(shown, 40, 2, true, 1), 1);
        let job = emb.job(&setup, layout, text, true, 40, 2, 1, vec![1], Vec::new(), 0, 0, "").ok().unwrap();
        assert!(job.starts_with(b"\x1bD"), "{:?}", String::from_utf8_lossy(&job));
        assert!(String::from_utf8_lossy(&job).contains("ef"));
        assert!(!String::from_utf8_lossy(&job).contains("ab"));
        // A banner page goes before the first copy, and the copies are sent one by one.
        emb.set_banner("menu.dxb", 2026, 12, 26, 22, 49);
        let layout = layout.replace("\"banner\":false", "\"banner\":true");
        let job = emb.job(&setup, &layout, text, true, 40, 4, 3, vec![0], Vec::new(), 0, 0, "").ok().unwrap();
        let job = String::from_utf8_lossy(&job).to_lowercase();
        assert_eq!((job.matches("menu").count(), job.matches("22:49").count(), job.matches("3 copies").count(), job.matches("ef").count()), (1, 1, 1, 3), "{job:?}");
        assert!(job.find("menu") < job.find("ef") && !job.contains("mc3"));
    }

    #[test]
    fn a_document_translates_with_its_initial_codes_and_lists_its_language() {
        let source = String::from_utf8(shipped("tables/en-ueb-g2-forward.bmt")).unwrap();
        let tr = Translator::from_source(&source).unwrap();
        let doc = new_document(false, "", "");
        let contracted = tr.translate_document(&Shown::plain("The cat sat with the dog."), None, &style_table(&doc.0), None).unwrap().0.text;
        let mut graded = new_document(false, "", "");
        graded.set_initial_codes("[g1l]");
        let uncontracted = tr.translate_document(&Shown::plain("The cat sat with the dog."), None, &style_table(&graded.0), None).unwrap().0.text;
        assert_eq!(contracted, Engine::new(&source).ok().unwrap().translate("The cat sat with the dog.").ok().unwrap());
        assert_ne!(contracted, uncontracted);
        assert!(!uncontracted.contains("g1l"), "{uncontracted:?}");
        let braille = doc.as_kind(true, ",! cat");
        assert!(braille.braille() && braille.tables() == doc.tables() && braille.text() == ",! cat");
        let list = LanguageList::new(&String::from_utf8(shipped("tables/languages.tsv")).unwrap()).ok().unwrap();
        let menus: serde_json::Value = serde_json::from_str(&list.menus(LanguageList::region_bit(0), doc.tables(), "")).unwrap();
        let active = menus["active"].as_u64().unwrap() as usize;
        assert!(menus["languages"].as_array().unwrap().iter().any(|l| l[0].as_u64() == Some(active as u64)));
        assert_eq!(menus["checked"], 2802);
        let graded: serde_json::Value = serde_json::from_str(&list.menus(1, doc.tables(), &regrade("", "[g1l]"))).unwrap();
        assert_eq!(graded["checked"], 2801);
        assert_eq!(list.tables(active).len(), 4);
    }

    /// The codes in force from the start are the beginning codes of the template's "initial" style; Learning Tables
    /// changes them in that style, and a document without one gets it added, so the file keeps them.
    #[test]
    fn the_initial_codes_are_the_initial_style() {
        let template = "TranslationTables: AFRUCP+ENUDXP/AFRUCB+GENDXB\nStyles: \ninitial\n  [g2u][caplv3]\n  \npara.\n  [p]\n  \n";
        let mut doc = new_document(false, "", template);
        assert_eq!(doc.initial_codes(), "[g2u][caplv3]");
        doc.set_initial_codes("[g1l][caplv3]");
        assert_eq!(doc.initial_codes(), "[g1l][caplv3]");
        assert_eq!(doc.0.styles.iter().filter(|s| s.0 == "initial").count(), 1);
        let mut plain = new_document(false, "", "");
        assert_eq!(plain.initial_codes(), "");
        plain.set_initial_codes("[g1l]");
        assert_eq!(plain.initial_codes(), "[g1l]");
        let back = read_document(&dxfile::write(&plain.0)).ok().unwrap();
        assert_eq!(back.initial_codes(), "[g1l]");
    }

    #[test]
    fn the_editor_keeps_codes_apart_from_brackets_in_the_text() {
        use bc_core::doctext::{CLOSE, OPEN};
        // Typed text with brackets is text; a code the program puts in is a code.
        editor_load_plain("");
        assert!(editor_edit("a [b] c").is_empty());
        // A [p] code is put in with the editor's own line break after it.
        assert_eq!(marked_text("[p]"), "[p]\n");
        let typed = "a [b] c[p]\n";
        assert!(editor_edit(typed).is_empty());
        editor_mark(7, "[p]");
        assert_eq!(editor_running(), format!("a [b] c{OPEN}p{CLOSE}"));
        assert_eq!(editor_codes(), vec![7, 10]);
        // Saved, the bracket stays text and the code a code.
        let doc = new_document(false, "", "");
        let back = read_document(&doc.save(typed)).ok().unwrap();
        assert_eq!(back.running(), format!("a [b] c{OPEN}p{CLOSE}"));
        // Taking one bracket of the code: what is left of it goes as a whole, with its line break.
        assert_eq!(editor_edit("a [b] cp]\n"), vec![9, 10, 7, 9]);
        assert_eq!(editor_edit("a [b] c"), Vec::<u32>::new());
        assert!(editor_codes().is_empty());
        // Cut and paste bring the codes back.
        editor_load(&format!("x{OPEN}hds2{CLOSE}a{OPEN}hde{CLOSE}y"));
        let plain = editor_copy(0, 14);
        assert_eq!(plain, "xa\ny");
        // The start alone stays when a cut leaves its end; Delete at it takes both.
        assert_eq!(editor_taken(0, 8, ""), vec![0, 0, 1, 7, 8]);
        assert_eq!(editor_taken(1, 1, "forward"), vec![1, 1, 7, 8, 13]);
        assert_eq!(editor_taken(13, 13, "back"), vec![2, 1, 7, 8, 13]);
        assert!(editor_edit("").is_empty());
        let put = editor_paste("xa\r\ny", "");
        assert_eq!(put, "x[hds2]a[hde]y");
        assert!(editor_edit(&put).is_empty());
        assert_eq!(editor_codes(), vec![1, 7, 8, 13]);
        assert_eq!(editor_paste("a\tb", ""), "a[>]b");
        editor_load(&format!("x{OPEN}hds2{CLOSE}y"));
        // A conversion declared cell for cell reads the same codes.
        assert!(editor_alias("X[hds2]Y"));
        assert_eq!(shown_of("X[hds2]Y").codes, vec![(1, 7)]);
        assert!(!editor_alias("X[hds3]Y"));
        assert_eq!(editor_rename_style("q", "r"), "x[hds2]y");
        // A line of the editor, and a braille conversion of it, keep its codes; the code's text is not converted.
        let line = editor_slice(0, 8);
        assert_eq!(line, "x[hds2]y");
        let converted = convert_braille(&line, r#"["x","h"]"#, r#"["z","q"]"#).ok().unwrap();
        assert_eq!(converted, "z[hds2]y");
        assert_eq!(shown_of(&converted).codes, vec![(1, 7)]);
        // Brackets typed as text are converted as cells.
        editor_load_plain("[h]");
        assert_eq!(convert_braille("[h]", r#"["x","h"]"#, r#"["z","q"]"#).ok().unwrap(), "[q]");
    }

    #[test]
    fn a_language_switch_asks_for_its_table_then_uses_it() {
        let source = String::from_utf8(shipped("tables/en-ueb-g2-forward.bmt")).unwrap();
        let e = Engine::new(&source).ok().unwrap();
        let mut doc = new_document(false, "", "");
        let list = LanguageList::new(&String::from_utf8(shipped("tables/languages.tsv")).unwrap()).ok().unwrap();
        let text = "the [lnb~qip]the[lnb] the";
        let first = e.translate_document(text, &doc, "enudxp", &list, false, None).ok().unwrap().running;
        assert_eq!(list.missing(), vec!["qipacp".to_string()]);
        list.add_table("qipacp", &String::from_utf8(shipped("tables/ipa-basic-forward.bmt")).unwrap()).ok().unwrap();
        let second = e.translate_document(text, &doc, "enudxp", &list, false, None).ok().unwrap().running;
        assert!(list.missing().is_empty());
        assert_ne!(first, second, "{first:?}");
        // A code with no table is noted once; then the switch stays on the current table without asking again.
        let fresh = LanguageList::new(&String::from_utf8(shipped("tables/languages.tsv")).unwrap()).ok().unwrap();
        fresh.add_absent("qipacp");
        let stayed = e.translate_document(text, &doc, "enudxp", &fresh, false, None).ok().unwrap().running;
        assert!(fresh.missing().is_empty());
        assert_eq!(stayed, first);
        // A document's other tables are those of the entry its first belongs to.
        doc.0.tables[2] = "engbpc".into();
        assert!(list.settle(&mut doc));
        assert_eq!(doc.tables(), new_document(false, "", "").tables());
        doc.0.tables[0] = "nosuch".into();
        assert!(!list.settle(&mut doc));
    }

    #[test]
    fn the_translated_line_follows_the_caret() {
        let e = Engine::new(&String::from_utf8(shipped("tables/en-ueb-g2-forward.bmt")).unwrap()).ok().unwrap();
        let list = LanguageList::new(&String::from_utf8(shipped("tables/languages.tsv")).unwrap()).ok().unwrap();
        let doc = new_document(false, "", "");
        editor_load("The cat sat.\u{1c}p\u{1f}With the dog.");
        let mut line = TranslatedLine::new();
        assert!(line.move_to(2, 65, 54, false, false, 65));
        assert_eq!(e.translated_line(&mut line, &doc, "enudxp", &list, false, "", "").ok().unwrap(), ",! cat sat4");
        // Another place of the same line is not another line.
        assert!(!line.move_to(5, 65, 54, false, false, 65));
        assert!(line.move_to(20, 65, 54, false, false, 65));
        assert_eq!(e.translated_line(&mut line, &doc, "enudxp", &list, false, "", "").ok().unwrap(), ",) ! dog4");
    }

    #[test]
    fn styles_are_added_changed_renamed_and_removed() {
        let mut doc = new_document(false, "", "");
        let n = doc.style_names().len();
        assert!(style_name_problem("New Style Name", false).starts_with("You must give the style a name other than"));
        assert!(style_name_problem("bad name", false).starts_with("The style name contains invalid characters."));
        assert_eq!(style_name_problem("bad name", true), "");
        assert_eq!(doc.add_style("Quote", "", "[ind2]", ""), "");
        // A style of the same name in another case is replaced.
        assert!(doc.has_style("quote"));
        assert_eq!(doc.add_style("quote", "", "[ind4][rm4]", "[p]"), "");
        assert_eq!(doc.style_codes("Quote"), "");
        assert_eq!(doc.add_style("quote2", "quote", "", "[l]"), "");
        assert_eq!(doc.style_codes("quote2"), r#"["[ind4][rm4]","[l]"]"#);
        doc.set_style_codes("quote2", "[ind4][rm4]", "[p]");
        assert_eq!(doc.style_codes("quote2"), r#"["[ind4][rm4]","[p]"]"#);
        doc.rename_style("quote2", "block");
        doc.remove_style("quote");
        assert_eq!(doc.style_names().len(), n + 1);
        assert!(doc.style_names().contains(&"block".to_string()) && doc.style_codes("quote").is_empty());
        doc.set_page_numbers(vec![0, 2, 0, 4, 7]);
        assert_eq!(doc.page_numbers(), vec![0, 2, 0, 4, 7]);
    }

    #[test]
    fn add_style_long_non_nested_name_is_kept() {
        let mut doc = new_document(false, "", "");
        let name = format!("{}.", "a".repeat(31));
        assert!(style_name_overruns_codes(&name));
        assert_eq!(doc.add_style(&name, "", "[ind2]", "[p]"), "");
        assert!(doc.style_names().contains(&name));
        assert_eq!(doc.style_codes(&name), r#"["[ind2]","[p]"]"#);
    }

    #[test]
    fn printer_setup_fills_reads_and_prints() {
        let view: serde_json::Value = serde_json::from_str(&printer_setup_view("")).unwrap();
        assert_eq!((view["paper"].as_str(), view["margins"][0].as_str(), view["lines"].as_u64()), (Some("Letter (8.5 x 11 inches)"), Some("1\""), Some(54)));
        let m = |v: [&str; 4]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let a4 = read_printer_setup("", "A4 (210 x 297 mm)", true, &m(["25.4 mm", "1", "1", "0.5\""])).unwrap();
        let s = PrinterSetup::from_text(&a4).unwrap();
        assert_eq!((s.paper, s.landscape, s.margins, s.metric), ((2100, 2970), true, [1000, 1000, 1000, 500], true));
        assert!(read_printer_setup("", "A4 (210 x 297 mm)", false, &m(["x", "1", "1", "1"])).is_err());
        // Margins that leave no paper between them are refused.
        assert_eq!(read_printer_setup("", "A4 (210 x 297 mm)", false, &m(["5", "1", "5", "1"])), Err(PrinterSetup::MARGINS_MESSAGE));
        assert_eq!(printer_page_css(&a4), "@page { size: 297mm 210mm; margin: 0; }");
        assert_eq!(printer_page_box(&a4).iter().map(|x| x.round() as i32).collect::<Vec<_>>(), [1123, 794, 96, 96, 96, 48]);
        let paged = PrinterSetup::from_text(&printer_setup_page(&a4, 40, 200)).unwrap();
        assert_eq!((paged.lines, paged.chars), (40, 65));
    }

    /// Pages are laid out with the active document's styles: a heading is centred and paragraphs start their own lines.
    #[test]
    fn pages_take_the_documents_styles() {
        let text = "[es~h1.]One[ee~h1.][es~para.]Two[ee~para.][es~para.]Three[ee~para.]";
        let runs: serde_json::Value = serde_json::from_str(&page_runs("a [fts~b]b[fts~i]c[fte~b][fte~i] d", 40, 25, false, Vec::new())).unwrap();
        assert_eq!(runs[0], serde_json::json!([[0, [["a ", 0], ["b", 1], ["c", 3], [" d", 0]]]]));
        let lines = || page_lines(text, 40, 25, false, Vec::new());
        clear_layout_styles();
        assert!(lines().contains("OneTwoThree"), "{}", lines());
        let template = String::from_utf8(shipped("templates/english-ueb-basic.template")).unwrap();
        new_document(false, text, &template).set_layout_styles();
        let pages: Vec<Vec<String>> = serde_json::from_str(&lines()).unwrap();
        let filled: Vec<&str> = pages[0].iter().map(|l| l.trim_end()).filter(|l| !l.is_empty()).collect();
        assert_eq!(filled.iter().map(|l| l.trim_start()).collect::<Vec<_>>(), ["One", "Two", "Three"]);
        assert!(filled[0].starts_with("        "), "{filled:?}");
        clear_layout_styles();
    }
}
