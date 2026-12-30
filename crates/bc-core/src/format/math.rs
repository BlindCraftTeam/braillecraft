//! The signs mathematics is shown with in print (BrailleCraft's own; the reference shows none): the codes of a fraction,
//! a power, a subscript or a root have no cells, so 3/4 would read as 34, 2 to the power 3 as 23 and the root of 9 as 9.
//! A fraction shows its line, a root its sign, a power or a subscript the raised or lowered characters where Unicode
//! has them and else ^ or _, and brackets go round a part that would read as less than it is.

use super::Piece;
use crate::doctext::Shown;

/// How far a part's end is looked for.
const FAR: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Fraction,
    Root,
    /// The index of a root, before it.
    Index,
    Raised,
    Lowered,
}

/// How an open part is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// In raised or lowered characters.
    Small,
    Brackets,
    /// As it is, after a sign.
    Bare,
    /// As it is, with no sign: a superscript of letters in ordinary text (21st).
    Plain,
}

/// The parts open at a place, innermost last, and how many [ts] are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Signs {
    open: Vec<(Kind, Way)>,
    technical: usize,
}

/// What a code does to the parts.
enum Does {
    Opens(Kind),
    /// The line of a fraction, or the end of a root's index: the next part starts.
    Turns(Kind),
    Closes(Kind),
}

fn does(code: &str) -> Option<Does> {
    // Fractions with fractions in them have a number after the name, slanted ones an "s".
    let name = code.trim_end_matches(|c: char| c.is_ascii_digit());
    let plain = name.len() == code.len();
    Some(match name {
        "fs" => Does::Opens(Kind::Fraction),
        "fl" => Does::Turns(Kind::Fraction),
        "fls" if plain => Does::Turns(Kind::Fraction),
        "fe" => Does::Closes(Kind::Fraction),
        "sqrts" if plain => Does::Opens(Kind::Root),
        "sqrte" | "ixrte" if plain => Does::Closes(Kind::Root),
        "ixrts" if plain => Does::Opens(Kind::Index),
        "ixrtd" if plain => Does::Turns(Kind::Index),
        "ps" | "os" if plain => Does::Opens(Kind::Raised),
        "pe" | "oe" if plain => Does::Closes(Kind::Raised),
        "bs" | "us" if plain => Does::Opens(Kind::Lowered),
        "be" | "ue" if plain => Does::Closes(Kind::Lowered),
        _ => return None,
    })
}

/// Whether a code may show a sign, so that its place is read as text (structure.rs).
pub fn is_sign(code: &str) -> bool {
    does(code).is_some()
}

fn raised(c: char) -> Option<char> {
    let from = "0123456789+-\u{2212}=()ni";
    let to = "\u{2070}\u{b9}\u{b2}\u{b3}\u{2074}\u{2075}\u{2076}\u{2077}\u{2078}\u{2079}\u{207a}\u{207b}\u{207b}\u{207c}\u{207d}\u{207e}\u{207f}\u{2071}";
    from.chars().position(|f| f == c).and_then(|k| to.chars().nth(k))
}

fn lowered(c: char) -> Option<char> {
    match c {
        '0'..='9' => char::from_u32(0x2080 + c as u32 - '0' as u32),
        '+' => Some('\u{208a}'),
        '-' | '\u{2212}' => Some('\u{208b}'),
        '=' => Some('\u{208c}'),
        '(' => Some('\u{208d}'),
        ')' => Some('\u{208e}'),
        _ => None,
    }
}

fn small(kind: Kind, c: char) -> Option<char> {
    if kind == Kind::Lowered { lowered(c) } else { raised(c) }
}

/// What is in a part: its own characters, a part inside it as one.
struct Part {
    chars: Vec<char>,
    closed: bool,
    fraction: bool,
    nested: bool,
}

/// The place of a fraction, a power or a root inside a part, among its characters.
const FRACTION: char = '\u{1}';
const RAISED: char = '\u{2}';
const ROOT: char = '\u{3}';

impl Part {
    /// Reads on from the code that starts the part to the one that ends it or turns it.
    fn read(ahead: &mut dyn FnMut(usize) -> Option<Piece>) -> Part {
        let mut part = Part { chars: Vec::new(), closed: false, fraction: false, nested: false };
        let mut depth = 0usize;
        for k in 0..FAR {
            match ahead(k) {
                None => break,
                Some(Piece::Char(c, _)) if depth == 0 => part.chars.push(c),
                Some(Piece::Space) if depth == 0 => part.chars.push(' '),
                Some(Piece::Code(code)) => match does(&code) {
                    Some(Does::Opens(kind)) => {
                        if depth == 0 {
                            part.nested = true;
                            part.fraction |= kind == Kind::Fraction;
                            part.chars.push(match kind {
                                Kind::Fraction => FRACTION,
                                Kind::Raised | Kind::Lowered => RAISED,
                                Kind::Root | Kind::Index => ROOT,
                            });
                        }
                        depth += 1;
                    }
                    Some(Does::Closes(_) | Does::Turns(_)) if depth == 0 => {
                        part.closed = true;
                        break;
                    }
                    Some(Does::Closes(_)) => depth -= 1,
                    _ => {}
                },
                _ => {}
            }
        }
        part
    }

    /// Whether the part needs brackets: one with a sign in it that is not its first (a sum, or words with a space);
    /// with `tight` (what stands after a line, a root or a raising sign) also one of more than one thing.
    fn needs_brackets(&self, tight: bool) -> bool {
        if !self.closed {
            return false;
        }
        let (mut things, mut depth) = (0, 0usize);
        let mut k = 0;
        while k < self.chars.len() {
            let c = self.chars[k];
            let run = |is: &dyn Fn(char) -> bool| self.chars[k..].iter().take_while(|&&c| is(c)).count().max(1);
            let len = match c {
                '(' | '[' | '{' => {
                    things += usize::from(depth == 0);
                    depth += 1;
                    1
                }
                ')' | ']' | '}' => {
                    depth = depth.saturating_sub(1);
                    1
                }
                _ if depth > 0 => 1,
                RAISED | '\'' | '\u{2032}' | '\u{2033}' => 1,
                FRACTION | ROOT => {
                    things += 1;
                    1
                }
                '0'..='9' => {
                    things += 1;
                    run(&|c| c.is_ascii_digit() || c == '.' || c == ',')
                }
                c if c.is_alphabetic() => {
                    // Three letters or more are a word, two are two things.
                    let len = run(&|c| c.is_alphabetic());
                    things += if len == 2 { 2 } else { 1 };
                    len
                }
                _ if k > 0 || tight => return true,
                _ => 1,
            };
            k += len;
        }
        tight && (things > 1 || self.fraction)
    }

    /// Whether every character has a raised or lowered one.
    fn is_small(&self, kind: Kind) -> bool {
        self.closed && !self.nested && !self.chars.is_empty() && self.chars.iter().all(|&c| small(kind, c).is_some())
    }
}

impl Signs {
    /// What is shown for a code, `before` being the character shown before it and `ahead` the pieces after it. None when
    /// the code is no sign of mathematics.
    pub(super) fn code(&mut self, code: &str, before: Option<char>, ahead: &mut dyn FnMut(usize) -> Option<Piece>) -> Option<String> {
        match code {
            "ts" => self.technical += 1,
            "te" => self.technical = self.technical.saturating_sub(1),
            _ => {}
        }
        let mut out = String::new();
        match does(code)? {
            Does::Opens(kind) => {
                let part = Part::read(ahead);
                // A number and a fraction (2 1/2) stay apart.
                if kind == Kind::Fraction && before.is_some_and(char::is_alphanumeric) {
                    out.push('\u{a0}');
                }
                self.start(kind, &part, &mut out);
            }
            Does::Turns(kind) => {
                self.end(kind, None, &mut out);
                let part = Part::read(ahead);
                if kind == Kind::Index {
                    out.push('\u{221a}');
                    self.push(Kind::Root, part.needs_brackets(true), &mut out);
                } else {
                    out.push('/');
                    self.push(Kind::Fraction, part.needs_brackets(true), &mut out);
                }
            }
            Does::Closes(kind) => {
                let next = (0..8).map_while(|k| ahead(k)).find(|p| !matches!(p, Piece::Mark(_)));
                let next = if let Some(Piece::Char(c, _)) = next { Some(c) } else { None };
                self.end(kind, next, &mut out);
            }
        }
        Some(out)
    }

    fn start(&mut self, kind: Kind, part: &Part, out: &mut String) {
        match kind {
            Kind::Fraction => self.push(kind, part.needs_brackets(false), out),
            Kind::Root => {
                out.push('\u{221a}');
                self.push(kind, part.needs_brackets(true), out);
            }
            _ if part.is_small(kind) => self.open.push((kind, Way::Small)),
            Kind::Index => self.push(kind, true, out),
            _ if self.technical > 0 || self.open.iter().any(|o| o.1 != Way::Plain) || part.nested => {
                out.push(if kind == Kind::Raised { '^' } else { '_' });
                self.push(kind, part.needs_brackets(true), out);
            }
            _ => self.open.push((kind, Way::Plain)),
        }
    }

    fn push(&mut self, kind: Kind, brackets: bool, out: &mut String) {
        if brackets {
            out.push('(');
        }
        self.open.push((kind, if brackets { Way::Brackets } else { Way::Bare }));
    }

    /// Ends the innermost part of `kind`; what follows a part with no brackets (`next`) stays apart from it.
    fn end(&mut self, kind: Kind, next: Option<char>, out: &mut String) {
        let Some(k) = self.open.iter().rposition(|o| o.0 == kind) else { return };
        for (_, way) in self.open.drain(k..).rev() {
            match way {
                Way::Brackets => out.push(')'),
                Way::Bare if next.is_some_and(char::is_alphanumeric) => out.push('\u{a0}'),
                _ => {}
            }
        }
    }

    /// A character as it is shown.
    pub(super) fn character(&self, c: char) -> char {
        match self.open.last() {
            Some(&(kind, Way::Small)) => small(kind, c).unwrap_or(c),
            _ => c,
        }
    }
}

/// `text` for a file whose code page `holds` only some characters: a sign of mathematics it does not hold is written
/// with ones it does (^2, _2, sqrt).
pub(super) fn in_code_page(text: &str, holds: impl Fn(char) -> bool) -> String {
    let plain = |c: char, small: fn(char) -> Option<char>| "0123456789+-=()ni".chars().find(|&p| small(p) == Some(c));
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut k = 0;
    while k < chars.len() {
        // A power or a subscript is written one way throughout.
        let run = |small: fn(char) -> Option<char>| chars[k..].iter().map_while(|&c| plain(c, small)).collect::<String>();
        let (sign, small) = [('^', run(raised)), ('_', run(lowered))].into_iter().max_by_key(|r| r.1.len()).unwrap_or_default();
        let len = small.len().max(1);
        let own = &chars[k..k + len];
        if !small.is_empty() && !own.iter().all(|&c| holds(c)) {
            out.push(sign);
            out.push_str(&small);
        } else if own[0] == '\u{221a}' && !holds(own[0]) {
            out.push_str("sqrt");
        } else {
            out.extend(own);
        }
        k += len;
    }
    out
}

/// `doc` with the codes that show a sign of mathematics written as it.
pub fn written(doc: &Shown) -> Shown {
    let names = doc.code_names();
    if !names.iter().any(|n| is_sign(&super::canonical_code(n))) {
        return doc.clone();
    }
    // The pieces, with the stretch of the document each is.
    let chars: Vec<char> = doc.text.chars().collect();
    let mut pieces: Vec<(Piece, usize, usize)> = Vec::new();
    let mut codes = doc.codes.iter().zip(&names).peekable();
    let mut at = 0;
    while at < chars.len() {
        while codes.next_if(|(c, _)| c.0 < at).is_some() {}
        if let Some((&(start, end), name)) = codes.next_if(|(c, _)| c.0 == at) {
            let end = end.clamp(start + 1, chars.len());
            pieces.push((Piece::Code(super::canonical_code(name)), start, end));
            at = end;
        } else {
            let piece = if chars[at].is_whitespace() { Piece::Space } else { Piece::Char(chars[at], at) };
            pieces.push((piece, at, at + 1));
            at += 1;
        }
    }
    let mut signs = Signs::default();
    let mut out = Shown::default();
    for k in 0..pieces.len() {
        let (piece, start, end) = &pieces[k];
        let shown = match piece {
            Piece::Code(code) => {
                let before = out.text.chars().next_back();
                signs.code(code, before, &mut |n| pieces.get(k + 1 + n).map(|p| p.0.clone()))
            }
            Piece::Char(c, _) => Some(signs.character(*c).to_string()),
            _ => None,
        };
        match shown {
            Some(text) => out.push(&Shown::plain(&text.replace('\u{a0}', " "))),
            None => out.push(&doc.slice(*start, *end)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{format, Layout};

    fn shown(text: &str) -> String {
        let doc = Shown::marked(text);
        let line = format(&doc, &Layout::print(80, 3), None)[0].lines[0].text.trim_end().to_string();
        // The two ways of writing it agree.
        let copy = crate::edit_rules::plain_copy(&doc);
        assert_eq!(copy.replace('\u{a0}', " "), line, "{text}");
        line
    }

    #[test]
    fn parts_of_a_formula_read_as_what_they_are() {
        for (text, want) in [
            ("A=\u{3c0}r[ps]2[pe]", "A=\u{3c0}r\u{b2}"),
            ("x=[fs]-b\u{b1}[sqrts]b[ps]2[pe]-4ac[sqrte][fl]2a[fe]", "x=(-b\u{b1}\u{221a}(b\u{b2}-4ac))/(2a)"),
            ("2[ps]3[pe]\u{d7}5", "2\u{b3}\u{d7}5"),
            ("[sqrts]49[sqrte]-3", "\u{221a}49-3"),
            ("[sqrts]2[sqrte]x", "\u{221a}2 x"),
            ("[ixrts]3[ixrtd]8[ixrte]=2", "\u{b3}\u{221a}8=2"),
            ("[ixrts]a+b[ixrtd]c+d[ixrte]", "(a+b)\u{221a}(c+d)"),
            ("H[bs]2[be]O", "H\u{2082}O"),
            ("2[fs]1[fl]2[fe] cups", "2 1/2 cups"),
            ("[fs]1[fl]2[fe]x", "1/2 x"),
            ("[fs1][fs]a[fl]b[fe][fl1][fs]c[fl]d[fe][fe1]", "a/b/(c/d)"),
            ("[fs](a+b)[fl](c+d)[fe]", "(a+b)/(c+d)"),
            ("[fs]miles[fls]hour[fe]", "miles/hour"),
            // Raised letters in ordinary text are as they were; in mathematics they are a power.
            ("21[ps]st[pe] m[ps]2[pe]", "21st m\u{b2}"),
            ("[ts]2[ps]x[pe]+e[ps]x+1[pe]y[bs]k[be][te]", "2^x+e^(x+1)y_k"),
            ("x[ps]n+1[pe]", "x\u{207f}\u{207a}\u{b9}"),
            // What has no end, or no start, changes nothing else.
            ("a[ps]2 b", "a2 b"),
            ("a[pe]b[fe]c", "abc"),
        ] {
            assert_eq!(shown(text), want, "{text}");
        }
        let file = |page: &str| crate::format::formatted_text_file(&format(&Shown::marked("[sqrts]x[ps]2[pe]+y[ps]10[pe][sqrte]"), &Layout::print(80, 1), None), page);
        assert!(file("ISO-8859-1").starts_with(b"sqrt(x\xb2+y^10)"));
        assert!(file("UTF-8").starts_with("\u{221a}(x\u{b2}+y\u{b9}\u{2070})".as_bytes()));
        let braille = format(&Shown::marked("a[ps]2[pe][fs]1[fl]2[fe]"), &Layout::braille(40, 3), None);
        assert_eq!(braille[0].lines[0].text.trim_end(), "a212");
    }
}
