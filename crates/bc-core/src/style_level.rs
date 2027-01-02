//! Layout, Style Level + and Style Level - (commands 1403 and 1404) (spec 34): the
//! hierarchy level code [hlN] inside the paragraph style around the caret is raised or lowered by one; with a
//! selection, every run of [hl..] and [<] codes inside it is renumbered by the same step. Inside a table the keys
//! move the caret to the next or previous cell instead. Places are in running text (codes as 0x1C name 0x1F).

const OPEN: char = '\x1c';
const CLOSE: char = '\x1f';

/// What the command did: the running text after it, where the caret and the selection anchor stand, whether it
/// beeped, and whether the text changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub running: String,
    pub caret: usize,
    pub anchor: usize,
    pub beep: bool,
    pub changed: bool,
}

/// The name of the code at `p` (a 0x1C) up to its 0x1F, with the place after the 0x1F; None when it is not closed.
fn code_at(r: &[char], p: usize) -> Option<(String, usize)> {
    if r.get(p) != Some(&OPEN) {
        return None;
    }
    let end = r[p + 1..].iter().position(|&c| c == CLOSE)? + p + 1;
    Some((r[p + 1..end].iter().collect(), end + 1))
}

fn matches_at(r: &[char], p: usize, pat: &str, fold: bool) -> bool {
    let pat: Vec<char> = pat.chars().collect();
    p + pat.len() <= r.len()
        && pat.iter().zip(&r[p..]).all(|(a, b)| if fold { a.eq_ignore_ascii_case(b) } else { a == b })
}

/// The level number of an [hl..] code name as the search at the caret reads it (spec 34 3.1): all its digits
/// together; none, or 0, gives None.
fn all_digits(name: &str) -> Option<u32> {
    let n: u32 = name.chars().filter_map(|c| c.to_digit(10)).fold(0u32, |a, d| a.saturating_mul(10).saturating_add(d));
    (name.chars().any(|c| c.is_ascii_digit()) && n > 0).then_some(n)
}

/// The level number of an [hl..] code name as the selection pass reads it (spec 34 3.4): the digits directly after
/// "hl"; none, or 0, gives None.
fn leading_digits(name: &str) -> Option<u32> {
    let digits: String = name[2..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok().filter(|n| *n > 0)
}

/// A place `m` after the text `s..e` was replaced by `new_len` characters; a place at `s` itself stays before the
/// new text.
fn shifted(m: usize, s: usize, e: usize, new_len: usize) -> usize {
    if m == s {
        m
    } else if m >= e {
        m + new_len - (e - s)
    } else if m > s {
        s + new_len
    } else {
        m
    }
}

/// The most levels the [hi] in force at `line_start` allows, as Style Level reads it (spec 34 3.2, 8.1): the 7th
/// parameter of the last [hi] before the start of the caret's formatted line (the callers give that place, as the
/// limit is the one in force when the line was laid out), read as an unsigned byte; -1 or not given reads as 255
/// (no limit), so 0 lets no level through and 256 wraps to 0.
pub fn max_level(running: &str, line_start: usize) -> u32 {
    max_level_with(running, line_start, None)
}

/// `max_level`, with the document's styles: a [hi] among the codes of a style begun or ended before the line counts
/// as one written in the text there, as the layout reads it (the reference asks the layout for the limit in force,
/// FUN_00837a70).
pub fn max_level_with(running: &str, line_start: usize, styles: Option<&crate::engine::StyleTable>) -> u32 {
    let caret = line_start;
    let r: Vec<char> = running.chars().collect();
    let codes: std::collections::HashMap<String, (String, String)> = styles
        .map(|t| t.entries().map(|(name, begin, end)| (name.to_ascii_lowercase(), (begin, end))).collect())
        .unwrap_or_default();
    let mut m: i64 = -1;
    let hi = |name: &str, m: &mut i64| {
        if name.starts_with("hi") && name.len() == 2 || name.starts_with("hi") && !name.as_bytes()[2].is_ascii_alphabetic() {
            let params: Vec<&str> = name[2..].split(':').collect();
            *m = params.get(6).map_or(-1, |v| v.trim().parse::<i64>().unwrap_or(-1));
        }
    };
    let mut p = 0;
    while p < caret.min(r.len()) {
        if let Some((name, after)) = code_at(&r, p) {
            hi(&name, &mut m);
            let style = name.strip_prefix("es~").map(|n| (n, true)).or_else(|| name.strip_prefix("ee~").map(|n| (n, false)));
            if let Some((begin, end)) = style.and_then(|(n, _)| codes.get(&n.to_ascii_lowercase())) {
                let text = if style.is_some_and(|s| s.1) { begin } else { end };
                for code in text.split(crate::doctext::OPEN).skip(1).filter_map(|c| c.split(crate::doctext::CLOSE).next()) {
                    hi(&code.to_ascii_lowercase(), &mut m);
                }
            }
            p = after;
        } else {
            p += 1;
        }
    }
    if m == -1 {
        255
    } else {
        (m & 0xff) as u32
    }
}

/// The paragraph style open at `page_start` and the place of its start code (the page fields, spec 34
/// 8.2, A12.2 item 4): the last [es~NAME.] before the page start with no paragraph style end after it; an end of
/// any paragraph style ([ee~X.], whatever X) closes it.
pub fn page_style(running: &str, page_start: usize) -> Option<(String, usize)> {
    let r: Vec<char> = running.chars().collect();
    let mut open: Option<(String, usize)> = None;
    let mut p = 0;
    while p < page_start.min(r.len()) {
        if let Some((name, after)) = code_at(&r, p) {
            if let Some(n) = name.strip_prefix("es~").filter(|n| n.ends_with('.')) {
                open = Some((n.to_string(), p));
            } else if name.strip_prefix("ee~").is_some_and(|n| n.ends_with('.')) {
                open = None;
            }
            p = after;
        } else {
            p += 1;
        }
    }
    open
}

/// Style Level with `step` +1 or -1 (spec 34 sections 2 to 4). `has_selection` and `anchor` are the selection's;
/// `page_start` is the first place of the caret's formatted page and `page_style` the paragraph style open at it
/// (page_style); `max` is max_level. None when nothing changed and nothing beeped (never, in fact: every
/// failure beeps), so the outcome always says what to do.
pub fn change(running: &str, anchor: usize, caret: usize, has_selection: bool, step: i32, page_start: usize, page_style: Option<(String, usize)>, max: u32) -> Outcome {
    let mut r: Vec<char> = running.chars().collect();
    let len = r.len();
    let caret = caret.min(len);
    let anchor = if has_selection { anchor.min(len) } else { caret };
    let (search_start, lower) = if has_selection { (caret.min(anchor), 0) } else { (caret, page_start.min(caret)) };
    let s_mark = caret.min(anchor);
    let e_mark = has_selection.then_some(caret.max(anchor));
    let fail = |beep: bool| Outcome { running: running.to_string(), caret, anchor, beep, changed: false };

    // 2.2: backward for the paragraph style start, then forward for its end before the caret.
    let mut p_after: Option<usize> = None;
    let mut from = search_start;
    while from > lower {
        let Some(hit) = (lower..from).rev().find(|&q| matches_at(&r, q, "\x1cES~", true)) else { break };
        if let Some((name, after)) = code_at(&r, hit).filter(|(n, _)| n.starts_with("es~") && n.ends_with('.')) {
            let end_pat = format!("\x1cEE~{}", &name[3..]);
            if (after..caret).any(|q| matches_at(&r, q, &end_pat, true)) {
                return fail(true);
            }
            p_after = Some(after);
            break;
        }
        from = hit;
    }
    let p = match p_after {
        Some(p) => p,
        None => match page_style {
            Some((_, offset)) if !has_selection => match code_at(&r, offset) {
                Some((_, after)) => after,
                None => return fail(true),
            },
            _ => return fail(true),
        },
    };

    // 3.1: the level in force at the selection start and the code to change.
    let (mut level, mut found): (u32, Option<usize>) = (1, None);
    let mut from = p;
    // One that starts right at the caret counts, when text stands before it.
    while from < s_mark {
        let hit = (from..=s_mark).find_map(|q| if matches_at(&r, q, "\x1cHL", true) { Some((q, code_at(&r, q)?)) } else { None });
        let Some((q, (name, after))) = hit else { break };
        found = Some(q);
        if let Some(n) = all_digits(&name) {
            level = n;
        }
        from = after;
    }
    let mut q = found.unwrap_or(p);
    while q < s_mark {
        if matches_at(&r, q, "\x1c<\x1f", false) {
            found = Some(q);
            q += 3;
        } else {
            q += 1;
        }
    }
    let valid = |n: i64| n >= 1 && n <= i64::from(max);

    // 3.3: the edit at the caret.
    let (mut c_mark, mut a_mark, mut e_mark) = (caret, anchor, e_mark);
    let mut beep = false;
    let mut changed = false;
    // The selection pass starts after the caret's own edit (an insertion at the selection start included).
    let mut pass_from = s_mark;
    let n = i64::from(level) + i64::from(step);
    if valid(n) {
        let new: Vec<char> = format!("\x1chl{n}\x1f").chars().collect();
        let (s, e) = match found {
            Some(t) => (t, code_at(&r, t).map_or(t, |(_, after)| after)),
            None => (p, p),
        };
        r.splice(s..e, new.iter().copied());
        c_mark = shifted(c_mark, s, e, new.len());
        a_mark = shifted(a_mark, s, e, new.len());
        e_mark = e_mark.map(|m| shifted(m, s, e, new.len()));
        // A code put in right at the selection's start is read again by the pass, with the codes after it as one
        // run, as the reference's pass does (it starts at the selection's start): no second code is left beside it.
        // A code changed there is not read again (the reference would step it twice; BrailleCraft's choice).
        pass_from = if found.is_none() && s == s_mark { s } else { shifted(s_mark, s, e, new.len()).max(s + new.len()) };
        changed = true;
    } else {
        beep = true;
    }

    // 3.4: every run of [hl..] and [<] codes inside the selection.
    if let Some(mut e_pos) = e_mark {
        let mut level = level;
        let mut pos = pass_from.min(e_pos);
        loop {
            let Some(start) = (pos..e_pos).find(|&q| r[q] == OPEN) else { break };
            let (mut run_end, mut accepted) = (start, 0);
            let mut q = start;
            while q < e_pos {
                let Some((name, after)) = code_at(&r, q) else { break };
                if name.starts_with("hl") {
                    if let Some(n) = leading_digits(&name) {
                        level = n;
                    }
                } else if !name.starts_with('<') {
                    q = after;
                    break;
                }
                accepted += 1;
                run_end = after;
                q = after;
            }
            if accepted > 0 {
                let n = i64::from(level) + i64::from(step);
                let new: Vec<char> = if valid(n) {
                    format!("\x1chl{n}\x1f").chars().collect()
                } else {
                    beep = true;
                    "\x1c<\x1f".chars().collect()
                };
                r.splice(start..run_end, new.iter().copied());
                c_mark = shifted(c_mark, start, run_end, new.len());
                a_mark = shifted(a_mark, start, run_end, new.len());
                e_pos = shifted(e_pos, start, run_end, new.len());
                changed = true;
                pos = start + new.len();
            } else {
                pos = q.max(start + 1);
            }
        }
    }
    Outcome { running: r.into_iter().collect(), caret: c_mark, anchor: a_mark, beep, changed }
}

/// Inside a table, Style Level + and - move the caret to the next or previous cell of its row (spec 34 1, table
/// case): next is the cell after, with no move past the row's last cell; previous first goes to the start of the
/// current cell, then to the cell before, with no move before the row's first. None means a beep and no move.
/// The caret counts as in the table only from its first cell's start on (spec 35 7.1, the editor's strict test);
/// the cells are the table's [>] codes and the rows its [<] codes, as the table regions collect them (spec 33).
pub fn cell_move(running: &str, caret: usize, forward: bool) -> Option<usize> {
    let (start, _, _, _) = crate::table_cmd::table_at(running, caret)?;
    let first = crate::table_cmd::regions(running).into_iter().find(|t| t.holds(caret))?.first_cell_start()?;
    if caret < first {
        return None;
    }
    let r: Vec<char> = running.chars().collect();
    let end = r.len();
    // The places cells start at in the caret's row (after the table start code or a row code, and after each cell
    // code), up to the caret; the first code at or after the caret says whether a next cell follows in the row.
    let mut cells: Vec<usize> = Vec::new();
    let mut next: Option<usize> = None;
    let mut p = start;
    let mut depth = 0usize;
    while p < end.min(r.len()) {
        match code_at(&r, p) {
            Some((name, after)) => {
                if p >= caret {
                    if depth == 0 && name == ">" {
                        next = Some(after);
                    }
                    break;
                }
                if p == start || (depth == 0 && name == "<") {
                    cells = vec![after];
                } else if depth == 0 && name == ">" {
                    cells.push(after);
                } else if name.starts_with("htbs") {
                    depth += 1;
                } else if name == "htbe" {
                    depth = depth.saturating_sub(1);
                }
                p = after;
            }
            None => p += 1,
        }
    }
    let current = cells.iter().rposition(|&c| c <= caret)?;
    if forward {
        next
    } else if caret != cells[current] {
        Some(cells[current])
    } else {
        current.checked_sub(1).map(|k| cells[k])
    }
}

/// Alt+Up and Alt+Down in a table: the start of the cell above or below the caret's (the row's last one when it has
/// fewer). None outside a table, Some(None) for the first or last row: a beep (00d9f680, modes 2 and 3).
pub fn row_move(running: &str, caret: usize, down: bool) -> Option<Option<usize>> {
    let t = crate::table_cmd::regions(running).into_iter().find(|t| t.holds(caret))?;
    if caret < t.first_cell_start()? {
        return None;
    }
    let (_, Some((row, col))) = t.place(caret) else { return Some(None) };
    let Some(row) = (if down { row.checked_add(1) } else { row.checked_sub(1) }) else { return Some(None) };
    let start = |&(s, e): &(isize, usize)| if s >= 0 { s as usize } else { e };
    Some(t.rows.get(row).and_then(|r| r.get(col).or(r.last())).map(start))
}

/// Tab and Shift+Tab in a table (00d9f680, modes 0 and 1, row ends crossed): Tab goes to the start of the next cell,
/// from a row's last cell to the next row's first, and from the table's last cell to the place after the table.
/// Shift+Tab goes to the start of the caret's cell, from there to the cell before, from a row's first cell to the
/// row above's last, and from the table's first cell to the table's start. None outside a table's cells, where Tab
/// types the tab code.
pub fn tab_move(running: &str, caret: usize, back: bool) -> Option<usize> {
    let t = crate::table_cmd::regions(running).into_iter().find(|t| t.holds(caret))?;
    if caret < t.first_cell_start()? {
        return None;
    }
    let (_, Some((row, col))) = t.place(caret) else { return None };
    let start = |&(s, e): &(isize, usize)| if s >= 0 { s as usize } else { e };
    let cell = |r: usize, c: usize| t.rows.get(r).and_then(|cells| cells.get(c)).map(start);
    if back {
        let here = cell(row, col)?;
        if caret != here {
            return Some(here);
        }
        return Some(match (row, col) {
            (_, c) if c > 0 => cell(row, c - 1)?,
            (0, _) => t.start,
            (r, _) => cell(r - 1, t.rows[r - 1].len().checked_sub(1)?)?,
        });
    }
    Some(cell(row, col + 1).or_else(|| cell(row + 1, 0)).unwrap_or(t.end.min(running.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_from_cell_to_cell_and_out_of_the_table() {
        let t = "x\x1chtbs;r:0:0:b:n:c\x1fa\x1c>\x1fbb\x1c<\x1fc\x1c>\x1fd\x1chtbe\x1fy";
        let at = |needle: &str| t.find(needle).unwrap();
        let (a, b, c, d, after) = (at("a\x1c"), at("bb"), at("c\x1c"), at("d\x1c"), at("y"));
        // Outside the table, and on its start code, Tab is the tab code's.
        assert_eq!(tab_move(t, 0, false), None);
        assert_eq!(tab_move(t, after, false), None);
        assert_eq!(tab_move(t, a, false), Some(b));
        assert_eq!(tab_move(t, b + 1, false), Some(c));
        assert_eq!(tab_move(t, c, false), Some(d));
        assert_eq!(tab_move(t, d, false), Some(after));
        // Shift+Tab: the cell's own start first, then the cell before, over the row's end, and out at the start.
        assert_eq!(tab_move(t, b + 1, true), Some(b));
        assert_eq!(tab_move(t, b, true), Some(a));
        assert_eq!(tab_move(t, c, true), Some(b));
        assert_eq!(tab_move(t, a, true), Some(1));
    }

    fn run(text: &str, caret: usize, step: i32) -> Outcome {
        change(text, caret, caret, false, step, 0, None, max_level(text, caret))
    }

    #[test]
    fn the_level_code_at_the_caret_is_raised_and_lowered() {
        let t = "\x1ces~h.\x1fWords\x1cee~h.\x1f";
        let o = run(t, 10, 1);
        assert_eq!(o.running, "\x1ces~h.\x1f\x1chl2\x1fWords\x1cee~h.\x1f");
        assert_eq!((o.caret, o.beep, o.changed), (15, false, true));
        // Level - from the default level 1 gives 0: a beep and no change.
        let o = run(t, 10, -1);
        assert_eq!((o.running.as_str(), o.beep, o.changed), (t, true, false));
        let t2 = "\x1ces~h.\x1f\x1chl2\x1fWords";
        assert_eq!(run(t2, 14, 1).running, "\x1ces~h.\x1f\x1chl3\x1fWords");
        assert_eq!(run(t2, 14, -1).running, "\x1ces~h.\x1f\x1chl1\x1fWords");
        // A [<] after the last hl code is the code replaced.
        let t3 = "\x1ces~h.\x1f\x1chl2\x1fa\x1c<\x1fb";
        assert_eq!(run(t3, 17, 1).running, "\x1ces~h.\x1f\x1chl2\x1fa\x1chl3\x1fb");
    }

    #[test]
    fn a_closed_style_or_none_beeps() {
        // The style ended before the caret.
        let t = "\x1ces~h.\x1fa\x1cee~h.\x1fb";
        let o = run(t, 16, 1);
        assert_eq!((o.beep, o.changed), (true, false));
        // A character style is not a paragraph style.
        let o = run("\x1ces~b\x1fWords", 8, 1);
        assert_eq!((o.beep, o.changed), (true, false));
        // The style open at the page start is used when the page holds no start.
        let t = "\x1ces~h.\x1fone\x1cpg\x1ftwo";
        let page = page_style(t, 14);
        assert_eq!(page, Some(("h.".into(), 0)));
        let o = change(t, 16, 16, false, 1, 14, page, 255);
        assert_eq!(o.running, "\x1ces~h.\x1f\x1chl2\x1fone\x1cpg\x1ftwo");
    }

    #[test]
    fn the_maximum_comes_from_the_hi_code() {
        let t = "\x1chi1:1:0:0:0:0:2\x1f\x1ces~h.\x1f\x1chl2\x1fx";
        assert_eq!(max_level(t, 30), 2);
        let o = run(t, 30, 1);
        assert_eq!((o.beep, o.changed), (true, false));
        assert_eq!(max_level("\x1chi\x1f", 4), 255);
        assert_eq!(max_level("\x1chi1:1:0:0:0:0:256\x1f", 20), 0);
        // A [hi] among a style's codes counts where the style begins or ends.
        let styles = crate::engine::StyleTable::from_text([("1-3.", "[hi1:3:0:0:0:0:1]", "[hi]")]);
        assert_eq!(max_level_with("\x1ces~1-3.\x1fa", 10, Some(&styles)), 1);
        assert_eq!(max_level_with("\x1ces~1-3.\x1fa\x1cee~1-3.\x1fb", 20, Some(&styles)), 255);
        assert_eq!(max_level_with("\x1ces~1-3.\x1fa", 10, None), 255);
    }

    #[test]
    fn max_level_from_line_start() {
        let t = "\x1chi1:1:0:0:0:0:2\x1fone \x1chi1:1:0:0:0:0:3\x1ftwo";
        // The line starts at "one": the second [hi], after the line start and before the caret, does not count.
        let line_start = "\x1chi1:1:0:0:0:0:2\x1f".chars().count();
        assert_eq!(max_level(t, line_start), 2);
        assert_eq!(max_level(t, t.chars().count()), 3);
    }

    #[test]
    fn page_style_cleared_by_any_paragraph_end() {
        let t = "\x1ces~h.\x1fone\x1cee~q.\x1ftwo";
        assert_eq!(page_style(t, t.chars().count()), None);
        let t = "\x1ces~h.\x1fone\x1cee~b\x1ftwo";
        assert_eq!(page_style(t, t.chars().count()), Some(("h.".into(), 0)));
    }

    #[test]
    fn a_level_right_at_the_caret_changes() {
        let t = "\x1ces~h.\x1f\x1chl1\x1fOne\x1c<\x1f\x1chl2\x1fTwo";
        let o = change(t, 18, 18, false, 1, 0, None, 3);
        assert_eq!(o.running, "\x1ces~h.\x1f\x1chl1\x1fOne\x1c<\x1f\x1chl3\x1fTwo");
    }

    #[test]
    fn a_selection_that_starts_at_a_level_code_moves_it_one_step() {
        let t = "\x1ces~h.\x1f\x1chl1\x1fOne\x1c<\x1f\x1chl2\x1fTwo";
        let at = t.find("\x1chl2").unwrap();
        let up = change(t, at, t.chars().count(), true, 1, 0, None, 5);
        assert_eq!(up.running, "\x1ces~h.\x1f\x1chl1\x1fOne\x1c<\x1f\x1chl3\x1fTwo");
        assert!(up.changed && !up.beep);
        let t3 = up.running.clone();
        let down = change(&t3, at, t3.chars().count(), true, -1, 0, None, 5);
        assert_eq!(down.running, t);
    }

    #[test]
    fn a_selection_renumbers_every_code_run() {
        let t = "\x1ces~h.\x1f\x1chl1\x1fa\x1chl2\x1f\x1c<\x1fb\x1chl3\x1fc";
        let o = change(t, 7, t.chars().count(), true, 1, 0, None, 3);
        // The level at the selection start (1, no code before it) gives a new [hl2] at the caret's edit, which the
        // pass reads again with the [hl1] after it as one run: one [hl2]. Then each run inside moves up; the last
        // leaves the range and becomes [<] with a beep. (The reference's result, FUN_00837590.)
        assert_eq!(o.running, "\x1ces~h.\x1f\x1chl2\x1fa\x1chl3\x1fb\x1c<\x1fc");
        assert!(o.beep && o.changed);
        assert_eq!((o.anchor, o.caret), (7, o.running.chars().count()));
    }

    #[test]
    fn cells_move_within_a_row() {
        let t = "\x1chtbs\x1fa\x1c>\x1fb\x1c<\x1fc\x1c>\x1fd\x1chtbe\x1f";
        // After the table start: 6; cell b starts after [>] at 10; row two at 14; d at 18.
        assert_eq!(cell_move(t, 7, true), Some(10));
        assert_eq!(cell_move(t, 11, true), None);
        assert_eq!(cell_move(t, 11, false), Some(10));
        assert_eq!(cell_move(t, 10, false), Some(6));
        assert_eq!(cell_move(t, 6, false), None);
        assert_eq!(cell_move(t, 15, true), Some(18));
        assert_eq!(cell_move(t, 14, false), None);
        assert_eq!(row_move(t, 11, true), Some(Some(18)));
        assert_eq!(row_move(t, 18, false), Some(Some(10)));
        assert_eq!(row_move(t, 11, false), Some(None));
        assert_eq!(row_move(t, 15, true), Some(None));
        assert_eq!(row_move("abc", 1, true), None);
    }
}
