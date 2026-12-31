//! The marks and spaces around Chinese characters that are written out (import_chain::han_written and the imports):
//! full-width marks as the marks a braille table knows, and the spaces Pinyin and Zhuyin words need beside quotes,
//! brackets, letters and numbers. BrailleCraft's own: the character map alone writes a corner quote as "-", and the
//! rule scripts put a space before each word and nowhere else.

/// The state of the Han script (import_chain::han_start_state) for Japanese, whose tables know these marks.
const JAPANESE: i32 = 2;
const KOREAN: i32 = 3;

/// Whether typed or pasted text goes through `import_chain::han_written` for this character: a Chinese character, a
/// full-width mark, or with a document's print-to-braille `table` for Mandarin an opening quote or bracket.
pub fn is_written_out(c: char, table: &str) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{3000}'..='\u{3002}' | '\u{3008}'..='\u{3011}' | '\u{3014}'..='\u{3017}' | '\u{301d}'..='\u{301f}')
        || (matches!(c, '\u{201c}' | '\u{2018}' | '\u{ff08}') && has_words(table))
}

/// Whether the table is for Chinese written in words (Mandarin, and Mandarin as in Taiwan).
fn has_words(table: &str) -> bool {
    ["zhmpcp", "zhtwcp"].iter().any(|t| t.eq_ignore_ascii_case(table))
}

/// Whether a word that goes in after `before` needs no space before it.
pub fn begins_word(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || opens(c) || joins(c))
}

fn opens(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '<' | '\u{ab}' | '\u{2018}' | '\u{201c}' | '\u{ff08}' | '\u{ff3b}' | '\u{ff5b}' | '\u{3008}' | '\u{300a}' | '\u{300c}' | '\u{300e}' | '\u{3010}' | '\u{3014}' | '\u{3016}' | '\u{301d}')
}

/// A mark that joins the words on its two sides.
fn joins(c: char) -> bool {
    matches!(c, '-' | '/' | '\u{b7}' | '\u{2010}'..='\u{2013}' | '\u{2027}' | '\u{30fb}' | '\u{ff0d}' | '\u{ff0f}')
}

/// A mark that ends a word or a part of a sentence.
pub(crate) fn closes(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '>' | '\u{bb}' | '\u{2019}' | '\u{201d}' | '\u{3001}' | '\u{3002}' | '\u{ff01}' | '\u{ff09}' | '\u{ff0c}' | '\u{ff0e}' | '\u{ff1a}' | '\u{ff1b}' | '\u{ff1f}' | '\u{ff3d}' | '\u{ff5d}'
    )
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}')
}

/// A letter or number of a script written with spaces between words, or a sign that stands before a number.
fn is_other_word(c: char) -> bool {
    (c.is_alphanumeric() && (c as u32) < 0x0600) || matches!(c, '$' | '\u{a3}' | '\u{a5}' | '\u{20ac}' | '#' | '&' | '@' | '+' | '=' | '\u{ff10}'..='\u{ff19}' | '\u{ff21}'..='\u{ff3a}' | '\u{ff41}'..='\u{ff5a}')
}

/// A piece of running text: a code (0x1C name 0x1F), or a character.
pub(crate) enum Piece<'a> {
    Code(&'a str),
    Char(char),
}

pub(crate) fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let end = if c == '\u{1c}' { rest.find('\u{1f}').map(|n| n + 1) } else { None };
        out.push(end.map_or(Piece::Char(c), |n| Piece::Code(&rest[..n])));
        rest = &rest[end.unwrap_or(c.len_utf8())..];
    }
    out
}

/// The name in a code of running text.
pub(crate) fn name_of(code: &str) -> &str {
    &code[1..code.len() - 1]
}

/// Whether text goes on across a code: a font's or a raised or lowered part's. Another begins a paragraph, a line, an
/// item or a cell, or is something of its own.
pub fn goes_on(name: &str) -> bool {
    ["fts~", "fte~", "ps", "pe", "sb"].iter().any(|n| name.starts_with(n))
}

/// The next character after piece `i`, across codes text goes on across.
fn next_char(pieces: &[Piece], i: usize) -> Option<char> {
    for p in &pieces[i + 1..] {
        match p {
            Piece::Char(c) => return Some(*c),
            Piece::Code(code) if goes_on(name_of(code)) => {}
            Piece::Code(_) => return None,
        }
    }
    None
}

/// `text`, which goes in after `before`, with its full-width marks as the marks they stand for, and the space the wide
/// mark holds beside it. A Japanese text keeps them, but for the wide space.
pub fn marks(text: &str, state: i32, before: Option<char>) -> String {
    if !text.chars().any(|c| matches!(c, '\u{3000}'..='\u{301f}')) {
        return text.to_string();
    }
    let pieces = pieces(text);
    let mut out = String::with_capacity(text.len());
    let mut last = before;
    for (i, piece) in pieces.iter().enumerate() {
        let c = match piece {
            Piece::Code(code) => {
                out.push_str(code);
                if !goes_on(name_of(code)) {
                    last = None;
                }
                continue;
            }
            Piece::Char(c) => *c,
        };
        let (mark, space_before, space_after) = match c {
            '\u{3000}' => (' ', false, false),
            _ if state == JAPANESE => (c, false, false),
            '\u{3001}' => (',', false, true),
            '\u{3002}' => ('.', false, true),
            '\u{3008}' | '\u{300a}' => ('\u{ab}', true, false),
            '\u{3009}' | '\u{300b}' => ('\u{bb}', false, true),
            '\u{300c}' | '\u{301d}' => ('\u{201c}', false, false),
            '\u{300d}' | '\u{301e}' | '\u{301f}' => ('\u{201d}', false, false),
            '\u{300e}' => ('\u{2018}', false, false),
            '\u{300f}' => ('\u{2019}', false, false),
            '\u{3010}' | '\u{3016}' => ('[', true, false),
            '\u{3011}' | '\u{3017}' => (']', false, true),
            '\u{3014}' => ('(', true, false),
            '\u{3015}' => (')', false, true),
            _ => (c, false, false),
        };
        if space_before && !begins_word(last) {
            out.push(' ');
        }
        out.push(mark);
        last = Some(mark);
        // A Korean sentence goes on after a space; the words of the other languages bring their own.
        let more = next_char(&pieces, i).map_or(state == KOREAN && i + 1 == pieces.len(), |n| !(n.is_whitespace() || closes(n) || n == '\u{300d}' || n == '\u{300f}' || n == '\u{300b}' || n == '\u{3009}' || n == '\u{3011}' || n == '\u{3015}'));
        if space_after && more {
            out.push(' ');
            last = Some(' ');
        }
    }
    out
}

/// Stands before a word that needs no space, where the rule script puts one.
const JOINED: char = '\u{fdd0}';

/// Chinese text, which goes in after `before`, made ready for the rule scripts that write it in words: a space after a
/// word before an opening mark, a letter or a number, and `JOINED` where the word after a mark needs none.
pub fn with_word_spaces(text: &str, before: Option<char>) -> String {
    let pieces = pieces(text);
    let mut out = String::with_capacity(text.len() + 16);
    // The two characters before, the place in `out` after the last one, and whether a straight quote is open.
    let (mut last, mut last_but_one, mut after, mut quoted) = (before, None, 0, false);
    for (i, piece) in pieces.iter().enumerate() {
        let c = match piece {
            Piece::Code(code) => {
                out.push_str(code);
                if !goes_on(name_of(code)) {
                    (last, last_but_one, after, quoted) = (None, None, out.len(), false);
                }
                continue;
            }
            Piece::Char(c) => *c,
        };
        let opening = opens(c) || (c == '"' && !quoted);
        let after_han = last.is_some_and(is_han);
        let after_mark = last.is_some_and(|l| closes(l) || (l == '"' && !quoted));
        let space = if opening {
            after_han || (i == 0 && last.is_some_and(char::is_alphabetic)) || (after_mark && next_char(&pieces, i).is_some_and(is_han))
        } else if is_other_word(c) {
            after_han || (after_mark && last_but_one.is_some_and(is_han))
        } else {
            false
        };
        if space {
            out.insert(after, ' ');
        } else if is_han(c) && last.is_some_and(|l| opens(l) || (l == '"' && quoted) || (joins(l) && last_but_one.is_some_and(|b| !b.is_whitespace()))) {
            out.push(JOINED);
        }
        out.push(c);
        if c == '"' {
            quoted = !quoted;
        } else if c == '\n' {
            quoted = false;
        }
        (last_but_one, last, after) = if c == '\n' { (None, None, out.len()) } else { (last, Some(c), out.len()) };
    }
    out
}

/// The rule script's text without the spaces `JOINED` stands before.
pub fn without_joined(text: &str) -> String {
    text.replace("\u{fdd0} ", "").replace(JOINED, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_marks_become_the_marks_a_table_knows() {
        assert_eq!(marks("\u{4f60}\u{3002}\u{4f60}\u{3001}\u{597d}\u{3002}", 4, None), "\u{4f60}. \u{4f60}, \u{597d}.");
        assert_eq!(marks("\u{8bfb}\u{300a}\u{4e66}\u{300b}\u{3002}\u{300c}\u{597d}\u{300d}", 4, None), "\u{8bfb} \u{ab}\u{4e66}\u{bb}. \u{201c}\u{597d}\u{201d}");
        assert_eq!(marks("\u{3010}\u{4e66}\u{3011}", 4, Some('a')), " [\u{4e66}]");
        assert_eq!(marks("\u{ac00}\u{3002}", KOREAN, None), "\u{ac00}. ");
        // Japanese keeps its own.
        assert_eq!(marks("\u{3042}\u{3002}\u{3000}\u{300c}\u{3044}\u{300d}", JAPANESE, None), "\u{3042}\u{3002} \u{300c}\u{3044}\u{300d}");
    }

    #[test]
    fn words_have_their_spaces_beside_marks_letters_and_numbers() {
        let ready = |text: &str, before| with_word_spaces(text, before).replace(JOINED, "|");
        assert_eq!(ready("\u{8bf4}\u{201c}\u{4f60}\u{201d}\u{597d}", None), "\u{8bf4} \u{201c}|\u{4f60}\u{201d}\u{597d}");
        assert_eq!(ready("\u{8bf4}:\"\u{4f60}\"\u{597d}\"a\"", None), "\u{8bf4}: \"|\u{4f60}\"\u{597d} \"a\"");
        assert_eq!(ready("\u{7528}iPhone\u{770b}, a \u{7b2c}3\u{7ae0}", None), "\u{7528} iPhone\u{770b}, a \u{7b2c} 3\u{7ae0}");
        assert_eq!(ready("\u{7528}\u{1c}fts~b\u{1f}iPhone\u{1c}fte~b\u{1f}", None), "\u{7528} \u{1c}fts~b\u{1f}iPhone\u{1c}fte~b\u{1f}");
        assert_eq!(ready("\u{7528}\u{1c}l\u{1f}iPhone", None), "\u{7528}\u{1c}l\u{1f}iPhone");
        assert_eq!(ready("\u{5317}-\u{6d77}", None), "\u{5317}-|\u{6d77}");
        assert_eq!(ready("\u{201c}\u{597d}", Some('\u{14d}')), " \u{201c}|\u{597d}");
        assert_eq!(ready("\u{4f60}.com, 3", None), "\u{4f60}. com, 3");
    }

    #[test]
    fn typed_characters_that_are_written_out() {
        assert!(is_written_out('\u{4f60}', "") && is_written_out('\u{3002}', "") && is_written_out('\u{201c}', "ZHMPCP"));
        assert!(!is_written_out('\u{201c}', "amuebc") && !is_written_out('\u{3042}', "jakncp") && !is_written_out('a', "zhmpcp"));
    }
}
