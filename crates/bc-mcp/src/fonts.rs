//! The faces the export tool's PDF and braille Word files are drawn with (bc_core::pdf_export, plan line D9): the
//! computer's installed fonts and the program's own fonts folder beside it (the braille fonts, and the Liberation
//! families in fonts/print that stand in for Courier New where it is not installed), found by craft-font-catalog
//! once, at the first such export.

use std::sync::OnceLock;

use craft_font_catalog::{Catalog, FontEnv};

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let catalog = Catalog::new(FontEnv::from_process());
        if let Some(dir) = bc_core::paths::resource_dir("fonts", "ui/fonts", "encodings.json") {
            catalog.set_app_dirs(vec![dir.join("print"), dir]);
        }
        catalog
    })
}
