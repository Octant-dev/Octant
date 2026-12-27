//! # Workspace File: Tests of the Plots
//!
//! What a file says of a plot: the ranges, the hidden channels, the rows, the
//! colors, the stacking and its own time.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/tests/plots.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | each setting goes and comes back, writes nothing at its default, and is refused or dropped when wrong |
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
use crate::state::Rgb;

/// A one-plot document whose plot shows `a/x` with `ranges` in JSON.
fn with_ranges(ranges: &str) -> String {
    minimal("").replace(
        r#""channels": [] }]"#,
        &format!(r#""channels": ["a/x"], "ranges": {ranges} }}]"#),
    )
}

#[test]
fn a_manual_range_round_trips_and_no_range_writes_no_key() {
    let text = with_ranges(r#"{ "a/x": { "low": 0.0, "high": 10.0 } }"#);
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let written = document.to_json();
    assert!(written.contains(r#""ranges""#), "{written}");
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
    let none = WorkspaceDocument::from_json(&with_ranges("{}"))
        .unwrap()
        .to_json();
    assert!(!none.contains("ranges"), "{none}");
}

#[test]
fn a_bad_range_is_refused_naming_the_channel() {
    for range in [
        r#"{ "low": 5.0, "high": 1.0 }"#,
        r#"{ "low": 1.0, "high": 1.0 }"#,
    ] {
        let message = refusal(&with_ranges(&format!(r#"{{ "a/x": {range} }}"#)));
        assert!(message.contains(r#""a/x""#), "{message}");
    }
}

#[test]
fn a_range_for_a_channel_the_plot_does_not_show_is_dropped() {
    let text = with_ranges(
        r#"{ "a/x": { "low": 0.0, "high": 1.0 }, "a/y": { "low": 0.0, "high": 1.0 } }"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert_eq!(plot.ranges.len(), 1);
    assert!(plot.ranges.contains_key(&channel("a/x")));
}

#[test]
fn hidden_channels_round_trip_and_none_writes_no_key() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/x", "a/y"], "hidden": ["a/y"] }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert!(plot.hidden.contains(&channel("a/y")));
    let written = document.to_json();
    assert!(written.contains(r#""hidden""#), "{written}");
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
    let none = WorkspaceDocument::from_json(&minimal(""))
        .unwrap()
        .to_json();
    assert!(!none.contains("hidden"), "{none}");
}

#[test]
fn a_hidden_channel_the_plot_does_not_show_is_dropped() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/x"], "hidden": ["a/x", "a/z"] }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert_eq!(plot.hidden.len(), 1);
    assert!(plot.hidden.contains(&channel("a/x")));
}

#[test]
fn a_bar_chart_round_trips_and_cards_write_no_key() {
    use crate::state::views::{ReadoutsLook, ReadoutsView};
    let mut document = WorkspaceDocument::from_json(&minimal("")).unwrap();
    document.views[0].kind = ViewKind::Readouts(ReadoutsView::default());
    assert!(!document.to_json().contains("look"));
    document.views[0].kind = ViewKind::Readouts(ReadoutsView {
        look: ReadoutsLook::Chart,
        ..ReadoutsView::default()
    });
    let written = document.to_json();
    assert!(written.contains(r#""look": "chart""#), "{written}");
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
}

#[test]
fn a_filled_plot_round_trips_and_off_writes_no_key() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/x"], "fill": true }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert!(document.views[0].kind.plot().unwrap().fill);
    let written = document.to_json();
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
    let off = WorkspaceDocument::from_json(&minimal(""));
    let off = off.unwrap().to_json();
    assert!(!off.contains("fill"), "{off}");
}

#[test]
fn show_samples_round_trips_and_off_writes_no_key() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/x"], "show_samples": true }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert!(plot.show_samples);
    let written = document.to_json();
    assert!(written.contains(r#""show_samples""#), "{written}");
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
    let off = WorkspaceDocument::from_json(&minimal(""))
        .unwrap()
        .to_json();
    assert!(!off.contains("show_samples"), "{off}");
}

#[test]
fn colors_legend_and_hover_round_trip_and_defaults_write_nothing() {
    use crate::state::views::{HoverInfo, Marker};
    let text = minimal("")
        .replace(
            r#""channels": [],"#,
            r##""channels": [{ "id": "a/x", "trace": 0, "color": "#9FC89A" },
                             { "id": "a/v", "trace": 1 }],"##,
        )
        .replace(
            r#""channels": [] }]"#,
            r##""channels": ["a/x", "a/v"],
                "legend": { "names": false, "marker": "dot" }, "hover": "pinned",
                "highlight": { "a/v": { "states": ["true"], "colors": { "true": "#9fc89a", "false": "#e09a93" } } } }]"##,
        );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert_eq!(document.channels[0].color, Some(Rgb([0x9f, 0xc8, 0x9a])));
    assert_eq!(document.channels[1].color, None);
    let plot = document.views[0].kind.plot().unwrap();
    assert!(!plot.legend.names && plot.legend.values);
    assert_eq!(plot.legend.marker, Marker::Dot);
    assert_eq!(plot.hover, HoverInfo::Pinned);
    let highlight = &plot.highlight[&ChannelId::parse("a/v").unwrap()];
    assert_eq!(highlight.color_of("false"), Some(Rgb([0xe0, 0x9a, 0x93])));
    let written = document.to_json();
    assert!(written.contains(r##""color": "#9fc89a""##), "{written}");
    assert!(
        !written.contains(r#""values""#),
        "a default part is not written"
    );
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
    let plain = WorkspaceDocument::from_json(&minimal(""))
        .unwrap()
        .to_json();
    for key in ["\"legend\"", "\"hover\"", "\"color\"", "\"colors\""] {
        assert!(!plain.contains(key), "{key} in {plain}");
    }
}

#[test]
fn steps_and_highlights_round_trip_and_defaults_write_nothing() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/v", "a/m"], "rows": "steps",
            "highlight": { "a/m": { "states": ["BURN", "SAFE"], "only": true },
                           "a/v": { "states": ["false"] } } }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert_eq!(plot.rows, crate::state::views::RowStyle::Steps);
    assert_eq!(plot.highlight.len(), 2);
    assert!(plot.highlight[&channel("a/m")].only);
    let written = document.to_json();
    assert!(written.contains(r#""rows": "steps""#), "{written}");
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
    // `only: false` is left out, and so is everything at its default.
    let loose = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/v"], "highlight": { "a/v": { "states": ["false"] } } }]"#,
    );
    let loose = WorkspaceDocument::from_json(&loose).unwrap().to_json();
    assert!(!loose.contains("only"), "{loose}");
    let plain = WorkspaceDocument::from_json(&minimal(""))
        .unwrap()
        .to_json();
    assert!(
        !plain.contains("rows") && !plain.contains("highlight"),
        "{plain}"
    );
}

#[test]
fn a_hostile_highlight_is_refused_naming_the_plot() {
    let many: Vec<String> = (0..65).map(|n| format!("\"S{n}\"")).collect();
    let too_many = minimal("").replace(
        r#""channels": [] }]"#,
        &format!(
            r#""channels": ["a/m"], "highlight": {{ "a/m": {{ "states": [{}] }} }} }}]"#,
            many.join(",")
        ),
    );
    let message = refusal(&too_many);
    assert!(
        message.contains("Plot 1") && message.contains("64"),
        "{message}"
    );
    let long = minimal("").replace(
        r#""channels": [] }]"#,
        &format!(
            r#""channels": ["a/m"], "highlight": {{ "a/m": {{ "states": ["{}"] }} }} }}]"#,
            "x".repeat(129)
        ),
    );
    assert!(refusal(&long).contains("128 bytes"));
}

#[test]
fn a_highlight_for_a_channel_the_plot_does_not_show_is_dropped() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/m"], "highlight": { "a/m": { "states": ["A"] },
                                                "a/z": { "states": ["B"] } } }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert_eq!(plot.highlight.len(), 1);
    assert!(plot.highlight.contains_key(&channel("a/m")));
}

#[test]
fn a_file_without_stacking_reads_as_lanes_and_a_new_one_as_overlay() {
    use crate::state::views::Stacking;
    let old = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/workspace_v1_layout_only.octant"
    ))
    .unwrap();
    let document = WorkspaceDocument::from_json(&old).unwrap();
    for view in &document.views {
        let plot = view.kind.plot().unwrap();
        assert_eq!(
            plot.stacking,
            Stacking::Lanes,
            "version-1 files meant lanes"
        );
    }
    let written = WorkspaceDocument::from_json(&minimal(""))
        .unwrap()
        .to_json();
    assert!(
        written.contains(r#""stacking": "lanes""#),
        "it is written always: {written}"
    );
}

#[test]
fn an_overlay_with_a_manual_range_round_trips() {
    use crate::state::views::Stacking;
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": [], "stacking": "overlay", "range": { "low": 0.0, "high": 10.0 } }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert_eq!(plot.stacking, Stacking::Overlay);
    assert_eq!(plot.range, crate::state::views::ValueRange::new(0.0, 10.0));
    let again = WorkspaceDocument::from_json(&document.to_json()).unwrap();
    assert_eq!(again.views, document.views);
}

#[test]
fn a_bad_stacking_or_plot_range_is_refused_naming_the_plot() {
    let spiral = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": [], "stacking": "spiral" }]"#,
    );
    let message = refusal(&spiral);
    assert!(
        message.contains("spiral") && message.contains("Plot 1"),
        "{message}"
    );
    let backwards = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": [], "range": { "low": 5.0, "high": 1.0 } }]"#,
    );
    assert!(refusal(&backwards).contains("Plot 1"));
}

#[test]
fn a_plots_own_time_round_trips_and_an_old_file_is_linked() {
    use crate::state::views::PlotTime;
    let old = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/workspace_v1_layout_only.octant"
    ))
    .unwrap();
    for view in &WorkspaceDocument::from_json(&old).unwrap().views {
        let plot = view.kind.plot().unwrap();
        assert_eq!(plot.time, PlotTime::Linked, "a file without it is linked");
    }
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": [], "time": { "own": [1000, 5000] } }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let plot = document.views[0].kind.plot().unwrap();
    assert!(matches!(plot.time, PlotTime::Own(..)));
    let written = document.to_json();
    assert!(written.contains(r#""own""#), "{written}");
    assert_eq!(
        WorkspaceDocument::from_json(&written).unwrap().views,
        document.views
    );
    let linked = WorkspaceDocument::from_json(&minimal(""))
        .unwrap()
        .to_json();
    assert!(
        !linked.contains(r#""time""#),
        "linked writes no key: {linked}"
    );
}

#[test]
fn an_own_range_that_runs_backwards_is_refused_naming_the_plot() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": [], "time": { "own": [5000, 1000] } }]"#,
    );
    let message = refusal(&text);
    assert!(
        message.contains("Plot 1") && message.contains("backwards"),
        "{message}"
    );
}
