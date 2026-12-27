//! # Alerts door
//!
//! The state's side of the alerts: reading what is new, against the limits and
//! for silences, and the intents about an alert.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/alerts_door.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `AppState::watch_alerts` | fn | reads what is new, a bounded part of it; says whether there is more |
//! | `AppState::alerts` | fn | the [`Alerts`] |
//! | `AppState::apply_alert` | fn | the intents `AcknowledgeAlert`, `AcknowledgeAlerts`, `GoToAlert` and `SetAlertsListed` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`Alerts`]; [`crate::state::align`] (a source's own time as the views show it) |
//! | Used by | [`AppState::apply`](super::AppState); [`crate::app`] (reads on every pass) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{misrouted, AppState};
use crate::state::alerts::{AlertId, Alerts};
use crate::state::align::to_view;
use crate::state::{Intent, ViewKind};
use std::collections::HashMap;
use std::time::Duration;

/// The most of the time shown that an alert gone to takes up: a part of it.
const FILLS: (u32, u32) = (4, 5);
/// How much nearer an alert is shown at most that is in the time shown already;
/// once it takes up this part of it, it is near enough.
const NEARER: u32 = 10;

impl AppState {
    /// Reads what is new in the channels that have limits or states to be told
    /// of and in the sources that
    /// were listened to, as much as a pass may take. Returns whether there is
    /// more to read.
    pub(crate) fn watch_alerts(&mut self) -> bool {
        let set = self.display.iter();
        let set: HashMap<_, _> = set
            .filter_map(|(id, display)| Some((id, display.limits?)))
            .collect();
        self.alerts.advance(&self.sources, &set, &self.state_levels)
    }

    /// Returns when the channels were outside their limits, and the sources
    /// silent.
    pub(crate) fn alerts(&self) -> &Alerts {
        &self.alerts
    }

    /// Applies the intents about an alert.
    pub(super) fn apply_alert(&mut self, intent: Intent) {
        match intent {
            Intent::AcknowledgeAlert(id) => self.alerts.acknowledge(&id),
            Intent::AcknowledgeAlerts => self.alerts.acknowledge_all(),
            Intent::GoToAlert(id) => self.go_to_alert(&id),
            Intent::SetAlertsListed { view, only_waiting } => {
                if let Some(ViewKind::Alerts(list)) = self.views.kind_mut(view) {
                    list.only_waiting = only_waiting;
                }
            }
            other => misrouted(&other),
        }
    }

    /// Shows the time of the alert `id`: a replay goes to where it was worst;
    /// else the time shown moves to have it in the middle, and grows when the
    /// alert would not fit. Is the alert in it already, it is shown from nearer.
    fn go_to_alert(&mut self, id: &AlertId) {
        let offset = self.source_offset(id.source());
        let Some(alert) = self.alerts.get(id) else {
            return;
        };
        let [from, until, worst] =
            [alert.from(), alert.until(), alert.worst_at()].map(|time| to_view(time, offset));
        if self.replaying() {
            self.scrub(worst);
            self.end_scrub();
            return;
        }
        let Some(time) = &self.time else {
            return;
        };
        // A silence can last longer than there is data to show.
        let until = until.min(*time.extent().end()).max(from);
        let shown = time.visible();
        let span = shown.end().duration_since(*shown.start());
        let long = until.duration_since(from);
        let in_it = shown.contains(&from) && shown.contains(&until);
        let near = long.saturating_mul(NEARER).max(span / NEARER);
        let span = if in_it { span.min(near) } else { span };
        let span = span.max(long.saturating_mul(FILLS.1) / FILLS.0);
        let start = from.saturating_sub(span.saturating_sub(long) / 2);
        let start = start.max(*time.extent().start());
        self.set_visible_range(start..=start.saturating_add(span.max(Duration::from_nanos(1))));
    }
}

#[cfg(test)]
mod tests;
