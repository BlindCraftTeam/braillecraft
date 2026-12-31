//! What LaTeX itself writes and a file only names: the parts that stand in other files, and the numbers of chapters,
//! sections, theorems, formulas, figures, tables and sources, with the references to them.

use super::{after_space, argument, closing, command, decoded, find, is_notebook, option, plain, split_rows, text_of, verbatim, Expander, Lists, COUNTS};
use crate::web_page::Kind;
use std::collections::HashMap;

// ------------------------------------------------------------------------------------------- the parts in other files

/// Files inside files followed.
const MAX_FILES_DEEP: usize = 16;
/// The largest text the parts may come to, in characters.
const MAX_JOINED: usize = 1 << 25;

/// The file with the parts it reads from other files (\input, \include, \subfile, \import, and the bibliography made
/// for it, `stem`.bbl) in their places, and a message that names the parts that are not there. `part` gives the bytes
/// of a file by its name from the folder the document is in.
pub fn joined(bytes: &[u8], stem: &str, part: &dyn Fn(&str) -> Option<Vec<u8>>) -> (Vec<u8>, Option<String>) {
    let source = decoded(bytes);
    let reads = ["\\input", "\\include{", "\\subfile", "\\import", "\\subimport", "\\bibliography{"].iter().any(|w| source.contains(w));
    if !reads || is_notebook(bytes) {
        return (bytes.to_vec(), None);
    }
    let mut j = Joiner { stem, part, missing: Vec::new(), body: !source.contains("\\begin{document}") };
    let mut out = Vec::with_capacity(source.len());
    j.run(&source.chars().collect::<Vec<char>>(), "", 0, &mut out);
    let message = (!j.missing.is_empty()).then(|| crate::tr!("This LaTeX file takes parts from other files, and these were not found beside it: {names}.", names = j.missing.join(", ")));
    (out.into_iter().collect::<String>().into_bytes(), message)
}

/// The file `name` in the folder of the document at `path`, for `joined`: nothing outside that folder is read.
pub fn beside(path: &std::path::Path, name: &str) -> Option<Vec<u8>> {
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")).canonicalize().ok()?;
    let file = folder.join(name).canonicalize().ok()?;
    if !file.starts_with(&folder) || !file.is_file() {
        return None;
    }
    std::fs::read(file).ok()
}

struct Joiner<'a> {
    stem: &'a str,
    part: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    missing: Vec<String>,
    /// The document's text has begun: before it, files of commands are named that no document brings along.
    body: bool,
}

impl Joiner<'_> {
    fn run(&mut self, c: &[char], folder: &str, depth: usize, out: &mut Vec<char>) {
        let mut i = 0;
        while i < c.len() {
            if c[i] == '%' {
                let end = c[i..].iter().position(|&ch| ch == '\n').map_or(c.len(), |k| i + k);
                out.extend_from_slice(&c[i..end]);
                i = end;
                continue;
            }
            if c[i] != '\\' {
                out.push(c[i]);
                i += 1;
                continue;
            }
            let (word, after) = command(c, i);
            if let Some(e) = verbatim(c, &word, after) {
                out.extend_from_slice(&c[i..e]);
                i = e;
                continue;
            }
            let named = match word.as_str() {
                "endinput" if depth > 0 => return,
                "begin" => {
                    self.body |= argument(c, after).is_some_and(|(r, _)| text_of(c, r) == "document");
                    None
                }
                "input" | "include" | "subfile" | "subfileinclude" => {
                    let start = after_space(c, after);
                    if c.get(start) == Some(&'{') {
                        argument(c, start).map(|(r, e)| (folder.to_string(), text_of(c, r), e))
                    } else {
                        // \input name
                        let e = (start..c.len()).find(|&k| c[k].is_whitespace() || matches!(c[k], '\\' | '%' | '}')).unwrap_or(c.len());
                        Some((folder.to_string(), text_of(c, start..e), e)).filter(|n| !n.1.is_empty() && start > after)
                    }
                }
                "import" | "subimport" => argument(c, after).and_then(|(d, e)| {
                    let (r, e) = argument(c, e)?;
                    let dir = text_of(c, d);
                    let dir = format!("{}{}/", if word == "subimport" { folder } else { "" }, dir.trim().trim_end_matches('/'));
                    Some((dir, text_of(c, r), e))
                }),
                "bibliography" => {
                    if let (Some((_, e)), Some(text)) = (argument(c, after), (self.part)(&format!("{}.bbl", self.stem))) {
                        out.push('\n');
                        out.extend(decoded(&text).chars());
                        i = e;
                        continue;
                    }
                    None
                }
                _ => None,
            };
            // A name made of a command's arguments is no file's.
            let Some((folder, name, e)) = named.filter(|n| !n.1.contains(['#', '\\'])) else {
                out.extend_from_slice(&c[i..after]);
                i = after;
                continue;
            };
            let name = name.trim().trim_matches('"').trim_start_matches("./").to_string();
            let path = format!("{folder}{name}");
            let found = if depth < MAX_FILES_DEEP && out.len() < MAX_JOINED { [format!("{path}.tex"), path.clone()].iter().find_map(|p| (self.part)(p)) } else { None };
            match found {
                Some(bytes) => {
                    let text = decoded(&bytes);
                    // A part that can stand by itself: its document's text alone.
                    let text = text.split_once("\\begin{document}").map_or(text.as_str(), |(_, b)| b.split("\\end{document}").next().unwrap_or(b));
                    if word != "input" {
                        out.extend("\n\n".chars());
                    }
                    self.run(&text.chars().collect::<Vec<char>>(), &folder, depth + 1, out);
                    if word != "input" {
                        out.extend("\n\n".chars());
                    }
                }
                None if self.body && !self.missing.contains(&path) => self.missing.push(path),
                None => {}
            }
            i = e;
        }
    }
}

// -------------------------------------------------------------------------------------------------------- the numbers

/// The command `Expander` writes where a theorem's number goes: \bcstep{counter}{the theorem's name}.
pub(super) const STEP: &str = "bcstep";
/// The command it writes for a definition of \the…, \figurename or \tablename, which counts from there on:
/// \bcthe{name}{text}.
pub(super) const THE: &str = "bcthe";

/// What a label names.
#[derive(Debug, Clone, Default)]
struct Label {
    number: String,
    /// section, equation, figure, table, item, or a theorem's name.
    kind: String,
    title: String,
}

/// What stands where a reference was.
struct Asked {
    word: String,
    keys: Vec<String>,
    before: String,
    after: String,
}

/// A source of the bibliography.
struct Source {
    label: String,
    /// Its authors and year, where its label is made of them.
    names: Option<(String, String)>,
}

#[derive(Default)]
pub(super) struct Numbers {
    mark: String,
    values: HashMap<String, i64>,
    /// The counter that sets this one to nothing when it steps.
    resets: HashMap<String, String>,
    /// The counter whose number stands before this one's.
    within: HashMap<String, String>,
    /// \the… as the file defines it.
    forms: HashMap<String, Vec<char>>,
    /// The counter the appendix writes with letters.
    lettered: Option<&'static str>,
    chapters: bool,
    /// amsart and its like: a point after a section's number.
    points: bool,
    unnumbered_chapters: bool,
    depth: i64,
    language: usize,
    natbib: bool,
    numeric: bool,
    /// Sources are named by author and year.
    by_year: bool,
    /// The number the parts of a formula's group share.
    group: Option<String>,
    asked: Vec<Asked>,
    labels: HashMap<String, Label>,
    sources: HashMap<String, Source>,
}

/// The commands that name a label.
const REFS: &[&str] = &["ref", "eqref", "pageref", "autoref", "cref", "Cref", "nameref", "vref", "labelcref"];
/// The commands that name sources.
const CITES: &[&str] = &[
    "cite", "citep", "citet", "Citet", "Citep", "citealp", "citealt", "citeauthor", "citeyear", "citeyearpar", "parencite", "textcite", "autocite", "nocite",
];
/// The commands that head parts of a text, from the first level.
const HEADS: &[&str] = &["part", "chapter", "section", "subsection", "subsubsection", "paragraph", "subparagraph"];
/// The environments whose formulas have numbers, and whether each row has its own.
const NUMBERED: &[(&str, bool)] = &[("equation", false), ("multline", false), ("dmath", false), ("align", true), ("alignat", true), ("xalignat", true), ("gather", true), ("flalign", true), ("eqnarray", true)];

/// How babel names chapters, parts, figures, tables and appendices: English first.
const LANGUAGES: &[(&[&str], [&str; 5])] = &[
    (&["english", "american", "british", "UKenglish", "USenglish"], ["Chapter", "Part", "Figure", "Table", "Appendix"]),
    (&["german", "ngerman", "austrian", "naustrian"], ["Kapitel", "Teil", "Abbildung", "Tabelle", "Anhang"]),
    (&["french", "francais", "frenchb"], ["Chapitre", "Partie", "Figure", "Table", "Annexe"]),
    (&["spanish"], ["Capítulo", "Parte", "Figura", "Cuadro", "Apéndice"]),
    (&["italian"], ["Capitolo", "Parte", "Figura", "Tabella", "Appendice"]),
    (&["portuguese", "brazil", "brazilian", "portuges"], ["Capítulo", "Parte", "Figura", "Tabela", "Apêndice"]),
    (&["dutch"], ["Hoofdstuk", "Deel", "Figuur", "Tabel", "Bijlage"]),
];

/// What a \label names where it stands.
#[derive(Clone)]
enum Current {
    Named(Label),
    /// An item of a numbered list, which `Lists` counts.
    Item,
}

impl Numbers {
    pub(super) fn new(expander: &Expander, mark: &str) -> Self {
        let mut n = Numbers { mark: mark.to_string(), depth: 3, ..Default::default() };
        for (a, b) in [("subsection", "section"), ("subsubsection", "subsection"), ("paragraph", "subsubsection"), ("subparagraph", "paragraph")] {
            n.inside(a, b, true);
        }
        for (name, parent) in &expander.theorems {
            n.values.insert(name.clone(), 0);
            if let Some(p) = parent {
                n.inside(name, p, true);
            }
        }
        for name in HEADS.iter().chain(&["equation", "figure", "table"]) {
            n.values.insert(name.to_string(), 0);
        }
        n
    }

    fn inside(&mut self, name: &str, parent: &str, written: bool) {
        self.resets.insert(name.into(), parent.into());
        if written {
            self.within.insert(name.into(), parent.into());
        }
    }

    /// The source with a word for each reference, its headings, theorems, formulas, captions and sources numbered.
    pub(super) fn write(&mut self, c: &[char]) -> Vec<char> {
        let c = self.references(c);
        let mut out = Vec::with_capacity(c.len());
        self.run(&c, 0, &mut out);
        out
    }

    fn references(&mut self, c: &[char]) -> Vec<char> {
        let mut out = Vec::with_capacity(c.len());
        let mut i = 0;
        let mut labels = Vec::new();
        while i < c.len() {
            if c[i] != '\\' {
                out.push(c[i]);
                i += 1;
                continue;
            }
            let (word, after) = command(c, i);
            let next = verbatim(c, &word, after);
            let name = word.trim_end_matches('*');
            if next.is_none() && name == "bibitem" {
                labels.push(option(c, after).is_some_and(|(r, _)| names(&text_of(c, r)).is_some()));
            }
            if next.is_none() && (REFS.contains(&name) || CITES.contains(&name)) {
                let first = option(c, after).filter(|_| CITES.contains(&name));
                let second = first.as_ref().and_then(|(_, e)| option(c, *e));
                let e = second.as_ref().or(first.as_ref()).map_or(after, |(_, e)| *e);
                if let Some((r, e)) = argument(c, e) {
                    let text = |o: &Option<(std::ops::Range<usize>, usize)>| o.as_ref().map(|(r, _)| text_of(c, r.clone()).trim().to_string()).unwrap_or_default();
                    let (before, after) = if second.is_some() { (text(&first), text(&second)) } else { (String::new(), text(&first)) };
                    let keys = text_of(c, r).split(',').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();
                    if super::ends_in_command(out.iter().rev().copied()) {
                        out.push(' ');
                    }
                    out.extend(format!("{}{}r", self.mark, self.asked.len()).chars());
                    self.asked.push(Asked { word: name.to_string(), keys, before, after });
                    i = e;
                    continue;
                }
            }
            let e = next.unwrap_or(after);
            out.extend_from_slice(&c[i..e]);
            i = e;
        }
        self.by_year = !labels.is_empty() && labels.iter().all(|&l| l);
        out
    }

    fn step(&mut self, name: &str) {
        *self.values.entry(name.to_string()).or_default() += 1;
        let below: Vec<String> = self.resets.iter().filter(|(_, p)| *p == name).map(|(k, _)| k.clone()).collect();
        for k in below {
            self.values.insert(k, 0);
        }
    }

    fn value(&self, name: &str) -> i64 {
        self.values.get(name).copied().unwrap_or(0)
    }

    /// \the… of a counter.
    fn the(&mut self, name: &str, depth: usize) -> String {
        let n = self.value(name);
        if let (Some(group), "equation") = (&self.group, name) {
            return format!("{group}{}", Kind::Lower.number(n));
        }
        if depth > 8 {
            return n.to_string();
        }
        if let Some(form) = self.forms.get(name).cloned().filter(|_| self.lettered != Some(name)) {
            let mut out = Vec::new();
            self.run(&form, depth + 1, &mut out);
            return out.into_iter().collect::<String>().replace(['{', '}'], "").trim().to_string();
        }
        let own = match name {
            _ if self.lettered == Some(name) => Kind::Upper.number(n),
            "part" => Kind::UpperRoman.number(n),
            _ => n.to_string(),
        };
        match self.within.get(name).cloned() {
            // Before the first chapter its figures have their own number alone.
            Some(p) if p != "chapter" || self.value(&p) > 0 => format!("{}.{own}", self.the(&p, depth + 1)),
            _ => own,
        }
    }

    fn word(&self, n: usize) -> &'static str {
        LANGUAGES[self.language].1[n]
    }

    /// The name of a figure or a table, the file's own or the language's.
    fn caption_name(&mut self, kind: &str) -> String {
        let own = self.forms.get(&format!("{kind}name")).map(|f| plain(f));
        own.unwrap_or_else(|| self.word(if kind == "figure" { 2 } else { 3 }).to_string())
    }

    fn run(&mut self, c: &[char], depth: usize, out: &mut Vec<char>) {
        let mut current = Current::Named(Label::default());
        let mut open: Vec<(String, Current, Option<i64>)> = Vec::new();
        let mut i = 0;
        let put = |out: &mut Vec<char>, s: &str| out.extend(s.chars());
        while i < c.len() {
            if c[i] != '\\' {
                out.push(c[i]);
                i += 1;
                continue;
            }
            let (word, after) = command(c, i);
            if let Some(e) = verbatim(c, &word, after) {
                out.extend_from_slice(&c[i..e]);
                i = e;
                continue;
            }
            let group = |k: usize| argument(c, k).map(|(r, e)| (text_of(c, r).trim().to_string(), e));
            match word.as_str() {
                "documentclass" | "documentstyle" => {
                    let e = option(c, after).map_or(after, |(_, e)| e);
                    if let Some((class, _)) = group(e) {
                        self.chapters = ["book", "report", "memoir", "scrbook", "scrreprt", "amsbook", "svmono", "extbook", "extreport"].contains(&class.as_str());
                        self.points = matches!(class.as_str(), "amsart" | "amsproc");
                    }
                    if self.chapters {
                        self.depth = 2;
                        for name in ["section", "equation", "figure", "table"] {
                            self.inside(name, "chapter", true);
                        }
                    }
                    let options = option(c, after).map(|(r, _)| text_of(c, r)).unwrap_or_default();
                    self.speak(&options);
                }
                "usepackage" | "RequirePackage" | "PassOptionsToPackage" => {
                    let (options, e) = match (word.as_str(), option(c, after)) {
                        ("PassOptionsToPackage", _) => group(after).unwrap_or_default(),
                        (_, Some((r, e))) => (text_of(c, r), e),
                        _ => (String::new(), after),
                    };
                    let packages = group(e).map(|(p, _)| p).unwrap_or_default();
                    for p in packages.split(',').map(str::trim) {
                        if p == "natbib" {
                            self.natbib = true;
                            self.numeric |= options.split(',').any(|o| matches!(o.trim(), "numbers" | "super"));
                        }
                        if p == "babel" {
                            self.speak(&options);
                        }
                    }
                }
                "setcitestyle" => self.numeric |= group(after).is_some_and(|(o, _)| o.contains("numbers") || o.contains("super")),
                THE => {
                    if let Some((name, e)) = argument(c, after) {
                        if let Some((form, e)) = argument(c, e) {
                            let name = text_of(c, name);
                            self.forms.insert(name.strip_prefix("the").map_or(name.clone(), str::to_string), c[form].to_vec());
                            i = e;
                            continue;
                        }
                    }
                }
                "frontmatter" | "backmatter" => self.unnumbered_chapters = true,
                "mainmatter" => self.unnumbered_chapters = false,
                "appendix" => {
                    let top = if self.chapters { "chapter" } else { "section" };
                    self.values.insert(top.into(), 0);
                    self.lettered = Some(top);
                    i = after;
                    continue;
                }
                "newcounter" => {
                    if let Some((name, e)) = group(after) {
                        self.values.insert(name.clone(), 0);
                        i = e;
                        if let Some((r, e)) = option(c, e) {
                            self.inside(&name, text_of(c, r).trim(), false);
                            i = e;
                        }
                        continue;
                    }
                }
                "numberwithin" | "counterwithin" | "counterwithin*" | "counterwithout" | "counterwithout*" => {
                    if let Some(((name, (parent, e)), _)) = group(after).and_then(|(a, e)| Some(((a, group(e)?), ()))) {
                        if word.starts_with("counterwithout") {
                            self.resets.remove(&name);
                            self.within.remove(&name);
                        } else {
                            self.inside(&name, &parent, !word.ends_with('*'));
                        }
                        i = e;
                        continue;
                    }
                }
                "setcounter" | "addtocounter" | "stepcounter" | "refstepcounter" => {
                    // The lists' own counters are for `Lists`.
                    if let Some((name, e)) = group(after).filter(|(n, _)| !n.starts_with("enum")) {
                        if word.ends_with("stepcounter") {
                            self.step(&name);
                            if word.starts_with("ref") {
                                current = Current::Named(Label { number: self.the(&name, depth), ..Default::default() });
                            }
                            i = e;
                            continue;
                        }
                        if let Some((given, e)) = group(e) {
                            let number = given.strip_prefix("\\value{").map_or_else(|| given.parse().ok(), |n| Some(self.value(n.trim_end_matches('}'))));
                            if let Some(n) = number {
                                match name.as_str() {
                                    "secnumdepth" => self.depth = n,
                                    _ if word == "addtocounter" => *self.values.entry(name).or_default() += n,
                                    _ => {
                                        self.values.insert(name, n);
                                    }
                                }
                            }
                            i = e;
                            continue;
                        }
                    }
                }
                "arabic" | "roman" | "Roman" | "alph" | "Alph" => {
                    if let Some((name, e)) = group(after).filter(|(n, _)| self.values.contains_key(n)) {
                        let kind = match word.as_str() {
                            "arabic" => Kind::Decimal,
                            "roman" => Kind::LowerRoman,
                            "Roman" => Kind::UpperRoman,
                            "alph" => Kind::Lower,
                            _ => Kind::Upper,
                        };
                        put(out, &kind.number(self.value(&name)));
                        i = e;
                        continue;
                    }
                }
                STEP => {
                    if let Some(((name, (title, e)), _)) = group(after).and_then(|(a, e)| Some(((a, group(e)?), ()))) {
                        self.step(&name);
                        let number = self.the(&name, depth);
                        put(out, &number);
                        current = Current::Named(Label { number, kind: title, title: String::new() });
                        i = e;
                        continue;
                    }
                }
                "label" => {
                    if let (Current::Named(l), Some((name, e))) = (&current, group(after)) {
                        self.labels.insert(name, l.clone());
                        i = e;
                        continue;
                    }
                }
                "item" => {
                    if open.iter().rev().find(|o| o.0.ends_with("list") || COUNTS.contains(&o.0.as_str()) || matches!(o.0.as_str(), "itemize" | "description")).is_some_and(|o| COUNTS.contains(&o.0.as_str())) {
                        current = Current::Item;
                    }
                }
                "bibitem" => {
                    let given = option(c, after);
                    if let Some((key, e)) = group(given.as_ref().map_or(after, |(_, e)| *e)) {
                        let own = given.map(|(r, _)| text_of(c, r));
                        let names = own.as_deref().and_then(names).filter(|_| self.natbib || self.by_year);
                        let label = match own.filter(|_| names.is_none()) {
                            Some(own) => plain(&own.chars().collect::<Vec<char>>()).trim().to_string(),
                            None => {
                                self.step("bibitem");
                                self.value("bibitem").to_string()
                            }
                        };
                        // Sources named by author and year have no label in the list.
                        if self.by_year && !self.numeric {
                            put(out, "\n\n");
                        } else {
                            put(out, &format!("\\bibitem[{label}]{{{key}}}"));
                        }
                        self.sources.insert(key, Source { label, names });
                        i = e;
                        continue;
                    }
                }
                "caption" | "captionof" => {
                    let float = open.iter().rev().find_map(|o| float(&o.0)).map(|k| (k, after));
                    let float = if word == "captionof" { group(after).and_then(|(k, e)| Some((float_kind(&k)?, e))) } else { float };
                    if let Some((kind, e)) = float {
                        let e = after_space(c, option(c, e).map_or(e, |(_, e)| e));
                        if c.get(e) == Some(&'{') {
                            self.step(kind);
                            let number = self.the(kind, depth);
                            let name = self.caption_name(kind);
                            let before = if word == "caption" { "\\caption{" } else { "\n\n\\textit{" };
                            put(out, &format!("{before}{name} {number}: "));
                            current = Current::Named(Label { number, kind: kind.into(), title: title(c, e) });
                            i = e + 1;
                            continue;
                        }
                    }
                }
                "eqno" | "leqno" => {
                    // Plain TeX's number of a formula, up to the formula's end.
                    let end = find(c, after, "$$").or_else(|| find(c, after, "\\]")).unwrap_or(c.len());
                    put(out, &format!("\\tag*{{{}}}", text_of(c, after..end).trim()));
                    i = end;
                    continue;
                }
                "begin" => {
                    if let Some((name, e)) = group(after) {
                        let kind = name.trim_end_matches('*').to_string();
                        if let Some(&(_, rows)) = NUMBERED.iter().find(|n| n.0 == kind) {
                            let (end, next) = super::end_of(c, e, &name);
                            let start = if kind.ends_with("alignat") { argument(c, e).map_or(e, |(_, e)| e) } else { e }.min(end);
                            out.extend_from_slice(&c[i..start]);
                            self.formulas(&c[start..end], rows, name == kind, depth, out);
                            out.extend_from_slice(&c[end..next]);
                            i = next;
                            continue;
                        }
                        let mut kept = None;
                        let before = current.clone();
                        if kind == "subequations" {
                            self.step("equation");
                            let number = self.the("equation", depth);
                            kept = Some(self.value("equation"));
                            self.values.insert("equation".into(), 0);
                            self.group = Some(number.clone());
                            current = Current::Named(Label { number, kind: "equation".into(), title: String::new() });
                        }
                        open.push((kind, before, kept));
                    }
                }
                "end" => {
                    if let Some((name, _)) = group(after) {
                        let name = name.trim_end_matches('*');
                        if let Some(k) = open.iter().rposition(|o| o.0 == name) {
                            open.truncate(k + 1);
                            if let Some((_, before, kept)) = open.pop() {
                                current = before;
                                if let Some(n) = kept {
                                    self.group = None;
                                    self.values.insert("equation".into(), n);
                                }
                            }
                        }
                    }
                }
                w if HEADS.contains(&w) => {
                    let level = HEADS.iter().position(|h| *h == w).unwrap_or(0) as i64 - 1;
                    let e = after_space(c, option(c, after).map_or(after, |(_, e)| e));
                    let numbered = level <= self.depth && (w != "chapter" || !self.unnumbered_chapters);
                    if c.get(e) == Some(&'{') && numbered {
                        self.step(w);
                        let number = self.the(w, depth);
                        let shown = match w {
                            "part" => format!("{} {number}", self.word(1)),
                            "chapter" => format!("{} {number}", self.word(if self.lettered.is_some() { 4 } else { 0 })),
                            _ if self.points => format!("{number}."),
                            _ => number.clone(),
                        };
                        put(out, &format!("\\{w}{{{shown} "));
                        let kind = if matches!(w, "part" | "chapter") { w } else { "section" };
                        current = Current::Named(Label { number, kind: kind.into(), title: title(c, e) });
                        i = e + 1;
                        continue;
                    }
                }
                w => {
                    if let Some(name) = w.strip_prefix("the").filter(|n| self.values.contains_key(*n)) {
                        let number = self.the(name, depth);
                        put(out, &number);
                        i = after;
                        continue;
                    }
                }
            }
            out.extend_from_slice(&c[i..after]);
            i = after;
        }
    }

    /// The language of a babel option list: the last one named.
    fn speak(&mut self, options: &str) {
        for o in options.split(',').map(|o| o.trim().trim_start_matches("main=")) {
            if let Some(n) = LANGUAGES.iter().position(|l| l.0.contains(&o)) {
                self.language = n;
            }
        }
    }

    /// An environment's formulas, each with its number as a \tag.
    fn formulas(&mut self, c: &[char], rows: bool, numbered: bool, depth: usize, out: &mut Vec<char>) {
        let ranges = if rows { split_rows(c) } else { vec![0..c.len()] };
        for (n, r) in ranges.iter().enumerate() {
            if n > 0 {
                out.extend("\\\\ ".chars());
            }
            let c = &c[r.clone()];
            let mut row = Vec::with_capacity(c.len());
            let (mut labels, mut tag, mut own) = (Vec::new(), None, numbered);
            let mut i = 0;
            while i < c.len() {
                if c[i] == '\\' {
                    let (word, after) = command(c, i);
                    match (word.as_str(), argument(c, after)) {
                        ("label", Some((r, e))) => {
                            labels.push(text_of(c, r).trim().to_string());
                            i = e;
                            continue;
                        }
                        ("nonumber" | "notag", _) => {
                            own = false;
                            i = after;
                            continue;
                        }
                        ("tag" | "tag*", Some((r, _))) => tag = Some(plain(&c[r]).trim().to_string()),
                        _ => {}
                    }
                    row.extend_from_slice(&c[i..after]);
                    i = after;
                    continue;
                }
                row.push(c[i]);
                i += 1;
            }
            let empty = row.iter().all(|ch| ch.is_whitespace());
            if own && tag.is_none() && !empty {
                self.step("equation");
                let number = self.the("equation", depth);
                row.truncate(row.iter().rposition(|ch| !ch.is_whitespace()).map_or(0, |k| k + 1));
                row.extend(format!(" \\tag{{{number}}}").chars());
                tag = Some(number);
            }
            for name in labels {
                self.labels.insert(name, Label { number: tag.clone().unwrap_or_default(), kind: "equation".into(), title: String::new() });
            }
            out.extend(row);
        }
    }

    /// The numbers of list items that labels name, as `Lists` counted them.
    pub(super) fn items(&mut self, items: Vec<(String, String)>) {
        for (name, number) in items {
            self.labels.insert(name, Label { number, kind: "item".into(), title: String::new() });
        }
    }

    /// The text with each reference's own words in its place: LaTeX text, or in a formula plain characters.
    pub(super) fn resolved(&self, text: &str, formula: bool) -> String {
        if self.asked.is_empty() {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(k) = rest.find(&self.mark) {
            let after = &rest[k + self.mark.len()..];
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            match after[..digits].parse::<usize>().ok().and_then(|n| self.asked.get(n)).filter(|_| after[digits..].starts_with('r')) {
                Some(asked) => {
                    out.push_str(&rest[..k]);
                    let said = self.said(asked);
                    out.push_str(&if formula { plain(&said.chars().collect::<Vec<char>>()) } else { said });
                    rest = &after[digits + 1..];
                }
                None => {
                    out.push_str(&rest[..k + self.mark.len()]);
                    rest = after;
                }
            }
        }
        out + rest
    }

    fn said(&self, a: &Asked) -> String {
        if CITES.contains(&a.word.as_str()) {
            return self.cited(a);
        }
        let label = |k: &String| self.labels.get(k).filter(|l| !l.number.is_empty());
        let number = |k: &String| label(k).map_or_else(|| safe(k), |l| l.number.clone());
        let first = a.keys.first().cloned().unwrap_or_default();
        match a.word.as_str() {
            // Nobody knows the print page: LaTeX writes this when it does not either.
            "pageref" => "??".into(),
            "eqref" => format!("({})", number(&first)),
            "nameref" => self.labels.get(&first).map(|l| l.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| safe(&first)),
            "autoref" => match label(&first) {
                Some(l) => {
                    let name = match l.kind.as_str() {
                        "equation" => "Equation".to_string(),
                        "figure" => self.word(2).to_string(),
                        "table" => self.word(3).to_string(),
                        k => k.to_string(),
                    };
                    format!("{name} {}", l.number).trim_start().to_string()
                }
                None => safe(&first),
            },
            "cref" | "Cref" => {
                let Some(l) = label(&first) else { return a.keys.iter().map(|k| safe(k)).collect::<Vec<_>>().join(", ") };
                let numbers: Vec<String> = a.keys.iter().map(|k| if l.kind == "equation" { format!("({})", number(k)) } else { number(k) }).collect();
                let many = numbers.len() > 1;
                let (small, capital) = match l.kind.as_str() {
                    "equation" => ("eq.".to_string(), "Equation".to_string()),
                    "figure" => ("fig.".to_string(), "Figure".to_string()),
                    k => (k.to_lowercase(), capitalised(k)),
                };
                let name = if a.word == "cref" { small } else { capital };
                let name = match (many && !name.is_empty(), name.strip_suffix('.'), name.strip_suffix('y')) {
                    (false, ..) => name,
                    (_, Some(short), _) => format!("{short}s."),
                    (_, _, Some(stem)) => format!("{stem}ies"),
                    _ => format!("{name}s"),
                };
                format!("{name} {}", listed(&numbers)).trim_start().to_string()
            }
            _ => a.keys.iter().map(number).collect::<Vec<_>>().join(", "),
        }
    }

    fn cited(&self, a: &Asked) -> String {
        let note = |parts: String| {
            let before = if a.before.is_empty() { String::new() } else { format!("{} ", a.before) };
            let after = if a.after.is_empty() { String::new() } else { format!(", {}", a.after) };
            format!("{before}{parts}{after}")
        };
        let source = |k: &String| self.sources.get(k);
        let named: Option<Vec<&(String, String)>> = a.keys.iter().map(|k| source(k)?.names.as_ref()).collect();
        let labels = || a.keys.iter().map(|k| source(k).map_or_else(|| safe(k), |s| safe(&s.label))).collect::<Vec<_>>().join(", ");
        let word = a.word.to_lowercase();
        match (word.as_str(), named.filter(|n| !n.is_empty())) {
            ("nocite", _) => String::new(),
            ("citeauthor", Some(n)) => n.iter().map(|s| s.0.clone()).collect::<Vec<_>>().join("; "),
            ("citeyear", Some(n)) => n.iter().map(|s| s.1.clone()).collect::<Vec<_>>().join("; "),
            ("citeyearpar", Some(n)) => format!("({})", note(n.iter().map(|s| s.1.clone()).collect::<Vec<_>>().join("; "))),
            ("citet" | "textcite", Some(n)) if self.numeric => format!("{} {{[}}{}{{]}}", listed(&n.iter().map(|s| s.0.clone()).collect::<Vec<_>>()), note(labels())),
            ("citep" | "parencite" | "autocite", Some(n)) if !self.numeric && self.by_year => format!("({})", note(n.iter().map(|s| format!("{}, {}", s.0, s.1)).collect::<Vec<_>>().join("; "))),
            ("citealp", Some(n)) if !self.numeric && self.by_year => note(n.iter().map(|s| format!("{}, {}", s.0, s.1)).collect::<Vec<_>>().join("; ")),
            ("citealt", Some(n)) if !self.numeric && self.by_year => note(n.iter().map(|s| format!("{} {}", s.0, s.1)).collect::<Vec<_>>().join("; ")),
            ("cite" | "citet" | "textcite", Some(n)) if !self.numeric && self.by_year => n
                .iter()
                .enumerate()
                .map(|(k, s)| format!("{} ({})", s.0, if k + 1 == n.len() { note(s.1.clone()) } else { s.1.clone() }))
                .collect::<Vec<_>>()
                .join("; "),
            ("citealp" | "citealt", _) => note(labels()),
            _ => format!("{{[}}{}{{]}}", note(labels())),
        }
    }
}

/// The authors and the year of a label as BibTeX's natbib styles write it: Knuth(1984)Knuth.
fn names(label: &str) -> Option<(String, String)> {
    let label = label.trim();
    let label = label.strip_prefix('{').and_then(|l| l.strip_suffix('}')).unwrap_or(label);
    let (names, rest) = label.split_once('(')?;
    let (year, _) = rest.split_once(')')?;
    let known = year.starts_with(|c: char| c.is_ascii_digit()) || matches!(year, "in press" | "n.d.");
    (known && !names.trim().is_empty()).then(|| (names.trim().to_string(), year.to_string()))
}

/// The kind of caption an environment has.
fn float(name: &str) -> Option<&'static str> {
    match name {
        "figure" | "wrapfigure" | "sidewaysfigure" | "SCfigure" | "marginfigure" => Some("figure"),
        "table" | "wraptable" | "sidewaystable" | "longtable" | "margintable" => Some("table"),
        _ => None,
    }
}

fn float_kind(name: &str) -> Option<&'static str> {
    ["figure", "table"].into_iter().find(|k| *k == name)
}

/// The text of the group at `i`, without its label.
fn title(c: &[char], i: usize) -> String {
    let text = text_of(c, i + 1..closing(c, i));
    let Some((before, rest)) = text.split_once("\\label{") else { return text };
    format!("{before}{}", rest.split_once('}').map_or("", |(_, r)| r)).trim().to_string()
}

/// a, b and c
fn listed(parts: &[String]) -> String {
    match parts {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => parts.concat(),
    }
}

fn capitalised(word: &str) -> String {
    let mut c = word.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// A name with the characters that mean something to LaTeX made plain.
fn safe(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if matches!(ch, '_' | '#' | '%' | '&' | '$') {
            out.push('\\');
        }
        out.push(if matches!(ch, '\\' | '^' | '~' | '{' | '}') { ' ' } else { ch });
    }
    out
}

impl Lists {
    /// What \ref writes for a label in the item being read: 2, 2a, 2(a)i, or the label the file gave the list.
    pub(super) fn reference(&self) -> Option<String> {
        const USUAL: [(Kind, &str); 4] = [(Kind::Decimal, "%."), (Kind::Lower, "(%)"), (Kind::LowerRoman, "%."), (Kind::Upper, "%.")];
        self.open.last()?.as_ref()?;
        let counters: Vec<_> = self.open.iter().flatten().collect();
        let own = |n: usize| (counters[n].kind.number(counters[n].last), n < 4 && counters[n].form == USUAL[n].1 && counters[n].kind == USUAL[n].0);
        let last = counters.len() - 1;
        let (number, usual) = own(last);
        if !usual {
            return Some(counters[last].form.replace('%', &number));
        }
        let mut out = String::new();
        for n in 0..last {
            out.push_str(&if n == 1 { format!("({})", own(n).0) } else { own(n).0 });
        }
        Some(out + &number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::latex::read;

    /// The text of the HTML a document's body gives, its tags left out.
    fn text(preamble: &str, body: &str) -> String {
        let got = read(format!("{preamble}\n\\begin{{document}}\n{body}\n\\end{{document}}").as_bytes());
        let mut html = got.html.clone();
        while let Some((at, n, len)) = got.next_formula(html.as_bytes()) {
            html.replace_range(at..at + len, &got.formulas[n].rows.join("|"));
        }
        let mut out = String::new();
        let mut inside = false;
        for ch in html.replace("&amp;", "&").chars() {
            match ch {
                '<' => inside = true,
                '>' => {
                    inside = false;
                    out.push(' ');
                }
                _ if inside => {}
                _ => out.push(ch),
            }
        }
        out.replace('\u{a0}', " ").split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn headings_theorems_formulas_and_references_have_their_numbers() {
        let got = text(
            "\\documentclass{article}\\newtheorem{thm}{Theorem}[section]\\newtheorem{lem}[thm]{Lemma}\\newtheorem*{rem}{Remark}",
            "\\section{First}See Section~\\ref{two}, Theorem \\ref{t}, \\eqref{e}, \\cref{t,u}, \\Cref{two}, \\autoref{f}, step \\ref{s}, page \\pageref{two}, \\ref{none}.\n\n\\begin{thm}[Euler]\\label{t} One.\\end{thm}\\begin{lem}\\label{u} Two.\\end{lem}\\begin{rem}Three.\\end{rem}\n\\begin{equation}\\label{e} a \\end{equation}\\begin{align} b\\\\ c \\nonumber\\\\ d \\tag{*} \\end{align}\n\\subsection{Sub}\\section*{Plain}\\section{Second}\\label{two}\n\\begin{enumerate}\\item x\\begin{enumerate}\\item y\\item\\label{s} z\\end{enumerate}\\end{enumerate}\\begin{lem}Four.\\end{lem}\\begin{figure}\\caption{Seen}\\label{f}\\end{figure}\n\\appendix\\section{More}",
        );
        for part in [
            "1 First See Section 2, Theorem 1.1, (1), theorems 1.1 and 1.2, Section 2, Figure 1, step 1b, page ??, none.",
            "Theorem 1.1 (Euler). One.",
            "Lemma 1.2. Two.",
            "Remark. Three.",
            "1.1 Sub Plain 2 Second",
            "Lemma 2.1. Four.",
            "Figure 1: Seen",
            "A More",
        ] {
            assert!(got.contains(part), "{part}\n---\n{got}");
        }
        assert!(got.contains("text{1}") && got.contains("text{2}") && got.contains("text{*}") && !got.contains("text{3}"), "{got}");
    }

    #[test]
    fn a_book_counts_in_its_chapters_and_a_file_may_say_how() {
        let got = text("\\documentclass{book}", "\\frontmatter\\chapter{Preface}\\mainmatter\\chapter{One}\\section{S}\\begin{subequations}\\label{g}\\begin{align}a\\label{ga}\\\\b\\end{align}\\end{subequations}\\begin{equation}c\\label{c}\\end{equation}\\ref{g} \\ref{ga} \\ref{c}\\appendix\\chapter{Two}");
        for part in ["Preface Chapter 1 One 1.1 S", "1.1 1.1a 1.2", "Appendix A Two"] {
            assert!(got.contains(part), "{part}\n---\n{got}");
        }
        let got = text("\\documentclass{amsart}\\numberwithin{equation}{section}", "\\section{S}\\begin{equation}a\\label{a}\\end{equation}\\ref{a}\n\n\\renewcommand{\\theequation}{X\\arabic{equation}}\\begin{equation}b\\label{b}\\end{equation}\\ref{b}");
        assert!(got.contains("1. S") && got.contains("1.1") && got.contains("X2"), "{got}");
        let got = text("\\documentclass[ngerman]{article}{\\swapnumbers\\newtheorem{satz}{Satz}}\\newtheorem{lem}{Lemma}", "\\begin{satz}A.\\end{satz}\\begin{lem}B.\\end{lem}\\begin{table}\\caption{T}\\end{table}$$x\\eqno(7)$$");
        assert!(got.contains("1 Satz. A.") && got.contains("Lemma 1. B.") && got.contains("Tabelle 1: T") && got.contains("(7)"), "{got}");
    }

    #[test]
    fn sources_are_cited_as_the_list_names_them() {
        let list = |items: &str| format!("\\begin{{thebibliography}}{{9}}{items}\\end{{thebibliography}}");
        let got = text("\\documentclass{article}", &format!("See \\cite{{b,a}} and \\cite[p.~3]{{c}}, \\cite{{gone_x}}.{}", list("\\bibitem{a} A. \\bibitem{b} B. \\bibitem[Cd]{c} C.")));
        assert!(got.contains("See [2, 1] and [Cd, p. 3], [gone_x].") && got.contains("[1] A.") && got.contains("[Cd] C."), "{got}");
        let natbib = list("\\bibitem[{Ba et~al.(2016)Ba, Kiros}]{a} A. \\bibitem[Cho(2014)]{b} B.");
        let body = format!("\\citet{{a}} and \\citep[see][p.~2]{{a,b}}.{natbib}");
        let got = text("\\documentclass{article}\\usepackage{natbib}", &body);
        assert!(got.contains("Ba et al. (2016) and (see Ba et al., 2016; Cho, 2014, p. 2).") && got.contains("A. B."), "{got}");
        let got = text("\\documentclass{article}\\usepackage[numbers]{natbib}", &body);
        assert!(got.contains("Ba et al. [1] and [see 1, 2, p. 2].") && got.contains("[2] B."), "{got}");
    }

    #[test]
    fn parts_come_from_the_files_beside() {
        let files = |name: &str| -> Option<Vec<u8>> {
            Some(match name {
                "one.tex" => b"First \\input{sub/two} last.\\endinput no".to_vec(),
                "sub/two.tex" => b"\\documentclass{subfiles}\\begin{document}second\\end{document}".to_vec(),
                "main.bbl" => b"\\begin{thebibliography}{1}\\bibitem{k} Knuth.\\end{thebibliography}".to_vec(),
                "dir/three.tex" => b"third \\input{four}".to_vec(),
                "dir/four.tex" => b"fourth".to_vec(),
                _ => return None,
            })
        };
        let source = b"\\input epsf\n\\begin{document}\\input one\n%\\input{no}\n\\verb|\\input{no}|\\import{dir}{three}\\include{gone}\\bibliography{refs}\\end{document}";
        let (text, message) = joined(source, "main", &files);
        let text = String::from_utf8(text).unwrap();
        for part in ["First second last.\n%\\input{no}\n\\verb|\\input{no}|", "third fourth", "Knuth."] {
            assert!(text.contains(part), "{part}\n---\n{text}");
        }
        assert!(!text.contains(" no\n") && message.is_some_and(|m| m.contains(": gone.")));
        assert_eq!(joined(b"a", "a", &files), (b"a".to_vec(), None));
    }
}
