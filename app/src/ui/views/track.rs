//! # Track
//!
//! Where a vehicle has been, kept so that any part of it is drawn from few
//! points however long the flight is and however near one looks.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/track.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Fix`] | struct | a place at a time |
//! | [`Track::push`] | fn | adds the next place |
//! | [`Track::forget_before`] | fn | lets go of what is older than a time |
//! | [`Track::lines`] | fn | the parts in sight, as lines no farther from the truth than asked |
//! | [`Track::bounds`] | fn | the least and the greatest latitude and longitude |
//! | [`with_places`] | fn | a line with places it was thinned from back on it |
//! | [`is_finer_from`], [`Exact::is_finer_at`] | fn | whether an eye is so near that it has to be |
//! | [`Seen`], [`Exact`] | struct, enum | what is in sight, how exact it is to be, and since when |
//!
//! ## Design
//!
//! **What is kept.** A place is kept when a straight line past it would be more
//! than [`FINEST`] off, about 30 cm. A line is compared with the truth at the
//! same time, not only in shape, so a place on a line is also where the vehicle
//! was at that time, and a vehicle that stands still is not lost.
//!
//! **Levels.** Of every [`BLOCK`] places in a row a coarser level keeps the
//! [`KEPT`] that matter most, and notes how far off the lines between them are.
//! The levels above do the same, so together they hold a third more than the
//! places themselves. To draw, one goes down from the coarsest level: a block
//! out of sight is passed over, one that is exact enough is drawn as it is, and
//! only for the others the finer blocks below it are looked at. So the work
//! depends on what is seen, not on how long the flight was. A map is as exact
//! everywhere; in the 3D view what is far away may be farther off.
//!
//! **Beside a vehicle** 30 cm are seen: the line would leave it and come back
//! from one kept place to the next. So where an eye is that near, the 3D view puts
//! the samples themselves back on the line ([`with_places`]); they are in the
//! data, and the track need not hold them too.
//!
//! **Longitudes go on** past 180 degrees rather than jump, so that a line over
//! the date line is as any other. The view draws the track once for each time
//! around the Earth that is in sight.
//!
//! **The end of a way still flown** is where the vehicle is drawn, between two
//! places ([`Seen::until`]). The newest places are held as they came too, and
//! the line goes by them there: it ends as it was flown, and nothing behind the
//! vehicle moves when a place among them turns out not to be needed.
//!
//! **Jumps.** Two places farther apart than anything flies ([`FASTEST`]) are
//! not joined: the first ones of a receiver that has no fix yet, or a simulation
//! that leaves a part of the flight out.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`super::tracks`], [`super::map`], [`super::scene`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::collections::VecDeque;

/// How far off a line may be before a place is kept, degrees: about 30 cm.
pub(crate) const FINEST: f64 = 2.5e-6;
/// How many of the newest places are held as they came.
const NEWEST: usize = 256;
/// Most places in a row that may lie on one line.
const WINDOW: usize = 32;
/// Places in a block.
const BLOCK: usize = 64;
/// Places of a block that the level above keeps.
const KEPT: usize = 16;
/// Blocks that one block of the level above stands for.
const EACH: usize = BLOCK / KEPT;
/// The fastest anything goes over the ground, m/s.
const FASTEST: f64 = 15_000.0;
/// How far a place may jump at any speed, m: times are not always exact.
const SLACK: f64 = 1_000.0;
/// Meters in a degree of latitude.
const DEGREE: f64 = 111_195.0;

/// A place at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fix {
    /// The source's own time, nanoseconds.
    pub(crate) time: i64,
    /// Degrees north.
    pub(crate) latitude: f64,
    /// Degrees east; goes on past 180 as the vehicle goes around.
    pub(crate) longitude: f64,
    /// Meters up; 0 where nothing says so.
    pub(crate) altitude: f64,
}

impl Fix {
    /// The place at `time` on the way from this one to `to`.
    pub(crate) fn toward(&self, to: &Self, time: i64) -> Self {
        let whole = to.time.saturating_sub(self.time);
        let part = if whole > 0 {
            (time.saturating_sub(self.time) as f64 / whole as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            time,
            latitude: self.latitude + (to.latitude - self.latitude) * part,
            longitude: self.longitude + (to.longitude - self.longitude) * part,
            altitude: self.altitude + (to.altitude - self.altitude) * part,
        }
    }

    /// How far this place is from the line from `a` to `b` at its time, degrees.
    fn off(&self, a: &Self, b: &Self) -> f64 {
        let on = a.toward(b, self.time);
        let up = (self.altitude - on.altitude) / DEGREE;
        (self.latitude - on.latitude)
            .hypot(self.longitude - on.longitude)
            .hypot(up)
    }

    /// Whether it is a place at all.
    pub(crate) fn is_on_earth(&self) -> bool {
        self.latitude.abs() <= 90.0 && self.longitude.is_finite() && self.altitude.is_finite()
    }

    /// The same place, its longitude at most half around from that of `other`.
    pub(crate) fn beside(self, other: &Self) -> Self {
        let turns = ((other.longitude - self.longitude) / 360.0).round();
        Self {
            longitude: self.longitude + turns * 360.0,
            ..self
        }
    }

    /// Whether something could have gone from here to `to` in the time between.
    pub(crate) fn reaches(&self, to: &Self) -> bool {
        let middle = f64::midpoint(self.latitude, to.latitude).to_radians();
        let east = (to.longitude - self.longitude) * middle.cos();
        let level = (to.latitude - self.latitude).hypot(east) * DEGREE;
        let meters = level.hypot(to.altitude - self.altitude);
        let seconds = to.time.saturating_sub(self.time) as f64 / 1e9;
        meters <= FASTEST * seconds + SLACK
    }
}

/// The least and the greatest latitude and longitude of some places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds {
    /// The least of each.
    pub(crate) low: [f64; 2],
    /// The greatest of each.
    pub(crate) high: [f64; 2],
}

impl Bounds {
    /// Those of one place.
    fn of(fix: &Fix) -> Self {
        let at = [fix.latitude, fix.longitude];
        Self { low: at, high: at }
    }

    /// Those of both.
    pub(crate) fn with(self, other: Self) -> Self {
        Self {
            low: std::array::from_fn(|k| self.low[k].min(other.low[k])),
            high: std::array::from_fn(|k| self.high[k].max(other.high[k])),
        }
    }

    /// Whether they have a place in common.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        (0..2).all(|k| self.low[k] <= other.high[k] && other.low[k] <= self.high[k])
    }

    /// The same, `east` degrees farther east.
    pub(crate) fn moved(self, east: f64) -> Self {
        Self {
            low: [self.low[0], self.low[1] + east],
            high: [self.high[0], self.high[1] + east],
        }
    }
}

/// The heights of nothing.
const NO_HEIGHTS: [f64; 2] = [f64::INFINITY, f64::NEG_INFINITY];

/// The least and the greatest altitude of both.
fn both(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0].min(b[0]), a[1].max(b[1])]
}

/// [`BLOCK`] places in a row.
#[derive(Clone, Copy, Debug)]
struct Block {
    /// The place before its first.
    before: Option<Fix>,
    /// Where it is, with the line to its first place.
    bounds: Bounds,
    /// The least and the greatest altitude there, m.
    heights: [f64; 2],
    /// How far off the lines of the level above are, degrees.
    error: f64,
    /// The time of its last place.
    end: i64,
}

/// One level: every place, or those that matter most of the level below.
#[derive(Clone, Debug, Default)]
struct Level {
    /// The places.
    fixes: VecDeque<Fix>,
    /// The blocks that are complete.
    blocks: VecDeque<Block>,
    /// How many blocks have been let go.
    gone: usize,
    /// The last place of the last complete block.
    before: Option<Fix>,
}

impl Level {
    /// How many blocks there have been.
    fn count(&self) -> usize {
        self.gone + self.blocks.len()
    }

    /// The block with this number, unless it was let go.
    fn block(&self, number: usize) -> Option<&Block> {
        self.blocks.get(number.checked_sub(self.gone)?)
    }

    /// `count` places from the one with the number `first` on.
    fn fixes(&self, first: usize, count: usize) -> impl Iterator<Item = &Fix> {
        let first = first.saturating_sub(self.gone * BLOCK);
        let last = (first + count).min(self.fixes.len());
        self.fixes.range(first.min(last)..last)
    }
}

/// How far off a line may be.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Exact {
    /// As far everywhere, degrees.
    Even(f64),
    /// The farther, the farther it is from an eye.
    From {
        /// Where the eye is.
        eye: Fix,
        /// How far off for each length between.
        share: f64,
    },
}

impl Exact {
    /// How far off a line in `bounds` may be, degrees, that is between two
    /// `heights`.
    fn within(&self, bounds: &Bounds, heights: [f64; 2]) -> f64 {
        let (eye, share) = match self {
            Self::Even(error) => return *error,
            Self::From { eye, share } => (eye, share),
        };
        let beyond = |at: f64, low: f64, high: f64| (low - at).max(at - high).max(0.0);
        let [south, west] = bounds.low;
        let [north, east] = bounds.high;
        // Longitudes may be from another time around than the eye's.
        let middle = f64::midpoint(west, east);
        let aside = (eye.longitude - middle + 180.0).rem_euclid(360.0) - 180.0;
        let across = (aside.abs() - (east - west) / 2.0).max(0.0);
        let steepest = south.abs().max(north.abs()).max(eye.latitude.abs());
        let away = beyond(eye.latitude, south, north)
            .hypot(across * steepest.to_radians().cos())
            .hypot(beyond(eye.altitude, heights[0], heights[1]) / DEGREE);
        away * share
    }

    /// Whether `fix` is so near the eye that a line kept to [`FINEST`] is not exact
    /// enough there.
    pub(crate) fn is_finer_at(&self, fix: &Fix) -> bool {
        self.within(&Bounds::of(fix), [fix.altitude; 2]) < FINEST
    }
}

/// Whether a line kept to [`FINEST`] is not exact enough for an eye `away` metres
/// from it, where it may be off by `share` for each length between.
pub(crate) fn is_finer_from(away: f64, share: f64) -> bool {
    away / DEGREE * share < FINEST
}

/// Returns `line` with the `places` in the order of time, from which it was
/// thinned, back on it: between the first and the last of them it goes by each.
pub(crate) fn with_places(line: &[Fix], places: &[Fix]) -> Vec<Fix> {
    let (Some(begin), Some(end)) = (line.first(), line.last()) else {
        return Vec::new();
    };
    let from = places.partition_point(|fix| fix.time < begin.time);
    let to = places.partition_point(|fix| fix.time <= end.time);
    let places = places.get(from..to).unwrap_or_default();
    let (Some(first), Some(last)) = (places.first(), places.last()) else {
        return line.to_vec();
    };
    let before = line.partition_point(|fix| fix.time < first.time);
    let after = line.partition_point(|fix| fix.time <= last.time);
    // Their longitudes may be from another time around than the line's.
    let around = line[before.min(line.len() - 1)];
    let mut whole = line[..before].to_vec();
    whole.extend(places.iter().map(|fix| fix.beside(&around)));
    whole.extend(&line[after..]);
    whole
}

/// What is in sight.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    /// The latitudes and longitudes.
    pub(crate) bounds: Bounds,
    /// How far off a line may be.
    pub(crate) exact: Exact,
    /// The time before which nothing is drawn, nanoseconds.
    pub(crate) since: i64,
    /// Where a line that is still drawn ends, on the way between two places or
    /// at one of them: what the track has after it is left out.
    pub(crate) until: Option<Fix>,
}

/// Where a vehicle has been.
#[derive(Clone, Debug, Default)]
pub(crate) struct Track {
    /// The levels, the finest first.
    levels: Vec<Level>,
    /// The last place kept.
    last: Option<Fix>,
    /// The places after it, which so far lie on one line with it.
    open: Vec<Fix>,
    /// The times of the places that are not joined to the one before.
    jumps: VecDeque<i64>,
    /// The newest places, each as it came.
    newest: VecDeque<Fix>,
    /// How far off a line may be before a place is kept, degrees.
    finest: Finest,
}

/// [`FINEST`], or what was asked for.
#[derive(Clone, Copy, Debug)]
struct Finest(f64);

impl Default for Finest {
    fn default() -> Self {
        Self(FINEST)
    }
}

impl Track {
    /// One that keeps what is `finest` degrees off a line, and not [`FINEST`].
    pub(crate) fn exact(finest: f64) -> Self {
        Self {
            finest: Finest(finest),
            ..Self::default()
        }
    }

    /// The newest place.
    pub(crate) fn newest(&self) -> Option<&Fix> {
        self.open.last().or(self.last.as_ref())
    }

    /// Adds the next place, whose longitude may be from any time around. One
    /// that is not on the Earth is left out.
    pub(crate) fn push(&mut self, fix: Fix) {
        if !fix.is_on_earth() {
            return;
        }
        let Some(newest) = self.newest().copied() else {
            self.newest.push_back(fix);
            self.keep(fix);
            return;
        };
        let fix = fix.beside(&newest);
        self.newest.push_back(fix);
        if self.newest.len() > NEWEST {
            self.newest.pop_front();
        }
        if !newest.reaches(&fix) {
            self.close();
            self.jumps.push_back(fix.time);
            self.keep(fix);
            return;
        }
        let on_line = self.last.is_some_and(|last| {
            self.open.len() < WINDOW
                && self
                    .open
                    .iter()
                    .all(|open| open.off(&last, &fix) <= self.finest.0)
        });
        if !on_line {
            self.close();
        }
        self.open.push(fix);
    }

    /// Keeps the newest place, if it is not yet.
    fn close(&mut self) {
        if let Some(fix) = self.open.pop() {
            self.open.clear();
            self.keep(fix);
        }
    }

    /// Keeps `fix`, and thins every block that is complete with it.
    fn keep(&mut self, fix: Fix) {
        self.last = Some(fix);
        let mut up = vec![fix];
        let mut number = 0;
        while !up.is_empty() {
            if number == self.levels.len() {
                self.levels.push(Level::default());
            }
            self.levels[number].fixes.extend(up.drain(..));
            up = self.complete(number);
            number += 1;
        }
    }

    /// Makes a block of the last places of the level `number`, if there are
    /// enough, and returns those the level above keeps.
    fn complete(&mut self, number: usize) -> Vec<Fix> {
        let level = &self.levels[number];
        let held = level.blocks.len() * BLOCK;
        if level.fixes.len() < held + BLOCK {
            return Vec::new();
        }
        let block: Vec<Fix> = level.fixes.range(held..held + BLOCK).copied().collect();
        let (kept, mut error) = thin(&block, |a, b| self.jumped(a, b));
        let whole = level.before.iter().chain(&block).map(Bounds::of);
        let mut bounds = whole.reduce(Bounds::with).unwrap_or(Bounds::of(&block[0]));
        let whole = level.before.iter().chain(&block);
        let mut heights = whole.map(|fix| [fix.altitude; 2]).fold(NO_HEIGHTS, both);
        // The places the finer blocks stand for may lie farther out, and are
        // farther off.
        if let Some(finer) = number.checked_sub(1).map(|below| &self.levels[below]) {
            let first = level.count() * EACH;
            let under = (first..first + EACH).filter_map(|child| finer.block(child));
            let mut most = 0.0_f64;
            for child in under {
                bounds = bounds.with(child.bounds);
                heights = both(heights, child.heights);
                most = most.max(child.error);
            }
            error += most;
        }
        let end = block[BLOCK - 1];
        let level = &mut self.levels[number];
        level.blocks.push_back(Block {
            before: level.before,
            bounds,
            heights,
            error,
            end: end.time,
        });
        level.before = Some(end);
        kept
    }

    /// Whether there is a jump after `a`, up to `b`.
    fn jumped(&self, a: &Fix, b: &Fix) -> bool {
        let after = self.jumps.partition_point(|time| *time <= a.time);
        self.jumps.get(after).is_some_and(|time| *time <= b.time)
    }

    /// Lets go of the blocks that ended before `time`.
    pub(crate) fn forget_before(&mut self, time: i64) {
        for level in &mut self.levels {
            while level.blocks.front().is_some_and(|block| block.end < time) {
                level.blocks.pop_front();
                level.fixes.drain(..BLOCK);
                level.gone += 1;
            }
        }
        while self.jumps.front().is_some_and(|jump| *jump < time) {
            self.jumps.pop_front();
        }
        while self.newest.front().is_some_and(|fix| fix.time < time) {
            self.newest.pop_front();
        }
    }

    /// The blocks that together stand for every complete one, the coarsest
    /// first, as the number of a level and of a block, in the order of time.
    fn cover(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let mut next = 0;
        self.levels
            .iter()
            .enumerate()
            .rev()
            .flat_map(move |(number, level)| {
                let first = next.max(level.gone);
                next = level.count() * EACH;
                (first..level.count()).map(move |block| (number, block))
            })
    }

    /// The places after the last complete block.
    fn rest(&self) -> impl Iterator<Item = &Fix> {
        let kept = self.levels.first().into_iter().flat_map(|level| {
            let first = level.count() * BLOCK;
            level.fixes(first, BLOCK)
        });
        kept.chain(self.open.last())
    }

    /// The least and the greatest latitude and longitude; `None` without a place.
    pub(crate) fn bounds(&self) -> Option<Bounds> {
        let blocks = self
            .cover()
            .filter_map(|(level, block)| self.levels[level].block(block))
            .map(|block| block.bounds);
        blocks
            .chain(self.rest().map(Bounds::of))
            .reduce(Bounds::with)
    }

    /// The parts of the track in sight, each a line of places in the order of
    /// time.
    pub(crate) fn lines(&self, seen: &Seen) -> Vec<Vec<Fix>> {
        let mut pen = Pen {
            track: self,
            seen,
            lines: Vec::new(),
            line: Vec::new(),
        };
        for (level, block) in self.cover() {
            pen.block(level, block);
        }
        if pen.line.is_empty() {
            let before = self.levels.first().and_then(|level| level.before);
            if let Some(fix) = before {
                pen.put(&fix);
            }
        }
        self.rest().for_each(|fix| pen.put(fix));
        pen.end();
        pen.lift();
        pen.lines
    }
}

/// Draws the lines of a track.
struct Pen<'a> {
    /// The track.
    track: &'a Track,
    /// What is in sight.
    seen: &'a Seen,
    /// The lines that are done.
    lines: Vec<Vec<Fix>>,
    /// The line in hand.
    line: Vec<Fix>,
}

impl Pen<'_> {
    /// Ends the line.
    fn lift(&mut self) {
        if self.line.len() > 1 {
            self.lines.push(std::mem::take(&mut self.line));
        }
        self.line.clear();
    }

    /// Whether a place at `time` is left to [`Self::end`].
    fn is_left(&self, time: i64) -> bool {
        let first = self.track.newest.front().map(|first| first.time);
        let from = |end: Fix| first.map_or(end.time, |first| first.min(end.time));
        self.seen.until.is_some_and(|end| time >= from(end))
    }

    /// Goes on to where a track that is still flown is drawn to, by its newest
    /// places as they came.
    fn end(&mut self) {
        let Some(end) = self.seen.until else {
            return;
        };
        let newest = &self.track.newest;
        for fix in newest.iter().take_while(|fix| fix.time < end.time) {
            self.go(fix);
        }
        let end = self.line.last().map_or(end, |last| end.beside(last));
        self.go(&end);
    }

    /// Goes on to `fix`, unless its turn comes at the end.
    fn put(&mut self, fix: &Fix) {
        if !self.is_left(fix.time) {
            self.go(fix);
        }
    }

    /// Goes on to `fix`, or begins there after a jump.
    fn go(&mut self, fix: &Fix) {
        if fix.time < self.seen.since {
            return;
        }
        if let Some(last) = self.line.last() {
            if last == fix {
                return;
            }
            if self.track.jumped(last, fix) {
                self.lift();
            }
        }
        self.line.push(*fix);
    }

    /// Draws a block from the coarsest level that is exact enough.
    fn block(&mut self, number: usize, block: usize) {
        let level = &self.track.levels[number];
        // One that was let go is older than all that is drawn.
        let Some(held) = level.block(block) else {
            return;
        };
        if held.before.is_some_and(|before| self.is_left(before.time)) {
            return;
        }
        if held.end < self.seen.since || !held.bounds.meets(&self.seen.bounds) {
            self.lift();
            return;
        }
        if self.line.is_empty() {
            held.before.iter().for_each(|fix| self.put(fix));
        }
        let exact = self.seen.exact.within(&held.bounds, held.heights);
        if held.error <= exact && !self.is_left(held.end) {
            if let Some(above) = self.track.levels.get(number + 1) {
                above
                    .fixes(block * KEPT, KEPT)
                    .for_each(|fix| self.put(fix));
                return;
            }
        }
        if let Some(finer) = number.checked_sub(1) {
            for child in block * EACH..(block + 1) * EACH {
                self.block(finer, child);
            }
        } else {
            level
                .fixes(block * BLOCK, BLOCK)
                .for_each(|fix| self.put(fix));
        }
    }
}

/// The [`KEPT`] places of `block` that matter most, and how far off the lines
/// between them are at most, degrees: without end when there are more jumps
/// than that.
fn thin(block: &[Fix], jumped: impl Fn(&Fix, &Fix) -> bool) -> (Vec<Fix>, f64) {
    /// The places between two that are kept.
    struct Span {
        /// The first and the last, which are kept.
        ends: (usize, usize),
        /// The one farthest off the line between them.
        worst: usize,
        /// How far off it is.
        error: f64,
    }
    let span = |first: usize, last: usize| {
        let mut span = Span {
            ends: (first, last),
            // Where all lie on the line, any may be kept: one in the middle.
            worst: usize::midpoint(first, last),
            error: 0.0,
        };
        for at in first + 1..last {
            let error = block[at].off(&block[first], &block[last]);
            if error > span.error {
                (span.worst, span.error) = (at, error);
            }
        }
        span
    };
    let mut kept = vec![0];
    for at in 1..block.len() {
        if jumped(&block[at - 1], &block[at]) {
            kept.extend([at - 1, at]);
        }
    }
    kept.push(block.len() - 1);
    kept.dedup();
    let mut spans: Vec<Span> = kept.windows(2).map(|two| span(two[0], two[1])).collect();
    while kept.len() < KEPT {
        // The one farthest off, or the longest when none is.
        let next = (0..spans.len()).max_by(|&a, &b| {
            let long = |span: &Span| span.ends.1 - span.ends.0;
            let (a, b) = (&spans[a], &spans[b]);
            a.error.total_cmp(&b.error).then(long(a).cmp(&long(b)))
        });
        let Some(next) = next else { break };
        let Span { ends, worst, .. } = spans.swap_remove(next);
        kept.push(worst);
        spans.extend([span(ends.0, worst), span(worst, ends.1)]);
    }
    let error = if kept.len() > KEPT {
        f64::INFINITY
    } else {
        spans.iter().map(|span| span.error).fold(0.0, f64::max)
    };
    kept.sort_unstable();
    kept.truncate(KEPT);
    (kept.into_iter().map(|at| block[at]).collect(), error)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second in nanoseconds.
    const SECOND: i64 = 1_000_000_000;
    /// All of the Earth, many times around.
    const ALL: Bounds = Bounds {
        low: [-90.0, -1e9],
        high: [90.0, 1e9],
    };

    /// Four hours of a low orbit after a climb, a place every tenth of a
    /// second, longitudes within 180 degrees as a receiver gives them.
    fn orbit() -> Vec<Fix> {
        (0..144_000_i32)
            .map(|step| {
                let seconds = f64::from(step) / 10.0;
                let turn = seconds * 360.0 / 5_560.0 * (seconds / 500.0).min(1.0);
                let around = turn.to_radians();
                let tilt = 51.6_f64.to_radians();
                let latitude = (around.sin() * tilt.sin()).asin().to_degrees();
                let east = (around.sin() * tilt.cos()).atan2(around.cos());
                let longitude = east.to_degrees() - seconds / 240.0 - 80.6;
                Fix {
                    time: i64::from(step) * SECOND / 10,
                    latitude,
                    longitude: (longitude + 180.0).rem_euclid(360.0) - 180.0,
                    altitude: 400_000.0 * (seconds / 500.0).min(1.0),
                }
            })
            .collect()
    }

    /// The track of `fixes`.
    fn track(fixes: &[Fix]) -> Track {
        let mut track = Track::default();
        for fix in fixes {
            track.push(*fix);
        }
        track
    }

    /// How far `lines` are from `fixes`, each at its time, degrees at most;
    /// places outside of every line are counted.
    fn farthest(lines: &[Vec<Fix>], fixes: &[Fix]) -> (f64, usize) {
        let (mut most, mut missed) = (0.0_f64, 0);
        for fix in fixes {
            let line = lines
                .iter()
                .find(|line| line[0].time <= fix.time && fix.time <= line[line.len() - 1].time);
            let Some(line) = line else {
                missed += 1;
                continue;
            };
            let next = line.partition_point(|other| other.time < fix.time);
            let on = line[next.max(1) - 1].toward(&line[next.max(1).min(line.len() - 1)], fix.time);
            let east = (on.longitude - fix.longitude + 180.0).rem_euclid(360.0) - 180.0;
            let up = (on.altitude - fix.altitude) / DEGREE;
            most = most.max((on.latitude - fix.latitude).hypot(east).hypot(up));
        }
        (most, missed)
    }

    #[test]
    fn a_long_flight_is_drawn_from_few_places_as_exactly_as_asked() {
        let fixes = orbit();
        let track = track(&fixes);
        let kept: usize = track.levels.iter().map(|level| level.fixes.len()).sum();
        assert!(kept < fixes.len() / 3, "{kept} of {}", fixes.len());
        let mut before = usize::MAX;
        for error in [1e-5, 1e-3, 0.02, 0.2] {
            let seen = Seen {
                bounds: ALL,
                exact: Exact::Even(error),
                since: 0,
                until: None,
            };
            let lines = track.lines(&seen);
            assert_eq!(lines.len(), 1, "one line, over the date line too");
            let (most, missed) = farthest(&lines, &fixes);
            assert_eq!(missed, 0);
            assert!(most <= error + FINEST, "{most} for {error}");
            let points = lines[0].len();
            assert!(points <= before, "{points} for {error}");
            before = points;
        }
        assert!(before < 600, "{before} places for the whole Earth");
    }

    #[test]
    fn what_is_near_an_eye_is_drawn_more_exactly_than_what_is_far() {
        let fixes = orbit();
        let track = track(&fixes);
        // Beside the vehicle 100 s after it left, one part in 2 000 off.
        let eye = Fix {
            altitude: fixes[1_000].altitude + 200.0,
            ..fixes[1_000]
        };
        let share = 5e-4;
        let seen = Seen {
            bounds: ALL,
            exact: Exact::From { eye, share },
            since: 0,
            until: None,
        };
        let lines = track.lines(&seen);
        assert_eq!(lines.len(), 1);
        let points = lines[0].len();
        assert!(points < 3_000, "{points} places");
        let (close, _) = farthest(&lines, &fixes[990..1_010]);
        assert!(close <= FINEST * 2.0, "{close} beside the eye");
        let (all, missed) = farthest(&lines, &fixes);
        assert_eq!(missed, 0);
        assert!(all > 1e-3 && all < 180.0 * share, "{all} at most");
    }

    #[test]
    fn a_way_still_flown_ends_at_the_vehicle_and_stays_as_it_was_behind_it() {
        // An ascent that turns over, 50 places a second, which arrive ten at a
        // time; the vehicle is shown a moment behind them, 60 times a second.
        let at = |ms: i64| {
            let seconds = ms as f64 / 1_000.0;
            Fix {
                time: ms * 1_000_000,
                latitude: 28.5 + 12.0 * seconds.powi(2) / DEGREE,
                longitude: -80.6 + 3.0 * seconds.powi(2) / DEGREE,
                altitude: 4.0 * seconds.powi(2) + 50.0 * (seconds / 7.0).sin(),
            }
        };
        let mut track = Track::default();
        let mut next = 0;
        for frame in 0..6_000_i64 {
            let now = 500 + frame * 1_000 / 60;
            while next <= now / 200 * 200 {
                track.push(at(next));
                next += 20;
            }
            let shown = now - 250;
            let from = at(shown / 20 * 20);
            let end = from.toward(&at(shown / 20 * 20 + 20), shown * 1_000_000);
            let seen = |exact| Seen {
                bounds: ALL,
                exact,
                since: 0,
                until: Some(end),
            };
            let near = track.lines(&seen(Exact::From {
                eye: end,
                share: 1e-3,
            }));
            for lines in [near.clone(), track.lines(&seen(Exact::Even(1e-3)))] {
                assert_eq!(lines.len(), 1, "at {shown}");
                assert_eq!(lines[0].last(), Some(&end), "at {shown}");
                let times = lines[0].windows(2);
                assert!(times.clone().all(|two| two[0].time < two[1].time));
            }
            // The last two seconds of it, right behind the vehicle.
            let first = (shown - 2_000).max(0) / 20 * 20;
            let behind: Vec<Fix> = (first..shown).step_by(20).map(at).collect();
            let (off, missed) = farthest(&near, &behind);
            assert_eq!(missed, 0, "at {shown}");
            assert!(off <= 1e-9, "{off} at {shown}");
        }
    }

    #[test]
    fn only_what_is_in_sight_is_drawn() {
        let fixes = orbit();
        let track = track(&fixes);
        let bounds = Bounds {
            low: [-1.0, -82.0],
            high: [2.0, -79.0],
        };
        let seen = Seen {
            bounds,
            exact: Exact::Even(1e-5),
            since: 0,
            until: None,
        };
        let lines = track.lines(&seen);
        let points: usize = lines.iter().map(Vec::len).sum();
        assert!(points < 1_000, "{points}");
        // Every place in sight is on a line.
        let inside: Vec<Fix> = fixes
            .iter()
            .filter(|fix| Bounds::of(fix).meets(&bounds) && fix.time < 500 * SECOND)
            .copied()
            .collect();
        assert!(inside.len() > 100);
        let (most, missed) = farthest(&lines, &inside);
        assert_eq!(missed, 0);
        assert!(most <= 1e-5 + FINEST, "{most}");
    }

    #[test]
    fn a_jump_is_not_joined_at_any_level() {
        // No fix yet, then the pad; and later a part that was left out.
        let mut fixes = orbit();
        for fix in &mut fixes[..200] {
            (fix.latitude, fix.longitude) = (0.0, 0.0);
        }
        for fix in &mut fixes[90_000..] {
            fix.time += SECOND;
            fix.longitude -= 90.0;
        }
        let track = track(&fixes);
        for error in [1e-5, 0.2, 10.0] {
            let seen = Seen {
                bounds: ALL,
                exact: Exact::Even(error),
                since: 0,
                until: None,
            };
            let lines = track.lines(&seen);
            assert_eq!(lines.len(), 3, "{error}");
            assert_eq!(lines[1][0].time, fixes[200].time);
            assert_eq!(lines[2][0].time, fixes[90_000].time);
        }
    }

    #[test]
    fn what_is_forgotten_is_gone_and_the_rest_is_whole() {
        let fixes = orbit();
        let mut track = Track::default();
        let window = 2_000 * SECOND;
        let mut most = 0;
        for fix in &fixes {
            track.push(*fix);
            track.forget_before(fix.time - window);
            most = most.max(track.levels.iter().map(|level| level.fixes.len()).sum());
        }
        let end = fixes[fixes.len() - 1].time;
        let seen = Seen {
            bounds: ALL,
            exact: Exact::Even(1e-4),
            since: end - window,
            until: None,
        };
        let lines = track.lines(&seen);
        assert_eq!(lines.len(), 1);
        assert!(lines[0][0].time >= end - window);
        let since = lines[0][0].time;
        assert!(
            since < end - window + 40 * SECOND,
            "from the start of the window"
        );
        let held: Vec<Fix> = fixes.iter().filter(|f| f.time >= since).copied().collect();
        let (off, missed) = farthest(&lines, &held);
        assert_eq!(missed, 0);
        assert!(off <= 1e-4 + FINEST, "{off}");
        assert!(most < fixes.len() / 10, "{most} places held");
    }

    #[test]
    fn a_vehicle_that_stands_still_costs_little_and_leaves_in_time() {
        let mut fixes: Vec<Fix> = (0..60_000)
            .map(|step| Fix {
                time: step * SECOND / 50,
                latitude: 28.6,
                longitude: -80.6,
                altitude: 0.0,
            })
            .collect();
        for step in 1..=100_i32 {
            let last = fixes[fixes.len() - 1];
            fixes.push(Fix {
                time: last.time + SECOND / 50,
                latitude: 28.6 + f64::from(step * step) * 1e-7,
                longitude: -80.6,
                altitude: 0.0,
            });
        }
        let track = track(&fixes);
        assert!(track.levels[0].fixes.len() < 2_100);
        let seen = Seen {
            bounds: ALL,
            exact: Exact::Even(1e-3),
            since: 0,
            until: None,
        };
        let (most, _) = farthest(&track.lines(&seen), &fixes);
        assert!(most <= 1e-3 + FINEST, "{most}");
    }

    #[test]
    fn places_that_are_not_on_the_earth_are_left_out() {
        let mut track = Track::default();
        let at = |time, latitude, longitude| Fix {
            time,
            latitude,
            longitude,
            altitude: 0.0,
        };
        track.push(at(0, f64::NAN, 0.0));
        track.push(at(1, 91.0, 0.0));
        track.push(at(2, 0.0, f64::INFINITY));
        assert_eq!(track.bounds(), None);
        assert_eq!(track.newest(), None);
        track.push(at(3, 10.0, 179.9));
        track.push(at(SECOND, 10.0, -179.99));
        let bounds = track.bounds().unwrap();
        assert!((bounds.high[1] - 180.01).abs() < 1e-9, "{bounds:?}");
    }
}
