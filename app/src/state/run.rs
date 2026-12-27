//! # Run
//!
//! What the state knows of a source as a run: the facts a recording holds
//! (who ran it, the device file, how many samples came before Record, the
//! events marked while recording), and the changes a person made since, which
//! live in the run file beside the data and never in the data itself. Reading
//! a run is the recorded facts with the changes over them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/run.rs` | State | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Run`] | struct | the run's id, the recorded facts when there are any, and the [`RunChanges`] over them; [`Run::operator`], [`Run::notes`], [`Run::events`] read the result, [`Run::set_details`] changes it |
//! | [`RecordedRun`] | struct | the operator, the device file's name, the samples before Record and the events a recording holds |
//! | [`RunChanges`] | struct | what the run file holds: an operator, the notes, events added later, new labels and notes of events, deleted events |
//! | [`RunSave`] | struct | a run file the state asks the app to write |
//! | [`run_file_path`], [`RUN_FILE_EXTENSION`] | fn, const | the run file of a data file: its name with `.octrun` added |
//! | [`MAX_OPERATOR_CHARS`], [`MAX_NOTES_CHARS`], [`MAX_EVENTS`] | const | the limits of a run's text and of its events |
//!
//! ## Design
//!
//! - **The recording is never rewritten.** A change to a recorded event (a
//!   new label, a new note, a deletion) is kept by the event's id in
//!   [`RunChanges`]; an event added later is kept whole. Deleting the run file
//!   brings the recorded labels back.
//! - **No I/O.** The state asks for a write by queuing a [`RunSave`]; the app
//!   writes it on a worker.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::run`] (`RunId`, `RunInfo`, `Event`, `EventId`) |
//! | Used by | [`Source`](super::Source) (holds a run), [`AppState`](super::AppState) (its reducer and its queue of saves), [`crate::run_file`] (reads and writes the changes), the Sources panel |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::run::{Event, EventId, RunId, RunInfo, MAX_LABEL_CHARS, MAX_NOTE_CHARS};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// The most characters of an operator's name.
pub(crate) const MAX_OPERATOR_CHARS: usize = 128;

/// The most characters of a run's notes.
pub(crate) const MAX_NOTES_CHARS: usize = 8_192;

/// The most events a run has, recorded and added together.
pub(crate) const MAX_EVENTS: usize = 10_000;

/// The extension added to a data file's name to name its run file.
pub(crate) const RUN_FILE_EXTENSION: &str = "octrun";

/// Returns the run file of the data file `data`: its name and `.octrun`.
pub(crate) fn run_file_path(data: &Path) -> PathBuf {
    let mut name = data.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(RUN_FILE_EXTENSION);
    data.with_file_name(name)
}

/// What a recording says of its run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RecordedRun {
    /// Who ran it; may be empty.
    pub(crate) operator: String,
    /// The name of the device file that described the device.
    pub(crate) device: Option<String>,
    /// The samples the connection had decoded before Record was pressed.
    pub(crate) before_record: u64,
    /// The events marked while recording, in file order.
    pub(crate) events: Vec<Event>,
}

/// What a run file holds: the changes over what was recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RunChanges {
    /// The operator, when it is not the recorded one.
    pub(crate) operator: Option<String>,
    /// The notes; empty for none.
    pub(crate) notes: String,
    /// Events added after the fact, in the order added.
    pub(crate) added: Vec<Event>,
    /// A new label for an event, by id.
    pub(crate) labels: BTreeMap<EventId, String>,
    /// A new note for an event, by id; empty clears the note.
    pub(crate) event_notes: BTreeMap<EventId, String>,
    /// Events that are deleted, by id.
    pub(crate) deleted: BTreeSet<EventId>,
}

impl RunChanges {
    /// Returns whether nothing is changed.
    pub(crate) fn is_empty(&self) -> bool {
        self.operator.is_none()
            && self.notes.is_empty()
            && self.added.is_empty()
            && self.labels.is_empty()
            && self.event_notes.is_empty()
            && self.deleted.is_empty()
    }
}

/// A run file the state wants written: where, whose it is and what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunSave {
    /// The source it is for, for the words of a notice.
    pub(crate) source: String,
    /// The run file.
    pub(crate) path: PathBuf,
    /// The run's id.
    pub(crate) id: RunId,
    /// What the file holds.
    pub(crate) changes: RunChanges,
}

/// A source as a run: its id, what was recorded and what changed since.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Run {
    /// The run's id.
    pub(crate) id: RunId,
    /// What the recording holds; `None` for a CSV, an older recording, or a
    /// run made by a first edit.
    pub(crate) recorded: Option<RecordedRun>,
    /// What the run file holds.
    pub(crate) changes: RunChanges,
}

/// Returns `text` cut to at most `limit` characters.
fn cut(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

impl Run {
    /// Makes the run of a recording from its `Run` frame and its events.
    pub(crate) fn recorded(info: &RunInfo, events: Vec<Event>) -> Self {
        Self {
            id: info.run_id,
            recorded: Some(RecordedRun {
                operator: info.operator.clone(),
                device: info.device.as_ref().map(|(name, _)| name.clone()),
                before_record: info.before_record,
                events,
            }),
            changes: RunChanges::default(),
        }
    }

    /// Makes a run with the id `id` and nothing recorded: that of a CSV, or
    /// of a recording from before runs, at its first edit or when its run
    /// file is read.
    pub(crate) fn unrecorded(id: RunId) -> Self {
        Self {
            id,
            recorded: None,
            changes: RunChanges::default(),
        }
    }

    /// Returns the operator: the changed one, else the recorded one, else none.
    pub(crate) fn operator(&self) -> &str {
        self.changes
            .operator
            .as_deref()
            .or_else(|| {
                self.recorded
                    .as_ref()
                    .map(|recorded| recorded.operator.as_str())
            })
            .unwrap_or("")
    }

    /// Returns the notes.
    pub(crate) fn notes(&self) -> &str {
        &self.changes.notes
    }

    /// Returns the name of the device file the run was read with, if it is
    /// recorded.
    pub(crate) fn device(&self) -> Option<&str> {
        self.recorded
            .as_ref()
            .and_then(|recorded| recorded.device.as_deref())
    }

    /// Returns the samples the connection had before Record (0 when it is not
    /// recorded).
    pub(crate) fn before_record(&self) -> u64 {
        self.recorded
            .as_ref()
            .map_or(0, |recorded| recorded.before_record)
    }

    /// Returns the events as they read now: the recorded ones that are not
    /// deleted, with their new labels and notes, then those added later.
    pub(crate) fn events(&self) -> Vec<Event> {
        let recorded = self
            .recorded
            .iter()
            .flat_map(|recorded| recorded.events.iter());
        recorded
            .chain(&self.changes.added)
            .filter(|event| !self.changes.deleted.contains(&event.id))
            .map(|event| {
                let mut event = event.clone();
                if let Some(label) = self.changes.labels.get(&event.id) {
                    event.label.clone_from(label);
                }
                if let Some(note) = self.changes.event_notes.get(&event.id) {
                    event.note = (!note.is_empty()).then(|| note.clone());
                }
                event
            })
            .collect()
    }

    /// Returns whether the run has an event with the id `id` now.
    fn has_event(&self, id: EventId) -> bool {
        self.events().iter().any(|event| event.id == id)
    }

    /// Returns how many events the run has now.
    pub(crate) fn event_count(&self) -> usize {
        self.events().len()
    }

    /// Adds an event after the fact. Refused (`false`) when the event breaks
    /// the rules of an event, its id is taken, or the run has [`MAX_EVENTS`].
    pub(crate) fn add_event(&mut self, event: Event) -> bool {
        if event.validate().is_err() || self.has_event(event.id) || self.event_count() >= MAX_EVENTS
        {
            return false;
        }
        self.changes.deleted.remove(&event.id);
        self.changes.added.push(event);
        true
    }

    /// Adds an event the recorder took while recording: it is then a
    /// recorded event. Refused like [`Run::add_event`], and when the run was
    /// not recorded.
    pub(crate) fn add_recorded_event(&mut self, event: Event) -> bool {
        if event.validate().is_err() || self.has_event(event.id) || self.event_count() >= MAX_EVENTS
        {
            return false;
        }
        match self.recorded.as_mut() {
            Some(recorded) => {
                recorded.events.push(event);
                true
            }
            None => false,
        }
    }

    /// Gives the event `id` a new label. `false` when it is not there, the
    /// label is blank or longer than the limit, or it changes nothing.
    pub(crate) fn rename_event(&mut self, id: EventId, label: &str) -> bool {
        let label = label.trim();
        if label.is_empty() || label.chars().count() > MAX_LABEL_CHARS {
            return false;
        }
        let Some(current) = self.events().into_iter().find(|event| event.id == id) else {
            return false;
        };
        if current.label == label {
            return false;
        }
        if let Some(added) = self.changes.added.iter_mut().find(|event| event.id == id) {
            label.clone_into(&mut added.label);
        } else {
            self.changes.labels.insert(id, label.to_owned());
        }
        true
    }

    /// Gives the event `id` a note (empty clears it), cut to the limit.
    /// `false` when it is not there or it changes nothing.
    pub(crate) fn set_event_note(&mut self, id: EventId, note: &str) -> bool {
        let note = cut(note, MAX_NOTE_CHARS);
        let Some(current) = self.events().into_iter().find(|event| event.id == id) else {
            return false;
        };
        if current.note.as_deref().unwrap_or("") == note {
            return false;
        }
        if let Some(added) = self.changes.added.iter_mut().find(|event| event.id == id) {
            added.note = (!note.is_empty()).then_some(note);
        } else {
            self.changes.event_notes.insert(id, note);
        }
        true
    }

    /// Deletes the event `id`: an event added after the fact is forgotten, a
    /// recorded one is marked deleted in the run file. `false` when it is
    /// not there.
    pub(crate) fn delete_event(&mut self, id: EventId) -> bool {
        if !self.has_event(id) {
            return false;
        }
        if let Some(index) = self.changes.added.iter().position(|event| event.id == id) {
            self.changes.added.remove(index);
            self.changes.labels.remove(&id);
            self.changes.event_notes.remove(&id);
        } else {
            self.changes.deleted.insert(id);
        }
        true
    }

    /// Sets the operator and the notes, cut to their limits. The operator
    /// that is the recorded one is not kept as a change. Returns whether
    /// anything changed.
    pub(crate) fn set_details(&mut self, operator: &str, notes: &str) -> bool {
        let operator = cut(operator.trim(), MAX_OPERATOR_CHARS);
        let notes = cut(notes, MAX_NOTES_CHARS);
        let recorded = self
            .recorded
            .as_ref()
            .map_or("", |recorded| recorded.operator.as_str());
        let operator = if self.recorded.is_some() {
            (operator != recorded).then_some(operator)
        } else {
            (!operator.is_empty()).then_some(operator)
        };
        if self.changes.operator == operator && self.changes.notes == notes {
            return false;
        }
        self.changes.operator = operator;
        self.changes.notes = notes;
        true
    }

    /// Takes in the changes read from a run file over the recorded facts.
    /// What the run does not have is left out: a label, a note or a deletion
    /// for an event it has not, an added event whose id is taken (the later
    /// one goes), and added events past [`MAX_EVENTS`]. Returns how many
    /// entries were left out.
    pub(crate) fn take_changes(&mut self, read: RunChanges) -> usize {
        let mut left_out = 0;
        let mut known: HashSet<EventId> = self
            .recorded
            .iter()
            .flat_map(|recorded| recorded.events.iter())
            .map(|event| event.id)
            .collect();
        let mut taken = RunChanges {
            operator: read
                .operator
                .map(|operator| cut(&operator, MAX_OPERATOR_CHARS)),
            notes: cut(&read.notes, MAX_NOTES_CHARS),
            ..RunChanges::default()
        };
        for event in read.added {
            if known.len() >= MAX_EVENTS || !known.insert(event.id) {
                left_out += 1;
            } else {
                taken.added.push(event);
            }
        }
        for (id, label) in read.labels {
            if known.contains(&id) {
                taken.labels.insert(id, label);
            } else {
                left_out += 1;
            }
        }
        for (id, note) in read.event_notes {
            if known.contains(&id) {
                taken.event_notes.insert(id, note);
            } else {
                left_out += 1;
            }
        }
        for id in read.deleted {
            if known.contains(&id) {
                taken.deleted.insert(id);
            } else {
                left_out += 1;
            }
        }
        self.changes = taken;
        left_out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::Timestamp;

    fn event(id: u64, label: &str) -> Event {
        Event {
            id: EventId::from_u64(id),
            at: Timestamp::from_nanos(i64::try_from(id).unwrap()),
            end: None,
            label: label.to_owned(),
            note: None,
        }
    }

    fn recorded() -> Run {
        Run::recorded(
            &RunInfo {
                run_id: RunId::new(),
                operator: "Ada".to_owned(),
                device: Some(("board.toml".to_owned(), "x".to_owned())),
                before_record: 7,
            },
            vec![event(1, "one"), event(2, "two")],
        )
    }

    #[test]
    fn a_recorded_run_reads_what_the_recording_holds() {
        let run = recorded();
        assert_eq!(run.operator(), "Ada");
        assert_eq!((run.device(), run.before_record()), (Some("board.toml"), 7));
        assert_eq!(run.notes(), "");
        let labels: Vec<String> = run.events().into_iter().map(|e| e.label).collect();
        assert_eq!(labels, ["one", "two"]);
    }

    #[test]
    fn details_are_changes_over_the_recorded_operator() {
        let mut run = recorded();
        assert!(!run.set_details("Ada", ""), "nothing changed");
        assert!(run.set_details("  Grace ", "a note"));
        assert_eq!((run.operator(), run.notes()), ("Grace", "a note"));
        assert!(run.set_details("Ada", "a note"));
        assert_eq!(run.changes.operator, None, "the recorded one is no change");
        let long = "x".repeat(MAX_OPERATOR_CHARS + 5);
        assert!(run.set_details(&long, &"n".repeat(MAX_NOTES_CHARS + 5)));
        assert_eq!(run.operator().chars().count(), MAX_OPERATOR_CHARS);
        assert_eq!(run.notes().chars().count(), MAX_NOTES_CHARS);
    }

    #[test]
    fn an_unrecorded_run_has_no_operator_until_one_is_set() {
        let mut run = Run::unrecorded(RunId::new());
        assert_eq!((run.operator(), run.before_record()), ("", 0));
        assert!(!run.set_details("", ""));
        assert!(run.set_details("Ada", ""));
        assert_eq!(run.operator(), "Ada");
    }

    #[test]
    fn changes_rename_note_and_delete_recorded_events_and_add_new_ones() {
        let mut run = recorded();
        let read = RunChanges {
            labels: [(EventId::from_u64(1), "uno".to_owned())].into(),
            event_notes: [(EventId::from_u64(2), "why".to_owned())].into(),
            deleted: [EventId::from_u64(2)].into(),
            added: vec![event(9, "nine")],
            ..RunChanges::default()
        };
        assert_eq!(run.take_changes(read), 0);
        let events = run.events();
        let labels: Vec<&str> = events.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["uno", "nine"], "two is deleted");
        // The recorded facts are what they were.
        assert_eq!(run.recorded.as_ref().unwrap().events[0].label, "one");
    }

    #[test]
    fn a_change_for_an_event_the_run_has_not_is_left_out() {
        let mut run = recorded();
        let read = RunChanges {
            labels: [(EventId::from_u64(77), "x".to_owned())].into(),
            event_notes: [(EventId::from_u64(78), "x".to_owned())].into(),
            deleted: [EventId::from_u64(79)].into(),
            added: vec![event(1, "again"), event(5, "five"), event(5, "five too")],
            ..RunChanges::default()
        };
        assert_eq!(run.take_changes(read), 5);
        let events = run.events();
        let labels: Vec<&str> = events.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["one", "two", "five"]);
    }

    #[test]
    fn events_past_the_limit_are_left_out() {
        let mut run = Run::unrecorded(RunId::new());
        let read = RunChanges {
            added: (0..MAX_EVENTS as u64 + 3)
                .map(|id| event(id, "e"))
                .collect(),
            ..RunChanges::default()
        };
        assert_eq!(run.take_changes(read), 3);
        assert_eq!(run.events().len(), MAX_EVENTS);
    }

    #[test]
    fn changes_say_whether_they_are_empty() {
        let mut changes = RunChanges::default();
        assert!(changes.is_empty());
        changes.notes = "n".to_owned();
        assert!(!changes.is_empty());
    }
}
