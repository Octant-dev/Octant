//! # Alerts Tests
//!
//! Alerts through the real app: the number in the top bar and the list it
//! opens, going to an alert, acknowledging, what is listed, and the marks on
//! the plots.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/alerts.rs` | Tests | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_top_bar_counts_the_alerts_and_opens_their_list` | test | the number, the list, once only |
//! | `a_click_on_an_alert_shows_its_time` | test | the time shown |
//! | `an_acknowledged_alert_no_longer_waits` | test | the buttons and the number |
//! | `a_plot_without_limit_lines_has_no_marks` | test | the marks on a plot |
//! | `pictures_of_the_alerts` | ignored test | writes pictures to look at |
//! | `a_list_says_why_it_is_empty` | test | no limits, no alerts, none that waits |
//! | `a_row_stays_where_it_is_when_newer_alerts_come` | test | a list that was scrolled |
//! | `a_list_of_thousands_draws_only_what_is_in_sight` | test | the rows drawn |
//! | `a_list_comes_to_rest_and_asks_for_no_more_frames` | test | the repaint delay |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui_kittest`; [`crate::ui::views::alerts`] |
//! | Used by | None |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{Column, Recorded};
use super::{drop_files, headless, open_in_one_plot, wait_for_loads};
use crate::app::OctantApp;
use crate::state::limits::LimitSet;
use crate::state::views::AlertsView;
use crate::state::{Intent, Place, ViewId, ViewKind};
use crate::tests::arrange::{add, add_beside};
use crate::tests::Folder;
use crate::ui::views::{alerts, limits_editor};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::{ChannelId, LimitLevel, Limits, Timestamp};
use std::fmt::Write as _;

/// A recording of `seconds` at 10 Hz whose channel `temp` is at 20, but for a
/// second in every ten: at 35, and each fifth time at 45.
pub(super) fn rig(folder: &Folder, seconds: usize) -> std::path::PathBuf {
    let mut text = "time_s,temp,calm\n".to_owned();
    for step in 0..seconds * 10 {
        let value = match (step / 10 % 10, step / 100 % 5) {
            (5, 4) => 45,
            (5, _) => 35,
            _ => 20,
        };
        let _ = writeln!(text, "{}.{},{value},1", step / 10, step % 10);
    }
    folder.file("rig.csv", &text)
}

/// The recording `board.octrec` of `channels`, each a name and its samples at
/// 10 Hz by their step, whose device was listened to until the step `until`.
pub(super) fn recording(
    folder: &Folder,
    channels: &[(&str, Vec<(i64, f64)>)],
    until: i64,
) -> std::path::PathBuf {
    let at = |step: i64| Timestamp::from_nanos(step * 100_000_000);
    let columns = channels.iter().map(|(name, samples)| {
        let samples = samples.iter().copied();
        Column::new(name, samples, |(step, _)| at(step), |(_, value)| value)
    });
    Recorded::of("board", at(0))
        .columns(columns)
        .listened_until(at(until))
        .write(folder, "board")
}

/// A recording of 100 s of the channels `temp` and `alt`, where `alt` is
/// missing from 30 s until 40 s, both are from 60 s until 65 s, and the device
/// stopped 12 s before the recording did.
fn stopping(folder: &Folder) -> std::path::PathBuf {
    let wave = |step: i64, middle: f64| (step, (step as f64 / 90.0).sin() * 8.0 + middle);
    let sent = (0..1_000).filter(|step| !(600..650).contains(step));
    let temp = sent.clone().map(|step| wave(step, 0.0)).collect();
    let alt = sent.filter(|step| !(300..400).contains(step));
    let alt = alt.map(|step| wave(step, 20.0)).collect();
    recording(folder, &[("temp", temp), ("alt", alt)], 1_120)
}

/// Limits for `temp`: a warning above 30 and an alarm above 40.
pub(super) fn limit(harness: &mut Harness<'_, OctantApp>) {
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetChannelLimits {
        channel: ChannelId::parse("rig/temp").unwrap(),
        limits: Some(LimitSet {
            warning: Limits::new(None, Some(30.0)).ok(),
            alarm: Limits::new(None, Some(40.0)).ok(),
            range: None,
            ..LimitSet::default()
        }),
    });
    harness.run();
}

/// The app with [`rig`] open and limited.
fn opened(folder: &Folder, seconds: usize) -> Harness<'static, OctantApp> {
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![rig(folder, seconds)]);
    limit(&mut harness);
    harness
}

/// Opens a list of the alerts on a page of its own.
fn list(harness: &mut Harness<'_, OctantApp>) -> ViewId {
    let kind = ViewKind::Alerts(AlertsView::default());
    let view = add(harness, Place::Page, kind);
    harness.run();
    view
}

/// The names of the rows drawn, from the top.
fn rows(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = harness
        .query_all(egui_kittest::kittest::By::new().predicate(|node| {
            let name = node.label().unwrap_or_default();
            name.starts_with("Alarm: ") || name.starts_with("Warning: ")
        }))
        .map(|node| (node.rect().top(), node.accesskit_node().label().unwrap()))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, name)| name).collect()
}

#[test]
fn the_top_bar_counts_the_alerts_and_opens_their_list() {
    let folder = Folder::new("alerts-count");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![rig(&folder, 100)]);
    assert!(harness.query_by_label_contains(" waiting").is_none());
    limit(&mut harness);
    harness.get_by_label("10 alerts waiting").click();
    harness.run();
    let views = harness.state().state.views();
    let opened = views.active();
    assert!(matches!(opened.kind, ViewKind::Alerts(_)));
    assert!(opened.title.starts_with("Alerts"));
    let (opened, count) = (opened.id, views.iter().count());
    let rows = rows(&harness);
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0], "Alarm: temp at 95.000 s", "the newest at the top");
    assert_eq!(rows[1], "Warning: temp at 85.000 s");
    // Again, from another view: the same list.
    let first = harness.state().state.views().iter().next().unwrap().id;
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetActiveView(first));
    harness.run();
    harness.get_by_label("10 alerts waiting").click();
    harness.run();
    let views = harness.state().state.views();
    assert_eq!((views.active().id, views.iter().count()), (opened, count));
}

#[test]
fn a_click_on_an_alert_shows_its_time() {
    let folder = Folder::new("alerts-go");
    let mut harness = opened(&folder, 100);
    let at = |second: i64| Timestamp::from_nanos(second * 1_000_000_000);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetVisibleRange(at(0)..=at(4)));
    let _ = list(&mut harness);
    harness.get_by_label("Alarm: temp at 45.000 s").click();
    harness.run();
    let shown = harness.state().state.time().unwrap().visible().clone();
    assert!(shown.contains(&at(45)) && shown.contains(&at(46)));
    assert_eq!(shown.end().duration_since(*shown.start()).as_secs(), 4);
}

#[test]
fn an_acknowledged_alert_no_longer_waits() {
    let folder = Folder::new("alerts-seen");
    let mut harness = opened(&folder, 30);
    let view = list(&mut harness);
    let first = |harness: &Harness<'_, OctantApp>| {
        let mut buttons: Vec<_> = harness
            .query_all_by_label(alerts::ACKNOWLEDGE_LABEL)
            .collect();
        buttons.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
        buttons[0].click();
    };
    first(&harness);
    harness.run();
    assert!(harness.query_by_label("2 alerts waiting").is_some());
    let seen: Vec<bool> = {
        let alerts = harness.state().state.alerts();
        alerts.iter().map(|alert| alert.acknowledged).collect()
    };
    assert_eq!(seen, [false, false, true], "the row of the button");
    assert_eq!(rows(&harness).len(), 3, "it is still listed");
    harness.get_by_label(alerts::WAITING_LABEL).click();
    harness.run();
    let left = ["Warning: temp at 15.000 s", "Warning: temp at 5.000 s"];
    assert_eq!(rows(&harness), left);
    let kind = &harness.state().state.views().get(view).unwrap().kind;
    let only_waiting = AlertsView { only_waiting: true };
    assert_eq!(*kind, ViewKind::Alerts(only_waiting));
    harness.get_by_label(alerts::ACKNOWLEDGE_ALL_LABEL).click();
    harness.run();
    assert!(rows(&harness).is_empty());
    assert!(harness.query_by_label_contains(" waiting").is_none());
    harness.get_by_label(alerts::ALL_LABEL).click();
    harness.run();
    assert_eq!(rows(&harness).len(), 3);
}

#[test]
fn a_state_chosen_in_the_selection_panel_raises_an_alert() {
    let folder = Folder::new("alerts-state");
    let mut harness = headless();
    let csv = "time_s,mode\n0,OFF\n1,HOT\n2,FAULT\n3,OFF\n4,OFF\n5,OFF\n";
    open_in_one_plot(&mut harness, vec![folder.file("rig.csv", csv)]);
    harness.get_by_label(limits_editor::SECTION_TITLE).click();
    harness.run();
    let choose = |harness: &mut Harness<'_, OctantApp>, level: &str| {
        let list = limits_editor::level_name("FAULT");
        let role = egui::accesskit::Role::ComboBox;
        harness.get_by_role_and_label(role, &list).click();
        harness.run();
        let offered = harness.query_all_by_label(level);
        offered.last().expect("the list offers it").click();
        harness.run();
    };
    choose(&mut harness, limits_editor::LEVELS[2].1);
    let state = &harness.state().state;
    let alert = state.alerts().iter().next().expect("it was entered");
    let details = alerts::Details::of(&alert, state);
    assert_eq!(details.short(), "mode FAULT");
    assert_eq!(details.lasted, "1.0 s");
    let view = list(&mut harness);
    assert_eq!(rows(&harness), ["Alarm: mode at 2.000 s"]);
    let remove = Intent::RemoveView(view);
    harness.state_mut().state.apply(remove);
    harness.run();
    choose(&mut harness, limits_editor::LEVELS[0].1);
    assert_eq!(harness.state().state.alerts().total(), 0);
}

#[test]
fn what_stopped_sending_is_listed_and_marked() {
    use crate::ui::views::plot::alert_marks::DRAWN;
    let folder = Folder::new("alerts-stopped");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![stopping(&folder)]);
    let plot = harness.state().state.views().active().id;
    DRAWN.with(|drawn| drawn.set(0));
    harness.step();
    let drawn = DRAWN.with(std::cell::Cell::get);
    assert_eq!(drawn, 3, "of the channel, of both, and at the end");
    let _ = list(&mut harness);
    let listed = [
        "Warning: No data from board at 99.900 s",
        "Warning: No data from board at 59.900 s",
        "Warning: No data from alt at 29.900 s",
    ];
    assert_eq!(rows(&harness), listed);
    assert!(harness.query_by_label("3 alerts waiting").is_some());
    harness.get_by_label(listed[0]).click();
    harness.run();
    let shown = harness.state().state.time().unwrap().visible().clone();
    assert_eq!(shown.end().as_nanos(), 99_900_000_000);
    assert!(shown.end().duration_since(*shown.start()).as_secs() < 10);
    let state = &mut harness.state_mut().state;
    let whole = state.time().unwrap().extent().clone();
    state.apply(Intent::SetVisibleRange(whole));
    // Without the channel that was missing, the plot has the marks of both.
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetChannelHidden {
        view: plot,
        channel: ChannelId::parse("board/alt").unwrap(),
        hidden: true,
    });
    state.apply(Intent::SetActiveView(plot));
    harness.run();
    DRAWN.with(|drawn| drawn.set(0));
    harness.step();
    assert_eq!(DRAWN.with(std::cell::Cell::get), 2);
}

#[test]
fn a_list_of_thousands_draws_only_what_is_in_sight() {
    let folder = Folder::new("alerts-many");
    let mut harness = opened(&folder, 4_000);
    let _ = list(&mut harness);
    assert_eq!(harness.state().state.alerts().total(), 400);
    let drawn = rows(&harness).len();
    assert!((5..60).contains(&drawn), "{drawn} rows");
}

#[test]
fn a_row_stays_where_it_is_when_newer_alerts_come() {
    let folder = Folder::new("alerts-stay");
    let mut harness = opened(&folder, 2_000);
    let _ = list(&mut harness);
    // Over the rows, some way down.
    let middle = harness.get_by_label("Alarm: temp at 1945.000 s").rect();
    harness.event(eframe::egui::Event::PointerMoved(middle.center()));
    harness.event(eframe::egui::Event::MouseWheel {
        unit: eframe::egui::MouseWheelUnit::Point,
        delta: eframe::egui::vec2(0.0, -600.0),
        phase: eframe::egui::TouchPhase::Move,
        modifiers: eframe::egui::Modifiers::NONE,
    });
    harness.run();
    let before = rows(&harness);
    assert_ne!(before[0], "Alarm: temp at 1995.000 s", "it is scrolled");
    // A second recording, whose alerts are all newer.
    let mut text = "time_s,temp\n".to_owned();
    for step in 0..60 {
        let _ = writeln!(text, "{},{}", 2_000 + step * 2, 20 + step % 2 * 15);
    }
    drop_files(&mut harness, vec![folder.file("late.csv", &text)]);
    wait_for_loads(&mut harness);
    let rows_before = harness.state().state.alerts().total();
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetChannelLimits {
        channel: ChannelId::parse("late/temp").unwrap(),
        limits: Some(LimitSet {
            warning: Limits::new(None, Some(30.0)).ok(),
            ..LimitSet::default()
        }),
    });
    harness.run();
    assert!(harness.state().state.alerts().total() > rows_before);
    let after = rows(&harness);
    // With two sources, a row names its own.
    let plain: Vec<String> = after
        .iter()
        .map(|row| row.replace(" \u{b7} rig", ""))
        .collect();
    assert_eq!(plain, before);
}

#[test]
fn a_plot_without_limit_lines_has_no_marks() {
    use crate::ui::views::plot::alert_marks::DRAWN;
    let folder = Folder::new("alerts-marks");
    let mut harness = opened(&folder, 100);
    let view = harness.state().state.views().active().id;
    let drawn = |harness: &mut Harness<'_, OctantApp>| {
        DRAWN.with(|drawn| drawn.set(0));
        harness.step();
        DRAWN.with(std::cell::Cell::get)
    };
    assert_eq!(drawn(&mut harness), 10);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetLimitLines { view, shown: false });
    assert_eq!(drawn(&mut harness), 0);
}

#[test]
fn a_list_says_why_it_is_empty() {
    let folder = Folder::new("alerts-none");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![rig(&folder, 4)]);
    let _ = list(&mut harness);
    let says = |harness: &Harness<'_, OctantApp>, text: &str| {
        harness.query_by_label_contains(text).is_some()
    };
    assert!(says(&harness, alerts::NO_LIMITS_TEXT));
    limit(&mut harness);
    assert!(says(&harness, alerts::NO_ALERTS_TEXT));
    let mut harness = opened(&folder, 30);
    let _ = list(&mut harness);
    harness.get_by_label(alerts::ACKNOWLEDGE_ALL_LABEL).click();
    harness.run();
    harness.get_by_label(alerts::WAITING_LABEL).click();
    harness.run();
    assert!(says(&harness, alerts::NONE_WAITS_TEXT));
}

#[test]
fn a_list_comes_to_rest_and_asks_for_no_more_frames() {
    let folder = Folder::new("alerts-rest");
    let mut harness = opened(&folder, 100);
    let _ = list(&mut harness);
    harness.run_steps(30);
    let delay = harness
        .output()
        .viewport_output
        .values()
        .map(|viewport| viewport.repaint_delay)
        .min()
        .unwrap();
    assert!(delay.as_millis() > 100, "{delay:?}");
}

/// Writes pictures of a list beside a plot and lanes, in both themes and in a
/// narrow panel, to `target/alerts`.
#[test]
#[ignore = "needs a graphics device; writes pictures to look at"]
fn pictures_of_the_alerts() {
    use crate::state::{ColorScheme, SplitAxis};
    let folder = Folder::new("alerts-pictures");
    let mut harness = super::desktop();
    open_in_one_plot(&mut harness, vec![rig(&folder, 100), stopping(&folder)]);
    limit(&mut harness);
    for axis in [SplitAxis::Column, SplitAxis::Row] {
        let kind = ViewKind::Alerts(AlertsView::default());
        add_beside(&mut harness, axis, kind);
    }
    let state = &mut harness.state_mut().state;
    let ids: Vec<_> = state.alerts().iter().map(|alert| alert.id()).collect();
    for id in ids.into_iter().take(9) {
        state.apply(Intent::AcknowledgeAlert(id));
    }
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/alerts");
    std::fs::create_dir_all(&out).unwrap();
    for (name, scheme) in [("dark", ColorScheme::Dark), ("light", ColorScheme::Light)] {
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetColorScheme(scheme));
        harness.run();
        let picture = harness.render().unwrap();
        picture.save(out.join(format!("{name}.png"))).unwrap();
    }
}

/// Writes pictures of the rules in the Selection panel to `target/alerts`, to
/// be looked at.
#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_the_rules() {
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/alerts");
    std::fs::create_dir_all(&out).unwrap();
    let mut modes = "time_s,mode\n".to_owned();
    for step in 0..120 {
        let mode = ["OFF", "STANDBY", "FIRING", "OVERHEAT", "OFF"][step / 24];
        let _ = writeln!(modes, "{step},{mode}");
    }
    let folder = Folder::new("alerts-rules-pictures");
    let files = [rig(&folder, 100), folder.file("engine.csv", &modes)];
    for (name, file) in ["hold", "states"].into_iter().zip(files) {
        let mut harness = super::desktop();
        open_in_one_plot(&mut harness, vec![file]);
        if name == "hold" {
            limit(&mut harness);
        } else {
            harness.state_mut().state.apply(Intent::SetStateLevel {
                channel: ChannelId::parse("engine/mode").unwrap(),
                state: "OVERHEAT".to_owned(),
                level: LimitLevel::Alarm,
            });
        }
        harness.get_by_label(limits_editor::SECTION_TITLE).click();
        harness.run();
        let kind = ViewKind::Alerts(AlertsView::default());
        let plot = harness.state().state.views().active().id;
        add_beside(&mut harness, crate::state::SplitAxis::Row, kind);
        harness.state_mut().state.apply(Intent::SetActiveView(plot));
        harness.run();
        let picture = harness.render().unwrap();
        picture.save(out.join(format!("rules-{name}.png"))).unwrap();
    }
}
