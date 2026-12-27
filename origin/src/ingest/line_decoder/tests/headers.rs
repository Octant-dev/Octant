//! # Tests of the Headers of a Stream
//!
//! What a header line names, when it comes first, late, again, or differs from
//! the one before.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/line_decoder/tests/headers.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | names, labels and units of a header, and headers after the first |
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
use crate::ChannelId;
use std::collections::HashSet;

#[test]
fn a_live_header_gives_names_and_units_as_a_csv_header_does() {
    let mut decoder = device_decoder();
    decode(
        &mut decoder,
        &["t_ms,lat [ns],load [%],temp (C),plain, odd name [ ]"],
        0,
    );
    assert_eq!(
        names(&decoder),
        ["lat", "load", "temp", "plain", "odd_name"]
    );
    let units = &decoder.channels().unwrap().units;
    let units: Vec<Option<&str>> = units.iter().map(Option::as_deref).collect();
    assert_eq!(
        units,
        [Some("ns"), Some("%"), Some("C"), None, None],
        "device time takes t_ms; an empty unit is no unit, and its text stays in the name"
    );
    assert_eq!(decoder.stats().headers, 1);
}

#[test]
fn a_text_line_is_a_header_and_gives_no_samples() {
    let mut decoder = LineDecoder::default();
    let samples = decode(&mut decoder, &["temp, pressure", "1,2"], 0);
    assert_eq!(names(&decoder), ["temp", "pressure"]);
    assert_eq!(values(&samples), [(0, 1.0), (1, 2.0)]);
    assert_eq!(decoder.stats().samples, 2);
}

#[test]
fn a_late_header_with_the_same_width_names_channels_learned_from_data() {
    let mut decoder = LineDecoder::default();
    let _ = decode(&mut decoder, &["1,2", "3,4"], 0);
    assert_eq!(names(&decoder), ["ch1", "ch2"]);
    assert_eq!(decoder.take_relabel(), None);
    let samples = decode(&mut decoder, &["lat [ns],load [%]", "5,6"], 0);
    assert_eq!(names(&decoder), ["lat", "load"]);
    assert_eq!(
        decoder.take_relabel(),
        Some(ChannelNames {
            names: vec!["lat".to_owned(), "load".to_owned()],
            labels: vec!["lat".to_owned(), "load".to_owned()],
            units: vec![Some("ns".to_owned()), Some("%".to_owned())],
        })
    );
    assert_eq!(decoder.take_relabel(), None, "once");
    assert_eq!(values(&samples), [(0, 5.0), (1, 6.0)], "data goes on");
    let stats = decoder.stats();
    assert_eq!((stats.headers, stats.bad_lines, stats.bad_cells), (1, 0, 0));
    // A header of another width is a bad line.
    let mut other = LineDecoder::default();
    let _ = decode(&mut other, &["1,2", "3,4"], 0);
    let _ = decode(&mut other, &["a,b,c"], 0);
    assert_eq!(names(&other), ["ch1", "ch2"]);
    assert_eq!((other.stats().bad_lines, other.stats().headers), (1, 0));
}

#[test]
fn a_repeated_header_is_ignored_and_another_one_is_read_as_before() {
    let mut decoder = LineDecoder::default();
    let _ = decode(&mut decoder, &["lat [ns],load [%]", "1,2"], 0);
    let before = decoder.stats();
    let samples = decode(&mut decoder, &["lat [ns],load [%]", "3,4"], 0);
    assert_eq!(values(&samples), [(0, 3.0), (1, 4.0)]);
    assert_eq!(decoder.stats().headers, before.headers + 1, "counted");
    assert_eq!(decoder.stats().bad_cells, before.bad_cells, "not bad");
    assert_eq!(decoder.take_relabel(), None, "nothing to rename");
    // Other names, same width: not a header any more; as today its text
    // cells are bad cells and the names stay.
    let _ = decode(&mut decoder, &["x,y"], 0);
    assert_eq!(names(&decoder), ["lat", "load"]);
    assert_eq!(decoder.stats().bad_cells, before.bad_cells + 2);
}

#[test]
fn header_names_become_valid_unique_channel_segments() {
    let mut decoder = LineDecoder::default();
    decode(&mut decoder, &["a/b,..,my sensor,température,x,x,x_2,."], 0);
    let known = names(&decoder).to_vec();
    assert_eq!(
        known,
        [
            "a_b",
            "column",
            "my_sensor",
            "temp_rature",
            "x",
            "x_2",
            "x_2_2",
            "column_2"
        ]
    );
    for name in &known {
        assert!(ChannelId::parse(&format!("live/{name}")).is_ok(), "{name}");
    }
    let long = "n".repeat(500);
    let mut decoder = LineDecoder::default();
    decode(&mut decoder, &[&format!("{long},{long}")], 0);
    let known = names(&decoder);
    assert_eq!(known[0].len(), MAX_NAME_LEN);
    assert_eq!(
        known[1],
        format!("{}_2", "n".repeat(MAX_NAME_LEN - 2)),
        "the suffix stays within the limit"
    );
}

#[test]
fn a_header_in_windows_1252_keeps_its_units() {
    let line = Line::new(b"temp [\xB0C], t [\xB5s] ", LineDecoderConfig::default());
    let named = line.channels();
    assert_eq!(named.labels, ["temp", "t"]);
    assert_eq!(named.units, [Some("°C".to_owned()), Some("µs".to_owned())]);
}

#[test]
fn a_header_is_named_the_same_by_a_file_and_by_a_live_source() {
    let long = "L".repeat(70);
    let header =
        format!("Temp Sensor [C],a,a_2,a,__x__,...,{long},µ,温度 (K),Speed (km/h),speed,???,")
            .trim_end_matches(',')
            .to_owned();
    let csv = crate::csv::import(
        format!("time,{header}\n0,{}\n", ["1"; 12].join(",")).as_bytes(),
        &crate::csv::CsvOptions::new("src"),
    )
    .unwrap();
    let mut decoder = device_decoder();
    let _ = device_times(&mut decoder, &[(&format!("t_ms,{header}"), 0)]);
    let ids: Vec<String> = csv
        .channels
        .iter()
        .map(|channel| channel.id().as_str().trim_start_matches("src/").to_owned())
        .collect();
    let labels: Vec<&str> = csv.channels.iter().map(crate::Channel::label).collect();
    assert_eq!(names(&decoder), ids);
    assert_eq!(decoder.channels().unwrap().labels, labels);
    assert_eq!(decoder.channels().unwrap().units.len(), ids.len());
    assert_eq!(ids[0], "temp_sensor");
    assert_eq!(labels[0], "Temp Sensor");
    let distinct: HashSet<&String> = ids.iter().collect();
    assert_eq!(
        distinct.len(),
        ids.len(),
        "a, a_2, a are three ids: {ids:?}"
    );
}

#[test]
fn nan_and_inf_read_as_numbers_so_such_a_line_is_not_a_header() {
    let mut decoder = LineDecoder::default();
    let samples = decode(&mut decoder, &["nan,inf", "nan,inf"], 0);
    assert_eq!(names(&decoder), ["ch1", "ch2"]);
    assert!(samples.is_empty());
    assert_eq!(decoder.stats().bad_cells, 4);
}
