//! # Workspace File: Checks
//!
//! What a workspace file is refused for, each with words that name what is
//! wrong. A file is not trusted: it may be damaged, or written by hand.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/check.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`version`] | fn | the format version, before anything else is read |
//! | [`counts`], [`channel_ids`], [`widths`], [`stacking`] | fn | the raw document: no more than the caps allow, and names the app knows |
//! | [`views`], [`sources`], [`channels`] | fn | the parts once read: nothing twice, and numbers within bounds |
//! | [`clean`] | fn | a view: refused, or put in the form the app holds |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (the caps and the error); [`View`], [`Stacking`], [`LineWidth`]; [`crate::numbers::count`]; `serde_json` |
//! | Used by | [`super::read`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::saved::{SavedChannel, SavedSource};
use super::{
    WorkspaceFileError, FORMAT_VERSION, MAX_CHANNELS, MAX_SOURCES, MAX_VIEWS, MAX_VIEW_CHANNELS,
};
use crate::state::views::{Stacking, View};
use crate::state::LineWidth;
use octant_origin::ChannelId;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::hash::Hash;

/// What each check says.
type Checked = Result<(), WorkspaceFileError>;

/// The highest view id a workspace file may hold; a larger one is refused, so
/// the ids handed out later cannot overflow.
const MAX_VIEW_ID: u64 = 1_000_000;

/// The highest trace color index a workspace file may hold; a larger one is
/// refused rather than trusted.
const MAX_TRACE: usize = 65_535;

/// Returns the list that `value` holds under `key`, empty when it holds none.
fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    let list = value.get(key).and_then(Value::as_array);
    list.map_or(&[], Vec::as_slice)
}

/// Refuses `document` when it has no format version, or a newer one than this
/// build reads.
pub(super) fn version(document: &Value) -> Checked {
    match document.get("format_version").and_then(Value::as_u64) {
        None | Some(0) => Err(WorkspaceFileError::Invalid(
            "it has no format version".to_owned(),
        )),
        Some(found) if found > u64::from(FORMAT_VERSION) => Err(WorkspaceFileError::NewerVersion(
            u32::try_from(found).unwrap_or(u32::MAX),
        )),
        Some(_) => Ok(()),
    }
}

/// Refuses `document` when it names more of something than the caps allow,
/// saying which, before anything is read into the state.
pub(super) fn counts(document: &Value) -> Checked {
    let count = |key| list(document, key).len();
    let views = list(document, "views").iter();
    let listed = views.map(|view| list(view, "channels").len()).max();
    let caps = [
        ("views", count("views"), MAX_VIEWS),
        (
            "channels in one view",
            listed.unwrap_or(0),
            MAX_VIEW_CHANNELS,
        ),
        ("recordings", count("sources"), MAX_SOURCES),
        ("differences", count("differences"), MAX_CHANNELS),
        ("acknowledged alerts", count("acknowledged"), MAX_CHANNELS),
        ("channel entries", count("channels"), MAX_CHANNELS),
    ];
    match caps.iter().find(|(_, count, cap)| count > cap) {
        Some((what, _, cap)) => Err(WorkspaceFileError::Invalid(format!(
            "it names more than {} {what}",
            crate::numbers::count(*cap)
        ))),
        None => Ok(()),
    }
}

/// Refuses `document` when a channel id in it (of the saved colors or the views'
/// lists) is not one, with the id in the message; the parser's own message names
/// only what is wrong with it.
pub(super) fn channel_ids(document: &Value) -> Checked {
    let colored = list(document, "channels").iter();
    let colored = colored.filter_map(|channel| channel.get("id"));
    let views = list(document, "views").iter();
    let shown = views.flat_map(|view| list(view, "channels"));
    for id in colored.chain(shown).filter_map(Value::as_str) {
        if let Err(error) = ChannelId::parse(id) {
            let why = format!("channel id \"{id}\": {error}");
            return Err(WorkspaceFileError::Invalid(why));
        }
    }
    Ok(())
}

/// Refuses a saved channel whose `width` is not one of the known names, with
/// the channel's id in the message.
pub(super) fn widths(document: &Value) -> Checked {
    for channel in list(document, "channels") {
        let Some(width) = channel.get("width") else {
            continue;
        };
        if LineWidth::deserialize(width).is_err() {
            let id = channel.get("id").and_then(Value::as_str);
            return Err(WorkspaceFileError::Invalid(format!(
                "the width {width} of channel \"{}\" is not thin, normal or thick",
                id.unwrap_or("?")
            )));
        }
    }
    Ok(())
}

/// Refuses a saved view whose `stacking` is not one of the known names, with
/// the view's title in the message.
pub(super) fn stacking(view: &Value) -> Checked {
    match view.get("stacking") {
        Some(stacking) if Stacking::deserialize(stacking).is_err() => {
            let title = view.get("title").and_then(Value::as_str);
            Err(WorkspaceFileError::Invalid(format!(
                "the stacking {stacking} of plot \"{}\" is not overlay, lanes or channels",
                title.unwrap_or("?")
            )))
        }
        _ => Ok(()),
    }
}

/// Refuses two views of one id, and an id so large that those handed out after
/// it could overflow.
pub(super) fn views(views: &[View]) -> Checked {
    if let Some(view) = views.iter().find(|view| view.id.0 > MAX_VIEW_ID) {
        return Err(WorkspaceFileError::Invalid(format!(
            "the id {} of view \"{}\" is out of range",
            view.id.0, view.title
        )));
    }
    unique(views.iter().map(|view| view.id.0), |id| {
        format!("view id {id} appears twice")
    })
}

/// Refuses two recordings of one name.
pub(super) fn sources(sources: &[SavedSource]) -> Checked {
    unique(sources.iter().map(|source| source.name.as_str()), |name| {
        format!("source name \"{name}\" appears twice")
    })
}

/// Refuses two entries for one channel, and a trace no palette would reach.
pub(super) fn channels(channels: &[SavedChannel]) -> Checked {
    unique(channels.iter().map(|channel| &channel.id), |id| {
        format!("channel \"{id}\" appears twice")
    })?;
    match channels.iter().find(|channel| channel.trace > MAX_TRACE) {
        Some(channel) => Err(WorkspaceFileError::Invalid(format!(
            "trace {} of \"{}\" is out of range",
            channel.trace, channel.id
        ))),
        None => Ok(()),
    }
}

/// Refuses the first of `items` that was there before, with `why` saying which.
fn unique<T: Copy + Eq + Hash>(
    mut items: impl Iterator<Item = T>,
    why: impl FnOnce(T) -> String,
) -> Checked {
    let mut seen = HashSet::new();
    match items.find(|item| !seen.insert(*item)) {
        Some(twice) => Err(WorkspaceFileError::Invalid(why(twice))),
        None => Ok(()),
    }
}

/// Cleans one view read from a file: a channel listed twice in it is held
/// once, a manual range that is not valid is refused naming where it is,
/// ranges of channels it does not show are dropped, and a camera is put back
/// within its limits.
pub(super) fn clean(view: &mut View) -> Result<(), WorkspaceFileError> {
    if let Some(channels) = view.kind.channels_mut() {
        let mut seen = HashSet::new();
        channels.retain(|id| seen.insert(id.clone()));
    }
    let refuse = |what: String, view: &View| {
        WorkspaceFileError::Invalid(format!(
            "the value range of {what} \"{}\" needs finite bounds with low below high",
            view.title
        ))
    };
    if let Some(id) = view.kind.invalid_range() {
        let what = format!("channel \"{id}\" in");
        return Err(refuse(what, view));
    }
    if view.kind.has_invalid_plot_range() {
        return Err(refuse("plot".to_owned(), view));
    }
    if view.kind.has_backwards_time() {
        return Err(WorkspaceFileError::Invalid(format!(
            "the own time range of plot \"{}\" runs backwards",
            view.title
        )));
    }
    if view.kind.has_hostile_highlight() {
        return Err(WorkspaceFileError::Invalid(format!(
            "a highlight of plot \"{}\" names more than 64 states or a label over 128 bytes",
            view.title
        )));
    }
    if let Some(plot) = view.kind.plot_mut() {
        plot.drop_foreign_ranges();
    }
    view.kind.keep_camera();
    Ok(())
}
