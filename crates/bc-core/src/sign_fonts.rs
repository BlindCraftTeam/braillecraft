//! Fonts of signs whose text is kept as places in the font (U+F020 to U+F0FF, or one byte), not as the signs they show:
//! Symbol, MT Extra, Wingdings, Wingdings 2 and Wingdings 3.

/// The signs of `text`, written in the font `name`: its places U+F0xx as the characters they show. The upper piece of a
/// bracket built from pieces is the bracket, and its other pieces are left out. None when nothing is to be changed.
pub fn text(name: &str, text: &str) -> Option<String> {
    if !text.chars().any(own_place) {
        return None;
    }
    let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    let sign: fn(u8) -> Option<char> = if name.contains("extra") && ["mt", "euclid"].iter().any(|f| name.starts_with(f)) {
        extra
    } else if name.starts_with("symbol") || name.starts_with("euclidsymbol") {
        |place| symbol(place).or_else(|| piece(place))
    } else if name.starts_with("wingdings2") {
        |place| at(&[(0x4f, '✗'), (0x50, '✓'), (0x51, '☒'), (0x52, '☑'), (0x99, '○'), (0xa2, '■'), (0xa3, '□')], place)
    } else if name.starts_with("wingdings3") {
        |place| at(&[(0x70, '▲'), (0x71, '▼'), (0x72, '△'), (0x73, '▽'), (0x74, '◀'), (0x75, '▶')], place)
    } else if name.starts_with("wingdings") {
        wingdings
    } else {
        return None;
    };
    Some(text.chars().map(|c| if own_place(c) { sign(c as u32 as u8).unwrap_or(c) } else { c }).filter(|c| *c != LEFT_OUT).collect())
}

/// The sign a table gives for a place.
fn at(places: &[(u8, char)], place: u8) -> Option<char> {
    places.iter().find(|(p, _)| *p == place).map(|(_, c)| *c)
}

/// Whether a character is a place in a font of signs.
pub fn own_place(c: char) -> bool {
    ('\u{f020}'..='\u{f0ff}').contains(&c)
}

/// What `piece` gives for a piece of a bracket that says nothing more.
const LEFT_OUT: char = '\0';

/// A piece of a tall bracket or integral of the Symbol font.
fn piece(place: u8) -> Option<char> {
    Some(match place {
        0xe6 => '(',
        0xe9 => '[',
        0xec => '{',
        0xf3 => '∫',
        0xf6 => ')',
        0xf9 => ']',
        0xfc => '}',
        0xe7 | 0xe8 | 0xea | 0xeb | 0xed..=0xef | 0xf4 | 0xf5 | 0xf7 | 0xf8 | 0xfa | 0xfb | 0xfd | 0xfe => LEFT_OUT,
        _ => return None,
    })
}

/// The marks and arrows of the Wingdings font that stand in texts.
/// Its usual list bullets are left to the import's character map (tables/unimap), which has • for them.
fn wingdings(place: u8) -> Option<char> {
    const PLACES: &[(u8, char)] = &[
        (0x6c, '●'), (0x6e, '■'), (0x6f, '□'), (0x72, '❒'), (0x75, '◆'), (0x77, '◆'), (0x9e, '·'), (0x9f, '•'),
        (0xa1, '○'), (0xa8, '□'), (0xdf, '←'), (0xe0, '→'), (0xe1, '↑'), (0xe2, '↓'), (0xef, '⇦'), (0xf0, '⇨'),
        (0xfb, '✗'), (0xfc, '✓'), (0xfd, '☒'), (0xfe, '☑'),
    ];
    at(PLACES, place)
}

/// The sign at a place of the Symbol font.
pub fn symbol(place: u8) -> Option<char> {
    const LOW: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_¯αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
    const HIGH: &str = "ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…|—↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊⟨®©™∑";
    match place {
        0x20..=0x7e => LOW.chars().nth(usize::from(place - 0x20)),
        0xa1..=0xe5 => HIGH.chars().nth(usize::from(place - 0xa1)),
        0xf1 => Some('⟩'),
        0xf2 => Some('∫'),
        _ => None,
    }
}

/// The sign at a place of the MT Extra font.
pub fn extra(place: u8) -> Option<char> {
    const PLACES: &[(u8, char)] = &[
        (58, '∼'), (59, '≃'), (60, '⊲'), (61, '≪'), (62, '⊳'), (63, '≫'), (66, '≐'), (67, '∐'), (68, 'ƛ'), (73, '⋂'), (75, '…'), (76, '⋯'), (77, '⋮'),
        (78, '⋰'), (79, '⋱'), (81, '∵'), (85, '⋃'), (97, '↦'), (98, '↕'), (99, '⇕'), (102, '≻'), (104, 'ℏ'), (108, 'ℓ'), (109, '∓'), (111, '∘'), (112, '≺'),
    ];
    at(PLACES, place)
}

/// An RTF file with the characters written in a font of signs as the signs they show, for the reader, which knows no
/// such font: each as a Unicode character (\\uN).
pub fn rtf(bytes: &[u8]) -> Vec<u8> {
    use crate::rtf_notes::{first_word, group_end, token, Token};
    // The fonts of signs of the font table, by number.
    let mut fonts: Vec<(i64, String)> = Vec::new();
    let table = bytes.windows(8).position(|w| w == b"\\fonttbl").and_then(|at| bytes[..at].iter().rposition(|b| *b == b'{'));
    let mut from = 0;
    if let Some(open) = table {
        from = group_end(bytes, open);
        let (mut number, mut name, mut i) = (0, Vec::new(), open + 1);
        while i < from {
            let (t, next) = token(bytes, i);
            match t {
                Token::Word("f", Some(n)) => (number, name) = (n, Vec::new()),
                // Another name of the font, or the font itself.
                Token::Open if matches!(first_word(bytes, i), Some((w, _)) if !w.starts_with('f') || w == "falt") => {
                    i = group_end(bytes, i);
                    continue;
                }
                Token::Other if bytes[i] == b';' => {
                    let name = String::from_utf8_lossy(&name).trim().to_string();
                    if text(&name, "\u{f0a7}").is_some() || text(&name, "\u{f04c}").is_some() {
                        fonts.push((number, name));
                    }
                }
                Token::Other if bytes[i] != b'\\' => name.push(bytes[i]),
                _ => {}
            }
            i = next;
        }
    }
    if fonts.is_empty() {
        return bytes.to_vec();
    }
    let mut out = bytes[..from].to_vec();
    // The font in force and how many characters stand for one \uN that a reader cannot show; both go with the group.
    let (mut font, mut fallback): (Option<&str>, i64) = (None, 1);
    let mut around = Vec::new();
    let mut i = from;
    while i < bytes.len() {
        let (t, mut next) = token(bytes, i);
        let mut place = None;
        match t {
            Token::Open => {
                // What is no text of the document, or is one in no font of its own.
                if matches!(first_word(bytes, i), Some(("stylesheet" | "colortbl" | "listtable" | "info" | "pict" | "objdata" | "fldinst" | "themedata", _))) {
                    let end = group_end(bytes, i);
                    out.extend_from_slice(&bytes[i..end]);
                    i = end;
                    continue;
                }
                around.push((font, fallback));
            }
            Token::Close => (font, fallback) = around.pop().unwrap_or((None, 1)),
            Token::Word("f", Some(n)) => font = fonts.iter().find(|f| f.0 == n).map(|f| f.1.as_str()),
            Token::Word("plain", _) => font = None,
            Token::Word("uc", Some(n)) => fallback = n,
            Token::Word("u", Some(n)) => {
                place = u32::try_from(if n < 0 { n + 0x10000 } else { n }).ok();
                if font.is_some() {
                    for _ in 0..fallback {
                        match bytes.get(next) {
                            Some(b'\\') if bytes.get(next + 1) == Some(&b'\'') => next = (next + 4).min(bytes.len()),
                            Some(b'\\' | b'{' | b'}') | None => break,
                            Some(_) => next += 1,
                        }
                    }
                }
            }
            Token::Other => match bytes[i] {
                b'\\' if bytes.get(i + 1) == Some(&b'\'') => {
                    next = (i + 4).min(bytes.len());
                    place = bytes.get(i + 2..next).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok());
                }
                b'\\' if matches!(bytes.get(i + 1), Some(b'{' | b'}' | b'\\')) => place = Some(u32::from(bytes[i + 1])),
                c @ 0x20.. if c != b'\\' => place = Some(u32::from(c)),
                _ => {}
            },
            _ => {}
        }
        let sign = font.zip(place).filter(|(_, p)| *p > 0x20).and_then(|(font, p)| {
            let own = char::from_u32(if p < 0x100 { p + 0xf000 } else { p })?;
            text(font, own.encode_utf8(&mut [0; 4]))
        });
        match sign {
            Some(sign) => {
                for unit in sign.encode_utf16() {
                    out.extend_from_slice(format!("{{\\uc1\\u{}?}}", unit as i16).as_bytes());
                }
            }
            None => out.extend_from_slice(&bytes[i..next]),
        }
        i = next;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_rtf_file_s_font_of_signs() {
        let file = br"{\rtf1{\fonttbl{\f0 Arial;}{\f1\fcharset2 Symbol{\*\falt x};}}\f0 2 {\f1\'b4 a} a {\f1\u-3888?}\par}";
        let got = String::from_utf8(super::rtf(file)).unwrap();
        assert!(got.ends_with(r"\f0 2 {\f1{\uc1\u215?} {\uc1\u945?}} a {\f1{\uc1\u8736?}}\par}"), "{got}");
    }

    #[test]
    fn places_of_a_font_of_signs_are_the_signs() {
        let at = |name: &str, s: &str| super::text(name, s);
        assert_eq!(at("ABCDEF+SymbolMT".split_once('+').unwrap().1, "2 \u{f0b4} 4").as_deref(), Some("2 × 4"));
        assert_eq!(at("Symbol", "\u{f0e9}\u{f0ea}\u{f0eb}1\u{f0f9}\u{f0fa}\u{f0fb}").as_deref(), Some("[1]"));
        assert_eq!((at("MT Extra", "\u{f04c}").as_deref(), at("Wingdings-Regular", "\u{f0fc}").as_deref()), (Some("⋯"), Some("✓")));
        assert_eq!((at("Wingdings2", "\u{f050}").as_deref(), at("Wingdings3", "\u{f072}\u{f0fc}").as_deref()), (Some("✓"), Some("△\u{f0fc}")));
        assert_eq!((at("Symbol", "×"), at("SegoeUISymbol", "\u{f0b4}")), (None, None));
    }
}
