//! # Reference profile
//!
//! The lines of the reference board, made up: the same header, column order
//! and decimals as the board's firmware (`firmware/reference/`), so the
//! simulator can stand in for it with no hardware. The board holds two buttons
//! that stress the processor in different ways, and a `mode` column says which
//! is held: button A masks interrupts (`MASKED`, the interrupt latency climbs
//! past the device file's warning limit), button B does busy work (`BUSY`, the
//! processor load climbs and the latency does not). The profile holds each
//! button for a stretch of a cycle of [`CYCLE_LINES`] lines, so every state is
//! entered within 800 lines. It is deterministic: line `i` is a pure function
//! of `(seed, i, rate)`, so a test can recompute it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/reference.rs` | Core | Arturo de los Rios | 2026-12-08 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`COLUMNS`] | const | the columns, each with its name and its decimals, in the board's order |
//! | [`header`] | fn | the header line, as the board sends it (CR LF) |
//! | [`values`] | fn | the scaled integer value of every column at a line |
//! | [`line()`] | fn | a data line, formatted as the board formats it (CR LF) |
//! | [`Mode`] | enum | the three states of the `mode` column, which are its codes |
//! | [`CYCLE_LINES`] | const | the lines after which the button pattern repeats |
//!
//! ## Design
//!
//! A value is a whole number scaled by 10 to the power of its column's
//! decimals, as the firmware holds it (12.3 % is 123), and [`fixed`] writes it
//! the way the firmware's formatter does, so the text is the same. The
//! interval of the pattern counts lines, not seconds, so it does not change
//! with the rate. The seed moves only the small variations (latency, cycles,
//! load), never the button pattern.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::simulator`] (its noise); `std` only |
//! | Used by | [`super::simulator`] (the reference profile of a [`super::SimulatorConfig`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::simulator::noise_bits;
use std::fmt::Write as _;

/// How many lines the button pattern takes before it repeats.
pub const CYCLE_LINES: u64 = 800;

/// The lines of a cycle in which button A is held.
const BUTTON_A_LINES: std::ops::Range<u64> = 300..500;

/// The lines of a cycle in which button B is held.
const BUTTON_B_LINES: std::ops::Range<u64> = 600..800;

/// The columns of a line: the name in the header, and the decimals the value
/// is written with. The same table as `k_channels` in the firmware.
pub const COLUMNS: [(&str, u32); 14] = [
    ("t_ms", 0),
    ("seq", 0),
    ("led_a", 0),
    ("led_b", 0),
    ("btn_a", 0),
    ("btn_b", 0),
    ("irq_lat_min_ns", 0),
    ("irq_lat_max_ns", 0),
    ("isr_cycles_max", 0),
    ("cpu_load_pct", 1),
    ("test_sine", 3),
    ("lines_dropped", 0),
    ("samples_missed", 0),
    ("mode", 0),
];

/// The index of each column in [`COLUMNS`] and in [`values`].
mod column {
    /// `t_ms`.
    pub(super) const TIME: usize = 0;
    /// `seq`.
    pub(super) const SEQUENCE: usize = 1;
    /// `led_a`.
    pub(super) const LED_A: usize = 2;
    /// `led_b`.
    pub(super) const LED_B: usize = 3;
    /// `btn_a`.
    pub(super) const BUTTON_A: usize = 4;
    /// `btn_b`.
    pub(super) const BUTTON_B: usize = 5;
    /// `irq_lat_min_ns`.
    pub(super) const LATENCY_MIN: usize = 6;
    /// `irq_lat_max_ns`.
    pub(super) const LATENCY_MAX: usize = 7;
    /// `isr_cycles_max`.
    pub(super) const ISR_CYCLES: usize = 8;
    /// `cpu_load_pct`.
    pub(super) const LOAD: usize = 9;
    /// `test_sine`.
    pub(super) const SINE: usize = 10;
    /// `mode`.
    pub(super) const MODE: usize = 13;
}

/// What the board is doing, and the code the `mode` column holds for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Neither button is held.
    Idle = 0,
    /// Button A is held: interrupts are masked, the latency climbs.
    Masked = 1,
    /// Button B is held: busy work, the load climbs.
    Busy = 2,
}

impl Mode {
    /// Returns the mode at `line`: A wins when both are held, as in the
    /// firmware (the two never overlap in this profile).
    #[must_use]
    pub fn at(line: u64) -> Self {
        let in_cycle = line % CYCLE_LINES;
        if BUTTON_A_LINES.contains(&in_cycle) {
            Self::Masked
        } else if BUTTON_B_LINES.contains(&in_cycle) {
            Self::Busy
        } else {
            Self::Idle
        }
    }
}

/// Returns the header line, with its CR LF.
#[must_use]
pub fn header() -> String {
    let mut text = COLUMNS
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(",");
    text.push_str("\r\n");
    text
}

/// Returns a variation of 0 up to (not including) `span` that depends on the
/// seed, the column and the line.
fn variation(seed: u64, column: usize, line: u64, span: u64) -> i64 {
    i64::try_from(noise_bits(seed, column, line) % span).unwrap_or(0)
}

/// Returns the device milliseconds of `line` at `rate_hz` lines a second.
fn device_ms(line: u64, rate_hz: u32) -> i64 {
    i64::try_from(line.saturating_mul(1_000) / u64::from(rate_hz.max(1))).unwrap_or(i64::MAX)
}

/// Returns the scaled value of every column at `line`: whole numbers, each
/// to be written with its column's decimals.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "the sine is at most 1000 in magnitude"
)]
pub fn values(seed: u64, line: u64, rate_hz: u32) -> [i64; COLUMNS.len()] {
    let mut values = [0_i64; COLUMNS.len()];
    let time = device_ms(line, rate_hz);
    let mode = Mode::at(line);
    values[column::TIME] = time;
    values[column::SEQUENCE] = i64::try_from(line).unwrap_or(i64::MAX);
    // The LED blinks at 1 Hz; the other lights while any button is held.
    values[column::LED_A] = (time / 500) % 2;
    values[column::LED_B] = i64::from(mode != Mode::Idle);
    values[column::BUTTON_A] = i64::from(mode == Mode::Masked);
    values[column::BUTTON_B] = i64::from(mode == Mode::Busy);
    let (latency_min, latency_max) = if mode == Mode::Masked {
        // Interrupts are masked for about 30 us at each tick.
        (
            29_000 + variation(seed, column::LATENCY_MIN, line, 500),
            31_000 + variation(seed, column::LATENCY_MAX, line, 1_500),
        )
    } else {
        let low = 320 + variation(seed, column::LATENCY_MIN, line, 40);
        (
            low,
            low + 20 + variation(seed, column::LATENCY_MAX, line, 60),
        )
    };
    values[column::LATENCY_MIN] = latency_min;
    values[column::LATENCY_MAX] = latency_max;
    values[column::ISR_CYCLES] = 450 + variation(seed, column::ISR_CYCLES, line, 30);
    // In tenths of a percent: about 1 %, 7 % held on A, 40 % held on B.
    values[column::LOAD] = match mode {
        Mode::Idle => 10 + variation(seed, column::LOAD, line, 6),
        Mode::Masked => 70 + variation(seed, column::LOAD, line, 10),
        Mode::Busy => 397 + variation(seed, column::LOAD, line, 10),
    };
    // A 0.5 Hz sine of amplitude 1, in thousandths.
    let phase = std::f64::consts::TAU * (time % 2_000) as f64 / 2_000.0;
    values[column::SINE] = (phase.sin() * 1_000.0).round() as i64;
    values[column::MODE] = mode as i64;
    values
}

/// Appends `value` to `text` as a decimal with `decimals` digits after the
/// point, as the firmware writes it: `fixed(-1234, 3)` is `-1.234` and
/// `fixed(5, 1)` is `0.5`.
fn fixed(text: &mut String, value: i64, decimals: u32) {
    let magnitude = value.unsigned_abs();
    let scale = 10_u64.pow(decimals);
    let sign = if value < 0 { "-" } else { "" };
    // Writing to a String cannot fail.
    if decimals == 0 {
        let _ = write!(text, "{sign}{magnitude}");
    } else {
        let _ = write!(
            text,
            "{sign}{}.{:0width$}",
            magnitude / scale,
            magnitude % scale,
            width = decimals as usize
        );
    }
}

/// Returns data line `line`, with its CR LF.
#[must_use]
pub fn line(seed: u64, line: u64, rate_hz: u32) -> String {
    let mut text = String::new();
    for (at, (value, (_, decimals))) in values(seed, line, rate_hz)
        .into_iter()
        .zip(COLUMNS)
        .enumerate()
    {
        if at > 0 {
            text.push(',');
        }
        fixed(&mut text, value, decimals);
    }
    text.push_str("\r\n");
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_the_boards_with_mode_last() {
        assert_eq!(
            header(),
            "t_ms,seq,led_a,led_b,btn_a,btn_b,irq_lat_min_ns,irq_lat_max_ns,isr_cycles_max,\
             cpu_load_pct,test_sine,lines_dropped,samples_missed,mode\r\n"
        );
    }

    #[test]
    fn numbers_are_written_as_the_firmware_writes_them() {
        let written = |value, decimals| {
            let mut text = String::new();
            fixed(&mut text, value, decimals);
            text
        };
        assert_eq!(written(-1234, 3), "-1.234");
        assert_eq!(written(5, 1), "0.5");
        assert_eq!(written(0, 3), "0.000");
        assert_eq!(written(-5, 3), "-0.005");
        assert_eq!(written(397, 1), "39.7");
        assert_eq!(written(100, 0), "100");
        assert_eq!(written(-7, 0), "-7");
    }

    #[test]
    fn the_first_lines_of_seed_one_are_what_the_board_would_send() {
        // At 100 lines a second: 10 ms a line, the LED lit for the first
        // 500 ms, nothing held, an idle latency of a few hundred nanoseconds,
        // a load near 1 %, and the sine rising from 0.
        let first = line(1, 0, 100);
        let second = line(1, 1, 100);
        let fields: Vec<&str> = first.trim_end().split(',').collect();
        assert_eq!(fields.len(), COLUMNS.len());
        assert_eq!(&fields[..6], ["0", "0", "0", "0", "0", "0"]);
        assert_eq!(&fields[11..], ["0", "0", "0"]);
        assert_eq!(fields[10], "0.000");
        assert!(first.ends_with("\r\n"));
        let next: Vec<&str> = second.trim_end().split(',').collect();
        assert_eq!(&next[..6], ["10", "1", "0", "0", "0", "0"]);
        assert_eq!(next[10], "0.031", "sin(2 pi 10 / 2000) = 0.0314");
        assert_eq!(
            first, "0,0,0,0,0,0,327,356,467,1.0,0.000,0,0,0\r\n",
            "the whole of the first line"
        );
        assert_eq!(
            second, "10,1,0,0,0,0,344,418,474,1.3,0.031,0,0,0\r\n",
            "and the whole of the second"
        );
    }

    #[test]
    fn the_same_seed_gives_the_same_lines_and_another_does_not() {
        let lines = |seed| (0..200).map(|n| line(seed, n, 100)).collect::<String>();
        assert_eq!(lines(1), lines(1));
        assert_ne!(lines(1), lines(2));
    }

    #[test]
    fn all_three_states_are_entered_within_a_thousand_lines() {
        let modes: std::collections::BTreeSet<i64> = (0..1_000)
            .map(|n| values(1, n, 100)[column::MODE])
            .collect();
        assert_eq!(modes.into_iter().collect::<Vec<_>>(), [0, 1, 2]);
        // Whatever the seed: the pattern is the lines', not the seed's.
        for seed in [0, 7, u64::MAX] {
            let modes: std::collections::BTreeSet<i64> = (0..1_000)
                .map(|n| values(seed, n, 100)[column::MODE])
                .collect();
            assert_eq!(modes.len(), 3);
        }
    }

    #[test]
    fn a_held_button_sets_the_mode_and_its_own_symptom() {
        for n in 0..3 * CYCLE_LINES {
            let v = values(3, n, 100);
            let a = v[column::BUTTON_A] == 1;
            let b = v[column::BUTTON_B] == 1;
            assert!(!(a && b), "the buttons are never held together");
            assert_eq!(v[column::LED_B], i64::from(a || b));
            assert!(v[column::LATENCY_MIN] <= v[column::LATENCY_MAX]);
            match (a, b) {
                (true, _) => {
                    assert_eq!(v[column::MODE], 1);
                    assert!(v[column::LATENCY_MAX] > 5_000, "past the warning limit");
                    assert!(v[column::LATENCY_MAX] < 50_000, "short of the alarm");
                    assert!(v[column::LOAD] < 100, "a load of a few percent");
                }
                (_, true) => {
                    assert_eq!(v[column::MODE], 2);
                    assert!(v[column::LATENCY_MAX] < 1_000, "the latency is unchanged");
                    assert!(v[column::LOAD] > 390, "about 40 %");
                }
                _ => {
                    assert_eq!(v[column::MODE], 0);
                    assert!(v[column::LATENCY_MAX] < 1_000);
                    assert!(v[column::LOAD] < 20);
                }
            }
        }
    }

    #[test]
    fn time_and_sequence_count_up_and_nothing_is_lost() {
        let mut last = values(1, 0, 100);
        for n in 1..2_000 {
            let now = values(1, n, 100);
            assert_eq!(now[column::TIME] - last[column::TIME], 10);
            assert_eq!(now[column::SEQUENCE] - last[column::SEQUENCE], 1);
            assert_eq!(now[11] + now[12], 0, "no line dropped, no sample missed");
            last = now;
        }
    }

    #[test]
    fn the_sine_has_a_period_of_two_seconds() {
        for n in 0..300 {
            assert_eq!(
                values(1, n, 100)[column::SINE],
                values(1, n + 200, 100)[column::SINE]
            );
        }
        assert_eq!(values(1, 50, 100)[column::SINE], 1_000, "the peak at 0.5 s");
    }
}
