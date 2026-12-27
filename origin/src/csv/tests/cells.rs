//! # Tests of the Text and Its Cells
//!
//! The encodings, the header line, the delimiters, quotes and decimal commas of
//! a file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/tests/cells.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | what a cell is, whatever the program that wrote the file |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::text`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn delimiters_quotes_and_crlf_are_handled() {
    let result = run("time;\"a; b\";c\r\n1;\"x \"\"q\"\"\";2\r\n2;y;3\r\n");
    assert_eq!(result.channels.len(), 2);
    assert_eq!(result.channels[0].id().as_str(), "src/a_b");
    assert_eq!(result.channels[0].value(0), Some(Value::Text("x \"q\"")));
    assert_eq!(result.channels[1].value(1), Some(Value::Integer(3)));
}

#[test]
fn a_quoted_delimiter_is_not_counted_and_a_tie_prefers_a_comma() {
    let labels = |header: &str| -> Vec<String> {
        let channels = run(&format!("{header}\n0\n")).channels;
        channels.iter().map(|c| c.label().to_owned()).collect()
    };
    assert_eq!(labels("time,\"temp;avg\""), ["temp;avg"]);
    assert_eq!(labels("a,b;c"), ["b;c"]);
    assert_eq!(labels("a;b\tc"), ["b\tc"]);
    assert_eq!(labels("a\tb\tc;d"), ["b", "c;d"]);
    assert_eq!(labels("\"a,b,c\";d"), ["d"]);
}

#[test]
fn a_quote_after_the_start_of_a_field_is_a_character() {
    let result = run("time,3\" pipe,note\n1,2.5,a 5\" bolt\n2,3.5, \"b, c\"\n");
    let labels: Vec<&str> = result.channels.iter().map(Channel::label).collect();
    assert_eq!(labels, ["3\" pipe", "note"]);
    assert_eq!(result.channels[0].value(1), Some(Value::Float(3.5)));
    assert_eq!(result.channels[1].value(0), Some(Value::Text("a 5\" bolt")));
    assert_eq!(result.channels[1].value(1), Some(Value::Text("b, c")));
}

#[test]
fn an_exported_label_with_a_semicolon_imports_back() {
    let channel = Channel::float(
        ChannelId::parse("src/temp_avg").unwrap(),
        [
            (Timestamp::from_nanos(1), 1.5),
            (Timestamp::from_nanos(2), 2.5),
        ],
    )
    .with_label("temp;avg");
    let mut bytes = Vec::new();
    export(&[&channel], None, &mut bytes, &mut |_, _| true).unwrap();
    let back = import(&bytes, &CsvOptions::new("src")).unwrap();
    assert_eq!(back.channels.len(), 1);
    assert_eq!(back.channels[0].id(), channel.id());
    assert_eq!(back.channels[0].label(), "temp;avg");
    assert_eq!(back.channels[0].value(1), Some(Value::Float(2.5)));
}

#[test]
fn decimal_commas_are_read_with_another_delimiter() {
    let result = run("time;pressure [bar];note\n0;1,25;a,b\n1;-2,5;c\n2,5;3;d\n");
    assert_eq!(result.channels[0].value_type(), ValueType::Float);
    assert_eq!(result.channels[0].value(1), Some(Value::Float(-2.5)));
    assert_eq!(result.rows, 3, "the time 2,5 reads as 2.5 s");
    assert_eq!(
        result.channels[1].value(0),
        Some(Value::Text("a,b")),
        "text keeps its comma"
    );
}

#[test]
fn commas_stay_delimiters_in_comma_separated_files() {
    let result = run("time,a\n0,1\n1,2\n");
    assert_eq!(result.channels[0].value(1), Some(Value::Integer(2)));
}

#[test]
fn utf16_files_are_decoded() {
    let text = "time,a\n0,1\n1,2\n";
    let mut little = vec![0xFF, 0xFE];
    little.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    let mut big = vec![0xFE, 0xFF];
    big.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    for bytes in [little, big] {
        let result = import(&bytes, &CsvOptions::new("t")).unwrap();
        assert_eq!(result.rows, 2);
        assert_eq!(result.channels[0].value(1), Some(Value::Integer(2)));
    }
}

#[test]
fn a_file_saved_by_excel_on_windows_keeps_its_units() {
    let result = import(b"time,temp [\xB0C]\r\n1,20\r\n", &CsvOptions::new("s")).unwrap();
    assert_eq!(result.channels[0].label(), "temp");
    assert_eq!(result.channels[0].unit(), Some("°C"));
}

#[test]
fn comment_and_blank_lines_before_the_header_are_skipped() {
    let result = run("# recorded by a rig\n\n  # indented comment\ntime,x\n1,10\n2,20\n");
    assert_eq!(result.rows, 2);
    assert_eq!(result.channels.len(), 1);
    assert_eq!(result.channels[0].id().as_str(), "src/x");
    assert_eq!(result.channels[0].value(1), Some(Value::Integer(20)));
}
