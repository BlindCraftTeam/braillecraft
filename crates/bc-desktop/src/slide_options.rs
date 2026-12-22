//! Global, PowerPoint Importer (command 3118, BrailleCraft's own, plan line D8): the PowerPoint import's settings,
//! kept under the section "PowerPoint", and the dialog that edits them.

use wxdragon::prelude::*;

use crate::settings_store::{get, set};

const SECTION: &str = "PowerPoint";

/// Whether a presentation's speaker notes come in after each slide (key SpeakerNotes, "yes" or "no"; no by default).
pub fn speaker_notes() -> bool {
    get(SECTION, "SpeakerNotes").is_some_and(|v| v.trim().eq_ignore_ascii_case("yes"))
}

/// Global, PowerPoint Importer: the dialog; the setting is kept when it closes with OK.
pub fn dialog() {
    let d = crate::dlg::Dlg::open_xrc(&crate::app::frame(), 3118);
    let notes = d.dialog.find_window_by_name("PPTX_SPEAKER_NOTES").and_then(|w| w.as_widget::<CheckBox>());
    if let Some(c) = &notes {
        c.set_value(speaker_notes());
        c.set_focus();
    }
    if d.show() == 1 {
        let on = notes.is_some_and(|c| c.is_checked());
        set(SECTION, "SpeakerNotes", if on { "yes" } else { "no" });
    }
    d.destroy();
}
