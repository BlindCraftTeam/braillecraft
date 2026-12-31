//! LaTeX and Scientific Notebook import (spec B28): the grammar-driven reader and translator of the TeX text that
//! the preprocessor script (tex-pre.rules) leaves, written as internal text with codes 0x1C name 0x1F.
//!
//! The grammar (tables/import/notebook-grammar.gmr) names each token's object (its uID "a.b.c") and, for a structure,
//! a template that says how its parameters are read. The input is read a paragraph at a time; each paragraph is
//! parsed into a tree of nodes (a node's parts are what its template read, its contents what a bracketed parameter
//! or bucket held) and the tree is walked and written as codes before the next paragraph is read (sections 5 to 7
//! of the spec). The walk writes a node's contents, then the node's own codes, then its parts, so a parameter's end
//! code follows what the parameter held.
//!
//! Quirks of the original translator are kept and marked where they are written (the 31-byte word cut, the
//! `[uID<5.35.10]` codes, the form feed in the end code of \mathscr, "{" written for a closing brace in verbatim
//! text, and others). Where the spec could not settle a behaviour the code says INFERENCE.

use std::collections::HashMap;
use std::rc::Rc;

/// The grammar file, shipped as BrailleCraft data.
const GRAMMAR: &str = include_str!("../../../tables/import/notebook-grammar.gmr");

/// The names of the commands the grammar has, without the backslash.
pub(crate) fn commands() -> impl Iterator<Item = &'static str> {
    GRAMMAR.lines().filter_map(|l| l.strip_prefix('\\')?.split('<').next()).filter(|n| !n.is_empty())
}

// ------------------------------------------------------------------------------------------------ the symbol tables

// The tables of internal codes the translator writes for the symbol classes (read from the original program's data
// by address; Appendix A of the spec lists them by token). 0 = nothing written.
const GREEK: [u32; 60] = [0x0, 0xe261, 0xe262, 0xe263, 0xe264, 0xe265, 0xe265, 0xe266, 0xe267, 0xe268, 0xe268, 0xe269, 0xe26a, 0xe26b, 0xe26c, 0xe26d, 0xe26e, 0xe270, 0xe270, 0xe271, 0xe273, 0xe273, 0xe274, 0xe275, 0xe276, 0xe276, 0xe277, 0xe278, 0xe279, 0xe263, 0xe26a, 0xe271, 0xe243, 0xe244, 0xe248, 0xe24b, 0xe24e, 0xe250, 0xe253, 0xe255, 0xe256, 0xe258, 0xe259, 0x0, 0xe26f, 0x0, 0x0, 0xe241, 0xe242, 0xe245, 0xe246, 0xe247, 0xe249, 0xe24a, 0xe24c, 0xe24d, 0xe24f, 0xe251, 0xe254, 0xe257];
const ARROWS: [u32; 66] = [0x0, 0xef40, 0xef80, 0xef42, 0xef82, 0xef44, 0xef84, 0xef56, 0xef59, 0xef6c, 0xef6d, 0xef7b, 0xef41, 0xef81, 0xef43, 0xefd3, 0xef45, 0xd9a5, 0xd9a8, 0xd9a6, 0xd9a9, 0xd9a7, 0xd9aa, 0xef56, 0xef59, 0xef70, 0xef71, 0xef8d, 0xef85, 0xef47, 0xef48, 0xef49, 0xef46, 0xef6b, 0xef6a, 0xef7c, 0xef7b, 0xef50, 0xef4e, 0xef77, 0xef79, 0xef78, 0xef7a, 0xef6e, 0xef72, 0xef6f, 0xef73, 0xef53, 0xef52, 0xef76, 0xef74, 0xef60, 0xef61, 0xef8d, 0xef5d, 0xef5b, 0xef5c, 0xf168, 0xef8a, 0xef8b, 0xef66, 0xef67, 0xef92, 0xef90, 0xef94, 0xef95];
const BINOP6: [u32; 6] = [0xf7, 0xf6, 0x2a, 0x2b, 0x2d, 0x2f];
const BINOP: [u32; 60] = [0x0, 0xf531, 0xf043, 0x0, 0xf14b, 0x0, 0xf176, 0xf058, 0xf057, 0xf55a, 0xf048, 0xf049, 0xf174, 0xf143, 0xf146, 0xf175, 0xf14a, 0xdc68, 0xf148, 0xf145, 0xf146, 0xf147, 0xf149, 0xf162, 0xf163, 0xf14e, 0xf14f, 0xf150, 0xf151, 0xdf75, 0xdf6b, 0xf05a, 0xf059, 0xf046, 0xf040, 0xf03f, 0xf13e, 0xf183, 0xf182, 0xdf63, 0xdf6d, 0xf164, 0xf165, 0xf16b, 0xf16c, 0xf17e, 0xf17f, 0xf17b, 0xf17c, 0xdf7b, 0xf16a, 0xf046, 0xf070, 0xf179, 0xf17a, 0xec50, 0xec51, 0xf177, 0xf236, 0xf040];
const REL3: [u32; 18] = [0xf56e, 0xff2a, 0xf078, 0xf56c, 0xff2a, 0xf078, 0xf132, 0xff2a, 0xf57d, 0xf133, 0xff2a, 0xf57d, 0xf0ab, 0xff2a, 0xf078, 0xf0aa, 0xff2a, 0xf078];
const REL5: [u32; 10] = [0xf56c, 0xff2a, 0xf57d, 0xff2a, 0xf56e, 0xf56e, 0xff2a, 0xf57d, 0xff2a, 0xf56c];
const REL: [u32; 112] = [0x0, 0xf094, 0xf0aa, 0xf0ac, 0xf09a, 0xf132, 0xf136, 0xf13f, 0xf141, 0xf038, 0xf152, 0xf253, 0xf252, 0xf090, 0xf091, 0xf06c, 0xf073, 0xf07d, 0xf078, 0xf095, 0xf0ab, 0xf0ad, 0xf09b, 0xf133, 0xf137, 0xf140, 0xf142, 0xf03b, 0xf039, 0xf153, 0xf053, 0xf055, 0xf155, 0xf075, 0xf178, 0xf04d, 0xf157, 0xf080, 0xf173, 0xf159, 0xf15a, 0xf158, 0xf087, 0xf0af, 0xf0a3, 0x0, 0xf064, 0xf065, 0xf081, 0xf08c, 0xf0ae, 0xf0a2, 0x0, 0xf18c, 0xf18d, 0xf18e, 0xf18f, 0xf0ac, 0xf096, 0xf094, 0xf0a6, 0xf083, 0xf082, 0xf0ad, 0xf097, 0xf17d, 0xf0a7, 0xf163, 0xf162, 0xf165, 0xf164, 0xf09c, 0xdf68, 0xdf72, 0xf086, 0xf18a, 0xf18b, 0x0, 0x0, 0xf04d, 0xf253, 0xf252, 0xf180, 0xf181, 0x0, 0x0, 0xf07f, 0xf07e, 0xf188, 0xf189, 0xf184, 0xf06d, 0xf17d, 0xf072, 0xf186, 0xf187, 0xf053, 0xf055, 0xf06c, 0xf078, 0xf07a, 0x0, 0x0, 0xf52a, 0xf52a, 0xf03d, 0xf56a, 0xf56c, 0xf56d, 0xf56e, 0xf52a, 0xdd94];
const DELIM: [u32; 11] = [0x0, 0xf23a, 0xf23b, 0xf238, 0xf239, 0xf259, 0xf25a, 0xf24c, 0xf24e, 0xf24d, 0xf24f];
const NEG: [u32; 15] = [0x0, 0xf576, 0xf52a, 0xf596, 0xf52a, 0x0, 0xf054, 0xf035, 0xf52a, 0xf52a, 0x0, 0xf57f, 0xf56f, 0xf551, 0xee5b];
const MISC: [u32; 117] = [0x0, 0xec56, 0xf19f, 0xf19e, 0xf1a1, 0xf05b, 0xee65, 0xee3f, 0xb261, 0xb467, 0xee43, 0xee48, 0xee4c, 0xee41, 0xf032, 0xf04e, 0xdf5b, 0xf030, 0xf033, 0xaa, 0xd69d, 0xd69e, 0xee57, 0xec62, 0xf035, 0xf037, 0xf04a, 0xf154, 0xf155, 0xec46, 0xf050, 0xdf63, 0xdf77, 0xd69f, 0xd693, 0xd692, 0xd691, 0xd690, 0xdf51, 0xdf50, 0xdf7a, 0xec65, 0xdf64, 0xdf6f, 0xf051, 0xf052, 0xd85a, 0xf031, 0xf035, 0xee66, 0xee67, 0xee68, 0xee3f, 0xf045, 0xf046, 0xee62, 0xf52a, 0xf52a, 0xf034, 0xf52e, 0xf529, 0xf527, 0xf536, 0xf523, 0x9b, 0x9d, 0xd843, 0xd850, 0xf05e, 0xf04f, 0xdb47, 0xdb48, 0xf52a, 0xdf6e, 0xdf63, 0xf176, 0xee32, 0xf52a, 0xf52a, 0xf52a, 0x21, 0x22, 0x23, 0x25, 0x26, 0x28, 0x29, 0x2c, 0x2e, 0x0, 0x3a, 0x3b, 0x3f, 0x40, 0x5b, 0x5c, 0x5d, 0x5e, 0xec43, 0x60, 0x7b, 0x7c, 0x7d, 0x7e, 0x27, 0x0, 0x26, 0x2d, 0x24, 0x23, 0xec43, 0x5b, 0x5d, 0xf570, 0xaa, 0x0, 0xed5c];
// The last entries of MORE lie past the table's data in the original (Appendix A); they are what the original would
// write for those indexes and are kept as read.
const MORE: [u32; 112] = [0x0, 0xf090, 0xf039, 0xf098, 0xf099, 0xf0a0, 0xf0a1, 0xf09e, 0xf09f, 0xf130, 0xf131, 0xf098, 0xf099, 0xf0a0, 0xf0a1, 0xf098, 0xf099, 0xf190, 0xf191, 0xf198, 0xf199, 0xf196, 0xf197, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0xf071, 0xf077, 0xf13a, 0xf13b, 0xf138, 0xf139, 0xf13a, 0xf13b, 0x0, 0x0, 0xf13a, 0xf13b, 0xf138, 0xf139, 0xf194, 0xf195, 0xf056, 0xf054, 0xf054, 0xf056, 0xf15c, 0xf15e, 0xf15d, 0xf15f, 0xf19d, 0xf19c, 0xf19a, 0xf19b, 0xef4a, 0xef4b, 0xef7d, 0xef7f, 0xef7e, 0xef5e, 0x252b447b, 0x342e3430, 0x7d58, 0xf0aa, 0xff2a, 0xf090, 0xf0ab, 0xff2a, 0xf090, 0xf0aa, 0xff2a, 0xf079, 0xf0ab, 0xff2a, 0xf079, 0xf56c, 0xff2a, 0xf079, 0xf56e, 0xff2a, 0xf079, 0xf132, 0xff2a, 0xf079, 0xf133, 0xff2a, 0xf079, 0x656c6469, 0x7374697e, 0x0, 0x4f7e6565, 0x6f57656e, 0x72426472, 0x65676469, 0x0, 0x6c, 0x6c, 0x656c6469, 0x6574697e, 0x0, 0x7374, 0x6574, 0x656c6469, 0x7374697e, 0x0, 0x6c, 0x6c];
const MORE3: [u32; 24] = [0xf0aa, 0xff2a, 0xf090, 0xf0ab, 0xff2a, 0xf090, 0xf0aa, 0xff2a, 0xf079, 0xf0ab, 0xff2a, 0xf079, 0xf56c, 0xff2a, 0xf079, 0xf56e, 0xff2a, 0xf079, 0xf132, 0xff2a, 0xf079, 0xf133, 0xff2a, 0xf079];
const BIGOP: [u32; 19] = [0x0, 0xf05b, 0x0, 0x0, 0x0, 0x0, 0xf05e, 0xf041, 0xf03f, 0xf059, 0xf057, 0xf145, 0xf149, 0xdc36, 0xf040, 0xf05a, 0xf058, 0xf147, 0xf13e];
const IDOTS: [u32; 3] = [0xf05b, 0xf19f, 0xf05b];
const FENCE: [u32; 7] = [0x0, 0x5b, 0x5d, 0x28, 0x29, 0x7b, 0x7d];
const FENCE2: [u32; 14] = [0xf259, 0xf25a, 0xf23a, 0xf23b, 0xf238, 0xf239, 0xef41, 0xef43, 0xef45, 0xef81, 0xefd3, 0xef85, 0xec46, 0x2e];
const FENCE3: [u32; 4] = [0x0, 0x7c, 0x2f, 0x2e];
/// The function names (class 8.1), written after [idle~lfs]; the last four carry their own codes.
const FUNCS: [&[u8]; 39] = [b"", b"arccos", b"arcsin", b"arctan", b"arg", b"cos", b"cosh", b"cot", b"coth", b"csc", b"deg", b"det", b"dim", b"exp", b"gcd", b"hom", b"inf", b"inj lim", b"ker", b"lg", b"lim", b"lim inf", b"limsup", b"ln", b"log", b"max", b"min", b"Pr", b"proj lim", b"sec", b"sin", b"sinh", b"sup", b"tan", b"tanh", b"\x1ce\x1flim\x1cus\x1f\xefB\x1cue\x1f", b"\x1cbulim\x1f", b"\x1cbolim\x1f", b"\x1ce\x1flim\x1cus\x1f\xef@\x1cue\x1f"];

// --------------------------------------------------------------------------------------------------- uIDs and nodes

/// The three numbers of a uID ("a.b.c", read as the original reads them: each a number up to the next "." or a stop).
fn uid3(s: &[u8]) -> (u16, u16, u16) {
    fn num(s: &[u8]) -> u16 {
        let s: Vec<u8> = s.iter().copied().skip_while(|b| *b == b' ').collect();
        let (neg, d) = if s.first() == Some(&b'-') { (true, &s[1..]) } else { (false, &s[..]) };
        let v = d.iter().take_while(|b| b.is_ascii_digit()).fold(0i64, |n, &b| (n * 10 + i64::from(b - b'0')) & 0xffff_ffff);
        (if neg { -v } else { v }) as u16
    }
    let a = num(s);
    let stop = |b: &u8| matches!(*b, b'.' | b'>' | b',');
    let Some(i) = s.iter().position(stop) else { return (a, 0, 0) };
    if s[i] != b'.' {
        return (a, 0, 0);
    }
    let rest = &s[i + 1..];
    let b = if rest.first().is_some_and(u8::is_ascii_digit) { num(rest) } else { 0 };
    let Some(j) = rest.iter().position(stop) else { return (a, b, 0) };
    let c = if rest[j] == b'.' && rest.get(j + 1).is_some_and(u8::is_ascii_digit) { num(&rest[j + 1..]) } else { 0 };
    (a, b, c)
}

#[derive(Debug, Clone, Default)]
struct Node {
    uid: Vec<u8>,
    start: usize,
    end: usize,
    /// The token's text as the translator writes a word: at most 31 bytes (the original's buffer; longer words are
    /// cut, O).
    text: Vec<u8>,
    /// A leaf's or a VAR's value (the whole word, a uID, or a span of the source).
    value: Option<Vec<u8>>,
    template: Option<Rc<str>>,
    next: Option<usize>,
    prev: Option<usize>,
    /// Set on the first node of a parts or contents list only, as the original does.
    parent: Option<usize>,
    parts: Option<usize>,
    contents: Option<usize>,
}

// ---------------------------------------------------------------------------------------------------- the grammar

struct Table {
    contexts: Vec<String>,
    entries: HashMap<Vec<u8>, (Vec<u8>, Option<Rc<str>>)>,
}

struct Grammar {
    tables: Vec<Table>,
    productions: Rc<HashMap<Vec<u8>, Rc<str>>>,
    default_context: String,
    /// Context names with the two numbers their START line records (TEXT 1.0, MATH 2.0).
    numbers: Vec<(String, u16, u16)>,
}

impl Grammar {
    /// The grammar file read as the loader reads it (spec section 5).
    fn load(text: &str) -> Grammar {
        let mut g = Grammar { tables: Vec::new(), productions: Rc::new(HashMap::new()), default_context: String::new(), numbers: Vec::new() };
        let mut productions = HashMap::new();
        let mut active: Vec<String> = Vec::new();
        let mut current = 0usize;
        // A context's name and its two numbers, when the line gives them.
        let name_of = |s: &str| -> (String, Option<(u16, u16)>) {
            let name: String = s.chars().take_while(|&c| c != '>' && c != ',').collect();
            let rest = &s[name.len()..];
            if rest.starts_with(',') {
                let after: Vec<&str> = rest.splitn(3, '.').collect();
                let n = |t: Option<&&str>| t.map_or(0, |t| uid3(t.as_bytes()).0);
                (name, Some((n(after.get(1)), n(after.get(2)))))
            } else {
                (name, None)
            }
        };
        // A START_CONTEXT line without numbers has those of the line before it (the reference's loader keeps them).
        let mut numbers = (0, 0);
        for raw in text.lines() {
            let line = raw.trim_end_matches(|c: char| (c as u32) < 0x21);
            if line.is_empty() || (line.starts_with(';') && !line.starts_with(";<u")) {
                continue;
            }
            if line.contains("<TOKENIZER_TEX>") {
                continue;
            }
            if let Some(i) = line.find("<DEFAULT_CONTEXT_") {
                g.default_context = name_of(&line[i + 17..]).0;
                continue;
            }
            if let Some(i) = line.find("<START_CONTEXT_") {
                let (name, given) = name_of(&line[i + 15..]);
                numbers = given.unwrap_or(numbers);
                let (b, c) = numbers;
                if !active.contains(&name) {
                    active.push(name.clone());
                    g.numbers.push((name, b, c));
                }
                current = g.table_for(&active);
                continue;
            }
            if let Some(i) = line.find("<END_CONTEXT_") {
                let (name, _) = name_of(&line[i + 13..]);
                active.retain(|n| *n != name);
                current = g.table_for(&active);
                continue;
            }
            let bytes = line.as_bytes();
            let template = |rest: &[u8]| (rest.first().is_some_and(|&b| b > 0x1f)).then(|| Rc::from(String::from_utf8_lossy(rest).as_ref()));
            if bytes[0] == b'_' && !line.contains("<uID") {
                let Some(end) = bytes[1..].iter().position(|&b| b == b'_') else { continue };
                let key = bytes[..end + 2].to_vec();
                productions.entry(key).or_insert_with(|| template(&bytes[end + 2..]).unwrap_or_else(|| Rc::from("")));
                continue;
            }
            let Some(at) = line.find("<uID") else { continue };
            let close = line[at..].find('>').map_or(line.len(), |j| at + j);
            let uid = bytes[at + 4..close].to_vec();
            let rest = bytes.get(close + 1..).unwrap_or(&[]);
            if g.tables.is_empty() {
                g.tables.push(Table { contexts: Vec::new(), entries: HashMap::new() });
            }
            // The first entry of a token in a table wins (it is the first found by the probe).
            g.tables[current].entries.entry(bytes[..at].to_vec()).or_insert((uid, template(rest)));
        }
        g.productions = Rc::new(productions);
        g
    }

    /// The table whose context set is `set` (made when there is none); the first table for an empty set.
    fn table_for(&mut self, set: &[String]) -> usize {
        if set.is_empty() {
            if self.tables.is_empty() {
                self.tables.push(Table { contexts: Vec::new(), entries: HashMap::new() });
            }
            return 0;
        }
        if let Some(i) = self.tables.iter().position(|t| t.contexts.len() == set.len() && set.iter().all(|s| t.contexts.contains(s))) {
            return i;
        }
        self.tables.push(Table { contexts: set.to_vec(), entries: HashMap::new() });
        self.tables.len() - 1
    }
}

// ----------------------------------------------------------------------------------------------- the template lexer

/// One template element as the lexer gives it (spec section 5, template language; field slots as the original's).
#[derive(Debug, Clone, Default)]
struct Elem {
    code: u16,
    f1: String,
    f2: String,
    /// "!lit!" with its marks.
    lit: String,
    s4: String,
    s5: String,
    s6: String,
    s7: String,
    s8: String,
    s9: String,
    s10: String,
    s11: String,
    s12: u8,
}

struct Lexer {
    text: Rc<str>,
    pos: usize,
    nested: Option<Box<Lexer>>,
    /// The fields keep their values from element to element, as the original's do.
    cur: Elem,
}

/// The length of a production name `_NAME_` or of a parenthesised group at the start of `s` (0 when there is none).
fn group_len(s: &str) -> usize {
    let b = s.as_bytes();
    if b.first() == Some(&b'_') {
        return b[1..].iter().position(|&c| c == b'_').map_or(0, |i| i + 2);
    }
    let mut depth = 0;
    for (i, &c) in b.iter().enumerate() {
        if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
    }
    0
}

impl Lexer {
    fn new(text: Rc<str>) -> Lexer {
        Lexer { text, pos: 0, nested: None, cur: Elem::default() }
    }

    /// The next element (code 0 at the end of the template).
    fn next(&mut self, productions: &HashMap<Vec<u8>, Rc<str>>) -> Elem {
        if let Some(n) = self.nested.as_mut() {
            let e = n.next(productions);
            if e.code != 0 {
                return e;
            }
            self.nested = None;
        }
        let text = self.text.clone();
        if self.pos >= text.len() {
            return Elem::default();
        }
        let s = &text[self.pos..];
        if s.as_bytes()[0] == b'_' {
            self.cur.f1.clear();
            self.cur.f2.clear();
            let len = group_len(s);
            let key = s.as_bytes()[..len].to_vec();
            self.pos += len.max(1);
            if let Some(t) = productions.get(&key).filter(|_| len > 0) {
                let mut n = Box::new(Lexer::new(t.clone()));
                let first = n.next(productions);
                if first.code != 0 {
                    self.nested = Some(n);
                    return first;
                }
            }
            return self.next(productions);
        }
        let e = &mut self.cur;
        // Fields are found by the next "," and the closing ")" from where the element starts, as the original does.
        let find = |from: usize, c: char| s.get(from..).and_then(|t| t.find(c)).map(|i| from + i);
        let mut code = 9999u16;
        let mut stop: Option<usize> = None;
        match s.as_bytes()[0] {
            b'!' => {
                e.f1.clear();
                e.f2.clear();
                if let Some(j) = find(1, '!') {
                    e.lit = s[..=j].to_string();
                    code = 2;
                    stop = Some(j);
                }
            }
            b'B' => 'b: {
                let Some(open) = find(0, '(') else { break 'b };
                let Some(c1) = find(open, ',') else { break 'b };
                e.f1 = s[open + 1..c1].to_string();
                let Some(c2) = find(c1 + 1, ',') else { break 'b };
                e.f2 = s[c1 + 1..c2].to_string();
                let Some(c3) = find(c2 + 1, ',') else { break 'b };
                e.s5 = s[c2 + 1..c3].to_string();
                let Some(c4) = find(c3 + 1, ',') else { break 'b };
                e.s6 = s[c3 + 1..c4].to_string();
                let Some(close) = find(c4 + 1, ')') else { break 'b };
                e.s7 = s[c4 + 1..close].to_string();
                code = 6;
                stop = Some(close);
            }
            b'E' => 'b: {
                e.f1.clear();
                let Some(open) = find(0, '(') else { break 'b };
                let Some(close) = find(open, ')') else { break 'b };
                e.s11 = s[open + 1..close].to_string();
                code = 10;
                stop = Some(close);
            }
            b'I' => 'b: {
                let Some(open) = find(0, '(') else { break 'b };
                let Some(c1) = find(open, ',') else { break 'b };
                e.f2 = s[open + 1..c1].to_string();
                let Some(c2) = find(c1 + 1, ',') else { break 'b };
                e.s11 = s[c1 + 1..c2].to_string();
                let Some(close) = find(c2 + 1, ')') else { break 'b };
                e.f1 = s[c2 + 1..close].to_string();
                code = 8;
                stop = Some(close);
            }
            b'L' => 'b: {
                e.f2.clear();
                let Some(open) = find(0, '(') else { break 'b };
                let Some(c1) = find(open, ',') else { break 'b };
                e.f1 = s[open + 1..c1].to_string();
                let g = group_len(&s[c1 + 1..]);
                if g == 0 {
                    break 'b;
                }
                e.s4 = s[c1 + 1..c1 + 1 + g].to_string();
                let after = c1 + 1 + g + 1;
                let Some(c2) = find(after, ',') else { break 'b };
                e.s10 = s[after..c2].to_string();
                let Some(c3) = find(c2 + 1, ',') else { break 'b };
                e.s5 = s[c2 + 1..c3].to_string();
                let Some(c4) = find(c3 + 1, ',') else { break 'b };
                e.s9 = s[c3 + 1..c4].to_string();
                let Some(close) = find(c4 + 1, ')') else { break 'b };
                e.s8 = s[c4 + 1..close].to_string();
                code = 5;
                stop = Some(close);
            }
            c @ (b'O' | b'R') => 'b: {
                let Some(open) = find(0, '(') else { break 'b };
                let Some(c1) = find(open, ',') else { break 'b };
                e.f1 = s[open + 1..c1].to_string();
                let Some(close) = find(c1, ')') else { break 'b };
                e.f2 = s[c1 + 1..close].to_string();
                // RECPARAM is read as REQPARAM: the lexer looks at the first letter only (O).
                code = if c == b'R' { 3 } else { 4 };
                stop = Some(close);
            }
            b'T' => 'b: {
                let Some(open) = find(0, '(') else { break 'b };
                let Some(c1) = find(open, ',') else { break 'b };
                e.f1 = s[open + 1..c1].to_string();
                let Some(c2) = find(c1 + 1, ',') else { break 'b };
                e.f2 = s[c1 + 1..c2].to_string();
                let Some(c3) = find(c2 + 1, ',') else { break 'b };
                e.s8 = s[c2 + 1..c3].to_string();
                let Some(close) = find(c3 + 1, ')') else { break 'b };
                e.s7 = s[c3 + 1..close].to_string();
                code = 12;
                stop = Some(close);
            }
            b'V' => 'b: {
                let Some(open) = find(0, '(') else { break 'b };
                let Some(c1) = find(open, ',') else { break 'b };
                e.f1 = s[open + 1..c1].to_string();
                let Some(c2) = find(c1 + 1, ',') else { break 'b };
                e.f2 = s[c1 + 1..c2].to_string();
                e.s12 = s.as_bytes().get(c2 + 1).copied().unwrap_or(0);
                let Some(c3) = find(c2 + 1, ',') else { break 'b };
                let Some(c4) = find(c3 + 1, ',') else { break 'b };
                let Some(close) = find(c4 + 1, ')') else { break 'b };
                e.s7 = s[c4 + 1..close].to_string();
                code = 7;
                stop = Some(close);
            }
            b'e' => 'b: {
                let Some(open) = find(0, '(') else { break 'b };
                let Some(c1) = find(open, ',') else { break 'b };
                e.s11 = s[open + 1..c1].to_string();
                let Some(close) = find(c1, ')') else { break 'b };
                e.f1 = s[c1 + 1..close].to_string();
                code = 9;
                stop = Some(close);
            }
            b'i' => {
                e.f1.clear();
                e.f2.clear();
                code = 11;
                stop = Some(4.min(s.len() - 1));
            }
            b'r' => 'b: {
                let Some(open) = find(0, '(') else { break 'b };
                let Some(close) = find(open, ')') else { break 'b };
                e.f1 = s[open + 1..close].to_string();
                e.f2 = "MATH".into();
                code = 13;
                stop = Some(close);
            }
            _ => {
                e.f1.clear();
                e.f2.clear();
                code = 1;
            }
        }
        let mut out = self.cur.clone();
        out.code = code;
        match stop {
            Some(j) => self.pos += j + 1,
            // A bad element ends the template (the parse reports the error).
            None => self.pos = text.len(),
        }
        out
    }

    /// Skips to the ifEND of the IF being read: IFs nest, elseIFs are passed over, anything else stops the skip.
    fn skip_to_ifend(&mut self, productions: &HashMap<Vec<u8>, Rc<str>>) {
        let mut depth = 1;
        loop {
            let mut e = self.next(productions);
            while e.code == 8 {
                depth += 1;
                e = self.next(productions);
            }
            if e.code == 11 {
                depth -= 1;
                if depth == 0 {
                    return;
                }
                continue;
            }
            if e.code != 9 {
                return;
            }
        }
    }
}

/// Alternatives separated by "|" (none for an empty field).
fn alternatives(s: &str) -> Option<Vec<String>> {
    (!s.is_empty()).then(|| s.split('|').map(str::to_string).collect())
}

/// The alternatives of a literal's inner text, split at "|" (a \ and the byte after it stay together).
fn split_alternatives(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut cur = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            cur.extend_from_slice(&b[i..i + 2]);
            i += 2;
            continue;
        }
        if b[i] == b'|' {
            out.push(String::from_utf8_lossy(&cur).into_owned());
            cur.clear();
        } else {
            cur.push(b[i]);
        }
        i += 1;
    }
    out.push(String::from_utf8_lossy(&cur).into_owned());
    out
}

// ------------------------------------------------------------------------------------------------------- the parser

#[derive(Debug, Clone)]
struct Ctx {
    name: String,
    marker: Option<Vec<String>>,
    ends: Option<Vec<String>>,
}

struct Macro {
    name: Vec<u8>,
    body: Vec<u8>,
    args: usize,
}

/// A parse error: the error number (spec 6.3) and where it was found.
type ParseError = (u16, usize);

/// A terminator list: the uIDs its alternatives stand for (None for an alternative the grammar does not know).
type UidList = Option<Vec<Option<Vec<u8>>>>;

fn holds(list: &UidList, uid: &[u8]) -> bool {
    list.as_ref().is_some_and(|l| l.iter().any(|x| x.as_deref() == Some(uid)))
}

struct Parser<'a> {
    g: Grammar,
    last_table: usize,
    // The source.
    src: &'a [u8],
    rpos: usize,
    lines: usize,
    stop_at_end_document: bool,
    // The text read so far that the parse has not let go of: buf[i] is position base + i.
    buf: Vec<u8>,
    base: usize,
    /// Positions just after a control word, where white space makes no space token (8 kept, as the original).
    ring: [usize; 8],
    ring_len: usize,
    ring_at: usize,
    stack: Vec<Ctx>,
    macros: Vec<Macro>,
    /// Theorem environments: name and template.
    envs: Vec<(Vec<u8>, Rc<str>)>,
    /// What reading a macro's arguments last found (0 good, 1 an argument with no brace, 2 the text ended).
    status: u16,
    nodes: Vec<Node>,
}

const SPACE: &[u8] = b"9.1.1";

impl<'a> Parser<'a> {
    fn new(src: &'a [u8]) -> Parser<'a> {
        let g = Grammar::load(GRAMMAR);
        let mut p = Parser {
            g,
            last_table: 0,
            src,
            rpos: 0,
            lines: 0,
            stop_at_end_document: false,
            buf: Vec::new(),
            base: 0,
            ring: [usize::MAX; 8],
            ring_len: 0,
            ring_at: 0,
            stack: Vec::new(),
            macros: Vec::new(),
            envs: Vec::new(),
            status: 0,
            nodes: Vec::new(),
        };
        // The built-in theorem environments: the grammar's entries 5.309.0 to 5.328.0 ("name,numbered like,caption,
        // numbered within").
        for b in 309..329 {
            let key = format!("5.{b}.0");
            if let Some((_, Some(t))) = p.lookup(key.as_bytes(), "TEXT") {
                let name = t.split(',').next().unwrap_or("").to_string();
                if !name.is_empty() {
                    p.add_env(name.as_bytes());
                }
            }
        }
        p.last_table = 0;
        p
    }

    fn add_env(&mut self, name: &[u8]) {
        let n = String::from_utf8_lossy(name);
        let t = format!("!\\begin{{{n}}}!OPTPARAM(5.329.2,TEXT)BUCKET(5.329.3,TEXT,,,\\end{{{n}}})!\\end{{{n}}}!");
        self.envs.insert(0, (name.to_vec(), Rc::from(t)));
    }

    fn end(&self) -> usize {
        self.base + self.buf.len()
    }

    fn at(&self, i: usize) -> u8 {
        if i >= self.base && i < self.end() {
            self.buf[i - self.base]
        } else {
            0
        }
    }

    fn slice(&self, from: usize, to: usize) -> Vec<u8> {
        let (f, t) = (from.max(self.base).min(self.end()), to.max(self.base).min(self.end()));
        if f >= t {
            return Vec::new();
        }
        self.buf[f - self.base..t - self.base].to_vec()
    }

    /// The context the parse is in (TEXT when none is pushed).
    fn ctx(&self) -> String {
        self.stack.last().map_or_else(|| "TEXT".to_string(), |c| c.name.clone())
    }

    fn push(&mut self, name: &str, marker: Option<Vec<String>>, ends: Option<Vec<String>>) {
        // At most 16 contexts are kept (O).
        if self.stack.len() < 16 {
            self.stack.push(Ctx { name: name.to_string(), marker, ends });
        }
    }

    fn pop(&mut self) {
        self.stack.pop();
    }

    // ---- the grammar look-up (spec 5: every table holding the context, from the one that matched last)

    fn lookup(&mut self, token: &[u8], ctx: &str) -> Option<(Vec<u8>, Option<Rc<str>>)> {
        // The original copies the token into a 40-byte buffer and stops on a longer one; such a token is not found
        // here (INFERENCE).
        if token.len() > 0x27 || self.g.tables.is_empty() {
            return None;
        }
        let n = self.g.tables.len();
        let start = self.last_table.min(n - 1);
        for k in 0..n {
            let i = (start + k) % n;
            let t = &self.g.tables[i];
            let has = !t.contexts.is_empty() && (ctx == "GENERIC" || t.contexts.iter().any(|c| c == ctx));
            if has {
                if let Some((uid, tpl)) = t.entries.get(token) {
                    let found = (uid.clone(), tpl.clone());
                    self.last_table = i;
                    return Some(found);
                }
            }
        }
        self.env_lookup(token)
    }

    /// A theorem environment's \begin{name} (5.329.0, with its template) or \end{name} (5.329.1).
    fn env_lookup(&self, token: &[u8]) -> Option<(Vec<u8>, Option<Rc<str>>)> {
        let (kind, skip) = if token.len() >= 9 && token.starts_with(b"\\begin{") {
            (1, 7)
        } else if token.len() >= 7 && token.starts_with(b"\\end{") {
            (2, 5)
        } else {
            return None;
        };
        let mut name = &token[skip..];
        if let Some(i) = name.iter().position(|&b| b == b'}') {
            name = &name[..i];
        }
        let (_, t) = self.envs.iter().find(|(n, _)| n == name)?;
        Some(if kind == 1 { (b"5.329.0".to_vec(), Some(t.clone())) } else { (b"5.329.1".to_vec(), None) })
    }

    fn uid_list(&mut self, alts: &Option<Vec<String>>, ctx: &str) -> UidList {
        let alts = alts.as_ref()?;
        Some(alts.iter().map(|a| self.lookup(a.as_bytes(), ctx).map(|(u, _)| u)).collect())
    }

    // ---- reading the source (spec 6.1)

    /// One line of the source: to the line feed, at most 511 bytes, a UTF-8 character as the text \U{XXXX}.
    fn read_line(&mut self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let start = self.rpos;
        loop {
            if out.len() + 1 >= 0x200 {
                return Some(out);
            }
            let Some(&c) = self.src.get(self.rpos) else {
                return (self.rpos > start || !out.is_empty()).then_some(out);
            };
            if c == b'\n' {
                self.rpos += 1;
                return Some(out);
            }
            if c < 0x80 {
                out.push(c);
                self.rpos += 1;
                continue;
            }
            if 0x200 < out.len() + 8 {
                return Some(out);
            }
            let n = match c {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => 0,
            };
            let seq = self.src.get(self.rpos..self.rpos + n).filter(|_| n > 0);
            match seq.and_then(|s| std::str::from_utf8(s).ok()).and_then(|s| s.chars().next()) {
                Some(ch) => {
                    out.extend_from_slice(format!("\\U{{{:04X}}}", ch as u32).as_bytes());
                    self.rpos += n;
                }
                // INFERENCE: a byte that does not start a whole UTF-8 character is kept as it is.
                None => {
                    out.push(c);
                    self.rpos += 1;
                }
            }
        }
    }

    /// Reads a paragraph (up to the first empty line after a line with text, where "\par" is added), or with
    /// `max_lines` that many lines; stops at a line starting \end{document} when that is asked for. Answers how many
    /// lines with text were added.
    fn read_lines(&mut self, stop_at_end: bool, max_lines: usize) -> usize {
        let mut added: Vec<u8> = Vec::new();
        let mut with_text = 0;
        let mut join = false;
        while let Some(mut line) = self.read_line() {
            self.lines += 1;
            if stop_at_end && line.starts_with(b"\\end{document}") {
                break;
            }
            let mut plain = true;
            let mut comment_only = false;
            if line.contains(&b'%') {
                let mut i = 0;
                while i < line.len() {
                    if line[i] == b'%' {
                        line.truncate(i);
                        plain = false;
                        comment_only = i == 0;
                        break;
                    }
                    if line[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            let mut n = line.len();
            while n != 0 && line[n - 1] < 0x21 {
                plain = true;
                if line[n - 1] == b' ' && n >= 2 && line[n - 2] == b'\\' {
                    break;
                }
                n -= 1;
            }
            line.truncate(n);
            if n == 0 {
                if !comment_only && with_text != 0 && max_lines == 0 {
                    added.extend_from_slice(b"\\par");
                    break;
                }
            } else {
                // O: 12 bytes go, though "TCIformat{" is 10.
                if with_text == 0 && n > 0xb && line.starts_with(b"TCIformat{") {
                    line.drain(..12);
                }
                with_text += 1;
                if join {
                    added.push(b' ');
                }
                added.extend_from_slice(&line);
                join = plain;
            }
            if max_lines != 0 && self.lines == max_lines {
                break;
            }
        }
        self.buf.extend_from_slice(&added);
        with_text
    }

    /// Lets go of the text before `pos` (the original keeps at most 1 KB behind the parse).
    fn release(&mut self, pos: usize) {
        if pos > self.base && pos <= self.end() {
            self.buf.drain(..pos - self.base);
            self.base = pos;
        }
    }

    fn ring_has(&self, pos: usize) -> bool {
        self.ring[..self.ring_len].contains(&pos)
    }

    fn ring_add(&mut self, pos: usize) {
        if self.ring_has(pos) {
            return;
        }
        self.ring[self.ring_at] = pos;
        self.ring_at = (self.ring_at + 1) % 8;
        self.ring_len = (self.ring_len + 1).min(8);
    }

    // ---- tokens (spec 6.2)

    /// The length of a control word or other special token at `p`: \ and letters (\tag* and \char with digits), \
    /// and one other byte, {}, else one byte.
    fn special_len(&self, p: usize) -> usize {
        let letter = |b: u8| b.is_ascii_alphabetic();
        let mut n = 1;
        if self.at(p) == b'\\' {
            if letter(self.at(p + 1)) {
                let mut q = p + 1;
                while letter(self.at(q)) {
                    n += 1;
                    q += 1;
                }
                if self.at(q) == b'*' {
                    if self.slice(p, p + 5) == b"\\tag*" {
                        n += 1;
                    }
                } else if n == 5 && self.slice(p, p + 5) == b"\\char" {
                    while self.at(q).is_ascii_digit() {
                        n += 1;
                        q += 1;
                    }
                }
            } else {
                n = 2;
            }
        } else if self.at(p) == b'{' && self.at(p + 1) == b'}' {
            n = 2;
        }
        // INFERENCE: a token reaching past the text's end is cut there (the original makes it empty).
        n.min(self.end().saturating_sub(p)).max(1)
    }

    /// The tokenizer: (start, end, word, space) of the token at `pos` in the context, None at the end of the text.
    fn raw(&mut self, ctx: &str, pos: usize) -> Option<(usize, usize, bool, bool)> {
        if pos >= self.end() {
            return None;
        }
        let mut p = pos;
        let mut white = 0;
        loop {
            while self.at(p) != 0 && self.at(p) < 0x21 {
                p += 1;
                white += 1;
            }
            if self.at(p) != b'%' {
                break;
            }
            while self.at(p) != 0 && self.at(p) != b'\n' {
                p += 1;
            }
            if self.at(p) == b'\n' {
                p += 1;
            }
        }
        let c = self.at(p);
        let tok = if ctx == "TEXT" {
            if white == 0 || self.ring_has(pos) {
                if c == 0 {
                    return None;
                }
                if b"${}[]~&\\".contains(&c) {
                    Some((p, p + self.special_len(p), false, false))
                } else if !c.is_ascii_alphabetic() {
                    Some((p, p + 1, false, false))
                } else {
                    let mut q = p;
                    while self.at(q).is_ascii_alphabetic() {
                        q += 1;
                    }
                    Some((p, q, true, false))
                }
            } else {
                Some((pos, p, false, true))
            }
        } else if (0x21..0x7f).contains(&c) {
            Some((p, p + self.special_len(p), false, false))
        } else {
            None
        };
        if let Some((s, e, _, _)) = tok {
            if ctx == "TEXT" && (self.at(e) as i8) < 0x21 && self.at(s) == b'\\' {
                let n = self.at(s + 1);
                if n.is_ascii_lowercase() || n == b'[' || n == b']' {
                    self.ring_add(e);
                }
            }
        }
        tok
    }

    fn new_node(&mut self, start: usize, end: usize, uid: &[u8]) -> usize {
        self.nodes.push(Node { uid: uid.to_vec(), start, end, ..Node::default() });
        self.nodes.len() - 1
    }

    /// A token node: the tokenizer's token with its uID (a word 888.0.0, a space 9.1.1, else the grammar's, else
    /// 999.0.0).
    fn raw_node(&mut self, ctx: &str, pos: usize) -> Option<usize> {
        let (s, e, word, space) = self.raw(ctx, pos)?;
        let (uid, tpl) = if word {
            (b"888.0.0".to_vec(), None)
        } else if space {
            (SPACE.to_vec(), None)
        } else {
            let t = self.slice(s, e);
            self.lookup(&t, ctx).unwrap_or((b"999.0.0".to_vec(), None))
        };
        let n = self.new_node(s, e, &uid);
        self.nodes[n].template = tpl;
        if word {
            self.nodes[n].value = Some(self.slice(s, e));
        }
        Some(n)
    }

    /// The next token at `pos`: more text is read when the text runs out; \begin and \end with their
    /// braced name are one token; a user macro is expanded in the text and the token read again there.
    fn token(&mut self, ctx: &str, pos: usize) -> Option<usize> {
        self.token_depth(ctx, pos, 0)
    }

    fn token_depth(&mut self, ctx: &str, pos: usize, depth: usize) -> Option<usize> {
        self.status = 0;
        let mut joined: Option<(Vec<u8>, usize, usize)> = None;
        let mut at = pos;
        let node = loop {
            let mut n = self.raw_node(ctx, at);
            if n.is_none() && self.read_lines(self.stop_at_end_document, 0) != 0 {
                n = self.raw_node(ctx, at);
            }
            let n = n?;
            let (a, b, c) = uid3(&self.nodes[n].uid);
            let t = self.slice(self.nodes[n].start, self.nodes[n].end);
            if let Some((text, start, count)) = joined.as_mut() {
                *count += 1;
                if *count == 2 && (a, b, c) != (6, 1, 0) {
                    return None;
                }
                if a != 9 {
                    if text.len() + t.len() > 0x7d {
                        return None;
                    }
                    text.extend_from_slice(&t);
                }
                if (a, b, c) == (6, 1, 1) {
                    let (text, start) = (text.clone(), *start);
                    let end = self.nodes[n].end;
                    let (uid, tpl) = self.lookup(&text, ctx).unwrap_or((b"999.0.0".to_vec(), None));
                    let j = self.new_node(start, end, &uid);
                    self.nodes[j].template = tpl;
                    self.nodes[j].text = text;
                    self.ring_add(end);
                    break j;
                }
                at = self.nodes[n].end;
                continue;
            }
            if a != 20 {
                self.nodes[n].text = t[..t.len().min(0x1f)].to_vec();
                break n;
            }
            joined = Some((t, self.nodes[n].start, 1));
            at = self.nodes[n].end;
        };
        if self.nodes[node].uid != b"999.0.0" {
            return Some(node);
        }
        let name = self.nodes[node].text.clone();
        let Some(m) = self.macros.iter().position(|m| m.name == name) else {
            if let Some((uid, tpl)) = self.env_lookup(&name) {
                self.nodes[node].uid = uid;
                self.nodes[node].template = tpl;
            }
            return Some(node);
        };
        // INFERENCE: a macro that keeps expanding into itself is stopped (the original would not end).
        if depth > 200 {
            return Some(node);
        }
        let (start, end) = (self.nodes[node].start, self.nodes[node].end);
        let (args, body) = (self.macros[m].args, self.macros[m].body.clone());
        let (len, text) = if args == 0 {
            let mut len = end - start;
            while self.at(start + len) == b' ' {
                len += 1;
            }
            (len, body)
        } else {
            let Some((spans, used)) = self.macro_args(ctx, end, args) else { return Some(node) };
            let Some(text) = self.expand(&body, &spans) else { return Some(node) };
            (end - start + used, text)
        };
        self.splice(start, len, &text);
        self.token_depth(ctx, start, depth + 1)
    }

    /// A macro's braced arguments after `pos`: their spans and the length read. None (with the status set) when an
    /// argument is not in braces (1) or the text ends (2).
    fn macro_args(&mut self, ctx: &str, pos: usize, args: usize) -> Option<(Vec<(usize, usize)>, usize)> {
        let mut spans = vec![(0, 0); args];
        let mut p = pos;
        for span in spans.iter_mut() {
            let mut depth = 0;
            let mut first = true;
            loop {
                let Some(t) = self.token(ctx, p) else {
                    self.status = 2;
                    return None;
                };
                let (s, e) = (self.nodes[t].start, self.nodes[t].end);
                let uid = self.nodes[t].uid.clone();
                p = s;
                if first {
                    if uid == b"6.1.0" {
                        p = e;
                        span.0 = p;
                        depth = 1;
                        first = false;
                        continue;
                    }
                    if uid == b"9.1.10" {
                        *span = (p + 1, p + 1);
                        p = e;
                        break;
                    }
                    self.status = 1;
                    return None;
                }
                if uid == b"6.1.0" {
                    p = e;
                    if depth == 0 {
                        span.0 = p;
                    }
                    depth += 1;
                } else if uid == b"6.1.1" {
                    if depth < 2 {
                        span.1 = p;
                        p = e;
                        break;
                    }
                    depth -= 1;
                    p = e;
                } else {
                    p = e;
                }
            }
        }
        Some((spans, p - pos))
    }

    /// A macro body with #1 to #9 replaced by the arguments' text (a \ and the byte after it are copied as they are).
    fn expand(&self, body: &[u8], spans: &[(usize, usize)]) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < body.len() {
            let c = body[i];
            if c == b'\\' {
                out.push(c);
                i += 1;
                if i < body.len() {
                    out.push(body[i]);
                    i += 1;
                }
            } else if c == b'#' && body.get(i + 1).is_some_and(u8::is_ascii_digit) {
                let k = usize::from(body[i + 1]).checked_sub(usize::from(b'1'))?;
                let &(s, e) = spans.get(k)?;
                out.extend_from_slice(&self.slice(s, e));
                i += 2;
            } else {
                out.push(c);
                i += 1;
            }
        }
        Some(out)
    }

    fn splice(&mut self, start: usize, len: usize, text: &[u8]) {
        let s = start.saturating_sub(self.base).min(self.buf.len());
        let e = (s + len).min(self.buf.len());
        self.buf.splice(s..e, text.iter().copied());
    }

    // ---- sequences and templates (spec 6.3)

    fn append(&mut self, list: &mut (Option<usize>, Option<usize>), n: usize) {
        match list.1 {
            None => list.0 = Some(n),
            Some(last) => {
                self.nodes[last].next = Some(n);
                self.nodes[n].prev = Some(last);
            }
        }
        let mut l = n;
        while let Some(x) = self.nodes[l].next {
            l = x;
        }
        list.1 = Some(l);
    }

    /// Tokens into a sibling list until the context's end, one of its terminators, `max` items, or (at the top) a
    /// \par. Answers the list, where it stopped and how much it read.
    fn sequence(&mut self, start: usize, max: usize, keep_end: bool, top: bool) -> Result<(Option<usize>, usize, usize), ParseError> {
        let depth0 = self.stack.len();
        let first_ctx = self.ctx();
        let mut ctx = first_ctx.clone();
        let (marker, ends) = match self.stack.last() {
            Some(c) => (c.marker.clone(), c.ends.clone()),
            None => (None, None),
        };
        let ends = self.uid_list(&ends, &first_ctx);
        let mut list = (None, None);
        let mut pos = start;
        let mut count = 0;
        let mut ended = false;
        let mut err = 0u16;
        loop {
            let Some(n) = self.token(&ctx, pos) else {
                ended = true;
                break;
            };
            count += 1;
            let (s, e) = (self.nodes[n].start, self.nodes[n].end);
            pos = s;
            let len = e - s;
            let uid = self.nodes[n].uid.clone();
            if top && ends.is_none() && uid == b"9.2.0" {
                self.append(&mut list, n);
                pos = e;
                break;
            }
            let mut keep = Some(n);
            let mut handled = false;
            if count == 1 && marker.is_some() {
                let m = marker.as_ref().and_then(|m| m.first()).cloned().unwrap_or_default();
                let here = self.slice(pos, pos + len);
                let mb = m.as_bytes();
                if (0..len).all(|i| mb.get(i).copied().unwrap_or(0) == here[i]) {
                    pos += len;
                    keep = None;
                } else if uid == b"9.1.10" {
                    return Ok((list.0, pos, pos + len - start));
                } else if uid == SPACE {
                    // INFERENCE: the original lets go of a space before the opening mark (and reads freed memory).
                    keep = None;
                    count -= 1;
                } else {
                    err = 5;
                }
                handled = true;
            } else if ends.is_some() && len != 0 && holds(&ends, &uid) {
                let used = pos - start + if keep_end { 0 } else { len };
                return Ok((list.0, pos, used));
            }
            if !handled {
                let (a, b, _) = uid3(&uid);
                if a == 999 {
                    if self.status == 1 || self.status == 2 {
                        err = 4;
                    }
                } else if a == 0 {
                    self.nodes[n].value = Some(self.slice(s, e));
                } else if a == 1 {
                    if let Some(name) = self.g.numbers.iter().find(|(_, x, _)| *x == b).map(|(n, _, _)| n.clone()) {
                        self.push(&name, None, None);
                        ctx = self.ctx();
                    }
                } else if a == 2 {
                    self.pop();
                    ctx = self.ctx();
                } else if matches!(a, 4 | 5 | 7 | 8) {
                    if let Some(t) = self.nodes[n].template.clone().filter(|t| !t.is_empty()) {
                        match self.template(t, pos) {
                            Ok((parts, used)) => {
                                self.nodes[n].parts = parts;
                                if let Some(p) = parts {
                                    self.nodes[p].parent = Some(n);
                                }
                                self.nodes[n].end = self.nodes[n].start + used;
                            }
                            Err(e) => err = e.0,
                        }
                    }
                }
            }
            if err != 0 {
                break;
            }
            if let Some(k) = keep {
                self.append(&mut list, k);
                pos = self.nodes[k].end;
            }
            if max != 0 && count >= max {
                break;
            }
        }
        if ended && ends.is_some() && err == 0 {
            err = 6;
        }
        if err != 0 {
            while self.stack.len() > depth0 {
                self.pop();
            }
            return Err((err, pos));
        }
        Ok((list.0, pos, pos - start))
    }

    /// Whether a literal "!a|b!" names the token: an alternative whose uID is the token's (an empty alternative
    /// always does).
    fn literal_matches(&mut self, lit: &str, uid: &[u8], ctx: &str) -> bool {
        let inner = lit.get(1..lit.len().saturating_sub(1)).unwrap_or("");
        let mut empty = false;
        for alt in split_alternatives(inner) {
            if alt.is_empty() {
                empty = true;
                continue;
            }
            if self.lookup(alt.as_bytes(), ctx).is_some_and(|(u, _)| u == uid) {
                return true;
            }
        }
        empty
    }

    /// A parameter read as a sequence in context `c` with the opening and closing marks given: the node `uid` with
    /// the sequence as its contents.
    fn parameter(&mut self, uid: &str, c: &str, marks: Option<(&str, &str)>, max: usize, keep_end: bool, pos: usize) -> Result<(usize, usize), ParseError> {
        match marks {
            Some((open, close)) => self.push(c, alternatives(open), alternatives(close)),
            None => self.push(c, None, None),
        }
        let r = self.sequence(pos, max, keep_end, false);
        self.pop();
        let (contents, _, used) = r?;
        let n = self.new_node(pos, pos + used, uid.as_bytes());
        self.nodes[n].contents = contents;
        if let Some(x) = contents {
            self.nodes[x].parent = Some(n);
        }
        Ok((n, used))
    }

    /// A template read from `start`: the nodes its elements made and how much it read.
    fn template(&mut self, tpl: Rc<str>, start: usize) -> Result<(Option<usize>, usize), ParseError> {
        let productions = self.g.productions.clone();
        let mut ctx = self.ctx();
        fn inherit(f: &str, ctx: &str) -> String {
            if f == "INHERIT" { ctx.to_string() } else { f.to_string() }
        }
        let mut lex = Lexer::new(tpl);
        let mut list = (None, None);
        let mut pos = start;
        loop {
            let e = lex.next(&productions);
            if e.code == 0 {
                return Ok((list.0, pos - start));
            }
            let mut made: Option<usize> = None;
            match e.code {
                9999 => return Err((1, pos)),
                1 => return Err((2, pos)),
                2 => {
                    let Some(t) = self.token(&ctx, pos) else { return Err((3, pos)) };
                    pos = self.nodes[t].start;
                    let uid = self.nodes[t].uid.clone();
                    if !self.literal_matches(&e.lit, &uid, &ctx) {
                        return Err((3, pos));
                    }
                    pos = self.nodes[t].end;
                }
                3 => {
                    let Some(t) = self.token(&ctx, pos) else { return Err((9999, pos)) };
                    pos = self.nodes[t].start;
                    if self.nodes[t].uid == b"9.1.10" {
                        made = Some(self.new_node(pos, pos + 2, e.f1.as_bytes()));
                        pos += 2;
                    } else {
                        let brace = self.nodes[t].uid == b"6.1.0";
                        let marks = brace.then_some(("{", "}"));
                        let (n, used) = self.parameter(&e.f1, &inherit(&e.f2, &ctx), marks, if brace { 0 } else { 1 }, false, pos)?;
                        pos += used;
                        made = Some(n);
                    }
                }
                4 => {
                    let Some(t) = self.token(&ctx, pos) else { return Err((9999, pos)) };
                    if self.nodes[t].uid == b"3.17.94" {
                        pos = self.nodes[t].start;
                        let (n, used) = self.parameter(&e.f1, &inherit(&e.f2, &ctx), Some(("[", "]")), 0, false, pos)?;
                        pos += used;
                        made = Some(n);
                    }
                }
                5 => {
                    let n = self.new_node(pos, pos, e.f1.as_bytes());
                    let (items, used) = self.list(&e, pos)?;
                    // The context is read again: the list's items may have changed it (FUN_00e1bcb0, after its call
                    // of FUN_00e1da30).
                    ctx = self.ctx();
                    self.nodes[n].parts = items;
                    if let Some(x) = items {
                        self.nodes[x].parent = Some(n);
                    }
                    self.nodes[n].end = pos + used;
                    pos += used;
                    made = Some(n);
                }
                6 => {
                    let (close, keep_end) = if e.s6.is_empty() { (e.s7.as_str(), true) } else { (e.s6.as_str(), false) };
                    let (n, used) = self.parameter(&e.f1, &inherit(&e.f2, &ctx), Some((e.s5.as_str(), close)), 0, keep_end, pos)?;
                    pos += used;
                    made = Some(n);
                }
                7 => {
                    let n = self.new_node(pos, pos, e.f1.as_bytes());
                    let c = if e.f2.is_empty() { ctx.clone() } else { inherit(&e.f2, &ctx) };
                    let ends = self.uid_list(&alternatives(&e.s7), &c);
                    let mut k = 0;
                    loop {
                        let before = pos;
                        let Some(t) = self.token(&c, pos) else { return Err((9999, pos)) };
                        let (s, en) = (self.nodes[t].start, self.nodes[t].end);
                        pos = s;
                        if k == 0 {
                            self.nodes[n].start = pos;
                        }
                        let uid = self.nodes[t].uid.clone();
                        if holds(&ends, &uid) {
                            self.nodes[n].end = before.max(self.nodes[n].start);
                            break;
                        }
                        if e.s12 == b'a' {
                            self.nodes[n].end = before.max(self.nodes[n].start);
                            self.nodes[n].value = Some(uid);
                            pos = en;
                            break;
                        }
                        k += 1;
                        pos = en;
                    }
                    if e.s12 == b'n' {
                        let v = self.slice(self.nodes[n].start, self.nodes[n].end);
                        self.nodes[n].value = Some(v);
                    }
                    made = Some(n);
                }
                8 => {
                    let c = inherit(&e.f2, &ctx);
                    let mut tok = None;
                    while let Some(t) = self.token(&c, pos) {
                        if self.nodes[t].uid == SPACE {
                            pos = self.nodes[t].end;
                            continue;
                        }
                        tok = Some(t);
                        break;
                    }
                    if let Some(t) = tok {
                        let tlen = self.nodes[t].end - self.nodes[t].start;
                        pos = self.nodes[t].start;
                        let mut cur = e.clone();
                        let mut done = false;
                        while !done && cur.code != 11 && cur.code != 0 {
                            if cur.code == 10 {
                                if !cur.s11.is_empty() {
                                    let (nodes, used) = self.template(Rc::from(cur.s11.as_str()), pos)?;
                                    if let Some(x) = nodes {
                                        self.nodes[x].start = pos;
                                        self.nodes[x].end = pos + used;
                                    }
                                    pos += used;
                                    made = nodes;
                                }
                                done = true;
                            } else {
                                let q = cur.s11.as_bytes();
                                let want = if q.len() >= 2 { &q[1..q.len() - 1] } else { &[][..] };
                                if want.len() == tlen && self.slice(pos, pos + tlen) == want {
                                    match self.nodes[t].template.clone().filter(|x| !x.is_empty()) {
                                        Some(tp) => {
                                            let (parts, used) = self.template(tp, pos)?;
                                            self.nodes[t].parts = parts;
                                            if let Some(x) = parts {
                                                self.nodes[x].parent = Some(t);
                                            }
                                            self.nodes[t].start = pos;
                                            self.nodes[t].end = pos + used;
                                            pos += used;
                                        }
                                        None => pos += tlen,
                                    }
                                    made = Some(t);
                                    done = true;
                                }
                            }
                            cur = lex.next(&productions);
                        }
                        if cur.code != 11 && cur.code != 0 {
                            lex.skip_to_ifend(&productions);
                        }
                    }
                }
                12 => {
                    let n = self.new_node(pos, pos, e.f1.as_bytes());
                    let c = inherit(&e.f2, &ctx);
                    let close = self.uid_list(&alternatives(&e.s7), &c);
                    let open = self.uid_list(&alternatives(&e.s8), &c);
                    let mut depth = 0;
                    loop {
                        let before = pos;
                        let Some(t) = self.token(&c, pos) else { return Err((9999, pos)) };
                        let (s, en) = (self.nodes[t].start, self.nodes[t].end);
                        pos = s;
                        let uid = self.nodes[t].uid.clone();
                        if holds(&open, &uid) {
                            depth += 1;
                            pos = en;
                        } else if holds(&close, &uid) {
                            if depth == 0 {
                                self.nodes[n].end = before.max(self.nodes[n].start);
                                break;
                            }
                            depth -= 1;
                            pos = en;
                        } else {
                            pos = en;
                        }
                    }
                    let v = self.slice(self.nodes[n].start, self.nodes[n].end);
                    self.nodes[n].value = Some(v);
                    made = Some(n);
                }
                13 => {
                    let (n, used) = self.parameter(&e.f1, &e.f2, None, 1, false, pos)?;
                    pos += used;
                    made = Some(n);
                }
                _ => {}
            }
            if let Some(n) = made {
                self.append(&mut list, n);
            }
        }
    }

    /// A LIST element: items "uid:0", "uid:1", ... each read by the element template, separated by
    /// the separator tokens, up to an end token (left unread).
    fn list(&mut self, e: &Elem, start: usize) -> Result<(Option<usize>, usize), ParseError> {
        let ctx = self.ctx();
        let has_start = !e.s5.is_empty();
        let seps = self.uid_list(&alternatives(if has_start { &e.s5 } else { &e.s8 }), &ctx);
        let ends = self.uid_list(&alternatives(&e.s9), &ctx);
        let element: Rc<str> = Rc::from(e.s4.as_str());
        let mut list = (None, None);
        let mut pos = start;
        let mut index = 0;
        let mut stuck = 0;
        loop {
            let item = self.new_node(pos, pos, format!("{}:{}", e.f1, index).as_bytes());
            index += 1;
            if index == 1 && has_start {
                let c = self.ctx();
                let Some(t) = self.token(&c, pos) else { break };
                pos = self.nodes[t].start;
                let uid = self.nodes[t].uid.clone();
                if !holds(&seps, &uid) {
                    break;
                }
                pos = self.nodes[t].end;
            }
            let before = pos;
            let (parts, used) = self.template(element.clone(), pos)?;
            self.nodes[item].parts = parts;
            if let Some(x) = parts {
                self.nodes[x].parent = Some(item);
            }
            self.nodes[item].start = pos;
            self.nodes[item].end = pos + used;
            pos += used;
            self.append(&mut list, item);
            let c = self.ctx();
            let mut next = None;
            while let Some(t) = self.token(&c, pos) {
                if self.nodes[t].uid == SPACE {
                    pos = self.nodes[t].end;
                    continue;
                }
                pos = self.nodes[t].start;
                next = Some((self.nodes[t].uid.clone(), self.nodes[t].end - self.nodes[t].start));
                break;
            }
            let Some((uid, len)) = next else { break };
            if holds(&ends, &uid) {
                break;
            }
            if holds(&seps, &uid) {
                pos += len;
                continue;
            }
            if ends.is_none() {
                break;
            }
            // INFERENCE: an item that reads nothing twice ends the list (the original would not end).
            stuck = if pos == before { stuck + 1 } else { 0 };
            if stuck > 1 {
                break;
            }
        }
        Ok((list.0, pos - start))
    }

    /// A \newcommand or \newtheorem of the preamble stored.
    fn define(&mut self, n: usize) {
        let uid = self.nodes[n].uid.clone();
        let mut part = self.nodes[n].parts;
        let value = |p: &Parser<'_>, x: usize| p.nodes[x].value.clone().unwrap_or_default();
        if uid == b"5.99.0" {
            let (mut name, mut body, mut args) = (Vec::new(), Vec::new(), 0usize);
            while let Some(x) = part {
                match &self.nodes[x].uid[..] {
                    b"5.99.1" => name = value(self, x),
                    b"5.99.2" => {
                        if let Some(v) = self.nodes[x].contents.and_then(|c| self.nodes[c].value.clone()) {
                            args = usize::from(uid3(&v).0);
                        }
                    }
                    b"5.99.3" => body = value(self, x),
                    _ => {}
                }
                part = self.nodes[x].next;
            }
            // The argument count is the highest of #1, #2, ... found in a row in the body.
            for k in 1..10 {
                if !body.windows(2).any(|w| w == format!("#{k}").as_bytes()) {
                    break;
                }
                args = k;
            }
            self.macros.insert(0, Macro { name, body, args });
        } else if uid == b"5.155.0" {
            while let Some(x) = part {
                if self.nodes[x].uid == b"5.155.1" {
                    let name = value(self, x);
                    self.add_env(&name);
                }
                part = self.nodes[x].next;
            }
        }
    }
}

// --------------------------------------------------------------------------------------------------- the translator

/// What the walk carries down the tree (copied into each call, as the original passes it by value).
#[derive(Debug, Clone, Copy, Default)]
struct Walk {
    depth: i32,
    root: i32,
    fraction: i32,
    list_depth: i32,
    list_kind: i32,
    fence1: i32,
    fence2: i32,
    math: i32,
    arrow: i32,
}

/// The translator's state kept from node to node (the original's globals).
#[derive(Debug, Default)]
struct Writer {
    out: Vec<u8>,
    number_base: u32,
    number: u32,
    verbatim: i32,
    not: bool,
    eqn: i32,
    fence: i32,
    in_math: bool,
    func: i32,
    func_pending: i32,
    func_hold: i32,
    text_in_math: bool,
    bridge: bool,
    blackboard: bool,
    overset: i32,
    look_state: i32,
    item: i32,
    cell_more: bool,
    cell_last: bool,
    /// BrailleCraft's own: what waits to be written of the matrices and tables a matrix stands in (the end of the cell and
    /// the bracket), which the original lets the inner matrix write in the wrong place.
    outer: Vec<(bool, bool, i32)>,
    style: i32,
    style_ended: bool,
}

impl Writer {
    fn code(&mut self, name: &[u8]) {
        self.out.push(0x1c);
        self.out.extend_from_slice(name);
        self.out.push(0x1f);
    }

    /// An internal code: one byte below 0x100 (nothing for 0), else its two bytes.
    fn value(&mut self, v: u32) {
        if v == 0 {
            return;
        }
        if v < 0x80 || (v >> 8) & 0xff == 0 {
            self.out.push(v as u8);
        } else {
            self.out.push((v >> 8) as u8);
            self.out.push(v as u8);
        }
    }

    fn table(&mut self, t: &[u32], i: u16) -> bool {
        match t.get(usize::from(i)) {
            Some(&v) if v != 0 => {
                self.value(v);
                true
            }
            _ => false,
        }
    }

    fn values(&mut self, vs: &[u32]) {
        for &v in vs {
            self.value(v);
        }
    }

    /// Ends the open paragraph style (unless a heading's title already ended it) and starts `style`.
    fn style(&mut self, style: i32) {
        if !self.style_ended {
            self.end_style();
        }
        self.style_ended = false;
        self.style = style;
        let start: &[u8] = match style {
            1 => b"es~h1.",
            2 => b"es~h2.",
            3 => b"es~h3.",
            4 => b"es~para.",
            5 => b"es~para.continue.",
            6 => b"es~list.",
            _ => return,
        };
        self.code(start);
    }

    fn end_style(&mut self) {
        let end: &[u8] = match self.style {
            0 => b"l",
            1 => b"ee~h1.",
            2 => b"ee~h2.",
            3 => b"ee~h3.",
            4 => b"ee~para.",
            5 => b"ee~para.continue.",
            6 => b"ee~list.",
            _ => return,
        };
        self.code(end);
    }

    fn accent(&mut self, open: &[u8], v: u32, close: &[u8]) {
        self.code(open);
        self.value(v);
        self.code(close);
    }

    fn reset_function(&mut self) {
        self.func_hold = 0;
        self.func_pending = 0;
        self.func = 0;
    }
}

struct Translator<'p> {
    nodes: &'p [Node],
    w: &'p mut Writer,
}

impl Translator<'_> {
    fn uid(&self, n: Option<usize>) -> (u16, u16, u16) {
        n.map_or((0, 0, 0), |n| uid3(&self.nodes[n].uid))
    }

    fn is_math_start(&mut self, n: usize) -> bool {
        let (a, b, c) = self.uid(Some(n));
        let yes = (a == 1 && b == 2) || (a == 5 && b == 0x21 && c == 0);
        if yes {
            self.w.overset = 0;
        }
        yes
    }

    fn is_math_end(&self, n: usize) -> bool {
        let (a, b, c) = self.uid(Some(n));
        (a == 2 && b == 2) || (a == 5 && b == 0x21 && c == 1)
    }

    /// A digit's value (-1 for anything else).
    fn digit(&self, n: usize) -> i32 {
        match self.uid(Some(n)) {
            (3, 3, c) => i32::from(c) - 1,
            _ => -1,
        }
    }

    /// Whether a list holds only digits (and 5.25.0), with one of them not 0 (`nonzero`) or any (`!nonzero`).
    fn digits_only(&mut self, mut n: Option<usize>, nonzero: bool) -> bool {
        let mut any = false;
        while let Some(x) = n {
            n = self.nodes[x].next;
            // INFERENCE: the original does not step past a math start or end here (it would not end).
            if self.is_math_start(x) || self.is_math_end(x) {
                continue;
            }
            let d = self.digit(x);
            let five = self.uid(Some(x)) == (5, 0x19, 0);
            if d < 0 && !five {
                return false;
            }
            if !nonzero || five || d > 0 {
                any = true;
            }
        }
        any
    }

    /// A "mixed number" fraction: digits right before it and digit-only numerator and denominator.
    fn mixed(&mut self, n: usize) -> bool {
        let nodes = self.nodes;
        let mut p = nodes[n].prev;
        let mut digits = false;
        while let Some(x) = p {
            let (a, b, c) = self.uid(Some(x));
            if (a == 9 && b == 1 && c != 0 && c < 0xc) || (a == 3 && (b == 0xd || b == 0xe || b == 0x12)) {
                break;
            }
            if !self.is_math_start(x) && !self.is_math_end(x) {
                if self.digit(x) < 0 {
                    break;
                }
                digits = true;
            }
            p = nodes[x].prev;
        }
        if !digits {
            return false;
        }
        let frac = |x: usize, c: u16| {
            let (a, b, cc) = uid3(&nodes[x].uid);
            a == 5 && ((b != 0 && b < 4) || b == 0x2e) && cc == c && nodes[x].contents.is_some()
        };
        let Some(num) = nodes[n].parts else { return false };
        if !frac(num, 1) || !self.digits_only(nodes[num].contents, true) {
            return false;
        }
        let Some(den) = nodes[num].next else { return false };
        frac(den, 2) && self.digits_only(nodes[den].contents, false)
    }

    /// The nesting depth of fractions at a node.
    fn fraction_depth(&self, mut n: Option<usize>, level: i32, top: i32) -> i32 {
        let mut depth = 0;
        while let Some(x) = n {
            if level == top && depth != 0 {
                break;
            }
            let (a, b, c) = self.uid(Some(x));
            if !(a == 5 && (b == 0x32 || b == 0x33) && c == 0) {
                if let Some(ct) = self.nodes[x].contents {
                    depth = depth.max(self.fraction_depth(Some(ct), level + 1, level));
                }
                if let Some(pt) = self.nodes[x].parts {
                    let own = i32::from(a == 5 && ((b != 0 && b < 4) || b == 0x2e) && c == 0);
                    depth = depth.max(self.fraction_depth(Some(pt), level + 1, level) + own);
                }
                if self.nodes[x].parts.is_none() && self.nodes[x].contents.is_none() {
                    depth = depth.max(i32::from((a, b, c) == (3, 0xd, 0x3e)));
                }
            }
            n = self.nodes[x].next;
        }
        depth
    }

    /// Looks ahead from a node for where the math or the text goes on: 1 math starts, 0 text goes on,
    /// -1 not found.
    fn look(&self, n: usize, start: i32) -> i32 {
        let (mut a, mut b, mut c) = self.uid(Some(n));
        if (a == 1 && b == 2) || (a == 5 && b == 0x21 && c == 0) {
            return 1;
        }
        let mut p = n;
        let mut words = start;
        let mut k = 0;
        while words < 2 {
            let node = &self.nodes[p];
            if node.contents.is_none() || (a == 5 && (b == 0xd2 || b == 0xd4) && c < 3) || (a == 5 && b == 800 && c < 2) {
                match node.parts {
                    None => {
                        if let Some(x) = node.next {
                            p = x;
                        }
                    }
                    Some(x) => p = x,
                }
            } else if let Some(x) = node.contents {
                p = x;
            }
            if k > 0x19 {
                return -1;
            }
            k += 1;
            (a, b, c) = self.uid(Some(p));
            if (a == 1 && b == 2) || (a == 5 && b == 0x21 && c == 0) {
                return 1;
            }
            if a == 9 && b == 2 && c == 0 && start < words {
                return 0;
            }
            if a == 888 && b == 0 && c == 0 && self.nodes[p].text.len() >= 2 {
                words += 1;
            }
        }
        0
    }

    /// The walk over a sibling list.
    fn walk(&mut self, first: Option<usize>, mut w: Walk) {
        let nodes = self.nodes;
        w.depth += 1;
        let mut cur = first;
        while let Some(n) = cur {
            let node = &nodes[n];
            let (a, b, c) = uid3(&node.uid);
            if w.math == 2 {
                w.math = 0;
            }
            if self.w.look_state == -2 {
                w.math = -2;
            }
            if w.math == -2 {
                match self.look(n, 1) {
                    -1 => {
                        w.math = -2;
                        self.w.look_state = -2;
                    }
                    0 => {
                        w.math = 0;
                        self.w.look_state = 0;
                    }
                    1 => {
                        w.math = 2;
                        self.w.look_state = 2;
                    }
                    _ => {}
                }
            }
            if node.next.is_none() && w.math == -1 {
                w.math = -2;
                self.w.look_state = -2;
            }
            if (a == 2 && b == 2) || (a == 5 && b == 0x21 && c == 1) {
                w.math = 0;
                match self.look(n, 0) {
                    -1 => w.math = -1,
                    1 => w.math = 1,
                    _ => {}
                }
            }
            // `` and '' (two quote leaves) are a double quote.
            if node.contents.is_none() && node.parts.is_none() && a == 3 && b == 0x11 && (c == 99 || c == 0x68) && self.uid(node.next) == (3, 0x11, c) {
                self.w.out.push(b'"');
                cur = node.next.and_then(|x| nodes[x].next);
                continue;
            }
            let lists = node.uid == b"5.202.0" || node.uid == b"5.201.0";
            if node.uid == b"5.202.0" {
                w.list_depth += 1;
                w.list_kind = 1;
            } else if node.uid == b"5.201.0" {
                w.list_depth += 1;
                w.list_kind = 0;
            }
            if a == 5 && b == 0x3c && c == 0 {
                w.root += 1;
            }
            if a == 5 && b == 0x46 && c == 1 {
                self.fence_left(n, &mut w);
            }
            if a == 5 && b == 0x46 && c == 3 {
                self.fence_right(n, &mut w);
            }
            if a == 5 && ((b != 0 && b < 4) || b == 0x2e) && c == 0 {
                w.fraction = if self.mixed(n) { -1 } else { self.fraction_depth(Some(n), w.depth, w.depth) };
            }
            if a == 5 && (b == 0x1f6 || b == 0x1f7) && c == 0 {
                w.arrow = match node.parts {
                    None => 0,
                    Some(x) if nodes[x].next.is_none() => 1,
                    Some(_) => 2,
                };
            }
            let skip_contents = (a == 5 && (b == 0xd2 || b == 0xd4) && c <= 2) || (a == 5 && b == 800 && c <= 1) || (a == 5 && b == 400 && c <= 2) || (a == 5 && b == 0x199 && c <= 8);
            if let Some(ct) = node.contents.filter(|_| !skip_contents) {
                self.walk(Some(ct), w);
            }
            if self.uid(node.parts) == (15, 2, 1) {
                self.w.code(b"e");
            }
            self.node(n, &w);
            // O: the class number is not looked at, so any x.10.0 or x.11.0 is written as \overset or \underset.
            if (b == 10 || b == 11) && c == 0 {
                if self.w.overset == 0 {
                    self.w.code(b"e");
                }
                self.w.overset += 1;
                if let Some(ct) = node.parts.and_then(|p| nodes[p].next).and_then(|q| nodes[q].contents) {
                    self.walk(Some(ct), w);
                }
                self.w.code(if b == 10 { b"os" } else { b"us" });
                if let Some(ct) = node.parts.and_then(|p| nodes[p].contents) {
                    self.walk(Some(ct), w);
                }
                self.w.code(if b == 10 { b"oe" } else { b"ue" });
                self.w.overset -= 1;
            } else if let Some(p) = node.parts {
                self.walk(Some(p), w);
            }
            self.after_function(n);
            if lists {
                w.list_depth -= 1;
            }
            if b == 0x3c && c == 0 {
                w.root -= 1;
            }
            cur = node.next;
        }
    }

    /// \left with an array inside and a \right after it: the two fence values.
    fn fence_left(&self, n: usize, w: &mut Walk) {
        let nodes = self.nodes;
        w.fence1 = 0xffff;
        w.fence2 = 0xffff;
        let left = nodes[n].value.as_deref().map_or(0, |v| uid3(v).2);
        let Some(bucket) = nodes[n].next else { return };
        if self.uid(nodes[bucket].contents) != (5, 0x23, 0) {
            return;
        }
        let Some(right) = nodes[bucket].next else { return };
        w.fence1 = i32::from(left);
        w.fence2 = i32::from(nodes[right].value.as_deref().map_or(0, |v| uid3(v).2));
    }

    /// \right after an array: the fence is written by the array's last cell, so only [htbe] here.
    fn fence_right(&self, n: usize, w: &mut Walk) {
        if let Some(bucket) = self.nodes[n].prev {
            if self.uid(self.nodes[bucket].contents) == (5, 0x23, 0) {
                w.fence1 = 0xfffe;
                w.fence2 = 0xfffe;
            }
        }
    }

    /// Whether a sub- or superscript belongs to a big operator with \limits.
    fn limits(&self, n: usize) -> bool {
        let mut p = Some(n);
        if self.uid(p).2 == 1 {
            p = self.nodes[n].parent;
        }
        while let Some(x) = p {
            if self.uid(Some(x)) == (15, 2, 1) {
                return true;
            }
            p = self.nodes[x].prev;
        }
        false
    }

    /// [func] after a function name, held back while its sub- or superscript is written.
    fn function_end(&mut self, n: usize) {
        let o = &mut *self.w;
        if o.func == 2 {
            o.code(b"func");
            o.func = 0;
            if o.func_pending > 0 && o.func_hold == 0 {
                o.func = 1;
                o.func_pending -= 1;
            }
            return;
        }
        let next = self.nodes[n].next;
        let (a, b, c) = next.map_or((0, 0, 0), |x| uid3(&self.nodes[x].uid));
        if next.is_some() && a == 5 && (b == 0x32 || b == 0x33) && c == 0 {
            o.func = 1;
            return;
        }
        if o.func == 0 {
            o.code(b"func");
            o.func = 0;
        }
        if o.func == 1 {
            o.func = 2;
        }
    }

    /// After a function's node and parts.
    fn after_function(&mut self, n: usize) {
        let (a, b, c) = self.uid(Some(n));
        if a == 8 && (b == 1 || ((b == 2 || b == 3) && c == 0)) {
            if self.w.func == 2 {
                self.w.func_pending += 1;
            }
            self.function_end(n);
        }
    }

    /// A node's own codes.
    fn node(&mut self, n: usize, w: &Walk) {
        let node = &self.nodes[n];
        let uid = match node.value.as_deref() {
            Some(v) if uid3(v) != (0, 0, 0) => v.to_vec(),
            _ => node.uid.clone(),
        };
        let (a, b, c) = uid3(&uid);
        let text = node.text.clone();
        if w.math > 1 && !self.w.text_in_math {
            self.w.code(b"idle~its");
            self.w.text_in_math = true;
        }
        if self.w.bridge {
            self.w.code(b"ee~OneWordBridge");
            self.w.bridge = false;
        }
        if a > 0x378 {
            return;
        }
        match a {
            0x378 => self.word(&text),
            1 => self.math_start(b, c),
            2 => self.math_end(b, c, w),
            3 => self.symbol(b, c),
            4 => self.accent(b, c),
            5 => self.structure(n, &uid, b, c, w),
            // O: a closing brace in verbatim text is written as "{" too.
            6 if b == 1 && (c == 0 || c == 1) && self.w.verbatim != 0 => self.w.out.push(b'{'),
            7 => self.big_operator(b, c),
            8 => {
                if b == 1 && c != 0 && usize::from(c) < FUNCS.len() {
                    self.w.code(b"idle~lfs");
                    self.w.out.extend_from_slice(FUNCS[usize::from(c)]);
                }
            }
            9 => self.space(b, c, w),
            10 => self.fence(b, c, w),
            0x14 => {
                if b == 4 && c == 0 {
                    self.w.verbatim += 1;
                    self.w.code(b"es~latex-verbatim");
                } else if b == 4 && c == 1 {
                    if self.w.verbatim != 0 {
                        self.w.verbatim -= 1;
                    }
                    self.w.code(b"ee~latex-verbatim");
                }
            }
            _ => {}
        }
    }

    /// A word (888.0.0): its text, or digits of a \U, \UNICODE, \DUXICODE or \symbol number.
    fn word(&mut self, text: &[u8]) {
        let o = &mut *self.w;
        if o.text_in_math && text.len() >= 2 {
            o.code(b"es~OneWordBridge");
            o.bridge = true;
        }
        if o.number_base != 0 && o.number == 0 && matches!(text.first(), Some(b'x' | b'X')) {
            o.number_base = 16;
        }
        let base = o.number_base;
        match base {
            0 => o.out.extend_from_slice(text),
            16 | 10 | 8 => {
                let mut t = text;
                if base == 16 && o.number == 0 && matches!(t.first(), Some(b'x' | b'X')) {
                    t = &t[1..];
                }
                for &ch in t {
                    let Some(d) = (ch as char).to_digit(base) else { break };
                    o.number = o.number.wrapping_mul(base).wrapping_add(d);
                }
            }
            _ => {}
        }
    }

    fn math_start(&mut self, b: u16, c: u16) {
        let o = &mut *self.w;
        if b != 2 {
            return;
        }
        o.reset_function();
        if c != 0 {
            if c != 1 {
                return;
            }
            o.code(b"l");
            o.out.push(b' ');
            o.code(b"l");
        }
        if o.text_in_math {
            o.code(b"idle~ite");
            o.text_in_math = false;
        }
        o.code(b"ts");
        o.in_math = true;
    }

    fn math_end(&mut self, b: u16, c: u16, w: &Walk) {
        let o = &mut *self.w;
        if b != 2 {
            return;
        }
        o.code(b"te");
        o.in_math = false;
        if w.math == 1 {
            o.code(b"idle~its");
            o.text_in_math = true;
        }
        if c == 1 {
            o.code(b"l");
            o.out.push(b' ');
            o.code(b"l");
        }
    }

    fn accent(&mut self, b: u16, c: u16) {
        let o = &mut *self.w;
        if b != 1 {
            return;
        }
        match c {
            0x32 => o.code(b"e"),
            1 => o.accent(b"os", 0x5e, b"oe"),
            3 => o.accent(b"os", 0x7e, b"oe"),
            4 => o.accent(b"os", 0xf534, b"oe"),
            5 => o.accent(b"os", 0x60, b"oe"),
            6 => o.accent(b"os", 0xf14b, b"oe"),
            7 => {
                o.code(b"os");
                o.values(&[0xf14b, 0xf14b]);
                o.code(b"oe");
            }
            9 => o.code(b"bar"),
            10 => o.accent(b"os", 0xef42, b"oe"),
            0xb => {
                o.code(b"os");
                o.values(&[0xf14b, 0xf14b, 0xf14b]);
                o.code(b"oe");
            }
            _ => {}
        }
    }

    fn big_operator(&mut self, b: u16, c: u16) {
        let o = &mut *self.w;
        if b != 1 {
            return;
        }
        if c != 0 && c < 5 {
            for _ in 0..c {
                o.value(BIGOP[1]);
            }
        } else if c == 5 {
            o.values(&IDOTS);
        } else {
            o.table(&BIGOP, c);
        }
    }

    fn space(&mut self, b: u16, c: u16, w: &Walk) {
        let o = &mut *self.w;
        match (b, c) {
            (1, 3) => o.out.push(0x1e),
            (1, 5) => o.out.extend_from_slice(b"  "),
            (1, 1 | 2 | 4 | 7 | 8 | 10) => o.out.push(b' '),
            (1, 0xb) => o.out.push(if o.in_math { 0x1e } else { b' ' }),
            (2, 0) => {
                if o.eqn == 1 {
                    o.code(b"l");
                    o.eqn = 0;
                }
                if o.eqn == 2 {
                    o.code(b"htbe");
                    o.eqn = 0;
                }
                if w.list_depth == 0 {
                    o.style(4);
                }
            }
            (5, 0) => o.code(b"fr;p~\"."),
            (10, 0) => o.code(b"fr;f~-_"),
            (0xb, 0) => o.code(b"fr"),
            _ => {}
        }
    }

    fn fence(&mut self, b: u16, c: u16, w: &Walk) {
        let o = &mut *self.w;
        if b != 4 {
            return;
        }
        if w.fence1 == 0xfffe {
            o.code(b"htbe");
            if let Some((more, last, fence)) = o.outer.pop() {
                (o.cell_more, o.cell_last, o.fence) = (more, last, fence);
            }
            return;
        }
        if w.fence1 >= 0 && w.fence2 < 0xffff {
            o.code(b"htbs;m");
            o.outer.push((o.cell_more, o.cell_last, o.fence));
            (o.cell_more, o.cell_last) = (false, false);
            o.fence = 2;
            o.code(b"big");
        }
        let written = if c < 7 {
            o.table(&FENCE, c)
        } else if c < 0x14 {
            o.table(&FENCE2, c - 7)
        } else if c == 0x14 {
            let i = if o.fence == 2 { 3 } else { 0 };
            o.table(&FENCE3, i)
        } else if c < 0x17 {
            o.table(&FENCE3, c - 0x14)
        } else {
            false
        };
        if written && o.fence == 2 {
            o.code(b">");
            o.fence = 1;
        }
    }

    /// Class 3, the symbols.
    fn symbol(&mut self, b: u16, c: u16) {
        let o = &mut *self.w;
        match b {
            1 => {
                if c != 0 && c <= 0x1b {
                    o.out.push((c + 0x60) as u8);
                }
            }
            2 => {
                if c != 0 && c <= 0x1b {
                    if o.blackboard {
                        double_struck(o, c);
                    } else {
                        o.out.push((c + 0x40) as u8);
                    }
                }
            }
            3 => {
                if c == 0 || c > 10 {
                    return;
                }
                if o.number_base == 0 {
                    o.out.push((c + 0x2f) as u8);
                } else if c == 1 && o.number_base == 10 && o.number == 0 {
                    o.number_base = 8;
                } else {
                    o.number = o.number.wrapping_mul(o.number_base).wrapping_add(u32::from(c) - 1);
                }
            }
            10 => {
                o.table(&GREEK, c);
            }
            0xc => {
                o.table(&ARROWS, c);
            }
            0xd => match [3, 5, 9, 0x3c, 0x3d, 0x3e].iter().position(|&x| x == c) {
                Some(i) => {
                    o.table(&BINOP6, i as u16);
                }
                None => {
                    o.table(&BINOP, c);
                }
            },
            0xe => {
                if c > 0x6a && c < 0x6e {
                    if c == 0x6c && o.not {
                        o.value(0xf090);
                        o.not = false;
                        return;
                    }
                    o.out.push((c - 0x2f) as u8);
                } else if let Some(i) = [0x2d, 0x34, 0x54, 0x55, 0x65, 0x66].iter().position(|&x| x == c) {
                    o.values(&REL3[i * 3..i * 3 + 3]);
                } else if c == 0x4d || c == 0x4e {
                    let i = usize::from(c - 0x4d);
                    o.values(&REL5[i * 5..i * 5 + 5]);
                } else {
                    o.table(&REL, c);
                }
            }
            0xf => {
                o.table(&DELIM, c);
            }
            0x10 => {
                o.table(&NEG, c);
            }
            0x11 => {
                if c == 0x73 {
                    o.not = true;
                } else {
                    o.table(&MISC, c);
                }
            }
            0x12 => {
                if (0x19..=0x1e).contains(&c) || c == 0x27 || c == 0x28 {
                    let i = usize::from(if c >= 0x27 { c - 0x21 } else { c - 0x19 });
                    o.values(&MORE3[i * 3..i * 3 + 3]);
                } else {
                    o.table(&MORE, c);
                }
            }
            0x13 => double_struck(o, c),
            _ => {}
        }
    }

    /// Class 5, the structures.
    fn structure(&mut self, n: usize, uid: &[u8], b: u16, c: u16, w: &Walk) {
        let nodes = self.nodes;
        let node = &nodes[n];
        let limits = self.limits(n);
        let o = &mut *self.w;
        let cell_end = |o: &mut Writer| {
            if node.next.is_none() {
                o.cell_last = true;
            } else {
                o.cell_more = true;
            }
        };
        match b {
            1..=3 | 0x2e => {
                let names: [&[u8]; 3] = if b == 0x2e { [b"fs", b"fls", b"fe"] } else { [b"fs", b"fl", b"fe"] };
                if let Some(name) = names.get(usize::from(c)) {
                    let mut code = name.to_vec();
                    if w.fraction == -1 && c != 1 {
                        code.push(b'0');
                    } else if w.fraction > 1 {
                        code.push((w.fraction + 0x2f) as u8);
                    }
                    o.code(&code);
                }
            }
            0xc => o.code(if c == 0 { b"e" } else { b"bar" }),
            0xd | 0xe | 0xf | 0x11 | 0x12 | 0x13 | 0x14 | 0x15 | 0x1a => {
                if c == 0 {
                    o.code(b"e");
                } else {
                    match b {
                        0xd => o.accent(b"os", 0xef40, b"oe"),
                        0xe => o.accent(b"os", 0xef42, b"oe"),
                        0xf => o.accent(b"os", 0xef44, b"oe"),
                        0x11 => o.accent(b"os", 0x5e, b"oe"),
                        0x12 => o.accent(b"os", 0x7e, b"oe"),
                        0x13 => o.accent(b"us", 0xec45, b"ue"),
                        0x14 => o.accent(b"us", 0xef40, b"ue"),
                        0x15 => o.accent(b"us", 0xef42, b"ue"),
                        _ => o.accent(b"os", 0xf242, b"oe"),
                    }
                }
            }
            0x21 => {
                if c == 0 {
                    o.code(b"l");
                    if o.text_in_math {
                        o.code(b"idle~ite");
                        o.text_in_math = false;
                    }
                    o.reset_function();
                    o.code(b"ts");
                    o.in_math = true;
                } else if c == 1 {
                    o.code(b"te");
                    o.in_math = false;
                    if w.math == 1 {
                        o.code(b"idle~its");
                        o.text_in_math = true;
                    }
                    o.code(b"l");
                }
            }
            0x23 => match c {
                8 => {
                    if o.cell_more {
                        o.code(b">");
                        o.cell_more = false;
                    } else if o.cell_last {
                        if o.fence > 0 {
                            o.fence = 0;
                            o.code(b">");
                            o.code(b"big");
                            let f = w.fence2 as u16;
                            if f < 7 {
                                o.table(&FENCE, f);
                            } else if f <= 0x13 {
                                o.table(&FENCE2, f - 7);
                            } else if f == 0x14 {
                                o.table(&FENCE2, 0xd);
                            } else if f < 0x17 {
                                o.table(&FENCE3, f - 0x14);
                            }
                        }
                        o.code(b"<");
                        o.cell_last = false;
                    }
                }
                // O: the \MATRIX dimensions are written as these codes, as they are.
                10 => o.code(b"uID<5.35.10"),
                0xb => {
                    if node.uid.contains(&b':') {
                        cell_end(o);
                    }
                }
                0xc => o.code(b"uID<5.35.12"),
                _ => {}
            },
            0x28..=0x2a => match c {
                0 => o.eqn = 1,
                9 => o.code(b"l"),
                99 => {
                    o.eqn = 0;
                    o.code(b"l");
                }
                _ => {}
            },
            0x2d => {
                if c == 0 {
                    o.code(b"te");
                    o.code(b"idle~ets");
                    o.in_math = false;
                } else if c == 1 {
                    o.reset_function();
                    o.code(b"idle~ete");
                    o.code(b"ts");
                    o.in_math = true;
                }
            }
            0x32 | 0x33 => {
                let (open, close): (&[u8], &[u8]) = match (b, limits) {
                    (0x32, true) => (b"us", b"ue"),
                    (0x32, false) => (b"bs", b"be"),
                    (_, true) => (b"os", b"oe"),
                    _ => (b"ps", b"pe"),
                };
                if c == 0 {
                    o.code(open);
                    if o.func == 1 {
                        self.function_end(n);
                    }
                } else if c == 1 {
                    o.code(close);
                    if o.func == 2 {
                        self.function_end(n);
                    }
                }
            }
            0x3c => {
                let index_root = match c {
                    0 => self.uid(node.parts) == (5, 0x3c, 1),
                    1 => true,
                    _ => node.prev.is_some() && self.uid(node.prev) == (5, 0x3c, 1),
                };
                let o = &mut *self.w;
                let names: [&[u8]; 3] = if index_root { [b"ixrts", b"ixrtd", b"ixrte"] } else { [b"sqrts", b"", b"sqrte"] };
                if let Some(name) = names.get(usize::from(c)).filter(|x| !x.is_empty()) {
                    let mut code = name.to_vec();
                    if w.root > 1 {
                        code.push((w.root + 0x2f) as u8);
                    }
                    o.code(&code);
                }
            }
            0x50 | 0x51 | 0x52 | 0x53 => {
                let (s, e): (&[u8], &[u8]) = match b {
                    0x50 => (b"fts~b", b"fte~b"),
                    0x51 => (b"fts~i", b"fte~i"),
                    0x52 => (b"ecans", b"ecane"),
                    // O: the end code's text starts with a form feed ("\fte~s" in the original's source).
                    _ => (b"fts~s", b"\x0cte~s"),
                };
                match c {
                    0 => o.code(s),
                    1 => o.code(e),
                    _ => {}
                }
            }
            0x54 => match c {
                0 => o.blackboard = true,
                1 => o.blackboard = false,
                _ => {}
            },
            0x65 => match c {
                0 => o.out.push(b'('),
                1 => o.code(b"nr"),
                2 => o.out.push(b')'),
                _ => {}
            },
            0x68 => {
                if c == 1 {
                    o.code(b"nr");
                }
            }
            200 => match c {
                0..=2 => o.style(1),
                3 => o.style(2),
                4..=6 => o.style(3),
                7 => o.style(0),
                8 | 10 => {
                    o.style_ended = true;
                    o.end_style();
                }
                _ => {}
            },
            0xc9 => {
                if c == 0 && w.list_depth == 1 {
                    o.style(6);
                }
            }
            0xca => {
                if c == 0 {
                    if w.list_depth == 1 {
                        o.style(6);
                    }
                } else if c == 9 {
                    if let Some(i) = uid.iter().position(|&x| x == b':') {
                        o.item = i32::from(uid3(&uid[i + 1..]).0 as i16);
                    }
                }
            }
            0x129 => match c {
                0 => {
                    o.number_base = 16;
                    o.number = 0;
                }
                2 => {
                    let v = o.number;
                    o.value(v);
                    o.number_base = 0;
                }
                _ => {}
            },
            0x12a | 0x12b => match c {
                0 => {
                    o.number_base = if b == 0x12a { 16 } else { 10 };
                    o.number = 0;
                }
                2 => {
                    match scientific_notebook(o.number) {
                        Some(list) => o.values(list),
                        None => {
                            let code = char::from_u32(o.number & 0xffff).and_then(crate::internal::code_of).unwrap_or(0xf52a);
                            o.value(code as u32);
                        }
                    }
                    o.number_base = 0;
                }
                _ => {}
            },
            0x131 => match c {
                0 => o.code(b"hds"),
                2 => o.code(b"hde"),
                _ => {}
            },
            0x15e | 0x160 => o.code(b"pg"),
            0x1cd => match c {
                0 => {
                    o.number_base = 10;
                    o.number = 0;
                }
                1 => {
                    let v = o.number as u8;
                    o.out.push(v);
                    o.number_base = 0;
                }
                2 => o.code(b"fts~s"),
                3 => o.code(b"fte~s"),
                _ => {}
            },
            0x1ea => match c {
                0 => {
                    o.eqn = 2;
                    o.code(b"htbs");
                }
                8 => {
                    if o.cell_more {
                        o.code(b">");
                        o.cell_more = false;
                    } else if o.cell_last {
                        o.code(b"<");
                        o.cell_last = false;
                    }
                }
                0xb => {
                    if node.uid.contains(&b':') {
                        cell_end(o);
                    }
                }
                _ => {}
            },
            500 => {
                if c == 0 {
                    o.code(format!("hl{}", w.list_depth).as_bytes());
                    if node.parts.is_some_and(|p| nodes[p].uid == b"5.500.1") {
                        return;
                    }
                    if w.list_kind == 0 {
                        o.value(0xec52);
                        o.out.push(b' ');
                        return;
                    }
                    let number = (o.item + 1) as i8;
                    item_number(o, w.list_depth, number);
                    o.out.extend_from_slice(b". ");
                }
            }
            0x1f6 | 0x1f7 => {
                let arrow = if b == 0x1f6 { 0xef40 } else { 0xef42 };
                match c {
                    0 => {
                        o.accent(b"e", arrow, if w.arrow == 2 { b"us" } else { b"os" });
                        o.code(b"te");
                        o.code(b"idle~its");
                    }
                    2 => {
                        o.reset_function();
                        o.code(b"idle~ite");
                        o.code(b"ts");
                        o.code(b"ue");
                        o.code(b"os");
                        o.code(b"te");
                        // O: the code text has a bar in it, as the original writes it.
                        o.code(b"idle|~ets");
                    }
                    1 => {
                        o.reset_function();
                        o.code(b"idle~ite");
                        o.code(b"ts");
                        o.code(b"oe");
                    }
                    _ => {}
                }
            }
            0x1f8 => {
                if c == 0 {
                    o.code(b"e");
                } else {
                    o.accent(b"os", 0xf242, b"oe");
                }
            }
            _ => {}
        }
    }
}

/// The double-struck capitals (\mathbb and 3.19).
fn double_struck(o: &mut Writer, c: u16) {
    let v = match c {
        3 => 0xee32,
        8 => 0xee3e,
        9 => 0xee41,
        0xe => 0xee45,
        0x10 => 0xee49,
        0x11 => 0xee4a,
        0x12 => 0xee4d,
        0x1a => 0xee54,
        _ => return,
    };
    o.value(v);
}

/// An enumerate item's number: letters at list depth 2 (a..z, then two letters), else the number.
fn item_number(o: &mut Writer, depth: i32, n: i8) {
    if depth == 1 || depth != 2 {
        o.out.extend_from_slice(n.to_string().as_bytes());
    } else {
        let n = i32::from(n);
        if n > 26 {
            o.out.push(((n / 26) % 26 + 0x60) as u8);
        }
        o.out.push((n % 26 + 0x60) as u8);
    }
}

/// The Scientific Notebook private-use characters with fixed internal codes (\U and \UNICODE values).
fn scientific_notebook(v: u32) -> Option<&'static [u32]> {
    Some(match v {
        0xe000 => &[0xec50],
        0xe001 => &[0xec51],
        0xe002 | 0xe015 => &[0xdf63],
        0xe003 => &[0xdf6d],
        0xe004 | 0xe00f => &[0xdf73],
        0xe005 | 0xe010 => &[0xdf69],
        0xe007 => &[0xdf7b],
        0xe00d => &[0xf094],
        0xe00e => &[0xf095],
        0xe018 => &[0xf04d],
        0xe01b => &[0xf136],
        0xe01c => &[0xf137],
        0xe01d => &[0xf073],
        0xe01e => &[0xf072],
        0xe01f => &[0xf053],
        0xe020 | 0xe0d8 | 0xe0da => &[0xf055],
        0xe021 => &[0xf078],
        0xe022 => &[0x7e],
        0xe025 | 0xe029 => &[0xf098],
        0xe026 | 0xe02a => &[0xf099],
        0xe027 | 0xe02b => &[0xf0a0],
        0xe028 | 0xe02c => &[0xf0a1],
        0xe033 | 0xe037 | 0xe039 => &[0xf13a],
        0xe034 | 0xe038 | 0xe03a => &[0xf13b],
        0xe035 => &[0xf138],
        0xe036 => &[0xf139],
        0xe03b => &[0xf054],
        0xe03c => &[0xf056],
        0xe041 => &[0xf05b],
        0xe044 => &[0xf155],
        0xe045 => &[0xf154],
        0xe047 => &[0xf035],
        0xe048 => &[0xee3f],
        0xe04c => &[0x5c],
        0xe070 => &[0xf05b, 0xf05b, 0xf05b, 0xf05b],
        0xe071 => &[0xf05b, 0xf19f, 0xf05b],
        0xe072 => &[0xf145],
        0xe073 => &[0xf149],
        0xe074 => &[0xf144],
        0xe075 => &[0xf147],
        0xe076 => &[0xf13e],
        0xe079 => &[0xf057],
        0xe07a => &[0xf06c],
        0xe0a2 => &[0x28],
        0xe0a3 => &[0x29],
        0xe0a4 => &[0x5b],
        0xe0a5 => &[0x5d],
        0xe0a6 => &[0x7b],
        0xe0a7 => &[0x7d],
        0xe0d0 => &[0x3a],
        0xe0d1..=0xe0d5 => &[0xec56],
        0xe0d7 | 0xe0d9 => &[0x7c],
        0xe0db => &[0x26],
        0xe0dc => &[0x2e],
        _ => return None,
    })
}

// ------------------------------------------------------------------------------------------------------- the step

/// The text (after the preprocessor script) translated by the grammar. A parse error ends the translation early
/// (see `translate_reporting`); what was written is kept.
pub fn translate(text: &[u8]) -> Result<Vec<u8>, String> {
    Ok(translate_reporting(text).0)
}

/// As `translate`, with the parse error that stopped the translation, if any: the original then stops, writes the
/// closing codes and fails the step, and the import goes on with what was written (spec 6.5, settled from the
/// chunk loop's bytes).
pub fn translate_reporting(text: &[u8]) -> (Vec<u8>, Option<String>) {
    let mut p = Parser::new(text);
    let mut w = Writer { style: -1, ..Writer::default() };
    // The first pass looks for a line starting \begin{document}; with one, the lines up to it are the preamble.
    let mut preamble_lines = 0;
    while let Some(line) = p.read_line() {
        p.lines += 1;
        if line.starts_with(b"\\begin{document}") {
            preamble_lines = p.lines;
            break;
        }
    }
    p.rpos = 0;
    p.lines = 0;
    p.stop_at_end_document = preamble_lines != 0;
    p.read_lines(preamble_lines != 0, preamble_lines);
    w.code(b"tcs");
    w.style(4);
    let mut pos = p.base;
    if preamble_lines != 0 {
        p.push("TEXT", None, Some(vec!["\\begin{document}".into()]));
        let r = p.sequence(pos, 0, false, true);
        p.pop();
        if let Ok((first, end, _)) = r {
            pos = end;
            let mut cur = first;
            while let Some(n) = cur {
                p.define(n);
                cur = p.nodes[n].next;
            }
        }
        p.nodes.clear();
    }
    let mut error = None;
    loop {
        let mut list: (Option<usize>, Option<usize>) = (None, None);
        if p.stack.is_empty() && !p.g.default_context.is_empty() {
            let d = p.g.default_context.clone();
            p.push(&d, None, None);
            if let Some((_, b, c)) = p.g.numbers.iter().find(|(x, _, _)| *x == d).cloned() {
                if b != 0 || c != 0 {
                    let n = p.new_node(0, 0, format!("1.{b}.{c}").as_bytes());
                    p.append(&mut list, n);
                }
            }
        }
        let done = match p.sequence(pos, 0, false, true) {
            Ok((first, end, _)) => {
                pos = end;
                match first {
                    None => true,
                    Some(f) => {
                        p.append(&mut list, f);
                        false
                    }
                }
            }
            Err((code, at)) => {
                error = Some(crate::tr!("The LaTeX text could not be read past byte {at} (error {code}).", at, code));
                true
            }
        };
        if error.is_none() {
            if let Some(first) = list.0 {
                Translator { nodes: &p.nodes, w: &mut w }.walk(Some(first), Walk::default());
            }
        }
        p.nodes.clear();
        p.release(pos);
        if done {
            break;
        }
    }
    w.style(0);
    w.code(b"tce");
    (crate::latex::nested::flattened(w.out), error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(out: &[u8]) -> String {
        out.iter()
            .map(|&b| match b {
                0x1c => "[".to_string(),
                0x1f => "]".to_string(),
                0x1e => "~".to_string(),
                b if b < 0x80 => (b as char).to_string(),
                b => format!("<{b:02X}>"),
            })
            .collect()
    }

    fn run(tex: &str) -> String {
        let (out, err) = translate_reporting(tex.as_bytes());
        assert_eq!(err, None, "{tex}");
        shown(&out)
    }

    #[test]
    fn mavis_grammar_loads() {
        let g = Grammar::load(GRAMMAR);
        assert_eq!(g.default_context, "TEXT");
        assert!(g.numbers.iter().any(|(n, b, _)| n == "MATH" && *b == 2));
        assert!(g.productions.contains_key(&b"_BITEMS_".to_vec()));
        assert!(g.tables.len() >= 8);
    }

    #[test]
    fn mavis_text_and_paragraphs() {
        assert_eq!(run("Hello world.\n\nNext one."), "[tcs][es~para.]Hello world.[ee~para.][es~para.]Next one.[ee~para.][tce]");
    }

    #[test]
    fn mavis_inline_math_fraction_scripts_greek() {
        let got = run("Let $x^2+\\frac{a}{b}=\\alpha_1$ here.");
        assert_eq!(got, "[tcs][es~para.]Let [ts]x[ps]2[pe]+[fs]a[fl]b[fe]=<E2>a[bs]1[be][te] here.[ee~para.][tce]");
    }

    #[test]
    fn mavis_section_root_and_word_cut() {
        let got = run("\\section{Intro}\nA $\\sqrt{x}$ and supercalifragilisticexpialidociousness.\n");
        assert!(got.starts_with("[tcs][es~para.][ee~para.][es~h1.]Intro[ee~h1.] A [ts][sqrts]x[sqrte][te]"), "{got}");
        // A word is cut at 31 bytes (O).
        assert!(got.contains(" supercalifragilisticexpialidoci."), "{got}");
    }

    #[test]
    fn mavis_lists_and_macros() {
        let got = run("\\documentclass{article}\n\\newcommand{\\R}{\\mathbb{R}}\n\\begin{document}\n\\begin{itemize}\n\\item One $\\R$\n\\end{itemize}\n\\end{document}\n");
        assert!(got.contains("[es~list.][hl1]<EC>R One [ts]<EE>M[te]"), "{got}");
    }

    #[test]
    fn mavis_unclosed_group_stops_with_error() {
        let (out, err) = translate_reporting(b"Text one.\n\n$\\frac{a\n");
        assert!(err.is_some());
        assert!(shown(&out).starts_with("[tcs][es~para.]Text one.[ee~para.][es~para.]"), "{}", shown(&out));
        assert!(shown(&out).ends_with("[tce]"));
    }

    #[test]
    fn mavis_sample_file() {
        let sample = include_bytes!("../tests/samples/latex-sample.tex");
        let (out, err) = translate_reporting(sample);
        let text = shown(&out);
        assert_eq!(err, None, "{text}");
        for want in ["[es~h1.]", "[es~h2.]", "[fs1][fs]a[fl]b[fe][fl1]c[fe1]", "3[fs0]1[fl]4[fe0]", "[es~list.][hl1]1. ", "[ixrts]3[ixrtd]y[ixrte]"] {
            assert!(text.contains(want), "{want} in {text}");
        }
    }

    #[test]
    fn mavis_with_the_two_scripts() {
        use crate::rule_script::RuleScript;
        let script = |b: &[u8]| RuleScript::from_bytes(b, None).expect("script loads");
        let pre = script(include_bytes!("../../../tables/rule-scripts/tex-pre.rules")).run(include_bytes!("../tests/samples/latex-sample.tex")).unwrap();
        // The preprocessor gives \sum its \limits.
        assert!(String::from_utf8_lossy(&pre).contains("\\sum\\limits_{i=1}"));
        let (out, err) = translate_reporting(&pre);
        assert_eq!(err, None);
        let done = shown(&script(include_bytes!("../../../tables/rule-scripts/tex-codes.rules")).run(&out).unwrap());
        // With \limits the sub- and superscript are under and over; empty paragraphs are taken out.
        assert!(done.contains("<F0>A[us]i=1[ue][os]n[oe]"), "{done}");
        assert!(!done.contains("[es~para.][ee~para.]"), "{done}");
    }
}
