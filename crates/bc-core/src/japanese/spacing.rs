//! Japanese words written in kana as braille writes them, and the places braille puts a space between them. The rules
//! are libkuraji's (github.com/nishimotz/libkuraji, translator2.py and mecab_correct.py, Copyright (c) 2010-2026, Takuya
//! Nishimoto, BSD 3-Clause; tables/japanese/LICENSE.txt), which follow the Japanese braille guide Ten'yaku no Tebiki.
//! What it does only for speech and for Latin letters is left out: letters stay as they are for the braille table.

use super::dictionary::{Dictionary, Word};
use unicode_normalization::UnicodeNormalization;

/// A word on its way to kana.
#[derive(Debug, Clone, Default)]
pub struct Part {
    /// Its place in the text, in characters.
    pub start: usize,
    pub end: usize,
    /// As the dictionary has it (letters, digits and marks full-width), and as the text has it.
    wide: String,
    plain: String,
    /// The part of speech and its finer classes.
    a: String,
    b: String,
    c: String,
    d: String,
    /// The kind of inflection and the inflected form.
    kind: String,
    form: String,
    base: String,
    kana: String,
    sound: String,
    /// What is written for it.
    pub out: String,
    /// Whether a space comes after it.
    pub space: bool,
}

const SMALL: &str = "ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮヵヶ";
const MARKS: &str = ",.:;!?@#\\$%&*|+-/=<>\"'^`_~{}[]，";

fn all(s: &str, f: impl Fn(char) -> bool) -> bool {
    !s.is_empty() && s.chars().all(f)
}

fn digits(s: &str) -> bool {
    all(s, |c| c.is_ascii_digit())
}

fn letters(s: &str) -> bool {
    all(s, |c| c.is_ascii_alphabetic() || c == '\'')
}

fn number_signs(s: &str) -> bool {
    all(s, |c| "一二三四五六七八九〇零十拾百千壱参".contains(c))
}

/// Number signs written one for each digit (二〇).
fn by_place(s: &str) -> bool {
    number_signs(s) && s.chars().count() >= 2 && !s.contains(['十', '拾', '百', '千'])
}

fn len(s: &str) -> usize {
    s.chars().count()
}

fn is(s: &str, any: &[&str]) -> bool {
    any.contains(&s)
}

/// Letters, digits and marks as the dictionary has them: full-width.
fn widened(c: char) -> char {
    match c {
        ' ' => '\u{3000}',
        '-' => '\u{2212}',
        '~' => '\u{301c}',
        '\\' => '\u{ffe5}',
        '!'..='}' => char::from_u32(c as u32 + 0xfee0).unwrap_or(c),
        c => c,
    }
}

/// Old and other forms of kanji, each before the form the dictionary's words are written with.
const OLD_FORMS: &str = "\
    亞亜惡悪壓圧圍囲醫医爲為壹壱隱隠榮栄營営衞衛驛駅圓円鹽塩緣縁艷艶應応歐欧毆殴櫻桜奧奥橫横溫温穩穏假仮價価畫画會会壞壊懷懐繪絵擴拡殼殻覺覚學学嶽岳樂楽勸勧卷巻寬寛歡歓罐缶觀観關関陷陥巖巌顏顔歸帰氣気龜亀\
    僞偽戲戯犧犠舊旧據拠擧挙虛虚峽峡挾挟敎教鄕郷曉暁區区驅駆勳勲薰薫徑径惠恵溪渓經経繼継莖茎螢蛍輕軽鷄鶏藝芸擊撃缺欠儉倹劍剣圈圏檢検權権獻献縣県險険顯顕驗験嚴厳效効廣広恆恒鑛鉱號号國国黑黒碎砕濟済齋斎劑剤\
    册冊雜雑參参慘惨棧桟蠶蚕贊賛殘残絲糸齒歯兒児辭辞濕湿實実舍舎寫写釋釈壽寿收収從従澁渋獸獣縱縦肅粛處処緖緒敍叙獎奨將将燒焼稱称證証乘乗剩剰壤壌孃嬢條条淨浄狀状疊畳讓譲釀醸觸触囑嘱寢寝愼慎晉晋眞真盡尽圖図\
    粹粋醉酔隨随髓髄數数樞枢瀨瀬聲声靜静齊斉攝摂竊窃專専戰戦淺浅潛潜纖繊踐践錢銭禪禅雙双壯壮搜捜插挿爭争總総聰聡莊荘裝装騷騒增増臟臓藏蔵屬属續続墮堕體体對対帶帯滯滞臺台瀧滝擇択澤沢單単擔担膽胆團団彈弾斷断\
    癡痴遲遅晝昼蟲虫鑄鋳廳庁聽聴鎭鎮遞逓鐵鉄轉転點点傳伝黨党盜盗燈灯當当鬪闘德徳獨独讀読屆届繩縄貳弐姙妊腦脳霸覇廢廃拜拝賣売麥麦發発髮髪拔抜蠻蛮祕秘濱浜濵浜甁瓶拂払佛仏竝並變変邊辺邉辺辨弁舖舗穗穂寶宝襃褒\
    豐豊沒没飜翻槇槙滿満默黙彌弥藥薬譯訳豫予餘余與与譽誉搖揺樣様謠謡來来賴頼亂乱覽覧兩両獵猟綠緑鄰隣壘塁勵励禮礼隸隷靈霊齡齢戀恋爐炉勞労樓楼祿禄錄録灣湾髙高﨑崎桒桑曻昇𠮷吉邨村渕淵冨富嶋島凜凛燿曜栁柳槗橋\
    圡土遙遥堯尭";

/// `text` with half-width kana, full-width letters and the like as the plain characters they stand for, and the place in
/// `text` each came from.
pub fn normalized(text: &str) -> (Vec<char>, Vec<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let (mut out, mut from) = (Vec::with_capacity(chars.len()), Vec::with_capacity(chars.len()));
    let mut i = 0;
    while i < chars.len() {
        let mut end = i + 1;
        while chars.get(end).is_some_and(|c| unicode_normalization::char::is_combining_mark(*c) || matches!(c, '\u{ff9e}' | '\u{ff9f}')) {
            end += 1;
        }
        // Kana with a mark of their own for the voiced sound, and marks the plain form spells with others.
        let voiced = match chars[i] {
            _ if chars.get(i + 1) != Some(&'゛') => "",
            'あ' => "あ",
            'ワ' => "ヴァ",
            'ヱ' => "ヴェ",
            'ヲ' => "ヴォ",
            _ => "",
        };
        if !voiced.is_empty() {
            end = i + 2;
            out.extend(voiced.chars());
            from.extend(voiced.chars().map(|_| i));
        } else if end == i + 1 && matches!(chars[i], '…' | '‥' | '\u{b7}' | '\u{ff5e}' | '゛' | '゜') {
            out.push(match chars[i] {
                '\u{b7}' => '・',
                '\u{ff5e}' if i > 0 && "ゃゅょャュョ".contains(chars[i - 1]) => 'ー',
                '\u{ff5e}' => '\u{301c}',
                c => c,
            });
            from.push(i);
        } else {
            for c in chars[i..end].iter().copied().nfkc() {
                let old = if c > '\u{4e00}' { OLD_FORMS.chars().step_by(2).position(|o| o == c) } else { None };
                out.push(old.and_then(|n| OLD_FORMS.chars().nth(2 * n + 1)).unwrap_or(c));
                from.push(i);
            }
        }
        i = end;
    }
    (out, from)
}

impl Part {
    fn new(w: Word, text: &[char]) -> Part {
        let plain: String = text[w.start..w.end].iter().collect();
        let [a, b, c, d, kind, form] = w.speech;
        let mut p = Part { start: w.start, end: w.end, wide: w.written, plain, a, b, c, d, kind, form, base: w.base, kana: w.kana, sound: w.sound, ..Part::default() };
        if p.sound.chars().any(|c| matches!(c, '\u{30a0}'..='\u{30ff}')) {
            p.sound = p.sound.replace('’', "");
        }
        p.out = if w.braille.is_empty() { spelled(&p.kana, &p.sound) } else { w.braille };
        p
    }

    /// A word that leans on the one before it.
    fn leans(&self) -> bool {
        if self.a == "記号" {
            return false;
        }
        if is(&self.b, &["接頭", "接尾"]) {
            return true;
        }
        if self.a == "助動詞" && self.wide == "ない" {
            return false;
        }
        (self.a == "名詞" && self.wide == "の") || (self.a == "形容詞" && self.wide == "なく") || is(&self.a, &["助動詞", "助詞"])
    }

    fn stands(&self) -> bool {
        self.a != "記号" && !self.leans()
    }

    /// Whether a space comes before it when it is typed after a word.
    pub fn begins(&self) -> bool {
        self.stands()
    }

    fn number(&self) -> bool {
        digits(&self.out)
    }
}

/// How braille spells a word that sounds as `sound` and is spelled `kana`: as it sounds, but that a long a, i, e or o
/// keeps its vowel, and that ヂ and ヅ stay.
fn spelled(kana: &str, sound: &str) -> String {
    let kana: Vec<char> = kana.chars().collect();
    sound
        .chars()
        .enumerate()
        .map(|(i, s)| match (s, kana.get(i)) {
            ('ー', Some(k)) if "アイエオ".contains(*k) => *k,
            ('ジ', Some('ヂ')) => 'ヂ',
            ('ズ', Some('ヅ')) => 'ヅ',
            _ => s,
        })
        .collect()
}

/// The text's words with what the dictionary does not have read a character at a time.
fn read(text: &[char], dictionary: &Dictionary) -> Vec<Part> {
    let wide: String = text.iter().map(|c| widened(*c)).collect();
    let mut words = Vec::new();
    for w in dictionary.words(&wide) {
        let chars: Vec<char> = w.written.chars().collect();
        let mixed = chars.iter().any(|c| !c.is_alphanumeric()) && chars.iter().any(|c| *c != chars[0]);
        if !(w.unknown && w.speech[1] == "サ変接続" && mixed) {
            words.push(w);
            continue;
        }
        // A run of different signs: each by itself, and the letters between them together.
        let mut i = 0;
        while i < chars.len() {
            let run = chars[i..].iter().take_while(|c| c.is_alphanumeric()).count().max(1);
            let piece: String = chars[i..i + run].iter().collect();
            words.extend(dictionary.words(&piece).into_iter().map(|p| Word { start: p.start + w.start + i, end: p.end + w.start + i, ..p }));
            i += run;
        }
    }
    let mut parts: Vec<Part> = Vec::with_capacity(words.len());
    for w in words {
        let unknown = w.unknown;
        let mut p = Part::new(w, text);
        let bracket = match p.wide.as_str() {
            "＂" | "＇" => "括弧閉",
            "｀" => "括弧開",
            _ => "",
        };
        if unknown && !bracket.is_empty() {
            (p.a, p.b) = ("記号".into(), bracket.into());
            p.kana.clone_from(&p.plain);
            p.sound.clone_from(&p.plain);
            p.out.clone_from(&p.plain);
        } else if unknown && (p.b == "数" || p.b == "サ変接続") {
            for c in p.wide.chars() {
                for one in dictionary.words(&c.to_string()) {
                    p.kana += &one.kana;
                    p.sound += &one.sound;
                }
            }
            p.b = "普通名詞".into();
            p.out = spelled(&p.kana, &p.sound);
        } else if p.wide == "ー" && p.a == "名詞" && p.b == "一般" {
            if let Some(before) = parts.last_mut().filter(|b| !b.sound.is_empty()) {
                // The mark lengthens the word before it.
                for field in [&mut before.c, &mut before.d, &mut before.kind, &mut before.form] {
                    *field = "*".into();
                }
                before.base.clone_from(&before.wide);
                before.out.clone_from(&before.sound);
            }
        }
        parts.push(p);
    }
    parts
}

/// Words the dictionary has as one that braille writes as two.
const TWO: &[(&str, &[(&str, &str, &str)])] = &[
    ("について", &[("に", "ニ", ""), ("ついて", "ツイテ", "動詞")]),
    ("により", &[("に", "ニ", ""), ("より", "ヨリ", "動詞")]),
    ("による", &[("に", "ニ", ""), ("よる", "ヨル", "動詞")]),
    ("において", &[("に", "ニ", ""), ("おいて", "オイテ", "動詞")]),
    ("における", &[("に", "ニ", ""), ("おける", "オケル", "動詞")]),
    ("によって", &[("に", "ニ", ""), ("よって", "ヨッテ", "動詞")]),
    ("にとって", &[("に", "ニ", ""), ("とって", "トッテ", "動詞")]),
    ("に対して", &[("に", "ニ", ""), ("対して", "タイシテ", "動詞")]),
    ("に関して", &[("に", "ニ", ""), ("関して", "カンシテ", "動詞")]),
    ("につき", &[("に", "ニ", ""), ("つき", "ツキ", "動詞")]),
    ("という", &[("と", "ト", ""), ("いう", "イウ", "動詞")]),
    ("どうして", &[("どう", "ドー", ""), ("して", "シテ", "動詞")]),
    ("として", &[("と", "ト", ""), ("して", "シテ", "動詞")]),
    ("なくなる", &[("なく", "ナク", ""), ("なる", "ナル", "動詞")]),
    ("（日）", &[("（", "(", "記号"), ("日", "ニチ", "名詞"), ("）", ")", "記号")]),
    ("（月）", &[("（", "(", "記号"), ("月", "ゲツ", "名詞"), ("）", ")", "記号")]),
    ("（火）", &[("（", "(", "記号"), ("火", "カ", "名詞"), ("）", ")", "記号")]),
    ("（水）", &[("（", "(", "記号"), ("水", "スイ", "名詞"), ("）", ")", "記号")]),
    ("（木）", &[("（", "(", "記号"), ("木", "モク", "名詞"), ("）", ")", "記号")]),
];

fn divided(parts: Vec<Part>) -> Vec<Part> {
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        let Some((_, two)) = TWO.iter().find(|t| t.0 == p.wide) else {
            out.push(p);
            continue;
        };
        let mut start = p.start;
        for (wide, sound, a) in *two {
            let mut n = p.clone();
            (n.start, n.end) = (start, start + len(wide));
            start = n.end;
            n.wide = wide.to_string();
            n.plain = wide.replace('（', "(").replace('）', ")");
            n.kana = wide.to_string();
            n.sound = sound.to_string();
            n.out = sound.to_string();
            if !a.is_empty() {
                n.a = a.to_string();
                n.b = match *wide {
                    "（" => "括弧開",
                    "）" => "括弧閉",
                    "なる" => "自立",
                    _ if *a == "名詞" => "一般",
                    _ => "*",
                }
                .into();
            }
            if wide != &"なく" && wide != &"なる" {
                n.c = "*".into();
            }
            out.push(n);
        }
    }
    out
}

fn joined(parts: &[Part]) -> Part {
    let mut p = parts[0].clone();
    p.end = parts[parts.len() - 1].end;
    p.wide = parts.iter().map(|p| p.wide.as_str()).collect();
    p.plain = parts.iter().map(|p| p.plain.as_str()).collect();
    p.sound = parts.iter().map(|p| p.sound.as_str()).collect();
    p.kana.clone_from(&p.sound);
    p.out.clone_from(&p.sound);
    p
}

/// A number's words made one: 二, 十, 五.
fn numbers_joined(parts: Vec<Part>) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::with_capacity(parts.len());
    let mut run: Vec<Part> = Vec::new();
    for mut p in parts {
        let one_digit = len(&p.wide) == 1 && ('０'..='９').contains(&p.wide.chars().next().unwrap_or(' '));
        if p.b == "数" && p.wide == "，" && !run.is_empty() {
            out.push(joined(&std::mem::take(&mut run)));
            p.sound = ",".into();
            p.out = ",".into();
            out.push(p);
        } else if p.b == "数" && one_digit {
            p.wide.clone_from(&p.plain);
            p.out.clone_from(&p.plain);
            p.sound.clone_from(&p.plain);
            run.push(p);
        } else if p.b == "数" && !p.number() && !is(&p.wide, &["・", "万", "億", "兆", "京", "．"]) {
            run.push(p);
        } else {
            if !run.is_empty() {
                out.push(joined(&std::mem::take(&mut run)));
            }
            out.push(p);
        }
    }
    if !run.is_empty() {
        out.push(joined(&run));
    }
    out
}

enum Value {
    None,
    Number(String),
    /// Two numbers side by side, as 二、三 without its mark (二三人).
    About,
}

fn value(text: &str) -> Value {
    if !number_signs(text) {
        return Value::None;
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut result, mut before, mut digit) = (0u64, 0u64, 1u64);
    for (i, c) in chars.iter().enumerate().rev() {
        let next = chars.get(i + 1).copied().unwrap_or(' ');
        let ten = matches!(next, '十' | '拾');
        match c {
            '〇' | '零' => digit = digit.saturating_mul(10),
            '十' | '拾' => digit = 10,
            '百' => {
                if digit == 10 && ten {
                    result += digit;
                }
                digit = 100;
            }
            '千' => {
                if (digit == 10 && ten) || (digit == 100 && next == '百') {
                    result += digit;
                }
                digit = 1000;
            }
            c => {
                let n = "一二三四五六七八九".chars().position(|d| d == *c).map_or(if *c == '参' { 3 } else { 1 }, |n| n as u64 + 1);
                result = result.saturating_add(n.saturating_mul(digit));
                digit = digit.saturating_mul(10);
            }
        }
        if before > digit {
            return Value::About;
        }
        before = digit;
    }
    if matches!((digit, chars[0]), (10, '十' | '拾') | (100, '百') | (1000, '千')) {
        result += digit;
    }
    // A number of twenty digits and more is none a program counts with: its signs one by one.
    if chars.len() >= 19 && by_place(text) {
        return Value::Number(chars.iter().map(|c| "〇一二三四五六七八九".chars().position(|d| d == *c).map_or('0', |n| char::from(b'0' + n as u8))).collect());
    }
    let width = if by_place(text) { chars.len() } else { 0 };
    Value::Number(format!("{result:0width$}"))
}

fn numbers_written(parts: &mut [Part]) {
    for p in parts.iter_mut().filter(|p| p.b != "固有名詞") {
        match value(&p.wide) {
            Value::Number(n) => p.out = n,
            Value::About => {
                // 二十二三 is 二十二 or 三.
                let (at, _) = p.wide.char_indices().next_back().unwrap_or((0, ' '));
                if let (Value::Number(a), Value::Number(b)) = (value(&p.wide[..at]), value(&p.wide[at..])) {
                    p.out = format!("{a}{NUMBER_SIGN}{b}");
                }
            }
            Value::None => {}
        }
    }
}

/// Stands between two numbers that each have their own number sign in braille.
pub const NUMBER_SIGN: char = '\u{e000}';

/// Letters and the marks among them made one word.
fn letters_joined(parts: Vec<Part>) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::with_capacity(parts.len());
    let mut run: Vec<Part> = Vec::new();
    let finish = |run: &mut Vec<Part>, out: &mut Vec<Part>| {
        if run.is_empty() {
            return;
        }
        let mut p = joined(&std::mem::take(run));
        p.out.clone_from(&p.plain);
        if is(&p.plain, &[",", "]["]) {
            (p.a, p.b) = ("記号".into(), "*".into());
        } else if !is(&p.plain, &["[", "]", "[]"]) {
            (p.a, p.b) = ("名詞".into(), "アルファベット".into());
        }
        out.push(p);
    };
    for (i, p) in parts.iter().enumerate() {
        let next = parts.get(i + 1);
        let one = p.plain.as_str();
        let sign = one.starts_with([',', '+', '@', '/', '#', '$', '%', '&', '*', ';']) && all(one, |c| ",.:;!?@#\\$%&*|+-/=<>\"'^`_~".contains(c));
        let after = !run.is_empty();
        let takes = letters(one)
            || is(one, &["<", "\\"])
            || sign
            || (after && one == " " && next.is_some_and(|n| letters(&n.plain)))
            || (after && digits(one))
            || (after && len(one) >= 1 && MARKS.contains(one))
            || (!after && is(one, &["[", "]", "[]"]));
        if !takes {
            finish(&mut run, &mut out);
            out.push(p.clone());
        } else {
            run.push(p.clone());
        }
    }
    finish(&mut run, &mut out);
    out
}

const UNITS: &[&str] = &[
    "％", "%", "‰", "割", "分", "厘", "倍", "メートル", "キロ", "センチ", "ミリ", "グラム", "トン", "リットル", "ヘクタール", "アール", "秒",
    "時間", "度", "℃", "ポイント",
];

/// Whether the ・ at `i`, between two numbers, is a decimal point.
fn is_point(parts: &[Part], i: usize) -> bool {
    let wide = |i: Option<usize>| i.and_then(|i| parts.get(i)).map_or("", |p| p.wide.as_str());
    if wide(i.checked_sub(2)) == "・" || wide(Some(i + 2)) == "・" {
        return false;
    }
    let (left, right, after) = (&parts[i - 1], &parts[i + 1], parts.get(i + 2));
    if after.is_some_and(|p| p.wide.starts_with("事件")) {
        return false;
    }
    if left.out == "0" || (right.out.len() >= 2 && right.out.starts_with('0')) {
        return true;
    }
    let number = |p: &Part| p.out.parse::<u64>().unwrap_or(u64::MAX);
    let (l, r) = (number(left), number(right));
    if let Some(after) = after {
        if is(&after.wide, UNITS) || after.plain == "%" || after.sound.contains("パーセント") {
            return true;
        }
        if after.c == "助数詞" || is(&after.wide, &["万", "億", "兆", "京"]) {
            let about = r == l.saturating_add(1) || (l >= 10 && right.out.len() == 1 && r == l % 10 + 1 && left.wide.contains(['十', '拾']));
            if !about {
                return true;
            }
        }
    }
    if by_place(&left.wide) && (l > 12 || left.wide.contains(['〇', '零'])) && right.out.len() == 1 {
        return true;
    }
    if by_place(&right.wide) && l > 0 {
        let date = len(&right.wide) == 2
            && (1..=12).contains(&l)
            && (1..=31).contains(&r)
            && !(left.wide == "三" && right.wide == "一四")
            && !right.wide.contains('〇');
        return !date;
    }
    false
}

/// The days of the month that are read as words of their own.
const DAYS: &[(&str, &str)] = &[
    ("1", "ツイタチ"),
    ("2", "フツカ"),
    ("3", "ミッカ"),
    ("4", "ヨッカ"),
    ("5", "イツカ"),
    ("6", "ムイカ"),
    ("7", "ナノカ"),
    ("8", "ヨーカ"),
    ("9", "ココノカ"),
    ("10", "トオカ"),
    ("20", "ハツカ"),
];

/// One and two people, words of their own too.
const PEOPLE: &[(&str, &str)] = &[("1", "ヒトリ"), ("2", "フタリ")];

fn days(parts: Vec<Part>) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::with_capacity(parts.len());
    for (i, p) in parts.iter().enumerate() {
        let mut p = p.clone();
        if matches!(p.wide.as_str(), "日" | "人") && p.c == "助数詞" && i > 0 {
            let day = p.wide == "日";
            let before = &parts[i - 1];
            let apart = i < 2 || !(is(&parts[i - 2].wide, &["、", "・"]) || is(&parts[i - 2].out, &["\u{e000}", "."]));
            if day && is(&before.wide, &["14", "24", "十四", "一四", "二四", "二十四"]) {
                p.out = "カ".into();
            } else if let Some((_, word)) = (if day { DAYS } else { PEOPLE }).iter().find(|d| apart && d.0 == before.out) {
                out.pop();
                p.start = before.start;
                p.wide.insert_str(0, &before.wide);
                p.plain.insert_str(0, &before.plain);
                p.out = word.to_string();
                p.kana = word.to_string();
                p.sound = word.to_string();
                (p.b, p.c) = (if day { "日付" } else { "一般" }.into(), "*".into());
            }
        }
        out.push(p);
    }
    out
}

const PLAIN: &str = "カキクケコサシスセソタチツテトハヒフヘホ";
const VOICED: &str = "ガギグゲゴザジズゼゾダヂヅデドバビブベボ";

/// The last kana of `s`, voiced or not, for the marks that repeat it.
fn repeated(s: &str, voiced: bool) -> String {
    let (from, to) = if voiced { (PLAIN, VOICED) } else { (VOICED, PLAIN) };
    s.chars().next_back().map(|c| from.chars().zip(to.chars()).find(|p| p.0 == c).map_or(c, |p| p.1)).into_iter().collect()
}

/// A reading printed over the characters `start` to `end` (ruby), in kana.
#[derive(Debug)]
pub struct Reading {
    pub start: usize,
    pub end: usize,
    pub kana: String,
}

/// Hiragana as katakana.
fn katakana(c: char) -> char {
    if matches!(c, 'ぁ'..='ゖ' | 'ゝ' | 'ゞ') { char::from_u32(c as u32 + 0x60).unwrap_or(c) } else { c }
}

/// The reading of a kanji word as braille spells it: ウ after an o or u sound is the mark for a long vowel.
fn long_vowels(kana: &str) -> String {
    let mut last = ' ';
    kana.chars()
        .map(|c| {
            let long = c == 'ウ' && "オコソトノホモヨロゴゾドボポョォウクスツヌフムユルグズヅブプュゥ".contains(last);
            last = c;
            if long { 'ー' } else { c }
        })
        .collect()
}

/// The words with the readings printed over them, where the dictionary reads them another way.
fn read_as(mut parts: Vec<Part>, text: &[char], readings: &[Reading]) -> Vec<Part> {
    let mut n = 0;
    while n < readings.len() {
        let first = readings[n].start;
        let mut end = readings[n].end;
        let Some(i) = parts.iter().position(|p| p.end > first) else { break };
        let mut j = i;
        let mut m = n + 1;
        // The words the readings stand over, whole, and the readings over those.
        loop {
            while parts[j].end < end && j + 1 < parts.len() {
                j += 1;
            }
            match readings.get(m) {
                Some(r) if r.start < parts[j].end => {
                    end = end.max(r.end);
                    m += 1;
                }
                _ => break,
            }
        }
        let over = &readings[n..m];
        n = m;
        let (mut kana, mut out, mut at) = (String::new(), String::new(), parts[i].start);
        let mut known = true;
        while at < parts[j].end {
            if let Some(r) = over.iter().find(|r| r.start == at && r.end > at) {
                let read: String = r.kana.chars().map(katakana).collect();
                out += &long_vowels(&read);
                kana += &read;
                at = r.end;
            } else {
                known &= matches!(text[at], '\u{3041}'..='\u{30ff}');
                kana.push(katakana(text[at]));
                out.push(katakana(text[at]));
                at += 1;
            }
        }
        let same = kana == parts[i..=j].iter().map(|p| p.kana.as_str()).collect::<String>();
        if !known || same {
            continue;
        }
        let mut word = joined(&parts[i..=j]);
        if word.b == "数" || word.a == "接頭詞" {
            (word.a, word.b, word.c) = ("名詞".into(), "一般".into(), "*".into());
        }
        word.sound.clone_from(&out);
        (word.kana, word.out) = (kana, out);
        parts.splice(i..=j, [word]);
    }
    parts
}

/// The words of `text` (as `normalized` gives it) in kana, with the spaces between them.
pub fn parts(text: &[char], readings: &[Reading], dictionary: &Dictionary) -> Vec<Part> {
    let mut parts = read_as(read(text, dictionary), text, readings);
    for p in &mut parts {
        if p.a == "空白" {
            p.out = " ".into();
        } else if (p.b == "数" && digits(&p.plain)) || all(&p.plain, |c| matches!(c, '\u{370}'..='\u{4ff}')) {
            p.out.clone_from(&p.plain);
        }
    }
    let mut parts = divided(parts);
    for i in 1..parts.len() {
        if parts[i].wide == "ー" && parts[i - 1].wide.contains('ー') {
            let p = &mut parts[i - 1];
            p.out = if p.b == "数" { p.plain.replace('ー', "") } else { p.sound.replace('ー', "") };
        }
    }
    for i in 1..parts.len() {
        let after = parts[i].sound.starts_with(['タ', 'テ']);
        let p = &mut parts[i - 1];
        if p.a == "動詞" && is(&p.wide, &["思う", "吸う", "繕う"]) && after {
            if let Some(start) = p.sound.strip_suffix('ウ') {
                p.out = format!("{start}ー");
            }
        }
    }
    let mut parts = numbers_joined(parts);
    numbers_written(&mut parts);
    for p in &mut parts {
        if p.wide == "う" && p.a == "助動詞" {
            p.out = "ー".into();
        }
        if p.b == "アルファベット" {
            p.out.clone_from(&p.plain);
        }
    }
    let mut parts = letters_joined(parts);
    for p in &mut parts {
        match p.wide.as_str() {
            "〝" => (p.a, p.b) = ("記号".into(), "括弧開".into()),
            "〟" => (p.a, p.b) = ("記号".into(), "括弧閉".into()),
            "々々々々" | "〻" => (p.a, p.b) = ("記号".into(), "一般".into()),
            "ー" if p.a == "名詞" => {
                p.a = "記号".into();
                p.out = "ー".into();
            }
            _ => {}
        }
        if is(&p.b, &["括弧開", "括弧閉"]) {
            p.out.clone_from(&p.plain);
        }
        if p.wide == "\u{3000}" {
            p.out = " ".into();
        }
    }
    for i in 1..parts.len() {
        if parts[i - 1].wide == "’" && parts[i].b == "数" {
            parts[i - 1].out = "'".into();
        }
    }
    for i in 1..parts.len().saturating_sub(1) {
        if parts[i - 1].number() && parts[i + 1].number() {
            if parts[i].wide == "、" {
                parts[i].out = NUMBER_SIGN.into();
            } else if parts[i].wide == "・" {
                parts[i].out = if is_point(&parts, i) { ".".into() } else { NUMBER_SIGN.into() };
            }
        }
    }
    for p in &mut parts {
        if all(&p.plain, |c| c.is_ascii_alphanumeric() || ".,-+:/~?&%#*$; ".contains(c)) {
            p.out.clone_from(&p.plain);
        } else if p.out.is_empty() && p.plain != "ー" {
            if all(&p.plain, |c| matches!(c, 'ぁ'..='ゞ' | 'ー')) {
                p.out = p.plain.chars().filter_map(|c| if c == 'ー' { Some(c) } else { char::from_u32(c as u32 + 0x60) }).collect();
            } else {
                // Katakana, and what the dictionary has no reading for, as it is.
                p.out.clone_from(&p.plain);
            }
        }
        if let Some((_, large)) = "ァィゥェォッャュョヮヵヶ".chars().zip("アイウエオツヤユヨワカケ".chars()).find(|(s, _)| p.out.chars().eq([*s])) {
            p.out = large.into();
        }
    }
    for i in 0..parts.len() {
        if parts[i].a == "記号" && parts[i].b == "一般" {
            let last = i.checked_sub(1).map(|b| parts[b].out.clone()).unwrap_or_default();
            let wide = parts[i].wide.clone();
            parts[i].out = match wide.as_str() {
                "〻" => "ニノジテン".into(),
                "ゝ" | "ヽ" if i > 0 => repeated(&last, false),
                "ゞ" | "ヾ" if i > 0 => repeated(&last, true),
                "々々々々" if i > 0 && parts[i - 1].wide.ends_with('々') => {
                    let one = last.chars().count() / len(&parts[i - 1].wide);
                    last.chars().take(one).collect::<String>().repeat(4)
                }
                "々々々々" if i > 0 => last.repeat(4),
                "々々" if i > 0 => last.repeat(2),
                "々" if i > 1 && parts[i - 1].wide.starts_with('々') => parts[i - 2].out.clone(),
                "々" if i > 0 => last,
                "・" if is(&parts[i].out, &["\u{e000}", "."]) => continue,
                _ => parts[i].plain.clone(),
            };
        }
        let p = &mut parts[i];
        if (p.b == "数" || p.b == "句点" || p.b == "読点") && is(&p.plain, &[".", ","]) {
            p.out.clone_from(&p.plain);
        }
    }
    let mut parts = days(parts);
    for i in 1..parts.len() {
        if parts[i].wide == "，" && !is(&parts[i - 1].b, &["アルファベット", "数", "括弧閉"]) {
            let p = &mut parts[i];
            for field in [&mut p.wide, &mut p.plain, &mut p.out] {
                *field = "、".into();
            }
        }
    }
    for i in 1..parts.len() {
        let before = i.checked_sub(2).map(|b| &parts[b]);
        parts[i - 1].space = apart(before, &parts[i - 1], &parts[i], parts.get(i + 1));
    }
    parts
}

/// Words of two kana's length that sound like others, so they stand apart in a compound too (危機, 機器, 記紀).
const ALIKE: &[&str] = &["危機", "機器", "記紀", "記事", "義務"];

/// Whether a space comes between `p` and `q`; `before` is the word before `p` and `next` the one after `q`.
fn apart(before: Option<&Part>, p: &Part, q: &Part, next: Option<&Part>) -> bool {
    let person = p.b == "固有名詞" && p.c == "人名";
    let place = p.b == "固有名詞" && p.c == "地域";
    let particle = is(&q.a, &["助詞", "助動詞"]);
    let letter = letters(&p.plain);

    // BrailleCraft's own: a space of the text is space enough, and braille cells and the digits of a number stay as
    // they are written.
    let cells = |p: &Part| all(&p.plain, |c| matches!(c, '\u{2800}'..='\u{28ff}'));
    if p.out.ends_with(' ') || q.out == " " || cells(p) || cells(q) {
        return false;
    }
    if p.plain.ends_with(|c: char| c.is_ascii_digit()) && q.plain.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    if p.a == "名詞" && q.b == "括弧開" && q.plain != "(" {
        return true;
    }
    if p.b == "括弧閉" && p.plain != "’" && (q.b == "括弧開" || q.a == "名詞") {
        return true;
    }
    if q.number() {
        if !is(&p.out, &["\u{e000}", "."]) && !is(&p.plain, &["-", "，", ".", "’", "、", ":", "：", ",", "ー", "(", "第", "築", "二男", "中"]) {
            return true;
        }
        if (p.plain.ends_with('月') && p.plain.starts_with(|c: char| c.is_ascii_digit())) || is(&p.wide, &["億", "兆", "京"]) || (p.a == "名詞" && p.b == "接尾") {
            return true;
        }
    }
    if particle && (letter || p.out.ends_with('⠴')) {
        return true;
    }
    if q.a == "助詞" && (p.plain.ends_with('.') || p.plain == "#") {
        return true;
    }
    if p.a == "助詞" && q.a == "接頭詞" {
        return true;
    }
    if p.a == "接頭詞" && p.b == "名詞接続" && q.a == "名詞" && q.b == "固有名詞" && !(p.wide == "後" && p.sound == "ゴ") {
        return true;
    }
    if p.a == "形容詞" && q.a == "形容詞" && p.form == "命令ｅ" && q.form == "命令ｅ" {
        return true;
    }
    if p.a == "接頭詞" && is(&p.wide, &["貴", "前", "当", "反", "非", "新", "要", "肝", "逆", "超"]) && q.a == "名詞" && q.b != "数" {
        return true;
    }
    if person && ((q.b == "接尾" && q.c == "人名") || is(&q.wide, &["さん", "知事"])) {
        return true;
    }
    if place && (q.b == "数" || is(&q.wide, &["岬", "峠", "半島"])) {
        return true;
    }
    if p.b == "固有名詞" && q.b == "固有名詞" {
        return true;
    }
    if place && q.a == "名詞" && q.b == "一般" && !(q.wide == "卿" && q.sound == "キョー") && !(q.wide == "市" && q.sound == "シ") {
        return true;
    }
    if p.b == "接尾" && p.c == "地域" && ((q.b == "固有名詞" && q.c == "地域") || (q.a == "名詞" && q.b == "一般")) {
        return true;
    }
    if p.a == "動詞" && q.a == "動詞" && q.wide == "なら" {
        return true;
    }
    if before.is_some_and(|b| b.a == "接頭詞" && b.wide == "お") && p.a == "動詞" && p.form == "連用形" && q.base == "なさる" {
        return true;
    }
    if p.a == "動詞" && p.b == "自立" && q.wide == "および" {
        return true;
    }
    if before.is_some_and(|b| b.a == "名詞") && p.wide == "者" && q.a == "名詞" && q.b != "接尾" {
        return true;
    }
    let pair = (p.wide.as_str(), q.wide.as_str());
    if (p.a == "名詞" && p.b == "一般" && q.wide == "初") || (p.c == "助数詞" && q.wide == "レース") {
        return true;
    }
    if matches!(
        pair,
        ("回", "こっきり") | ("言う", "ものの") | ("相通じる", "もの") | ("審", "判決") | ("今", "現在") | ("癌", "予防") | ("擬似", "コレラ") | ("火事", "見舞い")
    ) {
        return true;
    }
    if (p.wide.ends_with('形') && q.wide == "コンベアー") || (p.wide == "漢字" && q.wide == "仮名" && q.out == "カナ") || (p.a == "名詞" && q.wide == "所により") {
        return true;
    }
    if q.wide == "斜め" || p.wide == "斜め" || (p.wide == "一番" && q.a == "名詞") || (p.wide == "一時" && q.a == "名詞" && q.b != "接尾") {
        return true;
    }
    if q.wide == "不明" || (p.wide == "旧" && q.wide != "街道") || (p.wide == "禁" && p.out == "キン") {
        return true;
    }
    if (q.wide == "届" && q.out == "トドケ") || (q.wide == "強" && q.out == "キョー") || (p.wide == "父" && q.b == "固有名詞") {
        return true;
    }
    if p.a == "助動詞" && p.wide == "で" && q.a == "助動詞" {
        return true;
    }
    if p.a == "名詞" && p.b == "非自立" && p.wide == "の" && q.a == "名詞" && is(&q.b, &["一般", "副詞可能"]) {
        return true;
    }
    if p.a == "感動詞" && p.wide == "有り難う" && q.a == "助動詞" && q.wide == "ござい" {
        return true;
    }
    if p.wide == "仮名" && p.out == "カナ" && len(q.out.rsplit(' ').next().unwrap_or_default()) >= 4 {
        return true;
    }
    if (is(&p.wide, ALIKE) && q.a == "名詞" && q.b != "接尾") || (is(&q.wide, ALIKE) && p.a != "記号") {
        return true;
    }
    let named = is(&p.d, &["姓", "名"]) || p.c == "人名";
    if p.a == "名詞"
        && q.a == "名詞"
        && named
        && ((q.b == "接尾" && q.c == "人名") || is(&q.wide, &["訳", "作", "談", "曲", "記", "絵", "アナ", "プロ"]))
    {
        return true;
    }
    let none = is(&q.base, &["ない", "無い"]);
    if q.a == "助動詞" && none {
        let stands = (p.a == "助詞" && p.base == "は")
            || (p.a == "形容詞" && p.base == "良い")
            || (p.a == "名詞" && p.b == "ナイ形容詞語幹" && is(&p.base, &["問題", "間違い"]))
            || p.b == "副助詞"
            || (p.a == "動詞" && p.b == "非自立" && p.base == "てる")
            || (p.a == "助動詞" && p.base == "だ");
        if stands {
            return true;
        }
    }
    if q.a == "形容詞" && (none || q.base == "悪い") && !is(&p.base, &["隈", "心置き", "満遍", "決まり", "限"]) {
        return true;
    }

    // From here on, what goes together.
    if p.wide.ends_with('\u{3000}') || p.wide == "ー" || q.wide.starts_with(|c| SMALL.contains(c)) {
        return false;
    }
    if p.number() && (q.plain.starts_with(|c: char| c.is_ascii_digit() || c == '/') || q.c == "助数詞" || q.plain == "#" || is(&q.wide, &["センチメートル", "楽章"])) {
        return false;
    }
    if p.a == "名詞" && letters(&q.plain) && p.wide != "キラー" {
        return false;
    }
    if letter && is(&q.wide, &["細胞", "字"]) {
        return false;
    }
    if p.b == "数" && q.b == "アルファベット" && all(&q.plain, |c| c.is_ascii_alphanumeric() || ".,-+:/~?&%#*$; ".contains(c)) {
        return false;
    }
    if p.a == "名詞" && q.a == "名詞" && q.b == "数" {
        return false;
    }
    if (q.wide == "嬢" && named) || (q.wide == "線" && p.c == "組織") {
        return false;
    }
    if (p.a == "動詞" && p.b == "自立" && q.a == "動詞" && q.b == "非自立") || (p.a == "接頭詞" && q.a == "名詞") {
        return false;
    }
    if q.c == "助動詞語幹" && is(&p.a, &["連体詞", "動詞", "助動詞", "形容詞"]) {
        return false;
    }
    if q.wide == "みたい"
        && q.b == "非自立"
        && q.c == "形容動詞語幹"
        && is(&p.a, &["名詞", "動詞", "助動詞", "形容詞"])
        && !letter
        && !p.out.ends_with('⠴')
        && !p.plain.ends_with('.')
    {
        return false;
    }
    if (p.wide == "数" && p.sound == "スー" && q.wide == "％") || (p.wide == "京" && p.sound == "キョー") {
        return false;
    }
    if matches!(
        pair,
        ("フェア", "キャッチ") | ("擬古", "文") | ("白", "生地") | ("今日", "限り") | ("万", "画素") | ("な", "ん") | ("です", "もの") | ("そう", "なん") | ("です", "こと") | ("応", "でも") | ("この", "程" | "度") | ("その", "くせ" | "うち" | "まま") | ("わが", "まま")
    ) {
        return false;
    }
    if (p.wide == "薄ら" && q.a == "名詞") || (p.a == "名詞" && is(&q.wide, &["始め", "よし"])) || (q.wide == "卿" && q.sound == "キョー") {
        return false;
    }
    if p.a == "名詞" && len(&p.wide) == 1 && q.wide == "せ" && q.base == "する" {
        return false;
    }
    if (p.a == "形容詞" && q.wide == "ん") || (p.a == "動詞" && p.wide == "見") || (p.a == "接頭詞" && p.wide == "お") || (p.a == "助詞" && q.wide == "よう") {
        return false;
    }
    if p.a == "助動詞" && ((is(&p.wide, &["ぬ", "ん"]) && q.wide == "気") || q.wide == "きり") {
        return false;
    }
    if p.a == "名詞" && len(&p.out) <= 2 && q.wide == "職人" {
        return false;
    }
    if q.wide == "加減" && q.sound == "カゲン" && len(p.out.rsplit(' ').next().unwrap_or_default()) < 3 {
        return false;
    }
    if (q.a == "助動詞" && none) || (p.wide == "仮名" && p.out == "カナ") {
        return false;
    }
    if (p.a == "形容詞" && p.form == "ガル接続" && q.a == "形容詞") || (q.a == "形容詞" && (none || q.base == "悪い")) {
        return false;
    }
    if q.wide == "し" && q.base == "する" {
        if (p.wide == "ず" && p.a == "助動詞") || p.b == "接続助詞" || p.kind == "文語・ベシ" {
            return false;
        }
        if next.is_some_and(|n| n.wide == "て") {
            let of = |any: &[&str]| before.is_some_and(|b| is(&b.wide, any));
            if (p.a == "形容詞" && p.form == "連用テ接続" && is(&p.base, &["若い", "わかい", "幼い", "清い"]))
                || (of(&["不幸", "今", "ながら", "往々"]) && p.wide == "に" && p.a == "助詞")
                || (of(&["私"]) && p.wide == "を")
            {
                return false;
            }
        }
    }

    // Compounds, by the length of their parts.
    let (n, m) = (len(&p.sound), len(&q.sound));
    if q.a == "名詞" && q.b == "一般" && len(&p.wide) == 2 && n == 2 && m >= 3 && !all(&q.plain, |c| matches!(c, 'ァ'..='ヾ')) {
        return true;
    }
    if p.a == "名詞" && !is(&p.b, &["数", "アルファベット"]) && q.a == "名詞" && !is(&q.b, &["数", "アルファベット", "接尾"]) {
        if (n >= 4 && m >= 2 && q.wide != "鍛冶") || (m >= 4 && !is(&p.wide, &["右", "花"])) {
            return true;
        }
        if n <= 2 && m >= 3 {
            return p.b == "接尾";
        }
        if n >= 3 && m <= 2 {
            return false;
        }
    }
    (p.leans() || p.stands()) && q.stands()
}
