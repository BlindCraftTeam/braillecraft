//! Spreadsheets the Excel 2007 stylesheet does not read (BrailleCraft's own addition, plan line D8): Excel 97-2003
//! workbooks (.xls, read by craft-xls), OpenDocument spreadsheets (.ods, craft-ods) and comma- or tab-separated text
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

const PROTECTED: &str = "This spreadsheet is protected by a password. Open it in its own program, remove the password, save it, and import it again.";

/// An Excel 97-2003 workbook's sheets. A number shows in its number format; one in the General format shows as the
/// workbook stores it, as in the Excel 2007 import.
pub fn read_xls(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, String> {
    let read = craft_xls::read(bytes).map_err(|e| match e {
        craft_xls::Error::Encrypted | craft_xls::Error::WrongPassword | craft_xls::Error::UnsupportedEncryption(_) => PROTECTED.to_string(),
        craft_xls::Error::Biff5 => "This workbook was saved by Excel 5.0 or 95, which BrailleCraft cannot read. Save it in a newer Excel format and import it again.".to_string(),
        e => format!("This workbook could not be read: {e}."),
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

/// Whether the bytes are an OpenDocument spreadsheet (or spreadsheet template) package.
pub fn is_ods(bytes: &[u8]) -> bool {
    craft_ods::is_ods(bytes)
}

/// An OpenDocument spreadsheet's sheets: each cell's text as the spreadsheet shows it (the document keeps it with
/// the value), or its value when it has no text. Cells hidden under a merged cell are left out.
pub fn read_ods(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, String> {
    let book = craft_ods::read(bytes, &craft_ods::Options::default()).map_err(|e| match e {
        craft_ods::Error::Encrypted => PROTECTED.to_string(),
        e => format!("This spreadsheet could not be read: {e}."),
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
