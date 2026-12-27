//! # Positions
//!
//! Finds the positions in the data: channels named latitude and longitude
//! that belong together, and the altitude beside them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/positions.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Position`] | struct | a latitude and a longitude channel, with a name |
//! | [`Position::id`] | fn | what it is known by: its latitude channel |
//! | [`Position::has`] | fn | whether a channel says something of the vehicle that is there |
//! | [`Position::alerts`] | fn | the alerts of the vehicle that is there |
//! | [`degrees`], [`meters`] | fn | how much one of a unit is |
//! | [`positions`] | fn | every position in the sources, in their order |
//!
//! ## Design
//!
//! A channel's name is taken apart into words: at every character that is not
//! a letter or a digit, and where a capital follows a small letter. One of the
//! words says what it is (`latitude`, `lat`, ...), words for a unit are left
//! out, and the rest says whose it is: `gps.lat_deg` and `gps.lon_deg` belong
//! together, `rocket_lat` and `craft_lon` do not. So a file or a device needs
//! no setting to be shown on the map.
//!
//! What a channel says is of the vehicle its name has the words of:
//! `rocket_tank_pressure` is of the rocket. One that names none of the vehicles
//! of its source is of each of them, and so is all in a source with one.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Source`]; [`Alerts`]; `octant_origin` |
//! | Used by | [`crate::ui::views::map`], [`crate::ui::views::scene`], [`crate::ui::views::tracks`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::alerts::{Alert, Alerts, Cause};
use super::source::Origin;
use super::Source;
use octant_origin::{Channel, ChannelId};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The words for a latitude.
const LATITUDE: &[&str] = &["latitude", "lat"];
/// The words for a longitude.
const LONGITUDE: &[&str] = &["longitude", "lon", "lng", "long"];
/// The words for an altitude.
const ALTITUDE: &[&str] = &["altitude", "alt", "height", "elevation"];
/// The words for a unit, which say nothing about whose a channel is.
const UNITS: &[&str] = &[
    "deg", "degree", "degrees", "rad", "radians", "m", "meters", "metres", "km", "ft", "feet",
];

/// A latitude and a longitude that belong together.
#[derive(Clone, Debug)]
pub(crate) struct Position<'a> {
    /// What it is called: the words its labels share, else its source. Two of
    /// one name have their sources in theirs.
    pub(crate) name: String,
    /// The same without the source.
    pub(crate) own_name: String,
    /// The source it is in.
    pub(crate) source: &'a Source,
    /// The latitude.
    pub(crate) latitude: &'a Channel,
    /// The longitude.
    pub(crate) longitude: &'a Channel,
    /// The altitude, if there is one.
    pub(crate) altitude: Option<&'a Channel>,
    /// Where its metres begin, when the two are not a latitude and a longitude
    /// but how far north and east of a point it is.
    pub(crate) metres: Option<Metres>,
    /// The words that say whose it is, none when the names do not.
    whose: String,
}

/// The point that a place in metres is from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Metres {
    /// Its latitude and longitude, degrees.
    pub(crate) place: [f64; 2],
    /// Degrees of latitude for a metre north, and of longitude for one east.
    pub(crate) metre: [f64; 2],
    /// 1 where the altitude counts up, -1 where it counts down.
    pub(crate) up: f64,
}

/// How a number is turned into a part of a place: `add` and so many times `one`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scale {
    /// What a number of 0 is.
    add: f64,
    /// What each 1 adds.
    one: f64,
}

impl Scale {
    /// What `number` is.
    pub(crate) fn of(self, number: f64) -> f64 {
        self.add + number * self.one
    }
}

impl<'a> Position<'a> {
    /// Returns the place in `metres` of something in `source`, whose channels say
    /// how far north and east it is, and how high. It is called `name`, else as
    /// its source.
    pub(crate) fn in_metres(
        source: &'a Source,
        [north, east]: [&'a Channel; 2],
        altitude: Option<&'a Channel>,
        metres: Metres,
        name: Option<&str>,
    ) -> Self {
        let name = name.map_or_else(|| called(source), str::to_owned);
        Self {
            own_name: name.clone(),
            name,
            source,
            latitude: north,
            longitude: east,
            altitude,
            metres: Some(metres),
            whose: String::new(),
        }
    }

    /// Returns how its three channels say the latitude and the longitude in
    /// degrees and the altitude in meters.
    pub(crate) fn scales(&self) -> [Scale; 3] {
        let [north, east] = [self.latitude, self.longitude].map(Channel::unit);
        let up = meters(self.altitude.and_then(Channel::unit));
        let scale = |add, one| Scale { add, one };
        match self.metres {
            None => [
                scale(0.0, degrees(north)),
                scale(0.0, degrees(east)),
                scale(0.0, up),
            ],
            Some(from) => [
                scale(from.place[0], from.metre[0] * meters(north)),
                scale(from.place[1], from.metre[1] * meters(east)),
                scale(0.0, from.up * up),
            ],
        }
    }
}

impl Position<'_> {
    /// What it is known by: its latitude channel.
    pub(crate) fn id(&self) -> &ChannelId {
        self.latitude.id()
    }

    /// Whether `channel` says something of the vehicle that is here, `all`
    /// being every position.
    pub(crate) fn has(&self, channel: &ChannelId, all: &[Self]) -> bool {
        let source = self.id().source();
        if channel.source() != source {
            return false;
        }
        let mut beside = all.iter().filter(|one| one.id().source() == source);
        if beside.clone().nth(1).is_none() {
            return true;
        }
        let name = format!(" {} ", words(channel.name()).join(" "));
        let named =
            |one: &Self| !one.whose.is_empty() && name.contains(&format!(" {} ", one.whose));
        named(self) || !beside.any(named)
    }

    /// Returns the `alerts` of the vehicle that is here, `all` being every
    /// position.
    pub(crate) fn alerts<'a>(&self, all: &[Self], alerts: &'a Alerts) -> Vec<Alert<'a>> {
        let mut last: Option<(&ChannelId, bool)> = None;
        let mut is_its = |channel: &'a ChannelId| match last {
            Some((asked, its)) if asked == channel => its,
            _ => last.insert((channel, self.has(channel, all))).1,
        };
        let alerts = alerts.of_source(self.id().source());
        let of_it = alerts.filter(|alert| match alert.cause {
            Cause::Limits(channel, _) => is_its(channel),
            Cause::Silence(_, quiet) => {
                quiet.channels.is_empty() || quiet.channels.iter().any(&mut is_its)
            }
        });
        of_it.collect()
    }
}

/// How many degrees one of the unit `unit` is: a number without a unit, or
/// with one that is not known here, is in degrees.
pub(crate) fn degrees(unit: Option<&str>) -> f64 {
    let unit = unit.unwrap_or_default().to_ascii_lowercase();
    match unit.as_str() {
        "rad" | "radian" | "radians" => 1.0_f64.to_degrees(),
        // As a receiver sends it, in whole numbers.
        "dege7" | "1e-7 deg" => 1e-7,
        _ => 1.0,
    }
}

/// How many meters one of the unit `unit` is: a number without a unit, or with
/// one that is not known here, is in meters.
pub(crate) fn meters(unit: Option<&str>) -> f64 {
    let unit = unit.unwrap_or_default().to_ascii_lowercase();
    match unit.as_str() {
        "km" | "kilometers" | "kilometres" => 1_000.0,
        "ft" | "feet" | "foot" => 0.3048,
        // As a receiver sends it, in whole numbers.
        "mm" => 0.001,
        "cm" => 0.01,
        _ => 1.0,
    }
}

/// Takes `name` apart into its words, in small letters.
fn words(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut small = false;
    for letter in name.chars() {
        if !letter.is_alphanumeric() || (letter.is_uppercase() && small) {
            words.push(String::new());
        }
        if letter.is_alphanumeric() {
            if let Some(word) = words.last_mut() {
                word.extend(letter.to_lowercase());
            }
        }
        small = letter.is_lowercase() || letter.is_numeric();
    }
    words.retain(|word| !word.is_empty());
    words
}

/// Whether `name` has two letters in a row that every word for a latitude, a
/// longitude or an altitude begins with. Few names have, and this is asked of
/// every channel in every frame.
fn hints(name: &str) -> bool {
    let mut last = 0;
    name.bytes().any(|letter| {
        let before = std::mem::replace(&mut last, letter | 0x20);
        match last {
            b'a' | b'o' | b'n' => before == b'l',
            b'l' => before == b'a' || before == b'e',
            b'e' => before == b'h',
            _ => false,
        }
    })
}

/// Which of latitude, longitude and altitude `name` says, as 0, 1 or 2, and
/// the rest of its words; `None` when it says none, or more than one.
fn read(name: &str) -> Option<(usize, String)> {
    if !hints(name) {
        return None;
    }
    let mut words = words(name);
    let kind_of = |word: &str| {
        [LATITUDE, LONGITUDE, ALTITUDE]
            .iter()
            .position(|kind| kind.contains(&word))
    };
    let mut kinds = words.iter().filter_map(|word| kind_of(word));
    let (kind, None) = (kinds.next()?, kinds.next()) else {
        return None;
    };
    words.retain(|word| kind_of(word).is_none() && !UNITS.contains(&word.as_str()));
    Some((kind, words.join(" ")))
}

/// What the label of a latitude says besides that: `Rocket` of `Rocket,
/// latitude`, and nothing of `Latitude`.
fn owner(label: &str) -> String {
    let parts = label.split(|c: char| c.is_whitespace() || "_./".contains(c));
    let kept: Vec<&str> = parts
        .filter(|part| {
            let bare = part.trim_matches(|c: char| !c.is_alphanumeric());
            let bare = bare.to_ascii_lowercase();
            !LATITUDE.contains(&bare.as_str()) && !UNITS.contains(&bare.as_str())
        })
        .collect();
    let joined = kept.join(" ");
    joined
        .trim_matches(|c: char| !c.is_alphanumeric() && !"()".contains(c))
        .to_owned()
}

/// What a position without a name of its own is called: the device its source
/// was read with, else the file without its ending, else the connection.
fn called(source: &Source) -> String {
    let stem = || match &source.origin {
        Origin::File { .. } => Path::new(&source.file).file_stem()?.to_str(),
        Origin::Live(_) | Origin::Derived => None,
    };
    let name = source.device_name().or_else(stem);
    name.unwrap_or(&source.file).to_owned()
}

/// Returns the positions in `sources`, in their order. Two of the same name
/// are told apart by their sources.
pub(crate) fn positions(sources: &[Source]) -> Vec<Position<'_>> {
    let mut found = Vec::new();
    for source in sources {
        let mut groups: BTreeMap<String, [Option<&Channel>; 3]> = BTreeMap::new();
        let mut order = Vec::new();
        for channel in &source.channels {
            // An id is in small letters: the words of `gpsLat` are in its label.
            let named = read(channel.id().name()).or_else(|| read(channel.label()));
            let Some((kind, whose)) = named.filter(|_| channel.is_numeric()) else {
                continue;
            };
            if kind == 0 {
                order.push(whose.clone());
            }
            groups.entry(whose).or_default()[kind].get_or_insert(channel);
        }
        for whose in order {
            // Taken out, so that a second latitude of the same words is left.
            let group = groups.remove(&whose);
            if let Some([Some(latitude), Some(longitude), altitude]) = group {
                let name = Some(owner(latitude.label())).filter(|name| !name.is_empty());
                let name = name.unwrap_or_else(|| called(source));
                found.push(Position {
                    own_name: name.clone(),
                    name,
                    source,
                    latitude,
                    longitude,
                    altitude,
                    metres: None,
                    whose,
                });
            }
        }
    }
    let mut once = BTreeSet::new();
    let twice: BTreeSet<String> = found
        .iter()
        .filter(|position: &&Position<'_>| !once.insert(position.name.clone()))
        .map(|position| position.name.clone())
        .collect();
    for position in &mut found {
        if twice.contains(&position.name) && position.name != position.source.file {
            position.name = format!("{} ({})", position.name, position.source.file);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::source::tests::source;

    /// The names of the positions in a source with these columns, each with
    /// the columns it is made of.
    fn found(columns: &str) -> Vec<(String, Vec<String>)> {
        let count = columns.split(',').count();
        let row = vec!["1"; count].join(",");
        let one = source("run", &format!("time,{columns}\n0,{row}\n1,{row}\n"));
        positions(std::slice::from_ref(&one))
            .into_iter()
            .map(|position| {
                let parts = [
                    Some(position.latitude),
                    Some(position.longitude),
                    position.altitude,
                ];
                let names = parts
                    .into_iter()
                    .flatten()
                    .map(|c| c.id().name().to_owned());
                (position.name, names.collect())
            })
            .collect()
    }

    #[test]
    fn a_channel_is_of_the_vehicle_its_name_says_or_of_all() {
        let columns = "rocket_lat,rocket_lon,craft_lat,craft_lon,rocket_tank,bus,rocketry";
        let row = "1,1,1,1,1,1,1";
        let text = format!("time,{columns}\n0,{row}\n1,{row}\n");
        let sources = [
            source("run", &text),
            source("other", "time,lat,lon\n0,1,1\n1,1,1\n"),
        ];
        let all = positions(&sources);
        let of = |channel: &str| -> Vec<bool> {
            let id = ChannelId::parse(channel).unwrap();
            all.iter().map(|one| one.has(&id, &all)).collect()
        };
        assert_eq!(all.len(), 3);
        assert_eq!(of("run/rocket_tank"), [true, false, false]);
        assert_eq!(of("run/bus"), [true, true, false], "names neither");
        assert_eq!(of("run/rocketry"), [true, true, false], "another word");
        assert_eq!(of("other/anything"), [false, false, true]);
    }

    #[test]
    fn channels_that_belong_together_are_a_position() {
        let one = found("latitude,longitude,altitude,speed");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].1, ["latitude", "longitude", "altitude"]);
        let two = found("rocket_lat,craft_lat,rocket_lon,craft_lon,craft_alt");
        assert_eq!(
            two[0],
            (
                "rocket".to_owned(),
                vec!["rocket_lat".to_owned(), "rocket_lon".to_owned()]
            )
        );
        assert_eq!(two[1].1, ["craft_lat", "craft_lon", "craft_alt"]);
        for names in [
            "gps.lat_deg,gps.lon_deg",
            "gpsLat,gpsLng",
            "GPS_LATITUDE,GPS_LONGITUDE",
        ] {
            assert_eq!(found(names).len(), 1, "{names}");
        }
    }

    #[test]
    fn channels_that_do_not_are_none() {
        for names in [
            "latitude,altitude",
            "rocket_lat,craft_lon",
            "flat,lone",
            "lateral,long_term",
            "platform,along,salt",
        ] {
            assert_eq!(found(names), [], "{names}");
        }
    }

    #[test]
    fn a_name_is_what_the_label_says_besides_latitude() {
        for (label, name) in [
            ("Rocket, latitude", "Rocket"),
            ("Dream Chaser, latitude", "Dream Chaser"),
            ("UAV-1 latitude", "UAV-1"),
            ("Latitude", ""),
            ("Latitude (GPS)", "(GPS)"),
            ("rocket_lat_deg", "rocket"),
        ] {
            assert_eq!(owner(label), name, "{label}");
        }
    }

    #[test]
    fn a_position_without_a_name_has_that_of_its_file() {
        let (name, _) = &found("latitude,longitude")[0];
        assert_eq!(name, "run");
    }

    #[test]
    fn two_of_a_name_are_told_apart_by_their_sources() {
        let text = "time,uav_lat,uav_lon\n0,1,1\n1,2,2\n";
        let both = [source("first", text), source("second", text)];
        let names: Vec<String> = positions(&both).into_iter().map(|p| p.name).collect();
        assert_eq!(names[0], format!("uav ({})", both[0].file));
        assert_ne!(names[0], names[1]);
        assert!(positions(&both).iter().all(|p| p.own_name == "uav"));
    }

    #[test]
    fn a_position_in_radians_is_read_in_degrees() {
        assert!((degrees(Some("rad")) * std::f64::consts::PI - 180.0).abs() < 1e-9);
        assert!((degrees(Some("degE7")) * 285_000_000.0 - 28.5).abs() < 1e-9);
        assert!((degrees(Some("deg")) - 1.0).abs() < 1e-12);
        assert!((degrees(None) - 1.0).abs() < 1e-12);
    }
}
