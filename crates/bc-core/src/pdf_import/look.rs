//! What the look of a PDF's text says: bold, italic and underlined words, headings by their larger letters, leader
//! dots, and where a page's running head and foot end (Global, PDF Importer: the Fonts, Headers and Footers pages and
//! Fix Leader Dots). The original keeps these settings and does nothing with them; the rules here are BrailleCraft's.

use std::collections::HashMap;

use super::layout::{Char, Layout, LineItem, Rect};
use super::PdfOptions;
use crate::doctext::{CLOSE, OPEN};

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDERLINE: u8 = 4;
const STYLES: [(u8, char); 3] = [(BOLD, 'b'), (ITALIC, 'i'), (UNDERLINE, 'u')];

/// A running head or foot beside its height.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Band {
    /// The height is the most it may be: it ends at the first gap, and there is none where the text runs on past it.
    pub shorter: bool,
    /// The head ends after (the foot begins with) the first line in it that has one of these texts, in any case.
    pub triggers: Vec<String>,
    /// A page where no text matches has none.
    pub required: bool,
}

/// Whether a character is of a writing with no spaces between words: Chinese, Japanese and their punctuation.
pub fn no_spaces(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{312f}' | '\u{31a0}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}

fn letters(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Marks the characters that stand on a drawn line as underlined. A line counts when it is as long as the text on it:
/// the border of a table's cell goes on past its text.
pub fn underline(chars: &mut [Char], rules: &[Rect]) {
    for r in rules {
        let y = (r.y0 + r.y1) / 2.0;
        let on: Vec<usize> = (0..chars.len())
            .filter(|&i| {
                let (c, h) = (chars[i].rect, chars[i].rect.height());
                let middle = (c.x0 + c.x1) / 2.0;
                !chars[i].vertical && middle > r.x0 && middle < r.x1 && y > c.y0 - 0.05 * h && y < c.y0 + 0.25 * h
            })
            .collect();
        let Some(all) = on.iter().map(|&i| chars[i].rect).reduce(|a, b| a.union(&b)) else { continue };
        let room = 0.6 * all.height();
        if (all.x0 - r.x0).abs() < room && (all.x1 - r.x1).abs() < room {
            for i in on {
                chars[i].style |= UNDERLINE;
            }
        }
    }
}

/// The styles to keep: those the options ask for, without one that more than half of the letters carry (a document
/// set in a bold face emphasises nothing with it).
pub fn kept_styles<'a>(opts: &PdfOptions, chars: impl Iterator<Item = &'a Char>) -> u8 {
    let mut all = 0;
    let mut of = [0usize; 3];
    for c in chars {
        let n = letters(&c.text);
        all += n;
        for (k, (bit, _)) in STYLES.iter().enumerate() {
            if c.style & bit != 0 {
                of[k] += n;
            }
        }
    }
    let wanted = [opts.retain_bold, opts.retain_italic, opts.retain_underline];
    (0..3).filter(|&k| wanted[k] && of[k] * 2 <= all).map(|k| STYLES[k].0).sum()
}

/// Text with its styles as emphasis codes, which begin and end at words: spaces between two styles stand outside both.
#[derive(Default)]
pub struct Styled {
    pub out: String,
    open: u8,
    spaces: String,
}

impl Styled {
    pub fn push(&mut self, text: &str, style: u8) {
        if text.chars().all(char::is_whitespace) {
            self.spaces.push_str(text);
            return;
        }
        if style != self.open {
            self.close();
            self.spaces_out();
            for (bit, name) in STYLES {
                if style & bit != 0 {
                    self.out.push_str(&format!("{OPEN}fts~{name}{CLOSE}"));
                }
            }
            self.open = style;
        }
        self.spaces_out();
        self.out.push_str(text);
    }

    /// The white space since the last word, to be changed before it is written.
    pub fn tail(&mut self) -> &mut String {
        &mut self.spaces
    }

    fn spaces_out(&mut self) {
        self.out.push_str(&std::mem::take(&mut self.spaces));
    }

    fn close(&mut self) {
        for (bit, name) in STYLES.iter().rev() {
            if self.open & bit != 0 {
                self.out.push_str(&format!("{OPEN}fte~{name}{CLOSE}"));
            }
        }
        self.open = 0;
    }

    pub fn finish(mut self) -> String {
        self.close();
        self.spaces_out();
        self.out
    }
}

/// The sizes of the headings of a document, the largest first: more than a seventh larger than the size most of its
/// letters have.
pub struct Headings {
    body: f64,
    sizes: Vec<f64>,
}

impl Headings {
    pub fn none() -> Headings {
        Headings { body: f64::INFINITY, sizes: Vec::new() }
    }

    pub fn of(layouts: &[&Layout]) -> Headings {
        let mut count: HashMap<i64, usize> = HashMap::new();
        for c in layouts.iter().flat_map(|l| &l.chars) {
            *count.entry((c.size * 2.0).round() as i64).or_default() += letters(&c.text);
        }
        let Some((&body, _)) = count.iter().filter(|(k, n)| **k > 0 && **n > 0).max_by_key(|(k, n)| (**n, -**k)) else { return Headings::none() };
        let mut h = Headings { body: body as f64 / 2.0, sizes: Vec::new() };
        let mut sizes: Vec<f64> = layouts.iter().flat_map(|l| (0..l.lines.len()).filter_map(|i| h.size(l, i))).collect();
        sizes.sort_by(|a, b| b.total_cmp(a));
        // Sizes close to each other are one level.
        sizes.dedup_by(|small, large| *small > *large * 0.93);
        h.sizes = sizes;
        h
    }

    /// The size of a line that looks like a heading: every letter larger than the text's, two of them at least.
    fn size(&self, l: &Layout, line: usize) -> Option<f64> {
        let mut size = f64::INFINITY;
        let (mut n, mut word) = (0, false);
        for item in &l.lines[line].items {
            let LineItem::Char(i) = item else { continue };
            let c = &l.chars[*i];
            let k = letters(&c.text);
            if k > 0 {
                n += k;
                word |= c.text.chars().any(char::is_alphabetic);
                size = size.min(c.size);
            }
        }
        (n >= 2 && word && size > self.body * 1.15).then_some(size)
    }

    /// The level of a line's heading, 1 to 3, or 0 for text.
    pub fn level(&self, l: &Layout, line: usize) -> usize {
        let Some(size) = self.size(l, line) else { return 0 };
        1 + self.sizes.iter().rposition(|s| size <= *s * 1.0001).unwrap_or(0).min(2)
    }
}

/// The part of a page a running head (`top`) or foot takes, `height` high at most.
pub fn band(layout: &Layout, page: Rect, height: f64, top: bool, b: &Band) -> Rect {
    let of = |h: f64| if top { Rect::new(page.x0, page.y1 - h, page.x1, page.y1) } else { Rect::new(page.x0, page.y0, page.x1, page.y0 + h) };
    let whole = of(height);
    if height <= 0.0 || (!b.shorter && b.triggers.is_empty()) {
        return whole;
    }
    // The lines from the page's edge inwards, each by how far its near and its far side are from that edge.
    let depth = |r: &Rect| if top { (page.y1 - r.y1, page.y1 - r.y0) } else { (r.y0 - page.y0, r.y1 - page.y0) };
    let mut lines: Vec<(f64, f64, usize)> = (0..layout.lines.len())
        .filter(|&i| !layout.line_text(i).trim().is_empty())
        .map(|i| (depth(&layout.lines[i].rect).0, depth(&layout.lines[i].rect).1, i))
        .collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let triggers: Vec<String> = b.triggers.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
    let matched: Vec<&(f64, f64, usize)> = lines
        .iter()
        .filter(|(near, _, i)| {
            let text = layout.line_text(*i).to_lowercase();
            *near <= height && triggers.iter().any(|t| text.contains(t))
        })
        .collect();
    // A band ends in the middle of its last line, so that it touches no line after it.
    let middle = |l: &(f64, f64, usize)| (l.0 + l.1) / 2.0;
    // The head's first match from the top; the foot's match farthest from the bottom.
    let end = if top { matched.first() } else { matched.last() };
    if let Some(l) = end {
        return of(middle(l));
    }
    if !triggers.is_empty() && b.required {
        return of(0.0);
    }
    if !b.shorter {
        return whole;
    }
    let mut last: Option<&(f64, f64, usize)> = None;
    let mut far = 0.0f64;
    for l in &lines {
        if last.is_some() && l.0 - far > 0.8 * (l.1 - l.0) {
            break;
        }
        if l.0 > height {
            // The text goes on without a gap, or begins below the band.
            return of(0.0);
        }
        far = far.max(l.1);
        last = Some(l);
    }
    last.map_or(of(0.0), |l| of(middle(l)))
}

/// A row of leader dots with the short text it leads to, a page number or an amount: where it begins and ends in `c`,
/// the spaces around it with it.
fn leader_at(c: &[char], from: usize) -> Option<(usize, usize)> {
    let mut i = from;
    while i < c.len() {
        if !matches!(c[i], '.' | '…' | '·') {
            i += 1;
            continue;
        }
        let (mut j, mut dots, mut end) = (i, 0, i);
        while j < c.len() && matches!(c[j], '.' | '…' | '·' | ' ' | '\u{a0}') {
            if !matches!(c[j], ' ' | '\u{a0}') {
                dots += if c[j] == '…' { 3 } else { 1 };
            }
            j += 1;
            end = j;
        }
        let mut start = i;
        while start > 0 && matches!(c[start - 1], ' ' | '\u{a0}') {
            start -= 1;
        }
        // Words before it: not the beginning of a line, or of a paragraph after its codes (emphasis codes aside).
        let emphasis = |close: usize| c[..close].iter().rposition(|&x| x == OPEN).is_some_and(|o| c.get(o + 1) == Some(&'f') && c.get(o + 2) == Some(&'t'));
        if dots >= 4 && start > 0 && c[start - 1] != '\n' && (c[start - 1] != CLOSE || emphasis(start - 1)) {
            // What it leads to: the rest of the line, at most twelve characters, emphasis codes left out.
            let (mut k, mut n) = (end, 0);
            while k < c.len() && c[k] != '\n' {
                if c[k] == OPEN {
                    if c.get(k + 1) != Some(&'f') || c.get(k + 2) != Some(&'t') {
                        break;
                    }
                    while k < c.len() && c[k] != CLOSE {
                        k += 1;
                    }
                } else if !c[k].is_whitespace() {
                    n += 1;
                }
                k += 1;
            }
            if (1..=12).contains(&n) {
                return Some((start, end));
            }
        }
        i = end;
    }
    None
}

/// Joins what a table of contents has at one height and the layout analysis parts: an entry, its row of dots and the
/// page number they lead to, and the page numbers under or over that one whose entries have no dots.
pub fn join_leaders(l: &mut Layout) {
    let texts: Vec<String> = (0..l.lines.len()).map(|i| l.line_text(i)).collect();
    let dots = |t: &str| t.chars().all(|c| matches!(c, '.' | '…' | '·') || c.is_whitespace()) && t.chars().filter(|c| !c.is_whitespace()).count() >= 4;
    let short = |t: &str| (1..=12).contains(&t.trim().chars().count()) && !dots(t);
    let number = |t: &str| {
        let t = t.trim();
        !t.is_empty() && (t.chars().all(|c| c.is_ascii_digit()) || t.chars().all(|c| "ivxlcdmIVXLCDM".contains(c)))
    };
    let mut gone = vec![false; l.lines.len()];
    // The line nearest to one side of another at its height.
    let beside = |l: &Layout, gone: &[bool], of: usize, right: bool| {
        let r = l.lines[of].rect;
        let away = |o: &Rect| if right { o.x0 - r.x1 } else { r.x0 - o.x1 };
        (0..l.lines.len())
            .filter(|&i| i != of && !gone[i] && !l.lines[i].vertical && !texts[i].trim().is_empty())
            .filter(|&i| l.lines[i].rect.voverlap(&r) > 0.5 * r.height().min(l.lines[i].rect.height()) && away(&l.lines[i].rect) > -1.0)
            .min_by(|&a, &b| away(&l.lines[a].rect).total_cmp(&away(&l.lines[b].rect)))
    };
    // One line put behind another, with `between` in place of the first one's end.
    let join = |l: &mut Layout, gone: &mut [bool], to: usize, from: usize, between: &'static str| {
        while matches!(l.lines[to].items.last(), Some(LineItem::Anno(_))) {
            l.lines[to].items.pop();
        }
        let items = l.lines[from].items.clone();
        l.lines[to].items.push(LineItem::Anno(between));
        l.lines[to].items.extend(items);
        l.lines[to].rect = l.lines[to].rect.union(&l.lines[from].rect);
        gone[from] = true;
    };
    let mut edges: Vec<f64> = Vec::new();
    for d in (0..texts.len()).filter(|&i| dots(&texts[i])) {
        let (Some(entry), Some(page)) = (beside(l, &gone, d, false), beside(l, &gone, d, true)) else { continue };
        if short(&texts[page]) && !dots(&texts[entry]) {
            edges.push(l.lines[page].rect.x1);
            join(l, &mut gone, entry, d, " ");
            join(l, &mut gone, entry, page, " ");
        }
    }
    // An entry and its dots in one line, the number apart.
    for i in 0..texts.len() {
        let end = texts[i].trim_end();
        let run: String = end.chars().rev().take_while(|c| matches!(c, '.' | '…' | '·' | ' ')).collect();
        if gone[i] || dots(&texts[i]) || !dots(&run) {
            continue;
        }
        if let Some(page) = beside(l, &gone, i, true).filter(|&p| short(&texts[p])) {
            edges.push(l.lines[page].rect.x1);
            join(l, &mut gone, i, page, " ");
        }
    }
    for i in 0..texts.len() {
        edges.extend((!gone[i] && has_leader(&texts[i])).then_some(l.lines[i].rect.x1));
    }
    for p in 0..texts.len() {
        if gone[p] || !number(&texts[p]) || !edges.iter().any(|e| (e - l.lines[p].rect.x1).abs() < 2.0) {
            continue;
        }
        if let Some(entry) = beside(l, &gone, p, false) {
            join(l, &mut gone, entry, p, " .... ");
        }
    }
    for b in &mut l.boxes {
        b.lines.retain(|&i| !gone[i]);
    }
}

/// Whether a line has leader dots, which make it a line of its own.
pub fn has_leader(line: &str) -> bool {
    leader_at(&line.trim_end().chars().collect::<Vec<_>>(), 0).is_some()
}

/// Leader dots as the code for text at the right margin with guide dots to it, as Word's leader tabs come in.
pub fn fix_leaders(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some((start, end)) = leader_at(&c, at) {
        out.extend(&c[at..start]);
        out.push_str(&format!("{OPEN}fr;p~\".{CLOSE}"));
        at = end;
    }
    out.extend(&c[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::super::layout;
    use super::*;

    #[test]
    fn leader_dots_become_a_code_and_other_dots_stay() {
        let code = "\u{1c}fr;p~\".\u{1f}";
        assert_eq!(fix_leaders("Chapter One ........ 12\u{1c}l\u{1f}Two . . . . . iv\n"), format!("Chapter One{code}12\u{1c}l\u{1f}Two{code}iv\n"));
        assert_eq!(fix_leaders("Tea……\u{1c}fts~b\u{1f}$1.50\u{1c}fte~b\u{1f}"), format!("Tea{code}\u{1c}fts~b\u{1f}$1.50\u{1c}fte~b\u{1f}"));
        for same in ["Wait... what", "Name ............", "He went on ..... and on for a long time\n", "........ 12", "1.2.3.4"] {
            assert_eq!(fix_leaders(same), same);
        }
        assert!(has_leader("One ..... 5\n") && !has_leader("One. 5\n"));
    }

    #[test]
    fn emphasis_goes_by_words() {
        let mut s = Styled::default();
        for (t, k) in [("a", 0), (" ", BOLD), ("b", BOLD), (" ", 0), ("c", BOLD), (" ", BOLD), ("d", BOLD | ITALIC), (" ", 0), ("e", 0)] {
            s.push(t, k);
        }
        let shown = s.finish().replace(OPEN, "[").replace(CLOSE, "]");
        assert_eq!(shown, "a [fts~b]b c[fte~b] [fts~b][fts~i]d[fte~i][fte~b] e");
    }

    /// A contents page as LaTeX sets it: a chapter with its number at the edge, sections with dots, and the page's own
    /// number below, which stays by itself.
    #[test]
    fn the_parts_of_a_contents_line_are_joined() {
        let at = |x: f64, y: f64, s: &str| s.chars().enumerate().map(|(i, c)| Char::plain(Rect::new(x + 6.0 * i as f64, y, x + 6.0 * (i + 1) as f64, y + 10.0), c)).collect::<Vec<_>>();
        let chars = [at(72.0, 700.0, "One"), at(500.0, 700.0, "1"), at(84.0, 680.0, "Part"), at(150.0, 680.0, "........"), at(500.0, 680.0, "2"), at(300.0, 40.0, "9")].concat();
        let mut l = layout::analyze(&Default::default(), PAGE, chars);
        join_leaders(&mut l);
        let left: Vec<String> = l.boxes.iter().flat_map(|b| &b.lines).map(|&i| fix_leaders(&l.line_text(i))).collect();
        let code = "\u{1c}fr;p~\".\u{1f}";
        assert!(left.contains(&format!("One{code}1\n")) && left.contains(&format!("Part{code}2\n")) && left.contains(&"9\n".to_string()) && left.len() == 3, "{left:?}");
    }

    fn page(lines: &[(f64, &str)]) -> Layout {
        let chars = lines
            .iter()
            .flat_map(|&(y, s)| s.chars().enumerate().map(move |(i, c)| Char::plain(Rect::new(72.0 + 6.0 * i as f64, y, 78.0 + 6.0 * i as f64, y + 10.0), c)))
            .collect();
        layout::analyze(&Default::default(), PAGE, chars)
    }
    const PAGE: Rect = Rect::new(0.0, 0.0, 612.0, 792.0);

    #[test]
    fn a_head_ends_at_its_text_or_at_the_first_gap() {
        let l = page(&[(760.0, "Report 2026"), (748.0, "Chapter 1"), (700.0, "Text begins"), (688.0, "and goes on"), (30.0, "Page 4")]);
        let inside = |b: Rect| (0..l.lines.len()).filter(|&i| l.lines[i].rect.is_voverlap(&b)).count();
        let head = |b: &Band| inside(band(&l, PAGE, 92.0, true, b));
        assert_eq!(head(&Band::default()), 3);
        assert_eq!(head(&Band { shorter: true, ..Default::default() }), 2);
        assert_eq!(head(&Band { triggers: vec!["report".into()], ..Default::default() }), 1);
        assert_eq!(head(&Band { triggers: vec!["other".into()], ..Default::default() }), 3);
        assert_eq!(head(&Band { triggers: vec!["other".into()], required: true, ..Default::default() }), 0);
        assert_eq!(inside(band(&l, PAGE, 72.0, false, &Band { triggers: vec!["PAGE".into()], required: true, ..Default::default() })), 1);
        // Text that goes on past the head without a gap is not cut.
        let l = page(&[(760.0, "one"), (748.0, "two"), (736.0, "three"), (724.0, "four")]);
        assert_eq!(band(&l, PAGE, 40.0, true, &Band { shorter: true, ..Default::default() }).height(), 0.0);
    }

    #[test]
    fn a_line_under_words_is_an_underline_and_a_cell_s_border_is_not() {
        let mut l = page(&[(700.0, "ab cd")]).chars;
        underline(&mut l, &[Rect::new(72.0, 701.0, 84.0, 701.5)]);
        assert_eq!(l.iter().map(|c| c.style).collect::<Vec<_>>(), [4, 4, 0, 0, 0]);
        let mut l = page(&[(700.0, "ab")]).chars;
        underline(&mut l, &[Rect::new(66.0, 701.0, 200.0, 701.5)]);
        assert!(l.iter().all(|c| c.style == 0));
    }
}
