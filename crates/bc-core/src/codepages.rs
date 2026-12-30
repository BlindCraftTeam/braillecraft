//! The code pages Save As offers for formatted text (.prf), in the order it lists them, and how each writes a
//! character (spec 04d-E, 04d-F).
//!
//! A converter is made for the chosen name: a Windows code page where one exists, dedicated converters for
//! UTF-16 and UTF-32, and plain Latin-1 for a name with no converter. A character the converter cannot write is
//! written '#', and no converter writes anything before the text (no byte-order mark, spec A15.5). Text is converted
//! one UTF-16 unit at a time, as the page writer hands the converter one unit: a character above U+FFFF is written
//! as its surrogate pair in UTF-16; every other converter fails on each lone half, so it is written "##".
//!
//! A name written through a Windows code page uses that page's own table, as Windows itself wrote it
//! (data/windows-code-pages.bin, from the windows-code-pages CI artifact by tools/codepages/make_windows_tables.py).
//! ISO-8859-14, which is not written through a Windows code page, and ISO-8859-10, whose Windows code page
//! (28600) a standard Windows does not have, keep the tables of data/codepages.txt. For ISO-8859-10 the missing
//! page falls back to the toolkit's own conversion table, which is the standard ISO-8859-10 mapping and the same as
//! the data/codepages.txt row for 0x80 to 0xFF; a character it cannot write is written '#'. ISO-2022-JP is read by
//! encoding_rs: Windows gives no table for reading it one byte sequence at a time.

use std::collections::HashMap;
use std::sync::OnceLock;

/// The Windows code page each name is written through (spec 04d-F, the code page switch).
fn windows_page(name: &str) -> Option<u32> {
    Some(match name {
        "ISO-8859-2" => 28592,
        "ISO-8859-3" => 28593,
        "ISO-8859-4" => 28594,
        "ISO-8859-5" => 28595,
        "ISO-8859-6" => 28596,
        "ISO-8859-7" => 28597,
        "ISO-8859-8" => 28598,
        "ISO-8859-9" => 28599,
        "ISO-8859-11" | "WINDOWS-874" => 874,
        "ISO-8859-13" => 28603,
        "ISO-8859-15" => 28605,
        "KOI8-R" => 20866,
        "KOI8-U" => 21866,
        "WINDOWS-437" => 437,
        "WINDOWS-866" => 866,
        "WINDOWS-932" => 932,
        "WINDOWS-936" => 936,
        "WINDOWS-949" => 949,
        "WINDOWS-950" => 950,
        "WINDOWS-1250" => 1250,
        "WINDOWS-1251" => 1251,
        "WINDOWS-1252" => 1252,
        "WINDOWS-1253" => 1253,
        "WINDOWS-1254" => 1254,
        "WINDOWS-1255" => 1255,
        "WINDOWS-1256" => 1256,
        "WINDOWS-1257" => 1257,
        "WINDOWS-1258" => 1258,
        "EUC-JP" => 20932,
        "MacRoman" => 10000,
        "MacJapanese" => 10001,
        "MacChineseTrad" => 10002,
        "MacKorean" => 10003,
        "MacArabic" => 10004,
        "MacHebrew" => 10005,
        "MacGreek" => 10006,
        "MacCyrillic" => 10007,
        "MacChineseSimp" => 10008,
        "MacRomanian" => 10010,
        "MacThai" => 10021,
        "MacCentralEurRoman" => 10029,
        "MacIcelandic" => 10079,
        "MacCroatian" => 10082,
        "ISO-2022-JP" => 50222,
        _ => return None,
    })
}

/// One Windows code page: the bytes it writes for each UTF-16 unit, and the units it reads for each byte sequence.
struct WindowsPage {
    write: HashMap<u16, Vec<u8>>,
    read: HashMap<Vec<u8>, Vec<u16>>,
}

/// The Windows code pages, by number (data/windows-code-pages.bin).
fn windows_pages() -> &'static HashMap<u32, WindowsPage> {
    static PAGES: OnceLock<HashMap<u32, WindowsPage>> = OnceLock::new();
    PAGES.get_or_init(|| {
        let data: &[u8] = include_bytes!("../data/windows-code-pages.bin");
        let mut out = HashMap::new();
        let mut at = 6;
        let mut take = |n: usize| {
            let s = &data[at..at + n];
            at += n;
            s
        };
        let u16_at = |s: &[u8]| u16::from_le_bytes([s[0], s[1]]);
        let u32_at = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let count = u16_at(take(2));
        for _ in 0..count {
            let page = u32_at(take(4));
            let n = u32_at(take(4));
            let mut write = HashMap::with_capacity(n as usize);
            for _ in 0..n {
                let unit = u16_at(take(2));
                let len = take(1)[0] as usize;
                write.insert(unit, take(len).to_vec());
            }
            let n = u32_at(take(4));
            let mut read = HashMap::with_capacity(n as usize);
            for _ in 0..n {
                let len = take(1)[0] as usize;
                let bytes = take(len).to_vec();
                let m = take(1)[0] as usize;
                let units = take(2 * m).chunks_exact(2).map(u16_at).collect();
                read.insert(bytes, units);
            }
            out.insert(page, WindowsPage { write, read });
        }
        out
    })
}

fn windows(name: &str) -> Option<&'static WindowsPage> {
    windows_page(name).and_then(|p| windows_pages().get(&p))
}

/// The names in the order Save As lists them; the first is chosen every time.
/// The name `decode` takes for a Windows code page number; None for a number no listed name stands for.
pub fn name_of_page(page: u32) -> Option<&'static str> {
    // ISO-8859-1 is read as Latin-1 without a Windows page.
    if page == 28591 {
        return Some("ISO-8859-1");
    }
    NAMES.iter().copied().find(|n| windows_page(n) == Some(page))
}

pub const NAMES: [&str; 82] = [
    "ISO-8859-1", "ISO-8859-2", "ISO-8859-3", "ISO-8859-4", "ISO-8859-5", "ISO-8859-6", "ISO-8859-7", "ISO-8859-8",
    "ISO-8859-9", "ISO-8859-10", "ISO-8859-11", "ISO-8859-12", "ISO-8859-13", "ISO-8859-14", "ISO-8859-15", "KOI8-R",
    "KOI8-U", "WINDOWS-437", "WINDOWS-866", "WINDOWS-874", "WINDOWS-932", "WINDOWS-936", "WINDOWS-949", "WINDOWS-950",
    "WINDOWS-1250", "WINDOWS-1251", "WINDOWS-1252", "WINDOWS-1253", "WINDOWS-1254", "WINDOWS-1255", "WINDOWS-1256",
    "WINDOWS-1257", "WINDOWS-1258", "WINDOWS-1361", "UTF-7", "UTF-8", "EUC-JP", "UTF-16BE", "UTF-16LE", "UTF-32BE",
    "UTF-32LE", "MacRoman", "MacJapanese", "MacChineseTrad", "MacKorean", "MacArabic", "MacHebrew", "MacGreek",
    "MacCyrillic", "MacDevanagari", "MacGurmukhi", "MacGujarati", "MacOriya", "MacBengali", "MacTamil", "MacTelugu",
    "MacKannada", "MacMalayalam", "MacSinhalese", "MacBurmese", "MacKhmer", "MacThai", "MacLaotian", "MacGeorgian",
    "MacArmenian", "MacChineseSimp", "MacTibetan", "MacMongolian", "MacEthiopic", "MacCentralEurRoman",
    "MacVietnamese", "MacExtArabic", "MacSymbol", "MacDingbats", "MacTurkish", "MacCroatian", "MacIcelandic",
    "MacRomanian", "MacCeltic", "MacGaelic", "MacKeyboardGlyphs", "ISO-2022-JP",
];

/// The single-byte code pages: per name, the byte for each character it defines.
fn single_byte() -> &'static HashMap<String, HashMap<char, u8>> {
    static TABLES: OnceLock<HashMap<String, HashMap<char, u8>>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut out = HashMap::new();
        for line in include_str!("../data/codepages.txt").lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let Some((name, row)) = line.split_once('\t') else { continue };
            let mut map = HashMap::new();
            for (b, cell) in row.split(' ').enumerate() {
                if let Some(c) = u32::from_str_radix(cell, 16).ok().and_then(char::from_u32) {
                    map.entry(c).or_insert(b as u8);
                }
            }
            out.insert(name.to_string(), map);
        }
        out
    })
}

/// The single-byte code pages read: per name, the character of each byte (None where the page has none).
fn single_byte_read() -> &'static HashMap<String, [Option<char>; 256]> {
    static TABLES: OnceLock<HashMap<String, [Option<char>; 256]>> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut out = HashMap::new();
        for line in include_str!("../data/codepages.txt").lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let Some((name, row)) = line.split_once('\t') else { continue };
            let mut map = [None; 256];
            for (b, cell) in row.split(' ').enumerate().take(256) {
                map[b] = u32::from_str_radix(cell, 16).ok().and_then(char::from_u32);
            }
            out.insert(name.to_string(), map);
        }
        out
    })
}

/// Bytes read in the named code page, as an import reads a text file: a leading byte-order mark is dropped; a byte the
/// page does not define reads as the character of the same number (as Windows reads it); a name with no converter
/// reads as Latin-1.
pub fn decode(name: &str, bytes: &[u8]) -> String {
    let text = match name {
        "UTF-8" => String::from_utf8_lossy(bytes).into_owned(),
        "UTF-16LE" | "UTF-16BE" => {
            let units = bytes.chunks_exact(2).map(|p| {
                if name == "UTF-16LE" { u16::from_le_bytes([p[0], p[1]]) } else { u16::from_be_bytes([p[0], p[1]]) }
            });
            char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect()
        }
        "UTF-32LE" | "UTF-32BE" => bytes
            .chunks_exact(4)
            .map(|p| {
                let v = if name == "UTF-32LE" { u32::from_le_bytes([p[0], p[1], p[2], p[3]]) } else { u32::from_be_bytes([p[0], p[1], p[2], p[3]]) };
                char::from_u32(v).unwrap_or('\u{fffd}')
            })
            .collect(),
        "UTF-7" => decode_utf7(bytes),
        "ISO-2022-JP" => encoding_rs::ISO_2022_JP.decode_without_bom_handling(bytes).0.into_owned(),
        _ => {
            if let Some(page) = windows(name) {
                read_windows(page, bytes)
            } else if let Some(table) = single_byte_read().get(name) {
                bytes.iter().map(|&b| table[b as usize].unwrap_or(char::from(b))).collect()
            } else {
                bytes.iter().map(|&b| char::from(b)).collect()
            }
        }
    };
    match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

/// A text file read in the named code page, unless the file shows that it is in Unicode: a byte-order mark, or letters
/// above ASCII that are all right as UTF-8 (text in another code page all but never is). A UTF-16 or UTF-32 page is not
/// used for a file without a zero byte in it. BrailleCraft's own: the original reads coded text in the chosen page
/// whatever it holds, and formatted text as UTF-8 whatever it holds.
pub fn decode_file(name: &str, bytes: &[u8]) -> String {
    let wide = name.starts_with("UTF-16") || name.starts_with("UTF-32");
    match bytes {
        [0xff, 0xfe, 0, 0, ..] => decode("UTF-32LE", bytes),
        [0xff, 0xfe, ..] => decode("UTF-16LE", bytes),
        [0xfe, 0xff, ..] => decode("UTF-16BE", bytes),
        _ if (!bytes.is_ascii() || wide) && !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok() => decode("UTF-8", bytes),
        _ => decode(name, bytes),
    }
}

/// The code page an import reads text in when none has been chosen: the system's when it is ISO-8859-1, ISO-8859-2,
/// WINDOWS-1250 or WINDOWS-1252, else ISO-8859-1.
pub fn default_import(system: Option<&str>) -> &'static str {
    match system {
        Some("ISO-8859-2") => "ISO-8859-2",
        Some("WINDOWS-1250") => "WINDOWS-1250",
        Some("WINDOWS-1252") => "WINDOWS-1252",
        _ => "ISO-8859-1",
    }
}

/// The code page Windows has for a language (a tag as "pl-PL"): Windows-1250 for the languages of Central Europe,
/// Windows-1252 for those of Western Europe, the Americas and most of Africa; None for one with another code page.
pub fn windows_page_of(language: &str) -> Option<&'static str> {
    let tag = language.to_ascii_lowercase().replace('_', "-");
    let mut parts = tag.split('-');
    let name = parts.next().unwrap_or("");
    let cyrillic = parts.any(|p| p == "cyrl");
    match name {
        "sr" | "bs" if tag.contains("latn") || (name == "bs" && !cyrillic) => Some("WINDOWS-1250"),
        "cs" | "hr" | "hu" | "pl" | "ro" | "sk" | "sl" | "sq" => Some("WINDOWS-1250"),
        "af" | "br" | "ca" | "co" | "cy" | "da" | "de" | "en" | "es" | "eu" | "fi" | "fil" | "fo" | "fr" | "fy" | "ga" | "gd" | "gl" | "id" | "is" | "it"
        | "lb" | "ms" | "nb" | "nl" | "nn" | "no" | "oc" | "pt" | "rm" | "sv" | "sw" | "zu" => Some("WINDOWS-1252"),
        _ => None,
    }
}

/// Bytes read through a Windows code page: a two-byte sequence the page reads, else one byte; a byte the page does not
/// read is the character of the same number.
fn read_windows(page: &WindowsPage, bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if let Some(u) = bytes.get(i..i + 2).and_then(|pair| page.read.get(pair)) {
            units.extend(u);
            i += 2;
        } else if let Some(u) = page.read.get(&bytes[i..i + 1]) {
            units.extend(u);
            i += 1;
        } else {
            units.push(u16::from(bytes[i]));
            i += 1;
        }
    }
    char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')).collect()
}

/// UTF-7 for one character (RFC 2152): letters, digits, space, line ends and the characters '(),-./:?' as
/// themselves, '+' as "+-", every other character as "+", the base64 of its UTF-16, "-".
fn utf7(c: char) -> Vec<u8> {
    const DIRECT: &str = "'(),-./:? \t\r\n";
    if c.is_ascii_alphanumeric() || DIRECT.contains(c) {
        return vec![c as u8];
    }
    if c == '+' {
        return b"+-".to_vec();
    }
    const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut units = [0u16; 2];
    let bytes: Vec<u8> = c.encode_utf16(&mut units).iter().flat_map(|u| u.to_be_bytes()).collect();
    let mut out = vec![b'+'];
    let mut bits = 0u32;
    let mut n = 0;
    for b in bytes {
        bits = (bits << 8) | u32::from(b);
        n += 8;
        while n >= 6 {
            n -= 6;
            out.push(B64[((bits >> n) & 63) as usize]);
        }
    }
    if n > 0 {
        out.push(B64[((bits << (6 - n)) & 63) as usize]);
    }
    out.push(b'-');
    out
}

/// UTF-7 read (RFC 2152): "+" then base64 of UTF-16 up to a "-" or a byte that is not base64; "+-" is "+".
fn decode_utf7(bytes: &[u8]) -> String {
    let value = |b: u8| match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        if b != b'+' {
            out.push(char::from(b));
            continue;
        }
        if bytes.get(i) == Some(&b'-') {
            out.push('+');
            i += 1;
            continue;
        }
        let (mut bits, mut n, mut units) = (0u32, 0, Vec::new());
        while let Some(v) = bytes.get(i).copied().and_then(value) {
            bits = (bits << 6) | u32::from(v);
            n += 6;
            if n >= 16 {
                n -= 16;
                units.push((bits >> n) as u16);
            }
            i += 1;
        }
        if bytes.get(i) == Some(&b'-') {
            i += 1;
        }
        out.extend(char::decode_utf16(units).map(|c| c.unwrap_or('\u{fffd}')));
    }
    out
}

/// One character in the named code page; None when the code page cannot write it. A character above U+FFFF is
/// written only by UTF-16 (one unit at a time, spec A15.5).
pub fn encode_char(name: &str, c: char) -> Option<Vec<u8>> {
    let mut units = [0u16; 2];
    if c.len_utf16() > 1 && !name.starts_with("UTF-16") {
        return None;
    }
    match name {
        "UTF-7" => return Some(utf7(c)),
        "UTF-8" => return Some(c.to_string().into_bytes()),
        "UTF-16BE" => return Some(c.encode_utf16(&mut units).iter().flat_map(|u| u.to_be_bytes()).collect()),
        "UTF-16LE" => return Some(c.encode_utf16(&mut units).iter().flat_map(|u| u.to_le_bytes()).collect()),
        "UTF-32BE" => return Some((c as u32).to_be_bytes().to_vec()),
        "UTF-32LE" => return Some((c as u32).to_le_bytes().to_vec()),
        _ => {}
    }
    if let Some(page) = windows(name) {
        // One UTF-16 unit at a time, as Windows was asked: a character outside the BMP cannot be written.
        let u = c.encode_utf16(&mut units);
        return if u.len() == 1 { page.write.get(&u[0]).cloned() } else { None };
    }
    if let Some(table) = single_byte().get(name) {
        return table.get(&c).map(|b| vec![*b]);
    }
    // ISO-8859-1, and a name with no converter: plain Latin-1.
    ((c as u32) <= 0xFF).then(|| vec![c as u32 as u8])
}

/// Text in the named code page, one character at a time; a character it cannot write is written '#', once for each
/// of its UTF-16 units (a character above U+FFFF is "##").
pub fn encode(name: &str, text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars() {
        match encode_char(name, c) {
            Some(b) => out.extend(b),
            None => {
                let hash = encode_char(name, '#').unwrap_or_else(|| vec![b'#']);
                for _ in 0..c.len_utf16() {
                    out.extend(&hash);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_page_of_a_language_in_windows() {
        for (language, page) in [("en-US", "WINDOWS-1252"), ("pl", "WINDOWS-1250"), ("bs-Cyrl-BA", "ISO-8859-1"), ("sr-Latn-RS", "WINDOWS-1250"), ("ru-RU", "ISO-8859-1"), ("ja", "ISO-8859-1"), ("", "ISO-8859-1")] {
            assert_eq!(default_import(windows_page_of(language)), page, "{language}");
        }
    }

    #[test]
    fn every_listed_code_page_has_its_table() {
        for name in NAMES {
            let latin1 = name == "ISO-8859-1" || name == "ISO-8859-12" || name == "WINDOWS-1361";
            if let Some(p) = windows_page(name) {
                assert!(windows_pages().contains_key(&p), "{name} {p}");
            } else if !name.starts_with("UTF") && !name.starts_with("Mac") && !latin1 {
                assert!(single_byte().contains_key(name), "{name}");
            }
        }
    }

    #[test]
    fn windows_tables_as_windows_writes_them() {
        // Windows-1252 writes and reads its C1 bytes; 932 has no yen sign at 0x5C.
        assert_eq!(encode("WINDOWS-1252", "\u{81}"), b"\x81".to_vec());
        assert_eq!(encode("WINDOWS-932", "\u{a5}"), b"#".to_vec());
        assert_eq!(decode("WINDOWS-932", b"\x82\xa0A"), "\u{3042}A");
        assert_eq!(decode("MacJapanese", b"\x82\xa0"), "\u{3042}");
    }

    #[test]
    fn characters_are_written_in_the_chosen_code_page() {
        assert_eq!(encode("ISO-8859-1", "Caf\u{e9} \u{3b1}"), b"Caf\xe9 #".to_vec());
        assert_eq!(encode("WINDOWS-1252", "\u{20ac}5"), b"\x805".to_vec());
        assert_eq!(encode("WINDOWS-437", "\u{e9}"), b"\x82".to_vec());
        assert_eq!(encode("KOI8-R", "\u{430}"), b"\xc1".to_vec());
        assert_eq!(encode("UTF-16LE", "A"), b"A\0".to_vec());
        assert_eq!(encode("UTF-7", "A\u{e9}"), b"A+AOk-".to_vec());
        assert_eq!(encode("WINDOWS-932", "\u{3042}"), b"\x82\xa0".to_vec());
        // A Mac code page with no converter writes plain Latin-1.
        assert_eq!(encode("MacTibetan", "\u{e9}\u{f40}"), b"\xe9#".to_vec());
        assert_eq!(encode("MacRoman", "\u{e9}"), b"\x8e".to_vec());
    }

    #[test]
    fn unicode_converters_write_no_byte_order_mark_and_one_unit_at_a_time() {
        assert_eq!(encode("UTF-16LE", "a"), vec![0x61, 0x00]);
        assert_eq!(encode("UTF-32BE", "a"), vec![0, 0, 0, 0x61]);
        // A character above U+FFFF: its surrogate pair in UTF-16, "##" in every other converter.
        assert_eq!(encode("UTF-16BE", "\u{1F600}"), vec![0xd8, 0x3d, 0xde, 0x00]);
        assert_eq!(encode("UTF-32LE", "\u{1F600}"), "#\0\0\0#\0\0\0".as_bytes().to_vec());
        assert_eq!(encode("UTF-8", "\u{1F600}"), b"##".to_vec());
        assert_eq!(encode("WINDOWS-1252", "\u{1F600}"), b"##".to_vec());
    }

    #[test]
    fn text_is_read_in_the_chosen_code_page() {
        assert_eq!(decode("WINDOWS-1252", b"\x80 \x93a\x94"), "\u{20ac} \u{201c}a\u{201d}");
        assert_eq!(decode("ISO-8859-1", b"Caf\xe9"), "Caf\u{e9}");
        assert_eq!(decode("UTF-8", "\u{feff}Caf\u{e9}".as_bytes()), "Caf\u{e9}");
        assert_eq!(decode("UTF-16LE", b"A\0"), "A");
        // A byte Windows-1252 does not define reads as the same-numbered character.
        assert_eq!(decode("WINDOWS-1252", b"\x81"), "\u{81}");
        assert_eq!(decode("WINDOWS-437", b"\x82"), "\u{e9}");
        assert_eq!(decode("UTF-7", b"A+AOk-+-"), "A\u{e9}+");
    }

    #[test]
    fn iso_8859_10_matches_the_toolkit_table() {
        assert_eq!(decode("ISO-8859-10", b"\xa1\xbd\xff"), "\u{104}\u{2015}\u{138}");
        assert_eq!(encode("ISO-8859-10", "\u{104}\u{2015}\u{138}"), b"\xa1\xbd\xff".to_vec());
        assert_eq!(encode("ISO-8859-10", "\u{20ac}"), b"#".to_vec());
    }
}
