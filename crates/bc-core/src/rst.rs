//! reStructuredText import (plan line D23, BrailleCraft's own addition): the text as HTML with its formulas apart
//! (`latex::Text`), the path a Markdown file takes. The rules are docutils' reStructuredText specification, with the
//! directives and roles of Sphinx that carry text.

use std::collections::HashMap;

use crate::web_page::{kept_lines, Kind};
use crate::latex::Text;
use crate::xmldoc::{escaped, unwrapped};

/// How deep blocks in blocks are followed.
const DEPTH: usize = 40;

/// What a file gives: its text and the names of the files it takes in, which are not read.
pub struct Read {
    pub text: Text,
    pub missing: Vec<String>,
}

pub fn read(source: &str) -> Read {
    let lines: Vec<String> = source.lines().map(untabbed).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut r = Reader { text: Text::marked(source), titles: Vec::new(), names: Names::default(), missing: Vec::new() };
    r.names.collect(&lines);
    let html = r.blocks(&lines, 0);
    r.text.html = html;
    Read { text: r.text, missing: r.missing }
}

/// A line with its tabs as spaces to every eighth column, and no spaces at its end.
fn untabbed(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in line.trim_end().chars() {
        if c == '\t' {
            let to = 8 - column % 8;
            out.extend(std::iter::repeat_n(' ', to));
            column += to;
        } else {
            out.push(if matches!(c, '\u{b}' | '\u{c}') { ' ' } else { c });
            column += 1;
        }
    }
    out
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The lines without the indent they have in common, and without blank lines at their ends.
fn dedented<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let least = lines.iter().filter(|l| !l.is_empty()).map(|l| indent(l)).min().unwrap_or(0);
    let mut out: Vec<&str> = lines.iter().map(|l| l.get(least..).unwrap_or("")).collect();
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let blank = out.iter().take_while(|l| l.is_empty()).count();
    out.split_off(blank)
}

/// The end of the lines from `at` on that are blank or indented by `by` or more, without the blank ones at the end.
fn indented_to(lines: &[&str], at: usize, by: usize) -> usize {
    let mut end = at;
    for (k, l) in lines.iter().enumerate().skip(at) {
        if !l.is_empty() {
            if indent(l) < by {
                break;
            }
            end = k + 1;
        }
    }
    end
}

/// The character of a line that is one punctuation character repeated.
fn rule(line: &str) -> Option<char> {
    let c = line.chars().next().filter(char::is_ascii_punctuation)?;
    line.chars().all(|d| d == c).then_some(c)
}

fn width(text: &str) -> usize {
    text.chars().map(|c| if matches!(u32::from(c), 0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60) { 2 } else { 1 }).sum()
}

/// A name as references compare it.
fn key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

// ------------------------------------------------------------------ names

/// What the text refers to by name.
#[derive(Default)]
struct Names {
    /// The addresses of the targets.
    targets: HashMap<String, String>,
    /// The addresses of the nameless targets, in order, and how many were used.
    nameless: Vec<String>,
    nameless_used: usize,
    substitutions: HashMap<String, String>,
    /// The marks of the footnotes: those numbered on their own by their label, and the nameless ones in order.
    notes: HashMap<String, String>,
    numbered: Vec<String>,
    numbered_used: usize,
    /// The star marks used so far, by references and by the notes themselves.
    starred: usize,
    starred_used: usize,
}

const STARS: [&str; 10] = ["*", "†", "‡", "§", "¶", "#", "♠", "♥", "♦", "♣"];

fn star(n: usize) -> String {
    STARS[n % STARS.len()].repeat(n / STARS.len() + 1)
}

impl Names {
    fn collect(&mut self, lines: &[&str]) {
        let mut wanted: Vec<Option<String>> = Vec::new();
        let mut taken: Vec<String> = Vec::new();
        for (k, line) in lines.iter().enumerate() {
            let bare = line.trim_start();
            let by = indent(line);
            if let Some(address) = bare.strip_prefix("__ ") {
                self.nameless.push(address.trim().to_string());
                continue;
            }
            let Some(rest) = bare.strip_prefix(".. ") else { continue };
            let more = || -> String { lines[k + 1..indented_to(lines, k + 1, by + 1).max(k + 1)].iter().take_while(|l| !l.is_empty()).map(|l| l.trim()).collect::<Vec<_>>().join(" ") };
            if let Some(address) = rest.strip_prefix("__:") {
                self.nameless.push(address.trim().to_string() + &more().replace(' ', ""));
            } else if let Some(target) = rest.strip_prefix('_') {
                let split = match target.strip_prefix('`') {
                    Some(quoted) => quoted.split_once("`:"),
                    None => colon(target),
                };
                if let Some((name, address)) = split {
                    self.targets.insert(key(&name.replace('\\', "")), address.trim().to_string() + &more().replace(' ', ""));
                }
            } else if let Some((name, rest)) = rest.strip_prefix('|').and_then(|r| r.split_once('|')) {
                let (kind, text) = rest.split_once("::").unwrap_or(("", rest));
                let text = match kind.trim() {
                    "replace" => format!("{} {}", text.trim(), more()),
                    "unicode" => unicode(&format!("{} {}", text.trim(), more())),
                    "image" => more().split_once(":alt:").map_or_else(|| name.to_string(), |(_, a)| a.split(" :").next().unwrap_or("").to_string()),
                    _ => String::new(),
                };
                self.substitutions.insert(key(name), text.trim().to_string());
            } else if let Some(label) = note_label(rest) {
                match label.strip_prefix('#') {
                    Some(label) => wanted.push(Some(label.to_string())),
                    None if label == "*" => {}
                    None => taken.push(label.to_string()),
                }
            }
        }
        // The numbers written in the file are left free.
        let mut next = 1;
        for label in wanted.into_iter().flatten() {
            while taken.contains(&next.to_string()) {
                next += 1;
            }
            if label.is_empty() {
                self.numbered.push(next.to_string());
            } else {
                self.notes.insert(label.to_lowercase(), next.to_string());
            }
            next += 1;
        }
    }
}

/// Splits at the first colon that ends a target's name.
fn colon(target: &str) -> Option<(&str, &str)> {
    let mut from = 0;
    while let Some(at) = target[from..].find(':').map(|k| from + k) {
        let after = &target[at + 1..];
        if !target[..at].ends_with('\\') && (after.is_empty() || after.starts_with(' ')) {
            return Some((&target[..at], after));
        }
        from = at + 1;
    }
    None
}

/// The label of a footnote or citation ("[1] text").
fn note_label(rest: &str) -> Option<&str> {
    let (label, after) = rest.strip_prefix('[')?.split_once(']')?;
    let named = |l: &str| l.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '+'));
    ((after.is_empty() || after.starts_with(' ')) && !label.is_empty() && (label == "*" || named(label.strip_prefix('#').unwrap_or(label)))).then_some(label)
}

/// The text of a unicode directive: character codes and words.
fn unicode(text: &str) -> String {
    let text = text.split(" .. ").next().unwrap_or("");
    let text = text.split(" :").next().unwrap_or("");
    text.split_whitespace()
        .map(|w| {
            let code = ["0x", "0X", "U+", "u+", "\\u", "\\x", "x", "&#x"].iter().find_map(|p| w.strip_prefix(p)).map(|h| u32::from_str_radix(h.trim_end_matches(';'), 16));
            let code = code.or_else(|| w.bytes().all(|b| b.is_ascii_digit()).then(|| w.parse())).and_then(Result::ok);
            code.and_then(char::from_u32).map_or_else(|| w.to_string(), String::from)
        })
        .collect()
}

// ------------------------------------------------------------------ blocks

struct Reader {
    text: Text,
    /// The kinds of title met so far, the outermost first: the character, and whether a line stands above too.
    titles: Vec<(char, bool)>,
    names: Names,
    missing: Vec<String>,
}

/// The marker of a list item: the kind of the list, the value it counts, and the length up to the item's text.
fn enumerator(line: &str) -> Option<(String, Vec<i64>, usize)> {
    let (open, rest) = line.strip_prefix('(').map_or((false, line), |r| (true, r));
    let end = rest.find(['.', ')'])?;
    let (value, close) = (&rest[..end], &rest[end..=end]);
    let after = &rest[end + 1..];
    if (open && close != ")") || !(after.is_empty() || after.starts_with(' ')) || value.is_empty() {
        return None;
    }
    let values = if value == "#" {
        vec![-1]
    } else if value.bytes().all(|b| b.is_ascii_digit()) {
        vec![value.parse().ok()?]
    } else {
        let mut all = Vec::new();
        if value.len() == 1 && value.as_bytes()[0].is_ascii_alphabetic() {
            all.push(i64::from(value.to_ascii_lowercase().as_bytes()[0] - b'a') + 1);
        }
        let same = value.bytes().all(|b| b.is_ascii_lowercase()) || value.bytes().all(|b| b.is_ascii_uppercase());
        all.extend(same.then(|| (1..200).find(|n| crate::word::roman(*n).eq_ignore_ascii_case(value))).flatten());
        all
    };
    let text = after.len() - after.trim_start().len();
    let marker = line.len() - after.len() + if after.is_empty() { 1 } else { text };
    (!values.is_empty()).then(|| (format!("{open}{close}"), values, marker))
}

/// The numbered list that begins with the item `line`: how it counts, how a number is written and the first number.
fn counted(line: &str, form: &str, values: &[i64]) -> String {
    let value = line.trim_start_matches('(').split(['.', ')']).next().unwrap_or("");
    let upper = value.starts_with(|c: char| c.is_ascii_uppercase());
    let first = values.first().copied().unwrap_or(1);
    let (kind, first) = if value == "#" {
        (Kind::Decimal, 1)
    } else if value.bytes().all(|b| b.is_ascii_digit()) {
        (Kind::Decimal, first)
    } else if value.len() == 1 && !value.eq_ignore_ascii_case("i") {
        (if upper { Kind::Upper } else { Kind::Lower }, first)
    } else {
        // An "i" alone is a roman one.
        (if upper { Kind::UpperRoman } else { Kind::LowerRoman }, values.last().copied().unwrap_or(1))
    };
    let form = match form {
        "true)" => "(%)",
        "false)" => "%)",
        _ => "%.",
    };
    crate::web_page::numbered(kind, form, first)
}

fn bullet(line: &str) -> Option<(char, usize)> {
    let c = line.chars().next().filter(|c| matches!(c, '*' | '+' | '-' | '•' | '‣' | '⁃'))?;
    let after = &line[c.len_utf8()..];
    (after.is_empty() || after.starts_with(' ')).then(|| (c, c.len_utf8() + (after.len() - after.trim_start().len()).max(1)))
}

/// A field's name and the rest of its line (":name: text").
fn field(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(':').filter(|r| !r.starts_with([':', ' ']))?;
    let mut from = 0;
    while let Some(at) = rest[from..].find(':').map(|k| from + k) {
        let after = &rest[at + 1..];
        // A role at the start of a paragraph is no field.
        if after.starts_with('`') {
            return None;
        }
        if !rest[..at].ends_with('\\') && (after.is_empty() || after.starts_with(' ')) {
            return Some((&rest[..at], after.trim_start()));
        }
        from = at + 1;
    }
    None
}

/// The options at the start of a line and what follows them ("-f FILE, --file=FILE  text").
fn option(line: &str) -> Option<(&str, &str)> {
    let (options, text) = line.split_once("  ").unwrap_or((line, ""));
    let one = |o: &str| {
        let mut words = o.trim().split(' ');
        let name = words.next().unwrap_or("");
        let named = name.strip_prefix("--").or_else(|| name.strip_prefix('-')).or_else(|| name.strip_prefix('+')).or_else(|| name.strip_prefix('/')).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '?'));
        named && words.next().is_none_or(|w| w.starts_with(|c: char| c == '<' || c.is_ascii_alphabetic())) && words.next().is_none()
    };
    options.split(", ").all(one).then_some((options, text.trim_start()))
}

/// Whether a line of a table's border in "=" ("====  ===").
fn border(line: &str) -> bool {
    line.starts_with('=') && line.contains(" =") && line.bytes().all(|b| matches!(b, b'=' | b' '))
}

pub(crate) fn paragraph(html: &str) -> String {
    if html.trim().is_empty() { String::new() } else { format!("<p>{}</p>\n", html.trim()) }
}

/// The paragraphs a bold run leads.
fn led(title: &str, blocks: &str) -> String {
    match blocks.strip_prefix("<p>") {
        Some(rest) => format!("<p><strong>{title}</strong> {rest}"),
        None => format!("<p><strong>{title}</strong></p>\n{blocks}"),
    }
}

impl Reader {
    fn blocks(&mut self, lines: &[&str], depth: usize) -> String {
        let mut out = String::new();
        let mut at = 0;
        if depth > DEPTH {
            return paragraph(&escaped(&lines.join(" ")));
        }
        while at < lines.len() {
            let line = lines[at];
            if line.is_empty() {
                at += 1;
                continue;
            }
            // A title with a line above it may be indented.
            if let Some((c, over, text, end)) = title(lines, at) {
                let place = self.titles.iter().position(|t| *t == (c, over)).unwrap_or_else(|| {
                    self.titles.push((c, over));
                    self.titles.len() - 1
                });
                let level = (place + 1).min(6);
                let text = self.inline(text);
                out.push_str(&format!("<h{level}>{text}</h{level}>\n"));
                at = end;
                continue;
            }
            if indent(line) > 0 {
                let end = indented_to(lines, at, 1);
                out.push_str(&self.quotation(&dedented(&lines[at..end]), depth));
                at = end;
                continue;
            }
            if rule(line).is_some() && line.len() >= 4 && lines.get(at + 1).is_none_or(|l| l.is_empty()) {
                out.push_str("<hr/>\n");
                at += 1;
                continue;
            }
            at = self.block(lines, at, depth, &mut out);
        }
        out
    }

    /// The block that begins at `at`; the place after it.
    fn block(&mut self, lines: &[&str], at: usize, depth: usize, out: &mut String) -> usize {
        let line = lines[at];
        if line == ".." || line.starts_with(".. ") {
            let rest = line[2..].trim_start();
            // An empty comment does not take the block after it.
            if rest.is_empty() && lines.get(at + 1).is_none_or(|l| l.is_empty()) {
                return at + 1;
            }
            let end = indented_to(lines, at + 1, 1).max(at + 1);
            self.explicit(rest, &lines[at + 1..end], depth, out);
            return end;
        }
        if line.starts_with("__ ") {
            return at + 1;
        }
        if let Some((c, _)) = bullet(line) {
            let mut items = String::new();
            let mut k = at;
            while let Some((_, by)) = lines.get(k).and_then(|l| bullet(l)).filter(|(d, _)| *d == c) {
                let (inside, end) = item(lines, k, by);
                items.push_str(&self.item("", &inside, depth));
                k = skip_blank(lines, end);
            }
            out.push_str(&format!("<ul>{items}</ul>\n"));
            return k;
        }
        if let Some((kind, mut values, _)) = enumerator(line).filter(|(_, _, by)| lines.get(at + 1).is_none_or(|n| n.is_empty() || indent(n) >= *by || enumerator(n).is_some())) {
            let mut items = String::new();
            let mut k = at;
            let tag = counted(line, &kind, &values);
            while let Some((_, these, by)) = lines.get(k).and_then(|l| enumerator(l)).filter(|(d, these, _)| *d == kind && (k == at || these.iter().any(|v| *v == -1 || values.contains(&(v - 1))))) {
                values = these;
                let (inside, end) = item(lines, k, by);
                items.push_str(&self.item("", &inside, depth));
                k = skip_blank(lines, end);
            }
            out.push_str(&format!("<{tag}>{items}</ol>\n"));
            return k;
        }
        if field(line).is_some() {
            let mut k = at;
            while let Some((name, first)) = lines.get(k).and_then(|l| field(l)) {
                let end = indented_to(lines, k + 1, 1).max(k + 1);
                let mut inside = vec![first];
                inside.extend(dedented(&lines[k + 1..end]));
                let text = self.blocks(&dedented(&inside), depth + 1);
                // A field with no text tells a program something (":orphan:").
                if !text.is_empty() {
                    let name = self.inline(name);
                    out.push_str(&led(&format!("{name}:"), &text));
                }
                k = skip_blank(lines, end);
            }
            return k;
        }
        if option(line).is_some_and(|(_, text)| !text.is_empty() || lines.get(at + 1).is_some_and(|n| indent(n) > 0)) {
            let mut items = String::new();
            let mut k = at;
            while let Some((options, first)) = lines.get(k).and_then(|l| option(l)) {
                let end = indented_to(lines, k + 1, 1).max(k + 1);
                let mut inside = vec![first];
                inside.extend(dedented(&lines[k + 1..end]));
                items.push_str(&self.item(&format!("<code>{}</code> ", escaped(options)), &dedented(&inside), depth));
                k = skip_blank(lines, end);
            }
            out.push_str(&format!("<ul>{items}</ul>\n"));
            return k;
        }
        let blank = at + lines[at..].iter().position(|l| l.is_empty()).unwrap_or(lines.len() - at);
        if line.starts_with(">>>") {
            out.push_str(&kept_lines(&escaped(&lines[at..blank].join("\n")), true));
            return blank;
        }
        if line == "|" || line.starts_with("| ") {
            let mut said: Vec<String> = Vec::new();
            for l in &lines[at..blank] {
                match (l.strip_prefix('|'), said.last_mut()) {
                    (Some(text), _) => said.push(text.get(1..).unwrap_or("").to_string()),
                    (None, Some(last)) => last.push_str(&format!(" {}", l.trim())),
                    _ => {}
                }
            }
            let said: Vec<String> = said.iter().map(|l| "\u{a0}".repeat(indent(l)) + &self.inline(l.trim_start())).collect();
            out.push_str(&paragraph(&said.join("<br/>")));
            return blank;
        }
        if line.starts_with("+-") && line.ends_with('+') {
            if let Some(cells) = grid(&lines[at..blank]) {
                out.push_str(&self.table(&cells, depth));
                return blank;
            }
        }
        if border(line) {
            if let Some((cells, end)) = simple(lines, at) {
                out.push_str(&self.table(&cells, depth));
                return end;
            }
        }
        // A line with an indented one right after it is a term.
        if lines.get(at + 1).is_some_and(|n| indent(n) > 0) && !line.ends_with("::") {
            let mut items = String::new();
            let mut k = at;
            while lines.get(k).is_some_and(|l| !l.is_empty() && indent(l) == 0) && lines.get(k + 1).is_some_and(|n| indent(n) > 0) && !lines[k].starts_with(".. ") {
                let end = indented_to(lines, k + 1, 1);
                let term: Vec<String> = lines[k].split(" : ").map(|p| self.inline(p.trim())).collect();
                items.push_str(&self.item(&format!("<strong>{}</strong> ", term.join(", ")), &dedented(&lines[k + 1..end]), depth));
                k = skip_blank(lines, end);
            }
            out.push_str(&format!("<ul>{items}</ul>\n"));
            return k;
        }
        // A paragraph: to the blank line, or to an indented line.
        let end = at + 1 + lines[at + 1..blank].iter().position(|l| indent(l) > 0).unwrap_or(blank - at - 1);
        let text = lines[at..end].join("\n");
        let Some(before) = text.strip_suffix("::") else {
            let text = self.inline(&text);
            out.push_str(&paragraph(&text));
            return end;
        };
        let text = if before.is_empty() || before.ends_with([' ', '\n']) { before.trim_end().to_string() } else { format!("{before}:") };
        let text = self.inline(&text);
        out.push_str(&paragraph(&text));
        // What follows is kept as it is: an indented block, or lines that begin with one same mark.
        let from = skip_blank(lines, end);
        let mut to = indented_to(lines, from, 1);
        if to <= from {
            let mark = lines.get(from).and_then(|l| l.chars().next()).filter(char::is_ascii_punctuation);
            to = from + mark.map_or(0, |c| lines[from..].iter().take_while(|l| l.starts_with(c)).count());
        }
        let kept = dedented(&lines[from.min(to)..to]);
        out.push_str(&kept_lines(&escaped(&kept.join("\n")), true));
        if kept.is_empty() { end } else { to }
    }

    fn item(&mut self, lead: &str, lines: &[&str], depth: usize) -> String {
        let inside = self.blocks(lines, depth + 1);
        format!("<li>{lead}{}</li>\n", unwrapped(&inside).trim_end())
    }

    fn quotation(&mut self, lines: &[&str], depth: usize) -> String {
        let inside = self.blocks(lines, depth + 1);
        if inside.is_empty() { inside } else { format!("<blockquote>{inside}</blockquote>\n") }
    }

    /// The rows of a table: each cell's lines, None where another cell reaches; and how many rows are its head.
    fn table(&mut self, (rows, head): &(Rows, usize), depth: usize) -> String {
        let mut out = String::from("<table>\n");
        for (k, row) in rows.iter().enumerate() {
            let tag = if k < *head { "th" } else { "td" };
            out.push_str("<tr>");
            for cell in row {
                let lines: Vec<&str> = cell.iter().flatten().map(|l| l.trim_end()).collect();
                let text = self.blocks(&dedented(&lines), depth + 1);
                out.push_str(&format!("<{tag}>{}</{tag}>", crate::idml::flat(&text.replace("<hr/>", ""))));
            }
            out.push_str("</tr>\n");
        }
        out + "</table>\n"
    }

    // -------------------------------------------------------------- explicit markup

    fn explicit(&mut self, first: &str, more: &[&str], depth: usize, out: &mut String) {
        if first.starts_with('_') && (first.starts_with("__:") || first.starts_with("_`") || colon(&first[1..]).is_some()) {
            return;
        }
        if first.starts_with('|') {
            return;
        }
        if let Some(label) = note_label(first) {
            let mark = match label.strip_prefix('#') {
                Some("") => {
                    let mark = self.names.numbered.first().cloned().unwrap_or_default();
                    // The definitions come in the order they were numbered in.
                    if !self.names.numbered.is_empty() {
                        self.names.numbered.rotate_left(1);
                    }
                    mark
                }
                Some(label) => self.names.notes.get(&label.to_lowercase()).cloned().unwrap_or_default(),
                None if label == "*" => {
                    self.names.starred_used += 1;
                    star(self.names.starred_used - 1)
                }
                None => label.to_string(),
            };
            let mut inside = vec![first[label.len() + 2..].trim_start()];
            inside.extend(dedented(more));
            let text = self.blocks(&dedented(&inside), depth + 1);
            match text.strip_prefix("<p>") {
                Some(rest) => out.push_str(&format!("<p>{} {rest}", escaped(&mark))),
                None => out.push_str(&format!("<p>{}</p>\n{text}", escaped(&mark))),
            }
            return;
        }
        let Some((name, argument)) = first.split_once("::").filter(|(n, a)| (a.is_empty() || a.starts_with(' ')) && !n.is_empty() && n.trim_end().chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.' | '+'))) else {
            return;
        };
        self.directive(name.trim_end(), argument.trim(), more, depth, out);
    }

    fn directive(&mut self, full: &str, argument: &str, more: &[&str], depth: usize, out: &mut String) {
        let more = dedented(more).into_iter().collect::<Vec<_>>();
        // The options stand right after the first line, or after the argument's further lines.
        let first_blank = more.iter().position(|l| l.is_empty()).unwrap_or(more.len());
        let options_at = more[..first_blank].iter().position(|l| field(l).is_some()).unwrap_or(first_blank);
        let mut options: Vec<(String, String)> = Vec::new();
        let mut body_at = options_at;
        while let Some(l) = more.get(body_at).filter(|_| body_at < first_blank) {
            match (field(l), options.last_mut()) {
                (Some((n, v)), _) => options.push((n.to_lowercase(), v.to_string())),
                (None, Some(last)) if indent(l) > 0 => last.1.push_str(&format!(" {}", l.trim())),
                _ => break,
            }
            body_at += 1;
        }
        let option = |name: &str| options.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        // The lines before the options: the argument's, or the content's when there are no options.
        let before = &more[..options_at];
        let has_options = !options.is_empty();
        let content: Vec<&str> = if has_options { more[body_at..].to_vec() } else { more.clone() };
        let content = dedented(&content);
        let long_argument = || -> String { std::iter::once(argument).chain(if has_options || body_at < more.len() { before.iter().copied() } else { [].iter().copied() }.map(str::trim)).collect::<Vec<_>>().join(" ") };
        // Text that may begin on the directive's own line.
        let whole: Vec<&str> = {
            let mut all = vec![argument];
            if has_options {
                all.extend(before);
            }
            all.extend(content.iter().copied());
            // An argument with nothing between it and the content is one paragraph with it.
            if !has_options && argument.is_empty() { content.clone() } else { all }
        };
        let name = full.rsplit(':').next().unwrap_or(full).to_lowercase();
        match name.as_str() {
            "attention" | "caution" | "danger" | "error" | "hint" | "important" | "note" | "tip" | "warning" | "seealso" => {
                let kind = if name == "seealso" { "See also".to_string() } else { name[..1].to_uppercase() + &name[1..] };
                out.push_str(&format!("<p><strong>{kind}</strong></p>\n"));
                out.push_str(&self.blocks(&dedented(&whole), depth + 1));
            }
            "admonition" | "topic" | "sidebar" | "rubric" | "centered" => {
                let title = self.inline(&long_argument());
                out.push_str(&paragraph(&format!("<strong>{title}</strong>")));
                let content = if has_options || body_at < more.len() { dedented(&more[body_at..]) } else { content };
                out.push_str(&self.blocks(&content, depth + 1));
            }
            "versionadded" | "versionchanged" | "deprecated" | "versionremoved" => {
                let said = match name.as_str() {
                    "versionadded" => "Added in version",
                    "versionchanged" => "Changed in version",
                    "deprecated" => "Deprecated since version",
                    _ => "Removed in version",
                };
                let (version, text) = argument.split_once(' ').unwrap_or((argument, ""));
                let mut inside = vec![text];
                inside.extend(content.iter().copied());
                let text = self.blocks(&dedented(&inside), depth + 1);
                out.push_str(&led(&format!("{said} {}:", escaped(version)), &text).replacen(":</strong></p>", "</strong></p>", 1));
            }
            "image" | "figure" => {
                let alt = self.inline(&option("alt").unwrap_or_default());
                out.push_str(&paragraph(&alt));
                if name == "figure" {
                    out.push_str(&self.blocks(&content, depth + 1));
                }
            }
            "epigraph" | "highlights" | "pull-quote" => out.push_str(&self.quotation(&dedented(&whole), depth)),
            "compound" | "container" | "class" | "only" | "tab" | "tabs" | "details" | "dropdown" | "hlist" | "glossary" => out.push_str(&self.blocks(&content, depth + 1)),
            "parsed-literal" => {
                let text = self.inline(&dedented(&whole).join("\n"));
                out.push_str(&kept_lines(&text, false));
            }
            "code" | "code-block" | "sourcecode" | "productionlist" | "doctest" | "testcode" | "testoutput" | "prompt" => {
                let title = self.inline(&option("caption").unwrap_or_default());
                if !title.is_empty() {
                    out.push_str(&paragraph(&format!("<strong>{title}</strong>")));
                }
                out.push_str(&kept_lines(&escaped(&content.join("\n")), true));
            }
            "math" => {
                let whole = if argument.is_empty() || has_options { [&[argument], content.as_slice()].concat() } else { whole };
                for formula in dedented(&whole).join("\n").split("\n\n").filter(|f| !f.trim().is_empty()) {
                    // Lines and columns stand by themselves here, as in an aligned formula.
                    let bare = formula.trim();
                    let formula = if (bare.contains("\\\\") || bare.contains('&')) && !bare.contains("\\begin") { format!("\\begin{{aligned}}{bare}\\end{{aligned}}") } else { bare.to_string() };
                    let place = self.text.put(&formula, true);
                    out.push_str(&paragraph(&place));
                }
            }
            "table" | "csv-table" | "list-table" => {
                let title = self.inline(argument);
                if !title.is_empty() {
                    out.push_str(&paragraph(&format!("<strong>{title}</strong>")));
                }
                let head: usize = option("header-rows").and_then(|n| n.trim().parse().ok()).unwrap_or(0);
                match name.as_str() {
                    "table" => out.push_str(&self.blocks(&content, depth + 1)),
                    "list-table" => out.push_str(&self.list_table(&content, head, depth)),
                    _ => {
                        if let Some(file) = option("file").or_else(|| option("url")) {
                            self.missing.push(file);
                        }
                        let mark = match option("delim").as_deref() {
                            Some("tab") => '\t',
                            Some("space") => ' ',
                            Some(d) => d.chars().next().unwrap_or(','),
                            None => ',',
                        };
                        let mut rows: Rows = Vec::new();
                        let mut head = head;
                        if let Some(header) = option("header") {
                            head += 1;
                            rows.extend(separated(&header, ','));
                        }
                        rows.extend(separated(&content.join("\n"), mark));
                        out.push_str(&self.table(&(rows, head), depth));
                    }
                }
            }
            "include" | "literalinclude" => self.missing.push(argument.to_string()),
            // What only tells a program something, or gives a list the braille edition makes itself.
            "contents" | "toctree" | "index" | "sectnum" | "section-numbering" | "header" | "footer" | "meta" | "raw" | "title" | "default-role" | "role" | "highlight"
            | "currentmodule" | "module" | "date" | "replace" | "unicode" | "target-notes" | "tabularcolumns" | "codeauthor" | "sectionauthor" | "testsetup" | "testcleanup"
            | "graph" | "digraph" | "graphviz" | "automodule" | "autoclass" | "autofunction" | "automethod" | "autodata" | "autosummary" | "bibliography" | "acks" if content.is_empty() || name != "acks" => {}
            _ => {
                // What a documentation tool describes: its signatures, then its text.
                // Further signatures stand under the first one, deeper than the text.
                let more_signatures = if has_options { options_at } else { more.iter().take_while(|l| indent(l) > 0 && !argument.is_empty()).count() };
                let signatures: Vec<&str> = std::iter::once(argument).chain(more[..more_signatures].iter().map(|l| l.trim())).filter(|s| !s.is_empty()).collect();
                let content = if has_options { content } else { dedented(&more[more_signatures..]) };
                if !signatures.is_empty() {
                    out.push_str(&kept_lines(&escaped(&signatures.join("\n")), true));
                }
                out.push_str(&self.blocks(&content, depth + 1));
            }
        }
    }

    /// A table written as a list of lists.
    fn list_table(&mut self, lines: &[&str], head: usize, depth: usize) -> String {
        let items = |lines: &[&str]| {
            let mut out: Vec<Vec<String>> = Vec::new();
            let mut k = skip_blank(lines, 0);
            while let Some((_, by)) = lines.get(k).and_then(|l| bullet(l)) {
                let (inside, end) = item(lines, k, by);
                out.push(inside.iter().map(|l| l.to_string()).collect());
                k = skip_blank(lines, end);
            }
            out
        };
        let rows: Rows = items(lines).iter().map(|row| items(&row.iter().map(String::as_str).collect::<Vec<_>>()).into_iter().map(Some).collect()).collect();
        self.table(&(rows, head), depth)
    }

    // -------------------------------------------------------------- text

    fn inline(&mut self, source: &str) -> String {
        let c: Vec<char> = source.chars().collect();
        let mut out = String::with_capacity(source.len() + 16);
        let mut at = 0;
        while at < c.len() {
            let ch = c[at];
            if ch == '\\' {
                match c.get(at + 1) {
                    // An escaped space joins what is beside it.
                    Some(n) if n.is_whitespace() => {}
                    Some(n) => out.push_str(&escaped(&n.to_string())),
                    None => {}
                }
                at += 2;
                continue;
            }
            if matches!(ch, '*' | '`' | '|' | '[' | ':' | '_') && begins(&c, at) {
                if let Some((html, end)) = self.marked(&c, at) {
                    out.push_str(&html);
                    at = end;
                    continue;
                }
            }
            // A word that is a reference: name_ or name__.
            if ch.is_alphanumeric() && (at == 0 || !(c[at - 1].is_alphanumeric() || c[at - 1] == '_')) {
                let mut end = at;
                while end < c.len() && (c[end].is_alphanumeric() || (matches!(c[end], '-' | '_' | '.' | ':' | '+') && c.get(end + 1).is_some_and(|n| n.is_alphanumeric()) && end > at)) {
                    end += 1;
                }
                let name: String = c[at..end].iter().collect();
                let marks = c[end..].iter().take_while(|x| **x == '_').count();
                if (marks == 1 || marks == 2) && ends(&c, end + marks) {
                    let html = self.reference(&name, &name, marks == 2);
                    out.push_str(&html);
                    at = end + marks;
                } else {
                    out.push_str(&escaped(&name));
                    at = end;
                }
                continue;
            }
            out.push_str(&if ch == '\n' { " ".to_string() } else { escaped(&ch.to_string()) });
            at += 1;
        }
        out
    }

    /// The marked text that begins at `at`: its HTML and the place after it.
    fn marked(&mut self, c: &[char], at: usize) -> Option<(String, usize)> {
        let starts = |s: &str| s.chars().enumerate().all(|(k, x)| c.get(at + k) == Some(&x));
        let text = |from: usize, to: usize| c[from..to].iter().collect::<String>();
        // The end mark: not after a space, and with the text's end, a space or punctuation after it.
        let find = |from: usize, mark: &str| {
            let mark: Vec<char> = mark.chars().collect();
            (from + 1..c.len().saturating_sub(mark.len() - 1)).find(|k| c[*k..].starts_with(&mark) && !c[k - 1].is_whitespace() && (mark[0] == '`' && mark.len() == 2 || c[k - 1] != '\\') && ends(c, k + mark.len()))
        };
        let open = |n: usize| c.get(at + n).is_some_and(|x| !x.is_whitespace());
        if starts("``") && open(2) {
            let end = find(at + 2, "``")?;
            return Some((format!("<code>{}</code>", escaped(&text(at + 2, end).replace('\n', " "))), end + 2));
        }
        if starts("**") && open(2) {
            let end = find(at + 2, "**")?;
            return Some((format!("<strong>{}</strong>", self.plain(&text(at + 2, end))), end + 2));
        }
        if starts("*") && !starts("**") && open(1) {
            let end = find(at + 1, "*")?;
            return Some((format!("<em>{}</em>", self.plain(&text(at + 1, end))), end + 1));
        }
        if starts("_`") && open(2) {
            let end = find(at + 2, "`")?;
            return Some((self.plain(&text(at + 2, end)), end + 1));
        }
        if starts("|") && open(1) {
            let end = (at + 2..c.len()).find(|k| c[*k] == '|' && !c[k - 1].is_whitespace())?;
            let after = end + 1 + c[end + 1..].iter().take_while(|x| **x == '_').count().min(2);
            let said = self.names.substitutions.get(&key(&text(at + 1, end))).cloned()?;
            // A substitution that names itself ends here.
            let kept = std::mem::take(&mut self.names.substitutions);
            let html = self.inline(&said);
            self.names.substitutions = kept;
            return Some((html, after));
        }
        if starts("[") {
            let end = at + c[at..].iter().position(|x| *x == ']')?;
            if c.get(end + 1) != Some(&'_') || !ends(c, end + 2) {
                return None;
            }
            let label = text(at + 1, end);
            let mark = match label.strip_prefix('#') {
                Some("") => {
                    self.names.numbered_used += 1;
                    self.names.numbered.get(self.names.numbered_used - 1).cloned().unwrap_or_default()
                }
                Some(name) => self.names.notes.get(&name.to_lowercase()).cloned().unwrap_or_else(|| name.to_string()),
                None if label == "*" => {
                    self.names.starred += 1;
                    star(self.names.starred - 1)
                }
                None => label,
            };
            return Some((format!("<sup>{}</sup>", escaped(&mark)), end + 2));
        }
        if starts(":") {
            // A role before its text.
            let end = (at + 1..c.len()).find(|k| c[*k] == ':' && c.get(k + 1) == Some(&'`') || c[*k].is_whitespace())?;
            let role = text(at + 1, end);
            if c[end] != ':' || role.is_empty() || !role.chars().all(|x| x.is_alphanumeric() || matches!(x, '-' | '_' | ':' | '.' | '+')) {
                return None;
            }
            let close = find(end + 2, "`").or_else(|| (end + 2..c.len()).find(|k| c[*k] == '`'))?;
            return Some((self.role(&role, &text(end + 2, close)), close + 1));
        }
        if starts("`") && open(1) {
            let end = (at + 2..c.len()).find(|k| c[*k] == '`' && !c[k - 1].is_whitespace() && c[k - 1] != '\\' && (ends(c, k + 1) || matches!(c.get(k + 1), Some('_' | ':'))))?;
            let inside = text(at + 1, end);
            let marks = c[end + 1..].iter().take_while(|x| **x == '_').count();
            if marks == 1 || marks == 2 {
                let html = match inside.rsplit_once('<').filter(|(_, a)| a.ends_with('>')) {
                    Some((shown, address)) => {
                        let address: String = address[..address.len() - 1].split_whitespace().collect();
                        let shown = if shown.trim().is_empty() { address.clone() } else { shown.trim().to_string() };
                        match address.strip_suffix('_').filter(|_| !address.contains("://")) {
                            Some(name) => self.reference(&shown, name, false),
                            None => {
                                // Later references may use the text as the address's name.
                                self.names.targets.entry(key(&shown)).or_insert_with(|| address.clone());
                                let shown = self.plain(&shown);
                                linked(&shown, &address)
                            }
                        }
                    }
                    None => self.reference(&inside, &inside, marks == 2),
                };
                return Some((html, end + 1 + marks));
            }
            // A role after its text.
            if c.get(end + 1) == Some(&':') {
                if let Some(close) = (end + 2..c.len()).take_while(|k| !c[*k].is_whitespace()).find(|k| c[*k] == ':') {
                    return Some((self.role(&text(end + 2, close), &inside), close + 1));
                }
            }
            return Some((format!("<em>{}</em>", self.plain(&inside)), end + 1));
        }
        None
    }

    /// Text without marks of its own: its escapes taken off.
    fn plain(&self, text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                out.extend(chars.next().filter(|n| !n.is_whitespace()));
            } else {
                out.push(if c == '\n' { ' ' } else { c });
            }
        }
        escaped(&out)
    }

    /// A reference to a target: a link when the target is an address of the web.
    fn reference(&mut self, shown: &str, name: &str, nameless: bool) -> String {
        let mut address = if nameless {
            self.names.nameless_used += 1;
            self.names.nameless.get(self.names.nameless_used - 1).cloned()
        } else {
            self.names.targets.get(&key(&name.replace('\\', ""))).cloned()
        };
        // A target may name another.
        for _ in 0..8 {
            let Some(next) = address.as_ref().and_then(|a| a.strip_suffix('_')).and_then(|n| self.names.targets.get(&key(n.trim_matches('`')))) else { break };
            address = Some(next.clone());
        }
        linked(&self.plain(shown), &address.unwrap_or_default())
    }

    fn role(&mut self, full: &str, text: &str) -> String {
        let role = full.rsplit(':').next().unwrap_or(full).to_lowercase();
        // The text shown, when the target stands behind it.
        let shown = match text.split_once(" <").or_else(|| text.split_once("\n<")).filter(|(s, a)| a.ends_with('>') && !s.trim().is_empty()) {
            Some((shown, _)) => shown.trim(),
            None => text,
        };
        match role.as_str() {
            "math" => self.text.put(text.trim(), false),
            "sub" | "subscript" => format!("<sub>{}</sub>", self.plain(text)),
            "sup" | "superscript" => format!("<sup>{}</sup>", self.plain(text)),
            "strong" => format!("<strong>{}</strong>", self.plain(text)),
            "emphasis" | "title-reference" | "title" | "t" | "dfn" | "cite" => format!("<em>{}</em>", self.plain(text)),
            "ref" | "doc" | "term" | "numref" | "any" | "eq" | "download" | "abbr" | "abbreviation" | "acronym" | "ac" | "guilabel" | "index" | "token" => self.plain(shown),
            "menuselection" => self.plain(&text.replace("-->", ">")),
            "pep" => format!("PEP {}", self.plain(shown)),
            "rfc" => format!("RFC {}", self.plain(shown)),
            "raw" => String::new(),
            _ => {
                let shown = shown.strip_prefix('!').unwrap_or(shown);
                let shown = shown.strip_prefix('~').map_or(shown, |s| s.rsplit('.').next().unwrap_or(s));
                format!("<code>{}</code>", self.plain(shown))
            }
        }
    }
}

/// A link, when the address leads to the web.
pub(crate) fn linked(shown: &str, address: &str) -> String {
    if address.contains("://") || address.starts_with("mailto:") {
        format!("<a href=\"{}\">{shown}</a>", escaped(address).replace('"', "&quot;"))
    } else {
        shown.to_string()
    }
}

/// Whether marked text may begin at `at`: after a space or an opening mark, and not between quotation marks.
fn begins(c: &[char], at: usize) -> bool {
    let Some(before) = at.checked_sub(1).map(|k| c[k]) else { return true };
    if !(before.is_whitespace() || matches!(before, '\'' | '"' | '(' | '[' | '{' | '<' | '-' | '/' | ':' | '‐'..='―' | '‘' | '“' | '«' | '¡' | '¿') || (at >= 2 && c[at - 2] == '\\' && before.is_whitespace())) {
        return false;
    }
    let close = match before {
        '\'' => '\'',
        '"' => '"',
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        _ => return true,
    };
    let marks = c[at..].iter().take_while(|x| **x == c[at]).count();
    c.get(at + marks) != Some(&close)
}

/// Whether marked text may end before `at`: the end, a space or punctuation follows.
fn ends(c: &[char], at: usize) -> bool {
    c.get(at).is_none_or(|x| x.is_whitespace() || matches!(x, '\'' | '"' | ')' | ']' | '}' | '>' | '-' | '/' | '\\' | ':' | '.' | ',' | ';' | '!' | '?' | '‐'..='―' | '’' | '”' | '»' | '…' | '|'))
}

/// A section's title at `at`: its character, whether a line stands above it, its text and the place after it.
fn title<'a>(lines: &[&'a str], at: usize) -> Option<(char, bool, &'a str, usize)> {
    let line = lines[at];
    let next = lines.get(at + 1).copied().unwrap_or("");
    if let Some(c) = rule(line) {
        let text = next.trim();
        if !text.is_empty() && lines.get(at + 2).is_some_and(|l| rule(l) == Some(c) && l.len() == line.len()) && (line.len() >= 4 || line.len() >= width(text)) && rule(text).is_none() {
            return Some((c, true, text, at + 3));
        }
    }
    if indent(line) == 0 && !next.is_empty() {
        let c = rule(next)?;
        if (next.len() >= 4 || next.len() >= width(line)) && rule(line).is_none_or(|_| line.len() < 4) && !(line.starts_with(".. ")) {
            return Some((c, false, line, at + 2));
        }
    }
    None
}

fn skip_blank(lines: &[&str], at: usize) -> usize {
    at + lines[at.min(lines.len())..].iter().take_while(|l| l.is_empty()).count()
}

/// The lines of the list item at `at`, whose text begins `by` in; and the place after it.
fn item<'a>(lines: &[&'a str], at: usize, by: usize) -> (Vec<&'a str>, usize) {
    let end = indented_to(lines, at + 1, by).max(at + 1);
    let mut inside = vec![lines[at].get(by..).unwrap_or("")];
    inside.extend(lines[at + 1..end].iter().map(|l| l.get(by..).unwrap_or("")));
    (inside, end)
}

// ------------------------------------------------------------------ tables

/// The rows of a table; a cell is its lines, None where another cell reaches.
pub(crate) type Rows = Vec<Vec<Option<Vec<String>>>>;

/// A table drawn with lines: its cells found along their borders.
fn grid(lines: &[&str]) -> Option<(Rows, usize)> {
    let c: Vec<Vec<char>> = lines.iter().map(|l| l.chars().collect()).collect();
    let (high, wide) = (c.len(), c[0].len());
    if high < 3 || c.iter().any(|l| l.len() != wide) || !lines[high - 1].starts_with('+') {
        return None;
    }
    let is_rule = |l: &[char]| l.iter().all(|x| matches!(x, '+' | '='));
    let head_line = (1..high - 1).find(|k| is_rule(&c[*k]));
    let across = |x: char| matches!(x, '-' | '=' | '+');
    let down = |x: char| matches!(x, '|' | '+');
    // From each upper left corner, the smallest box closed on every side.
    let mut cells: Vec<(usize, usize, usize, usize)> = Vec::new();
    for top in 0..high - 1 {
        for left in 0..wide - 1 {
            if c[top][left] != '+' || !across(c[top][left + 1]) || !down(c[top + 1][left]) {
                continue;
            }
            'right: for right in left + 1..wide {
                if !across(c[top][right]) {
                    break;
                }
                if c[top][right] != '+' {
                    continue;
                }
                for bottom in top + 1..high {
                    if !down(c[bottom][right]) || !down(c[bottom][left]) {
                        break;
                    }
                    if c[bottom][right] == '+' && c[bottom][left] == '+' && c[bottom][left..=right].iter().all(|x| across(*x)) {
                        cells.push((top, left, bottom, right));
                        break 'right;
                    }
                }
            }
        }
    }
    let mut tops: Vec<usize> = cells.iter().map(|x| x.0).collect();
    let mut lefts: Vec<usize> = cells.iter().map(|x| x.1).collect();
    for all in [&mut tops, &mut lefts] {
        all.sort_unstable();
        all.dedup();
    }
    let mut rows: Rows = vec![vec![None; lefts.len()]; tops.len()];
    for (top, left, bottom, right) in cells {
        let text = (top + 1..bottom).map(|k| c[k][left + 1..right].iter().collect::<String>()).collect();
        rows[tops.binary_search(&top).ok()?][lefts.binary_search(&left).ok()?] = Some(text);
    }
    let head = head_line.map_or(0, |h| tops.iter().filter(|t| **t < h).count());
    (!rows.is_empty()).then_some((rows, head))
}

/// A table whose columns stand under borders of "="; and the place after it.
fn simple(lines: &[&str], at: usize) -> Option<((Rows, usize), usize)> {
    let borders: Vec<usize> = (at..lines.len()).filter(|k| border(lines[*k])).collect();
    // The last border has a blank line, or the end, after it.
    let last = *borders.iter().skip(1).find(|k| lines.get(*k + 1).is_none_or(|l| l.is_empty()))?;
    let head = borders.iter().copied().filter(|k| *k < last).nth(1);
    let spans = |line: &[char]| {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (k, x) in line.iter().enumerate() {
            if *x != ' ' {
                match out.last_mut() {
                    Some(o) if o.1 == k => o.1 = k + 1,
                    _ => out.push((k, k + 1)),
                }
            }
        }
        out
    };
    let columns = spans(&lines[at].chars().collect::<Vec<_>>());
    let mut rows: Rows = Vec::new();
    let mut heads = 0;
    // The lines of the row being read, and the columns they stand in.
    let mut kept: Vec<Vec<char>> = Vec::new();
    let flush = |kept: &mut Vec<Vec<char>>, under: &[(usize, usize)], rows: &mut Rows| {
        if kept.is_empty() {
            return;
        }
        let mut row: Vec<Option<Vec<String>>> = vec![None; columns.len()];
        for (from, to) in under {
            let Some(place) = columns.iter().position(|(f, _)| f == from) else { continue };
            let end = if columns.last().is_some_and(|l| l.1 == *to) { usize::MAX } else { *to };
            row[place] = Some(kept.iter().map(|l| l.iter().take(end).skip(*from).collect()).collect());
        }
        rows.push(row);
        kept.clear();
    };
    for (k, line) in lines.iter().enumerate().take(last).skip(at + 1) {
        let chars: Vec<char> = line.chars().collect();
        if Some(k) == head {
            flush(&mut kept, &columns, &mut rows);
            heads = rows.len();
        } else if line.starts_with('-') && line.bytes().all(|b| matches!(b, b'-' | b' ')) && !kept.is_empty() {
            flush(&mut kept, &spans(&chars), &mut rows);
        } else {
            let (from, to) = columns[0];
            let begins = chars.iter().take(to).skip(from).any(|x| *x != ' ');
            if begins {
                flush(&mut kept, &columns, &mut rows);
            }
            if !kept.is_empty() || !line.is_empty() {
                kept.push(chars);
            }
        }
    }
    flush(&mut kept, &columns, &mut rows);
    Some(((rows, heads), last + 1))
}

/// Comma-separated text as rows; a cell in quotation marks may hold the separator and line ends.
pub(crate) fn separated(text: &str, mark: char) -> Rows {
    let mut rows: Rows = Vec::new();
    let mut row: Vec<Option<Vec<String>>> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().chain(['\n']).peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            c if c == mark && !quoted => row.push(Some(std::mem::take(&mut cell).trim().lines().map(String::from).collect())),
            '\n' if !quoted => {
                if !row.is_empty() || !cell.trim().is_empty() {
                    row.push(Some(std::mem::take(&mut cell).trim().lines().map(String::from).collect()));
                    rows.push(std::mem::take(&mut row));
                }
                cell.clear();
            }
            c => cell.push(c),
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(source: &str) -> String {
        read(source).text.html
    }

    #[test]
    fn titles_paragraphs_and_marks() {
        assert_eq!(
            html("=====\nTitle\n=====\n\nPart\n====\n\nOne *two* **three** ``x*y`` and\nH\\ :sub:`2`\\ O, a*b, 2 * 3 * 4, \\*not\\*.\n\nDeeper\n------\n\nPart b\n======\n"),
            "<h1>Title</h1>\n<h2>Part</h2>\n<p>One <em>two</em> <strong>three</strong> <code>x*y</code> and H<sub>2</sub>O, a*b, 2 * 3 * 4, *not*.</p>\n<h3>Deeper</h3>\n<h2>Part b</h2>\n"
        );
    }

    #[test]
    fn lists() {
        assert_eq!(html("- a\n- b\n\n  more\n\n  - c\n- d\n"), "<ul><li>a</li>\n<li>b<p>more</p>\n<ul><li>c</li>\n</ul></li>\n<li>d</li>\n</ul>\n");
        assert_eq!(html("1. a\n2. b\n\n(i) c\n(ii) d\n"), "<ol><li>a</li>\n<li>b</li>\n</ol>\n<ol type=\"i\" bc:form=\"(%)\"><li>c</li>\n<li>d</li>\n</ol>\n");
        // A name at the start of a paragraph is no list.
        assert_eq!(html("A. Einstein was a really\ngreat dude.\n"), "<p>A. Einstein was a really great dude.</p>\n");
        assert_eq!(html("term : kind\n    What *it* is.\n"), "<ul><li><strong>term, kind</strong> What <em>it</em> is.</li>\n</ul>\n");
        assert_eq!(html("-a, --all  Everything\n--size=N\n    How many\n"), "<ul><li><code>-a, --all</code> Everything</li>\n<li><code>--size=N</code> How many</li>\n</ul>\n");
        assert_eq!(html(":Author: Ann\n:orphan:\n"), "<p><strong>Author:</strong> Ann</p>\n");
    }

    #[test]
    fn kept_text() {
        assert_eq!(html("Code::\n\n  a < b\n    c\n\nEnd"), "<p>Code:</p>\n<p><code>a &lt; b</code><br/><code>&#160;&#160;c</code></p>\n<p>End</p>\n");
        assert_eq!(html("| One\n| two\n  goes on\n"), "<p>One<br/>two goes on</p>\n");
        assert_eq!(html(".. code-block:: python\n   :linenos:\n\n   x = 1\n"), "<p><code>x = 1</code></p>\n");
    }

    #[test]
    fn references_notes_and_substitutions() {
        assert_eq!(
            html("See `the site <https://a.b/>`_, Python_, `here`__ and :ref:`a part <part>`.\n\n.. _Python: https://python.org/\n__ https://c.d/\n"),
            "<p>See <a href=\"https://a.b/\">the site</a>, <a href=\"https://python.org/\">Python</a>, <a href=\"https://c.d/\">here</a> and a part.</p>\n"
        );
        assert_eq!(html("A [#]_ and [#n]_, B [2]_.\n\n.. [#] First.\n.. [2] Two.\n.. [#n] Named.\n"), "<p>A <sup>1</sup> and <sup>3</sup>, B <sup>2</sup>.</p>\n<p>1 First.</p>\n<p>2 Two.</p>\n<p>3 Named.</p>\n");
        assert_eq!(html("The |x| and |c|.\n\n.. |x| replace:: long *name*\n.. |c| unicode:: U+00A9\n"), "<p>The long <em>name</em> and \u{a9}.</p>\n");
    }

    #[test]
    fn tables() {
        let grid = "+-----+-----+\n| A   | B   |\n+=====+=====+\n| x         |\n+-----+-----+\n| y   | - p |\n|     | - q |\n+-----+-----+\n";
        assert_eq!(html(grid), "<table>\n<tr><th>A</th><th>B</th></tr>\n<tr><td>x</td><td></td></tr>\n<tr><td>y</td><td>p<br/>q</td></tr>\n</table>\n");
        let simple = "===  ===  ===\n  A&B     C\n--------  ---\n===  ===  ===\n1    2    3\n     x    y z\n===  ===  ===\n";
        assert_eq!(html(simple), "<table>\n<tr><th>A&amp;B</th><th></th><th>C</th></tr>\n<tr><td>1</td><td>2 x</td><td>3 y z</td></tr>\n</table>\n");
        assert_eq!(html(".. csv-table:: T\n   :header: a, b\n\n   1, \"x, y\"\n"), "<p><strong>T</strong></p>\n<table>\n<tr><th>a</th><th>b</th></tr>\n<tr><td>1</td><td>x, y</td></tr>\n</table>\n");
        assert_eq!(html(".. list-table::\n   :header-rows: 1\n\n   * - a\n     - b\n   * - 1\n     - 2\n"), "<table>\n<tr><th>a</th><th>b</th></tr>\n<tr><td>1</td><td>2</td></tr>\n</table>\n");
    }

    #[test]
    fn directives() {
        assert_eq!(html(".. note:: Mind\n   the gap.\n\n.. image:: a.png\n   :alt: A cat\n\n.. A comment\n   goes on.\n\nText\n"), "<p><strong>Note</strong></p>\n<p>Mind the gap.</p>\n<p>A cat</p>\n<p>Text</p>\n");
        assert_eq!(html(".. py:function:: f(x)\n              g(x)\n\n   Does it.\n"), "<p><code>f(x)</code><br/><code>g(x)</code></p>\n<p>Does it.</p>\n");
        assert_eq!(html(".. versionadded:: 3.1\n\n.. deprecated:: 4\n   Use g.\n"), "<p><strong>Added in version 3.1</strong></p>\n<p><strong>Deprecated since version 4:</strong> Use g.</p>\n");
        let read = read("So :math:`x^2` is\n\n.. math:: a = b\n\n.. include:: other.rst\n");
        assert_eq!((read.text.formulas.len(), read.missing), (2, vec!["other.rst".to_string()]));
    }

    /// Text cut short at any place, substitutions that name themselves, and deep nesting are read without a crash.
    #[test]
    fn damaged_text() {
        let source = "=====\nTitle\n=====\n\n+--+--+\n|a |b |\n+--+--+\n\n==  ==\na   é\n==  ==\n\n.. |a| replace:: |a| `x`_\n.. [#] n\n\n(a) :sub:`x` |a| `y <z>`_ [*]_ ``c`` *e*\n\n.. code::\n\n  x\n";
        for k in (0..=source.len()).filter(|k| source.is_char_boundary(*k)) {
            let _ = read(&source[..k]);
            let _ = read(&source[k..]);
        }
        let _ = read(&"- ".repeat(20_000));
        let _ = read(&(0..400).map(|n| format!("{}- x\n\n", " ".repeat(n * 2))).collect::<String>());
    }
}
