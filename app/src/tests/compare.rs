//! # Compare Tests
//!
//! Comparing two runs through the real app, with no GPU: the whole path
//! (two recordings of the core's simulator, the second started 250 ms
//! later, aligned on a state's transition and compared: B's samples are drawn
//! at A's x and the difference is exactly 0), a change of offset and its
//! recompute, a removed source, a workspace that recomputes the difference
//! when it opens, and the frame that goes on while a difference is computed.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/compare.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_same_run_started_later_aligns_on_a_transition_and_differs_by_exactly_zero` | test | the whole path: Mark transitions, Align on the events, Compare |
//! | `a_workspace_computes_the_difference_again_when_it_opens` | test | save, reopen, the definition and not the values |
//! | `the_frame_goes_on_while_a_difference_is_computed` | test | the state shows it running, and then done, while frames are drawn |
//! | `compare_needs_exactly_two_sources_and_says_why` | test | the menu entry, disabled with its reason |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `headless_with_files`, `open_in_one_plot`, `step_until` from `app/src/tests/mod.rs`; `START` from `app/src/tests/recorded.rs` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{Column, Recorded, START};
use super::{drop_files, headless, headless_with_files, open_in_one_plot, step_until};
use crate::app::OctantApp;
use crate::files::Files;
use crate::state::difference::DERIVED;
use crate::state::{align, Intent};
use crate::tests::Folder;
use crate::ui::regions::align_form::{ALIGN, ALIGN_ON_EVENTS};
use crate::ui::regions::source_explorer::menu::{COMPARE, COMPARE_NEEDS_TWO, COMPARE_TOO_MANY};
use crate::ui::regions::source_explorer::transitions::{FORM_MARK, MARK_TRANSITIONS};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::ingest::simulator::simulated_value;
use octant_origin::{compute, ChannelId, Timestamp};
use std::path::PathBuf;
use std::sync::Arc;

/// Lines of a recording.
const LINES: i64 = 400;
/// `LINES` as a count.
const LINE_COUNT: usize = 400;
/// How much later the second run started.
const LATER_MS: i64 = 250;

/// Writes `name`.octrec (`bias` added to every `level`): `LINES` lines at 100 Hz starting `late_ms` after
/// `START`, with the simulator's values for `level` and a state `mode` that is
/// RUN from line 100 to 199 and from 300. Returns its path.
pub(super) fn run_started(folder: &Folder, name: &str, late_ms: i64, bias: f64) -> PathBuf {
    let start = START + late_ms * 1_000_000;
    let at = |line: i64| Timestamp::from_nanos(start + line * 10_000_000);
    let level = |line: i64| simulated_value(7, 0, u64::try_from(line).unwrap()) + bias;
    let mode = |line: i64| f64::from(u8::from((100..200).contains(&line) || line >= 300));
    Recorded::of(name, at(0))
        .over("simulator")
        .run_by("Ana")
        .column(Column::new("level", 0..LINES, at, level).unit("bar"))
        .column(Column::new("mode", 0..LINES, at, mode).states(&["IDLE", "RUN"]))
        .write(folder, name)
}

/// Marks the changes into `value` of the `mode` channel of the `index`th source
/// (top to bottom in the Sources panel) with the Mark transitions form.
pub(super) fn mark_transitions(harness: &mut Harness<'_, OctantApp>, index: usize, value: &str) {
    let mut modes: Vec<_> = harness
        .get_all_by_label("mode")
        .filter(|node| node.rect().left() < 300.0)
        .collect();
    modes.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    modes[index].click_secondary();
    harness.run();
    harness.get_by_label(MARK_TRANSITIONS).click();
    harness.run();
    harness
        .get_all_by_label(value)
        .find(|node| {
            node.accesskit_node().role() != egui::accesskit::Role::TextInput
                && node.rect().left() < 300.0
        })
        .unwrap()
        .click();
    harness.run();
    harness
        .get_all_by_label(FORM_MARK)
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap()
        .click();
    harness.run();
}

/// Aligns the file `moved` on the event `event` it and `reference` both have,
/// through the Align form.
pub(super) fn align_on(
    harness: &mut Harness<'_, OctantApp>,
    (moved, reference): (&str, &str),
    event: &str,
) {
    harness.get_by_label(moved).click_secondary();
    harness.run();
    harness.get_by_label(ALIGN).click();
    harness.run();
    // The list of the source's own events has no file name in its rows.
    harness
        .get_all_by_label_contains(event)
        .find(|node| {
            !node
                .accesskit_node()
                .label()
                .unwrap_or_default()
                .contains(reference)
        })
        .unwrap()
        .click();
    harness.run();
    harness
        .get_all_by_label_contains(event)
        .find(|node| {
            node.accesskit_node()
                .label()
                .unwrap_or_default()
                .contains(reference)
        })
        .unwrap()
        .click();
    harness.run();
    harness.get_by_label(ALIGN_ON_EVENTS).click();
    harness.run();
}

/// Chooses the two `files` with Ctrl+click, then compares them from the menu.
/// It ends with one frame, not a settled one: the click starts the
/// differences, and while one computes its spinner and its worker's repaint
/// keep asking for frames, so `Harness::run` can pass its step limit. The
/// caller waits for the differences with [`step_until`].
pub(super) fn choose_and_compare(harness: &mut Harness<'_, OctantApp>, files: [&str; 2]) {
    for name in files {
        harness
            .get_by_label(name)
            .click_modifiers(egui::Modifiers::COMMAND);
        harness.run();
    }
    harness.get_by_label(files[1]).click_secondary();
    harness.run();
    harness.get_by_label(COMPARE).click();
    harness.step();
}

fn id(text: &str) -> ChannelId {
    ChannelId::parse(text).unwrap()
}

/// The values of the channel `text`, as numbers.
fn values(harness: &Harness<'_, OctantApp>, text: &str) -> Vec<f64> {
    match harness.state().state.channel(&id(text)).unwrap().data() {
        octant_origin::DataView::Float(values) => values.to_vec(),
        other => panic!("floats, not {other:?}"),
    }
}

#[test]
fn the_same_run_started_later_aligns_on_a_transition_and_differs_by_exactly_zero() {
    let folder = Folder::new("compare-done");
    let a = run_started(&folder, "a", 0, 0.0);
    let b = run_started(&folder, "b", LATER_MS, 0.0);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![a, b]);
    harness.run();
    mark_transitions(&mut harness, 0, "RUN");
    mark_transitions(&mut harness, 1, "RUN");
    align_on(&mut harness, ("b.octrec", "a.octrec"), "RUN 1");
    let offset = -LATER_MS * 1_000_000;
    assert_eq!(harness.state().state.source_offset("b"), offset);
    let views = harness.state().state.views().iter().count();
    choose_and_compare(&mut harness, ["a.octrec", "b.octrec"]);
    step_until(&mut harness, "the difference", |app| {
        !app.state.differences().is_empty() && app.state.differences_running() == 0
    });
    let state = &harness.state().state;
    // Two plots opened for the channels in common (the numbers; the states as
    // lanes), and the difference under them.
    assert_eq!(state.views().iter().count(), views + 3);
    // B's samples are drawn where A's are, sample for sample.
    let visible = state.time().unwrap().extent().clone();
    let drawn = |name: &str| {
        let channel = state.channel(&id(&format!("{name}/level"))).unwrap();
        align::visible_points(channel, state.source_offset(name), &visible, 10_000)
    };
    let (first, second) = (drawn("a"), drawn("b"));
    assert_eq!(first.points.len(), LINE_COUNT);
    assert_eq!(
        first.points.iter().map(|p| p.time).collect::<Vec<_>>(),
        second.points.iter().map(|p| p.time).collect::<Vec<_>>(),
        "the same x for each sample"
    );
    // B is dashed, A is not, and the difference is exactly 0 everywhere.
    assert!(state.display(&id("b/level")).unwrap().dashed);
    assert!(!state.display(&id("a/level")).unwrap().dashed);
    let difference = values(&harness, "derived/level_diff");
    assert_eq!(difference.len(), LINE_COUNT);
    assert!(
        difference
            .iter()
            .all(|value| value.to_bits() == 0.0_f64.to_bits()),
        "{:?}",
        difference.iter().find(|value| **value != 0.0)
    );
    // Move B by 10 ms: the difference is computed again, and is not 0. Move
    // it back: exactly 0 again.
    harness.state_mut().state.apply(Intent::SetOffset {
        source: "b".to_owned(),
        offset_ns: offset + 10_000_000,
    });
    assert_eq!(harness.state().state.differences_running(), 1);
    step_until(&mut harness, "the difference again", |app| {
        app.state.differences_running() == 0
    });
    assert!(values(&harness, "derived/level_diff")
        .iter()
        .any(|value| value.is_finite() && *value != 0.0));
    harness.state_mut().state.apply(Intent::SetOffset {
        source: "b".to_owned(),
        offset_ns: offset,
    });
    step_until(&mut harness, "the difference back", |app| {
        app.state.differences_running() == 0
    });
    assert!(values(&harness, "derived/level_diff")
        .iter()
        .all(|value| value.to_bits() == 0.0_f64.to_bits()));
    // Remove B: the difference goes, with a notice.
    harness
        .state_mut()
        .state
        .apply(Intent::RemoveSource("b".to_owned()));
    harness.run();
    let state = &harness.state().state;
    assert!(state.differences().is_empty());
    assert!(state.sources().iter().all(|source| source.name != DERIVED));
    assert!(state
        .notices()
        .iter()
        .any(|notice| notice.text.contains("went with b.octrec")));
}

#[test]
fn a_workspace_computes_the_difference_again_when_it_opens() {
    let folder = Folder::new("compare-workspace");
    let a = run_started(&folder, "a", 0, 0.0);
    let b = run_started(&folder, "b", LATER_MS, 0.0);
    let workspace = folder.0.join("compared.octant");
    {
        let path = workspace.clone();
        let mut harness = headless_with_files(move || {
            Files::with_picker(Box::new(|_| None))
                .with_save_picker(Box::new(move |_, _| Some(path.clone())))
        });
        open_in_one_plot(&mut harness, vec![a, b]);
        harness.run();
        harness.state_mut().state.apply(Intent::SetOffset {
            source: "b".to_owned(),
            offset_ns: -LATER_MS * 1_000_000,
        });
        harness.state_mut().state.apply(Intent::Compare {
            a: "a".to_owned(),
            b: "b".to_owned(),
        });
        step_until(&mut harness, "the difference", |app| {
            app.state.differences_running() == 0 && !app.state.differences().is_empty()
        });
        harness.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::S,
        );
        harness.run();
        harness.run();
    }
    // The file holds the definition, never the values.
    let text = std::fs::read_to_string(&workspace).unwrap();
    assert!(text.contains("\"difference\""), "{text}");
    assert!(text.contains("derived/level_diff"));
    assert!(
        !text.contains("\"derived\""),
        "the derived source is not a recording"
    );
    let mut harness = headless();
    drop_files(&mut harness, vec![workspace]);
    // Not `wait_for_loads`: its settled last frame can come while the
    // difference the workspace restores is computing, and that frame's
    // spinner and worker repaint pass `Harness::run`'s step limit.
    step_until(&mut harness, "the difference to be computed again", |app| {
        app.state.opening().is_empty()
            && app.state.differences().len() == 1
            && app.state.differences_running() == 0
    });
    let zero = values(&harness, "derived/level_diff");
    assert_eq!(zero.len(), LINE_COUNT);
    assert!(zero
        .iter()
        .all(|value| value.to_bits() == 0.0_f64.to_bits()));
    let state = &harness.state().state;
    assert!(
        state
            .views()
            .iter()
            .filter_map(|view| view.kind.plot())
            .any(|plot| plot.channels == [id("derived/level_diff")]),
        "the saved plot holds it again"
    );
    assert!(
        state.display(&id("b/level")).unwrap().dashed,
        "B is still dashed"
    );
}

#[test]
fn the_frame_goes_on_while_a_difference_is_computed() {
    let folder = Folder::new("compare-frames");
    let a = run_started(&folder, "a", 0, 0.0);
    let b = run_started(&folder, "b", 0, 0.0);
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Mutex::new(wait);
    let mut harness = headless();
    let app = harness.state_mut();
    app.differences().set_compute(Arc::new(move |a, b, offset| {
        // The worker holds here until the test lets it go.
        let _ = wait.lock().unwrap().recv();
        compute::difference(a, b, offset)
    }));
    open_in_one_plot(&mut harness, vec![a, b]);
    harness.run();
    harness.state_mut().state.apply(Intent::Compare {
        a: "a".to_owned(),
        b: "b".to_owned(),
    });
    // Frames are drawn, and every one of them sees the difference still
    // running: the worker, not the frame, is doing it.
    for _ in 0..20 {
        harness.step();
        assert_eq!(harness.state().state.differences_running(), 1);
    }
    release.send(()).unwrap();
    step_until(&mut harness, "the difference to be done", |app| {
        app.state.differences_running() == 0
    });
    assert!(values(&harness, "derived/level_diff")
        .iter()
        .all(|value| value.to_bits() == 0.0_f64.to_bits()));
}

#[test]
fn compare_needs_exactly_two_sources_and_says_why() {
    let folder = Folder::new("compare-two");
    let a = run_started(&folder, "a", 0, 0.0);
    let b = run_started(&folder, "b", 0, 0.0);
    let c = run_started(&folder, "c", 0, 0.0);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![a, b, c]);
    harness.run();
    let reason = |harness: &mut Harness<'_, OctantApp>| {
        harness.get_by_label("a.octrec").click_secondary();
        harness.run();
        let node = harness.get_by_label(COMPARE);
        let disabled = node.accesskit_node().is_disabled();
        harness.key_press(egui::Key::Escape);
        harness.run();
        disabled
    };
    assert!(reason(&mut harness), "none chosen");
    for (name, disabled) in [("a.octrec", true), ("b.octrec", false), ("c.octrec", true)] {
        harness
            .get_by_label(name)
            .click_modifiers(egui::Modifiers::COMMAND);
        harness.run();
        assert_eq!(reason(&mut harness), disabled, "after choosing {name}");
    }
    let chosen = harness.state().state.selected_sources().to_vec();
    assert_eq!(chosen, ["a", "b", "c"]);
    assert!(!COMPARE_NEEDS_TWO.is_empty() && !COMPARE_TOO_MANY.is_empty());
}
