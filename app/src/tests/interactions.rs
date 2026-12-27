//! # Interaction Tests
//!
//! Drives the real shell through clicks and checks the resulting state and
//! what is on screen. Each test covers one path from a widget to its effect.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/interactions.rs` | Tests | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `the_shell_shows_every_region` | the home cell, the three panel titles and every top-bar control are on screen |
//! | `panel_toggles_hide_and_show_their_regions` | top-bar toggles → [`PanelVisibility`](crate::ui::PanelVisibility) |
//! | `the_theme_toggle_switches_between_dark_and_light` | theme toggle → `SetColorScheme` → egui's theme, both ways |
//! | `a_theme_switch_snapshots_the_old_look_then_cross_fades` | toggle → snapshot of the old look → switch between frames → fade → done; the old theme stays until the snapshot is in |
//! | `switching_back_before_the_snapshot_arrives_cancels_the_switch` | the scheme changes back before the snapshot is in: no switch, no fade |
//! | `a_double_click_on_the_theme_toggle_ends_where_it_started` | two clicks in quick succession: back to dark, settled |
//! | `a_second_switch_mid_fade_fades_again_from_the_screen_as_it_is` | a click during the fade captures the screen again and fades back |
//! | `without_screenshot_support_the_theme_still_switches` | a backend without read-back: the switch happens after the wait, without a fade |
//! | `every_combination_of_hidden_panels_works` | all eight show/hide combinations of Sources, Timeline and Selection |
//! | `panel_toggles_work_from_the_keyboard` | focus a toggle, press Space or Enter |
//! | `the_shell_holds_together_at_every_window_size_and_display_scale` | from the minimum window to 4K, at 100–200 %: every region on screen, nothing overlapping |
//! | `a_window_below_the_minimum_size_does_not_panic` | 320 × 240 and 1 × 1 still draw |
//! | `a_double_click_on_the_bar_maximizes_without_starting_a_move` | the bar's empty space: double-click → `Maximized`, never `StartDrag` |
//! | `dragging_the_bar_moves_the_window_but_clicking_a_toggle_does_not` | a press alone does nothing, moving starts the drag; a toggle click sends no window command |
//! | `an_idle_shell_asks_for_no_frames` | nothing moving: no repaint requested, so an idle app costs nothing |
//! | `the_welcome_page_has_the_window_to_itself` | the title and tagline, and no panels or panel toggles |
//! | `the_welcome_page_stays_inside_the_window_at_every_window_size` | from the minimum window to 4K, at 100 % and 125 % |
//! | `ctrl_k_finds_a_channel_and_enter_goes_to_it` | Ctrl K, a channel's name, Enter: the view that shows it is active |
//! | `the_find_box_runs_commands_and_closes_with_escape_or_a_click_outside` | a command by part of its name; nothing found; Escape; the top bar's field; a press outside |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `headless_with`, `BlankScreenshots`, `NoScreenshots` from `app/src/tests/mod.rs` (no GPU needed); `crate::state::ColorScheme`; `crate::theme` (`MIN_WINDOW_SIZE`, `TOP_BAR_HEIGHT`); `egui_kittest` |
//! | Used by | `cargo test` (all platforms) |
//!
//! Single-node queries panic when two widgets share a label, so these tests
//! also keep every accessible label in the shell unique.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{
    app_harness, headless, headless_with, BlankScreenshots, NoScreenshots, DESKTOP_VIEWPORT,
};
use crate::app::OctantApp;
use crate::state::{ColorScheme, Intent};
use crate::theme;
use crate::ui::regions::window_frame;
use crate::ui::regions::workspace::welcome;
use crate::ui::PanelVisibility;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

/// The three hideable regions, by the title they show.
const REGIONS: [&str; 3] = ["Sources", "Timeline", "Selection"];
/// Enough frames for any theme switch to finish.
const SWITCH_FRAMES: usize = 20;

/// Returns the window commands the last frame sent.
fn window_commands(harness: &Harness<'_, OctantApp>) -> Vec<egui::ViewportCommand> {
    harness
        .output()
        .viewport_output
        .values()
        .flat_map(|viewport| viewport.commands.iter().cloned())
        .collect()
}

/// Sends a primary-button press or release at `pos`.
fn primary_button(harness: &mut Harness<'_, OctantApp>, pos: egui::Pos2, pressed: bool) {
    harness.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
}

/// Steps until the theme switch is over, and returns whether it faded.
fn finish_switch(harness: &mut Harness<'_, OctantApp>) -> bool {
    let mut faded = false;
    for _ in 0..SWITCH_FRAMES {
        harness.step();
        let transition = &harness.state().ui_state.theme_transition;
        faded |= transition.is_fading();
        if !transition.is_active() {
            return faded;
        }
    }
    panic!("the theme switch did not finish in {SWITCH_FRAMES} frames");
}

/// Opens the bench recording, so that the panels are there.
fn open_sample(harness: &mut Harness<'_, OctantApp>) {
    super::drop_files(harness, vec![super::fixture("bench_run.csv")]);
    super::wait_for_loads(harness);
    harness.run_steps(8);
}

/// The workbench with a recording open.
fn open_shell() -> Harness<'static, OctantApp> {
    let mut harness = headless();
    open_sample(&mut harness);
    harness
}

#[test]
fn the_shell_shows_every_region() {
    let harness = open_shell();
    for marker in [
        "Sources",
        "Timeline",
        "Selection",
        "Hide Sources",
        "Hide Timeline",
        "Hide Selection",
        "Switch to light theme",
    ] {
        assert!(harness.query_by_label(marker).is_some(), "{marker} missing");
    }
}

#[test]
fn panel_toggles_hide_and_show_their_regions() {
    let mut harness = open_shell();
    for region in ["Sources", "Timeline", "Selection"] {
        harness.get_by_label(&format!("Hide {region}")).click();
        harness.run();
        assert!(
            harness.query_by_label(region).is_none(),
            "{region} still shown"
        );
        harness.get_by_label(&format!("Show {region}")).click();
        harness.run();
        assert!(
            harness.query_by_label(region).is_some(),
            "{region} not back"
        );
    }
    assert_eq!(harness.state().ui_state.panels, PanelVisibility::default());
}

#[test]
fn the_theme_toggle_switches_between_dark_and_light() {
    let mut harness = headless();
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Dark);
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);

    harness.get_by_label("Switch to light theme").click();
    harness.run();
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Light);
    assert_eq!(harness.ctx.theme(), egui::Theme::Light);
    assert!(harness.query_by_label("Switch to light theme").is_none());

    harness.get_by_label("Switch to dark theme").click();
    harness.run();
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Dark);
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);
}

/// A switch snapshots the old look, keeps showing it until the snapshot is
/// in, switches egui between two frames, then fades the snapshot out. egui
/// never changes theme while the snapshot is pending, so no frame mixes the
/// two themes (a flash of black or white outlines).
#[test]
fn a_theme_switch_snapshots_the_old_look_then_cross_fades() {
    let mut harness = headless();
    harness.get_by_label("Switch to light theme").click();
    let mut faded = false;
    for _ in 0..12 {
        harness.step();
        let app = harness.state();
        let transition = &app.ui_state.theme_transition;
        if transition.is_active() && !transition.is_fading() {
            assert_eq!(
                harness.ctx.theme(),
                egui::Theme::Dark,
                "the old theme stays until the snapshot of it is in"
            );
        }
        faded |= transition.is_fading();
        if app.state.color_scheme() == ColorScheme::Light && !transition.is_active() {
            break;
        }
    }
    assert!(faded, "the old look was faded out");
    assert_eq!(harness.ctx.theme(), egui::Theme::Light);
    assert!(!harness.state().ui_state.theme_transition.is_active());
}

/// The scheme changes back while the snapshot is still on its way: the switch
/// is dropped, with no theme change and no fade. Driven through the state,
/// because two clicks are never that close together.
#[test]
fn switching_back_before_the_snapshot_arrives_cancels_the_switch() {
    let mut harness = headless();
    let set = |harness: &mut Harness<'_, OctantApp>, scheme| {
        harness
            .state_mut()
            .state
            .apply(Intent::SetColorScheme(scheme));
    };
    set(&mut harness, ColorScheme::Light);
    harness.step();
    let transition = &harness.state().ui_state.theme_transition;
    assert!(transition.is_active() && !transition.is_fading());
    set(&mut harness, ColorScheme::Dark);
    let faded = finish_switch(&mut harness);
    assert!(!faded, "nothing to fade when the scheme never changed");
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);
}

/// A double-click on the toggle: the first click's fade is under way when
/// the second arrives, so it fades back. It ends dark and settled.
#[test]
fn a_double_click_on_the_theme_toggle_ends_where_it_started() {
    let mut harness = headless();
    harness.get_by_label("Switch to light theme").click();
    harness.step();
    harness.get_by_label("Switch to light theme").click();
    finish_switch(&mut harness);
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Dark);
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);
}

#[test]
fn a_second_switch_mid_fade_fades_again_from_the_screen_as_it_is() {
    let mut harness = headless();
    harness.get_by_label("Switch to light theme").click();
    for _ in 0..SWITCH_FRAMES {
        harness.step();
        if harness.state().ui_state.theme_transition.is_fading() {
            break;
        }
    }
    assert!(harness.state().ui_state.theme_transition.is_fading());
    assert_eq!(harness.ctx.theme(), egui::Theme::Light);

    harness.get_by_label("Switch to dark theme").click();
    harness.step();
    let transition = &harness.state().ui_state.theme_transition;
    assert!(
        transition.is_active() && !transition.is_fading(),
        "a new snapshot is taken of the screen mid-fade"
    );
    assert!(finish_switch(&mut harness), "the second switch fades too");
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Dark);
    assert_eq!(harness.ctx.theme(), egui::Theme::Dark);
}

#[test]
fn without_screenshot_support_the_theme_still_switches() {
    let mut harness = headless_with(DESKTOP_VIEWPORT, 1.0, NoScreenshots);
    harness.get_by_label("Switch to light theme").click();
    let faded = finish_switch(&mut harness);
    assert!(!faded, "no snapshot, so no fade");
    assert_eq!(harness.ctx.theme(), egui::Theme::Light);
}

#[test]
fn every_combination_of_hidden_panels_works() {
    let mut harness = open_shell();
    for mask in 0..8_u8 {
        for (bit, region) in REGIONS.iter().enumerate() {
            let want_shown = mask & (1 << bit) == 0;
            let shown = harness.query_by_label(&format!("Hide {region}")).is_some();
            if shown != want_shown {
                let action = if shown { "Hide" } else { "Show" };
                harness.get_by_label(&format!("{action} {region}")).click();
                harness.run();
            }
        }
        for (bit, region) in REGIONS.iter().enumerate() {
            let want_shown = mask & (1 << bit) == 0;
            assert_eq!(
                harness.query_by_label(region).is_some(),
                want_shown,
                "{region} with mask {mask:03b}"
            );
        }
    }
}

#[test]
fn panel_toggles_work_from_the_keyboard() {
    let mut harness = open_shell();
    for key in [egui::Key::Space, egui::Key::Enter] {
        harness.get_by_label("Hide Sources").focus();
        harness.run();
        harness.key_press(key);
        harness.run();
        assert!(!harness.state().ui_state.panels.sources, "{key:?} hides");
        harness.get_by_label("Show Sources").focus();
        harness.run();
        harness.key_press(key);
        harness.run();
        assert!(harness.state().ui_state.panels.sources, "{key:?} shows");
    }
}

#[test]
fn the_shell_holds_together_at_every_window_size_and_display_scale() {
    let sizes = [
        (theme::MIN_WINDOW_SIZE, 1.0),
        (theme::MIN_WINDOW_SIZE, 1.25),
        (egui::vec2(1280.0, 720.0), 1.0),
        (egui::vec2(1536.0, 888.0), 1.25),
        (egui::vec2(1920.0, 1080.0), 1.5),
        (egui::vec2(1920.0, 1080.0), 2.0),
        (egui::vec2(3840.0, 2160.0), 1.0),
    ];
    for (viewport, pixels_per_point) in sizes {
        let mut harness = headless_with(viewport, pixels_per_point, BlankScreenshots);
        open_sample(&mut harness);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, viewport);
        let rect = |label: &str| harness.get_by_label(label).rect();
        for label in ["Sources", "Timeline", "Selection", "Hide Sources"] {
            assert!(
                screen.contains_rect(rect(label)),
                "{label} off screen at {viewport:?} x {pixels_per_point}"
            );
        }
        assert!(
            rect("Sources").max.x < rect("Selection").min.x,
            "side panels overlap at {viewport:?} x {pixels_per_point}"
        );
        assert!(
            rect("Sources").max.y < rect("Timeline").min.y,
            "timeline overlaps Sources at {viewport:?} x {pixels_per_point}"
        );
    }
}

/// Below the minimum window size, which the native window does not allow,
/// the shell still draws without panicking.
#[test]
fn a_window_below_the_minimum_size_does_not_panic() {
    for viewport in [egui::vec2(320.0, 240.0), egui::vec2(1.0, 1.0)] {
        let harness = headless_with(viewport, 1.0, BlankScreenshots);
        assert!(harness.query_all_by_label("Octant logo").count() > 0);
    }
}

#[test]
fn a_double_click_on_the_bar_maximizes_without_starting_a_move() {
    // At 60 frames per second, so the two clicks fall inside egui's
    // double-click window (the harness default steps a quarter second).
    let mut harness = app_harness()
        .with_size(DESKTOP_VIEWPORT)
        .with_step_dt(1.0 / 60.0)
        .renderer(BlankScreenshots)
        .build_eframe(|creation_context| {
            OctantApp::new(&creation_context.egui_ctx, super::no_dialog())
        });
    harness.run();
    let empty_bar = egui::pos2(400.0, theme::TOP_BAR_HEIGHT / 2.0);
    harness.hover_at(empty_bar);
    harness.step();
    let mut commands = Vec::new();
    // One click per frame, as a real double-click arrives.
    for _ in 0..2 {
        primary_button(&mut harness, empty_bar, true);
        primary_button(&mut harness, empty_bar, false);
        harness.step();
        commands.extend(window_commands(&harness));
    }
    assert!(
        commands.contains(&egui::ViewportCommand::Maximized(true)),
        "{commands:?}"
    );
    assert!(!commands.contains(&egui::ViewportCommand::StartDrag));
}

#[test]
fn dragging_the_bar_moves_the_window_but_clicking_a_toggle_does_not() {
    let mut harness = open_shell();
    let empty_bar = egui::pos2(400.0, theme::TOP_BAR_HEIGHT / 2.0);
    let moved = empty_bar + egui::vec2(40.0, 0.0);
    harness.hover_at(empty_bar);
    harness.step();
    primary_button(&mut harness, empty_bar, true);
    harness.step();
    assert!(
        window_commands(&harness).is_empty(),
        "a press alone does not start the move"
    );
    harness.hover_at(moved);
    harness.step();
    assert!(window_commands(&harness).contains(&egui::ViewportCommand::StartDrag));
    primary_button(&mut harness, moved, false);
    harness.run();

    harness.get_by_label("Hide Timeline").click();
    harness.step();
    let commands = window_commands(&harness);
    assert!(
        !commands.contains(&egui::ViewportCommand::StartDrag)
            && !commands
                .iter()
                .any(|command| matches!(command, egui::ViewportCommand::Maximized(_))),
        "{commands:?}"
    );
    assert!(!harness.state().ui_state.panels.timeline);
}

#[test]
fn the_window_buttons_minimize_maximize_and_close_also_while_a_dialog_is_open() {
    let mut harness = headless();
    for dialog in [false, true] {
        if dialog {
            harness.state_mut().ui_state.settings_dialog.show();
            harness.run_steps(3);
        }
        for (name, command) in [
            (
                window_frame::MINIMIZE,
                egui::ViewportCommand::Minimized(true),
            ),
            (
                window_frame::MAXIMIZE,
                egui::ViewportCommand::Maximized(true),
            ),
            (window_frame::CLOSE, egui::ViewportCommand::Close),
        ] {
            let at = harness.get_by_label(name).rect().center();
            harness.hover_at(at);
            harness.step();
            primary_button(&mut harness, at, true);
            harness.step();
            primary_button(&mut harness, at, false);
            harness.step();
            let commands = window_commands(&harness);
            assert!(commands.contains(&command), "{name} {dialog}: {commands:?}");
        }
    }
}

#[test]
fn a_press_on_the_windows_edge_resizes_it_unless_it_is_maximized() {
    let mut harness = open_shell();
    let edge = egui::pos2(DESKTOP_VIEWPORT.x - 2.0, DESKTOP_VIEWPORT.y / 2.0);
    let resize = egui::ViewportCommand::BeginResize(egui::viewport::ResizeDirection::East);
    for maximized in [false, true] {
        harness
            .input_mut()
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .maximized = Some(maximized);
        harness.hover_at(edge);
        harness.run_steps(2);
        primary_button(&mut harness, edge, true);
        harness.step();
        assert_eq!(window_commands(&harness).contains(&resize), !maximized);
        primary_button(&mut harness, edge, false);
        harness.step();
    }
}

#[test]
fn an_idle_shell_asks_for_no_frames() {
    let harness = headless();
    let root = &harness.output().viewport_output[&egui::ViewportId::ROOT];
    assert_eq!(root.repaint_delay, std::time::Duration::MAX);
}

#[test]
fn the_welcome_page_has_the_window_to_itself() {
    let harness = headless();
    for label in [welcome::TITLE, welcome::TAGLINE] {
        assert!(harness.query_by_label(label).is_some(), "{label} missing");
    }
    for panel in ["Sources", "Selection", "Timeline", "Hide Sources"] {
        assert!(harness.query_by_label(panel).is_none(), "{panel} shown");
    }
}

#[test]
fn the_welcome_page_stays_inside_the_window_at_every_window_size() {
    for (viewport, pixels_per_point) in [
        (theme::MIN_WINDOW_SIZE, 1.0),
        (theme::MIN_WINDOW_SIZE, 1.25),
        (egui::vec2(1536.0, 888.0), 1.25),
        (egui::vec2(3840.0, 2160.0), 1.0),
    ] {
        let harness = headless_with(viewport, pixels_per_point, BlankScreenshots);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, viewport);
        for label in [
            welcome::TITLE,
            welcome::TAGLINE,
            welcome::OPEN_CARD,
            welcome::SAMPLE_CARD,
            welcome::DROP_HINT,
        ] {
            let rect = harness.get_by_label(label).rect();
            assert!(
                screen.contains_rect(rect),
                "{label} leaves the window at {viewport:?} x {pixels_per_point}: {rect:?}"
            );
        }
    }
}

/// Opens the Find box with Ctrl K and types `text`.
fn find(harness: &mut Harness<'_, OctantApp>, text: &str) {
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    harness.run_steps(3);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run_steps(3);
}

#[test]
fn ctrl_k_finds_a_channel_and_enter_goes_to_it() {
    let mut harness = open_shell();
    let views = |harness: &Harness<'_, OctantApp>| {
        let state = &harness.state().state;
        let active = state.views().active();
        (active.id, active.kind.channels().unwrap().to_vec())
    };
    // The active view is not the one that shows the last channel.
    let (first, shown) = views(&harness);
    let channels = &harness.state().state.sources()[0].channels;
    let other = channels
        .iter()
        .find(|channel| channel.is_numeric() && !shown.contains(channel.id()))
        .map(|channel| (channel.id().clone(), channel.label().to_owned()))
        .unwrap();
    find(&mut harness, &other.1);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(8);
    assert!(!harness.state().ui_state.finder.is_open());
    let (active, shown) = views(&harness);
    assert_ne!(active, first);
    assert!(shown.contains(&other.0));
}

#[test]
fn the_find_box_runs_commands_and_closes_with_escape_or_a_click_outside() {
    let mut harness = open_shell();
    find(&mut harness, "or show sources");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(8);
    assert!(!harness.state().ui_state.panels.sources);

    find(&mut harness, "no such thing");
    harness.get_by_label(crate::ui::regions::find::NOTHING_FOUND);
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(!harness.state().ui_state.finder.is_open());

    // The top bar's field opens it too.
    harness
        .get_by_label(crate::ui::regions::find::FIND_HINT)
        .click();
    harness.run_steps(3);
    assert!(harness.state().ui_state.finder.is_open());
    let outside = egui::pos2(900.0, 900.0);
    harness.hover_at(outside);
    primary_button(&mut harness, outside, true);
    harness.step();
    primary_button(&mut harness, outside, false);
    harness.run_steps(3);
    assert!(!harness.state().ui_state.finder.is_open());
}
