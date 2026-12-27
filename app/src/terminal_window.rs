//! # Terminal Window
//!
//! What a popped-out terminal shares between the main window and its own: one
//! cell, [`Shared`], holding the terminal model, the feed (the raw lines'
//! receiver and the capture to a file) and what the window's controls ask the
//! main window for. The window's frame drains the feed into the model and
//! draws the model; the main window's `logic` drains it too, whoever comes
//! first, so lines are never lost, repeated or reordered. The lock is held
//! only to drain and to draw, never across a file write or a send.
//!
//! ## Who draws the window, and the waker
//!
//! Both windows run on the one UI thread, and on Windows a window is drawn
//! when the system hands it a paint, the last message it hands out, served to
//! the frontmost window that wants one first. Two windows that each keep
//! asking for frames therefore starve each other: the one in front takes every
//! paint (measured 2026-11-30: 1 165 paints for the main window against 81
//! for the terminal's in the same seconds). So only one window asks for paints
//! at a time: while the main window is shown, the terminal's window is drawn
//! inside the main window's frame (an immediate viewport); while the main
//! window is minimized, when it takes no paints at all, the terminal's window
//! runs its own frame loop (a deferred viewport). [`Popped::drawn_by`] names
//! the window that draws it.
//!
//! A frame asked for with a delay comes due only when the event loop looks at
//! its clock, and on Windows it does not while the user holds a window's
//! border or title bar (the system runs its own loop then): the terminal
//! stopped until the mouse moved. The waker, a thread started with the cell,
//! asks for the drawing window's frame whenever the terminal's is late; a
//! frame asked for from another thread arrives as an event, which that loop
//! does deliver.
//!
//! Trace: `OCTANT_LOG=octant::terminal_window=trace` logs every frame of the
//! window, every drain and every wake; `OCTANT_LOG_DEPS=trace` adds the
//! window system's own scheduling (see [`crate::logging`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/terminal_window.rs` | Runtime | Arturo de los Rios | 2026-11-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Feed`] | struct | the raw lines' receiver, the lines dropped by feeds that closed, and the capture; it lives in the runtime while the terminal is docked and in the cell while it is popped out; `drain_into` takes the waiting lines, offers each to the capture and pushes it to a model |
//! | [`Popped`], [`Shared`] | struct, type | the cell: the model, the feed, what its controls asked for, the window that draws it, when its next frame is due and the lines taken since its last |
//! | [`drain_shared`] | fn | takes the lines waiting for the window; what its frame and the main window's `logic` both call |
//! | [`take_fresh`] | fn | the lines taken since the window's last frame, by either window, and resets the count |
//! | [`drawn_by`] | fn | the window that draws the terminal: the main window, or the terminal's own while the main window is minimized |
//! | [`trace_windows`] | fn | logs each window's state (minimized, maximized, focused, covered, rectangle, events) when it changes, at debug |
//! | [`start_waker`] | fn | starts the cell's waker once: a thread that asks for the drawing window's frame when the terminal's is late |
//! | [`LINES_PER_DRAIN`] | const | at most 2 048 lines in one drain |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state::Terminal`], [`crate::terminal_capture::Capture`]; `octant_origin::ingest::RawLines`; `egui::Context`, `egui::ViewportId`; `std::sync`, `std::thread`, `tracing` |
//! | Used by | [`crate::live`] (hands the feed over and back, drains, gives what the window asked for to the app), [`crate::state`] (keeps the cell, routes the terminal's changes to its model), [`crate::ui::views::terminal`] (the window) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::Terminal;
use crate::terminal_capture::Capture;
use eframe::egui;
use octant_origin::ingest::RawLines;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The most lines one drain takes.
pub(crate) const LINES_PER_DRAIN: usize = 2_048;

/// The terminal's feed: where its lines come from and where they are also
/// written.
#[derive(Default)]
pub(crate) struct Feed {
    /// The raw lines of the connection; `None` before a feed is open.
    pub(crate) lines: Option<RawLines>,
    /// Lines dropped by feeds that closed (earlier connections).
    pub(crate) dropped_before: u64,
    /// The capture of the lines to a file, while one runs.
    pub(crate) capture: Option<Capture>,
}

impl Feed {
    /// Takes at most `budget` of the lines that are waiting and the count of
    /// those the feed dropped, offering each line to the capture before it is
    /// handed on, in order. Returns the lines (a time, the bytes, whether
    /// refused) and the dropped count, in all.
    pub(crate) fn take(
        &mut self,
        budget: usize,
    ) -> (Vec<(octant_origin::Timestamp, Vec<u8>, bool)>, u64) {
        let Some(lines) = &self.lines else {
            return (Vec::new(), self.dropped_before);
        };
        let taken = lines.take(budget);
        let dropped = self.dropped_before + lines.dropped();
        if let Some(capture) = &mut self.capture {
            for line in &taken {
                capture.offer(line.time, &line.bytes, line.refused);
            }
            capture.note_dropped(dropped);
        }
        let lines = taken
            .into_iter()
            .map(|line| (line.time, line.bytes, line.refused))
            .collect();
        (lines, dropped)
    }

    /// [`take`](Self::take)s the waiting lines into `model`, and tells it the
    /// dropped count and what the capture has done. Returns how many lines it
    /// took.
    pub(crate) fn drain_into(&mut self, model: &mut Terminal, budget: usize) -> usize {
        let (lines, dropped) = self.take(budget);
        let count = lines.len();
        if count > 0 {
            model.push(lines);
        }
        model.dropped = dropped;
        if let Some(capture) = &self.capture {
            model.capture = Some(capture.status());
        }
        count
    }
}

/// What a popped-out terminal shares between the two windows.
pub(crate) struct Popped {
    /// The model: the lines and everything the window draws.
    pub(crate) terminal: Terminal,
    /// The feed, while the terminal is popped out.
    pub(crate) feed: Feed,
    /// What the window's controls ask of the main window, which carries it out
    /// in its `logic` (so a Send or a Save may wait for it while it is
    /// minimized).
    requests: Requests,
    /// When the window wants its next frame, as its last frame asked; `None`
    /// before its first.
    due: Option<Instant>,
    /// Whether the waker runs for this cell.
    waker: bool,
    /// The window whose frame draws the terminal (see [`drawn_by`]).
    pub(crate) drawn_by: egui::ViewportId,
    /// Lines taken into the model, by either window, since the window's last
    /// frame.
    fresh: usize,
}

impl std::fmt::Debug for Popped {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Popped")
            .field("source", &self.terminal.source)
            .field("requests", &self.requests)
            .finish_non_exhaustive()
    }
}

/// The cell both windows hold.
pub(crate) type Shared = Arc<Mutex<Popped>>;

impl Popped {
    /// Makes the cell of the terminal `terminal`, with `feed`.
    pub(crate) fn new(terminal: Terminal, feed: Feed) -> Shared {
        Arc::new(Mutex::new(Self {
            terminal,
            feed,
            requests: Requests::default(),
            due: None,
            waker: false,
            drawn_by: egui::ViewportId::ROOT,
            fresh: 0,
        }))
    }

    /// Records what the window's controls asked for in a frame.
    pub(crate) fn ask(&mut self, requests: Requests) {
        self.requests.append(requests);
    }

    /// Records that the window drew a frame and wants the next one `after`
    /// this long.
    pub(crate) fn drew(&mut self, now: Instant, after: Duration) {
        self.due = Some(now + after);
    }

    /// Takes what the controls have asked for, oldest first.
    pub(crate) fn take_requests(&mut self) -> Requests {
        std::mem::take(&mut self.requests)
    }
}

/// Locks the cell; a lock a panic poisoned is taken as it is, since the
/// model is plain data.
pub(crate) fn lock(cell: &Shared) -> MutexGuard<'_, Popped> {
    cell.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Takes the lines waiting for the popped-out terminal into its model, up to
/// [`LINES_PER_DRAIN`], and returns how many. The window's frame and the main
/// window's `logic` both call it.
pub(crate) fn drain_shared(cell: &Shared) -> usize {
    let mut popped = lock(cell);
    let Popped {
        terminal,
        feed,
        fresh,
        ..
    } = &mut *popped;
    let taken = feed.drain_into(terminal, LINES_PER_DRAIN);
    *fresh += taken;
    tracing::trace!(taken, "terminal window: drain");
    taken
}

/// Takes the count of lines taken into the model since the window's last
/// frame, by either window: while the main window draws the terminal, its
/// `logic` drains before the terminal's frame, which then takes none itself
/// though lines came.
pub(crate) fn take_fresh(cell: &Shared) -> usize {
    std::mem::take(&mut lock(cell).fresh)
}

/// The window that draws the terminal's window `own`: the main window while
/// it is shown, `own` while the main window is `minimized`.
pub(crate) fn drawn_by(minimized: bool, own: egui::ViewportId) -> egui::ViewportId {
    if minimized {
        own
    } else {
        egui::ViewportId::ROOT
    }
}

/// How often the waker looks at the window.
const WAKE_EVERY: Duration = Duration::from_millis(8);
/// How late the window's frame may be before the waker asks for it.
const LATE_BY: Duration = Duration::from_millis(8);

/// Whether a window whose next frame was due at `due` is late at `now`.
fn is_late(due: Option<Instant>, now: Instant) -> bool {
    due.is_some_and(|due| now.saturating_duration_since(due) > LATE_BY)
}

/// Starts, once per cell, its waker: a thread that, every [`WAKE_EVERY`],
/// asks for a frame of the window that draws the terminal when the terminal's
/// frame is more than [`LATE_BY`] late (see the module's notes). It ends when
/// the cell is gone. If the thread cannot start, the window runs on its own
/// schedule alone.
pub(crate) fn start_waker(cell: &Shared, context: &egui::Context) {
    {
        let mut popped = lock(cell);
        if popped.waker {
            return;
        }
        popped.waker = true;
    }
    let weak = Arc::downgrade(cell);
    let context = context.clone();
    let spawned = std::thread::Builder::new()
        .name("octant-terminal-waker".to_owned())
        .spawn(move || loop {
            std::thread::sleep(WAKE_EVERY);
            let Some(cell) = weak.upgrade() else {
                return;
            };
            let (late, drawn_by) = {
                let popped = lock(&cell);
                (is_late(popped.due, Instant::now()), popped.drawn_by)
            };
            drop(cell);
            if late {
                tracing::trace!(?drawn_by, "terminal window: wake");
                context.request_repaint_of(drawn_by);
            }
        });
    if spawned.is_err() {
        // Without the waker the window still runs on its own schedule.
        lock(cell).waker = false;
    }
}

/// One window's state as the window system last reported it, in one line:
/// whether it is minimized, maximized, focused, covered (occluded) and its
/// outer rectangle, followed by the events it received this pass.
fn window_state(info: &egui::ViewportInfo) -> String {
    let flag = |value: Option<bool>| match value {
        Some(true) => "1",
        Some(false) => "0",
        None => "?",
    };
    let rect = info.outer_rect.map_or_else(
        || "?".to_owned(),
        |rect| {
            format!(
                "{:.0},{:.0} {:.0}x{:.0}",
                rect.min.x,
                rect.min.y,
                rect.width(),
                rect.height()
            )
        },
    );
    format!(
        "minimized={} maximized={} focused={} occluded={} visible={} rect={rect} events={:?}",
        flag(info.minimized),
        flag(info.maximized),
        flag(info.focused),
        flag(info.occluded),
        flag(info.visible()),
        info.events,
    )
}

/// Logs (target `octant::terminal_window`, level debug) the state of every
/// window of the app whenever it differs from the last pass's, so that what
/// the window system told the app can be laid beside what the user did.
pub(crate) fn trace_windows(context: &egui::Context) {
    static LAST: Mutex<Vec<(egui::ViewportId, String)>> = Mutex::new(Vec::new());
    if !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    let now: Vec<(egui::ViewportId, String)> = context.input(|input| {
        input
            .raw
            .viewports
            .iter()
            .map(|(id, info)| (*id, window_state(info)))
            .collect()
    });
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for (id, state) in &now {
        if !last
            .iter()
            .any(|(was, before)| was == id && before == state)
        {
            tracing::debug!(window = ?id, "{state}");
        }
    }
    for (id, _) in last.iter() {
        if !now.iter().any(|(is, _)| is == id) {
            tracing::debug!(window = ?id, "gone");
        }
    }
    *last = now;
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::state::LiveKind;

    /// A cell with an empty model and no feed.
    fn cell() -> Shared {
        Popped::new(
            Terminal::new(
                "sim".to_owned(),
                crate::state::LiveId(0),
                LiveKind::Simulator,
            ),
            Feed::default(),
        )
    }

    /// A context that records the viewports a repaint is asked for.
    fn recording_context() -> (egui::Context, Arc<Mutex<Vec<egui::ViewportId>>>) {
        let context = egui::Context::default();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&asked);
        context.set_request_repaint_callback(move |info| {
            record
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(info.viewport_id);
        });
        (context, asked)
    }

    /// A second ago.
    fn long_ago() -> Instant {
        Instant::now()
            .checked_sub(Duration::from_secs(1))
            .expect("the clock is past one second")
    }

    /// Waits until `asked` holds `id`.
    fn wait_for(asked: &Mutex<Vec<egui::ViewportId>>, id: egui::ViewportId) -> bool {
        crate::tests::wait_until("the waker to ask for a frame", || {
            let held = asked
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if held.contains(&id) {
                Ok(())
            } else {
                Err(format!("{} requests, none for {id:?}", held.len()))
            }
        });
        true
    }

    #[test]
    fn a_frame_is_late_only_past_its_due_time_and_the_allowance() {
        let now = Instant::now();
        assert!(!is_late(None, now), "no frame yet: nothing is due");
        assert!(!is_late(Some(now + Duration::from_millis(30)), now));
        assert!(!is_late(Some(now), now + LATE_BY));
        assert!(is_late(Some(now), now + LATE_BY + Duration::from_millis(1)));
    }

    #[test]
    fn the_main_window_draws_the_terminal_unless_it_is_minimized() {
        let own = egui::ViewportId::from_hash_of("own");
        assert_eq!(drawn_by(false, own), egui::ViewportId::ROOT);
        assert_eq!(drawn_by(true, own), own);
    }

    #[test]
    fn the_waker_asks_the_drawing_window_for_a_late_frame_and_ends_with_the_cell() {
        let (context, asked) = recording_context();
        let cell = cell();
        let own = egui::ViewportId::from_hash_of("terminal");
        {
            let mut popped = lock(&cell);
            popped.drawn_by = own;
            // The window drew long ago and wanted its next frame 33 ms later:
            // its event loop never came back (a held border on Windows).
            popped.drew(long_ago(), Duration::from_millis(33));
        }
        start_waker(&cell, &context);
        assert!(wait_for(&asked, own), "the late frame is asked for");
        // A frame on time is left to the window's own schedule.
        lock(&cell).drew(Instant::now(), Duration::from_secs(60));
        std::thread::sleep(WAKE_EVERY * 3);
        asked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        std::thread::sleep(WAKE_EVERY * 4);
        assert!(
            asked
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty(),
            "nothing is late"
        );
        // The main window draws it again: the waker asks the main window.
        {
            let mut popped = lock(&cell);
            popped.drawn_by = egui::ViewportId::ROOT;
            popped.drew(long_ago(), Duration::from_millis(33));
        }
        assert!(wait_for(&asked, egui::ViewportId::ROOT));
        // The cell is gone (docked or closed): the waker ends and asks no more.
        let weak = Arc::downgrade(&cell);
        drop(cell);
        assert!(weak.upgrade().is_none());
        std::thread::sleep(WAKE_EVERY * 3);
        asked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        std::thread::sleep(WAKE_EVERY * 4);
        assert!(
            asked
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty(),
            "the waker ended with the cell"
        );
    }

    #[test]
    fn a_window_state_is_one_line_with_every_flag() {
        let info = egui::ViewportInfo {
            minimized: Some(false),
            maximized: Some(true),
            focused: Some(true),
            occluded: None,
            outer_rect: Some(egui::Rect::from_min_size(
                egui::pos2(-9.0, -9.0),
                egui::vec2(1938.0, 1158.0),
            )),
            ..Default::default()
        };
        let state = window_state(&info);
        assert!(
            state.starts_with("minimized=0 maximized=1 focused=1 occluded=?"),
            "{state}"
        );
        assert!(state.contains("rect=-9,-9 1938x1158"), "{state}");
        assert!(!state.contains('\n'));
    }

    #[test]
    fn a_cell_gets_one_waker() {
        let (context, _asked) = recording_context();
        let cell = cell();
        start_waker(&cell, &context);
        assert!(lock(&cell).waker);
        // A second start, as every frame of the main window makes, is a no-op.
        start_waker(&cell, &context);
        assert!(lock(&cell).waker);
    }
}
