//! # GUI Tests
//!
//! Runs the whole shell headlessly with `egui_kittest`: renders real frames
//! through wgpu, compares them with stored pixel baselines, and drives the UI
//! through its accessibility tree. This file holds the shared harness.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/mod.rs` | Tests | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `harness` | fn | a harness running the real `OctantApp` at a viewport size and display scale |
//! | `desktop` | fn | a 1920 × 1080, 100 % harness, already run until settled; renders through wgpu, for the pixel baselines |
//! | `headless` | fn | the same harness without a GPU, for the interaction tests: screenshots come back blank from `BlankScreenshots` |
//! | `headless_with` | fn | a GPU-free harness at any viewport, display scale and renderer |
//! | `BlankScreenshots` | struct | a GPU-free `TestRenderer` answering screenshot requests with a blank image of the window's size |
//! | `headless_choosing`, `headless_choosing_every` | fn | a GPU-free harness whose Open dialog picks given files; the second at a chosen frame time |
//! | `REAL_STEP` | const | a 60 Hz frame time, for gestures that depend on timing |
//! | `fixture` | fn | the path of a file in `app/tests/fixtures/` |
//! | `WATCHDOG`, `wait_until`, `step_until`, `hang_guard` | const, fns | the one hang guard (60 s) and the waits built on it: a test waits for data, never for the clock |
//! | `wait_for_loads` | fn | steps until every load has finished |
//! | `drop_files` | fn | drops files on the window, as the system does |
//! | `TestFile` | struct | a dropped file |
//! | `NoScreenshots` | struct | a `TestRenderer` whose screenshots always fail, like a backend without read-back |
//! | `renderer_guard` | fn | serializes tests that create a wgpu renderer |
//! | `DESKTOP_VIEWPORT`, `LAPTOP_VIEWPORT` | const | 1920 × 1080 and 1536 × 888 logical points |
//! | `headless_with_files` | fn | a GPU-free harness running a given [`Files`](crate::files::Files), such as one with an injected Save dialog |
//! | `headless_with_settings` | fn | a GPU-free harness whose app reads and writes a settings file given by path, always in a temporary folder |
//! | `by_unit`, `cursors`, `display_options`, `dock`, `frame_time`, `guide`, `independence`, `interactions`, `lanes`, `limits`, `live`, `names`, `opening`, `overlay`, `plot_style`, `plotting`, `sample_drive`, `sample_flights`, `selection`, `settings`, `sim`, `snapshots`, `table`, `workspace`, `xy` | modules | the tests |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `crate::app::OctantApp`; `egui_kittest`; `image` (the blank screenshot's type) |
//! | Used by | `cargo test` (compiled only for tests) |
//!
//! ## Running
//!
//! ```text
//! cargo test -p octant                          # compare with baselines
//! UPDATE_SNAPSHOTS=true cargo test -p octant    # rewrite baselines after an intended change
//! ```
//!
//! Baselines live in `app/tests/snapshots/`. On a mismatch, kittest writes
//! `*.new.png` and `*.diff.png` beside them (git-ignored) for review.
//!
//! ## Finding widgets
//!
//! Tests address widgets by accessible label, never by position, so layout
//! changes do not break them. Every interactive widget therefore sets a
//! unique label (for example `"Hide Sources"`).
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod alerts;
mod align;
mod arrange;
mod by_unit;
mod compare;
mod cursors;
mod display_options;
mod dock;
mod events;
mod export;
mod flights;
mod frame_time;
mod guide;
mod independence;
mod interactions;
mod lanes;
mod limits;
mod live;
mod map;
mod measure;
mod names;
mod opening;
mod overlay;
mod overview;
mod picture;
mod plot_style;
mod plotting;
mod readouts;
pub(crate) mod recorded;
mod remove_source;
mod replay;
mod runs;
mod sample_drive;
mod sample_flights;
mod scene;
mod selection;
mod settings;
mod sim;
mod snapshots;
mod sources_scroll;
mod state_rows;
mod table;
mod terminal;
mod timing;
mod workspace;
mod xy;

use crate::app::OctantApp;
use crate::files::Files;
use eframe::egui;
use egui_kittest::{Harness, TestRenderer};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Desktop viewport of the 100 % baselines, in logical points.
const DESKTOP_VIEWPORT: egui::Vec2 = egui::vec2(1920.0, 1080.0);
/// Maximized-window client area of a 1920×1200 laptop panel at 125 %
/// scaling, in logical points.
const LAPTOP_VIEWPORT: egui::Vec2 = egui::vec2(1536.0, 888.0);

/// Serializes tests that create a wgpu renderer, which is not safe to
/// initialize concurrently on every platform.
static RENDERER_LOCK: Mutex<()> = Mutex::new(());

/// The most frames in a row a window may ask for before it settles. A place
/// that gives room back takes three; the frame a worker asks for with its
/// answer may land among them, on a busy machine later than the answer.
const MOST_FRAMES: u64 = 8;

/// Starts the harness of every test that runs the real [`OctantApp`].
fn app_harness() -> egui_kittest::HarnessBuilder<OctantApp> {
    Harness::builder().with_max_steps(MOST_FRAMES)
}

/// Builds a harness running the real [`OctantApp`].
fn harness(viewport: egui::Vec2, pixels_per_point: f32) -> Harness<'static, OctantApp> {
    app_harness()
        .with_size(viewport)
        .with_pixels_per_point(pixels_per_point)
        .build_eframe(|creation_context| OctantApp::new(&creation_context.egui_ctx, no_dialog()))
}

/// Builds a desktop-sized harness at 100 % and runs it until it settles.
fn desktop() -> Harness<'static, OctantApp> {
    let mut harness = harness(DESKTOP_VIEWPORT, 1.0);
    harness.run();
    harness
}

/// Builds a desktop-sized harness at 100 % that needs no GPU, and runs it
/// until it settles. For tests that check behavior, not pixels.
fn headless() -> Harness<'static, OctantApp> {
    headless_with(DESKTOP_VIEWPORT, 1.0, BlankScreenshots)
}

/// Builds a GPU-free harness at `viewport` and `pixels_per_point` with
/// `renderer`, and runs it until it settles.
fn headless_with(
    viewport: egui::Vec2,
    pixels_per_point: f32,
    renderer: impl TestRenderer + 'static,
) -> Harness<'static, OctantApp> {
    let mut harness = app_harness()
        .with_size(viewport)
        .with_pixels_per_point(pixels_per_point)
        .renderer(renderer)
        .build_eframe(|creation_context| OctantApp::new(&creation_context.egui_ctx, no_dialog()));
    harness.run();
    harness
}

/// Builds a desktop-sized, GPU-free harness whose app reads and writes the
/// settings file at `path` (in a temporary folder: never the user's own),
/// runs the [`Files`] `files`, and runs until it settles.
fn headless_with_settings(path: PathBuf, files: Files) -> Harness<'static, OctantApp> {
    let mut harness = app_harness()
        .with_size(DESKTOP_VIEWPORT)
        .with_step_dt(DEFAULT_STEP)
        .renderer(BlankScreenshots)
        .build_eframe(move |creation_context| {
            let (store, settings, notes) = crate::settings::Store::open(Some(path), 8192);
            OctantApp::new(&creation_context.egui_ctx, files).with_settings(
                &creation_context.egui_ctx,
                store,
                settings,
                notes,
            )
        });
    harness.run();
    harness
}

/// A renderer that cannot take screenshots, like a platform or backend
/// without read-back: every request fails, and no screenshot event arrives.
struct NoScreenshots;

impl TestRenderer for NoScreenshots {
    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        delta.clear();
    }

    fn render(
        &mut self,
        _context: &egui::Context,
        _output: &egui::FullOutput,
    ) -> Result<image::RgbaImage, String> {
        Err("screenshots are not supported".to_owned())
    }
}

/// A renderer that answers screenshot requests with a blank image of the
/// window's size, without a GPU. kittest's default renderer creates a wgpu
/// adapter for a screenshot, which machines without a GPU (Linux CI) lack;
/// this one still delivers the screenshot event, so the theme switch takes
/// its real path, snapshot and cross-fade included.
struct BlankScreenshots;

impl TestRenderer for BlankScreenshots {
    fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
        delta.clear();
    }

    fn render(
        &mut self,
        context: &egui::Context,
        _output: &egui::FullOutput,
    ) -> Result<image::RgbaImage, String> {
        let size = context.content_rect().size() * context.pixels_per_point();
        // A window size in physical pixels: positive and far below u32::MAX.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (width, height) = (size.x.round() as u32, size.y.round() as u32);
        Ok(image::RgbaImage::new(width, height))
    }
}

/// Holds [`RENDERER_LOCK`] for the rest of the test.
fn renderer_guard() -> MutexGuard<'static, ()> {
    RENDERER_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A file runner whose Open dialog is always cancelled: tests never show
/// the system's dialog.
fn no_dialog() -> Files {
    Files::with_picker(Box::new(|_| None))
}

/// Builds a desktop-sized, GPU-free harness whose Open dialog picks `paths`
/// every time it opens, and runs it until it settles.
fn headless_choosing(paths: Vec<PathBuf>) -> Harness<'static, OctantApp> {
    headless_choosing_every(paths, DEFAULT_STEP)
}

/// Builds a desktop-sized, GPU-free harness running the [`Files`] that `make`
/// builds, and runs it until it settles.
fn headless_with_files(make: impl FnOnce() -> Files + 'static) -> Harness<'static, OctantApp> {
    let mut harness = app_harness()
        .with_size(DESKTOP_VIEWPORT)
        .with_step_dt(DEFAULT_STEP)
        .renderer(BlankScreenshots)
        .build_eframe(move |creation_context| OctantApp::new(&creation_context.egui_ctx, make()));
    harness.run();
    harness
}

/// The harness's default time per frame: a quarter second.
const DEFAULT_STEP: f32 = 0.25;
/// A real display's time per frame, for gestures that depend on timing,
/// such as a double-click.
const REAL_STEP: f32 = 1.0 / 60.0;

/// Builds [`headless_choosing`]'s harness, advancing `step` seconds per frame.
fn headless_choosing_every(paths: Vec<PathBuf>, step: f32) -> Harness<'static, OctantApp> {
    let mut harness = app_harness()
        .with_size(DESKTOP_VIEWPORT)
        .with_step_dt(step)
        .renderer(BlankScreenshots)
        .build_eframe(move |creation_context| {
            let paths = paths.clone();
            let picker = Box::new(move |_: Option<&eframe::Frame>| Some(paths.clone()));
            OctantApp::new(&creation_context.egui_ctx, Files::with_picker(picker))
        });
    harness.run();
    harness
}

/// Returns the path of the fixture `name` in `app/tests/fixtures/`.
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A folder of test files, removed when dropped.
pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    /// Creates an empty folder under the system's temporary folder. No two
    /// are the same, whatever their `name`: tests run side by side.
    pub(crate) fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicU32, Ordering};
        static MADE: AtomicU32 = AtomicU32::new(0);
        let (process, made) = (std::process::id(), MADE.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(format!("octant-test-{name}-{process}-{made}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    /// Writes `text` to the file `name` in the folder and returns its path.
    pub(crate) fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn two_test_folders_of_one_name_are_apart() {
    let (one, two) = (Folder::new("twice"), Folder::new("twice"));
    let kept = one.file("kept.csv", "");
    drop(two);
    assert!(kept.exists());
}

/// data is there, and fails here only when it never comes.
pub(crate) const WATCHDOG: Duration = Duration::from_secs(60);

/// Calls `check` until it returns `Ok`, pausing 2 ms between calls, and fails
/// after [`WATCHDOG`]. `check` does the work of one round (a frame, a poll, a
/// send) and returns `Err` with where things stand when what is awaited has
/// not happened yet. The failure names `what` and prints that progress.
pub(crate) fn wait_until(what: &str, mut check: impl FnMut() -> Result<(), String>) {
    let begun = Instant::now();
    loop {
        let Err(progress) = check() else { return };
        assert!(
            begun.elapsed() < WATCHDOG,
            "gave up after {} s waiting for {what}: {progress}",
            WATCHDOG.as_secs()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Ends the test process with a message when it is not dropped within
/// [`WATCHDOG`]: for a step that blocks and cannot be moved to a thread, such
/// as dropping an app. Drop it when the step has returned.
pub(crate) struct HangGuard(
    #[allow(dead_code, reason = "dropping it is what disarms")] std::sync::mpsc::Sender<()>,
);

/// Starts a [`HangGuard`] for the step `what`.
pub(crate) fn hang_guard(what: &'static str) -> HangGuard {
    let (disarm, armed) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        if armed.recv_timeout(WATCHDOG) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            eprintln!(
                "gave up after {} s waiting for {what}: it blocks",
                WATCHDOG.as_secs()
            );
            std::process::exit(1);
        }
    });
    HangGuard(disarm)
}

/// Steps frames until `done` holds, failing after [`WATCHDOG`].
pub(crate) fn step_until(
    harness: &mut Harness<'_, OctantApp>,
    what: &str,
    done: impl Fn(&OctantApp) -> bool,
) {
    let mut frames = 0_u64;
    wait_until(what, || {
        harness.step();
        frames += 1;
        if done(harness.state()) {
            Ok(())
        } else {
            Err(format!("{frames} frames stepped"))
        }
    });
}

/// Steps the harness until every load has finished and the frame settles.
fn wait_for_loads(harness: &mut Harness<'_, OctantApp>) {
    wait_until("the loads to finish", || {
        harness.step();
        let state = &harness.state().state;
        let open = state.opening().len();
        if open == 0 && state.pending_workspace().is_none() {
            Ok(())
        } else {
            Err(format!("{open} loads still open"))
        }
    });
    // A long recording is held against its limits over several passes.
    wait_until("the frame to settle", || {
        let settled = harness.try_run().map(|_| ());
        settled.map_err(|error| error.to_string())
    });
}

/// Drops the files at `paths` on the window, as the system does.
fn drop_files(harness: &mut Harness<'_, OctantApp>, paths: Vec<PathBuf>) {
    harness.input_mut().dropped_files.extend(
        paths
            .into_iter()
            .map(|path| -> egui::DroppedFileHandle { Arc::new(TestFile(path)) }),
    );
}

/// Opens `paths` and gathers every channel into the first plot, the way a
/// file opened before the grouping rule: tests that look at one plot with
/// everything in it start here. The grouping itself is tested in
/// `state::grouping` and `by_unit`.
fn open_in_one_plot(harness: &mut Harness<'_, OctantApp>, paths: Vec<PathBuf>) {
    drop_files(harness, paths);
    wait_for_loads(harness);
    gather_in_one_plot(harness);
}

/// Moves every channel into one fresh first plot.
fn gather_in_one_plot(harness: &mut Harness<'_, OctantApp>) {
    harness.state_mut().state.gather_in_first_plot();
    harness.run();
}

/// A dropped file, as the system hands it to egui.
#[derive(Debug)]
struct TestFile(PathBuf);

impl egui::DroppedFile for TestFile {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

/// Adds an empty plot below the last panel, through its menu: what "Add
/// plot" did before the dock.
fn add_plot(harness: &mut Harness<'_, OctantApp>) {
    use crate::ui::dock::tabs::{MENU_LABEL, SPLIT_DOWN_LABEL};
    use egui_kittest::kittest::Queryable;
    harness
        .query_all_by_label(MENU_LABEL)
        .last()
        .expect("a panel has a menu")
        .click();
    harness.run();
    harness.get_by_label(SPLIT_DOWN_LABEL).click();
    harness.run();
}

/// Switches every view to lanes, for tests of what lanes draw (new plots
/// overlay their channels).
fn to_lanes(harness: &mut Harness<'_, OctantApp>) {
    use crate::state::views::Stacking;
    let views: Vec<crate::state::ViewId> = harness
        .state()
        .state
        .views()
        .iter()
        .map(|view| view.id)
        .collect();
    for view in views {
        harness
            .state_mut()
            .state
            .apply(crate::state::Intent::SetStacking {
                view,
                stacking: Stacking::Lanes,
            });
    }
    harness.run();
}

/// Returns the title the tab of `view` shows: its first channels, or its own
/// title while it has none.
fn tab_title(harness: &Harness<'_, OctantApp>, view: crate::state::ViewId) -> String {
    let state = &harness.state().state;
    let view = state.views().get(view).expect("a view");
    crate::ui::views::plot::tab_title(view, state)
}
