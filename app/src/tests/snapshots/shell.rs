//! # Snapshots of the Shell
//!
//! The window around the views: the welcome page, both themes, the laptop
//! display, the Find box, the notices and the Settings dialog.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/shell.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `shell_matches_baseline` | `octant_shell.png` | 1920 × 1080 at 100 % |
//! | `shell_in_the_light_theme_matches_baseline` | `octant_shell_light.png` | 1920 × 1080 at 100 %, light color scheme |
//! | `shell_on_a_laptop_display_matches_baseline` | `octant_shell_laptop.png` | 1536 × 888 at 125 % |
//! | `the_welcome_pictures_match_their_baselines` | `octant_welcome_turn.png`, `_burn`, `_liftoff`, `_ascent` | 1920 × 1080 at 100 %, dark, the welcome page with each picture but the default; `octant_welcome_turn_light.png`: Turn in the light theme |
//! | `the_settings_dialog_matches_baseline` | `octant_settings_dialog.png` | 1920 × 1080 at 100 %, the Settings dialog open: Dark chosen, the live memory at 1 024 MiB, the samples a channel keeps at 64 channels |
//! | `the_list_of_shortcuts_matches_baseline` | `octant_shortcuts_dialog.png` | 1920 × 1080 at 100 %, what each key does |
//! | `the_settings_dialog_in_the_light_theme_matches_baseline` | `octant_settings_dialog_light.png` | the same in the light theme |
//! | `many_channels_on_a_laptop_match_baseline` | `octant_shell_many_channels.png` | 1536 × 888 at 125 %, `hop_test.csv` (10 channels) open |
//! | `shell_with_a_recording_matches_baseline` | `octant_shell_recording.png` | 1920 × 1080 at 100 %, `bench_run.csv` open |
//! | `the_selection_panel_matches_baseline` | `octant_shell_selection.png` | 1920 × 1080 at 100 %, an overlay with cursors and the Selection panel showing its plot, every section open |
//! | `the_welcome_page_with_recent_files_matches_baseline` | `octant_welcome_recent.png` | 1920 × 1080 at 100 %, the welcome page with four files opened before |
//! | `the_find_box_matches_baseline` | `octant_find.png` | 1920 × 1080 at 100 %, `bench_run.csv` open and `p` typed in the Find box |
//! | `channel_colors_in_both_themes_match_baselines` | `octant_channel_colors.png`, `octant_channel_colors_light.png` | 1920 × 1080 at 100 %, `hop_test.csv` in each theme: its channels in their automatic colors and `counter` in the first color of the Pastel set |
//! | `the_three_notice_levels_match_baseline` | `octant_notice_levels.png` | an Info, a Warning and an Error under each other |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; baselines in `app/tests/snapshots/` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::{NoticeLevel, RecentFiles, WelcomePicture};
use crate::ui::regions::settings_dialog::SETTINGS_BUTTON;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use std::path::PathBuf;

#[test]
fn shell_matches_baseline() {
    let _guard = renderer_guard();
    assert_matches(&mut desktop(), "octant_shell");
}

/// The welcome page with files opened before.
#[test]
fn the_welcome_page_with_recent_files_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    let files = [
        "/data/recordings/bench_monday.octrec",
        "/data/recordings/motor_run_12.octrec",
        "/data/hop_test.csv",
        "/data/workspaces/engine.octant",
    ];
    harness
        .state_mut()
        .state
        .start_recent(RecentFiles::new(files.map(PathBuf::from)));
    harness.run();
    assert_matches(&mut harness, "octant_welcome_recent");
}

/// The welcome pictures other than the default, which the shell shows.
#[test]
fn the_welcome_pictures_match_their_baselines() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    for picture in WelcomePicture::ALL.into_iter().skip(1) {
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetWelcomePicture(picture));
        harness.run();
        assert_matches(&mut harness, &format!("octant_welcome_{}", picture.key()));
    }
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetWelcomePicture(WelcomePicture::Turn));
    state.apply(Intent::SetColorScheme(ColorScheme::Light));
    harness.run();
    assert_matches(&mut harness, "octant_welcome_turn_light");
}

/// The Find box over an open recording, with a letter typed.
#[test]
fn the_find_box_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    drop_files(&mut harness, vec![fixture("bench_run.csv")]);
    wait_for_loads(&mut harness);
    harness.run_steps(8);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    harness.run_steps(3);
    harness.event(egui::Event::Text("p".to_owned()));
    harness.run_steps(3);
    assert_matches(&mut harness, "octant_find");
}

/// The shell in the light color scheme, switched through the same intent the
/// top-bar toggle sends.
#[test]
fn shell_in_the_light_theme_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    harness
        .state_mut()
        .state
        .apply(Intent::SetColorScheme(ColorScheme::Light));
    harness.run();
    assert_matches(&mut harness, "octant_shell_light");
}

/// Eight channels in their automatic colors and one in a color of the
/// picker's sets, in both themes: each keeps its hue.
#[test]
fn channel_colors_in_both_themes_match_baselines() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    drop_files(&mut harness, vec![fixture("hop_test.csv")]);
    wait_for_loads(&mut harness);
    harness.state_mut().state.apply(Intent::SetChannelColor {
        channel: "hop_test/counter".parse().unwrap(),
        color: Some(crate::theme::palette::PALE_SETS[0].1[0]),
    });
    for (scheme, name) in [
        (ColorScheme::Dark, "octant_channel_colors"),
        (ColorScheme::Light, "octant_channel_colors_light"),
    ] {
        harness
            .state_mut()
            .state
            .apply(Intent::SetColorScheme(scheme));
        harness.run_steps(20);
        assert_matches(&mut harness, name);
    }
}

/// A maximized laptop window at 125 %: a common Windows display scale where
/// logical sizes land on fractional physical pixels.
#[test]
fn shell_on_a_laptop_display_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = harness(LAPTOP_VIEWPORT, 1.25);
    harness.run();
    assert_matches(&mut harness, "octant_shell_laptop");
}

/// The fixture recording open: its channels in Sources, the totals in the
/// top bar.
#[test]
fn shell_with_a_recording_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    assert_matches(&mut harness, "octant_shell_recording");
}

/// Ten channels on a laptop at 125 %: every lane in view, with its value
/// axis, and the traces clear of every edge.
#[test]
fn many_channels_on_a_laptop_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = harness(LAPTOP_VIEWPORT, 1.25);
    harness.run();
    open_in_one_plot(&mut harness, vec![fixture("hop_test.csv")]);
    assert_matches(&mut harness, "octant_shell_many_channels");
}

/// The bench run in an overlay with cursors, and the Selection panel showing
/// its plot: header, Channels, Value axis, Display and Measurement.
#[test]
fn the_selection_panel_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = bench();
    place_cursors(&mut harness, ViewId(1), 1_000, 4_000);
    harness.run();
    assert_matches(&mut harness, "octant_shell_selection");
}

/// An Info notice (a file went where) above a Warning (something happened with
/// a problem) and an Error: the three levels side by side.
#[test]
fn the_three_notice_levels_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    {
        let state = &mut harness.state_mut().state;
        state.notify(
            NoticeLevel::Info,
            "Exported run to C:/Users/me/Documents/run.csv: 100 rows, 400 samples.".to_owned(),
        );
        state.notify(
            NoticeLevel::Warning,
            "Opened bad.csv with 3 unreadable rows.".to_owned(),
        );
        state.notify(
            NoticeLevel::Error,
            "The export of run to run.csv failed: access is denied.".to_owned(),
        );
    }
    harness.run();
    assert_matches(&mut harness, "octant_notice_levels");
}

/// The Settings dialog open over the empty shell, in the dark theme: the
/// theme choice with Dark chosen, the live memory slider at its default of
/// 1 024 MiB, the samples a channel keeps at 64 channels, and the note that a
/// choice takes effect at the next connection.
#[test]
fn the_settings_dialog_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    assert_matches(&mut harness, "octant_settings_dialog");
}

/// The list of shortcuts F1 opens, over the empty shell.
#[test]
fn the_list_of_shortcuts_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    harness.key_press(egui::Key::F1);
    harness.run();
    assert_matches(&mut harness, "octant_shortcuts_dialog");
}

/// The same dialog in the light theme, with Light chosen.
#[test]
fn the_settings_dialog_in_the_light_theme_matches_baseline() {
    let _guard = renderer_guard();
    let mut harness = desktop();
    harness
        .state_mut()
        .state
        .apply(Intent::SetColorScheme(ColorScheme::Light));
    harness.run();
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    assert_matches(&mut harness, "octant_settings_dialog_light");
}
