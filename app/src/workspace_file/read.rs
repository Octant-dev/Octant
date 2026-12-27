//! # Workspace File: Read
//!
//! Reads a workspace document from its text, whatever build of Octant wrote it:
//! a view of a kind this one does not know is skipped, and a layout that does
//! not fit is replaced.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/read.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`WorkspaceDocument::from_json`] | fn | parses and checks a document |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::check`] (what a file is refused for); [`Layout`], [`Views`]; `serde_json` |
//! | Used by | [`crate::files`]; the fuzz target |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::acknowledged::{self, SavedAcknowledged};
use super::saved::{SavedChannel, SavedDifference, SavedRange, SavedSource};
use super::{check, WorkspaceDocument, WorkspaceFileError, FORMAT_VERSION};
use crate::state::flights::Compared;
use crate::state::views::{View, ViewId, Views};
use crate::state::Layout;
use serde::Deserialize;
use serde_json::Value;

/// The `kind` tags this build knows, the terminal's apart: it is never saved. A
/// view with another tag is skipped.
const KNOWN_KINDS: [&str; 7] = ["plot", "readouts", "table", "xy", "scene", "map", "alerts"];

/// The document as it is read: views still raw, so each can be judged on its
/// own.
#[derive(Deserialize)]
struct RawDocument {
    /// The recordings.
    sources: Vec<SavedSource>,
    /// The differences; absent in files from before them.
    #[serde(default)]
    differences: Vec<SavedDifference>,
    /// The flights compared; absent in files from before them.
    #[serde(default)]
    flights: Compared,
    /// The acknowledged alerts; absent in files from before them.
    #[serde(default)]
    acknowledged: Vec<SavedAcknowledged>,
    /// The trace colors.
    channels: Vec<SavedChannel>,
    /// The views, not yet parsed.
    views: Vec<Value>,
    /// The layout, not yet parsed; absent in files from before layouts.
    #[serde(default)]
    layout: Option<Value>,
    /// The active view.
    active_view: ViewId,
    /// The visible range.
    #[serde(default)]
    visible: Option<SavedRange>,
}

impl WorkspaceDocument {
    /// Parses `text`. The version is checked first; unknown fields are
    /// ignored; a view of an unknown kind is skipped and counted.
    pub(crate) fn from_json(text: &str) -> Result<Self, WorkspaceFileError> {
        let document: Value = serde_json::from_str(text)?;
        check::version(&document)?;
        check::counts(&document)?;
        check::channel_ids(&document)?;
        check::widths(&document)?;
        let raw: RawDocument = serde_json::from_value(document)?;
        check::sources(&raw.sources)?;
        check::channels(&raw.channels)?;
        let (mut views, skipped) = read_views(raw.views)?;
        check::views(&views)?;
        if views.is_empty() {
            views.push(Views::default().active().clone());
        }
        let active_view = if views.iter().any(|view| view.id == raw.active_view) {
            raw.active_view
        } else {
            views[0].id
        };
        let skipped_views = skipped.len();
        let skipped: Vec<ViewId> = skipped.into_iter().flatten().collect();
        let (layout, layout_reset) = read_layout(
            raw.layout,
            &skipped,
            &Views::restore(views.clone(), active_view),
        );
        Ok(Self {
            format_version: FORMAT_VERSION,
            sources: raw.sources,
            differences: raw.differences,
            flights: raw.flights,
            acknowledged: acknowledged::read(raw.acknowledged),
            channels: raw.channels,
            views,
            layout,
            active_view,
            visible: raw.visible,
            skipped_views,
            layout_reset,
        })
    }
}

/// Reads the views of a file. Returns those of a kind this build knows, and the
/// ids of the others, `None` for one that says none.
fn read_views(raw: Vec<Value>) -> Result<(Vec<View>, Vec<Option<ViewId>>), WorkspaceFileError> {
    let (mut views, mut skipped) = (Vec::new(), Vec::new());
    for value in raw {
        let kind = value.get("kind").and_then(Value::as_str);
        if kind.is_some_and(|kind| !KNOWN_KINDS.contains(&kind)) {
            skipped.push(value.get("id").and_then(Value::as_u64).map(ViewId));
            continue;
        }
        check::stacking(&value)?;
        let mut view: View = serde_json::from_value(value)?;
        check::clean(&mut view)?;
        views.push(view);
    }
    Ok((views, skipped))
}

/// Returns the layout a file holds, and whether it had to be replaced. A file
/// from before layouts gets the default arrangement of its views silently; a
/// layout that does not fit them (after the views of an unknown kind are
/// taken out) gets it with `true`, so a notice can say so. A layout never
/// makes a file refuse: it is only an arrangement.
fn read_layout(saved: Option<Value>, skipped: &[ViewId], views: &Views) -> (Layout, bool) {
    let Some(saved) = saved else {
        return (Layout::arranged(views), false);
    };
    if let Ok(mut layout) = serde_json::from_value::<Layout>(saved) {
        layout.drop_views(skipped);
        if layout.check(views).is_ok() {
            return (layout, false);
        }
    }
    (Layout::arranged(views), true)
}
