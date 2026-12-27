//! Kindle books (plan line D21, BrailleCraft's own addition): DRM-free MOBI, PRC, AZW and AZW3 files, read into the
//! HTML page the EPUB import makes (`epub::Book`), which goes through the HTML import chain (`Recipe::Mobi`).
//!
//! The file is a Palm database. Record 0 holds the PalmDOC and MOBI headers and the metadata (EXTH); the text records
//! after it are joined and decompressed into one HTML text (MOBI 7), or into the files of a KF8 book, whose skeletons
//! and fragments two indexes list. After ABL Reader's reader of the same formats. Every offset is checked against the
//! record it is read from, so that a damaged file gives a message.

use crate::ebraille::Metadata;
use crate::epub::{self, Book};

/// The message for a file that holds no Kindle book BrailleCraft reads.
pub const NOT_A_BOOK: &str = crate::mark!("This file is not a Kindle book that can be read. BrailleCraft reads MOBI and AZW3 books.");

/// The message for a Print Replica book.
const REPLICA: &str = crate::mark!("This Kindle book is a Print Replica, which holds pictures of its pages and no text to import.");

const DAMAGED: &str = crate::mark!("This Kindle book is damaged and cannot be read");

/// "No such record" in a header.
const NONE: u32 = u32::MAX;

fn damaged(what: &str) -> String {
    format!("{DAMAGED}: {what}.")
}

fn u16_at(b: &[u8], at: usize) -> Result<usize, String> {
    match b.get(at..).and_then(|b| b.first_chunk()) {
        Some(b) => Ok(usize::from(u16::from_be_bytes(*b))),
        None => Err(damaged("a record is cut short")),
    }
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..).and_then(|b| b.first_chunk()).map(|b| u32::from_be_bytes(*b)).ok_or_else(|| damaged("a record is cut short"))
}

/// Whether the bytes are a Palm database holding a Mobipocket or Kindle book, or a PalmDOC text.
pub fn is_mobi(bytes: &[u8]) -> bool {
    bytes.get(60..68).is_some_and(|t| t == b"BOOKMOBI" || t == b"TEXtREAd")
}

/// The records of a Palm database.
struct Records<'a> {
    bytes: &'a [u8],
    offsets: Vec<usize>,
}

impl<'a> Records<'a> {
    fn read(bytes: &'a [u8]) -> Result<Self, String> {
        let count = u16_at(bytes, 76)?;
        let mut offsets = Vec::with_capacity(count + 1);
        for i in 0..count {
            offsets.push(u32_at(bytes, 78 + i * 8)? as usize);
        }
        offsets.push(bytes.len());
        if count == 0 || !offsets.is_sorted() {
            return Err(damaged("its record list is wrong"));
        }
        Ok(Records { bytes, offsets })
    }

    fn len(&self) -> usize {
        self.offsets.len() - 1
    }

    fn get(&self, index: usize) -> Result<&'a [u8], String> {
        match (self.offsets.get(index), self.offsets.get(index.saturating_add(1))) {
            (Some(&from), Some(&to)) => Ok(&self.bytes[from..to]),
            _ => Err(damaged("a record is missing")),
        }
    }
}

/// A record 0: the PalmDOC header, the MOBI header's fields the import needs, and the metadata records.
struct Header<'a> {
    compression: usize,
    text_records: usize,
    record_size: usize,
    encrypted: bool,
    encoding: u32,
    version: u32,
    full_name: &'a [u8],
    locale: u32,
    huff: (u32, u32),
    extra_data: usize,
    fragments: u32,
    skeletons: u32,
    flows: u32,
    exth: Vec<(u32, &'a [u8])>,
}

impl<'a> Header<'a> {
    fn read(record: &'a [u8]) -> Result<Self, String> {
        let mut h = Header {
            compression: u16_at(record, 0)?,
            text_records: u16_at(record, 8)?,
            record_size: u16_at(record, 10)?,
            encrypted: u16_at(record, 12)? != 0,
            encoding: 1252,
            version: 0,
            full_name: &[],
            locale: 0,
            huff: (NONE, 0),
            extra_data: 0,
            fragments: NONE,
            skeletons: NONE,
            flows: NONE,
            exth: Vec::new(),
        };
        if record.get(16..20) != Some(b"MOBI") {
            return Ok(h);
        }
        let end = 16 + u32_at(record, 20)? as usize;
        if end > record.len() {
            return Err(damaged("its header is cut short"));
        }
        // A field counts only when the header is long enough to hold it.
        let field = |at: usize, missing: u32| if at + 4 <= end { u32_at(record, at) } else { Ok(missing) };
        h.encoding = field(28, 1252)?;
        h.version = field(36, 0)?;
        h.locale = field(92, 0)?;
        h.huff = (field(112, NONE)?, field(116, 0)?);
        let (name, length) = (field(84, 0)? as usize, field(88, 0)? as usize);
        h.full_name = record.get(name..name.saturating_add(length)).unwrap_or_default();
        if end >= 244 {
            h.extra_data = u16_at(record, 242)?;
        }
        if h.version == 8 {
            h.fragments = field(248, NONE)?;
            h.skeletons = field(252, NONE)?;
            // With one flow the record number means nothing.
            if field(196, 0)? > 1 {
                h.flows = field(192, NONE)?;
            }
        }
        if field(128, 0)? & 0x40 != 0 && record.get(end..end + 4) == Some(b"EXTH") {
            let mut at = end + 12;
            for _ in 0..u32_at(record, end + 8)? {
                let (Ok(kind), Ok(size)) = (u32_at(record, at), u32_at(record, at + 4)) else { break };
                let Some(value) = record.get(at + 8..at.saturating_add(size as usize)) else { break };
                h.exth.push((kind, value));
                at += size as usize;
            }
        }
        Ok(h)
    }

    fn is_kf8(&self) -> bool {
        self.version == 8 && self.skeletons != NONE
    }

    fn decode(&self, bytes: &[u8]) -> String {
        let encoding = match self.encoding {
            65001 => encoding_rs::UTF_8,
            1250 => encoding_rs::WINDOWS_1250,
            1251 => encoding_rs::WINDOWS_1251,
            _ => encoding_rs::WINDOWS_1252,
        };
        let text = encoding.decode_without_bom_handling(bytes).0;
        // Control characters old books hold as marks of their own.
        text.chars().filter(|c| !matches!(c, '\0' | '\u{2}' | '\u{1e}')).collect()
    }

    /// The metadata values of a kind, as plain text.
    fn values(&self, kind: u32) -> Vec<String> {
        let plain = |v: &[u8]| {
            let text = crate::docx::decode_entities(&crate::mathml::named_characters(&epub::strip_tags(&self.decode(v))));
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        self.exth.iter().filter(|(k, _)| *k == kind).map(|(_, v)| plain(v)).filter(|v| !v.is_empty()).collect()
    }

    fn metadata(&self) -> Metadata {
        let mut titles = self.values(503);
        if titles.is_empty() {
            titles.extend(Some(self.decode(self.full_name).trim().to_string()).filter(|t| !t.is_empty()));
        }
        let mut languages = self.values(524);
        if languages.is_empty() {
            languages.extend(language(self.locale).map(str::to_string));
        }
        Metadata {
            titles,
            languages,
            creators: self.values(100),
            publishers: self.values(101),
            description: self.values(103).into_iter().next().unwrap_or_default(),
            source: self.values(104).into_iter().next().unwrap_or_default(),
            subjects: self.values(105),
            rights: self.values(109),
            ..Default::default()
        }
    }
}

/// The language of a MOBI locale (its low byte, a Windows primary language).
fn language(locale: u32) -> Option<&'static str> {
    const LANGUAGES: [(u32, &str); 38] = [
        (0x01, "ar"), (0x02, "bg"), (0x03, "ca"), (0x04, "zh"), (0x05, "cs"), (0x06, "da"), (0x07, "de"), (0x08, "el"),
        (0x09, "en"), (0x0a, "es"), (0x0b, "fi"), (0x0c, "fr"), (0x0d, "he"), (0x0e, "hu"), (0x0f, "is"), (0x10, "it"),
        (0x11, "ja"), (0x12, "ko"), (0x13, "nl"), (0x14, "no"), (0x15, "pl"), (0x16, "pt"), (0x18, "ro"), (0x19, "ru"),
        (0x1a, "hr"), (0x1b, "sk"), (0x1c, "sq"), (0x1d, "sv"), (0x1e, "th"), (0x1f, "tr"), (0x21, "id"), (0x22, "uk"),
        (0x24, "sl"), (0x25, "et"), (0x26, "lv"), (0x27, "lt"), (0x36, "af"), (0x39, "hi"),
    ];
    LANGUAGES.iter().find(|(id, _)| *id == locale & 0xff).map(|(_, tag)| *tag)
}

/// Reads the book: its text in reading order as one HTML page, and its metadata.
pub fn read(bytes: &[u8]) -> Result<Book, String> {
    if bytes.starts_with(b"\xeaDRMION\xee") {
        return Err(epub::PROTECTED.to_string());
    }
    if !is_mobi(bytes) {
        return Err(NOT_A_BOOK.to_string());
    }
    let records = Records::read(bytes)?;
    let first = Header::read(records.get(0)?)?;
    // A joint file holds the book twice; its KF8 half begins at the record EXTH 121 names, after a BOUNDARY record.
    let half = first.exth.iter().find(|(k, v)| *k == 121 && v.len() == 4).and_then(|(_, v)| u32_at(v, 0).ok()).map(|n| n as usize);
    let mut base = 0;
    let mut header = first;
    if let Some(at) = half.filter(|&at| at > 0 && records.get(at - 1).is_ok_and(|r| r.starts_with(b"BOUNDARY"))) {
        if let Some(kf8) = records.get(at).and_then(Header::read).ok().filter(Header::is_kf8) {
            (base, header) = (at, kf8);
        }
    }
    if header.encrypted {
        return Err(epub::PROTECTED.to_string());
    }
    let text = text(&records, &header, base)?;
    if text.starts_with(b"%MOP") {
        return Err(REPLICA.to_string());
    }
    let html = if &bytes[60..68] == b"TEXtREAd" {
        epub::paged(std::iter::once(plain_text(&header.decode(&text))))
    } else if header.is_kf8() {
        epub::paged(kf8_files(&records, &header, base, &text)?.iter().map(|file| epub::content(file, &[])))
    } else {
        epub::paged(pages(&epub::content(&headings(&header.decode(&text)), &[])).into_iter())
    };
    let mut metadata = header.metadata();
    if metadata.titles.is_empty() {
        let name = bytes[..32].split(|b| *b == 0).next().unwrap_or_default();
        metadata.titles.push(encoding_rs::WINDOWS_1252.decode_without_bom_handling(name).0.replace('_', " "));
    }
    Ok(Book { html, metadata })
}

/// A PalmDOC text's paragraphs: parted by empty lines, or each line when it has none.
fn plain_text(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mark = if text.trim().contains("\n\n") { "\n\n" } else { "\n" };
    let mut out = String::new();
    for paragraph in text.split(mark) {
        let paragraph = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
        if !paragraph.is_empty() {
            out.push_str("<p>");
            crate::word::escape(&paragraph, &mut out);
            out.push_str("</p>\n");
        }
    }
    out
}

/// MOBI 7 books made by Amazon's program have their headings as centred paragraphs in large print: such a paragraph is a
/// heading again, of a level by its size (7 is h1, 4 is h4).
fn headings(html: &str) -> String {
    const LONGEST: usize = 2000;
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("<p ") {
        let end = epub::tag_end(rest, at);
        let near = (end..rest.len().min(end + LONGEST)).rev().find(|&k| rest.is_char_boundary(k)).unwrap_or(end);
        let heading = Some(&rest[at..end]).filter(|tag| epub::tag_attr(tag, "align").as_deref() == Some("center")).and_then(|_| {
            let length = rest[end..near].find("</p>")?;
            let inside = rest[end..end + length].trim();
            // Every line of it in large print, with nothing but line breaks between.
            let (mut text, mut level, mut left) = (String::new(), 0, inside);
            while let Some(open) = left.find("<font") {
                let font = epub::tag_end(left, open);
                let close = font + left[font..].find("</font>")?;
                let size: usize = epub::tag_attr(&left[open..font], "size")?.parse().ok()?;
                level = level.max(8usize.checked_sub(size).filter(|l| (1..=4).contains(l))?);
                if !epub::strip_tags(&left[..open]).trim().is_empty() {
                    return None;
                }
                text.push_str(&left[..open]);
                text.push_str(left[font..close].trim());
                left = &left[close + 7..];
            }
            if epub::strip_tags(&text).trim().is_empty() || !epub::strip_tags(left).trim().is_empty() {
                return None;
            }
            Some((format!("<h{level}>{text}{left}</h{level}>"), end + length + 4))
        });
        out.push_str(&rest[..at]);
        let next = match heading {
            Some((heading, next)) => {
                out.push_str(&heading);
                next
            }
            None => {
                out.push_str(&rest[at..end]);
                end
            }
        };
        rest = &rest[next..];
    }
    out.push_str(rest);
    out
}

/// A MOBI 7 text parted at its page breaks. Mobipocket's other elements are left out, and the end tags
/// of elements that have nothing in them.
fn pages(html: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let end = epub::tag_end(rest, at);
        let name = epub::tag_name(&rest[at..end]);
        let empty = rest[at..].starts_with("</") && matches!(name.as_str(), "br" | "hr");
        let kept = if empty || name.starts_with("mbp:") { at } else { end };
        if let Some(page) = out.last_mut() {
            page.push_str(&rest[..kept]);
        }
        if name == "mbp:pagebreak" {
            out.push(String::new());
        }
        rest = &rest[end..];
    }
    if let Some(page) = out.last_mut() {
        page.push_str(rest);
    }
    out
}

/// The text records of the header at record `base`, decompressed and joined.
fn text(records: &Records, h: &Header, base: usize) -> Result<Vec<u8>, String> {
    let count = h.text_records.min(records.len() - base - 1);
    let mut huff = match h.compression {
        1 | 2 => None,
        17480 if h.huff.0 != NONE && h.huff.1 > 1 => {
            let first = base.saturating_add(h.huff.0 as usize);
            let mut huff = Huff::read(records.get(first)?)?;
            for i in 1..h.huff.1 as usize {
                huff.add_phrases(records.get(first.saturating_add(i))?)?;
            }
            Some(huff)
        }
        _ => return Err(damaged("its text is compressed in an unknown way")),
    };
    // A record holds one page of text, 4096 bytes in most books.
    let limit = count * h.record_size.max(4096) + 65536;
    let mut out = Vec::new();
    for i in 1..=count {
        let record = without_trailing(records.get(base + i)?, h.extra_data);
        match &mut huff {
            Some(huff) => huff.unpack(record, 0, &mut out)?,
            None if h.compression == 2 => palmdoc(record, &mut out)?,
            None => out.extend_from_slice(record),
        }
        if out.len() > limit {
            return Err(damaged("its text is longer than its records can hold"));
        }
    }
    Ok(out)
}

/// A text record without the entries after its text: one for every bit of the flags above the first, its size written
/// backward at its end; the first bit means the bytes of a character parted between two records.
fn without_trailing(record: &[u8], flags: usize) -> &[u8] {
    let mut end = record.len();
    for bit in 1..16 {
        if flags >> bit & 1 == 0 {
            continue;
        }
        let mut size = 0;
        for (k, &b) in record[..end].iter().rev().take(4).enumerate() {
            size |= usize::from(b & 0x7f) << (7 * k);
            if b & 0x80 != 0 {
                break;
            }
        }
        end = end.saturating_sub(size);
    }
    if flags & 1 != 0 && end > 0 {
        end = end.saturating_sub(usize::from(record[end - 1] & 3) + 1);
    }
    &record[..end]
}

/// PalmDOC decompression of a record (LZ77 with a space and a letter in one byte).
fn palmdoc(record: &[u8], out: &mut Vec<u8>) -> Result<(), String> {
    let start = out.len();
    let cut = || damaged("a text record is cut short");
    let mut i = 0;
    while i < record.len() {
        let c = record[i];
        i += 1;
        match c {
            0 | 0x09..=0x7f => out.push(c),
            0x01..=0x08 => {
                out.extend_from_slice(record.get(i..i + usize::from(c)).ok_or_else(cut)?);
                i += usize::from(c);
            }
            0x80..=0xbf => {
                let pair = usize::from(c) << 8 | usize::from(*record.get(i).ok_or_else(cut)?);
                i += 1;
                let distance = pair >> 3 & 0x7ff;
                if distance == 0 || distance > out.len() - start {
                    return Err(damaged("a text record refers to text before it"));
                }
                for _ in 0..(pair & 7) + 3 {
                    out.push(out[out.len() - distance]);
                }
            }
            0xc0.. => out.extend_from_slice(&[b' ', c ^ 0x80]),
        }
    }
    Ok(())
}

/// The code tables (HUFF record) and phrases (CDIC records) of HUFF/CDIC compression.
struct Huff {
    /// By a code's first byte: its length, whether that is all of it, and the greatest code of that length.
    first: Vec<(u32, bool, u64)>,
    /// By length: the least and greatest codes.
    range: Vec<(u64, u64)>,
    /// Each phrase, and whether it is written out; None while it is being written out.
    phrases: Vec<Option<(Vec<u8>, bool)>>,
}

impl Huff {
    fn read(record: &[u8]) -> Result<Self, String> {
        if !record.starts_with(b"HUFF") {
            return Err(damaged("its code table is missing"));
        }
        let (first_at, range_at) = (u32_at(record, 8)? as usize, u32_at(record, 12)? as usize);
        let greatest = |code: u32, length: u32| ((u64::from(code) + 1) << (32 - length)) - 1;
        let mut first = Vec::with_capacity(256);
        for i in 0..256 {
            let v = u32_at(record, first_at.saturating_add(i * 4))?;
            let (length, whole) = (v & 0x1f, v & 0x80 != 0);
            if length == 0 || (length <= 8 && !whole) {
                return Err(damaged("its code table is wrong"));
            }
            first.push((length, whole, greatest(v >> 8, length)));
        }
        let mut range = vec![(0, u64::from(u32::MAX))];
        for length in 1..=32u32 {
            let at = range_at.saturating_add((length as usize - 1) * 8);
            range.push((u64::from(u32_at(record, at)?) << (32 - length), greatest(u32_at(record, at.saturating_add(4))?, length)));
        }
        Ok(Huff { first, range, phrases: Vec::new() })
    }

    fn add_phrases(&mut self, record: &[u8]) -> Result<(), String> {
        let (total, bits) = (u32_at(record, 8)? as usize, u32_at(record, 12)?);
        if !record.starts_with(b"CDIC") || bits > 20 {
            return Err(damaged("its phrase table is wrong"));
        }
        for i in 0..total.saturating_sub(self.phrases.len()).min(1 << bits) {
            let at = 16 + u16_at(record, 16 + i * 2)?;
            let length = u16_at(record, at)?;
            let phrase = record.get(at + 2..at + 2 + (length & 0x7fff)).ok_or_else(|| damaged("its phrase table is cut short"))?;
            self.phrases.push(Some((phrase.to_vec(), length & 0x8000 != 0)));
        }
        Ok(())
    }

    fn unpack(&mut self, input: &[u8], depth: usize, out: &mut Vec<u8>) -> Result<(), String> {
        let wrong = || damaged("its text does not fit its code table");
        let start = out.len();
        let mut at = 0u64;
        let bits = input.len() as u64 * 8;
        loop {
            // The next 32 bits, zeros after the end.
            let byte = (at / 8) as usize;
            let window = (0..5).fold(0u64, |w, k| w << 8 | u64::from(input.get(byte + k).copied().unwrap_or(0)));
            let code = window >> (8 - at % 8) & u64::from(u32::MAX);
            let (mut length, whole, mut greatest) = self.first[(code >> 24) as usize];
            if !whole {
                while length <= 32 && code < self.range[length as usize].0 {
                    length += 1;
                }
                greatest = self.range.get(length as usize).ok_or_else(wrong)?.1;
            }
            at += u64::from(length);
            if at > bits {
                return Ok(());
            }
            let index = (greatest.checked_sub(code).ok_or_else(wrong)? >> (32 - length)) as usize;
            let slot = self.phrases.get_mut(index).ok_or_else(wrong)?;
            let (mut phrase, plain) = slot.take().ok_or_else(wrong)?;
            if !plain {
                // Compressed itself: written out once. A phrase inside itself finds None.
                if depth > 32 {
                    return Err(wrong());
                }
                let packed = std::mem::take(&mut phrase);
                self.unpack(&packed, depth + 1, &mut phrase)?;
            }
            out.extend_from_slice(&phrase);
            self.phrases[index] = Some((phrase, true));
            if out.len() - start > 65536 {
                return Err(wrong());
            }
        }
    }
}

/// An entry of an index: its name and its values by tag.
type Entry = (Vec<u8>, Vec<(u8, Vec<usize>)>);

fn value(entry: &Entry, tag: u8, k: usize) -> Option<usize> {
    entry.1.iter().find(|(t, _)| *t == tag).and_then(|(_, v)| v.get(k).copied())
}

/// A number of seven bits a byte, the last byte marked by its high bit; the place after it.
fn number(b: &[u8], at: &mut usize) -> usize {
    let mut n = 0usize;
    for &c in b.get(*at..).unwrap_or_default().iter().take(8) {
        *at += 1;
        n = n << 7 | usize::from(c & 0x7f);
        if c & 0x80 != 0 {
            break;
        }
    }
    n
}

/// The index whose first record is `at`: an INDX header and a TAGX table that says how the entries' values are
/// written, then the records of entries.
fn index(records: &Records, at: usize) -> Result<Vec<Entry>, String> {
    let wrong = || damaged("an index is wrong");
    let head = records.get(at)?;
    if !head.starts_with(b"INDX") {
        return Err(wrong());
    }
    let count = u32_at(head, 24)? as usize;
    let tagx = Some(u32_at(head, 180).unwrap_or(0) as usize)
        .filter(|&t| head.get(t..).is_some_and(|r| r.starts_with(b"TAGX")))
        .or_else(|| head.windows(4).position(|w| w == b"TAGX"))
        .ok_or_else(wrong)?;
    let controls = u32_at(head, tagx + 8)? as usize;
    let tags = head.get(tagx + 12..tagx.saturating_add(u32_at(head, tagx + 4)? as usize)).ok_or_else(wrong)?;
    let mut out = Vec::new();
    for r in 1..=count {
        let record = records.get(at.saturating_add(r))?;
        let places = u32_at(record, 20)? as usize;
        let entries = u32_at(record, 24)? as usize;
        for j in 0..entries {
            let place = |j: usize| u16_at(record, places.saturating_add(4 + 2 * j));
            let from = place(j)?;
            let to = if j + 1 < entries { place(j + 1)? } else { places };
            let entry = record.get(from..to).ok_or_else(wrong)?;
            let length = usize::from(*entry.first().ok_or_else(wrong)?);
            let name = entry.get(1..1 + length).ok_or_else(wrong)?;
            out.push((name.to_vec(), values(&entry[1 + length..], controls, tags)));
        }
    }
    Ok(out)
}

/// An entry's values: the control bytes say how many groups each tag has (or, all bits of its mask set, that the
/// length of its values in bytes comes first), then the values.
fn values(entry: &[u8], controls: usize, tags: &[u8]) -> Vec<(u8, Vec<usize>)> {
    let mut control = 0;
    let mut at = controls;
    let mut plan = Vec::new();
    for t in tags.chunks_exact(4) {
        let (tag, per_group, mask, end) = (t[0], usize::from(t[1]), t[2], t[3]);
        if end == 1 {
            control += 1;
            continue;
        }
        let bits = entry.get(control).copied().unwrap_or(0) & mask;
        if bits == 0 || control >= controls {
            continue;
        }
        if bits == mask && mask.count_ones() > 1 {
            plan.push((tag, None, number(entry, &mut at)));
        } else {
            plan.push((tag, Some(usize::from(bits >> mask.trailing_zeros()) * per_group), 0));
        }
    }
    let mut out = Vec::new();
    for (tag, count, length) in plan {
        let end = at.saturating_add(length);
        let mut found = Vec::new();
        while at < entry.len() && count.map_or(at < end, |n| found.len() < n) {
            found.push(number(entry, &mut at));
        }
        out.push((tag, found));
    }
    out
}

/// The files of a KF8 book: each skeleton of the first flow with its fragments put in their places, and the SVG
/// pictures kept in the other flows in place of the elements that name them.
fn kf8_files(records: &Records, h: &Header, base: usize, text: &[u8]) -> Result<Vec<String>, String> {
    let mut flows = Vec::new();
    if h.flows != NONE {
        let table = records.get(base.saturating_add(h.flows as usize))?;
        if !table.starts_with(b"FDST") {
            return Err(damaged("its table of parts is missing"));
        }
        let at = u32_at(table, 4)? as usize;
        for i in 0..u32_at(table, 8)? as usize {
            let from = u32_at(table, at.saturating_add(i * 8))? as usize;
            let to = u32_at(table, at.saturating_add(i * 8 + 4))? as usize;
            flows.push(text.get(from..to.min(text.len())).unwrap_or_default());
        }
    }
    let main = flows.first().copied().unwrap_or(text);
    let skeletons = index(records, base.saturating_add(h.skeletons as usize))?;
    let fragments = if h.fragments == NONE { Vec::new() } else { index(records, base.saturating_add(h.fragments as usize))? };
    let mut fragments = fragments.iter();
    let mut out = Vec::new();
    for skeleton in &skeletons {
        let (Some(start), Some(length)) = (value(skeleton, 6, 0), value(skeleton, 6, 1)) else { continue };
        let mut from = start.saturating_add(length).min(main.len());
        let start = start.min(from);
        // The file's pieces in order: the skeleton is cut where each fragment goes, and a fragment may go inside one
        // put in before it.
        let mut file = main[start..from].to_vec();
        for fragment in fragments.by_ref().take(value(skeleton, 1, 0).unwrap_or(0)) {
            let place = std::str::from_utf8(&fragment.0).ok().and_then(|n| n.trim().parse::<usize>().ok()).unwrap_or(usize::MAX);
            let place = place.saturating_sub(start).min(file.len());
            let to = from.saturating_add(value(fragment, 6, 1).unwrap_or(0)).min(main.len());
            file.splice(place..place, main[from..to].iter().copied());
            from = to;
        }
        let file = with_flows(&h.decode(&file), h, &flows);
        let sheet = |href: &str| flow_number(href.strip_prefix(NAMED)?).and_then(|n| flows.get(n)).map(|f| h.decode(f));
        out.push(crate::list_css::applied(&file, &sheet).into_owned());
    }
    if out.is_empty() {
        out.push(h.decode(main));
    }
    Ok(out)
}

/// What stands before the number of a flow in an address.
const NAMED: &str = "kindle:flow:";

fn flow_number(address: &str) -> Option<usize> {
    address.split(|c: char| !c.is_ascii_alphanumeric()).next().and_then(|n| usize::from_str_radix(n, 32).ok())
}

/// A file with the SVG pictures of the flows its elements name (kindle:flow:0002) in the places of those elements. One
/// that has its own alt text stays.
fn with_flows(file: &str, h: &Header, flows: &[&[u8]]) -> String {
    let mut out = String::with_capacity(file.len());
    let mut rest = file;
    while let Some(at) = rest.find(NAMED) {
        let Some(open) = rest[..at].rfind('<') else { break };
        let end = epub::tag_end(rest, open);
        if end <= at {
            // In the text, not in an element.
            out.push_str(&rest[..at + NAMED.len()]);
            rest = &rest[at + NAMED.len()..];
            continue;
        }
        let tag = &rest[open..end];
        let flow = flow_number(&rest[at + NAMED.len()..]);
        let svg = flow.and_then(|n| flows.get(n)).map(|f| h.decode(f)).and_then(|f| f.find("<svg").map(|k| f[k..].to_string()));
        out.push_str(&rest[..open]);
        match svg {
            Some(svg) if epub::tag_attr(tag, "alt").is_none_or(|a| a.trim().is_empty()) => out.push_str(&svg),
            _ => out.push_str(tag),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_chain::{self, tests::Shipped, Recipe};

    fn be(n: usize) -> [u8; 4] {
        (n as u32).to_be_bytes()
    }

    fn put(b: &mut [u8], at: usize, value: &[u8]) {
        b[at..at + value.len()].copy_from_slice(value);
    }

    /// A Palm database of these records.
    fn database(kind: &[u8; 8], records: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![0; 78 + records.len() * 8];
        put(&mut out, 0, b"A_Name");
        put(&mut out, 60, kind);
        put(&mut out, 76, &(records.len() as u16).to_be_bytes());
        for (i, r) in records.iter().enumerate() {
            let at = be(out.len());
            put(&mut out, 78 + i * 8, &at);
            out.extend_from_slice(r);
        }
        out
    }

    /// A record 0: MOBI header of `version` for one text record, and the metadata.
    fn header(compression: u16, version: usize, exth: &[(usize, &[u8])]) -> Vec<u8> {
        let mut h = vec![0; 16 + 264];
        put(&mut h, 0, &compression.to_be_bytes());
        put(&mut h, 8, &[0, 1, 0x10, 0]);
        put(&mut h, 16, b"MOBI");
        for (at, n) in [(20, 264), (28, 65001), (36, version), (92, 9), (112, NONE as usize), (128, 0x40)] {
            put(&mut h, at, &be(n));
        }
        for at in [192, 248, 252] {
            put(&mut h, at, &be(NONE as usize));
        }
        h.extend_from_slice(b"EXTH\0\0\0\0");
        h.extend(be(exth.len()));
        for (kind, value) in exth {
            h.extend(be(*kind));
            h.extend(be(value.len() + 8));
            h.extend_from_slice(value);
        }
        h
    }

    /// An index of entries whose values are of tags 1 (one) and 6 (two).
    fn index_records(entries: &[(&str, u8, [u8; 2])]) -> [Vec<u8>; 2] {
        let mut head = vec![0; 184];
        put(&mut head, 0, b"INDX");
        put(&mut head, 24, &be(1));
        put(&mut head, 180, &be(184));
        head.extend_from_slice(b"TAGX");
        head.extend(be(24));
        head.extend(be(1));
        head.extend([1, 1, 1, 0, 6, 2, 2, 0, 0, 0, 0, 1]);
        let mut record = vec![0; 184];
        put(&mut record, 0, b"INDX");
        let mut places = b"IDXT".to_vec();
        for (name, one, six) in entries {
            places.extend((record.len() as u16).to_be_bytes());
            record.push(name.len() as u8);
            record.extend(name.bytes());
            record.extend([3, one | 0x80, six[0] | 0x80, six[1] | 0x80]);
        }
        let at = be(record.len());
        put(&mut record, 20, &at);
        put(&mut record, 24, &be(entries.len()));
        record.extend(places);
        [head, record]
    }

    #[test]
    fn a_mobi_7_book() {
        let text = "<html><head><guide></guide></head><body><p align=\"center\"><font size=\"7\">Title</font></p><mbp:pagebreak/><mbp:pagebreak/>\
                    <p align=\"center\"><font size=\"5\">One <b>two</b></font><br></br><font size=\"5\"> three</font></p><p align=\"center\"><font size=\"5\">A</font> b</p><p width=\"1em\"><a filepos=000123>Café</a> <font size=\"2\">small</font><img recindex=\"00001\" alt=\"A cat\"/></p></body></html>";
        // The text with an entry of three bytes after it, its size last.
        let mut record = text.as_bytes().to_vec();
        record.extend([b'x', b'x', 0x83]);
        let mut h = header(1, 6, &[(100, b"Ann &amp; Bob"), (100, b"Carol"), (503, "Café".as_bytes()), (103, b"<p>About it</p>")]);
        put(&mut h, 242, &[0, 2]);
        let book = database(b"BOOKMOBI", &[h.clone(), record.clone()]);
        assert!(is_mobi(&book));
        let read = super::read(&book).unwrap();
        assert_eq!(read.html, "<html><body><h1>Title</h1><bc:hardpage/><h3>One <b>two</b><br>three</h3><p align=\"center\"><font size=\"5\">A</font> b</p><p width=\"1em\"><a>Café</a> <font size=\"2\">small</font> A cat </p></body></html>");
        assert_eq!((read.metadata.titles, read.metadata.creators), (vec!["Café".to_string()], vec!["Ann & Bob".to_string(), "Carol".into()]));
        assert_eq!((read.metadata.languages, read.metadata.description), (vec!["en".to_string()], "About it".to_string()));
        let got = import_chain::run(&book, &Recipe::Mobi(crate::word::Options::default(), 0), &Shipped);
        assert!(got.errors.is_empty() && got.metadata.is_some(), "{:?}", got.errors);
        // Protected books, and those with no text.
        put(&mut h, 12, &[0, 2]);
        assert_eq!(super::read(&database(b"BOOKMOBI", &[h.clone(), record])).unwrap_err(), epub::PROTECTED);
        put(&mut h, 12, &[0, 0]);
        assert_eq!(super::read(&database(b"BOOKMOBI", &[h, b"%MOP\x81".to_vec()])).unwrap_err(), REPLICA);
        assert_eq!(super::read(b"TPZ0").unwrap_err(), NOT_A_BOOK);
        // Cut anywhere, a message.
        for end in 0..book.len() {
            let _ = super::read(&book[..end]);
        }
    }

    #[test]
    fn a_kf8_book() {
        let skeleton = "<html><body><div></div></body></html>";
        let (one, two) = ("<p>One <span></span></p>", "<b>in</b><img src=\"kindle:flow:0001?mime=image/svg+xml\"/>");
        let second = "<html><body><h1>Next</h1><a href=\"kindle:pos:fid:0000:off:0\">back</a></body></html>";
        let main = format!("{skeleton}{one}{two}{second}");
        let svg = "<?xml version=\"1.0\"?><svg><title>A drawing</title></svg>";
        let at = |s: &str| skeleton.find(s).unwrap();
        let first = at("</div>");
        let inside = first + one.find("</span>").unwrap();
        let mut h = header(1, 8, &[]);
        for (at, n) in [(192, 6), (196, 2), (248, 4), (252, 2)] {
            put(&mut h, at, &be(n));
        }
        let mut flows = b"FDST".to_vec();
        for n in [12, 2, 0, main.len(), main.len(), main.len() + svg.len()] {
            flows.extend(be(n));
        }
        let skeletons = [("SKEL0", 2, [0, skeleton.len() as u8]), ("SKEL1", 0, [0, 0])];
        let start = skeleton.len() + one.len() + two.len();
        assert!(start < 128 + 0x80 && second.len() < 128);
        let [a, mut b] = index_records(&skeletons);
        // The second skeleton starts past 127: its number takes two bytes.
        let entry = b.windows(5).position(|w| w == b"SKEL1").unwrap() + 5;
        b.splice(entry + 2..entry + 4, [(start >> 7) as u8, (start & 0x7f) as u8 | 0x80, second.len() as u8 | 0x80]);
        let moved = be(b.windows(4).position(|w| w == b"IDXT").unwrap());
        put(&mut b, 20, &moved);
        let (first, inside) = (format!("{first:010}"), format!("{inside:010}"));
        let [c, d] = index_records(&[(&first, 0, [0, one.len() as u8]), (&inside, 0, [0, two.len() as u8])]);
        let mut kf8 = vec![h, format!("{main}{svg}").into_bytes(), a, b, c, d, flows];
        let want = "<html><body><div><p>One <span><b>in</b> A drawing </span></p></div><bc:hardpage/><h1>Next</h1><a>back</a></body></html>";
        assert_eq!(super::read(&database(b"BOOKMOBI", &kf8)).unwrap().html, want);
        // The same as the second half of a joint file.
        let mut joint = vec![header(1, 6, &[(121, &be(3))]), b"<html><body>Old</body></html>".to_vec(), b"BOUNDARY".to_vec()];
        joint.append(&mut kf8);
        let joint = database(b"BOOKMOBI", &joint);
        assert_eq!(super::read(&joint).unwrap().html, want);
        for end in 0..joint.len() {
            let _ = super::read(&joint[..end]);
        }
        // Any byte wrong: a message or other text, never a stop.
        for k in 0..joint.len() {
            let mut wrong = joint.clone();
            wrong[k] ^= 0xff;
            let _ = super::read(&wrong);
        }
    }

    #[test]
    fn compressed_text() {
        let mut out = Vec::new();
        palmdoc(&[b'a', b'b', 0x80, 0x11, 0xc3, 2, 0xe9, 0xe9], &mut out).unwrap();
        assert_eq!(out, b"ababab C\xe9\xe9");
        assert!(palmdoc(&[0x80, 0x11], &mut Vec::new()).is_err() && palmdoc(&[5, 1], &mut Vec::new()).is_err());

        // Codes: 1 is the phrase "the ", 01 "cat", 001 a phrase of phrases, every code of three bits or fewer whole.
        let mut huff = b"HUFF\0\0\0\x18".to_vec();
        huff.extend(be(24));
        huff.extend(be(24 + 1024));
        huff.extend([0; 8]);
        for i in 0..256usize {
            let (length, greatest) = if i & 0x80 != 0 { (1, 1) } else if i & 0x40 != 0 { (2, 2) } else { (3, 3) };
            huff.extend(be(greatest << 8 | 0x80 | length));
        }
        huff.extend([0; 256]);
        let phrases: [(&[u8], usize); 3] = [(b"the ", 0x8000), (b"cat", 0x8000), (&[0b1010_1011], 0)];
        // A code's phrase is its distance from the greatest code of its length: 1 -> 0, 01 -> 1, 001 -> 2.
        let mut cdic = b"CDIC\0\0\0\x10".to_vec();
        cdic.extend(be(3));
        cdic.extend(be(2));
        let mut body = Vec::new();
        for (text, flag) in phrases {
            cdic.extend(((6 + body.len()) as u16).to_be_bytes());
            body.extend(((text.len() | flag) as u16).to_be_bytes());
            body.extend_from_slice(text);
        }
        cdic.extend(body);
        let mut packed = Huff::read(&huff).unwrap();
        packed.add_phrases(&cdic).unwrap();
        let mut out = Vec::new();
        packed.unpack(&[0b1001_1011], 0, &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "the the catcatcatthe the catthe ");
    }

    #[test]
    fn a_palmdoc_text() {
        let mut h = vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 16, 0, 0, 0, 0, 0];
        let read = super::read(&database(b"TEXtREAd", &[h.clone(), b"One\r\nline\r\n\r\nTwo & <3".to_vec()])).unwrap();
        assert_eq!(read.html, "<html><body><p>One line</p>\n<p>Two &amp; &lt;3</p>\n</body></html>");
        assert_eq!(read.metadata.titles, ["A Name"]);
        h[1] = 9;
        assert!(super::read(&database(b"TEXtREAd", &[h, vec![b'a']])).unwrap_err().contains("unknown way"));
    }

    /// Real books (BC_KINDLE_SAMPLES, a folder of Kindle files) import with no step failing.
    #[test]
    #[ignore = "needs BC_KINDLE_SAMPLES"]
    fn the_sample_kindle_files_import() {
        for entry in std::fs::read_dir(std::env::var("BC_KINDLE_SAMPLES").unwrap()).unwrap() {
            let path = entry.unwrap().path();
            let got = import_chain::run(&std::fs::read(&path).unwrap(), &Recipe::Mobi(crate::word::Options::default(), 0), &Shipped);
            assert!(got.errors.is_empty() && got.text.len() > 1000, "{}: {:?}", path.display(), got.errors);
        }
    }
}
