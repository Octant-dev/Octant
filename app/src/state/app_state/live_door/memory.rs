//! # Live Door: Memory
//!
//! The part of the live door about memory: one budget shared by every live
//! channel, the window of samples it leaves each, and the trim that keeps them
//! to it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/live_door/memory.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AppState::live_window`] | fn | the samples each live channel keeps: the shared budget over what every live channel costs, connected or not |
//! | [`AppState::trim_live_sources`] | fn | the one trim to it, on every pass: a channel lets go of the whole chunks it can spare, which moves no sample, and has its open chunk reserved whole |
//! | [`AppState::choose_live_memory`], [`AppState::start_live_memory`] | fn | the budget the user has chosen, and the one the app starts with |
//! | [`AppState::live_memory_mib`], [`AppState::live_ceiling_mib`], [`AppState::live_window_at`] | fn | the budget, its most, and the window another budget would give |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state::live`] (what a sample costs, the window of a budget) |
//! | Used by | [`crate::live`] (the trim); the Settings dialog; the live door |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::live::{bytes_per_live_sample, live_window, live_window_of_cost, MIN_LIVE_MIB};
use crate::state::AppState;
use octant_origin::Channel;

/// Returns `mib` MiB in bytes, saturating.
pub(super) fn mib_bytes(mib: u64) -> usize {
    usize::try_from(mib.saturating_mul(1 << 20)).unwrap_or(usize::MAX)
}

impl AppState {
    /// Returns the samples each live channel keeps now: the shared memory
    /// budget in force over what every live channel costs (see
    /// [`live_window_of_cost`]), unless a test fixed it.
    pub(crate) fn live_window(&self) -> usize {
        self.live
            .window_override
            .unwrap_or_else(|| live_window_of_cost(self.live_sample_cost(), self.live.budget))
    }

    /// Fixes the samples kept per channel, for tests that cannot make as
    /// many samples as the shared budget allows.
    #[cfg(test)]
    pub(crate) fn set_live_window(&mut self, samples: usize) {
        self.live.window_override = Some(samples);
    }

    /// Returns what one sample of every live channel, connected or not, costs
    /// in all, in bytes.
    fn live_sample_cost(&self) -> usize {
        self.sources
            .iter()
            .filter(|source| source.is_live())
            .flat_map(|source| &source.channels)
            .map(|channel| bytes_per_live_sample(&channel.kind()))
            .sum()
    }

    /// Returns the budget the user has chosen, in MiB: what is in force once
    /// the next connection delivers samples.
    pub(crate) fn live_memory_mib(&self) -> u64 {
        self.live.chosen_mib
    }

    /// Returns the most the live budget may be, in MiB.
    pub(crate) fn live_ceiling_mib(&self) -> u64 {
        self.live.ceiling_mib
    }

    /// Returns how many samples each channel would keep with `channels` live
    /// number channels sharing a budget of `mib` MiB.
    pub(crate) fn live_window_at(mib: u64, channels: usize) -> usize {
        live_window(channels, mib_bytes(mib))
    }

    /// Starts the state with the live budget `mib` (clamped) and the ceiling
    /// `ceiling_mib`, in force at once: the settings read before any
    /// connection exists.
    pub(crate) fn start_live_memory(&mut self, mib: u64, ceiling_mib: u64) {
        self.live.ceiling_mib = ceiling_mib.max(MIN_LIVE_MIB);
        self.choose_live_memory(mib);
        self.live.budget = mib_bytes(self.live.chosen_mib);
    }

    /// Chooses the live budget `mib`, from the floor to the ceiling. It is
    /// not in force until the next connection delivers its first samples: until
    /// then every live source keeps the window it has.
    pub(in crate::state::app_state) fn choose_live_memory(&mut self, mib: u64) {
        self.live.chosen_mib = mib.clamp(MIN_LIVE_MIB, self.live.ceiling_mib);
    }

    /// Trims the oldest samples of every live channel to the window,
    /// connected or not: the one place live history is trimmed. A trim lets
    /// go of whole chunks of a channel and moves no sample (see
    /// [`Channel::trim_to`]), so the pass costs a few chunks freed, and
    /// every channel is done on every pass: nothing is staged, budgeted or
    /// taken in turns. The pass also reserves the open chunk of each channel
    /// whole, so no append reallocates and a channel has allocated at most its
    /// window and two chunks.
    pub(crate) fn trim_live_sources(&mut self) {
        let window = self.live_window();
        let mut trimmed = false;
        for source in &mut self.sources {
            if !source.is_live() {
                continue;
            }
            let mut changed = false;
            for channel in &mut source.channels {
                changed |= channel.trim_to(window) > 0;
                channel.reserve_open_chunk();
            }
            if changed {
                source.rows = source.channels.iter().map(Channel::len).max().unwrap_or(0);
                if let Some(info) = source.live_info_mut() {
                    info.trimmed = true;
                }
                trimmed = true;
            }
        }
        if trimmed {
            self.update_time(false);
        }
    }
}

#[cfg(test)]
mod tests;
