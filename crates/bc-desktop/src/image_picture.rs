//! Layout, Picture, Add with an ordinary image (BrailleCraft's own, plan line D18): the dialog that turns the image into
//! a picture of dots (bc_core::picture::Drawing), with a preview of the dots as they change.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use bc_core::picture::{Drawing, GdPicture, Resolution, NO_DOTS, WORDS_LEFT_OUT};
use wxdragon::prelude::*;

const RESOLUTION: i32 = 7;
const WIDTH: i32 = 9;
const PERCENT: i32 = 11;
const REVERSE: i32 = 12;
const SIZE: i32 = 13;
const PREVIEW: i32 = 15;
const WORDS: i32 = 16;

/// The image with what the dialog's fields say of it.
struct State {
    grey: Vec<u8>,
    width: usize,
    height: usize,
    /// The braille page (cells and lines) the picture stays within.
    page: (usize, usize),
    resolutions: Vec<Resolution>,
    drawing: RefCell<Option<Drawing>>,
    /// The percent was typed, so a new size keeps it.
    typed: Cell<bool>,
    /// The program is filling the fields, so what they report is no change of the user's.
    filling: Cell<bool>,
}

fn choice(d: &crate::dlg::Dlg) -> Option<Choice> {
    d.win(RESOLUTION).and_then(|w| w.as_widget::<Choice>())
}

fn reversed(d: &crate::dlg::Dlg) -> bool {
    d.checked(REVERSE)
}

/// The percent in the field, when it is one.
fn percent(d: &crate::dlg::Dlg) -> Option<u8> {
    d.number(PERCENT).filter(|n| (1..=100).contains(n)).map(|n| n as u8)
}

/// The image made into dots again at the resolution and width of the fields.
fn redraw(d: &crate::dlg::Dlg, s: &State) {
    let res = choice(d).and_then(|c| c.get_selection()).and_then(|i| s.resolutions.get(i as usize).copied());
    let cells = d.number(WIDTH).filter(|&n| n >= 1 && n <= s.page.0 as i64);
    let (Some(res), Some(cells)) = (res, cells) else { return };
    *s.drawing.borrow_mut() = Drawing::new(&s.grey, s.width, s.height, res, cells as usize, s.page.1);
    if !s.typed.get() {
        suggest(d, s, None);
    }
    show(d, s);
}

/// Fills in the percent that suits the image (with `reverse`, when it is given, else as the image suggests).
fn suggest(d: &crate::dlg::Dlg, s: &State, reverse: Option<bool>) {
    let Some((t, r)) = s.drawing.borrow().as_ref().map(|g| reverse.map_or_else(|| g.suggested(), |r| (g.threshold(r), r))) else { return };
    s.filling.set(true);
    d.set_text(PERCENT, &t.to_string());
    d.set_checked(REVERSE, r);
    s.filling.set(false);
}

/// The size line and the preview.
fn show(d: &crate::dlg::Dlg, s: &State) {
    let drawing = s.drawing.borrow();
    let (Some(g), Some(t)) = (drawing.as_ref(), percent(d)) else { return };
    let size = g.summary(t, reversed(d));
    d.set_text(SIZE, &size);
    let Some(field) = d.win(PREVIEW).and_then(|w| w.as_widget::<TextCtrl>()) else { return };
    let rows = g.picture(t, reversed(d)).preview();
    fit(&field, rows.lines().next().unwrap_or_default(), rows.lines().count() as i32);
    field.set_value(&rows);
    // The size line takes no focus, so the preview says it to a screen reader.
    // On Linux the label before it is said as well.
    let name = if cfg!(target_os = "linux") { size } else { bc_core::tr!("Preview, {size}", size) };
    crate::speech::set_name(&field, &name);
}

/// Gives the preview the largest font from 14 to 4 points that shows all of the picture's width and height.
fn fit(field: &TextCtrl, row: &str, rows: i32) {
    let room = field.get_client_size();
    for points in (4..=14).rev() {
        if let Some(font) = Font::builder().with_point_size(points).with_family(FontFamily::Teletype).build() {
            field.set_font(&font);
        }
        let cell = field.get_text_extent(row);
        // The field keeps a few pixels of its own at each side.
        if cell.width + 12 <= room.width && cell.height * rows + 8 <= room.height {
            break;
        }
    }
}

/// The picture made of the image `bytes`, for a braille page of `page` cells and lines and the embosser setup `setup`; None when the image cannot be
/// read (a message says why) or the dialog is cancelled.
pub fn dialog(bytes: &[u8], page: (u32, u32), setup: &str) -> Option<GdPicture> {
    let (grey, width, height) = match bc_ocr::picture::greys(bytes) {
        Ok(g) => g,
        Err(e) => {
            crate::commands::message(&e);
            return None;
        }
    };
    let resolutions = crate::embosser::picture_caps(setup).usable();
    let state = Rc::new(State {
        grey,
        width,
        height,
        page: (page.0.max(1) as usize, page.1.max(1) as usize),
        resolutions,
        drawing: RefCell::new(None),
        typed: Cell::new(false),
        filling: Cell::new(false),
    });
    let d = Rc::new(crate::dlg::Dlg::open_xrc(&crate::dlg::over(), 2501));
    if let Some(c) = choice(&d) {
        for r in &state.resolutions {
            c.append(&format!("{} mm", r.millimetres()));
        }
        c.set_selection(0);
        crate::speech::set_name(&c, &bc_core::tr!("Dot resolution"));
    }
    for (cid, name) in [(WIDTH, bc_core::mark!("Width in cells")), (PERCENT, bc_core::mark!("Raise dots darker than (percent)"))] {
        if let Some(t) = d.win(cid).and_then(|w| w.as_widget::<TextCtrl>()) {
            crate::speech::set_name(&t, &bc_core::ui_text::tr(name));
        }
    }
    state.filling.set(true);
    d.set_text(WIDTH, &state.page.0.to_string());
    state.filling.set(false);
    if bc_core::picture::svg_has_words(bytes) {
        d.set_text(WORDS, &bc_core::ui_text::tr(WORDS_LEFT_OUT));
    } else {
        d.hide(WORDS);
    }
    d.dialog.fit();
    d.dialog.centre();
    redraw(&d, &state);
    {
        let (d2, s) = (d.clone(), state.clone());
        d.on_select(RESOLUTION, move || redraw(&d2, &s));
        let (d2, s) = (d.clone(), state.clone());
        d.on_check(REVERSE, move || {
            if s.filling.get() {
                return;
            }
            if !s.typed.get() {
                suggest(&d2, &s, Some(reversed(&d2)));
            }
            show(&d2, &s);
        });
        for (cid, new_percent) in [(WIDTH, false), (PERCENT, true)] {
            let (d2, s) = (d.clone(), state.clone());
            if let Some(t) = d.win(cid).and_then(|w| w.as_widget::<TextCtrl>()) {
                t.on_text_updated(move |_| {
                    if s.filling.get() {
                        return;
                    }
                    if new_percent {
                        s.typed.set(true);
                        show(&d2, &s);
                    } else {
                        redraw(&d2, &s);
                    }
                });
            }
        }
        let s = state.clone();
        let ok = d.check_on_ok(move |d| {
            if !d.number(WIDTH).is_some_and(|n| n >= 1 && n <= s.page.0 as i64) {
                return Some((WIDTH, bc_core::tr!("The width must be a number from 1 to {}.", s.page.0)));
            }
            let Some(t) = percent(d) else { return Some((PERCENT, bc_core::mark!("The percent must be a number from 1 to 100.").into())) };
            let none = s.drawing.borrow().as_ref().map_or(true, |g| !g.has_dots(t, reversed(d)));
            none.then(|| (PERCENT, NO_DOTS.to_string()))
        });
        // Enter in the preview, which takes no text, is OK as in the other fields; the toolkit keeps it from the dialog.
        if let Some(t) = d.win(PREVIEW).and_then(|w| w.as_widget::<TextCtrl>()) {
            t.on_key_down(move |e| {
                if let WindowEventData::Keyboard(k) = &e {
                    match k.get_key_code() {
                        Some(13 | 370) => ok(),
                        _ => k.event.skip(true),
                    }
                }
            });
        }
    }
    if let Some(c) = choice(&d) {
        c.set_focus();
    }
    let ok = d.show() == 1;
    let made = state.drawing.borrow().as_ref().and_then(|g| Some(g.picture(percent(&d)?, reversed(&d))));
    d.dialog.destroy();
    made.filter(|_| ok)
}
