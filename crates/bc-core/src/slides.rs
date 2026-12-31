//! PowerPoint presentations (.pptx; BrailleCraft's own addition, plan line D8): read by craft-pptx, the reader
//! DeckCraft is built on, and written as HTML for the HTML import chain, as an EPUB book's content is.
//!
//! - The slides come in order, hidden ones too (PowerPoint prints them by default). Each slide's number is marked as
//!   a print page number (`bc:pageNumStart`), which the Word Importer's print page setting keeps or drops.
//! - A slide's shapes come in their reading order (the order of the slide's shape tree, which screen readers follow),
//!   the shapes of a group in theirs. Hidden shapes and the date, footer, slide number and header placeholders are
//!   left out.
//! - The title of a title slide is a level 1 heading, any other slide's title a level 2 heading.
//! - A paragraph with a bullet or a number (its own, or the one its placeholder, layout or master gives its level) is
//!   a list item, nested by its level; any other paragraph is a paragraph. Bold, italic and underline come through,
//!   and links to web addresses.
//! - A table comes in as a table (a cell hidden under a merge left out); a picture, chart or other object as its alt
//!   text, unless it is marked decorative; a SmartArt graphic as a list of its text; a formula as a formula.
//! - The speaker notes, when asked for, follow the slide's content as a block quote.

use crate::web_page::Kind;
use std::fmt::Write as _;

use craft_pptx::placeholder::{parents, Owner};
use craft_pptx::text::{Action, Bullet, ListStyle, Paragraph, RunKind, TextBody};
use craft_pptx::{Layout, Master, PhType, Presentation, Shape, ShapeKind};

/// Whether the bytes are a PowerPoint presentation package (its presentation part, as PowerPoint names it).
pub fn is_pptx(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") && bytes.windows(20).any(|w| w == b"ppt/presentation.xml")
}

/// The presentation as HTML, with the speaker notes when `notes` is set.
pub fn read(bytes: &[u8], notes: bool) -> Result<String, String> {
    let deck = craft_pptx::import(bytes, &craft_pptx::Plain).map_err(|e| crate::tr!("This presentation could not be read: {e}.", e))?;
    Ok(html(&deck, notes))
}

/// The presentation's slides as HTML.
pub fn html(deck: &Presentation, notes: bool) -> String {
    let mut out = String::from("<html><body>\n");
    for (i, slide) in deck.slides.iter().enumerate() {
        let number = u64::from(deck.first_slide_number.max(1)) + i as u64;
        let _ = writeln!(out, "<bc:pageNumStart>{number}</bc:pageNumStart>");
        let (master, layout) = layout_of(deck, slide.layout);
        let mut w = Writer { out: &mut out, deck, master, layout };
        for shape in &slide.shapes {
            w.shape(shape);
        }
        if notes && !slide.notes.is_empty() {
            w.out.push_str("<blockquote>\n");
            w.body(&slide.notes, &[]);
            w.out.push_str("</blockquote>\n");
        }
    }
    out.push_str("</body></html>\n");
    out
}

/// The master and layout a slide uses (the first master when the layout is not found).
fn layout_of(deck: &Presentation, id: craft_pptx::LayoutId) -> (Option<&Master>, Option<&Layout>) {
    for master in &deck.masters {
        if let Some(layout) = master.layouts.iter().find(|l| l.id == id) {
            return (Some(master), Some(layout));
        }
    }
    (deck.masters.first().map(|m| &**m), None)
}

struct Writer<'a> {
    out: &'a mut String,
    deck: &'a Presentation,
    master: Option<&'a Master>,
    layout: Option<&'a Layout>,
}

impl Writer<'_> {
    fn shape(&mut self, shape: &Shape) {
        if shape.hidden {
            return;
        }
        let kind = shape.ph.as_ref().map(|p| p.kind);
        if matches!(kind, Some(PhType::Date | PhType::Footer | PhType::SlideNum | PhType::Header)) {
            return;
        }
        match &shape.kind {
            ShapeKind::Group { children, .. } => {
                if let Some(diagram) = &shape.diagram {
                    let items: Vec<(u8, String)> = diagram.nodes.iter().filter(|n| !n.text.trim().is_empty()).map(|n| (n.level, escape(n.text.trim()))).collect();
                    self.list(&items);
                } else {
                    for child in children {
                        self.shape(child);
                    }
                }
                return;
            }
            ShapeKind::Table(table) => {
                self.out.push_str("<table>\n");
                for row in &table.rows {
                    self.out.push_str("<tr>");
                    for cell in row.cells.iter().filter(|c| !c.h_merge && !c.v_merge) {
                        let text: Vec<String> = cell.text.paragraphs.iter().map(runs).filter(|t| !t.trim().is_empty()).collect();
                        let _ = write!(self.out, "<td>{}</td>", text.join("<br/>"));
                    }
                    self.out.push_str("</tr>\n");
                }
                self.out.push_str("</table>\n");
                return;
            }
            ShapeKind::Shape | ShapeKind::Connector { .. } => {}
            // An equation of Equation Editor or MathType that can be read.
            ShapeKind::Opaque { xml, parts, .. } if xml.contains("\"Equation.") => {
                let data = parts.iter().filter_map(|(_, _, id)| self.deck.media.iter().find(|m| m.id == *id));
                match data.map(|m| &m.data).find_map(|d| crate::doc_import::embedded_equation(d)) {
                    Some(latex) => {
                        let _ = writeln!(self.out, "<p>{}</p>", formula(&latex));
                    }
                    None => self.said(shape),
                }
                return;
            }
            // A picture, chart, media clip, ink, 3-D model or other object: its alt text.
            _ => {
                self.said(shape);
                return;
            }
        }
        let Some(body) = &shape.text else { return };
        match kind {
            Some(PhType::Title | PhType::CtrTitle) => {
                let text: Vec<String> = body.paragraphs.iter().map(runs).filter(|t| !t.trim().is_empty()).collect();
                if !text.is_empty() {
                    let h = if kind == Some(PhType::CtrTitle) { "h1" } else { "h2" };
                    let _ = writeln!(self.out, "<{h}>{}</{h}>", text.join("<br/>"));
                }
            }
            _ => {
                // The list styles a paragraph's bullet comes from, nearest first: the shape's own, its layout and
                // master placeholders', then the master's body text style for a placeholder.
                let (lp, mp) = self.master.map_or((None, None), |m| parents(m, self.layout, Owner::Slide, shape));
                let mut styles: Vec<&ListStyle> = vec![&body.list_style];
                styles.extend([lp, mp].into_iter().flatten().filter_map(|s| s.text.as_ref()).map(|t| &t.list_style));
                if kind.is_some() {
                    styles.extend(self.master.map(|m| &m.body_style));
                } else {
                    styles.push(&self.deck.default_text_style);
                }
                self.body(body, &styles);
            }
        }
    }

    /// A shape's alt text.
    fn said(&mut self, shape: &Shape) {
        let alt = if shape.descr.trim().is_empty() { shape.title.trim() } else { shape.descr.trim() };
        if !shape.decorative && !alt.is_empty() {
            let _ = writeln!(self.out, "<p>{}</p>", escape(alt));
        }
    }

    /// A text body's paragraphs: list items (nested by level) and paragraphs. `styles` are the list styles that give
    /// a paragraph's bullet (its own first).
    fn body(&mut self, body: &TextBody, styles: &[&ListStyle]) {
        let mut items: Vec<(u8, String)> = Vec::new();
        let mut kinds: Vec<String> = Vec::new();
        for p in &body.paragraphs {
            let text = runs(p);
            if text.trim().is_empty() {
                continue;
            }
            match list_kind(p, styles) {
                Some(tag) => {
                    items.push((p.level, text));
                    kinds.push(tag);
                }
                None => {
                    self.items(&items, &kinds);
                    items.clear();
                    kinds.clear();
                    let _ = writeln!(self.out, "<p>{text}</p>");
                }
            }
        }
        self.items(&items, &kinds);
    }

    fn list(&mut self, items: &[(u8, String)]) {
        let kinds = vec!["ul".to_string(); items.len()];
        self.items(items, &kinds);
    }

    /// List items as nested lists: an item one level further in than the one before starts a list inside it.
    fn items(&mut self, items: &[(u8, String)], kinds: &[String]) {
        let mut open: Vec<(u8, &str)> = Vec::new();
        for ((level, text), tag) in items.iter().zip(kinds) {
            while open.last().is_some_and(|&(l, _)| l > *level) {
                let (_, t) = open.pop().unwrap_or_default();
                let _ = write!(self.out, "</li></{}>", ended(t));
            }
            match open.last().copied() {
                Some((l, t)) if l == *level && t == tag => self.out.push_str("</li>\n<li>"),
                Some((l, t)) if l == *level => {
                    open.pop();
                    let _ = write!(self.out, "</li></{}>\n<{tag}><li>", ended(t));
                    open.push((*level, tag));
                }
                // A list inside the item before starts on its own line.
                _ => {
                    let _ = write!(self.out, "{}<{tag}><li>", if open.is_empty() { "" } else { "\n" });
                    open.push((*level, tag));
                }
            }
            self.out.push_str(text);
        }
        while let Some((_, t)) = open.pop() {
            let _ = write!(self.out, "</li></{}>", ended(t));
        }
        if !items.is_empty() {
            self.out.push('\n');
        }
    }
}

/// Whether a paragraph is a list item, and of which list: its bullet, else the first list style that gives its level
/// one. A numbered paragraph is in an ordered list (its attributes say how it counts), a bulleted or picture-bulleted
/// one in an unordered list.
fn list_kind(p: &Paragraph, styles: &[&ListStyle]) -> Option<String> {
    let bullet = p.props.bullet.as_ref().or_else(|| styles.iter().find_map(|s| s.level(p.level).and_then(|l| l.para.bullet.as_ref())))?;
    match bullet {
        Bullet::None => None,
        Bullet::AutoNum { scheme, start_at } => Some(counted(scheme, i64::from(*start_at))),
        Bullet::Char { .. } | Bullet::Picture { .. } => Some("ul".into()),
    }
}

/// The element's name of a list's start tag.
fn ended(tag: &str) -> &str {
    tag.split(' ').next().unwrap_or(tag)
}

/// The numbered list of a DrawingML numbering scheme ("alphaLcParenR").
fn counted(scheme: &str, start: i64) -> String {
    let kind = if scheme.starts_with("alphaLc") {
        Kind::Lower
    } else if scheme.starts_with("alphaUc") {
        Kind::Upper
    } else if scheme.starts_with("romanLc") {
        Kind::LowerRoman
    } else if scheme.starts_with("romanUc") {
        Kind::UpperRoman
    } else {
        Kind::Decimal
    };
    let form = if scheme.ends_with("ParenBoth") {
        "(%)"
    } else if scheme.ends_with("ParenR") {
        "%)"
    } else if scheme.ends_with("Plain") {
        "%"
    } else if scheme.ends_with("Minus") {
        "% -"
    } else {
        "%."
    };
    crate::web_page::numbered(kind, form, start)
}

/// A paragraph's runs as HTML: their text escaped, a line break as br, bold, italic and underline, raised and lowered
/// text, the signs of a font of signs, and a link to a web address.
fn runs(p: &Paragraph) -> String {
    let mut out = String::new();
    for run in &p.runs {
        if run.kind == RunKind::Break {
            out.push_str("<br/>");
            continue;
        }
        if let RunKind::Math { omml } = &run.kind {
            let math = crate::docx::read_xml(omml).ok().map(|e| {
                let mut found = Vec::new();
                e.find_all(&|e| e.name == "m:oMath", &mut found);
                let all = if e.name == "m:oMath" { vec![&e] } else { found };
                all.into_iter().filter_map(|m| crate::mathml::latex(&crate::mathml::from_word(m)).ok()).map(|l| formula(&l)).collect::<String>()
            });
            if let Some(math) = math.filter(|m| !m.is_empty()) {
                out.push_str(&math);
                continue;
            }
        }
        if run.text.is_empty() {
            continue;
        }
        let props = &run.props;
        let mut open = Vec::new();
        if let Some(Action::Url { url }) = props.link.as_ref().map(|l| &l.action) {
            open.push(("a", format!(" href=\"{}\"", escape(url))));
        }
        if props.bold == Some(true) {
            open.push(("b", String::new()));
        }
        if props.italic == Some(true) {
            open.push(("i", String::new()));
        }
        if props.underline.as_deref().is_some_and(|u| u != "none") {
            open.push(("u", String::new()));
        }
        match props.baseline {
            Some(b) if b > 0.0 => open.push(("sup", String::new())),
            Some(b) if b < 0.0 => open.push(("sub", String::new())),
            _ => {}
        }
        let sign = props.font_sym.iter().chain(&props.font).find_map(|f| crate::sign_fonts::text(f, &run.text));
        for (tag, attrs) in &open {
            let _ = write!(out, "<{tag}{attrs}>");
        }
        out.push_str(&escape(sign.as_deref().unwrap_or(&run.text)));
        for (tag, _) in open.iter().rev() {
            let _ = write!(out, "</{tag}>");
        }
    }
    out
}

/// A formula as the page reader takes it.
fn formula(latex: &str) -> String {
    format!("<math alttext=\"{}\"></math>", escape(latex))
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Vertical tab: PowerPoint's line break inside a paragraph in some files.
            '\u{b}' => out.push_str("<br/>"),
            c if c.is_control() && c != '\t' && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.pptx")).expect("sample.pptx")
    }

    /// The sample deck: a title slide, a slide of bullets (one level further in, a link in bold) with speaker notes,
    /// a slide with a table, a picture with alt text and a numbered text box, and a hidden slide.
    #[test]
    fn a_presentation_reads_as_html() {
        let bytes = sample();
        assert!(is_pptx(&bytes));
        let html = read(&bytes, true).expect("read");
        let expected = "<html><body>
<bc:pageNumStart>1</bc:pageNumStart>
<h1>Fire Safety</h1>
<p>Staff training, 2026</p>
<bc:pageNumStart>2</bc:pageNumStart>
<h2>Before you leave</h2>
<ul><li>Close the doors
<ul><li>Windows too</li></ul></li>
<li>Use the stairs, as the <a href=\"https://example.org/plan\"><b>plan</b></a> shows</li></ul>
<blockquote>
<p>Remind everyone about the lifts.</p>
</blockquote>
<bc:pageNumStart>3</bc:pageNumStart>
<h2>Exits</h2>
<table>
<tr><td>Floor</td><td>Exit</td></tr>
<tr><td>1</td><td>North</td></tr>
</table>
<p>Map of the exits</p>
<ol><li>Walk</li>
<li>Do not run</li></ol>
<bc:pageNumStart>4</bc:pageNumStart>
<h2>Spare slide</h2>
</body></html>
";
        assert_eq!(html, expected);
        // Without the notes.
        let html = read(&bytes, false).expect("read");
        assert!(!html.contains("lifts"), "{html}");
    }

    #[test]
    fn raised_text_and_signs_of_a_font_of_signs() {
        let run = |text: &str, baseline, sym: Option<&str>| {
            let mut r = craft_pptx::text::Run { text: text.into(), kind: RunKind::Text, props: Default::default() };
            (r.props.baseline, r.props.font_sym) = (baseline, sym.map(Into::into));
            r
        };
        let p = Paragraph { runs: vec![run("x", None, None), run("2", Some(0.3), None), run("\u{f0b4}", None, Some("Symbol")), run("1", Some(-0.25), None)], ..Default::default() };
        assert_eq!(runs(&p), "x<sup>2</sup>×<sub>1</sub>");
    }

    #[test]
    fn list_levels_nest_and_close() {
        let mut out = String::new();
        let deck = Presentation::default();
        let mut w = Writer { out: &mut out, deck: &deck, master: None, layout: None };
        let items: Vec<(u8, String)> = [(0, "a"), (2, "b"), (1, "c"), (0, "d")].into_iter().map(|(l, t)| (l, t.to_string())).collect();
        w.items(&items, &["ul", "ul", "ol start=\"3\"", "ul"].map(String::from));
        assert_eq!(out, "<ul><li>a\n<ul><li>b</li></ul>\n<ol start=\"3\"><li>c</li></ol></li>\n<li>d</li></ul>\n");
    }

    #[test]
    fn numbering_schemes() {
        assert_eq!(counted("arabicPeriod", 1), "ol");
        assert_eq!(counted("alphaLcParenBoth", 3), "ol type=\"a\" bc:form=\"(%)\" start=\"3\"");
        assert_eq!(counted("romanUcParenR", 1), "ol type=\"I\" bc:form=\"%)\"");
        assert_eq!(counted("circleNumDbPlain", 2), "ol bc:form=\"%\" start=\"2\"");
    }

    #[test]
    fn formulas_stay_formulas() {
        let omml = r#"<m:oMath xmlns:m="m"><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath>"#;
        let run = |omml: &str| craft_pptx::text::Run { text: "a/b".into(), kind: RunKind::Math { omml: omml.into() }, props: Default::default() };
        let got = runs(&Paragraph { runs: vec![run(omml), run("<broken")], ..Default::default() });
        assert_eq!(got, "<math alttext=\"\\frac{a}{b}\"></math>a/b");
    }

    #[test]
    fn text_is_escaped() {
        assert_eq!(escape("a < b & \"c\"\u{b}d\u{1}"), "a &lt; b &amp; &quot;c&quot;<br/>d");
    }

    #[test]
    fn not_a_presentation() {
        assert!(!is_pptx(b"PK\x03\x04word/document.xml"));
        assert!(read(b"PK\x03\x04ppt/presentation.xml", false).is_err());
    }
}
