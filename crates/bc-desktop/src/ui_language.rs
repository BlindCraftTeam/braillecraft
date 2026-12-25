//! The language of the menus and dialogs: the UserLanguage setting (the language's tag; empty for the system's
//! language), chosen in Global, Internationalization and changed at once, without a restart. The texts and the catalogs
//! are bc_core::ui_text's.

use std::path::PathBuf;

use bc_core::ui_text::{self, UiLanguage};
use wxdragon::prelude::*;
use wxdragon::translations::Locale;

use crate::{app, settings_store};

const KEY: &str = "UserLanguage";

/// The folder of the catalogs beside the program.
fn folder() -> Option<PathBuf> {
    crate::resource_dir("tables/ui", "../../tables/ui", "braillecraft.pot")
}

/// The languages there are: English and those with a catalog.
pub fn languages() -> Vec<UiLanguage> {
    folder().map_or_else(|| vec![ui_text::english()], |f| ui_text::languages(&f))
}

/// The tag of the language in use: the one set, else the system's when there is a catalog of it, else English.
pub fn in_use() -> String {
    let set = settings_store::get(settings_store::ROOT, KEY).unwrap_or_default();
    let system = Locale::get_language_canonical_name(Locale::get_system_language()).unwrap_or_default();
    ui_text::choose(set.trim(), [system.as_str()], &languages())
}

/// Puts the language set, or the system's, to use. At the start, before any text is shown.
pub fn start() {
    if let Some(f) = folder() {
        ui_text::set_language(&f, &in_use());
    }
    native_texts();
    tell_scripts();
}

/// Changes to the language `id`: the setting is kept, and the menus, the status lines and all that opens from now on are
/// in it.
pub fn change(id: &str) {
    settings_store::set(settings_store::ROOT, KEY, id);
    start();
    if let Err(e) = crate::dlg::load_resources() {
        eprintln!("BrailleCraft: {e}");
    }
    // Once the command that is running, itself a menu's, has ended.
    wxdragon::call_after(Box::new(|| {
        app::with(|a| {
            a.menus = crate::menu::install(&a.frame);
            for doc in a.docs.iter_mut() {
                crate::documents::name_windows(&doc.area, &doc.line);
                doc.last_line_key.clear();
            }
            a.apply_view();
            a.set_title();
        })
    }));
}

/// The texts the native code shows by itself.
fn native_texts() {
    for text in [
        bc_core::mark!("Close Tab"),
        bc_core::mark!("Move Tab Left"),
        bc_core::mark!("Move Tab Right"),
        bc_core::mark!("Close {name}"),
        bc_core::mark!("Type text here. Use Control-[ to enter codes or Control-< to start or end a style."),
    ] {
        let c = |t: &str| std::ffi::CString::new(t).unwrap_or_default();
        unsafe { wxdragon_sys::wxd_UiText_Set(c(text).as_ptr(), c(&ui_text::tr(text)).as_ptr()) };
    }
}

/// Shows a message box with its buttons in the interface language; in English they are the system's own.
pub fn show_box(d: &MessageDialog) -> i32 {
    if ui_text::is_translated() {
        d.set_yes_no_labels(&bc_core::tr!("&Yes"), &bc_core::tr!("&No"));
        d.set_ok_cancel_labels(&bc_core::tr!("OK"), &bc_core::tr!("Cancel"));
    }
    d.show_modal()
}

/// The words the scripts for screen readers look for in the window, in a file of the settings folder for as long as the
/// language is not English: "English=in the language" on each line under [Words].
fn tell_scripts() {
    let Some(file) = bc_core::paths::settings_dir().map(|d| d.join("ui-words.ini")) else { return };
    if !ui_text::is_translated() {
        let _ = std::fs::remove_file(file);
        return;
    }
    let end = if cfg!(windows) { "\r\n" } else { "\n" };
    let mut text = format!("[Words]{end}");
    for word in [
        bc_core::mark!("Braille Document"),
        bc_core::mark!("New Braille Document"),
        bc_core::mark!("Print Document"),
        bc_core::mark!("New Print Document"),
        bc_core::mark!("Document Editing Window"),
        bc_core::mark!("Translated line"),
        bc_core::mark!("Current Style:"),
        bc_core::mark!("Page:"),
        bc_core::mark!("Line:"),
        bc_core::mark!("Column:"),
        bc_core::mark!("Keys:"),
        bc_core::mark!("Row"),
        bc_core::mark!("Col"),
        bc_core::mark!("Matrix"),
        bc_core::mark!("Matrix Left Fence"),
        bc_core::mark!("Matrix Right Fence"),
        bc_core::mark!("Linear Table"),
        bc_core::mark!("Listed Table"),
        bc_core::mark!("Two-Page Table"),
        bc_core::mark!("Error message 0"),
        bc_core::mark!("Error"),
        // In dialogs and menus.
        "&View",
        "&Translated Line",
        bc_core::mark!("File: New..."),
        bc_core::mark!("Edit: Find..."),
        bc_core::mark!("Edit: Replace..."),
        bc_core::mark!("Spell Check..."),
        bc_core::mark!("Unknown word:"),
        bc_core::mark!("Suggested replacements:"),
        bc_core::mark!("Confirm Replacement"),
        bc_core::mark!("OK"),
    ] {
        text += &format!("{}={}{end}", word.replace('&', ""), ui_text::tr(word).replace('&', ""));
    }
    // A new document's title is its name alone: what stands before its number.
    for (braille, word) in [(true, "Untitled Braille Document"), (false, "Untitled Print Document")] {
        let name = bc_core::autosave::untitled_name(braille, 1);
        text += &format!("{word}={}{end}", name.trim_end_matches('1').trim_end());
    }
    // UTF-16 on Windows, which its own functions for such files, and so JAWS, read.
    let bytes = if cfg!(windows) { [0xfeff].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect() } else { text.into_bytes() };
    let _ = file.parent().map(std::fs::create_dir_all);
    if let Err(e) = std::fs::write(&file, bytes) {
        eprintln!("BrailleCraft: {}: {e}", file.display());
    }
}
