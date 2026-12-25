//! WordPerfect import (spec B26): the reader of WordPerfect 5.x, 6.x and Macintosh 2.x/3.x documents, written as
//! internal text (codes 0x1C name 0x1F, hard space 0x1E, the 8-bit characters as they are) for the import recipe's
//! later steps. A document saved inside a compound file is read from its "PerfectOffice_MAIN" stream.
//!
//! The reader works token by token: each tokenizer (one per format, driven by the format's tables) gives a token id
//! and its packet, and the dispatcher turns the token into text and codes, keeping the state the paragraph start and
//! end rules need. Footnotes and endnotes are kept and written after the paragraph that holds them; headers and
//! footers A are written where they are defined. The extended characters come from the twelve character set maps
//! (tables/import/wp/wpset0NN.csm).
//!
//! Not ported (spec B26, STILL UNKNOWN 11 and 15): the style frames of the importer's style file (wpstyles.wsc) and
//! attribute 0x12, which opens one. With the shipped style file and StylesBasedImport off they change nothing the
//! port could check; INFERENCE: they write nothing here.

use std::rc::Rc;

/// The WordPerfect Importer's settings (Global, WordPerfect Importer; spec B26 section 5).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Options {
    /// Courier fonts to CBC (CBCForCourier).
    pub cbc_courier: bool,
    /// Print page numbers at hard and soft pages (MarkPrintPageBreaks).
    pub mark_print_pages: bool,
    /// [pg] at hard pages (PreserveHardPageBreaks).
    pub preserve_hard_pages: bool,
    /// One skipped line however many there are (CompressSkippedLines).
    pub compress_skipped: bool,
    /// ParagraphStyle: 0 None, 1 Skipped Line, 2 Newline Tab, 3 Skipped Line with Tab.
    pub paragraph_style: u8,
    /// The indent cell width in 1200ths of an inch ((hundredths x 1200 + 50) / 100); 0 turns indents off.
    pub indent: i32,
    /// Styles as [es~name.] ... [ee~name.] (StylesBasedImport).
    pub styles: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { cbc_courier: false, mark_print_pages: false, preserve_hard_pages: true, compress_skipped: true, paragraph_style: 1, indent: 300, styles: false }
    }
}

/// What the user is told for any file the reader cannot read (string 2976).
const FAILED: &str = crate::mark!("Unable to import WordPerfect file.");

/// The date strings the reader is given (resource strings 3874 to 3915): the country, the default date form, am
/// and pm, the twelve months (name, short name) and the seven days (name, short name).
pub const DATE_STRINGS: [&str; 42] = [
    "US", "3 1, 4", "am", "pm", "January", "Jan", "February", "Feb", "March", "Mar", "April", "Apr", "May", "May", "June", "Jun", "July", "Jul",
    "August", "Aug", "September", "Sep", "October", "Oct", "November", "Nov", "December", "Dec", "Sunday", "Sun", "Monday", "Mon", "Tuesday",
    "Tue", "Wednesday", "Wed", "Thursday", "Thu", "Friday", "Fri", "Saturday", "Sat",
];

/// The character set maps 1 to 12, and the highest character each holds.
const CSM: [&[u8]; 12] = [
    include_bytes!("../../../tables/import/wp/wpset001.csm"),
    include_bytes!("../../../tables/import/wp/wpset002.csm"),
    include_bytes!("../../../tables/import/wp/wpset003.csm"),
    include_bytes!("../../../tables/import/wp/wpset004.csm"),
    include_bytes!("../../../tables/import/wp/wpset005.csm"),
    include_bytes!("../../../tables/import/wp/wpset006.csm"),
    include_bytes!("../../../tables/import/wp/wpset007.csm"),
    include_bytes!("../../../tables/import/wp/wpset008.csm"),
    include_bytes!("../../../tables/import/wp/wpset009.csm"),
    include_bytes!("../../../tables/import/wp/wpset010.csm"),
    include_bytes!("../../../tables/import/wp/wpset011.csm"),
    include_bytes!("../../../tables/import/wp/wpset012.csm"),
];
const CSM_MAX: [usize; 12] = [233, 27, 87, 84, 34, 234, 228, 206, 43, 101, 184, 255];

/// A character set map read: one replacement per character, in the internal 8-bit form. The interlock line
/// "-for csm 1" comes first; then exactly max + 1 lines are read (at most 31 characters each), and reading stops at
/// the first line that is too long or missing, leaving the rest empty.
fn read_csm(data: &[u8], max: usize) -> Vec<Vec<u8>> {
    let mut r = crate::pimbri::FactorReader { data, at: 0 };
    let mut slots = vec![Vec::new(); max + 1];
    if !matches!(r.line(300), Ok(Some(l)) if l == b"-for csm 1") {
        return slots;
    }
    for slot in slots.iter_mut() {
        match r.line(0x20) {
            Ok(Some(l)) => *slot = l,
            _ => break,
        }
    }
    slots
}

fn csm_maps() -> &'static [Vec<Vec<u8>>] {
    static MAPS: std::sync::OnceLock<Vec<Vec<Vec<u8>>>> = std::sync::OnceLock::new();
    MAPS.get_or_init(|| CSM.iter().zip(CSM_MAX).map(|(d, m)| read_csm(d, m)).collect())
}

// The tokenizer tables of the three formats, read from the program's data (spec B26 section 3): per first byte
// the packet size (1 a single byte, 0 a variable-length function, 2 and more a fixed-length function of that many
// bytes after the first, -1 none), the id of a single byte and of a fixed-length function, and per variable-length
// function (first byte 0xD0 and up) the number of subfunctions and the id of subfunction 0 (WP6: and the id of a
// subfunction past the count).
const WP5_SIZE: [i8; 256] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    3, 8, 10, 2, 2, 4, 5, 6, -1, -1, -1, -1, -1, -1, -1, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const WP5_SINGLE: [u16; 256] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64,
    64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 64, 952,
    296, 297, 298, 299, 300, 301, 302, 303, 304, 305, 306, 307, 308, 309, 310, 311,
    312, 313, 314, 315, 316, 317, 318, 319, 320, 321, 322, 323, 324, 325, 326, 327,
    328, 329, 330, 331, 332, 333, 334, 335, 336, 337, 338, 339, 340, 341, 342, 343,
    344, 345, 346, 347, 348, 349, 350, 351, 352, 353, 354, 355, 356, 357, 358, 359,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const WP5_FIXED: [u16; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    360, 361, 362, 363, 364, 365, 366, 367, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const WP5_VAR_COUNT: [u8; 48] = [
    12, 4, 18, 19, 6, 4, 2, 12, 4, 8, 7, 4, 4, 4, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const WP5_VAR_BASE: [u16; 48] = [
    368, 380, 384, 402, 421, 427, 431, 433, 445, 449, 457, 464, 468, 472, 952, 476,
    952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952,
    952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952,
];
const WP6_SIZE: [i8; 256] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 4, 2, 2, 2, 2, 3, 3, 3, 4, 4, 5, 5, 7, 7, -1,
];
const WP6_SINGLE: [u16; 256] = [
    0, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
    66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
    66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
    66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
    66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
    66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
    66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66,
    66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 66, 952,
    477, 478, 479, 480, 481, 482, 483, 484, 485, 486, 487, 488, 489, 490, 491, 492,
    493, 494, 495, 496, 497, 498, 499, 500, 952, 952, 952, 952, 952, 952, 952, 952,
    952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952,
    952, 952, 952, 952, 501, 502, 503, 504, 505, 506, 507, 508, 509, 510, 511, 512,
    513, 514, 515, 516, 517, 518, 519, 520, 521, 522, 523, 524, 525, 526, 527, 528,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const WP6_FIXED: [u16; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    937, 938, 939, 940, 941, 942, 943, 944, 945, 946, 947, 948, 949, 950, 951, 0,
];
const WP6_VAR_COUNT: [u8; 48] = [
    29, 28, 4, 23, 70, 18, 6, 4, 10, 10, 20, 11, 11, 12, 134, 4, 0, 13, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 140, 0, 0, 0, 155, 0, 0, 0, 159, 0, 0, 0, 177, 0, 0, 0,
];
const WP6_VAR_BASE: [u16; 48] = [
    529, 558, 586, 590, 613, 683, 701, 707, 711, 721, 731, 751, 762, 773, 785, 919,
    952, 924, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952,
    956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956,
];
const WP6_VAR_OVER: [u16; 48] = [
    956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956,
    923, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956, 956,
    131, 132, 133, 134, 952, 135, 136, 952, 952, 952, 952, 952, 137, 138, 139, 952,
];
const MAC_SIZE: [i8; 256] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    4, 7, 6, 3, -1, 6, 9, -1, -1, -1, -1, -1, 6, 8, 6, -1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const MAC_SINGLE: [u16; 256] = [
    0, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
    48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63,
    65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65,
    65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65,
    65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65,
    65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65,
    65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65,
    65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 65, 952,
    67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82,
    83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 95, 96, 97, 98,
    99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114,
    115, 116, 117, 118, 119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const MAC_FIXED: [u16; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    131, 132, 133, 134, 0, 135, 136, 0, 0, 0, 0, 0, 137, 138, 139, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const MAC_VAR_COUNT: [u8; 48] = [
    15, 4, 18, 19, 6, 5, 2, 12, 9, 8, 7, 5, 27, 4, 0, 3, 0, 0, 12, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];
const MAC_VAR_BASE: [u16; 48] = [
    140, 155, 159, 177, 196, 202, 207, 209, 221, 230, 238, 245, 250, 277, 952, 281,
    952, 952, 284, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952,
    952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952, 952,
];
const WP6_LOW: [u8; 512] = [
    0, 88, 1, 35, 1, 34, 1, 37, 1, 36, 1, 31, 1, 30, 1, 27, 1, 33, 1, 29, 1, 77, 1, 76, 1, 39, 1, 38, 1, 45, 1, 41,
    1, 40, 1, 47, 1, 43, 1, 49, 1, 57, 1, 56, 1, 81, 1, 80, 1, 83, 1, 82, 1, 63, 1, 62, 1, 71, 1, 70, 1, 67, 1, 73,
    1, 23, 0, 33, 0, 34, 0, 35, 0, 36, 0, 37, 0, 38, 0, 39, 0, 40, 0, 41, 0, 42, 0, 43, 0, 44, 0, 45, 0, 46, 0, 47,
    0, 48, 0, 49, 0, 50, 0, 51, 0, 52, 0, 53, 0, 54, 0, 55, 0, 56, 0, 57, 0, 58, 0, 59, 0, 60, 0, 61, 0, 62, 0, 63,
    0, 64, 0, 65, 0, 66, 0, 67, 0, 68, 0, 69, 0, 70, 0, 71, 0, 72, 0, 73, 0, 74, 0, 75, 0, 76, 0, 77, 0, 78, 0, 79,
    0, 80, 0, 81, 0, 82, 0, 83, 0, 84, 0, 85, 0, 86, 0, 87, 0, 88, 0, 89, 0, 90, 0, 91, 0, 92, 0, 93, 0, 94, 0, 95,
    0, 96, 0, 97, 0, 98, 0, 99, 0, 100, 0, 101, 0, 102, 0, 103, 0, 104, 0, 105, 0, 106, 0, 107, 0, 108, 0, 109, 0, 110, 0, 111,
    0, 112, 0, 113, 0, 114, 0, 115, 0, 116, 0, 117, 0, 118, 0, 119, 0, 120, 0, 121, 0, 122, 0, 123, 0, 124, 0, 125, 0, 126, 0, 0,
    119, 112, 98, 114, 105, 0, 0, 0, 0, 88, 1, 35, 1, 34, 1, 37, 1, 36, 1, 31, 1, 30, 1, 27, 1, 33, 1, 29, 1, 77, 1, 76,
    1, 39, 1, 38, 1, 45, 1, 41, 1, 40, 1, 47, 1, 43, 1, 49, 1, 57, 1, 56, 1, 81, 1, 80, 1, 83, 1, 82, 1, 63, 1, 62,
    1, 71, 1, 70, 1, 67, 1, 73, 1, 23, 0, 33, 0, 34, 0, 35, 0, 36, 0, 37, 0, 38, 0, 39, 0, 40, 0, 41, 0, 42, 0, 43,
    0, 44, 0, 45, 0, 46, 0, 47, 0, 48, 0, 49, 0, 50, 0, 51, 0, 52, 0, 53, 0, 54, 0, 55, 0, 56, 0, 57, 0, 58, 0, 59,
    0, 60, 0, 61, 0, 62, 0, 63, 0, 64, 0, 65, 0, 66, 0, 67, 0, 68, 0, 69, 0, 70, 0, 71, 0, 72, 0, 73, 0, 74, 0, 75,
    0, 76, 0, 77, 0, 78, 0, 79, 0, 80, 0, 81, 0, 82, 0, 83, 0, 84, 0, 85, 0, 86, 0, 87, 0, 88, 0, 89, 0, 90, 0, 91,
    0, 92, 0, 93, 0, 94, 0, 95, 0, 96, 0, 97, 0, 98, 0, 99, 0, 100, 0, 101, 0, 102, 0, 103, 0, 104, 0, 105, 0, 106, 0, 107,
    0, 108, 0, 109, 0, 110, 0, 111, 0, 112, 0, 113, 0, 114, 0, 115, 0, 116, 0, 117, 0, 118, 0, 119, 0, 120, 0, 121, 0, 122, 0, 123,
];

/// Token ids that end a stream: the end of the file, and the end of a sub-stream.
const EOF: u16 = 0x3b9;
const END_SUB: u16 = 0x3bb;
/// A token to ignore, and a packet too long to keep.
const IGNORE: u16 = 0x3b8;
const TOO_LONG: u16 = 0x3ba;
const UNKNOWN_SUB: u16 = 0x3bc;
/// The largest packet kept (0x2000 bytes).
const PACKET: usize = 0x2000;

/// A sub-stream the tokenizer reads from instead of the file: bytes in memory (a header's or a note's text), or a
/// stretch of the file (a WordPerfect 6 prefix packet) after which the file position goes back.
#[derive(Clone)]
enum Sub {
    Memory { bytes: Rc<[u8]>, at: usize, left: usize },
    File { back: usize, left: usize },
}

/// Where the tokenizer reads: the document's bytes, the position, the sub-streams (at most eight) and the undo
/// nesting of the format's wrapper.
#[derive(Clone)]
struct Reader {
    pos: usize,
    subs: Vec<Sub>,
    undo: i32,
}

/// A note kept for the end of its paragraph: its type, number and text.
struct Note {
    number: u16,
    text: Rc<[u8]>,
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b.get(at).copied().unwrap_or(0), b.get(at + 1).copied().unwrap_or(0)])
}
fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b.get(at).copied().unwrap_or(0), b.get(at + 1).copied().unwrap_or(0)])
}
fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([0, 1, 2, 3].map(|i| b.get(at + i).copied().unwrap_or(0)))
}

/// The font class of a font name: 1 a name holding "braille", 2 one holding "courier" when Courier
/// fonts are CBC, else 4 (case is not looked at).
fn font_class(name: &[u8], cbc: bool) -> i32 {
    let has = |s: &[u8]| name.windows(s.len()).any(|w| w.eq_ignore_ascii_case(s));
    if has(b"braille") {
        1
    } else if cbc && has(b"courier") {
        2
    } else {
        4
    }
}

/// The reader's whole state. The fields are the program's state, named by what they hold.
struct Wp<'a> {
    data: &'a [u8],
    opt: Options,
    r: Reader,
    /// The packet of the last token.
    pkt: Vec<u8>,
    /// The format: 1 WordPerfect 5, 2 WordPerfect 6, 3 Macintosh.
    format: u8,
    /// The prefix index start (WP5: 0x10; WP6: the index header) and the number of WP6 index entries.
    index: usize,
    index_count: usize,
    /// WP5: the font name pool and the name offsets (5.1); WP6: the font class of each index entry.
    font_names: Vec<u8>,
    font_offsets: Vec<u16>,
    font_classes: Vec<i32>,
    fail: bool,
    out: Vec<u8>,
    /// Where the current paragraph starts in the output (the mark [kps] is put back at).
    para_mark: usize,
    // Paragraph state (dde1a0 resets most of it).
    at_start: bool,
    tabs_before: i32,
    tab_lefts: i32,
    tab_pos: i32,
    tab_leader: bool,
    tab_align: u8,
    indent_pos: i32,
    right_indent: i32,
    indent_flags: u32,
    pending: i32,
    soft_return: bool,
    soft_page: bool,
    soft_hyphen: bool,
    hyphen_line: bool,
    first_para: bool,
    centre: bool,
    flush_right: bool,
    margin_release: bool,
    blank_lines: i32,
    cp: i32,
    cp_set: bool,
    after_page: bool,
    ptys: bool,
    heading: i32,
    hds_open: bool,
    in_header: bool,
    tab_colon: bool,
    aligned: bool,
    left_margin: i32,
    base_margin: i32,
    first_margin: bool,
    rm0_once: bool,
    page: i32,
    roman: bool,
    columns: bool,
    column_count: i32,
    column_at: i32,
    font_now: i32,
    font: i32,
    font_flags: i32,
    cbc: i32,
    cz_now: bool,
    italic: bool,
    bold: bool,
    block: i32,
    outline: i32,
    outline_level: i32,
    in_outline_style: bool,
    line_flags: u8,
    line_counter: i32,
    line_every: u8,
    quotes: i32,
    alpha_before: bool,
    alpha_now: bool,
    last_char: u8,
    notes: Vec<Note>,
    notes_room: i32,
    /// The first byte of the last character string (an out-of-range extended character writes it again).
    stale: u8,
}

/// Reads a WordPerfect document (a plain file, or a compound file with the "PerfectOffice_MAIN" stream) into
/// internal text.
pub fn import(bytes: &[u8], opt: &Options) -> Result<Vec<u8>, String> {
    let ole;
    let data: &[u8] = if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        ole = main_stream(bytes).ok_or_else(|| FAILED.to_string())?;
        &ole
    } else {
        bytes
    };
    let mut wp = Wp::new(data, opt.clone());
    wp.document().map_err(|_| FAILED.to_string())?;
    Ok(wp.out)
}

/// The "PerfectOffice_MAIN" stream of a compound file.
fn main_stream(bytes: &[u8]) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut cf = cfb::CompoundFile::open(std::io::Cursor::new(bytes)).ok()?;
    let mut s = cf.open_stream("/PerfectOffice_MAIN").ok()?;
    let mut v = Vec::new();
    s.read_to_end(&mut v).ok()?;
    Some(v)
}

impl<'a> Wp<'a> {
    fn new(data: &'a [u8], opt: Options) -> Self {
        Wp {
            data,
            opt,
            r: Reader { pos: 0, subs: Vec::new(), undo: 0 },
            pkt: vec![0; PACKET + 8],
            format: 0,
            index: 0,
            index_count: 0,
            font_names: Vec::new(),
            font_offsets: Vec::new(),
            font_classes: Vec::new(),
            fail: false,
            out: Vec::new(),
            para_mark: 0,
            at_start: true,
            tabs_before: 0,
            tab_lefts: 0,
            tab_pos: 0,
            tab_leader: false,
            tab_align: b'L',
            indent_pos: 0,
            right_indent: 0,
            indent_flags: 0,
            pending: 0,
            soft_return: false,
            soft_page: false,
            soft_hyphen: false,
            hyphen_line: false,
            first_para: false,
            centre: false,
            flush_right: false,
            margin_release: false,
            blank_lines: 0,
            cp: 0,
            cp_set: false,
            after_page: false,
            ptys: false,
            heading: 0,
            hds_open: false,
            in_header: false,
            tab_colon: false,
            aligned: false,
            left_margin: 0x4b0,
            base_margin: 0x4b0,
            first_margin: true,
            rm0_once: true,
            page: 1,
            roman: false,
            columns: false,
            column_count: 2,
            column_at: 1,
            font_now: 4,
            font: 4,
            font_flags: 0,
            cbc: 0,
            cz_now: false,
            italic: false,
            bold: false,
            block: 0,
            outline: 0,
            outline_level: 0,
            in_outline_style: false,
            line_flags: 0,
            line_counter: 0,
            line_every: 0,
            quotes: 0,
            alpha_before: false,
            alpha_now: false,
            last_char: 0x20,
            notes: Vec::new(),
            notes_room: 0x800,
            stale: 0,
        }
    }

    // ------------------------------------------------------------------ the document

    fn document(&mut self) -> Result<(), ()> {
        let d = self.data;
        // The header: FF "WPC", the document pointer, product, file type, major and minor version,
        // the encryption word, and (WP6) the index header pointer.
        if d.len() < 16 || d[..4] != [0xFF, b'W', b'P', b'C'] {
            return Err(());
        }
        let pointer = le32(d, 4) as usize;
        let (product, kind, major) = (d[8], d[9], d[10]);
        let encryption = le16(d, 12);
        let index_at = le16(d, 14) as i16;
        if kind == 0x0a {
            self.index = if major == 0 || index_at < 0x10 { 0x10 } else { index_at as usize };
            if major == 2 {
                if d.get(self.index..self.index + 2) != Some(&[2, 0]) {
                    return Err(());
                }
                self.index_count = (le16(d, self.index + 2) as i16).max(0) as usize;
            }
        }
        if product != 1 || (kind != 0x0a && kind != 0x2c) {
            return Err(());
        }
        // The format by file type and major version only (the minor version is not used).
        self.format = match (kind, major) {
            (0x0a, 0) => 1,
            (0x0a, 2) => 2,
            (0x2c, 2) | (0x2c, 3) => 3,
            _ => return Err(()),
        };
        if encryption != 0 {
            return Err(());
        }
        self.fonts()?;
        self.r.pos = pointer;
        if pointer > d.len() {
            return Err(());
        }
        // The document start code (option +4 is always on): [g2].
        self.code("g2");
        self.para_mark = self.out.len();
        loop {
            self.notes_room = 0x800;
            self.notes.clear();
            // The first paragraph's flag is set only when Mark print page breaks is 2, which the setting never is.
            let more = self.paragraph(false);
            if self.fail {
                return Err(());
            }
            if !self.notes.is_empty() {
                self.code("ind5");
                // Notes kept while a note is written are written after it.
                while !self.notes.is_empty() {
                    let n = self.notes.remove(0);
                    self.note_out(n);
                    if self.fail {
                        return Err(());
                    }
                }
                self.code("ind");
            }
            if !more {
                break;
            }
        }
        Ok(())
    }

    /// The font tables: WP5 the font name pool (prefix packet 7) and, for 5.1, the name offsets of
    /// the font descriptions (packet 0xf, 0x56 bytes each); WP6 the class of each font descriptor (index type 0x55).
    fn fonts(&mut self) -> Result<(), ()> {
        let d = self.data;
        match self.format {
            1 => {
                let Some((size, offset)) = self.wp5_prefix(7)? else { return Ok(()) };
                self.font_names = d.get(offset..offset + size).ok_or(())?.to_vec();
                if d[11] == 1 {
                    let Some((size, offset)) = self.wp5_prefix(0xf)? else { return Ok(()) };
                    self.font_offsets = (0..size / 0x56).map(|i| le16(d, offset + 0x12 + i * 0x56)).collect();
                }
            }
            2 => {
                self.font_classes = vec![0; self.index_count];
                for i in 0..self.index_count {
                    let (kind, size, offset) = self.wp6_entry(i).ok_or(())?;
                    if kind == 0x55 && size < 0x67 {
                        let Some(b) = d.get(offset..offset + size) else { continue };
                        let len = b.get(0x15).copied().unwrap_or(0) as usize;
                        let name: Vec<u8> = (0..len).step_by(2).filter_map(|k| b.get(0x18 + k).copied()).collect();
                        self.font_classes[i] = font_class(&name, true);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A WP5 prefix packet of the type: its size and offset; an error when the index blocks from
    /// 0x10 do not start 0xFFFB.
    fn wp5_prefix(&self, kind: u16) -> Result<Option<(usize, usize)>, ()> {
        let d = self.data;
        let mut block = 0x10usize;
        let mut seen = 0;
        while block != 0 && seen < 1000 {
            seen += 1;
            if le16(d, block) != 0xfffb || block + 10 > d.len() {
                return Err(());
            }
            let n = le16(d, block + 2) as i16;
            let next = le32(d, block + 6) as usize;
            for k in 1..n.max(1) as usize {
                let e = block + 10 * k;
                let t = le16(d, e);
                if t == 0 {
                    return Ok(None);
                }
                if t == kind {
                    return Ok(Some((le32(d, e + 2) as usize, le32(d, e + 6) as usize)));
                }
            }
            block = next;
        }
        Ok(None)
    }

    /// A WP6 index entry: its type, size and offset.
    fn wp6_entry(&self, i: usize) -> Option<(u8, usize, usize)> {
        if i > self.index_count {
            return None;
        }
        let e = self.index + i * 14;
        let b = self.data.get(e..e + 14)?;
        Some((b[1], le32(b, 6) as usize, le32(b, 10) as usize))
    }

    // ------------------------------------------------------------------ reading bytes and tokens

    /// The next byte from the top sub-stream or the file; None at the end of either.
    fn byte(&mut self) -> Option<u8> {
        match self.r.subs.last_mut() {
            None => {
                let b = self.data.get(self.r.pos).copied();
                self.r.pos += b.is_some() as usize;
                b
            }
            Some(Sub::Memory { bytes, at, left }) => {
                if *left == 0 {
                    return None;
                }
                *left -= 1;
                *at += 1;
                Some(bytes.get(*at - 1).copied().unwrap_or(0))
            }
            Some(Sub::File { left, .. }) => {
                if *left == 0 {
                    return None;
                }
                *left -= 1;
                let b = self.data.get(self.r.pos).copied();
                self.r.pos += 1;
                b
            }
        }
    }

    /// `n` bytes into the packet from `at`; false when the stream ends first.
    fn read(&mut self, at: usize, n: usize) -> bool {
        if at + n > self.pkt.len() {
            self.pkt.resize(at + n + 1, 0);
        }
        for k in 0..n {
            match self.byte() {
                Some(b) => self.pkt[at + k] = b,
                None => return false,
            }
        }
        true
    }

    fn skip(&mut self, n: usize) -> bool {
        (0..n).all(|_| self.byte().is_some())
    }

    /// The end of a stream: the end of the file, or the end of the top sub-stream (taken off, the file position put
    /// back for a stretch of the file).
    fn stream_end(&mut self) -> u16 {
        match self.r.subs.pop() {
            None => EOF,
            Some(Sub::File { back, .. }) => {
                self.r.pos = back;
                END_SUB
            }
            Some(Sub::Memory { .. }) => END_SUB,
        }
    }

    fn set_pkt(&mut self, at: usize, b: u8) {
        if at >= self.pkt.len() {
            self.pkt.resize(at + 1, 0);
        }
        self.pkt[at] = b;
    }

    /// The WordPerfect 5 tokenizer.
    fn wp5_token(&mut self, max: usize) -> u16 {
        let Some(b) = self.byte() else { return self.stream_end() };
        self.pkt[0] = b;
        match WP5_SIZE[b as usize] {
            1 => WP5_SINGLE[b as usize],
            0 => {
                if !self.read(1, 3) {
                    return IGNORE;
                }
                let len = le16(&self.pkt, 2) as usize;
                if len > max {
                    return if self.skip(len) { TOO_LONG } else { IGNORE };
                }
                if !self.read(4, (len as u16).wrapping_sub(4) as usize) {
                    return IGNORE;
                }
                self.set_pkt(len, 0);
                if !self.skip(4) {
                    return IGNORE;
                }
                var_id(&WP5_VAR_COUNT, &WP5_VAR_BASE, None, b, self.pkt[1])
            }
            n if n >= 2 => {
                if !self.read(1, n as usize) {
                    return IGNORE;
                }
                WP5_FIXED[b as usize]
            }
            _ => IGNORE,
        }
    }

    /// The WordPerfect 6 tokenizer.
    fn wp6_token(&mut self, max: usize) -> u16 {
        let Some(b) = self.byte() else { return self.stream_end() };
        self.pkt[0] = b;
        match WP6_SIZE[b as usize] {
            1 => WP6_SINGLE[b as usize],
            0 => {
                if !self.read(1, 3) {
                    return IGNORE;
                }
                let len = le16(&self.pkt, 2) as usize;
                if len > max {
                    return if self.skip(len.wrapping_sub(4)) { TOO_LONG } else { IGNORE };
                }
                let n = (len as u16).wrapping_sub(3) as usize;
                if !self.read(4, n.wrapping_sub(4) & 0xffff) {
                    return IGNORE;
                }
                self.set_pkt(n, 0);
                if !self.skip(3) {
                    return IGNORE;
                }
                var_id(&WP6_VAR_COUNT, &WP6_VAR_BASE, Some(&WP6_VAR_OVER), b, self.pkt[1])
            }
            n if n >= 2 => {
                if !self.read(1, n as usize) {
                    return IGNORE;
                }
                WP6_FIXED[b as usize]
            }
            _ => IGNORE,
        }
    }

    /// The Macintosh tokenizer: lengths are big-endian.
    fn mac_token(&mut self, max: usize) -> u16 {
        let Some(b) = self.byte() else { return self.stream_end() };
        self.pkt[0] = b;
        match MAC_SIZE[b as usize] {
            1 => MAC_SINGLE[b as usize],
            0 => {
                if !self.read(1, 3) {
                    return IGNORE;
                }
                let len = be16(&self.pkt, 2) as usize;
                if len > max {
                    return if self.skip(len) { TOO_LONG } else { IGNORE };
                }
                if len < 4 {
                    self.set_pkt(len + 2, 0);
                    if !self.skip(2) {
                        return IGNORE;
                    }
                } else {
                    if !self.read(4, len - 4) {
                        return IGNORE;
                    }
                    self.set_pkt(len, 0);
                    if !self.skip(4) {
                        return IGNORE;
                    }
                }
                var_id(&MAC_VAR_COUNT, &MAC_VAR_BASE, None, b, self.pkt[1])
            }
            n if n >= 2 => {
                if !self.read(1, n as usize) {
                    return IGNORE;
                }
                MAC_FIXED[b as usize]
            }
            _ => IGNORE,
        }
    }

    /// The next token of the document's format, with the format's undo blocks skipped (WP6 and the
    /// Macintosh; WP5 has none).
    fn token_max(&mut self, max: usize) -> u16 {
        if self.fail {
            return EOF;
        }
        loop {
            let t = match self.format {
                1 => return self.wp5_token(max),
                2 => self.wp6_token(max),
                _ => self.mac_token(max),
            };
            let undo = if self.format == 2 { 0x3aa } else { 0x8a };
            if t == undo {
                match self.pkt[1] {
                    0 => {
                        self.r.undo += 1;
                        continue;
                    }
                    1 => {
                        self.r.undo -= 1;
                        continue;
                    }
                    2 | 3 => continue,
                    _ => {}
                }
            } else if !matches!(t, IGNORE | EOF | END_SUB) {
                if self.r.undo == 0 {
                    return t;
                }
                continue;
            }
            // INFERENCE: the end of the file inside an undo block ends the document (the program would read
            // the end again and again).
            return if self.r.undo == 0 || t == EOF { t } else { IGNORE };
        }
    }

    fn token(&mut self) -> u16 {
        self.token_max(PACKET)
    }

    /// The token after this one, the reading state kept (a packet of at most `max` bytes).
    fn peek(&mut self, max: usize) -> u16 {
        let (r, pkt) = (self.r.clone(), self.pkt.clone());
        let t = self.token_max(max);
        self.r = r;
        self.pkt = pkt;
        t
    }

    fn push(&mut self, sub: Sub) {
        if self.r.subs.len() >= 8 {
            self.fail = true;
        } else {
            self.r.subs.push(sub);
        }
    }

    /// A stretch of the packet as a memory sub-stream. INFERENCE: the program reads it from the
    /// packet buffer itself, which later tokens write over; the port keeps a copy.
    fn push_packet(&mut self, from: usize, len: usize) {
        let bytes: Rc<[u8]> = self.pkt.get(from..(from + len).min(self.pkt.len())).unwrap_or(&[]).into();
        self.push(Sub::Memory { bytes, at: 0, left: len });
    }

    /// A WP6 prefix packet's data as a sub-stream of the file: at its offset a count, a skip and the
    /// count's lengths; the data starts after the skip and is the sum of the lengths long.
    fn push_entry(&mut self, i: usize) {
        let Some((_, _, offset)) = self.wp6_entry(i) else {
            self.fail = true;
            return;
        };
        let d = self.data;
        let n = le16(d, offset) as i16;
        let skip = le32(d, offset + 2) as usize;
        let left = (0..n.max(0) as usize).map(|k| le32(d, offset + 6 + 4 * k) as usize).fold(0usize, |a, b| a.wrapping_add(b));
        if offset + skip > d.len() {
            self.fail = true;
            return;
        }
        let back = self.r.pos;
        self.r.pos = offset + skip;
        self.push(Sub::File { back, left });
    }

    // ------------------------------------------------------------------ writing

    /// Bytes as they are.
    fn raw(&mut self, s: &[u8]) {
        self.out.extend_from_slice(s);
    }

    /// A code: 0x1C, the name, 0x1F.
    fn code(&mut self, name: &str) {
        self.out.push(0x1c);
        self.out.extend_from_slice(name.as_bytes());
        self.out.push(0x1f);
    }

    /// Text through the character writer, a space only raising the pending count.
    fn text(&mut self, s: &[u8]) {
        for &c in s.iter().take_while(|&&c| c != 0) {
            if c == b' ' {
                self.pending += 1;
            } else {
                self.put(c);
            }
        }
    }

    /// A soft return's space, which also counts a line for line numbering.
    fn space(&mut self) {
        self.out.push(b' ');
        if self.line_flags & 1 != 0 {
            self.line_counter += 1;
        }
    }

    /// [hde] for an open centred heading.
    fn heading_end(&mut self, now: bool) {
        if now && self.hds_open && !self.in_header {
            self.code("hde");
        }
        self.hds_open = false;
    }

    /// The colon of an aligned tab: taken out again when the tab's text holds no space or code, else
    /// [;] written.
    fn colon_fix(&mut self) {
        let mut k = self.out.len();
        while k > 0 {
            k -= 1;
            let c = self.out[k];
            if c == 0 || c == b' ' || c == 0x1c {
                break;
            }
            if c == b':' && k > 0 && self.out[k - 1] == 0x1c {
                self.out.drain(k - 1..(k + 2).min(self.out.len()));
                return;
            }
        }
        self.code(";");
    }

    /// The end of a paragraph.
    fn para_end(&mut self) {
        if self.tab_colon {
            self.colon_fix();
            self.tab_colon = false;
        }
        if self.block == -1 {
            self.code("kpe");
            self.block = 0;
        }
        let indent = self.opt.indent;
        if indent != 0 && self.indent_flags & 1 != 0 {
            let n = ((self.left_margin - self.base_margin) / indent + 1).max(1);
            self.code(&format!("inm{n}"));
        }
        if indent != 0 && self.indent_flags & 2 != 0 {
            self.code("rm0");
        }
        self.indent_flags = 0;
        self.pending = 0;
        self.code("l");
        self.para_mark = self.out.len();
    }

    /// [kps] put back at the start of the paragraph.
    fn keep_start(&mut self) {
        let at = self.para_mark.min(self.out.len());
        self.out.splice(at..at, *b"\x1ckps\x1f");
        self.block = 1;
    }

    /// The print page number, then a paragraph end.
    fn page_number(&mut self) {
        self.pending = 0;
        if !self.cz_now && self.cbc != 1 && self.cbc != 2 {
            self.code("lea");
        } else {
            self.code("txn");
            self.code("lea");
        }
        let n = if !self.roman {
            format!("{}", self.page)
        } else if (1..=3999).contains(&self.page) {
            crate::word::roman(self.page as i64)
        } else {
            "?".to_string()
        };
        self.raw(n.as_bytes());
        if !self.cz_now {
            if self.cbc == 1 || self.cbc == 2 {
                self.code("cbn");
            }
        } else {
            self.code("cz");
        }
        self.para_end();
    }

    /// Whether the column count lets a page break through (columns on: one page in `column_count` breaks).
    fn page_counts(&mut self) -> bool {
        if !self.columns {
            return true;
        }
        self.column_at += 1;
        self.column_at > self.column_count
    }

    /// A hard page.
    fn hard_page(&mut self) {
        self.heading_end(true);
        if self.page_counts() {
            let (preserve, mark) = (self.opt.preserve_hard_pages, self.opt.mark_print_pages);
            if preserve && mark {
                self.column_at = 1;
                if self.tab_colon {
                    self.colon_fix();
                    self.tab_colon = false;
                }
                self.pending = 0;
                self.raw(b"\x1cl\x1f\x1csl-1\x1f");
                self.page += 1;
                self.page_number();
                self.after_page = true;
            } else if mark {
                self.column_at = 1;
                self.page += 1;
                self.page_number();
                self.after_page = true;
            } else if preserve {
                self.pending = 0;
                self.code("pg");
                self.after_page = true;
            }
        }
        if self.line_flags & 2 != 0 {
            self.line_counter = 1;
        }
    }

    /// One character of text: the paragraph start rules, the pending indent, tab, alignment and font
    /// codes, the pending space, then the character.
    fn put(&mut self, c: u8) {
        let indent = self.opt.indent;
        let mut new_para = false;
        if self.at_start {
            if !self.ptys && self.heading == 0 && !self.centre && !self.in_header {
                let one_tab = self.tabs_before == 1 && self.tab_lefts == 1;
                match self.opt.paragraph_style {
                    1 if self.blank_lines > 0 && self.tabs_before == 0 => {
                        new_para = true;
                        self.blank_lines -= 1;
                    }
                    2 if one_tab => new_para = true,
                    3 if self.blank_lines > 0 && one_tab => {
                        new_para = true;
                        self.blank_lines -= 1;
                    }
                    _ => {}
                }
                if new_para && self.opt.paragraph_style != 1 {
                    self.margin_release = false;
                    self.tab_pos = 0;
                    self.tabs_before = 0;
                    self.tab_lefts = 0;
                }
            }
            if self.blank_lines < 1 || self.after_page {
                if self.cp_set {
                    self.code(&format!("cp{}", self.cp));
                }
            } else {
                if self.opt.compress_skipped {
                    self.blank_lines = 1;
                }
                if !self.cp_set {
                    self.cp = 0;
                }
                self.cp = self.cp.max(self.blank_lines);
                self.code(&format!("cp{}", self.cp));
                self.code(&format!("sc{}:0", self.blank_lines));
            }
        }
        if new_para {
            if self.indent_pos != 0 {
                if indent != 0 {
                    self.code(&format!("inm{}", (self.indent_pos - self.base_margin) / indent + 1));
                }
                self.indent_pos = 0;
            }
            if self.right_indent != 0 {
                if indent != 0 {
                    self.code(&format!("rm{}", self.right_indent / indent));
                }
                self.right_indent = 0;
            }
            self.tab_pos = 0;
            self.first_margin = false;
            self.flush_right = false;
            self.centre = false;
            self.margin_release = false;
            self.pending = 0;
            self.code("p");
        } else if !self.at_start || !self.ptys {
            if self.indent_pos != 0 {
                if indent != 0 {
                    let n = (self.indent_pos - self.base_margin) / indent + 1;
                    self.code(&format!("inm{n}"));
                    if !self.margin_release && (!self.at_start || self.tab_pos == 0) {
                        self.code(&format!("{}{n}", if self.at_start { "taa" } else { "tas" }));
                    }
                }
                self.pending = 0;
                self.indent_pos = 0;
                self.first_margin = false;
            }
            if self.right_indent != 0 {
                if indent != 0 {
                    self.code(&format!("rm{}", self.right_indent / indent));
                }
                self.right_indent = 0;
            }
            if self.tab_pos != 0 {
                if indent != 0 {
                    let n = ((self.tab_pos - self.base_margin) / indent + 1).max(1);
                    let a = self.tab_align as char;
                    if self.tab_leader {
                        self.code(&format!("tas{n}{a}p\""));
                    } else if !self.at_start || self.tab_lefts >= 0 {
                        self.code(&format!("tas{n}{a}"));
                    } else {
                        self.code(&format!("taa{n}{a}"));
                    }
                }
                self.pending = 0;
                if self.tab_align.to_ascii_uppercase() != b'L' && !self.tab_colon {
                    self.code(":");
                    self.tab_colon = true;
                }
                self.aligned = true;
                self.tab_pos = 0;
                self.first_margin = false;
            }
            if self.flush_right {
                self.code(if self.tab_leader { "fr;p~\"." } else { "fr" });
                if !self.tab_colon {
                    self.code(":");
                    self.tab_colon = true;
                }
                self.aligned = true;
                self.flush_right = false;
            }
            if self.centre {
                self.code("hds");
                self.aligned = false;
                self.centre = false;
                self.hds_open = true;
            }
            if self.margin_release {
                self.code(">");
                self.margin_release = false;
            }
        } else {
            if self.indent_pos != 0 {
                self.tab_pos += self.indent_pos - self.base_margin;
            }
            if indent != 0 {
                let n = (self.tab_pos / indent + 1).max(1);
                self.code(&format!("inm{n}"));
                self.code(&format!("{}{n}", if self.at_start { "taa" } else { "tas" }));
            }
            self.pending = 0;
            self.tab_pos = 0;
            self.indent_pos = 0;
            self.first_margin = false;
        }
        self.at_start = false;
        self.after_page = false;
        if self.font != self.font_now {
            if self.soft_return {
                self.space();
                self.soft_return = false;
            }
            match self.font_now << 3 | self.font {
                10 | 0x22 => {
                    if self.font_flags & 4 == 0 {
                        self.code("cb");
                        self.code("wbcb");
                        self.cbc = 1;
                    } else {
                        self.code("cbi");
                        self.cbc = 2;
                    }
                    self.pending = 0;
                    self.cz_now = false;
                }
                0xc => {
                    match self.cbc {
                        0 => {
                            self.code("tx");
                            self.pending = 0;
                        }
                        1 => {
                            self.code("wb");
                            self.code("tx");
                        }
                        2 => self.code("txi"),
                        _ => {}
                    }
                    self.cbc = 0;
                    self.cz_now = false;
                }
                0x11 => {
                    if self.cbc == 1 {
                        self.code("wb");
                    } else {
                        self.code("txi");
                    }
                    self.code("cz");
                    self.cbc = 0;
                    self.cz_now = true;
                }
                0x14 => {
                    if self.cbc == 1 {
                        self.code("wb");
                        self.code("tx");
                    } else {
                        self.code("txi");
                    }
                    self.cbc = 0;
                    self.cz_now = false;
                }
                0x21 => {
                    self.code("cz");
                    self.pending = 0;
                    self.cz_now = true;
                }
                _ => {}
            }
            self.font_now = self.font;
        }
        // Not inside a style frame (frames are not ported): the soft page's page number, or the pending space.
        if self.soft_page && self.opt.mark_print_pages && self.page_counts() {
            self.column_at = 1;
            self.page += 1;
            self.page_number();
        } else if !self.soft_page && !self.soft_return {
            if self.pending > 0 {
                self.out.push(b' ');
            }
        } else {
            self.space();
        }
        if self.italic {
            self.code("fts~i");
            self.italic = false;
        }
        if self.bold {
            self.code("fts~b");
            self.bold = false;
        }
        self.out.push(c);
        self.pending = 0;
        self.soft_return = false;
        self.soft_page = false;
        self.soft_hyphen = false;
        self.hyphen_line = false;
        self.cp_set = false;
        self.last_char = c;
    }

    // ------------------------------------------------------------------ paragraphs

    /// The tokens up to the end of a paragraph: false when the stream ended.
    fn run_tokens(&mut self) -> bool {
        loop {
            let t = self.token();
            if !self.dispatch(t) {
                return !(t == EOF || t == END_SUB) && !self.fail;
            }
        }
    }

    /// One paragraph.
    fn paragraph(&mut self, first: bool) -> bool {
        self.at_start = true;
        self.tabs_before = 0;
        self.tab_lefts = 0;
        self.tab_pos = 0;
        self.tab_leader = false;
        self.indent_pos = 0;
        self.right_indent = 0;
        self.indent_flags = 0;
        self.soft_return = false;
        self.soft_page = false;
        if first {
            self.page = 0;
        }
        self.first_para = first;
        self.centre = false;
        self.margin_release = false;
        self.soft_hyphen = false;
        self.hyphen_line = false;
        if self.opt.cbc_courier {
            self.font_flags = self.font_lookahead();
        }
        let more = self.run_tokens();
        if self.at_start {
            self.blank_lines += 1;
        } else {
            self.blank_lines = 0;
        }
        self.cp -= 1;
        more
    }

    /// The font classes the rest of the paragraph's text is in, or-ed together.
    /// INFERENCE: the program keeps only the file position across this look; the port keeps the
    /// whole reading state (sub-streams too), so a note's text is not lost with Courier as CBC on.
    fn font_lookahead(&mut self) -> i32 {
        let (r, pkt) = (self.r.clone(), self.pkt.clone());
        let mut class = self.font;
        let mut flags = 0;
        loop {
            let t = self.token();
            match (self.format, t) {
                (_, EOF) => break,
                (1, 0x134 | 10 | 0xc) => break,
                (2, 0x215..=0x21a | 0x228..=0x22d) => break,
                (3, 0xfc | 0x43 | 0x44 | 0xfd | 0x101) => break,
                (1, 0x40 | 0x1bd | 0x168) | (2, 0x42 | 0x3a9 | 0x287) | (3, 0x41 | 0x83 | 0x1bd) => flags |= class,
                (1 | 3, 0x9c) => class = font_class(&self.cstr(0x11), true),
                (1 | 3, 0x17d) => {
                    if let Some(name) = self.font_name(self.pkt[0x1d] as i8 as i32) {
                        class = font_class(&name, true);
                    }
                }
                (2, 0x27f) => {
                    class = self.font_classes.get(le16(&self.pkt, 6) as usize).copied().unwrap_or(0);
                    if !self.opt.cbc_courier && class == 2 {
                        class = 4;
                    }
                    flags |= class;
                }
                _ => {}
            }
            if self.fail {
                break;
            }
        }
        self.r = r;
        self.pkt = pkt;
        flags
    }

    /// The packet from `at` up to a NUL.
    fn cstr(&self, at: usize) -> Vec<u8> {
        self.pkt.get(at..).unwrap_or(&[]).iter().take_while(|&&b| b != 0).copied().collect()
    }

    /// A WP5 font's name by its number (only 5.1 documents have the name offsets).
    fn font_name(&self, n: i32) -> Option<Vec<u8>> {
        let off = *self.font_offsets.get(usize::try_from(n).ok()?)? as usize;
        Some(self.font_names.get(off..)?.iter().take_while(|&&b| b != 0).copied().collect())
    }

    /// A note written after its paragraph: [tab7], its number (not for WP6), its text's paragraphs.
    fn note_out(&mut self, n: Note) {
        self.code("tab7");
        self.pending = 0;
        if self.format != 2 {
            self.text(format!("{}", n.number as i16).as_bytes());
        }
        let len = n.text.len();
        self.push(Sub::Memory { bytes: n.text, at: 0, left: len });
        while self.paragraph(false) {}
        self.para_end();
    }

    /// A note kept for the end of the paragraph, its number written here (a WP6 note
    /// keeps the text only). The notes of one paragraph share 0x800 bytes; a note past them is dropped.
    fn keep_note(&mut self, number: u16, text: Vec<u8>, write_number: bool) {
        let room = (text.len() as i32 + 10 + 3) & !3;
        if room > self.notes_room {
            return;
        }
        if write_number {
            self.text(format!("{}", number as i16).as_bytes());
        }
        self.notes_room -= room;
        self.notes.push(Note { number, text: text.into() });
    }

    /// The tokens until `end`, WP6 text written when `with_text`.
    fn skip_to(&mut self, end: u16, with_text: bool) {
        loop {
            let t = self.token();
            if t == end || t == EOF || self.fail {
                return;
            }
            if with_text && self.format == 2 && t == 0x42 {
                self.dispatch(0x42);
            }
        }
    }

    // ------------------------------------------------------------------ characters

    /// An extended character: set 4's quotes by the quote count, set 0 as the byte
    /// or "ASCII Code n", sets 1 to 12 through their maps. A character outside the maps writes the first byte of
    /// the last string again (O: only byte 1 of the shared buffer is cleared).
    fn extended(&mut self, set: u8, ch: u8) {
        let s: Vec<u8> = if set == 4 && (ch == 0x1b || ch == 0x1d) {
            self.quotes += 1;
            b"`".to_vec()
        } else if set == 4 && ch == 0x1c && self.closing_is_apostrophe() {
            b"'".to_vec()
        } else if set == 0 {
            if (0x20..=0x7e).contains(&ch) {
                vec![ch]
            } else {
                format!("ASCII Code {ch}").into_bytes()
            }
        } else if (1..=12).contains(&set) && (ch as usize) <= CSM_MAX[set as usize - 1] {
            let mut v = csm_maps()[set as usize - 1][ch as usize].clone();
            v.truncate(99);
            v
        } else {
            if self.stale != 0 {
                self.text(&[self.stale]);
            }
            return;
        };
        self.stale = s.first().copied().unwrap_or(0);
        self.text(&s);
    }

    /// Whether a closing single quote is an apostrophe: yes when no quote is open, or between two
    /// letters (WP6 text only); else the open quote count goes down.
    fn closing_is_apostrophe(&mut self) -> bool {
        if self.quotes == 0 {
            return true;
        }
        // The look-ahead reads into the packet buffer (O), so its first byte is the next token's.
        let r = self.r.clone();
        let t = self.token();
        self.r = r;
        if self.alpha_before && t == 0x42 && self.pkt[0].is_ascii_alphabetic() {
            return true;
        }
        self.quotes -= 1;
        false
    }

    /// The language codes (option +4 always on): US, EN, UK, OZ and CE [g2]; ES [fl-span][g1];
    /// any other [fl-lifg][g1].
    fn language(&mut self, code: [u8; 2]) {
        match &code {
            b"US" | b"EN" | b"UK" | b"OZ" | b"CE" => self.code("g2"),
            b"ES" => {
                self.code("fl-span");
                self.code("g1");
            }
            _ => {
                self.code("fl-lifg");
                self.code("g1");
            }
        }
    }

    /// The date: the time of the import in UTC, in the document's date form.
    fn date(&mut self, form: &[u8]) {
        let (y, m, d, h, mi, _) = crate::ebraille::utc_now();
        // Sakamoto's day of the week, 0 Sunday.
        let wd = {
            let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
            let yy = if m < 3 { y - 1 } else { y };
            ((yy + yy / 4 - yy / 100 + yy / 400 + t[m as usize - 1] + d as i64) % 7) as usize
        };
        let month = m as usize - 1;
        let s = date_text(form, y, month, d as i32, h as i32, mi as i32, wd);
        self.stale = s.first().copied().unwrap_or(self.stale);
        self.text(&s);
    }

    // ------------------------------------------------------------------ the dispatcher

    /// One token; false ends the paragraph.
    fn dispatch(&mut self, t: u16) -> bool {
        if self.fail {
            return false;
        }
        self.alpha_before = self.alpha_now;
        self.alpha_now = false;
        let p = |w: &Self, i: usize| w.pkt.get(i).copied().unwrap_or(0);
        match t {
            // Soft page, soft return, hard page.
            0xb | 0x154 => self.soft_page = true,
            0xd | 0xfa | 0xfb => self.soft_return = true,
            0xc | 0x44 | 0x101 | 0x1f5 | 0x208 | 0x21a | 0x22d => {
                self.hard_page();
                return false;
            }
            // Text.
            0x40 | 0x41 => {
                let c = p(self, 0);
                if c == b' ' {
                    self.pending += 1;
                } else {
                    self.put(c);
                }
            }
            0x42 => {
                let b = p(self, 0) as usize;
                let (set, ch) = (WP6_LOW[b * 2], WP6_LOW[b * 2 + 1]);
                if set != 0 {
                    self.extended(set, ch);
                } else if ch != b' ' {
                    self.put(b as u8);
                    self.alpha_now = (b as u8).is_ascii_alphabetic();
                } else {
                    self.pending += 1;
                }
            }
            0x43 | 0xfc => {
                self.aligned_end();
                return self.hard_return();
            }
            0xfd => {
                self.aligned_end();
                return self.soft_page_mark();
            }
            0x59 | 0x107 | 0x151 | 0x1e1 => self.put(b'-'),
            0x10a | 0x152 | 0x1e0 => {
                self.put(b'-');
                self.soft_return = true;
                self.hyphen_line = true;
            }
            0x153 => {
                self.put(b'-');
                self.soft_page = true;
                self.hyphen_line = true;
            }
            0x108 | 0x10b | 0x155 => {
                self.soft_return = true;
                self.soft_hyphen = true;
            }
            0x156 => {
                if !self.opt.mark_print_pages {
                    self.soft_hyphen = true;
                } else {
                    self.put(b'-');
                    self.hyphen_line = true;
                }
                self.soft_page = true;
            }
            0x13b | 0x1dd => self.pending += 1,
            0x148 | 0x1de => self.raw(&[0x1e]),
            // Hard returns.
            10 | 0x141 | 0x1e4 | 0x20d | 0x215 | 0x216 | 0x218 | 0x228 | 0x229 | 0x22b => return self.hard_return(),
            0x12b | 0x1e5 | 0x1e6 => {
                self.aligned_end();
                self.centre = false;
            }
            // Soft pages with page numbers.
            0x134 | 0x217 | 0x219 | 0x22a | 0x22c => return self.soft_page_mark(),
            // Extended characters.
            0x83 => self.extended(p(self, 2), p(self, 3)),
            0x168 | 0x3a9 => self.extended(p(self, 2), p(self, 1)),
            // Tabs and indents.
            0x84 => self.mac_tab(),
            0x169 => self.wp5_tab(),
            0x39b => self.wp6_tab(),
            0x85 => {
                self.indent_pos = (be16(&self.pkt, 2) as i32 * 0x32) / 3 + self.base_margin;
                self.indent(p(self, 1));
            }
            0x16a => {
                self.indent_pos = le16(&self.pkt, 6) as i16 as i32;
                self.indent(p(self, 1));
            }
            0x16e => {
                let indent = self.opt.indent;
                if indent != 0 {
                    if self.indent_flags & 1 != 0 {
                        self.code(&format!("inm{}", (self.left_margin - self.base_margin) / indent + 1));
                    }
                    if self.indent_flags & 2 != 0 {
                        self.code("rm0");
                    }
                }
                self.indent_flags = 0;
            }
            0x171 => self.margin(le16(&self.pkt, 8) as i16 as i32, true),
            0x24a => self.margin(le16(&self.pkt, 7) as i16 as i32, false),
            0x24b => {
                if self.rm0_once {
                    self.rm0_once = false;
                    self.code("rm0");
                }
            }
            0x90 => self.mac_tab_set(),
            // Attributes.
            0x86 => {
                let a = match p(self, 1) {
                    0 => 0xc,
                    1 => 8,
                    2 => 0xe,
                    10 => 6,
                    11 => 5,
                    0x12 => 0xf,
                    _ => 9,
                };
                if p(self, 2) == 1 {
                    self.attribute_on(a);
                } else {
                    self.attribute_off(a);
                }
            }
            0x16b | 0x3ab => self.attribute_on(p(self, 1)),
            0x16c | 0x3ac => self.attribute_off(p(self, 1)),
            // Block protect.
            0x87 | 0x16d => {
                if p(self, 1) != 0 {
                    self.block = -1;
                } else if self.block == 0 {
                    self.keep_start();
                }
            }
            0x28b => {
                if self.block == 0 {
                    self.keep_start();
                }
            }
            0x28c => self.block = -1,
            // Centred and flush right lines.
            0x92 => {
                if p(self, 5) != 1 {
                    self.heading_close();
                } else {
                    self.heading_open();
                }
            }
            0x176 => match p(self, 5) {
                0 | 1 | 3 | 4 => self.heading_close(),
                2 => self.heading_open(),
                _ => {}
            },
            0x253 => match p(self, 7) {
                0 | 1 | 3 | 4 | 5 => self.heading_close(),
                2 => self.heading_open(),
                _ => {}
            },
            // Fonts.
            0x9c => self.font = font_class(&self.cstr(0x11), self.opt.cbc_courier),
            0x17d => {
                if let Some(name) = self.font_name(p(self, 0x1d) as i8 as i32) {
                    self.font = font_class(&name, self.opt.cbc_courier);
                }
            }
            0x27f => {
                self.font = self.font_classes.get(le16(&self.pkt, 6) as usize).copied().unwrap_or(0);
                if !self.opt.cbc_courier && self.font == 2 {
                    self.font = 4;
                }
            }
            // Page numbers.
            0xb5 => {
                let v = be16(&self.pkt, 8);
                self.roman = v & 0x8000 != 0;
                self.page = (v & 0x7fff) as i32 - self.first_para as i32;
            }
            0x196 => {
                let v = le16(&self.pkt, 6);
                self.roman = v & 0x8000 != 0;
                self.page = (v & 0x7fff) as i32 - self.first_para as i32;
            }
            0x2c9 => self.page = le16(&self.pkt, 9) as i16 as i32,
            0x2d3 => self.roman = matches!(p(self, 8), 3 | 4),
            // Languages.
            0xc2 => match be16(&self.pkt, 8) {
                0 => self.language(*b"US"),
                8 => self.language(*b"ES"),
                _ => self.language(*b"FR"),
            },
            0x1a3 => self.language([p(self, 6), p(self, 7)]),
            0x281 => self.language([p(self, 7), p(self, 8)]),
            // Notes.
            0xcf | 0xd0 => {
                let len = (be16(&self.pkt, 2) as i16 as i32 - 0x2b).max(0) as usize;
                let text = self.pkt.get(0x2b..0x2b + len).unwrap_or(&[]).to_vec();
                self.keep_note(be16(&self.pkt, 0xd), text, true);
            }
            0x1af | 0x1b0 => {
                let start = if p(self, 1) == 0 { 0x13 + p(self, 7) as i8 as isize * 2 } else { 0xb } as usize;
                let len = (le16(&self.pkt, 2) as i16 as isize - start as isize).max(0) as usize;
                let text = self.pkt.get(start..start + len).unwrap_or(&[]).to_vec();
                self.keep_note(le16(&self.pkt, 5), text, true);
            }
            0x2c3 | 0x2c5 => self.wp6_note(le16(&self.pkt, 6) as usize),
            // Headers and footers A.
            0x1ab | 0x1ad => {
                if p(self, 0xb) != 0 {
                    let (s, e) = if t == 0x1ab { ("tls", "tle") } else { ("rfs", "rfe") };
                    self.code(s);
                    let len = (le16(&self.pkt, 2) as i16 as isize - 0x16).max(0) as usize;
                    self.push_packet(0x16, len);
                    self.in_header = true;
                    while self.run_tokens() {}
                    self.in_header = false;
                    self.code(e);
                }
            }
            0x2bd | 0x2bf => {
                if p(self, 10) != 0 {
                    let (s, e) = if t == 0x2bd { ("tls", "tle") } else { ("rfs", "rfe") };
                    self.code(s);
                    self.push_entry(le16(&self.pkt, 6) as usize);
                    self.in_header = true;
                    while self.run_tokens() {}
                    self.in_header = false;
                    self.code(e);
                }
            }
            0x1b8 => {
                let len = (le16(&self.pkt, 2) as i16 as isize - 5).max(0) as usize;
                self.push_packet(5, len);
                loop {
                    let t = self.token();
                    if t == 0 || self.fail {
                        break;
                    }
                    if t == END_SUB || t == EOF {
                        self.fail = true;
                        break;
                    }
                }
                while self.run_tokens() {}
            }
            0x1be => {
                let len = (le16(&self.pkt, 2) as i16 as isize - 0x15).max(0) as usize;
                self.push_packet(0x15, len);
                self.run_tokens();
            }
            // Dates.
            0x1bd => {
                let form = self.cstr(4);
                self.date(&form);
            }
            0xdd => {
                let at = p(self, 0xf) as i8 as isize + 0x11;
                let n = p(self, (at - 1).max(0) as usize) as i8;
                let form: Vec<u8> = self.pkt.get(at.max(0) as usize..).unwrap_or(&[]).iter().take(n.max(0) as usize).take_while(|&&b| b != 0).copied().collect();
                self.date(&form);
            }
            // Comments starting "$": embedded codes.
            0x1c1 => {
                let len = le16(&self.pkt, 2) as i16;
                if len > 5 && p(self, 4) == 0 && p(self, 5) == b'$' {
                    let end = (len as usize).min(self.pkt.len());
                    let s = self.pkt[5..end].to_vec();
                    self.embedded(&s);
                }
            }
            0x27a => self.wp6_comment(),
            0x1c2 => self.cond_page(p(self, 4) as i32 + 1),
            0x284 => self.cond_page(p(self, 7) as i32),
            0x1c5 => {
                self.code("ptys4");
                self.ptys = true;
            }
            0x15a => {
                if self.opt.indent != 0 {
                    self.code("ptye");
                    self.code("ind1");
                }
                self.ptys = false;
            }
            0x12f => {
                self.columns = true;
                self.column_at = 1;
            }
            0x130 => self.columns = false,
            0x181 => self.column_count = (p(self, 0x65) as i8 as i32) & 0x1f,
            // Outlines and paragraph numbers.
            0x1d6 | 0x200 | 0x222 => {
                self.code("ee~outline.");
                self.outline = 0;
            }
            0x1d9 | 0x21e => {
                self.outline_up();
                self.code("leaf");
                self.outline_level_code();
            }
            0x1db => {
                self.outline_up();
                self.hard_page();
                self.outline_reset();
            }
            0x1d5 | 0x206 => self.outline_reset(),
            0x201 | 0x221 => {
                self.outline_up();
                self.hard_page();
                self.outline_level_code();
            }
            0x21c => {
                self.outline_reset();
                self.outline_level_code();
            }
            0x1d4 | 0x207 | 0x21b => self.outline_level_code(),
            0x18b | 0x28f => {
                self.code("es~outline.");
                self.outline = 1;
            }
            // Line numbering.
            0x260 => {
                let off = if p(self, 4) & 0x80 == 0 { 7 } else { 10 };
                self.line_flags = p(self, off + 7);
                self.line_counter = p(self, off + 10) as i8 as i32;
                self.line_every = p(self, off + 0xc);
            }
            // Styles.
            0x1d0 | 0x1d1 | 0x1d2 => {
                if self.opt.styles {
                    let len = le16(&self.pkt, 2) as i16 as isize;
                    let name = |w: &Self, at: usize, less: isize| w.pkt.get(at..).unwrap_or(&[]).iter().take((len - less).max(0) as usize).copied().collect::<Vec<u8>>();
                    match t {
                        0x1d0 => self.style_on(&name(self, 0x10, 0x11)),
                        0x1d1 => self.style_off(&name(self, 0x16, 0x17)),
                        _ => {
                            let n = name(self, 7, 8);
                            self.style_on(&n);
                            self.style_off(&n);
                        }
                    }
                    self.skip_to(0x1d3, false);
                }
            }
            0x305 | 0x309 => {
                if self.opt.styles {
                    let n = self.wp6_style_name(le16(&self.pkt, 6) as usize);
                    self.style_on(&n);
                    self.skip_to(if t == 0x305 { 0x306 } else { 0x30c }, true);
                    if self.in_outline_style {
                        let c = self.out.last().copied().unwrap_or(0);
                        if !(0x1f..=0x20).contains(&c) {
                            self.out.push(b' ');
                        }
                    }
                }
            }
            0x307 | 0x30d => {
                if self.opt.styles {
                    if !self.in_outline_style {
                        let n = self.wp6_style_name(le16(&self.pkt, 6) as usize);
                        self.style_off(&n);
                    }
                    self.skip_to(if t == 0x307 { 0x308 } else { 0x30e }, false);
                    if self.in_outline_style && !matches!(self.peek(100), 0x305 | 0x309) {
                        self.code("ee~outline.");
                        self.in_outline_style = false;
                    }
                }
            }
            0x30f => {
                if self.opt.styles {
                    self.skip_to(0x310, true);
                }
            }
            // The end of the file, the end of a sub-stream.
            EOF => {
                if !self.at_start {
                    self.para_end();
                }
                return false;
            }
            END_SUB => return false,
            _ => {}
        }
        true
    }

    /// The colon and centred-heading steps before a line end (the 0x43, 0xfc, 0xfd and 0x12b paths).
    fn aligned_end(&mut self) {
        if !self.at_start && self.aligned && self.tab_colon {
            self.colon_fix();
            self.tab_colon = false;
        }
        self.heading_end(!self.aligned && !self.at_start);
    }

    /// A hard return: [txi] after inline CBC, [hde], the paragraph end, the line number.
    fn hard_return(&mut self) -> bool {
        if self.cbc == 2 {
            self.code("txi");
            self.cbc = 0;
            self.font_now = self.font;
        }
        self.heading_end(!self.at_start);
        if !self.at_start {
            self.para_end();
        }
        if self.line_flags & 1 != 0 {
            if self.line_flags & 4 != 0 && matches!(self.peek(100), 0x20d | 0x22b | 0x215) {
                return false;
            }
            // INFERENCE: an interval of 0 numbers no line (the program divides by it).
            if self.line_every != 0 && self.line_counter % self.line_every as i8 as i32 == 0 {
                let n = self.line_counter;
                self.line_counter += 1;
                self.raw(format!("{n}").as_bytes());
                self.code(">");
            }
        }
        false
    }

    /// A soft page that can carry a page number (the 0x134 path).
    fn soft_page_mark(&mut self) -> bool {
        if self.cbc == 2 {
            self.code("txi");
            self.cbc = 0;
            self.font_now = self.font;
        }
        if !self.opt.mark_print_pages || !self.page_counts() {
            if !self.at_start {
                self.para_end();
            }
        } else {
            self.column_at = 1;
            self.page += 1;
            self.page_number();
            self.after_page = true;
        }
        false
    }

    fn indent(&mut self, flags: u8) {
        if flags & 1 == 0 {
            self.indent_flags |= 1;
        } else {
            self.right_indent = self.indent_pos;
            self.indent_flags |= 3;
        }
    }

    /// A left margin (WP5 0x171 writes [imn<n>][rm0], WP6 0x24a [inm<n>]); the first one sets the base.
    fn margin(&mut self, m: i32, wp5: bool) {
        if self.first_margin {
            self.first_margin = false;
            self.left_margin = m;
            self.base_margin = m;
            return;
        }
        self.left_margin = m;
        if self.opt.indent == 0 {
            return;
        }
        let n = (self.left_margin - self.base_margin) / self.opt.indent + 1;
        if wp5 {
            self.code(&format!("imn{n}"));
            self.code("rm0");
        } else {
            self.code(&format!("inm{n}"));
        }
    }

    fn tab_reset(&mut self) {
        self.flush_right = false;
        self.centre = false;
        self.margin_release = false;
        self.tab_pos = 0;
    }

    /// A WP5 tab, indent or alignment (0x169).
    fn wp5_tab(&mut self) {
        let f = self.pkt[1];
        self.tab_leader = f & 0x10 != 0;
        self.tab_reset();
        if self.at_start {
            self.tabs_before += 1;
        }
        let pos = le16(&self.pkt, 4) as i16 as i32;
        match f & 0xe8 {
            0 => {
                if self.at_start {
                    self.tab_lefts += 1;
                }
                self.tab_pos = pos;
                self.tab_align = b'L';
            }
            0x48 => {
                self.tab_pos = pos;
                self.tab_align = b'R';
            }
            0x60 => self.flush_right = true,
            0x80 => {
                if self.at_start {
                    self.tab_lefts -= 1;
                }
                self.tab_pos = pos;
                self.tab_align = b'L';
            }
            0xe0 => self.centre = !self.in_header,
            _ => {}
        }
    }

    /// A WP6 tab, indent or alignment (0x39b).
    fn wp6_tab(&mut self) {
        let f = self.pkt[1];
        self.tab_leader = f & 2 != 0;
        self.tab_reset();
        let pos = le16(&self.pkt, 7) as i16 as i32;
        let s = self.at_start;
        match f & 0xf8 {
            0 => {
                if s {
                    self.tabs_before += 1;
                    self.tab_lefts -= 1;
                }
                self.tab_pos = pos;
                self.tab_align = b'L';
            }
            8 | 0x20 => self.tabs_before += s as i32,
            0x10 => {
                if s {
                    self.tabs_before += 1;
                    self.tab_lefts += 1;
                }
                self.tab_pos = pos;
                self.tab_align = b'L';
            }
            0x30 => {
                self.indent_flags |= 1;
                self.indent_pos = pos;
            }
            0x38 => {
                self.indent_flags |= 3;
                self.indent_pos = pos;
                self.right_indent = pos;
            }
            0x40 => self.centre = !self.in_header,
            0x50 => {
                self.tabs_before += s as i32;
                self.tab_pos = pos;
                self.tab_align = b'C';
            }
            0x80 => self.flush_right = true,
            0x90 | 0xd0 => {
                self.tabs_before += s as i32;
                self.tab_pos = pos;
                self.tab_align = b'R';
            }
            _ => {}
        }
    }

    /// A Macintosh tab (0x84).
    fn mac_tab(&mut self) {
        if self.at_start {
            self.tabs_before += 1;
        }
        let (a, b) = (self.pkt[1], self.pkt[2]);
        self.tab_reset();
        match (a, b) {
            (1, 1) => self.centre = !self.in_header,
            (0, 0) | (6, 2) => {
                if self.at_start {
                    self.tab_lefts += 1;
                }
                self.margin_release = true;
            }
            (2, 2) => {
                self.flush_right = true;
                self.tab_leader = false;
            }
            (2, 0x22) => {
                self.flush_right = true;
                self.tab_leader = true;
            }
            _ => self.tab_leader = false,
        }
    }

    /// A Macintosh tab set (0x90): the second table's stops as [stb<n><L|C|R|D><cell>], [ctb] for a
    /// clear.
    fn mac_tab_set(&mut self) {
        let mut left = be16(&self.pkt, 2) as i32;
        let pkt = self.pkt.clone();
        let at = tab_table(self, &pkt, 4, &mut left, false);
        tab_table(self, &pkt, at, &mut left, true);
    }

    fn attribute_on(&mut self, a: u8) {
        if self.soft_return {
            self.space();
            self.soft_return = false;
        }
        match a {
            8 => self.italic = true,
            0xc => self.bold = true,
            _ => {}
        }
    }

    fn attribute_off(&mut self, a: u8) {
        match a {
            8 => {
                self.code("fte~i");
                self.italic = false;
            }
            0xc => {
                self.code("fte~b");
                self.bold = false;
            }
            _ => {}
        }
    }

    fn heading_open(&mut self) {
        if self.heading == 0 && !self.in_header {
            self.heading = 2;
            self.para_end();
            self.code("hds");
        }
    }

    fn heading_close(&mut self) {
        if self.heading == 2 {
            self.heading = 0;
            self.code("hde");
            self.para_end();
        }
    }

    /// A conditional end of page: [cp<n>] before the next text, the largest asked for.
    fn cond_page(&mut self, n: i32) {
        if !self.cp_set {
            self.cp = 0;
        }
        self.cp_set = true;
        self.cp = self.cp.max(n);
    }

    fn outline_up(&mut self) {
        if self.outline == 3 || self.outline == 2 {
            self.outline = 1;
        }
    }

    fn outline_reset(&mut self) {
        self.outline_level = 0;
        self.outline = 2;
    }

    fn outline_level_code(&mut self) {
        self.outline_level += 1;
        self.code(&format!("hl{}", self.outline_level));
        self.outline = 3;
    }

    /// Embedded codes in a "$" comment: "$" starts a code, a space or "`" ends it, runs of spaces
    /// are one.
    fn embedded(&mut self, s: &[u8]) {
        let mut in_code = false;
        let mut i = 0;
        while i < s.len() && s[i] != 0 {
            let c = s[i];
            i += 1;
            match c {
                b' ' => {
                    self.put(if in_code { 0x1f } else { b' ' });
                    in_code = false;
                    while s.get(i) == Some(&b' ') {
                        i += 1;
                    }
                }
                b'$' => {
                    self.put(0x1c);
                    in_code = true;
                }
                b'`' => {
                    self.put(if in_code { 0x1f } else { b'`' });
                    in_code = false;
                }
                _ => self.put(c),
            }
        }
        if in_code {
            self.put(0x1f);
        }
    }

    /// A WP6 comment (0x27a): its prefix packet's text when it starts "$" (at most 100 bytes, the last cut).
    fn wp6_comment(&mut self) {
        let len = le16(&self.pkt, 2) as i16;
        if len <= 0xb || self.pkt[5] != 1 || self.pkt[10] != 1 {
            return;
        }
        let Some((_, size, offset)) = self.wp6_entry(le16(&self.pkt, 6) as usize) else { return };
        let n = size.min(100);
        let Some(b) = self.data.get(offset..offset + n) else { return };
        if b.first() != Some(&b'$') {
            return;
        }
        let s = b[..n.max(1) - 1].to_vec();
        self.embedded(&s);
    }

    /// A WP6 note's text from its prefix packet, kept without a number.
    fn wp6_note(&mut self, i: usize) {
        let Some((_, _, offset)) = self.wp6_entry(i) else {
            self.fail = true;
            return;
        };
        let d = self.data;
        let n = le16(d, offset) as i16;
        let skip = le32(d, offset + 2) as usize;
        let len = (0..n.max(0) as usize).map(|k| le32(d, offset + 6 + 4 * k) as u16).fold(0u16, |a, b| a.wrapping_add(b)) as i16;
        let len = len.max(0) as usize;
        match d.get(offset + skip..offset + skip + len) {
            Some(t) => self.keep_note(0, t.to_vec(), false),
            None => self.fail = true,
        }
    }

    /// A style's name for the WP6 style codes: "Heading <n>" for the heading types, "hl<n>" for the
    /// outline levels, else the set 0 characters of its name; "Style<n>" when it cannot be read.
    fn wp6_style_name(&self, i: usize) -> Vec<u8> {
        let fallback = format!("Style{i}").into_bytes();
        let Some((_, size, offset)) = self.wp6_entry(i) else { return fallback };
        let Some(b) = self.data.get(offset..offset + size.min(100)) else { return fallback };
        let w = |k: usize| le16(b, 0x20 + 2 * k);
        let w0 = w(0);
        if (0xc4..0xc9).contains(&w0) && w(1) == 0 && w(2) == w0 && w(3) == 0 {
            return format!("Heading {}", w0 - 0xc3).into_bytes();
        }
        if (0xb4..=0xbb).contains(&w0) {
            return format!("hl{}", w0 - 0xb3).into_bytes();
        }
        let mut name = Vec::new();
        let mut k = 0;
        while 0x20 + 2 * k + 1 < b.len() && name.len() < 99 {
            let v = w(k);
            if v == 0 {
                break;
            }
            // O: a mapped character's string is written where the next character goes and cut there, so only
            // set 0 characters remain.
            if v >> 8 == 0 {
                name.push((v & 0xff) as u8);
            }
            k += 1;
        }
        name.truncate(99);
        name
    }

    /// A style's start: an outline level "hl.." as [es~outline.][hl<n>], any other as es~ with the
    /// name, spaces as "_", and "." (O: in the 8-bit form the es~ code is closed before the name, so the name and
    /// "." follow it with a stray 0x1F; StylesBasedImport has no control, so this is not reached from the dialog).
    fn style_on(&mut self, name: &[u8]) {
        if name.starts_with(b"hl") {
            if !self.in_outline_style {
                self.code("es~outline.");
                self.in_outline_style = true;
            }
            self.code(&String::from_utf8_lossy(name));
            return;
        }
        self.code("es~");
        self.raw(&name.iter().map(|&c| if c == b' ' { b'_' } else { c }).collect::<Vec<_>>());
        // INFERENCE: the "." is written (the call's third argument is not in the decompile).
        self.raw(b".\x1f");
    }

    /// A style's end: [\ee~] (O, the backslash as in the program), the name, ".", 0x1F.
    fn style_off(&mut self, name: &[u8]) {
        self.code("\\ee~");
        self.raw(&name.iter().map(|&c| if c == b' ' { b'_' } else { c }).collect::<Vec<_>>());
        self.raw(b".\x1f");
    }
}

/// A variable-length function's id: subfunction 0's id plus the subfunction, or the id past the count.
fn var_id(count: &[u8; 48], base: &[u16; 48], over: Option<&[u16; 48]>, b: u8, sub: u8) -> u16 {
    let i = b.wrapping_add(0x30) as usize;
    if i >= 48 {
        return UNKNOWN_SUB;
    }
    if sub < count[i] {
        base[i] + sub as u16
    } else {
        over.map_or(UNKNOWN_SUB, |o| o[i])
    }
}

/// One table of a Macintosh tab set: 0x80 and 0x81 clear ([ctb]), 0xFF ends it, a byte up to 0x80
/// is a stop (type low 4 bits, position next), above it a run of 0x100 - b stops each a step further.
fn tab_table(w: &mut Wp, pkt: &[u8], mut at: usize, left: &mut i32, emit: bool) -> usize {
    let (mut kind, mut last, mut n) = (0usize, 0i32, 1i32);
    loop {
        let l = *left;
        *left -= 1;
        if l < 1 {
            return at;
        }
        let b = pkt.get(at).copied().unwrap_or(0xff);
        at += 1;
        match b {
            0x80 | 0x81 => {
                if emit {
                    w.code("ctb");
                }
            }
            0xff => return at,
            _ => {
                if *left > 3 {
                    if emit {
                        let pos = (be16(pkt, at) as i16 as i32 * 0x32) / 3;
                        if b < 0x81 {
                            kind = (b & 0xf) as usize;
                            last = pos;
                            n += stop(w, n, kind, last);
                        } else {
                            let mut p = last;
                            for _ in 0..(0x100 - b as i32) {
                                p += pos;
                                n += stop(w, n, kind, p);
                            }
                        }
                    }
                    *left -= 4;
                    at += 4;
                }
            }
        }
    }
}

/// One tab stop code: its cell (position / indent, 1 to 40) and its type letter.
fn stop(w: &mut Wp, n: i32, kind: usize, pos: i32) -> i32 {
    let indent = w.opt.indent;
    let cell = if indent != 0 { pos / indent } else { 0 };
    let cell = if (0..=0x28).contains(&cell) { cell } else { 0 };
    if kind < 4 && cell != 0 {
        w.code(&format!("stb{n}{}{cell}", b"LCRD"[kind] as char));
        1
    } else {
        0
    }
}

/// The date text of a WordPerfect date form: codes 1-9 and 0 (also as control bytes) for the day,
/// month, year, hour, minute and am/pm; "%" or "$" before a code pads it ("$" with spaces, "%" with zeros) and
/// shortens names; other bytes as they are.
fn date_text(form: &[u8], y: i64, month: usize, d: i32, h: i32, mi: i32, wd: usize) -> Vec<u8> {
    let s = |i: usize| DATE_STRINGS[i].as_bytes().to_vec();
    let (month_name, month_short) = (s(4 + 2 * month), s(5 + 2 * month));
    let (day_name, day_short) = (s(28 + 2 * wd), s(29 + 2 * wd));
    let mut out = Vec::new();
    let mut prev = 0x20u8;
    let num = |v: i64, prev: u8, width: usize| -> Vec<u8> {
        match prev {
            b'$' => format!("{v:>width$}"),
            b'%' => format!("{v:0>width$}"),
            _ => format!("{v}"),
        }
        .into_bytes()
    };
    for &c in form.iter().take_while(|&&c| c != 0) {
        let modded = prev == b'%' || prev == b'$';
        let piece: Option<Vec<u8>> = match c {
            1 | b'1' => Some(num(d as i64, prev, 2)),
            2 => Some(day_name.clone()),
            3 => Some(day_short.clone()),
            4 | b'2' => Some(num(month as i64 + 1, prev, 2)),
            5 => Some(month_name.clone()),
            6 => Some(month_short.clone()),
            7 | b'5' => Some(num(y % 100, prev, 2)),
            9 | b'4' => Some(num(y, prev, 4)),
            10 | b'8' => Some(num(if h % 12 == 0 { 12 } else { (h % 12) as i64 }, prev, 2)),
            11 | b'7' => Some(num(h as i64, prev, 2)),
            12 | b'9' => Some(num(mi as i64, prev, 2)),
            14 | b'0' => Some(if h < 12 { s(2) } else { s(3) }),
            15 => Some(Vec::new()),
            0x10 => Some(b"/".to_vec()),
            0x11 => Some(b":".to_vec()),
            0x12 | 0x15 | 0x16 => Some(b"?".to_vec()),
            b'$' | b'%' => Some(Vec::new()),
            b'3' => Some(if modded { month_short.clone() } else { month_name.clone() }),
            b'6' => Some(if modded { day_short.clone() } else { day_name.clone() }),
            _ => None,
        };
        match piece {
            Some(p) => out.extend_from_slice(&p),
            None => {
                if modded {
                    out.push(prev);
                }
                out.push(c);
            }
        }
        prev = c;
    }
    match prev {
        2 => out.push(b'%'),
        1 => out.push(b'$'),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(b: &[u8]) -> String {
        String::from_utf8_lossy(b).replace('\x1c', "[").replace('\x1f', "]")
    }

    #[test]
    fn wordperfect5_text_codes_header_and_note() {
        let got = import(include_bytes!("../tests/samples/wordperfect5.wp"), &Options::default()).unwrap();
        assert_eq!(
            shown(&got),
            "[g2][tls]Head[tle]Hello [fts~b]big[fte~b] and [fts~i]slant[fte~i].[l]Caf&ss1x[l][ind5][tab7]1Note[l][ind]End[l]"
        );
    }

    #[test]
    fn wordperfect6_prefix_header_quote_and_note() {
        let got = import(include_bytes!("../tests/samples/wordperfect6.wpd"), &Options::default()).unwrap();
        assert_eq!(shown(&got), "[g2][tls]Top[tle]Hi [fts~b]bold[fte~b][l]'s[l][ind5][tab7]fn[l][ind]");
    }

    #[test]
    fn wordperfect_mac_text_attributes_character_and_note() {
        // A WordPerfect Macintosh 2.x file (file type 0x2c, major 2) made from the Macintosh tokenizer's tables: text
        // (0x41), the attribute group C3 (0 bold, 1 italic), the extended character C0 (set 1 char 23), the hard
        // return 0x80 (0x43) and a note (D6 0, 0xcf: its number at 0x0d, its text from 0x2b).
        let got = import(include_bytes!("../tests/samples/wordperfect-mac.wp"), &Options::default()).unwrap();
        assert_eq!(shown(&got), "[g2]Hi [fts~b]bold[fte~b] and [fts~i]slant[fte~i].[l]Caf&ss[l]x1[l][ind5][tab7]1Note[l][ind]End[l]");
    }

    #[test]
    fn blank_lines_start_a_paragraph() {
        // Paragraph style Skipped Line: one blank line before text gives [p]; each further one is kept as a skipped
        // line ([cp<n>][sc<n>:0], one with Compress skipped lines).
        let start = &include_bytes!("../tests/samples/wordperfect5.wp")[..0x20];
        let run = |body: &[u8], opt: &Options| shown(&import(&[start, body].concat(), opt).unwrap());
        assert_eq!(run(b"One\x0a\x0aTwo\x0a", &Options::default()), "[g2]One[l][p]Two[l]");
        assert_eq!(run(b"One\x0a\x0a\x0a\x0aTwo\x0a", &Options::default()), "[g2]One[l][cp1][sc1:0][p]Two[l]");
        let full = Options { compress_skipped: false, ..Options::default() };
        assert_eq!(run(b"One\x0a\x0a\x0a\x0aTwo\x0a", &full), "[g2]One[l][cp2][sc2:0][p]Two[l]");
    }

    #[test]
    fn compound_file_stream_is_read() {
        use std::io::Write;
        let mut cf = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
        cf.create_stream("/PerfectOffice_MAIN").unwrap().write_all(include_bytes!("../tests/samples/wordperfect6.wpd")).unwrap();
        cf.flush().unwrap();
        let bytes = cf.into_inner().into_inner();
        let got = import(&bytes, &Options::default()).unwrap();
        assert!(shown(&got).starts_with("[g2][tls]Top[tle]"));
    }

    #[test]
    fn refused_files() {
        assert_eq!(import(b"not a WordPerfect file", &Options::default()), Err(FAILED.to_string()));
        // A password (encryption word not 0).
        let mut doc = include_bytes!("../tests/samples/wordperfect5.wp").to_vec();
        doc[12] = 1;
        assert!(import(&doc, &Options::default()).is_err());
    }

    #[test]
    fn character_maps_have_their_lines() {
        for (i, m) in csm_maps().iter().enumerate() {
            assert!(m.iter().all(|s| !s.is_empty()) || i == 11, "wpset{:03}.csm", i + 1);
        }
        assert_eq!(csm_maps()[0][23], b"&ss");
    }

    /// A large document from the specification text (ignored: run by name to measure).
    #[test]
    #[ignore]
    fn large_document() {
        let text = std::fs::read(std::env::var("MASTER_MD").expect("MASTER_MD names the sample text")).unwrap();
        let mut doc = include_bytes!("../tests/samples/wordperfect5.wp")[..0x20].to_vec();
        while doc.len() < 20_000_000 {
            for &b in &text {
                doc.push(match b {
                    b'\n' => 0x0a,
                    0x20..=0x7e => b,
                    _ => b' ',
                });
            }
        }
        let t = std::time::Instant::now();
        let got = import(&doc, &Options::default()).unwrap();
        eprintln!("{} bytes in, {} bytes out, {:?}", doc.len(), got.len(), t.elapsed());
    }
}
