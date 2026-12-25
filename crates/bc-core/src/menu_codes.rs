//! What the Layout menu's code items insert, by command id, and the code vocabulary for Layout, Code List (shared by
//! the desktop program and the web build). With a selection:
//! - a text item (a code, a sign, the hard space) first asks REPLACE_QUESTION (No and Yes); No leaves the text as it
//!   is, Yes deletes the selection and puts the item in its place;
//! - a pair puts its first part at the start of the selection and its second at its end, and the same text stays
//!   selected between them (`pair_selection`);
//! - an each-word item goes before every word inside the selection and at its start (`each_word_places`).
//!
//! Without a selection an item goes in at the caret with the caret after it; a pair leaves the caret between its
//! two parts.

/// Asked before a text item replaces the selection.
pub const REPLACE_QUESTION: &str = crate::mark!("Are you sure you want to delete the selected text and replace it with the code you've just chosen?");

pub enum Insert {
    Text(&'static str),
    Pair(&'static str, &'static str),
    /// Put before every word inside the selection and at its start (Grade 1 in math, Grade 1 with letter sign: each is
    /// for the next word only).
    EachWord(&'static str),
    /// A code put before the selection, which stays as it is.
    Before(&'static str),
    /// Taken from the Global, Shortcut Preferences settings or from the document.
    Setting(Dynamic),
}

pub enum Dynamic {
    Grade0,
    Cbc,
    FlushRightLeader,
    NewPage,
    NewReferencePage,
    TerminationSign,
    HardSpace,
}

pub fn insert(id: i32) -> Option<Insert> {
    use Insert::*;
    Some(match id {
        // Translation Codes
        1701 => Setting(Dynamic::Grade0),
        1702 => Text("[tx][g1]"),
        1703 => Text("[tx][g2]"),
        1704 => Setting(Dynamic::Cbc),
        1705 => Text("[g1][fl-span]"),
        1706 => Text("[g1][fl-lifg]"),
        // Character Codes
        1801 => Text("&+"),
        1802 => Setting(Dynamic::TerminationSign),
        1803 => Setting(Dynamic::HardSpace),
        1804 => Pair("[:]", "[;]"),
        // Line Codes
        1901 => Text("[l]"),
        1902 => Text("[sk1]"),
        1903 => Text("[skn]"),
        1904 => Pair("[hds]", "[hde]"),
        1905 => Text("[fr]"),
        1906 => Setting(Dynamic::FlushRightLeader),
        1907 => Text("[l][run]"),
        1908 => Text("[svsbl0]"),
        1909 => Text("[svsbl1]"),
        1910 => Text("[p]"),
        // Left Margin 1 2 3 4 5 7 9 11 13
        2001 => Text("[ind1]"),
        2002 => Text("[ind2]"),
        2003 => Text("[ind3]"),
        2004 => Text("[ind4]"),
        2005 => Text("[ind5]"),
        2006 => Text("[ind7]"),
        2007 => Text("[ind9]"),
        2008 => Text("[ind11]"),
        2009 => Text("[ind13]"),
        // Right Margin 0 1 2 4 6
        2101 => Text("[rm0]"),
        2102 => Text("[rm1]"),
        2103 => Text("[rm2]"),
        2104 => Text("[rm4]"),
        2105 => Text("[rm6]"),
        // Runover Offset 0 1 2 3 4 5 6 8 10
        2201 => Text("[ptye]"),
        2202 => Text("[ptys1]"),
        2203 => Text("[ptys2]"),
        2204 => Text("[ptys3]"),
        2205 => Text("[ptys4]"),
        2206 => Text("[ptys5]"),
        2207 => Text("[ptys6]"),
        2208 => Text("[ptys8]"),
        2209 => Text("[ptys10]"),
        // Math Codes
        2301 => Pair("[tcs]", "[tce]"),
        2302 => Pair("[ts]", "[te]"),
        2304 => Pair("[bs]", "[be]"),
        2305 => Pair("[ps]", "[pe]"),
        2306 => Before("[e]"),
        2307 => Pair("[us]", "[ue]"),
        2308 => Pair("[os]", "[oe]"),
        2310 => Pair("[fs]", "[fl][fe]"),
        2311 => Pair("[sqrts]", "[sqrte]"),
        2312 => Pair("[ixrts]", "[ixrtd][ixrte]"),
        2314 => EachWord("[i]"),
        2315 => EachWord("[ii]"),
        2316 => Pair("[fts~b]", "[fte~b]"),
        2317 => Pair("[fts~i]", "[fte~i]"),
        2318 => Before("[eqvn]"),
        2319 => Pair("[ons]", "[one]"),
        2320 => Before("[rmn]"),
        2321 => Pair("[ecans]", "[ecane]"),
        2323 => Text("[bar]"),
        2324 => Text("[evb]"),
        2325 => Text("[bline]"),
        2326 => Before("[enclis]"),
        2327 => Before("[nr]"),
        // Page Codes
        2401 => Setting(Dynamic::NewPage),
        2402 => Setting(Dynamic::NewReferencePage),
        2403 => Pair("[kps]", "[kpe]"),
        2404 => Pair("[vcs]", "[vce]"),
        _ => return None,
    })
}

/// The places an each-word item goes, in `text` (the editor's text, a place per character) with the selection
/// `from` to `to`: every place after a space inside the selection, then `from`, from the last back to the first so that
/// each insert leaves the places still to come where they were.
pub fn each_word_places(text: &str, from: usize, to: usize) -> Vec<usize> {
    let mut places: Vec<usize> = text.chars().enumerate().filter(|&(i, c)| c == ' ' && i + 1 > from && i + 1 < to).map(|(i, _)| i + 1).collect();
    places.reverse();
    places.push(from);
    places
}

/// The selection after a pair (`before` and `after` being the lengths of its parts, in places) wrapped the
/// selection `from` to `to`: the same text, between the two parts.
pub fn pair_selection(from: usize, to: usize, before: usize) -> (usize, usize) {
    (from + before, to + before)
}

/// The code list (Layout, Code List): code name, category bit (1 page, 2 line, 4 tab,
/// 8 European, 0x10 Greek letters, 0x20 CBC, 0x40 math, 0x80 miscellaneous), the label the list shows, and whether it is
/// a code or a sign put in as text. The entry with no name is the Flush Right with Leader code of Global, Shortcut
/// Preferences.
pub const CODE_LIST: &[(&str, u32, &str, bool)] = &[
    ("#", 0x4, "# (Go to tab stop, by number)", true),
    ("/", 0x80, "/ (Universal Null Command)", true),
    (":", 0x80, ": (Word grouping start)", true),
    (";", 0x80, "; (Word grouping end)", true),
    ("<", 0x2, "< (Force new line)", true),
    (">", 0x4, "> (Go to next tab stop)", true),
    ("atx", 0x80, "atx (ASCII is all text)", true),
    ("be", 0x40, "be (Base (subscript) end)", true),
    ("bline", 0x40, "bline (Baseline/multipurpose indicator)", true),
    ("bs", 0x40, "bs (Base (subscript) start)", true),
    ("cap-invert", 0x20, "cap-invert (Inverted caps sense)", true),
    ("cap-normal", 0x20, "cap-normal (Normal caps sense)", true),
    ("caplv", 0x80, "caplv (Set capital letter indication level)", true),
    ("cb", 0x20, "cb (Switch to CBC)", true),
    ("cb-&", 0x20, "cb-& (Continuation indicator)", true),
    ("cb-de", 0x20, "cb-de (Down halfline (end))", true),
    ("cb-ds", 0x20, "cb-ds (Down halfline (start))", true),
    ("cb-ee", 0x20, "cb-ee (Emphasis (end))", true),
    ("cb-es", 0x20, "cb-es (Emphasis (start))", true),
    ("cb-ne", 0x20, "cb-ne (Nemeth (end))", true),
    ("cb-ns", 0x20, "cb-ns (Nemeth (start))", true),
    ("cb-se", 0x20, "cb-se (Shape (end))", true),
    ("cb-ss", 0x20, "cb-ss (Shape (start))", true),
    ("cb-t1", 0x20, "cb-t1 (Transcriber's option symbol 1)", true),
    ("cb-t2", 0x20, "cb-t2 (Transcriber's option symbol 2)", true),
    ("cb-ue", 0x20, "cb-ue (Halfline Up (end))", true),
    ("cb-us", 0x20, "cb-us (Halfline Up (start))", true),
    ("cbi", 0x20, "cbi (Switch to CBC with indicator)", true),
    ("cbn", 0x20, "cbn (Switch to CBC without indicator)", true),
    ("cp", 0x1, "cp (Conditional page)", true),
    ("cs", 0x20, "cs (Use countable spaces)", true),
    ("cs-off", 0x20, "cs-off (Don't use countable spaces)", true),
    ("ctb", 0x4, "ctb (Clear tab stops)", true),
    ("cz", 0x80, "cz (Switch to computer 'grade 0' braille)", true),
    ("d~", 0x80, "d~ (Direct braille followed by a space)", true),
    ("e", 0x40, "e (Expression modified by directly over/under super/subscript)", true),
    ("ecane", 0x40, "ecane (Cancellation end)", true),
    ("ecans", 0x40, "ecans (Cancellation start)", true),
    ("ee~", 0x80, "ee~ (Style (element) end)", true),
    ("enclis", 0x40, "enclis (Enclosed list prefix)", true),
    ("eng", 0x80, "eng (English-language)", true),
    ("eqvn", 0x40, "eqvn (Equivalent to number prefix)", true),
    ("es~", 0x80, "es~ (Style (element) start)", true),
    ("evb", 0x40, "evb (Extended vertical bar)", true),
    ("fe", 0x40, "fe (Fraction end)", true),
    ("fl", 0x40, "fl (Fraction line)", true),
    ("fl-lifg", 0x80, "fl-lifg (Foreign language is Latin, Italian, French, or German)", true),
    ("fl-none", 0x80, "fl-none (Disable foreign language treatment)", true),
    ("fl-span", 0x80, "fl-span (Foreign language is Spanish)", true),
    ("folds", 0x1, "folds (set number of fold lines for letter format)", true),
    ("fr", 0x4, "fr (Flush right)", true),
    ("", 0x4, "fr (Flush right with leader)", true),
    ("fs", 0x40, "fs (Fraction start)", true),
    ("fte~", 0x40, "fte~ (Verbal passage end)", true),
    ("fte~b", 0x40, "fte~b (Bold verbal passage end)", true),
    ("fte~i", 0x40, "fte~i (Italic verbal passage end)", true),
    ("fte~u", 0x40, "fte~u (Underline verbal passage end)", true),
    ("fts~", 0x40, "fts~ (Verbal passage start)", true),
    ("fts~b", 0x40, "fts~b (Bold verbal passage start)", true),
    ("fts~i", 0x40, "fts~i (Italic verbal passage start)", true),
    ("fts~u", 0x40, "fts~u (Underline verbal passage start)", true),
    ("ftlv", 0x80, "ftlv (Set emphasis indication level)", true),
    ("g1", 0x80, "g1 (Switch to grade 1)", true),
    ("g2", 0x80, "g2 (Switch to grade 2)", true),
    ("hde", 0x80, "hde (Center text, end)", true),
    ("hds", 0x80, "hds (Center text, start)", true),
    ("hi", 0x80, "hi (Hierarchy initialization)", true),
    ("hl", 0x80, "hl (Hierarchy level)", true),
    ("i", 0x40, "i (Next word is grade 1)", true),
    ("idle", 0x80, "idle (Idle code (for pass-through))", true),
    ("ifbrl", 0x80, "ifbrl (Next word or code for braille documents only)", true),
    ("ifprt", 0x80, "ifprt (Next word or code for print documents only)", true),
    ("ii", 0x40, "ii (Next word is grade 1 (with indicator))", true),
    ("ind", 0x80, "ind (Set left margin (on new line))", true),
    ("inm", 0x80, "inm (Set left margin (without new line))", true),
    ("iq", 0x80, "iq (Informatique)", true),
    ("ixrtd", 0x40, "ixrtd (Index root delimiter)", true),
    ("ixrte", 0x40, "ixrte (Index root end)", true),
    ("ixrts", 0x40, "ixrts (Index root start)", true),
    ("kbe", 0x80, "kbe (Character block-protect end)", true),
    ("kbs", 0x80, "kbs (Character block-protect start)", true),
    ("ki", 0x80, "ki (Enable/disable block break at forced line end)", true),
    ("kpe", 0x80, "kpe (Line block-protect, end)", true),
    ("kpf", 0x80, "kpf (Line block-protect, end all)", true),
    ("kps", 0x80, "kps (Line block-protect, start)", true),
    ("l", 0x2, "l (Break line if text on line)", true),
    ("lea", 0x1, "lea (Mark print page break)", true),
    ("lec", 0x80, "lec (Set reference page number)", true),
    ("led", 0x80, "led (Discontinue reference page number)", true),
    ("lnb~", 0x80, "lnb~ (Language switch - basic)", true),
    ("lng~", 0x80, "lng~ (Language switch)", true),
    ("lpr", 0x4, "lpr (Restore line position last saved)", true),
    ("lps", 0x4, "lps (Save line position)", true),
    ("mec", 0x80, "mec (Next word is continued guideword footer)", true),
    ("meg", 0x80, "meg (Next word is guideword footer)", true),
    ("mfce", 0x80, "mfce (Major format context end)", true),
    ("mfcs", 0x80, "mfcs (Major format context start)", true),
    ("nr", 0x40, "nr (New line indicated only, e.g. in binomial)", true),
    ("one", 0x40, "one (Omit numeric-indicator end)", true),
    ("ons", 0x40, "ons (Omit numeric-indicator start)", true),
    ("oe", 0x40, "oe (Directly over superscript end)", true),
    ("os", 0x40, "os (Directly over superscript start)", true),
    ("p", 0x2, "p (New paragraph)", true),
    ("pg", 0x1, "pg (Force new page)", true),
    ("pi", 0x80, "pi (Include graphics picture from file (obsolete))", true),
    ("pm", 0x2, "pm (Begin paragraph (magazine-style))", true),
    ("pnta", 0x1, "pnta (Start Arabic page numbering)", true),
    ("pntr", 0x1, "pntr (Start Roman page numbering)", true),
    ("pe", 0x40, "pe (Power (superscript) end)", true),
    ("ps", 0x40, "ps (Power (superscript) start)", true),
    ("ptye", 0x80, "ptye (Poetry mode (indented runover) end)", true),
    ("ptys", 0x80, "ptys (Poetry mode (indented runover) start)", true),
    ("pv", 0x1, "pv (Set page numbering without page change)", true),
    ("q~", 0x80, "q~ (Direct braille)", true),
    ("remw", 0x80, "remw (Remove following word)", true),
    ("rfd", 0x80, "rfd (Discontinue running footer)", true),
    ("rfe", 0x80, "rfe (End definition of running footer)", true),
    ("rfs", 0x80, "rfs (Start definition of running footer)", true),
    ("rm", 0x80, "rm (Set right margin)", true),
    ("rmn", 0x40, "rmn (Roman numeral indicator)", true),
    ("rpe", 0x80, "rpe (End text for table of contents)", true),
    ("rps", 0x80, "rps (Start text for table of contents)", true),
    ("run", 0x4, "run (Tab to runover point)", true),
    ("sc", 0x80, "sc (Skip lines conditionally)", true),
    ("sd", 0x80, "sd (Force even/odd page)", true),
    ("sk", 0x2, "sk (Skip line)", true),
    ("skn", 0x2, "skn (Skipped line nullify)", true),
    ("sl", 0x2, "sl (Skip line)", true),
    ("sqrte", 0x40, "sqrte (Square root end)", true),
    ("sqrts", 0x40, "sqrts (Square root start)", true),
    ("st", 0x2, "st (Skip to specified line)", true),
    ("stb", 0x4, "stb (Set tab stop)", true),
    ("svant", 0x80, "svant (Set value for anticipation of headers and page numbers)", true),
    ("svdac", 0x4, "svdac (Set decimal alignment character)", true),
    ("svgan", 0x1, "svgan (Set values for generated Arabic numbers)", true),
    ("svgrn", 0x1, "svgrn (Set values for generated Roman numbers)", true),
    ("svles", 0x1, "svles (Set parameters for treatment of reference page number)", true),
    ("svlma", 0x80, "svlma (Set value of left margin adjustment)", true),
    ("svmts", 0x4, "svmts (Set minimum tab spacing)", true),
    ("svpfd", 0x1, "svpfd (Set page first displayed)", true),
    ("svpnp", 0x1, "svpnp (Set page number placement)", true),
    ("svprg", 0x2, "svprg (Set paragraph treatment)", true),
    ("svrfp", 0x1, "svrfp (Set running-footer placement)", true),
    ("svrfs", 0x1, "svrfs (Set running-footer sideroom)", true),
    ("svrhp", 0x1, "svrhp (Set running-header placement)", true),
    ("svrhs", 0x1, "svrhs (Set running-header sideroom)", true),
    ("svrlb", 0x1, "svrlb (Set value for reserved lines at bottom)", true),
    ("svsbl", 0x2, "svsbl (Set interline spacing)", true),
    ("swa", 0x80, "swa (Swahili language)", true),
    ("taa", 0x4, "taa (Tab to position on same line)", true),
    ("tab", 0x4, "tab (Tab to position on same or next line)", true),
    ("tas", 0x4, "tas (Tab or space)", true),
    ("tce", 0x40, "tce (Technical context end)", true),
    ("tcs", 0x40, "tcs (Technical context start)", true),
    ("tld", 0x1, "tld (Discontinue running header)", true),
    ("tle", 0x1, "tle (End definition of running header)", true),
    ("tls", 0x1, "tls (Start definition of running header)", true),
    ("te", 0x40, "te (Technical notation end)", true),
    ("tne", 0x80, "tne (Transcriber's note end)", true),
    ("tns", 0x80, "tns (Transcriber's note start)", true),
    ("top", 0x1, "top (Assure top of page; conditional page eject)", true),
    ("ts", 0x40, "ts (Technical notation start)", true),
    ("tx", 0x20, "tx (Resume normal text translation)", true),
    ("txi", 0x20, "txi (Resume normal text translation, with indicator)", true),
    ("txn", 0x20, "txn (Resume normal text translation, without indicator)", true),
    ("ue", 0x40, "ue (Directly under subscript end)", true),
    ("us", 0x40, "us (Directly under subscript start)", true),
    ("vce", 0x80, "vce (Vertical centering end)", true),
    ("vcs", 0x80, "vcs (Vertical centering start)", true),
    ("vrn~", 0x80, "vrn~ (Select translation variation)", true),
    ("vse", 0x80, "vse (Visibility suppression end)", true),
    ("vss", 0x80, "vss (Visibility suppression start)", true),
    ("wb", 0x20, "wb (Resume normal word breaking)", true),
    ("wb-cb", 0x20, "wb-cb (Use CBC word breaking)", true),
    ("wb-no", 0x80, "wb-no (Suspend all word breaking)", true),
    ("xcs", 0x80, "xcs (Cancel capitalized word sequence)", true),
    ("ypr", 0x80, "ypr (Style properties)", true),
    ("\u{1d}", 0x80, "- (Assisted hyphen)", false),
    ("\u{a0}", 0x80, "' (Hard space)", false),
    ("_", 0x80, "_ (Emphasis marker)", false),
    ("__", 0x80, "__ (Multi-word emphasis marker)", false),
    ("%", 0x80, "% (Accent next letter)", false),
    ("//", 0x80, "// (Force no contraction)", false),
    ("/_ _/", 0x80, "/_ _/ (Force contraction)", false),
    ("`", 0x80, "` (Single quotation mark)", false),
    ("€", 0x48, "€ (Euro sign,  Unicode U+20AC)", false),
    ("£", 0x48, "£ (British pound, Unicode U+00A3)", false),
    ("§", 0x40, "§ (section mark, Unicode U+00A7)", false),
    ("±", 0x40, "± (plus or minus, Unicode U+00B1)", false),
    ("¶", 0x40, "¶ (paragraph mark, Unicode U+00B6)", false),
    ("—", 0x40, "dash (em), Unicode U+2014", false),
    ("―", 0x40, "dash (long), Unicode U+2015", false),
    ("−", 0x40, "minus sign (Unicode U+2212)", false),
    ("∞", 0x40, "infinity, Unicode U+221E", false),
    ("∠", 0x40, "\"angle\" shape, Unicode U+2220", false),
    ("∫", 0x40, "integral sign, Unicode U+222B", false),
    ("⋅", 0x40, "multiplication sign (dot, Unicode U+22C5)", false),
    ("×", 0x40, "× (multiplication sign (cross), Unicode U+00D7)", false),
    ("÷", 0x40, "÷ (division sign,  Unicode U+00F7)", false),
    ("△", 0x40, "\"triangle\" shape, Unicode U+25B3", false),
    ("¡", 0x80, "¡ (Inverted exclamation mark)", false),
    ("¿", 0x80, "¿ (Inverted question mark)", false),
    ("¥", 0x80, "¥ (Yen sign)", false),
    ("°", 0x80, "° (Degree mark)", false),
    ("¢", 0x80, "¢ (Cent sign)", false),
    ("·", 0x80, "· (Center dot)", false),
    ("á", 0x80, "á (Lowercase a with acute accent)", false),
    ("Á", 0x80, "Á (Capital a with acute accent)", false),
    ("à", 0x80, "à (Lowercase a with grave accent)", false),
    ("À", 0x80, "À (Capital a with grave accent)", false),
    ("â", 0x80, "â (Lowercase a with circumflex)", false),
    ("Â", 0x80, "Â (Capital a with circumflex)", false),
    ("ä", 0x80, "ä (Lowercase a with diaresis)", false),
    ("Ä", 0x80, "Ä (Capital a with diaresis)", false),
    ("ç", 0x80, "ç (Lowercase c, cedilla)", false),
    ("Ç", 0x80, "Ç (Capital c, cedilla)", false),
    ("é", 0x80, "é (Lowercase e with acute accent)", false),
    ("É", 0x80, "É (Capital e with acute accent)", false),
    ("è", 0x80, "è (Lowercase e with grave accent)", false),
    ("È", 0x80, "È (Capital e with grave accent)", false),
    ("ê", 0x80, "ê (Lowercase e with circumflex)", false),
    ("Ê", 0x80, "Ê (Capital e with circumflex)", false),
    ("ë", 0x80, "ë (Lowercase e with diaresis)", false),
    ("Ë", 0x80, "Ë (Capital e with diaresis)", false),
    ("í", 0x80, "í (Lowercase i with acute accent)", false),
    ("Í", 0x80, "Í (Capital i with acute accent)", false),
    ("ì", 0x80, "ì (Lowercase i with grave accent)", false),
    ("Ì", 0x80, "Ì (Capital i with grave accent)", false),
    ("î", 0x80, "î (Lowercase i with circumflex)", false),
    ("Î", 0x80, "Î (Capital i with circumflex)", false),
    ("ï", 0x80, "ï (Lowercase i with diaresis)", false),
    ("Ï", 0x80, "Ï (Capital i with diaresis)", false),
    ("ñ", 0x80, "ñ (Lowercase nyay)", false),
    ("Ñ", 0x80, "Ñ (Capital nyay)", false),
    ("ó", 0x80, "ó (Lowercase o with acute accent)", false),
    ("Ó", 0x80, "Ó (Capital o with acute accent)", false),
    ("ò", 0x80, "ò (Lowercase o with grave accent)", false),
    ("Ò", 0x80, "Ò (Capital or with grave accent)", false),
    ("ô", 0x80, "ô (Lowercase o with circumflex)", false),
    ("Ô", 0x80, "Ô (Capital o with circumflex)", false),
    ("ö", 0x80, "ö (Lowercase o with diaresis)", false),
    ("Ö", 0x80, "Ö (Capital o with diaresis)", false),
    ("ú", 0x80, "ú (Lowercase u with acute accent)", false),
    ("Ú", 0x80, "Ú (Capital u with acute accent)", false),
    ("ù", 0x80, "ù (Lowercase u with grave accent)", false),
    ("Ù", 0x80, "Ù (Capital u with grave accent)", false),
    ("û", 0x80, "û (Lowercase u with circumflex)", false),
    ("Û", 0x80, "Û (Capital u with circumflex)", false),
    ("ü", 0x80, "ü (Lowercase u with diaresis)", false),
    ("Ü", 0x80, "Ü (Capital u with diaresis)", false),
    ("ÿ", 0x80, "ÿ (Lowercase y with diaresis)", false),
    ("Α", 0x10, crate::mark!("Greek Capital Alpha"), false),
    ("Β", 0x10, crate::mark!("Greek Capital Beta"), false),
    ("Γ", 0x10, crate::mark!("Greek Capital Gamma"), false),
    ("Δ", 0x10, crate::mark!("Greek Capital Delta"), false),
    ("Ε", 0x10, crate::mark!("Greek Capital Epsilon"), false),
    ("Ζ", 0x10, crate::mark!("Greek Capital Zeta"), false),
    ("Η", 0x10, crate::mark!("Greek Capital Eta"), false),
    ("Θ", 0x10, crate::mark!("Greek Capital Theta"), false),
    ("Ι", 0x10, crate::mark!("Greek Capital Iota"), false),
    ("Κ", 0x10, crate::mark!("Greek Capital Kappa"), false),
    ("Λ", 0x10, crate::mark!("Greek Capital Lambda"), false),
    ("Μ", 0x10, crate::mark!("Greek Capital Mu"), false),
    ("Ν", 0x10, crate::mark!("Greek Capital Nu"), false),
    ("Ξ", 0x10, crate::mark!("Greek Capital Xi"), false),
    ("Ο", 0x10, crate::mark!("Greek Capital Omicron"), false),
    ("Π", 0x10, crate::mark!("Greek Capital Pi"), false),
    ("Ρ", 0x10, crate::mark!("Greek Capital Rho"), false),
    ("Σ", 0x10, crate::mark!("Greek Capital Sigma"), false),
    ("Τ", 0x10, crate::mark!("Greek Capital Tau"), false),
    ("Υ", 0x10, crate::mark!("Greek Capital Upsilon"), false),
    ("Φ", 0x10, crate::mark!("Greek Capital Phi"), false),
    ("Χ", 0x10, crate::mark!("Greek Capital Chi"), false),
    ("Ψ", 0x10, crate::mark!("Greek Capital Psi"), false),
    ("Ω", 0x10, crate::mark!("Greek Capital Omega"), false),
    ("α", 0x10, crate::mark!("Greek Small Alpha"), false),
    ("β", 0x10, crate::mark!("Greek Small Beta"), false),
    ("γ", 0x10, crate::mark!("Greek Small Gamma"), false),
    ("δ", 0x10, crate::mark!("Greek Small Delta"), false),
    ("ε", 0x10, crate::mark!("Greek Small Epsilon"), false),
    ("ζ", 0x10, crate::mark!("Greek Small Zeta"), false),
    ("η", 0x10, crate::mark!("Greek Small Eta"), false),
    ("θ", 0x10, crate::mark!("Greek Small Theta"), false),
    ("ι", 0x10, crate::mark!("Greek Small Iota"), false),
    ("κ", 0x10, crate::mark!("Greek Small Kappa"), false),
    ("λ", 0x10, crate::mark!("Greek Small Lambda"), false),
    ("μ", 0x10, crate::mark!("Greek Small Mu"), false),
    ("ν", 0x10, crate::mark!("Greek Small Nu"), false),
    ("ξ", 0x10, crate::mark!("Greek Small Xi"), false),
    ("ο", 0x10, crate::mark!("Greek Small Omicron"), false),
    ("π", 0x10, crate::mark!("Greek Small Pi"), false),
    ("ρ", 0x10, crate::mark!("Greek Small Rho"), false),
    ("ς", 0x10, crate::mark!("Greek Small Final Sigma"), false),
    ("σ", 0x10, crate::mark!("Greek Small Sigma"), false),
    ("τ", 0x10, crate::mark!("Greek Small Tau"), false),
    ("υ", 0x10, crate::mark!("Greek Small Upsilon"), false),
    ("φ", 0x10, crate::mark!("Greek Small Phi"), false),
    ("χ", 0x10, crate::mark!("Greek Small Chi"), false),
    ("ψ", 0x10, crate::mark!("Greek Small Psi"), false),
    ("ω", 0x10, crate::mark!("Greek Small Omega"), false),
];

/// The places in CODE_LIST of the codes Layout, Code List shows: every code when All is checked, whatever the
/// category boxes, else those whose category is checked (Page = 1, Line = 2, ..., Miscellaneous = 0x80), by the label
/// shown, capitals and small letters alike.
pub fn code_list_shown(all: bool, mask: u32) -> Vec<usize> {
    let mask = if all { u32::MAX } else { mask };
    let mut shown: Vec<(String, usize)> =
        (0..CODE_LIST.len()).filter(|&i| CODE_LIST[i].1 & mask != 0).map(|i| (crate::ui_text::tr(CODE_LIST[i].2).to_lowercase(), i)).collect();
    shown.sort();
    shown.into_iter().map(|(_, i)| i).collect()
}

/// What entry `i` of CODE_LIST puts in before its parameters: the code's name, or the sign. `flush_right` is the Flush
/// Right with Leader code of Global, Shortcut Preferences, brackets and all.
fn code_list_name(i: usize, flush_right: &str) -> &str {
    match CODE_LIST[i].0 {
        "" => {
            let code = flush_right.strip_suffix(']').unwrap_or(flush_right);
            code.strip_prefix('[').unwrap_or(code)
        }
        name => name,
    }
}

/// Entry `i` as the dialog shows the one chosen: a code in brackets, a sign as it is.
pub fn code_list_chosen(i: usize, flush_right: &str) -> String {
    let name = code_list_name(i, flush_right);
    if CODE_LIST[i].3 { format!("[{name}]") } else { name.to_string() }
}

/// Message 2678, given for code parameters holding a space.
pub const PARAMS_WITH_SPACE: &str = crate::mark!("The parameters to a code must not contain spaces.");

/// The problem with the parameters typed in Code List: a space in them.
pub fn code_params_problem(params: &str) -> Option<&'static str> {
    params.contains(' ').then_some(PARAMS_WITH_SPACE)
}

/// What a Code List dialog event does to the category boxes kept for the session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CodeListAction {
    /// OK accepted.
    Ok,
    /// OK refused by the parameter check (the dialog stays open).
    OkRefused,
    /// A double-click on a code, which is OK.
    DoubleClick,
    /// Cancel or the close box.
    Cancel,
}

/// The kept boxes (All, category bits) after `action` with the dialog's boxes `boxes`: OK, a refused OK and a
/// double-click store the boxes before the parameters are checked; Cancel and the close box keep the old ones.
pub fn code_list_kept_after(action: CodeListAction, current: (bool, u32), boxes: (bool, u32)) -> (bool, u32) {
    match action {
        CodeListAction::Cancel => current,
        _ => boxes,
    }
}

/// What OK (or a double-click) in Code List does with the chosen code (its place in CODE_LIST) and the parameters typed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CodeListOutcome {
    /// The dialog closes.
    pub close: bool,
    /// Message 2678 is shown.
    pub message: Option<&'static str>,
    /// What is put in the document: the text and whether it is a code ("[name params]") or plain text.
    pub insert: Option<(String, bool)>,
}

/// OK in Code List: with a code chosen, parameters with a space give 2678 and the dialog stays open, else the code
/// with its parameters goes in. With no code chosen the dialog closes first; parameters with a space then give 2678
/// and nothing goes in, and other parameters go in as plain text by themselves (none when they are empty).
pub fn code_list_ok(chosen: Option<usize>, params: &str, flush_right: &str) -> CodeListOutcome {
    let problem = code_params_problem(params);
    match chosen {
        Some(i) => match problem {
            Some(m) => CodeListOutcome { close: false, message: Some(m), insert: None },
            None => {
                let name = code_list_name(i, flush_right);
                let insert = if CODE_LIST[i].3 { (format!("[{name}{params}]"), true) } else { (format!("{name}{params}"), false) };
                CodeListOutcome { close: true, message: None, insert: Some(insert) }
            }
        },
        None => CodeListOutcome {
            close: true,
            message: problem,
            insert: (problem.is_none() && !params.is_empty()).then(|| (params.to_string(), false)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_grade1_inserts_at_each_word() {
        assert!(matches!(insert(2314), Some(Insert::EachWord("[i]"))));
        assert!(matches!(insert(2315), Some(Insert::EachWord("[ii]"))));
        assert_eq!(each_word_places("x y z", 0, 5), vec![4, 2, 0]);
        // A space at the end of the selection starts no word inside it.
        assert_eq!(each_word_places("ab cd", 0, 3), vec![0]);
        assert_eq!(pair_selection(4, 9, 5), (9, 14));
        assert!(REPLACE_QUESTION.starts_with("Are you sure"));
    }

    #[test]
    fn code_list_mask_all_overrides_categories() {
        let every = code_list_shown(true, 0);
        assert_eq!(every.len(), CODE_LIST.len());
        assert!(every.windows(2).all(|w| CODE_LIST[w[0]].2.to_lowercase() <= CODE_LIST[w[1]].2.to_lowercase()));
        assert_eq!(code_list_shown(true, 0x04), every);
        assert!(code_list_shown(false, 0).is_empty());
        let tabs = code_list_shown(false, 0x04);
        assert!(!tabs.is_empty());
        assert!(tabs.iter().all(|&i| CODE_LIST[i].1 & 0x04 != 0));
        let names: Vec<&str> = tabs.iter().map(|&i| CODE_LIST[i].0).collect();
        assert!(names.contains(&"#") && names.contains(&">"));
        assert_eq!(tabs.len(), CODE_LIST.iter().filter(|c| c.1 & 0x04 != 0).count());
    }

    #[test]
    fn code_params_with_space_refused() {
        assert_eq!(code_params_problem(""), None);
        assert_eq!(code_params_problem("3"), None);
        assert_eq!(code_params_problem("a b"), Some("The parameters to a code must not contain spaces."));
    }

    #[test]
    fn code_list_boxes_kept_on_refused_ok() {
        let old = (true, 7);
        let new = (false, 0x40);
        assert_eq!(code_list_kept_after(CodeListAction::Cancel, old, new), old);
        assert_eq!(code_list_kept_after(CodeListAction::OkRefused, old, new), new);
        assert_eq!(code_list_kept_after(CodeListAction::DoubleClick, old, new), new);
        assert_eq!(code_list_kept_after(CodeListAction::Ok, old, new), new);
    }

    #[test]
    fn code_list_ok_puts_in_a_code_a_sign_or_the_parameters() {
        let at = |name: &str| CODE_LIST.iter().position(|c| c.0 == name);
        // The signs and letters go in as text, with what is typed after them.
        assert_eq!(code_list_ok(at("€"), "", "").insert, Some(("€".into(), false)));
        assert_eq!(code_list_ok(at("%"), "e", "").insert, Some(("%e".into(), false)));
        assert_eq!(CODE_LIST.iter().filter(|c| c.3).count(), 177);
        // Flush right with leader is the code of Global, Shortcut Preferences.
        assert_eq!(code_list_ok(at(""), "", "[fr;p~\"]").insert, Some(("[fr;p~\"]".into(), true)));
        assert_eq!(code_list_chosen(at("").unwrap(), "[fr]"), "[fr]");
        let o = code_list_ok(at("pg"), "3", "");
        assert_eq!(o, CodeListOutcome { close: true, message: None, insert: Some(("[pg3]".into(), true)) });
        let o = code_list_ok(at("pg"), "3 4", "");
        assert_eq!(o, CodeListOutcome { close: false, message: Some(PARAMS_WITH_SPACE), insert: None });
        let o = code_list_ok(None, "abc", "");
        assert_eq!(o, CodeListOutcome { close: true, message: None, insert: Some(("abc".into(), false)) });
        let o = code_list_ok(None, "a b", "");
        assert_eq!(o, CodeListOutcome { close: true, message: Some(PARAMS_WITH_SPACE), insert: None });
        assert_eq!(code_list_ok(None, "", "").insert, None);
    }
}
