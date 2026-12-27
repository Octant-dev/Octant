//! # Terminal door
//!
//! The state's side of a live source's terminal: opening it for a source,
//! feeding it the raw lines and the count of those dropped, keeping the sends
//! and their results, and the intents that set its mode, pause and clear. The
//! runtime ([`crate::live`]) opens the feed only while the terminal is open.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/terminal_door.rs` | State | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `terminal`, `open_terminal`, `close_terminal` | fn | the terminal, and opening and closing it; its view goes in the dock with it and out with it |
//! | `pop_out_terminal`, `dock_terminal` | fn | the intents that move it to a window of its own and back |
//! | `terminal_push`, `terminal_dropped`, `terminal_connection` | fn | what the runtime feeds it |
//! | `terminal_sent`, `terminal_remember` | fn | a send's result, and the send as typed |
//! | `terminal_capture` | fn | what the capture to a file has done, for the bar |
//! | `set_terminal_paused`, `clear_terminal` | fn | the intents |
//! | `live_kind` | fn | the kind of transport of a connection's source |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`crate::state::Terminal`] |
//! | Used by | [`AppState::apply`](super::AppState), [`crate::live`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::layout::{Place, SplitAxis};
use crate::state::terminal::{CaptureStatus, SendResult};
use crate::state::views::{TerminalView, ViewKind};
use crate::state::{Intent, LiveId, LiveKind, NoticeLevel, Terminal};
use octant_origin::Timestamp;

impl AppState {
    /// Returns the open terminal.
    pub(crate) fn terminal(&self) -> Option<&Terminal> {
        self.terminal.as_ref()
    }

    /// Returns the kind of transport of the source the connection `id` feeds.
    pub(crate) fn live_kind(&self, id: LiveId) -> Option<LiveKind> {
        self.sources
            .iter()
            .filter_map(super::super::Source::live_info)
            .find(|info| info.id == id)
            .map(|info| info.kind)
    }

    /// Opens the terminal of the source `source`, fed by the connection `id`.
    /// A terminal that was open is replaced. Its view goes in the dock, split
    /// below the active view, and becomes active; the one view there is
    /// shows the new source.
    pub(crate) fn open_terminal(&mut self, source: String, id: LiveId, kind: LiveKind) {
        // One that was popped out stays in its window.
        let popped = self
            .terminal
            .as_ref()
            .is_some_and(|terminal| terminal.popped);
        let mut terminal = Terminal::new(source, id, kind);
        terminal.popped = popped;
        self.terminal = Some(terminal);
        if !popped {
            self.show_terminal_view();
        }
    }

    /// Shows the terminal in the dock: its view, split below the active one
    /// when there is none, active, titled with the source. When the views
    /// are full there is nowhere to show it, and it closes.
    fn show_terminal_view(&mut self) {
        let Some(terminal) = &self.terminal else {
            return;
        };
        let title = format!("Terminal: {}", terminal.source);
        if let Some(view) = self.views.terminal() {
            self.views.set_active(view);
            self.layout.select(view);
        } else {
            let active = self.views.active().id;
            self.apply(Intent::AddView {
                kind: ViewKind::Terminal(TerminalView),
                place: Place::Split(active, SplitAxis::Column),
            });
        }
        if let Some(view) = self.views.terminal() {
            self.views.set_title(view, title);
        } else {
            self.terminal = None;
            self.notify(
                NoticeLevel::Error,
                "There is no room for a terminal view.".to_owned(),
            );
        }
    }

    /// Moves the terminal out of the dock, into a window of its own: its view
    /// goes, it stays open. Nothing is remembered of its place.
    pub(super) fn pop_out_terminal(&mut self) {
        let Some(terminal) = &mut self.terminal else {
            return;
        };
        if terminal.popped {
            return;
        }
        terminal.popped = true;
        if let Some(view) = self.views.terminal() {
            self.take_view_out(view);
        }
    }

    /// Puts a popped-out terminal back in the dock.
    pub(super) fn dock_terminal(&mut self) {
        let Some(terminal) = &mut self.terminal else {
            return;
        };
        if terminal.popped {
            terminal.popped = false;
            self.show_terminal_view();
        }
    }

    /// Closes the terminal, forgets its lines and removes its view; a window
    /// it had is let go (the runtime has taken the feed out of it).
    pub(crate) fn close_terminal(&mut self) {
        self.terminal = None;
        self.window = None;
        if let Some(view) = self.views.terminal() {
            self.remove_view(view);
        }
    }

    /// Returns the cell a popped-out terminal shares with its window, once
    /// the runtime has made it.
    pub(crate) fn terminal_window(&self) -> Option<&crate::terminal_window::Shared> {
        self.window.as_ref()
    }

    /// Returns whether the terminal is popped out (in a window of its own).
    pub(crate) fn terminal_popped(&self) -> bool {
        self.terminal
            .as_ref()
            .is_some_and(|terminal| terminal.popped)
    }

    /// Takes the model out of the window's cell for the dock again: the
    /// docked model is the cell's, with the lines the window took. Returns the
    /// cell, which the runtime empties of its feed.
    pub(crate) fn take_terminal_window(&mut self) -> Option<crate::terminal_window::Shared> {
        let cell = self.window.take()?;
        if let Some(terminal) = &mut self.terminal {
            let model = crate::terminal_window::lock(&cell).terminal.clone();
            let popped = terminal.popped;
            *terminal = model;
            terminal.popped = popped;
        }
        Some(cell)
    }

    /// Keeps the cell a popped-out terminal shares with its window.
    pub(crate) fn set_terminal_window(&mut self, cell: crate::terminal_window::Shared) {
        self.window = Some(cell);
    }

    /// Runs `change` on the terminal's model: the window's while it is popped
    /// out, else the open terminal's. Nothing when there is none.
    fn with_terminal(&mut self, change: impl FnOnce(&mut Terminal)) {
        if let Some(cell) = &self.window {
            change(&mut crate::terminal_window::lock(cell).terminal);
        } else if let Some(terminal) = &mut self.terminal {
            change(terminal);
        }
    }

    /// Returns the terminal's lines as a file holds them, whichever model has
    /// them.
    pub(crate) fn terminal_file_text(&self) -> Option<(String, String)> {
        if let Some(cell) = &self.window {
            let popped = crate::terminal_window::lock(cell);
            return Some((
                popped.terminal.source.clone(),
                popped.terminal.as_file_text(),
            ));
        }
        self.terminal
            .as_ref()
            .map(|terminal| (terminal.source.clone(), terminal.as_file_text()))
    }

    /// Adds raw lines (arrival, bytes, refused) to the terminal.
    pub(crate) fn terminal_push(&mut self, lines: Vec<(Timestamp, Vec<u8>, bool)>) {
        self.with_terminal(|terminal| terminal.push(lines));
    }

    /// Keeps what the capture to a file has done, or that none runs.
    pub(crate) fn terminal_capture(&mut self, status: Option<CaptureStatus>) {
        self.with_terminal(|terminal| terminal.capture = status);
    }

    /// Keeps the number of lines the feed has dropped since it opened.
    pub(crate) fn terminal_dropped(&mut self, dropped: u64) {
        self.with_terminal(|terminal| terminal.dropped = dropped);
    }

    /// The source's latest connection changed (a reconnect).
    pub(crate) fn terminal_connection(&mut self, id: LiveId) {
        if let Some(terminal) = &mut self.terminal {
            terminal.connection = id;
        }
        self.with_terminal(|terminal| terminal.connection = id);
    }

    /// Keeps the result of a send, for the terminal of the connection `id`.
    pub(super) fn terminal_sent(&mut self, id: LiveId, bytes: usize, error: Option<String>) {
        self.with_terminal(|terminal| {
            if terminal.connection == id {
                terminal.last_result = Some(SendResult { bytes, error });
            }
        });
    }

    /// Remembers a send as typed.
    pub(crate) fn terminal_remember(&mut self, typed: String) {
        self.with_terminal(|terminal| {
            terminal.remember(typed);
            terminal.last_result = None;
        });
    }

    /// Stops or restarts the terminal's view from scrolling.
    pub(super) fn set_terminal_paused(&mut self, paused: bool) {
        self.with_terminal(|terminal| terminal.paused = paused);
    }

    /// Forgets the terminal's lines.
    pub(super) fn clear_terminal(&mut self) {
        self.with_terminal(Terminal::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::layout::{Dock, Node};
    use crate::state::{LoadEvent, ViewId};
    use crate::workspace_file::WorkspaceDocument;
    use octant_origin::Timestamp;
    use std::path::PathBuf;

    /// A state with a second plot, so there is a panel to drag to, and a
    /// terminal of `board` open.
    fn opened() -> AppState {
        let mut state = AppState::default();
        state.apply(Intent::AddView {
            kind: ViewKind::Plot(crate::state::views::PlotView::default()),
            place: Place::Tab(ViewId(1)),
        });
        state.apply(Intent::SetActiveView(ViewId(1)));
        state.open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
        state
    }

    fn terminal_views(state: &AppState) -> Vec<ViewId> {
        state
            .views()
            .iter()
            .filter(|view| matches!(view.kind, ViewKind::Terminal(_)))
            .map(|view| view.id)
            .collect()
    }

    #[test]
    fn opening_the_terminal_adds_one_view_split_below_the_active_one() {
        let state = opened();
        let view = state.views().terminal().unwrap();
        assert_eq!(terminal_views(&state), [view]);
        assert_eq!(state.views().active().id, view, "it is active");
        assert_eq!(state.views().get(view).unwrap().title, "Terminal: board");
        assert_eq!(state.layout().check(state.views()), Ok(()));
        let Node::Split { axis, children, .. } = state.layout().page() else {
            panic!("a split: {:?}", state.layout());
        };
        assert_eq!(*axis, SplitAxis::Column);
        assert!(
            matches!(children.last(), Some(Node::Tabs { views, .. }) if views == &[view]),
            "the terminal is alone in the panel below"
        );
    }

    #[test]
    fn a_second_open_shows_the_same_view_for_the_other_source() {
        let mut state = opened();
        let view = state.views().terminal().unwrap();
        state.apply(Intent::SetActiveView(ViewId(1)));
        state.open_terminal("other".to_owned(), LiveId(2), LiveKind::Udp);
        assert_eq!(terminal_views(&state), [view], "one terminal view at most");
        assert_eq!(state.views().get(view).unwrap().title, "Terminal: other");
        assert_eq!(state.views().active().id, view);
        assert_eq!(state.terminal().unwrap().source, "other");
        assert_eq!(state.layout().check(state.views()), Ok(()));
    }

    #[test]
    fn removing_the_tab_closes_the_terminal() {
        let mut state = opened();
        let view = state.views().terminal().unwrap();
        state.apply(Intent::RemoveView(view));
        assert!(state.terminal().is_none());
        assert!(terminal_views(&state).is_empty());
        assert_eq!(state.layout().check(state.views()), Ok(()));
    }

    #[test]
    fn closing_the_terminal_removes_its_view() {
        let mut state = opened();
        state.close_terminal();
        assert!(state.terminal().is_none());
        assert!(terminal_views(&state).is_empty());
        assert_eq!(state.layout().check(state.views()), Ok(()));
        assert!(
            matches!(state.views().active().kind, ViewKind::Plot(_)),
            "a plot is active again"
        );
    }

    #[test]
    fn the_last_plot_stays_while_a_terminal_is_open() {
        let mut state = AppState::default();
        state.open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
        state.apply(Intent::RemoveView(ViewId(1)));
        assert!(
            state.views().get(ViewId(1)).is_some(),
            "a dock of only a terminal is refused"
        );
    }

    #[test]
    fn the_terminal_tab_moves_into_another_panel() {
        let mut state = opened();
        let view = state.views().terminal().unwrap();
        state.apply(Intent::MoveView {
            view,
            target: ViewId(2),
            dock: Dock::Center,
        });
        assert_eq!(state.layout().check(state.views()), Ok(()));
        assert_eq!(state.views().active().id, view);
        assert!(state.layout().contains(view));
        assert_eq!(
            state.terminal().map(|terminal| terminal.source.as_str()),
            Some("board"),
            "moving a tab keeps the terminal open"
        );
    }

    #[test]
    fn a_workspace_never_saves_the_terminal_and_opening_one_has_none() {
        let mut state = opened();
        let saved = WorkspaceDocument::capture(&state).to_json();
        let reread = WorkspaceDocument::from_json(&saved).unwrap();
        assert!(
            reread
                .views
                .iter()
                .all(|view| !matches!(view.kind, ViewKind::Terminal(_))),
            "no terminal view in the file"
        );
        assert_eq!(reread.views.len(), 2, "every other view is kept");
        assert_eq!(
            reread.skipped_views, 0,
            "nothing of the terminal was skipped"
        );
        assert!(!reread.layout_reset, "the layout fit the views as saved");
        let views = crate::state::Views::restore(reread.views.clone(), reread.active_view);
        assert_eq!(reread.layout.check(&views), Ok(()), "the layout is valid");
        // Opening it closes the terminal that was open.
        state.receive(LoadEvent::WorkspaceOpened {
            path: PathBuf::from("/ws/w.octant"),
            document: Box::new(reread),
        });
        assert!(state.terminal().is_none());
        assert!(terminal_views(&state).is_empty());
        assert_eq!(state.layout().check(state.views()), Ok(()));
    }

    #[test]
    fn popping_out_removes_the_view_and_marks_the_terminal_popped() {
        let mut state = opened();
        state.apply(Intent::PopOutTerminal);
        assert!(state.terminal().unwrap().popped);
        assert!(terminal_views(&state).is_empty(), "no tab in the dock");
        assert_eq!(state.layout().check(state.views()), Ok(()));
        assert!(matches!(state.views().active().kind, ViewKind::Plot(_)));
        // Popping out twice changes nothing; the lines and capture stay.
        state.terminal_push(vec![(Timestamp::from_nanos(1), b"x".to_vec(), false)]);
        state.apply(Intent::PopOutTerminal);
        assert_eq!(state.terminal().unwrap().lines().len(), 1);
    }

    #[test]
    fn docking_puts_the_view_back_below_the_active_one() {
        let mut state = opened();
        state.apply(Intent::PopOutTerminal);
        state.apply(Intent::SetActiveView(ViewId(1)));
        state.apply(Intent::DockTerminal);
        assert!(!state.terminal().unwrap().popped);
        let view = state.views().terminal().unwrap();
        assert_eq!(state.views().get(view).unwrap().title, "Terminal: board");
        assert_eq!(state.views().active().id, view);
        assert_eq!(state.layout().check(state.views()), Ok(()));
        // Docking a terminal that is docked changes nothing.
        let before = state.layout().clone();
        state.apply(Intent::DockTerminal);
        assert_eq!(state.layout(), &before);
    }

    #[test]
    fn closing_the_terminal_while_popped_clears_it_and_a_reopen_stays_popped() {
        let mut state = opened();
        state.apply(Intent::PopOutTerminal);
        // Another open keeps it in its window.
        state.open_terminal("other".to_owned(), LiveId(2), LiveKind::Udp);
        assert!(state.terminal().unwrap().popped);
        assert!(terminal_views(&state).is_empty());
        state.close_terminal();
        assert!(state.terminal().is_none());
        assert!(terminal_views(&state).is_empty());
        assert_eq!(state.layout().check(state.views()), Ok(()));
        // Closed, a new open is in the dock again.
        state.open_terminal("board".to_owned(), LiveId(1), LiveKind::Serial);
        assert!(!state.terminal().unwrap().popped);
        assert_eq!(terminal_views(&state).len(), 1);
    }

    #[test]
    fn a_workspace_opened_while_popped_has_no_terminal() {
        let mut state = opened();
        state.apply(Intent::PopOutTerminal);
        let saved = WorkspaceDocument::capture(&state).to_json();
        let reread = WorkspaceDocument::from_json(&saved).unwrap();
        assert_eq!(reread.skipped_views, 0);
        state.receive(LoadEvent::WorkspaceOpened {
            path: PathBuf::from("/ws/w.octant"),
            document: Box::new(reread),
        });
        assert!(state.terminal().is_none());
    }
}
