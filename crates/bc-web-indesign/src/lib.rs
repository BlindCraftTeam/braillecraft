//! InDesign files (.indd, .indt) for the web build (plan line D13): indd-utils as its own WebAssembly module, so the
//! core every visitor downloads does not carry the converter. The page loads it only for such a file, and hands the
//! IDML it gives to the core's import (bc_web::import_idml), which reads .idml files itself.

use wasm_bindgen::prelude::*;

/// The IDML package of an InDesign file.
#[wasm_bindgen]
pub fn indd_to_idml(bytes: &[u8]) -> Result<Vec<u8>, JsError> {
    indd::convert(bytes, "document.indd").map(|c| c.idml).map_err(|e| JsError::new(&e.to_string()))
}
