//! File, Print's page drawing (spec 24 3c and 3d, A16.5), shared by the desktop printer and PDF export (plan line
//! D9): the point size found for the page, each line placed by its baseline in runs of one font attribute, the line
//! numbers, the pictures and the interline print. It draws on a [`Canvas`]: the printer's device context on the
//! desktop, a PDF page in pdf_export. Coordinates are the canvas's own units, from the page's top left.

use std::collections::HashMap;
use std::rc::Rc;

use crate::format::{Line, Page};
use crate::print_geometry::{auto_size, baseline, interline_baseline, interline_extra, line_step, Metrics, PageFont, INTERLINE_FACE, INTERLINE_POINTS};

/// One print job: the pages to print and how to draw them.
pub struct Job {
    pub title: String,
    pub pages: Vec<Option<Rc<Page>>>,
    /// For each page and line, the line's print for interline print (braille documents only).
    pub interline: Vec<Vec<Option<String>>>,
    /// The page font (print_geometry::PageFont) and the face it prints in.
    pub page_font: PageFont,
    pub face: String,
    /// The point size to print at; None to find the largest that fits the page.
    pub size: Option<i32>,
    pub lines: usize,
    pub chars: usize,
    pub line_numbers: bool,
    /// The font the line numbers print in: the document window's face at its screen point size.
    pub number_face: String,
    pub number_size: i32,
    /// The margins in thousandths of an inch; None for a setup that never stored them.
    pub margins: Option<[i32; 4]>,
    /// The font attribute of each document position (format::text_attributes): bit 1 bold, 2 italic, 4 underline;
    /// a line is drawn in runs of one attribute, each in that font style, with the Print font only (spec 24 3c,
    /// A16.1).
    pub attributes: Vec<u8>,
    /// The document's structure and language (a tag such as "en" or "en-Brai"), which a tagged PDF holds.
    pub structure: crate::structure::Structure,
    pub language: Option<String>,
}

/// What a page is drawn on.
pub trait Canvas {
    type Font;
    /// The font `face` at `points` with the attribute bits `attr` (1 bold, 2 italic, 4 underline); None when it
    /// cannot be made.
    fn font(&mut self, face: &str, points: i32, attr: u8) -> Option<Self::Font>;
    fn set_font(&mut self, font: &Self::Font);
    /// The width of `text` in the current font, and the font's ascent, descent and external leading.
    fn full_extent(&mut self, text: &str) -> (i32, Metrics);
    /// The width of `text` in the current font.
    fn text_width(&mut self, text: &str) -> i32;
    /// Draws `text` in the current font with the top of its line at `top`.
    fn draw_text(&mut self, text: &str, x: i32, top: i32);
    /// Draws the outline of the ellipse in a box (a picture's dot), one unit wide.
    fn draw_ellipse(&mut self, x: i32, y: i32, width: i32, height: i32);
    /// For each cell of a line's text, the document element it is read in (None: in none); a canvas that keeps no
    /// structure, as the printer's, gives nothing, and its lines are then not cut by element.
    fn elements(&mut self, _line: &Line, _text: &[char]) -> Vec<Option<usize>> {
        Vec::new()
    }
    /// What is drawn from here to `end`, on a canvas that keeps structure.
    fn begin(&mut self, _part: Part) {}
    fn end(&mut self) {}
}

/// A part of a page, for a canvas that keeps the document's structure (a tagged PDF).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Text of a document element (structure::Structure); None for what is not read, such as page numbers. `top` is
    /// the line's top, and `last` marks the line's last text.
    Text { element: Option<usize>, top: i32, last: bool },
    LineNumber,
    /// The picture of the code at a document place.
    Picture(usize),
}

/// The page geometry and fonts found for a job on its first page.
pub struct Fit {
    pub size: i32,
    /// The width of "a" in the page font.
    pub char_w: i32,
    pub metrics: Metrics,
    /// The interline extra space (0 without interline print) and the line step.
    pub extra: i32,
    pub step: i32,
    pub number_w: i32,
    pub number_ascent: i32,
    pub interline_ascent: i32,
}

/// A font's width of `sample` and its metrics on the canvas.
fn metrics_of<C: Canvas>(c: &mut C, font: &C::Font, sample: &str) -> (i32, Metrics) {
    c.set_font(font);
    c.full_extent(sample)
}

/// The point size and line step for the job: its own size, or the size Auto-determine finds (sizes 1 to 48 while
/// its characters per line, measured by "a", and lines per page fit the space beside the line-number columns,
/// which are measured once in the window font; spec A16.5). `width` and `height` are the margin area's.
pub fn fit<C: Canvas>(c: &mut C, job: &Job, width: i32, height: i32) -> Fit {
    let interline = job.interline.iter().flatten().any(Option::is_some);
    let interline_font = if interline { c.font(INTERLINE_FACE, INTERLINE_POINTS, 0) } else { None };
    let interline_metrics = interline_font.map(|f| metrics_of(c, &f, "X").1);
    let extra = interline_extra(interline_metrics);
    let interline_ascent = interline_metrics.map_or(0, |m| m.ascent);
    let (number_w, number_ascent) = if job.line_numbers {
        c.font(&job.number_face, job.number_size, 0).map_or((0, 0), |nf| {
            let (w, m) = metrics_of(c, &nf, "25");
            (w, m.ascent)
        })
    } else {
        (0, 0)
    };
    let numbers = if job.line_numbers { number_w * 2 + number_w / 2 } else { 0 };
    let c = std::cell::RefCell::new(c);
    let measure = |size: i32| -> Option<Fit> {
        let mut c = c.borrow_mut();
        let font = c.font(&job.face, size, 0)?;
        let (a, metrics) = metrics_of(&mut **c, &font, "a");
        let step = line_step(metrics, extra, job.page_font);
        Some(Fit { size, char_w: a.max(1), metrics, extra, step, number_w, number_ascent, interline_ascent })
    };
    let size = match job.size {
        Some(size) => size.max(1),
        None => {
            let (chars, lines) = (job.chars as i32, job.lines as i32);
            auto_size(|s| measure(s).map(|f| (f.char_w, f.step)), width, height, numbers, chars, lines)
        }
    };
    measure(size).unwrap_or(Fit {
        size,
        char_w: 1,
        metrics: Metrics { ascent: 1, descent: 0, leading: 0 },
        extra,
        step: 1,
        number_w,
        number_ascent,
        interline_ascent,
    })
}

/// Draws page `n` (from 1) of the job with its text starting at `left` and `top` (the margin area's top left).
pub fn draw_page<C: Canvas>(c: &mut C, job: &Job, f: &Fit, left: i32, top: i32, n: usize) {
    let Some(Some(page)) = job.pages.get(n - 1) else { return };
    // The first baseline stands on the top margin: the page starts the font's ascent above it, but not above the
    // printable area (FUN_0083ccd0).
    let top = (top - f.metrics.ascent).max(0);
    // The text font in each attribute style met (bold, italic, underline: the Print font only), built once.
    let mut text_fonts: HashMap<u8, Option<C::Font>> = HashMap::new();
    let number_font = c.font(&job.number_face, job.number_size, 0);
    let interline_font = c.font(INTERLINE_FACE, INTERLINE_POINTS, 0);
    // Line numbers: one column at the left edge, the text moved right by the width of "25" and a half, and one
    // column after the text block (spec 24, 3d).
    let text_x = if job.line_numbers { left + f.number_w + f.number_w / 2 } else { left };
    let right_numbers = text_x + job.chars as i32 * f.char_w + f.number_w / 2;
    for (i, line) in page.lines.iter().enumerate().take(job.lines) {
        // Text is placed by its baseline (spec A16.5): the page font's ascent below the line's top, with the
        // interline extra space and a tenth of it above it.
        let base = baseline(top, f.metrics, f.extra, f.step, i as i32);
        if job.line_numbers {
            if let Some(font) = &number_font {
                c.set_font(font);
            }
            let number = (i + 1).to_string();
            c.begin(Part::LineNumber);
            c.draw_text(&number, left, base - f.number_ascent);
            c.draw_text(&number, right_numbers, base - f.number_ascent);
            c.end();
        }
        let text: Vec<char> = line.text.trim_end().chars().collect();
        let elements = c.elements(line, &text);
        // The interline print above its braille, in the extra space, from the line's first cell.
        if let Some(Some(print)) = job.interline.get(n - 1).and_then(|l| l.get(i)) {
            if let Some(font) = &interline_font {
                c.set_font(font);
            }
            let top = interline_baseline(base, f.metrics, f.extra) - f.interline_ascent;
            c.begin(Part::Text { element: elements.iter().flatten().next().copied(), top, last: true });
            c.draw_text(print, text_x, top);
            c.end();
        }
        if !line.text.trim().is_empty() {
            // The line in runs of one font attribute, each drawn in its style where the one before ended (spec 24 3c).
            let attr_of = |k: usize| {
                let attr = line.sources.get(k).and_then(|s| job.attributes.get(s).copied()).unwrap_or(0);
                job.page_font.run_attribute(attr)
            };
            let element_of = |k: usize| elements.get(k).copied().flatten();
            let (mut x, mut k) = (text_x, 0);
            while k < text.len() {
                let (attr, element) = (attr_of(k), element_of(k));
                let mut e = k + 1;
                while e < text.len() && attr_of(e) == attr && element_of(e) == element {
                    e += 1;
                }
                let run: String = text[k..e].iter().collect();
                if let Some(font) = text_fonts.entry(attr).or_insert_with(|| c.font(&job.face, f.size, attr)) {
                    c.set_font(font);
                }
                c.begin(Part::Text { element, top: base - f.metrics.ascent, last: e == text.len() });
                c.draw_text(&run, x, base - f.metrics.ascent);
                c.end();
                x += c.text_width(&run);
                k = e;
            }
        }
        // A picture, drawn once from its first line (spec 39 section 6: printing draws the dots as the screen does).
        if let Some((place, picture)) = &line.graphic {
            if i == 0 || page.lines[i - 1].graphic.as_ref().map_or(true, |(q, _)| q != place) {
                let y0 = base - f.metrics.ascent;
                c.begin(Part::Picture(*place));
                match picture.as_ref() {
                    crate::picture::Picture::Dots(p) => {
                        let d = crate::picture::dot_layout(p, f.step, job.chars as i32 * f.char_w);
                        for &(l, t, r, b) in &d.boxes {
                            c.draw_ellipse(text_x + d.x + l, y0 + t, r - l, b - t);
                        }
                    }
                    // Letter graphics: each row's bottom two lines below the last (INFERENCE, as the window draws them).
                    crate::picture::Picture::Letters(rows) => {
                        if let Some(font) = text_fonts.entry(0).or_insert_with(|| c.font(&job.face, f.size, 0)) {
                            c.set_font(font);
                        }
                        for (k, row) in rows.iter().enumerate() {
                            c.draw_text(row, text_x, y0 + (2 * k as i32 + 1) * f.step);
                        }
                    }
                }
                c.end();
            }
        }
    }
}
