//! # Workspace Tests
//!
//! Saves a workspace and opens it again through the real shell, with real
//! files in a temporary folder: the arrangement comes back by channel id,
//! recordings are found by relative path when a folder moves, a missing
//! recording leaves missing rows instead of dropping channels, a newer
//! format is refused, and Ctrl S asks only when the workspace has no file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/workspace.rs` | Tests | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `a_saved_workspace_reopens_as_it_was` | two plots, colors, active view and zoom → Ctrl Shift S → a fresh window opens the file |
//! | `relative_paths_find_the_recordings_after_a_move` | the workspace and its data move together; the saved absolute paths no longer exist |
//! | `a_moved_workspace_finds_its_3d_scene` | the same for the scene file of a 3D view |
//! | `a_missing_recording_leaves_missing_rows_that_save_again` | the notice says why; the other plot is complete; the file still holds the channels |
//! | `a_newer_workspace_is_refused_and_the_state_is_untouched` | the notice says so; nothing changes |
//! | `ctrl_s_asks_only_when_the_workspace_has_no_file` | the first Ctrl S calls the save dialog, the second writes without asking |
//! | `a_workspace_with_duplicate_view_ids_is_refused_and_the_state_is_untouched` | the notice names the id; nothing changes |
//! | `a_table_view_is_saved_with_its_channels_and_reopens_as_a_table` | a table's columns, in order and once each, → a fresh window draws its rows |
//! | `an_xy_view_is_saved_with_its_x_its_ys_and_its_settings_and_reopens_as_it_was` | X first and the Y channels, lines, equal aspect, no limit lines, an own time range → a fresh window has the same view and draws it |
//! | `while_a_workspace_opens_the_panel_says_so_and_what_is_open_stays_usable` | a held workspace read: the Sources panel says `Opening workspace …`, what was open stays open, a file dropped meanwhile is shown waiting and has not started; released, the workspace is applied |
//! | `files_on_the_command_line_open_in_order_and_a_workspace_replaces_what_came_before_it` | a window launched with a recording, a workspace, a recording and a CSV: the workspace's state, the first recording gone, the two after it kept in order |
//! | `a_file_on_the_command_line_that_is_missing_is_a_notice_and_the_window_opens` | the usual refusal notice, no error |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `headless_with_files`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{Column, Recorded};
use super::{
    app_harness, drop_files, fixture, headless_choosing, headless_with_files, open_in_one_plot,
    wait_for_loads,
};
use crate::app::OctantApp;
use crate::files::Files;
use crate::tests::arrange::{add_cards, hide, show};
use crate::tests::Folder;

use crate::state::{Intent, ViewId};
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::{ChannelId, Timestamp};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Copies the two fixture recordings into `folder/data/` and returns their
/// paths.
fn copy_recordings(folder: &Folder) -> (PathBuf, PathBuf) {
    let data = folder.0.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let copy = |name: &str| {
        let target = data.join(name);
        std::fs::copy(fixture(name), &target).unwrap();
        target
    };
    (copy("bench_run.csv"), copy("hop_test.csv"))
}

/// Builds a window whose Save dialog answers `path` and counts its calls.
fn saving_to(path: PathBuf, calls: &Rc<Cell<usize>>) -> Harness<'static, OctantApp> {
    let calls = Rc::clone(calls);
    headless_with_files(move || {
        Files::with_picker(Box::new(|_| None)).with_save_picker(Box::new(move |_, _| {
            calls.set(calls.get() + 1);
            Some(path.clone())
        }))
    })
}

/// Opens the workspace file at `path` by dropping it on the window.
fn open_workspace(harness: &mut Harness<'_, OctantApp>, path: &Path) {
    drop_files(harness, vec![path.to_path_buf()]);
    wait_for_loads(harness);
}

/// Presses Ctrl Shift S (save as) or Ctrl S, and waits until it is saved.
fn press_save(harness: &mut Harness<'_, OctantApp>, as_new: bool) {
    let modifiers = if as_new {
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
    } else {
        egui::Modifiers::COMMAND
    };
    harness.key_press_modifiers(modifiers, egui::Key::S);
    harness.step();
    crate::tests::wait_until("the workspace to be written", || {
        harness.step();
        if harness.state().saving_workspaces() == 0 {
            Ok(())
        } else {
            Err("still writing".to_owned())
        }
    });
    harness.run();
}

/// Arranges the open recordings as two plots: the bench run in Plot 1, the
/// hop test in Plot 2 (active), and zooms in.
fn arrange_two_plots(harness: &mut Harness<'_, OctantApp>) {
    let state = &mut harness.state_mut().state;
    state.apply(Intent::add_plot());
    let second = state.views().active().id;
    let hop: Vec<ChannelId> = state
        .sources()
        .iter()
        .filter(|source| source.name == "hop_test")
        .flat_map(|source| source.channels.iter().map(|channel| channel.id().clone()))
        .collect();
    hide(harness, ViewId(1), &hop);
    show(harness, second, &hop);
    let state = &mut harness.state_mut().state;
    let extent = state.time().unwrap().extent().clone();
    state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 0.4,
        around: *extent.start() + std::time::Duration::from_millis(10),
    });
    harness.run();
}

/// What a workspace restores: each view's id, title and channels, the active
/// view, every channel's trace index, the visible range and the source
/// names.
fn arrangement(harness: &Harness<'_, OctantApp>) -> String {
    let state = &harness.state().state;
    let views: Vec<_> = state
        .views()
        .iter()
        .map(|view| {
            (
                view.id,
                view.title.clone(),
                view.kind.channels().map(<[_]>::to_vec),
            )
        })
        .collect();
    let mut traces: Vec<_> = state
        .displays()
        .map(|(id, display)| (id.clone(), display.trace))
        .collect();
    traces.sort();
    let mut names: Vec<_> = state.sources().iter().map(|s| s.name.clone()).collect();
    names.sort();
    format!(
        "{views:?}\nactive {:?}\n{traces:?}\n{:?}\n{names:?}",
        state.views().active().id,
        state.time().map(|time| time.visible().clone()),
    )
}

/// Returns the notices' texts.
fn notices(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    harness
        .state()
        .state
        .notices()
        .iter()
        .map(|notice| notice.text.clone())
        .collect()
}

#[test]
fn a_saved_workspace_reopens_as_it_was() {
    let folder = Folder::new("ws-round-trip");
    let (bench, hop) = copy_recordings(&folder);
    let saved = folder.0.join("arrangement.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(&mut first, vec![bench, hop]);
    arrange_two_plots(&mut first);
    press_save(&mut first, true);
    assert!(saved.exists(), "the workspace was written");
    assert_eq!(calls.get(), 1);

    let mut second = headless_choosing(Vec::new());
    open_workspace(&mut second, &saved);
    assert_eq!(arrangement(&second), arrangement(&first));
    assert!(notices(&second).is_empty(), "{:?}", notices(&second));
    assert_eq!(
        second
            .state()
            .state
            .workspace()
            .map(|path| path.file_name().unwrap().to_owned()),
        Some("arrangement.octant".into())
    );
}

#[test]
fn relative_paths_find_the_recordings_after_a_move() {
    let folder = Folder::new("ws-move-from");
    let (bench, hop) = copy_recordings(&folder);
    let saved = folder.0.join("arrangement.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(&mut first, vec![bench, hop]);
    arrange_two_plots(&mut first);
    press_save(&mut first, true);
    let before = arrangement(&first);

    // Move the workspace and its data together: the saved absolute paths
    // no longer exist.
    let moved = Folder::new("ws-move-to");
    std::fs::remove_dir(&moved.0).unwrap();
    std::fs::rename(&folder.0, &moved.0).unwrap();
    assert!(!folder.0.exists());

    let mut second = headless_choosing(Vec::new());
    open_workspace(&mut second, &moved.0.join("arrangement.octant"));
    assert!(notices(&second).is_empty(), "{:?}", notices(&second));
    assert_eq!(second.state().state.sources().len(), 2);
    assert_eq!(arrangement(&second), before);
}

#[test]
fn a_moved_workspace_finds_its_3d_scene() {
    let folder = Folder::new("ws-scene-from");
    let scene = super::scene::traveller_scene(&folder);
    let saved = folder.0.join("flight.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    drop_files(&mut first, vec![scene]);
    first.step();
    press_save(&mut first, true);
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(
        text.contains("\"relative_file\": \"glider.scene.toml\""),
        "{text}"
    );

    let moved = Folder::new("ws-scene-to");
    std::fs::remove_dir(&moved.0).unwrap();
    std::fs::rename(&folder.0, &moved.0).unwrap();
    let mut second = headless_choosing(Vec::new());
    open_workspace(&mut second, &moved.0.join("flight.octant"));
    let (_, view) = super::scene::scene(&second);
    assert!(view.file.is_file(), "{} is there", view.file.display());
    assert!(view.file.ends_with("glider.scene.toml"));
    assert_eq!(view.relative_file, None, "only the file holds it");
}

#[test]
fn a_missing_recording_leaves_missing_rows_that_save_again() {
    let folder = Folder::new("ws-missing");
    let (bench, hop) = copy_recordings(&folder);
    let saved = folder.0.join("arrangement.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(&mut first, vec![bench, hop.clone()]);
    arrange_two_plots(&mut first);
    press_save(&mut first, true);
    std::fs::remove_file(&hop).unwrap();

    let calls = Rc::new(Cell::new(0));
    let mut second = saving_to(saved.clone(), &calls);
    open_workspace(&mut second, &saved);
    second.run();
    let texts = notices(&second);
    assert!(
        texts
            .iter()
            .any(|text| text.starts_with("hop_test.csv did not open: ")),
        "{texts:?}"
    );
    assert_eq!(second.state().state.sources().len(), 1, "the other opened");

    // Plot 1 (the bench run) is complete.
    let state = &second.state().state;
    let held = |view: ViewId| {
        state
            .views()
            .get(view)
            .unwrap()
            .kind
            .channels()
            .unwrap()
            .len()
    };
    assert_eq!(held(ViewId(1)), 5);
    // Plot 2 keeps its channels, as missing rows.
    assert_eq!(held(ViewId(2)), 10);
    assert!(second
        .query_all_by_label("hop_test/p1 \u{2014} missing")
        .next()
        .is_some());
    assert!(second
        .query_all_by_label("hop_test/p2 \u{2014} missing")
        .next()
        .is_some());

    // Saving again keeps them in the file.
    press_save(&mut second, false);
    assert_eq!(calls.get(), 0, "the workspace already has a file");
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(
        text.contains("hop_test/p1") && text.contains("hop_test/p2"),
        "{text}"
    );
    assert!(
        text.contains("\"name\": \"hop_test\""),
        "the source stays listed"
    );
}

#[test]
fn a_newer_workspace_is_refused_and_the_state_is_untouched() {
    let folder = Folder::new("ws-newer");
    let newer = folder.file(
        "workspace.octant",
        r#"{ "format_version": 2, "sources": [], "channels": [], "views": [], "active_view": 1 }"#,
    );
    let mut harness = headless_choosing(vec![fixture("bench_run.csv")]);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
    wait_for_loads(&mut harness);
    let before = arrangement(&harness);

    open_workspace(&mut harness, &newer);
    assert_eq!(
        notices(&harness),
        ["workspace.octant did not open: it was made by a newer Octant (format 2)."]
    );
    assert_eq!(arrangement(&harness), before);
    assert!(harness.state().state.workspace().is_none());
}

#[test]
fn ctrl_s_asks_only_when_the_workspace_has_no_file() {
    let folder = Folder::new("ws-ctrl-s");
    let saved = folder.0.join("workspace.octant");
    let calls = Rc::new(Cell::new(0));
    let mut harness = saving_to(saved.clone(), &calls);
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);

    press_save(&mut harness, false);
    assert_eq!(calls.get(), 1, "no file yet: the dialog is asked");
    assert!(saved.exists());
    let first = std::fs::read_to_string(&saved).unwrap();
    assert_eq!(first.matches("\"kind\": \"plot\"").count(), 1);

    harness.state_mut().state.apply(Intent::add_plot());
    harness.run();
    press_save(&mut harness, false);
    assert_eq!(calls.get(), 1, "it has a file now: written without asking");
    let second = std::fs::read_to_string(&saved).unwrap();
    assert_eq!(second.matches("\"kind\": \"plot\"").count(), 2);

    press_save(&mut harness, true);
    assert_eq!(calls.get(), 2, "Ctrl Shift S always asks");
}

#[test]
fn a_workspace_with_duplicate_view_ids_is_refused_and_the_state_is_untouched() {
    let folder = Folder::new("ws-duplicate-views");
    let broken = folder.file(
        "workspace.octant",
        r#"{ "format_version": 1, "sources": [], "channels": [],
             "views": [
               { "id": 1, "title": "A", "kind": "plot", "channels": [] },
               { "id": 1, "title": "B", "kind": "plot", "channels": [] }
             ], "active_view": 1 }"#,
    );
    let mut harness = headless_choosing(vec![fixture("bench_run.csv")]);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
    wait_for_loads(&mut harness);
    let before = arrangement(&harness);

    open_workspace(&mut harness, &broken);
    assert_eq!(
        notices(&harness),
        ["workspace.octant did not open: it is not an Octant workspace (view id 1 appears twice)."]
    );
    assert_eq!(arrangement(&harness), before);
    assert!(harness.state().state.workspace().is_none());
}

#[test]
fn a_cut_recording_opens_with_its_tail_reported_and_a_workspace_reopens_it() {
    let folder = Folder::new("ws-octrec");
    let path = folder.0.join("board.octrec");
    let at = |line: i64| Timestamp::from_nanos(line * 1_000_000);
    let column = |name: &str| Column::new(name, 0..100, at, |line| line as f64);
    let mut bytes = Recorded::of("udp_5000", Timestamp::from_nanos(1_795_901_405_000_000_000))
        .over("UDP port 5000")
        .connected(Timestamp::from_nanos(1))
        .column(column("temp").labelled("Temp Sensor").unit("C"))
        .column(column("flow"))
        .bytes();
    // Cut inside the end frame: its nine bytes lose five.
    bytes.truncate(bytes.len() - 5);
    std::fs::write(&path, &bytes).unwrap();

    let saved = folder.0.join("arrangement.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(&mut first, vec![path.clone()]);
    {
        let sources = first.state().state.sources();
        assert_eq!(sources.len(), 1, "{:?}", first.state().state.notices());
        let source = &sources[0];
        assert_eq!(source.name, "board");
        let ids: Vec<&str> = source.channels.iter().map(|c| c.id().as_str()).collect();
        assert_eq!(ids, ["board/temp", "board/flow"]);
        assert_eq!(source.channels[0].label(), "Temp Sensor");
        assert_eq!(source.channels[0].unit(), Some("C"));
        assert_eq!(source.channels[0].len(), 100);
        let facts = source.recorded.as_ref().unwrap();
        assert!(!facts.ended_cleanly);
        assert_eq!((facts.tail, facts.connections), (4, 1));
        assert_eq!(facts.source, "udp_5000");
    }
    press_save(&mut first, true);

    let calls = Rc::new(Cell::new(0));
    let mut second = saving_to(saved.clone(), &calls);
    open_workspace(&mut second, &saved);
    second.run();
    let sources = second.state().state.sources();
    assert_eq!(sources.len(), 1, "{:?}", second.state().state.notices());
    assert_eq!(sources[0].channels.len(), 2);
    assert_eq!(sources[0].channels[1].len(), 100);
    assert!(sources[0].recorded.is_some());
}

#[test]
fn a_recording_with_a_repeated_channel_opens_one_and_the_hover_says_so() {
    let at = Timestamp::from_nanos(0);
    let column = |label: &str| Column::new("temp", [0.0], |_| at, |value| value).labelled(label);
    let recorded = Recorded::of("x", at)
        .column(column("first"))
        .column(column("second"));
    let bytes = recorded.bytes();
    let source = crate::files::import::import_recording(
        bytes.as_slice(),
        bytes.len() as u64,
        "dup".to_owned(),
        "dup.octrec".to_owned(),
        PathBuf::from("/data/dup.octrec"),
        std::time::Instant::now(),
    )
    .unwrap();
    assert_eq!(source.channels.len(), 1, "one channel, not two with one id");
    assert_eq!(source.channels[0].label(), "first");
    let facts = source.recorded.as_ref().unwrap();
    assert_eq!(facts.left_out_channels, 1);
    assert_eq!(
        crate::ui::regions::source_explorer::details::left_out_line(facts).as_deref(),
        Some("1 channel left out (repeated or invalid name)")
    );
}

#[test]
fn the_levels_of_states_are_saved_and_reopen() {
    use octant_origin::LimitLevel;

    let folder = Folder::new("ws-state-levels");
    let saved = folder.0.join("levels.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    let csv = folder.file(
        "rig.csv",
        "time_s,mode\n0,OFF\n1,HOT\n2,FAULT\n3,OFF\n4,OFF\n5,OFF\n",
    );
    open_in_one_plot(&mut first, vec![csv]);
    let mode = ChannelId::parse("rig/mode").unwrap();
    let state = &mut first.state_mut().state;
    for (name, level) in [("HOT", LimitLevel::Warning), ("FAULT", LimitLevel::Alarm)] {
        state.apply(Intent::SetStateLevel {
            channel: mode.clone(),
            state: name.to_owned(),
            level,
        });
    }
    let set = state.state_levels_of(&mode).cloned();
    first.run();
    press_save(&mut first, true);
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(text.contains("alarm_states"), "{text}");

    let mut second = headless_choosing(Vec::new());
    open_workspace(&mut second, &saved);
    assert!(notices(&second).is_empty(), "{:?}", notices(&second));
    let state = &second.state().state;
    assert!(set.is_some());
    assert_eq!(state.state_levels_of(&mode).cloned(), set);
    assert_eq!(state.alerts().waiting().count, 2);
}

#[test]
fn limits_card_styles_and_the_limit_lines_setting_are_saved_and_reopen() {
    use super::limits::limited;
    use crate::state::limits::LimitSet;
    use crate::state::views::CardStyle;
    use crate::state::ViewKind;
    use octant_origin::Limits;

    let folder = Folder::new("ws-limits");
    let saved = folder.0.join("limits.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(&mut first, vec![limited(&folder, "lim")]);
    let channel = |name: &str| ChannelId::parse(&format!("lim/{name}")).unwrap();
    let own = LimitSet {
        warning: Some(Limits::new(Some(1.0), Some(20.0)).unwrap()),
        alarm: Some(Limits::new(Some(0.0), None).unwrap()),
        range: Some(Limits::range(-5.0, 40.0).unwrap()),
        hold: std::time::Duration::from_millis(1_500),
    };
    {
        let state = &mut first.state_mut().state;
        state.apply(Intent::SetChannelLimits {
            channel: channel("calm"),
            limits: Some(own),
        });
        state.apply(Intent::SetLimitLines {
            view: ViewId(1),
            shown: false,
        });
    }
    let cards = add_cards(&mut first, &["lim/calm", "lim/warm"]);
    first.state_mut().state.apply(Intent::SetCardStyle {
        view: cards,
        channel: channel("warm"),
        style: CardStyle::Gauge,
    });
    first.run();
    press_save(&mut first, true);
    assert!(saved.exists(), "the workspace was written");
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(text.contains("limits"), "{text}");

    let mut second = headless_choosing(Vec::new());
    open_workspace(&mut second, &saved);
    assert!(notices(&second).is_empty(), "{:?}", notices(&second));
    let state = &second.state().state;
    assert_eq!(
        state.display(&channel("calm")).unwrap().limits,
        Some(own),
        "the user's set"
    );
    assert_eq!(state.limits_of(&channel("calm")), own);
    assert!(
        state.display(&channel("warm")).unwrap().limits.is_none(),
        "a channel left alone keeps the source's"
    );
    let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
    assert!(plot.hide_limit_lines);
    match &state.views().get(ViewId(2)).unwrap().kind {
        ViewKind::Readouts(readouts) => {
            assert_eq!(readouts.styles.len(), 1);
            assert_eq!(
                readouts.styles.get(&channel("warm")),
                Some(&CardStyle::Gauge)
            );
        }
        other => panic!("{other:?}"),
    }

    // Reset after reopening brings the source's back, and a workspace saved
    // then holds no limits.
    second.state_mut().state.apply(Intent::SetChannelLimits {
        channel: channel("calm"),
        limits: None,
    });
    assert!(second
        .state()
        .state
        .display(&channel("calm"))
        .unwrap()
        .limits
        .is_none());
}

#[test]
fn a_table_view_is_saved_with_its_channels_and_reopens_as_a_table() {
    use crate::state::views::TableView;
    use crate::state::{Place, ViewKind};

    let folder = Folder::new("ws-table");
    let saved = folder.0.join("table.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(
        &mut first,
        vec![folder.file("grid.csv", "time_ms,x,y\n0,1,2\n100,3,4\n")],
    );
    let channel = |name: &str| ChannelId::parse(&format!("grid/{name}")).unwrap();
    {
        let state = &mut first.state_mut().state;
        state.apply(Intent::AddView {
            kind: ViewKind::Table(TableView::default()),
            place: Place::Tab(ViewId(1)),
        });
        let table = state.views().active().id;
        for name in ["y", "x", "y"] {
            state.apply(Intent::SetChannelInView {
                view: table,
                channel: channel(name),
                shown: true,
            });
        }
    }
    first.run();
    press_save(&mut first, true);
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(text.contains(r#""kind": "table""#), "{text}");

    let mut second = headless_choosing(Vec::new());
    open_workspace(&mut second, &saved);
    assert!(notices(&second).is_empty(), "{:?}", notices(&second));
    let state = &second.state().state;
    let table = state
        .views()
        .iter()
        .find(|view| matches!(view.kind, ViewKind::Table(_)))
        .expect("the table came back");
    assert_eq!(table.title, "Table 2");
    assert_eq!(
        table.kind.channels().unwrap(),
        [channel("y"), channel("x")],
        "its columns, in order, each once"
    );
    // And it draws its rows once it is the active view.
    let id = table.id;
    second.state_mut().state.apply(Intent::SetActiveView(id));
    second.run_steps(3);
    let rows = crate::ui::views::table::seen::PAINTED.with(|painted| painted.borrow().len());
    assert_eq!(rows, 2, "the two times of the file");
}

#[test]
fn an_xy_view_is_saved_with_its_x_its_ys_and_its_settings_and_reopens_as_it_was() {
    use crate::state::views::{PlotTime, XyStyle, XyView};
    use crate::state::{Place, ViewKind};

    let folder = Folder::new("ws-xy");
    let saved = folder.0.join("xy.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(
        &mut first,
        vec![folder.file(
            "grid.csv",
            "time_ms,x,y,z
0,1,2,3
100,3,4,5
200,5,6,7
",
        )],
    );
    let channel = |name: &str| ChannelId::parse(&format!("grid/{name}")).unwrap();
    let view = {
        let state = &mut first.state_mut().state;
        state.apply(Intent::AddView {
            kind: ViewKind::Xy(XyView::default()),
            place: Place::Tab(ViewId(1)),
        });
        let view = state.views().active().id;
        for name in ["y", "x", "z"] {
            state.apply(Intent::SetChannelInView {
                view,
                channel: channel(name),
                shown: true,
            });
        }
        state.apply(Intent::SetXyStyle {
            view,
            style: XyStyle::Lines,
        });
        state.apply(Intent::SetXyEqualAspect { view, equal: true });
        state.apply(Intent::SetLimitLines { view, shown: false });
        state.apply(Intent::SetPlotTime {
            view,
            linked: false,
        });
        view
    };
    first.run();
    press_save(&mut first, true);
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(text.contains(r#""kind": "xy""#), "{text}");

    let mut second = headless_choosing(Vec::new());
    open_workspace(&mut second, &saved);
    assert!(notices(&second).is_empty(), "{:?}", notices(&second));
    let find = |harness: &Harness<'_, OctantApp>| {
        harness
            .state()
            .state
            .views()
            .iter()
            .find_map(|view| match &view.kind {
                ViewKind::Xy(xy) => Some((view.id, view.title.clone(), xy.clone())),
                _ => None,
            })
    };
    let (id, title, xy) = find(&second).expect("the XY view came back");
    let (_, first_title, first_xy) = find(&first).unwrap();
    assert_eq!(id, view);
    assert_eq!(title, first_title);
    assert_eq!(xy, first_xy);
    assert_eq!(xy.x(), Some(&channel("y")), "the first channel is X");
    assert_eq!(xy.ys(), [channel("x"), channel("z")]);
    assert_eq!(xy.style, XyStyle::Lines);
    assert!(matches!(xy.time, PlotTime::Own(..)), "its own time range");
    assert!(xy.equal_aspect && xy.hide_limit_lines);
    second.state_mut().state.apply(Intent::SetActiveView(id));
    second.run();
}

#[test]
fn while_a_workspace_opens_the_panel_says_so_and_what_is_open_stays_usable() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let folder = Folder::new("workspace-opening-panel");
    let (bench, hop) = copy_recordings(&folder);
    let release = Arc::new(AtomicBool::new(false));
    let held = Arc::clone(&release);
    let mut harness = headless_with_files(move || {
        Files::with_picker(Box::new(|_| None)).with_workspace_reader(Arc::new(move |path| {
            super::wait_until("the test to release the workspace", || {
                if held.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err("held".to_owned())
                }
            });
            crate::files::workspaces::read_workspace(path)
        }))
    });
    drop_files(&mut harness, vec![bench]);
    wait_for_loads(&mut harness);

    drop_files(&mut harness, vec![fixture("workspace_v1.octant")]);
    harness.step();
    harness.step();
    assert!(
        harness
            .query_by_label("Opening workspace workspace_v1.octant\u{2026}")
            .is_some(),
        "the Sources panel says the workspace is opening"
    );
    assert_eq!(
        harness.state().state.sources().len(),
        1,
        "what was open stays open until the workspace is applied"
    );
    drop_files(&mut harness, vec![hop]);
    harness.step();
    harness.step();
    assert!(
        harness
            .query_by_label("hop_test.csv waits for the workspace\u{2026}")
            .is_some(),
        "a file asked for meanwhile is shown waiting"
    );
    assert_eq!(
        harness.state().state.opening().len(),
        0,
        "and has not started"
    );

    release.store(true, Ordering::SeqCst);
    wait_for_loads(&mut harness);
    assert!(harness.state().state.workspace().is_some());
    assert!(harness
        .query_by_label("Opening workspace workspace_v1.octant\u{2026}")
        .is_none());
}

/// Builds a window that opens `files` on its first frame, as `octant
/// <file>...` does, and runs it until it settles.
fn launched_with(files: Vec<PathBuf>) -> Harness<'static, OctantApp> {
    let mut harness = app_harness()
        .with_size(super::DESKTOP_VIEWPORT)
        .with_step_dt(super::DEFAULT_STEP)
        .renderer(super::BlankScreenshots)
        .build_eframe(move |creation_context| {
            OctantApp::new(&creation_context.egui_ctx, super::no_dialog()).with_files_to_open(files)
        });
    wait_for_loads(&mut harness);
    harness
}

#[test]
fn files_on_the_command_line_open_in_order_and_a_workspace_replaces_what_came_before_it() {
    use super::compare::run_started;
    let folder = Folder::new("cli-files");
    let (bench, hop) = copy_recordings(&folder);
    let saved = folder.0.join("arrangement.octant");
    let calls = Rc::new(Cell::new(0));
    let mut first = saving_to(saved.clone(), &calls);
    open_in_one_plot(&mut first, vec![bench]);
    press_save(&mut first, true);
    assert!(saved.exists());

    let early = run_started(&folder, "early", 0, 0.0);
    let later = run_started(&folder, "later", 250, 0.0);
    let harness = launched_with(vec![early, saved.clone(), later, hop]);
    let state = &harness.state().state;

    // The workspace's state: its file, its recording loaded, nothing missing.
    assert_eq!(
        state
            .workspace()
            .map(|path| path.file_name().unwrap().to_owned()),
        Some("arrangement.octant".into())
    );
    assert!(state.unresolved_sources().is_empty());
    let names: Vec<&str> = state
        .sources()
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["bench_run", "later", "hop_test"],
        "the recording given before the workspace was replaced by it; the recording \
         and the CSV given after it are kept, in the order given, after its own"
    );
    assert!(notices(&harness).is_empty(), "{:?}", notices(&harness));
}

#[test]
fn a_file_on_the_command_line_that_is_missing_is_a_notice_and_the_window_opens() {
    let folder = Folder::new("cli-missing");
    let harness = launched_with(vec![folder.0.join("gone.csv")]);
    assert!(harness.state().state.sources().is_empty());
    let texts = notices(&harness);
    assert_eq!(texts.len(), 1, "{texts:?}");
    assert!(
        texts[0].starts_with("gone.csv did not open: it could not be read"),
        "{}",
        texts[0]
    );
}
