//! # XY View Tests
//!
//! The XY view through the real app, with no GPU: adding it, refusing a channel
//! that is not a number with its reason, points and lines, equal aspect, the
//! pair under the pointer, a source with an offset, limit lines on both axes
//! and a density past 100 000 pairs.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/xy.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `new_xy_in_the_panel_menu_adds_an_xy_tab_and_says_how_to_fill_it` | test | the menu, the title, the hint, the Selection panel |
//! | `a_boolean_cannot_be_a_y_channel_and_the_notice_says_why` | test | the reducer's refusal |
//! | `an_xy_view_draws_each_pair_as_a_point_or_along_a_line` | test | the pairs counted, the style |
//! | `equal_aspect_gives_both_axes_as_many_values_to_the_point` | test | the fit before and after |
//! | `the_pointer_over_a_point_says_its_x_y_and_time` | test | the hover |
//! | `a_source_with_an_offset_pairs_with_the_samples_at_the_aligned_times` | test | two files, one moved a sample |
//! | `limit_lines_cross_both_axes_and_the_setting_turns_them_off` | test | X and Y limits |
//! | `past_100_000_pairs_the_view_draws_a_density_that_counts_every_pair` | test | the grid total |
//! | `a_density_is_drawn_in_the_color_its_channel_has_now` | test | a new color, the same pairs |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot` from `app/src/tests/mod.rs`; `crate::ui::views::xy::{SHOWN, HOVERED, LINES}`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{headless, open_in_one_plot};
use crate::app::OctantApp;
use crate::state::limits::LimitSet;
use crate::state::views::{XyStyle, XyView};
use crate::state::{Intent, Place, Rgb, ViewId, ViewKind};
use crate::tests::Folder;
use crate::ui::dock::tabs::{MENU_LABEL, NEW_XY_LABEL};
use crate::ui::views::xy::frame::Frame;
use crate::ui::views::xy::seen::{Along, Hovered, Shown, HOVERED, LINES, SHOWN};
use crate::ui::views::xy::HINT;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::{ChannelId, LimitLevel, Limits};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// An ellipse of `rows` points, ten milliseconds apart, 10 wide and 5 high.
fn ellipse(folder: &Folder, rows: usize) -> PathBuf {
    let mut text = String::from("time_ms,x,y\n");
    for row in 0..rows {
        let turn = std::f64::consts::TAU * row as f64 / rows as f64;
        writeln!(
            text,
            "{},{:.6},{:.6}",
            row * 10,
            10.0 * turn.cos(),
            5.0 * turn.sin()
        )
        .unwrap();
    }
    folder.file("ellipse.csv", &text)
}

/// Adds an XY view as a tab of the first plot, active, with `x` first and then
/// each of `ys`.
fn add_xy(harness: &mut Harness<'_, OctantApp>, x: &str, ys: &[&str]) -> ViewId {
    let state = &mut harness.state_mut().state;
    state.apply(Intent::AddView {
        kind: ViewKind::Xy(XyView::default()),
        place: Place::Tab(ViewId(1)),
    });
    let view = state.views().active().id;
    for name in std::iter::once(&x).chain(ys) {
        state.apply(Intent::SetChannelInView {
            view,
            channel: ChannelId::parse(name).unwrap(),
            shown: true,
        });
    }
    // Not `run`: it gives up after a few frames, and a long walk spans more.
    harness.step();
    view
}

/// The longest [`drawn`] waits for the walk to finish: a guard against a hang,
/// not a measure of speed. The walk is sliced by the clock, so how many frames
/// it takes depends on the machine and its load, and a step count would too.
const WALK_GUARD: Duration = Duration::from_secs(60);

/// Steps until the last frame has the pairs of every Y counted (the walk is
/// done), then returns what it drew. Fails only after [`WALK_GUARD`], saying
/// how far the walk got.
fn drawn(harness: &mut Harness<'_, OctantApp>, pairs: u64) -> Shown {
    let begun = Instant::now();
    loop {
        harness.step();
        let shown = SHOWN.with(|shown| shown.borrow().clone());
        match shown {
            Some(shown) if shown.columns.iter().all(|c| c.0 == pairs) => return shown,
            last => assert!(
                begun.elapsed() < WALK_GUARD,
                "the view never drew {pairs} pairs in {WALK_GUARD:?}; it had drawn {:?}",
                last.map(|shown| shown.columns)
            ),
        }
    }
}

/// What the pointer was over at the last frame.
fn hovered() -> Option<Hovered> {
    HOVERED.with(|hovered| hovered.borrow().clone())
}

/// Returns the XY view's state.
fn xy(harness: &Harness<'_, OctantApp>, view: ViewId) -> XyView {
    match &harness.state().state.views().get(view).unwrap().kind {
        ViewKind::Xy(xy) => xy.clone(),
        other => panic!("not an XY view: {other:?}"),
    }
}

#[test]
fn new_xy_in_the_panel_menu_adds_an_xy_tab_and_says_how_to_fill_it() {
    let folder = Folder::new("xy-menu");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![ellipse(&folder, 40)]);
    harness
        .query_all_by_label(MENU_LABEL)
        .next()
        .expect("a panel menu")
        .click();
    harness.run();
    harness.get_by_label(NEW_XY_LABEL).click();
    harness.run();
    let views = harness.state().state.views();
    assert_eq!(views.iter().count(), 2);
    assert!(matches!(views.active().kind, ViewKind::Xy(_)));
    assert_eq!(views.active().title, "XY 2");
    harness.get_by_label("xy");
    harness.get_by_label(crate::ui::views::limits_editor::SECTION_TITLE);
    assert!(
        harness
            .state()
            .state
            .views()
            .active()
            .kind
            .channels()
            .unwrap()
            .is_empty(),
        "{HINT}"
    );
}

#[test]
fn a_boolean_cannot_be_a_y_channel_and_the_notice_says_why() {
    let folder = Folder::new("xy-boolean");
    let path = folder.file(
        "flags.csv",
        "time_ms,x,on\n0,1,true\n10,2,false\n20,3,true\n",
    );
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![path]);
    let view = add_xy(&mut harness, "flags/x", &["flags/on"]);
    assert_eq!(
        xy(&harness, view).channels,
        [ChannelId::parse("flags/x").unwrap()],
        "the boolean is not in the view"
    );
    let notices: Vec<String> = harness
        .state()
        .state
        .notices()
        .iter()
        .map(|notice| notice.text.clone())
        .collect();
    assert!(
        notices
            .iter()
            .any(|text| text == "on is an on/off channel; an XY view takes number channels"),
        "{notices:?}"
    );
}

#[test]
fn an_xy_view_draws_each_pair_as_a_point_or_along_a_line() {
    let folder = Folder::new("xy-points");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![ellipse(&folder, 400)]);
    let view = add_xy(&mut harness, "ellipse/x", &["ellipse/y"]);
    let shown = drawn(&mut harness, 400);
    assert_eq!(
        shown.columns,
        [(400, 400, 0, true)],
        "all counted, kept as points"
    );
    assert!(shown.pictures.is_empty(), "no picture is made of points");
    assert!(
        shown.fit.x.0 < -10.0 && shown.fit.x.1 > 10.0,
        "{:?}",
        shown.fit
    );
    assert!(shown.fit.y.0 < -5.0 && shown.fit.y.1 > 5.0);
    harness.state_mut().state.apply(Intent::SetXyStyle {
        view,
        style: XyStyle::Lines,
    });
    harness.run();
    assert_eq!(xy(&harness, view).style, XyStyle::Lines);
    assert_eq!(drawn(&mut harness, 400).columns, shown.columns);
}

#[test]
fn equal_aspect_gives_both_axes_as_many_values_to_the_point() {
    let folder = Folder::new("xy-equal");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![ellipse(&folder, 400)]);
    let view = add_xy(&mut harness, "ellipse/x", &["ellipse/y"]);
    let per_point = |shown: &Shown| {
        (
            (shown.fit.x.1 - shown.fit.x.0) / f64::from(shown.rect.width()),
            (shown.fit.y.1 - shown.fit.y.0) / f64::from(shown.rect.height()),
        )
    };
    let (x, y) = per_point(&drawn(&mut harness, 400));
    assert!(
        (x / y - 1.0).abs() > 0.05,
        "each axis fills the view: {x} {y}"
    );
    harness
        .state_mut()
        .state
        .apply(Intent::SetXyEqualAspect { view, equal: true });
    for _ in 0..30 {
        harness.step();
    }
    let (x, y) = per_point(&drawn(&mut harness, 400));
    assert!((x / y - 1.0).abs() < 1e-6, "equal: {x} {y}");
}

#[test]
fn the_pointer_over_a_point_says_its_x_y_and_time() {
    let folder = Folder::new("xy-hover");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![ellipse(&folder, 400)]);
    add_xy(&mut harness, "ellipse/x", &["ellipse/y"]);
    let shown = drawn(&mut harness, 400);
    let frame = Frame {
        rect: shown.rect,
        fit: shown.fit,
    };
    // Row 100 is a quarter turn: x 0, y 5, at 1 s.
    harness.hover_at(frame.point_of(0.0, 5.0));
    harness.step();
    harness.step();
    let over = hovered().expect("a pair under the pointer");
    assert!(
        over.x.abs() < 1e-3 && (over.y - 5.0).abs() < 1e-3,
        "{over:?}"
    );
    assert_eq!(over.time.as_deref(), Some("1.000"));
    harness.hover_at(shown.rect.left_top() + egui::vec2(2.0, 2.0));
    harness.step();
    harness.step();
    assert_eq!(hovered(), None, "nothing within reach of the corner");
}

#[test]
fn a_source_with_an_offset_pairs_with_the_samples_at_the_aligned_times() {
    let folder = Folder::new("xy-offset");
    let one = folder.file("one.csv", "time_ms,x\n0,1\n100,2\n200,3\n300,4\n");
    let two = folder.file("two.csv", "time_ms,y\n0,10\n100,20\n200,30\n300,40\n");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![one, two]);
    harness.state_mut().state.apply(Intent::SetOffset {
        source: "two".to_owned(),
        offset_ns: 100_000_000,
    });
    add_xy(&mut harness, "one/x", &["two/y"]);
    let shown = drawn(&mut harness, 3);
    let frame = Frame {
        rect: shown.rect,
        fit: shown.fit,
    };
    // At 200 ms X is 3 and Y, shown 100 ms later, is the 20 recorded at 100.
    harness.hover_at(frame.point_of(3.0, 20.0));
    harness.step();
    harness.step();
    let over = hovered().expect("the pair (3, 20)");
    assert_eq!((over.x, over.y), (3.0, 20.0));
    assert_eq!(over.time.as_deref(), Some("0.200"));
}

#[test]
fn limit_lines_cross_both_axes_and_the_setting_turns_them_off() {
    let folder = Folder::new("xy-limits");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![ellipse(&folder, 400)]);
    let view = add_xy(&mut harness, "ellipse/x", &["ellipse/y"]);
    let limit =
        |channel: &str, warning: Option<f64>, alarm: Option<f64>| Intent::SetChannelLimits {
            channel: ChannelId::parse(channel).unwrap(),
            limits: Some(LimitSet {
                warning: warning.map(|high| Limits::new(None, Some(high)).unwrap()),
                alarm: alarm.map(|high| Limits::new(None, Some(high)).unwrap()),
                range: None,
                ..LimitSet::default()
            }),
        };
    harness
        .state_mut()
        .state
        .apply(limit("ellipse/x", Some(6.0), None));
    harness
        .state_mut()
        .state
        .apply(limit("ellipse/y", None, Some(3.0)));
    drawn(&mut harness, 400);
    harness.run();
    let lines = LINES.with(|lines| lines.borrow().clone());
    assert!(
        lines.contains(&(Along::X, 6.0, LimitLevel::Warning)),
        "{lines:?}"
    );
    assert!(
        lines.contains(&(Along::Y, 3.0, LimitLevel::Alarm)),
        "{lines:?}"
    );
    assert_eq!(lines.len(), 2);
    harness
        .state_mut()
        .state
        .apply(Intent::SetLimitLines { view, shown: false });
    harness.run();
    assert!(xy(&harness, view).hide_limit_lines);
    assert!(LINES.with(|lines| lines.borrow().is_empty()));
}

#[test]
fn past_100_000_pairs_the_view_draws_a_density_that_counts_every_pair() {
    const ROWS: usize = 120_000;
    let folder = Folder::new("xy-density");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![ellipse(&folder, ROWS)]);
    add_xy(&mut harness, "ellipse/x", &["ellipse/y"]);
    let shown = drawn(&mut harness, ROWS as u64);
    let (pairs, counted, off_grid, points) = shown.columns[0];
    assert!(!points, "no points past 100 000 pairs");
    assert_eq!(counted + off_grid, pairs, "every pair is in the grid");
    assert_eq!(pairs, ROWS as u64);
}

#[test]
fn a_density_is_drawn_in_the_color_its_channel_has_now() {
    const ROWS: usize = 100_100;
    let folder = Folder::new("xy-density-color");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![ellipse(&folder, ROWS)]);
    add_xy(&mut harness, "ellipse/x", &["ellipse/y"]);
    drawn(&mut harness, ROWS as u64);
    let y = ChannelId::parse("ellipse/y").unwrap();
    let picked = Rgb([12, 200, 90]);
    let mut colors = Vec::new();
    for color in [None, Some(picked)] {
        let channel = y.clone();
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetChannelColor { channel, color });
        harness.step();
        colors.extend(drawn(&mut harness, ROWS as u64).pictures);
    }
    assert_eq!(colors.len(), 2, "one picture each time: {colors:?}");
    assert_eq!(colors[1], egui::Color32::from_rgb(12, 200, 90));
    assert_ne!(colors[0], colors[1]);
}

#[test]
fn wide_values_get_the_room_their_labels_need_and_the_plot_then_holds_still() {
    let folder = Folder::new("xy-wide");
    let mut text = String::from("time_ms,x,small,large\n");
    for row in 0..100 {
        writeln!(text, "{},{row},{row},{}", row * 10, row * -200_000_i64).unwrap();
    }
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![folder.file("wide.csv", &text)]);
    let mut left = |y: &str| {
        add_xy(&mut harness, "wide/x", &[y]);
        let first = drawn(&mut harness, 100).rect.left();
        harness.run_steps(3);
        let settled = drawn(&mut harness, 100).rect.left();
        harness.run_steps(3);
        assert!((drawn(&mut harness, 100).rect.left() - settled).abs() < 0.01);
        (first, settled)
    };
    let small = left("wide/small");
    assert!((small.0 - small.1).abs() < 0.01, "{small:?}");
    // `-20000000` is wider than the room there is for a usual value.
    let large = left("wide/large");
    assert!(large.1 > small.1 + 5.0, "{large:?} {small:?}");
}
