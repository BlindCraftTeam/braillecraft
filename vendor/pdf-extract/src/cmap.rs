// BrailleCraft: the character maps in a PDF (ToUnicode, and a composite font's Encoding), read in place of the
// adobe-cmap-parser crate, which stopped the program at a map with a fault in it. A part that cannot be read is skipped.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct CodeRange {
    pub width: u32,
    pub start: u32,
    pub end: u32,
}

/// Codes `lo` to `hi` are the font's characters `cid` and on.
#[derive(Debug, Clone)]
pub struct CidRange {
    pub lo: u32,
    pub hi: u32,
    pub cid: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ByteMapping {
    pub codespace: Vec<CodeRange>,
    pub cid: Vec<CidRange>,
}

enum Token<'a> {
    Hex(Vec<u8>),
    Word(&'a [u8]),
    Open,
    Close,
}

/// The tokens of a map; names, strings in parentheses and dictionaries are words like any other, not looked into.
fn tokens(data: &[u8]) -> Vec<Token> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let end = |from: usize, stop: &dyn Fn(u8) -> bool| data[from..].iter().position(|&b| stop(b)).map_or(data.len(), |p| from + p);
        match data[i] {
            b'%' => i = end(i, &|b| b == b'\n' || b == b'\r'),
            b'<' if data.get(i + 1) != Some(&b'<') => {
                let close = end(i, &|b| b == b'>');
                let mut digits: Vec<u8> = data[i + 1..close].iter().filter_map(|&b| (b as char).to_digit(16)).map(|d| d as u8).collect();
                // An odd number of digits counts as if a 0 followed (PDF 1.7 section 7.3.4.3).
                if digits.len() % 2 == 1 {
                    digits.push(0);
                }
                out.push(Token::Hex(digits.chunks(2).map(|d| d[0] << 4 | d[1]).collect()));
                i = close + 1;
            }
            b'[' => {
                out.push(Token::Open);
                i += 1;
            }
            b']' => {
                out.push(Token::Close);
                i += 1;
            }
            b if b.is_ascii_whitespace() || b == 0 || b == b'<' || b == b'>' => i += 1,
            _ => {
                let to = end(i + 1, &|b| b.is_ascii_whitespace() || b"<>[]%/".contains(&b));
                out.push(Token::Word(&data[i..to]));
                i = to;
            }
        }
    }
    out
}

fn code(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0, |c, &b| c << 8 | b as u32)
}

fn number(token: Option<&Token>) -> Option<u32> {
    match token {
        Some(Token::Word(w)) => std::str::from_utf8(w).ok()?.parse().ok(),
        _ => None,
    }
}

/// The runs of tokens between a "begin..." word and its "end...", with what they are ("bfchar" and so on).
fn sections<'a, 't>(tokens: &'t [Token<'a>]) -> Vec<(&'a [u8], &'t [Token<'a>])> {
    let mut out = Vec::new();
    let mut open: Option<(&[u8], usize)> = None;
    for (i, t) in tokens.iter().enumerate() {
        if let Token::Word(w) = t {
            if let Some(kind) = w.strip_prefix(b"begin") {
                open = Some((kind, i + 1));
            } else if w.starts_with(b"end") {
                if let Some((kind, from)) = open.take() {
                    out.push((kind, &tokens[from..i]));
                }
            }
        }
    }
    out
}

fn text(bytes: &[u8]) -> String {
    // A single byte is a character of its own.
    if let [b] = bytes {
        return (*b as char).to_string();
    }
    let units = bytes.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    char::decode_utf16(units).filter_map(|c| c.ok()).collect()
}

/// The text of each code of a ToUnicode map.
pub fn unicode_map(data: &[u8]) -> HashMap<u32, String> {
    let all = tokens(data);
    let mut map = HashMap::new();
    for (kind, body) in sections(&all) {
        let mut i = 0;
        match kind {
            b"bfchar" => {
                while i + 1 < body.len() {
                    if let (Token::Hex(from), Token::Hex(to)) = (&body[i], &body[i + 1]) {
                        map.insert(code(from), text(to));
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b"bfrange" => {
                while i + 2 < body.len() {
                    let (Token::Hex(lo), Token::Hex(hi)) = (&body[i], &body[i + 1]) else {
                        i += 1;
                        continue;
                    };
                    let (lo, hi) = (code(lo), code(hi).min(code(lo).saturating_add(0xffff)));
                    i += 2;
                    match &body[i] {
                        Token::Hex(to) => {
                            // The last character of the text counts up with the code.
                            for c in lo..=hi {
                                let mut to = to.clone();
                                let at = to.len().saturating_sub(4);
                                let last = code(&to[at..]).wrapping_add(c - lo).to_be_bytes();
                                let n = to.len() - at;
                                to[at..].copy_from_slice(&last[4 - n..]);
                                map.insert(c, text(&to));
                            }
                            i += 1;
                        }
                        Token::Open => {
                            i += 1;
                            let mut c = lo;
                            while let Some(Token::Hex(to)) = body.get(i) {
                                if c <= hi {
                                    map.insert(c, text(to));
                                }
                                c = c.saturating_add(1);
                                i += 1;
                            }
                            i += 1;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    map.retain(|_, text| !text.is_empty());
    map
}

/// The codes of a composite font's map: how long they are and which characters of the font they stand for.
pub fn byte_mapping(data: &[u8]) -> ByteMapping {
    let all = tokens(data);
    let mut out = ByteMapping::default();
    for (kind, body) in sections(&all) {
        let mut i = 0;
        while i + 1 < body.len() {
            let (Token::Hex(lo), next) = (&body[i], &body[i + 1]) else {
                i += 1;
                continue;
            };
            i += match (kind, next) {
                (b"codespacerange", Token::Hex(hi)) => {
                    out.codespace.push(CodeRange { width: lo.len() as u32, start: code(lo), end: code(hi) });
                    2
                }
                (b"cidrange", Token::Hex(hi)) => {
                    if let Some(cid) = number(body.get(i + 2)) {
                        out.cid.push(CidRange { lo: code(lo), hi: code(hi), cid });
                    }
                    3
                }
                (b"cidchar", _) => {
                    if let Some(cid) = number(Some(next)) {
                        out.cid.push(CidRange { lo: code(lo), hi: code(lo), cid });
                    }
                    2
                }
                _ => 1,
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_with_faults_gives_what_can_be_read() {
        let map = unicode_map(b"/CMapName /X def 1 begincodespacerange <00> <FF> endcodespacerange\n3 beginbfchar <01> <0041> <02> <00660066> <3> <D800> <04> endbfchar\n\
            2 beginbfrange <10> <12> <0061> <20> <21> [<0078> <0079>] endbfrange");
        let at = |c: u32| map.get(&c).map(String::as_str);
        assert_eq!((at(1), at(2), at(0x30)), (Some("A"), Some("ff"), None));
        assert_eq!((at(0x10), at(0x12), at(0x20), at(0x21)), (Some("a"), Some("c"), Some("x"), Some("y")));
        let codes = byte_mapping(b"begincodespacerange <0000> <FFFF> endcodespacerange begincidrange <0010> <0020> 5 endcidrange begincidchar <0003> 9 endcidchar");
        assert_eq!((codes.codespace[0].width, codes.cid[0].cid, codes.cid[1].lo, codes.cid[1].cid), (2, 5, 3, 9));
    }
}
