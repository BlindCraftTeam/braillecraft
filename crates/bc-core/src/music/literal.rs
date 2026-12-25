//! Words in uncontracted UEB, as North American braille ASCII: the titles, headings and song words of a transcription
//! (spec D20 sections 16.5 and 23.1).

/// The plain letters of a character with a mark ("é" is "e"), or the character.
pub fn plain(c: char) -> impl Iterator<Item = char> {
    let (letter, _) = marked(c).unwrap_or((c, ""));
    let c = match letter {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{2013}' | '\u{2014}' | '\u{2011}' => '-',
        c => c,
    };
    let more = match c {
        'ß' => "ss",
        'æ' => "ae",
        'Æ' => "AE",
        'œ' => "oe",
        'Œ' => "OE",
        _ => "",
    };
    more.chars().chain(more.is_empty().then_some(c))
}

/// A letter with a mark, taken apart: the letter, and the mark's UEB cells, which stand before it.
fn marked(c: char) -> Option<(char, &'static str)> {
    let whole = c.to_string();
    let mut parts = unicode_normalization::UnicodeNormalization::nfd(whole.as_str());
    let letter = parts.next()?;
    let cells = match parts.next()? {
        '\u{300}' => "^*",
        '\u{301}' => "^/",
        '\u{302}' => "^%",
        '\u{303}' => "^}",
        '\u{304}' => "@-",
        '\u{306}' => "@+",
        '\u{308}' => "^3",
        '\u{30a}' => "^$",
        '\u{30c}' => "^+",
        '\u{327}' => "^&",
        _ => "",
    };
    Some((letter, cells))
}

/// Text in uncontracted UEB.
pub fn ueb(text: &str) -> String {
    let chars: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    let mut out = String::new();
    let mut number = false;
    let mut capitals = false;
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_digit() {
            if !number {
                out.push('#');
            }
            out.push(if c == '0' { 'J' } else { (b'A' + (c as u8 - b'1')) as char });
            (number, capitals) = (true, false);
            continue;
        }
        if number && matches!(c, '.' | ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            out.push(if c == '.' { '4' } else { '1' });
            continue;
        }
        if c.is_alphabetic() {
            // A letter that could be read as a digit takes a grade 1 sign after a number.
            if number && c.is_ascii_lowercase() && c <= 'j' {
                out.push(';');
            }
            number = false;
            if c.is_uppercase() {
                let word = chars[i..].iter().take_while(|c| c.is_uppercase()).count();
                if !capitals {
                    out.push_str(if word > 1 { ",," } else { "," });
                }
                capitals = word > 1;
            } else if capitals {
                out.push_str(",'");
                capitals = false;
            }
            out.push_str(marked(c).map_or("", |m| m.1));
            out.extend(plain(c).filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase()));
            continue;
        }
        (number, capitals) = (false, false);
        out.push_str(match c {
            ' ' => " ",
            '.' => "4",
            ',' => "1",
            ';' => "2",
            ':' => "3",
            '!' => "6",
            '?' => "8",
            '\'' | '\u{2019}' | '\u{2018}' => "'",
            '-' | '\u{2011}' => "-",
            '\u{2013}' | '\u{2014}' => ",-",
            '(' => "\"<",
            ')' => "\">",
            '[' => ".<",
            ']' => ".>",
            '\u{201c}' => "8",
            '\u{201d}' => "0",
            '"' if chars[..i].iter().filter(|c| **c == '"').count() % 2 == 0 => "8",
            '"' => "0",
            '/' => "_/",
            '&' => "@&",
            '#' => "_?",
            '*' => "\"9",
            '+' => ";\"6",
            '=' => "\"7",
            '%' => ".0",
            '\u{a9}' => "^C",
            '\u{266d}' => "#<",
            '\u{266e}' => "#*",
            '\u{266f}' => "#%",
            '\u{2026}' => "444",
            _ => "",
        });
    }
    out.trim().to_string()
}

#[test]
fn words_are_uncontracted_ueb() {
    assert_eq!(ueb("Für Elise, No. 25"), ",F^3UR ,ELISE1 ,NO4 #BE");
    assert_eq!(ueb("BACH's (1st) \u{201c}Air\u{201d}?"), ",,BACH'S \"<#AST\"> 8,AIR08");
}
