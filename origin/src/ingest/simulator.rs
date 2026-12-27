//! # Simulator
//!
//! A [`ByteSource`] that makes up a device: comma-separated text lines of
//! several channels at a steady rate, paced by the wall clock and handed over
//! in clumps of about 10 ms of lines, the way a serial port delivers them. It
//! is deterministic: the value of channel `c` at line `i` is a pure function
//! of `(seed, c, i)` ([`simulated_value`]), so a test can recompute every
//! value it receives. It needs no hardware and no network, which makes every
//! other part of the live path testable and demoable.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/simulator.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Simulator`] | struct | the source; [`Simulator::new`] checks the settings |
//! | [`SimulatorConfig`], [`Profile`] | struct, enum | what it makes up, rate, channel count, seed, header, optional line limit |
//! | [`binary_device`] | fn | the device of [`Profile::Binary`]: two messages by id, with a time field and a CRC-16 each |
//! | [`simulated_value`], [`channel_name`] | fn | the pure value of a channel at a line, and its name |
//! | [`MAX_RATE_HZ`], [`MAX_CHANNELS`] | const | the largest rate (20 000 lines a second) and channel count (64) |
//! | `numbers`, `binary` | modules | the lines and the frames themselves |
//!
//! ## Design
//!
//! Lines are made when due: a read waits
//! (at most 20 ms, so a stop is seen quickly) until a clump of lines is due on
//! the wall clock, then makes it. A reader that falls behind catches up on
//! its next reads without waiting.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::source`], [`mod@super::reference`], [`mod@super::device`] |
//! | Used by | [`super::live`] (the simulator transport) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod binary;
mod numbers;
#[cfg(test)]
mod tests;

pub use binary::binary_device;
pub(super) use numbers::noise_bits;
pub use numbers::{channel_name, simulated_value};

use super::reference;
use super::source::{ByteSource, Read};
use std::io;
use std::time::{Duration, Instant};

/// The largest rate, in lines a second.
pub const MAX_RATE_HZ: u32 = 20_000;

/// The largest number of channels.
pub const MAX_CHANNELS: usize = 64;

/// The longest a read sleeps waiting for the next clump, so a stop request is
/// seen within about this time.
const MAX_WAIT: Duration = Duration::from_millis(20);

/// What a simulator makes up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    /// Lines of numbered channels of sines (the first four named, then
    /// `ch5`...).
    #[default]
    Numbers,
    /// The lines of the reference board ([`mod@super::reference`]), which has
    /// its own channels.
    Reference,
    /// The frames of [`binary_device`], which has its own channels and no
    /// header: a fast message for each line, and a slow one for every tenth.
    Binary,
}

/// A simulator's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimulatorConfig {
    /// What it makes up.
    pub profile: Profile,
    /// Lines a second, 1 to [`MAX_RATE_HZ`].
    pub rate_hz: u32,
    /// Channels in a line of [`Profile::Numbers`], 1 to [`MAX_CHANNELS`].
    pub channels: usize,
    /// Seeds the values: the same seed gives the same lines.
    pub seed: u64,
    /// Whether the first line names the channels.
    pub header: bool,
    /// How many lines to make before the source ends; `None` for no end.
    pub line_limit: Option<u64>,
}

impl Default for SimulatorConfig {
    /// Four channels at 100 lines a second, with a header, for ever.
    fn default() -> Self {
        Self {
            profile: Profile::Numbers,
            rate_hz: 100,
            channels: 4,
            seed: 1,
            header: true,
            line_limit: None,
        }
    }
}

/// A deterministic simulated device; see the [module documentation](self).
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::simulator::{Simulator, SimulatorConfig};
/// use octant_origin::ingest::{ByteSource, Read};
///
/// let config = SimulatorConfig { rate_hz: 20_000, channels: 2, line_limit: Some(3), ..SimulatorConfig::default() };
/// let mut simulator = Simulator::new(config)?;
/// let mut text = Vec::new();
/// let mut buffer = [0_u8; 256];
/// loop {
///     match simulator.read(&mut buffer)? {
///         Read::Bytes(n) => text.extend_from_slice(&buffer[..n]),
///         Read::End => break,
///         _ => {}
///     }
/// }
/// let text = String::from_utf8(text)?;
/// assert_eq!(text.lines().count(), 4, "a header and three lines");
/// assert_eq!(text.lines().next(), Some("temperature,pressure"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct Simulator {
    /// The settings.
    config: SimulatorConfig,
    /// When the simulated device started.
    started: Instant,
    /// The next line to make.
    next_line: u64,
    /// Lines made and not yet read.
    pending: Vec<u8>,
    /// How much of `pending` has been read.
    read_from: usize,
}

impl Simulator {
    /// Creates a simulator that starts now.
    ///
    /// # Errors
    ///
    /// Returns a readable message when the rate is not 1 to [`MAX_RATE_HZ`]
    /// or the channel count is not 1 to [`MAX_CHANNELS`].
    pub fn new(config: SimulatorConfig) -> Result<Self, String> {
        if !(1..=MAX_RATE_HZ).contains(&config.rate_hz) {
            return Err(format!(
                "the simulator rate {} is not between 1 and {MAX_RATE_HZ} lines a second",
                config.rate_hz
            ));
        }
        if !(1..=MAX_CHANNELS).contains(&config.channels) {
            return Err(format!(
                "the simulator channel count {} is not between 1 and {MAX_CHANNELS}",
                config.channels
            ));
        }
        let header = match config.profile {
            Profile::Numbers => numbers::header(config.channels),
            Profile::Reference => reference::header(),
            Profile::Binary => String::new(),
        };
        let pending = if config.header {
            header.into_bytes()
        } else {
            Vec::new()
        };
        Ok(Self {
            config,
            started: Instant::now(),
            next_line: 0,
            pending,
            read_from: 0,
        })
    }

    /// Returns how many lines make a clump: about 10 ms of them, at least one.
    fn clump(&self) -> u64 {
        u64::from(self.config.rate_hz / 100).max(1)
    }

    /// Returns how many lines are left to make before the limit.
    fn remaining(&self) -> u64 {
        self.config
            .line_limit
            .map_or(u64::MAX, |limit| limit.saturating_sub(self.next_line))
    }

    /// Returns the wall-clock time at which line number `line` is due.
    fn due_at(&self, line: u64) -> Instant {
        self.started + Duration::from_secs_f64(seconds_at(line, self.config.rate_hz))
    }

    /// Makes `count` lines into `pending`.
    fn make(&mut self, count: u64) {
        self.pending.clear();
        self.read_from = 0;
        let SimulatorConfig {
            seed,
            rate_hz,
            channels,
            ..
        } = self.config;
        let next_line = self.next_line + count;
        for line in self.next_line..next_line {
            match self.config.profile {
                Profile::Numbers => numbers::push_line(&mut self.pending, seed, channels, line),
                Profile::Reference => {
                    let text = reference::line(seed, line, rate_hz);
                    self.pending.extend_from_slice(text.as_bytes());
                }
                Profile::Binary => binary::push_frames(&mut self.pending, line, rate_hz),
            }
        }
        self.next_line = next_line;
    }
}

/// Returns how many seconds after its start a device makes line `line` at
/// `rate_hz` lines a second.
fn seconds_at(line: u64, rate_hz: u32) -> f64 {
    line as f64 / f64::from(rate_hz)
}

impl ByteSource for Simulator {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<Read> {
        if self.read_from >= self.pending.len() {
            let needed = self.clump().min(self.remaining());
            if needed == 0 {
                return Ok(Read::End);
            }
            let due = self.due_at(self.next_line + needed);
            let now = Instant::now();
            if now < due {
                std::thread::sleep(due.saturating_duration_since(now).min(MAX_WAIT));
                return Ok(Read::Timeout);
            }
            self.make(needed);
        }
        let available = &self.pending[self.read_from..];
        let count = available.len().min(buffer.len());
        buffer[..count].copy_from_slice(&available[..count]);
        self.read_from += count;
        Ok(Read::Bytes(count))
    }
}
