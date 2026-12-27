//! # Channel Names
//!
//! What a view calls the channels it shows: each by its label, and by its
//! label and its source where two of them have one label, as the same channel
//! of two runs has.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/names.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Names`] | struct | the labels among some channels: [`Names::name`] of one of them, [`Names::is_twin`] |
//! | [`AppState::names_among`] | fn | the names among the channels of a list that are open |
//! | [`AppState::name_of`] | fn | the name of a channel, or its id while it is not open |
//! | [`with_source`], [`SOURCE_MARK`] | fn, const | a label and the source it is of |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState::channel`]; [`Channel`] |
//! | Used by | the legends, the measurement table, the menus and the Selection panel of the views; the cards; the table's header |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::AppState;
use octant_origin::{Channel, ChannelId};
use std::collections::HashMap;

/// What stands between a label and its source.
pub(crate) const SOURCE_MARK: &str = " \u{b7} ";

/// Returns `label` with the `source` it is of after it.
pub(crate) fn with_source(label: &str, source: &str) -> String {
    format!("{label}{SOURCE_MARK}{source}")
}

/// The labels among some channels, and how many of them have each.
#[derive(Default)]
pub(crate) struct Names<'a>(HashMap<&'a str, usize>);

impl<'a> FromIterator<&'a Channel> for Names<'a> {
    fn from_iter<T: IntoIterator<Item = &'a Channel>>(channels: T) -> Self {
        let mut names = Self::default();
        for channel in channels {
            *names.0.entry(channel.label()).or_default() += 1;
        }
        names
    }
}

impl Names<'_> {
    /// Returns whether another of the channels has the label of `channel`,
    /// which is one of them.
    pub(crate) fn is_twin(&self, channel: &Channel) -> bool {
        self.0.get(channel.label()).is_some_and(|count| *count > 1)
    }

    /// Returns what `channel` is called among them.
    pub(crate) fn name(&self, channel: &Channel) -> String {
        if self.is_twin(channel) {
            with_source(channel.label(), channel.id().source())
        } else {
            channel.label().to_owned()
        }
    }
}

impl AppState {
    /// Returns the names among those of the channels `ids` that are open.
    pub(crate) fn names_among<'a>(
        &'a self,
        ids: impl IntoIterator<Item = &'a ChannelId>,
    ) -> Names<'a> {
        ids.into_iter().filter_map(|id| self.channel(id)).collect()
    }

    /// Returns what the channel `id` is called among `names`: its id while it
    /// is not open.
    pub(crate) fn name_of(&self, id: &ChannelId, names: &Names<'_>) -> String {
        self.channel(id)
            .map_or_else(|| id.as_str().to_owned(), |channel| names.name(channel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state::testing::open;

    #[test]
    fn channels_of_one_label_have_their_source_in_their_name() {
        let mut state = AppState::default();
        open(&mut state, 1, "a", "time_s,x,y\n0,1,2\n");
        open(&mut state, 2, "b", "time_s,x\n0,1\n");
        let ids = ["a/x", "a/y", "b/x", "c/x"].map(|id| ChannelId::parse(id).unwrap());
        let called = |among: &[ChannelId]| {
            let names = state.names_among(among);
            among
                .iter()
                .map(|id| state.name_of(id, &names))
                .collect::<Vec<_>>()
        };
        assert_eq!(called(&ids), ["x \u{b7} a", "y", "x \u{b7} b", "c/x"]);
        assert_eq!(called(&ids[..2]), ["x", "y"], "b/x is not among them");
    }
}
