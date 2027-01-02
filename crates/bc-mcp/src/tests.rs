//! The server over a headless session on the repository's data: the lifecycle, the tool list, and the tools an
//! agent would call in order.

use serde_json::{json, Value};

use crate::headless::{DataDirs, Headless};
use crate::server::Server;

fn server() -> Server {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    Server::new(Box::new(Headless::open(DataDirs::under(&root)).unwrap()))
}

fn call(s: &mut Server, id: u64, method: &str, params: Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string();
    serde_json::from_str(&s.handle_line(&line).expect("a reply")).unwrap()
}

fn tool(s: &mut Server, name: &str, args: Value) -> (bool, String) {
    let r = call(s, 9, "tools/call", json!({"name": name, "arguments": args}));
    let result = &r["result"];
    (result["isError"].as_bool().unwrap_or(true), result["content"][0]["text"].as_str().unwrap_or("").to_string())
}

#[test]
fn lifecycle_and_tool_list() {
    let mut s = server();
    let r = call(&mut s, 1, "initialize", json!({"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}));
    assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(r["result"]["serverInfo"]["name"], "braillecraft");
    assert!(s.handle_line(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string()).is_none());
    assert!(s.is_initialized());
    let r = call(&mut s, 2, "tools/list", json!({}));
    let names: Vec<&str> = r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for n in ["list_commands", "execute", "translate", "back_translate", "format_document", "export_file", "import_file", "emboss_bytes", "list_tables", "list_templates", "list_embossers", "inspect_document", "type_text", "select_text", "undo", "redo", "screenshot", "key"] {
        assert!(names.contains(&n), "{n} missing from {names:?}");
    }
    let r = call(&mut s, 3, "resources/list", json!({}));
    assert_eq!(r["result"]["resources"].as_array().unwrap().len(), 5);
    let r = call(&mut s, 4, "nothing/here", json!({}));
    assert_eq!(r["error"]["code"], -32601);
    assert_eq!(serde_json::from_str::<Value>(&s.handle_line("{not json").unwrap()).unwrap()["error"]["code"], -32700);
}

/// Layout, Generate Table of Contents from the headings of a translated document, and again in its place.
#[test]
fn contents_list() {
    let mut s = server();
    let make = json!({"command": 1413, "params": {"page_numbers": "braille"}});
    let (err, text) = tool(&mut s, "execute", make.clone());
    assert!(err && text.contains("1109"), "{text}");
    tool(&mut s, "execute", json!({"command": 1101, "params": {"template": "English (UEB) - BANA"}}));
    tool(&mut s, "type_text", json!({"text": "[es~h1.]The Cat[ee~h1.][es~para.]Words.[ee~para.][pg][es~h2.]The Dog[ee~h2.][es~para.]More.[ee~para.]"}));
    tool(&mut s, "execute", json!({"command": 1109}));
    tool(&mut s, "select_text", json!({"from": 0, "to": 0}));
    let mut before = String::new();
    for _ in 0..2 {
        let (err, text) = tool(&mut s, "execute", make.clone());
        assert!(!err, "{text}");
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["entries"], 2);
        let (_, text) = tool(&mut s, "format_document", json!({}));
        let v: Value = serde_json::from_str(&text).unwrap();
        let first: Vec<&str> = v["shown"][0]["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
        assert!(first[0].contains(",3t5ts"), "{first:?}");
        assert!(first.iter().any(|l| l.starts_with(",! ,cat \"\"") && l.ends_with("#b")), "{first:?}");
        assert!(first.iter().any(|l| l.starts_with("  ,! ,dog \"\"") && l.ends_with("#c")), "{first:?}");
        assert!(before.is_empty() || before == text);
        before = text;
    }
}

/// Chinese characters typed into a print document are written as Pinyin, as when a file with them is opened.
#[test]
fn typed_chinese_is_pinyin() {
    let mut s = server();
    let (err, text) = tool(&mut s, "type_text", json!({"text": "ab \u{4f60}\u{597d}\u{4e2d}\u{6587} cd"}));
    assert!(!err, "{text}");
    let (_, text) = tool(&mut s, "get_text", json!({}));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["text"], "ab n\u{1d0}h\u{1ce}o zh\u{14d}ngw\u{e9}n cd", "{text}");
}

/// Characters no saved document has a code for are written as when a file with them is opened: a Korean syllable as its
/// letters, a Greek vowel and its marks apart, a braille pattern as direct braille.
#[test]
fn typed_letters_with_no_code_are_written_out() {
    let mut s = server();
    let (err, text) = tool(&mut s, "type_text", json!({"text": "\u{d55c} \u{1f04}\u{2801} [pg]x\u{1f600}"}));
    assert!(!err, "{text}");
    let (_, text) = tool(&mut s, "get_text", json!({}));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["text"], "\u{1112}\u{1161}\u{11ab} \u{3b1}\u{313}\u{301}[q~a] [pg]x*", "{text}");
}

/// Typed text holds the sign the letter table gives for a character no document can hold, or "*" where it has none, so
/// the document still translates; given text with such
/// a character is refused with the character named.
#[test]
fn a_character_no_document_holds_is_a_star() {
    let mut s = server();
    let (err, text) = tool(&mut s, "type_text", json!({"text": "a \u{229b} \u{1f600} b"}));
    assert!(!err, "{text}");
    let (_, text) = tool(&mut s, "get_text", json!({}));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["text"], "a \u{22c5} * b", "{text}");
    let (err, text) = tool(&mut s, "translate", json!({}));
    assert!(!err, "{text}");
    let (err, text) = tool(&mut s, "translate", json!({"text": "a \u{229b} b"}));
    assert!(err && text.contains("U+229B") && text.contains("cannot be translated"), "{text}");
}

#[test]
fn commands_text_translation_and_pages() {
    let mut s = server();
    let (err, text) = tool(&mut s, "list_commands", json!({"query": "translate"}));
    assert!(!err, "{text}");
    let list: Vec<Value> = serde_json::from_str(&text).unwrap();
    assert!(list.iter().any(|c| c["id"] == 1109 && c["headless"] == true), "{text}");
    let (err, text) = tool(&mut s, "type_text", json!({"text": "[es~h1.]Title[ee~h1.][es~para.]The cat sat.[ee~para.]"}));
    assert!(!err, "{text}");
    let (err, text) = tool(&mut s, "inspect_document", json!({}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["kind"], "print");
    assert_eq!(v["template"], "English (UEB) - basic");
    assert!(v["characters"].as_u64().unwrap() > 20, "{text}");
    // Translation of given text, then of the document (which becomes braille).
    let (err, text) = tool(&mut s, "translate", json!({"text": "The cat sat."}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["braille"], ",! cat sat4", "{text}");
    assert_eq!(v["unicode"].as_str().unwrap().chars().next().map(|c| c as u32), Some(0x2820));
    // The hard hyphen an underscore ends with is a cell too.
    let (_, text) = tool(&mut s, "translate", json!({"text": "a_b"}));
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["unicode"], "\u{2801}\u{2828}\u{2824}\u{2803}");
    let (err, text) = tool(&mut s, "execute", json!({"command": 1109}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["kind"], "braille");
    let (err, text) = tool(&mut s, "format_document", json!({"cells": 40, "lines": 25}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["pages"], 1, "{text}");
    let lines = v["shown"][0]["lines"].as_array().unwrap();
    assert!(lines.iter().any(|l| l.as_str().unwrap().contains(",! cat sat4")), "{text}");
    let (err, text) = tool(&mut s, "back_translate", json!({"text": ",! cat sat4"}));
    assert!(!err, "{text}");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["print"], "The cat sat.");
    // Emboss bytes for the braille document.
    let (err, text) = tool(&mut s, "emboss_bytes", json!({"cells": 40, "lines": 25}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["bytes"].as_u64().unwrap() > 10, "{text}");
    assert_eq!(crate::unbase64(v["base64"].as_str().unwrap()).unwrap().len() as u64, v["bytes"].as_u64().unwrap());
    // A network embosser gets those bytes over TCP (plan line D11).
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("tcp://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let got = std::thread::spawn(move || {
        let mut all = Vec::new();
        std::io::Read::read_to_end(&mut listener.accept().unwrap().0, &mut all).unwrap();
        all
    });
    let (err, text) = tool(&mut s, "emboss_bytes", json!({"cells": 40, "lines": 25, "port": url}));
    assert!(!err, "{text}");
    assert_eq!(got.join().unwrap(), crate::unbase64(v["base64"].as_str().unwrap()).unwrap());
    // An Interpoint 55 job goes through its own dot rendering: the escape protocol's job start (spec B30.4).
    let (err, text) = tool(&mut s, "emboss_bytes", json!({"cells": 40, "lines": 25, "embosser": "Interpoint NV Elekul 55"}));
    assert!(!err, "{text}");
    let p55 = crate::unbase64(serde_json::from_str::<Value>(&text).unwrap()["base64"].as_str().unwrap()).unwrap();
    assert!(p55.starts_with(&[0x1b, b'I' - 0x40, 1]), "{:?}", &p55[..p55.len().min(8)]);
    // With a banner page the job has one side more, the first.
    let job = |s: &mut _, embosser: &str, banner: bool| {
        let (err, text) = tool(s, "emboss_bytes", json!({"cells": 40, "lines": 25, "embosser": embosser, "copies": 2, "banner": banner}));
        assert!(!err, "{text}");
        crate::unbase64(serde_json::from_str::<Value>(&text).unwrap()["base64"].as_str().unwrap()).unwrap()
    };
    let sheets = |job: &[u8]| job.iter().filter(|b| **b == 0x0c).count();
    // The Index makes the copies itself, but not of the banner: with one they are sent one by one.
    for (embosser, copies_more) in [("Index Everest-D V5", 1), ("", 0)] {
        let (without, with) = (job(&mut s, embosser, false), job(&mut s, embosser, true));
        assert_eq!(sheets(&with), sheets(&without) + 1 + copies_more, "{embosser}");
        // An embosser that takes pictures gets the side as dots, its words too.
        assert_eq!(String::from_utf8_lossy(&with).to_lowercase().contains("2 copies"), embosser.is_empty());
    }
    let (err, text) = tool(&mut s, "emboss_bytes", json!({"embosser": "No Such Embosser"}));
    assert!(err && text.contains("not found"), "{text}");
    // Undo brings the print document back.
    let (err, text) = tool(&mut s, "undo", json!({}));
    assert!(!err, "{text}");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["kind"], "print");
    // A command that needs the program says so.
    let (err, text) = tool(&mut s, "execute", json!({"command": 3202}));
    assert!(err && text.contains("desktop program"), "{text}");
    let (err, text) = tool(&mut s, "screenshot", json!({}));
    assert!(err, "{text}");
}

#[test]
fn files_in_and_out() {
    let mut s = server();
    let dir = std::env::temp_dir().join(format!("braillecraft-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let md = dir.join("notes.md");
    std::fs::write(&md, "# Heading\n\nA paragraph with *emphasis*.\n\n- one\n- two\n").unwrap();
    let (err, text) = tool(&mut s, "open_document", json!({"path": md.display().to_string()}));
    assert!(!err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["kind"], "print");
    assert_eq!(v["name"], "notes.md");
    let (_, text) = tool(&mut s, "get_text", json!({}));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["text"].as_str().unwrap().contains("[es~h1.]Heading[ee~h1.]"), "{text}");
    for (name, kind) in [("out.dxp", "dxp"), ("out.htm", "htm"), ("out.md", "md"), ("out.tex", "tex"), ("out.txt", "txt"), ("out.prf", "prf"), ("out.lbf", "lbf"), ("out.epub", "epub"), ("out.docx", "docx"), ("out.odt", "odt"), ("out.rtf", "rtf")] {
        let p = dir.join(name);
        let (err, text) = tool(&mut s, "export_file", json!({"path": p.display().to_string()}));
        assert!(!err, "{kind}: {text}");
        assert!(std::fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false), "{kind} not written");
    }
    let saved = dir.join("saved.dxp");
    let (err, text) = tool(&mut s, "save_document", json!({"path": saved.display().to_string()}));
    assert!(!err, "{text}");
    let (err, text) = tool(&mut s, "open_document", json!({"path": saved.display().to_string()}));
    assert!(!err, "{text}");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["name"], "saved.dxp");
    // The OpenDocument and RTF files open again, with the heading and the text.
    for name in ["out.odt", "out.rtf"] {
        let (err, text) = tool(&mut s, "open_document", json!({"path": dir.join(name).display().to_string()}));
        assert!(!err, "{name}: {text}");
        let (err, text) = tool(&mut s, "get_text", json!({}));
        assert!(!err && text.contains("h1") && text.contains("paragraph"), "{name}: {text}");
    }
    let (err, text) = tool(&mut s, "open_document", json!({"path": saved.display().to_string()}));
    assert!(!err, "{text}");
    // Translated and written as BRF and PEF.
    let (err, text) = tool(&mut s, "translate", json!({}));
    assert!(!err, "{text}");
    for name in ["out.brf", "out.pef", "out.bru", "braille.md", "out.ebrl"] {
        let p = dir.join(name);
        let (err, text) = tool(&mut s, "export_file", json!({"path": p.display().to_string()}));
        assert!(!err, "{name}: {text}");
    }
    let brf = std::fs::read_to_string(dir.join("out.brf")).unwrap();
    // The heading and the paragraph both contracted: the h1 style holds no grade code, and the template's
    // initial codes are in force from the start.
    assert!(brf.contains(",h1d+") && brf.contains(",a p>agraph") && brf.contains('\u{c}'), "{brf:?}");
    // The EPUB 3 and eBraille packages: zips whose package.opf names its identifier's id.
    for name in ["out.epub", "out.ebrl"] {
        let parts = bc_core::docx::parts(&std::fs::read(dir.join(name)).unwrap()).unwrap();
        let opf = String::from_utf8(bc_core::docx::part(&parts, "package.opf").unwrap().to_vec()).unwrap();
        assert!(opf.contains("unique-identifier=\"pub-id\"") && opf.contains("<dc:identifier id=\"pub-id\">"), "{name}: {opf}");
    }
    let pef = std::fs::read_to_string(dir.join("out.pef")).unwrap();
    assert!(pef.contains("<row>") && pef.contains('\u{2800}'), "{pef}");
    // Lists.
    let (err, text) = tool(&mut s, "list_tables", json!({"query": "english"}));
    assert!(!err && text.contains("English") && text.contains("UEB"), "{text}");
    let (err, text) = tool(&mut s, "list_templates", json!({"query": "espanol"}));
    assert!(!err && text.contains("Espanol"), "{text}");
    let (err, text) = tool(&mut s, "list_embossers", json!({"query": "index"}));
    assert!(!err && text.contains("Index"), "{text}");
    // Windows text without a code page named, and with one in any case: the curly quotes and the dash of Windows-1252.
    let quoted = dir.join("quoted.txt");
    std::fs::write(&quoted, b"\x93Hi\x94 \x96 there\r\n").unwrap();
    for page in [json!({}), json!({"code_page": "windows-1252"})] {
        let mut args = page;
        (args["path"], args["kind"]) = (json!(quoted.display().to_string()), json!("CodedText"));
        let (err, text) = tool(&mut s, "open_document", args);
        assert!(!err, "{text}");
        let (_, text) = tool(&mut s, "get_text", json!({}));
        assert!(text.contains("\u{201c}Hi\u{201d} \u{2013} there"), "{text}");
    }
    // What the server does not use itself stays in a document it saves: the embosser setup with its page, the saved
    // view, the eBraille metadata and the embedded objects; an older table's name becomes the newer one's.
    use bc_core::dxfile;
    let kept = dir.join("kept.dxb");
    let mut doc = dxfile::read(&std::fs::read(&saved).unwrap()).unwrap();
    doc.kind = bc_core::DocumentKind::Braille;
    doc.embosser = "Index Everest-D V5".into();
    doc.layout = Some(dxfile::DxLayout { lines: 27, top_margin: 1, cells: 33, binding: 2, interpoint: true, banner: 0, interline: 0, double_size: 0, form: "11_w".into() });
    doc.view_font = 1203;
    doc.translated_line = true;
    doc.settings[64..66].copy_from_slice(&3u16.to_be_bytes());
    doc.sections.push((98, 3, b"printer".to_vec()));
    doc.ebraille = Some(bc_core::ebraille::opf_text(&bc_core::ebraille::Metadata::default()));
    doc.tables[0] = "NLAAUP".into();
    std::fs::write(&kept, dxfile::write(&doc)).unwrap();
    let before = dxfile::read(&std::fs::read(&kept).unwrap()).unwrap();
    let (err, text) = tool(&mut s, "open_document", json!({"path": kept.display().to_string()}));
    assert!(!err && text.contains("no longer used"), "{text}");
    let (err, text) = tool(&mut s, "save_document", json!({"path": kept.display().to_string()}));
    assert!(!err, "{text}");
    let after = dxfile::read(&std::fs::read(&kept).unwrap()).unwrap();
    assert_eq!(after.tables[0], "NLAACP");
    assert!(after.styles.iter().any(|s| s.0.eq_ignore_ascii_case("initial") && s.1.contains("g1l")));
    assert_eq!((&after.embosser, &after.layout, after.view_font, after.translated_line, &after.sections, &after.ebraille), (&before.embosser, &before.layout, 1203, true, &before.sections, &before.ebraille));
    assert_eq!(after.settings[64..66], [0, 3]);
    // A read root keeps files outside it out.
    let mut confined = Server::new(Box::new(Headless::open(DataDirs::under(&std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))).unwrap().with_roots(crate::headless::Roots { read: vec![dir.join("nowhere")], write: vec![] })));
    let (err, text) = tool(&mut confined, "open_document", json!({"path": md.display().to_string()}));
    assert!(err && text.contains("outside"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A PowerPoint presentation opened by an agent: its speaker notes only when the call asks for them (plan line D8).
#[test]
fn a_presentation_opens_with_or_without_its_speaker_notes() {
    let deck = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../bc-core/tests/samples/sample.pptx");
    let path = deck.to_string_lossy().into_owned();
    for (notes, expected) in [(false, false), (true, true)] {
        let mut s = server();
        let (err, text) = tool(&mut s, "open_document", json!({"path": path, "speaker_notes": notes}));
        assert!(!err, "{text}");
        let (err, text) = tool(&mut s, "get_text", json!({}));
        assert!(!err, "{text}");
        assert!(text.contains("Fire Safety"), "{text}");
        assert_eq!(text.contains("Remind everyone about the lifts."), expected, "{text}");
    }
}

/// A picture opened by an agent (plan line D14): read by text recognition as a scanned page, and the answer says so.
#[test]
fn a_picture_is_read_and_the_notes_say_so() {
    let picture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../bc-core/tests/samples/scanned.png");
    let mut s = server();
    let (err, text) = tool(&mut s, "open_document", json!({"path": picture.to_string_lossy()}));
    assert!(!err && text.contains("read by text recognition (OCR)"), "{text}");
    let (err, text) = tool(&mut s, "get_text", json!({}));
    assert!(!err && text.contains("Reading Scanned Pages") && text.contains("1993"), "{text}");
}

/// A BrailleBlaster file opened by an agent (plan line D17): its print text as found, its braille when asked for, and
/// what is said when there is none.
#[test]
fn a_brailleblaster_file_opens() {
    let dir = std::env::temp_dir().join(format!("bc-mcp-bbx-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.bbx");
    std::fs::write(&path, "<bbdoc xmlns:bb=\"b\"><SECTION><BLOCK bb:type=\"DEFAULT\">The nest</BLOCK></SECTION></bbdoc>").unwrap();
    let mut s = server();
    let (err, text) = tool(&mut s, "open_document", json!({"path": path.to_string_lossy()}));
    assert!(!err && text.contains("print"), "{text}");
    let (err, text) = tool(&mut s, "get_text", json!({}));
    assert!(!err && text.contains("The nest"), "{text}");
    let (err, text) = tool(&mut s, "open_document", json!({"path": path.to_string_lossy(), "kind": "BbxBraille"}));
    assert!(err && text.contains("holds no braille"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An InDesign file opened by an agent (plan line D13), its kind found from its content.
#[test]
fn an_indesign_document_opens() {
    use std::io::Read as _;
    let packed = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../bc-core/tests/samples/sample.indd.gz")).unwrap();
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(&packed[..]).read_to_end(&mut bytes).unwrap();
    let dir = std::env::temp_dir().join(format!("bc-mcp-indesign-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("marks.indd");
    std::fs::write(&path, bytes).unwrap();
    let mut s = server();
    let (err, text) = tool(&mut s, "open_document", json!({"path": path.to_string_lossy()}));
    assert!(!err, "{text}");
    let (err, text) = tool(&mut s, "get_text", json!({}));
    println!("{text}");
    assert!(!err && text.contains("\u{c0}\u{c1}\u{c2}\u{c3}\u{c4}\u{c5}") && !text.contains("br/"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A scanned PDF opened by an agent: its page read by text recognition (the models packaging/ocr-models.sh puts in
/// target/ocr-models), and the answer's notes say so (plan line D10).
#[test]
fn a_scanned_pdf_is_read_and_the_notes_say_so() {
    let pdf = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../bc-core/tests/samples/scanned.pdf");
    let mut s = server();
    let (err, text) = tool(&mut s, "open_document", json!({"path": pdf.to_string_lossy()}));
    assert!(!err, "{text}");
    assert!(text.contains("Page 1 had no text, so it was read by text recognition (OCR)."), "{text}");
    let (err, text) = tool(&mut s, "get_text", json!({}));
    assert!(!err, "{text}");
    assert!(text.contains("Reading Scanned Pages"), "{text}");
}

/// Every document in samples/ opens and translates; the poem keeps its lines, and the two math ones differ in code.
#[test]
fn sample_documents_open_and_translate() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let mut braille = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.ends_with(".svg") {
            continue;
        }
        let mut s = server();
        let (err, text) = tool(&mut s, "open_document", json!({"path": path.to_string_lossy()}));
        assert!(!err, "{name}: {text}");
        let (err, text) = tool(&mut s, "translate", json!({}));
        assert!(!err, "{name}: {text}");
        let (err, text) = tool(&mut s, "format_document", json!({}));
        assert!(!err, "{name}: {text}");
        braille.insert(name, text);
    }
    assert_eq!(braille.len(), 6);
    assert!(braille["Poem.dxp"].contains("xs w9d[s w>m & l[2"), "{}", braille["Poem.dxp"]);
    assert!(braille["Math in UEB.dxp"].contains(r##"#a/e\"6#c/e"##), "{}", braille["Math in UEB.dxp"]);
    assert!(braille["Math in Nemeth.dxp"].contains("?1/5#+?3/5#"), "{}", braille["Math in Nemeth.dxp"]);
}

#[test]
fn a_score_opens_as_braille_music() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../bc-core/tests/samples/music/trio.musicxml");
    let mut s = server();
    let mut open = |more: Value| {
        let mut p = json!({"path": path});
        p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let (err, text) = tool(&mut s, "open_document", p);
        assert!(!err, "{text}");
        tool(&mut s, "get_text", json!({})).1
    };
    let parts = open(json!({}));
    let full = open(json!({"music_score": "full"}));
    assert_eq!((parts.matches("[pg]").count(), full.matches("[pg]").count()), (2, 1));
    assert!(full.to_lowercase().contains(">vc'") && !parts.to_lowercase().contains(">vc'"), "{full}");
}
