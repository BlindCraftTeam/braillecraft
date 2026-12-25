//! The language of the menus, dialogs and messages. The program's own texts are English, and each is also the name it
//! is looked up by in the catalog of the language in use: a gettext .po file, `tables/ui/<language>.po` (written by
//! contributors; docs/interface-languages.md). A text the catalog does not have stays English.
//!
//! `tr!("Unable to open file: {name}", name)` looks a text up and puts the values in; `tr(text)` looks up a text that
//! is only known as the program runs; `mark!("...")` marks a constant for the catalog, which is looked up where it is
//! shown. tools/ui/make_catalog.py collects the texts of all three.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

/// A catalog: the language's texts by the English ones.
#[derive(Default, Debug)]
pub struct Catalog {
    texts: HashMap<String, String>,
    /// The file's header fields (Language, X-Native-Name, X-English-Name and the others).
    header: HashMap<String, String>,
}

/// A language the menus and dialogs can be shown in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiLanguage {
    /// Its tag, the catalog's file name: "de", "pt-BR"; "en" for the program's own texts.
    pub id: String,
    /// Its name in itself and in English.
    pub native: String,
    pub english: String,
}

pub const ENGLISH: &str = "en";

static IN_USE: RwLock<Option<Arc<Catalog>>> = RwLock::new(None);

impl Catalog {
    /// Reads a .po file: msgid and msgstr with their continued lines. Left out are entries marked fuzzy (a guess a
    /// translator has not looked at), without a translation, with plural forms, or whose placeholders are not those
    /// of the English text.
    pub fn parse(po: &str) -> Catalog {
        let mut c = Catalog::default();
        let (mut id, mut text) = (String::new(), String::new());
        let (mut fuzzy, mut skip) = (false, false);
        // Which text a line with only a string goes on: none, the English, the translation.
        let mut into = 0;
        let mut keep = |id: &mut String, text: &mut String, left_out: bool| {
            let (id, text) = (std::mem::take(id), std::mem::take(text));
            if id.is_empty() {
                for (k, v) in text.lines().filter_map(|l| l.split_once(':')) {
                    c.header.insert(k.trim().to_string(), v.trim().to_string());
                }
            } else if !left_out && !text.is_empty() && placeholders(&id) == placeholders(&text) {
                c.texts.insert(id, text);
            }
        };
        for line in po.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.starts_with("#~") {
                continue;
            }
            if line.starts_with('#') || line.is_empty() {
                if into == 2 {
                    keep(&mut id, &mut text, fuzzy || skip);
                    (fuzzy, skip, into) = (false, false, 0);
                }
                fuzzy |= line.starts_with("#,") && line.contains("fuzzy");
            } else if let Some(s) = line.strip_prefix("msgid ") {
                if into == 2 {
                    keep(&mut id, &mut text, fuzzy || skip);
                    (fuzzy, skip) = (false, false);
                }
                id = unquote(s);
                into = 1;
            } else if let Some(s) = line.strip_prefix("msgstr ") {
                text = unquote(s);
                into = 2;
            } else if line.starts_with('"') {
                match into {
                    1 => id.push_str(&unquote(line)),
                    2 => text.push_str(&unquote(line)),
                    _ => {}
                }
            } else {
                // msgid_plural, msgstr[n], msgctxt: BrailleCraft's own catalogs have none.
                skip |= !line.starts_with("msgctxt");
                into = if skip { 2 } else { 0 };
            }
        }
        keep(&mut id, &mut text, fuzzy || skip);
        c
    }

    /// The catalog's text for an English one.
    pub fn text(&self, english: &str) -> Option<&str> {
        self.texts.get(english).map(String::as_str)
    }

    pub fn texts(&self) -> &HashMap<String, String> {
        &self.texts
    }

    /// What the catalog says it is: its language, its name in itself and in English.
    pub fn language(&self, id: &str) -> UiLanguage {
        let field = |k: &str| self.header.get(k).filter(|v| !v.is_empty()).cloned();
        let english = field("X-English-Name").unwrap_or_else(|| id.to_string());
        UiLanguage { id: id.to_string(), native: field("X-Native-Name").unwrap_or_else(|| english.clone()), english }
    }

    /// `other`'s texts where this one has none (pt for pt-BR).
    fn with_base(mut self, other: Catalog) -> Catalog {
        for (k, v) in other.texts {
            self.texts.entry(k).or_insert(v);
        }
        self
    }
}

/// A quoted string of a .po file.
fn unquote(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix('"').unwrap_or(s);
    let s = s.strip_suffix('"').unwrap_or(s);
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

/// The places in a text where a value goes: {name}, {} and %d, in alphabetical order.
fn placeholders(s: &str) -> Vec<&str> {
    let mut out: Vec<&str> = s.match_indices("%d").chain(s.match_indices("%s")).map(|(_, m)| m).collect();
    let mut rest = s;
    while let Some(a) = rest.find('{') {
        let Some(len) = rest[a..].find('}') else { break };
        let p = &rest[a..=a + len];
        if p[1..p.len() - 1].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.push(p);
        }
        rest = &rest[a + 1..];
    }
    out.sort_unstable();
    out
}

/// The languages of a tables/ui folder: English, and each .po file, by their English names.
pub fn languages(folder: &Path) -> Vec<UiLanguage> {
    let mut out: Vec<UiLanguage> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()? != "po" {
                return None;
            }
            let id = path.file_stem()?.to_str()?.to_string();
            Some(Catalog::parse(&std::fs::read_to_string(&path).ok()?).language(&id))
        })
        .filter(|l| l.id != ENGLISH)
        .collect();
    out.push(english());
    out.sort_by(|a, b| a.english.cmp(&b.english));
    out
}

pub fn english() -> UiLanguage {
    UiLanguage { id: ENGLISH.into(), native: "English".into(), english: "English".into() }
}

/// The language to use: the one set, when there is a catalog of it; else the first of `system` (tags such as "de_AT" or
/// "pt-BR") there is one of, whole or without its region; else English.
pub fn choose<'a>(set: &str, system: impl IntoIterator<Item = &'a str>, there: &[UiLanguage]) -> String {
    let find = |tag: &str| {
        let tag = tag.split('.').next().unwrap_or(tag).replace('_', "-");
        let base = tag.split('-').next().unwrap_or(&tag).to_string();
        [tag, base].iter().find_map(|t| there.iter().find(|l| l.id.eq_ignore_ascii_case(t)).map(|l| l.id.clone()))
    };
    if !set.is_empty() {
        if let Some(id) = there.iter().find(|l| l.id.eq_ignore_ascii_case(set)) {
            return id.id.clone();
        }
    }
    system.into_iter().filter(|t| !t.is_empty()).find_map(find).unwrap_or_else(|| ENGLISH.to_string())
}

/// How a language stands in the list of Global, Internationalization: its name in the language in use, and its own name
/// after it when that is another.
pub fn shown_name(l: &UiLanguage) -> String {
    let name = tr(&l.english);
    if name == l.native { name } else { format!("{name} ({})", l.native) }
}

/// Uses the catalog of `id` in `folder`, with that of its base language beneath it. English, or a language without a
/// catalog, uses the program's own texts.
pub fn set_language(folder: &Path, id: &str) {
    let read = |id: &str| std::fs::read_to_string(folder.join(format!("{id}.po"))).unwrap_or_default();
    if id == ENGLISH {
        return use_catalog(None);
    }
    set_catalogs(&id.split_once('-').map(|(b, _)| read(b)).unwrap_or_default(), &read(id));
}

/// Uses the catalog `text` (a .po file's text), with that of its base language, `base`, beneath it; an empty one is not
/// there. Without either, the program's own texts.
pub fn set_catalogs(base: &str, text: &str) {
    let read = |t: &str| (!t.trim().is_empty()).then(|| Catalog::parse(t));
    use_catalog(match (read(text), read(base)) {
        (Some(c), Some(b)) => Some(c.with_base(b)),
        (c, b) => c.or(b),
    });
}

/// Every text of the language in use with the English one it stands for; none for English.
pub fn all_texts() -> Vec<(String, String)> {
    in_use().map(|c| c.texts.iter().map(|(e, t)| (e.clone(), t.clone())).collect()).unwrap_or_default()
}

/// Uses this catalog; none for English.
pub fn use_catalog(catalog: Option<Catalog>) {
    if let Ok(mut c) = IN_USE.write() {
        *c = catalog.map(Arc::new);
    }
}

/// Whether a catalog is in use: the language is not English.
pub fn is_translated() -> bool {
    in_use().is_some()
}

fn in_use() -> Option<Arc<Catalog>> {
    IN_USE.read().ok().and_then(|c| c.clone())
}

/// The text in the language in use, or itself.
pub fn tr(english: &str) -> String {
    match in_use() {
        Some(c) => c.text(english).unwrap_or(english).to_string(),
        None => english.to_string(),
    }
}

/// The text of a menu item or file type whose end is not for translating: from `cut` on (a tab before the shortcut, a
/// " (*." before the file endings) it is kept as it is.
pub fn tr_before(english: &str, cut: &str) -> String {
    match english.find(cut) {
        Some(at) => tr(&english[..at]) + &english[at..],
        None => tr(english),
    }
}

/// The file types of a file dialog, "Name (*.a)|*.a|Name (*.b; *.c)|*.b;*.c", with their names in the language in use.
pub fn tr_file_types(types: &str) -> String {
    let parts: Vec<String> = types.split('|').enumerate().map(|(i, p)| if i % 2 == 0 { tr_before(p, " (*") } else { p.to_string() }).collect();
    parts.join("|")
}

/// A dialog resource (XRC) with its titles, labels and list items in the language in use.
pub fn tr_xrc(xrc: &str) -> String {
    in_use().map_or_else(|| xrc.to_string(), |c| xrc_in(&c, xrc))
}

fn xrc_in(catalog: &Catalog, xrc: &str) -> String {
    let mut out = String::with_capacity(xrc.len() + xrc.len() / 8);
    let mut rest = xrc;
    while let Some((at, tag)) = ["<title>", "<label>", "<item>"].iter().filter_map(|t| rest.find(t).map(|a| (a + t.len(), *t))).min() {
        let Some(len) = rest[at..].find('<') else { break };
        out.push_str(&rest[..at]);
        let english = &rest[at..at + len];
        // An item holding other elements is not a text.
        match catalog.text(&from_xrc(english)).filter(|_| rest[at + len..].starts_with(&tag.replace('<', "</"))) {
            Some(t) => out.push_str(&to_xrc(t)),
            None => out.push_str(english),
        }
        rest = &rest[at + len..];
    }
    out + rest
}

/// A text of an XRC file: XML's entities, and \\n for a line end. BrailleCraft's files write the mnemonic as "&" and have
/// no "_", which is XRC's own mark for it.
fn from_xrc(s: &str) -> String {
    let s = s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
    s.replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")
}

fn to_xrc(s: &str) -> String {
    let s = s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('_', "__");
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The text with its values put in: each {name} by its name, each {} by the next value whose name the text does not have.
pub fn fill(text: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut unnamed = values.iter().filter(|(n, _)| n.is_empty() || !text.contains(&format!("{{{n}}}")));
    let mut rest = text;
    while let Some(a) = rest.find('{') {
        out.push_str(&rest[..a]);
        rest = &rest[a..];
        let Some(end) = rest.find('}') else { break };
        let name = &rest[1..end];
        let value = if name.is_empty() { unnamed.next() } else { values.iter().find(|(n, _)| *n == name) };
        match value {
            Some((_, v)) => {
                use std::fmt::Write;
                let _ = write!(out, "{v}");
                rest = &rest[end + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A text of the interface in the language in use, with values: `tr!("Page {page} of {of}", page, of = pages.len())`,
/// `tr!("Unable to open file: {}", path)`.
#[macro_export]
macro_rules! tr {
    ($text:literal $(,)?) => { $crate::ui_text::tr($text) };
    ($text:literal, $($values:tt)+) => {
        $crate::ui_text::fill(&$crate::ui_text::tr($text), &$crate::ui_values!([] $($values)+,))
    };
}

/// tr!'s values: `name`, `name = value`, or any other expression for a {}.
#[doc(hidden)]
#[macro_export]
macro_rules! ui_values {
    ([$($out:tt)*] $(,)?) => { [$($out)*] };
    ([$($out:tt)*] $name:ident = $value:expr, $($rest:tt)*) => {
        $crate::ui_values!([$($out)* (stringify!($name), &$value as &dyn std::fmt::Display),] $($rest)*)
    };
    ([$($out:tt)*] $name:ident, $($rest:tt)*) => {
        $crate::ui_values!([$($out)* (stringify!($name), &$name as &dyn std::fmt::Display),] $($rest)*)
    };
    ([$($out:tt)*] $value:expr, $($rest:tt)*) => {
        $crate::ui_values!([$($out)* ("", &$value as &dyn std::fmt::Display),] $($rest)*)
    };
}

/// A constant text of the interface, for the catalog; it is looked up where it is shown.
#[macro_export]
macro_rules! mark {
    ($text:literal) => {
        $text
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE: &str = r#"
# a comment
msgid ""
msgstr ""
"Language: de\n"
"X-Native-Name: Deutsch\n"
"X-English-Name: German\n"

#: commands.rs
msgid "&Open...\n"
"more"
msgstr "Ö&ffnen...\n"
"mehr"
msgid "Page {page} of {of}"
msgstr "Von {of} Seiten Seite {page}"

#, fuzzy
msgid "Save"
msgstr "Rettung"

msgid "Close"
msgstr ""

msgid "Lost {name}"
msgstr "Verloren"

#~ msgid "Old"
#~ msgstr "Alt"

msgid "one file"
msgid_plural "{n} files"
msgstr[0] "a"
msgstr[1] "b"

msgid "Say \"%d\"\t"
msgstr "Sag \"%d\"\t"
"#;

    #[test]
    fn a_catalog_is_read() {
        let c = Catalog::parse(DE);
        assert_eq!(c.language("de"), UiLanguage { id: "de".into(), native: "Deutsch".into(), english: "German".into() });
        assert_eq!(c.text("&Open...\nmore"), Some("Ö&ffnen...\nmehr"));
        assert_eq!(c.text("Say \"%d\"\t"), Some("Sag \"%d\"\t"));
        for left_out in ["Save", "Close", "Lost {name}", "Old", "one file"] {
            assert_eq!(c.text(left_out), None, "{left_out}");
        }
        assert_eq!(c.texts().len(), 3);
    }

    #[test]
    fn dialogs_are_translated() {
        let c = Catalog::parse(
            r#"
msgid "&Find"
msgstr "&Suchen"

msgid "A & B"
msgstr "B < A"

msgid "Two\nlines"
msgstr "Zwei\nZeilen"
"#,
        );
        assert_eq!(
            xrc_in(&c, r"<title>&amp;Find</title><label>A &amp; B</label><item>Other</item><label>Two\nlines</label><label><b/></label>"),
            r"<title>&amp;Suchen</title><label>B &lt; A</label><item>Other</item><label>Zwei\nZeilen</label><label><b/></label>"
        );
    }

    #[test]
    fn values_go_in_by_name_and_in_order() {
        let (page, name) = (3, "a {b}");
        assert_eq!(fill("Von {of} Seiten Seite {page}", &crate::ui_values!([] page, of = 9,)), "Von 9 Seiten Seite 3");
        assert_eq!(tr!("{}: {name} {} {none} {", "x".to_string() + "y", name, 4), "xy: a {b} 4 {none} {");
        assert_eq!(tr!("{}: {name} {}", page, name, page), "3: a {b} 3");
        assert_eq!(tr!("plain {}"), "plain {}");
    }

    #[test]
    fn the_language_is_the_one_set_or_the_systems() {
        let there: Vec<UiLanguage> =
            ["en", "de", "pt", "pt-BR"].map(|i| UiLanguage { id: i.into(), native: i.into(), english: i.into() }).into();
        let pick = |set: &str, system: &[&str]| choose(set, system.iter().copied(), &there);
        assert_eq!(pick("", &["de_AT.UTF-8"]), "de");
        assert_eq!(pick("", &["pt_BR"]), "pt-BR");
        assert_eq!(pick("", &["pt-PT", "de"]), "pt");
        assert_eq!(pick("", &["xx", "de"]), "de");
        assert_eq!(pick("", &["xx"]), "en");
        assert_eq!(pick("en", &["de"]), "en");
        assert_eq!(pick("gone", &["de"]), "de");
    }
}
