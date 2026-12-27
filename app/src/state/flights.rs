//! # Flights
//!
//! Which sources belong to one flight, and which two flights are compared.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/flights.rs` | State | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Flight`] | struct | the sources that listened to the devices of one flight, and what it is called |
//! | [`flights`] | fn | the flights in the sources, the earliest first |
//! | [`Side`] | enum | the first or the second of the two compared, A or B |
//! | [`Compared`] | struct | the flights the user has chosen, as a workspace keeps them |
//! | [`Sides`] | struct | which of two flights compared a source is of |
//!
//! ## Design
//!
//! **One flight, several devices.** A rocket, its spacecraft and a simulator
//! each make a recording of their own. Those that were recorded at the same
//! time are of one flight: the wall time a recording began and how long it is
//! say so, however the files are called and wherever they are. What is connected
//! now is a flight too, so that it can be compared with one that was recorded. A
//! source that was not read with a device file is of no flight. No device makes
//! two recordings at once: where one seems to, as when a simulator ran faster
//! than time does, another flight begins.
//!
//! **Names.** A flight is called by the words its files begin with, `Flight 37`
//! of `Flight 37 Rocket` and `Flight 37 Truth`. Files that Octant named, and
//! those that share no words, give it the time it began.
//!
//! **What is kept.** A flight has no number of its own. A choice is the name of
//! one of its sources, which a workspace has too.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Source`]; [`crate::recordings::utc_text`] |
//! | Used by | [`AppState`](super::AppState) (the choice), the 3D view, the map and the plots (whose a source is), the workspace file |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::source::Origin;
use super::Source;
use crate::recordings::{recording_file_name, utc_text};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// What the flight that is connected now is called.
pub(crate) const LIVE: &str = "Live";

/// The first or the second of two flights compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Side {
    /// The one the other is compared with.
    A,
    /// The other.
    B,
}

impl Side {
    /// Its letter.
    pub(crate) fn letter(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }

    /// The other of the two.
    pub(crate) fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

/// The sources of one flight.
#[derive(Clone, Debug)]
pub(crate) struct Flight<'a> {
    /// What it is called; no two flights are called the same.
    pub(crate) name: String,
    /// Its sources, in their order.
    pub(crate) sources: Vec<&'a Source>,
}

impl Flight<'_> {
    /// Whether the source called `name` is of it.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.sources.iter().any(|source| source.name == name)
    }

    /// The source it is known by in a [`Compared`].
    pub(crate) fn key(&self) -> &str {
        self.sources.first().map_or("", |source| &source.name)
    }
}

/// The flights the user has chosen, each by the name of one of its sources.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Compared {
    /// The one shown; `None` leaves it to the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) a: Option<String>,
    /// The one it is compared with, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) b: Option<String>,
}

impl Compared {
    /// Whether nothing is chosen.
    pub(crate) fn is_empty(&self) -> bool {
        self.a.is_none() && self.b.is_none()
    }

    /// Chooses the flight with the source `name` for a side. The flight that
    /// is on the other side changes places with the one that was here.
    pub(crate) fn choose(&mut self, side: Side, name: Option<String>, all: &[Flight<'_>]) {
        let of = |name: &Option<String>| {
            let name = name.as_deref()?;
            all.iter().position(|flight| flight.has(name))
        };
        let (own, other) = match side {
            Side::A => (&mut self.a, &mut self.b),
            Side::B => (&mut self.b, &mut self.a),
        };
        let before = std::mem::replace(own, name);
        if own.is_some() && of(own) == of(other) {
            *other = before;
        }
    }

    /// Lets go of the source `name`, which is about to be removed: a flight that
    /// has others is known by one of them from now on.
    pub(crate) fn forget(&mut self, name: &str, all: &[Flight<'_>]) {
        for side in [&mut self.a, &mut self.b] {
            if side.as_deref() == Some(name) {
                let flight = all.iter().find(|flight| flight.has(name));
                let others = flight.into_iter().flat_map(|flight| &flight.sources);
                let mut others = others.filter(|source| source.name != name);
                *side = others.next().map(|source| source.name.clone());
            }
        }
    }

    /// Returns the two flights among `all`: the first that is not B stands for
    /// an A that was not chosen. The other is `None` without one of them.
    pub(crate) fn find<'f, 'a>(&self, all: &'f [Flight<'a>]) -> [Option<&'f Flight<'a>>; 2] {
        let named = |name: &Option<String>| {
            let name = name.as_deref()?;
            all.iter().find(|flight| flight.has(name))
        };
        let b = named(&self.b);
        let is_b = |flight: &&Flight<'_>| b.is_some_and(|b| b.key() == flight.key());
        let rest = || {
            all.iter()
                .find(|flight| !is_b(flight))
                .filter(|_| b.is_some())
        };
        let a = named(&self.a).filter(|flight| !is_b(flight)).or_else(rest);
        [a, b.filter(|_| a.is_some())]
    }
}

/// Which of the two flights compared the sources are of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sides(Vec<(String, Side)>);

impl Sides {
    /// Those of the flights A and B: none unless there are both.
    pub(crate) fn new(both: &[Option<&Flight<'_>>; 2]) -> Self {
        let [Some(a), Some(b)] = both else {
            return Self::default();
        };
        let of = |flight: &Flight<'_>, side| -> Vec<(String, Side)> {
            let names = flight.sources.iter().map(|source| source.name.clone());
            names.map(|name| (name, side)).collect()
        };
        Self([of(a, Side::A), of(b, Side::B)].concat())
    }

    /// Which of the two the source called `name` is of, if any.
    pub(crate) fn of(&self, name: &str) -> Option<Side> {
        let found = self.0.iter().find(|(source, _)| source == name);
        found.map(|(_, side)| *side)
    }
}

/// What the file or the connection of `source` is called, without an ending.
fn label(source: &Source) -> &str {
    let stem = match &source.origin {
        Origin::File { .. } => Path::new(&source.file).file_stem(),
        Origin::Live(_) | Origin::Derived => None,
    };
    stem.and_then(|stem| stem.to_str()).unwrap_or(&source.file)
}

/// The words that all of `labels` begin with, as the first has them.
fn shared<'a>(labels: &[&'a str]) -> &'a str {
    let Some((first, others)) = labels.split_first() else {
        return "";
    };
    let same = |label: &&str| {
        let both = first.char_indices().zip(label.chars());
        let end = both.take_while(|((_, a), b)| a == b).last();
        end.map_or(0, |((at, letter), _)| at + letter.len_utf8())
    };
    let end = others.iter().map(same).min().unwrap_or(first.len());
    let is_apart = |letter: char| !letter.is_alphanumeric();
    // Only whole words: `Flight 3` of `Flight 37` and `Flight 38` is not one.
    let whole = labels.iter().all(|label| {
        let rest = label.get(end..).unwrap_or_default();
        rest.is_empty() || rest.starts_with(is_apart)
    });
    let begin = &first[..end];
    let begin = if whole {
        begin
    } else {
        begin.rfind(is_apart).map_or("", |at| &begin[..at])
    };
    begin.trim_end_matches(is_apart)
}

/// What the flight of `sources`, which began at the wall time `began`, is
/// called.
fn called(sources: &[&Source], began: i64) -> String {
    // Octant names a recording by its source and the time.
    let by_octant = |source: &&Source| {
        source.recorded.as_ref().is_some_and(|facts| {
            let name = recording_file_name(&facts.source, facts.started.div_euclid(1_000_000_000));
            Path::new(&name).file_stem().and_then(|stem| stem.to_str()) == Some(label(source))
        })
    };
    let labels: Vec<&str> = sources.iter().map(|source| label(source)).collect();
    let name = shared(&labels);
    if name.is_empty() || sources.iter().any(by_octant) {
        utc_text(began)
    } else {
        name.to_owned()
    }
}

/// Returns the flights in `sources`: first those recorded, the earliest first,
/// then the one that is connected.
pub(crate) fn flights(sources: &[Source]) -> Vec<Flight<'_>> {
    let with_device = || sources.iter().filter(|one| one.device_name().is_some());
    let mut recorded: Vec<(i64, i64, &Source)> = with_device()
        .filter_map(|source| {
            let began = source.recorded.as_ref()?.started;
            let lasts = i64::try_from(source.duration().as_nanos()).unwrap_or(i64::MAX);
            Some((began, began.saturating_add(lasts), source))
        })
        .collect();
    recorded.sort_by_key(|(began, ..)| *began);
    // Each with when it began, and its recordings with when they ended.
    let mut groups: Vec<(i64, Vec<(i64, &Source)>)> = Vec::new();
    for (began, ended, source) in recorded {
        let is_of = |group: &&mut (i64, Vec<(i64, &Source)>)| {
            let mut going = group.1.iter().filter(|one| began <= one.0).peekable();
            let any = going.peek().is_some();
            any && going.all(|one| one.1.device_name() != source.device_name())
        };
        match groups.last_mut().filter(is_of) {
            Some(group) => group.1.push((ended, source)),
            None => groups.push((began, vec![(ended, source)])),
        }
    }
    let mut found: Vec<Flight<'_>> = groups
        .into_iter()
        .map(|(began, sources)| {
            let sources: Vec<&Source> = sources.into_iter().map(|(_, source)| source).collect();
            Flight {
                name: called(&sources, began),
                sources,
            }
        })
        .collect();
    let live: Vec<&Source> = with_device().filter(|source| source.is_live()).collect();
    if !live.is_empty() {
        found.push(Flight {
            name: LIVE.to_owned(),
            sources: live,
        });
    }
    // Two of one name are told apart by their numbers.
    for index in 1..found.len() {
        let same = |flight: &Flight<'_>| flight.name == found[index].name;
        if found[..index].iter().any(same) {
            let name = &found[index].name;
            let number = (2..=found.len()).find(|number| {
                let name = format!("{name} ({number})");
                !found.iter().any(|flight| flight.name == name)
            });
            found[index].name = format!("{name} ({})", number.unwrap_or_default());
        }
    }
    found
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::source::tests::source;
    use crate::state::RecordingFacts;

    /// A recording called `file` of the device `device`, begun at `started`
    /// seconds, that is 100 s long.
    pub(crate) fn recording(file: &str, device: &str, started: i64) -> Source {
        let name = file.to_lowercase().replace([' ', '-'], "_");
        let mut source = source(&name, "time,a\n0,1\n100,2\n");
        source.file = format!("{file}.octrec");
        source.recorded = Some(RecordingFacts {
            device: Some(device.to_owned()),
            source: "udp_9001".to_owned(),
            description: String::new(),
            version: String::new(),
            started: started * 1_000_000_000,
            connections: 1,
            ended_cleanly: true,
            tail: 0,
            lost: 0,
            out_of_order: 0,
            rejected: 0,
            left_out_channels: 0,
        });
        source
    }

    /// The names of the flights in `sources`, each with those of its sources.
    fn found(sources: &[Source]) -> Vec<(String, Vec<&str>)> {
        let all = flights(sources);
        assert!(all.iter().all(|flight| !flight.sources.is_empty()));
        all.into_iter()
            .map(|flight| {
                let files = flight.sources.into_iter().map(label).collect();
                (flight.name, files)
            })
            .collect()
    }

    #[test]
    fn what_was_recorded_at_the_same_time_is_one_flight_named_by_its_files() {
        let sources = [
            recording("Flight 38 Rocket", "Rocket", 9_000),
            recording("Flight 37 Rocket", "Rocket", 1_000),
            recording("Flight 38 Truth", "Truth", 9_005),
            recording("Flight 37 Truth", "Truth", 1_001),
            source("table", "time,a\n0,1\n"),
        ];
        let (first, second) = (
            vec!["Flight 37 Rocket", "Flight 37 Truth"],
            vec!["Flight 38 Rocket", "Flight 38 Truth"],
        );
        assert_eq!(
            found(&sources),
            [
                ("Flight 37".to_owned(), first),
                ("Flight 38".to_owned(), second)
            ]
        );
    }

    #[test]
    fn a_device_that_was_recorded_twice_in_a_flight_is_of_that_flight() {
        let mut whole = recording("Flight 5 Truth", "Truth", 0);
        whole.channels = source("t", "time,a\n0,1\n500,2\n").channels;
        let sources = [
            whole,
            recording("Flight 5 Rocket", "Rocket", 10),
            recording("Flight 5 Rocket again", "Rocket", 300),
        ];
        assert_eq!(found(&sources).len(), 1);
        // One that says it was recorded while it still was: a faster clock.
        let sources = [
            recording("Flight 1 Rocket", "Rocket", 0),
            recording("Flight 1 Truth", "Truth", 0),
            recording("Flight 2 Truth", "Truth", 20),
            recording("Flight 2 Rocket", "Rocket", 21),
        ];
        let names: Vec<String> = found(&sources).into_iter().map(|one| one.0).collect();
        assert_eq!(names, ["Flight 1", "Flight 2"]);
    }

    #[test]
    fn files_without_a_name_in_common_give_the_time_the_flight_began() {
        let at = 1_795_901_405;
        let stem = |source: &str| {
            let name = recording_file_name(source, at);
            name.trim_end_matches(".octrec").to_owned()
        };
        let named = [recording(&stem("udp_9001"), "Rocket", at)];
        let time = utc_text(at * 1_000_000_000);
        assert_eq!(found(&named)[0].0, time);
        let apart = [
            recording("rocket", "Rocket", at),
            recording("truth", "Truth", at + 1),
            recording("rocket", "Rocket", at + 1_000),
            recording("rocket", "Rocket", at + 2_000),
        ];
        let all: Vec<String> = found(&apart).into_iter().map(|one| one.0).collect();
        assert_eq!(all, [time.as_str(), "rocket", "rocket (2)"]);
        assert_eq!(shared(&["Flight 37", "Flight 38"]), "Flight");
        assert_eq!(shared(&["flight_37_rocket", "flight_37"]), "flight_37");
        assert_eq!(shared(&["Vol é 1", "Vol é 2"]), "Vol é");
    }

    #[test]
    fn the_flights_change_places_and_are_known_by_what_is_left_of_them() {
        let sources = [
            recording("Flight 1 Rocket", "Rocket", 0),
            recording("Flight 1 Truth", "Truth", 0),
            recording("Flight 2 Rocket", "Rocket", 1_000),
            recording("Flight 3 Rocket", "Rocket", 2_000),
        ];
        let all = flights(&sources);
        let names = |compared: &Compared| {
            let both = compared.find(&all);
            both.map(|flight| flight.map(|flight| flight.name.clone()))
        };
        let some = |a: &str, b: &str| [Some(a.to_owned()), Some(b.to_owned())];
        let mut compared = Compared::default();
        assert_eq!(names(&compared), [None, None]);
        compared.choose(Side::B, Some("flight_1_rocket".into()), &all);
        assert_eq!(names(&compared), some("Flight 2 Rocket", "Flight 1"));
        compared.choose(Side::A, Some("flight_3_rocket".into()), &all);
        assert_eq!(names(&compared), some("Flight 3 Rocket", "Flight 1"));
        compared.choose(Side::A, Some("flight_1_truth".into()), &all);
        assert_eq!(names(&compared), some("Flight 1", "Flight 3 Rocket"));
        compared.forget("flight_1_truth", &all);
        assert_eq!(compared.a.as_deref(), Some("flight_1_rocket"));
        compared.forget("flight_3_rocket", &all);
        assert_eq!(compared.b, None);
        assert_eq!(names(&compared), [Some("Flight 1".to_owned()), None]);
        assert!(!compared.is_empty());
        compared.choose(Side::B, Some("flight_2_rocket".into()), &all);
        let sides = Sides::new(&compared.find(&all));
        assert_eq!(sides.of("flight_1_truth"), Some(Side::A));
        assert_eq!(sides.of("flight_2_rocket"), Some(Side::B));
        assert_eq!(sides.of("flight_3_rocket"), None);
        let one = Sides::new(&[Some(&all[0]), None]);
        assert_eq!(one.of("flight_1_truth"), None, "nothing is compared");
    }
}
