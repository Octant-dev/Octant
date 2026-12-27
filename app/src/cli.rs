//! # Command Line
//!
//! Parses Octant's command-line arguments into a [`Command`]. Parsing is a
//! pure function of the argument list, so every case is unit tested; the
//! binary only maps the outcome to an exit code.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/cli.rs` | Entry | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`parse`] | fn | arguments (without the program name; anything that converts to an `OsString`) → [`Command`] or [`UnknownArgument`] |
//! | [`Command`] | enum | `Run(RunOptions)` or `Help` |
//! | [`RunOptions`] | struct | what a run was asked for: `frame_time`, and the `files` to open, in the order given, as given |
//! | [`UnknownArgument`] | struct | error naming the rejected argument; implements `Error` and `Display` |
//! | [`USAGE`] | const | the help text |
//!
//! ```text
//! octant [--frame-time] [-h | --help] [--] [FILE]...
//! ```
//!
//! An argument that starts with `-` and is not an option is unknown; after
//! `--` every argument is a file, whatever it starts with. A file is not
//! checked here: Octant opens it on its first frame, and a file that is
//! missing or cannot be opened is a notice in the window, not a usage error
//! (a file association to a moved file still opens the window).
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | the standard library only |
//! | Used by | `app/src/main.rs`; [`crate::app::run`] (the files to open) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

/// The usage text printed by `--help` and after an invalid argument.
pub const USAGE: &str = "\
Usage: octant [OPTIONS] [--] [FILE]...

Arguments:
  FILE              A recording (.csv, .tsv, .txt, .octrec) or a workspace (.octant) to open,
                    in the order given; after --, an argument that starts with - is a file

Options:
      --frame-time  Show the time the interface takes to build a frame, in the top bar
  -h, --help        Print this help

Environment:
  OCTANT_LOG        Log to standard error, filtered like RUST_LOG (for example OCTANT_LOG=info)";

/// What the command line asked for.
#[derive(Debug, Eq, PartialEq)]
pub enum Command {
    /// Open the workbench.
    Run(RunOptions),
    /// Print [`USAGE`] and exit.
    Help,
}

/// What a run of the workbench was asked for.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RunOptions {
    /// Show the frame-time readout in the top bar (`--frame-time`).
    pub frame_time: bool,
    /// The files to open on the first frame, in the order given, as given.
    pub files: Vec<PathBuf>,
}

/// An argument Octant does not understand.
#[derive(Debug, Eq, PartialEq)]
pub struct UnknownArgument(pub String);

impl fmt::Display for UnknownArgument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "unknown argument '{}'", self.0)
    }
}

impl std::error::Error for UnknownArgument {}

/// Parses `arguments`, which exclude the program name.
///
/// An argument is, in turn: `--`, after which every argument is a file;
/// `-h` or `--help`; `--frame-time`; an argument that starts with `-`, which
/// is unknown (including one that is not Unicode); or a file, which keeps its
/// path as given. `-h` or `--help` gives [`Command::Help`] when every argument
/// is known; the first argument that cannot be taken is an error, even after
/// `--help`.
///
/// # Errors
///
/// Returns [`UnknownArgument`] for the first argument that starts with `-`
/// before a `--` and is not `-h`, `--help` or `--frame-time`.
///
/// # Examples
///
/// ```
/// use octant::cli::{parse, Command, RunOptions};
///
/// assert_eq!(parse(Vec::<String>::new()), Ok(Command::Run(RunOptions::default())));
/// assert_eq!(
///     parse(["--frame-time".to_owned()]),
///     Ok(Command::Run(RunOptions { frame_time: true, files: Vec::new() }))
/// );
/// assert_eq!(
///     parse(["run.csv", "--", "-odd.csv"]),
///     Ok(Command::Run(RunOptions {
///         frame_time: false,
///         files: vec!["run.csv".into(), "-odd.csv".into()],
///     }))
/// );
/// assert_eq!(parse(["--help".to_owned()]), Ok(Command::Help));
/// assert!(parse(["--bogus".to_owned()]).is_err());
/// ```
pub fn parse<I>(arguments: I) -> Result<Command, UnknownArgument>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let mut help = false;
    let mut options = RunOptions::default();
    let mut only_files = false;
    for argument in arguments {
        let argument: OsString = argument.into();
        if only_files {
            options.files.push(PathBuf::from(argument));
            continue;
        }
        match argument.to_str() {
            Some("--") => only_files = true,
            Some("-h" | "--help") => help = true,
            Some("--frame-time") => options.frame_time = true,
            _ => {
                // What is not Unicode cannot be an option, but its start is
                // what tells an option from a file: the lossy text keeps a
                // leading `-` and turns anything invalid into U+FFFD.
                let text = argument.to_string_lossy();
                if text.starts_with('-') {
                    return Err(UnknownArgument(text.into_owned()));
                }
                options.files.push(PathBuf::from(argument));
            }
        }
    }
    Ok(if help {
        Command::Help
    } else {
        Command::Run(options)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(arguments: &[&str]) -> Result<Command, UnknownArgument> {
        parse(arguments.iter().copied())
    }

    /// The options of a run the arguments ask for.
    fn run(arguments: &[&str]) -> RunOptions {
        match parse_strs(arguments) {
            Ok(Command::Run(options)) => options,
            other => panic!("{arguments:?} gave {other:?}"),
        }
    }

    /// A run of these files, with the frame-time readout on or off.
    fn run_of(frame_time: bool, files: &[&str]) -> RunOptions {
        RunOptions {
            frame_time,
            files: files.iter().map(PathBuf::from).collect(),
        }
    }

    #[test]
    fn no_arguments_open_the_workbench() {
        assert_eq!(parse_strs(&[]), Ok(Command::Run(RunOptions::default())));
    }

    #[test]
    fn the_frame_time_flag_is_an_option_of_a_run() {
        assert_eq!(run(&["--frame-time"]), run_of(true, &[]));
        assert_eq!(parse_strs(&["--frame-time", "-h"]), Ok(Command::Help));
    }

    #[test]
    fn help_wins_in_either_spelling() {
        assert_eq!(parse_strs(&["--help"]), Ok(Command::Help));
        assert_eq!(parse_strs(&["-h"]), Ok(Command::Help));
        assert_eq!(parse_strs(&["-h", "--help"]), Ok(Command::Help));
        assert!(
            parse_strs(&["--help", "--bogus"]).is_err(),
            "help does not hide an unknown argument"
        );
    }

    #[test]
    fn unknown_arguments_are_rejected_by_name() {
        let error = parse_strs(&["--demo"]).unwrap_err();
        assert_eq!(error, UnknownArgument("--demo".to_owned()));
        assert_eq!(error.to_string(), "unknown argument '--demo'");
    }

    #[test]
    fn usage_documents_every_option() {
        for option in ["--help", "-h", "--frame-time", "OCTANT_LOG", "FILE", "--"] {
            assert!(USAGE.contains(option), "{option} missing from usage");
        }
    }

    #[test]
    fn files_are_taken_in_the_order_given_with_the_options_among_them() {
        assert_eq!(run(&["a.csv"]), run_of(false, &["a.csv"]));
        assert_eq!(
            run(&["run.csv", "day.octant", "board.octrec"]),
            run_of(false, &["run.csv", "day.octant", "board.octrec"]),
            "three files of mixed kinds"
        );
        assert_eq!(
            run(&["--frame-time", "a.csv", "b.csv"]),
            run_of(true, &["a.csv", "b.csv"]),
            "the option before the files"
        );
        assert_eq!(
            run(&["a.csv", "--frame-time", "b.csv"]),
            run_of(true, &["a.csv", "b.csv"]),
            "between them"
        );
        assert_eq!(
            run(&["a.csv", "b.csv", "--frame-time"]),
            run_of(true, &["a.csv", "b.csv"]),
            "after them"
        );
    }

    #[test]
    fn after_two_dashes_everything_is_a_file() {
        assert_eq!(run(&["--", "-odd.csv"]), run_of(false, &["-odd.csv"]));
        assert_eq!(
            run(&["a.csv", "--", "--frame-time", "-h", "--"]),
            run_of(false, &["a.csv", "--frame-time", "-h", "--"]),
            "options after it are files too, and so is a second --"
        );
        assert_eq!(
            run(&["--frame-time", "--", "-odd.csv"]),
            run_of(true, &["-odd.csv"])
        );
    }

    #[test]
    fn an_unknown_flag_among_files_is_unknown() {
        assert_eq!(
            parse_strs(&["a.csv", "--bogus", "b.csv"]),
            Err(UnknownArgument("--bogus".to_owned()))
        );
        assert_eq!(
            parse_strs(&["-x"]),
            Err(UnknownArgument("-x".to_owned())),
            "a single dash is an option too"
        );
        assert_eq!(parse_strs(&["-"]), Err(UnknownArgument("-".to_owned())));
    }

    #[test]
    fn help_among_files_is_help_unless_something_is_unknown() {
        assert_eq!(parse_strs(&["a.csv", "-h", "b.csv"]), Ok(Command::Help));
        assert!(parse_strs(&["a.csv", "--help", "-x"]).is_err());
        assert_eq!(
            parse_strs(&["--", "-h"]),
            Ok(Command::Run(run_of(false, &["-h"]))),
            "after -- it is a file"
        );
    }

    #[test]
    fn a_path_that_is_not_unicode_is_a_file_and_an_option_that_is_not_is_unknown() {
        #[cfg(unix)]
        let (file, option) = {
            use std::os::unix::ffi::OsStringExt;
            (
                OsString::from_vec(vec![b'a', 0xff, b'.', b'c', b's', b'v']),
                OsString::from_vec(vec![b'-', b'-', 0xff]),
            )
        };
        #[cfg(windows)]
        let (file, option) = {
            use std::os::windows::ffi::OsStringExt;
            (
                OsString::from_wide(&[0x61, 0xD800, 0x2E, 0x63]),
                OsString::from_wide(&[0x2D, 0x2D, 0xD800]),
            )
        };
        assert_eq!(
            parse([file.clone(), OsString::from("b.csv")]),
            Ok(Command::Run(RunOptions {
                frame_time: false,
                files: vec![PathBuf::from(&file), PathBuf::from("b.csv")],
            })),
            "the path is kept exactly as given"
        );
        let error = parse([option]).unwrap_err();
        assert!(error.0.starts_with("--"), "{error}");
        assert!(
            parse([OsString::from("--"), OsString::from("-x"), file]).is_ok(),
            "after -- a path of any kind is a file"
        );
    }
}
