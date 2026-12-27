//! # Run
//!
//! What a run of a source is, apart from its data: a [`RunId`] that names it,
//! the [`RunInfo`] known when acquisition began, and the [`Event`]s marked on
//! its timeline. The types are plain values with the rules a file (a recording
//! or a run file) must keep: a label is 1 to 128 characters and not blank, a
//! note is at most 4 096, and a span ends no earlier than it starts. Ids come
//! from `std` only: no dependency is needed to make a UUID.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/run.rs` | Core | Arturo de los Rios | 2026-12-04 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RunId`] | struct | 128 bits shown as a lowercase UUID v4; [`RunId::new`], [`RunId::parse`] and `Display` round-trip |
//! | [`EventId`] | struct | a `u64` from the same generator, unique within a run; shown as 16 hex digits |
//! | [`Event`] | struct | an id, a time, an optional end, a label and an optional note; [`Event::new`] makes one with a new id, [`Event::validate`] checks the rules |
//! | [`RunInfo`] | struct | what the recording's `Run` frame holds: the id, the operator, a copy of the device file and the samples held before Record |
//! | [`InvalidRunId`], [`InvalidEvent`] | enum | why a text is not a run id, or a value is not an event |
//! | [`MAX_LABEL_CHARS`], [`MAX_NOTE_CHARS`], [`MAX_DEVICE_TEXT`] | const | the limits above |
//!
//! ## Design
//!
//! - **One generator.** Two `RandomState` hashers (their keys are seeded by the
//!   operating system) hash the wall time and a process-wide counter; the two
//!   64-bit results are the 128 bits. The counter keeps two calls in the same
//!   nanosecond apart; the keys keep two processes apart. The version (4) and
//!   the variant (RFC 4122) bits are then set, so the text is a valid UUID v4.
//! - **Validation is a method, not a constructor rule.** A file is untrusted
//!   input, and the reader builds an [`Event`] from fields; it calls
//!   [`Event::validate`] on what it read.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::Timestamp`]; `std` only |
//! | Used by | [`crate::ingest::recording`] (the `Run` and `Event` frames), [`crate::ingest::recorder`] (marks) and the app's runs |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::Timestamp;
use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// The most characters an event's label has.
pub const MAX_LABEL_CHARS: usize = 128;

/// The most characters an event's note has.
pub const MAX_NOTE_CHARS: usize = 4_096;

/// The most bytes of a device file's text a run keeps.
pub const MAX_DEVICE_TEXT: usize = 1024 * 1024;

/// Makes the ids of a process distinct.
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns 128 random bits: see the module's design note.
fn random_u128() -> u128 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let half = |salt: u64| {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u128(nanos);
        hasher.write_u64(count);
        hasher.write_u64(salt);
        hasher.finish()
    };
    (u128::from(half(1)) << 64) | u128::from(half(2))
}

/// The id of a run: 128 bits, shown as a UUID v4.
///
/// # Examples
///
/// ```
/// use octant_origin::run::RunId;
///
/// let id = RunId::new();
/// assert_eq!(RunId::parse(&id.to_string()), Ok(id));
/// assert_eq!(id.to_string().len(), 36);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RunId(u128);

/// A text that is not a run id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidRunId {
    /// Not `8-4-4-4-12` lowercase hexadecimal digits.
    Shape,
    /// The version digit is not 4, or the variant bits are not `10`.
    NotVersion4,
}

impl fmt::Display for InvalidRunId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape => write!(formatter, "a run id is 8-4-4-4-12 lowercase hex digits"),
            Self::NotVersion4 => write!(formatter, "a run id is a version 4 UUID"),
        }
    }
}

impl std::error::Error for InvalidRunId {}

impl RunId {
    /// Makes a new id.
    #[must_use]
    pub fn new() -> Self {
        Self::from_bits(random_u128())
    }

    /// Makes an id of `bits` with the version and variant bits set.
    fn from_bits(bits: u128) -> Self {
        let versioned = (bits & !(0xF_u128 << 76)) | (0x4_u128 << 76);
        Self((versioned & !(0x3_u128 << 62)) | (0x2_u128 << 62))
    }

    /// Makes an id from its 16 bytes, or says they are not a version 4 UUID.
    ///
    /// # Errors
    ///
    /// [`InvalidRunId::NotVersion4`] when the version or variant bits differ.
    pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, InvalidRunId> {
        let bits = u128::from_be_bytes(bytes);
        if Self::from_bits(bits).0 == bits {
            Ok(Self(bits))
        } else {
            Err(InvalidRunId::NotVersion4)
        }
    }

    /// Returns the id's 16 bytes.
    #[must_use]
    pub fn to_bytes(self) -> [u8; 16] {
        self.0.to_be_bytes()
    }

    /// Reads the text of an id: `8-4-4-4-12` lowercase hex digits of a
    /// version 4 UUID.
    ///
    /// # Errors
    ///
    /// [`InvalidRunId::Shape`] for any other text, [`InvalidRunId::NotVersion4`]
    /// for a well-formed UUID of another version or variant.
    pub fn parse(text: &str) -> Result<Self, InvalidRunId> {
        let bytes = text.as_bytes();
        if bytes.len() != 36 {
            return Err(InvalidRunId::Shape);
        }
        let mut bits = 0_u128;
        for (position, byte) in bytes.iter().enumerate() {
            if matches!(position, 8 | 13 | 18 | 23) {
                if *byte != b'-' {
                    return Err(InvalidRunId::Shape);
                }
                continue;
            }
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                _ => return Err(InvalidRunId::Shape),
            };
            bits = (bits << 4) | u128::from(digit);
        }
        Self::from_bytes(bits.to_be_bytes())
    }

    /// Returns the first eight hex digits, as the app shows an id.
    #[must_use]
    pub fn short(self) -> String {
        self.to_string()[..8].to_owned()
    }
}

impl Default for RunId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, byte) in self.0.to_be_bytes().iter().enumerate() {
            if matches!(position, 4 | 6 | 8 | 10) {
                write!(formatter, "-")?;
            }
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// The id of an event: unique within a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventId(u64);

impl EventId {
    /// Makes a new id.
    #[must_use]
    pub fn new() -> Self {
        let bytes = random_u128().to_be_bytes();
        let mut half = [0_u8; 8];
        half.copy_from_slice(&bytes[..8]);
        Self(u64::from_be_bytes(half))
    }

    /// Makes an id from its number.
    #[must_use]
    pub const fn from_u64(number: u64) -> Self {
        Self(number)
    }

    /// Returns the id's number.
    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// Reads the text of an id: 16 hexadecimal digits.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() != 16 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        u64::from_str_radix(text, 16).ok().map(Self)
    }
}

impl Default for EventId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:016x}", self.0)
    }
}

/// Why a value is not an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidEvent {
    /// The end is before the start.
    EndBeforeStart,
    /// The label is empty or only blanks.
    BlankLabel,
    /// The label has more than [`MAX_LABEL_CHARS`] characters.
    LabelTooLong,
    /// The note has more than [`MAX_NOTE_CHARS`] characters.
    NoteTooLong,
}

impl fmt::Display for InvalidEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EndBeforeStart => write!(formatter, "an event ends before it starts"),
            Self::BlankLabel => write!(formatter, "an event's label is blank"),
            Self::LabelTooLong => write!(
                formatter,
                "an event's label is at most {MAX_LABEL_CHARS} characters"
            ),
            Self::NoteTooLong => write!(
                formatter,
                "an event's note is at most {MAX_NOTE_CHARS} characters"
            ),
        }
    }
}

impl std::error::Error for InvalidEvent {}

/// A mark on a run's timeline: a moment, or a span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// The event's id, unique within its run.
    pub id: EventId,
    /// When it happens (or starts).
    pub at: Timestamp,
    /// When a span ends; `None` for a moment. Never before `at`.
    pub end: Option<Timestamp>,
    /// What a person reads: 1 to [`MAX_LABEL_CHARS`] characters, not blank.
    pub label: String,
    /// What a person wrote about it, at most [`MAX_NOTE_CHARS`] characters.
    pub note: Option<String>,
}

impl Event {
    /// Makes a moment at `at` with a new id and no note.
    ///
    /// # Errors
    ///
    /// The reason the label is not one.
    pub fn new(at: Timestamp, label: impl Into<String>) -> Result<Self, InvalidEvent> {
        let event = Self {
            id: EventId::new(),
            at,
            end: None,
            label: label.into(),
            note: None,
        };
        event.validate()?;
        Ok(event)
    }

    /// Checks the rules of an event.
    ///
    /// # Errors
    ///
    /// The first rule the event breaks.
    pub fn validate(&self) -> Result<(), InvalidEvent> {
        if self.end.is_some_and(|end| end < self.at) {
            return Err(InvalidEvent::EndBeforeStart);
        }
        if self.label.trim().is_empty() {
            return Err(InvalidEvent::BlankLabel);
        }
        if self.label.chars().count() > MAX_LABEL_CHARS {
            return Err(InvalidEvent::LabelTooLong);
        }
        if self
            .note
            .as_ref()
            .is_some_and(|note| note.chars().count() > MAX_NOTE_CHARS)
        {
            return Err(InvalidEvent::NoteTooLong);
        }
        Ok(())
    }
}

/// What is known when a run begins, as a recording's `Run` frame holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunInfo {
    /// The run's id.
    pub run_id: RunId,
    /// Who ran it; may be empty.
    pub operator: String,
    /// The device file in use: its file name and its text (at most
    /// [`MAX_DEVICE_TEXT`] bytes), as they were when the connection was made.
    pub device: Option<(String, String)>,
    /// The samples the connection had decoded before Record was pressed.
    pub before_record: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ten_thousand_new_ids_are_distinct_version_4_and_rfc_variant() {
        let mut seen = HashSet::new();
        for _ in 0..10_000 {
            let id = RunId::new();
            let text = id.to_string();
            assert_eq!(text.as_bytes()[14], b'4', "version in {text}");
            assert!(
                matches!(text.as_bytes()[19], b'8' | b'9' | b'a' | b'b'),
                "variant in {text}"
            );
            assert!(seen.insert(id), "{text} came twice");
        }
        let events: HashSet<EventId> = (0..10_000).map(|_| EventId::new()).collect();
        assert_eq!(events.len(), 10_000);
    }

    #[test]
    fn an_id_round_trips_through_its_text_and_bytes() {
        let id = RunId::new();
        assert_eq!(RunId::parse(&id.to_string()), Ok(id));
        assert_eq!(RunId::from_bytes(id.to_bytes()), Ok(id));
        let event = EventId::new();
        assert_eq!(EventId::parse(&event.to_string()), Some(event));
        assert_eq!(id.short(), id.to_string()[..8]);
    }

    #[test]
    fn a_text_that_is_not_a_version_4_uuid_is_refused() {
        let good = "123e4567-e89b-42d3-a456-426614174000";
        assert!(RunId::parse(good).is_ok());
        assert_eq!(
            RunId::parse("123e4567-e89b-12d3-a456-426614174000"),
            Err(InvalidRunId::NotVersion4),
            "version 1"
        );
        assert_eq!(
            RunId::parse("123e4567-e89b-42d3-c456-426614174000"),
            Err(InvalidRunId::NotVersion4),
            "variant 11"
        );
        for bad in [
            "",
            "123e4567e89b42d3a456426614174000",
            "123E4567-E89B-42D3-A456-426614174000",
            "123e4567-e89b-42d3-a456-42661417400g",
            "123e4567-e89b-42d3-a456-4266141740000",
            "123e4567_e89b_42d3_a456_426614174000",
        ] {
            assert_eq!(RunId::parse(bad), Err(InvalidRunId::Shape), "{bad:?}");
        }
    }

    #[test]
    fn an_event_keeps_the_rules_of_its_fields() {
        let at = Timestamp::from_nanos(10);
        let event = |label: &str| Event {
            id: EventId::from_u64(1),
            at,
            end: None,
            label: label.to_owned(),
            note: None,
        };
        assert_eq!(event("ok").validate(), Ok(()));
        assert_eq!(event("").validate(), Err(InvalidEvent::BlankLabel));
        assert_eq!(event(" \t").validate(), Err(InvalidEvent::BlankLabel));
        assert_eq!(event(&"é".repeat(128)).validate(), Ok(()));
        assert_eq!(
            event(&"é".repeat(129)).validate(),
            Err(InvalidEvent::LabelTooLong)
        );
        let mut span = event("span");
        span.end = Some(Timestamp::from_nanos(9));
        assert_eq!(span.validate(), Err(InvalidEvent::EndBeforeStart));
        span.end = Some(at);
        assert_eq!(span.validate(), Ok(()), "an empty span is allowed");
        let mut noted = event("noted");
        noted.note = Some("n".repeat(4_096));
        assert_eq!(noted.validate(), Ok(()));
        noted.note = Some("n".repeat(4_097));
        assert_eq!(noted.validate(), Err(InvalidEvent::NoteTooLong));
        assert!(Event::new(at, "").is_err());
        assert_eq!(Event::new(at, "mark").unwrap().at, at);
    }
}
