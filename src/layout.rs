//! How many panes fit: the three width layouts of the window. And where the card's rows sit: the card and its
//! edit form share one row grid, so a field keeps its place when Edit is pressed.

use cosmic::theme;

use crate::app::CARD_PHOTO;

/// Width from which the sidebar, list and card sit side by side.
pub const WIDE_MIN: f32 = 960.0;
/// Width from which the list and card sit side by side.
pub const MEDIUM_MIN: f32 = 648.0;
/// The width the panes keep beside an open drawer: the list and the card stay in view.
pub const BESIDE_DRAWER_MIN: f32 = MEDIUM_MIN;

// ---- pane widths

/// The sidebar's and the list's widths until the user drags a divider.
pub const SIDEBAR_W: f32 = 240.0;
pub const LIST_W: f32 = 300.0;
/// The narrowest and widest the sidebar and the list can be dragged.
pub const SIDEBAR_MIN: f32 = 180.0;
pub const SIDEBAR_MAX: f32 = 360.0;
/// The list holds the photo, a name and the letter strip.
pub const LIST_MIN: f32 = 240.0;
pub const LIST_MAX: f32 = 480.0;
/// The card never gets narrower than this.
pub const CARD_MIN: f32 = 360.0;
/// The width of a divider between two panes.
pub const DIVIDER_W: f32 = 7.0;
/// Room taken by the dividers and the focus rings of the panes.
pub const PANES_SLACK: f32 = 28.0;

/// Which divider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Divider {
    /// Between the sidebar and the list.
    Sidebar,
    /// Between the list and the card.
    List,
}

/// The widths the sidebar and the list get in a window `window` wide: the wanted widths, held between their
/// minimum and maximum, with room left for the card. The sidebar counts only in the wide layout.
pub fn pane_widths(layout: Layout, window: f32, sidebar: f32, list: f32) -> (f32, f32) {
    let sidebar_max = SIDEBAR_MAX.min(window - LIST_MIN - CARD_MIN - PANES_SLACK);
    let sidebar = sidebar.clamp(SIDEBAR_MIN, sidebar_max.max(SIDEBAR_MIN));
    let taken = if layout == Layout::Wide { sidebar } else { 0.0 };
    let list_max = LIST_MAX.min(window - taken - CARD_MIN - PANES_SLACK);
    let list = list.clamp(LIST_MIN, list_max.max(LIST_MIN));
    (sidebar, list)
}

/// The width a saved setting stands for: 0 means the default.
pub fn saved_width(saved: u32, default: f32) -> f32 {
    if saved == 0 { default } else { saved as f32 }
}

// ---- the tile grid shared by the card and the edit form

/// The space at the sides of a tile.
pub const TILE_PAD_H: f32 = 14.0;
/// The height of the notes box.
pub const NOTES_H: f32 = 120.0;

/// The space under the content of a tile. Above it there is none: the label's row carries its own, and draws
/// its text this far below the middle of the row, where a caption of a tile stands.
pub fn tile_pad_v() -> f32 {
    f32::from(theme::spacing().space_xxs.saturating_sub(2).max(4))
}

/// The height of the small label at the top of a tile, a caption on the card and a menu button in the form.
pub fn label_h() -> f32 {
    f32::from(theme::spacing().space_l)
}

/// The height of one line of a value: an input, a menu button or a line of text.
pub fn value_h() -> f32 {
    24.0 + 2.0 * f32::from(theme::spacing().space_xxs)
}

/// The space above a text value, which puts it level with the text of an input.
pub fn text_top() -> f32 {
    f32::from(theme::spacing().space_xxs) - 1.0
}

/// The space between the lines of one value (the inputs of an address).
pub fn line_gap() -> f32 {
    f32::from(theme::spacing().space_xxxs)
}

/// The space between two tiles.
pub fn tile_gap() -> f32 {
    f32::from(theme::spacing().space_xxs)
}

/// The width of one cell at the right edge of a tile (copy, action, star, remove).
pub fn cell_w() -> f32 {
    f32::from(theme::spacing().space_l) + 4.0
}

/// The height of a name input of the header.
fn name_h() -> f32 {
    19.0 + 2.0 * f32::from(theme::spacing().space_xxs)
}

/// The height of a radio button with its label: at least as tall as a text button.
pub fn radio_h() -> f32 {
    let sp = theme::spacing();
    f32::from(sp.space_l).max(21.0 + 2.0 * f32::from(sp.space_xxs))
}

/// The height of the header: the picture, then the name (card) or the picture's buttons and three rows of name
/// inputs (form). The form's is the taller, so the card centers its name and buttons in the room left under the
/// picture.
pub fn header_h() -> f32 {
    let sp = theme::spacing();
    CARD_PHOTO
        + f32::from(sp.space_xxs)
        + f32::from(sp.space_l)
        + f32::from(sp.space_xs)
        + 2.0 * name_h()
        + radio_h()
        + 2.0 * f32::from(sp.space_xxs)
}
/// The widest the name inputs of the header grow.
pub const NAME_INPUTS_W: f32 = 420.0;

/// What a field takes up on the card and in the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// One line: a single input, a menu and an input, a date.
    Line,
    /// An address: street, second street line, an optional PO box, city, region and postal code, country.
    Address { po_box: bool },
    /// The notes box.
    Notes,
}

/// The number of input lines of a slot.
pub fn lines(slot: Slot) -> usize {
    match slot {
        Slot::Line => 1,
        Slot::Address { po_box } => 5 + usize::from(po_box),
        Slot::Notes => 1,
    }
}

/// The height of what a tile holds: its label and its value.
pub fn content_height(slot: Slot) -> f32 {
    match slot {
        Slot::Notes => label_h() + NOTES_H,
        _ => {
            let n = lines(slot) as f32;
            label_h() + n * value_h() + (n - 1.0) * line_gap()
        }
    }
}

/// The height of a tile: the same on the card and in the form.
pub fn tile_height(slot: Slot) -> f32 {
    content_height(slot) + tile_pad_v()
}

/// The y of the top of each tile below `start`, with the gap between tiles.
pub fn tops(slots: &[Slot], start: f32) -> Vec<f32> {
    let mut y = start;
    slots
        .iter()
        .map(|s| {
            let top = y;
            y += tile_height(*s) + tile_gap();
            top
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Sidebar, list and card.
    Wide,
    /// List and card; the sidebar opens over the list.
    Medium,
    /// One of list and card at a time; the sidebar opens over the window.
    Narrow,
}

impl Layout {
    pub fn for_width(width: f32) -> Layout {
        if width >= WIDE_MIN {
            Layout::Wide
        } else if width >= MEDIUM_MIN {
            Layout::Medium
        } else {
            Layout::Narrow
        }
    }
}

/// Width of the letter strip at the right edge of the list.
pub const STRIP_W: f32 = 24.0;
/// Height of the line between two rows; it is part of the row's height.
pub const SEPARATOR_H: f32 = 1.0;

/// Height of one slot of the letter strip at its smallest.
pub const STRIP_SLOT_MIN: f32 = 16.0;

/// What the letter strip shows in one of its equal slots, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripSlot {
    /// The strip entry with this index.
    Letter(usize),
    /// A gap standing for the entries left out.
    Dot,
}

/// The room under the strip that a message at the bottom of the window covers.
const STRIP_FOOT: f32 = 64.0;

/// The room a strip of `entries` leaves free under itself in a column `height` tall: what a message covers, when
/// every entry still fits above it, and none otherwise.
pub fn strip_foot(entries: usize, height: f32) -> f32 {
    if (height - STRIP_FOOT) / STRIP_SLOT_MIN >= entries as f32 {
        STRIP_FOOT
    } else {
        0.0
    }
}

/// The slots of a strip of `entries` entries in a column `height` tall. All entries when each can have a slot of
/// at least `STRIP_SLOT_MIN`; otherwise an odd number of slots, letters spread evenly from the first entry to the
/// last with a dot between each two.
pub fn strip_slots(entries: usize, height: f32) -> Vec<StripSlot> {
    if entries == 0 {
        return Vec::new();
    }
    let fit = (height / STRIP_SLOT_MIN).max(0.0) as usize;
    if fit >= entries || entries <= 2 {
        return (0..entries).map(StripSlot::Letter).collect();
    }
    let letters = fit.div_ceil(2).clamp(2, entries);
    let mut out = Vec::with_capacity(letters * 2 - 1);
    for i in 0..letters {
        if i > 0 {
            out.push(StripSlot::Dot);
        }
        // Rounded: index = i * (entries - 1) / (letters - 1).
        let span = entries - 1;
        let denom = letters - 1;
        out.push(StripSlot::Letter((i * span * 2 + denom) / (denom * 2)));
    }
    out
}

/// The pane a narrow window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    List,
    Card,
}

/// Where the arrow keys act.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone {
    Sidebar,
    #[default]
    List,
    Card,
}
