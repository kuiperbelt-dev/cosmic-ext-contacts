//! Reading a vCard file a person chose: splitting it into cards and making each safe to hand to EDS. The file is
//! untrusted: its size and card count are capped, and a card cannot point the app at a file on this computer.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use contacts_core::{
    Card, Contact, NameSource, NoPhotos, PartialDate, Prop, card_for_eds, fold, repair,
};

use crate::edit_app::read_link;
use crate::share::{card_text, card_text_as, escaped, is_internal};

/// The largest file read, and the most cards taken from one.
pub const MAX_FILE: usize = 64 << 20;
pub const MAX_CARDS: usize = 10_000;
/// A card larger than this is not imported. It has room for the largest picture the app reads, as base64.
pub const MAX_CARD: usize = 24 << 20;
/// A longer UID is replaced.
const MAX_UID: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportError {
    TooBig,
    TooManyCards,
    NoCards,
}

/// One card of the file, ready to save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    pub uid: String,
    pub text: String,
}

impl Incoming {
    /// The card under another UID.
    pub fn renamed(&self, uid: &str) -> Incoming {
        let text = card_text_as(&Card::parse(&self.text), &NoPhotos, Some(uid));
        Incoming {
            uid: uid.to_string(),
            text: String::from_utf8_lossy(&text).into_owned(),
        }
    }
}

/// The UID to try when a server refuses a card's own: some servers use the UID as a file name and refuse a colon or a
/// comma in it. The same UID always gives the same answer, so a second import finds the card. `None` when the UID is
/// plain already.
pub fn plain_uid(uid: &str) -> Option<String> {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.@".contains(&b);
    // Groups name their members with or without this prefix, so they still find the card.
    let short = uid.strip_prefix("urn:uuid:").unwrap_or(uid);
    let mut out = String::with_capacity(short.len());
    for b in short.bytes() {
        if plain(b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("-{b:02x}"));
        }
    }
    (out != uid && !out.is_empty()).then_some(out)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub cards: Vec<Incoming>,
    /// Cards that were cut off, too large or held nothing to show.
    pub unreadable: usize,
}

/// The file's bytes with LF or CRLF line ends and no NUL. UTF-16, known by its byte order mark, becomes UTF-8; the
/// character set of anything else is settled line by line, once the cards are apart.
fn normalize(bytes: &[u8]) -> Vec<u8> {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| -> Vec<u8> {
        let units = rest.chunks_exact(2).map(|c| unit([c[0], c[1]]));
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect::<String>()
            .into_bytes()
    };
    let mut out = match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => rest.to_vec(),
        _ => bytes.to_vec(),
    };
    out.retain(|&b| b != 0);
    // Old Mac exports end lines with a lone CR.
    if !out.contains(&b'\n') {
        for b in out.iter_mut().filter(|b| **b == b'\r') {
            *b = b'\n';
        }
    }
    out
}

/// The bytes of each `BEGIN:VCARD` to its `END:VCARD`, and how many never ended or were too large. A card that is
/// the value of an `AGENT` line stays part of the card around it; any other `BEGIN:VCARD` starts a new card, so one
/// that lost its end does not take the next ones with it.
fn split(text: &[u8]) -> (Vec<Vec<u8>>, usize) {
    let mut cards = Vec::new();
    let mut card = Vec::new();
    let mut depth = 0usize;
    let mut cut = 0;
    let mut after_agent = false;
    for line in text.split_inclusive(|&b| b == b'\n') {
        let word = line.trim_ascii_end();
        if word.eq_ignore_ascii_case(b"BEGIN:VCARD") {
            if depth > 0 && !after_agent {
                cut += 1;
                card.clear();
                depth = 0;
            }
            depth += 1;
        }
        if depth == 0 {
            continue;
        }
        if !word.is_empty() {
            after_agent = Prop::parse(word).is_some_and(|p| p.is("AGENT") && p.value.is_empty());
        }
        if card.len() <= MAX_CARD {
            card.extend_from_slice(line);
        }
        if word.eq_ignore_ascii_case(b"END:VCARD") {
            depth -= 1;
            if depth == 0 {
                if card.len() > MAX_CARD {
                    cut += 1;
                    card.clear();
                } else {
                    cards.push(std::mem::take(&mut card));
                }
            }
        }
    }
    if depth > 0 {
        cut += 1;
    }
    (cards, cut)
}

/// A picture, logo, sound or key given as a file on this computer.
fn names_a_local_file(logical: &[u8]) -> bool {
    let Some(p) = Prop::parse(logical) else {
        return false;
    };
    if !["PHOTO", "LOGO", "SOUND", "KEY"].iter().any(|n| p.is(n)) {
        return false;
    }
    let value = p.text().trim().to_ascii_lowercase();
    // Base64 can begin with a slash; the base64 of a JPEG always does.
    let encoded = p.params.iter().any(|p| {
        ["B", "BASE64"]
            .iter()
            .any(|w| p.value.eq_ignore_ascii_case(w.as_bytes()))
    }) || value.starts_with("/9j/");
    value.starts_with("file:") || (value.starts_with('/') && !encoded)
}

fn has_something(c: &Contact) -> bool {
    !(c.name_source == NameSource::Unnamed
        && c.organization.name.trim().is_empty()
        && c.phones.is_empty()
        && c.emails.is_empty()
        && c.addresses.is_empty())
}

/// Removes EDS bookkeeping and links to local files, and gives the card `uid`, a version, a full name and CRLF line
/// ends.
fn sanitize(card: &Card, uid: &str) -> String {
    let kept = card_text_as(&repair(card), &NoPhotos, Some(uid));
    let doc = Card::from_bytes(&kept);
    let doc = doc.document();
    let mut has_uid = false;
    let mut has_version = false;
    let mut has_full_name = false;
    let mut body = Vec::with_capacity(kept.len());
    let mut begin = Vec::new();
    for i in 0..doc.len() {
        let (Some(line), Some(logical)) = (doc.line(i), doc.logical(i)) else {
            continue;
        };
        if names_a_local_file(&logical) {
            continue;
        }
        if let Some(p) = Prop::parse(&logical) {
            has_uid |= p.is("UID");
            has_version |= p.is("VERSION");
            has_full_name |= p.is("FN");
            if begin.is_empty() && p.is("BEGIN") {
                begin.extend_from_slice(line);
                continue;
            }
        }
        body.extend_from_slice(line);
    }
    if !has_version {
        begin.extend_from_slice(b"VERSION:3.0\r\n");
    }
    if !has_uid {
        begin.extend_from_slice(format!("UID:{uid}\r\n").as_bytes());
    }
    // vCard asks for it, and servers refuse a card without.
    if !has_full_name {
        let c = card.contact();
        let name = match c.name_source {
            NameSource::Unnamed => String::new(),
            _ => c.display_name.replace(['\r', '\n'], " "),
        };
        begin.extend_from_slice(format!("FN:{}\r\n", escaped(name.trim())).as_bytes());
    }
    begin.extend_from_slice(&body);
    String::from_utf8_lossy(&begin).into_owned()
}

/// Reads a vCard file. `new_uid` names a card that has no usable UID of its own, or repeats one of the file's.
pub fn parse(bytes: &[u8], mut new_uid: impl FnMut() -> String) -> Result<Parsed, ImportError> {
    if bytes.len() > MAX_FILE {
        return Err(ImportError::TooBig);
    }
    let (texts, cut) = split(&normalize(bytes));
    if texts.len() > MAX_CARDS {
        return Err(ImportError::TooManyCards);
    }
    let mut out = Parsed {
        cards: Vec::with_capacity(texts.len()),
        unreadable: cut,
    };
    let mut seen = HashSet::new();
    for text in texts {
        let card = Card::from_bytes(&card_for_eds(&text));
        if !has_something(card.contact()) {
            out.unreadable += 1;
            continue;
        }
        let own = card.contact().uid.trim();
        let usable = !own.is_empty() && own.len() <= MAX_UID && !own.chars().any(char::is_control);
        let uid = if usable && !seen.contains(own) {
            own.to_string()
        } else {
            new_uid()
        };
        seen.insert(uid.clone());
        out.cards.push(Incoming {
            text: sanitize(&card, &uid),
            uid,
        });
    }
    if out.cards.is_empty() && out.unreadable == 0 {
        return Err(ImportError::NoCards);
    }
    Ok(out)
}

/// Whether `existing` (pictures inline, EDS bookkeeping removed) already says what the file's card says. Writing it
/// again would leave a server's ETag as it is, which reads as a refusal.
pub fn is_same(existing: &Card, incoming: &Incoming) -> bool {
    let incoming = Card::parse(&incoming.text);
    lines_of(existing) == lines_of(&incoming) && existing.photo_bytes() == incoming.photo_bytes()
}

/// What each line says, however its version writes it. Pictures and lines that every writer sets anew are left out.
fn lines_of(card: &Card) -> Vec<(String, Vec<String>, String)> {
    let doc = card.document();
    let mut out: Vec<_> = (0..doc.len())
        .filter_map(|i| {
            let logical = doc.logical(i)?;
            let p = Prop::parse(&logical)?;
            let name = String::from_utf8_lossy(p.name).to_ascii_uppercase();
            if ["VERSION", "REV", "PRODID", "PHOTO"].contains(&name.as_str())
                || name.starts_with("X-EVOLUTION-WEBDAV-")
            {
                return None;
            }
            let mut params = p.types();
            params.extend(
                p.params
                    .iter()
                    .filter(|q| {
                        !["TYPE", "CHARSET", "ENCODING"]
                            .iter()
                            .any(|n| q.name.eq_ignore_ascii_case(n.as_bytes()))
                    })
                    .map(|q| {
                        format!(
                            "{}={}",
                            String::from_utf8_lossy(q.name).to_uppercase(),
                            String::from_utf8_lossy(q.value).trim_matches('"')
                        )
                    }),
            );
            params.sort();
            Some((name, params, one_line_end(&p.text())))
        })
        .collect();
    out.sort();
    out
}

/// The file's card with what `stored` (pictures inline) has and the file lacks: its picture, its note and its groups.
pub fn keeping(stored: &Card, incoming: &Incoming) -> Incoming {
    let file = Card::parse(&incoming.text);
    let doc = file.document();
    let held = stored.document();
    let lines = |doc: &contacts_core::Document, name: &str| {
        (0..doc.len())
            .filter_map(|i| {
                let logical = doc.logical(i)?;
                let p = Prop::parse(&logical)?;
                if !p.is(name) {
                    return None;
                }
                let line = String::from_utf8_lossy(doc.line(i)?).into_owned();
                Some((i, line, p.text(), p.list()))
            })
            .collect::<Vec<_>>()
    };
    let mut add = String::new();
    let mut drop = HashSet::new();
    if lines(doc, "PHOTO").is_empty() {
        add.extend(lines(held, "PHOTO").into_iter().map(|l| l.1));
    }
    if lines(doc, "NOTE").iter().all(|l| l.2.trim().is_empty()) {
        add.extend(lines(held, "NOTE").into_iter().map(|l| l.1));
    }
    let own = lines(doc, "CATEGORIES");
    let mut groups: Vec<String> = own.iter().flat_map(|l| l.3.clone()).collect();
    let in_file = groups.len();
    for group in lines(held, "CATEGORIES").into_iter().flat_map(|l| l.3) {
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    if groups.len() > in_file {
        drop.extend(own.iter().map(|l| l.0));
        let list: Vec<_> = groups.iter().map(|g| escaped(g)).collect();
        add.push_str(&format!("CATEGORIES:{}\r\n", list.join(",")));
    }
    let mut text = String::new();
    for i in (0..doc.len()).filter(|i| !drop.contains(i)) {
        if let (Some(line), Some(logical)) = (doc.line(i), doc.logical(i)) {
            if Prop::parse(&logical).is_some_and(|p| p.is("END")) {
                text.push_str(&std::mem::take(&mut add));
            }
            text.push_str(&String::from_utf8_lossy(line));
        }
    }
    Incoming {
        uid: incoming.uid.clone(),
        text,
    }
}

/// The card to write over `existing`: `incoming`, with what EDS keeps about the stored one.
pub fn replacement(existing: &Card, incoming: &Incoming) -> String {
    eds::with_bookkeeping(&String::from_utf8_lossy(existing.bytes()), &incoming.text)
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// Text as names are compared: letter case, accents' forms and runs of spaces do not count.
fn loose(s: &str) -> String {
    fold(&s.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Every value a card holds, to tell whether another card has them all.
struct Facts {
    name: String,
    values: HashSet<(String, String)>,
}

impl Facts {
    fn of(card: &Card) -> Facts {
        let doc = card.document();
        let mut values = HashSet::new();
        for i in 0..doc.len() {
            let Some(logical) = doc.logical(i) else {
                continue;
            };
            let Some(p) = Prop::parse(&logical) else {
                continue;
            };
            let name = String::from_utf8_lossy(p.name).to_ascii_uppercase();
            // Lines about the card itself and not about the person.
            if ["BEGIN", "END", "VERSION", "REV", "PRODID", "UID"].contains(&name.as_str())
                || name.starts_with("X-EVOLUTION-WEBDAV-")
                || name == "X-EVOLUTION-FILE-AS"
                || is_internal(&logical)
            {
                continue;
            }
            let text = one_line_end(p.text().trim());
            let mut add = |name: &str, value: String| {
                if !value.is_empty() {
                    values.insert((name.to_string(), value));
                }
            };
            match name.as_str() {
                "N" => {
                    for (i, part) in p.components().iter().enumerate() {
                        add(&format!("N{i}"), loose(part));
                    }
                }
                "ADR" | "ORG" => {
                    let mut parts: Vec<_> = p
                        .components()
                        .iter()
                        .map(|c| one_line_end(c.trim()))
                        .collect();
                    while parts.last().is_some_and(String::is_empty) {
                        parts.pop();
                    }
                    add(&name, parts.join("\u{1f}"));
                }
                "CATEGORIES" | "NICKNAME" => {
                    for item in p.list() {
                        add(&name, item);
                    }
                }
                "FN" => add(&name, loose(&text)),
                "EMAIL" => add(&name, text.to_lowercase()),
                // Letters are part of a number written with them.
                "TEL" if text.chars().any(char::is_alphabetic) => add(
                    &name,
                    text.chars()
                        .filter(|c| c.is_alphanumeric())
                        .flat_map(char::to_lowercase)
                        .collect(),
                ),
                "TEL" => match digits(&text) {
                    d if d.is_empty() => add(&name, text),
                    d => add(&name, d),
                },
                "BDAY" => add(
                    &name,
                    PartialDate::parse(&text, false).map_or(text, |d| d.to_string()),
                ),
                // A picture inside the card is compared by its bytes.
                "PHOTO" if card.photo_bytes().is_some() => {}
                _ => add(&name, text),
            }
        }
        Facts {
            name: loose(&card.contact().display_name),
            values,
        }
    }
}

/// One card, as it is compared with others.
struct Person {
    facts: Facts,
    picture: Option<Vec<u8>>,
}

/// Reads a card's picture, only when one has to be compared.
type Picture<'a> = &'a dyn Fn() -> Option<Vec<u8>>;

/// People by name.
struct People<'a>(HashMap<String, Vec<(Facts, Picture<'a>)>>);

impl<'a> People<'a> {
    fn add(&mut self, facts: Facts, picture: Picture<'a>) {
        self.0
            .entry(facts.name.clone())
            .or_default()
            .push((facts, picture));
    }

    /// Whether someone of this name already has everything `p` has.
    fn hold(&self, p: &Person) -> bool {
        self.0.get(&p.facts.name).is_some_and(|same_name| {
            same_name.iter().any(|(o, picture)| {
                p.facts.values.is_subset(&o.values)
                    && (p.picture.is_none() || p.picture == picture())
            })
        })
    }
}

/// Where one card of a file stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    New,
    /// The book has this contact, under this UID: the file's version can be written over it.
    There(String),
    /// A contact of the book has this name and everything the card has.
    Held,
    /// An earlier card of the file has this name and everything this one has.
    Again,
}

/// Where each card of a file stands against the file itself and a book. `book` gives the book's cards and `picture`
/// the bytes of a stored one's picture. Only a card with a contact's UID, or the plain form of it, can be written over
/// that contact, and no contact is written over by two cards.
pub fn places<'a>(
    cards: &[Incoming],
    book: impl Iterator<Item = &'a Card>,
    picture: impl Fn(&Card) -> Option<Vec<u8>>,
) -> Vec<Place> {
    let book: Vec<&Card> = book.collect();
    let uids: HashSet<&str> = book.iter().map(|c| c.contact().uid.as_str()).collect();
    let mut claimed = HashSet::new();
    let mut targets: Vec<Option<String>> = cards
        .iter()
        .map(|c| {
            (uids.contains(c.uid.as_str()) && claimed.insert(c.uid.clone())).then(|| c.uid.clone())
        })
        .collect();
    for (target, card) in targets.iter_mut().zip(cards) {
        if target.is_none() {
            *target = plain_uid(&card.uid)
                .filter(|u| uids.contains(u.as_str()) && claimed.insert(u.clone()));
        }
    }

    let readers: Vec<_> = book
        .iter()
        .map(|&c| {
            let picture = &picture;
            move || picture(c)
        })
        .collect();
    let mut stored = People(HashMap::new());
    // What a contact claimed by a card holds afterwards depends on what is chosen, so it vouches for no other card.
    for (card, read) in book.iter().zip(&readers) {
        if !claimed.contains(&card.contact().uid) {
            stored.add(Facts::of(card), read);
        }
    }
    let parsed: Vec<Card> = cards.iter().map(|c| Card::parse(&c.text)).collect();
    let pictures: Vec<_> = parsed.iter().map(|c| move || c.photo_bytes()).collect();
    let mut earlier = People(HashMap::new());
    let mut out = Vec::with_capacity(cards.len());
    for ((card, read), target) in parsed.iter().zip(&pictures).zip(targets) {
        let person = Person {
            facts: Facts::of(card),
            picture: read(),
        };
        let place = match target {
            Some(uid) => Place::There(uid),
            None if earlier.hold(&person) => Place::Again,
            None if stored.hold(&person) => Place::Held,
            None => Place::New,
        };
        // Only a card that comes in vouches for a later one.
        if place == Place::New {
            earlier.add(person.facts, read);
        }
        out.push(place);
    }
    out
}

/// Text with every line break as LF.
fn one_line_end(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// Whether the stored card holds what was written: the name, company, phone numbers, addresses of email and notes.
fn holds(intended: &Contact, stored: &Contact) -> bool {
    let phones = |c: &Contact| {
        let mut v: Vec<String> = c.phones.iter().map(|p| digits(&p.value)).collect();
        v.sort();
        v
    };
    let emails = |c: &Contact| {
        let mut v: Vec<String> = c.emails.iter().map(|e| e.value.to_lowercase()).collect();
        v.sort();
        v
    };
    intended.display_name == stored.display_name
        && intended.organization.name == stored.organization.name
        && one_line_end(intended.notes.trim()) == one_line_end(stored.notes.trim())
        && phones(intended) == phones(stored)
        && emails(intended) == emails(stored)
        && intended.addresses.len() == stored.addresses.len()
}

/// Whether a contact still says what an import saved: `saved` has its pictures inside, `now` is as EDS holds it.
pub fn unchanged() -> eds::Matcher {
    Arc::new(|saved, now| {
        let inline = |text: &str| card_text(&Card::parse(text), &read_link);
        let saved = Incoming {
            uid: String::new(),
            text: String::from_utf8_lossy(&inline(saved)).into_owned(),
        };
        is_same(&Card::from_bytes(&inline(now)), &saved)
    })
}

/// The matcher EDS asks "is the card I wrote there?" with.
pub fn matcher() -> eds::Matcher {
    Arc::new(|intended, stored| {
        holds(
            Card::parse(intended).contact(),
            Card::parse(stored).contact(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_uid_has_one_plain_form() {
        assert_eq!(plain_uid("urn:uuid:5f1c-22").as_deref(), Some("5f1c-22"));
        assert_eq!(plain_uid("a,b:c").as_deref(), Some("a-2cb-3ac"));
        assert_eq!(plain_uid("5f1c-22@host.example"), None);
        assert_eq!(plain_uid("urn:uuid:"), None);
    }

    #[test]
    fn a_renamed_card_changes_nothing_but_its_uid() {
        let card = Incoming {
            uid: "a,b".into(),
            text: "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:a\\,b\r\nFN:Ann Placeholder\r\nPHOTO;TYPE=JPEG;ENCODING=b:/9j/4AAQ\r\nEND:VCARD\r\n".into(),
        };
        let got = card.renamed("a-2cb");
        assert_eq!(got.uid, "a-2cb");
        assert_eq!(
            got.text,
            "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:a-2cb\r\nFN:Ann Placeholder\r\nPHOTO;TYPE=JPEG;ENCODING=b:/9j/4AAQ\r\nEND:VCARD\r\n"
        );
    }

    fn read(text: &[u8]) -> Parsed {
        let mut n = 0;
        parse(text, || {
            n += 1;
            format!("new-{n}")
        })
        .unwrap()
    }

    fn card(lines: &str) -> String {
        format!("BEGIN:VCARD\r\n{lines}END:VCARD\r\n")
    }

    #[test]
    fn each_card_of_a_file_is_taken_and_text_between_them_is_not() {
        let file = format!(
            "junk\n{}\nmore junk\n{}",
            card("VERSION:3.0\r\nUID:a\r\nFN:Ann Placeholder\r\n"),
            "begin:vcard\nversion:3.0\nuid:b\nfn:Boris Sample\nend:vcard\n"
        );
        let got = read(file.as_bytes());
        assert_eq!(got.unreadable, 0);
        assert_eq!(
            got.cards[0],
            Incoming {
                uid: "a".into(),
                text: card("VERSION:3.0\r\nUID:a\r\nFN:Ann Placeholder\r\n"),
            }
        );
        assert_eq!(got.cards[1].uid, "b");
        assert_eq!(got.cards.len(), 2);
    }

    #[test]
    fn a_card_without_a_uid_or_version_gets_them_and_a_repeated_uid_is_replaced() {
        let file = format!(
            "{}{}{}",
            card("FN:Ann\r\n"),
            card("UID:same\r\nFN:Boris\r\n"),
            card("UID:same\r\nFN:Carl\r\n")
        );
        let got = read(file.as_bytes());
        let uids: Vec<&str> = got.cards.iter().map(|c| c.uid.as_str()).collect();
        assert_eq!(uids, ["new-1", "same", "new-2"]);
        assert_eq!(
            got.cards[0].text,
            card("VERSION:3.0\r\nUID:new-1\r\nFN:Ann\r\n")
        );
        assert!(got.cards[2].text.contains("UID:new-2\r\n"));
        assert!(!got.cards[2].text.contains("UID:same"));
    }

    #[test]
    fn links_to_local_files_and_server_bookkeeping_are_dropped() {
        let file = card(
            "VERSION:3.0\r\nUID:a\r\nFN:Ann\r\nPHOTO;VALUE=uri:file:///etc/hostname\r\n\
             LOGO;VALUE=URL:FILE:/etc/hosts\r\nSOUND:/etc/motd\r\nKEY;VALUE=uri:fi\r\n le:///etc/passwd\r\n\
             PHOTO;VALUE=uri:https://example.test/a.png\r\nX-EVOLUTION-WEBDAV-ETAG:theirs\r\n",
        );
        let got = read(file.as_bytes());
        assert_eq!(
            got.cards[0].text,
            card(
                "VERSION:3.0\r\nUID:a\r\nFN:Ann\r\nPHOTO;VALUE=uri:https://example.test/a.png\r\n"
            )
        );
    }

    #[test]
    fn cut_off_and_empty_cards_are_counted_and_not_imported() {
        let file = format!(
            "{}{}BEGIN:VCARD\r\nFN:Cut\r\n",
            card("VERSION:3.0\r\nNOTE:nothing else\r\n"),
            card("FN:Ann\r\n")
        );
        let got = read(file.as_bytes());
        assert_eq!(got.cards.len(), 1);
        assert_eq!(got.unreadable, 2);
    }

    #[test]
    fn a_nested_card_stays_inside_its_card() {
        let file = card("FN:Ann\r\nAGENT:\r\nBEGIN:VCARD\r\nFN:Agent\r\nEND:VCARD\r\nTEL:1\r\n");
        let got = read(file.as_bytes());
        assert_eq!(got.cards.len(), 1);
        assert!(got.cards[0].text.contains("TEL:1\r\n"));
    }

    #[test]
    fn a_file_with_no_card_or_too_many_is_refused() {
        let none = || String::new();
        assert_eq!(parse(b"name,phone\n", none), Err(ImportError::NoCards));
        let many = card("FN:A\r\n").repeat(MAX_CARDS + 1);
        assert_eq!(parse(many.as_bytes(), none), Err(ImportError::TooManyCards));
        let big = vec![b' '; MAX_FILE + 1];
        assert_eq!(parse(&big, none), Err(ImportError::TooBig));
    }

    #[test]
    fn latin_and_utf16_files_keep_their_letters() {
        let latin = b"BEGIN:VCARD\r\nFN:Ren\xe9e\r\nEND:VCARD\r\n";
        assert!(read(latin).cards[0].text.contains("FN:Ren\u{e9}e\r\n"));
        let mut wide = vec![0xff, 0xfe];
        for u in card("FN:Zo\u{eb}\r\n").encode_utf16() {
            wide.extend_from_slice(&u.to_le_bytes());
        }
        assert!(read(&wide).cards[0].text.contains("FN:Zo\u{eb}\r\n"));
    }

    #[test]
    fn a_replacement_carries_the_stored_cards_etag() {
        let existing = Card::parse(&card(
            "UID:a\r\nFN:Old\r\nTEL:1\r\nX-EVOLUTION-WEBDAV-ETAG:\"7\"\r\n",
        ));
        let incoming = Incoming {
            uid: "a".into(),
            text: card("UID:a\r\nFN:New\r\n"),
        };
        assert_eq!(
            replacement(&existing, &incoming),
            card("UID:a\r\nFN:New\r\nX-EVOLUTION-WEBDAV-ETAG:\"7\"\r\n")
        );
    }

    #[test]
    fn the_stored_card_matches_only_when_it_holds_what_was_written() {
        let m = matcher();
        let sent = card("FN:Ann\r\nTEL:+1 (555) 010\r\nEMAIL:A@example.test\r\n");
        let reformatted = card("FN:Ann\r\nTEL:+1555010\r\nEMAIL:a@example.test\r\nREV:x\r\n");
        assert!(m(&sent, &reformatted));
        assert!(!m(&sent, &card("FN:Ann\r\nEMAIL:a@example.test\r\n")));
        assert!(!m(
            &sent,
            &card("FN:Old\r\nTEL:+1555010\r\nEMAIL:a@example.test\r\n")
        ));
    }

    #[test]
    fn a_jpeg_picture_inside_the_card_is_kept() {
        // Base64 of a JPEG begins with a slash.
        for head in [
            "PHOTO;ENCODING=b;TYPE=JPEG",
            "PHOTO;ENCODING=BASE64;JPEG",
            "PHOTO;BASE64",
        ] {
            let line = format!("{head}:/9j/4AAQSkZJRgABAQEASABIAAD/2wBD\r\n");
            let got = read(card(&format!("VERSION:3.0\r\nUID:a\r\nFN:Ann\r\n{line}")).as_bytes());
            assert!(got.cards[0].text.contains(&line), "{head}");
        }
    }

    #[test]
    fn a_link_to_a_local_file_hidden_in_an_encoding_is_dropped() {
        for line in [
            "PHOTO;VALUE=url;ENCODING=QUOTED-PRINTABLE:=66ile:///etc/hostname\r\n",
            "PHOTO;VALUE=uri:\\file:///etc/hostname\r\n",
        ] {
            let got = read(card(&format!("UID:a\r\nFN:Ann\r\n{line}")).as_bytes());
            assert!(!got.cards[0].text.contains("PHOTO"), "{line}");
        }
    }

    #[test]
    fn a_card_without_its_end_does_not_swallow_the_ones_after_it() {
        let file = format!(
            "BEGIN:VCARD\r\nFN:Cut\r\n{}{}",
            card("FN:Ann\r\n"),
            card("FN:Boris\r\n")
        );
        let got = read(file.as_bytes());
        assert_eq!(got.cards.len(), 2);
        assert_eq!(got.unreadable, 1);
        assert!(!got.cards[0].text.contains("Cut"));
    }

    #[test]
    fn one_line_in_latin_1_does_not_garble_the_rest_of_the_file() {
        let mut file = card("FN:Zo\u{eb}\r\n").into_bytes();
        file.extend_from_slice(b"BEGIN:VCARD\r\nFN:Ren\xe9e\r\nEND:VCARD\r\n");
        let got = read(&file);
        assert!(got.cards[0].text.contains("FN:Zo\u{eb}\r\n"));
        assert!(got.cards[1].text.contains("FN:Ren\u{e9}e\r\n"));
    }

    #[test]
    fn a_letter_split_by_a_fold_is_put_together() {
        let got = read(b"BEGIN:VCARD\r\nFN:Zo\xc3\r\n \xab Sample\r\nEND:VCARD\r\n");
        assert!(got.cards[0].text.contains("FN:Zo\u{eb} Sample\r\n"));
    }

    #[test]
    fn a_character_set_label_does_not_outlive_the_conversion() {
        let got =
            read(b"BEGIN:VCARD\r\nVERSION:2.1\r\nFN;CHARSET=ISO-8859-1:Ren\xe9e\r\nEND:VCARD\r\n");
        let text = &got.cards[0].text;
        assert!(
            text.contains("Ren\u{e9}e\r\n") && !text.contains("8859"),
            "{text}"
        );
        let koi = b"BEGIN:VCARD\r\nFN;CHARSET=KOI8-R:\xe1\xce\xce\xc1\r\nEND:VCARD\r\n";
        assert!(
            read(koi).cards[0]
                .text
                .contains("\u{410}\u{43d}\u{43d}\u{430}\r\n")
        );
        // Encoded text keeps its label: it is still in that character set.
        let qp = b"BEGIN:VCARD\r\nFN;CHARSET=ISO-8859-1;ENCODING=QUOTED-PRINTABLE:Ren=E9e\r\nEND:VCARD\r\n";
        assert!(
            read(qp).cards[0]
                .text
                .contains("CHARSET=ISO-8859-1;ENCODING=QUOTED-PRINTABLE:Ren=E9e\r\n")
        );
    }

    #[test]
    fn a_file_with_old_mac_line_ends_gets_whole_lines() {
        let got = read(b"BEGIN:VCARD\rFN:Ann\rTEL:1\rEND:VCARD\r");
        assert_eq!(
            got.cards[0].text,
            card("VERSION:3.0\r\nUID:new-1\r\nFN:Ann\r\nTEL:1\r\n")
        );
    }

    #[test]
    fn a_uid_with_special_characters_names_the_same_contact_after_the_import() {
        let got = read(card("UID:a\\\\b\\;c\\,d\r\nFN:Ann\r\n").as_bytes());
        assert_eq!(got.cards[0].uid, "a\\b;c,d");
        assert_eq!(Card::parse(&got.cards[0].text).contact().uid, "a\\b;c,d");
        assert!(got.cards[0].text.contains("UID:a\\\\b\\;c\\,d\r\n"));
    }

    #[test]
    fn a_card_with_the_largest_picture_the_app_shows_is_imported() {
        let photo = "A".repeat(crate::photos::MAX_FILE / 3 * 4);
        let got = read(card(&format!("FN:Ann\r\nPHOTO;ENCODING=b:{photo}\r\n")).as_bytes());
        assert_eq!((got.cards.len(), got.unreadable), (1, 0));
    }

    #[test]
    fn a_card_without_a_full_name_gets_one_because_servers_refuse_it_otherwise() {
        let one = |lines: &str| read(card(lines).as_bytes()).cards[0].text.clone();
        assert!(one("N:Quill;Zed;;;\r\n").contains("FN:Zed Quill\r\n"));
        assert!(one("ORG:Acme\\, Inc;Sales\r\n").contains("FN:Acme\\, Inc\r\n"));
        assert!(one("EMAIL:a@example.test\r\n").contains("FN:a@example.test\r\n"));
        assert_eq!(one("FN:Ann\r\nTEL:1\r\n").matches("FN:").count(), 1);
    }

    #[test]
    fn a_picture_as_a_data_link_is_written_the_way_eds_keeps_it() {
        let got = read(
            card("VERSION:4.0\r\nFN:Ann\r\nPHOTO:data:image/png;base64,iVBORw==\r\n").as_bytes(),
        );
        assert!(
            got.cards[0]
                .text
                .contains("PHOTO;ENCODING=b;TYPE=PNG:iVBORw==\r\n")
        );
    }

    #[test]
    fn a_line_break_matches_however_it_is_written() {
        let sent = card("VERSION:2.1\r\nFN:Ann\r\nNOTE;ENCODING=QUOTED-PRINTABLE:one=0D=0Atwo\r\n");
        let m = matcher();
        assert!(m(
            &sent,
            &card("VERSION:3.0\r\nFN:Ann\r\nNOTE:one\\ntwo\r\n")
        ));
        assert!(!m(
            &sent,
            &card("VERSION:3.0\r\nFN:Ann\r\nNOTE:one two\r\n")
        ));
    }

    #[test]
    fn a_stored_card_equal_to_the_files_is_recognized_in_either_version() {
        let file = |extra: &str| {
            read(
                card(&format!(
                    "VERSION:2.1\r\nUID:a\r\nFN;CHARSET=UTF-8:Zo\u{eb}\r\nEMAIL;INTERNET:z@example.test\r\nPHOTO;JPEG;ENCODING=BASE64:/9j/4AAQ\r\n{extra}"
                ))
                .as_bytes(),
            )
            .cards
            .remove(0)
        };
        let stored = Card::parse(&card(
            "VERSION:3.0\r\nUID:a\r\nEMAIL;TYPE=INTERNET:z@example.test\r\nFN:Zo\u{eb}\r\n\
             PHOTO;ENCODING=b;TYPE=\"image/jpeg\":/9j/4AAQ\r\nREV:2026\r\nX-EVOLUTION-WEBDAV-ETAG:7\r\n",
        ));
        assert!(is_same(&stored, &file("")));
        assert!(!is_same(&stored, &file("TEL:1\r\n")));
        assert!(!is_same(&stored, &file("EMAIL;HOME:z@example.test\r\n")));
        let other = Card::parse(&String::from_utf8_lossy(stored.bytes()).replace("4AAQ", "4AAR"));
        assert!(!is_same(&other, &file("")), "another picture");
    }

    #[test]
    fn a_quoted_printable_line_is_joined_because_eds_keeps_its_breaks() {
        let got = read(card("VERSION:2.1\r\nFN:Ann\r\nNOTE;ENCODING=QUOTED-PRINTABLE:caf=C3=A9 =\r\n and more=\r\n=21\r\n").as_bytes());
        assert!(
            got.cards[0]
                .text
                .contains("NOTE;ENCODING=QUOTED-PRINTABLE:caf=C3=A9  and more=21\r\n")
        );
    }

    #[test]
    fn an_android_label_becomes_one_that_eds_keeps() {
        let file = card(
            "VERSION:2.1\r\nFN:Ann\r\nTEL;X-Custom(CHARSET=UTF-8,ENCODING=QUOTED-PRINTABLE,B=C3=BCro):555 0100\r\n\
             TEL;X-CUSTOM(Boat, blue):555 0101\r\n",
        );
        let got = read(file.as_bytes());
        let text = &got.cards[0].text;
        assert!(
            text.contains("android1.TEL:555 0100\r\nandroid1.X-ABLabel:B\u{fc}ro\r\n"),
            "{text}"
        );
        assert!(
            text.contains("android2.TEL:555 0101\r\nandroid2.X-ABLabel:"),
            "{text}"
        );
        assert!(!text.to_uppercase().contains("X-CUSTOM"));
    }

    fn named(uid: &str, name: &str, lines: &str) -> Incoming {
        let text =
            format!("BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{uid}\r\nFN:{name}\r\n{lines}END:VCARD\r\n");
        Incoming {
            uid: uid.into(),
            text,
        }
    }

    fn placed(file: &[Incoming], book: &[Incoming]) -> Vec<Place> {
        let book: Vec<Card> = book.iter().map(|c| Card::parse(&c.text)).collect();
        places(file, book.iter(), |c| c.photo_bytes())
    }

    fn there(uid: &str) -> Place {
        Place::There(uid.into())
    }

    #[test]
    fn a_card_that_adds_nothing_to_a_namesake_is_left_out() {
        let book = [named(
            "b1",
            "Ann Placeholder",
            "TEL:+1 (555) 010-2030\r\nEMAIL:ann@example.test\r\n",
        )];
        let file = [named("f1", "ann  placeholder", "TEL:1-555-010-2030\r\n")];
        assert_eq!(placed(&file, &book), [Place::Held]);
        let file = [named("f2", "Ann Placeholder", "EMAIL:Ann@Example.Test\r\n")];
        assert_eq!(placed(&file, &book), [Place::Held]);
        // Another number and address, or the same ones under another name.
        let file = [
            named(
                "f3",
                "Ann Placeholder",
                "TEL:+1 555 999 9999\r\nEMAIL:a2@example.test\r\n",
            ),
            named("f4", "Bo Placeholder", "TEL:+1 555 010 2030\r\n"),
        ];
        assert_eq!(placed(&file, &book), [Place::New, Place::New]);
    }

    #[test]
    fn a_card_that_says_less_than_the_stored_one_is_left_out() {
        let book = [named(
            "b1",
            "Ann Placeholder",
            "N:Placeholder;Ann;;;\r\nORG:Acme;Sales\r\nTEL:555\r\nCATEGORIES:chess,work\r\n\
             BDAY:1980-04-02\r\nPHOTO;ENCODING=b;TYPE=JPEG:/9j/4AAQ\r\n",
        )];
        let file = [
            named(
                "f1",
                "Ann Placeholder",
                "CATEGORIES:work\r\nBDAY:19800402\r\n",
            ),
            named(
                "f2",
                "Ann Placeholder",
                "N:Placeholder;Ann\r\nPHOTO;ENCODING=b;TYPE=JPEG:/9j/4AAQ\r\n",
            ),
            named("f3", "Ann Placeholder", "ORG:Other\r\n"),
        ];
        assert_eq!(placed(&file, &book), [Place::Held, Place::Held, Place::New]);
    }

    #[test]
    fn replacing_keeps_the_picture_note_and_groups_the_file_does_not_have() {
        let stored = Card::parse(&card(
            "VERSION:3.0\r\nUID:a\r\nFN:Old\r\nTEL:1\r\nNOTE:likes tea\r\nCATEGORIES:chess,work\r\n\
             PHOTO;ENCODING=b;TYPE=JPEG:/9j/4AAQ\r\n",
        ));
        let file = named("a", "New", "CATEGORIES:work,boat\r\n");
        assert_eq!(
            keeping(&stored, &file).text,
            card(
                "VERSION:3.0\r\nUID:a\r\nFN:New\r\nPHOTO;ENCODING=b;TYPE=JPEG:/9j/4AAQ\r\n\
                 NOTE:likes tea\r\nCATEGORIES:work,boat,chess\r\n"
            )
        );
        // What the file has of its own wins, and the old phone number goes.
        let file = named(
            "a",
            "New",
            "NOTE:coffee\r\nCATEGORIES:chess,work\r\nPHOTO;ENCODING=b:AAAA\r\n",
        );
        assert_eq!(keeping(&stored, &file), file);
    }

    #[test]
    fn a_namesake_with_something_of_its_own_comes_in() {
        for (stored, new) in [
            // Father and son: one landline, their own birthday and address.
            (
                "TEL:555 0100\r\nBDAY:19500101\r\nEMAIL:old@example.test\r\n",
                "TEL:555 0100\r\nBDAY:19800101\r\nEMAIL:young@example.test\r\n",
            ),
            // A company's main number, and each person's own address.
            (
                "ORG:Acme\r\nTEL:555 0100\r\nEMAIL:sales@example.test\r\n",
                "ORG:Acme\r\nTEL:555 0100\r\nEMAIL:ann@example.test\r\n",
            ),
            ("ADR:;;1 First St;;;;\r\n", "ADR:;;9 Ninth St;;;;\r\n"),
            ("N:Placeholder;Ann;;;\r\n", "N:Placeholder;Ann;;;Jr.\r\n"),
            ("TEL:555 0100\r\n", "TEL:555 0100\r\nNOTE:met at chess\r\n"),
            ("TEL:555 0100\r\n", "TEL:555 0100\r\nCATEGORIES:chess\r\n"),
            (
                "TEL:555 0100\r\n",
                "TEL:555 0100\r\nPHOTO;ENCODING=b;TYPE=JPEG:/9j/4AAQ\r\n",
            ),
        ] {
            let book = [named("b1", "Ann Placeholder", stored)];
            let file = [named("f1", "Ann Placeholder", new)];
            assert_eq!(placed(&file, &book), [Place::New], "{new}");
        }
    }

    #[test]
    fn a_contact_of_the_book_is_written_over_by_one_card_only() {
        let book = [named("father", "Ann Placeholder", "TEL:555 0100\r\n")];
        let file = [
            named(
                "son",
                "Ann Placeholder",
                "TEL:555 0100\r\nBDAY:19800101\r\n",
            ),
            named("father", "Ann Placeholder", "TEL:555 0100\r\n"),
        ];
        assert_eq!(placed(&file, &book), [Place::New, there("father")]);
        // Two UIDs of a file that have one plain form.
        let book = [named("a-2cb", "Old Name", "TEL:1\r\n")];
        let file = [
            named("a,b", "New Name", "TEL:2\r\n"),
            named("a-2cb", "Other Name", "TEL:3\r\n"),
        ];
        assert_eq!(placed(&file, &book), [Place::New, there("a-2cb")]);
    }

    #[test]
    fn a_later_card_of_a_file_is_left_out_only_when_it_adds_nothing() {
        let file = [
            named("a", "Bo Placeholder", "TEL:555 0100\r\n"),
            named(
                "b",
                "Bo Placeholder",
                "TEL:555 0100\r\nEMAIL:bo@example.test\r\nNOTE:tea\r\n",
            ),
            named("c", "Bo Placeholder", "TEL:(555) 0100\r\n"),
            named("d", "Bo Placeholder", "EMAIL:BO@example.test\r\n"),
        ];
        assert_eq!(
            placed(&file, &[]),
            [Place::New, Place::New, Place::Again, Place::Again]
        );
    }

    #[test]
    fn a_contact_edited_since_the_import_is_not_the_one_it_saved() {
        let same = unchanged();
        let saved = card("VERSION:3.0\r\nUID:a\r\nFN:Ann\r\nTEL:1\r\n");
        let as_held = card(
            "VERSION:3.0\r\nUID:a\r\nTEL;X-EVOLUTION-E164=+1:1\r\nFN:Ann\r\nREV:2026\r\n\
             X-EVOLUTION-WEBDAV-ETAG:8\r\n",
        );
        assert!(same(&saved, &as_held));
        assert!(!same(
            &saved,
            &card("VERSION:3.0\r\nUID:a\r\nFN:Ann\r\nTEL:1\r\nNOTE:tea\r\n")
        ));
        assert!(!same(
            &saved,
            &card("VERSION:3.0\r\nUID:a\r\nFN:Ann\r\nTEL:2\r\n")
        ));
        assert!(!same(
            &saved,
            &card("VERSION:3.0\r\nUID:a\r\nFN:Ann\r\nTEL:1\r\nPHOTO;ENCODING=b:AAAA\r\n")
        ));
    }

    #[test]
    fn a_card_is_not_left_out_for_values_that_will_not_be_in_the_book() {
        // The first card is for the contact there: kept as it is, its email does not come in.
        let book = [named("a", "Ann Placeholder", "TEL:555 0100\r\n")];
        let file = [
            named(
                "a",
                "Ann Placeholder",
                "TEL:555 0100\r\nEMAIL:ann@example.test\r\n",
            ),
            named("z", "Ann Placeholder", "EMAIL:ann@example.test\r\n"),
        ];
        assert_eq!(placed(&file, &book), [there("a"), Place::New]);
        // Written over the contact there, the first card takes its email away.
        let book = [named(
            "a",
            "Ann Placeholder",
            "TEL:555 0100\r\nEMAIL:ann@example.test\r\n",
        )];
        let file = [
            named("a", "Ann Placeholder", "TEL:555 0100\r\n"),
            named("z", "Ann Placeholder", "EMAIL:ann@example.test\r\n"),
        ];
        assert_eq!(placed(&file, &book), [there("a"), Place::New]);
    }

    #[test]
    fn numbers_written_with_letters_are_compared_with_their_letters() {
        let book = [named("b1", "Ann Placeholder", "TEL:1-800-FLOWERS\r\n")];
        let file = [
            named("f1", "Ann Placeholder", "TEL:1 800 flowers\r\n"),
            named("f2", "Ann Placeholder", "TEL:1-800-CONTACT\r\n"),
        ];
        assert_eq!(placed(&file, &book), [Place::Held, Place::New]);
    }

    #[test]
    fn a_uid_of_the_book_wins_over_the_name() {
        let book = [named("a-2cb", "Old Name", "TEL:1\r\n")];
        let file = [named("a,b", "New Name", "TEL:2\r\n")];
        assert_eq!(placed(&file, &book), [there("a-2cb")]);
    }
}
