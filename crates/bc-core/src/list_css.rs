//! How a style sheet counts the lists of a page. Many books and web pages say in CSS, not in the list, that its items
//! are lettered: calibre writes every EPUB so. The list-style of the rules that fit an ol, ul or li is put in its style
//! attribute, where the page reader (web_page) looks for it.

use crate::epub::{find_ci, tag_attr, tag_end};
use std::borrow::Cow;

#[derive(Debug, Default)]
struct Element {
    name: String,
    id: String,
    classes: Vec<String>,
}

impl Element {
    fn fits(&self, given: &Element) -> bool {
        (self.name.is_empty() || self.name == given.name) && (self.id.is_empty() || self.id == given.id) && self.classes.iter().all(|c| given.classes.contains(c))
    }
}

#[derive(Debug)]
struct Rule {
    /// The element and, before it, those it lies in; `true` where the next one lies right in it.
    path: Vec<(Element, bool)>,
    weight: (bool, usize),
    value: String,
}

/// The page with each list's and item's style from its style elements and the sheets it names, which `sheet` gives by
/// their address.
pub(crate) fn applied<'a>(html: &'a str, sheet: &dyn Fn(&str) -> Option<String>) -> Cow<'a, str> {
    let rules = rules(&sheets(html, sheet));
    if rules.is_empty() {
        return Cow::Borrowed(html);
    }
    let mut out = String::with_capacity(html.len() + html.len() / 16);
    let mut open: Vec<Element> = Vec::new();
    let mut at = 0;
    while let Some(k) = html[at..].find('<').map(|k| at + k) {
        out.push_str(&html[at..k]);
        if html[k..].starts_with("<!--") {
            at = html[k..].find("-->").map_or(html.len(), |e| k + e + 3);
            out.push_str(&html[k..at]);
            continue;
        }
        let end = tag_end(html, k);
        let tag = &html[k..end];
        at = end;
        let closes = tag.starts_with("</");
        let name = tag[1 + usize::from(closes)..].split(|c: char| c.is_whitespace() || matches!(c, '>' | '/')).next().unwrap_or("").to_ascii_lowercase();
        if closes {
            if let Some(n) = open.iter().rposition(|e| e.name == name) {
                open.truncate(n);
            }
        }
        if closes || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push_str(tag);
            continue;
        }
        if matches!(name.as_str(), "script" | "style") && !tag.ends_with("/>") {
            at = find_ci(html, &format!("</{name}"), end).unwrap_or(html.len());
            out.push_str(&html[k..at]);
            continue;
        }
        if name == "li" {
            // The item before it, when that has no end tag.
            if let Some(n) = open.iter().rposition(|e| matches!(e.name.as_str(), "li" | "ol" | "ul" | "menu")).filter(|&n| open[n].name == "li") {
                open.truncate(n);
            }
        }
        let classes = tag_attr(tag, "class").unwrap_or_default().split_whitespace().map(str::to_string).collect();
        open.push(Element { name, id: tag_attr(tag, "id").unwrap_or_default(), classes });
        let name = open.last().map_or("", |e| e.name.as_str());
        let own = tag_attr(tag, "style").unwrap_or_default();
        let value = if matches!(name, "ol" | "ul" | "li") && !own.to_ascii_lowercase().contains("list-style") { value(&rules, &open) } else { None };
        match value {
            Some(value) => {
                let (start, rest) = tag.split_at(1 + name.len());
                out.push_str(&format!("{start} style=\"list-style: {value}; {}\"{rest}", own.replace('"', "&quot;")));
            }
            None => out.push_str(tag),
        }
        if tag.ends_with("/>") || matches!(name, "br" | "hr" | "img" | "link" | "meta" | "input" | "col" | "wbr" | "source") {
            open.pop();
        }
    }
    out.push_str(&html[at..]);
    Cow::Owned(out)
}

/// The text of the page's style sheets, in its order.
fn sheets(html: &str, sheet: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut at = 0;
    loop {
        let style = find_ci(html, "<style", at);
        let link = find_ci(html, "<link", at);
        match (style, link) {
            (Some(k), l) if l.is_none_or(|l| k < l) => {
                let from = tag_end(html, k);
                at = find_ci(html, "</style", from).unwrap_or(html.len());
                out.push_str(&html[from..at]);
            }
            (_, Some(k)) => {
                at = tag_end(html, k);
                let tag = &html[k..at];
                if tag_attr(tag, "rel").is_some_and(|r| r.split_whitespace().any(|r| r.eq_ignore_ascii_case("stylesheet"))) {
                    out.extend(tag_attr(tag, "href").and_then(|h| sheet(&h)));
                }
            }
            _ => return out,
        }
        out.push('\n');
    }
}

/// The rules that say how a list counts.
fn rules(css: &str) -> Vec<Rule> {
    let mut out = Vec::new();
    if find_ci(css, "list-style", 0).is_none() {
        return out;
    }
    let mut text = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(k) = rest.find("/*") {
        text.push_str(&rest[..k]);
        rest = rest[k..].find("*/").map_or("", |e| &rest[k + e + 2..]);
    }
    text.push_str(rest);
    block(&text, &mut out);
    out
}

fn block(css: &str, out: &mut Vec<Rule>) {
    let mut rest = css;
    while let Some(k) = rest.find(['{', ';', '}']) {
        let (before, sign) = (rest[..k].trim(), rest.as_bytes()[k]);
        rest = &rest[k + 1..];
        // An @import, or an end with no beginning.
        if sign != b'{' {
            continue;
        }
        let mut depth = 1;
        let end = rest
            .bytes()
            .position(|b| {
                depth += i32::from(b == b'{') - i32::from(b == b'}');
                depth == 0
            })
            .unwrap_or(rest.len());
        let inside = &rest[..end];
        rest = rest.get(end + 1..).unwrap_or("");
        let before = before.trim_start_matches("<!--").trim_start();
        if before.starts_with('@') {
            // What a screen shows.
            let name = before.to_ascii_lowercase();
            if name.starts_with("@supports") || name.starts_with("@layer") || name.starts_with("@media") && !name.contains("print") && !name.contains("speech") {
                block(inside, out);
            }
            continue;
        }
        let Some((value, important)) = inside.split(';').rev().find_map(|d| {
            let (key, value) = d.split_once(':')?;
            matches!(key.trim().to_ascii_lowercase().as_str(), "list-style" | "list-style-type").then(|| {
                let value = value.trim();
                let plain = value.split('!').next().unwrap_or("").trim();
                (plain.replace(['"', '<', '>', '&'], " "), plain.len() < value.len())
            })
        }) else {
            continue;
        };
        for selector in before.split(',') {
            if let Some((path, weight)) = path(selector) {
                out.push(Rule { path, weight: (important, weight), value: value.clone() });
            }
        }
    }
}

/// A selector of names, classes and ids, one in another; nothing for one that asks for more.
fn path(selector: &str) -> Option<(Vec<(Element, bool)>, usize)> {
    let mut out: Vec<(Element, bool)> = Vec::new();
    let mut weight = 0;
    for word in selector.replace('>', " > ").split_whitespace() {
        if word == ">" {
            out.last_mut()?.1 = true;
            continue;
        }
        if word.contains([':', '[', '+', '~', '\\']) {
            return None;
        }
        let mut e = Element::default();
        let mut from = 0;
        for to in word.char_indices().skip(1).filter(|(_, c)| matches!(c, '.' | '#')).map(|(k, _)| k).chain([word.len()]) {
            let part = &word[from..to];
            match part.as_bytes()[0] {
                b'.' => e.classes.push(part[1..].to_string()),
                b'#' => e.id = part[1..].to_string(),
                b'*' => {}
                _ => e.name = part.to_ascii_lowercase(),
            }
            from = to;
        }
        weight += 10_000 * usize::from(!e.id.is_empty()) + 100 * e.classes.len() + usize::from(!e.name.is_empty());
        out.push((e, false));
    }
    (!out.is_empty()).then_some((out, weight))
}

fn fits(path: &[(Element, bool)], open: &[Element]) -> bool {
    let (Some(((last, _), outer)), Some((given, around))) = (path.split_last(), open.split_last()) else { return false };
    if !last.fits(given) {
        return false;
    }
    match outer.last() {
        None => true,
        Some((_, true)) => fits(outer, around),
        Some(_) => (1..=around.len()).rev().any(|n| fits(outer, &around[..n])),
    }
}

/// What the strongest rule for the innermost open element says, the last of those as strong.
fn value<'r>(rules: &'r [Rule], open: &[Element]) -> Option<&'r str> {
    rules.iter().filter(|r| fits(&r.path, open)).max_by_key(|r| r.weight).map(|r| r.value.as_str()).filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strongest_rule_counts() {
        let css = "/* a { } */ @import 'x.css'; .a, ol.b { margin: 0; list-style-type: lower-alpha } ol ol { list-style: upper-roman outside } ol { list-style-type: decimal }\
                   @media print { ol { list-style-type: none !important } } @media screen { li.x > ol { list-style-type: lower-greek } } #n { list-style: none } ol:first-child { list-style: none }";
        let page = |body: &str| applied(&format!("<style>{css}</style>{body}"), &|_| None).split("</style>").nth(1).unwrap().to_string();
        assert_eq!(page("<ol class=a><li>x"), "<ol style=\"list-style: lower-alpha; \" class=a><li>x");
        assert_eq!(page("<ol><li>x<li><ol>"), "<ol style=\"list-style: decimal; \"><li>x<li><ol style=\"list-style: upper-roman outside; \">");
        assert_eq!(page("<ol style='list-style: square'><li class='x y'><ol style='color: red'></ol><p><ol>"), "<ol style='list-style: square'><li class='x y'><ol style=\"list-style: lower-greek; color: red\" style='color: red'></ol><p><ol style=\"list-style: upper-roman outside; \">");
        assert_eq!(page("<ul id=n><p>"), "<ul style=\"list-style: none; \" id=n><p>");
        // A sheet the page names; a page without a rule for lists stays as it is.
        assert_eq!(applied("<link rel=stylesheet href=s.css><ul>", &|h| (h == "s.css").then(|| "ul{list-style-type:decimal}".into())), "<link rel=stylesheet href=s.css><ul style=\"list-style: decimal; \">");
        assert!(matches!(applied("<style>ol{margin:0}</style><ol>", &|_| None), Cow::Borrowed(_)));
    }
}
