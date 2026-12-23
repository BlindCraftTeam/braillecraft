//! The faces Save As PDF draws with (bc_core::pdf_export, plan line D9): the computer's installed fonts (its font
//! folders and its font service) and the program's own in its fonts folder (the braille fonts, and the Liberation
//! families in fonts/print that stand in for Courier New, Times New Roman and Arial where they are not installed),
//! found by craft-font-catalog once, at the first PDF.

use std::sync::OnceLock;

use craft_font_catalog::{Catalog, FontEnv};

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let catalog = Catalog::new(FontEnv::from_process());
        if let Some(dir) = crate::resource_dir("fonts", "../../ui/fonts", "encodings.json") {
            catalog.set_app_dirs(vec![dir.join("print"), dir]);
        }
        catalog
    })
}
