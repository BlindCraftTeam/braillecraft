//! OCR of scanned pages (plan line D10, as pdfcraft does it): a page the PDF import finds no text on, but which
//! draws a picture, is read by text recognition, and the recognised words, with their boxes, become the page's
//! characters for the scrape path (layout.rs), as text the PDF draws would. The recognition itself is bc-ocr (the page
//! drawn by craft-pdf, read by the ocrs engine), given to the import by the caller, so this crate, and the web build's
//! core, carry neither.

use pdf_extract::{Dictionary, Document, Object, ObjectId};

use super::layout::{Char, Rect};

/// A recognised word: its text and its box [x0, y0, x1, y1] in the import's page space (the media box moved to
/// (0, 0), turned by the page's rotation, y up), as tall as its line's characters.
pub type Word = (String, [f64; 4]);

/// What the import is given to read scanned pages: the words of page `index` (0-based), called only for scanned
/// pages, so the models are loaded (or, on the web, downloaded) only then. An error leaves the page without text and
/// is said in the notice.
pub type Reader<'a> = &'a mut dyn FnMut(usize) -> Result<Vec<Word>, String>;

/// How the scanned pages went, and the pages with characters that could not be read, for the notice the import shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// The pages (1-based) whose text was recognised.
    pub read: Vec<usize>,
    /// Scanned pages (1-based) recognition found no words on.
    pub empty: Vec<usize>,
    /// Why recognition could not run (the models missing, or the page could not be drawn), with the pages it
    /// left without text.
    pub failed: Option<(String, Vec<usize>)>,
    /// Scanned pages (1-based) left unread because reading was cancelled.
    pub stopped: Vec<usize>,
    /// Pages (1-based) with characters the PDF gives no letters for.
    pub unknown: Vec<usize>,
}

impl Report {
    /// The notice for the user, or None when no page was scanned. Pages are listed as "2, 3 and 5".
    pub fn notice(&self) -> Option<String> {
        let mut out = Vec::new();
        if !self.read.is_empty() {
            out.push(crate::tr!(
                "{} no text, so {} read by text recognition (OCR). Check the text: recognition reads the Latin \
                 alphabet without accents, and it can misread words.",
                pages_phrase(&self.read, "had"),
                if self.read.len() == 1 { "it was" } else { "they were" }
            ));
        }
        if !self.empty.is_empty() {
            out.push(crate::tr!("Text recognition found no words on {}.", pages_list(&self.empty)));
        }
        if let Some((why, pages)) = &self.failed {
            out.push(crate::tr!("{} no text, and text recognition could not read {}: {why}", pages_phrase(pages, "had"), if pages.len() == 1 { "it" } else { "them" }, why));
        }
        if !self.stopped.is_empty() {
            out.push(crate::tr!("Text recognition was cancelled, so {} no text.", pages_phrase(&self.stopped, if self.stopped.len() == 1 { "has" } else { "have" }).to_lowercase()));
        }
        if !self.unknown.is_empty() {
            out.push(crate::tr!("The PDF does not say which letters some of its characters are, on {}. They are missing from the text.", pages_list(&self.unknown)));
        }
        (!out.is_empty()).then(|| out.join("\n\n"))
    }
}

fn pages_list(pages: &[usize]) -> String {
    let n: Vec<String> = pages.iter().map(|p| p.to_string()).collect();
    match n.len() {
        0 => String::new(),
        1 => format!("page {}", n[0]),
        _ => format!("pages {} and {}", n[..n.len() - 1].join(", "), n[n.len() - 1]),
    }
}

fn pages_phrase(pages: &[usize], verb: &str) -> String {
    let list = pages_list(pages);
    let mut c = list.chars();
    let cap = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
    format!("{cap} {verb}")
}

fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    super::inherited(doc, page, key)
}

fn dict<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    match o {
        Object::Dictionary(d) => Some(d),
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        _ => None,
    }
}

/// Whether a page draws a picture: an XObject in its resources (a scan is an image, sometimes wrapped in a form), or
/// an inline image in its content. A page with no text and no picture is blank and is not read.
pub(super) fn draws_picture(doc: &Document, page: ObjectId) -> bool {
    let Ok(d) = doc.get_dictionary(page) else { return false };
    let xobjects = inherited(doc, d, b"Resources").and_then(|r| dict(doc, r)).and_then(|r| r.get(b"XObject").ok()).and_then(|x| dict(doc, x));
    if xobjects.is_some_and(|x| !x.is_empty()) {
        return true;
    }
    doc.get_page_content(page).is_ok_and(|c| c.windows(4).any(|w| w == b"\nBI " || w == b" BI " || w == b"\rBI ") || c.starts_with(b"BI "))
}

/// The characters of a page's recognised words: each word spread evenly over its box, a character to each equal
/// part, so the layout analysis finds the words by their gaps as it does a PDF's own text.
pub(super) fn chars_of(words: Vec<Word>) -> Vec<Char> {
    let mut chars = Vec::new();
    for (text, [x0, y0, x1, y1]) in words {
        let letters: Vec<char> = text.chars().collect();
        let step = (x1 - x0) / letters.len().max(1) as f64;
        for (i, c) in letters.iter().enumerate() {
            let x = x0 + step * i as f64;
            chars.push(Char { rect: Rect::new(x, y0, x + step, y1), text: c.to_string(), vertical: false });
        }
    }
    chars
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_names_the_pages() {
        assert_eq!(Report::default().notice(), None);
        let r = Report { read: vec![2], ..Default::default() };
        assert!(r.notice().unwrap().starts_with("Page 2 had no text, so it was read by text recognition (OCR)."));
        let r = Report { read: vec![1, 2, 5], empty: vec![3], ..Default::default() };
        let n = r.notice().unwrap();
        assert!(n.starts_with("Pages 1, 2 and 5 had no text, so they were read"), "{n}");
        assert!(n.ends_with("Text recognition found no words on page 3."), "{n}");
        let r = Report { failed: Some(("the models are missing".into(), vec![4, 6])), ..Default::default() };
        assert_eq!(r.notice().unwrap(), "Pages 4 and 6 had no text, and text recognition could not read them: the models are missing");
        let r = Report { read: vec![1], stopped: vec![7, 8], ..Default::default() };
        assert!(r.notice().unwrap().ends_with("Text recognition was cancelled, so pages 7 and 8 have no text."));
    }
}
