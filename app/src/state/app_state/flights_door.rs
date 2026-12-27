//! # Flights door
//!
//! The state's side of the flights shown and compared: the intent `SetFlight`,
//! and whose flight a source is. Which sources make a flight is found in
//! [`crate::state::flights`].
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/flights_door.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `AppState::set_flight` | fn | the intent `SetFlight`: the flight with that source is A or B from now on |
//! | `AppState::plot_flights` | fn | the intent `PlotFlights`: channels of both against each other, and how far apart the first is |
//! | [`AppState::flights`] | fn | the flights in the sources |
//! | [`AppState::compared`] | fn | what the user has chosen, as a workspace keeps it |
//! | [`AppState::sides`] | fn | which of the two flights compared each source is of |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`crate::state::flights`] |
//! | Used by | [`AppState::apply`](super::AppState), the 3D view, the map, the plots, the workspace |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::compare_door::{comparable, is_number};
use super::AppState;
use crate::state::flights::{flights, Compared, Flight, Side, Sides};
use crate::state::layout::{Place, SplitAxis};
use crate::state::views::{PlotView, Stacking, ViewKind, MAX_VIEWS};
use crate::state::{NoticeLevel, ViewId};
use octant_origin::ChannelId;

impl AppState {
    /// Returns the flights in the sources: those recorded, the earliest first,
    /// and the one that is connected.
    pub(crate) fn flights(&self) -> Vec<Flight<'_>> {
        flights(&self.sources)
    }

    /// Returns which flights the user has chosen.
    pub(crate) fn compared(&self) -> &Compared {
        &self.compared
    }

    /// Returns which of the two flights compared the sources are of.
    pub(crate) fn sides(&self) -> Sides {
        if self.compared.b.is_none() {
            return Sides::default();
        }
        Sides::new(&self.compared.find(&self.flights()))
    }

    /// The intent `SetFlight`: the flight with the source called `source` is
    /// that of `side` from now on, or none is.
    pub(super) fn set_flight(&mut self, side: Side, source: Option<String>) {
        let all = flights(&self.sources);
        let known = |name: &String| all.iter().any(|flight| flight.has(name));
        if source.as_ref().is_none_or(known) {
            self.compared.choose(side, source, &all);
        }
    }

    /// The intent `PlotFlights`: a plot by channel of the `pairs`, each a channel
    /// as the flights A and B have it, in a new view under `under`. Its last lane
    /// is what the first number channel of B has more than that of A. Pairs that
    /// are not there or not of one type are left out; where a plot holds just the
    /// same, that one is shown.
    pub(super) fn plot_flights(&mut self, under: ViewId, pairs: &[[ChannelId; 2]]) {
        let both = |[a, b]: &&[ChannelId; 2]| {
            let found = self.channel(a).zip(self.channel(b));
            found.is_some_and(|(a, b)| comparable(a, b))
        };
        let pairs: Vec<&[ChannelId; 2]> = pairs.iter().filter(both).collect();
        if pairs.is_empty() {
            return;
        }
        if self.views.iter().count() >= MAX_VIEWS {
            let text = format!("There are {MAX_VIEWS} views; close one first.");
            self.notify(NoticeLevel::Warning, text);
            return;
        }
        let number = |[a, _]: &&&[ChannelId; 2]| self.channel(a).is_some_and(is_number);
        let first = pairs.iter().find(number).copied();
        let apart = first.and_then(|[a, b]| self.add_difference(b, a, None));
        self.refresh_derived_label();
        let channels: Vec<ChannelId> = pairs.into_iter().flatten().cloned().chain(apart).collect();
        let same = |kind: &ViewKind| {
            matches!(kind, ViewKind::Plot(plot)
                if plot.stacking == Stacking::Channels && plot.channels == channels)
        };
        let there = self.views.iter().find(|view| same(&view.kind));
        if let Some(there) = there.map(|view| view.id) {
            return self.set_active_view(there);
        }
        let names = self.compared.find(&self.flights()).map(|flight| {
            let name = flight.map(|flight| flight.name.clone());
            name.unwrap_or_default()
        });
        let plot = PlotView {
            channels,
            stacking: Stacking::Channels,
            ..PlotView::default()
        };
        self.add_view(ViewKind::Plot(plot), Place::Split(under, SplitAxis::Column));
        let made = self.views.active().id;
        self.views.set_title(made, names.join(" and "));
    }
}
