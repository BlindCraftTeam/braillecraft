//! HWP (Hangul Word Processor 5) import's reader step. The specified step writes the BodyText streams' raw bytes
//! as hex text (spec B27 section 3), which makes an HWP document come in as hex digits; this reader is BrailleCraft's
//! own addition (spec B27 section 10) and reads the document's text: the FileHeader's flags, the DocInfo's styles
//! and each BodyText section's records (raw deflate when the document is compressed), each paragraph's text
//! (PARA_TEXT, UTF-16LE) with its control characters as line and tab codes, and its style (PARA_HEADER) as the
//! template's heading style where the names match.

use std::io::Read;

const O: char = '\x1c';
const C: char = '\x1f';

/// Record tags (HWP 5.0 file format, HWPTAG_BEGIN 0x10).
const TAG_STYLE: u32 = 0x10 + 10;
const TAG_PARA_HEADER: u32 = 0x10 + 50;
const TAG_PARA_TEXT: u32 = 0x10 + 51;
const TAG_CTRL_HEADER: u32 = 0x10 + 55;

fn u16_at(d: &[u8], at: usize) -> usize {
    d.get(at..at + 2).map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

fn u32_at(d: &[u8], at: usize) -> u32 {
    d.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The records of a stream: (tag, level, data). A record header is tag (10 bits), level (10 bits) and size (12
/// bits, 0xFFF: the size follows as 4 bytes); a record cut short ends the list.
fn records(d: &[u8]) -> Vec<(u32, u32, &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 4 <= d.len() {
        let h = u32_at(d, at);
        at += 4;
        let mut size = (h >> 20) as usize;
        if size == 0xFFF {
            size = u32_at(d, at) as usize;
            at += 4;
        }
        let Some(data) = d.get(at..at.saturating_add(size)) else { break };
        out.push((h & 0x3FF, (h >> 10) & 0x3FF, data));
        at += size;
    }
    out
}

/// A length-prefixed UTF-16LE string at `at`: (the string, the offset after it).
fn wstr(d: &[u8], at: usize) -> (String, usize) {
    let n = u16_at(d, at);
    let units: Vec<u16> = (0..n).map(|k| u16_at(d, at + 2 + 2 * k) as u16).collect();
    (String::from_utf16_lossy(&units), at + 2 + 2 * n)
}

fn stream(file: &mut cfb::CompoundFile<std::io::Cursor<&[u8]>>, path: &str, compressed: bool) -> Option<Vec<u8>> {
    let mut raw = Vec::new();
    file.open_stream(path).ok()?.read_to_end(&mut raw).ok()?;
    if !compressed {
        return Some(raw);
    }
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(&raw[..]).read_to_end(&mut out).ok()?;
    Some(out)
}

/// The document's text as internal text: each paragraph between its style's codes ([es~NAME] ... [ee~NAME]), a
/// heading style where the HWP style is an outline level the template has a heading for, or a style of the same
/// name; any other paragraph para.. `styles` are the template's style names. An encrypted or distribution document,
/// or a file that is not an HWP 5 document, is an error.
pub fn import(bytes: &[u8], styles: &[String]) -> Result<Vec<u8>, String> {
    const NOT_HWP: &str = crate::mark!("This is not an HWP 5 document that BrailleCraft can read.");
    let mut file = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).map_err(|_| NOT_HWP.to_string())?;
    let header = stream(&mut file, "/FileHeader", false).ok_or(NOT_HWP)?;
    if !header.starts_with(b"HWP Document File") {
        return Err(NOT_HWP.into());
    }
    // FileHeader properties: bit 0 compressed, bit 1 password, bit 2 distribution document (its text is encrypted).
    let flags = u32_at(&header, 36);
    if flags & 6 != 0 {
        return Err(crate::mark!("This HWP document is password protected or a distribution document and cannot be imported.").into());
    }
    let compressed = flags & 1 != 0;
    // The styles in their id order: (local name, English name).
    let info = stream(&mut file, "/DocInfo", compressed).unwrap_or_default();
    let names: Vec<(String, String)> = records(&info)
        .into_iter()
        .filter(|r| r.0 == TAG_STYLE)
        .map(|(_, _, d)| {
            let (local, at) = wstr(d, 0);
            (local, wstr(d, at).0)
        })
        .collect();
    let style = |id: usize| -> String {
        let has = |s: &str| styles.iter().find(|t| t.eq_ignore_ascii_case(s)).cloned();
        let Some((local, english)) = names.get(id) else { return "para.".into() };
        // INFERENCE: the outline styles ("Outline N", "개요 N") are the headings, as Word's Heading N are.
        let level = [english.strip_prefix("Outline "), local.strip_prefix("개요 ")].into_iter().flatten().find_map(|n| n.trim().parse::<u32>().ok());
        level.and_then(|n| has(&format!("h{n}."))).or_else(|| has(english)).or_else(|| has(local)).unwrap_or_else(|| "para.".into())
    };
    // The sections in their number order.
    let mut sections: Vec<(u32, String)> = file
        .read_storage("/BodyText")
        .map(|e| e.filter(|e| e.is_stream()).filter_map(|e| Some((e.name().strip_prefix("Section")?.parse().ok()?, e.path().to_string_lossy().into_owned()))).collect())
        .unwrap_or_default();
    sections.sort();
    let mut out = String::new();
    for (_, path) in sections {
        let Some(body) = stream(&mut file, &path, compressed) else { continue };
        let mut name = String::from("para.");
        // Headers and footers (controls "head" and "foot") are left out with every record below them.
        let mut skip_below: Option<u32> = None;
        for (tag, level, d) in records(&body) {
            if let Some(l) = skip_below {
                if level > l {
                    continue;
                }
                skip_below = None;
            }
            match tag {
                TAG_CTRL_HEADER if d.starts_with(b"daeh") || d.starts_with(b"toof") => skip_below = Some(level),
                TAG_PARA_HEADER => name = style(d.get(10).copied().unwrap_or(0) as usize),
                TAG_PARA_TEXT => {
                    let text = para_text(d);
                    if !text.is_empty() {
                        out.push_str(&format!("{O}es~{name}{C}{text}{O}ee~{name}{C}"));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out.into_bytes())
}

/// A paragraph's text (PARA_TEXT): the characters, with the control characters below 32 by their kind: a
/// character control is one unit (10 line break [l], 24 hyphen, 30 non-breaking space, 31 fixed-width space; 13
/// the paragraph end and the others nothing), an inline or extended control eight units (9 the tab [>]; fields,
/// tables, notes and the rest nothing here).
fn para_text(d: &[u8]) -> String {
    let units: Vec<u16> = d.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    let mut out = String::new();
    let mut plain = Vec::new();
    let flush = |plain: &mut Vec<u16>, out: &mut String| {
        out.extend(char::decode_utf16(plain.drain(..)).map(|c| c.unwrap_or('\u{fffd}')));
    };
    let mut k = 0;
    while k < units.len() {
        let c = units[k];
        if c >= 32 {
            plain.push(c);
            k += 1;
            continue;
        }
        flush(&mut plain, &mut out);
        match c {
            0 | 13 | 25..=29 => k += 1,
            10 => {
                out.push_str(&format!("{O}l{C}"));
                k += 1;
            }
            24 => {
                out.push('-');
                k += 1;
            }
            30 => {
                out.push('\u{a0}');
                k += 1;
            }
            31 => {
                out.push(' ');
                k += 1;
            }
            9 => {
                out.push_str(&format!("{O}>{C}"));
                k += 8;
            }
            _ => k += 8,
        }
    }
    flush(&mut plain, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small HWP 5 document (tests/samples/sample.hwp): compressed, two styles, two sections, a header.
    #[test]
    #[ignore]
    fn write_sample() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.hwp"), sample()).unwrap();
    }

    fn record(tag: u32, level: u32, data: &[u8]) -> Vec<u8> {
        let mut r = (tag | (level << 10) | ((data.len() as u32) << 20)).to_le_bytes().to_vec();
        r.extend(data);
        r
    }

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    fn style_record(local: &str, english: &str) -> Vec<u8> {
        let mut d = Vec::new();
        for s in [local, english] {
            d.extend((s.encode_utf16().count() as u16).to_le_bytes());
            d.extend(utf16(s));
        }
        d.extend([0u8; 8]);
        record(TAG_STYLE, 0, &d)
    }

    fn para(style: u8, text: &[u8]) -> Vec<u8> {
        let mut h = vec![0u8; 22];
        h[10] = style;
        [record(TAG_PARA_HEADER, 0, &h), record(TAG_PARA_TEXT, 1, text)].concat()
    }

    fn deflate(d: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(d).unwrap();
        e.finish().unwrap()
    }

    fn sample() -> Vec<u8> {
        use std::io::Write;
        let mut header = b"HWP Document File".to_vec();
        header.resize(256, 0);
        header[36] = 1;
        let info = [style_record("바탕글", "Normal"), style_record("개요 1", "Outline 1")].concat();
        let tab: Vec<u8> = [9u16, 0, 0, 0, 0, 0, 0, 9].iter().flat_map(|u| u.to_le_bytes()).collect();
        let mut second = utf16("a");
        second.extend(&tab);
        second.extend(utf16("b\nc\r"));
        let mut head = b"daeh".to_vec();
        head.resize(8, 0);
        let section0 = [
            para(1, &utf16("Title\r")),
            para(0, &second),
            record(TAG_CTRL_HEADER, 1, &head),
            record(TAG_PARA_HEADER, 2, &[0; 22]),
            record(TAG_PARA_TEXT, 3, &utf16("Running head\r")),
        ]
        .concat();
        let mut file = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
        file.create_stream("/\u{5}HwpSummaryInformation").unwrap().write_all(b"summary").unwrap();
        file.create_stream("/FileHeader").unwrap().write_all(&header).unwrap();
        file.create_stream("/DocInfo").unwrap().write_all(&deflate(&info)).unwrap();
        file.create_storage("/BodyText").unwrap();
        file.create_stream("/BodyText/Section1").unwrap().write_all(&deflate(&para(0, &utf16("안녕 café ‘x’\r")))).unwrap();
        file.create_stream("/BodyText/Section0").unwrap().write_all(&deflate(&section0)).unwrap();
        file.flush().unwrap();
        file.into_inner().into_inner()
    }

    #[test]
    fn hwp_reads_paragraphs_styles_and_controls() {
        let bytes = sample();
        assert_eq!(crate::filekind::detect("letter.bin", &bytes), crate::filekind::FileKind::Hangul);
        let styles = vec!["h1.".to_string(), "para.".to_string()];
        let got = String::from_utf8(import(&bytes, &styles).unwrap()).unwrap().replace(O, "[").replace(C, "]");
        assert_eq!(got, "[es~h1.]Title[ee~h1.][es~para.]a[>]b[l]c[ee~para.][es~para.]안녕 café ‘x’[ee~para.]");
        // The shipped sample is this document.
        assert_eq!(import(include_bytes!("../tests/samples/sample.hwp"), &styles).unwrap(), import(&bytes, &styles).unwrap());
        // Without a heading style in the template, the outline paragraph is para..
        assert!(String::from_utf8(import(&bytes, &[]).unwrap()).unwrap().starts_with("\x1ces~para.\x1fTitle"));
        assert!(import(b"HWP Document File V3.00", &styles).is_err());
    }
}
