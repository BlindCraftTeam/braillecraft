//! The tables shipped with BrailleCraft: a folder of table sources (.bmt) and its index (index.tsv), which names,
//! for each rules table code a document can carry, its scan table code, the table source that recreates the pair
//! and the language. A table is compiled the first time it is asked for and kept.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::{read_file, EngineError, Translator};

/// One line of the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableEntry {
    /// The rules table code a document names (small letters).
    pub rules: String,
    /// The scan table code that goes with it.
    pub scan: String,
    /// The table source's file name without ".bmt".
    pub table: String,
    pub language: String,
}

pub struct TableSet {
    folder: PathBuf,
    entries: Vec<TableEntry>,
    by_code: HashMap<String, usize>,
    compiled: RefCell<HashMap<usize, Rc<Translator>>>,
    /// The translators with another scan table than their source's: by the index line and the scan table code.
    paired: RefCell<HashMap<(usize, String), Rc<Translator>>>,
}

impl TableSet {
    /// Reads `folder`/index.tsv: lines of rules code, scan code, table name and language, separated by tabs;
    /// "#" starts a comment line.
    pub fn open(folder: impl AsRef<Path>) -> Result<TableSet, EngineError> {
        let folder = folder.as_ref().to_path_buf();
        let bytes = read_file(&folder.join("index.tsv"))?;
        let text = String::from_utf8_lossy(&bytes);
        let mut entries = Vec::new();
        for line in text.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 3 {
                return Err(EngineError::BadTable(format!("index.tsv: {line}")));
            }
            entries.push(TableEntry {
                rules: f[0].trim().to_lowercase(),
                scan: f[1].trim().to_lowercase(),
                table: f[2].trim().to_string(),
                language: f.get(3).map_or("", |s| s.trim()).to_string(),
            });
        }
        // A rules code listed more than once (with another scan table) is found by its first line.
        let mut by_code = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            by_code.entry(e.rules.clone()).or_insert(i);
        }
        Ok(TableSet { folder, entries, by_code, compiled: RefCell::new(HashMap::new()), paired: RefCell::new(HashMap::new()) })
    }

    pub fn entries(&self) -> &[TableEntry] {
        &self.entries
    }

    /// The index line for a rules table code (as a document names it, whatever the case).
    pub fn entry(&self, rules_code: &str) -> Option<&TableEntry> {
        self.by_code.get(&rules_code.trim().to_lowercase()).map(|&i| &self.entries[i])
    }

    /// The translator for a rules table code, compiled from its table source the first time.
    pub fn translator(&self, rules_code: &str) -> Result<Rc<Translator>, EngineError> {
        let code = rules_code.trim().to_lowercase();
        let Some(&i) = self.by_code.get(&code) else {
            return Err(EngineError::Read(format!("no translation table {rules_code} in {}", self.folder.display())));
        };
        self.compiled_at(i)
    }

    /// The translator for a rules table code with a given scan table code, as a document or an export step names the pair;
    /// with the rules table's own scan table when no scan table has that code.
    pub fn translator_with_scan(&self, rules_code: &str, scan_code: &str) -> Result<Rc<Translator>, EngineError> {
        let (rules, scan) = (rules_code.trim().to_lowercase(), scan_code.trim().to_lowercase());
        if let Some(i) = self.entries.iter().position(|e| e.rules == rules && e.scan == scan) {
            return self.compiled_at(i);
        }
        let own = self.translator(&rules)?;
        let key = (self.by_code[&rules], scan);
        Ok(self.paired.borrow_mut().entry(key).or_insert_with_key(|(_, scan)| Rc::new(own.with_scan_named(scan))).clone())
    }

    fn compiled_at(&self, i: usize) -> Result<Rc<Translator>, EngineError> {
        if let Some(t) = self.compiled.borrow().get(&i) {
            return Ok(t.clone());
        }
        let path = self.folder.join(format!("{}.bmt", self.entries[i].table));
        let source = String::from_utf8(read_file(&path)?)
            .map_err(|e| EngineError::Read(format!("{}: {e}", path.display())))?;
        let t = Rc::new(Translator::from_source(&source)?);
        self.compiled.borrow_mut().insert(i, t.clone());
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The scan table a document names is the one its text is read through: a learning step of UEB knows a passage of
    /// capitals and hands emphasis on as codes, and the same rules read with the general scan table do not.
    #[test]
    fn a_document_reads_through_its_own_scan_table() {
        let set = TableSet::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tables")).unwrap();
        for e in set.entries().iter().filter(|e| e.scan != "scan") {
            let source = std::fs::read_to_string(set.folder.join(format!("{}.bmt", e.table))).unwrap();
            let lines: Vec<&str> = source.lines().filter(|l| l.starts_with("scan ")).collect();
            let own = crate::engine::compile::scan_tables(&format!("scan-table x\n{}", lines.join("\n"))).unwrap();
            assert_eq!(Some(&own["x"]), crate::engine::named_scan_table(&e.scan).as_ref(), "{}", e.table);
        }
        let step = set.translator_with_scan("engun11", "enudxp").unwrap();
        let ueb = set.translator_with_scan("enuncp", "enudxp").unwrap();
        let general = set.translator_with_scan("engun11", "gendxp").unwrap();
        let text = "THIS IS A TEST";
        assert!(ueb.translate(text).unwrap().starts_with(",,,"), "{}", ueb.translate(text).unwrap());
        assert!(step.translate(text).unwrap().starts_with(",,,"), "{}", step.translate(text).unwrap());
        assert!(!general.translate(text).unwrap().starts_with(",,,"));
    }

    /// Every shipped table file is in the index, and every table a language names is there, but for Bashkir's from
    /// braille to print, which the list names and nobody has. (engine::tests compiles them all.)
    #[test]
    fn every_language_has_its_tables() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tables");
        let set = TableSet::open(&folder).unwrap();
        let mut named: Vec<String> = set.entries().iter().map(|e| format!("{}.bmt", e.table)).collect();
        named.sort();
        named.dedup();
        let mut files: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|f| f.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".bmt"))
            .collect();
        files.sort();
        assert_eq!(named, files);
        let list = crate::table_list::TableList::read(folder.join("languages.tsv")).unwrap();
        let mut missing = Vec::new();
        let mut first = std::collections::HashSet::new();
        for e in &list.entries {
            for code in [&e.tables[0], &e.tables[2]] {
                if set.entry(code).is_none() {
                    missing.push(format!("{}: {code}", e.name));
                }
            }
            for scan in [&e.tables[1], &e.tables[3]] {
                assert!(crate::engine::named_scan_table(scan).is_some(), "{}: {scan}", e.name);
            }
            // The scan table of the index is that of the first table set that names the rules table.
            for (rules, scan) in [(&e.tables[0], &e.tables[1]), (&e.tables[2], &e.tables[3])] {
                if first.insert(rules.clone()) {
                    assert_eq!(set.entry(rules).map_or(scan, |e| &e.scan), scan, "{}: {rules}", e.name);
                }
            }
        }
        assert_eq!(missing, ["Bashkir: bakacb"]);
    }
}
