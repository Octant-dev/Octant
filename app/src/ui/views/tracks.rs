//! # Tracks
//!
//! Reads the positions in the data into [`Track`]s, a few milliseconds a
//! frame, and says where a vehicle is at a moment. Every map and every 3D view
//! shares them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/tracks.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`shared`] | fn | the tracks, which every view shares |
//! | [`Tracks::advance`] | fn | reads what is new; says whether there is more |
//! | [`Tracks::get`] | fn | the track of a position |
//! | [`place_at`] | fn | where a position is at a time |
//! | [`places_around`] | fn | the places of its samples around a time |
//! | [`altitude_text`] | fn | how high it is there, in words |
//! | [`color_of`] | fn | the color of a position |
//!
//! ## Design
//!
//! A track takes the samples that came since the last frame, so a frame costs
//! as much as a frame's data, and a file of millions of samples is read over
//! several frames. It begins again when the last sample it took is no longer
//! where it was: the data is another. What the live memory lets go of, the
//! track does too.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Track`]; [`Position`]; [`crate::ui::views::moment`] (a value as a number); [`crate::ui::views::plot::text`] |
//! | Used by | [`super::map`], [`super::scene`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::track::{Fix, Track};
use crate::state::flights::Sides;
use crate::state::positions::{Position, Scale};
use crate::state::AppState;
use crate::theme::palette::Palette;
use crate::ui::views::moment::{held, number, sample};
use crate::ui::views::plot;
use eframe::egui;
use octant_origin::{Channel, ChannelId, Timestamp};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Longest a frame reads new samples.
pub(crate) const BUDGET: Duration = Duration::from_millis(4);
/// Samples read between two looks at the clock.
const CHUNK: usize = 1_024;
/// Most samples to each side of a vehicle that its line goes by one by one.
const BESIDE: usize = 2_048;
/// How far off the track of what is placed in metres may be, degrees: 5 mm.
const NEAR: f64 = 4.5e-8;

/// A track and how far it was read.
#[derive(Debug, Default)]
struct Reading {
    /// The track.
    track: Track,
    /// The times of the first and the last latitude taken.
    taken: Option<(Timestamp, Timestamp)>,
}

/// What the value of `channel` at `index` is by its `scale`.
fn value(channel: &Channel, index: usize, scale: Scale) -> Option<f64> {
    let (value, _) = number(channel.value(index)?)?;
    Some(scale.of(value))
}

/// The altitude of `position` at its own time `at`, m; `None` when nothing says.
fn altitude_at(position: &Position<'_>, at: Timestamp) -> Option<f64> {
    let altitude = position.altitude?;
    let next = altitude.times().partition_point(|time| *time <= at);
    let height = value(altitude, next.checked_sub(1)?, position.scales()[2])?;
    height.is_finite().then_some(height)
}

/// As [`altitude_at`], but where that sample is not finite, the last finite one
/// before it.
fn altitude_held(position: &Position<'_>, at: Timestamp) -> Option<f64> {
    altitude_at(position, at).or_else(|| {
        let altitude = position.altitude?;
        let next = altitude.times().partition_point(|time| *time <= at);
        Some(position.scales()[2].of(held(altitude, next)?))
    })
}

impl Reading {
    /// Nothing read yet of `position`. What is placed in metres may move in a
    /// room, so its track is as exact as that asks for.
    fn of(position: &Position<'_>) -> Self {
        Self {
            track: position
                .metres
                .map_or_else(Track::default, |_| Track::exact(NEAR)),
            taken: None,
        }
    }

    /// Reads what is new until `end`; returns whether there is more.
    fn read(&mut self, position: &Position<'_>, end: Instant) -> bool {
        let (latitude, longitude) = (position.latitude, position.longitude);
        let (times, others) = (latitude.times(), longitude.times());
        let Some(first) = times.first().copied() else {
            *self = Self::of(position);
            return false;
        };
        let mut next = 0;
        if let Some((begun, last)) = self.taken {
            next = times.partition_point(|time| *time <= last);
            let there = next.checked_sub(1).and_then(|index| times.get(index));
            if there != Some(&last) || first < begun {
                *self = Self::of(position);
                next = 0;
            }
        }
        let [north_by, east_by, _] = position.scales();
        let mut beside = times
            .get(next)
            .map_or(0, |time| others.partition_point(|other| other <= time));
        while let Some(time) = times.get(next) {
            while others.get(beside).is_some_and(|other| other <= time) {
                beside += 1;
            }
            let east = beside
                .checked_sub(1)
                .and_then(|at| value(longitude, at, east_by));
            if let (Some(north), Some(east)) = (value(latitude, next, north_by), east) {
                // Where the altitude says nothing for once, it is as it was.
                let before = || self.track.newest().map_or(0.0, |fix| fix.altitude);
                let altitude = altitude_at(position, *time).unwrap_or_else(before);
                self.track.push(Fix {
                    time: time.as_nanos(),
                    latitude: north,
                    longitude: east,
                    altitude,
                });
            }
            self.taken = Some((self.taken.map_or(*time, |(begun, _)| begun), *time));
            next += 1;
            if next % CHUNK == 0 && Instant::now() >= end {
                break;
            }
        }
        self.track.forget_before(first.as_nanos());
        next < times.len()
    }
}

/// The tracks of the positions in the data.
#[derive(Debug, Default)]
pub(crate) struct Tracks(BTreeMap<ChannelId, Reading>);

impl Tracks {
    /// Reads for up to `budget` what is new of `positions`, and lets go of the
    /// tracks of others. Returns whether there is more to read.
    pub(crate) fn advance(&mut self, positions: &[Position<'_>], budget: Duration) -> bool {
        let end = Instant::now() + budget;
        self.0
            .retain(|id, _| positions.iter().any(|position| position.id() == id));
        let mut more = false;
        for position in positions {
            if !self.0.contains_key(position.id()) {
                self.0.insert(position.id().clone(), Reading::of(position));
            }
            if let Some(reading) = self.0.get_mut(position.id()) {
                more |= reading.read(position, end);
            }
        }
        more
    }

    /// Returns the track of the position `id`.
    pub(crate) fn get(&self, id: &ChannelId) -> Option<&Track> {
        self.0.get(id).map(|reading| &reading.track)
    }
}

/// Returns the tracks, which every view shares.
pub(crate) fn shared(context: &egui::Context) -> Arc<Mutex<Tracks>> {
    context.data_mut(|data| {
        data.get_temp_mut_or_default::<Arc<Mutex<Tracks>>>(egui::Id::new("tracks"))
            .clone()
    })
}

/// The place of the sample `index` of `position`; `None` when there is none, or it
/// is not on the Earth.
fn place_of(position: &Position<'_>, index: usize) -> Option<Fix> {
    let (latitude, longitude) = (position.latitude, position.longitude);
    let [north_by, east_by, _] = position.scales();
    let time = *latitude.times().get(index)?;
    let beside = longitude.times().partition_point(|other| *other <= time);
    let east = value(longitude, beside.checked_sub(1)?, east_by)?;
    let fix = Fix {
        time: time.as_nanos(),
        latitude: value(latitude, index, north_by)?,
        longitude: east,
        altitude: altitude_held(position, time).unwrap_or(0.0),
    };
    fix.is_on_earth().then_some(fix)
}

/// Where `position` is at its own time `at`: between two samples on the way
/// from one to the next, after the last where that was; `None` before the
/// first.
pub(crate) fn place_at(position: &Position<'_>, at: Timestamp) -> Option<Fix> {
    let next = position
        .latitude
        .times()
        .partition_point(|time| *time <= at);
    let from = place_of(position, next.checked_sub(1)?)?;
    let to = place_of(position, next).map(|to| to.beside(&from));
    let to = to.filter(|to| from.reaches(to));
    Some(to.map_or(from, |to| from.toward(&to, at.as_nanos())))
}

/// Returns the places of the samples of `position` before and after its own time
/// `at`, in the order of time, to each side while one `is_near`, and one more;
/// [`BESIDE`] at most.
pub(crate) fn places_around(
    position: &Position<'_>,
    at: Timestamp,
    is_near: impl Fn(&Fix) -> bool,
) -> Vec<Fix> {
    let times = position.latitude.times();
    let next = times.partition_point(|time| *time <= at);
    let side = |indices: &mut dyn Iterator<Item = usize>| {
        let mut places = Vec::new();
        for place in indices
            .take(BESIDE)
            .filter_map(|index| place_of(position, index))
        {
            places.push(place);
            if !is_near(&place) {
                break;
            }
        }
        places
    };
    let mut places = side(&mut (0..next).rev());
    places.reverse();
    places.extend(side(&mut (next..times.len())));
    places
}

/// Returns the color of a position on a map and in a 3D view: that of its
/// flight while two are compared, with their `sides`, else that of its latitude
/// channel.
pub(crate) fn color_of(
    position: &Position<'_>,
    (state, sides): (&AppState, &Sides),
    palette: &Palette,
) -> egui::Color32 {
    if let Some(side) = sides.of(position.id().source()) {
        return palette.flight(side);
    }
    let display = state.display(position.id());
    display.map_or(palette.text_primary, |display| palette.channel(display))
}

/// Returns the altitude of `position` at its own time `own`, as text: an em dash
/// while the sample there is not finite, though its place is held.
pub(crate) fn altitude_text(position: &Position<'_>, own: Timestamp) -> Option<String> {
    let altitude = position.altitude?;
    let value = sample(altitude, own)?;
    if altitude_at(position, own).is_none() {
        return Some(plot::text::number_with_unit(f64::NAN, altitude.unit()));
    }
    let value = value.now + (value.next - value.now) * value.part;
    let value = position.metres.map_or(value, |from| value * from.up);
    if altitude.unit() == Some("m") && value.abs() >= 10_000.0 {
        return Some(format!("{:.1} km", value / 1_000.0));
    }
    Some(plot::text::number_with_unit(value, altitude.unit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::positions::{positions, Metres};
    use crate::state::source::tests::source;
    use crate::state::Source;
    use std::fmt::Write as _;

    /// Longer than any test's reading takes.
    const AMPLE: Duration = Duration::from_secs(60);

    /// A source that goes east along the 10th parallel, over the date line, a
    /// tenth of a degree a second for `seconds` from `first` on.
    fn eastward(first: u32, seconds: u32) -> Source {
        let mut text = "time_s,lat,lon\n".to_owned();
        for second in first..first + seconds {
            let east = 179.0 + f64::from(second) / 10.0;
            let east = (east + 180.0).rem_euclid(360.0) - 180.0;
            let _ = writeln!(text, "{second},10,{east}");
        }
        source("run", &text)
    }

    /// `seconds` after the first sample of `source`.
    fn at(source: &Source, seconds: f64) -> Timestamp {
        let first = *source.span().unwrap().start();
        first.saturating_add(Duration::from_secs_f64(seconds))
    }

    #[test]
    fn a_place_between_two_samples_is_on_the_way_over_the_date_line_too() {
        let run = eastward(0, 100);
        let found = positions(std::slice::from_ref(&run));
        let east = |seconds| {
            let place = place_at(&found[0], at(&run, seconds)).unwrap();
            place.longitude.rem_euclid(360.0)
        };
        assert!((east(10.5) - 180.05).abs() < 1e-6);
        assert!((east(500.0) - 188.9).abs() < 1e-6, "held after the last");
        let before = Timestamp::from_nanos(at(&run, 0.0).as_nanos() - 1);
        assert_eq!(place_at(&found[0], before), None);
    }

    #[test]
    fn a_track_takes_what_is_new_and_begins_again_with_other_data() {
        let mut tracks = Tracks::default();
        let some = eastward(0, 50);
        let found = positions(std::slice::from_ref(&some));
        let id = found[0].id().clone();
        assert!(!tracks.advance(&found, AMPLE), "all of it is read");
        let end = |tracks: &Tracks| {
            let newest = tracks.get(&id).unwrap().newest().unwrap();
            newest.longitude
        };
        assert!((end(&tracks) - 183.9).abs() < 1e-6);
        let more = eastward(0, 80);
        tracks.advance(&positions(std::slice::from_ref(&more)), AMPLE);
        assert!((end(&tracks) - 186.9).abs() < 1e-6);
        // Another run under the same name, which begins later.
        let other = eastward(200, 10);
        tracks.advance(&positions(std::slice::from_ref(&other)), AMPLE);
        let bounds = tracks.get(&id).unwrap().bounds().unwrap();
        assert!(bounds.high[1] - bounds.low[1] < 1.0, "{bounds:?}");
        tracks.advance(&[], AMPLE);
        assert!(tracks.get(&id).is_none());
    }

    #[test]
    fn a_flight_compared_has_one_color_whatever_its_channels_have() {
        use crate::state::flights::{flights, tests::recording};
        let mut sources = [
            recording("One", "Board", 0),
            recording("Two", "Board", 9_000),
        ];
        for flight in &mut sources {
            let text = "time,latitude,longitude\n0,1,1\n1,2,2\n";
            flight.channels = source(&flight.name, text).channels;
        }
        let all = flights(&sources);
        let sides = Sides::new(&[all.first(), all.get(1)]);
        let (state, palette) = (AppState::default(), &crate::theme::palette::LIGHT);
        let colors = |sides: &Sides| -> Vec<_> {
            let found = positions(&sources);
            let color = |one| color_of(one, (&state, sides), palette);
            found.iter().map(color).collect()
        };
        assert_eq!(colors(&sides), palette.flights);
        assert_eq!(colors(&Sides::default()), [palette.text_primary; 2]);
    }

    #[test]
    fn a_track_has_the_altitude_in_meters() {
        let text = "time_s,lat,lon,alt [ft]\n0,10,20,0\n1,10,20.001,100\n2,10,20.002,300\n";
        let run = source("run", text);
        let found = positions(std::slice::from_ref(&run));
        let mut tracks = Tracks::default();
        tracks.advance(&found, AMPLE);
        let last = *tracks.get(found[0].id()).unwrap().newest().unwrap();
        assert!((last.altitude - 91.44).abs() < 1e-9, "{last:?}");
        let half = place_at(&found[0], at(&run, 1.5)).unwrap();
        assert!((half.altitude - 60.96).abs() < 1e-9, "{half:?}");
    }

    #[test]
    fn a_place_in_metres_is_that_far_from_where_they_begin() {
        // Down, in centimeters, and a way of 20 cm that no map would show.
        let text = "time_s,x,y,z [cm]\n0,0,0,-100\n1,0.1,0.1,-200\n2,0.2,0,-300\n";
        let run = source("rover", text);
        let of = |name: &str| run.channels.iter().find(|c| c.id().name() == name);
        let metres = Metres {
            place: [47.0, 2.0],
            metre: [1e-5, 2e-5],
            up: -1.0,
        };
        let [x, y, z] = ["x", "y", "z"].map(|name| of(name).unwrap());
        let found = [Position::in_metres(&run, [x, y], Some(z), metres, None)];
        assert_eq!(found[0].name, "rover");
        let half = place_at(&found[0], at(&run, 0.5)).unwrap();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-10;
        assert!(near(half.latitude, 47.000_000_5), "{half:?}");
        assert!(near(half.longitude, 2.000_001), "{half:?}");
        assert!((half.altitude - 1.5).abs() < 1e-9, "{half:?}");
        let text = altitude_text(&found[0], at(&run, 1.0)).unwrap();
        assert!(text.starts_with("200"), "{text}");
        let mut tracks = Tracks::default();
        tracks.advance(&found, AMPLE);
        let track = tracks.get(x.id()).unwrap();
        let bounds = track.bounds().unwrap();
        assert!(near(bounds.high[1], 2.000_002), "{bounds:?}");
    }

    #[test]
    fn a_place_whose_altitude_says_nothing_for_once_stays_as_high() {
        let text = "time_s,lat,lon,alt [m]\n0,10,20,100\n1,10,20.001,NaN\n2,10,20.002,300\n";
        let run = source("run", text);
        let found = positions(std::slice::from_ref(&run));
        let height = |seconds| place_at(&found[0], at(&run, seconds)).unwrap().altitude;
        assert!((height(1.0) - 100.0).abs() < 1e-9, "{}", height(1.0));
        assert!((height(0.5) - 100.0).abs() < 1e-9, "{}", height(0.5));
        let words = |seconds| altitude_text(&found[0], at(&run, seconds)).unwrap();
        assert_eq!(words(0.0), "100.00 m");
        assert!(words(1.0).starts_with('\u{2014}'), "{}", words(1.0));
    }

    #[test]
    fn a_long_file_is_read_over_several_frames() {
        let run = eastward(0, 5_000);
        let found = positions(std::slice::from_ref(&run));
        let mut tracks = Tracks::default();
        let mut frames = 1;
        while tracks.advance(&found, Duration::ZERO) {
            frames += 1;
        }
        assert_eq!(frames, 5, "1 024 samples each");
        let newest = tracks.get(found[0].id()).unwrap().newest().unwrap().time;
        assert_eq!(newest, found[0].latitude.times().last().unwrap().as_nanos());
    }
}
