//! FictionBook 2 (plan line D21, BrailleCraft's own addition): a .fb2 file, or one in a zip (.fbz, .fb2.zip), written
//! as the HTML page the EPUB import makes (`epub::Book`), which goes through the HTML import chain (`Recipe::Fb2`).
//!
//! The titles of the book and its sections are headings by their depth; epigraphs, citations, annotations and poems
//! are block quotes, a stanza a paragraph with a line for each verse; an empty line is kept; a picture is its alt text.
//! Each section of the first level starts a new braille page. The bodies after the first (the notes) follow the
//! book, each starting with its mark, and the marks that point to them stay in the text.

use crate::docx::{Element, Node};
use crate::ebraille::Metadata;
use crate::epub::{self, Book};

const NOT_A_BOOK: &str = crate::mark!("This file is not a FictionBook file that can be read");

/// An element or attribute name without its namespace prefix.
fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

fn children<'a>(e: &'a Element, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
    e.element_children().filter(move |c| local(&c.name) == name)
}

/// The text at a path of child names, its spaces made single.
fn text_at(e: &Element, path: &[&str]) -> String {
    let found = path.iter().try_fold(e, |e, name| children(e, name).next());
    found.map(|e| words(&e.text())).unwrap_or_default()
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The .fb2 file of a zip package.
fn zipped(bytes: &[u8]) -> Option<Vec<u8>> {
    crate::docx::parts(bytes).ok()?.into_iter().find(|p| p.name.to_ascii_lowercase().ends_with(".fb2")).map(|p| p.bytes)
}

/// Whether the bytes are a FictionBook, or a zip file holding one.
pub fn is_fb2(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"PK\x03\x04") {
        return bytes.windows(4).any(|w| w.eq_ignore_ascii_case(b".fb2")) && zipped(bytes).is_some();
    }
    crate::mathml::first_element(bytes).as_deref() == Some("FictionBook")
}

/// The file's text: UTF-16 by its byte order mark, UTF-8, the encoding its XML declaration names, or Windows Western.
pub(crate) fn decoded(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) || std::str::from_utf8(bytes).is_ok() {
        return epub::text_of(bytes);
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).into_owned();
    let name = head.split("?>").next().and_then(|d| d.split_once("encoding")).and_then(|(_, r)| r.split(['"', '\'']).nth(1)).unwrap_or("");
    let encoding = encoding_rs::Encoding::for_label(name.as_bytes()).unwrap_or(encoding_rs::WINDOWS_1252);
    encoding.decode(bytes).0.into_owned()
}

/// Reads the book: its bodies in order as one HTML page, and its metadata.
pub fn read(bytes: &[u8]) -> Result<Book, String> {
    let unpacked = if bytes.starts_with(b"PK\x03\x04") { Some(zipped(bytes).ok_or_else(|| format!("{NOT_A_BOOK}."))?) } else { None };
    let source = crate::mathml::named_characters(&decoded(unpacked.as_deref().unwrap_or(bytes)));
    let root = crate::docx::read_xml(&source).map_err(|e| format!("{NOT_A_BOOK}: {e}."))?;
    if local(&root.name) != "FictionBook" {
        return Err(format!("{NOT_A_BOOK}."));
    }
    let mut pages = Vec::new();
    for (k, body) in children(&root, "body").enumerate() {
        let mut page = String::new();
        for e in body.element_children() {
            if local(&e.name) != "section" {
                block(e, 1, &mut page);
            } else if k > 0 {
                note(e, &mut page);
            } else {
                pages.push(std::mem::take(&mut page));
                section(e, 2, &mut page);
            }
        }
        pages.push(page);
    }
    Ok(Book { html: epub::paged(pages.into_iter()), metadata: metadata(&root) })
}

fn metadata(root: &Element) -> Metadata {
    let mut m = Metadata::default();
    let Some(description) = children(root, "description").next() else { return m };
    if let Some(info) = children(description, "title-info").next() {
        let some = |t: String| Some(t).filter(|t| !t.is_empty());
        m.titles.extend(some(text_at(info, &["book-title"])));
        m.languages.extend(some(text_at(info, &["lang"])));
        m.description = text_at(info, &["annotation"]);
        m.subjects = children(info, "genre").filter_map(|g| some(words(&g.text()))).collect();
        for author in children(info, "author") {
            let name = ["first-name", "middle-name", "last-name"].map(|n| text_at(author, &[n])).join(" ");
            m.creators.extend(some(words(&name)).or_else(|| some(text_at(author, &["nickname"]))));
        }
    }
    m.publishers.extend(Some(text_at(description, &["publish-info", "publisher"])).filter(|p| !p.is_empty()));
    m.source = text_at(description, &["publish-info", "isbn"]);
    m
}

/// A note: its title, the mark in the text, starts its first paragraph.
fn note(e: &Element, out: &mut String) {
    let mut inside = String::new();
    e.element_children().filter(|c| local(&c.name) != "title").for_each(|c| if local(&c.name) == "section" { note(c, &mut inside) } else { block(c, 2, &mut inside) });
    let mark = children(e, "title").next().map(lines).unwrap_or_default();
    match inside.strip_prefix("<p>") {
        Some(rest) if !mark.is_empty() => out.push_str(&format!("<p>{mark} {rest}")),
        _ => {
            element("p", &mark, out);
            out.push_str(&inside);
        }
    }
}

fn section(e: &Element, level: usize, out: &mut String) {
    for c in e.element_children() {
        if local(&c.name) == "section" {
            section(c, level + 1, out);
        } else {
            block(c, level, out);
        }
    }
}

/// An element that stands on its own, its title a heading of `level`.
fn block(e: &Element, level: usize, out: &mut String) {
    let quoted = |out: &mut String| {
        let mut inside = String::new();
        e.element_children().for_each(|c| block(c, level + 1, &mut inside));
        if !inside.is_empty() {
            out.push_str("<blockquote>");
            out.push_str(&inside);
            out.push_str("</blockquote>\n");
        }
    };
    match local(&e.name) {
        "title" => element(&format!("h{}", level.min(6)), &lines(e), out),
        "subtitle" => element(&format!("h{}", (level + 1).min(6)), &inline(e), out),
        "epigraph" | "cite" | "annotation" | "poem" => quoted(out),
        "stanza" => {
            // A stanza may have a title of its own; its verses are lines of one paragraph.
            children(e, "title").chain(children(e, "subtitle")).for_each(|t| block(t, level, out));
            let verses: Vec<String> = children(e, "v").map(inline).collect();
            element("p", &verses.join("<br/>"), out);
        }
        "empty-line" => out.push_str("<p>&#160;</p>\n"),
        "table" => {
            out.push_str("<table>");
            for row in children(e, "tr") {
                out.push_str("<tr>");
                for cell in row.element_children() {
                    let name = if local(&cell.name) == "th" { "th" } else { "td" };
                    out.push_str(&format!("<{name}>{}</{name}>", inline(cell)));
                }
                out.push_str("</tr>");
            }
            out.push_str("</table>\n");
        }
        "image" => element("p", &picture(e), out),
        // p, text-author, date and anything unknown.
        _ => element("p", &inline(e), out),
    }
}

fn element(name: &str, inside: &str, out: &mut String) {
    if !inside.trim().is_empty() {
        out.push_str(&format!("<{name}>{inside}</{name}>\n"));
    }
}

/// A title's paragraphs, a line for each.
fn lines(title: &Element) -> String {
    let lines: Vec<String> = children(title, "p").map(inline).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() { inline(title) } else { lines.join("<br/>") }
}

/// A picture's alt text, else its title.
fn picture(e: &Element) -> String {
    let named = |name: &str| e.attrs.iter().find(|(n, v)| local(n) == name && !v.trim().is_empty()).map(|(_, v)| v.trim());
    let mut out = String::new();
    crate::word::escape(named("alt").or_else(|| named("title")).unwrap_or(""), &mut out);
    out
}

/// The text of an element with its emphasis.
fn inline(e: &Element) -> String {
    let mut out = String::new();
    for c in &e.children {
        match c {
            Node::Text(t) => crate::word::escape(t, &mut out),
            Node::Element(c) => {
                let name = match local(&c.name) {
                    "image" => {
                        out.push_str(&picture(c));
                        continue;
                    }
                    "strong" => "strong",
                    "emphasis" => "em",
                    "sub" => "sub",
                    "sup" => "sup",
                    "code" => "code",
                    // Links, named styles and struck-out text are their text.
                    _ => {
                        out.push_str(&inline(c));
                        continue;
                    }
                };
                out.push_str(&format!("<{name}>{}</{name}>", inline(c)));
            }
            Node::Pi(_) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOK: &str = r##"<?xml version="1.0" encoding="windows-1251"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
<description><title-info><genre>prose</genre><author><first-name>Анна</first-name><last-name>Петрова</last-name></author>
<book-title>Книга</book-title><annotation><p>About.</p></annotation><lang>ru</lang></title-info>
<publish-info><publisher>Press</publisher><isbn>123</isbn></publish-info></description>
<body><title><p>Анна Петрова</p><p>Книга</p></title><epigraph><p>Wise.</p><text-author>Me</text-author></epigraph>
<section><title><p>One</p></title><p>Text<a l:href="#n1" type="note">[1]</a> <emphasis>and</emphasis> x<sup>2</sup> &mdash; &amp;.</p><empty-line/>
<poem><stanza><v>First</v><v>second</v></stanza></poem><subtitle>* * *</subtitle><image l:href="#p" alt="A &lt;cat&gt;"/><image l:href="#q"/>
<section><title><p>Inner</p></title><cite><p>Said.</p></cite><table><tr><th>A</th><td>1</td></tr></table></section></section>
<section><p>Two</p></section></body>
<body name="notes"><title><p>Notes</p></title><section id="n1"><title><p>1</p></title><p>The note.</p></section></body>
<binary id="p" content-type="image/png">AAAA</binary></FictionBook>"##;

    const HTML: &str = "<html><body><h1>Анна Петрова<br/>Книга</h1>\n<blockquote><p>Wise.</p>\n<p>Me</p>\n</blockquote>\n<bc:hardpage/>\
<h2>One</h2>\n<p>Text[1] <em>and</em> x<sup>2</sup> — &amp;.</p>\n<p>&#160;</p>\n<blockquote><p>First<br/>second</p>\n</blockquote>\n<h3>* * *</h3>\n<p>A &lt;cat&gt;</p>\n\
<h3>Inner</h3>\n<blockquote><p>Said.</p>\n</blockquote>\n<table><tr><th>A</th><td>1</td></tr></table>\n<bc:hardpage/><p>Two</p>\n<bc:hardpage/><h1>Notes</h1>\n<p>1 The note.</p>\n</body></html>";

    #[test]
    fn a_fictionbook_in_every_encoding_and_zipped() {
        let western = encoding_rs::WINDOWS_1251.encode(BOOK).0.into_owned();
        let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(BOOK.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let zip = crate::docx::deflated_zip(&[("a/Book.FB2", &western)]);
        for bytes in [BOOK.as_bytes(), &western, &utf16, &zip] {
            let book = read(bytes).unwrap();
            assert_eq!(book.html, HTML);
            let m = book.metadata;
            assert_eq!((m.titles[0].as_str(), m.creators[0].as_str(), m.languages[0].as_str()), ("Книга", "Анна Петрова", "ru"));
            assert_eq!((m.publishers[0].as_str(), m.source.as_str(), m.description.as_str()), ("Press", "123", "About."));
        }
        assert!(is_fb2(&western) && is_fb2(&zip) && !is_fb2(b"<html/>"));
        assert!(read(b"<FictionBook><body></FictionBook>").unwrap_err().starts_with(NOT_A_BOOK));
        assert!(read(b"<html/>").is_err());
        let deep = format!("<FictionBook><body>{}{}</body></FictionBook>", "<section>".repeat(5000), "</section>".repeat(5000));
        let _ = read(deep.as_bytes());
    }

    #[test]
    fn a_fictionbook_imports() {
        use crate::import_chain::{self, tests::Shipped, Recipe};
        let got = import_chain::run(BOOK.as_bytes(), &Recipe::Fb2(crate::word::Options::default(), 0), &Shipped);
        assert!(got.errors.is_empty() && got.metadata.is_some(), "{:?}", got.errors);
        let text = crate::internal::decode(&got.text).replace('\x1c', "[").replace('\x1f', "]");
        assert!(text.contains("[es~h2.]One[ee~h2.][es~para.]Text[1]") && text.contains("[pg][es~para.]Two[ee~para.]"), "{text}");
    }
}
