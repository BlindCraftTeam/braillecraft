//! The formulas of an RTF file (\mmath). wordcraft-formats leaves them out, so each is taken out of the file here and
//! goes the way a Word document's formula goes: RTF names the parts as that format does (\mf is m:f).

use crate::docx::{Element, Node};
use crate::latex::Text;
use crate::rtf_notes::{first_word, group_end, token, Token};

/// The file with a placeholder in place of each formula, the formula in `text`.
pub fn take(bytes: &[u8], text: &mut Text) -> Vec<u8> {
    *text = Text::marked(&String::from_utf8_lossy(bytes));
    if !bytes.windows(7).any(|w| w == b"\\moMath" || w == b"\\objdat") {
        return bytes.to_vec();
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let (t, next) = token(bytes, i);
        let word = if matches!(t, Token::Open) { first_word(bytes, i).map(|(w, _)| w) } else { None };
        if let Some(word @ ("mmath" | "mmathPara" | "moMath")) = word {
            // The placeholders alone: the group is one that a reader of the text passes over.
            let end = group_end(bytes, i);
            formulas(&bytes[..end], i, word == "mmathPara", text, &mut out);
            i = end;
            continue;
        }
        if word == Some("object") {
            // An equation object, with its picture; another object stays as it is.
            let end = group_end(bytes, i);
            if let Some(source) = object(&bytes[i..end]) {
                out.extend_from_slice(format!("{{{}}}", text.put(&source, false)).as_bytes());
                i = end;
                continue;
            }
        }
        out.extend_from_slice(&bytes[i..next]);
        i = next;
    }
    out
}

/// The LaTeX source of the equation an object's data (\objdata, in hexadecimal) holds as an OLE file.
fn object(group: &[u8]) -> Option<String> {
    let at = group.windows(8).position(|w| w == b"\\objdata")? + 8;
    let digits: Vec<u8> = group[at..].iter().take_while(|b| **b != b'}').filter_map(|b| char::from(*b).to_digit(16)).map(|d| d as u8).collect();
    let data: Vec<u8> = digits.chunks_exact(2).map(|p| p[0] << 4 | p[1]).collect();
    let file = data.windows(8).position(|w| w == [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1])?;
    crate::doc_import::embedded_equation(&data[file..])
}

/// Puts the placeholders of the formulas from `i` on in `out`.
fn formulas(bytes: &[u8], mut i: usize, display: bool, text: &mut Text, out: &mut Vec<u8>) {
    while i < bytes.len() {
        let (t, next) = token(bytes, i);
        if let (Token::Open, Some(("moMath", contents))) = (t, first_word(bytes, i)) {
            let end = group_end(bytes, i);
            let mut math = Element { name: "m:oMath".into(), ..Element::default() };
            group(&bytes[..end], contents, &mut math, 0);
            let place = crate::mathml::latex(&crate::mathml::from_word(&math)).map(|source| text.put(&source, display));
            out.extend_from_slice(format!("{{{}}}", place.unwrap_or_default()).as_bytes());
            i = end;
        } else {
            i = next;
        }
    }
}

/// Reads what a group holds from `i` to its end into `into`; the place after it.
fn group(bytes: &[u8], mut i: usize, into: &mut Element, depth: usize) -> usize {
    // A run's text, in a part of its own.
    let mut said = String::new();
    // The characters still to pass over after a \u, which stand for it in old programs.
    let (mut skip, mut each) = (0i64, 1i64);
    while i < bytes.len() {
        let (t, next) = token(bytes, i);
        match t {
            Token::Close => {
                i = next;
                break;
            }
            Token::Open => {
                let end = group_end(bytes, i);
                if let (Some((word, contents)), true) = (first_word(bytes, i), depth < 200) {
                    if let Some(name) = word.strip_prefix('m').filter(|n| !n.is_empty()) {
                        let mut part = Element { name: format!("m:{name}"), ..Element::default() };
                        group(&bytes[..end], contents, &mut part, depth + 1);
                        // A setting is the text of its group.
                        if into.name.ends_with("Pr") {
                            let value = part.text().trim_start_matches(' ').to_string();
                            part = Element { name: part.name, attrs: vec![("m:val".into(), value)], children: Vec::new() };
                        }
                        into.children.push(Node::Element(part));
                    }
                }
                i = end;
                continue;
            }
            Token::Word("u", Some(n)) => {
                // A negative number is the character above 32767.
                // (A \u0 is LibreOffice's way to say that a formula has no closing bracket.)
                let unit = u16::try_from(n.rem_euclid(65536)).unwrap_or(0xfffd);
                match char::from_u32(u32::from(unit)) {
                    Some(c) => said.extend((c != '\0').then_some(c)),
                    // The halves of a character beyond them.
                    None if (0xd800..0xdc00).contains(&unit) => said.push(char::from_u32(0xf0000 + u32::from(unit - 0xd800)).unwrap_or('\u{fffd}')),
                    None => {
                        let high = said.pop().map_or(0, |c| (c as u32).wrapping_sub(0xf0000) & 0x3ff);
                        said.extend(char::from_u32(0x10000 + (high << 10) + u32::from(unit - 0xdc00)));
                    }
                }
                skip = each;
            }
            Token::Word("uc", n) => each = n.unwrap_or(1),
            Token::Word("line", _) => said.push('\u{b}'),
            Token::Word("mnor", _) => setting(into, "m:nor", "on"),
            Token::Word("mscr", Some(n)) => setting(into, "m:scr", ["roman", "script", "fraktur", "double-struck", "sans-serif", "monospace"].get(n as usize).unwrap_or(&"roman")),
            Token::Word("msty", Some(n)) => setting(into, "m:sty", ["p", "b", "i", "bi"].get(n as usize).unwrap_or(&"i")),
            Token::Word(..) | Token::Star => {}
            Token::Other => {
                let c = match &bytes[i..next] {
                    [b'\\', b'\''] => {
                        let code = bytes.get(next..next + 2).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                        i = (next + 2).min(bytes.len());
                        if skip > 0 {
                            skip -= 1;
                        } else {
                            said.extend(code.map(|c| crate::internal::windows_1252(&[c])));
                        }
                        continue;
                    }
                    [b'\\', b'~'] => " ".to_string(),
                    [b'\\', b'_'] => "-".to_string(),
                    [b'\\', c @ (b'\\' | b'{' | b'}')] => (*c as char).to_string(),
                    [b'\r' | b'\n'] | [b'\\', _] => String::new(),
                    other => crate::internal::windows_1252(other),
                };
                if skip > 0 && !c.is_empty() {
                    skip -= 1;
                } else {
                    said.push_str(&c);
                }
            }
        }
        i = next;
    }
    if into.name == "m:r" {
        // A line break in the run stands between its texts.
        for (k, piece) in said.split('\u{b}').enumerate() {
            if k > 0 {
                into.children.push(Node::Element(Element { name: "w:br".into(), ..Element::default() }));
            }
            let words = Element { name: "m:t".into(), attrs: Vec::new(), children: vec![Node::Text(piece.to_string())] };
            into.children.push(Node::Element(words));
        }
    } else if !said.trim().is_empty() {
        into.children.push(Node::Text(said));
    }
    i
}

/// A setting of the run being read.
fn setting(run: &mut Element, name: &str, value: &str) {
    let one = Element { name: name.into(), attrs: vec![("m:val".into(), value.into())], children: Vec::new() };
    match run.children.first_mut() {
        Some(Node::Element(p)) if p.name == "m:rPr" => p.children.push(Node::Element(one)),
        _ => run.children.insert(0, Node::Element(Element { name: "m:rPr".into(), attrs: Vec::new(), children: vec![Node::Element(one)] })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_read_as_a_word_documents() {
        let read = |math: &str| {
            let mut text = Text::default();
            let out = String::from_utf8(take(format!("{{\\rtf1\\ansi x {math} y}}").as_bytes(), &mut text)).unwrap();
            assert!(out.starts_with(&format!("{{\\rtf1\\ansi x {{{}}}", text.placeholder(0))) && out.ends_with(" y}"), "{out}");
            (text.formulas[0].rows.join("|"), text.formulas[0].display)
        };
        let run = |t: &str| format!("{{\\mr\\mscr0\\msty2\\i\\f34 {t}}}");
        let half = format!("{{\\mmath {{\\*\\moMath {{\\mf {{\\mfPr {{\\mctrlPr\\i\\f34 }}}}{{\\mnum {}}}{{\\mden {}}}}}}}}}", run("a"), run("2"));
        assert_eq!(read(&half), ("\\(\\frac{a}{2}\\)".to_string(), false));
        let sum = format!(
            "{{\\mmathPara {{\\*\\moMathPara {{\\moMathParaPr {{\\mjc 1}}}}{{\\*\\moMath {{\\mnary {{\\mnaryPr {{\\mchr \\u8721\\'3f}}{{\\mlimLoc undOvr}}{{\\msubHide off}}{{\\msupHide on}}}}{{\\msub {}}}{{\\msup }}{{\\me {}}}}}}}}}}}",
            run("i"),
            run("\\u-10187?\\u-9138?")
        );
        // The letter summed is one beyond the first 65536, given in two halves.
        assert_eq!(read(&sum), ("\\(\\sum_{i}a\\)".to_string(), true));
    }

    #[test]
    fn equation_objects_are_read() {
        let data: String = crate::doc_import::equation_file().iter().map(|b| format!("{b:02x}")).collect();
        let file = format!("{{\\rtf1 a {{\\object\\objemb{{\\*\\objclass Equation.3}}{{\\*\\objdata 0105000002000000\r\n{data}}}{{\\result{{\\pict 00}}}}}} b {{\\object{{\\*\\objdata 00}}{{\\result c}}}}}}");
        let mut text = Text::default();
        let got = String::from_utf8(take(file.as_bytes(), &mut text)).unwrap();
        assert_eq!(got, format!("{{\\rtf1 a {{{}}} b {{\\object{{\\*\\objdata 00}}{{\\result c}}}}}}", text.placeholder(0)));
        assert_eq!(text.formulas.len(), 1);
    }
}
