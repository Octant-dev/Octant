//! # Application
//!
//! Defines [`OctantApp`], the eframe application: it owns all state, lays the
//! regions out each frame, and applies the intents they emit.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app.rs` | Entry | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`OctantApp::with_files_to_open`] | fn | the files the command line named: opened on the first frame, in the order given, as the Open dialog opens what it returns; relative paths are taken against the working folder at launch; a file that cannot be opened is a notice |
//! | [`OctantApp`] | struct | owns [`AppState`], [`UiState`], [`Files`] and [`Live`]; implements `eframe::App` |
//! | [`OctantApp::new`] | fn | builds the initial state with a given [`Files`] (the real Open dialog, or a test's), installs the theme and the image loaders |
//! | [`OctantApp::with_frame_time`], [`OctantApp::set_frame_time`] | fn | turn timing each pass of `ui` on or off, shown in the top bar; off by default |
//! | `OctantApp::raw_input_hook` | trait fn (`eframe::App`) | before every frame: whether it describes the window to screen readers |
//! | `OctantApp::logic` | trait fn (`eframe::App`) | before every frame, and while the window is hidden: take finished loads and the live connections' messages; never paints |
//! | `OctantApp::on_exit` | trait fn (`eframe::App`) | writes the window and what else is remembered, and hands the run files the state still holds to `Files`, which waits for its writes when it is dropped (LLR-870) |
//! | differences | step | `logic` calls `Files::start_differences` after `Files::poll`, so the differences the state queued are computed on workers |
//! | run saves | step | `logic` calls `Files::save_run_files` after `Files::poll`, so the run files the state queued are written on workers |
//! | `OctantApp::ui` | trait fn (`eframe::App`) | one frame: render regions, add the shortcuts and dropped files, apply intents and run commands, then let the theme transition switch and fade between frames |
//!
//! | Part | What it does |
//! |---|---|
//! | [`window`] | opens the window: [`run`], [`window::renderer`], [`window::viewport_for`] |
//! | [`placement`] | watches where the window is, and finds one that opened off every screen |
//! | [`reader`] | says how often the window is described to a screen reader |
//! | [`remember`] | starts from the settings of the last launch and writes what changed |
//! | [`layout`] | draws the regions of one frame |
//! | [`keys`] | the shortcuts, the keys of a replay, the dropped files |
//! | `testing` | what the tests reach beside the state |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Files`], [`Live`], [`Differences`] (polled in `logic`, run commands); [`Settings`], [`Store`]; [`FrameTime`]; [`AppState`] (`apply`, and `receive` through [`Files`]); [`Requests`], [`Command`]; [`theme::install`]; [`UiState`] (with its theme transition); `eframe`, `egui_extras` (image loaders for the SVG icons) |
//! | Used by | [`crate::run`] (starts it); the GUI tests in `app/src/tests/` (drive it headlessly) |
//!
//! ## One frame
//!
//! ```mermaid
//! flowchart TB
//!     start(["eframe calls App::logic"]) --> poll["Files::poll<br/>finished loads → AppState::receive"]
//!     poll --> live["Live::poll<br/>at most 64 messages a connection → AppState::receive_live"]
//!     live --> visible{"window shown?"}
//!     visible -- "no: no frame" --> hidden(["done; logic runs again on the next repaint request"])
//!     visible -- "yes: App::ui" --> chrome["top_bar · status"]
//!     chrome --> shown{"for each of timeline,<br/>source_explorer, inspector:<br/>shown?"}
//!     shown -- yes --> side["draw it"]
//!     shown -- no --> workspace
//!     side --> workspace["workspace<br/>(takes the remaining space)"]
//!     workspace --> overlay["drop_overlay<br/>(while files hover)"]
//!     overlay --> input["Ctrl O · dropped files<br/>→ commands"]
//!     input --> any{"any intents<br/>or commands?"}
//!     any -- yes --> apply["AppState::apply each intent<br/>Files::run or Live::run each command<br/>request_repaint"]
//!     any -- no --> fade
//!     apply --> fade["ThemeTransition::after_frame<br/>(switch the theme between frames, cross-fade)"]
//!     fade --> done(["frame done"])
//! ```
//!
//! The region order is part of the layout: each egui panel claims an edge of
//! the remaining space (see [`regions`]). The rail comes before the timeline,
//! so it runs the full height; the timeline comes before the side panels, so
//! it spans under them. Panel visibility is widget state
//! ([`UiState::panels`]), flipped by the top-bar toggles. Intents are applied
//! and commands run after the whole frame is laid out, so every region in a
//! frame sees the same state; a repaint is requested whenever something was
//! asked for, so the change shows on the very next frame. Finished loads are
//! taken first, so a file shows the frame after its worker is done.
//!
//! The polls run in `logic`, not `ui`: eframe skips `ui` while the window is
//! minimized or covered and calls only `logic`, at most every 100 ms while a
//! repaint is requested. A live connection keeps requesting repaints, so its
//! queue is still read and nothing is lost to a hidden window.
//!
//! When egui runs a frame twice (discarding the first pass), only the first
//! pass receives input events. Intents and commands are therefore acted on
//! in every pass: each click, key and dropped file is seen once.
//!
//! ## Switching the color scheme
//!
//! egui gives each pass's root `Ui` the style of the theme active when the
//! pass began, so the theme may only change **between** passes: inside one,
//! egui's panel edges and separators would keep the old theme while Octant's
//! colors took the new one, a flash of black or white outlines. The last
//! step of every frame, [`ThemeTransition::after_frame`](crate::ui::theme_transition::ThemeTransition::after_frame),
//! is the only place the theme changes after start-up. It also cross-fades:
//! it snapshots the old look, switches, and dissolves the snapshot away. It
//! runs every frame, not only after intents, because the fade needs frames
//! of its own and the scheme may change outside the intent loop (a test, a
//! future loaded preference).
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod keys;
pub(crate) mod layout;
pub(crate) mod placement;
pub(crate) mod reader;
pub(crate) mod remember;
#[cfg(test)]
mod testing;
pub(crate) mod window;

pub(crate) use window::run;

use crate::differences::Differences;
use crate::files::Files;
use crate::frame_time::FrameTime;
use crate::live::Live;
use crate::requests::{Command, FileCommand, Requests};
use crate::settings::{Settings, Store};
use crate::state::AppState;
use crate::theme;
use crate::ui::{regions, UiState};
use eframe::egui;
use placement::WindowWatch;
use reader::Reader;
use std::path::PathBuf;
use std::time::Instant;

/// The eframe application.
pub(crate) struct OctantApp {
    /// Application state; changed only through [`AppState::apply`] and
    /// [`AppState::receive`].
    pub(crate) state: AppState,
    /// Widget-local state.
    pub(crate) ui_state: UiState,
    /// Opens files and runs their loads.
    files: Files,
    /// Computes the differences of the comparisons.
    differences: Differences,
    /// The live connections and their reader threads.
    live: Live,
    /// The interface's frame times, kept only when the readout is on.
    frame_time: Option<FrameTime>,
    /// When the last `logic` began: the start of the pass `ui` times.
    pass_started: Option<Instant>,
    /// What is remembered between launches, as this window last knew it.
    settings: Settings,
    /// The settings file: none until [`OctantApp::with_settings`].
    store: Store,
    /// What the frames have shown of the window.
    window: WindowWatch,
    /// When a screen reader was last told of the window.
    reader: Reader,
    /// The files the command line named, opened on the first frame.
    to_open: Vec<PathBuf>,
}

impl OctantApp {
    /// Creates the initial state, with `files` opening files, then installs
    /// the theme (in the state's color scheme) and the image loaders into
    /// `context`.
    pub(crate) fn new(context: &egui::Context, files: Files) -> Self {
        let state = AppState::default();
        theme::install(context, state.color_scheme());
        egui_extras::install_image_loaders(context);
        Self {
            state,
            ui_state: UiState::default(),
            files,
            differences: Differences::default(),
            live: Live::default(),
            frame_time: None,
            pass_started: None,
            settings: Settings::default(),
            store: Store::none(),
            window: WindowWatch::default(),
            reader: Reader::default(),
            to_open: Vec::new(),
        }
    }

    /// Opens `files`, in the order given, on the first frame, as the Open
    /// dialog opens the files it returns (workspaces and recordings in one
    /// order). A relative path is taken against the working folder as it is
    /// now, the launch; a file that is missing or cannot be opened is a notice
    /// in the window.
    pub(crate) fn with_files_to_open(mut self, files: Vec<PathBuf>) -> Self {
        let here = std::env::current_dir().ok();
        self.to_open = files
            .into_iter()
            .map(|file| launch_path(file, here.as_deref()))
            .collect();
        self
    }

    /// Times each pass of `ui` and shows the mean in the top bar when `on`.
    pub(crate) fn with_frame_time(mut self, on: bool) -> Self {
        self.set_frame_time(on);
        self
    }

    /// Turns the frame-time readout on or off, forgetting the times so far.
    pub(crate) fn set_frame_time(&mut self, on: bool) {
        self.frame_time = on.then(FrameTime::default);
    }

    /// Carries out what a frame asked for: the intents first, then the
    /// commands, each in order. The dialogs belong to `window`.
    fn carry_out(
        &mut self,
        requests: Requests,
        context: &egui::Context,
        window: Option<&eframe::Frame>,
    ) {
        for intent in requests.intents {
            self.state.apply(intent);
        }
        for command in requests.commands {
            match command {
                Command::File(command) => {
                    self.files.run(command, &mut self.state, context, window);
                }
                Command::Live(command) => self.live.run(command, &mut self.state, context),
            }
        }
    }
}

/// Returns `file` as a path that still means the same file once the working
/// folder changes: a relative one is joined to `working` (the working folder
/// at launch, when it is known).
fn launch_path(file: PathBuf, working: Option<&std::path::Path>) -> PathBuf {
    match working {
        Some(working) if file.is_relative() => working.join(file),
        _ => file,
    }
}

impl eframe::App for OctantApp {
    /// Hands the run files the state still holds to the runner before the
    /// window's shutdown drops it: an edit made in the frame the window
    /// closes would otherwise wait for a next frame that never comes. The
    /// runner, dropped with the app, waits for the writes.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.remember();
        self.remember_window();
        self.files
            .save_run_files(&mut self.state, &egui::Context::default());
    }

    /// Says, before each pass, whether it describes the window to the programs
    /// that read it (see [`reader`]).
    fn raw_input_hook(&mut self, context: &egui::Context, input: &mut egui::RawInput) {
        self.reader.before(context, input, Instant::now());
    }

    /// Takes finished loads and the live connections' messages. eframe calls
    /// it before every `ui`, and also while the window is minimized or
    /// covered, when it draws no frame, as long as a repaint is requested
    /// (which `Live::poll` does while a connection is open); so live data
    /// keeps flowing into the state without frames. It never paints.
    fn logic(&mut self, context: &egui::Context, frame: &mut eframe::Frame) {
        let started = Instant::now();
        self.pass_started = Some(started);
        crate::terminal_window::trace_windows(context);
        // The files the command line named open on the first frame.
        if !self.to_open.is_empty() {
            let files = std::mem::take(&mut self.to_open);
            self.files.run(
                FileCommand::Open(files),
                &mut self.state,
                context,
                Some(&*frame),
            );
        }
        self.files.poll(&mut self.state);
        self.remember();
        self.files.save_run_files(&mut self.state, context);
        self.differences.poll(&mut self.state);
        self.differences.start(&mut self.state, context);
        // What the terminal's window asked for goes first: it has its own
        // frame loop, and this pass may be one of the few a minimized main
        // window gets.
        let asked = self.live.window_requests();
        self.carry_out(asked, context, Some(&*frame));
        self.live.poll(&mut self.state, context, started);
        // A long recording is read over several passes.
        if self.state.watch_alerts() {
            context.request_repaint();
        }
        // A replay that plays asks for its next frame; one that is paused or
        // stopped asks for none.
        if self.state.advance_replay(started) {
            context.request_repaint();
        }
        // An Info notice closes itself: a frame is asked for when the next is
        // due, not every frame while one waits.
        if let Some(due) = self.state.expire_notices(started) {
            context.request_repaint_after(due);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // The pass began with `logic`, so the frame time includes the polls.
        let started = self.pass_started.take().unwrap_or_else(Instant::now);
        let context = ui.ctx().clone();
        self.reader.after(ui, started);
        self.watch_window(&context);
        keys::dialogs(&context, &mut self.ui_state);
        // Before the views, which read the same keys without Ctrl.
        let turned = regions::pages::keys(&context, &self.state);
        let views = self.state.views();
        crate::scene_host::tend(&context, |view| views.get(view).is_some());
        crate::ui::views::scene::kept::tend(&context, |view| views.get(view).is_some());
        crate::terrain::tend(&context, |view| views.get(view).is_some());
        let maps = views.iter().filter(|view| view.kind.is_map());
        crate::ui::views::plot::strip::tend(&context);
        crate::map_host::tend(&context, maps.map(|view| view.id));
        let draws = views.iter().any(|view| view.kind.is_picture());
        crate::drawing::tend(&context, draws);
        let mut requests = self.render(ui);
        requests.intents.extend(turned);
        for command in keys::files(&context) {
            requests.run(command);
        }
        keys::mark(&context, &self.state, &mut requests);
        if self.state.has_recording() {
            requests.intents.extend(keys::replay(&context));
        }
        // When egui runs a frame twice, only its first pass receives input
        // events (clicks, keys, dropped files), so acting in every pass acts
        // on each event once.
        if !requests.is_empty() {
            self.carry_out(requests, &context, Some(&*frame));
            context.request_repaint();
        }
        // Last: the theme may change only between passes (see "Switching
        // the color scheme" above).
        self.ui_state
            .theme_transition
            .after_frame(&context, self.state.color_scheme());
        tracing::trace!(
            took_us = started.elapsed().as_micros(),
            "main window: frame"
        );
        if let Some(times) = &mut self.frame_time {
            times.record(started.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_path_is_taken_against_the_folder_at_launch() {
        let here = std::path::Path::new("/work");
        assert_eq!(
            launch_path(PathBuf::from("data/run.csv"), Some(here)),
            here.join("data/run.csv")
        );
        let absolute = std::env::temp_dir().join("run.csv");
        assert_eq!(launch_path(absolute.clone(), Some(here)), absolute);
        assert_eq!(
            launch_path(PathBuf::from("run.csv"), None),
            PathBuf::from("run.csv"),
            "with no working folder it is left as given"
        );
    }
}
