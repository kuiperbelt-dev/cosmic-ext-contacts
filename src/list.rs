//! The contact list as a flat run of fixed-height lines, with the arithmetic for building only the visible
//! ones, keeping the scroll position when lines arrive, and jumping by letter or by typing.

use std::ops::Range;
use std::time::Duration;

use contacts_core::{ContactId, Heading};

/// Height of a letter heading.
pub const HEAD_H: f32 = 32.0;
/// Height of a contact row.
pub const ROW_H: f32 = 56.0;
/// Lines built beyond each edge of the view.
pub const OVERSCAN: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Heading(Heading),
    Contact(ContactId),
}

impl Line {
    pub fn height(&self) -> f32 {
        match self {
            Line::Heading(_) => HEAD_H,
            Line::Contact(_) => ROW_H,
        }
    }
}

/// A point in the list that survives lines being added or removed: the line at the top of the view and how far
/// it is scrolled.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub line: Line,
    pub inside: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Lines {
    items: Vec<Line>,
    /// `tops[i]` is the top of line `i`; the last entry is the total height.
    tops: Vec<f32>,
}

impl Lines {
    pub fn new(items: Vec<Line>) -> Lines {
        let mut tops = Vec::with_capacity(items.len() + 1);
        let mut y = 0.0;
        tops.push(y);
        for l in &items {
            y += l.height();
            tops.push(y);
        }
        Lines { items, tops }
    }

    pub fn items(&self) -> &[Line] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn total(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    pub fn top(&self, i: usize) -> f32 {
        self.tops[i]
    }

    pub fn contact_count(&self) -> usize {
        self.items
            .iter()
            .filter(|l| matches!(l, Line::Contact(_)))
            .count()
    }

    /// The largest useful scroll offset for a view of height `vh`.
    pub fn max_offset(&self, vh: f32) -> f32 {
        (self.total() - vh).max(0.0)
    }

    /// The lines that touch the view `[offset, offset + vh)`.
    pub fn visible(&self, offset: f32, vh: f32) -> Range<usize> {
        if self.items.is_empty() {
            return 0..0;
        }
        let off = offset.clamp(0.0, self.max_offset(vh));
        let first = self
            .tops
            .partition_point(|&y| y <= off)
            .saturating_sub(1)
            .min(self.items.len() - 1);
        let end = self
            .tops
            .partition_point(|&y| y < off + vh)
            .min(self.items.len());
        first..end.max(first + 1).min(self.items.len())
    }

    /// The visible lines plus the overscan on each side.
    pub fn built(&self, offset: f32, vh: f32) -> Range<usize> {
        let v = self.visible(offset, vh);
        v.start.saturating_sub(OVERSCAN)..(v.end + OVERSCAN).min(self.items.len())
    }

    pub fn position(&self, id: &ContactId) -> Option<usize> {
        self.items
            .iter()
            .position(|l| matches!(l, Line::Contact(c) if c == id))
    }

    pub fn contains(&self, id: &ContactId) -> bool {
        self.position(id).is_some()
    }

    /// The index of the first heading with this letter.
    pub fn heading_position(&self, h: Heading) -> Option<usize> {
        self.items
            .iter()
            .position(|l| matches!(l, Line::Heading(x) if *x == h))
    }

    /// The headings in order, for the letter strip.
    pub fn headings(&self) -> Vec<Heading> {
        self.items
            .iter()
            .filter_map(|l| match l {
                Line::Heading(h) => Some(*h),
                _ => None,
            })
            .collect()
    }

    /// The heading above line `i`, if there is one.
    pub fn heading_of(&self, i: usize) -> Option<Heading> {
        self.items[..=i.min(self.items.len().saturating_sub(1))]
            .iter()
            .rev()
            .find_map(|l| match l {
                Line::Heading(h) => Some(*h),
                _ => None,
            })
    }

    /// Whether a separator is drawn under line `i`: between two contact rows, but not next to a heading, the
    /// selected row (`selected` is its line index) or the end of the list.
    pub fn separator_after(&self, i: usize, selected: Option<usize>) -> bool {
        let both_contacts = matches!(self.items.get(i), Some(Line::Contact(_)))
            && matches!(self.items.get(i + 1), Some(Line::Contact(_)));
        both_contacts && selected != Some(i) && selected != Some(i + 1)
    }

    /// The heading to pin over the top of a view at `offset`: the section of the first line whose top is at or below
    /// the top edge. `None` when that line is itself a heading, which is then in view and needs no copy.
    pub fn pinned_heading(&self, offset: f32, vh: f32) -> Option<Heading> {
        let last = self.items.len().checked_sub(1)?;
        let off = offset.clamp(0.0, self.max_offset(vh));
        let first = self.tops[..=last].partition_point(|&y| y < off).min(last);
        match self.items[first] {
            Line::Heading(_) => None,
            Line::Contact(_) => self.heading_of(first),
        }
    }

    /// The next contact line after `from` (or the first one for `None`) in direction `dir` (+1 or -1).
    pub fn step_contact(&self, from: Option<usize>, dir: i32) -> Option<usize> {
        let mut i = match from {
            Some(i) => i as i64 + dir as i64,
            None if dir >= 0 => 0,
            None => self.items.len() as i64 - 1,
        };
        while i >= 0 && (i as usize) < self.items.len() {
            if matches!(self.items[i as usize], Line::Contact(_)) {
                return Some(i as usize);
            }
            i += dir as i64;
        }
        None
    }

    pub fn first_contact(&self) -> Option<usize> {
        self.step_contact(None, 1)
    }

    pub fn last_contact(&self) -> Option<usize> {
        self.step_contact(None, -1)
    }

    /// The offset that brings line `i` into view with the least movement; a contact right under its heading
    /// brings the heading too. `None` when it is already visible.
    pub fn reveal(&self, i: usize, offset: f32, vh: f32) -> Option<f32> {
        let top = if i > 0 && matches!(self.items[i - 1], Line::Heading(_)) {
            self.tops[i - 1]
        } else {
            self.tops[i]
        };
        let bottom = self.tops[i + 1];
        if top < offset {
            Some(top)
        } else if bottom > offset + vh {
            Some((bottom - vh).max(0.0))
        } else {
            None
        }
    }

    /// The top line of the view and the distance scrolled into it.
    pub fn anchor(&self, offset: f32, vh: f32) -> Option<Anchor> {
        if self.items.is_empty() {
            return None;
        }
        let i = self.visible(offset, vh).start;
        Some(Anchor {
            line: self.items[i].clone(),
            inside: (offset - self.tops[i]).max(0.0),
        })
    }

    /// Where the anchored line is now, as a scroll offset; `None` when the line is gone.
    pub fn restore(&self, a: &Anchor) -> Option<f32> {
        let i = self.items.iter().position(|l| *l == a.line)?;
        Some(self.tops[i] + a.inside)
    }
}

/// Characters typed in a row, until a pause.
#[derive(Clone, Debug, Default)]
pub struct TypeAhead {
    text: String,
    last: Option<Duration>,
}

/// A pause this long starts a new word.
pub const TYPE_PAUSE: Duration = Duration::from_millis(1000);

impl TypeAhead {
    /// Adds a character typed at `now` (any monotonic clock) and returns the text typed so far.
    pub fn push(&mut self, c: &str, now: Duration) -> &str {
        if self.last.is_none_or(|t| now.saturating_sub(t) > TYPE_PAUSE) {
            self.text.clear();
        }
        self.text.push_str(c);
        self.last = Some(now);
        &self.text
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(n: u32) -> Line {
        Line::Contact(ContactId::new("b", &format!("u{n}")))
    }

    fn h(ch: char) -> Line {
        Line::Heading(Heading(ch))
    }

    /// A, a1 a2, B, b1 b2 b3: heights 32 56 56 32 56 56 56.
    fn sample() -> Lines {
        Lines::new(vec![h('A'), c(1), c(2), h('B'), c(3), c(4), c(5)])
    }

    #[test]
    fn stepping_skips_headings_and_stops_at_the_ends() {
        let l = sample();
        assert_eq!(l.first_contact(), Some(1));
        assert_eq!(l.last_contact(), Some(6));
        assert_eq!(l.step_contact(Some(2), 1), Some(4));
        assert_eq!(l.step_contact(Some(4), -1), Some(2));
        assert_eq!(l.step_contact(Some(6), 1), None);
        assert_eq!(l.step_contact(Some(1), -1), None);
        assert_eq!(l.step_contact(None, 1), Some(1));
        assert_eq!(l.step_contact(None, -1), Some(6));
    }

    #[test]
    fn an_anchor_keeps_the_top_row_in_place_when_a_row_is_added_above() {
        let before = sample();
        // Scrolled 20 px into line 2 (top 88).
        let a = before.anchor(108.0, 100.0).unwrap();
        assert_eq!(a.line, c(2));
        assert_eq!(a.inside, 20.0);
        // A new contact lands under heading A, above the view.
        let after = Lines::new(vec![h('A'), c(0), c(1), c(2), h('B'), c(3), c(4), c(5)]);
        assert_eq!(after.restore(&a), Some(164.0));
    }
}
