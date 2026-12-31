//! A matrix that stands in a cell of another one (BrailleCraft's own; the table layout holds no table in a table). The
//! outer matrix takes the inner one's rows and columns as its own: its row is as many lines deep as the inner matrix, and
//! the inner brackets stand on each of these lines, as they do for a matrix alone.

/// A piece of the text: a code's name, or the bytes between codes.
#[derive(Clone)]
enum Part {
    Code(Vec<u8>),
    Text(Vec<u8>),
    Matrix(Matrix),
}

type Cell = Vec<Part>;

/// A matrix by its rows of cells, and what stands at its left and right.
#[derive(Clone, Default)]
struct Matrix {
    left: Cell,
    right: Cell,
    rows: Vec<Vec<Cell>>,
}

const START: &[u8] = b"htbs;m";
const END: &[u8] = b"htbe";

/// The text with every matrix in a matrix made part of the outer one.
pub fn flattened(text: Vec<u8>) -> Vec<u8> {
    let parts = parts(&text);
    let mut depth = 0usize;
    let nested = parts.iter().any(|p| match p {
        Part::Code(c) if c == START => {
            depth += 1;
            depth > 1
        }
        Part::Code(c) if c == END => {
            depth = depth.saturating_sub(1);
            false
        }
        _ => false,
    });
    if !nested {
        return text;
    }
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < parts.len() {
        match &parts[at] {
            Part::Code(c) if c == START => match matrix(&parts, at + 1) {
                Some((m, end)) => {
                    write_matrix(&flat(m), &mut out);
                    at = end;
                    continue;
                }
                None => write(&parts[at], &mut out),
            },
            p => write(p, &mut out),
        }
        at += 1;
    }
    out
}

fn parts(text: &[u8]) -> Vec<Part> {
    let mut out = Vec::new();
    let mut plain = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let end = if text[at] == 0x1c { text[at..].iter().position(|&b| b == 0x1f) } else { None };
        if let Some(end) = end {
            if !plain.is_empty() {
                out.push(Part::Text(std::mem::take(&mut plain)));
            }
            out.push(Part::Code(text[at + 1..at + end].to_vec()));
            at += end + 1;
        } else {
            // A character may be two bytes, the second of any value.
            let len = if crate::internal::is_first_byte(text[at]) { 2 } else { 1 };
            plain.extend_from_slice(&text[at..(at + len).min(text.len())]);
            at += len;
        }
    }
    if !plain.is_empty() {
        out.push(Part::Text(plain));
    }
    out
}

/// The matrix whose first part is at `at`, and where what follows it starts; None when it has no end.
fn matrix(parts: &[Part], mut at: usize) -> Option<(Matrix, usize)> {
    let mut rows: Vec<Vec<Cell>> = vec![vec![Vec::new()]];
    loop {
        match parts.get(at)? {
            Part::Code(c) if c == END => break,
            Part::Code(c) if c == START => {
                let (inner, end) = matrix(parts, at + 1)?;
                rows.last_mut()?.last_mut()?.push(Part::Matrix(inner));
                at = end;
                continue;
            }
            Part::Code(c) if c == b">" => rows.last_mut()?.push(Vec::new()),
            Part::Code(c) if c == b"<" => rows.push(vec![Vec::new()]),
            p => rows.last_mut()?.last_mut()?.push(p.clone()),
        }
        at += 1;
    }
    // The end of the last row starts none.
    while rows.len() > 1 && rows.last().is_some_and(|r| r.iter().all(Vec::is_empty)) {
        rows.pop();
    }
    // The brackets are cells of the first row.
    let first = rows.first_mut()?;
    if first.len() < 3 {
        return None;
    }
    let (left, right) = (first.remove(0), first.pop()?);
    Some((Matrix { left, right, rows }, at + 1))
}

/// The matrix with those in its cells taken apart.
fn flat(m: Matrix) -> Matrix {
    let columns = m.rows.iter().map(Vec::len).max().unwrap_or(0);
    let rows: Vec<Vec<Vec<Vec<Cell>>>> = m.rows.into_iter().map(|r| r.into_iter().map(grid).collect()).collect();
    let mut wide = vec![1; columns];
    for row in &rows {
        for (k, cell) in row.iter().enumerate() {
            wide[k] = cell.iter().map(Vec::len).fold(wide[k], usize::max);
        }
    }
    let mut out = Vec::new();
    for row in rows {
        for line in 0..row.iter().map(Vec::len).max().unwrap_or(1) {
            let mut cells = Vec::new();
            for (k, cell) in row.iter().enumerate() {
                let own = cell.get(line).cloned().unwrap_or_default();
                let empty = wide[k] - own.len();
                cells.extend(own);
                cells.extend(std::iter::repeat_n(Vec::new(), empty));
            }
            out.push(cells);
        }
    }
    Matrix { rows: out, ..m }
}

/// The lines and columns a cell takes: one of each, or those of the matrices in it with what stands beside them.
fn grid(cell: Cell) -> Vec<Vec<Cell>> {
    if !cell.iter().any(|p| matches!(p, Part::Matrix(_))) {
        return vec![vec![cell]];
    }
    let mut lines: Vec<Vec<Cell>> = vec![Vec::new()];
    let mut width = 0;
    let mut beside: Cell = Vec::new();
    let place = |lines: &mut Vec<Vec<Cell>>, width: &mut usize, made: Vec<Vec<Cell>>| {
        let more = made.iter().map(Vec::len).max().unwrap_or(0);
        lines.resize(lines.len().max(made.len()), Vec::new());
        for (k, line) in lines.iter_mut().enumerate() {
            line.resize(*width, Vec::new());
            line.extend(made.get(k).cloned().unwrap_or_default());
            line.resize(*width + more, Vec::new());
        }
        *width += more;
    };
    for part in cell {
        let Part::Matrix(m) = part else {
            beside.push(part);
            continue;
        };
        if !beside.is_empty() {
            place(&mut lines, &mut width, vec![vec![std::mem::take(&mut beside)]]);
        }
        let m = flat(m);
        let columns = m.rows.iter().map(Vec::len).max().unwrap_or(0);
        let made = m.rows.into_iter().map(|mut row| {
            row.resize(columns, Vec::new());
            if let Some(first) = row.first_mut() {
                *first = m.left.iter().cloned().chain(first.drain(..)).collect();
            }
            // In a column of its own the bracket stands under the one above it.
            if !m.right.is_empty() {
                row.push(m.right.clone());
            }
            row
        });
        place(&mut lines, &mut width, made.collect());
    }
    if !beside.is_empty() {
        place(&mut lines, &mut width, vec![vec![beside]]);
    }
    lines
}

fn write_code(name: &[u8], out: &mut Vec<u8>) {
    out.push(0x1c);
    out.extend_from_slice(name);
    out.push(0x1f);
}

fn write(part: &Part, out: &mut Vec<u8>) {
    match part {
        Part::Code(name) => write_code(name, out),
        Part::Text(text) => out.extend_from_slice(text),
        Part::Matrix(m) => write_matrix(m, out),
    }
}

fn write_matrix(m: &Matrix, out: &mut Vec<u8>) {
    write_code(START, out);
    m.left.iter().for_each(|p| write(p, out));
    write_code(b">", out);
    for (k, row) in m.rows.iter().enumerate() {
        if k > 0 {
            write_code(b"<", out);
        }
        for (n, cell) in row.iter().enumerate() {
            if n > 0 {
                write_code(b">", out);
            }
            cell.iter().for_each(|p| write(p, out));
        }
        if k == 0 {
            write_code(b">", out);
            m.right.iter().for_each(|p| write(p, out));
        }
    }
    write_code(END, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> String {
        let marked = |t: &str| t.replace('[', "\u{1c}").replace(']', "\u{1f}").into_bytes();
        String::from_utf8(flattened(marked(text))).unwrap().replace('\u{1c}', "[").replace('\u{1f}', "]")
    }

    #[test]
    fn a_matrix_in_a_matrix_gives_the_outer_one_its_rows() {
        let alone = "x[htbs;m](a[>]b[>])[<]c[>]d[htbe]y";
        assert_eq!(of(alone), alone.to_string());
        let inner = "[htbs;m][big]{[>]1[>]2[>][big]}[<]3[>]4[htbe]";
        assert_eq!(
            of(&format!("x[htbs;m]([>]a[>]{inner}[>])[<]5[>]6[htbe]y")),
            "x[htbs;m]([>]a[>][big]{1[>]2[>][big]}[>])[<][>][big]{3[>]4[>][big]}[<]5[>]6[>][>][htbe]y"
        );
        // Beside something else in its cell, and with no brackets of its own.
        assert_eq!(of("[htbs;m][>]2[htbs;m][>]a[>][<]b[htbe]+c[>][htbe]"), "[htbs;m][>]2[>]a[>]+c[>][<][>]b[>][htbe]");
        // One that has no end stays as it is.
        let cut = "[htbs;m]([>][htbs;m]([>]a";
        assert_eq!(of(cut), cut);
    }
}
