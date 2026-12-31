//! LaTeX files that are not Scientific Notebook's (plan line D16, spec D16-tagged-pdf-latex.md; BrailleCraft's own
//! addition). The file's own commands are written out, each formula is taken out of the text and put in the form the
//! Notebook translator (`mavis`) reads, and the text left is read by WordCraft's LaTeX reader and given as HTML for
//! the HTML recipe, with a word in each formula's place.

use crate::web_page::Kind;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;
use wordcraft_formats::latex as reader;
use wordcraft_formats::model::{FBlock, Inline};

pub(crate) mod nested;
mod numbers;
pub use numbers::{beside, joined};

/// Whether a TeX file is Scientific Notebook's or Scientific WorkPlace's: it names tcilatex or holds the marks they
/// write (%TCIDATA, \QTR, \TEXTsymbol, \FRAME, \EQN).
pub fn is_notebook(bytes: &[u8]) -> bool {
    [&b"TCIDATA"[..], b"tcilatex", b"TCIformat", b"\\QTR{", b"\\TEXTsymbol{", b"\\FRAME{", b"\\EQN{"]
        .iter()
        .any(|mark| bytes.windows(mark.len()).any(|w| w == *mark))
}

/// A formula: its rows, each in the form the Notebook translator reads, and whether it stands on lines of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    pub rows: Vec<String>,
    pub display: bool,
}

/// The text of a file as HTML, with `placeholder(n)` where formula n stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text {
    pub html: String,
    pub formulas: Vec<Formula>,
    mark: String,
}

impl Text {
    /// An empty text whose placeholders are nowhere in `source`.
    pub fn marked(source: &str) -> Self {
        Text { mark: (0..).map(|n| format!("zqf{}z", "x".repeat(n))).find(|m| !source.contains(m)).unwrap_or_default(), ..Default::default() }
    }

    /// Adds a formula from its LaTeX source; its placeholder, or nothing for a formula with nothing in it.
    pub fn put(&mut self, source: &str, display: bool) -> String {
        let rows = rows(&source.chars().collect::<Vec<char>>());
        if rows.is_empty() {
            return String::new();
        }
        self.formulas.push(Formula { rows, display });
        self.placeholder(self.formulas.len() - 1)
    }

    pub fn placeholder(&self, n: usize) -> String {
        format!("{}{n}q", self.mark)
    }

    /// The first formula in the text: where its placeholder stands, which it is, and how long the placeholder is.
    pub fn next_formula(&self, text: &[u8]) -> Option<(usize, usize, usize)> {
        let mark = self.mark.as_bytes();
        let mut from = 0;
        while let Some(at) = text[from..].windows(mark.len().max(1)).position(|w| w == mark).map(|k| from + k) {
            let digits = &text[at + mark.len()..];
            let digits = &digits[..digits.iter().take_while(|b| b.is_ascii_digit()).count()];
            let n = std::str::from_utf8(digits).ok().and_then(|d| d.parse::<usize>().ok()).filter(|&n| n < self.formulas.len());
            match n {
                Some(n) if text.get(at + mark.len() + digits.len()) == Some(&b'q') => return Some((at, n, mark.len() + digits.len() + 1)),
                _ => from = at + mark.len(),
            }
        }
        None
    }
}

/// Deepest nesting of commands and groups followed.
const MAX_DEPTH: usize = 32;
/// Largest text the file's own commands may grow to, over eight times the file's.
const MAX_GROWTH: usize = 1 << 20;

pub fn read(bytes: &[u8]) -> Text {
    let source = decoded(bytes);
    let mut expander = Expander { limit: source.len() * 8 + MAX_GROWTH, ..Default::default() };
    let mut whole = Vec::with_capacity(source.len());
    expander.run(&source.chars().collect::<Vec<char>>(), 0, &mut whole);
    // A word that is nowhere in the file marks the formulas.
    let all: String = whole.iter().collect();
    let mut out = Text::marked(&all);
    let mut counted = numbers::Numbers::new(&expander, &out.mark);
    let whole = counted.write(&whole);
    let (mut numbers, mut items) = (Vec::new(), Vec::new());
    let text = take_formulas(&whole, &expander.commands, &mut out, &mut numbers, &mut items);
    counted.items(items);
    let text = counted.resolved(&text, false);
    for row in out.formulas.iter_mut().flat_map(|f| &mut f.rows) {
        *row = counted.resolved(row, true);
    }
    let mut flow = reader::parse(&text);
    plain_styles(&mut flow.blocks);
    // The body alone, as the HTML of a Markdown file is.
    let html = wordcraft_formats::html::export_flow(&flow, "en");
    let body = html.split_once("<body>").map_or(html.as_str(), |(_, b)| b);
    let body = body.rsplit_once("</body>").map_or(body, |(b, _)| b).trim_start();
    out.html = with_numbers(body, &out.mark, &numbers);
    out
}

/// The file's text: UTF-8, or the encoding its inputenc line names, or Windows Western.
pub(crate) fn decoded(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.trim_start_matches('\u{feff}').to_string();
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1 << 16)]);
    let option = head.split("]{inputenc}").next().filter(|h| h.len() < head.len()).and_then(|h| h.rsplit('[').next()).unwrap_or("");
    let label = match option.trim() {
        "latin2" => "iso-8859-2",
        "latin4" => "iso-8859-4",
        "latin5" => "iso-8859-9",
        "latin9" => "iso-8859-15",
        "latin10" => "iso-8859-16",
        "cp1250" => "windows-1250",
        "cp1251" => "windows-1251",
        "cp1257" => "windows-1257",
        "koi8-r" => "koi8-r",
        "koi8-u" => "koi8-u",
        "applemac" => "macintosh",
        _ => "windows-1252",
    };
    wordcraft_formats::txt::decode_as(bytes, label).unwrap_or_else(|| wordcraft_formats::txt::decode(bytes))
}

/// Colours, sizes and typefaces mean nothing in braille, and a link inside the document is its text.
fn plain_styles(blocks: &mut [FBlock]) {
    for block in blocks {
        match block {
            FBlock::Para(p) => {
                p.inlines.retain(|i| !matches!(i, Inline::Anchor(_)));
                for i in &mut p.inlines {
                    if let Inline::Text(_, f) = i {
                        (f.color, f.background, f.size, f.font) = (None, None, None, None);
                        f.link = f.link.take().filter(|l| !l.starts_with('#'));
                    }
                }
            }
            FBlock::Table(t) => t.rows.iter_mut().flatten().for_each(|c| plain_styles(&mut c.blocks)),
        }
    }
}

// ------------------------------------------------------------------------------------------------- reading the source

/// The command at a backslash: its name (letters and a star, or the one character) and the place after it.
fn command(c: &[char], i: usize) -> (String, usize) {
    let mut e = i + 1;
    while c.get(e).is_some_and(char::is_ascii_alphabetic) {
        e += 1;
    }
    if e == i + 1 {
        return (c.get(e).map(char::to_string).unwrap_or_default(), (e + 1).min(c.len()));
    }
    if c.get(e) == Some(&'*') {
        e += 1;
    }
    (c[i + 1..e].iter().collect(), e)
}

fn after_space(c: &[char], mut i: usize) -> usize {
    while c.get(i).is_some_and(|ch| ch.is_whitespace()) {
        i += 1;
    }
    i
}

/// The place of the brace that closes the one at `i`.
fn closing(c: &[char], i: usize) -> usize {
    let (mut depth, mut k) = (0usize, i);
    while k < c.len() {
        match c[k] {
            '\\' => k += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return k;
                }
            }
            _ => {}
        }
        k += 1;
    }
    c.len()
}

/// A command's argument: what a group holds, or one command or character. The place after it follows.
fn argument(c: &[char], i: usize) -> Option<(Range<usize>, usize)> {
    let i = after_space(c, i);
    match c.get(i)? {
        '{' => {
            let e = closing(c, i);
            Some((i + 1..e, (e + 1).min(c.len())))
        }
        '}' | '&' => None,
        '\\' => {
            let e = command(c, i).1;
            Some((i..e, e))
        }
        _ => Some((i..i + 1, i + 1)),
    }
}

/// An optional argument in square brackets.
fn option(c: &[char], i: usize) -> Option<(Range<usize>, usize)> {
    let start = after_space(c, i);
    if c.get(start) != Some(&'[') {
        return None;
    }
    let mut k = start + 1;
    while k < c.len() {
        match c[k] {
            '\\' => k += 1,
            '{' => k = closing(c, k),
            ']' => return Some((start + 1..k, k + 1)),
            '}' => return None,
            _ => {}
        }
        k += 1;
    }
    None
}

fn text_of(c: &[char], r: Range<usize>) -> String {
    c[r.start.min(c.len())..r.end.min(c.len())].iter().collect()
}

/// The place of the first `what` from `i`.
fn find(c: &[char], i: usize, what: &str) -> Option<usize> {
    let w: Vec<char> = what.chars().collect();
    (i..(c.len() + 1).saturating_sub(w.len())).find(|&k| c[k..k + w.len()] == w[..])
}

/// The \end that closes an environment whose content starts at `i`: where it starts and the place after it.
fn end_of(c: &[char], i: usize, name: &str) -> (usize, usize) {
    let (mut depth, mut k) = (1usize, i);
    while k < c.len() {
        if c[k] != '\\' {
            k += 1;
            continue;
        }
        let (word, e) = command(c, k);
        if word == "begin" || word == "end" {
            if let Some((r, after)) = argument(c, e) {
                if text_of(c, r) == name {
                    if word == "begin" {
                        depth += 1;
                    } else {
                        depth -= 1;
                        if depth == 0 {
                            return (k, after);
                        }
                    }
                }
                k = after;
                continue;
            }
        }
        k = e;
    }
    (c.len(), c.len())
}

const VERBATIM: &[&str] = &["verbatim", "verbatim*", "Verbatim", "lstlisting", "minted", "alltt", "comment"];

/// Text that is not read as commands at `i`: a \verb or a verbatim environment, to the place after it.
fn verbatim(c: &[char], word: &str, after: usize) -> Option<usize> {
    match word {
        "verb" | "verb*" => {
            let mark = *c.get(after)?;
            c[after + 1..].iter().position(|&x| x == mark).map(|n| after + n + 2)
        }
        "begin" => {
            let (r, e) = argument(c, after)?;
            let name = text_of(c, r);
            if !VERBATIM.contains(&name.as_str()) {
                return None;
            }
            let end = format!("\\end{{{name}}}");
            Some(find(c, e, &end).map_or(c.len(), |k| k + end.chars().count()))
        }
        _ => None,
    }
}

// --------------------------------------------------------------------------------------------- the file's own commands

/// What the file defines: a command's or an environment's text, with #1 to #9 where its arguments go.
#[derive(Debug, Clone, Default)]
struct Macro {
    arguments: usize,
    /// What the first argument is when it is left out: it is then an optional one.
    default: Option<Vec<char>>,
    body: Vec<char>,
    /// An environment's end.
    end: Vec<char>,
    /// A theorem's name: its optional argument names this one of them.
    theorem: bool,
}

#[derive(Default)]
struct Expander {
    commands: HashMap<String, Macro>,
    environments: HashMap<String, Macro>,
    limit: usize,
    /// The theorems that count for themselves, and the counter each counts within.
    theorems: Vec<(String, Option<String>)>,
    /// The groups open, and the one in which theorems have their numbers first (\swapnumbers).
    groups: usize,
    swapped: Option<usize>,
}

impl Expander {
    /// The source with comments left out, definitions kept to and every command and environment the file defines
    /// written out.
    fn run(&mut self, c: &[char], depth: usize, out: &mut Vec<char>) {
        let mut i = 0;
        while i < c.len() {
            match c[i] {
                '%' => {
                    while i < c.len() && c[i] != '\n' {
                        i += 1;
                    }
                    // A comment takes its line's end and the next line's indentation, but not a blank line.
                    i += 1;
                    while c.get(i).is_some_and(|ch| matches!(ch, ' ' | '\t')) {
                        i += 1;
                    }
                }
                '\\' => {
                    let (word, after) = command(c, i);
                    if let Some(e) = verbatim(c, &word, after) {
                        out.extend_from_slice(&c[i..e]);
                        i = e;
                    } else if let Some(e) = self.definition(c, &word, after, out) {
                        i = e;
                    } else {
                        i = self.expand(c, i, &word, after, depth, out);
                    }
                }
                ch => {
                    match ch {
                        '{' => self.groups += 1,
                        '}' => {
                            self.groups = self.groups.saturating_sub(1);
                            self.swapped = self.swapped.filter(|&g| g <= self.groups);
                        }
                        _ => {}
                    }
                    out.push(ch);
                    i += 1;
                }
            }
        }
    }

    fn expand(&mut self, c: &[char], i: usize, word: &str, after: usize, depth: usize, out: &mut Vec<char>) -> usize {
        let room = depth < MAX_DEPTH && out.len() < self.limit;
        if room && (word == "begin" || word == "end") {
            if let Some((r, e)) = argument(c, after) {
                if let Some(m) = self.environments.get(&text_of(c, r)).cloned() {
                    if word == "end" {
                        self.run(&m.end, depth + 1, out);
                        return e;
                    }
                    if m.theorem {
                        let (note, e) = option(c, e).map_or((String::new(), e), |(r, e)| (format!(" ({})", text_of(c, r)), e));
                        let named: Vec<char> = text_of(&m.body, 0..m.body.len()).replace("#1", &note).chars().collect();
                        self.run(&named, depth + 1, out);
                        return e;
                    }
                    let (body, e) = filled(&m, c, e);
                    self.run(&body, depth + 1, out);
                    return e;
                }
            }
        }
        if room {
            // A starred name is the command and a star when only the plain name is defined.
            let plain = word.strip_suffix('*').filter(|p| !p.is_empty() && !self.commands.contains_key(word));
            let (name, after) = plain.map_or((word, after), |p| (p, after - 1));
            if let Some(m) = self.commands.get(name).cloned() {
                let (body, mut e) = filled(&m, c, after);
                let spaced = find(&body, 0, "\\xspace").is_some();
                self.run(&body, depth + 1, out);
                if m.arguments == 0 && !spaced && name.starts_with(|ch: char| ch.is_ascii_alphabetic()) {
                    // A command word takes the spaces after it, but not a blank line.
                    let next = after_space(c, e);
                    if c[e..next].iter().filter(|&&ch| ch == '\n').count() < 2 {
                        e = next;
                    }
                }
                // What it wrote ends in a command word: keep that from the letters after it.
                let word_end = out.iter().rposition(|ch| !ch.is_ascii_alphabetic()).filter(|&k| k + 1 < out.len() && out[k] == '\\');
                if word_end.is_some() && c.get(e).is_some_and(char::is_ascii_alphabetic) {
                    out.push(' ');
                }
                return e;
            }
        }
        if word == "xspace" {
            return after;
        }
        out.extend_from_slice(&c[i..after]);
        after
    }

    /// Keeps a definition; the place after it, None when the command is not one.
    fn definition(&mut self, c: &[char], word: &str, after: usize, out: &mut Vec<char>) -> Option<usize> {
        let star = word.ends_with('*');
        let word = word.trim_end_matches('*');
        // How a counter is written, which holds from here on.
        let counted = |name: &str, body: &[char], out: &mut Vec<char>| {
            if name.starts_with("the") || matches!(name, "figurename" | "tablename") {
                out.extend(format!("\\{}{{{name}}}{{", numbers::THE).chars());
                out.extend_from_slice(body);
                out.push('}');
            }
        };
        match word {
            "newcommand" | "renewcommand" | "providecommand" | "DeclareRobustCommand" => {
                let (name, e) = argument(c, after)?;
                let name = command_name(c, name)?;
                let (arguments, default, e) = parameters(c, e);
                let (body, e) = argument(c, e)?;
                let body = c[body].to_vec();
                // One that calls itself, or a class's own (its commands have @ in their names), is left alone.
                let own = find(&body, 0, &format!("\\{name}")).is_some_and(|k| command(&body, k).0 == name);
                if !own && !body.contains(&'@') && !(word == "providecommand" && self.commands.contains_key(&name)) {
                    counted(&name, &body, out);
                    self.commands.insert(name, Macro { arguments, default, body, ..Default::default() });
                }
                Some(e)
            }
            "DeclareMathOperator" => {
                let (name, e) = argument(c, after)?;
                let name = command_name(c, name)?;
                let (body, e) = argument(c, e)?;
                let body = format!("\\operatorname{{{}}}", text_of(c, body)).chars().collect();
                self.commands.insert(name, Macro { body, ..Default::default() });
                Some(e)
            }
            "def" | "gdef" | "edef" => {
                let start = after_space(c, after);
                if c.get(start) != Some(&'\\') {
                    return None;
                }
                let (name, e) = command(c, start);
                let open = (e..c.len()).find(|&k| c[k] == '{')?;
                let given = text_of(c, e..open);
                let given = given.trim();
                let close = closing(c, open);
                let body = c[(open + 1).min(close)..close].to_vec();
                // Only plain parameters: #1#2 …
                let arguments = given.len() / 2;
                let expected: String = (1..=arguments).map(|n| format!("#{n}")).collect();
                let own = find(&body, 0, &format!("\\{name}")).is_some_and(|k| command(&body, k).0 == name);
                if given == expected && !own && !body.contains(&'@') {
                    counted(&name, &body, out);
                    self.commands.insert(name, Macro { arguments, body, ..Default::default() });
                }
                Some((close + 1).min(c.len()))
            }
            "newenvironment" | "renewenvironment" => {
                let (name, e) = argument(c, after)?;
                let name = text_of(c, name);
                let (arguments, default, e) = parameters(c, e);
                let (begin, e) = argument(c, e)?;
                let (end, e) = argument(c, e)?;
                let (body, end) = (c[begin].to_vec(), c[end].to_vec());
                if !body.contains(&'@') && !end.contains(&'@') {
                    self.environments.insert(name, Macro { arguments, default, body, end, ..Default::default() });
                }
                Some(e)
            }
            "newtheorem" => {
                let (name, e) = argument(c, after)?;
                let name = text_of(c, name).trim().to_string();
                let (shared, e) = option(c, e).map_or((None, e), |(r, e)| (Some(text_of(c, r).trim().to_string()), e));
                let (title, e) = argument(c, e)?;
                let (within, e) = option(c, e).map_or((None, e), |(r, e)| (Some(text_of(c, r).trim().to_string()), e));
                self.theorem(name, text_of(c, title), if star { None } else { Some(shared) }, within);
                Some(e)
            }
            // The package thmtools: \declaretheorem[name=Lemma,sibling=thm]{lem}
            "declaretheorem" => {
                let (options, e) = option(c, after).map_or((Vec::new(), after), |(r, e)| (c[r].to_vec(), e));
                let (name, e) = argument(c, e)?;
                let name = text_of(c, name).trim().to_string();
                let given: HashMap<String, String> = settings(&options)
                    .into_iter()
                    .filter_map(|s| {
                        let s: String = s.iter().collect();
                        let (k, v) = s.split_once('=')?;
                        Some((k.trim().to_string(), v.trim().trim_start_matches('{').trim_end_matches('}').to_string()))
                    })
                    .collect();
                let one = |names: &[&str]| names.iter().find_map(|n| given.get(*n).cloned());
                let title = one(&["name", "title", "heading"]).unwrap_or_else(|| name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect());
                let counted = given.get("numbered").is_none_or(|n| n != "no");
                self.theorem(name, title, counted.then(|| one(&["sibling", "numberlike", "sharenumber"])), one(&["numberwithin", "within", "parent"]));
                Some(e)
            }
            "swapnumbers" => {
                self.swapped = Some(self.groups);
                Some(after)
            }
            _ => None,
        }
    }
}

impl Expander {
    /// Keeps a theorem's environment. `counter`: None without a number, else the theorem whose numbers it shares, if
    /// any.
    fn theorem(&mut self, name: String, title: String, counter: Option<Option<String>>, within: Option<String>) {
        let own = matches!(counter, Some(None));
        let number = counter.map(|shared| format!("\\{}{{{}}}{{{title}}}", numbers::STEP, shared.unwrap_or_else(|| name.clone())));
        let head = match number {
            Some(n) if title.trim().is_empty() => n,
            Some(n) if self.swapped.is_some() => format!("{n} {title}"),
            Some(n) => format!("{title} {n}"),
            None => title,
        };
        if own {
            self.theorems.push((name.clone(), within));
        }
        let body = format!("\n\n\\textbf{{{head}#1.}} ").chars().collect();
        self.environments.insert(name, Macro { body, end: "\n\n".chars().collect(), theorem: true, ..Default::default() });
    }
}

/// The name in \newcommand{\name} or \newcommand\name.
fn command_name(c: &[char], r: Range<usize>) -> Option<String> {
    let i = after_space(c, r.start);
    (c.get(i) == Some(&'\\')).then(|| command(c, i).0).filter(|n| !n.is_empty())
}

/// [number of arguments][the first one's default]
fn parameters(c: &[char], e: usize) -> (usize, Option<Vec<char>>, usize) {
    let Some((n, e)) = option(c, e) else { return (0, None, e) };
    let arguments = text_of(c, n).trim().parse::<usize>().unwrap_or(0).min(9);
    match option(c, e) {
        Some((d, e)) => (arguments, Some(c[d].to_vec()), e),
        None => (arguments, None, e),
    }
}

/// A definition's text with the arguments that follow at `e` in their places, and the place after them.
fn filled(m: &Macro, c: &[char], mut e: usize) -> (Vec<char>, usize) {
    let mut given: Vec<Vec<char>> = Vec::new();
    for n in 0..m.arguments {
        if let (0, Some(default)) = (n, &m.default) {
            let (value, next) = option(c, e).map_or_else(|| (default.clone(), e), |(r, next)| (c[r].to_vec(), next));
            given.push(value);
            e = next;
            continue;
        }
        let Some((r, next)) = argument(c, e) else { break };
        given.push(c[r].to_vec());
        e = next;
    }
    let mut out = Vec::with_capacity(m.body.len());
    let mut i = 0;
    while i < m.body.len() {
        match (m.body[i], m.body.get(i + 1).and_then(|d| d.to_digit(10))) {
            ('#', Some(d)) if d > 0 => {
                out.extend(given.get(d as usize - 1).into_iter().flatten());
                i += 2;
            }
            (ch, _) => {
                out.push(ch);
                i += 1;
            }
        }
    }
    (out, e)
}

// -------------------------------------------------------------------------------------------------- the formulas out

const MATHS: &[&str] = &[
    "equation", "align", "alignat", "xalignat", "gather", "multline", "flalign", "displaymath", "math", "eqnarray", "dmath", "subequations",
];

/// Environments that draw a picture with commands: a note stands in their place.
const DRAWN: &[&str] = &["tikzpicture", "pgfpicture", "picture", "tikzcd", "circuitikz", "pspicture", "asy"];

/// The text with a word for each formula, and what the reader does not write itself: the date, a proof's name, a
/// picture's description, a drawing's place.
fn take_formulas(c: &[char], commands: &HashMap<String, Macro>, found: &mut Text, numbers: &mut Vec<String>, items: &mut Vec<(String, String)>) -> String {
    let mut lists = Lists::default();
    let mut out = String::with_capacity(c.len());
    let mut date = String::new();
    let mut i = 0;
    let take = |found: &mut Text, source: &[char], display: bool, out: &mut String| {
        let rows = rows(source);
        if !rows.is_empty() {
            // A command before it (\boldmath$x$) keeps its name.
            if ends_in_command(out.chars().rev()) {
                out.push(' ');
            }
            out.push_str(&found.placeholder(found.formulas.len()));
            found.formulas.push(Formula { rows, display });
        }
    };
    while i < c.len() {
        match c[i] {
            '$' => {
                let double = c.get(i + 1) == Some(&'$');
                let start = i + 1 + usize::from(double);
                let end = dollar(c, start);
                take(found, &c[start..end], double, &mut out);
                i = (end + 1 + usize::from(double)).min(c.len());
            }
            '\\' => {
                let (word, after) = command(c, i);
                if let Some(e) = verbatim(c, &word, after) {
                    out.extend(&c[i..e]);
                    i = e;
                    continue;
                }
                match word.as_str() {
                    "(" | "[" => {
                        let end = find(c, after, if word == "(" { "\\)" } else { "\\]" }).unwrap_or(c.len());
                        take(found, &c[after..end], word == "[", &mut out);
                        i = (end + 2).min(c.len());
                        continue;
                    }
                    "ensuremath" => {
                        if let Some((r, e)) = argument(c, after) {
                            take(found, &c[r], false, &mut out);
                            i = e;
                            continue;
                        }
                    }
                    "item" => {
                        if let Some((number, e)) = lists.item(c, after) {
                            out.push_str(&format!("\\item {}{}n ", found.mark, numbers.len()));
                            numbers.push(number);
                            i = e;
                            continue;
                        }
                    }
                    // A table's rule with its thickness and the spaces round it.
                    "specialrule" => {
                        i = (0..3).fold(after, |i, _| argument(c, i).map_or(i, |(_, e)| e));
                        continue;
                    }
                    // Only the labels of list items are left.
                    "label" => {
                        if let Some((r, e)) = argument(c, after) {
                            items.extend(lists.reference().map(|n| (text_of(c, r).trim().to_string(), n)));
                            i = e;
                            continue;
                        }
                    }
                    // The reader leaves these two out.
                    "lbrack" | "rbrack" => {
                        out.push_str(if word == "lbrack" { "{[}" } else { "{]}" });
                        i = after_space(c, after);
                        continue;
                    }
                    "setcounter" | "addtocounter" => {
                        if let Some(e) = lists.set(c, after, word == "addtocounter") {
                            i = e;
                            continue;
                        }
                    }
                    "begin" => {
                        if let Some((r, e)) = argument(c, after) {
                            let name = text_of(c, r);
                            let kind = name.trim_end_matches('*');
                            lists.begin(kind, option(c, e).map(|(r, _)| &c[r]), commands);
                            if MATHS.contains(&kind) && kind != "subequations" {
                                let (end, next) = end_of(c, e, &name);
                                let start = if kind.ends_with("alignat") { argument(c, e).map_or(e, |(_, e)| e) } else { e };
                                take(found, &c[start.min(end)..end], kind != "math", &mut out);
                                i = next;
                                continue;
                            }
                            if DRAWN.contains(&kind) {
                                out.push_str("\\textit{[Picture]}");
                                i = end_of(c, e, &name).1;
                                continue;
                            }
                            if kind == "proof" {
                                let (title, e) = option(c, e).map_or(("Proof".to_string(), e), |(r, e)| (text_of(c, r), e));
                                out.push_str(&format!("\n\n\\textit{{{title}.}} "));
                                i = e;
                                continue;
                            }
                        }
                    }
                    "end" => {
                        if let Some((r, e)) = argument(c, after) {
                            let depth = lists.open.len();
                            lists.end(text_of(c, r.clone()).trim_end_matches('*'));
                            // The text after a list in an item goes on in the item; the reader would end the outer list.
                            let next = after_space(c, e);
                            let goes_on = c.get(next).is_some_and(|&ch| ch != '\\' || !matches!(command(c, next).0.as_str(), "item" | "end" | "begin"));
                            if lists.open.len() < depth && depth > 1 && goes_on {
                                out.extend(&c[i..e]);
                                out.push_str(&format!("\n\\item {}{}n ", found.mark, numbers.len()));
                                numbers.push(String::new());
                                i = next;
                                continue;
                            }
                            if text_of(c, r) == "proof" {
                                out.push_str("\n\n");
                                i = e;
                                continue;
                            }
                        }
                    }
                    "date" => {
                        if let Some((r, e)) = argument(c, after) {
                            date = text_of(c, r);
                            i = e;
                            continue;
                        }
                    }
                    "maketitle" => {
                        out.push_str("\\maketitle\n\n");
                        if !date.trim().is_empty() && !date.contains("\\today") {
                            out.push_str(&format!("\\begin{{center}}{date}\\end{{center}}\n\n"));
                        }
                        i = after;
                        continue;
                    }
                    "author" => {
                        if let Some((r, e)) = argument(c, after) {
                            out.push_str(&format!("\\author{{{}}}", authors(&c[r])));
                            i = e;
                            continue;
                        }
                    }
                    "includegraphics" => {
                        if let Some((r, e)) = option(c, after) {
                            let options = text_of(c, r);
                            let named = options.split("alt=").nth(1).filter(|_| options.starts_with("alt=") || options.contains(",alt=") || options.contains(", alt="));
                            if let (Some(alt), Some((_, e))) = (named, argument(c, e)) {
                                let alt = alt.strip_prefix('{').map_or_else(|| alt.split(',').next(), |a| a.split('}').next()).unwrap_or("");
                                out.push_str(&format!("\\textit{{[Picture: {alt}]}}"));
                                i = e;
                                continue;
                            }
                        }
                    }
                    _ => {}
                }
                out.extend(&c[i..after]);
                i = after;
            }
            '\n' if !lists.open.is_empty() => {
                let next = after_space(c, i);
                // A paragraph of its own in an item goes on in the item; the reader would end the list.
                let item = c.get(next).is_some_and(|&ch| ch != '\\' || !matches!(command(c, next).0.as_str(), "item" | "end" | "begin"));
                if item && c[i..next].iter().filter(|&&ch| ch == '\n').count() > 1 {
                    out.push_str(&format!("\n\\item {}{}n ", found.mark, numbers.len()));
                    numbers.push(String::new());
                } else {
                    out.extend(&c[i..next]);
                }
                i = next;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

/// Whether the text read backwards starts with a command's name: letters after a backslash.
fn ends_in_command(back: impl Iterator<Item = char>) -> bool {
    let mut back = back.peekable();
    if !back.peek().is_some_and(char::is_ascii_alphabetic) {
        return false;
    }
    back.find(|ch| !ch.is_ascii_alphabetic()) == Some('\\')
}

/// The HTML with the number of each item, found by its place's mark, in the item's tag.
fn with_numbers(html: &str, mark: &str, numbers: &[String]) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(k) = rest.find(mark) {
        out.push_str(&rest[..k]);
        let after = &rest[k + mark.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        match after[..digits].parse::<usize>().ok().and_then(|n| numbers.get(n)).filter(|_| after[digits..].starts_with('n')) {
            Some(number) => {
                match out.rfind("<li").filter(|&t| out[t..].find('>') == Some(out.len() - t - 1)) {
                    Some(t) => {
                        out.truncate(t);
                        out.push_str(&crate::web_page::item_tag(number));
                    }
                    None => out.push_str(&format!("{} ", crate::xmldoc::escaped(number))),
                }
                rest = after[digits + 1..].trim_start_matches(' ');
            }
            None => {
                out.push_str(mark);
                rest = after;
            }
        }
    }
    out + rest
}

/// The lists the source lies in, as LaTeX and the packages enumitem and enumerate count their items.
#[derive(Default)]
struct Lists {
    open: Vec<Option<Counter>>,
    /// The last number of the list that ended last at each depth, for one that goes on.
    ended: [i64; 5],
}

struct Counter {
    last: i64,
    kind: Kind,
    form: String,
}

const COUNTS: &[&str] = &["enumerate", "compactenum", "inparaenum"];
const NAMES: [&str; 4] = ["i", "ii", "iii", "iv"];

impl Lists {
    fn depth(&self) -> usize {
        self.open.iter().flatten().count()
    }

    fn begin(&mut self, name: &str, options: Option<&[char]>, commands: &HashMap<String, Macro>) {
        if !COUNTS.contains(&name) {
            if matches!(name, "itemize" | "description" | "list" | "compactitem") {
                self.open.push(None);
            }
            return;
        }
        let depth = self.depth().min(4);
        let (kind, form) = [(Kind::Decimal, "%."), (Kind::Lower, "(%)"), (Kind::LowerRoman, "%."), (Kind::Upper, "%.")][depth.min(3)];
        let mut counter = Counter { last: 0, kind, form: form.into() };
        let set = |label: &[char], counter: &mut Counter| {
            if let Some((kind, form)) = label_form(label, counter.kind) {
                (counter.kind, counter.form) = (kind, form);
            }
        };
        if let Some(m) = NAMES.get(depth).and_then(|n| commands.get(&format!("labelenum{n}"))) {
            set(&m.body, &mut counter);
        }
        if let Some(options) = options {
            let given = settings(options);
            let named = |s: &[char]| s.iter().position(|&ch| ch == '=');
            let mut other = true;
            for s in given {
                let (key, value) = named(s).map_or((s, &s[..0]), |k| (&s[..k], &s[k + 1..]));
                let value = value.strip_prefix(&['{'][..]).and_then(|v| v.strip_suffix(&['}'][..])).unwrap_or(value);
                match key.iter().collect::<String>().trim() {
                    "label" | "label*" => set(value, &mut counter),
                    "start" => counter.last = text_of(value, 0..value.len()).trim().parse().map_or(0, |n: i64| n.saturating_sub(1)),
                    "resume" | "resume*" => counter.last = self.ended[depth],
                    _ => continue,
                }
                other = false;
            }
            // The enumerate package's way: one of 1, a, A, i and I stands for the number.
            if other && !options.contains(&'=') {
                let mut depth = 0;
                let at = options.iter().position(|&ch| {
                    depth += i32::from(ch == '{') - i32::from(ch == '}');
                    depth == 0 && matches!(ch, '1' | 'a' | 'A' | 'i' | 'I')
                });
                if let Some((k, kind)) = at.and_then(|k| Some((k, Kind::of_type(&options[k].to_string())?))) {
                    // A word is an option of a package ("nosep").
                    if !options.get(k + 1).is_some_and(char::is_ascii_alphabetic) && (k == 0 || !options[k - 1].is_ascii_alphabetic()) {
                        (counter.kind, counter.form) = (kind, format!("{}%{}", plain(&options[..k]), plain(&options[k + 1..])));
                    }
                }
            }
        }
        self.open.push(Some(counter));
    }

    fn end(&mut self, name: &str) {
        if COUNTS.contains(&name) || matches!(name, "itemize" | "description" | "list" | "compactitem") {
            if let Some(Some(c)) = self.open.pop() {
                let depth = self.depth().min(4);
                self.ended[depth] = c.last;
            }
        }
    }

    /// The number of the item of a numbered list, and the place after its command: its own label, or the next number.
    fn item(&mut self, c: &[char], after: usize) -> Option<(String, usize)> {
        let list = self.open.last_mut()?.as_mut()?;
        if let Some((r, e)) = option(c, after) {
            // One with a formula is text, as in a list without numbers.
            return if c[r.clone()].contains(&'$') { None } else { Some((plain(&c[r]).trim().to_string(), e)) };
        }
        list.last += 1;
        Some((list.form.replace('%', &list.kind.number(list.last)), after))
    }

    /// \setcounter{enumi}{3}: the place after it when it is a list's.
    fn set(&mut self, c: &[char], after: usize, add: bool) -> Option<usize> {
        let (name, e) = argument(c, after)?;
        let name = text_of(c, name);
        let which = NAMES.iter().position(|n| name.strip_prefix("enum") == Some(n))?;
        let (value, e) = argument(c, e)?;
        let value: i64 = text_of(c, value).trim().parse().ok()?;
        if let Some(list) = self.open.iter_mut().flatten().nth(which) {
            list.last = if add { list.last.saturating_add(value) } else { value };
        }
        Some(e)
    }
}

/// The settings between commas outside groups.
fn settings(options: &[char]) -> Vec<&[char]> {
    let mut depth = 0;
    options
        .split(|&ch| {
            depth += i32::from(ch == '{') - i32::from(ch == '}');
            ch == ',' && depth == 0
        })
        .collect()
}

/// How a label counts and is written: \alph*, \roman{enumi} or \theenumi stands for the number.
fn label_form(label: &[char], usual: Kind) -> Option<(Kind, String)> {
    let mut i = 0;
    while i < label.len() {
        if label[i] != '\\' {
            i += 1;
            continue;
        }
        let (word, after) = command(label, i);
        let kind = match word.trim_end_matches('*') {
            "arabic" => Kind::Decimal,
            "alph" => Kind::Lower,
            "Alph" => Kind::Upper,
            "roman" => Kind::LowerRoman,
            "Roman" => Kind::UpperRoman,
            w if w.starts_with("theenum") => usual,
            _ => {
                i = after;
                continue;
            }
        };
        let end = if word.ends_with('*') || word.starts_with("the") { after } else { argument(label, after).map_or(after, |(_, e)| e) };
        // A group round the label (\textbf{…}) closes after the number: its command and braces are not text.
        let bare = |s: &[char]| -> String {
            let mut out = Vec::new();
            let mut k = 0;
            while k < s.len() {
                match s[k] {
                    '\\' if s.get(k + 1).is_some_and(char::is_ascii_alphabetic) => k = command(s, k).1,
                    '\\' | '{' | '}' | '$' => k += 1,
                    ch => {
                        out.push(ch);
                        k += 1;
                    }
                }
            }
            out.into_iter().collect()
        };
        return Some((kind, format!("{}%{}", bare(&label[..i]), bare(&label[end..]))));
    }
    None
}

/// The dollar sign that ends the formula starting at `i`: one inside a group belongs to text in the formula.
fn dollar(c: &[char], i: usize) -> usize {
    let mut k = i;
    while k < c.len() {
        match c[k] {
            '\\' => k += 1,
            '{' => k = closing(c, k),
            '$' => return k,
            _ => {}
        }
        k += 1;
    }
    c.len()
}

/// The authors with ", " between them, without the notes of thanks.
fn authors(c: &[char]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] != '\\' {
            out.push(c[i]);
            i += 1;
            continue;
        }
        let (word, after) = command(c, i);
        i = match word.as_str() {
            "and" | "And" | "AND" => {
                out.truncate(out.trim_end().len());
                if !out.is_empty() {
                    out.push_str(", ");
                }
                after_space(c, after)
            }
            "thanks" => argument(c, after).map_or(after, |(_, e)| e),
            _ => {
                out.extend(&c[i..after]);
                after
            }
        };
    }
    out
}

// ---------------------------------------------------------------------------------------------- a formula rewritten

/// The rows of a formula, each a \( \) line for the Notebook translator.
fn rows(source: &[char]) -> Vec<String> {
    let mut c = source;
    // A formula that is all one environment of rows is those rows.
    let inner;
    loop {
        let start = after_space(c, 0);
        if c.get(start) != Some(&'\\') {
            break;
        }
        let (word, after) = command(c, start);
        if word == "label" {
            if let Some((_, e)) = argument(c, after) {
                c = &c[e..];
                continue;
            }
        }
        if word != "begin" {
            break;
        }
        let Some((r, e)) = argument(c, after) else { break };
        let name = text_of(c, r);
        let (end, next) = end_of(c, e, &name);
        if !ROWS.contains(&name.trim_end_matches('*')) || after_space(c, next) < c.len() {
            break;
        }
        inner = content(c, &name, e, end);
        c = &c[inner..end];
        break;
    }
    split_rows(c).into_iter().map(|r| maths(&c[r], false, 0)).filter(|r| !r.trim().is_empty()).map(|r| wrapped(&r)).collect()
}

/// Environments of rows of formulas.
const ROWS: &[&str] = &["split", "aligned", "alignedat", "gathered", "align", "alignat", "gather", "multline", "multlined"];

/// Where an environment's content starts, after its options and arguments.
fn content(c: &[char], name: &str, e: usize, end: usize) -> usize {
    let e = option(c, e).filter(|_| name != "split").map_or(e, |(_, e)| e);
    let e = if name.trim_end_matches('*').ends_with("alignedat") { argument(c, e).map_or(e, |(_, e)| e) } else { e };
    e.min(end)
}

/// The rows between \\ (or \cr) outside groups and environments.
fn split_rows(c: &[char]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < c.len() {
        match c[i] {
            '{' => i = closing(c, i) + 1,
            '\\' => {
                let (word, after) = command(c, i);
                i = after;
                if word == "\\" || word == "cr" || word == "newline" {
                    out.push(start..after - 1 - word.chars().count());
                    if c.get(i) == Some(&'*') {
                        i += 1;
                    }
                    if c.get(i) == Some(&'[') {
                        i = option(c, i).map_or(i, |(_, e)| e);
                    }
                    start = i;
                } else if word == "begin" {
                    if let Some((r, e)) = argument(c, after) {
                        i = end_of(c, e, &text_of(c, r)).1;
                    }
                }
            }
            _ => i += 1,
        }
    }
    out.push(start.min(c.len())..c.len());
    out
}

/// \( \) round a row, on lines short enough for the translator (it reads at most 511 bytes of one).
fn wrapped(row: &str) -> String {
    let mut out = String::from("\\(");
    let mut line = 0;
    let mut chars = row.trim().chars().peekable();
    let mut in_command = false;
    while let Some(ch) = chars.next() {
        // A character outside ASCII becomes \U{XXXX}.
        line += if ch.is_ascii() { 1 } else { 9 };
        out.push(ch);
        // After a space or between two plain characters, never inside a command's name.
        in_command = ch == '\\' || (in_command && ch.is_ascii_alphabetic());
        if line > 300 && ch == ' ' && !in_command {
            out.pop();
            out.push('\n');
            line = 0;
        } else if line > 400 && !in_command && ch.is_ascii_alphanumeric() && chars.peek().is_some_and(|n| "+-=(,".contains(*n)) {
            out.push('\n');
            line = 0;
        }
    }
    out.push_str("\\)");
    out
}

/// The character of a command the translator does not write, or writes as another one.
fn character(name: &str) -> Option<&'static str> {
    Some(match name {
        "coloneqq" | "coloneq" | "defeq" => "≔",
        "eqqcolon" | "eqcolon" => "≕",
        "colon" => ":",
        "mid" => "|",
        "ast" => "∗",
        "gets" => "←",
        "iff" => "⟺",
        "impliedby" => "⟸",
        "restriction" => "↾",
        "lozenge" => "◊",
        "degree" => "°",
        "eth" => "ð",
        "imath" | "i" => "ı",
        "jmath" | "j" => "ȷ",
        "QED" | "qed" | "qedsymbol" => "∎",
        "dotsc" | "dotso" | "textellipsis" => "…",
        "dotsb" | "dotsm" | "dotsi" => "⋯",
        "oiint" => "∯",
        "oiiint" => "∰",
        "varointclockwise" | "ointclockwise" => "∲",
        "ointctrclockwise" | "varointctrclockwise" => "∳",
        "varGamma" => "Γ",
        "varDelta" => "Δ",
        "varTheta" => "Θ",
        "varLambda" => "Λ",
        "varXi" => "Ξ",
        "varPi" => "Π",
        "varSigma" => "Σ",
        "varUpsilon" => "Υ",
        "varPhi" => "Φ",
        "varPsi" => "Ψ",
        "varOmega" => "Ω",
        "lvert" | "rvert" => "|",
        "lVert" | "rVert" | "Vert" => "‖",
        "llbracket" | "lBrack" => "⟦",
        "rrbracket" | "rBrack" => "⟧",
        "lgroup" => "⟮",
        "rgroup" => "⟯",
        "dag" => "†",
        "ddag" => "‡",
        "hookrightarrow" => "↪",
        "sqcap" => "⊓",
        "sqcup" => "⊔",
        "Downarrow" => "⇓",
        "o" => "ø",
        "O" => "Ø",
        "l" => "ł",
        "L" => "Ł",
        "aa" => "å",
        "ss" => "ß",
        "ae" => "æ",
        "AE" => "Æ",
        "oe" => "œ",
        "OE" => "Œ",
        _ => return None,
    })
}

/// The arrow of a command that writes over it (and under it).
fn arrow(name: &str) -> Option<&'static str> {
    Some(match name {
        "xrightarrow" => "→",
        "xleftarrow" => "←",
        "xleftrightarrow" => "↔",
        "xRightarrow" => "⇒",
        "xLeftarrow" => "⇐",
        "xLeftrightarrow" => "⇔",
        "xmapsto" => "↦",
        "xhookrightarrow" => "↪",
        "xhookleftarrow" => "↩",
        "xrightleftharpoons" => "⇌",
        _ => return None,
    })
}

/// The character with a stroke through it, for \not.
fn negated(ch: &str) -> Option<&'static str> {
    Some(match ch {
        "=" => "≠",
        "<" | "\\lt" => "≮",
        ">" | "\\gt" => "≯",
        "\\in" | "∈" => "∉",
        "\\ni" => "∌",
        "\\equiv" | "≡" => "≢",
        "\\subset" | "⊂" => "⊄",
        "\\supset" | "⊃" => "⊅",
        "\\subseteq" | "⊆" => "⊈",
        "\\supseteq" | "⊇" => "⊉",
        "\\le" | "\\leq" | "≤" => "≰",
        "\\ge" | "\\geq" | "≥" => "≱",
        "\\sim" => "≁",
        "\\simeq" => "≄",
        "\\approx" => "≉",
        "\\cong" => "≇",
        "\\mid" | "|" => "∤",
        "\\parallel" => "∦",
        "\\exists" => "∄",
        "\\to" | "\\rightarrow" => "↛",
        "\\Rightarrow" => "⇏",
        "\\Leftrightarrow" => "⇎",
        "\\vdash" => "⊬",
        "\\models" => "⊭",
        _ => return None,
    })
}

/// Whether the translator's grammar has a command.
fn known(name: &str) -> bool {
    static NAMES: OnceLock<HashSet<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| crate::mavis::commands().collect()).contains(name)
}

/// The delimiter after \left, \right, \middle or \big: what the translator reads for it, and the place after it.
fn delimiter(c: &[char], i: usize) -> (String, usize) {
    let i = after_space(c, i);
    match c.get(i) {
        Some('\\') => {
            let (word, after) = command(c, i);
            let d = match word.as_str() {
                "lvert" | "rvert" | "vert" => "|".to_string(),
                "lVert" | "rVert" | "Vert" | "|" => "\\|".to_string(),
                "lbrace" => "\\{".to_string(),
                "rbrace" => "\\}".to_string(),
                "lbrack" => "[".to_string(),
                "rbrack" => "]".to_string(),
                w => character(w).map_or_else(|| format!("\\{w} "), str::to_string),
            };
            (d, after)
        }
        Some('<') => ("\\langle ".into(), i + 1),
        Some('>') => ("\\rangle ".into(), i + 1),
        Some(&ch) => (ch.to_string(), i + 1),
        None => (".".into(), i),
    }
}

/// A row, group or argument of a formula in the translator's form. In a table (`cells`) & parts its cells; elsewhere
/// it only lines rows up and is left out.
fn maths(c: &[char], cells: bool, depth: usize) -> String {
    if depth >= MAX_DEPTH {
        return String::new();
    }
    // {a \over b}: all before it in the group over all after it.
    if let Some((k, word, after)) = infix(c) {
        let (a, b) = (maths(&c[..k], false, depth + 1), maths(&c[after..], false, depth + 1));
        return match word.as_str() {
            "over" => format!("\\frac{{{a}}}{{{b}}}"),
            "atop" => format!("\\QATOP{{{a}}}{{{b}}}"),
            "brack" => format!("[\\QATOP{{{a}}}{{{b}}}]"),
            "brace" => format!("\\{{\\QATOP{{{a}}}{{{b}}}\\}}"),
            _ => format!("\\binom{{{a}}}{{{b}}}"),
        };
    }
    let mut out = String::with_capacity(c.len() + 8);
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' => {
                let (word, after) = command(c, i);
                i = control(c, &word, after, cells, depth, &mut out);
            }
            '{' => {
                let e = closing(c, i);
                out.push_str(&format!("{{{}}}", maths(&c[i + 1..e.max(i + 1)], false, depth + 1)));
                i = e + 1;
            }
            ch @ ('^' | '_') => {
                // The preprocessor script puts \limits between an operator and its script when nothing parts them.
                out.truncate(out.trim_end().len());
                out.push(ch);
                let (part, e) = one(c, i + 1, depth);
                out.push_str(&format!("{{{part}}}"));
                i = e;
            }
            '&' => {
                out.push_str(if cells { "&" } else { " " });
                i += 1;
            }
            '~' => {
                out.push_str("\\ ");
                i += 1;
            }
            '}' | '$' => i += 1,
            '\'' => {
                // A prime, not an apostrophe: UEB writes them differently.
                out.push('′');
                i += 1;
            }
            ch if ch.is_whitespace() => {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
                i += 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

/// The first \over, \choose, \atop, \brack or \brace of a group, outside its inner groups and environments.
fn infix(c: &[char]) -> Option<(usize, String, usize)> {
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '{' => i = closing(c, i) + 1,
            '\\' => {
                let (word, after) = command(c, i);
                match word.as_str() {
                    "over" | "choose" | "atop" | "brack" | "brace" => return Some((i, word, after)),
                    "begin" => i = argument(c, after).map_or(after, |(r, e)| end_of(c, e, &text_of(c, r)).1),
                    _ => i = after,
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// One argument rewritten: a group's content, or a command with its own arguments (x_\mathrm{max}), or a character.
fn one(c: &[char], i: usize, depth: usize) -> (String, usize) {
    let i = after_space(c, i);
    match c.get(i) {
        Some('\\') => {
            let (word, after) = command(c, i);
            let mut out = String::new();
            let e = control(c, &word, after, false, depth + 1, &mut out);
            (out, e)
        }
        _ => argument(c, i).map_or((String::new(), i), |(r, e)| (maths(&c[r], false, depth + 1), e)),
    }
}

/// Words of a formula: \text{…} for the translator, with formulas inside them ($…$) read as such.
fn words(c: &[char], depth: usize) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i <= c.len() {
        let end = dollar(c, i);
        let text = plain(&c[i.min(end)..end]);
        if !text.is_empty() {
            let safe: String = text.chars().map(|ch| if "\\{}$%&#^_~".contains(ch) { ' ' } else { ch }).collect();
            out.push_str(&format!("\\text{{{safe}}}"));
        }
        if end >= c.len() {
            break;
        }
        let close = dollar(c, end + 1);
        out.push_str(&maths(&c[(end + 1).min(close)..close], false, depth + 1));
        i = close + 1;
    }
    out
}

/// Text of a formula as it reads, with the spaces at its ends.
fn plain(c: &[char]) -> String {
    let source: String = c.iter().collect();
    if !source.contains(['\\', '{', '`', '\'', '-', '~']) {
        return spaced_as(&source.split_whitespace().collect::<Vec<_>>().join(" "), &source);
    }
    let flow = reader::parse(&source.replace('~', " "));
    let text: Vec<String> = flow.blocks.iter().filter_map(|b| if let FBlock::Para(p) = b { Some(p.text()) } else { None }).collect();
    spaced_as(&text.join(" "), &source)
}

/// The text with a space before or after it where the source has one.
fn spaced_as(text: &str, source: &str) -> String {
    let blank = |ch: char| ch.is_whitespace() || ch == '~';
    let (a, b) = (source.starts_with(blank), source.ends_with(blank));
    let text = text.trim();
    if text.is_empty() {
        return if a { " ".into() } else { String::new() };
    }
    format!("{}{text}{}", if a { " " } else { "" }, if b { " " } else { "" })
}

/// A command of a formula with its arguments, written to `out`; the place after them.
fn control(c: &[char], word: &str, after: usize, cells: bool, depth: usize, out: &mut String) -> usize {
    if depth >= MAX_DEPTH {
        return after;
    }
    let skip = |i: usize| argument(c, i).map_or(i, |(_, e)| e);
    match word {
        "begin" => {
            let Some((r, e)) = argument(c, after) else { return after };
            let name = text_of(c, r);
            let (end, next) = end_of(c, e, &name);
            environment(c, &name, e, end, depth, out);
            next
        }
        "\\" | "cr" | "newline" => {
            // Rows inside a group, where there is no table: the next goes on after a comma.
            if !cells {
                out.push_str(", ");
            }
            option(c, after).filter(|_| c.get(after) == Some(&'[')).map_or(after, |(_, e)| e)
        }
        "frac" | "dfrac" | "tfrac" | "cfrac" | "nicefrac" | "sfrac" | "xfrac" | "binom" | "dbinom" | "tbinom" => {
            let i = option(c, after).map_or(after, |(_, e)| e);
            let (a, e) = one(c, i, depth);
            let (b, e) = one(c, e, depth);
            out.push_str(&format!("\\{}{{{a}}}{{{b}}}", if word.ends_with("binom") { "binom" } else { "frac" }));
            e
        }
        "sqrt" => {
            let (index, i) = option(c, after).map_or((String::new(), after), |(r, e)| (maths(&c[r], false, depth + 1), e));
            let (a, e) = one(c, i, depth);
            out.push_str(&if index.trim().is_empty() { format!("\\sqrt{{{a}}}") } else { format!("\\sqrt[{}]{{{a}}}", index.trim()) });
            e
        }
        "overset" | "stackrel" | "underset" => {
            let (a, e) = one(c, after, depth);
            let (b, e) = one(c, e, depth);
            out.push_str(&format!("\\{}{{{a}}}{{{b}}}", if word == "underset" { "underset" } else { "overset" }));
            e
        }
        "check" | "breve" | "mathring" | "dddot" | "ddddot" | "overbrace" | "underbrace" | "overbracket" | "underbracket" | "overarc" | "wideparen" | "overparen" => {
            let (a, e) = one(c, after, depth);
            let mark = match word {
                "check" => "ˇ",
                "breve" => "˘",
                "mathring" => "∘",
                "dddot" => "⋅⋅⋅",
                "ddddot" => "⋅⋅⋅⋅",
                "overbrace" => "⏞",
                "underbrace" => "⏟",
                "overbracket" => "⎴",
                "overarc" | "wideparen" | "overparen" => "⌢",
                _ => "⎵",
            };
            let side = if word.starts_with("under") { "underset" } else { "overset" };
            let marked = format!("\\{side}{{{mark}}}{{{a}}}");
            // The note of a brace stands past it: \underbrace{x}_{n}.
            let i = after_space(c, e);
            let noted = word.contains("bra") && c.get(i) == Some(if side == "underset" { &'_' } else { &'^' });
            if noted {
                let (note, e) = one(c, i + 1, depth);
                out.push_str(&format!("\\{side}{{{note}}}{{{marked}}}"));
                return e;
            }
            out.push_str(&marked);
            e
        }
        "text" | "textrm" | "textit" | "textbf" | "textsf" | "texttt" | "textup" | "textnormal" | "textsl" | "textsc" | "emph" | "mbox" | "hbox"
        | "intertext" | "shortintertext" => {
            let Some((r, e)) = argument(c, after) else { return after };
            out.push_str(&words(&c[r], depth));
            e
        }
        "operatorname" | "operatorname*" | "operatornamewithlimits" | "mathop" => {
            let Some((r, e)) = argument(c, after) else { return after };
            let inner = &c[r];
            if word == "mathop" && inner.contains(&'\\') {
                out.push_str(&format!("{{{}}}", maths(inner, false, depth + 1)));
                return e;
            }
            // Its name, with a space where the source has one of TeX's.
            let source: String = inner.iter().collect();
            let name = ["\\,", "\\;", "\\:", "\\ ", "~"].iter().fold(source, |s, gap| s.replace(gap, " "));
            out.push_str(&format!("\\mathrm{{{}}}", maths(&name.split_whitespace().collect::<Vec<_>>().join("\\ ").chars().collect::<Vec<_>>(), false, depth + 1)));
            let i = after_space(c, e);
            if !matches!(c.get(i), Some('_' | '^' | '(' | '[' | '{' | ',' | ')' | '=' | '+' | '-' | '<' | '>' | '/') | None) {
                out.push_str("\\ ");
            }
            e
        }
        "boldsymbol" | "bm" | "pmb" | "mathbfit" | "symbf" | "mathrm" | "mathnormal" | "mathit" | "mathbf" | "mathbb" | "mathcal" | "mathscr" | "mathfrak"
        | "mathsf" | "mathtt" | "Bbb" | "cal" => {
            let (a, e) = one(c, after, depth);
            let face = match word {
                "boldsymbol" | "bm" | "pmb" | "mathbfit" | "symbf" => "mathbf",
                "mathnormal" => "mathit",
                "Bbb" => "mathbb",
                "cal" => "mathcal",
                w => w,
            };
            out.push_str(&format!("\\{face}{{{a}}}"));
            e
        }
        "substack" => {
            let Some((r, e)) = argument(c, after) else { return after };
            let inner = &c[r];
            let rows: Vec<String> = split_rows(inner).into_iter().map(|r| maths(&inner[r], false, depth + 1).trim().to_string()).collect();
            out.push_str(&rows.join(", "));
            e
        }
        "left" | "right" => {
            let (d, e) = delimiter(c, after);
            out.push_str(&format!("\\{word}{d}"));
            e
        }
        "middle" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "Bigl" | "biggl" | "Biggl" | "bigr" | "Bigr" | "biggr" | "Biggr" | "bigm" | "Bigm" | "biggm"
        | "Biggm" => {
            let (d, e) = delimiter(c, after);
            if d != "." {
                out.push_str(&d);
            }
            e
        }
        "lbrace" => {
            out.push_str("\\{");
            after
        }
        "rbrace" => {
            out.push_str("\\}");
            after
        }
        "not" => {
            let Some((r, e)) = argument(c, after) else { return after };
            match negated(&text_of(c, r.clone())) {
                Some(ch) => {
                    out.push_str(ch);
                    e
                }
                None => {
                    out.push_str("\\not ");
                    after
                }
            }
        }
        "pmod" | "pod" | "mod" => {
            let (a, e) = one(c, after, depth);
            out.push_str(&match word {
                "pmod" => format!("\\ (\\text{{mod }}{a})"),
                "pod" => format!("\\ ({a})"),
                _ => format!("\\ \\text{{mod }}{a}"),
            });
            e
        }
        "tag" | "tag*" => {
            let Some((r, e)) = argument(c, after) else { return after };
            let text = words(&c[r], depth);
            out.push_str(&if word == "tag" { format!("\\qquad ({text})") } else { format!("\\qquad {text}") });
            e
        }
        "prescript" => {
            let (a, e) = one(c, after, depth);
            let (b, e) = one(c, e, depth);
            let (x, e) = one(c, e, depth);
            out.push_str(&format!("{{}}^{{{a}}}_{{{b}}}{x}"));
            e
        }
        "sideset" => {
            let (a, e) = one(c, after, depth);
            let (b, e) = one(c, e, depth);
            let (x, e) = one(c, e, depth);
            out.push_str(&format!("{a}{x}{b}"));
            e
        }
        "bcancel" | "xcancel" | "sout" | "cancel" => {
            let (a, e) = one(c, after, depth);
            out.push_str(&format!("\\cancel{{{a}}}"));
            e
        }
        "cancelto" => {
            let (to, e) = one(c, after, depth);
            let (a, e) = one(c, e, depth);
            out.push_str(&format!("\\cancel{{{a}}}\\to {to}"));
            e
        }
        "textcolor" | "colorbox" => {
            let i = option(c, after).map_or(after, |(_, e)| e);
            let (a, e) = one(c, skip(i), depth);
            out.push_str(&a);
            e
        }
        "boxed" | "fbox" | "ensuremath" | "mathclap" | "mathllap" | "mathrlap" | "smash" | "mathinner" | "mathbin" | "mathrel" | "mathord" | "mathopen"
        | "mathclose" | "mathpunct" => {
            let i = option(c, after).map_or(after, |(_, e)| e);
            let (a, e) = one(c, i, depth);
            out.push_str(&a);
            e
        }
        "label" | "color" | "phantom" | "hphantom" | "vphantom" | "vspace" | "vspace*" | "hspace" | "hspace*" | "footnotemark" => {
            if word.starts_with("hspace") {
                out.push_str("\\ ");
            }
            skip(option(c, after).map_or(after, |(_, e)| e))
        }
        "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle" | "nonumber" | "notag" | "mathstrut" | "strut" | "allowbreak" | "nobreak"
        | "hline" | "relax" | "noindent" | "centering" | "hfill" | "null" | "protect" | "bf" | "rm" | "it" | "bfseries" | "rmfamily"
        | "small" | "footnotesize" | "large" | "Large" | "tiny" | "scriptsize" | "normalsize" | "/" | "!" | "-" | "negthinspace" => after,
        // The translator writes a dash for \_.
        "_" => {
            out.push_str("\\U{005F}");
            after
        }
        "limits" | "nolimits" | "bmod" => {
            out.push_str(&format!("\\{word} "));
            after
        }
        w if arrow(w).is_some() => {
            let (under, i) = option(c, after).map_or((String::new(), after), |(r, e)| (maths(&c[r], false, depth + 1), e));
            let (over, e) = one(c, i, depth);
            let mut made = arrow(w).unwrap_or_default().to_string();
            for (side, note) in [("underset", under), ("overset", over)] {
                if !note.trim().is_empty() {
                    made = format!("\\{side}{{{note}}}{{{made}}}");
                }
            }
            out.push_str(&made);
            e
        }
        "," | "thinspace" | ";" | ":" | ">" | " " | "medspace" | "thickspace" | "enspace" | "quad" | "qquad" => {
            // TeX's thin space shows no space in braille; the wide ones do.
            if !matches!(word, "," | "thinspace" | ":" | ">" | "medspace") {
                out.push_str(if word == "qquad" || word == "quad" { "\\quad " } else { "\\ " });
            }
            after
        }
        "num" | "si" | "unit" | "SI" | "qty" | "ang" => quantity(c, word, after, out),
        "ce" => {
            let Some((r, e)) = argument(c, after) else { return after };
            chemistry(&c[r], out);
            e
        }
        _ => {
            if let Some(ch) = character(word) {
                out.push_str(ch);
            } else if known(word) {
                out.push('\\');
                out.push_str(word);
                if word.ends_with(|ch: char| ch.is_ascii_alphabetic()) {
                    out.push(' ');
                }
            } else {
                // A symbol the general reader knows; else the command's name, so nothing goes missing unseen.
                let linear = reader::latex_to_linear(&format!("\\{word}"));
                let mut chars = linear.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) if !ch.is_ascii() => out.push(ch),
                    _ => out.push_str(&format!("\\backslash \\mathrm{{{word}}}\\ ")),
                }
            }
            after
        }
    }
}

fn environment(c: &[char], name: &str, e: usize, end: usize, depth: usize, out: &mut String) {
    let kind = name.trim_end_matches('*');
    let body = |start: usize, cells: bool| -> Vec<String> {
        let inner = &c[start.min(end)..end];
        split_rows(inner).into_iter().map(|r| maths(&inner[r], cells, depth + 1).trim().to_string()).filter(|r| !r.is_empty()).collect()
    };
    let array = |left: &str, rows: Vec<String>, right: &str| -> String {
        let columns = rows.iter().map(|r| r.matches('&').count() + 1).max().unwrap_or(1);
        format!("\\left{left}\\begin{{array}}{{{}}}{}\\end{{array}}\\right{right}", "c".repeat(columns), rows.join("\\\\ "))
    };
    let start = option(c, e).map_or(e, |(_, e)| e);
    match kind {
        "cases" | "dcases" => out.push_str(&array("\\{", body(e, true), ".")),
        "rcases" | "drcases" => out.push_str(&array(".", body(e, true), "\\}")),
        "pmatrix" | "psmallmatrix" => out.push_str(&array("(", body(start, true), ")")),
        "bmatrix" | "bsmallmatrix" => out.push_str(&array("[", body(start, true), "]")),
        "Bmatrix" | "Bsmallmatrix" => out.push_str(&array("\\{", body(start, true), "\\}")),
        "vmatrix" | "vsmallmatrix" => out.push_str(&array("|", body(start, true), "|")),
        "Vmatrix" | "Vsmallmatrix" => out.push_str(&array("\\|", body(start, true), "\\|")),
        "matrix" | "smallmatrix" => out.push_str(&array(".", body(start, true), ".")),
        "array" | "subarray" => {
            let start = argument(c, start).map_or(start, |(_, e)| e);
            let rows = body(start, true);
            // Its own \left and \right stand round it already.
            if out.trim_end().ends_with(['(', '[', '|', '{', '.']) && out.contains("\\left") {
                let columns = rows.iter().map(|r| r.matches('&').count() + 1).max().unwrap_or(1);
                out.push_str(&format!("\\begin{{array}}{{{}}}{}\\end{{array}}", "c".repeat(columns), rows.join("\\\\ ")));
            } else {
                out.push_str(&array(".", rows, "."));
            }
        }
        // Rows of formulas inside a formula: a table of one column.
        k if ROWS.contains(&k) => {
            let rows = body(content(c, name, e, end), false);
            let bare = rows.len() == 1;
            out.push_str(&if bare { rows.concat() } else if out.trim_end().ends_with(['(', '[', '|', '{', '.']) && out.contains("\\left") {
                format!("\\begin{{array}}{{c}}{}\\end{{array}}", rows.join("\\\\ "))
            } else {
                array(".", rows, ".")
            });
        }
        _ => out.push_str(&body(e, false).join(", ")),
    }
}

/// siunitx: a number, a unit, or both with a space between them.
fn quantity(c: &[char], word: &str, after: usize, out: &mut String) -> usize {
    let mut e = option(c, after).map_or(after, |(_, e)| e);
    let part = |e: &mut usize| -> Vec<char> {
        let Some((r, next)) = argument(c, *e) else { return Vec::new() };
        *e = next;
        c[r].to_vec()
    };
    if matches!(word, "num" | "SI" | "qty" | "ang") {
        let number: String = part(&mut e).iter().collect();
        out.push_str(number.trim());
        if word == "ang" {
            out.push('°');
        }
    }
    if matches!(word, "si" | "unit" | "SI" | "qty") {
        if word == "SI" || word == "qty" {
            out.push_str("\\ ");
        }
        let unit = part(&mut e);
        let mut i = 0;
        while i < unit.len() {
            if unit[i] != '\\' {
                out.push(if unit[i] == '.' { '⋅' } else { unit[i] });
                i += 1;
                continue;
            }
            let (name, next) = command(&unit, i);
            i = next;
            let short = unit_sign(&name);
            if short.is_empty() {
                out.push_str(&name);
            } else {
                out.push_str(short);
            }
        }
    }
    e
}

/// The sign of a siunitx unit, prefix or power; empty for one not listed, which is written by its name.
fn unit_sign(name: &str) -> &'static str {
    match name {
        "metre" | "meter" | "milli" => "m",
        "gram" => "g",
        "second" => "s",
        "ampere" => "A",
        "kelvin" => "K",
        "mole" => "mol",
        "candela" => "cd",
        "hertz" => "Hz",
        "newton" => "N",
        "pascal" => "Pa",
        "joule" => "J",
        "watt" => "W",
        "coulomb" => "C",
        "volt" => "V",
        "farad" => "F",
        "ohm" => "Ω",
        "siemens" => "S",
        "tesla" => "T",
        "weber" => "Wb",
        "henry" => "H",
        "litre" | "liter" => "L",
        "minute" => "min",
        "hour" => "h",
        "day" => "d",
        "electronvolt" => "eV",
        "degreeCelsius" | "celsius" => "°C",
        "degree" => "°",
        "percent" => "\\%",
        "bar" => "bar",
        "tonne" => "t",
        "kilo" => "k",
        "mega" => "M",
        "giga" => "G",
        "tera" => "T",
        "hecto" => "h",
        "deci" => "d",
        "centi" => "c",
        "micro" => "µ",
        "nano" => "n",
        "pico" => "p",
        "femto" => "f",
        "kilogram" | "kg" => "kg",
        "per" => "/",
        "squared" => "^{2}",
        "cubed" => "^{3}",
        "square" | "cubic" => "\\ ",
        _ => "",
    }
}

/// mhchem's \ce: numbers after an element or a bracket are lowered, -> and <=> are arrows.
fn chemistry(c: &[char], out: &mut String) {
    let mut i = 0;
    let mut lowered = false;
    while i < c.len() {
        let rest: String = c[i..c.len().min(i + 3)].iter().collect();
        if rest.starts_with("<=>") {
            out.push_str("\\rightleftharpoons ");
            i += 3;
        } else if rest.starts_with("->") {
            out.push_str("\\to ");
            i += 2;
        } else if c[i].is_ascii_digit() && lowered {
            let e = (i..c.len()).find(|&k| !c[k].is_ascii_digit()).unwrap_or(c.len());
            out.push_str(&format!("_{{{}}}", text_of(c, i..e)));
            i = e;
        } else if c[i] == '^' {
            let (r, e) = argument(c, i + 1).unwrap_or((i..i, i + 1));
            // Without braces the charge runs to the next space.
            let (r, e) = if c.get(i + 1) == Some(&'{') { (r, e) } else {
                let e = (i + 1..c.len()).find(|&k| c[k].is_whitespace()).unwrap_or(c.len());
                (i + 1..e, e)
            };
            out.push_str(&format!("^{{{}}}", text_of(c, r)));
            i = e;
        } else {
            lowered = c[i].is_ascii_alphabetic() || matches!(c[i], ')' | ']');
            out.push(c[i]);
            i += 1;
            continue;
        }
        lowered = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formula(source: &str) -> String {
        rows(&source.chars().collect::<Vec<_>>()).join(" | ")
    }

    #[test]
    fn listings_keep_their_lines() {
        let html = read(b"\\begin{document}\nx\n\\begin{verbatim}\nint a;\n  b(<1);\n\\end{verbatim}\n\\end{document}").html;
        assert!(html.contains("<pre><code>int a;\n  b(&lt;1);</code></pre>"), "{html}");
    }

    #[test]
    fn numbered_items() {
        let numbers = |body: &str| {
            let html = read(format!("\\begin{{document}}\n{body}\n\\end{{document}}").as_bytes()).html;
            html.split("bc:number=\"").skip(1).map(|p| p.split('"').next().unwrap_or("").to_string()).collect::<Vec<_>>()
        };
        assert_eq!(
            numbers("\\begin{enumerate}\\item a\\begin{enumerate}\\item b\\item c\\begin{itemize}\\item d\\end{itemize}\\end{enumerate}\\item[*] e\\item f\\end{enumerate}"),
            ["1.", "(a)", "(b)", "*", "2."]
        );
        assert_eq!(numbers("\\begin{enumerate}[label=(\\roman*), start=3]\\item a\\item b\\end{enumerate}\nx\n\\begin{enumerate}[resume]\\item c\\end{enumerate}"), ["(iii)", "(iv)", "5."]);
        assert_eq!(numbers("\\begin{enumerate}[A)]\\setcounter{enumi}{2}\\item a\\end{enumerate}\\begin{enumerate}[nosep]\\item b\\end{enumerate}"), ["C)", "1."]);
        assert_eq!(numbers("\\renewcommand{\\labelenumi}{\\textbf{\\Alph{enumi}.}}\\begin{enumerate}\\item a\\end{enumerate}"), ["A."]);
    }

    #[test]
    fn formulas_take_the_translators_form() {
        assert_eq!(formula(r"\label{a} x_\mathrm{max}^2"), r"\(x_{\mathrm{max}}^{2}\)");
        assert_eq!(formula(r"\begin{split}a&=b\\[2pt]&=c\end{split}"), r"\(a =b\) | \(=c\)");
        assert_eq!(formula(r"\begin{cases}1&x\\0\end{cases}"), r"\(\left\{\begin{array}{cc}1&x\\ 0\end{array}\right.\)");
        assert_eq!(formula(r"\left(\begin{array}{l}a\\b\end{array}\right)"), r"\(\left(\begin{array}{c}a\\ b\end{array}\right)\)");
        assert_eq!(formula(r"\sum_{\substack{i<j\\k}} x \not= y"), r"\(\sum_{i<j, k} x ≠ y\)");
        assert_eq!(formula(r"\unheard{x}"), r"\(\backslash \mathrm{unheard}\ {x}\)");
        assert_eq!(formula(r"\SI{5}{\kilo\gram\per\metre\cubed} \ce{H2O}"), r"\(5\ kg/m^{3} H_{2}O\)");
        assert_eq!(formula(r"\oiiint x \varointclockwise y \ointctrclockwise z"), r"\(∰ x ∲ y ∳ z\)");
        assert_eq!(formula(r"step\_num \overarc{AB}"), r"\(step\U{005F}num \overset{⌢}{AB}\)");
        assert_eq!(formula("  "), "");
    }

    /// Unclosed groups and environments, commands that call one another and very deep nesting come to an end.
    #[test]
    fn broken_files_come_to_an_end() {
        for source in [
            r"\", r"$", r"$$", r"\(", r"\[x", r"\begin{align}x&", r"\begin{", r"{$x}", r"$\frac{$", r"$\left$", r"$x^$", r"$\begin{cases}$", r"\verb", r"\verb|x",
            r"\newcommand", r"\newcommand{\a}[1]{", r"\newcommand{\a}{\b}\newcommand{\b}{\a\a}\a", r"\def\x#1{\x{#1}}\x y", r"\newenvironment{e}{\begin{e}}{\end{e}}\begin{e}",
            r"\title{", r"\begin{tabular}", r"$\not$ $\SI$ $\ce{^}$ $\overset{a}$", "",
        ] {
            let _ = read(source.as_bytes());
        }
        let deep = format!("${}x{}$", r"\frac{".repeat(3000), "}".repeat(3000));
        assert_eq!(read(deep.as_bytes()).formulas.len(), 1);
        let grows = format!(r"{}\a", (b'a'..b'y').map(|c| format!(r"\newcommand{{\{}}}{{\{n}\{n}\{n}}}", c as char, n = (c + 1) as char)).collect::<String>());
        let _ = read(grows.as_bytes());
        assert_eq!(read(b"caf\xe9").html.contains("caf\u{e9}"), true);
    }
}
