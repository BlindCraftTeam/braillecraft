//! Text recognition of scanned PDF pages (plan line D10, as pdfcraft does it): a page is drawn by craft-pdf's
//! rasterizer and read by the ocrs engine (vendor/pdfcraft-ocr), and its words come back with their boxes in the PDF
//! import's page space (bc_core::pdf_import: the media box moved to (0, 0), turned by the page's rotation, y up),
//! each line's words as tall as the line's characters would be. The ocrs models read the Latin alphabet without
//! accents.

pub mod page_image;
pub mod picture;

use std::path::Path;
use std::sync::Arc;

pub use pdfcraft_ocr::Ocr;

/// The model files, in the program's models folder (and the web build's).
pub const DETECTION_MODEL: &str = pdfcraft_ocr::DETECTION_MODEL;
pub const RECOGNITION_MODEL: &str = pdfcraft_ocr::RECOGNITION_MODEL;

/// The resolution a page is drawn at for recognition: the ocrs models are tuned on pages at about 300 dots to the
/// inch (pdfcraft's default), and a scan is rarely finer.
pub const DPI: f64 = 300.0;

/// A font's em over the ink of a line with ascenders and descenders (about 0.9 em in a Latin text face; Times and
/// Arial 0.89 and 0.93): the factor a recognised line's height is grown by to stand for its characters' font size.
const EM_OVER_INK: f64 = 1.1;

/// A recognised word and its box [x0, y0, x1, y1] in the import's page space, in points.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Word {
    pub text: String,
    pub rect: [f64; 4],
}

/// Loads the models from the contents of their two files, checked against the SHA-256 of the published files.
pub fn load(detection: Vec<u8>, recognition: Vec<u8>) -> Result<Ocr, String> {
    Ocr::from_bytes(detection, recognition).map_err(|e| e.to_string())
}

/// Loads the models from a folder holding the two files.
pub fn load_dir(dir: &Path) -> Result<Ocr, String> {
    let models = pdfcraft_ocr::Models::in_dir(dir).ok_or_else(|| pdfcraft_ocr::OcrError::NoModels.to_string())?;
    let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    load(read(&models.detection)?, read(&models.recognition)?)
}

/// The PDF, opened for drawing its pages.
pub fn open(bytes: &[u8]) -> Result<craft_pdf::syntax::Pdf, String> {
    craft_pdf::open_slice(bytes, None).map_err(|e| format!("the pages could not be drawn ({e})."))
}

/// The words recognised on page `index` (0-based). Each line's words take the line's ink, from its highest top to its
/// lowest bottom, grown by EM_OVER_INK about its middle: a recognised box holds the word's ink, a PDF character's box
/// its font's em, and the import's layout analysis finds lines and paragraphs by fractions of the character height.
pub fn read_page(pdf: &craft_pdf::syntax::Pdf, index: usize, ocr: &Ocr) -> Result<Vec<Word>, String> {
    use craft_pdf::raster;
    use craft_pdf::syntax::page::Rotation;
    let page = pdf.pages().get(index).ok_or("the page is missing")?;
    let (w, h) = page.render_dimensions();
    // Drawn at DPI, or smaller where that would pass the rasterizer's side limit.
    let longest = f64::from(w.max(h)).max(1.0);
    let scale = (DPI / 72.0).min(f64::from(raster::MAX_SIDE) / longest) as f32;
    let options = raster::Options { scale: [scale, scale], background: [255, 255, 255, 255], ..Default::default() };
    let image = raster::render(page, &raster::RenderCache::new(), &Default::default(), &options).map_err(|e| e.to_string())?;
    let lines = ocr.recognize(image.bytes(), image.width, image.height).map_err(|e| e.to_string())?;
    // The import's page: the media box, turned. The drawn page is the crop box: for an unturned page it is placed
    // where it lies in the media box; a turned page is taken as drawn over its whole media box.
    let media = page.media_box();
    let (dx, top) = match page.rotation() {
        Rotation::None => {
            let crop = page.intersected_crop_box();
            (crop.x0 - media.x0, crop.y1 - media.y0)
        }
        Rotation::Horizontal | Rotation::FlippedHorizontal => (0.0, media.x1 - media.x0),
        Rotation::Flipped => (0.0, media.y1 - media.y0),
    };
    let s = f64::from(scale);
    let mut words = Vec::new();
    for line in lines {
        // A sign or two alone on a line is a piece of a picture, not text.
        let shown: Vec<char> = line.words.iter().flat_map(|w| w.text.chars()).collect();
        if shown.len() < 3 && !shown.iter().any(|c| c.is_alphanumeric()) {
            continue;
        }
        let ink_top = line.words.iter().map(|w| f64::from(w.rect[1])).fold(f64::INFINITY, f64::min);
        let ink_bottom = line.words.iter().map(|w| f64::from(w.rect[3])).fold(f64::NEG_INFINITY, f64::max);
        let grow = (ink_bottom - ink_top) * (EM_OVER_INK - 1.0) / 2.0;
        let (y0, y1) = (top - (ink_bottom + grow) / s, top - (ink_top - grow) / s);
        for word in line.words {
            let [l, _, r, _] = word.rect.map(f64::from);
            words.push(Word { text: word.text, rect: [dx + l / s, y0, dx + r / s, y1] });
        }
    }
    Ok(words)
}

/// A page reader for bc_core::pdf_import::import_with: the PDF opened and the engine loaded at the first page asked
/// for (`engine` is called only then), an error of either said for every page.
pub fn reader<'a>(bytes: &'a [u8], engine: impl Fn() -> Result<Arc<Ocr>, String> + 'a) -> impl FnMut(usize) -> Result<Vec<(String, [f64; 4])>, String> + 'a {
    let mut ready: Option<Result<(craft_pdf::syntax::Pdf, Arc<Ocr>), String>> = None;
    move |index| {
        let got = ready.get_or_insert_with(|| Ok((open(bytes)?, engine()?)));
        match got {
            Ok((pdf, ocr)) => Ok(read_page(pdf, index, ocr)?.into_iter().map(|w| (w.text, w.rect)).collect()),
            Err(e) => Err(e.clone()),
        }
    }
}
