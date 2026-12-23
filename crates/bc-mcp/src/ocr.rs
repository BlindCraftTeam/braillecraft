//! Text recognition for the import tools' PDFs (bc_core::pdf_import::ocr, plan line D10): the ocrs models from the
//! models folder beside the program (or target/ocr-models in the build tree), loaded at the first scanned page and
//! kept.

use std::sync::{Arc, OnceLock};

pub fn engine() -> Result<Arc<bc_ocr::Ocr>, String> {
    static ENGINE: OnceLock<Result<Arc<bc_ocr::Ocr>, String>> = OnceLock::new();
    ENGINE
        .get_or_init(|| match bc_core::paths::resource_dir("models", "target/ocr-models", bc_ocr::DETECTION_MODEL) {
            Some(dir) => bc_ocr::load_dir(&dir).map(Arc::new),
            None => Err("its model files are not installed with BrailleCraft (reinstall BrailleCraft).".into()),
        })
        .clone()
}
