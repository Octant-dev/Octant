//! # Ingest
//!
//! Turns the bytes of a live source into timestamped numeric samples. A
//! transport ([`ByteSource`]) reads bytes; the [`Framer`] cuts them into
//! frames whatever the chunking, and the [`LineDecoder`] reads each text frame
//! as a line of delimited numbers. A serial port pushes arbitrary chunks, a
//! UDP socket one datagram at a time; the shape is the same, only the
//! transport differs. Framing and decoding do no I/O; [`LiveSource`] is the
//! runtime that runs them on a reader thread with a bounded queue to the
//! consumer, over a built-in [`Simulator`], a [`UdpSource`], a [`TcpSource`] or a [`SerialSource`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/mod.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`binary_decoder`] | module | [`BinaryDecoder`]: a fixed-length binary frame into [`Decoded`] samples, from a message spec: typed fields, bits, scale, a checksum, time from a field |
//! | [`decoder`] | module | [`FrameDecoder`]: the line or the binary decoder, whichever the reader holds |
//! | [`device`] | module | [`DeviceSpec`]: a device described as data (match, serial settings, framing, decoder, channels) and checked by [`DeviceSpec::validate`] into a [`ValidDevice`], which [`LiveConfig::from_device`] reads |
//! | [`framer`] | module | [`Framer`]: bytes in any chunks, frames out; delimiter, fixed length, start marker, or start marker with an id byte that gives the length; bounded memory |
//! | [`line_decoder`] | module | [`LineDecoder`]: a text frame into [`Decoded`] samples, learning the layout from the first usable line |
//! | [`clock`] | module | [`HostClock`]: stamps arrivals with a timestamp that never decreases; [`ArrivalSpread`]: spreads the lines of one read at the learned interval |
//! | [`source`] | module | [`ByteSource`]: a transport read with a time limit; [`Read`] says what a read gave |
//! | [`simulator`] | module | [`Simulator`]: deterministic simulated lines paced by the wall clock |
//! | [`mod@reference`] | module | the lines of the reference board, made up: its header, columns, decimals and a repeating button pattern, for [`Profile::Reference`] |
//! | [`tcp`] | module | [`TcpSource`]: a connection to a device's TCP port, read as a byte stream |
//! | [`udp`] | module | [`UdpSource`]: a UDP socket read one datagram at a time |
//! | [`serial`] | module | [`SerialSource`]: a serial port read as a byte stream; [`list_ports`] lists the ports |
//! | [`live`] | module | [`LiveSource::spawn`]: a reader thread, a bounded queue of [`LiveMessage`]s, stop and join |
//! | [`recorder`] | module | [`Recorder`]: a thread that writes a live source to a recording through a bounded [`RecordTap`] the reader never waits on, and notes what did not fit |
//! | [`recording`] | module | [`recording::RecordingWriter`] and [`recording::read_recording`]: the Octant recording file, written frame by frame and read back exactly, a cut or damaged file read as far as it goes |
//! | [`checksum`], [`BinaryDecoder`], [`BinaryPlan`], [`ArrivalSpread`], [`ClockDiagnostics`], [`ClockReport`], [`HostClock`], [`HostTimeline`], [`DRIFT_MIN_WINDOWS`], [`DRIFT_WARNING_PPM`], [`DRIFT_WINDOW`], [`DRIFT_WINDOWS`], [`FORWARD_RESTARTS_WARNING`], [`INTERVAL_WINDOW`], [`MAX_LAG`], [`SMOOTHING_GAIN_DIVISOR`], [`SPREAD_ESTIMATES`], [`SPREAD_PAUSE_INTERVALS`], [`SPREAD_RELEARN`], [`FrameDecoder`], [`BinarySpec`], [`BitSpec`], [`ChannelSpec`], [`ChecksumKind`], [`ChecksumRange`], [`ChecksumSpec`], [`DecoderSpec`], [`DeviceError`], [`DeviceMatch`], [`DeviceSpec`], [`Endian`], [`FieldSpec`], [`FieldType`], [`HostTime`], [`LinesSpec`], [`MessageSpec`], [`MessageTime`], [`SerialSettings`], [`ValidDevice`], [`MAX_DEVICE_NAME`], [`FrameMode`], [`Framer`], [`FramerConfig`], [`FramerError`], [`FramerStats`], [`DEFAULT_MAX_FRAME`], [`ChannelNames`], [`Decoded`], [`LineDecoder`], [`LineDecoderConfig`], [`LineStats`], [`TimeSource`], [`TimeUnit`], [`JUMP_CONFIRM`], [`MAX_FIELDS`], [`MAX_NAME_LEN`], [`RESTART_BACKSTEP`], [`ChannelSamples`], [`Control`], [`ControlFull`], [`Layout`], [`LiveConfig`], [`LiveEnd`], [`LiveHandle`], [`LiveMessage`], [`LiveReport`], [`LiveSource`], [`LiveStats`], [`RawFeed`], [`RawLine`], [`RawLines`], [`Transport`], [`CONTROL_QUEUE`], [`MAX_BATCH_SAMPLES`], [`MAX_PENDING_SAMPLES`], [`MAX_SEND_PER_ROUND`], [`QUIET_AFTER`], [`QUIET_EVERY`], [`QUEUE_CAPACITY`], [`RAW_QUEUE`], [`Durable`], [`RecordMessage`], [`RecordTap`], [`Recorder`], [`RecorderProgress`], [`RecorderReport`], [`FLUSH_INTERVAL`], [`RECORD_BATCH`], [`RECORD_QUEUE`], [`list_ports`], [`Parity`], [`PortInfo`], [`SerialConfig`], [`SerialSource`], [`StopBits`], [`UsbIdentity`], [`DEFAULT_BAUD`], [`binary_device`], [`Profile`], [`Simulator`], [`SimulatorConfig`], [`ByteSource`], [`Read`], [`READ_TIMEOUT`], [`TcpConfig`], [`TcpSource`], [`CONNECT_TIMEOUT`], [`UdpConfig`], [`UdpSource`] | re-exports | the module's whole public API |
//!
//! ## Design
//!
//! ```mermaid
//! flowchart LR
//!     transport["transport (reader thread)"] -- bytes --> framer["Framer"]
//!     framer -- frames --> decoder["LineDecoder"]
//!     clock["HostClock"] -- arrival time --> decoder
//!     decoder -- Decoded --> sink["per channel: Channel::append"]
//! ```
//!
//! The decoder never reads a clock: the caller stamps the arrival with
//! [`HostClock::stamp`] and passes it in, so every part is testable with plain
//! values. The reader thread owns its source, framer and decoder; it talks to
//! the consumer only through the bounded queue and a stop flag, and the end of
//! a link is the thread's return value ([`LiveReport`]), never a message.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::Timestamp`]; `std` only |
//! | Used by | `app/src/live.rs` (runs the reader threads) and the app state's live door (`AppState::receive_live`, which appends the samples) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub mod binary_decoder;
pub mod clock;
mod crc32;
pub mod decoded;
pub mod decoder;
pub mod device;
pub mod framer;
pub mod line_decoder;
pub mod live;
pub mod recorder;
pub mod recording;
pub mod reference;
pub mod serial;
pub mod simulator;
pub mod source;
pub mod tcp;
pub mod udp;

pub use binary_decoder::{checksum, BinaryDecoder, BinaryPlan};
pub use clock::{
    ArrivalSpread, ClockDiagnostics, ClockReport, HostClock, HostTimeline, DRIFT_MIN_WINDOWS,
    DRIFT_WARNING_PPM, DRIFT_WINDOW, DRIFT_WINDOWS, FORWARD_RESTARTS_WARNING, INTERVAL_WINDOW,
    MAX_LAG, SMOOTHING_GAIN_DIVISOR, SPREAD_ESTIMATES, SPREAD_PAUSE_INTERVALS, SPREAD_RELEARN,
};
pub use decoded::{ChannelNames, Decoded, LineStats};
pub use decoder::FrameDecoder;
pub use device::{
    BinarySpec, BitSpec, ChannelDetail, ChannelRule, ChannelSpec, ChecksumKind, ChecksumRange,
    ChecksumSpec, DecoderSpec, DeviceError, DeviceMatch, DeviceSpec, Endian, FieldSpec, FieldType,
    HostTime, KindSpec, LinesSpec, MessageRule, MessageSpec, MessageTime, SerialSettings,
    ValidDevice, MAX_DEVICE_NAME, MAX_STATES, MAX_STATE_LABEL,
};
pub use framer::{FrameMode, Framer, FramerConfig, FramerError, FramerStats, DEFAULT_MAX_FRAME};
pub use line_decoder::{
    LineDecoder, LineDecoderConfig, TimeSource, TimeUnit, JUMP_CONFIRM, MAX_FIELDS, MAX_NAME_LEN,
    RESTART_BACKSTEP,
};
pub use live::{
    ChannelSamples, Control, ControlFull, Layout, LiveConfig, LiveEnd, LiveHandle, LiveMessage,
    LiveReport, LiveSource, LiveStats, RawFeed, RawLine, RawLines, Transport, CONTROL_QUEUE,
    MAX_BATCH_SAMPLES, MAX_PENDING_SAMPLES, MAX_SEND_PER_ROUND, QUEUE_CAPACITY, QUIET_AFTER,
    QUIET_EVERY, RAW_QUEUE,
};
pub use recorder::{
    Durable, RecordMessage, RecordTap, Recorder, RecorderProgress, RecorderReport, FLUSH_INTERVAL,
    RECORD_BATCH, RECORD_QUEUE,
};
pub use serial::{
    list_ports, Parity, PortInfo, SerialConfig, SerialSource, StopBits, UsbIdentity, DEFAULT_BAUD,
};
pub use simulator::{binary_device, Profile, Simulator, SimulatorConfig};
pub use source::{ByteSource, Read, READ_TIMEOUT};
pub use tcp::{TcpConfig, TcpSource, CONNECT_TIMEOUT};
pub use udp::{UdpConfig, UdpSource};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Timestamp;
    use proptest::prelude::*;

    /// Pushes `chunks` through a framer into a decoder, stamping every frame
    /// with `Timestamp::from_nanos(chunk index)`.
    fn run(chunks: &[Vec<u8>], config: LineDecoderConfig) -> (LineDecoder, Vec<Decoded>) {
        let mut framer = Framer::default();
        let mut decoder = LineDecoder::new(config);
        let mut out = Vec::new();
        for (index, chunk) in chunks.iter().enumerate() {
            let arrival = Timestamp::from_nanos(i64::try_from(index).unwrap());
            framer.push(chunk, |frame| decoder.decode_line(frame, arrival, &mut out));
            assert!(framer.buffer_capacity() <= DEFAULT_MAX_FRAME + 1);
        }
        (decoder, out)
    }

    #[test]
    fn a_stream_in_pieces_becomes_samples() {
        let chunks: Vec<Vec<u8>> = ["temp,pre", "ssure\r\n21.5,1", ".2\r\n22,", "1.3\r\n"]
            .iter()
            .map(|text| text.as_bytes().to_vec())
            .collect();
        let (decoder, out) = run(&chunks, LineDecoderConfig::default());
        assert_eq!(decoder.channels().unwrap().names, ["temp", "pressure"]);
        let seen: Vec<(usize, f64, i64)> = out
            .iter()
            .map(|sample| (sample.channel, sample.value, sample.time.as_nanos()))
            .collect();
        assert_eq!(
            seen,
            [(0, 21.5, 2), (1, 1.2, 2), (0, 22.0, 3), (1, 1.3, 3)],
            "a line is stamped with the chunk that completed it"
        );
    }

    proptest! {
        /// Arbitrary bytes in arbitrary chunks never panic, never grow the
        /// frame buffer past the longest frame, and only yield finite
        /// samples of known channels.
        #[test]
        fn hostile_bytes_are_survived(
            chunks in proptest::collection::vec(
                proptest::collection::vec(any::<u8>(), 0..300),
                0..30,
            ),
            device_time in any::<bool>(),
        ) {
            let time = if device_time {
                TimeSource::Column(TimeUnit::Milliseconds)
            } else {
                TimeSource::Host
            };
            let (decoder, out) = run(&chunks, LineDecoderConfig { delimiter: b',', time });
            let channels = decoder.channels().map_or(0, |known| known.names.len());
            prop_assert!(out.iter().all(|s| s.value.is_finite() && s.channel < channels));
        }
    }
}
