//! Music files in a document (plan line D12; spec D12). Edit, Insert File puts a Lime or MIDI file into the document
//! and a [music0~name] code at the caret. The files travel in the document file, in a section of their own.
//!
//! The section (settings descriptor +133, kind 300): for each file 16 bytes (its number and its size, both u32 with the
//! high byte first, its extension in 4 bytes, 4 zero bytes), then the files' bytes one after another. The descriptor's
//! length counts the 16-byte entries only.

use crate::doctext::{Shown, CLOSE, OPEN};

#[cfg(test)]
mod cases;
pub mod encode;
pub mod layout;
pub mod literal;
pub mod musicxml;
pub mod score;

/// A MusicXML file as finished pages of Unicode braille (as `pef::read` gives a PEF file's), and what the user should
/// know about it.
pub fn transcribe(bytes: &[u8], options: &layout::Options) -> Result<(Vec<Vec<String>>, Vec<String>), String> {
    let score = musicxml::read(bytes).map_err(|e| crate::tr!("The music cannot be read: {}", e))?;
    let cell = |c: char| char::from_u32(0x2800 + crate::emboss::NA_CELLS.iter().position(|&n| n as char == c).unwrap_or(0) as u32).unwrap_or('\u{2800}');
    let pages = layout::pages(&score, options).iter().map(|p| p.iter().map(|l| l.chars().map(cell).collect()).collect()).collect();
    Ok((pages, score.notices))
}

/// The section's descriptor place in the settings block, and its kind.
pub const SLOT: usize = 133;
pub const KIND: u16 = 300;
const ENTRY: usize = 16;

/// What is said once when music is put in, or a document holding music is opened.
pub const NOT_TRANSLATED: &str =
    "BrailleCraft does not translate music.  The music will be saved with the document but will not be translated into Braille.";

type Sections = Vec<(usize, u16, Vec<u8>)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicFile {
    pub number: u32,
    /// At most three letters, as the file was named; may be empty.
    pub ext: String,
    pub bytes: Vec<u8>,
}

/// Whether the file is music: a Lime file (byte 1, then a letter from P to V) or a MIDI file.
pub fn is_music(bytes: &[u8]) -> bool {
    matches!(bytes, [1, b'P'..=b'V', ..]) || bytes.starts_with(b"MThd")
}

/// The whole section (entries and files) in document file `d`, whose descriptor names `offset` and `len`; None when a
/// part of it lies outside the file.
pub(crate) fn whole_section(d: &[u8], offset: usize, len: usize) -> Option<&[u8]> {
    let table = d.get(offset..offset.checked_add(len)?)?;
    let files = table.chunks_exact(ENTRY).try_fold(0usize, |n, e| n.checked_add(u32_at(e, 4) as usize))?;
    d.get(offset..(offset + len).checked_add(files)?)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The length the section's descriptor gives: that of its entries.
pub(crate) fn entries_len(section: &[u8]) -> usize {
    entry_count(section) * ENTRY
}

/// How many entries begin the section: the count whose entries and files together fill it.
fn entry_count(section: &[u8]) -> usize {
    let mut size = 0usize;
    for (i, e) in section.chunks_exact(ENTRY).enumerate() {
        size = size.saturating_add(ENTRY).saturating_add(u32_at(e, 4) as usize);
        if size >= section.len() {
            return if size == section.len() { i + 1 } else { 0 };
        }
    }
    0
}

/// The music files among a document's optional sections.
pub fn files(sections: &[(usize, u16, Vec<u8>)]) -> Vec<MusicFile> {
    let Some((_, _, section)) = sections.iter().find(|s| s.0 == SLOT && s.1 == KIND) else { return Vec::new() };
    let table = entries_len(section);
    let mut at = table;
    section[..table]
        .chunks_exact(ENTRY)
        .map(|e| {
            let size = u32_at(e, 4) as usize;
            let bytes = section[at..at + size].to_vec();
            at += size;
            let ext = e[8..12].iter().take_while(|&&b| b != 0).map(|&b| char::from(b)).collect();
            MusicFile { number: u32_at(e, 0), ext, bytes }
        })
        .collect()
}

/// Puts `files` in place of the music in `sections`; with none, the section goes.
pub fn set_files(sections: &mut Sections, files: &[MusicFile]) {
    sections.retain(|s| !(s.0 == SLOT && s.1 == KIND));
    if files.is_empty() {
        return;
    }
    let mut out = Vec::new();
    for f in files {
        out.extend_from_slice(&f.number.to_be_bytes());
        out.extend_from_slice(&(f.bytes.len() as u32).to_be_bytes());
        let mut ext = [0u8; 4];
        for (to, from) in ext.iter_mut().take(3).zip(f.ext.bytes()) {
            *to = from;
        }
        out.extend_from_slice(&ext);
        out.extend_from_slice(&[0; 4]);
    }
    for f in files {
        out.extend_from_slice(&f.bytes);
    }
    sections.push((SLOT, KIND, out));
}

/// The number of a [music] code (its text without brackets); None for any other code. No number is 0.
fn number_of(code: &str) -> Option<u32> {
    let rest = code.strip_prefix("music")?;
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = rest.split_at(digits);
    if !(rest.is_empty() || rest.starts_with('~')) {
        return None;
    }
    if number.is_empty() { Some(0) } else { number.parse().ok() }
}

/// The running text with each code changed by `change` (None leaves it).
fn map_codes(running: &str, mut change: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(running.len());
    let mut rest = running;
    while let Some(open) = rest.find(OPEN) {
        let start = open + OPEN.len_utf8();
        let Some(len) = rest[start..].find(CLOSE) else { break };
        out.push_str(&rest[..start]);
        let code = &rest[start..start + len];
        match change(code) {
            Some(new) => out.push_str(&new),
            None => out.push_str(code),
        }
        rest = &rest[start + len..];
    }
    out.push_str(rest);
    out
}

/// The numbers of the [music] codes in running text.
fn numbers(running: &str) -> Vec<u32> {
    let mut found = Vec::new();
    map_codes(running, |code| {
        found.extend(number_of(code));
        None
    });
    found
}

/// Whether the running text holds a [music] code.
pub fn holds_music(running: &str) -> bool {
    !numbers(running).is_empty()
}

/// Leaves only the music files that a code in `running` names, as a save does.
pub(crate) fn keep_used(sections: &mut Sections, running: &str) {
    let all = files(sections);
    if all.is_empty() {
        return;
    }
    let used = numbers(running);
    let kept: Vec<MusicFile> = all.iter().filter(|f| used.contains(&f.number)).cloned().collect();
    if kept.len() != all.len() {
        set_files(sections, &kept);
    }
}

/// After a save, whose file holds only the music its text names: `sections` as written, with the music the open document
/// had (`before`), so that undoing a deletion finds it.
pub fn after_save(mut sections: Sections, before: &[(usize, u16, Vec<u8>)]) -> Sections {
    let all = files(before);
    if !all.is_empty() {
        set_files(&mut sections, &all);
    }
    sections
}

/// Puts the music file `name` into `sections` and answers its code: [music0~Stage_Band.lim], numbered with the first
/// number no file has, spaces as underlines and letters outside ASCII left out of the name.
pub fn insert(sections: &mut Sections, name: &str, bytes: &[u8]) -> Shown {
    let mut all = files(sections);
    let number = (0..).find(|n| all.iter().all(|f| f.number != *n)).unwrap_or(0);
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    let ext = if ext.len() < 4 && ext.is_ascii() { ext } else { "" };
    all.push(MusicFile { number, ext: ext.to_string(), bytes: bytes.to_vec() });
    set_files(sections, &all);
    let name: String = name.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).map(|c| if c == ' ' { '_' } else { c }).collect();
    Shown::from_running(&format!("{OPEN}music{number}~{name}{CLOSE}"))
}

/// Joins the music of a document put into this one (Insert File): its files go into `sections`, one whose number is
/// taken under a new number, and its running text comes back with its codes naming the new numbers.
pub fn join(sections: &mut Sections, from: &[(usize, u16, Vec<u8>)], running: &str) -> String {
    let added = files(from);
    if added.is_empty() {
        return running.to_string();
    }
    let mut all = files(sections);
    let mut renamed = Vec::new();
    for f in &added {
        let free = |n: u32| all.iter().all(|a| a.number != n);
        let number = if free(f.number) {
            f.number
        } else {
            (0..).find(|&n| free(n) && added.iter().all(|a| a.number != n)).unwrap_or(f.number)
        };
        renamed.push((f.number, number));
        all.push(MusicFile { number, ..f.clone() });
    }
    set_files(sections, &all);
    map_codes(running, |code| {
        let old = number_of(code)?;
        let new = renamed.iter().find(|r| r.0 == old && r.1 != old)?.1;
        let tail = code["music".len()..].trim_start_matches(|c: char| c.is_ascii_digit());
        Some(format!("music{new}{tail}"))
    })
}

/// The sections a translated document takes from the document it is made of: the music.
pub fn carried(sections: &[(usize, u16, Vec<u8>)]) -> Sections {
    sections.iter().filter(|s| s.0 == SLOT && s.1 == KIND).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIME: &[u8] = b"\x01Tlime";
    const MIDI: &[u8] = b"MThd\0\0\0\x06";

    #[test]
    fn music_is_known_by_its_content() {
        assert!(is_music(LIME) && is_music(MIDI));
        assert!(!is_music(b"\x01Wx") && !is_music(b"MTh") && !is_music(b"") && !is_music(b"ENIGMA BINARY FILE"));
    }

    #[test]
    fn a_file_put_in_is_numbered_and_named() {
        let mut s = vec![(98, 3, b"extra".to_vec())];
        assert_eq!(insert(&mut s, "Stage Band (In C) 2_4.lim", LIME).to_running(), "\u{1c}music0~Stage_Band_(In_C)_2_4.lim\u{1f}");
        assert_eq!(insert(&mut s, "\u{e9}tude.midi", MIDI).to_running(), "\u{1c}music1~tude.midi\u{1f}");
        let f = files(&s);
        assert_eq!(f[0], MusicFile { number: 0, ext: "lim".into(), bytes: LIME.to_vec() });
        assert_eq!((f[1].number, f[1].ext.as_str(), f[1].bytes.as_slice()), (1, "", MIDI));
        // The layout of the section, and the length its descriptor gives.
        let section = &s.iter().find(|x| x.0 == SLOT).unwrap().2;
        assert_eq!(&section[..16], b"\0\0\0\0\0\0\0\x06lim\0\0\0\0\0");
        assert_eq!(entries_len(section), 32);
        assert_eq!(whole_section(section, 0, 32), Some(section.as_slice()));
        assert_eq!(whole_section(&section[..section.len() - 1], 0, 32), None);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn only_music_named_in_the_text_is_kept() {
        let mut s = Vec::new();
        insert(&mut s, "a.lim", LIME);
        insert(&mut s, "b.mid", MIDI);
        let mut all = s.clone();
        keep_used(&mut all, "x \u{1c}music1~b.mid\u{1f} \u{1c}musical\u{1f}");
        assert_eq!(files(&all).iter().map(|f| f.number).collect::<Vec<_>>(), [1]);
        keep_used(&mut all, "[music1]");
        assert!(all.is_empty());
        assert_eq!(files(&after_save(all, &s)).len(), 2);
        keep_used(&mut s, "\u{1c}music\u{1f}\u{1c}music1\u{1f}");
        assert_eq!(files(&s).len(), 2);
    }

    #[test]
    fn a_document_file_keeps_its_music() {
        let mut doc = crate::dxfile::DxDocument {
            kind: crate::DocumentKind::Print,
            version: 1,
            page_numbering: [0; 5],
            translated_line: false,
            six_key: false,
            tables: Default::default(),
            text: String::new(),
            styles: Vec::new(),
            style_index: Vec::new(),
            coded_view: false,
            hyphenation: 2,
            view_font: 1201,
            settings: Vec::new(),
            embosser: "Mine".into(),
            sections: vec![(143, 5, b"extra".to_vec())],
            layout: None,
            print_page: (0, 0),
            caret: 0,
            ebraille: None,
        };
        doc.text = format!("Play this:{}The end.", insert(&mut doc.sections, "tune.mid", MIDI).to_running());
        let bytes = crate::dxfile::write(&doc);
        let back = crate::dxfile::read(&bytes).unwrap();
        assert_eq!(files(&back.sections), files(&doc.sections));
        assert_eq!((back.embosser.as_str(), back.sections.len()), ("Mine", 2));
        // The descriptor: kind 300 and the length of one entry.
        let at = 10 + SLOT;
        assert_eq!((&bytes[at..at + 2], &bytes[at + 6..at + 10]), (&[1u8, 44][..], &[0u8, 0, 0, 16][..]));
    }

    #[test]
    fn a_music_code_ends_the_line() {
        let layout = crate::format::Layout::braille(40, 25);
        let doc = Shown::from_running("abc \u{1c}music0~tune.mid\u{1f}def\u{1c}l\u{1f}\u{1c}music1\u{1f}ghi");
        let lines: Vec<String> = crate::format::format(&doc, &layout, None)[0].lines.iter().map(|l| l.text.trim_end().to_string()).take(3).collect();
        assert_eq!(lines, ["abc", "def", "ghi"]);
    }

    #[test]
    fn music_of_a_document_put_in_gets_free_numbers() {
        let (mut here, mut there) = (Vec::new(), Vec::new());
        insert(&mut here, "a.lim", LIME);
        insert(&mut there, "b.mid", MIDI);
        insert(&mut there, "c.lim", LIME);
        let text = join(&mut here, &there, "\u{1c}music0~b.mid\u{1f}, \u{1c}music1~c.lim\u{1f}, \u{1c}l\u{1f}");
        assert_eq!(text, "\u{1c}music2~b.mid\u{1f}, \u{1c}music1~c.lim\u{1f}, \u{1c}l\u{1f}");
        let f = files(&here);
        assert_eq!(f.iter().map(|f| f.number).collect::<Vec<_>>(), [0, 2, 1]);
        assert_eq!(f[1].bytes, MIDI);
    }
}
