//! Text recognition of scanned PDF pages for the web build (plan line D10), and a document's pages drawn as pictures
//! (Save As PNG, plan line D24): bc-ocr as its own WebAssembly module,
//! so the core every visitor downloads does not carry the page renderer and the neural network. The page loads it,
//! with the two model files, only when a PDF it opens has scanned pages (bc_web::pdf_scanned_pages), reads each such
//! page here, and hands the words to the core's import (bc_web::import_pdf).

use std::cell::RefCell;

use wasm_bindgen::prelude::*;

thread_local! {
    static OCR: RefCell<Option<bc_ocr::Ocr>> = const { RefCell::new(None) };
}

fn error(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

/// Loads the models from the contents of their two files (checked against the published files' SHA-256); kept for
/// the session.
#[wasm_bindgen]
pub fn load(detection: Vec<u8>, recognition: Vec<u8>) -> Result<(), JsError> {
    let ocr = bc_ocr::load(detection, recognition).map_err(error)?;
    OCR.with(|o| *o.borrow_mut() = Some(ocr));
    Ok(())
}

/// The PDF of a picture file (PNG, JPEG, TIFF, GIF, BMP), a page for each picture, which goes the way of a scanned PDF
/// (plan line D14).
#[wasm_bindgen]
pub fn picture_to_pdf(bytes: &[u8]) -> Result<Vec<u8>, JsError> {
    bc_ocr::picture::to_pdf(bytes).map_err(error)
}

/// The words recognised on page `index` (0-based) of a PDF, as JSON: [[text, [x0, y0, x1, y1]], ...] in the PDF
/// import's page space.
#[wasm_bindgen]
pub fn read_page(bytes: &[u8], index: usize) -> Result<String, JsError> {
    OCR.with(|o| {
        let o = o.borrow();
        let ocr = o.as_ref().ok_or_else(|| error("the text recognition models are not loaded"))?;
        let pdf = bc_ocr::open(bytes).map_err(error)?;
        let words: Vec<(String, [f64; 4])> = bc_ocr::read_page(&pdf, index, ocr).map_err(error)?.into_iter().map(|w| (w.text, w.rect)).collect();
        serde_json::to_string(&words).map_err(error)
    })
}

/// How many pages a PDF has.
#[wasm_bindgen]
pub fn page_count(bytes: &[u8]) -> Result<usize, JsError> {
    Ok(bc_ocr::open(bytes).map_err(error)?.pages().len())
}

/// Page `index` (0-based) of a PDF as a PNG file (Save As PNG, plan line D24).
#[wasm_bindgen]
pub fn page_png(bytes: &[u8], index: usize) -> Result<Vec<u8>, JsError> {
    bc_ocr::page_image::png(&bc_ocr::open(bytes).map_err(error)?, index).map_err(error)
}
