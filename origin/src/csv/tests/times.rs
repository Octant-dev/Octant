//! # Tests of the Time Column
//!
//! Which column is the time, its unit, and the times written in it, as numbers
//! and as dates.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/tests/times.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the column by its name; units by header and by size; exact decimals; dates, offsets and what is refused |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::times`], [`super::super::iso8601`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn the_time_column_is_found_by_name_or_is_the_first() {
    let time_of = |header: &str| run(&format!("{header}\n5,6,7\n")).time_column;
    assert_eq!(time_of("a,b,c"), "a", "no name matches: the first column");
    assert_eq!(time_of("a,T,c"), "T");
    assert_eq!(time_of("a,t [s],c"), "t [s]");
    assert_eq!(time_of("a,Elapsed Time,c"), "Elapsed Time");
    assert_eq!(time_of("a,uptime,c"), "uptime");
    assert_eq!(time_of("a,update,c"), "a", "an update is not a time");
    assert_eq!(time_of("a,b,Date"), "Date");
    assert_eq!(time_of("b,tx,c"), "b", "a word that starts with t");
    assert_eq!(time_of("b,T_amb,c"), "b", "a temperature");
}

#[test]
fn a_header_that_is_a_time_comes_before_one_that_only_has_the_word() {
    let time_of = |header: &str| run(&format!("{header}\n5,6,7\n")).time_column;
    assert_eq!(time_of("update_rate,cpu_time,time"), "time");
    assert_eq!(time_of("uptime,gps time,Timestamp (ms)"), "Timestamp (ms)");
    assert_eq!(time_of("cpu_time,t_ms,x"), "t_ms");
    assert_eq!(time_of("T,x,time_s"), "time_s", "T is a temperature here");
    assert_eq!(time_of("uptime,Elapsed Time,x"), "Elapsed Time");
    assert_eq!(time_of("Status,TimeUS,x"), "TimeUS");
    assert_eq!(time_of("time,x,time_ms"), "time", "the first of equals");
}

#[test]
fn time_units_come_from_the_header_or_the_magnitude() {
    assert_eq!(
        run("time_us,x\n5,1\n").channels[0].times()[0].as_nanos(),
        5_000
    );
    let epoch_ms = run("timestamp,x\n1730000000123,1\n");
    assert_eq!(
        epoch_ms.time_format,
        TimeFormat::Number(TimeUnit::Milliseconds)
    );
    assert_eq!(
        epoch_ms.channels[0].times()[0].as_nanos(),
        1_730_000_000_123_000_000
    );
    let decimal = run("time,x\n1730000000.000000001,1\n");
    assert_eq!(
        decimal.channels[0].times()[0].as_nanos(),
        1_730_000_000_000_000_001
    );
}

#[test]
fn a_unit_is_read_however_the_header_writes_it() {
    let unit_of = |header: &str| run(&format!("{header},x\n5,1\n")).time_format;
    for (headers, unit) in [
        (["time_s", "t [s]", "Time (seconds)"], TimeUnit::Seconds),
        (
            ["time_ms", "timeMs", "Time (milliseconds)"],
            TimeUnit::Milliseconds,
        ),
        (["TimeUS", "t [µs]", "t [μs]"], TimeUnit::Microseconds),
        (["time ns", "time/ns", "t_nanos"], TimeUnit::Nanoseconds),
        (["time", "ms", "times"], TimeUnit::Seconds),
    ] {
        for header in headers {
            assert_eq!(unit_of(header), TimeFormat::Number(unit), "{header}");
        }
    }
}

#[test]
fn numeric_times_refuse_junk_and_values_out_of_range() {
    let read = |unit, text| {
        let time = TimeFormat::Number(unit).read(text);
        time.map(Timestamp::as_nanos)
    };
    let seconds = |text| read(TimeUnit::Seconds, text);
    let nanoseconds = |text| read(TimeUnit::Nanoseconds, text);
    assert_eq!(seconds("1.1234567891"), Some(1_123_456_789));
    assert_eq!(seconds("1.1234567891junk"), None);
    assert_eq!(seconds("1.5x"), None);
    assert_eq!(nanoseconds("-+5"), None);
    assert_eq!(seconds("1e300"), None);
    assert_eq!(nanoseconds("-1e300"), None);
    assert_eq!(seconds("1e3"), Some(1_000_000_000_000));
    assert_eq!(nanoseconds("-9223372036854775808"), Some(i64::MIN));
    assert_eq!(nanoseconds("9223372036854775807"), Some(i64::MAX));
    assert_eq!(nanoseconds("9223372036854775808"), None);
    assert_eq!(nanoseconds("-9223372036854775809"), None);
    let csv = run("time,x\n1e300,1\n2,2\n");
    assert_eq!((csv.rows, csv.skipped_rows), (1, 1));
}

#[test]
fn iso_times_and_offsets_are_read() {
    let result = run("date,x\n2026-11-08T10:00:00Z,1\n2026-11-08 11:00:00.5+01:00,2\n");
    assert_eq!(result.time_format, TimeFormat::Iso8601);
    let times = result.channels[0].times();
    assert_eq!(times[1].as_nanos() - times[0].as_nanos(), 500_000_000);
}

#[test]
fn a_date_and_a_time_of_day_in_two_columns_are_one_time() {
    let expected = |text: &str| parse_iso8601(text).unwrap();
    for body in [
        "Date,x,Time\n2026-11-08,1,14:03:22.125\n2026-11-09,2,00:00\n",
        "Time,x,Date\n14:03:22.125,1,2026-11-08\n00:00,2,2026-11-09\n",
        "Log Date;x;Log Time\n2026-11-08;1;16:03:22,125+02:00\n2026-11-09;2;00:00Z\n",
    ] {
        let result = run(body);
        assert_eq!(result.time_format, TimeFormat::Iso8601, "{body}");
        assert_eq!(result.channels.len(), 1, "the times are no channel: {body}");
        let times = result.channels[0].times();
        assert_eq!(times[0], expected("2026-11-08T14:03:22.125Z"), "{body}");
        assert_eq!(times[1], expected("2026-11-09T00:00:00Z"), "{body}");
    }
    assert_eq!(
        run("Time,x,Date\n01:00,1,2026-11-08\n").time_column,
        "Date and Time"
    );
}

#[test]
fn a_time_of_day_alone_goes_on_over_midnight() {
    let result = run("Time,x\n23:59:59.5,1\n00:00:00.5,2\n12:00,3\n23:00,4\n01:00,5\n");
    assert_eq!(result.time_format, TimeFormat::TimeOfDay);
    let seconds: Vec<i64> = result.channels[0]
        .times()
        .iter()
        .map(|time| time.as_nanos() / 500_000_000)
        .collect();
    let half = |day: i64, hour: i64| (day * 24 + hour) * 7_200;
    let expected = [
        half(1, 0) - 1,
        half(1, 0) + 1,
        half(1, 12),
        half(1, 23),
        half(2, 1),
    ];
    assert_eq!(seconds, expected);
}

#[test]
fn rows_out_of_order_around_midnight_stay_on_their_days() {
    let result = run("Time,x\n23:59:58,1\n00:00:01,2\n23:59:59,3\n00:00:02,4\n");
    let times = result.channels[0].times();
    let length = times[times.len() - 1].as_nanos() - times[0].as_nanos();
    assert_eq!(length, 4_000_000_000, "one midnight, not two");
}

#[test]
fn a_row_without_its_time_of_day_is_left_out() {
    let result = run("Date,Time,x\n2026-11-08,14:03,1\n2026-11-08,,2\n2026-11-08,noon,3\n");
    assert_eq!((result.rows, result.skipped_rows), (1, 2));
}

#[test]
fn a_date_with_no_time_of_day_beside_it_is_its_midnight() {
    let result = run("Date,Time,x\n2026-11-08,morning,1\n2026-11-09,evening,2\n");
    assert_eq!(result.time_column, "Date");
    assert_eq!((result.rows, result.channels.len()), (2, 2));
}

#[test]
fn impossible_iso_dates_and_offsets_are_refused() {
    for text in [
        "2026-02-31",
        "2026-02-29",
        "2100-02-29",
        "2026-04-31",
        "2026-01-01T00:00:00+-1",
        "2026-01-01T00:00:00+99:99",
        "2026-01-01T00:00:00+24:00",
        "2026-01-01T00:00:00+01:60",
        "2026-01-01T00:00:00+0a",
        "2026-01-01T00:00:00+01:0:0",
        "2026-01-01T12:30.5",
    ] {
        assert_eq!(parse_iso8601(text), None, "{text}");
    }
    for text in [
        "2024-02-29",
        "2000-02-29",
        "2026-12-31",
        "2026-01-01T00:00:00+23:59",
        "2026-01-01T00:00:00-0130",
        "2026-01-01T00:00:00+01",
    ] {
        assert!(parse_iso8601(text).is_some(), "{text}");
    }
    let csv = run("date,x\n2026-03-01T00:00:00Z,1\n2026-02-31T00:00:00Z,2\n");
    assert_eq!((csv.rows, csv.skipped_rows), (1, 1));
}

/// Inverse of `days_from_civil`, for the round-trip test.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

proptest! {
    /// Decimal seconds convert to nanoseconds exactly.
    #[test]
    fn decimal_seconds_are_exact(whole in 0_i64..4_000_000_000, nanos in 0_i64..1_000_000_000) {
        let time = TimeFormat::Number(TimeUnit::Seconds).read(&format!("{whole}.{nanos:09}"));
        prop_assert_eq!(time.map(Timestamp::as_nanos), Some(whole * 1_000_000_000 + nanos));
    }

    /// ISO dates agree with the day count.
    #[test]
    fn iso_dates_round_trip(days in -100_000_i64..100_000) {
        let (y, m, d) = civil_from_days(days);
        let text = format!("{y:04}-{m:02}-{d:02}");
        prop_assume!((0..=9999).contains(&y));
        prop_assert_eq!(parse_iso8601(&text).map(Timestamp::as_nanos), Some(days * 86_400_000_000_000));
    }
}
