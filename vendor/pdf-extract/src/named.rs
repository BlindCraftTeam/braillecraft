//! BrailleCraft: the character maps PDF knows by name (PDF 1.7 section 9.7.5.2) and the Unicode text of the characters
//! of Adobe's character collections, from Adobe's own files (cmaps.bin, packed by tools/pdf/make_cmaps.py, which
//! describes the format; ADOBE-CMAP-LICENSE.txt has their license).

use crate::cmap::{CidRange, CodeRange};
use std::sync::OnceLock;

static PACKED: &[u8] = include_bytes!("cmaps.bin");

struct Collection {
    ordering: String,
    at: usize,
    count: usize,
    text: OnceLock<Vec<u32>>,
}

struct Map {
    name: String,
    collection: usize,
    wmode: u8,
    parent: Option<usize>,
    codespace: Vec<CodeRange>,
    at: usize,
    count: usize,
    ranges: OnceLock<Vec<CidRange>>,
}

struct Data {
    bytes: Vec<u8>,
    collections: Vec<Collection>,
    texts: Vec<String>,
    maps: Vec<Map>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn number(&mut self) -> u32 {
        let (mut n, mut shift) = (0u32, 0);
        while let Some(&b) = self.bytes.get(self.at) {
            self.at += 1;
            n |= u32::from(b & 0x7f).checked_shl(shift).unwrap_or(0);
            shift += 7;
            if b & 0x80 == 0 {
                break;
            }
        }
        n
    }
    fn signed(&mut self) -> i64 {
        let n = i64::from(self.number());
        if n & 1 == 0 { n >> 1 } else { -((n + 1) >> 1) }
    }
    fn name(&mut self) -> String {
        let length = usize::from(self.bytes.get(self.at).copied().unwrap_or(0));
        let s = self.bytes.get(self.at + 1..self.at + 1 + length).unwrap_or(&[]);
        self.at += 1 + length;
        String::from_utf8_lossy(s).into_owned()
    }
}

fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| {
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib(PACKED).unwrap_or_default();
        let mut r = Reader { bytes: &bytes, at: 0 };
        let mut collections = Vec::new();
        for _ in 0..r.number() {
            let ordering = r.name();
            let count = r.number() as usize;
            let at = r.at;
            for _ in 0..count {
                r.number();
            }
            collections.push(Collection { ordering, at, count, text: OnceLock::new() });
        }
        let texts = (0..r.number()).map(|_| r.name()).collect();
        let mut maps = Vec::new();
        for _ in 0..r.number() {
            let name = r.name();
            let collection = r.number() as usize;
            let wmode = r.number() as u8;
            let parent = (r.number() as usize).checked_sub(1);
            let codespace = (0..r.number()).map(|_| CodeRange { width: r.number(), start: r.number(), end: r.number() }).collect();
            let count = r.number() as usize;
            let at = r.at;
            for _ in 0..count * 3 {
                r.number();
            }
            maps.push(Map { name, collection, wmode, parent, codespace, at, count, ranges: OnceLock::new() });
        }
        Data { bytes, collections, texts, maps }
    })
}

fn ranges(map: &'static Map) -> &'static [CidRange] {
    map.ranges.get_or_init(|| {
        let mut r = Reader { bytes: &data().bytes, at: map.at };
        let (mut last, mut expect) = (-1i64, 0i64);
        (0..map.count)
            .map(|_| {
                let lo = last + 1 + i64::from(r.number());
                let hi = lo + i64::from(r.number());
                let cid = expect + r.signed();
                last = hi;
                expect = cid + hi - lo + 1;
                CidRange { lo: lo as u32, hi: hi as u32, cid: cid as u32 }
            })
            .collect()
    })
}

/// A character map known by its name: its codes, and the collection's character number of each.
#[derive(Clone)]
pub struct Named {
    /// The collection the numbers are of (`text`).
    pub collection: usize,
    /// 1 for a map of vertical writing.
    pub wmode: u8,
    pub codespace: Vec<CodeRange>,
    /// The map's own ranges, then those of the maps it is built on; each sorted by code.
    layers: Vec<&'static [CidRange]>,
}

impl Named {
    /// The collection's number of the character with this code.
    pub fn cid(&self, code: u32) -> Option<u32> {
        self.layers.iter().find_map(|layer| {
            let i = layer.partition_point(|r| r.hi < code);
            layer.get(i).filter(|r| r.lo <= code).map(|r| r.cid + (code - r.lo))
        })
    }
}

/// The map of this name, if Adobe has one.
pub fn lookup(name: &str) -> Option<Named> {
    let d = data();
    let first = d.maps.iter().position(|m| m.name == name)?;
    let (mut layers, mut codespace, mut at) = (Vec::new(), Vec::new(), Some(first));
    while let Some(i) = at.filter(|_| layers.len() < 8) {
        let map = &d.maps[i];
        layers.push(ranges(map));
        if codespace.is_empty() {
            codespace = map.codespace.clone();
        }
        at = map.parent;
    }
    Some(Named { collection: d.maps[first].collection, wmode: d.maps[first].wmode, codespace, layers })
}

/// The collection of this ordering of Adobe's ("Japan1", "GB1", "CNS1", "Korea1", "KR").
pub fn collection(ordering: &str) -> Option<usize> {
    data().collections.iter().position(|c| c.ordering == ordering)
}

/// The Unicode text of a collection's character.
pub fn text(collection: usize, cid: u32) -> Option<String> {
    let d = data();
    let c = d.collections.get(collection)?;
    let table = c.text.get_or_init(|| {
        let mut r = Reader { bytes: &d.bytes, at: c.at };
        let mut before = 0i64;
        (0..c.count)
            .map(|_| {
                before = before + 1 + r.signed();
                before as u32
            })
            .collect()
    });
    match *table.get(cid as usize)? {
        0 => None,
        n if n >= 0x11_0000 => d.texts.get((n - 0x11_0000) as usize).cloned(),
        n => char::from_u32(n).map(String::from),
    }
}
