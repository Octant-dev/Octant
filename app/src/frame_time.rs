//! # Frame Time
//!
//! The time the interface takes to build a frame, averaged over the last
//! [`WINDOW`] frames, as the top bar's readout shows it (`--frame-time`).
//! It measures building the frame (state, layout, drawing commands), not the
//! graphics card's work, which egui does after the app returns.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/frame_time.rs` | Entry | Arturo de los Rios | 2026-11-19 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`FrameTime`] | struct | the last frames' times; `record` adds one, `text` is the readout |
//! | [`WINDOW`] | const | how many frames the mean covers |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the standard library only |
//! | Used by | [`crate::app::OctantApp`] (measures), [`crate::ui::regions::status`] (shows) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::collections::VecDeque;
use std::time::Duration;

/// How many frames the readout averages.
pub(crate) const WINDOW: usize = 60;

/// The times of the last [`WINDOW`] frames.
#[derive(Debug, Default)]
pub(crate) struct FrameTime {
    /// Oldest first; never longer than [`WINDOW`].
    recent: VecDeque<Duration>,
}

impl FrameTime {
    /// Adds the time one frame took, dropping the oldest beyond [`WINDOW`].
    pub(crate) fn record(&mut self, frame: Duration) {
        if self.recent.len() == WINDOW {
            self.recent.pop_front();
        }
        self.recent.push_back(frame);
    }

    /// The mean and the longest of the recorded frames, in milliseconds, or
    /// `None` before the first.
    fn summary(&self) -> Option<(f64, f64)> {
        let count = u32::try_from(self.recent.len()).ok().filter(|n| *n > 0)?;
        let total: Duration = self.recent.iter().sum();
        let longest = self.recent.iter().max()?;
        Some((
            total.as_secs_f64() * 1_000.0 / f64::from(count),
            longest.as_secs_f64() * 1_000.0,
        ))
    }

    /// The readout, such as `2.4 ms (max 6.1)`; `-` before the first frame.
    pub(crate) fn text(&self) -> String {
        self.summary().map_or_else(
            || "-".to_owned(),
            |(mean, longest)| format!("{mean:.1} ms (max {longest:.1})"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    #[test]
    fn nothing_is_shown_before_the_first_frame() {
        assert_eq!(FrameTime::default().text(), "-");
    }

    #[test]
    fn the_readout_is_the_mean_and_the_longest() {
        let mut times = FrameTime::default();
        for frame in [2, 4, 9] {
            times.record(ms(frame));
        }
        assert_eq!(times.text(), "5.0 ms (max 9.0)");
    }

    #[test]
    fn only_the_last_window_of_frames_counts() {
        let mut times = FrameTime::default();
        times.record(ms(100));
        for _ in 0..WINDOW {
            times.record(ms(1));
        }
        assert_eq!(times.text(), "1.0 ms (max 1.0)");
    }
}
