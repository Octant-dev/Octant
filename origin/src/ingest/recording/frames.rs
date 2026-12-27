//! # The Payload of Each Frame Kind
//!
//! One pair of functions a kind: `put_*` appends the payload, `take_*` takes it
//! back and refuses one that makes no sense by itself.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/recording/frames.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `put_source`, `put_run`, `put_event`, `put_layout`, `put_descriptions`, `put_relabel`, `put_samples`, `put_counters`, `put_loss` | fn | append the payload of a frame |
//! | `take_source`, `take_run`, `take_event`, `take_layout`, `take_descriptions`, `take_relabel`, `take_samples`, `take_counters`, `take_loss` | fn | take it back |
//! | `FrameSamples` | struct | the samples of a frame, read as they are stored |
//!
//! ## Design
//!
//! What a payload must be given what came before it (a layout, a run) is for the
//! reader and the writer to know; only the number of channels is passed in. The
//! frames whose payload is one time or nothing (`Connection`, `Quiet`, `End`) have
//! no function here.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `payload.rs`, `format.rs`; [`crate::run`], [`ChannelDescription`], [`is_valid_description`] |
//! | Used by | `writer.rs`, `reader.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::format::{
    CHANNEL_BOOLEAN, CHANNEL_NUMBER, CHANNEL_STATE, LIMIT_HIGH, LIMIT_LOW, MAX_FRAME_SAMPLES,
};
use super::payload::{put, put_count, put_optional, put_str, put_time, Payload, Taken};
use super::{ChannelInfo, Loss, ProblemKind, SourceInfo};
use crate::ingest::device::is_valid_description;
use crate::ingest::line_decoder::MAX_FIELDS;
use crate::run::{Event, EventId, RunId, RunInfo, MAX_DEVICE_TEXT};
use crate::{ChannelDescription, ChannelKind, Limits, Timestamp};

/// Appends the payload of a `Source` frame.
pub(super) fn put_source(payload: &mut Vec<u8>, source: &SourceInfo) {
    put_str(payload, &source.name);
    put_str(payload, &source.description);
    put_str(payload, &source.version);
    put_time(payload, source.started);
}

/// Takes the payload of a `Source` frame.
pub(super) fn take_source(payload: &mut Payload<'_>) -> Taken<SourceInfo> {
    Ok(SourceInfo {
        name: payload.string()?,
        description: payload.string()?,
        version: payload.string()?,
        started: payload.time()?,
    })
}

/// Appends the payload of a `Run` frame.
pub(super) fn put_run(payload: &mut Vec<u8>, run: &RunInfo) {
    put(payload, run.run_id.to_bytes());
    put_str(payload, &run.operator);
    put_optional(payload, run.device.as_ref(), |payload, (name, text)| {
        put_str(payload, name);
        put_str(payload, text);
    });
    put(payload, run.before_record.to_le_bytes());
}

/// Takes the payload of a `Run` frame.
pub(super) fn take_run(payload: &mut Payload<'_>) -> Taken<RunInfo> {
    let run = RunInfo {
        run_id: RunId::from_bytes(payload.array()?).map_err(|_| ProblemKind::Malformed)?,
        operator: payload.string()?,
        device: payload.optional(|payload| Ok((payload.string()?, payload.string()?)))?,
        before_record: payload.u64()?,
    };
    match &run.device {
        Some((_, text)) if text.len() > MAX_DEVICE_TEXT => Err(ProblemKind::Malformed),
        _ => Ok(run),
    }
}

/// Appends the payload of an `Event` frame.
pub(super) fn put_event(payload: &mut Vec<u8>, event: &Event) {
    put(payload, event.id.as_u64().to_le_bytes());
    put_time(payload, event.at);
    put_optional(payload, event.end, put_time);
    put_str(payload, &event.label);
    put_optional(payload, event.note.as_deref(), put_str);
}

/// Takes the payload of an `Event` frame, by the rules of an event.
pub(super) fn take_event(payload: &mut Payload<'_>) -> Taken<Event> {
    let event = Event {
        id: EventId::from_u64(payload.u64()?),
        at: payload.time()?,
        end: payload.optional(Payload::time)?,
        label: payload.string()?,
        note: payload.optional(Payload::string)?,
    };
    match event.validate() {
        Ok(()) => Ok(event),
        Err(_) => Err(ProblemKind::Malformed),
    }
}

/// Appends the payload of a `Layout` frame.
pub(super) fn put_layout(payload: &mut Vec<u8>, channels: &[ChannelInfo]) {
    put_count(payload, channels.len());
    for channel in channels {
        put_str(payload, &channel.segment);
        put_labels(payload, channel);
    }
}

/// Takes the payload of a `Layout` frame, of as many channels as a source may
/// have.
pub(super) fn take_layout(payload: &mut Payload<'_>) -> Taken<Vec<ChannelInfo>> {
    let count = payload.count()?;
    if count > MAX_FIELDS {
        return Err(ProblemKind::Malformed);
    }
    payload.list(count, |payload| {
        let segment = payload.string()?;
        let (label, unit) = take_labels(payload)?;
        Ok(ChannelInfo {
            segment,
            label,
            unit,
        })
    })
}

/// Appends the payload of a `Relabel` frame: the segments are not in it.
pub(super) fn put_relabel(payload: &mut Vec<u8>, channels: &[ChannelInfo]) {
    put_count(payload, channels.len());
    for channel in channels {
        put_labels(payload, channel);
    }
}

/// Takes the payload of a `Relabel` frame for `channels` channels: the label
/// and the unit of each.
pub(super) fn take_relabel(
    payload: &mut Payload<'_>,
    channels: usize,
) -> Taken<Vec<(String, Option<String>)>> {
    one_for_each(payload, channels)?;
    payload.list(channels, take_labels)
}

/// Appends a channel's label and unit.
fn put_labels(payload: &mut Vec<u8>, channel: &ChannelInfo) {
    put_str(payload, &channel.label);
    put_optional(payload, channel.unit.as_deref(), put_str);
}

/// Takes a channel's label and unit.
fn take_labels(payload: &mut Payload<'_>) -> Taken<(String, Option<String>)> {
    Ok((payload.string()?, payload.optional(Payload::string)?))
}

/// Takes the count of a list that has one item for each of the `channels`.
fn one_for_each(payload: &mut Payload<'_>, channels: usize) -> Taken<()> {
    if payload.count()? == channels {
        Ok(())
    } else {
        Err(ProblemKind::Malformed)
    }
}

/// Appends the payload of a `Channels` frame.
pub(super) fn put_descriptions(payload: &mut Vec<u8>, descriptions: &[ChannelDescription]) {
    put_count(payload, descriptions.len());
    for description in descriptions {
        put_description(payload, description);
    }
}

/// Takes the payload of a `Channels` frame for `channels` channels. What a
/// device file would refuse is refused here.
pub(super) fn take_descriptions(
    payload: &mut Payload<'_>,
    channels: usize,
) -> Taken<Vec<ChannelDescription>> {
    one_for_each(payload, channels)?;
    let descriptions = payload.list(channels, take_description)?;
    if descriptions.iter().all(is_valid_description) {
        Ok(descriptions)
    } else {
        Err(ProblemKind::Malformed)
    }
}

/// Appends what a channel is: its kind, its state labels, its two limit
/// levels and its range.
pub(super) fn put_description(payload: &mut Vec<u8>, description: &ChannelDescription) {
    match &description.kind {
        ChannelKind::Number => payload.push(CHANNEL_NUMBER),
        ChannelKind::Boolean => payload.push(CHANNEL_BOOLEAN),
        ChannelKind::State(labels) => {
            payload.push(CHANNEL_STATE);
            // Validated: 1 to 256 labels.
            let count = u16::try_from(labels.len()).unwrap_or(u16::MAX);
            put(payload, count.to_le_bytes());
            for label in labels.iter() {
                put_str(payload, label);
            }
        }
    }
    put_limits(payload, description.warning);
    put_limits(payload, description.alarm);
    let range = description.range;
    let range = range.and_then(|range| range.low().zip(range.high()));
    put_optional(payload, range, |payload, (min, max)| {
        put(payload, min.to_le_bytes());
        put(payload, max.to_le_bytes());
    });
}

/// Takes what a channel is.
fn take_description(payload: &mut Payload<'_>) -> Taken<ChannelDescription> {
    let kind = match payload.u8()? {
        CHANNEL_NUMBER => ChannelKind::Number,
        CHANNEL_BOOLEAN => ChannelKind::Boolean,
        CHANNEL_STATE => {
            let count = usize::from(payload.u16()?);
            ChannelKind::State(payload.list(count, Payload::string)?.into())
        }
        _ => return Err(ProblemKind::Malformed),
    };
    Ok(ChannelDescription {
        kind,
        warning: take_limits(payload)?,
        alarm: take_limits(payload)?,
        range: payload.optional(|payload| {
            let (min, max) = (payload.f64()?, payload.f64()?);
            Limits::range(min, max).map_err(|_| ProblemKind::Malformed)
        })?,
    })
}

/// Appends limits: a byte of flags, then the bounds that are present.
fn put_limits(payload: &mut Vec<u8>, limits: Option<Limits>) {
    let (low, high) = limits.map_or((None, None), |limits| (limits.low(), limits.high()));
    let flags = u8::from(low.is_some()) * LIMIT_LOW + u8::from(high.is_some()) * LIMIT_HIGH;
    payload.push(flags);
    for bound in [low, high].into_iter().flatten() {
        put(payload, bound.to_le_bytes());
    }
}

/// Takes limits: a byte of only the two flags there are, and the bounds they
/// say are present, which must be numbers. No bound at all is no limits.
fn take_limits(payload: &mut Payload<'_>) -> Taken<Option<Limits>> {
    let flags = payload.u8()?;
    if flags & !(LIMIT_LOW | LIMIT_HIGH) != 0 {
        return Err(ProblemKind::Malformed);
    }
    let mut bound = |flag| (flags & flag != 0).then(|| payload.f64()).transpose();
    let (low, high) = (bound(LIMIT_LOW)?, bound(LIMIT_HIGH)?);
    if flags == 0 {
        return Ok(None);
    }
    match Limits::new(low, high) {
        Ok(limits) => Ok(Some(limits)),
        Err(_) => Err(ProblemKind::Malformed),
    }
}

/// Appends the payload of a `Samples` frame: at most [`MAX_FRAME_SAMPLES`] of
/// them, a time for each value.
pub(super) fn put_samples(
    payload: &mut Vec<u8>,
    channel: usize,
    times: &[Timestamp],
    values: &[f64],
) {
    payload.reserve(8 + 16 * times.len());
    put_count(payload, channel);
    put_count(payload, times.len());
    for time in times {
        put_time(payload, *time);
    }
    for value in values {
        put(payload, value.to_le_bytes());
    }
}

/// The samples of a `Samples` frame, still as bytes.
pub(super) struct FrameSamples<'a> {
    /// The channel's index in the layout.
    pub(super) channel: usize,
    /// The times.
    times: &'a [[u8; 8]],
    /// The values, one for each time.
    values: &'a [[u8; 8]],
}

impl FrameSamples<'_> {
    /// Returns whether there are none.
    pub(super) fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    /// Returns the times, in the order written.
    pub(super) fn times(&self) -> impl ExactSizeIterator<Item = Timestamp> + '_ {
        let times = self.times.iter();
        times.map(|bytes| Timestamp::from_nanos(i64::from_le_bytes(*bytes)))
    }

    /// Returns the values, one for each time.
    pub(super) fn values(&self) -> impl ExactSizeIterator<Item = f64> + '_ {
        self.values.iter().map(|bytes| f64::from_le_bytes(*bytes))
    }
}

/// Takes the payload of a `Samples` frame for one of `channels` channels.
pub(super) fn take_samples<'a>(
    payload: &mut Payload<'a>,
    channels: usize,
) -> Taken<FrameSamples<'a>> {
    let (channel, count) = (payload.count()?, payload.count()?);
    if channel >= channels || count > MAX_FRAME_SAMPLES {
        return Err(ProblemKind::Malformed);
    }
    let (times, _) = payload.bytes(8 * count)?.as_chunks();
    let (values, _) = payload.bytes(8 * count)?.as_chunks();
    Ok(FrameSamples {
        channel,
        times,
        values,
    })
}

/// Appends the payload of a `Counters` frame.
pub(super) fn put_counters(payload: &mut Vec<u8>, counters: &[(&str, u64)]) {
    put_count(payload, counters.len());
    for (name, value) in counters {
        put_str(payload, name);
        put(payload, value.to_le_bytes());
    }
}

/// Takes the payload of a `Counters` frame.
pub(super) fn take_counters(payload: &mut Payload<'_>) -> Taken<Vec<(String, u64)>> {
    let count = payload.count()?;
    payload.list(count, |payload| Ok((payload.string()?, payload.u64()?)))
}

/// Appends the payload of a `Loss` frame.
pub(super) fn put_loss(payload: &mut Vec<u8>, loss: Loss) {
    put_time(payload, loss.at);
    put(payload, loss.samples.to_le_bytes());
}

/// Takes the payload of a `Loss` frame.
pub(super) fn take_loss(payload: &mut Payload<'_>) -> Taken<Loss> {
    Ok(Loss {
        at: payload.time()?,
        samples: payload.u64()?,
    })
}
