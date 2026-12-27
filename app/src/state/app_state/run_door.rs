//! # Run door
//!
//! The state's side of a source's run: the intent `SetRunDetails`, the queue
//! of run files the state wants written, and the notice a run file that was
//! not used leaves. The state does no I/O (D2): it queues a [`RunSave`], and
//! the app writes the file on a worker and says how it went.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/run_door.rs` | State | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `AppState::set_run_details` | fn | the intent `SetRunDetails`: the operator and notes of the run of a source, kept (a source with no run gets one), and its run file queued |
//! | `AppState::queue_run_save` | fn | queues the run file of a source, replacing one already queued for the same file |
//! | `AppState::add_events` | fn | the intent `AddEvents`: the batch whole or none (a Warning past 10 000 events), one run file save; on a live source held in the session with an Info notice |
//! | [`AppState::take_run_saves`] | fn | hands the app the run files to write, and forgets them |
//! | [`AppState::run_save_failed`] | fn | the Warning notice of a run file that could not be written; the edit stays in the state |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`crate::state::Run`], [`crate::state::RunSave`] |
//! | Used by | [`AppState::apply`](super::AppState), [`crate::files`] (takes the saves, reports a failure) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{misrouted, AppState};
use crate::state::run::MAX_EVENTS;
use crate::state::{Intent, NoticeLevel, Run, RunSave};
use octant_origin::run::{Event, RunId};

impl AppState {
    /// The intent `SetRunDetails`: sets the operator and notes of the run of
    /// the source called `name`, and queues its run file. A source with no
    /// run gets one (with a new id) unless both texts are empty. A live source
    /// that is not recording has no file to keep it in: it is left as it is.
    pub(super) fn set_run_details(&mut self, name: &str, operator: &str, notes: &str) {
        let Some(source) = self.sources.iter_mut().find(|source| source.name == name) else {
            return;
        };
        if source.is_derived() || (source.is_live() && source.run_file_path().is_none()) {
            return;
        }
        let run = source
            .run
            .get_or_insert_with(|| Run::unrecorded(RunId::new()));
        let changed = run.set_details(operator, notes);
        // A run that is made by an edit that changed nothing is not kept.
        if !changed {
            if run.changes.is_empty() && run.recorded.is_none() {
                source.run = None;
            }
            return;
        }
        self.queue_run_save(name);
    }

    /// Applies `edit` to the run of the source called `name` (a source with
    /// no run gets one) and, when it changed something, queues the run file.
    /// A live source that is not recording has no run file: it is left as it
    /// is.
    pub(super) fn edit_run(&mut self, name: &str, edit: impl FnOnce(&mut Run) -> bool) -> bool {
        let Some(source) = self.sources.iter_mut().find(|source| source.name == name) else {
            return false;
        };
        if source.run_file_path().is_none() {
            return false;
        }
        let run = source
            .run
            .get_or_insert_with(|| Run::unrecorded(RunId::new()));
        let changed = edit(run);
        if !changed {
            if run.changes.is_empty() && run.recorded.is_none() {
                source.run = None;
            }
            return false;
        }
        self.queue_run_save(name);
        true
    }

    /// Applies one of the intents that change a run's events: `AddEvent`,
    /// `RenameEvent`, `SetEventNote`, `DeleteEvent`. Any other changes
    /// nothing.
    pub(super) fn apply_event(&mut self, intent: Intent) {
        match intent {
            Intent::AddEvent { source, event } => self.add_event(&source, event),
            Intent::AddEvents { source, events } => self.add_events(&source, events),
            Intent::RenameEvent { source, id, label } => {
                self.edit_run(&source, |run| run.rename_event(id, &label));
            }
            Intent::SetEventNote { source, id, note } => {
                self.edit_run(&source, |run| run.set_event_note(id, &note));
            }
            Intent::DeleteEvent { source, id } => {
                self.edit_run(&source, |run| run.delete_event(id));
            }
            other => misrouted(&other),
        }
    }

    /// The intent `AddEvent`.
    pub(super) fn add_event(&mut self, name: &str, event: Event) {
        let Some(source) = self.sources.iter_mut().find(|source| source.name == name) else {
            return;
        };
        if source.run_file_path().is_none() {
            // A live source that is not recording: held in the session.
            if !source.is_live() {
                return;
            }
            let run = source
                .run
                .get_or_insert_with(|| Run::unrecorded(RunId::new()));
            if run.add_event(event) {
                self.notify(
                    NoticeLevel::Info,
                    "Marks are kept only while recording: this one is held for the session."
                        .to_owned(),
                );
            } else {
                self.refused_event();
            }
            return;
        }
        if source.run.as_ref().map_or(0, Run::event_count) >= MAX_EVENTS {
            self.refused_event();
            return;
        }
        let mut accepted = false;
        self.edit_run(name, |run| {
            accepted = run.add_event(event);
            accepted
        });
    }

    /// The intent `AddEvents`: the batch goes into the run whole or not at
    /// all, with one save of the run file; a live source holds it in the
    /// session.
    fn add_events(&mut self, name: &str, events: Vec<Event>) {
        let Some(source) = self.sources.iter_mut().find(|source| source.name == name) else {
            return;
        };
        let live = source.is_live();
        if !live && source.run_file_path().is_none() {
            return;
        }
        let held = source.run.as_ref().map_or(0, Run::event_count);
        if held + events.len() > MAX_EVENTS {
            let text = format!(
                "Marking {} would pass {MAX_EVENTS} events: none were added.",
                crate::numbers::counted(events.len(), "event", "events")
            );
            self.notify(NoticeLevel::Warning, text);
            return;
        }
        let run = source
            .run
            .get_or_insert_with(|| Run::unrecorded(RunId::new()));
        let added = events
            .into_iter()
            .filter(|event| run.add_event(event.clone()))
            .count();
        if live {
            let text = format!(
                "Marked {} in this session only: they are not in the recording.",
                crate::numbers::counted(added, "transition", "transitions")
            );
            self.notify(NoticeLevel::Info, text);
        } else if added > 0 {
            self.queue_run_save(name);
        } else if run.changes.is_empty() && run.recorded.is_none() {
            source.run = None;
        }
    }

    /// The Warning of an event that a run cannot take.
    fn refused_event(&mut self) {
        self.notify(
            NoticeLevel::Warning,
            format!("A run holds at most {MAX_EVENTS} events: this one was not added."),
        );
    }

    /// Queues the run file of the source called `name`: what its run holds, to
    /// the file beside its data. A save already queued for that file is
    /// replaced, so a burst of edits writes the last. A source with no file
    /// (a live source not recording) queues nothing.
    pub(super) fn queue_run_save(&mut self, name: &str) {
        let Some(source) = self.sources.iter().find(|source| source.name == name) else {
            return;
        };
        // A file Octant refused or used in part is never written.
        if source.run_file == crate::state::RunFile::ReadOnly {
            return;
        }
        let (Some(run), Some(path)) = (&source.run, source.run_file_path()) else {
            return;
        };
        let save = RunSave {
            source: source.name.clone(),
            path,
            id: run.id,
            changes: run.changes.clone(),
        };
        self.run_saves.retain(|queued| queued.path != save.path);
        self.run_saves.push(save);
    }

    /// Hands over the run files the state wants written, in the order asked.
    pub(crate) fn take_run_saves(&mut self) -> Vec<RunSave> {
        std::mem::take(&mut self.run_saves)
    }

    /// Tells the user that the run file of the source called `source` could
    /// not be written: the edit is kept in memory.
    pub(crate) fn run_save_failed(&mut self, reason: &str) {
        self.notify(
            NoticeLevel::Warning,
            format!("Run details kept in memory: {reason}"),
        );
    }
}

#[cfg(test)]
mod tests;
