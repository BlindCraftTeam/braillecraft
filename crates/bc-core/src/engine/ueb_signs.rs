//! UEB for the print signs the UEB tables have no rule for. The tables were made with rules for the signs of their
//! time; any other sign came out as "ch" and a letter or two, from the bytes of its code. The list (ueb_signs.txt) gives
//! those signs their braille, and a UEB table gets a rule for each one that it lacks as it is read. The Nemeth tables
//! have rules for most of them, and get twelve the same way (script and German letters, two relations); any other sign
//! a Nemeth table lacks keeps that table's own form, the sign's code number in a shape.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

const LIST: &str = include_str!("ueb_signs.txt");
/// The rule that tells a UEB table: "not identical to", the sign and the line through the item before it.
const KNOWN: &str = r#"-> "_=@:""#;
/// An arrow, with a grade 1 indicator where the table writes one.
const INDICATED: &str = r#"-> ";\x5cwro@:""#;

/// A rule of the Nemeth tables: script H.
const NEMETH_KNOWN: &str = r#"-> "@;,h""#;
/// Script and German letters, the Planck constant and "precedes or equals" with its mirror in Nemeth.
const NEMETH: &str = "2110\t\u{2110}\t@;,i\n212c\t\u{212c}\t@;,b\n2130\t\u{2130}\t@;,e\n2131\t\u{2131}\t@;,f\n2133\t\u{2133}\t@;,m\n2134\t\u{2134}\t@;o\n\
    210c\t\u{210c}\t_,h\n2128\t\u{2128}\t_,z\n212d\t\u{212d}\t_,c\n210e\t\u{210e}\th\n2aaf\t\u{2aaf}\t.\"k:\n2ab0\t\u{2ab0}\t..1:";

/// The Nemeth table's rule for the start of script type: the sign and a space, in the states where bold and italic
/// type turn their own state on. Its state for script type (result 251: the sign, with the English letter indicator
/// before a Latin letter) has no rule that turns it on.
const NEMETH_SCRIPT: &str = r#"result 16 consume 6 -> {drop-space} {style 2} "@\x1e" {style 3}"#;
const NEMETH_SCRIPT_ON: &str = "result 251 consume 6 -> {drop-space}";

/// The signs of a list and their braille.
fn signs(list: &'static str) -> impl Iterator<Item = (char, &'static str)> {
    list.lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let mut f = l.split('\t');
        let c = u32::from_str_radix(f.next()?, 16).ok().and_then(char::from_u32)?;
        Some((c, f.nth(1)?))
    })
}

/// What a sign that no table has a rule for is read as: the letters of a Roman numeral sign (U+2160 to U+217F), and the
/// brackets of mathematics as those of text.
pub fn read_as(c: char) -> Option<String> {
    if let Some(k) = "\u{27e8}\u{27e9}\u{3008}\u{3009}\u{27ee}\u{27ef}".chars().position(|b| b == c) {
        return "\u{2329}\u{232a}\u{2329}\u{232a}()".chars().nth(k).map(String::from);
    }
    const SMALL: [&str; 16] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "l", "c", "d", "m"];
    let n = (c as u32).checked_sub(0x2160).filter(|&n| n < 0x20)?;
    let small = SMALL[n as usize % 16];
    Some(if n < 16 { small.to_uppercase() } else { small.to_string() })
}

fn after<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    line.split_once(word)?.1.split(' ').next()
}

/// The first byte a node compares, when it compares one.
fn literal(node: &str) -> Option<u8> {
    let s = node.split_once('"')?.1;
    match s.strip_prefix("\\x") {
        Some(hex) => u8::from_str_radix(hex.get(..2)?, 16).ok(),
        None => s.bytes().next().filter(|&b| b != b'"'),
    }
}

/// A UEB or Nemeth table's source with rules for the signs it lacks; any other source as it is.
pub fn added(source: &str) -> Cow<'_, str> {
    match with(source, KNOWN, INDICATED, LIST) {
        Cow::Borrowed(s) => match with(s, NEMETH_KNOWN, INDICATED, NEMETH) {
            Cow::Owned(more) if more.contains(NEMETH_SCRIPT) && more.contains("\nresult 251 when !s14 !s22 !s23 !s24 then ") => Cow::Owned(more.replace(NEMETH_SCRIPT, NEMETH_SCRIPT_ON)),
            more => more,
        },
        more => more,
    }
}

fn with<'a>(source: &'a str, known: &str, indicated: &str, list: &'static str) -> Cow<'a, str> {
    let result = |rule: &str| source.lines().find(|l| l.contains(rule) && l.contains(" none ")).and_then(|l| after(l, " result "));
    let Some(plain) = result(known) else { return Cow::Borrowed(source) };
    let indicated = result(indicated);
    let nodes: Vec<&str> = source.lines().filter(|l| l.starts_with("node ")).collect();
    let mut chars: BTreeMap<u8, (&str, usize)> = BTreeMap::new();
    let mut starts: Vec<usize> = Vec::new();
    for l in source.lines().filter(|l| l.starts_with("char ")) {
        let first = after(l, " rules ").and_then(|n| n.parse().ok()).unwrap_or(0);
        starts.push(first);
        if let Some(b) = literal(l).filter(|&b| b >= 0x80) {
            chars.insert(b, (l, first));
        }
    }
    starts.push(nodes.len() + 1);
    starts.sort_unstable();
    let mut missing: BTreeMap<u8, Vec<(u8, &str)>> = BTreeMap::new();
    for (c, braille) in signs(list) {
        if let Some(code) = crate::internal::code_of(c).filter(|&c| c > 0xff) {
            missing.entry((code >> 8) as u8).or_default().push((code as u8, braille));
        }
    }
    let state = chars.values().find_map(|(l, _)| l.split_once(" then ")).map_or("", |s| s.1);
    let mut out = source.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let mut last = nodes.len();
    for (first, list) in missing {
        let line = chars.get(&first).copied();
        let start = line.map_or(0, |l| l.1);
        let end = starts.iter().copied().find(|&s| s > start).unwrap_or(start);
        // The table's own rules for the codes with this first byte stay as they are.
        let own: HashSet<u8> = if start == 0 { HashSet::new() } else { nodes[start - 1..end - 1].iter().filter_map(|n| literal(n)).collect() };
        let list: Vec<_> = list.into_iter().filter(|(b, _)| !own.contains(b)).collect();
        if list.is_empty() {
            continue;
        }
        let head = last + 1;
        for (k, (b, braille)) in list.iter().enumerate() {
            let quoted = |s: String| s.replace('\\', "\\x5c").replace('"', "\\x22");
            let next = |n: usize| if k + 1 < list.len() { format!("next {n}") } else if start > 0 { format!("next {start}") } else { "end".to_string() };
            let two = indicated.filter(|_| braille.contains('~'));
            let after = last + 1 + if two.is_some() { 2 } else { 1 };
            if let Some(r) = two {
                // Outside grade 1 with the indicator; the second node is at the level the first one's sign led to.
                writeln!(out, "node {} \"\\x{b:02x}\" none result {r} consume 2 -> \"{}\" {}", last + 1, quoted(braille.replace('~', ";")), next(after)).unwrap();
                last += 1;
                writeln!(out, "node {} \"\" none result {plain} consume 2 -> \"{}\" level 1", last + 1, quoted(braille.replace('~', ""))).unwrap();
            } else {
                writeln!(out, "node {} \"\\x{b:02x}\" none result {plain} consume 2 -> \"{}\" {}", last + 1, quoted(braille.replace('~', "")), next(after)).unwrap();
            }
            last += 1;
        }
        match line {
            Some((l, _)) if start > 0 => out = out.replacen(l, &l.replacen(&format!(" rules {start}"), &format!(" rules {head}"), 1), 1),
            Some(_) => {}
            None => writeln!(out, "char \"\\x{first:02x}\" default \"*\" rules {head} then {state}").unwrap(),
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::TableSet;
    use std::path::Path;

    #[test]
    fn signs_without_rules_have_their_ueb() {
        let set = TableSet::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tables")).unwrap();
        let ueb = set.translator("enuncp").unwrap();
        let cases = [
            ("the set \u{211d} is", "! set @2;,r is"),
            ("x \u{2297} y", ";x ;$=[\"8 ;y"),
            ("a \u{2247} b", "a \"_9@: ;b"),
            ("20\u{2103}", "#bj^j,c"),
            ("\u{201e}no\u{201d}", "8no\u{1c}uoq~201c\u{1f}0"),
            ("I \u{2764} it", ",i @$<heavy black heart> x"),
            ("5 \u{212b} \u{c5}", "#e ,^$a ,^$a"),
            ("Henry \u{2167}, \u{2173}", ",h5ry ,,viii1 iv"),
            ("\u{25cf} one", "_$= \"o"),
            // The table's own signs stay as they were.
            ("a \u{2295} b \u{2264} c", "a ;$=[\"6 ;b _@< ;c"),
        ];
        for (text, braille) in cases {
            assert_eq!(ueb.translate(text).unwrap(), braille, "{text}");
        }
        assert_eq!(ueb.translate("a \u{27e8}x\u{27e9}").unwrap(), "a @<x@>");
        let nemeth = set.entries().iter().find(|e| e.table == "math-notation-nemeth-1972-math-mode-only-basic-forward").unwrap().rules.clone();
        let nemeth = set.translator(&nemeth).unwrap();
        for (text, braille) in [("\u{1c}fts~s\u{1f}x\u{1c}fte~s\u{1f}", "@;x"), ("a+\u{1c}fts~s\u{1f}L\u{1c}fte~s\u{1f}+b", "a+@;,l+b"), ("\u{1c}fts~s\u{1f}\u{3b1}\u{1c}fte~s\u{1f}", "@.a"), ("\u{1c}fts~b\u{1f}x\u{1c}fte~b\u{1f}", "_;x"), ("\u{2131}", "@;,f"), ("\u{212d}", "_,c"), ("\u{2ab0}", "..1:"), ("\u{211d}", ",_;,r")] {
            assert_eq!(nemeth.translate(text).unwrap().trim(), braille, "{text}");
        }
        // No sign of the list comes out as the bytes of its code any more.
        for (c, braille) in signs(LIST) {
            let out = ueb.translate(&format!("a {c} a")).unwrap();
            let expected = braille.replace('~', ";");
            assert_eq!(out.trim_start_matches("a").trim_end_matches("a").trim(), expected.trim(), "{c} {:04x}", c as u32);
        }
        // A table that is not UEB is read as it is.
        let french = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tables/english-moon-basic-forward.bmt")).unwrap();
        assert!(matches!(added(&french), Cow::Borrowed(_)));
    }
}
