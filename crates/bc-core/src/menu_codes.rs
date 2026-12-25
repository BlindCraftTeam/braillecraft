//! What the Layout menu's code items insert, by command id, and the code vocabulary for Layout, Code List (shared by
//! the desktop program and the web build). With a selection:
//! - a text item (a code, a sign, the hard space) first asks REPLACE_QUESTION (No and Yes); No leaves the text as it
//!   is, Yes deletes the selection and puts the item in its place;
//! - a pair puts its first part at the start of the selection and its second at its end, and the same text stays
//!   selected between them (`pair_selection`);
//! - an each-line item goes before every line start inside the selection and at its start (`each_line_places`).
//!
//! Without a selection an item goes in at the caret with the caret after it; a pair leaves the caret between its
//! two parts.

/// Asked before a text item replaces the selection.
pub const REPLACE_QUESTION: &str = crate::mark!("Are you sure you want to delete the selected text and replace it with the code you've just chosen?");

pub enum Insert {
    Text(&'static str),
    Pair(&'static str, &'static str),
    /// Put before every line start inside the selection and at its start (Grade 1 in math, Grade 1 with letter sign).
    EachLine(&'static str),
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
        2306 => Text("[e]"),
        2307 => Pair("[us]", "[ue]"),
        2308 => Pair("[os]", "[oe]"),
        2310 => Pair("[fs]", "[fl][fe]"),
        2311 => Pair("[sqrts]", "[sqrte]"),
        2312 => Pair("[ixrts]", "[ixrtd][ixrte]"),
        2314 => EachLine("[i]"),
        2315 => EachLine("[ii]"),
        2316 => Pair("[fts~b]", "[fte~b]"),
        2317 => Pair("[fts~i]", "[fte~i]"),
        2318 => Text("[eqvn]"),
        2319 => Pair("[ons]", "[one]"),
        2320 => Text("[rmn]"),
        2321 => Pair("[ecans]", "[ecane]"),
        2323 => Text("[bar]"),
        2324 => Text("[evb]"),
        2325 => Text("[bline]"),
        2326 => Text("[enclis]"),
        2327 => Text("[nr]"),
        // Page Codes
        2401 => Setting(Dynamic::NewPage),
        2402 => Setting(Dynamic::NewReferencePage),
        2403 => Pair("[kps]", "[kpe]"),
        2404 => Pair("[vcs]", "[vce]"),
        _ => return None,
    })
}

/// The places an each-line item goes, in `text` (the editor's text, a place per character) with the selection
/// `from` to `to`: every line start inside the selection (a place after a line break, before `to`), then `from`,
/// from the last back to the first so that each insert leaves the places still to come where they were.
pub fn each_line_places(text: &str, from: usize, to: usize) -> Vec<usize> {
    let mut places: Vec<usize> = text.chars().enumerate().filter(|&(i, c)| c == '\n' && i + 1 > from && i + 1 < to).map(|(i, _)| i + 1).collect();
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
/// 8 European, 0x10 Greek letters, 0x20 CBC, 0x40 math, 0x80 miscellaneous) and the label the list shows.
pub const CODE_LIST: &[(&str, u32, &str)] = &[
    ("#", 0x4, "# (Go to tab stop, by number)"),
    ("/", 0x80, "/ (Universal Null Command)"),
    (":", 0x80, ": (Word grouping start)"),
    (";", 0x80, "; (Word grouping end)"),
    ("<", 0x2, "< (Force new line)"),
    (">", 0x4, "> (Go to next tab stop)"),
    ("atx", 0x80, "atx (ASCII is all text)"),
    ("be", 0x40, "be (Base (subscript) end)"),
    ("bline", 0x40, "bline (Baseline/multipurpose indicator)"),
    ("bs", 0x40, "bs (Base (subscript) start)"),
    ("cap-invert", 0x20, "cap-invert (Inverted caps sense)"),
    ("cap-normal", 0x20, "cap-normal (Normal caps sense)"),
    ("caplv", 0x80, "caplv (Set capital letter indication level)"),
    ("cb", 0x20, "cb (Switch to CBC)"),
    ("cb-&", 0x20, "cb-& (Continuation indicator)"),
    ("cb-de", 0x20, "cb-de (Down halfline (end))"),
    ("cb-ds", 0x20, "cb-ds (Down halfline (start))"),
    ("cb-ee", 0x20, "cb-ee (Emphasis (end))"),
    ("cb-es", 0x20, "cb-es (Emphasis (start))"),
    ("cb-ne", 0x20, "cb-ne (Nemeth (end))"),
    ("cb-ns", 0x20, "cb-ns (Nemeth (start))"),
    ("cb-se", 0x20, "cb-se (Shape (end))"),
    ("cb-ss", 0x20, "cb-ss (Shape (start))"),
    ("cb-t1", 0x20, "cb-t1 (Transcriber's option symbol 1)"),
    ("cb-t2", 0x20, "cb-t2 (Transcriber's option symbol 2)"),
    ("cb-ue", 0x20, "cb-ue (Halfline Up (end))"),
    ("cb-us", 0x20, "cb-us (Halfline Up (start))"),
    ("cbi", 0x20, "cbi (Switch to CBC with indicator)"),
    ("cbn", 0x20, "cbn (Switch to CBC without indicator)"),
    ("cp", 0x1, "cp (Conditional page)"),
    ("cs", 0x20, "cs (Use countable spaces)"),
    ("cs-off", 0x20, "cs-off (Don't use countable spaces)"),
    ("ctb", 0x4, "ctb (Clear tab stops)"),
    ("cz", 0x80, "cz (Switch to computer 'grade 0' braille)"),
    ("d~", 0x80, "d~ (Direct braille followed by a space)"),
    ("e", 0x40, "e (Expression modified by directly over/under super/subscript)"),
    ("ecane", 0x40, "ecane (Cancellation end)"),
    ("ecans", 0x40, "ecans (Cancellation start)"),
    ("ee~", 0x80, "ee~ (Style (element) end)"),
    ("enclis", 0x40, "enclis (Enclosed list prefix)"),
    ("eng", 0x80, "eng (English-language)"),
    ("eqvn", 0x40, "eqvn (Equivalent to number prefix)"),
    ("es~", 0x80, "es~ (Style (element) start)"),
    ("evb", 0x40, "evb (Extended vertical bar)"),
    ("fe", 0x40, "fe (Fraction end)"),
    ("fl", 0x40, "fl (Fraction line)"),
    ("fl-lifg", 0x80, "fl-lifg (Foreign language is Latin, Italian, French, or German)"),
    ("fl-none", 0x80, "fl-none (Disable foreign language treatment)"),
    ("fl-span", 0x80, "fl-span (Foreign language is Spanish)"),
    ("folds", 0x1, "folds (set number of fold lines for letter format)"),
    ("fr", 0x4, "fr (Flush right)"),
    ("ÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿÿðÿÿÿÿÿÿÿÿÿwÿ÷ÿÿÿ", 0x4, "fr (Flush right with leader)"),
    ("fs", 0x40, "fs (Fraction start)"),
    ("fte~", 0x40, "fte~ (Verbal passage end)"),
    ("fte~b", 0x40, "fte~b (Bold verbal passage end)"),
    ("fte~i", 0x40, "fte~i (Italic verbal passage end)"),
    ("fte~u", 0x40, "fte~u (Underline verbal passage end)"),
    ("fts~", 0x40, "fts~ (Verbal passage start)"),
    ("fts~b", 0x40, "fts~b (Bold verbal passage start)"),
    ("fts~i", 0x40, "fts~i (Italic verbal passage start)"),
    ("fts~u", 0x40, "fts~u (Underline verbal passage start)"),
    ("ftlv", 0x80, "ftlv (Set emphasis indication level)"),
    ("g1", 0x80, "g1 (Switch to grade 1)"),
    ("g2", 0x80, "g2 (Switch to grade 2)"),
    ("hde", 0x80, "hde (Center text, end)"),
    ("hds", 0x80, "hds (Center text, start)"),
    ("hi", 0x80, "hi (Hierarchy initialization)"),
    ("hl", 0x80, "hl (Hierarchy level)"),
    ("i", 0x40, "i (Next word is grade 1)"),
    ("idle", 0x80, "idle (Idle code (for pass-through))"),
    ("ifbrl", 0x80, "ifbrl (Next word or code for braille documents only)"),
    ("ifprt", 0x80, "ifprt (Next word or code for print documents only)"),
    ("ii", 0x40, "ii (Next word is grade 1 (with indicator))"),
    ("ind", 0x80, "ind (Set left margin (on new line))"),
    ("inm", 0x80, "inm (Set left margin (without new line))"),
    ("iq", 0x80, "iq (Informatique)"),
    ("ixrtd", 0x40, "ixrtd (Index root delimiter)"),
    ("ixrte", 0x40, "ixrte (Index root end)"),
    ("ixrts", 0x40, "ixrts (Index root start)"),
    ("kbe", 0x80, "kbe (Character block-protect end)"),
    ("kbs", 0x80, "kbs (Character block-protect start)"),
    ("ki", 0x80, "ki (Enable/disable block break at forced line end)"),
    ("kpe", 0x80, "kpe (Line block-protect, end)"),
    ("kpf", 0x80, "kpf (Line block-protect, end all)"),
    ("kps", 0x80, "kps (Line block-protect, start)"),
    ("l", 0x2, "l (Break line if text on line)"),
    ("lea", 0x1, "lea (Mark print page break)"),
    ("lec", 0x80, "lec (Set reference page number)"),
    ("led", 0x80, "led (Discontinue reference page number)"),
    ("lnb~", 0x80, "lnb~ (Language switch - basic)"),
    ("lng~", 0x80, "lng~ (Language switch)"),
    ("lpr", 0x4, "lpr (Restore line position last saved)"),
    ("lps", 0x4, "lps (Save line position)"),
    ("mec", 0x80, "mec (Next word is continued guideword footer)"),
    ("meg", 0x80, "meg (Next word is guideword footer)"),
    ("mfce", 0x80, "mfce (Major format context end)"),
    ("mfcs", 0x80, "mfcs (Major format context start)"),
    ("nr", 0x40, "nr (New line indicated only, e.g. in binomial)"),
    ("one", 0x40, "one (Omit numeric-indicator end)"),
    ("ons", 0x40, "ons (Omit numeric-indicator start)"),
    ("oe", 0x40, "oe (Directly over superscript end)"),
    ("os", 0x40, "os (Directly over superscript start)"),
    ("p", 0x2, "p (New paragraph)"),
    ("pg", 0x1, "pg (Force new page)"),
    ("pi", 0x80, "pi (Include graphics picture from file (obsolete))"),
    ("pm", 0x2, "pm (Begin paragraph (magazine-style))"),
    ("pnta", 0x1, "pnta (Start Arabic page numbering)"),
    ("pntr", 0x1, "pntr (Start Roman page numbering)"),
    ("pe", 0x40, "pe (Power (superscript) end)"),
    ("ps", 0x40, "ps (Power (superscript) start)"),
    ("ptye", 0x80, "ptye (Poetry mode (indented runover) end)"),
    ("ptys", 0x80, "ptys (Poetry mode (indented runover) start)"),
    ("pv", 0x1, "pv (Set page numbering without page change)"),
    ("q~", 0x80, "q~ (Direct braille)"),
    ("remw", 0x80, "remw (Remove following word)"),
    ("rfd", 0x80, "rfd (Discontinue running footer)"),
    ("rfe", 0x80, "rfe (End definition of running footer)"),
    ("rfs", 0x80, "rfs (Start definition of running footer)"),
    ("rm", 0x80, "rm (Set right margin)"),
    ("rmn", 0x40, "rmn (Roman numeral indicator)"),
    ("rpe", 0x80, "rpe (End text for table of contents)"),
    ("rps", 0x80, "rps (Start text for table of contents)"),
    ("run", 0x4, "run (Tab to runover point)"),
    ("sc", 0x80, "sc (Skip lines conditionally)"),
    ("sd", 0x80, "sd (Force even/odd page)"),
    ("sk", 0x2, "sk (Skip line)"),
    ("skn", 0x2, "skn (Skipped line nullify)"),
    ("sl", 0x2, "sl (Skip line)"),
    ("sqrte", 0x40, "sqrte (Square root end)"),
    ("sqrts", 0x40, "sqrts (Square root start)"),
    ("st", 0x2, "st (Skip to specified line)"),
    ("stb", 0x4, "stb (Set tab stop)"),
    ("svant", 0x80, "svant (Set value for anticipation of headers and page numbers)"),
    ("svdac", 0x4, "svdac (Set decimal alignment character)"),
    ("svgan", 0x1, "svgan (Set values for generated Arabic numbers)"),
    ("svgrn", 0x1, "svgrn (Set values for generated Roman numbers)"),
    ("svles", 0x1, "svles (Set parameters for treatment of reference page number)"),
    ("svlma", 0x80, "svlma (Set value of left margin adjustment)"),
    ("svmts", 0x4, "svmts (Set minimum tab spacing)"),
    ("svpfd", 0x1, "svpfd (Set page first displayed)"),
    ("svpnp", 0x1, "svpnp (Set page number placement)"),
    ("svprg", 0x2, "svprg (Set paragraph treatment)"),
    ("svrfp", 0x1, "svrfp (Set running-footer placement)"),
    ("svrfs", 0x1, "svrfs (Set running-footer sideroom)"),
    ("svrhp", 0x1, "svrhp (Set running-header placement)"),
    ("svrhs", 0x1, "svrhs (Set running-header sideroom)"),
    ("svrlb", 0x1, "svrlb (Set value for reserved lines at bottom)"),
    ("svsbl", 0x2, "svsbl (Set interline spacing)"),
    ("swa", 0x80, "swa (Swahili language)"),
    ("taa", 0x4, "taa (Tab to position on same line)"),
    ("tab", 0x4, "tab (Tab to position on same or next line)"),
    ("tas", 0x4, "tas (Tab or space)"),
    ("tce", 0x40, "tce (Technical context end)"),
    ("tcs", 0x40, "tcs (Technical context start)"),
    ("tld", 0x1, "tld (Discontinue running header)"),
    ("tle", 0x1, "tle (End definition of running header)"),
    ("tls", 0x1, "tls (Start definition of running header)"),
    ("te", 0x40, "te (Technical notation end)"),
    ("tne", 0x80, "tne (Transcriber's note end)"),
    ("tns", 0x80, "tns (Transcriber's note start)"),
    ("top", 0x1, "top (Assure top of page; conditional page eject)"),
    ("ts", 0x40, "ts (Technical notation start)"),
    ("tx", 0x20, "tx (Resume normal text translation)"),
    ("txi", 0x20, "txi (Resume normal text translation, with indicator)"),
    ("txn", 0x20, "txn (Resume normal text translation, without indicator)"),
    ("ue", 0x40, "ue (Directly under subscript end)"),
    ("us", 0x40, "us (Directly under subscript start)"),
    ("vce", 0x80, "vce (Vertical centering end)"),
    ("vcs", 0x80, "vcs (Vertical centering start)"),
    ("vrn~", 0x80, "vrn~ (Select translation variation)"),
    ("vse", 0x80, "vse (Visibility suppression end)"),
    ("vss", 0x80, "vss (Visibility suppression start)"),
    ("wb", 0x20, "wb (Resume normal word breaking)"),
    ("wb-cb", 0x20, "wb-cb (Use CBC word breaking)"),
    ("wb-no", 0x80, "wb-no (Suspend all word breaking)"),
    ("xcs", 0x80, "xcs (Cancel capitalized word sequence)"),
    ("ypr", 0x80, "ypr (Style properties)"),
    ("", 0x80, "- (Assisted hyphen)"),
    ("", 0x80, "' (Hard space)"),
    ("_", 0x80, "_ (Emphasis marker)"),
    ("__", 0x80, "__ (Multi-word emphasis marker)"),
    ("%", 0x80, "% (Accent next letter)"),
    ("//", 0x80, "// (Force no contraction)"),
    ("/_ _/", 0x80, "/_ _/ (Force contraction)"),
    ("`", 0x80, "` (Single quotation mark)"),
    ("í\\", 0x48, "€ (Euro sign,  Unicode U+20AC)"),
    ("õ#", 0x48, "£ (British pound, Unicode U+00A3)"),
    ("õ'", 0x40, "§ (section mark, Unicode U+00A7)"),
    ("õ1", 0x40, "± (plus or minus, Unicode U+00B1)"),
    ("õ6", 0x40, "¶ (paragraph mark, Unicode U+00B6)"),
    ("ìD", 0x40, "dash (em), Unicode U+2014"),
    ("ìE", 0x40, "dash (long), Unicode U+2015"),
    ("ðB", 0x40, "minus sign (Unicode U+2212)"),
    ("ðN", 0x40, "infinity, Unicode U+221E"),
    ("ðP", 0x40, "\"angle\" shape, Unicode U+2220"),
    ("ð[", 0x40, "integral sign, Unicode U+222B"),
    ("ñK", 0x40, "multiplication sign (dot, Unicode U+22C5)"),
    ("÷", 0x40, "× (multiplication sign (cross), Unicode U+00D7)"),
    ("ö", 0x40, "÷ (division sign,  Unicode U+00F7)"),
    ("ßc", 0x40, "\"triangle\" shape, Unicode U+25B3"),
    ("­", 0x80, "¡ (Inverted exclamation mark)"),
    ("¨", 0x80, "¿ (Inverted question mark)"),
    ("", 0x80, "¥ (Yen sign)"),
    ("ø", 0x80, "° (Degree mark)"),
    ("", 0x80, "¢ (Cent sign)"),
    ("ù", 0x80, "· (Center dot)"),
    (" ", 0x80, "á (Lowercase a with acute accent)"),
    (" ", 0x80, "Á (Capital a with acute accent)"),
    ("", 0x80, "à (Lowercase a with grave accent)"),
    ("", 0x80, "À (Capital a with grave accent)"),
    ("", 0x80, "â (Lowercase a with circumflex)"),
    ("", 0x80, "Â (Capital a with circumflex)"),
    ("", 0x80, "ä (Lowercase a with diaresis)"),
    ("", 0x80, "Ä (Capital a with diaresis)"),
    ("", 0x80, "ç (Lowercase c, cedilla)"),
    ("", 0x80, "Ç (Capital c, cedilla)"),
    ("", 0x80, "é (Lowercase e with acute accent)"),
    ("", 0x80, "É (Capital e with acute accent)"),
    ("", 0x80, "è (Lowercase e with grave accent)"),
    ("", 0x80, "È (Capital e with grave accent)"),
    ("", 0x80, "ê (Lowercase e with circumflex)"),
    ("", 0x80, "Ê (Capital e with circumflex)"),
    ("", 0x80, "ë (Lowercase e with diaresis)"),
    ("", 0x80, "Ë (Capital e with diaresis)"),
    ("¡", 0x80, "í (Lowercase i with acute accent)"),
    ("¡", 0x80, "Í (Capital i with acute accent)"),
    ("", 0x80, "ì (Lowercase i with grave accent)"),
    ("", 0x80, "Ì (Capital i with grave accent)"),
    ("", 0x80, "î (Lowercase i with circumflex)"),
    ("", 0x80, "Î (Capital i with circumflex)"),
    ("", 0x80, "ï (Lowercase i with diaresis)"),
    ("", 0x80, "Ï (Capital i with diaresis)"),
    ("¤", 0x80, "ñ (Lowercase nyay)"),
    ("¥", 0x80, "Ñ (Capital nyay)"),
    ("¢", 0x80, "ó (Lowercase o with acute accent)"),
    ("¢", 0x80, "Ó (Capital o with acute accent)"),
    ("", 0x80, "ò (Lowercase o with grave accent)"),
    ("", 0x80, "Ò (Capital or with grave accent)"),
    ("", 0x80, "ô (Lowercase o with circumflex)"),
    ("", 0x80, "Ô (Capital o with circumflex)"),
    ("", 0x80, "ö (Lowercase o with diaresis)"),
    ("", 0x80, "Ö (Capital o with diaresis)"),
    ("£", 0x80, "ú (Lowercase u with acute accent)"),
    ("£", 0x80, "Ú (Capital u with acute accent)"),
    ("", 0x80, "ù (Lowercase u with grave accent)"),
    ("", 0x80, "Ù (Capital u with grave accent)"),
    ("", 0x80, "û (Lowercase u with circumflex)"),
    ("", 0x80, "Û (Capital u with circumflex)"),
    ("", 0x80, "ü (Lowercase u with diaresis)"),
    ("", 0x80, "Ü (Capital u with diaresis)"),
    ("", 0x80, "ÿ (Lowercase y with diaresis)"),
    ("âA", 0x10, crate::mark!("Greek Capital Alpha")),
    ("âB", 0x10, crate::mark!("Greek Capital Beta")),
    ("âC", 0x10, crate::mark!("Greek Capital Gamma")),
    ("âD", 0x10, crate::mark!("Greek Capital Delta")),
    ("âE", 0x10, crate::mark!("Greek Capital Epsilon")),
    ("âF", 0x10, crate::mark!("Greek Capital Zeta")),
    ("âG", 0x10, crate::mark!("Greek Capital Eta")),
    ("âH", 0x10, crate::mark!("Greek Capital Theta")),
    ("âI", 0x10, crate::mark!("Greek Capital Iota")),
    ("âJ", 0x10, crate::mark!("Greek Capital Kappa")),
    ("âK", 0x10, crate::mark!("Greek Capital Lambda")),
    ("âL", 0x10, crate::mark!("Greek Capital Mu")),
    ("âM", 0x10, crate::mark!("Greek Capital Nu")),
    ("âN", 0x10, crate::mark!("Greek Capital Xi")),
    ("âO", 0x10, crate::mark!("Greek Capital Omicron")),
    ("âP", 0x10, crate::mark!("Greek Capital Pi")),
    ("âQ", 0x10, crate::mark!("Greek Capital Rho")),
    ("âS", 0x10, crate::mark!("Greek Capital Sigma")),
    ("âT", 0x10, crate::mark!("Greek Capital Tau")),
    ("âU", 0x10, crate::mark!("Greek Capital Upsilon")),
    ("âV", 0x10, crate::mark!("Greek Capital Phi")),
    ("âW", 0x10, crate::mark!("Greek Capital Chi")),
    ("âX", 0x10, crate::mark!("Greek Capital Psi")),
    ("âY", 0x10, crate::mark!("Greek Capital Omega")),
    ("âa", 0x10, crate::mark!("Greek Small Alpha")),
    ("âb", 0x10, crate::mark!("Greek Small Beta")),
    ("âc", 0x10, crate::mark!("Greek Small Gamma")),
    ("âd", 0x10, crate::mark!("Greek Small Delta")),
    ("âe", 0x10, crate::mark!("Greek Small Epsilon")),
    ("âf", 0x10, crate::mark!("Greek Small Zeta")),
    ("âg", 0x10, crate::mark!("Greek Small Eta")),
    ("âh", 0x10, crate::mark!("Greek Small Theta")),
    ("âi", 0x10, crate::mark!("Greek Small Iota")),
    ("âj", 0x10, crate::mark!("Greek Small Kappa")),
    ("âk", 0x10, crate::mark!("Greek Small Lambda")),
    ("âl", 0x10, crate::mark!("Greek Small Mu")),
    ("âm", 0x10, crate::mark!("Greek Small Nu")),
    ("ân", 0x10, crate::mark!("Greek Small Xi")),
    ("âo", 0x10, crate::mark!("Greek Small Omicron")),
    ("âp", 0x10, crate::mark!("Greek Small Pi")),
    ("âq", 0x10, crate::mark!("Greek Small Rho")),
    ("âr", 0x10, crate::mark!("Greek Small Final Sigma")),
    ("âs", 0x10, crate::mark!("Greek Small Sigma")),
    ("ât", 0x10, crate::mark!("Greek Small Tau")),
    ("âu", 0x10, crate::mark!("Greek Small Upsilon")),
    ("âv", 0x10, crate::mark!("Greek Small Phi")),
    ("âw", 0x10, crate::mark!("Greek Small Chi")),
    ("âx", 0x10, crate::mark!("Greek Small Psi")),
    ("ây", 0x10, crate::mark!("Greek Small Omega")),
];

/// The places in CODE_LIST of the codes Layout, Code List shows: every code when All is checked, whatever the
/// category boxes say; else the codes whose category bit is in `mask` (the checked boxes, Page = bit 0x01 ...
/// Miscellaneous = 0x80). INFERENCE: the list keeps CODE_LIST's order; whether the list sorts its entries by label
/// is not known.
pub fn code_list_shown(all: bool, mask: u32) -> Vec<usize> {
    let mask = if all { u32::MAX } else { mask };
    (0..CODE_LIST.len()).filter(|&i| CODE_LIST[i].1 & mask != 0).collect()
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

/// What OK (or a double-click) in Code List does with the chosen code (its name) and the parameters typed.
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
pub fn code_list_ok(chosen: Option<&str>, params: &str) -> CodeListOutcome {
    let problem = code_params_problem(params);
    match chosen {
        Some(code) => match problem {
            Some(m) => CodeListOutcome { close: false, message: Some(m), insert: None },
            None => CodeListOutcome { close: true, message: None, insert: Some((format!("[{code}{params}]"), true)) },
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
    fn math_grade1_inserts_at_each_line() {
        assert!(matches!(insert(2314), Some(Insert::EachLine("[i]"))));
        assert!(matches!(insert(2315), Some(Insert::EachLine("[ii]"))));
        // Two lines selected: before the second line's start, then at the selection's start.
        assert_eq!(each_line_places("ab\ncd\nef", 1, 5), vec![3, 1]);
        // A line break at the end of the selection starts no line inside it.
        assert_eq!(each_line_places("ab\ncd", 0, 3), vec![0]);
        assert_eq!(pair_selection(4, 9, 5), (9, 14));
        assert!(REPLACE_QUESTION.starts_with("Are you sure"));
    }

    #[test]
    fn code_list_mask_all_overrides_categories() {
        let every: Vec<usize> = (0..CODE_LIST.len()).collect();
        assert_eq!(code_list_shown(true, 0), every);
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
    fn code_list_ok_without_code_inserts_parameters_as_text() {
        let o = code_list_ok(Some("pg"), "3");
        assert_eq!(o, CodeListOutcome { close: true, message: None, insert: Some(("[pg3]".into(), true)) });
        let o = code_list_ok(Some("pg"), "3 4");
        assert_eq!(o, CodeListOutcome { close: false, message: Some(PARAMS_WITH_SPACE), insert: None });
        let o = code_list_ok(None, "abc");
        assert_eq!(o, CodeListOutcome { close: true, message: None, insert: Some(("abc".into(), false)) });
        let o = code_list_ok(None, "a b");
        assert_eq!(o, CodeListOutcome { close: true, message: Some(PARAMS_WITH_SPACE), insert: None });
        assert_eq!(code_list_ok(None, "").insert, None);
    }
}
