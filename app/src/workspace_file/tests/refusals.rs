//! # Workspace File: Tests of What Is Refused
//!
//! The files that do not open, each with words that name what is wrong.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/tests/refusals.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | versions, counts over a cap, ids that repeat or run too far, names nothing knows |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`WorkspaceDocument::from_json`]; [`super::minimal`], [`super::refusal`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn a_newer_version_is_refused() {
    let text = minimal("").replace("\"format_version\": 1", "\"format_version\": 2");
    let error = WorkspaceDocument::from_json(&text).unwrap_err();
    assert_eq!(error, WorkspaceFileError::NewerVersion(2));
    assert_eq!(
        error.to_string(),
        "it was made by a newer Octant (format 2)"
    );
}

#[test]
fn a_missing_or_zero_version_is_not_a_workspace() {
    let missing = minimal("").replace("\"format_version\": 1,", "");
    let zero = minimal("").replace("\"format_version\": 1", "\"format_version\": 0");
    for text in [missing, zero, "not json".to_owned(), "[]".to_owned()] {
        let error = WorkspaceDocument::from_json(&text).unwrap_err();
        assert!(matches!(error, WorkspaceFileError::Invalid(_)), "{text}");
        assert!(error
            .to_string()
            .starts_with("it is not an Octant workspace ("));
    }
}

#[test]
fn a_bad_channel_id_is_refused_with_the_id() {
    let text = minimal("").replace(
        r#""channels": []"#,
        r#""channels": [{ "id": "a//b", "trace": 0 }]"#,
    );
    let error = WorkspaceDocument::from_json(&text).unwrap_err();
    assert!(error.to_string().contains("a//b"), "{error}");
}

#[test]
fn an_unknown_width_is_refused_naming_the_channel() {
    let text = minimal("").replace(
        r#""channels": [],"#,
        r#""channels": [{ "id": "a/x", "trace": 2, "width": "huge" }],"#,
    );
    let message = refusal(&text);
    assert!(
        message.contains(r#""a/x""#) && message.contains("huge"),
        "{message}"
    );
}

#[test]
fn a_color_that_is_not_hex_is_refused() {
    for bad in ["red", "#12345", "#1234567", "#gggggg"] {
        let text = minimal("").replace(
            r#""channels": [],"#,
            &format!(r#""channels": [{{ "id": "a/x", "trace": 0, "color": "{bad}" }}],"#),
        );
        assert!(WorkspaceDocument::from_json(&text).is_err(), "{bad}");
    }
}

/// A document with `views` plots, `sources` recordings and `entries`
/// channel entries; the first plot lists `listed` channel ids.
fn counted(views: usize, sources: usize, entries: usize, listed: usize) -> String {
    use std::fmt::Write;
    // Written straight into one string: a million entries through serde
    // values or small allocations each would make the test slow.
    let mut text = String::from(r#"{ "format_version": 1, "sources": ["#);
    for n in 0..sources {
        let _ = write!(
            text,
            r#"{}{{ "name": "s{n}", "path": "/d/s{n}.csv" }}"#,
            if n > 0 { "," } else { "" }
        );
    }
    text.push_str(r#"], "channels": ["#);
    for n in 0..entries {
        let _ = write!(
            text,
            r#"{}{{ "id": "a/c{n}", "trace": 0 }}"#,
            if n > 0 { "," } else { "" }
        );
    }
    text.push_str(r#"], "views": ["#);
    for id in 1..=views {
        let _ = write!(
            text,
            r#"{}{{ "id": {id}, "title": "Plot {id}", "kind": "plot", "channels": ["#,
            if id > 1 { "," } else { "" }
        );
        if id == 1 {
            for n in 0..listed {
                let _ = write!(text, r#"{}"a/c{n}""#, if n > 0 { "," } else { "" });
            }
        }
        text.push_str("] }");
    }
    text.push_str(r#"], "active_view": 1 }"#);
    text
}

/// The million-entry case alone: parsing two such files costs about ten
/// seconds in the debug gate, so it runs only on request
/// (`cargo test -p octant -- --ignored channel_entry_cap`).
#[test]
#[ignore = "slow: two million-entry files"]
fn the_channel_entry_cap_refuses_one_over_and_accepts_the_cap() {
    // The million-entry text is built once; the one-over case is that text
    // with one more entry, and each is parsed once.
    let at_cap = counted(1, 0, MAX_CHANNELS, 0);
    let one_over = at_cap.replacen(
        r#"], "views""#,
        r#", { "id": "a/extra", "trace": 0 }], "views""#,
        1,
    );
    assert!(one_over.len() > at_cap.len());
    let message = refusal(&one_over);
    assert!(
        message.contains("more than 1\u{202F}000\u{202F}000 channel entries"),
        "{message}"
    );
    assert!(WorkspaceDocument::from_json(&at_cap).is_ok());
}

#[test]
fn each_other_count_cap_refuses_one_over_naming_it_and_accepts_the_cap() {
    let cases = [
        (counted(MAX_VIEWS + 1, 0, 0, 0), "more than 256 views"),
        (
            counted(1, 0, 0, MAX_VIEW_CHANNELS + 1),
            "more than 4\u{202F}096 channels in one view",
        ),
        (
            counted(1, MAX_SOURCES + 1, 0, 0),
            "more than 256 recordings",
        ),
    ];
    for (text, said) in &cases {
        let message = refusal(text);
        assert!(message.contains(said), "{message}");
    }
    for text in [
        counted(MAX_VIEWS, 0, 0, 0),
        counted(1, 0, 0, MAX_VIEW_CHANNELS),
        counted(1, MAX_SOURCES, 0, 0),
    ] {
        assert!(WorkspaceDocument::from_json(&text).is_ok());
    }
}

#[test]
fn a_view_id_beyond_the_bound_is_refused_naming_the_view() {
    let text = minimal("").replace(r#""id": 1,"#, r#""id": 18446744073709551615,"#);
    let message = refusal(&text);
    assert!(
        message.contains("Plot 1") && message.contains("out of range"),
        "{message}"
    );
    let bound = minimal("").replace(r#""id": 1,"#, r#""id": 1000000,"#);
    assert!(
        WorkspaceDocument::from_json(&bound).is_ok(),
        "the bound itself is fine"
    );
}

#[test]
fn a_view_id_used_twice_is_refused() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": [] }, { "id": 1, "title": "Again", "kind": "plot", "channels": [] }]"#,
    );
    assert!(refusal(&text).contains("view id 1 appears twice"));
}

#[test]
fn a_source_name_used_twice_is_refused() {
    let text = minimal("").replace(
        r#""sources": []"#,
        r#""sources": [{ "name": "a", "path": "/x/a.csv" }, { "name": "a", "path": "/y/a.csv" }]"#,
    );
    assert!(refusal(&text).contains(r#"source name "a" appears twice"#));
}

#[test]
fn a_channel_listed_twice_is_refused() {
    let text = minimal("").replace(
        r#""channels": [],"#,
        r#""channels": [{ "id": "a/x", "trace": 0 }, { "id": "a/x", "trace": 1 }],"#,
    );
    assert!(refusal(&text).contains(r#"channel "a/x" appears twice"#));
}

#[test]
fn a_trace_out_of_range_is_refused() {
    for trace in ["70000", "18446744073709551615"] {
        let text = minimal("").replace(
            r#""channels": [],"#,
            &format!(r#""channels": [{{ "id": "a/x", "trace": {trace} }}],"#),
        );
        assert!(
            refusal(&text).contains(&format!(r#"trace {trace} of "a/x" is out of range"#)),
            "{trace}"
        );
    }
    let at_limit = minimal("").replace(
        r#""channels": [],"#,
        r#""channels": [{ "id": "a/x", "trace": 65535 }],"#,
    );
    assert!(WorkspaceDocument::from_json(&at_limit).is_ok());
}

#[test]
fn a_broken_view_of_a_known_kind_fails_the_file() {
    let text = minimal("").replace(r#""channels": [] }]"#, r#""channels": 7 }]"#);
    assert!(matches!(
        WorkspaceDocument::from_json(&text),
        Err(WorkspaceFileError::Invalid(_))
    ));
}
