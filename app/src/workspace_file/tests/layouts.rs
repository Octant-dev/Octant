//! # Workspace File: Tests of the Layout
//!
//! The panels and the pages in a file, and a layout that does not fit its
//! views.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/tests/layouts.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | a nested layout, pages, a file from before layouts, a layout that does not fit |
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
use crate::state::views::Views;

/// A document with plots 1 to 3 and a map view 4, and `layout` (JSON, or
/// nothing).
fn with_layout(layout: Option<&str>) -> String {
    let layout = layout.map_or_else(String::new, |layout| format!(r#""layout": {layout},"#));
    format!(
        r#"{{ "format_version": 1, "sources": [], "channels": [],
          "views": [
            {{ "id": 1, "title": "Plot 1", "kind": "plot", "channels": [] }},
            {{ "id": 2, "title": "Plot 2", "kind": "plot", "channels": [] }},
            {{ "id": 3, "title": "Plot 3", "kind": "plot", "channels": [] }},
            {{ "id": 4, "title": "Globe 4", "kind": "globe" }}
          ],
          {layout}
          "active_view": 1 }}"#
    )
}

const NESTED: &str = r#"{ "main": { "split": "column", "children": [
    { "tabs": [1], "active": 1 },
    { "split": "row", "children": [{ "tabs": [2], "active": 2 }, { "tabs": [3], "active": 3 }],
      "fractions": [0.4, 0.6] } ],
  "fractions": [0.5, 0.5] } }"#;

#[test]
fn a_nested_layout_round_trips() {
    let text = with_layout(Some(&NESTED.replace(
        "{ \"tabs\": [3], \"active\": 3 }",
        "{ \"tabs\": [3, 4], \"active\": 3 }",
    )));
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert!(!document.layout_reset);
    // The map view is skipped, so it leaves its tab group.
    let written = document.to_json();
    let again = WorkspaceDocument::from_json(&written).unwrap();
    assert_eq!(again.layout, document.layout);
    assert!(written.contains(r#""split": "row""#) && written.contains("0.4"));
    assert!(!again.layout_reset);
}

#[test]
fn a_page_whose_views_are_all_of_an_unknown_kind_is_left_out() {
    let pages = |last: &str| {
        format!(
            r#"{{ "main": {{ "tabs": [1, 2], "active": 1 }},
              "pages": [{{ "tabs": [4], "active": 4 }}, {{ "tabs": [{last}], "active": 3 }}] }}"#
        )
    };
    let read = |last: &str| WorkspaceDocument::from_json(&with_layout(Some(&pages(last))));
    let mut document = read("3").unwrap();
    assert!(!document.layout_reset);
    assert_eq!(document.layout.pages(), 2);
    let mut state = AppState::default();
    document.active_view = ViewId(3);
    state.receive(crate::state::LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/work/pages.octant"),
        document: Box::new(document),
    });
    assert_eq!(state.layout().shown(), 1, "the active view's page");
    // A view on two pages does not fit: one page of all of them.
    let broken = read("3, 1").unwrap();
    assert!(broken.layout_reset);
    assert_eq!(broken.layout.pages(), 1);
}

#[test]
fn the_file_from_before_layouts_is_arranged_without_a_notice() {
    let old = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/workspace_v1_no_layout.octant"
    ))
    .unwrap();
    let document = WorkspaceDocument::from_json(&old).unwrap();
    assert!(!document.layout_reset, "no layout is not a fault");
    let views = Views::restore(document.views.clone(), document.active_view);
    assert_eq!(document.layout, Layout::arranged(&views));
    assert!(document.layout.check(&views).is_ok());
}

#[test]
fn a_layout_that_does_not_fit_gives_the_default_and_a_flag() {
    let plots = |main: &str| with_layout(Some(&format!(r#"{{ "main": {main} }}"#)));
    let column = |children: &str, fractions: &str| {
        format!(r#"{{ "split": "column", "children": [{children}], "fractions": {fractions} }}"#)
    };
    let group = |ids: &str, active: u64| format!(r#"{{ "tabs": [{ids}], "active": {active} }}"#);
    let broken = [
        // a view twice
        column(
            &format!("{},{},{}", group("1", 1), group("2", 2), group("2,3", 3)),
            "[0.3, 0.3, 0.4]",
        ),
        // an unknown view
        column(
            &format!("{},{},{}", group("1", 1), group("2", 2), group("3, 9", 3)),
            "[0.3, 0.3, 0.4]",
        ),
        // an empty group
        column(
            &format!(
                "{},{},{},{}",
                group("1", 1),
                group("2", 2),
                group("3", 3),
                r#"{ "tabs": [], "active": 1 }"#
            ),
            "[0.25, 0.25, 0.25, 0.25]",
        ),
        // fractions summing to 0.7
        column(
            &format!("{},{},{}", group("1", 1), group("2", 2), group("3", 3)),
            "[0.2, 0.2, 0.3]",
        ),
        // a split with one child
        column(&group("1", 1), "[1.0]"),
        // a view missing
        column(
            &format!("{},{}", group("1", 1), group("2", 2)),
            "[0.5, 0.5]",
        ),
    ];
    for main in broken {
        let document = WorkspaceDocument::from_json(&plots(&main)).unwrap();
        let views = Views::restore(document.views.clone(), document.active_view);
        assert!(document.layout_reset, "{main}");
        assert_eq!(document.layout, Layout::arranged(&views), "{main}");
    }
    let not_a_layout =
        WorkspaceDocument::from_json(&with_layout(Some(r#"{ "main": 7 }"#))).unwrap();
    assert!(
        not_a_layout.layout_reset,
        "a layout of the wrong shape is replaced too"
    );
}

#[test]
fn a_layout_naming_a_skipped_view_collapses_without_a_flag() {
    let text = with_layout(Some(
        r#"{ "main": { "split": "column", "children": [
              { "tabs": [1], "active": 1 }, { "tabs": [4], "active": 4 },
              { "tabs": [2, 3], "active": 2 } ],
            "fractions": [0.3, 0.3, 0.4] } }"#,
    ));
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert!(!document.layout_reset);
    assert_eq!(document.skipped_views, 1);
    let views = Views::restore(document.views.clone(), document.active_view);
    assert!(document.layout.check(&views).is_ok());
}
