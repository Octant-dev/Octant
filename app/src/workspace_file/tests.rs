//! # Workspace File: Tests
//!
//! The golden file, and what goes out and comes back the same; the helpers the
//! other tests share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `open` | fn | opens a recording from text at a path |
//! | `minimal`, `refusal` | fn | a document of one plot; the words a text is refused with |
//! | tests | `#[test]` | the golden file; every kind of view; unknown fields and kinds; repeats |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`WorkspaceDocument`]; the golden files in `app/tests/fixtures` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod layouts;
mod plots;
mod refusals;

use super::*;
use crate::state::source::tests::source;
use crate::state::source::SAMPLE_PATH;
use crate::state::views::{
    AlertsView, MapView, PlotView, ReadoutsView, SceneView, TableView, TerminalView, XyView,
};
use crate::state::{AppState, Intent, LineWidth, LoadEvent, LoadId, Place, ViewKind};
use octant_origin::{ChannelId, Timestamp};
use std::path::{Path, PathBuf};

/// The golden file: version 1, as this build writes it.
const GOLDEN_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/workspace_v1.octant"
);

/// Opens `name` from `text` at `path`, through the load events.
pub(super) fn open(state: &mut AppState, id: u64, name: &str, path: &str, text: &str) {
    let mut opened = source(name, text);
    if let crate::state::source::Origin::File {
        path: file_path, ..
    } = &mut opened.origin
    {
        *file_path = PathBuf::from(path);
    }
    state.receive(LoadEvent::Started {
        id: LoadId(id),
        name: name.to_owned(),
        file: format!("{name}.csv"),
        path: PathBuf::from(path),
    });
    state.receive(LoadEvent::Finished {
        id: LoadId(id),
        result: Ok(Box::new(opened)),
    });
}

fn channel(path: &str) -> ChannelId {
    ChannelId::parse(path).unwrap()
}

/// A state with a recording and the sample, split over two plots, zoomed.
fn arranged() -> AppState {
    let mut state = AppState::default();
    open(
        &mut state,
        1,
        "bench_run",
        "/work/data/bench_run.csv",
        "time_s,pressure,valve,note\n0,1,0,a\n10,2,1,b\n",
    );
    open(
        &mut state,
        2,
        "hop_test",
        SAMPLE_PATH,
        "time_s,p1,p2\n0,1,2\n10,3,4\n",
    );
    state.apply(Intent::add_plot());
    let second = state.views().active().id;
    for id in ["hop_test/p1", "hop_test/p2"] {
        state.apply(Intent::SetChannelInView {
            view: ViewId(1),
            channel: channel(id),
            shown: false,
        });
        state.apply(Intent::SetChannelInView {
            view: second,
            channel: channel(id),
            shown: true,
        });
    }
    let at = |seconds: u64| Timestamp::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
    state.apply(Intent::SetVisibleRange(at(2)..=at(8)));
    state
}

fn golden_document() -> WorkspaceDocument {
    WorkspaceDocument::capture(&arranged()).beside(Path::new("/work"))
}

fn minimal(extra: &str) -> String {
    format!(
        r#"{{ "format_version": 1, "sources": [], "channels": [],
           "views": [{{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": [] }}],
           "active_view": 1 {extra} }}"#
    )
}

/// Returns the refusal's message for `text`.
fn refusal(text: &str) -> String {
    WorkspaceDocument::from_json(text).unwrap_err().to_string()
}

#[test]
fn the_golden_file_pins_version_one() {
    let json = golden_document().to_json();
    if std::env::var("UPDATE_GOLDEN").is_ok_and(|value| value == "true") {
        std::fs::write(GOLDEN_PATH, &json).unwrap();
    }
    let golden = std::fs::read_to_string(GOLDEN_PATH)
        .unwrap()
        .replace("\r\n", "\n");
    if json != golden {
        let line = json
            .lines()
            .zip(golden.lines())
            .position(|(now, then)| now != then);
        panic!("the saved form changed (first difference at line {line:?}):\n{json}");
    }
    let again = WorkspaceDocument::from_json(&golden).unwrap().to_json();
    assert_eq!(again, golden, "parsing and writing again is the identity");
}

#[test]
fn a_captured_document_round_trips_through_json() {
    let document = golden_document();
    let parsed = WorkspaceDocument::from_json(&document.to_json()).unwrap();
    assert_eq!(parsed, document);
    assert_eq!(parsed.views.len(), 2);
    assert_eq!(parsed.active_view, ViewId(2));
    assert_eq!(parsed.channels[0].trace, 0);
    assert!(parsed.visible.is_some());
}

#[test]
fn every_kind_of_view_but_the_terminal_is_read_back() {
    // One of each kind, from the first: the compiler asks a new kind to
    // take its place here.
    let after = |kind: &ViewKind| match kind {
        ViewKind::Plot(_) => Some(ViewKind::Readouts(ReadoutsView::default())),
        ViewKind::Readouts(_) => Some(ViewKind::Table(TableView::default())),
        ViewKind::Table(_) => Some(ViewKind::Xy(XyView::default())),
        ViewKind::Xy(_) => Some(ViewKind::Scene(SceneView::new("a.scene.toml".into()))),
        ViewKind::Scene(_) => Some(ViewKind::Map(MapView::default())),
        ViewKind::Map(_) => Some(ViewKind::Alerts(AlertsView { only_waiting: true })),
        ViewKind::Alerts(_) => Some(ViewKind::Terminal(TerminalView)),
        ViewKind::Terminal(_) => None,
    };
    let first = ViewKind::Plot(PlotView::overlay());
    let kinds: Vec<ViewKind> = std::iter::successors(Some(first), after).collect();
    let mut state = AppState::default();
    for kind in &kinds[1..] {
        state.apply(Intent::AddView {
            kind: kind.clone(),
            place: Place::Tab(ViewId(1)),
        });
    }
    let saved = WorkspaceDocument::capture(&state);
    let read = WorkspaceDocument::from_json(&saved.to_json()).unwrap();
    assert_eq!(read.skipped_views, 0);
    assert_eq!(read, saved);
    assert_eq!(read.views.len(), kinds.len() - 1, "all but the terminal");
}

#[test]
fn a_camera_in_a_file_is_put_back_within_its_limits() {
    let text = minimal("").replace(
        r#"{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": [] }"#,
        r#"{ "id": 1, "title": "3D 1", "kind": "scene", "file": "a.scene.toml",
             "camera": { "heading": 400.0, "height": 900.0 } }"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    let ViewKind::Scene(scene) = &document.views[0].kind else {
        panic!("the view is not a 3D view");
    };
    assert_eq!(scene.camera, scene.camera.clone().kept());
    assert!((scene.camera.heading - 40.0).abs() < 1e-3);
}

#[test]
fn a_readouts_view_round_trips_with_its_channels_and_a_repeat_is_held_once() {
    let text = minimal("").replace(
        r#"{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": [] }"#,
        r#"{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": [] },
           { "id": 2, "title": "Readouts 2", "kind": "readouts",
             "channels": ["a/x", "a/gone", "a/x"] }"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert_eq!(
        document.skipped_views, 0,
        "readouts is a kind this build knows"
    );
    let ViewKind::Readouts(readouts) = &document.views[1].kind else {
        panic!("the second view is not a readouts view");
    };
    let held: Vec<&str> = readouts.channels.iter().map(ChannelId::as_str).collect();
    assert_eq!(held, ["a/x", "a/gone"]);
    let json = document.to_json();
    assert!(json.contains(r#""kind": "readouts""#), "{json}");
    assert_eq!(WorkspaceDocument::from_json(&json).unwrap(), document);
}

#[test]
fn a_version_one_file_without_readouts_still_opens() {
    let golden = std::fs::read_to_string(GOLDEN_PATH).unwrap();
    let document = WorkspaceDocument::from_json(&golden).unwrap();
    assert_eq!(document.skipped_views, 0);
    assert!(document.views.iter().all(|view| view.kind.plot().is_some()));
    assert!(!golden.contains("readouts"));
}

#[test]
fn unknown_fields_are_ignored() {
    let text = minimal(r#", "from_the_future": { "x": 1 }"#);
    assert!(WorkspaceDocument::from_json(&text).is_ok());
}

#[test]
fn a_thick_channel_round_trips_and_a_normal_one_writes_no_width() {
    let text = minimal("").replace(
        r#""channels": [],"#,
        r#""channels": [{ "id": "a/x", "trace": 2, "width": "thick" }, { "id": "a/y", "trace": 3 }],"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert_eq!(document.channels[0].width, LineWidth::Thick);
    assert_eq!(document.channels[1].width, LineWidth::Normal);
    let written = document.to_json();
    assert_eq!(written.matches("\"width\"").count(), 1, "{written}");
    assert!(written.contains(r#""width": "thick""#), "{written}");
    assert_eq!(WorkspaceDocument::from_json(&written).unwrap(), document);
}

#[test]
fn a_duplicate_id_on_a_skipped_view_is_accepted() {
    let text = r#"{ "format_version": 1, "sources": [], "channels": [],
        "views": [
          { "id": 1, "title": "Plot 1", "kind": "plot", "channels": [] },
          { "id": 2, "title": "Globe 1", "kind": "globe" },
          { "id": 2, "title": "Globe 2", "kind": "globe" }
        ],
        "active_view": 1 }"#;
    let document = WorkspaceDocument::from_json(text).unwrap();
    assert_eq!((document.skipped_views, document.views.len()), (2, 1));
}

#[test]
fn a_channel_repeated_in_one_view_is_held_once() {
    let text = minimal("").replace(
        r#""channels": [] }]"#,
        r#""channels": ["a/x", "a/y", "a/x"] }]"#,
    );
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert_eq!(
        document.views[0].kind.channels().unwrap(),
        [channel("a/x"), channel("a/y")]
    );
}

#[test]
fn a_view_of_an_unknown_kind_is_skipped_and_the_rest_load() {
    let text = r#"{ "format_version": 1, "sources": [], "channels": [],
        "views": [
          { "id": 1, "title": "Plot 1", "kind": "plot", "channels": [] },
          { "id": 2, "title": "Globe 1", "kind": "globe", "layers": ["a"] },
          { "id": 3, "title": "Plot 3", "kind": "plot", "channels": ["a/x"] }
        ],
        "active_view": 2 }"#;
    let document = WorkspaceDocument::from_json(text).unwrap();
    assert_eq!(document.skipped_views, 1);
    assert_eq!(document.views.len(), 2);
    assert_eq!(
        document.active_view,
        ViewId(1),
        "the skipped view fell back to the first"
    );
}

#[test]
fn a_file_whose_views_were_all_skipped_gets_one_empty_plot() {
    let text = r#"{ "format_version": 1, "sources": [], "channels": [],
        "views": [{ "id": 4, "kind": "globe", "title": "Globe" }], "active_view": 4 }"#;
    let document = WorkspaceDocument::from_json(text).unwrap();
    assert_eq!(document.skipped_views, 1);
    assert_eq!(document.views.len(), 1);
    assert_eq!(document.views[0].title, "Plot 1");
    assert_eq!(document.active_view, document.views[0].id);
}
