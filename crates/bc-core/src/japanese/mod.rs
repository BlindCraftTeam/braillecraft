//! Japanese text in kanji written in kana, as braille writes Japanese: each word by its reading, は and へ as they
//! sound, long vowels with their mark, and a space between words. BrailleCraft's own: the original leaves kanji as they
//! are, and its table has "*" for each.

mod dictionary;
mod spacing;

pub use dictionary::Dictionary;

use crate::han_marks::{closes, goes_on, name_of, pieces, Piece};

/// The dictionary's file name, in the folder of its name among the tables.
pub const FILE: &str = "words.dic";
pub const FOLDER: &str = "japanese";

/// The code that does nothing, which makes braille begin a number afresh.
pub const NOTHING: &str = "\u{1c}/\u{1f}";
/// The hard space: braille keeps the space after it, and so leaves two blanks.
pub const BLANK: &str = "\u{1c}'\u{1f}";

/// Unicode's marks round a text, and the reading printed over it (ruby), as the readers of files hand them on.
const TEXT: char = '\u{fff9}';
const READING: char = '\u{fffa}';
const END: char = '\u{fffb}';

/// `base` with the `reading` printed over it: for kanji in the marks `written` reads, else in parentheses after it.
pub fn annotated(base: &str, reading: &str) -> String {
    let (base, reading) = (base.trim(), reading.trim());
    // Dots over the characters for emphasis.
    if reading.is_empty() || reading.chars().all(|c| "・﹅﹆●○•◦、".contains(c)) {
        base.to_string()
    } else if !crate::import_chain::has_han(base) {
        format!("{base}({reading})")
    } else if reading.chars().all(is_kana) {
        format!("{TEXT}{base}{READING}{reading}{END}")
    } else {
        format!("{base}({reading})")
    }
}

/// The text without the readings `annotated` put in it.
pub fn without_readings(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut reading = false;
    for c in text.chars() {
        match c {
            TEXT => {}
            READING => reading = true,
            END => reading = false,
            c if !reading => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn has_readings(text: &str) -> bool {
    text.contains(READING)
}

/// A text file's readings as the Aozora library writes them, 山田《やまだ》 or ｜あの山《やま》, in the marks `written` reads.
pub fn aozora(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('《') {
        let (before, after) = (&rest[..at], &rest[at + '《'.len_utf8()..]);
        let reading = after.find('》').map(|end| &after[..end]).filter(|r| !r.is_empty() && r.chars().all(is_kana));
        let line = before.rfind('\n').map_or(0, |n| n + 1);
        let marked = before[line..].rfind('｜').map(|n| (line + n, line + n + '｜'.len_utf8()));
        let kanji = before.trim_end_matches(|c: char| matches!(c, '々' | '〆' | 'ヶ' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')).len();
        let (keep, base) = marked.unwrap_or((kanji, kanji));
        match reading.filter(|_| base < before.len()) {
            Some(reading) => {
                out.push_str(&before[..keep]);
                out.push_str(&annotated(&before[base..], reading));
                rest = &after[reading.len() + '》'.len_utf8()..];
            }
            None => {
                out.push_str(&rest[..at + '《'.len_utf8()]);
                rest = after;
            }
        }
    }
    out + rest
}

/// `f` with the dictionary `file` gives, which is read once and kept.
pub fn with<R>(file: impl FnOnce() -> Result<Vec<u8>, String>, f: impl FnOnce(&Dictionary) -> R) -> Result<R, String> {
    thread_local! {
        static KEPT: std::cell::RefCell<Option<Dictionary>> = const { std::cell::RefCell::new(None) };
    }
    KEPT.with(|k| {
        let mut k = k.borrow_mut();
        if k.is_none() {
            *k = Some(Dictionary::read(&file()?)?);
        }
        k.as_ref().map(f).ok_or_else(String::new)
    })
}

/// Which marks the text gets: those a Japanese document is typed with, or those the character map gives an imported one.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Marks {
    #[default]
    Japanese,
    Plain,
}

/// Running text in kana. `before` is the character it goes in after, None at a line's start or when it is not known.
pub fn written(text: &str, before: Option<char>, marks: Marks, dictionary: &Dictionary) -> String {
    // What is counted is read with its number (3 and 人 are サンニン).
    if let Some(digit) = before.filter(|b| b.is_ascii_digit() && text.starts_with(|c| is_japanese(c) && !is_kana(c))) {
        // The number stands already, so not as the one word 2 and 人 make: that is read as after another number.
        for number in [digit, '0'] {
            if let Some(rest) = written(&format!("{number}{text}"), None, marks, dictionary).strip_prefix(number) {
                return rest.to_string();
            }
        }
    }
    let mut out = String::with_capacity(text.len() * 2);
    let mut run = Run { before, marks, ..Run::default() };
    for piece in pieces(text) {
        match piece {
            Piece::Code(code) if goes_on(name_of(code)) => run.codes.push((run.text.len(), code)),
            Piece::Char(TEXT) => run.over = Some((run.text.len(), None)),
            Piece::Char(READING) => {
                if let Some(over) = &mut run.over {
                    over.1 = Some(String::new());
                }
            }
            Piece::Char(END) => {
                if let Some((start, Some(kana))) = run.over.take() {
                    run.readings.push(spacing::Reading { start, end: run.text.len(), kana });
                }
            }
            Piece::Char(c) if !c.is_control() => match &mut run.over {
                Some((_, Some(kana))) => kana.push(c),
                _ => run.text.push(c),
            },
            piece => {
                run.write(dictionary, &mut out);
                match piece {
                    Piece::Code(code) => out.push_str(code),
                    Piece::Char(c) => out.push(c),
                }
            }
        }
    }
    run.write(dictionary, &mut out);
    out
}

/// Text that goes on: a paragraph's, a line's or a cell's, with the codes for bold and the like in it.
#[derive(Default)]
struct Run<'a> {
    text: Vec<char>,
    /// Each code with the number of characters before it.
    codes: Vec<(usize, &'a str)>,
    before: Option<char>,
    marks: Marks,
    /// The readings printed over the text, and the one being read: where its text begins, and its kana.
    readings: Vec<spacing::Reading>,
    over: Option<(usize, Option<String>)>,
}

fn is_japanese(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{30ff}' | '\u{3005}'..='\u{3007}' | '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9f}')
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{30ff}')
}

impl Run<'_> {
    /// Writes the text to `out` and begins the next one, at a line's start.
    fn write(&mut self, dictionary: &Dictionary, out: &mut String) {
        let marks = self.marks;
        let Run { text, codes, before, mut readings, .. } = std::mem::replace(self, Run { marks, ..Run::default() });
        let mut codes = codes.into_iter().peekable();
        if !text.iter().any(|c| is_japanese(*c)) {
            for (i, c) in text.iter().enumerate() {
                while let Some((_, code)) = codes.next_if(|(at, _)| *at <= i) {
                    out.push_str(code);
                }
                out.push(*c);
            }
            codes.for_each(|(_, code)| out.push_str(code));
            return;
        }
        let (chars, from) = spacing::normalized(&text.iter().collect::<String>());
        for r in &mut readings {
            r.start = from.partition_point(|f| *f < r.start);
            r.end = from.partition_point(|f| *f < r.end);
        }
        let parts = spacing::parts(&chars, &readings, dictionary);
        let place = |i: usize| from.get(i).copied().unwrap_or(text.len());
        let mut last = before.filter(|c| !c.is_whitespace());
        let mut space = parts.first().is_some_and(|p| last.is_some_and(is_kana) && p.begins());
        for (i, p) in parts.iter().enumerate() {
            let (start, end) = (place(p.start), place(p.end));
            // What ends goes before the space, and what begins after it.
            while let Some((_, code)) = codes.next_if(|(at, code)| *at <= start && ends(code)) {
                out.push_str(code);
            }
            let first = p.out.chars().next();
            // The table puts a blank of its own outside 「」 and 『』.
            let quoted = marks == Marks::Japanese
                && (first.is_some_and(|f| matches!(f, '「' | '『')) || last.is_some_and(|l| matches!(l, '」' | '』')));
            if space && !quoted {
                out.push(' ');
            } else if first.is_some_and(|f| spaced(last, f, marks)) {
                // Two blanks after a sentence. The table gives a Japanese full stop one of its own.
                let sentence = last.is_some_and(|l| (l == '。' && marks == Marks::Plain) || ("?!".contains(l) && (p.begins() || matches!(first, Some('「' | '『')))));
                out.push_str(if sentence { BLANK } else { "" });
                out.push(' ');
            }
            let inner: Vec<char> = p.out.chars().collect();
            let as_long = inner.len() == end - start;
            while let Some((_, code)) = codes.next_if(|(at, code)| *at <= start || (*at < end && !as_long && !ends(code))) {
                out.push_str(code);
            }
            for (n, c) in inner.iter().enumerate() {
                while let Some((_, code)) = codes.next_if(|(at, _)| as_long && *at <= start + n) {
                    out.push_str(code);
                }
                if *c == spacing::NUMBER_SIGN {
                    out.push_str(NOTHING);
                    continue;
                }
                // Braille joins a number or letters to a kana that would read as one of theirs.
                let row = "アイウエオラリルレロ".contains(*c);
                if last.is_some_and(|l| (l.is_ascii_digit() && row) || (l.is_ascii_alphabetic() && is_kana(*c))) && !(n == 0 && space) {
                    out.push('-');
                }
                out.push(match c {
                    '。' if marks == Marks::Plain => '.',
                    '、' if marks == Marks::Plain => ',',
                    '「' | '」' | '『' | '』' if marks == Marks::Plain => '-',
                    c => *c,
                });
                last = Some(*c);
            }
            space = p.space && i + 1 < parts.len();
        }
        codes.for_each(|(_, code)| out.push_str(code));
    }
}

/// Whether the code ends what another began.
fn ends(code: &str) -> bool {
    ["fte~", "pe"].iter().any(|n| name_of(code).starts_with(n))
}

/// Whether a space comes after the mark `last`, with `next` after it. The table gives a full stop one more.
fn spaced(last: Option<char>, next: char, marks: Marks) -> bool {
    let quote = marks == Marks::Japanese && matches!(next, '「' | '『');
    last.is_some_and(|l| "。、?!・".contains(l)) && !next.is_whitespace() && !closes(next) && !quote && !"」』）〉》】〕・ー…‥".contains(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dictionary() -> Dictionary {
        Dictionary::read(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tables/japanese/words.dic")).unwrap()).unwrap()
    }

    /// Words by their readings, particles as they sound, and the spaces between words.
    #[test]
    fn kanji_become_kana_with_spaces() {
        let d = dictionary();
        for (text, kana) in [
            ("私は学校へ行きます。明日は雨です。", "ワタシワ ガッコーエ イキマス。 アシタワ アメデス。"),
            ("「はい。」と言った。「いいえ」", "「ハイ。」ト イッタ。「イイエ」"),
            ("春・夏・秋", "ハル・ ナツ・ アキ"),
            ("2026年12月31日(木)、午後3時", "2026ネン 12ガツ 31ニチ(モク)、 ゴゴ 3ジ"),
            ("二十日に十五人が来た。", "ハツカニ 15ニンガ キタ。"),
            ("2人で行く。一人の人が12人と2、3人前を", "フタリデ イク。 ヒトリノ ヒトガ 12ニント 2\u{1c}/\u{1f}3ニンマエヲ"),
            ("東京都の人口について", "トーキョートノ ジンコーニ ツイテ"),
            // A kana that would read as a digit or a letter is joined with a mark, and each of two numbers has its sign.
            ("六アール買う。ＣＤを五億枚", "6-アール カウ。 CD ヲ 5-オクマイ"),
            ("二、三日で終わる。", "2\u{1c}/\u{1f}3ニチデ オワル。"),
            // Codes for bold and the like stay at their words, and a new line ends the text before it.
            ("大\u{1c}fts~b\u{1f}事な\u{1c}fte~b\u{1f}本を\u{1c}l\u{1f}読む", "\u{1c}fts~b\u{1f}ダイジナ\u{1c}fte~b\u{1f} ホンヲ\u{1c}l\u{1f}ヨム"),
        ] {
            assert_eq!(written(text, None, Marks::Japanese, &d), kana, "{text}");
        }
        // Old and other forms of kanji.
        assert_eq!(written("髙橋の學校", None, Marks::Japanese, &d), "タカハシノ ガッコー");
        assert_eq!(written("学校", Some('ノ'), Marks::Japanese, &d), " ガッコー");
        assert_eq!(written("学校", Some(' '), Marks::Japanese, &d), "ガッコー");
        assert_eq!(written("は", Some('ー'), Marks::Japanese, &d), "ワ");
        // After a number typed before it.
        assert_eq!(written("人の本", Some('3'), Marks::Japanese, &d), "ニンノ ホン");
        assert_eq!(written("人だ", Some('2'), Marks::Japanese, &d), "ニンダ");
        assert_eq!(written("年", Some('6'), Marks::Japanese, &d), "ネン");
    }

    /// An imported file's text: the marks as the character map gives them, and two blanks after a sentence.
    #[test]
    fn imported_marks() {
        let d = dictionary();
        let got = written("本当？はい！「私」が、行く。学校だ。", None, Marks::Plain, &d);
        assert_eq!(got, "ホントー?\u{1c}'\u{1f} ハイ!\u{1c}'\u{1f} -ワタシ-ガ, イク.\u{1c}'\u{1f} ガッコーダ.");
    }

    /// Readings printed over the kanji (ruby) are taken where the dictionary has another.
    #[test]
    fn printed_readings() {
        let d = dictionary();
        let text = format!("{}の{}{}が{}った。", annotated("東京", "とうきょう"), annotated("上", "かみ"), annotated("条", "じょう"), annotated("怒", "いか"));
        assert_eq!(written(&text, None, Marks::Japanese, &d), "トーキョーノ カミジョーガ イカッタ。");
        assert_eq!(without_readings(&text), "東京の上条が怒った。");
        assert_eq!(annotated("Alice", "アリス"), "Alice(アリス)");
        assert_eq!(annotated("大事", "・・"), "大事");
        assert_eq!(aozora("私は小鳥遊《たかなし》だ。｜その他《ほか》"), format!("私は{}だ。{}", annotated("小鳥遊", "たかなし"), annotated("その他", "ほか")));
        assert_eq!(aozora("《本》を｜読む《x》"), "《本》を｜読む《x》");
    }
}
