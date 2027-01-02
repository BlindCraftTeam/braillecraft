//! The headless session: a document held in this process over the core, with no window, answering the control
//! methods the tools call. The program's data (tables, templates, embossers) is read from the folders beside the
//! program or the build tree.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use bc_core::command_table::COMMANDS;
use bc_core::doctext::Shown;
use bc_core::dxfile::{self, DxDocument};
use bc_core::DocumentKind;
use bc_core::engine::{LanguageSource, Languages, StyleTable, TableSet, Translator};
use bc_core::filekind::FileKind;
use bc_core::format::{self, Layout, Page};
use bc_core::import_chain::{self, Files, Recipe};
use bc_core::rule_script::RuleScript;
use bc_core::table_list::TableList;
use bc_core::templates::{self, Templates};
use serde_json::{json, Value};

use crate::backend::Backend;
use crate::NEEDS_APP;

/// What makes a file of the document's laid-out pages: bc_core::pdf_export::pdf or bc_core::docx_braille::docx.
type PagesExport = fn(&bc_core::page_draw::Job, &bc_core::printer_setup::PrinterSetup, &craft_font_catalog::Catalog) -> Result<(Vec<u8>, Vec<String>), String>;

/// North American ASCII braille: the character at index p shows the cell with dots p (dot 1 = 1 ... dot 6 = 32).
pub const NABCC: &str = " a1b'k2l@cif/msp\"e3h9o6r^djg>ntq,*5<-u8v.%[$+x!&;:4\\0z7(_?w]#y)=";

/// The dots of a North American ASCII braille character (upper case as lower, the hard hyphen the tables write as the
/// hyphen), 0 for a character outside the set.
pub fn dots_of(c: char) -> u8 {
    let c = if c == '\u{2011}' { '-' } else { c.to_ascii_lowercase() };
    NABCC.find(c).map_or(0, |p| p as u8)
}

/// The Unicode braille pattern of a North American ASCII braille text.
pub fn unicode_braille(text: &str) -> String {
    text.chars().map(|c| if c == '\n' || c == '\r' { c } else { char::from_u32(0x2800 + u32::from(dots_of(c))).unwrap_or(c) }).collect()
}

/// North American ASCII braille from a text that may hold Unicode braille patterns.
pub fn ascii_braille(text: &str) -> String {
    text.chars()
        .map(|c| match c as u32 {
            0x2800..=0x283F => NABCC.chars().nth((c as u32 - 0x2800) as usize).unwrap_or(' '),
            _ => c,
        })
        .collect()
}

/// Finished braille pages (a PEF file's, a score's) as a document.
fn finished(pages: &[Vec<String>]) -> Shown {
    let cells: Vec<char> = NABCC.chars().collect();
    Shown::from_running(&bc_core::pef::running(pages, |c| cells[c]))
}

/// The folders the session reads: where the program's data is.
pub struct DataDirs {
    pub tables: PathBuf,
    pub templates: PathBuf,
    pub embossers: PathBuf,
}

impl DataDirs {
    /// The folders beside the running program (or the build tree); an error names what is missing.
    pub fn find() -> Result<DataDirs, String> {
        let find = |installed: &str, source: &str, marker: &str| bc_core::paths::resource_dir(installed, source, marker).ok_or_else(|| format!("the {installed} folder was not found beside the program"));
        Ok(DataDirs { tables: find("tables", "tables", "index.tsv")?, templates: find("templates", "templates", "index.tsv")?, embossers: find("embossers", "embossers", "embossers.txt")? })
    }

    /// The folders under a workspace root (tests and the build tree).
    pub fn under(root: &Path) -> DataDirs {
        DataDirs { tables: root.join("tables"), templates: root.join("templates"), embossers: root.join("embossers") }
    }
}

/// The folders an automation may read from and write to (`--automation-read-root`, `--automation-write-root`).
#[derive(Default, Clone)]
pub struct Roots {
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
}

impl Roots {
    fn allows(roots: &[PathBuf], path: &Path) -> bool {
        if roots.is_empty() {
            return true;
        }
        let full = path.canonicalize().or_else(|_| path.parent().map(|p| p.canonicalize().map(|c| c.join(path.file_name().unwrap_or_default()))).unwrap_or_else(|| Ok(path.to_path_buf()))).unwrap_or_else(|_| path.to_path_buf());
        roots.iter().any(|r| r.canonicalize().map_or(false, |r| full.starts_with(&r)))
    }
    fn check_read(&self, path: &Path) -> Result<(), String> {
        if Self::allows(&self.read, path) { Ok(()) } else { Err(format!("{} is outside the folders this session may read", path.display())) }
    }
    /// A session kept to certain folders is not let out over the network either.
    fn check_network(&self) -> Result<(), String> {
        if self.read.is_empty() && self.write.is_empty() { Ok(()) } else { Err("this session may only use its own folders, not a network embosser".into()) }
    }
    fn check_write(&self, path: &Path) -> Result<(), String> {
        if Self::allows(&self.write, path) { Ok(()) } else { Err(format!("{} is outside the folders this session may write", path.display())) }
    }
}

struct Shipped(PathBuf);

thread_local! {
    /// The Han rule script, read at the first Chinese character put in a document and kept.
    static HAN_SCRIPT: std::cell::RefCell<Option<RuleScript>> = const { std::cell::RefCell::new(None) };
    /// The character map, read at the first character put in a document that no saved document has a code for.
    static LETTER_MAP: std::cell::RefCell<Option<bc_core::unimap::UniMap>> = const { std::cell::RefCell::new(None) };
}

impl Files for Shipped {
    fn scan_table(&self, name: &str) -> Result<Vec<u8>, String> {
        std::fs::read(self.0.join("scan").join(name)).map_err(|e| format!("{name}: {e}"))
    }
    fn rule_script(&self, name: &str) -> Result<RuleScript, String> {
        RuleScript::open(&self.0.join("rule-scripts").join(name)).map_err(|e| e.to_string())
    }
    fn unimap_tables(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        import_chain::UNIMAP_TABLES
            .iter()
            .map(|n| std::fs::read(self.0.join("unimap").join(n)).map(|b| (n.to_string(), b)).map_err(|e| format!("{n}: {e}")))
            .collect()
    }
    fn japanese_words(&self) -> Result<Vec<u8>, String> {
        std::fs::read(self.0.join(bc_core::japanese::FOLDER).join(bc_core::japanese::FILE)).map_err(|e| format!("{}: {e}", bc_core::japanese::FILE))
    }
    fn word_map(&self, name: &str) -> Result<String, String> {
        std::fs::read(self.0.join("word-styles").join(format!("{name}.map"))).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("{name}: {e}"))
    }
}

/// A state of the document kept for undo and redo.
pub struct Snapshot {
    shown: Shown,
    caret: usize,
    anchor: usize,
    braille: bool,
    cells: u32,
    lines: u32,
    name: String,
    path: Option<PathBuf>,
}

/// The session's document.
pub struct Doc {
    pub braille: bool,
    pub path: Option<PathBuf>,
    pub name: String,
    pub shown: Shown,
    pub tables: [String; 4],
    pub template: String,
    pub styles: StyleTable,
    pub style_list: Vec<(String, String, String)>,
    pub numbering: [u32; 5],
    pub hyphenation: u16,
    pub cells: u32,
    pub lines: u32,
    /// A braille document's own Printer Setup page (lines, characters; settings +129 and +131), kept and saved
    /// (spec A16.2); a print document's is its `lines` and `cells`.
    pub print_page: (u32, u32),
    /// The file gave the document a Printer Setup page of its own; a document without one is saved with none.
    pub print_page_own: bool,
    pub caret: usize,
    pub anchor: usize,
    pub dirty: bool,
    /// The document's music files (bc_core::music), as the document file's section.
    pub music: Vec<(usize, u16, Vec<u8>)>,
    /// The document file it was read from, without its text: what this server does not use itself (the embosser setup
    /// and layout, the contents settings, the saved view, the eBraille metadata, the embedded objects) is saved again.
    file: Option<Box<DxDocument>>,
}

/// The Global, Printer Setup page size of a session: this server keeps no Global, Printer Setup of its own, so it is
/// the setting's default (lines, characters).
const GLOBAL_PRINT_PAGE: (u32, u32) = (dxfile::PRINT_PAGE_DEFAULT.0 as u32, dxfile::PRINT_PAGE_DEFAULT.1 as u32);

/// An in-process session.
/// An answer with the import's notice, if there is one, as its notes.
fn with_notice(answer: Result<Value, String>, notice: Option<String>) -> Result<Value, String> {
    let mut answer = answer?;
    if let Some(n) = notice {
        answer["notes"] = json!([n]);
    }
    Ok(answer)
}

pub struct Headless {
    dirs: DataDirs,
    tables: Rc<TableSet>,
    list: TableList,
    templates: Templates,
    doc: Doc,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    roots: Roots,
}

impl Headless {
    /// A session with a new print document from the default template.
    pub fn open(dirs: DataDirs) -> Result<Headless, String> {
        let tables = Rc::new(TableSet::open(&dirs.tables).map_err(|e| format!("tables: {e}"))?);
        let list = TableList::read(dirs.tables.join("languages.tsv"))?;
        let templates = Templates::open(&dirs.templates)?;
        let mut s = Headless { dirs, tables, list, templates, doc: Doc::empty(false), undo: Vec::new(), redo: Vec::new(), roots: Roots::default() };
        s.new_document(false, None)?;
        Ok(s)
    }

    /// Confines the files the session reads and writes.
    pub fn with_roots(mut self, roots: Roots) -> Headless {
        self.roots = roots;
        self
    }

    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    fn files(&self) -> Shipped {
        Shipped(self.dirs.tables.clone())
    }

    /// Text put in a print document with its Chinese characters written out as a file's are when it is opened
    /// (import_chain::han_written), by the document's print-to-braille table.
    fn han_written(&self, text: &str) -> String {
        let opt = bc_core::word::Options { forward_table: self.doc.tables[0].clone(), ..bc_core::word::Options::default() };
        if !import_chain::is_written_out(text, &opt) {
            return text.to_string();
        }
        let from = self.doc.caret.min(self.doc.anchor);
        let before = self.doc.shown.char_before(from);
        let files = self.files();
        HAN_SCRIPT.with(|s| {
            let mut s = s.borrow_mut();
            if s.is_none() {
                *s = files.rule_script(import_chain::HAN_SCRIPT).ok();
            }
            match s.as_mut() {
                Some(script) => import_chain::han_written(text, &opt, script, before, &files),
                None => text.to_string(),
            }
        })
    }

    /// Text put in a print document: Chinese characters written out, and characters no saved document has a code for
    /// (edit_rules::letter), as when a file with them is opened.
    fn written(&self, text: &str) -> String {
        let text = self.han_written(text);
        if !bc_core::edit_rules::needs_map(&text) {
            return bc_core::edit_rules::letters(&text, None).text;
        }
        LETTER_MAP.with(|m| {
            let mut m = m.borrow_mut();
            if m.is_none() {
                *m = self.files().letter_map().ok();
            }
            bc_core::edit_rules::letters(&text, m.as_ref()).text
        })
    }

    fn template_text(&self, name: &str) -> Result<String, String> {
        let entry = self.templates.by_name(name).ok_or_else(|| format!("no template named {name}"))?;
        self.templates.text(entry)
    }

    fn new_document(&mut self, braille: bool, template: Option<&str>) -> Result<(), String> {
        let name = template.unwrap_or(templates::BUILT_IN_DEFAULT).to_string();
        let text = self.template_text(&name)?;
        let mut doc = Doc::empty(braille);
        doc.template = name;
        doc.apply_template(&text);
        self.doc = doc;
        self.undo.clear();
        self.redo.clear();
        Ok(())
    }

    fn snapshot(&self) -> Snapshot {
        let d = &self.doc;
        Snapshot { shown: d.shown.clone(), caret: d.caret, anchor: d.anchor, braille: d.braille, cells: d.cells, lines: d.lines, name: d.name.clone(), path: d.path.clone() }
    }

    fn restore(&mut self, s: Snapshot) {
        let d = &mut self.doc;
        d.shown = s.shown;
        d.caret = s.caret;
        d.anchor = s.anchor;
        d.braille = s.braille;
        d.cells = s.cells;
        d.lines = s.lines;
        d.name = s.name;
        d.path = s.path;
        d.dirty = true;
    }

    fn remember(&mut self) {
        let snap = self.snapshot();
        self.undo.push(snap);
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.doc.dirty = true;
    }

    fn layout(&self, cells: Option<u32>, lines: Option<u32>) -> Layout {
        let d = &self.doc;
        let (c, l) = (cells.unwrap_or(d.cells).max(1) as usize, lines.unwrap_or(d.lines).max(1) as usize);
        let mut layout = if d.braille { Layout::braille(c, l) } else { Layout::print(c, l) };
        layout.numbers_even = format::Corner::from_code(d.numbering[0]);
        layout.numbers_odd = format::Corner::from_code(d.numbering[1]);
        layout.print_numbers_even = format::Corner::from_code(d.numbering[2]);
        layout.print_numbers_odd = format::Corner::from_code(d.numbering[3]);
        layout.first_number_shown = d.numbering[4].max(1) as usize;
        let file = bc_core::hyphen::file_name(d.hyphenation.min(4) as u8, !d.braille);
        if !file.is_empty() {
            if let Ok(text) = std::fs::read_to_string(self.dirs.tables.join("hyphenation").join(format!("{file}.hct"))) {
                layout.hyphen = bc_core::hyphen::HyphenTable::parse(&text).ok();
            }
        }
        layout
    }

    fn pages(&self, cells: Option<u32>, lines: Option<u32>) -> Vec<Page> {
        format::format(&self.doc.shown, &self.layout(cells, lines), Some(&self.doc.styles))
    }

    fn languages(&self, print: bool) -> Languages {
        let mut l = Languages::from_list(&self.list, LanguageSource::Shipped(self.tables.clone()));
        l.print_document = print;
        l
    }

    /// The table codes of a language by its name, when given.
    fn tables_for(&self, language: Option<&str>) -> Result<[String; 4], String> {
        let Some(name) = language else { return Ok(self.doc.tables.clone()) };
        let want = name.to_lowercase();
        let found = self.list.entries.iter().find(|e| e.name.to_lowercase() == want).or_else(|| self.list.entries.iter().find(|e| e.name.to_lowercase().contains(&want)));
        found.map(|e| e.tables.clone()).ok_or_else(|| format!("no language named {name} (see list_tables)"))
    }

    /// The translator of a rules table and its scan table.
    fn translator(&self, pair: &[String]) -> Result<Rc<Translator>, String> {
        self.tables.translator_with_scan(&pair[0], &pair[1]).map_err(|e| format!("table {}: {e}", pair[0]))
    }

    /// Print text with codes to braille with the document's (or a language's) forward tables: the document's
    /// initial codes in force from the start, its styles looked up.
    fn forward(&self, text: &Shown, language: Option<&str>) -> Result<Shown, String> {
        self.translated(&self.tables_for(language)?[..2], text, None, &self.doc, true).map(|r| r.0)
    }

    fn backward(&self, text: &Shown, language: Option<&str>) -> Result<Shown, String> {
        self.translated(&self.tables_for(language)?[2..], text, None, &self.doc, false).map(|r| r.0)
    }

    /// `text` through the rules table and scan table `pair` with `doc`'s initial codes and styles, and the place in the
    /// result of the caret at place `caret`.
    fn translated(&self, pair: &[String], text: &Shown, caret: Option<usize>, doc: &Doc, to_braille: bool) -> Result<(Shown, usize), String> {
        self.translator(pair)?.translate_document(text, caret, &doc.styles, Some(&self.languages(to_braille))).map_err(|e| format!("Translation failed: {e}"))
    }

    /// Reads a file into a document of the kind its name and content say (or `kind`). `params` may also name a
    /// PowerPoint presentation's `speaker_notes` (true brings them in; the Global, PowerPoint Importer setting of the
    /// desktop program, which a headless session does not have). A notice to pass on comes back beside the text (a
    /// PDF's pages read by text recognition).
    fn read_file(&self, path: &Path, params: &Value) -> Result<(bool, Shown, Option<DxDocument>, Option<String>), String> {
        let notice = std::cell::RefCell::new(None);
        let (braille, shown, file) = self.read_file_kind(path, params, &notice)?;
        Ok((braille, shown, file, notice.into_inner()))
    }

    fn read_file_kind(&self, path: &Path, params: &Value, notice: &std::cell::RefCell<Option<String>>) -> Result<(bool, Shown, Option<DxDocument>), String> {
        let (kind, code_page, template) = (params.get("kind").and_then(Value::as_str), params.get("code_page").and_then(Value::as_str), params.get("template").and_then(Value::as_str));
        self.roots.check_read(path)?;
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let detected = bc_core::filekind::detect(&name, &bytes);
        let kind = match kind {
            Some(k) => FileKind::filters().iter().map(|f| f.0).chain([FileKind::Document, FileKind::Pef, FileKind::MusicXml, FileKind::Markdown, FileKind::Sgml]).find(|f| format!("{f:?}").eq_ignore_ascii_case(k)).ok_or_else(|| format!("unknown import kind {k}"))?,
            None => detected,
        };
        // A LaTeX file's parts from the files beside it.
        let bytes = if kind == FileKind::Tex {
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let (whole, missing) = bc_core::latex::joined(&bytes, &stem, &|name| bc_core::latex::beside(path, name));
            *notice.borrow_mut() = missing;
            whole
        } else {
            bytes
        };
        let files = self.files();
        let unknown = 0u8;
        // The names are in capitals (bc_core::codepages).
        let page = code_page.unwrap_or("WINDOWS-1252").to_uppercase();
        let template_text = match template {
            Some(t) => Some(self.template_text(t)?),
            None => None,
        };
        let map = template_text.as_deref().map(|t| bc_core::word::map_file_name(&templates::styles(t).lookup(b"word:mws", 0).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default())).unwrap_or_else(|| "default".into());
        // The Word importer's defaults, with the template's print-to-braille table for the Han script's language and its
        // style names for the Word recipe's math steps (the PDF import's styles too).
        let forward = template_text.as_deref().and_then(templates::tables).map(|t| t[0].clone()).unwrap_or_default();
        let styles: Vec<String> = template_text.as_deref().map(|t| templates::styles(t).entries().map(|(n, _, _)| n.to_string()).collect()).unwrap_or_default();
        let slide_notes = params.get("speaker_notes").and_then(Value::as_bool).unwrap_or(false);
        let word = bc_core::word::Options { forward_table: forward, styles: styles.clone(), slide_notes, ..bc_core::word::Options::default() };
        let chain = |recipe: Recipe, braille: bool| -> Result<(bool, Shown, Option<DxDocument>), String> {
            let got = import_chain::run(&bytes, &recipe, &files);
            // A message beside a text that came in goes with it.
            if !got.errors.is_empty() {
                let messages = got.errors.join("\n");
                if got.text.is_empty() {
                    return Err(messages);
                }
                let before = notice.take();
                *notice.borrow_mut() = Some(before.map_or(messages.clone(), |b| format!("{b}\n{messages}")));
            }
            let shown = Shown::from_running(&bc_core::internal::decode(&got.text));
            // Braille from before UEB becomes print, with the table of its own code and the template's styles.
            if let Some(code) = got.back_table {
                let text = match &template_text {
                    Some(t) => t.clone(),
                    None => self.template_text(templates::BUILT_IN_DEFAULT)?,
                };
                let mut doc = Doc::empty(true);
                doc.apply_template(&text);
                return Ok((false, self.translated(&[code.to_string(), String::new()], &shown, None, &doc, false)?.0, None));
            }
            Ok((braille, shown, None))
        };
        match kind {
            FileKind::Document => {
                let mut d = dxfile::read(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                if d.take_newer_tables() {
                    *notice.borrow_mut() = Some(dxfile::OLDER_TABLE_NOTICE.into());
                }
                let braille = d.kind == DocumentKind::Braille;
                Ok((braille, Shown::from_running(&d.text), Some(d)))
            }
            FileKind::Pef => {
                let xml = String::from_utf8_lossy(&bytes);
                let pages = bc_core::pef::read(&xml)?;
                Ok((true, finished(&pages), None))
            }
            FileKind::MusicXml => {
                let page = Doc::empty(true);
                let word = |key: &str| params.get(key).and_then(Value::as_str).unwrap_or_default();
                let pedal = if params.get("pedal_marks").and_then(Value::as_bool) == Some(false) { "no" } else { "yes" };
                let options = bc_core::music::layout::Options::kept(page.cells as usize, page.lines as usize, word("music_score"), word("keyboard_music"), pedal);
                let (pages, notices) = bc_core::music::transcribe(&bytes, &options)?;
                if !notices.is_empty() {
                    *notice.borrow_mut() = Some(notices.join("\n"));
                }
                Ok((true, finished(&pages), None))
            }
            FileKind::Pdf | FileKind::Picture => {
                let bytes = if kind == FileKind::Picture { bc_ocr::picture::to_pdf(&bytes)? } else { bytes };
                let mut reader = bc_ocr::reader(&bytes, crate::ocr::engine);
                let got = bc_core::pdf_import::import_with(&bytes, &Default::default(), &styles, Some(&mut reader), &mut |_, _| true)?;
                *notice.borrow_mut() = got.ocr.notice();
                let text = import_chain::run(got.text.as_bytes(), &Recipe::Pdf(word, unknown), &files);
                if !text.errors.is_empty() {
                    let messages: Vec<String> = notice.take().into_iter().chain(text.errors).collect();
                    *notice.borrow_mut() = Some(messages.join("\n"));
                }
                Ok((false, Shown::from_running(&bc_core::internal::decode(&text.text)), None))
            }
            FileKind::Docx => chain(Recipe::Docx(word, map, unknown), false),
            FileKind::Word => chain(Recipe::Doc(word, map, unknown), false),
            FileKind::OpenDocument => chain(Recipe::OpenDocument(word, unknown), false),
            FileKind::Xlsx => chain(Recipe::Excel(word, unknown), false),
            FileKind::Xls | FileKind::Xlsb => chain(Recipe::Xls(word, unknown), false),
            FileKind::Ods => chain(Recipe::Ods(word, unknown), false),
            FileKind::Csv => chain(Recipe::Csv(word, unknown, false), false),
            FileKind::Tsv => chain(Recipe::Csv(word, unknown, true), false),
            FileKind::Daisy => chain(Recipe::Daisy(word, unknown), false),
            FileKind::Pages => chain(Recipe::Pages(word, map, unknown), false),
            FileKind::WordPerfect => chain(Recipe::WordPerfect(bc_core::wp_import::Options::default(), word), false),
            FileKind::Hangul => chain(Recipe::Hangul(word, unknown), false),
            FileKind::Tex => chain(Recipe::tex(&bytes, word, unknown), false),
            FileKind::MathMl => chain(Recipe::MathMl(word, unknown), false),
            FileKind::AsciiMath => chain(Recipe::AsciiMath(word, unknown), false),
            FileKind::Markdown => chain(Recipe::Markdown(word, unknown), false),
            FileKind::Epub => chain(Recipe::Epub(word, unknown), false),
            FileKind::Mobi => chain(Recipe::Mobi(word, unknown), false),
            FileKind::Fb2 => chain(Recipe::Fb2(word, unknown), false),
            FileKind::XmlDoc => chain(Recipe::XmlDoc(word, unknown), false),
            FileKind::Scribus => chain(Recipe::Scribus(word, unknown), false),
            FileKind::AsciiDoc => chain(Recipe::AsciiDoc(word, unknown), false),
            FileKind::Rst => chain(Recipe::Rst(word, unknown), false),
            FileKind::Pptx => chain(Recipe::Pptx(word, unknown), false),
            FileKind::InDesign => chain(Recipe::Idml(word, unknown), false),
            FileKind::Bbx => chain(Recipe::Bbx(word, unknown), false),
            FileKind::BbxBraille => chain(Recipe::BbxBraille(word, bc_core::braide::Settings::default()), true),
            FileKind::Ebraille => chain(Recipe::Ebraille(word), true),
            FileKind::Sgml => chain(Recipe::Html(word, unknown), false),
            FileKind::CodedText => chain(Recipe::CodedText(word, page, unknown), false),
            FileKind::FormattedText => chain(Recipe::FormattedText(word, page, unknown), false),
            FileKind::CodedBraille => chain(Recipe::CodedBraille, true),
            FileKind::PreUebBraille => chain(Recipe::PreUeb, false),
            FileKind::Orbit => chain(Recipe::Orbit, true),
            FileKind::FormattedBraille => chain(Recipe::FormattedBraille(bc_core::braide::Settings::default()), true),
            FileKind::Rtf => chain(Recipe::Rtf(word, map, unknown), false),
            FileKind::Unsupported | FileKind::Music => Err("This document cannot be imported into BrailleCraft.  It appears to be in an unsupported file format.".into()),
        }
    }

    fn open_file(&mut self, params: &Value) -> Result<Value, String> {
        let path = PathBuf::from(params.get("path").and_then(Value::as_str).ok_or("missing `path`")?);
        let (braille, shown, file, notice) = self.read_file(&path, params)?;
        let template = params.get("template").and_then(Value::as_str).unwrap_or(templates::BUILT_IN_DEFAULT).to_string();
        let text = self.template_text(&template)?;
        let mut doc = Doc::empty(braille);
        doc.template = template;
        doc.apply_template(&text);
        if let Some(f) = &file {
            doc.tables = f.tables.clone();
            doc.numbering = f.page_numbering;
            doc.hyphenation = f.hyphenation;
            doc.music = bc_core::music::carried(&f.sections);
            // The document's own Printer Setup page, the Global, Printer Setup page size when the file holds none
            // (spec A16.4 unknown 6); a print document is laid out on it, a braille document keeps it.
            let (l, c) = dxfile::print_page_or(f.print_page, GLOBAL_PRINT_PAGE);
            doc.print_page_own = f.print_page.0 != 0 && f.print_page.1 != 0;
            if braille {
                doc.print_page = (l, c);
                if let Some(l) = &f.layout {
                    (doc.cells, doc.lines) = (u32::from(l.cells), u32::from(l.lines));
                }
            } else {
                doc.lines = l;
                doc.cells = c;
            }
            if !f.styles.is_empty() {
                doc.style_list = f.styles.clone();
                doc.styles = style_table(&f.styles);
            }
        }
        // The caret where the document was saved (settings +22).
        if let Some(f) = &file {
            doc.caret = Shown::shown_place(&f.text, f.caret as usize).min(shown.text.chars().count());
            doc.anchor = doc.caret;
        }
        doc.file = file.map(|f| Box::new(DxDocument { text: String::new(), ..f }));
        doc.shown = shown;
        doc.path = Some(path.clone());
        doc.name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        doc.dirty = false;
        self.doc = doc;
        self.undo.clear();
        self.redo.clear();
        with_notice(self.inspect(), notice)
    }

    fn insert_file(&mut self, params: &Value) -> Result<Value, String> {
        let path = PathBuf::from(params.get("path").and_then(Value::as_str).ok_or("missing `path`")?);
        // A music file goes into the document itself, with a code for it at the caret.
        self.roots.check_read(&path)?;
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bc_core::music::is_music(&bytes) {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let code = bc_core::music::insert(&mut self.doc.music, &name, &bytes);
            self.insert_at_caret(&code);
            return with_notice(self.inspect(), Some(bc_core::music::NOT_TRANSLATED.into()));
        }
        let (braille, mut shown, file, notice) = self.read_file(&path, params)?;
        if braille != self.doc.braille {
            return Err(if braille { "Braille files cannot be inserted into a print document.".into() } else { "Print files cannot be inserted into a braille document.".into() });
        }
        if let Some(f) = file {
            shown = Shown::from_running(&bc_core::music::join(&mut self.doc.music, &f.sections, &f.text));
        }
        self.insert_at_caret(&shown);
        with_notice(self.inspect(), notice)
    }

    /// Puts `put` in at the caret, which stays before it; a selection is only given up.
    fn insert_at_caret(&mut self, put: &Shown) {
        let at = self.doc.caret;
        self.doc.anchor = at;
        self.insert_shown(put);
        (self.doc.caret, self.doc.anchor) = (at, at);
    }

    fn insert_shown(&mut self, put: &Shown) {
        self.remember();
        let (from, to) = (self.doc.caret.min(self.doc.anchor), self.doc.caret.max(self.doc.anchor));
        let len = self.doc.shown.text.chars().count();
        let (from, to) = (from.min(len), to.min(len));
        let before = self.doc.shown.slice(0, from);
        let after = self.doc.shown.slice(to, len);
        let mut out = before;
        out.push(put);
        let caret = out.text.chars().count();
        out.push(&after);
        self.doc.shown = out;
        self.doc.caret = caret;
        self.doc.anchor = caret;
    }

    fn dx_document(&self, version: u16) -> DxDocument {
        let d = &self.doc;
        // The older format names tables by their older names where their code is in the initial codes (spec A15.1).
        let tables = if version == 0 {
            let initial = d.initial_codes();
            dxfile::older_table_names(&d.tables, |code| dxfile::codes_hold(&initial, code))
        } else {
            d.tables.clone()
        };
        let kind = if d.braille { DocumentKind::Braille } else { DocumentKind::Print };
        // A translated document keeps the file's settings, setup and metadata, but not its view and objects.
        let file = d.file.as_deref();
        let same = file.filter(|f| f.kind == kind);
        let short = |n: u32| n.min(u32::from(u16::MAX)) as u16;
        let music = |s: &&(usize, u16, Vec<u8>)| s.0 == bc_core::music::SLOT && s.1 == bc_core::music::KIND;
        DxDocument {
            kind,
            version,
            page_numbering: d.numbering,
            translated_line: same.is_some_and(|f| f.translated_line),
            six_key: same.is_some_and(|f| f.six_key),
            tables,
            text: d.shown.to_running(),
            styles: d.style_list.clone(),
            style_index: Vec::new(),
            coded_view: same.is_some_and(|f| f.coded_view),
            hyphenation: d.hyphenation,
            view_font: same.map_or(0, |f| f.view_font),
            settings: file.map(|f| f.settings.clone()).unwrap_or_default(),
            embosser: file.map(|f| f.embosser.clone()).unwrap_or_default(),
            sections: same.iter().flat_map(|f| &f.sections).filter(|s| !music(s)).chain(&d.music).cloned().collect(),
            layout: file.and_then(|f| f.layout.clone()).map(|l| if d.braille { dxfile::DxLayout { cells: short(d.cells), lines: short(d.lines), ..l } } else { l }),
            ebraille: file.and_then(|f| f.ebraille.clone()),
            caret: d.shown.running_place(d.caret).min(u32::MAX as usize) as u32,
            print_page: {
                let (l, c) = if d.braille { d.print_page } else { (d.lines, d.cells) };
                if d.print_page_own { (l.min(u32::from(u16::MAX)) as u16, c.min(u32::from(u16::MAX)) as u16) } else { (0, 0) }
            },
        }
    }

    fn save(&mut self, params: &Value) -> Result<Value, String> {
        let path = match params.get("path").and_then(Value::as_str) {
            Some(p) => PathBuf::from(p),
            None => self.doc.path.clone().ok_or("the document has no file yet: give `path`")?,
        };
        let path = if path.extension().is_none() { path.with_extension(if self.doc.braille { "dxb" } else { "dxp" }) } else { path };
        self.roots.check_write(&path)?;
        let bytes = dxfile::write(&self.dx_document(1));
        bc_core::paths::write_over(&path, &bytes)?;
        self.doc.path = Some(path.clone());
        self.doc.name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.doc.dirty = false;
        Ok(json!({"path": path.display().to_string(), "bytes": bytes.len()}))
    }

    fn script(&self, name: &str) -> Result<RuleScript, String> {
        self.files().rule_script(name)
    }

    /// The text through the text export table (the LaTeX and MathJax exports) in the table's own output mode, with
    /// the document's styles and the language switches of a print document (spec A15.9), or the body as the file
    /// stores it.
    fn text_export(&self) -> Vec<u8> {
        let running = self.doc.shown.to_running();
        let languages = self.languages(true);
        let tr = self.tables.translator_with_scan("txxtxa", "binary").ok();
        let out = tr.and_then(|t| t.text_export(&running, Some(&self.doc.styles), Some(&languages)).ok());
        out.unwrap_or_else(|| dxfile::body_bytes(&running))
    }

    fn export(&mut self, params: &Value) -> Result<Value, String> {
        let path = PathBuf::from(params.get("path").and_then(Value::as_str).ok_or("missing `path`")?);
        self.roots.check_write(&path)?;
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = params.get("type").and_then(Value::as_str).map(|t| t.to_lowercase()).unwrap_or(ext.clone());
        let cells = params.get("cells").and_then(Value::as_u64).map(|c| c as u32);
        let lines = params.get("lines").and_then(Value::as_u64).map(|l| l as u32);
        let braille = self.doc.braille;
        let running = self.doc.shown.to_running();
        let mut notes: Vec<String> = Vec::new();
        let bytes: Vec<u8> = match kind.as_str() {
            "dxp" | "dxb" | "document" => dxfile::write(&self.dx_document(1)),
            "older" => dxfile::write(&self.dx_document(0)),
            "brf" | "brl" => {
                if !braille {
                    return Err("formatted braille is written from a braille document: translate first".into());
                }
                let mut out = Vec::new();
                for page in self.pages(cells, lines) {
                    for line in &page.lines {
                        out.extend_from_slice(line.text.trim_end_matches(' ').as_bytes());
                        out.extend_from_slice(b"\r\n");
                    }
                    out.push(0x0C);
                }
                out
            }
            "pef" => {
                if !braille {
                    return Err("PEF is written from a braille document: translate first".into());
                }
                let pages = self.pages(cells, lines);
                let (c, l) = (cells.unwrap_or(self.doc.cells) as usize, lines.unwrap_or(self.doc.lines) as usize);
                bc_core::pef::write(&pages, c, l, false, &self.doc.name, &format!("braillecraft-{}", self.doc.name), "", dots_of).into_bytes()
            }
            "prf" | "formatted" => {
                let pages = self.pages(cells, lines);
                format::formatted_text_file(&pages, params.get("code_page").and_then(Value::as_str).unwrap_or("ISO-8859-1"))
            }
            "txt" | "bru" | "coded" => {
                let body = dxfile::body_bytes(&running);
                let mut scripts = [self.script(if braille { "coded-braille.rules" } else { "coded-text.rules" })?, self.script("coded-wrap.rules")?];
                bc_core::rule_script::run_all(&mut scripts, &body).map_err(|e| e.to_string())?
            }
            "sgm" | "sgml" if !braille => {
                let names = bc_core::html_export::SGML_SCRIPTS;
                let mut scripts = [self.script(names[0])?, self.script(names[1])?, self.script(names[2])?];
                bc_core::html_export::sgml(&dxfile::body_bytes(&running), &mut scripts)?
            }
            "lbf" | "refreshable" => bc_core::lbf::write(&running, &self.doc.style_list),
            "htm" | "html" => {
                let names = bc_core::html_export::SCRIPTS;
                let mut scripts = [self.script(names[0])?, self.script(names[1])?, self.script(names[2])?, self.script(names[3])?];
                bc_core::html_export::html(&dxfile::body_bytes(&running), &mut scripts)?
            }
            "mathjax" => {
                let middle = bc_core::html_export::mark_lists(&self.text_export());
                let body = self.script("mathjax.rules")?.run(&middle).map_err(|e| e.to_string())?;
                bc_core::html_export::with_mathjax(&bc_core::html_export::with_lists(&body, false))
            }
            "tex" | "latex" => {
                let middle = bc_core::html_export::mark_lists(&self.text_export());
                bc_core::html_export::with_lists(&self.script("latex.rules")?.run(&middle).map_err(|e| e.to_string())?, true)
            }
            "md" | "markdown" => {
                if braille {
                    let pages: Vec<Vec<String>> = self.pages(cells, lines).iter().map(|p| p.lines.iter().map(|l| unicode_braille(&l.text)).collect()).collect();
                    bc_core::markdown::braille_pages(&pages).into_bytes()
                } else {
                    let names = bc_core::html_export::SCRIPTS;
                    let mut scripts = [self.script(names[0])?, self.script(names[1])?, self.script(names[2])?, self.script(names[3])?];
                    let page = bc_core::html_export::html(&dxfile::body_bytes(&running), &mut scripts)?;
                    bc_core::markdown::from_html(&page).into_bytes()
                }
            }
            "epub" | "ebrl" | "ebraille" => {
                let ebrl = kind != "epub";
                if ebrl && !braille {
                    return Err("eBraille is written from a braille document: translate first".into());
                }
                if !ebrl && braille {
                    return Err("EPUB 3 is written from a print document; a braille document is written as ebrl".into());
                }
                // The same writer as the desktop's and the web's Save As eBraille / EPUB 3 (bc_core::ebraille); this
                // server keeps no eBraille metadata, so the package takes the translation table's language and
                // braille system, the first heading or the file name as its title, and a new identifier.
                let styles = &self.doc.style_list;
                let kinds = |name: &str| bc_core::ebraille::kind_of(name, styles.iter().find(|s| s.0 == name).map_or("", |s| s.1.as_str()));
                let cell = |c: char| dots_of(c);
                let entry = self.list.entry_for(&self.doc.tables).map(|(i, _)| &self.list.entries[i]);
                let meta = bc_core::ebraille::Metadata::default();
                let name = path.to_string_lossy();
                bc_core::ebraille::package(&bc_core::ebraille::Input {
                    running: &running,
                    braille,
                    kinds: &kinds,
                    cell: &cell,
                    meta: &meta,
                    default_language: entry.and_then(|e| e.ebraille_language()),
                    default_system: entry.and_then(|e| e.ebraille_system()),
                    name: &name,
                })
            }
            "odt" | "rtf" if braille => return Err(format!("{kind} is written from a print document")),
            "docx" | "word" | "odt" | "rtf" if !braille => {
                let names = bc_core::html_export::SCRIPTS;
                let mut scripts = [self.script(names[0])?, self.script(names[1])?, self.script(names[2])?, self.script(names[3])?];
                let mut wrap = self.script("coded-wrap.rules")?;
                let html = bc_core::html_export::docx_html(&dxfile::body_bytes(&running), &mut scripts, &mut wrap)?;
                match kind.as_str() {
                    "odt" => bc_core::flow_export::odt(&html)?,
                    "rtf" => bc_core::flow_export::rtf(&html)?,
                    _ => bc_core::docx_export::docx(&html),
                }
            }
            "pdf" | "docx" | "word" => {
                let make = if kind == "pdf" { bc_core::pdf_export::pdf } else { bc_core::docx_braille::docx };
                let (out, said) = self.pages_file(cells, lines, make)?;
                notes = said;
                out
            }
            "png" | "svg" => {
                let files: Vec<Vec<u8>> = if kind == "png" {
                    let (pdf, said) = self.pages_file(cells, lines, bc_core::pdf_export::pdf)?;
                    notes = said;
                    bc_ocr::page_image::pngs(&pdf)?
                } else {
                    bc_core::picture::svgs(&self.doc.shown).into_iter().map(String::into_bytes).collect()
                };
                if files.is_empty() {
                    return Err(bc_core::picture::NO_TACTILE.into());
                }
                // Several go out under numbered names beside the one given.
                let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let mut written = Vec::new();
                for (n, bytes) in files.iter().enumerate() {
                    let to = if files.len() == 1 { path.clone() } else { path.with_file_name(format!("{}.{kind}", bc_core::picture::numbered(&stem, n + 1, files.len()))) };
                    bc_core::paths::write_over(&to, &bytes)?;
                    written.push(json!({"path": to.display().to_string(), "bytes": bytes.len()}));
                }
                let mut answer = json!({"type": kind, "files": written});
                if !notes.is_empty() {
                    answer["notes"] = json!(notes);
                }
                return Ok(answer);
            }
            other => return Err(format!("unknown export type {other}; types: dxp, dxb, older, brf, pef, prf, txt, bru, lbf, htm, mathjax, tex, md, epub, ebrl, docx, odt, rtf, pdf, png, svg")),
        };
        bc_core::paths::write_over(&path, &bytes)?;
        let mut answer = json!({"path": path.display().to_string(), "type": kind, "bytes": bytes.len()});
        if !notes.is_empty() {
            answer["notes"] = json!(notes);
        }
        Ok(answer)
    }

    /// A PDF (or a braille document's Word file) of the document's pages as the desktop's Save As writes them
    /// (plan line D9), with the faces it would print in: Courier New for a print document, the North American
    /// braille font for a braille one (this server keeps no Global, Fonts), the size found for the page, Global,
    /// Printer Setup's default paper and margins; and what is to be said about the faces.
    fn pages_file(&self, cells: Option<u32>, lines: Option<u32>, make: PagesExport) -> Result<(Vec<u8>, Vec<String>), String> {
        let braille = self.doc.braille;
        let (c, l) = (cells.unwrap_or(self.doc.cells).max(1) as usize, lines.unwrap_or(self.doc.lines).max(1) as usize);
        let job = bc_core::page_draw::Job {
            title: self.doc.name.rsplit_once('.').map_or(self.doc.name.as_str(), |(s, _)| s).to_string(),
            pages: self.pages(cells, lines).into_iter().map(|p| Some(std::rc::Rc::new(p))).collect(),
            interline: Vec::new(),
            page_font: if braille { bc_core::print_geometry::PageFont::Braille } else { bc_core::print_geometry::PageFont::Print },
            face: if braille { "BrailleCraft North American" } else { "Courier New" }.to_string(),
            size: None,
            lines: l,
            chars: c,
            line_numbers: false,
            number_face: String::new(),
            number_size: 10,
            margins: None,
            attributes: format::text_attributes(&self.doc.shown),
            structure: bc_core::structure::Structure::of(&self.doc.shown),
            language: self
                .list
                .entry_for(&self.doc.tables)
                .and_then(|(i, _)| self.list.entries[i].ebraille_language())
                .and_then(|l| bc_core::table_list::language_tag(l, braille)),
        };
        make(&job, &bc_core::printer_setup::PrinterSetup::default(), crate::fonts::catalog())
    }

    fn inspect(&self) -> Result<Value, String> {
        let d = &self.doc;
        let pages = self.pages(None, None);
        let pos = d.caret;
        let (page, line, column) = format::locate(&pages, pos);
        let open = bc_core::status::open_styles(&d.shown, pos as i64);
        let style = format::table_at(&pages, pos).map_or_else(|| bc_core::status::style_text(&d.shown, pos as i64), |t| t.status(pos));
        let status = bc_core::status::StatusLine { style, location: Some((page, line, column)), character: bc_core::status::char_field(&d.shown, pos as i64, false), six_key: false, highlight: false, keyboard: false }.text();
        Ok(json!({
            "kind": if d.braille { "braille" } else { "print" },
            "name": d.name,
            "path": d.path.as_ref().map(|p| p.display().to_string()),
            "template": d.template,
            "tables": d.tables,
            "characters": d.shown.text.chars().count(),
            "codes": d.shown.codes.len(),
            "cells": d.cells, "lines": d.lines, "pages": pages.len(),
            "caret": d.caret, "selection": [d.caret.min(d.anchor), d.caret.max(d.anchor)],
            "page": page, "line": line, "column": column,
            "open_styles": open,
            "status": status,
            "styles": d.styles.entries().map(|(n, _, _)| n.to_string()).collect::<Vec<_>>(),
            "dirty": d.dirty,
        }))
    }

    fn select(&mut self, params: &Value) -> Result<Value, String> {
        let len = self.doc.shown.text.chars().count();
        if let Some(text) = params.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
            let n = params.get("occurrence").and_then(Value::as_u64).unwrap_or(1).max(1) as usize;
            let hay: Vec<char> = self.doc.shown.text.chars().collect();
            let needle: Vec<char> = text.chars().collect();
            let mut seen = 0;
            let mut found = None;
            for start in 0..hay.len().saturating_sub(needle.len() - 1) {
                if hay[start..start + needle.len()] == needle[..] {
                    seen += 1;
                    if seen == n {
                        found = Some(start);
                        break;
                    }
                }
            }
            let start = found.ok_or_else(|| format!("occurrence {n} of {text:?} not found"))?;
            self.doc.anchor = start;
            self.doc.caret = start + needle.len();
        } else {
            let from = params.get("from").and_then(Value::as_u64).map(|v| v as usize).unwrap_or(self.doc.anchor).min(len);
            let to = params.get("to").and_then(Value::as_u64).map(|v| v as usize).unwrap_or(from).min(len);
            self.doc.anchor = from;
            self.doc.caret = to;
        }
        Ok(json!({"selection": [self.doc.caret.min(self.doc.anchor), self.doc.caret.max(self.doc.anchor)], "text": self.doc.shown.slice(self.doc.caret.min(self.doc.anchor), self.doc.caret.max(self.doc.anchor)).text}))
    }

    fn execute(&mut self, params: &Value) -> Result<Value, String> {
        let id = params.get("command").and_then(Value::as_i64).ok_or("missing `command` (a command id)")? as i32;
        let p = params.get("params").cloned().unwrap_or(json!({}));
        if bc_core::command_table::by_id(id).is_none() {
            return Err(format!("no command with id {id}"));
        }
        match id {
            1101 => {
                let braille = p.get("braille").and_then(Value::as_bool).unwrap_or(false);
                let template = p.get("template").and_then(Value::as_str).map(str::to_string);
                self.new_document(braille, template.as_deref())?;
                self.inspect()
            }
            1102 => self.open_file(&p),
            1105 => self.save(&p),
            1106 => self.export(&p),
            1109 => self.translate_document(),
            1201 => self.undo_redo(false, 1),
            1202 => self.undo_redo(true, 1),
            1206 => {
                if self.doc.caret == self.doc.anchor {
                    let len = self.doc.shown.text.chars().count();
                    if self.doc.caret < len {
                        self.doc.anchor = self.doc.caret + 1;
                    }
                }
                self.insert_shown(&Shown::default());
                self.inspect()
            }
            1207 => {
                self.doc.anchor = 0;
                self.doc.caret = self.doc.shown.text.chars().count();
                self.inspect()
            }
            1213 => self.insert_file(&p),
            1413 => self.contents(&p),
            1701..=2404 => {
                use bc_core::menu_codes::{Dynamic, Insert};
                let Some(what) = bc_core::menu_codes::insert(id) else { return Err(format!("command {id} inserts nothing")) };
                let put = match what {
                    Insert::Text(t) => Shown::marked(t),
                    // Before each word of the selection and at its start.
                    Insert::EachWord(t) => {
                        let (from, to) = (self.doc.caret.min(self.doc.anchor), self.doc.caret.max(self.doc.anchor));
                        if from != to {
                            self.remember();
                            let code = Shown::marked(t);
                            for p in bc_core::menu_codes::each_word_places(&self.doc.shown.text, from, to) {
                                let len = self.doc.shown.text.chars().count();
                                let mut out = self.doc.shown.slice(0, p);
                                out.push(&code);
                                out.push(&self.doc.shown.slice(p, len));
                                self.doc.shown = out;
                            }
                            let shift = code.text.chars().count();
                            self.doc.anchor = from;
                            self.doc.caret = from + shift;
                            return self.inspect();
                        }
                        Shown::marked(t)
                    }
                    Insert::Pair(..) | Insert::Before(_) => {
                        let (a, b) = if let Insert::Pair(a, b) = what { (a, b) } else if let Insert::Before(a) = what { (a, "") } else { ("", "") };
                        let (from, to) = (self.doc.caret.min(self.doc.anchor), self.doc.caret.max(self.doc.anchor));
                        let middle = self.doc.shown.slice(from, to);
                        let mut s = Shown::marked(a);
                        s.push(&middle);
                        s.push(&Shown::marked(b));
                        s
                    }
                    Insert::Setting(d) => match d {
                        Dynamic::Grade0 => Shown::marked("[cz]"),
                        Dynamic::Cbc => Shown::marked("[cb]"),
                        Dynamic::FlushRightLeader => Shown::marked("[fr;p~\".]"),
                        Dynamic::NewPage => Shown::marked("[pg]"),
                        Dynamic::NewReferencePage => Shown::marked("[lea]"),
                        Dynamic::TerminationSign => Shown::plain(if self.doc.braille { ",'" } else { "&@" }),
                        Dynamic::HardSpace => Shown::plain("\u{a0}"),
                    },
                };
                self.insert_shown(&put);
                self.inspect()
            }
            _ => Err(format!("command {id} {NEEDS_APP}")),
        }
    }

    /// Layout, Generate Table of Contents for a braille document, as the program makes it after its dialog, with what
    /// the dialog asks as parameters: `style` (a contents style by name; the document's own when left out), `levels`,
    /// `page_numbers` (braille, print or both), and the headings `title`, `left` and `right` in ASCII braille. The
    /// heading styles get the codes the table is made from when they lack them.
    fn contents(&mut self, p: &Value) -> Result<Value, String> {
        use bc_core::toc;
        if !self.doc.braille {
            return Err("a table of contents is made in a braille document: translate first (command 1109)".into());
        }
        let text = std::fs::read_to_string(self.dirs.templates.join("tocdef.txt")).map_err(|e| format!("tocdef.txt: {e}"))?;
        let shipped = toc::parse(&text).map_err(|e| e.message("tocdef.txt"))?;
        let end = |d: &Doc, name: &str| d.style_list.iter().find(|s| s.0.eq_ignore_ascii_case(name)).map(|s| s.2.clone());
        let (number, own) = toc::from_settings(self.doc.file.as_ref().map_or(&[][..], |f| &f.settings));
        let mut t = match p.get("style").and_then(Value::as_str) {
            Some(name) => shipped.iter().find(|s| !s.name.is_empty() && s.name.eq_ignore_ascii_case(name)).cloned().ok_or_else(|| {
                let names: Vec<&str> = shipped.iter().map(|s| s.name.as_str()).filter(|n| !n.is_empty()).collect();
                format!("no contents style named {name}; styles: {}", names.join(", "))
            })?,
            None => toc::effective(number, &own, &shipped, &end(&self.doc, toc::NUMPOS_STYLE).unwrap_or_default(), &end(&self.doc, toc::END_STYLE).unwrap_or_default()),
        };
        if let Some(n) = p.get("levels").and_then(Value::as_i64) {
            t.lowest = n.clamp(1, 99);
        }
        match p.get("page_numbers").and_then(Value::as_str) {
            Some("braille") => t.page_numbers = 0,
            Some("print") => t.page_numbers = 1,
            Some("both") => t.page_numbers = 2,
            Some(other) => return Err(format!("unknown page_numbers {other}: braille, print or both")),
            None => {}
        }
        let heading = |key: &str, style: &str| p.get(key).and_then(Value::as_str).map(|s| Shown::marked(s).to_running()).or_else(|| end(&self.doc, style));
        let headings = toc::Headings {
            title: heading("title", toc::TITLE_STYLE),
            left: heading("left", toc::LEFT_STYLE).unwrap_or_default(),
            right: heading("right", toc::RIGHT_STYLE).unwrap_or_default(),
        };
        self.remember();
        let list = &mut self.doc.style_list;
        if let Some(k) = toc::missing_rp_codes(|n| list.iter().find(|s| s.0.eq_ignore_ascii_case(n)).map(|s| s.1.clone())) {
            for (i, name) in toc::RP_STYLES[k].iter().enumerate() {
                if let Some(s) = list.iter_mut().find(|s| s.0.eq_ignore_ascii_case(name)) {
                    (s.1, s.2) = toc::with_rp_codes(i + 1, &s.1, &s.2);
                }
            }
            self.doc.styles = style_table(&self.doc.style_list);
        }
        let layout = self.layout(None, None);
        let g = toc::generate(&self.doc.shown, self.doc.caret, &t, &headings, self.doc.cells as usize, &mut |s| format::format(s, &layout, Some(&self.doc.styles)));
        let len = self.doc.shown.text.chars().count();
        let mut out = self.doc.shown.slice(0, g.from);
        out.push(&g.insert);
        out.push(&self.doc.shown.slice(g.to, len));
        self.doc.shown = out;
        self.doc.caret = g.caret;
        self.doc.anchor = g.caret;
        let mut answer = self.inspect()?;
        answer["entries"] = json!(g.entries);
        with_notice(Ok(answer), g.missing_print.then(|| toc::NO_PRINT_NUMBERS.to_string()))
    }

    fn translate_document(&mut self) -> Result<Value, String> {
        if self.doc.shown.text.is_empty() {
            return Err("The file that you are trying to translate is empty.".into());
        }
        let tables = self.tables_for(None)?;
        let pair = if self.doc.braille { &tables[2..] } else { &tables[..2] };
        let (out, caret) = self.translated(pair, &self.doc.shown, Some(self.doc.caret), &self.doc, !self.doc.braille)?;
        let to_braille = !self.doc.braille;
        self.remember();
        self.doc.braille = to_braille;
        self.doc.shown = out;
        self.doc.caret = caret;
        self.doc.anchor = caret;
        self.doc.path = None;
        let stem = self.doc.name.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or_else(|| self.doc.name.clone());
        self.doc.name = if stem.is_empty() { String::new() } else { format!("{stem}.{}", if to_braille { "brf" } else { "txt" }) };
        if to_braille {
            // The page of the document's embosser layout, which goes with it into braille.
            let page = self.doc.file.as_ref().and_then(|f| f.layout.as_ref()).map(|l| (u32::from(l.cells), u32::from(l.lines)));
            (self.doc.cells, self.doc.lines) = page.unwrap_or((40, 25));
        }
        self.inspect()
    }

    fn undo_redo(&mut self, redo: bool, steps: usize) -> Result<Value, String> {
        for _ in 0..steps.max(1) {
            let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
            let Some(snap) = from.pop() else { break };
            let now = Snapshot { shown: self.doc.shown.clone(), caret: self.doc.caret, anchor: self.doc.anchor, braille: self.doc.braille, cells: self.doc.cells, lines: self.doc.lines, name: self.doc.name.clone(), path: self.doc.path.clone() };
            to.push(now);
            self.restore(snap);
        }
        self.inspect()
    }

    fn commands(&self) -> Value {
        Value::Array(
            COMMANDS
                .iter()
                .map(|c| {
                    let headless = matches!(c.id, 1101 | 1102 | 1105 | 1106 | 1109 | 1201 | 1202 | 1206 | 1207 | 1213 | 1413 | 1701..=2404);
                    json!({"id": c.id, "label": c.label, "menu": c.menu, "shortcut": c.shortcut, "headless": headless})
                })
                .collect(),
        )
    }

    fn answer(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let q = params.get("query").and_then(Value::as_str).map(|q| q.to_lowercase());
        let matches = |s: &str| q.as_ref().is_none_or(|q| s.to_lowercase().contains(q.as_str()));
        match method {
            "ping" => Ok(json!("pong")),
            "engine.commands" => Ok(self.commands()),
            "engine.execute" => self.execute(&params),
            "document.new" => {
                let braille = params.get("braille").and_then(Value::as_bool).unwrap_or(false);
                let template = params.get("template").and_then(Value::as_str).map(str::to_string);
                self.new_document(braille, template.as_deref())?;
                self.inspect()
            }
            "document.open" => self.open_file(&params),
            "document.insert_file" => self.insert_file(&params),
            "document.save" => self.save(&params),
            "document.export" => self.export(&params),
            "document.text" => Ok(json!({"text": self.doc.shown.text, "kind": if self.doc.braille { "braille" } else { "print" }})),
            "document.inspect" => self.inspect(),
            "text.insert" => {
                let text = params.get("text").and_then(Value::as_str).ok_or("missing `text`")?;
                if let Some(at) = params.get("at").and_then(Value::as_u64) {
                    let at = (at as usize).min(self.doc.shown.text.chars().count());
                    self.doc.caret = at;
                    self.doc.anchor = at;
                }
                // Chinese characters are written out, and characters no saved document has a code for, as when they
                // are typed or pasted.
                let put = Shown::marked(&if self.doc.braille { bc_core::internal::held_text(&ascii_braille(text)) } else { self.written(text) });
                self.insert_shown(&put);
                self.inspect()
            }
            "select" => self.select(&params),
            "translate" => {
                let language = params.get("language").and_then(Value::as_str);
                match params.get("text").and_then(Value::as_str) {
                    Some(text) => {
                        let out = self.forward(&Shown::marked(text), language)?;
                        Ok(json!({"braille": out.text, "unicode": unicode_braille(&out.text)}))
                    }
                    None => {
                        if self.doc.braille {
                            return Err("the open document is braille already; give `text`, or use back_translate".into());
                        }
                        let v = self.translate_document()?;
                        Ok(json!({"document": v, "braille": self.doc.shown.text, "unicode": unicode_braille(&self.doc.shown.text)}))
                    }
                }
            }
            "back_translate" => {
                let language = params.get("language").and_then(Value::as_str);
                match params.get("text").and_then(Value::as_str) {
                    Some(text) => {
                        let out = self.backward(&Shown::marked(&ascii_braille(text)), language)?;
                        Ok(json!({"print": out.text}))
                    }
                    None => {
                        if !self.doc.braille {
                            return Err("the open document is print; give `text`, or use translate".into());
                        }
                        let v = self.translate_document()?;
                        Ok(json!({"document": v, "print": self.doc.shown.text}))
                    }
                }
            }
            "document.format" => {
                let cells = params.get("cells").and_then(Value::as_u64).map(|c| c as u32);
                let lines = params.get("lines").and_then(Value::as_u64).map(|l| l as u32);
                let pages = self.pages(cells, lines);
                let first = params.get("first_page").and_then(Value::as_u64).unwrap_or(1).max(1) as usize - 1;
                let count = params.get("pages").and_then(Value::as_u64).unwrap_or(5) as usize;
                let shown: Vec<Value> = pages.iter().enumerate().skip(first).take(count).map(|(k, p)| json!({"page": k + 1, "lines": p.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>()})).collect();
                Ok(json!({"pages": pages.len(), "cells": cells.unwrap_or(self.doc.cells), "lines": lines.unwrap_or(self.doc.lines), "shown": shown}))
            }
            "emboss.bytes" => {
                if !self.doc.braille {
                    return Err("an emboss job is made from a braille document: translate first".into());
                }
                let cells = params.get("cells").and_then(Value::as_u64).map_or(self.doc.cells, |c| c as u32);
                let lines = params.get("lines").and_then(Value::as_u64).map_or(self.doc.lines, |l| l as u32);
                let copies = params.get("copies").and_then(Value::as_u64).unwrap_or(1).max(1) as u32;
                let catalog = match params.get("embosser").and_then(Value::as_str).filter(|e| !e.is_empty()) {
                    Some(_) => Some(bc_core::embossers::Catalog::read(&self.dirs.embossers.join("embossers.txt"), None)?),
                    None => None,
                };
                let mut layout = self.layout(Some(cells), Some(lines));
                let embosser = params.get("embosser").and_then(Value::as_str).unwrap_or_default();
                if let Some((catalog, model)) = catalog.as_ref().and_then(|c| Some((c, bc_core::emboss_setup::find_model(c, embosser)?))) {
                    let both = params.get("interpoint").and_then(Value::as_bool).unwrap_or(false);
                    (layout.separate_graphics, layout.index_graphics, layout.interpoint_graphics) =
                        bc_core::emboss_setup::Setup::for_model(catalog, embosser, false).picture_layout(model, both);
                }
                let pages = format::format(&self.doc.shown, &layout, Some(&self.doc.styles));
                let sides: Vec<Option<Vec<String>>> = pages.iter().map(|p| Some(bc_core::picture::side_lines(p, |t| t.to_string()))).collect();
                let port = params.get("port").and_then(Value::as_str).filter(|p| !p.is_empty());
                let bytes = emboss_job(catalog.as_ref(), &params, &self.doc.name, &sides, cells, lines, copies)?;
                let mut result = json!({"bytes": bytes.len(), "pages": pages.len(), "base64": crate::base64(&bytes)});
                if let Some(port) = port {
                    if let Some((host, port)) = bc_core::emboss_net::parse_url(port) {
                        self.roots.check_network()?;
                        bc_core::emboss_out::send(&bc_core::emboss_out::Target::Network { host, port }, "BrailleCraft", &bytes).map_err(|e| e.message())?;
                    } else {
                        let path = Path::new(port);
                        self.roots.check_write(path)?;
                        std::fs::write(path, &bytes).map_err(|e| format!("{port}: {e}"))?;
                    }
                    result["sent_to"] = json!(port);
                }
                Ok(result)
            }
            "tables.list" => Ok(Value::Array(self.list.entries.iter().filter(|e| matches(&e.name)).map(|e| json!({"language": e.name, "tables": e.tables})).collect())),
            "templates.list" => Ok(Value::Array(self.templates.names_sorted().into_iter().filter(|n| matches(n)).map(Value::String).collect())),
            "embossers.list" => {
                let catalog = bc_core::embossers::Catalog::read(&self.dirs.embossers.join("embossers.txt"), None)?;
                Ok(Value::Array(catalog.names().into_iter().filter(|n| matches(n)).map(Value::String).collect()))
            }
            "undo" => self.undo_redo(false, params.get("steps").and_then(Value::as_u64).unwrap_or(1) as usize),
            "redo" => self.undo_redo(true, params.get("steps").and_then(Value::as_u64).unwrap_or(1) as usize),
            m if m.starts_with("ui.") => Err(format!("`{m}` {NEEDS_APP}")),
            other => Err(format!("unknown method `{other}`")),
        }
    }
}

/// The bytes of the emboss tool's job: the Generic driver's, or with `embosser` (a model in `catalog`) that model's
/// driver's; an Interpoint 55 renders its own dots and goes in one piece, as desktop and web do (spec B30), as XML
/// text when `port` names an .x55, .xml or .txt file. `form`, `interpoint` and `banner` (a page with the document's
/// `name` before the first copy) choose the layout.
pub fn emboss_job(catalog: Option<&bc_core::embossers::Catalog>, params: &Value, name: &str, sides: &[Option<Vec<String>>], cells: u32, lines: u32, copies: u32) -> Result<Vec<u8>, String> {
    use bc_core::{emboss_p55 as p55, emboss_setup as es};
    let flag = |k: &str| params.get(k).and_then(Value::as_bool).unwrap_or(false);
    let banner = flag("banner").then(|| {
        // shortcut: the time of UTC; File, Emboss has the time of the place.
        let (year, month, day, hour, minute, _) = bc_core::ebraille::utc_now();
        bc_core::emboss_banner::side(name, &bc_core::emboss_banner::date(year as i32, month, day, hour, minute), copies, cells, lines)
    });
    let label = params.get("embosser").and_then(Value::as_str).filter(|e| !e.is_empty());
    let Some(label) = label else {
        return Ok(bc_core::emboss::job(&bc_core::emboss::Options { cells, lines, banner, ..bc_core::emboss::Options::default() }, sides, copies));
    };
    let catalog = catalog.ok_or("The embosser models were not found.")?;
    let model = es::find_model(catalog, label).ok_or_else(|| format!("embosser `{label}` not found (see list_embossers)"))?;
    let setup = es::Setup::for_model(catalog, label, false);
    let form = params.get("form").and_then(Value::as_str).map_or_else(|| setup.form.clone(), str::to_string);
    let layout = es::Layout { form, interpoint: flag("interpoint"), banner: flag("banner"), ..es::Layout::default() };
    let mut options = es::job_options(&setup, model, &layout, cells, lines, copies, None);
    options.banner = banner;
    Ok(match p55::elekul_form(catalog, &setup, &layout) {
        Some((_, form)) => {
            // shortcut: the month of UTC for Auto Rotate; a day off at most at a month's turn.
            let month0 = bc_core::ebraille::utc_now().1.saturating_sub(1);
            let port = params.get("port").and_then(Value::as_str).filter(|p| !p.is_empty());
            p55::job(&setup, form, &options, sides, copies, port, month0).joined()
        }
        None => bc_core::emboss::job(&options, sides, copies),
    })
}

/// A document's style list as the engine looks it up.
fn style_table(styles: &[(String, String, String)]) -> StyleTable {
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
    StyleTable::new(styles.iter().map(|(n, b, e)| (n.clone(), bytes(b), bytes(e))).collect())
}

impl Doc {
    /// The codes in force from the start of the document, in running text: the beginning codes of its style named
    /// "initial" (case ignored), as its template gives them (spec 05 section A10); empty when it has none.
    fn initial_codes(&self) -> String {
        self.style_list.iter().find(|s| s.0.eq_ignore_ascii_case("initial")).map(|s| s.1.clone()).unwrap_or_default()
    }

    fn empty(braille: bool) -> Doc {
        Doc {
            braille,
            path: None,
            name: String::new(),
            shown: Shown::default(),
            tables: Default::default(),
            template: String::new(),
            styles: StyleTable::default(),
            music: Vec::new(),
            file: None,
            style_list: Vec::new(),
            numbering: [0; 5],
            hyphenation: 2,
            cells: if braille { 40 } else { 80 },
            lines: if braille { 25 } else { 50 },
            print_page: GLOBAL_PRINT_PAGE,
            print_page_own: false,
            caret: 0,
            anchor: 0,
            dirty: false,
        }
    }

    /// The template's tables, styles, page numbering and hyphenation.
    fn apply_template(&mut self, text: &str) {
        if let Some(t) = templates::tables(text) {
            self.tables = t;
        }
        self.styles = templates::styles(text);
        self.style_list = self
            .styles
            .entries()
            .map(|(n, b, e)| (n.to_string(), b, e))
            .collect();
        self.numbering = templates::page_numbers(text);
        self.hyphenation = templates::hyphenation(text);
    }
}

impl Backend for Headless {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let params = if params.is_null() { json!({}) } else { params };
        self.answer(method, params)
    }
    fn has_ui(&self) -> bool {
        false
    }
    fn describe(&self) -> String {
        "headless session (no window)".into()
    }
}
