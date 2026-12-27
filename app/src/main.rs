//! # Octant
//!
//! The process entry point: parses the command line, runs the app, and maps
//! the outcome to an exit code.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/main.rs` | Entry | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `main` | fn | process entry point: parses `std::env::args_os()` (a path may not be Unicode, and `args()` panics on one); returns the exit code below |
//!
//! | Outcome | Exit code |
//! |---|---|
//! | window closed normally, or `--help` | 0 |
//! | window or graphics failed to start | 1 (`EXIT_RUNTIME_FAILURE`) |
//! | invalid argument | 2 (`EXIT_USAGE`) |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant::cli::parse`], [`octant::cli::USAGE`], [`octant::cli::RunOptions`], [`octant::run`] |
//! | Used by | the operating system: the `octant` executable |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

// Started from the Start menu or a file, a console program would open a console
// window beside its own. A development build keeps it for its log.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use octant::cli::{self, Command};
use std::process::ExitCode;

/// Exit code for a failure to start or run the window.
const EXIT_RUNTIME_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage.
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    // `args()` panics on an argument that is not Unicode, and a path may be one.
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Command::Help) => {
            println!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Run(options)) => match octant::run(options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("octant: {error}");
                ExitCode::from(EXIT_RUNTIME_FAILURE)
            }
        },
        Err(error) => {
            eprintln!("octant: {error}\n\n{}", cli::USAGE);
            ExitCode::from(EXIT_USAGE)
        }
    }
}
