//! Word's EQ fields: formulas written as a field's code, "EQ \f(1,2)", which Word shows with no result a reader could
//! take. Each is read as MathML and goes the way of a Word document's formulas (BrailleCraft's own; the original leaves
//! them out).

use crate::docx::Element;
use crate::mathml::{leaf, node, signs, with_attr};

/// The LaTeX source of an EQ field's formula; nothing for another field.
pub fn latex(instruction: &str) -> Option<String> {
    let code = instruction.trim();
    let code = code.get(..2).filter(|w| w.eq_ignore_ascii_case("eq")).and_then(|_| code[2..].strip_prefix(|c: char| c.is_whitespace() || c == '\\').map(|_| &code[2..]))?;
    // A picture of the formula may be named after it.
    let code = code.split("\\* ").next().unwrap_or(code);
    let mut reader = Reader { c: code.trim().chars().collect(), at: 0, depth: 0 };
    let mut all = Vec::new();
    while reader.at < reader.c.len() {
        reader.row(&mut all);
        // A bracket or a comma outside every command is written as it is.
        if let Some(&c) = reader.c.get(reader.at) {
            all.extend(signs(&c.to_string()));
            reader.at += 1;
        }
    }
    crate::mathml::latex(&node("math", all)).ok().filter(|l| !l.trim().is_empty())
}

/// The text and the reading printed over it in the field Word writes for one, EQ \\o\\ad(\\s\\up 9(reading),text).
pub fn reading(instruction: &str) -> Option<String> {
    let code = instruction.trim();
    let code = code.get(..2).filter(|w| w.eq_ignore_ascii_case("eq")).map(|_| &code[2..])?;
    let lower = code.to_ascii_lowercase();
    let (over, up) = (lower.find("\\o")?, lower.find("\\s\\up")?);
    let inside = code[up..].split_once('(').filter(|_| over < up)?.1;
    let (reading, base) = inside.split_once("),").or_else(|| inside.split_once(");"))?;
    let base = base.trim_end().strip_suffix(')')?;
    (!base.contains('\\') && crate::import_chain::has_han(base)).then(|| crate::japanese::annotated(base, reading))
}

struct Reader {
    c: Vec<char>,
    at: usize,
    depth: usize,
}

impl Reader {
    /// Reads to the comma, semicolon or bracket that ends an argument.
    fn row(&mut self, out: &mut Vec<Element>) {
        let mut text = String::new();
        // Brackets that belong to the text.
        let mut open = 0usize;
        while let Some(&c) = self.c.get(self.at) {
            match c {
                '\\' => match self.c.get(self.at + 1) {
                    Some(d) if d.is_ascii_alphabetic() => {
                        out.extend(signs(&std::mem::take(&mut text)));
                        self.at += 1;
                        self.command(out);
                    }
                    Some(&d) => {
                        text.push(d);
                        self.at += 2;
                    }
                    None => self.at += 1,
                },
                ')' | ',' | ';' if open == 0 => break,
                _ => {
                    open = match c {
                        '(' => open + 1,
                        ')' => open - 1,
                        _ => open,
                    };
                    text.push(c);
                    self.at += 1;
                }
            }
        }
        out.extend(signs(&text));
    }

    /// The letters after a backslash.
    fn word(&mut self) -> String {
        let from = self.at;
        while self.c.get(self.at).is_some_and(char::is_ascii_alphabetic) {
            self.at += 1;
        }
        self.c[from..self.at].iter().collect::<String>().to_ascii_lowercase()
    }

    fn command(&mut self, out: &mut Vec<Element>) {
        let name = self.word();
        // Its options, each with a number or, for the signs of brackets, a character.
        let mut options: Vec<(String, String)> = Vec::new();
        loop {
            while self.c.get(self.at).is_some_and(|c| c.is_whitespace()) {
                self.at += 1;
            }
            if self.c.get(self.at) != Some(&'\\') || !self.c.get(self.at + 1).is_some_and(char::is_ascii_alphabetic) {
                break;
            }
            self.at += 1;
            let option = self.word();
            let mut value = String::new();
            if matches!(option.as_str(), "lc" | "rc" | "bc" | "fc" | "vc") {
                self.at += usize::from(self.c.get(self.at) == Some(&'\\'));
                value.extend(self.c.get(self.at));
                self.at += 1;
            } else {
                while let Some(d) = self.c.get(self.at).filter(|d| d.is_ascii_digit() || **d == '-') {
                    value.push(*d);
                    self.at += 1;
                }
            }
            options.push((option, value));
        }
        let mut parts: Vec<Vec<Element>> = Vec::new();
        self.at = self.at.min(self.c.len());
        if self.c.get(self.at) == Some(&'(') && self.depth < 24 {
            self.depth += 1;
            loop {
                self.at += 1;
                let mut part = Vec::new();
                self.row(&mut part);
                parts.push(part);
                if !matches!(self.c.get(self.at), Some(',' | ';')) {
                    break;
                }
            }
            self.at = (self.at + 1).min(self.c.len());
            self.depth -= 1;
        }
        let option = |name: &str| options.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
        let mut parts = parts.into_iter();
        let mut next = || node("mrow", parts.next().unwrap_or_default());
        match name.as_str() {
            "f" => out.push(node("mfrac", vec![next(), next()])),
            "r" => {
                let (first, second) = (next(), next());
                // One argument alone is what the root is of.
                out.push(match (first.children.is_empty(), second.children.is_empty()) {
                    (_, true) => node("msqrt", vec![first]),
                    (true, false) => node("msqrt", vec![second]),
                    _ => node("mroot", vec![second, first]),
                });
            }
            // Raised or lowered beside what stands before it.
            "s" => {
                let side = if options.iter().any(|(n, _)| n == "do") { "msub" } else { "msup" };
                let base = out.pop().unwrap_or_else(|| node("mrow", Vec::new()));
                out.push(node(side, vec![base, next()]));
            }
            "i" => {
                let (low, high, of) = (next(), next(), next());
                let sign = option("fc").or(option("vc")).unwrap_or(if option("su").is_some() { "∑" } else if option("pr").is_some() { "∏" } else { "∫" });
                let side = sign == "∫" || option("in").is_some();
                let sign = leaf("mo", sign);
                out.push(match (low.children.is_empty(), high.children.is_empty()) {
                    (true, true) => sign,
                    (false, true) => node(if side { "msub" } else { "munder" }, vec![sign, low]),
                    (true, false) => node(if side { "msup" } else { "mover" }, vec![sign, high]),
                    _ => node(if side { "msubsup" } else { "munderover" }, vec![sign, low, high]),
                });
                out.push(of);
            }
            "b" => {
                let both = option("bc").and_then(|c| c.chars().next());
                let pair = both.map(|c| (c, "([{<".find(c).and_then(|k| ")]}>".chars().nth(k)).unwrap_or(c)));
                let sign = |own: Option<&str>, of: Option<char>| own.map(str::to_string).or(of.map(String::from));
                let (left, right) = (sign(option("lc"), pair.map(|p| p.0)), sign(option("rc"), pair.map(|p| p.1)));
                let (left, right) = if left.is_none() && right.is_none() { (Some("(".to_string()), Some(")".to_string())) } else { (left, right) };
                out.extend(left.map(|s| leaf("mo", &s)));
                for (k, part) in std::iter::once(next()).chain(parts.map(|p| node("mrow", p))).enumerate() {
                    if k > 0 {
                        out.push(leaf("mo", ","));
                    }
                    out.push(part);
                }
                out.extend(right.map(|s| leaf("mo", &s)));
            }
            "a" => {
                let columns = option("co").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).max(1);
                let cells: Vec<Element> = parts.map(|p| node("mtd", p)).collect();
                out.push(node("mtable", cells.chunks(columns).map(|r| node("mtr", r.to_vec())).collect()));
            }
            // Characters over each other: a sign over a letter, or an index above another beside the letter before them.
            "o" => {
                let all: Vec<Element> = parts.map(|p| node("mrow", p)).collect();
                match &all[..] {
                    [base, over] if "¯‾ˉ-_^ˆ~˜→←˙¨ˇ".contains(over.text().trim()) && !over.children.is_empty() => {
                        let sign = over.text().trim().replace('-', "¯");
                        out.push(node("mover", vec![base.clone(), leaf("mo", &sign)]));
                    }
                    [up, down] if option("al").is_some() && !out.is_empty() => {
                        let base = out.pop().unwrap_or_else(|| node("mrow", Vec::new()));
                        out.push(node("msubsup", vec![base, down.clone(), up.clone()]));
                    }
                    _ => out.extend(all),
                }
            }
            "l" => {
                for (k, part) in parts.enumerate() {
                    if k > 0 {
                        out.push(leaf("mo", ","));
                    }
                    out.push(node("mrow", part));
                }
            }
            // A box round it, and room.
            "x" => out.push(next()),
            "d" => out.push(with_attr(node("mspace", Vec::new()), "width", "0.5em")),
            _ => out.extend(parts.map(|p| node("mrow", p))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_fields_are_formulas() {
        for (code, source) in [
            (" EQ \\f(1,2)", "\\frac{1}{2}"),
            ("eq 3\\f(a+b;c) ", "3\\frac{a+b}{c}"),
            ("EQ \\r(3,x)", "\\sqrt[{3}]{x}"),
            ("EQ \\r(,x\\s\\up8(2)+1)", "\\sqrt{x^{2}+1}"),
            ("EQ \\r(x)", "\\sqrt{x}"),
            ("EQ x\\s\\do3(i)", "x_{i}"),
            ("EQ \\i\\su(i=1,n,i)", "\\sum _{i=1}^{n}i"),
            ("EQ \\i(0,1,f(x)dx)", "\\int_{0}^{1}f(x)dx"),
            ("EQ \\b\\bc\\[(\\a\\co2(1,2,3,4))", "\\left[\\begin{array}{cc}1 & 2\\\\ 3 & 4\\end{array}\\right]"),
            ("EQ \\b\\lc\\{(\\a\\al(x=1,y=2))", "\\left\\{\\begin{array}{c}x=1\\\\ y=2\\end{array}\\right."),
            ("EQ \\o(x,¯)", "\\bar{x}"),
            ("EQ C\\o\\al(3,5)", "C_{5}^{3}"),
            ("EQ \\l(a,b)\\,c", "a,b,c"),
        ] {
            assert_eq!(latex(code).as_deref(), Some(source), "{code}");
        }
        for other in ["", "EQ", "EQUATION x", "PAGE", "TOC \\o"] {
            assert_eq!(latex(other), None, "{other}");
        }
        // A broken one comes to an end.
        for sign in ["\\f(", "\\b\\bc", "\\s\\up", "(", ")", ",", "\\", "\\a\\co0("] {
            let _ = latex(&format!("EQ {}", sign.repeat(3000)));
        }
    }
}
