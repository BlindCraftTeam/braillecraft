//! The structure of a document for a tagged PDF (plan line D16, spec D16-tagged-pdf-latex.md): a tree of headings,
//! paragraphs, lists, tables and pictures read from the document's codes, and for each document place the element it
//! belongs to. The pages' cells know their places (format::Sources), so a printed line is tagged by looking them up.

use crate::doctext::Shown;

/// What an element is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    Root,
    /// Heading 1 to 6.
    Heading(u8),
    Paragraph,
    Quote,
    List,
    Item,
    Table,
    Row,
    HeaderCell,
    Cell,
    /// A picture and its description.
    Figure(String),
    /// Mathematics (between [ts] and [te], or in the math style), and the signs it is shown with.
    Formula(String),
}

#[derive(Debug, Clone)]
pub struct Element {
    pub role: Role,
    pub children: Vec<usize>,
    /// The element's own text; kept for headings, whose text names their bookmark.
    pub title: String,
}

/// The element tree (element 0 is the root) and the element of each document place.
#[derive(Debug, Clone, Default)]
pub struct Structure {
    pub elements: Vec<Element>,
    at: Vec<u32>,
    /// Whether the word of the character at a place ends with it.
    ends: Vec<bool>,
}

const NONE: u32 = u32::MAX;

impl Structure {
    /// The element of a document place; None for one read in no element (a running head or foot).
    pub fn element(&self, place: usize) -> Option<usize> {
        self.at.get(place).filter(|&&e| e != NONE).map(|&e| e as usize)
    }

    /// Whether a word ends with the character at `place` (a space, a code or the end of the text comes after it).
    pub fn ends_word(&self, place: usize) -> bool {
        self.ends.get(place).copied().unwrap_or(true)
    }

    pub fn of(doc: &Shown) -> Structure {
        let chars: Vec<char> = doc.text.chars().collect();
        let mut b = Builder {
            s: Structure { elements: vec![Element { role: Role::Root, children: Vec::new(), title: String::new() }], at: vec![NONE; chars.len()], ends: vec![true; chars.len()] },
            open: vec![Open { element: 0, name: String::new(), level: 0 }],
            outside: false,
            headings: Vec::new(),
        };
        let mut tables = crate::format::table_regions(doc).into_iter().peekable();
        let mut codes = doc.codes.iter().peekable();
        let mut i = 0;
        while i < chars.len() {
            if let Some(t) = tables.next_if(|t| t.start <= i) {
                if t.start == i && t.end > i && !t.rows.is_empty() {
                    b.table(&chars, &t);
                    i = t.end.min(chars.len());
                    while codes.next_if(|c| c.0 < i).is_some() {}
                    continue;
                }
            }
            if let Some(&(start, end)) = codes.next_if(|c| c.0 == i) {
                let end = end.clamp(start + 1, chars.len());
                let code: String = chars[(start + 1).min(end)..(end - 1).max(start + 1).min(end)].iter().collect();
                b.code(&code, start);
                // The place a sign of mathematics is shown at (a fraction's line, a root's sign) is read as text.
                if crate::format::math::is_sign(&code.to_lowercase()) {
                    b.text(start);
                    if let Some(&mut (_, _, ref mut last, ref mut signs)) = b.heading() {
                        (*last, *signs) = (end, true);
                    }
                }
                i = end;
                continue;
            }
            b.character(&chars, i);
            i += 1;
        }
        b.s.formulas(doc, &chars);
        let mut in_code = vec![false; chars.len()];
        for &(start, end) in &doc.codes {
            in_code[start.min(chars.len())..end.min(chars.len())].fill(true);
        }
        for i in 1..chars.len() {
            b.s.ends[i - 1] = chars[i].is_whitespace() || in_code[i];
        }
        // A heading with mathematics in it is named with the signs it is shown with.
        for &(e, start, end, _) in b.headings.iter().filter(|h| h.3) {
            b.s.elements[e].title = signs(doc, start, end);
        }
        b.s
    }

    /// Mathematics becomes an element in the paragraph, heading, item or cell it stands in.
    fn formulas(&mut self, doc: &Shown, chars: &[char]) {
        let mut from = None;
        let mut depth = 0usize;
        for &(start, end) in &doc.codes {
            let code: String = chars.get(start + 1..end.saturating_sub(1)).unwrap_or_default().iter().collect::<String>().to_lowercase();
            if code == "ts" || code == "es~math" {
                depth += 1;
                from.get_or_insert(end);
            } else if (code == "te" || code == "ee~math") && depth > 0 {
                depth -= 1;
                if let Some(from) = from.take_if(|_| depth == 0) {
                    self.formula(doc, chars, from, start);
                }
            }
        }
    }

    /// The mathematics from place `from` to `to`: one element for each it stands in.
    fn formula(&mut self, doc: &Shown, chars: &[char], from: usize, to: usize) {
        let mut at = from;
        while at < to {
            let within = self.at[at];
            let mut end = at + 1;
            // The last place of it, spaces and codes with no element looked over.
            let mut last = at;
            while end < to && (self.at[end] == within || self.at[end] == NONE) {
                if self.at[end] == within {
                    last = end;
                }
                end += 1;
            }
            let is_text = within != NONE && !matches!(self.elements[within as usize].role, Role::Figure(_));
            if is_text && !chars[at..=last].iter().all(|c| c.is_whitespace()) {
                let shown = signs(doc, at, end);
                let words: Vec<&str> = shown.split_whitespace().collect();
                if !words.is_empty() {
                    let n = self.elements.len();
                    self.elements.push(Element { role: Role::Formula(words.join(" ")), children: Vec::new(), title: String::new() });
                    self.elements[within as usize].children.push(n);
                    for place in self.at[at..=last].iter_mut().filter(|p| **p == within) {
                        *place = n as u32;
                    }
                }
            }
            at = end;
        }
    }
}

/// The text from place `start` to `end` with the signs its mathematics is shown with, its codes left out.
fn signs(doc: &Shown, start: usize, end: usize) -> String {
    let shown = crate::format::math::written(&doc.slice(start, end));
    let in_code = |p: usize| shown.codes.iter().any(|c| c.0 <= p && p < c.1);
    // The hyphen no line ends at is a hyphen to a reader: braille mathematics is full of them.
    shown.text.chars().enumerate().filter(|&(p, _)| !in_code(p)).map(|(_, c)| if c == '\u{2011}' { '-' } else { c }).collect()
}

/// An element still open: the style that opened it (empty for one opened here with no style of its own) and, for a
/// list or item, its level.
struct Open {
    element: usize,
    name: String,
    level: usize,
}

struct Builder {
    s: Structure,
    open: Vec<Open>,
    /// Inside a running head or foot.
    outside: bool,
    /// The headings: each element, the places its text starts and ends at, and whether mathematics is in it.
    headings: Vec<(usize, usize, usize, bool)>,
}

impl Builder {
    fn role(&self) -> &Role {
        &self.s.elements[self.open.last().map_or(0, |o| o.element)].role
    }

    fn add(&mut self, role: Role) -> usize {
        let n = self.s.elements.len();
        let parent = self.open.last().map_or(0, |o| o.element);
        self.s.elements.push(Element { role, children: Vec::new(), title: String::new() });
        self.s.elements[parent].children.push(n);
        n
    }

    fn start(&mut self, role: Role, name: &str, level: usize) {
        let element = self.add(role);
        self.open.push(Open { element, name: name.to_string(), level });
    }

    fn end(&mut self) {
        if self.open.len() > 1 {
            self.open.pop();
        }
    }

    /// Ends the paragraph or heading that text went into: what comes next is a block of its own.
    fn end_paragraph(&mut self) {
        while matches!(self.role(), Role::Paragraph | Role::Heading(_)) {
            self.end();
        }
    }

    /// Makes the innermost open element one that may hold a block (a cell in a table, an item in a list).
    fn hold_block(&mut self) {
        match self.role() {
            Role::Table => {
                self.start(Role::Row, "", 0);
                self.start(Role::Cell, "", 0);
            }
            Role::Row => self.start(Role::Cell, "", 0),
            Role::List => {
                let level = self.open.last().map_or(1, |o| o.level).max(1);
                self.start(Role::Item, "", level);
            }
            _ => {}
        }
    }

    /// Text at place `i`: it goes in the innermost element, or a paragraph begun for it.
    fn text(&mut self, i: usize) {
        if self.outside {
            return;
        }
        self.hold_block();
        if matches!(self.role(), Role::Root | Role::Quote) {
            self.start(Role::Paragraph, "", 0);
        }
        self.s.at[i] = self.open.last().map_or(NONE, |o| o.element as u32);
        let element = self.open.last().map_or(0, |o| o.element);
        let is_heading = matches!(self.role(), Role::Heading(_));
        if let Some(h) = self.heading() {
            h.2 = i + 1;
        } else if is_heading {
            self.headings.push((element, i, i + 1, false));
        }
    }

    /// The heading text now goes in.
    fn heading(&mut self) -> Option<&mut (usize, usize, usize, bool)> {
        let element = self.open.last()?.element;
        self.headings.last_mut().filter(|h| h.0 == element)
    }

    fn character(&mut self, chars: &[char], i: usize) {
        if self.outside {
            return;
        }
        if chars[i].is_whitespace() {
            self.s.at[i] = self.open.last().map_or(NONE, |o| o.element as u32);
        } else {
            self.text(i);
        }
        for o in &self.open {
            let e = &mut self.s.elements[o.element];
            if matches!(e.role, Role::Heading(_)) {
                e.title.push(chars[i]);
            }
        }
    }

    fn code(&mut self, code: &str, place: usize) {
        let lower = code.to_lowercase();
        if let Some(name) = lower.strip_prefix("es~") {
            self.style(name);
        } else if let Some(name) = lower.strip_prefix("ee~") {
            if let Some(k) = self.open.iter().rposition(|o| o.name == name).filter(|&k| k > 0) {
                self.open.truncate(k);
            } else {
                self.end_unnamed();
            }
        } else if let Some(rest) = lower.strip_prefix("hl").filter(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
            let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
            self.item(rest[..digits].parse().unwrap_or(1).max(1));
            // A level code may hold the style of its item: [hl1[es~para.]].
            if let Some(inner) = rest[digits..].strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
                self.code(inner, place);
            }
        } else if lower.starts_with("gd~") || lower.starts_with("lg~") {
            let Some(picture) = crate::picture::Picture::parse(code) else { return };
            let text = match &picture {
                crate::picture::Picture::Dots(p) if !p.alt.trim().is_empty() => p.alt.trim().to_string(),
                crate::picture::Picture::Dots(_) => "Tactile picture".to_string(),
                crate::picture::Picture::Letters(rows) => rows.join(" "),
            };
            self.end_paragraph();
            self.hold_block();
            let e = self.add(Role::Figure(text));
            self.s.at[place] = e as u32;
        } else {
            let name = lower.trim_end_matches(|c: char| c.is_ascii_digit() || c == ':' || c == '-');
            match name {
                "tls" | "rfs" => self.outside = true,
                "tle" | "rfe" => self.outside = false,
                "p" | "pg" | "hds" | "hde" => self.end_unnamed(),
                _ => {}
            }
        }
    }

    /// Ends what was opened with no style of its own: a paragraph, and the lists of level codes outside a list style.
    fn end_unnamed(&mut self) {
        while self.open.last().is_some_and(|o| o.name.is_empty()) && *self.role() == Role::Paragraph {
            self.end();
        }
        let listed = self.open.iter().any(|o| !o.name.is_empty() && self.s.elements[o.element].role == Role::List);
        while !listed && self.open.len() > 1 && self.open.last().is_some_and(|o| o.name.is_empty()) && matches!(self.role(), Role::List | Role::Item) {
            self.end();
        }
    }

    fn style(&mut self, name: &str) {
        let plain = name.trim_end_matches('.');
        let role = match plain {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Role::Heading(plain.as_bytes()[1] - b'0'),
            "list" | "ul" | "ol" | "outline" => Role::List,
            "li" => Role::Item,
            "table" => Role::Table,
            "tr" => Role::Row,
            "th" => Role::HeaderCell,
            "td" => Role::Cell,
            "blockquote" => Role::Quote,
            "p" | "pre" | "caption" => Role::Paragraph,
            _ if name.ends_with('.') => Role::Paragraph,
            // Looked through: a style of the running text, or one that holds the whole document.
            _ => return,
        };
        self.end_paragraph();
        match role {
            Role::Row if *self.role() != Role::Table => return,
            Role::Row => {}
            Role::Cell | Role::HeaderCell => match self.role() {
                Role::Table => self.start(Role::Row, "", 0),
                Role::Row => {}
                _ => return,
            },
            Role::Item if *self.role() != Role::List => self.start(Role::List, "", 0),
            Role::Item => {}
            _ => self.hold_block(),
        }
        self.start(role, name, 0);
    }

    /// [hlN]: an item at level N, in the list of that level, which is opened inside the item before it when it is
    /// deeper.
    fn item(&mut self, level: usize) {
        self.end_paragraph();
        loop {
            let Some(o) = self.open.last() else { return };
            let own = o.name.is_empty();
            match self.role() {
                Role::Item if o.level >= level && own => self.end(),
                Role::List if o.level > level && own => self.end(),
                Role::List => {
                    if o.level == 0 || !own {
                        if let Some(o) = self.open.last_mut() {
                            o.level = level;
                        }
                    }
                    break;
                }
                _ => {
                    self.hold_block();
                    self.start(Role::List, "", level);
                    break;
                }
            }
        }
        self.start(Role::Item, "", level);
    }

    /// A table laid out by the program's own table codes: its rows and cells by their places. A regular table's first
    /// row is its column headings.
    fn table(&mut self, chars: &[char], t: &crate::format::TableRegion) {
        self.end_paragraph();
        self.hold_block();
        self.start(Role::Table, "", 0);
        for (r, row) in t.rows.iter().enumerate() {
            self.start(Role::Row, "", 0);
            for &(start, end) in row {
                let role = if r == 0 && t.kind == 0 { Role::HeaderCell } else { Role::Cell };
                let e = self.add(role) as u32;
                if start >= 0 {
                    let (start, end) = (start as usize, end.min(chars.len()));
                    self.s.at[start.min(end)..end].fill(e);
                }
            }
            self.end();
        }
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree written as names in brackets, with the text of each element.
    fn drawn(text: &str) -> String {
        let doc = Shown::marked(text);
        let s = Structure::of(&doc);
        let chars: Vec<char> = doc.text.chars().collect();
        fn write(s: &Structure, chars: &[char], inside: &[bool], e: usize, out: &mut String) {
            let el = &s.elements[e];
            out.push_str(&match &el.role {
                Role::Root => "Root".to_string(),
                Role::Heading(n) => format!("H{n}"),
                Role::Paragraph => "P".to_string(),
                Role::Quote => "Quote".to_string(),
                Role::List => "L".to_string(),
                Role::Item => "LI".to_string(),
                Role::Table => "Table".to_string(),
                Role::Row => "TR".to_string(),
                Role::HeaderCell => "TH".to_string(),
                Role::Cell => "TD".to_string(),
                Role::Figure(t) => format!("Figure:{t}"),
                Role::Formula(t) => format!("Formula:{t}"),
            });
            let text: String = (0..chars.len()).filter(|&i| !inside[i] && s.element(i) == Some(e)).map(|i| chars[i]).collect();
            if !text.trim().is_empty() {
                out.push_str(&format!("={}", text.trim()));
            }
            if !el.children.is_empty() {
                out.push('(');
                for (i, &c) in el.children.iter().enumerate() {
                    if i > 0 {
                        out.push(' ');
                    }
                    write(s, chars, inside, c, out);
                }
                out.push(')');
            }
        }
        let mut inside = vec![false; chars.len()];
        for &(a, b) in &doc.codes {
            inside[a..b].fill(true);
        }
        let mut out = String::new();
        write(&s, &chars, &inside, 0, &mut out);
        out
    }

    #[test]
    fn a_heading_is_named_with_the_signs_of_its_mathematics() {
        let s = Structure::of(&Shown::marked("[es~h1.]Use [fs]1[fl]2[fe] of x[ps]2[pe][ee~h1.]rest"));
        assert_eq!(s.elements[1].title, "Use 1/2 of x\u{b2}");
    }

    #[test]
    fn mathematics_becomes_formulas() {
        assert_eq!(
            drawn("[es~para.]The area is [ts]A=\u{3c0}r[ps]2[pe][te] here.[ee~para.][es~para.][ts]x=[fs]a[fl]b[fe][te][ee~para.]"),
            "Root(P=The area is  here.(Formula:A=\u{3c0}r\u{b2}=A=\u{3c0}r2) P(Formula:x=a/b=x=ab))"
        );
        assert_eq!(drawn("[es~list.][hl1]1. [es~math]2[ps]3[pe]\u{d7}5[ee~math][l][ee~list.]"), "Root(L(LI=1.(Formula:2\u{b3}\u{d7}5=23\u{d7}5)))");
        assert_eq!(drawn("[es~h2.]Of [es~math]x[ee~math][ee~h2.][es~para.][es~math][ts]y[te][ee~math][ee~para.]"), "Root(H2=Of(Formula:x=x) P(Formula:y=y))");
        assert_eq!(drawn("[es~math]a\u{2011}b[ee~math]"), "Root(P(Formula:a-b=a\u{2011}b))");
        // Not closed: text as it was.
        assert_eq!(drawn("[es~para.]a [ts]b[ee~para.]"), "Root(P=a b)");
    }

    #[test]
    fn styles_become_elements() {
        assert_eq!(drawn("[es~html][es~body][es~h1.]One[ee~h1.][es~para.]Two[ee~para.]loose[ee~body][ee~html]"), "Root(H1=One P=Two P=loose)");
        assert_eq!(drawn("a[p]b[p]c"), "Root(P=a P=b P=c)");
        assert_eq!(drawn("[es~blockquote][es~para.]q[ee~para.][ee~blockquote][es~note.]n[ee~note.]"), "Root(Quote(P=q) P=n)");
        assert_eq!(drawn("[tls]Head[tle][es~para.]x[ee~para.]"), "Root(P=x)");
    }

    #[test]
    fn level_codes_become_items() {
        assert_eq!(drawn("[es~list.][hl1]a[es~list.][hl1]b[l][ee~list.][l][hl1]c[l][ee~list.]"), "Root(L(LI=a(L(LI=b)) LI=c))");
        assert_eq!(drawn("[es~outline.][hl1]a[hl2]b[hl2]c[hl1]d[ee~outline.][es~para.]e[ee~para.]"), "Root(L(LI=a(L(LI=b LI=c)) LI=d) P=e)");
        assert_eq!(drawn("[es~list.][hl1]a[ee~list.][gd~vp:l2x1~pq~alt:Map]"), "Root(L(LI=a) Figure:Map)");
        assert_eq!(drawn("[hl1]a[hl3]b[hl2]c[p]d"), "Root(L(LI=a(L(LI=b) L(LI=c))) P=d)");
        assert_eq!(drawn("[es~list.]x[hl1]y[ee~list.]"), "Root(L(LI=x LI=y))");
    }

    #[test]
    fn table_styles_become_rows_and_cells() {
        assert_eq!(drawn("[es~table][es~thead][es~tr][es~th]A[ee~th][ee~tr][ee~thead][es~tr][es~td][es~para.]1[ee~para.][ee~td][ee~tr][ee~table]"), "Root(Table(TR(TH=A) TR(TD(P=1))))");
    }

    #[test]
    fn words_end_before_spaces_and_codes() {
        let doc = Shown::marked("ab[l]c d");
        let s = Structure::of(&doc);
        let ends: Vec<bool> = ['a', 'b', 'c', 'd'].iter().map(|&c| s.ends_word(doc.text.chars().position(|x| x == c).unwrap())).collect();
        assert_eq!(ends, [false, true, true, true]);
    }
}
