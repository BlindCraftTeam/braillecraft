//! What kind of file is being opened, decided first by a short table of
//! extensions, then by the file's content: a document file by its signature, the containers and binary formats by
//! their marks, HTML or SGML by its end tags and comments, and a text file by counts over its first 512 bytes (coded
//! text, coded braille, formatted braille, formatted text). A sample holding a control byte other than tab, line feed, carriage return or form feed is not
//! a supported file.

/// The kinds of file an import can be (the import methods, by their numbers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A print or braille document file (.dxp, .dxb, .dxt).
    Document,
    /// Text with $ codes, as Save As coded text writes it (2).
    CodedText,
    /// Braille with | codes, as Save As coded braille writes it (3).
    CodedBraille,
    /// Formatted text: plain text with its own lines and pages (5).
    FormattedText,
    /// Formatted braille (BRF, 6).
    FormattedBraille,
    /// Formatted braille from before UEB, opened as print (7).
    PreUebBraille,
    /// SGML, ICADD or HTML (8).
    Sgml,
    /// XML DAISY or NISO (9).
    Daisy,
    /// TeX or LaTeX (10).
    Tex,
    /// Word 2007 and later (11), Excel 2007 and later (12), OpenDocument (13), Word 6 to 2003 (1), WordPerfect (0),
    /// Hangul Word Processor (16), Orbit Reader (4).
    Docx,
    Xlsx,
    OpenDocument,
    Word,
    WordPerfect,
    Hangul,
    Orbit,
    /// Pages 2009 (14), as a zip package or a folder bundle.
    Pages,
    /// Portable Document Format (17).
    Pdf,
    /// Portable Embosser Format (BrailleCraft's own addition).
    Pef,
    /// Markdown (BrailleCraft's own addition): by the extension .md or .markdown; imported through the HTML chain.
    Markdown,
    /// An EPUB 2 or 3 book (BrailleCraft's own addition, plan line D6): by its mimetype entry or the extension .epub;
    /// imported through the HTML chain.
    Epub,
    /// An eBraille package (BrailleCraft's own addition, plan lines D6 and A19): an .ebrl file, or an EPUB package
    /// whose metadata says eBraille and that is not named .epub; read back as a braille document.
    Ebraille,
    /// Rich Text Format (BrailleCraft's own addition, plan line D7; the original refuses it with a message): imported
    /// through the .doc import's writer.
    Rtf,
    /// An Excel 97-2003 workbook (BrailleCraft's own addition, plan line D8; the original refuses it with a message):
    /// a compound file with a Workbook stream; imported through the Excel recipe's steps.
    Xls,
    /// An Excel binary workbook (.xlsb, BrailleCraft's own addition, plan line D15), imported as an Excel 97-2003 one.
    Xlsb,
    /// An OpenDocument spreadsheet (BrailleCraft's own addition, plan line D8): by its mimetype; imported through the
    /// Excel recipe's steps.
    Ods,
    /// Comma-separated values (BrailleCraft's own addition, plan line D8): by the extension .csv; imported as one
    /// sheet through the Excel recipe's steps.
    Csv,
    /// Tab-separated values (BrailleCraft's own addition, plan line D8): by the extension .tsv or .tab; as `Csv`.
    Tsv,
    /// A PowerPoint presentation (BrailleCraft's own addition, plan line D8): a zip package with ppt/presentation.xml;
    /// imported through the HTML chain.
    Pptx,
    /// An Adobe InDesign document (BrailleCraft's own addition, plan line D13): an IDML package (a zip with
    /// designmap.xml) or an .indd or .indt file by its signature; imported through the HTML chain.
    InDesign,
    /// A picture file: PNG, JPEG, TIFF, GIF or BMP (BrailleCraft's own addition, plan line D14), by its first bytes;
    /// its words read by text recognition, as a scanned PDF's.
    Picture,
    /// A BrailleBlaster file, .bbx or .bbz (BrailleCraft's own addition, plan line D17), its print text; imported
    /// through the DAISY chain.
    Bbx,
    /// The braille a BrailleBlaster file holds (`bbx::braille`).
    BbxBraille,
    /// A MathML file (BrailleCraft's own addition, plan line D19): its first element is math.
    MathMl,
    /// AsciiMath text (BrailleCraft's own addition, plan line D19): by the extensions .asciimath and .amath, or chosen.
    AsciiMath,
    /// A Kindle book (BrailleCraft's own addition, plan line D21): by its Palm database type, or a Kindle extension.
    Mobi,
    /// A FictionBook file, or a zip holding one (BrailleCraft's own addition, plan line D21).
    Fb2,
    /// A TEI or DocBook document (BrailleCraft's own addition, plan line D22): by its first element, document type or
    /// namespace.
    XmlDoc,
    /// A Scribus document, also compressed (BrailleCraft's own addition, plan line D22).
    Scribus,
    /// An AsciiDoc document (BrailleCraft's own addition, plan line D23): by its extension, or chosen.
    AsciiDoc,
    /// A reStructuredText document (BrailleCraft's own addition, plan line D23): by its extension, or chosen.
    Rst,
    /// Music files (Lime, MIDI), by their content: Edit, Insert File puts them in the document (bc_core::music); File, Open
    /// refuses them.
    Music,
    /// A MusicXML score, plain or packed (BrailleCraft's own addition, plan line D20): it opens as braille music, as a
    /// PEF file opens, with no import dialog.
    MusicXml,
    /// Not a supported file (18).
    Unsupported,
}

impl FileKind {
    /// Whether the file is braille (imported as a braille document).
    pub fn is_braille(self) -> bool {
        matches!(self, FileKind::CodedBraille | FileKind::FormattedBraille | FileKind::Orbit | FileKind::Pef | FileKind::MusicXml | FileKind::Ebraille | FileKind::BbxBraille)
    }

    /// The kinds the import dialog lists, in its order, with their names.
    pub fn filters() -> &'static [(FileKind, &'static str)] {
        &[
            (FileKind::WordPerfect, crate::mark!("WordPerfect 3.x, 5.x, or 6.x")),
            (FileKind::Word, crate::mark!("Microsoft Word 6-2003")),
            (FileKind::Pdf, crate::mark!("Portable Document Format (PDF)")),
            (FileKind::CodedText, crate::mark!("Coded text (Windows)")),
            (FileKind::CodedBraille, crate::mark!("Coded braille")),
            (FileKind::Orbit, crate::mark!("Orbit Reader")),
            (FileKind::FormattedText, crate::mark!("Formatted text")),
            (FileKind::FormattedBraille, crate::mark!("Formatted braille")),
            (FileKind::PreUebBraille, crate::mark!("Formatted Pre-UEB to Print")),
            (FileKind::Sgml, "SGML/ICADD/HTML"),
            // BrailleCraft names NIMAS too (plan line D8): a NIMAS file is DTBook XML and is imported as one.
            (FileKind::Daisy, "XML-Daisy/Niso/NIMAS"),
            (FileKind::Tex, crate::mark!("TeX or LaTeX")),
            (FileKind::Docx, crate::mark!("OpenXML / Word 2007-2019, 365")),
            (FileKind::Xlsx, crate::mark!("Excel 2007-2019, 365")),
            (FileKind::OpenDocument, "OpenDocument"),
            (FileKind::Hangul, crate::mark!("Hangul Word Processor")),
            // INFERENCE: listed by the name of its file type (string 3098); the import type list of spec B25 0d has no
            // entry for it, and BrailleCraft lists it so that it can be chosen.
            (FileKind::Pages, "Pages"),
            (FileKind::Markdown, "Markdown"),
            (FileKind::Rtf, crate::mark!("Rich Text Format (RTF)")),
            (FileKind::Epub, "EPUB"),
            (FileKind::Ebraille, "eBraille"),
            (FileKind::Xls, crate::mark!("Excel 97-2003")),
            (FileKind::Xlsb, crate::mark!("Excel Binary Workbook (XLSB)")),
            (FileKind::Ods, crate::mark!("OpenDocument spreadsheet")),
            (FileKind::Csv, crate::mark!("Comma-separated values (CSV)")),
            (FileKind::Tsv, crate::mark!("Tab-separated values (TSV)")),
            (FileKind::Pptx, crate::mark!("PowerPoint 2007-2019, 365")),
            (FileKind::InDesign, crate::mark!("InDesign (IDML, INDD)")),
            (FileKind::Picture, crate::mark!("Picture (PNG, JPEG, TIFF, GIF, BMP)")),
            (FileKind::Bbx, "BrailleBlaster"),
            (FileKind::BbxBraille, crate::mark!("BrailleBlaster, its braille")),
            (FileKind::MathMl, "MathML"),
            (FileKind::AsciiMath, "AsciiMath"),
            (FileKind::Mobi, crate::mark!("Kindle (MOBI, AZW3)")),
            (FileKind::Fb2, crate::mark!("FictionBook (FB2)")),
            (FileKind::XmlDoc, crate::mark!("TEI and DocBook")),
            (FileKind::Scribus, "Scribus"),
            (FileKind::AsciiDoc, "AsciiDoc"),
            (FileKind::Rst, "reStructuredText"),
            (FileKind::Unsupported, crate::mark!("Unsupported file format")),
        ]
    }

    /// Whether the import dialog shows a code page choice (text) or a braille encoding choice (braille) for it.
    pub fn asks_code_page(self) -> bool {
        matches!(self, FileKind::CodedText | FileKind::FormattedText)
    }

    pub fn asks_braille_encoding(self) -> bool {
        matches!(self, FileKind::CodedBraille | FileKind::Orbit | FileKind::FormattedBraille | FileKind::PreUebBraille)
    }
}

/// What the counts over a text file's first 512 bytes found (the file statistics).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextStats {
    /// A form feed was seen.
    pub form_feed: bool,
    /// "|code" starts.
    pub bars: i32,
    /// The braille score: braille-like patterns add, print-like ones take away.
    pub braille: i32,
    /// "$code" starts.
    pub dollars: i32,
    /// The longest line.
    pub longest: i32,
    /// Which family of code page the upper-half bytes look like (0, 1 or 2; -1 when none looks like any; 2 for a
    /// file with carriage returns and no line feeds).
    pub code_page: i32,
}

/// The extensions a file's kind is taken from before its content is looked at (the extension table).
/// The file kind override table shipped as tables/file-kinds.txt, in the form the built-in extension table
/// has (spec 18 A3: lines "EXT" : METHOD_IMPORT_<kind>): an extension named there is read
/// as that kind before the file's bytes are looked at.
const FILE_KINDS: &str = include_str!("../../../tables/file-kinds.txt");

/// The kind a method name of the override table stands for; None for a name the program has no kind for.
fn kind_of_method(method: &str) -> Option<FileKind> {
    Some(match method.strip_prefix("METHOD_IMPORT_")? {
        "BRF" => FileKind::FormattedBraille,
        "BRF_FOR_UEB" => FileKind::PreUebBraille,
        "BRU" => FileKind::CodedBraille,
        "OBF" => FileKind::Orbit,
        "FORMATTED_TEXT" | "TXT" => FileKind::FormattedText,
        "TXX" => FileKind::CodedText,
        "WORD" | "WORDPORT" => FileKind::Word,
        "OPENXML" => FileKind::Docx,
        "SGML" => FileKind::Sgml,
        "PDF" => FileKind::Pdf,
        "DAISY" => FileKind::Daisy,
        "OPENDOCUMENT" => FileKind::OpenDocument,
        "EXCEL2007" => FileKind::Xlsx,
        "TEX" => FileKind::Tex,
        "HWP" => FileKind::Hangul,
        "WP" => FileKind::WordPerfect,
        "MIDI" | "LIME" => FileKind::Music,
        "OTHER" | "UNSUPPORTED" => FileKind::Unsupported,
        _ => return None,
    })
}

/// The override table's entries: (extension in capitals, kind).
fn file_kind_table() -> &'static [(String, FileKind)] {
    static TABLE: std::sync::OnceLock<Vec<(String, FileKind)>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        FILE_KINDS
            .lines()
            .filter_map(|line| {
                let line = line.trim();
                if line.starts_with('#') {
                    return None;
                }
                let (ext, method) = line.split_once(':')?;
                let ext = ext.trim().trim_matches('"').to_ascii_uppercase();
                let kind = kind_of_method(method.trim().trim_end_matches(';').trim())?;
                (!ext.is_empty()).then_some((ext, kind))
            })
            .collect()
    })
}

fn by_extension(ext: &str) -> Option<FileKind> {
    let upper = ext.to_ascii_uppercase();
    if let Some((_, kind)) = file_kind_table().iter().find(|(e, _)| *e == upper) {
        return Some(*kind);
    }
    Some(match upper.as_str() {
        "MD" | "MARKDOWN" => FileKind::Markdown,
        "ADOC" | "ASCIIDOC" => FileKind::AsciiDoc,
        "RST" | "REST" => FileKind::Rst,
        "EPUB" => FileKind::Epub,
        "EBRL" => FileKind::Ebraille,
        "CSV" => FileKind::Csv,
        "TSV" | "TAB" => FileKind::Tsv,
        // INFERENCE (spec B25 0d, STILL UNKNOWN how the kind is chosen): a Pages document by its extension.
        "PAGES" => FileKind::Pages,
        _ => return None,
    })
}

/// The kind of file `name` holding `bytes`.
pub fn detect(name: &str, bytes: &[u8]) -> FileKind {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    if let Some(kind) = by_extension(ext) {
        return kind;
    }
    let ext = ext.to_ascii_lowercase();
    let starts = |m: &[u8]| bytes.starts_with(m);
    // An EPUB package by its mimetype entry, before the other zip tests (a book may hold a file named content.xml or
    // index.xml). An eBraille package has the same mimetype: an .ebrl file, or one whose metadata says eBraille and
    // that is not named .epub, is eBraille.
    if crate::epub::is_epub(bytes) {
        let ebraille = ext == "ebrl" || (ext != "epub" && bytes.windows(19).any(|w| w == b"<dc:format>eBraille"));
        return if ebraille { FileKind::Ebraille } else { FileKind::Epub };
    }
    if crate::music::is_music(bytes) {
        return FileKind::Music;
    }
    if matches!(ext.as_str(), "musicxml" | "mxl") || crate::music::musicxml::is_musicxml(bytes) {
        return FileKind::MusicXml;
    }
    // Containers and binary formats, in the order of spec B23 0d: WordPerfect (its header, in the file or in a
    // compound file's PerfectOffice_MAIN stream), then Hangul (a compound file with the HWP summary stream), then Word.
    if wordperfect_header(bytes) {
        return FileKind::WordPerfect;
    }
    if starts(&COMPOUND) {
        let names = compound_names(bytes);
        if names.iter().any(|n| n == "PerfectOffice_MAIN") && compound_stream(bytes, "PerfectOffice_MAIN").is_some_and(|s| wordperfect_header(&s)) {
            return FileKind::WordPerfect;
        }
        if names.iter().any(|n| n == "\u{5}HwpSummaryInformation") {
            return FileKind::Hangul;
        }
        // A compound file: Word 6 to 2003; one with a Workbook stream is an Excel 97-2003 workbook (plan line D8).
        return if old_excel(bytes) {
            FileKind::Xls
        } else {
            FileKind::Word
        };
    }
    if starts(b"PK\x03\x04") {
        let has = |s: &[u8]| bytes.windows(s.len()).any(|w| w == s);
        // Before the others: a .bbz may hold any file beside its document.
        return if crate::bbx::is_bbz(bytes) {
            bbx_kind(bytes)
        } else if crate::fb2::is_fb2(bytes) {
            FileKind::Fb2
        } else if has(b"word/") {
            FileKind::Docx
        } else if crate::slides::is_pptx(bytes) {
            FileKind::Pptx
        } else if crate::idml::is_idml(bytes) {
            FileKind::InDesign
        } else if has(b"xl/worksheets/sheet1.xml") {
            // An Excel workbook by the part of its first sheet, as the import recipe reads it (spec B23 0d).
            FileKind::Xlsx
        } else if crate::sheets::is_xlsb(bytes) {
            FileKind::Xlsb
        } else if has(b"mimetypeapplication/vnd.oasis.opendocument.spreadsheet") || crate::sheets::is_ods(bytes) {
            FileKind::Ods
        } else if has(b"mimetypeapplication/vnd.oasis.opendocument") || has(b"content.xml") {
            FileKind::OpenDocument
        } else if has(b"index.xml") || has(b"Index/Document.iwa") {
            // INFERENCE (BrailleCraft's own; spec B25 0d): a Pages package, 2009 (index.xml) or later (.iwa, which the
            // import refuses with its message).
            FileKind::Pages
        } else {
            FileKind::Unsupported
        };
    }
    // The Kindle formats that cannot be read are refused by the import, with a message.
    if crate::mobi::is_mobi(bytes) || matches!(ext.as_str(), "mobi" | "azw" | "azw3" | "azw4" | "prc" | "kfx") {
        return FileKind::Mobi;
    }
    if is_picture(bytes) {
        return FileKind::Picture;
    }
    // A drawing has no text to read; Layout, Picture, Add puts it into a document.
    if crate::picture::is_svg(bytes) {
        return FileKind::Unsupported;
    }
    if crate::idml::is_indd(bytes) {
        return FileKind::InDesign;
    }
    if starts(b"%PDF") {
        return FileKind::Pdf;
    }
    if matches!(ext.as_str(), "dxp" | "dxb" | "dxt")
        || (bytes.len() >= 6 && bytes[..4] == crate::dxfile::SIGNATURE.to_be_bytes() && bytes[4..6] == [0, 2])
    {
        return FileKind::Document;
    }
    // BrailleCraft's own addition: PEF, by extension or by its root element.
    let head = &bytes[..bytes.len().min(512)];
    let has_head = |s: &[u8]| head.windows(s.len()).any(|w| w == s);
    if ext == "pef" || has_head(b"<pef") {
        return FileKind::Pef;
    }
    if crate::bbx::is_bbx(bytes) {
        return bbx_kind(bytes);
    }
    if ext == "fb2" || crate::fb2::is_fb2(bytes) {
        return FileKind::Fb2;
    }
    if crate::scribus::is_scribus(bytes) {
        return FileKind::Scribus;
    }
    if matches!(ext.as_str(), "tei" | "docbook" | "dbk") || crate::xmldoc::is_tei(bytes) || crate::xmldoc::is_docbook(bytes) {
        return FileKind::XmlDoc;
    }
    // The formulas may lie inside another element in a file named as MathML.
    if crate::mathml::is_mathml(bytes) || (matches!(ext.as_str(), "mml" | "mathml") && has_head(b"math")) {
        return FileKind::MathMl;
    }
    if matches!(ext.as_str(), "asciimath" | "amath") {
        return FileKind::AsciiMath;
    }
    // An Orbit Reader's own file: its name, with the end-of-text mark after its header.
    if starts(b"Orbit Research") && bytes.len() > 0x24 && bytes[0x23] == 0x1a {
        return FileKind::Orbit;
    }
    // Braille written in Unicode braille patterns (plan line D17), before the tests that read ASCII.
    if unicode_braille(bytes).is_some() {
        return FileKind::FormattedBraille;
    }
    // HTML or SGML written in UTF-16: more than 3 "</" or "<!--" among its first UTF-16 units.
    if crate::sgml::is_utf16_markup(bytes) {
        return FileKind::Sgml;
    }
    // DTBook (spec B24, 0d): "<dtbook" in the first 0x801 bytes, which hold more than 3 "</" or "<!--".
    let dtbook = &bytes[..bytes.len().min(0x801)];
    if dtbook.windows(7).any(|w| w == b"<dtbook") && crate::sgml::tag_marks(dtbook) > 3 {
        return FileKind::Daisy;
    }
    // HTML or SGML: text with more than 3 "</" or "<!--" in its first 2048 bytes. BrailleCraft's own addition: a web
    // page by its beginning or its name, however long its head goes on.
    if crate::sgml::is_markup(bytes) || is_web_page(&ext, bytes) {
        return FileKind::Sgml;
    }
    // Before TeX: the text of an RTF file may hold a formula's source.
    if starts(b"{\\rtf1") {
        return FileKind::Rtf;
    }
    // TeX (spec B28 2): "\document" or "\begin" in the first 2048 bytes before a NUL, for a file whose sample
    // reads as text.
    let tex = &bytes[..bytes.len().min(2048)];
    let tex = &tex[..tex.iter().position(|&b| b == 0).unwrap_or(tex.len())];
    let has_tex = |s: &[u8]| tex.windows(s.len()).any(|w| w == s);
    if (has_tex(b"\\document") || has_tex(b"\\begin")) && text_stats(head).is_some() {
        return FileKind::Tex;
    }
    // Text in UTF-16 with its byte-order mark (BrailleCraft's own addition; a text in it is refused by its zero bytes).
    let wide = matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..]).then(|| crate::codepages::decode_file("", &bytes[..bytes.len().min(2048) & !1]));
    let head = wide.as_ref().map_or(head, |t| t.as_bytes());
    let Some(s) = text_stats(head) else { return FileKind::Unsupported };
    kind_of_text(&s)
}

/// Whether the file says it is a web page: a doctype or an html element before anything but white space, comments and an
/// XML declaration; or an extension of one, with a tag in it.
fn is_web_page(ext: &str, bytes: &[u8]) -> bool {
    // UTF-16 reads as its characters without the zeros.
    let head: Vec<u8> = bytes.iter().take(8192).copied().filter(|&b| b != 0).collect();
    let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
    let mut rest = head.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '\u{feff}' | '\u{fffd}'));
    while let Some((start, end)) = [("<!--", "-->"), ("<?xml", "?>")].into_iter().find(|(s, _)| rest.starts_with(s)) {
        let Some(k) = rest[start.len()..].find(end) else { return false };
        rest = rest[start.len() + k + end.len()..].trim_start();
    }
    let named = matches!(ext, "htm" | "html" | "xhtml" | "xht" | "shtml");
    let tag = || rest.split('<').skip(1).any(|t| t.starts_with(|c: char| c.is_ascii_lowercase() || c == '!'));
    rest.starts_with("<!doctype html") || rest.strip_prefix("<html").is_some_and(|r| r.starts_with(|c: char| c == '>' || c.is_whitespace())) || named && tag()
}

/// A BrailleBlaster file's kind: its braille where the document has it beside its text, else its print text.
fn bbx_kind(bytes: &[u8]) -> FileKind {
    if crate::bbx::holds_braille(bytes) { FileKind::BbxBraille } else { FileKind::Bbx }
}

/// A text of Unicode braille patterns (BrailleCraft's own addition, plan line D17) in North American ASCII braille;
/// None for any other file. At least nine in ten of its characters are patterns, white space not counted: UTF-8, or
/// UTF-16 with its mark. Dots 7 and 8 are not kept; the blank pattern is a space.
pub fn unicode_braille(bytes: &[u8]) -> Option<Vec<u8>> {
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()),
        [0xfe, 0xff, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect::<Vec<_>>()),
        // The first byte of every pattern in UTF-8: a file without it is not decoded.
        _ if !bytes.windows(2).take(4096).any(|w| w[0] == 0xe2 && (0xa0..=0xa3).contains(&w[1])) => return None,
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    let text = text.trim_start_matches('\u{feff}');
    let is_cell = |c: char| ('\u{2800}'..='\u{28ff}').contains(&c);
    let cells = text.chars().filter(|&c| is_cell(c)).count();
    let others = text.chars().filter(|&c| !is_cell(c) && !c.is_whitespace()).count();
    if cells == 0 || cells < others * 9 {
        return None;
    }
    let ascii = |c: char| match c {
        c if is_cell(c) => crate::emboss::NA_CELLS[(c as u32 & 0x3f) as usize].to_ascii_lowercase(),
        '\u{2028}' | '\u{85}' => b'\n',
        c if c.is_ascii() => c as u8,
        c if c.is_whitespace() => b' ',
        _ => b'?',
    };
    Some(text.chars().map(ascii).collect())
}

/// The signature of a compound file (OLE structured storage).
const COMPOUND: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// The names of the streams and storages in a compound file's directory (empty when the file does not add up).
pub(crate) fn compound_names(bytes: &[u8]) -> Vec<String> {
    let u16_at = |at: usize| bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if !bytes.starts_with(&COMPOUND) {
        return Vec::new();
    }
    let Some(shift) = u16_at(0x1E).filter(|s| (7..=16).contains(s)) else { return Vec::new() };
    let size = 1usize << shift;
    let sector = |n: u32| 512usize.max(size) + n as usize * size;
    // The allocation table: the sectors the header lists (the first 109; enough for a file of several megabytes).
    let fat: Vec<u32> = (0..109)
        .filter_map(|i| u32_at(0x4C + 4 * i))
        .take_while(|&n| n < 0xFFFF_FFFA)
        .flat_map(|n| (0..size / 4).map(move |i| (n, i)))
        .map_while(|(n, i)| u32_at(sector(n) + 4 * i))
        .collect();
    let mut names = Vec::new();
    let mut at = u32_at(0x30).unwrap_or(u32::MAX);
    let mut seen = 0;
    while at < 0xFFFF_FFFA && seen < 4096 {
        let start = sector(at);
        for e in 0..size / 128 {
            let entry = start + e * 128;
            let Some(len) = u16_at(entry + 0x40) else { break };
            let units: Vec<u16> = (0..(len as usize / 2).saturating_sub(1).min(31)).filter_map(|i| u16_at(entry + 2 * i)).collect();
            if !units.is_empty() {
                names.push(String::from_utf16_lossy(&units));
            }
        }
        at = fat.get(at as usize).copied().unwrap_or(u32::MAX);
        seen += 1;
    }
    names
}

/// Whether the bytes start with a WordPerfect header the import reads (spec B23 0d): "\xFFWPC", product 1, and a
/// file type and version of WordPerfect 5.x (10, 0, 0..1), 6.x and later (10, 2, 0..3) or Macintosh (0x2C, 2 or 3, 1).
fn wordperfect_header(b: &[u8]) -> bool {
    b.len() >= 12
        && b.starts_with(&[0xFF, b'W', b'P', b'C'])
        && b[8] == 1
        && matches!((b[9], b[10], b[11]), (10, 0, 0..=1) | (10, 2, 0..=3) | (0x2C, 2, 1) | (0x2C, 3, 1))
}

/// A top-level stream of a compound file, read whole; None when the file or the stream cannot be read.
pub fn compound_stream(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).ok()?;
    let mut out = Vec::new();
    file.open_stream(format!("/{name}")).ok()?.read_to_end(&mut out).ok()?;
    Some(out)
}

/// Whether the file is a picture text recognition reads: PNG, JPEG, GIF, TIFF (and BigTIFF) or BMP.
pub fn is_picture(bytes: &[u8]) -> bool {
    let starts = |m: &[u8]| bytes.starts_with(m);
    starts(b"\x89PNG\r\n\x1a\n")
        || starts(b"\xff\xd8\xff")
        || starts(b"GIF87a")
        || starts(b"GIF89a")
        || [&b"II\x2a\0"[..], b"MM\0\x2a", b"II\x2b\0", b"MM\0\x2b"].iter().any(|m| starts(m))
        // A text may begin with "BM" too: a bitmap's four reserved bytes and the high bytes of its header's size are 0.
        || (starts(b"BM") && bytes.get(6..10) == Some(&[0; 4]) && bytes.get(15..18) == Some(&[0; 3]))
}

/// Whether the file is a compound file with a "Workbook" stream: an Excel workbook older than Excel 2007.
pub fn old_excel(bytes: &[u8]) -> bool {
    compound_names(bytes).iter().any(|n| n.eq_ignore_ascii_case("Workbook"))
}

/// The message for a file the import refuses, by its kind: an unsupported file (also music files). None for a kind that has an importer, or that BrailleCraft does not import
/// yet (not_yet).
pub fn refusal(kind: FileKind) -> Option<String> {
    match kind {
        FileKind::Unsupported | FileKind::Music => Some(UNSUPPORTED.to_string()),
        _ => None,
    }
}

/// The message for a kind BrailleCraft has no importer for yet (BrailleCraft's own wording).
pub fn not_yet(kind: FileKind) -> String {
    let name = FileKind::filters().iter().find(|f| f.0 == kind).map_or("", |f| f.1);
    crate::tr!("BrailleCraft cannot import {name} files yet.", name)
}

pub const UNSUPPORTED: &str = crate::mark!("This document cannot be imported into BrailleCraft.  It appears to be in an unsupported file format.");

/// A text file's kind from its counts, in this order: coded text, coded braille, formatted braille,
/// formatted text.
pub fn kind_of_text(s: &TextStats) -> FileKind {
    if !s.form_feed && s.dollars >= 3 && s.dollars > s.bars {
        FileKind::CodedText
    } else if !s.form_feed && s.braille >= 3 && s.bars >= 4 && s.bars > s.dollars {
        FileKind::CodedBraille
    } else if s.dollars + s.bars <= 2 && s.longest <= 45 && s.braille >= 3 {
        FileKind::FormattedBraille
    } else if s.dollars + s.bars <= 2 {
        FileKind::FormattedText
    } else {
        FileKind::Unsupported
    }
}

/// Counts over a sample of a text file; None when the sample holds a control byte other than tab, line feed, carriage
/// return or form feed (not a text file).
pub fn text_stats(sample: &[u8]) -> Option<TextStats> {
    // The sample ends at its first NUL (it is read as a C string after the control byte check).
    let mut s = TextStats::default();
    let (mut c, mut w, mut m) = (0i32, 0i32, 0i32);
    let (mut crs, mut lfs) = (0, 0);
    for (i, &b) in sample.iter().enumerate() {
        let next = sample.get(i + 1).copied().unwrap_or(0);
        for (family, count) in [(1, &mut c), (0, &mut w), (2, &mut m)] {
            let table = &BYTE_CLASSES[family];
            let (x, y) = (table[b as usize], table[next as usize]);
            match (x, y) {
                (1, 2) | (2, 1) => *count += 1,
                (3, 3) if family == 1 => *count += 1,
                (2, 2) => *count -= 1,
                _ => {}
            }
            if x == 4 {
                *count -= 1;
            }
        }
        match b {
            b'\r' => crs += 1,
            b'\n' => lfs += 1,
            0x0C => s.form_feed = true,
            b'\t' => {}
            0..=0x1F => return None,
            _ => {}
        }
    }
    s.code_page = if w < m {
        if m < c { 1 } else { 2 }
    } else if w < c {
        1
    } else {
        0
    };
    if c < 1 && m < 1 && w < 1 {
        s.code_page = -1;
    }
    if crs != 0 && lfs == 0 {
        s.code_page = 2;
    }
    let text = match sample.iter().position(|&b| b == 0) {
        Some(n) => &sample[..n],
        None => sample,
    };
    s.dollars = code_starts(text, b'$');
    s.bars = code_starts(text, b'|');
    s.longest = longest_line(text);
    s.braille = braille_score(text);
    Some(s)
}

/// "$code" or "|code" starts: the mark at the start or after a space or control (or an upper-half byte), followed by
/// one of # ' / : ; < > or a letter.
fn code_starts(text: &[u8], mark: u8) -> i32 {
    let starts_code = |c: u8| c.is_ascii_alphabetic() || b"#'/:;<>".contains(&c);
    let mut n = 0;
    for (i, &b) in text.iter().enumerate() {
        if b != mark {
            continue;
        }
        let before_ok = i == 0 || text[i - 1] < b'!' || text[i - 1] >= 0x80;
        let next = text.get(i + 1).copied().unwrap_or(0);
        if before_ok && next < 0x80 && starts_code(next) {
            n += 1;
        }
    }
    n
}

/// The longest line, in bytes (line feeds, form feeds and carriage returns end lines).
fn longest_line(text: &[u8]) -> i32 {
    let (mut longest, mut now) = (0, 0);
    for &b in text {
        if matches!(b, b'\n' | 0x0C | b'\r') {
            longest = longest.max(now);
            now = 0;
        } else {
            now += 1;
        }
    }
    longest
}

/// The braille score: ",," and " ," (or " ?;") patterns and "#" followed by a letter a to j add one; "#" then a digit
/// adds one when an underscore comes before the next space, else takes one; a number of three or more digits between
/// spaces, a capital letter before a small one or a small one before a capital take one; "$ " after a letter adds one.
/// "#[style=Section Info" lines and "#[ ... ]#" marks are passed over.
fn braille_score(text: &[u8]) -> i32 {
    let at = |i: usize| text.get(i).copied().unwrap_or(0);
    let span = |i: usize, stop: &[u8]| text[i.min(text.len())..].iter().position(|b| stop.contains(b)).unwrap_or(text.len() - i.min(text.len()));
    let digits = |i: usize| text[i.min(text.len())..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut score = 0;
    let mut i = 0;
    while i < text.len() {
        let c0 = at(i);
        if c0 == b'#' && at(i + 1) == b'[' {
            let rest = &text[(i + 2).min(text.len())..];
            if rest.len() >= 18 && rest[..18].eq_ignore_ascii_case(b"style=Section Info") {
                i += span(i, b"\r\n");
            } else if let Some(k) = text[i..].windows(2).position(|w| w == b"]#") {
                i += k + 2;
            } else {
                i += span(i, b" \r\n");
            }
            continue;
        }
        let (c1, c2) = (at(i + 1), at(i + 2));
        if c0 == b' ' && c1 != 0 && (c1 == b',' || c2 == b';') {
            let k = usize::from(c2 == b',');
            if at(i + k + 2) != b' ' {
                score += 1;
            }
        } else if c0 == b',' && c1 == b',' {
            score += 1;
        } else if c0 == b'#' {
            if (b'a'..=b'j').contains(&c1) || (b'A'..=b'J').contains(&c1) {
                score += 1;
            } else if c1.is_ascii_digit() {
                if span(i, b"_") < span(i, b" ") {
                    score += 1;
                } else {
                    score -= 1;
                }
            }
        } else if c0 == b' ' && c1.is_ascii_digit() && c2.is_ascii_digit() && at(i + 3).is_ascii_digit() && {
            let n = digits(i + 4);
            at(i + 4 + n) == b' '
        } {
            score -= 1;
        } else if (c0.is_ascii_uppercase() && c1.is_ascii_lowercase()) || (c0.is_ascii_lowercase() && c1.is_ascii_uppercase()) {
            score -= 1;
        } else if c0 == b'$' && c1 == b' ' && i > 0 && at(i - 1).is_ascii_alphabetic() {
            score += 1;
        }
        i += 1;
    }
    score
}

// The byte-class rows of the three code page families.
include!("../data/byteclasses.rs");

#[cfg(test)]
mod tests {
    use super::*;

    /// Pages whose first closing tags come late: long heads of links, styles and scripts.
    #[test]
    fn web_pages_by_their_beginning() {
        let head = "<meta charset=\"utf-8\">\n".repeat(200);
        for start in ["<!DOCTYPE html>\n<html>", "\u{feff}\n<!-- made by hand --><HTML lang=en>", "<?xml version=\"1.0\"?><!DOCTYPE HTML PUBLIC \"x\"><html>"] {
            assert_eq!(detect("page", format!("{start}<head>{head}</head><body><p>a").as_bytes()), FileKind::Sgml, "{start}");
        }
        assert_eq!(detect("a.html", b"<p>One<p>Two"), FileKind::Sgml);
        assert_eq!(detect("a.xhtml", format!("<p>{}", "a ".repeat(3000)).as_bytes()), FileKind::Sgml);
        let wide: Vec<u8> = "\u{feff}<!doctype html><title>x".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(detect("a", &wide), FileKind::Sgml);
        // Text that only speaks of one, or has a name of one and no tag.
        assert_ne!(detect("a.txt", b"The <html> element begins a page.\n"), FileKind::Sgml);
        assert_ne!(detect("a.html", b"Only words, 1 < 2.\n"), FileKind::Sgml);
    }

    #[test]
    fn kinds_by_extension_then_content() {
        assert_eq!(detect("a.brf", b"anything"), FileKind::FormattedBraille);
        assert_eq!(detect("a.brl", b"anything"), FileKind::FormattedBraille);
        assert_eq!(detect("a.prf", b"anything"), FileKind::FormattedText);
        assert_eq!(detect("notes.md", b"# Title\n\nText."), FileKind::Markdown);
        assert_eq!(detect("notes.MARKDOWN", b"text"), FileKind::Markdown);
        assert_eq!(detect("notes.adoc", b"= Title\n\nText."), FileKind::AsciiDoc);
        assert_eq!(detect("notes.rst", b"Title\n=====\n\nText."), FileKind::Rst);
        assert_eq!(detect("a.txt", b"%PDF-1.4"), FileKind::Pdf);
        assert_eq!(detect("a.txt", b"Plain text, with words.\r\nAnd lines.\r\n"), FileKind::FormattedText);
        // Coded text: three or more $codes and more than | codes, no form feed.
        assert_eq!(detect("a.txt", b"$p Text $l more $p end"), FileKind::CodedText);
        // Formatted braille by content: braille-like patterns, short lines.
        assert_eq!(detect("a.txt", b",! cat sat4\n,,big #abc ,dog\n"), FileKind::FormattedBraille);
        // A control byte other than tab, line feed, carriage return or form feed: not supported.
        assert_eq!(detect("a.txt", b"ab\x01cd"), FileKind::Unsupported);
        assert_eq!(detect("a.rtf", b"{\\rtf1\\ansi"), FileKind::Rtf);
        // WordPerfect by its whole header (spec B23 0d): product 1 and a known file type and version.
        assert_eq!(detect("a.bin", b"\xffWPC\x10\0\0\0\x01\x0a\x02\x01rest"), FileKind::WordPerfect);
        assert_ne!(detect("a.bin", b"\xffWPC\x10\0\0\0\x02\x0a\x02\x01rest"), FileKind::WordPerfect);
        // TeX by "\document" or "\begin" in the first 2048 bytes (spec B28 2).
        assert_eq!(detect("a.txt", b"Notes.\n\\begin{equation}x\\end{equation}\n"), FileKind::Tex);
        assert_eq!(detect("a.pages", b"PK\x03\x04"), FileKind::Pages);
    }

    /// A compound file of one allocation sector and one directory sector, with these entries after the root.
    fn compound(names: &[&str]) -> Vec<u8> {
        let mut d = vec![0u8; 512 * 3];
        d[..8].copy_from_slice(&COMPOUND);
        d[0x1A..0x1C].copy_from_slice(&3u16.to_le_bytes());
        d[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes());
        d[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes());
        d[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
        d[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
        d[0x30..0x34].copy_from_slice(&1u32.to_le_bytes());
        for i in 0..109 {
            d[0x4C + 4 * i..0x50 + 4 * i].copy_from_slice(&u32::MAX.to_le_bytes());
        }
        d[0x4C..0x50].copy_from_slice(&0u32.to_le_bytes());
        // The allocation sector (sector 0): itself, then the directory's one sector.
        for i in 0..128 {
            d[512 + 4 * i..516 + 4 * i].copy_from_slice(&u32::MAX.to_le_bytes());
        }
        d[512..516].copy_from_slice(&0xFFFF_FFFDu32.to_le_bytes());
        d[516..520].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
        for (e, name) in std::iter::once("Root Entry").chain(names.iter().copied()).enumerate() {
            let at = 1024 + 128 * e;
            let units: Vec<u16> = name.encode_utf16().collect();
            for (i, u) in units.iter().enumerate() {
                d[at + 2 * i..at + 2 * i + 2].copy_from_slice(&u.to_le_bytes());
            }
            d[at + 0x40..at + 0x42].copy_from_slice(&((units.len() as u16 + 1) * 2).to_le_bytes());
            d[at + 0x42] = if e == 0 { 5 } else { 2 };
        }
        d
    }

    #[test]
    fn an_old_excel_workbook_is_imported() {
        let xls = compound(&["Workbook", "\u{5}SummaryInformation"]);
        assert!(old_excel(&xls));
        assert_eq!(detect("sheet.xls", &xls), FileKind::Xls);
        assert_eq!(refusal(FileKind::Xls), None);
        // A Word 6 to 2003 document is still Word.
        let doc = compound(&["WordDocument", "1Table"]);
        assert!(!old_excel(&doc));
        assert_eq!(detect("letter.doc", &doc), FileKind::Word);
    }

    /// An RTF file is imported (plan line D7), not refused.
    #[test]
    fn rtf_is_not_refused() {
        let rtf = b"{\\rtf1\\ansi x}";
        assert_eq!(detect("a.rtf", rtf), FileKind::Rtf);
        assert_eq!(refusal(FileKind::Rtf), None);
    }

    /// CSV and TSV by their extensions (plan line D8).
    #[test]
    fn separated_values_by_extension() {
        assert_eq!(detect("a.csv", b"x,y\n1,2\n"), FileKind::Csv);
        assert_eq!(detect("a.TSV", b"x\ty\n"), FileKind::Tsv);
        assert_eq!(detect("a.tab", b"x\ty\n"), FileKind::Tsv);
    }

    /// A NIMAS file is DTBook XML (plan line D8): a DAISY file, its document type declaration first.
    #[test]
    fn a_nimas_file_is_daisy() {
        let nimas = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/nimas.xml")).unwrap();
        assert_eq!(detect("9780000000002NIMAS.xml", &nimas), FileKind::Daisy);
    }

    /// A picture by its first bytes (plan line D14), whatever its name, but not a text that begins with "BM".
    #[test]
    fn a_picture_by_its_first_bytes() {
        let bmp = b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0";
        for bytes in [&b"\x89PNG\r\n\x1a\n"[..], b"\xff\xd8\xff\xe0", b"GIF89a", b"II\x2a\0\x08\0\0\0", b"MM\0\x2b", bmp] {
            assert_eq!(detect("scan", bytes), FileKind::Picture, "{bytes:?}");
            assert_eq!(detect("drawing.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"><title>A</title></svg>"), FileKind::Unsupported);
        }
        assert_eq!(detect("a.txt", b"BMW and other makes of car.\n"), FileKind::FormattedText);
        assert_eq!(refusal(FileKind::Picture), None);
    }

    /// A PowerPoint presentation by its presentation part (plan line D8), whatever its name.
    #[test]
    fn a_presentation_is_pptx() {
        let deck = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.pptx")).unwrap();
        assert_eq!(detect("deck.pptx", &deck), FileKind::Pptx);
        assert_eq!(detect("deck", &deck), FileKind::Pptx);
        assert_eq!(refusal(FileKind::Pptx), None);
        assert_eq!(refusal(FileKind::InDesign), None);
    }

    #[test]
    fn refusal_unsupported() {
        let junk = b"ab\x01\x02cd";
        assert_eq!(refusal(detect("a.bin", junk)).as_deref(), Some(UNSUPPORTED));
    }

    #[test]
    fn refusal_none_for_docx() {
        assert_eq!(refusal(FileKind::Docx), None);
        assert_eq!(refusal(FileKind::Sgml), None);
    }

    /// An EPUB package is an EPUB book; an eBraille package (.ebrl) is eBraille.
    #[test]
    fn epub_and_ebrl_packages() {
        let meta = crate::ebraille::Metadata::default();
        let kinds = |name: &str| crate::ebraille::kind_of(name, "");
        let cell = |_: char| 0u8;
        for braille in [true, false] {
            let input = crate::ebraille::Input { running: "\x1ces~para.\x1fText\x1cee~para.\x1f", braille, kinds: &kinds, cell: &cell, meta: &meta, default_language: None, default_system: None, name: "book" };
            let bytes = crate::ebraille::package(&input);
            assert_eq!(detect("book.ebrl", &bytes), FileKind::Ebraille);
            assert_eq!(detect("book.epub", &bytes), FileKind::Epub);
            // With no name to go by, the package's eBraille format element decides.
            assert_eq!(detect("book", &bytes), FileKind::Ebraille);
        }
        let plain = crate::docx::stored_zip(&[("mimetype", b"application/epub+zip"), ("OEBPS/content.xml", b"<x/>")]);
        assert_eq!(detect("book", &plain), FileKind::Epub);
        assert_eq!(detect("book.epub", b"not a zip"), FileKind::Epub);
    }

    /// Text in Unicode braille patterns is formatted braille, in UTF-8 and in UTF-16; print text that shows a few
    /// patterns is not.
    #[test]
    fn unicode_braille_text() {
        let text = "\u{2820}\u{2801}\u{2800}\u{2803}\r\n\u{c}\u{28c1}\n";
        assert_eq!(unicode_braille(text.as_bytes()).as_deref(), Some(&b",a b\r\n\x0ca\n"[..]));
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(unicode_braille(&wide), unicode_braille(text.as_bytes()));
        assert_eq!(detect("a.txt", text.as_bytes()), FileKind::FormattedBraille);
        assert_eq!(detect("a.txt", &wide), FileKind::FormattedBraille);
        assert_eq!(unicode_braille("The letter a is \u{2801}.".as_bytes()), None);
        assert_eq!(unicode_braille(b"plain"), None);
    }

    #[test]
    fn kindle_and_fictionbook_files() {
        let mut palm = vec![0; 80];
        palm[60..68].copy_from_slice(b"BOOKMOBI");
        assert_eq!(detect("book", &palm), FileKind::Mobi);
        assert_eq!(detect("book.azw3", b"CONT"), FileKind::Mobi);
        let book = b"<?xml version=\"1.0\"?><FictionBook><body/></FictionBook>";
        assert_eq!(detect("book.xml", book), FileKind::Fb2);
        assert_eq!(detect("book.fb2.zip", &crate::docx::deflated_zip(&[("book.fb2", book)])), FileKind::Fb2);
    }

    #[test]
    fn tei_docbook_and_scribus_files() {
        assert_eq!(detect("a.xml", b"<?xml version=\"1.0\"?><TEI xmlns=\"http://www.tei-c.org/ns/1.0\"><text/></TEI>"), FileKind::XmlDoc);
        assert_eq!(detect("a.xml", b"<!DOCTYPE book PUBLIC \"-//OASIS//DTD DocBook XML V4.5//EN\" \"x\"><book/>"), FileKind::XmlDoc);
        assert_eq!(detect("a.docbook", b"<book/>"), FileKind::XmlDoc);
        assert_eq!(detect("a.sla", b"<?xml version=\"1.0\"?><SCRIBUSUTF8NEW Version=\"1.5.8\"/>"), FileKind::Scribus);
    }

    #[test]
    fn mathml_and_asciimath_files() {
        assert_eq!(detect("a.xml", b"<?xml version=\"1.0\"?><math xmlns=\"u\"><mi>x</mi></math>"), FileKind::MathMl);
        assert_eq!(detect("a.mml", b"<set><math><mi>x</mi></math></set>"), FileKind::MathMl);
        assert_eq!(detect("a.asciimath", b"x/2"), FileKind::AsciiMath);
    }

    #[test]
    fn brailleblaster_files() {
        assert_eq!(detect("a.bbx", b"<?xml version=\"1.0\"?><bbdoc xmlns=\"http://brailleblaster.org/ns/bb\"><head></head></bbdoc>"), FileKind::Bbx);
        assert_eq!(detect("a.xml", b"<bbdoc xmlns:utd=\"u\"><blocklist><utd:brl>a</utd:brl></blocklist></bbdoc>"), FileKind::BbxBraille);
    }

    #[test]
    fn an_orbit_reader_file_is_known_by_its_header() {
        let mut file = b"Orbit Research".to_vec();
        file.resize(0x23, b' ');
        file.push(0x1a);
        assert_ne!(detect("notes", &file), FileKind::Orbit);
        file.extend(b"some braille\r\n");
        assert_eq!(detect("notes", &file), FileKind::Orbit);
        file[0x23] = b' ';
        assert_ne!(detect("notes", &file), FileKind::Orbit);
    }
}
