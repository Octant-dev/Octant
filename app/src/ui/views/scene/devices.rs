//! # The devices of a scene
//!
//! Where a 3D view takes the values from that its scene file wants: of the
//! sources read with a device the one that is meant, and what is said while
//! there is none.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/devices.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Devices`] | struct | the sources a flight has, or all there are |
//! | [`Devices::source`] | fn | the source read with a device |
//! | [`Devices::find`] | fn | the source and the channel of a value the scene wants |
//! | [`Devices::values`] | fn | all the values the scene wants at a moment |
//! | [`named`] | fn | the devices a scene names |
//! | [`waiting`], [`silent`] | fn | what is said of a device without data, and of values that never came |
//!
//! ## Design
//!
//! A flight that was chosen is read from its own sources only: a device that
//! made no recording of it is said to be missing, and another flight's never
//! stands in for it. Without a choice every source counts, and of several read
//! with one device a recording comes first in a replay and a connected one
//! otherwise.
//!
//! **Stand-ins.** A scene file may name several channels for a value, for data
//! that does not have the first. Two flights compared are read from the same one
//! where both have it, so that a difference is never one between two instruments.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`AppState`], [`Flight`]; [`super::super::moment`]; `octant_scene` ([`Wanted`], [`Sample`]) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::align::to_own;
use crate::state::flights::Flight;
use crate::state::positions::{degrees, meters};
use crate::state::source::Origin;
use crate::state::{AppState, Source};
use crate::ui::views::moment::{connected, sample};
use octant_origin::{Channel, Timestamp};
use octant_scene::{Kind, Sample, Wanted};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Most of the values that never came that are named.
const NAMED: usize = 4;

/// The sources the values are taken from.
#[derive(Clone, Debug)]
pub(super) struct Devices<'a> {
    /// They.
    sources: Vec<&'a Source>,
    /// Those of the flight it is compared with; none without one.
    others: Vec<&'a Source>,
    /// Whether recordings are replayed.
    replaying: bool,
}

/// A source, and its channels by name.
type Named<'a> = (&'a Source, BTreeMap<&'a str, &'a Channel>);

/// The sources read with some devices, each looked for once.
#[derive(Default)]
struct Known<'w, 'a>(BTreeMap<&'w str, Option<Named<'a>>>);

impl<'w, 'a> Known<'w, 'a> {
    /// The source that `way` names of those that `source` finds, and the channel.
    fn find(
        &mut self,
        way: &'w Wanted,
        source: impl FnOnce(&str) -> Option<&'a Source>,
    ) -> Option<(&'a Source, &'a Channel)> {
        let known = self.0.entry(way.device.as_str()).or_insert_with(|| {
            let source = source(&way.device)?;
            let named = source.channels.iter().map(|c| (c.id().name(), c));
            Some((source, named.collect()))
        });
        let (source, channels) = known.as_ref()?;
        Some((source, channels.get(way.channel.as_str())?))
    }
}

impl<'a> Devices<'a> {
    /// Those of `flight`, or all of `state` when there is none; `other` is the
    /// flight it is compared with, if any.
    pub(super) fn new(
        state: &'a AppState,
        flight: Option<&Flight<'a>>,
        other: Option<&Flight<'a>>,
    ) -> Self {
        let sources = flight.map_or_else(
            || state.sources().iter().collect(),
            |flight| flight.sources.clone(),
        );
        Self {
            sources,
            others: other.map_or_else(Vec::new, |other| other.sources.clone()),
            replaying: state.replaying(),
        }
    }

    /// Whether the flight it is compared with has the channel that `way` names;
    /// so it is without one.
    fn others_have(&self, way: &Wanted) -> bool {
        let same = |source: &&&Source| is_called(source, &way.device);
        let has = |source: &&Source| source.channels.iter().any(|c| c.id().name() == way.channel);
        self.others.is_empty() || self.others.iter().filter(same).any(has)
    }

    /// The source read with the device `name`. Of several, a recording comes
    /// first in a replay and a connected one otherwise; then one that has data
    /// at the moment `at`; then the first in the list.
    pub(super) fn source(&self, name: &str, at: Option<Timestamp>) -> Option<&'a Source> {
        let read_with_it = |source: &&&Source| is_called(source, name);
        let found = self
            .sources
            .iter()
            .filter(read_with_it)
            .min_by_key(|source| {
                let wanted = if self.replaying {
                    source.recorded.is_some()
                } else {
                    connected(source)
                };
                let covers = || {
                    let span = source.aligned_span();
                    at.zip(span).is_some_and(|(at, span)| span.contains(&at))
                };
                // False comes before true.
                (!wanted, !covers())
            });
        found.copied()
    }

    /// The source and the channel of the value `want` at the moment `at`.
    pub(super) fn find(
        &self,
        want: &Wanted,
        at: Option<Timestamp>,
    ) -> Option<(&'a Source, &'a Channel)> {
        self.find_with(&mut Known::default(), want, at)
    }

    /// The same, with what is `known` already.
    fn find_with<'w>(
        &self,
        known: &mut Known<'w, 'a>,
        want: &'w Wanted,
        at: Option<Timestamp>,
    ) -> Option<(&'a Source, &'a Channel)> {
        let mut own = |way| known.find(way, |name| self.source(name, at));
        if want.or.is_none() {
            return own(want);
        }
        let shared = want.ways().filter(|way| self.others_have(way));
        shared.chain(want.ways()).find_map(own)
    }

    /// The values `wanted` at the moment `at` of the views.
    pub(super) fn values(&self, wanted: &[Wanted], at: Timestamp) -> Vec<Option<Sample>> {
        let mut known = Known::default();
        wanted
            .iter()
            .map(|want| {
                let (source, channel) = self.find_with(&mut known, want, Some(at))?;
                let found = sample(channel, to_own(at, source.offset_ns))?;
                let one = match want.kind {
                    Kind::Plain => return Some(found),
                    Kind::Angle => degrees(channel.unit()),
                    Kind::Length => meters(channel.unit()),
                };
                Some(Sample {
                    now: found.now * one,
                    next: found.next * one,
                    ..found
                })
            })
            .collect()
    }
}

/// Whether `source` was read with the device `name`; a file that was read with
/// none is called as the file is, without its ending.
fn is_called(source: &Source, name: &str) -> bool {
    let of_file = || match &source.origin {
        Origin::File { .. } => Path::new(&source.file).file_stem()?.to_str(),
        Origin::Live(_) | Origin::Derived => None,
    };
    source.device_name().or_else(of_file) == Some(name)
}

/// The devices the scene names, each once, by name.
pub(super) fn named(wanted: &[Wanted]) -> BTreeSet<&str> {
    wanted.iter().map(|want| want.device.as_str()).collect()
}

/// Says which devices the picture still lacks; `None` when all are `ready`.
/// Without one, the model may stand in a wrong place, which looks like a fault.
pub(super) fn waiting(wanted: &[Wanted], ready: impl Fn(&str) -> bool) -> Option<String> {
    let missing: Vec<&str> = named(wanted)
        .into_iter()
        .filter(|name| !ready(name))
        .collect();
    (!missing.is_empty()).then(|| format!("Waiting for data from {}", missing.join(", ")))
}

/// Says which values the scene wants from `device` that are not to be `found`,
/// such as one whose name is misspelt; `None` when all are there.
pub(super) fn silent(
    wanted: &[Wanted],
    device: &str,
    found: impl Fn(&Wanted) -> bool,
) -> Option<String> {
    let mut missing: Vec<&str> = Vec::new();
    for want in wanted.iter().filter(|want| want.device == device) {
        if !missing.contains(&want.channel.as_str()) && !found(want) {
            missing.push(&want.channel);
        }
    }
    let named = missing.get(..NAMED).unwrap_or(&missing).join(", ");
    match missing.len() {
        0 => None,
        count if count > NAMED => Some(format!(
            "Nothing received for {named} and {} more",
            count - NAMED
        )),
        _ => Some(format!("Nothing received for {named}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::flights::tests::recording;
    use octant_origin::ChannelId;

    /// The value `channel` of the device `device`.
    fn want(device: &str, channel: &str) -> Wanted {
        Wanted {
            device: device.to_owned(),
            channel: channel.to_owned(),
            kind: Kind::Plain,
            or: None,
        }
    }

    /// `ms` milliseconds after the epoch.
    fn at(ms: i64) -> Timestamp {
        Timestamp::from_nanos(ms * 1_000_000)
    }

    #[test]
    fn of_two_recordings_of_a_device_the_one_with_data_then_is_shown() {
        // Each is 100 s long.
        let mut both = [
            recording("first", "Board", 0),
            recording("second", "Board", 200),
        ];
        both[1].offset_ns = 200_000_000_000;
        let seconds = |seconds: i64| Some(at(seconds * 1_000));
        let shown = |both: &[Source], name: &str, at| {
            let devices = Devices {
                sources: both.iter().collect(),
                others: Vec::new(),
                replaying: true,
            };
            devices.source(name, at).map(|source| source.name.clone())
        };
        for (second, want) in [(205, "second"), (5, "first"), (150, "first")] {
            let found = shown(&both, "Board", seconds(second));
            assert_eq!(found.as_deref(), Some(want), "{second}");
        }
        assert_eq!(shown(&both, "Other", seconds(5)), None);
        // An offset moves a recording to another moment of the views.
        both[0].offset_ns = 200_000_000_000;
        assert_eq!(
            shown(&both, "Board", seconds(205)).as_deref(),
            Some("first")
        );
        both[1].offset_ns = 0;
        assert_eq!(shown(&both, "Board", seconds(5)).as_deref(), Some("second"));
    }

    #[test]
    fn values_that_never_came_are_named() {
        let here = |want: &Wanted| ["height", "speed"].contains(&want.channel.as_str());
        let mut wanted = vec![want("A", "height"), want("B", "angle")];
        assert_eq!(
            silent(&wanted, "A", here),
            None,
            "another device's is not its own"
        );
        wanted.push(want("A", "sped"));
        let text = silent(&wanted, "A", here).unwrap();
        assert_eq!(text, "Nothing received for sped");
        wanted.extend(["p", "q", "r", "s"].map(|name| want("A", name)));
        let text = silent(&wanted, "A", here).unwrap();
        assert_eq!(text, "Nothing received for sped, p, q, r and 1 more");
    }

    /// A recording of the device `device` with these channels, each always 1.
    fn having(file: &str, device: &str, channels: &[&str]) -> Source {
        let mut source = recording(file, device, 0);
        let channel = |name: &&str| {
            let id = ChannelId::parse(&format!("{}/{name}", source.name)).unwrap();
            Channel::float(id, [(at(0), 1.0)])
        };
        source.channels = channels.iter().map(channel).collect();
        source
    }

    #[test]
    fn a_value_stands_in_for_one_that_the_data_does_not_have() {
        let old = [
            having("1 truth", "Truth", &["north"]),
            having("1 board", "Board", &["up"]),
        ];
        let new = [
            having("2 truth", "Truth", &["north", "up"]),
            having("2 board", "Board", &["up"]),
        ];
        let height = Wanted {
            or: Some(Box::new(want("Board", "up"))),
            ..want("Truth", "up")
        };
        let from = |own: &[Source], others: &[Source], want: &Wanted| {
            let devices = Devices {
                sources: own.iter().collect(),
                others: others.iter().collect(),
                replaying: true,
            };
            let found = devices.find(want, Some(at(0)));
            assert_eq!(
                devices.values(std::slice::from_ref(want), at(0))[0].is_some(),
                found.is_some()
            );
            found.map(|(source, _)| source.name.clone())
        };
        assert_eq!(from(&new, &[], &height).as_deref(), Some("2_truth"));
        assert_eq!(from(&old, &[], &height).as_deref(), Some("1_board"));
        // Compared with that one, it is read from the same instrument.
        assert_eq!(from(&new, &old, &height).as_deref(), Some("2_board"));
        assert_eq!(from(&old, &new, &height).as_deref(), Some("1_board"));
        // What the other lacks altogether is still shown.
        assert_eq!(from(&new, &old[..1], &height).as_deref(), Some("2_truth"));
        assert_eq!(from(&old, &new, &want("Truth", "up")), None);
    }

    #[test]
    fn a_file_without_a_device_is_known_by_its_name_and_its_units_are_understood() {
        use crate::state::source::tests::source;
        let text = "time_s,yaw [rad],height [ft],turns [rad]\n0,3.14159265358979,10,1\n";
        let mut run = source("run", text);
        run.file = "Yard drive.csv".to_owned();
        let devices = Devices {
            sources: vec![&run],
            others: Vec::new(),
            replaying: false,
        };
        assert!(devices.source("Yard drive", None).is_some());
        assert!(devices.source("run", None).is_none());
        let wanted = [
            (Kind::Angle, "yaw"),
            (Kind::Length, "height"),
            (Kind::Plain, "turns"),
        ];
        let wanted = wanted.map(|(kind, channel)| Wanted {
            kind,
            ..want("Yard drive", channel)
        });
        let values = devices.values(&wanted, *run.span().unwrap().end());
        let values: Vec<f64> = values.into_iter().map(|one| one.unwrap().now).collect();
        for (found, asked) in values.iter().zip([180.0, 3.048, 1.0]) {
            assert!((found - asked).abs() < 1e-6, "{values:?}");
        }
    }

    #[test]
    fn the_view_names_the_devices_it_waits_for() {
        let wanted = ["Truth", "Rocket", "Truth"].map(|device| want(device, "height"));
        let text = waiting(&wanted, |_| false).unwrap();
        assert_eq!(text, "Waiting for data from Rocket, Truth");
        let text = waiting(&wanted, |name| name == "Rocket").unwrap();
        assert_eq!(text, "Waiting for data from Truth");
        assert_eq!(waiting(&wanted, |_| true), None);
    }
}
