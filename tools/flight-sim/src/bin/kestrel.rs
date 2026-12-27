//! # kestrel, the program
//!
//! Flies Kestrel to the edge of space and back onto its pad, and sends what its
//! computer says to a UDP port, or writes it to a file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/bin/kestrel.rs` | Flight simulator | Arturo de los Rios | 2026-12-26 |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use flight_sim::kestrel::Kestrel;
use flight_sim::solo::{fly, Program};
use std::process::ExitCode;

fn main() -> ExitCode {
    fly::<Kestrel>(Program {
        name: "kestrel",
        flies: "a small rocket to the edge of space and back onto its pad",
        port: 9005,
    })
}
