//! # Page door
//!
//! The state's side of the pages of views: the intents `TurnPage` and
//! `MoveToPage`, and which view is active on the page shown. A page itself is
//! part of the [`Layout`](crate::state::Layout); one is added with the intent
//! `AddView` at [`Place::Page`](crate::state::Place::Page).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/page_door.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `AppState::set_active_view` | fn | the intent `SetActiveView`: a view becomes the active one, and its page is shown |
//! | `AppState::turn_page` | fn | the intent `TurnPage`: shows a page, with the view last chosen on it active |
//! | `AppState::move_to_page` | fn | the intent `MoveToPage`: a view goes to another page, which is shown |
//! | `AppState::keep_active_on_page` | fn | makes a view of the page shown active when the active one is on another |
//!
//! The active view is always on the page shown: what the Selection panel sets
//! and the Sources panel adds to is then on the screen.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`Layout`](crate::state::Layout) |
//! | Used by | [`AppState::apply`](super::AppState) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::views::ViewId;

impl AppState {
    /// Makes the view `id` the active one, on its page. An unknown view changes
    /// nothing.
    pub(super) fn set_active_view(&mut self, id: ViewId) {
        self.views.set_active(id);
        if self.views.get(id).is_some() {
            self.layout.select(id);
        }
    }

    /// The intent `TurnPage`: shows the page at `page`, with the view last
    /// chosen on it active. No such page changes nothing.
    pub(super) fn turn_page(&mut self, page: usize) {
        if self.layout.turn_to(page) {
            self.keep_active_on_page();
        }
    }

    /// The intent `MoveToPage`: moves `view` to the page at `page`, or to a
    /// new one after the last, and makes it the active view there.
    pub(super) fn move_to_page(&mut self, view: ViewId, page: usize) {
        if self.layout.move_to_page(view, page) {
            self.keep_active_on_page();
        }
    }

    /// Makes the view last chosen on the page shown the active one, when the
    /// active one is on another page.
    pub(super) fn keep_active_on_page(&mut self) {
        let page = self.layout.page();
        if page.contains(self.views.active().id) {
            return;
        }
        let front = self.layout.front();
        let takes = |view: &ViewId| {
            let view = self.views.get(*view);
            view.is_some_and(|view| view.kind.channels().is_some())
        };
        // The view that takes channels while one without them is active is on
        // this page too, when there is one.
        let target = page.order().into_iter().find(takes);
        if let Some(target) = target.filter(|_| !takes(&front)) {
            self.views.set_active(target);
        }
        self.views.set_active(front);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::layout::Place;
    use crate::state::views::{PlotView, TerminalView, ViewKind};
    use crate::state::Intent;

    /// Adds a plot at `place`.
    fn add(state: &mut AppState, place: Place) {
        let kind = ViewKind::Plot(PlotView::overlay());
        state.apply(Intent::AddView { kind, place });
        assert_eq!(state.layout().check(state.views()), Ok(()));
    }

    /// Which page is shown, of how many, and the active view.
    fn at(state: &AppState) -> (usize, usize, u64) {
        let active = state.views().active().id;
        assert!(state.layout().page().contains(active), "on the page shown");
        assert_eq!(state.layout().check(state.views()), Ok(()));
        let layout = state.layout();
        (layout.shown(), layout.pages(), active.0)
    }

    #[test]
    fn turning_back_to_a_page_makes_the_view_chosen_there_active_again() {
        let mut state = AppState::default();
        add(&mut state, Place::Tab(ViewId(1)));
        state.apply(Intent::SetActiveView(ViewId(1)));
        add(&mut state, Place::Page);
        assert_eq!(at(&state), (1, 2, 3));
        state.apply(Intent::TurnPage(0));
        assert_eq!(at(&state), (0, 2, 1));
        state.apply(Intent::TurnPage(7));
        assert_eq!(at(&state), (0, 2, 1), "no such page");
        // Going to a view goes to its page.
        state.apply(Intent::SetActiveView(ViewId(3)));
        assert_eq!(at(&state), (1, 2, 3));
        // A new page comes after the one shown.
        state.apply(Intent::TurnPage(0));
        add(&mut state, Place::Page);
        assert_eq!(at(&state), (1, 3, 4));
        assert_eq!(state.layout().order().last(), Some(&ViewId(3)));
    }

    #[test]
    fn a_page_goes_with_its_last_view_and_the_active_view_stays_on_the_page_shown() {
        let mut state = AppState::default();
        add(&mut state, Place::Page);
        add(&mut state, Place::Tab(ViewId(2)));
        // The view before it in the list is on the same page: it is chosen.
        state.apply(Intent::RemoveView(ViewId(3)));
        assert_eq!(at(&state), (1, 2, 2));
        add(&mut state, Place::Tab(ViewId(2)));
        // Here it is on the other page: the one left on this page is chosen.
        state.apply(Intent::SetActiveView(ViewId(2)));
        state.apply(Intent::RemoveView(ViewId(2)));
        assert_eq!(at(&state), (1, 2, 4));
        state.apply(Intent::RemoveView(ViewId(4)));
        assert_eq!(at(&state), (0, 1, 1));
        state.apply(Intent::RemoveView(ViewId(1)));
        assert_eq!(at(&state), (0, 1, 1), "the last view stays");
    }

    #[test]
    fn a_view_moves_to_the_next_page_or_to_a_new_one() {
        let mut state = AppState::default();
        let go = |view, page| Intent::MoveToPage {
            view: ViewId(view),
            page,
        };
        state.apply(go(1, 1));
        assert_eq!(at(&state), (0, 1, 1), "alone on its page already");
        add(&mut state, Place::Tab(ViewId(1)));
        state.apply(go(2, 1));
        assert_eq!(at(&state), (1, 2, 2));
        state.apply(go(2, 1));
        assert_eq!(at(&state), (1, 2, 2), "there already");
        // Back as a tab: its page goes, being empty.
        state.apply(go(2, 0));
        assert_eq!(at(&state), (0, 1, 2));
        assert_eq!(state.layout().order(), [ViewId(1), ViewId(2)]);
        state.apply(go(9, 1));
        assert_eq!(at(&state), (0, 1, 2), "no such view");
    }

    #[test]
    fn channels_go_to_a_plot_of_the_page_shown() {
        let mut state = AppState::default();
        add(&mut state, Place::Page);
        let kind = ViewKind::Terminal(TerminalView);
        let place = Place::Tab(ViewId(2));
        state.apply(Intent::AddView { kind, place });
        state.apply(Intent::TurnPage(0));
        assert_eq!(state.views().data_view().id, ViewId(1));
        state.apply(Intent::TurnPage(1));
        assert_eq!(at(&state), (1, 2, 3));
        assert_eq!(state.views().data_view().id, ViewId(2));
    }
}
