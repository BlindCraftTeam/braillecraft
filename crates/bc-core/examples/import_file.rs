//! Imports one file through its recipe and reports the time it took, the size of the result and the process's peak
//! memory, for the large-document measurements (plan line L1). Usage:
//!
//!   cargo run --release -p bc-core --example import_file -- <file> [markdown|html|docx|doc|odt|xlsx|daisy|bbx|brf|text|coded-text|coded-braille] [out] [autosave folder]
//!
//! A fourth argument names a folder in which one autosave pass is timed on the result as the desktop pass does it
//! (the running text from the shown text, the document file bytes, bc00000.asv, the index autosave.new renamed over
//! autosave.txt).
//!
//! The kind defaults to the file's extension. The rule scripts, scan tables and character maps are read from the
//! repository's tables folder.

use bc_core::import_chain::{self, Files, Recipe};
use bc_core::rule_script::RuleScript;
use std::path::PathBuf;
use std::time::Instant;

struct Shipped(PathBuf);

impl Files for Shipped {
    fn scan_table(&self, name: &str) -> Result<Vec<u8>, String> {
        std::fs::read(self.0.join("scan").join(name)).map_err(|e| e.to_string())
    }
    fn rule_script(&self, name: &str) -> Result<RuleScript, String> {
        RuleScript::open(&self.0.join("rule-scripts").join(name)).map_err(|e| e.to_string())
    }
    fn unimap_tables(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        import_chain::UNIMAP_TABLES
            .iter()
            .map(|n| std::fs::read(self.0.join("unimap").join(n)).map(|b| (n.to_string(), b)).map_err(|e| e.to_string()))
            .collect()
    }
    fn word_map(&self, name: &str) -> Result<String, String> {
        std::fs::read(self.0.join("word-styles").join(format!("{name}.map"))).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| e.to_string())
    }
}

/// A field of the kernel's status file for this process, in kilobytes (Linux only; 0 elsewhere): VmHWM is the peak
/// resident memory, VmRSS the resident memory now.
fn status_kb(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with(field)).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
        .unwrap_or(0)
}

fn peak_rss_kb() -> u64 {
    status_kb("VmHWM:")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1) else {
        eprintln!("usage: import_file <file> [kind]");
        std::process::exit(2);
    };
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let kind = args.get(2).cloned().unwrap_or(match ext.as_str() {
        "md" | "markdown" => "markdown".into(),
        "epub" => "epub".into(),
        "mobi" | "azw3" | "prc" => "mobi".into(),
        "fb2" => "fb2".into(),
        "pptx" => "pptx".into(),
        "ebrl" => "ebrl".into(),
        "htm" | "html" => "html".into(),
        "docx" => "docx".into(),
        "doc" => "doc".into(),
        "rtf" => "rtf".into(),
        "odt" => "odt".into(),
        "xlsx" => "xlsx".into(),
        "xls" => "xls".into(),
        "ods" => "ods".into(),
        "csv" => "csv".into(),
        "tsv" | "tab" => "tsv".into(),
        "xml" => "daisy".into(),
        "pages" => "pages".into(),
        "wp" | "wpd" | "wp5" | "wp6" => "wp".into(),
        "hwp" => "hwp".into(),
        "tex" => "tex".into(),
        "brf" => "brf".into(),
        "bru" => "coded-braille".into(),
        _ => "text".into(),
    });
    let recipe = match kind.as_str() {
        "markdown" => Recipe::Markdown(bc_core::word::Options::default(), 0),
        "epub" => Recipe::Epub(bc_core::word::Options::default(), 0),
        "pptx" => Recipe::Pptx(bc_core::word::Options { slide_notes: true, ..Default::default() }, 0),
        "ebrl" => Recipe::Ebraille(bc_core::word::Options::default()),
        "html" => Recipe::Html(bc_core::word::Options::default(), 0),
        "docx" => Recipe::Docx(bc_core::word::Options::default(), "default".into(), 0),
        "doc" => Recipe::Doc(bc_core::word::Options::default(), "default".into(), 0),
        "rtf" => Recipe::Rtf(bc_core::word::Options::default(), "default".into(), 0),
        "odt" => Recipe::OpenDocument(bc_core::word::Options::default(), 0),
        "xlsx" => Recipe::Excel(bc_core::word::Options::default(), 0),
        "xls" => Recipe::Xls(bc_core::word::Options::default(), 0),
        "ods" => Recipe::Ods(bc_core::word::Options::default(), 0),
        "csv" => Recipe::Csv(bc_core::word::Options::default(), 0, false),
        "tsv" => Recipe::Csv(bc_core::word::Options::default(), 0, true),
        "bbx" => Recipe::Bbx(bc_core::word::Options::default(), 0),
        "daisy" => Recipe::Daisy(bc_core::word::Options::default(), 0),
        "pages" => Recipe::Pages(bc_core::word::Options::default(), "default".into(), 0),
        "wp" => Recipe::WordPerfect(bc_core::wp_import::Options::default(), bc_core::word::Options::default()),
        "hwp" => Recipe::Hangul(bc_core::word::Options::default(), 0),
        "tex" => Recipe::Latex(bc_core::word::Options::default(), 0),
        "mobi" => Recipe::Mobi(bc_core::word::Options::default(), 0),
        "fb2" => Recipe::Fb2(bc_core::word::Options::default(), 0),
        "xmldoc" => Recipe::XmlDoc(bc_core::word::Options::default(), 0),
        "scribus" => Recipe::Scribus(bc_core::word::Options::default(), 0),
        "asciidoc" => Recipe::AsciiDoc(bc_core::word::Options::default(), 0),
        "rst" => Recipe::Rst(bc_core::word::Options::default(), 0),
        "mml" => Recipe::MathMl(bc_core::word::Options::default(), 0),
        "asciimath" => Recipe::AsciiMath(bc_core::word::Options::default(), 0),
        "notebook" => Recipe::Mavis(bc_core::word::Options::default()),
        "brf" => Recipe::FormattedBraille(bc_core::braide::Settings::default()),
        "coded-braille" => Recipe::CodedBraille,
        "coded-text" => Recipe::CodedText(bc_core::word::Options::default(), "UTF-8".into(), 0),
        _ => Recipe::FormattedText(bc_core::word::Options::default(), "WINDOWS-1252".into(), 0),
    };
    let tables = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tables");
    let bytes = std::fs::read(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let before = peak_rss_kb();
    let start = Instant::now();
    // Each step as it finishes: the text size after it, the memory in use and the peak so far.
    let mut last = Instant::now();
    let mut steps = |name: &str, len: usize| {
        println!(
            "  step {name:<24} {:>9} bytes  {:.2} s  live {} MB  peak {} MB",
            len,
            last.elapsed().as_secs_f64(),
            status_kb("VmRSS:") / 1024,
            status_kb("VmHWM:") / 1024
        );
        last = Instant::now();
    };
    let got = import_chain::run_with(&bytes, &recipe, &Shipped(tables), &mut steps);
    let took = start.elapsed();
    let text = bc_core::internal::decode(&got.text);
    println!("file: {path} ({} bytes), kind: {kind}", bytes.len());
    println!("time: {:.2} s", took.as_secs_f64());
    println!("result: {} internal bytes, {} characters, {} codes", got.text.len(), text.chars().count(), got.text.iter().filter(|&&b| b == 0x1c).count());
    println!("peak memory: {} MB (before the import {} MB)", peak_rss_kb() / 1024, before / 1024);
    if !got.errors.is_empty() {
        println!("errors: {}", got.errors.join("; "));
    }
    if got.warnings.long_page || got.warnings.wide_line {
        println!("warnings: long page {}, wide line {}", got.warnings.long_page, got.warnings.wide_line);
    }
    println!("first 300 characters: {:?}", text.chars().take(300).collect::<String>());
    // A third argument names a file the whole internal text is written to (to compare two builds' results).
    if let Some(out) = args.get(3).filter(|o| !o.is_empty() && o.as_str() != "-") {
        std::fs::write(out, &got.text).unwrap_or_else(|e| eprintln!("{out}: {e}"));
    }
    if let Some(dir) = args.get(4) {
        autosave_pass(std::path::Path::new(dir), &text, path);
    }
}

/// One autosave pass over one changed document holding `running`, timed (spec B3, the large-document measurement).
fn autosave_pass(dir: &std::path::Path, running: &str, name: &str) {
    use bc_core::autosave::{file_name, Entry, Origin, INDEX, INDEX_NEW};
    let start = Instant::now();
    let shown = bc_core::doctext::Shown::from_running(running);
    let made = start.elapsed();
    let pass = Instant::now();
    let text = shown.to_running();
    let ran = pass.elapsed();
    let doc = bc_core::dxfile::DxDocument {
        kind: bc_core::DocumentKind::Print,
        version: 1,
        page_numbering: [0; 5],
        translated_line: false,
        six_key: false,
        tables: ["amerc".into(), "AMEDXP".into(), "AMEBPC".into(), "AMEDXB".into()],
        text,
        styles: Vec::new(),
        style_index: Vec::new(),
        coded_view: false,
        hyphenation: 2,
        view_font: 1201,
        settings: Vec::new(),
        embosser: String::new(),
        sections: Vec::new(),
        layout: None,
        print_page: (0, 0),
        caret: 0,
        ebraille: None,
    };
    let bytes = bc_core::dxfile::write(&doc);
    let built = pass.elapsed() - ran;
    std::fs::create_dir_all(dir).expect("autosave folder");
    std::fs::write(dir.join(file_name(0)), &bytes).expect("autosave file");
    let line = Entry { number: 0, origin: Origin::Unsaved(name.into()) }.line();
    std::fs::write(dir.join(INDEX_NEW), line).expect("index");
    let _ = std::fs::remove_file(dir.join(INDEX));
    std::fs::rename(dir.join(INDEX_NEW), dir.join(INDEX)).expect("rename");
    println!(
        "autosave pass: {:.3} s ({} bytes; running text {:.3} s, document bytes {:.3} s, writing {:.3} s; the shown text made first {:.3} s, not part of a pass)",
        pass.elapsed().as_secs_f64(),
        bytes.len(),
        ran.as_secs_f64(),
        built.as_secs_f64(),
        (pass.elapsed() - built - ran).as_secs_f64(),
        made.as_secs_f64()
    );
}
