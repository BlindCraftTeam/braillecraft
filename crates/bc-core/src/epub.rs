//! EPUB 2 and 3 import (plan line D6, BrailleCraft's own addition): the book's content documents joined in reading
//! order into one HTML page, which then goes through the HTML import chain (`import_chain::Recipe::Epub`), and the
//! book's metadata for the document's eBraille metadata.
//!
//! The package is read as the EPUB standards lay it out: META-INF/container.xml names the package document (the
//! first rootfile), whose manifest lists the files and whose spine gives the reading order. Each content document's
//! body is kept; between two documents a hard page break code starts a new braille page. Within a body:
//! - an image becomes its alt text, and an inline SVG its aria-label or title;
//! - a print page marker (epub:type "pagebreak" or role "doc-pagebreak", labelled by its title, aria-label or text)
//!   becomes the HTML chain's print page number element, so the Print Page Breaks setting of Import Options decides
//!   whether it is kept, as for any other import (arabic and roman labels; any other label is dropped);
//! - a place the book's page list names (the EPUB 3 navigation document's page-list, else the EPUB 2 NCX's
//!   pageList) becomes the same print page number element, unless a page marker is already there: books that mark
//!   their print pages only through the page list keep them too;
//! - a link into the book itself loses its address (it would only print a file name), a link out keeps it;
//! - an element within a line that has no code of its own (span) gives way to its text;
//! - scripts and style sheets are dropped.
//!
//! Spine items marked linear="no" (notes, answers and other supplementary documents) follow the linear ones, so the
//! reading order is kept and nothing is lost: our choice. A book whose content is encrypted (META-INF/encryption.xml
//! naming anything other than the font obfuscation EPUB allows) is refused: DRM-free books only.

use crate::docx::{self, Element, Part};
use crate::ebraille::Metadata;

/// The message for a book whose content is encrypted.
pub const PROTECTED: &str = crate::mark!("This book is protected (DRM) and cannot be imported.");

/// The message for a file that is not a zip package.
pub const NOT_A_BOOK: &str = crate::mark!("This file is not an EPUB book that can be read: it is not a zip package.");

/// The book as BrailleCraft takes it: the joined content as UTF-8 HTML, and the package's metadata.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Book {
    pub html: String,
    pub metadata: Metadata,
}

/// The font obfuscation algorithms of the EPUB standard (IDPF) and Adobe: they hide fonts, not content.
const FONT_OBFUSCATION: [&str; 2] = ["http://www.idpf.org/2008/embedding", "http://ns.adobe.com/pdf/enc#RC"];

/// An element or attribute name without its namespace prefix.
fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, l)| l)
}

/// The attribute by its local name, whatever prefix the file gives it.
fn attr<'a>(e: &'a Element, name: &str) -> Option<&'a str> {
    e.attrs.iter().find(|(n, _)| local(n) == name).map(|(_, v)| v.as_str())
}

/// The child elements by local name.
fn children<'a>(e: &'a Element, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
    e.element_children().filter(move |c| local(&c.name) == name)
}

/// Every element in the tree with this local name, depth first.
fn all<'a>(e: &'a Element, name: &str) -> Vec<&'a Element> {
    let mut out = Vec::new();
    e.find_all(&|c| local(&c.name) == name, &mut out);
    out
}

/// A package path with %XX escapes undone (EPUB hrefs are URLs).
fn unescape(href: &str) -> String {
    let b = href.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&href[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `href` (relative, with any fragment or query dropped) resolved against the folder `base` ("" or ending in "/").
fn resolve(base: &str, href: &str) -> String {
    let href = href.split(['#', '?']).next().unwrap_or("");
    let href = unescape(href);
    let joined = if let Some(abs) = href.strip_prefix('/') { abs.to_string() } else { format!("{base}{href}") };
    let mut parts: Vec<&str> = Vec::new();
    for p in joined.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

/// The part by name, matched exactly first, then ignoring case (some books' manifests differ in case from the zip).
fn find_part<'a>(parts: &'a [Part], name: &str) -> Option<&'a [u8]> {
    docx::part(parts, name).or_else(|| parts.iter().find(|p| p.name.eq_ignore_ascii_case(name)).map(|p| p.bytes.as_slice()))
}

/// The part's XML tree.
fn xml(parts: &[Part], name: &str) -> Result<Option<Element>, String> {
    match find_part(parts, name) {
        None => Ok(None),
        Some(bytes) => {
            let text = text_of(bytes);
            docx::read_xml(&text).map(Some).map_err(|e| format!("{name}: {e}"))
        }
    }
}

/// A content file's text: UTF-16 by its byte order mark, otherwise UTF-8 (the two encodings EPUB allows); the byte
/// order mark and an XML declaration's encoding are not kept.
pub(crate) fn text_of(bytes: &[u8]) -> String {
    let utf16 = |be: bool| {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    let text = match bytes {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text)
}

/// Whether the zip's bytes say it is an EPUB package: its mimetype entry (stored first, as the standard asks).
pub fn is_epub(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") && bytes.windows(28).take(200).any(|w| w == b"mimetypeapplication/epub+zip")
}

/// A package as read: its files, the package document (as a tree and as text), the content documents' texts in
/// reading order (the linear ones, then those marked linear="no") with their paths, and the page list.
pub(crate) struct Package {
    pub opf: Element,
    pub opf_text: String,
    pub documents: Vec<String>,
    pub paths: Vec<String>,
    pub pages: Vec<PageTarget>,
}

/// A print page of the book's page list: the content document's path, the id of the place in it (empty for the
/// document's start) and the page's label.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PageTarget {
    pub path: String,
    pub id: String,
    pub label: String,
}

/// The fragment of an href ("" when it has none), %XX escapes undone.
fn fragment(href: &str) -> String {
    href.split_once('#').map(|(_, f)| unescape(f)).unwrap_or_default()
}

/// The page list of the EPUB 3 navigation document (nav.xhtml, at `path`): each link of its nav element typed
/// page-list (or with the role doc-pagelist), resolved against the document's folder.
fn nav_pages(text: &str, path: &str) -> Vec<PageTarget> {
    let base = path.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(k) = find_ci(text, "<nav", at) {
        let e = tag_end(text, k);
        let tag = &text[k..e];
        let end = element_end(text, k, tag, "nav");
        let typed = tag_attr(tag, "type").is_some_and(|t| t.split_whitespace().any(|t| t == "page-list"))
            || tag_attr(tag, "role").is_some_and(|r| r.split_whitespace().any(|r| r == "doc-pagelist"));
        if typed {
            let inner = &text[e.min(end)..end];
            let mut a = 0;
            while let Some(j) = find_ci(inner, "<a", a) {
                let ae = tag_end(inner, j);
                let atag = &inner[j..ae];
                if !atag[2..].starts_with(|c: char| c.is_whitespace() || c == '>') {
                    a = ae;
                    continue;
                }
                let close = element_end(inner, j, atag, "a");
                if let Some(href) = tag_attr(atag, "href") {
                    let label = strip_tags(&inner[ae.min(close)..close]);
                    out.push(PageTarget { path: resolve(&base, &href), id: fragment(&href), label: label.trim().to_string() });
                }
                a = close.max(ae);
            }
        }
        at = end.max(e);
    }
    out
}

/// The page list of the EPUB 2 NCX (at `path`): each pageTarget's label and content src.
fn ncx_pages(ncx: &Element, path: &str) -> Vec<PageTarget> {
    let base = path.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
    all(ncx, "pageTarget")
        .into_iter()
        .filter_map(|t| {
            let label = all(t, "text").first().map(|x| x.text()).unwrap_or_default();
            let src = all(t, "content").first().and_then(|c| attr(c, "src"))?.to_string();
            Some(PageTarget { path: resolve(&base, &src), id: fragment(&src), label: label.trim().to_string() })
        })
        .collect()
}

/// Reads the package (shared with the eBraille import, `ebraille_import`).
pub(crate) fn package(bytes: &[u8]) -> Result<Package, String> {
    let parts = docx::parts(bytes).map_err(|_| NOT_A_BOOK.to_string())?;
    let container = xml(&parts, "META-INF/container.xml")?.ok_or(crate::mark!("The EPUB file has no META-INF/container.xml."))?;
    let opf_path = all(&container, "rootfile")
        .into_iter()
        .find(|r| attr(r, "media-type").is_none_or(|m| m == "application/oebps-package+xml"))
        .and_then(|r| attr(r, "full-path"))
        .map(unescape)
        .ok_or(crate::mark!("The EPUB file names no package document."))?;
    let opf = xml(&parts, &opf_path)?.ok_or_else(|| crate::tr!("The EPUB file has no {opf_path}.", opf_path))?;
    let base = opf_path.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));

    if protected(&parts)? {
        return Err(PROTECTED.to_string());
    }

    // The manifest: id to (path, media type).
    let manifest: Vec<(String, String, String)> = children(&opf, "manifest")
        .flat_map(|m| children(m, "item"))
        .filter_map(|i| Some((attr(i, "id")?.to_string(), resolve(&base, attr(i, "href")?), attr(i, "media-type").unwrap_or("").to_string())))
        .collect();
    let spine = children(&opf, "spine").next().ok_or(crate::mark!("The EPUB package has no spine."))?;

    // The page list: the navigation document's (EPUB 3), else the NCX's (EPUB 2: the spine's toc, else any NCX).
    let nav = children(&opf, "manifest")
        .flat_map(|m| children(m, "item"))
        .find(|i| attr(i, "properties").is_some_and(|p| p.split_whitespace().any(|p| p == "nav")))
        .and_then(|i| attr(i, "href"))
        .map(|h| resolve(&base, h));
    let mut pages = nav.as_deref().and_then(|n| find_part(&parts, n).map(|b| nav_pages(&text_of(b), n))).unwrap_or_default();
    if pages.is_empty() {
        let ncx = attr(spine, "toc")
            .and_then(|t| manifest.iter().find(|(id, _, _)| id == t))
            .or_else(|| manifest.iter().find(|(_, _, m)| m == "application/x-dtbncx+xml"))
            .map(|(_, p, _)| p.clone());
        if let Some(n) = ncx {
            // A damaged NCX only loses the page list.
            if let Ok(Some(tree)) = xml(&parts, &n) {
                pages = ncx_pages(&tree, &n);
            }
        }
    }
    let mut linear = Vec::new();
    let mut supplementary = Vec::new();
    for item in children(spine, "itemref") {
        let Some(idref) = attr(item, "idref") else { continue };
        let Some((_, path, media)) = manifest.iter().find(|(id, _, _)| id == idref) else { continue };
        // Content documents only: XHTML (EPUB 3), and XHTML, HTML or DTBook-like XML as EPUB 2 readers take them.
        if !(media.contains("html") || media.contains("xml") || media.is_empty()) {
            continue;
        }
        if attr(item, "linear") == Some("no") {
            supplementary.push(path.clone());
        } else {
            linear.push(path.clone());
        }
    }

    let opf_text = find_part(&parts, &opf_path).map(text_of).unwrap_or_default();
    let (paths, documents) = linear.iter().chain(&supplementary).filter_map(|path| find_part(&parts, path).map(|b| (path.clone(), text_of(b)))).unzip();
    Ok(Package { opf, opf_text, documents, paths, pages })
}

/// Reads the book: its content in reading order as one HTML page, and its metadata.
pub fn read(bytes: &[u8]) -> Result<Book, String> {
    let package = package(bytes)?;
    let html = paged(package.documents.iter().zip(&package.paths).map(|(doc, path)| {
        let pages: Vec<&PageTarget> = package.pages.iter().filter(|p| p.path.eq_ignore_ascii_case(path)).collect();
        content(doc, &pages)
    }));
    Ok(Book { html, metadata: metadata(&package.opf) })
}

/// The parts of a book as one HTML page, each that has text (not a cover picture's) starting a new braille page.
pub(crate) fn paged(parts: impl Iterator<Item = String>) -> String {
    let mut html = String::from("<html><body>");
    let mut before = false;
    for part in parts {
        if strip_tags(&part).chars().any(|c| !c.is_whitespace()) {
            if before {
                html.push_str("<bc:hardpage/>");
            }
            before = true;
        }
        html.push_str(&part);
    }
    html.push_str("</body></html>");
    html
}

/// Whether META-INF/encryption.xml encrypts anything with an algorithm other than font obfuscation.
fn protected(parts: &[Part]) -> Result<bool, String> {
    let Some(enc) = xml(parts, "META-INF/encryption.xml")? else { return Ok(false) };
    Ok(all(&enc, "EncryptedData").iter().any(|d| {
        let algorithm = children(d, "EncryptionMethod").next().and_then(|m| attr(m, "Algorithm")).unwrap_or("");
        !FONT_OBFUSCATION.contains(&algorithm)
    }))
}

/// The metadata BrailleCraft keeps from the package: titles, creators, languages, publishers, subjects, rights and
/// description as they are, and the book's identifier as the source of the braille edition (the braille edition
/// gets an identifier of its own when it is saved). Dates and refinements are not taken: they describe the print
/// book, not the transcription.
fn metadata(opf: &Element) -> Metadata {
    let mut m = Metadata::default();
    let Some(meta) = children(opf, "metadata").next() else { return m };
    // EPUB 2 packages may wrap the Dublin Core elements in dc-metadata.
    let mut elements: Vec<&Element> = meta.element_children().collect();
    for wrapper in children(meta, "dc-metadata") {
        elements.extend(wrapper.element_children());
    }
    let unique_id = attr(opf, "unique-identifier");
    let mut identifiers = Vec::new();
    for e in elements {
        let value = e.text().split_whitespace().collect::<Vec<_>>().join(" ");
        if value.is_empty() {
            continue;
        }
        match local(&e.name) {
            "title" => m.titles.push(value),
            "creator" => m.creators.push(value),
            "language" => m.languages.push(value),
            "publisher" => m.publishers.push(value),
            "subject" => m.subjects.push(value),
            "rights" => m.rights.push(value),
            "description" if m.description.is_empty() => m.description = value,
            "identifier" => identifiers.push((attr(e, "id") == unique_id && unique_id.is_some(), value)),
            _ => {}
        }
    }
    identifiers.sort_by_key(|(unique, _)| !unique);
    if let Some((_, id)) = identifiers.into_iter().next() {
        m.source = id;
    }
    m
}

/// The position of `needle` in `hay` from `from`, ignoring ASCII case.
pub(crate) fn find_ci(hay: &str, needle: &str, from: usize) -> Option<usize> {
    let h = hay.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || from >= h.len() {
        return None;
    }
    (from..=h.len().saturating_sub(n.len())).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

/// The end of the tag starting at `at` (just past its ">", quotes respected).
pub(crate) fn tag_end(text: &str, at: usize) -> usize {
    let b = text.as_bytes();
    let mut quote = 0u8;
    let mut i = at + 1;
    while i < b.len() {
        match b[i] {
            q @ (b'"' | b'\'') if quote == 0 => quote = q,
            q if q == quote => quote = 0,
            b'>' if quote == 0 => return i + 1,
            _ => {}
        }
        i += 1;
    }
    b.len()
}

/// An attribute's value in a tag's text, by local name.
pub(crate) fn tag_attr(tag: &str, name: &str) -> Option<String> {
    let b = tag.as_bytes();
    let mut i = 1;
    // Skip the tag name.
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' {
            return None;
        }
        let start = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'>' {
            i += 1;
        }
        let key = &tag[start..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let value = if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
            let q = b[i];
            let s = i + 1;
            let e = tag[s..].find(q as char).map_or(b.len(), |e| s + e);
            i = (e + 1).min(b.len());
            &tag[s..e]
        } else {
            let s = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                i += 1;
            }
            &tag[s..i]
        };
        if local(key).eq_ignore_ascii_case(name) {
            return Some(value.to_string());
        }
    }
}

/// The tag's name in lower case ("" for a comment, declaration or processing instruction).
pub(crate) fn tag_name(tag: &str) -> String {
    let t = tag.trim_start_matches('<').trim_start_matches('/');
    if t.starts_with(['!', '?']) {
        return String::new();
    }
    t.chars().take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/').collect::<String>().to_ascii_lowercase()
}

/// The text with every tag left out (for a page marker's or an SVG title's text).
pub(crate) fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(k) = rest.find('<') {
        out.push_str(&rest[..k]);
        let e = tag_end(rest, k);
        rest = &rest[e..];
    }
    out.push_str(rest);
    out
}

/// The end of the element whose start tag is `tag` at `at` (just past its matching end tag; the tag itself when it
/// closes itself or has no end tag). Elements of the same name inside it are counted.
pub(crate) fn element_end(text: &str, at: usize, tag: &str, name: &str) -> usize {
    let after = at + tag.len();
    if tag.ends_with("/>") {
        return after;
    }
    let mut depth = 1;
    let mut pos = after;
    while let Some(k) = text[pos..].find('<').map(|k| pos + k) {
        let e = tag_end(text, k);
        let t = &text[k..e];
        if tag_name(t) == name {
            if t.starts_with("</") {
                depth -= 1;
                if depth == 0 {
                    return e;
                }
            } else if !t.ends_with("/>") {
                depth += 1;
            }
        }
        pos = e;
    }
    after
}

/// A roman numeral's value, or None when the label is not one.
fn roman_value(label: &str) -> Option<i64> {
    let digit = |c: char| match c.to_ascii_lowercase() {
        'i' => Some(1),
        'v' => Some(5),
        'x' => Some(10),
        'l' => Some(50),
        'c' => Some(100),
        'd' => Some(500),
        'm' => Some(1000),
        _ => None,
    };
    let values: Vec<i64> = label.chars().map(digit).collect::<Option<_>>()?;
    if values.is_empty() {
        return None;
    }
    let mut total = 0;
    for (i, &v) in values.iter().enumerate() {
        if values.get(i + 1).is_some_and(|&next| next > v) {
            total -= v;
        } else {
            total += v;
        }
    }
    (total > 0).then_some(total)
}

/// A print page marker as the HTML chain's page number element: arabic, small or capital roman; None for any other
/// label.
fn page_number_element(label: &str) -> Option<String> {
    let label = label.trim();
    if !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()) {
        let n: i64 = label.trim_start_matches('0').parse().unwrap_or(0);
        return Some(format!("<bc:pageNumStart>{n}</bc:pageNumStart>"));
    }
    let n = roman_value(label)?;
    let name = if label.chars().all(|c| c.is_ascii_lowercase()) { "bc:pageNumLRStart" } else { "bc:pageNumURStart" };
    Some(format!("<{name}>{n}</{name}>"))
}

/// A page label as the page number element: the label itself, else its last word ("Page 12", "page xiv").
pub(crate) fn page_label_element(label: &str) -> Option<String> {
    page_number_element(label).or_else(|| label.split_whitespace().last().filter(|w| *w != label.trim()).and_then(page_number_element))
}

/// Whether the tag marks a print page break.
pub(crate) fn is_page_marker(tag: &str) -> bool {
    let types = tag_attr(tag, "type").unwrap_or_default();
    types.split_whitespace().any(|t| t == "pagebreak") || tag_attr(tag, "role").is_some_and(|r| r.split_whitespace().any(|t| t == "doc-pagebreak"))
}

/// Whether a link's address leads out of the book (it has a scheme such as http: or mailto:).
fn is_outside(href: &str) -> bool {
    if href.starts_with("kindle:") {
        return false;
    }
    let scheme: String = href.chars().take_while(|c| *c != ':' && *c != '/' && *c != '#' && *c != '?').collect();
    href.len() > scheme.len() && href[scheme.len()..].starts_with(':') && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
}

/// A content document's body: what is inside its body element (with no body element, everything after the head).
pub(crate) fn body_of(doc: &str) -> &str {
    let start = find_ci(doc, "<body", 0).map(|k| tag_end(doc, k)).unwrap_or_else(|| find_ci(doc, "</head>", 0).map(|k| k + 7).unwrap_or(0));
    let end = find_ci(doc, "</body", start).unwrap_or(doc.len());
    &doc[start..end.max(start)]
}

/// What stands for the start and end tags of an element within a line that the HTML steps know no code for: they
/// would take the spaces around it away and run the words together.
fn plain_inline(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "span" | "font" | "small" | "big" | "abbr" | "acronym" | "time" | "mark" | "bdi" | "bdo" | "data" | "label" | "ins" | "wbr"
        | "tt" | "s" | "strike" | "del" | "ruby" | "rb" | "rp" => ("", ""),
        // As browsers show them.
        "cite" | "dfn" | "var" => ("<em>", "</em>"),
        "kbd" | "samp" => ("<code>", "</code>"),
        "q" => ("\u{201c}", "\u{201d}"),
        _ => return None,
    })
}

/// Text whose line ends count (a pre element's inside), each line on a line of its own with its indent; with
/// `code`, as computer braille.
pub(crate) fn kept_lines(text: &str, code: bool) -> String {
    let text = text.trim_end();
    let text = text.strip_prefix('\r').unwrap_or(text);
    let text = text.strip_prefix('\n').unwrap_or(text);
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let words = line.trim_start();
            let indent: usize = line[..line.len() - words.len()].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
            let line = "&#160;".repeat(if words.is_empty() { 0 } else { indent }) + words;
            if code && !words.is_empty() { format!("<code>{line}</code>") } else { line }
        })
        .collect();
    if text.is_empty() { String::new() } else { format!("<p>{}</p>\n", lines.join("<br/>")) }
}

/// A pre element (its tag at `at`, `end` past it) by its lines, and the place after it.
fn pre(html: &str, at: usize, end: usize) -> (String, usize) {
    let after = element_end(html, at, &html[at..end], "pre");
    let inside = &html[end..after.max(end)];
    let inside = &inside[..inside.rfind("</").unwrap_or(inside.len())];
    let code = ["<code", "<kbd", "<samp"].iter().any(|t| find_ci(inside, t, 0).is_some());
    (kept_lines(&strip_tags(inside), code), after)
}

/// The HTML with those elements replaced, and pre elements by their lines (for the readers that write HTML of their own).
pub(crate) fn with_plain_inlines(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let end = tag_end(rest, at);
        let tag = &rest[at..end];
        out.push_str(&rest[..at]);
        if tag_name(tag) == "pre" && !tag.starts_with("</") {
            let (lines, after) = pre(rest, at, end);
            out.push_str(&lines);
            rest = &rest[after..];
            continue;
        }
        match plain_inline(&tag_name(tag)) {
            Some((start, end)) => out.push_str(if tag.starts_with("</") { end } else { start }),
            None => out.push_str(tag),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// A content document's body as BrailleCraft takes it (see the module comment), with the print pages of the page
/// list that fall in it.
pub(crate) fn content(doc: &str, pages: &[&PageTarget]) -> String {
    let body = body_of(doc);

    let mut out = String::with_capacity(body.len());
    // A page the list puts at the document itself starts it.
    for p in pages.iter().filter(|p| p.id.is_empty()) {
        out.extend(page_label_element(&p.label));
    }
    let mut pos = 0;
    while let Some(k) = body[pos..].find('<').map(|k| pos + k) {
        out.push_str(&body[pos..k]);
        if body[k..].starts_with("<!--") {
            pos = body[k..].find("-->").map_or(body.len(), |e| k + e + 3);
            continue;
        }
        let e = tag_end(body, k);
        let tag = &body[k..e];
        let name = tag_name(tag);
        let opening = !tag.starts_with("</");
        // A place the page list names, unless it is a page marker (which gives its own number below).
        if opening && !pages.is_empty() && !is_page_marker(tag) {
            if let Some(id) = tag_attr(tag, "id") {
                for p in pages.iter().filter(|p| p.id == id) {
                    out.extend(page_label_element(&p.label));
                }
            }
        }
        match name.as_str() {
            "script" | "style" if opening => {
                pos = element_end(body, k, tag, &name);
                continue;
            }
            "pre" if opening => {
                let (lines, after) = pre(body, k, e);
                out.push_str(&lines);
                pos = after;
                continue;
            }
            "img" | "image" if opening => {
                // Its alt text, as written (already escaped for XML).
                if let Some(alt) = tag_attr(tag, "alt").filter(|a| !a.trim().is_empty()) {
                    out.push(' ');
                    out.push_str(alt.trim());
                    out.push(' ');
                }
                pos = if name == "image" { element_end(body, k, tag, &name) } else { e };
                continue;
            }
            "svg" if opening => {
                let end = element_end(body, k, tag, "svg");
                let inner = &body[e.min(end)..end];
                let label = tag_attr(tag, "aria-label").filter(|l| !l.trim().is_empty()).or_else(|| {
                    find_ci(inner, "<title", 0).map(|t| {
                        let te = tag_end(inner, t);
                        let close = find_ci(inner, "</title", te).unwrap_or(inner.len());
                        strip_tags(&inner[te..close])
                    })
                });
                if let Some(label) = label.filter(|l| !l.trim().is_empty()) {
                    out.push(' ');
                    out.push_str(label.trim());
                    out.push(' ');
                }
                pos = end;
                continue;
            }
            "a" if opening && (tag_attr(tag, "href").is_some_and(|h| !is_outside(&h)) || tag_attr(tag, "filepos").is_some()) => {
                // A link inside the book: its text only (an id it carries is not needed either).
                out.push_str("<a>");
                pos = e;
                continue;
            }
            _ => {}
        }
        if opening && !name.is_empty() && is_page_marker(tag) {
            let end = element_end(body, k, tag, &name);
            // Its number: the page list's label for it, else its title, aria-label or text, the first that reads as a
            // number (a label such as "Page 12" by its last word).
            let listed = tag_attr(tag, "id").and_then(|id| pages.iter().find(|p| p.id == id).map(|p| p.label.clone()));
            let labels = [listed, tag_attr(tag, "title"), tag_attr(tag, "aria-label"), Some(strip_tags(&body[e.min(end)..end]))];
            if let Some(element) = labels.iter().flatten().find_map(|l| page_label_element(l)) {
                out.push_str(&element);
            }
            pos = end;
            continue;
        }
        match plain_inline(&name) {
            Some((start, end)) => out.push_str(if opening { start } else { end }),
            None => out.push_str(tag),
        }
        pos = e;
    }
    out.push_str(&body[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_chain::tests::Shipped;
    use crate::import_chain::{self, Recipe};

    /// A small EPUB 3 package: the OPF in a folder, two linear chapters and one supplementary document.
    fn sample(encryption: Option<&str>) -> Vec<u8> {
        let container = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
        let opf = br#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
 <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
  <dc:identifier id="isbn">urn:isbn:9780000000001</dc:identifier>
  <dc:identifier id="uid">urn:uuid:12345</dc:identifier>
  <dc:title>A Small Book</dc:title>
  <dc:creator id="a">Ada Writer</dc:creator>
  <dc:language>en</dc:language>
  <dc:date>2020-01-01</dc:date>
  <meta property="dcterms:modified">2020-01-01T00:00:00Z</meta>
 </metadata>
 <manifest>
  <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
  <item id="c1" href="text/chapter%201.xhtml" media-type="application/xhtml+xml"/>
  <item id="c2" href="text/c2.xhtml" media-type="application/xhtml+xml"/>
  <item id="notes" href="text/notes.xhtml" media-type="application/xhtml+xml"/>
  <item id="css" href="style.css" media-type="text/css"/>
 </manifest>
 <spine><itemref idref="c1"/><itemref idref="notes" linear="no"/><itemref idref="c2"/></spine>
</package>"#;
        let c1 = br#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE html><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Chapter One title</title><style>p { color: red }</style></head>
<body><section epub:type="chapter"><h1>Chapter One</h1><p>First <em>words</em> here.<span epub:type="pagebreak" id="p2" title="2"/> More.</p>
<p><img src="../images/cat.png" alt="A sleeping cat"/> and <a href="c2.xhtml#x">the next chapter</a> or <a href="https://example.org/">a site</a>.</p><script>alert(1)</script></section></body></html>"#;
        let c2 = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><div role="doc-pagebreak" aria-label="xii"></div><h2>Chapter Two</h2><p>Second.</p></body></html>"#;
        let notes = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>A note.</p></body></html>"#;
        let mut entries: Vec<(&str, &[u8])> = vec![
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", container),
            ("OEBPS/content.opf", opf),
            ("OEBPS/text/chapter 1.xhtml", c1),
            ("OEBPS/text/c2.xhtml", c2),
            ("OEBPS/text/notes.xhtml", notes),
        ];
        if let Some(e) = encryption {
            entries.push(("META-INF/encryption.xml", e.as_bytes()));
        }
        docx::deflated_zip(&entries)
    }

    /// A book whose print pages are only in its page list: the EPUB 3 navigation document's (`nav`), else the EPUB 2
    /// NCX's. Page 1 is the second chapter's start (no fragment), page 2 a plain anchor, page iii a page marker that
    /// already gives its number (not given twice).
    fn paged(nav: bool) -> Vec<u8> {
        let container = br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
        let opf = format!(
            r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="{}" unique-identifier="u"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="u">x</dc:identifier><dc:title>Paged</dc:title></metadata>
<manifest>{}<item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="a" href="text/a.xhtml" media-type="application/xhtml+xml"/><item id="b" href="text/b.xhtml" media-type="application/xhtml+xml"/></manifest>
<spine toc="ncx"><itemref idref="a"/><itemref idref="b"/></spine></package>"#,
            if nav { "3.0" } else { "2.0" },
            if nav { r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"# } else { "" }
        );
        let navdoc = br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>
<nav epub:type="toc"><ol><li><a href="text/a.xhtml">A</a></li></ol></nav>
<nav epub:type="page-list" hidden=""><ol><li><a href="text/a.xhtml#pg-iii">iii</a></li><li><a href="text/b.xhtml">1</a></li><li><a href="text/b.xhtml#p2">2</a></li></ol></nav></body></html>"#;
        let ncx = br#"<?xml version="1.0"?><ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap/><pageList>
<pageTarget id="t1" type="front" value="3"><navLabel><text>iii</text></navLabel><content src="text/a.xhtml#pg-iii"/></pageTarget>
<pageTarget id="t2" type="normal" value="1"><navLabel><text>1</text></navLabel><content src="text/b.xhtml"/></pageTarget>
<pageTarget id="t3" type="normal" value="2"><navLabel><text>2</text></navLabel><content src="text/b.xhtml#p2"/></pageTarget></pageList></ncx>"#;
        let a = br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body><p>Front.</p><span epub:type="pagebreak" id="pg-iii" title="iii"/><p>Preface.</p></body></html>"#;
        let b = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>One</h1><p>First page.</p><p><a id="p2"/>Second page.</p></body></html>"#;
        let mut entries: Vec<(&str, &[u8])> =
            vec![("mimetype", b"application/epub+zip"), ("META-INF/container.xml", container), ("OPS/book.opf", opf.as_bytes()), ("OPS/toc.ncx", ncx), ("OPS/text/a.xhtml", a), ("OPS/text/b.xhtml", b)];
        if nav {
            entries.push(("OPS/nav.xhtml", navdoc));
        }
        docx::deflated_zip(&entries)
    }

    /// Every sample book (BC_EPUB_SAMPLES, a folder of .epub files) imports with no step failing and gives text, or
    /// is refused as protected; the print page numbers each gives are printed (with --nocapture).
    #[test]
    fn the_sample_epub_files_import() {
        let Ok(dir) = std::env::var("BC_EPUB_SAMPLES") else { return };
        let mut count = 0;
        let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("epub"))).collect();
        paths.sort();
        for path in paths {
            let bytes = std::fs::read(&path).unwrap();
            match read(&bytes) {
                // A protected book, or a file that is not a zip package (a damaged sample), is refused with its
                // message.
                Err(e) => assert!(e == PROTECTED || e == NOT_A_BOOK, "{}: {e}", path.display()),
                Ok(book) => {
                    let pages = book.html.matches("<bc:pageNum").count();
                    let got = import_chain::run(&bytes, &Recipe::Epub(crate::word::Options::default(), 0), &Shipped);
                    assert!(got.errors.is_empty(), "{}: {:?}", path.display(), got.errors);
                    assert!(got.text.iter().filter(|b| b.is_ascii_alphabetic()).count() > 20, "{}", path.display());
                    println!("{}: {pages} print page numbers", path.file_name().unwrap().to_string_lossy());
                }
            }
            count += 1;
        }
        assert!(count > 0, "no .epub files in {dir}");
    }

    #[test]
    fn a_page_label_reads_by_its_number() {
        assert_eq!(page_label_element("Page 12").as_deref(), Some("<bc:pageNumStart>12</bc:pageNumStart>"));
        assert_eq!(page_label_element("page xiv").as_deref(), Some("<bc:pageNumLRStart>14</bc:pageNumLRStart>"));
        assert_eq!(page_label_element("7").as_deref(), Some("<bc:pageNumStart>7</bc:pageNumStart>"));
        assert_eq!(page_label_element("Cover"), None);
    }

    #[test]
    fn the_page_list_gives_print_page_numbers() {
        for nav in [true, false] {
            let h = read(&paged(nav)).unwrap().html;
            // Page iii once (the marker's own), page 1 at the second document's start, page 2 at its anchor.
            assert_eq!(h.matches("<bc:pageNumLRStart>3</bc:pageNumLRStart>").count(), 1, "{h}");
            assert!(h.contains("<bc:hardpage/><bc:pageNumStart>1</bc:pageNumStart><h1>One</h1>"), "{h}");
            assert!(h.contains("<p><bc:pageNumStart>2</bc:pageNumStart><a id=\"p2\"/>Second page."), "{h}");
        }
    }

    #[test]
    fn the_book_reads_in_spine_order_with_page_breaks_between_documents() {
        let book = read(&sample(None)).unwrap();
        let h = &book.html;
        let one = h.find("Chapter One").unwrap();
        let two = h.find("Chapter Two").unwrap();
        let note = h.find("A note.").unwrap();
        assert!(one < two && two < note, "{h}");
        assert_eq!(h.matches("<bc:hardpage/>").count(), 2, "{h}");
        // The head's title and style, and the script, are not content.
        assert!(!h.contains("Chapter One title") && !h.contains("color: red") && !h.contains("alert"), "{h}");
        assert!(h.contains(" A sleeping cat "), "{h}");
        assert!(h.contains("<a>the next chapter</a>") && h.contains(r#"<a href="https://example.org/">a site</a>"#), "{h}");
        assert!(h.contains("<bc:pageNumStart>2</bc:pageNumStart>"), "{h}");
        assert!(h.contains("<bc:pageNumLRStart>12</bc:pageNumLRStart>"), "{h}");
    }

    #[test]
    fn the_metadata_comes_from_the_package() {
        let m = read(&sample(None)).unwrap().metadata;
        assert_eq!(m.titles, ["A Small Book"]);
        assert_eq!(m.creators, ["Ada Writer"]);
        assert_eq!(m.languages, ["en"]);
        // The unique identifier is the source of the braille edition.
        assert_eq!(m.source, "urn:uuid:12345");
        assert!(m.date.is_empty() && m.identifier.is_empty() && m.edited_xml.is_none());
    }

    #[test]
    fn encrypted_content_is_refused_but_obfuscated_fonts_are_not() {
        let enc = |alg: &str| {
            format!(r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"><enc:EncryptedData><enc:EncryptionMethod Algorithm="{alg}"/><enc:CipherData><enc:CipherReference URI="OEBPS/text/c2.xhtml"/></enc:CipherData></enc:EncryptedData></encryption>"#)
        };
        assert_eq!(read(&sample(Some(&enc("http://www.w3.org/2001/04/xmlenc#aes128-cbc")))).unwrap_err(), PROTECTED);
        assert!(read(&sample(Some(&enc("http://www.idpf.org/2008/embedding")))).is_ok());
    }

    #[test]
    fn a_zip_that_is_not_a_book_says_why() {
        let bytes = docx::deflated_zip(&[("mimetype", b"application/epub+zip")]);
        assert!(read(&bytes).unwrap_err().contains("container.xml"));
        assert_eq!(read(b"not a zip").unwrap_err(), NOT_A_BOOK);
    }

    #[test]
    fn paths_resolve_against_the_package_folder() {
        assert_eq!(resolve("OEBPS/", "text/a%20b.xhtml#x"), "OEBPS/text/a b.xhtml");
        assert_eq!(resolve("OEBPS/text/", "../img/c.png"), "OEBPS/img/c.png");
        assert_eq!(resolve("", "/root.xhtml"), "root.xhtml");
    }

    #[test]
    fn page_labels() {
        assert_eq!(page_number_element("007").as_deref(), Some("<bc:pageNumStart>7</bc:pageNumStart>"));
        assert_eq!(page_number_element("XIV").as_deref(), Some("<bc:pageNumURStart>14</bc:pageNumURStart>"));
        assert_eq!(page_number_element("A-3"), None);
    }

    /// Through the import chain: headings take the heading styles, the chapters are on their own braille pages,
    /// and the print page numbers come through when Import Options treats page breaks as print pages.
    #[test]
    fn the_book_through_the_import_chain() {
        let bytes = sample(None);
        let got = import_chain::run(&bytes, &Recipe::Epub(crate::word::Options::default(), 0), &Shipped);
        assert!(got.errors.is_empty(), "{:?}", got.errors);
        let text = crate::internal::decode(&got.text);
        assert!(text.contains("\x1ces~h1.\x1fChapter One\x1cee~h1.\x1f"), "{text}");
        assert!(text.contains("\x1cpg\x1f"), "{text}");
        assert!(text.contains("A sleeping cat"), "{text}");
        assert!(!text.contains("lea;f0a"), "page numbers are kept only when Import Options asks: {text}");
        let mut opt = crate::word::Options::default();
        opt.print_pages = crate::word::PrintPages::Scanned;
        let got = import_chain::run(&bytes, &Recipe::Epub(opt, 0), &Shipped);
        let text = crate::internal::decode(&got.text);
        assert!(text.contains("\x1clea;f0a\x1f2"), "{text}");
        assert!(got.metadata.as_ref().is_some_and(|m| m.titles == ["A Small Book"]));
    }

    /// BrailleCraft's own EPUB 3 export of a print document reads back.
    #[test]
    fn words_beside_elements_within_a_line_stay_apart() {
        let doc = "<body><p>A <span class=\"x\">b</span> c <small>d</small> <cite>e</cite> f <q>g</q> h<wbr/>i</p></body>";
        assert_eq!(content(doc, &[]), "<p>A b c d <em>e</em> f \u{201c}g\u{201d} hi</p>");
    }

    #[test]
    fn our_own_epub_export_reads_back() {
        let meta = Metadata { titles: vec!["Round Trip".into()], ..Default::default() };
        let kinds = |name: &str| crate::ebraille::kind_of(name, "");
        let cell = |_: char| 0u8;
        let input = crate::ebraille::Input {
            running: "\x1ces~h1.\x1fHeading\x1cee~h1.\x1f\x1ces~para.\x1fSome text.\x1cee~para.\x1f",
            braille: false,
            kinds: &kinds,
            cell: &cell,
            meta: &meta,
            default_language: None,
            default_system: None,
            name: "book",
        };
        let bytes = crate::ebraille::package(&input);
        assert!(is_epub(&bytes));
        let book = read(&bytes).unwrap();
        assert!(book.html.contains("Heading") && book.html.contains("Some text."), "{}", book.html);
        assert_eq!(book.metadata.titles, ["Round Trip"]);
    }
}
