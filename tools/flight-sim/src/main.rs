//! # flight-sim, the program
//!
//! Flies the demo mission and sends what each flight computer says to its own
//! UDP port, so Octant sees two devices, plus the truth on a third.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/main.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use flight_sim::{Mission, Place, PERIOD_MS};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// What `--help` prints.
const HELP: &str = "flight-sim: flies the demo mission with both flight computers in the loop

  --to <host>        where to send (default 127.0.0.1): the rocket's computer to UDP port 9001,
                     the spaceplane's to 9002, the simulator's truth to 9003
  --rocket <port>    the rocket's computer is a board on this serial port, such as COM5
  --craft <port>     the spaceplane's computer is a board on this serial port
  --speed <times>    1 is real time (default); 0 is as fast as it goes
  --seconds <s>      how long to fly (default 4000; the mission ends sooner, when the spaceplane stands)
  --seed <n>         another number gives other winds and sensor errors (default 1)
  --record <folder>  also writes rocket.bin, craft.bin, truth.bin and truth.csv there";

/// The rocket computer's phases.
const ROCKET: [&str; 10] = [
    "pad", "ignition", "lift-off", "boost", "core", "staging", "upper", "settle", "released",
    "abort",
];
/// The spaceplane computer's phases.
const CRAFT: [&str; 12] = [
    "riding",
    "drift",
    "deploy",
    "surface check",
    "orbit",
    "deorbit",
    "fall",
    "entry",
    "approach",
    "flare",
    "rollout",
    "stopped",
];

/// The command line.
struct Options {
    /// Where to send.
    to: String,
    /// Times real time; 0 does not wait.
    speed: f64,
    /// How long to fly.
    seconds: f64,
    /// Which winds and errors.
    seed: u64,
    /// Where the two computers run.
    places: [Place; 2],
    /// Where to write files.
    record: Option<PathBuf>,
}

/// Reads the command line; `None` asks for help.
fn options() -> Result<Option<Options>, String> {
    let mut o = Options {
        to: "127.0.0.1".to_owned(),
        speed: 1.0,
        seconds: 4_000.0,
        seed: 1,
        places: [Place::Pc, Place::Pc],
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
            "--speed" => o.speed = value.parse().map_err(|_| wrong())?,
            "--seconds" => o.seconds = value.parse().map_err(|_| wrong())?,
            "--seed" => o.seed = value.parse().map_err(|_| wrong())?,
            "--rocket" => o.places[0] = Place::Board(value),
            "--craft" => o.places[1] = Place::Board(value),
            "--record" => o.record = Some(value.into()),
            _ => return Err(format!("unknown option {name}; see --help")),
        }
    }
    Ok(Some(o))
}

/// The files of a recording.
struct Files {
    /// The three byte streams.
    streams: [BufWriter<File>; 3],
    /// The truth as text.
    csv: BufWriter<File>,
}

impl Files {
    /// Opens them in `folder`.
    fn open(folder: &std::path::Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(folder)?;
        let file = |name: &str| File::create(folder.join(name)).map(BufWriter::new);
        let mut csv = file("truth.csv")?;
        writeln!(csv, "t_s,altitude_m,speed_m_s,q_kpa,mach,attack_deg,mass_t,thrust_kn,rocket_phase,craft_phase,throttle_pct,apogee_km,perigee_km")?;
        Ok(Self {
            streams: [file("rocket.bin")?, file("craft.bin")?, file("truth.bin")?],
            csv,
        })
    }
    /// Adds a line of the truth.
    fn line(&mut self, mission: &Mission) -> std::io::Result<()> {
        let w = &mission.world;
        let body = w.craft.unwrap_or(w.rocket);
        let [apogee, perigee, _] = Mission::orbit(&body);
        writeln!(
            self.csv,
            "{:.2},{:.1},{:.2},{:.3},{:.3},{:.3},{:.2},{:.1},{},{},{:.1},{apogee:.2},{perigee:.2}",
            w.t,
            body.altitude(),
            body.v.length(),
            if w.craft.is_some() {
                w.glider.air.pressure
            } else {
                w.dynamic_pressure
            } * 0.001,
            if w.craft.is_some() {
                w.glider.air.mach
            } else {
                w.mach
            },
            if w.craft.is_some() {
                w.glider.air.attack
            } else {
                w.attack
            },
            w.mass * 0.001,
            w.thrust * 0.001,
            mission.phase[0],
            mission.phase[1],
            mission.rocket.main[0].max(mission.rocket.upper[0]),
        )
    }
}

/// Says in one line where the flight is.
fn tell(mission: &Mission) {
    let w = &mission.world;
    let body = w.craft.unwrap_or(w.rocket);
    let [apogee, perigee, tilt] = Mission::orbit(&body);
    let name = |names: &[&'static str], k: u8| names.get(usize::from(k)).copied().unwrap_or("?");
    println!(
        "{:7.1} s  rocket {:9} craft {:13} {:7.1} km {:6.0} m/s  orbit {perigee:.0} x {apogee:.0} km at {tilt:.2} deg  fuel {:.0} / {:.0} kg",
        w.t,
        name(&ROCKET, mission.phase[0]),
        name(&CRAFT, mission.phase[1]),
        body.altitude() * 0.001,
        body.v.length(),
        w.propellant[0],
        w.propellant[1],
    );
}

/// Flies the mission.
fn run(o: &Options) -> Result<(), String> {
    let io = |error: std::io::Error| error.to_string();
    let socket = UdpSocket::bind("0.0.0.0:0").map_err(io)?;
    let mut files = o
        .record
        .as_deref()
        .map(Files::open)
        .transpose()
        .map_err(io)?;
    let mut mission = Mission::with(o.seed, &o.places)?;
    let mut phases = [u8::MAX; 2];
    let mut cuts = 0;
    let mut stands = f64::INFINITY;
    let start = Instant::now();
    while mission.world.t < o.seconds.min(stands + 20.0) {
        let due = (o.speed > 0.0).then(|| {
            let next = mission.world.t + 2.0 * f64::from(PERIOD_MS) * 0.001;
            start + Duration::from_secs_f64(next / o.speed)
        });
        let tick = mission.tick(due)?;
        let mut streams = [tick.rocket.concat(), tick.craft.concat(), Vec::new()];
        if tick.t_ms.is_multiple_of(100) {
            streams[2] = mission.truth();
            streams[2].extend(mission.left_out());
            if let Some(files) = &mut files {
                files.line(&mission).map_err(io)?;
            }
        }
        if tick.t_ms.is_multiple_of(40) {
            streams[2].extend(mission.parts());
        }
        for (k, bytes) in streams.iter().enumerate().filter(|(_, b)| !b.is_empty()) {
            if o.speed > 0.0 {
                // Nobody listening is not a failure: Octant may be opened later.
                let port = [9001, 9002, 9003][k];
                let _ = socket.send_to(bytes, (o.to.as_str(), port));
            }
            if let Some(files) = &mut files {
                files.streams[k].write_all(bytes).map_err(io)?;
            }
        }
        if phases != mission.phase {
            phases = mission.phase;
            tell(&mission);
            if usize::from(phases[1]) + 1 == CRAFT.len() {
                stands = mission.world.t;
            }
        }
        if mission.cuts.len() > cuts {
            println!(
                "          {:.1} h of coasting left out",
                mission.cuts[cuts] / 3_600.0
            );
            cuts = mission.cuts.len();
        }
        if let Some(due) = due {
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
        }
    }
    tell(&mission);
    if let (Some(t), Some([along, aside])) =
        (mission.world.glider.touchdown, mission.world.landed_on)
    {
        println!(
            "touched down {along:.0} m along the runway from its middle, {aside:.1} m aside, sinking {:.2} m/s at {:.0} m/s",
            t.sink, t.speed
        );
    }
    for (name, place, s) in [
        ("rocket", &o.places[0], mission.service()[0]),
        ("craft", &o.places[1], mission.service()[1]),
    ] {
        println!(
            "{name} computer on {place:?}: {} late answers, {} broken frames, slowest answer {:.1} ms",
            s.late,
            s.bad,
            f64::from(s.slowest_us) * 0.001,
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    match options() {
        Ok(None) => {
            println!("{HELP}");
            ExitCode::SUCCESS
        }
        Ok(Some(o)) => match run(&o) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("flight-sim: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("flight-sim: {error}");
            ExitCode::from(2)
        }
    }
}
