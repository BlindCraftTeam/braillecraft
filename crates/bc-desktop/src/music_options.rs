//! Global, Music Importer (command 3119, BrailleCraft's own, plan line D20): how a MusicXML score becomes braille music,
//! kept under the section "Music", and the dialog that edits it.

use bc_core::music::layout::{Hands, Options};
use wxdragon::prelude::*;

use crate::settings_store::{get, set};

const SECTION: &str = "Music";

/// The settings, with the page of a new braille document: Score ("parts" or "full"), Keyboard ("bars" or "sections") and
/// PedalMarks ("yes" or "no").
pub fn options() -> Options {
    let (_, cells, lines) = crate::embosser::default_layout();
    let kept = |key: &str| get(SECTION, key).unwrap_or_default();
    Options::kept(cells as usize, lines as usize, &kept("Score"), &kept("Keyboard"), &kept("PedalMarks"))
}

/// Global, Music Importer: the dialog; the settings are kept when it closes with OK.
pub fn dialog() {
    let d = crate::dlg::Dlg::open_xrc(&crate::app::frame(), 3119);
    let radio = |name: &str| d.dialog.find_window_by_name(name).and_then(|w| w.as_widget::<RadioBox>());
    let (score, keyboard) = (radio("MUSIC_SCORE"), radio("MUSIC_KEYBOARD"));
    let pedal = d.dialog.find_window_by_name("MUSIC_PEDAL").and_then(|w| w.as_widget::<CheckBox>());
    let now = options();
    if let Some(r) = &keyboard {
        r.set_selection(i32::from(now.hands == Hands::Sections));
    }
    if let Some(c) = &pedal {
        c.set_value(now.pedal);
    }
    if let Some(r) = &score {
        r.set_selection(i32::from(now.full_score));
        r.set_focus();
    }
    if d.show() == 1 {
        let second = |r: &Option<RadioBox>| r.as_ref().is_some_and(|r| r.get_selection() == 1);
        set(SECTION, "Score", if second(&score) { "full" } else { "parts" });
        set(SECTION, "Keyboard", if second(&keyboard) { "sections" } else { "bars" });
        set(SECTION, "PedalMarks", if pedal.is_some_and(|c| c.is_checked()) { "yes" } else { "no" });
    }
    d.destroy();
}
