//! The help map: the help page for a menu command, a dialog, a language and an embosser model (spec 38). Pages are
//! paths under the help folder (help/ in the source tree, beside the program when installed), with "/" between
//! folders. The contents and index files (help/contents.hhc, help/index.hhk) are read with `sitemap`.
//!
//! Commands that share a page share it as their menu does: the items of the margin, runover, math, picture,
//! translation table region, learning table and hyphen table submenus all open their submenu's page; a menu heading
//! opens its menu's page. A command id with no page opens the home page.

use crate::command_table::COMMANDS;

/// The page the help opens on: Help, Help Topics, and any help asked for where no page is set.
pub const HOME: &str = "welcome.htm";
/// The contents, the index and the project file of the help folder.
pub const CONTENTS: &str = "contents.hhc";
pub const INDEX: &str = "index.hhk";
/// The what's-new page, written for each release (Help, New in BrailleCraft).
pub const WHATS_NEW: &str = "menus/help/whats-new.htm";

/// File, the recent documents (recent.rs FIRST_ID on, five items).
const RECENT: (i32, i32) = (1116, 1120);
/// View, the open documents (menu.rs DOCUMENT_BASE on).
const OPEN_DOCUMENTS: (i32, i32) = (6100, 6999);
/// Document, Translation Tables, the language items (menu.rs LANGUAGE_BASE, entry number added).
pub const LANGUAGES: (i32, i32) = (9000, 9497);
/// Document, Learning Tables, the course items (menu.rs COURSE_BASE on).
const COURSES: (i32, i32) = (9500, 9999);
/// Macro, the heading (3000) and the registered macros (3001 to 3099, macros.rs FIRST_ID and LAST_ID): one page, as
/// the Macro menu has one page in the help this map follows (B08 1.2, macro_menu).
const MACROS: (i32, i32) = (3000, 3099);
/// The page of the Macro menu.
pub const MACRO_PAGE: &str = "menus/macro/index.htm";

/// The page of each menu command and menu heading, by command id.
pub const COMMAND_PAGES: &[(i32, &str)] = &[
    (1100, "menus/file/index.htm"),
    (1101, "menus/file/new.htm"),
    (1102, "menus/file/open.htm"),
    (1103, "menus/file/close.htm"),
    (1105, "menus/file/save.htm"),
    (1106, "menus/file/save-as.htm"),
    (1107, "menus/file/save-ebraille.htm"),
    (1109, "menus/file/translate.htm"),
    (1111, "menus/file/print.htm"),
    (1112, "menus/file/emboss.htm"),
    (1114, "menus/file/exit.htm"),
    (1200, "menus/edit/index.htm"),
    (1201, "menus/edit/undo.htm"),
    (1202, "menus/edit/redo.htm"),
    (1203, "menus/edit/cut.htm"),
    (1204, "menus/edit/copy.htm"),
    (1205, "menus/edit/paste.htm"),
    (1206, "menus/edit/clear.htm"),
    (1207, "menus/edit/select-all.htm"),
    (1209, "menus/edit/highlight.htm"),
    (1211, "menus/edit/change-case.htm"),
    (1213, "menus/edit/insert-file.htm"),
    (1215, "menus/edit/goto.htm"),
    (1216, "menus/edit/find.htm"),
    (1217, "menus/edit/find-again.htm"),
    (1218, "menus/edit/replace.htm"),
    (1220, "menus/edit/spell-check.htm"),
    (1221, "menus/edit/find-misspelling.htm"),
    (1300, "menus/view/index.htm"),
    (1301, "menus/view/full-page.htm"),
    (1303, "menus/view/print-font.htm"),
    (1304, "menus/view/braille-font.htm"),
    (1305, "menus/view/simbraille-font.htm"),
    (1307, "menus/view/six-key-entry.htm"),
    (1309, "menus/view/codes.htm"),
    (1310, "menus/view/translated-line.htm"),
    (1400, "menus/layout/index.htm"),
    (1401, "menus/layout/apply-style.htm"),
    (1402, "menus/layout/apply-last-style.htm"),
    (1403, "menus/layout/style-level.htm"),
    (1404, "menus/layout/style-level.htm"),
    (1406, "menus/layout/join-styles.htm"),
    (1407, "menus/layout/join-lines.htm"),
    (1409, "menus/layout/set-page-number.htm"),
    (1410, "menus/layout/header.htm"),
    (1411, "menus/layout/footer.htm"),
    (1413, "menus/layout/generate-table-of-contents.htm"),
    (1416, "menus/layout/code-list.htm"),
    (1500, "menus/table/index.htm"),
    (1501, "menus/table/create.htm"),
    (1503, "menus/table/table-properties.htm"),
    (1700, "menus/layout/translation-codes.htm"),
    (1701, "menus/layout/grade-0.htm"),
    (1702, "menus/layout/grade-1.htm"),
    (1703, "menus/layout/grade-2.htm"),
    (1704, "menus/layout/cbc.htm"),
    (1705, "menus/layout/spanish-text.htm"),
    (1706, "menus/layout/lifg-text.htm"),
    (1800, "menus/layout/character-codes.htm"),
    (1801, "menus/layout/letter-sign.htm"),
    (1802, "menus/layout/termination-sign.htm"),
    (1803, "menus/layout/hard-space.htm"),
    (1804, "menus/layout/group.htm"),
    (1900, "menus/layout/line-codes.htm"),
    (1901, "menus/layout/new-line.htm"),
    (1902, "menus/layout/skip-line.htm"),
    (1903, "menus/layout/suppress-skipped-line.htm"),
    (1904, "menus/layout/centering.htm"),
    (1905, "menus/layout/flush-right.htm"),
    (1906, "menus/layout/flush-right-w-leader.htm"),
    (1907, "menus/layout/tab-to-runover-point.htm"),
    (1908, "menus/layout/single-spacing.htm"),
    (1909, "menus/layout/double-spacing.htm"),
    (1910, "menus/layout/new-paragraph.htm"),
    (2000, "menus/layout/left-margin.htm"),
    (2001, "menus/layout/left-margin.htm"),
    (2002, "menus/layout/left-margin.htm"),
    (2003, "menus/layout/left-margin.htm"),
    (2004, "menus/layout/left-margin.htm"),
    (2005, "menus/layout/left-margin.htm"),
    (2006, "menus/layout/left-margin.htm"),
    (2007, "menus/layout/left-margin.htm"),
    (2008, "menus/layout/left-margin.htm"),
    (2009, "menus/layout/left-margin.htm"),
    (2100, "menus/layout/right-margin.htm"),
    (2101, "menus/layout/right-margin.htm"),
    (2102, "menus/layout/right-margin.htm"),
    (2103, "menus/layout/right-margin.htm"),
    (2104, "menus/layout/right-margin.htm"),
    (2105, "menus/layout/right-margin.htm"),
    (2200, "menus/layout/runover-offset.htm"),
    (2201, "menus/layout/runover-offset.htm"),
    (2202, "menus/layout/runover-offset.htm"),
    (2203, "menus/layout/runover-offset.htm"),
    (2204, "menus/layout/runover-offset.htm"),
    (2205, "menus/layout/runover-offset.htm"),
    (2206, "menus/layout/runover-offset.htm"),
    (2207, "menus/layout/runover-offset.htm"),
    (2208, "menus/layout/runover-offset.htm"),
    (2209, "menus/layout/runover-offset.htm"),
    (2300, "menus/layout/math-codes.htm"),
    (2301, "menus/layout/math-codes.htm"),
    (2302, "menus/layout/math-codes.htm"),
    (2304, "menus/layout/math-codes.htm"),
    (2305, "menus/layout/math-codes.htm"),
    (2306, "menus/layout/math-codes.htm"),
    (2307, "menus/layout/math-codes.htm"),
    (2308, "menus/layout/math-codes.htm"),
    (2310, "menus/layout/math-codes.htm"),
    (2311, "menus/layout/math-codes.htm"),
    (2312, "menus/layout/math-codes.htm"),
    (2314, "menus/layout/math-codes.htm"),
    (2315, "menus/layout/math-codes.htm"),
    (2316, "menus/layout/math-codes.htm"),
    (2317, "menus/layout/math-codes.htm"),
    (2318, "menus/layout/math-codes.htm"),
    (2319, "menus/layout/math-codes.htm"),
    (2320, "menus/layout/math-codes.htm"),
    (2321, "menus/layout/math-codes.htm"),
    (2323, "menus/layout/math-codes.htm"),
    (2324, "menus/layout/math-codes.htm"),
    (2325, "menus/layout/math-codes.htm"),
    (2326, "menus/layout/math-codes.htm"),
    (2327, "menus/layout/math-codes.htm"),
    (2400, "menus/layout/page-codes.htm"),
    (2401, "menus/layout/new-page.htm"),
    (2402, "menus/layout/new-reference-page.htm"),
    (2403, "menus/layout/block-protect.htm"),
    (2404, "menus/layout/vertical-centering.htm"),
    (2500, "menus/layout/picture.htm"),
    (2501, "menus/layout/picture.htm"),
    (2503, "menus/layout/picture.htm"),
    (2504, "menus/layout/picture.htm"),
    (2505, "menus/layout/picture.htm"),
    (2507, "menus/layout/picture.htm"),
    (2508, "menus/layout/picture.htm"),
    (2509, "menus/layout/picture.htm"),
    (2510, "menus/layout/picture.htm"),
    (2511, "menus/layout/picture.htm"),
    (2600, "menus/document/index.htm"),
    (2601, "menus/document/embosser-setup.htm"),
    (2602, "menus/document/printer-setup.htm"),
    (2604, "menus/document/page-numbering.htm"),
    (2606, "menus/document/ebraille-metadata.htm"),
    (2608, "menus/document/add-style.htm"),
    (2609, "menus/document/modify-style.htm"),
    (2610, "menus/document/delete-style.htm"),
    (2612, "menus/document/create-template.htm"),
    (2613, "menus/document/delete-template.htm"),
    (2700, "menus/document/translation-tables.htm"),
    (2701, "menus/document/translation-tables.htm"),
    (2702, "menus/document/translation-tables.htm"),
    (2703, "menus/document/translation-tables.htm"),
    (2704, "menus/document/translation-tables.htm"),
    (2705, "menus/document/translation-tables.htm"),
    (2706, "menus/document/translation-tables.htm"),
    (2800, "menus/document/learning-tables.htm"),
    (2801, "menus/document/learning-tables.htm"),
    (2802, "menus/document/learning-tables.htm"),
    (2900, "menus/document/hyphen-table.htm"),
    (2901, "menus/document/hyphen-table.htm"),
    (2902, "menus/document/hyphen-table.htm"),
    (2903, "menus/document/hyphen-table.htm"),
    (2904, "menus/document/hyphen-table.htm"),
    (2905, "menus/document/hyphen-table.htm"),
    (3100, "menus/global/index.htm"),
    (3101, "menus/global/embosser-setup.htm"),
    (3102, "menus/global/printer-setup.htm"),
    (3104, "menus/global/file-locations.htm"),
    (3105, "menus/global/default-views.htm"),
    (3106, "menus/global/internationalization.htm"),
    (3107, "menus/global/fonts.htm"),
    (3108, "menus/global/view-preferences.htm"),
    (3109, "menus/global/shortcut-preferences.htm"),
    (3110, "menus/global/python-options.htm"),
    (3111, "menus/global/notification-settings.htm"),
    (3113, "menus/global/import-options.htm"),
    (3114, "menus/global/wordperfect-importer.htm"),
    (3115, "menus/global/word-importer.htm"),
    (3116, "menus/global/pdf-importer.htm"),
    (3117, "menus/global/formatted-braille-importer.htm"),
    (3118, "menus/global/powerpoint-importer.htm"),
    (3119, "menus/global/music-importer.htm"),
    (3200, "menus/help/index.htm"),
    (3201, "menus/help/index.htm"),
    (3202, "menus/help/help-topics.htm"),
    (3204, "menus/help/translate-help.htm"),
    (3205, "menus/help/favorite-topics.htm"),
    (3206, "menus/help/whats-new.htm"),
    (3210, "menus/help/check-for-updates.htm"),
    (3211, "menus/help/about-braillecraft.htm"),
    (3220, "menus/global/mcp-server.htm"),
];

/// The page of each dialog that has one, by resource id: the dialog's Help button and F1 in it open it. Embosser Setup
/// (1032) opened from Document and Printer Setup (1071) opened from Document use the Document command's page instead
/// (`page_for_command` of 2601 or 2602).
pub const DIALOG_PAGES: &[(i32, &str)] = &[
    (1017, "menus/file/new.htm"),
    (1018, "menus/file/select-region.htm"),
    (1019, "menus/edit/goto.htm"),
    (1020, "menus/edit/find.htm"),
    (1021, "menus/edit/replace.htm"),
    (1022, "menus/global/shortcut-preferences.htm"),
    (1024, "menus/edit/replace.htm"),
    (1025, "menus/document/add-style.htm"),
    (1026, "menus/document/modify-style.htm"),
    (1028, "menus/document/create-template.htm"),
    (1029, "menus/layout/header.htm"),
    (1030, "menus/layout/footer.htm"),
    (1031, "menus/document/page-numbering.htm"),
    (1032, "menus/global/embosser-setup.htm"),
    (1033, "menus/global/default-views.htm"),
    (1034, "menus/global/view-preferences.htm"),
    (1035, "menus/global/wordperfect-importer.htm"),
    (1036, "menus/global/word-importer.htm"),
    (1037, "menus/global/import-options.htm"),
    (1038, "menus/file/emboss.htm"),
    (1039, "menus/file/emboss.htm"),
    (1040, "menus/file/print.htm"),
    (1041, "menus/layout/code-list.htm"),
    (1042, "menus/layout/set-page-number.htm"),
    (1043, "menus/file/open.htm"),
    (1045, "menus/global/formatted-braille-importer.htm"),
    (1046, "menus/layout/apply-style.htm"),
    (1047, "menus/document/delete-style.htm"),
    (1048, "menus/document/delete-template.htm"),
    (1049, "menus/global/fonts.htm"),
    (1050, "menus/edit/spell-check.htm"),
    (1055, "menus/layout/generate-table-of-contents.htm"),
    (1060, "menus/global/file-locations.htm"),
    (1061, "menus/global/autosave-wizard.htm"),
    (1062, "menus/table/create.htm"),
    (1070, "menus/global/file-locations.htm"),
    (1071, "menus/global/printer-setup.htm"),
    // BrailleCraft's own dialog for an image in Layout, Picture, Add.
    (2501, "menus/layout/picture.htm"),
    (2606, "menus/document/ebraille-metadata.htm"),
    // BrailleCraft's own dialogs: Global, PowerPoint Importer, Music Importer and MCP Server.
    (3118, "menus/global/powerpoint-importer.htm"),
    (3119, "menus/global/music-importer.htm"),
    (3220, "menus/global/mcp-server.htm"),
    // Embosser Setup, the sheet (10000) and its tabs: F1 on a tab opens that tab's page, as the setup's page callback
    // sets one page per tab (FUN_007ea8d0: general, settings, advanced, else the whole setup's page). INFERENCE: the
    // TranSend SE tab (10003), which that callback does not name, takes the whole setup's page, its "else".
    (10000, "menus/global/embosser-setup.htm"),
    (10001, "menus/global/embosser-setup-general.htm"),
    (10002, "menus/global/embosser-setup-device-settings.htm"),
    (10003, "menus/global/embosser-setup.htm"),
    (10004, "menus/global/embosser-setup-advanced.htm"),
];

/// The help page of menu command or heading `id`: its own page, the page of the range it is in (recent documents,
/// open documents, languages, learning courses), else the home page. A language item's own page is
/// `page_for_language` of its table set's code; this gives the languages page.
pub fn page_for_command(id: i32) -> &'static str {
    if let Ok(i) = COMMAND_PAGES.binary_search_by_key(&id, |(c, _)| *c) {
        return COMMAND_PAGES[i].1;
    }
    let within = |(lo, hi): (i32, i32)| (lo..=hi).contains(&id);
    if within(RECENT) {
        "menus/file/recent-documents.htm"
    } else if within(OPEN_DOCUMENTS) {
        "menus/view/open-documents.htm"
    } else if within(LANGUAGES) {
        "languages/index.htm"
    } else if within(COURSES) {
        page_for_command(2800)
    } else if within(MACROS) {
        MACRO_PAGE
    } else {
        HOME
    }
}

/// The help page of dialog `id`, or None for a dialog with no page of its own (the help then goes to the window it
/// was opened from, and at the main window to the contents).
pub fn page_for_dialog(id: i32) -> Option<&'static str> {
    DIALOG_PAGES.binary_search_by_key(&id, |(d, _)| *d).ok().map(|i| DIALOG_PAGES[i].1)
}

/// The page of a language, by its table set's language code (tables/languages.tsv, third column).
pub fn page_for_language(code: &str) -> String {
    format!("languages/{code}.htm")
}

/// The page of an embosser model, by its HelpPage (embossers/embossers.txt).
pub fn page_for_embosser(help_page: &str) -> String {
    format!("embossers/{}", help_page.to_ascii_lowercase())
}

/// The menu commands with no page of their own (they would open the home page); empty when the map is complete.
pub fn commands_without_a_page() -> Vec<i32> {
    COMMANDS.iter().map(|c| c.id).filter(|id| page_for_command(*id) == HOME).collect()
}

/// One entry of a contents (.hhc) or index (.hhk) file: its depth (0 at the top), its name and its page ("" for a
/// book without a page).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    pub depth: usize,
    pub name: String,
    pub page: String,
}

/// The entries of a sitemap file (the contents or the index): each `<OBJECT type="text/sitemap">` with its "Name"
/// and "Local" params, at the depth of the `<UL>` lists around it. Tags are matched without regard to case.
pub fn sitemap(text: &str) -> Vec<Topic> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut current: Option<Topic> = None;
    let lower = text.to_ascii_lowercase();
    let mut at = 0;
    while let Some(start) = lower[at..].find('<').map(|i| at + i) {
        let Some(end) = lower[start..].find('>').map(|i| start + i) else { break };
        let tag = &lower[start + 1..end];
        let raw = &text[start + 1..end];
        at = end + 1;
        if tag.starts_with("ul") {
            depth += 1;
        } else if tag.starts_with("/ul") {
            depth = depth.saturating_sub(1);
        } else if tag.starts_with("object") {
            current = Some(Topic { depth: depth.saturating_sub(1), name: String::new(), page: String::new() });
        } else if tag.starts_with("/object") {
            if let Some(t) = current.take() {
                out.push(t);
            }
        } else if tag.starts_with("param") {
            if let Some(t) = current.as_mut() {
                let name = attribute(raw, "name").unwrap_or_default();
                let value = unescape(&attribute(raw, "value").unwrap_or_default());
                if name.eq_ignore_ascii_case("name") && t.name.is_empty() {
                    t.name = value;
                } else if name.eq_ignore_ascii_case("local") && t.page.is_empty() {
                    t.page = value;
                }
            }
        }
    }
    out
}

/// An attribute's value in a tag's text, in double quotes.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let key = format!("{name}=\"");
    let i = lower.find(&key)? + key.len();
    let j = tag[i..].find('"')? + i;
    Some(tag[i..j].to_string())
}

/// The character references a sitemap value may hold.
pub fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(j) = rest.find(';').filter(|j| *j < 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..j];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn help_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../help")
    }

    fn exists(page: &str) -> bool {
        help_dir().join(page).is_file()
    }

    #[test]
    fn help_map_every_command_maps_and_every_page_exists() {
        assert_eq!(commands_without_a_page(), Vec::<i32>::new(), "commands with no help page");
        assert!(COMMAND_PAGES.windows(2).all(|w| w[0].0 < w[1].0) && DIALOG_PAGES.windows(2).all(|w| w[0].0 < w[1].0));
        let ranges = [1116, 1120, 6100, 9000, 9500, 9999, 3000, 3099, 7];
        for page in COMMAND_PAGES.iter().chain(DIALOG_PAGES).map(|(_, p)| *p).chain(ranges.map(page_for_command)) {
            assert!(exists(page), "help page missing: {page}");
        }
        for page in [HOME, WHATS_NEW, CONTENTS, INDEX, "help.hhp"] {
            assert!(exists(page), "help file missing: {page}");
        }
        assert_eq!(page_for_command(1116), "menus/file/recent-documents.htm");
        assert_eq!(page_for_command(2003), page_for_command(2000));
        assert_eq!(page_for_command(9600), page_for_command(2800));
        assert_eq!(page_for_dialog(1041), Some(page_for_command(1416)));
        assert_eq!(page_for_dialog(1016), None);
    }

    #[test]
    fn help_map_macro_menu_and_embosser_setup_tabs() {
        assert_eq!(page_for_command(3000), MACRO_PAGE);
        assert_eq!(page_for_command(3001), MACRO_PAGE);
        assert_eq!(page_for_command(3099), MACRO_PAGE);
        assert_ne!(page_for_command(3101), MACRO_PAGE);
        assert_eq!(page_for_dialog(10001), Some("menus/global/embosser-setup-general.htm"));
        assert_eq!(page_for_dialog(10002), Some("menus/global/embosser-setup-device-settings.htm"));
        assert_eq!(page_for_dialog(10004), Some("menus/global/embosser-setup-advanced.htm"));
        assert_eq!(page_for_dialog(10003), page_for_dialog(1032));
        assert_eq!(page_for_dialog(10000), page_for_dialog(1032));
    }

    #[test]
    fn help_map_every_language_and_embosser_has_a_page() {
        let list = crate::table_list::TableList::read(help_dir().join("../tables/languages.tsv")).unwrap();
        for e in &list.entries {
            assert!(exists(&page_for_language(&e.code)), "no page for language {} ({})", e.name, e.code);
        }
        let models = std::fs::read_to_string(help_dir().join("../embossers/embossers.txt")).unwrap();
        let mut n = 0;
        for line in models.lines() {
            if let Some(name) = line.trim().strip_prefix("HelpPage = \"").and_then(|l| l.strip_suffix('"')) {
                assert!(exists(&page_for_embosser(name)), "no page for embosser help page {name}");
                n += 1;
            }
        }
        assert!(n > 100);
    }

    #[test]
    fn help_map_contents_and_index_point_at_pages() {
        for file in [CONTENTS, INDEX] {
            let topics = sitemap(&std::fs::read_to_string(help_dir().join(file)).unwrap());
            assert!(topics.len() > 400, "{file}");
            for t in &topics {
                assert!(!t.name.is_empty() && exists(&t.page), "{file}: {t:?}");
            }
        }
        let t = sitemap("<UL><LI><OBJECT type=\"text/sitemap\"><param name=\"Name\" value=\"A &amp; B&#x27;s\"><param name=\"Local\" value=\"a.htm\"></OBJECT><UL><LI><object><PARAM NAME=\"Name\" VALUE=\"C\"></object></UL></UL>");
        assert_eq!(t, vec![
            Topic { depth: 0, name: "A & B's".into(), page: "a.htm".into() },
            Topic { depth: 1, name: "C".into(), page: String::new() },
        ]);
    }
}
