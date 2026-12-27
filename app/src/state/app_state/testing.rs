//! # State Test Sources
//!
//! What the tests of the state's doors share: files opened through the load
//! events as [`crate::files`] sends them, and a workspace document.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/testing.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`started`] | fn | a file starts to open |
//! | [`open`], [`open_source`] | fn | a file opens: from its text, or as a source made ready |
//! | [`channel_id`], [`members`] | fn | an id from its text; the channels a view holds |
//! | [`AppState::gather_in_first_plot`] | fn | every channel in one plot, for the tests that look at one |
//! | [`document`] | fn | a small workspace: a source, a plot and a visible range |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`]; [`crate::state::source`] (a source from text) |
//! | Used by | the tests of [`crate::state::app_state`] and its doors, and of what reads a state |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod live;

use crate::state::source::tests::source;
use crate::state::views::Views;
use crate::state::{AppState, Layout, LoadEvent, LoadId, Source, ViewId};
use crate::workspace_file::WorkspaceDocument;
use octant_origin::ChannelId;
use std::path::PathBuf;

/// The load `id` of the file `name`.csv starts.
pub(super) fn started(state: &mut AppState, id: u64, name: &str) {
    state.receive(LoadEvent::Started {
        id: LoadId(id),
        name: name.to_owned(),
        file: format!("{name}.csv"),
        path: PathBuf::from(format!("/data/{name}.csv")),
    });
}

/// Opens the file `name`.csv that holds `text`, as the load `id`.
pub(crate) fn open(state: &mut AppState, id: u64, name: &str, text: &str) {
    open_source(state, id, source(name, text));
}

/// Opens the file source `opened`, as the load `id`.
pub(super) fn open_source(state: &mut AppState, id: u64, opened: Source) {
    started(state, id, &opened.name);
    state.receive(LoadEvent::Finished {
        id: LoadId(id),
        result: Ok(Box::new(opened)),
    });
}

/// The channel id `path`, as `source/channel`.
pub(crate) fn channel_id(path: &str) -> ChannelId {
    ChannelId::parse(path).unwrap()
}

/// The channels the view `view` holds, in order.
pub(super) fn members(state: &AppState, view: ViewId) -> Vec<ChannelId> {
    state
        .views()
        .get(view)
        .and_then(|view| view.kind.channels())
        .unwrap_or_default()
        .to_vec()
}

/// A workspace document with one source `a` and a plot of `a/x`, whose
/// visible range is 2 s to 4 s.
pub(super) fn document() -> WorkspaceDocument {
    WorkspaceDocument::from_json(
        r#"{ "format_version": 1,
             "sources": [{ "name": "a", "path": "/data/a.csv" }],
             "channels": [{ "id": "a/x", "trace": 5 }, { "id": "gone/y", "trace": 6 }],
             "views": [
               { "id": 3, "title": "Plot 3", "kind": "plot", "channels": ["a/x", "gone/y"] },
               { "id": 4, "title": "Globe", "kind": "globe" }
             ],
             "active_view": 3,
             "visible": { "start": 2000000000, "end": 4000000000 } }"#,
    )
    .unwrap()
}

impl AppState {
    /// Puts every channel of every view into one fresh first plot, an overlay
    /// alone in the layout: the arrangement a file had before channels were
    /// grouped by unit. For tests that look at one plot with everything in it.
    /// It bypasses the view's channel cap on purpose, so that
    /// `a_channel_beyond_the_views_cap_is_not_added` can start from a plot
    /// over it.
    pub(crate) fn gather_in_first_plot(&mut self) {
        let shown: std::collections::BTreeSet<&ChannelId> = self
            .views
            .iter()
            .filter_map(|view| view.kind.plot())
            .flat_map(|plot| &plot.channels)
            .collect();
        let channels: Vec<ChannelId> = self
            .sources
            .iter()
            .flat_map(|source| &source.channels)
            .map(|channel| channel.id().clone())
            .filter(|id| shown.contains(id))
            .collect();
        self.views = Views::default();
        self.layout = Layout::default();
        if let Some(plot) = self.plot_of(ViewId(1)) {
            plot.channels = channels;
        }
    }
}
