//! # The Fields of a Payload
//!
//! The numbers, times, strings, optional values and lists that payloads are
//! made of: each way to append one next to the way to take it back.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/payload.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `put`, `put_time`, `put_count`, `put_str`, `put_optional` | fn | append a field to a payload |
//! | `Payload` | struct | what is left to read, one method a field |
//! | `whole` | fn | a payload read to its last byte |
//! | `Taken` | type | a field, or that the frame makes no sense |
//!
//! ## Design
//!
//! A payload is untrusted: a length is compared with what is there before anything
//! is taken, and nothing is allocated for a count, so a hostile one costs no
//! memory.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`] |
//! | Used by | `frames.rs`, `writer.rs`, `reader.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::ProblemKind;
use crate::Timestamp;

/// What is read from a payload, or that the frame makes no sense.
pub(super) type Taken<T> = Result<T, ProblemKind>;

/// Appends the bytes of a number.
pub(super) fn put<const N: usize>(payload: &mut Vec<u8>, bytes: [u8; N]) {
    payload.extend_from_slice(&bytes);
}

/// Appends a time.
pub(super) fn put_time(payload: &mut Vec<u8>, time: Timestamp) {
    put(payload, time.as_nanos().to_le_bytes());
}

/// Appends how many of something follow, or an index.
pub(super) fn put_count(payload: &mut Vec<u8>, count: usize) {
    // More than fit are more than a frame holds, which the frame's own limit
    // refuses; saturated, the count cannot wrap into a small one.
    put(
        payload,
        u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes(),
    );
}

/// Appends a string: its length and its bytes.
pub(super) fn put_str(payload: &mut Vec<u8>, text: &str) {
    put_count(payload, text.len());
    payload.extend_from_slice(text.as_bytes());
}

/// Appends a byte that says whether there is a `value`, and then the value by
/// `put` if there is.
pub(super) fn put_optional<T>(
    payload: &mut Vec<u8>,
    value: Option<T>,
    put: impl FnOnce(&mut Vec<u8>, T),
) {
    payload.push(u8::from(value.is_some()));
    if let Some(value) = value {
        put(payload, value);
    }
}

/// What is left to read of a frame's payload.
pub(super) struct Payload<'a>(&'a [u8]);

/// Reads the whole of `payload` with `take`: bytes left over make no sense.
pub(super) fn whole<'a, T>(
    payload: &'a [u8],
    take: impl FnOnce(&mut Payload<'a>) -> Taken<T>,
) -> Taken<T> {
    let mut payload = Payload(payload);
    let taken = take(&mut payload)?;
    if payload.0.is_empty() {
        Ok(taken)
    } else {
        Err(ProblemKind::Malformed)
    }
}

impl<'a> Payload<'a> {
    /// Takes the next `count` bytes.
    pub(super) fn bytes(&mut self, count: usize) -> Taken<&'a [u8]> {
        let (taken, rest) = self
            .0
            .split_at_checked(count)
            .ok_or(ProblemKind::Malformed)?;
        self.0 = rest;
        Ok(taken)
    }

    /// Takes the next `N` bytes.
    pub(super) fn array<const N: usize>(&mut self) -> Taken<[u8; N]> {
        let (taken, rest) = self.0.split_first_chunk().ok_or(ProblemKind::Malformed)?;
        self.0 = rest;
        Ok(*taken)
    }

    /// Takes a `u8`.
    pub(super) fn u8(&mut self) -> Taken<u8> {
        self.array().map(u8::from_le_bytes)
    }

    /// Takes a `u16`.
    pub(super) fn u16(&mut self) -> Taken<u16> {
        self.array().map(u16::from_le_bytes)
    }

    /// Takes a `u64`.
    pub(super) fn u64(&mut self) -> Taken<u64> {
        self.array().map(u64::from_le_bytes)
    }

    /// Takes an `f64`.
    pub(super) fn f64(&mut self) -> Taken<f64> {
        self.array().map(f64::from_le_bytes)
    }

    /// Takes a time.
    pub(super) fn time(&mut self) -> Taken<Timestamp> {
        let nanos = self.array().map(i64::from_le_bytes)?;
        Ok(Timestamp::from_nanos(nanos))
    }

    /// Takes a count or an index.
    pub(super) fn count(&mut self) -> Taken<usize> {
        let count = self.array().map(u32::from_le_bytes)?;
        usize::try_from(count).map_err(|_| ProblemKind::Malformed)
    }

    /// Takes a string, which must be UTF-8.
    pub(super) fn string(&mut self) -> Taken<String> {
        let length = self.count()?;
        let bytes = self.bytes(length)?.to_vec();
        String::from_utf8(bytes).map_err(|_| ProblemKind::Malformed)
    }

    /// Takes the byte that says whether there is a value, and then the value
    /// by `take` if there is.
    pub(super) fn optional<T>(
        &mut self,
        take: impl FnOnce(&mut Self) -> Taken<T>,
    ) -> Taken<Option<T>> {
        match self.u8()? {
            0 => Ok(None),
            1 => take(self).map(Some),
            _ => Err(ProblemKind::Malformed),
        }
    }

    /// Takes `count` values, each by `take`. Nothing is allocated for a count
    /// whose values are not there.
    pub(super) fn list<T>(
        &mut self,
        count: usize,
        mut take: impl FnMut(&mut Self) -> Taken<T>,
    ) -> Taken<Vec<T>> {
        (0..count).map(|_| take(self)).collect()
    }
}
