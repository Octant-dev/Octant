//! # Naming
//!
//! One rule that turns the header texts of a source into channel-id segments
//! and labels, for a file and for a live source alike, so that a session
//! exported or recorded and opened again is named as it was.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/naming.rs` | Core | Arturo de los Rios | 2026-11-28 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Named`] | struct | a header's id segment and its label |
//! | [`names`] | fn | the segments and labels of a list of header texts, the segments unique |
//! | `name_and_unit` | fn | the name and the unit in a header such as `pressure [bar]` |
//! | [`MAX_NAME_LEN`] | const | the longest segment and label, in characters: 64 |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`crate::csv`] (the channels of a file, and the file's source name), [`crate::csv::exporting`] (whether a label reads back as its segment), [`crate::ingest::LineDecoder`] (the channels of a live header), [`crate::ingest::device`] (a device's channel ids, which [`crate::ingest::binary_decoder`] uses through it) |
//!
//! ## Design
//!
//! - **Segment.** Letters and digits (ASCII), `_`, `-` and `.` are kept and
//!   lowercased; any other character becomes `_`; runs of `_` collapse to one
//!   and the ends lose theirs. A segment that is empty, or only dots, is
//!   `column`. The segment is cut to [`MAX_NAME_LEN`] characters.
//! - **Unique.** A segment already taken by an earlier header gets `_2`, then
//!   `_3`, and so on, the first that is free: a suffix never makes an id that
//!   already exists, whatever the order of the headers. The base is cut so
//!   that the suffixed segment is still within [`MAX_NAME_LEN`].
//! - **Label.** The header text, trimmed and cut to [`MAX_NAME_LEN`]
//!   characters; it keeps its case, spaces and non-ASCII letters.
//! - **Stable.** The rule applied to a segment it made gives that segment
//!   back (a property test says so).
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::collections::{HashMap, HashSet};

/// The longest channel-id segment and label, in characters.
pub const MAX_NAME_LEN: usize = 64;

/// What a header text becomes: where it sits in a channel id, and what a
/// person reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// The channel-id segment: valid, at most [`MAX_NAME_LEN`] characters,
    /// and unique among the list it came from.
    pub segment: String,
    /// The header text, trimmed and cut to [`MAX_NAME_LEN`] characters.
    pub label: String,
}

/// Names each header text of `headers` (a name already split from its unit),
/// in order; see the [module documentation](self).
///
/// # Examples
///
/// ```
/// use octant_origin::naming::names;
///
/// let named = names(["Temp Sensor", "a", "a", "a"]);
/// let segments: Vec<_> = named.iter().map(|n| n.segment.as_str()).collect();
/// assert_eq!(segments, ["temp_sensor", "a", "a_2", "a_3"]);
/// assert_eq!(named[0].label, "Temp Sensor");
/// ```
#[must_use]
pub fn names<S: AsRef<str>>(headers: impl IntoIterator<Item = S>) -> Vec<Named> {
    let mut taken = Taken::default();
    headers
        .into_iter()
        .map(|header| {
            let header = header.as_ref();
            let base = segment(header);
            Named {
                segment: taken.unique(&base),
                label: header.trim().chars().take(MAX_NAME_LEN).collect(),
            }
        })
        .collect()
}

/// Returns `text` as a valid segment, not yet made unique: lowercased, other
/// characters `_`, runs collapsed and trimmed, `column` for nothing, cut to
/// [`MAX_NAME_LEN`] characters.
pub(crate) fn segment(text: &str) -> String {
    let mut out = String::new();
    let mut pending_gap = false;
    for character in text.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '.') {
            if pending_gap && !out.is_empty() {
                out.push('_');
            }
            pending_gap = false;
            out.push(character.to_ascii_lowercase());
        } else {
            pending_gap = true;
        }
    }
    if out.is_empty() || out.chars().all(|character| character == '.') {
        return "column".to_owned();
    }
    cut(&out, MAX_NAME_LEN)
}

/// Returns the first `max` characters of `text`, without a trailing `_` (a
/// cut can land just after one).
fn cut(text: &str, max: usize) -> String {
    let cut: String = text.chars().take(max).collect();
    cut.trim_end_matches('_').to_owned()
}

/// The segments given so far, and for each repeated base the next suffix to
/// try.
#[derive(Default)]
struct Taken {
    /// Every segment given.
    segments: HashSet<String>,
    /// For a base seen more than once, the number to try next: every number
    /// from 2 below it already makes a segment in `segments`.
    next: HashMap<String, u64>,
}

impl Taken {
    /// Returns `base`, or `base_2`, `base_3`, ..., the first not yet given,
    /// and records it. A suffixed segment is still within [`MAX_NAME_LEN`].
    /// Each base resumes at its own next number, so `n` equal headers cost
    /// `O(n)`, not `O(n²)`; the result is the same, since given segments are
    /// never taken back.
    fn unique(&mut self, base: &str) -> String {
        if self.segments.insert(base.to_owned()) {
            return base.to_owned();
        }
        let next = self.next.entry(base.to_owned()).or_insert(2);
        loop {
            let number = *next;
            *next += 1;
            let suffix = format!("_{number}");
            let room = MAX_NAME_LEN.saturating_sub(suffix.chars().count());
            let candidate = format!("{}{suffix}", cut(base, room));
            if self.segments.insert(candidate.clone()) {
                return candidate;
            }
        }
    }
}

/// Splits a header into a name and an optional unit: `pressure [bar]` →
/// (`pressure`, `bar`).
pub(crate) fn name_and_unit(header: &str) -> (&str, Option<&str>) {
    for (open, close) in [('[', ']'), ('(', ')')] {
        if let Some(stripped) = header.strip_suffix(close) {
            if let Some(position) = stripped.rfind(open) {
                let unit = stripped[position + 1..].trim();
                let name = stripped[..position].trim();
                if !unit.is_empty() && !name.is_empty() {
                    return (name, Some(unit));
                }
            }
        }
    }
    (header, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChannelId;
    use proptest::prelude::*;

    fn segments(headers: &[&str]) -> Vec<String> {
        names(headers).into_iter().map(|n| n.segment).collect()
    }

    #[test]
    fn a_header_becomes_a_lowercase_segment_and_keeps_its_label() {
        let named = names(["Temp Sensor", "  Speed (x) "]);
        assert_eq!(named[0].segment, "temp_sensor");
        assert_eq!(named[0].label, "Temp Sensor");
        assert_eq!(named[1].segment, "speed_x");
        assert_eq!(named[1].label, "Speed (x)");
    }

    #[test]
    fn odd_headers_collapse_trim_and_fall_back_to_column() {
        assert_eq!(
            segments(&["__x__", "...", "", "???", "a  b", "µ", "温度", "a-b.c"]),
            ["x", "column", "column_2", "column_3", "a_b", "column_4", "column_5", "a-b.c"]
        );
    }

    #[test]
    fn a_repeat_never_makes_an_id_that_exists() {
        assert_eq!(segments(&["a", "a_2", "a"]), ["a", "a_2", "a_3"]);
        assert_eq!(segments(&["a_2", "a", "a"]), ["a_2", "a", "a_3"]);
        assert_eq!(segments(&["A", "a", "A"]), ["a", "a_2", "a_3"]);
    }

    #[test]
    fn a_long_name_is_cut_and_its_suffix_stays_within_the_limit() {
        let long = "n".repeat(70);
        let named = names([long.as_str(), long.as_str()]);
        assert_eq!(named[0].segment, "n".repeat(MAX_NAME_LEN));
        assert_eq!(
            named[1].segment,
            format!("{}_2", "n".repeat(MAX_NAME_LEN - 2))
        );
        assert_eq!(named[0].label.chars().count(), MAX_NAME_LEN);
    }

    #[test]
    fn many_equal_headers_are_numbered_in_order() {
        let headers = vec!["a"; 100_000];
        let named = segments(&headers);
        assert_eq!(named[0], "a");
        assert_eq!(named[1], "a_2");
        assert_eq!(named[99_999], "a_100000");
        assert!(named
            .iter()
            .enumerate()
            .skip(1)
            .all(|(index, segment)| *segment == format!("a_{}", index + 1)));
    }

    proptest! {
        #[test]
        fn segments_are_valid_unique_and_stable(
            headers in proptest::collection::vec(".{0,80}", 0..12),
        ) {
            let named = names(&headers);
            prop_assert_eq!(named.len(), headers.len());
            let mut seen = HashSet::new();
            for item in &named {
                prop_assert!(ChannelId::parse(&item.segment).is_ok(), "{:?}", item.segment);
                prop_assert!(item.segment.chars().count() <= MAX_NAME_LEN);
                prop_assert!(seen.insert(item.segment.clone()), "repeat {:?}", item.segment);
                let again = names([item.segment.as_str()]);
                prop_assert_eq!(&again[0].segment, &item.segment, "not stable");
            }
        }
    }
}
