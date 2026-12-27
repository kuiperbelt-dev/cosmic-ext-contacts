//! The undo of an import that is under way, kept in a file beside the drafts: closing the window cuts it off, and the
//! next start finishes it.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::leave::{decode_texts, encode_texts};

/// What `eds::TakeBack` takes back: the book, the cards added and the cards written over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfinished {
    pub book: String,
    pub added: Vec<String>,
    pub replaced: Vec<eds::Replaced>,
}

/// Where the file is, for drafts kept in `drafts`.
fn path(drafts: &Path) -> PathBuf {
    drafts.parent().unwrap_or(drafts).join("undo-import")
}

/// Writes the file whole or not at all, readable only by the user.
pub fn keep(drafts: &Path, u: &Unfinished) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = path(drafts);
    std::fs::create_dir_all(path.parent().unwrap_or(drafts))?;
    let count = u.added.len().to_string();
    let mut texts = vec![u.book.as_str(), &count];
    texts.extend(u.added.iter().map(String::as_str));
    for r in &u.replaced {
        texts.extend([r.written.as_str(), &r.old]);
    }
    let part = path.with_extension("part");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&part)?;
    f.write_all(&encode_texts(&texts))?;
    f.sync_all()?;
    std::fs::rename(part, path)
}

/// The undo a run before this one did not finish.
pub fn left(drafts: &Path) -> Option<Unfinished> {
    let texts = decode_texts(&std::fs::read(path(drafts)).ok()?[..]).ok()?;
    let mut texts = texts.into_iter();
    let book = texts.next()?;
    let count: usize = texts.next()?.parse().ok()?;
    let added: Vec<String> = texts.by_ref().take(count).collect();
    if added.len() != count {
        return None;
    }
    let mut replaced = Vec::new();
    while let Some(written) = texts.next() {
        replaced.push(eds::Replaced {
            written,
            old: texts.next()?,
        });
    }
    Some(Unfinished {
        book,
        added,
        replaced,
    })
}

/// Gives up the undo left over for `book`, on disk and in `left`: what is imported into it now would look like what
/// that undo is to remove.
pub fn give_up(drafts: &Path, left: &mut Option<Unfinished>, book: &str) {
    if left.as_ref().is_some_and(|u| u.book == book) {
        *left = None;
        done(drafts);
    }
}

pub fn done(drafts: &Path) {
    let _ = std::fs::remove_file(path(drafts));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_import_into_the_book_gives_up_its_left_over_undo() {
        let dir = tempfile::tempdir().unwrap();
        let drafts = dir.path().join("app/drafts");
        let u = Unfinished {
            book: "b1".into(),
            added: vec!["card".into()],
            replaced: Vec::new(),
        };
        keep(&drafts, &u).unwrap();
        let mut waiting = Some(u.clone());
        give_up(&drafts, &mut waiting, "b2");
        assert_eq!((&waiting, left(&drafts)), (&Some(u.clone()), Some(u)));
        give_up(&drafts, &mut waiting, "b1");
        assert_eq!((waiting, left(&drafts)), (None, None));
    }

    #[test]
    fn an_unfinished_undo_is_there_at_the_next_start_until_it_is_done() {
        let dir = tempfile::tempdir().unwrap();
        let drafts = dir.path().join("app/drafts");
        assert_eq!(left(&drafts), None);
        let u = Unfinished {
            book: "b1".into(),
            added: vec!["BEGIN:VCARD\r\nFN:Zoë\r\nEND:VCARD\r\n".into()],
            replaced: vec![eds::Replaced {
                written: "new\n2\n".into(),
                old: "old".into(),
            }],
        };
        keep(&drafts, &u).unwrap();
        assert_eq!(left(&drafts), Some(u));
        done(&drafts);
        assert_eq!(left(&drafts), None);
    }
}
