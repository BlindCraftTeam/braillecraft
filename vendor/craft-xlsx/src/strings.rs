//! String items (`CT_Rst`, ECMA-376 Part 1, 18.4): shared strings, inline strings and comment
//! text, with the `_xHHHH_` escapes of `ST_Xstring` (22.9.2.19).

use std::sync::Arc;

use craft_xml::El;

use crate::styles::Font;

/// A formatted run of a string item (`<r>`).
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub text: String,
    /// `<rPr>`, `None` when the run has none.
    pub font: Option<Font>,
}

/// A phonetic reading over part of a string's text (`<rPh>`, 18.4.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneticRun {
    /// Offsets into the base text in UTF-16 code units, `start < end`, both within the text.
    pub start: u32,
    pub end: u32,
    pub text: String,
}

/// `<phoneticPr>` (18.4.7). `kind` and `alignment` are kept only when they are values the
/// schema defines (`ST_PhoneticType`, `ST_PhoneticAlignment`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PhoneticProps {
    pub font_id: u32,
    pub kind: Option<String>,
    pub alignment: Option<String>,
}

const KINDS: &[&str] = &["halfwidthKatakana", "fullwidthKatakana", "Hiragana", "noConversion"];
const ALIGNMENTS: &[&str] = &["noControl", "left", "center", "distributed"];

/// `<t>`, with `xml:space="preserve"` when the text has edge whitespace or a line break, and
/// the text in `_xHHHH_` form ([`encode_xstring`]).
pub fn t_el(text: &str) -> El {
    t_el_with_tail(text, &[])
}

fn t_el_with_tail(text: &str, following: &[TextRun]) -> El {
    let t = El::new("t");
    let ws = [' ', '\t', '\n', '\r'];
    let t = if text.starts_with(ws) || text.ends_with(ws) || text.contains('\n') { t.with_attr("xml:space", "preserve") } else { t };
    if text.is_empty() { t } else { t.with_text(encode_xstring_with_tail(text, following, needs_escape)) }
}

/// One string item: a shared string (`<si>`), an inline string (`<is>`) or comment text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StringItem {
    /// The whole text, runs joined, phonetic readings left out.
    pub text: Arc<str>,
    /// The formatted runs, empty for a plain string.
    pub runs: Vec<TextRun>,
    pub phonetic_runs: Vec<PhoneticRun>,
    pub phonetic: Option<PhoneticProps>,
    /// `<rPh>` elements that were dropped: no offsets, `sb >= eb`, past the end of the text, or
    /// no reading.
    pub dropped_phonetic_runs: usize,
}

impl StringItem {
    pub(crate) fn read(e: &El) -> StringItem {
        let text = rich_text(e);
        let runs = e
            .children("r")
            .map(|r| TextRun { text: decode_xstring(&r.children("t").map(|t| t.text()).collect::<String>()), font: r.child("rPr").map(Font::read) })
            .collect();
        // The length in UTF-16 code units: the widest reading of "the total length of the base
        // text", so a run is only dropped when it cannot refer to the text at all.
        let len = u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX);
        let mut phonetic_runs = Vec::new();
        let mut seen = 0usize;
        for r in e.children("rPh") {
            seen += 1;
            let (Some(sb), Some(eb)) = (r.attr_u32("sb"), r.attr_u32("eb")) else { continue };
            let (start, end) = (sb.min(len), eb.min(len));
            let reading = r.child("t").map(|t| decode_xstring(&t.text())).unwrap_or_default();
            if start < end && !reading.is_empty() {
                phonetic_runs.push(PhoneticRun { start, end, text: reading });
            }
        }
        let phonetic = e.child("phoneticPr").map(|p| PhoneticProps {
            font_id: p.attr_u32("fontId").unwrap_or(0),
            kind: p.attr("type").map(str::trim).filter(|v| KINDS.contains(v)).map(str::to_string),
            alignment: p.attr("alignment").map(str::trim).filter(|v| ALIGNMENTS.contains(v)).map(str::to_string),
        });
        StringItem { dropped_phonetic_runs: seen - phonetic_runs.len(), text: Arc::from(text), runs, phonetic_runs, phonetic }
    }
}

impl StringItem {
    /// The item as `<name>`: `si` in the shared strings, `is` in a cell, `text` in a comment.
    /// The formatted runs when there are any, else the text; then the phonetic runs and
    /// properties, checked again as the reader checks them (a run inside the text with a
    /// reading, a kind and alignment the schema defines), so what is written is valid.
    pub fn to_el(&self, name: &str) -> El {
        let mut e = El::new(name);
        if self.runs.is_empty() {
            e.push(t_el(&self.text));
        }
        // A real escape can span runs: rich_text decoded it, but the individual runs still
        // contain its spelling. Don't shield it as literal when the stored text disagrees.
        let literal_runs = self.text.is_empty() || self.runs.iter().flat_map(|r| r.text.bytes()).eq(self.text.bytes());
        let mut runs = self.runs.iter();
        while let Some(r) = runs.next() {
            let mut run = El::new("r");
            if let Some(f) = &r.font {
                run.push(f.to_el("rPr", true));
            }
            run.push(t_el_with_tail(&r.text, if literal_runs { runs.as_slice() } else { &[] }));
            e.push(run);
        }
        if !literal_runs && self.runs.iter().any(|r| r.text.contains('\r')) && rich_text(&e) != self.text.as_ref() {
            // A split escape can already own the underscore we'd shield before a CR. Let the
            // XML writer spell CR as &#13; instead, but only if that restores the joined text.
            let mut alternative = e.clone();
            for (run, r) in alternative.elements_mut().zip(&self.runs) {
                if r.text.contains('\r')
                    && let Some(t) = run.child_mut("t")
                {
                    let encoded = encode_xstring_with_tail(&r.text, &[], |c| c != '\r' && needs_escape(c));
                    t.children = vec![encoded.into()];
                }
            }
            if rich_text(&alternative) == self.text.as_ref() {
                e = alternative;
            }
        }
        let len = u32::try_from(self.text.encode_utf16().count()).unwrap_or(u32::MAX);
        for r in &self.phonetic_runs {
            let (start, end) = (r.start.min(len), r.end.min(len));
            if start < end && !r.text.is_empty() {
                e.push(El::new("rPh").with_attr("sb", start).with_attr("eb", end).with_child(t_el(&r.text)));
            }
        }
        if let Some(p) = &self.phonetic {
            let mut pr = El::new("phoneticPr").with_attr("fontId", p.font_id);
            if let Some(k) = p.kind.as_deref().filter(|k| KINDS.contains(k)) {
                pr.set_attr("type", k);
            }
            if let Some(a) = p.alignment.as_deref().filter(|a| ALIGNMENTS.contains(a)) {
                pr.set_attr("alignment", a);
            }
            e.push(pr);
        }
        e
    }

    /// A plain string.
    pub fn plain(text: &str) -> StringItem {
        StringItem { text: Arc::from(text), ..StringItem::default() }
    }
}

/// The text of a string item: `<t>` and the `<t>` of each `<r>`, in order, with `_xHHHH_`
/// escapes decoded. Phonetic runs are not part of the text.
pub fn rich_text(e: &El) -> String {
    let mut s = String::new();
    for c in e.elements() {
        match c.name.as_str() {
            "t" => s.push_str(&c.text()),
            "r" => c.children("t").for_each(|t| s.push_str(&t.text())),
            _ => {}
        }
    }
    decode_xstring(&s)
}

/// The character following `_x` and four hexadecimal digits, if any.
fn after_escape_prefix(chars: &[char], i: usize) -> Option<char> {
    let ['_', 'x', hex @ .., next] = chars.get(i..i + 7)? else { return None };
    hex.iter().all(char::is_ascii_hexdigit).then_some(*next)
}

fn is_escape(chars: &[char], i: usize) -> bool {
    after_escape_prefix(chars, i) == Some('_')
}

fn needs_escape(c: char) -> bool {
    !craft_xml::is_xml_char(c) || (c.is_control() && !matches!(c, '\t' | '\n'))
}

fn escape_unit(chars: &[char], i: usize) -> Option<u32> {
    let hex: String = chars.get(i + 2..i + 6)?.iter().collect();
    u32::from_str_radix(&hex, 16).ok()
}

/// Text for a `<t>` or `<v>`: characters XML cannot carry and control characters other than tab
/// and line feed become `_xHHHH_`, and a literal `_xHHHH_` is protected with `_x005F_`. The
/// result still needs XML escaping.
pub fn encode_xstring(s: &str) -> String {
    encode_xstring_with_tail(s, &[], needs_escape)
}

fn encode_xstring_with_tail(s: &str, following: &[TextRun], needs_escape: impl Fn(char) -> bool) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    // Look ahead to the end of a possible `_xHHHH_`, but emit only this run's characters.
    if !following.is_empty() && chars.iter().rev().take(6).any(|&c| c == '_') {
        chars.extend(following.iter().flat_map(|r| r.text.chars()).take(6));
    }
    let mut o = String::with_capacity(s.len());
    for (i, &c) in chars.iter().take(len).enumerate() {
        // An escape such as `_x000D_` for CR supplies the closing `_` of a preceding literal `_xHHHH`.
        if after_escape_prefix(&chars, i).is_some_and(|next| next == '_' || needs_escape(next)) {
            o.push_str("_x005F_");
        } else if needs_escape(c) {
            o.push_str(&format!("_x{:04X}_", c as u32 & 0xFFFF));
        } else {
            o.push(c);
        }
    }
    o
}

/// The inverse of [`encode_xstring`]. Two escapes that form a UTF-16 surrogate pair are one
/// character; an escape that is no character on its own stays as written.
pub fn decode_xstring(s: &str) -> String {
    if !s.contains("_x") {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if is_escape(&chars, i) {
            let unit = escape_unit(&chars, i);
            if let Some(ch) = unit.and_then(char::from_u32) {
                o.push(ch);
                i += 7;
                continue;
            }
            let pair = unit.filter(|h| (0xD800..=0xDBFF).contains(h) && is_escape(&chars, i + 7)).and_then(|high| {
                let low = escape_unit(&chars, i + 7).filter(|l| (0xDC00..=0xDFFF).contains(l))?;
                char::from_u32(0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00))
            });
            if let Some(ch) = pair {
                o.push(ch);
                i += 14;
                continue;
            }
        }
        o.push(c);
        i += 1;
    }
    o
}
