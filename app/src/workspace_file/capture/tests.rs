//! # Workspace File: Tests of the Capture
//!
//! What a workspace says of what is open: the paths, the differences and the
//! offsets.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/workspace_file/capture/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | paths below and beside the folder; the sample; an empty state; a difference as its definition; an offset |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`WorkspaceDocument::capture`]; [`super::super::tests::open`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::views::SceneView;
use crate::state::{LoadEvent, ViewKind};
use crate::tests::Folder;
use crate::workspace_file::tests::open;

#[test]
fn paths_are_relative_below_or_beside_the_workspace_folder_and_never_elsewhere() {
    let dir = Path::new("/work/ws");
    assert_eq!(
        relative_path(Path::new("/work/ws/data/a.csv"), dir).as_deref(),
        Some("data/a.csv")
    );
    assert_eq!(
        relative_path(Path::new("/work/other/a.csv"), dir).as_deref(),
        Some("../other/a.csv")
    );
    assert_eq!(relative_path(Path::new("/elsewhere/a.csv"), dir), None);
    assert_eq!(relative_path(Path::new("/work/ws"), dir), None);
}

#[test]
fn the_sample_and_far_files_have_no_relative_path_and_no_backslash_appears() {
    let mut state = AppState::default();
    open(
        &mut state,
        1,
        "far",
        r"C:\other\drive\far.csv",
        "time_s,x\n0,1\n1,2\n",
    );
    open(
        &mut state,
        2,
        "near",
        r"\\?\C:\work\near.csv",
        "time_s,y\n0,1\n1,2\n",
    );
    open(
        &mut state,
        3,
        "hop_test",
        SAMPLE_PATH,
        "time_s,z\n0,1\n1,2\n",
    );
    let document = WorkspaceDocument::capture(&state).beside(Path::new("/work"));
    assert_eq!(document.sources[0].path, "C:/other/drive/far.csv");
    assert_eq!(
        document.sources[1].path, "C:/work/near.csv",
        "no \\\\?\\ prefix"
    );
    assert_eq!(document.sources[2].path, SAMPLE_PATH);
    assert_eq!(document.sources[2].relative_path, None);
    assert!(!document.to_json().contains('\\'));
}

#[test]
fn a_scene_file_reached_by_another_way_is_still_beside_the_workspace() {
    let folder = Folder::new("scene-way");
    let flight = folder.0.join("flight");
    std::fs::create_dir(&flight).unwrap();
    std::fs::create_dir(folder.0.join("other")).unwrap();
    std::fs::write(flight.join("a.scene.toml"), "").unwrap();
    let mut document = WorkspaceDocument::capture(&AppState::default());
    // As a link or a short name in its path: not the way the folder is written.
    let way = folder.0.join("other/../flight/a.scene.toml");
    document.views[0].kind = ViewKind::Scene(SceneView::new(way));
    let document = document.beside(&flight.canonicalize().unwrap());
    let ViewKind::Scene(scene) = &document.views[0].kind else {
        panic!("a 3D view");
    };
    assert_eq!(scene.relative_file.as_deref(), Some("a.scene.toml"));
}

#[test]
fn nothing_open_captures_no_visible_range() {
    let document = WorkspaceDocument::capture(&AppState::default());
    assert!(document.visible.is_none());
    assert!(!document.to_json().contains("visible"));
    assert_eq!(document.views.len(), 1);
}

#[test]
fn a_difference_is_kept_as_its_definition_and_never_as_values() {
    use crate::state::Intent;
    let mut state = AppState::default();
    open(
        &mut state,
        1,
        "one",
        "/work/one.csv",
        "time_s,x
0,1
1,2
",
    );
    open(
        &mut state,
        2,
        "two",
        "/work/two.csv",
        "time_s,x
0,1
1,3
",
    );
    state.apply(Intent::Compare {
        a: "one".to_owned(),
        b: "two".to_owned(),
    });
    let document = WorkspaceDocument::capture(&state);
    assert_eq!(
        document.sources.len(),
        2,
        "the derived source is not a recording"
    );
    let json = document.to_json();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        value["differences"],
        serde_json::json!([{"difference": ["one/x", "two/x"], "id": "derived/x_diff"}])
    );
    let reread = WorkspaceDocument::from_json(&json).unwrap();
    assert_eq!(reread.differences, document.differences);
    // A file from before differences has none, and none is written for a
    // state without any.
    let without = WorkspaceDocument::capture(&AppState::default()).to_json();
    assert!(!without.contains("differences"), "{without}");
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value.as_object_mut().unwrap().remove("differences");
    assert!(WorkspaceDocument::from_json(&value.to_string())
        .unwrap()
        .differences
        .is_empty());
}

#[test]
fn a_source_offset_is_kept_by_a_workspace_and_a_file_without_it_reads_as_zero() {
    use crate::state::Intent;
    let mut state = AppState::default();
    open(
        &mut state,
        1,
        "one",
        "/work/one.csv",
        "time_s,x
0,1
1,2
",
    );
    open(
        &mut state,
        2,
        "two",
        "/work/two.csv",
        "time_s,y
0,1
1,2
",
    );
    state.apply(Intent::SetOffset {
        source: "two".to_owned(),
        offset_ns: 250_000_000,
    });
    let document = WorkspaceDocument::capture(&state);
    assert_eq!(document.sources[0].offset_ns, 0);
    assert_eq!(document.sources[1].offset_ns, 250_000_000);
    let json = document.to_json();
    assert_eq!(
        json.matches("offset_ns").count(),
        1,
        "an offset of 0 is left out: {json}"
    );
    // Reopened: the source takes its offset when it loads.
    let reread = WorkspaceDocument::from_json(&json).unwrap();
    let mut reopened = AppState::default();
    reopened.receive(LoadEvent::WorkspaceOpened {
        path: PathBuf::from("/work/ws.octant"),
        document: Box::new(reread),
    });
    open(
        &mut reopened,
        1,
        "one",
        "/work/one.csv",
        "time_s,x
0,1
1,2
",
    );
    open(
        &mut reopened,
        2,
        "two",
        "/work/two.csv",
        "time_s,y
0,1
1,2
",
    );
    assert_eq!(reopened.source_offset("one"), 0);
    assert_eq!(reopened.source_offset("two"), 250_000_000);
    // A file from before offsets has none.
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["sources"][1]
        .as_object_mut()
        .unwrap()
        .remove("offset_ns");
    let old = value.to_string();
    assert!(!old.contains("offset_ns"), "{old}");
    let document = WorkspaceDocument::from_json(&old).unwrap();
    assert!(document.sources.iter().all(|saved| saved.offset_ns == 0));
}
