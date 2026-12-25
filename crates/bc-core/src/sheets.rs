//! Spreadsheets the Excel 2007 stylesheet does not read (BrailleCraft's own addition, plan line D8): Excel 97-2003
//! workbooks (.xls, read by craft-xls) and binary ones (.xlsb, craft-xlsx), OpenDocument spreadsheets (.ods, craft-ods) and comma- or tab-separated text
//! (.csv and .tsv, craft-csv). Each is read into the tree `xml_import::excel` makes of a workbook, so it goes on
//! through the Excel recipe's steps (spec B23): each sheet a table (its cells by row and column), a page break between
//! sheets.

use crate::docx::{Element, Node};

/// A cell's value as the Excel recipe takes it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Text, shown as it is.
    Text(String),
    /// A number with its number format, shown by the Excel import's number formatter (`xml_import::excel_number`).
    Number { value: String, format: String },
}

/// A cell: zero-based row and column, and its value.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub row: u32,
    pub col: u32,
    pub value: Value,
}

/// The tree `xml_import::excel` makes of a workbook, for sheets of cells (each sheet's cells by row, then column): a
/// body holding one bc:xlsheetData per sheet (the table start code, its bc:xlc cells, the table end code), with a
/// bc:pg between sheets.
pub fn tree(sheets: Vec<Vec<Cell>>) -> Element {
    let element = |name: &str| Element { name: name.to_string(), ..Element::default() };
    let mut body = element("body");
    let count = sheets.len();
    for (k, cells) in sheets.into_iter().enumerate() {
        let mut data = element("bc:xlsheetData");
        data.children.push(Node::Element(element("bc:htbs")));
        for cell in cells {
            let mut c = element("bc:xlc");
            c.attrs.push(("r".into(), a1(cell.row, cell.col)));
            match cell.value {
                Value::Text(t) => c.children.push(Node::Text(t)),
                Value::Number { value, format } => {
                    c.attrs.push(("format".into(), format));
                    c.attrs.push(("num".into(), value));
                }
            }
            data.children.push(Node::Element(c));
        }
        data.children.push(Node::Element(element("bc:htbe")));
        body.children.push(Node::Element(data));
        if k + 1 < count {
            body.children.push(Node::Element(element("bc:pg")));
        }
    }
    let mut root = Element::default();
    root.children.push(Node::Element(body));
    root
}

/// A cell's A1 name (zero-based row and column): B3 for row 2, column 1.
fn a1(row: u32, col: u32) -> String {
    let mut letters = Vec::new();
    let mut n = col + 1;
    while n > 0 {
        n -= 1;
        letters.push(char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    letters.iter().rev().collect::<String>() + &(u64::from(row) + 1).to_string()
}

/// A number's text as a workbook stores it: the shortest that reads back as the same number.
fn number_text(v: f64) -> String {
    format!("{v}")
}

const PROTECTED: &str = crate::mark!("This spreadsheet is protected by a password. Open it in its own program, remove the password, save it, and import it again.");

/// An Excel 97-2003 workbook's sheets. A number shows in its number format; one in the General format shows as the
/// workbook stores it, as in the Excel 2007 import.
pub fn read_xls(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, String> {
    if bytes.starts_with(b"PK") {
        return read_xlsb(bytes).map_err(|e| crate::tr!("This workbook could not be read: {e}.", e));
    }
    let read = craft_xls::read(bytes).map_err(|e| match e {
        craft_xls::Error::Encrypted | craft_xls::Error::WrongPassword | craft_xls::Error::UnsupportedEncryption(_) => PROTECTED.to_string(),
        craft_xls::Error::Biff5 => crate::mark!("This workbook was saved by Excel 5.0 or 95, which BrailleCraft cannot read. Save it in a newer Excel format and import it again.").to_string(),
        e => crate::tr!("This workbook could not be read: {e}.", e),
    })?;
    let book = read.workbook;
    Ok(book
        .sheets
        .iter()
        .map(|sheet| {
            sheet
                .cells
                .iter()
                .filter_map(|(at, cell)| {
                    let value = match &cell.value {
                        craft_xls::Value::Empty => return None,
                        craft_xls::Value::Text(t) if t.is_empty() => return None,
                        craft_xls::Value::Text(t) => Value::Text(t.to_string()),
                        craft_xls::Value::Bool(b) => Value::Text(if *b { "TRUE" } else { "FALSE" }.into()),
                        craft_xls::Value::Error(e) => Value::Text(e.as_str().into()),
                        craft_xls::Value::Number(v) => {
                            let format = cell.format.and_then(|f| book.formats.get(usize::from(f))).map_or("General", |f| f.number_format.as_str());
                            if format.eq_ignore_ascii_case("General") || format.is_empty() {
                                Value::Text(number_text(*v))
                            } else {
                                Value::Number { value: number_text(*v), format: format.to_string() }
                            }
                        }
                    };
                    Some(Cell { row: at.row, col: at.col, value })
                })
                .collect()
        })
        .collect())
}

/// Whether the bytes are an Excel binary workbook (.xlsb).
pub fn is_xlsb(bytes: &[u8]) -> bool {
    craft_xlsx::is_xlsb(bytes)
}

/// An Excel binary workbook's sheets (plan line D15), numbers as in `read_xls`.
fn read_xlsb(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, craft_xlsx::Error> {
    let mut package = craft_xlsx::Package::open(bytes, &craft_xlsx::Limits::default())?;
    let book = package.workbook()?;
    let strings = package.shared_strings()?;
    let styles = package.styles()?;
    let mut sheets = Vec::new();
    for entry in book.sheets.iter().filter(|s| s.kind == craft_xlsx::SheetKind::Worksheet) {
        let mut cells = Vec::new();
        package.sheet(entry, |row| {
            for cell in &row.cells {
                let value = match cell.value.resolve(&strings, book.date_1904) {
                    craft_xlsx::Value::Empty => continue,
                    craft_xlsx::Value::Text(t) if t.is_empty() => continue,
                    craft_xlsx::Value::Text(t) => Value::Text(t.to_string()),
                    craft_xlsx::Value::Bool(b) => Value::Text(if b { "TRUE" } else { "FALSE" }.into()),
                    craft_xlsx::Value::Error(e) => Value::Text(e.as_str().into()),
                    craft_xlsx::Value::Number(v) => match styles.as_ref().and_then(|s| s.cell_number_format(cell.style)) {
                        Some(format) if !format.is_empty() && !format.eq_ignore_ascii_case("General") => {
                            let v = if book.date_1904 && is_date_format(format) { v + DAYS_1900_TO_1904 } else { v };
                            Value::Number { value: number_text(v), format: format.to_string() }
                        }
                        _ => Value::Text(number_text(v)),
                    },
                };
                cells.push(Cell { row: cell.at.row, col: cell.at.col, value });
            }
            Ok(())
        })?;
        sheets.push(cells);
    }
    Ok(sheets)
}

/// The days between the two dates an Excel workbook can count from.
const DAYS_1900_TO_1904: f64 = 1462.0;

/// Whether a number format shows a date: a day, month or year letter outside quotes, brackets and escapes.
fn is_date_format(format: &str) -> bool {
    let (mut quoted, mut bracket, mut skip) = (false, false, false);
    format.chars().any(|c| {
        if std::mem::take(&mut skip) {
            return false;
        }
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '[' => bracket = true,
            ']' => bracket = false,
            _ if bracket => {}
            '\\' | '_' | '*' => skip = true,
            _ => return matches!(c.to_ascii_lowercase(), 'd' | 'm' | 'y'),
        }
        false
    })
}

/// Whether the bytes are an OpenDocument spreadsheet (or spreadsheet template) package.
pub fn is_ods(bytes: &[u8]) -> bool {
    craft_ods::is_ods(bytes)
}

/// An OpenDocument spreadsheet's sheets: each cell's text as the spreadsheet shows it (the document keeps it with
/// the value), or its value when it has no text. Cells hidden under a merged cell are left out.
pub fn read_ods(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, String> {
    let book = craft_ods::read(bytes, &craft_ods::Options::default()).map_err(|e| match e {
        craft_ods::Error::Encrypted => PROTECTED.to_string(),
        e => crate::tr!("This spreadsheet could not be read: {e}.", e),
    })?;
    Ok(book
        .sheets
        .iter()
        .map(|sheet| {
            sheet
                .cells
                .iter()
                .filter(|(_, cell)| !cell.covered)
                .filter_map(|(at, cell)| {
                    let text = if cell.text.is_empty() { cell.raw.clone().unwrap_or_default() } else { cell.text.clone() };
                    (!text.is_empty()).then(|| Cell { row: at.row, col: at.col, value: Value::Text(text) })
                })
                .collect()
        })
        .collect())
}

/// Comma- or tab-separated text as one sheet: tab-separated when `tab`, else by the separator the text uses (comma,
/// semicolon or tab, comma when in doubt). Fields in double quotes may hold the separator, quotes doubled and line
/// breaks. The text's encoding is read from its byte order mark, else UTF-8, else Windows-1252.
pub fn read_csv(bytes: &[u8], tab: bool) -> Vec<Vec<Cell>> {
    let text = craft_csv::decode_text(bytes);
    let delimiter = if tab { '\t' } else { char::from(craft_csv::sniff_csv_delimiter(&text, '"')) };
    let mut cells = Vec::new();
    let mut row = 0u32;
    craft_csv::parse_records(&text, delimiter, '"', usize::MAX, |record| {
        for (col, field) in record.into_iter().enumerate() {
            if !field.is_empty() {
                cells.push(Cell { row, col: col as u32, value: Value::Text(field) });
            }
        }
        row = row.saturating_add(1);
        true
    });
    vec![cells]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(sheet: &[Cell]) -> Vec<(String, String)> {
        sheet
            .iter()
            .map(|c| {
                let v = match &c.value {
                    Value::Text(t) => t.clone(),
                    Value::Number { value, format } => format!("{value} [{format}]"),
                };
                (a1(c.row, c.col), v)
            })
            .collect()
    }

    /// An Excel binary workbook put together from [MS-XLSB]'s records: text, a number, a date and a shown error.
    #[test]
    fn a_binary_workbook_shows_its_dates() {
        fn record(id: u16, bytes: &[u8]) -> Vec<u8> {
            let mut out = if id < 128 { vec![id as u8] } else { vec![id as u8 | 0x80, (id >> 7) as u8] };
            assert!(bytes.len() < 128);
            out.push(bytes.len() as u8);
            out.extend(bytes);
            out
        }
        fn wide(text: &str) -> Vec<u8> {
            let units: Vec<u16> = text.encode_utf16().collect();
            [(units.len() as u32).to_le_bytes().to_vec(), units.iter().flat_map(|u| u.to_le_bytes()).collect()].concat()
        }
        let cell = |id: u16, col: u32, style: u32, value: &[u8]| record(id, &[&col.to_le_bytes(), &style.to_le_bytes(), value].concat());
        let xf = |format: u16| record(47, &[&[0u16, format, 0, 0, 0].map(u16::to_le_bytes).concat()[..], &[0, 0, 0x10, 0x10, 1, 0]].concat());
        let sheet = [
            record(129, &[]),
            record(145, &[]),
            record(0, &[1u32.to_le_bytes().to_vec(), vec![0; 13]].concat()),
            cell(6, 0, 0, &wide("Due")),
            cell(5, 1, 1, &44000f64.to_le_bytes()),
            cell(5, 2, 0, &2.5f64.to_le_bytes()),
            cell(3, 3, 0, &[7]),
            record(146, &[]),
            record(130, &[]),
        ]
        .concat();
        let styles = [
            record(278, &[]),
            record(615, &1u32.to_le_bytes()),
            record(44, &[&164u16.to_le_bytes()[..], &wide("yyyy-mm-dd")].concat()),
            record(616, &[]),
            record(617, &2u32.to_le_bytes()),
            xf(0),
            xf(164),
            record(618, &[]),
            record(279, &[]),
        ]
        .concat();
        let file = |from_1904: u32| {
            let book = [
                record(131, &[]),
                record(153, &[&from_1904.to_le_bytes()[..], &[0; 4], &wide("")].concat()),
                record(143, &[]),
                record(156, &[&0u32.to_le_bytes()[..], &1u32.to_le_bytes(), &wide("rId1"), &wide("Data")].concat()),
                record(144, &[]),
                record(132, &[]),
            ]
            .concat();
            const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
            const RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#;
            crate::docx::deflated_zip(&[
                ("[Content_Types].xml", br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/xl/workbook.bin" ContentType="application/vnd.ms-excel.sheet.binary.macroEnabled.main"/><Override PartName="/xl/worksheets/sheet1.bin" ContentType="application/vnd.ms-excel.worksheet"/><Override PartName="/xl/styles.bin" ContentType="application/vnd.ms-excel.styles"/></Types>"#),
                ("_rels/.rels", format!(r#"{RELS}<Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.bin"/></Relationships>"#).as_bytes()),
                ("xl/workbook.bin", &book),
                ("xl/_rels/workbook.bin.rels", format!(r#"{RELS}<Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.bin"/><Relationship Id="rId2" Type="{REL}/styles" Target="styles.bin"/></Relationships>"#).as_bytes()),
                ("xl/worksheets/sheet1.bin", &sheet),
                ("xl/styles.bin", &styles),
            ])
        };
        for (from_1904, date) in [(0, "44000 [yyyy-mm-dd]"), (1, "45462 [yyyy-mm-dd]")] {
            let bytes = file(from_1904);
            assert_eq!(crate::filekind::detect("a.xlsb", &bytes), crate::filekind::FileKind::Xlsb);
            let sheets = read_xls(&bytes).unwrap();
            let want = [("A2", "Due"), ("B2", date), ("C2", "2.5"), ("D2", "#DIV/0!")].map(|(a, b)| (a.to_string(), b.to_string()));
            assert_eq!(texts(&sheets[0]), want);
        }
    }

    #[test]
    fn date_formats() {
        for (format, date) in [("yyyy-mm-dd", true), ("[Red]0.00", false), ("0 \"days\"", false), ("\\d0", false), ("[$-409]d-mmm", true), ("h:mm", true)] {
            assert_eq!(is_date_format(format), date, "{format}");
        }
    }

    #[test]
    fn cell_names() {
        assert_eq!(a1(0, 0), "A1");
        assert_eq!(a1(2, 1), "B3");
        assert_eq!(a1(9, 25), "Z10");
        assert_eq!(a1(0, 26), "AA1");
        assert_eq!(a1(0, 701), "ZZ1");
        assert_eq!(a1(0, 702), "AAA1");
    }

    #[test]
    fn csv_fields_and_quotes() {
        let sheets = read_csv(b"Name,Note\r\n\"Smith, Jo\",\"said \"\"hi\"\"\"\r\nLee,,\r\n", false);
        assert_eq!(
            texts(&sheets[0]),
            [("A1", "Name"), ("B1", "Note"), ("A2", "Smith, Jo"), ("B2", "said \"hi\""), ("A3", "Lee")].map(|(a, b)| (a.to_string(), b.to_string()))
        );
    }

    #[test]
    fn csv_with_semicolons_and_tsv() {
        let sheets = read_csv("Ville;Prix\nMontréal;3,50\n".as_bytes(), false);
        assert_eq!(texts(&sheets[0])[3], ("B2".to_string(), "3,50".to_string()));
        let sheets = read_csv(b"a,b\tc\n1\t2\n", true);
        assert_eq!(texts(&sheets[0])[1], ("B1".to_string(), "c".to_string()));
    }

    #[test]
    fn the_tree_is_the_excel_tree() {
        let tree = tree(vec![vec![Cell { row: 0, col: 1, value: Value::Text("x & y".into()) }], vec![Cell { row: 1, col: 0, value: Value::Number { value: "3".into(), format: "0.00".into() } }]]);
        let mut xml = String::new();
        for c in &tree.children {
            if let Node::Element(e) = c {
                crate::word::serialize(e, &mut xml);
            }
        }
        assert!(xml.starts_with("<body><bc:xlsheetData><bc:htbs"), "{xml}");
        assert!(xml.contains("r=\"B1\""), "{xml}");
        assert!(xml.contains("x &amp; y"), "{xml}");
        assert!(xml.contains("<bc:pg"), "{xml}");
        assert!(xml.contains("format=\"0.00\" num=\"3\""), "{xml}");
    }
}
