//! # petrel, the program
//!
//! Flies Petrel from runway to runway and sends what its computer says to a UDP
//! port, or writes it to a file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/bin/petrel.rs` | Flight simulator | Arturo de los Rios | 2026-12-26 |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use flight_sim::petrel::Petrel;
use flight_sim::solo::{fly, Program};
use std::process::ExitCode;

fn main() -> ExitCode {
    fly::<Petrel>(Program {
        name: "petrel",
        flies: "an uncrewed high-speed aircraft from runway to runway",
        port: 9004,
    })
}
