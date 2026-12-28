//! Sharing cards as vCard: the text that goes to the clipboard or a file, and the whole-file write.
//!
//! The text is the card's own stored vCard. Only EDS-internal lines are removed; every other line keeps its
//! bytes and folding. Line endings are CRLF, as RFC 6350 says.

use contacts_core::{Card, PhotoReader, inline_picture_line};
use cosmic::iced::clipboard::mime::AsMimeTypes;
use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};

/// `X-EVOLUTION-*` lines that hold something a person typed, or that make a card a contact list. All other
/// `X-EVOLUTION-*` lines are EDS bookkeeping.
const KEPT_EVOLUTION: [&str; 10] = [
    "X-EVOLUTION-LIST",
    "X-EVOLUTION-LIST-SHOW-ADDRESSES",
    "X-EVOLUTION-SPOUSE",
    "X-EVOLUTION-ANNIVERSARY",
    "X-EVOLUTION-MANAGER",
    "X-EVOLUTION-ASSISTANT",
    "X-EVOLUTION-BLOG-URL",
    "X-EVOLUTION-VIDEO-URL",
    "X-EVOLUTION-CALURI",
    "X-EVOLUTION-FBURL",
];

pub(crate) fn is_internal(logical: &[u8]) -> bool {
    let Some(p) = contacts_core::Prop::parse(logical) else {
        return false;
    };
    let name = String::from_utf8_lossy(p.name).to_ascii_uppercase();
    name.starts_with("X-EVOLUTION-") && !KEPT_EVOLUTION.contains(&name.as_str())
}

/// Parameters that carry a list member's name and card, which a contact list needs to round-trip.
const KEPT_PARAM_PREFIX: &[u8] = b"X-EVOLUTION-DEST-";

/// The line without its `X-EVOLUTION-*` parameters (EDS adds `X-EVOLUTION-E164` to phone numbers), except the
/// list-member ones. A parameter split by a fold is left alone.
fn without_internal_params(line: &[u8]) -> Cow<'_, [u8]> {
    const TAG: &[u8] = b";X-EVOLUTION-";
    let mut out: Option<Vec<u8>> = None;
    let mut i = 0;
    let mut quoted = false;
    let mut last = 0;
    while i < line.len() {
        match line[i] {
            b'"' => quoted = !quoted,
            b':' if !quoted => break,
            b'\r' | b'\n' if !quoted => break,
            b';' if !quoted
                && line.len() >= i + TAG.len()
                && line[i..i + TAG.len()].eq_ignore_ascii_case(TAG)
                && !line[i + 1..]
                    .get(..KEPT_PARAM_PREFIX.len())
                    .is_some_and(|h| h.eq_ignore_ascii_case(KEPT_PARAM_PREFIX)) =>
            {
                let mut j = i + 1;
                let mut q = false;
                while j < line.len() {
                    match line[j] {
                        b'"' => q = !q,
                        b';' | b':' if !q => break,
                        b'\r' | b'\n' => break,
                        _ => {}
                    }
                    j += 1;
                }
                if matches!(line.get(j), Some(b';' | b':')) {
                    let o = out.get_or_insert_with(Vec::new);
                    o.extend_from_slice(&line[last..i]);
                    last = j;
                    i = j;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    match out {
        Some(mut o) => {
            o.extend_from_slice(&line[last..]);
            Cow::Owned(o)
        }
        None => Cow::Borrowed(line),
    }
}

/// Every line break (CRLF or bare LF, including those inside a fold) as CRLF.
fn crlf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 16);
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\r' if bytes.get(i + 1) == Some(&b'\n') => {}
            b'\n' => out.extend_from_slice(b"\r\n"),
            _ => out.push(b),
        }
    }
    out
}

/// The picture line for a `PHOTO`/`LOGO` that links to a local file: the file's bytes inline, or nothing when the
/// file cannot be read. None when the line is not such a link.
fn local_picture(logical: &[u8], v4: bool, reader: &dyn PhotoReader) -> Option<Vec<u8>> {
    let p = contacts_core::Prop::parse(logical)?;
    let name = String::from_utf8_lossy(p.name).to_ascii_uppercase();
    if name != "PHOTO" && name != "LOGO" {
        return None;
    }
    let link = String::from_utf8_lossy(p.value);
    let link = link.trim();
    if !link
        .get(..5)
        .is_some_and(|h| h.eq_ignore_ascii_case("file:"))
    {
        return None;
    }
    Some(
        reader
            .read(link)
            .map(|b| inline_picture_line(&name, &b, v4))
            .unwrap_or_default(),
    )
}

/// The vCard text of one card: its lines minus EDS-internal ones, ending in a line break. A picture stored as a
/// link to a local file is written inline (read through `reader`) or left out; no `file:` link leaves the app.
pub fn card_text(card: &Card, reader: &dyn PhotoReader) -> Vec<u8> {
    card_text_as(card, reader, None)
}

/// `card_text` for a card about to be created: with `uid`, the card's UID line (however it is written or
/// folded) becomes `UID:<uid>`.
pub fn card_text_as(card: &Card, reader: &dyn PhotoReader, uid: Option<&str>) -> Vec<u8> {
    let mut uid_done = false;
    let doc = card.document();
    let mut raw = Vec::with_capacity(doc.bytes().len());
    let v4 = (0..doc.len())
        .filter_map(|i| doc.logical(i))
        .filter_map(|l| {
            contacts_core::Prop::parse(&l).and_then(|p| {
                p.is("VERSION")
                    .then(|| p.value.trim_ascii().starts_with(b"4"))
            })
        })
        .next()
        .unwrap_or(false);
    for i in 0..doc.len() {
        let (Some(line), Some(logical)) = (doc.line(i), doc.logical(i)) else {
            continue;
        };
        if is_internal(&logical) {
            continue;
        }
        if let Some(uid) = uid
            && contacts_core::Prop::parse(&logical).is_some_and(|p| p.is("UID"))
        {
            if !uid_done {
                uid_done = true;
                raw.extend_from_slice(format!("UID:{}\r\n", escaped(uid)).as_bytes());
            }
            continue;
        }
        match local_picture(&logical, v4, reader) {
            Some(inline) => raw.extend_from_slice(&inline),
            None => raw.extend_from_slice(&without_internal_params(line)),
        }
    }
    let mut out = crlf(&raw);
    if !out.is_empty() && !out.ends_with(b"\r\n") {
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Text as the value of a property.
pub(crate) fn escaped(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
}

/// Several cards, one after another.
pub fn cards_text(cards: &[&Card], reader: &dyn PhotoReader) -> Vec<u8> {
    cards.iter().flat_map(|c| card_text(c, reader)).collect()
}

/// A copied contact: the card for applications that ask for a vCard, and readable text for all others.
#[derive(Clone)]
pub struct ContactClip {
    pub card: Vec<u8>,
    pub text: String,
}

const CARD_TYPES: [&str; 2] = ["text/vcard", "text/x-vcard"];
const TEXT_TYPES: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];

impl AsMimeTypes for ContactClip {
    fn available(&self) -> Cow<'static, [String]> {
        CARD_TYPES
            .iter()
            .chain(&TEXT_TYPES)
            .map(|s| s.to_string())
            .collect()
    }

    fn as_bytes(&self, mime_type: &str) -> Option<Cow<'static, [u8]>> {
        if CARD_TYPES.contains(&mime_type) {
            Some(Cow::Owned(self.card.clone()))
        } else if TEXT_TYPES.contains(&mime_type) {
            Some(Cow::Owned(self.text.clone().into_bytes()))
        } else {
            None
        }
    }
}

/// The suggested file name: the card's name for one card, `Contacts.vcf` for several.
pub fn file_name(names: &[&str]) -> String {
    match names {
        [one] => {
            let clean: String = one
                .chars()
                .map(|c| if c == '/' || c.is_control() { '_' } else { c })
                .collect();
            let clean = clean.trim().trim_start_matches('.');
            if clean.is_empty() {
                "Contact.vcf".into()
            } else {
                format!("{clean}.vcf")
            }
        }
        _ => "Contacts.vcf".into(),
    }
}

/// Writes `bytes` to `path` in one step: a temporary file in the same folder, then a rename. A failure leaves
/// neither a partial file at `path` nor a temporary file.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
    let dir = dir.unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file name"))?;
    let mut tmp: PathBuf = dir.to_path_buf();
    tmp.push(format!(
        ".{}.{}.part",
        name.to_string_lossy(),
        std::process::id()
    ));
    // The temp file is removed only when this call created it.
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use contacts_core::NoPhotos;

    const ANN: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:ann-1\r\nFN:Ann Placeholder\r\nN:Placeholder;Ann;;;\r\n\
        NOTE:A long note that is folded onto a second line because it\r\n  runs past the limit\r\n\
        X-EVOLUTION-WEBDAV-ETAG:\"abc\"\r\nX-EVOLUTION-FILE-AS:Placeholder\\, Ann\r\n\
        X-EVOLUTION-SPOUSE:Bob\r\nREV:2026-12-01T10:00:00Z\r\nEND:VCARD\r\n";

    const ANN_OUT: &str = "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:ann-1\r\nFN:Ann Placeholder\r\nN:Placeholder;Ann;;;\r\n\
        NOTE:A long note that is folded onto a second line because it\r\n  runs past the limit\r\n\
        X-EVOLUTION-SPOUSE:Bob\r\nREV:2026-12-01T10:00:00Z\r\nEND:VCARD\r\n";

    #[test]
    fn a_created_copy_gets_the_new_uid_whatever_the_old_uid_line_looked_like() {
        for old in [
            "UID:ann-1\r\n",
            "uid;VALUE=text:ann-1\r\n",
            "UID:ann-1-with-a-long-tail-that-gets\r\n  folded\r\n",
        ] {
            let c = Card::parse(&format!(
                "BEGIN:VCARD\r\nVERSION:3.0\r\n{old}FN:Ann\r\nEND:VCARD\r\n"
            ));
            assert_eq!(
                String::from_utf8(card_text_as(&c, &NoPhotos, Some("new-9"))).unwrap(),
                "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:new-9\r\nFN:Ann\r\nEND:VCARD\r\n"
            );
        }
    }

    #[test]
    fn a_created_copy_carries_the_picture_inline_with_a_plain_type() {
        let c = Card::parse(
            "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:a\r\nFN:Ann\r\n\
             PHOTO;VALUE=uri:file:///x/photos/a_photo-file0.image-2FPNG\r\nEND:VCARD\r\n",
        );
        let png: Vec<u8> = b"\x89PNG\r\n\x1a\n\0\0\0\0".to_vec();
        let reader = |l: &str| (l.ends_with("image-2FPNG")).then(|| png.clone());
        let out = String::from_utf8(card_text_as(&c, &reader, None)).unwrap();
        assert_eq!(
            out,
            "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:a\r\nFN:Ann\r\n\
             PHOTO;ENCODING=b;TYPE=PNG:iVBORw0KGgoAAAAA\r\nEND:VCARD\r\n"
        );
    }

    #[test]
    fn strips_internal_lines_and_keeps_the_rest_byte_for_byte() {
        let c = Card::parse(ANN);
        assert_eq!(
            String::from_utf8(card_text(&c, &NoPhotos)).unwrap(),
            ANN_OUT
        );
    }

    #[test]
    fn failed_write_leaves_the_old_file_and_no_temp() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.vcf");
        std::fs::write(&p, "old").unwrap();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let denied = write_whole(&p, b"new").is_err();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        // A root user ignores the mode; then nothing can be proven here and the test must say so.
        assert!(
            denied,
            "write into a read-only folder succeeded (running as root?)"
        );
        assert_eq!(std::fs::read(&p).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_contact_list_exports_with_its_members_and_comes_back_a_list() {
        let c = Card::parse(
            "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:l1\r\nFN:Book club\r\nX-EVOLUTION-LIST:TRUE\r\n\
             X-EVOLUTION-LIST-SHOW-ADDRESSES:TRUE\r\n\
             EMAIL;X-EVOLUTION-DEST-NAME=Ann Placeholder;X-EVOLUTION-DEST-CONTACT-UID=ann-1;X-EVOLUTION-E164=1:ann@example.test\r\n\
             END:VCARD\r\n",
        );
        assert!(matches!(c.contact().kind, contacts_core::Kind::MailingList));
        let out = String::from_utf8(card_text(&c, &NoPhotos)).unwrap();
        assert!(!out.contains("E164"));
        let back = Card::parse(&out);
        assert!(matches!(
            back.contact().kind,
            contacts_core::Kind::MailingList
        ));
        let m = &back.contact().members;
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].name, "Ann Placeholder");
        assert_eq!(m[0].uid.as_deref(), Some("ann-1"));
    }
}
