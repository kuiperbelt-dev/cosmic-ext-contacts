//! Copy and export, for the selected card.

use std::path::PathBuf;
use std::time::Duration;

use contacts_core::{Contact, ContactId, Kind};
use cosmic::app::Task;
use cosmic::widget::toaster::Toast;
use cosmic_ext_parts::transfer::Load;

use crate::actions;
use crate::app::{App, Message};
use crate::card::ActionKind;
use crate::edit_app::MenuId;
use crate::fl;
use crate::layout::Pane;
use crate::names;
use crate::share::{card_text, contact_load, file_name, write_whole};

#[derive(Clone, Debug)]
pub enum ShareMsg {
    /// The export finished: the file name written, or `None` when the write failed.
    Exported(Option<String>),
}

impl App {
    /// The selected card's text and display name. The app selects one card at a time. While a card is being
    /// edited this is the saved card: unsaved changes in the form are not shared.
    fn share_subject(&self) -> Option<(Vec<u8>, String)> {
        let e = self.state.selected_entry()?;
        Some((
            card_text(e.card(), &crate::edit_app::read_link),
            e.contact().display_name.clone(),
        ))
    }

    /// What a person dragged out of the list takes along. The text is the name, then each phone number and email
    /// address on a line of its own.
    pub(crate) fn drag_load(&self, id: &ContactId) -> Option<Load> {
        let e = self.state.directory().get(id)?;
        let c = e.contact();
        let name = names::display_name(c, self.state.config.name_order);
        let text = std::iter::once(name.as_str())
            .chain(c.phones.iter().map(|p| p.value.as_str()))
            .chain(c.emails.iter().map(|m| m.value.as_str()))
            .collect::<Vec<_>>()
            .join("\n");
        let card = card_text(e.card(), &crate::edit_app::read_link);
        Some(contact_load(&name, card, text))
    }

    /// Writes to the selected contact. With several addresses and none preferred, the card asks which.
    pub(crate) fn email_selected(&mut self) -> Task<Message> {
        let Some(e) = self.state.selected_entry() else {
            return Task::none();
        };
        let c = e.contact();
        let emails = &c.emails;
        if matches!(c.kind, Kind::MailingList | Kind::AppleGroup) {
            return match actions::mail_all(emails.iter().map(|m| m.value.as_str())) {
                Some(launch) => self.launch(launch),
                None => Task::none(),
            };
        }
        if emails.len() > 1 && !emails.iter().any(|m| m.preferred) {
            self.state.pane = Pane::Card;
            self.ed.menu = Some(MenuId::Action(ActionKind::Mail));
            return Task::none();
        }
        match Contact::primary(emails).and_then(|m| actions::mail(&m.value)) {
            Some(launch) => self.launch(launch),
            None => Task::none(),
        }
    }

    /// Offers the vCard and readable text; the application pasted into takes the one it asks for.
    pub(crate) fn copy_contact(&mut self) -> Task<Message> {
        let (Some((card, name)), Some(view)) = (self.share_subject(), self.card_view()) else {
            return Task::none();
        };
        let clip = contact_load(&name, card, view.plain_text());
        let toast = self.toast(fl!("share-copied", name = name), 2);
        Task::batch([cosmic::iced::clipboard::write_data(clip), toast])
    }

    pub(crate) fn export_vcard(&mut self) -> Task<Message> {
        let Some((text, name)) = self.share_subject() else {
            return Task::none();
        };
        let suggested = file_name(&[name.as_str()]);
        cosmic::task::future(async move {
            let path = choose_path(&suggested).await;
            let done = match path {
                None => return Message::None,
                Some(p) => {
                    let shown = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    tokio::task::spawn_blocking(move || write_whole(&p, &text).ok().map(|_| shown))
                        .await
                        .ok()
                        .flatten()
                }
            };
            Message::Share(ShareMsg::Exported(done))
        })
    }

    pub(crate) fn share_msg(&mut self, m: ShareMsg) -> Task<Message> {
        match m {
            ShareMsg::Exported(Some(file)) => self.toast(fl!("share-exported", file = file), 3),
            ShareMsg::Exported(None) => self.toasts_error(),
        }
    }

    fn toasts_error(&mut self) -> Task<Message> {
        self.toasts
            .push(Toast::new(fl!("share-export-failed")).duration(Duration::from_secs(5)))
            .map(cosmic::Action::App)
    }
}

async fn choose_path(suggested: &str) -> Option<PathBuf> {
    // The tests have no file chooser portal: they name the file.
    if std::env::var("CONTACTS_TEST_MODE").as_deref() == Ok("1")
        && let Some(p) = std::env::var_os("CONTACTS_TEST_EXPORT")
    {
        return Some(PathBuf::from(p));
    }
    use cosmic::dialog::file_chooser;
    let r = file_chooser::save::Dialog::new()
        .title(fl!("share-export-title"))
        .file_name(suggested.to_string())
        .save_file()
        .await;
    r.ok()?.url()?.to_file_path().ok()
}
