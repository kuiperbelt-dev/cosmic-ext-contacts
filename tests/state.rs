//! The window's state logic with hand-written contacts. No widgets, no EDS.

use contacts_core::ContactId;
use cosmic_ext_contacts::list::{Line, row_h};
use cosmic_ext_contacts::settings::{Config, SortBy};
use cosmic_ext_contacts::state::{ListView, Nav, Service, State};
use eds::{Book, CardBatch, Event, Status, Unavailable};

fn book(uid: &str, name: &str, writable: bool, status: Status) -> Book {
    Book {
        uid: uid.into(),
        name: name.into(),
        account: String::new(),
        account_uid: format!("acct-{uid}"),
        writable,
        status,
    }
}

fn card(uid: &str, given: &str, family: &str, extra: &str) -> String {
    format!(
        "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{uid}\r\nFN:{given} {family}\r\nN:{family};{given};;;\r\n{extra}END:VCARD\r\n"
    )
}

fn cards(book: &str, added: Vec<String>) -> Event {
    Event::Cards(CardBatch {
        book: book.into(),
        added,
        ..CardBatch::default()
    })
}

fn id(book: &str, uid: &str) -> ContactId {
    ContactId::new(book, uid)
}

fn names(s: &State) -> Vec<String> {
    s.lines()
        .items()
        .iter()
        .map(|l| match l {
            Line::Heading(h) => format!("#{}", h.0),
            Line::Contact(i) => s.directory().get(i).unwrap().contact().display_name.clone(),
        })
        .collect()
}

/// Two books: "Personal" (p) with Ann, Bea, Boris; "Work" (w) with Carl. Loaded, EDS available.
/// Four people, sorted by first name.
fn loaded() -> State {
    let config = Config {
        sort: SortBy::First,
        ..Config::default()
    };
    let mut s = State::new(config, 1080.0);
    s.apply_events([
        Event::Available,
        Event::BookFound(book("p", "Personal", true, Status::Ready)),
        Event::BookFound(book("w", "Work", false, Status::Ready)),
        cards(
            "p",
            vec![
                card("a", "Ann", "Placeholder", "CATEGORIES:Book club\r\n"),
                card("b", "Bea", "Example", "CATEGORIES:Book club,Chess\r\n"),
                card("c", "Boris", "Sample", ""),
            ],
        ),
        cards("w", vec![card("d", "Carl", "Mock", "ORG:Example Co\r\n")]),
        Event::FirstLoadFinished { book: "p".into() },
        Event::FirstLoadFinished { book: "w".into() },
    ]);
    s
}

#[test]
fn contacts_arrive_sorted_under_letter_headings() {
    let s = loaded();
    assert_eq!(
        names(&s),
        [
            "#A",
            "Ann Placeholder",
            "#B",
            "Bea Example",
            "Boris Sample",
            "#C",
            "Carl Mock"
        ]
    );
    assert_eq!(s.all_count(), 4);
    assert_eq!(s.book_count("p"), 3);
    assert_eq!(s.book_count("w"), 1);
    assert_eq!(
        s.groups(),
        [("Book club".to_string(), 2), ("Chess".to_string(), 1)]
    );
    assert_eq!(s.list_view(), ListView::Rows);
}

#[test]
fn search_covers_the_chosen_scope_and_has_no_headings() {
    let mut s = loaded();
    s.set_nav(Nav::Book("p".into()));
    s.set_query("example");
    // Carl works at "Example Co" but is in the other book.
    assert_eq!(names(&s), ["Bea Example"]);
    s.search_everywhere();
    assert_eq!(names(&s), ["Bea Example", "Carl Mock"]);
}

#[test]
fn a_search_selects_its_first_hit_whatever_was_selected() {
    let mut s = loaded();
    s.set_query("bo");
    assert_eq!(s.selected(), Some(&id("p", "c")));
    // Boris is among the hits for "b" too, but Bea heads them.
    s.set_query("b");
    assert_eq!(s.selected(), Some(&id("p", "b")));
    s.set_query("carl");
    assert_eq!(s.selected(), Some(&id("w", "d")));
}

fn long_list() -> State {
    let mut s = State::new(Config::default(), 1080.0);
    let many: Vec<String> = (0..200)
        .map(|i| card(&format!("u{i:03}"), &format!("Name{i:03}"), "Mmm", ""))
        .collect();
    s.apply_events([
        Event::Available,
        Event::BookFound(book("p", "Personal", true, Status::Ready)),
        cards("p", many),
        Event::FirstLoadFinished { book: "p".into() },
    ]);
    s.view_h = 600.0;
    s
}

#[test]
fn a_contact_arriving_above_the_view_keeps_the_rows_on_screen_in_place() {
    let mut s = long_list();
    s.scrolled(5000.0, 600.0);
    let before = s.lines().anchor(s.offset, s.view_h).unwrap();
    let before_inside = before.inside;
    let out = s.apply_events([cards("p", vec![card("new", "Aaa", "Aaaa", "")])]);
    // "Aaa Aaaa" sorts before every "Mmm": one heading and one row, 32 + 56 px, land above the view.
    assert_eq!(out.scroll, Some(5000.0 + 32.0 + row_h()));
    let after = s.lines().anchor(s.offset, s.view_h).unwrap();
    assert_eq!(after.line, before.line);
    assert_eq!(after.inside, before_inside);
}

#[test]
fn a_changed_card_updates_the_card_on_screen() {
    let mut s = loaded();
    s.select(id("p", "a"), true);
    assert_eq!(s.selected_entry().unwrap().contact().organization.name, "");
    let out = s.apply_events([Event::Cards(CardBatch {
        book: "p".into(),
        changed: vec![card("a", "Ann", "Placeholder", "ORG:Sample Software\r\n")],
        ..CardBatch::default()
    })]);
    assert_eq!(s.selected(), Some(&id("p", "a")));
    assert_eq!(
        s.selected_entry().unwrap().contact().organization.name,
        "Sample Software"
    );
    assert_eq!(out.touched, vec![id("p", "a")]);
    assert!(!s.card_gone);
}

#[test]
fn a_changed_name_moves_the_row_and_keeps_the_selection() {
    let mut s = loaded();
    s.select(id("p", "a"), true);
    s.apply_events([Event::Cards(CardBatch {
        book: "p".into(),
        changed: vec![card("a", "Zed", "Placeholder", "")],
        ..CardBatch::default()
    })]);
    assert_eq!(s.selected(), Some(&id("p", "a")));
    assert_eq!(names(&s).last().unwrap(), "Zed Placeholder");
}

#[test]
fn a_removed_card_that_was_shown_leaves_a_note() {
    let mut s = loaded();
    s.select(id("p", "a"), true);
    s.apply_events([Event::Cards(CardBatch {
        book: "p".into(),
        removed: vec!["a".into()],
        ..CardBatch::default()
    })]);
    assert_eq!(s.selected(), None);
    assert!(s.card_gone);
    s.select(id("p", "b"), true);
    assert!(!s.card_gone);
}

#[test]
fn an_address_book_that_vanishes_takes_its_contacts_and_its_scope_with_it() {
    let mut s = loaded();
    s.set_nav(Nav::Book("w".into()));
    s.select(id("w", "d"), true);
    let out = s.apply_events([Event::BookGone { uid: "w".into() }]);
    assert_eq!(s.nav, Nav::All);
    assert_eq!(s.all_count(), 3);
    assert_eq!(s.selected(), None);
    assert!(s.card_gone);
    assert!(s.book("w").is_none());
    assert_eq!(out.touched, vec![id("w", "d")]);
    assert_eq!(s.lines().contact_count(), 3);
}

#[test]
fn a_service_that_goes_away_keeps_the_cards_and_shows_a_banner() {
    let mut s = loaded();
    s.apply_events([Event::Unavailable(Unavailable::ServiceLost)]);
    assert_eq!(s.list_view(), ListView::Rows);
    assert_eq!(s.service_banner(), Some(Unavailable::ServiceLost));
    s.apply_events([Event::Available]);
    assert_eq!(s.service, Service::Available);
    assert_eq!(s.service_banner(), None);
}

#[test]
fn show_waits_for_the_contact_and_then_selects_it_in_all_contacts() {
    let mut s = State::new(Config::default(), 1080.0);
    s.show(id("p", "c"));
    s.apply_events([
        Event::Available,
        Event::BookFound(book("p", "Personal", true, Status::Loading)),
    ]);
    assert_eq!(s.selected(), None);
    s.apply_events([cards(
        "p",
        vec![
            card("a", "Ann", "Placeholder", ""),
            card("c", "Boris", "Sample", ""),
        ],
    )]);
    assert_eq!(s.selected(), Some(&id("p", "c")));
    assert_eq!(s.nav, Nav::All);
    assert_eq!(s.query, "");
    assert!(s.lines().contains(&id("p", "c")));
}

#[test]
fn a_saved_contact_that_has_not_arrived_yet_is_waited_for_not_called_gone() {
    let mut s = loaded();
    s.await_show(id("p", "new"));
    assert!(!s.card_gone);
    // Other changes arriving first do not end the wait.
    s.apply_events([cards("p", vec![card("z", "Zed", "Sample", "")])]);
    assert!(!s.card_gone);
    s.apply_events([cards("p", vec![card("new", "New", "Person", "")])]);
    assert_eq!(s.selected(), Some(&id("p", "new")));
}

#[test]
fn after_a_delete_the_next_contact_is_selected_and_the_one_before_at_the_end() {
    let mut s = loaded();
    s.select_edge(false);
    let first = s.selected().cloned().unwrap();
    s.hide(first);
    let next = s.selected_entry().unwrap().contact().display_name.clone();
    assert_eq!(next, "Bea Example");
    s.select_edge(true);
    let last = s.selected().cloned().unwrap();
    s.hide(last);
    let before = s.selected_entry().unwrap().contact().display_name.clone();
    assert_eq!(before, "Boris Sample");
}

#[test]
fn a_delete_of_another_contact_leaves_the_selection() {
    let mut s = loaded();
    s.select_edge(false);
    let kept = s.selected().cloned();
    s.hide(id("p", "b"));
    assert_eq!(s.selected().cloned(), kept);
}

#[test]
fn a_deleted_contact_that_is_made_again_is_listed() {
    let mut s = loaded();
    s.hide(id("p", "a"));
    s.apply_events([Event::Cards(CardBatch {
        book: "p".into(),
        removed: vec!["a".into()],
        ..CardBatch::default()
    })]);
    s.apply_events([cards("p", vec![card("a", "Ann", "Placeholder", "")])]);
    assert!(names(&s).contains(&"Ann Placeholder".to_string()));
}
