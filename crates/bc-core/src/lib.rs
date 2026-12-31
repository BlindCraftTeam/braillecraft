//! BrailleCraft core.
//!
//! Everything that is not user interface lives here: the document model, translation through the BrailleCraft
//! engine, document templates, braille page formatting, import and export, and the embosser job layer. The
//! desktop shell and the web build both call into this crate.

pub mod autosave;
pub mod bbx;
pub mod cmdline;
pub mod command_table;
pub mod cosmo;
pub mod crash;
pub mod codepages;
pub mod doctext;
pub mod doc_import;
pub mod docx;
pub mod docx_braille;
pub mod docx_export;
pub mod ebraille;
pub mod ebraille_form;
pub mod ebraille_import;
pub mod word;
mod word_pages;
pub mod wp_import;
pub mod xml_import;
pub mod braide;
pub mod edit_rules;
pub mod editor;
pub mod dxfile;
pub mod emboss;
pub mod emboss_banner;
pub mod emboss_braillo;
pub mod emboss_ink;
pub mod emboss_net;
pub mod emboss_out;
pub mod emboss_p55;
pub mod emboss_setup;
pub mod emboss_sheet;
pub mod embossers;
pub mod engine;
pub mod epub;
pub mod sheets;
pub mod slides;
pub mod idml;
pub mod filekind;
pub mod find;
pub mod flow_export;
pub mod font_list;
pub mod format;
pub mod fview;
pub mod help_map;
pub mod han_marks;
pub mod hanja;
pub mod hyphen;
pub mod html_export;
pub mod hwp;
pub mod pef;
pub mod pdf_import;
pub mod picture;
pub mod pimbri;
pub mod pre_ueb;
pub mod ink;
pub mod japanese;
pub mod import_chain;
pub mod internal;
pub mod lbf;
pub mod markdown;
pub mod latex;
pub mod mathml;
pub mod mobi;
pub mod music;
pub mod fb2;
pub mod scribus;
pub mod xmldoc;
pub mod rst;
pub mod asciidoc;
pub mod mavis;
pub mod memory;
pub mod paths;
pub mod menu_codes;
pub mod number_field;
pub mod page_numbering;
pub mod page_draw;
pub mod pdf_export;
pub mod print_geometry;
pub mod printer_setup;
pub mod range;
mod eq_field;
mod mtef;
mod rtf_lists;
mod rtf_math;
mod rtf_notes;
mod list_css;
pub mod rule_script;
pub mod sgml;
mod sign_fonts;
pub mod sixkey;
pub mod spelling;
pub mod status;
pub mod structure;
pub mod style_apply;
pub mod style_level;
pub mod table_cmd;
pub mod table_list;
pub mod templates;
pub mod toc;
pub mod translated_line;
pub mod ui_text;
pub mod undo;
pub mod unimap;
pub mod web_page;

/// The two kinds of document. A print document holds ink text; a braille document holds braille cells.
/// The kind decides which translation direction applies and how some codes are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    Print,
    Braille,
}

impl DocumentKind {
    /// The kind a translation produces from this kind.
    pub fn translated(self) -> DocumentKind {
        match self {
            DocumentKind::Print => DocumentKind::Braille,
            DocumentKind::Braille => DocumentKind::Print,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translation_flips_the_document_kind() {
        assert_eq!(DocumentKind::Print.translated(), DocumentKind::Braille);
        assert_eq!(DocumentKind::Braille.translated(), DocumentKind::Print);
    }
}
