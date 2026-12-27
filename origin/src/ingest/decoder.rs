//! # Frame decoder
//!
//! One type for the two decoders the reader thread can hold: the
//! [`LineDecoder`] of text devices and the [`BinaryDecoder`] of binary ones.
//! Both turn a frame and its arrival time into [`Decoded`] samples, know their
//! channel names (a lines decoder learns them, a binary decoder and a lines
//! decoder of a device with channels know them from the start) and keep
//! [`LineStats`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/decoder.rs` | Core | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`FrameDecoder`] | enum | `Lines` or `Binary`; [`FrameDecoder::decode`], [`channels`](FrameDecoder::channels), [`take_relabel`](FrameDecoder::take_relabel), [`take_mismatch`](FrameDecoder::take_mismatch), [`clock_report`](FrameDecoder::clock_report), [`stats`](FrameDecoder::stats) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::line_decoder`], [`super::binary_decoder`] |
//! | Used by | [`super::live`] (the reader thread) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::binary_decoder::BinaryDecoder;
use super::clock::ClockReport;
use super::decoded::{ChannelNames, Decoded, LineStats};
use super::device::ValidDevice;
use super::line_decoder::{LineDecoder, LineDecoderConfig};
use crate::Timestamp;

/// A line decoder or a binary decoder; see the [module documentation](self).
#[derive(Clone, Debug)]
pub enum FrameDecoder {
    /// Text lines.
    Lines(Box<LineDecoder>),
    /// Binary frames.
    Binary(Box<BinaryDecoder>),
}

impl FrameDecoder {
    /// Returns the decoder for a source with `config` that reads `device`, if
    /// it reads one: a binary decoder for a binary device, a lines decoder
    /// with the device's channels fixed for a lines device that names them,
    /// and a plain lines decoder otherwise.
    #[must_use]
    pub fn new(config: LineDecoderConfig, device: Option<&ValidDevice>) -> Self {
        if let Some(plan) = device.and_then(ValidDevice::plan) {
            return Self::Binary(Box::new(BinaryDecoder::new(plan.clone())));
        }
        match device.and_then(ValidDevice::layout) {
            Some(layout) => {
                Self::Lines(Box::new(LineDecoder::with_channels(config, layout.clone())))
            }
            None => Self::Lines(Box::new(LineDecoder::new(config))),
        }
    }

    /// Decodes one `frame` that arrived at `arrival`, appending its samples to
    /// `out`.
    pub fn decode(&mut self, frame: &[u8], arrival: Timestamp, out: &mut Vec<Decoded>) {
        match self {
            Self::Lines(decoder) => decoder.decode_line(frame, arrival, out),
            Self::Binary(decoder) => decoder.decode_frame(frame, arrival, out),
        }
    }

    /// Returns the channels, once they are known.
    #[must_use]
    pub fn channels(&self) -> Option<&ChannelNames> {
        match self {
            Self::Lines(decoder) => decoder.channels(),
            Self::Binary(decoder) => Some(decoder.channels()),
        }
    }

    /// Returns the names a late header gave to channels named from data, once.
    pub fn take_relabel(&mut self) -> Option<ChannelNames> {
        match self {
            Self::Lines(decoder) => decoder.take_relabel(),
            Self::Binary(_) => None,
        }
    }

    /// Returns the first header that differed from a device's channels, once.
    pub fn take_mismatch(&mut self) -> Option<String> {
        match self {
            Self::Lines(decoder) => decoder.take_mismatch(),
            Self::Binary(_) => None,
        }
    }

    /// Returns what the clock diagnostics found of the device's clock against
    /// the arrivals (nothing for a source that takes its time from the
    /// arrival).
    #[must_use]
    pub fn clock_report(&self) -> ClockReport {
        match self {
            Self::Lines(decoder) => decoder.clock_report(),
            Self::Binary(decoder) => decoder.clock_report(),
        }
    }

    /// Returns what the decoder has seen so far.
    #[must_use]
    pub fn stats(&self) -> LineStats {
        match self {
            Self::Lines(decoder) => decoder.stats(),
            Self::Binary(decoder) => decoder.stats(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingest::device::{
        BinarySpec, ChecksumKind, ChecksumRange, ChecksumSpec, DecoderSpec, DeviceSpec, Endian,
        FieldSpec, FieldType, MessageSpec, MessageTime,
    };
    use crate::ingest::framer::{FrameMode, Framer};
    use crate::ingest::line_decoder::TimeUnit;
    use proptest::prelude::*;

    /// A binary device: frames start with `AA 55`, then a `u16` of device
    /// milliseconds, an `i16` and a `u8`, and a CRC-16 of all before it.
    fn device() -> ValidDevice {
        let mut spec = DeviceSpec::lines("imu");
        spec.framing.mode = FrameMode::StartMarker {
            marker: vec![0xAA, 0x55],
            length: 9,
        };
        spec.framing.skip_first_partial = false;
        let value = |name: &str, ty| FieldSpec::Value {
            name: name.to_owned(),
            ty,
            offset: None,
            scale: 1.0,
            add: 0.0,
            label: None,
            unit: None,
            detail: crate::ingest::ChannelDetail::default(),
        };
        spec.decoder = DecoderSpec::Binary(BinarySpec {
            messages: vec![MessageSpec {
                id: None,
                length: None,
                endian: Endian::Little,
                time: MessageTime::Field {
                    name: "t".to_owned(),
                    unit: TimeUnit::Milliseconds,
                },
                checksum: Some(ChecksumSpec {
                    kind: ChecksumKind::Crc16Ccitt,
                    over: ChecksumRange::BeforeChecksum,
                    at: None,
                }),
                fields: vec![
                    FieldSpec::Skip(2),
                    value("t", FieldType::U16),
                    value("x", FieldType::I16),
                    value("n", FieldType::U8),
                ],
            }],
        });
        spec.validate().unwrap()
    }

    /// One frame of `device()` for time `t`, `x` and `n`.
    fn frame(t: u16, x: i16, n: u8) -> Vec<u8> {
        let mut frame = vec![0xAA, 0x55];
        frame.extend(t.to_le_bytes());
        frame.extend(x.to_le_bytes());
        frame.push(n);
        let crc = crate::ingest::checksum(ChecksumKind::Crc16Ccitt, &frame);
        frame.extend(u16::try_from(crc).unwrap().to_le_bytes());
        frame
    }

    /// The samples a stream gives when it is pushed in `chunks`, and the
    /// counters.
    fn run(chunks: &[&[u8]]) -> (Vec<(usize, i64, u64)>, LineStats) {
        let valid = device();
        let mut framer = Framer::new(&valid.spec().framing).unwrap();
        let mut decoder = FrameDecoder::new(LineDecoderConfig::default(), Some(&valid));
        let mut out = Vec::new();
        for chunk in chunks {
            framer.push(chunk, |frame| {
                decoder.decode(frame, Timestamp::from_nanos(1_000_000_000), &mut out);
            });
        }
        let samples = out
            .iter()
            .map(|sample| {
                (
                    sample.channel,
                    sample.time.as_nanos(),
                    sample.value.to_bits(),
                )
            })
            .collect();
        (samples, decoder.stats())
    }

    proptest! {
        /// A stream of frames, with garbage between them and a corrupted
        /// frame, gives the same samples and counters in any chunking.
        #[test]
        fn any_chunking_of_a_marker_framed_stream_gives_the_same_samples(
            values in proptest::collection::vec((any::<u16>(), any::<i16>(), any::<u8>()), 1..12),
            junk in proptest::collection::vec(any::<u8>(), 0..6),
            corrupt in any::<usize>(),
            cuts in proptest::collection::vec(any::<usize>(), 0..12),
        ) {
            let mut stream = junk.clone();
            for (index, (t, x, n)) in values.iter().enumerate() {
                let mut one = frame(*t, *x, *n);
                if index == corrupt % values.len() {
                    one[4] ^= 0x01;
                }
                stream.extend(one);
                stream.extend(&junk);
            }
            let whole = run(&[&stream]);
            let mut points: Vec<usize> = cuts.iter().map(|cut| cut % (stream.len() + 1)).collect();
            points.sort_unstable();
            let mut chunks: Vec<&[u8]> = Vec::new();
            let mut from = 0;
            for point in points {
                chunks.push(&stream[from..point]);
                from = point;
            }
            chunks.push(&stream[from..]);
            let pieces = run(&chunks);
            prop_assert_eq!(&pieces.0, &whole.0);
            prop_assert_eq!(pieces.1, whole.1);
            let singles: Vec<&[u8]> = stream.chunks(1).collect();
            prop_assert_eq!(run(&singles).0, whole.0);
        }
    }

    #[test]
    fn a_binary_device_knows_its_channels_before_any_frame_and_counts_what_it_refuses() {
        let valid = device();
        let mut decoder = FrameDecoder::new(LineDecoderConfig::default(), Some(&valid));
        let channels = decoder.channels().unwrap();
        assert_eq!(channels.names, ["x", "n"]);
        assert_eq!(channels.units, [None, None]);
        let mut out = Vec::new();
        let good = frame(10, -3, 7);
        decoder.decode(&good, Timestamp::from_nanos(0), &mut out);
        let mut bad = good.clone();
        bad[6] ^= 0x40;
        decoder.decode(&bad, Timestamp::from_nanos(0), &mut out);
        decoder.decode(&good[..8], Timestamp::from_nanos(0), &mut out);
        assert_eq!(out.len(), 2);
        let stats = decoder.stats();
        assert_eq!(
            (
                stats.lines,
                stats.bad_checksums,
                stats.short_frames,
                stats.samples
            ),
            (3, 1, 1, 2)
        );
        assert!(decoder.take_relabel().is_none() && decoder.take_mismatch().is_none());
    }
}
