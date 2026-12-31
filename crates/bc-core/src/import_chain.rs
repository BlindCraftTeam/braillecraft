//! The import chains for braille and text files, as the import recipes run them: each recipe is
//! a list of steps (built-in steps and rule scripts) run one after another over the file's bytes, and the result is
//! internal text with codes marked 0x1C ... 0x1F.
//!
//! - Formatted braille (.brf): page-end blanks taken off (only when formatting is preserved), the formatted braille
//!   reader (`braide`), the import scan with the braille scan table, the ninit codes, tables to outlines, spaces
//!   normalised three times, then the Nemeth-in-UEB scripts with the text reversed between them and reversed back.
//! - Coded braille (.bru): the import scan with the braille scan table, the ninit codes, tables to outlines, spaces
//!   normalised three times.
//! - Coded text: the file decoded in the chosen code page and written as internal text, then the same steps as coded
//!   braille with the print scan table.
//! - Formatted text: the page layout read into paragraphs, headings, tables and other styles (`pimbri`), the
//!   characters through the character map tables (`unimap`), the text written as internal text, then the same steps
//!   as coded text. (The standard Chinese character step comes between the character map and the internal text;
//!   it changes nothing until Chinese characters are marked for it, and no step here marks them.)
//! - Orbit Reader braille (.obf): line ends to line codes and capitals to small letters, the import scan with the
//!   braille scan table, then the Nemeth-in-UEB scripts as for formatted braille.
//!
//! The braille encoding step that comes first for formatted braille (the file's encoding to North American braille
//! ASCII) is the caller's, which holds the encodings. A step that fails is reported and the chain goes on with the
//! text as it was.

use crate::braide;
use crate::edit_rules::SYLLABLE;
use crate::japanese::Marks;
use crate::rule_script::RuleScript;

/// What the chain reads by name: the import scan tables (tables/scan) and the rule scripts (tables/rule-scripts).
pub trait Files {
    fn scan_table(&self, name: &str) -> Result<Vec<u8>, String>;
    fn rule_script(&self, name: &str) -> Result<RuleScript, String>;
    /// The character map tables (tables/unimap, the names in `UNIMAP_TABLES`) with their bytes.
    fn unimap_tables(&self) -> Result<Vec<(String, Vec<u8>)>, String>;
    /// The character map for typed and pasted text (`edit_rules::letter`): the first table, which holds the characters
    /// of no particular font.
    fn letter_map(&self) -> Result<crate::unimap::UniMap, String> {
        let tables = self.unimap_tables()?;
        let (name, bytes) = tables.first().ok_or("unimap.txt")?;
        Ok(crate::unimap::UniMap::read(&[(name, bytes)]))
    }
    /// A Word style map in its text form (tables/word-styles/<name>.map, the names in `WORD_MAPS`).
    fn word_map(&self, name: &str) -> Result<String, String> {
        Err(format!("word-styles/{name}.map was not found."))
    }
    /// The dictionary that gives Japanese kanji their readings (tables/japanese/words.dic), asked for once.
    fn japanese_words(&self) -> Result<Vec<u8>, String> {
        Err(format!("{}/{} was not found.", crate::japanese::FOLDER, crate::japanese::FILE))
    }
}

/// Which recipe a file is imported with.
#[derive(Debug, Clone, PartialEq)]
pub enum Recipe {
    /// Formatted braille in North American braille ASCII, with the formatted braille import settings.
    FormattedBraille(braide::Settings),
    /// Formatted braille from before UEB, to be made print again (`pre_ueb`): read as coded braille, with the rules
    /// table that translates it back in `Imported::back_table`.
    PreUeb,
    CodedBraille,
    /// Coded text in the named code page (as `codepages::decode` names them), with what a character that has no
    /// internal code becomes (the Word importer's Unknown Characters setting: 0 "*", 1 nothing, 2 "{U+XXXX}").
    CodedText(crate::word::Options, String, u8),
    /// Formatted text, with the Unknown Characters setting as for coded text.
    FormattedText(crate::word::Options, String, u8),
    /// The text a PDF gives (`pdf_import::import_with`): the character map, the Han script, letters with their marks
    /// as one character, and the character step. The Word importer's settings (for the Han script's language) and the
    /// Unknown Characters setting.
    Pdf(crate::word::Options, u8),
    Orbit,
    /// A Word document (.docx): the Word importer's settings, the Word style map's file name (`word::map_file_name`
    /// of the template's "word:mws" text) and the Unknown Characters setting.
    Docx(crate::word::Options, String, u8),
    /// HTML or SGML text (the HTML recipe: the character-set step when the file reads as UTF-16 or names a
    /// character set, the control character script, the tag scanner (`sgml::scan`, which copies tags as they are
    /// written and needs no well-formed markup), then the entity, element, space, emphasis, code and post scripts,
    /// the character map, the Han script, the character step, the quotes script, the hyperlinks step with the Word
    /// importer's hyperlink settings, the optional tables script and spaces normalised three times), with the
    /// Unknown Characters setting.
    Html(crate::word::Options, u8),
    /// A Markdown file (BrailleCraft's own addition): turned into HTML (`markdown::read`), its math as a LaTeX file's, and run as `Html`.
    Markdown(crate::word::Options, u8),
    /// An EPUB 2 or 3 book (BrailleCraft's own addition, plan line D6): its content documents joined in reading order
    /// (`epub::read`) and run as `Html`; the book's metadata goes with the result.
    Epub(crate::word::Options, u8),
    /// A Kindle book, MOBI or AZW3 (plan line D21), and a FictionBook file, with the settings Epub takes.
    Mobi(crate::word::Options, u8),
    Fb2(crate::word::Options, u8),
    /// An eBraille package (BrailleCraft's own addition, plan lines D6 and A19): its content read back into a braille
    /// document's running text (`ebraille_import::read`) with the style names of the options' template; the
    /// package's metadata goes with the result.
    Ebraille(crate::word::Options),
    /// A PowerPoint presentation (BrailleCraft's own addition, plan line D8): its slides written as HTML
    /// (`slides::read`, the speaker notes by the options' `slide_notes`) and run as `Html`.
    Pptx(crate::word::Options, u8),
    /// An InDesign document, .idml or .indd (BrailleCraft's own addition, plan line D13): its stories written as HTML
    /// (`idml::read`) and run as `Html`.
    Idml(crate::word::Options, u8),
    /// The print text of a BrailleBlaster file (BrailleCraft's own addition, plan line D17), written as DTBook
    /// (`bbx::print`) and run as `Daisy`, its formulas as a LaTeX file's.
    Bbx(crate::word::Options, u8),
    /// The braille of a BrailleBlaster file (`bbx::braille`): with the style names of the options' template, or its
    /// finished pages (a PEF's as they are, a BRF's as `FormattedBraille`).
    BbxBraille(crate::word::Options, braide::Settings),
    /// A Word 6 to 2003 document (.doc, spec B20): the document read into codes (`doc_import`), then the Word
    /// recipe's steps from the character map on, without the kana script. The settings as for `Docx`.
    Doc(crate::word::Options, String, u8),
    /// An RTF file (BrailleCraft's own addition, plan line D7): read into the .doc import's document model
    /// (`doc_import::import_rtf`), then the steps as for `Doc`. The settings as for `Docx`.
    Rtf(crate::word::Options, String, u8),
    /// An OpenDocument file (spec B21): the stylesheet's rules over content.xml (`xml_import::opendocument`), the
    /// control characters, the tag processor with the OpenDocument style map and its scrub rules, then the HTML
    /// recipe's scripts and steps without its post script.
    OpenDocument(crate::word::Options, u8),
    /// An Excel 2007 workbook (spec B23): the stylesheet's rules over the workbook (`xml_import::excel`), the
    /// control character script, the tag scanner (no style map), then as `OpenDocument` with the character step's
    /// apostrophe override.
    Excel(crate::word::Options, u8),
    /// An Excel 97-2003 workbook (BrailleCraft's own addition, plan line D8; the original refuses it with a message):
    /// read by `sheets::read_xls` into the stylesheet's tree, then the steps as for `Excel`.
    Xls(crate::word::Options, u8),
    /// An OpenDocument spreadsheet (BrailleCraft's own addition, plan line D8): read by `sheets::read_ods` into the
    /// stylesheet's tree, then the steps as for `Excel`.
    Ods(crate::word::Options, u8),
    /// Comma- or tab-separated text (BrailleCraft's own addition, plan line D8), tab-separated when the flag is set:
    /// read by `sheets::read_csv` into the stylesheet's tree (one sheet), then the steps as for `Excel`.
    Csv(crate::word::Options, u8, bool),
    /// A DAISY (DTBook) file (spec B24), NIMAS files among them (plan line D8): the character-set step, the MathML
    /// step and the stylesheet's rules (`xml_import::daisy`), the control characters, the tag processor with the
    /// DAISY style map and its scrub rules, then the DAISY scripts and the HTML recipe's steps.
    Daisy(crate::word::Options, u8),
    /// A Pages 2009 document (spec B25): the stylesheet's rules over index.xml (`xml_import::pages`), the control
    /// characters, the tag processor with the Word style map (named as for `Docx`), then the Word recipe's scripts
    /// with the space script, the character map, the Han script, the character step (no apostrophe override), the
    /// quotes, publishers' page and user codes scripts, the spacing tail and the post-import clean-up script. The
    /// settings as for `Docx`.
    Pages(crate::word::Options, String, u8),
    /// A WordPerfect document (spec B26): the reader (`wp_import`) with the WordPerfect Importer's settings, then the
    /// spacing tail with the Word importer's hyperlink and Import Options settings.
    WordPerfect(crate::wp_import::Options, crate::word::Options),
    /// An HWP 5 document (spec B27): its paragraphs read by BrailleCraft's HWP reader (`hwp`), then the spacing tail.
    Hangul(crate::word::Options, u8),
    /// A LaTeX or Scientific Notebook file (spec B28): the preprocessor script, the grammar's translation
    /// (`mavis`), the codes script, the spacing tail and the math steps by the document's styles (no reference page
    /// script).
    Mavis(crate::word::Options),
    /// Any other LaTeX file (`latex`, BrailleCraft's own addition, plan line D16): its text as HTML through the HTML
    /// recipe, each formula through the preprocessor script, `mavis` and the codes script, then the math steps. The
    /// Unknown Characters setting as for `Html`.
    Latex(crate::word::Options, u8),
    /// A MathML file (`mathml::read`, BrailleCraft's own addition, plan line D19): its formulas as a LaTeX file's.
    MathMl(crate::word::Options, u8),
    /// AsciiMath text (`mathml::read_asciimath`, BrailleCraft's own addition, plan line D19): as `MathMl`.
    AsciiMath(crate::word::Options, u8),
    /// A TEI or DocBook document (`xmldoc::read`, BrailleCraft's own addition, plan line D22): its text as HTML, its
    /// formulas as a LaTeX file's.
    XmlDoc(crate::word::Options, u8),
    /// A Scribus document (`scribus::read`, BrailleCraft's own addition, plan line D22): its stories as HTML.
    Scribus(crate::word::Options, u8),
    /// An AsciiDoc document (`asciidoc::read`, BrailleCraft's own addition, plan line D23): as `XmlDoc`.
    AsciiDoc(crate::word::Options, u8),
    /// A reStructuredText document (`rst::read`, BrailleCraft's own addition, plan line D23): as `XmlDoc`.
    Rst(crate::word::Options, u8),
}

impl Recipe {
    /// The recipe of a TeX file: what wrote it decides (`latex::is_notebook`).
    pub fn tex(bytes: &[u8], opt: crate::word::Options, unknown: u8) -> Recipe {
        if crate::latex::is_notebook(bytes) { Recipe::Mavis(opt) } else { Recipe::Latex(opt, unknown) }
    }
}

/// The chain's result: the internal text, the steps that failed (each with its reason) and what the formatted
/// braille reader warns about.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    pub text: Vec<u8>,
    pub errors: Vec<String>,
    pub warnings: braide::Warnings,
    /// The book's metadata, for the document's eBraille metadata (EPUB import); None for the other recipes.
    pub metadata: Option<crate::ebraille::Metadata>,
    /// The rules table the text, braille, is still to be translated back to print with; None for a text ready as it is.
    pub back_table: Option<&'static str>,
}

/// The post-import step (megfdt.sbt, run after every text import): a paragraph of the style
/// B-BodyText. or para. holding only "(this_is_a_braille_document)" or "(this_is_a_print_document)" is taken out
/// of the running text, and the document is made of that kind. Answers the kind asked for: Some(true) braille,
/// Some(false) print, None when the file says nothing. `running` is the text in its running form (codes marked
/// 0x1C ... 0x1F), as the script's own patterns read it.
pub fn forced_kind(running: &mut String) -> Option<bool> {
    let mut forced = None;
    for style in ["B-BodyText.", "para."] {
        for (marker, braille) in [("(this_is_a_braille_document)", true), ("(this_is_a_print_document)", false)] {
            let needle = format!("\x1ces~{style}\x1f{marker}\x1cee~{style}\x1f");
            while let Some(at) = running.find(&needle) {
                running.replace_range(at..at + needle.len(), "");
                forced = Some(braille);
            }
        }
    }
    forced
}

#[cfg(test)]
mod forced_kind_tests {
    use super::forced_kind;

    #[test]
    fn a_marker_paragraph_forces_the_kind_and_goes() {
        let mut t = "\x1ces~h1.\x1fTitle\x1cee~h1.\x1f\x1ces~para.\x1f(this_is_a_braille_document)\x1cee~para.\x1fBody\n".to_string();
        assert_eq!(forced_kind(&mut t), Some(true));
        assert_eq!(t, "\x1ces~h1.\x1fTitle\x1cee~h1.\x1fBody\n");
        let mut p = "\x1ces~B-BodyText.\x1f(this_is_a_print_document)\x1cee~B-BodyText.\x1fText".to_string();
        assert_eq!(forced_kind(&mut p), Some(false));
        assert_eq!(p, "Text");
        let mut none = "\x1ces~para.\x1f(this_is_a_braille_document) and more\x1cee~para.\x1f".to_string();
        assert_eq!(forced_kind(&mut none), None);
        assert!(none.contains("and more"));
    }
}

const BRAILLE_SCAN: &str = "import-braille.sct";
const PRINT_SCAN: &str = "import-print.sct";

/// Every file a chain may read: the scan tables (tables/scan) and the rule scripts (tables/rule-scripts), for a
/// caller that has to fetch them first.
pub const SCAN_TABLES: [&str; 2] = [BRAILLE_SCAN, PRINT_SCAN];
pub const UNIMAP_TABLES: [&str; 9] =
    ["unimap.txt", "abd.txt", "lao.txt", "lisu.txt", "math12.txt", "suttony.txt", "vietnamese.txt", "welsh.txt", "tibetan.txt"];
pub const RULE_SCRIPTS: [&str; 7] = [
    "page-end-blanks.rules",
    "ninit-codes.rules",
    "table-outline.rules",
    "normalize-spaces.rules",
    "nemeth-in-ueb-1.rules",
    "nemeth-in-ueb-2.rules",
    "orbit-lines.rules",
];
/// The Word recipe's rule scripts, in its order (the character map and the character steps come between them).
pub const WORD_RULE_SCRIPTS: [&str; 33] = [
    // The Han scripts word-han-chars.rules loads in its states 2 to 6.
    "han-japanese.rules",
    "han-korean.rules",
    "han-pinyin.rules",
    "han-cantonese.rules",
    "han-zhuyin.rules",
    "word-tags.rules",
    "word-entities.rules",
    "word-chars.rules",
    "word-elements.rules",
    "word-emphasis.rules",
    "word-codes.rules",
    "word-han-chars.rules",
    "word-kana.rules",
    "word-quotes.rules",
    "word-publisher-pages.rules",
    "word-user-codes.rules",
    "word-math-spacing.rules",
    "word-math-spacing-2.rules",
    "word-functions.rules",
    "word-dashes.rules",
    "word-tables.rules",
    "word-control-chars.rules",
    "word-post.rules",
    "math-separation-1.rules",
    "math-separation-off.rules",
    "math-separation-2.rules",
    "math-styles.rules",
    "math-nle-1.rules",
    "math-nle-2.rules",
    "math-ref-pages.rules",
    "math-bridge-off.rules",
    "end-of-text-1.rules",
    "end-of-text-2.rules",
];
/// The Word style maps shipped as data (tables/word-styles), by their program names.
pub const WORD_MAPS: [&str; 6] = ["default", "australian", "bana", "french", "russian", "uk-basic"];
/// The HTML recipe's own rule scripts (the others it runs are the Word recipe's: entities, elements, emphasis, codes,
/// Han characters and quotes).
pub const SGML_RULE_SCRIPTS: [&str; 2] = ["sgml-spaces.rules", "sgml-post.rules"];
/// The DAISY recipe's own rule scripts (the others it runs are the HTML recipe's).
pub const DAISY_RULE_SCRIPTS: [&str; 6] =
    ["dai-elements.rules", "dai-spaces.rules", "dai-lists.rules", "dai-levels.rules", "dai-tables.rules", "dai-codes.rules"];
/// The LaTeX recipe's own rule scripts (the others it runs are the Word recipe's).
pub const TEX_RULE_SCRIPTS: [&str; 2] = ["tex-pre.rules", "tex-codes.rules"];
/// The scripts the OpenDocument and Excel recipes run after the tag processor (imp-od, imp-excel).
const XML_SCRIPTS: [&str; 5] = ["word-entities.rules", "word-elements.rules", "sgml-spaces.rules", "word-emphasis.rules", "word-codes.rules"];

/// Runs the recipe over the file's bytes.
pub fn run(bytes: &[u8], recipe: &Recipe, files: &dyn Files) -> Imported {
    run_with(bytes, recipe, files, &mut |_, _| {})
}

/// Runs the recipe over the file's bytes and reports each step as it finishes: the step's name and the size of
/// the text after it (for a progress window, and for the large-document measurements).
pub fn run_with(bytes: &[u8], recipe: &Recipe, files: &dyn Files, progress: &mut dyn FnMut(&str, usize)) -> Imported {
    let mut out = run_steps(bytes, recipe, files, progress);
    // Line breaks stay where the template has no style br (the BANA templates, for one): the new line code the style
    // would give.
    if let Recipe::Html(opt, _)
    | Recipe::Markdown(opt, _)
    | Recipe::Latex(opt, _)
    | Recipe::Epub(opt, _)
    | Recipe::Mobi(opt, _)
    | Recipe::Fb2(opt, _)
    | Recipe::Pptx(opt, _)
    | Recipe::Idml(opt, _)
    | Recipe::Scribus(opt, _)
    | Recipe::XmlDoc(opt, _)
    | Recipe::AsciiDoc(opt, _)
    | Recipe::Rst(opt, _) = recipe
    {
        if !opt.styles.is_empty() && !opt.styles.iter().any(|s| s == "br") {
            out.text = crate::sgml::replace(&out.text, b"\x1ces~br\x1f", b"\x1c<\x1f");
        }
    }
    out
}

fn run_steps(bytes: &[u8], recipe: &Recipe, files: &dyn Files, progress: &mut dyn FnMut(&str, usize)) -> Imported {
    let mut out = Imported::default();
    // The chains that read the file's bytes as they are take no copy of them.
    match recipe {
        Recipe::Docx(opt, map, unknown) => {
            docx(bytes, opt, map, *unknown, files, &mut out, progress);
            return out;
        }
        Recipe::Html(opt, unknown) => {
            let text = crate::sgml::in_utf8(bytes);
            progress("character set", text.len());
            let (read, whole) = crate::web_page::read(&text, &opt.styles);
            progress("web page", read.html.len());
            html_chain(crate::web_page::bytes(&read.html, whole), opt, *unknown, files, &mut out, progress);
            formulas_step(&read, opt, files, &mut out, progress);
            return out;
        }
        Recipe::Doc(opt, map, unknown) | Recipe::Rtf(opt, map, unknown) => {
            let map_text = files.word_map(map).unwrap_or_else(|e| {
                out.errors.push(e);
                String::new()
            });
            let mut formulas = crate::latex::Text::default();
            let read = if matches!(recipe, Recipe::Rtf(..)) { crate::doc_import::import_rtf(bytes, &map_text, opt, &mut formulas) } else { crate::doc_import::import(bytes, &map_text, opt, &mut formulas) };
            match read {
                Ok(text) => {
                    progress("doc reader", text.len());
                    word_tail(text, opt, *unknown, false, files, &mut out, progress);
                    formulas_step(&formulas, opt, files, &mut out, progress);
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::OpenDocument(opt, unknown) | Recipe::Daisy(opt, unknown) => {
            let daisy = matches!(recipe, Recipe::Daisy(..));
            let mut read = crate::latex::Text::default();
            let tree = if daisy {
                let text = crate::sgml::in_utf8(bytes);
                let text = String::from_utf8_lossy(&text);
                read = crate::latex::Text::marked(&text);
                crate::xml_import::daisy(&text, &mut read)
            } else {
                crate::xml_import::opendocument(bytes, &mut read)
            };
            let mut tree = match tree {
                Ok(t) => t,
                Err(e) => {
                    out.errors.push(e);
                    return out;
                }
            };
            progress("stylesheet", 0);
            crate::word::strip_controls(&mut tree);
            let map = crate::word::StyleMap::from_xml(&crate::docx::read_xml(if daisy { DAISY_MAP } else { OPENDOCUMENT_MAP }).expect("shipped map"));
            let processed = crate::word::process(&tree, &map, opt);
            drop(tree);
            let mut text = processed.text.into_bytes();
            progress("tag processor", text.len());
            scrub(&processed.scrub_rules, &mut text, &mut out.errors, progress);
            let daisy_scripts = ["word-entities.rules", "dai-elements.rules", "dai-spaces.rules", "dai-lists.rules", "dai-levels.rules", "dai-tables.rules", "word-emphasis.rules", "dai-codes.rules"];
            let scripts: &[&str] = if daisy { &daisy_scripts } else { &XML_SCRIPTS };
            sgml_tail(text, scripts, None, opt, *unknown, files, &mut out, progress);
            formulas_step(&read, opt, files, &mut out, progress);
            return out;
        }
        Recipe::Excel(opt, unknown) | Recipe::Xls(opt, unknown) | Recipe::Ods(opt, unknown) | Recipe::Csv(opt, unknown, _) => {
            let tree = match recipe {
                Recipe::Xls(..) => crate::sheets::read_xls(bytes).map(crate::sheets::tree),
                Recipe::Ods(..) => crate::sheets::read_ods(bytes).map(crate::sheets::tree),
                Recipe::Csv(_, _, tab) => Ok(crate::sheets::tree(crate::sheets::read_csv(bytes, *tab))),
                _ => crate::xml_import::excel(bytes),
            };
            let tree = match tree {
                Ok(t) => t,
                Err(e) => {
                    out.errors.push(e);
                    return out;
                }
            };
            let mut xml = String::new();
            for c in &tree.children {
                match c {
                    crate::docx::Node::Element(e) => crate::word::serialize(e, &mut xml),
                    crate::docx::Node::Text(t) => crate::word::escape(t, &mut xml),
                    crate::docx::Node::Pi(_) => {}
                }
            }
            drop(tree);
            progress("stylesheet", xml.len());
            let mut text = xml.into_bytes();
            run_script(files, "word-control-chars.rules", &mut text, &mut out.errors, progress);
            let text = crate::sgml::scan(&text, opt);
            progress("tag scanner", text.len());
            // utf8dusci(U+02BC,U+2018,U+2019), as imp-excel names it.
            sgml_tail(text, &XML_SCRIPTS, Some('\u{2bc}'), opt, *unknown, files, &mut out, progress);
            return out;
        }
        Recipe::Pages(opt, map, unknown) => {
            let mut tree = match crate::xml_import::pages(bytes) {
                Ok(t) => t,
                Err(e) => {
                    out.errors.push(e);
                    return out;
                }
            };
            progress("stylesheet", 0);
            crate::word::strip_controls(&mut tree);
            let map = files.word_map(map).and_then(|t| crate::word::StyleMap::from_text(&t));
            let map = match map {
                Ok(m) => m,
                Err(e) => {
                    out.errors.push(e);
                    return out;
                }
            };
            let processed = crate::word::process(&tree, &map, opt);
            drop(tree);
            let mut text = processed.text.into_bytes();
            progress("tag processor", text.len());
            scrub(&processed.scrub_rules, &mut text, &mut out.errors, progress);
            for name in ["word-tags.rules", "word-entities.rules", "word-chars.rules", "word-elements.rules", "sgml-spaces.rules", "word-emphasis.rules", "word-codes.rules"] {
                run_script(files, name, &mut text, &mut out.errors, progress);
            }
            text = marks_written(text, files, opt, &mut out.errors);
            text = unimap(text, *unknown, files, &mut out.errors, progress);
            han_script(files, &mut text, &mut out.errors, opt, progress);
            text = quotes_to_internal(&text, None, *unknown);
            progress("utf8dusci", text.len());
            run_script(files, "word-quotes.rules", &mut text, &mut out.errors, progress);
            if opt.print_pages == crate::word::PrintPages::Publishers {
                run_script(files, "word-publisher-pages.rules", &mut text, &mut out.errors, progress);
            }
            if opt.codes {
                run_script(files, "word-user-codes.rules", &mut text, &mut out.errors, progress);
            }
            text = spacing_tail(text, opt, files, &mut out.errors, progress);
            run_script(files, "word-post.rules", &mut text, &mut out.errors, progress);
            out.text = text;
            return out;
        }
        Recipe::WordPerfect(wp, opt) => {
            match crate::wp_import::import(bytes, wp) {
                Ok(text) => {
                    progress("wordperfect reader", text.len());
                    out.text = spacing_tail(text, opt, files, &mut out.errors, progress);
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::Hangul(opt, unknown) => {
            match crate::hwp::import(bytes, &opt.styles) {
                Ok(text) => {
                    progress("hwp", text.len());
                    let text = marks_written(text, files, opt, &mut out.errors);
                    let mut text = unimap(text, *unknown, files, &mut out.errors, progress);
                    han_script(files, &mut text, &mut out.errors, opt, progress);
                    text = quotes_to_internal(&text, None, *unknown);
                    progress("utf8dusci", text.len());
                    run_script(files, "word-quotes.rules", &mut text, &mut out.errors, progress);
                    out.text = spacing_tail(text, opt, files, &mut out.errors, progress);
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::Mavis(opt) => {
            let mut text = bytes.to_vec();
            run_script(files, "tex-pre.rules", &mut text, &mut out.errors, progress);
            // A parse error stops the translation; what was written goes on through the chain, the step reported.
            let (t, error) = crate::mavis::translate_reporting(&text);
            text = t;
            out.errors.extend(error);
            progress("mavis", text.len());
            run_script(files, "tex-codes.rules", &mut text, &mut out.errors, progress);
            text = spacing_tail(text, opt, files, &mut out.errors, progress);
            out.text = math_tail(text, opt, false, files, &mut out.errors, progress);
            return out;
        }
        Recipe::Latex(opt, unknown) => {
            let read = crate::latex::read(bytes);
            progress("latex to html", read.html.len());
            formulas_chain(read, opt, *unknown, files, &mut out, progress);
            return out;
        }
        Recipe::MathMl(opt, unknown) => {
            match crate::mathml::read(bytes) {
                Ok(read) => formulas_chain(read, opt, *unknown, files, &mut out, progress),
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::AsciiMath(opt, unknown) => {
            formulas_chain(crate::mathml::read_asciimath(bytes), opt, *unknown, files, &mut out, progress);
            return out;
        }
        Recipe::XmlDoc(opt, unknown) => {
            match crate::xmldoc::read(bytes) {
                Ok(read) => {
                    progress("tei and docbook reader", read.text.html.len());
                    formulas_chain(read.text, opt, *unknown, files, &mut out, progress);
                    out.metadata = Some(read.metadata);
                    out.errors.extend(read.warnings);
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::AsciiDoc(opt, unknown) => {
            let read = crate::asciidoc::read(&crate::latex::decoded(bytes));
            progress("asciidoc reader", read.text.html.len());
            formulas_chain(read.text, opt, *unknown, files, &mut out, progress);
            out.metadata = Some(crate::ebraille::Metadata { titles: Some(read.title).filter(|t| !t.is_empty()).into_iter().collect(), creators: read.authors, ..Default::default() });
            out.errors.extend(crate::xmldoc::left_out(read.missing));
            return out;
        }
        Recipe::Rst(opt, unknown) => {
            let read = crate::rst::read(&crate::latex::decoded(bytes));
            progress("restructuredtext reader", read.text.html.len());
            formulas_chain(read.text, opt, *unknown, files, &mut out, progress);
            out.errors.extend(crate::xmldoc::left_out(read.missing));
            return out;
        }
        Recipe::Markdown(opt, unknown) => {
            let read = crate::markdown::read(&crate::latex::decoded(bytes));
            progress("markdown to html", read.html.len());
            formulas_chain(read, opt, *unknown, files, &mut out, progress);
            return out;
        }
        Recipe::Ebraille(opt) => {
            match crate::ebraille_import::read(bytes, &opt.styles) {
                Ok(read) => {
                    out.text = crate::internal::encode_lossy(&read.running, b'*');
                    progress("ebraille reader", out.text.len());
                    out.metadata = Some(read.metadata);
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::Bbx(opt, unknown) => {
            match crate::bbx::print(bytes) {
                Ok(read) => {
                    progress("brailleblaster reader", read.html.len());
                    let mut got = run_with(read.html.as_bytes(), &Recipe::Daisy(opt.clone(), *unknown), files, progress);
                    formulas_step(&read, opt, files, &mut got, progress);
                    return got;
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::BbxBraille(opt, settings) => {
            use crate::bbx::Braille;
            match crate::bbx::braille(bytes) {
                Ok(Braille::Body(body)) => {
                    out.text = crate::internal::encode_lossy(&crate::ebraille_import::page(&body, &opt.styles), b'*');
                }
                // Laid out already: its pages and rows as they are, as a PEF file opens.
                Ok(Braille::Pef(xml)) => match crate::pef::read(&xml) {
                    Ok(pages) => {
                        let text = crate::pef::running(&pages, |c| crate::emboss::NA_CELLS[c].to_ascii_lowercase() as char);
                        out.text = crate::internal::encode_lossy(&text, b'*');
                    }
                    Err(e) => out.errors.push(e),
                },
                Ok(Braille::Brf(brf)) => return run_with(&brf, &Recipe::FormattedBraille(*settings), files, progress),
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::Pptx(opt, unknown) | Recipe::Idml(opt, unknown) | Recipe::Scribus(opt, unknown) => {
            let read = match recipe {
                Recipe::Idml(..) => crate::idml::read(bytes),
                Recipe::Scribus(..) => crate::scribus::read(bytes),
                _ => crate::slides::read(bytes, opt.slide_notes),
            };
            match read {
                Ok(html) => {
                    progress("page reader", html.len());
                    page_chain(html, opt, *unknown, files, &mut out, progress);
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        Recipe::Epub(opt, unknown) | Recipe::Mobi(opt, unknown) | Recipe::Fb2(opt, unknown) => {
            let book = match recipe {
                Recipe::Mobi(..) => crate::mobi::read(bytes),
                Recipe::Fb2(..) => crate::fb2::read(bytes),
                _ => crate::epub::read(bytes),
            };
            match book {
                Ok(book) => {
                    progress("book reader", book.html.len());
                    out.metadata = Some(book.metadata);
                    // The joined content is UTF-8: no character-set step.
                    page_chain(book.html, opt, *unknown, files, &mut out, progress);
                }
                Err(e) => out.errors.push(e),
            }
            return out;
        }
        _ => {}
    }
    let mut line_paragraphs = false;
    let mut text = match recipe {
        // Coded text is decoded straight from the file's bytes.
        Recipe::CodedText(opt, page, unknown) => {
            let text = codes_as_text(han_lines(crate::codepages::decode_file(page, bytes), files, opt, &mut out.errors));
            coded_text_bytes(text.as_bytes(), "UTF-8", *unknown)
        }
        Recipe::FormattedText(opt, page, _) => {
            let text = crate::pdf_import::compose(&crate::codepages::decode_file(page, bytes));
            line_paragraphs = lines_are_paragraphs(&text) || is_japanese(&text, opt);
            codes_as_text(han_lines(if line_paragraphs { text } else { paragraphs_apart(text) }, files, opt, &mut out.errors)).into_bytes()
        }
        _ => bytes.to_vec(),
    };
    let script =|name: &str, text: &mut Vec<u8>, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)| {
        match files.rule_script(name) {
            Ok(mut s) => match s.run(text) {
                Ok(t) => *text = t,
                Err(e) => errors.push(format!("{name}: {e}")),
            },
            Err(e) => errors.push(format!("{name}: {e}")),
        }
        progress(name, text.len());
    };
    let scan = |name: &str, text: &mut Vec<u8>, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)| {
        match files.scan_table(name).and_then(|t| crate::engine::import_scan(&t, text).map_err(|e| format!("{e:?}"))) {
            Ok(t) => *text = t,
            Err(e) => errors.push(format!("{name}: {e}")),
        }
        progress(name, text.len());
    };
    match recipe {
        Recipe::FormattedBraille(settings) => {
            if let Some(ascii) = crate::filekind::unicode_braille(&text) {
                text = ascii;
            }
            if settings.preserve {
                script("page-end-blanks.rules", &mut text, &mut out.errors, progress);
            }
            let (t, w) = braide::braide(&text, *settings);
            text = t;
            out.warnings = w;
            progress("braide", text.len());
            scan(BRAILLE_SCAN, &mut text, &mut out.errors, progress);
        }
        Recipe::PreUeb => {
            if let Some(ascii) = crate::filekind::unicode_braille(&text) {
                text = ascii;
            }
            let read = crate::pre_ueb::read(&text);
            if read.too_wide {
                out.errors.push(crate::tr!("This file has lines longer than a braille page is wide, so it cannot be read as formatted braille."));
            }
            text = read.coded;
            out.back_table = Some(read.table);
            progress("pre-UEB braille", text.len());
            scan(BRAILLE_SCAN, &mut text, &mut out.errors, progress);
        }
        Recipe::CodedBraille => scan(BRAILLE_SCAN, &mut text, &mut out.errors, progress),
        Recipe::CodedText(..) => {
            progress("coded text", text.len());
            scan(PRINT_SCAN, &mut text, &mut out.errors, progress);
        }
        Recipe::FormattedText(_, _, unknown) => {
            match crate::pimbri::Factors::shipped() {
                _ if line_paragraphs => text = crate::pimbri::paragraph_lines(&String::from_utf8_lossy(&text)).into_bytes(),
                Ok(f) => text = crate::pimbri::pimbri(&text, &f),
                Err(e) => out.errors.push(format!("text factors: {e}")),
            }
            progress("pimbri", text.len());
            text = unimap(text, *unknown, files, &mut out.errors, progress);
            text = coded_text_bytes(&text, "UTF-8", *unknown);
            progress("coded text", text.len());
            scan(PRINT_SCAN, &mut text, &mut out.errors, progress);
        }
        Recipe::Pdf(opt, unknown) => {
            text = marks_written(text, files, opt, &mut out.errors);
            text = unimap(text, *unknown, files, &mut out.errors, progress);
            han_script(files, &mut text, &mut out.errors, opt, progress);
            text = crate::pdf_import::compose(&String::from_utf8_lossy(&text)).into_bytes();
            progress("composed letters", text.len());
            out.text = coded_text_bytes(&text, "UTF-8", *unknown);
            return out;
        }
        Recipe::Orbit => {
            script("orbit-lines.rules", &mut text, &mut out.errors, progress);
            scan(BRAILLE_SCAN, &mut text, &mut out.errors, progress);
            nemeth(files, &mut text, &mut out.errors, true, progress);
            out.text = text;
            return out;
        }
        Recipe::Docx(..)
        | Recipe::Html(..)
        | Recipe::Markdown(..)
        | Recipe::Epub(..)
        | Recipe::Mobi(..)
        | Recipe::Fb2(..)
        | Recipe::Pptx(..)
        | Recipe::Idml(..)
        | Recipe::Ebraille(..)
        | Recipe::Bbx(..)
        | Recipe::BbxBraille(..)
        | Recipe::Doc(..)
        | Recipe::Rtf(..)
        | Recipe::OpenDocument(..)
        | Recipe::Excel(..)
        | Recipe::Xls(..)
        | Recipe::Ods(..)
        | Recipe::Csv(..)
        | Recipe::Daisy(..)
        | Recipe::Pages(..)
        | Recipe::WordPerfect(..)
        | Recipe::Hangul(..)
        | Recipe::Mavis(..)
        | Recipe::Latex(..)
        | Recipe::MathMl(..)
        | Recipe::AsciiMath(..)
        | Recipe::XmlDoc(..)
        | Recipe::Scribus(..)
        | Recipe::AsciiDoc(..)
        | Recipe::Rst(..) => {
            unreachable!("run above")
        }
    }
    script("ninit-codes.rules", &mut text, &mut out.errors, progress);
    // Tables to outlines is optional in the recipes: it runs when it is there. The optional maths step that follows
    // it in the recipes is not installed, so there is nothing to run.
    if let Ok(mut s) = files.rule_script("table-outline.rules") {
        match s.run(&text) {
            Ok(t) => text = t,
            Err(e) => out.errors.push(format!("table-outline.rules: {e}")),
        }
        progress("table-outline.rules", text.len());
    }
    for _ in 0..3 {
        script("normalize-spaces.rules", &mut text, &mut out.errors, progress);
    }
    if matches!(recipe, Recipe::FormattedBraille(_)) {
        nemeth(files, &mut text, &mut out.errors, false, progress);
    }
    // The steps above leave codes out of a plain text, so the syllables' code comes in after them.
    if matches!(recipe, Recipe::CodedText(..) | Recipe::FormattedText(..)) {
        text = with_syllable_codes(text);
    }
    out.text = if matches!(recipe, Recipe::CodedText(..) | Recipe::FormattedText(..)) { text_as_codes(text) } else { text };
    out
}

/// The HTML recipe (spec 28 section 15; spec B22) over a page made ready (`web_page`), its character set step done: the
/// control character script on the bytes, the tag scanner, then the entity, element, space, emphasis, code and post
/// scripts, the character map, the Han script, the character step (no apostrophe override) with the quotes script,
/// the hyperlinks step, the optional tables script, and spaces normalised three times. Each step's input is let go
/// once its output is made.
fn html_chain(
    input: Vec<u8>,
    opt: &crate::word::Options,
    unknown: u8,
    files: &dyn Files,
    out: &mut Imported,
    progress: &mut dyn FnMut(&str, usize),
) {
    const CONTROLS: &str = "word-control-chars.rules";
    let controlled = match files.rule_script(CONTROLS).map_err(|e| e.to_string()).and_then(|mut s| s.run(&input).map_err(|e| e.to_string())) {
        Ok(t) => t,
        Err(e) => {
            out.errors.push(format!("{CONTROLS}: {e}"));
            input
        }
    };
    progress(CONTROLS, controlled.len());
    let text = crate::sgml::scan(&controlled, opt);
    drop(controlled);
    progress("tag scanner", text.len());
    let scripts = ["word-entities.rules", "word-elements.rules", "sgml-spaces.rules", "word-emphasis.rules", "word-codes.rules", "sgml-post.rules"];
    sgml_tail(text, &scripts, None, opt, unknown, files, out, progress);
}

/// A text whose formulas stand apart from it (`latex::Text`): its HTML made ready and through the
/// HTML recipe, then its formulas.
fn formulas_chain(
    mut read: crate::latex::Text,
    opt: &crate::word::Options,
    unknown: u8,
    files: &dyn Files,
    out: &mut Imported,
    progress: &mut dyn FnMut(&str, usize),
) {
    crate::web_page::prepare(&mut read, &opt.styles);
    html_chain(std::mem::take(&mut read.html).into_bytes(), opt, unknown, files, out, progress);
    formulas_step(&read, opt, files, out, progress);
}

/// The HTML one of BrailleCraft's own readers gives, through the same steps.
fn page_chain(html: String, opt: &crate::word::Options, unknown: u8, files: &dyn Files, out: &mut Imported, progress: &mut dyn FnMut(&str, usize)) {
    let mut read = crate::latex::Text::marked(&html);
    read.html = html;
    formulas_chain(read, opt, unknown, files, out, progress);
}

/// The formulas of a text in their places, then the math scripts.
fn formulas_step(read: &crate::latex::Text, opt: &crate::word::Options, files: &dyn Files, out: &mut Imported, progress: &mut dyn FnMut(&str, usize)) {
    if !read.formulas.is_empty() {
        let text = with_formulas(&out.text, read, files, &mut out.errors);
        progress("formulas", text.len());
        out.text = math_tail(text, opt, false, files, &mut out.errors, progress);
        // The math scripts have used the empty maths beside words by now.
        remove(&mut out.text, b"\x1cts\x1f\x1cte\x1f");
    }
}

/// Takes every `what` out of the text.
fn remove(text: &mut Vec<u8>, what: &[u8]) {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = &text[..];
    while let Some(at) = rest.windows(what.len()).position(|w| w == what) {
        out.extend_from_slice(&rest[..at]);
        rest = &rest[at + what.len()..];
    }
    out.extend_from_slice(rest);
    *text = out;
}

/// A LaTeX file's text with its formulas in their places, each translated on its own, so that one with an error in
/// it (named in the errors, and kept as far as it was read) does not end the document.
fn with_formulas(text: &[u8], read: &crate::latex::Text, files: &dyn Files, errors: &mut Vec<String>) -> Vec<u8> {
    let mut scripts = Vec::new();
    for name in ["tex-pre.rules", "tex-codes.rules"] {
        match files.rule_script(name) {
            Ok(s) => scripts.push(s),
            Err(e) => errors.push(format!("{name}: {e}")),
        }
    }
    let [pre, codes] = &mut scripts[..] else { return text.to_vec() };
    let mut out = b"\x1ctcs\x1f".to_vec();
    let mut rest = text;
    // In the order of the text, whatever order they were found in.
    while let Some((at, n, len)) = read.next_formula(rest) {
        let formula = &read.formulas[n];
        out.extend_from_slice(&rest[..at]);
        rest = &rest[at + len..];
        if formula.display {
            while out.last() == Some(&b' ') {
                out.pop();
            }
            // On lines of its own: a paragraph's or cell's first line is one already.
            if !out.ends_with(b"\x1f") {
                out.extend_from_slice(b"\x1cl\x1f");
            }
        }
        for (k, row) in formula.rows.iter().enumerate() {
            if k > 0 {
                out.extend_from_slice(b"\x1cl\x1f");
            }
            match formula_codes(row, pre, codes) {
                Ok((t, error)) => {
                    out.extend(t);
                    errors.extend(error.map(|e| crate::tr!("Formula {}: {e}", n + 1, e)));
                }
                Err(e) => errors.push(e),
            }
        }
        if formula.display {
            rest = rest.trim_ascii_start();
            if !rest.starts_with(b"\x1c") && !rest.is_empty() {
                out.extend_from_slice(b"\x1cl\x1f");
            }
        }
    }
    out.extend_from_slice(rest);
    out.extend_from_slice(b"\x1ctce\x1f");
    out
}

/// A brace or bracket lying over or under a formula, the character that carries it through the scripts, and its braille:
/// in UEB as a transcriber-defined shape with its name, in Nemeth by the code's horizontal grouping signs.
const LYING: [(char, char, &str, &str); 4] = [
    ('\u{23de}', '\u{2336}', "@$overbrace:", ".("),
    ('\u{23df}', '\u{2337}', "@$underbrace:", ".)"),
    ('\u{23b4}', '\u{2338}', "@$overbracket:", "@("),
    ('\u{23b5}', '\u{2339}', "@$underbracket:", "@)"),
];

fn replaced(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            // A two-byte code is one character.
            let n = if crate::internal::is_first_byte(text[i]) && i + 1 < text.len() { 2 } else { 1 };
            out.extend_from_slice(&text[i..i + n]);
            i += n;
        }
    }
    out
}

/// One row of a formula as math codes, without the codes the translator puts round a document.
fn formula_codes(row: &str, pre: &mut RuleScript, codes: &mut RuleScript) -> Result<(Vec<u8>, Option<String>), String> {
    // Braces and brackets lying over or under the formula have no character of their own in internal text: others that
    // the row does not have carry them through the scripts.
    let carried = !row.contains(|c| LYING.iter().any(|l| l.1 == c));
    let row = if carried { LYING.iter().fold(row.to_string(), |r, l| r.replace(l.0, &l.1.to_string())) } else { row.to_string() };
    let source = format!("\\begin{{document}}\n{row}\n\\end{{document}}\n");
    let text = pre.run(source.as_bytes()).map_err(|e| format!("tex-pre.rules: {e}"))?;
    let (text, error) = crate::mavis::translate_reporting(&text);
    let mut text = codes.run(&text).map_err(|e| format!("tex-codes.rules: {e}"))?;
    if carried {
        for (_, by, ueb, _) in LYING {
            let by = crate::internal::encode_lossy(&by.to_string(), b'*');
            text = replaced(&text, &by, &[b"\x1cq~", ueb.as_bytes(), b"\x1f"].concat());
        }
    }
    // "[big]." is the missing side of a table's brackets; "[ts][te]" holds nothing.
    for extra in [&b"\x1ctcs\x1f"[..], b"\x1ctce\x1f", b"\x1ces~para.\x1f", b"\x1cee~para.\x1f", b"\x1cbig\x1f.", b"\x1cts\x1f\x1cte\x1f"] {
        remove(&mut text, extra);
    }
    let mut text = text.trim_ascii().to_vec();
    // Words that start or end a formula: the math scripts open and close them by the maths before and after them.
    const WORDS: (&[u8], &[u8]) = (b"\x1cidle~ets\x1f", b"\x1cidle~ete\x1f");
    let maths = text.windows(4).any(|w| w == b"\x1cts\x1f");
    if maths && text.starts_with(WORDS.0) {
        text.splice(..0, *b"\x1cts\x1f\x1cte\x1f");
    }
    if maths && text.ends_with(WORDS.1) {
        text.extend_from_slice(b"\x1cts\x1f\x1cte\x1f");
    }
    if !maths {
        remove(&mut text, WORDS.0);
        remove(&mut text, WORDS.1);
    }
    Ok((text, error))
}

/// One rule script over the text; a script that cannot be read or run is reported and the text kept.
fn run_script(files: &dyn Files, name: &str, text: &mut Vec<u8>, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)) {
    match files.rule_script(name) {
        Ok(mut s) => match s.run(text) {
            Ok(t) => *text = t,
            Err(e) => errors.push(format!("{name}: {e}")),
        },
        Err(e) => errors.push(format!("{name}: {e}")),
    }
    progress(name, text.len());
}

/// The scrub rules the style map leaves (postxmlproc), when there are any.
fn scrub(rules: &str, text: &mut Vec<u8>, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)) {
    if rules.is_empty() {
        return;
    }
    match RuleScript::from_bytes(rules.as_bytes(), None) {
        Ok(mut s) => match s.run(text) {
            Ok(t) => *text = t,
            Err(e) => errors.push(format!("style map rules: {e}")),
        },
        Err(e) => errors.push(format!("style map rules: {e}")),
    }
    progress("style map rules", text.len());
}

/// The style maps of the OpenDocument and DAISY recipes (shipped as tables/import, in the tag processor's XML form).
const OPENDOCUMENT_MAP: &str = include_str!("../../../tables/import/opendocument-styles.xml");
const DAISY_MAP: &str = include_str!("../../../tables/import/daisy-styles.xml");

/// What the HTML, OpenDocument, Excel and DAISY recipes run after the tag processor: their scripts, the character
/// map, the Han script, the character step (with `apostrophe` as its override) and the quotes script, the
/// hyperlinks step, the optional tables script and spaces normalised three times.
#[allow(clippy::too_many_arguments)]
fn sgml_tail(
    mut text: Vec<u8>,
    scripts: &[&str],
    apostrophe: Option<char>,
    opt: &crate::word::Options,
    unknown: u8,
    files: &dyn Files,
    out: &mut Imported,
    progress: &mut dyn FnMut(&str, usize),
) {
    for name in scripts {
        run_script(files, name, &mut text, &mut out.errors, progress);
    }
    text = marks_written(text, files, opt, &mut out.errors);
    text = unimap(text, unknown, files, &mut out.errors, progress);
    han_script(files, &mut text, &mut out.errors, opt, progress);
    // utf8dusci: the quotes classed by their neighbours, with the recipe's apostrophe override if any.
    text = quotes_to_internal(&text, apostrophe, unknown);
    progress("utf8dusci", text.len());
    run_script(files, "word-quotes.rules", &mut text, &mut out.errors, progress);
    text = crate::word::hyperlinks(&text, opt.hyperlinks, opt.remove_duplicates, opt.tag_mode());
    progress("hyperlinks", text.len());
    if let Ok(mut s) = files.rule_script("table-outline.rules") {
        match s.run(&text) {
            Ok(t) => text = t,
            Err(e) => out.errors.push(format!("table-outline.rules: {e}")),
        }
        progress("table-outline.rules", text.len());
    }
    for _ in 0..3 {
        run_script(files, "normalize-spaces.rules", &mut text, &mut out.errors, progress);
    }
    out.text = text;
}

/// The Word recipe (spec 28 section 3 and 15): the package through the stylesheet's rules, the page-break fix, the
/// run combining, the control-character step and the tag processor (`word::import`), then the style map's scrub
/// rules, the tag, entity, character, element, emphasis and code scripts, the character map, the Han and kana
/// scripts, the character step with its apostrophe override (U+0027 to U+02BC) and the quotes script, the
/// publishers' page script when print pages are the publishers', the user codes script when codes are allowed,
/// the hyperlinks step, the math spacing scripts when spaces are added, the function spacing script, the dashes
/// script when dash spaces are removed, the tables script, spaces normalised three times, the post-import clean-up
/// script, the math scripts by the document's styles with the text reversed between them, and the end-of-text
/// scripts (a page break at the very end dropped).
fn docx(bytes: &[u8], opt: &crate::word::Options, map: &str, unknown: u8, files: &dyn Files, out: &mut Imported, progress: &mut dyn FnMut(&str, usize)) {
    let script = |name: &str, text: &mut Vec<u8>, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)| run_script(files, name, text, errors, progress);
    let map_text = match files.word_map(map) {
        Ok(t) => t,
        Err(e) => {
            out.errors.push(e);
            String::new()
        }
    };
    let processed = match crate::word::import(bytes, &map_text, opt) {
        Ok(p) => p,
        Err(e) => {
            out.errors.push(e);
            return;
        }
    };
    let mut text = processed.text.into_bytes();
    progress("tag processor", text.len());
    scrub(&processed.scrub_rules, &mut text, &mut out.errors, progress);
    for name in ["word-tags.rules", "word-entities.rules", "word-chars.rules", "word-elements.rules", "word-emphasis.rules", "word-codes.rules"] {
        script(name, &mut text, &mut out.errors, progress);
    }
    word_tail(text, opt, unknown, true, files, out, progress);
    formulas_step(&processed.formulas, opt, files, out, progress);
}

/// The Word recipes from the character map on (imp-docx, and imp-doc without the kana script, spec B20.1).
fn word_tail(text: Vec<u8>, opt: &crate::word::Options, unknown: u8, kana: bool, files: &dyn Files, out: &mut Imported, progress: &mut dyn FnMut(&str, usize)) {
    let script = |name: &str, text: &mut Vec<u8>, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)| run_script(files, name, text, errors, progress);
    let text = marks_written(text, files, opt, &mut out.errors);
    let mut text = unimap(text, unknown, files, &mut out.errors, progress);
    han_script(files, &mut text, &mut out.errors, opt, progress);
    if kana {
        script("word-kana.rules", &mut text, &mut out.errors, progress);
    }
    // utf8dusci(U+02BC,U+2018,U+2019): the apostrophe override only, the quotes classed by their neighbours.
    text = quotes_to_internal(&text, Some('\u{2bc}'), unknown);
    progress("utf8dusci", text.len());
    script("word-quotes.rules", &mut text, &mut out.errors, progress);
    if opt.print_pages == crate::word::PrintPages::Publishers {
        script("word-publisher-pages.rules", &mut text, &mut out.errors, progress);
    }
    if opt.codes {
        script("word-user-codes.rules", &mut text, &mut out.errors, progress);
    }
    text = spacing_tail(text, opt, files, &mut out.errors, progress);
    script("word-post.rules", &mut text, &mut out.errors, progress);
    text = math_tail(text, opt, true, files, &mut out.errors, progress);
    script("end-of-text-1.rules", &mut text, &mut out.errors, progress);
    script("end-of-text-2.rules", &mut text, &mut out.errors, progress);
    out.text = text;
}

/// The character map step.
fn unimap(text: Vec<u8>, unknown: u8, files: &dyn Files, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)) -> Vec<u8> {
    let text = match files.unimap_tables() {
        Ok(tables) => {
            let refs: Vec<(&str, &[u8])> = tables.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
            crate::unimap::UniMap::read(&refs).map(&text, -1, unknown)
        }
        Err(e) => {
            errors.push(format!("unimap: {e}"));
            text
        }
    };
    progress("unimap", text.len());
    text
}

/// What the Word, Pages, WordPerfect, HWP and LaTeX recipes share after their own steps: the hyperlinks step, the
/// math spacing scripts when spaces are added, the function spacing script, the dashes script when dash spaces are
/// removed, the tables script (optional in the recipes and shipped, so it runs) and spaces normalised three times.
fn spacing_tail(mut text: Vec<u8>, opt: &crate::word::Options, files: &dyn Files, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)) -> Vec<u8> {
    let mut script = |name: &str, text: &mut Vec<u8>, progress: &mut dyn FnMut(&str, usize)| run_script(files, name, text, errors, progress);
    text = crate::word::hyperlinks(&text, opt.hyperlinks, opt.remove_duplicates, opt.tag_mode());
    progress("hyperlinks", text.len());
    if opt.add_spaces {
        script("word-math-spacing.rules", &mut text, progress);
        script("word-math-spacing-2.rules", &mut text, progress);
    }
    script("word-functions.rules", &mut text, progress);
    if opt.remove_dash_spaces {
        script("word-dashes.rules", &mut text, progress);
    }
    script("word-tables.rules", &mut text, progress);
    for _ in 0..3 {
        script("normalize-spaces.rules", &mut text, progress);
    }
    text
}

/// The math steps run by the styles of the document the import goes into (names matched without regard to case):
/// with math-NLE, the separation, math-NLE and (`ref_pages`, the Word recipe) reference page scripts; without it,
/// the scripts that take their codes out; the math styles script when the style math is there. The text is reversed
/// four times whatever runs between.
fn math_tail(mut text: Vec<u8>, opt: &crate::word::Options, ref_pages: bool, files: &dyn Files, errors: &mut Vec<String>, progress: &mut dyn FnMut(&str, usize)) -> Vec<u8> {
    let mut script = |name: &str, text: &mut Vec<u8>, progress: &mut dyn FnMut(&str, usize)| run_script(files, name, text, errors, progress);
    let has = |style: &str| opt.styles.iter().any(|s| s.eq_ignore_ascii_case(style));
    let nle = has("math-NLE");
    let reverse = |text: &mut Vec<u8>, progress: &mut dyn FnMut(&str, usize)| {
        *text = reversed(text);
        progress("reversed", text.len());
    };
    script(if nle { "math-separation-1.rules" } else { "math-separation-off.rules" }, &mut text, progress);
    reverse(&mut text, progress);
    if nle {
        script("math-separation-2.rules", &mut text, progress);
    }
    reverse(&mut text, progress);
    if has("math") {
        script("math-styles.rules", &mut text, progress);
        for (_, _, ueb, nemeth) in LYING {
            text = replaced(&text, &[b"\x1cq~", ueb.as_bytes(), b"\x1f"].concat(), &[b"\x1cq~", nemeth.as_bytes(), b"\x1f"].concat());
        }
    }
    if nle {
        script("math-nle-1.rules", &mut text, progress);
    }
    reverse(&mut text, progress);
    if nle {
        script("math-nle-2.rules", &mut text, progress);
    }
    reverse(&mut text, progress);
    // The page reference script runs only in the Word recipe; the LaTeX recipe has only the bridge script.
    if nle {
        if ref_pages {
            script("math-ref-pages.rules", &mut text, progress);
        }
    } else {
        script("math-bridge-off.rules", &mut text, progress);
    }
    text
}

/// The state the Han script (word-han-chars.rules) starts in, as the import job gives it (spec A15.11): 1 when the
/// step's text holds no character U+3400 to U+9FFF; else by the language: the document's print-to-braille table
/// with HanScriptAuto on (zhmpcp Mandarin, zhyjcp Cantonese, jakncp Japanese, korecp Korean, zhtwcp Zhuyin; another
/// table keeps HanScriptLanguage), else HanScriptLanguage; Mandarin gives 4 (Pinyin), Cantonese 5, Japanese 2,
/// Korean 3, Zhuyin 6, any other value 4.
pub fn han_start_state(text: &[u8], opt: &crate::word::Options) -> i32 {
    let all = String::from_utf8_lossy(text);
    if has_han(&all) { han_language(&all, opt) } else { 1 }
}

/// The state for the language of a text, with or without Chinese characters (`han_start_state`).
fn han_language(all: &str, opt: &crate::word::Options) -> i32 {
    let mut language = opt.han_language;
    if opt.han_auto {
        // BrailleCraft's own: a text with kana among its characters is Japanese and one with more Hangul than Chinese
        // characters Korean, whatever the setting says; a word or two of either in a Chinese text changes nothing.
        let count = |ranges: &[std::ops::RangeInclusive<char>]| all.chars().filter(|c| ranges.iter().any(|r| r.contains(c))).count();
        let han = count(&['\u{3400}'..='\u{9fff}']);
        if count(&['\u{3041}'..='\u{30ff}']) * 8 > han {
            language = 2;
        } else if count(&['\u{1100}'..='\u{11ff}', '\u{ac00}'..='\u{d7a3}']) > han {
            language = 3;
        }
    }
    if opt.han_auto {
        let table = opt.forward_table.to_ascii_lowercase();
        if let Some(n) = ["zhmpcp", "zhyjcp", "jakncp", "korecp", "zhtwcp"].iter().position(|t| *t == table) {
            language = n as u8;
        }
    }
    match language {
        1 => 5,
        2 => 2,
        3 => 3,
        4 => 6,
        _ => 4,
    }
}

/// The text with its full-width marks written as the ones a braille table knows (han_marks::marks), before the character
/// map, which knows no language; a Japanese text's kanji written in kana.
fn marks_written(mut text: Vec<u8>, files: &dyn Files, opt: &crate::word::Options, errors: &mut Vec<String>) -> Vec<u8> {
    match std::str::from_utf8(&text) {
        Ok(t) if crate::japanese::has_readings(t) && !is_japanese(t, opt) => text = crate::japanese::without_readings(t).into_bytes(),
        _ => {}
    }
    match std::str::from_utf8(&text) {
        Ok(t) if is_japanese(t, opt) => {
            match kana(&crate::han_marks::marks(t, JAPANESE, None), None, Marks::Plain, files) {
                Ok(kana) => without_first_spaces(kana.as_bytes()),
                Err(e) => {
                    errors.push(e);
                    text
                }
            }
        }
        Ok(t) if t.contains(|c| matches!(c, '\u{3000}'..='\u{301f}')) => crate::han_marks::marks(t, han_language(t, opt), None).into_bytes(),
        _ => text,
    }
}

/// Japanese text with its kanji written in kana, and spaces between the words. `before` is the character the text goes
/// in after, if it is known.
fn kana(text: &str, before: Option<char>, marks: Marks, files: &dyn Files) -> Result<String, String> {
    crate::japanese::with(|| files.japanese_words(), |words| crate::japanese::written(text, before, marks, words))
}

/// The Han script, run from the state han_start_state gives.
fn han_script(
    files: &dyn Files,
    text: &mut Vec<u8>,
    errors: &mut Vec<String>,
    opt: &crate::word::Options,
    progress: &mut dyn FnMut(&str, usize),
) {
    match files.rule_script(HAN_SCRIPT) {
        Ok(mut s) => match han_run(text, None, han_start_state(text, opt), &mut s) {
            Ok(t) if has_han(&String::from_utf8_lossy(text)) => {
                let state = han_start_state(text, opt);
                *text = without_first_spaces(&t);
                if state == JAPANESE {
                    kanji_notice(&String::from_utf8_lossy(text), errors);
                }
            }
            Ok(t) => *text = t,
            Err(e) => errors.push(format!("{HAN_SCRIPT}: {e}")),
        },
        Err(e) => errors.push(format!("{HAN_SCRIPT}: {e}")),
    }
    progress(HAN_SCRIPT, text.len());
}

/// The states of the Han script for a Japanese and for a Korean text.
const JAPANESE: i32 = 2;
const KOREAN: i32 = 3;

/// The code before a Cantonese syllable as the rules write it, the way a Word document holds a code typed in its text.
const WORD_SYLLABLE: &str = "[[*skn0*]]";

/// The codes in written-out text as a Word document holds a code typed in its text, for the steps a text file goes through.
fn codes_as_text(text: String) -> String {
    crate::edit_rules::WRITTEN.iter().fold(text, |t, code| t.replace(code, &format!("[[*{}*]]", &code[1..code.len() - 1])))
}

/// `codes_as_text` undone in internal text.
fn text_as_codes(text: Vec<u8>) -> Vec<u8> {
    let typed = crate::edit_rules::WRITTEN.map(|code| (codes_as_text(code.to_string()), code));
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_slice();
    while let Some(b) = rest.first() {
        match typed.iter().find(|(t, _)| *b == b'[' && rest.starts_with(t.as_bytes())) {
            Some((t, code)) => {
                out.extend_from_slice(code.as_bytes());
                rest = &rest[t.len()..];
            }
            None => {
                out.push(*b);
                rest = &rest[1..];
            }
        }
    }
    out
}

fn with_syllable_codes(text: Vec<u8>) -> Vec<u8> {
    let mark = WORD_SYLLABLE.as_bytes();
    if !text.windows(mark.len()).any(|w| w == mark) {
        return text;
    }
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.as_slice();
    while let Some(b) = rest.first() {
        if rest.starts_with(mark) {
            out.extend_from_slice(SYLLABLE.as_bytes());
            rest = &rest[mark.len()..];
            // The character map has made the raised number of the tone a power by now.
            let letters = rest.iter().take_while(|b| b.is_ascii_lowercase()).count();
            if let [0x1c, b'p', b's', 0x1f, tone @ b'1'..=b'6', 0x1c, b'p', b'e', 0x1f, ..] = &rest[letters..] {
                out.extend_from_slice(&rest[..letters]);
                let raised = ['\u{b9}', '\u{b2}', '\u{b3}', '\u{2074}', '\u{2075}', '\u{2076}'][usize::from(tone - b'1')];
                out.extend(crate::internal::encode_lossy(&raised.to_string(), b'*'));
                rest = &rest[letters + 9..];
            }
        } else {
            out.push(*b);
            rest = &rest[1..];
        }
    }
    out
}

/// The Han script over `text` from `state`. A Korean text's characters are first written with the readings the script
/// gives them, one reading each and no spaces inside a word (hanja.rs); `before` is the character the text goes in
/// after, if it is known.
fn han_run(text: &[u8], before: Option<char>, state: i32, script: &mut RuleScript) -> Result<Vec<u8>, crate::rule_script::ScriptError> {
    script.only_state(state);
    if state != KOREAN {
        // The Cantonese rules put a code before each syllable, as a Word document holds one typed in its text: a code in
        // every kind of file, and whatever is chosen for the codes a document's writer typed.
        let words = matches!(state, 4 | 6);
        let ready = if words { crate::han_marks::with_word_spaces(&String::from_utf8_lossy(text), before).into_bytes() } else { text.to_vec() };
        let written = script.run_from(&ready, state)?;
        return Ok(if words { crate::han_marks::without_joined(&String::from_utf8_lossy(&written)).into_bytes() } else { with_syllable_codes(written) });
    }
    let text = String::from_utf8_lossy(text);
    let mut each: Vec<char> = text.chars().filter(|c| crate::hanja::is_hanja(*c)).collect();
    each.sort_unstable();
    each.dedup();
    let lines: String = each.iter().flat_map(|c| [*c, '\n']).collect();
    let read = script.run_from(lines.as_bytes(), state)?;
    let readings = each
        .iter()
        .zip(crate::format::korean_syllables(&String::from_utf8_lossy(&read)).lines())
        .map(|(c, line)| (*c, line.split_whitespace().filter_map(|w| w.chars().next()).filter(|r| r != c).collect::<Vec<char>>()))
        .filter(|(_, r)| !r.is_empty())
        .collect();
    script.run_from(crate::hanja::written(&text, before, &readings).as_bytes(), state)
}

/// The message for a Japanese text that keeps kanji after all: those the dictionary has no reading for. The import then
/// does with them what Unknown Characters says.
fn kanji_notice(text: &str, errors: &mut Vec<String>) {
    if has_han(text) {
        errors.push(crate::tr!("This text has Japanese kanji that BrailleCraft's dictionary has no reading for. They come in as unknown characters."));
    }
}

/// The text without the space the Han script puts before a word that is the first of its paragraph, line, item or
/// cell. BrailleCraft's own: the original keeps it, so such a paragraph begins one cell further in than the others.
fn without_first_spaces(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let (mut first, mut i) = (true, 0);
    while i < text.len() {
        let b = text[i];
        if b == 0x1c {
            let end = text[i..].iter().position(|&b| b == 0x1f).map_or(text.len(), |k| i + k + 1);
            let name = &text[i + 1..end - 1];
            let starts = [&b"es~"[..], b"ee~", b"htb", b"tcs"].iter().any(|s| name.starts_with(s))
                || [&b"l"[..], b"p", b"pg", b">", b"<"].contains(&name)
                || name.strip_prefix(b"hl").is_some_and(|n| n.iter().all(u8::is_ascii_digit));
            // Another code, as for bold, stands before the word without being text.
            first |= starts;
            out.extend_from_slice(&text[i..end]);
            i = end;
            continue;
        }
        if !(first && b == b' ') {
            out.push(b);
            first = b == b'\n';
        }
        i += 1;
    }
    out
}

/// Whether each line of a text file is a whole paragraph: half of its text or more stands in lines of over 100 characters
/// with no wide gap in them, as the lines of a table have. BrailleCraft's own (the numbers too): the original takes
/// every text file for typed pages, and joins such lines, or the paragraphs of a whole page, into one paragraph.
fn lines_are_paragraphs(text: &str) -> bool {
    let (mut long, mut all) = (0, 0);
    for line in text.lines().map(str::trim) {
        let n = line.chars().count();
        all += n;
        if n > 100 && !line.contains("   ") {
            long += n;
        }
    }
    long > 0 && long * 2 >= all
}

/// Typed pages with some paragraphs of one line each: a line is longer than the 200 cells of the page the text importer
/// reads into. Each line of more than 100 characters is then a paragraph, with a blank line put between it and the next
/// (both numbers are BrailleCraft's own: the original joins such lines into one paragraph).
fn paragraphs_apart(text: String) -> String {
    let long = |l: &str, n: usize| l.trim_end().chars().nth(n).is_some();
    if !text.lines().any(|l| long(l, 200)) {
        return text;
    }
    let mut out = String::with_capacity(text.len() + 256);
    let mut before = "";
    for line in text.split_inclusive('\n') {
        if !before.trim().is_empty() && !line.trim().is_empty() && (long(before, 100) || long(line, 100)) {
            out.push('\n');
        }
        out.push_str(line);
        before = line;
    }
    out
}

/// A text file's Chinese characters written out as those of the other files are, each line with the room it begins
/// with. BrailleCraft's own: the original puts "*" for each.
fn han_lines(text: String, files: &dyn Files, opt: &crate::word::Options, errors: &mut Vec<String>) -> String {
    if !is_written_out(&text, opt) {
        return text;
    }
    let mut script = match files.rule_script(HAN_SCRIPT) {
        Ok(s) => s,
        Err(e) => {
            errors.push(format!("{HAN_SCRIPT}: {e}"));
            return text;
        }
    };
    let state = han_language(&text, opt);
    if is_japanese(&text, opt) {
        let mut out = kana_lines(&crate::han_marks::marks(&crate::japanese::aozora(&text), state, None), files).unwrap_or_else(|e| {
            errors.push(e);
            text
        });
        kanji_notice(&out, errors);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        return out;
    }
    let mut out = String::with_capacity(text.len() * 2);
    for line in text.split_inclusive('\n') {
        let words = line.trim_start();
        // The space the wide characters take has no other sign.
        out.push_str(&line[..line.len() - words.len()].replace('\u{3000}', "  "));
        out.push_str(&han_from(words, state, &mut script, None, files));
    }
    out
}

/// A Japanese text file's lines in kana, each a paragraph: lines that end at the same width, in the middle of a sentence
/// or a word, are one. BrailleCraft's own, the numbers too.
fn kana_lines(text: &str, files: &dyn Files) -> Result<String, String> {
    let width = |l: &str| l.chars().map(|c| if c.is_ascii() || matches!(c, '\u{ff61}'..='\u{ff9f}') { 1 } else { 2 }).sum::<usize>();
    let widest = text.lines().map(|l| width(l.trim_end())).max().unwrap_or(0);
    let mut out = String::with_capacity(text.len() * 2);
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let words = line.trim_start();
        out.push_str(&line[..line.len() - words.len()]);
        let mut whole = words.trim_end().to_string();
        let mut last = width(line.trim_end());
        // A mark that may not begin a line hangs over its end or takes a character with it to the next.
        while (40..=120).contains(&widest) && last + 6 >= widest && !whole.is_empty() {
            let Some(next) = lines.next_if(|n| n.starts_with(|c: char| !c.is_whitespace())) else { break };
            last = width(next.trim_end());
            whole.push_str(next.trim_end());
        }
        out.push_str(&kana(&whole, None, Marks::Plain, files)?);
        out.push('\n');
    }
    Ok(out)
}

/// The rule script that writes Chinese characters out (`han_written`).
pub const HAN_SCRIPT: &str = "word-han-chars.rules";

/// Whether the text holds a Chinese character the Han script writes out (U+3400 to U+9FFF).
pub fn has_han(text: &str) -> bool {
    text.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c))
}

/// Whether the text has kanji to be written in kana.
pub fn is_japanese(text: &str, opt: &crate::word::Options) -> bool {
    has_han(text) && han_language(text, opt) == JAPANESE
}

/// Whether typed or pasted text, or a text file's, has something `han_written` writes out.
pub fn is_written_out(text: &str, opt: &crate::word::Options) -> bool {
    text.chars().any(|c| crate::han_marks::is_written_out(c, if opt.han_auto { &opt.forward_table } else { "" }))
}

/// Whether the character `c` an input method hands over in a print document goes in together with those after it
/// (`waiting`: some before it are held already), so `han_written` gets the words whole: a character that is written out,
/// kana and full-width letters and numbers begin such a text, in Japanese a plain letter or number too, and anything
/// goes on with it, for the kana after a Chinese character tell how it is read.
pub fn is_held(c: char, waiting: bool, opt: &crate::word::Options) -> bool {
    waiting
        || matches!(c, '\u{3041}'..='\u{30ff}' | '\u{ff01}'..='\u{ff9f}')
        || is_written_out(c.encode_utf8(&mut [0; 4]), opt)
        || (c.is_ascii_alphanumeric() && han_language("", opt) == JAPANESE)
}

/// Typed or pasted text with its Chinese characters written as an imported file's are: the Han script (`script`,
/// the rule script `HAN_SCRIPT`, which the caller keeps loaded: reading it takes part of a second) from the state
/// `han_start_state` gives, so Pinyin for Mandarin, kana for Japanese (the dictionary comes from `files`), and full-width marks as `han_marks::marks` gives them. `before` is
/// the character the text goes in after, None at a line's start. The script puts a space before each word; the one that
/// would stand after a space, after an opening mark or at a line's start is left out.
/// Text with none of these characters, and text the script fails on, comes back as it is. (The owner's choice of
/// 2026-12-28; the reference puts "*" for each.)
pub fn han_written(text: &str, opt: &crate::word::Options, script: &mut RuleScript, before: Option<char>, files: &dyn Files) -> String {
    if !is_written_out(text, opt) {
        return text.to_string();
    }
    han_from(text, han_language(text, opt), script, before, files)
}

fn han_from(text: &str, state: i32, script: &mut RuleScript, before: Option<char>, files: &dyn Files) -> String {
    let text = &crate::han_marks::marks(text, state, before);
    if !has_han(text) {
        return if matches!(state, 4 | 6) { crate::han_marks::with_word_spaces(text, before) } else { text.to_string() };
    }
    if state == JAPANESE {
        return kana(text, before, Marks::Japanese, files).unwrap_or_else(|_| text.to_string());
    }
    let mut out = match han_run(text.as_bytes(), before, state, script).map(String::from_utf8) {
        Ok(Ok(t)) => t,
        _ => return text.to_string(),
    };
    if !text.contains("  ") {
        out = out.replace("  ", " ");
    }
    if !text.contains("\n ") {
        out = out.replace("\n ", "\n");
    }
    if crate::han_marks::begins_word(before) && !text.starts_with(' ') && out.starts_with(' ') {
        out.remove(0);
    }
    out
}

/// The Nemeth-in-UEB scripts: the first, the text reversed, the second on the reversed text, reversed back. In the
/// Orbit recipe the two scripts are optional (run when they are there).
fn nemeth(files: &dyn Files, text: &mut Vec<u8>, errors: &mut Vec<String>, optional: bool, progress: &mut dyn FnMut(&str, usize)) {
    for (k, name) in ["nemeth-in-ueb-1.rules", "nemeth-in-ueb-2.rules"].into_iter().enumerate() {
        if k == 1 {
            *text = reversed(text);
            progress("reversed", text.len());
        }
        match files.rule_script(name) {
            Ok(mut s) => match s.run(text) {
                Ok(t) => *text = t,
                Err(e) => errors.push(format!("{name}: {e}")),
            },
            Err(_) if optional => {}
            Err(e) => errors.push(format!("{name}: {e}")),
        }
        progress(name, text.len());
    }
    *text = reversed(text);
    progress("reversed", text.len());
}

/// The character step (utf8dusci) over the UTF-8 text the character map gives: the quote forms, then as for coded
/// text in UTF-8 (a byte order mark at the start dropped, the zero-width joiners taken out unless after the
/// Malayalam virama, each character encoded), in one pass over the characters with no whole-text string between
/// the steps.
fn quotes_to_internal(text: &[u8], apostrophe: Option<char>, unknown: u8) -> Vec<u8> {
    let unicode = String::from_utf8_lossy(text);
    let mut chars = crate::word::quote_forms_chars(&unicode, apostrophe, None, None).peekable();
    if chars.peek() == Some(&'\u{feff}') {
        chars.next();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut prev = '\0';
    let mut one = [0u8; 4];
    for c in chars {
        if c != '\u{200d}' || prev == '\u{0d4d}' {
            encode_char(&mut out, c, &mut one, unknown);
        }
        prev = c;
    }
    out
}

/// One character as internal text; a character with no internal code becomes "*", nothing or "{U+XXXX}" as
/// `unknown` says.
fn encode_char(out: &mut Vec<u8>, c: char, one: &mut [u8; 4], unknown: u8) {
    match crate::internal::encode(c.encode_utf8(one)) {
        Ok(b) => out.extend_from_slice(&b),
        Err(_) => match unknown {
            0 => out.push(b'*'),
            1 => {}
            _ => out.extend_from_slice(format!("{{U+{:04X}}}", c as u32).as_bytes()),
        },
    }
}

/// Coded text as internal text: decoded in its code page (a byte order mark at the start dropped), each zero-width
/// joiner taken out unless it follows the Malayalam virama, then encoded; a character with no internal code becomes
/// "*", nothing or "{U+XXXX}" as `unknown` says.
fn coded_text_bytes(bytes: &[u8], page: &str, unknown: u8) -> Vec<u8> {
    let text = crate::codepages::decode(page, bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    // The joiners are taken out and the characters encoded in one pass: no kept copy of the text.
    let mut out = Vec::with_capacity(text.len());
    let mut prev = '\0';
    let mut one = [0u8; 4];
    for c in text.chars() {
        if c != '\u{200d}' || prev == '\u{0d4d}' {
            encode_char(&mut out, c, &mut one, unknown);
        }
        prev = c;
    }
    out
}

/// Internal text with its codes in reverse order: each two-byte code stays one code, and a format code (0x1C to the
/// next 0x1F) stays whole and in its own order.
pub fn reversed(bytes: &[u8]) -> Vec<u8> {
    // One bit per byte says whether a unit (a byte, or a two-byte code with its first byte) starts there: an
    // eighth of the text, where a slice per unit would be sixteen times it (a large book is reversed twice).
    let mut starts = vec![0u8; bytes.len() / 8 + 1];
    let mut i = 0;
    while i < bytes.len() {
        starts[i / 8] |= 1 << (i % 8);
        i += if crate::internal::is_first_byte(bytes[i]) && i + 1 < bytes.len() { 2 } else { 1 };
    }
    let is_start = |i: usize| starts[i / 8] & (1 << (i % 8)) != 0;
    // The start of the unit that ends at `end`.
    let unit_start = |end: usize| if end >= 2 && !is_start(end - 1) { end - 2 } else { end - 1 };
    let mut out = Vec::with_capacity(bytes.len());
    let mut end = bytes.len();
    while end > 0 {
        let start = unit_start(end);
        if bytes[start..end] == [0x1f] {
            // Back to the code's start, written forward.
            let mut s = start;
            while s > 0 && bytes[s..unit_end(bytes, s, &is_start)] != [0x1c] {
                s = unit_start(s);
            }
            out.extend_from_slice(&bytes[s..end]);
            end = s;
        } else {
            out.extend_from_slice(&bytes[start..end]);
            end = start;
        }
    }
    out
}

/// The end of the unit that starts at `start`, given the unit-start map.
fn unit_end(bytes: &[u8], start: usize, is_start: &dyn Fn(usize) -> bool) -> usize {
    if start + 1 < bytes.len() && !is_start(start + 1) {
        start + 2
    } else {
        start + 1
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The shipped tables folder as the import chain's files (other modules' tests use it too).
    pub(crate) struct Shipped;

    fn tables() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tables")
    }

    impl Files for Shipped {
        fn scan_table(&self, name: &str) -> Result<Vec<u8>, String> {
            std::fs::read(tables().join("scan").join(name)).map_err(|e| e.to_string())
        }
        fn rule_script(&self, name: &str) -> Result<RuleScript, String> {
            RuleScript::open(&tables().join("rule-scripts").join(name)).map_err(|e| e.to_string())
        }
        fn unimap_tables(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
            UNIMAP_TABLES
                .iter()
                .map(|n| std::fs::read(tables().join("unimap").join(n)).map(|b| (n.to_string(), b)).map_err(|e| e.to_string()))
                .collect()
        }
        fn japanese_words(&self) -> Result<Vec<u8>, String> {
            std::fs::read(tables().join("japanese/words.dic")).map_err(|e| e.to_string())
        }
        fn word_map(&self, name: &str) -> Result<String, String> {
            std::fs::read(tables().join("word-styles").join(format!("{name}.map"))).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string())
        }
    }

    /// Text files: each in its own encoding, letters above ASCII kept, Chinese written out, a paragraph to a line.
    #[test]
    fn text_files_keep_their_letters() {
        let page = |p: &str, bytes: &[u8]| {
            let got = run(bytes, &Recipe::FormattedText(Default::default(), p.into(), 0), &Shipped);
            assert!(got.errors.is_empty(), "{:?}", got.errors);
            crate::internal::decode(&got.text)
        };
        let line = "Le caf\u{e9} o\u{f9} \u{41f}\u{440}\u{438} \u{65e5} \u{101}.\r\n";
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(line.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(crate::filekind::detect("a.txt", &wide), crate::filekind::FileKind::FormattedText);
        for text in [page("WINDOWS-1252", line.as_bytes()), page("WINDOWS-1252", &wide), page("UTF-16LE", line.as_bytes())] {
            assert!(text.contains("Le caf\u{e9} o\u{f9} \u{41f}\u{440}\u{438} r\u{ec} \u{101}."), "{text:?}");
        }
        assert!(page("WINDOWS-1252", b"Le caf\xe9 o\xf9 il est.\r\n").contains("caf\u{e9} o\u{f9} il"));
        assert!(page("WINDOWS-1251", b"\xcf\xf0\xe8 \xcf\xf0\xe8.\r\n").contains("\u{41f}\u{440}\u{438} \u{41f}"));
        let long = format!("A {}\nB {}\n", "word ".repeat(60), "word ".repeat(60));
        assert_eq!(page("WINDOWS-1252", long.as_bytes()).matches("es~para").count(), 2);
        // A blank line between, over more than one page of the text importer.
        let many: String = (1..=120).map(|i| format!("Number {i} {}ends.\n\n", "of the lines ".repeat(1 + i * 7 % 12))).collect();
        let text = page("WINDOWS-1252", many.as_bytes());
        for i in 1..=120 {
            assert!(text.contains(&format!("\u{1c}es~para.\u{1f}Number {i} ")), "{i} {text:?}");
        }
    }

    /// The space the Han script puts before a word is left out at the start of a paragraph, an item or a line.
    #[test]
    fn a_first_chinese_word_has_no_space_before_it() {
        let t = without_first_spaces(b"\x1ces~para.\x1f\x1cfts~b\x1f a b\x1cl\x1f c\x1chl1\x1f d\x1cfte~b\x1f e\n f");
        assert_eq!(t, b"\x1ces~para.\x1f\x1cfts~b\x1fa b\x1cl\x1fc\x1chl1\x1fd\x1cfte~b\x1f e\nf");
    }

    #[test]
    fn han_script_start_state_follows_the_text_and_the_settings() {
        let korean = crate::word::Options { han_auto: false, han_language: 3, ..crate::word::Options::default() };
        let han = "\u{4e00}".as_bytes();
        assert_eq!(han_start_state(han, &korean), 3);
        // From state 3 the Korean rules are applied.
        let (mut text, mut errors) = (han.to_vec(), Vec::new());
        han_script(&Shipped, &mut text, &mut errors, &korean, &mut |_, _| {});
        assert!(errors.is_empty(), "{errors:?}");
        assert!(String::from_utf8_lossy(&text).contains('\u{110b}'), "{:?}", String::from_utf8_lossy(&text));
        // No Han character: state 1, the text unchanged.
        assert_eq!(han_start_state(b"abc", &korean), 1);
        let (mut plain, mut errors) = (b"abc".to_vec(), Vec::new());
        han_script(&Shipped, &mut plain, &mut errors, &korean, &mut |_, _| {});
        assert_eq!(plain, b"abc");
        // HanScriptAuto with the table zhmpcp: Mandarin (state 4) whatever the language setting.
        let auto = crate::word::Options { han_auto: true, forward_table: "ZHMPCP".into(), ..korean };
        assert_eq!(han_start_state(han, &auto), 4);
        assert_eq!(han_start_state(han, &crate::word::Options { forward_table: "zhtwcp".into(), ..auto.clone() }), 6);
        let other = crate::word::Options { forward_table: "amerc".into(), ..auto };
        assert_eq!(han_start_state(han, &other), 3);
        // With no such table a Japanese or a Korean text is known by its letters, and one kana is not enough.
        let mandarin = crate::word::Options { han_language: 0, ..other };
        assert_eq!(han_start_state(han, &mandarin), 4);
        assert_eq!(han_start_state("\u{65e5}\u{672c}\u{8a9e}\u{3092}".as_bytes(), &mandarin), 2);
        assert_eq!(han_start_state("\u{ac00}\u{ac00}\u{4e00}".as_bytes(), &mandarin), 3);
        assert_eq!(han_start_state(("\u{4e00}".repeat(20) + "\u{306e}").as_bytes(), &mandarin), 4);
    }

    #[test]
    fn typed_chinese_is_written_as_pinyin() {
        let mandarin = crate::word::Options { han_auto: false, han_language: 0, ..crate::word::Options::default() };
        let mut script = Shipped.rule_script(HAN_SCRIPT).unwrap();
        // The loaded script serves call after call.
        for _ in 0..2 {
            assert_eq!(han_written("\u{4f60}\u{597d}", &mandarin, &mut script, Some('a'), &Shipped), " n\u{1d0}h\u{1ce}o");
            assert_eq!(han_written("\u{4f60}\u{597d}", &mandarin, &mut script, None, &Shipped), "n\u{1d0}h\u{1ce}o");
            assert_eq!(han_written("ab\u{4f60}\u{597d}\u{4e2d}\u{6587} cd", &mandarin, &mut script, Some('a'), &Shipped), "ab n\u{1d0}h\u{1ce}o zh\u{14d}ngw\u{e9}n cd");
            assert_eq!(han_written("ab \u{4f60}\u{597d}", &mandarin, &mut script, Some('a'), &Shipped), "ab n\u{1d0}h\u{1ce}o");
            assert_eq!(han_written("x\n\u{4e2d}\ny", &mandarin, &mut script, Some('a'), &Shipped), "x\nzh\u{14d}ng\ny");
        }
        let at = std::time::Instant::now();
        han_written("\u{4e2d}", &mandarin, &mut script, Some('a'), &Shipped);
        assert!(at.elapsed().as_millis() < 200, "{:?}", at.elapsed());
        assert_eq!(han_written("abc", &mandarin, &mut script, None, &Shipped), "abc");
        // What an input method hands over is held to its end, kana and all.
        let japanese = crate::word::Options { forward_table: "jakncp".into(), ..crate::word::Options::default() };
        let held = |text: &str, opt| text.chars().enumerate().filter(|(i, c)| is_held(*c, *i > 0, opt)).count();
        assert_eq!(held("\u{79c1}\u{306f}2\u{4eba}", &japanese), 4);
        assert_eq!(held("\u{304a}\u{8336}", &japanese), 2);
        assert!(is_held('3', false, &japanese) && !is_held('\u{e9}', false, &japanese));
        assert!(is_held('\u{4f60}', false, &mandarin) && !is_held('3', false, &mandarin) && is_held('3', true, &mandarin));
        // A sentence handed over a phrase at a time.
        let mut typed = String::new();
        for phrase in ["私は", "学校へ", "行きます。", "私は", "3人の", "お茶を", "飲んだ", "。", "2", "人だ"] {
            let put = han_written(phrase, &japanese, &mut script, typed.chars().last(), &Shipped);
            typed.push_str(&put);
        }
        assert_eq!(typed, "ワタシワ ガッコーエ イキマス。 ワタシワ 3ニンノ オチャヲ ノンダ。2ニンダ");
        // The common reading of a character by itself, \u{fc} kept after n and l, and an apostrophe before a syllable
        // that starts with a vowel.
        for (han, pinyin) in [
            ("他说中国人都好。", "tā shuō zhōngguórén dōu hǎo."),
            ("女儿旅行", "nǚ'ér lǚxíng"),
            ("绿色法律", "lǜsè fǎlǜ"),
            ("方案", "fāng'àn"),
            ("花儿", "huār"),
        ] {
            assert_eq!(han_written(han, &mandarin, &mut script, None, &Shipped), pinyin);
        }
        let taiwan = crate::word::Options { han_auto: true, forward_table: "zhtwcp".into(), ..mandarin.clone() };
        assert_eq!(han_written("女儿", &taiwan, &mut script, None, &Shipped), "ㄋㄩˇㄦˊ");
        // Every character of the Pinyin is one a document holds.
        assert!(han_written("\u{4f60}\u{597d}\u{4e2d}\u{6587}", &mandarin, &mut script, Some('a'), &Shipped).chars().all(|c| crate::internal::code_of(c).is_some()));
        // Korean words stay whole, each character with one reading.
        let korean = crate::word::Options { han_language: 3, ..mandarin.clone() };
        assert_eq!(han_written("\u{9ede}\u{5b57}", &korean, &mut script, Some('a'), &Shipped), "\u{110c}\u{1165}\u{11b7}\u{110c}\u{1161}");
        assert_eq!(han_written("\u{4e0d}\u{53ef}\u{80fd}", &korean, &mut script, None, &Shipped), "\u{1107}\u{116e}\u{11af}\u{1100}\u{1161}\u{1102}\u{1173}\u{11bc}");
        // A character with no reading stays, whatever language was read before.
        let read = |language: u8, text: &str, script: &mut RuleScript| {
            han_written(text, &crate::word::Options { han_language: language, ..mandarin.clone() }, script, None, &Shipped)
        };
        assert_eq!(read(3, "\u{4f60}\u{597d}", &mut script), "\u{4f60}\u{1112}\u{1169}");
        assert_eq!(read(2, "私は学校へ行く", &mut script), "ワタシワ ガッコーエ イク");
        // Cantonese: a code before each syllable, in what is typed and in every kind of file.
        let cantonese = read(1, "\u{4f60}\u{597d} a", &mut script);
        assert_eq!(cantonese, "\u{1c}skn0\u{1f}nei\u{2075}\u{1c}skn0\u{1f}hou\u{b2} a");
        for put in [crate::edit_rules::letters(&cantonese, None), crate::edit_rules::pasted(&cantonese, None, None)] {
            assert_eq!((put.text.as_str(), put.codes.len()), ("[skn0]nei\u{2075}[skn0]hou\u{b2} a", 2));
        }
        assert_eq!(read(0, "\u{4f60}\u{597d}", &mut script), "n\u{1d0}h\u{1ce}o");
        let opt = crate::word::Options { han_auto: false, han_language: 1, codes: false, ..crate::word::Options::default() };
        let page = "<html><body><p>\u{4f60}\u{597d} a</p></body></html>";
        for (file, recipe) in [("\u{4f60}\u{597d} a", Recipe::FormattedText(opt.clone(), "UTF-8".into(), 0)), ("\u{4f60}\u{597d} a", Recipe::CodedText(opt.clone(), "UTF-8".into(), 0)), (page, Recipe::Html(opt.clone(), 0))] {
            let text = crate::internal::decode(&run(file.as_bytes(), &recipe, &Shipped).text);
            assert!(text.contains("\u{1c}skn0\u{1f}nei") && !text.contains("[["), "{text:?}");
        }
    }

    /// Every sample Word document (BC_DOCX_SAMPLES) goes through the whole recipe with the default map and every
    /// shipped map loads; the result holds text and style codes and no step fails.
    #[test]
    fn the_sample_word_documents_import() {
        for m in WORD_MAPS {
            assert!(Shipped.word_map(m).is_ok(), "{m}");
            crate::word::StyleMap::from_text(&Shipped.word_map(m).unwrap()).unwrap_or_else(|e| panic!("{m}: {e}"));
        }
        let Ok(dir) = std::env::var("BC_DOCX_SAMPLES") else { return };
        let mut count = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("docx") {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let got = run(&bytes, &Recipe::Docx(crate::word::Options::default(), "default".into(), 0), &Shipped);
            assert!(got.errors.is_empty(), "{}: {:?}", path.display(), got.errors);
            assert!(got.text.contains(&0x1c) && got.text.iter().any(|b| b.is_ascii_alphabetic()), "{}: {:?}", path.display(), String::from_utf8_lossy(&got.text[..got.text.len().min(200)]));
            count += 1;
        }
        assert!(count > 0, "no sample Word documents in {dir}");
    }

    /// An RTF file (plan line D7) goes through the .doc import's writer and the Word recipe's steps: a stylesheet
    /// heading takes h1., emphasis the emphasis codes, \'hh and \uN text their characters (the \uN fallback skipped),
    /// a hyperlink its text and URL with the space after it kept, a table the outline style the .doc import gives
    /// tables.
    #[test]
    fn an_rtf_file_imports() {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.rtf")).unwrap();
        let got = run(&bytes, &Recipe::Rtf(crate::word::Options::default(), "default".into(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = crate::internal::decode(&got.text);
        assert!(text.starts_with("\x1ces~h1.\x1fCaf\u{e9} Notes\x1cee~h1.\x1f\x1ces~para.\x1fThis is \x1cfts~b\x1fbold\x1cfte~b\x1f, this is \x1cfts~i\x1fitalic\x1cfte~i\x1f, and this is \u{20ac} money."), "{text}");
        assert!(text.contains("Visit the site (\x1ccbi\x1f\x1cwb-cb\x1fhttps://example.org/\x1ctxi\x1f\x1cwb\x1f) today."), "{text}");
        assert!(text.contains("First") && text.contains("Fourth") && text.ends_with("The end.\x1cee~para.\x1f"), "{text}");
    }

    /// A PowerPoint presentation (plan line D8): its slides through the HTML chain, the speaker notes only when
    /// asked for, each slide's number a print page number when print page numbers are kept.
    #[test]
    fn a_powerpoint_presentation_imports() {
        let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.pptx")).unwrap();
        let got = run(&bytes, &Recipe::Pptx(crate::word::Options::default(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = crate::internal::decode(&got.text);
        assert!(text.contains("\x1ces~h1.\x1fFire Safety\x1cee~h1.\x1f\x1ces~para.\x1fStaff training, 2026\x1cee~para.\x1f"), "{text}");
        assert!(text.contains("\x1ces~h2.\x1fBefore you leave\x1cee~h2.\x1f\x1ces~list.\x1f\x1chl1\x1fClose the doors"), "{text}");
        assert!(text.contains("Map of the exits") && text.contains("Do not run") && text.contains("Spare slide"), "{text}");
        assert!(!text.contains("lifts"), "{text}");
        let opt = crate::word::Options { slide_notes: true, print_pages: crate::word::PrintPages::Scanned, ..Default::default() };
        let got = run(&bytes, &Recipe::Pptx(opt, 0), &Shipped);
        let text = crate::internal::decode(&got.text);
        println!("{text:?}");
        assert!(text.contains("Remind everyone about the lifts."), "{text}");
    }

    /// An InDesign file (plan line D13): turned into IDML, its stories through the HTML chain, each page's name a print
    /// page number when print page numbers are kept.
    #[cfg(feature = "indesign")]
    #[test]
    fn an_indesign_document_imports() {
        use std::io::Read as _;
        let packed = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.indd.gz")).unwrap();
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(&packed[..]).read_to_end(&mut bytes).unwrap();
        let html_breaks = crate::idml::read(&bytes).unwrap().matches("<br/>").count();
        assert!(html_breaks > 0);
        let got = run(&bytes, &Recipe::Idml(crate::word::Options::default(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = crate::internal::decode(&got.text);
        assert!(text.contains("\u{c0}\u{c1}\u{c2}\u{c3}\u{c4}\u{c5}") && !text.contains("bc:page"), "{text}");
        let opt = crate::word::Options { print_pages: crate::word::PrintPages::Scanned, ..Default::default() };
        let paged = crate::internal::decode(&run(&bytes, &Recipe::Idml(opt, 0), &Shipped).text);
        assert!(paged.len() > text.len() && !paged.contains("bc:page"), "{paged}");
        assert_eq!(text.matches("\x1ces~br\x1f").count(), html_breaks, "{text}");
        assert!(!text.contains("br/"), "{text}");
    }

    /// A line break is the style br, or the new line code in a template without that style.
    #[test]
    fn line_breaks_without_the_style() {
        let text = |styles: &[&str]| {
            let opt = crate::word::Options { styles: styles.iter().map(|s| s.to_string()).collect(), ..crate::word::Options::default() };
            crate::internal::decode(&run(b"One +\ntwo\n", &Recipe::AsciiDoc(opt, 0), &Shipped).text)
        };
        assert!(text(&["para.", "br"]).contains("One\x1ces~br\x1ftwo"));
        assert!(text(&["para."]).contains("One\x1c<\x1ftwo"));
    }

    /// MathML, AsciiMath, Markdown and LaTeX formulas come to the same codes (plan line D19), by the template's maths:
    /// words at a formula's end are closed, and primes are primes.
    #[test]
    fn formulas_of_every_kind_come_to_the_same_codes() {
        let read = |bytes: &str, recipe: &dyn Fn(crate::word::Options) -> Recipe, styles: &[&str]| {
            let opt = crate::word::Options { styles: styles.iter().map(|s| s.to_string()).collect(), ..Default::default() };
            let got = run(bytes.as_bytes(), &recipe(opt), &Shipped);
            assert!(got.errors.is_empty(), "{:?}", got.errors);
            crate::internal::decode(&got.text).replace('\x1c', "[").replace('\x1f', "]")
        };
        let mathml = "<math><mi>x</mi><mo>=</mo><mfrac><msup><mi>f</mi><mo>″</mo></msup><mn>2</mn></mfrac><mtext> if all</mtext></math>";
        for (styles, maths) in [
            (&[][..], "[ts]x=[fs]f′′[fl]2[fe][te] if all"),
            (&["math", "math-NLE"][..], "[es~math]x=[fs]f′′[fl]2[fe][es~math-TextInMath] if all[ee~math-TextInMath][ee~math]"),
        ] {
            let want = format!("[tcs][es~para.]{maths}[ee~para.][tce]");
            assert_eq!(read(mathml, &|o| Recipe::MathMl(o, 0), styles), want);
            assert_eq!(read("x = (f'')/2 \" if all\"", &|o| Recipe::AsciiMath(o, 0), styles), want);
            assert_eq!(read("$x=\\frac{f''}{2}\\text{ if all}$", &|o| Recipe::Markdown(o, 0), styles), want);
            assert_eq!(read("\\begin{document}$x=\\frac{f''}{2}\\text{ if all}$\\end{document}", &|o| Recipe::Latex(o, 0), styles), want);
            // A brace over a formula and a bracket under one: named in UEB, the code's own signs in Nemeth.
            let lying = read("\\begin{document}$\\overbrace{ab}+\\underbracket{cd}$\\end{document}", &|o| Recipe::Latex(o, 0), styles);
            let (over, under) = if styles.is_empty() { ("[q~@$overbrace:]", "[q~@$underbracket:]") } else { ("[q~.(]", "[q~@)]") };
            assert!(lying.contains(&format!("ab[os]{over}[oe]")) && lying.contains(&format!("cd[us]{under}[ue]")), "{lying}");
        }
    }

    /// A BrailleBlaster file both ways (plan line D17), and Unicode braille text through the formatted braille recipe.
    #[test]
    fn brailleblaster_files_import() {
        use crate::bbx::tests::{NOW, TWO};
        let word = crate::word::Options::default;
        let read = |bytes: &[u8], recipe: Recipe| {
            let got = run(bytes, &recipe, &Shipped);
            assert!(got.errors.is_empty(), "{:?}", got.errors);
            crate::internal::decode(&got.text).replace('\x1c', "[").replace('\x1f', "]")
        };
        let print = read(NOW.as_bytes(), Recipe::Bbx(word(), 0));
        for part in ["[es~pagenum]iv[ee~pagenum][es~h1.]Birds & bees[ee~h1.]", "[hl1]Exit[hl2]North[hl1]1[hl2]2", "Half [ts][fs]1[fl]2[fe][te]", "[es~li2.]Inner[ee~li2.]"] {
            assert!(print.contains(part), "{part}\n{print}");
        }
        let settings = braide::Settings::default;
        let opt = crate::word::Options { styles: vec!["h1.".into(), "para.".into()], ..word() };
        let braille = read(TWO.as_bytes(), Recipe::BbxBraille(opt, settings()));
        assert!(braille.contains(",! ne/[ee~h1.][es~para.]^1big cat4"), "{braille}");
        let zip = |name: &str, bytes: &[u8]| crate::docx::deflated_zip(&[("bbx_location", &b"a.bbx"[..]), ("a.bbx", NOW.as_bytes()), (name, bytes)]);
        let pef = "<pef xmlns=\"http://www.daisy.org/ns/2008/pef\"><body><volume cols=\"40\" rows=\"25\"><section><page><row>\u{2800}\u{2820}\u{2801}</row><row>\u{2803}</row></page><page><row>\u{2809}</row></page></section></volume></body></pef>";
        assert_eq!(read(&zip("document.pef", pef.as_bytes()), Recipe::BbxBraille(word(), settings())), " ,a[<]b[pg]c");
        let brf = read(b"  ,! cat\n,! cat sat\n", Recipe::FormattedBraille(settings()));
        assert_eq!(read(&zip("document.brf", b"  ,! cat\n,! cat sat\n"), Recipe::BbxBraille(word(), settings())), brf);
        let unicode = "\u{2800}\u{2800}\u{2820}\u{282e}\u{2800}\u{2809}\u{2801}\u{281e}\n\u{2820}\u{282e}\u{2800}\u{2809}\u{2801}\u{281e}\u{2800}\u{280e}\u{2801}\u{281e}\n";
        assert_eq!(read(unicode.as_bytes(), Recipe::FormattedBraille(settings())), brf);
    }

    /// Every sample RTF file (BC_RTF_SAMPLES, such as the RTF files the original program installs) imports with no
    /// step failing and gives text.
    #[test]
    fn the_sample_rtf_files_import() {
        let Ok(dir) = std::env::var("BC_RTF_SAMPLES") else { return };
        let mut count = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("rtf")) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let got = run(&bytes, &Recipe::Rtf(crate::word::Options::default(), "default".into(), 0), &Shipped);
            assert!(got.errors.is_empty(), "{}: {:?}", path.display(), got.errors);
            assert!(got.text.iter().filter(|b| b.is_ascii_alphabetic()).count() > 100, "{}", path.display());
            count += 1;
        }
        assert!(count > 0, "no sample RTF files in {dir}");
    }

    /// A Markdown document goes through the HTML recipe: headings, paragraphs, lists, emphasis and links come out as
    /// text with codes and no step fails.
    #[test]
    fn a_markdown_document_imports() {
        let md = "# Title\n\nSome *text* and a [link](http://example.org/) with Tom's \"quotes\" & more.\n\n- first\n- second\n\n## Second\n\nA `code` word and **strong** text.\n";
        let got = run(md.as_bytes(), &Recipe::Markdown(crate::word::Options::default(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = crate::internal::decode(&got.text);
        // Observed 2026-10-17: the headings and paragraphs take the h1., h2. and para. styles, emphasis the fts
        // and fte codes, the list the list. style with level codes and line codes, inline code the compinline
        // style, and the link its text with the URL in parentheses (the Hyperlinks action "both").
        assert!(text.starts_with("\x1ces~h1.\x1fTitle\x1cee~h1.\x1f\x1ces~para.\x1fSome \x1cfts~i\x1ftext\x1cfte~i\x1f and a "), "{text}");
        assert!(text.contains("link (\x1ccbi\x1f\x1cwb-cb\x1fhttp://example.org/\x1ctxi\x1f\x1cwb\x1f)"), "{text}");
        assert!(text.contains(" with Tom's \"quotes\" & more.\x1cee~para.\x1f\x1ces~list.\x1f\x1chl1\x1ffirst\x1cl\x1f\x1chl1\x1fsecond\x1cl\x1f\x1cee~list.\x1f"), "{text}");
        assert!(text.contains("\x1ces~h2.\x1fSecond\x1cee~h2.\x1f\x1ces~para.\x1fA \x1ces~compinline\x1fcode\x1cee~compinline\x1f word and \x1cfts~b\x1fstrong\x1cfte~b\x1f text.\x1cee~para.\x1f"), "{text}");
        assert!(!text.contains("<p>") && !text.contains("</"), "tags left: {text}");
    }

    #[test]
    fn reversal_keeps_codes_and_two_byte_codes_whole() {
        assert_eq!(reversed(b"ab\x1cp\x1fcd"), b"dc\x1cp\x1fba".to_vec());
        assert_eq!(reversed(&[0x61, 0xf5, 0x23, 0x62]), vec![0x62, 0xf5, 0x23, 0x61]);
        assert_eq!(reversed(&reversed(b"x \x1cind5\x1fy")), b"x \x1cind5\x1fy".to_vec());
    }

    #[test]
    fn coded_braille_gets_codes() {
        let got = run(b"|P This is |IND5 a test.", &Recipe::CodedBraille, &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        assert_eq!(got.text, b"\x1cp\x1fthis is \x1cind5\x1fa test.".to_vec());
    }

    #[test]
    fn coded_text_gets_codes_and_joins_hyphens() {
        let got = run(b"$p Hello hyphen-\r\nated.", &Recipe::CodedText(Default::default(), "WINDOWS-1252".into(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        assert_eq!(got.text, b"\x1cp\x1fHello hyphenated.".to_vec());
    }

    #[test]
    fn coded_text_marks_characters_with_no_code() {
        // U+0378 is not a character at all, so the character table has no code for it.
        let bytes = "a\u{378}b".as_bytes();
        assert_eq!(coded_text_bytes(bytes, "UTF-8", 0), b"a*b".to_vec());
        assert_eq!(coded_text_bytes(bytes, "UTF-8", 1), b"ab".to_vec());
        assert_eq!(coded_text_bytes(bytes, "UTF-8", 2), b"a{U+0378}b".to_vec());
    }

    #[test]
    fn formatted_text_gets_styles() {
        let page = "INTRODUCTION\r\n\r\nThe rain had stopped by the time we reached the old stone bridge at last.\r\n";
        let got = run(page.as_bytes(), &Recipe::FormattedText(Default::default(), "WINDOWS-1252".into(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = String::from_utf8_lossy(&got.text).into_owned();
        assert!(text.contains("\x1cind5\x1fINTRODUCTION"), "{text:?}");
        assert!(text.contains("\x1ces~para.\x1fThe rain had stopped"), "{text:?}");
    }

    #[test]
    fn orbit_lines_become_line_codes() {
        let got = run(b"ABC\r\nDEF", &Recipe::Orbit, &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        // The script writes the line code in its internal form, which the scan passes on.
        assert_eq!(got.text, b"abc\x1cl\x1fdef".to_vec());
    }

    #[test]
    fn formatted_braille_runs_every_step() {
        let page = b",! QUICK BR[N FOX JUMPS OV] ! LAZY DOG4\nCONT9UES ON ! NEXT L9E\n\x0c";
        let got = run(page, &Recipe::FormattedBraille(braide::Settings::default()), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = String::from_utf8_lossy(&got.text);
        assert!(text.contains(",! quick br[n fox jumps ov] ! lazy dog4 cont9ues on ! next l9e"), "{text}");
    }

    #[test]
    fn pages_hwp_wordperfect_and_latex_recipes_run() {
        let pages = include_bytes!("../tests/samples/sample.pages");
        let got = run(pages, &Recipe::Pages(crate::word::Options::default(), "default".into(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = String::from_utf8_lossy(&got.text);
        assert!(text.contains("Dear Sam,") && text.contains("Bold words and more."), "{text}");
        let hwp = include_bytes!("../tests/samples/sample.hwp");
        let got = run(hwp, &Recipe::Hangul(crate::word::Options::default(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        assert!(String::from_utf8_lossy(&got.text).contains("Title"), "{:?}", String::from_utf8_lossy(&got.text));
        assert!(crate::internal::decode(&got.text).contains(" caf\u{e9} \u{2018}x\u{2019}") && crate::internal::decode(&got.text).contains('\u{110b}'), "{:?}", crate::internal::decode(&got.text));
        let wp = include_bytes!("../tests/samples/wordperfect5.wp");
        let got = run(wp, &Recipe::WordPerfect(crate::wp_import::Options::default(), crate::word::Options::default()), &Shipped);
        assert!(got.errors.is_empty() && !got.text.is_empty(), "{:?}", got.errors);
        let tex = include_bytes!("../tests/samples/latex-sample.tex");
        let got = run(tex, &Recipe::Mavis(crate::word::Options::default()), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        assert!(String::from_utf8_lossy(&got.text).contains("\x1ctcs\x1f"), "{:?}", String::from_utf8_lossy(&got.text));
    }

    /// A LaTeX file of today through its own recipe: the title and authors, the file's own commands, accents, a theorem's
    /// name, a table as an outline, each formula in its place, and one the translator alone would lose parts of.
    #[test]
    fn latex_files_keep_their_text_and_formulas() {
        let tex = br#"\documentclass{article}
\newcommand{\R}{\mathbb{R}}
\newcommand{\pair}[2][0]{(#1, #2)}
\newtheorem{claim}{Claim}
\title{A \emph{short} paper}
\author{A. Writer\thanks{Someone} \and B. Editor}
\date{May 2026}
\begin{document}
\maketitle
\section*{Caf\'e}
Take $x\in\R$ and $\pair{y}$. % a note
Then
\begin{align*}
a &= {1 \over 2} \\
  &= \cfrac{1}{1+\cfrac{1}{x}}
\end{align*}
holds.
\begin{claim}[Easy]
It is $\text{so if $n>0$}$, with $a \equiv b \pmod{n}$ and $p \iff q$.
\end{claim}
\begin{tabular}{lr}
Pen & 1.50 \\
Book & 12
\end{tabular}
\begin{verbatim}
$x$ % kept
\end{verbatim}
\end{document}
"#;
        let recipe = Recipe::tex(tex, crate::word::Options::default(), 0);
        assert!(matches!(recipe, Recipe::Latex(..)));
        let got = run(tex, &recipe, &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = crate::internal::decode(&got.text).replace('\x1c', "[").replace('\x1f', "]");
        for part in [
            "[es~h1.]A short paper[ee~h1.][es~para.]A. Writer, B. Editor[ee~para.][es~para.]May 2026[ee~para.][es~h1.]Caf\u{e9}[ee~h1.]",
            "Take [ts]x\u{2208}\u{211d}[te] and [ts](0,y)[te]. Then[l][ts]a=[fs]1[fl]2[fe][te][l][ts]=[fs1]1[fl1]1+[fs]1[fl]x[fe][fe1][te][l]holds.",
            "[fts~b]Claim 1 (Easy).[fte~b] It is",
            "so if [ts]n>0[te], with [ts]a\u{2261}b",
            "mod [ts]n)[te] and [ts]p\u{27fa}q[te].",
            "[es~outline.][hl1]Pen[hl2]1.50[hl1]Book[hl2]12[ee~outline.]",
            "$x$ % kept",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
        assert!(matches!(Recipe::tex(b"\\input{tcilatex}\n\\begin{document}", crate::word::Options::default(), 0), Recipe::Mavis(..)));
    }

    /// Save As Word, then the file imported again: the heading, the bold word and the paragraphs come back.
    #[test]
    fn docx_export_then_import_round_trip() {
        let folder = format!("{}/../../tables/rule-scripts", env!("CARGO_MANIFEST_DIR"));
        let open = |n: &str| RuleScript::open(std::path::Path::new(&format!("{folder}/{n}"))).unwrap();
        let mut scripts = crate::html_export::SCRIPTS.map(open);
        let body = b"\x1ces~h1.\x1fThe Title\x1cee~h1.\x1f\x1cp\x1fA \x1cfts~b\x1fbold\x1cfte~b\x1f word in a long paragraph that runs on past the wrap point of the line script.\x1cp\x1fSecond paragraph.\n";
        let html = crate::html_export::docx_html(body, &mut scripts, &mut open("coded-wrap.rules")).unwrap();
        let bytes = crate::docx_export::docx(&html);
        assert_eq!(crate::filekind::detect("out.docx", &bytes), crate::filekind::FileKind::Docx);
        let got = run(&bytes, &Recipe::Docx(crate::word::Options::default(), "default".into(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = String::from_utf8_lossy(&got.text).replace('\x1c', "[").replace('\x1f', "]");
        assert!(text.contains("The Title"), "{text}");
        assert!(text.contains("bold"), "{text}");
        assert!(text.contains("past the wrap point of the line script."), "{text}");
        assert!(text.contains("Second paragraph."), "{text}");
        assert!(text.contains("[es~h1.]The Title[ee~h1.]"), "{text}");
        assert!(text.contains("[fts~b]bold[fte~b]"), "{text}");
    }
}
