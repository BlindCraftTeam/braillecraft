//! The banner page (Document, Embosser Setup, Emboss Banner Page; spec 04b, 25 section 4e): a side embossed once, before
//! the first copy, that says whose sheets these are. It has the document's name, the date and time and, for more than
//! one copy, the number of copies: first as lines of text, then in large print letters made of dots for sighted
//! readers, on an embosser that takes pictures. With interpoint its back is left blank.
//!
//! PORT CHOICE: the letters are BrailleCraft's own, 5 by 7 dots, and a text too long for the line goes on in a second
//! row; the reference also names the network user, which BrailleCraft leaves out.

use crate::picture::graphic_line;

/// The letters: a character and its seven rows of five dots, the leftmost dot the highest of the five bits.
const LETTERS: &[(char, [u8; 7])] = &[
    ('A', [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11]),
    ('B', [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e]),
    ('C', [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e]),
    ('D', [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e]),
    ('E', [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f]),
    ('F', [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10]),
    ('G', [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0f]),
    ('H', [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11]),
    ('I', [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e]),
    ('J', [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c]),
    ('K', [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11]),
    ('L', [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f]),
    ('M', [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11]),
    ('N', [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11]),
    ('O', [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e]),
    ('P', [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10]),
    ('Q', [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d]),
    ('R', [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11]),
    ('S', [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e]),
    ('T', [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04]),
    ('U', [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e]),
    ('V', [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04]),
    ('W', [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0a]),
    ('X', [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11]),
    ('Y', [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04]),
    ('Z', [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f]),
    ('0', [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e]),
    ('1', [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e]),
    ('2', [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f]),
    ('3', [0x1f, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0e]),
    ('4', [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02]),
    ('5', [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e]),
    ('6', [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e]),
    ('7', [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08]),
    ('8', [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e]),
    ('9', [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c]),
    ('.', [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c]),
    (',', [0x00, 0x00, 0x00, 0x00, 0x0c, 0x04, 0x08]),
    (':', [0x00, 0x0c, 0x0c, 0x00, 0x0c, 0x0c, 0x00]),
    ('-', [0x00, 0x00, 0x00, 0x1f, 0x00, 0x00, 0x00]),
    ('_', [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f]),
    ('+', [0x00, 0x04, 0x04, 0x1f, 0x04, 0x04, 0x00]),
    ('/', [0x00, 0x01, 0x02, 0x04, 0x08, 0x10, 0x00]),
    ('(', [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02]),
    (')', [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08]),
    ('!', [0x04, 0x04, 0x04, 0x04, 0x00, 0x00, 0x04]),
    ('?', [0x0e, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04]),
    ('\'', [0x0c, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00]),
    ('&', [0x0c, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0d]),
    ('#', [0x0a, 0x0a, 0x1f, 0x0a, 0x1f, 0x0a, 0x0a]),
];

/// The picture rows a line of letters takes, and the picture characters a letter takes with the gap after it.
const ROWS: usize = 3;
const WIDTH: usize = 3;
/// The most rows of large letters one text takes.
const MOST: usize = 2;

/// The banner side's lines for a page of `cells` by `lines`: `title` the document's name (its file type is left off),
/// `date` the date and time as they are to be read, `copies` the number of copies.
pub fn side(title: &str, date: &str, copies: u32, cells: u32, lines: u32) -> Vec<String> {
    let title = title.rsplit_once('.').map_or(title, |(stem, _)| if stem.trim().is_empty() { title } else { stem }).trim();
    let mut texts = vec![title.to_string(), date.trim().to_string()];
    if copies > 1 {
        texts.push(crate::tr!("{} Copies", copies));
    }
    texts.retain(|t| !t.is_empty());
    // The text lines as an embosser takes them, one character a cell.
    let mut out: Vec<String> = texts.iter().map(|t| plain(t).chars().take(cells as usize).collect()).collect();
    out.truncate(lines as usize);
    // The large letters in what the page has left, in hundredths of a millimetre (emboss::dot_geometry).
    let (_, _, text_line) = crate::emboss::dot_geometry(1);
    let (_, picture_cell, picture_row) = crate::emboss::dot_geometry(2);
    let mut left = (lines * text_line).saturating_sub(out.len() as u32 * text_line);
    let across = (cells * crate::emboss::dot_geometry(1).1 / picture_cell) as usize / WIDTH;
    for t in &texts {
        for part in wrapped(&plain(t), across) {
            let height = ROWS as u32 * picture_row;
            if left < height {
                return out;
            }
            left -= height;
            out.extend(letters(&part).into_iter().map(|r| graphic_line(2, 0, &r)));
        }
    }
    out
}

/// The date and time of a banner page, `month` from 1: "Sat Dec 26 22:49", the C library's form without its seconds.
pub fn date(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let m = (month.clamp(1, 12) - 1) as usize;
    let y = if m < 2 { year - 1 } else { year };
    let weekday = (y + y / 4 - y / 100 + y / 400 + SHIFT[m] + day as i32).rem_euclid(7) as usize;
    format!("{} {} {day:2} {hour:02}:{minute:02}", DAYS[weekday], MONTHS[m])
}

/// A text with its accents taken off and in ASCII, a space for what has no such form.
fn plain(text: &str) -> String {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    text.nfkd().filter(|c| !is_combining_mark(*c)).map(|c| if c.is_ascii_graphic() { c } else { ' ' }).collect()
}

/// A text in at most MOST rows of `across` letters, broken between words where it can be; what is left over is cut off.
fn wrapped(text: &str, across: usize) -> Vec<String> {
    let mut rest: Vec<char> = text.trim().chars().collect();
    let mut out = Vec::new();
    while !rest.is_empty() && across > 0 && out.len() < MOST {
        let at = if rest.len() <= across {
            rest.len()
        } else {
            rest[..=across].iter().rposition(|c| *c == ' ').filter(|at| *at > 0).unwrap_or(across)
        };
        out.push(rest[..at].iter().collect::<String>().trim_end().to_string());
        rest = rest[at..].iter().copied().skip_while(|c| *c == ' ').collect();
    }
    out
}

/// A line of large letters as picture rows: each letter five dots wide and seven high with a dot of room after it
/// and two under it, the dots two by three to a braille character.
fn letters(text: &str) -> Vec<String> {
    let glyphs: Vec<[u8; 7]> = text.chars().map(|c| LETTERS.iter().find(|(l, _)| *l == c.to_ascii_uppercase()).map_or([0; 7], |(_, g)| *g)).collect();
    let dot = |x: usize, y: usize| glyphs[x / 6].get(y).is_some_and(|row| x % 6 < 5 && row & (0x10 >> (x % 6)) != 0);
    (0..ROWS)
        .map(|r| {
            let row: String = (0..glyphs.len() * WIDTH)
                .map(|c| {
                    let cell = (0..6).filter(|d| dot(2 * c + d / 3, 3 * r + d % 3)).fold(0, |b, d| b | 1 << d);
                    crate::emboss::NA_CELLS[cell] as char
                })
                .collect();
            row.trim_end().to_string()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emboss::{job, job_pieces, Options, Sides};

    /// The dots of picture rows, drawn.
    fn drawn(rows: &[String]) -> Vec<String> {
        let at = |x: usize, y: usize| rows[y / 3].as_bytes().get(x / 2).is_some_and(|c| crate::picture::cell_dots(*c) & (1 << (x % 2 * 3 + y % 3)) != 0);
        (0..rows.len() * 3).map(|y| (0..12).map(|x| if at(x, y) { '#' } else { '.' }).collect()).collect()
    }

    #[test]
    fn banner_letters_are_drawn_in_dots() {
        let want = ["#...#..###..", "#...#...#...", "#...#...#...", "#####...#...", "#...#...#...", "#...#...#...", "#...#..###..", "............", "............"];
        assert_eq!(drawn(&letters("Hi")), want);
        // Every letter is known once and stands in its five columns.
        for (i, (c, g)) in LETTERS.iter().enumerate() {
            assert!(g.iter().all(|r| *r < 0x20) && g.iter().any(|r| *r != 0), "{c}");
            assert!(LETTERS[..i].iter().all(|(d, h)| d != c && h != g), "{c}");
        }
    }

    #[test]
    fn banner_has_the_name_the_date_and_the_copies() {
        let s = side("Caf\u{e9} menu.dxb", "Sat Dec 26 22:49", 3, 40, 25);
        assert_eq!(s[..3], ["Cafe menu", "Sat Dec 26 22:49", "3 Copies"]);
        assert!(s[3..].iter().all(|l| crate::picture::read_graphic_line(l).is_some_and(|(m, a, _)| (m, a) == (2, 0))));
        assert_eq!(s.len(), 3 + 3 * ROWS);
        assert_eq!(side("a.brf", "now", 1, 40, 25).len(), 2 + 2 * ROWS);
        // A page with no room for letters has the text alone; the letters stay within the page's width.
        assert_eq!(side("a.brf", "now", 1, 40, 3), ["a", "now"]);
        for cells in [10, 32, 40] {
            let rows = side("a long name that takes more than two rows of large letters", "Sat Dec 26 22:49", 1, cells, 25);
            let widest = rows.iter().filter_map(|l| crate::picture::read_graphic_line(l)).map(|(_, _, r)| r.len()).max().unwrap();
            assert!(widest * 500 <= cells as usize * 600, "{cells}: {widest}");
        }
    }

    #[test]
    fn banner_date_has_its_weekday() {
        assert_eq!(date(2026, 12, 26, 22, 49), "Sat Dec 26 22:49");
        assert_eq!(date(2024, 2, 29, 0, 5), "Thu Feb 29 00:05");
        assert_eq!(date(2000, 1, 1, 9, 0), "Sat Jan  1 09:00");
    }

    #[test]
    fn banner_goes_once_before_the_first_copy() {
        let banner = Some(side("name.brf", "now", 2, 10, 4));
        let pages = vec![Some(vec!["one".to_string()]), Some(vec!["two".to_string()]), Some(vec!["three".to_string()])];
        for interpoint in [false, true] {
            for make_up_sides in [false, true] {
                let without = Options { cells: 10, lines: 4, interpoint, make_up_sides, ..Options::default() };
                let with = Options { banner: banner.clone(), ..without.clone() };
                let head = if interpoint { "name\r\nnow\r\n2 Copies\r\n\x0c  \r\n\x0c" } else { "name\r\nnow\r\n2 Copies\r\n\x0c" };
                let head = head.replace("2 Copies", if with.letters_upper { "2 COPIES" } else { "2 copies" });
                let got = String::from_utf8(job(&with, &pages, 2)).unwrap().to_lowercase();
                assert_eq!(got, head + &String::from_utf8(job(&without, &pages, 2)).unwrap().to_lowercase());
                // On two passes the banner is a front and the blank side its back.
                if interpoint {
                    let fronts = job_pieces(&with, &pages, 1, Sides::Fronts);
                    let backs = job_pieces(&with, &pages, 1, Sides::Backs);
                    assert!(fronts.sides[0].1.starts_with(b"name") && fronts.sides[1].1.starts_with(b"one"));
                    assert!(backs.sides[0].1.starts_with(b"  ") && backs.sides[1].1.starts_with(b"two"));
                }
            }
        }
    }
}
