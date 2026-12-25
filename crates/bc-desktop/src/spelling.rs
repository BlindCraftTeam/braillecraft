//! Edit, Spell Check (1220, Shift+F11) and Edit, Find Misspelling (1221, F11) (spec 37): the word list
//! tables/spelling/en.words and the user dictionary user.words in the settings folder, read at the first use; the
//! checking itself is bc_core::spelling.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use wxdragon::prelude::*;

use crate::app;
use crate::commands::{error_box, note_box, open_dialog};
use crate::dlg::Dlg;
use bc_core::doctext::Shown;
use bc_core::spelling::{Flag, Found, Speller, UserWords, WordList};

// The failures are shown in the "Error" box and the end messages in the "Note" box (spec 37 14.7).
const NOT_READY: &str = bc_core::mark!("The spell checker was not properly initialized.");
const NO_USER_FILE: &str = bc_core::mark!("No override dictionary was found for the spell checker.");
const ADD_FAILED: &str = bc_core::mark!("Unable to add word to dictionary.");
const END_OF_DOCUMENT: &str = bc_core::mark!("End of document reached.");
const END_OF_SELECTION: &str = bc_core::mark!("End of selection reached.");

/// The replacement typed in the dialog is read as at most 79 characters (an 80-byte field, spec 37 6.2).
const REPLACE_MAX: usize = 79;

struct State {
    folder: Option<PathBuf>,
    /// None until the first use; then the checker, or None when the word list could not be read.
    speller: Option<Option<Speller>>,
    /// Whether the user dictionary may be written: false when its file is there but could not be read, so it is
    /// never written over.
    user_writable: bool,
}

thread_local! {
    static STATE: RefCell<State> = const { RefCell::new(State { folder: None, speller: None, user_writable: true }) };
}

/// The folder of the word list (tables/spelling), given at start.
pub fn set_folder(folder: PathBuf) {
    STATE.with(|s| s.borrow_mut().folder = Some(folder));
}

fn user_file() -> Option<PathBuf> {
    bc_core::paths::settings_dir().map(|d| d.join("user.words"))
}

/// Reads the word list and the user dictionary the first time; false when there is no word list. A user
/// dictionary that is there but cannot be read is reported (2582) and left alone.
fn ready() -> bool {
    if STATE.with(|s| s.borrow().speller.is_some()) {
        return STATE.with(|s| matches!(s.borrow().speller, Some(Some(_))));
    }
    let folder = STATE.with(|s| s.borrow().folder.clone());
    let list = folder.and_then(|f| std::fs::read_to_string(f.join("en.words")).ok()).map(WordList::parse);
    let (user, writable) = match user_file().map(std::fs::read_to_string) {
        Some(Ok(t)) => (UserWords::parse(&t), true),
        Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => (UserWords::default(), true),
        _ => (UserWords::default(), false),
    };
    if !writable && list.is_some() {
        error_box(NO_USER_FILE);
    }
    let speller = list.map(|l| Speller::new(l, user));
    let ok = speller.is_some();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.speller = Some(speller);
        s.user_writable = writable;
    });
    ok
}

fn with_speller<R>(f: impl FnOnce(&mut Speller) -> R) -> Option<R> {
    STATE.with(|s| s.borrow_mut().speller.as_mut().and_then(|o| o.as_mut()).map(f))
}

/// Ignore all (`Flag::Session`) or Add to dictionary (`Flag::Accept`): the word goes in the user dictionary, which
/// is written at once (INFERENCE: spec 37 5 has it written at the program's end; at once nothing is lost when the
/// program does not end normally). A failure shows 2774.
fn add_word(word: &str, flag: Flag) {
    let text = with_speller(|s| {
        s.user.add(word, flag);
        s.user.to_text()
    });
    let writable = STATE.with(|s| s.borrow().user_writable);
    let written = match (text, user_file()) {
        (Some(t), Some(f)) if writable => f.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&f, t).is_ok(),
        _ => false,
    };
    if !written {
        error_box(ADD_FAILED);
    }
}

/// The active document's index, caret and selection anchor, when it is a print document.
fn print_document() -> Option<(usize, usize, usize)> {
    app::with(|a| {
        let i = a.active?;
        let d = &a.docs[i];
        if d.kind != app::DocKind::Print {
            return None;
        }
        let (f, t) = d.selection();
        let c = d.caret();
        Some((i, c, if c == f { t } else { f }))
    })
}

/// The first misspelled word of document `i` from `from` up to `to`, read in place.
fn search(i: usize, from: usize, to: usize) -> Option<Found> {
    app::with(|a| {
        let doc = &a.docs[i].ed.doc;
        with_speller(|s| s.next_misspelling(&doc.text, &doc.codes, from, to)).flatten()
    })
}

/// Selects document places `from` to `to` (the caret at `to`) and shows them, focus left where it is.
fn select(i: usize, from: usize, to: usize) {
    app::with(|a| {
        a.docs[i].select_doc(from, to);
        a.show_area(i, None);
        a.update_status();
    });
}

/// Edit, Find Misspelling (spec 37 7): the next misspelled word from the caret is selected, the caret at its end;
/// else "End of document reached." with the caret left where it was.
pub fn find_misspelling() {
    let Some((i, caret, _)) = print_document() else { return };
    if !ready() {
        error_box(NOT_READY);
        return;
    }
    match search(i, caret, usize::MAX) {
        Some(f) => {
            select(i, f.start, f.end);
            app::with(|a| a.docs[i].area.set_focus());
        }
        None => {
            select(i, caret, caret);
            note_box(END_OF_DOCUMENT);
        }
    }
}

/// Dialog 1050 shows misspelled word `f`: it is selected in the document, its text in control 9, its suggestions
/// in list 18, and the choice goes back to Ignore once with the replacement controls greyed (spec 37 6.3).
fn show_word(d: &Dlg, i: usize, f: &Found) {
    select(i, f.start, f.end);
    d.set_text(9, &f.text);
    let list = with_speller(|s| s.suggestions(&f.word)).unwrap_or_default();
    let items: Vec<&str> = list.iter().map(String::as_str).collect();
    d.set_items(18, &items, None);
    choose(d, 11);
}

/// Radio `id` (11 to 14) chosen: the replacement controls 15 to 18 are enabled only for Replace (14).
fn choose(d: &Dlg, id: i32) {
    d.set_checked(id, true);
    for c in 15..=18 {
        d.enable(c, id == 14);
    }
}

/// What one spell check keeps while its dialog is open: the document, where the next search starts and where the
/// checked range ends, the word shown, whether OK found nothing more, and the replacements made (each as its place,
/// its old length and its new length).
struct Check {
    i: usize,
    from: usize,
    end: usize,
    word: Option<Found>,
    done: bool,
    replaced: Vec<(usize, usize, usize)>,
}

/// OK in dialog 1050 (spec 37 6.3): the chosen action on the word shown, then the next word from the caret; true
/// when one was found (it is shown and the dialog stays open).
fn ok(d: &Dlg, c: &RefCell<Check>) -> bool {
    let Some(f) = c.borrow().word.clone() else { return false };
    let i = c.borrow().i;
    let mut caret = f.end;
    match d.radio(&[11, 12, 13, 14]).unwrap_or(0) {
        1 => add_word(&f.text, Flag::Session),
        2 => add_word(&f.text, Flag::Accept),
        3 => {
            let with: String = d.text(16).chars().take(REPLACE_MAX).collect();
            let n = with.chars().count();
            app::with(|a| a.edit(i, f.start, f.end, &Shown::plain(&with)));
            let mut c = c.borrow_mut();
            c.replaced.push((f.start, f.end - f.start, n));
            // BrailleCraft difference: the range's end follows the change (spec 37 6.1, the original keeps it).
            c.end = (c.end + n).saturating_sub(f.end - f.start);
            caret = f.start + n;
        }
        _ => {}
    }
    let end = c.borrow().end;
    c.borrow_mut().from = caret;
    let next = search(i, caret, end);
    let found = next.is_some();
    if let Some(f) = &next {
        show_word(d, i, f);
    }
    let mut c = c.borrow_mut();
    c.word = next;
    c.done = !found;
    found
}

/// A place in the document after the replacements: moved by those that ended at or before it.
fn moved(p: usize, replaced: &[(usize, usize, usize)]) -> usize {
    replaced.iter().fold(p, |p, &(at, old, new)| if p >= at + old { p + new - old } else { p })
}

/// Edit, Spell Check (spec 37 6): the selection, or from the caret to the end of the document, is checked word by
/// word in dialog 1050 (Ignore once, Ignore all, Add to dictionary, Replace); the replacements are one undo step;
/// "End of selection reached." or "End of document reached." when the check comes to the end; the caret and
/// selection are put back as they were.
pub fn spell_check() {
    let Some((i, caret, anchor)) = print_document() else { return };
    if !ready() {
        error_box(NOT_READY);
        return;
    }
    let selected = caret != anchor;
    let (from, end, end_message, label) = if selected {
        (caret.min(anchor), caret.max(anchor), END_OF_SELECTION, bc_core::tr!("highlighted text"))
    } else {
        (caret, app::with(|a| a.docs[i].ed.len()), END_OF_DOCUMENT, bc_core::tr!("to end of document"))
    };
    let first = search(i, from, end);
    let check = Rc::new(RefCell::new(Check { i, from, end, word: first.clone(), done: false, replaced: Vec::new() }));
    match first {
        None => note_box(end_message),
        Some(f) => {
            let d = open_dialog(1050, None);
            d.set_text(7, &label);
            for id in 11..=14 {
                let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
                d.on_radio(id, move || choose(&me, id));
            }
            let me = Dlg { id: d.id, dialog: d.dialog, page: d.page };
            d.on_select(18, move || {
                if let Some(t) = me.selected_text(18) {
                    me.set_text(16, &t);
                }
            });
            show_word(&d, i, &f);
            // A double click in the list is OK (spec 37 6.3).
            let busy = Rc::new(Cell::new(false));
            if let Some(l) = d.win(18).and_then(|w| w.as_widget::<ListBox>()) {
                let (me, c, busy) = (Dlg { id: d.id, dialog: d.dialog, page: d.page }, check.clone(), busy.clone());
                l.on_item_double_clicked(move |_| {
                    if !busy.replace(true) {
                        if !ok(&me, &c) {
                            me.dialog.end_modal(wxdragon::id::ID_OK);
                        }
                        busy.set(false);
                    }
                });
            }
            let c = check.clone();
            d.check_on_ok(move |d| {
                if busy.replace(true) {
                    return Some((1, String::new()));
                }
                let more = ok(d, &c);
                busy.set(false);
                more.then(|| (1, String::new()))
            });
            let answer = d.show();
            d.destroy();
            if answer == 1 && check.borrow().done {
                note_box(end_message);
            }
        }
    }
    // The caret and the selection as they were, moved by the replacements before them (BrailleCraft difference: the
    // original puts back the places as they were, spec 37 6.1).
    let replaced = check.borrow().replaced.clone();
    let (a, c) = (moved(anchor, &replaced), moved(caret, &replaced));
    select(i, a, c);
    app::with(|ap| {
        ap.docs[i].area.set_focus();
        ap.refresh_menus();
    });
}

#[cfg(test)]
mod tests {
    use super::moved;

    #[test]
    fn spelling_places_after_a_replacement_move_with_it() {
        // "teh" at 4 became "the" (same length), "recieve" at 10 became "receive", "speling" at 20 became "spelling".
        let r = [(4, 3, 3), (10, 7, 7), (20, 7, 8)];
        assert_eq!(moved(2, &r), 2);
        assert_eq!(moved(21, &r), 21);
        assert_eq!(moved(27, &r), 28);
        assert_eq!(moved(40, &[(5, 4, 0), (30, 2, 5)]), 39);
    }
}
