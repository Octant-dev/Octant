//! # Streamer arguments
//!
//! Reads the command line of `octant-sim` by hand: where to send, how fast,
//! what to make up and for how long. Nothing here touches a network or a
//! port, so every rule is tested with plain strings.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/octant-sim/src/args.rs` | Tool | Arturo de los Rios | 2026-12-08 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`parse`] | fn | the arguments (after the program name) into a [`Command`], or the one line that says what is wrong |
//! | [`Command`] | enum | what to do: show the usage, or [`Command::Run`] a stream |
//! | [`Stream`], [`Target`] | types | what to make up and where to send it |
//! | [`USAGE`] | const | the text `--help` prints |
//!
//! ## Design
//!
//! Every error is one sentence naming the argument at fault, so the binary
//! can print it as the single line it exits with. A value is checked where
//! it is read (a rate that is not a number is refused as such); the ranges
//! the core owns (rate, binary frames) are checked by the core when the
//! simulator is made, so they are stated once.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest::Profile`; `std` only |
//! | Used by | `tools/octant-sim/src/main.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::ingest::Profile;

/// The text `--help` prints.
pub(crate) const USAGE: &str = "\
octant-sim: streams made-up device lines to Octant over UDP or a serial port.

Usage:
  octant-sim udp <host:port> [options]
  octant-sim serial <port> <baud> [options]

Options:
  --rate <hz>        lines a second (default 100)
  --seed <n>         the same seed gives the same lines (default 1)
  --lines <n>        stop after n lines (default: never)
  --profile <name>   reference (default) or numbers
  --binary           the numbers profile's binary frames instead of lines
  --help             this text

The reference profile sends the lines of the reference board: its header, its
columns and a button A and button B that are held in turn, so `mode` walks
IDLE, MASKED and BUSY. Its device file is firmware/reference/reference.toml:
choose it in Octant's Connect form so that `mode` is a state, the buttons are
on/off and the latency has its limits.

Examples:
  octant-sim udp 127.0.0.1:5000
  octant-sim serial COM7 115200 --rate 200
";

/// What to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Print [`USAGE`] and stop.
    Help,
    /// Make a stream and send it.
    Run(Stream),
}

/// Where to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// A UDP address, as written (`host:port`).
    Udp(String),
    /// A serial port and its baud rate.
    Serial {
        /// The port's name.
        port: String,
        /// Bits a second.
        baud: u32,
    },
}

/// What to make up, how fast, and where to send it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stream {
    /// Where.
    pub(crate) target: Target,
    /// Lines a second.
    pub(crate) rate_hz: u32,
    /// The seed of the values.
    pub(crate) seed: u64,
    /// Lines to send; `None` for no end.
    pub(crate) lines: Option<u64>,
    /// What to make up.
    pub(crate) profile: Profile,
}

/// Reads `arguments` (without the program name).
///
/// # Errors
///
/// Returns one sentence that names what is wrong.
pub(crate) fn parse<I, S>(arguments: I) -> Result<Command, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut arguments = arguments.into_iter();
    let mut positional: Vec<String> = Vec::new();
    let mut stream = Stream {
        target: Target::Udp(String::new()),
        rate_hz: 100,
        seed: 1,
        lines: None,
        profile: Profile::Reference,
    };
    let mut binary = false;
    while let Some(argument) = arguments.next() {
        let argument = argument.as_ref();
        match argument {
            "--help" | "-h" => return Ok(Command::Help),
            "--binary" => binary = true,
            "--rate" => stream.rate_hz = number(argument, arguments.next())?,
            "--seed" => stream.seed = number(argument, arguments.next())?,
            "--lines" => stream.lines = Some(number(argument, arguments.next())?),
            "--profile" => {
                stream.profile = match arguments.next().as_ref().map(AsRef::as_ref) {
                    Some("reference") => Profile::Reference,
                    Some("numbers") => Profile::Numbers,
                    Some(other) => {
                        return Err(format!("--profile is reference or numbers, not {other}"))
                    }
                    None => return Err("--profile needs a name".to_owned()),
                };
            }
            option if option.starts_with("--") => {
                return Err(format!("{option} is not an option (see --help)"));
            }
            other => positional.push(other.to_owned()),
        }
    }
    if binary {
        if stream.profile != Profile::Numbers {
            return Err("--binary is for the numbers profile: add --profile numbers".to_owned());
        }
        stream.profile = Profile::Binary;
    }
    let mut words = positional.into_iter();
    stream.target = match (words.next().as_deref(), words.next(), words.next()) {
        (Some("udp"), Some(address), None) => Target::Udp(address),
        (Some("udp"), None, _) => return Err("udp needs an address, host:port".to_owned()),
        (Some("udp"), Some(_), Some(extra)) => {
            return Err(format!("udp takes one address, not also {extra}"))
        }
        (Some("serial"), Some(port), Some(baud)) if words.next().is_none() => Target::Serial {
            port,
            baud: baud
                .parse()
                .map_err(|_| format!("the baud rate {baud} is not a number"))?,
        },
        (Some("serial"), _, _) => return Err("serial needs a port and a baud rate".to_owned()),
        (Some(other), _, _) => return Err(format!("{other} is not udp or serial (see --help)")),
        (None, _, _) => return Err("say udp or serial (see --help)".to_owned()),
    };
    Ok(Command::Run(stream))
}

/// Reads the value of `option` as a number.
fn number<T: std::str::FromStr>(option: &str, value: Option<impl AsRef<str>>) -> Result<T, String> {
    let value = value.ok_or_else(|| format!("{option} needs a number"))?;
    value
        .as_ref()
        .parse()
        .map_err(|_| format!("{option} is a whole number, not {}", value.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(arguments: &[&str]) -> Stream {
        match parse(arguments).unwrap() {
            Command::Run(stream) => stream,
            Command::Help => panic!("help"),
        }
    }

    #[test]
    fn udp_with_only_an_address_takes_the_defaults() {
        assert_eq!(
            run(&["udp", "127.0.0.1:5000"]),
            Stream {
                target: Target::Udp("127.0.0.1:5000".to_owned()),
                rate_hz: 100,
                seed: 1,
                lines: None,
                profile: Profile::Reference,
            }
        );
    }

    #[test]
    fn serial_takes_a_port_a_baud_rate_and_options_in_any_place() {
        let stream = run(&[
            "--rate",
            "200",
            "serial",
            "COM7",
            "115200",
            "--seed",
            "9",
            "--lines",
            "500",
            "--profile",
            "numbers",
            "--binary",
        ]);
        assert_eq!(
            stream.target,
            Target::Serial {
                port: "COM7".to_owned(),
                baud: 115_200
            }
        );
        assert_eq!(
            (stream.rate_hz, stream.seed, stream.lines),
            (200, 9, Some(500))
        );
        assert_eq!(stream.profile, Profile::Binary);
    }

    #[test]
    fn help_wins_wherever_it_is() {
        assert_eq!(parse(["--help"]).unwrap(), Command::Help);
        assert_eq!(parse(["udp", "-h"]).unwrap(), Command::Help);
    }

    #[test]
    fn each_mistake_is_one_sentence_naming_it() {
        let refused = |arguments: &[&str]| parse(arguments.iter().copied()).unwrap_err();
        assert!(refused(&[]).contains("udp or serial"));
        assert!(refused(&["tcp", "x"]).contains("tcp is not udp or serial"));
        assert!(refused(&["udp"]).contains("host:port"));
        assert!(refused(&["serial", "COM1"]).contains("port and a baud"));
        assert!(refused(&["serial", "COM1", "fast"]).contains("baud rate fast"));
        assert!(refused(&["udp", "a:1", "extra"]).contains("one address"));
        assert!(refused(&["udp", "a:1", "--rate"]).contains("--rate needs"));
        assert!(refused(&["udp", "a:1", "--lines", "-3"]).contains("--lines is a whole number"));
        assert!(refused(&["udp", "a:1", "--profile", "sine"]).contains("reference or numbers"));
        assert!(refused(&["udp", "a:1", "--wat"]).contains("--wat is not an option"));
        assert!(refused(&["udp", "a:1", "--binary"]).contains("--profile numbers"));
    }

    #[test]
    fn the_usage_names_the_reference_device_file() {
        assert!(USAGE.contains("firmware/reference/reference.toml"));
    }
}
