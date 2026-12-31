//! A web page made ready for the HTML import chain (`import_chain::html_chain`), whoever wrote its HTML: a site, a book
//! or one of BrailleCraft's own readers. BrailleCraft's own addition: the steps of the chain copy a tag as a style
//! code and take the spaces beside it away, which ran words, table cells and fractions together.
//!
//! - An element within a line that no step knows gives way to its text, so that the words around it stay apart; one
//!   that gives a style of the template keeps its spaces.
//! - The items of a numbered list have their numbers, as a browser counts them (start, reversed, type, value and the
//!   list-style of a style attribute).
//! - A table is an outline, a level for each column, as the other imports write one; a table that only lays the page
//!   out is its cells, one after another.
//! - A formula in MathML is taken out of the text and goes the way of a LaTeX file's (`latex::Text`).
//! - The lines of a pre element stay lines.
//! - Text that stands in a block with no style of its own (a div) is a paragraph.

use std::borrow::Cow;

use crate::epub::{element_end, find_ci, strip_tags, tag_attr, tag_end, tag_name};
use crate::latex::Text;

/// What the pages of an EPUB that BrailleCraft wrote have in their html element.
pub(crate) const OWN: &str = "xmlns:bc=\"https://blindcraft.dev/braillecraft\"";

/// How deep tables may lie in each other before their tags are looked past.
const DEPTH: usize = 40;

/// Makes the text's HTML ready. `styles` are the styles of the template (none given: any may be there).
pub fn prepare(text: &mut Text, styles: &[String]) {
    let html = std::mem::take(&mut text.html);
    let html = crate::list_css::applied(&html, &|_| None);
    let mut page = Page { text, styles, depth: 0, lists: Vec::new(), links: Vec::new(), number: None, cell: false, after_list: false, paragraph: false, own: html.contains(OWN), named: Vec::new(), levels: None, out: String::with_capacity(html.len() + html.len() / 8) };
    page.content(&html);
    let out = page.out;
    text.html = own_lines(&whole_links(&out));
}

/// The bytes of a web page as a text whose HTML is ready, and what turns its HTML into the page's bytes again. A page
/// that is not UTF-8 is read byte by byte and goes back so.
pub fn read(bytes: &[u8], styles: &[String]) -> (Text, bool) {
    let (html, whole) = match std::str::from_utf8(bytes) {
        Ok(s) => (Cow::Borrowed(s), true),
        Err(_) => (Cow::Owned(bytes.iter().map(|&b| char::from(b)).collect::<String>()), false),
    };
    let mut text = Text::marked(&html);
    text.html = html.into_owned();
    prepare(&mut text, styles);
    (text, whole)
}

/// The HTML of `read` as the chain's bytes.
pub fn bytes(html: &str, whole: bool) -> Vec<u8> {
    if whole {
        return html.as_bytes().to_vec();
    }
    // What was not a byte of the page came in with a formula or a number: written as a reference.
    let mut out = Vec::with_capacity(html.len());
    for c in html.chars() {
        match u8::try_from(u32::from(c)) {
            Ok(b) => out.push(b),
            Err(_) => out.extend_from_slice(format!("&#{};", u32::from(c)).as_bytes()),
        }
    }
    out
}

/// An open list: the number of its next item, how it counts and how a number is written ("%" stands for it).
struct List {
    counts: bool,
    next: i64,
    step: i64,
    kind: Kind,
    form: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Decimal,
    /// With a 0 before one digit.
    Zero,
    Lower,
    Upper,
    LowerRoman,
    UpperRoman,
    Greek,
    /// One of the forms only Scribus has, by its number there.
    Scribus(u8),
    None,
}

impl Kind {
    /// An ol's or li's type attribute.
    pub fn of_type(value: &str) -> Option<Kind> {
        Some(match value.trim() {
            "1" => Kind::Decimal,
            "a" => Kind::Lower,
            "A" => Kind::Upper,
            "i" => Kind::LowerRoman,
            "I" => Kind::UpperRoman,
            _ => return None,
        })
    }

    /// The list-style or list-style-type a style attribute sets.
    fn of_style(style: &str) -> Option<Kind> {
        let style = style.to_ascii_lowercase();
        let value = style.split(';').rev().find_map(|d| d.split_once(':').filter(|(k, _)| matches!(k.trim(), "list-style" | "list-style-type")))?.1;
        value.split_whitespace().find_map(|w| {
            Some(match w {
                "decimal" => Kind::Decimal,
                "decimal-leading-zero" => Kind::Zero,
                "lower-alpha" | "lower-latin" => Kind::Lower,
                "upper-alpha" | "upper-latin" => Kind::Upper,
                "lower-roman" => Kind::LowerRoman,
                "upper-roman" => Kind::UpperRoman,
                "lower-greek" => Kind::Greek,
                "none" | "disc" | "circle" | "square" => Kind::None,
                _ => return None,
            })
        })
    }

    /// The number written this way; one it cannot write is written in digits.
    pub fn number(self, n: i64) -> String {
        let letters = |alphabet: &[char]| {
            let (mut n, base) = (n, alphabet.len() as i64);
            let mut out = Vec::new();
            while n > 0 {
                out.push(alphabet[((n - 1) % base) as usize]);
                n = (n - 1) / base;
            }
            out.iter().rev().collect::<String>()
        };
        match self {
            Kind::Zero if (0..10).contains(&n) => format!("0{n}"),
            Kind::Lower if n > 0 => letters(&('a'..='z').collect::<Vec<_>>()),
            Kind::Upper if n > 0 => letters(&('A'..='Z').collect::<Vec<_>>()),
            Kind::Greek if n > 0 => letters(&"αβγδεζηθικλμνξοπρστυφχψω".chars().collect::<Vec<_>>()),
            Kind::Scribus(form) if (1..100_000).contains(&n) => crate::scribus::list_number(form, n as usize),
            Kind::LowerRoman if (1..4000).contains(&n) => crate::word::roman(n).to_lowercase(),
            Kind::UpperRoman if (1..4000).contains(&n) => crate::word::roman(n).to_uppercase(),
            _ => n.to_string(),
        }
    }
}

/// The start tag's name and attributes of a numbered list one of BrailleCraft's own readers writes: how it counts, how
/// a number is written ("%" stands for it) and the first number.
pub(crate) fn numbered(kind: Kind, form: &str, start: i64) -> String {
    let mut out = String::from("ol");
    let letter = match kind {
        Kind::Lower => "a",
        Kind::Upper => "A",
        Kind::LowerRoman => "i",
        Kind::UpperRoman => "I",
        _ => "",
    };
    if !letter.is_empty() {
        out.push_str(&format!(" type=\"{letter}\""));
    }
    if form != "%." {
        out.push_str(&format!(" bc:form=\"{}\"", attribute(form)));
    }
    if start != 1 {
        out.push_str(&format!(" start=\"{start}\""));
    }
    out
}

/// An item's start tag with the number its file gives it.
pub(crate) fn item_tag(number: &str) -> String {
    format!("<li bc:number=\"{}\">", attribute(number))
}

fn attribute(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// What stands for the start and end tags of an element within a line that has no code of its own: nothing, or what a
/// browser shows it as.
fn plain_inline(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "span" | "font" | "small" | "big" | "abbr" | "time" | "mark" | "bdi" | "bdo" | "data" | "label" | "ins" | "wbr" | "nobr" | "tt" | "s" | "strike" | "del"
        | "ruby" | "rb" | "rt" | "rp" | "rtc" | "output" | "meter" | "progress" | "button" | "slot" | "picture" | "map" | "blink" | "marquee" | "applet" | "object"
        | "audio" | "video" | "canvas" | "iframe" | "noscript" | "basefont" | "tbody" | "thead" | "tfoot" => ("", ""),
        "cite" | "dfn" | "var" => ("<em>", "</em>"),
        "kbd" | "samp" => ("<code>", "</code>"),
        "q" => ("&#8220;", "&#8221;"),
        _ => return None,
    })
}

/// A ruby element's inside as text: each part with the reading printed over it.
fn annotated(html: &str) -> String {
    let mut out = String::new();
    let (mut bases, mut readings): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    // Whether a new part begins with the next text, and the element the text is in.
    let (mut new, mut inside) = (true, String::new());
    let write = |bases: &mut Vec<String>, readings: &mut Vec<String>, out: &mut String| {
        let (b, r) = (std::mem::take(bases), std::mem::take(readings));
        if b.len() == r.len() {
            b.iter().zip(&r).for_each(|(b, r)| out.push_str(&crate::japanese::annotated(b, r)));
        } else {
            out.push_str(&crate::japanese::annotated(&b.concat(), &r.concat()));
        }
    };
    let mut at = 0;
    while at < html.len() {
        if html[at..].starts_with('<') {
            let end = tag_end(html, at);
            let tag = &html[at..end];
            let name = tag_name(tag);
            if matches!(name.as_str(), "rb" | "rt" | "rp" | "rtc") {
                inside = if tag.starts_with("</") || name == "rtc" { String::new() } else { name };
                new = true;
            }
            at = end;
            continue;
        }
        let end = html[at..].find('<').map_or(html.len(), |k| at + k);
        let text = &html[at..end];
        at = end;
        if inside == "rp" || (new && text.trim().is_empty()) {
            continue;
        }
        if inside != "rt" && !readings.is_empty() {
            write(&mut bases, &mut readings, &mut out);
        }
        let parts = if inside == "rt" { &mut readings } else { &mut bases };
        match parts.last_mut().filter(|_| !new) {
            Some(last) => last.push_str(text),
            None => parts.push(text.to_string()),
        }
        new = false;
    }
    write(&mut bases, &mut readings, &mut out);
    out
}

/// Elements within a line that the steps of the chain write with the spaces around them.
fn known_inline(name: &str) -> bool {
    matches!(name, "b" | "i" | "u" | "it" | "em" | "strong" | "other" | "code" | "sub" | "sup" | "acronym")
}

/// Elements that hold blocks or stand between them, and have no style of their own.
fn holds_blocks(name: &str) -> bool {
    matches!(
        name,
        "div" | "section" | "article" | "header" | "footer" | "nav" | "main" | "aside" | "figure" | "details" | "fieldset" | "form" | "dialog" | "hgroup" | "search" | "center"
            | "menuitem" | "select" | "optgroup" | "datalist" | "noframes" | "frameset" | "tr" | "td" | "th" | "caption" | "isindex"
    )
}

/// Elements whose text is a line of its own: a paragraph, unless they hold blocks.
fn is_line(name: &str) -> bool {
    matches!(name, "figcaption" | "summary" | "legend" | "option" | "textarea")
}

/// The elements of SGML documents in the ICADD form, which the chain knows, as they are.
fn is_icadd(name: &str) -> bool {
    matches!(
        name,
        "para" | "note" | "tnote" | "list" | "litem" | "listing" | "lit" | "au" | "fn" | "ti" | "ipp" | "anchor" | "xref" | "book" | "box" | "bq" | "fig" | "lhead"
    )
}

fn is_block(name: &str) -> bool {
    holds_blocks(name)
        || is_line(name)
        || is_icadd(name)
        || matches!(name, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "dir" | "menu" | "li" | "dl" | "dt" | "dd" | "blockquote" | "address" | "hr" | "pre" | "table")
}

/// Whether the HTML holds an element for which `is` holds.
fn holds(html: &str, is: &dyn Fn(&str) -> bool) -> bool {
    let mut at = 0;
    while let Some(k) = html[at..].find('<').map(|k| at + k) {
        let end = tag_end(html, k);
        if !html[k..].starts_with("</") && is(&tag_name(&html[k..end])) {
            return true;
        }
        at = end;
    }
    false
}

/// A code as the element the tag scanner turns into it: unlike a style's own tag it leaves the spaces beside it.
fn code(name: &str) -> String {
    format!("<bc:code name=\"{name}\" />")
}

/// Text whose line ends count (a pre element's inside), each line on a line of its own with its indent; with
/// `computer`, as computer braille.
pub(crate) fn kept_lines(text: &str, computer: bool) -> String {
    let text = text.trim_end();
    let text = text.strip_prefix('\r').unwrap_or(text);
    let text = text.strip_prefix('\n').unwrap_or(text);
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let words = line.trim_start();
            let indent: usize = line[..line.len() - words.len()].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
            let line = "&#160;".repeat(if words.is_empty() { 0 } else { indent }) + words;
            if computer && !words.is_empty() { format!("<code>{line}</code>") } else { line }
        })
        .collect();
    if text.is_empty() { String::new() } else { format!("<p>{}</p>\n", lines.join("<br/>")) }
}

/// A table's cell: its HTML, and how many columns and rows it takes.
struct Cell<'a> {
    html: &'a str,
    columns: usize,
    rows: usize,
    head: bool,
}

struct Page<'a> {
    text: &'a mut Text,
    styles: &'a [String],
    out: String,
    depth: usize,
    lists: Vec<List>,
    /// Whether each link open is written.
    links: Vec<bool>,
    /// The number of the item just begun, until its first text.
    number: Option<String>,
    /// Inside a cell of an outline: no blocks.
    cell: bool,
    /// A list in an item has just ended: what comes in the item next begins a line at the item's level.
    after_list: bool,
    /// Inside a paragraph.
    paragraph: bool,
    /// A page of an EPUB that BrailleCraft wrote: the class of a div is its style.
    own: bool,
    /// The end tag of each div open there.
    named: Vec<String>,
    /// The style of the list open there, when it is another than a list's.
    levels: Option<String>,
}

impl Page<'_> {
    /// The template's style for the element, as the template writes it; with no template known, the element's name.
    fn style<'s>(&'s self, name: &'s str) -> Option<&'s str> {
        let plain = |s: &'s str| s.strip_suffix('.').unwrap_or(s);
        if self.styles.is_empty() { Some(name) } else { self.styles.iter().map(String::as_str).find(|s| plain(s).eq_ignore_ascii_case(plain(name))) }
    }

    fn has_style(&self, name: &str) -> bool {
        self.style(name).is_some()
    }

    /// The item's number, before what the item holds.
    fn begin(&mut self) {
        if std::mem::take(&mut self.after_list) {
            self.out.push_str(&code(&format!("hl{}", self.lists.len())));
        }
        if let Some(n) = self.number.take() {
            self.out.push_str(&n);
            self.out.push(' ');
        }
    }

    fn words(&mut self, text: &str) {
        if self.number.is_none() && !self.after_list {
            self.out.push_str(text);
        } else if let Some(at) = text.find(|c: char| !c.is_whitespace()) {
            self.begin();
            self.out.push_str(&text[at..]);
        }
    }

    /// Between two blocks that have no codes of their own.
    fn apart(&mut self) {
        self.out.push_str(APART);
    }

    /// A formula of the page, given by its LaTeX source.
    fn formula(&mut self, latex: &str, display: bool) {
        let place = self.text.put(latex, display);
        self.begin();
        self.out.push_str(&place);
    }

    /// A math element.
    fn math(&mut self, html: &str, name: &str) {
        let tag = &html[..tag_end(html, 0)];
        let display = tag_attr(tag, "display").is_some_and(|d| d.eq_ignore_ascii_case("block")) || tag_attr(tag, "mode").is_some_and(|m| m == "display");
        let closed = if html.ends_with("/>") || find_ci(html, "</", 0).is_some() { Cow::Borrowed(html) } else { Cow::Owned(format!("{html}</{name}>")) };
        let read = crate::docx::read_xml(&crate::mathml::named_characters(&closed)).and_then(|e| crate::mathml::latex(&e));
        match read {
            Ok(latex) if !latex.trim().is_empty() => self.formula(&latex, display),
            _ => {
                // Its LaTeX source, when the page gives one, else its text.
                let source = find_ci(html, "<annotation", 0)
                    .filter(|&k| tag_attr(&html[k..tag_end(html, k)], "encoding").is_some_and(|e| e.contains("tex")))
                    .map(|k| strip_tags(&html[k..element_end(html, k, &html[k..tag_end(html, k)], "annotation")]))
                    .or_else(|| tag_attr(tag, "alttext"));
                match source.map(|s| crate::docx::decode_entities(&s)).filter(|s| !s.trim().is_empty()) {
                    Some(latex) => self.formula(&latex, display),
                    None => {
                        self.begin();
                        let text = html.replace('<', " <");
                        self.out.push_str(strip_tags(&text).split_whitespace().collect::<Vec<_>>().join(" ").as_str());
                    }
                }
            }
        }
    }

    /// The page's HTML, or a part of it.
    fn content(&mut self, html: &str) {
        let mut at = 0;
        while let Some(k) = html[at..].find('<').map(|k| at + k) {
            self.words(&html[at..k]);
            let rest = &html[k..];
            if rest.starts_with("<!--") {
                at = rest.find("-->").map_or(html.len(), |e| k + e + 3);
                continue;
            }
            if rest.starts_with("<?bc ") {
                if let Some(e) = rest.find("?>") {
                    self.out.push_str(&rest[..e + 2]);
                    at = k + e + 2;
                    continue;
                }
            }
            if rest.starts_with("<!") || rest.starts_with("<?") {
                let mut quoted = false;
                let e = rest.bytes().position(|b| {
                    quoted ^= b == b'"';
                    b == b'>' && !quoted
                });
                at = e.map_or(html.len(), |e| k + e + 1);
                self.out.push_str(&html[k..at]);
                continue;
            }
            if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') {
                // A sign in the text, not a tag.
                self.words("&lt;");
                at = k + 1;
                continue;
            }
            let end = tag_end(html, k);
            at = self.element(html, k, end);
        }
        self.words(&html[at..]);
    }

    /// The tag at `at` (`end` past it), with its whole element where that is taken whole; the place after it.
    fn element(&mut self, html: &str, at: usize, end: usize) -> usize {
        let tag = &html[at..end];
        let name = tag_name(tag);
        let name = name.as_str();
        let opens = !tag.starts_with("</");
        let empty = tag.ends_with("/>");
        let whole = || element_end(html, at, tag, name);
        if let Some((prefix, local)) = name.split_once(':') {
            match (prefix, local) {
                ("bc" | "bcml", _) => {
                    // A page's number is not the text of the item it stands in.
                    let to = if opens && local.starts_with("pagenum") { whole() } else { end };
                    self.out.push_str(&closed(&html[at..to]));
                    return to;
                }
                (_, "math") if opens => {
                    let to = whole();
                    self.math(&html[at..to], name);
                    return to;
                }
                // Another vocabulary's elements (Word's o:p): their text.
                _ => return end,
            }
        }
        match name {
            "math" if opens => {
                let to = whole();
                self.math(&html[at..to], name);
                return to;
            }
            "script" | "style" | "template" if opens => {
                // Their inside is no HTML: up to the end tag, whatever stands there.
                return if empty { end } else { find_ci(html, &format!("</{name}"), end).map_or(html.len(), |e| tag_end(html, e)) };
            }
            "svg" if opens => {
                let to = whole();
                let inside = &html[end.min(to)..to];
                let title = || {
                    let t = find_ci(inside, "<title", 0)?;
                    let from = tag_end(inside, t);
                    Some(strip_tags(&inside[from..find_ci(inside, "</title", from).unwrap_or(inside.len())]))
                };
                let said = tag_attr(tag, "aria-label").filter(|l| !l.trim().is_empty()).or_else(title).unwrap_or_else(|| strip_tags(&inside.replace('<', " <")));
                self.picture(&said, true);
                return to;
            }
            "img" | "image" => {
                // The picture shown where a browser cannot show the formula beside it.
                let double = tag_attr(tag, "class").is_some_and(|c| c.contains("mwe-math-fallback"));
                if let Some(alt) = tag_attr(tag, "alt").filter(|_| opens && !double) {
                    self.picture(&alt, self.cell);
                }
                return end;
            }
            "table" if opens && self.depth < DEPTH => {
                let to = if tag.ends_with("/>") { end } else { Some(whole()).filter(|&t| t > end).unwrap_or(html.len()) };
                self.depth += 1;
                self.table(tag, &html[end.min(to)..to]);
                self.depth -= 1;
                return to;
            }
            "table" => self.apart(),
            "pre" if opens => {
                let to = whole();
                let inside = &html[end.min(to)..to];
                let inside = &inside[..inside.rfind("</").unwrap_or(inside.len())];
                if to == end {
                    return end;
                }
                let computer = ["<code", "<kbd", "<samp"].iter().any(|t| find_ci(inside, t, 0).is_some());
                let breaks = inside.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n");
                self.content(&kept_lines(&strip_tags(&breaks), computer));
                return to;
            }
            "br" => {
                self.begin();
                self.out.push_str("<br />");
            }
            "input" if opens => match tag_attr(tag, "type").unwrap_or_default().to_ascii_lowercase().as_str() {
                "checkbox" | "radio" => {
                    self.begin();
                    // As the AsciiDoc import shows one.
                    if tag_attr(tag, "checked").is_some() || tag[1..].split(|c: char| c.is_whitespace() || c == '/' || c == '>').any(|w| w.eq_ignore_ascii_case("checked")) {
                        self.out.push_str("\u{2713} ");
                    }
                }
                _ => {}
            },
            "ol" | "ul" | "dir" | "menu" => {
                // A list in another's item is a level of it.
                let inner = !self.cell && self.lists.len() > usize::from(!opens);
                if opens && !empty {
                    self.begin();
                    self.end_paragraph();
                    self.list(html, at, end, name);
                    if inner {
                        return end;
                    }
                    // A list, an outline or another style of levels, in a page of BrailleCraft's own.
                    let class = tag_attr(tag, "class").filter(|c| self.own && c != "list").unwrap_or_default();
                    self.levels = if class == "outline" { Some("outline.") } else { self.style(&class).filter(|s| s.ends_with('.')) }.map(str::to_string);
                    if let Some(style) = &self.levels {
                        self.out.push_str(&code(&format!("es~{style}")));
                        return end;
                    }
                    let shown = if name == "ol" && !self.styles.iter().any(|s| s == "ol") { "ul" } else { name };
                    self.block(if matches!(shown, "dir" | "menu") { "ul" } else { shown }, true);
                } else if !opens && self.lists.pop().is_some() {
                    self.end_paragraph();
                    if inner {
                        self.number = None;
                        self.after_list = true;
                        return end;
                    }
                    self.after_list = false;
                    if self.number.is_some() {
                        self.begin();
                    }
                    if let Some(style) = self.levels.take() {
                        self.out.push_str(&code(&format!("ee~{style}")));
                        return end;
                    }
                    self.block(if name == "ol" && self.styles.iter().any(|s| s == "ol") { "ol" } else { "ul" }, false);
                }
            }
            // The item round a deeper level, in a page of BrailleCraft's own.
            "li" if self.own && opens && html[end..].starts_with("<ol") => {}
            "li" => {
                self.end_paragraph();
                // An item before it that held nothing.
                if self.number.is_some() {
                    self.begin();
                }
                let level = self.lists.len();
                if self.levels.is_some() {
                    if opens {
                        self.out.push_str(&code(&format!("hl{level}")));
                    }
                } else if self.cell || !opens && !self.after_list || level < 2 && opens {
                    self.block("li", opens);
                } else if opens {
                    self.out.push_str(&code(&format!("hl{level}")));
                }
                self.after_list = false;
                if opens {
                    self.item(tag);
                }
                if empty {
                    self.begin();
                    self.block("li", false);
                }
            }
            "a" => self.link(html, tag, end, opens),
            "ruby" if opens && !empty => {
                let to = whole();
                self.begin();
                self.out.push_str(&annotated(&html[end..to]));
                return to;
            }
            // Nothing a reader is shown.
            "link" | "meta" | "base" | "param" | "source" | "track" | "col" | "colgroup" | "area" | "embed" | "keygen" | "bgsound" | "frame" | "input" => {}
            "span" | "div" if opens && tag_attr(tag, "class").is_some_and(|c| c.split_whitespace().any(|c| matches!(c, "katex" | "MathJax" | "mwe-math-element"))) => {
                // A formula drawn for the eye, with its MathML beside it: the MathML alone.
                let to = whole();
                let inside = &html[end.min(to)..to];
                if let Some(m) = find_ci(inside, "<math", 0) {
                    let from = tag_end(inside, m);
                    let until = element_end(inside, m, &inside[m..from], "math");
                    self.math(&inside[m..until], "math");
                    return to;
                }
                if name == "div" {
                    self.apart();
                }
            }
            "div" if self.own && !self.cell && !empty => {
                if !opens {
                    let end_tag = self.named.pop().unwrap_or_else(|| APART.into());
                    self.out.push_str(&end_tag);
                    return end;
                }
                let class = tag_attr(tag, "class").unwrap_or_default();
                let (start, stop) = match class.as_str() {
                    "para" => ("<p>".to_string(), "</p>".to_string()),
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => (format!("<{class}>"), format!("</{class}>")),
                    class => match self.style(class).filter(|s| s.ends_with('.')) {
                        Some(style) => (code(&format!("es~{style}")), code(&format!("ee~{style}"))),
                        None => (APART.to_string(), APART.to_string()),
                    },
                };
                self.begin();
                self.out.push_str(&start);
                self.named.push(stop);
            }
            "mjx-container" if opens => {
                let to = whole();
                if let Some(m) = find_ci(&html[at..to], "<math", 0).map(|m| at + m) {
                    let from = tag_end(html, m);
                    self.math(&html[m..element_end(html, m, &html[m..from], "math")], "math");
                    return to;
                }
            }
            // The end of a paragraph that has none.
            "p" if !opens && !self.paragraph => {}
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if name == "p" {
                    self.paragraph = opens && !empty;
                    // One that holds nothing, before an item or the end of a list.
                    if opens && !self.lists.is_empty() {
                        let next = html[end..].trim_start();
                        if ["<li", "</ul", "</ol", "<ul", "<ol"].iter().any(|t| next.get(..t.len()).is_some_and(|n| n.eq_ignore_ascii_case(t))) {
                            self.paragraph = false;
                            return end;
                        }
                    }
                }
                self.block(name, opens);
                if empty {
                    self.block(name, false);
                }
            }
            "hr" if self.has_style("hr") => self.block("hr", true),
            "blockquote" | "address" | "dl" | "dt" | "dd" if self.has_style(name) => {
                self.block(name, opens);
                if empty {
                    self.block(name, false);
                }
            }
            "dt" | "dd" => {
                self.block("p", opens);
            }
            "hr" | "blockquote" | "address" | "dl" => self.apart(),
            "title" | "html" | "head" | "body" => self.out.push_str(&closed(tag)),
            _ if known_inline(name) => {
                if opens && !empty {
                    self.begin();
                    self.out.push_str(&format!("<{name}>"));
                } else if !opens {
                    self.out.push_str(&format!("</{name}>"));
                }
            }
            _ if is_line(name) => {
                let blocks = opens && holds(&html[end..whole().max(end)], &is_block);
                if blocks || self.cell {
                    self.apart();
                } else {
                    self.block("p", opens);
                }
            }
            _ if holds_blocks(name) => {
                if opens {
                    self.end_paragraph();
                }
                self.apart();
            }
            _ if is_icadd(name) => {
                if self.cell {
                    self.apart();
                } else {
                    self.begin();
                    self.out.push_str(tag);
                }
            }
            _ => match plain_inline(name) {
                Some((start, stop)) => {
                    let shown = if opens { start } else { stop };
                    if !shown.is_empty() && opens {
                        self.begin();
                    }
                    self.out.push_str(shown);
                }
                // A style of the template named as an element.
                None => {
                    if let Some(style) = self.style(name).filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))).map(str::to_string) {
                        if opens {
                            self.begin();
                            self.out.push_str(&code(&format!("es~{style}")));
                        }
                        if !opens || empty {
                            self.out.push_str(&code(&format!("ee~{style}")));
                        }
                    }
                }
            },
        }
        end
    }

    /// A paragraph left open ends where a list or an item begins or ends.
    fn end_paragraph(&mut self) {
        if std::mem::take(&mut self.paragraph) {
            self.block("p", false);
        }
    }

    /// A block's tag; in a cell, only where a line ends.
    fn block(&mut self, name: &str, opens: bool) {
        if self.cell {
            self.apart();
        } else {
            self.out.push_str(&format!("<{}{name}>", if opens { "" } else { "/" }));
        }
    }

    /// What a picture says: in the line, or as the note the chain makes of it.
    fn picture(&mut self, said: &str, in_line: bool) {
        let said = said.trim();
        if said.is_empty() {
            return;
        }
        self.begin();
        if in_line {
            self.out.push_str(&format!(" {said} "));
        } else {
            self.out.push_str(&format!("<img alt=\"{}\" />", said.replace('"', "&quot;")));
        }
    }

    /// A link's tag: written where it leads out of the page and holds no blocks, which would lose their styles in it.
    fn link(&mut self, html: &str, tag: &str, end: usize, opens: bool) {
        if !opens {
            if self.links.pop() == Some(true) {
                self.out.push_str("</a>");
            }
            return;
        }
        if tag.ends_with("/>") {
            return;
        }
        let address = tag_attr(tag, "href").map(|h| h.trim().to_string()).filter(|h| !h.is_empty() && !h.starts_with('#') && !h.to_ascii_lowercase().starts_with("javascript:"));
        let shown = address.filter(|_| {
            // Links do not lie in each other, and one that is not closed is none.
            !self.links.contains(&true) && find_ci(html, "</a", end).is_some_and(|close| !holds(&html[end..close], &|n| is_block(n) || n == "a"))
        });
        self.links.push(shown.is_some());
        if let Some(address) = shown {
            self.begin();
            self.out.push_str(&format!("<a href=\"{}\">", address.replace('"', "&quot;")));
        }
    }

    /// A list begins: the number of its first item and how it counts.
    fn list(&mut self, html: &str, at: usize, end: usize, name: &str) {
        let tag = &html[at..end];
        let kind = tag_attr(tag, "style").and_then(|s| Kind::of_style(&s)).or_else(|| tag_attr(tag, "type").and_then(|t| Kind::of_type(&t))).unwrap_or(Kind::Decimal);
        let start = tag_attr(tag, "start").and_then(|s| s.trim().parse().ok());
        let backwards = tag_attr(tag, "reversed").is_some() || tag.split(|c: char| c.is_whitespace() || c == '>' || c == '/').any(|w| w.eq_ignore_ascii_case("reversed"));
        // A list of bullets that a style sheet numbers.
        let counts = name == "ol" && !self.own || tag_attr(tag, "style").and_then(|s| Kind::of_style(&s)).is_some_and(|k| k != Kind::None);
        let next = start.unwrap_or_else(|| if backwards && counts { own_items(&html[end..element_end(html, at, tag, name).max(end)]) } else { 1 });
        let form = tag_attr(tag, "form").filter(|f| f.contains('%')).unwrap_or_else(|| "%.".into());
        self.lists.push(List { counts, next, step: if backwards { -1 } else { 1 }, kind, form });
    }

    /// An item begins: its number waits for its text.
    fn item(&mut self, tag: &str) {
        let Some(list) = self.lists.last_mut().filter(|l| l.counts) else { return };
        if let Some(v) = tag_attr(tag, "value").and_then(|v| v.trim().parse().ok()) {
            list.next = v;
        }
        let kind = tag_attr(tag, "style").and_then(|s| Kind::of_style(&s)).or_else(|| tag_attr(tag, "type").and_then(|t| Kind::of_type(&t))).unwrap_or(list.kind);
        let number = list.form.replace('%', &kind.number(list.next));
        list.next = list.next.saturating_add(list.step);
        // A reader of BrailleCraft's own gives a number its file has as it is.
        self.number = tag_attr(tag, "number").or((kind != Kind::None).then_some(number)).filter(|n| !n.is_empty());
    }

    /// A table: an outline, or its cells where it only lays the page out.
    fn table(&mut self, tag: &str, inside: &str) {
        let (caption, rows, stray) = rows(inside);
        let cells = || rows.iter().flatten();
        let only_layout = tag_attr(tag, "role").is_some_and(|r| matches!(r.trim(), "presentation" | "none"))
            || cells().count() == 1
            || cells().any(|c| holds(c.html, &|n| matches!(n, "table" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")));
        self.begin();
        let lists = std::mem::take(&mut self.lists);
        for text in caption.iter().chain(&stray) {
            self.lone(text);
        }
        if only_layout {
            cells().for_each(|c| self.lone(c.html));
        } else if rows.iter().any(|r| !r.is_empty()) {
            let mut lines = String::new();
            // How many rows more each column is taken by a cell above.
            let mut taken: Vec<usize> = Vec::new();
            for (k, row) in rows.iter().filter(|r| !r.is_empty()).enumerate() {
                let head = k == 0 && row.iter().all(|c| c.head);
                if head {
                    lines.push_str(&code("es~thead"));
                }
                let mut column = 0;
                let mut below: Vec<(usize, usize)> = Vec::new();
                for cell in row {
                    while taken.get(column).is_some_and(|&n| n > 0) {
                        column += 1;
                    }
                    lines.push_str(&code(&format!("hl{}", column + 1)));
                    lines.push_str(&self.flat(cell.html));
                    below.extend((column..column + cell.columns).map(|c| (c, cell.rows - 1)));
                    column += cell.columns;
                }
                if head {
                    lines.push_str(&code("ee~thead"));
                }
                taken.iter_mut().for_each(|n| *n = n.saturating_sub(1));
                for (c, n) in below {
                    if taken.len() <= c {
                        taken.resize(c + 1, 0);
                    }
                    taken[c] = n;
                }
            }
            let length = self.out.trim_end().len();
            self.out.truncate(length);
            if self.cell {
                self.out.push_str(&lines);
            } else {
                // The table round it has no form of its own: it tells the exports that the outline is one.
                self.out.push_str(&(code("es~table") + &code("es~outline.")));
                self.out.push_str(&lines);
                self.out.push_str(&(code("ee~outline.") + &code("ee~table")));
            }
        }
        self.lists = lists;
    }

    /// A part of a table outside its grid: a paragraph, or its own blocks.
    fn lone(&mut self, html: &str) {
        let blocks = holds(html, &is_block);
        let from = self.out.len();
        self.content(html);
        self.begin();
        if self.out[from..].trim().is_empty() {
            self.out.truncate(from);
        } else if blocks {
            self.apart();
        } else {
            let inside = self.out[from..].trim().to_string();
            self.out.truncate(from);
            self.block("p", true);
            self.out.push_str(&inside);
            self.block("p", false);
        }
    }

    /// A cell's text without its blocks, each of which begins a line.
    fn flat(&mut self, html: &str) -> String {
        let outside = (std::mem::take(&mut self.out), std::mem::replace(&mut self.cell, true));
        self.content(html);
        self.begin();
        let inside = std::mem::replace(&mut self.out, outside.0);
        self.cell = outside.1;
        inside.split(APART).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(&code("l"))
    }
}

/// What stands between two blocks that have no codes of their own.
const APART: &str = "<div></div>";

/// Puts the start of each link right before its first word and its end right after the last, where the chain looks for
/// them: it wrote the address before the text of a link that begins with a space or another element. A link that says
/// nothing (one round a picture) gives way to what it holds.
fn whole_links(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    while let Some(k) = html[at..].find("<a href=").map(|k| at + k) {
        let inside = tag_end(html, k);
        let Some(close) = html[inside..].find("</a>").map(|c| inside + c) else { break };
        out.push_str(&html[at..k]);
        // The first character that is neither a space nor in a tag, and the end of the last.
        let (mut first, mut last, mut p) = (None, inside, inside);
        while p < close {
            if html[p..].starts_with('<') {
                p = tag_end(html, p).min(close);
                continue;
            }
            let c = html[p..].chars().next().unwrap_or(' ');
            p += c.len_utf8();
            if !c.is_whitespace() {
                first.get_or_insert(p - c.len_utf8());
                last = p;
            }
        }
        match first {
            Some(first) => {
                out.push_str(&html[inside..first]);
                out.push_str(&html[k..inside]);
                out.push_str(&html[first..last]);
                out.push_str("</a>");
                out.push_str(&html[last..close]);
            }
            None => out.push_str(&html[inside..close]),
        }
        at = close + "</a>".len();
    }
    out.push_str(&html[at..]);
    out
}

/// Makes the text of a block that has no style a paragraph, as a browser gives it a line of its own; within an item or
/// another block it begins a line.
fn own_lines(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 16);
    // The blocks open; the text since the last one began or ended, whether a block without a style began or ended it,
    // and whether it says anything.
    let (mut open, mut from, mut bounded, mut said) = (Vec::<String>::new(), 0, false, false);
    // In a block: whether it has text already, and whether a line ends before what comes.
    let (mut before, mut breaks) = (false, false);
    let mut at = 0;
    let flush = |out: &mut String, text: &str, line: bool| {
        if !line {
            out.push_str(text);
            return;
        }
        let words = text.trim();
        let start = text.len() - text.trim_start().len();
        out.push_str(&text[..start]);
        out.push_str(&format!("<p>{words}</p>"));
        out.push_str(&text[start + words.len()..]);
    };
    let says = |text: &str| !text.replace("&nbsp;", " ").replace("&#160;", " ").trim().is_empty();
    while let Some(k) = html[at..].find('<').map(|k| at + k) {
        let mut end = tag_end(html, k);
        let words = says(&html[at..k]);
        if open.is_empty() {
            said |= words;
        } else if words {
            if std::mem::take(&mut breaks) && before {
                out.push_str(&html[from..at]);
                out.push_str("<br />");
                from = at;
            }
            before = true;
        }
        let tag = &html[k..end];
        if html[k..].starts_with(APART) {
            end = k + APART.len();
            if open.is_empty() {
                flush(&mut out, &html[from..k], said);
                (bounded, said) = (true, false);
            } else {
                out.push_str(&html[from..k]);
                breaks = true;
            }
            from = end;
            at = end;
            continue;
        }
        let name = tag_name(tag);
        let opens = !tag.starts_with("</");
        if opens && name.starts_with("bc:pagenum") {
            end = element_end(html, k, tag, &name).max(end);
        }
        // The block that begins or ends here, by its name.
        let block = if name == "bc:code" {
            let code = tag_attr(tag, "name").unwrap_or_default();
            if code.starts_with("hl") {
                (before, breaks) = (false, false);
            }
            let style = code.split_once('~').filter(|(what, s)| matches!(*what, "es" | "ee") && (s.ends_with('.') || *s == "table"));
            style.map(|(what, s)| (what == "es", s.to_string()))
        } else {
            Some((opens, name.clone())).filter(|_| (is_block(&name) || name == "title") && !matches!(name.as_str(), "div" | "hr"))
        };
        if block.is_some() || matches!(name.as_str(), "hr" | "img" | "html" | "head" | "body") {
            if open.is_empty() {
                flush(&mut out, &html[from..k], said && bounded);
                from = k;
            }
            (bounded, said, before, breaks) = (false, false, false, false);
            match block {
                Some((true, name)) => {
                    // A paragraph or an item left open ends where the next begins.
                    if matches!(name.as_str(), "p" | "li") && open.last().is_some_and(|o| *o == name) {
                        open.pop();
                    }
                    open.push(name);
                }
                Some((false, name)) => {
                    if let Some(k) = open.iter().rposition(|o| *o == name) {
                        open.truncate(k);
                    }
                }
                None => {}
            }
            // What follows the last block to end begins a new part.
            if open.is_empty() {
                out.push_str(&html[from..end]);
                from = end;
            }
        }
        at = end;
    }
    said |= says(&html[at..]);
    flush(&mut out, &html[from..], open.is_empty() && said && bounded);
    out
}

/// An element that closes itself, written with a space before its slash: the element rules read a name up to a space, so
/// that "<br/>" would give a style named "br/".
fn closed(tag: &str) -> Cow<'_, str> {
    match tag.strip_suffix("/>") {
        Some(t) if !t.ends_with(' ') => Cow::Owned(format!("{t} />")),
        _ => Cow::Borrowed(tag),
    }
}

/// How many items a list has of its own.
fn own_items(inside: &str) -> i64 {
    let (mut depth, mut items, mut at) = (0, 0, 0);
    while let Some(k) = inside[at..].find('<').map(|k| at + k) {
        let end = tag_end(inside, k);
        let opens = !inside[k..].starts_with("</");
        match tag_name(&inside[k..end]).as_str() {
            "ol" | "ul" | "menu" | "dir" => depth += if opens { 1 } else { -1 },
            "li" if opens && depth == 0 => items += 1,
            _ => {}
        }
        at = end;
    }
    items
}

/// A table's caption, its rows of cells, and what stands in it but in no cell. Cells and rows left open end where the
/// next begins.
fn rows(inside: &str) -> (Option<&str>, Vec<Vec<Cell<'_>>>, Vec<&str>) {
    let mut caption = None;
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut stray = Vec::new();
    let mut open: Option<(usize, usize, usize, bool)> = None;
    let mut loose = 0;
    let mut at = 0;
    let span = |tag: &str, name: &str| tag_attr(tag, name).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
    while let Some(k) = inside[at..].find('<').map(|k| at + k) {
        if inside[k..].starts_with("<!--") {
            at = inside[k..].find("-->").map_or(inside.len(), |e| k + e + 3);
            continue;
        }
        let end = tag_end(inside, k);
        let tag = &inside[k..end];
        let name = tag_name(tag);
        at = end;
        let opens = !tag.starts_with("</");
        match name.as_str() {
            // One in it is part of its cell.
            "table" if opens => {
                at = element_end(inside, k, tag, "table");
                continue;
            }
            "script" | "style" if opens => {
                at = element_end(inside, k, tag, &name);
                continue;
            }
            "tr" | "td" | "th" | "tbody" | "thead" | "tfoot" | "table" | "caption" | "colgroup" | "col" => {}
            _ => continue,
        }
        match open.take() {
            Some((from, columns, high, head)) => {
                if rows.is_empty() {
                    rows.push(Vec::new());
                }
                if let Some(row) = rows.last_mut() {
                    row.push(Cell { html: &inside[from..k], columns, rows: high, head });
                }
            }
            None => stray.extend(Some(&inside[loose.min(k)..k]).filter(|t| !strip_tags(t).trim().is_empty())),
        }
        loose = end;
        match name.as_str() {
            "tr" if opens => rows.push(Vec::new()),
            "td" | "th" if opens => open = Some((end, span(tag, "colspan"), span(tag, "rowspan"), name == "th")),
            "caption" if opens => {
                let to = find_ci(inside, "</caption", end).unwrap_or(end);
                caption = Some(&inside[end..to]);
                at = to;
                loose = to;
            }
            _ => {}
        }
    }
    let rest = &inside[loose.min(inside.len())..];
    match open {
        Some((from, columns, high, head)) => match rows.last_mut() {
            Some(row) => row.push(Cell { html: &inside[from..], columns, rows: high, head }),
            None => rows.push(vec![Cell { html: &inside[from..], columns, rows: high, head }]),
        },
        None => stray.extend(Some(rest).filter(|t| !strip_tags(t).trim().is_empty())),
    }
    (caption, rows, stray)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page made ready, a formula as its LaTeX source in brackets.
    fn ready(html: &str) -> String {
        with_styles(html, &[])
    }

    fn with_styles(html: &str, styles: &[&str]) -> String {
        let styles: Vec<String> = styles.iter().map(|s| s.to_string()).collect();
        let (text, whole) = read(html.as_bytes(), &styles);
        assert!(whole);
        let shown = text.formulas.iter().enumerate().fold(text.html.clone(), |h, (n, f)| h.replace(&text.placeholder(n), &format!("[{}]", f.rows.join("|"))));
        let mut parts = shown.split("<bc:code name=\"");
        let first = parts.next().unwrap_or("").to_string();
        parts.fold(first, |out, p| out + "{" + &p.replacen("\" />", "}", 1)).replace("<div></div>", "/")
    }

    #[test]
    fn words_beside_elements_within_a_line_stay_apart() {
        assert_eq!(
            ready("<p>A <span class=\"x\">b</span> c <small>d</small> <cite>e</cite> f <q>g</q> h<wbr/>i <abbr title='x'>j</abbr> k</p>"),
            "<p>A b c d <em>e</em> f &#8220;g&#8221; hi j k</p>"
        );
        assert_eq!(ready("<P CLASS=x>One <B>two</B> <o:p></o:p>three</P>"), "<p>One <b>two</b> three</p>");
        // A style of the template keeps its spaces; a name it does not have gives way to its text.
        assert_eq!(with_styles("a <Poem-line>b</Poem-line> c <x-y>d</x-y> e", &["poem-line"]), "a {es~poem-line}b{ee~poem-line} c d e");
        assert_eq!(ready("a < b<!-- > no --> c"), "a &lt; b c");
        assert_eq!(ready("<section>One</section><section>Two</section>"), "<p>One</p><p>Two</p>");
        assert_eq!(ready("<style>a>b{}</style><script>if (a<b) '</p>'</script>x"), "x");
        assert_eq!(ready("<figure><img src='a' alt='A cat'><figcaption>Our cat</figcaption></figure>"), "<img alt=\"A cat\" /><p>Our cat</p>");
    }

    #[test]
    fn blocks_without_a_style_have_lines_of_their_own() {
        assert_eq!(ready("<div>One <b>two</b><div>three</div> four</div><p>x</p>five<div>six</div>"), "<p>One <b>two</b></p><p>three</p> <p>four</p><p>x</p><p>five</p><p>six</p>");
        // Nothing to say, a paragraph left open, items left open before it.
        assert_eq!(ready("<div> &nbsp;</div><p>a<div>b</div></p><ul><li>c<li>d</ul><div>e</div>"), " &nbsp;<p>a</p><p>b</p><ul><li>c<li>d</ul><p>e</p>");
        // In an item each begins a line.
        assert_eq!(ready("<ul><li><div>a</div><div>b</div></li><li>c</li></ul>"), "<ul><li>a<br />b</li><li>c</li></ul>");
        // A page BrailleCraft wrote says the style of each block.
        let own = |body: &str| with_styles(&format!("<html {OWN}><body>{body}</body></html>"), &["outline."]).split("<body>").nth(1).unwrap().replace("</body></html>", "");
        assert_eq!(own("<div class=\"h2\">A</div><div class=\"para\">b</div><div class=\"other\">c</div>"), "<h2>A</h2><p>b</p><p>c</p>");
        assert_eq!(own("<ol class=\"outline\"><li>a</li><li><ol><li>b</li></ol></li><li>c</li></ol>"), "{es~outline.}{hl1}a{hl2}b{hl1}c{ee~outline.}");
    }

    #[test]
    fn line_breaks_and_kept_lines() {
        assert_eq!(ready("a<br/>b<br />c<BR>d"), "a<br />b<br />c<br />d");
        assert_eq!(ready("<pre>one\n  <b>two</b>\nthree</pre>"), "<p>one<br />&#160;&#160;two<br />three</p>\n");
        assert_eq!(ready("<pre><code>a\nb</code></pre>"), "<p><code>a</code><br /><code>b</code></p>\n");
    }

    #[test]
    fn numbered_lists_have_their_numbers() {
        assert_eq!(ready("<ol><li>a</li><li><p>b</p></li></ol>"), "<ul><li>1. a</li><li><p>2. b</p></li></ul>");
        assert_eq!(with_styles("<ol><li>a</ol>", &["ol"]), "<ol><li>1. a</ol>");
        // Items left open, a start, a value, letters, roman numbers, backwards, and none.
        assert_eq!(ready("<ol start=4><li>a<li value=9>b<li>c</ol>"), "<ul><li>4. a<li>9. b<li>10. c</ul>");
        assert_eq!(ready("<ol type=a start=26><li>x<li>y</ol><ol type=I start=4><li>x</ol>"), "<ul><li>z. x<li>aa. y</ul><ul><li>IV. x</ul>");
        assert_eq!(ready("<ol reversed><li>x<ul><li>in</ul><li>y</ol>"), "<ul><li>2. x{hl2}in<li>1. y</ul>");
        assert_eq!(ready("<ol style='list-style-type: none'><li>x</ol><ol style='list-style: lower-roman inside'><li>x</ol>"), "<ul><li>x</ul><ul><li>i. x</ul>");
        // Lists in each other, an empty item, an item that begins with an element, another form of number.
        assert_eq!(ready("<ol><li><ol><li>a</ol><li></li><li><em>b</em></ol>"), "<ul><li>1. {hl2}1. a<li>2. </li><li>3. <em>b</em></ul>");
        assert_eq!(ready("<ol type=\"i\" bc:form=\"(%)\"><li>a</li><li bc:number=\"x)\">b</li></ol>"), "<ul><li>(i) a</li><li>x) b</li></ul>");
        // The number of a print page in an item is not its text.
        assert_eq!(ready("<ol><li><bc:pageNumStart>7</bc:pageNumStart>a</ol>"), "<ul><li><bc:pageNumStart>7</bc:pageNumStart>1. a</ul>");
    }

    #[test]
    fn a_table_is_an_outline() {
        assert_eq!(
            ready("<p>x</p>\n<table><caption>T</caption><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td><p>1</p></td><td>two <b>w</b></td></tr></tbody></table>y"),
            "<p>x</p>\n<p>T</p>{es~table}{es~outline.}{es~thead}{hl1}a{hl2}b{ee~thead}{hl1}1{hl2}two <b>w</b>{ee~outline.}{ee~table}y"
        );
        // Cells left open, one over two columns, one over two rows, and more than one paragraph or an item in a cell.
        assert_eq!(ready("<table><tr><td colspan=2>a<td>b<tr><td rowspan=2>c<td>d<td><tr><td>e</table>"), "{es~table}{es~outline.}{hl1}a{hl3}b{hl1}c{hl2}d{hl3}{hl2}e{ee~outline.}{ee~table}");
        assert_eq!(ready("<table><tr><td><p>a</p><p>b</p><td><ol><li>c<li>d</ol></table>"), "{es~table}{es~outline.}{hl1}a{l}b{hl2}1. c{l}2. d{ee~outline.}{ee~table}");
        // One that lays the page out.
        assert_eq!(ready("<table><tr><td><h1>A</h1><p>b</p><td>c</table>"), "<h1>A</h1><p>b</p><p>c</p>");
        assert_eq!(ready("<table><tr><td>a<td><table><tr><td>b<td>c</table></table>"), "<p>a</p>{es~table}{es~outline.}{hl1}b{hl2}c{ee~outline.}{ee~table}");
    }

    #[test]
    fn formulas_go_apart() {
        let half = "<math><mfrac><mn>3</mn><mn>4</mn></mfrac></math>";
        assert_eq!(ready(&format!("<p>Use {half} cup.</p>")), "<p>Use [\\(\\frac{3}{4}\\)] cup.</p>");
        assert_eq!(ready(&format!("<ol><li>{half} cup</ol>")), "<ul><li>1. [\\(\\frac{3}{4}\\)] cup</ul>");
        assert_eq!(ready(&format!("<table><tr><td>a<td>{half}</table>")), "{es~table}{es~outline.}{hl1}a{hl2}[\\(\\frac{3}{4}\\)]{ee~outline.}{ee~table}");
        // As KaTeX and Wikipedia write one: once, not twice.
        let katex = format!("a <span class=\"katex\"><span class=\"katex-mathml\">{half}</span><span class=\"katex-html\" aria-hidden=\"true\"><span>34</span></span></span> b");
        assert_eq!(ready(&katex), "a [\\(\\frac{3}{4}\\)] b");
        // One that is not well formed keeps its parts apart.
        assert_eq!(ready("<math><mfrac><mn>3<mn>4</mfrac></math> x"), "3 4 x");
    }

    #[test]
    fn links_keep_their_address() {
        assert_eq!(ready("<a href='x.htm'>a</a> <a name=b></a><a href=\"#c\">d</a>"), "<a href=\"x.htm\">a</a> d");
        assert_eq!(ready("<a href=x><h2>a</h2></a>"), "<h2>a</h2>");
        assert_eq!(ready("a <a href=x>\n <b>one</b> two </a>b"), "a \n <b><a href=\"x\">one</b> two</a> b");
        assert_eq!(ready("<a href=x><img alt=y></a> <a href=x> </a>z"), "<img alt=\"y\" />  z");
    }

    #[test]
    fn a_page_that_is_not_utf_8_goes_back_byte_by_byte() {
        let (text, whole) = read(b"<p>caf\xe9 <q>x</q></p>", &[]);
        assert!(!whole);
        assert_eq!(bytes(&text.html, whole), b"<p>caf\xe9 &#8220;x&#8221;</p>");
    }

    /// Pages cut short at every place, and tables in each other without end.
    #[test]
    fn damaged_pages() {
        let page = "<ol reversed><li><a href='x'>b</a><table><caption>c<tr><td rowspan=2>d<td><math><mi>x</mi></math><pre>e\nf</pre></table><svg><title>g</title></svg><q>é</q></ol>";
        for (k, _) in page.char_indices() {
            ready(&page[..k]);
        }
        ready(&"<table><tr><td>".repeat(3000));
        ready(&"<a href=x>".repeat(3000));
    }
}
