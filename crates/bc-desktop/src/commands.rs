//! Every menu command, by command id. Dialogs are opened by resource id (ui-native/dialogs.xrc) and their
//! controls read by control id; the ids are listed in crates/bc-desktop/src/dialog_table.rs.
//!
//! The state is never held while a dialog or message is open (see app.rs), so each command reads what it needs,
//! shows its dialog, then writes back.

use bc_core::ui_text::{tr, tr_file_types};
use crate::ui_language::show_box;
use std::path::Path;

use wxdragon::prelude::*;

use crate::app::{self, DocKind, Hyphen, Style, ViewFont};
use crate::codes::{self, Dynamic, Insert};
use crate::dlg::Dlg;
use crate::documents;
use crate::encodings;
use crate::settings_store;
use crate::translation;
use bc_core::doctext::{codes_properly_marked, style_codes_problem, style_name_problem_with, Shown, NEW_STYLE_NAME};
use bc_core::find;
use bc_core::paths::write_over;
use bc_core::table_list::TableList;

// ------------------------------------------------------------------ messages

pub fn message(text: &str) {
    let _cursor = NoBusyCursor::new();
    let f = crate::dlg::over();
    show_box(&MessageDialog::builder(&f, &tr(text), "BrailleCraft").with_style(MessageDialogStyle::OK | MessageDialogStyle::IconInformation).build());
}

/// The usual pointer while a box or dialog is up in the middle of work under the wait cursor.
pub struct NoBusyCursor(usize);

impl NoBusyCursor {
    pub fn new() -> NoBusyCursor {
        let mut n = 0;
        while wxdragon::cursor::is_busy() {
            wxdragon::cursor::end_busy_cursor();
            n += 1;
        }
        NoBusyCursor(n)
    }
}

impl Drop for NoBusyCursor {
    fn drop(&mut self) {
        for _ in 0..self.0 {
            wxdragon::cursor::begin_busy_cursor(None);
        }
    }
}

/// A message of the command line run shown as a box: titled "Error" with the warning icon.
pub fn error_box(text: &str) {
    let f = crate::dlg::over();
    show_box(&MessageDialog::builder(&f, &tr(text), &bc_core::tr!("Error")).with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning).build());
}

/// The command line's usage shown as a box: titled "Note" with the information icon.
pub fn note_box(text: &str) {
    let f = crate::dlg::over();
    show_box(&MessageDialog::builder(&f, &tr(text), &bc_core::tr!("Note")).with_style(MessageDialogStyle::OK | MessageDialogStyle::IconInformation).build());
}

/// /resetfilesavefolder (`save`) and /resetfileopenfolder: the Save or the Open dialog shown once, titled "Save:",
/// with four file types, started in the Documents folder, so the system's file dialog takes that folder as the one
/// it starts in next. Nothing is done with the answer and no setting is changed (AutoSave openPath and savePath stay
/// as they are).
pub fn reset_file_folder(save: bool) {
    const TYPES: [&str; 4] = [bc_core::mark!("HTML (*.htm)|*.htm"), bc_core::mark!("HTML with MathJax (*.htm)|*.htm"), bc_core::mark!("LaTeX (*.tex)|*.tex"), bc_core::mark!("Coded text (*.txt)|*.txt")];
    let f = crate::dlg::over();
    let style = if save { FileDialogStyle::Save } else { FileDialogStyle::Open };
    let dialog = FileDialog::builder(&f)
        .with_message(&bc_core::tr!("Save:"))
        .with_wildcard(&tr_file_types(&TYPES.join("|")))
        .with_style(style)
        .with_default_dir(&StandardPaths::documents_dir())
        .build();
    dialog.show_modal();
}

pub(crate) fn yes_no(text: &str) -> bool {
    let f = crate::dlg::over();
    show_box(&MessageDialog::builder(&f, &tr(text), "BrailleCraft").with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion).build())
        == wxdragon::id::ID_YES
}

/// OK or Cancel: true for OK.
pub(crate) fn ok_cancel(text: &str) -> bool {
    let f = crate::dlg::over();
    show_box(&MessageDialog::builder(&f, &tr(text), "BrailleCraft").with_style(MessageDialogStyle::OK | MessageDialogStyle::Cancel | MessageDialogStyle::IconInformation).build())
        == wxdragon::id::ID_OK
}

/// Yes, No or Cancel: Some(true), Some(false), None.
fn yes_no_cancel(text: &str) -> Option<bool> {
    let f = crate::dlg::over();
    let r = show_box(&MessageDialog::builder(&f, &tr(text), "BrailleCraft").with_style(MessageDialogStyle::YesNo | MessageDialogStyle::Cancel | MessageDialogStyle::IconWarning).build());
    if r == wxdragon::id::ID_YES {
        Some(true)
    } else if r == wxdragon::id::ID_NO {
        Some(false)
    } else {
        None
    }
}

pub fn open_dialog(id: i32, title: Option<&str>) -> Dlg {
    Dlg::open(&crate::dlg::over(), id, title)
}

/// Document, Page Numbering: the document's own page numbering (from its template or its file), changed on OK. The
/// four groups are braille page numbers on even and on odd pages, print page numbers on even and on odd pages, each
/// none, upper left, upper right, lower left, lower right; then the first page number shown. A corner one group has
/// chosen is greyed in its partner group (even braille with even print, odd braille with odd print), redone on
/// every click. The first page field is read as its first five characters. An accepted OK marks the document
/// changed whether or not a value changed.
fn page_numbering() {
    use bc_core::number_field::{read_number, FIRST_PAGE_WIDTH};
    use bc_core::page_numbering::disabled_corners;
    const GROUPS: [[i32; 5]; 4] = [[7, 8, 9, 10, 11], [13, 14, 15, 16, 17], [19, 20, 21, 22, 23], [25, 26, 27, 28, 29]];
    fn sync(d: &Dlg) {
        let chosen: [u32; 4] = std::array::from_fn(|g| d.radio(&GROUPS[g]).unwrap_or(0) as u32);
        for (g, off) in disabled_corners(chosen).iter().enumerate() {
            for (k, &grey) in off.iter().enumerate() {
                d.enable(GROUPS[g][k], !grey);
            }
        }
    }
    let Some(numbers) = app::with(|a| a.doc().map(|d| d.page_numbers)) else { return };
    let d = open_dialog(1031, None);
    for (g, n) in GROUPS.iter().zip(numbers) {
        d.set_radio(g, n as usize);
    }
    sync(&d);
    for id in GROUPS.iter().flatten() {
        let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
        d.on_radio(*id, move || sync(&me));
    }
    d.set_text(31, &numbers[4].to_string());
    if let Some(t) = d.win(31).and_then(|w| w.as_widget::<TextCtrl>()) {
        t.select_all();
    }
    d.check_on_ok(|d| {
        check_number_read(
            read_number(&d.text(31), FIRST_PAGE_WIDTH),
            31,
            bc_core::mark!("The first page to display page numbers must not be less than %d."),
            bc_core::mark!("The first page to display page numbers must not be greater than %d."),
        )
    });
    d.place_third();
    let ok = d.show() == 1;
    let mut chosen = numbers;
    for (k, g) in GROUPS.iter().enumerate() {
        if let Some(i) = d.radio(g) {
            chosen[k] = i as u32;
        }
    }
    let first = read_number(&d.text(31), FIRST_PAGE_WIDTH);
    d.destroy();
    if !ok {
        return;
    }
    if let Some(n) = first {
        chosen[4] = n as u32;
    }
    // BrailleCraft has no write-protected documents, so an accepted OK always changes the document.
    app::with(|a| {
        if let Some(doc) = a.doc_mut() {
            doc.page_numbers = chosen;
            doc.dirty = true;
        }
        a.update_status();
    });
}

/// Global, Formatted Braille Importer (1045): the settings the formatted braille import reads, kept by
/// settings_store. The four groups are braille page numbers on even and on odd pages and print page numbers on even
/// and on odd pages of the file; then the running head and foot pages, the lines and cells of the file's pages. With
/// "Read formatted braille without interpretation" checked (formatting preserved) the other controls are disabled.
fn formatted_braille_importer() {
    const GROUPS: [[i32; 5]; 4] = [[8, 9, 10, 11, 12], [14, 15, 16, 17, 18], [20, 21, 22, 23, 24], [26, 27, 28, 29, 30]];
    const HEADER: [i32; 4] = [32, 33, 34, 35];
    const FOOTER: [i32; 4] = [37, 38, 39, 40];
    let s = settings_store::load_braide();
    let d = open_dialog(1045, None);
    d.set_checked(6, s.preserve);
    for (g, v) in GROUPS.iter().zip([s.even_main, s.odd_main, s.even_reference, s.odd_reference]) {
        d.set_radio(g, v as usize);
    }
    d.set_radio(&HEADER, s.header as usize);
    d.set_radio(&FOOTER, s.footer as usize);
    d.set_text(42, &s.lines.to_string());
    d.set_text(44, &s.cells.to_string());
    let (id, dialog) = (d.id, d.dialog);
    let apply = move || {
        let d = Dlg { id, dialog, page: None };
        let raw = d.checked(6);
        for c in 7..=44 {
            d.enable(c, !raw);
        }
        // A corner is for the braille or for the print page numbers of the same pages, not for both; None is for all.
        for (a, b) in [(0, 2), (1, 3)] {
            for (one, other) in [(a, b), (b, a)] {
                if let Some(k) = d.radio(&GROUPS[other]).filter(|&k| k > 0) {
                    d.enable(GROUPS[one][k], false);
                }
            }
        }
    };
    if let Some(cb) = d.win(6).and_then(|w| w.as_widget::<CheckBox>()) {
        cb.on_toggled(move |_| apply());
    }
    for c in GROUPS.iter().flatten() {
        d.on_radio(*c, apply);
    }
    // Applied once the dialog is showing.
    wxdragon::call_after(Box::new(apply));
    let ok = d.show() == 1;
    let mut n = s;
    n.preserve = d.checked(6);
    let mut corners = [n.even_main, n.odd_main, n.even_reference, n.odd_reference];
    for (k, g) in GROUPS.iter().enumerate() {
        if let Some(i) = d.radio(g) {
            corners[k] = i as i32;
        }
    }
    [n.even_main, n.odd_main, n.even_reference, n.odd_reference] = corners;
    if let Some(i) = d.radio(&HEADER) {
        n.header = i as i32;
    }
    if let Some(i) = d.radio(&FOOTER) {
        n.footer = i as i32;
    }
    // A count that is not a number above 0 keeps the one there was.
    if let Some(v) = d.number(42).filter(|v| *v > 0) {
        n.lines = v as usize;
    }
    if let Some(v) = d.number(44).filter(|v| *v > 0) {
        n.cells = v as usize;
    }
    d.destroy();
    if ok {
        settings_store::save_braide(&n);
    }
}

/// A dialog control whose value is kept between runs as a setting (spec 18 section 18.6: the
/// four Global option dialogs copy the settings variables into their controls at open and back on OK): the
/// control, its section and key, how its value is written, and the default from the settings descriptor table
/// (spec 18 section 18.2b).
enum Kept {
    /// A check box, written "yes" or "no".
    Flag(i32, &'static str, &'static str, bool),
    /// A combo box: the word at the chosen item's place in the list given (the box may show its items sorted, so
    /// the item is found by its text, the texts given in the words' order).
    Choice(i32, &'static str, &'static str, &'static [&'static str], &'static [&'static str], usize),
    /// Radio buttons with ids from this one on, one per word: the chosen one's word.
    Radios(i32, &'static str, &'static str, &'static [&'static str], usize),
    /// A number shown with two decimals and kept in hundredths (the WordPerfect indent, 25 shown as 0.25).
    Hundredths(i32, &'static str, &'static str, i64),
    /// A folder, shown with "[MYDOCS]" as the Documents folder and kept with it put back (settings_store).
    Folder(i32, &'static str, &'static str, &'static str),
    /// Seconds shown as minutes, or minutes and seconds (the autosave time; seconds_text).
    Seconds(i32, &'static str, &'static str, i64),
    /// A UEB typeform mapping of the Word Importer: the kind's combo box (its value's text box has the next id),
    /// kept in section Word as the importer takes it ("textColor:dark red").
    Typeform(i32, &'static str),
}

/// The list items of the kept combo boxes, in the order of their setting words.
/// The hyperlink choices of Import Options in the order the dialog lists them (strings 1925 to 1928), which is the
/// order of the kept words url, text, both and hyper (spec 18) and of the import's hyperlink actions 0 to 3.
const HYPERLINK_ITEMS: &[&str] = &[bc_core::mark!("URLs Only"), bc_core::mark!("Text Only"), bc_core::mark!("Both Text and URLs"), bc_core::mark!("Structured Hyperlinks")];
const UNKNOWN_ITEMS: &[&str] = &[bc_core::mark!("Mark with asterisk (*)"), bc_core::mark!("Ignore"), bc_core::mark!("Output Unicode value")];
const PRINT_PAGE_ITEMS: &[&str] = &[bc_core::mark!("Ignore"), bc_core::mark!("Mark from Word document"), bc_core::mark!("Treat hard page breaks as print page breaks"), bc_core::mark!("Use publishers' <ipp no=#> reference page tags")];
/// The kinds a UEB typeform mapping of the Word Importer can be (the list of spec 18 A3, with the
/// attribute names tables/word-styles/typeform-attributes.txt normalises), for the combo boxes 20 to 35 of 1036.
const TYPEFORM_KINDS: &[&str] = &[bc_core::mark!("(Unused)"), bc_core::mark!("Font Is"), bc_core::mark!("Font Contains"), bc_core::mark!("Highlight Is"), bc_core::mark!("Text Color Is"), bc_core::mark!("Drop Shadow"), bc_core::mark!("Outline")];

/// Global, Import Options (1037): spec 18 section 18.6.
const KEPT_IMPORT_OPTIONS: &[Kept] = &[
    Kept::Choice(7, "Hyperlinks", "Action", &["url", "text", "both", "hyper"], HYPERLINK_ITEMS, 2),
    Kept::Flag(8, "Hyperlinks", "RemoveDuplicates", true),
    Kept::Flag(19, "Hyperlinks", "AutoTagCBC", true),
    Kept::Flag(20, "ImportOptions", "AddSpaces", false),
    Kept::Flag(21, "ImportOptions", "RemoveDashSpaces", false),
    Kept::Choice(23, "Word", "UnknownCharacters", &["ignore", "asterisc", "hex"], UNKNOWN_ITEMS, 0),
    Kept::Flag(24, "Word", "HanScriptAuto", true),
    Kept::Radios(26, "Word", "HanScriptLanguage", HAN_LANGUAGES, 0),
];

/// The words of the HanScriptLanguage setting, by value (0 Mandarin to 4 Zhuyin).
const HAN_LANGUAGES: &[&str] = &[bc_core::mark!("Mandarin"), bc_core::mark!("Cantonese"), bc_core::mark!("Japanese"), bc_core::mark!("Korean"), bc_core::mark!("Zhuyin")];

/// Global, WordPerfect Importer (1035).
const KEPT_WORDPERFECT: &[Kept] = &[
    Kept::Flag(6, "WordPerfect", "CBCForCourier", false),
    Kept::Flag(7, "WordPerfect", "PreserveHardPageBreaks", true),
    Kept::Flag(8, "WordPerfect", "CompressSkippedLines", true),
    Kept::Flag(9, "WordPerfect", "MarkPrintPageBreaks", false),
    Kept::Radios(11, "WordPerfect", "ParagraphStyle", &["None", "SkipLine", "NewlineTag", "SkipAndTag"], 1),
    Kept::Hundredths(16, "Wordperfect", "Indent", 25),
    Kept::Radios(18, "WordPerfect", "Units", &["Inches", "Centimeters"], 0),
];

/// Global, Word Importer (1036).
const KEPT_WORD: &[Kept] = &[
    Kept::Flag(6, "Word", "CBC", false),
    Kept::Flag(7, "Word", "PreserveHardPageBreaks", true),
    Kept::Flag(8, "Word", "PreserveSkippedLines", false),
    Kept::Choice(10, "Word", "PrintPages", &["None", "Internal", "Scanned", "Publishers"], PRINT_PAGE_ITEMS, 0),
    Kept::Flag(11, "Word", "BrailleFonts", false),
    Kept::Flag(12, "Word", "AllowEmbeddedCodes", true),
    Kept::Flag(14, "Word", "IgnoreBold", false),
    Kept::Flag(15, "Word", "IgnoreItalics", false),
    Kept::Flag(16, "Word", "IgnoreUnderline", false),
    Kept::Flag(17, "Word", "IgnoreLanguageSwitches", true),
    Kept::Typeform(20, "TypeformS"),
    Kept::Typeform(23, "Typeform1"),
    Kept::Typeform(26, "Typeform2"),
    Kept::Typeform(29, "Typeform3"),
    Kept::Typeform(32, "Typeform4"),
    Kept::Typeform(35, "Typeform5"),
];

/// How the importer names each of TYPEFORM_KINDS; a value follows the ones ending in ":".
const TYPEFORM_NAMES: [&str; 7] = ["", "font:", "fontContains:", "highlight:", "textColor:", "dropShadow", "outline"];

/// A kept typeform mapping as the place of its kind and its value.
fn typeform_parts(mapping: &str) -> (usize, String) {
    let at = (1..TYPEFORM_NAMES.len()).find(|&i| {
        let n = TYPEFORM_NAMES[i];
        if n.ends_with(':') { mapping.get(..n.len()).is_some_and(|m| m.eq_ignore_ascii_case(n)) } else { mapping.eq_ignore_ascii_case(n) }
    });
    at.map_or((0, String::new()), |i| (i, mapping[TYPEFORM_NAMES[i].len()..].to_string()))
}

/// A mapping's value box is used only while its kind takes a value.
fn typeform_enabling(d: &Dlg, combo: i32) {
    d.enable(combo + 1, d.chosen_in(combo, TYPEFORM_KINDS).is_some_and(|k| TYPEFORM_NAMES[k].ends_with(':')));
}

/// Global, File Locations (1060): the two folders and the autosave settings under the AutoSave section
/// (autosave.rs).
const KEPT_FILE_LOCATIONS: &[Kept] = &[
    Kept::Folder(7, "AutoSave", "openPath", ""),
    Kept::Folder(9, "AutoSave", "savePath", ""),
    Kept::Flag(10, "AutoSave", "Enabled", true),
    Kept::Folder(12, "AutoSave", "path", crate::autosave::DEFAULT_FOLDER),
    Kept::Seconds(14, "AutoSave", "Time", 300),
];

/// A kept setting of `table` by its control: a check box as 1 or 0, a list or radio group as the place of its kept word
/// in the words (the place of the list's item in its items), the default where nothing (or no known word) is kept; as
/// `Kept::restore` shows it. None for a control the table does not keep.
fn kept_value(table: &[Kept], cid: i32) -> Option<usize> {
    kept_value_in(table, cid, &settings_store::get)
}

/// `kept_value` over the settings `get` gives.
fn kept_value_in(table: &[Kept], cid: i32, get: &dyn Fn(&str, &str) -> Option<String>) -> Option<usize> {
    let kept = |section: &str, key: &str| get(section, key).map(|v| v.trim().to_string());
    let index = |section: &str, key: &str, words: &[&str], default: usize| {
        kept(section, key).and_then(|v| words.iter().position(|w| w.eq_ignore_ascii_case(&v))).unwrap_or(default)
    };
    table.iter().find_map(|k| match *k {
        Kept::Flag(c, section, key, default) if c == cid => Some(kept(section, key).map_or(default, |v| v.eq_ignore_ascii_case("yes")) as usize),
        Kept::Choice(c, section, key, words, _, default) if c == cid => Some(index(section, key, words, default)),
        Kept::Radios(c, section, key, words, default) if c == cid => Some(index(section, key, words, default)),
        _ => None,
    })
}

impl Kept {
    /// The control's value from the kept setting, or the default.
    fn restore(&self, d: &Dlg) {
        let kept = |section: &str, key: &str| settings_store::get(section, key).map(|v| v.trim().to_string());
        let index = |section: &str, key: &str, words: &[&str], default: usize| {
            kept(section, key).and_then(|v| words.iter().position(|w| w.eq_ignore_ascii_case(&v))).unwrap_or(default)
        };
        match *self {
            Kept::Flag(cid, section, key, default) => {
                let on = kept(section, key).map_or(default, |v| v.eq_ignore_ascii_case("yes"));
                d.set_checked(cid, on);
            }
            Kept::Choice(cid, section, key, words, items, default) => d.select_text(cid, items[index(section, key, words, default)]),
            Kept::Radios(first, section, key, words, default) => d.set_checked(first + index(section, key, words, default) as i32, true),
            Kept::Folder(cid, section, key, default) => d.set_text(cid, &settings_store::get_folder(section, key, default)),
            Kept::Hundredths(cid, section, key, default) => {
                let n = kept(section, key).and_then(|v| v.parse::<i64>().ok()).unwrap_or(default);
                d.set_text(cid, &hundredths_text(n));
            }
            Kept::Seconds(cid, section, key, default) => {
                let s = kept(section, key).and_then(|v| v.parse::<i64>().ok()).unwrap_or(default);
                d.set_text(cid, &seconds_text(s));
            }
            Kept::Typeform(cid, key) => {
                let (kind, value) = typeform_parts(&kept("Word", key).unwrap_or_default());
                d.select_text(cid, TYPEFORM_KINDS[kind]);
                d.set_text(cid + 1, &value);
                typeform_enabling(d, cid);
            }
        }
    }

    /// The control's value written to the kept setting.
    fn save(&self, d: &Dlg) {
        match *self {
            Kept::Flag(cid, section, key, _) => settings_store::set(section, key, if d.checked(cid) { "yes" } else { "no" }),
            Kept::Choice(cid, section, key, words, items, default) => {
                let i = d.chosen_in(cid, items).unwrap_or(default).min(words.len() - 1);
                settings_store::set(section, key, words[i]);
            }
            Kept::Radios(first, section, key, words, default) => {
                let i = (0..words.len()).find(|&k| d.checked(first + k as i32)).unwrap_or(default);
                settings_store::set(section, key, words[i]);
            }
            Kept::Folder(cid, section, key, _) => settings_store::set_folder(section, key, &d.text(cid)),
            Kept::Hundredths(cid, section, key, default) => {
                settings_store::set(section, key, &parse_hundredths(&d.text(cid)).unwrap_or(default).to_string());
            }
            Kept::Seconds(cid, section, key, default) => {
                settings_store::set(section, key, &parse_seconds(&d.text(cid)).unwrap_or(default).to_string());
            }
            Kept::Typeform(cid, key) => {
                let name = TYPEFORM_NAMES[d.chosen_in(cid, TYPEFORM_KINDS).unwrap_or(0)];
                let value = if name.ends_with(':') { d.text(cid + 1) } else { String::new() };
                settings_store::set("Word", key, &format!("{name}{}", value.trim()));
            }
        }
    }
}

/// A number kept in hundredths shown with two decimals (25 is "0.25").
fn hundredths_text(n: i64) -> String {
    format!("{}{}.{:02}", if n < 0 { "-" } else { "" }, n.abs() / 100, n.abs() % 100)
}

/// A number with up to two decimals read back as hundredths; None when the text is not a number.
/// It is the number at the start of the text; what follows it is left ("1 cm" is 1).
fn parse_hundredths(text: &str) -> Option<i64> {
    let t = text.trim_start();
    let sign = usize::from(t.starts_with(['+', '-']));
    let mut point = false;
    let end = t[sign..].find(|c: char| !(c.is_ascii_digit() || (c == '.' && !std::mem::replace(&mut point, true)))).map_or(t.len(), |n| n + sign);
    t[..end].parse::<f64>().ok().map(|x| (x * 100.0).round() as i64)
}

/// The WordPerfect Importer's indent (16): a unit typed after the number chooses Centimeters ("c") or Inches ("i" or a
/// double quote).
fn indent_unit(d: &Dlg) {
    let (id, dialog) = (d.id, d.dialog);
    if let Some(t) = d.win(16).and_then(|w| w.as_widget::<TextCtrl>()) {
        t.on_text_updated(move |_| {
            let d = Dlg { id, dialog, page: None };
            let text = d.text(16);
            let unit = text.chars().find_map(|c| match c {
                'c' | 'C' => Some(1),
                'i' | 'I' | '"' => Some(0),
                _ => None,
            });
            if let Some(n) = unit {
                d.set_radio(&[18, 19], n);
            }
        });
    }
}

/// Seconds shown as File Locations shows the autosave time: whole minutes as the minutes alone (300 is "5"), any
/// other time as minutes and two-digit seconds (90 is "1:30").
pub fn seconds_text(s: i64) -> String {
    if s % 60 == 0 {
        format!("{}", s / 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A time typed as "m:s" or as minutes alone ("5" is 300), read as C's "%d:%d" and "%d" read it (text after the
/// numbers is left); None when it starts with no number. The dialog takes it only when it is above 0.
pub fn parse_seconds(text: &str) -> Option<i64> {
    use bc_core::autosave::leading_number;
    let (m, rest) = leading_number(text)?;
    match rest.strip_prefix(':').and_then(leading_number) {
        Some((s, _)) => Some(m * 60 + s),
        None => Some(m * 60),
    }
}

#[cfg(test)]
mod kept_tests {
    use super::*;

    #[test]
    fn hundredths_round_trip() {
        assert_eq!(hundredths_text(25), "0.25");
        assert_eq!(hundredths_text(150), "1.50");
        assert_eq!(hundredths_text(-5), "-0.05");
        assert_eq!(parse_hundredths("0.25"), Some(25));
        assert_eq!(parse_hundredths(" 1.5 "), Some(150));
        assert_eq!(parse_hundredths("2"), Some(200));
        assert_eq!(parse_hundredths("cm"), None);
        assert_eq!(parse_hundredths("1 cm"), Some(100));
        assert_eq!(parse_hundredths("-.5\""), Some(-50));
        assert_eq!(parse_hundredths("1.2.3"), Some(120));
    }

    #[test]
    fn file_locations_time_display_and_parse() {
        assert_eq!(seconds_text(300), "5");
        assert_eq!(seconds_text(90), "1:30");
        assert_eq!(seconds_text(61), "1:01");
        assert_eq!(parse_seconds("1:30"), Some(90));
        assert_eq!(parse_seconds("5"), Some(300));
        assert_eq!(parse_seconds(" 05:00"), Some(300));
        assert_eq!(parse_seconds("2:"), Some(120));
        assert_eq!(parse_seconds("0"), Some(0));
        assert_eq!(parse_seconds("five"), None);
    }

    /// The import reads the kept settings by their words: Hyperlinks.Action "text" is the text-only action (1) and
    /// a sorted list's place plays no part; with nothing kept, the defaults (both, 2; print pages none, 0; check
    /// boxes their defaults).
    #[test]
    fn the_import_reads_the_kept_settings_by_their_words() {
        let kept = |section: &str, key: &str| match (section, key) {
            ("Hyperlinks", "Action") => Some("text".to_string()),
            ("Word", "PrintPages") => Some(" Scanned ".to_string()),
            ("Word", "IgnoreBold") => Some("yes".to_string()),
            _ => None,
        };
        assert_eq!(kept_value_in(KEPT_IMPORT_OPTIONS, 7, &kept), Some(1));
        assert_eq!(HYPERLINK_ITEMS[1], "Text Only");
        assert_eq!(kept_value_in(KEPT_WORD, 10, &kept), Some(2));
        assert_eq!(kept_value_in(KEPT_WORD, 14, &kept), Some(1));
        let none = |_: &str, _: &str| None;
        assert_eq!(kept_value_in(KEPT_IMPORT_OPTIONS, 7, &none), Some(2));
        assert_eq!(kept_value_in(KEPT_IMPORT_OPTIONS, 8, &none), Some(1));
        assert_eq!(kept_value_in(KEPT_WORD, 10, &none), Some(0));
        assert_eq!(kept_value_in(KEPT_WORD, 99, &none), None);
    }

    #[test]
    fn save_as_extensions_of_a_type() {
        assert!(has_extension("BRF", "brf") && has_extension("html", "htm") && has_extension("Markdown", "md"));
        assert!(!has_extension("2", "dxp") && !has_extension("htm", "dxp") && !has_extension("htm", "html"));
    }

    #[test]
    fn typeform_mappings_come_apart() {
        assert_eq!(typeform_parts("textColor:dark red"), (4, "dark red".into()));
        assert_eq!(typeform_parts("FONTCONTAINS:Comic"), (2, "Comic".into()));
        assert_eq!(typeform_parts("dropshadow"), (5, String::new()));
        assert_eq!(typeform_parts(""), (0, String::new()));
        assert_eq!(typeform_parts("é"), (0, String::new()));
    }

    /// Every kept control of the four dialogs has a default its words can show, and the keys are those of the
    /// settings descriptor table (spec 18 sections 18.2b and 18.6).
    #[test]
    fn kept_tables_are_well_formed() {
        for (table, dialog) in [(KEPT_IMPORT_OPTIONS, 1037), (KEPT_WORDPERFECT, 1035), (KEPT_WORD, 1036), (KEPT_FILE_LOCATIONS, 1060)] {
            let mut keys = std::collections::HashSet::new();
            for k in table {
                let (section, key) = match *k {
                    Kept::Flag(_, s, k, _)
                    | Kept::Folder(_, s, k, _)
                    | Kept::Hundredths(_, s, k, _)
                    | Kept::Seconds(_, s, k, _) => (s, k),
                    Kept::Typeform(_, k) => ("Word", k),
                    Kept::Choice(_, s, k, words, items, default) => {
                        assert!(default < words.len() && words.len() == items.len(), "dialog {dialog}: {s}.{k} words and items");
                        (s, k)
                    }
                    Kept::Radios(_, s, k, words, default) => {
                        assert!(default < words.len(), "dialog {dialog}: {s}.{k} default past its words");
                        (s, k)
                    }
                };
                assert!(keys.insert((section, key)), "dialog {dialog}: {section}.{key} listed twice");
            }
        }
        assert!(KEPT_IMPORT_OPTIONS.iter().any(|k| matches!(k, Kept::Choice(23, "Word", "UnknownCharacters", _, _, _))));
    }
}

/// A Global option dialog whose settings are kept between runs: its controls are set from the
/// kept settings (over the dialog memory, which keeps the other controls while the program runs) and written back
/// on OK (spec 18 section 18.6).
fn kept_settings_dialog(id: i32, kept: &[Kept], setup: impl FnOnce(&Dlg), restored: impl FnOnce(&Dlg)) {
    let d = open_dialog(id, None);
    setup(&d);
    if let Some(v) = app::with(|a| a.memory.get(id, "").cloned()) {
        d.restore(&v);
    }
    for k in kept {
        k.restore(&d);
    }
    restored(&d);
    if d.show() == 1 {
        for k in kept {
            k.save(&d);
        }
        let values = d.values();
        app::with(|a| a.memory.put(id, "", values));
    }
    d.destroy();
}

/// The samples of Global, Import Options (1037): a link in a page (11, its text not the address; the dialog's 16, its
/// text the address) and what each is written as (13, 18) with the action chosen (7) and Remove Duplicates (8), which
/// counts only with both the text and the address.
fn hyperlink_samples(d: &Dlg) {
    const ADDRESS: &str = "www.example.com";
    let text = tr("our site");
    d.set_text(11, &format!("<a href=\"{ADDRESS}\">{text}</a>"));
    let dialog = d.dialog;
    let update = move || {
        let d = Dlg { id: 1037, dialog, page: None };
        let action = d.chosen_in(7, HYPERLINK_ITEMS).unwrap_or(2);
        d.enable(8, action == 2);
        let written = |text: &str, one: bool| match action {
            0 => ADDRESS.to_string(),
            1 => text.to_string(),
            _ if one => ADDRESS.to_string(),
            _ => format!("{text} ({ADDRESS})"),
        };
        d.set_text(13, &written(&text, false));
        d.set_text(18, &written(ADDRESS, d.checked(8)));
    };
    update();
    d.on_select(7, update.clone());
    d.on_check(8, update);
}

/// Global, File Locations (1060), a kept settings dialog with its own enabling: the autosave controls (11 to 14)
/// only while Enable autosave (10) is checked, and OK only while it is unchecked or the time (14) reads as more than
/// no time, checked again on every change of the time; no message is shown. Focus starts in the open folder (7)
/// with its text selected.
fn file_locations() {
    let d = open_dialog(1060, None);
    if let Some(v) = app::with(|a| a.memory.get(1060, "").cloned()) {
        d.restore(&v);
    }
    for k in KEPT_FILE_LOCATIONS {
        k.restore(&d);
    }
    let dialog = d.dialog;
    let enabling = move || {
        let d = Dlg { id: 1060, dialog, page: None };
        let on = d.checked(10);
        for cid in 11..=14 {
            d.enable(cid, on);
        }
        d.enable(1, !on || parse_seconds(&d.text(14)).is_some_and(|s| s > 0));
    };
    enabling();
    d.on_check(10, enabling);
    if let Some(t) = d.win(14).and_then(|w| w.as_widget::<TextCtrl>()) {
        t.on_text_updated(move |_| enabling());
    }
    if d.show_focused(7) == 1 {
        for k in KEPT_FILE_LOCATIONS {
            k.save(&d);
        }
        let values = d.values();
        app::with(|a| a.memory.put(1060, "", values));
    }
    d.destroy();
}

// ------------------------------------------------------------------ editing helpers

/// The active document's editing area.
fn active_area() -> Option<crate::editor_view::Area> {
    app::with(|a| a.doc().map(|d| d.area))
}

/// Puts `s` (text and codes) in place of the selection, its codes known as codes; the caret goes after it.
fn insert_shown(s: &Shown) {
    let area = app::with(|a| {
        let i = a.active?;
        documents::type_in(a, i, s);
        Some(a.docs[i].area)
    });
    if let Some(area) = area {
        area.set_focus();
    }
}

/// Puts `s` in at the caret, which stays before it; a selection's text stays (Insert File). A selection that ends
/// at the caret stays selected, as the reference leaves it (nothing in its Insert File gives the selection up,
/// FUN_00861c00 and FUN_00861fe0); one that begins at the caret is given up (what the reference does with it is
/// not known; BrailleCraft's choice).
fn insert_at_caret(s: &Shown) {
    let kept = app::with(|a| {
        a.active.and_then(|i| {
            let (caret, (from, to)) = (a.docs[i].caret(), a.docs[i].selection());
            a.docs[i].select_doc(caret, caret);
            (from < to && caret == to).then_some((from, to))
        })
    });
    insert_before_caret(s);
    if let Some((from, to)) = kept {
        select_range(from as i64, to as i64);
    }
}

/// Puts `s` in place of the selection, the caret before it.
fn insert_before_caret(s: &Shown) {
    let from = app::with(|a| a.doc().map(|d| d.selection().0));
    insert_shown(s);
    if let Some(from) = from {
        select_range(from as i64, from as i64);
    }
}

/// Puts `before` at the start of the selection and `after` at its end (codes, as a pair); the same text stays
/// selected between them. With no selection the caret goes between the two.
pub(crate) fn wrap_selection(before: &Shown, after: &Shown) {
    let area = app::with(|a| {
        let i = a.active?;
        let (from, to) = a.docs[i].selection();
        let back = a.docs[i].caret() < to;
        a.edit(i, to, to, after);
        a.edit(i, from, from, before);
        let (start, end) = bc_core::menu_codes::pair_selection(from, to, before.text.chars().count());
        // The caret at the end of the selection it was at.
        let (start, end) = if back { (end, start) } else { (start, end) };
        a.docs[i].select_doc(start, end);
        a.show_area(i, None);
        Some(a.docs[i].area)
    });
    if let Some(area) = area {
        area.set_focus();
    }
}

/// Runs `change` on the active document's running text (codes marked 0x1C ... 0x1F) with the selection's anchor and
/// the caret as running-text places; its answer (the new text and the caret)
/// becomes the document in one undo step. Nothing happens when it answers None.
fn change_running(change: impl FnOnce(&str, usize, usize) -> Option<(String, usize)>) {
    let Some((shown, anchor, caret)) = app::with(|a| {
        a.doc().map(|d| {
            let (f, t) = d.selection();
            let c = d.caret();
            (d.shown(), if c == f { t } else { f }, c)
        })
    }) else {
        return;
    };
    let to_running = |p: usize| shown.slice(0, p).to_running().chars().count();
    let running = shown.to_running();
    let Some((new, caret_r)) = change(&running, to_running(anchor), to_running(caret)) else { return };
    let new_shown = Shown::from_running(&new);
    let caret = Shown::from_running(&new.chars().take(caret_r).collect::<String>()).text.chars().count();
    app::with(|a| {
        if let Some(i) = a.active {
            a.put_text(i, &new_shown);
        }
    });
    select_range(caret as i64, caret as i64);
}

/// The one-line prompts of the editing area's keys (dialog 30070).
#[derive(Clone, Copy, Debug)]
pub enum Prompt {
    /// F9 or Ctrl+[: a code and its parameters.
    Code,
    /// Ctrl+F9 or Ctrl+<: a style name ("/name" ends the style).
    Style,
    /// Alt+F9 or Ctrl+]: a character by its Unicode number.
    Char,
}

/// A prompt key in the active document: the prompt asks for one line, its default the code (or style) at the caret,
/// which the answer then replaces; else the answer goes in at the caret, as one undo step. An empty answer or
/// Cancel puts nothing in; an answer refused gives its message.
pub fn prompt(which: Prompt) {
    use bc_core::doctext as t;
    let Some((shown, caret, coded)) = app::with(|a| a.doc().map(|d| (d.shown(), d.caret(), d.view.codes))) else {
        return;
    };
    let (question, (default, range), max) = match which {
        Prompt::Code => (t::PROMPT_CODE, t::code_prompt_default(&shown, caret, coded), t::PROMPT_CODE_MAX),
        Prompt::Style => (t::PROMPT_STYLE, t::style_prompt_default(&shown, caret), t::PROMPT_STYLE_MAX),
        Prompt::Char => (t::PROMPT_CHAR, (String::new(), None), t::PROMPT_CHAR_MAX),
    };
    let Some(answer) = crate::dlg::ask_text(&crate::dlg::over(), question, &default, max) else { return };
    let put = match which {
        Prompt::Code => t::code_from_answer(&answer).map(|c| c.map(|c| Shown::marked(&c))),
        Prompt::Style => t::style_code_from_answer(&answer).map(|c| c.map(|c| Shown::marked(&c))),
        Prompt::Char => t::char_from_hex_answer(&answer).map(|c| c.map(|c| Shown::plain(&c.to_string()))),
    };
    match put {
        Err(m) => message(m),
        Ok(None) => {}
        Ok(Some(s)) => {
            let selected = app::with(|a| a.doc().is_some_and(|d| d.selection().0 != d.selection().1));
            if range.is_none() && selected {
                if yes_no(bc_core::menu_codes::REPLACE_QUESTION) {
                    insert_before_caret(&s);
                }
                return;
            }
            let area = app::with(|a| {
                let i = a.active?;
                match range {
                    Some((from, to)) => a.edit(i, from, to, &s),
                    None => a.edit_by(i, |e| e.insert(&s)),
                }
                Some(a.docs[i].area)
            });
            if let Some(area) = area {
                area.set_focus();
            }
        }
    }
}

/// Selects document places `from` to `to` in the active document.
fn select_range(from: i64, to: i64) {
    app::with(|a| {
        if let Some(i) = a.active {
            a.docs[i].select_doc(from.max(0) as usize, to.max(0) as usize);
            a.show_area(i, None);
            a.docs[i].area.set_focus();
        }
        a.update_status();
    });
}

/// Puts `code` before every word inside the selection and at its start (one undo step); with no selection
/// at the caret.
pub(crate) fn insert_each_word(code: &Shown) {
    let area = app::with(|a| {
        let i = a.active?;
        let (from, to) = a.docs[i].selection();
        if from == to {
            documents::type_in(a, i, code);
            return Some(a.docs[i].area);
        }
        let places = bc_core::menu_codes::each_word_places(&a.docs[i].shown().text, from, to);
        let back = a.docs[i].caret() < to;
        a.edit_by(i, |e| {
            e.put_at(&places, code);
            Shown::default()
        });
        // The same words stay selected.
        let n = code.text.chars().count();
        let (start, end) = (from + n, to + n * places.len());
        let (start, end) = if back { (end, start) } else { (start, end) };
        a.docs[i].select_doc(start, end);
        a.show_area(i, None);
        Some(a.docs[i].area)
    });
    if let Some(area) = area {
        area.set_focus();
    }
}

/// A Layout menu code item: a pair wraps the selection, an each-word item goes at each word of it, and any
/// other item, with text selected, first asks whether the selection is to be replaced (No leaves it as it is).
fn insert_code(id: i32) {
    let Some(code) = codes::insert(id) else { return };
    let selected = app::with(|a| a.doc().is_some_and(|d| {
        let (from, to) = d.selection();
        from != to
    }));
    let replace = || !selected || yes_no(bc_core::menu_codes::REPLACE_QUESTION);
    // In place of a selection, the caret stays before it.
    let put = if selected { insert_before_caret } else { insert_shown };
    // What a code item puts in is codes, except the signs and the hard space, which are text.
    match code {
        Insert::Text(s) => {
            if replace() {
                put(&Shown::marked(s));
            }
        }
        Insert::Pair(a, b) => wrap_selection(&Shown::marked(a), &Shown::marked(b)),
        Insert::Before(s) => wrap_selection(&Shown::marked(s), &Shown::default()),
        Insert::EachWord(s) => insert_each_word(&Shown::marked(s)),
        Insert::Setting(which) => {
            let s = app::with(|a| {
                let sc = &a.settings.shortcuts;
                match which {
                    Dynamic::Grade0 => Shown::marked(&sc.grade0),
                    Dynamic::Cbc => Shown::marked(&sc.cbc),
                    Dynamic::FlushRightLeader => Shown::marked(&sc.flush_right_leader),
                    Dynamic::NewPage => Shown::marked(&sc.new_page),
                    Dynamic::NewReferencePage => Shown::marked(&sc.new_ref_page),
                    Dynamic::TerminationSign => {
                        Shown::plain(if a.doc().is_some_and(|d| d.kind == DocKind::Braille) { ",'" } else { "&@" })
                    }
                    Dynamic::HardSpace => Shown::plain("\u{a0}"),
                }
            });
            if replace() {
                put(&s);
            }
        }
    }
}

/// Layout, Picture, Add (spec 39 section 1.3): a picture file (title 3120, the braille graphics types then All
/// Files); .bpx refused with BrailleCraft's own message; an ordinary image made into dots first (image_picture.rs, plan
/// line D18); with a selection, question 1012 first. Each picture of the file goes in at the caret as one [gd~] code with the description asked for (BrailleCraft's
/// addition, so a screen reader and the status line can give it). A file with no picture shows 2682 (BrailleCraft's
/// choice: the program this follows says nothing).
fn add_picture() {
    let f = crate::dlg::over();
    let dialog = FileDialog::builder(&f)
        .with_message(&tr(bc_core::picture::TITLE))
        .with_wildcard(&tr_file_types(&format!("{}|*.bpx;*.brg;*.sig;*.vim|{}|{}|All Files (*.*)|*", bc_core::picture::FILTER_NAME, bc_core::picture::IMAGE_FILTER_NAME, bc_core::picture::IMAGE_FILTER)))
        .with_style(FileDialogStyle::Open | FileDialogStyle::FileMustExist)
        .build();
    let path = (dialog.show_modal() == wxdragon::id::ID_OK).then(|| dialog.get_path()).flatten();
    dialog.destroy();
    let Some(path) = path else { return };
    let Ok(bytes) = std::fs::read(&path) else {
        message(&unable_to_open(Path::new(&path)));
        return;
    };
    let pictures = if bc_core::picture::is_image(&bytes) {
        let page = app::with(|a| a.doc().map(|d| (if d.kind == DocKind::Braille { (d.cells, d.lines) } else { d.emb_page }, d.embosser.clone())));
        let Some(made) = page.and_then(|(page, setup)| crate::image_picture::dialog(&bytes, page, &setup)) else { return };
        vec![made]
    } else if let Some(m) = bc_core::picture::refusal(&path) {
        message(&m);
        return;
    } else {
        bc_core::picture::read_picture_file(&bytes)
    };
    if pictures.is_empty() {
        message(bc_core::picture::NO_PICTURES);
        return;
    }
    let selected = app::with(|a| a.doc().is_some_and(|d| {
        let (from, to) = d.selection();
        from != to
    }));
    if selected && !yes_no(bc_core::picture::REPLACE_QUESTION) {
        return;
    }
    let stem = Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(alt) = crate::dlg::ask_text(&f, bc_core::picture::DESCRIBE, &stem, 1000) else { return };
    let alt: String = alt.chars().filter(|c| !matches!(c, '\u{1c}' | '\u{1f}' | '\n')).collect();
    let mut put = Shown::default();
    for mut p in pictures {
        p.alt = alt.clone();
        put.push(&p.shown());
    }
    insert_shown(&put);
    // The caret goes back before the picture, where the Align items work on it.
    let n = put.text.chars().count();
    app::with(|a| {
        if let Some(i) = a.active {
            let at = a.docs[i].caret().saturating_sub(n);
            a.docs[i].ed.set_caret(at);
            documents::caret_moved(a, i);
        }
    });
}

/// Layout, Picture, Align (2503 to 2505) and dot resolution (2507 to 2511) on the [gd~] picture at the caret: its
/// alignment character or resolution name changed; nothing elsewhere. The caret stays before the code.
fn picture_item(id: i32) {
    app::with(|a| {
        let Some(i) = a.active else { return };
        let at = a.docs[i].caret();
        let Some(code) = a.docs[i].ed.doc.code_at(at) else { return };
        let new = if id <= 2505 { bc_core::picture::align_command(&code, id) } else { bc_core::picture::resolution_command(&code, id) };
        let Some(new) = new else { return };
        let end = at + code.chars().count() + 2;
        let put = Shown::from_running(&format!("\u{1c}{new}\u{1f}"));
        a.edit_by(i, move |e| {
            let removed = e.replace(at, end, &put);
            e.set_caret(at);
            removed
        });
        a.update_status();
    });
}

// ------------------------------------------------------------------ the command table

/// Runs the command with this id. `checked` is the new state of a check item.
pub fn run(id: i32, checked: bool) {
    crate::crash::command(id);
    if (crate::menu::DOCUMENT_BASE..crate::menu::DOCUMENT_BASE + 100).contains(&id) {
        documents::bring_to_front((id - crate::menu::DOCUMENT_BASE) as usize);
        return;
    }
    // Menu commands wait while one is running (its dialog is modal).
    if app::with(|a| std::mem::replace(&mut a.busy, true)) {
        return;
    }
    let has_doc = app::with(|a| {
        a.command_step(true);
        a.active.is_some()
    });
    match id {
        1101 => file_new(),
        1102 => open_file(),
        crate::recent::FIRST_ID..=1120 => open_recent((id - crate::recent::FIRST_ID) as usize),
        1103 => close_document(None),
        // An autosave pass after Save, and after Save As that leaves the document unchanged (autosave.rs).
        1105 if has_doc => {
            save(None, false);
            crate::autosave::pass();
        }
        1106 if has_doc => {
            save(None, true);
            if app::with(|a| a.doc().is_some_and(|d| !d.dirty)) {
                crate::autosave::pass();
            }
        }
        1107 if has_doc => crate::ebraille::save_ebraille(),
        1109 => translate_document(),
        1111 => print(),
        1112 => emboss(),
        1114 => exit_program(),

        1201..=1207 => edit_standard(id),
        1209 => toggle_highlight(),
        1211 => change_case(),
        1213 => insert_file(),
        1215 => goto_position(),
        1216 => find(false),
        1217 => find(true),
        1218 => replace(),
        1220 if has_doc => crate::spelling::spell_check(),
        1221 if has_doc => crate::spelling::find_misspelling(),

        1301 => {
            // View, Full-Page: refused with message 2634 when the editing area would not hold one row at the size
            // Full-Page gives (or goes back to); the menu mark is put back.
            let fits = app::with(|a| {
                a.active.is_none_or(|i| a.row_fits(i, &app::View { full_page: checked, ..a.docs[i].view }, 0))
            });
            if fits {
                set_view(|v| v.full_page = checked);
            } else {
                app::with(|a| a.apply_view());
                message(TOO_SMALL_FOR_FONT);
            }
        }
        1303 => set_font(ViewFont::Print),
        1304 => set_font(ViewFont::Braille),
        1305 => set_font(ViewFont::SimBraille),
        1307 => six_key(checked),
        1309 => {
            // View, Codes (Alt+F3): the coded view or the formatted view (spec 27 2b and 2c); refused with message
            // 2634 when the editing area would not hold one row in the other view's font.
            let fits = app::with(|a| {
                a.active.is_none_or(|i| {
                    let view = app::View { codes: checked, ..a.docs[i].view };
                    a.row_fits(i, &view, 0)
                })
            });
            if !fits {
                app::with(|a| a.apply_view());
                message(TOO_SMALL_FOR_FONT);
            } else {
                app::with(|a| {
                    if let Some(i) = a.active {
                        a.set_view_codes(i, checked);
                    }
                    a.apply_view();
                });
                // The Cursor Locator after a switch of view, when Global, View Preferences asks for it.
                if app::with(|a| a.settings.view_prefs.locator_on_view_switch) {
                    if let Some(key) = app::with(|a| a.doc().map(|d| d.key)) {
                        wxdragon::call_after(Box::new(move || documents::show_cursor_locator(key)));
                    }
                }
            }
        }
        1310 => {
            // View, Translated Line: turning it on is refused with message 2636 when the editing area, less the
            // translated line, would not hold one row; turning it off is never refused.
            let fits = !checked
                || app::with(|a| {
                    a.active.is_none_or(|i| {
                        let extra = a.docs[i].line.get_best_size().height;
                        a.row_fits(i, &a.docs[i].view, extra)
                    })
                });
            if fits {
                set_view(|v| v.translated = checked);
            } else {
                app::with(|a| a.apply_view());
                message(TOO_SMALL_FOR_LINE);
            }
        }

        1401 => apply_style(),
        1402 => apply_last_style(),
        1403 => style_level(1),
        1404 => style_level(-1),
        1406 => join_styles(),
        1407 => join_lines(),
        1409 => set_page_number(),
        1410 => header_footer(&HEADER),
        1411 => header_footer(&FOOTER),
        1413 => table_of_contents(),
        1416 => code_list(),
        1910 if has_doc => new_paragraph(),
        1701..=2404 if has_doc => insert_code(id),
        2501 if has_doc => add_picture(),
        2503..=2505 | 2507..=2511 if has_doc => picture_item(id),

        1501 | 1503 if has_doc => table_command(),

        2601 => embosser_setup(false),
        2602 => printer_setup(false),
        2604 => page_numbering(),
        2701..=2705 => set_region(TableList::region_bit((id - 2701) as usize)),
        2706 => set_region(bc_core::table_list::ALL_REGIONS),
        9000..=9399 => choose_language((id - crate::menu::LANGUAGE_BASE) as usize),
        _ if (crate::menu::COURSE_BASE..crate::menu::COURSE_BASE + crate::menu::COURSE_MAX as i32).contains(&id) => {
            choose_learning_step((id - crate::menu::COURSE_BASE) as usize)
        }
        2801 => set_grade("[g1l]"),
        2802 => set_grade("[g2u]"),
        2901..=2905 => set_hyphen(id),
        2606 if has_doc => crate::ebraille::metadata_dialog(),
        2608 => add_style(),
        2609 => modify_style(),
        2610 => delete_style(),
        2612 => create_template(),
        2613 => delete_template(),

        3101 => {
            if global_setup_allowed(bc_core::printer_setup::GLOBAL_EMBOSSER_WARNING) {
                embosser_setup(true);
            }
        }
        3102 => {
            if global_setup_allowed(bc_core::printer_setup::GLOBAL_PRINTER_WARNING) {
                printer_setup(true);
            }
        }
        3104 => file_locations(),
        3105 => default_views(),
        3106 => internationalization(),
        3107 => global_fonts(),
        3108 => view_preferences(),
        3109 => shortcut_preferences(),
        3111 => {
            let d = open_dialog(1023, None);
            let ok = d.show() == 1;
            d.destroy();
            if ok {
                settings_store::reset_notifications();
            }
        }
        3113 => {
            kept_settings_dialog(1037, KEPT_IMPORT_OPTIONS, |d| {
                d.set_own_items(7, HYPERLINK_ITEMS, Some(2));
                d.set_own_items(23, UNKNOWN_ITEMS, Some(0));
            }, hyperlink_samples);
        }
        3114 => kept_settings_dialog(1035, KEPT_WORDPERFECT, indent_unit, |_| ()),
        3115 => {
            kept_settings_dialog(1036, KEPT_WORD, |d| {
                d.set_own_items(10, PRINT_PAGE_ITEMS, Some(0));
                for combo in [20, 23, 26, 29, 32, 35] {
                    d.set_own_items(combo, TYPEFORM_KINDS, Some(0));
                    if let Some(c) = d.win(combo).and_then(|w| w.as_widget::<Choice>()) {
                        let here = Dlg { id: d.id, dialog: d.dialog, page: d.page };
                        c.on_selection_changed(move |_| typeform_enabling(&here, combo));
                    }
                }
            }, |_| ());
        }
        3110 => crate::python_options::dialog(),
        id if (crate::macros::FIRST_ID + 1..=crate::macros::LAST_ID).contains(&id) => crate::macros::run(id),
        3116 => {
            crate::pdf_options::dialog();
        }
        3117 => formatted_braille_importer(),
        3118 => crate::slide_options::dialog(),
        3119 => crate::music_options::dialog(),

        3202 => crate::help::show(bc_core::help_map::HOME, crate::help::Tab::Contents),
        3204 => crate::help::translate(),
        3205 => crate::help::show(bc_core::help_map::HOME, crate::help::Tab::Favorites),
        3206 => crate::help::show(bc_core::help_map::WHATS_NEW, crate::help::Tab::Contents),
        3210 => crate::update_check::check(true),
        // BrailleCraft's own: Global, MCP Server (control.rs).
        crate::control::COMMAND_ID => crate::control::dialog(),
        3211 => about(),
        _ => {}
    }
    app::with(|a| {
        a.command_step(false);
        a.busy = false;
        a.refresh_menus();
        a.update_status();
    });
}

// ------------------------------------------------------------------ File

/// What File, New shows: the templates in alphabetical order, less the hidden ones (unless Show Hidden Templates is
/// checked) and those of other regions (Select Region...); the default template is selected.
struct NewDialogState {
    ids: TemplateIds,
    hidden: Vec<String>,
    default: String,
    show_hidden: bool,
    region: u32,
    /// The names listed now, and the ones chosen: the template list takes several, which Hide Template and Show
    /// Template Always act on together.
    names: Vec<String>,
    chosen: Vec<String>,
    /// Whether the rest of the dialog lets OK be pressed.
    ready: bool,
}

impl NewDialogState {
    /// The template chosen, when exactly one is.
    fn current(&self) -> Option<String> {
        match &self.chosen[..] {
            [one] => Some(one.clone()),
            _ => None,
        }
    }
}

/// The template controls of a dialog: File, New (1017) and the import dialog (1043) have the same ones.
#[derive(Clone, Copy)]
struct TemplateIds {
    list: i32,
    default: i32,
    hide: i32,
    show: i32,
    region: i32,
    show_hidden: i32,
}

const NEW_TEMPLATES: TemplateIds = TemplateIds { list: 10, default: 11, hide: 12, show: 13, region: 14, show_hidden: 15 };
const IMPORT_TEMPLATES: TemplateIds = TemplateIds { list: 7, default: 8, hide: 9, show: 10, region: 11, show_hidden: 12 };

const REGION_NAMES: [&str; 6] = [bc_core::mark!("Western Hemisphere"), bc_core::mark!("Europe"), bc_core::mark!("Asia"), bc_core::mark!("Africa"), bc_core::mark!("Pacific"), bc_core::mark!("All Regions/All Languages")];

fn region_of(i: usize) -> u32 {
    if i >= 5 {
        bc_core::table_list::ALL_REGIONS
    } else {
        TableList::region_bit(i)
    }
}

/// The templates listed: a template whose tables are in the table list belongs to that language's regions; one
/// whose tables are not listed is shown in every region. Show Hidden Templates shows the hidden ones and those of
/// the other regions.
fn new_dialog_names(s: &NewDialogState) -> Vec<String> {
    let names = translation::with_templates(|t| t.map(|t| t.names_sorted()).unwrap_or_default());
    names
        .into_iter()
        .filter(|n| s.show_hidden || !s.hidden.contains(n))
        .filter(|n| {
            if s.show_hidden {
                return true;
            }
            let Some(tables) = translation::template_tables(n) else { return true };
            translation::with_list(|l| l.entry_for(&tables).map_or(true, |(i, _)| l.entries[i].regions & s.region != 0))
        })
        .collect()
}

/// Fills the list and chooses `keep`, else the default template; none when neither is listed.
fn fill_new_dialog(d: &Dlg, s: &mut NewDialogState, keep: Option<String>) {
    let names = new_dialog_names(s);
    let items: Vec<&str> = names.iter().map(String::as_str).collect();
    let at = |want: &str| names.iter().position(|n| n.eq_ignore_ascii_case(want));
    let sel = keep.as_deref().and_then(at).or_else(|| at(&s.default));
    d.set_items(s.ids.list, &items, sel.map(|i| i as u32));
    s.chosen = sel.map(|i| names[i].clone()).into_iter().collect();
    s.names = names;
    update_template_buttons(d, s);
}

/// OK and Make Default need exactly one template. Hide Template and Show Template Always share a place: the second
/// shows when every chosen template is a hidden one.
fn update_template_buttons(d: &Dlg, s: &NewDialogState) {
    let one = s.chosen.len() == 1;
    d.enable(1, one && s.ready);
    d.enable(s.ids.default, one);
    let hidden = !s.chosen.is_empty() && s.chosen.iter().all(|n| s.hidden.contains(n));
    if let Some(w) = d.win(s.ids.hide) {
        w.show(!hidden);
        w.enable(!s.chosen.is_empty());
    }
    if let Some(w) = d.win(s.ids.show) {
        w.show(hidden);
    }
}

/// The template list of a dialog and its buttons (make default, hide, show always, region, show hidden), as File, New
/// has them; what the list shows and the templates chosen in it. The hidden templates, the region and Show Hidden
/// Templates are kept, for both dialogs and later runs.
fn template_chooser(d: &Dlg, ids: TemplateIds) -> std::rc::Rc<std::cell::RefCell<NewDialogState>> {
    use std::cell::RefCell;
    use std::rc::Rc;
    let state = Rc::new(RefCell::new(NewDialogState {
        ids,
        hidden: settings_store::load_hidden_templates(),
        default: translation::default_template(),
        show_hidden: settings_store::load_show_all_templates(),
        region: settings_store::load_template_region().map_or(bc_core::table_list::ALL_REGIONS, region_of),
        names: Vec::new(),
        chosen: Vec::new(),
        ready: true,
    }));
    d.set_checked(ids.show_hidden, state.borrow().show_hidden);
    fill_new_dialog(d, &mut state.borrow_mut(), None);
    let copy = |d: &Dlg| Dlg { id: d.id, dialog: d.dialog, page: d.page };

    let (dc, st) = (copy(&d), state.clone());
    d.on_button(ids.default, move || {
        let Some(name) = st.borrow().current() else { return };
        if st.borrow().hidden.contains(&name) {
            message("This template is normally hidden, so it cannot be made the default.  You must first use the \"Show Template Always\" button.");
            return;
        }
        settings_store::save_default_template(&name);
        st.borrow_mut().default = name.clone();
        fill_new_dialog(&dc, &mut st.borrow_mut(), Some(name));
    });
    let (dc, st) = (copy(&d), state.clone());
    d.on_button(ids.hide, move || {
        let chosen = st.borrow().chosen.clone();
        if chosen.len() == 1 && st.borrow().default == chosen[0] {
            message("This is the default template.  It cannot be hidden unless you first choose another default.");
            return;
        }
        let mut s = st.borrow_mut();
        for name in chosen {
            if name != s.default && !s.hidden.contains(&name) {
                s.hidden.push(name);
            }
        }
        settings_store::save_hidden_templates(&s.hidden);
        // The hidden ones leave the list, and the default is chosen; while hidden ones are shown nothing moves.
        if s.show_hidden {
            update_template_buttons(&dc, &s);
        } else {
            fill_new_dialog(&dc, &mut s, None);
        }
    });
    let (dc, st) = (copy(&d), state.clone());
    d.on_button(ids.show, move || {
        let mut s = st.borrow_mut();
        let chosen = s.chosen.clone();
        s.hidden.retain(|n| !chosen.contains(n));
        settings_store::save_hidden_templates(&s.hidden);
        update_template_buttons(&dc, &s);
    });
    let (dc, st) = (copy(&d), state.clone());
    d.on_button(ids.region, move || {
        let current = (0..REGION_NAMES.len()).position(|i| region_of(i) == st.borrow().region);
        let r = open_dialog(1018, None);
        r.set_own_items(7, &REGION_NAMES, current.map(|i| i as u32));
        let ok = r.show() == 1;
        let chosen = r.selection(7);
        r.destroy();
        if let (true, Some(i)) = (ok, chosen) {
            settings_store::save_template_region(i as usize);
            st.borrow_mut().region = region_of(i as usize);
            let keep = st.borrow().current();
            fill_new_dialog(&dc, &mut st.borrow_mut(), keep);
        }
    });
    if let Some(c) = d.win(ids.show_hidden).and_then(|w| w.as_widget::<CheckBox>()) {
        let (dc, st) = (copy(&d), state.clone());
        c.on_toggled(move |e| {
            st.borrow_mut().show_hidden = e.is_checked();
            settings_store::save_show_all_templates(e.is_checked());
            let keep = st.borrow().current();
            fill_new_dialog(&dc, &mut st.borrow_mut(), keep);
        });
    }
    if let Some(l) = d.win(ids.list).and_then(|w| w.as_widget::<ListBox>()) {
        let (dc, st) = (copy(&d), state.clone());
        l.on_selection_changed(move |_| {
            // Filling the list can report a choice while the list is being filled.
            let Ok(mut s) = st.try_borrow_mut() else { return };
            s.chosen = (0..s.names.len()).filter(|i| dc.is_selected(ids.list, *i as u32)).map(|i| s.names[i].clone()).collect();
            update_template_buttons(&dc, &s);
        });
    }
    state
}

/// Document `key` takes template `name`'s tables, styles and page numbering.
pub(crate) fn apply_template(key: u64, name: &str) {
    let tables = translation::template_tables(name);
    let styles = translation::template_style_list(name);
    let numbers = translation::template_page_numbers(name);
    let contents = translation::template_contents(name);
    let hyphen = app::Hyphen::from_code(translation::template_hyphenation(name));
    let mut undefined_setup = None;
    app::with(|a| {
        let global_page = (a.settings.printer.lines, a.settings.printer.chars);
        if let Some(i) = a.index_of(key) {
            if let Some(t) = tables {
                a.docs[i].tables = t;
            }
            a.docs[i].hyphen = hyphen;
            a.docs[i].styles = styles;
            a.docs[i].page_numbers = numbers;
            a.docs[i].template = name.to_string();
            a.docs[i].last_line_key.clear();
            // The template's Contents* settings (B14), and the text and codes a template made with them holds.
            if let Some((number, own, document)) = contents {
                let s = &mut a.docs[i].file_settings;
                bc_core::toc::put_settings(s, number, Some(&own));
                s[84..86].copy_from_slice(&(own.page_numbers.clamp(0, 2) as u16).to_be_bytes());
                // A template made with its setups or text: they are the document's. Text already in the document (a file
                // imported with this template) stays.
                if let Some(doc) = document {
                    undefined_setup = take_setups(&mut a.docs[i], &doc, global_page);
                    if a.docs[i].ed.doc.text.is_empty() && !doc.text.is_empty() {
                        a.docs[i].set_shown(&Shown::from_running(&doc.text));
                    }
                }
            }
        }
        a.refresh_menus();
    });
    if let Some(text) = undefined_setup {
        message(&text);
    }
}

fn file_new() {
    let d = open_dialog(1017, None);
    d.set_radio(&[7, 8], 0);
    let state = template_chooser(&d, NEW_TEMPLATES);
    let ok = d.show() == 1;
    let braille = d.radio(&[7, 8]) == Some(1);
    let template = state.borrow().current();
    d.destroy();
    if ok {
        let key = documents::new_document(if braille { DocKind::Braille } else { DocKind::Print }, None, &Shown::default());
        if let Some(name) = template {
            apply_template(key, &name);
        }
    }
}

/// The file dialog of File, Open (`insert` false) and Edit, Insert File (`insert` true), with the
/// type lists in a set order, the last (All Files) chosen; the type does not limit what opens, the file's content
/// decides. The original's types come first in its order (FUN_008591d0: strings 3006, 3048, 2998, 3008, 3010 for
/// Open; 3006, 3048, 3000, 2996, 3008, 3010 for Insert File; 3012 All Files last). BrailleCraft's additions follow,
/// before All Files: the other kinds it imports, in the original's import kind order (HTML 8, DAISY 9, LaTeX 10,
/// Excel 0xc, OpenDocument 0xd, Pages 0xe, Hangul 0x10; spec 04c), then PEF, MusicXML, Markdown, RTF, EPUB and eBraille. The dialog starts in Global,
/// File Locations' open folder (AutoSave, openPath) when one is set and it exists, else where the system's file
/// dialog starts; the folder opened from is not kept. The name box starts empty: every caller of the original's
/// Open dialog hands it a file spec whose name is empty (case 0x44e L921182-921183, FUN_0083a960 L963064,
/// FUN_00861c00 L986936), the name SetFileName gets (L809763).
fn pick_file(insert: bool) -> Option<std::path::PathBuf> {
    const DOCUMENTS: &str = bc_core::mark!("BrailleCraft Files (*.dxp; *.dxb)|*.dxp;*.dxb");
    const BRF: &str = bc_core::mark!("Formatted Braille Files (*.brf; *.brl)|*.brf;*.brl");
    const PDF: &str = bc_core::mark!("Portable Document Format (*.pdf)|*.pdf");
    const GRAPHICS: &str = bc_core::mark!("Braille Graphics Files (*.bpx; *.brg; *.sig; *.vim)|*.bpx;*.brg;*.sig;*.vim");
    const MUSIC: &str = bc_core::mark!("Music Files (*.lim; *.mid; *.mus)|*.lim;*.mid;*.mus");
    const WORD: &str = bc_core::mark!("Word Documents (*.doc; *.docx)|*.doc;*.docx");
    const WORDPERFECT: &str = bc_core::mark!("WordPerfect Files (*.wp; *.wpd; *.wp5; *.wp6)|*.wp;*.wpd;*.wp5;*.wp6");
    const HTML: &str = bc_core::mark!("HTML Files (*.htm; *.html)|*.htm;*.html");
    const DAISY: &str = bc_core::mark!("DAISY and NIMAS Files (*.xml)|*.xml");
    const LATEX: &str = bc_core::mark!("LaTeX Files (*.tex)|*.tex");
    const EXCEL: &str = bc_core::mark!("Excel Workbooks (*.xlsx; *.xls; *.xlsb)|*.xlsx;*.xls;*.xlsb");
    const SPREADSHEET: &str = bc_core::mark!("OpenDocument Spreadsheets (*.ods)|*.ods");
    const SEPARATED: &str = bc_core::mark!("CSV and TSV Files (*.csv; *.tsv; *.tab)|*.csv;*.tsv;*.tab");
    const OPENDOCUMENT: &str = bc_core::mark!("OpenDocument Text (*.odt)|*.odt");
    const PAGES: &str = bc_core::mark!("Pages Documents (*.pages)|*.pages");
    const HANGUL: &str = bc_core::mark!("Hangul Documents (*.hwp)|*.hwp");
    const MUSICXML: &str = bc_core::mark!("MusicXML Scores (*.musicxml; *.mxl; *.xml)|*.musicxml;*.mxl;*.xml");
    const PEF: &str = bc_core::mark!("PEF Files (*.pef)|*.pef");
    const MARKDOWN: &str = bc_core::mark!("Markdown Files (*.md; *.markdown)|*.md;*.markdown");
    const RTF: &str = bc_core::mark!("Rich Text Format (*.rtf)|*.rtf");
    const EPUB: &str = bc_core::mark!("EPUB Books (*.epub)|*.epub");
    const PPTX: &str = bc_core::mark!("PowerPoint Presentations (*.pptx)|*.pptx");
    const INDESIGN: &str = bc_core::mark!("InDesign Documents (*.idml; *.indd; *.indt)|*.idml;*.indd;*.indt");
    const PICTURES: &str = bc_core::mark!("Pictures (*.png; *.jpg; *.jpeg; *.tif; *.tiff; *.gif; *.bmp)|*.png;*.jpg;*.jpeg;*.tif;*.tiff;*.gif;*.bmp");
    const EBRAILLE: &str = bc_core::mark!("eBraille Files (*.ebrl)|*.ebrl");
    const BRAILLEBLASTER: &str = bc_core::mark!("BrailleBlaster Files (*.bbx; *.bbz)|*.bbx;*.bbz");
    const EBOOKS: &str = bc_core::mark!("Kindle and FictionBook Files (*.mobi; *.azw; *.azw3; *.prc; *.fb2; *.fbz)|*.mobi;*.azw;*.azw3;*.prc;*.fb2;*.fbz");
    const MATHS: &str = bc_core::mark!("MathML and AsciiMath Files (*.mml; *.mathml; *.asciimath; *.amath)|*.mml;*.mathml;*.asciimath;*.amath");
    const TEI_DOCBOOK: &str = bc_core::mark!("TEI and DocBook Files (*.xml; *.tei; *.docbook; *.dbk)|*.xml;*.tei;*.docbook;*.dbk");
    const SCRIBUS: &str = bc_core::mark!("Scribus Documents (*.sla; *.sla.gz)|*.sla;*.sla.gz");
    const ASCIIDOC: &str = bc_core::mark!("AsciiDoc Files (*.adoc; *.asciidoc)|*.adoc;*.asciidoc");
    const RST: &str = "reStructuredText Files (*.rst; *.rest)|*.rst;*.rest";
    const ALL: &str = bc_core::mark!("All Files (*.*)|*");
    let (title, types): (&str, &[&str]) = if insert {
        (
            bc_core::mark!("Select file to insert\u{2026}"),
            &[DOCUMENTS, BRF, GRAPHICS, MUSIC, WORD, WORDPERFECT, HTML, DAISY, LATEX, EXCEL, SPREADSHEET, SEPARATED, OPENDOCUMENT, PAGES, HANGUL, PEF, MUSICXML, MARKDOWN, RTF, EPUB, EBOOKS, PPTX, INDESIGN, PICTURES, EBRAILLE, BRAILLEBLASTER, MATHS, TEI_DOCBOOK, SCRIBUS, ASCIIDOC, RST, ALL],
        )
    } else {
        (bc_core::mark!("Open"), &[DOCUMENTS, BRF, PDF, WORD, WORDPERFECT, HTML, DAISY, LATEX, EXCEL, SPREADSHEET, SEPARATED, OPENDOCUMENT, PAGES, HANGUL, PEF, MUSICXML, MARKDOWN, RTF, EPUB, EBOOKS, PPTX, INDESIGN, PICTURES, EBRAILLE, BRAILLEBLASTER, MATHS, TEI_DOCBOOK, SCRIBUS, ASCIIDOC, RST, ALL])
    };
    let folder = Some(settings_store::get_folder("AutoSave", "openPath", "")).filter(|f| !f.is_empty() && Path::new(f).is_dir());
    let f = crate::dlg::over();
    let mut builder = FileDialog::builder(&f)
        .with_message(&tr(title))
        .with_wildcard(&tr_file_types(&types.join("|")))
        .with_style(FileDialogStyle::Open | FileDialogStyle::FileMustExist);
    if let Some(folder) = &folder {
        builder = builder.with_default_dir(folder);
    }
    let dialog = builder.build();
    dialog.set_filter_index(types.len() as i32 - 1);
    if dialog.show_modal() != wxdragon::id::ID_OK {
        return None;
    }
    dialog.get_path().map(Into::into)
}

/// Document `d` takes the embosser setup, the page layout and the Printer Setup page of a document file (its own, or
/// the template it is made with). Answers message 2358 when the embosser setup it names is no longer kept.
fn take_setups(d: &mut app::Doc, doc: &bc_core::dxfile::DxDocument, global_page: (u32, u32)) -> Option<String> {
    let mut undefined: Option<String> = None;
    // The document's own embosser setup, by name, as the file keeps it; a setup no longer kept gives message
    // 2358 after the open and leaves the name empty (spec 25 10.1, audit print-emboss E16).
    if !doc.embosser.is_empty() {
        if crate::embosser::load_setup(&doc.embosser).is_some() {
            d.embosser = doc.embosser.clone();
        } else {
            let form = doc.layout.as_ref().map(|l| crate::embosser::form_name(&l.form)).unwrap_or_default();
            let (lines, cells) = doc.layout.as_ref().map_or((d.lines, d.cells), |l| (u32::from(l.lines), u32::from(l.cells)));
            undefined = Some(bc_core::tr!(
                "This document is set to use paper size \"{form}\" on an undefined embosser (\"{}\").  You must fix this in the \"Document: Embosser Settings\" dialogue before embossing the document; you should choose an embosser and paper size capable of fitting {lines} lines of {cells} cells to avoid reformatting the document.",
                doc.embosser, form, lines, cells
            ));
        }
    }
    // Its embosser page layout, when the file holds one (spec 25 section 10); cells and lines are taken by a
    // braille document, as Document, Embosser Setup sets them.
    if let Some(l) = &doc.layout {
        d.layout = crate::embosser::Layout {
            form: l.form.clone(),
            top_margin: u32::from(l.top_margin),
            binding: u32::from(l.binding),
            interpoint: l.interpoint,
            banner: l.banner != 0,
            interline: u32::from(l.interline),
            double_size: l.double_size != 0,
        };
        if d.kind == DocKind::Braille {
            d.cells = u32::from(l.cells);
            d.lines = u32::from(l.lines);
        } else {
            d.emb_page = (u32::from(l.cells), u32::from(l.lines));
        }
    }
    // The document's own Printer Setup page (settings +129 and +131), the Global, Printer Setup page size
    // when the file holds none (spec A16.4 unknown 6). A print document is laid out on it; a braille document
    // keeps it for Document, Printer Setup and its file (spec A16.2).
    let (l, c) = bc_core::dxfile::print_page_or(doc.print_page, global_page);
    d.print_page_own = doc.print_page.0 != 0 && doc.print_page.1 != 0;
    if d.kind == DocKind::Braille {
        d.print_page = (l, c);
    } else {
        d.lines = l;
        d.cells = c;
    }
    undefined
}

/// A .dxp (print) or .dxb (braille) document; its key.
pub(crate) fn open_dx_document(path: &Path) -> Option<u64> {
    let Ok(bytes) = std::fs::read(path) else {
        message(&unable_to_open(path));
        return None;
    };
    let mut doc = match bc_core::dxfile::read(&bytes) {
        Ok(d) => d,
        Err(e) => {
            message(&e.to_string());
            return None;
        }
    };
    let older = doc.take_newer_tables();
    let braille = doc.kind == bc_core::DocumentKind::Braille;
    // The file's codes are codes and its brackets text. Braille is stored in North American ASCII braille; it is
    // shown in the encoding chosen in Internationalization.
    let shown = Shown::from_running(&doc.text);
    let shown = if braille {
        let to = app::with(|a| a.encoding());
        translation::convert_braille(&shown, encodings::find(encodings::DEFAULT), to)
    } else {
        shown
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let key = documents::new_document(if braille { DocKind::Braille } else { DocKind::Print }, name, &shown);
    let mut undefined_setup: Option<String> = None;
    app::with(|a| {
        let global_page = (a.settings.printer.lines, a.settings.printer.chars);
        if let Some(i) = a.index_of(key) {
            let d = &mut a.docs[i];
            d.dirty = false;
            d.saved = true;
            // Read from a document file: File, Save writes it here again (spec A15.10).
            d.document_file = true;
            d.path = Some(path.to_path_buf());
            // The document's own styles, as loaded from the file (spec 05-B (c)).
            if !doc.styles.is_empty() {
                d.styles = styles_of(&doc);
            }
            d.file_styles = doc.styles.iter().map(|s| s.0.clone()).zip(doc.style_index.iter().copied()).collect();
            d.file_settings = doc.settings.clone();
            d.file_sections = doc.sections.clone();
            // The document's eBraille metadata, as the file keeps it.
            d.ebraille = doc.ebraille.as_deref().map(bc_core::ebraille::metadata_from_opf).unwrap_or_default();
            undefined_setup = take_setups(d, &doc, global_page);
            // The view it was saved in (coded or formatted view, view font, translated line, six-key entry) and its
            // caret are taken only for a file reopened from the recent documents list with a valid view font in it;
            // any other file opens in the Global, Default Views settings (which new_document gave it) with the caret
            // at the start (spec 27 section 9, unknown 6). The file opened leaves the list.
            let in_recent = crate::recent::contains(path);
            crate::recent::remove(path);
            let restore = bc_core::dxfile::restores_view(in_recent, doc.view_font);
            if restore {
                d.view.translated = doc.translated_line;
                // Six-key entry is kept in the file for both kinds of document.
                d.view.six_key = doc.six_key;
                d.view.codes = doc.coded_view;
                d.ed.set_view(doc.coded_view);
                match bc_core::dxfile::view_font_id(doc.view_font) {
                    Some(1201) => d.view.font = app::ViewFont::Print,
                    Some(1202) => d.view.font = app::ViewFont::Braille,
                    Some(1203) => d.view.font = app::ViewFont::SimBraille,
                    _ => {}
                }
            }
            d.hyphen = app::Hyphen::from_code(doc.hyphenation);
            d.page_numbers = doc.page_numbering;
            // The caret where the document was saved (settings +22, spec 05 section A10), when the view is taken.
            let at = if restore { Shown::shown_place(&doc.text, doc.caret as usize) } else { 0 };
            d.select_doc(at, at);
            // A document read from its file is a saved one: its title loses "New".
            app::set_tab_title(&d.page, &d.full_name());
            // The document's own tables, kept as the file names them; only a
            // name the file leaves empty takes a new document's table. A table the shipped set does not have stays
            // named, and translating with it says so.
            let defaults = translation::DEFAULT_TABLES;
            d.tables = std::array::from_fn(|k| {
                let name = doc.tables[k].trim().to_lowercase();
                if name.is_empty() { defaults[k].to_string() } else { name }
            });
            // The first one's own companions, whatever the file names beside it.
            if let Some(tables) = translation::with_list(|l| l.settled(&d.tables)) {
                d.tables = tables;
            }
        }
        a.apply_view();
        a.set_title();
    });
    if older {
        message(bc_core::dxfile::OLDER_TABLE_NOTICE);
    }
    if let Some(text) = undefined_setup {
        message(&text);
    }
    if bc_core::music::holds_music(&doc.text) {
        music_notice(false);
    }
    Some(key)
}

fn open_file() {
    let Some(path) = pick_file(false) else { return };
    if let Some(key) = open_path_asking(&path, true) {
        locator_after_open(key);
    }
}

/// The Cursor Locator over a document just opened or translated, when Global, View Preferences asks for it; shown
/// once the new window is up and the dialog that opened it has gone.
fn locator_after_open(key: u64) {
    if app::with(|a| a.settings.view_prefs.locator_on_open) {
        wxdragon::call_after(Box::new(move || wxdragon::call_after(Box::new(move || documents::show_cursor_locator(key)))));
    }
}

/// A file's bytes; for a Pages folder bundle, the index it holds (xml_import::pages_bundle).
fn file_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    if path.is_dir() {
        return bc_core::xml_import::pages_bundle(path);
    }
    std::fs::read(path)
}

/// Opens a document file in a new document window, or imports any other file: its kind is found from its name and
/// content (bc_core::filekind), the import dialog asks for the template, the kind and the code page or braille
/// encoding (`ask`; not for the command line), and the file is read by that kind. Its key, or None when it could not
/// be opened (a message says why).
pub fn open_path(path: &Path) -> Option<u64> {
    open_path_asking(path, false)
}

pub fn open_path_asking(path: &Path, ask: bool) -> Option<u64> {
    let path = path.to_path_buf();
    let Ok(bytes) = file_bytes(&path) else {
        message(&unable_to_open(&path));
        return None;
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let detected = bc_core::filekind::detect(&name, &bytes);
    match detected {
        FileKind::Document => {
            let key = open_dx_document(&path)?;
            // File, Open: a document whose translation table BrailleCraft does not have is offered another.
            if ask {
                choose_missing_table();
            }
            return Some(key);
        }
        // BrailleCraft's own addition, with no import dialog.
        FileKind::Pef | FileKind::MusicXml => return open_finished(&path, detected),
        _ => {}
    }
    let choice = if ask { import_dialog(detected)? } else { ImportChoice::of(detected) };
    if ask && choice.kind == FileKind::Pdf && !crate::pdf_options::before_import() {
        return None;
    }
    let key = match choice.kind {
        FileKind::Pdf | FileKind::Picture => open_pdf(&path, choice.template.as_deref())?,
        kind => {
            let (shown, forced, metadata) = read_import(&with_parts(&path, kind, bytes), &choice)?;
            bc_core::memory::note("import");
            let doc_kind = if forced.unwrap_or(kind.is_braille()) { DocKind::Braille } else { DocKind::Print };
            let key = documents::new_document(doc_kind, Some(name), &shown);
            bc_core::memory::note("new document (laid out)");
            app::with(|a| {
                if let Some(i) = a.index_of(key) {
                    a.docs[i].dirty = false;
                    a.docs[i].path = Some(path.clone());
                    // A file read from disk is not a new document; Save still asks for a name and type, as its
                    // file is not a document file.
                    a.docs[i].saved = true;
                    // An EPUB book's title, authors and language, or an eBraille file's metadata, become the
                    // document's eBraille metadata.
                    if let Some(m) = metadata {
                        a.docs[i].ebraille = m;
                    }
                    app::set_tab_title(&a.docs[i].page, &a.docs[i].full_name());
                }
                a.set_title();
            });
            key
        }
    };
    if let Some(t) = &choice.template {
        apply_template(key, t);
    }
    Some(key)
}

/// Message 2428 for a file that cannot be read, with its full name (2426 when it has none).
fn unable_to_open(path: &Path) -> String {
    if path.as_os_str().is_empty() {
        bc_core::mark!("Unable to open file.").to_string()
    } else {
        bc_core::tr!("Unable to open file: {}", path.display())
    }
}

/// File, recent document `index` (items 1116 to 1120): opened as File, Open opens it.
fn open_recent(index: usize) {
    let Some(path) = crate::recent::entry(index) else { return };
    if let Some(key) = open_path_asking(&path, true) {
        locator_after_open(key);
    }
}

use bc_core::filekind::FileKind;
use bc_core::import_chain::Recipe;

/// What the import dialog chose: the kind of file, the template, and the code page or braille encoding read in.
struct ImportChoice {
    kind: FileKind,
    template: Option<String>,
    code_page: String,
    encoding: String,
}

impl ImportChoice {
    /// The choice when no dialog is shown: the kind found, the settings' code page and braille encoding.
    fn of(kind: FileKind) -> ImportChoice {
        ImportChoice { kind, template: None, code_page: import_code_page(), encoding: import_encoding() }
    }
}

/// The code page text files are imported in: the one last chosen in the import dialog, else the system's when it
/// is ISO-8859-1, ISO-8859-2, WINDOWS-1250 or WINDOWS-1252, else ISO-8859-1.
fn import_code_page() -> String {
    settings_store::load_code_page()
        .filter(|c| bc_core::codepages::NAMES.contains(&c.as_str()))
        .unwrap_or_else(|| bc_core::codepages::default_import(system_code_page()).to_string())
}

/// The braille encoding braille files are imported in: the one last chosen in the import dialog, else the one
/// braille is shown in.
fn import_encoding() -> String {
    settings_store::load_import_encoding()
        .filter(|id| encodings::all().iter().any(|e| e.id == *id))
        .unwrap_or_else(|| app::with(|a| a.settings.encoding.clone()))
}

/// The system's code page (Windows); other systems have none of the four.
fn system_code_page() -> Option<&'static str> {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetACP() -> u32;
        }
        // SAFETY: GetACP takes nothing and only returns a number.
        return match unsafe { GetACP() } {
            1250 => Some("WINDOWS-1250"),
            1252 => Some("WINDOWS-1252"),
            28591 => Some("ISO-8859-1"),
            28592 => Some("ISO-8859-2"),
            _ => None,
        };
    }
    #[allow(unreachable_code)]
    None
}

/// The import dialog (1043): the templates as File, New lists them, the import filters with the kind found chosen,
/// and the code page (text kinds) or braille encoding (braille kinds) to read the file in. None when cancelled.
fn import_dialog(kind: FileKind) -> Option<ImportChoice> {
    let d = open_dialog(1043, None);
    let state = template_chooser(&d, IMPORT_TEMPLATES);
    // A DAISY or NIMAS file is offered the template made for them when the default is a general BANA one.
    if kind == FileKind::Daisy && bc_core::templates::DAISY_FROM.contains(&state.borrow().default.as_str()) {
        fill_new_dialog(&d, &mut state.borrow_mut(), Some(bc_core::templates::DAISY.to_string()));
    }
    let filters = FileKind::filters();
    let names: Vec<&str> = filters.iter().map(|f| f.1).collect();
    let at = filters.iter().position(|f| f.0 == kind).unwrap_or(filters.len() - 1);
    d.set_own_items(14, &names, Some(at as u32));
    let code_pages: Vec<&str> = bc_core::codepages::NAMES.to_vec();
    let encodings: Vec<&str> = encodings::all().iter().map(|e| e.name.as_str()).collect();
    let code_page = import_code_page();
    let encoding = import_encoding();
    let encoding_at = encodings::all().iter().position(|e| e.id == encoding);
    let copy = |d: &Dlg| Dlg { id: d.id, dialog: d.dialog, page: d.page };
    // The code page or braille encoding box, by the filter chosen.
    let show_for = std::rc::Rc::new({
        let (d, code_pages, encodings, code_page) = (copy(&d), code_pages.clone(), encodings.clone(), code_page.clone());
        move |k: FileKind| {
            let (label, items, at): (&str, &[&str], Option<usize>) = if k.asks_code_page() {
                (bc_core::mark!("Code Page (Character Set):"), &code_pages, code_pages.iter().position(|c| *c == code_page))
            } else if k.asks_braille_encoding() {
                (bc_core::mark!("Braille Encoding:"), &encodings, encoding_at)
            } else {
                ("", &[], None)
            };
            d.set_text(15, &tr(label));
            d.set_items(16, items, at.map(|i| i as u32));
            for id in [15, 16] {
                if let Some(w) = d.win(id) {
                    w.show(!items.is_empty());
                }
            }
        }
    });
    // OK is off while the file is said to be of no kind that can be read.
    let ready = {
        let (d, state) = (copy(&d), state.clone());
        move |k: FileKind| {
            state.borrow_mut().ready = k != FileKind::Unsupported;
            update_template_buttons(&d, &state.borrow());
        }
    };
    show_for(kind);
    ready(kind);
    if let Some(l) = d.win(14).and_then(|w| w.as_widget::<ListBox>()) {
        let show_for = show_for.clone();
        l.on_selection_changed(move |e| {
            if let Some(f) = e.get_selection().and_then(|i| FileKind::filters().get(i as usize)) {
                show_for(f.0);
                ready(f.0);
            }
        });
    }
    let ok = d.show() == 1;
    let kind = d.chosen_in(14, &names).map_or(kind, |i| filters[i].0);
    let chosen_page = d.chosen_in(16, &code_pages);
    let chosen_encoding = d.chosen_in(16, &encodings);
    let template = state.borrow().current();
    d.destroy();
    if !ok {
        return None;
    }
    // Formatted braille read with interpretation may be laid out again: the notice, until it is turned off.
    if kind == FileKind::FormattedBraille && !settings_store::load_braide().preserve && !reformat_notice() {
        return None;
    }
    let mut choice = ImportChoice { kind, template, code_page, encoding };
    if kind.asks_code_page() {
        if let Some(i) = chosen_page {
            choice.code_page = code_pages[i].to_string();
            settings_store::save_code_page(&choice.code_page);
        }
    } else if kind.asks_braille_encoding() {
        if let Some(i) = chosen_encoding {
            choice.encoding = encodings::all()[i].id.clone();
            settings_store::save_import_encoding(&choice.encoding);
        }
    }
    Some(choice)
}

/// The notice that formatted braille may be reformatted (1054), with its "Do not show this message again" box, kept
/// under Mutable, BrailleReformatWarning. False when it is closed without OK.
fn reformat_notice() -> bool {
    once_notice("BrailleReformatWarning", bc_core::mark!("BrailleCraft may reformat your braille document. To avoid this, set the \"Read formatted braille without interpretation\" option in the Global: Formatted Braille Importer dialog."))
}

/// A notice (1054) with its "Do not show this message again" box, kept under Mutable by `key`
/// it. True on OK, or when OK was kept.
pub fn once_notice(key: &str, text: &str) -> bool {
    const SECTION: &str = "Mutable";
    if let Some(answer) = settings_store::kept_answer(SECTION, key) {
        return answer == 1;
    }
    let d = open_dialog(1054, Some("BrailleCraft"));
    d.set_text(5, &tr(text));
    let answer = d.show();
    let keep = d.checked(6);
    d.destroy();
    if keep {
        settings_store::keep_answer(SECTION, key, answer as u32);
    }
    answer == 1
}

/// Global, Printer Setup and Global, Embosser Setup first say that their changes do not affect the open document
/// (notice 1054 under the given Mutable name) and go on only on OK; with no document open they go straight on.
fn global_setup_allowed((key, text): (&str, &str)) -> bool {
    !app::with(|a| a.doc().is_some()) || once_notice(key, text)
}

/// The imported text as the editor shows it, with the kind the file asked for (import_chain::forced_kind).
fn shown_of(imported: &bc_core::import_chain::Imported) -> ReadImport {
    let mut running = bc_core::internal::decode(&imported.text);
    let forced = bc_core::import_chain::forced_kind(&mut running);
    (Shown::from_running(&running), forced, imported.metadata.clone())
}

/// What an import read: the text shown, the document kind the file asked for (None when it said nothing), and the
/// metadata the file carries for the document's eBraille metadata (an EPUB book's; None for the other kinds).
type ReadImport = (Shown, Option<bool>, Option<bc_core::ebraille::Metadata>);

/// The file's bytes, a LaTeX file's with the parts it reads from the files beside it; a message names the parts that
/// are not there.
fn with_parts(path: &Path, kind: FileKind, bytes: Vec<u8>) -> Vec<u8> {
    if kind != FileKind::Tex {
        return bytes;
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let (whole, missing) = bc_core::latex::joined(&bytes, &stem, &|name| bc_core::latex::beside(path, name));
    if let Some(m) = missing {
        message(&m);
    }
    whole
}

/// The file through its import chain (see `ReadImport`), as `choice` says to read it: text kinds in the chosen code page;
/// braille kinds in the chosen braille encoding, shown in the display encoding (a form feed between pages becomes a line
/// break).
fn read_import(bytes: &[u8], choice: &ImportChoice) -> Option<ReadImport> {
    // An unsupported file is refused with its message.
    if let Some(text) = bc_core::filekind::refusal(choice.kind) {
        message(&text);
        return None;
    }
    match choice.kind {
        // A PDF or a picture inserted with Edit, Insert File (File, Open goes through open_pdf): with the styles of the document
        // it goes into.
        FileKind::Pdf | FileKind::Picture => {
            if choice.kind == FileKind::Pdf && !crate::pdf_options::before_import() {
                return None;
            }
            let styles: Vec<String> = app::with(|a| a.doc().map(|d| d.styles.iter().map(|s| s.name.clone()).collect())).unwrap_or_default();
            match crate::ocr::import_pdf(bytes, &styles, &choice.template.clone().unwrap_or_else(translation::default_template)) {
                Ok(running) => Some((Shown::from_running(&running), Some(false), None)),
                Err(e) => {
                    message(&e);
                    None
                }
            }
        }
        // Coded and formatted text, coded and formatted braille and Orbit braille go through the import chain of their
        // kind.
        FileKind::CodedText | FileKind::FormattedText | FileKind::CodedBraille | FileKind::FormattedBraille | FileKind::PreUebBraille | FileKind::Orbit => {
            let files = match translation::import_files() {
                Ok(f) => f,
                Err(e) => {
                    message(&e);
                    return None;
                }
            };
            let options = || word_options(&choice.template.clone().unwrap_or_else(translation::default_template));
            let (input, recipe) = match choice.kind {
                FileKind::CodedText => {
                    (bytes.to_vec(), Recipe::CodedText(options(), choice.code_page.clone(), settings_store::load_unknown_characters()))
                }
                FileKind::FormattedText => (bytes.to_vec(), Recipe::FormattedText(options(), choice.code_page.clone(), settings_store::load_unknown_characters())),
                FileKind::CodedBraille => (bytes.to_vec(), Recipe::CodedBraille),
                FileKind::Orbit => (bytes.to_vec(), Recipe::Orbit),
                FileKind::PreUebBraille => (north_american(bytes, encodings::find(&choice.encoding)), Recipe::PreUeb),
                _ => (north_american(bytes, encodings::find(&choice.encoding)), Recipe::FormattedBraille(settings_store::load_braide())),
            };
            let imported = run_import(&input, &recipe, &files);
            if imported.warnings.long_page {
                message("Page depth exceeded.");
            }
            if !imported.errors.is_empty() {
                message(&imported.errors.join("\n"));
            }
            // Braille from before UEB becomes print here, with the tables of its own code and the template's styles;
            // the document keeps the template's tables, to be translated to UEB with.
            if let Some(table) = imported.back_table {
                let (braille, _, _) = shown_of(&imported);
                let styles = translation::template_style_list(&choice.template.clone().unwrap_or_else(translation::default_template));
                let table_of = translation::style_table(&styles);
                let na = encodings::find(encodings::DEFAULT);
                let print = translating(bc_core::mark!("BrailleCraft Document Importer"), braille.text.len(), || {
                    translation::back(&[table.to_string(), String::new()], &braille, na, &table_of)
                });
                return match print {
                    Ok(print) => Some((print, Some(false), None)),
                    Err(e) => {
                        message(&bc_core::tr!("Translation failed: {e}", e));
                        None
                    }
                };
            }
            Some(shown_of(&imported))
        }
        // A Word document (2007 and later, or 6 to 2003) goes through the Word recipe with the Global Word Importer and
        // Import Options settings and the style map the chosen template names; an RTF file through the 6 to 2003 one's.
        FileKind::Docx | FileKind::Word | FileKind::Rtf => {
            let files = match translation::import_files() {
                Ok(f) => f,
                Err(e) => {
                    message(&e);
                    return None;
                }
            };
            let template = choice.template.clone().unwrap_or_else(translation::default_template);
            let map = translation::word_map_of_template(&template);
            let (options, unknown) = (word_options(&template), settings_store::load_unknown_characters());
            let recipe = match choice.kind {
                FileKind::Word => Recipe::Doc(options, map, unknown),
                // An RTF file goes through the .doc import's writer and the same steps (plan line D7).
                FileKind::Rtf => Recipe::Rtf(options, map, unknown),
                _ => Recipe::Docx(options, map, unknown),
            };
            let imported = run_import(bytes, &recipe, &files);
            if !imported.errors.is_empty() {
                message(&imported.errors.join("\n"));
            }
            Some(shown_of(&imported))
        }
        // A Markdown file becomes HTML and goes through the HTML recipe; an HTML or SGML file goes through it as it is;
        // an EPUB, Kindle or FictionBook book's text goes through it joined in reading order and a PowerPoint
        // presentation's slides or an InDesign or Scribus document's stories as HTML; a TEI, DocBook, AsciiDoc or
        // reStructuredText file also becomes HTML; OpenDocument, Excel and DAISY files go through their recipes, and
        // the other spreadsheets (Excel 97-2003, OpenDocument, CSV and TSV) through the Excel recipe's steps. All with
        // the Word importer's hyperlink and unknown-character settings.
        FileKind::Markdown
        | FileKind::Sgml
        | FileKind::Epub
        | FileKind::Mobi
        | FileKind::Fb2
        | FileKind::XmlDoc
        | FileKind::Scribus
        | FileKind::AsciiDoc
        | FileKind::Rst
        | FileKind::Pptx
        | FileKind::InDesign
        | FileKind::Ebraille
        | FileKind::Bbx
        | FileKind::BbxBraille
        | FileKind::MathMl
        | FileKind::AsciiMath
        | FileKind::OpenDocument
        | FileKind::Xlsx
        | FileKind::Xls
        | FileKind::Xlsb
        | FileKind::Ods
        | FileKind::Csv
        | FileKind::Tsv
        | FileKind::Daisy => {
            let files = match translation::import_files() {
                Ok(f) => f,
                Err(e) => {
                    message(&e);
                    return None;
                }
            };
            let options = word_options(&choice.template.clone().unwrap_or_else(translation::default_template));
            let unknown = settings_store::load_unknown_characters();
            let recipe = match choice.kind {
                FileKind::MathMl => Recipe::MathMl(options, unknown),
                FileKind::AsciiMath => Recipe::AsciiMath(options, unknown),
                FileKind::Sgml => Recipe::Html(options, unknown),
                FileKind::OpenDocument => Recipe::OpenDocument(options, unknown),
                FileKind::Xlsx => Recipe::Excel(options, unknown),
                FileKind::Xls | FileKind::Xlsb => Recipe::Xls(options, unknown),
                FileKind::Ods => Recipe::Ods(options, unknown),
                FileKind::Csv => Recipe::Csv(options, unknown, false),
                FileKind::Tsv => Recipe::Csv(options, unknown, true),
                FileKind::Daisy => Recipe::Daisy(options, unknown),
                FileKind::Epub => Recipe::Epub(options, unknown),
                FileKind::Mobi => Recipe::Mobi(options, unknown),
                FileKind::Fb2 => Recipe::Fb2(options, unknown),
                FileKind::XmlDoc => Recipe::XmlDoc(options, unknown),
                FileKind::Scribus => Recipe::Scribus(options, unknown),
                FileKind::AsciiDoc => Recipe::AsciiDoc(options, unknown),
                FileKind::Rst => Recipe::Rst(options, unknown),
                FileKind::Pptx => Recipe::Pptx(options, unknown),
                FileKind::InDesign => Recipe::Idml(options, unknown),
                // An eBraille package is read back as a braille document with the template's style names.
                FileKind::Ebraille => Recipe::Ebraille(options),
                FileKind::Bbx => Recipe::Bbx(options, unknown),
                FileKind::BbxBraille => Recipe::BbxBraille(options, settings_store::load_braide()),
                _ => Recipe::Markdown(options, unknown),
            };
            let imported = run_import(bytes, &recipe, &files);
            if !imported.errors.is_empty() {
                message(&imported.errors.join("\n"));
            }
            Some(shown_of(&imported))
        }
        // A Pages 2009 document goes through its recipe with the Word importer's settings and the style map the chosen
        // template names; a WordPerfect document with the WordPerfect Importer's settings; an HWP and a TeX file
        // with the Word importer's hyperlink and Import Options settings.
        FileKind::Pages | FileKind::WordPerfect | FileKind::Hangul | FileKind::Tex => {
            let files = match translation::import_files() {
                Ok(f) => f,
                Err(e) => {
                    message(&e);
                    return None;
                }
            };
            let template = choice.template.clone().unwrap_or_else(translation::default_template);
            let options = word_options(&template);
            let recipe = match choice.kind {
                FileKind::Pages => Recipe::Pages(options, translation::word_map_of_template(&template), settings_store::load_unknown_characters()),
                FileKind::WordPerfect => Recipe::WordPerfect(wordperfect_options(), options),
                FileKind::Hangul => Recipe::Hangul(options, settings_store::load_unknown_characters()),
                _ => Recipe::tex(bytes, options, settings_store::load_unknown_characters()),
            };
            let imported = run_import(bytes, &recipe, &files);
            if !imported.errors.is_empty() {
                message(&imported.errors.join("\n"));
            }
            Some(shown_of(&imported))
        }
        // Refused above, or opened before (Document, Pef and MusicXml come in finished).
        FileKind::Unsupported | FileKind::Music | FileKind::Document | FileKind::Pef | FileKind::MusicXml => None,
    }
}

/// The file through its import chain, with a progress window when that takes long.
fn run_import(bytes: &[u8], recipe: &Recipe, files: &translation::ImportFiles) -> bc_core::import_chain::Imported {
    crate::wait::run(bc_core::mark!("BrailleCraft Document Importer"), bc_core::mark!("Importing the document..."), || bc_core::import_chain::run(bytes, recipe, files))
}

/// The WordPerfect Importer's settings (Global, WordPerfect Importer, 1035) as they were last kept, the defaults
/// where the dialog was never confirmed (spec B26 section 5): the indent in hundredths of the chosen unit, as
/// 1200ths of an inch.
fn wordperfect_options() -> bc_core::wp_import::Options {
    let mut o = bc_core::wp_import::Options::default();
    let flag = |key: &str, d: bool| settings_store::get("WordPerfect", key).map_or(d, |v| v.trim().eq_ignore_ascii_case("yes"));
    o.cbc_courier = flag("CBCForCourier", o.cbc_courier);
    o.preserve_hard_pages = flag("PreserveHardPageBreaks", o.preserve_hard_pages);
    o.compress_skipped = flag("CompressSkippedLines", o.compress_skipped);
    o.mark_print_pages = flag("MarkPrintPageBreaks", o.mark_print_pages);
    let styles = ["None", "SkipLine", "NewlineTag", "SkipAndTag"];
    o.paragraph_style = settings_store::get("WordPerfect", "ParagraphStyle")
        .and_then(|v| styles.iter().position(|w| w.eq_ignore_ascii_case(v.trim())))
        .map_or(o.paragraph_style, |n| n as u8);
    let mut indent = settings_store::get("Wordperfect", "Indent").and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(25);
    if settings_store::get("WordPerfect", "Units").is_some_and(|v| v.trim().eq_ignore_ascii_case("Centimeters")) {
        indent = indent * 100 / 254;
    }
    o.indent = ((indent * 1200 + 50) / 100) as i32;
    o
}

/// The Word importer's settings: the Global, Word Importer (1036) and Import Options (1037) settings as they are kept
/// (`Kept`, written on the dialogs' OK), the defaults where a setting was never kept; the Han script settings, with
/// the print-to-braille table and the style names of the document the import goes into (made with `template`).
///
/// The kept settings are read, not the dialogs' memory: the memory is empty after a restart, and it holds a list's
/// place as the box shows it, which for the sorted Hyperlinks and Print Page Breaks lists is not the setting's place
/// (choosing Both Text and URLs and OK, then importing, gave the URLs only).
pub(crate) fn word_options(template: &str) -> bc_core::word::Options {
    let mut o = bc_core::word::Options::default();
    let flag = |table: &[Kept], cid: i32, d: bool| kept_value(table, cid).map_or(d, |v| v != 0);
    let choice = |table: &[Kept], cid: i32, d: usize| kept_value(table, cid).unwrap_or(d);
    o.cbc = flag(KEPT_WORD, 6, o.cbc);
    o.hard_pages = flag(KEPT_WORD, 7, o.hard_pages);
    o.skipped_lines = flag(KEPT_WORD, 8, o.skipped_lines);
    o.print_pages = bc_core::word::PrintPages::from_choice(choice(KEPT_WORD, 10, 0));
    o.braille_fonts = flag(KEPT_WORD, 11, o.braille_fonts);
    o.codes = flag(KEPT_WORD, 12, o.codes);
    o.ignore_bold = flag(KEPT_WORD, 14, o.ignore_bold);
    o.ignore_italics = flag(KEPT_WORD, 15, o.ignore_italics);
    o.ignore_underline = flag(KEPT_WORD, 16, o.ignore_underline);
    o.ignore_lang = flag(KEPT_WORD, 17, o.ignore_lang);
    o.typeforms = ["TypeformS", "Typeform1", "Typeform2", "Typeform3", "Typeform4", "Typeform5"].map(|k| settings_store::get("Word", k).unwrap_or_default());
    o.hyperlinks = choice(KEPT_IMPORT_OPTIONS, 7, o.hyperlinks as usize).min(3) as u8;
    o.remove_duplicates = flag(KEPT_IMPORT_OPTIONS, 8, o.remove_duplicates);
    o.auto_tag_cbc = flag(KEPT_IMPORT_OPTIONS, 19, o.auto_tag_cbc);
    o.add_spaces = flag(KEPT_IMPORT_OPTIONS, 20, o.add_spaces);
    o.remove_dash_spaces = flag(KEPT_IMPORT_OPTIONS, 21, o.remove_dash_spaces);
    o.slide_notes = crate::slide_options::speaker_notes();
    han_settings(&mut o);
    o.forward_table = translation::template_tables(template)
        .map_or_else(|| translation::DEFAULT_TABLES[0].to_string(), |t| t[0].clone());
    o.styles = translation::template_style_names(template);
    o
}

/// The Han script's two settings of Global, Word Importer, read into `o`.
fn han_settings(o: &mut bc_core::word::Options) {
    o.han_auto =
        settings_store::get("Word", "HanScriptAuto").map_or(o.han_auto, |v| v.trim().eq_ignore_ascii_case("yes"));
    o.han_language = settings_store::get("Word", "HanScriptLanguage")
        .and_then(|v| HAN_LANGUAGES.iter().position(|w| w.eq_ignore_ascii_case(v.trim())))
        .map_or(o.han_language, |n| n as u8);
}

/// The language of the Han script for text typed or pasted into a document: its table and the kept settings.
pub(crate) fn han_options(d: &crate::app::Doc) -> bc_core::word::Options {
    let mut o = bc_core::word::Options::default();
    han_settings(&mut o);
    o.forward_table = d.tables[0].clone();
    o
}

/// Text typed or pasted into the print document `d` at its selection, with its Chinese
/// characters written out as a file's are when it is opened (bc_core::import_chain::han_written): by the table when
/// Global, Word Importer says so, else in that dialog's language. The rule script is read at the first Chinese
/// character and kept.
pub(crate) fn han_written(text: &str, d: &crate::app::Doc) -> String {
    use bc_core::import_chain::{self, Files};
    thread_local! {
        static SCRIPT: std::cell::RefCell<Option<bc_core::rule_script::RuleScript>> = const { std::cell::RefCell::new(None) };
    }
    if text.is_ascii() {
        return text.to_string();
    }
    let o = han_options(d);
    if !import_chain::is_written_out(text, &o) {
        return text.to_string();
    }
    let before = d.ed.doc.char_before(d.selection().0);
    let Ok(files) = translation::import_files() else { return text.to_string() };
    SCRIPT.with(|s| {
        let mut s = s.borrow_mut();
        if s.is_none() {
            *s = files.rule_script(import_chain::HAN_SCRIPT).ok();
        }
        match s.as_mut() {
            Some(script) => import_chain::han_written(text, &o, script, before, &files),
            None => text.to_string(),
        }
    })
}

/// `f` with the character map (tables/unimap/unimap.txt) when `text`, typed or pasted into a print document, has a
/// character no saved document has a code for (edit_rules::letter). The map is read at the first such text and kept.
pub(crate) fn with_letter_map<R>(text: &str, f: impl FnOnce(Option<&bc_core::unimap::UniMap>) -> R) -> R {
    use bc_core::import_chain::Files;
    thread_local! {
        static MAP: std::cell::RefCell<Option<bc_core::unimap::UniMap>> = const { std::cell::RefCell::new(None) };
    }
    if !bc_core::edit_rules::needs_map(text) {
        return f(None);
    }
    MAP.with(|m| {
        let mut m = m.borrow_mut();
        if m.is_none() {
            *m = translation::import_files().ok().and_then(|f| f.letter_map().ok());
        }
        f(m.as_ref())
    })
}

/// The file's braille characters in North American braille ASCII, as the formatted braille import's first step reads
/// them: each character that is not a control character and that the file's encoding lists becomes the North
/// American character of the same cell; any other byte stays as it is.
fn north_american(bytes: &[u8], from: &encodings::Encoding) -> Vec<u8> {
    // Unicode braille patterns name their dots themselves; the importer reads them.
    if bc_core::filekind::unicode_braille(bytes).is_some() {
        return bytes.to_vec();
    }
    let na = encodings::find(encodings::DEFAULT);
    bytes
        .iter()
        .map(|&b| {
            if b < 0x80 && (b as char).is_ascii_control() {
                return b;
            }
            match from.cell_exact(char::from(b)).map(|p| na.cell_char(p)) {
                Some(c) if (c as u32) < 0x100 => c as u32 as u8,
                _ => b,
            }
        })
        .collect()
}

fn insert_file() {
    if active_area().is_none() {
        return;
    }
    let Some(path) = pick_file(true) else { return };
    let bytes = match file_bytes(&path) {
        Ok(b) => b,
        Err(e) => {
            message(&format!("{}: {e}", path.display()));
            return;
        }
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let detected = bc_core::filekind::detect(&name, &bytes);
    if detected == FileKind::Music {
        // A music file goes into the document itself, a print or a braille one, with a code for it at the caret.
        if music_notice(true) {
            let code = app::with(|a| a.doc_mut().map(|d| bc_core::music::insert(&mut d.file_sections, &name, &bytes)));
            if let Some(code) = code {
                insert_at_caret(&code);
            }
        }
        return;
    }
    let braille_doc = app::with(|a| a.doc().map(|d| d.kind == DocKind::Braille)).unwrap_or(false);
    let mut music = Vec::new();
    // Its styles: a document file's own, an import's template's.
    let mut styles: Vec<Style> = Vec::new();
    // A document file is inserted with its codes; any other file through the import dialog.
    let (shown, braille) = if detected == FileKind::Document {
        let Ok(doc) = bc_core::dxfile::read(&bytes) else {
            message(bc_core::filekind::UNSUPPORTED);
            return;
        };
        let braille = doc.kind == bc_core::DocumentKind::Braille;
        // Its music comes with it, under new numbers where this document has the same ones.
        music = app::with(|a| a.doc().map(|d| d.file_sections.clone())).unwrap_or_default();
        let running = bc_core::music::join(&mut music, &doc.sections, &doc.text);
        styles = styles_of(&doc);
        (Shown::from_running(&running), braille)
    } else if matches!(detected, FileKind::Pef | FileKind::MusicXml) {
        // A PEF file or a score is inserted as braille with no import dialog, as File, Open opens it (BrailleCraft's
        // addition).
        let (text, notices) = match finished_text(&bytes, detected) {
            Ok(t) => t,
            Err(e) => {
                message(&e);
                return;
            }
        };
        if !notices.is_empty() {
            message(&notices.join("\n"));
        }
        (text, true)
    } else {
        let Some(choice) = import_dialog(detected) else { return };
        let Some((shown, forced, _)) = read_import(&with_parts(&path, choice.kind, bytes), &choice) else { return };
        styles = translation::template_style_list(&choice.template.clone().unwrap_or_else(translation::default_template));
        (shown, forced.unwrap_or(choice.kind.is_braille()))
    };
    if braille && !braille_doc {
        message("You cannot insert a Braille document into a print document.");
        return;
    }
    if !braille && braille_doc {
        message("You cannot insert a print document into a Braille document.");
        return;
    }
    if detected == FileKind::Document {
        app::with(|a| {
            if let Some(d) = a.doc_mut() {
                d.file_sections = music;
            }
        });
    }
    // The styles this document lacks come in with the text, in one undo step.
    app::with(|a| {
        if let Some(i) = a.active {
            let (caret, anchor) = (a.docs[i].ed.caret, a.docs[i].ed.anchor);
            a.docs[i].history.begin(caret, anchor);
            a.change_styles(i, |own| {
                for s in styles {
                    if !own.iter().any(|o| o.name.eq_ignore_ascii_case(&s.name)) {
                        own.push(s);
                    }
                }
            });
        }
    });
    insert_at_caret(&shown);
    app::with(|a| {
        if let Some(d) = a.doc_mut() {
            d.history.end();
        }
    });
}

/// A document file's styles as a document holds them.
fn styles_of(doc: &bc_core::dxfile::DxDocument) -> Vec<Style> {
    doc.styles
        .iter()
        .map(|(name, begin, end)| Style { name: name.clone(), nested: !name.ends_with('.'), begin: begin.clone(), end: end.clone() })
        .collect()
}

/// Says once a run that music is not translated: before a music file is put in (`asking`, with Cancel; false when it is
/// cancelled), or after a document that holds music has opened.
fn music_notice(asking: bool) -> bool {
    thread_local!(static SAID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if SAID.get() {
        return true;
    }
    if asking {
        SAID.set(ok_cancel(bc_core::music::NOT_TRANSLATED));
    } else {
        message(bc_core::music::NOT_TRANSLATED);
        SAID.set(true);
    }
    SAID.get()
}

/// Asks about an unsaved document. Returns false when the user cancels.
fn confirm_discard(key: u64) -> bool {
    let Some((dirty, name)) = app::with(|a| a.index_of(key).map(|i| (a.docs[i].dirty, a.docs[i].name.clone()))) else {
        return true;
    };
    if !dirty {
        return true;
    }
    match yes_no_cancel(&bc_core::tr!("Document \"{name}\" not saved!  Save changes?", name)) {
        None => false,
        Some(true) => save(Some(key), false),
        Some(false) => true,
    }
}

// ------------------------------------------------------------------ File, Save and Save As

/// What a Save As file type writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveType {
    Document,
    /// The older document file format (version 0, spec 04d-C).
    OlderDocument,
    Formatted,
    /// Refreshable braille (.lbf, spec 04d-D).
    Refreshable,
    /// Coded braille (.bru) or coded text (.txt): the body with its codes written out (spec 04d-C).
    Coded,
    /// LaTeX (.tex, spec 22).
    Latex,
    /// SGML/ICADD (.sgm): styles as tags, characters as entities.
    Sgml,
    /// HTML (.htm, spec 21): the HTML recipe.
    Html,
    /// HTML with MathJax (.htm, spec 21): the text export table and the MathJax script between a fixed head and foot.
    HtmlMathJax,
    /// Word (.docx, spec B29): the HTML recipe with the line wrapping script, packed as WordprocessingML; for a
    /// braille document its laid-out pages in the braille font (bc_core::docx_braille, plan line D9).
    Word,
    /// OpenDocument Text (.odt) and Rich Text Format (.rtf) of a print document (plan line D15): what the Word file holds
    /// (bc_core::flow_export).
    Odt,
    Rtf,
    /// Markdown (.md, BrailleCraft's own addition): a print document through the HTML export turned into Markdown; a
    /// braille document's laid-out pages as Unicode braille in fenced code blocks.
    Markdown,
    /// eBraille (.ebrl) for braille documents and EPUB 3 (.epub) for print documents (spec 23, bc_core::ebraille).
    EBraille,
    /// Portable Embosser Format (.pef, bc_core::pef): the version 1 scope asks for it.
    Pef,
    /// PDF (.pdf, plan line D9): the pages as File, Print draws them (bc_core::pdf_export); for a braille document
    /// with the interline print too when `true`.
    Pdf(bool),
    /// PNG (.png, plan line D24): each of those pages as a picture (bc_ocr::page_image), numbered when there are several;
    /// with the interline print too when `true`.
    Png(bool),
    /// SVG (.svg, plan line D24): each picture of dots in the document as a drawing for a tactile printer
    /// (bc_core::picture::svgs), numbered when there are several.
    Svg,
}

/// The Save As file types, in the order of spec 04d-B for each kind of document, as far as
/// BrailleCraft writes them; the first is chosen when the dialog opens, every time.
fn save_types(braille: bool) -> &'static [(&'static str, &'static str, SaveType)] {
    if braille {
        &[
            (bc_core::mark!("Braille document (*.dxb)"), "dxb", SaveType::Document),
            (bc_core::mark!("Braille document, older format (*.dxb)"), "dxb", SaveType::OlderDocument),
            (bc_core::mark!("Formatted braille (*.brf)"), "brf", SaveType::Formatted),
            (bc_core::mark!("Coded braille (*.bru)"), "bru", SaveType::Coded),
            (bc_core::mark!("Refreshable braille (*.lbf)"), "lbf", SaveType::Refreshable),
            ("eBraille (*.ebrl)", "ebrl", SaveType::EBraille),
            (bc_core::mark!("Portable Embosser Format (*.pef)"), "pef", SaveType::Pef),
            (bc_core::mark!("Markdown (*.md)"), "md", SaveType::Markdown),
            (bc_core::mark!("PDF (*.pdf)"), "pdf", SaveType::Pdf(false)),
            (bc_core::mark!("PDF with interline print (*.pdf)"), "pdf", SaveType::Pdf(true)),
            (bc_core::mark!("Word Document (*.docx)"), "docx", SaveType::Word),
            (bc_core::mark!("Pictures of the pages (*.png)"), "png", SaveType::Png(false)),
            (bc_core::mark!("Pictures of the pages with interline print (*.png)"), "png", SaveType::Png(true)),
            (bc_core::mark!("Tactile pictures (*.svg)"), "svg", SaveType::Svg),
        ]
    } else {
        &[
            (bc_core::mark!("Print document (*.dxp)"), "dxp", SaveType::Document),
            (bc_core::mark!("Print document, older format (*.dxp)"), "dxp", SaveType::OlderDocument),
            (bc_core::mark!("Formatted text (*.prf)"), "prf", SaveType::Formatted),
            (bc_core::mark!("Coded text (*.txt)"), "txt", SaveType::Coded),
            (bc_core::mark!("EPUB 3 (*.epub)"), "epub", SaveType::EBraille),
            (bc_core::mark!("SGML/ICADD (*.sgm)"), "sgm", SaveType::Sgml),
            (bc_core::mark!("HTML (*.htm)"), "htm", SaveType::Html),
            (bc_core::mark!("LaTeX (*.tex)"), "tex", SaveType::Latex),
            (bc_core::mark!("HTML with MathJax (*.htm)"), "htm", SaveType::HtmlMathJax),
            (bc_core::mark!("Markdown (*.md)"), "md", SaveType::Markdown),
            (bc_core::mark!("Word Document (*.docx)"), "docx", SaveType::Word),
            (bc_core::mark!("OpenDocument Text (*.odt)"), "odt", SaveType::Odt),
            (bc_core::mark!("Rich Text Format (*.rtf)"), "rtf", SaveType::Rtf),
            (bc_core::mark!("PDF (*.pdf)"), "pdf", SaveType::Pdf(false)),
            (bc_core::mark!("Pictures of the pages (*.png)"), "png", SaveType::Png(false)),
            (bc_core::mark!("Tactile pictures (*.svg)"), "svg", SaveType::Svg),
        ]
    }
}

/// Whether a typed extension is that of a type: the type's own, in any case, or the other usual one of the same kind.
fn has_extension(typed: &str, own: &str) -> bool {
    typed.eq_ignore_ascii_case(own) || matches!((own, typed.to_ascii_lowercase().as_str()), ("htm", "html") | ("md", "markdown"))
}

/// File, Save (`as_new` false) and File, Save As (true) for the document with this key (the active one when None).
/// A document read from or saved to a document file in the current format is saved there again, whatever the
/// file's extension; any other is asked about with Save As, titled "Save:" (spec A15.10). Returns false when
/// nothing was saved.
fn save(key: Option<u64>, as_new: bool) -> bool {
    let Some(key) = key.or_else(|| app::with(|a| a.doc().map(|d| d.key))) else { return false };
    let Some((kind, path, document_file, name)) = app::with(|a| {
        a.index_of(key).map(|i| {
            let d = &a.docs[i];
            (d.kind, d.path.clone(), d.document_file, d.name.clone())
        })
    }) else {
        return false;
    };
    let braille = kind == DocKind::Braille;
    let own = if braille { "dxb" } else { "dxp" };
    if !as_new {
        let shown = path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(p) = path.as_ref().filter(|_| bc_core::dxfile::saves_in_place(document_file, &shown)) {
            return write_document(key, p, 1);
        }
    }
    let types = save_types(braille);
    let wildcard = types.iter().map(|(label, ext, _)| format!("{label}|*.{ext}")).collect::<Vec<_>>().join("|");
    let wildcard = tr_file_types(&wildcard);
    // The name proposed: the document's own, with the extension of the first type.
    let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s).to_string();
    // The file's encoding is chosen in the dialog itself, in its Encoding box, which shows for the formatted type
    // only; the first type and the first encoding are chosen every time.
    let items: Vec<String> = if braille { brf_encodings() } else { bc_core::codepages::NAMES.iter().map(|n| n.to_string()).collect() };
    let shown_for: Vec<i32> = types.iter().enumerate().filter(|(_, t)| t.2 == SaveType::Formatted).map(|(i, _)| i as i32).collect();
    let c = |t: &str| std::ffi::CString::new(t).unwrap_or_default();
    let (title, wildcard, dir, file, label, list) = (
        c(if as_new { bc_core::dxfile::SAVE_AS_TITLE } else { bc_core::dxfile::SAVE_TITLE }),
        c(&wildcard),
        // Global, File Locations' save folder when one is set, else the document's own folder.
        c(&Some(settings_store::get_folder("AutoSave", "savePath", ""))
            .filter(|f| !f.is_empty())
            .or_else(|| path.as_ref().and_then(|p| p.parent()).map(|d| d.to_string_lossy().into_owned()))
            .unwrap_or_default()),
        c(&format!("{stem}.{own}")),
        c("Encoding"),
        c(&items.join("\n")),
    );
    let mut buffer = vec![0u8; 4096];
    let (mut type_index, mut item) = (0i32, 0i32);
    let f = crate::dlg::over();
    // SAFETY: every string is a live zero-ended CString, the buffer's length is passed with it, and the two outputs
    // are live integers; the window is one of the program's own.
    let ok = unsafe {
        wxdragon_sys::wxd_SaveDialog_WithChoice(
            f.handle_ptr(),
            title.as_ptr(),
            wildcard.as_ptr(),
            dir.as_ptr(),
            file.as_ptr(),
            0,
            label.as_ptr(),
            list.as_ptr(),
            shown_for.as_ptr(),
            shown_for.len() as i32,
            buffer.as_mut_ptr() as *mut std::os::raw::c_char,
            buffer.len() as i32,
            &mut type_index,
            &mut item,
        )
    };
    if ok == 0 {
        return false;
    }
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    let chosen = std::path::PathBuf::from(String::from_utf8_lossy(&buffer[..end]).into_owned());
    // The chosen type, unless the name is typed with the extension of another type, which then gives the first
    // type with that extension. (The dialog changes the name's extension when another type is chosen.)
    let filter = types.get(type_index.max(0) as usize).copied().unwrap_or(types[0]);
    let kind = match chosen.extension().and_then(|e| e.to_str()) {
        Some(e) if !has_extension(e, filter.1) => types.iter().find(|t| has_extension(e, t.1)).copied().unwrap_or(filter),
        _ => filter,
    };
    // The type's extension is added after the name as typed: "report 1.2" is saved as "report 1.2.dxp". The dialog
    // asked about the name it gave, so a file of the longer name is asked about here.
    let chosen = if chosen.extension().and_then(|e| e.to_str()).is_some_and(|e| has_extension(e, kind.1)) {
        chosen
    } else {
        let mut name = chosen.into_os_string();
        name.push(".");
        name.push(kind.1);
        let named = std::path::PathBuf::from(name);
        let file = named.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if named.exists() && !yes_no(&bc_core::tr!("{file} already exists. Do you want to replace it?", file)) {
            return false;
        }
        named
    };
    // Not over the file of another open document.
    if app::with(|a| a.docs.iter().any(|d| d.key != key && d.document_file && d.path.as_deref() == Some(&*chosen))) {
        message("A document with that name is currently open.  You must close it, or choose another name.");
        return false;
    }
    let _cursor = BusyCursor::new(None);
    match kind.2 {
        SaveType::Formatted => write_formatted(key, &chosen, braille, item.max(0) as usize),
        SaveType::Refreshable => write_refreshable(key, &chosen),
        SaveType::Coded => write_coded(key, &chosen),
        SaveType::Latex => write_text_export(key, &chosen, translation::latex),
        SaveType::Sgml => write_text_export(key, &chosen, translation::sgml),
        SaveType::Html => write_text_export(key, &chosen, translation::html),
        SaveType::HtmlMathJax => write_text_export(key, &chosen, translation::mathjax),
        SaveType::Word if braille => write_pages(key, &chosen, false, bc_core::docx_braille::docx),
        SaveType::Word => write_text_export(key, &chosen, translation::word),
        SaveType::Odt => write_text_export(key, &chosen, translation::odt),
        SaveType::Rtf => write_text_export(key, &chosen, translation::rtf),
        SaveType::Markdown if braille => write_markdown_braille(key, &chosen),
        SaveType::Markdown => write_text_export(key, &chosen, translation::markdown),
        SaveType::EBraille => crate::ebraille::save_as(key, &chosen),
        SaveType::Pef => write_pef(key, &chosen),
        SaveType::Pdf(interline) => write_pages(key, &chosen, interline, bc_core::pdf_export::pdf),
        SaveType::Png(interline) => write_page_pictures(key, &chosen, interline),
        SaveType::Svg => write_tactile(key, &chosen),
        SaveType::OlderDocument => write_document(key, &chosen, 0),
        SaveType::Document => {
            // A new document file name: the new name leaves the recent documents and the old document file goes in.
            if path.as_ref() != Some(&chosen) {
                crate::recent::remove(&chosen);
                if let Some(old) = path.as_ref().filter(|_| document_file) {
                    crate::recent::add(old);
                }
            }
            let saved = write_document(key, &chosen, 1);
            app::with(|a| a.refresh_menus());
            saved
        }
    }
}

/// Writes the document as a document file (.dxp or .dxb) in format `version` (1, or 0 for the older format). In the
/// current format the document then takes that file as its own (File, Save writes there again); a file in the older
/// format is a copy only: the document keeps its earlier file, name and state (spec A15.10).
pub(crate) fn write_document(key: u64, path: &Path, version: u16) -> bool {
    let _cursor = BusyCursor::new(None);
    let Some(bytes) = document_bytes(key, version) else { return false };
    if let Err(e) = write_over(path, &bytes) {
        message(&e);
        return false;
    }
    // An older-format file is not the document's own (INFERENCE: the document's changed mark stays as it was).
    if version == 0 {
        return true;
    }
    app::with(|a| {
        if let Some(i) = a.index_of(key) {
            let d = &mut a.docs[i];
            d.document_file = true;
            d.path = Some(path.to_path_buf());
            d.name = path.file_name().map_or_else(|| d.name.clone(), |n| n.to_string_lossy().into_owned());
            d.untitled = false;
            d.saved = true;
            d.dirty = false;
            d.file_settings = bytes[10..234].to_vec();
            // As written: read back, the file gives its own order and index values.
            if let Ok(back) = bc_core::dxfile::read(&bytes) {
                d.file_sections = bc_core::music::after_save(back.sections.clone(), &d.file_sections);
                d.file_styles = back.styles.iter().map(|s| s.0.clone()).zip(back.style_index.iter().copied()).collect();
                d.styles = back
                    .styles
                    .iter()
                    .map(|(name, begin, end)| Style { name: name.clone(), nested: !name.ends_with('.'), begin: begin.clone(), end: end.clone() })
                    .collect();
            }
            child_title_update(d);
        }
        a.set_title();
    });
    true
}

/// The document as a document file in format `version` (1, or 0 for the older format): what File, Save writes and
/// what autosave writes in its .asv files.
pub(crate) fn document_bytes(key: u64, version: u16) -> Option<Vec<u8>> {
    let doc = app::with(|a| {
        let i = a.index_of(key)?;
        let d = &a.docs[i];
        let braille = d.kind == DocKind::Braille;
        let shown = d.shown();
        // Braille is stored in North American ASCII braille, whatever encoding it is shown in.
        let shown = if braille { translation::convert_braille(&shown, a.encoding(), encodings::find(encodings::DEFAULT)) } else { shown };
        let styles: Vec<(String, String, String)> = d.styles.iter().map(|s| (s.name.clone(), s.begin.clone(), s.end.clone())).collect();
        // The file's style order and index values are kept while the style names are the ones it was read with.
        let same = d.file_styles.len() == styles.len() && d.file_styles.iter().zip(&styles).all(|(f, s)| f.0 == s.0);
        Some(bc_core::dxfile::DxDocument {
            kind: if braille { bc_core::DocumentKind::Braille } else { bc_core::DocumentKind::Print },
            version,
            page_numbering: d.page_numbers,
            translated_line: d.view.translated,
            six_key: d.view.six_key,
            tables: {
                // A table is named as the file it was read from names it (the program matches names in small letters).
                let named: [String; 4] = std::array::from_fn(|i| {
                    let stored = d.file_settings.get(32 + i * 8..40 + i * 8).map(|b| {
                        b.iter().take_while(|&&c| c != 0).map(|&c| c as char).collect::<String>()
                    });
                    stored.filter(|s| s.eq_ignore_ascii_case(&d.tables[i])).unwrap_or_else(|| d.tables[i].clone())
                });
                // The older format gives older names where its code is among the document's initial codes.
                if version == 0 {
                    bc_core::dxfile::older_table_names(&named, |code| bc_core::dxfile::codes_hold(&d.initial_codes(), code))
                } else {
                    named
                }
            },
            text: shown.to_running(),
            style_index: if same { d.file_styles.iter().map(|f| f.1).collect() } else { Vec::new() },
            styles,
            // The view it is saved in: coded or formatted, its view font, its hyphenation.
            coded_view: d.view.codes,
            hyphenation: d.hyphen.code(),
            view_font: match d.view.font {
                app::ViewFont::Print => 1201,
                app::ViewFont::Braille => 1202,
                app::ViewFont::SimBraille => 1203,
            },
            settings: d.file_settings.clone(),
            embosser: d.embosser.clone(),
            sections: d.file_sections.clone(),
            // The eBraille metadata, kept when the document has any.
            ebraille: (d.ebraille != bc_core::ebraille::Metadata::default()).then(|| bc_core::ebraille::opf_text(&d.ebraille)),
            // The embosser page layout (a print document's own embosser page, a braille document's page); byte +11,
            // DoubleSizePrint, is kept as the file had it.
            layout: Some(&d.layout).filter(|l| !l.form.is_empty()).map(|l| bc_core::dxfile::DxLayout {
                lines: (if d.kind == DocKind::Braille { d.lines } else { d.emb_page.1 }).min(u32::from(u16::MAX)) as u16,
                top_margin: l.top_margin.min(u32::from(u16::MAX)) as u16,
                cells: (if d.kind == DocKind::Braille { d.cells } else { d.emb_page.0 }).min(u32::from(u16::MAX)) as u16,
                binding: l.binding.min(u32::from(u16::MAX)) as u16,
                interpoint: l.interpoint,
                banner: u8::from(l.banner),
                interline: l.interline.min(2) as u8,
                double_size: d.file_settings.get(108 + 11).copied().unwrap_or(0),
                form: l.form.clone(),
            }),
            // The caret's place in the body (settings +22).
            caret: d.ed.doc.running_place(d.caret()).min(u32::MAX as usize) as u32,
            // The document's Printer Setup page (settings +129 and +131): a print document's page, a braille
            // document's kept one (spec A16.2).
            // None (0, 0) for a document never given one: it follows Global, Printer Setup where it is opened.
            print_page: {
                let (l, c) = if d.kind == DocKind::Print { (d.lines, d.cells) } else { d.print_page };
                if d.print_page_own { (l.min(u32::from(u16::MAX)) as u16, c.min(u32::from(u16::MAX)) as u16) } else { (0, 0) }
            },
        })
    })?;
    Some(bc_core::dxfile::write(&doc))
}

fn child_title_update(d: &app::Doc) {
    app::set_tab_title(&d.page, &d.full_name());
}

/// The encodings Save As offers for formatted braille, in the order of spec 04d-B (a), (f):
/// "12.4 Compatible (CAPS)", the national encodings, "Unicode Braille Patterns"; the first is chosen every time.
fn brf_encodings() -> Vec<String> {
    let mut list = vec![bc_core::mark!("12.4 Compatible (CAPS)").to_string()];
    list.extend(encodings::all().iter().map(|e| e.name.clone()));
    list.push(bc_core::mark!("Unicode Braille Patterns").to_string());
    list
}

/// One cell (dot pattern) as the chosen encoding writes it into a formatted braille file (spec 04d-B (f)): CAPS is
/// North American ASCII braille in capitals; a national encoding writes its character as one byte when it is 0 to
/// 255 and '#' otherwise (a character the code page cannot hold is written as '#'); Unicode braille writes
/// the cell in UTF-8.
fn brf_cell(out: &mut Vec<u8>, choice: usize, pattern: usize) {
    let all = encodings::all();
    if choice == 0 {
        let c = encodings::find(encodings::DEFAULT).cell_char(pattern).to_ascii_uppercase();
        out.push(if c.is_ascii() { c as u8 } else { b'#' });
    } else if let Some(e) = all.get(choice - 1) {
        let c = e.cell_char(pattern) as u32;
        out.push(if c <= 0xFF { c as u8 } else { b'#' });
    } else {
        let mut buf = [0u8; 4];
        out.extend_from_slice(char::from_u32(0x2800 + pattern as u32).unwrap_or(' ').encode_utf8(&mut buf).as_bytes());
    }
}

/// The bytes of a formatted braille file from a braille document's pages (spec 04d-B): each line without its
/// trailing spaces, every character of it (spaces too) through the cell table into the chosen encoding, CR LF after
/// each line and a form feed after each page. A character with no cell is written '*'. The pages hold the document's
/// characters in the encoding it is shown in (`shown_in`); page numbers the formatter adds are North American ASCII
/// braille.
fn brf_bytes(pages: &[bc_core::format::Page], shown_in: &encodings::Encoding, choice: usize) -> Vec<u8> {
    let numbers = encodings::find(encodings::DEFAULT);
    let mut out = Vec::new();
    for page in pages {
        for line in &page.lines {
            let text = line.text.trim_end_matches(' ');
            for (c, source) in text.chars().zip(line.sources.iter()) {
                // A space and a hard space are the blank cell.
                let cell = match c {
                    ' ' | '\u{a0}' => Some(0),
                    c if source.is_none() => numbers.cell_of(c),
                    c => shown_in.cell_of(c),
                };
                match cell {
                    Some(p) => brf_cell(&mut out, choice, p),
                    // A character with no cell is the cell of "*", as every other cell in the chosen encoding.
                    None => brf_cell(&mut out, choice, 0x21),
                }
            }
            out.extend_from_slice(b"\r\n");
        }
        out.push(0x0C);
    }
    out
}

/// The bytes of a formatted text file from a print document's pages (spec 04d-B, 04d-F): bc_core::format::
/// formatted_text in the chosen code page (bc_core::codepages); a character it cannot hold is written '#', and a hard
/// space is a space.
fn prf_bytes(pages: &[bc_core::format::Page], code_page: &str) -> Vec<u8> {
    bc_core::format::formatted_text_file(pages, code_page)
}

/// A text export: the running text and the document's styles to the file's bytes.
pub(crate) type TextExport = fn(&str, &bc_core::engine::StyleTable) -> Result<Vec<u8>, String>;

/// Save As LaTeX (.tex), HTML (.htm) or HTML with MathJax (.htm) for a print document: the running text through
/// `make` (translation::latex, html, mathjax) with the document's styles. The document keeps its own file and name.
pub(crate) fn write_text_export(key: u64, path: &Path, make: TextExport) -> bool {
    let Some((running, styles)) = app::with(|a| {
        a.index_of(key).map(|i| (a.docs[i].shown().to_running(), translation::style_table(&a.docs[i].styles)))
    }) else {
        return false;
    };
    let out = match make(&running, &styles) {
        Ok(o) => o,
        Err(e) => {
            message(&e);
            return false;
        }
    };
    if let Err(e) = write_over(path, out) {
        message(&e);
        return false;
    }
    true
}

/// What makes a file of a document's laid-out pages: bc_core::pdf_export::pdf or bc_core::docx_braille::docx.
pub(crate) type PagesExport = fn(&bc_core::page_draw::Job, &crate::print::PrinterSetup, &craft_font_catalog::Catalog) -> Result<(Vec<u8>, Vec<String>), String>;

/// Save As PDF and Save As Word of a braille document (plan line D9): every page as File, Print would draw it
/// (print_job) through `make`, on the paper of the document's printer setup (Global, Printer Setup's when it has
/// none), the interline print with it for a braille document when `interline`. A face replaced in the file (not
/// installed, or its licence forbids embedding) is named in a message afterwards. The document keeps its own file
/// and name.
pub(crate) fn write_pages(key: u64, path: &Path, interline: bool, make: PagesExport) -> bool {
    let (bytes, notes) = match pages_file(key, interline, make) {
        Some(Ok(out)) => out,
        Some(Err(e)) => {
            message(&format!("{}: {e}", path.display()));
            return false;
        }
        None => return false,
    };
    if let Err(e) = write_over(path, bytes) {
        message(&e);
        return false;
    }
    if !notes.is_empty() {
        message(&notes.join("  "));
    }
    true
}

/// Save As PNG (plan line D24): the pages of Save As PDF drawn as pictures.
fn write_page_pictures(key: u64, path: &Path, interline: bool) -> bool {
    let made = match pages_file(key, interline, bc_core::pdf_export::pdf) {
        Some(made) => made,
        None => return false,
    };
    let made = {
        let _busy = BusyCursor::new(None);
        made.and_then(|(pdf, notes)| Ok((bc_ocr::page_image::pngs(&pdf)?, notes)))
    };
    match made {
        Ok((pages, notes)) => write_files(path, &pages, &notes),
        Err(e) => {
            message(&format!("{}: {e}", path.display()));
            false
        }
    }
}

/// Save As SVG (plan line D24): the document's pictures of dots.
fn write_tactile(key: u64, path: &Path) -> bool {
    let Some(shown) = app::with(|a| a.index_of(key).map(|i| a.docs[i].shown())) else { return false };
    let drawings = bc_core::picture::svgs(&shown);
    if drawings.is_empty() {
        message(bc_core::picture::NO_TACTILE);
        return false;
    }
    write_files(path, &drawings, &[])
}

/// The files of one Save As: under the chosen name when there is one, else numbered (bc_core::picture::numbered), after
/// asking about any that are there already; then their names are said, with `notes`.
fn write_files<T: AsRef<[u8]>>(path: &Path, files: &[T], notes: &[String]) -> bool {
    let of = files.len();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    let name = |n: usize| if of == 1 { path.to_path_buf() } else { path.with_file_name(format!("{}.{ext}", bc_core::picture::numbered(&stem, n, of))) };
    let shown = |n: usize| name(n).file_name().unwrap_or_default().to_string_lossy().into_owned();
    if of > 1 {
        let there = (1..=of).filter(|&n| name(n).exists()).count();
        if there > 0 && !yes_no(&bc_core::tr!("{there} of the {of} files, {} to {}, are already there. Replace them?", shown(1), shown(of), there, of)) {
            return false;
        }
    }
    for (n, file) in files.iter().enumerate() {
        if let Err(e) = write_over(&name(n + 1), file) {
            message(&e);
            return false;
        }
    }
    let mut said = notes.to_vec();
    if of > 1 {
        said.insert(0, bc_core::tr!("Saved {of} files, {} to {}.", shown(1), shown(of), of));
    }
    if !said.is_empty() {
        message(&said.join("  "));
    }
    true
}

/// The command line's /pdf:<file>: Save As PDF with no interline print, what it has to say written to the error
/// output instead of a message.
pub fn write_pdf_for(key: u64, path: &Path) {
    match pages_file(key, false, bc_core::pdf_export::pdf) {
        Some(Ok((bytes, notes))) => {
            if let Err(e) = write_over(path, bytes) {
                eprintln!("BrailleCraft: {e}");
            }
            for note in notes {
                eprintln!("BrailleCraft: {note}");
            }
        }
        Some(Err(e)) => eprintln!("BrailleCraft: {}: {e}", path.display()),
        None => {}
    }
}

/// The file `make` writes of the document with this key, titled with its name less the extension, and the notes
/// about its faces; None when there is no such document.
pub(crate) fn pages_file(key: u64, interline: bool, make: PagesExport) -> Option<Result<(Vec<u8>, Vec<String>), String>> {
    let (i, braille) = app::with(|a| a.index_of(key).map(|i| (i, a.docs[i].kind == DocKind::Braille)))?;
    let pages = app::with(|a| {
        let shown = a.docs[i].shown();
        a.laid_out(i, &shown)
    });
    let chosen: Vec<Option<usize>> = (0..pages.len()).map(Some).collect();
    let (mut job, _, _) = print_job(i, key, &pages, &chosen, braille && interline);
    if let Some((stem, _)) = job.title.rsplit_once('.') {
        job.title = stem.to_string();
    }
    // The paper is the setup's own: a file needs no printer, so the document's setup counts whether or not this
    // computer has its printer.
    let setup = app::with(|a| a.docs[i].printer.clone().unwrap_or_else(|| a.settings.printer.clone()));
    Some(make(&job, &setup, crate::fonts::catalog()))
}

/// Save As coded braille (.bru) for a braille document or coded text (.txt) for a print document: the body as the
/// document file stores it, through the coding and line wrapping rule scripts. The document keeps its own file and
/// name.
pub(crate) fn write_coded(key: u64, path: &Path) -> bool {
    let Some((body, braille)) = app::with(|a| {
        let i = a.index_of(key)?;
        let d = &a.docs[i];
        let braille = d.kind == DocKind::Braille;
        let shown = d.shown();
        let shown = if braille { translation::convert_braille(&shown, a.encoding(), encodings::find(encodings::DEFAULT)) } else { shown };
        Some((bc_core::dxfile::body_bytes(&shown.to_running()), braille))
    }) else {
        return false;
    };
    let out = match translation::coded(&body, braille) {
        Ok(o) => o,
        Err(e) => {
            message(&e);
            return false;
        }
    };
    if let Err(e) = write_over(path, out) {
        message(&e);
        return false;
    }
    true
}

/// Save As refreshable braille (.lbf) for a braille document: its running text, braille in North American ASCII
/// braille as the document file stores it, and its styles, through bc_core::lbf. The document keeps its own file
/// and name.
pub(crate) fn write_refreshable(key: u64, path: &Path) -> bool {
    let Some((running, styles)) = app::with(|a| {
        let i = a.index_of(key)?;
        let d = &a.docs[i];
        let shown = translation::convert_braille(&d.shown(), a.encoding(), encodings::find(encodings::DEFAULT));
        let styles: Vec<(String, String, String)> = d.styles.iter().map(|s| (s.name.clone(), s.begin.clone(), s.end.clone())).collect();
        Some((shown.to_running(), styles))
    }) else {
        return false;
    };
    if let Err(e) = write_over(path, bc_core::lbf::write(&running, &styles)) {
        message(&e);
        return false;
    }
    true
}

/// Save As PEF for a braille document: its laid-out pages as Unicode braille, the page size and interpoint of its
/// embosser layout, its name as the title. The document itself keeps its own file and name.
pub(crate) fn write_pef(key: u64, path: &Path) -> bool {
    let Some(xml) = app::with(|a| {
        let i = a.index_of(key)?;
        let shown = a.docs[i].shown();
        let pages = a.laid_out(i, &shown);
        let enc = a.encoding();
        let d = &a.docs[i];
        let title = d.name.rsplit_once('.').map_or(d.name.as_str(), |(s, _)| s).to_string();
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
        let identifier = format!("braillecraft-{title}-{secs}");
        let cell = |c: char| enc.text_to_cells(&c.to_string()).chars().next().map_or(0, |u| (u as u32).saturating_sub(0x2800) as u8);
        Some(bc_core::pef::write(&pages, d.cells as usize, d.lines as usize, d.layout.interpoint, &title, &identifier, &civil_date(secs), cell))
    }) else {
        return false;
    };
    if let Err(e) = write_over(path, xml) {
        message(&e);
        return false;
    }
    true
}

/// The date (YYYY-MM-DD, UTC) of `secs` seconds after 1970-01-01.
fn civil_date(secs: u64) -> String {
    // Days to a proleptic Gregorian date (Howard Hinnant's days-to-civil method).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// A PEF file's pages, or a score as braille music in the page size of a new document and by the settings of Global,
/// Music Importer: a braille document's text in the display encoding, and what the user should know about it.
fn finished_text(bytes: &[u8], kind: FileKind) -> Result<(Shown, Vec<String>), String> {
    let (pages, notices) = if kind == FileKind::MusicXml {
        bc_core::music::transcribe(bytes, &crate::music_options::options())?
    } else {
        (bc_core::pef::read(&String::from_utf8_lossy(bytes))?, Vec::new())
    };
    let enc = app::with(|a| a.encoding());
    Ok((Shown::from_running(&bc_core::pef::running(&pages, |c| enc.cell_char(c))), notices))
}

/// Opens a file of finished braille pages, a PEF file or a score, as a braille document.
fn open_finished(path: &Path, kind: FileKind) -> Option<u64> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            message(&format!("{}: {e}", path.display()));
            return None;
        }
    };
    let (text, notices) = match finished_text(&bytes, kind) {
        Ok(t) => t,
        Err(e) => {
            message(&e);
            return None;
        }
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let key = documents::new_document(DocKind::Braille, name, &text);
    app::with(|a| {
        if let Some(i) = a.index_of(key) {
            a.docs[i].dirty = false;
            a.docs[i].path = Some(path.to_path_buf());
            a.docs[i].saved = true;
            app::set_tab_title(&a.docs[i].page, &a.docs[i].full_name());
        }
        a.set_title();
    });
    if !notices.is_empty() {
        message(&notices.join("\n"));
    }
    Some(key)
}

/// Opens a PDF, or a picture read as a scanned page (plan line D14), as a print document (bc_core::pdf_import, spec 29), with the styles
/// of the template chosen in the import dialog (the default one when none was), whose names decide between the long
/// and short heading and paragraph style names.
fn open_pdf(path: &Path, template: Option<&str>) -> Option<u64> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            message(&format!("{}: {e}", path.display()));
            return None;
        }
    };
    let template = template.map_or_else(translation::default_template, str::to_string);
    let styles: Vec<String> = translation::template_style_list(&template).into_iter().map(|s| s.name).collect();
    let running = match crate::ocr::import_pdf(&bytes, &styles, &template) {
        Ok(t) => t,
        Err(e) => {
            message(&e);
            return None;
        }
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let key = documents::new_document(DocKind::Print, name, &Shown::from_running(&running));
    app::with(|a| {
        if let Some(i) = a.index_of(key) {
            a.docs[i].dirty = false;
            a.docs[i].path = Some(path.to_path_buf());
            a.docs[i].saved = true;
            app::set_tab_title(&a.docs[i].page, &a.docs[i].full_name());
        }
        a.set_title();
    });
    Some(key)
}

/// The command line's /brf and /prf: formatted braille or text with the first encoding or code page, which Save As
/// also chooses first every time.
pub fn write_formatted_for(key: u64, path: &Path, braille: bool) -> bool {
    write_formatted(key, path, braille, 0)
}

/// The command line's /lbf: refreshable braille.
pub fn write_refreshable_for(key: u64, path: &Path) -> bool {
    write_refreshable(key, path)
}

/// Save As formatted braille (.brf) for a braille document or formatted text (.prf) for a print document, in the
/// encoding or code page at `choice` of the Encoding box: the document laid out into pages and written as
/// spec 04d-B describes. The document itself keeps its own file and name.
pub(crate) fn write_formatted(key: u64, path: &Path, braille: bool, choice: usize) -> bool {
    let Some((pages, shown_in)) = app::with(|a| {
        let i = a.index_of(key)?;
        let shown = a.docs[i].shown();
        Some((a.laid_out(i, &shown), a.encoding()))
    }) else {
        return false;
    };
    let out = if braille {
        brf_bytes(&pages, shown_in, choice)
    } else {
        prf_bytes(&pages, bc_core::codepages::NAMES.get(choice).copied().unwrap_or("ISO-8859-1"))
    };
    if let Err(e) = write_over(path, &out) {
        message(&e);
        return false;
    }
    true
}

/// Save As Markdown for a braille document (BrailleCraft's own addition): the document laid out into pages, each
/// page a fenced code block of its lines as Unicode braille patterns (a blank cell for a space), pages separated by
/// a blank line.
pub(crate) fn write_markdown_braille(key: u64, path: &Path) -> bool {
    let Some((pages, enc)) = app::with(|a| {
        let i = a.index_of(key)?;
        let shown = a.docs[i].shown();
        Some((a.laid_out(i, &shown), a.encoding()))
    }) else {
        return false;
    };
    let lines: Vec<Vec<String>> = pages
        .iter()
        .map(|p| p.lines.iter().map(|l| l.text.chars().map(|c| enc.cell_of(c).map_or('\u{2800}', |p| char::from_u32(0x2800 + p as u32).unwrap_or('\u{2800}'))).collect()).collect())
        .collect();
    let out = bc_core::markdown::braille_pages(&lines);
    if let Err(e) = write_over(path, out) {
        message(&e);
        return false;
    }
    true
}

/// File, Close (and the close box of a document window).
/// File, Close (and the close box of a document window). A document with a document file goes to the front of the
/// recent documents; then an autosave pass runs (with no document left it takes every autosave file away).
pub fn close_document(key: Option<u64>) {
    let Some(key) = key.or_else(|| app::with(|a| a.doc().map(|d| d.key))) else { return };
    if confirm_discard(key) {
        add_to_recent(key);
        documents::destroy(key);
        crate::autosave::pass();
    }
}

/// A document a command-line run made or opened, closed as a window close closes it (the original's document
/// delete, FUN_008a0180, spec B1 items 5 and 8): its document file goes to the front of the recent documents. No
/// autosave pass: autosave starts after the command line.
pub(crate) fn close_for_batch(key: u64) {
    add_to_recent(key);
    documents::destroy(key);
}

/// A closing document's file put in the recent documents, when it has a document file.
fn add_to_recent(key: u64) {
    let file = app::with(|a| a.index_of(key).and_then(|i| a.docs[i].path.clone().filter(|_| a.docs[i].document_file)));
    if let Some(path) = file {
        crate::recent::add(&path);
    }
}

/// File, Exit: every document is closed after its save question (Cancel stops), each with a document file put in the
/// recent documents; the recent documents are kept, the autosave files are taken away, and the program ends.
pub fn exit_program() {
    if ready_to_end() {
        end_program();
    }
}

/// File, Exit up to the end: every document's save question (false when one is cancelled), then the recent documents
/// and the autosave files as File, Exit leaves them. Help, Check for Updates asks it before an installer starts.
pub fn ready_to_end() -> bool {
    let keys: Vec<u64> = app::with(|a| a.docs.iter().map(|d| d.key).collect());
    for key in keys {
        documents::bring_to_front(app::with(|a| a.index_of(key)).unwrap_or(0));
        if !confirm_discard(key) {
            return false;
        }
    }
    let keys: Vec<u64> = app::with(|a| a.docs.iter().map(|d| d.key).collect());
    for key in keys {
        add_to_recent(key);
    }
    crate::recent::save();
    crate::autosave::at_exit();
    crate::control::stop();
    true
}

/// Every document window and the main window gone, which ends the program; nothing is asked.
pub(crate) fn end_program() {
    // First the timers, whose ticks go to the main window: one that came after the window was gone and before the
    // program had ended crashed it (seen on macOS).
    crate::autosave::stop_timer();
    crate::control::stop_timers();
    app::with(|a| {
        for d in a.docs.drain(..) {
            d.page.destroy();
            // macOS: the document's own window.
            if let Some(w) = d.window {
                w.destroy();
            }
        }
        a.frame.destroy();
    });
}

/// File, Print (dialog 1040, spec 24): copies, the page range, and interline print for a braille document; then the
/// laid-out pages are printed, one print job per copy.
/// The page range radios of File Print: All, Current page, Selection, page numbers, page sequence numbers.
const PRINT_RANGE: [i32; 5] = [9, 10, 11, 12, 14];
/// The same radios in File Emboss.
const EMBOSS_RANGE: [i32; 5] = [9, 10, 11, 12, 13];

/// The page range group of File Print and File Emboss: All chosen, and the two range fields enabled only with the
/// page numbers and page sequence numbers radios.
fn wire_page_range(d: &Dlg, radios: [i32; 5], fields: (i32, i32)) {
    d.set_radio(&radios, 0);
    d.enable(fields.0, false);
    d.enable(fields.1, false);
    let (numbers_field, sequence_field) = (d.win(fields.0), d.win(fields.1));
    for (i, radio) in radios.iter().enumerate() {
        let (numbers_field, sequence_field) = (numbers_field.clone(), sequence_field.clone());
        d.on_radio(*radio, move || {
            if let Some(w) = &numbers_field {
                w.enable(i == 3);
            }
            if let Some(w) = &sequence_field {
                w.enable(i == 4);
            }
        });
    }
}

/// The copies field: a number from 1 up, else the message and None.
fn copies_field(d: &Dlg, cid: i32) -> Option<u32> {
    match d.number(cid).filter(|n| (1..=i32::MAX as i64).contains(n)) {
        Some(n) => Some(n as u32),
        None => {
            message("You must print or emboss at least 1 copy, or press Cancel to avoid printing any.");
            None
        }
    }
}

/// The pages a page range group asks for (indexes into the pages printed, None for a blank page), and for Selection
/// the pages printed in place of the document's: the selection laid out as a document of its own (document `i`'s
/// places `from` to `to`), all of whose pages are printed; or None when a message was shown and
/// the dialog stays open. `caret` and the selection are positions in the document.
type ChosenPages = (Vec<Option<usize>>, Option<std::rc::Rc<Vec<bc_core::format::Page>>>);

fn chosen_pages(d: &Dlg, radios: [i32; 5], fields: (i32, i32), pages: &[bc_core::format::Page], i: usize, caret: i64, (from, to): (i64, i64)) -> Option<ChosenPages> {
    use crate::print::{parse_range, Range};
    let count = pages.len();
    let range = match d.radio(&radios).unwrap_or(0) {
        0 => (Range::Pages((0..count).map(Some).collect()), false, false),
        1 => {
            let p = bc_core::format::locate(pages, caret.max(0) as usize).0;
            (Range::Pages(vec![Some(p - 1)]), false, false)
        }
        2 => {
            let (a, b) = (from.min(to).max(0) as usize, from.max(to).max(0) as usize);
            let part = app::with(|ap| ap.laid_out_part(i, a, b));
            // No page made of it: message -1 is shown, which has no text, so "Error message -1".
            if part.is_empty() {
                message("Error message -1");
                return None;
            }
            return Some(((0..part.len()).map(Some).collect(), Some(part)));
        }
        // Page numbers are matched against the pages' own numbers; sequence numbers count the pages in order.
        3 => {
            let numbers: Vec<_> = pages.iter().map(|p| p.number).collect();
            parse_range(&d.text(fields.0), count, Some(&numbers))
        }
        _ => parse_range(&d.text(fields.1), count, None),
    };
    match range {
        (Range::Malformed, ..) => {
            message("The page range specified is not written properly.  Type your page range as in the following example, which requests pages 1 through 7, a blank page, and then page 9 only: 1-7,b,9");
            None
        }
        (Range::Empty, ..) => {
            message("You must enter at least one page number.");
            None
        }
        (Range::NoneFound, ..) => {
            message("That page range does not match any pages found in your document.");
            None
        }
        (Range::Pages(p), missing, repeated) => {
            if missing && !yes_no("The page range you entered must be adjusted because not all pages you specified were found in this document. Do you wish to proceed anyway?") {
                return None;
            }
            if repeated && !yes_no("The page range you have specified implies that one or more pages will be printed more than once.  Do you wish to proceed?") {
                return None;
            }
            Some((p, None))
        }
    }
}

fn print() {
    print_with(None);
}

/// File, Print; with `skip` (a number of copies), the dialog is skipped and every page printed, as the command
/// line's /print and /simulated do (spec 26 section 26.5.3).
pub fn print_with(skip: Option<u32>) {
    let Some((i, key, braille, caret, (from, to), interline_before)) = app::with(|a| {
        a.active.map(|i| {
            let d = &a.docs[i];
            // Interline Print starts checked when the document's embosser layout has interline or DoubleSizePrint
            // (layout bytes 10 and 11; spec A16.5); the choice is the job's only.
            let double_size = d.file_settings.get(108 + 11).copied().unwrap_or(0);
            let interline = bc_core::print_geometry::interline_starts(d.layout.interline.min(255) as u8, double_size);
            let (from, to) = d.selection();
            (i, d.key, d.kind == DocKind::Braille, d.caret() as i64, (from as i64, to as i64), interline)
        })
    }) else {
        return;
    };
    let mut pages = app::with(|a| {
        let shown = a.docs[i].shown();
        a.laid_out(i, &shown)
    });
    let (copies, chosen, interline) = match skip {
        Some(copies) => (copies, (0..pages.len()).map(Some).collect(), braille && interline_before),
        None => {
            let d = open_dialog(1040, None);
            d.set_text(7, "1");
            wire_page_range(&d, PRINT_RANGE, (15, 16));
            // No page-number range when two pages carry the same page number.
            d.enable(12, !bc_core::format::numbers_repeat(&pages));
            // On a braille document the page-number choice reads "Braille page number(s)": control 13's
            // text is copied into control 12 (spec 24, 2a); control 13 itself is not used.
            if braille {
                if let Some(label) = d.win(13).and_then(|w| w.get_label()) {
                    d.set_text(12, &label);
                }
            }
            d.hide(13);
            d.set_checked(17, braille && interline_before);
            d.enable(17, braille);
            let (copies, chosen, interline) = loop {
                if d.show() != 1 {
                    d.destroy();
                    return;
                }
                let Some(copies) = copies_field(&d, 7) else { continue };
                let Some((chosen, part)) = chosen_pages(&d, PRINT_RANGE, (15, 16), &pages, i, caret, (from, to)) else { continue };
                if let Some(part) = part {
                    pages = part;
                }
                break (copies, chosen, braille && d.checked(17));
            };
            d.destroy();
            (copies, chosen, interline)
        }
    };
    let (job, setup, fallback) = print_job(i, key, &pages, &chosen, interline);
    if fallback {
        message("This document's printer settings are not valid for this computer.  This may mean that the document was created on a computer with a different printer.  Using global settings instead.");
    }
    let outcome = crate::print::run(key, &setup, job, copies);
    #[cfg(debug_assertions)]
    eprintln!("print: {outcome:?}");
    match outcome {
        crate::print::Outcome::Failed => message("Printing failed."),
        crate::print::Outcome::NoPrinter => message("Unable to retrieve printer information from the system."),
        _ => {}
    }
}

/// File, Print's job for document `i` (key `key`): the `chosen` pages of `pages` (None for a page left out), with
/// the interline print when `interline`; with the printer setup it prints with, and whether that is the global one
/// because the document's printer is not valid here (message 2696). Save As PDF draws the same job.
fn print_job(i: usize, key: u64, pages: &[bc_core::format::Page], chosen: &[Option<usize>], interline: bool) -> (crate::print::Job, crate::print::PrinterSetup, bool) {
    app::with(|a| {
        let doc = &a.docs[i];
        let braille = doc.kind == DocKind::Braille;
        let f = &a.settings.fonts;
        // The page text prints in the document's view font (observed, spec A16.1), in its printing face: the Print
        // font's face, BrailleCraft's own braille or SimBraille font for the display encoding (the fonts the program
        // ships, not the face chosen for the screen), or the Moon font for a Moon table.
        let view = match doc.view.font {
            ViewFont::Print => 0,
            ViewFont::Braille => 1,
            ViewFont::SimBraille => 2,
        };
        let page_font = bc_core::print_geometry::PageFont::of(view, &doc.tables[0], app::moon_installed());
        let face = match page_font {
            bc_core::print_geometry::PageFont::Braille => a.encoding().font_family("Braille"),
            bc_core::print_geometry::PageFont::SimBraille => a.encoding().font_family("SimBraille"),
            _ => page_font.printing_face().map_or_else(|| f.print_face.clone(), str::to_string),
        };
        let size = (!f.print_auto).then_some(if doc.view.font == ViewFont::Print { f.print_output_size } else { f.braille_output_size });
        // Line numbers (spec 24 3d, A16.5): a braille document with the setting on, in coded view too, in the
        // document window's font at its screen size.
        let line_numbers = braille && a.settings.view_prefs.line_numbers;
        let (number_face, number_size) = a.view_face(i, &doc.view);
        let enc = a.encoding();
        let styles = translation::style_table(&doc.styles);
        let pages_rc: Vec<Option<std::rc::Rc<bc_core::format::Page>>> = chosen.iter().map(|p| p.map(|p| std::rc::Rc::new(pages[p].clone()))).collect();
        let interline_lines = if interline {
            pages_rc
                .iter()
                .map(|p| match p {
                    Some(p) => p
                        .lines
                        .iter()
                        .map(|l| {
                            let t = l.text.trim_end();
                            (!t.trim().is_empty())
                                .then(|| translation::back(&doc.tables[2..], &Shown::plain(t), enc, &styles).ok().map(|s| s.text))
                                .flatten()
                        })
                        .collect(),
                    None => Vec::new(),
                })
                .collect()
        } else {
            Vec::new()
        };
        // The document's printer when the system still has it, else message 2696 and the global printer (spec 24).
        let (setup, fallback) = match doc.printer.clone() {
            Some(s) if crate::print::printer_valid(key, &s) => (s, false),
            Some(_) => (a.settings.printer.clone(), true),
            None => (a.settings.printer.clone(), false),
        };
        let job = crate::print::Job {
            title: doc.name.clone(),
            pages: pages_rc,
            interline: interline_lines,
            page_font,
            face,
            size,
            lines: doc.lines.max(1) as usize,
            chars: doc.cells.max(1) as usize,
            line_numbers,
            number_face,
            number_size,
            margins: setup.margins_stored.then_some(setup.margins),
            attributes: bc_core::format::text_attributes(&doc.shown()),
            structure: bc_core::structure::Structure::of(&doc.shown()),
            language: crate::ebraille::table_defaults(&doc.tables).0.and_then(|l| bc_core::table_list::language_tag(&l, braille)),
        };
        (job, setup, fallback)
    })
}

/// File, Emboss (dialog 1039, spec 25 2a): the document's laid-out pages in the chosen range, `copies` times,
/// through its embosser setup's byte pipeline to the setup's output.
fn emboss() {
    emboss_with(None);
}

/// File, Emboss; with `skip` (a number of copies), the dialog is skipped and every page embossed, as the command
/// line's /braille does (spec 26 section 26.5.3). The checks before a job are made either way.
pub fn emboss_with(skip: Option<u32>) {
    use crate::embosser as emb;
    let Some((i, name, setup_name, layout, cells, lines, caret, selection)) = app::with(|a| {
        a.active.map(|i| {
            let d = &a.docs[i];
            // The form check counts double-size print as interline print (spec A17.14 list 7 item 1).
            let double_size = d.file_settings.get(108 + 11).is_some_and(|b| *b != 0);
            let layout = crate::embosser::Layout { double_size, ..d.layout.clone() };
            let (f, t) = d.selection();
            (i, d.name.clone(), d.embosser.clone(), layout, d.cells, d.lines, d.caret() as i64, (f as i64, t as i64))
        })
    }) else {
        return;
    };
    // The checks before a job, in the order of spec 25 9.1: a setup chosen (2892), the document's paper
    // size defined on that embosser (2364, the job stops), its layout fitting that paper (2362, a question).
    // A document opened with a setup that is not kept has none (spec 25 10.1). INFERENCE: a document whose setup is
    // removed while it is open is treated as having no setup chosen (spec A17.7).
    use bc_core::emboss_setup::{check, does_not_fit_message, form_not_defined_message, Check, NO_SETUP_MESSAGE};
    let Some(setup) = Some(&setup_name).filter(|n| !n.is_empty()).and_then(|n| emb::load_setup(n)) else {
        message(NO_SETUP_MESSAGE);
        return;
    };
    let ready = emb::with_catalog(|cat| match cat {
        Err(e) => Err(e.to_string()),
        Ok(cat) => emb::find_model(cat, &setup.model).cloned().ok_or_else(|| bc_core::mark!("Embosser not found.").to_string()),
    });
    let model = match ready {
        Ok(m) => m,
        Err(e) => {
            message(&e);
            return;
        }
    };
    let (shown_setup, shown_form) = (setup.shown_name(), emb::form_name(&layout.form));
    match check(&setup, &model, &layout, cells, lines) {
        Check::FormNotDefined => {
            message(&form_not_defined_message(&shown_setup, &shown_form, cells, lines));
            return;
        }
        Check::DoesNotFit if !yes_no(&does_not_fit_message(&shown_setup, &shown_form, cells, lines)) => return,
        _ => {}
    }
    let mut pages = app::with(|a| {
        let shown = a.docs[i].shown();
        a.laid_out(i, &shown)
    });
    // A TranSend SE embosser has its own File Emboss dialog (1038) with the pass choices (spec 25 17.1): Write Ink
    // Print and Braille (17), Write Ink Print Only (18), Write Braille Only (19); at open 19 when the document has no
    // interline print, else 17. The choice sets the document's interline print value (1 for 17 and 18, 2 for 19) and
    // the job's passes.
    use bc_core::ink::PassChoice;
    // Dialog 1038 only when the setup also names an ink printer (audit print-emboss E13); else the plain 1039.
    let transend = model.flag("TranSend") && !setup.ink_printer.trim().is_empty();
    let mut layout = layout;
    let (copies, chosen, flags): (u32, Vec<Option<usize>>, u32) = match skip {
        Some(copies) => (copies, (0..pages.len()).map(Some).collect(), bc_core::ink::ALL_PASSES),
        None => {
            let d = open_dialog(if transend { 1038 } else { 1039 }, None);
            d.set_text(7, "1");
            wire_page_range(&d, EMBOSS_RANGE, (14, 15));
            // No page-number range when two pages carry the same page number.
            d.enable(12, !bc_core::format::numbers_repeat(&pages));
            d.set_text(23, &setup.shown_name());
            d.set_text(25, &emb::form_name(&layout.form));
            if transend {
                d.set_text(21, &setup.ink_printer);
                d.set_radio(&[17, 18, 19], if layout.interline == 0 { 2 } else { 0 });
            }
            let picked = loop {
                if d.show() != 1 {
                    d.destroy();
                    return;
                }
                let Some(copies) = copies_field(&d, 7) else { continue };
                let Some((chosen, part)) = chosen_pages(&d, EMBOSS_RANGE, (14, 15), &pages, i, caret, selection) else { continue };
                if let Some(part) = part {
                    pages = part;
                }
                if !transend {
                    break (copies, chosen, bc_core::ink::ALL_PASSES);
                }
                let choice = match d.radio(&[17, 18, 19]) {
                    Some(1) => PassChoice::InkOnly,
                    Some(2) => PassChoice::BrailleOnly,
                    _ => PassChoice::InkAndBraille,
                };
                // Cancel on the unsupported ink printer message leaves the dialog open.
                if choice != PassChoice::BrailleOnly && !emb::ink_printer_accepted(&setup, ok_cancel) {
                    continue;
                }
                layout.interline = if choice == PassChoice::BrailleOnly { 2 } else { 1 };
                app::with(|a| a.docs[i].layout.interline = layout.interline);
                break (copies, chosen, choice.flags());
            };
            d.destroy();
            picked
        }
    };
    let (ink_pass, braille_pass) = bc_core::ink::passes(flags, &setup.ink_printer, layout.interline != 0);
    // The pages as North American ASCII braille, which the byte pipeline takes: the document's text is in the
    // display encoding (Global, Internationalization), so each character goes to its cell and that cell's character.
    let sides: Vec<Option<Vec<String>>> = app::with(|a| {
        let enc = a.encoding();
        chosen
            .iter()
            .map(|p| {
                p.map(|p| {
                    // A picture goes as its rows (bc_core::picture::side_lines), already braille ASCII.
                    bc_core::picture::side_lines(&pages[p], |t| {
                        enc.text_to_cells(t)
                            .chars()
                            .map(|c| match (c as u32).checked_sub(0x2800).filter(|n| *n < 64) {
                                Some(cell) => bc_core::emboss::NA_CELLS[cell as usize] as char,
                                None => c,
                            })
                            .collect()
                    })
                })
            })
            .collect()
    });
    // Each side's page by its own number, for the progress window.
    let labels: Vec<Option<String>> = chosen.iter().map(|p| p.and_then(|p| pages.get(p)).map(|page| page.number.label())).collect();
    // A SuppressFeedPrompts setting that is not 0 skips the prompts between passes (spec 25 17.5).
    let suppressed = crate::settings_store::get(crate::settings_store::ROOT, "SuppressFeedPrompts").is_some_and(|v| v.trim() != "0" && !v.trim().is_empty());
    // The output is opened first, before any pass (audit print-emboss E14): Write to
    // File with no name asks for the file (its title and filter, strings 10044 and 10046), offering no name, and asks
    // again while the file chosen cannot be made, with the system's own text; Cancel ends the job quietly. A failed
    // job ends with its own message and then message 2694 (E15).
    let target = match emb::target(&setup, &model) {
        Some(t) => t,
        None => loop {
            let f = crate::dlg::over();
            let dialog = FileDialog::builder(&f)
                .with_message(&bc_core::tr!("Emboss to File"))
                .with_wildcard(&tr_file_types(bc_core::mark!("Embossed Braille File (*.ebf)|*.ebf")))
                .with_style(FileDialogStyle::Save | FileDialogStyle::OverwritePrompt)
                .build();
            let path = (dialog.show_modal() == wxdragon::id::ID_OK).then(|| dialog.get_path()).flatten();
            dialog.destroy();
            let Some(path) = path else { return };
            match std::fs::File::create(&path) {
                Ok(_) => break bc_core::emboss_out::Target::File(path.into()),
                Err(e) => {
                    let text = e.to_string();
                    message(&if text.trim().is_empty() { bc_core::tr!("Cannot write to {path}", path) } else { text });
                }
            }
        },
    };
    // The ink pass first, to the setup's ink printer (spec 25 14.5 and 17): a printer that cannot be printed to ends
    // the job with message 2382, as a failed first pass does.
    if ink_pass {
        let job = ink_job(i, &name, &setup, &model, &layout, cells, &pages, &chosen, &sides);
        match crate::print::run_ink(&setup.ink_printer, job, copies) {
            crate::print::Outcome::Printed => {}
            crate::print::Outcome::Cancelled => return,
            _ => {
                let detail = bc_core::tr!("the ink printer \"{}\" could not be printed to", setup.ink_printer);
                message(&bc_core::emboss_out::Failure::Printer(detail).message());
                message("Printing failed.");
                return;
            }
        }
        // Before the braille pass, prompt 3781 with OK and Cancel; Cancel ends the job.
        if braille_pass && !suppressed && !ok_cancel("Place the printed copy in the Braille printer to emboss the document.") {
            return;
        }
    }
    if !braille_pass {
        return;
    }
    let mut options = emb::job_options(&setup, &model, &layout, cells, lines, copies);
    if options.ink.is_some() {
        options.ink = Some(own_ink(i, &options, &layout, &pages, &chosen, &sides));
    }
    if layout.banner {
        options.banner = Some(bc_core::emboss_banner::side(&name, &emb::banner_date(), copies, cells, lines));
    }
    // The Interpoint 55 renders its own dots (spec B30).
    if setup.driver(&model) == bc_core::emboss_p55::DRIVER {
        if let Some(form) = model.forms.iter().find(|f| f.id.eq_ignore_ascii_case(&layout.form)).or(model.forms.first()) {
            let progress = EmbossProgress::open(&name);
            progress.status(28000, 0);
            let sent = emb::elekul_job(&setup, form, &options, &sides, copies, &target)
                .and_then(|job| match send_by_page(&progress, &target, None, &name, false, job, &labels) {
                    // Cancelled while the embosser was waited for: nothing said.
                    Ok(()) | Err(bc_core::emboss_out::Failure::Cancelled) => Ok(()),
                    Err(e) => Err(e.message()),
                });
            progress.close();
            if let Err(e) = sent {
                message(&e);
                message("Printing failed.");
            }
            return;
        }
    }
    // A Tiger (not in Legacy Mode) to a printer is driven through the system's printer driver, which embosses what is
    // drawn (spec 06 section 9.6): each side is drawn as its dots, text and pictures alike, on every system.
    if let (bc_core::emboss_setup::TIGER_DRIVER, bc_core::emboss_setup::Output::Printer(printer)) = (setup.driver(&model), &setup.output) {
        // Hundredths of a millimetre to twips (1440 to the inch, 2540 hundredths).
        let twips = |v: u32| (i64::from(v) * 1440 / 2540) as i32;
        let own = bc_core::emboss::TigerOwn::read(|k| crate::settings_store::get(bc_core::emboss::TigerOwn::SECTION, k));
        let sheet = bc_core::emboss_setup::tiger_sheet(&model, &layout, &own);
        // With a banner page the copies are drawn, as the printer would make the banner with each.
        let (drawn, copies) = if options.banner.is_some() { (copies, 1) } else { (1, copies) };
        // The print, on a Tiger that prints ink: 12 point Times New Roman unless the settings say another (FUN_10042010).
        let (dots, ink_pages) = bc_core::emboss::tiger_job(&options, &sheet, &sides, drawn);
        let dots = dots.into_iter().map(|p| p.into_iter().map(|(x, y)| (twips(x), twips(y))).collect()).collect::<Vec<_>>();
        // INFERENCE: 1.5 mm dots; the driver turns what is drawn into its own dots.
        let job = crate::print::InkJob { title: name.clone(), pages: ink_pages, face: own.face, height: own.size * 2, dots, dot: twips(150) };
        // The driver's own Single Side / Interpoint setting follows the job; where it cannot be set, that is said and
        // the job goes on.
        #[cfg(windows)]
        for text in crate::tiger_driver::set_interpoint(printer, options.interpoint) {
            message(&text);
        }
        if !matches!(crate::print::run_ink(printer, job, copies), crate::print::Outcome::Printed | crate::print::Outcome::Cancelled) {
            message(&bc_core::emboss_out::Failure::Printer(bc_core::tr!("the printer \"{printer}\" could not be printed to", printer)).message());
            message("Printing failed.");
        }
        return;
    }
    // A ManualInterpoint embosser with interpoint on embosses the fronts, then after prompt 3761 the backs (spec 25
    // 19): two braille passes, each a whole job to the same output; to a file the second pass replaces the first.
    use bc_core::emboss::Sides;
    let manual = model.flag("ManualInterpoint") && options.interpoint && flags & 8 != 0;
    let passes: &[Sides] = if manual { &[Sides::Fronts, Sides::Backs] } else { &[Sides::All] };
    // The progress window (dialog 28000, modeless): the job's name, and its status: "Starting Document", then
    // "Embossing Page N" before each page, "Cancelling..." once cancelled. Cancel, the close box, Enter, Space and
    // Escape cancel; the job stops at the next page.
    let progress = EmbossProgress::open(&name);
    // Advanced, Prompt for new sheet: message 3783 before each page; Cancel ends the job (FUN_1003d050).
    // A PED-30 on a serial port tells that a sheet is in, which is waited for in place of the message.
    let tells = matches!(&target, bc_core::emboss_out::Target::Port { name, plate: Some(_), .. } if !crate::ftdi::is_device(name));
    let prompt = setup.prompt_new_sheet && !suppressed && !tells;
    let mut failed = false;
    for (n, &which) in passes.iter().enumerate() {
        if n > 0 && !suppressed && !ok_cancel("Please re-insert the stack of embossed sheets to emboss the second side.") {
            progress.cancel();
            break;
        }
        if progress.cancelled() {
            break;
        }
        progress.status(28000, 0);
        // A port that is an FTDI device is written through the FTDI library (spec 25 21.1); the Typewriter driver
        // sends messages with the embosser's status and answer around each (21.2). The status and answer need the
        // FTDI connection, which alone can answer; to any other output (a file, a printer queue, a serial or
        // parallel port) the Typewriter messages go as their bytes, without the status and answer: BrailleCraft's
        // own choice, as that output has no answer to wait for (spec A17.9).
        let ftdi = match &target {
            bc_core::emboss_out::Target::Port { name, .. } if crate::ftdi::is_device(name) => Some(name.clone()),
            _ => None,
        };
        let sent = if options.typewriter {
            let messages = bc_core::emboss::typewriter_job(&options, &sides, copies, which);
            match &ftdi {
                Some(device) => crate::ftdi::send_typewriter(device, &messages),
                None => {
                    let keep: bc_core::emboss_net::Keep = &mut || !progress.cancelled();
                    bc_core::emboss_out::Output::open_with(&target, &name, keep).and_then(|mut o| {
                        o.write_with(&messages.concat(), keep)?;
                        o.finish_with(keep)
                    })
                }
            }
        } else {
            send_by_page(&progress, &target, ftdi.as_deref(), &name, prompt, bc_core::emboss::job_pieces(&options, &sides, copies, which), &labels)
        };
        // Cancelled while the job waited on a network embosser: the job ends there, with nothing said.
        if sent == Err(bc_core::emboss_out::Failure::Cancelled) {
            progress.cancel();
            break;
        }
        if let Err(e) = sent {
            progress.close();
            message(&e.message());
            failed = true;
            break;
        }
    }
    progress.close();
    if failed {
        message("Printing failed.");
    }
}

/// The embossing progress window (dialog 28000), shown without stopping the program while a job is sent.
struct EmbossProgress {
    d: Dlg,
    cancelled: std::rc::Rc<std::cell::Cell<bool>>,
}

impl EmbossProgress {
    /// Opens the window over the main window, centred across and a third of the way down, with the job's name in
    /// label 11.
    fn open(name: &str) -> EmbossProgress {
        let d = open_dialog(28000, None);
        d.set_text(11, name);
        d.set_text(12, "");
        d.place_third();
        let cancelled = std::rc::Rc::new(std::cell::Cell::new(false));
        let c = cancelled.clone();
        d.on_button(2, move || c.set(true));
        let c = cancelled.clone();
        d.dialog.on_close(move |_| c.set(true));
        // Enter, line feed, Space and Escape cancel too.
        if let Some(b) = d.win(2).and_then(|w| w.as_widget::<Button>()) {
            let c = cancelled.clone();
            b.on_key_down(move |e| {
                if let WindowEventData::Keyboard(k) = &e {
                    match k.get_key_code().unwrap_or(0) {
                        13 | 10 | 32 | 27 | 370 => c.set(true),
                        _ => k.event.skip(true),
                    }
                }
            });
        }
        d.dialog.show(true);
        d.dialog.raise();
        if let Some(b) = d.win(2) {
            b.set_focus();
        }
        EmbossProgress { d, cancelled }
    }

    /// Label 12 set to message `msgid`'s text for page `page` (bc_core::emboss::progress_text); the events waiting
    /// are then handled, so the window shows it and Cancel can be pressed.
    fn status(&self, msgid: u32, page: usize) {
        self.status_of(msgid, page, None);
    }

    /// `status`, the page named by its own number `label` (a letter and number, or a roman numeral).
    fn status_of(&self, msgid: u32, page: usize, label: Option<&str>) {
        self.d.set_text(12, &bc_core::emboss::progress_text(msgid, page, label));
        unsafe { wxdragon_sys::wxd_App_HandlePendingEvents() };
    }

    fn cancelled(&self) -> bool {
        unsafe { wxdragon_sys::wxd_App_HandlePendingEvents() };
        self.cancelled.get()
    }

    fn cancel(&self) {
        self.cancelled.set(true);
        self.status(28004, 0);
    }

    fn close(&self) {
        self.d.dialog.show(false);
        self.d.dialog.destroy();
    }
}

/// Sends a braille pass a page at a time to `target` (or the FTDI device `ftdi`): before each page the progress
/// window shows "Embossing Page N" (after the message asking for a new sheet, with `prompt`) and Cancel is looked at; a cancelled job shows "Cancelling..." and is ended
/// with what was sent. A network embosser that is not taking data is waited for with Cancel looked at too
/// (Failure::Cancelled).
fn send_by_page(
    progress: &EmbossProgress,
    target: &bc_core::emboss_out::Target,
    ftdi: Option<&str>,
    title: &str,
    prompt: bool,
    job: bc_core::emboss::JobPieces,
    labels: &[Option<String>],
) -> Result<(), bc_core::emboss_out::Failure> {
    use bc_core::emboss_out::Output;
    enum Sink {
        Out(Output),
        Device(crate::ftdi::Device),
    }
    let mut sink = match ftdi {
        Some(d) => Sink::Device(crate::ftdi::Device::open(d)?),
        None => Sink::Out(Output::open_with(target, title, &mut || !progress.cancelled())?),
    };
    let write = |sink: &mut Sink, bytes: &[u8]| match sink {
        // Once cancelled between pages, the job's end is still given a few seconds to go.
        Sink::Out(o) => {
            let was = progress.cancelled();
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            o.write_with(bytes, &mut || if was { std::time::Instant::now() < until } else { !progress.cancelled() })
        }
        Sink::Device(d) => crate::ftdi::send_piece(d, bytes),
    };
    write(&mut sink, &job.start)?;
    for (page, bytes) in &job.sides {
        if progress.cancelled() || (prompt && !ok_cancel(bc_core::mark!("Please insert the next braille sheet."))) {
            progress.cancel();
            break;
        }
        // The page by its own number (p2, III), as the reference's window names it; a blank side has none.
        let label = page.checked_sub(1).and_then(|k| labels.get(k)).and_then(|l| l.as_deref());
        progress.status_of(28002, *page, label);
        if let Sink::Out(o) = &mut sink {
            match o.wait_sheet(&mut || !progress.cancelled()) {
                Err(bc_core::emboss_out::Failure::Cancelled) => {
                    progress.cancel();
                    break;
                }
                done => done?,
            }
        }
        write(&mut sink, bytes)?;
    }
    write(&mut sink, &job.end)?;
    match sink {
        Sink::Out(o) => o.finish_with(&mut || !progress.cancelled()),
        Sink::Device(_) => Ok(()),
    }
}

/// The ink pass of an embossing job (spec 25 14.3, 14.5, 17.4 and 17.7): for each chosen page, in the job's order,
/// the print of each run of cells of its lines, the document's back-translation of the run (or a row of full stops
/// for a fill row), placed in twips by the setup's ink adjustments and the page layout, in the setup's interline font
/// at the size TranSend SE Font Size gives. With interpoint, even-numbered pages are back pages.
#[allow(clippy::too_many_arguments)]
fn ink_job(
    i: usize,
    name: &str,
    setup: &crate::embosser::Setup,
    model: &bc_core::embossers::Model,
    layout: &crate::embosser::Layout,
    cells: u32,
    pages: &[bc_core::format::Page],
    chosen: &[Option<usize>],
    sides: &[Option<Vec<String>>],
) -> crate::print::InkJob {
    use bc_core::ink;
    let key = ink::ink_font_key(setup.transend_font_size);
    let section = format!("Embosser\\TranSend\\{key}");
    let setting = |k: &str| crate::settings_store::get(&section, k).and_then(|v| v.trim().parse::<i32>().ok());
    let (height, vshift) =
        ink::ink_font(setup.transend_font_size, model.driver() == "Emb_IndexEmbosserDriver", setting("ink_font_size"), setting("ink_vshift"));
    let prog = |cid: i32| setup.device_other.iter().find(|(c, _)| *c == cid).and_then(|(_, v)| v.trim().parse::<i32>().ok()).unwrap_or(0);
    let form = model.forms.iter().find(|f| f.id == layout.form);
    let place = ink::Placement {
        binding: layout.binding as i32,
        left_prog: prog(27),
        top_margin: layout.top_margin as i32,
        top_prog: prog(33),
        cells: cells as i32,
        form_cells: form.map_or(cells as i32, |f| f.maximum.0 as i32),
        form_width: form.map_or(85, |f| f.width as i32),
        adjust_h: setup.ink_adjust_h,
        adjust_v: setup.ink_adjust_v,
        vshift,
    };
    let ink_pages = with_ink_runs(i, layout, pages, chosen, sides, |runs, back, char_at, print| ink::page_items(runs, &place, back, char_at, print));
    crate::print::InkJob { title: name.to_string(), pages: ink_pages, face: setup.interline_font.clone(), height, dots: Vec::new(), dot: 0 }
}

/// The print of each side's lines, for an embosser that prints it itself (bc_core::emboss_ink), each run at its cell;
/// for one that takes the print as a picture, drawn too: in Tahoma, as its driver has it, or a face close to it.
fn own_ink(i: usize, options: &bc_core::emboss::Options, layout: &crate::embosser::Layout, pages: &[bc_core::format::Page], chosen: &[Option<usize>], sides: &[Option<Vec<String>>]) -> bc_core::emboss_ink::Ink {
    let prints = with_ink_runs(i, layout, pages, chosen, sides, |runs, _, char_at, print| bc_core::ink::prints(runs, char_at, print));
    let drawn = match options.own.as_ref().and_then(|o| o.strips()) {
        Some(strips) => {
            let catalog = crate::fonts::catalog();
            let face = ["Tahoma", "Verdana", "Liberation Sans"].iter().find_map(|f| catalog.resolve(f, "Regular")).and_then(|(info, _)| catalog.face_data(&info).ok());
            let font = face.as_ref().map(|d| (d.bytes(), d.index()));
            prints.iter().map(|side| side.iter().map(|line| bc_core::emboss_ink::draw_line(font, line, strips)).collect()).collect()
        }
        None => Vec::new(),
    };
    bc_core::emboss_ink::Ink { sides: prints, drawn }
}

/// What `place` makes of each side's runs of cells, given the runs, whether the side is a back, the document's
/// character at a place and the print of a run (spec 25 20.2 and 20.3); nothing for a blank side.
fn with_ink_runs<T>(
    i: usize,
    layout: &crate::embosser::Layout,
    pages: &[bc_core::format::Page],
    chosen: &[Option<usize>],
    sides: &[Option<Vec<String>>],
    place: impl Fn(&[Vec<bc_core::ink::Run>], bool, &dyn Fn(usize) -> Option<char>, &mut dyn FnMut(usize, &bc_core::ink::Run) -> String) -> Vec<T>,
) -> Vec<Vec<T>> {
    use bc_core::ink;
    app::with(|a| {
        let doc = &a.docs[i];
        let enc = a.encoding();
        let styles = translation::style_table(&doc.styles);
        // The document's text, which the layout's map points into (spec 25 20.1).
        let text = doc.shown();
        let chars: Vec<char> = text.text.chars().collect();
        chosen
            .iter()
            .zip(sides)
            .enumerate()
            .map(|(k, (page, side))| {
                let (Some(p), Some(lines)) = (page, side) else { return Vec::new() };
                let page = &pages[*p];
                let shown: Vec<Vec<char>> = page.lines.iter().map(|l| l.text.chars().collect()).collect();
                // The end of the text a cell came from: its place and one more, as each character of the text is one
                // stored character (spec A17.8).
                let end_of = |p: usize| Some((p + 1).min(chars.len()));
                let runs: Vec<Vec<ink::Run>> = lines
                    .iter()
                    .enumerate()
                    .map(|(n, line)| ink::runs_mapped(line, page.lines.get(n).map(|l| &l.sources), &end_of))
                    .collect();
                let back = layout.interpoint && (k + 1) % 2 == 0;
                place(&runs, back, &|p| chars.get(p).copied(), &mut |n, run| {
                    // A run of document text: the back-translation of its span of the text, codes and all; else the
                    // run's cells as the document shows them (spec 25 20.3). Codes then give their ink text (20.4).
                    let source = match run.source {
                        Some((s, e)) => text.slice(s, e),
                        None => Shown::plain(&shown.get(n).map(|l| l.iter().skip(run.start).take(run.cells.chars().count()).collect::<String>()).unwrap_or_default()),
                    };
                    translation::back(&doc.tables[2..], &source, enc, &styles).map(|s| ink::without_codes(&s)).unwrap_or_default()
                })
            })
            .collect()
    })
}

/// File, Translate: a NEW document made from the open one, which is left untouched. A print document becomes a
/// braille document (forward translation), a braille document a print document (back-translation). The whole
/// document goes through the engine in one run; the result keeps the codes, and its
/// lines and pages are laid out from them.
fn translate_document() {
    // A document File, Translate made is translated after a question, until "Do not display this warning again" is
    // checked with Yes.
    if app::with(|a| a.doc().is_some_and(|d| d.translated)) && !translate_again() {
        return;
    }
    // A table BrailleCraft does not have: another is offered; without one there is nothing to translate with.
    if choose_missing_table() == Some(false) {
        return;
    }
    if let Err(e) = translate_active() {
        if !e.is_empty() {
            message(&e);
        }
    }
}

/// The warning (dialog 1053) before a translation is translated: whether to go on.
fn translate_again() -> bool {
    const KEPT: (&str, &str) = ("Mutable", "AlreadyTranslatedWarning");
    if settings_store::kept_answer(KEPT.0, KEPT.1) == Some(1) {
        return true;
    }
    let d = open_dialog(1053, None);
    d.on_button(5, {
        let dialog = d.dialog;
        move || dialog.end_modal(wxdragon::id::ID_OK)
    });
    let yes = d.show_focused(5) == 1;
    if yes && d.checked(7) {
        settings_store::keep_answer(KEPT.0, KEPT.1, 1);
    }
    d.destroy();
    yes
}

/// File, Translate on the active document: the new document's key, or the message saying why none was made (empty
/// when there is no document).
pub fn translate_active() -> Result<u64, String> {
    let Some(key) = app::with(|a| a.doc().map(|d| d.key)) else {
        return Err(String::new());
    };
    translate_from(translate_input(key).ok_or_else(String::new)?)
}

/// What File, Translate reads from a document: its text with codes, its kind, tables, initial codes, template,
/// styles, page numbering, name and whether it is untitled. The command line takes these out of a document and
/// closes it before the translation is made, so a book and its translation are not both laid out at once (plan
/// line L1).
pub struct TranslateInput {
    text: bc_core::doctext::Shown,
    kind: DocKind,
    tables: [String; 4],
    caret: usize,
    template: String,
    styles: Vec<Style>,
    /// The document's music files, which the translation keeps (bc_core::music).
    music: Vec<(usize, u16, Vec<u8>)>,
    numbers: [u32; 5],
    name: String,
    untitled: bool,
    /// What the translation keeps besides: the embosser setup with its layout and page (cells, lines), the printer page
    /// (lines, characters), the hyphenation, and the settings as the file keeps them (the contents settings).
    embosser: String,
    layout: crate::embosser::Layout,
    emb_page: (u32, u32),
    print_page: (u32, u32),
    print_page_own: bool,
    hyphen: app::Hyphen,
    settings: Vec<u8>,
    ebraille: bc_core::ebraille::Metadata,
}

/// The translation inputs of the document with this key.
pub fn translate_input(key: u64) -> Option<TranslateInput> {
    app::with(|a| {
        let d = &a.docs[a.index_of(key)?];
        Some(TranslateInput {
            text: d.shown(),
            kind: d.kind,
            tables: d.tables.clone(),
            caret: d.caret(),
            template: d.template.clone(),
            styles: d.styles.clone(),
            music: bc_core::music::carried(&d.file_sections),
            numbers: d.page_numbers,
            name: d.name.clone(),
            untitled: d.untitled,
            embosser: d.embosser.clone(),
            layout: d.layout.clone(),
            emb_page: if d.kind == DocKind::Braille { (d.cells, d.lines) } else { d.emb_page },
            print_page: if d.kind == DocKind::Braille { d.print_page } else { (d.lines, d.cells) },
            print_page_own: d.print_page_own,
            hyphen: d.hyphen,
            settings: d.file_settings.clone(),
            ebraille: d.ebraille.clone(),
        })
    })
}

/// Bytes of text from which a translation takes a second or so and gets a progress window when it does.
const LONG_TRANSLATION: usize = 100_000;

/// Runs a translation of `len` characters: a long one on a thread of its own, which reads its own tables, with a
/// progress window titled `title`.
fn translating<T: Send>(title: &str, len: usize, make: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    match translation::folder().filter(|_| len > LONG_TRANSLATION) {
        Some(tables) => crate::wait::run(title, bc_core::mark!("Translating the document..."), || translation::load(&tables).and_then(|_| make())),
        None => {
            let _cursor = BusyCursor::new(None);
            make()
        }
    }
}

/// File, Translate from a document's inputs: the new document's key, or the message saying why none was made.
pub fn translate_from(input: TranslateInput) -> Result<u64, String> {
    let TranslateInput { text, kind, tables, caret, template, styles, music, numbers, name, untitled, embosser, layout, emb_page, print_page, print_page_own, hyphen, settings, ebraille } = input;
    let style_table = translation::style_table(&styles);
    if text.text.is_empty() {
        return Err(bc_core::mark!("The file that you are trying to translate is empty.").into());
    }
    let enc = app::with(|a| a.encoding());
    let to_braille = kind == DocKind::Print;
    let make = || {
        if to_braille {
            translation::forward_at(&tables[..2], &text, Some(caret), enc, &style_table)
        } else {
            translation::back_at(&tables[2..], &text, Some(caret), enc, &style_table)
        }
    };
    let (out, caret) = translating("BrailleCraft", text.text.len(), make).map_err(|e| bc_core::tr!("Translation failed: {e}", e))?;
    let new_name = (!untitled).then(|| {
        // Without its file type: what stands after the last dot, when it looks like one.
        let file_type = |ext: &str| (1..=5).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric());
        let stem = name.rsplit_once('.').filter(|(stem, ext)| !stem.is_empty() && file_type(ext)).map_or(name.as_str(), |(stem, _)| stem);
        format!("{stem}{}", if to_braille { ".brf" } else { ".txt" })
    });
    let key = documents::new_document(if to_braille { DocKind::Braille } else { DocKind::Print }, new_name, &out);
    app::with(|a| {
        if let Some(i) = a.index_of(key) {
            a.docs[i].tables = tables.clone();
            a.docs[i].template = template.clone();
            a.docs[i].styles = styles.clone();
            a.docs[i].page_numbers = numbers;
            a.docs[i].file_sections = music;
            a.docs[i].file_settings = settings;
            a.docs[i].ebraille = ebraille;
            a.docs[i].translated = true;
            a.docs[i].select_doc(caret, caret);
            a.docs[i].embosser = embosser;
            a.docs[i].layout = layout;
            a.docs[i].emb_page = emb_page;
            a.docs[i].print_page = print_page;
            a.docs[i].print_page_own = print_page_own;
            a.docs[i].hyphen = hyphen;
            (a.docs[i].cells, a.docs[i].lines) = if to_braille { emb_page } else { (print_page.1, print_page.0) };
            a.docs[i].dirty = true;
        }
    });
    locator_after_open(key);
    Ok(key)
}

// ------------------------------------------------------------------ Edit

fn edit_standard(id: i32) {
    let area = app::with(|a| {
        let i = a.active?;
        documents::edit_command(a, i, id);
        Some(a.docs[i].area)
    });
    if let Some(area) = area {
        area.set_focus();
    }
}

fn toggle_highlight() {
    app::with(|a| {
        if let Some(d) = a.doc_mut() {
            // On, the selection starts anew at the caret; off, nothing is selected.
            let caret = d.caret();
            d.highlight_anchor = if d.highlight_anchor.is_none() { Some(caret) } else { None };
            d.ed.set_caret(caret);
        }
        if let Some(i) = a.active {
            a.show_area(i, None);
        }
        // The Keys field shows highlighting ("H"), rewritten on this command.
        a.update_status();
    });
}

/// Edit, Change Case (bc_core doctext change_case): the selection or the word at the caret; the
/// caret goes to the start of the range.
fn change_case() {
    let Some(((from_c, to_c), doc)) = app::with(|a| a.doc().map(|d| (d.selection(), d.shown()))) else { return };
    let Some((start, _, changes)) = doc.change_case(from_c, to_c) else { return };
    // Letter for letter, so the codes stay where they are.
    let mut chars: Vec<char> = doc.text.chars().collect();
    for &(p, c) in &changes {
        chars[p] = c;
    }
    let new = Shown { text: chars.into_iter().collect(), ..doc };
    app::with(|a| {
        if let Some(i) = a.active {
            a.put_text(i, &new);
        }
    });
    select_range(start as i64, start as i64);
}

/// Edit, Goto: a page, line and column of the laid-out pages, as the status line counts them.
/// Edit, Goto (dialog 1019): page, line and column checked in the dialog (not a number, below 1,
/// above the page count limit, the lines per page or the cells per line); a place with no cell asks 1004 and goes to
/// the closest one; "Use reference page number" (8) greys out line and column and goes to that print page number.
fn goto_position() {
    let Some((pages, pos, lines, cells, braille)) = app::with(|a| {
        let i = a.active?;
        let shown = a.docs[i].shown();
        let pages = a.laid_out(i, &shown);
        let d = &a.docs[i];
        Some((pages, d.caret(), d.lines.max(1) as i64, d.cells.max(1) as i64, d.kind == DocKind::Braille))
    }) else {
        return;
    };
    let (page, line, column) = bc_core::format::locate(&pages, pos);
    let d = open_dialog(1019, None);
    d.set_text(7, &page.to_string());
    d.set_text(10, &line.to_string());
    d.set_text(12, &column.to_string());
    d.set_checked(8, false);
    let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
    d.on_check(8, move || {
        let on = me.checked(8);
        for cid in 9..=12 {
            me.enable(cid, !on);
        }
    });
    d.check_on_ok(move |d| {
        const FIELDS: [(i32, &str, &str); 3] = [
            (7, bc_core::mark!("You cannot go to pages with numbers less than 1."), bc_core::mark!("The page number is too great.")),
            (10, bc_core::mark!("You cannot go to lines with numbers less than 1."), bc_core::mark!("The line number is too great.")),
            (12, bc_core::mark!("You cannot go to columns with numbers less than 1."), bc_core::mark!("The column is too great.")),
        ];
        let limits = [0x7fff_ffff, lines, cells];
        FIELDS.iter().zip(limits).find_map(|(&(field, low, high), max)| match d.number(field) {
            None => Some((field, bc_core::mark!("The number entered is not valid.").to_string())),
            Some(n) if n < 1 => Some((field, low.to_string())),
            Some(n) if n > max => Some((field, high.to_string())),
            Some(_) => None,
        })
    });
    let ok = d.show() == 1;
    let (page, l, c, reference) = (d.number(7), d.number(10), d.number(12), d.checked(8));
    d.destroy();
    let (true, Some(page), Some(l), Some(c)) = (ok, page, l, c) else { return };
    let (page, l, c) = (page as usize, l as usize, c as usize);
    if reference {
        match bc_core::format::reference_page_position(&pages, page as u32, braille) {
            Some(place) => select_range(place as i64, place as i64),
            None => message(&bc_core::tr!("Unable to go to reference page {page}.", page)),
        }
        return;
    }
    if let Some(place) = bc_core::format::exact_position(&pages, page, l, c) {
        select_range(place as i64, place as i64);
        return;
    }
    if !yes_no("You cannot go to that location in the document.  Would you like to go to the closest location?") {
        return;
    }
    match bc_core::format::closest_position(&pages, page, l, c, lines as usize) {
        Some((place, _)) => select_range(place as i64, place as i64),
        None => message("Unable to go to closest character."),
    }
}

/// What Edit, Find and Edit, Replace work on (spec 32): the active document's running text (codes marked), the caret
/// and the selection's anchor in it, whether there is a selection, whether it is a print document, whether it shows
/// codes, and its style names.
struct FindContext {
    running: String,
    caret: usize,
    anchor: usize,
    had_sel: bool,
    print: bool,
    codes: bool,
    styles: Vec<String>,
}

fn find_context() -> Option<FindContext> {
    app::with(|a| {
        a.doc().map(|d| {
            let shown = d.shown();
            let (f, t) = d.selection();
            let c = d.caret();
            let anchor = if c == f { t } else { f };
            let to_running = |p: usize| shown.slice(0, p).to_running().chars().count();
            FindContext {
                running: shown.to_running(),
                caret: to_running(c),
                anchor: to_running(anchor),
                had_sel: f != t,
                print: matches!(d.kind, DocKind::Print),
                codes: d.view.codes,
                styles: d.styles.iter().map(|s| s.name.clone()).collect(),
            }
        })
    })
}

/// The document place of running-text place `r`.
fn shown_place(running: &str, r: usize) -> i64 {
    Shown::from_running(&running.chars().take(r).collect::<String>()).text.chars().count() as i64
}

/// Puts `running` in the active document as one undo step.
fn put_running(running: &str) {
    let new_shown = Shown::from_running(running);
    app::with(|a| {
        if let Some(i) = a.active {
            a.put_text(i, &new_shown);
        }
    });
}

/// The questions of a search (spec 32 2.2, 2.3), Yes answering true.
fn search_question(q: find::Question) -> bool {
    yes_no(match q {
        find::Question::RestOfDocument => bc_core::mark!("BrailleCraft was unable to find the text within the selected area.  Would you like to search the rest of the document?"),
        find::Question::WrapToStart => bc_core::mark!("BrailleCraft has finished searching to the end of the document.  Would you like to continue searching at the beginning?"),
        find::Question::WrapToEnd => bc_core::mark!("BrailleCraft has finished searching to the beginning of the document.  Would you like to continue searching at the end?"),
    })
}

/// The search options of Find (case 8, backward 9, whole words 10, radios 12 to 14) and Replace (10, 11, 12, radios
/// 14 to 16) filled from `s` and enabled as spec 32 1.1 says: case sensitive only in a print
/// document and not for a style name, whole words not for a style name; choosing literal or wildcard enables both,
/// choosing style name disables both (case only in a print document).
fn search_options(d: &Dlg, s: &find::Search, case: i32, whole: i32, radios: [i32; 3], print: bool) {
    d.set_checked(case, s.match_case);
    d.set_checked(case + 1, s.backward);
    d.set_checked(whole, s.whole_words);
    d.set_radio(&radios, if s.stylename { 1 } else if s.wildcard { 2 } else { 0 });
    d.enable(case, print && !s.stylename);
    d.enable(whole, !s.stylename);
    for (k, r) in radios.into_iter().enumerate() {
        let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
        d.on_radio(r, move || {
            let style = k == 1;
            if !style || print {
                me.enable(case, !style);
            }
            me.enable(whole, !style);
        });
    }
}

/// The search the options say, for `text` (running text); a `*` before a code's end becomes the wildcard mark when
/// wildcards are chosen, as it is stored (spec 32 1.2).
fn read_search(d: &Dlg, text: String, case: i32, whole: i32, radios: [i32; 3]) -> find::Search {
    let r = d.radio(&radios).unwrap_or(0);
    let text = if r == 2 { text.replace("*\u{1f}", "\u{1b}\u{1f}") } else { text };
    find::Search {
        text,
        match_case: d.checked(case),
        backward: d.checked(case + 1),
        whole_words: d.checked(whole),
        stylename: r == 1,
        wildcard: r == 2,
        ..Default::default()
    }
}

/// The selection and caret a search starts from (spec 32 0.2), with no wrap and nothing found yet.
fn begin_search(s: &mut find::Search, cx: &FindContext) {
    s.had_selection = cx.had_sel;
    s.caret = cx.caret;
    s.anchor = cx.anchor;
    s.wrapped = false;
    s.selection_done = false;
    s.found = false;
}

/// A match found by Find or Find Again: the caret at its start, past the start code for a style name, nothing
/// selected (spec 32 2.6).
fn show_found(running: &str, m: &(usize, usize, Vec<(usize, usize)>), s: &find::Search) {
    let p = shown_place(running, if s.style { m.1 } else { m.0 });
    select_range(p, p);
}

fn find(again: bool) {
    let Some(cx) = find_context() else { return };
    let stored = app::with(|a| a.doc().map(|d| d.find.clone())).unwrap_or_default();
    if again && !stored.text.is_empty() {
        find_again(&cx, stored);
        return;
    }
    let d = open_dialog(1020, None);
    d.set_text(7, &find::running_to_field(&stored.text, cx.codes));
    // Six-key entry works in the field to find (A11.1 item 9).
    documents::six_key_field(&d, 7);
    search_options(&d, &stored, 8, 10, [12, 13, 14], cx.print);
    d.check_on_ok(|d| find::field_problem(&d.text(7), false).map(|m| (7, m)));
    let ok = d.show() == 1;
    let mut s = read_search(&d, find::field_to_running(&d.text(7)), 8, 10, [12, 13, 14]);
    d.destroy();
    if !ok {
        return;
    }
    // A style name searches for the style's start code; one whole style code typed is searched as it is.
    s.style = s.stylename && find::style_code_name(&s.text).is_none();
    begin_search(&mut s, &cx);
    let found = find::find(&cx.running, cx.caret, &mut s, cx.print, false, &mut search_question);
    app::with(|a| {
        if let Some(doc) = a.doc_mut() {
            doc.find = s.clone();
        }
    });
    match found {
        Some(m) => show_found(&cx.running, &m, &s),
        None => message("Text was not found in the document."),
    }
}

/// Edit, Find Again (spec 32 4): the remembered Find, one unit on from the caret; its state is not kept back.
fn find_again(cx: &FindContext, mut s: find::Search) {
    let from = find::step_from(&cx.running, cx.caret, &s, s.backward);
    match find::find(&cx.running, from, &mut s, cx.print, false, &mut search_question) {
        Some(m) => show_found(&cx.running, &m, &s),
        None => message("The text does not appear again in the document."),
    }
}

/// The find and replace texts of the Replace dialog as running text, and whether it is a style search (spec 32 1.3
/// steps 4 and 6): with style name chosen, a whole style code typed for find (and for replace, unless it is empty) is
/// taken as its bare name; it is a style search when both are names or both are codes.
fn replace_texts(d: &Dlg) -> (String, String, bool) {
    let mut find_r = find::field_to_running(&d.text(7));
    let mut with_r = find::field_to_running(&d.text(9));
    let stylename = d.radio(&[14, 15, 16]) == Some(1);
    if stylename {
        if let Some(name) = find::style_code_name(&find_r) {
            if with_r.is_empty() {
                find_r = name;
            } else if let Some(w) = find::style_code_name(&with_r) {
                find_r = name;
                with_r = w;
            }
        }
    }
    let style = stylename && find::style_code_name(&find_r).is_some() == find::style_code_name(&with_r).is_some();
    (find_r, with_r, style)
}

fn replace() {
    use std::cell::Cell;
    use std::rc::Rc;
    let Some(cx) = find_context() else { return };
    let (stored, stored_with) = app::with(|a| a.doc().map(|d| (d.replace.clone(), d.replace_with.clone()))).unwrap_or_default();
    let d = open_dialog(1021, None);
    // The replacement is shown only with the find text it belongs to (spec 32 1.3).
    let (s0, w0) = if stored.text.is_empty() { (find::Search::default(), String::new()) } else { (stored, stored_with) };
    d.set_text(7, &find::running_to_field(&s0.text, cx.codes));
    d.set_text(9, &find::running_to_field(&w0, cx.codes));
    search_options(&d, &s0, 10, 12, [14, 15, 16], cx.print);
    let proceed = Rc::new(Cell::new(true));
    let go = proceed.clone();
    let styles = cx.styles.clone();
    d.check_on_ok(move |d| {
        if let Some(m) = find::field_problem(&d.text(7), false) {
            return Some((7, m));
        }
        if let Some(m) = find::field_problem(&d.text(9), true) {
            return Some((9, m));
        }
        let (f, w, style) = replace_texts(d);
        if !style {
            return None;
        }
        let known = |n: &str| styles.iter().any(|s| s.eq_ignore_ascii_case(n));
        // No stays in the dialog, Yes goes on, Cancel closes it with nothing replaced (the choices are kept).
        let ask = |name: &str, field: i32| {
            match yes_no_cancel(&bc_core::tr!("There is no style defined with the name \"{name}\".  Are you sure you want to replace all occurrences of the style \"{f}\" with \"{w}\"?", name, f, w)) {
                Some(true) => None,
                Some(false) => Some((field, String::new())),
                None => {
                    go.set(false);
                    d.dialog.end_modal(wxdragon::id::ID_OK);
                    Some((field, String::new()))
                }
            }
        };
        if !known(&f) {
            ask(&f, 7)
        } else if !w.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
            Some((9, bc_core::mark!("The style name contains invalid characters.  Style names may only contain letters (uppercase and lowercase), numbers, the period, the hyphen, and the underscore.").into()))
        } else if !w.is_empty() && !known(&w) {
            ask(&w, 9)
        } else {
            None
        }
    });
    let ok = d.show() == 1;
    let (find_r, with_r, style) = replace_texts(&d);
    let mut s = read_search(&d, find_r, 10, 12, [14, 15, 16]);
    d.destroy();
    if !ok {
        return;
    }
    s.style = style;
    let with = if s.wildcard { with_r.replace("*\u{1f}", "\u{1b}\u{1f}") } else { with_r };
    app::with(|a| {
        if let Some(doc) = a.doc_mut() {
            doc.replace = s.clone();
            doc.replace_with = with.clone();
        }
    });
    if proceed.get() {
        run_replace(&cx, s, &with);
    }
}

/// The replacing of Edit, Replace (spec 32 3): each match shown selected with Confirm Replacement (1024): Yes
/// replaces it and goes on, No goes on, All replaces it and every later match as one undo step, Stop ends at it.
/// Then the caret and selection as they were (moved by the replacements before them), and the count.
fn run_replace(cx: &FindContext, mut s: find::Search, with: &str) {
    begin_search(&mut s, cx);
    let braille = !cx.print;
    let mut running = cx.running.clone();
    let mut count = 0u32;
    let mut stopped = false;
    let mut next = find::find(&running, cx.caret, &mut s, cx.print, false, &mut search_question);
    if next.is_none() {
        message("Text was not found in the document.");
    }
    while let Some(m) = next.take() {
        let end = if s.style { find::style_end_after(&running, m.1, &s.text).map_or(m.1, |e| e.1) } else { m.1 };
        select_range(shown_place(&running, m.0), shown_place(&running, end));
        let c = open_dialog(1024, None);
        for b in [5, 6, 7] {
            c.closes_with(b);
        }
        let answer = c.show();
        c.destroy();
        match answer {
            5 => {
                let done = find::replace_match(&running, &m, &s, with, braille);
                s.caret = done.moved(s.caret);
                s.anchor = done.moved(s.anchor);
                running = done.text;
                // Each single replacement is a step of its own (spec B46 1.3).
                app::with(|a| {
                    if let Some(d) = a.doc_mut() {
                        d.history.next_step();
                    }
                });
                put_running(&running);
                count += 1;
                next = find::find(&running, done.caret, &mut s, cx.print, false, &mut search_question);
            }
            6 => {
                let u = find::Units::new(&running);
                let k = u.unit_of(m.0);
                let from = if s.backward { u.at[k.saturating_sub(1)] } else { u.at[(k + 1).min(u.u.len())] };
                next = find::find(&running, from, &mut s, cx.print, false, &mut search_question);
            }
            7 => {
                app::with(|a| {
                    if let Some(d) = a.doc_mut() {
                        d.history.next_step();
                    }
                });
                let mut all = Some(m);
                while let Some(x) = all {
                    let done = find::replace_match(&running, &x, &s, with, braille);
                    s.caret = done.moved(s.caret);
                    s.anchor = done.moved(s.anchor);
                    running = done.text;
                    count += 1;
                    all = find::find(&running, done.caret, &mut s, cx.print, true, &mut search_question);
                }
                put_running(&running);
            }
            _ => {
                stopped = true;
                s.caret = m.0;
            }
        }
    }
    if cx.had_sel && !stopped {
        select_range(shown_place(&running, s.anchor), shown_place(&running, s.caret));
    } else {
        let p = shown_place(&running, s.caret);
        select_range(p, p);
    }
    app::with(|a| {
        if let Some(doc) = a.doc_mut() {
            doc.replace.wrapped = s.wrapped;
        }
    });
    replacements_message(count);
}

/// "%d replacements were made." in the notice 1054, not shown again once its box was checked (kept under Mutable,
/// Replacements: the answer plus one).
fn replacements_message(count: u32) {
    const SECTION: &str = "Mutable";
    const KEY: &str = "Replacements";
    if settings_store::kept_answer(SECTION, KEY).is_some_and(|v| v != 0) {
        return;
    }
    let d = open_dialog(1054, Some("BrailleCraft"));
    d.set_text(5, &bc_core::tr!("{count} replacements were made.", count));
    let answer = d.show();
    let keep = d.checked(6);
    d.destroy();
    if keep {
        settings_store::keep_answer(SECTION, KEY, answer as u32 + 1);
    }
}

// ------------------------------------------------------------------ View

fn set_view(change: impl FnOnce(&mut app::View)) {
    app::with(|a| {
        if let Some(d) = a.doc_mut() {
            change(&mut d.view);
        }
        a.apply_view();
    });
}

/// Message 2634: a view switch or a font the editing area cannot hold one row of.
const TOO_SMALL_FOR_FONT: &str = bc_core::mark!(
    "The window is not large enough to use that font.  Make the window larger, or make the font size smaller, and try again."
);
/// Message 2636: the translated line turned on in an editing area that would then hold no row.
const TOO_SMALL_FOR_LINE: &str = bc_core::mark!(
    "The window is not large enough for a translated line.  Make the window larger, or make the font size smaller, and try again."
);

/// View, Print Font, Braille Font, SimBraille Font: refused with message 2634 when the editing area would not hold
/// one row in the new font.
fn set_font(font: ViewFont) {
    let fits = app::with(|a| a.active.is_none_or(|i| a.row_fits(i, &app::View { font, ..a.docs[i].view }, 0)));
    if fits {
        set_view(|v| v.font = font);
    } else {
        // The menu's mark goes back to the font in use.
        app::with(|a| a.apply_view());
        message(TOO_SMALL_FOR_FONT);
    }
}

/// View, Six-Key Entry, in either kind of document: in a print document a chord types its cell's
/// braille-encoding character.
fn six_key(on: bool) {
    if app::with(|a| a.doc().is_some()) {
        set_view(|v| v.six_key = on);
    }
}

// ------------------------------------------------------------------ Layout

fn style_names() -> Vec<String> {
    app::with(|a| a.doc().map(|d| d.styles.iter().map(|s| s.name.clone()).collect()).unwrap_or_default())
}

/// The styles a style dialog lists for Show choice `show` (bc_core::doctext::style_list, A12.1 and A12.6): in list
/// order, filtered by whether each style is recommended and whether the document uses it.
fn listed_styles(show: usize) -> Vec<String> {
    app::with(|a| {
        a.doc().map(|d| {
            let styles: Vec<(String, String)> = d.styles.iter().map(|s| (s.name.clone(), s.begin.clone())).collect();
            let in_use = bc_core::doctext::styles_in_use(&d.shown().to_running());
            bc_core::doctext::style_list(&styles, show, &in_use)
        })
    })
    .unwrap_or_default()
}

/// The Show choice of a style dialog (combo `show`).
fn show_choice(d: &Dlg, show: i32) -> usize {
    d.selection(show).map_or(bc_core::doctext::STYLE_SHOW_DEFAULT, |s| s as usize)
}

/// Fills a style dialog's list `list` for its Show choice `show`: `lead` first (Add Style's "(No Style)"), then the
/// styles listed; the item named `want` chosen (case ignored when its flag is set), else the first. OK is enabled
/// only while the list holds an item.
fn fill_style_list(d: &Dlg, list: i32, show: i32, lead: Option<&str>, want: Option<(&str, bool)>) {
    let names = listed_styles(show_choice(d, show));
    let mut items: Vec<&str> = lead.into_iter().collect();
    items.extend(names.iter().map(String::as_str));
    let at = want
        .and_then(|(w, fold)| items.iter().position(|n| if fold { n.eq_ignore_ascii_case(w) } else { *n == w }))
        .unwrap_or(0);
    d.set_items(list, &items, (!items.is_empty()).then_some(at as u32));
    d.enable(1, !items.is_empty());
}

/// A style dialog's Show choice `show` and list `list`: the choices in their order with "Recommended and In-Use
/// Styles" chosen, the list filled (fill_style_list); a change of the choice fills the list again, keeping the
/// chosen name when it is still listed.
fn style_show(d: &Dlg, list: i32, show: i32, lead: Option<&'static str>, want: Option<(&str, bool)>) {
    use bc_core::doctext::{STYLE_SHOW, STYLE_SHOW_DEFAULT};
    d.set_own_items(show, &STYLE_SHOW, Some(STYLE_SHOW_DEFAULT as u32));
    fill_style_list(d, list, show, lead, want);
    let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
    d.on_select(show, move || {
        let keep = me.selected_text(list);
        fill_style_list(&me, list, show, lead, keep.as_deref().map(|k| (k, false)));
    });
}

/// Apply Style (1046) and Delete Style (1047): a list of the document's styles, with the Show choice; with no style
/// listed OK is disabled. Apply Style opens on the style last applied in the document, and a double click in its
/// list is OK. Returns the chosen one.
fn choose_style(dialog: i32) -> Option<Style> {
    let last = app::with(|a| a.doc().map(|d| d.last_applied.clone()))?;
    let d = open_dialog(dialog, None);
    let apply = dialog == 1046;
    style_show(&d, 7, 9, None, (apply && !last.is_empty()).then_some((last.as_str(), true)));
    if apply {
        if let Some(list) = d.win(7).and_then(|w| w.as_widget::<ListBox>()) {
            let dialog = d.dialog;
            list.on_item_double_clicked(move |_| dialog.end_modal(wxdragon::id::ID_OK));
        }
    }
    let ok = d.show() == 1;
    let chosen = d.selected_text(7);
    d.destroy();
    if !ok {
        return None;
    }
    let chosen = chosen?;
    app::with(|a| {
        let doc = a.doc_mut()?;
        if apply {
            doc.last_applied = chosen.clone();
        }
        doc.styles.iter().find(|s| s.name == chosen).cloned()
    })
}

/// Applies the style (spec 31): a paragraph style takes whole paragraphs and is cleaned up inside; a
/// character style goes round the selection.
fn apply_named_style(name: &str) {
    let name = name.to_string();
    change_running(move |r, anchor, caret| Some(bc_core::style_apply::apply_style(r, anchor, caret, caret, &name)));
}

fn apply_style() {
    if let Some(s) = choose_style(1046) {
        apply_named_style(&s.name);
    }
}

/// The paragraph style ended last before the caret (or the selection start), read from the document text; nothing
/// happens when there is none.
fn apply_last_style() {
    let name = app::with(|a| {
        a.doc().and_then(|d| {
            let (from, to) = d.selection();
            d.shown().last_paragraph_style_before(from.min(to))
        })
    });
    if let Some(name) = name {
        apply_named_style(&name);
    }
}

/// Layout, Style Level + and - (spec 34): inside a table the caret moves to the next or previous cell of its row;
/// else the level code of the paragraph style at the caret, and every run of level codes in the selection, move by
/// `step`. A failure beeps.
fn style_level(step: i32) {
    use bc_core::style_level as sl;
    let Some((shown, anchor, caret, page_start)) = app::with(|a| {
        a.active.map(|i| {
            let (shown, (f, t), c) = {
                let d = &a.docs[i];
                (d.shown(), d.selection(), d.caret())
            };
            let pages = a.laid_out(i, &shown);
            let (page, line, _) = bc_core::format::locate(&pages, c);
            let page_start = pages.get(page.saturating_sub(1)).map_or(0, |p| p.start);
            // The first place of the caret's formatted line, where the [hi] limit in force is read (spec 34 8.1).
            let line_start = pages
                .get(page.saturating_sub(1))
                .and_then(|p| p.lines.get(line.saturating_sub(1)))
                .and_then(|l| l.sources.first())
                .map_or(c, |s| s.min(c));
            (shown, if c == f { t } else { f }, c, (page_start, line_start))
        })
    }) else {
        return;
    };
    let (page_start, line_start) = page_start;
    let to_running = |p: usize| shown.slice(0, p).to_running().chars().count();
    let running = shown.to_running();
    let (a_r, c_r, start_r) = (to_running(anchor), to_running(caret), to_running(page_start));
    let line_r = to_running(line_start);
    // In a table from its first cell on (the reference's FUN_00d9f5c0): before the table's start code the caret is
    // in the text.
    if bc_core::table_cmd::table_at(&running, c_r).is_some_and(|t| c_r >= t.1) {
        match sl::cell_move(&running, c_r, step > 0) {
            Some(r) => {
                let p = shown_place(&running, r);
                select_range(p, p);
            }
            None => crate::bell::ring(),
        }
        return;
    }
    let styles = app::with(|a| a.doc().map(|d| translation::style_table(&d.styles))).unwrap_or_default();
    let (page_style, max) = (sl::page_style(&running, start_r), sl::max_level_with(&running, line_r, Some(&styles)));
    let out = sl::change(&running, a_r, c_r, anchor != caret, step, start_r, page_style, max);
    if out.beep {
        crate::bell::ring();
    }
    if out.changed {
        put_running(&out.running);
        select_range(shown_place(&out.running, out.anchor), shown_place(&out.running, out.caret));
    }
}

/// Layout, Join Lines (spec 31 5.4): only with a selection; the paragraph style is joined over it, then its line and
/// style codes are taken out with a space between the words they parted.
fn join_lines() {
    change_running_paged(bc_core::style_apply::join_lines);
}

/// Layout, Join Styles (spec 31 5.3): only with a selection; the paragraph style open at its anchor (or the caret)
/// applied again over it.
fn join_styles() {
    change_running_paged(bc_core::style_apply::join_styles);
}

/// Layout, New Paragraph (spec 31, A12.4): in an open paragraph style it ends and starts the style again, else the
/// paragraph code; with a selection at its end and then at the lesser of the anchor and the caret as they then stand.
fn new_paragraph() {
    change_running_paged(|r, anchor, caret, page| Some(bc_core::style_apply::new_paragraph(r, anchor, caret, page)));
}

/// As change_running, the change also given the first running place of the formatted page each running place is
/// on (0 on the first page), for the open style search of Join Styles, Join Lines and New Paragraph.
fn change_running_paged(change: impl FnOnce(&str, usize, usize, &dyn Fn(usize) -> usize) -> Option<(String, usize)>) {
    let Some(pages) = app::with(|a| {
        a.active.map(|i| {
            let shown = a.docs[i].shown();
            a.laid_out(i, &shown)
        })
    }) else {
        return;
    };
    change_running(move |r, anchor, caret| {
        let shown = Shown::from_running(r);
        let page_start = |p: usize| -> usize {
            let page = bc_core::format::locate(&pages, Shown::shown_place(r, p)).0;
            match pages.get(page.saturating_sub(1)) {
                Some(pg) if page > 1 => shown.running_place(pg.start),
                _ => 0,
            }
        };
        change(r, anchor, caret, &page_start)
    });
}

/// A whole number field checked: string 2644 when it is not a number, else
/// `low` or `high` (with the limit put in for %d) when it is out of 1 ..= 2147483647.
fn check_number(d: &Dlg, field: i32, low: &str, high: &str) -> Option<(i32, String)> {
    check_range(d, field, 1, 0x7fff_ffff, low, high)
}

/// A number field checked: not a number by the dialogs' whole-number rule (bc_core::number_field: an optional "-"
/// and digits, no spaces, no "+"), below `min` (`low`, %d the minimum) or above `max` (`high`, %d the maximum).
fn check_range(d: &Dlg, field: i32, min: i64, max: i64, low: &str, high: &str) -> Option<(i32, String)> {
    range_problem(bc_core::number_field::whole_number(&d.text(field)), field, min, max, low, high)
}

/// The check of a number already read from field `field`, for 1 ..= 2147483647 (see check_number).
fn check_number_read(n: Option<i64>, field: i32, low: &str, high: &str) -> Option<(i32, String)> {
    range_problem(n, field, 1, 0x7fff_ffff, low, high)
}

fn range_problem(n: Option<i64>, field: i32, min: i64, max: i64, low: &str, high: &str) -> Option<(i32, String)> {
    match n {
        None => Some((field, bc_core::mark!("The number entered is not valid.").into())),
        Some(n) if n < min => Some((field, tr(low).replace("%d", &min.to_string()))),
        Some(n) if n > max => Some((field, tr(high).replace("%d", &max.to_string()))),
        Some(_) => None,
    }
}

fn set_page_number() {
    let d = open_dialog(1042, None);
    d.set_text(7, "1");
    d.set_radio(&[9, 10], 0);
    d.check_on_ok(|d| {
        check_number(d, 7, bc_core::mark!("The page number may not be set lower than %d."), bc_core::mark!("The page number may not be set to be greater than %d."))
    });
    let ok = d.show() == 1;
    let page = d.number(7).unwrap_or(1);
    let roman = d.radio(&[9, 10]) == Some(1);
    d.destroy();
    if ok {
        insert_shown(&Shown::marked(&format!("[{}][pv{page}]", if roman { "pntr" } else { "pnta" })));
    }
}

/// The texts of Layout, Header (dialog 1029) and Footer (1030): its codes, the placement code and its messages.
struct HeaderFooter {
    dialog: i32,
    start: &'static str,
    end: &'static str,
    none: &'static str,
    placement: &'static str,
    empty: &'static str,
    too_long: &'static str,
}

const HEADER: HeaderFooter = HeaderFooter {
    dialog: 1029,
    start: "[tls]",
    end: "[tle]",
    none: "[tld]",
    placement: "svrhp",
    empty: bc_core::mark!("The header text is empty"),
    too_long: bc_core::mark!("The header text is too long.  It must not be greater than %d characters."),
};

const FOOTER: HeaderFooter = HeaderFooter {
    dialog: 1030,
    start: "[rfs]",
    end: "[rfe]",
    none: "[rfd]",
    placement: "svrfp",
    empty: bc_core::mark!("The footer text is empty."),
    too_long: bc_core::mark!("The footer text is too long.  It must not be greater than %d characters."),
};

/// Layout, Header and Footer: All Pages, Odd Pages, Even Pages write the placement code 3, 1, 2
/// ([svrhp3]) before the start code, the text and the end code; No Header writes the code that discontinues it and
/// greys out the text. The text is checked in the dialog: 1 to 80 characters.
fn header_footer(hf: &'static HeaderFooter) {
    const RADIOS: [i32; 4] = [9, 10, 11, 12];
    const PLACEMENT: [u32; 4] = [3, 1, 2, 0];
    const LONGEST: usize = 80;
    if active_area().is_none() {
        return;
    }
    let d = open_dialog(hf.dialog, None);
    // Six-key entry works in the header or footer field (A11.1 item 9).
    documents::six_key_field(&d, 7);
    d.set_radio(&RADIOS, 0);
    for (k, &id) in RADIOS.iter().enumerate() {
        let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
        d.on_radio(id, move || {
            me.enable(6, k != 3);
            me.enable(7, k != 3);
        });
    }
    d.check_on_ok(move |d| {
        if d.radio(&RADIOS) == Some(3) {
            return None;
        }
        let n = d.text(7).chars().count();
        if n == 0 {
            Some((7, hf.empty.to_string()))
        } else if n > LONGEST {
            Some((7, hf.too_long.replace("%d", &LONGEST.to_string())))
        } else {
            None
        }
    });
    let ok = d.show() == 1;
    let text = d.text(7);
    let place = PLACEMENT[d.radio(&RADIOS).unwrap_or(0)];
    d.destroy();
    if ok {
        // The codes are codes; the header or footer text typed is text.
        let s = if place == 0 {
            Shown::marked(hf.none)
        } else {
            let mut s = Shown::marked(&format!("[{}{place}]{}", hf.placement, hf.start));
            s.push(&Shown::plain(&text));
            s.push(&Shown::marked(hf.end));
            s
        };
        insert_shown(&s);
    }
}

fn code_list() {
    if active_area().is_none() {
        return;
    }
    // The category boxes (All, then Page, Line, Tab, European, Greek Letters, CBC, Math, Miscellaneous) and the codes
    // they show: the list holds the codes whose category is checked, All shows every code, and the boxes are kept
    // for the session from OK or a double-click, before the parameters are checked (bc_core::menu_codes).
    use bc_core::menu_codes::{code_list_chosen, code_list_kept_after, code_list_ok, code_list_shown, CodeListAction};
    const BOXES: [i32; 8] = [9, 10, 11, 12, 13, 14, 15, 16];
    thread_local! {
        static KEPT: std::cell::Cell<(bool, u32)> = const { std::cell::Cell::new((true, 7)) };
        /// What OK (or a double-click) chose to put in, read after the dialog closes.
        static OUTCOME: std::cell::RefCell<Option<(String, bool)>> = const { std::cell::RefCell::new(None) };
    }
    fn boxes(d: &Dlg) -> (bool, u32) {
        (d.checked(8), BOXES.iter().enumerate().filter(|(_, &b)| d.checked(b)).fold(0, |m, (k, _)| m | 1 << k))
    }
    fn shown(d: &Dlg) -> Vec<usize> {
        let (all, mask) = boxes(d);
        code_list_shown(all, mask)
    }
    // A box click refills the list; the code shown in 20 stays until another code is chosen.
    fn fill(d: &Dlg) {
        let list = shown(d);
        let items: Vec<&str> = list.iter().map(|&i| codes::CODE_LIST[i].2).collect();
        d.set_own_items(18, &items, None);
    }
    fn chosen_code(d: &Dlg) -> Option<usize> {
        d.selection(18).and_then(|i| shown(d).get(i as usize).copied())
    }
    // The Flush Right with Leader code of Global, Shortcut Preferences, which the list has too.
    fn flush_right() -> String {
        app::with(|a| a.settings.shortcuts.flush_right_leader.clone())
    }
    // OK and a double-click: the boxes are kept first, then the parameters checked. With a code chosen, a space
    // in them is refused with the dialog left open; with none chosen the dialog closes first.
    fn accept(d: &Dlg, double_click: bool) {
        let outcome = code_list_ok(chosen_code(d), &d.text(22), &flush_right());
        let action = match (double_click, outcome.close) {
            (true, _) => CodeListAction::DoubleClick,
            (false, true) => CodeListAction::Ok,
            (false, false) => CodeListAction::OkRefused,
        };
        KEPT.with(|k| k.set(code_list_kept_after(action, k.get(), boxes(d))));
        if outcome.close {
            OUTCOME.with(|o| *o.borrow_mut() = outcome.insert.clone());
            d.dialog.end_modal(wxdragon::id::ID_OK);
        }
        if let Some(m) = outcome.message {
            message(m);
        }
        if !outcome.close {
            if let Some(w) = d.win(22) {
                w.set_focus();
                if let Some(t) = w.as_widget::<TextCtrl>() {
                    t.select_all();
                }
            }
        }
    }
    OUTCOME.with(|o| *o.borrow_mut() = None);
    let d = open_dialog(1041, None);
    let (all, mask) = KEPT.with(|k| k.get());
    d.set_checked(8, all);
    for (k, &b) in BOXES.iter().enumerate() {
        d.set_checked(b, mask & (1 << k) != 0);
    }
    fill(&d);
    d.set_text(20, "");
    d.set_text(22, "");
    for b in std::iter::once(8).chain(BOXES) {
        let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
        d.on_check(b, move || fill(&me));
    }
    if let Some(list) = d.win(18).and_then(|w| w.as_widget::<ListBox>()) {
        let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
        // The label shows the code with each "&" doubled, so it is not taken as a mnemonic.
        list.on_selection_changed(move |_| {
            let code = chosen_code(&me).map(|i| code_list_chosen(i, &flush_right())).unwrap_or_default();
            me.set_text(20, &code.replace('&', "&&"));
        });
        let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
        list.on_item_double_clicked(move |_| accept(&me, true));
    }
    // OK goes through `accept` (wxDialog's own close on OK is moved to an id no control has, as check_on_ok does).
    d.dialog.set_affirmative_id(0x7ffe);
    let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
    d.on_button(1, move || accept(&me, false));
    // Help keeps the dialog open.
    d.on_button(6, || crate::help::dialog(1041));
    d.place_third();
    let r = d.show_focused(18);
    d.destroy();
    let insert = OUTCOME.with(|o| o.borrow_mut().take());
    if r != 1 {
        return;
    }
    match insert {
        Some((text, true)) => insert_shown(&Shown::marked(&text)),
        Some((text, false)) => insert_shown(&Shown::plain(&text)),
        None => {}
    }
}

/// Table, Create and Table, Table Properties, one command (spec 33): with the caret in a table it
/// edits that table's start code, else it puts a new table at the caret; a selection holding a table start or end
/// code is refused.
fn table_command() {
    use bc_core::table_cmd::{self, Table};
    use std::cell::RefCell;
    use std::rc::Rc;
    let Some(cx) = find_context() else { return };
    let found = table_cmd::table_at(&cx.running, cx.caret);
    let selected = if cx.had_sel { (cx.anchor, cx.caret) } else { (cx.caret, cx.caret) };
    if table_cmd::selection_has_table_code(&cx.running, selected.0, selected.1) {
        let f = crate::dlg::over();
        show_box(&MessageDialog::builder(&f, &tr(table_cmd::SPANS_BOUNDARY), &bc_core::tr!("Error")).with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning).build());
        return;
    }
    let table = match found {
        Some((open, after, rows, cols)) => {
            let name: String = cx.running.chars().skip(open + 1).take(after - open - 2).collect();
            Table { rows, cols, ..Table::parse(&name) }
        }
        None => Table::default(),
    };
    let create = found.is_none();
    let d = open_dialog(1062, None);
    let types: Vec<&str> = table_cmd::TYPES.iter().map(|t| t.0).collect();
    let swaps: Vec<&str> = table_cmd::SWAPS.iter().map(|s| s.0).collect();
    d.set_own_items(7, &types, Some(table.type_index() as u32));
    d.set_own_items(9, &swaps, Some(table.swap_index() as u32));
    d.set_text(11, &table.rows.to_string());
    d.set_text(13, &table.header_rows.to_string());
    d.set_text(15, &table.cols.to_string());
    d.set_text(17, &table.header_cols.to_string());
    d.enable(11, create);
    d.enable(15, create);
    // Header rows and columns only for a table (not Unrelated Columns, not Matrix).
    let headers = |d: &Dlg| {
        let on = d.selection(7).is_some_and(|i| i > 1);
        d.enable(13, on);
        d.enable(17, on);
    };
    headers(&d);
    let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
    d.on_select(7, move || headers(&me));
    // The swap letter changes only when the list is changed; untouched, the table keeps its own.
    let swap = Rc::new(RefCell::new(table.swap));
    let (s, me) = (swap.clone(), Dlg { id: d.id, dialog: d.dialog, page: d.page });
    d.on_select(9, move || {
        let mut t = Table::default();
        t.set_swap(me.selection(9).unwrap_or(0) as usize);
        *s.borrow_mut() = t.swap;
    });
    let ok = d.show() == 1;
    let mut t = table.clone();
    t.set_type(d.selection(7).unwrap_or(table.type_index() as u32) as usize);
    t.swap = *swap.borrow();
    t.rows = table_cmd::digits(&d.text(11)).clamp(0, u32::MAX as i64) as u32;
    t.header_rows = table_cmd::digits(&d.text(13));
    t.cols = table_cmd::digits(&d.text(15)).clamp(0, u32::MAX as i64) as u32;
    t.header_cols = table_cmd::digits(&d.text(17));
    d.destroy();
    if !ok {
        return;
    }
    match found {
        // A new table at the caret, the selection given up (not wrapped); the caret in its first cell.
        None => {
            let (new, caret_after) = t.new_table();
            let r: Vec<char> = cx.running.chars().collect();
            let mut text: String = r[..cx.caret].iter().collect();
            text.push_str(&new);
            text.extend(&r[cx.caret..]);
            put_running(&text);
            let p = shown_place(&text, cx.caret + caret_after);
            select_range(p, p);
        }
        // The table's start code rewritten; the caret and the selection moved by the change.
        Some((open, after, _, _)) => {
            let (text, delta) = table_cmd::set_start_code(&cx.running, open, after, &t);
            put_running(&text);
            let moved = |p: usize| (p as isize + delta).max(0) as usize;
            if cx.had_sel {
                select_range(shown_place(&text, moved(cx.anchor)), shown_place(&text, moved(cx.caret)));
            } else {
                let p = shown_place(&text, moved(cx.caret));
                select_range(p, p);
            }
        }
    }
}

// ------------------------------------------------------------------ Document

/// The Embosser Setup list entry for no setup.
pub const NO_EMBOSSER: &str = bc_core::mark!("(No Target Embosser)");

/// The forms of the kept setup `name`'s model (none for no setup, an unknown setup or an unknown model).
fn setup_forms(name: &str) -> Vec<bc_core::embossers::Form> {
    let Some(setup) = crate::embosser::load_setup(name) else { return Vec::new() };
    crate::embosser::with_catalog(|cat| {
        cat.ok().and_then(|cat| crate::embosser::find_model(cat, &setup.model)).map(|m| m.forms.clone()).unwrap_or_default()
    })
}

/// The first item of Add Style's list.
pub const NO_STYLE: &str = bc_core::mark!("(No Style)");

/// Fills Embosser Setup's list of setups (7), `selected` chosen.
fn fill_setup_list(d: &Dlg, selected: &str) {
    let mut names = vec![NO_EMBOSSER.to_string()];
    names.extend(crate::embosser::setup_names());
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let i = names.iter().position(|n| n == selected).unwrap_or(0);
    d.set_items(7, &refs, Some(i as u32));
}

/// Fills Embosser Setup's form box (13) with the forms of the chosen setup, `form` chosen (else the first). The box
/// sorts its items, so they go in sorted and the choice is found by text. With "(No Target Embosser)" the box holds
/// the one form of the page block shown, `form` (spec 25 section 12: its text comes from the block, not from an
/// embosser).
fn fill_setup_forms(d: &Dlg, form: &str) {
    let setup = d.selected_text(7).filter(|s| s != NO_EMBOSSER).unwrap_or_default();
    if setup.is_empty() {
        let name = crate::embosser::form_name(form);
        let items: Vec<&str> = if form.is_empty() { Vec::new() } else { vec![name.as_str()] };
        d.set_own_items(13, &items, (!items.is_empty()).then_some(0));
        return;
    }
    let forms = setup_forms(&setup);
    // The model's FormNamePrefix picks its variant of each description (spec 25 12.3).
    let prefix = crate::embosser::setup_form_prefix(&setup);
    let name_of = |id: &str| crate::embosser::form_name_with_prefix(id, &prefix);
    let mut names: Vec<String> = forms.iter().map(|f| name_of(&f.id)).collect();
    names.sort_by_key(|n| n.to_lowercase());
    let chosen = forms.iter().find(|f| f.id == form).map(|f| name_of(&f.id));
    let i = chosen.and_then(|c| names.iter().position(|n| *n == c)).unwrap_or(0);
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    d.set_own_items(13, &refs, (!refs.is_empty()).then_some(i as u32));
}

/// The code of the form Embosser Setup's form box (13) shows: among the chosen setup's forms (named with its model's
/// prefix), else among all named forms (the no-target box shows the block's form by its plain name).
fn shown_form(d: &Dlg) -> Option<String> {
    let shown = d.selected_text(13)?;
    let setup = d.selected_text(7).filter(|s| s != NO_EMBOSSER).unwrap_or_default();
    let prefix = crate::embosser::setup_form_prefix(&setup);
    setup_forms(&setup)
        .iter()
        .map(|f| f.id.clone())
        .find(|id| crate::embosser::form_name_with_prefix(id, &prefix) == shown)
        .or_else(|| {
            bc_core::emboss_setup::FORM_NAMES
                .iter()
                .map(|(id, _)| id.to_string())
                .find(|id| crate::embosser::form_name(id) == shown)
        })
}

/// What Embosser Setup enables for the list's choice (spec 25 sections 12 and 12.2): a
/// target is any entry after "(No Target Embosser)". Form (12, 13) and the top and binding margins (18 to 21) only
/// with a target; Modify and Remove (9, 10) only with a target in Global mode; Emboss in Interpoint (22) only when the
/// setup's model can emboss interpoint and the setup has interpoint switched on; Interline Print (24) only when the
/// model has interline print (its Interline property) or is a TranSend SE whose setup names an ink printer. A box
/// that is not allowed is cleared, as those values are when the block is checked. Cells, lines and
/// the banner page stay enabled.
fn apply_setup_target(d: &Dlg, global: bool) {
    let name = d.selected_text(7).filter(|s| s != NO_EMBOSSER);
    let target = d.selection(7).is_some_and(|i| i > 0) && name.is_some();
    let setup = name.as_deref().and_then(crate::embosser::load_setup);
    let (interpoint, interline) = crate::embosser::with_catalog(|cat| {
        let model = cat.ok().zip(setup.as_ref()).and_then(|(cat, s)| crate::embosser::find_model(cat, &s.model));
        (
            model.is_some_and(|m| m.flag("CanDoInterpoint")) && setup.as_ref().is_some_and(|s| s.interpoint_enabled),
            model.is_some_and(|m| {
                m.flag("Interline") || (m.flag("TranSend") && setup.as_ref().is_some_and(|s| !s.ink_printer.trim().is_empty()))
            }),
        )
    });
    for cid in [12, 13, 18, 19, 20, 21] {
        d.enable(cid, target);
    }
    for cid in [9, 10] {
        d.enable(cid, target && global);
    }
    d.enable(22, target && interpoint);
    if !(target && interpoint) {
        d.set_checked(22, false);
    }
    d.enable(24, target && interline);
    if !(target && interline) {
        d.set_checked(24, false);
    }
}

/// Embosser Setup's page block as its fields hold it, `form` its paper.
fn read_block(d: &Dlg, form: String, block: &bc_core::emboss_setup::Block) -> bc_core::emboss_setup::Block {
    let field = |cid: i32, current: u32| d.number(cid).filter(|n| *n >= 0).map(|n| n.min(u32::MAX as i64) as u32).unwrap_or(current);
    let mut layout = block.layout.clone();
    layout.form = form;
    layout.top_margin = field(19, layout.top_margin);
    layout.binding = field(21, layout.binding);
    layout.interpoint = d.checked(22);
    layout.banner = d.checked(23);
    layout.interline = u32::from(d.checked(24));
    bc_core::emboss_setup::Block { cells: field(15, block.cells), lines: field(17, block.lines), layout }
}

/// Puts a page block into Embosser Setup's fields.
fn show_block(d: &Dlg, b: &bc_core::emboss_setup::Block) {
    d.set_text(15, &b.cells.to_string());
    d.set_text(17, &b.lines.to_string());
    d.set_text(19, &b.layout.top_margin.to_string());
    d.set_text(21, &b.layout.binding.to_string());
    d.set_checked(22, b.layout.interpoint);
    d.set_checked(23, b.layout.banner);
    d.set_checked(24, b.layout.interline != 0);
}

/// The setup chosen in Embosser Setup's list, None for "(No Target Embosser)".
fn chosen_setup(d: &Dlg) -> Option<bc_core::emboss_setup::Setup> {
    d.selected_text(7).filter(|s| s != NO_EMBOSSER).and_then(|n| crate::embosser::load_setup(&n))
}

/// Runs `f` with the setup chosen in Embosser Setup's list and its model, None for "(No Target Embosser)".
fn with_choice<R>(d: &Dlg, f: impl FnOnce(Option<(&bc_core::emboss_setup::Setup, &bc_core::embossers::Model)>) -> R) -> R {
    let setup = chosen_setup(d);
    crate::embosser::with_catalog(|cat| {
        let model = cat.ok().zip(setup.as_ref()).and_then(|(cat, s)| crate::embosser::find_model(cat, &s.model));
        f(setup.as_ref().zip(model))
    })
}

/// A page block corrected to the setup chosen in Embosser Setup's list (none for "(No Target Embosser)").
fn fit_to_choice(d: &Dlg, block: &bc_core::emboss_setup::Block) -> bc_core::emboss_setup::Block {
    with_choice(d, |target| bc_core::emboss_setup::fit_block(target, block))
}

/// What Embosser Setup shows: the setup whose page is in the fields (empty for "(No Target Embosser)"), that page as it
/// was put there, and the page a choice of no setup, or in Document mode of any setup, starts from.
struct SetupPage {
    setup: String,
    page: bc_core::emboss_setup::Block,
    start: bc_core::emboss_setup::Block,
}

/// The page of the setup now chosen put into the fields: in Global mode the setup's own, in Document mode the
/// document's, corrected to the setup; the form box, and what is enabled, follow the choice.
fn show_setup_page(d: &Dlg, global: bool, shown: &mut SetupPage) {
    let setup = chosen_setup(d);
    let own = setup.as_ref().and_then(|s| s.page.clone()).filter(|_| global);
    let wanted = own.unwrap_or_else(|| shown.start.clone());
    let page = with_choice(d, |target| match target {
        Some((s, m)) => bc_core::emboss_sheet::page_on(s, m, &wanted),
        None => bc_core::emboss_setup::fit_block(None, &wanted),
    });
    fill_setup_forms(d, &page.layout.form);
    show_block(d, &page);
    apply_setup_target(d, global);
    shown.setup = setup.map(|s| s.shown_name()).unwrap_or_default();
    shown.page = page;
}

/// The page in the fields, on the paper shown there.
fn typed_page(d: &Dlg, shown: &SetupPage) -> bc_core::emboss_setup::Block {
    read_block(d, shown_form(d).unwrap_or_else(|| shown.page.layout.form.clone()), &shown.page)
}

/// Document / Global: Embosser Setup (dialog 1032, spec 25 section 2b). Document: the document's setup and its
/// embosser page layout. Global: the default setup and the layout new documents take; New, Modify Embosser and
/// Remove (shown in Global only) open the setup sheet and change the kept setups.
/// At start-up (spec 25 section 11, spec A18): whether any embosser is set up is noted first; then the autoprobe
/// offers to set up the embossers installed as Windows printers; then Global, Embosser Setup opens when no embosser
/// was set up before or the autoprobe set one up.
pub fn embosser_setup_at_start() {
    let none = crate::embosser::setup_names().is_empty();
    let added = autoprobe();
    if none || added > 0 {
        embosser_setup(true);
    }
}

/// The start-up autoprobe (spec A18.3): the number of setups it made. Only on Windows, where a printer's driver name
/// tells its embosser model; elsewhere it makes none and the system's print queues are listed as they are.
fn autoprobe() -> usize {
    #[cfg(windows)]
    {
        autoprobe_offer()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// The autoprobe's offer: the system's printers whose driver is an embosser model's (bc_core::emboss_setup::
/// autoprobe_candidates), less those a kept setup sends to and those the user chose not to set up. With any, dialog
/// 10005 lists them all chosen; on OK each printer still chosen gets a setup of its own (named after the printer, sent
/// to it, with the model's values), and each one not chosen is not offered again. Closing the dialog makes and marks
/// nothing, so they are offered at the next start.
#[cfg_attr(not(windows), allow(dead_code))]
fn autoprobe_offer() -> usize {
    use crate::embosser as emb;
    let printers: Vec<(String, String)> =
        bc_core::emboss_out::printers().into_iter().map(|p| (p.name, p.driver)).collect();
    let ignored: Vec<String> = printers.iter().map(|p| p.0.clone()).filter(|n| emb::autoprobe_ignored(n)).collect();
    let kept: Vec<String> = emb::setup_names()
        .iter()
        .filter_map(|n| emb::load_setup(n))
        .map(|s| bc_core::emboss_setup::target_name(&s).to_string())
        .collect();
    use bc_core::emboss_setup::autoprobe_candidates;
    let found = emb::with_catalog(|cat| cat.ok().map(|cat| autoprobe_candidates(&printers, cat, &kept, &ignored)));
    let Some(found) = found else { return 0 };
    if found.is_empty() {
        return 0;
    }
    let d = open_dialog(10005, None);
    let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
    d.set_items(9, &names, None);
    for k in 0..names.len() {
        d.select(9, k as u32);
    }
    if d.show() != 1 {
        d.destroy();
        return 0;
    }
    let chosen: Vec<bool> = (0..names.len()).map(|k| d.is_selected(9, k as u32)).collect();
    d.destroy();
    let mut count = 0;
    emb::with_catalog(|cat| {
        let Ok(cat) = cat else { return };
        for ((printer, label), on) in found.iter().zip(chosen) {
            if on {
                emb::save_setup(&emb::autoprobe_setup(cat, label, printer), None);
                count += 1;
            } else {
                emb::autoprobe_ignore(printer);
            }
        }
    });
    count
}

fn embosser_setup(global: bool) {
    use crate::embosser as emb;
    let doc = app::with(|a| a.doc().map(|d| (d.kind, d.cells, d.lines, d.embosser.clone(), d.layout.clone())));
    if !global && doc.is_none() {
        return;
    }
    let (default_layout, default_cells, default_lines) = emb::default_layout();
    let (setup, layout, cells, lines) = match (&doc, global) {
        (Some((kind, c, l, name, layout)), false) => {
            // A braille document shows its own cells and lines; a print document the default layout's.
            let (c, l) = if *kind == DocKind::Braille { (*c, *l) } else { (default_cells, default_lines) };
            (name.clone(), layout.clone(), c, l)
        }
        _ => (emb::default_setup().unwrap_or_default(), default_layout, default_cells, default_lines),
    };
    emb::begin_changes();
    let chosen = setup_dialog(global, &setup, bc_core::emboss_setup::Block { layout, cells, lines });
    emb::end_changes(global && chosen.is_some());
    let Some((name, bc_core::emboss_setup::Block { layout, cells, lines })) = chosen else { return };
    if global {
        emb::set_default_setup(&name);
        emb::save_default_layout(&layout, cells, lines);
        app::with(|a| a.apply_view());
        return;
    }
    app::with(|a| {
        if let Some(doc) = a.doc_mut() {
            doc.embosser = name;
            doc.layout = layout;
            if doc.kind == DocKind::Braille {
                doc.cells = cells;
                doc.lines = lines;
            } else {
                doc.emb_page = (cells, lines);
            }
        }
        a.apply_view();
    });
}

/// Embosser Setup's dialog with `setup` chosen and `start` the document's page (Document mode) or the page new documents
/// take (Global mode): the setup and the page OK gives, None when cancelled. In Global mode the page in the fields is
/// the chosen setup's own; another choice, New, Modify Embosser and OK keep it with that setup (FUN_007eb320).
fn setup_dialog(global: bool, setup: &str, start: bc_core::emboss_setup::Block) -> Option<(String, bc_core::emboss_setup::Block)> {
    use crate::embosser as emb;
    use std::{cell::RefCell, rc::Rc};
    let d = open_dialog(1032, global.then_some(bc_core::mark!("Global: Embosser Setup")));
    let (id, dialog) = (d.id, d.dialog);
    let me = move || Dlg { id, dialog, page: None };
    fill_setup_list(&d, setup);
    let shown = Rc::new(RefCell::new(SetupPage { setup: String::new(), page: start.clone(), start }));
    show_setup_page(&d, global, &mut shown.borrow_mut());
    // The page as the dialog opened, corrected to its setup: the reformatting question compares with it on OK.
    let opened = shown.borrow().page.clone();
    // The page in the fields kept with the setup it is for.
    let keep = {
        let shown = shown.clone();
        move |page: bc_core::emboss_setup::Block| {
            let mut shown = shown.borrow_mut();
            if global && shown.setup.is_empty() {
                shown.start = page;
            } else if global {
                emb::set_page(&shown.setup, page);
            }
        }
    };
    // Another paper gives the page the lines and cells it is meant for.
    let form_shown = shown.clone();
    d.on_select(13, move || {
        let d = me();
        let mut shown = form_shown.borrow_mut();
        let typed = typed_page(&d, &shown);
        shown.page = with_choice(&d, |target| match target {
            Some(target) => bc_core::emboss_sheet::page_of_form(target, &typed),
            None => typed.clone(),
        });
        show_block(&d, &shown.page);
    });
    let (list_shown, list_keep) = (shown.clone(), keep.clone());
    d.on_select(7, move || {
        let d = me();
        let typed = typed_page(&d, &list_shown.borrow());
        list_keep(typed);
        show_setup_page(&d, global, &mut list_shown.borrow_mut());
    });
    if global {
        let (sheet_shown, sheet_keep) = (shown.clone(), keep.clone());
        let sheet = move |modify: bool| {
            let d = me();
            let old = d.selected_text(7).filter(|s| s != NO_EMBOSSER);
            if modify && old.is_none() {
                return;
            }
            let typed = typed_page(&d, &sheet_shown.borrow());
            sheet_keep(typed);
            emb::with_catalog(|cat| match cat {
                Err(e) => message(e),
                Ok(cat) => {
                    let kept = old.as_deref().filter(|_| modify);
                    let mut s = kept.and_then(emb::load_setup).unwrap_or_else(|| emb::new_setup(cat, ""));
                    if emb::edit(&mut s, cat) {
                        if kept.is_none() {
                            s.page = emb::find_model(cat, &s.model).map(|m| bc_core::emboss_sheet::new_page(&s, m));
                        }
                        emb::save_setup(&s, kept);
                        fill_setup_list(&d, &s.shown_name());
                        show_setup_page(&d, true, &mut sheet_shown.borrow_mut());
                    }
                }
            });
        };
        let modify_sheet = sheet.clone();
        d.on_button(8, move || sheet(false));
        d.on_button(9, move || modify_sheet(true));
        let remove_shown = shown.clone();
        d.on_button(10, move || {
            let d = me();
            let Some(name) = d.selected_text(7).filter(|s| s != NO_EMBOSSER) else { return };
            let only = emb::setup_names().len() == 1;
            let text = if only {
                bc_core::tr!("Are you sure you want to remove embosser configuration \"{name}\"?  This is currently your only configuration; you will need to create another one before you can emboss.", name)
            } else {
                bc_core::tr!("Are you sure that you want to remove embosser configuration \"{name}\"?", name)
            };
            if yes_no(&text) {
                emb::remove_setup(&name);
                fill_setup_list(&d, NO_EMBOSSER);
                show_setup_page(&d, true, &mut remove_shown.borrow_mut());
            }
        });
    } else {
        for b in [8, 9, 10] {
            d.hide(b);
        }
    }
    let chosen = loop {
        if d.show() != 1 {
            break None;
        }
        let name = d.selected_text(7).filter(|s| s != NO_EMBOSSER).unwrap_or_default();
        // OK corrects the block to the setup: values it had to change are shown in message 3771 with the dialog kept
        // open; otherwise in Document mode cells or lines unlike the document's ask question 3773 first.
        let typed = typed_page(&d, &shown.borrow());
        let fitted = fit_to_choice(&d, &typed);
        let table = bc_core::emboss_setup::change_table(&typed, &fitted, true);
        if !table.is_empty() {
            message(&bc_core::emboss_setup::corrected_message(&table));
            show_block(&d, &fitted);
            continue;
        }
        if !global {
            let table = bc_core::emboss_setup::change_table(&opened, &fitted, false);
            if !table.is_empty() && !ok_cancel(&bc_core::emboss_setup::reformat_question(&table)) {
                continue;
            }
        }
        keep(fitted.clone());
        break Some((name, fitted));
    };
    d.destroy();
    chosen
}

/// The margin fields of Printer Setup (the system page setup's ids): left, top, right, bottom.
const MARGIN_FIELDS: [i32; 4] = [1155, 1156, 1157, 1158];

/// What Printer Setup's sample page shows: `base` with the paper, orientation and margins now in the dialog (a margin
/// that does not read as a number keeps its value from `base`).
fn sample_setup(d: &Dlg, base: &crate::print::PrinterSetup) -> crate::print::PrinterSetup {
    let mut s = base.clone();
    if let Some(p) = d.selected_text(1137).and_then(|name| crate::print::PAPERS.iter().find(|p| p.0 == name)) {
        s.paper = (p.1, p.2);
    }
    s.landscape = d.radio(&[1056, 1057]) == Some(1);
    for (i, c) in MARGIN_FIELDS.iter().enumerate() {
        if let Some(m) = crate::print::parse_margin(&d.text(*c), s.metric) {
            s.margins[i] = m;
        }
    }
    s
}

/// Fills Printer Setup's paper, orientation and margins from `s`.
fn show_printer_setup(d: &Dlg, s: &crate::print::PrinterSetup) {
    let mut papers: Vec<String> = crate::print::PAPERS.iter().map(|p| p.0.to_string()).collect();
    let name = s.paper_name();
    if !papers.contains(&name) {
        papers.push(name.clone());
    }
    // The paper box keeps its items sorted (its template style), so they go in sorted and are found by name.
    papers.sort();
    let refs: Vec<&str> = papers.iter().map(String::as_str).collect();
    d.set_own_items(1137, &refs, papers.iter().position(|p| *p == name).map(|p| p as u32));
    d.set_own_items(1138, &[bc_core::mark!("Automatically Select")], Some(0));
    d.set_radio(&[1056, 1057], usize::from(s.landscape));
    for (c, m) in MARGIN_FIELDS.iter().zip(s.margins) {
        d.set_text(*c, &s.margin_text(m));
    }
}

/// Document, Printer Setup and Global, Printer Setup (dialog 1071, spec 24, 2b): the paper, orientation and margins,
/// the printer (Printer... opens the system's printer dialog), and the formatted page size. Every document keeps its
/// own page size here: a print document is laid out again on it; a braille document, laid out on its embosser page
/// (observed: the page size of a braille document comes from its embosser setup), only keeps it, and its file
/// keeps it (spec A16.2).
fn printer_setup(global: bool) {
    use crate::print::{parse_margin, PrinterSetup, PAPERS};
    let title = if global { bc_core::mark!("Global: Printer Setup...") } else { bc_core::mark!("Document: Printer Setup...") };
    let doc = app::with(|a| {
        a.doc().map(|d| {
            let (lines, cells) = if d.kind == DocKind::Print { (d.lines, d.cells) } else { d.print_page };
            (d.key, d.kind, cells, lines, d.printer.clone())
        })
    });
    if !global && doc.is_none() {
        return;
    }
    let key = if global { 0 } else { doc.as_ref().map(|d| d.0).unwrap_or(0) };
    let mut setup: PrinterSetup = app::with(|a| match &doc {
        Some((.., Some(own))) if !global => own.clone(),
        _ => a.settings.printer.clone(),
    });
    let (lines, chars) = match doc {
        Some((_, _, c, l, _)) if !global => (l, c),
        _ => (setup.lines, setup.chars),
    };
    let d = open_dialog(1071, Some(title));
    show_printer_setup(&d, &setup);
    d.set_text(2003, &lines.to_string());
    d.set_text(2005, &chars.to_string());
    d.closes_with(1026);
    d.on_button(1038, move || crate::help::command(if global { 3102 } else { 2602 }));
    // The sample page follows the paper, orientation and margins as they are chosen and typed.
    let sample = crate::page_sample::PageSample::install(&d, &setup);
    if let Some(sample) = &sample {
        let (id, dialog, base, sample) = (d.id, d.dialog, setup.clone(), sample.clone());
        let redraw = std::rc::Rc::new(move || {
            let d = Dlg { id, dialog, page: None };
            sample.set(&sample_setup(&d, &base));
        });
        if let Some(c) = d.win(1137).and_then(|w| w.as_widget::<Choice>()) {
            let r = redraw.clone();
            c.on_selection_changed(move |_| r());
        }
        for cid in [1056, 1057] {
            let r = redraw.clone();
            d.on_radio(cid, move || r());
        }
        for cid in MARGIN_FIELDS {
            if let Some(t) = d.win(cid).and_then(|w| w.as_widget::<TextCtrl>()) {
                let r = redraw.clone();
                t.on_text_updated(move |_| r());
            }
        }
    }
    let mut driver = None;
    // Reads the paper and orientation chosen in the dialog into `setup`.
    let read_paper = |d: &Dlg, setup: &mut PrinterSetup| {
        if let Some(p) = d.selected_text(1137).and_then(|name| PAPERS.iter().find(|p| p.0 == name)) {
            setup.paper = (p.1, p.2);
        }
        setup.landscape = d.radio(&[1056, 1057]) == Some(1);
    };
    let (new_lines, new_chars) = loop {
        match d.show() {
            1026 => {
                read_paper(&d, &mut setup);
                if let Some(chosen) = crate::print::choose_printer(key, &mut setup) {
                    driver = Some(chosen);
                    show_printer_setup(&d, &setup);
                    if let Some(s) = &sample {
                        s.set(&sample_setup(&d, &setup));
                    }
                    // The margins typed stay as typed.
                }
            }
            1 => {
                read_paper(&d, &mut setup);
                let metric = d.text(MARGIN_FIELDS[0]).to_lowercase().contains("mm");
                let margins: Option<Vec<i32>> = MARGIN_FIELDS.iter().map(|c| parse_margin(&d.text(*c), setup.metric)).collect();
                let Some(margins) = margins else {
                    message("Each margin must be a number of 0 or more, in inches (for example 1\") or in millimetres (for example 25 mm).");
                    continue;
                };
                let fits = PrinterSetup { margins: [margins[0], margins[1], margins[2], margins[3]], ..setup.clone() }.margins_fit();
                if !fits {
                    message(PrinterSetup::MARGINS_MESSAGE);
                    continue;
                }
                setup.margins = [margins[0], margins[1], margins[2], margins[3]];
                setup.metric = metric;
                setup.margins_stored = true;
                // The page size: a corrected size is shown and asked about (question
                // 1000); Cancel keeps the dialog open on the corrected field.
                let (l, c, corrected) = bc_core::printer_setup::page_size_check(&d.text(2003), &d.text(2005));
                if corrected != 0 {
                    d.set_text(2003, &l.to_string());
                    d.set_text(2005, &c.to_string());
                    if !ok_cancel(&bc_core::printer_setup::page_size_question(l, c)) {
                        if let Some(w) = d.win(if corrected == 1 { 2003 } else { 2005 }) {
                            w.set_focus();
                            if let Some(t) = w.as_widget::<TextCtrl>() {
                                t.select_all();
                            }
                        }
                        continue;
                    }
                }
                break (l, c);
            }
            _ => {
                d.destroy();
                return;
            }
        }
    };
    d.destroy();
    if let Some(data) = driver {
        crate::print::keep_driver(key, data);
    }
    app::with(|a| {
        if global {
            setup.lines = new_lines;
            setup.chars = new_chars;
            settings_store::save_printer(&setup);
            a.settings.printer = setup;
        } else if let Some(doc) = a.doc_mut() {
            // A print document is laid out on the new size; a braille document keeps it.
            if doc.kind == DocKind::Print {
                doc.lines = new_lines;
                doc.cells = new_chars;
            } else {
                doc.print_page = (new_lines, new_chars);
            }
            doc.print_page_own = true;
            doc.printer = Some(setup);
        }
        a.apply_view();
    });
}

/// Shared with the web build (bc_core::table_list).
use bc_core::table_list::regrade;

/// Gives the active document `tables` and initial codes changed by `initial`, then refreshes the menus and the
/// translated line.
fn set_document_tables(tables: Option<[String; 4]>, initial: impl FnOnce(&str) -> String) {
    app::with(|a| {
        if let Some(d) = a.doc_mut() {
            if let Some(t) = tables {
                d.tables = t;
            }
            let codes = initial(&d.initial_codes());
            d.set_initial_codes(&codes);
            d.last_line_key.clear();
            d.dirty = true;
        }
        a.refresh_menus();
        a.update_status();
    });
}

/// The rules table the active document would be translated with, when BrailleCraft does not have it.
fn missing_table() -> Option<(String, usize)> {
    let (tables, braille) = app::with(|a| a.doc().map(|d| (d.tables.clone(), d.kind == DocKind::Braille)))?;
    let which = if braille { 2 } else { 0 };
    (!translation::has_table(&tables[which])).then(|| (tables[which].clone(), which))
}

/// When the active document names a translation table BrailleCraft does not have: says which, and asks whether to
/// choose another. Yes lists the languages (dialog 1052's list) and the document takes the one chosen, as from
/// Document, Translation Tables. None when no table is missing, else whether the document now has one.
pub(crate) fn choose_missing_table() -> Option<bool> {
    let (table, which) = missing_table()?;
    if !yes_no(&bc_core::tr!("This document names the translation table {table}, which BrailleCraft does not have. Do you want to choose another translation table for it?", table)) {
        return Some(false);
    }
    let entries: Vec<(usize, String)> = translation::with_list(|l| {
        l.entries.iter().enumerate().filter(|(_, e)| translation::has_table(&e.tables[which])).map(|(i, e)| (i, e.name.clone())).collect()
    });
    let names: Vec<&str> = entries.iter().map(|(_, n)| n.as_str()).collect();
    let d = open_dialog(1052, None);
    d.dialog.set_label(&bc_core::tr!("Translation Tables"));
    d.set_text(6, &bc_core::tr!("Choose a translation table:"));
    d.set_items(7, &names, Some(0));
    d.place_third();
    let ok = d.show_focused(7) == 1;
    let chosen = d.selection(7);
    d.destroy();
    let Some(&(entry, _)) = chosen.filter(|_| ok).and_then(|c| entries.get(c as usize)) else { return Some(false) };
    choose_language(entry);
    Some(true)
}

/// The language entry of the active document, its step in use, and the entry.
fn active_entry() -> Option<(usize, Option<usize>, bc_core::table_list::TableSetEntry)> {
    let tables = app::with(|a| a.doc().map(|d| d.tables.clone()))?;
    translation::with_list(|l| l.entry_for(&tables).map(|(e, s)| (e, s, l.entries[e].clone())))
}

/// Document, Learning Tables, Uncontracted or Fully Contracted: the document's language gives its four tables back
/// (a learning step in use ends), and the grade code in the initial codes changes to `code` ([g1l] uncontracted,
/// [g2u] fully contracted). The tables themselves do not change; tables without grade codes ignore them.
fn set_grade(code: &str) {
    let tables = active_entry().map(|(_, _, e)| e.tables);
    set_document_tables(tables, |i| regrade(i, code));
}

/// Document, Translation Tables, a region: the languages listed are that region's (and those the open documents use).
fn set_region(region: u32) {
    translation::set_region(region);
    settings_store::save_region(region);
    app::with(|a| a.refresh_menus());
}

/// Document, Translation Tables, a language: the document takes that entry's four tables, and every grade code
/// leaves its initial codes.
fn choose_language(entry: usize) {
    let Some(tables) = translation::with_list(|l| l.entries.get(entry).map(|e| e.tables.clone())) else { return };
    set_document_tables(Some(tables), |i| regrade(i, ""));
}

/// Document, Learning Tables, a learning course: dialog 1052 lists its steps ("Choose a contraction level:"), the
/// step in use chosen; OK gives the chosen step's table in place of the print-to-braille rules table, the
/// language's other three tables staying, and takes every grade code out of the initial codes. A double-click in
/// the list does nothing.
fn choose_learning_step(course: usize) {
    let Some((entry, step, e)) = active_entry() else { return };
    let courses = translation::with_list(|l| l.courses(entry));
    let Some(c) = courses.get(course) else { return };
    let names: Vec<String> = c.steps.iter().map(|&s| e.steps[s].name.clone()).collect();
    let choices: Vec<&str> = names.iter().map(String::as_str).collect();
    let selected = step.and_then(|s| c.steps.iter().position(|&x| x == s)).unwrap_or(0);
    let d = open_dialog(1052, None);
    d.set_items(7, &choices, Some(selected as u32));
    d.place_third();
    let ok = d.show_focused(7) == 1;
    let chosen = d.selection(7);
    d.destroy();
    if !ok {
        return;
    }
    let Some(&s) = c.steps.get(chosen.unwrap_or(0) as usize) else { return };
    let mut tables = e.tables.clone();
    tables[0] = e.steps[s].table.clone();
    set_document_tables(Some(tables), |i| regrade(i, ""));
}

/// Document, Hyphen Table: the document's table;
/// out again (the layout key holds the table).
fn set_hyphen(id: i32) {
    app::with(|a| {
        if let Some(d) = a.doc_mut() {
            let chosen = Hyphen::from_code((id - 2901) as u16);
            // The document is laid out again with the table chosen and is not marked as
            // changed (spec 36 section 12).
            if d.hyphen != chosen {
                d.hyphen = chosen;
                d.area_stale = true;
            }
        }
        a.update_status();
    });
}

/// Document, Add Style (dialog 1025, A12.5): the name, "Style can be nested", a style for basis ("(No Style)" first,
/// then the styles the Show choice lists), then Edit Style Codes (1044). A name the document has (case ignored)
/// asks 'Replace existing "NAME"?': Yes puts the new style in place of the old one, No gives message 2170.
fn add_style() {
    if active_area().is_none() {
        return;
    }
    use crate::translation::{codes_for_dialog, codes_from_dialog};
    let d = open_dialog(1025, None);
    d.set_text(7, NEW_STYLE_NAME);
    style_show(&d, 10, 12, Some(NO_STYLE), None);
    // "Style can be nested" starts checked for a name without the period (the default name has none).
    d.set_checked(8, true);
    // Choosing a style for basis puts its codes in the code fields: item k takes the style before, in the whole
    // sorted style list, the style listed at k (bc_core::doctext::basis_style).
    let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
    if let Some(list) = d.win(10).and_then(|w| w.as_widget::<ListBox>()) {
        list.on_selection_changed(move |_| {
            let k = me.selection(10).map_or(0, |k| k as usize);
            let listed = listed_styles(show_choice(&me, 12));
            let basis = bc_core::doctext::basis_style(&style_names(), &listed, k);
            let style =
                basis.and_then(|n| app::with(|a| a.doc().and_then(|doc| doc.styles.iter().find(|s| s.name == n).cloned())));
            me.set_text(14, &style.as_ref().map(|s| codes_for_dialog(&s.begin)).unwrap_or_default());
            me.set_text(16, &style.map(|s| codes_for_dialog(&s.end)).unwrap_or_default());
        });
    }
    // The name is checked in the dialog: empty, too long, the default name, invalid characters (that last check
    // left out with BypassStyleNameValidityCheck on).
    let bypass = settings_store::load_bypass_style_name_check();
    d.check_on_ok(move |d| style_name_problem_with(&d.text(7), bypass).map(|p| (7, p)));
    let ok = d.show() == 1;
    let (mut name, nested, mut begin, end) = (d.text(7), d.checked(8), d.text(14), d.text(16));
    d.destroy();
    if !ok {
        return;
    }
    // A style that cannot be nested is one whose name ends in a period.
    if !nested && !name.ends_with('.') {
        name.push('.');
    }
    // A name the period makes 32 characters long runs into the beginning codes, which Edit Style Codes then shows
    // empty.
    if bc_core::doctext::style_name_overruns_codes(&name) {
        begin.clear();
    }
    // Then Edit Style Codes (1044), with the codes from the first dialog.
    let e = open_dialog(1044, None);
    e.set_text(6, &bc_core::tr!("Edit codes for style: {name}", name));
    e.set_text(9, &begin);
    e.set_text(11, &end);
    e.check_on_ok(|d| [9, 11].into_iter().find_map(|f| style_codes_problem(&d.text(f)).map(|p| (f, p))));
    let ok = e.show() == 1;
    let (begin, end) = (e.text(9), e.text(11));
    e.destroy();
    if !ok {
        return;
    }
    if let Some(at) = bc_core::doctext::style_index_ignoring_case(&style_names(), &name) {
        if !yes_no(&bc_core::tr!("Replace existing \"{name}\"?", name)) {
            message("Unable to add style to style list.");
            return;
        }
        change_styles(|styles| {
            styles.remove(at);
        });
    }
    change_styles(|styles| {
        styles.push(Style {
            nested: !name.ends_with('.'),
            name,
            begin: codes_from_dialog(&begin),
            end: codes_from_dialog(&end),
        })
    });
}


fn modify_style() {
    let names = style_names();
    if names.is_empty() {
        message("This document has no styles yet. Use Document, Add Style to create one.");
        return;
    }
    let d = open_dialog(1026, None);
    style_show(&d, 8, 10, None, None);
    let load = move |d: &Dlg| {
        if let Some(name) = d.selected_text(8) {
            if let Some(s) = app::with(|a| a.doc().and_then(|doc| doc.styles.iter().find(|s| s.name == name).cloned())) {
                d.set_text(12, &crate::translation::codes_for_dialog(&s.begin));
                d.set_text(14, &crate::translation::codes_for_dialog(&s.end));
                // The code fields come disabled in the dialog resource; with a style chosen they can be edited.
                for cid in 11..=14 {
                    d.enable(cid, true);
                }
            }
        }
    };
    load(&d);
    let dialog_id = d.id;
    let dialog = d.dialog;
    // Codes that cannot be a style's are refused as Add Style refuses them; a double click on a style is OK.
    let problem = |d: &Dlg| [12, 14].into_iter().find_map(|f| style_codes_problem(&d.text(f)).map(|p| (f, p)));
    d.check_on_ok(problem);
    if let Some(list) = d.win(8).and_then(|w| w.as_widget::<ListBox>()) {
        let me = move || Dlg { id: dialog_id, dialog, page: None };
        list.on_selection_changed(move |_| load(&me()));
        list.on_item_double_clicked(move |_| {
            match problem(&me()) {
                Some((_, text)) => message(&text),
                None => dialog.end_modal(wxdragon::id::ID_OK),
            }
        });
    }
    d.on_button(6, move || {
        let outer = Dlg { id: dialog_id, dialog, page: None };
        let Some(old) = outer.selected_text(8) else { return };
        let r = Dlg::open(&outer.dialog, 1027, None);
        r.set_text(7, &old);
        r.set_checked(8, true);
        // Checked in the dialog: an empty name does nothing, a name the document has (in any case)
        // and invalid characters are refused with their messages.
        r.check_on_ok(|d| {
            let name: String = d.text(7).chars().take(31).collect();
            if name.is_empty() {
                return Some((7, String::new()));
            }
            if style_names().iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                return Some((7, bc_core::tr!("A style named {name} already exists.", name)));
            }
            if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
                return Some((7, bc_core::mark!("The style name contains invalid characters.  Style names may only contain letters (uppercase and lowercase), numbers, the period, the hyphen, and the underscore.").into()));
            }
            None
        });
        let ok = r.show() == 1;
        let (new, everywhere) = (r.text(7).trim().to_string(), r.checked(8));
        r.destroy();
        if !ok || new.is_empty() {
            return;
        }
        change_styles(|styles| {
            if let Some(s) = styles.iter_mut().find(|s| s.name == old) {
                s.name = new.clone();
            }
        });
        app::with(|a| {
            if let Some(i) = a.active.filter(|_| everywhere) {
                // The style's codes are renamed, in the running text where codes are marked; text that only
                // reads like the code is left as it is.
                let (o, c) = (bc_core::doctext::OPEN, bc_core::doctext::CLOSE);
                let running = a.docs[i].shown().to_running()
                    .replace(&format!("{o}es~{old}{c}"), &format!("{o}es~{new}{c}"))
                    .replace(&format!("{o}ee~{old}{c}"), &format!("{o}ee~{new}{c}"));
                let new = Shown::from_running(&running);
                a.put_text(i, &new);
            }
        });
        // The rename is the dialog's result: Modify Style closes with nothing else changed, as the reference's
        // does (FUN_007f2f30, the Rename button).
        dialog.end_modal(wxdragon::id::ID_CANCEL);
    });
    let ok = d.show() == 1;
    let (name, begin, end) = (d.selected_text(8), d.text(12), d.text(14));
    d.destroy();
    if !ok {
        return;
    }
    if let Some(name) = name {
        // Changed codes are asked about first (1002).
        use crate::translation::{codes_for_dialog, codes_from_dialog};
        let changed = app::with(|a| {
            a.doc()
                .and_then(|doc| doc.styles.iter().find(|s| s.name == name))
                .is_some_and(|s| begin != codes_for_dialog(&s.begin) || end != codes_for_dialog(&s.end))
        });
        if changed && !yes_no(&bc_core::tr!("Are you sure you want to change the codes associated with style \"{name}\"?", name)) {
            return;
        }
        change_styles(|styles| {
            if let Some(s) = styles.iter_mut().find(|s| s.name == name) {
                // A field is taken back only when it was changed, so text in a style that reads like a bracket
                // (a braille cell in a contents title) is not made into a code by showing it.
                if begin != codes_for_dialog(&s.begin) {
                    s.begin = codes_from_dialog(&begin);
                }
                if end != codes_for_dialog(&s.end) {
                    s.end = codes_from_dialog(&end);
                }
            }
        });
    }
}

/// Document, Delete Style: a document keeps at least one style (2172), and the style chosen is
/// removed only after Yes to 1026.
fn delete_style() {
    if let Some(s) = choose_style(1047) {
        if style_names().len() < 2 {
            message("There must always be at least one style.");
            return;
        }
        if !yes_no(&bc_core::tr!("Are you sure you want to remove style \"{}\"?", s.name)) {
            return;
        }
        change_styles(|styles| styles.retain(|x| x.name != s.name));
    }
}


/// The ending codes of the active document's style `name` (running text); None when it has no such style.
fn style_end(name: &str) -> Option<String> {
    app::with(|a| a.doc().and_then(|d| d.styles.iter().find(|s| s.name.eq_ignore_ascii_case(name)).map(|s| s.end.clone())))
}

/// Sets the active document's style `name` to these codes, added at the end when it has none; both empty removes it
/// (spec B14.6).
fn put_style(name: &str, begin: &str, end: &str) {
    change_styles(|styles| set_style(styles, name, begin, end));
}

fn set_style(styles: &mut Vec<Style>, name: &str, begin: &str, end: &str) {
    styles.retain(|s| !s.name.eq_ignore_ascii_case(name));
    if !begin.is_empty() || !end.is_empty() {
        styles.push(Style { name: name.to_string(), nested: !name.ends_with('.'), begin: begin.to_string(), end: end.to_string() });
    }
}

/// The active document's Word style map while Create Template is open, which puts it back: nothing for Edit, Undo.
fn template_map(begin: &str, end: &str) {
    app::with(|a| {
        if let Some(d) = a.doc_mut() {
            set_style(&mut d.styles, "word:mws", begin, end);
            d.last_line_key.clear();
        }
    });
}

/// Changes the active document's style list by `change`, which Edit, Undo takes back.
fn change_styles(change: impl FnOnce(&mut Vec<Style>)) {
    app::with(|a| {
        if let Some(i) = a.active {
            a.change_styles(i, change);
        }
    });
}

/// tocdef.txt read once a run; its error (2836, 2842, 2846) shown the first time only. The styles (none after an
/// error: the dialog then lists Custom alone).
fn tocdef_checked() -> Vec<bc_core::toc::TocStyle> {
    thread_local!(static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if !SHOWN.with(|s| s.replace(true)) {
        if let Some(path) = translation::tocdef_path() {
            let file = path.display().to_string();
            match std::fs::read_to_string(&path) {
                Err(_) => message(&bc_core::tr!("Can't open file {file}.", file)),
                Ok(text) => {
                    if let Err(e) = bc_core::toc::parse(&text) {
                        message(&e.message(&file));
                    }
                }
            }
        }
    }
    translation::tocdef()
}

/// The rp codes check before the dialog (spec B14.3, 3809): Yes adds [rpsN] and [rpeN] to the three heading styles.
fn toc_rp_check() {
    let family = app::with(|a| {
        let d = a.doc()?;
        bc_core::toc::missing_rp_codes(|n| d.styles.iter().find(|s| s.name.eq_ignore_ascii_case(n)).map(|s| s.begin.clone()))
    });
    let Some(k) = family else { return };
    if !yes_no(bc_core::toc::RP_QUESTION) {
        return;
    }
    change_styles(|styles| {
        for (i, name) in bc_core::toc::RP_STYLES[k].iter().enumerate() {
            if let Some(s) = styles.iter_mut().find(|s| s.name.eq_ignore_ascii_case(name)) {
                (s.begin, s.end) = bc_core::toc::with_rp_codes(i + 1, &s.begin, &s.end);
            }
        }
    });
}

/// The detail controls of dialog 1055, enabled for Custom only (spec B14.7).
const TOC_DETAILS: [i32; 16] = [8, 9, 12, 13, 16, 18, 20, 23, 25, 27, 30, 28, 40, 44, 38, 42];

/// Dialog 1055 shows a contents style's values.
fn toc_show(d: &Dlg, t: &bc_core::toc::TocStyle, custom: bool) {
    for (id, on) in [(8, t.suspend), (9, t.remove_newlines), (12, t.center_top), (13, t.number_top), (28, t.max_runover)] {
        d.set_checked(id, on);
    }
    for (id, v) in [(11, t.lowest), (16, t.one_left), (18, t.one_runover), (20, t.one_right), (23, t.multi_left), (25, t.multi_increment), (27, t.multi_runover), (30, t.multi_right)] {
        d.set_text(id, &v.to_string());
    }
    if let Some(g) = bc_core::toc::GUIDE_CHARS.iter().position(|&c| c == t.guide) {
        d.select(38, g as u32);
    }
    d.select(40, bc_core::toc::numpos_item(&t.numpos) as u32);
    if let Ok(u) = u32::try_from(t.page_numbers).map(|u| u.min(1)) {
        d.select(42, u);
    }
    d.set_text(44, &translation::codes_for_dialog(&t.end_codes));
    for id in TOC_DETAILS {
        d.enable(id, custom);
    }
}

/// Layout, Table of Contents' dialog 1055 on the active document (spec B14.7); OK writes the document's contents
/// style number, its Custom values, and the TOC:title, TOC:left, TOC:right (and for Custom TOC:end, TOC:numpos)
/// styles. Answers the style the table is made with, None after Cancel.
fn toc_dialog() -> Option<bc_core::toc::TocStyle> {
    use bc_core::toc::{self, TocStyle};
    use std::rc::Rc;
    let tocdef = tocdef_checked();
    let (number, own) = app::with(|a| a.doc().map(|d| toc::from_settings(&d.file_settings)))?;
    let numpos = style_end(toc::NUMPOS_STYLE).unwrap_or_default();
    let end_codes = style_end(toc::END_STYLE).unwrap_or_default();
    let own = toc::effective(-1, &own, &[], &numpos, &end_codes);
    // The list: tocdef's named entries, then Custom; each with its style number (-1 Custom).
    let mut items: Vec<(String, i64)> = tocdef.iter().enumerate().filter(|(_, s)| !s.name.is_empty()).map(|(i, s)| (s.name.clone(), i as i64 + 1)).collect();
    items.push((toc::CUSTOM.to_string(), -1));
    let at = items.iter().position(|i| i.1 == number).unwrap_or(items.len() - 1);
    let d = open_dialog(1055, None);
    let names: Vec<&str> = items.iter().map(|i| i.0.as_str()).collect();
    d.set_items(7, &names, Some(at as u32));
    d.set_own_items(38, &toc::GUIDE_NAMES, None);
    let places = toc::numpos_items();
    d.set_own_items(40, &places.iter().map(String::as_str).collect::<Vec<_>>(), None);
    d.set_own_items(42, &toc::USE_NAMES, None);
    // What each item shows: its tocdef entry, or the document's own values for Custom.
    let shown: Rc<Vec<TocStyle>> = Rc::new(items.iter().map(|i| toc::entry(i.1, &tocdef).cloned().unwrap_or_else(|| own.clone())).collect());
    toc_show(&d, &shown[at], items[at].1 < 0);
    for (id, style, default) in [(32, toc::TITLE_STYLE, toc::DEFAULT_TITLE), (34, toc::LEFT_STYLE, toc::DEFAULT_LEFT), (36, toc::RIGHT_STYLE, toc::DEFAULT_RIGHT)] {
        d.set_text(id, &style_end(style).map(|e| translation::codes_for_dialog(&e)).unwrap_or_else(|| default.to_string()));
    }
    let items = Rc::new(items);
    let copy = |d: &Dlg| Dlg { id: d.id, dialog: d.dialog, page: d.page };
    let (dc, it, sh) = (copy(&d), items.clone(), shown.clone());
    d.on_select(7, move || {
        if let Some(k) = dc.selection(7) {
            toc_show(&dc, &sh[k as usize], it[k as usize].1 < 0);
        }
    });
    const LOW: &str = bc_core::mark!("The highlighted value must be a number, with a value at least %d.");
    const HIGH: &str = bc_core::mark!("The highlighted value must be a number, with a value at most %d.");
    const LONG: &str = bc_core::mark!("The text is too long.");
    let it = items.clone();
    d.check_on_ok(move |d| {
        let custom = d.selection(7).is_none_or(|k| it[k as usize].1 < 0);
        let long = |id: i32| (d.text(id).chars().count() > toc::CODES_MAX).then(|| (id, LONG.to_string()));
        if custom {
            for (id, min, max) in toc::RANGES {
                if let Some(p) = check_range(d, id, min, max, LOW, HIGH) {
                    return Some(p);
                }
            }
            if let Some(p) = long(44) {
                return Some(p);
            }
        }
        for id in [32, 34, 36] {
            if let Some(p) = long(id) {
                return Some(p);
            }
        }
        let (id, min, max) = toc::LEVELS_RANGE;
        check_range(d, id, min, max, LOW, HIGH)
    });
    let ok = d.show() == 1;
    let k = d.selection(7).map_or(items.len() - 1, |k| k as usize);
    let n = |id: i32| bc_core::number_field::whole_number(&d.text(id)).unwrap_or(0);
    let fields = TocStyle {
        name: toc::CUSTOM.into(),
        suspend: d.checked(8),
        remove_newlines: d.checked(9),
        center_top: d.checked(12),
        number_top: d.checked(13),
        one_left: n(16),
        one_runover: n(18),
        one_right: n(20),
        multi_left: n(23),
        multi_increment: n(25),
        multi_runover: n(27),
        max_runover: d.checked(28),
        multi_right: n(30),
        guide: d.selection(38).and_then(|g| toc::GUIDE_CHARS.get(g as usize).copied()).unwrap_or(own.guide),
        page_numbers: d.selection(42).map_or(own.page_numbers, i64::from),
        lowest: n(11),
        numpos: toc::numpos_of_item(d.selection(40).unwrap_or(0) as usize),
        end_codes: translation::codes_from_dialog(&d.text(44)),
    };
    let headings = [32, 34, 36].map(|id| translation::codes_from_dialog(&d.text(id)));
    d.destroy();
    if !ok {
        return None;
    }
    let number = items[k].1;
    let block = if number < 0 {
        put_style(toc::END_STYLE, "", &fields.end_codes);
        put_style(toc::NUMPOS_STYLE, "", &fields.numpos);
        fields.clone()
    } else {
        // A named style keeps its values in tocdef; only Include Levels is taken from the dialog for this table.
        put_style(toc::END_STYLE, "", "");
        put_style(toc::NUMPOS_STYLE, "", "");
        TocStyle { lowest: fields.lowest, ..shown[k].clone() }
    };
    for ((style, begin), end) in [(toc::TITLE_STYLE, toc::TITLE_BEGIN), (toc::LEFT_STYLE, toc::LEFT_BEGIN), (toc::RIGHT_STYLE, toc::RIGHT_BEGIN)].into_iter().zip(&headings) {
        put_style(style, begin, end);
    }
    app::with(|a| {
        if let Some(doc) = a.doc_mut() {
            toc::put_settings(&mut doc.file_settings, number, (number < 0).then_some(&fields));
            doc.dirty = true;
        }
    });
    Some(block)
}

/// Layout, Generate Table of Contents (1413, spec B14.5): the rp check, dialog 1055, then the table made from the
/// laid-out document, put in at the caret or in place of the one generated before, as one undo step.
fn table_of_contents() {
    let braille = app::with(|a| a.doc().map(|d| d.kind == DocKind::Braille));
    if braille != Some(true) {
        return;
    }
    toc_rp_check();
    let Some(t) = toc_dialog() else { return };
    let Some((shown, caret, cells, lines, numbers, styles, hyphen, embosser, interpoint)) =
        app::with(|a| a.doc().map(|d| (d.shown(), d.caret(), d.cells, d.lines, d.page_numbers, d.styles.clone(), d.hyphen, d.embosser.clone(), d.layout.interpoint)))
    else {
        return;
    };
    if bc_core::toc::asks_inside_style(&shown, caret) && !yes_no(bc_core::toc::INSIDE_STYLE_QUESTION) {
        return;
    }
    let headings = bc_core::toc::Headings {
        title: style_end(bc_core::toc::TITLE_STYLE),
        left: style_end(bc_core::toc::LEFT_STYLE).unwrap_or_default(),
        right: style_end(bc_core::toc::RIGHT_STYLE).unwrap_or_default(),
    };
    let (_, layout, table) = app::layout_for(cells, lines, numbers, true, &styles, hyphen, &embosser, interpoint);
    let g = bc_core::toc::generate(&shown, caret, &t, &headings, cells as usize, &mut |s| bc_core::format::format(s, &layout, Some(&table)));
    if g.missing_print {
        message(bc_core::toc::NO_PRINT_NUMBERS);
    }
    app::with(|a| {
        if let Some(i) = a.active {
            a.edit_by(i, |e| {
                e.replace(g.from, g.to, &g.insert);
                Shown::default()
            });
        }
    });
    select_range(g.caret as i64, g.caret as i64);
}

/// The template file name of Create Template's name, in the folder chosen.
fn template_path(folder: &Path, name: &str) -> std::path::PathBuf {
    folder.join(format!("{name}.dxt"))
}

/// Writes the active document as template `name` in `folder` (spec B13.1): a text template when `flags` is 0x32
/// (no printer setup, no embosser setup, no text), else a document file with what the flags leave in. Errors: the
/// name the system refuses (2416, the dialog stays), any other (2822).
fn write_template(folder: &Path, name: &str, flags: u32) -> Result<(), (bool, String)> {
    let key = app::with(|a| a.doc().map(|d| d.key)).ok_or((false, String::new()))?;
    let bytes = if flags == 0x32 {
        let (header, styles) = app::with(|a| {
            let d = a.doc()?;
            let doc = document_bytes(d.key, 1).and_then(|b| bc_core::dxfile::read(&b).ok())?;
            let number = bc_core::toc::from_settings(&doc.settings).0;
            Some((bc_core::templates::dxt_header(&doc, &bc_core::toc::style_name(number, &translation::tocdef())), doc.styles))
        })
        .ok_or((false, String::new()))?;
        bc_core::templates::write_dxt(&header, &styles, &format!("{name}.dxt"))
    } else {
        let mut doc = document_bytes(key, 1).and_then(|b| bc_core::dxfile::read(&b).ok()).ok_or((false, String::new()))?;
        if flags & 1 == 0 {
            doc.text.clear();
            doc.caret = 0;
        }
        if flags & 0x10 != 0 {
            doc.embosser.clear();
            doc.layout = None;
        }
        if flags & 0x20 != 0 {
            doc.print_page = bc_core::dxfile::PRINT_PAGE_DEFAULT;
        }
        bc_core::dxfile::write(&doc)
    };
    let failed = |e: std::io::Error| (e.kind() == std::io::ErrorKind::InvalidInput || e.raw_os_error() == Some(123), bc_core::mark!("Error writing new template file.").to_string());
    std::fs::create_dir_all(folder).map_err(failed)?;
    std::fs::write(template_path(folder, name), bytes).map_err(|e| {
        let (invalid, text) = failed(e);
        (invalid, if invalid { bc_core::templates::INVALID_NAME.to_string() } else { text })
    })
}

/// Document, Create Template (2612, dialog 1028; spec B13.1): the active document's settings and styles (and, as
/// chosen, its printer and embosser setups and its text) kept as a template for the user or shared with others.
fn create_template() {
    use std::cell::Cell;
    use std::rc::Rc;
    if app::with(|a| a.doc().is_none()) {
        return;
    }
    let Some((user, shared)) = translation::template_folders() else { return };
    let saved_map = app::with(|a| a.doc().and_then(|d| d.styles.iter().find(|s| s.name == "word:mws").cloned()));
    let d = open_dialog(1028, None);
    let names = translation::with_templates(|t| t.map(|t| t.names_sorted()).unwrap_or_default());
    d.set_items(10, &names.iter().map(String::as_str).collect::<Vec<_>>(), None);
    let maps = translation::word_map_names();
    if !maps.is_empty() {
        let at = saved_map.as_ref().and_then(|m| maps.iter().position(|n| n.eq_ignore_ascii_case(&m.begin))).unwrap_or(0);
        d.set_items(17, &maps.iter().map(String::as_str).collect::<Vec<_>>(), Some(at as u32));
        d.set_checked(15, saved_map.is_some());
        d.enable(16, saved_map.is_some());
        d.enable(17, saved_map.is_some());
    }
    d.set_radio(&[19, 20], 0);
    d.set_checked(11, true);
    d.set_checked(12, true);
    d.enable(13, app::with(|a| a.doc().is_some_and(|d| !d.ed.doc.text.is_empty())));
    d.set_text(8, &bc_core::tr!("Untitled Template"));
    let flags = Rc::new(Cell::new(2u32));
    let copy = |d: &Dlg| Dlg { id: d.id, dialog: d.dialog, page: d.page };
    let kind = |d: &Dlg, f: u32| {
        d.set_shown(21, f == 0x32);
        d.set_shown(22, f != 0x32);
    };
    kind(&d, flags.get());
    for (id, bit) in [(11, 0x20), (12, 0x10), (13, 0x01)] {
        let (dc, f) = (copy(&d), flags.clone());
        d.on_check(id, move || {
            f.set(f.get() ^ bit);
            kind(&dc, f.get());
        });
    }
    let (dc, names2) = (copy(&d), names.clone());
    d.on_select(10, move || {
        if let Some(k) = dc.selection(10) {
            dc.set_text(8, &names2[k as usize]);
        }
    });
    let dc = copy(&d);
    d.on_check(15, move || {
        let on = dc.checked(15);
        dc.enable(16, on);
        dc.enable(17, on);
    });
    d.on_button(18, || {
        toc_rp_check();
        toc_dialog();
    });
    let (f, maps2) = (flags.clone(), maps.clone());
    d.check_on_ok(move |d| {
        // The Word style map, put in the document for the template only (it is put back afterwards).
        match d.checked(15).then(|| d.selection(17).and_then(|k| maps2.get(k as usize))).flatten() {
            Some(m) => template_map(m, ""),
            None => template_map("", ""),
        }
        let name = d.text(8);
        if let Some(problem) = bc_core::templates::name_problem(&name).filter(|p| p != bc_core::templates::INVALID_NAME) {
            return Some((8, problem));
        }
        let exists = translation::with_templates(|t| t.is_some_and(|t| t.by_name(&name).is_some()));
        if exists && !yes_no("A template of that name already exists. Would you like to overwrite it?") {
            return Some((8, String::new()));
        }
        if name.contains(['/', ':', '\\']) {
            return Some((8, bc_core::templates::INVALID_NAME.to_string()));
        }
        let folder = if d.checked(19) { user.clone() } else { Some(shared.clone()) };
        let Some(folder) = folder else { return Some((8, bc_core::mark!("Error writing new template file.").into())) };
        match write_template(&folder, &name, f.get()) {
            Ok(()) => {
                translation::reload_user_templates();
                if d.checked(14) {
                    settings_store::save_default_template(&name);
                }
                None
            }
            Err((true, text)) => Some((8, text)),
            Err((false, text)) => {
                if !text.is_empty() {
                    message(&text);
                }
                message("Unable to create template.");
                None
            }
        }
    });
    d.show();
    d.destroy();
    // The document's word:mws style as it was before (B13.1 item 2).
    match saved_map {
        Some(s) => template_map(&s.begin, &s.end),
        None => template_map("", ""),
    }
}

/// Document, Delete Template (2613, dialog 1048; spec B13.3): a template of the user's folder or the shared one,
/// removed after its question (1028, or 1030 for a shared one).
fn delete_template() {
    let Some((user, shared)) = translation::template_folders() else { return };
    let names: Vec<String> = translation::with_templates(|t| {
        let t = t?;
        let mut v: Vec<String> = user.iter().flat_map(|u| t.in_folder(u)).chain(t.in_folder(&shared)).map(|e| e.name.clone()).collect();
        v.dedup();
        Some(v)
    })
    .unwrap_or_default();
    let d = open_dialog(1048, None);
    d.set_items(7, &names.iter().map(String::as_str).collect::<Vec<_>>(), (!names.is_empty()).then_some(0));
    if let Some(list) = d.win(7).and_then(|w| w.as_widget::<ListBox>()) {
        let dialog = d.dialog;
        list.on_item_double_clicked(move |_| dialog.end_modal(wxdragon::id::ID_OK));
    }
    if names.is_empty() {
        message("There are no templates to delete.");
    }
    let ok = d.show() == 1;
    let name = d.selected_text(7).unwrap_or_default();
    d.destroy();
    if !ok || name.is_empty() {
        return;
    }
    if bc_core::templates::is_default_name(&name) {
        message("The default templates cannot be removed.");
        return;
    }
    let Some(path) = translation::with_templates(|t| t.and_then(|t| t.by_name(&name)).and_then(|e| e.path.clone())) else {
        message("Unable to remove template file.");
        return;
    };
    // INFERENCE (B13 STILL UNKNOWN 1): 1028 for the user's own template, 1030 for a shared one.
    let own = user.as_deref().is_some_and(|u| path.parent() == Some(u));
    let question = if own {
        bc_core::tr!("Are you sure that you want to remove the template: \"{name}\"?", name)
    } else {
        bc_core::tr!("The template \"{name}\" is Shared with Others. Are you sure that you want to remove it?", name)
    };
    if !yes_no(&question) {
        return;
    }
    if std::fs::remove_file(&path).is_err() {
        message("Unable to remove template file.");
    } else {
        translation::reload_user_templates();
    }
}

// ------------------------------------------------------------------ Global

const FONT_FACES: &[ViewFont] = &[ViewFont::Print, ViewFont::Braille, ViewFont::SimBraille];

fn default_views() {
    let current = app::with(|a| a.settings.default_views.clone());
    let d = open_dialog(1033, None);
    d.set_radio(&[7, 8, 9], FONT_FACES.iter().position(|f| *f == current.translated_font).unwrap_or(1));
    d.set_checked(10, current.print_full_page);
    d.set_checked(11, current.print_codes);
    d.set_checked(12, current.print_translated);
    d.set_radio(&[14, 15, 16], FONT_FACES.iter().position(|f| *f == current.braille_font).unwrap_or(0));
    d.set_checked(17, current.braille_full_page);
    d.set_checked(18, current.braille_codes);
    d.set_checked(19, current.braille_translated);
    d.set_checked(20, current.six_key);
    if d.show() == 1 {
        let v = app::DefaultViews {
            translated_font: FONT_FACES[d.radio(&[7, 8, 9]).unwrap_or(1)],
            print_full_page: d.checked(10),
            print_codes: d.checked(11),
            print_translated: d.checked(12),
            braille_font: FONT_FACES[d.radio(&[14, 15, 16]).unwrap_or(0)],
            braille_full_page: d.checked(17),
            braille_codes: d.checked(18),
            braille_translated: d.checked(19),
            six_key: d.checked(20),
        };
        settings_store::save_default_views(&v);
        app::with(|a| {
            a.settings.default_views = v;
            a.apply_view();
        });
    }
    d.destroy();
}

/// Global, Internationalization (dialog 1051): filled from the settings; Support
/// UI Automation (14) enables the screen reader choice (15, 16); a double-click in either list is OK.
fn internationalization() {
    let (current, uia, prefer, access) =
        app::with(|a| (a.settings.encoding.clone(), a.settings.reader.uia, a.settings.prefer_patterns, a.settings.access_patterns));
    let list = encodings::all();
    let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
    let pos = list.iter().position(|e| e.id == current).map(|p| p as u32);
    let d = open_dialog(1051, None);
    // The languages of the menus and dialogs, by the names shown.
    let used = crate::ui_language::in_use();
    let mut languages: Vec<(String, String)> =
        crate::ui_language::languages().iter().map(|l| (bc_core::ui_text::shown_name(l), l.id.clone())).collect();
    languages.sort_by_key(|l| l.0.to_lowercase());
    let language_names: Vec<&str> = languages.iter().map(|l| l.0.as_str()).collect();
    d.set_items(7, &language_names, languages.iter().position(|l| l.1 == used).map(|p| p as u32));
    d.set_own_items(10, &names, pos);
    d.set_radio(&[11, 12], usize::from(prefer));
    d.set_checked(14, uia);
    d.set_radio(&[15, 16], usize::from(access));
    let reader_choice = |d: &Dlg| {
        let on = d.checked(14);
        d.enable(15, on);
        d.enable(16, on);
    };
    reader_choice(&d);
    let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
    d.on_check(14, move || reader_choice(&me));
    for l in [7, 10] {
        if let Some(list) = d.win(l).and_then(|w| w.as_widget::<ListBox>()) {
            let dialog = d.dialog;
            list.on_item_double_clicked(move |_| dialog.end_modal(wxdragon::id::ID_OK));
        }
    }
    let ok = d.show() == 1;
    let language = d.chosen_in(7, &language_names).map(|i| languages[i].1.clone()).filter(|l| *l != used);
    let chosen = d.selection(10).and_then(|i| list.get(i as usize)).map(|e| e.id.clone());
    let uia = d.checked(14);
    let prefer = d.radio(&[11, 12]) == Some(1);
    let access = d.radio(&[15, 16]) == Some(1);
    d.destroy();
    if !ok {
        return;
    }
    // At once, with no restart; the braille encoding below also.
    if let Some(l) = language {
        crate::ui_language::change(&l);
    }
    app::with(|a| {
        a.settings.reader.uia = uia;
        a.settings.prefer_patterns = prefer;
        a.settings.access_patterns = access;
        for doc in a.docs.iter_mut() {
            doc.area_stale = true;
            doc.last_line_key.clear();
        }
    });
    // The editing windows answer UI Automation clients only while it is on (spec 15).
    unsafe { wxdragon_sys::wxd_DocEditor_SetSupportUIAutomation(uia) };
    settings_store::save_internationalization(chosen.as_deref().unwrap_or(&current), uia, prefer, access);
    let Some(new) = chosen.filter(|n| *n != current) else {
        app::with(|a| a.apply_view());
        return;
    };
    // Braille documents keep their cells: their text is rewritten in the new encoding's characters; codes keep theirs.
    app::with(|a| {
        let before = encodings::find(&current);
        let after = encodings::find(&new);
        for doc in a.docs.iter_mut().filter(|d| d.kind == DocKind::Braille) {
            let shown = translation::convert_braille(&doc.shown(), before, after);
            doc.set_shown(&shown);
            doc.history.change_texts(|s| translation::convert_braille(s, before, after));
        }
        a.settings.encoding = new;
        for doc in a.docs.iter_mut() {
            doc.last_line_key.clear();
        }
        a.apply_view();
    });
}

fn global_fonts() {
    let current = app::with(|a| a.settings.fonts.clone());
    let system = crate::print::font_names();
    let faces = bc_core::font_list::font_list(&system, true);
    let status = bc_core::font_list::font_list(&system, false);
    let pick = |list: &[String], name: &str| list.iter().position(|f| f == name).map(|p| p as u32).or(Some(0));
    let faces_ref: Vec<&str> = faces.iter().map(String::as_str).collect();
    let status_ref: Vec<&str> = status.iter().map(String::as_str).collect();
    let d = open_dialog(1049, None);
    d.set_items(7, &faces_ref, pick(&faces, &current.print_face));
    d.set_text(9, &current.print_size.to_string());
    d.set_text(11, &current.braille_size.to_string());
    // Printed output (spec 24, 2c): auto-determine the point size, or the print font's and the braille fonts' sizes;
    // the two sizes and their labels (13 to 16) are greyed while auto-determine is checked.
    d.set_checked(12, current.print_auto);
    d.set_text(14, &current.print_output_size.to_string());
    d.set_text(16, &current.braille_output_size.to_string());
    let output_enabled = |d: &Dlg, on: bool| {
        for c in 13..=16 {
            d.enable(c, on);
        }
    };
    output_enabled(&d, !current.print_auto);
    let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
    d.on_check(12, move || output_enabled(&me, !me.checked(12)));
    d.set_items(18, &status_ref, pick(&status, &current.status_face));
    d.set_text(20, &current.status_size.to_string());
    // The checks of the Fonts dialog, in this order: a font chosen in the print font list (none chosen keeps
    // the dialog open with no message), each size 5 to 180 points, a font chosen in the status line list.
    d.check_on_ok(|d| {
        const PRINT: (&str, &str) = (bc_core::mark!("The print font point size must not be less than %d."), bc_core::mark!("The print font point size must not be greater than %d."));
        const BRAILLE: (&str, &str) = (bc_core::mark!("The braille font point size must not be less than %d."), bc_core::mark!("The braille font point size must not be greater than %d."));
        let chosen = |list: i32| d.selection(list).is_some().then_some(()).ok_or((list, String::new()));
        let size = |field: i32, (low, high): (&str, &str)| check_range(d, field, 5, 180, low, high).map_or(Ok(()), Err);
        let all = || -> Result<(), (i32, String)> {
            chosen(7)?;
            size(9, PRINT)?;
            size(11, BRAILLE)?;
            size(14, PRINT)?;
            size(16, BRAILLE)?;
            chosen(18)?;
            size(20, PRINT)
        };
        all().err()
    });
    if d.show() == 1 {
        let print_face = d.selected_text(7);
        let (ps, bs, ss) = (d.number(9), d.number(11), d.number(20));
        let (auto, pos, bos) = (d.checked(12), d.number(14), d.number(16));
        let status_face = d.selected_text(18);
        app::with(|a| {
            let f = &mut a.settings.fonts;
            f.print_auto = auto;
            if let Some(n) = pos {
                f.print_output_size = n as i32;
            }
            if let Some(n) = bos {
                f.braille_output_size = n as i32;
            }
            if let Some(p) = print_face {
                f.print_face = p;
            }
            if let Some(n) = ps {
                f.print_size = n as i32;
            }
            if let Some(n) = bs {
                f.braille_size = n as i32;
            }
            if let Some(n) = ss {
                f.status_size = n as i32;
            }
            if let Some(s) = status_face {
                f.status_face = s;
            }
            settings_store::save_fonts(f);
            crate::set_status_font(a);
            a.apply_view();
        });
    }
    d.destroy();
}

/// Global, View Preferences (dialog 1034, spec 24 2d.1 and 2d.2): filled from the settings, not from dialog memory.
/// OK takes the six-key set first: a set changed from the one kept is checked (bc_core::sixkey::six_key_set_problem),
/// and one refused gives message 2768 with the field selected, the dialog staying open.
/// Then the other values are kept, and every open document is redrawn when verbose labels, line
/// numbers or the translated line codes changed.
fn view_preferences() {
    let (set, verbose, p) = app::with(|a| (a.settings.six_key_set.clone(), a.settings.verbose_labels, a.settings.view_prefs));
    let d = open_dialog(1034, None);
    d.set_text(7, &p.bell_position.to_string());
    d.set_checked(9, verbose);
    d.set_checked(10, p.line_numbers);
    d.set_checked(12, p.locator_on_open);
    d.set_checked(13, p.locator_on_open);
    d.set_checked(14, p.locator_on_view_switch);
    d.set_checked(15, p.locator_on_shift);
    d.set_own_items(17, &[bc_core::mark!("Hide All"), bc_core::mark!("Hide Idle"), bc_core::mark!("Show All")], Some(p.line_codes.index() as u32));
    d.set_text(19, &set);
    let kept = set.clone();
    d.check_on_ok(move |d| {
        let keys = d.text(19);
        if keys == kept {
            return None;
        }
        bc_core::sixkey::six_key_set_problem(&keys).map(|m| (19, m.to_string()))
    });
    if d.show() != 1 {
        d.destroy();
        return;
    }
    let keys = d.text(19).to_lowercase();
    // The margin bell position is read as a whole number, with no range check (an entry that is not one keeps 0).
    let new = app::ViewPrefs {
        bell_position: d.text(7).trim().parse().unwrap_or(0),
        line_numbers: d.checked(10),
        locator_on_open: d.checked(12),
        locator_on_view_switch: d.checked(14),
        locator_on_shift: d.checked(15),
        line_codes: d.selection(17).and_then(|i| app::LineCodes::ALL.get(i as usize).copied()).unwrap_or(app::LineCodes::HideIdle),
    };
    let verbose_new = d.checked(9);
    d.destroy();
    settings_store::save_six_key_set(&keys);
    settings_store::save_view_prefs(verbose_new, &new);
    let redraw = verbose_new != verbose || new.line_numbers != p.line_numbers || new.line_codes != p.line_codes;
    app::with(|a| {
        a.settings.six_key_set = keys;
        a.settings.verbose_labels = verbose_new;
        a.settings.view_prefs = new;
        if redraw {
            a.apply_view();
        }
        a.update_status();
    });
}

/// The message for a shortcut code field (Global, Shortcut Preferences), or None when it is accepted.
fn shortcut_field_problem(text: &str) -> Option<String> {
    const LONGEST: usize = 99;
    let n = text.encode_utf16().count();
    if n == 0 {
        return Some(bc_core::mark!("The shortcut string is empty.").into());
    }
    if n > LONGEST {
        return Some(bc_core::tr!("The shortcut string must not be longer than {LONGEST} characters.", LONGEST));
    }
    (!codes_properly_marked(text)).then(|| bc_core::mark!("Some codes are not properly started or terminated.").into())
}

fn shortcut_preferences() {
    let s = app::with(|a| a.settings.shortcuts.clone());
    let d = open_dialog(1022, None);
    d.set_text(7, &s.grade0);
    d.set_text(9, &s.flush_right_leader);
    d.set_text(11, &s.cbc);
    d.set_text(13, &s.new_line);
    d.set_text(15, &s.new_page);
    d.set_text(17, &s.new_ref_page);
    d.set_radio(&[19, 20, 21], s.page_nav.min(2));
    d.set_radio(&[23, 24, 25], s.control_page_nav.min(2));
    // The page-navigation radio buttons are kept as soon as one is clicked; Cancel does not take them back.
    for (group, ids) in [(0, [19, 20, 21]), (1, [23, 24, 25])] {
        for (k, id) in ids.into_iter().enumerate() {
            d.on_radio(id, move || {
                let (page, control) = app::with(|a| {
                    let sc = &mut a.settings.shortcuts;
                    if group == 0 {
                        sc.page_nav = k;
                    } else {
                        sc.control_page_nav = k;
                    }
                    (sc.page_nav, sc.control_page_nav)
                });
                settings_store::save_page_nav(page, control);
            });
        }
    }
    // Each code field is checked in the dialog, in order: not empty, at most 99
    // characters, codes properly started and ended.
    d.check_on_ok(|d| first_shortcut_problem([7, 9, 11, 13, 15, 17].map(|f| d.text(f))));
    d.place_third();
    if d.show_focused(7) == 1 {
        let codes = [7, 9, 11, 13, 15, 17].map(|f| d.text(f));
        app::with(|a| {
            let new = shortcuts_after(&a.settings.shortcuts, Some(codes));
            settings_store::save_shortcuts(&new);
            a.settings.shortcuts = new;
        });
    }
    d.destroy();
}

/// The first shortcut field refused, in the order 7, 9, 11, 13, 15, 17 (`fields` holds their texts in that order),
/// with its message; each field is checked for its length, then its codes.
fn first_shortcut_problem(fields: [String; 6]) -> Option<(i32, String)> {
    [7, 9, 11, 13, 15, 17].into_iter().zip(fields).find_map(|(field, text)| shortcut_field_problem(&text).map(|m| (field, m)))
}

/// The shortcuts after Shortcut Preferences closes: OK (`codes` the six field texts, in the order of
/// first_shortcut_problem) takes the six codes; Cancel keeps them. The page-navigation choices in `now` are already
/// the ones clicked, kept either way.
fn shortcuts_after(now: &app::Shortcuts, codes: Option<[String; 6]>) -> app::Shortcuts {
    let mut new = now.clone();
    if let Some([grade0, flush, cbc, line, page, ref_page]) = codes {
        new.grade0 = grade0;
        new.flush_right_leader = flush;
        new.cbc = cbc;
        new.new_line = line;
        new.new_page = page;
        new.new_ref_page = ref_page;
    }
    new
}

/// At start-up on Windows: offers the JAWS script set in `source` for installing (jaws_install.rs), with the
/// question of dialog 1058 (Yes 4, No 5, "Do not ask this again" 8). A kept answer is kept as the answer plus one in
/// the settings section AddIns (1 no, 2 yes); the dialog opens with focus on Yes. After installing, Yes to the
/// restart question starts the program again with the same arguments and this run ends ("Restart failed" first when
/// it cannot be started).
#[cfg(windows)]
pub fn jaws_start_up(source: &std::path::Path) {
    use crate::jaws_install::{self, OfferAnswer};
    let section = jaws_install::SETTINGS_SECTION;
    let restart = jaws_install::at_start_up(
        source,
        |key| settings_store::kept_answer(section, key).map(|a| a == 1),
        |key, install| settings_store::keep_answer(section, key, u32::from(install)),
        || {
            let d = open_dialog(1058, None);
            d.closes_with(4);
            d.closes_with(5);
            let closed = d.show_focused(4);
            let answer = OfferAnswer { install: closed == 4, do_not_ask_again: d.checked(8) };
            d.destroy();
            answer
        },
        || yes_no(jaws_install::RESTART_TEXT),
    );
    if restart {
        let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(std::env::args_os().skip(1)).spawn());
        if started.is_err() {
            message("Restart failed");
        }
        std::process::exit(0);
    }
}

/// The build date as a long date ("October 16, 2026"), from the time build.rs recorded.
pub fn build_date() -> String {
    long_date(env!("BC_BUILD_EPOCH").parse::<i64>().unwrap_or(0))
}

/// `seconds` since 1970 (UTC) as a long date.
fn long_date(seconds: i64) -> String {
    const MONTHS: [&str; 12] = [
        bc_core::mark!("January"),
        bc_core::mark!("February"),
        bc_core::mark!("March"),
        bc_core::mark!("April"),
        bc_core::mark!("May"),
        bc_core::mark!("June"),
        bc_core::mark!("July"),
        bc_core::mark!("August"),
        bc_core::mark!("September"),
        bc_core::mark!("October"),
        bc_core::mark!("November"),
        bc_core::mark!("December"),
    ];
    let days = seconds.div_euclid(86_400);
    // Days since 1970-01-01 to a calendar date (the proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    bc_core::tr!("{month} {day}, {year}", month = tr(MONTHS[(month - 1) as usize]), day, year)
}

/// Help, About (dialog 1016, spec 04f): 7 the program, 8 its version and build date in the resource's own form; the
/// service release line (9) stays hidden, as there is none; there are no licence lines or Activate
/// buttons.
fn about() {
    let d = open_dialog(1016, None);
    d.set_text(8, &bc_core::tr!("Version {}   Build Date: {}", env!("CARGO_PKG_VERSION"), build_date()));
    d.set_text(10, &bc_core::tr!("Braille translation: the BrailleCraft engine, {}", crate::translation::table_count()));
    d.show();
    d.destroy();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::open_styles;

    #[test]
    fn long_dates() {
        assert_eq!(long_date(0), "January 1, 1970");
        assert_eq!(long_date(951_782_400), "February 29, 2000");
        assert_eq!(long_date(1_792_108_800 + 86_399), "October 16, 2026");
        assert_eq!(long_date(4_107_542_400), "March 1, 2100");
    }

    #[test]
    fn formatted_braille_in_caps_national_and_unicode_encodings() {
        let doc = Shown::plain(",! cat\u{a0}sat");
        let pages = bc_core::format::format(&doc, &bc_core::format::Layout::braille(12, 2), None);
        let na = encodings::find(encodings::DEFAULT);
        assert_eq!(brf_bytes(&pages, na, 0), b",! CAT SAT\r\n\r\n\x0c".to_vec());
        // North American English, not in capitals.
        let pos = 1 + encodings::all().iter().position(|e| e.id == encodings::DEFAULT).unwrap();
        assert_eq!(brf_bytes(&pages, na, pos), b",! cat sat\r\n\r\n\x0c".to_vec());
        // Unicode braille: every cell, the blank ones too, in the braille block.
        let unicode = 1 + encodings::all().len();
        assert_eq!(String::from_utf8(brf_bytes(&pages, na, unicode)).unwrap(), "⠠⠮⠀⠉⠁⠞⠀⠎⠁⠞\r\n\r\n\u{c}");
        // A character no cell stands for.
        let pages = bc_core::format::format(&Shown::plain("a\u{e9}"), &bc_core::format::Layout::braille(12, 1), None);
        assert_eq!(brf_bytes(&pages, na, 0), b"A*\r\n\x0c".to_vec());
    }

    #[test]
    fn formatted_text_is_western_european() {
        let pages = bc_core::format::format(&Shown::plain("Caf\u{e9} \u{3b1}"), &bc_core::format::Layout::print(20, 1), None);
        assert_eq!(prf_bytes(&pages, "ISO-8859-1"), b"Caf\xe9 #\r\n\x0c".to_vec());
        assert_eq!(prf_bytes(&pages, "WINDOWS-1253"), b"Caf# \xe1\r\n\x0c".to_vec());
    }

    #[test]
    fn open_styles_follow_the_codes() {
        assert_eq!(open_styles(&Shown::marked("[es~a]x[es~b]y[ee~b]z"), 21), vec!["a".to_string()]);
        // Typed brackets are text, not style codes.
        assert!(open_styles(&Shown::plain("[es~a]x"), 7).is_empty());
    }

    #[test]
    fn shortcut_fields_are_checked_as_specified() {
        assert_eq!(shortcut_field_problem("[g0]"), None);
        assert_eq!(shortcut_field_problem("[l]text"), None);
        assert_eq!(shortcut_field_problem("").as_deref(), Some("The shortcut string is empty."));
        let long = "x".repeat(100);
        assert_eq!(shortcut_field_problem(&long).as_deref(), Some("The shortcut string must not be longer than 99 characters."));
        assert!(shortcut_field_problem(&"x".repeat(99)).is_none());
        assert_eq!(style_codes_problem("[ind3][hds2]"), None);
        assert_eq!(style_codes_problem(""), None);
        assert_eq!(style_codes_problem("[d~Chapter ]"), None);
        assert_eq!(
            style_codes_problem("[ind3] x").as_deref(),
            Some("You cannot place text in a style definition.  To include text, use the [d~] or [q~] codes.")
        );
        assert_eq!(style_codes_problem(&"[p]".repeat(400)).as_deref(), Some("The code string for the style is too long."));
        for bad in ["[g0", "g0]", "[[g0]]", "[a]]"] {
            assert_eq!(shortcut_field_problem(bad).as_deref(), Some("Some codes are not properly started or terminated."), "{bad}");
        }
        // The first failing field wins, in the order 7, 9, 11, 13, 15, 17.
        let fields = |f: [&str; 6]| f.map(String::from);
        let bad = first_shortcut_problem(fields(["[cz]", "[x", "[cb]", "[<]", "", "[lea]"]));
        assert_eq!(bad.map(|b| b.0), Some(9));
        // A field is checked for its length before its codes: an empty field 7 reports only that it is empty.
        let bad = first_shortcut_problem(fields(["", "[x", "[cb]", "[<]", "[pg]", "[lea]"]));
        assert_eq!(bad, Some((7, "The shortcut string is empty.".to_string())));
        assert_eq!(first_shortcut_problem(fields(["[cz]", "[fr]", "[cb]", "[<]", "[pg]", "[lea]"])), None);
    }

    #[test]
    fn page_nav_saved_without_ok() {
        let old = app::Settings::default().shortcuts;
        // The radios clicked change the kept choices at once; Cancel then keeps them and the old six codes.
        let mut now = old.clone();
        now.page_nav = 2;
        now.control_page_nav = 0;
        let after = shortcuts_after(&now, None);
        assert_eq!((after.page_nav, after.control_page_nav), (2, 0));
        assert_eq!((after.grade0.as_str(), after.new_ref_page.as_str()), (old.grade0.as_str(), old.new_ref_page.as_str()));
        let codes = ["a", "b", "c", "d", "e", "f"].map(String::from);
        let after = shortcuts_after(&now, Some(codes));
        assert_eq!((after.grade0.as_str(), after.new_ref_page.as_str(), after.page_nav), ("a", "f", 2));
    }

    #[test]
    fn page_numbering_messages() {
        let (low, high) = ("not less than %d.", "not greater than %d.");
        let read = |t: &str| bc_core::number_field::read_number(t, bc_core::number_field::FIRST_PAGE_WIDTH);
        assert_eq!(check_number_read(read("0"), 31, low, high), Some((31, "not less than 1.".to_string())));
        assert_eq!(check_number_read(read("x"), 31, low, high), Some((31, "The number entered is not valid.".to_string())));
        assert_eq!(check_number_read(read(" 5"), 31, low, high).map(|p| p.1), Some("The number entered is not valid.".into()));
        assert_eq!(check_number_read(read("123456"), 31, low, high), None);
        assert_eq!(check_number_read(read("7"), 31, low, high), None);
    }
}
