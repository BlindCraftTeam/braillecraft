//! Embosser setups, document embosser layouts and the embossing job's options (re/spec/25-emboss.md sections 2b to
//! 2d, 8 and 9, spec 06), shared by the desktop program and the web build.
//!
//! An embosser setup names a model from the embosser models (embossers/embossers.txt, with myembossers.txt beside it
//! replacing models by name) and holds the user's choices for it: the setup name, the default form, where the output
//! goes (a printer, a port or a file), the serial port settings, the device settings and the advanced settings. A
//! document keeps the name of its setup and its own page layout (form, cells, lines, margins, interpoint, banner page,
//! interline print).

use serde::{Deserialize, Serialize};

use crate::emboss::{enabling_start, index_start, parse_codes, EnablingStart, IndexStart, LineEnd, Options};
use crate::emboss_braillo::Braillo;
use crate::embossers::{Catalog, Form, Model};

/// Where a setup's output goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Output {
    Printer(String),
    Port(String),
    /// A file name; empty to ask for one each time.
    File(String),
    /// An embosser on the network (plan line D11): its name or address and its TCP port.
    Network { host: String, port: u16 },
}

/// One embosser setup.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    pub name: String,
    /// The model as the list shows it: its name and firmware range, e.g. "Index Everest-D V5".
    pub model: String,
    /// General page, Configuration location: kept for all users on this computer rather than the current user.
    /// PORT CHOICE: BrailleCraft keeps every setup in the user's own settings on every system, so this is kept with
    /// the setup and changes nothing else.
    pub all_users: bool,
    /// The default form's id.
    pub form: String,
    pub output: Output,
    pub serial_init: bool,
    pub baud: u32,
    /// 0 none, 1 even, 2 odd, 3 mark.
    pub parity: usize,
    pub data_bits: u32,
    pub stop_bits: u32,
    /// 0 hardware, 1 software (XON/XOFF), 2 none.
    pub handshaking: usize,
    /// Device settings: Index version (0 unspecified, 1 to 6 as the list gives them), escape codes allowed,
    /// interpoint enabled, the output encoding's section name, high punctuation, upper case letters, reverse page
    /// order, Z-fold, seek top of form, and the page's other fields as set (kept as they are).
    pub version: usize,
    pub escape_codes: bool,
    pub interpoint_enabled: bool,
    pub encoding: String,
    pub high_punctuation: bool,
    pub upper_case: bool,
    pub reverse_order: bool,
    pub z_fold: bool,
    pub seek_top_of_form: bool,
    pub device_other: Vec<(i32, String)>,
    /// Advanced: custom job codes, end of line (0 CR LF, 1 CR, 2 LF) and end of page (0 to 6) indicators, the full
    /// line and full page choices, line padding, the new sheet prompt, and one character at a time with delays.
    pub custom_codes: bool,
    pub start_codes: String,
    pub end_codes: String,
    pub end_of_line: usize,
    pub end_of_page: usize,
    pub eol_on_full_line: bool,
    pub eop_on_full_page: bool,
    pub pad_lines: bool,
    pub prompt_new_sheet: bool,
    pub one_at_a_time: bool,
    pub text_delay: u32,
    pub control_delay: u32,
    /// TranSend SE page (spec 25 section 14): which printers the ink printer list shows (0 supported, 1 supported or
    /// compatible, 2 any printer), the ink printer, the interline print font, its size (0 small, 1 large interline,
    /// 2 large overlapped), and the horizontal and vertical ink adjustments in hundredths of an inch. A setup kept
    /// before these existed takes the defaults of a new setup (spec 25 14.1).
    #[serde(default)]
    pub transend_filter: usize,
    #[serde(default)]
    pub ink_printer: String,
    #[serde(default = "default_interline_font")]
    pub interline_font: String,
    #[serde(default)]
    pub transend_font_size: usize,
    #[serde(default)]
    pub ink_adjust_h: i32,
    #[serde(default)]
    pub ink_adjust_v: i32,
    /// Device Settings: Manage ET Speaks (7) and Leave ET Speaks On (8).
    #[serde(default)]
    pub et_speaks_manage: bool,
    #[serde(default)]
    pub et_speaks_on: bool,
    /// Device Settings: Legacy Mode (24) of a Tiger model, which then is driven as the Generic driver drives an
    /// embosser (spec A17.6).
    #[serde(default)]
    pub tiger_legacy: bool,
    /// Device Settings: Force new page before graphics (10) and after graphics (11), SeparateGraphics bits 1 and 2;
    /// None until the page is first kept, which takes the model's SeparateGraphics.
    #[serde(default)]
    pub separate_graphics: Option<u8>,
    /// Device Settings: the Interpoint 55 VSHIFT list (46), VShift: 0 Auto Rotate, 1 to 4 a shift of 0 to 3 dot rows
    /// (emboss_p55::vertical_shift). INFERENCE: a new setup has 0, the list's first entry.
    #[serde(default)]
    pub vshift: usize,
    /// The setup's own page, as Global, Embosser Setup shows it when the setup is chosen; None for a setup kept before
    /// each had one (emboss_sheet::new_page then).
    #[serde(default)]
    pub page: Option<Block>,
}

/// The Device Settings page's text fields kept in `Setup::device_other`, and its check boxes kept there as 1 or 0
/// (Braillo: Page 1 facing down, Emboss Serial Number, Include separator sheet, Divide output into binding signatures).
/// Line single/double (18) is kept there too, 1 for double.
pub const DEVICE_TEXTS: [i32; 7] = [16, 21, 23, 27, 30, 33, 43];
pub const DEVICE_CHECKS: [i32; 4] = [12, 13, 14, 19];

/// The Braillo numbers as OK on the setup's dialog keeps them: the line space (16) from 1 to 16, the target sheets of a
/// signature (21) from 1 to 99 and its minimum (23) from 1 to the target; one that is not a number as the least.
pub fn clamp_device_numbers(device: &mut [(i32, String)]) {
    let mut most = 99;
    for (cid, top) in [(16, Some(16)), (21, Some(99)), (23, None)] {
        if let Some((_, v)) = device.iter_mut().find(|(c, _)| *c == cid) {
            let n = v.trim().parse::<u32>().unwrap_or(1).clamp(1, top.unwrap_or(most));
            if cid == 21 {
                most = n;
            }
            *v = n.to_string();
        }
    }
}

/// The driver that sends a job.
pub const TIGER_DRIVER: &str = "Emb_TigerEmbosserDriver";
pub const GENERIC_DRIVER: &str = "Emb_GenericEmbosserDriver";

/// The driver a setup of `model` uses with Legacy Mode `tiger_legacy`: the Generic driver for a Tiger model in
/// Legacy Mode, else the model's (spec A17.6).
pub fn driver_for(model: &Model, tiger_legacy: bool) -> &str {
    if tiger_legacy && model.driver() == TIGER_DRIVER {
        GENERIC_DRIVER
    } else {
        model.driver()
    }
}

impl Setup {
    /// A number field of the Device Settings page as the setup holds it (0 when empty or not a number): 27 the
    /// leftmost cell placement, 30 the rightmost cell placement, 33 the top margin setting.
    pub fn device_number(&self, cid: i32) -> u32 {
        self.device_field(cid).unwrap_or(0)
    }

    /// A field of the Device Settings page as text; empty when the setup does not hold it.
    pub fn device_text(&self, cid: i32) -> String {
        self.device_other.iter().find(|(c, _)| *c == cid).map(|(_, v)| v.clone()).unwrap_or_default()
    }

    /// A number field of the Device Settings page; None when the setup holds no number there.
    pub fn device_field(&self, cid: i32) -> Option<u32> {
        self.device_other.iter().find(|(c, _)| *c == cid).and_then(|(_, v)| v.trim().parse().ok())
    }

    /// The driver that sends this setup's jobs on `model` (driver_for).
    pub fn driver<'a>(&self, model: &'a Model) -> &'a str {
        driver_for(model, self.tiger_legacy)
    }

    /// The byte `model` sends over a serial port when a new sheet is in, where Prompt for new sheet is on: it is waited
    /// for in place of the message (FUN_1003d050).
    pub fn sheet_byte(&self, model: &Model) -> Option<u8> {
        model.number("PlateLoadByte").filter(|_| self.prompt_new_sheet).and_then(|b| u8::try_from(b).ok())
    }
}

/// The interline print font a new setup takes (spec 25 14.1).
fn default_interline_font() -> String {
    "Arial".into()
}

/// The TranSend SE page's printer choices, as listed (strings 10268 to 10270), in the order of
/// TranSendSEFilter's values.
pub const TRANSEND_FILTERS: &[&str] = &[crate::mark!("Choose a Supported Printer:"), crate::mark!("Choose a Supported or Compatible Printer:"), crate::mark!("Choose any Printer:")];

/// The printers the TranSend SE page offers (embossers/transend-printers.txt), each kept as compared: spaces,
/// "ESC/P2" and "ESC/P" left out (spec 25 14.8 item 1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TranSendPrinters {
    pub supported: Vec<String>,
    pub compatible: Vec<String>,
}

/// A printer or driver name as the list compares it: every space, then every "ESC/P2", then every "ESC/P" left out,
/// in that order and with case kept (spec 25 14.8 item 1).
pub fn transend_normalize(name: &str) -> String {
    name.replace(' ', "").replace("ESC/P2", "").replace("ESC/P", "")
}

/// A name split as the compatible test splits it: each run of digits stands as one "#" in the text part, and every
/// digit of the name joins into one number (spec 25 14.8 item 2).
fn split_number(name: &str) -> (String, u64) {
    let (mut text, mut number, mut in_digits) = (String::new(), 0u64, false);
    for c in name.chars() {
        if c.is_ascii_digit() {
            if !in_digits {
                text.push('#');
            }
            number = number.wrapping_mul(10).wrapping_add(u64::from(c as u8 - b'0'));
            in_digits = true;
        } else {
            text.push(c);
            in_digits = false;
        }
    }
    (text, number)
}

/// One line of the list file as read (spec 25 14.8 item 4): a bar and a space, or a bar at the
/// line end, ends the line there; two bars are one bar; a bar and three digits are the character of that code; a bar
/// and anything else is a bar and the character after it is dropped. Trailing spaces and a carriage return are
/// left off. None when the line holds only a note (it is passed over).
fn transend_line(raw: &str) -> Option<String> {
    let raw = raw.strip_suffix('\r').unwrap_or(raw);
    let chars: Vec<char> = raw.chars().collect();
    let (mut out, mut i, mut noted) = (String::new(), 0, false);
    while i < chars.len() {
        if chars[i] != '|' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        match chars.get(i + 1) {
            None | Some(' ') => {
                noted = true;
                break;
            }
            Some('|') => {
                out.push('|');
                i += 2;
            }
            Some(_) if chars.len() >= i + 4 && chars[i + 1..i + 4].iter().all(|c| c.is_ascii_digit()) => {
                let code: u32 = chars[i + 1..i + 4].iter().collect::<String>().parse().unwrap_or(256);
                if let Some(c) = char::from_u32(code).filter(|_| code <= 255) {
                    out.push(c);
                }
                i += 4;
            }
            Some(_) => {
                out.push('|');
                i += 2;
            }
        }
    }
    let out = out.trim_end_matches(' ').to_string();
    if noted && out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Reads the list file: its first line that is not a note must be "-TranSendSE 1"; then "Supported:" and
/// "Compatible:" (compared as names are, ignoring case) start their lists, and every other line is an entry of the
/// list last started; a blank line ends the reading (spec 25 14.7 item 1 and 14.8 items 1 and 4). None when the file
/// is not such a list.
pub fn transend_printers(text: &str) -> Option<TranSendPrinters> {
    let mut lines = text.split('\n').filter_map(transend_line);
    if lines.next()?.trim() != "-TranSendSE 1" {
        return None;
    }
    let mut list = TranSendPrinters::default();
    let mut current: Option<&mut Vec<String>> = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        let name = transend_normalize(&line);
        if name.eq_ignore_ascii_case("Supported:") {
            current = Some(&mut list.supported);
        } else if name.eq_ignore_ascii_case("Compatible:") {
            current = Some(&mut list.compatible);
        } else if let Some(l) = current.as_mut() {
            l.push(name);
        }
    }
    Some(list)
}

impl TranSendPrinters {
    /// Whether the printer choice `filter` lets the ink printer list show a printer with driver `driver` (spec 25
    /// 14.8 item 6): 0 when its name is a supported one ignoring case; 1 when it has the text part of a compatible
    /// one ignoring case with a number at least that one's (the supported list is not looked
    /// at); 2 always.
    pub fn allows(&self, filter: usize, driver: &str) -> bool {
        let name = transend_normalize(driver);
        match filter {
            0 => self.supported.iter().any(|s| s.eq_ignore_ascii_case(&name)),
            1 => {
                let (text, number) = split_number(&name);
                self.compatible.iter().any(|c| {
                    let (ct, cn) = split_number(c);
                    ct.eq_ignore_ascii_case(&text) && cn <= number
                })
            }
            _ => true,
        }
    }
}

/// The ports Write to Port lists for `model` (spec 25 16.1): lpt1 to lpt3 unless
/// the model has NoParallel, com1 to com9 unless it has NoSerial. YesUSB adds the USB list, which is
/// always empty, so it adds nothing. YesFTDI adds the FTDI devices by their descriptions (spec 25 16.2), which the
/// caller reads from the FTDI library (ftd2xx) where it is installed; without it there are none. The port names are
/// lower case; the list is sorted without
/// regard to case. `others`, the system's other serial ports (emboss_out::other_serial_ports) and the Bluetooth ones of
/// paired devices (emboss_out::bluetooth_ports, plan line D11), come last, for a model that takes a serial port. No
/// model, no ports.
pub fn ports_with(model: Option<&Model>, ftdi: &[String], others: &[String]) -> Vec<String> {
    let Some(m) = model else { return Vec::new() };
    let mut out = Vec::new();
    if !m.flag("NoSerial") {
        out.extend((1..=9).map(|n| format!("com{n}")));
    }
    if !m.flag("NoParallel") {
        out.extend((1..=3).map(|n| format!("lpt{n}")));
    }
    if m.flag("YesFTDI") {
        out.extend(ftdi.iter().filter(|d| !d.is_empty()).cloned());
    }
    out.sort_by_key(|p| p.to_lowercase());
    if !m.flag("NoSerial") {
        out.extend(others.iter().cloned());
    }
    out
}

/// The ports for `model` with no FTDI or Bluetooth devices (the web build, and tests).
pub fn ports(model: Option<&Model>) -> Vec<String> {
    ports_with(model, &[], &[])
}

/// Whether the port name `name` is one of the FTDI devices `ftdi`: equal to a description, without regard to case
/// (spec 25 21.1).
pub fn is_ftdi(name: &str, ftdi: &[String]) -> bool {
    ftdi.iter().any(|d| d.eq_ignore_ascii_case(name.trim()))
}
pub const BAUDS: &[&str] = &["110", "300", "600", "1200", "2400", "4800", "9600", "14400", "19200", "38400", "57600", "115200"];
pub const PARITIES: &[&str] = &[crate::mark!("No parity"), crate::mark!("Even parity"), crate::mark!("Odd parity"), crate::mark!("Mark parity")];
pub const HANDSHAKING: &[&str] = &[crate::mark!("Hardware"), crate::mark!("Software (XON/XOFF)"), crate::mark!("None")];
pub const VERSIONS: &[&str] = &["(unspecified)", crate::mark!("Version 1"), crate::mark!("Version 2"), crate::mark!("Version 3 (ROM 10.24 or older)"), crate::mark!("Version 3 (ROM 10.25 or newer)"), crate::mark!("Version 4"), crate::mark!("Version 5")];
pub const LINE_ENDS: &[&str] = &[crate::mark!("Carriage return, Line feed (PC)"), crate::mark!("Carriage return only (Mac)"), crate::mark!("Line feed only (UNIX)")];
pub const PAGE_ENDS: &[&str] = &[crate::mark!("End of Line and Form Feed"), crate::mark!("Form Feed only"), crate::mark!("Pad page with End of Line"), crate::mark!("Control-K (LED-120)"), crate::mark!("Nothing"), crate::mark!("Puma-style (0x83)")];
/// The Braillo Line single/double list.
pub const SPACINGS: &[&str] = &[crate::mark!("Single"), crate::mark!("Double")];
pub const CASES: &[&str] = &[crate::mark!("Lowercase"), crate::mark!("Uppercase")];

/// The form descriptions the setup shows, by form id: the table of form descriptions in the English
/// texts (spec 25 section 12.3). Ids are matched without regard to case; a form not in the table shows its id (as A5
/// and B4_landscape do).
pub const FORM_NAMES: &[(&str, &str)] = &[
    ("10_d", "23 by 10 inches (folded booklet)"),
    ("10_mn", crate::mark!("8 by 10 inches")),
    ("10_n", crate::mark!("8.5 by 10 inches")),
    ("10_nd", "17 by 10 inches (folded booklet)"),
    ("10_n_side", "8.5 by 10 inches (landscape)"),
    ("10_w", crate::mark!("11.5 by 10 inches")),
    ("11_d", "23 by 11 inches (folded booklet)"),
    ("11_gem", crate::mark!("10 by 11 inches")),
    ("11_n", crate::mark!("Letter (8.5 by 11 inches)")),
    ("11_nd", crate::mark!("Tabloid (17 by 11 inches, folded booklet)")),
    ("11_n_side", crate::mark!("Letter (8.5 by 11 inches, landscape)")),
    ("11_vw", crate::mark!("15 by 11 inches")),
    ("11_w", crate::mark!("11.5 by 11 inches")),
    ("11_w_side", "11.5 by 11 inches (landscape)"),
    ("12_d", "23 by 12 inches (folded booklet)"),
    ("12_n", crate::mark!("8.5 by 12 inches")),
    ("12_nd", "17 by 12 inches (folded booklet)"),
    ("12_vw", crate::mark!("15 by 12 inches")),
    ("12_w", crate::mark!("11.5 by 12 inches")),
    ("13.5_d", "23 by 13.5 inches (folded booklet)"),
    ("13_d", "23 by 13 inches (folded booklet)"),
    ("13_n", crate::mark!("8.5 by 13 inches")),
    ("13_w", crate::mark!("11.5 by 13 inches")),
    ("14_n", crate::mark!("Legal (8.5 by 14 inches)")),
    ("A3", "A3"),
    ("A3_ex_folio", crate::mark!("A3 Extended (folded booklet)")),
    ("A3_folio", crate::mark!("A3 (folded booklet)")),
    ("A3_landscape", crate::mark!("A3 (landscape)")),
    ("A4", "A4"),
    ("A4_ex", crate::mark!("A4 Extended (250 by 297 mm)")),
    ("A4_folio", crate::mark!("A4 (folded booklet)")),
    ("A4_landscape", crate::mark!("A4 (landscape)")),
    ("A5_landscape", crate::mark!("A5 (landscape)")),
    ("bbc", crate::mark!("Canute eReader page size")),
    ("NBP", crate::mark!("38 by 28 Braille Page used by NBP")),
    ("PUMA", crate::mark!("Puma Zinc Plate 340mm x 285mm")),
    ("RusBook", crate::mark!("Russian bookpage")),
    ("RusNote", crate::mark!("Russian notebook")),
    ("RusNote_folio", crate::mark!("Russian notebook (folded booklet)")),
];

/// The descriptions a model whose FormNamePrefix is "once" shows in place of the plain ones (spec 25 12.3); the prefix
/// picks these texts, it is not written before them.
pub const ONCE_FORM_NAMES: &[(&str, &str)] = &[
    ("10_n", crate::mark!("10 inch length, 34 cells")),
    ("11_n", crate::mark!("11 inch length, 34 cells")),
    ("11_w", crate::mark!("11 inch length, 42 cells")),
    ("12_n", crate::mark!("12 inch length, 34 cells")),
    ("12_w", crate::mark!("12 inch length, 42 cells")),
    ("13_n", crate::mark!("13 inch length, 34 cells")),
    ("13_w", crate::mark!("13 inch length, 42 cells")),
];

/// A form as the setup lists it.
pub fn form_name(id: &str) -> String {
    form_name_with_prefix(id, "")
}

/// A form as the setup lists it for a model with FormNamePrefix `prefix` (empty for none): the variant for that
/// prefix where there is one, else the plain description, else the id.
pub fn form_name_with_prefix(id: &str, prefix: &str) -> String {
    let find = |table: &[(&str, &str)]| table.iter().find(|(i, _)| i.eq_ignore_ascii_case(id)).map(|(_, n)| n.to_string());
    let variant = if prefix.eq_ignore_ascii_case("once") { find(ONCE_FORM_NAMES) } else { None };
    variant.or_else(|| find(FORM_NAMES)).unwrap_or_else(|| id.to_string())
}

/// Whether a region (its ISO 3166 two-letter code) takes the European order of default forms. The test is
/// whether the user locale's country code, which is the region's international calling code, begins with 3 or 4
/// (spec 25 12.3); these are the regions of calling-code zones 3 and 4 (ITU-T E.164), the list being this program's
/// way of making that test where the system gives a region rather than a calling code.
pub fn a4_region(region: &str) -> bool {
    const ZONES_3_4: &[&str] = &[
        "GR", "NL", "BE", "FR", "ES", "GI", "PT", "LU", "IE", "IS", "AL", "MT", "CY", "FI", "AX", "BG", "HU", "LT", "LV",
        "EE", "MD", "AM", "BY", "AD", "MC", "SM", "VA", "UA", "RS", "ME", "XK", "HR", "SI", "BA", "MK", "IT", "RO", "CH",
        "CZ", "SK", "LI", "AT", "GB", "GG", "JE", "IM", "DK", "SE", "NO", "SJ", "PL", "DE",
    ];
    ZONES_3_4.iter().any(|r| r.eq_ignore_ascii_case(region))
}

/// The model of a list label ("Index Everest-D V5": a name, then a firmware range when the model gives one).
pub fn find_model<'a>(cat: &'a Catalog, label: &str) -> Option<&'a Model> {
    cat.models.iter().find(|m| {
        m.names.iter().any(|n| match &n.versions {
            Some(v) => format!("{} {}", n.name, v) == label,
            None => n.name == label,
        })
    })
}

/// The form a new setup of `model` starts with: the first the model has of 11_w, 11_n, 10_n (A4, 12_w, 12_n, 11_w,
/// 11_n, 10_n in Europe, spec 25 12.2), else its first form.
/// The places in VERSIONS of a model label's Index firmware versions ("V5", or a range such as "V3_early-V3"); None
/// for a version the list does not hold.
fn version_range(versions: &str) -> Option<(usize, usize)> {
    let place = |v: &str| match v.trim() {
        "V1" => Some(1),
        "V2" => Some(2),
        "V3_early" => Some(3),
        "V3" => Some(4),
        "V4" => Some(5),
        "V5" => Some(6),
        _ => None,
    };
    match versions.split_once('-') {
        Some((a, b)) => Some((place(a)?, place(b)?)),
        None => place(versions).map(|v| (v, v)),
    }
}

/// The General page's Configuration location choices, in their order; the second is `Setup::all_users`.
pub const LOCATIONS: [&str; 2] = [crate::mark!("Current user"), crate::mark!("All users on this computer")];

/// The Device Settings version list (5) for a model label: the versions of the model's
/// range, with "(unspecified)" first only when the range holds more than one; a model without a range gets the
/// whole list. Returns the items, the version number of the first real version in them, and whether the model has
/// a single version (then its one item is chosen).
pub fn version_list(cat: &Catalog, label: &str) -> (Vec<&'static str>, usize, bool) {
    match cat.versions(label).and_then(version_range) {
        Some((first, last)) if first == last => (vec![VERSIONS[first]], first, true),
        Some((first, last)) => (std::iter::once(VERSIONS[0]).chain(VERSIONS[first..=last].iter().copied()).collect(), first, false),
        None => (VERSIONS.to_vec(), 1, false),
    }
}

/// The place of a setup's version number in `version_list`'s items.
pub fn version_place(version: usize, first: usize, single: bool) -> usize {
    if single || version == 0 {
        0
    } else {
        version.saturating_sub(first) + 1
    }
}

/// The version number of a place chosen in `version_list`'s items.
pub fn version_at(place: usize, first: usize, single: bool) -> usize {
    if single {
        first
    } else if place == 0 {
        0
    } else {
        place + first - 1
    }
}

pub fn default_form(model: &Model, european: bool) -> String {
    let order: &[&str] = if european { &["A4", "12_w", "12_n", "11_w", "11_n", "10_n"] } else { &["11_w", "11_n", "10_n"] };
    order
        .iter()
        .find(|id| model.forms.iter().any(|f| f.id == **id))
        .map(|s| s.to_string())
        .or_else(|| model.forms.first().map(|f| f.id.clone()))
        .unwrap_or_default()
}

impl Setup {
    /// A new setup of `label`'s model, with the model's own values (the Generic model's where it gives none);
    /// `european` chooses the European order of default forms.
    pub fn for_model(cat: &Catalog, label: &str, european: bool) -> Setup {
        let model = find_model(cat, label);
        let number = |key: &str, default: i64| model.and_then(|m| cat.number(m, key)).unwrap_or(default);
        let flag = |key: &str| model.is_some_and(|m| m.flag(key));
        let handshaking = match model.and_then(|m| m.text("Handshaking")).map(|s| s.to_ascii_lowercase()) {
            Some(h) if h == "software" => 1,
            Some(h) if h == "none" => 2,
            _ => 0,
        };
        Setup {
            name: String::new(),
            model: label.to_string(),
            all_users: false,
            form: model.map(|m| default_form(m, european)).unwrap_or_default(),
            output: Output::Port("lpt1".into()),
            serial_init: true,
            baud: number("Baud", 9600) as u32,
            parity: 0,
            data_bits: number("DataBits", 8) as u32,
            stop_bits: number("StopBits", 1) as u32,
            handshaking,
            version: single_version(label),
            escape_codes: flag("ETCAllowEscapeCodes") || flag("UsingEscapeCodes"),
            interpoint_enabled: flag("CanDoInterpoint"),
            encoding: model.and_then(|m| m.encodings().first().map(|s| s.to_string())).unwrap_or_else(|| "North American English".into()),
            high_punctuation: false,
            upper_case: flag("LettersUpperCase"),
            reverse_order: false,
            z_fold: false,
            seek_top_of_form: false,
            // The rightmost cell placement starts at the model's MaximumCells (spec A17.1).
            device_other: vec![(16, "16".into()), (30, number("MaximumCells", 42).to_string())],
            custom_codes: false,
            start_codes: String::new(),
            end_codes: String::new(),
            end_of_line: if flag("CrMac") { 1 } else if flag("LfUnix") { 2 } else { 0 },
            end_of_page: number("EndofPage", 0).clamp(0, 6) as usize,
            eol_on_full_line: !flag("LineWrap"),
            eop_on_full_page: !flag("PageWrap"),
            pad_lines: flag("LinesPadded"),
            prompt_new_sheet: flag("PromptNewPage"),
            one_at_a_time: flag("OneByOne"),
            text_delay: number("AdditionalDelay", 0) as u32,
            control_delay: number("ControlDelay", 0) as u32,
            transend_filter: 0,
            ink_printer: String::new(),
            interline_font: default_interline_font(),
            transend_font_size: 0,
            ink_adjust_h: 0,
            ink_adjust_v: 0,
            et_speaks_manage: false,
            et_speaks_on: false,
            tiger_legacy: false,
            separate_graphics: None,
            vshift: 0,
            page: None,
        }
    }

    /// This setup after its model is changed to `label` on the setup sheet (spec 25 18.3):
    /// the new model's serial settings (apart from parity), Advanced settings, escape codes, interpoint, encoding,
    /// letter case and punctuation, signature sheet counts, rightmost cell and PRINT55 location; the form kept when
    /// the new model has it, else the model's default; Embosser Version the model's single version, else the old one
    /// when the model's range holds it, else unspecified. Everything else stays as it was: the name, the output,
    /// Initialize Serial Port, parity, the left and top margins, line space, reverse page order, Z-fold, seek top of
    /// form, the custom codes and the TranSend SE values. Legacy Mode takes the new model's (off).
    pub fn with_model(&self, cat: &Catalog, label: &str, european: bool) -> Setup {
        let new = Setup::for_model(cat, label, european);
        let model = find_model(cat, label);
        let form = if model.is_some_and(|m| m.forms.iter().any(|f| f.id == self.form)) { self.form.clone() } else { new.form.clone() };
        let version = match cat.versions(label).and_then(version_range) {
            Some((first, last)) if first == last => first,
            Some((first, last)) if (first..=last).contains(&self.version) => self.version,
            _ => 0,
        };
        // Device Settings fields kept from the setup: the separator sheet (14), line space (16), single or double (18),
        // left margin (27), top margin (33); page 1 facing down (12), the serial number (13), the binding signatures
        // (19, 21, 23), the rightmost cell (30) and the PRINT55 location (43) take the model's.
        let kept = |cid: &i32| [14, 16, 18, 27, 33].contains(cid);
        let device_other = self
            .device_other
            .iter()
            .filter(|(cid, _)| kept(cid))
            .chain(new.device_other.iter().filter(|(cid, _)| !kept(cid)))
            .cloned()
            .collect();
        Setup {
            model: label.to_string(),
            form,
            version,
            device_other,
            baud: new.baud,
            data_bits: new.data_bits,
            stop_bits: new.stop_bits,
            handshaking: new.handshaking,
            all_users: self.all_users,
            escape_codes: new.escape_codes,
            interpoint_enabled: new.interpoint_enabled,
            encoding: new.encoding,
            high_punctuation: new.high_punctuation,
            upper_case: new.upper_case,
            end_of_line: new.end_of_line,
            end_of_page: new.end_of_page,
            eol_on_full_line: new.eol_on_full_line,
            eop_on_full_page: new.eop_on_full_page,
            pad_lines: new.pad_lines,
            prompt_new_sheet: new.prompt_new_sheet,
            one_at_a_time: new.one_at_a_time,
            text_delay: new.text_delay,
            control_delay: new.control_delay,
            tiger_legacy: new.tiger_legacy,
            separate_graphics: new.separate_graphics,
            ..self.clone()
        }
    }

    /// What the formatter takes from this setup for the pictures of a braille document (format::Layout): a new page
    /// before or after one, the line more an Index gives, and, with `interpoint` the document's own choice, whether it
    /// is embossed on both sides (FUN_007fa100: the document's interpoint and the setup's).
    pub fn picture_layout(&self, model: &Model, interpoint: bool) -> (u8, bool, bool) {
        (self.separate_graphics(model), self.driver(model).contains("Index"), interpoint && model.flag("CanDoInterpoint") && self.interpoint_enabled)
    }

    /// SeparateGraphics, 0 to 3 (dxemb clamps it so): the setup's, else the model's.
    pub fn separate_graphics(&self, model: &Model) -> u8 {
        self.separate_graphics.unwrap_or_else(|| model.number("SeparateGraphics").unwrap_or(0).clamp(0, 3) as u8).min(3)
    }

    /// The name the setup is listed under: its own, else its model's.
    pub fn shown_name(&self) -> String {
        if self.name.trim().is_empty() {
            self.model.clone()
        } else {
            self.name.clone()
        }
    }
}

/// A document's embosser page layout (the formatting block, spec 25 2c).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub form: String,
    pub top_margin: u32,
    pub binding: u32,
    pub interpoint: bool,
    pub banner: bool,
    /// 0 off, 1 ink and braille, 2 braille-only pass.
    pub interline: u32,
    /// The document's double-size print (the file's DoubleSizePrint byte): the form check then takes the form's
    /// interline sizes too (spec A17.14 list 7 item 1).
    #[serde(default)]
    pub double_size: bool,
}

/// Whether the setup is "automated" as the drivers count it: escape codes allowed, the model uses escape
/// codes, or an Index at level 4 or above.
pub fn automated(s: &Setup, model: &Model) -> bool {
    s.escape_codes || model.flag("UsingEscapeCodes") || (model.driver().contains("Index") && index_level(s) >= 4)
}

/// What the form check finds for a layout of `cells` by `lines` (its three flag words): for the layout,
/// 4 interpoint asked for and not allowed, 1 interline print asked for and not allowed; for the lines and the cells
/// each, 8 the margin below the embosser's own margin (16 when equal, not a fault), 4 the margin past the form's
/// maximum, 2 margin and text past it, 1 the text alone past it. None when the form is not one of the model's (its
/// id compared without regard to case). The interline maximums apply when interline print or double-size print is
/// on; then an Enabling model with TranSend SE active (an ink printer named) takes its lines from the form's length:
/// at 490 lines to 100 tenths of an inch for the Large Interline font with interline print on, else at 400 (spec
/// A17.14 9.3 item 2). With interpoint on and allowed the model's LessLinesInterpoint comes off the lines.
pub fn fit_flags(s: &Setup, model: &Model, layout: &Layout, cells: u32, lines: u32) -> Option<(u32, u32, u32)> {
    let form = model.forms.iter().find(|f| f.id.eq_ignore_ascii_case(&layout.form))?;
    let auto = automated(s, model);
    let can = model.flag("CanDoInterpoint");
    let interpoint_ok = (auto && can) || (can && s.interpoint_enabled);
    let transend = model.flag("TranSend") && !s.ink_printer.trim().is_empty();
    let interline_ok = model.flag("Interline") || transend;
    let (left, top) = if auto { (0, 0) } else { (s.device_number(27), s.device_number(33)) };
    let mut whole = if layout.interpoint && !interpoint_ok { 4 } else { 0 };
    let (mut max_cells, mut max_lines) = form.maximum;
    if layout.interline != 0 && !interline_ok {
        whole |= 1;
    }
    if layout.interline != 0 || layout.double_size {
        if let Some((pair, _)) = form.interline {
            (max_cells, max_lines) = pair;
        }
        if transend && s.driver(model).contains("Enabling") {
            max_lines = form.length * 100 / transend_lines_per(s, layout);
        }
    }
    if layout.interpoint && interpoint_ok {
        max_lines = max_lines.saturating_sub(model.number("LessLinesInterpoint").unwrap_or(0).max(0) as u32);
    }
    let flags = |margin: u32, device: u32, text: u32, max: u32| {
        let mut f = match margin.cmp(&device) {
            std::cmp::Ordering::Less => 8,
            std::cmp::Ordering::Equal => 16,
            std::cmp::Ordering::Greater => 0,
        };
        if max < margin {
            f |= 4;
        }
        if max < margin + text {
            f |= 2;
        }
        if max < text {
            f |= 1;
        }
        f
    };
    Some((whole, flags(layout.top_margin, top, lines, max_lines), flags(layout.binding, left, cells, max_cells)))
}

/// What the checks before an embossing job found (spec 25 9.1), in the order they are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Ready,
    /// The document's paper size is not defined on its embosser (message 2364; the job stops).
    FormNotDefined,
    /// The document's layout does not fit its paper (message 2362; a question).
    DoesNotFit,
}

/// The checks after a setup has been found (message 2892 is the caller's: no setup chosen): the form not the model's
/// (2364), or any of the low four bits of the form check's flags (2362).
pub fn check(s: &Setup, model: &Model, layout: &Layout, cells: u32, lines: u32) -> Check {
    match fit_flags(s, model, layout, cells, lines) {
        None => Check::FormNotDefined,
        Some((a, b, c)) if (a | b | c) & 0xf != 0 => Check::DoesNotFit,
        Some(_) => Check::Ready,
    }
}

/// The least lines per page and cells per line Embosser Setup allows: the settings
/// MinPageDepth and MinPageWidth, which no dialog sets, so their defaults.
pub const MIN_PAGE_DEPTH: u32 = 1;
pub const MIN_PAGE_WIDTH: u32 = 10;

/// An embosser page block as Embosser Setup holds it: the layout with its cells per line and lines per page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub layout: Layout,
    pub cells: u32,
    pub lines: u32,
}

/// A page block corrected to a setup when Embosser Setup opens, when another setup is chosen
/// and on OK: interpoint off unless the model can emboss interpoint and the setup has it on; interline print off
/// unless the model has Interline or is a TranSend SE with an ink printer named; then lines with the top margin, then
/// cells with the binding margin: the margin raised to the embosser's own margin (none when automated), the value put
/// between the least (MIN_PAGE_DEPTH, MIN_PAGE_WIDTH) and 40 lines or 160 cells, the value lowered one at a time while
/// the form check finds the text too long (flags 1 or 2), down to the least, then the margin lowered while it still
/// does not fit. With no setup only the ranges apply and interpoint and interline are off; with a form the model does
/// not have the form check fails and only the ranges and the margins' least apply.
pub fn fit_block(target: Option<(&Setup, &Model)>, block: &Block) -> Block {
    let mut b = block.clone();
    let (interpoint_ok, interline_ok, left, top) = match target {
        Some((s, m)) => {
            let auto = automated(s, m);
            (
                m.flag("CanDoInterpoint") && s.interpoint_enabled,
                m.flag("Interline") || (m.flag("TranSend") && !s.ink_printer.trim().is_empty()),
                if auto { 0 } else { s.device_number(27) },
                if auto { 0 } else { s.device_number(33) },
            )
        }
        None => (false, false, 0, 0),
    };
    if !interpoint_ok {
        b.layout.interpoint = false;
    }
    if !interline_ok {
        b.layout.interline = 0;
    }
    let check = |b: &Block| target.and_then(|(s, m)| fit_flags(s, m, &b.layout, b.cells, b.lines));
    // Lines and the top margin.
    b.layout.top_margin = b.layout.top_margin.max(top);
    b.lines = b.lines.clamp(MIN_PAGE_DEPTH, 40);
    while b.lines > MIN_PAGE_DEPTH {
        match check(&b) {
            Some((_, f, _)) if f & 3 != 0 => b.lines -= 1,
            _ => break,
        }
    }
    while b.layout.top_margin >= 1 {
        match check(&b) {
            Some((_, f, _)) if f & 3 != 0 => b.layout.top_margin -= 1,
            _ => break,
        }
    }
    // Cells and the binding margin.
    b.layout.binding = b.layout.binding.max(left);
    b.cells = b.cells.clamp(MIN_PAGE_WIDTH, 160);
    while b.cells > MIN_PAGE_WIDTH {
        match check(&b) {
            Some((_, _, f)) if f & 3 != 0 => b.cells -= 1,
            _ => break,
        }
    }
    while b.layout.binding >= 1 {
        match check(&b) {
            Some((_, _, f)) if f & 3 != 0 => b.layout.binding -= 1,
            _ => break,
        }
    }
    b
}

/// The table messages 3771 and 3773 end with: a heading row Old Format, New Format, then a row for each of lines per
/// page, cells per line and (with `margins`) top margin and binding margin whose value differs, old then new; empty
/// when none differs.
pub fn change_table(old: &Block, new: &Block, margins: bool) -> String {
    let mut rows = Vec::new();
    if old.lines != new.lines {
        rows.push((crate::mark!("Lines per Page"), old.lines, new.lines));
    }
    if old.cells != new.cells {
        rows.push((crate::mark!("Cells per Line"), old.cells, new.cells));
    }
    if margins && old.layout.top_margin != new.layout.top_margin {
        rows.push((crate::mark!("Top Margin"), old.layout.top_margin, new.layout.top_margin));
    }
    if margins && old.layout.binding != new.layout.binding {
        rows.push((crate::mark!("Binding Margin"), old.layout.binding, new.layout.binding));
    }
    if rows.is_empty() {
        return String::new();
    }
    let mut text = "\n\t\t\tOld Format\t\tNew Format".to_string();
    for (label, o, n) in rows {
        text.push_str(&format!("\n{label}\t\t{o}\t\t\t{n}"));
    }
    text
}

/// Message 3771: Embosser Setup corrected the values typed (shown on OK, the dialog stays open).
pub fn corrected_message(table: &str) -> String {
    crate::tr!("BrailleCraft has updated desired document settings to fit the selected page size.{table}", table)
}

/// Question 3773 (OK, Cancel): Document mode, the cells or lines differ from the document's.
pub fn reformat_question(table: &str) -> String {
    crate::tr!("Your document will be reformatted.{table}", table)
}

/// Message 2364, for a setup and a form as they are shown.
pub fn form_not_defined_message(setup: &str, form: &str, cells: u32, lines: u32) -> String {
    crate::tr!(
        "This document is set to use a paper size (\"{form}\") that is not defined on its assigned embosser (\"{setup}\").  You must fix this in the \"Document: Embosser Settings\" dialogue before embossing the document; you should choose an embosser and paper size capable of fitting {lines} lines of {cells} cells to avoid reformatting the document.", form, setup, lines, cells
    )
}

/// Message 2362, a Yes/No question.
pub fn does_not_fit_message(setup: &str, form: &str, cells: u32, lines: u32) -> String {
    crate::tr!(
        "This document is set for a braille layout that won't fit properly on its assigned embosser (\"{setup}\") and paper size (\"{form}\").  You should fix this in the \"Document: Embosser Settings\" dialogue before embossing; you should choose an embosser and paper size capable of fitting {lines} lines of {cells} cells to avoid reformatting the document.  Do you want to emboss this anyway?", setup, form, lines, cells
    )
}

/// Message 2892.
pub const NO_SETUP_MESSAGE: &str = crate::mark!("Before embossing this document, you must use Embosser Setup in the Document menu to choose an embosser.");

/// The version number of a model listed with one firmware version ("Index Everest-D V5" is V5, 6), as the Device
/// Settings version list then holds only that version and chooses it (audit print-emboss E11); 0 for a model listed
/// with a range of versions or none. Numbers: V1 1, V2 2, V3_early 3, V3 4, V4 5, V5 6.
pub fn single_version(label: &str) -> usize {
    match label.rsplit(' ').next().unwrap_or("") {
        "V1" => 1,
        "V2" => 2,
        "V3_early" => 3,
        "V3" => 4,
        "V4" => 5,
        "V5" => 6,
        _ => 0,
    }
}

/// The Index driver level of a setup: its version number as the Device Settings list gives it (V1 1, V2 2, V3_early
/// 3, V3 4, V4 5, V5 6; 0 unspecified), as the driver reads it.
fn index_level(s: &Setup) -> u8 {
    s.version.min(6) as u8
}

/// The TranSend SE lines to 100 tenths of an inch of form length: 490 for the Large Interline font size, else 400.
/// A job of Large Interline on a document with interline print off is made as Large Overlapped (spec A17.14 9.3
/// item 2), so 490 needs interline print on.
fn transend_lines_per(s: &Setup, layout: &Layout) -> u32 {
    if s.transend_font_size == 1 && layout.interline != 0 { 490 } else { 400 }
}

/// Whether the embosser prints each braille line's print itself: a model with Interline whose driver takes ink, with
/// interline print on in the layout and no ink printer to do it (which makes an ink pass of it, spec 25 17.1).
pub fn prints_ink(s: &Setup, model: &Model, layout: &Layout) -> bool {
    let driver = s.driver(model);
    layout.interline == 1
        && s.ink_printer.trim().is_empty()
        && model.flag("Interline")
        && ["Emb_IndexEmbosserDriver", TIGER_DRIVER, "Emb_Gemini_EmbosserDriver", "Emb_BMP_EmbosserDriver", "Emb_DotnPrint_EmbosserDriver"].contains(&driver)
}

/// The driver of whole pages of their own form (emboss_ink), when the model has one.
fn own_driver(s: &Setup, model: &Model, form: Option<&crate::embossers::Form>, interpoint: bool) -> Option<crate::emboss_ink::Own> {
    use crate::emboss_ink::Own;
    let number = |name: &str| model.number(name).unwrap_or(0).max(0) as u32;
    let length = form.map_or(110, |f| f.length);
    Some(match s.driver(model) {
        "Emb_Gemini_EmbosserDriver" => Own::Gemini {
            sub_model: number("SubModel"),
            customize: number("Customize"),
            width: form.map_or(85, |f| f.width),
            length,
            form_cells: form.map_or(32, |f| f.maximum.0),
            interline: model.flag("Interline"),
            manual: model.flag("ManualInterpoint"),
        },
        "Emb_BMP_EmbosserDriver" => Own::Bmp { length, blank_backs: !interpoint && s.interpoint_enabled },
        "Emb_DotnPrint_EmbosserDriver" => Own::DotPrint { length },
        _ => return None,
    })
}

/// The sheet a Tiger job is drawn for (emboss::tiger_pages): the layout's form, or the model's first.
pub fn tiger_sheet(model: &Model, layout: &Layout, own: &crate::emboss::TigerOwn) -> crate::emboss::TigerSheet {
    let form = model.forms.iter().find(|f| f.id.eq_ignore_ascii_case(&layout.form)).or(model.forms.first());
    let named = |part: &str| model.names.iter().any(|n| n.name.contains(part));
    crate::emboss::TigerSheet {
        width: form.map_or(85, |f| f.width),
        length: form.map_or(110, |f| f.length),
        cells: form.map_or(34, |f| f.maximum.0),
        top_edge: named("Columbia") || named("BrailleTrac"),
        extra_binding: own.binding * 254 / 10,
        extra_top: own.top * 254 / 10,
        ink_shift: own.ink_shift * 254 / 10,
    }
}

/// The byte pipeline's options for a job of `copies` copies of a document laid out `cells` by `lines` with
/// `layout`, on `setup` and its `model`: the driver's job start (spec 25 section 8), padding, line and page ends, as
/// the drivers make them (audit print-emboss E2 to E5). An Index V3 or later makes the copies itself (MC): its
/// parameter string carries the count, and the pages go once (spec A17.12).
pub fn job_options(s: &Setup, model: &Model, layout: &Layout, cells: u32, lines: u32, copies: u32, encoding: Option<[u8; 64]>) -> Options {
    // An embosser that makes the copies itself would make the banner page with each: with a banner the copies are sent.
    let copies = if layout.banner { 1 } else { copies };
    let form = model.forms.iter().find(|f| f.id.eq_ignore_ascii_case(&layout.form));
    let driver = s.driver(model);
    let (index, enabling) = (driver.contains("Index"), driver.contains("Enabling"));
    let interpoint = layout.interpoint && s.interpoint_enabled;
    let binding = layout.binding + form.map_or(0, |f| f.cell_offset);
    let level = if index { index_level(s) } else { 0 };
    let booklet = form.is_some_and(|f| f.double_page);
    // TranSend SE interline: a TranSend SE ink printer named and interline print on; with the Large Interline font,
    // the large interline font (8-dot line spacing).
    let ink_interline = !s.ink_printer.trim().is_empty() && layout.interline != 0;
    let eight_dot = ink_interline && s.transend_font_size == 1;
    // The lines the form holds (FUN_1001d380): with a TranSend SE ink printer, its length at 400 or 490 to the inch;
    // less the model's LessLinesInterpoint when interpoint.
    let form_lines = match form {
        Some(f) if !s.ink_printer.trim().is_empty() => f.length * 100 / transend_lines_per(s, layout),
        Some(f) => f.maximum.1,
        None => lines + layout.top_margin,
    }
    .saturating_sub(if interpoint { model.number("LessLinesInterpoint").unwrap_or(0).max(0) as u32 } else { 0 });
    let mut start = Vec::new();
    if index {
        start = index_start(&IndexStart {
            level,
            form_width: form.map_or(0, |f| f.width),
            form_length: form.map_or(0, |f| f.length),
            form_cells: form.map_or(cells + binding, |f| f.maximum.0),
            form_id: layout.form.clone(),
            booklet,
            rotated: model.flag("RotatePaperSizings"),
            to_mm: model.flag("IndexPagemm"),
            sideways_codes: model.flag("IndexZfold"),
            z_fold: s.z_fold,
            eight_dot,
            cells,
            binding,
            lines,
            top_margin: layout.top_margin,
            interpoint,
            copies,
            sequence: model.text("InitSequence").unwrap_or("").to_string(),
        });
    } else if enabling && s.escape_codes {
        start = enabling_start(&EnablingStart {
            full: true,
            side: if interpoint { b'@' } else { b'A' },
            seek_top_of_form: s.seek_top_of_form,
            voice: s.et_speaks_manage,
            voice_on: s.et_speaks_on,
            dot_table: ink_interline,
            eight_dot,
            perforation_skip: model.flag("CanDoInterpoint"),
            interpoint,
            label_mode: model.flag("LabellerROM"),
            form_length: form.map_or(110, |f| f.length),
            lines: form_lines,
            cells,
            binding,
            // The custom start codes go through the Enabling start once, their tags taking the codes' places.
            init: if s.custom_codes { s.start_codes.clone() } else { String::new() },
        });
    }
    let automatic = automated(s, model);
    let braillo = driver.contains("Braillo").then(|| Braillo {
        sub_model: model.number("SubModel").unwrap_or(0).max(0) as u32,
        form_length: form.map_or(110, |f| f.length),
        booklet,
        sw: s.model.contains(" SW"),
        page_1_down: s.device_number(12) != 0,
        serial: s.device_number(13) != 0,
        separator: s.device_number(14) != 0,
        spacing: s.device_field(16).unwrap_or(16).clamp(1, 16),
        double: s.device_number(18).min(1),
        signatures: (s.device_number(19) != 0).then(|| {
            let target = s.device_number(21).clamp(1, 99);
            (target, s.device_number(23).clamp(1, target))
        }),
    });
    let thiel_advanced = driver.contains("ThielAdvanced");
    let shape = Options { cells, binding, interpoint, ..Options::default() };
    if let Some(b) = &braillo {
        start = b.start(&shape, false);
        start.extend(b.copies(copies));
    } else {
        start.extend(other_start(driver, model, layout, form, &shape, form_lines, &s.encoding));
    }
    // The Generic and Puma starts: Control-R when the page end is one (FUN_1003cd90).
    if s.end_of_page == 6 && (driver.contains("Generic") || driver.contains("Puma")) {
        start.push(0x12);
    }
    // PORT CHOICE: a Mountbatten gets them too; its driver in the reference sends no start codes at all, not even
    // the setup's own (FUN_1001bb70).
    if s.custom_codes && !(enabling && s.escape_codes) {
        start.extend(parse_codes(&s.start_codes));
    }
    let mut end = if s.custom_codes { parse_codes(&s.end_codes) } else { Vec::new() };
    if thiel_advanced {
        end.extend_from_slice(b"\x1b~T\n");
    }
    let puma = s.encoding.to_ascii_lowercase().contains("puma");
    Options {
        cells,
        lines,
        top_margin: layout.top_margin,
        binding,
        interpoint,
        booklet,
        automated: automatic,
        no_pad: (index && level >= 5) || (booklet && index && level >= 4) || thiel_advanced,
        device_left: s.device_number(27),
        // The rightmost cell placement as set, else the model's MaximumCells (spec A17.1).
        device_right: s
            .device_field(30)
            .unwrap_or_else(|| model.number("MaximumCells").map_or(42, |n| n.max(0) as u32)),
        // The Thiel Advanced's start codes give the top margin; it gets no blank lines.
        device_top: if thiel_advanced { layout.top_margin } else { s.device_number(33) },
        letters_upper: s.upper_case,
        high_punctuation: s.high_punctuation,
        // The model's own code page section first (elekul.cpt, pumavi.cpt), then the program's encodings.
        encoding: model_code_page(&s.encoding).or(encoding),
        line_end: if puma { LineEnd::Puma } else { [LineEnd::CrLf, LineEnd::Cr, LineEnd::Lf][s.end_of_line.min(2)] },
        end_of_page: s.end_of_page.min(6) as u8,
        eol_on_full_line: s.eol_on_full_line,
        // Not on both sides, on an embosser set for interpoint that no escape codes tell so.
        blank_backs: !interpoint && s.interpoint_enabled && !automatic,
        make_up_sides: !model.flag("NoMakeupSides"),
        start,
        end,
        control_d: model.flag("ControlD"),
        control_z: model.flag("ControlZ"),
        close_sync: Vec::new(),
        copies_by_embosser: index && level >= 4 && copies > 1,
        typewriter: driver == "Emb_Typewriter_EmbosserDriver",
        graphics: crate::emboss::Graphics::of(model, driver, level.into(), &s.encoding),
        form_lines,
        // The setup's PageWrap: its full page choice off (a new setup takes the model's, spec A17.9).
        page_wrap: !s.eop_on_full_page,
        braillo,
        own: own_driver(s, model, form, interpoint),
        // The program puts the print itself in (ink::prints).
        ink: prints_ink(s, model, layout).then(crate::emboss_ink::Ink::default),
        // The program puts the banner page's lines in (emboss_banner::side).
        banner: None,
    }
}

/// The job start of the drivers that send one of their own, before the custom codes: Thiel (FUN_1001b7e0), Thiel
/// Advanced (FUN_100418d0), VersaPoint (FUN_1001b260) and Ohtsuki (FUN_1001b9b0); nothing for any other.
fn other_start(driver: &str, model: &Model, layout: &Layout, form: Option<&Form>, o: &Options, form_lines: u32, encoding: &str) -> Vec<u8> {
    let length = form.map_or(110, |f| f.length);
    let width = o.cells + o.binding;
    let mut out = Vec::new();
    if driver.contains("ThielAdvanced") {
        let plain = encoding.trim().is_empty() || encoding.eq_ignore_ascii_case("North American English");
        let columns = form.map_or(width, |f| f.maximum.0);
        let fields = [
            ("PB", 6),
            ("TS", if plain { 4 } else { 1 }),
            ("LP", length / 10),
            ("AP", columns),
            ("CI", if o.interpoint { 3 } else { 1 }),
            ("EN", o.binding.min(8)),
            ("LF", 0),
            ("MS", (layout.top_margin * 4).min(20)),
            ("MI", 0),
            ("MZ", 0),
            ("MD", columns.saturating_sub(width).min(10)),
        ];
        for (name, value) in fields {
            out.extend(format!("\x1b~{name}{value}\n").bytes());
        }
        out.extend_from_slice(b"\x1b~TP\n\x1b~IL1\n");
    } else if driver.contains("Thiel") {
        if length % 10 == 0 {
            out.extend_from_slice(b"\x1b(");
            if model.flag("CanDoInterpoint") {
                out.extend([0x1b, if o.interpoint { b'Q' } else { b'P' }]);
            }
            let digit = |n: u32| (n + 0x30) as u8;
            out.extend_from_slice(b"\x1b/1\x1b*\x1b3\x1b.");
            out.extend([digit(length / 10), 0x1b, b'0', digit(width), 0x1b, b'1', digit(form_lines)]);
        }
    } else if driver.contains("Versapoint") {
        if length % 10 == 0 {
            out.extend(format!("\x1bD{:02}\x1bC{form_lines:02}\x1bl00", length / 10).bytes());
        }
    } else if driver.contains("Ohtsuki") {
        // ESC B with the document's print between the braille lines, ESC O for braille alone.
        out.extend([0x1b, if layout.interline != 0 { b'B' } else { b'O' }]);
    }
    out
}

/// The code page files the models' Encoding lines name sections of (spec B39.1).
const CODE_PAGE_FILES: [&str; 2] = [include_str!("../../../embossers/elekul.cpt"), include_str!("../../../embossers/pumavi.cpt")];

/// The codes of the section named `section` of a code page file (FUN_10025f10): lines are read one by one, a UTF-8
/// byte order mark dropped; from "| " to the end of a line is a comment; trailing space is cut and blank lines are
/// skipped. A line with anything but digits, spaces and U+hex numbers is a section name, and the next 64 lines are
/// cells 0 to 63 in dot-bit order: each line's first number (decimal or U+hex) is the code sent, later numbers being
/// other codes read as that cell. None when no section has the name or it has fewer than 64 lines. A code above
/// one byte is sent as a space, as the program's own encodings are.
pub fn code_page(text: &str, section: &str) -> Option<[u8; 64]> {
    let mut lines = text.trim_start_matches('\u{feff}').lines().filter_map(|l| {
        let l = l.find("| ").map_or(l, |i| &l[..i]).trim_end();
        (!l.trim().is_empty()).then_some(l)
    });
    let is_codes = |l: &str| l.split_whitespace().all(|w| w.bytes().all(|b| b.is_ascii_digit()) || (w.len() > 2 && (w.starts_with("U+") || w.starts_with("u+")) && w[2..].bytes().all(|b| b.is_ascii_hexdigit())));
    let number = |w: &str| match w.strip_prefix("U+").or_else(|| w.strip_prefix("u+")) {
        Some(h) => u32::from_str_radix(h, 16).ok(),
        None => w.parse().ok(),
    };
    while let Some(l) = lines.next() {
        if is_codes(l) || !l.trim().eq_ignore_ascii_case(section.trim()) {
            continue;
        }
        let mut codes = [b' '; 64];
        for code in codes.iter_mut() {
            let l = lines.next().filter(|l| is_codes(l))?;
            let c = l.split_whitespace().next().and_then(number)?;
            *code = u8::try_from(c).unwrap_or(b' ');
        }
        return Some(codes);
    }
    None
}

/// The codes of a models' code page section by its name (an Encoding line of embossers.txt), from the shipped code
/// page files; None for a name none of them has.
pub fn model_code_page(name: &str) -> Option<[u8; 64]> {
    CODE_PAGE_FILES.iter().find_map(|t| code_page(t, name))
}

/// The printers the start-up autoprobe offers to set up (spec A18.3), from the system's printers as (name, driver
/// name) in the system's order: each printer whose driver name is a model's WindowsDriverName (the whole name,
/// without regard to case; the first such model in the catalog's order), unless a kept setup already sends to a
/// target of that name (`kept_targets`, the target names of every kind of output) or the printer is one the user
/// chose not to set up (`ignored`), both compared without regard to case. Each comes with the model's label: its
/// first name with its firmware versions.
pub fn autoprobe_candidates(
    printers: &[(String, String)],
    cat: &Catalog,
    kept_targets: &[String],
    ignored: &[String],
) -> Vec<(String, String)> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    printers
        .iter()
        .filter(|(name, _)| !kept_targets.iter().any(|t| same(t, name)) && !ignored.iter().any(|i| same(i, name)))
        .filter_map(|(name, driver)| {
            let model = cat.models.iter().find(|m| m.text("WindowsDriverName").is_some_and(|w| same(w, driver)))?;
            let first = model.names.first()?;
            let label = match &first.versions {
                Some(v) => format!("{} {}", first.name, v),
                None => first.name.clone(),
            };
            Some((name.clone(), label))
        })
        .collect()
}

/// The target name of a setup's output: the printer, the port, the file name or the network address.
pub fn target_name(s: &Setup) -> &str {
    match &s.output {
        Output::Printer(t) | Output::Port(t) | Output::File(t) | Output::Network { host: t, .. } => t,
    }
}

/// The setup the autoprobe makes for printer `printer` of model `label`: a new setup of the model named after the
/// printer, sent to that printer.
pub fn autoprobe_setup(cat: &Catalog, label: &str, printer: &str, european: bool) -> Setup {
    let new = Setup::for_model(cat, label, european);
    Setup { name: printer.to_string(), output: Output::Printer(printer.to_string()), ..new }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_code_pages() {
        // PUMA binary: space 0x80, dots 1 5 0x51 and dots 1 2 5 0x53 (off XON and XOFF), the other cells their value.
        let puma = model_code_page("PUMA binary (transparent) code").unwrap();
        assert_eq!((puma[0], puma[1], puma[17], puma[19], puma[63]), (128, 1, 81, 83, 63));
        let t = crate::emboss::char_table(&Options { encoding: Some(puma), ..Options::default() });
        assert_eq!((t[b' ' as usize], t[b'a' as usize], t[b'E' as usize], t[b'H' as usize]), (0x80, 0x01, 0x51, 0x53));
        // ELEKUL mode: dot 1 'A', dot 2 ','; USA mode is North American ASCII braille in lower case.
        let elekul = model_code_page("ELEKUL mode").unwrap();
        assert_eq!((elekul[1], elekul[2], elekul[63]), (b'A', b',', 37));
        let usa = model_code_page("USA mode").unwrap();
        for (cell, &c) in crate::emboss::NA_CELLS.iter().enumerate() {
            assert_eq!(usa[cell], c.to_ascii_lowercase(), "cell {cell}");
        }
        assert_eq!(model_code_page("German"), None);
        assert_eq!(code_page("\u{feff}X\n1 | one\n", "X"), None);
        let text = format!("X | name\n{}", (0..64).map(|n| format!("U+{n:X} 7\n")).collect::<String>());
        assert_eq!(code_page(&text, "x").unwrap()[63], 63);
    }

    fn catalog() -> Catalog {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../embossers/embossers.txt");
        Catalog::from_texts(&std::fs::read_to_string(path).unwrap(), None).unwrap()
    }

    #[test]
    fn form_names_are_the_shipped_texts() {
        assert_eq!(form_name("11_w"), "11.5 by 11 inches");
        // Ids match without regard to case; a form not in the table shows its id.
        assert_eq!(form_name("nbp"), "38 by 28 Braille Page used by NBP");
        assert_eq!(form_name("A5"), "A5");
        assert_eq!(form_name("B4_landscape"), "B4_landscape");
        assert_eq!(form_name("bbc"), "Canute eReader page size");
        // The "once" prefix picks its own texts and leaves the others plain.
        assert_eq!(form_name_with_prefix("11_w", "ONCE"), "11 inch length, 42 cells");
        assert_eq!(form_name_with_prefix("A4", "ONCE"), "A4");
        assert_eq!(form_name_with_prefix("11_w", ""), "11.5 by 11 inches");
    }

    #[test]
    fn regions_of_calling_zones_three_and_four_take_the_european_forms() {
        for r in ["GB", "DE", "FR", "PT", "IE", "CZ", "gb"] {
            assert!(a4_region(r), "{r}");
        }
        for r in ["US", "CA", "RU", "AU", "JP", ""] {
            assert!(!a4_region(r), "{r}");
        }
    }

    #[test]
    fn a_new_setup_takes_its_models_values_and_survives_json() {
        let cat = catalog();
        let s = Setup::for_model(&cat, "Index Everest-D V5", false);
        assert_eq!(s.form, "11_w");
        assert!(s.interpoint_enabled);
        let back: Setup = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn the_checks_before_a_job_come_in_their_order() {
        let cat = catalog();
        let model = find_model(&cat, "Index Everest-D V5").unwrap();
        let setup = Setup::for_model(&cat, "Index Everest-D V5", false);
        let mut layout = Layout { form: "11_W".into(), ..Layout::default() };
        assert_eq!(check(&setup, model, &layout, 40, 25), Check::Ready);
        assert_eq!(check(&setup, model, &layout, 60, 25), Check::DoesNotFit);
        // The margin past the form's line is flag 4, margin and text 2, the text alone 1 (this 11_w: 47 cells).
        let (_, _, cells) = fit_flags(&setup, model, &Layout { binding: 8, ..layout.clone() }, 40, 25).unwrap();
        assert_eq!(cells & 0xf, 2);
        layout.form = "zz".into();
        assert_eq!(check(&setup, model, &layout, 40, 25), Check::FormNotDefined);
    }

    #[test]
    fn the_version_list_holds_the_models_own_versions() {
        let cat = catalog();
        let (items, first, single) = version_list(&cat, "Index Everest-D V5");
        assert_eq!((items, first, single), (vec!["Version 5"], 6, true));
        assert_eq!(version_place(6, 6, true), 0);
        assert_eq!(version_at(0, 6, true), 6);
        let ranged = cat.names().into_iter().find(|n| cat.versions(n).is_some_and(|v| v.contains('-'))).expect("a model with a version range");
        let (items, first, single) = version_list(&cat, &ranged);
        assert!(!single && items[0] == "(unspecified)" && items.len() > 2, "{ranged}: {items:?}");
        assert_eq!(version_at(version_place(first, first, false), first, false), first);
        assert_eq!(version_place(0, first, false), 0);
    }

    #[test]
    fn a_page_block_is_corrected_value_first_then_margin() {
        let cat = catalog();
        let model = find_model(&cat, "Index Everest-D V5").unwrap();
        let setup = Setup::for_model(&cat, "Index Everest-D V5", false);
        let layout = Layout { form: "11_W".into(), binding: 8, interpoint: true, interline: 1, ..Layout::default() };
        let block = Block { layout, cells: 60, lines: 25 };
        // 47 cells on this form: the cells come down until margin and text fit, the margin is kept.
        let fitted = fit_block(Some((&setup, model)), &block);
        assert_eq!((fitted.cells, fitted.layout.binding, fitted.lines), (39, 8, 25));
        // The model can emboss interpoint and has no interline print.
        assert!(fitted.layout.interpoint);
        assert_eq!(fitted.layout.interline, 0);
        // Past the range: cells to 160, then down to the least, then the margin down.
        let wide = Block { cells: 200, layout: Layout { binding: 50, ..block.layout.clone() }, ..block.clone() };
        let fitted = fit_block(Some((&setup, model)), &wide);
        assert_eq!((fitted.cells, fitted.layout.binding), (MIN_PAGE_WIDTH, 37));
        // No setup: only the ranges, interpoint off.
        let none = fit_block(None, &Block { cells: 5, lines: 99, ..block.clone() });
        assert_eq!((none.cells, none.lines, none.layout.binding, none.layout.interpoint), (10, 40, 8, false));
        let table = change_table(&block, &Block { cells: 39, ..block.clone() }, true);
        assert_eq!(table, "\n\t\t\tOld Format\t\tNew Format\nCells per Line\t\t60\t\t\t39");
        assert_eq!(change_table(&block, &block, true), "");
    }

    #[test]
    fn a_change_of_model_takes_some_fields_and_keeps_others() {
        let cat = catalog();
        let mut s = Setup::for_model(&cat, "Enabling Juliet Pro 60", false);
        s.name = "Mine".into();
        s.output = Output::Port("com3".into());
        s.parity = 2;
        s.baud = 1200;
        s.custom_codes = true;
        s.ink_adjust_h = 5;
        s.device_other = vec![(27, "3".into()), (30, "38".into())];
        let t = s.with_model(&cat, "Enabling Marathon", false);
        let fresh = Setup::for_model(&cat, "Enabling Marathon", false);
        assert_eq!(t.model, "Enabling Marathon");
        // Kept.
        assert_eq!((t.name.as_str(), &t.output, t.parity, t.custom_codes, t.ink_adjust_h), ("Mine", &Output::Port("com3".into()), 2, true, 5));
        assert_eq!(t.device_other, vec![(27, "3".to_string()), (30, fresh.device_number(30).to_string())]);
        // The model's.
        assert_eq!((t.baud, t.data_bits, t.stop_bits, t.handshaking), (fresh.baud, fresh.data_bits, fresh.stop_bits, fresh.handshaking));
        assert_eq!((t.end_of_line, t.end_of_page, t.encoding.as_str()), (fresh.end_of_line, fresh.end_of_page, fresh.encoding.as_str()));
        // Embosser Version: a single version is taken, a range keeps an old version inside it, else unspecified.
        let mut i = Setup::for_model(&cat, "Index Everest-D V2", false);
        i.version = 4;
        assert_eq!(i.with_model(&cat, "Index Basic-D V3_early-V3", false).version, 4);
        assert_eq!(i.with_model(&cat, "Index Everest-D V5", false).version, 6);
        i.version = 2;
        assert_eq!(i.with_model(&cat, "Index Basic-D V3_early-V3", false).version, 0);
        assert_eq!(i.with_model(&cat, "Enabling Marathon", false).version, 0);
    }

    #[test]
    fn the_port_list_follows_the_models_port_keywords() {
        let cat = catalog();
        let all: Vec<String> = (1..=9).map(|n| format!("com{n}")).chain((1..=3).map(|n| format!("lpt{n}"))).collect();
        let plain = cat
            .names()
            .into_iter()
            .find(|n| find_model(&cat, n).is_some_and(|m| !m.flag("NoSerial") && !m.flag("NoParallel")))
            .unwrap();
        assert_eq!(ports(find_model(&cat, &plain)), all, "{plain}");
        // NoParallel only: the com ports.
        assert_eq!(ports(find_model(&cat, "JTR Corporation ESA-2000")), all[..9].to_vec());
        // NoSerial and NoParallel: none, as with no model.
        assert!(ports(find_model(&cat, "Enabling Trident")).is_empty());
        assert!(ports(None).is_empty());
        // YesFTDI with NoSerial and NoParallel: the FTDI descriptions only, sorted without regard to case; a model
        // without YesFTDI never shows them.
        let ftdi = vec!["eBrailler Cosmo".to_string(), "Another FT232R".to_string()];
        let bt = vec!["Basic-D (Bluetooth)".to_string()];
        assert_eq!(ports_with(find_model(&cat, "EBrailler Cosmo"), &ftdi, &bt), vec!["Another FT232R", "eBrailler Cosmo"]);
        // Bluetooth ports: last, and only for a model that takes a serial port.
        let mut with_bt = all[..9].to_vec();
        with_bt.extend(bt.clone());
        assert_eq!(ports_with(find_model(&cat, "JTR Corporation ESA-2000"), &ftdi, &bt), with_bt);
        assert!(is_ftdi("EBRAILLER COSMO", &ftdi) && !is_ftdi("com1", &ftdi));
    }

    #[test]
    fn a_setup_kept_before_the_transend_values_takes_their_defaults() {
        let cat = catalog();
        let s = Setup::for_model(&cat, "Index Everest-D V5", false);
        let mut json: serde_json::Value = serde_json::to_value(&s).unwrap();
        for key in ["transend_filter", "ink_printer", "interline_font", "transend_font_size", "ink_adjust_h", "ink_adjust_v"] {
            json.as_object_mut().unwrap().remove(key);
        }
        let old: Setup = serde_json::from_value(json).unwrap();
        assert_eq!((old.transend_filter, old.ink_printer.as_str(), old.interline_font.as_str()), (0, "", "Arial"));
        assert_eq!((old.transend_font_size, old.ink_adjust_h, old.ink_adjust_v), (0, 0, 0));
    }

    #[test]
    fn the_shipped_transend_list_matches_printer_names() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../embossers/transend-printers.txt");
        let list = transend_printers(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!((list.supported.len(), list.compatible.len()), (27, 3));
        // The worked results of spec 25 14.8: (driver, filter 0, filter 1).
        for (driver, supported, compatible) in [
            ("Epson EX-820", false, true),
            ("EPSON LX-300+II ESC/P", true, false),
            ("Epson LQ-2180 ESC/P 2", true, true),
            ("EPSON FX-890 ESC/P", true, true),
            ("Epson FX-2190", true, true),
            ("HP LaserJet 4", false, false),
        ] {
            assert_eq!(list.allows(0, driver), supported, "{driver} supported");
            assert_eq!(list.allows(1, driver), compatible, "{driver} compatible");
            assert!(list.allows(2, driver), "{driver} any");
        }
        // A lower model number than the compatible entry is not compatible.
        assert!(!list.allows(1, "Epson EX-700"));
    }

    #[test]
    fn rightmost_cell_starts_at_the_models_maximum_cells() {
        let cat = catalog();
        let model = find_model(&cat, "Enabling Juliet Pro 60").unwrap();
        let mut s = Setup::for_model(&cat, "Enabling Juliet Pro 60", false);
        assert_eq!(s.device_field(30), Some(40));
        let layout = Layout { form: "11_w".into(), ..Layout::default() };
        assert_eq!(job_options(&s, model, &layout, 40, 25, 1, None).device_right, 40);
        // A field with no number takes the model's value; a 0 set stays 0.
        s.device_other = vec![(30, String::new())];
        assert_eq!(job_options(&s, model, &layout, 40, 25, 1, None).device_right, 40);
        s.device_other = vec![(30, "0".into())];
        assert_eq!(job_options(&s, model, &layout, 40, 25, 1, None).device_right, 0);
    }

    #[test]
    fn tiger_legacy_mode_uses_the_generic_driver() {
        let cat = catalog();
        let model = find_model(&cat, "ViewPlus Tiger Max").unwrap();
        let mut s = Setup::for_model(&cat, "ViewPlus Tiger Max", false);
        assert_eq!(s.driver(model), TIGER_DRIVER);
        s.tiger_legacy = true;
        assert_eq!(s.driver(model), GENERIC_DRIVER);
        // Legacy Mode changes nothing for another driver.
        let index = find_model(&cat, "Index Everest-D V5").unwrap();
        assert_eq!(s.driver(index), "Emb_IndexEmbosserDriver");
    }

    #[test]
    fn enabling_job_start_from_the_setup() {
        let cat = catalog();
        let model = find_model(&cat, "Enabling Juliet Pro 60").unwrap();
        let mut s = Setup::for_model(&cat, "Enabling Juliet Pro 60", false);
        assert!(s.escape_codes);
        s.ink_printer = "Epson LQ-590".into();
        let layout = Layout { form: "11_w".into(), interline: 1, ..Layout::default() };
        // TranSend SE interline with the Small font: dots 7 and 8 ignored and DBS mode, 27 lines at 400 to the inch.
        let start = job_options(&s, model, &layout, 40, 25, 1, None).start;
        assert!(start.starts_with(b"\x1bK@\x1b[\x1bW@\x1bH@\x1b&@\x1bS@\x1bs@\x1bTK\x1bQ[\x1bLA"), "{start:?}");
        // The custom start codes go in once, a tag taking its code's place.
        s.ink_printer.clear();
        s.custom_codes = true;
        s.start_codes = "<FormLength><esc>Z".into();
        let plain = Layout { interline: 0, ..layout };
        let start = job_options(&s, model, &plain, 40, 25, 1, None).start;
        assert!(start.ends_with(&[0x1b, 0x54, 0x4b, 0x1b, 0x5a]), "{start:?}");
        assert_eq!(start.windows(3).filter(|w| *w == b"\x1bTK").count(), 1);
    }

    #[test]
    fn transend_lines_follow_the_font_and_interline() {
        let cat = catalog();
        let model = find_model(&cat, "Enabling Juliet Pro 60").unwrap();
        let mut s = Setup::for_model(&cat, "Enabling Juliet Pro 60", false);
        s.ink_printer = "Epson LQ-590".into();
        s.transend_font_size = 1;
        let layout = Layout { form: "11_w".into(), interline: 1, ..Layout::default() };
        // Large Interline with interline print: 110 x 100 / 490 = 22 lines.
        let (_, lines, _) = fit_flags(&s, model, &layout, 40, 25).unwrap();
        assert_eq!(lines & 3, 3);
        assert!(job_options(&s, model, &layout, 40, 22, 1, None).start.windows(3).any(|w| w == b"\x1bQV"));
        // Double-size print alone: at 400, 27 lines.
        let double = Layout { interline: 0, double_size: true, ..layout };
        let (_, lines, _) = fit_flags(&s, model, &double, 40, 25).unwrap();
        assert_eq!(lines & 3, 0);
    }

    #[test]
    fn double_size_takes_the_interline_sizes() {
        let text = "\"X\"\n{\n  Interline\n  Form \"a\" = 85 x 110 ; SinglePage ; BrailleOnly = 34 x 27 ; 32 x 25 ; \
                    Interline = 30 x 20 ; 30 x 18\n}\n";
        let cat = Catalog::from_texts(text, None).unwrap();
        let model = &cat.models[0];
        let s = Setup::for_model(&cat, "X", false);
        let layout = Layout { form: "a".into(), ..Layout::default() };
        assert_eq!(fit_flags(&s, model, &layout, 30, 25).unwrap().1 & 3, 0);
        let double = Layout { double_size: true, ..layout };
        assert_eq!(fit_flags(&s, model, &double, 30, 25).unwrap().1 & 3, 3);
    }

    #[test]
    fn typewriter_page_wrap_comes_from_the_setup() {
        let cat = catalog();
        let model = find_model(&cat, "EBrailler Cosmo").unwrap();
        let mut s = Setup::for_model(&cat, "EBrailler Cosmo", false);
        let form = model.forms[0].id.clone();
        let layout = Layout { form, ..Layout::default() };
        s.eop_on_full_page = true;
        let o = job_options(&s, model, &layout, 30, 25, 1, None);
        assert!(o.typewriter && !o.page_wrap);
        let full = vec![Some(vec!["a".to_string(); o.form_lines as usize])];
        let m = crate::emboss::typewriter_job(&o, &full, 1, crate::emboss::Sides::All);
        assert_eq!(m.last(), Some(&vec![0x00, 0x0a, 0xff]));
        s.eop_on_full_page = false;
        assert!(job_options(&s, model, &layout, 30, 25, 1, None).page_wrap);
    }

    #[test]
    fn braillo_numbers_stay_in_their_ranges() {
        let mut d = vec![(16, "40".to_string()), (21, "8".into()), (23, "9".into()), (30, "42".into()), (43, String::new())];
        clamp_device_numbers(&mut d);
        assert_eq!(d.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["16", "8", "8", "42", ""]);
        let mut d = vec![(16, String::new()), (21, "0".into()), (23, "x".into())];
        clamp_device_numbers(&mut d);
        assert!(d.iter().all(|(_, v)| v == "1"));
    }

    #[test]
    fn job_starts_of_the_other_drivers() {
        let cat = catalog();
        let start = |name: &str, form: &str, layout: Layout| {
            let s = Setup::for_model(&cat, name, false);
            job_options(&s, find_model(&cat, name).unwrap(), &Layout { form: form.into(), ..layout }, 40, 25, 1, None)
        };
        let both = Layout { interpoint: true, ..Layout::default() };
        assert_eq!(start("Braillo 200", "11_w", both.clone()).start, b"\x1bS1\x1bC1\x1bJ0\x1bA22\x1bB40\x1bN0\x1bM16\x1bR0");
        assert_eq!(start("Thiel Bax 10", "11_w", both.clone()).start, b"\x1b(\x1bQ\x1b/1\x1b*\x1b3\x1b.;\x1b0X\x1b1I");
        let adv = start("Thiel Impacto Advanced", "11_w", Layout { top_margin: 2, ..Layout::default() });
        let want = "~PB6 ~TS4 ~LP11 ~AP42 ~CI1 ~EN0 ~LF0 ~MS8 ~MI0 ~MZ0 ~MD2 ~TP ~IL1 ".replace('~', "\x1b~").replace(' ', "\n");
        assert_eq!((String::from_utf8(adv.start).unwrap(), adv.end, adv.device_top), (want, b"\x1b~T\n".to_vec(), 2));
        assert_eq!(start("Freedom Scientific VersaPoint", "11_w", Layout::default()).start, b"\x1bD11\x1bC26\x1bl00");
        assert_eq!(start("ATC Ohtsuki", "11_w", Layout::default()).start, b"\x1bO");
        assert_eq!(start("ATC Ohtsuki", "11_w", Layout { interline: 1, ..Layout::default() }).start, b"\x1bB");
        // One side on an embosser set for interpoint: blank backs, but not when escape codes tell it.
        assert!(start("Generic Interpoint", "11_w", Layout::default()).blank_backs);
        assert!(!start("Generic Interpoint", "11_w", both).blank_backs);
        assert!(!start("Braillo 200", "11_w", Layout::default()).blank_backs);
    }

    #[test]
    fn autoprobe_offers_printers_with_a_model_driver() {
        let cat = catalog();
        let given = [("Everest", "Everest"), ("Office", "HP LaserJet"), ("Tiger1", "tiger max")];
        let printers: Vec<(String, String)> = given
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        // The first model in the file with that driver name, without regard to case.
        let all = autoprobe_candidates(&printers, &cat, &[], &[]);
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(all, vec![pair("Everest", "Index Everest-D V2"), pair("Tiger1", "ViewPlus Tiger Max")]);
        // A kept setup's target, and a printer not to be set up, are left out without regard to case.
        let kept = autoprobe_candidates(&printers, &cat, &["everest".to_string()], &["TIGER1".to_string()]);
        assert!(kept.is_empty());
        // A driver name two models share gives the first.
        let basic = autoprobe_candidates(&[("B".into(), "Basic-D".into())], &cat, &[], &[]);
        assert_eq!(basic[0].1, "Index Basic-D V2");
    }

    #[test]
    fn autoprobe_setup_sends_to_the_printer() {
        let cat = catalog();
        let s = autoprobe_setup(&cat, "Index Everest-D V2", "Everest", false);
        assert_eq!((s.name.as_str(), target_name(&s)), ("Everest", "Everest"));
        assert_eq!(s.output, Output::Printer("Everest".into()));
        let model = find_model(&cat, "Index Everest-D V2").unwrap();
        assert_eq!(s.interpoint_enabled, model.flag("CanDoInterpoint"));
        assert_eq!(s.model, "Index Everest-D V2");
    }

    #[test]
    fn the_transend_list_reader_keeps_its_line_rules() {
        let text = "| note\r\n-TranSendSE 1\r\nSupported:\r\nEpson A-1 | a note after the name\r\nBar||Name\r\n\r\nEpson B-2\r\n";
        let list = transend_printers(text).unwrap();
        // A note after a name is left off, two bars are one bar, and the blank line ends the reading.
        assert_eq!(list.supported, vec!["EpsonA-1".to_string(), "Bar|Name".to_string()]);
        assert_eq!(transend_printers("Supported:\nEpson A-1\n"), None);
    }
}
