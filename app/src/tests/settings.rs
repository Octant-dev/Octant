//! # Settings Tests
//!
//! Runs the whole app against a settings file in a temporary folder, and
//! checks that every other harness reads and writes none.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/settings.rs` | Tests | Arturo de los Rios | 2026-12-14 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `no_harness_reads_or_writes_the_users_settings` | every constructor of `app/src/tests/mod.rs` builds an app with no settings path |
//! | `the_theme_in_the_file_is_the_one_the_app_starts_in_and_a_change_is_written` | `theme = "light"` → the app starts light; a switch back is written to the file |
//! | `a_damaged_file_gives_the_defaults_and_a_warning_that_names_the_bad_file` | the notice, the `.bad` file, the dark theme |
//! | `a_dialogs_folder_is_remembered_and_the_next_dialog_starts_there` | the Open dialog returns a path in a folder → the file holds it and the next dialog starts there |
//! | `a_saved_rectangle_is_the_window_that_opens_and_off_every_screen_means_maximized` | `viewport_for`, and the first frame's check against the monitor |
//! | `a_window_is_judged_on_the_first_normal_frame_and_not_after_it_is_on_the_monitor` | `sight` over sequences of frames: normal and restored off the screen; nothing remembered, or remembered elsewhere (the user's place); maximized, then normal and off; on the monitor, then dragged partly out |
//! | `a_rescued_window_leaves_no_off_screen_rectangle_in_the_file` | an off-screen rectangle in the file, the rescue, the close: the file holds `maximized = true` and no rectangle |
//! | `a_window_maximized_at_the_start_is_judged_when_it_first_is_normal` | maximized with an off-screen rectangle, then un-maximized: moved onto the screen, and the file keeps no rectangle |
//! | `a_window_the_user_moved_to_another_monitor_is_left_there` | maximized with nothing remembered, then normal at x = 2500 on a 1920-wide monitor: no viewport command, and the file keeps x = 2500 |
//! | `the_window_is_written_once_when_the_app_closes` | `on_exit` writes the last normal rectangle and whether it was maximized |
//! | `the_settings_button_opens_a_dialog_that_sets_the_theme_and_closes` | the gear opens the dialog; Dark and Light switch the theme; Close and Escape close it |
//! | `the_welcome_picture_is_chosen_in_settings_remembered_and_fire_is_for_the_dark` | `welcome_picture` in the file → the picture chosen; the light theme offers Strands and Turn and shows Strands for a fire, which stays chosen; a new choice is written |
//! | `the_live_memory_slider_chooses_the_budget_and_says_what_it_keeps` | a key step on the slider chooses more memory; the line below it gives the samples a channel keeps at 64 channels and says the choice takes effect at the next connection |
//! | `the_live_memory_in_the_file_is_the_budget_the_app_starts_with_and_a_change_is_written` | `live_memory_mib` in the file → the state's budget; a new choice is written |
//! | `the_files_opened_last_are_on_the_welcome_page_of_the_next_launch` | a file opened in one launch is a row in the next, opens from there, and leaves the list and the file through its menu |
//! | `a_recent_file_that_is_gone_says_so_and_stays_until_it_is_taken_off` | a row whose file is missing gives a notice and stays |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_with_settings`, `headless_choosing`, `desktop`, `headless_with` from `app/src/tests/mod.rs`; `crate::settings`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{app_harness, headless, headless_choosing, headless_with_settings};
use crate::app::OctantApp;
use crate::files::Files;
use crate::requests::FileCommand;
use crate::settings::FILE_NAME;
use crate::state::{ColorScheme, Intent, NoticeLevel};
use crate::tests::Folder;
use eframe::egui;
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;

/// Reads the settings file in `folder`.
fn file_text(folder: &Folder) -> String {
    std::fs::read_to_string(folder.0.join(FILE_NAME)).unwrap_or_default()
}

#[test]
fn no_harness_reads_or_writes_the_users_settings() {
    let none = |harness: &Harness<'_, OctantApp>| harness.state().settings_path().is_none();
    assert!(none(&super::harness(super::DESKTOP_VIEWPORT, 1.0)));
    assert!(none(&headless()));
    assert!(none(&headless_choosing(Vec::new())));
    assert!(none(&super::headless_with_files(super::no_dialog)));
    assert!(none(&super::headless_with(
        super::DESKTOP_VIEWPORT,
        1.0,
        super::BlankScreenshots
    )));
    let context = egui::Context::default();
    assert!(
        OctantApp::new(&context, Files::with_picker(Box::new(|_| None)))
            .settings_path()
            .is_none()
    );
}

#[test]
fn the_theme_in_the_file_is_the_one_the_app_starts_in_and_a_change_is_written() {
    let folder = Folder::new("settings-app-theme");
    folder.file(FILE_NAME, "format_version = 1\ntheme = \"light\"\n");
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Light);
    assert!(
        crate::theme::shows(&harness.ctx, ColorScheme::Light),
        "the window is drawn light from its first frame"
    );
    assert!(harness.state().state.notices().is_empty());

    harness
        .state_mut()
        .state
        .apply(Intent::SetColorScheme(ColorScheme::Dark));
    harness.step();
    harness.step();
    assert!(
        file_text(&folder).contains("theme = \"dark\""),
        "{}",
        file_text(&folder)
    );
}

#[test]
fn a_damaged_file_gives_the_defaults_and_a_warning_that_names_the_bad_file() {
    let folder = Folder::new("settings-app-damaged");
    folder.file(FILE_NAME, "theme = = =");
    let harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Dark);
    let notices = harness.state().state.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].level, NoticeLevel::Warning);
    assert!(
        notices[0].text.contains("settings.toml.bad"),
        "{}",
        notices[0].text
    );
    assert!(folder.0.join("settings.toml.bad").exists());
}

#[test]
fn a_dialogs_folder_is_remembered_and_the_next_dialog_starts_there() {
    let folder = Folder::new("settings-app-folders");
    let data = folder.0.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let picked = data.join("run.csv");
    std::fs::write(&picked, "time,a\n0,1\n").unwrap();
    let to_pick = picked.clone();
    let files = Files::with_picker(Box::new(move |_| Some(vec![to_pick.clone()])));
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), files);
    let context = harness.ctx.clone();

    harness
        .state_mut()
        .run_files(FileCommand::ChooseFiles, &context);
    harness.step();
    harness.step();
    assert!(
        file_text(&folder).contains("data"),
        "the folder of the returned path is written: {}",
        file_text(&folder)
    );
    harness
        .state_mut()
        .run_files(FileCommand::ChooseFiles, &context);
    let starts = harness.state().files_dialog_starts();
    assert_eq!(
        starts[0].1, None,
        "the first dialog starts where the system does"
    );
    assert_eq!(starts[1].1.as_deref(), Some(data.as_path()));

    // A new run of the app starts its dialog where the last one ended.
    let mut again = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    let context = again.ctx.clone();
    again
        .state_mut()
        .run_files(FileCommand::ChooseFiles, &context);
    assert_eq!(
        again.state().files_dialog_starts()[0].1.as_deref(),
        Some(data.as_path())
    );
}

#[test]
fn a_saved_rectangle_is_the_window_that_opens_and_off_every_screen_means_maximized() {
    use crate::settings::{WindowRect, WindowSettings};
    let rect = WindowRect {
        x: 120.0,
        y: 80.0,
        width: 1600.0,
        height: 900.0,
    };
    let viewport = crate::app::window::viewport_for(&WindowSettings {
        rect: Some(rect),
        maximized: false,
    });
    assert_eq!(viewport.position, Some(egui::pos2(120.0, 80.0)));
    assert_eq!(viewport.inner_size, Some(egui::vec2(1600.0, 900.0)));
    assert_eq!(viewport.maximized, Some(false));
    let none = crate::app::window::viewport_for(&WindowSettings::default());
    assert_eq!(
        none.maximized,
        Some(true),
        "the default is maximized, as before"
    );
    assert_eq!(none.position, None);

    // The first frame: a window at a saved rectangle that no monitor holds.
    let folder = Folder::new("settings-app-offscreen");
    folder.file(
        FILE_NAME,
        "[window]\nx = 9000.0\ny = 9000.0\nwidth = 1600.0\nheight = 900.0\nmaximized = false\n",
    );
    let first_frame = |outer: egui::Rect| {
        let mut harness =
            app_harness()
                .with_size(super::DESKTOP_VIEWPORT)
                .renderer(super::BlankScreenshots)
                .build_eframe({
                    let path = folder.0.join(FILE_NAME);
                    move |creation_context| {
                        let (store, settings, notes) =
                            crate::settings::Store::open(Some(path.clone()), 8192);
                        OctantApp::new(&creation_context.egui_ctx, super::no_dialog())
                            .with_settings(&creation_context.egui_ctx, store, settings, notes)
                    }
                });
        harness.input_mut().viewports.insert(
            egui::ViewportId::ROOT,
            egui::ViewportInfo {
                outer_rect: Some(outer),
                inner_rect: Some(outer),
                monitor_size: Some(egui::vec2(1920.0, 1080.0)),
                maximized: Some(false),
                ..Default::default()
            },
        );
        harness.step();
        harness
            .output()
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|output| output.commands.clone())
            .unwrap_or_default()
    };
    let off = first_frame(egui::Rect::from_min_size(
        egui::pos2(9000.0, 9000.0),
        egui::vec2(1600.0, 900.0),
    ));
    assert!(
        off.contains(&egui::ViewportCommand::Maximized(true)),
        "off every screen: maximized, {off:?}"
    );
    assert!(off.contains(&egui::ViewportCommand::OuterPosition(egui::Pos2::ZERO)));
    let on = first_frame(egui::Rect::from_min_size(
        egui::pos2(120.0, 80.0),
        egui::vec2(1600.0, 900.0),
    ));
    assert!(
        !on.contains(&egui::ViewportCommand::Maximized(true)),
        "a window on the screen stays where it is: {on:?}"
    );
}

#[test]
fn the_window_is_written_once_when_the_app_closes() {
    use eframe::App as _;
    let folder = Folder::new("settings-app-exit");
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    let outer = egui::Rect::from_min_size(egui::pos2(100.0, 60.0), egui::vec2(1500.0, 900.0));
    harness.input_mut().viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            outer_rect: Some(outer),
            inner_rect: Some(outer.shrink(2.0)),
            monitor_size: Some(egui::vec2(1920.0, 1080.0)),
            maximized: Some(false),
            ..Default::default()
        },
    );
    harness.step();
    assert!(
        !folder.0.join(FILE_NAME).exists(),
        "nothing is written while the window only moves"
    );
    harness.state_mut().on_exit(None);
    let text = file_text(&folder);
    assert!(text.contains("maximized = false"), "{text}");
    assert!(
        text.contains("x = 100.0") && text.contains("width = 1496.0"),
        "{text}"
    );
}

#[test]
fn the_settings_button_opens_a_dialog_that_sets_the_theme_and_closes() {
    use crate::ui::regions::settings_dialog::{CLOSE, DARK, LIGHT, SETTINGS_BUTTON};
    use egui_kittest::kittest::Queryable as _;
    let mut harness = headless();
    assert!(harness.query_by_label(LIGHT).is_none(), "closed at first");
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    assert!(harness.state().ui_state.settings_dialog.is_open());

    harness.get_by_label(LIGHT).click();
    harness.run();
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Light);
    harness.get_by_label(DARK).click();
    harness.run();
    assert_eq!(harness.state().state.color_scheme(), ColorScheme::Dark);

    harness.get_by_label(CLOSE).click();
    harness.run();
    assert!(!harness.state().ui_state.settings_dialog.is_open());
    assert!(harness.query_by_label(LIGHT).is_none());

    // Escape closes it too.
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    assert!(harness.state().ui_state.settings_dialog.is_open());
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!harness.state().ui_state.settings_dialog.is_open());
}

#[test]
fn f1_and_the_settings_lead_to_the_list_of_shortcuts() {
    use crate::ui::regions::settings_dialog::SETTINGS_BUTTON;
    use crate::ui::regions::shortcuts_dialog::SHORTCUTS;
    use egui_kittest::kittest::Queryable as _;
    let mut harness = headless();
    let open = |harness: &Harness<'_, OctantApp>| {
        let ui_state = &harness.state().ui_state;
        (
            ui_state.settings_dialog.is_open(),
            ui_state.shortcuts_dialog.is_open(),
        )
    };
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    harness.get_by_label(SHORTCUTS).click();
    harness.run();
    assert_eq!(open(&harness), (false, true));
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(open(&harness), (false, false));
    for shown in [true, false] {
        harness.key_press(egui::Key::F1);
        harness.run();
        assert_eq!(open(&harness), (false, shown));
    }
}

#[test]
fn the_welcome_picture_is_chosen_in_settings_remembered_and_fire_is_for_the_dark() {
    use crate::state::WelcomePicture;
    use crate::ui::regions::settings_dialog::{DARK, LIGHT, SETTINGS_BUTTON};
    let folder = Folder::new("settings-app-picture");
    folder.file(
        FILE_NAME,
        "format_version = 1\nwelcome_picture = \"burn\"\n",
    );
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    let chosen = |harness: &Harness<'_, OctantApp>| harness.state().state.welcome_picture();
    assert_eq!(chosen(&harness), WelcomePicture::Burn);
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    for picture in WelcomePicture::ALL {
        assert!(harness.query_by_label(picture.name()).is_some());
    }

    harness.get_by_label(LIGHT).click();
    harness.run();
    for fire in ["Burn", "Liftoff", "Ascent"] {
        assert!(harness.query_by_label(fire).is_none(), "{fire}");
    }
    assert_eq!(chosen(&harness), WelcomePicture::Burn, "it stays chosen");
    harness.get_by_label("Turn").click();
    harness.run();
    assert_eq!(chosen(&harness), WelcomePicture::Turn);

    harness.get_by_label(DARK).click();
    harness.run();
    harness.get_by_label("Ascent").click();
    harness.run();
    assert_eq!(chosen(&harness), WelcomePicture::Ascent);
    assert!(
        file_text(&folder).contains("welcome_picture = \"ascent\""),
        "{}",
        file_text(&folder)
    );
}

#[test]
fn the_live_memory_slider_chooses_the_budget_and_says_what_it_keeps() {
    use crate::ui::regions::settings_dialog::{LIVE_MEMORY, SAMPLED_CHANNELS, SETTINGS_BUTTON};
    use egui_kittest::kittest::Queryable as _;
    let mut harness = headless();
    harness.get_by_label(SETTINGS_BUTTON).click();
    harness.run();
    let kept = |mib: u64| {
        format!(
            "At {SAMPLED_CHANNELS} channels each channel keeps {} samples.",
            crate::numbers::count(crate::state::AppState::live_window_at(
                mib,
                SAMPLED_CHANNELS
            ))
        )
    };
    assert!(
        harness.query_by_label(&kept(1024)).is_some(),
        "the default is 1 GiB"
    );
    assert!(harness
        .query_by_label_contains("Takes effect at the next connection, for open sources too")
        .is_some());

    harness
        .get_by_role_and_label(egui::accesskit::Role::Slider, LIVE_MEMORY)
        .focus();
    harness.key_press(egui::Key::ArrowRight);
    harness.run();
    let chosen = harness.state().state.live_memory_mib();
    assert!(chosen > 1024, "a step up from 1 024 MiB: {chosen}");
    assert!(harness.query_by_label(&kept(chosen)).is_some());
    assert!(
        harness.state().state.live_window() > 0 && !harness.state().state.has_live_source(),
        "no source exists, so none was resized"
    );
}

#[test]
fn the_live_memory_in_the_file_is_the_budget_the_app_starts_with_and_a_change_is_written() {
    let folder = Folder::new("settings-app-memory");
    folder.file(FILE_NAME, "live_memory_mib = 2048\n");
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    assert_eq!(harness.state().state.live_memory_mib(), 2048);
    harness.state_mut().state.apply(Intent::SetLiveMemory(512));
    harness.step();
    harness.step();
    assert!(
        file_text(&folder).contains("live_memory_mib = 512"),
        "{}",
        file_text(&folder)
    );
}

/// Gives the next frame of `harness` the window `info` describes and runs it.
fn frame_with(harness: &mut Harness<'_, OctantApp>, outer: egui::Rect, maximized: bool) {
    harness.input_mut().viewports.insert(
        egui::ViewportId::ROOT,
        egui::ViewportInfo {
            outer_rect: Some(outer),
            inner_rect: Some(outer),
            monitor_size: Some(egui::vec2(1920.0, 1080.0)),
            maximized: Some(maximized),
            ..Default::default()
        },
    );
    harness.step();
}

#[test]
fn a_rescued_window_leaves_no_off_screen_rectangle_in_the_file() {
    use eframe::App as _;
    let folder = Folder::new("settings-app-rescued");
    folder.file(
        FILE_NAME,
        "[window]\nx = 9000.0\ny = 9000.0\nwidth = 1600.0\nheight = 900.0\nmaximized = false\n",
    );
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    // The first frame is the window where the file put it: off every screen.
    frame_with(
        &mut harness,
        egui::Rect::from_min_size(egui::pos2(9000.0, 9000.0), egui::vec2(1600.0, 900.0)),
        false,
    );
    // The rescue has maximized it.
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    frame_with(&mut harness, screen, true);
    harness.state_mut().on_exit(None);
    let text = file_text(&folder);
    assert!(text.contains("maximized = true"), "{text}");
    assert!(
        !text.contains("9000"),
        "no off-screen rectangle is kept: {text}"
    );
}

#[test]
fn a_window_maximized_at_the_start_is_judged_when_it_first_is_normal() {
    use eframe::App as _;
    let folder = Folder::new("settings-app-unmaximized-off");
    // Maximized on a second monitor, which is now unplugged.
    folder.file(
        FILE_NAME,
        "[window]\nx = 9000.0\ny = 9000.0\nwidth = 1600.0\nheight = 900.0\nmaximized = true\n",
    );
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    frame_with(&mut harness, screen, true);
    // Un-maximized, the window returns to the rectangle that is off the screen.
    let off = egui::Rect::from_min_size(egui::pos2(9000.0, 9000.0), egui::vec2(1600.0, 900.0));
    frame_with(&mut harness, off, false);
    let commands = harness
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|output| output.commands.clone())
        .unwrap_or_default();
    assert!(
        commands.contains(&egui::ViewportCommand::OuterPosition(egui::Pos2::ZERO)),
        "moved onto the screen: {commands:?}"
    );
    frame_with(&mut harness, screen, true);
    harness.state_mut().on_exit(None);
    let text = file_text(&folder);
    assert!(!text.contains("9000"), "{text}");
}

#[test]
fn a_window_is_judged_on_the_first_normal_frame_and_not_after_it_is_on_the_monitor() {
    use crate::app::placement::{sight, Sighting};
    use crate::settings::WindowRect;
    let monitor = Some(egui::vec2(1920.0, 1080.0));
    let at = |x: f32, y: f32| {
        Some(egui::Rect::from_min_size(
            egui::pos2(x, y),
            egui::vec2(1600.0, 900.0),
        ))
    };
    let saved = |x: f64, y: f64| {
        Some(WindowRect {
            x,
            y,
            width: 1600.0,
            height: 900.0,
        })
    };
    let far = saved(9000.0, 9000.0);
    // A window normal and restored off the screen from the start.
    assert_eq!(
        sight(false, true, at(9000.0, 9000.0), monitor, far),
        Sighting::Off
    );
    // Maximized first: nothing is judged; then normal and restored off the screen.
    assert_eq!(
        sight(false, false, at(0.0, 0.0), monitor, far),
        Sighting::Skip
    );
    assert_eq!(
        sight(false, false, at(9000.0, 9000.0), monitor, far),
        Sighting::Skip
    );
    assert_eq!(
        sight(false, true, at(9000.0, 9000.0), monitor, far),
        Sighting::Off
    );
    // Off again while it is still off (the move has not happened yet); the
    // position may differ by a few points between scales.
    assert_eq!(
        sight(false, true, at(9006.0, 8994.0), monitor, far),
        Sighting::Off
    );
    // Nothing remembered: the user's place, however far, is not undone.
    assert_eq!(
        sight(false, true, at(2500.0, 100.0), monitor, None),
        Sighting::Settle
    );
    // Remembered at one place, un-maximized at another off the main monitor:
    // the user's choice.
    assert_eq!(
        sight(false, true, at(2500.0, 100.0), monitor, saved(120.0, 80.0)),
        Sighting::Settle
    );
    assert_eq!(
        sight(false, true, at(9020.0, 9000.0), monitor, far),
        Sighting::Settle
    );
    // On the screen: judged once, then kept wherever it is dragged.
    assert_eq!(
        sight(false, true, at(120.0, 80.0), monitor, far),
        Sighting::Settle
    );
    assert_eq!(
        sight(true, true, at(1800.0, 1000.0), monitor, far),
        Sighting::Keep
    );
    assert_eq!(
        sight(true, true, at(9000.0, 9000.0), monitor, far),
        Sighting::Keep
    );
    // No rectangle or no monitor yet: nothing to judge, or nothing to judge by.
    assert_eq!(sight(false, true, None, monitor, far), Sighting::Skip);
    assert_eq!(
        sight(false, true, at(9000.0, 9000.0), None, far),
        Sighting::Keep
    );
}

#[test]
fn a_window_the_user_moved_to_another_monitor_is_left_there() {
    use eframe::App as _;
    let folder = Folder::new("settings-app-second-monitor");
    // No file: nothing is remembered, and the window starts maximized.
    let mut harness = headless_with_settings(folder.0.join(FILE_NAME), super::no_dialog());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
    frame_with(&mut harness, screen, true);
    // Moved to a second monitor and un-maximized there.
    let second = egui::Rect::from_min_size(egui::pos2(2500.0, 100.0), egui::vec2(1600.0, 900.0));
    frame_with(&mut harness, second, false);
    let commands = harness
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|output| output.commands.clone())
        .unwrap_or_default();
    assert!(
        commands.is_empty(),
        "the user's place is not undone: {commands:?}"
    );
    harness.state_mut().on_exit(None);
    let text = file_text(&folder);
    assert!(text.contains("x = 2500.0"), "{text}");
}

#[test]
fn the_files_opened_last_are_on_the_welcome_page_of_the_next_launch() {
    use crate::ui::regions::workspace::welcome::{FORGET_RECENT, RECENT_TITLE};
    let folder = Folder::new("settings-app-recent");
    let run = folder.file("bench_monday.csv", "time_s,a\n0,1\n1,2\n");
    let settings = folder.0.join(FILE_NAME);

    let mut first = headless_with_settings(settings.clone(), super::no_dialog());
    assert!(first.query_by_label(RECENT_TITLE).is_none(), "nothing yet");
    super::drop_files(&mut first, vec![run]);
    super::wait_for_loads(&mut first);
    drop(first);

    let mut second = headless_with_settings(settings.clone(), super::no_dialog());
    second.get_by_label(RECENT_TITLE);
    second.get_by_label("bench_monday.csv").click();
    super::wait_for_loads(&mut second);
    assert_eq!(second.state().state.sources().len(), 1);
    drop(second);

    // A right-click takes it off the list, in the file too.
    let mut third = headless_with_settings(settings.clone(), super::no_dialog());
    third.get_by_label("bench_monday.csv").click_secondary();
    third.run_steps(3);
    third.get_by_label(FORGET_RECENT).click();
    third.run_steps(3);
    assert!(third.query_by_label(RECENT_TITLE).is_none());
    drop(third);
    assert!(!file_text(&folder).contains("bench_monday"));
}

#[test]
fn a_recent_file_that_is_gone_says_so_and_stays_until_it_is_taken_off() {
    let folder = Folder::new("settings-app-recent-gone");
    let gone = folder.0.join("gone.csv");
    let settings = folder.file(FILE_NAME, &format!("recent = ['{}']\n", gone.display()));
    let mut harness = headless_with_settings(settings, super::no_dialog());
    harness.get_by_label("gone.csv").click();
    super::wait_for_loads(&mut harness);
    let notices = harness.state().state.notices();
    assert!(notices[0].text.starts_with("gone.csv did not open"));
    harness.get_by_label("gone.csv");
}
