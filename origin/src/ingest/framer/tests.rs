//! # Tests of the Framer
//!
//! What the tests of the framer share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `framer` | fn | a framer of a mode and a longest frame |
//! | `frames_of` | fn | the frames it gives for some chunks |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::Framer`] |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod chunking;
mod config;
mod delimited;
mod marked;

use super::*;

/// All the frames `framer` gives for `chunks`, and its statistics.
fn frames_of(framer: &mut Framer, chunks: &[&[u8]]) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    for chunk in chunks {
        framer.push(chunk, |frame| frames.push(frame.to_vec()));
    }
    frames
}

/// A framer of `mode` with frames of `max_frame` bytes at most.
fn framer(mode: FrameMode, max_frame: usize) -> Framer {
    Framer::new(&FramerConfig {
        mode,
        max_frame,
        skip_first_partial: false,
    })
    .unwrap()
}
