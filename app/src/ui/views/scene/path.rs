//! # Path Flown
//!
//! The way each vehicle of a scene has flown, with the color of the wall along
//! it at each moment, made for the 3D view to draw.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/path.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Ink`] | enum | what the wall's color says |
//! | [`Watches`] | struct | when values were on, read once |
//! | [`Craft`], [`crafts`] | struct, fn | a vehicle that has flown, and what is told of its way |
//! | [`alert_at`] | fn | the alert of a vehicle at a moment |
//! | [`edge`] | fn | the color along the top of the first of two flights' walls |
//! | [`Drawn::flight`] | fn | the wall along the ways, made anew only when something of it changed |
//! | [`Flight`] | struct | the wall, and how far apart its upright lines are |
//!
//! ## Design
//!
//! **One time.** A vehicle's place, its engines and its alerts may come from
//! different devices, each with a time of its own. All are brought to the
//! views' time here, so the wall is red where the plots say the limit was
//! passed.
//!
//! **Whose an alert is.** A vehicle's alerts are those of its position (see
//! [`Position::alerts`]), and those of the device its attitude comes from: that
//! is the computer on board, unless another vehicle's attitude comes from there
//! too.
//!
//! **Two flights.** The wall is that of the first, its top in the flight's color.
//! The second is a line of its own color, but for the places where a limit was
//! passed. A flight that was recorded is shown to its end while the other is
//! live, dim from the moment shown on.
//!
//! **Through the vehicle.** The tracks are thinned to about 30 cm, which shows
//! from beside a vehicle: the line would drift about it as it flies. There the
//! wall goes by the samples themselves, as far as an eye sees the difference.
//!
//! **Little work.** The tracks are thinned for where the camera is, so what is
//! far away takes few places. The wall is made anew when a place was added, a
//! color changed or the camera moved; otherwise the last one is handed on, and
//! the scene draws no new picture for it.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Position`], [`Tracks`]; [`AppState`] (sources, alerts); `octant_scene` ([`Flown`]); `octant_origin` ([`LimitWatch`]) |
//! | Used by | [`super`], [`super::marks`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::scene_host::Contents;
use crate::state::alerts::{Alert, Cause};
use crate::state::align::{to_own, to_view};
use crate::state::flights::Side;
use crate::state::positions::{Metres, Position};
use crate::state::{AppState, Source};
use crate::theme::palette::DARK;
use crate::ui::views::plot::alert_marks;
use crate::ui::views::track::{is_finer_from, with_places, Exact, Fix, Seen};
use crate::ui::views::tracks::{place_at, places_around, Tracks};
use eframe::egui;
use octant_origin::watch::{Excursion, LimitWatch};
use octant_origin::{Channel, ChannelId, LimitLevel, Limits, Timestamp};
use octant_scene::{Flown, Line, Look, Relief, Sight, Spot};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// How much of its full value an engine's has to be for it to burn.
const BURNS: f64 = 0.01;
/// How long an engine has to be off before the wall says so.
const SETTLE: Duration = Duration::from_millis(200);
/// Most samples of a value read in a frame.
const READ: usize = 1 << 17;
/// An alert is seen on the wall for at least this part of the flight.
const LEAST: i64 = 400;
/// How exact the first picture is, before it is known where the camera is,
/// degrees.
const FIRST: f64 = 1e-3;
/// Seconds between two upright lines.
const EVERY: [f32; 6] = [1.0, 10.0, 60.0, 600.0, 3_600.0, 36_000.0];
/// Most upright lines on a wall.
const LINES: f32 = 60.0;
/// Most changes of a vehicle's phase that are marked.
const PHASES: usize = 24;

/// What the wall's color says of a moment. The greater one is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Ink {
    /// The vehicle was there; it has no engine that the scene knows.
    Path,
    /// The engines were off.
    Coasting,
    /// An engine was on.
    Burning,
    /// A value was outside its warning limits, or a device silent.
    Warning,
    /// A value was outside its alarm limits.
    Alarm,
}

impl Ink {
    /// All of them.
    pub(crate) const ALL: [Self; 5] = [
        Self::Path,
        Self::Coasting,
        Self::Burning,
        Self::Warning,
        Self::Alarm,
    ];

    /// What it says, in words.
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Path => "Path",
            Self::Coasting => "Coasting",
            Self::Burning => "Engines on",
            Self::Warning => "Warning",
            Self::Alarm => "Alarm",
        }
    }

    /// Its color: that of the dark theme in every theme, for the picture it
    /// goes over is the same.
    pub(crate) fn color(self) -> egui::Color32 {
        match self {
            Self::Path => DARK.text_secondary,
            Self::Coasting => egui::Color32::from_rgb(150, 156, 168),
            Self::Burning => egui::Color32::from_rgb(88, 196, 120),
            Self::Warning => DARK.limit_warning,
            Self::Alarm => DARK.limit_alarm,
        }
    }

    /// That of an alert.
    fn of(level: LimitLevel) -> Self {
        match level {
            LimitLevel::Alarm => Self::Alarm,
            LimitLevel::Warning | LimitLevel::Normal => Self::Warning,
        }
    }
}

/// A stretch of time, nanoseconds.
type Stretch = (i64, i64);

/// When a number was above a bound, read once and then only what is new.
#[derive(Clone, Debug)]
struct Watch {
    /// Reads it.
    reader: LimitWatch,
    /// The stretches that are over.
    over: Vec<Excursion>,
    /// The times of the first and the last sample there were.
    taken: Option<(Timestamp, Timestamp)>,
}

impl Watch {
    /// Nothing read yet; it is on above `bound`.
    fn new(bound: f64) -> Self {
        let bound = Limits::new(None, Some(bound)).ok();
        Self {
            reader: LimitWatch::new(bound, None, SETTLE),
            over: Vec::new(),
            taken: None,
        }
    }

    /// Reads what is new of `channel`, from the start when its data is another.
    /// Returns whether there is more.
    fn read(&mut self, channel: &Channel, bound: f64) -> bool {
        let times = channel.times();
        let (Some(first), Some(last)) = (times.first(), times.last()) else {
            *self = Self::new(bound);
            return false;
        };
        if let Some((begun, end)) = self.taken {
            let past = times.partition_point(|time| *time <= end);
            let there = past.checked_sub(1).and_then(|index| times.get(index));
            if there != Some(&end) || *first < begun {
                *self = Self::new(bound);
            }
        }
        self.taken = Some((*first, *last));
        let more = self.reader.read(channel, READ, &mut self.over);
        let gone = self.over.partition_point(|one| one.until < *first);
        self.over.drain(..gone);
        more
    }
}

/// When the values that say that engines burn were on.
#[derive(Debug, Default)]
pub(crate) struct Watches {
    /// Those of numbers, by the channel and the bits of the bound.
    watches: BTreeMap<(ChannelId, u64), Watch>,
    /// Whether there is more to read than a frame had time for.
    pub(crate) more: bool,
}

impl Watches {
    /// Returns when `channel` was above `bound`, in its own time: an on/off
    /// value or a state when it was not 0. One that still is goes on without
    /// end, as its last value is held.
    fn on(&mut self, channel: &Channel, bound: f64) -> Vec<Stretch> {
        let changes = channel.transitions();
        if !changes.is_empty() {
            let ends = changes.iter().skip(1).map(|next| next.at.as_nanos());
            return changes
                .iter()
                .zip(ends.chain(std::iter::once(i64::MAX)))
                .filter(|(change, _)| change.code != 0)
                .map(|(change, end)| (change.at.as_nanos(), end))
                .collect();
        }
        let key = (channel.id().clone(), bound.to_bits());
        let watch = self.watches.entry(key).or_insert_with(|| Watch::new(bound));
        self.more |= watch.read(channel, bound);
        let last = channel.times().last();
        let all = watch.over.iter().chain(watch.reader.open());
        let until = |one: &Excursion| {
            let on = !one.over && Some(&one.until) == last;
            if on {
                i64::MAX
            } else {
                one.until.as_nanos()
            }
        };
        all.map(|one| (one.from.as_nanos(), until(one))).collect()
    }
}

/// A change of a vehicle's phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Phase<'a> {
    /// When it began, in the views' time.
    pub(crate) at: Timestamp,
    /// How long it lasted, or has so far, nanoseconds.
    pub(crate) lasts: i64,
    /// What it is called.
    pub(crate) name: &'a str,
}

/// A vehicle that has flown, and what is told of its way.
pub(crate) struct Craft<'a> {
    /// Its place among the scene's vehicles.
    pub(crate) number: usize,
    /// Which of two flights compared it is of; `None` with one.
    pub(crate) side: Option<Side>,
    /// Where it was.
    pub(crate) position: &'a Position<'a>,
    /// How far its place is above the ground at an altitude of 0, m.
    pub(crate) ground: f64,
    /// Since when it is on its own, in the position's own time, nanoseconds.
    pub(crate) since: i64,
    /// From when on, in the views' time, the wall has which color; the first
    /// from the beginning on.
    pub(crate) steps: Vec<(i64, Ink)>,
    /// The changes of its phase.
    pub(crate) phases: Vec<Phase<'a>>,
    /// Its alerts.
    pub(crate) alerts: Vec<Alert<'a>>,
    /// How long an alert is on the wall at least, nanoseconds.
    pub(crate) least: i64,
}

impl Craft<'_> {
    /// Its place at the moment `at` of the views, as it is drawn then.
    fn place(&self, at: Timestamp) -> Option<Fix> {
        place_at(self.position, to_own(at, self.position.source.offset_ns))
    }

    /// The same, while it is on its own.
    pub(crate) fn there(&self, at: Timestamp) -> Option<Fix> {
        let own = to_own(at, self.position.source.offset_ns);
        self.place(at).filter(|_| own.as_nanos() >= self.since)
    }

    /// Whether what it does is still coming in.
    fn is_live(&self) -> bool {
        self.position.source.is_live()
    }
}

/// Returns from when on which of `stretches` is shown, the greatest where there
/// are several, and `rest` where there is none.
fn steps(stretches: &[(Ink, Stretch)], rest: Ink) -> Vec<(i64, Ink)> {
    let mut ends: Vec<(i64, Ink, bool)> = stretches
        .iter()
        .flat_map(|&(ink, (from, until))| [(from, ink, true), (until, ink, false)])
        .collect();
    ends.sort_unstable_by_key(|(time, _, _)| *time);
    let mut open = [0_usize; Ink::ALL.len()];
    let mut steps = vec![(i64::MIN, rest)];
    for (index, &(time, ink, begins)) in ends.iter().enumerate() {
        let open_now = &mut open[ink as usize];
        // At one time those that begin may come after those that end.
        *open_now = if begins {
            open_now.wrapping_add(1)
        } else {
            open_now.wrapping_sub(1)
        };
        if ends.get(index + 1).is_some_and(|next| next.0 == time) {
            continue;
        }
        let shown = Ink::ALL.into_iter().rev();
        let shown = shown.into_iter().find(|ink| open[*ink as usize] > 0);
        let shown = shown.unwrap_or(rest);
        if steps.last().is_some_and(|(_, last)| *last != shown) {
            steps.push((time, shown));
        }
    }
    steps
}

/// Returns the changes of the state `channel`, whose source has this offset,
/// after `since` of its own times: of too many, those that lasted longest.
fn phases(channel: &Channel, offset: i64, since: i64) -> Vec<Phase<'_>> {
    let Some(names) = channel.state_labels() else {
        return Vec::new();
    };
    let changes = channel.transitions();
    let end = channel.times().last().copied();
    let mut found: Vec<Phase<'_>> = changes
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, change)| change.at.as_nanos() >= since)
        .filter_map(|(index, change)| {
            let until = changes.get(index + 1).map(|next| next.at).or(end)?;
            Some(Phase {
                at: to_view(change.at, offset),
                lasts: until.as_nanos().saturating_sub(change.at.as_nanos()),
                name: names.get(usize::try_from(change.code).ok()?)?,
            })
        })
        .collect();
    found.sort_by_key(|phase| std::cmp::Reverse(phase.lasts));
    found.truncate(PHASES);
    found
}

/// Returns whether `alert` still holds at the newest data. One that has not
/// ended may be of data that is still being read: what comes after it is not
/// known yet, and is not to be shown as if it were part of it.
fn goes_on(alert: &Alert<'_>, state: &AppState) -> bool {
    match alert.cause {
        Cause::Limits(channel, one) => {
            let newest = state.channel(channel).and_then(|one| one.times().last());
            !one.over && newest == Some(&one.until)
        }
        Cause::Silence(..) => !alert.is_over(),
    }
}

/// Returns the places of the vehicles that the scene places in metres. `find` is
/// as for [`crafts`].
pub(crate) fn in_metres<'a>(
    contents: &Contents,
    find: impl Fn(usize) -> Option<(&'a Source, &'a Channel)>,
) -> Vec<Position<'a>> {
    let place = |craft: &octant_scene::Craft| {
        let from = craft.metres?;
        let [(source, north), (other, east)] = [find(craft.place[0])?, find(craft.place[1])?];
        let is_same = |one: &Source| one.name == source.name;
        let up = from.up.and_then(|(index, sign)| Some((find(index)?, sign)));
        let up = up.filter(|((one, _), _)| is_same(one));
        let metres = Metres {
            place: from.place,
            metre: from.metre,
            up: up.map_or(1.0, |(_, sign)| sign),
        };
        let up = up.map(|((_, channel), _)| channel);
        let name = craft.part.as_deref();
        is_same(other).then(|| Position::in_metres(source, [north, east], up, metres, name))
    };
    contents.crafts.iter().filter_map(place).collect()
}

/// Returns the vehicles of the scene that are on their own in the flight
/// `side`, each with what is told of its way. `find` is the source and the channel of a value the scene
/// wants, by its place among them, and `positions` are all there are.
pub(crate) fn crafts<'a>(
    contents: &Contents,
    side: Option<Side>,
    find: impl Fn(usize) -> Option<(&'a Source, &'a Channel)>,
    (positions, state): (&'a [Position<'a>], &'a AppState),
    watches: &mut Watches,
) -> Vec<Craft<'a>> {
    let mut found = Vec::new();
    let device = |index: usize| contents.wanted.get(index).map(|want| &want.device);
    for (number, craft) in contents.crafts.iter().enumerate() {
        let latitude = find(craft.place[0]).map(|(_, channel)| channel.id());
        let is_there = |one: &&Position<'_>| {
            Some(one.id()) == latitude && one.metres.is_some() == craft.metres.is_some()
        };
        let Some(position) = positions.iter().find(is_there) else {
            continue;
        };
        let offset = position.source.offset_ns;
        let mut since = i64::MIN;
        if let Some((source, channel)) = craft.when.and_then(&find) {
            let Some(first) = watches.on(channel, 0.5).first().copied() else {
                continue;
            };
            let on = to_view(Timestamp::from_nanos(first.0), source.offset_ns);
            since = to_own(on, offset).as_nanos();
        }
        let engines: Vec<_> = craft
            .burns
            .iter()
            .filter_map(|(value, full)| Some((find(*value)?, *full)))
            .collect();
        let mut stretches: Vec<(Ink, Stretch)> = Vec::new();
        for ((source, channel), full) in &engines {
            let view = |own: i64| to_view(Timestamp::from_nanos(own), source.offset_ns).as_nanos();
            let on = watches.on(channel, full * BURNS);
            let on = on
                .into_iter()
                .map(|(from, until)| (view(from), view(until)));
            stretches.extend(on.map(|stretch| (Ink::Burning, stretch)));
        }
        let mut alerts = position.alerts(positions, state.alerts());
        let own = device(craft.on_board);
        let shared = contents
            .crafts
            .iter()
            .filter(|one| device(one.on_board) == own);
        let on_board = find(craft.on_board).filter(|_| shared.count() == 1);
        if let Some((source, _)) = on_board.filter(|(one, _)| one.name != position.source.name) {
            alerts.extend(state.alerts().of_source(&source.name));
        }
        let times = position.latitude.times();
        let least = times.first().zip(times.last()).map_or(0, |(first, last)| {
            last.as_nanos().saturating_sub(first.as_nanos()) / LEAST
        });
        for alert in &alerts {
            let offset = state.source_offset(alert.source());
            let view = |own: Timestamp| to_view(own, offset).as_nanos();
            stretches.extend(alert_marks::parts(alert).map(|(mark, from, until)| {
                let open = until == alert.until() && goes_on(alert, state);
                let until = if open { i64::MAX } else { view(until) };
                let from = view(from);
                let seen = until.max(from.saturating_add(least));
                (Ink::of(mark.level()), (from, seen))
            }));
        }
        let rest = if engines.is_empty() {
            Ink::Path
        } else {
            Ink::Coasting
        };
        let phase = craft.phase.and_then(&find);
        let phase = phase.map(|(source, channel)| {
            let on = to_view(Timestamp::from_nanos(since), offset);
            let since = to_own(on, source.offset_ns).as_nanos();
            phases(channel, source.offset_ns, since)
        });
        found.push(Craft {
            number,
            side,
            position,
            ground: craft.ground,
            since,
            steps: steps(&stretches, rest),
            phases: phase.unwrap_or_default(),
            alerts,
            least,
        });
    }
    found
}

/// Returns the most severe alert of `craft` at the moment `at` of the views.
pub(crate) fn alert_at<'a>(
    craft: &Craft<'a>,
    at: Timestamp,
    state: &AppState,
) -> Option<Alert<'a>> {
    let there = craft.alerts.iter().filter(|alert| {
        let own = to_own(at, state.source_offset(alert.source())).as_nanos();
        let from = alert.from().as_nanos();
        let until = if goes_on(alert, state) {
            i64::MAX
        } else {
            alert.until().as_nanos()
        };
        (from..=until.max(from.saturating_add(craft.least))).contains(&own)
    });
    there.max_by_key(|alert| alert.level()).copied()
}

/// Seconds from `start` to `time`, both nanoseconds.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a time of a flight, exact to milliseconds"
)]
pub(crate) fn seconds(start: i64, time: i64) -> f32 {
    (time.saturating_sub(start) as f64 / 1e9) as f32
}

/// The moment `seconds` after `start`.
#[allow(clippy::cast_possible_truncation, reason = "a time of a flight")]
pub(crate) fn moment(start: i64, seconds: f32) -> Timestamp {
    Timestamp::from_nanos(start.saturating_add((f64::from(seconds) * 1e9) as i64))
}

/// The color along the top of the first of two flights' walls: that of the dark
/// theme in every theme, as the wall's.
pub(crate) fn edge() -> [u8; 3] {
    let [red, green, blue, _] = DARK.flight(Side::A).to_array();
    [red, green, blue]
}

/// The color of the way of a vehicle of the flight `side` where it says `ink`.
fn color_of(side: Option<Side>, ink: Ink) -> egui::Color32 {
    match side {
        Some(Side::B) if ink < Ink::Warning => DARK.flight(Side::B),
        _ => ink.color(),
    }
}

/// Returns the spots of a `line` of the way of `craft`, with one more wherever
/// the color changes. Their seconds are from `start` on.
fn colored(line: &[Fix], craft: &Craft<'_>, start: i64) -> Vec<Spot> {
    let offset = craft.position.source.offset_ns;
    let view = |fix: &Fix| to_view(Timestamp::from_nanos(fix.time), offset).as_nanos();
    let spot = |fix: &Fix, time: i64, ink: Ink| {
        let [red, green, blue, _] = color_of(craft.side, ink).to_array();
        Spot {
            latitude: fix.latitude,
            longitude: fix.longitude,
            altitude: fix.altitude + craft.ground,
            foot: 0.0,
            seconds: seconds(start, time),
            color: [red, green, blue],
        }
    };
    let mut spots = Vec::with_capacity(line.len() + craft.steps.len());
    let mut next = 0;
    let mut last: Option<&Fix> = None;
    for fix in line {
        let time = view(fix);
        while let Some(&(at, ink)) = craft.steps.get(next).filter(|step| step.0 <= time) {
            if let Some(last) = last.filter(|last| view(last) < at && at < time) {
                let own = to_own(Timestamp::from_nanos(at), offset).as_nanos();
                spots.push(spot(&last.toward(fix, own), at, ink));
            }
            next += 1;
        }
        let ink = next
            .checked_sub(1)
            .map_or(Ink::Path, |now| craft.steps[now].1);
        spots.push(spot(fix, time, ink));
        last = Some(fix);
    }
    spots
}

/// The wall along the ways flown.
#[derive(Clone, Debug)]
pub(crate) struct Flight {
    /// The wall.
    pub(crate) flown: Arc<Flown>,
    /// Which vehicle each of its lines is of, by its place among them.
    pub(crate) whose: Arc<[usize]>,
    /// Seconds from one upright line to the next.
    pub(crate) every: f32,
    /// What its colors say, each once.
    pub(crate) inks: Vec<Ink>,
    /// Whether some of it was recorded, and so is known beyond the moment that
    /// live data has come to.
    pub(crate) recorded: bool,
}

/// What a wall was made of for one vehicle.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    /// Its position, and which of two flights it is of.
    id: (ChannelId, Option<Side>),
    /// Its last place shown, and the time of its first.
    ends: (Option<Fix>, Option<Timestamp>),
    /// Since when it is on its own, and the offset of its source.
    since: (i64, i64),
    /// Its colors.
    steps: Vec<(i64, Ink)>,
    /// Where it is, when it is seen from beside it.
    beside: Option<Fix>,
}

/// What a wall was made of.
#[derive(Clone, Debug, PartialEq)]
struct Made {
    /// The camera, and how high its picture was.
    seen: Option<(Sight, f32)>,
    /// The ground its foot follows.
    relief: Option<Arc<Relief>>,
    /// Where the seconds begin.
    start: i64,
    /// The vehicles.
    parts: Vec<Part>,
}

/// The wall drawn last.
#[derive(Debug, Default)]
pub(crate) struct Drawn(Option<(Made, Option<Flight>)>);

/// Seconds from one upright line to the next on a flight of so many.
fn every(seconds: f32) -> f32 {
    let fits = |step: &&f32| seconds / **step <= LINES;
    EVERY.iter().find(fits).copied().unwrap_or(0.0)
}

impl Drawn {
    /// Returns the wall along the ways of `crafts`, exact enough for a picture
    /// that is `seen` so, with its height in points; the last one while it is
    /// the same. Its seconds are from `start` on. That of a live vehicle ends at
    /// the moment `until`, where the vehicle is drawn. Seen from beside a vehicle
    /// it goes by every sample around the moment `at`, and so through it. Its foot
    /// follows the ground `relief`.
    pub(crate) fn flight(
        &mut self,
        crafts: &[Craft<'_>],
        tracks: &Tracks,
        (seen, relief): (Option<(Sight, f32)>, Option<&Arc<Relief>>),
        (start, at, until): (i64, Option<Timestamp>, Option<Timestamp>),
    ) -> Option<Flight> {
        let stands = stands(seen);
        let newest = |craft: &Craft<'_>| tracks.get(craft.position.id())?.newest().copied();
        let part = |craft: &Craft<'_>| Part {
            id: (craft.position.id().clone(), craft.side),
            ends: (
                until
                    .filter(|_| craft.is_live())
                    .map_or_else(|| newest(craft), |until| craft.place(until)),
                craft.position.latitude.times().first().copied(),
            ),
            since: (craft.since, craft.position.source.offset_ns),
            steps: craft.steps.clone(),
            beside: beside(craft, at, stands),
        };
        let made = Made {
            seen,
            relief: relief.cloned(),
            start,
            parts: crafts.iter().map(part).collect(),
        };
        if let Some((_, flight)) = self.0.as_ref().filter(|(last, _)| *last == made) {
            return flight.clone();
        }
        let flight = build(crafts, tracks, (seen, relief), (start, at, until));
        self.0 = Some((made, flight.clone()));
        flight
    }
}

/// How exact the wall is that is `seen` so.
fn exact_for(seen: Option<(Sight, f32)>) -> Exact {
    seen.map_or(Exact::Even(FIRST), |(sight, height)| {
        let [latitude, longitude, altitude] = sight.eye();
        Exact::From {
            eye: Fix {
                time: 0,
                latitude,
                longitude,
                altitude,
            },
            share: sight.fineness(height) * 0.5,
        }
    })
}

/// How far the camera stands from what it looks at, m, and how far off a line may
/// be for each length between.
fn stands(seen: Option<(Sight, f32)>) -> Option<(f64, f64)> {
    let (sight, height) = seen?;
    Some((f64::from(sight.distance()), sight.fineness(height) * 0.5))
}

/// Where `craft` is at the moment `at` of the views, when the camera `stands` so
/// near that its line has to go by the samples there. Where the camera was in the
/// last picture does not say so: a fast vehicle is far from there by now.
fn beside(craft: &Craft<'_>, at: Option<Timestamp>, stands: Option<(f64, f64)>) -> Option<Fix> {
    let (away, share) = stands?;
    // The track of what is placed in metres is that exact.
    let is_thinned = craft.position.metres.is_none();
    (is_thinned && is_finer_from(away, share)).then(|| craft.place(at?))?
}

/// The samples of `craft` around where it is `there`, as far as the line has to go
/// by them.
fn samples_around(craft: &Craft<'_>, there: Fix, share: f64) -> Vec<Fix> {
    let exact = Exact::From { eye: there, share };
    let is_near = |fix: &Fix| exact.is_finer_at(fix);
    places_around(craft.position, Timestamp::from_nanos(there.time), is_near)
}

/// Makes the wall.
fn build(
    crafts: &[Craft<'_>],
    tracks: &Tracks,
    (seen, relief): (Option<(Sight, f32)>, Option<&Arc<Relief>>),
    (start, at, until): (i64, Option<Timestamp>, Option<Timestamp>),
) -> Option<Flight> {
    let (exact, stands) = (exact_for(seen), stands(seen));
    let (mut lines, mut whose) = (Vec::new(), Vec::new());
    for (number, craft) in crafts.iter().enumerate() {
        let Some(track) = tracks.get(craft.position.id()) else {
            continue;
        };
        let Some(bounds) = track.bounds() else {
            continue;
        };
        let part = track.lines(&Seen {
            bounds,
            exact,
            since: craft.since,
            until: until
                .filter(|_| craft.is_live())
                .and_then(|until| craft.place(until)),
        });
        let look = match craft.side {
            None => Look::Wall,
            Some(Side::A) => Look::Edged,
            Some(Side::B) => Look::Bare,
        };
        let places = beside(craft, at, stands).map_or_else(Vec::new, |there| {
            let share = stands.map_or(0.0, |(_, share)| share);
            samples_around(craft, there, share)
        });
        for line in part.iter().filter(|line| line.len() > 1) {
            let spots = colored(&with_places(line, &places), craft, start);
            lines.push(Line { spots, look });
            whose.push(number);
        }
    }
    let ends = lines
        .iter()
        .flat_map(|line| [line.spots.first(), line.spots.last()]);
    let ends = ends.flatten().map(|spot| spot.seconds);
    let (first, last) = ends.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    let shown = |ink: &Ink| {
        let [red, green, blue, _] = ink.color().to_array();
        let mut spots = lines.iter().flat_map(|line| &line.spots);
        spots.any(|spot| spot.color == [red, green, blue])
    };
    let inks = Ink::ALL.into_iter().filter(shown).collect();
    let flown = Flown::new(
        &lines,
        seen.as_ref().map(|(sight, height)| (sight, *height)),
        relief.map(AsRef::as_ref),
    )?;
    Some(Flight {
        flown: Arc::new(flown),
        whose: whose.into(),
        every: every(last - first),
        inks,
        recorded: crafts.iter().any(|craft| !craft.is_live()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::live::tests::info;
    use crate::state::positions::positions;
    use crate::state::source::tests::source;
    use crate::state::source::Origin;
    use crate::state::LinkState;
    use std::fmt::Write as _;

    #[test]
    fn the_wall_shows_the_most_severe_of_what_a_moment_has() {
        let stretches = [
            (Ink::Burning, (10, 50)),
            (Ink::Burning, (50, 60)),
            (Ink::Warning, (30, 55)),
            (Ink::Alarm, (40, 45)),
        ];
        assert_eq!(
            steps(&stretches, Ink::Coasting),
            [
                (i64::MIN, Ink::Coasting),
                (10, Ink::Burning),
                (30, Ink::Warning),
                (40, Ink::Alarm),
                (45, Ink::Warning),
                (55, Ink::Burning),
                (60, Ink::Coasting),
            ]
        );
        assert_eq!(steps(&[], Ink::Path), [(i64::MIN, Ink::Path)]);
    }

    #[test]
    fn a_number_is_on_above_its_bound_and_only_what_is_new_is_read() {
        let at = |ms: i64| Timestamp::from_nanos(ms * 1_000_000);
        let id = ChannelId::parse("a/power").unwrap();
        let value = |ms: i64| {
            if (1_000..3_000).contains(&ms) {
                80.0
            } else {
                0.0
            }
        };
        let channel = |end: i64| {
            let samples = (0..end).step_by(100).map(|ms| (at(ms), value(ms)));
            Channel::float(id.clone(), samples)
        };
        let mut watches = Watches::default();
        let millis = |(from, until): Stretch| {
            let until = (until < i64::MAX).then_some(until / 1_000_000);
            (from / 1_000_000, until)
        };
        let mut on = |end| -> Vec<_> {
            let on = watches.on(&channel(end), 1.0);
            on.into_iter().map(millis).collect()
        };
        assert_eq!(on(500), []);
        assert_eq!(on(2_000), [(1_000, None)], "it still burns");
        assert_eq!(on(5_000), [(1_000, Some(2_900))]);
        // Other data under the same name.
        assert_eq!(on(1_500), [(1_000, None)]);
    }

    /// A flight east along the equator, 10 m a second up, for 100 s.
    fn flown(steps: &[(i64, Ink)], seen: &mut Drawn) -> (Flight, Vec<Spot>) {
        flown_until(None, steps, seen)
    }

    /// The same, live and shown up to the moment `until`.
    fn flown_until(
        until: Option<Timestamp>,
        steps: &[(i64, Ink)],
        seen: &mut Drawn,
    ) -> (Flight, Vec<Spot>) {
        let mut text = "time,latitude,longitude,altitude\n".to_owned();
        for second in 0..=100 {
            let (east, up) = (f64::from(second) * 0.001, second * 10);
            writeln!(text, "{second},0,{east},{up}").unwrap();
        }
        let mut sources = [source("flight", &text)];
        if until.is_some() {
            sources[0].origin = Origin::Live(Box::new(info(LinkState::Receiving, 1.0)));
        }
        let found = positions(&sources);
        let mut tracks = Tracks::default();
        tracks.advance(&found, Duration::from_secs(60));
        let craft = Craft {
            number: 0,
            side: None,
            position: &found[0],
            ground: 3.0,
            since: i64::MIN,
            steps: steps.to_vec(),
            phases: Vec::new(),
            alerts: Vec::new(),
            least: 0,
        };
        let flight = seen
            .flight(&[craft], &tracks, (None, None), (0, until, until))
            .unwrap();
        let spots = flight.flown.spots().next().unwrap().to_vec();
        (flight, spots)
    }

    #[test]
    fn a_color_begins_and_ends_at_its_moment_between_two_places() {
        let second = 1_000_000_000;
        let steps = [
            (i64::MIN, Ink::Coasting),
            (20 * second + second / 2, Ink::Burning),
            (70 * second, Ink::Coasting),
        ];
        let (flight, spots) = flown(&steps, &mut Drawn::default());
        let [red, green, blue, _] = Ink::Burning.color().to_array();
        let burning = |spot: &&Spot| spot.color == [red, green, blue];
        let first = spots.iter().find(burning).unwrap();
        assert!((first.seconds - 20.5).abs() < 1e-3, "{first:?}");
        assert!((first.altitude - 208.0).abs() < 0.5, "{first:?}");
        let after = spots.iter().rev().take_while(|spot| !burning(spot)).last();
        assert!((after.unwrap().seconds - 70.0).abs() < 1e-3);
        assert_eq!(flight.inks, [Ink::Coasting, Ink::Burning]);
        assert!((flight.every - 10.0).abs() < 1e-6, "{}", flight.every);
        assert_eq!(*flight.whose, [0]);
    }

    #[test]
    fn the_second_of_two_flights_has_its_own_color_but_where_a_limit_was_passed() {
        let plain = [Ink::Path, Ink::Coasting, Ink::Burning];
        for ink in plain {
            assert_eq!(color_of(Some(Side::B), ink), DARK.flight(Side::B));
        }
        for ink in plain.into_iter().chain([Ink::Warning, Ink::Alarm]) {
            assert_eq!(color_of(Some(Side::A), ink), ink.color());
            assert_eq!(color_of(None, ink), ink.color());
        }
        for ink in [Ink::Warning, Ink::Alarm] {
            assert_eq!(color_of(Some(Side::B), ink), ink.color());
        }
    }

    #[test]
    fn a_wall_that_is_the_same_is_not_made_again() {
        let mut drawn = Drawn::default();
        let steps = [(i64::MIN, Ink::Path)];
        let (first, _) = flown(&steps, &mut drawn);
        let (again, _) = flown(&steps, &mut drawn);
        assert!(Arc::ptr_eq(&first.flown, &again.flown));
        let other = [(i64::MIN, Ink::Path), (5, Ink::Alarm)];
        let (other, _) = flown(&other, &mut drawn);
        assert!(!Arc::ptr_eq(&first.flown, &other.flown));
    }

    #[test]
    fn the_line_goes_through_a_vehicle_seen_from_beside_it() {
        // An aircraft in a turn that is never quite steady, ten times a second.
        let mut text = "time,latitude,longitude,altitude\n".to_owned();
        for step in 0..6_000 {
            let t = f64::from(step) / 10.0;
            let (sin, cos) = (t / 60.0).sin_cos();
            let north = 28.6 + 0.12 * sin + 2e-6 * (t * 0.9).sin();
            let (east, up) = (-80.6 + 0.12 * cos, 20_000.0 + 0.3 * (t * 1.3).sin());
            writeln!(text, "{t},{north:.9},{east:.9},{up:.3}").unwrap();
        }
        let sources = [source("flight", &text)];
        let found = positions(&sources);
        let mut tracks = Tracks::default();
        tracks.advance(&found, Duration::from_secs(60));
        let craft = Craft {
            number: 0,
            side: None,
            position: &found[0],
            ground: 0.0,
            since: i64::MIN,
            steps: vec![(i64::MIN, Ink::Path)],
            phases: Vec::new(),
            alerts: Vec::new(),
            least: 0,
        };
        let track = tracks.get(found[0].id()).unwrap();
        let share = 2.5e-4;
        // How far `line` is from the place `there` at its time, m.
        let off = |line: &[Fix], there: &Fix| {
            let next = line.partition_point(|fix| fix.time <= there.time);
            let on = line[next - 1].toward(&line[next], there.time);
            let north = (on.latitude - there.latitude) * 111_195.0;
            let east = (on.longitude - there.longitude) * 111_195.0;
            north.hypot(east).hypot(on.altitude - there.altitude)
        };
        let (mut thinned, mut drawn) = (0.0_f64, 0.0_f64);
        for frame in 0..600_i64 {
            let at = Timestamp::from_nanos((300_000 + frame * 1_000 / 30) * 1_000_000);
            let there = beside(&craft, Some(at), Some((20.0, share))).unwrap();
            let lines = track.lines(&Seen {
                bounds: track.bounds().unwrap(),
                exact: Exact::From { eye: there, share },
                since: i64::MIN,
                until: None,
            });
            let places = samples_around(&craft, there, share);
            // 1.1 km to each side, at some 200 m a second.
            assert!(places.len() < 130, "{} samples", places.len());
            let line = with_places(&lines[0], &places);
            assert!(line.windows(2).all(|two| two[0].time < two[1].time));
            thinned = thinned.max(off(&lines[0], &there));
            drawn = drawn.max(off(&line, &there));
        }
        assert!(thinned > 0.1, "the track alone would do: {thinned} m off");
        assert!(drawn < 1e-3, "{drawn} m off");
        // From farther away the thinned line is exact enough.
        let far = beside(
            &craft,
            Some(Timestamp::from_nanos(0)),
            Some((5_000.0, share)),
        );
        assert_eq!(far, None);
    }

    #[test]
    fn a_live_wall_ends_where_the_vehicle_is_drawn_and_not_at_the_newest_data() {
        let steps = [(i64::MIN, Ink::Path)];
        let mut drawn = Drawn::default();
        for ms in [40_250, 40_266, 99_990] {
            let until = Timestamp::from_nanos(ms * 1_000_000);
            let (_, spots) = flown_until(Some(until), &steps, &mut drawn);
            let last = spots.last().unwrap();
            let there = f64::from(i32::try_from(ms).unwrap()) / 1_000.0;
            assert!((f64::from(last.seconds) - there).abs() < 1e-3, "{last:?}");
            assert!((last.longitude - there * 0.001).abs() < 1e-9, "{last:?}");
            assert!(
                (last.altitude - there * 10.0 - 3.0).abs() < 1e-3,
                "{last:?}"
            );
        }
    }

    #[test]
    fn the_upright_lines_are_few_enough_to_be_told_apart() {
        for (flight, want) in [
            (30.0, 1.0),
            (500.0, 10.0),
            (1_300.0, 60.0),
            (90_000.0, 3_600.0),
        ] {
            assert!((every(flight) - want).abs() < 1e-6, "{flight}");
        }
    }
}
