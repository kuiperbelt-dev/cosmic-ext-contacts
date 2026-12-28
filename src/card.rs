//! What the card pane shows for a contact: which fields, in which order, and what a click on each one opens.
//! Pure data; `app.rs` turns it into widgets.

use contacts_core::{
    Contact, ContactId, Directory, Entry, Kind, Label, Labeled, ListKind, NameParts, NameSource,
    Organization, PartialDate, Related, label_choices,
};

use crate::actions::{self, Handlers, Launch, MapChoice};
use crate::fl;
use crate::layout::Slot;
use crate::names;
use crate::settings::NameOrder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Phone,
    Email,
    Address,
    Url,
    Messaging,
    Social,
    Date,
    Related,
    Nickname,
    Company,
    Title,
    Role,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub kind: FieldKind,
    /// The label as shown ("Mobile", "Home"); empty when the entry has none.
    pub label: String,
    pub text: String,
    /// The value as stored, for the copy button; `text` writes invisible characters out.
    pub raw: String,
    /// What a click on the value does.
    pub click: Option<Launch>,
    /// Whether the copy button is offered.
    pub copyable: bool,
    /// The room the row takes; the form gives the field the same.
    pub slot: Slot,
}

/// A button in the row under the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Mail,
    Call,
    Message,
    Map,
    Web,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub email: String,
    pub open: Option<ContactId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardView {
    pub name: String,
    /// The letters of the avatar when the card has no photo.
    pub initials: String,
    pub kind: Kind,
    /// Weak names (a phone number used as the name) are drawn dimmer.
    pub name_is_weak: bool,
    /// Nickname, company, job title and role, in the rows after the name.
    pub work: Vec<Field>,
    /// The department of a card that is a company, shown under its name.
    pub department: String,
    pub actions: Vec<(ActionKind, Launch)>,
    /// The buttons that ask which value to use, with each value and what it opens: there are several, and the card
    /// prefers none.
    pub choices: Vec<(ActionKind, Vec<(String, Launch)>)>,
    pub fields: Vec<Field>,
    pub groups: Vec<String>,
    pub notes: String,
    pub members: Vec<Member>,
    pub book_name: Option<String>,
    pub read_only: bool,
    pub has_photo: bool,
}

impl CardView {
    /// The contact as people write it down: name, job and company, then each way to reach them on its own line.
    /// Notes, dates and relations stay out, since a paste often goes to someone else.
    pub fn plain_text(&self) -> String {
        let mut lines = vec![self.name.clone()];
        let named = |k: FieldKind| self.work.iter().filter(move |f| f.kind == k);
        lines.extend(
            named(FieldKind::Title)
                .chain(named(FieldKind::Company))
                .map(|f| f.text.clone()),
        );
        lines.extend(self.fields.iter().filter_map(|f| match f.kind {
            FieldKind::Phone | FieldKind::Email if !f.label.is_empty() => {
                Some(format!("{}: {}", f.label, f.text))
            }
            FieldKind::Phone | FieldKind::Email | FieldKind::Address | FieldKind::Url => {
                Some(f.text.clone())
            }
            _ => None,
        }));
        lines.extend(self.members.iter().map(|m| match m.name.as_str() {
            "" => m.email.clone(),
            name if name == m.email => m.email.clone(),
            name => format!("{name} <{}>", m.email),
        }));
        lines.retain(|l| !l.is_empty());
        lines.join("\n")
    }
}

pub struct Ctx<'a> {
    pub dir: &'a Directory,
    pub name_order: NameOrder,
    pub map: MapChoice,
    pub handlers: Handlers,
    pub book_name: Option<String>,
    pub read_only: bool,
}

pub fn month_name(m: u8) -> String {
    match m {
        1 => fl!("month-1"),
        2 => fl!("month-2"),
        3 => fl!("month-3"),
        4 => fl!("month-4"),
        5 => fl!("month-5"),
        6 => fl!("month-6"),
        7 => fl!("month-7"),
        8 => fl!("month-8"),
        9 => fl!("month-9"),
        10 => fl!("month-10"),
        11 => fl!("month-11"),
        _ => fl!("month-12"),
    }
}

pub fn format_date(d: PartialDate) -> String {
    let month = month_name(d.month);
    match d.year {
        Some(y) => fl!("date-full", month = month, day = d.day, year = y),
        None => fl!("date-short", month = month, day = d.day),
    }
}

/// The card a related name opens: the card its reference names, or the only card with exactly that name.
pub fn resolve_related(dir: &Directory, book: &str, r: &Related) -> Option<ContactId> {
    if let Some(reference) = &r.reference {
        let uid = reference.strip_prefix("urn:uuid:").unwrap_or(reference);
        let same = ContactId::new(book, uid);
        if dir.get(&same).is_some() {
            return Some(same);
        }
    }
    dir.only_named(&r.name).map(|e| e.id().clone())
}

/// A built-in label name, or a word of the app's own, as people write it: "iPhone", "Work fax".
pub(crate) fn label_title(name: &str) -> String {
    if name == "iphone" {
        return "iPhone".to_string();
    }
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A contact's label as it is shown. One that was typed stays exactly as typed. A custom label that is one of the
/// built-in words ("spouse", read from a TYPE list) reads like the built-in one.
pub(crate) fn shown_label(label: &Label) -> String {
    let built_in = [
        ListKind::Phones,
        ListKind::Emails,
        ListKind::Dates,
        ListKind::Related,
    ]
    .iter()
    .any(|k| label_choices(*k).contains(&label.name.as_str()));
    if label.custom && !built_in {
        label.name.clone()
    } else {
        label_title(&label.name)
    }
}

/// The caption of a built-in label of an email or an address: "Home" alone does not say which of the two it is.
pub(crate) fn kind_caption(kind: ListKind, label: &str) -> Option<String> {
    Some(match (kind, label) {
        (ListKind::Emails, "home") => fl!("caption-home-email"),
        (ListKind::Emails, "work") => fl!("caption-work-email"),
        (ListKind::Emails, "other") => fl!("caption-other-email"),
        (ListKind::Addresses, "home") => fl!("caption-home-address"),
        (ListKind::Addresses, "work") => fl!("caption-work-address"),
        (ListKind::Addresses, "other") => fl!("caption-other-address"),
        _ => return None,
    })
}

fn field(kind: FieldKind, label: &str, text: &str, click: Option<Launch>) -> Field {
    Field {
        kind,
        label: label.to_string(),
        text: actions::escape_invisible(text),
        raw: text.to_string(),
        click: click.or_else(|| Some(actions::copy(text))),
        copyable: true,
        slot: Slot::Line,
    }
}

/// An address as the card writes it, a line for each of the form's lines, the city, region and postal code
/// sharing one.
fn address_lines(a: &contacts_core::Address) -> Vec<String> {
    let region = [a.region.as_str(), a.postal_code.as_str()]
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let city = [a.locality.as_str(), region.as_str()]
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(", ");
    [
        a.street.as_str(),
        a.extended.as_str(),
        a.po_box.as_str(),
        city.as_str(),
        a.country.as_str(),
    ]
    .iter()
    .filter(|p| !p.is_empty())
    .map(|p| actions::escape_invisible(p))
    .collect()
}

/// A row after the name: plain text that only copies.
fn work_row(kind: FieldKind, label: String, text: &str) -> Field {
    Field {
        kind,
        label,
        text: actions::escape_invisible(text),
        raw: text.to_string(),
        click: None,
        copyable: true,
        slot: Slot::Line,
    }
}

/// The most characters of a name the card shows; the model keeps all of it.
pub const NAME_LIMIT: usize = 200;
/// The most characters of the notes the card shows.
pub const NOTES_LIMIT: usize = 20_000;

/// `text` cut to `limit` characters with an ellipsis at the end when it was longer.
fn cap(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}\u{2026}", &text[..end]),
        None => text.to_string(),
    }
}

/// The chat accounts and profiles of a card: shown on the card, and in the form as they are (it cannot edit them).
pub fn chat_rows(c: &Contact) -> Vec<Field> {
    let mut out = Vec::new();
    for m in &c.messaging {
        out.push(field(
            FieldKind::Messaging,
            &label_title(&m.value.service),
            &m.value.address,
            None,
        ));
    }
    for s in &c.social {
        let text = if s.user.is_empty() { &s.url } else { &s.user };
        if text.is_empty() {
            continue;
        }
        out.push(field(
            FieldKind::Social,
            &label_title(&s.service),
            text,
            actions::web(&s.url),
        ));
    }
    out
}

/// Whether a contact is a company: it has no personal name and has an organization. Then the organization is the
/// contact's name, so the card and the form show no separate company line.
pub fn is_company(name: &NameParts, org: &Organization) -> bool {
    *name == NameParts::default() && !org.name.is_empty()
}

/// The slots of the rows the card shows, top to bottom: the rows after the name, the fields, the groups and the
/// notes. The form lays its fields out in the same order.
pub fn slots(v: &CardView) -> Vec<Slot> {
    let mut out: Vec<Slot> = v.work.iter().chain(&v.fields).map(|f| f.slot).collect();
    if !v.groups.is_empty() {
        out.push(Slot::Line);
    }
    if !v.notes.is_empty() {
        out.push(Slot::Notes);
    }
    out
}

pub fn build(entry: &Entry, ctx: &Ctx) -> CardView {
    let c: &Contact = entry.contact();
    let book = &entry.id().book;
    let mut fields = Vec::new();
    let mut buttons: Vec<(ActionKind, Launch)> = Vec::new();

    for p in &c.phones {
        fields.push(field(
            FieldKind::Phone,
            &shown_label(&p.label),
            &p.value,
            actions::call(&p.value, ctx.handlers),
        ));
    }
    for e in &c.emails {
        fields.push(field(
            FieldKind::Email,
            &kind_caption(ListKind::Emails, &e.label.name).unwrap_or_else(|| shown_label(&e.label)),
            &e.value,
            actions::mail(&e.value),
        ));
    }
    for a in &c.addresses {
        let text = a.value.one_line();
        if text.is_empty() {
            continue;
        }
        let mut f = field(
            FieldKind::Address,
            &kind_caption(ListKind::Addresses, &a.label.name)
                .unwrap_or_else(|| shown_label(&a.label)),
            &text,
            actions::map(&a.value, ctx.map, ctx.handlers),
        );
        f.text = address_lines(&a.value).join("\n");
        f.slot = Slot::Address {
            po_box: !a.value.po_box.is_empty(),
        };
        fields.push(f);
    }
    for u in &c.urls {
        fields.push(field(
            FieldKind::Url,
            &shown_label(&u.label),
            &u.value,
            actions::web(&u.value),
        ));
    }
    fields.extend(chat_rows(c));
    if let Some(b) = c.birthday {
        fields.push(Field {
            kind: FieldKind::Date,
            label: fl!("label-birthday"),
            text: format_date(b),
            raw: format_date(b),
            click: None,
            copyable: true,
            slot: Slot::Line,
        });
    }
    for d in &c.dates {
        fields.push(Field {
            kind: FieldKind::Date,
            label: if d.label.name.is_empty() {
                fl!("label-date")
            } else {
                shown_label(&d.label)
            },
            text: format_date(d.value),
            raw: format_date(d.value),
            click: None,
            copyable: true,
            slot: Slot::Line,
        });
    }
    for r in &c.related {
        let text = if r.value.name.is_empty() {
            r.value.reference.clone().unwrap_or_default()
        } else {
            r.value.name.clone()
        };
        if text.is_empty() {
            continue;
        }
        let open = resolve_related(ctx.dir, book, &r.value).map(Launch::Show);
        fields.push(Field {
            kind: FieldKind::Related,
            label: shown_label(&r.label),
            raw: text.clone(),
            text,
            click: open,
            copyable: true,
            slot: Slot::Line,
        });
    }

    // The buttons under the name use the preferred value of each kind.
    if let Some(e) = Contact::primary(&c.emails).and_then(|e| actions::mail(&e.value)) {
        buttons.push((ActionKind::Mail, e));
    }
    if let Some(p) = Contact::primary(&c.phones) {
        if let Some(l) = actions::call(&p.value, ctx.handlers) {
            buttons.push((ActionKind::Call, l));
        }
        if let Some(l) = actions::message(&p.value, ctx.handlers) {
            buttons.push((ActionKind::Message, l));
        }
    }
    if let Some(l) =
        Contact::primary(&c.addresses).and_then(|a| actions::map(&a.value, ctx.map, ctx.handlers))
    {
        buttons.push((ActionKind::Map, l));
    }
    if let Some(l) = Contact::primary(&c.urls).and_then(|u| actions::web(&u.value)) {
        buttons.push((ActionKind::Web, l));
    }

    let mut choices = Vec::new();
    let mut choose = |kind, list: &[Labeled<String>], open: &dyn Fn(&str) -> Option<Launch>| {
        if list.iter().any(|l| l.preferred) {
            return;
        }
        let all: Vec<(String, Launch)> = list
            .iter()
            .filter_map(|l| {
                let launch = open(&l.value)?;
                let value = actions::escape_invisible(&l.value);
                let label = shown_label(&l.label);
                Some((format!("{label} {value}").trim_start().to_string(), launch))
            })
            .collect();
        if all.len() > 1 {
            choices.push((kind, all));
        }
    };
    choose(ActionKind::Mail, &c.emails, &actions::mail);
    choose(ActionKind::Call, &c.phones, &|p| {
        actions::call(p, ctx.handlers)
    });
    choose(ActionKind::Message, &c.phones, &|p| {
        actions::message(p, ctx.handlers)
    });

    let is_the_name = is_company(&c.name, &c.organization);
    let mut work = Vec::new();
    if let Some(n) = c.nicknames.first().filter(|n| !n.is_empty()) {
        work.push(work_row(FieldKind::Nickname, fl!("add-nickname"), n));
    }
    if !is_the_name {
        let unit = c.organization.units.first().map_or("", String::as_str);
        let company: Vec<&str> = [c.organization.name.as_str(), unit]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        if !company.is_empty() {
            work.push(work_row(
                FieldKind::Company,
                fl!("add-company"),
                &company.join(" \u{b7} "),
            ));
        }
    }
    if !c.title.is_empty() {
        work.push(work_row(FieldKind::Title, fl!("add-title"), &c.title));
    }
    if !c.role.is_empty() {
        work.push(work_row(FieldKind::Role, fl!("add-role"), &c.role));
    }
    let department = if is_the_name {
        c.organization.units.first().cloned().unwrap_or_default()
    } else {
        String::new()
    };

    // A member the card names only by UID (an Apple group) is shown with the name and address of that contact.
    let members: Vec<Member> = c
        .members
        .iter()
        .map(|m| {
            let id = m.uid.as_ref().map(|u| ContactId::new(book, u));
            let known = id.as_ref().and_then(|id| ctx.dir.get(id));
            let (name, email) = match known {
                Some(k) if m.name.is_empty() && m.email.is_empty() => {
                    let k = k.contact();
                    (
                        names::display_name(k, ctx.name_order),
                        Contact::primary(&k.emails)
                            .map(|e| e.value.clone())
                            .unwrap_or_default(),
                    )
                }
                _ => (m.name.clone(), m.email.clone()),
            };
            Member {
                name,
                email,
                open: id.filter(|_| known.is_some()),
            }
        })
        // A member that names nobody known has nothing to show.
        .filter(|m| !(m.name.is_empty() && m.email.is_empty()))
        .collect();
    // A list is written to as a whole.
    if matches!(c.kind, Kind::MailingList | Kind::AppleGroup)
        && let Some(all) = actions::mail_all(members.iter().map(|m| m.email.as_str()))
    {
        buttons.retain(|(kind, _)| *kind != ActionKind::Mail);
        buttons.insert(0, (ActionKind::Mail, all));
        choices.retain(|(kind, _)| *kind != ActionKind::Mail);
    }

    CardView {
        name: cap(&names::display_name(c, ctx.name_order), NAME_LIMIT),
        initials: names::contact_initials(c),
        kind: c.kind,
        name_is_weak: matches!(
            c.name_source,
            NameSource::Unnamed | NameSource::Phone | NameSource::Email
        ),
        work,
        department,
        actions: buttons,
        choices,
        fields,
        groups: c.categories.clone(),
        notes: cap(&c.notes, NOTES_LIMIT),
        members,
        book_name: ctx.book_name.clone(),
        read_only: ctx.read_only,
        has_photo: c.photo.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contacts_core::Batch;

    fn dir(cards: &[(&str, &str, &str)]) -> Directory {
        let mut d = Directory::new();
        d.apply(Batch {
            put: cards
                .iter()
                .map(|(b, u, v)| {
                    (
                        ContactId::new(b, u),
                        format!("BEGIN:VCARD\r\nVERSION:3.0\r\nUID:{u}\r\n{v}END:VCARD\r\n"),
                    )
                })
                .collect(),
            remove: vec![],
        });
        d
    }

    const ALL: Handlers = Handlers {
        tel: true,
        sms: true,
        geo: true,
    };

    fn view(d: &Directory, book: &str, uid: &str, handlers: Handlers) -> CardView {
        build(
            d.get(&ContactId::new(book, uid)).unwrap(),
            &Ctx {
                dir: d,
                name_order: NameOrder::FirstLast,
                map: MapChoice::Automatic,
                handlers,
                book_name: Some("This computer".into()),
                read_only: false,
            },
        )
    }

    const ANN: &str = "FN:Ann Placeholder\r\nN:Placeholder;Ann;;;\r\nORG:Example Co\r\nTITLE:Engineer\r\n\
        TEL;TYPE=CELL:+1 555 0100\r\nTEL;TYPE=WORK:555 0111\r\n\
        EMAIL;TYPE=WORK:ann@example.test\r\n\
        ADR;TYPE=HOME:;;1 Main St;Sampletown;;12345;\r\n\
        URL:example.test\r\nBDAY:19800402\r\nNOTE:Likes tea.\r\nCATEGORIES:Book club\r\n";

    #[test]
    fn copied_text_has_what_reaches_a_person_and_no_private_notes() {
        let d = dir(&[("p", "a", ANN)]);
        assert_eq!(
            view(&d, "p", "a", ALL).plain_text(),
            "Ann Placeholder\nEngineer\nExample Co\nMobile: +1 555 0100\nWork: 555 0111\n\
             Work email: ann@example.test\n1 Main St\nSampletown, 12345\nexample.test"
        );
    }

    #[test]
    fn a_click_runs_the_fields_own_action() {
        let d = dir(&[("p", "a", ANN)]);
        let v = view(&d, "p", "a", ALL);
        let click = |i: usize| v.fields[i].click.clone();
        assert_eq!(click(0), Some(Launch::Open("tel:+15550100".into())));
        assert_eq!(
            click(2),
            Some(Launch::Open("mailto:ann@example.test".into()))
        );
        assert_eq!(
            click(3),
            Some(Launch::Open(
                "geo:0,0?q=1%20Main%20St%2C%20Sampletown%2C%2012345".into()
            ))
        );
        assert_eq!(click(4), Some(Launch::Open("https://example.test".into())));
    }

    #[test]
    fn the_buttons_use_the_preferred_value() {
        let d = dir(&[(
            "p",
            "a",
            "FN:Ann\r\nEMAIL:first@example.test\r\nEMAIL;TYPE=PREF:best@example.test\r\n",
        )]);
        let v = view(&d, "p", "a", ALL);
        assert_eq!(
            v.actions,
            [(
                ActionKind::Mail,
                Launch::Open("mailto:best@example.test".into())
            )]
        );
    }

    #[test]
    fn a_related_name_with_two_matches_or_none_opens_nothing() {
        let d = dir(&[
            (
                "p",
                "a",
                "FN:Ann Placeholder\r\nRELATED;TYPE=spouse:Bea Example\r\nRELATED;TYPE=friend:Zed Nobody\r\n",
            ),
            ("p", "b", "FN:Bea Example\r\n"),
            ("w", "c", "FN:Bea Example\r\n"),
        ]);
        let v = view(&d, "p", "a", ALL);
        assert_eq!(v.fields[0].click, None);
        assert_eq!(v.fields[1].click, None);
    }

    #[test]
    fn a_related_reference_is_looked_up_in_the_cards_own_book() {
        let d = dir(&[
            ("q", "a", "FN:Ann\r\nRELATED;TYPE=friend:urn:uuid:b\r\n"),
            ("q", "b", "FN:Bea\r\n"),
            ("p", "b", "FN:Other Bea\r\n"),
        ]);
        let v = view(&d, "q", "a", ALL);
        assert_eq!(
            v.fields[0].click,
            Some(Launch::Show(ContactId::new("q", "b")))
        );
    }
}
