//! How a contact is named in the list and on the card.

use std::ops::Range;

use contacts_core::{Contact, Heading, Kind, NameSource, SortOrder, fold};

use crate::settings::NameOrder;

/// The name to show. A person with both a given and a family name follows the name order; every other name is
/// shown as the card gives it.
pub fn display_name(c: &Contact, order: NameOrder) -> String {
    crate::actions::strip_direction_overrides(&ordered_name(c, order))
}

fn ordered_name(c: &Contact, order: NameOrder) -> String {
    if order == NameOrder::LastFirst
        && c.kind == Kind::Person
        && c.name_source == NameSource::Name
        && !c.name.family.is_empty()
        && !c.name.given.is_empty()
    {
        return format!("{}, {}", c.name.family, c.name.given);
    }
    c.display_name.clone()
}

/// The part of the displayed name that is the family name, as a byte range, for drawing it bold. Only a person
/// named from both parts has one; every other name is drawn plain. In first-last order the last match counts, so a
/// family name that also appears in the given name or a title is not the one picked.
pub fn bold_range(c: &Contact, order: NameOrder) -> Option<Range<usize>> {
    if c.kind != Kind::Person
        || c.name_source != NameSource::Name
        || c.name.family.is_empty()
        || c.name.given.is_empty()
    {
        return None;
    }
    let shown = display_name(c, order);
    let family = crate::actions::strip_direction_overrides(&c.name.family);
    let start = match order {
        NameOrder::LastFirst => shown.starts_with(&family).then_some(0)?,
        NameOrder::FirstLast => shown.rfind(&family)?,
    };
    Some(start..start + family.len())
}

/// One or two letters for a picture-less avatar: the first letters of the first and last words, or the first
/// letter of a single word. A name that does not start with a letter, such as a phone number, has none.
pub fn initials(name: &str) -> String {
    let only_titles = name
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .all(is_title);
    let mut words = name
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty() && (!is_title(w) || only_titles))
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()));
    let Some(first) = words.next().filter(|c| c.is_alphabetic()) else {
        return String::new();
    };
    let mut out: String = first.to_uppercase().collect();
    // Arabic letters join into one shape when written side by side, so a second initial would merge with the first.
    let last = words.rfind(|c| c.is_alphabetic());
    if let (false, Some(last)) = (joins(first), last) {
        out.extend(last.to_uppercase());
    }
    out
}

fn joins(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

const TITLES: &[&str] = &[
    "dr", "prof", "mr", "mrs", "ms", "mx", "sir", "dame", "rev", "hon", "jr", "sr", "ii", "iii",
    "iv", "md", "phd",
];

fn is_title(word: &str) -> bool {
    TITLES.contains(&word.trim_matches('.').to_lowercase().as_str())
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0x20000..=0x2FFFF)
}

fn first_letter(s: &str) -> Option<char> {
    s.chars().find(|c| c.is_alphanumeric())
}

/// The letters in a picture-less avatar. A person with a structured name gets the first letters of the given and
/// family names, so titles and suffixes never count; any other name uses the first and last words that are not
/// titles.
pub fn contact_initials(c: &Contact) -> String {
    if c.kind == Kind::Person && c.name_source == NameSource::Name {
        let given = first_letter(&c.name.given);
        let family = first_letter(&c.name.family);
        let letters: Option<(char, Option<char>)> = match (given, family) {
            (Some(g), Some(f)) if is_han(g) || is_han(f) => {
                Some((if is_han(f) { f } else { g }, None))
            }
            (Some(g), Some(_)) if joins(g) => Some((g, None)),
            (Some(g), Some(f)) => Some((g, Some(f))),
            (Some(l), None) | (None, Some(l)) => Some((l, None)),
            (None, None) => None,
        };
        if let Some((a, b)) = letters {
            let mut out: String = a.to_uppercase().collect();
            if let Some(b) = b {
                out.extend(b.to_uppercase());
            }
            return out;
        }
    }
    initials(&c.display_name)
}

/// The entries of the letter strip, each the letter drawn and the heading a click goes to. Every Latin letter A to Z
/// and the symbols entry are always there, whether or not a contact has that letter. Between Z and the symbols
/// entry come the other alphabets that have contacts: one entry each, drawn as a letter that cannot be taken for a
/// Latin one and leading to its first heading in list order.
pub fn strip_entries(headings: &[Heading]) -> Vec<(char, Heading)> {
    let mut out: Vec<(char, Heading)> = ('A'..='Z').map(|c| (c, Heading(c))).collect();
    let mut seen: Vec<&'static str> = Vec::new();
    for h in headings {
        let c = h.0;
        if c.is_ascii() {
            continue;
        }
        let script = script_of(c);
        if script == "latin" {
            continue;
        }
        if !seen.contains(&script) {
            seen.push(script);
            out.push((script_letter(script).unwrap_or(c), *h));
        }
    }
    out.push(('#', Heading::SYMBOLS));
    out
}

/// The heading a press on entry `index` of the strip scrolls to: that entry's own heading when the list has it,
/// else the nearest later entry that has one, else the nearest earlier one. `None` for an empty list.
pub fn jump_target(
    entries: &[(char, Heading)],
    present: &[Heading],
    index: usize,
) -> Option<Heading> {
    let has = |e: &(char, Heading)| present.contains(&e.1);
    let index = index.min(entries.len().checked_sub(1)?);
    entries[index..]
        .iter()
        .find(|e| has(e))
        .or_else(|| entries[..index].iter().rev().find(|e| has(e)))
        .map(|e| e.1)
}

fn script_letter(script: &str) -> Option<char> {
    Some(match script {
        "greek" => '\u{3A9}',
        "cyrillic" => '\u{42F}',
        "hebrew" => '\u{5D0}',
        "arabic" => '\u{639}',
        "devanagari" => '\u{905}',
        "thai" => '\u{E01}',
        "hangul" => '\u{D55C}',
        "cjk" => '\u{6587}',
        _ => return None,
    })
}

fn script_of(c: char) -> &'static str {
    match c as u32 {
        0x0370..=0x03FF | 0x1F00..=0x1FFF => "greek",
        0x0400..=0x052F => "cyrillic",
        0x0590..=0x05FF => "hebrew",
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            "arabic"
        }
        0x0900..=0x097F => "devanagari",
        0x0E00..=0x0E7F => "thai",
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => "hangul",
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF => "cjk",
        0x00C0..=0x02AF => "latin",
        _ => "other",
    }
}

/// What the type-to-jump matches against, in the order the list is sorted.
pub fn jump_key(c: &Contact, sort: SortOrder) -> String {
    match sort {
        SortOrder::Last
            if c.kind == Kind::Person
                && c.name_source == NameSource::Name
                && !c.name.family.is_empty() =>
        {
            fold(&format!("{} {}", c.name.family, c.name.given))
        }
        _ => fold(&c.display_name),
    }
}

/// What the second line of a row says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subtitle {
    Company(String),
    MailingList,
    Group,
    None,
}

pub fn subtitle(c: &Contact) -> Subtitle {
    match c.kind {
        Kind::MailingList => Subtitle::MailingList,
        Kind::AppleGroup => Subtitle::Group,
        _ => {
            let org = &c.organization.name;
            if org.is_empty() || (c.name_source == NameSource::Company && *org == c.display_name) {
                Subtitle::None
            } else {
                Subtitle::Company(org.clone())
            }
        }
    }
}

/// A name cut to `chars` characters for a message or menu.
pub fn shortened(name: &str, chars: usize) -> String {
    match name.char_indices().nth(chars) {
        Some((cut, _)) => format!("{}…", name[..cut].trim_end()),
        None => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contacts_core::Card;

    fn contact(vcard: &str) -> Contact {
        Card::parse(&format!(
            "BEGIN:VCARD\r\nVERSION:3.0\r\n{vcard}END:VCARD\r\n"
        ))
        .contact()
        .clone()
    }

    #[test]
    fn a_name_cannot_reorder_the_text_around_it() {
        let c = contact("FN:Ann \u{202e}tset\u{202c}\r\nN:;Ann;;;\r\n");
        assert_eq!(display_name(&c, NameOrder::FirstLast), "Ann tset");
    }

    #[test]
    fn last_first_order_writes_family_name_first() {
        let c = contact("UID:1\r\nFN:Ann Placeholder\r\nN:Placeholder;Ann;;;\r\n");
        assert_eq!(display_name(&c, NameOrder::FirstLast), "Ann Placeholder");
        assert_eq!(display_name(&c, NameOrder::LastFirst), "Placeholder, Ann");
    }
}
