//! Delete with its toast, undo and redo of saved actions, and closing the window with work still in flight.

use std::time::{Duration, Instant};

use contacts_core::{Card, ContactId, Draft, DraftState, Edit, repair};
use cosmic::app::Task;
use eds::{DeleteOutcome, SaveOutcome, TakenBack};

use crate::app::{App, Message};
use crate::decide::{AfterDelete, DELETE_WAIT, Why, after_delete, can_delete, delete_refused};
use crate::edit_app::{
    EditMsg, HistoryJob, Key, Seen, Step, await_save, key_of, matcher_for, read_link,
};
use crate::fl;
use crate::import_undo::Unfinished;
use crate::leave::{Delete, hand_over, leave};
use crate::undo_toast::About;

/// How long the message about an undone creation offers Redo.
const REDO_WAIT: Duration = Duration::from_secs(15);

fn why_not_deleted(why: Why) -> String {
    match why {
        Why::Changed => fl!("toast-delete-changed"),
        Why::Offline => fl!("toast-delete-offline"),
        Why::SignedOut => fl!("toast-delete-signed-out"),
        Why::Failed => fl!("toast-delete-failed"),
    }
}

fn text_of(card: &Card) -> String {
    String::from_utf8_lossy(card.bytes()).into_owned()
}

impl App {
    // ---- delete

    pub(crate) fn delete_selected(&mut self) -> Task<Message> {
        if self.ed.session.is_some() {
            return Task::none();
        }
        let Some(e) = self.state.selected_entry() else {
            return Task::none();
        };
        let id = e.id().clone();
        let writable = self.state.book(&id.book).map(|b| b.book.writable);
        if !can_delete(writable) {
            return Task::none();
        }
        let name = crate::names::display_name(e.contact(), self.state.config.name_order);
        let whole = crate::share::card_text_as(e.card(), &read_link, None);
        let seen = Seen {
            text: text_of(e.card()),
            name: name.clone(),
            whole: String::from_utf8_lossy(&whole).into_owned(),
        };
        if let Some(refused) = self.refuse_delete(&id.book) {
            return refused;
        }
        self.ed.deletes.start(id.clone(), seen, Instant::now());
        if let Some(a) = &mut self.ed.aside {
            a.latest = false;
        }
        let y = self.state.hide(id.clone());
        self.after_selection();
        self.want_photos();
        let toast = self.undo_toasts.toast(
            About::Delete(id.clone()),
            fl!("toast-deleted", name = name),
            fl!("edit-undo"),
            Message::Edit(EditMsg::UndoDelete(Some(id.clone()))),
            DELETE_WAIT,
        );
        let toast = self.toasts.push(toast).map(cosmic::Action::App);
        Task::batch([toast, self.scroll_task(y)])
    }

    /// The message that refuses a delete in `book`, when it cannot be carried out now.
    fn refuse_delete(&mut self, book: &str) -> Option<Task<Message>> {
        let why = delete_refused(self.state.book(book).map(|b| b.book.status))?;
        Some(self.toast(why_not_deleted(why), 6))
    }

    /// Takes back the pending delete of `id`, or the latest one.
    pub(crate) fn undo_delete(&mut self, id: Option<ContactId>) -> Task<Message> {
        let Some(id) = id.or_else(|| self.ed.deletes.latest().cloned()) else {
            return Task::none();
        };
        if self.ed.deletes.undo(&id).is_none() {
            return Task::none();
        }
        let y = self.state.unhide(&id);
        self.state.select(id, true);
        self.want_photos();
        self.after_selection();
        self.scroll_task(y)
    }

    pub(crate) fn delete_tick(&mut self) -> Task<Message> {
        let due = self.ed.deletes.take_due(Instant::now());
        let tasks: Vec<_> = due
            .into_iter()
            .map(|p| {
                let rx = self.eds.delete(&p.id.book, &p.data.text);
                let id = p.id;
                cosmic::task::future(async move {
                    let o = rx.recv().await.unwrap_or(DeleteOutcome::Interrupted);
                    Message::Edit(EditMsg::DeleteDone(id, o))
                })
            })
            .collect();
        Task::batch(tasks)
    }

    pub(crate) fn delete_done(&mut self, id: ContactId, o: DeleteOutcome) -> Task<Message> {
        say!(
            "{} edit: delete outcome {:?}",
            crate::clock(),
            delete_name(&o)
        );
        let seen = self.ed.deletes.answered(&id);
        match after_delete(&o) {
            AfterDelete::Gone => {
                // Ctrl+Z goes on bringing it back after the message is gone.
                if let Some(seen) = seen
                    && matches!(o, DeleteOutcome::Deleted)
                {
                    self.ed.history.record(Step::Created {
                        key: key_of(&id),
                        name: seen.name,
                        text: seen.whole,
                        gone: true,
                    });
                }
                Task::none()
            }
            AfterDelete::Back(why) => {
                let y = self.state.unhide(&id);
                self.want_photos();
                let text = why_not_deleted(why);
                Task::batch([self.toast(text, 6), self.scroll_task(y)])
            }
        }
    }

    // ---- undo and redo

    fn restore_step(&mut self, redo: bool, step: Step) {
        if redo {
            self.ed.history.restore_redo(step);
        } else {
            self.ed.history.restore_undo(step);
        }
    }

    pub(crate) fn history_run(&mut self, redo: bool) -> Task<Message> {
        if self.ed.session.is_some() || self.ed.history_job.is_some() {
            return Task::none();
        }
        if !redo && let Some(reopened) = self.take_back(None) {
            return reopened;
        }
        if !redo && !self.ed.deletes.is_empty() {
            return self.undo_delete(None);
        }
        let step = if redo {
            self.ed.history.take_redo()
        } else {
            self.ed.history.take_undo()
        };
        match step {
            Some(step) => self.run_step(redo, step),
            None => Task::none(),
        }
    }

    pub(crate) fn undo_import(&mut self, import: u64) -> Task<Message> {
        if self.ed.session.is_some() || self.ed.history_job.is_some() {
            return Task::none();
        }
        let step = self
            .ed
            .history
            .take_undo_where(|s| matches!(s, Step::Imported { seq, .. } if *seq == import));
        match step {
            Some(step) => self.run_step(false, step),
            None => Task::none(),
        }
    }

    fn run_step(&mut self, redo: bool, step: Step) -> Task<Message> {
        self.ed.seq += 1;
        let seq = self.ed.seq;
        match step {
            Step::Imported {
                seq: import,
                book,
                added,
                replaced,
            } => {
                let refused = self.refuse_delete(&book);
                let rx = refused.is_none().then(|| {
                    self.eds.take_back(eds::TakeBack {
                        book: book.clone(),
                        added: added.clone(),
                        replaced: replaced.clone(),
                        same: crate::import::unchanged(),
                        matcher: crate::import::matcher(),
                    })
                });
                if rx.is_some() {
                    let kept = crate::import_undo::keep(
                        &self.ed.dir,
                        &Unfinished {
                            book: book.clone(),
                            added: added.clone(),
                            replaced: replaced.clone(),
                        },
                    );
                    if let Err(e) = kept {
                        say!("{} edit: undo not kept: {:?}", crate::clock(), e.kind());
                    }
                }
                let step = Step::Imported {
                    seq: import,
                    book,
                    added,
                    replaced,
                };
                let Some(rx) = rx else {
                    self.restore_step(redo, step);
                    return refused.unwrap_or_else(Task::none);
                };
                self.ed.history_job = Some(HistoryJob {
                    seq,
                    redo,
                    step,
                    edit: None,
                    seen: None,
                });
                cosmic::task::future(async move {
                    let o = rx.recv().await.unwrap_or(TakenBack::Interrupted);
                    Message::Edit(EditMsg::ImportTakenBack(seq, o))
                })
            }
            Step::Edit { key, name, undo } => {
                let id = ContactId::new(&key.0, &key.1);
                let Some(current) = self.state.directory().get(&id).map(|e| e.card().clone())
                else {
                    self.restore_step(redo, Step::Edit { key, name, undo });
                    return self.toast(fl!("history-gone"), 4);
                };
                let merged = undo.against(&current, &read_link);
                if !merged.is_clean() {
                    self.restore_step(redo, Step::Edit { key, name, undo });
                    return self.toast(fl!("history-changed"), 5);
                }
                let mut edit = Edit::begin(&current, &read_link);
                edit.form = merged.form;
                let save = eds::Save {
                    book: key.0.clone(),
                    original: Some(text_of(&current)),
                    edited: text_of(&repair(&edit.card())),
                    matcher: matcher_for(edit.clone()),
                };
                self.ed.history_job = Some(HistoryJob {
                    seq,
                    redo,
                    step: Step::Edit { key, name, undo },
                    edit: Some(edit),
                    seen: None,
                });
                let rx = self.eds.save(save);
                await_save(rx, move |o| Message::Edit(EditMsg::HistoryDone(seq, o)))
            }
            Step::Created {
                key,
                name,
                text,
                gone,
            } => {
                let step = Step::Created {
                    key: key.clone(),
                    name: name.clone(),
                    text: text.clone(),
                    gone,
                };
                if redo != gone {
                    let uid = key.1.clone();
                    let save = eds::Save {
                        book: key.0.clone(),
                        original: None,
                        edited: text,
                        matcher: std::sync::Arc::new(move |_i, stored| {
                            Card::parse(stored).contact().uid == uid
                        }),
                    };
                    self.ed.history_job = Some(HistoryJob {
                        seq,
                        redo,
                        step,
                        edit: None,
                        seen: None,
                    });
                    let rx = self.eds.save(save);
                    return await_save(rx, move |o| Message::Edit(EditMsg::HistoryDone(seq, o)));
                }
                let id = ContactId::new(&key.0, &key.1);
                let Some(current) = self.state.directory().get(&id).map(|e| e.card().clone())
                else {
                    self.restore_step(redo, step);
                    return self.toast(fl!("history-gone"), 4);
                };
                if let Some(refused) = self.refuse_delete(&key.0) {
                    self.restore_step(redo, step);
                    return refused;
                }
                // Read the picture now: its file is gone once the card is.
                let step = made_again(key.clone(), name, &current, gone);
                let seen = text_of(&current);
                let rx = self.eds.delete(&key.0, &seen);
                self.ed.history_job = Some(HistoryJob {
                    seq,
                    redo,
                    step,
                    edit: None,
                    seen: Some(seen),
                });
                cosmic::task::future(async move {
                    let o = rx.recv().await.unwrap_or(DeleteOutcome::Interrupted);
                    Message::Edit(EditMsg::HistoryDeleted(seq, o))
                })
            }
        }
    }

    pub(crate) fn history_done(&mut self, seq: u64, o: SaveOutcome) -> Task<Message> {
        let Some(job) = self.ed.history_job.take_if(|j| j.seq == seq) else {
            return Task::none();
        };
        say!(
            "{} edit: history save {}",
            crate::clock(),
            crate::edit_app::outcome_name(&o)
        );
        let (SaveOutcome::Saved { card } | SaveOutcome::WaitingToSync { card }) = o else {
            // A contact that could not be made again stays as a draft, which holds all of it.
            if let Step::Created {
                key, name, text, ..
            } = job.step
            {
                let draft = Draft::of_new(&key.0, &Card::parse(&text), DraftState::Failed);
                self.ed.index.insert(key, DraftState::Failed);
                self.ed.writer.write(draft);
                return self.toast(fl!("history-not-back", name = name), 6);
            }
            let text = if job.redo {
                fl!("history-redo-failed", name = job.step.name().to_string())
            } else {
                fl!("history-failed", name = job.step.name().to_string())
            };
            self.restore_step(job.redo, job.step);
            return self.toast(text, 5);
        };
        let saved = Card::parse(&card);
        let reverse = match (job.step, job.edit) {
            (Step::Edit { key, name, .. }, Some(edit)) => Step::Edit {
                key,
                name,
                undo: edit.undo(&saved, &read_link),
            },
            (
                Step::Created {
                    key, name, gone, ..
                },
                _,
            ) => made_again(key, name, &saved, gone),
            (step, _) => step,
        };
        let name = reverse.name().to_string();
        let said = match (&reverse, job.redo) {
            (Step::Created { .. }, _) => fl!("toast-added-again", name = name),
            (_, true) => fl!("toast-redone", name = name),
            (_, false) => fl!("toast-undone", name = name),
        };
        // A contact that is back is shown again.
        let show = match &reverse {
            Step::Created { key, .. } => {
                let id = ContactId::new(&key.0, &key.1);
                if self.state.directory().get(&id).is_some() {
                    let y = self.state.select(id, true);
                    self.after_selection();
                    self.scroll_task(y)
                } else {
                    self.await_saved(id)
                }
            }
            _ => Task::none(),
        };
        if job.redo {
            self.ed.history.done_redo(reverse);
        } else {
            self.ed.history.done_undo(reverse);
        }
        Task::batch([self.toast(said, 3), show])
    }

    pub(crate) fn history_deleted(&mut self, seq: u64, o: DeleteOutcome) -> Task<Message> {
        let Some(job) = self.ed.history_job.take_if(|j| j.seq == seq) else {
            return Task::none();
        };
        let done = matches!(o, DeleteOutcome::Deleted | DeleteOutcome::AlreadyGone);
        let name = job.step.name().to_string();
        if done {
            if job.redo {
                self.ed.history.done_redo(job.step);
            } else {
                self.ed.history.done_undo(job.step);
            }
            // The person removed it, so the card pane need not say it is gone.
            self.state.clear_selection_note();
            if job.redo {
                return self.toast(fl!("toast-removed", name = name), 4);
            }
            let toast = self.undo_toasts.toast(
                About::Redo,
                fl!("toast-removed", name = name),
                fl!("menu-redo"),
                Message::Edit(EditMsg::Redo),
                REDO_WAIT,
            );
            self.toasts.push(toast).map(cosmic::Action::App)
        } else {
            self.restore_step(job.redo, job.step);
            self.toast(fl!("history-remove-failed", name = name), 5)
        }
    }

    /// Goes on with an import's undo from the last run, once its book can take it and nothing else is at work on the
    /// contacts. One whose book is gone is given up: its file holds whole contacts.
    pub(crate) fn finish_undo_left(&mut self) -> Task<Message> {
        let Some(u) = &self.ed.undo_left else {
            return Task::none();
        };
        if self.state.book_is_gone(&u.book) {
            let book = u.book.clone();
            crate::import_undo::give_up(&self.ed.dir, &mut self.ed.undo_left, &book);
            return Task::none();
        }
        let ready = self
            .state
            .book(&u.book)
            .is_some_and(|b| b.loaded && delete_refused(Some(b.book.status)).is_none());
        let busy =
            self.ed.history_job.is_some() || self.ed.session.is_some() || self.import.is_some();
        if !ready || busy {
            return Task::none();
        }
        let Some(u) = self.ed.undo_left.take() else {
            return Task::none();
        };
        self.run_step(
            false,
            Step::Imported {
                seq: LEFT_OVER,
                book: u.book,
                added: u.added,
                replaced: u.replaced,
            },
        )
    }

    pub(crate) fn import_taken_back(&mut self, seq: u64, o: TakenBack) -> Task<Message> {
        let Some(job) = self.ed.history_job.take_if(|j| j.seq == seq) else {
            return Task::none();
        };
        crate::import_undo::done(&self.ed.dir);
        let left_over = matches!(job.step, Step::Imported { seq: LEFT_OVER, .. });
        // Importing the file again is the way back, so there is nothing to redo.
        let (text, again) = match &o {
            TakenBack::Done(t) => (taken_back_text(&counted(*t, left_over)), t.failed > 0),
            TakenBack::Offline => (fl!("toast-delete-offline"), true),
            TakenBack::Failed { .. } | TakenBack::Interrupted => {
                (fl!("import-remove-failed"), true)
            }
        };
        if again {
            self.restore_step(job.redo, job.step);
        }
        self.toast(text, 6)
    }

    // ---- closing

    /// Saves the draft, hands the deletes without an answer to a second process, and ends this one with its window.
    /// Nothing here may wait for a server: the window stays on screen until this returns.
    pub(crate) fn close_window(&mut self) -> ! {
        if self.ed.session.is_some() {
            self.write_draft(None);
        }
        self.remember_selected();
        let mut deletes: Vec<Delete> = self
            .ed
            .deletes
            .take_all()
            .into_iter()
            .map(|p| Delete {
                book: p.id.book,
                seen: p.data.text,
            })
            .collect();
        deletes.extend(self.ed.history_job.as_ref().and_then(uncreating));
        if !deletes.is_empty()
            && let Err(e) = hand_over(&deletes)
        {
            say!(
                "{} edit: deletes not handed over: {:?}",
                crate::clock(),
                e.kind()
            );
            let sent = deletes
                .iter()
                .map(|d| self.eds.delete(&d.book, &d.seen))
                .collect();
            wait_for_all(sent, CLOSE_WAIT);
        }
        self.ed.writer.flush(Duration::from_secs(3));
        leave()
    }
}

/// The step for a contact that was removed or made again, with the card as it is now.
fn made_again(key: Key, name: String, card: &Card, gone: bool) -> Step {
    let mut step = Step::created(key, name, card, &read_link);
    if let Step::Created { gone: g, .. } = &mut step {
        *g = gone;
    }
    step
}

/// The number of no import of this run: its undo was begun by the run before.
const LEFT_OVER: u64 = 0;

/// The tally to say. An undo begun by the run before may have removed some cards then, which are gone now.
fn counted(mut t: eds::Tally, left_over: bool) -> eds::Tally {
    if left_over {
        t.removed += t.gone;
    }
    t
}

/// What came of undoing an import, one part for each thing that happened.
fn taken_back_text(t: &eds::Tally) -> String {
    let mut parts = Vec::new();
    if t.removed > 0 || t.restored == 0 {
        parts.push(fl!("import-removed", count = t.removed));
    }
    if t.restored > 0 {
        parts.push(fl!("import-restored", count = t.restored));
    }
    if t.kept > 0 {
        parts.push(fl!("import-kept", count = t.kept));
    }
    if t.failed > 0 {
        parts.push(fl!("import-not-undone", count = t.failed));
    }
    parts.join(" · ")
}

/// The delete that an undo of a new contact is waiting on.
fn uncreating(job: &HistoryJob) -> Option<Delete> {
    match job {
        HistoryJob {
            redo,
            step: Step::Created { key, gone, .. },
            seen: Some(seen),
            ..
        } if redo == gone => Some(Delete {
            book: key.0.clone(),
            seen: seen.clone(),
        }),
        _ => None,
    }
}

/// Whether a closed surface ends the app. libcosmic reports every surface that closes, popup menus included, so
/// only the main window counts. With no main window known, any close does.
pub fn closing_ends_app(
    closed: cosmic::iced::window::Id,
    main: Option<cosmic::iced::window::Id>,
) -> bool {
    main.is_none_or(|m| m == closed)
}

/// How long closing the window waits for its deletes when no second process could be started.
const CLOSE_WAIT: Duration = Duration::from_secs(15);

/// Waits until each receiver has an answer or `limit` has passed since the call. Returns how many answered.
pub fn wait_for_all<T: Send + 'static>(receivers: Vec<eds::Receiver<T>>, limit: Duration) -> usize {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let n = receivers.len();
    for r in receivers {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = r.recv_blocking();
            let _ = tx.send(());
        });
    }
    drop(tx);
    let deadline = std::time::Instant::now() + limit;
    let mut answered = 0;
    while answered < n {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if rx.recv_timeout(left).is_err() {
            break;
        }
        answered += 1;
    }
    answered
}

fn delete_name(o: &DeleteOutcome) -> &'static str {
    match o {
        DeleteOutcome::Deleted => "deleted",
        DeleteOutcome::AlreadyGone => "already-gone",
        DeleteOutcome::Changed { .. } => "changed",
        DeleteOutcome::Offline => "offline",
        DeleteOutcome::Failed { .. } => "failed",
        DeleteOutcome::Interrupted => "interrupted",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::window::Id;

    #[test]
    fn the_message_after_undoing_an_import_says_what_was_left() {
        let said = |removed, restored, kept, failed| {
            taken_back_text(&eds::Tally {
                removed,
                restored,
                kept,
                failed,
                gone: 0,
            })
            .replace(['\u{2068}', '\u{2069}'], "")
        };
        assert_eq!(said(3, 0, 0, 0), "Removed 3 contacts");
        assert_eq!(
            said(40, 0, 2, 0),
            "Removed 40 contacts · 2 changed since were kept"
        );
        assert_eq!(
            said(1, 0, 1, 5),
            "Removed 1 contact · 1 changed since was kept · Could not undo 5"
        );
        assert_eq!(said(0, 40, 0, 0), "Restored 40");
        assert_eq!(said(3, 40, 0, 0), "Removed 3 contacts · Restored 40");
    }

    #[test]
    fn a_finished_left_over_undo_counts_what_the_run_before_removed() {
        let t = eds::Tally {
            removed: 2,
            gone: 3,
            ..eds::Tally::default()
        };
        assert_eq!(counted(t, true).removed, 5);
        assert_eq!(counted(t, false).removed, 2);
    }

    #[test]
    fn closing_during_an_undone_add_deletes_the_card_as_eds_gave_it() {
        // A server's card carries its ETag, and a local one its picture as a link: a delete that names another
        // text than this is refused as changed.
        let raw = "BEGIN:VCARD\r\nVERSION:3.0\r\nUID:u1\r\nFN:Ann Placeholder\r\n\
                   PHOTO;VALUE=uri:file:///nowhere/face.jpg\r\nX-EVOLUTION-WEBDAV-ETAG:7\r\nEND:VCARD\r\n";
        let step = Step::created(
            ("b".into(), "u1".into()),
            "Ann Placeholder".into(),
            &Card::parse(raw),
            &|_: &str| Some(vec![0xff, 0xd8, 0xff]),
        );
        let job = HistoryJob {
            seq: 1,
            redo: false,
            step,
            edit: None,
            seen: Some(raw.into()),
        };
        assert_eq!(
            uncreating(&job),
            Some(Delete {
                book: "b".into(),
                seen: raw.into(),
            })
        );
    }

    #[test]
    fn only_the_main_window_closing_ends_the_app() {
        let main = Id::unique();
        let popup = Id::unique();
        assert!(closing_ends_app(main, Some(main)));
        assert!(
            !closing_ends_app(popup, Some(main)),
            "a popup menu closing must not end the app"
        );
        assert!(closing_ends_app(popup, None));
    }

    #[test]
    fn waiting_returns_when_every_answer_is_in_and_gives_up_at_the_limit() {
        // Long enough for any machine: only a wait that is broken reaches it.
        const NEVER: Duration = Duration::from_secs(60);
        let (t1, r1) = async_channel::bounded::<u8>(1);
        let (t2, r2) = async_channel::bounded::<u8>(1);
        let late = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            let _ = t2.send_blocking(2);
        });
        t1.send_blocking(1).unwrap();
        assert_eq!(
            wait_for_all(vec![r1, r2], NEVER),
            2,
            "the slow answer is waited for"
        );
        late.join().unwrap();

        let (_silent, r3) = async_channel::bounded::<u8>(1);
        let (done, result) = std::sync::mpsc::channel();
        let start = std::time::Instant::now();
        std::thread::spawn(move || done.send(wait_for_all(vec![r3], Duration::from_millis(200))));
        assert_eq!(result.recv_timeout(NEVER), Ok(0), "gives up at the limit");
        assert!(start.elapsed() >= Duration::from_millis(200));
    }
}
