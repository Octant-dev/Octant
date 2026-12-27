//! # Tests of the Times of a Line
//!
//! How a device's time is mapped onto the host clock: its first line, its
//! restarts, its corrupted times and its drift.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/line_decoder/tests/time.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | steps back and forward, bursts, units, and times that are none |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LineDecoder`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn a_device_time_beyond_the_range_of_a_timestamp_is_refused_and_never_overflows() {
    // Found by the `line_decoder` fuzz target (CI, 2026-11-29): a huge
    // negative float as the first device time saturated to the smallest
    // i128 and the offset to the arrival overflowed.
    let mut decoder = device_decoder();
    let arrival = 1_780_000_000_000_000_000;
    let huge = format!("-1{},1", "1".repeat(120));
    let times = device_times(
        &mut decoder,
        &[
            (huge.as_str(), arrival),
            ("-1e300,2", arrival),
            ("1e300,3", arrival),
            ("9223372036854775807,4", arrival),
            ("10,5", arrival + 10 * MS),
        ],
    );
    assert_eq!(times, [arrival + 10 * MS], "only the last line is a time");
    assert_eq!(decoder.stats().bad_lines, 4);
}

#[test]
fn device_time_maps_onto_the_first_arrival_and_the_first_column_is_not_a_channel() {
    let mut decoder = device_decoder();
    let first = 5_000_000_000;
    let times = device_times(
        &mut decoder,
        &[
            ("t_ms,a", first),
            ("10,1", first),
            ("20,2", first + 99 * MS),
            ("30,3", first + 7 * MS),
        ],
    );
    assert_eq!(times, [first, first + 10 * MS, first + 20 * MS]);
    assert_eq!(names(&decoder), ["a"]);
    assert_eq!(decoder.stats().restarts, 0);
}

#[test]
fn device_time_is_mapped_onto_the_host_clock_at_the_first_sample() {
    for (unit, scale) in [
        (TimeUnit::Seconds, 1_000_000_000),
        (TimeUnit::Milliseconds, 1_000_000),
        (TimeUnit::Microseconds, 1_000),
        (TimeUnit::Nanoseconds, 1),
    ] {
        let mut decoder = LineDecoder::new(LineDecoderConfig {
            delimiter: b',',
            time: TimeSource::Column(unit),
        });
        let mut out = Vec::new();
        decoder.decode_line(b"t,a", at(1_000), &mut out);
        assert_eq!(names(&decoder), ["a"], "the time column is no channel");
        decoder.decode_line(b"100,1", at(5_000), &mut out);
        // The arrival is a little off the device's step: it is not used.
        decoder.decode_line(b"102,2", at(5_000 + 2 * scale + 7), &mut out);
        assert_eq!(out[0].time, at(5_000));
        assert_eq!(
            out[1].time,
            at(5_000 + 2 * scale),
            "later arrival is ignored"
        );
    }
}

#[test]
fn fractional_seconds_and_bad_device_times_are_handled() {
    let mut decoder = LineDecoder::new(LineDecoderConfig {
        delimiter: b',',
        time: TimeSource::Column(TimeUnit::Seconds),
    });
    let mut out = Vec::new();
    decoder.decode_line(b"1.5,10", at(0), &mut out);
    decoder.decode_line(b"2.25,11", at(0), &mut out);
    decoder.decode_line(b"abc,12", at(0), &mut out);
    decoder.decode_line(b",13", at(0), &mut out);
    decoder.decode_line(b"inf,14", at(0), &mut out);
    assert_eq!(out.len(), 2);
    assert_eq!(out[1].time, at(750_000_000));
    assert_eq!(
        decoder.stats().bad_lines,
        3,
        "a time that is not a finite number refuses the line"
    );
    // A line of only a time column has no channel.
    let mut decoder = LineDecoder::new(LineDecoderConfig {
        delimiter: b',',
        time: TimeSource::Column(TimeUnit::Seconds),
    });
    decode(&mut decoder, &["1"], 0);
    assert!(decoder.channels().is_none());
    assert_eq!(decoder.stats().bad_lines, 1);
}

/// Decodes the header `t_ms,a` and then every `(device ms, arrival ns)`
/// of `lines` as a data line, and returns the decoder with the sample
/// times in nanoseconds.
fn timed_run(lines: &[(i64, i64)]) -> (LineDecoder, Vec<i64>) {
    let mut decoder = device_decoder();
    let mut out = Vec::new();
    decoder.decode_line(b"t_ms,a", at(0), &mut out);
    for (device, arrival) in lines {
        decoder.decode_line(format!("{device},1").as_bytes(), at(*arrival), &mut out);
    }
    let times = out.iter().map(|sample| sample.time.as_nanos()).collect();
    (decoder, times)
}

#[test]
fn one_corrupted_device_time_is_refused_and_moves_nothing_after_it() {
    // A 100 Hz board in ms, arrival = device + 5 s; `19100` reads `99100`.
    let lines: Vec<(i64, i64)> = (0..30_i64)
        .map(|n| {
            let device = 19_000 + 10 * n;
            let shown = if n == 10 { 99_100 } else { device };
            (shown, (device + 5_000) * MS)
        })
        .collect();
    let (decoder, times) = timed_run(&lines);
    assert_eq!(decoder.stats().time_jumps, 1);
    assert_eq!(decoder.stats().restarts, 0);
    assert_eq!(times.len(), 29, "the corrupted line gives no sample");
    for (time, (_, arrival)) in times.iter().zip(
        lines
            .iter()
            .enumerate()
            .filter_map(|(n, line)| (n != 10).then_some(line)),
    ) {
        assert!(
            (time - arrival).abs() <= 10 * MS,
            "{time} against {arrival}"
        );
    }
}

#[test]
fn a_clock_set_forward_for_good_is_followed_after_three_lines() {
    // Good for 20 lines, then the device clock is set 80 s forward.
    let lines: Vec<(i64, i64)> = (0..40_i64)
        .map(|n| {
            let arrival = 10_000 + 10 * n;
            let device = if n < 20 { arrival } else { arrival + 80_000 };
            (device, arrival * MS)
        })
        .collect();
    let (decoder, times) = timed_run(&lines);
    assert_eq!(decoder.stats().time_jumps, 2, "the first two are refused");
    assert_eq!(
        decoder.stats().restarts,
        1,
        "the third is taken as a restart"
    );
    assert_eq!(times.len(), 38);
    let arrivals: Vec<i64> = lines[22..].iter().map(|line| line.1).collect();
    assert_eq!(
        times[20..],
        arrivals[..],
        "the third and later at their arrival"
    );
}

#[test]
fn a_steady_100_ppm_drift_over_a_day_refuses_nothing() {
    // One line a second for 24 h; the device runs 100 ppm fast.
    let lines: Vec<(i64, i64)> = (0..86_400_i64)
        .map(|n| {
            let arrival = 1_000 * n;
            (arrival + arrival / 10_000, arrival * MS)
        })
        .collect();
    let (decoder, times) = timed_run(&lines);
    assert_eq!(times.len(), lines.len());
    assert_eq!(decoder.stats().time_jumps, 0);
    assert_eq!(decoder.stats().restarts, 0);
}

#[test]
fn lines_that_arrive_in_bursts_are_not_jumps() {
    // Five lines at one arrival every 50 ms, their device times 10 ms apart.
    let lines: Vec<(i64, i64)> = (0..1_000_i64)
        .map(|n| (10 * n, (n / 5) * 50 * MS))
        .collect();
    let (decoder, times) = timed_run(&lines);
    assert_eq!(times.len(), lines.len());
    assert_eq!(decoder.stats().time_jumps, 0);
}

#[test]
fn a_device_time_corrupted_backwards_costs_two_good_lines_and_then_is_exact() {
    // As the forward case, but `19100` reads `11100`: a restart, then the
    // good lines look like a jump ahead of it until the third confirms.
    let lines: Vec<(i64, i64)> = (0..30_i64)
        .map(|n| {
            let device = 19_000 + 10 * n;
            let shown = if n == 10 { 11_100 } else { device };
            (shown, (device + 5_000) * MS)
        })
        .collect();
    let (decoder, times) = timed_run(&lines);
    assert_eq!(decoder.stats().restarts, 2);
    assert_eq!(decoder.stats().time_jumps, 2, "two good lines refused");
    assert_eq!(times.len(), 28);
    let arrivals: Vec<i64> = lines
        .iter()
        .enumerate()
        .filter(|(n, _)| *n != 11 && *n != 12)
        .map(|(_, line)| line.1)
        .collect();
    assert_eq!(times, arrivals, "every taken line is at device + 5 s");
}

#[test]
fn a_good_line_between_jumps_starts_the_count_again() {
    // Two corrupted lines, a good one, two more: no clock was set.
    let mut lines: Vec<(i64, i64)> = (0..10_i64)
        .map(|n| (1_000 + 10 * n, (1_000 + 10 * n) * MS))
        .collect();
    for (n, shown) in [
        (10_i64, 90_000_i64),
        (11, 90_010),
        (12, 1_120),
        (13, 90_030),
        (14, 90_040),
        (15, 1_150),
    ] {
        lines.push((shown, (1_000 + 10 * n) * MS));
    }
    let (decoder, times) = timed_run(&lines);
    assert_eq!(decoder.stats().time_jumps, 4);
    assert_eq!(decoder.stats().restarts, 0);
    assert_eq!(times.len(), 12);
}

#[test]
fn a_device_restart_maps_to_its_arrival_and_never_before_the_previous_sample() {
    // 4990, 5000, 5010 ms, then the board is reset: 10, 20, 30 ms.
    let first = 5_000_000_000;
    let reset = first + 3_000 * MS;
    let mut decoder = device_decoder();
    let times = device_times(
        &mut decoder,
        &[
            ("t_ms,a", first),
            ("4990,1", first),
            ("5000,2", first + 10 * MS),
            ("5010,3", first + 20 * MS),
            ("10,4", reset),
            ("20,5", reset + 10 * MS),
            ("30,6", reset + 20 * MS),
        ],
    );
    assert_eq!(decoder.stats().restarts, 1);
    assert_eq!(decoder.stats().time_reversals, 0);
    assert_eq!(
        times,
        [
            first,
            first + 10 * MS,
            first + 20 * MS,
            reset,
            reset + 10 * MS,
            reset + 20 * MS
        ],
        "the 10 maps to its arrival, the 20 to that plus 10 ms"
    );
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "ascending");
    // The reset arrives before the previous sample's time (a burst): it
    // is held at that time, never earlier.
    let mut burst = device_decoder();
    let times = device_times(
        &mut burst,
        &[
            ("t_ms,a", first),
            ("4990,1", first),
            ("5500,2", first),
            ("10,3", first),
            ("20,4", first),
        ],
    );
    assert_eq!(burst.stats().restarts, 1);
    assert_eq!(
        times,
        [first, first + 510 * MS, first + 510 * MS, first + 520 * MS]
    );
}

#[test]
fn a_step_back_of_200_ms_is_a_reversal_not_a_restart() {
    let first = 5_000_000_000;
    let mut decoder = device_decoder();
    let times = device_times(
        &mut decoder,
        &[
            ("t_ms,a", first),
            ("1000,1", first),
            ("800,2", first),
            ("1100,3", first),
        ],
    );
    assert_eq!(decoder.stats().time_reversals, 1);
    assert_eq!(decoder.stats().restarts, 0);
    assert_eq!(
        times,
        [first, first - 200 * MS, first + 100 * MS],
        "passed through"
    );
    // Exactly the threshold is still a reversal; one nanosecond more is a restart.
    let mut edge = device_decoder();
    let _ = device_times(
        &mut edge,
        &[("t_ms,a", first), ("2000,1", first), ("1000,2", first)],
    );
    assert_eq!((edge.stats().time_reversals, edge.stats().restarts), (1, 0));
    let mut over = device_decoder();
    let _ = device_times(
        &mut over,
        &[("t_ms,a", first), ("2000,1", first), ("999,2", first)],
    );
    assert_eq!((over.stats().time_reversals, over.stats().restarts), (0, 1));
}

#[test]
fn a_device_time_that_goes_backwards_is_passed_through_and_counted() {
    let mut decoder = LineDecoder::new(LineDecoderConfig {
        delimiter: b',',
        time: TimeSource::Column(TimeUnit::Milliseconds),
    });
    let mut out = Vec::new();
    for line in ["100,1", "110,2", "105,3", "120,4"] {
        decoder.decode_line(line.as_bytes(), at(0), &mut out);
    }
    let times: Vec<i64> = out.iter().map(|s| s.time.as_nanos()).collect();
    assert_eq!(
        times,
        [0, 10_000_000, 5_000_000, 20_000_000],
        "in arrival order, unchanged"
    );
    assert_eq!(decoder.stats().time_reversals, 1);
}

#[test]
fn a_board_restart_starts_a_new_clock_estimate_and_never_mixes_two_clocks() {
    let mut decoder = device_decoder();
    let mut out = Vec::new();
    let mut feed = |decoder: &mut LineDecoder, device_ms: i64, arrival_ms: i64| {
        let line = format!("{device_ms},1");
        decoder.decode_line(line.as_bytes(), at((arrival_ms + 1) * MS), &mut out);
    };
    // The header, then 150 s of a clock that is right (lines every 100 ms,
    // 1 ms of latency).
    decoder.decode_line(b"t_ms,a", at(0), &mut Vec::new());
    for line in 0..1_500_i64 {
        feed(&mut decoder, line * 100, line * 100);
    }
    let before = decoder.clock_report();
    assert!(before.windows >= 6, "{before:?}");
    assert!(before.drift_ppb.unwrap().abs() < 1_000_000, "{before:?}");
    // The board restarts: its clock begins at 0 again, 150 s into the
    // session (an offset of 150 s between the two clocks).
    for line in 0..30_i64 {
        feed(&mut decoder, line * 100, 150_000 + line * 100);
    }
    assert_eq!(decoder.stats().restarts, 1);
    let after = decoder.clock_report();
    assert_eq!(
        (after.drift_ppb, after.offset_ns),
        (None, None),
        "forgotten: {after:?}"
    );
    assert_eq!(after.windows, 0);
    // A minute and more later there is an estimate again, of the new clock
    // alone: no 150 s step in it.
    for line in 30..1_000_i64 {
        feed(&mut decoder, line * 100, 150_000 + line * 100);
    }
    let report = decoder.clock_report();
    assert!(report.windows >= 6, "{report:?}");
    assert!(report.drift_ppb.unwrap().abs() < 1_000_000, "{report:?}");
    // The change since the new estimate began: nothing, not the 150 s
    // between the two clocks.
    assert!(report.offset_ns.unwrap().abs() < 2 * MS, "{report:?}");
}

#[test]
fn host_time_has_no_restarts() {
    let mut decoder = LineDecoder::default();
    let mut out = Vec::new();
    for (line, arrival) in [("a", 10), ("1", 10), ("2", 5), ("3", 0)] {
        decoder.decode_line(line.as_bytes(), at(arrival), &mut out);
    }
    assert_eq!(decoder.stats().restarts, 0);
}
