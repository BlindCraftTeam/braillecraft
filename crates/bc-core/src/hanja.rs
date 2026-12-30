//! Chinese characters in Korean text (hanja), written as they are read there. BrailleCraft's own: the original's Han
//! script puts every reading its table has for a character into the text, each after a space ("부 불" for 不), and
//! leaves the choice to a person. Here the characters of a word stay together and each gets the reading the word has.
//! The readings still come from the table (tables/rule-scripts/han-korean.rules), so a changed table is followed.
//!
//! The choice: a word in `WORDS`; else for two readings that differ by the initial sound rule (력 and 역) the one
//! its place in the word asks for; else the common one of `COMMON`; else the table's first.

use std::collections::HashMap;

/// Words with a character that has another reading than the rules below give it.
const WORDS: &[(&str, &str)] = &[
    ("樂器", "악기"), ("樂園", "낙원"), ("樂天", "낙천"), ("樂觀", "낙관"), ("快樂", "쾌락"), ("娛樂", "오락"), ("苦樂", "고락"),
    ("安樂", "안락"), ("極樂", "극락"), ("歡樂", "환락"), ("享樂", "향락"), ("道樂", "도락"), ("喜怒哀樂", "희로애락"),
    ("樂山樂水", "요산요수"), ("失樂園", "실낙원"), ("率直", "솔직"), ("率先", "솔선"), ("統率", "통솔"), ("引率", "인솔"), ("輕率", "경솔"),
    ("眞率", "진솔"), ("食率", "식솔"), ("龜裂", "균열"), ("龜尾", "구미"), ("自轉車", "자전거"), ("人力車", "인력거"),
    ("停車場", "정거장"), ("車馬", "거마"), ("金氏", "김씨"), ("金浦", "김포"), ("金海", "김해"), ("金泉", "김천"), ("金堤", "김제"),
    ("金九", "김구"), ("金大中", "김대중"), ("金泳三", "김영삼"), ("金日成", "김일성"), ("金正日", "김정일"), ("金正恩", "김정은"),
    ("金庾信", "김유신"), ("金富軾", "김부식"), ("金春秋", "김춘추"), ("金弘道", "김홍도"), ("金正浩", "김정호"), ("金正喜", "김정희"),
    ("謁見", "알현"), ("降伏", "항복"), ("降服", "항복"), ("投降", "투항"), ("行列", "행렬"), ("行伍", "항오"), ("忖度", "촌탁"),
    ("復活", "부활"), ("復興", "부흥"), ("相殺", "상쇄"), ("殺到", "쇄도"), ("減殺", "감쇄"), ("賞狀", "상장"), ("令狀", "영장"),
    ("答狀", "답장"), ("書狀", "서장"), ("送狀", "송장"), ("訴狀", "소장"), ("一切", "일체"), ("要塞", "요새"), ("塞翁", "새옹"),
    ("更新", "갱신"), ("更生", "갱생"), ("更年期", "갱년기"), ("更衣室", "갱의실"), ("更紙", "갱지"), ("頻數", "빈삭"), ("索道", "삭도"),
    ("索漠", "삭막"), ("鐵索", "철삭"), ("省略", "생략"), ("標識", "표지"), ("遊說", "유세"), ("說客", "세객"), ("吏讀", "이두"),
    ("句讀", "구두"), ("參拾", "삼십"), ("洞察", "통찰"), ("洞燭", "통촉"), ("便所", "변소"), ("小便", "소변"), ("大便", "대변"),
    ("便器", "변기"), ("便秘", "변비"), ("便祕", "변비"), ("用便", "용변"), ("宿便", "숙변"), ("排便", "배변"), ("敗北", "패배"),
    ("宅內", "댁내"), ("憎惡", "증오"), ("嫌惡", "혐오"), ("惡寒", "오한"), ("好惡", "호오"), ("暴惡", "포악"), ("橫暴", "횡포"),
    ("暴棄", "포기"), ("自暴自棄", "자포자기"), ("容易", "용이"), ("簡易", "간이"), ("難易", "난이"), ("安易", "안이"), ("平易", "평이"),
    ("滑稽", "골계"), ("散炙", "산적"), ("沈淸", "심청"), ("砂糖", "사탕"), ("沙糖", "사탕"), ("雪糖", "설탕"), ("般若", "반야"),
    ("茶道", "다도"), ("茶房", "다방"), ("茶菓", "다과"), ("茶禮", "차례"), ("茶飯事", "다반사"), ("輻射", "복사"), ("生辰", "생신"),
    ("誕辰", "탄신"), ("星辰", "성신"), ("六月", "유월"), ("五六月", "오뉴월"), ("十月", "시월"), ("初八日", "초파일"), ("契丹", "거란"),
    ("拓本", "탁본"), ("嗚咽", "오열"), ("牡丹", "모란"), ("什長", "십장"), ("許諾", "허락"), ("受諾", "수락"), ("快諾", "쾌락"),
    ("喜怒", "희로"), ("大怒", "대로"), ("不實", "부실"), ("宜寧", "의령"), ("會寧", "회령"), ("智異山", "지리산"), ("新女性", "신여성"),
    ("議論", "의논"), ("困難", "곤란"), ("論難", "논란"), ("漢拏", "한라"), ("木瓜", "모과"), ("兵站", "병참"), ("布施", "보시"),
    ("菩提", "보리"), ("十方", "시방"), ("道場", "도장"), ("內人", "나인"),
];

/// The common reading of a character with several, where that is not the table's first.
const COMMON: &[(char, char)] = &[
    ('什', '집'), ('便', '편'), ('北', '북'), ('參', '참'), ('咽', '인'), ('塞', '색'), ('宅', '택'), ('復', '복'), ('數', '수'),
    ('暈', '훈'), ('暴', '폭'), ('沈', '침'), ('滑', '활'), ('糖', '당'), ('索', '색'), ('省', '성'), ('茶', '차'), ('葉', '엽'),
    ('行', '행'), ('識', '식'), ('讀', '독'), ('車', '차'), ('輻', '폭'), ('辰', '진'), ('不', '불'), ('樂', '악'), ('更', '경'),
    ('廓', '곽'), ('奈', '내'), ('拾', '습'), ('若', '약'), ('賈', '가'), ('龜', '귀'), ('異', '이'), ('怒', '노'), ('諾', '낙'),
];

/// Characters whose readings look like a pair of the initial sound rule and are not one.
const NO_RULE: &str = "異怒諾奈";

/// A Chinese character as this step takes it: the unified ones and the compatibility ones the table also has.
pub fn is_hanja(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{ac00}'..='\u{d7a3}')
}

/// A syllable's first letter, and its vowel and last letter together.
fn parts(syllable: char) -> Option<(u32, u32)> {
    let n = (syllable as u32).checked_sub(0xac00).filter(|n| *n < 11172)?;
    Some((n / 588, n % 588))
}

const N: u32 = 2;
const D: u32 = 3;
const R: u32 = 5;
const SILENT: u32 = 11;
const J: u32 = 12;

/// The readings for the rule: inside a word, and at a word's start.
fn rule_pair(c: char, readings: &[char]) -> Option<(char, char)> {
    let [a, b] = readings else { return None };
    if NO_RULE.contains(c) {
        return None;
    }
    let ((la, ra), (lb, rb)) = (parts(*a)?, parts(*b)?);
    if ra != rb {
        return None;
    }
    match (la, lb) {
        (R, N | SILENT) | (N, SILENT) => Some((*a, *b)),
        (N | SILENT, R) | (SILENT, N) => Some((*b, *a)),
        _ => None,
    }
}

/// A syllable as its letters, which is how the table writes it and a document holds it.
fn letters(syllable: char, out: &mut String) {
    let n = (syllable as u32).wrapping_sub(0xac00);
    if n >= 11172 {
        return out.push(syllable);
    }
    out.extend([0x1100 + n / 588, 0x1161 + n % 588 / 28].into_iter().filter_map(char::from_u32));
    if n % 28 > 0 {
        out.extend(char::from_u32(0x11a7 + n % 28));
    }
}

/// `text` with its Chinese characters written in Hangul letters; `readings` holds each character's readings, and one it does
/// not hold stays. `before` is the character the text goes in after, if it is known.
pub fn written(text: &str, before: Option<char>, readings: &HashMap<char, Vec<char>>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if !is_hanja(chars[i]) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let end = chars[i..].iter().position(|c| !is_hanja(*c)).map_or(chars.len(), |n| i + n);
        let previous = i.checked_sub(1).map(|p| chars[p]).or(before);
        word(&chars[i..end], previous, readings, &mut out);
        i = end;
    }
    out
}

/// One run of Chinese characters.
fn word(run: &[char], previous: Option<char>, readings: &HashMap<char, Vec<char>>, out: &mut String) {
    let of = |c: char| readings.get(&c).map(Vec::as_slice).unwrap_or_default();
    // A counter after a number and a last part after Hangul are inside the word: 5年 is 5년.
    let inside = previous.is_some_and(|p| p.is_ascii_digit() || (run.len() == 1 && is_hangul(p)));
    let mut last = None;
    let mut i = 0;
    while i < run.len() {
        let known = WORDS.iter().filter(|(w, _)| {
            let mut n = 0;
            w.chars().all(|c| {
                n += 1;
                run.get(i + n - 1) == Some(&c) && !of(c).is_empty()
            })
        });
        if let Some((w, read)) = known.max_by_key(|(w, _)| w.len()) {
            read.chars().for_each(|s| letters(s, out));
            last = read.chars().last().and_then(parts);
            i += w.chars().count();
            continue;
        }
        let c = run[i];
        let all = of(c);
        let Some(&first) = all.first() else {
            out.push(c);
            last = None;
            i += 1;
            continue;
        };
        let common = COMMON.iter().find(|(k, _)| *k == c).map(|k| k.1).filter(|r| all.contains(r)).unwrap_or(first);
        // Four characters are most often two words of two: 國際連合 is 국제연합.
        let start = (i == 0 && !inside) || (i == 2 && run.len() == 4);
        let read = if c == '不' && all.contains(&'부') {
            let next = run.get(i + 1).and_then(|n| of(*n).first()).and_then(|r| parts(*r));
            if next.is_some_and(|(l, _)| l == D || l == J) { '부' } else { common }
        } else if c == '六' && i > 0 && run[i - 1] != '五' && all.contains(&'육') {
            '육'
        } else if c == '狀' && run.len() > 2 && i + 1 == run.len() && all.contains(&'장') {
            '장'
        } else if c == '率' && all.contains(&'률') && all.contains(&'율') {
            // 비율, 확률: 율 after a vowel or ㄴ.
            if last.is_none_or(|(_, r)| matches!(r % 28, 0 | 4)) { '율' } else { '률' }
        } else if let Some((within, at_start)) = rule_pair(c, all) {
            // 렬 and 률 lose their ㄹ after a vowel or ㄴ too: 나열, 운율.
            let soft = matches!(within, '렬' | '률') && last.is_some_and(|(_, r)| matches!(r % 28, 0 | 4));
            if start || soft { at_start } else { within }
        } else {
            common
        };
        letters(read, out);
        last = parts(read);
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(han: &str, before: Option<char>, t: &HashMap<char, Vec<char>>) -> String {
        crate::format::korean_syllables(&written(han, before, t))
    }

    fn table() -> HashMap<char, Vec<char>> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tables/rule-scripts/han-korean.rules");
        let text = crate::format::korean_syllables(&std::fs::read_to_string(path).unwrap());
        text.lines()
            .filter_map(|l| {
                let (c, r) = l.strip_suffix('~')?.split_once('~')?;
                Some((c.chars().next()?, r.split_whitespace().filter_map(|w| w.chars().next()).collect()))
            })
            .collect()
    }

    #[test]
    fn words_are_read_as_korean_has_them() {
        let t = table();
        for (han, hangul) in [
            ("點字", "점자"), ("大韓民國의", "대한민국의"), ("女子", "여자"), ("男女", "남녀"), ("歷史", "역사"), ("來日", "내일"),
            ("未來", "미래"), ("老人", "노인"), ("敬老", "경로"), ("不動産", "부동산"), ("不正", "부정"), ("不可能", "불가능"),
            ("不實", "부실"), ("比率", "비율"), ("確率", "확률"), ("統率", "통솔"), ("法律", "법률"), ("規律", "규율"), ("羅列", "나열"),
            ("系列", "계열"), ("行列", "행렬"), ("音樂", "음악"), ("快樂", "쾌락"), ("便利", "편리"), ("便所", "변소"), ("北韓", "북한"),
            ("敗北", "패배"), ("自動車", "자동차"), ("自轉車", "자전거"), ("國際連合", "국제연합"), ("十六", "십육"), ("六月", "유월"),
            ("五六", "오륙"), ("5年", "5년"), ("2026年 12月", "2026년 12월"), ("年末", "연말"), ("招待狀", "초대장"), ("狀態", "상태"),
            ("銀行", "은행"), ("學生들", "학생들"), ("李氏", "이씨"), ("山林", "산림"), ("林業", "임업"), ("承諾", "승낙"), ("憤怒", "분노"),
            ("會議錄", "회의록"), ("貿易", "무역"), ("容易", "용이"), ("說明", "설명"), ("數學", "수학"), ("複雜", "복잡"),
        ] {
            assert_eq!(read(han, None, &t), hangul, "{han}");
        }
        // A changed table is followed, and a character it does not have stays.
        assert_eq!(read("點\u{9fa0}", None, &HashMap::from([('點', vec!['졈'])])), "졈\u{9fa0}");
        // One character put in after a Hangul one is inside the word.
        assert_eq!(read("年", Some('일'), &t), "년");
    }

    #[test]
    fn every_word_of_the_list_reads_back() {
        let t = table();
        for (han, hangul) in WORDS {
            assert_eq!(han.chars().count(), hangul.chars().count(), "{han}");
            assert_eq!(read(han, None, &t), *hangul, "{han}");
        }
        for (c, r) in COMMON {
            assert!(t[c].contains(r), "{c} {r}");
        }
    }
}
