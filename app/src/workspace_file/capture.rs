//! # Workspace File: Capture
//!
//! Describes what is open as a workspace document: the recordings by their
//! paths, the views without the terminal, and how each channel is drawn.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/capture.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`WorkspaceDocument::capture`] | fn | the document of an [`AppState`] |
//! | [`WorkspaceDocument::beside`] | fn | the document with each recording's path relative to the workspace's folder too |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`] (read accessors); [`super::saved`]; [`crate::paths::without_extended_prefix`] |
//! | Used by | [`crate::files`] (writes it), the state (its unsaved mark) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::acknowledged::Acknowledged;
use super::saved::{SavedChannel, SavedLimits, SavedRange, SavedSource};
use super::{WorkspaceDocument, FORMAT_VERSION};
use crate::state::flights::Compared;
use crate::state::source::SAMPLE_PATH;
use crate::state::views::{View, ViewId, ViewKind};
use crate::state::{AppState, Layout};
use octant_origin::{ChannelId, LimitLevel};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

impl WorkspaceDocument {
    /// Describes `state`.
    pub(crate) fn capture(state: &AppState) -> Self {
        let sources = sources(state);
        let acknowledged = acknowledged(state, &sources);
        let (views, layout, active_view) = views(state);
        Self {
            format_version: FORMAT_VERSION,
            sources,
            differences: state.saved_differences(),
            flights: state.compared().clone(),
            acknowledged,
            channels: channels(state),
            views,
            layout,
            active_view,
            visible: state.time().map(|time| SavedRange {
                start: *time.visible().start(),
                end: *time.visible().end(),
            }),
            skipped_views: 0,
            layout_reset: false,
        }
    }

    /// Describes the view `view` of `state` alone, for other data: with the
    /// channels it shows, no recording and no time. Returns `None` when it is
    /// not there or shows no channel.
    pub(crate) fn template_of(state: &AppState, view: ViewId) -> Option<Self> {
        let whole = Self::capture(state);
        let mut only = whole.views.into_iter().find(|one| one.id == view)?;
        let shown: HashSet<ChannelId> = only.kind.channels()?.iter().cloned().collect();
        if shown.is_empty() {
            return None;
        }
        only.kind.refit(&|id| Some(id.clone()));
        let channels = whole.channels.into_iter();
        Some(Self {
            sources: Vec::new(),
            differences: Vec::new(),
            flights: Compared::default(),
            acknowledged: Acknowledged::default(),
            channels: channels
                .filter(|channel| shown.contains(&channel.id))
                .collect(),
            views: vec![only],
            layout: Layout::grid(&[view]),
            active_view: view,
            visible: None,
            ..whole
        })
    }

    /// Adds where each recording and each 3D view's scene file is relative to
    /// `folder`, the resolved folder the workspace file will be in. A recording
    /// that did not load keeps the place it was saved with.
    #[must_use]
    pub(crate) fn beside(mut self, folder: &Path) -> Self {
        let folder = portable(folder);
        for source in &mut self.sources {
            if source.relative_path.is_none() && source.path != SAMPLE_PATH {
                source.relative_path = relative_path(Path::new(&source.path), Path::new(&folder));
            }
        }
        for view in &mut self.views {
            if let ViewKind::Scene(scene) = &mut view.kind {
                // The folder is resolved, so the file is too: a short name or
                // a link in its path would hide that they are neighbors.
                let resolved = scene.file.canonicalize().ok();
                let mut places = resolved.iter().chain([&scene.file]);
                scene.relative_file = places
                    .find_map(|file| relative_path(Path::new(&portable(file)), Path::new(&folder)));
            }
        }
        self
    }

    /// Finds each 3D view's scene file from `folder`, where the workspace file
    /// was read: the place beside it counts before the one it was saved with.
    #[must_use]
    pub(crate) fn found_from(mut self, folder: &Path) -> Self {
        let folder = PathBuf::from(portable(folder));
        for view in &mut self.views {
            if let ViewKind::Scene(scene) = &mut view.kind {
                let beside = scene.relative_file.take().map(|file| folder.join(file));
                if let Some(file) = beside.filter(|file| file.is_file()) {
                    scene.file = PathBuf::from(portable(&file));
                }
            }
        }
        self
    }
}

/// Returns the recordings open, and those a workspace named that did not load,
/// so a later save can still find them again. A live source has no file to
/// reopen: it is not a recording, though its channels' colors and plots are
/// saved with the others.
fn sources(state: &AppState) -> Vec<SavedSource> {
    let open = state.sources().iter().filter_map(|source| {
        let path = source.path()?;
        Some(SavedSource {
            name: source.name.clone(),
            path: portable(path),
            relative_path: None,
            offset_ns: source.offset_ns,
        })
    });
    let not_loaded = state.unresolved_sources().iter().cloned();
    open.chain(not_loaded).collect()
}

/// Returns the alerts acknowledged of the recordings in `sources`: a live
/// source is not opened again.
fn acknowledged(state: &AppState, sources: &[SavedSource]) -> Acknowledged {
    let named: HashSet<&str> = sources.iter().map(|source| source.name.as_str()).collect();
    let alerts = state.alerts().acknowledged();
    alerts
        .filter(|(id, _)| named.contains(id.source()))
        .map(|(id, level)| (id.clone(), level))
        .collect()
}

/// Returns how each channel is drawn, in the order they were added.
fn channels(state: &AppState) -> Vec<SavedChannel> {
    let mut displays: Vec<_> = state.displays().collect();
    displays.sort_by_key(|(_, display)| display.trace);
    displays
        .into_iter()
        .map(|(id, display)| SavedChannel {
            id: id.clone(),
            trace: display.trace,
            width: display.width,
            color: display.color,
            dashed: display.dashed,
            limits: display.limits.as_ref().map(SavedLimits::of),
            warning_states: states(state, id, LimitLevel::Warning),
            alarm_states: states(state, id, LimitLevel::Alarm),
        })
        .collect()
}

/// Returns the states of the channel `id` that have the level `level`.
fn states(state: &AppState, id: &ChannelId, level: LimitLevel) -> Vec<String> {
    let levels = state.state_levels_of(id).into_iter();
    let states = levels.flat_map(|levels| levels.at(level));
    states.map(str::to_owned).collect()
}

/// Returns the views, where they sit and which is active, as if the terminal's
/// were removed: it is never saved.
fn views(state: &AppState) -> (Vec<View>, Layout, ViewId) {
    let terminal = state.views().terminal();
    let mut layout = state.layout().as_saved();
    if let Some(view) = terminal {
        layout.drop_views(&[view]);
    }
    let kept = state.views().iter();
    let kept = kept.filter(|view| Some(view.id) != terminal);
    let views: Vec<View> = kept.cloned().collect();
    let active = state.views().active().id;
    let active = match views.first() {
        Some(first) if Some(active) == terminal => first.id,
        _ => active,
    };
    (views, layout, active)
}

/// Returns `path` with forward slashes, without Windows' extended-length
/// prefix (`\\?\C:\…`, `\\?\UNC\server\…`) that resolving a path adds.
fn portable(path: &Path) -> String {
    let text = crate::paths::without_extended_prefix(&path.to_string_lossy());
    text.replace('\\', "/")
}

/// Returns where `path` is relative to `dir`: below it (`data/run.csv`), or
/// in a sibling folder (`../other/run.csv`); `None` for anywhere else.
fn relative_path(path: &Path, dir: &Path) -> Option<String> {
    let below = path.strip_prefix(dir).ok().map(Path::to_path_buf);
    let sibling = || {
        let parent = dir.parent()?;
        let rest = path.strip_prefix(parent).ok()?;
        // Under the parent but not under `dir` itself: a sibling folder.
        let mut relative = PathBuf::from("..");
        relative.push(rest);
        Some(relative)
    };
    let relative = below.or_else(sibling)?;
    let parts: Vec<_> = relative
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            Component::ParentDir => Some("..".to_owned()),
            _ => None,
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

#[cfg(test)]
mod tests;
