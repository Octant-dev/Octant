//! # Mark
//!
//! What the Mark button and the `M` key do, decided from the state: which
//! source is marked, where, and by which road. A live source that records
//! sends the mark to its recorder (the event becomes part of the recording);
//! a live source that does not record holds it for the session; a file takes
//! it at cursor A of the active plot and keeps it in its run file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/mark.rs` | State | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MarkPlan`] | enum | what a mark does now: `Recording`, `Session`, `OnFile`, or why it cannot (`NeedsCursor`, `Nothing`) |
//! | [`AppState::mark_plan`] | fn | the plan for the active plot's first live source, else its first source, else the first source open |
//! | [`AppState::sources_of`], [`AppState::events_among`] | fn | the sources with a channel among some, and their runs' events in time order, which a plot draws |
//! | [`MARK_NEEDS_CURSOR`] | const | the tooltip of the disabled button: `Set cursor A to mark a file` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`crate::state::Source`], [`crate::state::CursorId`] |
//! | Used by | [`crate::ui::regions::top_bar`] (the button), [`crate::app`] (the key) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::align;
use crate::state::{CursorId, LiveId, Source};
use octant_origin::run::Event;
use octant_origin::Timestamp;

/// The tooltip of the Mark button while a file has no cursor A.
pub(crate) const MARK_NEEDS_CURSOR: &str = "Set cursor A to mark a file";

/// What a mark does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MarkPlan {
    /// The source records: the event goes to the recorder.
    Recording {
        /// The source's latest connection.
        live: LiveId,
        /// The source's name.
        source: String,
        /// The event, at the newest sample.
        event: Event,
    },
    /// A live source that does not record: held for the session.
    Session {
        /// The source's name.
        source: String,
        /// The event, at the newest sample.
        event: Event,
    },
    /// A file: the event is kept in its run file.
    OnFile {
        /// The source's name.
        source: String,
        /// The event, at cursor A.
        event: Event,
    },
    /// A file with no cursor A on the active plot.
    NeedsCursor,
    /// No source to mark.
    Nothing,
}

impl AppState {
    /// Returns the source a mark goes to: the active plot's first live
    /// source, else its first source, else the first source open (never a
    /// derived one, which has no run).
    fn mark_source(&self) -> Option<&Source> {
        let in_plot: Vec<&Source> = self
            .views
            .active()
            .kind
            .channels()
            .unwrap_or_default()
            .iter()
            .filter_map(|id| {
                self.sources.iter().find(|source| {
                    !source.is_derived() && source.channels.iter().any(|channel| channel.id() == id)
                })
            })
            .collect();
        in_plot
            .iter()
            .find(|source| source.is_live())
            .or_else(|| in_plot.first())
            .copied()
            .or_else(|| self.sources.iter().find(|source| !source.is_derived()))
    }

    /// Returns the sources that have a channel among `channels`, in the order
    /// of the sources.
    pub(crate) fn sources_of(&self, channels: &[octant_origin::ChannelId]) -> Vec<&Source> {
        self.sources
            .iter()
            .filter(|source| {
                source
                    .channels
                    .iter()
                    .any(|channel| channels.contains(channel.id()))
            })
            .collect()
    }

    /// Returns the events of the runs of the sources that have a channel
    /// among `channels`, in time order, at the times the views show them
    /// (each source's offset added).
    pub(crate) fn events_among(&self, channels: &[octant_origin::ChannelId]) -> Vec<Event> {
        let mut events: Vec<Event> = self
            .sources_of(channels)
            .into_iter()
            .filter_map(|source| source.run.as_ref().map(|run| (run, source.offset_ns)))
            .flat_map(|(run, offset_ns)| {
                run.events().into_iter().map(move |mut event| {
                    event.at = align::to_view(event.at, offset_ns);
                    event.end = event.end.map(|end| align::to_view(end, offset_ns));
                    event
                })
            })
            .collect();
        events.sort_by_key(|event| (event.at, event.id));
        events
    }

    /// Returns what a mark does now. The label is `Mark <n>`, `n` counting
    /// the run's events.
    pub(crate) fn mark_plan(&self) -> MarkPlan {
        let Some(source) = self.mark_source() else {
            return MarkPlan::Nothing;
        };
        let label = format!(
            "Mark {}",
            source
                .run
                .as_ref()
                .map_or(0, crate::state::Run::event_count)
                + 1
        );
        let name = source.name.clone();
        if let Some(info) = source.live_info() {
            let newest = source
                .channels
                .iter()
                .filter_map(|channel| channel.times().last().copied())
                .max();
            let Some(at) = newest else {
                return MarkPlan::Nothing;
            };
            let Ok(event) = Event::new(at, label) else {
                return MarkPlan::Nothing;
            };
            return if info.recording.is_some() {
                MarkPlan::Recording {
                    live: info.id,
                    source: name,
                    event,
                }
            } else {
                MarkPlan::Session {
                    source: name,
                    event,
                }
            };
        }
        // Cursor A is a time of the views; the event is kept in the source's own.
        let at: Option<Timestamp> = self
            .cursors_for(self.views.active().id)
            .get(CursorId::A)
            .map(|at| align::to_own(at, source.offset_ns));
        match at.and_then(|at| Event::new(at, label).ok()) {
            Some(event) => MarkPlan::OnFile {
                source: name,
                event,
            },
            None => MarkPlan::NeedsCursor,
        }
    }
}
