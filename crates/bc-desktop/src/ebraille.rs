//! eBraille and EPUB 3 (spec 23): Save As eBraille (.ebrl) for braille documents and EPUB 3 (.epub) for print
//! documents, File, Save eBraille (a developer build's test save), and Document, eBraille Metadata with its three
//! sub-dialogs. Save As shows the quality notice, then Document, eBraille Metadata; Cancel in either stops the save. The dialogs are
//! XRC dialogs (kept with the decoded resource data outside the repository) loaded by resource id 2606 (the menu
//! command) and 26061 to 26063 (the Attributes, Braille Systems and Languages dialogs); their controls are found by
//! their XRC names. The package itself is built by bc_core::ebraille.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use bc_core::paths::write_over;
use bc_core::ebraille::{self, BrailleSystem, Metadata, Property};
use bc_core::ebraille_form;
use wxdragon::datetime::DateTime;
use wxdragon::prelude::*;
use wxdragon::window::Window;

use crate::app::{self, DocKind};
use crate::commands::{message, once_notice};
use crate::dlg::Dlg;

fn named(d: &Dlg, name: &str) -> Option<Window> {
    d.dialog.find_window_by_name(name)
}

fn text(d: &Dlg, name: &str) -> String {
    named(d, name).and_then(|w| w.as_widget::<TextCtrl>()).map(|t| t.get_value()).unwrap_or_default()
}

fn set_text(d: &Dlg, name: &str, value: &str) {
    if let Some(t) = named(d, name).and_then(|w| w.as_widget::<TextCtrl>()) {
        t.set_value(value);
    }
}

/// The lines of a "1 per line" field, trimmed, empty ones left out.
fn lines(value: &str) -> Vec<String> {
    value.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

fn checked(d: &Dlg, name: &str) -> bool {
    named(d, name).and_then(|w| w.as_widget::<CheckBox>()).map(|c| c.get_value()).unwrap_or(false)
}

fn set_checked(d: &Dlg, name: &str, on: bool) {
    if let Some(c) = named(d, name).and_then(|w| w.as_widget::<CheckBox>()) {
        c.set_value(on);
    }
}

fn radio(d: &Dlg, name: &str) -> u8 {
    named(d, name).and_then(|w| w.as_widget::<RadioBox>()).map(|r| r.get_selection().max(0) as u8).unwrap_or(0)
}

fn set_radio(d: &Dlg, name: &str, n: u8) {
    if let Some(r) = named(d, name).and_then(|w| w.as_widget::<RadioBox>()) {
        r.set_selection(i32::from(n));
    }
}

/// The lists and boxes with a drop-down of the eBraille dialogs, each named by the label above it: GTK links a label
/// neither to a list nor to the button of a box one can type in.
fn name_lists(d: &Dlg) {
    for (label, control) in [
        ("lblAvailableProperties", "cbAvailableProperties"),
        ("lblDefinedProperties", "lbDefinedProperties"),
        ("lblOptionalAttributes", "cbAvailableAttributes"),
        ("lblDefinedAttributes", "lbDefinedAttributes"),
        ("lblAvailableBrailleSystemLanguages", "cbAvailableBrailleSystemLanguages"),
        ("lblDefinedBrailleSystems", "lbDefinedBrailleSystems"),
        ("lblAvailableLanguages", "cbAvailableLanguages"),
        ("lblDefinedLanguages", "lbDefinedLanguages"),
    ] {
        if let (Some(text), Some(w)) = (named(d, label).and_then(|l| l.get_label()), named(d, control)) {
            crate::speech::set_name(&w, text.replace('&', "").trim_end_matches(':'));
        }
    }
}

/// The date a picker shows. A date it cannot show (`old`: a year alone, as in many books) is kept while the picker still
/// has today's.
fn date(d: &Dlg, name: &str, old: &str) -> String {
    let shown = named(d, name)
        .and_then(|w| w.as_widget::<DatePickerCtrl>())
        .map(|p| {
            let v = p.get_value();
            format!("{:04}-{:02}-{:02}", v.year(), v.month(), v.day())
        })
        .unwrap_or_default();
    if !old.is_empty() && whole_date(old).is_none() && shown == ebraille::today() {
        return old.to_string();
    }
    shown
}

fn set_date(d: &Dlg, name: &str, value: &str) {
    let Some(p) = named(d, name).and_then(|w| w.as_widget::<DatePickerCtrl>()) else { return };
    // Its label is the control "lbl…" beside the picker "dp…".
    if let Some(label) = named(d, &name.replacen("dp", "lbl", 1)).and_then(|l| l.get_label()) {
        crate::speech::set_picker_name(&p, label.replace('&', "").trim_end_matches(':'));
    }
    if let Some((y, m, day)) = whole_date(value).or_else(|| whole_date(&ebraille::today())) {
        p.set_value(&DateTime::new(y, m, day, 0, 0, 0));
    }
}

/// The year, month and day of a date that has all three.
fn whole_date(value: &str) -> Option<(i32, u16, i16)> {
    let mut parts = value.split('-');
    let date = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
    parts.next().is_none().then_some(date)
}

/// A list filled with `items`, `selected` chosen.
fn set_list(d: &Dlg, name: &str, items: impl Iterator<Item = String>, selected: Option<usize>) {
    if let Some(l) = named(d, name).and_then(|w| w.as_widget::<ListBox>()) {
        l.clear();
        for i in items {
            l.append(&i);
        }
        if let Some(i) = selected {
            l.set_selection(i as u32, true);
        }
    }
}

fn list_selection(d: &Dlg, name: &str) -> Option<usize> {
    named(d, name).and_then(|w| w.as_widget::<ListBox>()).and_then(|l| l.get_selection()).map(|i| i as usize)
}

fn on_list(d: &Dlg, name: &str, handler: impl FnMut() + 'static) {
    if let Some(l) = named(d, name).and_then(|w| w.as_widget::<ListBox>()) {
        let mut handler = handler;
        l.on_selection_changed(move |_| handler());
    }
}

fn enable(d: &Dlg, name: &str, on: bool) {
    if let Some(w) = named(d, name) {
        w.enable(on);
    }
}

fn focus(d: &Dlg, name: &str) {
    if let Some(w) = named(d, name) {
        w.set_focus();
    }
}

/// The line of a "1 per line" field the cursor is on, trimmed.
fn cursor_line(d: &Dlg, name: &str) -> String {
    let Some(t) = named(d, name).and_then(|w| w.as_widget::<TextCtrl>()) else { return String::new() };
    let line = t.position_to_xy(t.get_insertion_point()).map_or(0, |(_, y)| y);
    t.get_line_text(line).trim().to_string()
}

fn combo(d: &Dlg, name: &str) -> String {
    named(d, name).and_then(|w| w.as_widget::<ComboBox>()).map(|c| c.get_value()).unwrap_or_default()
}

fn set_combo(d: &Dlg, name: &str, value: &str) {
    if let Some(c) = named(d, name).and_then(|w| w.as_widget::<ComboBox>()) {
        c.set_value(value);
    }
}

fn fill_combo(d: &Dlg, name: &str, items: &[&str]) {
    if let Some(c) = named(d, name).and_then(|w| w.as_widget::<ComboBox>()) {
        for i in items {
            c.append(i);
        }
    }
}

fn on_button(d: &Dlg, name: &str, handler: impl FnMut() + 'static) {
    if let Some(b) = named(d, name).and_then(|w| w.as_widget::<Button>()) {
        let mut handler = handler;
        b.on_click(move |_| handler());
    }
}

/// The eBraille language and braille system of the document's translation table entry (None for the table
/// list's "language" and "system").
pub fn table_defaults(tables: &[String; 4]) -> (Option<String>, Option<String>) {
    crate::translation::with_list(|l| match l.entry_for(tables) {
        Some((i, _)) => (l.entries[i].ebraille_language().map(str::to_string), l.entries[i].ebraille_system().map(str::to_string)),
        None => (None, None),
    })
}

/// The package bytes of document `key`: its running text, its styles' kinds, its braille encoding's cells, its
/// metadata and its translation table's language and system through bc_core::ebraille; `path` is the file it is
/// saved as (its name is the package's title when the metadata has none and the document has no heading).
fn package(key: u64, path: &Path) -> Option<Vec<u8>> {
    let tables = app::with(|a| a.index_of(key).map(|i| a.docs[i].tables.clone()))?;
    let (language, system) = table_defaults(&tables);
    app::with(|a| {
        let i = a.index_of(key)?;
        let d = &a.docs[i];
        let running = d.shown().to_running();
        let styles: Vec<(String, String)> = d.styles.iter().map(|s| (s.name.clone(), s.begin.clone())).collect();
        // A style the document does not define is known by its name alone.
        let kinds = |name: &str| ebraille::kind_of(name, styles.iter().find(|(n, _)| n == name).map_or("", |(_, begin)| begin.as_str()));
        let enc = a.encoding();
        let cell = |c: char| enc.text_to_cells(&c.to_string()).chars().next().map_or(0, |u| (u as u32).saturating_sub(0x2800) as u8);
        Some(ebraille::package(&ebraille::Input {
            running: &running,
            braille: d.kind == DocKind::Braille,
            kinds: &kinds,
            cell: &cell,
            meta: &d.ebraille,
            default_language: language.as_deref(),
            default_system: system.as_deref(),
            name: &path.to_string_lossy(),
        }))
    })
}

/// Save As eBraille or EPUB 3 to `path`: the quality notice first (every save until its box is checked; Cancel
/// stops the save), then Document, eBraille Metadata (Cancel stops the save; OK keeps the metadata with the
/// document), then the package written. The document keeps its own file and name.
pub fn save_as(key: u64, path: &Path) -> bool {
    if !once_notice(ebraille::QUALITY_WARNING_KEY, ebraille::QUALITY_WARNING) {
        return false;
    }
    if !edit_metadata(key) {
        return false;
    }
    write_package(key, path)
}

/// The package of document `key` written to `path` with the metadata it has, asking nothing (the /ebrl command
/// line option, and Save As after its dialogs).
pub(crate) fn write_package(key: u64, path: &Path) -> bool {
    let Some(bytes) = package(key, path) else { return false };
    if let Err(e) = write_over(path, bytes) {
        message(&e);
        return false;
    }
    true
}

/// File, Save eBraille (1107): a test save for a developer build only; in a release build the item does nothing.
/// The package goes to test.ebrl (a braille document) or test.epub (a print one) in the folder the setting
/// EBrailleTestOutputPath or EPUBTestOutputPath names, with no quality notice and no dialog. Not known: the name made with the free number tried from 9999 down when the file
/// is there already (the file is written over), the section the two settings are kept in (the top section is
/// read), and what the second, folder-and-ASCII pass writes (not made).
pub fn save_ebraille() {
    if !cfg!(debug_assertions) {
        return;
    }
    let Some((key, braille)) = app::with(|a| a.doc().map(|d| (d.key, d.kind == DocKind::Braille))) else { return };
    let (setting, file) = if braille { ("EBrailleTestOutputPath", "test.ebrl") } else { ("EPUBTestOutputPath", "test.epub") };
    let Some(folder) = crate::settings_store::get("", setting).filter(|f| !f.trim().is_empty()) else { return };
    write_package(key, &std::path::Path::new(folder.trim()).join(file));
}

/// The buttons of the Additional page that need a row chosen.
const PROPERTY_BUTTONS: [&str; 3] = ["btnUpdateProperty", "btnRemoveProperty", "btnShowPropertyAttributes"];

type Attributes = Vec<(String, String)>;
/// The lines of a list, each with its attributes.
type Rows = Vec<(String, Attributes)>;

/// The Attributes dialog (26061) for `what`, a line or the name of a field: a name chosen from those `field` takes, a
/// value, and the chosen attributes as "name=value" rows. Add takes a name already there as its new value; a row chosen
/// fills the name and the value. Returns the attributes on OK.
fn attributes_dialog(what: &str, field: &str, current: &[(String, String)]) -> Option<Attributes> {
    let d = Rc::new(Dlg::open_xrc(&crate::dlg::over(), 26061));
    name_lists(&d);
    d.dialog.set_label(&bc_core::tr!("Attributes for {}", what));
    fill_combo(&d, "cbAvailableAttributes", ebraille_form::attribute_names(field));
    let rows = Rc::new(RefCell::new(current.to_vec()));
    let (dd, rr) = (d.clone(), rows.clone());
    let show = move |selected: Option<usize>| {
        set_list(&dd, "lbDefinedAttributes", rr.borrow().iter().map(|(n, v)| format!("{n}={v}")), selected);
        for button in ["btnUpdateAttribute", "btnRemoveAttribute"] {
            enable(&dd, button, selected.is_some());
        }
    };
    show(None);
    let (dd, rr) = (d.clone(), rows.clone());
    on_list(&d, "lbDefinedAttributes", move || {
        let row = list_selection(&dd, "lbDefinedAttributes").and_then(|i| rr.borrow().get(i).cloned());
        for button in ["btnUpdateAttribute", "btnRemoveAttribute"] {
            enable(&dd, button, row.is_some());
        }
        if let Some((name, value)) = row {
            set_combo(&dd, "cbAvailableAttributes", &name);
            set_text(&dd, "tcAttributeValue", &value);
        }
    });
    let dd = d.clone();
    let typed = move || Some((combo(&dd, "cbAvailableAttributes").trim().to_string(), text(&dd, "tcAttributeValue"))).filter(|(name, _)| !name.is_empty());
    let (rr, shown, new) = (rows.clone(), show.clone(), typed.clone());
    on_button(&d, "btnAddAttribute", move || {
        let Some(new) = new() else { return };
        let mut rows = rr.borrow_mut();
        let at = rows.iter().position(|(n, _)| *n == new.0).unwrap_or(rows.len());
        if at < rows.len() {
            rows[at] = new;
        } else {
            rows.push(new);
        }
        drop(rows);
        shown(Some(at));
    });
    let (dd, rr, shown) = (d.clone(), rows.clone(), show.clone());
    on_button(&d, "btnUpdateAttribute", move || {
        let (Some(i), Some(new)) = (list_selection(&dd, "lbDefinedAttributes"), typed()) else { return };
        if let Some(row) = rr.borrow_mut().get_mut(i) {
            *row = new;
        }
        shown(Some(i));
    });
    let (dd, rr) = (d.clone(), rows.clone());
    on_button(&d, "btnRemoveAttribute", move || {
        if let Some(i) = list_selection(&dd, "lbDefinedAttributes") {
            rr.borrow_mut().remove(i);
            show(None);
        }
    });
    let ok = d.show() == 1;
    d.dialog.destroy();
    let rows = rows.borrow().clone();
    ok.then_some(rows)
}

/// The controls of the Languages dialog (26063) or the Braille Systems dialog (26062).
struct ListDialog {
    id: i32,
    field: &'static str,
    combo: &'static str,
    list: &'static str,
    options: &'static str,
    /// OK's message for an empty list.
    none: &'static str,
}

/// The Languages or Braille Systems dialog: the chosen lines in order, each with its attributes, with Add, Remove, Up,
/// Down and Options; `picked` runs when a name is chosen, `value` is the line Add makes of the controls. A line already there is not added, and OK wants one.
fn list_dialog(c: ListDialog, names: &[&str], current: Rows, picked: impl Fn(&Dlg) + 'static, value: impl Fn(&Dlg) -> String + 'static) -> Option<Rows> {
    let ListDialog { id, field, combo: box_name, list, options, none } = c;
    let d = Rc::new(Dlg::open_xrc(&crate::dlg::over(), id));
    name_lists(&d);
    fill_combo(&d, box_name, names);
    if let Some(c) = named(&d, box_name).and_then(|w| w.as_widget::<ComboBox>()) {
        let dd = d.clone();
        c.on_selection_changed(move |_| picked(&dd));
    }
    let rows = Rc::new(RefCell::new(current));
    let (dd, rr) = (d.clone(), rows.clone());
    // What the buttons can do with the row chosen.
    let grey = move || {
        let (row, count) = (list_selection(&dd, list), rr.borrow().len());
        enable(&dd, "btnRemove", row.is_some());
        enable(&dd, options, row.is_some());
        enable(&dd, "btnUp", row.is_some_and(|i| i > 0));
        enable(&dd, "btnDown", row.is_some_and(|i| i + 1 < count));
    };
    let (dd, rr, greyed) = (d.clone(), rows.clone(), grey.clone());
    let show = move |selected: Option<usize>| {
        set_list(&dd, list, rr.borrow().iter().map(|(line, _)| line.clone()), selected);
        greyed();
    };
    show(None);
    on_list(&d, list, grey);
    let (dd, rr, shown) = (d.clone(), rows.clone(), show.clone());
    on_button(&d, "btnAdd", move || {
        let line = value(&dd);
        if line.is_empty() {
            message(bc_core::mark!("You must pick a Language to add."));
        } else if rr.borrow().iter().any(|(l, _)| *l == line) {
            message(&bc_core::tr!("You have already added: '{}'", line));
        } else {
            rr.borrow_mut().push((line, Vec::new()));
            let last = rr.borrow().len() - 1;
            return shown(Some(last));
        }
        focus(&dd, box_name);
    });
    let (dd, rr, shown) = (d.clone(), rows.clone(), show.clone());
    on_button(&d, "btnRemove", move || {
        if let Some(i) = list_selection(&dd, list) {
            rr.borrow_mut().remove(i);
            shown(None);
            focus(&dd, list);
        }
    });
    for (button, down) in [("btnUp", false), ("btnDown", true)] {
        let (dd, rr, shown) = (d.clone(), rows.clone(), show.clone());
        on_button(&d, button, move || {
            let Some(i) = list_selection(&dd, list) else { return };
            let to = if down { i + 1 } else { i.wrapping_sub(1) };
            if to < rr.borrow().len() {
                rr.borrow_mut().swap(i, to);
                shown(Some(to));
            }
        });
    }
    let (dd, rr) = (d.clone(), rows.clone());
    on_button(&d, options, move || {
        let Some((i, (line, now))) = list_selection(&dd, list).and_then(|i| Some((i, rr.borrow().get(i)?.clone()))) else { return };
        if let Some(new) = attributes_dialog(&line, field, &now) {
            rr.borrow_mut()[i].1 = new;
        }
    });
    let rr = rows.clone();
    d.check_on_ok(move |d| {
        rr.borrow().is_empty().then(|| {
            focus(d, box_name);
            (0, none.to_string())
        })
    });
    let ok = d.show() == 1;
    d.dialog.destroy();
    let rows = rows.borrow().clone();
    ok.then_some(rows)
}

/// The Languages dialog (26063).
fn languages_dialog(current: Rows) -> Option<Rows> {
    let names: Vec<&str> = ebraille_form::languages().into_iter().map(|(name, _)| name).collect();
    let c = ListDialog {
        id: 26063,
        field: "language",
        combo: "cbAvailableLanguages",
        list: "lbDefinedLanguages",
        options: "btnShowLanguageAttributes",
        none: bc_core::mark!("You must define at least one Language."),
    };
    list_dialog(c, &names, current, |_| (), |d| ebraille_form::language_value(&combo(d, "cbAvailableLanguages")))
}

/// The Braille Systems dialog (26062): a name chosen puts its own grade and specialization in the two groups, which
/// may then be changed.
fn braille_systems_dialog(current: Rows) -> Option<Rows> {
    let names: Vec<&str> = ebraille_form::systems().into_iter().map(|(name, _)| name).collect();
    let c = ListDialog {
        id: 26062,
        field: "system",
        combo: "cbAvailableBrailleSystemLanguages",
        list: "lbDefinedBrailleSystems",
        options: "btnShowBrailleSystemAttributes",
        none: bc_core::mark!("You must define at least one Braille system."),
    };
    let picked = |d: &Dlg| {
        // The two groups show the grade and specialization of the system the name stands for.
        let name = combo(d, "cbAvailableBrailleSystemLanguages");
        let Some((_, value)) = ebraille_form::systems().into_iter().find(|(n, _)| *n == name) else { return };
        let value = BrailleSystem::from_value(value);
        let place = |list: &[&str], item: &str| list.iter().position(|x| *x == item).map(|i| i as u8);
        if let Some(i) = place(&ebraille::GRADES, &value.grade) {
            set_radio(d, "rbBrailleSystemGrades", i);
        }
        if let Some(i) = place(&ebraille::SPECIALIZATIONS, &value.specialization) {
            set_radio(d, "rbBrailleSystemSpecializations", i);
        }
    };
    list_dialog(c, &names, current, picked, |d| {
        let name = combo(d, "cbAvailableBrailleSystemLanguages");
        if name.trim().is_empty() {
            return String::new();
        }
        let grade = ebraille::GRADES[usize::from(radio(d, "rbBrailleSystemGrades")).min(3)];
        let specialization = ebraille::SPECIALIZATIONS[usize::from(radio(d, "rbBrailleSystemSpecializations")).min(4)];
        ebraille_form::system_value(&name, grade, specialization).value()
    })
}

/// The metadata as the dialog's controls hold it; the languages, the braille systems, the further properties and the
/// attributes are `state`'s.
fn read_back(d: &Dlg, state: &Metadata) -> Metadata {
    let mut m = state.clone();
    m.titles = lines(&text(d, "tcTitle"));
    m.creators = lines(&text(d, "tcCreator"));
    m.producers = lines(&text(d, "tcProducer"));
    m.date = date(d, "dpDate", &state.date);
    m.id_type = radio(d, "rbIdentifierTypes");
    m.identifier = text(d, "tcIdentifier");
    m.date_copyrighted = date(d, "dpDateCopyrighted", &state.date_copyrighted);
    m.tactile_graphics = checked(d, "chkTactileGraphics");
    m.complete_transcription = checked(d, "chkCompleteTranscription");
    m.publishers = lines(&text(d, "tcPublisher"));
    m.education_levels = lines(&text(d, "tcEducationLevels"));
    m.description = text(d, "tcDescription");
    m.rights = lines(&text(d, "tcRights"));
    m.source_type = radio(d, "rbSourceTypes");
    m.source = text(d, "tcSource");
    m.subjects = lines(&text(d, "tcSubject"));
    m.carry_attributes(state);
    m
}

/// The identifier the preview shows: as the package writes it, with the template's placeholder where the save
/// makes a new UUID.
fn identifier_of(m: &Metadata) -> String {
    ebraille::identifier_text(m)
}

fn refresh_preview(d: &Dlg, state: &Metadata) {
    let m = read_back(d, state);
    let mut shown = m.clone();
    shown.edited_xml = None;
    set_text(d, "tcXMLPreview", &ebraille::metadata_xml(&shown, &identifier_of(&shown)));
}

/// Document, eBraille Metadata (2606).
pub fn metadata_dialog() {
    if let Some(key) = app::with(|a| a.doc().map(|d| d.key)) {
        edit_metadata(key);
    }
}

/// The eBraille Metadata dialog for document `key`: filled from the document's metadata, with its translation
/// table's eBraille language and braille system where the metadata names none; the sub-dialogs from its buttons;
/// on OK the metadata is read back (the preview as edited when Allow editing is on and it was changed) and kept,
/// the document marked modified, only when it changed. Answers whether OK was chosen.
fn edit_metadata(key: u64) -> bool {
    let Some((stored, tables)) = app::with(|a| a.index_of(key).map(|i| (a.docs[i].ebraille.clone(), a.docs[i].tables.clone()))) else { return false };
    let (language, system) = table_defaults(&tables);
    let meta = stored.with_defaults(language.as_deref(), system.as_deref());
    let d = Rc::new(Dlg::open_xrc(&crate::dlg::over(), 2606));
    name_lists(&d);
    on_button(&d, "wxID_HELP", || crate::help::dialog(2606));
    let state = Rc::new(RefCell::new(meta.clone()));
    set_text(&d, "tcTitle", &meta.titles.join("\n"));
    set_text(&d, "tcCreator", &meta.creators.join("\n"));
    set_text(&d, "tcProducer", &meta.producers.join("\n"));
    let today = ebraille::today();
    set_date(&d, "dpDate", if meta.date.is_empty() { &today } else { &meta.date });
    set_radio(&d, "rbIdentifierTypes", meta.id_type);
    set_text(&d, "tcIdentifier", &meta.identifier);
    set_date(&d, "dpDateCopyrighted", if meta.date_copyrighted.is_empty() { &today } else { &meta.date_copyrighted });
    set_checked(&d, "chkTactileGraphics", meta.tactile_graphics);
    set_checked(&d, "chkCompleteTranscription", meta.complete_transcription);
    set_text(&d, "tcPublisher", &meta.publishers.join("\n"));
    set_text(&d, "tcEducationLevels", &meta.education_levels.join("\n"));
    set_text(&d, "tcDescription", &meta.description);
    set_text(&d, "tcRights", &meta.rights.join("\n"));
    set_radio(&d, "rbSourceTypes", meta.source_type);
    set_text(&d, "tcSource", &meta.source);
    set_text(&d, "tcSubject", &meta.subjects.join("\n"));
    fill_combo(&d, "cbAvailableProperties", &ebraille_form::PROPERTY_NAMES);
    set_checked(&d, "chkAllowEditing", meta.edited_xml.is_some());
    if let Some(t) = named(&d, "tcXMLPreview").and_then(|w| w.as_widget::<TextCtrl>()) {
        t.set_editable(meta.edited_xml.is_some());
    }
    match &meta.edited_xml {
        Some(xml) => set_text(&d, "tcXMLPreview", xml),
        None => refresh_preview(&d, &meta),
    }

    // The Options... buttons of the fields: the attributes of the line the cursor is on, or of a field with one value
    // (named by its label). A button is greyed while its field is empty.
    for (button, control, field, one) in [
        ("btnShowTitleAttributes", "tcTitle", "title", None),
        ("btnShowCreatorAttributes", "tcCreator", "creator", None),
        ("btnShowDateAttributes", "dpDate", "date", Some(bc_core::mark!("Date"))),
        ("btnShowIdentifierAttributes", "tcIdentifier", "identifier", Some(bc_core::mark!("Identifier"))),
        ("btnShowPublisherAttributes", "tcPublisher", "publisher", None),
        ("btnShowDescriptionAttributes", "tcDescription", "description", Some(bc_core::mark!("Description"))),
        ("btnShowRightsAttributes", "tcRights", "rights", None),
        ("btnShowSourceAttributes", "tcSource", "source", Some(bc_core::mark!("Source"))),
        ("btnShowSubjectAttributes", "tcSubject", "subject", None),
    ] {
        if let Some(t) = named(&d, control).and_then(|w| w.as_widget::<TextCtrl>()) {
            enable(&d, button, !t.get_value().trim().is_empty());
            let dd = d.clone();
            t.on_text_changed(move |_| enable(&dd, button, !text(&dd, control).trim().is_empty()));
        }
        let (dd, st) = (d.clone(), state.clone());
        on_button(&d, button, move || {
            let line = if one.is_some() { String::new() } else { cursor_line(&dd, control) };
            if one.is_none() && line.is_empty() {
                message(bc_core::mark!("The cursor must be located on a line with text."));
                return focus(&dd, control);
            }
            let now = read_back(&dd, &st.borrow());
            *st.borrow_mut() = now;
            let current = st.borrow().attributes(field, &line).to_vec();
            let what = one.map_or(line.clone(), bc_core::ui_text::tr);
            if let Some(new) = attributes_dialog(&what, field, &current) {
                st.borrow_mut().set_attributes(field, &line, new);
            }
        });
    }
    let st = state.clone();
    on_button(&d, "btnShowLanguages", move || {
        let current = st.borrow().languages.iter().map(|l| (l.clone(), st.borrow().attributes("language", l).to_vec())).collect();
        if let Some(rows) = languages_dialog(current) {
            let mut s = st.borrow_mut();
            s.line_attributes.retain(|(f, _, _)| f != "language");
            s.languages = rows.iter().map(|(l, _)| l.clone()).collect();
            rows.into_iter().for_each(|(l, a)| s.set_attributes("language", &l, a));
        }
    });
    let st = state.clone();
    on_button(&d, "btnShowBrailleSystems", move || {
        let current = st.borrow().braille_systems.iter().map(BrailleSystem::value).map(|v| (v.clone(), st.borrow().attributes("system", &v).to_vec())).collect();
        if let Some(rows) = braille_systems_dialog(current) {
            let mut s = st.borrow_mut();
            s.line_attributes.retain(|(f, _, _)| f != "system");
            s.braille_systems = rows.iter().map(|(v, _)| BrailleSystem::from_value(v)).collect();
            rows.into_iter().for_each(|(v, a)| s.set_attributes("system", &v, a));
        }
    });
    // The label beside the identifier and the source is the type chosen.
    for (types, label, control) in [("rbIdentifierTypes", "lblIdentifier", "tcIdentifier"), ("rbSourceTypes", "lblSource", "tcSource")] {
        let dd = d.clone();
        let show = move || {
            let kind = ["ISBN", "DOI", "UUID"][usize::from(radio(&dd, types)).min(2)];
            if let Some(l) = named(&dd, label) {
                l.set_label(&format!("{kind}:"));
            }
            if let Some(w) = named(&dd, control) {
                crate::speech::set_name(&w, kind);
            }
        };
        show();
        if let Some(r) = named(&d, types).and_then(|w| w.as_widget::<RadioBox>()) {
            r.on_selected(move |_| show());
        }
    }
    // The Additional page: the properties as "name=value" rows, kept in the state; a row chosen fills the name and value.
    let (dd, st) = (d.clone(), state.clone());
    let show_properties = move |selected: Option<usize>| {
        set_list(&dd, "lbDefinedProperties", st.borrow().properties.iter().map(|p| format!("{}={}", p.name, p.value)), selected);
        for button in PROPERTY_BUTTONS {
            enable(&dd, button, selected.is_some());
        }
    };
    show_properties(None);
    let (dd, st) = (d.clone(), state.clone());
    on_list(&d, "lbDefinedProperties", move || {
        let row = list_selection(&dd, "lbDefinedProperties").and_then(|i| st.borrow().properties.get(i).cloned());
        for button in PROPERTY_BUTTONS {
            enable(&dd, button, row.is_some());
        }
        if let Some(p) = row {
            set_combo(&dd, "cbAvailableProperties", &p.name);
            set_text(&dd, "tcPropertyValue", &p.value);
        }
    });
    let (dd, st, show) = (d.clone(), state.clone(), show_properties.clone());
    on_button(&d, "btnAddProperty", move || {
        let name = combo(&dd, "cbAvailableProperties").trim().to_string();
        if name.is_empty() {
            return;
        }
        st.borrow_mut().properties.push(Property { name, value: text(&dd, "tcPropertyValue"), attributes: Vec::new() });
        let last = st.borrow().properties.len() - 1;
        show(Some(last));
    });
    let (dd, st, show) = (d.clone(), state.clone(), show_properties.clone());
    on_button(&d, "btnUpdateProperty", move || {
        let name = combo(&dd, "cbAvailableProperties").trim().to_string();
        let Some(i) = list_selection(&dd, "lbDefinedProperties").filter(|_| !name.is_empty()) else { return };
        if let Some(p) = st.borrow_mut().properties.get_mut(i) {
            (p.name, p.value) = (name, text(&dd, "tcPropertyValue"));
        }
        show(Some(i));
    });
    let (dd, st) = (d.clone(), state.clone());
    on_button(&d, "btnRemoveProperty", move || {
        if let Some(i) = list_selection(&dd, "lbDefinedProperties") {
            st.borrow_mut().properties.remove(i);
            show_properties(None);
        }
    });
    let (dd, st) = (d.clone(), state.clone());
    on_button(&d, "btnShowPropertyAttributes", move || {
        let Some((i, p)) = list_selection(&dd, "lbDefinedProperties").and_then(|i| Some((i, st.borrow().properties.get(i)?.clone()))) else { return };
        if let Some(new) = attributes_dialog(&p.name, "property", &p.attributes) {
            st.borrow_mut().properties[i].attributes = new;
        }
    });
    // The XML Preview page is made afresh from the fields each time it is shown while Allow editing is off.
    let notebook = named(&d, "m_Notebook").and_then(|w| w.as_widget::<Notebook>());
    if let Some(n) = &notebook {
        let (dd, st) = (d.clone(), state.clone());
        n.on_page_changed(move |e| {
            if e.get_selection() == Some(3) && !checked(&dd, "chkAllowEditing") {
                refresh_preview(&dd, &st.borrow());
            }
        });
    }
    // Allow editing: the preview becomes editable; off again, it is made afresh from the fields.
    if let Some(c) = named(&d, "chkAllowEditing").and_then(|w| w.as_widget::<CheckBox>()) {
        let (dd, st) = (d.clone(), state.clone());
        c.on_toggled(move |_| {
            let on = checked(&dd, "chkAllowEditing");
            if let Some(t) = named(&dd, "tcXMLPreview").and_then(|w| w.as_widget::<TextCtrl>()) {
                t.set_editable(on);
            }
            if !on {
                refresh_preview(&dd, &st.borrow());
            }
        });
    }
    let st = state.clone();
    d.check_on_ok(move |d| {
        let (field, text) = ebraille_form::problem(&read_back(d, &st.borrow()))?;
        if let Some(n) = named(d, "m_Notebook").and_then(|w| w.as_widget::<Notebook>()) {
            n.set_selection(0);
        }
        let control = match field {
            "titles" => "tcTitle",
            "creators" => "tcCreator",
            "producers" => "tcProducer",
            "languages" => "btnShowLanguages",
            "braille_systems" => "btnShowBrailleSystems",
            "date" => "dpDate",
            "identifier" => "tcIdentifier",
            _ => "dpDateCopyrighted",
        };
        focus(d, control);
        Some((0, text.to_string()))
    });
    let ok = d.show() == 1;
    if ok {
        let mut new = read_back(&d, &state.borrow());
        new.edited_xml = if checked(&d, "chkAllowEditing") {
            let shown = text(&d, "tcXMLPreview");
            let mut plain = new.clone();
            plain.edited_xml = None;
            (shown != ebraille::metadata_xml(&plain, &identifier_of(&plain))).then_some(shown)
        } else {
            None
        };
        app::with(|a| {
            if let Some(i) = a.index_of(key) {
                if a.docs[i].ebraille != new {
                    a.docs[i].ebraille = new;
                    a.docs[i].dirty = true;
                }
            }
        });
    }
    d.dialog.destroy();
    ok
}
