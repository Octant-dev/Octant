//! # Run file
//!
//! The `.octrun` file beside a data file: a small JSON that holds what a
//! person added to a run after it was recorded (the operator, notes, events,
//! new labels and deletions of recorded events), so the data file is never
//! rewritten. It works for a CSV and for a recording alike. This module reads
//! it (a file is untrusted input), writes it through a temporary file and a
//! rename, and puts what it holds over the run of a source that was just
//! opened.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/run_file.rs` | Entry | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`FORMAT_VERSION`], [`MAX_BYTES`] | const | 1, and the 16 MiB past which a file is refused unread, and not written |
//! | [`parse`], [`to_json`] | fn | the text of a run file into its [`Loaded`] content, and back |
//! | [`read`] | fn | the run file of a data file, or `None` when there is none |
//! | [`write()`] | fn | writes a [`RunSave`] on the calling thread, through a temporary file and a rename |
//! | [`attach`] | fn | reads the run file beside `path` into `source`, with a warning when it is not used whole |
//! | [`RunFileError`], [`Loaded`] | enum, struct | why a file is not used, and what a good one holds |
//!
//! ## Format
//!
//! ```json
//! {
//!   "format_version": 1,
//!   "run_id": "123e4567-e89b-42d3-a456-426614174000",
//!   "operator": "Ada",
//!   "notes": "second try, door open",
//!   "events": [ { "id": "00000000000000a1", "at": 1000, "end": 2000, "label": "start", "note": "x" } ],
//!   "labels": { "00000000000000b2": "new label of a recorded event" },
//!   "event_notes": { "00000000000000b2": "a note" },
//!   "deleted": [ "00000000000000b3" ]
//! }
//! ```
//!
//! Every key but the first two is optional. A newer `format_version` is
//! refused. One entry that cannot be used (an event that breaks the rules of
//! an event, a repeated id, a label of an event that is not there) is left
//! out and counted; the rest of the file is used. A key this version does not
//! know, in the file or in an event (a later 1.x wrote it), is skipped for
//! reading.
//!
//! Octant writes a run file only when it used that file whole, or when there
//! was none (D8). A file it refused, or used only in part (an entry left out,
//! an unknown key, an operator or notes cut), makes its source's run file
//! read-only ([`RunFile::ReadOnly`](crate::state::RunFile)): never written,
//! renamed or replaced, because a save would write away what it did not use.
//! The warning at open says so.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`file_name`]; [`crate::state`] (`Run`, `RunChanges`, `RunSave`, `Source`); `octant_origin::run`; `serde_json`; `std::fs` |
//! | Used by | [`crate::files`] (reads it when a source opens, writes it for a [`RunSave`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::paths::file_name;
use crate::state::run::{run_file_path as path_for, Run, RunChanges, RunSave};
use crate::state::{RunFile, Source};
use octant_origin::run::{Event, EventId, RunId};
use octant_origin::Timestamp;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::io::Read;
use std::path::Path;

/// The version this build writes and reads.
pub(crate) const FORMAT_VERSION: u32 = 1;

/// The largest run file Octant reads and writes, in bytes (16 MiB): more than a
/// run of [`crate::state::run::MAX_EVENTS`] events with the longest labels takes.
pub(crate) const MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Why a run file is not used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RunFileError {
    /// The file is larger than [`MAX_BYTES`]; it was not read.
    TooLarge,
    /// The file could not be read; the system's reason.
    Unreadable(String),
    /// The text is not a run file; why.
    Invalid(String),
    /// The file is of a newer version than [`FORMAT_VERSION`].
    Newer(u32),
}

impl fmt::Display for RunFileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(formatter, "it is larger than 16 MiB"),
            Self::Unreadable(reason) => write!(formatter, "it could not be read ({reason})"),
            Self::Invalid(reason) => write!(formatter, "it is not a run file ({reason})"),
            Self::Newer(version) => write!(
                formatter,
                "it is of version {version}; this Octant reads up to {FORMAT_VERSION}"
            ),
        }
    }
}

/// What a good run file holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Loaded {
    /// The run the file belongs to.
    pub(crate) id: RunId,
    /// The changes it holds.
    pub(crate) changes: RunChanges,
    /// Entries that could not be used and were left out.
    pub(crate) left_out: usize,
    /// Top-level keys this version does not know (a later 1.x wrote them):
    /// they are skipped for reading, and the file is kept as it is.
    pub(crate) unknown_keys: usize,
}

/// The top-level keys of a run file this version reads.
const KNOWN_KEYS: [&str; 8] = [
    "format_version",
    "run_id",
    "operator",
    "notes",
    "events",
    "labels",
    "event_notes",
    "deleted",
];

/// Returns the event of a JSON value, or `None` when it is not one.
fn event_of(value: &Value) -> Option<Event> {
    let object = value.as_object()?;
    let event = Event {
        id: EventId::parse(object.get("id")?.as_str()?)?,
        at: Timestamp::from_nanos(object.get("at")?.as_i64()?),
        end: match object.get("end") {
            None | Some(Value::Null) => None,
            Some(end) => Some(Timestamp::from_nanos(end.as_i64()?)),
        },
        label: object.get("label")?.as_str()?.to_owned(),
        note: match object.get("note") {
            None | Some(Value::Null) => None,
            Some(note) => Some(note.as_str()?.to_owned()),
        },
    };
    event.validate().ok()?;
    Some(event)
}

/// Returns how many of `operator` and `notes` hold something that is not text:
/// such an entry cannot be used, and a save would write it away.
fn untexts(root: &Value) -> usize {
    ["operator", "notes"]
        .iter()
        .filter(|key| !matches!(root.get(**key), None | Some(Value::Null | Value::String(_))))
        .count()
}

/// The keys of an entry of `events` this version reads.
const EVENT_KEYS: [&str; 5] = ["id", "at", "end", "label", "note"];

/// Returns how many keys of the event entry `value` this version does not
/// know (a later 1.x wrote them).
fn unknown_event_keys(value: &Value) -> usize {
    value.as_object().map_or(0, |object| {
        object
            .keys()
            .filter(|key| !EVENT_KEYS.contains(&key.as_str()))
            .count()
    })
}

/// Returns the entries of the object `key` of `root` as id and text, and how
/// many entries were not one.
fn id_texts(root: &Value, key: &str) -> (BTreeMap<EventId, String>, usize) {
    let mut found = BTreeMap::new();
    let mut left_out = 0;
    match root.get(key) {
        None | Some(Value::Null) => {}
        Some(Value::Object(object)) => {
            for (id, text) in object {
                match (EventId::parse(id), text.as_str()) {
                    (Some(id), Some(text)) => {
                        found.insert(id, text.to_owned());
                    }
                    _ => left_out += 1,
                }
            }
        }
        Some(_) => left_out += 1,
    }
    (found, left_out)
}

/// Reads the text of a run file.
///
/// # Errors
///
/// [`RunFileError::Invalid`] for text that is not a JSON object with a run
/// id, or that has no format version; [`RunFileError::Newer`] for a newer
/// version.
pub(crate) fn parse(text: &str) -> Result<Loaded, RunFileError> {
    let invalid = |why: &str| RunFileError::Invalid(why.to_owned());
    let root: Value =
        serde_json::from_str(text).map_err(|error| RunFileError::Invalid(error.to_string()))?;
    if !root.is_object() {
        return Err(invalid("it is not an object"));
    }
    match root.get("format_version").and_then(Value::as_u64) {
        None | Some(0) => return Err(invalid("it has no format version")),
        Some(found) if found > u64::from(FORMAT_VERSION) => {
            return Err(RunFileError::Newer(
                u32::try_from(found).unwrap_or(u32::MAX),
            ));
        }
        Some(_) => {}
    }
    let id = root
        .get("run_id")
        .and_then(Value::as_str)
        .and_then(|text| RunId::parse(text).ok())
        .ok_or_else(|| invalid("it has no run id"))?;
    let mut left_out = untexts(&root);
    let mut unknown_keys = 0;
    let mut changes = RunChanges {
        operator: root
            .get("operator")
            .and_then(Value::as_str)
            .map(str::to_owned),
        notes: root
            .get("notes")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        ..RunChanges::default()
    };
    match root.get("events") {
        None | Some(Value::Null) => {}
        Some(Value::Array(events)) => {
            let mut seen = HashSet::new();
            for value in events {
                match event_of(value) {
                    Some(event) if seen.insert(event.id) => {
                        // The entry is used; a key it holds that this version
                        // does not know would be lost by a save.
                        unknown_keys += unknown_event_keys(value);
                        changes.added.push(event);
                    }
                    _ => left_out += 1,
                }
            }
        }
        Some(_) => left_out += 1,
    }
    let (labels, skipped) = id_texts(&root, "labels");
    left_out += skipped;
    changes.labels = labels
        .into_iter()
        .filter(|(_, label)| {
            let usable = !label.trim().is_empty()
                && label.chars().count() <= octant_origin::run::MAX_LABEL_CHARS;
            left_out += usize::from(!usable);
            usable
        })
        .collect();
    let (notes, skipped) = id_texts(&root, "event_notes");
    left_out += skipped;
    changes.event_notes = notes
        .into_iter()
        .filter(|(_, note)| {
            let usable = note.chars().count() <= octant_origin::run::MAX_NOTE_CHARS;
            left_out += usize::from(!usable);
            usable
        })
        .collect();
    match root.get("deleted") {
        None | Some(Value::Null) => {}
        Some(Value::Array(ids)) => {
            for value in ids {
                match value.as_str().and_then(EventId::parse) {
                    Some(id) => {
                        changes.deleted.insert(id);
                    }
                    None => left_out += 1,
                }
            }
        }
        Some(_) => left_out += 1,
    }
    unknown_keys += root.as_object().map_or(0, |object| {
        object
            .keys()
            .filter(|key| !KNOWN_KEYS.contains(&key.as_str()))
            .count()
    });
    Ok(Loaded {
        id,
        changes,
        left_out,
        unknown_keys,
    })
}

/// Returns the JSON text of a run file for the run `id` with `changes`: keys
/// in a fixed order, ending in a newline.
pub(crate) fn to_json(id: RunId, changes: &RunChanges) -> String {
    let mut root = serde_json::Map::new();
    root.insert("format_version".to_owned(), json!(FORMAT_VERSION));
    root.insert("run_id".to_owned(), json!(id.to_string()));
    if let Some(operator) = &changes.operator {
        root.insert("operator".to_owned(), json!(operator));
    }
    if !changes.notes.is_empty() {
        root.insert("notes".to_owned(), json!(changes.notes));
    }
    if !changes.added.is_empty() {
        let events: Vec<Value> = changes
            .added
            .iter()
            .map(|event| {
                let mut object = serde_json::Map::new();
                object.insert("id".to_owned(), json!(event.id.to_string()));
                object.insert("at".to_owned(), json!(event.at.as_nanos()));
                if let Some(end) = event.end {
                    object.insert("end".to_owned(), json!(end.as_nanos()));
                }
                object.insert("label".to_owned(), json!(event.label));
                if let Some(note) = &event.note {
                    object.insert("note".to_owned(), json!(note));
                }
                Value::Object(object)
            })
            .collect();
        root.insert("events".to_owned(), Value::Array(events));
    }
    for (key, map) in [
        ("labels", &changes.labels),
        ("event_notes", &changes.event_notes),
    ] {
        if !map.is_empty() {
            let object: serde_json::Map<String, Value> = map
                .iter()
                .map(|(id, text)| (id.to_string(), json!(text)))
                .collect();
            root.insert(key.to_owned(), Value::Object(object));
        }
    }
    if !changes.deleted.is_empty() {
        let ids: BTreeSet<String> = changes.deleted.iter().map(ToString::to_string).collect();
        root.insert("deleted".to_owned(), json!(ids));
    }
    // Plain data: serializing it cannot fail.
    let mut text = serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default();
    text.push('\n');
    text
}

/// Reads the run file of the data file `data`: `None` when there is no such
/// file.
///
/// # Errors
///
/// Why the file is not used.
pub(crate) fn read(data: &Path) -> Result<Option<Loaded>, RunFileError> {
    let path = path_for(data);
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(RunFileError::Unreadable(error.to_string())),
    };
    let unreadable = |error: std::io::Error| RunFileError::Unreadable(error.to_string());
    let size = file.metadata().map_err(unreadable)?.len();
    if size > MAX_BYTES {
        return Err(RunFileError::TooLarge);
    }
    // The size was checked, but a file may grow: read no more than the limit.
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(RunFileError::TooLarge);
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| RunFileError::Invalid("it is not UTF-8 text".to_owned()))?;
    parse(&text).map(Some)
}

/// Writes the run file `save` asks for, through a temporary file in the same
/// folder and a rename, so a failed write leaves the old file as it was.
///
/// # Errors
///
/// The reason it could not be written; also a file over [`MAX_BYTES`], which
/// [`read`] would refuse.
pub(crate) fn write(save: &RunSave) -> Result<(), String> {
    let text = to_json(save.id, &save.changes);
    if text.len() as u64 > MAX_BYTES {
        return Err(RunFileError::TooLarge.to_string());
    }
    crate::disk::replace(&save.path, text.as_bytes())
}

/// Puts the run file beside the data file `data` over the run of `source`,
/// which was just read from it. A file that is not used, or not used whole,
/// leaves a warning in `source.run_problem` that names it.
pub(crate) fn attach(source: &mut Source, data: &Path) {
    /// What the warning says after why: the file stays as it is.
    const KEPT: &str = "It will not be changed; edits to this run stay in this session.";
    let name = file_name(&path_for(data));
    let refuse = |source: &mut Source, why: String| {
        source.run_problem = Some(format!("{name} {why} {KEPT}"));
        source.run_file = RunFile::ReadOnly;
    };
    let loaded = match read(data) {
        Ok(None) => return,
        Ok(Some(loaded)) => loaded,
        Err(error) => {
            refuse(source, format!("was not used: {error}."));
            return;
        }
    };
    if source.run.as_ref().is_some_and(|run| run.id != loaded.id) {
        refuse(
            source,
            "was not used: it belongs to another run (was it copied from another recording?)."
                .to_owned(),
        );
        return;
    }
    // An operator or notes past their limits are cut when taken in: the file
    // holds more than the run keeps.
    let cut =
        loaded.changes.operator.as_ref().is_some_and(|operator| {
            operator.chars().count() > crate::state::run::MAX_OPERATOR_CHARS
        }) || loaded.changes.notes.chars().count() > crate::state::run::MAX_NOTES_CHARS;
    let mut run = source
        .run
        .take()
        .unwrap_or_else(|| Run::unrecorded(loaded.id));
    let left_out = loaded.left_out + run.take_changes(loaded.changes);
    source.run = Some(run);
    let mut parts = Vec::new();
    if left_out > 0 {
        parts.push(format!(
            "was used without {} it could not use",
            crate::numbers::counted(left_out, "entry", "entries")
        ));
    }
    if loaded.unknown_keys > 0 {
        parts.push(format!(
            "holds {} this Octant does not know",
            crate::numbers::counted(loaded.unknown_keys, "key", "keys")
        ));
    }
    if cut {
        parts.push("holds an operator or notes longer than this Octant keeps".to_owned());
    }
    if !parts.is_empty() {
        refuse(source, format!("{}.", parts.join(" and ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::source::tests::source;
    use crate::tests::Folder;

    fn id() -> RunId {
        RunId::parse("01234567-89ab-4def-8123-456789abcdef").unwrap()
    }

    fn file_source(path: &Path) -> Source {
        let mut opened = source("one", "time,a\n0,1\n1,2\n");
        opened.origin = crate::state::source::Origin::File {
            path: path.to_path_buf(),
            bytes: 1,
        };
        opened
    }

    #[test]
    fn what_is_written_is_read_back_the_same() {
        let mut changes = RunChanges {
            operator: Some("Ana \"the\" operator".to_owned()),
            notes: "line one\nline two \u{2014} caf\u{e9}".to_owned(),
            ..RunChanges::default()
        };
        let mut event = Event::new(Timestamp::from_nanos(5), "spike").unwrap();
        event.id = EventId::from_u64(0xb1);
        changes.added.push(event);
        changes
            .labels
            .insert(EventId::from_u64(2), "renamed".to_owned());
        changes
            .event_notes
            .insert(EventId::from_u64(2), "why".to_owned());
        changes.deleted.insert(EventId::from_u64(3));
        let loaded = parse(&to_json(id(), &changes)).unwrap();
        assert_eq!(loaded.id, id());
        assert_eq!(loaded.changes, changes);
        assert_eq!(loaded.left_out, 0);
    }

    #[test]
    fn a_run_of_as_many_events_as_it_can_hold_is_read_back_and_a_larger_file_is_not_written() {
        let folder = Folder::new("run-file-full");
        let data = folder.file("d.csv", "");
        let mut changes = RunChanges::default();
        for at in (1_780_000_000_000_000_000..).take(crate::state::run::MAX_EVENTS) {
            let label = "\u{e9}".repeat(octant_origin::run::MAX_LABEL_CHARS);
            let event = Event::new(Timestamp::from_nanos(at), &label);
            changes.added.push(event.unwrap());
        }
        let mut save = RunSave {
            source: "d".to_owned(),
            path: path_for(&data),
            id: id(),
            changes,
        };
        write(&save).unwrap();
        let events = || read(&data).unwrap().unwrap().changes.added.len();
        assert_eq!(events(), crate::state::run::MAX_EVENTS);
        // A file that would be refused at the next open is not written.
        for event in &mut save.changes.added {
            event.note = Some("n".repeat(octant_origin::run::MAX_NOTE_CHARS));
        }
        assert!(write(&save).unwrap_err().contains("16 MiB"));
        assert_eq!(events(), crate::state::run::MAX_EVENTS, "the old file");
    }

    #[test]
    fn hostile_text_is_refused_without_a_panic() {
        for text in [
            "",
            "not json",
            "[]",
            "null",
            "{}",
            "{\"format_version\": 1}",
            "{\"format_version\": 0, \"run_id\": \"x\"}",
            "{\"format_version\": \"1\", \"run_id\": \"x\"}",
            "{\"format_version\": 1, \"run_id\": 7}",
            "{\"format_version\": 1, \"run_id\": \"not-a-uuid\"}",
        ] {
            assert!(
                matches!(parse(text), Err(RunFileError::Invalid(_))),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_newer_version_is_refused_and_unknown_keys_are_skipped() {
        let newer = format!("{{\"format_version\": 2, \"run_id\": \"{}\"}}", id());
        assert_eq!(parse(&newer), Err(RunFileError::Newer(2)));
        let extra = format!(
            "{{\"format_version\": 1, \"run_id\": \"{}\", \"colour\": [1, 2], \"operator\": \"Ana\"}}",
            id()
        );
        let loaded = parse(&extra).unwrap();
        assert_eq!(loaded.changes.operator.as_deref(), Some("Ana"));
        assert_eq!(loaded.left_out, 0);
    }

    #[test]
    fn entries_that_cannot_be_used_are_left_out_and_counted() {
        let long = "x".repeat(129);
        let text = format!(
            r#"{{"format_version": 1, "run_id": "{}",
              "events": [
                {{"id": "00000000000000a1", "at": 1, "label": "ok"}},
                {{"id": "00000000000000a1", "at": 2, "label": "twice"}},
                {{"id": "00000000000000a2", "at": 5, "end": 1, "label": "backwards"}},
                {{"id": "00000000000000a3", "at": 1, "label": "{long}"}},
                {{"id": "00000000000000a4", "at": 1, "label": "  "}},
                {{"id": "zz", "at": 1, "label": "bad id"}},
                7
              ],
              "labels": {{"00000000000000a1": "{long}", "nope": "x", "00000000000000a5": ""}},
              "event_notes": {{"00000000000000a1": 5}},
              "deleted": ["00000000000000a6", 9]
            }}"#,
            id()
        );
        let loaded = parse(&text).unwrap();
        assert_eq!(loaded.changes.added.len(), 1);
        assert_eq!(loaded.changes.added[0].label, "ok");
        assert!(loaded.changes.labels.is_empty());
        assert!(loaded.changes.event_notes.is_empty());
        assert_eq!(loaded.changes.deleted.len(), 1);
        // 6 events + 3 labels + 1 note + 1 deleted.
        assert_eq!(loaded.left_out, 11);
    }

    #[test]
    fn a_file_over_the_limit_is_refused_unread() {
        let folder = Folder::new("run-file-big");
        let data = folder.file("d.csv", "");
        let file = std::fs::File::create(path_for(&data)).unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(read(&data), Err(RunFileError::TooLarge));
    }

    #[test]
    fn no_run_file_is_no_problem() {
        let folder = Folder::new("run-file-none");
        let data = folder.file("d.csv", "");
        assert_eq!(read(&data), Ok(None));
        let mut opened = file_source(&data);
        attach(&mut opened, &data);
        assert!(opened.run.is_none() && opened.run_problem.is_none());
    }

    #[test]
    fn a_written_file_is_attached_to_its_source() {
        let folder = Folder::new("run-file-attach");
        let data = folder.file("d.csv", "");
        let changes = RunChanges {
            operator: Some("Ana".to_owned()),
            notes: "kept".to_owned(),
            ..RunChanges::default()
        };
        let save = RunSave {
            source: "one".to_owned(),
            path: path_for(&data),
            id: id(),
            changes,
        };
        write(&save).unwrap();
        let mut opened = file_source(&data);
        attach(&mut opened, &data);
        let run = opened.run.as_ref().unwrap();
        assert_eq!(run.id, id());
        assert_eq!(run.operator(), "Ana");
        assert_eq!(run.notes(), "kept");
        assert!(opened.run_problem.is_none());
    }

    #[test]
    fn a_file_that_belongs_to_another_run_is_not_used_and_is_named() {
        let folder = Folder::new("run-file-other");
        let data = folder.file("d.csv", "");
        std::fs::write(
            path_for(&data),
            to_json(RunId::new(), &RunChanges::default()),
        )
        .unwrap();
        let mut opened = file_source(&data);
        opened.run = Some(Run::unrecorded(id()));
        attach(&mut opened, &data);
        let problem = opened.run_problem.unwrap();
        assert!(problem.contains("d.csv.octrun"), "{problem}");
        assert!(problem.contains("another run"), "{problem}");
        assert!(opened.run.unwrap().changes.is_empty());
    }

    /// Opens a source over a run file holding `text`, and returns it.
    fn attached(name: &str, text: &str) -> Source {
        let folder = Folder::new(name);
        let data = folder.file("d.csv", "");
        std::fs::write(path_for(&data), text).unwrap();
        let mut opened = file_source(&data);
        attach(&mut opened, &data);
        opened
    }

    #[test]
    fn a_file_that_was_refused_or_used_in_part_is_read_only_and_says_so() {
        let run = id();
        let head = format!("\"format_version\": 1, \"run_id\": \"{run}\"");
        let long_notes = "n".repeat(crate::state::run::MAX_NOTES_CHARS + 5);
        let cases: Vec<(&str, String, &str)> = vec![
            (
                "newer",
                format!("{{\"format_version\": 2, \"run_id\": \"{run}\"}}"),
                "was not used: it is of version 2",
            ),
            (
                "json",
                "{ nope".to_owned(),
                "was not used: it is not a run file",
            ),
            (
                "large",
                format!("{{{head}, \"notes\": \"{}\"}}", "x".repeat(17 * 1024 * 1024)),
                "was not used: it is larger than 16 MiB",
            ),
            (
                "unknown",
                format!("{{{head}, \"later\": [1], \"also\": 2}}"),
                "holds 2 keys this Octant does not know",
            ),
            (
                "event-key",
                format!(
                    "{{{head}, \"events\": [{{\"id\": \"00000000000000a1\", \"at\": 5, \"label\": \"go\", \"color\": \"red\"}}]}}"
                ),
                "holds 1 key this Octant does not know",
            ),
            (
                "operator-type",
                format!("{{{head}, \"operator\": 5}}"),
                "was used without 1 entry it could not use",
            ),
            (
                "left",
                format!("{{{head}, \"deleted\": [3]}}"),
                "was used without 1 entry it could not use",
            ),
            (
                "cut",
                format!("{{{head}, \"notes\": \"{long_notes}\"}}"),
                "holds an operator or notes longer than this Octant keeps",
            ),
        ];
        for (name, text, says) in &cases {
            let opened = attached(&format!("run-file-ro-{name}"), text);
            assert_eq!(opened.run_file, RunFile::ReadOnly, "{name}");
            let problem = opened.run_problem.clone().unwrap();
            assert!(problem.starts_with("d.csv.octrun "), "{name}: {problem}");
            assert!(problem.contains(says), "{name}: {problem}");
            assert!(
                problem
                    .ends_with("It will not be changed; edits to this run stay in this session."),
                "{name}: {problem}"
            );
            assert_eq!(
                opened.run_file_kept().as_deref(),
                Some("Not saved: d.csv.octrun is kept as it is."),
                "{name}"
            );
        }
        // Another run's file, for a source that has a run of its own.
        let folder = Folder::new("run-file-ro-other");
        let data = folder.file("d.csv", "");
        std::fs::write(
            path_for(&data),
            to_json(RunId::new(), &RunChanges::default()),
        )
        .unwrap();
        let mut opened = file_source(&data);
        opened.run = Some(Run::unrecorded(id()));
        attach(&mut opened, &data);
        assert_eq!(opened.run_file, RunFile::ReadOnly);
        assert!(opened.run_problem.unwrap().contains("another run"));
    }

    #[test]
    fn an_event_with_an_unknown_key_is_used_and_keeps_the_file() {
        let run = id();
        let text = format!(
            "{{\"format_version\": 1, \"run_id\": \"{run}\", \"events\": [{{\"id\": \"00000000000000a1\", \"at\": 5, \"label\": \"go\", \"color\": \"red\"}}]}}"
        );
        let opened = attached("run-file-event-key", &text);
        assert_eq!(opened.run.as_ref().unwrap().events().len(), 1, "used");
        assert_eq!(opened.run_file, RunFile::ReadOnly);
        // With only the known keys, an event keeps the file writable.
        let known = format!(
            "{{\"format_version\": 1, \"run_id\": \"{run}\", \"events\": [{{\"id\": \"00000000000000a1\", \"at\": 5, \"end\": 9, \"label\": \"go\", \"note\": \"n\"}}]}}"
        );
        let opened = attached("run-file-event-known", &known);
        assert_eq!(opened.run_file, RunFile::Writable);
        assert!(opened.run_problem.is_none());
    }

    #[test]
    fn a_whole_file_and_no_file_stay_writable() {
        let whole = attached("run-file-whole", &to_json(id(), &RunChanges::default()));
        assert_eq!(whole.run_file, RunFile::Writable);
        assert!(whole.run_problem.is_none() && whole.run_file_kept().is_none());
        let folder = Folder::new("run-file-none");
        let data = folder.file("d.csv", "");
        let mut opened = file_source(&data);
        attach(&mut opened, &data);
        assert_eq!(opened.run_file, RunFile::Writable);
        assert!(opened.run_problem.is_none());
    }

    #[test]
    fn a_broken_file_leaves_a_problem_that_names_it() {
        let folder = Folder::new("run-file-broken");
        let data = folder.file("d.csv", "");
        std::fs::write(path_for(&data), "{ nope").unwrap();
        let mut opened = file_source(&data);
        attach(&mut opened, &data);
        assert!(opened.run.is_none());
        let problem = opened.run_problem.unwrap();
        assert!(problem.contains("d.csv.octrun was not used"), "{problem}");
    }

    #[test]
    fn a_file_with_unusable_entries_is_used_and_says_so() {
        let folder = Folder::new("run-file-partial");
        let data = folder.file("d.csv", "");
        std::fs::write(
            path_for(&data),
            format!(
                "{{\"format_version\": 1, \"run_id\": \"{}\", \"operator\": \"Ana\", \"deleted\": [3]}}",
                id()
            ),
        )
        .unwrap();
        let mut opened = file_source(&data);
        attach(&mut opened, &data);
        assert_eq!(opened.run.as_ref().unwrap().operator(), "Ana");
        let problem = opened.run_problem.unwrap();
        assert!(
            problem.contains("d.csv.octrun was used without 1 entry"),
            "{problem}"
        );
    }

    #[test]
    fn writing_to_a_target_that_is_a_folder_fails_with_a_reason() {
        let folder = Folder::new("run-file-readonly");
        let target = folder.0.join("d.csv.octrun");
        std::fs::create_dir_all(&target).unwrap();
        let save = RunSave {
            source: "one".to_owned(),
            path: target.clone(),
            id: id(),
            changes: RunChanges::default(),
        };
        assert!(write(&save).is_err());
        assert!(target.is_dir(), "the target is as it was");
    }
}
