//! # The Clock of a Device
//!
//! Maps the times a device sends onto the host clock.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/device_time.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `DeviceTime` | struct | the offset of a device's clock, its restarts and its jumps |
//! | [`RESTART_BACKSTEP`], [`JUMP_CONFIRM`] | const | how far back is a restart, and how many jumps forward are a clock that was set |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ClockDiagnostics`], [`LineStats`], [`Timestamp`] |
//! | Used by | [`crate::ingest::LineDecoder`], [`crate::ingest::BinaryDecoder`] |
//!
//! ## Design
//!
//! - **First line.** Its device time is taken as its arrival; the offset between
//!   the two is kept, with no smoothing.
//! - **Reversal.** A device time before the one of the line before by no more
//!   than [`RESTART_BACKSTEP`] is passed through unchanged and counted.
//! - **Restart.** One that is further back is a board that was reset and began
//!   its clock again: the offset is set anew so that the line maps to its
//!   arrival, but never earlier than the sample before. One second is far above
//!   the jitter of a device clock and far below any run worth keeping, so a
//!   reset is told from a stumble.
//! - **Forward jump.** A device time that advanced, since the last line that was
//!   taken, by more than its arrival did plus [`RESTART_BACKSTEP`] is a corrupted
//!   digit (a bit error on a line with no parity): it is counted and gives no
//!   samples, and nothing is kept from it, so the next good line is not thrown
//!   back. The step is judged, not the offset from the host clock, because a
//!   device crystal drifts against the host for ever. After [`JUMP_CONFIRM`]
//!   jumps in a row the clock was set forward: that line is taken and mapped to
//!   its arrival, as a restart is.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::diagnostics::{ClockDiagnostics, ClockReport, DRIFT_WINDOW};
use crate::ingest::decoded::LineStats;
use crate::Timestamp;
use std::collections::VecDeque;
use std::time::Duration;

/// How far a device time must step back from the previous line's to be read
/// as a device restart and not a reversal: one second. A device clock jitters
/// by microseconds or milliseconds, and a run worth keeping lasts far more
/// than a second, so the line between the two is easy to draw.
pub const RESTART_BACKSTEP: Duration = Duration::from_secs(1);

/// How many forward jumps in a row, each more than [`RESTART_BACKSTEP`] ahead
/// of the arrival's step from the last line taken, are read as the device
/// clock having been set forward and not as corrupted lines: the last of them
/// is taken, and counted as a restart. A single corrupted time is one line;
/// three agreeing ones are the board.
pub const JUMP_CONFIRM: u32 = 3;

/// Maps the device time of a line or frame onto the host clock: the device
/// time of the first sample is taken as its arrival and the rest follow it;
/// a clock that steps back by more than [`RESTART_BACKSTEP`] is a restart, one
/// that runs ahead of the arrivals by more than that is a forward jump
/// confirmed by [`JUMP_CONFIRM`] lines in a row. Shared by the line and the
/// binary decoders.
#[derive(Clone, Debug, Default)]
pub(in crate::ingest) struct DeviceTime {
    /// Host time minus device time of the first sample, in nanoseconds.
    offset: Option<i128>,
    /// The time of the last line that had one.
    last_time: Option<Timestamp>,
    /// The device time of the last line, in nanoseconds.
    last_device: Option<i128>,
    /// The arrival time of the last line taken.
    last_arrival: Option<Timestamp>,
    /// Forward jumps in a row since a line was taken.
    jump_run: u32,
    /// How far the device clock drifts from the arrivals.
    diagnostics: ClockDiagnostics,
    /// The arrivals of the restarts by a forward jump within
    /// [`DRIFT_WINDOW`] of the newest line, in nanoseconds: they age only
    /// when a line arrives.
    forward_restarts: VecDeque<i64>,
}

impl DeviceTime {
    /// Returns what the clock diagnostics have found.
    pub(in crate::ingest) fn clock_report(&self) -> ClockReport {
        ClockReport {
            forward_restarts: u32::try_from(self.forward_restarts.len()).unwrap_or(u32::MAX),
            ..self.diagnostics.report()
        }
    }

    /// Notes the time a line was given, counting a reversal in `stats` when it
    /// is before the one before.
    pub(in crate::ingest) fn note(&mut self, time: Timestamp, stats: &mut LineStats) {
        if self.last_time.is_some_and(|previous| time < previous) {
            stats.time_reversals += 1;
        }
        self.last_time = Some(time);
    }

    /// Returns the host time of a line whose device time is `device`
    /// nanoseconds and that arrived at `arrival`; `None` for a forward jump
    /// that is not confirmed yet (counted in `stats`).
    pub(in crate::ingest) fn map(
        &mut self,
        device: i128,
        arrival: Timestamp,
        stats: &mut LineStats,
    ) -> Option<Timestamp> {
        let now = arrival.as_nanos();
        while self
            .forward_restarts
            .front()
            .is_some_and(|at| now.saturating_sub(*at) > DRIFT_WINDOW)
        {
            self.forward_restarts.pop_front();
        }
        if self.forward_jump(device, arrival) {
            self.jump_run += 1;
            if self.jump_run < JUMP_CONFIRM {
                stats.time_jumps += 1;
                return None;
            }
            // The device clock was set forward: this line is the first of the
            // new time, as a restart's is.
            stats.restarts += 1;
            self.jump_run = 0;
            self.forward_restarts.push_back(now);
            self.diagnostics.restart();
            self.feed(device, arrival);
            return Some(self.anchor(device, arrival));
        }
        self.jump_run = 0;
        let restarted = self.last_device.is_some_and(|previous| {
            previous.saturating_sub(device)
                > RESTART_BACKSTEP.as_nanos().try_into().unwrap_or(i128::MAX)
        });
        self.last_device = Some(device);
        self.last_arrival = Some(arrival);
        if restarted {
            // The board began its clock again: this line is as late as it
            // arrived, and never before the sample before it.
            stats.restarts += 1;
            self.diagnostics.restart();
            self.feed(device, arrival);
            return Some(self.anchor(device, arrival));
        }
        self.feed(device, arrival);
        let offset = *self
            .offset
            .get_or_insert_with(|| i128::from(arrival.as_nanos()) - device);
        Some(Timestamp::saturating_from_nanos(device + offset))
    }

    /// Gives the clock diagnostics a line taken: its arrival and the device
    /// time it carried.
    fn feed(&mut self, device: i128, arrival: Timestamp) {
        self.diagnostics.note(
            arrival.as_nanos(),
            i64::try_from(device).unwrap_or(if device < 0 { i64::MIN } else { i64::MAX }),
        );
    }

    /// Returns whether `device` ran ahead of the last line taken by more than
    /// `arrival` did plus [`RESTART_BACKSTEP`].
    fn forward_jump(&self, device: i128, arrival: Timestamp) -> bool {
        let (Some(last_device), Some(last_arrival)) = (self.last_device, self.last_arrival) else {
            return false;
        };
        let arrived = i128::from(arrival.as_nanos()) - i128::from(last_arrival.as_nanos());
        let backstep = RESTART_BACKSTEP.as_nanos().try_into().unwrap_or(i128::MAX);
        device.saturating_sub(last_device) > arrived.saturating_add(backstep)
    }

    /// Takes a line as the first of a new device clock: it maps to its
    /// arrival, never before the sample before it, and the next lines follow.
    fn anchor(&mut self, device: i128, arrival: Timestamp) -> Timestamp {
        self.last_device = Some(device);
        self.last_arrival = Some(arrival);
        let mapped = self
            .last_time
            .map_or(arrival, |previous| arrival.max(previous));
        let offset = i128::from(mapped.as_nanos()) - device;
        self.offset = Some(offset);
        Timestamp::saturating_from_nanos(device + offset)
    }
}
