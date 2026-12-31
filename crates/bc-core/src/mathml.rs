//! MathML files and AsciiMath text (plan line D19, spec D19-mathml-asciimath.md; BrailleCraft's own addition). A
//! formula in MathML is written as LaTeX and goes the way of a LaTeX file's formulas (`latex::Formula`), so its codes
//! and its braille are the same whichever file it came from. AsciiMath is parsed into MathML first (`asciimath`).

use crate::docx::{Element, Node};
use crate::latex::Text;

/// Whether the file is a MathML document: its first element is math.
pub fn is_mathml(bytes: &[u8]) -> bool {
    first_element(bytes).as_deref() == Some("math")
}

/// The name of a markup file's first element, without its prefix.
pub(crate) fn first_element(bytes: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(16384)]);
    let mut rest = head.trim_start_matches('\u{feff}').trim_start();
    // The XML declaration, comments and the document type, with what it declares in brackets, come first.
    while let Some(end) = [("<?", "?>"), ("<!--", "-->"), ("<!", ">")].iter().find(|(open, _)| rest.starts_with(open)).map(|(_, close)| *close) {
        let declared = rest.starts_with("<!DOCTYPE").then(|| rest.find('[').filter(|&open| rest[..open].find('>').is_none())).flatten();
        let from = declared.and_then(|open| rest[open..].match_indices(']').map(|(k, _)| open + k + 1).find(|&k| rest[k..].trim_start().starts_with('>'))).unwrap_or(0);
        let at = from + rest[from..].find(end)?;
        rest = rest[at + end.len()..].trim_start();
    }
    let name = rest.strip_prefix('<')?;
    let name = name.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
    Some(local(name).to_string())
}

/// The formulas of a MathML file, each in a paragraph.
pub fn read(bytes: &[u8]) -> Result<Text, String> {
    let source = named_characters(&crate::latex::decoded(bytes));
    let root = crate::docx::read_xml(&source)?;
    let mut found = Vec::new();
    formulas(&root, &mut found);
    let mut out = Text::marked("");
    for math in found {
        let place = out.put(&latex(math)?, attr(math, "display") == "block");
        out.html.push_str(&format!("<p>{place}</p>\n"));
    }
    if out.formulas.is_empty() {
        return Err(crate::mark!("The file holds no formula.").into());
    }
    Ok(out)
}

fn formulas<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    if local(&e.name) == "math" {
        out.push(e);
    } else {
        e.element_children().for_each(|c| formulas(c, out));
    }
}

/// AsciiMath text: with formulas between backquotes it is text with formulas in it, its paragraphs parted by empty
/// lines (\` is a backquote); without any, each line is a formula.
pub fn read_asciimath(bytes: &[u8]) -> Text {
    let source = crate::latex::decoded(bytes).replace("\r\n", "\n").replace('\r', "\n");
    let mut out = Text::marked(&source);
    let mut html = String::new();
    // A formula that cannot be read stays as it is written.
    let put = |out: &mut Text, source: &str, display: bool| match latex(&asciimath(source)) {
        Ok(latex) => out.put(&latex, display),
        Err(_) => {
            let mut kept = String::new();
            crate::word::escape(source, &mut kept);
            kept
        }
    };
    if !source.replace("\\`", "").contains('`') {
        for line in source.lines().map(str::trim).filter(|l| !l.is_empty()) {
            html.push_str(&format!("<p>{}</p>\n", put(&mut out, line, true)));
        }
        out.html = html;
        return out;
    }
    let lines: Vec<&str> = source.lines().map(str::trim).collect();
    for paragraph in lines.split(|l| l.is_empty()).filter(|p| !p.is_empty()) {
        let text = paragraph.join(" ").replace("\\`", "\u{1}");
        let parts: Vec<&str> = text.split('`').collect();
        html.push_str("<p>");
        for (n, part) in parts.iter().enumerate() {
            let part = part.replace('\u{1}', "`");
            // An opening backquote without its closing one is text.
            if n % 2 == 1 && n + 1 < parts.len() {
                html.push_str(&put(&mut out, &part, parts.len() == 3 && parts[0].is_empty() && parts[2].is_empty()));
            } else {
                if n % 2 == 1 {
                    html.push('`');
                }
                crate::word::escape(&part, &mut html);
            }
        }
        html.push_str("</p>\n");
    }
    out.html = html;
    out
}

/// The text with HTML's and MathML's named characters (&sum;) as characters; XML's own five and unknown ones stay.
pub(crate) fn named_characters(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(40).position(|b| b == b';');
        let name = end.map(|e| &rest[1..e]).filter(|n| n.bytes().all(|b| b.is_ascii_alphanumeric()) && !["amp", "lt", "gt", "quot", "apos", ""].contains(n));
        match name {
            Some(name) => {
                // The Markdown reader holds the whole list.
                let entity = format!("&{name};");
                let mut found = String::new();
                for event in pulldown_cmark::Parser::new(&entity) {
                    if let pulldown_cmark::Event::Text(t) = event {
                        found.push_str(&t);
                    }
                }
                crate::word::escape(&found, &mut out);
                rest = &rest[entity.len()..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn attr<'a>(e: &'a Element, name: &str) -> &'a str {
    e.attr(name).unwrap_or("")
}

// ------------------------------------------------------------------------------------------------ MathML to LaTeX

/// A math element as the LaTeX source of a formula. Content MathML alone, which says what a formula means and not how
/// it is written, is refused.
pub fn latex(math: &Element) -> Result<String, String> {
    if !shallow(math, 0, 0) {
        return Err(crate::mark!("The formula has too many parts inside each other to be read.").into());
    }
    let items = flat(math);
    if items.iter().any(|e| ["apply", "ci", "cn", "bind"].contains(&local(&e.name))) {
        return Err(crate::mark!("The formula is in Content MathML only, which BrailleCraft does not read.").into());
    }
    // A table that is the whole formula is rows of formulas, unless its columns are a matrix's.
    if let [table] = items[..] {
        if local(&table.name) == "mtable" {
            // The sides of the columns: said of the table, its rows or its cells.
            let cells = table.element_children().flat_map(|r| std::iter::once(r).chain(r.element_children()));
            let align = std::iter::once(table).chain(cells).map(|e| attr(e, "columnalign")).collect::<Vec<_>>().join(" ");
            let rows = rows(table);
            let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
            if columns == 1 || (align.contains("right") && align.contains("left")) {
                let rows: Vec<String> = rows.iter().map(|r| r.join(" ")).collect();
                return Ok(format!("\\begin{{aligned}}{}\\end{{aligned}}", rows.join("\\\\ ")));
            }
        }
    }
    let mut lines = vec![Vec::new()];
    for e in items {
        if local(&e.name) == "mspace" && attr(e, "linebreak") == "newline" {
            lines.push(Vec::new());
        } else if let Some(line) = lines.last_mut() {
            line.push(e);
        }
    }
    Ok(lines.iter().map(|l| row(l)).collect::<Vec<_>>().join("\\\\ "))
}

/// Whether the formula's parts lie no deeper in each other than the LaTeX reader follows (`latex::MAX_DEPTH`, which
/// leaves out what is deeper), and its elements no deeper than any real formula's.
fn shallow(e: &Element, all: usize, parts: usize) -> bool {
    let parts = parts + usize::from(!["math", "mrow", "mstyle", "mpadded", "semantics", "mtr", "mtd"].contains(&local(&e.name)));
    all < 100 && parts < 28 && e.element_children().all(|c| shallow(c, all + 1, parts))
}

/// The elements of a row, those that only group others opened up.
fn flat(e: &Element) -> Vec<&Element> {
    let mut out = Vec::new();
    for c in e.element_children() {
        flatten(c, &mut out);
    }
    out
}

fn flatten<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    const WRITTEN: &[&str] = &[
        "mi", "mn", "mo", "mtext", "ms", "mspace", "mglyph", "mfrac", "msqrt", "mroot", "msub", "msup", "msubsup", "munder", "mover", "munderover",
        "mmultiscripts", "mtable", "mstack", "mlongdiv", "mfenced", "menclose", "apply", "ci", "cn", "bind",
    ];
    match local(&e.name) {
        "mphantom" | "annotation" | "annotation-xml" | "brl" => {}
        // LibreOffice's sign for a place that nothing was put in.
        "mi" | "mo" | "mtext" if ["❑", "⬚"].contains(&e.text().trim()) => {}
        // What is shown first is what is shown.
        "semantics" | "maction" => {
            if let Some(first) = e.element_children().next() {
                flatten(first, out);
            }
        }
        "mstyle" if !face(attr(e, "mathvariant")).is_empty() => out.push(e),
        name if WRITTEN.contains(&name) => out.push(e),
        _ => e.element_children().for_each(|c| flatten(c, out)),
    }
}

fn is_mo(e: &Element) -> Option<String> {
    let text = e.text();
    // LibreOffice writes an upright bar as a letter.
    (local(&e.name) == "mo" || (local(&e.name) == "mi" && ["|", "∣", "∥", "‖"].contains(&text.trim()))).then(|| text.trim().to_string())
}

/// The bracket after \left or \right.
fn delimiter(ch: &str) -> Option<&'static str> {
    Some(match ch {
        "(" => "(",
        ")" => ")",
        "[" => "[",
        "]" => "]",
        "{" => "\\{",
        "}" => "\\}",
        "|" | "∣" => "|",
        "‖" | "∥" | "||" => "\\|",
        "⟨" | "〈" => "\\langle ",
        "⟩" | "〉" => "\\rangle ",
        "⌊" => "\\lfloor ",
        "⌋" => "\\rfloor ",
        "⌈" => "\\lceil ",
        "⌉" => "\\rceil ",
        _ => return None,
    })
}

fn row(items: &[&Element]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < items.len() {
        let table = |k: usize| items.get(k).filter(|e| ["mtable", "mstack"].contains(&local(&e.name)));
        // A table takes the brackets that stand round it.
        let open = is_mo(items[i]).and_then(|o| delimiter(&o)).filter(|_| table(i + 1).is_some());
        if open.is_some() || table(i).is_some() {
            let at = i + usize::from(open.is_some());
            let close = items.get(at + 1).and_then(|e| is_mo(e)).and_then(|c| delimiter(&c)).filter(|c| !["(", "[", "\\{", "\\langle "].contains(c));
            let close = close.filter(|_| open.is_some() || items.get(at + 1).is_some_and(|e| ["}", ")", "]"].contains(&e.text().trim())));
            out.push_str(&array(items[at], open.unwrap_or("."), close.unwrap_or(".")));
            i = at + 1 + usize::from(close.is_some());
            continue;
        }
        // (n over k) is a binomial coefficient.
        if let Some([a, f, b]) = items.get(i..i + 3) {
            if is_mo(a).as_deref() == Some("(") && is_mo(b).as_deref() == Some(")") && is_stack(f) {
                let [n, k] = parts(f);
                out.push_str(&format!("\\binom{{{n}}}{{{k}}}"));
                i += 3;
                continue;
            }
        }
        written(items[i], &mut out);
        i += 1;
    }
    out
}

/// A fraction without its line.
fn is_stack(e: &Element) -> bool {
    let line = attr(e, "linethickness");
    local(&e.name) == "mfrac" && !line.is_empty() && line.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%').trim().parse::<f64>() == Ok(0.0)
}

/// The first arguments of an element, each written on its own.
fn parts<const N: usize>(e: &Element) -> [String; N] {
    let mut kids = e.element_children().filter(|c| local(&c.name) != "brl");
    std::array::from_fn(|_| kids.next().map(argument).unwrap_or_default())
}

/// One argument as a row of its own.
fn argument(e: &Element) -> String {
    let mut items = Vec::new();
    flatten(e, &mut items);
    trimmed(&row(&items)).to_string()
}

/// The source without room at its ends; a backslash keeps the space it needs.
fn trimmed(source: &str) -> &str {
    let mut s = source.trim_start();
    while let Some(rest) = s.strip_prefix("\\ ") {
        s = rest.trim_start();
    }
    loop {
        s = s.trim_end();
        match s.strip_suffix('\\') {
            // The space after it is the room it stands for.
            Some(rest) if !rest.ends_with('\\') => s = rest,
            _ => return s,
        }
    }
}

/// What a script stands at: braces round more than one sign.
fn base(b: &str) -> String {
    // Room after it says nothing.
    let b = b.strip_suffix("\\ ").filter(|b| !b.ends_with('\\')).unwrap_or(b).trim_end();
    let mut chars = b.chars();
    let one = match chars.next() {
        None => return "{}".into(),
        Some('\\') => chars.all(|c| c.is_ascii_alphabetic()),
        Some(_) => chars.next().is_none() || b.chars().all(|c| c.is_ascii_digit()),
    };
    if one { b.to_string() } else { format!("{{{b}}}") }
}

fn rows(table: &Element) -> Vec<Vec<String>> {
    if local(&table.name) == "mstack" {
        return table.element_children().map(argument).filter(|r| !r.is_empty()).map(|r| vec![r]).collect();
    }
    let mut out = Vec::new();
    for r in table.element_children() {
        // LibreOffice writes the mark that lines the rows up as a sign of the formula.
        let mut cells: Vec<String> = r.element_children().map(|c| argument(c).replace("\\&=", "=").replace("\\& =", "=")).collect();
        // A numbered row's number comes first in the file and last on the page.
        if local(&r.name) == "mlabeledtr" && !cells.is_empty() {
            let label = cells.remove(0);
            match cells.last_mut() {
                Some(last) => last.push_str(&format!("\\qquad {label}")),
                None => cells.push(label),
            }
        }
        out.push(cells);
    }
    out
}

fn array(table: &Element, open: &str, close: &str) -> String {
    let rows = rows(table);
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    // An empty cell keeps its place.
    let line = |r: &Vec<String>| (0..columns).map(|k| r.get(k).filter(|c| !c.is_empty()).map_or("{}", |c| c)).collect::<Vec<_>>().join(" & ");
    let body = rows.iter().map(line).collect::<Vec<_>>().join("\\\\ ");
    format!("\\left{open}\\begin{{array}}{{{}}}{body}\\end{{array}}\\right{close}", "c".repeat(columns))
}

/// The face command of a mathvariant.
fn face(variant: &str) -> &'static str {
    match variant {
        "bold" | "bold-italic" => "mathbf",
        "double-struck" => "mathbb",
        "script" | "bold-script" => "mathcal",
        "fraktur" | "bold-fraktur" => "mathfrak",
        "sans-serif" | "bold-sans-serif" | "sans-serif-italic" | "sans-serif-bold-italic" => "mathsf",
        "monospace" => "mathtt",
        _ => "",
    }
}

/// The letter of a mathematical alphanumeric symbol (U+1D400 to U+1D7FF, and the double-struck and script letters
/// that stand elsewhere) with its variant.
fn plain_letter(ch: char) -> Option<(char, &'static str)> {
    const LETTERS: [&str; 13] = [
        "bold", "italic", "bold-italic", "script", "bold-script", "fraktur", "double-struck", "bold-fraktur", "sans-serif", "bold-sans-serif", "sans-serif-italic",
        "sans-serif-bold-italic", "monospace",
    ];
    let elsewhere = "ℂC ℍH ℕN ℙP ℚQ ℝR ℤZ ℬB ℰE ℱF ℋH ℐI ℒL ℳM ℛR ℯe ℊg ℴo ℭC ℌH ℑI ℜR ℨZ ℎh";
    if let Some(at) = elsewhere.find(ch) {
        let letter = elsewhere[at + ch.len_utf8()..].chars().next()?;
        let variant = match ch {
            'ℂ' | 'ℍ' | 'ℕ' | 'ℙ' | 'ℚ' | 'ℝ' | 'ℤ' => "double-struck",
            'ℭ' | 'ℌ' | 'ℑ' | 'ℜ' | 'ℨ' => "fraktur",
            'ℎ' => "italic",
            _ => "script",
        };
        return (!ch.is_ascii()).then_some((letter, variant));
    }
    let n = (ch as u32).checked_sub(0x1D400)?;
    match n {
        0..=0x2A3 => {
            let k = n % 52;
            let letter = if k < 26 { b'A' + k as u8 } else { b'a' + (k - 26) as u8 };
            Some((letter as char, LETTERS[(n / 52) as usize]))
        }
        0x2A8..=0x3C9 => {
            const GREEK: &str = "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡϴΣΤΥΦΧΨΩ∇αβγδεζηθικλμνξοπρςστυφχψω∂ϵϑϰϕϱϖ";
            let k = n - 0x2A8;
            Some((GREEK.chars().nth((k % 58) as usize)?, ["bold", "italic", "bold-italic", "bold-sans-serif", "sans-serif-bold-italic"][(k / 58) as usize]))
        }
        0x3CE..=0x3FF => {
            let k = n - 0x3CE;
            Some(((b'0' + (k % 10) as u8) as char, ["bold", "double-struck", "sans-serif", "bold-sans-serif", "monospace"][(k / 10) as usize]))
        }
        _ => None,
    }
}

/// The functions LaTeX has a command for.
const FUNCTIONS: &[&str] = &[
    "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc", "deg", "det", "dim", "exp", "gcd", "hom", "inf", "ker", "lg", "lim", "liminf", "limsup",
    "ln", "log", "max", "min", "Pr", "sec", "sin", "sinh", "sup", "tan", "tanh",
];

/// The characters of an identifier, number or operator.
fn characters(text: &str, variant: &str, out: &mut String) {
    for ch in text.chars() {
        let (ch, variant) = plain_letter(ch).unwrap_or((ch, variant));
        let face = face(variant);
        if !face.is_empty() {
            out.push_str(&format!("\\{face}{{"));
        }
        let mut same = [0; 4];
        let known: &str = match ch {
            // Function application, invisible times, separator and plus, joiners.
            '\u{2061}'..='\u{2064}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}' => "",
            '\\' => "\\backslash ",
            '{' => "\\{",
            '}' => "\\}",
            '%' => "\\%",
            '#' => "\\#",
            '&' => "\\&",
            '_' => "\\_",
            '$' => "\\$",
            '^' => "ˆ",
            '~' => "∼",
            '∣' => "|",
            '−' | '‐' | '‑' => "-",
            '′' | '\'' | '’' => "'",
            '″' | '"' => "''",
            '‴' => "'''",
            '∑' => "\\sum ",
            '∏' => "\\prod ",
            '∐' => "\\coprod ",
            '∫' => "\\int ",
            '∬' => "\\iint ",
            '∭' => "\\iiint ",
            '∮' => "\\oint ",
            '⋂' => "\\bigcap ",
            '⋃' => "\\bigcup ",
            '⋁' => "\\bigvee ",
            '⋀' => "\\bigwedge ",
            '⟨' | '〈' => "\\langle ",
            '⟩' | '〉' => "\\rangle ",
            '〚' => "⟦",
            '〛' => "⟧",
            ch if ch.is_whitespace() => "\\ ",
            _ => ch.encode_utf8(&mut same),
        };
        out.push_str(known);
        if !face.is_empty() {
            out.push('}');
        }
    }
}

/// Words in a formula: \text round what it takes, the signs LaTeX reads as its own beside it.
fn words(text: &str, out: &mut String) {
    let mut text: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    while text.contains("  ") {
        text = text.replace("  ", " ");
    }
    let mut plain = String::new();
    let flush = |plain: &mut String, out: &mut String| {
        if !plain.is_empty() {
            out.push_str(&format!("\\text{{{plain}}}"));
            plain.clear();
        }
    };
    for ch in text.chars() {
        if "\\{}$%&#^_~".contains(ch) {
            flush(&mut plain, out);
            characters(&ch.to_string(), "", out);
        } else {
            plain.push(ch);
        }
    }
    flush(&mut plain, out);
}

fn primes(e: &Element) -> bool {
    let mut items = Vec::new();
    flatten(e, &mut items);
    let text: String = items.iter().map(|e| e.text().trim().to_string()).collect();
    !text.is_empty() && items.iter().all(|e| ["mo", "mi", "mtext"].contains(&local(&e.name))) && text.chars().all(|c| "'’′″‴".contains(c))
}

/// The accent command of a sign over (or under) one letter or several.
fn accent(sign: &str, over: bool, one: bool) -> Option<&'static str> {
    if !over {
        return Some(match sign {
            "_" | "‾" | "¯" | "ˉ" | "\u{332}" | "―" | "─" => "underline",
            "⏟" | "︸" => "underbrace",
            "⎵" | "︺" | "﹈" => "underbracket",
            _ => return None,
        });
    }
    Some(match (sign, one) {
        ("¯" | "‾" | "ˉ" | "\u{304}" | "\u{305}" | "_" | "―" | "─", true) => "bar",
        ("¯" | "‾" | "ˉ" | "\u{304}" | "\u{305}" | "_" | "―" | "─", false) => "overline",
        ("^" | "ˆ" | "\u{302}", true) => "hat",
        ("^" | "ˆ" | "\u{302}", false) => "widehat",
        ("~" | "˜" | "∼" | "\u{303}", true) => "tilde",
        ("~" | "˜" | "∼" | "\u{303}", false) => "widetilde",
        ("→" | "\u{20d7}", true) => "vec",
        ("→" | "\u{20d7}", false) => "overrightarrow",
        ("←", false) => "overleftarrow",
        ("." | "˙" | "\u{307}", _) => "dot",
        (".." | "¨" | "\u{308}", _) => "ddot",
        ("ˇ" | "\u{30c}", _) => "check",
        ("˘" | "\u{306}", _) => "breve",
        ("⏞" | "︷", _) => "overbrace",
        ("⎴" | "︹" | "﹇", _) => "overbracket",
        _ => return None,
    })
}

/// Whether a base takes what is under and over it as limits.
fn limits(base: &str) -> bool {
    let name = base.trim().trim_start_matches('\\');
    ["sum", "prod", "coprod", "int", "iint", "iiint", "oint", "bigcap", "bigcup", "bigvee", "bigwedge"].contains(&name)
        || (base.starts_with('\\') && ["lim", "liminf", "limsup", "max", "min", "sup", "inf", "det", "gcd", "Pr"].contains(&name))
}

fn written(e: &Element, out: &mut String) {
    let script = |mark: &str, s: &str| if s.is_empty() { String::new() } else { format!("{mark}{{{s}}}") };
    match local(&e.name) {
        "mi" | "mo" | "mn" => {
            let text = e.text();
            let text = text.trim().trim_matches(|c| ('\u{2061}'..='\u{2064}').contains(&c));
            let variant = attr(e, "mathvariant");
            let word = text.chars().count() > 1 && text.chars().all(char::is_alphabetic) && text.chars().all(|c| plain_letter(c).is_none());
            if word && FUNCTIONS.contains(&text) {
                out.push_str(&format!("\\{text} "));
            } else if word && local(&e.name) != "mn" {
                match face(variant) {
                    "" => out.push_str(&format!("\\operatorname{{{text}}}")),
                    face => out.push_str(&format!("\\{face}{{{text}}}")),
                }
            } else if ["...", "…"].contains(&text) {
                out.push_str("\\ldots ");
            } else {
                characters(text, variant, out);
            }
        }
        // A sign of the formula written as text is still one.
        "mtext" if !e.text().trim().is_empty() && e.text().trim().chars().all(|c| "=≠<>≤≥≈≡∼+−±×÷∈→←⇒⇔".contains(c)) => characters(e.text().trim(), "", out),
        // Room written as text; a thin space means nothing in braille.
        "mtext" if !e.text().is_empty() && e.text().chars().all(char::is_whitespace) => {
            // Between words it still parts them.
            let after_words = out.rfind("\\text{").is_some_and(|at| out[at..].find('}') == Some(out.len() - at - 1));
            if after_words || !e.text().chars().all(|c| "\u{2006}\u{2008}\u{2009}\u{200a}\u{202f}\u{205f}".contains(c)) {
                out.push_str("\\ ");
            }
        }
        "mtext" => words(&e.text(), out),
        "ms" => words(&format!("“{}”", e.text()), out),
        "mglyph" => words(attr(e, "alt"), out),
        "mspace" => {
            // A thin space means nothing in braille.
            let width = attr(e, "width").trim();
            if width.strip_suffix("em").and_then(|w| w.trim().parse::<f64>().ok()).is_some_and(|w| w >= 0.4) {
                out.push_str(if width.starts_with('0') || width.starts_with('.') { "\\ " } else { "\\quad " });
            }
        }
        "mstyle" => out.push_str(&format!("\\{}{{{}}}", face(attr(e, "mathvariant")), trimmed(&row(&flat(e))))),
        "mfrac" => {
            let [a, b] = parts(e);
            out.push_str(&if is_stack(e) { format!("{{{a} \\atop {b}}}") } else { format!("\\frac{{{a}}}{{{b}}}") });
        }
        "msqrt" => out.push_str(&format!("\\sqrt{{{}}}", trimmed(&row(&flat(e))))),
        "mroot" => {
            let [a, n] = parts(e);
            out.push_str(&if n.is_empty() { format!("\\sqrt{{{a}}}") } else { format!("\\sqrt[{{{n}}}]{{{a}}}") });
        }
        "msub" => {
            let [b, s] = parts(e);
            // What stands under lim, written beside it with nothing before it.
            let under = b.is_empty() && ["lim", "max", "min", "sup", "inf"].iter().any(|f| out.trim_end().ends_with(&format!("\\{f}")));
            out.push_str(&if under { script("_", &s) } else { format!("{}{}", base(&b), script("_", &s)) });
        }
        "msup" | "msubsup" => {
            let both = local(&e.name) == "msubsup";
            let [b, s, t] = parts(e);
            let (sub, sup) = if both { (s, t) } else { (String::new(), s) };
            out.push_str(&format!("{}{}", base(&b), script("_", &sub)));
            // Primes are written beside the letter.
            let last = e.element_children().filter(|c| local(&c.name) != "brl").nth(1 + usize::from(both));
            out.push_str(&if last.is_some_and(primes) { sup } else { script("^", &sup) });
        }
        "munder" | "mover" | "munderover" => {
            let [b, s, t] = parts(e);
            let (under, over) = match local(&e.name) {
                "munder" => (s, String::new()),
                "mover" => (String::new(), s),
                _ => (s, t),
            };
            if limits(&b) {
                out.push_str(&format!("{} {}{}", b.trim(), script("_", &under), script("^", &over)));
                return;
            }
            let sign = |k: usize| e.element_children().filter(|c| local(&c.name) != "brl").nth(k).map(|c| c.text().trim().to_string()).unwrap_or_default();
            let one = b.chars().count() == 1 || (b.starts_with('\\') && b[1..].chars().all(|c| c.is_ascii_alphabetic()));
            let first_over = if local(&e.name) == "munderover" { 2 } else { 1 };
            let mut made = b;
            for (note, over, sign) in [(under, false, sign(1)), (over, true, sign(first_over))] {
                if note.is_empty() {
                    continue;
                }
                // Dots over or under, three and four of which have no letter of their own.
                let note = match sign.as_str() {
                    "\u{20db}" => "⋅⋅⋅".into(),
                    "\u{20dc}" => "⋅⋅⋅⋅".into(),
                    "˙" if !over => ".".into(),
                    "¨" if !over => "..".into(),
                    _ => note,
                };
                made = match accent(&sign, over, one) {
                    Some(command) => format!("\\{command}{{{made}}}"),
                    None => format!("\\{}{{{note}}}{{{made}}}", if over { "overset" } else { "underset" }),
                };
            }
            out.push_str(&made);
        }
        "mmultiscripts" => {
            let kids: Vec<&Element> = e.element_children().filter(|c| local(&c.name) != "brl").collect();
            let split = kids.iter().position(|c| local(&c.name) == "mprescripts").unwrap_or(kids.len());
            let scripts = |k: &[&Element]| -> String {
                let pairs: Vec<String> = k.chunks(2).map(|p| format!("{}{}", script("_", &argument(p[0])), p.get(1).map_or(String::new(), |s| script("^", &argument(s))))).collect();
                pairs.join("{}")
            };
            let before = scripts(kids.get(split + 1..).unwrap_or_default());
            if !before.is_empty() {
                out.push_str(&format!("{{}}{before}"));
            }
            if let Some((b, after)) = kids[..split].split_first() {
                out.push_str(&format!("{}{}", base(&argument(b)), scripts(after)));
            }
        }
        "mfenced" => {
            let bracket = |name: &str, default: &str| {
                let ch = e.attr(name).map_or(default, str::trim);
                let mut s = String::new();
                characters(ch, "", &mut s);
                s
            };
            let marks: Vec<char> = e.attr("separators").unwrap_or(",").chars().filter(|c| !c.is_whitespace()).collect();
            let kids: Vec<&Element> = e.element_children().filter(|c| local(&c.name) != "brl").collect();
            let ((open, close), only) = ((bracket("open", "("), bracket("close", ")")), kids.len() == 1);
            let mut inner = Vec::new();
            kids.iter().for_each(|k| flatten(k, &mut inner));
            if let ([one], true) = (&inner[..], only) {
                if local(&one.name) == "mtable" {
                    let side = |name: &str, default: &'static str| delimiter(e.attr(name).map_or(default, str::trim)).unwrap_or(".");
                    out.push_str(&array(one, side("open", "("), side("close", ")")));
                    return;
                }
                if is_stack(one) && open == "(" && close == ")" {
                    let [n, k] = parts(one);
                    out.push_str(&format!("\\binom{{{n}}}{{{k}}}"));
                    return;
                }
            }
            out.push_str(&open);
            for (n, k) in kids.iter().enumerate() {
                if n > 0 {
                    if let Some(mark) = marks.get(n - 1).or(marks.last()) {
                        characters(&mark.to_string(), "", out);
                    }
                }
                out.push_str(&argument(k));
            }
            out.push_str(&close);
        }
        "menclose" => {
            let inner = trimmed(&row(&flat(e))).to_string();
            let notation = e.attr("notation").unwrap_or("longdiv");
            let has = |n: &str| notation.split_whitespace().any(|w| w == n);
            out.push_str(&if has("radical") {
                format!("\\sqrt{{{inner}}}")
            } else if notation.contains("strike") {
                format!("\\cancel{{{inner}}}")
            } else if has("longdiv") {
                format!(")\\overline{{{inner}}}")
            } else if has("top") || has("actuarial") {
                format!("\\overline{{{inner}}}")
            } else if has("bottom") {
                format!("\\underline{{{inner}}}")
            } else {
                inner
            });
        }
        "mtable" | "mstack" => out.push_str(&array(e, ".", ".")),
        "mlongdiv" => {
            let [divisor, result, dividend] = parts(e);
            out.push_str(&format!("{divisor})\\overset{{{result}}}{{\\overline{{{dividend}}}}}"));
        }
        _ => {}
    }
}

// ------------------------------------------------------------------------------------------------ Word's formulas

/// A formula of a Word document (m:oMath) as MathML.
pub(crate) fn from_word(math: &Element) -> Element {
    node("math", word_parts(math, Run::default()))
}

/// Where a run of a Word formula stands.
#[derive(Clone, Copy, Default)]
struct Run {
    /// The name of a function, whose letters are one word.
    name: bool,
    /// A row of an equation array, where & lines the rows up and # stands before the equation's number.
    aligned: bool,
}

fn word_parts(e: &Element, run: Run) -> Vec<Element> {
    let mut out = Vec::new();
    for c in e.element_children() {
        word_part(c, run, &mut out);
    }
    out
}

fn word_part(e: &Element, run: Run, out: &mut Vec<Element>) {
    // The setting `name` of the part's properties, and whether it is on.
    let properties = e.element_children().find(|c| c.name.ends_with("Pr"));
    let setting = |name: &str| properties.and_then(|p| p.element(name));
    let value = |name: &str| setting(name).and_then(|s| s.attr("m:val"));
    let on = |name: &str| setting(name).is_some_and(|s| !matches!(s.attr("m:val"), Some("0" | "off" | "false")));
    let part = |name: &str| e.element(name).map(|p| word_parts(p, run)).unwrap_or_default();
    let group = |name: &str| node("mrow", part(name));
    match e.name.as_str() {
        "m:r" => word_run(e, run, out),
        "m:sSup" => out.push(node("msup", vec![group("m:e"), group("m:sup")])),
        "m:sSub" => out.push(node("msub", vec![group("m:e"), group("m:sub")])),
        "m:sSubSup" => out.push(node("msubsup", vec![group("m:e"), group("m:sub"), group("m:sup")])),
        "m:sPre" => out.push(node("mmultiscripts", vec![group("m:e"), node("mprescripts", Vec::new()), group("m:sub"), group("m:sup")])),
        "m:f" => match value("m:type") {
            Some("noBar") => out.push(with_attr(node("mfrac", vec![group("m:num"), group("m:den")]), "linethickness", "0")),
            Some("lin") => {
                out.extend(part("m:num"));
                out.push(leaf("mo", "/"));
                out.extend(part("m:den"));
            }
            _ => out.push(node("mfrac", vec![group("m:num"), group("m:den")])),
        },
        "m:rad" => {
            let degree = group("m:deg");
            out.push(if matches!(degree.text().trim(), "" | "2") { node("msqrt", part("m:e")) } else { node("mroot", vec![group("m:e"), degree]) });
        }
        "m:nary" => {
            let sign = value("m:chr").unwrap_or("∫");
            let shown = |name: &str, hide: &str| Some(group(name)).filter(|l| !l.children.is_empty() && !on(hide));
            let (sub, sup) = (shown("m:sub", "m:subHide"), shown("m:sup", "m:supHide"));
            let over = value("m:limLoc").map_or(!('∫'..='∳').contains(&sign.chars().next().unwrap_or('∫')), |l| l == "undOvr");
            let names = if over { ["munder", "mover", "munderover"] } else { ["msub", "msup", "msubsup"] };
            let sign = leaf("mo", sign);
            out.push(match (sub, sup) {
                (None, None) => sign,
                (Some(sub), None) => node(names[0], vec![sign, sub]),
                (None, Some(sup)) => node(names[1], vec![sign, sup]),
                (Some(sub), Some(sup)) => node(names[2], vec![sign, sub, sup]),
            });
            out.extend(part("m:e"));
        }
        "m:func" => {
            out.extend(e.elements("m:fName").flat_map(|n| word_parts(n, Run { name: true, ..run })));
            out.extend(part("m:e"));
        }
        "m:limLow" => out.push(node("munder", vec![group("m:e"), group("m:lim")])),
        "m:limUpp" => out.push(node("mover", vec![group("m:e"), group("m:lim")])),
        // A brace under the part, unless the file says another sign or the other side.
        "m:groupChr" => {
            let side = if value("m:pos") == Some("top") { "mover" } else { "munder" };
            out.push(node(side, vec![group("m:e"), leaf("mo", value("m:chr").unwrap_or("⏟"))]));
        }
        "m:bar" => {
            let (side, sign) = if value("m:pos") == Some("top") { ("mover", "¯") } else { ("munder", "_") };
            out.push(node(side, vec![group("m:e"), leaf("mo", sign)]));
        }
        "m:acc" => {
            let sign = match value("m:chr").unwrap_or("\u{302}") {
                "\u{300}" => "`",
                "\u{301}" => "´",
                "\u{30a}" => "∘",
                "\u{20d6}" => "←",
                "\u{20d1}" => "⇀",
                "\u{20d0}" => "↼",
                "\u{20db}" => "⋅⋅⋅",
                "\u{20e1}" => "↔",
                sign => sign,
            };
            out.push(node("mover", vec![group("m:e"), leaf("mo", sign)]));
        }
        "m:d" => {
            let sign = |name: &str, usual: &'static str| Some(setting(name).map_or(usual, |s| s.attr("m:val").unwrap_or(""))).filter(|s| !s.is_empty()).map(|s| leaf("mo", s));
            out.extend(sign("m:begChr", "("));
            for (k, inner) in e.elements("m:e").enumerate() {
                if k > 0 {
                    out.extend(sign("m:sepChr", "|"));
                }
                out.extend(word_parts(inner, run));
            }
            out.extend(sign("m:endChr", ")"));
        }
        "m:m" => {
            let row = |r: &Element| node("mtr", r.elements("m:e").map(|c| node("mtd", word_parts(c, run))).collect());
            out.push(node("mtable", e.elements("m:mr").map(row).collect()));
        }
        "m:eqArr" => {
            let row = |r: &Element| node("mtr", vec![node("mtd", word_parts(r, Run { aligned: true, ..run }))]);
            out.push(node("mtable", e.elements("m:e").map(row).collect()));
        }
        // Only the room it takes.
        "m:phant" if setting("m:show").is_some() && !on("m:show") => {}
        // What tracked changes took out, and settings.
        "w:del" | "w:moveFrom" => {}
        name if name.ends_with("Pr") => {}
        _ => out.extend(word_parts(e, run)),
    }
}

/// Whether a word is the name of a function.
pub(crate) fn is_function(word: &str) -> bool {
    FUNCTIONS.contains(&word)
}

/// The numbers, letters and signs of plain text.
pub(crate) fn signs(text: &str) -> Vec<Element> {
    let mut out = Vec::new();
    word_run(&Element { name: "m:r".into(), attrs: Vec::new(), children: vec![Node::Element(leaf("m:t", text))] }, Run::default(), &mut out);
    out
}

/// The text of a run of a Word formula: its numbers, letters and signs.
fn word_run(e: &Element, run: Run, out: &mut Vec<Element>) {
    let settings = e.element("m:rPr");
    let value = |name: &str| settings.and_then(|p| p.element(name)).map(|s| s.attr("m:val").unwrap_or(""));
    let style = value("m:sty").unwrap_or("i");
    let upright = run.name || style == "p";
    let variant = match value("m:scr") {
        Some(script) if script != "roman" => script,
        _ if style.starts_with('b') => "bold",
        _ => "",
    };
    for c in e.element_children() {
        let text = match c.name.as_str() {
            "m:t" | "w:t" => c.text(),
            "w:tab" => " ".to_string(),
            "w:br" | "w:cr" => {
                out.push(with_attr(node("mspace", Vec::new()), "linebreak", "newline"));
                continue;
            }
            _ => continue,
        };
        let text = if run.aligned { text.replace('&', "").replace('#', "  ") } else { text };
        if value("m:nor").is_some_and(|v| !matches!(v, "0" | "off" | "false")) {
            out.push(leaf("mtext", &text));
            continue;
        }
        let mut rest = text.as_str();
        while let Some(first) = rest.chars().next() {
            let while_ = |is: &dyn Fn(char) -> bool| rest.find(|c| !is(c)).unwrap_or(rest.len());
            let (name, len) = if first.is_ascii_digit() {
                let digits = while_(&|c| c.is_ascii_digit());
                let part = rest[digits..].strip_prefix('.').map_or(0, |r| r.len() - r.trim_start_matches(|c: char| c.is_ascii_digit()).len());
                ("mn", digits + if part > 0 { part + 1 } else { 0 })
            } else if first.is_whitespace() {
                ("mspace", while_(&char::is_whitespace))
            } else if first.is_alphabetic() {
                let word = while_(&char::is_alphabetic);
                let whole = upright || (word > 2 || &rest[..word] == "ln") && FUNCTIONS.contains(&&rest[..word]);
                ("mi", if whole { word } else { first.len_utf8() })
            } else {
                ("mo", first.len_utf8())
            };
            let token = if name == "mspace" { with_attr(node(name, Vec::new()), "width", "0.5em") } else { leaf(name, &rest[..len]) };
            out.push(if variant.is_empty() || name == "mspace" { token } else { with_attr(token, "mathvariant", variant) });
            rest = &rest[len..];
        }
    }
}

// ------------------------------------------------------------------------------------------------ AsciiMath to MathML

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// A letter or symbol written as mi, or as mo.
    Id,
    Op,
    /// A function: what follows it is its argument.
    Fun,
    /// An operator with its limits under and over it.
    Under,
    Left,
    Right,
    /// Words with spaces round them.
    Word,
    /// Commands with one or two arguments, by name.
    One,
    Two,
    Quoted,
    /// d and a letter.
    D,
    Space,
}

/// The names of AsciiMath with what each stands for; a name with several is the longest that fits.
fn names() -> &'static [(&'static str, Kind, &'static str)] {
    use std::sync::OnceLock;
    use Kind::*;
    static NAMES: OnceLock<Vec<(&str, Kind, &str)>> = OnceLock::new();
    NAMES.get_or_init(|| {
        const IDS: &str = "alpha α beta β chi χ delta δ gamma γ eta η iota ι kappa κ zeta ζ mu μ nu ν xi ξ rho ρ tau τ upsilon υ sigma σ omega ω pi π \
            theta θ vartheta ϑ lambda λ lamda λ psi ψ epsi ε epsilon ε varepsilon ɛ phi ϕ varphi φ aleph ℵ hbar ℏ";
        const OPS: &str = "Delta Δ Gamma Γ Xi Ξ Sigma Σ Omega Ω Pi Π Theta Θ Lambda Λ Lamda Λ Psi Ψ Phi Φ \
            * ⋅ cdot ⋅ ** ∗ ast ∗ *** ⋆ star ⋆ // / \\\\ \\ backslash \\ setminus \\ xx × times × |>< ⋉ ltimes ⋉ ><| ⋊ rtimes ⋊ |><| ⋈ bowtie ⋈ \
            -: ÷ div ÷ divide ÷ @ ∘ circ ∘ o+ ⊕ oplus ⊕ o- ⊖ ominus ⊖ ox ⊗ otimes ⊗ o. ⊙ odot ⊙ ^^ ∧ wedge ∧ vv ∨ vee ∨ nn ∩ cap ∩ uu ∪ cup ∪ \
            dag † dagger † ddag ‡ ddagger ‡ != ≠ ne ≠ := := < < lt < > > gt > <= ≤ le ≤ lt= ≤ leq ≤ >= ≥ ge ≥ gt= ≥ geq ≥ mlt ≪ ll ≪ mgt ≫ gg ≫ \
            -< ≺ -lt ≺ prec ≺ >- ≻ succ ≻ -<= ⪯ preceq ⪯ >-= ⪰ succeq ⪰ -= ≡ equiv ≡ ~= ≅ cong ≅ ~~ ≈ approx ≈ ~ ∼ sim ∼ prop ∝ propto ∝ \
            in ∈ !in ∉ notin ∉ sub ⊂ subset ⊂ sup ⊃ supset ⊃ sube ⊆ subseteq ⊆ supe ⊇ supseteq ⊇ !sub ⊄ notsubset ⊄ !sup ⊅ notsupset ⊅ \
            !sube ⊈ notsubseteq ⊈ !supe ⊉ notsupseteq ⊉ !-= ≢ notequiv ≢ not ¬ neg ¬ => ⇒ implies ⇒ <=> ⇔ iff ⇔ AA ∀ forall ∀ EE ∃ exists ∃ \
            _|_ ⊥ bot ⊥ TT ⊤ top ⊤ |-- ⊢ vdash ⊢ |== ⊨ models ⊨ uarr ↑ uparrow ↑ darr ↓ downarrow ↓ rarr → rightarrow → -> → to → >-> ↣ \
            rightarrowtail ↣ ->> ↠ twoheadrightarrow ↠ >->> ⤖ twoheadrightarrowtail ⤖ |-> ↦ mapsto ↦ larr ← leftarrow ← harr ↔ leftrightarrow ↔ \
            rArr ⇒ Rightarrow ⇒ lArr ⇐ Leftarrow ⇐ dArr ⇓ Downarrow ⇓ hArr ⇔ Leftrightarrow ⇔ rightleftharpoons ⇌ |: | :|: | :| | \
            int ∫ oint ∮ del ∂ partial ∂ grad ∇ nabla ∇ +- ± pm ± -+ ∓ mp ∓ O/ ∅ emptyset ∅ oo ∞ infty ∞ ... … ldots … :. ∴ therefore ∴ \
            :' ∵ because ∵ ' ′ prime ′ /_ ∠ angle ∠ /_\\ △ triangle △ frown ⌢ diamond ⋄ square □ cdots ⋯ vdots ⋮ ddots ⋱ |__ ⌊ lfloor ⌊ \
            __| ⌋ rfloor ⌋ |~ ⌈ lceiling ⌈ ~| ⌉ rceiling ⌉ CC ℂ NN ℕ QQ ℚ RR ℝ ZZ ℤ - − dim dim mod mod lub lub glb glb";
        const UNDER: &str = "sum ∑ prod ∏ ^^^ ⋀ bigwedge ⋀ vvv ⋁ bigvee ⋁ nnn ⋂ bigcap ⋂ uuu ⋃ bigcup ⋃ lim lim Lim Lim min min max max";
        const FUNS: &str = "sin cos tan sinh cosh tanh cot sec csc arcsin arccos arctan arcsec arccsc arccot coth sech csch exp log ln det gcd lcm Sin Cos Tan \
            Arcsin Arccos Arctan Sinh Cosh Tanh Cot Sec Csc Log Ln f g";
        const LEFT: &str = "( ( [ [ { { left( ( left[ [ (: ⟨ << ⟨ langle ⟨";
        const RIGHT: &str = ") ) ] ] } } right) ) right] ] :) ⟩ >> ⟩ rangle ⟩";
        const ONE: &str = "sqrt hat bar overline vec dot ddot tilde overarc overparen ul underline ubrace underbrace obrace overbrace cancel abs Abs norm floor ceil bb \
            mathbf sf mathsf bbb mathbb cc mathcal tt mathtt fr mathfrak sfit bbsf bbcc bbfr bbit bbsfit bold italic mathit";
        const TWO: &str = "frac root stackrel overset underset color class id";
        let mut all = vec![("{:", Left, ""), (":}", Right, ""), ("and", Word, "and"), ("or", Word, "or"), ("if", Word, "if"), ("text", Quoted, ""), ("mbox", Quoted, "")];
        all.extend([("dx", D, "x"), ("dy", D, "y"), ("dz", D, "z"), ("dt", D, "t"), ("\\ ", Space, "0.5em"), ("quad", Space, "1em"), ("qquad", Space, "2em")]);
        all.extend([("enspace", Space, "0.5em"), ("thinspace", Space, "0.17em")]);
        for (list, kind) in [(IDS, Id), (OPS, Op), (UNDER, Under), (LEFT, Left), (RIGHT, Right)] {
            let words: Vec<&str> = list.split_whitespace().collect();
            all.extend(words.chunks_exact(2).map(|w| (w[0], kind, w[1])));
        }
        for (list, kind) in [(FUNS, Fun), (ONE, One), (TWO, Two)] {
            all.extend(list.split_whitespace().map(|w| (w, kind, w)));
        }
        all.sort_by_key(|(name, ..)| std::cmp::Reverse(name.len()));
        all
    })
}

pub(crate) fn node(name: &str, children: Vec<Element>) -> Element {
    Element { name: name.into(), attrs: Vec::new(), children: children.into_iter().map(Node::Element).collect() }
}

pub(crate) fn leaf(name: &str, text: &str) -> Element {
    Element { name: name.into(), attrs: Vec::new(), children: vec![Node::Text(text.into())] }
}

pub(crate) fn with_attr(mut e: Element, name: &str, value: &str) -> Element {
    e.attrs.push((name.into(), value.into()));
    e
}

/// An AsciiMath formula as MathML.
pub fn asciimath(source: &str) -> Element {
    let mut parser = Parser { rest: source, depth: 0 };
    let mut all = Vec::new();
    loop {
        all.extend(parser.expression(false));
        // A closing bracket with nothing to close is written as it is.
        match parser.next() {
            Some(Token::Name(_, _, text)) => all.push(leaf("mo", text)),
            Some(_) => {}
            None => break,
        }
    }
    node("math", all)
}

/// How deep brackets and commands are followed: past it their signs are written one after another.
const DEEPEST: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token<'a> {
    Name(&'static str, Kind, &'static str),
    Number(&'a str),
    Letter(&'a str),
    Other(&'a str),
    Quote,
}

struct Parser<'a> {
    rest: &'a str,
    depth: usize,
}

impl<'a> Parser<'a> {
    /// The next token and its length, spaces before it passed over.
    fn token(&mut self) -> Option<(Token<'a>, usize)> {
        self.rest = self.rest.trim_start();
        let mut s = self.rest;
        // \alpha is alpha.
        let slash = usize::from(s.starts_with('\\') && !s[1..].starts_with(['\\', ' ']) && s.len() > 1);
        s = &s[slash..];
        let first = s.chars().next()?;
        if first == '"' {
            return Some((Token::Quote, slash + 1));
        }
        if first.is_ascii_digit() {
            let digits = |t: &str| t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let mut n = digits(s);
            if s[n..].starts_with('.') && digits(&s[n + 1..]) > 0 {
                n += 1 + digits(&s[n + 1..]);
            }
            return Some((Token::Number(&s[..n]), slash + n));
        }
        if let Some(&(name, kind, text)) = names().iter().find(|(name, ..)| s.starts_with(name)) {
            return Some((Token::Name(name, kind, text), slash + name.len()));
        }
        let one = &s[..first.len_utf8()];
        Some((if first.is_alphabetic() { Token::Letter(one) } else { Token::Other(one) }, slash + one.len()))
    }

    fn next(&mut self) -> Option<Token<'a>> {
        let (token, len) = self.token()?;
        self.rest = &self.rest[len..];
        Some(token)
    }

    fn peek(&mut self) -> Option<Token<'a>> {
        self.token().map(|(t, _)| t)
    }

    /// Takes the sign when it comes next and is no part of a longer name.
    fn takes(&mut self, sign: &str) -> bool {
        let here = matches!(self.peek(), Some(Token::Other(o)) if o == sign);
        if here {
            self.next();
        }
        here
    }

    /// Everything up to a closing bracket or the end, or in | | up to the closing |.
    fn expression(&mut self, bars: bool) -> Vec<Element> {
        let mut out: Vec<Element> = Vec::new();
        while let Some(token) = self.peek() {
            if matches!(token, Token::Name(_, Kind::Right, _)) {
                break;
            }
            // After an operator or a comma a | opens; after anything else it closes.
            const OPENS: &str = "+−±∓=≠<>≤≥≡≈≅∼,:×⋅∗÷∧∨∩∪∈→⇒⇔∘⊕⊗∑∏";
            if bars && token == Token::Other("|") && out.last().is_some_and(|e| e.name != "mo" || !OPENS.contains(&e.text())) {
                break;
            }
            let mut one = self.scripted();
            // a/b/c is a fraction in a fraction: past a few, the sign is written as it is.
            for _ in 0..8 {
                if !self.takes("/") {
                    break;
                }
                let under = if self.rest.starts_with('-') {
                    self.next();
                    let value = self.scripted();
                    node("mrow", vec![leaf("mo", "−"), value])
                } else {
                    self.scripted()
                };
                one = node("mfrac", vec![bare(one), bare(under)]);
            }
            out.push(one);
        }
        out
    }

    /// A simple expression with what is lowered and raised at it; a function also with its argument.
    fn scripted(&mut self) -> Element {
        let token = self.peek();
        let limits = matches!(token, Some(Token::Name(_, Kind::Under, _))) || matches!(token, Some(Token::Name("ubrace" | "underbrace" | "obrace" | "overbrace", ..)));
        let function = match token {
            Some(Token::Name(name, Kind::Fun, _)) => Some(name),
            _ => None,
        };
        let mut one = match function {
            Some(name) => {
                self.next();
                leaf("mi", name)
            }
            None => self.simple(),
        };
        let (mut sub, mut sup) = (None, None);
        for _ in 0..2 {
            if sub.is_none() && self.takes("_") {
                sub = Some(bare(self.simple()));
            } else if sup.is_none() && self.takes("^") {
                sup = Some(bare(self.simple()));
            }
        }
        one = match (sub, sup) {
            (Some(a), Some(b)) => node(if limits { "munderover" } else { "msubsup" }, vec![one, a, b]),
            (Some(a), None) => node(if limits { "munder" } else { "msub" }, vec![one, a]),
            (None, Some(b)) => node(if limits { "mover" } else { "msup" }, vec![one, b]),
            (None, None) => one,
        };
        let Some(name) = function else { return one };
        let applied = match self.peek() {
            None | Some(Token::Name(_, Kind::Right, _)) | Some(Token::Other("/" | "|" | "," | "_" | "^")) => false,
            Some(Token::Name(open, Kind::Left, _)) if name.len() == 1 => open == "(",
            _ => name.len() > 1,
        };
        if !applied || self.depth >= DEEPEST {
            return one;
        }
        self.depth += 1;
        let of = self.scripted();
        self.depth -= 1;
        node("mrow", vec![one, of])
    }

    /// One sign, a bracketed group, or a command with its arguments.
    fn simple(&mut self) -> Element {
        let start = self.rest;
        let Some(token) = self.next() else { return node("mrow", Vec::new()) };
        let deep = self.depth >= DEEPEST;
        self.depth += 1;
        let made = match token {
            Token::Number(n) => leaf("mn", n),
            Token::Letter(l) => leaf("mi", l),
            Token::Quote => {
                let end = self.rest.find('"').unwrap_or(self.rest.len());
                let text = &self.rest[..end];
                self.rest = self.rest.get(end + 1..).unwrap_or("");
                leaf("mtext", text)
            }
            Token::Other("|") if !deep => self.bars(),
            Token::Other(o) => leaf("mo", o),
            Token::Name(_, kind, text) => match kind {
                Kind::Id => leaf("mi", text),
                Kind::Op | Kind::Under | Kind::Fun => leaf("mo", text),
                Kind::Word => leaf("mtext", &format!(" {text} ")),
                Kind::Space => with_attr(node("mspace", Vec::new()), "width", text),
                Kind::D => node("mrow", vec![leaf("mi", "d"), leaf("mi", text)]),
                Kind::Quoted => leaf("mtext", self.raw()),
                Kind::Left if deep => leaf("mo", text),
                Kind::Left => {
                    let inner = self.expression(false);
                    let close = match self.peek() {
                        Some(Token::Name(_, Kind::Right, close)) => {
                            self.next();
                            close
                        }
                        _ => "",
                    };
                    group(text, inner, close)
                }
                Kind::Right => {
                    // Nothing to take: the bracket belongs to what is round this.
                    self.rest = start;
                    node("mrow", Vec::new())
                }
                _ if deep => leaf("mtext", text),
                Kind::One => self.one(text),
                Kind::Two => self.two(text),
            },
        };
        self.depth -= 1;
        made
    }

    /// The raw text of a (…), […] or {…} argument.
    fn raw(&mut self) -> &'a str {
        let s = self.rest.trim_start();
        let close = match s.chars().next() {
            Some('(') => ')',
            Some('[') => ']',
            Some('{') => '}',
            Some('"') => '"',
            _ => return "",
        };
        let end = s[1..].find(close).map_or(s.len(), |k| k + 1);
        self.rest = s.get(end + 1..).unwrap_or("");
        &s[1..end]
    }

    /// |…| after its first |: an absolute value or a determinant; a | with no other is a sign alone.
    fn bars(&mut self) -> Element {
        if self.rest.trim_start().starts_with([',', ')', ']', '}']) || self.rest.trim().is_empty() {
            return leaf("mo", "∣");
        }
        let inner = self.expression(true);
        if self.takes("|") {
            return group("|", inner, "|");
        }
        node("mrow", std::iter::once(leaf("mo", "∣")).chain(inner).collect())
    }

    fn one(&mut self, name: &str) -> Element {
        let of = bare(self.simple());
        let fenced = |open: &str, of: Element, close: &str| node("mrow", vec![leaf("mo", open), of, leaf("mo", close)]);
        let face = match name {
            "sqrt" => return node("msqrt", vec![of]),
            "abs" | "Abs" => return fenced("|", of, "|"),
            "norm" => return fenced("‖", of, "‖"),
            "floor" => return fenced("⌊", of, "⌋"),
            "ceil" => return fenced("⌈", of, "⌉"),
            "cancel" => return with_attr(node("menclose", vec![of]), "notation", "updiagonalstrike"),
            "ul" | "underline" => return node("munder", vec![of, leaf("mo", "\u{332}")]),
            "ubrace" | "underbrace" => return node("munder", vec![of, leaf("mo", "⏟")]),
            "bb" | "mathbf" | "bold" | "bbit" => "bold",
            "bbb" | "mathbb" => "double-struck",
            "cc" | "mathcal" | "bbcc" => "script",
            "fr" | "mathfrak" | "bbfr" => "fraktur",
            "sf" | "mathsf" | "sfit" | "bbsf" | "bbsfit" => "sans-serif",
            "tt" | "mathtt" => "monospace",
            "italic" | "mathit" => return of,
            _ => {
                let sign = match name {
                    "hat" => "^",
                    "bar" | "overline" => "¯",
                    "vec" => "→",
                    "dot" => ".",
                    "ddot" => "..",
                    "tilde" => "~",
                    "obrace" | "overbrace" => "⏞",
                    _ => "⏜",
                };
                return node("mover", vec![of, leaf("mo", sign)]);
            }
        };
        with_attr(node("mstyle", vec![of]), "mathvariant", face)
    }

    fn two(&mut self, name: &str) -> Element {
        if ["color", "class", "id"].contains(&name) {
            self.raw();
            return self.simple();
        }
        let a = bare(self.simple());
        let b = bare(self.simple());
        match name {
            "frac" => node("mfrac", vec![a, b]),
            "root" => node("mroot", vec![b, a]),
            "underset" => node("munder", vec![b, a]),
            _ => node("mover", vec![b, a]),
        }
    }
}

/// The argument of a command, a fraction or a script without the brackets that only hold it together.
fn bare(mut e: Element) -> Element {
    if e.name != "mrow" || e.element_children().any(|c| c.name == "mtable") {
        return e;
    }
    let is = |n: Option<&Node>, signs: &str| matches!(n, Some(Node::Element(m)) if m.name == "mo" && m.attr("fence").is_some() && signs.contains(&m.text()));
    if is(e.children.last(), ")]}") {
        e.children.pop();
    }
    if is(e.children.first(), "([{") {
        e.children.remove(0);
    }
    e
}

/// A bracketed group, as a matrix when its content is rows.
fn group(open: &str, inner: Vec<Element>, close: &str) -> Element {
    let fence = |sign: &str| (!sign.is_empty()).then(|| with_attr(leaf("mo", sign), "fence", "true"));
    let inner = match matrix(&inner, open, close) {
        Some(table) => vec![table],
        None => inner,
    };
    node("mrow", fence(open).into_iter().chain(inner).chain(fence(close)).collect())
}

/// [a,b],[c,d]: rows in the same brackets with commas between them and as many cells in each.
fn matrix(inner: &[Element], open: &str, close: &str) -> Option<Element> {
    let comma = |e: &Element| e.name == "mo" && e.text() == ",";
    let mut rows = Vec::new();
    let mut brackets = None;
    for (n, e) in inner.iter().enumerate() {
        if n % 2 == 1 {
            if !comma(e) {
                return None;
            }
            continue;
        }
        let kids: Vec<&Element> = e.element_children().collect();
        let [first, cells @ .., last] = &kids[..] else { return None };
        let pair = (first.text(), last.text());
        let row = e.name == "mrow" && first.attr("fence").is_some() && last.attr("fence").is_some() && ["()", "[]"].contains(&format!("{}{}", pair.0, pair.1).as_str());
        if !row || cells.is_empty() || brackets.get_or_insert_with(|| pair.clone()) != &pair {
            return None;
        }
        let cells: Vec<Element> = cells.split(|c| comma(c)).map(|c| node("mtd", c.iter().map(|&c| c.clone()).collect())).collect();
        rows.push(cells);
    }
    let columns = rows.first()?.len();
    // {(1,2),(3,4)} is a set of pairs.
    let pairs = open == "{" && close == "}" && brackets.is_some_and(|b| b.0 == "(");
    if inner.len() % 2 == 0 || pairs || rows.iter().any(|r| r.len() != columns) || (rows.len() == 1 && columns == 1) {
        return None;
    }
    Some(node("mtable", rows.into_iter().map(|r| node("mtr", r)).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(inner: &str) -> String {
        latex(&crate::docx::read_xml(&format!("<math>{inner}</math>")).unwrap()).unwrap()
    }

    fn ascii(source: &str) -> String {
        latex(&asciimath(source)).unwrap()
    }

    #[test]
    fn a_mathml_file_is_known_by_its_first_element() {
        assert!(is_mathml(b"<?xml version=\"1.0\"?>\n<!-- x --><!DOCTYPE math>\n<m:math xmlns:m=\"u\"/>"));
        assert!(!is_mathml(b"<html><math/></html>") && !is_mathml(b"math") && !is_mathml(b"<?xml"));
    }

    #[test]
    fn mathml_becomes_latex() {
        for (mathml, latex) in [
            ("<mfrac><mn>1</mn><msqrt><mi>x</mi><mo>+</mo><mn>2</mn></msqrt></mfrac>", "\\frac{1}{\\sqrt{x+2}}"),
            ("<mroot><mi>x</mi><mn>3</mn></mroot>", "\\sqrt[{3}]{x}"),
            ("<msubsup><mi>x</mi><mn>1</mn><mn>2</mn></msubsup>", "x_{1}^{2}"),
            ("<msup><mrow><mi>a</mi><mi>b</mi></mrow><mn>2</mn></msup>", "{ab}^{2}"),
            ("<msup><mi>f</mi><mo>″</mo></msup><mi>sin</mi><mo>\u{2061}</mo><mi>x</mi>", "f''\\sin x"),
            ("<munder><mi>lim</mi><mi>n</mi></munder><munder><mi>B</mi><mi>n</mi></munder>", "\\lim _{n}\\underset{n}{B}"),
            ("<mo>(</mo><mfrac linethickness=\"0pt\"><mi>n</mi><mi>k</mi></mfrac><mo>)</mo>", "\\binom{n}{k}"),
            ("<mo>[</mo><mtable><mtr><mtd><mn>1</mn></mtd><mtd/></mtr></mtable><mo>]</mo>", "\\left[\\begin{array}{cc}1 & {}\\end{array}\\right]"),
            ("<mmultiscripts><mi>C</mi><mn>1</mn><none/><mprescripts/><mn>6</mn><mn>14</mn></mmultiscripts>", "{}_{6}^{14}C_{1}"),
            ("<mi>𝐱</mi><mi>ℝ</mi><mi>𝛼</mi><mn>𝟙</mn>", "\\mathbf{x}\\mathbb{R}α\\mathbb{1}"),
            ("<mtext>5% off</mtext>", "\\text{5}\\%\\text{ off}"),
            ("<msup><mi>x</mi><mtext>\u{a0}</mtext></msup><mrow><mi>a</mi><mspace width=\"1em\"/></mrow><mo>〚</mo>", "xa\\quad ⟦"),
            ("<mover><mi>a</mi><mo>︷</mo></mover><mover><mi>x</mi><mo>\u{20db}</mo></mover><munder><mi>x</mi><mo>¨</mo></munder>", "\\overbrace{a}\\overset{⋅⋅⋅}{x}\\underset{..}{x}"),
            ("<mtext>subject</mtext><mtext>\u{2009}</mtext><mtext>to\u{a0}</mtext><mtext>\u{2009}</mtext><mi>y</mi><mtext>\u{2009}</mtext><mo>=</mo>", "\\text{subject}\\ \\text{to }\\ y="),
            ("<mphantom><mi>x</mi></mphantom><semantics><mi>y</mi><annotation>z</annotation></semantics>", "y"),
        ] {
            assert_eq!(of(mathml), latex, "{mathml}");
        }
    }

    #[test]
    fn a_file_gives_its_formulas_and_named_characters() {
        let read = read(b"<math display=\"block\"><mi>a</mi><mo>&InvisibleTimes;</mo><mi>b</mi><mo>&le;</mo><mi>c</mi><mo>&lt;</mo><mi>d</mi></math>").unwrap();
        assert_eq!(read.formulas[0].rows, ["\\(ab≤c<d\\)"]);
        assert!(super::read(b"<math><apply><plus/><ci>x</ci></apply></math>").unwrap_err().contains("Content MathML"));
        assert!(super::read(b"<math/>").is_err() && super::read(b"<math><mi>x</math>").is_err());
    }

    #[test]
    fn asciimath_follows_its_grammar() {
        for (source, latex) in [
            ("sum_(i=1)^n i^3=((n(n+1))/2)^2", "\\sum _{i=1}^{n}i^{3}={(\\frac{n(n+1)}{2})}^{2}"),
            ("sqrt sqrt root(3)(x)", "\\sqrt{\\sqrt{\\sqrt[{3}]{x}}}"),
            ("sin^2 x/2", "\\frac{\\sin^{2}x}{2}"),
            ("[[a,b],[c,d]]", "\\left[\\begin{array}{cc}a & b\\\\ c & d\\end{array}\\right]"),
            ("{(1,2),(3,4)}", "\\{(1,2),(3,4)\\}"),
            ("{(x,if x>0),(0,):}", "\\left\\{\\begin{array}{cc}x & \\text{ if }x>0\\\\ 0 & {}\\end{array}\\right."),
            ("|x+|y||", "|x+|y||"),
            ("{x | x<=1}", "\\{x|x≤1\\}"),
            ("\\alpha/beta", "\\frac{α}{β}"),
            ("1/-2", "\\frac{1}{-2}"),
            ("\"a b\" 3.14.", "\\text{a b}3.14."),
            ("bb(x) hat(ab) vec v", "\\mathbf{x}\\widehat{ab}\\vec{v}"),
            ("f(x)/g(x) dx", "\\frac{f(x)}{g(x)}dx"),
            ("(a", "(a"),
            ("a)b", "a)b"),
        ] {
            assert_eq!(ascii(source), latex, "{source}");
        }
        // Nothing nests without end.
        for sign in ["(", "|", "sqrt", "sin ", "x/", "_^", "{:"] {
            let _ = latex(&asciimath(&sign.repeat(4000)));
        }
        let _ = latex(&asciimath(&"(x/x/x/x/x/x/x/x/x/".repeat(400)));
        assert!(latex(&crate::docx::read_xml(&format!("<math>{}<mi>x</mi>{}</math>", "<msqrt>".repeat(40), "</msqrt>".repeat(40))).unwrap()).is_err());
        let deep = |name: &str| format!("<{name}>").repeat(250) + "<mi>x</mi>" + &format!("</{name}>").repeat(250);
        for name in ["mfrac", "msqrt", "msup", "mover", "mfenced", "mtable", "mmultiscripts", "menclose", "mrow"] {
            let _ = latex(&crate::docx::read_xml(&format!("<math>{}</math>", deep(name))).unwrap());
        }
    }

    #[test]
    fn asciimath_text_has_its_formulas_between_backquotes() {
        let read = read_asciimath("A & `x/2` b\nc \\` d\n\n`y`\n\nlone ` mark\n".as_bytes());
        let html = read.html.replace(&read.placeholder(0), "X").replace(&read.placeholder(1), "Y");
        assert_eq!(html, "<p>A &amp; X b c ` d</p>\n<p>Y</p>\n<p>lone ` mark</p>\n");
        assert!(!read.formulas[0].display && read.formulas[1].display);
        assert_eq!(read_asciimath(b"x=1\n\ny=2\n").formulas.len(), 2);
    }
}
