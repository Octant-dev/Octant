//! # Channel Identity
//!
//! Defines [`ChannelId`], the stable identity of a channel: a validated,
//! `/`-separated path such as `engine/turbine/rpm`.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel_id.rs` | Core | Arturo de los Rios | 2026-10-31 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ChannelId`] | struct | validated path; cheap to clone; ordered, hashable |
//! | [`ChannelId::parse`] | fn | validates a path; also available through `FromStr` |
//! | [`ChannelId::as_str`] | fn | the full path |
//! | [`ChannelId::segments`] | fn | the path's segments, root first |
//! | [`ChannelId::source`] | fn | the first segment: the source a channel belongs to |
//! | [`ChannelId::name`] | fn | the last segment |
//! | [`InvalidChannelId`] | enum | why a path was rejected |
//! | `TryFrom<String>`, `Into<String>` | trait impls | conversion from and to the path; with the `serde` feature, ids (de)serialize as their path and are validated on load |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std`; `serde` (optional feature) |
//! | Used by | [`crate::channel`] (every channel has one), [`crate::channel_set`] (lookup and uniqueness), [`crate::csv`] (derives one per column); in the app: the Sources panel and the plot lanes show it as hover text |
//!
//! ## Why a path
//!
//! Saved artifacts (such as workspaces) must find the same channel again after the data is reloaded. A path is
//! derived from the data itself, so reloading the same recording yields the
//! same ids, and saved files can reference channels directly. Its segments
//! also give the channel tree its structure. The trade-off: renaming a
//! channel changes its identity.
//!
//! ## Syntax
//!
//! ```text
//! path    = segment *( "/" segment )
//! segment = 1*( ALPHA / DIGIT / "_" / "-" / "." )
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

/// The separator between path segments.
const SEPARATOR: char = '/';

/// The stable identity of a channel: a validated `/`-separated path.
///
/// # Examples
///
/// ```
/// use octant_origin::ChannelId;
///
/// let id = ChannelId::parse("engine/turbine/rpm").unwrap();
/// assert_eq!(id.name(), "rpm");
/// assert_eq!(id.segments().collect::<Vec<_>>(), ["engine", "turbine", "rpm"]);
///
/// assert!(ChannelId::parse("engine//rpm").is_err());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "String", into = "String")
)]
pub struct ChannelId(Arc<str>);

impl ChannelId {
    /// Validates `path` and returns its id.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidChannelId`] when `path` is empty, has an empty segment
    /// (including a leading or trailing `/`), or contains a character outside
    /// `A–Z a–z 0–9 _ - .`.
    pub fn parse(path: &str) -> Result<Self, InvalidChannelId> {
        if path.is_empty() {
            return Err(InvalidChannelId::Empty);
        }
        for (index, segment) in path.split(SEPARATOR).enumerate() {
            if segment.is_empty() {
                return Err(InvalidChannelId::EmptySegment { index });
            }
            if let Some(character) = segment.chars().find(|&c| !is_segment_character(c)) {
                return Err(InvalidChannelId::InvalidCharacter { character });
            }
        }
        Ok(Self(Arc::from(path)))
    }

    /// Returns the full path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the path's segments, root first.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split(SEPARATOR)
    }

    /// Returns the first segment: the source a channel belongs to.
    #[must_use]
    pub fn source(&self) -> &str {
        self.0.split(SEPARATOR).next().unwrap_or(&self.0)
    }

    /// Returns the last segment.
    #[must_use]
    pub fn name(&self) -> &str {
        self.0.rsplit(SEPARATOR).next().unwrap_or(&self.0)
    }
}

/// Returns `true` for characters allowed inside a segment.
fn is_segment_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
}

impl fmt::Display for ChannelId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for ChannelId {
    type Error = InvalidChannelId;

    /// Validates `path`; see [`ChannelId::parse`].
    fn try_from(path: String) -> Result<Self, Self::Error> {
        Self::parse(&path)
    }
}

impl From<ChannelId> for String {
    fn from(id: ChannelId) -> Self {
        id.as_str().to_owned()
    }
}

impl FromStr for ChannelId {
    type Err = InvalidChannelId;

    fn from_str(path: &str) -> Result<Self, Self::Err> {
        Self::parse(path)
    }
}

/// Why a path is not a valid [`ChannelId`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvalidChannelId {
    /// The path is empty.
    Empty,
    /// The segment at `index` (0-based) is empty: a leading, trailing or
    /// doubled `/`.
    EmptySegment {
        /// Position of the empty segment.
        index: usize,
    },
    /// A segment contains a character outside `A–Z a–z 0–9 _ - .`.
    InvalidCharacter {
        /// The first offending character.
        character: char,
    },
}

impl fmt::Display for InvalidChannelId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("channel path is empty"),
            Self::EmptySegment { index } => {
                write!(formatter, "channel path segment {index} is empty")
            }
            Self::InvalidCharacter { character } => {
                write!(
                    formatter,
                    "channel path contains invalid character {character:?}"
                )
            }
        }
    }
}

impl std::error::Error for InvalidChannelId {}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_source_is_the_first_segment() {
        assert_eq!(
            ChannelId::parse("bench_run/mode").unwrap().source(),
            "bench_run"
        );
        assert_eq!(ChannelId::parse("a/b/c").unwrap().source(), "a");
        assert_eq!(ChannelId::parse("lonely").unwrap().source(), "lonely");
    }

    #[test]
    fn valid_paths_expose_their_segments_and_name() {
        let id = ChannelId::parse("signals/sample_signal").unwrap();
        assert_eq!(id.as_str(), "signals/sample_signal");
        assert_eq!(id.name(), "sample_signal");
        assert_eq!(id.segments().count(), 2);
        assert_eq!(ChannelId::parse("rpm").unwrap().name(), "rpm");
    }

    #[test]
    fn segment_characters_include_dot_dash_and_underscore() {
        assert!(ChannelId::parse("bus-a/v1.2/temp_c").is_ok());
    }

    #[test]
    fn malformed_paths_are_rejected_with_a_reason() {
        assert_eq!(ChannelId::parse(""), Err(InvalidChannelId::Empty));
        assert_eq!(
            ChannelId::parse("/engine"),
            Err(InvalidChannelId::EmptySegment { index: 0 })
        );
        assert_eq!(
            ChannelId::parse("engine//rpm"),
            Err(InvalidChannelId::EmptySegment { index: 1 })
        );
        assert_eq!(
            ChannelId::parse("engine/"),
            Err(InvalidChannelId::EmptySegment { index: 1 })
        );
        assert_eq!(
            ChannelId::parse("engine rpm"),
            Err(InvalidChannelId::InvalidCharacter { character: ' ' })
        );
        assert_eq!(
            ChannelId::parse("température"),
            Err(InvalidChannelId::InvalidCharacter { character: 'é' })
        );
    }

    #[test]
    fn errors_describe_the_problem() {
        assert_eq!(
            InvalidChannelId::EmptySegment { index: 1 }.to_string(),
            "channel path segment 1 is empty"
        );
    }

    #[test]
    fn from_str_and_display_round_trip() {
        let id: ChannelId = "a/b".parse().unwrap();
        assert_eq!(id.to_string(), "a/b");
    }

    #[cfg(feature = "serde")]
    #[test]
    fn ids_serialize_as_their_path_and_are_validated_on_load() {
        let id = ChannelId::parse("engine/rpm").unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"engine/rpm\"");
        assert_eq!(
            serde_json::from_str::<ChannelId>("\"engine/rpm\"").unwrap(),
            id
        );
        assert!(serde_json::from_str::<ChannelId>("\"engine//rpm\"").is_err());
    }

    proptest! {
        /// Any path built from valid segments parses, and printing it parses
        /// back to the same id.
        #[test]
        fn valid_paths_round_trip(segments in proptest::collection::vec("[A-Za-z0-9_.-]{1,8}", 1..6)) {
            let path = segments.join("/");
            let id = ChannelId::parse(&path).unwrap();
            prop_assert_eq!(id.as_str(), path.as_str());
            prop_assert_eq!(ChannelId::parse(&id.to_string()).unwrap(), id.clone());
            prop_assert_eq!(id.segments().count(), segments.len());
            prop_assert_eq!(id.name(), segments.last().unwrap().as_str());
        }
    }
}
