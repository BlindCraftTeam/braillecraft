//! AsciiDoc import (plan line D23, BrailleCraft's own addition): the text as HTML with its formulas apart
//! (`latex::Text`), the path a Markdown file takes. The rules are Asciidoctor's.

use std::collections::HashMap;

use crate::web_page::{kept_lines, Kind};
use crate::latex::Text;
use crate::rst::{linked, paragraph};
use crate::xmldoc::{escaped, unwrapped};

/// How deep blocks in blocks are followed.
const DEPTH: usize = 40;

/// What a file gives: its text, its title and authors, and the names of the files it takes in, which are not read.
pub struct Read {
    pub text: Text,
    pub title: String,
    pub authors: Vec<String>,
    pub missing: Vec<String>,
}

pub fn read(source: &str) -> Read {
    let mut r = Reader { text: Text::marked(source), attributes: HashMap::new(), titles: HashMap::new(), missing: Vec::new(), notes: Vec::new(), depth: 0, latex: false, older: false, joined: false };
    let source = source.replace("\r\n", "\n");
    let lines = r.prepared(&source);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (header, at, title, authors) = r.header(&lines);
    r.collect_titles(&lines[at..]);
    let mut html = header + &r.blocks(&lines[at..]);
    for (k, note) in std::mem::take(&mut r.notes).iter().enumerate() {
        html.push_str(&format!("<p>{} {note}</p>\n", k + 1));
    }
    r.text.html = html;
    Read { text: r.text, title, authors, missing: r.missing }
}

struct Reader {
    text: Text,
    attributes: HashMap<String, String>,
    /// The titles of the sections and blocks by their id, for the references that show them.
    titles: HashMap<String, String>,
    missing: Vec<String>,
    notes: Vec<String>,
    depth: usize,
    /// Formulas with no notation named are TeX, not AsciiMath.
    latex: bool,
    /// The marks of older AsciiDoc: 'slanted', +code+, `code as it is`, ``quoted''. A document whose title has a line under
    /// it, or that says compat-mode, is written with them.
    older: bool,
    /// In a block joined to a list item, which the list's next item ends.
    joined: bool,
}

/// What the lines before a block say of it.
#[derive(Default, Clone)]
struct Said {
    title: String,
    /// The block's style: the first place of its attributes ("source", "quote", "NOTE").
    style: String,
    places: Vec<String>,
    named: HashMap<String, String>,
    options: Vec<String>,
}

impl Said {
    fn option(&self, name: &str) -> bool {
        self.options.iter().any(|o| o == name)
    }
}

/// The attributes between square brackets: by place, by name, and the style, id, roles and options written short.
fn attributes(text: &str, said: &mut Said) {
    let mut place = 0;
    for part in comma_parts(text) {
        let named = part.split_once('=').filter(|(n, _)| !n.is_empty() && n.trim().chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')));
        match named {
            Some((name, value)) => {
                let value = value.trim().trim_matches(['"', '\'']).to_string();
                if matches!(name.trim(), "options" | "opts") {
                    said.options.extend(value.split(',').map(|o| o.trim().to_string()));
                }
                said.named.insert(name.trim().to_string(), value);
            }
            None => {
                let mut part = part.trim().trim_matches('"').to_string();
                if place == 0 {
                    let end = part.find(['#', '.', '%']).unwrap_or(part.len());
                    let short = part.split_off(end);
                    said.options.extend(short.split('%').skip(1).map(|o| o.split(['#', '.']).next().unwrap_or("").to_string()));
                    if let Some(id) = short.split('#').nth(1) {
                        said.named.insert("id".into(), id.split(['.', '%']).next().unwrap_or("").to_string());
                    }
                    if !part.is_empty() {
                        said.style = part.clone();
                    }
                }
                said.places.push(part);
                place += 1;
            }
        }
    }
}

/// Text cut at its commas, but not inside quotation marks.
fn comma_parts(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = None;
    for c in text.chars() {
        match quoted {
            Some(q) if c == q => quoted = None,
            None if matches!(c, '"' | '\'') && out.last().is_some_and(|l| l.trim().is_empty() || l.ends_with('=')) => quoted = Some(c),
            None if c == ',' => {
                out.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    if out.len() == 1 && out[0].trim().is_empty() { Vec::new() } else { out }
}

/// A list item's marker: the kind of its list, whether it counts, and its text.
fn list_item(line: &str) -> Option<(String, bool, &str)> {
    let line = line.trim_start();
    let marked = |c: char, most: usize| {
        let n = line.chars().take_while(|x| *x == c).count();
        (n > 0 && n <= most && line[n..].starts_with(' ')).then(|| (line[..n].to_string(), line[n..].trim_start()))
    };
    if let Some((m, text)) = marked('*', 9).or_else(|| marked('-', 1)).or_else(|| line.strip_prefix("• ").map(|t| ("•".into(), t.trim_start()))) {
        return (!text.is_empty()).then_some((m, false, text));
    }
    if let Some((m, text)) = marked('.', 9) {
        return (!text.is_empty()).then_some((m, true, text));
    }
    let (value, text) = line.split_once(' ')?;
    let number = value.strip_suffix(['.', ')'])?;
    let kind = if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) && value.ends_with('.') {
        "1."
    } else if number.len() == 1 && number.as_bytes()[0].is_ascii_alphabetic() && value.ends_with('.') {
        if number.as_bytes()[0].is_ascii_lowercase() { "a." } else { "A." }
    } else if !number.is_empty() && value.ends_with(')') && number.chars().all(|c| "ivxIVX".contains(c)) {
        "i)"
    } else {
        return None;
    };
    (!text.trim().is_empty()).then(|| (kind.to_string(), true, text.trim_start()))
}

/// The numbered list that begins with the item `line`, whose marker is of `kind`: its block's style, else the depth of
/// its marker or its own number, says how it counts.
fn counted(line: &str, kind: &str, about: &Said) -> String {
    let value = line.trim_start().split(['.', ')']).next().unwrap_or("");
    let upper = value.starts_with(|c: char| c.is_ascii_uppercase());
    let styled = [&about.style].into_iter().chain(&about.places).find_map(|s| {
        Some(match s.as_str() {
            "arabic" => Kind::Decimal,
            "decimal" => Kind::Zero,
            "loweralpha" => Kind::Lower,
            "upperalpha" => Kind::Upper,
            "lowerroman" => Kind::LowerRoman,
            "upperroman" => Kind::UpperRoman,
            "lowergreek" => Kind::Greek,
            _ => return None,
        })
    });
    let own = match kind {
        "a." => Kind::Lower,
        "A." => Kind::Upper,
        "i)" if upper => Kind::UpperRoman,
        "i)" => Kind::LowerRoman,
        ".." => Kind::Lower,
        "..." => Kind::LowerRoman,
        "...." => Kind::Upper,
        "....." => Kind::UpperRoman,
        _ => Kind::Decimal,
    };
    let first = match kind {
        "1." => value.parse().unwrap_or(1),
        "a." | "A." => value.bytes().next().map_or(1, |b| i64::from(b.to_ascii_lowercase() - b'a') + 1),
        "i)" => (1..200).find(|n| crate::word::roman(*n).eq_ignore_ascii_case(value)).unwrap_or(1),
        _ => 1,
    };
    let start = about.named.get("start").and_then(|s| s.trim().parse().ok());
    let kind = styled.unwrap_or(own);
    let mut tag = crate::web_page::numbered(kind, if value.is_empty() || !line.trim_start()[value.len()..].starts_with(')') { "%." } else { "%)" }, start.unwrap_or(first));
    match kind {
        Kind::Greek => tag.push_str(" style=\"list-style: lower-greek\""),
        Kind::Zero => tag.push_str(" style=\"list-style: decimal-leading-zero\""),
        _ => {}
    }
    if about.option("reversed") {
        tag.push_str(" reversed=\"reversed\"");
    }
    tag
}

/// A description list's term, its marker and the text after it ("term:: text").
fn described(line: &str) -> Option<(&str, &'static str, &str)> {
    let line = line.trim();
    if line.starts_with("//") {
        return None;
    }
    let mut best: Option<(usize, &'static str)> = None;
    for m in ["::::", ":::", "::", ";;"] {
        let mut from = 0;
        while let Some(at) = line[from..].find(m).map(|k| from + k) {
            let after = &line[at + m.len()..];
            if at > 0 && (after.is_empty() || after.starts_with(' ')) && !line[..at].ends_with([':', ';']) && best.is_none_or(|(b, _)| at < b) {
                best = Some((at, m));
            }
            from = at + 1;
            while !line.is_char_boundary(from) {
                from += 1;
            }
        }
    }
    let (at, m) = best?;
    Some((&line[..at], m, line[at + m.len()..].trim_start()))
}

/// The line that closes a block, when this one opens it.
fn delimiter(line: &str) -> Option<String> {
    if line.starts_with("```") && line[3..].chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '+' | ',' | ' ' | '_' | '#')) {
        return Some("```".into());
    }
    let same = |c: char| line.len() >= 4 && line.chars().all(|x| x == c);
    let table = ["|===", ",===", ":===", "!==="].iter().any(|t| line.starts_with(t) && line[1..].chars().all(|c| c == '='));
    (line == "--" || table || ['-', '.', '=', '*', '_', '+', '/'].iter().any(|c| same(*c))).then(|| line.to_string())
}

/// A section title: how deep it lies, and its text.
fn section<'a>(line: &'a str, next: &str) -> Option<(usize, &'a str, usize)> {
    for c in ['=', '#'] {
        let n = line.chars().take_while(|x| *x == c).count();
        if (1..=6).contains(&n) && line[n..].starts_with(' ') && !line[n..].trim().is_empty() {
            let text = line[n..].trim();
            let text = text.strip_suffix(&line[..n]).filter(|t| t.ends_with(' ')).unwrap_or(text);
            return Some((n - 1, text.trim(), 1));
        }
    }
    // The older form: a line under the title, about as long.
    let level = "=-~^+".find(next.chars().next()?)?;
    let (long, under) = (line.chars().count(), next.len());
    let ruled = under >= 2 && next.bytes().all(|b| b == next.as_bytes()[0]) && long.abs_diff(under) <= 1;
    (ruled && line.chars().any(char::is_alphanumeric) && !line.starts_with([' ', '.', '['])).then_some((level, line.trim(), 2))
}

impl Reader {
    /// The lines with the parts for other uses left out: conditions weighed, files taken in named, long comments gone.
    fn prepared(&mut self, source: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut set: HashMap<String, bool> = HashMap::new();
        let mut open: Vec<bool> = Vec::new();
        let mut comment: Option<String> = None;
        let mut kept: Option<String> = None;
        for line in source.lines() {
            let line = line.trim_end();
            if let Some(end) = &comment {
                if line == end {
                    comment = None;
                }
                continue;
            }
            let shown = open.iter().all(|o| *o);
            let directive = line.split_once("::").filter(|(n, r)| matches!(*n, "ifdef" | "ifndef" | "ifeval" | "endif" | "include") && r.ends_with(']')).and_then(|(n, r)| Some((n, r.split_once('[')?)));
            match directive {
                Some(("endif", _)) => {
                    open.pop();
                    continue;
                }
                Some((kind @ ("ifdef" | "ifndef"), (names, text))) => {
                    let known = |n: &str| set.get(n.trim()).copied().unwrap_or(false);
                    let any = if names.contains('+') { names.split('+').all(known) } else { names.split(',').any(known) };
                    let holds = any == (kind == "ifdef");
                    let text = text.trim_end_matches(']');
                    if text.is_empty() {
                        open.push(holds);
                    } else if holds && shown {
                        out.push(text.to_string());
                    }
                    continue;
                }
                Some(("ifeval", _)) => {
                    open.push(false);
                    continue;
                }
                _ if !shown => continue,
                Some(("include", (file, _))) => {
                    self.missing.push(file.to_string());
                    continue;
                }
                _ => {}
            }
            // Inside a listing a line of slashes is text.
            match &kept {
                Some(end) if line == end => kept = None,
                Some(_) => {}
                None if line.len() >= 4 && line.bytes().all(|b| b == b'/') => {
                    comment = Some(line.to_string());
                    continue;
                }
                None => kept = delimiter(line).filter(|d| d.starts_with("--") && d.len() > 2 || d.starts_with("..") || d == "```"),
            }
            if let Some((name, _)) = line.strip_prefix(':').and_then(|r| r.split_once(':')) {
                set.insert(name.trim_matches('!').to_string(), !name.contains('!'));
            }
            // An escaped directive is text.
            out.push(line.strip_prefix('\\').filter(|l| ["include::", "ifdef::", "ifndef::", "ifeval::", "endif::"].iter().any(|d| l.starts_with(d))).unwrap_or(line).replace('\t', "    "));
        }
        out
    }

    /// Reads an attribute entry (":name: value"); how many lines it takes.
    fn entry(&mut self, lines: &[&str]) -> Option<usize> {
        let (name, value) = lines.first()?.strip_prefix(':')?.split_once(':')?;
        let bare = name.trim_matches('!');
        if bare.is_empty() || !bare.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) || !(value.is_empty() || value.starts_with(' ')) {
            return None;
        }
        let mut value = value.trim().to_string();
        let mut taken = 1;
        while let Some(start) = value.strip_suffix(" \\").or_else(|| value.strip_suffix(" +")) {
            let Some(next) = lines.get(taken) else { break };
            value = format!("{start} {}", next.trim());
            taken += 1;
        }
        if name.contains('!') {
            self.older &= bare != "compat-mode";
            self.attributes.remove(&bare.to_lowercase());
        } else {
            if bare == "compat-mode" {
                self.older = true;
            }
            if bare == "stem" {
                self.latex = value.contains("tex") || value.contains("latex");
            }
            let value = self.with_attributes(&value);
            self.attributes.insert(bare.to_lowercase(), value);
        }
        Some(taken)
    }

    /// The document's title, authors and revision; the place after them.
    fn header(&mut self, lines: &[&str]) -> (String, usize, String, Vec<String>) {
        let mut at = 0;
        while let Some(line) = lines.get(at) {
            if line.is_empty() || (line.starts_with("//") && !line.starts_with("///")) {
                at += 1;
            } else if let Some(n) = self.entry(&lines[at..]) {
                at += n;
            } else {
                break;
            }
        }
        let mut from = at;
        while lines.get(from).is_some_and(|l| l.starts_with("[[") || l.starts_with("[#") || l.starts_with("[.")) {
            from += 1;
        }
        let next = lines.get(from + 1).copied().unwrap_or("");
        let Some((0, title, taken)) = lines.get(from).and_then(|l| section(l, next)) else { return (String::new(), at, String::new(), Vec::new()) };
        at = from + taken;
        self.older |= taken == 2;
        let mut authors = Vec::new();
        let mut revision = String::new();
        let mut said = 0;
        while let Some(line) = lines.get(at).filter(|l| !l.is_empty()) {
            if line.starts_with("//") {
                at += 1;
            } else if let Some(n) = self.entry(&lines[at..]) {
                at += n;
            } else if said == 0 && line.starts_with(|c: char| c.is_alphabetic() || c == '{') {
                authors = line.split(';').map(|a| self.with_attributes(a.split('<').next().unwrap_or("").trim()).replace('_', " ")).filter(|a| !a.is_empty()).collect();
                said = 1;
                at += 1;
            } else if said == 1 && line.starts_with(|c: char| c.is_alphanumeric()) {
                revision = line.to_string();
                said = 2;
                at += 1;
            } else {
                break;
            }
        }
        if let Some(author) = self.attributes.get("author").filter(|_| authors.is_empty()) {
            authors.push(author.clone());
        }
        if let Some(first) = authors.first() {
            self.attributes.insert("author".into(), first.clone());
        }
        let heading = self.inline(title);
        self.attributes.insert("doctitle".into(), title.to_string());
        let mut out = format!("<h1>{heading}</h1>\n");
        authors.iter().for_each(|a| out.push_str(&paragraph(&escaped(a))));
        out.push_str(&paragraph(&escaped(&revision)));
        let title = crate::epub::strip_tags(&heading);
        (out, at, title, authors)
    }

    fn collect_titles(&mut self, lines: &[&str]) {
        let mut id = String::new();
        let mut block = String::new();
        for (k, line) in lines.iter().enumerate() {
            if let Some(anchor) = line.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
                let (name, shown) = anchor.split_once(',').unwrap_or((anchor, ""));
                id = name.to_string();
                block = shown.trim().to_string();
            } else if let Some(short) = line.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                let mut said = Said::default();
                attributes(short, &mut said);
                if let Some(name) = said.named.get("id") {
                    id = name.clone();
                }
                block = said.named.get("reftext").cloned().unwrap_or(block);
            } else if let Some(title) = line.strip_prefix('.').filter(|t| !t.starts_with(['.', ' ']) && !t.is_empty()) {
                block = if block.is_empty() { title.to_string() } else { block };
            } else {
                if let Some((_, title, _)) = section(line, lines.get(k + 1).copied().unwrap_or("")) {
                    // A section is also known by its title and by the id made from it.
                    let made: String = title.to_lowercase().chars().filter_map(|c| if c.is_alphanumeric() || c == '_' { Some(c) } else { matches!(c, ' ' | '-' | '.').then_some('_') }).collect();
                    self.titles.entry(format!("_{}", made.split('_').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("_"))).or_insert_with(|| title.to_string());
                    self.titles.entry(title.to_string()).or_insert_with(|| title.to_string());
                    if block.is_empty() {
                        block = title.to_string();
                    }
                }
                if !id.is_empty() && !block.is_empty() {
                    self.titles.insert(std::mem::take(&mut id), block.clone());
                }
                id.clear();
                block.clear();
            }
        }
    }

    // -------------------------------------------------------------- blocks

    fn blocks(&mut self, lines: &[&str]) -> String {
        if self.depth > DEPTH {
            return paragraph(&escaped(&lines.join(" ")));
        }
        self.depth += 1;
        let joined = std::mem::take(&mut self.joined);
        let mut out = String::new();
        let mut at = 0;
        let mut said = Said::default();
        while at < lines.len() {
            at = self.block(lines, at, &mut said, &mut out);
        }
        self.joined = joined;
        self.depth -= 1;
        out
    }

    /// The block, or the line about the next block, at `at`; the place after it.
    fn block(&mut self, lines: &[&str], at: usize, said: &mut Said, out: &mut String) -> usize {
        let line = lines[at];
        if line.is_empty() || (line.starts_with("//") && !line.starts_with("///")) {
            return at + 1;
        }
        if let Some(n) = self.entry(&lines[at..]) {
            return at + n;
        }
        if line.starts_with("[[") && line.ends_with("]]") {
            return at + 1;
        }
        if let Some(inside) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')).filter(|l| l.is_empty() || l.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '.' | '#' | '%' | ',' | '"' | '{' | '_' | '*'))) {
            let inside = self.with_attributes(inside);
            attributes(&inside, said);
            return at + 1;
        }
        if let Some(title) = line.strip_prefix('.').filter(|t| !t.is_empty() && !t.starts_with(['.', ' '])) {
            said.title = title.to_string();
            return at + 1;
        }
        let about = std::mem::take(said);
        if let Some(close) = delimiter(line) {
            let end = at + 1 + lines[at + 1..].iter().position(|l| *l == close).unwrap_or(lines.len() - at - 1);
            self.delimited(line, &lines[at + 1..end], &about, out);
            return (end + 1).min(lines.len());
        }
        if let Some((level, text, taken)) = section(line, lines.get(at + 1).copied().unwrap_or("")) {
            let text = self.inline(text);
            let level = (level + 1).min(6);
            out.push_str(&format!("<h{level}>{text}</h{level}>\n"));
            return at + taken;
        }
        if matches!(line, "'''" | "---" | "- - -" | "***" | "* * *") {
            out.push_str("<hr/>\n");
            return at + 1;
        }
        if line.starts_with("<<<") {
            out.push_str("<bc:hardpage/>");
            return at + 1;
        }
        if let Some((name, rest)) = line.split_once("::").filter(|(n, r)| r.ends_with(']') && r.contains('[') && !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
            let (target, inside) = rest[..rest.len() - 1].split_once('[').unwrap_or((rest, ""));
            match name {
                "image" | "video" | "audio" => {
                    let alt = self.alt(target, inside);
                    out.push_str(&paragraph(&alt));
                    self.caption(&about, out);
                }
                "toc" => {}
                _ => {
                    let text = self.inline(line);
                    out.push_str(&paragraph(&text));
                }
            }
            return at + 1;
        }
        let listed = list_item(line).is_some() || described(line).is_some() || callout(line).is_some();
        if listed && !matches!(about.style.as_str(), "source" | "listing" | "literal" | "verse") {
            self.caption(&about, out);
            return self.list(lines, at, &about, out, &[]);
        }
        // A paragraph: to the blank line, or to a line that begins a block.
        let mut end = at + 1;
        while lines.get(end).is_some_and(|l| !l.is_empty() && delimiter(l).is_none() && !(l.starts_with('[') && l.ends_with(']') && !l.contains(' ') && !l.starts_with("[[[")) && *l != "+" && !(self.joined && (list_item(l).is_some() || described(l).is_some()))) {
            end += 1;
        }
        let text: Vec<&str> = lines[at..end].iter().copied().filter(|l| !l.starts_with("//") || l.starts_with("///")).collect();
        if line.starts_with(' ') && about.style != "normal" && !matches!(about.style.as_str(), "quote" | "verse") {
            self.caption(&about, out);
            out.push_str(&kept_lines(&escaped(&dedented(&text).join("\n")), true));
            return end;
        }
        self.styled(&text, &about, out);
        end
    }

    /// A block's title above it.
    fn caption(&mut self, about: &Said, out: &mut String) {
        if !about.title.is_empty() {
            let title = self.inline(&about.title);
            out.push_str(&paragraph(&format!("<strong>{title}</strong>")));
        }
    }

    /// Lines that are one block by the style said of them, or a paragraph.
    fn styled(&mut self, lines: &[&str], about: &Said, out: &mut String) {
        const KINDS: [&str; 5] = ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"];
        let kind = |k: &str| k[..1].to_string() + &k[1..].to_lowercase();
        if let Some(k) = KINDS.iter().find(|k| **k == about.style) {
            out.push_str(&paragraph(&format!("<strong>{}</strong>", kind(k))));
            self.caption(about, out);
            let text = self.inline(&lines.join("\n"));
            out.push_str(&paragraph(&text));
            return;
        }
        match about.style.as_str() {
            "source" | "listing" | "literal" => {
                self.caption(about, out);
                out.push_str(&kept_lines(&escaped(&lines.join("\n")), true));
            }
            "quote" | "verse" => self.quoted(lines, about, out),
            "stem" | "latexmath" | "asciimath" => self.formula(lines, about, out),
            "comment" => {}
            "pass" => out.push_str(&paragraph(&escaped(&crate::epub::strip_tags(&lines.join(" "))))),
            _ => {
                self.caption(about, out);
                let first = lines.first().copied().unwrap_or("");
                if let Some((k, rest)) = KINDS.iter().find_map(|k| Some((k, first.strip_prefix(k)?.strip_prefix(": ")?))) {
                    out.push_str(&paragraph(&format!("<strong>{}</strong>", kind(k))));
                    let mut lines = lines.to_vec();
                    lines[0] = rest;
                    let text = self.inline(&lines.join("\n"));
                    out.push_str(&paragraph(&text));
                    return;
                }
                let text = self.inline(&lines.join("\n"));
                out.push_str(&paragraph(&text));
            }
        }
    }

    fn quoted(&mut self, lines: &[&str], about: &Said, out: &mut String) {
        self.caption(about, out);
        let mut inside = if about.style == "verse" {
            let text = self.inline_lines(&lines.join("\n"));
            kept_lines(&text, false)
        } else {
            self.blocks(lines)
        };
        let from = [about.places.get(1), about.places.get(2)].into_iter().flatten().map(|p| p.trim().trim_matches('"')).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
        if !from.is_empty() {
            let from = self.inline(&from);
            inside.push_str(&paragraph(&format!("\u{2014} {from}")));
        }
        if !inside.is_empty() {
            out.push_str(&format!("<blockquote>{inside}</blockquote>\n"));
        }
    }

    fn formula(&mut self, lines: &[&str], about: &Said, out: &mut String) {
        self.caption(about, out);
        let tex = about.style == "latexmath" || (about.style == "stem" && self.latex);
        for part in lines.join("\n").split("\n\n").filter(|p| !p.trim().is_empty()) {
            let place = self.math(part, tex, true);
            out.push_str(&paragraph(&place));
        }
    }

    fn math(&mut self, source: &str, tex: bool, display: bool) -> String {
        let source = source.trim();
        let bare = [("$$", "$$"), ("\\[", "\\]"), ("\\(", "\\)"), ("$", "$")].iter().find_map(|(a, b)| source.strip_prefix(a)?.strip_suffix(b)).unwrap_or(source);
        if tex {
            return self.text.put(bare, display);
        }
        match crate::mathml::latex(&crate::mathml::asciimath(bare)) {
            Ok(latex) => self.text.put(&latex, display),
            Err(_) => escaped(bare),
        }
    }

    fn delimited(&mut self, open: &str, lines: &[&str], about: &Said, out: &mut String) {
        let style = about.style.as_str();
        match open.as_bytes()[0] {
            b'|' | b',' | b':' | b'!' if open.contains("===") => {
                self.caption(about, out);
                self.table(open, lines, about, out);
            }
            b'`' => {
                self.caption(about, out);
                out.push_str(&kept_lines(&escaped(&lines.join("\n")), true));
            }
            b'+' if matches!(style, "stem" | "latexmath" | "asciimath") => self.formula(lines, about, out),
            // Text for the web page as it is: its words.
            b'+' => out.push_str(&paragraph(&escaped(&crate::epub::strip_tags(&lines.join(" "))))),
            b'-' if open.len() > 2 || matches!(style, "source" | "listing") => self.listing(lines, about, out),
            b'.' => self.listing(lines, about, out),
            b'_' => self.quoted(lines, about, out),
            _ if style == "quote" || style == "verse" => self.quoted(lines, about, out),
            _ if matches!(style, "stem" | "latexmath" | "asciimath") => self.formula(lines, about, out),
            _ if style == "comment" => {}
            _ => {
                if ["NOTE", "TIP", "IMPORTANT", "WARNING", "CAUTION"].contains(&style) {
                    out.push_str(&paragraph(&format!("<strong>{}{}</strong>", &style[..1], style[1..].to_lowercase())));
                }
                self.caption(about, out);
                let inside = self.blocks(lines);
                out.push_str(&inside);
            }
        }
    }

    fn listing(&mut self, lines: &[&str], about: &Said, out: &mut String) {
        self.caption(about, out);
        // The numbers of the notes on a listing stand at the ends of its lines.
        let lines: Vec<String> = lines
            .iter()
            .map(|l| {
                let mut line = l.to_string();
                let mut marks = Vec::new();
                while let Some((rest, n)) = line.trim_end().strip_suffix('>').and_then(|r| r.rsplit_once('<')).filter(|(_, n)| !n.is_empty() && (*n == "." || n.bytes().all(|b| b.is_ascii_digit()))) {
                    marks.push(format!("({n})"));
                    line = ["//", "#", "--", ";;"].iter().find_map(|c| rest.trim_end().strip_suffix(c)).unwrap_or(rest).trim_end().to_string();
                }
                marks.reverse();
                if marks.is_empty() { line } else { format!("{line} {}", marks.join(" ")) }
            })
            .collect();
        out.push_str(&kept_lines(&escaped(&lines.join("\n")), true));
    }

    /// The list at `at`; the place after it. `outer` are the kinds of the lists it lies in, whose items end it.
    fn list(&mut self, lines: &[&str], at: usize, about: &Said, out: &mut String, outer: &[String]) -> usize {
        let kind_of = |line: &str| {
            callout(line).map(|_| "<1>".to_string()).or_else(|| list_item(line).map(|(k, _, _)| k)).or_else(|| described(line).map(|(_, m, _)| m.to_string()))
        };
        let Some(kind) = kind_of(lines[at]) else { return at + 1 };
        let counts = kind == "<1>" || list_item(lines[at]).is_some_and(|(_, c, _)| c);
        let mut within = outer.to_vec();
        within.push(kind.clone());
        let mut items = String::new();
        let mut k = at;
        while k < lines.len() && kind_of(lines[k]).as_ref() == Some(&kind) {
            // Terms may share one text.
            let mut terms: Vec<String> = Vec::new();
            let mut first;
            loop {
                match described(lines[k]).filter(|(_, m, _)| *m == kind) {
                    Some((term, _, text)) => {
                        terms.push(self.inline(term));
                        first = text;
                    }
                    None => first = callout(lines[k]).or_else(|| list_item(lines[k]).map(|(_, _, t)| t)).unwrap_or(""),
                }
                k += 1;
                let next = k + lines[k..].iter().take_while(|l| l.is_empty()).count();
                if terms.is_empty() || !first.is_empty() || !lines.get(next).is_some_and(|l| described(l).is_some_and(|(_, m, _)| m == kind)) {
                    break;
                }
                k = next;
            }
            let mut text = vec![first];
            let mut inside = String::new();
            // A term's text may begin on the next line, also after a blank one.
            if first.is_empty() {
                let next = k + lines[k..].iter().take_while(|l| l.is_empty()).count();
                if lines.get(next).is_some_and(|l| kind_of(l).is_none() && !begins_block(l) && *l != "+") {
                    k = next;
                    // Text set in from a term is a paragraph, not kept lines.
                    text = vec![lines[k].trim_start()];
                    k += 1;
                }
            }
            while lines.get(k).is_some_and(|l| !l.is_empty() && *l != "+" && kind_of(l).is_none() && !begins_block(l)) {
                if !lines[k].starts_with("//") && !text[0].is_empty() {
                    text.push(lines[k].trim_start());
                }
                k += 1;
            }
            let checked = [("[ ] ", ""), ("[x] ", "\u{2713} "), ("[*] ", "\u{2713} ")].iter().find_map(|(m, shown)| Some((*shown, text[0].strip_prefix(m)?))).filter(|_| terms.is_empty());
            if let Some((shown, rest)) = checked {
                inside.push_str(shown);
                text[0] = rest;
            }
            inside.push_str(&self.inline(&text.join("\n")));
            // What belongs to the item: lists of other kinds, and blocks joined by a line with "+".
            loop {
                let next = k + lines[k..].iter().take_while(|l| l.is_empty()).count();
                let Some(line) = lines.get(next) else {
                    k = next;
                    break;
                };
                if *line == "+" {
                    let mut said = Said::default();
                    let mut block = String::new();
                    k = next + 1;
                    while k < lines.len() && block.is_empty() {
                        if lines[k].is_empty() && !block.is_empty() {
                            break;
                        }
                        let was = k;
                        k = self.block_in_item(lines, k, &mut said, &mut block, &within);
                        if k == was {
                            break;
                        }
                    }
                    inside.push_str(&block);
                    continue;
                }
                // Lines about the block after them are looked past.
                let about_at = next;
                let mut first_line = next;
                let mut said = Said::default();
                while let Some(l) = lines.get(first_line).filter(|l| (l.starts_with('[') && l.ends_with(']')) || (l.starts_with('.') && l.len() > 1 && !l[1..].starts_with(['.', ' ']))) {
                    match l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                        Some(a) => attributes(a, &mut said),
                        None => said.title = l[1..].to_string(),
                    }
                    first_line += 1;
                }
                let deeper = lines.get(first_line).and_then(|l| kind_of(l)).filter(|d| !within.contains(d));
                if deeper.is_some() && self.depth < DEPTH && (about_at == first_line || next == k) {
                    self.depth += 1;
                    self.caption(&said, &mut inside);
                    k = self.list(lines, first_line, &said, &mut inside, &within);
                    self.depth -= 1;
                    continue;
                }
                // Lines set in after a blank one are kept as they are, and belong to the item.
                if next > k && line.starts_with(' ') && kind_of(line).is_none() {
                    let end = next + lines[next..].iter().take_while(|l| !l.is_empty()).count();
                    inside.push_str(&kept_lines(&escaped(&dedented(&lines[next..end]).join("\n")), true));
                    k = end;
                    continue;
                }
                k = if kind_of(line).as_ref() == Some(&kind) { next } else { k };
                break;
            }
            let lead = if terms.is_empty() { String::new() } else { format!("<strong>{}</strong> ", terms.join(", ")) };
            items.push_str(&format!("<li>{lead}{}</li>\n", unwrapped(&inside).trim()));
        }
        let (tag, end) = if counts || about.style == "qanda" { (counted(lines[at], &kind, about), "ol") } else { ("ul".to_string(), "ul") };
        out.push_str(&format!("<{tag}>{items}</{end}>\n"));
        k
    }

    /// A block joined to a list item: it ends at a line with "+" too.
    fn block_in_item(&mut self, lines: &[&str], at: usize, said: &mut Said, out: &mut String, within: &[String]) -> usize {
        let line = lines[at];
        if !line.is_empty() && delimiter(line).is_none() && (list_item(line).is_some() || described(line).is_some()) {
            let about = std::mem::take(said);
            self.caption(&about, out);
            return self.list(lines, at, &about, out, within);
        }
        let joined = std::mem::replace(&mut self.joined, true);
        let end = self.block(lines, at, said, out);
        self.joined = joined;
        end
    }

    fn table(&mut self, open: &str, lines: &[&str], about: &Said, out: &mut String) {
        let mark = match (open.as_bytes()[0], about.named.get("format").map(String::as_str), about.named.get("separator")) {
            (_, _, Some(s)) if !s.is_empty() => if s == "\\t" { '\t' } else { s.chars().next().unwrap_or('|') },
            (b',', ..) | (_, Some("csv"), _) => ',',
            (_, Some("tsv"), _) => '\t',
            (b':', ..) | (_, Some("dsv"), _) => ':',
            (b'!', ..) => '!',
            _ => '|',
        };
        let styles = about.named.get("cols").map(|c| columns(c)).unwrap_or_default();
        let from = lines.iter().take_while(|l| l.is_empty()).count();
        let head = about.option("header") || (!about.option("noheader") && from == 0 && lines.get(1).is_some_and(|l| l.is_empty()) && lines.len() > 2);
        let mut rows: Vec<Vec<Option<(String, char)>>> = Vec::new();
        if matches!(mark, ',' | '\t' | ':') && open.as_bytes()[0] != b'|' || about.named.contains_key("format") {
            for row in crate::rst::separated(&lines.join("\n"), mark) {
                rows.push(row.into_iter().map(|c| Some((c.unwrap_or_default().join("\n"), 'd'))).collect());
            }
        } else {
            let cells = cells(&lines[from..], mark);
            // Without a number of columns, the first line that holds cells has a row.
            let columns = if !styles.is_empty() { styles.len() } else { cells.iter().take_while(|c| c.line == cells[0].line).map(|c| c.wide * c.times).sum::<usize>().max(1) };
            let mut below: Vec<usize> = vec![0; columns];
            let mut row: Vec<Option<(String, char)>> = Vec::new();
            let mut starts = |row: &mut Vec<Option<(String, char)>>, below: &mut Vec<usize>| {
                while row.len() < columns && below[row.len()] > 0 {
                    below[row.len()] -= 1;
                    row.push(None);
                }
                if row.len() >= columns {
                    rows.push(std::mem::take(row));
                    return true;
                }
                false
            };
            for cell in cells {
                for _ in 0..cell.times {
                    while starts(&mut row, &mut below) {}
                    for k in 0..cell.wide.min(columns - row.len()) {
                        let place = row.len();
                        below[place] = cell.high - 1;
                        row.push((k == 0).then(|| (cell.text.clone(), cell.style)));
                    }
                }
            }
            starts(&mut row, &mut below);
            if !row.is_empty() {
                rows.push(row);
            }
        }
        out.push_str("<table>\n");
        for (k, row) in rows.iter().enumerate() {
            out.push_str("<tr>");
            for (place, cell) in row.iter().enumerate() {
                let Some((text, style)) = cell else {
                    out.push_str("<td></td>");
                    continue;
                };
                // A cell without a style of its own has its column's, but not in the head.
                let style = if *style == 'd' && !(head && k == 0) { styles.get(place).copied().unwrap_or('d') } else { *style };
                let inside = match style {
                    'a' => {
                        let lines: Vec<&str> = text.lines().collect();
                        crate::idml::flat(&self.blocks(&lines))
                    }
                    'l' => crate::idml::flat(&kept_lines(&escaped(text), true)),
                    _ => {
                        let parts: Vec<String> = text.split("\n\n").map(|p| self.inline(p.trim())).filter(|p| !p.is_empty()).collect();
                        let text = parts.join("<br/>");
                        let tag = match style {
                            'e' => "em",
                            'm' => "code",
                            's' => "strong",
                            _ => "",
                        };
                        if tag.is_empty() || text.is_empty() { text } else { format!("<{tag}>{text}</{tag}>") }
                    }
                };
                let tag = if (head && k == 0) || style == 'h' { "th" } else { "td" };
                out.push_str(&format!("<{tag}>{inside}</{tag}>"));
            }
            out.push_str("</tr>\n");
        }
        out.push_str("</table>\n");
    }

    // -------------------------------------------------------------- text

    fn with_attributes(&self, text: &str) -> String {
        if !text.contains('{') {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let name = rest[1..].split_once('}').map_or("", |(n, _)| n);
            let named = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
            if named && out.ends_with('\\') {
                out.pop();
                out.push_str(&rest[..name.len() + 2]);
                rest = &rest[name.len() + 2..];
                continue;
            }
            let value = match name {
                "nbsp" => Some("\u{a0}"),
                "sp" | "blank" | "empty" if name != "sp" => Some(""),
                "sp" => Some(" "),
                "zwsp" | "wj" | "shy" => Some(""),
                "amp" => Some("&"),
                "lt" => Some("<"),
                "gt" => Some(">"),
                "quot" => Some("\""),
                "apos" => Some("'"),
                "lsquo" => Some("\u{2018}"),
                "rsquo" => Some("\u{2019}"),
                "ldquo" => Some("\u{201c}"),
                "rdquo" => Some("\u{201d}"),
                "deg" => Some("\u{b0}"),
                "plus" => Some("+"),
                "pp" | "cpp" if !self.attributes.contains_key(name) => Some(if name == "cpp" { "C++" } else { "++" }),
                "brvbar" => Some("\u{a6}"),
                "vbar" => Some("|"),
                "startsb" => Some("["),
                "endsb" => Some("]"),
                "caret" => Some("^"),
                "asterisk" => Some("*"),
                "tilde" => Some("~"),
                "backslash" => Some("\\"),
                "backtick" => Some("`"),
                "two-colons" => Some("::"),
                "two-semicolons" => Some(";;"),
                "hash" => Some("#"),
                "underscore" => Some("_"),
                _ => self.attributes.get(&name.to_lowercase()).map(String::as_str),
            };
            match value.filter(|_| named) {
                Some(value) if out.len() < text.len() * 8 + (1 << 16) => {
                    out.push_str(value);
                    rest = &rest[name.len() + 2..];
                }
                _ => {
                    out.push('{');
                    rest = &rest[1..];
                }
            }
        }
        out + rest
    }

    /// The words that stand for a picture.
    fn alt(&mut self, target: &str, inside: &str) -> String {
        let mut said = Said::default();
        attributes(&self.with_attributes(inside), &mut said);
        // A comma or full stop in the description does not end it, in quotation marks.
        let alt = said.named.get("alt").cloned().or_else(|| comma_parts(inside).first().filter(|p| !p.contains('=')).map(|p| p.trim().trim_matches('"').to_string())).unwrap_or_default();
        let alt = if alt.is_empty() {
            let file = target.rsplit('/').next().unwrap_or("");
            file.rsplit_once('.').map_or(file, |(n, _)| n).replace(['-', '_'], " ")
        } else {
            alt
        };
        escaped(&alt)
    }

    /// Text as one run: a line's end is a space, or a line break after " +".
    fn inline(&mut self, source: &str) -> String {
        let text = self.inline_lines(source);
        text.replace(" +\n", "<br/>").replace('\n', " ").strip_suffix(" +").map_or_else(|| text.replace(" +\n", "<br/>").replace('\n', " "), |t| t.to_string() + "<br/>").trim_end_matches("<br/>").to_string()
    }

    fn inline_lines(&mut self, source: &str) -> String {
        if self.depth > DEPTH {
            return escaped(source);
        }
        self.depth += 1;
        let source = self.with_attributes(source);
        let c: Vec<char> = source.chars().collect();
        let mut out = String::with_capacity(source.len() + 16);
        let mut at = 0;
        while at < c.len() {
            if let Some((html, end)) = self.marked(&c, at).filter(|(_, end)| *end > at) {
                out.push_str(&html);
                at = end;
                continue;
            }
            // An escaped mark is text.
            if c[at] == '\\' && at + 1 < c.len() && !c[at + 1].is_alphanumeric() && c[at + 1] != '\\' && !c[at + 1].is_whitespace() && self.marked(&c, at + 1).is_some() {
                out.push_str(&escaped(&c[at + 1].to_string()));
                at += 2;
                continue;
            }
            // A word goes as a whole, so that a macro's name begins one.
            let mut end = at + 1;
            if c[at].is_alphanumeric() {
                while end < c.len() && c[end].is_alphanumeric() {
                    end += 1;
                }
            }
            out.push_str(&escaped(&c[at..end].iter().collect::<String>()));
            at = end;
        }
        self.depth -= 1;
        out
    }

    /// The marked text, macro or replaced sign that begins at `at`: its HTML and the place after it.
    fn marked(&mut self, c: &[char], at: usize) -> Option<(String, usize)> {
        let starts = |s: &str| s.chars().enumerate().all(|(k, x)| c.get(at + k) == Some(&x));
        let text = |from: usize, to: usize| c[from..to].iter().collect::<String>();
        let word = |x: Option<&char>| x.is_some_and(|x| x.is_alphanumeric() || *x == '_');
        let before = at.checked_sub(1).map(|k| c[k]);
        // The place of `mark` that ends a text begun at `from`; with `alone`, only beside no word.
        let close = |from: usize, mark: &str, alone: bool| {
            let mark: Vec<char> = mark.chars().collect();
            (from + 1..=c.len().saturating_sub(mark.len())).find(|k| {
                c[*k..].starts_with(&mark) && (!alone || (!c[k - 1].is_whitespace() && !word(c.get(k + mark.len())) && c.get(k + mark.len()) != Some(&mark[0]) && c[k - 1] != mark[0]))
            })
        };
        let free = !word(before.as_ref()) && !matches!(before, Some(':' | ';' | '}')) || before.is_none();
        let open = |n: usize| c.get(at + n).is_some_and(|x| !x.is_whitespace());
        match c[at] {
            '+' => {
                for mark in ["+++", "++"] {
                    if starts(mark) {
                        let end = close(at + mark.len(), mark, false)?;
                        let inside = text(at + mark.len(), end);
                        let inside = if mark == "+++" { crate::epub::strip_tags(&inside) } else { inside };
                        return Some((escaped(&inside), end + mark.len()));
                    }
                }
                let end = close(at + 1, "+", true).filter(|_| free && open(1))?;
                let inside = text(at + 1, end);
                Some((if self.older { format!("<code>{}</code>", self.nested(&inside)) } else { escaped(&inside) }, end + 1))
            }
            '`' if self.older => {
                if starts("``") {
                    let end = close(at + 2, "''", false).filter(|_| free && open(2))?;
                    return Some((format!("\u{201c}{}\u{201d}", self.nested(&text(at + 2, end))), end + 2));
                }
                let end = close(at + 1, "`", true).filter(|_| free && open(1));
                // `text' is in quotation marks, unless a backquote ends it first.
                let quote = close(at + 1, "'", true).filter(|q| free && open(1) && end.is_none_or(|e| *q < e) && !text(at + 1, *q).contains('\n'));
                if let (Some(quote), None) = (quote, end) {
                    return Some((format!("\u{2018}{}\u{2019}", self.nested(&text(at + 1, quote))), quote + 1));
                }
                let end = end?;
                Some((format!("<code>{}</code>", escaped(&text(at + 1, end))), end + 1))
            }
            '\'' if self.older && free && open(1) => {
                let end = close(at + 1, "'", true)?;
                Some((format!("<em>{}</em>", self.nested(&text(at + 1, end))), end + 1))
            }
            '`' if starts("``") && c.get(at + 2) != Some(&'`') => {
                let end = close(at + 2, "``", false)?;
                Some((self.code(&text(at + 2, end)), end + 2))
            }
            '`' => {
                let end = close(at + 1, "`", true).filter(|_| free && open(1) && !matches!(before, Some('"' | '\'')))?;
                Some((self.code(&text(at + 1, end)), end + 1))
            }
            q @ ('"' | '\'') if c.get(at + 1) == Some(&'`') => {
                let mark = format!("`{q}");
                let end = close(at + 2, &mark, false).filter(|_| !word(before.as_ref()))?;
                let inside = self.nested(&text(at + 2, end));
                let (a, b) = if q == '"' { ('\u{201c}', '\u{201d}') } else { ('\u{2018}', '\u{2019}') };
                Some((format!("{a}{inside}{b}"), end + 2))
            }
            m @ ('*' | '_' | '#') => {
                let tag = match m {
                    '*' => "strong",
                    '_' => "em",
                    _ => "",
                };
                let double = format!("{m}{m}");
                let (from, end, size) = if starts(&double) {
                    (at + 2, close(at + 2, &double, false)?, 2)
                } else {
                    (at + 1, close(at + 1, &m.to_string(), true).filter(|_| free && open(1))?, 1)
                };
                let inside = self.nested(&text(from, end));
                Some((if tag.is_empty() { inside } else { format!("<{tag}>{inside}</{tag}>") }, end + size))
            }
            m @ ('^' | '~') => {
                let end = close(at + 1, &m.to_string(), false).filter(|e| open(1) && !c[at + 1..*e].iter().any(|x| x.is_whitespace()))?;
                let inside = self.nested(&text(at + 1, end));
                let tag = if m == '^' { "sup" } else { "sub" };
                Some((format!("<{tag}>{inside}</{tag}>"), end + 1))
            }
            '[' => {
                // The role of marked text, an anchor.
                if starts("[[") {
                    let end = close(at + 2, "]]", false)?;
                    if starts("[[[") {
                        let inside = text(at + 3, end);
                        return Some((escaped(&format!("[{}]", inside.split(',').next_back().unwrap_or(""))), end + 3));
                    }
                    return Some((String::new(), end + 2));
                }
                let end = close(at + 1, "]", false)?;
                let inside = text(at + 1, end);
                if !inside.starts_with(['.', '#']) && !inside.chars().all(|x| x.is_alphanumeric() || matches!(x, '-' | '.' | '#' | '_')) || !matches!(c.get(end + 1), Some('*' | '_' | '#' | '`')) {
                    return None;
                }
                let (html, end) = self.marked(c, end + 1)?;
                Some((html, end))
            }
            '<' if starts("<<") => {
                let end = close(at + 2, ">>", false)?;
                let inside = text(at + 2, end);
                let (id, shown) = inside.split_once(',').unwrap_or((&inside, ""));
                Some((self.reference(id, shown), end + 2))
            }
            '<' => {
                // An address between angle brackets.
                let end = close(at + 1, ">", false).filter(|e| !c[at..*e].iter().any(|x| x.is_whitespace()))?;
                let inside = text(at + 1, end);
                (inside.contains("://") || inside.starts_with("mailto:")).then(|| (linked(&escaped(&inside), &inside), end + 1))
            }
            '(' if starts("(((") => Some((String::new(), close(at + 3, ")))", false)? + 3)),
            '(' if starts("((") => {
                let end = close(at + 2, "))", false)?;
                Some((self.nested(&text(at + 2, end)), end + 2))
            }
            '(' => [("(C)", "\u{a9}"), ("(R)", "\u{ae}"), ("(TM)", "\u{2122}")].iter().find(|(s, _)| starts(s)).map(|(s, r)| (r.to_string(), at + s.len())),
            '-' if starts("--") && c.get(at + 2) != Some(&'-') && before != Some('-') => {
                let (l, r) = (before, c.get(at + 2));
                let spaced = l.is_none_or(|x| matches!(x, ' ' | '\n')) && r.is_none_or(|x| matches!(x, ' ' | '\n'));
                (spaced || (word(l.as_ref()) && word(r))).then(|| ("\u{2014}".to_string(), at + 2))
            }
            '-' if starts("->") => Some(("\u{2192}".into(), at + 2)),
            '=' if starts("=>") => Some(("\u{21d2}".into(), at + 2)),
            '.' if starts("...") => Some(("\u{2026}".into(), at + 3)),
            '\'' if word(before.as_ref()) && c.get(at + 1).is_some_and(|x| x.is_alphabetic()) => Some(("\u{2019}".into(), at + 1)),
            '&' => {
                // A named or numbered character.
                let end = (at + 1..c.len().min(at + 12)).find(|k| c[*k] == ';')?;
                let source = text(at, end + 1);
                let named = source[1..source.len() - 1].chars().all(|x| x.is_ascii_alphanumeric() || x == '#');
                let shown = crate::docx::decode_entities(&crate::mathml::named_characters(&source));
                (named && shown != source).then(|| (escaped(&shown), end + 1))
            }
            x if x.is_alphabetic() && !word(before.as_ref()) => self.named(c, at),
            _ => None,
        }
    }

    fn code(&mut self, inside: &str) -> String {
        let inside = inside.strip_prefix('+').and_then(|i| i.strip_suffix('+')).map_or_else(|| self.nested(inside), escaped);
        format!("<code>{}</code>", inside.replace("<code>", "").replace("</code>", ""))
    }

    /// Text inside marks: its attributes are written out already.
    fn nested(&mut self, inside: &str) -> String {
        self.inline_lines(inside)
    }

    fn reference(&mut self, id: &str, shown: &str) -> String {
        let shown = shown.trim();
        if !shown.is_empty() {
            return self.nested(shown);
        }
        let id = id.trim();
        let bare = id.rsplit_once('#').map_or(id, |(_, b)| if b.is_empty() { id } else { b });
        match self.titles.get(bare).cloned() {
            Some(title) => self.nested(&title),
            None => escaped(&format!("[{bare}]")),
        }
    }

    /// An address or a macro ("name:target[text]") at the start of a word.
    fn named(&mut self, c: &[char], at: usize) -> Option<(String, usize)> {
        let name_end = at + c[at..].iter().take(16).take_while(|x| x.is_ascii_alphanumeric()).count();
        if c.get(name_end) != Some(&':') {
            return None;
        }
        let name: String = c[at..name_end].iter().collect();
        let address = matches!(name.as_str(), "http" | "https" | "ftp" | "irc" | "file") && c[name_end..].starts_with(&[':', '/', '/']);
        let known = ["link", "xref", "mailto", "image", "icon", "footnote", "footnoteref", "kbd", "btn", "menu", "pass", "stem", "latexmath", "asciimath", "anchor", "indexterm", "indexterm2", "linkgit"];
        if !address && !known.contains(&name.as_str()) {
            return None;
        }
        let from = if address { at } else { name_end + 1 };
        // A target may be a passthrough itself.
        let mut k = from;
        if c.get(k..).is_some_and(|r| r.starts_with(&['+', '+'])) {
            k = (k + 2..c.len()).find(|k| c[*k..].starts_with(&['+', '+']))? + 2;
        }
        while c.get(k).is_some_and(|x| !x.is_whitespace() && *x != '[' && !(address && matches!(x, '<' | '>'))) {
            k += 1;
        }
        let bracket = c.get(k) == Some(&'[');
        if !bracket && !address {
            return None;
        }
        if !bracket {
            // A bare address does not take the punctuation after it.
            while k > from && matches!(c[k - 1], '.' | ',' | ';' | ':' | ')' | '!' | '?' | '"' | '\'') {
                k -= 1;
            }
            let shown: String = c[from..k].iter().collect();
            return (k > from + name.len() + 3).then(|| (linked(&escaped(&shown), &shown), k));
        }
        let target: String = c[from..k].iter().collect::<String>().replace("++", "");
        // To the closing bracket, past those inside, and past an escaped one.
        let mut deep = 0;
        let end = (k + 1..c.len()).find(|j| {
            match c[*j] {
                '[' if name.starts_with("footnote") => deep += 1,
                ']' if c[j - 1] == '\\' => {}
                ']' if deep > 0 => deep -= 1,
                ']' => return true,
                _ => {}
            }
            false
        })?;
        let inside: String = c[k + 1..end].iter().collect::<String>().replace("\\]", "]");
        let html = match name.as_str() {
            "xref" => self.reference(&target, &inside),
            "image" => self.alt(&target, &inside),
            // A small picture in the text: what it is called.
            "icon" => escaped(&target.replace(['-', '_'], " ")),
            "anchor" | "indexterm" => String::new(),
            "indexterm2" => self.nested(&inside),
            "linkgit" => escaped(&format!("{target}({inside})")),
            "footnote" | "footnoteref" => {
                let note = self.nested(&inside).replace('\n', " ");
                if note.is_empty() {
                    return Some((String::new(), end + 1));
                }
                self.notes.push(note);
                format!("<sup>{}</sup>", self.notes.len())
            }
            "kbd" => escaped(&inside.split('+').map(str::trim).collect::<Vec<_>>().join("+")),
            "btn" => escaped(&inside),
            "menu" => escaped(&if inside.is_empty() { target } else { format!("{target} > {inside}") }),
            "pass" => {
                if target.contains('q') { self.nested(&inside) } else { escaped(&crate::epub::strip_tags(&inside)) }
            }
            "stem" => {
                let tex = self.latex;
                self.math(&inside, tex, false)
            }
            "latexmath" => self.math(&inside, true, false),
            "asciimath" => self.math(&inside, false, false),
            _ => {
                let target = if name == "mailto" { format!("mailto:{target}") } else { target };
                // The text may have attributes after it; a caret opens a new window.
                let shown = match comma_parts(&inside) {
                    parts if inside.contains('=') => parts.first().filter(|p| !p.contains('=')).map(|p| p.trim().trim_matches('"').to_string()).unwrap_or_default(),
                    _ => inside.clone(),
                };
                let shown = shown.strip_suffix('^').unwrap_or(&shown).to_string();
                let shown = if shown.is_empty() { escaped(target.strip_prefix("mailto:").unwrap_or(&target)) } else { self.nested(&shown) };
                linked(&shown, &target)
            }
        };
        Some((html, end + 1))
    }
}

/// A note on a listing: its text ("<1> text").
fn callout(line: &str) -> Option<&str> {
    let (n, text) = line.strip_prefix('<')?.split_once("> ")?;
    (n == "." || (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).then(|| text.trim_start())
}

/// Whether a line begins a block that ends the text of a list item.
fn begins_block(line: &str) -> bool {
    delimiter(line).is_some() || (line.starts_with('[') && line.ends_with(']') && !line.contains("]["))
}

fn dedented<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let least = lines.iter().filter(|l| !l.is_empty()).map(|l| l.len() - l.trim_start_matches(' ').len()).min().unwrap_or(0);
    lines.iter().map(|l| l.get(least..).unwrap_or("")).collect()
}

/// The columns a cols attribute gives, each its style ("1,2", "3*", "2*,1a").
fn columns(cols: &str) -> Vec<char> {
    let mut out = Vec::new();
    for column in cols.split([',', ';']) {
        let (times, column) = column.split_once('*').map_or((1, column), |(n, c)| (n.trim().parse::<usize>().unwrap_or(1).clamp(1, 500), c));
        let style = column.trim().chars().last().filter(|c| "adehlmsv".contains(*c)).unwrap_or('d');
        out.extend(std::iter::repeat_n(style, times));
    }
    out.truncate(500);
    out
}

struct Cell {
    text: String,
    style: char,
    wide: usize,
    high: usize,
    times: usize,
    line: usize,
}

/// The cells of a table's lines: before a cell's mark may stand how far it reaches, how often it is repeated, how it is
/// placed and its style ("2.3+^s|").
fn cells(lines: &[&str], mark: char) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let mut rest = *line;
        let mut first = true;
        loop {
            // The next mark that is not escaped.
            let mut from = 0;
            let at = loop {
                match rest[from..].find(mark).map(|k| from + k) {
                    Some(k) if rest[..k].ends_with('\\') => from = k + mark.len_utf8(),
                    other => break other,
                }
            };
            let piece = &rest[..at.unwrap_or(rest.len())];
            let mut spec = (1, 1, 1, 'd');
            let mut text = piece;
            if at.is_some() {
                let begin = piece.rfind(' ').map_or(0, |k| k + 1);
                if let Some(s) = cell_spec(&piece[begin..]).filter(|_| first || begin > 0) {
                    spec = s;
                    text = &piece[..begin];
                }
            }
            if let Some(last) = out.last_mut() {
                if first && !last.text.is_empty() {
                    last.text.push('\n');
                }
                last.text.push_str(&text.replace(&format!("\\{mark}"), &mark.to_string()));
            }
            let Some(at) = at else { break };
            out.push(Cell { text: String::new(), style: spec.3, wide: spec.0, high: spec.1, times: spec.2, line: n });
            rest = &rest[at + mark.len_utf8()..];
            first = false;
        }
    }
    for c in &mut out {
        c.text = c.text.trim().to_string();
    }
    out
}

fn cell_spec(text: &str) -> Option<(usize, usize, usize, char)> {
    let mut spec = (1, 1, 1, 'd');
    let mut rest = text;
    if let Some(at) = rest.find(['+', '*']) {
        let (wide, high) = rest[..at].split_once('.').unwrap_or((&rest[..at], ""));
        let number = |t: &str| if t.is_empty() { Some(1) } else { t.parse::<usize>().ok().map(|n| n.clamp(1, 1000)) };
        if rest.as_bytes()[at] == b'*' {
            spec.2 = number(wide)?;
        } else {
            (spec.0, spec.1) = (number(wide)?, number(high)?);
        }
        rest = &rest[at + 1..];
    }
    let rest = rest.trim_start_matches(['<', '>', '^', '.']);
    match rest.len() {
        0 => {}
        1 if "adehlmsv".contains(rest) => spec.3 = rest.chars().next()?,
        _ => return None,
    }
    Some(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(source: &str) -> String {
        read(source).text.html
    }

    /// The title, the authors, attributes in the text, conditions and comments.
    #[test]
    fn header_and_attributes() {
        let read = read("= A *book*\nAnn Bee <a@b.c>; Carl D\nv1, 2026\n:thing: The Thing\n\nAbout {thing}, {other} and \\{thing}.\n\nifdef::thing[]\nShown.\nendif::[]\nifndef::thing[Hidden.]\n\n////\nlong\n////\n// short\ninclude::part.adoc[]\n");
        assert_eq!(read.text.html, "<h1>A <strong>book</strong></h1>\n<p>Ann Bee</p>\n<p>Carl D</p>\n<p>v1, 2026</p>\n<p>About The Thing, {other} and {thing}.</p>\n<p>Shown.</p>\n");
        assert_eq!((read.title.as_str(), read.authors, read.missing), ("A book", vec!["Ann Bee".to_string(), "Carl D".into()], vec!["part.adoc".to_string()]));
    }

    #[test]
    fn marks() {
        assert_eq!(
            html("A *b* _c_ `d` *_e_* f**g**h, H~2~O, x^2^, #i#, \"`j`\", it's -- so... 2 * 3 * 4 a_b_c \\*k*."),
            "<p>A <strong>b</strong> <em>c</em> <code>d</code> <strong><em>e</em></strong> f<strong>g</strong>h, H<sub>2</sub>O, x<sup>2</sup>, i, \u{201c}j\u{201d}, it\u{2019}s \u{2014} so\u{2026} 2 * 3 * 4 a_b_c *k*.</p>\n"
        );
        assert_eq!(
            html("[[t]]\n== Part\n\nSee <<t>>, <<t,this>>, https://a.b/[site], http://c.d/e. Note.footnote:[The _note_.] +\nkbd:[Ctrl+C] image:x.png[A cat]"),
            "<h2>Part</h2>\n<p>See Part, this, <a href=\"https://a.b/\">site</a>, <a href=\"http://c.d/e\">http://c.d/e</a>. Note.<sup>1</sup><br/>Ctrl+C A cat</p>\n<p>1 The <em>note</em>.</p>\n"
        );
    }

    /// A document with a line under its title is written with the older marks.
    #[test]
    fn older_marks() {
        assert_eq!(
            html("Title\n=====\n\nA 'b' +c 'd'+ `e *f*` ``g'' don't.\n\nPart\n----\n\nEnd"),
            "<h1>Title</h1>\n<p>A <em>b</em> <code>c <em>d</em></code> <code>e *f*</code> \u{201c}g\u{201d} don\u{2019}t.</p>\n<h2>Part</h2>\n<p>End</p>\n"
        );
    }

    #[test]
    fn lists() {
        assert_eq!(
            html(".Things\n* one\n** in\n* two\ngoes on\n+\nJoined.\n+\n----\ncode <1>\n----\n<1> The code\n\n* three\n\n. a\n.. b\n"),
            "<p><strong>Things</strong></p>\n<ul><li>one<ul><li>in</li>\n</ul></li>\n<li>two goes on<p>Joined.</p>\n<p><code>code (1)</code></p>\n<ol><li>The code</li>\n</ol></li>\n<li>three<ol><li>a<ol type=\"a\"><li>b</li>\n</ol></li>\n</ol></li>\n</ul>\n"
        );
        assert_eq!(
            html("one:: What\ntwo::\n  Next line.\nthree::\nfour:: Both\n* x"),
            "<ul><li><strong>one</strong> What</li>\n<li><strong>two</strong> Next line.</li>\n<li><strong>three, four</strong> Both<ul><li>x</li>\n</ul></li>\n</ul>\n"
        );
        assert_eq!(html("* one\n+\nJoined.\n* two"), "<ul><li>one<p>Joined.</p></li>\n<li>two</li>\n</ul>\n");
    }

    #[test]
    fn blocks() {
        assert_eq!(
            html("NOTE: Mind.\n\n[TIP]\n====\nIn it.\n====\n\n[source,c]\n----\nint a;\n  b < c;\n----\n\n kept\n"),
            "<p><strong>Note</strong></p>\n<p>Mind.</p>\n<p><strong>Tip</strong></p>\n<p>In it.</p>\n<p><code>int a;</code><br/><code>&#160;&#160;b &lt; c;</code></p>\n<p><code>kept</code></p>\n"
        );
        assert_eq!(
            html("[quote, Ann, Book]\n____\nSo.\n____\n\n[verse]\nOne\n  two\n\nimage::a/my-cat.png[]\n\n'''\n"),
            "<blockquote><p>So.</p>\n<p>\u{2014} Ann, Book</p>\n</blockquote>\n<blockquote><p>One<br/>&#160;&#160;two</p>\n</blockquote>\n<p>my cat</p>\n<hr/>\n"
        );
        assert_eq!(read(":stem: latexmath\n\nSo stem:[x^2] and asciimath:[1/2].\n\n[stem]\n++++\na = b\n++++\n").text.formulas.len(), 3);
    }

    #[test]
    fn tables() {
        assert_eq!(
            html("[cols=\"1,2a,^1\",options=\"header\"]\n|===\n|A |B |C\n\n|1\n|* x\n* y\n|3\n\n2+|wide |z\n.2+|tall |p |q\n|r |s\n|===\n"),
            "<table>\n<tr><th>A</th><th>B</th><th>C</th></tr>\n<tr><td>1</td><td>x<br/>y</td><td>3</td></tr>\n<tr><td>wide</td><td></td><td>z</td></tr>\n<tr><td>tall</td><td>p</td><td>q</td></tr>\n<tr><td></td><td>r</td><td>s</td></tr>\n</table>\n"
        );
        assert_eq!(html("|===\n|a \\| b |c\n|d |e\n|===\n"), "<table>\n<tr><td>a | b</td><td>c</td></tr>\n<tr><td>d</td><td>e</td></tr>\n</table>\n");
        assert_eq!(html(",===\na,\"b, c\"\n,===\n"), "<table>\n<tr><td>a</td><td>b, c</td></tr>\n</table>\n");
    }

    /// Text cut short at any place, attributes that name each other, and deep nesting are read without a crash.
    #[test]
    fn damaged_text() {
        let source = "= T\nA <b>\n:x: {y}\n:y: {x}{x}\n\n[cols=\"2*,3a\"]\n|===\n3+|a .3+|é\n5*|{x}\n|===\n\n* a\n+\n--\nb:: c\n--\n\n<<x,`y`>> *_`+z+`_* footnote:[a[b]] \"`q`\" ``w'' [[i]](((j))) stem:[a/b] &amp;\n\n----\nk <1>\n----\n<1> l\n";
        for k in (0..=source.len()).filter(|k| source.is_char_boundary(*k)) {
            let _ = read(&source[..k]);
            let _ = read(&source[k..]);
        }
        let _ = read(&format!("{}x", "*_".repeat(5000)));
        let _ = read(&(0..200).map(|n| format!("{} x\n", ["*", "."][n % 2].repeat(n % 9 + 1))).collect::<String>());
        let grown: String = (1..40).map(|n| format!(":a{n}: {{a{}}}{{a{}}}\n", n - 1, n - 1)).collect();
        let _ = read(&format!(":a0: xxxxxxxxxx\n{grown}\n{{a39}}\n"));
    }
}
