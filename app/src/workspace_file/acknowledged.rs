//! # Workspace File: Acknowledged Alerts
//!
//! The alerts the user has acknowledged, as a workspace lists them. The alerts
//! themselves are found again in the data.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/acknowledged.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Acknowledged`] | type | the alerts, each with the level it had |
//! | [`SavedAcknowledged`] | struct | one of them in the file: whose it is, when it began, and whether it was an alarm |
//! | [`write()`], [`read()`] | fn | to the list of the file, and back |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AlertId`], [`Subject`], [`LimitLevel`]; `serde` |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::alerts::{AlertId, Subject};
use octant_origin::{ChannelId, LimitLevel, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An alert the user has acknowledged, as a workspace keeps it. The alerts
/// themselves are found again in the data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SavedAcknowledged {
    /// Whose it is.
    #[serde(flatten)]
    subject: SavedSubject,
    /// The source's own time it began at.
    from: Timestamp,
    /// Whether it was an alarm by then, and not a warning.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    alarm: bool,
}

/// Whose an acknowledged alert is, as a workspace keeps it: one of these keys.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SavedSubject {
    /// The channel that was outside its limits.
    Channel(ChannelId),
    /// The source that sent nothing.
    Source(String),
    /// The first of the channels that had no sample while others had.
    Silent(ChannelId),
}

/// The alerts acknowledged, each with the level it had.
pub(crate) type Acknowledged = BTreeMap<AlertId, LimitLevel>;

/// Writes the acknowledged alerts as a list.
pub(super) fn write<S: serde::Serializer>(
    acknowledged: &Acknowledged,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(acknowledged.iter().map(|(id, level)| SavedAcknowledged {
        subject: match &id.subject {
            Subject::Limits(channel) => SavedSubject::Channel(channel.clone()),
            Subject::Source(name) => SavedSubject::Source(name.to_string()),
            Subject::Silent(channel) => SavedSubject::Silent(channel.clone()),
        },
        from: id.from,
        alarm: *level == LimitLevel::Alarm,
    }))
}

/// Returns the acknowledged alerts of a file's list.
pub(super) fn read(list: Vec<SavedAcknowledged>) -> Acknowledged {
    let read = |saved: SavedAcknowledged| {
        let level = if saved.alarm {
            LimitLevel::Alarm
        } else {
            LimitLevel::Warning
        };
        let subject = match saved.subject {
            SavedSubject::Channel(channel) => Subject::Limits(channel),
            SavedSubject::Source(name) => Subject::Source(name.into()),
            SavedSubject::Silent(channel) => Subject::Silent(channel),
        };
        let from = saved.from;
        (AlertId { subject, from }, level)
    };
    list.into_iter().map(read).collect()
}
