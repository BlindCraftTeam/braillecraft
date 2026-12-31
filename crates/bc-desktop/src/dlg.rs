//! The dialogs, as native dialogs. ui-native/dialogs.xrc (tools/dialogs/dialogs_to_xrc.py) holds every dialog with
//! its controls at their positions in dialog units; this module opens one, sizes it to its client size, and reads
//! and sets its controls by control id. Values of settings dialogs are kept between openings.

use std::cell::RefCell;
use std::collections::HashMap;

use bc_core::ui_text::tr;
use wxdragon::prelude::*;
use wxdragon::window::Window;
use wxdragon::xrc::XmlResource;

use crate::dialog_table::DIALOGS;

/// The kind of a dialog control, as the generator records it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ctl {
    Button,
    Box,
    Check,
    Radio,
    Static,
    Text,
    List,
    Combo,
}

/// The lists and fields whose label does not stand right before them in the tab order: dialog, field, and the button
/// or label beside it that names it.
const LABELLED_BESIDE: &[(i32, i32, i32)] = &[
    // Word import: the text beside each typeform's choice.
    (1036, 21, 19), (1036, 24, 22), (1036, 27, 25), (1036, 30, 28), (1036, 33, 31), (1036, 36, 34),
    // Emboss and Print: the page ranges.
    (1038, 14, 12), (1038, 15, 13), (1039, 14, 12), (1039, 15, 13), (1040, 15, 12), (1040, 16, 14),
    // Embosser Setup: the printer, the port and the file; TranSend SE's printer.
    (10001, 16, 13), (10001, 17, 14), (10001, 18, 15), (10003, 6, 4),
];

/// A remembered control value.
#[derive(Clone, Debug)]
pub enum Value {
    Text(String),
    Flag(bool),
    Choice(Option<u32>),
}

thread_local! {
    /// The items of list boxes shown in the interface language: the English one by the box and the text shown.
    static OWN_ITEMS: RefCell<HashMap<(usize, String), String>> = RefCell::default();
    /// The texts of each filled list in the order they were given, by the box: a box that sorts shows another order.
    static GIVEN_ITEMS: RefCell<HashMap<usize, Vec<String>>> = RefCell::default();
}

/// Where the item at `index` of the items a box was filled with stands in the box, which may have sorted them.
fn place_in_box(box_: usize, index: u32, count: u32, text: impl Fn(u32) -> Option<String>) -> u32 {
    let given = GIVEN_ITEMS.with_borrow(|given| given.get(&box_)?.get(index as usize).cloned());
    match given {
        Some(t) if text(index).as_ref() != Some(&t) => (0..count).find(|n| text(*n).as_ref() == Some(&t)).unwrap_or(index),
        _ => index,
    }
}

/// The program's own first items of lists that otherwise hold names (setups, embosser models, styles).
const LEAD_ITEMS: &[&str] = &[crate::commands::NO_EMBOSSER, crate::commands::NO_STYLE, crate::embosser::NO_MODEL];

const XRC: &str = include_str!("../../../ui-native/dialogs.xrc");
/// BrailleCraft's own dialogs (sizer layouts, controls found by name): Global, MCP Server.
const OWN_XRC: &str = include_str!("../../../ui-native/braillecraft.xrc");

/// Room a push button needs beside its text: the padding and border each side.
const BUTTON_PADDING: i32 = 24;
/// The room a GTK text field takes around its text (its frame and inner padding, both sides).
const FIELD_PADDING: i32 = 20;

/// Controls hidden as their dialog starts, whatever else is set:
/// View Preferences 13 "When document opened" (12 is shown in its place, spec 24, 2d.1); TranSend SE
/// 19 and 22 (shown in place of 18 and 21 only when TranSend is not licensed, spec 25, 13; BrailleCraft has no
/// licensing, so it is the licensed state).
const HIDDEN_AT_START: &[(i32, i32)] = &[(1034, 13), (10003, 19), (10003, 22)];

/// The room a macOS text field keeps inside its width beside the text it wraps (the text cell's padding, both
/// sides; this program's allowance, a little more than Cocoa's own so a line never wraps where the count did not).
const MAC_TEXT_INSET: i32 = 6;
/// The room a macOS label needs beside text it shows on one line: none (the CI pictures show labels sized to their
/// own best width drawn whole on one line, Table Properties among them).
const MAC_ONE_LINE_PADDING: i32 = 0;

/// The number of lines `text` takes when its words are wrapped to `width` in `w`'s font (its own line breaks kept).
fn wrapped_lines(w: &dyn WxWidget, text: &str, width: i32) -> i32 {
    let mut lines = 0;
    for paragraph in text.split('\n') {
        lines += 1;
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && w.get_text_extent(&candidate).width > width {
                lines += 1;
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
    }
    lines
}

/// The lines a label of `width` shows its `text` in: its own line breaks, and on macOS the lines the label wraps
/// the text into by itself (see fit_labels).
fn label_lines(w: &dyn WxWidget, text: &str, width: i32) -> i32 {
    if cfg!(target_os = "macos") {
        // A label as wide as its text holds it on one line (see MAC_ONE_LINE_PADDING).
        if !text.contains('\n') && w.get_text_extent(text).width + MAC_ONE_LINE_PADDING <= width {
            return 1;
        }
        wrapped_lines(w, text, width - MAC_TEXT_INSET)
    } else {
        text.split('\n').count() as i32
    }
}

/// Loads the dialog resources, at start and when the interface language changes.
pub fn load_resources() -> Result<(), String> {
    // The static text class the About box's texts use (reached by Tab while a screen reader runs); the call also keeps
    // the class in the program, as only the resource names it.
    if !unsafe { wxdragon_sys::wxd_ReaderStaticText_Registered() } {
        return Err("the WxdReaderStaticText class is not registered".into());
    }
    unsafe { wxdragon_sys::wxd_XmlResource_Renew() };
    let res = XmlResource::get();
    res.init_all_handlers();
    // In the interface language; loaded again when that changes.
    res.load_from_string(&bc_core::ui_text::tr_xrc(XRC))?;
    res.load_from_string(&bc_core::ui_text::tr_xrc(OWN_XRC))
}

/// The mnemonic letter of a label: the character after a single &.
fn mnemonic(label: &str) -> Option<char> {
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            match chars.next() {
                Some('&') => continue,
                Some(m) if m.is_alphanumeric() => return Some(m),
                _ => return None,
            }
        }
    }
    None
}

fn spec(id: i32) -> Option<&'static (i32, i32, i32, &'static [(i32, Ctl)])> {
    DIALOGS.iter().find(|d| d.0 == id)
}

pub struct Dlg {
    pub id: i32,
    pub dialog: Dialog,
    /// A page of a property sheet: its controls are in this panel, the sheet is `dialog`.
    pub page: Option<Panel>,
}

/// Dialog units to pixels as Windows converts them: horizontal units are a quarter of the average character
/// width of the dialog font, vertical units an eighth of its height.
fn dialog_units(win: &dyn WxWidget, w: i32, h: i32) -> Size {
    let sample = win.get_text_extent("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz");
    let avg = (sample.width / 26 + 1) / 2;
    let height = win.get_char_height();
    Size::new(w * avg / 4, h * height / 8)
}

impl Dlg {
    /// Opens dialog `id` over `parent`, with its title replaced when `title` is given.
    pub fn open(parent: &dyn WxWidget, id: i32, title: Option<&str>) -> Dlg {
        let dialog = XmlResource::get()
            .load_dialog(Some(parent), &format!("dlg{id}"))
            .unwrap_or_else(|| panic!("dialog dlg{id} is missing from dialogs.xrc"));
        if let Some((_, w, h, _)) = spec(id) {
            dialog.set_client_size(dialog_units(&dialog, *w, *h));
        }
        if let Some(t) = title {
            dialog.set_label(&tr(t));
        }
        let d = Dlg { id, dialog, page: None };
        d.fit_labels();
        d.dialog.centre();
        d.help_on_f1();
        d
    }

    /// Opens a dialog taken from the program's own XRC file (sizer layout, controls found by name): its sizers lay
    /// it out at its best size, with no fitting of fixed positions.
    pub fn open_xrc(parent: &dyn WxWidget, id: i32) -> Dlg {
        let dialog = XmlResource::get()
            .load_dialog(Some(parent), &format!("dlg{id}"))
            .unwrap_or_else(|| panic!("dialog dlg{id} is missing from dialogs.xrc"));
        dialog.fit();
        dialog.layout();
        dialog.centre();
        let d = Dlg { id, dialog, page: None };
        d.help_on_f1();
        d
    }

    /// F1 anywhere in the dialog shows its help page (help_map::page_for_dialog), as its Help button does.
    fn help_on_f1(&self) {
        let id = self.id;
        crate::help::on_help_key(&self.dialog, move |_| crate::help::dialog(id));
    }

    /// A property sheet: dialog `shell` (its OK and Cancel buttons and its text) holding `pages` (panels, by resource
    /// id, with their tab names) as tabs. Returns the sheet and its pages; the pages' controls are read and set
    /// through them, and the sheet is shown and destroyed as a dialog.
    pub fn sheet(parent: &dyn WxWidget, shell: i32, title: &str, pages: &[(i32, &str)]) -> (Dlg, Vec<Dlg>) {
        let dialog = XmlResource::get()
            .load_dialog(Some(parent), &format!("dlg{shell}"))
            .unwrap_or_else(|| panic!("dialog dlg{shell} is missing from dialogs.xrc"));
        dialog.set_label(&tr(title));
        let notebook = Notebook::builder(&dialog).build();
        let mut out = Vec::new();
        for (pid, tab) in pages {
            let panel = XmlResource::get()
                .load_panel(Some(&notebook), &format!("dlg{pid}"))
                .unwrap_or_else(|| panic!("page dlg{pid} is missing from dialogs.xrc"));
            if let Some((_, w, h, _)) = spec(*pid) {
                panel.set_client_size(dialog_units(&panel, *w, *h));
            }
            let d = Dlg { id: *pid, dialog, page: Some(panel) };
            d.fit_labels();
            panel.set_min_size(panel.get_client_size());
            notebook.add_page(&panel, &tr(tab), out.is_empty(), None);
            out.push(d);
        }
        // The tabs fill the top; OK and Cancel stand in a row below at the right, the sheet's text at the left.
        let margin = dialog_units(&dialog, 4, 4);
        let book = notebook.get_best_size();
        notebook.move_window(margin.width, margin.height);
        notebook.set_size(book);
        let sheet = Dlg { id: shell, dialog, page: None };
        // F1 opens the page of the tab shown where it has one (help_map: Embosser Setup has one per tab), else the
        // sheet's.
        let tabs: Vec<(usize, i32)> = out.iter().filter_map(|d: &Dlg| d.page.map(|p| (p.handle_ptr() as usize, d.id))).collect();
        crate::help::on_help_key(&dialog, move |_| {
            let shown = notebook.get_page(notebook.selection() as _).map(|w| w.handle_ptr() as usize);
            let tab = tabs.iter().find(|(w, _)| Some(*w) == shown).map(|(_, id)| *id);
            crate::help::dialog(tab.filter(|id| bc_core::help_map::page_for_dialog(*id).is_some()).unwrap_or(shell));
        });
        if cfg!(not(windows)) {
            sheet.plain_ok_cancel();
        }
        let row = margin.height * 2 + book.height;
        let mut x = margin.width + book.width;
        let mut height = 0;
        // From the right: Cancel then OK (OK on the left of Cancel), as Windows places them; on macOS OK is at the
        // right with Cancel beside it, as Mac programs place them.
        let order = if cfg!(target_os = "macos") { [1, 2] } else { [2, 1] };
        for cid in order {
            if let Some(b) = sheet.win(cid) {
                let s = b.get_size();
                x -= s.width;
                b.move_window(x, row);
                x -= margin.width;
                height = height.max(s.height);
            }
        }
        if let Some(t) = sheet.win(6) {
            t.move_window(margin.width, row + margin.height);
        }
        dialog.set_client_size(Size::new(book.width + margin.width * 2, row + height + margin.height * 2));
        dialog.centre();
        (sheet, out)
    }

    /// Shows or takes away the tab of sheet page `pages[n]` (named `tab`) (spec 25
    /// 15.1): every page is made when the sheet opens, and a page taken away keeps its controls and their values; put
    /// back, it goes after the shown pages that come before it in `pages`.
    pub fn set_sheet_page(pages: &[Dlg], n: usize, tab: &str, on: bool) {
        let Some(panel) = pages.get(n).and_then(|d| d.page) else { return };
        let Some(book) = panel.get_parent().and_then(|w| w.as_widget::<Notebook>()) else { return };
        let place = |p: &Panel| (0..book.get_page_count()).find(|i| book.get_page(*i).is_some_and(|w| w.handle_ptr() == p.handle_ptr()));
        match (place(&panel), on) {
            (Some(i), false) => {
                book.remove_page(i);
                panel.show(false);
            }
            (None, true) => {
                let before = pages[..n].iter().filter(|d| d.page.as_ref().is_some_and(|p| place(p).is_some())).count();
                // Shown again first: GTK hides the tab of a page whose window is hidden. Not selected, the notebook
                // keeps the page out of sight until its tab is chosen.
                panel.show(true);
                book.insert_page(before, &panel, &tr(tab), false, None);
            }
            _ => {}
        }
    }

    /// Brings this page of a sheet to the front.
    pub fn show_page(&self) {
        let Some(panel) = self.page else { return };
        let Some(book) = panel.get_parent().and_then(|w| w.as_widget::<Notebook>()) else { return };
        if let Some(i) = (0..book.get_page_count()).find(|i| book.get_page(*i).is_some_and(|w| w.handle_ptr() == panel.handle_ptr())) {
            book.set_selection(i);
        }
    }

    /// The window the controls are in: the page of a sheet, or the dialog.
    pub fn container(&self) -> &dyn WxWidget {
        match &self.page {
            Some(p) => p,
            None => &self.dialog,
        }
    }

    /// The client size of the dialog, or of the page.
    fn client(&self) -> Size {
        match &self.page {
            Some(p) => p.get_client_size(),
            None => self.dialog.get_client_size(),
        }
    }

    fn set_client(&self, s: Size) {
        match &self.page {
            Some(p) => p.set_client_size(s),
            None => self.dialog.set_client_size(s),
        }
    }

    /// The dialogs are laid out in dialog units for the font of the system they came from. Where a one-line label
    /// needs more room in this system's font, the whole dialog is widened in proportion, positions and widths alike,
    /// so its layout stays as it is; text that runs over several lines is then wrapped to its width, as Windows
    /// static text wraps by itself.
    fn fit_labels(&self) {
        for (_, cid) in HIDDEN_AT_START.iter().filter(|(d, _)| *d == self.id) {
            self.hide(*cid);
        }
        if cfg!(not(windows)) {
            self.fit_drop_downs();
            self.fit_short_fields();
            self.plain_ok_cancel();
            self.wire_label_mnemonics();
        }
        self.name_fields();
        self.name_groups();
        self.fit_lists();
        if cfg!(target_os = "macos") {
            self.mac_button_order();
        }
        let mut factor = 1.0f64;
        let mut several_lines = Vec::new();
        for (cid, kind) in self.controls() {
            let Some(w) = self.win(*cid) else { continue };
            let (best, given) = (w.get_best_size(), w.get_size());
            if given.width <= 0 {
                continue;
            }
            // The size a control is given becomes its minimum, so its best height is never less than that; the
            // number of lines it holds comes from the height of one line of its font.
            let line = w.get_text_extent("Ag").height.max(1);
            let needed = match kind {
                Ctl::Static if given.height >= 2 * line => {
                    several_lines.push(*cid);
                    continue;
                }
                Ctl::Check | Ctl::Radio | Ctl::Static | Ctl::Box => best.width,
                // A button's best size has a minimum width of its own; its text and the button's padding are what
                // must fit.
                Ctl::Button => {
                    let label = w.get_label().unwrap_or_default().replace('&', "");
                    w.get_text_extent(&label).width + BUTTON_PADDING
                }
                _ => continue,
            };
            factor = factor.max(needed as f64 / given.width as f64);
        }
        if factor > 1.0 {
            for (cid, _) in self.controls() {
                if let Some(w) = self.win(*cid) {
                    let (p, s) = (w.get_position(), w.get_size());
                    w.move_window((p.x as f64 * factor).round() as i32, p.y);
                    w.set_size(Size::new((s.width as f64 * factor).ceil() as i32, s.height));
                }
            }
            let c = self.client();
            self.set_client(Size::new((c.width as f64 * factor).ceil() as i32, c.height));
        }
        // Wrapped to the room it has in the dialog: on macOS a label takes the width of its whole text when it is
        // made, so its own width would leave it on one line, far past the dialog's edge.
        // Where the wrapped text needs more lines than the rectangle its resource gives it (its font is wider here),
        // the label grows down and what starts below it moves down by as much, as a group box around it grows; labels
        // are taken from the top so each move sees the positions the ones above it left.
        let room = self.client().width - self.margin().width;
        let mut labels: Vec<(i32, i32)> =
            several_lines.into_iter().filter_map(|cid| self.win(cid).map(|w| (w.get_position().y, cid))).collect();
        labels.sort();
        for (_, cid) in labels {
            if let Some(s) = self.win(cid).and_then(|w| w.as_widget::<StaticText>()) {
                let (p, size) = (s.get_position(), s.get_size());
                let width = size.width.min(room - p.x).max(1);
                s.set_size(Size::new(width, size.height));
                let height = if cfg!(target_os = "macos") {
                    // A macOS label wraps by itself (a wrapping text field) inside a little less than its width; line
                    // breaks added here would be wrapped again. It is given the height of the lines it needs.
                    let line = s.get_text_extent("Ag").height.max(1);
                    let label = s.get_label().replace('&', "");
                    size.height.max(wrapped_lines(&s, &label, width - MAC_TEXT_INSET) * line + 2)
                } else {
                    s.wrap(width);
                    size.height.max(s.get_best_size().height)
                };
                s.set_size(Size::new(width, height));
                let extra = height - size.height;
                if extra > 0 {
                    self.push_down(cid, p.y, p.y + size.height, extra);
                }
            }
        }
        self.cover_controls();
    }

    /// macOS places Cancel to the left of OK, OK at the right. Where a
    /// dialog has OK left of Cancel in one row, the two change places: the right one keeps its right edge.
    fn mac_button_order(&self) {
        let (Some(ok), Some(cancel)) = (self.win(1), self.win(2)) else { return };
        let (op, os, cp, cs) = (ok.get_position(), ok.get_size(), cancel.get_position(), cancel.get_size());
        let same_row = (op.y - cp.y).abs() <= os.height / 2;
        if !same_row || op.x >= cp.x {
            return;
        }
        let right = cp.x + cs.width;
        ok.move_window(right - os.width, op.y);
        cancel.move_window(op.x, cp.y);
    }

    /// The dialog's own margin: 4 dialog units.
    fn margin(&self) -> Size {
        match &self.page {
            Some(p) => dialog_units(p, 4, 4),
            None => dialog_units(&self.dialog, 4, 4),
        }
    }

    /// Control `cid`, which spanned `top` to `bottom`, has grown down by `extra`: every control that starts at or below
    /// its old bottom moves down by `extra`, a group box that holds it grows by `extra`, and so does the dialog (or
    /// page), keeping the room the resource left below its last control.
    fn push_down(&self, cid: i32, top: i32, bottom: i32, extra: i32) {
        for (other, kind) in self.controls() {
            let Some(o) = self.win(*other).filter(|_| *other != cid) else { continue };
            let (op, os) = (o.get_position(), o.get_size());
            if op.y >= bottom - 2 {
                o.move_window(op.x, op.y + extra);
            } else if *kind == Ctl::Box && op.y <= top && op.y + os.height > top {
                o.set_min_size(Size::new(-1, -1));
                o.set_size(Size::new(os.width, os.height + extra));
            }
        }
        let c = self.client();
        self.set_client(Size::new(c.width, c.height + extra));
    }

    /// After the controls have grown, the dialog (or page) grows until every control lies inside it, with the
    /// dialog's own margin beyond the furthest one.
    fn cover_controls(&self) {
        let margin = self.margin();
        let (mut right, mut bottom) = (0, 0);
        for (cid, _) in self.controls() {
            if let Some(w) = self.win(*cid) {
                let (p, s) = (w.get_position(), w.get_size());
                right = right.max(p.x + s.width);
                bottom = bottom.max(p.y + s.height);
            }
        }
        let c = self.client();
        let wanted = Size::new(c.width.max(right + margin.width), c.height.max(bottom + margin.height));
        if wanted.width > c.width || wanted.height > c.height {
            self.set_client(wanted);
        }
    }

    /// GTK gives the standard OK and Cancel buttons its own stock labels with letters of their own (Alt+O, Alt+C),
    /// which take those keys from the dialog's labels; the resources' OK and Cancel have none. They are given their
    /// own text again, which has no letter.
    fn plain_ok_cancel(&self) {
        for cid in [1, 2] {
            if let Some(b) = self.win(cid).and_then(|w| w.as_widget::<Button>()) {
                let text = b.get_label().replace(['&', '_'], "");
                b.set_label(&text);
                crate::speech::plain_button(&b, &text);
            }
        }
    }

    /// Each control's group for Orca (speech::set_group): the smallest box with a title that holds it.
    fn name_groups(&self) {
        if !cfg!(target_os = "linux") {
            return;
        }
        let place = |cid: i32| self.win(cid).map(|w| (w.get_position(), w.get_size()));
        let boxes: Vec<(Point, Size, String)> = self
            .controls()
            .iter()
            .filter(|(_, k)| *k == Ctl::Box)
            .filter_map(|(cid, _)| {
                let title = self.win(*cid)?.get_label().unwrap_or_default().replace('&', "");
                place(*cid).filter(|_| !title.trim().is_empty()).map(|(p, s)| (p, s, title.trim().trim_end_matches(':').to_string()))
            })
            .collect();
        for (cid, kind) in self.controls() {
            if matches!(kind, Ctl::Static | Ctl::Box) {
                continue;
            }
            let (Some(w), Some((p, s))) = (self.win(*cid), place(*cid)) else { continue };
            let (x, y) = (p.x + s.width / 2, p.y + s.height / 2);
            let own = self.label_of(*cid).and_then(|l| self.win(l)).and_then(|l| l.get_label()).unwrap_or_default().replace('&', "");
            let around = boxes
                .iter()
                .filter(|(bp, bs, _)| (bp.x..bp.x + bs.width).contains(&x) && (bp.y..bp.y + bs.height).contains(&y))
                .min_by_key(|(_, bs, _)| i64::from(bs.width) * i64::from(bs.height))
                .map(|(_, _, title)| title.as_str())
                // A box whose title is the control's own name already.
                .filter(|t| *t != own.trim().trim_end_matches(':'));
            crate::speech::set_group(&w, around);
        }
    }

    /// In a Windows dialog, Alt with a label's underlined letter moves to the control after the label (the next in
    /// tab order). Elsewhere a label does not do that by itself (buttons and check boxes still take their own
    /// letters), so each control of the dialog passes Alt with a label's letter to the control after that label.
    fn wire_label_mnemonics(&self) {
        let controls = self.controls();
        let mut keys: Vec<(i32, Window)> = Vec::new();
        for (i, (cid, kind)) in controls.iter().enumerate() {
            if !matches!(kind, Ctl::Static | Ctl::Box) {
                continue;
            }
            let Some(letter) = self.win(*cid).and_then(|w| mnemonic(&w.get_label().unwrap_or_default())) else { continue };
            let target = controls[i + 1..]
                .iter()
                .find(|(_, k)| !matches!(k, Ctl::Static | Ctl::Box))
                .and_then(|(c, _)| self.win(*c));
            if let Some(t) = target {
                keys.push((letter.to_ascii_uppercase() as i32, t));
            }
        }
        if keys.is_empty() {
            return;
        }
        for (cid, kind) in controls {
            if matches!(kind, Ctl::Static | Ctl::Box) {
                continue;
            }
            let Some(w) = self.win(*cid) else { continue };
            let keys = keys.clone();
            let handler = move |e: WindowEventData| {
                if let WindowEventData::Keyboard(k) = &e {
                    let code = k.get_key_code().unwrap_or(0);
                    let to = keys.iter().find(|(c, _)| k.alt_down() && !k.control_down() && *c == code);
                    match to {
                        Some((_, t)) => t.set_focus(),
                        None => k.event.skip(true),
                    }
                }
            };
            match kind {
                Ctl::Text => w.as_widget::<TextCtrl>().map(|c| c.on_key_down(handler)),
                Ctl::List => w.as_widget::<ListBox>().map(|c| c.on_key_down(handler)),
                Ctl::Combo => w.as_widget::<Choice>().map(|c| c.on_key_down(handler)),
                Ctl::Check => w.as_widget::<CheckBox>().map(|c| c.on_key_down(handler)),
                Ctl::Radio => w.as_widget::<RadioButton>().map(|c| c.on_key_down(handler)),
                _ => w.as_widget::<Button>().map(|c| c.on_key_down(handler)),
            };
        }
    }

    /// The control whose text is the name of list, drop-down or text field `cid`: the label that stands right before
    /// it, which Windows reads as its name by itself, else the one LABELLED_BESIDE gives.
    fn label_of(&self, cid: i32) -> Option<i32> {
        if let Some(label) = self.label_beside(cid) {
            return Some(label);
        }
        let controls = self.controls();
        let i = controls.iter().position(|(c, k)| *c == cid && matches!(k, Ctl::List | Ctl::Combo | Ctl::Text))?;
        controls[..i].last().filter(|(_, k)| matches!(k, Ctl::Static | Ctl::Box)).map(|(c, _)| *c)
    }

    fn label_beside(&self, cid: i32) -> Option<i32> {
        LABELLED_BESIDE.iter().find(|(d, field, _)| (*d, *field) == (self.id, cid)).map(|(_, _, label)| *label)
    }

    /// Each list and field takes its label as its accessible name (see speech.rs); on Windows only those whose label
    /// does not stand right before them, as the system names the others.
    fn name_fields(&self) {
        for (cid, _) in self.controls() {
            self.name_field(*cid);
        }
    }

    fn name_field(&self, cid: i32) {
        if cfg!(windows) && self.label_beside(cid).is_none() {
            return;
        }
        let Some(label) = self.label_of(cid).and_then(|l| self.win(l)) else { return };
        let name = label.get_label().unwrap_or_default().replace('&', "");
        let name = name.trim().trim_end_matches(':');
        if let Some(w) = self.win(cid).filter(|_| !name.is_empty()) {
            crate::speech::set_name(&w, name);
        }
    }

    /// A text field elsewhere than Windows has wider room around its text than a Windows edit box, so a short field
    /// (a number of cells or lines) would hide its own digits. Such a field grows to the right until it shows three
    /// digits, where no other control lies beside it in that room.
    fn fit_short_fields(&self) {
        for (cid, kind) in self.controls() {
            if *kind != Ctl::Text {
                continue;
            }
            let Some(w) = self.win(*cid) else { continue };
            let (p, s) = (w.get_position(), w.get_size());
            let wanted = w.get_text_extent("000").width + FIELD_PADDING;
            if s.width <= 0 || s.width >= wanted {
                continue;
            }
            let blocked = self.controls().iter().any(|(other, _)| {
                self.win(*other).filter(|_| other != cid).is_some_and(|o| {
                    let (op, os) = (o.get_position(), o.get_size());
                    let level = op.y < p.y + s.height && p.y < op.y + os.height;
                    level && op.x >= p.x + s.width && op.x < p.x + wanted
                })
            });
            if !blocked {
                w.set_min_size(Size::new(wanted, s.height));
                w.set_size(Size::new(wanted, s.height));
            }
        }
    }

    /// A drop-down list is given the height of its open list, as in Windows dialogs, where that height sizes the
    /// list and the closed box is one row (12 dialog units) high. Elsewhere the given height would size the closed
    /// box, so it takes its own height, which is more than that row: what lies below the row moves down by the
    /// difference, a group around it grows, and the dialog grows.
    fn fit_drop_downs(&self) {
        let row = match &self.page {
            Some(p) => dialog_units(p, 0, 12).height,
            None => dialog_units(&self.dialog, 0, 12).height,
        };
        let mut drop_downs: Vec<(i32, i32)> = self
            .controls()
            .iter()
            .filter(|(_, kind)| *kind == Ctl::Combo)
            .filter_map(|(cid, _)| self.win(*cid).map(|w| (w.get_position().y, *cid)))
            .collect();
        drop_downs.sort();
        for (_, cid) in drop_downs {
            let Some(w) = self.win(cid) else { continue };
            let (p, s) = (w.get_position(), w.get_size());
            w.set_min_size(Size::new(-1, -1));
            let height = w.get_best_size().height;
            w.set_size(Size::new(s.width, height));
            let extra = height - row;
            for (other, kind) in self.controls() {
                let Some(o) = self.win(*other).filter(|_| *other != cid) else { continue };
                let (op, os) = (o.get_position(), o.get_size());
                let beside = op.x < p.x + s.width && p.x < op.x + os.width;
                if *kind == Ctl::List && beside && op.y < p.y {
                    // Ended above the drop-down below.
                    continue;
                } else if extra > 0 && op.y >= p.y + row / 2 {
                    o.move_window(op.x, op.y + extra);
                } else if extra > 0 && op.y < p.y && op.y + os.height > p.y + row / 2 {
                    o.set_min_size(Size::new(-1, -1));
                    o.set_size(Size::new(os.width, os.height + extra));
                }
            }
            if extra > 0 {
                let c = self.client();
                self.set_client(Size::new(c.width, c.height + extra));
            }
        }
    }

    /// A Windows list box shortens itself to whole rows, which keeps it clear of a control placed just below its
    /// edge. wxWidgets makes its list boxes keep the height they are given (on Windows too, LBS_NOINTEGRALHEIGHT), so
    /// such a list ends above that control, on every system.
    fn fit_lists(&self) {
        for (cid, kind) in self.controls() {
            let Some(l) = self.win(*cid).filter(|_| *kind == Ctl::List) else { continue };
            let (lp, ls) = (l.get_position(), l.get_size());
            let below = self
                .controls()
                .iter()
                .filter(|(other, _)| other != cid)
                .filter_map(|(other, _)| self.win(*other))
                .map(|o| (o.get_position(), o.get_size()))
                .filter(|(op, os)| op.x < lp.x + ls.width && lp.x < op.x + os.width)
                .map(|(op, _)| op.y)
                .filter(|y| *y > lp.y && *y < lp.y + ls.height)
                .min();
            if let Some(y) = below {
                l.set_min_size(Size::new(-1, -1));
                l.set_size(Size::new(ls.width, y - lp.y - 2));
            }
        }
    }

    fn controls(&self) -> &'static [(i32, Ctl)] {
        spec(self.id).map_or(&[], |s| s.3)
    }

    pub fn win(&self, cid: i32) -> Option<Window> {
        let name = match cid {
            1 => "wxID_OK".to_string(),
            2 => "wxID_CANCEL".to_string(),
            n => format!("c{n}"),
        };
        match &self.page {
            Some(p) => p.find_window_by_name(&name),
            None => self.dialog.find_window_by_name(&name),
        }
    }

    pub fn text(&self, cid: i32) -> String {
        self.win(cid).and_then(|w| w.as_widget::<TextCtrl>()).map(|t| t.get_value()).unwrap_or_default()
    }

    pub fn set_text(&self, cid: i32, value: &str) {
        if let Some(w) = self.win(cid) {
            if let Some(t) = w.as_widget::<TextCtrl>() {
                t.set_value(value);
            } else if let Some(s) = w.as_widget::<StaticText>() {
                // A label the layout gives several lines wraps its new text to its width, as Windows static text
                // does by itself (a macOS label wraps by itself). Its size is taken first: a new label resizes it.
                let (size, line) = (s.get_size(), s.get_text_extent("Ag").height.max(1));
                s.set_label(value);
                if cfg!(not(target_os = "macos")) && size.height >= 2 * line {
                    s.wrap(size.width.max(1));
                    s.set_size(size);
                }
            } else {
                w.set_label(value);
            }
            // A field named by this label takes its new text.
            if let Some((field, _)) = self.controls().iter().find(|(c, _)| self.label_of(*c) == Some(cid)) {
                self.name_field(*field);
            }
        }
    }

    /// A number typed in a text field; None when it is not a whole number.
    pub fn number(&self, cid: i32) -> Option<i64> {
        self.text(cid).trim().parse().ok()
    }

    pub fn checked(&self, cid: i32) -> bool {
        match self.win(cid) {
            Some(w) => {
                if let Some(c) = w.as_widget::<CheckBox>() {
                    c.is_checked()
                } else if let Some(r) = w.as_widget::<RadioButton>() {
                    r.get_value()
                } else {
                    false
                }
            }
            None => false,
        }
    }

    pub fn set_checked(&self, cid: i32, on: bool) {
        if let Some(w) = self.win(cid) {
            if let Some(c) = w.as_widget::<CheckBox>() {
                c.set_value(on);
            } else if let Some(r) = w.as_widget::<RadioButton>() {
                r.set_value(on);
            }
        }
    }

    /// The position of the chosen button among `ids` (a radio group), or None.
    pub fn radio(&self, ids: &[i32]) -> Option<usize> {
        ids.iter().position(|id| self.checked(*id))
    }

    pub fn set_radio(&self, ids: &[i32], index: usize) {
        if let Some(id) = ids.get(index) {
            self.set_checked(*id, true);
        }
    }

    /// Fills a list or combo box with `items` and chooses `items[selected]`. Many of the boxes sort their items,
    /// so the choice is made by its text, not by its place in `items`.
    pub fn set_items(&self, cid: i32, items: &[&str], selected: Option<u32>) {
        self.set_items_as(cid, items, selected, |i| if LEAD_ITEMS.contains(&i) { tr(i) } else { i.to_string() });
    }

    /// As set_items, with the program's own words for items: they are shown in the interface language, while
    /// `selected_text`, `chosen_in` and `select_text` go on with the English ones.
    pub fn set_own_items(&self, cid: i32, items: &[&str], selected: Option<u32>) {
        self.set_items_as(cid, items, selected, tr);
    }

    fn set_items_as(&self, cid: i32, items: &[&str], selected: Option<u32>, shown: impl Fn(&str) -> String) {
        let Some(w) = self.win(cid) else { return };
        let box_ = w.handle_ptr() as usize;
        let english = items;
        let shown: Vec<String> = items.iter().map(|i| shown(i)).collect();
        OWN_ITEMS.with_borrow_mut(|own| {
            own.retain(|(b, _), _| *b != box_);
            own.extend(shown.iter().zip(english).filter(|(s, e)| s != *e).map(|(s, e)| ((box_, s.clone()), e.to_string())));
        });
        GIVEN_ITEMS.with_borrow_mut(|given| given.insert(box_, shown.clone()));
        let items: Vec<&str> = shown.iter().map(String::as_str).collect();
        let chosen = selected.and_then(|s| items.get(s as usize));
        if let Some(w) = self.win(cid) {
            if let Some(l) = w.as_widget::<ListBox>() {
                l.clear();
                for i in &items {
                    l.append(i);
                }
                if let Some(t) = chosen {
                    l.set_string_selection(t, true);
                }
            } else if let Some(c) = w.as_widget::<Choice>() {
                c.clear();
                for i in &items {
                    c.append(i);
                }
                if let Some(t) = chosen {
                    if let Some(at) = (0..c.get_count()).find(|n| c.get_string(*n).as_deref() == Some(*t)) {
                        c.set_selection(at);
                    }
                }
            }
        }
    }

    /// The place in `items` of the chosen item (found by its text, as the box may sort).
    pub fn chosen_in(&self, cid: i32, items: &[&str]) -> Option<usize> {
        let t = self.selected_text(cid)?;
        items.iter().position(|i| *i == t)
    }

    /// The place of the chosen item in the items the box was filled with (a box may sort them), else in the box.
    pub fn selection(&self, cid: i32) -> Option<u32> {
        let w = self.win(cid)?;
        let (at, text) = if let Some(l) = w.as_widget::<ListBox>() {
            (l.get_selection()?, l.get_string_selection())
        } else {
            let c = w.as_widget::<Choice>()?;
            (c.get_selection()?, c.get_string_selection())
        };
        let given = GIVEN_ITEMS.with_borrow(|given| {
            let items = given.get(&(w.handle_ptr() as usize))?;
            let text = text?;
            // Two items may have the same text: where nothing was sorted, the place in the box is the one given.
            if items.get(at as usize) == Some(&text) { None } else { items.iter().position(|i| *i == text) }
        });
        Some(given.map_or(at, |i| i as u32))
    }

    /// Whether item `index` of a list that takes several choices is chosen.
    pub fn is_selected(&self, cid: i32, index: u32) -> bool {
        let Some(l) = self.win(cid).and_then(|w| w.as_widget::<ListBox>()) else { return false };
        let place = place_in_box(l.handle_ptr() as usize, index, l.get_count(), |n| l.get_string(n));
        unsafe { wxdragon_sys::wxd_ListBox_IsSelected(l.handle_ptr().cast(), place as i32) }
    }

    /// The chosen item's text; None when nothing is chosen (wxWidgets answers an empty text then).
    pub fn selected_text(&self, cid: i32) -> Option<String> {
        let w = self.win(cid)?;
        let text = if let Some(l) = w.as_widget::<ListBox>() {
            l.get_string_selection()
        } else {
            w.as_widget::<Choice>()?.get_string_selection()
        };
        let text = text.filter(|t| !t.is_empty())?;
        Some(OWN_ITEMS.with_borrow(|own| own.get(&(w.handle_ptr() as usize, text.clone())).cloned()).unwrap_or(text))
    }

    /// Chooses the item with this text (a box may sort its items, so a place in the list given is not its place
    /// in the box).
    pub fn select_text(&self, cid: i32, text: &str) {
        if let Some(w) = self.win(cid) {
            let box_ = w.handle_ptr() as usize;
            let shown = OWN_ITEMS.with_borrow(|own| own.iter().find(|((b, _), e)| *b == box_ && *e == text).map(|((_, s), _)| s.clone()));
            let text = shown.as_deref().unwrap_or(text);
            if let Some(l) = w.as_widget::<ListBox>() {
                l.set_string_selection(text, true);
            } else if let Some(c) = w.as_widget::<Choice>() {
                if let Some(at) = (0..c.get_count()).find(|n| c.get_string(*n).as_deref() == Some(text)) {
                    c.set_selection(at);
                }
            }
        }
    }

    /// Chooses the item at `index` of the items the box was filled with (a box may sort them).
    pub fn select(&self, cid: i32, index: u32) {
        let Some(w) = self.win(cid) else { return };
        let box_ = w.handle_ptr() as usize;
        if let Some(l) = w.as_widget::<ListBox>() {
            l.set_selection(place_in_box(box_, index, l.get_count(), |n| l.get_string(n)), true);
        } else if let Some(c) = w.as_widget::<Choice>() {
            c.set_selection(place_in_box(box_, index, c.get_count(), |n| c.get_string(n)));
        }
    }

    pub fn enable(&self, cid: i32, on: bool) {
        if let Some(w) = self.win(cid) {
            w.enable(on);
        }
    }

    /// A push button inside the dialog (other than OK and Cancel) runs `handler` when pressed.
    pub fn on_button(&self, cid: i32, handler: impl FnMut() + 'static) {
        let mut handler = handler;
        if let Some(b) = self.win(cid).and_then(|w| w.as_widget::<Button>()) {
            b.on_click(move |_| handler());
        }
    }

    /// A check box runs `handler` when it is checked or unchecked.
    pub fn on_check(&self, cid: i32, handler: impl FnMut() + 'static) {
        let mut handler = handler;
        if let Some(c) = self.win(cid).and_then(|w| w.as_widget::<CheckBox>()) {
            c.on_toggled(move |_| handler());
        }
    }

    /// A radio button runs `handler` when it is chosen.
    pub fn on_radio(&self, cid: i32, handler: impl FnMut() + 'static) {
        let mut handler = handler;
        if let Some(r) = self.win(cid).and_then(|w| w.as_widget::<RadioButton>()) {
            r.on_selected(move |_| handler());
        }
    }

    /// A list or drop-down list runs `handler` when its selection changes.
    pub fn on_select(&self, cid: i32, handler: impl FnMut() + 'static) {
        let handler = std::rc::Rc::new(std::cell::RefCell::new(handler));
        let Some(w) = self.win(cid) else { return };
        if let Some(l) = w.as_widget::<ListBox>() {
            l.on_selection_changed(move |_| (handler.borrow_mut())());
        } else if let Some(c) = w.as_widget::<Choice>() {
            c.on_selection_changed(move |_| (handler.borrow_mut())());
        }
    }

    /// Hides a control.
    pub fn hide(&self, cid: i32) {
        self.set_shown(cid, false);
    }

    /// Shows or hides a control.
    pub fn set_shown(&self, cid: i32, on: bool) {
        if let Some(w) = self.win(cid) {
            w.show(on);
        }
    }

    /// A push button that closes the dialog, returning its control id from `show`.
    pub fn closes_with(&self, cid: i32) {
        let dialog = self.dialog;
        self.on_button(cid, move || dialog.end_modal(cid));
    }

    /// OK first runs `check` on the dialog's fields: when it
    /// answers a field and a message, the message is shown, the field gets focus with its text selected, and the
    /// dialog stays open with everything typed in it. An empty message keeps the dialog open with none shown. The answer
    /// is what OK does, for a key that does the same.
    pub fn check_on_ok(&self, check: impl Fn(&Dlg) -> Option<(i32, String)> + 'static) -> std::rc::Rc<dyn Fn()> {
        let me = Dlg { id: self.id, dialog: self.dialog, page: self.page };
        let dialog = self.dialog;
        // wxDialog closes itself on a click of its affirmative button after this handler; moved to an id no control
        // has, OK (and Enter on it, the default button) closes only through the check.
        dialog.set_affirmative_id(0x7ffe);
        let ok: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || match check(&me) {
            Some((field, text)) => {
                if !text.is_empty() {
                    crate::ui_language::show_box(
                        &MessageDialog::builder(&dialog, &tr(&text), "BrailleCraft")
                            .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning)
                            .build(),
                    );
                }
                if let Some(w) = me.win(field) {
                    w.set_focus();
                    if let Some(t) = w.as_widget::<TextCtrl>() {
                        t.select_all();
                    }
                }
            }
            None => dialog.end_modal(wxdragon::id::ID_OK),
        });
        let clicked = ok.clone();
        self.on_button(1, move || clicked());
        ok
    }

    /// Places the dialog centred across the main window and a third of the way down the room the main window has
    /// below it (the room left when the dialog's height is taken from the main window's), as the dialogs that use
    /// this placement are put: Code List, Page Numbering, Shortcut Preferences, the learning step list and the
    /// embossing progress window.
    pub fn place_third(&self) {
        let frame = crate::app::frame();
        let (fp, fs) = (frame.get_position(), frame.get_size());
        let s = self.dialog.get_size();
        let x = fp.x + (fs.width - s.width) / 2;
        let y = fp.y + ((fs.height - s.height) / 3).max(0);
        self.dialog.move_window(x, y);
    }

    /// Shows the dialog and waits for it to close. Focus starts in the first field (a text field, list, choice,
    /// check box or radio button), so typing goes straight into it. Returns the closing control id:
    /// 1 for OK, 2 for Cancel (also Escape and the close box), or the id given to `closes_with`.
    pub fn show(&self) -> i32 {
        self.show_from(None)
    }

    /// As `show`, with focus starting in control `cid` (its text all selected when it is a text field).
    pub fn show_focused(&self, cid: i32) -> i32 {
        if let Some(t) = self.win(cid).and_then(|w| w.as_widget::<TextCtrl>()) {
            t.select_all();
        }
        self.show_from(Some(cid))
    }

    fn show_from(&self, focus: Option<i32>) -> i32 {
        let _cursor = crate::commands::NoBusyCursor::new();
        let first = match focus {
            Some(cid) => self.controls().iter().find(|(c, _)| *c == cid),
            None => self.controls().iter().find(|(cid, kind)| {
                matches!(kind, Ctl::Text | Ctl::List | Ctl::Combo | Ctl::Check | Ctl::Radio)
                    && self.win(*cid).is_some_and(|w| w.is_shown() && w.is_enabled())
                    && (*kind != Ctl::Radio || self.checked(*cid) || !self.group_has_choice(*cid))
            }),
        };
        if let Some(w) = first.and_then(|(cid, _)| self.win(*cid)) {
            w.set_focus();
            // GTK leaves focus where it puts it when the dialog comes up (on a button), whatever was asked before; so
            // the first field is given focus again once, when the dialog is first active, as in a Windows dialog.
            let once = std::rc::Rc::new(std::cell::Cell::new(false));
            self.dialog.on_activate(move |e| {
                if let WindowEventData::Activate(a) = &e {
                    if a.is_active() && !once.replace(true) {
                        w.set_focus();
                    }
                    a.event.skip(true);
                }
            });
        }
        OPEN.with(|o| o.borrow_mut().push(self.dialog));
        let code = self.dialog.show_modal();
        OPEN.with(|o| o.borrow_mut().pop());
        if code == wxdragon::id::ID_OK {
            1
        } else if code == wxdragon::id::ID_CANCEL {
            2
        } else {
            code
        }
    }

    fn group_has_choice(&self, cid: i32) -> bool {
        // A radio button takes first focus only if it is the chosen one of its group, as in Windows dialogs.
        let ctls = self.controls();
        let Some(pos) = ctls.iter().position(|(c, _)| *c == cid) else { return false };
        let mut start = pos;
        while start > 0 && ctls[start - 1].1 == Ctl::Radio {
            start -= 1;
        }
        let mut end = pos;
        while end + 1 < ctls.len() && ctls[end + 1].1 == Ctl::Radio {
            end += 1;
        }
        ctls[start..=end].iter().any(|(c, _)| self.checked(*c))
    }

    /// Every field's value, for remembering a settings dialog.
    pub fn values(&self) -> Vec<(i32, Value)> {
        let mut out = Vec::new();
        for (cid, kind) in self.controls() {
            let v = match kind {
                Ctl::Text => Value::Text(self.text(*cid)),
                Ctl::Check | Ctl::Radio => Value::Flag(self.checked(*cid)),
                Ctl::List | Ctl::Combo => Value::Choice(self.selection(*cid)),
                _ => continue,
            };
            out.push((*cid, v));
        }
        out
    }

    pub fn restore(&self, values: &[(i32, Value)]) {
        for (cid, v) in values {
            match v {
                Value::Text(t) => self.set_text(*cid, t),
                Value::Flag(f) => {
                    if *f {
                        self.set_checked(*cid, true)
                    } else if self.controls().iter().any(|(c, k)| c == cid && *k == Ctl::Check) {
                        self.set_checked(*cid, false)
                    }
                }
                Value::Choice(Some(i)) => self.select(*cid, *i),
                Value::Choice(None) => {}
            }
        }
    }

    pub fn destroy(self) {
        let boxes: Vec<usize> = self.controls().iter().filter_map(|(c, _)| Some(self.win(*c)?.handle_ptr() as usize)).collect();
        OWN_ITEMS.with_borrow_mut(|own| own.retain(|(b, _), _| !boxes.contains(b)));
        GIVEN_ITEMS.with_borrow_mut(|given| given.retain(|b, _| !boxes.contains(b)));
        self.dialog.destroy();
    }
}

/// Layout check (BC_LAYOUT_CHECK=<file>): every dialog and the embosser setup sheet are laid out as on this system
/// and each pair of shown controls whose drawn parts overlap (see `drawn`), and each control that reaches past its
/// dialog, is written to the file, with a count per dialog. A group box takes part by its title band only.
pub fn layout_check(path: &str) {
    use std::io::Write;
    // Written as it goes, a line per dialog before it opens, so a check that stops partway shows where.
    let mut file = match std::fs::File::create(path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("BrailleCraft: layout check not written to {path}: {e}");
            return;
        }
    };
    let mut put = |text: &str| {
        let _ = file.write_all(text.as_bytes());
        let _ = file.flush();
    };
    let frame = crate::app::frame();
    for (id, _, _, _) in DIALOGS.iter() {
        if (10000..=10004).contains(id) {
            continue;
        }
        put(&format!("opening dialog {id}\n"));
        let mut out = String::new();
        let d = Dlg::open(&frame, *id, None);
        report_layout(&d, &format!("dialog {id}"), &mut out);
        d.destroy();
        put(&out);
    }
    let models = crate::embosser::layout_models();
    if models.is_empty() {
        put("embosser setup sheet: no embosser models\n");
    }
    for model in models {
        put(&format!("opening sheet ({model})\n"));
        let mut out = String::new();
        if let Some((sheet, pages)) = crate::embosser::layout_sheet(&model) {
            for p in &pages {
                report_layout(p, &format!("sheet page {} ({model})", p.id), &mut out);
            }
            sheet.destroy();
        }
        put(&out);
    }
    put("layout check finished\n");
}

/// Layout check, the picture (BC_LAYOUT_SHOW=<page id>): the setup sheet with that one page, shown and left open.
pub fn layout_show(page: i32) {
    if !(10000..=10004).contains(&page) {
        // Any other dialog, shown as it opens.
        let d = Dlg::open(&crate::app::frame(), page, None);
        d.dialog.show(true);
        d.dialog.raise();
        return;
    }
    let name = match page {
        10001 => "General",
        10002 => "Device Settings",
        10003 => "TranSend SE",
        _ => "Advanced",
    };
    let (sheet, pages) = Dlg::sheet(&crate::app::frame(), 10000, "Embosser Setup - layout check", &[(page, name)]);
    // As the setup sheet shows the General page: Configuration location (8, 9) hidden where Default Form stands.
    if page == 10001 {
        pages[0].hide(10);
        pages[0].hide(11);
    }
    if page == 10002 {
        crate::embosser::layout_device_page(&pages[0]);
    }
    if page == 10003 {
        crate::embosser::layout_transend_page(&pages[0]);
    }
    sheet.dialog.show(true);
    sheet.dialog.raise();
}

/// What a control draws, as a rectangle (x, y, width, height). A label draws its text, not its whole rectangle: the
/// resource rectangles of neighbouring labels often overlap where their text does not (a label 60 units wide
/// holding a word of 30), so a label is measured by its lines of text, within its rectangle. A titled group box
/// draws its title in a band across its top; that band is what other controls must not reach (the frame below it
/// holds the box's own controls by design).
fn drawn(w: &Window, kind: Ctl) -> Option<(i32, i32, i32, i32)> {
    let (p, s) = (w.get_position(), w.get_size());
    if !w.is_shown() || s.width <= 0 || s.height <= 0 {
        return None;
    }
    let label = w.get_label().unwrap_or_default().replace('&', "");
    match kind {
        Ctl::Static => {
            let line = w.get_text_extent("Ag").height.max(1);
            let lines: Vec<&str> = label.split('\n').collect();
            let width = lines.iter().map(|l| w.get_text_extent(l).width).max().unwrap_or(0);
            if width == 0 {
                return None;
            }
            Some((p.x, p.y, width.min(s.width), (line * label_lines(w, &label, s.width)).min(s.height)))
        }
        Ctl::Box if !label.trim().is_empty() => {
            let t = w.get_text_extent(&label);
            Some((p.x, p.y, (t.width + 2 * t.height).min(s.width), t.height))
        }
        Ctl::Box => None,
        _ => Some((p.x, p.y, s.width, s.height)),
    }
}

fn report_layout(d: &Dlg, name: &str, out: &mut String) {
    use std::fmt::Write;
    let client = d.client();
    let mut found = 0;
    let mut rects = Vec::new();
    for (cid, kind) in d.controls() {
        let Some(w) = d.win(*cid) else { continue };
        let (p, s) = (w.get_position(), w.get_size());
        if w.is_shown() && s.width > 0 && s.height > 0 && (p.x + s.width > client.width + 1 || p.y + s.height > client.height + 1) {
            found += 1;
            let _ = writeln!(out, "{name}: {cid} {kind:?} {},{} {}x{} reaches past the {}x{} dialog", p.x, p.y, s.width, s.height, client.width, client.height);
        }
        // A label whose text needs more lines than its height holds shows only part of it.
        if *kind == Ctl::Static && w.is_shown() && s.width > 0 {
            let label = w.get_label().unwrap_or_default().replace('&', "");
            let line = w.get_text_extent("Ag").height.max(1);
            let needed = label_lines(&w, &label, s.width) * line;
            if !label.trim().is_empty() && needed > s.height + 1 {
                found += 1;
                let wide = w.get_text_extent(&label).width;
                let _ = writeln!(out, "{name}: {cid} {kind:?} {},{} {}x{} text {wide} wide needs {needed} high, cut", p.x, p.y, s.width, s.height);
            }
        }
        if let Some((x, y, w, h)) = drawn(&w, *kind) {
            rects.push((*cid, *kind, x, y, w, h));
        }
    }
    for (i, a) in rects.iter().enumerate() {
        let (acid, akind, ax, ay, aw, ah) = *a;
        for &(bcid, bkind, bx, by, bw, bh) in &rects[i + 1..] {
            if akind == Ctl::Box && bkind == Ctl::Box {
                continue;
            }
            if ax + 1 < bx + bw && bx + 1 < ax + aw && ay + 1 < by + bh && by + 1 < ay + ah {
                found += 1;
                let title = |k: Ctl| if k == Ctl::Box { " title" } else { "" };
                let _ = writeln!(
                    out,
                    "{name}: {acid} {akind:?}{} {ax},{ay} {aw}x{ah} overlaps {bcid} {bkind:?}{} {bx},{by} {bw}x{bh}",
                    title(akind),
                    title(bkind)
                );
            }
        }
    }
    let _ = writeln!(out, "{name}: {found} found");
}

/// The one-line prompt (dialog 30070): `prompt` in its label, `default` in its field with all of it selected and
/// focus there. OK answers the text typed, cut to `max` characters (the field itself takes any length); Cancel
/// answers None. INFERENCE: the title is the resource's (empty); whether a title is set as it opens is not known.
pub fn ask_text(parent: &dyn WxWidget, prompt: &str, default: &str, max: usize) -> Option<String> {
    let d = Dlg::open(parent, 30070, None);
    d.set_text(4, &tr(prompt));
    d.set_text(5, default);
    let ok = d.show_focused(5) == 1;
    let text: String = d.text(5).chars().take(max).collect();
    d.destroy();
    ok.then_some(text)
}

thread_local! {
    /// The dialogs that are up, the last opened last.
    static OPEN: std::cell::RefCell<Vec<Dialog>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The window a new dialog or box opens over (`over`).
pub enum Over {
    Frame(Frame),
    Dialog(Dialog),
}

impl WxWidget for Over {
    fn handle_ptr(&self) -> *mut wxdragon_sys::wxd_Window_t {
        match self {
            Over::Frame(f) => f.handle_ptr(),
            Over::Dialog(d) => d.handle_ptr(),
        }
    }
}

/// The dialog that is up, else the window dialogs belong to (app::frame). A dialog or box opened from a dialog must
/// belong to that dialog: opened over the main window instead, closing it can give the keyboard to the main window,
/// which takes no keys while the first dialog is up.
pub fn over() -> Over {
    let open = OPEN.with(|o| o.borrow().iter().rev().find(|d| !d.handle_ptr().is_null()).copied());
    open.map_or_else(|| Over::Frame(crate::app::frame()), Over::Dialog)
}

/// Remembered values of settings dialogs, by dialog id (and a key, for dialogs opened in two roles).
#[derive(Default)]
pub struct Memory(HashMap<(i32, &'static str), Vec<(i32, Value)>>);

impl Memory {
    pub fn get(&self, id: i32, key: &'static str) -> Option<&Vec<(i32, Value)>> {
        self.0.get(&(id, key))
    }

    pub fn put(&mut self, id: i32, key: &'static str, values: Vec<(i32, Value)>) {
        self.0.insert((id, key), values);
    }
}
