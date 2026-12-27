//! # XY Pairs
//!
//! The pairs an XY view draws, worked out a few milliseconds at a time. For
//! each Y channel the pairs of X and Y over the view's time are walked once
//! ([`octant_origin::compute::PairCursor`], the pairing a difference uses too):
//! each is counted into a grid of pixels, and kept as a point while there are
//! no more than [`POINT_LIMIT`] of them. A view that has the result of the last
//! walk draws it while the next one is done, so a pan or a resize never waits
//! for the frame that has all of 10 million pairs.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/pairs.rs` | UI views | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Work`] | struct | what a view holds between frames: the walk in hand and the last result |
//! | [`Work::generation`], [`Work::result`] | fn | how many answers there have been, and the last |
//! | [`Work::advance`] | fn | does up to a budget of work for a [`Request`], and says whether more is to do |
//! | [`Loaded`] | struct | a channel of the view and the offset of its source |
//! | [`Request`], [`Key`] | struct | what is asked for, and what the answer was for |
//! | [`Computed`], [`Column`], [`Density`], [`Point`] | struct | the answer: for each Y its pairs counted into a grid, and as points when there are few |
//! | [`Fit`] | struct | the values at the edges of the plot's area; see `fit` in `ui::views::xy` |
//! | [`cell`] | fn | the grid cell a pair falls in |
//! | [`POINT_LIMIT`], [`SLICE`] | const | 100 000 pairs; 4 ms of work in a frame |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::compute::PairCursor`]; [`crate::state::align`] |
//! | Used by | [`super`] (the XY view) |
//!
//! ## Design
//!
//! - **Counted, never sampled.** Every pair goes into the grid, so the counts
//!   add up to the pairs in range (a pair with a value that is not finite is
//!   counted apart in [`Column::off_grid`]). The grid is one count for each
//!   pixel of the plot area, so a density is exact at the resolution it is shown.
//! - **Points while few.** Up to [`POINT_LIMIT`] pairs are kept as points,
//!   and the points are dropped when there are more.
//! - **A few milliseconds a frame.** The walk is done in chunks of
//!   [`CHUNK`] samples until [`SLICE`] has passed; what is left is done on the
//!   next frames. The walk is not on another thread because a channel's data is
//!   not shared: a thread would need a copy of up to 10 million samples at each
//!   pan. A pass over 200 000 samples fits in one slice.
//! - **One answer for one question.** The [`Key`] has what the answer depends
//!   on: the channels, the shown range, the offsets, how many samples they have,
//!   the values at the edges and the grid. A different key starts again; the
//!   same key as the last answer needs nothing.
//! - **Live data does not start it again.** New samples come with every frame,
//!   so a walk that takes more than one would never end. When they are all that
//!   changed, the walk in hand is ended first, and the next one has them.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::align;
use octant_origin::compute::PairCursor;
use octant_origin::{Channel, ChannelId, TimeRange};
use std::time::{Duration, Instant};

/// Most pairs kept as points; more are drawn as a density.
pub(crate) const POINT_LIMIT: usize = 100_000;
/// The most work done for a view in one frame.
pub(crate) const SLICE: Duration = Duration::from_millis(4);
/// Samples walked between two looks at the clock.
const CHUNK: usize = 8_192;
/// Most cells along one side of a grid.
pub(crate) const MAX_SIDE: usize = 4_096;

/// The values at the edges of the plot's area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fit {
    /// The X values at the left and the right edge.
    pub(crate) x: (f64, f64),
    /// The Y values at the bottom and the top edge.
    pub(crate) y: (f64, f64),
}

impl Fit {
    /// Returns the fit as bits, to compare and hash exactly.
    fn bits(self) -> [u64; 4] {
        [
            self.x.0.to_bits(),
            self.x.1.to_bits(),
            self.y.0.to_bits(),
            self.y.1.to_bits(),
        ]
    }
}

/// A pair kept as a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Point {
    /// The value of X.
    pub(crate) x: f64,
    /// The value of Y.
    pub(crate) y: f64,
    /// The index of the pair's sample in X.
    pub(crate) index: usize,
}

/// Counts of pairs, one for each cell of a grid of pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Density {
    /// Cells across.
    pub(crate) width: usize,
    /// Cells down; the top row is the greatest Y.
    pub(crate) height: usize,
    /// The count of each cell, row by row from the top left.
    pub(crate) counts: Vec<u32>,
    /// The greatest count.
    pub(crate) most: u32,
}

/// What the walk of one Y found.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Column {
    /// The pairs as points, when there are no more than [`POINT_LIMIT`].
    pub(crate) points: Option<Vec<Point>>,
    /// The pairs counted into cells.
    pub(crate) density: Density,
    /// How many pairs there are in range.
    pub(crate) pairs: u64,
    /// How many of them have a value that is not finite, and so are in no cell.
    pub(crate) off_grid: u64,
}

impl Column {
    /// Returns the sum of the counts of the cells: with [`Column::off_grid`],
    /// the pairs.
    #[cfg(test)]
    pub(crate) fn counted(&self) -> u64 {
        self.density
            .counts
            .iter()
            .map(|count| u64::from(*count))
            .sum()
    }
}

/// What an answer depends on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    /// The X channel, then the Y channels.
    channels: Vec<ChannelId>,
    /// How many samples each has.
    lens: Vec<usize>,
    /// The time of the first sample of each, in nanoseconds: another once live
    /// data lets go of its oldest samples.
    firsts: Vec<Option<i64>>,
    /// How far the views show each from its own times.
    offsets: Vec<i64>,
    /// The shown range, in nanoseconds.
    range: (i64, i64),
    /// The fit, as bits.
    fit: [u64; 4],
    /// The grid's size.
    grid: (usize, usize),
}

impl Key {
    /// Returns the X channel.
    pub(crate) fn x(&self) -> Option<&ChannelId> {
        self.channels.first()
    }

    /// Returns the Y channels.
    pub(crate) fn ys(&self) -> &[ChannelId] {
        self.channels.get(1..).unwrap_or_default()
    }

    /// Whether this asks for what `begun` does with only newer samples at the
    /// end: a walk begun for that one still finds true pairs.
    fn goes_on_from(&self, begun: &Self) -> bool {
        let grew = self.lens.iter().zip(&begun.lens);
        let same = self.channels == begun.channels
            && self.firsts == begun.firsts
            && self.offsets == begun.offsets
            && self.fit == begun.fit
            && self.grid == begun.grid;
        same && grew.clone().all(|(now, then)| now >= then) && self.lens != begun.lens
    }
}

/// A channel of the view that is open.
#[derive(Clone, Copy)]
pub(crate) struct Loaded<'a> {
    /// Its id.
    pub(crate) id: &'a ChannelId,
    /// Its samples.
    pub(crate) channel: &'a Channel,
    /// How far the views show its source from its own times, in nanoseconds.
    pub(crate) offset: i64,
}

/// What is asked for.
pub(crate) struct Request<'a> {
    /// The X channel.
    pub(crate) x: Loaded<'a>,
    /// The Y channels.
    pub(crate) ys: &'a [Loaded<'a>],
    /// The time shown.
    pub(crate) range: TimeRange,
    /// The values at the edges.
    pub(crate) fit: Fit,
    /// The size of the grid.
    pub(crate) grid: (usize, usize),
}

impl Request<'_> {
    /// Returns the key of the answer to this.
    pub(crate) fn key(&self) -> Key {
        let loaded = std::iter::once(&self.x).chain(self.ys);
        let channels = loaded.clone().map(|loaded| loaded.channel);
        let first = |channel: &Channel| channel.times().first().map(|time| time.as_nanos());
        Key {
            channels: loaded.clone().map(|loaded| loaded.id.clone()).collect(),
            lens: channels.clone().map(Channel::len).collect(),
            firsts: channels.map(first).collect(),
            offsets: loaded.map(|loaded| loaded.offset).collect(),
            range: (self.range.start().as_nanos(), self.range.end().as_nanos()),
            fit: self.fit.bits(),
            grid: self.grid,
        }
    }
}

/// An answer: for each Y, what its walk found.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Computed {
    /// What it was an answer to.
    pub(crate) key: Key,
    /// The values at the edges it was counted over.
    pub(crate) fit: Fit,
    /// The columns, in the order of the Y channels.
    pub(crate) columns: Vec<Column>,
}

/// A walk begun and not done.
struct Job {
    /// What it answers.
    key: Key,
    /// The Y being walked.
    which: usize,
    /// Where the walk is.
    cursor: PairCursor,
    /// What it has found of this Y.
    building: Builder,
    /// The Y channels done.
    done: Vec<Column>,
}

/// What a walk has found so far.
struct Builder {
    /// The points, until there are too many.
    points: Option<Vec<Point>>,
    /// The cells.
    counts: Vec<u32>,
    /// The greatest count.
    most: u32,
    /// The pairs.
    pairs: u64,
    /// The pairs with a value that is not finite.
    off_grid: u64,
}

impl Builder {
    /// Returns an empty builder for a grid of `grid` cells.
    fn new(grid: (usize, usize)) -> Self {
        Self {
            points: Some(Vec::new()),
            counts: vec![0; grid.0 * grid.1],
            most: 0,
            pairs: 0,
            off_grid: 0,
        }
    }

    /// Takes in one pair.
    fn add(&mut self, fit: &Fit, grid: (usize, usize), point: Point) {
        self.pairs += 1;
        if let Some(points) = &mut self.points {
            if points.len() < POINT_LIMIT {
                points.push(point);
            } else {
                self.points = None;
            }
        }
        match cell(fit, grid, point.x, point.y) {
            Some((column, row)) => {
                let count = &mut self.counts[row * grid.0 + column];
                *count = count.saturating_add(1);
                self.most = self.most.max(*count);
            }
            None => self.off_grid += 1,
        }
    }

    /// Returns what was found.
    fn finish(self, grid: (usize, usize)) -> Column {
        Column {
            points: self.points,
            density: Density {
                width: grid.0,
                height: grid.1,
                counts: self.counts,
                most: self.most,
            },
            pairs: self.pairs,
            off_grid: self.off_grid,
        }
    }
}

/// Returns the cell, as column and row from the top left, that the pair
/// (`x`, `y`) falls in on a grid of `grid` cells covering `fit`; a value
/// beyond an edge falls in the cell at that edge. `None` for a value that is
/// not finite.
pub(crate) fn cell(fit: &Fit, grid: (usize, usize), x: f64, y: f64) -> Option<(usize, usize)> {
    if !(x.is_finite() && y.is_finite()) || grid.0 == 0 || grid.1 == 0 {
        return None;
    }
    let along = |value: f64, (low, high): (f64, f64), cells: usize| {
        let share = ((value - low) / (high - low)).clamp(0.0, 1.0);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a share of a few thousand cells"
        )]
        let at = (share * cells as f64) as usize;
        at.min(cells - 1)
    };
    Some((
        along(x, fit.x, grid.0),
        grid.1 - 1 - along(y, fit.y, grid.1),
    ))
}

/// What a view holds between frames.
#[derive(Default)]
pub(crate) struct Work {
    /// The walk begun.
    job: Option<Job>,
    /// The last answer.
    result: Option<Computed>,
    /// How many answers there have been; a drawing that was made from one
    /// knows by this number that it is out of date.
    generation: u64,
}

impl Work {
    /// Returns how many answers there have been.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns the last answer, whatever it was for.
    pub(crate) fn result(&self) -> Option<&Computed> {
        self.result.as_ref()
    }

    /// Does up to `budget` of the work of answering `request`: nothing when
    /// the last answer is for it, a new walk when the walk in hand is for
    /// something else. A walk is ended all the same when only newer samples
    /// have come since it began, or live data would never see the end of one.
    /// Returns whether there is more to do.
    pub(crate) fn advance(&mut self, request: &Request<'_>, budget: Duration) -> bool {
        let key = request.key();
        if self.result.as_ref().is_some_and(|result| result.key == key) {
            self.job = None;
            return false;
        }
        let goes_on = |job: &Job| job.key == key || key.goes_on_from(&job.key);
        if !self.job.as_ref().is_some_and(goes_on) {
            self.job = Some(Job {
                which: 0,
                cursor: cursor_for(request, 0),
                building: Builder::new(request.grid),
                done: Vec::new(),
                key,
            });
        }
        let begun = Instant::now();
        let Some(mut job) = self.job.take() else {
            return false;
        };
        let x = request.x;
        while let Some(y) = request.ys.get(job.which) {
            let fit = request.fit;
            let grid = request.grid;
            let finished = job
                .cursor
                .run((x.channel, y.channel), CHUNK, |index, xv, yv| {
                    job.building.add(
                        &fit,
                        grid,
                        Point {
                            x: xv,
                            y: yv,
                            index,
                        },
                    );
                });
            if finished {
                let column = std::mem::replace(&mut job.building, Builder::new(request.grid))
                    .finish(request.grid);
                job.done.push(column);
                job.which += 1;
                if job.which < request.ys.len() {
                    job.cursor = cursor_for(request, job.which);
                }
            }
            if job.which >= request.ys.len() {
                self.generation += 1;
                self.result = Some(Computed {
                    key: job.key,
                    fit: request.fit,
                    columns: job.done,
                });
                return false;
            }
            if begun.elapsed() >= budget {
                break;
            }
        }
        self.job = Some(job);
        true
    }
}

/// Returns the cursor at the start of the pairs of the Y channel `which`.
fn cursor_for(request: &Request<'_>, which: usize) -> PairCursor {
    let x = request.x;
    let y = request.ys.get(which).copied().unwrap_or(x);
    let own = align::own_range(&request.range, x.offset);
    PairCursor::new(x.channel, y.channel, y.offset - x.offset, &own)
}
