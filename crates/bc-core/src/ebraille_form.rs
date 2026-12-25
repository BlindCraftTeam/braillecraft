//! What Document, eBraille Metadata offers and checks (spec 23 section 9.3), for the desktop dialogs and the web form
//! alike: the names of languages, braille systems and further properties, the attributes a line may carry, and what OK
//! refuses.

use crate::ebraille::{BrailleSystem, Metadata};

/// The languages the Languages dialog offers, as (name, code): what is written is the code with "-Brai" after it.
pub fn languages() -> Vec<(&'static str, &'static str)> {
    table(include_str!("../data/ebraille-languages.tsv"))
}

/// The braille systems the Braille Systems dialog offers, as (name, what is written).
pub fn systems() -> Vec<(&'static str, &'static str)> {
    table(include_str!("../data/ebraille-systems.tsv"))
}

fn table(text: &'static str) -> Vec<(&'static str, &'static str)> {
    text.lines().filter_map(|l| l.split_once('\t')).collect()
}

/// The language written for a name chosen or a code typed.
pub fn language_value(text: &str) -> String {
    let text = text.trim();
    match languages().into_iter().find(|(name, _)| *name == text) {
        Some((_, code)) => format!("{code}-Brai"),
        None => text.to_string(),
    }
}

/// The braille system for a name chosen, or a language typed, with the grade and specialization chosen. A name whose
/// grade is not one of the choices ("Norwegian grade3") stays as it is.
pub fn system_value(text: &str, grade: &str, specialization: &str) -> BrailleSystem {
    let text = text.trim();
    let named = systems().into_iter().find(|(name, _)| *name == text).map(|(_, value)| BrailleSystem::from_value(value));
    match named {
        Some(s) if s.grade.is_empty() => s,
        named => BrailleSystem {
            language: named.map_or(text.to_string(), |s| s.language),
            grade: grade.to_string(),
            specialization: specialization.to_string(),
        },
    }
}

/// The names the Additional page offers: those without a field of their own.
pub const PROPERTY_NAMES: [&str; 50] = [
    "a11y:certifiedBy",
    "a11y:certifierCredential",
    "a11y:certifierReport",
    "dc:contributor",
    "dc:coverage",
    "dc:created",
    "dc:dateAccepted",
    "dc:dateSubmitted",
    "dc:extent",
    "dc:hasFormat",
    "dc:hasPart",
    "dc:hasVersion",
    "dc:instructionalMethod",
    "dc:isFormatOf",
    "dc:isPartOf",
    "dc:isReferencedBy",
    "dc:isReplacedBy",
    "dc:isRequiredBy",
    "dc:issued",
    "dc:isVersionOf",
    "dc:license",
    "dc:mediator",
    "dc:medium",
    "dc:provenance",
    "dc:references",
    "dc:relation",
    "dc:replaces",
    "dc:requires",
    "dc:rightsHolder",
    "dc:spatial",
    "dc:tableOfContents",
    "dc:temporal",
    "dc:type",
    "dc:valid",
    "media:active-class",
    "media:duration",
    "media:narrator",
    "media:playback-active-class",
    "media:-epub-text-orientation",
    "media:-epub-writing-mode",
    "media:-epub-text-combine-horizontal",
    "media:-epub-hyphens",
    "media:-epub-line-break",
    "media:-epub-text-align-last",
    "media:-epub-word-break",
    "media:text-transform",
    "rendition:flow",
    "rendition:layout",
    "rendition:orientation",
    "rendition:spread",
];

/// The attributes the Options... button of a field offers.
pub fn attribute_names(field: &str) -> &'static [&'static str] {
    match field {
        "identifier" | "source" => &["id"],
        _ => &["dir", "id", "xml:lang"],
    }
}

/// The fields with a line for each value, by their names in `Metadata::line_attributes`.
const LISTS: [&str; 7] = ["title", "creator", "publisher", "rights", "subject", "language", "system"];

fn list_of(m: &Metadata, field: &str) -> Vec<String> {
    let trimmed = |l: &Vec<String>| l.iter().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
    match field {
        "title" => trimmed(&m.titles),
        "creator" => trimmed(&m.creators),
        "publisher" => trimmed(&m.publishers),
        "rights" => trimmed(&m.rights),
        "subject" => trimmed(&m.subjects),
        "language" => trimmed(&m.languages),
        _ => m.braille_systems.iter().map(BrailleSystem::value).collect(),
    }
}

impl Metadata {
    /// The attributes of a line of `field`: `line` its text, empty for a field with one value.
    pub fn attributes(&self, field: &str, line: &str) -> &[(String, String)] {
        self.line_attributes.iter().find(|(f, l, _)| f == field && l == line.trim()).map_or(&[], |(_, _, a)| a)
    }

    pub fn set_attributes(&mut self, field: &str, line: &str, attributes: Vec<(String, String)>) {
        self.line_attributes.retain(|(f, l, _)| f != field || l != line.trim());
        if !attributes.is_empty() {
            self.line_attributes.push((field.to_string(), line.trim().to_string(), attributes));
        }
    }

    /// After the lists have been typed anew over those of `old`: a line that is still there keeps its attributes, one
    /// changed in its place (the list as long as before) hands them to the new text, and those of a line that is gone go.
    pub fn carry_attributes(&mut self, old: &Metadata) {
        for field in LISTS {
            let (was, now) = (list_of(old, field), list_of(self, field));
            self.line_attributes.retain_mut(|(f, line, _)| {
                if f != field || now.contains(line) {
                    return true;
                }
                match was.iter().position(|l| l == line).and_then(|i| now.get(i)) {
                    Some(new) if was.len() == now.len() && !was.contains(new) => {
                        line.clone_from(new);
                        true
                    }
                    _ => false,
                }
            });
        }
    }
}

/// What OK refuses, as the field (its name in `Metadata`) and the message; None when the metadata is complete.
pub fn problem(m: &Metadata) -> Option<(&'static str, &'static str)> {
    let none = |l: &[String]| l.iter().all(|v| v.trim().is_empty());
    if none(&m.titles) {
        return Some(("titles", crate::mark!("You cannot leave the Title field empty.")));
    }
    if none(&m.creators) {
        return Some(("creators", crate::mark!("You cannot leave the Creators field empty.")));
    }
    if none(&m.producers) {
        return Some(("producers", crate::mark!("You cannot leave the Producers field empty.")));
    }
    if none(&m.languages) {
        return Some(("languages", crate::mark!("You must provide at least one language definition.")));
    }
    if m.braille_systems.iter().all(|s| s.value().is_empty()) {
        return Some(("braille_systems", crate::mark!("You must provide at least one Braille System definition.")));
    }
    let bad_date = crate::mark!("You have provided an invalid date.");
    if !valid_date(&m.date) {
        return Some(("date", bad_date));
    }
    if !valid_identifier(m.id_type, &m.identifier) {
        return Some(("identifier", crate::mark!("You must provide a valid identifier.")));
    }
    if !valid_date(&m.date_copyrighted) {
        return Some(("date_copyrighted", bad_date));
    }
    None
}

/// A year, a year and month, or a whole date, as the package's dates are written; empty for today.
fn valid_date(text: &str) -> bool {
    let parts: Vec<&str> = text.trim().split('-').collect();
    let number = |s: &str, digits: usize| Some(s).filter(|s| s.len() == digits && s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse::<u32>().ok());
    if text.trim().is_empty() {
        return true;
    }
    let Some(year) = number(parts[0], 4) else { return false };
    let month = parts.get(1).map(|m| number(m, 2).filter(|m| (1..=12).contains(m)));
    let days = match month {
        Some(None) => return false,
        None => 0,
        Some(Some(2)) if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        Some(Some(2)) => 28,
        Some(Some(4 | 6 | 9 | 11)) => 30,
        Some(Some(_)) => 31,
    };
    parts.len() <= 3 && parts.get(2).is_none_or(|d| number(d, 2).is_some_and(|d| (1..=days).contains(&d)))
}

/// Whether `text` is an identifier of type `kind` (0 ISBN, 1 DOI, 2 UUID) by its form and, for an ISBN, its check
/// digit. No UUID is one too: saving makes a new one.
pub fn valid_identifier(kind: u8, text: &str) -> bool {
    let text = text.trim();
    match kind {
        0 => valid_isbn(text),
        1 => text.strip_prefix("10.").and_then(|t| t.split_once('/')).is_some_and(|(registrant, name)| {
            registrant.len() >= 4 && registrant.bytes().all(|b| b.is_ascii_digit() || b == b'.') && !name.is_empty() && !name.contains(char::is_whitespace)
        }),
        _ if text.is_empty() => true,
        _ => {
            let groups: Vec<&str> = text.split('-').collect();
            groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]) && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
        }
    }
}

fn valid_isbn(text: &str) -> bool {
    let digits: Vec<char> = text.chars().filter(|c| !matches!(c, '-' | ' ')).collect();
    let value = |c: char| c.to_digit(10);
    match digits.len() {
        10 => {
            let sum: Option<u32> = digits.iter().enumerate().map(|(i, &c)| value(c).or((i == 9 && matches!(c, 'x' | 'X')).then_some(10)).map(|d| d * (10 - i as u32))).sum();
            sum.is_some_and(|s| s % 11 == 0)
        }
        13 => {
            let sum: Option<u32> = digits.iter().enumerate().map(|(i, &c)| value(c).map(|d| if i % 2 == 0 { d } else { d * 3 })).sum();
            sum.is_some_and(|s| s % 10 == 0)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_give_what_is_written() {
        assert_eq!((languages().len(), systems().len()), (183, 154));
        assert_eq!(language_value("English"), "eng-Brai");
        assert_eq!(language_value(" en-Brai "), "en-Brai");
        assert_eq!(system_value("English unified contracted", "grade2", "None").value(), "ueb grade2");
        assert_eq!(system_value("Nemeth", "no-grade", "math").value(), "Nemeth no-grade math");
        assert_eq!(system_value("Norwegian contracted grade 3", "grade0", "None").value(), "Norwegian grade3");
        assert_eq!(system_value("mine", "grade1", "music").value(), "mine grade1 music");
        for (name, value) in systems() {
            let s = BrailleSystem::from_value(value);
            assert_eq!(system_value(name, &s.grade, &s.specialization).value(), value);
        }
    }

    #[test]
    fn ok_refuses_what_is_missing_in_order() {
        let mut m = Metadata::default();
        let mut fields = Vec::new();
        while let Some((field, _)) = problem(&m) {
            fields.push(field);
            match field {
                "titles" => m.titles = vec!["T".into()],
                "creators" => m.creators = vec!["C".into()],
                "producers" => m.producers = vec!["P".into()],
                "languages" => m.languages = vec!["eng-Brai".into()],
                _ => m.braille_systems = vec![BrailleSystem::from_value("ueb grade2")],
            }
        }
        assert_eq!(fields, ["titles", "creators", "producers", "languages", "braille_systems"]);
        m.date = "2026-02-29".into();
        assert_eq!(problem(&m).unwrap().0, "date");
        m.date = "2019".into();
        m.identifier = "x".into();
        assert_eq!(problem(&m).unwrap().0, "identifier");
    }

    #[test]
    fn identifiers_are_known_by_their_form() {
        for (kind, text, good) in [
            (0, "978-0-306-40615-7", true),
            (0, "978-0-306-40615-8", false),
            (0, "0-306-40615-2", true),
            (0, "0-8044-2957-X", true),
            (0, "", false),
            (1, "10.1000/182", true),
            (1, "doi", false),
            (2, "", true),
            (2, "123e4567-e89b-12d3-a456-426614174000", true),
            (2, "123e4567", false),
        ] {
            assert_eq!(valid_identifier(kind, text), good, "{kind} {text}");
        }
    }

    #[test]
    fn a_line_keeps_its_attributes_when_it_is_changed() {
        let mut old = Metadata { creators: vec!["Ann".into(), "Bob".into()], ..Metadata::default() };
        old.set_attributes("creator", "Bob", vec![("xml:lang".into(), "fr".into())]);
        let mut m = Metadata { creators: vec!["Ann".into(), "Bobby".into()], ..old.clone() };
        m.carry_attributes(&old);
        assert_eq!(m.attributes("creator", "Bobby").len(), 1);
        let mut m = Metadata { creators: vec!["Bob".into()], ..old.clone() };
        m.carry_attributes(&old);
        assert_eq!(m.attributes("creator", "Bob").len(), 1);
        let mut m = Metadata { creators: vec!["Ann".into()], ..old.clone() };
        m.carry_attributes(&old);
        assert!(m.line_attributes.is_empty());
    }
}
