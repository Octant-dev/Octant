//! # State Levels
//!
//! Which states of an on/off or state channel are to be told of, and how severe
//! each is, as the user set them in the workspace; and what a state is called.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/state_levels.rs` | State | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`StateLevels`] | struct | the level of each state that has one, by its name |
//! | [`StateLevels::by_code`] | fn | the levels as a channel numbers its states |
//! | [`names`], [`name_of`] | fn | what the states of a channel are called, in the order of their codes; the one with a code |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::Channel`], [`LimitLevel`] |
//! | Used by | [`super::AppState`] (`SetStateLevel`, `levels_of`), [`super::alerts`], the Selection panel, the list of alerts, the workspace file |
//!
//! ## Design
//!
//! **By name, not by code.** A CSV file numbers its states in the order they
//! come, so the same state may have another code in the next recording.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::{Channel, LimitLevel, ValueType};
use std::collections::BTreeMap;

/// What the states of an on/off channel are called, by their codes.
const ON_OFF: [&str; 2] = ["false", "true"];

/// The level of each state of a channel that has one, by the state's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct StateLevels(BTreeMap<String, LimitLevel>);

impl StateLevels {
    /// Returns the level of the state called `state`; normal when it has none.
    pub(crate) fn get(&self, state: &str) -> LimitLevel {
        self.0.get(state).copied().unwrap_or_default()
    }

    /// Gives the state called `state` the level `level`; normal takes it away.
    pub(crate) fn set(&mut self, state: &str, level: LimitLevel) {
        if level == LimitLevel::Normal {
            self.0.remove(state);
        } else {
            self.0.insert(state.to_owned(), level);
        }
    }

    /// Returns whether no state has a level.
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the states with the level `level`, by name.
    pub(crate) fn at(&self, level: LimitLevel) -> impl Iterator<Item = &str> {
        let states = self.0.iter().filter(move |(_, own)| **own == level);
        states.map(|(state, _)| state.as_str())
    }

    /// Returns the levels of the states of `channel` by their codes, up to the
    /// last one that has a level: none when no state of it has.
    pub(crate) fn by_code(&self, channel: &Channel) -> Vec<LimitLevel> {
        let levels = names(channel).map(|name| self.get(name));
        let mut levels: Vec<LimitLevel> = levels.collect();
        let last = levels
            .iter()
            .rposition(|level| *level != LimitLevel::Normal);
        levels.truncate(last.map_or(0, |last| last + 1));
        levels
    }
}

/// Returns what the states of `channel` are called, in the order of their
/// codes: `false` and `true` for an on/off channel, none for a channel that has
/// no states.
pub(crate) fn names(channel: &Channel) -> impl Iterator<Item = &str> {
    let on_off = channel.value_type() == ValueType::Boolean;
    let on_off = ON_OFF.into_iter().filter(move |_| on_off);
    let labels = channel.state_labels().unwrap_or_default();
    on_off.chain(labels.iter().map(String::as_str))
}

/// Returns what the state of `channel` with the code `code` is called; nothing
/// when it has no such state.
pub(crate) fn name_of(channel: &Channel, code: u32) -> &str {
    let code = usize::try_from(code).unwrap_or(usize::MAX);
    names(channel).nth(code).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::{ChannelId, Timestamp};

    /// A channel with the states `labels`.
    fn mode(labels: &[&str]) -> Channel {
        let id = ChannelId::parse("rig/mode").unwrap();
        let labels = labels.iter().map(ToString::to_string).collect();
        Channel::state(id, labels, [(Timestamp::from_nanos(0), 0)]).unwrap()
    }

    #[test]
    fn a_state_keeps_its_level_where_it_has_another_code() {
        let mut levels = StateLevels::default();
        levels.set("FAULT", LimitLevel::Alarm);
        let (normal, alarm) = (LimitLevel::Normal, LimitLevel::Alarm);
        let by_code = |labels: &[&str]| levels.by_code(&mode(labels));
        assert_eq!(by_code(&["OFF", "FAULT", "ON"]), [normal, alarm]);
        assert_eq!(by_code(&["FAULT", "OFF"]), [alarm]);
        assert!(by_code(&["OFF", "ON"]).is_empty());
        levels.set("FAULT", normal);
        assert!(levels.is_empty());
    }

    #[test]
    fn on_and_off_are_states_and_a_number_has_none() {
        let id = || ChannelId::parse("rig/on").unwrap();
        let at = Timestamp::from_nanos(0);
        let on_off = Channel::boolean(id(), [(at, true)]);
        assert_eq!(
            (name_of(&on_off, 0), name_of(&on_off, 1)),
            ("false", "true")
        );
        let number = Channel::float(id(), [(at, 1.0)]);
        assert_eq!((names(&number).count(), name_of(&number, 1)), (0, ""));
    }
}
