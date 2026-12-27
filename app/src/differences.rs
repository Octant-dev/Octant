//! # Differences
//!
//! Computes the differences of the comparisons the user asked for, each on a
//! worker: the state queues a job when a channel of either side changed, and
//! takes the channel that came of it. The channels a job reads are snapshots
//! that share every chunk, taken only when there is a worker for them, so the
//! frame goes on and nothing waits copied.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/differences.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Differences::start`] | fn | takes jobs from the state (`AppState::take_difference_jobs_up_to`), as many as may run at once |
//! | [`Differences::poll`] | fn | hands the state what was computed (`AppState::receive_difference`) |
//! | [`most_at_once`] | fn | how many run at once: the machine's parallelism, at most [`MAX_WORKERS`] |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::compute::difference`; [`Worker`]; [`AppState`] |
//! | Used by | [`crate::app::OctantApp`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::difference::DifferenceResult;
use crate::state::AppState;
use crate::worker::Worker;
use eframe::egui;
use octant_origin::{Channel, ChannelId};
use std::sync::Arc;

/// The most difference jobs that run at once, whatever the machine.
const MAX_WORKERS: usize = 4;

/// How a difference is computed: what a worker calls.
type Compute = Arc<dyn Fn(&Channel, &Channel, i64) -> Channel + Send + Sync>;

/// A difference being computed.
struct Running {
    /// The channel of the derived source it is for.
    target: ChannelId,
    /// The generation it was started for.
    generation: u64,
    /// Answers with the channel.
    worker: Worker<DifferenceResult>,
}

/// The differences being computed.
pub(crate) struct Differences {
    /// One for each worker.
    running: Vec<Running>,
    /// How one is computed.
    compute: Compute,
}

impl Default for Differences {
    fn default() -> Self {
        Self {
            running: Vec::new(),
            compute: Arc::new(octant_origin::compute::difference),
        }
    }
}

impl Differences {
    /// Replaces how a difference is computed, such as by a test's that waits.
    #[cfg(test)]
    pub(crate) fn set_compute(&mut self, compute: Compute) {
        self.compute = compute;
    }

    /// Starts the jobs the state has queued, as many as there is room for
    /// under [`most_at_once`]; the rest wait in the state, not copied.
    pub(crate) fn start(&mut self, state: &mut AppState, context: &egui::Context) {
        let room = most_at_once().saturating_sub(self.running.len());
        for job in state.take_difference_jobs_up_to(room) {
            let compute = Arc::clone(&self.compute);
            self.running.push(Running {
                target: job.target.clone(),
                generation: job.generation,
                worker: Worker::start("octant-difference", context, move || {
                    job.run(|a, b, offset| compute(a, b, offset))
                }),
            });
        }
    }

    /// Hands the state the differences that have been computed.
    pub(crate) fn poll(&mut self, state: &mut AppState) {
        self.running.retain(|running| {
            let Some(answer) = running.worker.answer() else {
                return true;
            };
            state.receive_difference(answer.unwrap_or_else(|reason| DifferenceResult {
                target: running.target.clone(),
                generation: running.generation,
                channel: Err(reason),
            }));
            false
        });
    }
}

/// Returns how many difference jobs may run at once: the machine's
/// parallelism, at most [`MAX_WORKERS`], and at least one. A job gets a thread
/// only while it runs, so no more threads than this exist for differences.
pub(crate) fn most_at_once() -> usize {
    std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(MAX_WORKERS)
}
