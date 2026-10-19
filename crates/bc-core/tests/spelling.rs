//! The spell checker on the shipped word list (tables/spelling/en.words, spec 37): the list as loaded, the case
//! rules of the check, the suggestions in their order, and the user dictionary written and read back. The expected
//! values are those spec 37 sections 3.3 and 4 give for these words.

use bc_core::spelling::{Flag, Speller, UserWords, WordList};
use std::path::PathBuf;
use std::sync::OnceLock;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn list() -> WordList {
    WordList::parse(std::fs::read_to_string(root().join("tables/spelling/en.words")).expect("tables/spelling/en.words"))
}

fn speller() -> &'static Speller {
    static S: OnceLock<Speller> = OnceLock::new();
    S.get_or_init(|| Speller::new(list(), UserWords::default()))
}

#[test]
fn spelling_the_word_list_loads_whole() {
    let l = list();
    assert_eq!(l.len(), 291_743);
    assert_eq!(l.longest(), 28);
    for w in ["'tis", "AAP", "McDonald", "mcdonald", "maître", "zymotoxic", "I", "a"] {
        assert!(l.contains(w), "{w}");
    }
    assert!(!l.contains("teh"));
    assert!(!l.contains("# BrailleCraft spell-check word list (English). One word per line, UTF-8, in byte order; lines starting"));
}

#[test]
fn spelling_the_case_rules_decide_a_word() {
    let s = speller();
    for w in ["teh", "speling", "Helo", "recieve", "iPhone", "McDONALD", "PARis", "dogs'"] {
        assert!(!s.check(w), "{w} should be misspelled");
    }
    for w in ["MCDONALD", "Mcdonald", "NASA", "Paris", "PARIS", "paris", "dog", "DOG", "Dog", "can't", "x", "dog123", "(the", "well-knwn"] {
        assert!(s.check(w), "{w} should be right");
    }
}

#[test]
fn spelling_suggestions_come_in_their_order() {
    let s = speller();
    let got = |w: &str| s.suggestions(w).join(" ");
    assert_eq!(got("teh"), "Ph ah eh oh ph sh tea tech ted tee tel ten the to uh");
    assert_eq!(got("speling"), "apeling heling soling spelding spelling sperling spewing spieling spiling spring spuing spying");
    // The first letter made small stays small for later candidates, so "hello" and not "Hello".
    assert_eq!(got("Helo"), "Flo Glo felo halo held hell hello helm helot help hem hen hep her hero hew hex hey");
    assert_eq!(got("recieve"), "receive recipe recite relieve");
    assert_eq!(got("iPhone"), "phone shone");
    assert_eq!(got("PARis"), "Paris Parus pais paras pares paries parish parks parts parvis");
    assert_eq!(got("dogs'"), "doge dogs");
}

#[test]
fn spelling_the_user_dictionary_is_added_to_and_read_back() {
    let dir = std::env::temp_dir().join(format!("bc-spelling-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("user.words");
    let mut s = Speller::new(list(), UserWords::parse("-dog\n"));
    assert!(!s.check("Zorblax"));
    s.user.add("Zorblax", Flag::Accept);
    s.user.add("frobnicate", Flag::Session);
    assert!(s.check("Zorblax") && s.check("frobnicate") && !s.check("dog"));
    std::fs::write(&file, s.user.to_text()).unwrap();
    let back = UserWords::parse(&std::fs::read_to_string(&file).unwrap());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Zorblax\n-dog\n");
    assert_eq!(back.get("Zorblax"), Some(Flag::Accept));
    assert_eq!(back.get("dog"), Some(Flag::Reject));
    assert_eq!(back.get("frobnicate"), None);
    let s2 = Speller::new(list(), back);
    assert!(s2.check("ZORBLAX") && !s2.check("dog"));
    // A misspelled-marked word still counts as found for the suggestions (spec 37 4).
    assert!(s2.suggestions("dot").contains(&"dog".to_string()));
    std::fs::remove_dir_all(&dir).ok();
}

/// A book-sized pass (spec 37 "Large documents"): every misspelled word of a book found in turn, each search going on
/// from the end of the word found before, as the dialog's Ignore once does. The book is BC_SPELL_BOOK (a text file)
/// when given, else made here; the time and the memory the pass takes are printed.
#[test]
#[ignore = "book-sized; run on its own: cargo test --release -p bc-core --test spelling -- --ignored --nocapture"]
fn spelling_a_book_is_checked_in_place() {
    let text = match std::env::var("BC_SPELL_BOOK") {
        Ok(p) => std::fs::read_to_string(p).expect("BC_SPELL_BOOK"),
        Err(_) => "The quick brown fox jumps over the lazy dog; teh speling of evry word is checkd. ".repeat(60_000),
    };
    let shown = bc_core::doctext::Shown::plain(&text);
    drop(text);
    let (rss, t) = (bc_core::memory::resident_kb(), std::time::Instant::now());
    let s = speller();
    eprintln!("the word list loaded in {:?} and holds {} KB", t.elapsed(), bc_core::memory::resident_kb().saturating_sub(rss));
    let before = bc_core::memory::peak_resident_kb();
    let t = std::time::Instant::now();
    let (mut at, mut found) = ((0, 0), 0usize);
    // The walk goes on from the end of each word found, its byte place kept, so the text is read once.
    while let Some(f) = s.next_misspelling_at(&shown.text, &shown.codes, at, usize::MAX) {
        found += 1;
        at = (f.end, f.end_byte);
    }
    let took = t.elapsed();
    let grew = bc_core::memory::peak_resident_kb().saturating_sub(before);
    eprintln!("{} KB of text, {found} misspelled words found in {took:?}; the peak grew by {grew} KB", shown.text.len() / 1024);
    assert!(found > 0);
}
