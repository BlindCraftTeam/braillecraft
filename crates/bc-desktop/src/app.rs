//! Program state: the main window, its documents, global settings, and the parts every command shares (status
//! line, translated line, view settings, menu check marks).
//!
//! The state lives in one thread-local cell. Commands never hold it while a dialog is open: a modal dialog runs the
//! event loop, and events that arrive meanwhile (text changes, focus) must be able to reach the state.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::PathBuf;

use bc_core::doctext::Shown;
use bc_core::undo::Kind;
use wxdragon::prelude::*;

use crate::dlg::Memory;
use crate::encodings;
use crate::menu::Menus;
use crate::speech::ReaderSettings;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DocKind {
    Print,
    Braille,
}

impl DocKind {
    /// What the window calls the document, `saved` once in the program's own format.
    pub fn name(self, saved: bool) -> &'static str {
        match (self, saved) {
            (DocKind::Print, true) => bc_core::mark!("Print Document"),
            (DocKind::Braille, true) => bc_core::mark!("Braille Document"),
            (DocKind::Print, false) => bc_core::mark!("New Print Document"),
            (DocKind::Braille, false) => bc_core::mark!("New Braille Document"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewFont {
    Print,
    Braille,
    SimBraille,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hyphen {
    None,
    Dashes,
    DashesHyphens,
    French,
    French113,
}

impl Hyphen {
    const ALL: [Hyphen; 5] = [Hyphen::None, Hyphen::Dashes, Hyphen::DashesHyphens, Hyphen::French, Hyphen::French113];

    /// The table a document file or a template names by its number (0 to 4); any other number is Dashes and Hyphens.
    pub fn from_code(code: u16) -> Hyphen {
        Self::ALL.get(usize::from(code)).copied().unwrap_or(Hyphen::DashesHyphens)
    }

    /// Its number in a document file.
    pub fn code(self) -> u16 {
        self as u16
    }
}

#[derive(Clone, Debug, Hash, PartialEq)]
pub struct Style {
    pub name: String,
    pub nested: bool,
    /// The codes that begin and end the style, in running text (codes marked 0x1C ... 0x1F, as the document file
    /// stores them; a bracket is text).
    pub begin: String,
    pub end: String,
}

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub font: ViewFont,
    pub full_page: bool,
    pub codes: bool,
    pub translated: bool,
    pub six_key: bool,
}

pub struct Doc {
    pub key: u64,
    /// The document's page: in the tab bar across the main window (Windows, Linux), or the only child of the
    /// document's own window (macOS; tabs.rs). It holds the editing area, the translated line and the status line.
    pub page: Panel,
    /// The document's own window on macOS, one of the window tabs (tabs.rs); None elsewhere.
    pub window: Option<Frame>,
    /// The edited mark last given to the document's window (macOS), so it is set again only when `dirty` changes.
    pub edited_shown: bool,
    /// The editing area: the program-drawn editing window (editor_view), showing `ed`.
    pub area: crate::editor_view::Area,
    /// The document's status line, the window after the editing area (where screen
    /// reader scripts find it): current style, Page, Line, Column, the character at the caret, Keys.
    pub status: StaticText,
    pub line: TextCtrl,
    pub name: String,
    pub kind: DocKind,
    pub untitled: bool,
    pub saved: bool,
    /// Read from or saved to a document file in the current format: File, Save writes it there again without asking
    /// (bc_core::dxfile::saves_in_place, spec A15.10). An imported document and an older-format Save As do not set it.
    pub document_file: bool,
    pub dirty: bool,
    /// The document's autosave numbers (autosave.rs): the file the last pass wrote it in and the one before, -1 for
    /// none.
    pub autosave: [i32; 2],
    /// Never autosaved: a document another program made through the control channel (document.new, document.open)
    /// asking for {"autosave": false}, as the original's other-program requests set doc+0xab8 (spec B3).
    pub never_autosave: bool,
    pub path: Option<PathBuf>,
    /// The document's tables by code: print-to-braille rules and scan table, braille-to-print rules and scan table.
    pub tables: [String; 4],
    /// The template the document was made with (its name as File, New lists it); its styles were copied into the
    /// document's own style list.
    pub template: String,
    /// The page the document is laid out on: a braille document's embosser page, a print document's Printer Setup
    /// page (characters and lines).
    pub cells: u32,
    pub lines: u32,
    /// The embosser page (cells, lines) of a print document's embosser setup, kept apart from its print page
    /// (spec 05 section A10); a braille document uses `cells` and `lines`.
    pub emb_page: (u32, u32),
    /// A braille document's own Printer Setup page (lines per page, characters per line; settings +129 and +131):
    /// Document, Printer Setup shows and keeps it and the document file keeps it; the braille layout does not use it
    /// (spec A16.2). A print document's is its `lines` and `cells`.
    pub print_page: (u32, u32),
    /// The document was given a Printer Setup page of its own (by its file or by Document, Printer Setup). One that
    /// was not follows Global, Printer Setup, and its file keeps none (0, 0), as the reference's does.
    pub print_page_own: bool,
    /// Page numbering, in the order the document file keeps it: braille page numbers on even pages and on odd pages,
    /// print page numbers on even pages and on odd pages (0 none, 1 upper left, 2 upper right, 3 lower left, 4 lower
    /// right), then the first page whose number is shown.
    pub page_numbers: [u32; 5],
    /// The document laid out into pages, with what it was laid out from (a hash of the text, page size, numbering
    /// and styles); laid out again when any of them changes.
    pub pages: Option<(u64, std::rc::Rc<Vec<bc_core::format::Page>>)>,
    /// The document and its caret (bc_core::editor): its text with the ranges that are codes (a code comes only
    /// from a program command: a menu, a style, the code list, a file; brackets typed
    /// are text), laid out as the formatted view or the coded view shows it.
    pub ed: bc_core::editor::Editor,
    /// What the editor was laid out by (page size, numbering, styles); laid out again when it changes.
    pub ed_layout: u64,
    /// The steps of Edit, Undo and Edit, Redo.
    pub history: bc_core::undo::History<Vec<Style>>,
    /// What the editing window was last given; the document changed from outside an edit (`area_stale`).
    pub area_rows: crate::editor_view::ShownRows,
    pub area_stale: bool,
    pub view: View,
    pub hyphen: Hyphen,
    pub styles: Vec<Style>,
    /// What the document file it was read from holds that BrailleCraft writes back as read: the 224-byte settings
    /// block (empty for a new document), and the style names in the file's order with the index the file gives each.
    pub file_settings: Vec<u8>,
    pub file_styles: Vec<(String, u16)>,
    /// Edit, Highlight: while on, caret moves extend the selection from where it was turned on.
    pub highlight_anchor: Option<usize>,
    /// The line and column Page Up and Page Down go on with, kept while the caret stands where the last one put it.
    pub page_place: Option<(usize, usize, usize)>,
    /// Edit, Find and Edit, Replace as last used in this window, with the search state kept there
    /// (spec 32 0.2): the find spec, and the replace spec with its replacement text.
    pub find: bc_core::find::Search,
    pub replace: bc_core::find::Search,
    pub replace_with: String,
    pub last_line_key: String,
    /// Where the translation stood at the start of the last translated line (bc_core::translated_line).
    pub line_memory: bc_core::translated_line::Memory,
    /// Six-key entry (bc_core::sixkey): the keys held down (by their US places), to tell a repeat from a press, and
    /// the chord being held.
    pub six_down: HashSet<char>,
    pub chord: bc_core::sixkey::Chord,
    /// The style chosen last in Apply Style for this document (not saved); Apply Style opens on it.
    pub last_applied: String,
    /// Document, Printer Setup: the document's own printer, paper and margins; None prints with the global ones.
    pub printer: Option<crate::print::PrinterSetup>,
    /// Document, Embosser Setup: the name of the document's embosser setup (empty: no target embosser) and its
    /// embosser page layout (form, top and binding margins, interpoint, banner page, interline print).
    pub embosser: String,
    pub layout: crate::embosser::Layout,
    /// The optional sections of the document file it was read from that BrailleCraft does not use itself, written
    /// back as they were (their descriptor's place, kind and bytes).
    pub file_sections: Vec<(usize, u16, Vec<u8>)>,
    /// Document, eBraille Metadata: the package metadata of an eBraille or EPUB 3 save, kept in the document file's
    /// version 2 section as ebraille/package.opf (bc_core::dxfile::DxDocument::ebraille).
    pub ebraille: bc_core::ebraille::Metadata,
    /// Made by File, Translate in this session (not kept in the file): translating it asks first.
    pub translated: bool,
}

impl Doc {
    /// The codes in force from the start of the document, in brackets: the beginning codes of its style named
    /// "initial" (case ignored), as a template gives them and Document, Learning Tables changes them (spec 05
    /// section A10); empty when the document has no such style.
    pub fn initial_codes(&self) -> String {
        initial_codes_of(&self.styles)
    }

    /// Puts `codes` (in brackets) as the beginning codes of the document's "initial" style, adding the style at the
    /// end of the list when the document has none.
    pub fn set_initial_codes(&mut self, codes: &str) {
        let begin = crate::translation::codes_from_dialog(codes);
        match self.styles.iter_mut().find(|s| s.name.eq_ignore_ascii_case("initial")) {
            Some(s) => s.begin = begin,
            None => self.styles.push(Style { name: "initial".to_string(), nested: true, begin, end: String::new() }),
        }
    }

    /// The document: its text and which runs are codes.
    pub fn shown(&self) -> Shown {
        self.ed.doc.clone()
    }

    /// Puts `shown` in the document, codes and all (a template's text, cells in another encoding), which is not an
    /// edit: the caret stays at its place where it can, and the editing window is given the new rows
    /// (App::show_area).
    pub fn set_shown(&mut self, shown: &Shown) {
        let caret = self.ed.caret;
        self.ed.set_doc(shown.clone(), caret);
        self.area_stale = true;
    }

    /// The caret's place in the document.
    pub fn caret(&self) -> usize {
        self.ed.caret
    }

    /// The selection's start and end in the document.
    pub fn selection(&self) -> (usize, usize) {
        self.ed.selection()
    }

    /// Selects document places `from` to `to` (the caret at `to`; no selection when they are equal); the editing
    /// window shows it at the next App::show_area.
    pub fn select_doc(&mut self, from: usize, to: usize) {
        self.ed.select(from, to);
        self.area_stale = true;
    }

    /// The window name: "Untitled Print Document 1"; "name -- New Braille Document" for a translated or opened
    /// document not yet saved in the program's own format; "name -- Braille Document" once saved.
    pub fn full_name(&self) -> String {
        if self.untitled {
            self.name.clone()
        } else {
            format!("{} -- {}", self.name, bc_core::ui_text::tr(self.kind.name(self.saved)))
        }
    }
}

#[derive(Clone, Debug)]
pub struct DefaultViews {
    pub translated_font: ViewFont,
    pub print_full_page: bool,
    pub print_codes: bool,
    pub print_translated: bool,
    pub braille_font: ViewFont,
    pub braille_full_page: bool,
    pub braille_codes: bool,
    pub braille_translated: bool,
    pub six_key: bool,
}

#[derive(Clone, Debug)]
pub struct Shortcuts {
    pub grade0: String,
    pub flush_right_leader: String,
    pub cbc: String,
    pub new_line: String,
    pub new_page: String,
    pub new_ref_page: String,
    /// Page Up and Page Down, and with Control: 0 a screen, 1 a page, 2 to the top of a page.
    pub page_nav: usize,
    pub control_page_nav: usize,
}

impl Shortcuts {
    /// The settings section the shortcuts are kept in.
    pub const SECTION: &'static str = "Shortcuts";
    /// The kept words for the page-navigation choices, in the dialog's order.
    pub const PAGE_NAV: [&'static str; 3] = ["screen", "page", "pageTop"];

    pub fn page_nav_number(word: &str) -> Option<usize> {
        Self::PAGE_NAV.iter().position(|w| w.eq_ignore_ascii_case(word))
    }
}

#[derive(Clone, Debug)]
pub struct Fonts {
    pub print_face: String,
    pub print_size: i32,
    pub braille_size: i32,
    pub status_face: String,
    pub status_size: i32,
    /// Global, Fonts, for printed output: "Auto-determine point size", and the point sizes of the print font and of
    /// the braille and simulated braille fonts when it is off (spec 24, 2c).
    pub print_auto: bool,
    pub print_output_size: i32,
    pub braille_output_size: i32,
}

pub struct Settings {
    pub encoding: String,
    pub six_key_set: String,
    pub default_views: DefaultViews,
    pub shortcuts: Shortcuts,
    pub fonts: Fonts,
    pub reader: ReaderSettings,
    /// Global, View Preferences: "Use verbose labels for non-ANSI characters in coded view"; the status line then
    /// shows the character at the caret with its Unicode value, "c {U+XXXX}".
    pub verbose_labels: bool,
    /// Global, View Preferences: the margin bell position (cells before the end of the line; 0 off), line numbers in
    /// formatted braille documents, when the Cursor Locator is shown, and which codes the formatted view's translated
    /// line shows (spec 24 2d.2).
    pub view_prefs: ViewPrefs,
    /// Global, Printer Setup: the printer, paper and margins documents print with when they have none of their own.
    pub printer: crate::print::PrinterSetup,
    /// Global, Internationalization: "Prefer Unicode Braille Patterns for Braille Display" (braille shown in a
    /// braille font is written as Unicode braille patterns) and "Report Braille to Screen Readers as Unicode Braille
    /// Patterns" (a braille document's text given to UI Automation clients), kept as PreferBraillePatterns and
    /// AccessUseBraillePatterns.
    pub prefer_patterns: bool,
    pub access_patterns: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            encoding: encodings::DEFAULT.to_string(),
            six_key_set: "fdsjkl".to_string(),
            default_views: DefaultViews {
                // The defaults (spec 18): translated line in the SimBraille font, braille
                // documents with the translated line and six-key entry on, status line Segoe UI 12. Braille
                // documents open in the braille font (owner direction, queue line T4).
                translated_font: ViewFont::SimBraille,
                print_full_page: false,
                print_codes: false,
                print_translated: false,
                braille_font: ViewFont::Braille,
                braille_full_page: false,
                braille_codes: false,
                braille_translated: true,
                six_key: true,
            },
            shortcuts: Shortcuts {
                grade0: "[cz]".into(),
                flush_right_leader: "[fr;p~\".]".into(),
                cbc: "[cb]".into(),
                new_line: "[<]".into(),
                new_page: "[pg]".into(),
                new_ref_page: "[lea]".into(),
                page_nav: 0,
                control_page_nav: 1,
            },
            fonts: Fonts {
                print_face: "Courier New".into(),
                print_size: 12,
                braille_size: 18,
                status_face: "Segoe UI".into(),
                status_size: 12,
                print_auto: true,
                print_output_size: 12,
                braille_output_size: 18,
            },
            reader: ReaderSettings::default(),
            verbose_labels: false,
            view_prefs: ViewPrefs::default(),
            printer: crate::print::PrinterSetup::default(),
            prefer_patterns: false,
            access_patterns: true,
        }
    }
}

/// Which codes the formatted view's translated line shows (Display, TranslatedLineCodes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineCodes {
    HideAll,
    HideIdle,
    ShowAll,
}

impl LineCodes {
    /// The words the setting is kept as, in the order the dialog lists them.
    pub const WORDS: [&'static str; 3] = ["hide", "noidle", "show"];
    pub const ALL: [LineCodes; 3] = [LineCodes::HideAll, LineCodes::HideIdle, LineCodes::ShowAll];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(1)
    }
}

/// Global, View Preferences, with its defaults (spec 24 2d.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewPrefs {
    pub bell_position: i64,
    pub line_numbers: bool,
    pub locator_on_open: bool,
    pub locator_on_view_switch: bool,
    pub locator_on_shift: bool,
    pub line_codes: LineCodes,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        ViewPrefs {
            bell_position: 0,
            line_numbers: false,
            locator_on_open: true,
            locator_on_view_switch: true,
            locator_on_shift: true,
            line_codes: LineCodes::HideIdle,
        }
    }
}

pub struct App {
    /// The main window (Windows, Linux); on macOS the program's own frame, never shown, which holds the menu bar and
    /// the timers while the documents are window tabs.
    pub frame: Frame,
    /// The tab bar across the top of the window: one tab per document, in the order of `docs`. None on macOS
    /// (tabs::Tabs::none), where each document has its own window.
    pub tabs: crate::tabs::Tabs,
    /// macOS: where the last document window closed in this run was (position and size), for the next window opened
    /// alone; and whether the tab bar has been shown for the first document.
    pub last_frame: Option<(Point, Size)>,
    pub tab_bar_shown: bool,
    pub menus: Menus,
    pub docs: Vec<Doc>,
    pub active: Option<usize>,
    pub next_key: u64,
    pub untitled: [u32; 2],
    pub settings: Settings,
    pub memory: Memory,
    pub busy: bool,
    /// What Cut or Copy last took: the text the clipboard got, and the same with its codes, which Paste puts in.
    pub copied: Option<(String, Shown)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// The initial codes of a document with `styles`, in brackets (see `Document::initial_codes`).
pub fn initial_codes_of(styles: &[Style]) -> String {
    styles.iter().find(|s| s.name.eq_ignore_ascii_case("initial")).map(|s| crate::translation::codes_for_dialog(&s.begin)).unwrap_or_default()
}

pub fn set(app: App) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

/// Runs `f` with the state. Panics if the state is already in use: commands call it only between dialogs.
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|a| f(a.borrow_mut().as_mut().expect("program state")))
}

/// Runs `f` with the state when it is free and answers what it gave, or None while the state is in use (a window
/// asking for a document's rows while the program is giving it those rows).
pub fn try_with_value<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| {
        let mut guard = a.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

/// Runs `f` with the state when it is free; for event handlers, which may fire while a command is running.
pub fn try_with(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Ok(mut guard) = a.try_borrow_mut() {
            if let Some(app) = guard.as_mut() {
                f(app);
            }
        }
    });
}

/// The window dialogs belong to: the main window; on macOS the active document's window (the program's own frame
/// while no document is open).
pub fn frame() -> Frame {
    with(|a| a.dialog_parent())
}

/// The program's own frame (the main window; on macOS the frame that holds the menu bar), for what must outlive any
/// document window: the control channel's timers.
pub fn host() -> Frame {
    with(|a| a.frame)
}

/// The status line's parts are shared with the web build (bc_core::status).
pub use bc_core::status::{char_field, StatusLine};
#[cfg(test)]
pub use bc_core::status::open_styles;

// ------------------------------------------------------------------ fonts

pub fn font(face: &str, size: i32) -> Option<Font> {
    Font::builder().with_face_name(face).with_point_size(size).with_family(FontFamily::Modern).build()
}

/// The width of a character and the height of a row of `face` at `size` points, on the screen; None when the font
/// cannot be made. INFERENCE: the character measured is "x"; the measured string is not known.
pub fn font_metrics(face: &str, size: i32) -> Option<(i32, i32)> {
    let f = font(face, size)?;
    let dc = ScreenDC::new();
    dc.set_font(&f);
    let (w, _) = dc.get_text_extent("a");
    Some((w.max(1), dc.get_char_height().max(1)))
}

/// Whether a font named "RNIB Moon" is installed (a braille view font becomes it for a Moon table; spec A16.1),
/// looked up once.
pub fn moon_installed() -> bool {
    thread_local! {
        static MOON: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
    }
    let find = || crate::print::font_names().iter().any(|n| n == bc_core::print_geometry::MOON_FACE);
    MOON.with(|m| *m.get_or_init(find))
}

/// The font with the attribute bits of a text run: 1 bold, 2 italic, 4 underline.
pub fn styled_font(face: &str, size: i32, attr: u8) -> Option<Font> {
    Font::builder()
        .with_face_name(face)
        .with_point_size(size)
        .with_family(FontFamily::Modern)
        .with_weight(if attr & 1 != 0 { FontWeight::Bold } else { FontWeight::Normal })
        .with_style(if attr & 2 != 0 { FontStyle::Italic } else { FontStyle::Normal })
        .with_underline(attr & 4 != 0)
        .build()
}

impl App {
    pub fn doc(&self) -> Option<&Doc> {
        self.active.and_then(|i| self.docs.get(i))
    }

    pub fn doc_mut(&mut self) -> Option<&mut Doc> {
        self.active.and_then(move |i| self.docs.get_mut(i))
    }

    pub fn index_of(&self, key: u64) -> Option<usize> {
        self.docs.iter().position(|d| d.key == key)
    }

    pub fn encoding(&self) -> &'static encodings::Encoding {
        encodings::find(&self.settings.encoding)
    }

    pub fn face(&self, font: ViewFont) -> (String, i32) {
        match font {
            ViewFont::Print => (self.settings.fonts.print_face.clone(), self.settings.fonts.print_size),
            ViewFont::Braille => (self.encoding().font_family("Braille"), self.settings.fonts.braille_size),
            ViewFont::SimBraille => (self.encoding().font_family("SimBraille"), self.settings.fonts.braille_size),
        }
    }

    /// The face and size document `i` shows `font` in: as `face`, except that a braille view font is the Moon font
    /// when the document's print-to-braille table is a Moon table and the font is installed (spec A16.1).
    pub fn doc_face(&self, i: usize, font: ViewFont) -> (String, i32) {
        let (face, size) = self.face(font);
        let moon =
            font != ViewFont::Print && bc_core::print_geometry::uses_moon(&self.docs[i].tables[0], moon_installed());
        if moon {
            (bc_core::print_geometry::MOON_FACE.to_string(), size)
        } else {
            (face, size)
        }
    }

    /// The title bar: "BrailleCraft - [name -- New Print Document]"; the active document's tab carries the same
    /// name. On macOS the tab is the document window's title, so the window is titled with the name alone.
    pub fn set_title(&self) {
        if crate::tabs::WINDOW_TABS {
            if let Some(d) = self.doc() {
                if let Some(w) = d.window {
                    w.set_label(&d.full_name());
                }
            }
            return;
        }
        match self.doc().map(|d| d.full_name()) {
            Some(n) => self.frame.set_label(&format!("BrailleCraft - [{n}]")),
            None => self.frame.set_label("BrailleCraft"),
        }
    }

    /// The window dialogs belong to (app::frame).
    pub fn dialog_parent(&self) -> Frame {
        self.doc().and_then(|d| d.window).unwrap_or(self.frame)
    }

    /// The window document `i` is shown in: its own window on macOS, the main window elsewhere.
    pub fn window_of(&self, i: usize) -> Frame {
        self.docs.get(i).and_then(|d| d.window).unwrap_or(self.frame)
    }

    /// macOS: the edited mark of every document window as its document's `dirty`.
    pub fn sync_edited(&mut self) {
        for d in &mut self.docs {
            if let Some(w) = d.window {
                if d.edited_shown != d.dirty {
                    crate::tabs::set_edited(&w, d.dirty);
                    d.edited_shown = d.dirty;
                }
            }
        }
    }

    /// macOS: the document list put in the order of the window tabs (tabs::reconcile), each tab group read once;
    /// the active document stays the active one. True when the order changed (the menus are then refreshed).
    pub fn reconcile_tabs(&mut self) -> bool {
        if !crate::tabs::WINDOW_TABS || self.docs.len() < 2 {
            return false;
        }
        let key_of = |a: &App, p: *mut wxdragon_sys::wxd_Window_t| {
            a.docs.iter().find(|d| d.window.is_some_and(|w| w.handle_ptr() == p)).map(|d| d.key)
        };
        let mut groups: Vec<Vec<u64>> = Vec::new();
        for d in &self.docs {
            let Some(w) = d.window else { continue };
            if groups.iter().any(|g| g.contains(&d.key)) {
                continue;
            }
            let group: Vec<u64> = crate::tabs::group_order(&w).into_iter().filter_map(|p| key_of(self, p)).collect();
            if !group.is_empty() {
                groups.push(group);
            }
        }
        let keys: Vec<u64> = self.docs.iter().map(|d| d.key).collect();
        let order = crate::tabs::reconcile(&keys, &groups);
        if order == keys {
            return false;
        }
        let active = self.doc().map(|d| d.key);
        let mut docs = std::mem::take(&mut self.docs);
        for k in &order {
            if let Some(at) = docs.iter().position(|d| d.key == *k) {
                self.docs.push(docs.remove(at));
            }
        }
        // Nothing is dropped (reconcile keeps every key); kept in case.
        self.docs.append(&mut docs);
        self.active = active.and_then(|k| self.index_of(k));
        self.refresh_menus();
        true
    }

    /// The face and size document `i`'s editing area shows `view` in. With Full-Page on, the size is fitted to the
    /// window (spec 27 section 9, unknown 3): the print font only in the formatted view, the braille fonts in
    /// either view. The fit tries sizes 5 to 48 against the main window's client width and the area's client height
    /// (bc_core::fview::full_page_size).
    pub fn view_face(&self, i: usize, view: &View) -> (String, i32) {
        let (face, size) = self.doc_face(i, view.font);
        let d = &self.docs[i];
        let fitted = view.full_page && (view.font != ViewFont::Print || !view.codes);
        if !fitted {
            return (face, size);
        }
        let width = self.window_of(i).get_client_size().width;
        let height = d.area.get_client_size().height;
        let size = bc_core::fview::full_page_size(|s| font_metrics(&face, s), width, height, d.cells as i32, d.lines as i32);
        (face, size)
    }

    /// Whether document `i`'s editing area keeps at least one text row in `view`'s font, with `extra` more pixels
    /// taken from it (the translated line's height when it is being turned on): a view switch, a font change or
    /// turning the translated line on is refused when it does not (spec 27 section 9, unknown 1).
    pub fn row_fits(&self, i: usize, view: &View, extra: i32) -> bool {
        let (face, size) = self.view_face(i, view);
        let Some((_, row)) = font_metrics(&face, size) else { return true };
        bc_core::fview::one_row_fits(self.docs[i].area.get_client_size().height, row, extra)
    }

    /// Applies the active document's view settings: font, full page, translated line; then the menu marks.
    pub fn apply_view(&mut self) {
        let Some(i) = self.active else { return };
        let view = self.docs[i].view;
        let (face, size) = self.view_face(i, &view);
        let d = &self.docs[i];
        if let Some(f) = font(&face, size) {
            d.area.set_font(&f);
        }
        let (lface, lsize) = self.face(if d.kind == DocKind::Print { self.settings.default_views.translated_font } else { ViewFont::Print });
        if let Some(f) = font(&lface, lsize) {
            d.line.set_font(&f);
        }
        d.line.show(d.view.translated);
        d.page.layout();
        self.show_area(i, None);
        self.refresh_menus();
        self.docs[i].last_line_key.clear();
        self.update_status();
    }

    pub fn refresh_menus(&mut self) {
        self.sync_edited();
        let names: Vec<String> = self.docs.iter().map(|d| d.full_name()).collect();
        self.menus.set_documents(&names, self.active);
        self.menus.set_recent(&crate::recent::labels());
        self.refresh_table_menus();
        let Some(d) = self.doc() else {
            // With no document, Table, Create and Table Properties are both greyed (spec 33 unknown 6).
            self.menus.enable(1501, false);
            self.menus.enable(1503, false);
            // Spell Check and Find Misspelling work on a print document only (spec 37 7).
            self.menus.enable(1220, false);
            self.menus.enable(1221, false);
            self.menus.enable(1413, false);
            for id in [1203, 1204, 1406, 1407] {
                self.menus.enable(id, false);
            }
            self.enable_undo();
            return;
        };
        let print = d.kind == DocKind::Print;
        let v = d.view;
        let hyphen = d.hyphen;
        let highlight = d.highlight_anchor.is_some();
        let m = &self.menus;
        m.check(1209, highlight);
        m.check(1301, v.full_page);
        m.check(match v.font { ViewFont::Print => 1303, ViewFont::Braille => 1304, ViewFont::SimBraille => 1305 }, true);
        m.check(1307, v.six_key);
        m.check(1309, v.codes);
        m.check(1310, v.translated);
        // Edit, Goto and View, Full-Page are used only in the formatted view (spec 27 2d).
        m.enable(1215, !v.codes);
        m.enable(1301, !v.codes);
        m.enable(1220, print);
        m.enable(1221, print);
        // Layout, Generate Table of Contents works on a braille document only (spec 27 117).
        m.enable(1413, !print);
        self.enable_undo();
        m.check(
            2901 + i32::from(hyphen.code()),
            true,
        );
    }

    /// Document, Translation Tables: the region in force checked, then the languages of that region and those the
    /// open documents use, the active document's checked. Document, Learning Tables: the courses of the active
    /// document's language between Uncontracted and Fully Contracted; checked is the course whose step the document
    /// uses, else Uncontracted when its initial codes hold a grade 1 code, else Fully Contracted.
    pub fn refresh_table_menus(&mut self) {
        let region = crate::translation::region();
        let item = (0..5).find(|&i| bc_core::table_list::TableList::region_bit(i) == region).map_or(2706, |i| 2701 + i as i32);
        self.menus.check(item, true);
        let used: Vec<Option<(usize, Option<usize>)>> =
            self.docs.iter().map(|d| crate::translation::with_list(|l| l.entry_for(&d.tables))).collect();
        let active = self.active.and_then(|i| used.get(i).copied().flatten());
        let listed: Vec<(usize, String)> = crate::translation::with_list(|l| {
            l.listed(region, |e| used.iter().any(|u| u.map(|x| x.0) == Some(e)))
                .into_iter()
                .map(|e| (e, l.entries[e].name.clone()))
                .collect()
        });
        self.menus.set_languages(&listed, active.map(|a| a.0));
        let (courses, has_steps, step) = match active {
            Some((entry, step)) => crate::translation::with_list(|l| {
                (l.courses(entry), !l.entries[entry].steps.is_empty(), step)
            }),
            None => (Vec::new(), false, None),
        };
        let initial = self.doc().map(|d| d.initial_codes()).unwrap_or_default();
        let checked = match step.and_then(|s| courses.iter().position(|c| c.steps.contains(&s))) {
            Some(c) => crate::menu::COURSE_BASE + c as i32,
            None if initial.contains("[g1") => 2801,
            None => 2802,
        };
        let names: Vec<String> = courses.into_iter().map(|c| c.name).collect();
        self.menus.set_courses(&names, has_steps, checked);
    }

    /// The active document's status line (current style, Page, Line, Column, the character at the caret, Keys);
    /// then its translated line.
    pub fn update_status(&mut self) {
        self.sync_edited();
        let Some(i) = self.active else { return };
        // The editing window is given the document again when it was set from outside an edit, or when what the
        // document is laid out by (page size, numbering, styles) changed.
        if self.docs[i].area_stale || self.docs[i].ed_layout != self.page_layout(i).0 {
            self.show_area(i, None);
        }
        // Cut, Copy, Join Styles and Join Lines work on a selection. (Clear without one is the Delete key.)
        let (from, to) = self.docs[i].selection();
        for id in [1203, 1204, 1406, 1407] {
            self.menus.enable(id, from != to);
        }
        let shown = self.docs[i].shown();
        let pos = self.docs[i].caret() as i64;
        // In the formatted view, the caret's page, line on the page and column (spec 27 1b; spec 19 section 4); the
        // coded view shows none.
        let ed = &self.docs[i].ed;
        let location = if ed.coded {
            None
        } else {
            let (row, col) = ed.caret_place();
            match ed.row(row) {
                Some(bc_core::editor::Row::Line { page, line }) => Some((page + 1, line + 1, col + 1)),
                _ => None,
            }
        };
        // The coded view has no pages of its own; the document is laid out for a caret in a table alone.
        let coded_pages = (ed.coded && bc_core::format::table_codes_around(&shown, pos.max(0) as usize)).then(|| self.laid_out(i, &shown));
        let d = &self.docs[i];
        // Inside a table the style text gives way to the table's text (spec 35 7.5), in the coded view too.
        let pages = coded_pages.as_ref().unwrap_or(&d.ed.pages);
        let table = bc_core::format::table_at(pages, pos.max(0) as usize);
        // Table, Create is enabled outside a table and Table Properties inside one, by the same test (spec 33
        // unknown 6): a table holds the caret and the caret is at or after its first cell's start.
        self.menus.enable(1501, table.is_none());
        self.menus.enable(1503, table.is_some());
        // Layout, Picture's Align and resolution items follow the [gd~] picture at the caret (spec 39 1.6).
        let code = shown.code_at(pos.max(0) as usize);
        for (id, on, checked) in bc_core::picture::menu_state(code.as_deref(), crate::embosser::picture_caps(&d.embosser)) {
            self.menus.enable(id, on);
            self.menus.check(id, checked);
        }
        let style = table.map_or_else(|| bc_core::status::style_text(&shown, pos), |t| t.status(pos.max(0) as usize));
        let status = StatusLine {
            style,
            location,
            character: char_field(&shown, pos, self.settings.verbose_labels),
            six_key: d.view.six_key,
            highlight: d.highlight_anchor.is_some(),
            // A braille keyboard connected (crate::ftdi's reader); shown at the next refresh, as the original has no
            // redraw on connect or disconnect (spec B31.5).
            keyboard: crate::ftdi::keyboard_connected(),
        }
        .text();
        if d.status.get_label() != status {
            d.status.set_label(&status);
        }
        self.update_translated_line(&shown, pos);
    }

    /// After a character was typed in document `i`: the margin bell rings when the caret has come to the bell
    /// position, that many cells before the end of the line (spec 24 2d.2: a braille document, not in coded view, a bell
    /// position above 0, and the caret's column, counted from 0, equal to the cells per line less the bell position).
    pub fn margin_bell(&mut self, i: usize) {
        let bell = self.settings.view_prefs.bell_position;
        if bell <= 0 || self.docs[i].view.codes || self.docs[i].kind != DocKind::Braille {
            return;
        }
        let (_, col) = self.docs[i].ed.caret_place();
        if col as i64 == i64::from(self.docs[i].cells) - bell {
            crate::bell::ring();
        }
    }

    /// View, Translated Line: the line the caret is on, translated: in the formatted view the laid-out page line, in
    /// the coded view the coded row (bc_core::translated_line). A print document shows its braille in the font chosen
    /// in Global, Default Views; a braille document shows its print.
    fn update_translated_line(&mut self, shown: &Shown, pos: i64) {
        use std::hash::{Hash, Hasher};
        let Some(i) = self.active else { return };
        if !self.docs[i].view.translated {
            return;
        }
        let p = pos.max(0) as usize;
        let ed = &self.docs[i].ed;
        // The coded row's places, or the page line.
        let (row, line) = if ed.coded {
            (Some(bc_core::translated_line::coded_row_span(&ed.view, ed.len(), p)), None)
        } else {
            (None, bc_core::translated_line::page_line(&ed.pages, p).cloned())
        };
        let d = &self.docs[i];
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // The text up to the end of the line: what stands before it has a say in how it is read.
        let end = row.map(|r| r.1).or_else(|| line.as_ref().and_then(|l| l.sources.iter().flatten().max()).map(|p| p + 1)).unwrap_or(p);
        let end = shown.text.char_indices().nth(end).map_or(shown.text.len(), |(k, _)| k);
        (&shown.text.as_bytes()[..end], &shown.codes, row, line.as_ref().map(|l| &l.text)).hash(&mut h);
        let key = format!(
            "{}|{:?}|{}|{}|{}|{}|{:?}|{:x}",
            d.key,
            d.kind,
            d.tables.join("+"),
            d.template,
            self.settings.encoding,
            d.view.codes,
            self.settings.view_prefs.line_codes,
            h.finish()
        );
        if key == self.docs[i].last_line_key {
            return;
        }
        // A key cleared: the styles or the tables changed.
        if self.docs[i].last_line_key.is_empty() {
            self.docs[i].line_memory = Default::default();
        }
        let mut memory = std::mem::take(&mut self.docs[i].line_memory);
        let text = self.translate_line(i, shown, row, line.as_ref(), &mut memory);
        let d = &mut self.docs[i];
        d.line_memory = memory;
        d.line.set_value(&text);
        d.line.set_accessibility_value(&text);
        d.last_line_key = key;
    }

    /// The translated line of a coded row or a page line of document `i`: a print line in braille (in the display
    /// encoding), a braille line in print.
    fn translate_line(&self, i: usize, shown: &Shown, row: Option<(usize, usize)>, line: Option<&bc_core::format::Line>, memory: &mut bc_core::translated_line::Memory) -> String {
        let enc = self.encoding();
        let d = &self.docs[i];
        let print = d.kind == DocKind::Print;
        // A braille document with no braille-to-print table shows the text for message 0;
        // screen reader scripts read "Error message 0" on the translated line as "no back-translation".
        if !print && !crate::translation::has_table(&d.tables[2]) {
            return bc_core::tr!("Error message 0");
        }
        let styles = crate::translation::style_table(&d.styles);
        let na = crate::encodings::find(crate::encodings::DEFAULT);
        let read = |s: &Shown| if print { s.clone() } else { crate::translation::convert_braille(s, enc, na) };
        let pair = if print { &d.tables[..2] } else { &d.tables[2..] };
        let out = crate::translation::with_table(pair, print, |translator, languages| {
            let t = bc_core::translated_line::Translation { translator, styles: &styles, languages, read: &read };
            match (row, line) {
                (Some((from, to)), _) => t.coded_row(shown, from, to, memory),
                (None, Some(line)) => t.page_line(shown, line, memory),
                (None, None) => Ok(String::new()),
            }
            .map_err(|e| e.to_string())
        });
        let mut s = match out {
            Ok(running) => Shown::from_running(&running),
            Err(e) => return e,
        };
        if print {
            s = crate::translation::convert_braille(&s, na, enc);
        }
        // A hard hyphen, which the tables write for a minus sign, is shown as the hyphen it is on the page.
        s.text = s.text.replace('\u{2011}', "-");
        // A print document's braille, shown in a braille font, as Unicode braille patterns when they are preferred.
        if print && self.settings.prefer_patterns && self.settings.default_views.translated_font != ViewFont::Print {
            s = crate::translation::as_patterns(&s, enc);
        }
        // The codes the line shows (spec 24 2d.2): every code while the document shows its codes, else
        // as Global, View Preferences says: all, all but the idle code, or none.
        match if d.view.codes { LineCodes::ShowAll } else { self.settings.view_prefs.line_codes } {
            LineCodes::ShowAll => s.text,
            LineCodes::HideIdle => s.text_keeping_codes(|c| !bc_core::doctext::is_idle_code(c)),
            LineCodes::HideAll => s.text_keeping_codes(|_| false),
        }
    }

    /// Document `i` laid out into pages: its cells per line and lines per page, its styles, and for a braille
    /// document its braille page numbers. Kept until the text, its codes or any of those changes.
    pub fn laid_out(&mut self, i: usize, value: &Shown) -> std::rc::Rc<Vec<bc_core::format::Page>> {
        use std::hash::{Hash, Hasher};
        let (layout_key, layout, styles) = self.page_layout(i);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&value.text, &value.codes, layout_key).hash(&mut h);
        let key = h.finish();
        let d = &self.docs[i];
        if let Some((k, pages)) = &d.pages {
            if *k == key {
                return pages.clone();
            }
        }
        // The editor's own pages, when it shows this document laid out the same way.
        let pages = if !d.ed.coded && d.ed_layout == layout_key && d.ed.doc == *value {
            d.ed.pages.clone()
        } else {
            std::rc::Rc::new(bc_core::format::format(value, &layout, Some(&styles)))
        };
        self.docs[i].pages = Some((key, pages.clone()));
        pages
    }

    /// Document places `from` to `to` of document `i` laid out as a document of their own with its layout, as File
    /// Print and File Emboss take a selection (audit print-emboss E1): pages numbered from 1.
    pub fn laid_out_part(&self, i: usize, from: usize, to: usize) -> std::rc::Rc<Vec<bc_core::format::Page>> {
        let (_, layout, styles) = self.page_layout(i);
        let part = self.docs[i].shown().slice(from, to);
        std::rc::Rc::new(bc_core::format::format(&part, &layout, Some(&styles)))
    }

    /// What document `i` is laid out by: its cells per line and lines per page, its braille page numbers (a braille
    /// document), the first page whose number is shown, and its styles; with a key that changes when any of them does.
    pub fn page_layout(&self, i: usize) -> (u64, bc_core::format::Layout, bc_core::engine::StyleTable) {
        let d = &self.docs[i];
        layout_for(d.cells, d.lines, d.page_numbers, d.kind == DocKind::Braille, &d.styles, d.hyphen, &d.embosser, d.layout.interpoint)
    }

    /// Gives document `i`'s editing window its rows, line numbers and caret; the document is laid out again first
    /// when what it is laid out by has changed. `keep_from_top` keeps the caret row that many rows from the top.
    pub fn show_area(&mut self, i: usize, keep_from_top: Option<usize>) {
        let (key, layout, styles) = self.page_layout(i);
        // Line numbers beside the formatted lines of a braille document, when Global, View Preferences asks for
        // them (spec 24 2d.2, spec 27 3b).
        let line_numbers =
            self.docs[i].kind == DocKind::Braille && self.settings.view_prefs.line_numbers && !self.docs[i].view.codes;
        // A braille document's cells (Global, Internationalization): drawn as Unicode braille patterns when they are
        // preferred and the document is shown in a braille font; given to screen readers as patterns when Report
        // Braille to Screen Readers as Unicode Braille Patterns is on: on Windows through the UI Automation text while
        // Support UI Automation is on; on macOS and Linux through the accessibility text (owner
        // order 2026-10-17: a braille display gets the exact braille on every
        // system). A screen reader passes the patterns to a display dot for dot (research row 965).
        let braille = self.docs[i].kind == DocKind::Braille;
        let enc = self.encoding();
        let uia_or_other = if cfg!(windows) { self.settings.reader.uia } else { true };
        let forms = crate::editor_view::CellForms {
            paint: (braille && self.settings.prefer_patterns && self.docs[i].view.font != ViewFont::Print).then_some(enc),
            access: (braille && uia_or_other && self.settings.access_patterns).then_some(enc),
        };
        let d = &mut self.docs[i];
        if d.ed_layout != key {
            d.ed.layout = layout;
            d.ed.styles = Some(styles);
            d.ed.relayout();
            d.ed_layout = key;
        }
        d.area_stale = false;
        let area = d.area;
        bc_core::memory::note("show (laid out)");
        area.show(&d.ed, &mut d.area_rows, line_numbers, keep_from_top, forms);
        bc_core::memory::note("show (rows given to the window)");
    }

    /// Edits document `i` by `change` on its editor (Delete, a code put in): what it changed is kept for Edit, Undo
    /// (bc_core::undo), what it took out is kept with its codes for pasting, and the editing window shows the result.
    pub fn edit_by(&mut self, i: usize, change: impl FnOnce(&mut bc_core::editor::Editor) -> Shown) {
        self.edit_as(i, Kind::Other, change);
    }

    /// As `edit_by`, for an edit of the kind `kind`: typing goes on with the step before it.
    pub fn edit_as(&mut self, i: usize, kind: Kind, change: impl FnOnce(&mut bc_core::editor::Editor) -> Shown) {
        let d = &mut self.docs[i];
        let (caret, anchor) = (d.ed.caret, d.ed.anchor);
        change(&mut d.ed);
        let log = std::mem::take(&mut d.ed.log);
        if log.is_empty() {
            // A key that is not typing ends the typing before it, also when it changed nothing (Delete at the end).
            if kind == Kind::Other {
                d.history.close();
            }
            self.show_area(i, None);
            return;
        }
        d.history.record(kind, log, caret, anchor);
        d.dirty = true;
        d.last_line_key.clear();
        self.show_area(i, None);
        if self.active == Some(i) {
            self.enable_undo();
            self.update_status();
        }
    }

    /// A command starts (`start`) or ends: all it changes in a document is one step of Edit, Undo (spec B46 1.3).
    pub fn command_step(&mut self, start: bool) {
        for d in &mut self.docs {
            if start {
                d.history.begin(d.ed.caret, d.ed.anchor);
            } else {
                d.history.end();
            }
        }
    }

    /// Makes the text of document `i` `new`, as an edit.
    pub fn put_text(&mut self, i: usize, new: &Shown) {
        self.edit_by(i, |e| {
            e.put_doc(new);
            Shown::default()
        });
    }

    /// Changes the style list of document `i` by `change`, which Edit, Undo takes back.
    pub fn change_styles(&mut self, i: usize, change: impl FnOnce(&mut Vec<Style>)) {
        let d = &mut self.docs[i];
        let before = d.styles.clone();
        change(&mut d.styles);
        if d.styles == before {
            return;
        }
        d.history.record_styles(before, d.ed.caret, d.ed.anchor);
        d.dirty = true;
        d.last_line_key.clear();
        if self.active == Some(i) {
            self.enable_undo();
        }
    }

    /// Edit, Undo and Edit, Redo are greyed when the active document has nothing to undo or redo (spec B46 1.8).
    fn enable_undo(&self) {
        let (undo, redo) = self.doc().map_or((false, false), |d| (d.history.can_undo(), d.history.can_redo()));
        self.menus.enable(1201, undo);
        self.menus.enable(1202, redo);
    }

    /// Edits document `i`: document places `from` to `to` become `put` (a code the range cuts into goes as a whole,
    /// spec 27 5a); the caret goes after `put`.
    pub fn edit(&mut self, i: usize, from: usize, to: usize, put: &Shown) {
        let put = put.clone();
        self.edit_by(i, move |e| e.replace(from, to, &put));
    }

    /// Edit, Undo (or Redo with `redo`): the last step taken back (or the last one taken back done again), its text,
    /// styles, caret and selection. False when there is none.
    pub fn undo(&mut self, i: usize, redo: bool) -> bool {
        let d = &mut self.docs[i];
        if !d.history.turn_editor(redo, &mut d.ed, &mut d.styles) {
            return false;
        }
        d.dirty = true;
        d.last_line_key.clear();
        self.show_area(i, None);
        self.enable_undo();
        self.update_status();
        true
    }

    /// View, Codes for document `i` (spec 27 2c): the coded view shows the document's text with its codes in rows,
    /// the formatted view its laid-out lines. The caret keeps its place in the document, and its row on the screen
    /// when it was on screen (spec 27 section 9, unknown 2); else the view shows the caret with the least scrolling.
    pub fn set_view_codes(&mut self, i: usize, codes: bool) {
        let keep = self.kept_caret_row(i);
        let d = &mut self.docs[i];
        d.view.codes = codes;
        d.ed.set_view(codes);
        self.show_area(i, keep);
        self.docs[i].last_line_key.clear();
    }

    /// The caret's row less the top row of document `i`'s editing area, when the caret is on screen.
    pub fn kept_caret_row(&self, i: usize) -> Option<usize> {
        let d = &self.docs[i];
        bc_core::fview::kept_row(d.ed.caret_place().0, d.area.top_row(), d.area.visible_rows())
    }

    pub fn mark_dirty(&mut self) {
        if let Some(d) = self.doc_mut() {
            d.dirty = true;
        }
    }
}

/// The tab text of the document whose page is `page`: its full name, after a rename, a save or an open. On macOS the
/// tab is the title of the document's window, the page's parent.
pub fn set_tab_title(page: &Panel, title: &str) {
    if crate::tabs::WINDOW_TABS {
        if let Some(w) = page.get_parent() {
            w.set_label(title);
        }
        return;
    }
    crate::tabs::set_title(page, title);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(location: Option<(usize, usize, usize)>, six_key: bool, highlight: bool, keyboard: bool) -> String {
        StatusLine { style: "Current Style: None".into(), location, character: "a".into(), six_key, highlight, keyboard }
            .text()
    }

    #[test]
    fn status_line_fields_and_keys() {
        assert_eq!(line(Some((1, 2, 3)), false, false, false), "Current Style: None  Page:1  Line:2  Column:3  a  Keys:1");
        assert!(line(Some((1, 2, 3)), true, false, false).ends_with("Keys:6"));
        assert!(line(Some((1, 2, 3)), true, true, true).ends_with("Keys:6H"));
        assert!(line(Some((1, 2, 3)), false, false, true).ends_with("Keys:1+"));
        // Coded view: no Page, Line or Column.
        let coded = line(None, false, false, false);
        assert!(!coded.contains("Page:") && !coded.contains("Line:") && !coded.contains("Column:"));
    }

    #[test]
    fn character_field() {
        assert_eq!(char_field(&Shown::marked("ab"), 0, false), "a");
        assert_eq!(char_field(&Shown::marked("ab"), 2, false), "(end)");
        assert_eq!(char_field(&Shown::marked("é"), 0, true), "é {U+00E9}");
        assert_eq!(char_field(&Shown::marked("x[pg]y"), 1, false), "[pg]");
        assert_eq!(char_field(&Shown::marked("[es~h1.]T"), 0, false), "<h1.>");
        assert_eq!(char_field(&Shown::marked("[EE~h1.]"), 0, false), "</h1.>");
        assert_eq!(char_field(&Shown::marked("a\u{a0}b"), 1, false), "[']");
        // A line break is the new-line code; the one the editor adds after [p] is not in the document.
        assert_eq!(char_field(&Shown::marked("a\nb"), 1, false), "[<]");
        assert_eq!(char_field(&Shown::marked("[p]\nb"), 3, false), "b");
        // Brackets typed in the text are text, even when they look like a code.
        assert_eq!(char_field(&Shown::plain("x[pg]y"), 1, false), "[");
    }
}

/// What a document is laid out by, from its cells per line, lines per page, page numbers, kind, styles and
/// hyphenation, its embosser setup's name and its interpoint choice; with a key that changes when any of them does. A new document is laid out with this once, so a book
/// is not laid out a second time at its first show (plan line L1).
pub fn layout_for(
    cells: u32,
    lines: u32,
    page_numbers: [u32; 5],
    braille: bool,
    styles: &[Style],
    hyphen: Hyphen,
    embosser: &str,
    interpoint: bool,
) -> (u64, bc_core::format::Layout, bc_core::engine::StyleTable) {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // A braille document's pictures follow its embosser setup (spec 39 section 5).
    let (separate, index, both) = if braille { crate::embosser::picture_layout(embosser, interpoint) } else { (0, false, false) };
    (cells, lines, page_numbers, braille, styles, hyphen, separate, index, both).hash(&mut h);
    let (cells, lines) = (cells.max(1) as usize, lines.max(1) as usize);
    let mut layout = if braille {
        bc_core::format::Layout::braille(cells, lines)
    } else {
        bc_core::format::Layout::print(cells, lines)
    };
    // Page numbers on even and odd pages, for print documents too (in digits, with no numeric indicator).
    layout.numbers_even = bc_core::format::Corner::from_code(page_numbers[0]);
    layout.numbers_odd = bc_core::format::Corner::from_code(page_numbers[1]);
    layout.print_numbers_even = bc_core::format::Corner::from_code(page_numbers[2]);
    layout.print_numbers_odd = bc_core::format::Corner::from_code(page_numbers[3]);
    layout.first_number_shown = page_numbers[4].max(1) as usize;
    layout.separate_graphics = separate;
    layout.index_graphics = index;
    layout.interpoint_graphics = both;
    // The document's hyphenation table (spec 36).
    layout.hyphen = crate::translation::hyphen_table(hyphen.code() as u8, !braille);
    (h.finish(), layout, crate::translation::style_table(styles))
}
