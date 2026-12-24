//! Save As Word of a braille document (plan line D9, spec D09-pdf-export.md): the laid-out pages as File, Print
//! draws them, one paragraph per page line in the page face (the braille or SimBraille font of the display encoding)
//! at the point size and line step File, Print finds (pdf_export::page_face), each page starting on a new page, on
//! the printer setup's paper with the margin area as the margins. The face is embedded (word/fonts, obfuscated as
//! Office Open XML asks, part 1 section 17.8.1) as well as named, so Word shows the cells where the font is not
//! installed.

use craft_font_catalog::Catalog;

use crate::page_draw::Job;
use crate::pdf_export::{page_face, Sheet};
use crate::printer_setup::PrinterSetup;

/// The .docx of `job`'s pages and what Save As says about the face (a face replaced in the file).
pub fn docx(job: &Job, setup: &PrinterSetup, catalog: &Catalog) -> Result<(Vec<u8>, Vec<String>), String> {
    let face = page_face(job, setup, catalog).ok_or_else(|| format!("The font {} is not available.", job.face))?;
    let sheet = Sheet::of(job, setup);
    let family = xml_escape(&face.family);
    let mut body = String::new();
    let mut first = true;
    for page in job.pages.iter().flatten() {
        for k in 0..job.lines {
            let text = page.lines.get(k).map_or("", |l| l.text.trim_end());
            body.push_str("<w:p><w:pPr>");
            if k == 0 && !first {
                body.push_str("<w:pageBreakBefore/>");
            }
            body.push_str("</w:pPr>");
            if !text.is_empty() {
                body.push_str(&format!(r#"<w:r><w:t xml:space="preserve">{}</w:t></w:r>"#, xml_escape(text)));
            }
            body.push_str("</w:p>");
        }
        first = false;
    }
    let [l, t, r, b] = sheet.area;
    let orient = if setup.landscape { r#" w:orient="landscape""# } else { "" };
    let document = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            "\r\n",
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body>{body}"#,
            r#"<w:sectPr><w:pgSz w:w="{w}" w:h="{h}"{orient}/><w:pgMar w:top="{top}" w:right="{right}" w:bottom="{bottom}" w:left="{left}" w:header="0" w:footer="0" w:gutter="0"/></w:sectPr></w:body></w:document>"#
        ),
        body = body,
        w = sheet.width,
        h = sheet.height,
        orient = orient,
        top = t,
        right = (sheet.width - r).max(0),
        bottom = (sheet.height - b).max(0),
        left = l,
    );
    // Normal: the page face at its size, every line exactly one line step apart, no space between paragraphs.
    let styles = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            "\r\n",
            r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
            r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:eastAsia="{f}" w:cs="{f}"/><w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/></w:rPr></w:rPrDefault>"#,
            r#"<w:pPrDefault><w:pPr><w:spacing w:before="0" w:after="0" w:line="{step}" w:lineRule="exact"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
            r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:pPr><w:spacing w:before="0" w:after="0" w:line="{step}" w:lineRule="exact"/></w:pPr><w:rPr><w:rFonts w:ascii="{f}" w:hAnsi="{f}" w:eastAsia="{f}" w:cs="{f}"/><w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/></w:rPr></w:style>"#,
            "</w:styles>"
        ),
        f = family,
        sz = face.points * 2,
        step = face.step.max(1),
    );
    let key = font_key(&face.data);
    let font_table = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            "\r\n",
            r#"<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<w:font w:name="{f}"><w:pitch w:val="fixed"/><w:embedRegular r:id="rIdFont1" w:fontKey="{key}"/></w:font></w:fonts>"#
        ),
        f = family,
        key = key,
    );
    let font = obfuscated(&face.data, &key);
    let parts: [(&str, &[u8]); 9] = [
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", PACKAGE_RELS.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/settings.xml", SETTINGS.as_bytes()),
        ("word/fontTable.xml", font_table.as_bytes()),
        ("word/_rels/fontTable.xml.rels", FONT_RELS.as_bytes()),
        ("word/fonts/font1.odttf", &font),
    ];
    Ok((crate::docx::deflated_zip(&parts), face.notes))
}

/// The key an embedded font is obfuscated with, as a GUID in braces: made from the font's own bytes (FNV-1a, twice
/// over), so the same font gives the same file.
fn font_key(data: &[u8]) -> String {
    let fnv = |seed: u64| data.iter().fold(seed, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    let (a, b) = (fnv(0xcbf2_9ce4_8422_2325), fnv(0x8422_2325_cbf2_9ce4));
    let hex = format!("{a:016X}{b:016X}");
    format!("{{{}-{}-{}-{}-{}}}", &hex[0..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..32])
}

/// The font obfuscated with `key` (part 1 section 17.8.1): its first 32 bytes each XORed with a byte of the key's
/// 16, read from the GUID's hexadecimal digits from the last pair to the first.
fn obfuscated(data: &[u8], key: &str) -> Vec<u8> {
    let digits: Vec<u8> = key.bytes().filter(u8::is_ascii_hexdigit).collect();
    let hex = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
    let bytes: Vec<u8> = (0..16).map(|i| hex(digits[30 - 2 * i]) << 4 | hex(digits[31 - 2 * i])).collect();
    let mut out = data.to_vec();
    for (i, b) in out.iter_mut().take(32).enumerate() {
        *b ^= bytes[i % 16];
    }
    out
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Characters XML 1.0 cannot hold are left out.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    "\r\n",
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Default Extension="odttf" ContentType="application/vnd.openxmlformats-officedocument.obfuscatedFont"/>"#,
    r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#,
    r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#,
    r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#,
    r#"<Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/>"#,
    "</Types>"
);

const PACKAGE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    "\r\n",
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
    "</Relationships>"
);

const DOCUMENT_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    "\r\n",
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/>"#,
    "</Relationships>"
);

const FONT_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    "\r\n",
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rIdFont1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/font" Target="fonts/font1.odttf"/>"#,
    "</Relationships>"
);

/// The embedded fonts are kept when Word saves the file again.
const SETTINGS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    "\r\n",
    r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:embedTrueTypeFonts/></w:settings>"#
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctext::Shown;
    use crate::format::{format, Layout};
    use crate::print_geometry::PageFont;
    use std::rc::Rc;

    #[test]
    fn braille_pages_become_word_paragraphs_in_the_embedded_braille_font() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/fonts");
        let catalog = Catalog::of_files(vec![dir.join("BrailleCraft-Braille-north-american.ttf")]);
        let shown = Shown::plain(",hello _w & more");
        let pages = format(&shown, &Layout::braille(40, 25), None);
        let job = Job {
            title: "Test".to_string(),
            pages: pages.into_iter().map(|p| Some(Rc::new(p))).collect(),
            interline: Vec::new(),
            page_font: PageFont::Braille,
            face: "BrailleCraft North American".to_string(),
            size: None,
            lines: 25,
            chars: 40,
            line_numbers: false,
            number_face: String::new(),
            number_size: 10,
            margins: None,
            attributes: Vec::new(),
            structure: Default::default(),
            language: None,
        };
        let (bytes, notes) = docx(&job, &PrinterSetup::default(), &catalog).unwrap_or_else(|e| panic!("{e}"));
        assert!(notes.is_empty(), "{notes:?}");
        let parts = crate::docx::parts(&bytes).unwrap_or_else(|e| panic!("{e}"));
        let part = |name: &str| String::from_utf8_lossy(&crate::docx::part(&parts, name).unwrap_or_else(|| panic!("{name}"))).into_owned();
        let document = part("word/document.xml");
        assert!(document.contains(",hello _w &amp; more"), "{document}");
        assert_eq!(document.matches("<w:p>").count(), 25, "one paragraph per page line");
        assert!(part("word/styles.xml").contains(r#"w:ascii="BrailleCraft North American""#));
        assert!(part("word/styles.xml").contains(r#"w:lineRule="exact""#));
        let table = part("word/fontTable.xml");
        let key = table.split("w:fontKey=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or_default().to_string();
        // Undoing the obfuscation gives the font back.
        let embedded = crate::docx::part(&parts, "word/fonts/font1.odttf").unwrap_or_default().to_vec();
        let original = std::fs::read(dir.join("BrailleCraft-Braille-north-american.ttf")).unwrap_or_default();
        assert_eq!(obfuscated(&embedded, &key), original);
        assert_ne!(embedded[..32], original[..32]);
    }

    #[test]
    fn font_key_is_a_guid_in_braces() {
        let key = font_key(b"abc");
        assert_eq!(key.len(), 38);
        assert!(key.starts_with('{') && key.ends_with('}') && key.matches('-').count() == 4, "{key}");
    }
}
