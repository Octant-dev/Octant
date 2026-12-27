//! # A flight of its own
//!
//! The program that flies one vehicle by itself and sends what its computer
//! says to a UDP port, or writes it to a file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/solo.rs` | Flight simulator | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Flight`] | trait | a vehicle that can be flown |
//! | [`Program`], [`fly`] | struct, fn | what the program is called and where it sends, and the program |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Milliseconds between two messages.
const PERIOD_MS: u32 = 20;
/// Steps of the flight in that time, 5 ms each.
const STEPS: u32 = 4;
/// How long it goes on after it is over, ms.
const AFTER_MS: u32 = 10_000;

/// A vehicle that can be flown.
pub trait Flight {
    /// It, before the start; `seed` chooses the wind.
    fn new(seed: u64) -> Self;
    /// Flies 5 ms.
    fn step(&mut self);
    /// What its computer sends at `t_ms`.
    fn messages(&self, t_ms: u32) -> Vec<u8>;
    /// The name of the part of the flight it is in.
    fn phase(&self) -> &'static str;
    /// Whether it stands again.
    fn is_over(&self) -> bool;
    /// Its height, speed and fuel, in words.
    fn state(&self) -> String;
    /// How it landed, in words.
    fn landing(&self) -> Option<String>;
}

/// What a program is.
#[derive(Clone, Copy, Debug)]
pub struct Program {
    /// Its name, and that of the file it writes.
    pub name: &'static str,
    /// What it flies.
    pub flies: &'static str,
    /// The UDP port its device file listens to.
    pub port: u16,
}

impl Program {
    /// What `--help` prints.
    fn help(&self) -> String {
        let Self { name, flies, port } = self;
        format!(
            "{name}: flies {flies}

  --to <host>        where to send (default 127.0.0.1), to UDP port {port}
  --speed <times>    1 is real time (default); 0 is as fast as it goes, and sends nothing
  --seed <n>         another number gives other gusts (default 1)
  --record <folder>  also writes {name}.bin there"
        )
    }
}

/// The command line.
struct Options {
    /// Where to send.
    to: String,
    /// Times real time; 0 does not wait.
    speed: f64,
    /// Which gusts.
    seed: u64,
    /// Where to write the file.
    record: Option<PathBuf>,
}

/// Reads the command line; `None` asks for help.
fn options() -> Result<Option<Options>, String> {
    let mut o = Options {
        to: "127.0.0.1".to_owned(),
        speed: 1.0,
        seed: 1,
        record: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(name) = args.next() {
        if name == "--help" {
            return Ok(None);
        }
        let value = args.next().ok_or(format!("{name} needs a value"))?;
        let wrong = || format!("{name} cannot be {value}");
        match name.as_str() {
            "--to" => o.to = value,
            "--speed" => {
                let speed: f64 = value.parse().map_err(|_| wrong())?;
                if !speed.is_finite() || speed < 0.0 {
                    return Err(wrong());
                }
                o.speed = speed;
            }
            "--seed" => o.seed = value.parse().map_err(|_| wrong())?,
            "--record" => o.record = Some(value.into()),
            _ => return Err(format!("unknown option {name}; see --help")),
        }
    }
    Ok(Some(o))
}

/// Flies it.
fn run<F: Flight>(program: Program, o: &Options) -> std::io::Result<()> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    let mut file = match &o.record {
        Some(folder) => {
            std::fs::create_dir_all(folder)?;
            let path = folder.join(format!("{}.bin", program.name));
            Some(BufWriter::new(File::create(path)?))
        }
        None => None,
    };
    let mut flight = F::new(o.seed);
    let (start, mut t_ms, mut told, mut over) = (Instant::now(), 0_u32, "", None);
    while over.is_none_or(|at| t_ms < at + AFTER_MS) {
        let bytes = flight.messages(t_ms);
        if o.speed > 0.0 {
            // Nobody listening is not a failure: Octant may be opened later.
            let _ = socket.send_to(&bytes, (o.to.as_str(), program.port));
        }
        if let Some(file) = &mut file {
            file.write_all(&bytes)?;
        }
        if told != flight.phase() {
            told = flight.phase();
            let seconds = f64::from(t_ms) * 0.001;
            println!("{seconds:7.1} s  {told:12} {}", flight.state());
        }
        for _ in 0..STEPS {
            flight.step();
        }
        t_ms += PERIOD_MS;
        if flight.is_over() && over.is_none() {
            over = Some(t_ms);
        }
        if o.speed > 0.0 {
            let due = start + Duration::from_secs_f64(f64::from(t_ms) * 0.001 / o.speed);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
    }
    if let Some(landing) = flight.landing() {
        println!("{landing}");
    }
    file.map_or(Ok(()), |mut file| file.flush())
}

/// Reads the command line and flies.
#[must_use]
pub fn fly<F: Flight>(program: Program) -> ExitCode {
    let name = program.name;
    match options() {
        Ok(None) => {
            println!("{}", program.help());
            ExitCode::SUCCESS
        }
        Ok(Some(o)) => match run::<F>(program, &o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{name}: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("{name}: {error}");
            ExitCode::from(2)
        }
    }
}
