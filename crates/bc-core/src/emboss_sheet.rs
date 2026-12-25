//! What the embosser setup sheet and Embosser Setup work out while they are open, for the desktop program and the web
//! page alike: a setup's own page, the margin fields of Device Settings, the name of an unnamed setup, the Ohtsuki's
//! one character at a time, and what OK refuses.

use crate::emboss_setup::{fit_block, Block, Layout, Output, Setup};
use crate::embossers::{Catalog, Model};

/// The page with the lines and cells its paper is meant for, the second pair of the form's line in the embosser list
/// (FUN_007ea720): what another choice of paper, and a new setup, take. Paper the embosser does not have keeps the most
/// a page can have.
pub fn page_of_form(target: (&Setup, &Model), page: &Block) -> Block {
    match target.1.forms.iter().find(|f| f.id.eq_ignore_ascii_case(&page.layout.form)) {
        Some(f) => Block { cells: f.recommended.0, lines: f.recommended.1, ..page.clone() },
        None => fit_block(Some(target), &Block { cells: 999, lines: 999, ..page.clone() }),
    }
}

/// The page a new setup starts with (FUN_007ea780): its paper; Interpoint when the embosser can, the setup has
/// it on and it is not turned by hand; Interline Print when the model has it; the margins the embosser's own.
pub fn new_page(s: &Setup, model: &Model) -> Block {
    let layout = Layout {
        form: s.form.clone(),
        top_margin: s.device_number(33),
        binding: s.device_number(27),
        interpoint: model.flag("CanDoInterpoint") && s.interpoint_enabled && !model.flag("ManualInterpoint"),
        interline: u32::from(model.flag("Interline")),
        ..Layout::default()
    };
    page_of_form((s, model), &Block { layout, cells: 0, lines: 0 })
}

/// `wanted` corrected to the setup's embosser, on the setup's own paper when the model does not have the page's
/// (FUN_007eb4f0).
pub fn page_on(s: &Setup, model: &Model, wanted: &Block) -> Block {
    let has = |form: &str| model.forms.iter().any(|f| f.id.eq_ignore_ascii_case(form));
    let mut page = wanted.clone();
    if !has(&page.layout.form) {
        page.layout.form = s.page.as_ref().map(|p| p.layout.form.clone()).filter(|f| has(f)).unwrap_or_else(|| s.form.clone());
    }
    fit_block(Some((s, model)), &page)
}

/// The margin rows of Device Settings: the left margin's label (26), field (27) and range (28), and the right margin's
/// field (30) and range (31).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Margins {
    pub label: &'static str,
    pub left: String,
    pub left_range: String,
    pub right: String,
    pub right_range: String,
}

/// The number the model's leftmost cell has: 1 when the left margin field names the first cell, 0 when it counts the
/// extra cells.
fn first_cell(cat: &Catalog, model: &Model) -> i64 {
    cat.number(model, "StartLeftMargin").unwrap_or(0)
}

/// A field's number as the sheet reads it: 0 when it is not one.
fn read(text: &str) -> i64 {
    text.trim().parse().unwrap_or(0)
}

/// The left and right margins held to their ranges (FUN_10018db0, FUN_10018ef0): `left` the extra cells the setup
/// keeps, `right` the last cell.
fn held(cat: &Catalog, model: &Model, left: i64, right: i64) -> (i64, i64, i64) {
    let most = cat.number(model, "MaximumCells").unwrap_or(42);
    let right = right.clamp(0, most);
    let room = if model.flag("BreakLimits") { right - 1 } else { (right - 1).min(8) }.max(0);
    (left.clamp(0, room), right, room)
}

/// The margin rows for a setup's kept numbers (FUN_10015430, FUN_10015610).
pub fn margins(cat: &Catalog, model: &Model, left_kept: &str, right: &str) -> Margins {
    let first = first_cell(cat, model);
    let most = cat.number(model, "MaximumCells").unwrap_or(42);
    let (left, right, room) = held(cat, model, read(left_kept), read(right));
    Margins {
        label: if first == 0 { crate::mark!("Left Margin (extra cells):") } else { crate::mark!("Left Margin (first cell):") },
        left: (left + first).to_string(),
        left_range: format!("[{first}-{}]", first + room),
        right: right.to_string(),
        right_range: format!("[{}-{most}]", left + 1),
    }
}

/// The left and right margins the setup keeps for what the fields show.
pub fn kept_margins(cat: &Catalog, model: &Model, left_shown: &str, right: &str) -> (String, String) {
    let (left, right, _) = held(cat, model, read(left_shown) - first_cell(cat, model), read(right));
    (left.to_string(), right.to_string())
}

/// An Ohtsuki on a port or a file is sent one character at a time (FUN_10016c30): `(one_at_a_time, control_delay)` after
/// a change of the model, the output or the baud rate, or None for another embosser or output. On a COM port of one
/// digit the control delay is at least 80 ms for each time the baud rate goes into 9600.
pub fn ohtsuki_pace(model: &Model, output: &Output, baud: u32, control_delay: u32) -> Option<(bool, u32)> {
    if model.driver() != "Emb_OhtsukiEmbosserDriver" {
        return None;
    }
    match output {
        Output::Port(p) => {
            let com = p.len() == 4 && p.is_char_boundary(3) && p[..3].eq_ignore_ascii_case("com") && p.as_bytes()[3].is_ascii_digit();
            let least = if com { 9600 / baud.max(1) * 80 } else { 0 };
            Some((true, control_delay.max(least)))
        }
        Output::File(_) => Some((true, control_delay)),
        _ => None,
    }
}

/// The name a setup is kept under: its own, or its model's, numbered when another setup has that ("Index Basic-D Unit
/// 2"; FUN_10018930). `taken` are the other setups' names. None when its own name is taken, or all numbers are.
pub fn kept_name(s: &Setup, taken: &[String]) -> Option<String> {
    let free = |n: &String| !taken.contains(n);
    if !s.name.trim().is_empty() || free(&s.model) {
        return Some(s.name.clone()).filter(|_| free(&s.shown_name()));
    }
    (2..100).map(|n| crate::tr!("{} Unit {}", s.model, n)).find(free)
}

/// OK's message for an Index model whose version is not chosen (string 10086).
pub const NO_INDEX_VERSION: &str = crate::mark!("You must specify the Index Embosser Version. Remember if the embosser cannot talk, it is version I; if it talks but has only serial and parallel ports it is version II; if it also has network and USB ports it is version III.");

/// Whether OK refuses the setup because its Index model's version is not chosen.
pub fn lacks_version(s: &Setup, model: &Model) -> bool {
    model.driver() == "Emb_IndexEmbosserDriver" && s.version == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emboss_setup::find_model;

    fn catalog() -> Catalog {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../embossers/embossers.txt");
        Catalog::from_texts(&std::fs::read_to_string(path).unwrap(), None).unwrap()
    }

    #[test]
    fn a_new_setup_takes_its_papers_page_and_paper_it_does_not_have_becomes_its_own() {
        let cat = catalog();
        let model = find_model(&cat, "Index Everest-D V5").unwrap();
        let mut s = Setup::for_model(&cat, "Index Everest-D V5", false);
        let page = new_page(&s, model);
        let form = model.forms.iter().find(|f| f.id == s.form).unwrap();
        assert_eq!((page.cells, page.lines), form.recommended);
        assert!(page.layout.interpoint);
        s.page = Some(page.clone());
        let mut other = page.clone();
        other.cells = 30;
        assert_eq!(page_on(&s, model, &other).cells, 30);
        other.layout.form = "not there".into();
        assert_eq!(page_on(&s, model, &other), Block { cells: 30, ..page });
    }

    #[test]
    fn the_left_margin_counts_from_the_models_first_cell() {
        let cat = catalog();
        let named = |first: i64| {
            cat.names().into_iter().find(|n| find_model(&cat, n).is_some_and(|m| cat.number(m, "StartLeftMargin") == Some(first) && !m.flag("BreakLimits"))).unwrap()
        };
        let (zero, one) = (named(0), named(1));
        let (zero, one) = (find_model(&cat, &zero).unwrap(), find_model(&cat, &one).unwrap());
        let m = margins(&cat, one, "0", "40");
        assert_eq!((m.label, m.left.as_str(), m.left_range.as_str()), ("Left Margin (first cell):", "1", "[1-9]"));
        assert_eq!(kept_margins(&cat, one, "3", "40"), ("2".into(), "40".into()));
        assert_eq!(kept_margins(&cat, one, "30", "5"), ("4".into(), "5".into()));
        assert_eq!(kept_margins(&cat, one, "", "40").0, "0");
        let m = margins(&cat, zero, "2", "999");
        assert_eq!((m.label, m.left.as_str()), ("Left Margin (extra cells):", "2"));
        assert_eq!(m.right_range, format!("[3-{}]", m.right));
    }

    #[test]
    fn unnamed_setups_of_one_model_are_numbered() {
        let cat = catalog();
        let mut s = Setup::for_model(&cat, "Index Everest-D V5", false);
        assert_eq!(kept_name(&s, &[]), Some(String::new()));
        let mut taken = vec!["Index Everest-D V5".to_string()];
        assert_eq!(kept_name(&s, &taken).as_deref(), Some("Index Everest-D V5 Unit 2"));
        taken.push("Index Everest-D V5 Unit 2".into());
        assert_eq!(kept_name(&s, &taken).as_deref(), Some("Index Everest-D V5 Unit 3"));
        s.name = "Index Everest-D V5".into();
        assert_eq!(kept_name(&s, &taken), None);
    }

    #[test]
    fn an_ohtsuki_on_a_port_goes_one_character_at_a_time() {
        let cat = catalog();
        let name = cat.names().into_iter().find(|n| find_model(&cat, n).is_some_and(|m| m.driver() == "Emb_OhtsukiEmbosserDriver")).unwrap();
        let m = find_model(&cat, &name).unwrap();
        assert_eq!(ohtsuki_pace(m, &Output::Port("com1".into()), 1200, 5), Some((true, 640)));
        assert_eq!(ohtsuki_pace(m, &Output::Port("lpt1".into()), 1200, 5), Some((true, 5)));
        assert_eq!(ohtsuki_pace(m, &Output::Printer("p".into()), 1200, 5), None);
        let index = find_model(&cat, "Index Everest-D V5").unwrap();
        assert_eq!(ohtsuki_pace(index, &Output::Port("com1".into()), 1200, 5), None);
    }
}
