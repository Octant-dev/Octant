//! # Readouts Sheet
//!
//! The one layout all cards of a readouts view share: how many stand side by
//! side, how large each is, and where in it the title, the value, the bar and
//! the lines under them go. Sizes in, rectangles out: nothing here draws or
//! measures a text.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/sheet.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Sheet::new`] | fn | the layout for a number of cards in an area |
//! | [`Sheet::cell`], [`Sheet::height`] | fn | where a card is, and how high all of them are |
//! | [`Sheet::parts`] | fn | where the parts of a card are |
//! | [`Foot`] | enum | what is under the value: the path and the time, the time, or nothing |
//! | [`MIN_SCALE`], [`MAX_SCALE`] | const | the least and the greatest scale of a card |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui`'s rectangles |
//! | Used by | [`super`] |
//!
//! ## Design
//!
//! **One layout for all.** A card laid out by itself differs from the one beside
//! it, and parts laid out by themselves run into each other as soon as a card is
//! short. So the sheet is made once for a view: every card has the same size, the
//! same scale and its parts at the same places.
//!
//! **Room is given, not hoped for.** The heights of all parts are known at scale
//! 1 ([`needed`]). A card is drawn at full size when it is 400 points wide and
//! holds them; a smaller one is drawn smaller, down to 0.85. Shorter still, it
//! gives up its channel's path, then the time of its sample, and only then gets
//! smaller again, down to 0.7. A larger one grows with the smaller of its width
//! over 400 and its height over 166 points, up to 2.
//!
//! **As many side by side as look best.** Of all ways to lay the cards out, the
//! one with the largest cards wins, and everything that is drawn at full size is
//! as good as anything larger. Of equals the one with the fewest empty places
//! wins, then the one nearest to three side by side. Cards that would not fit at
//! the least scale keep it, and the view scrolls.
//!
//! **Whole pixels.** A card's size is a whole number of pixels, so every line
//! between two cards is sharp and no card is wider than another.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// Least scale of a card: its smallest letters are 7 points high.
pub(crate) const MIN_SCALE: f32 = 0.7;
/// Greatest scale of a card: larger ones keep their letters.
pub(crate) const MAX_SCALE: f32 = 2.0;
/// The scale down to which a card keeps every line.
const GOOD_SCALE: f32 = 0.85;
/// Width of a card drawn at full size.
const FULL_WIDTH: f32 = 400.0;
/// Height of a card drawn at full size with air around its value: beyond it a
/// card grows.
const AIRY_HEIGHT: f32 = 166.0;
/// Least width of a card, unless it is alone in its row.
const MIN_WIDTH: f32 = 160.0;
/// The number of cards side by side that is chosen among equals.
const USUAL: usize = 3;

/// From a card's edge to what it holds, at full size.
const PADDING: egui::Vec2 = egui::vec2(12.0, 10.0);
/// Height of the title's line, at full size.
const HEAD: f32 = 18.0;
/// Height of the value's line, at full size.
const VALUE: f32 = 40.0;
/// From the value's line to the bar under it, at full size.
const BAR_GAP: f32 = 6.0;
/// Height of a bar, at full size.
const BAR: f32 = 9.0;
/// Height of a line under the value, at full size.
const LINE: f32 = 14.0;
/// Least space over and under the value, at full size.
const GAP: f32 = 4.0;

/// What a card shows under its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Foot {
    /// The channel's path and the time of the sample.
    PathAndTime,
    /// The time of the sample.
    Time,
    /// Nothing.
    Nothing,
}

impl Foot {
    /// All, the fullest first.
    const ALL: [Self; 3] = [Self::PathAndTime, Self::Time, Self::Nothing];

    /// How many lines it has.
    const fn lines(self) -> f32 {
        match self {
            Self::PathAndTime => 2.0,
            Self::Time => 1.0,
            Self::Nothing => 0.0,
        }
    }

    /// What a card with it is worth beside one with every line.
    const fn worth(self) -> f32 {
        match self {
            Self::PathAndTime => 1.0,
            Self::Time => 0.95,
            Self::Nothing => 0.85,
        }
    }
}

/// How high a card's parts are with this `foot` at full size, with a bar when
/// the view has `bars`.
fn needed(foot: Foot, bars: bool) -> f32 {
    let bar = if bars { BAR_GAP + BAR } else { 0.0 };
    let lines = foot.lines() * LINE;
    let under = if lines > 0.0 { GAP + lines } else { 0.0 };
    2.0 * PADDING.y + HEAD + GAP + VALUE + bar + under
}

/// The scale a card of `size` is drawn at and what it shows under its value.
/// The first scale is the one its room asks for, which may be below the least.
fn fit(size: egui::Vec2, bars: bool) -> (f32, f32, Foot) {
    let wide = size.x / FULL_WIDTH;
    let high = |foot: Foot| size.y / needed(foot, bars);
    let enough = GOOD_SCALE.min(wide).max(MIN_SCALE);
    let foot = Foot::ALL.into_iter().find(|foot| high(*foot) >= enough);
    let foot = foot.unwrap_or(Foot::Nothing);
    let grown = wide.min(size.y / AIRY_HEIGHT);
    let asked = wide.min(high(foot)).min(1.0).max(grown);
    (asked, asked.clamp(MIN_SCALE, MAX_SCALE), foot)
}

/// Returns `count` as a length.
fn length(count: usize) -> f32 {
    count as f32
}

/// Where the parts of a card are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Parts {
    /// All of them.
    pub(crate) content: egui::Rect,
    /// The title.
    pub(crate) head: egui::Rect,
    /// All that is between the title and the lines under the value.
    pub(crate) band: egui::Rect,
    /// The value.
    pub(crate) value: egui::Rect,
    /// The bar, in a view that has some.
    pub(crate) bar: Option<egui::Rect>,
    /// The channel's path.
    pub(crate) path: Option<egui::Rect>,
    /// The time of the sample.
    pub(crate) time: Option<egui::Rect>,
}

/// The layout of a view's cards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sheet {
    /// How many stand side by side.
    pub(crate) columns: usize,
    /// How many rows there are.
    pub(crate) rows: usize,
    /// The size of each card.
    pub(crate) card: egui::Vec2,
    /// The scale every part of every card is drawn at.
    pub(crate) scale: f32,
    /// What each shows under its value.
    pub(crate) foot: Foot,
    /// Whether each has room for a bar.
    bars: bool,
}

impl Sheet {
    /// Lays out `count` cards in an area of `size`, with room for a bar in each
    /// when the view has `bars`, on a screen with so many `pixels` for a point.
    pub(crate) fn new(count: usize, size: egui::Vec2, bars: bool, pixels: f32) -> Self {
        let count = count.max(1);
        let pixels = if pixels > 0.0 { pixels } else { 1.0 };
        let least = (needed(Foot::Nothing, bars) * MIN_SCALE * pixels).ceil() / pixels;
        let size = size.max(egui::Vec2::ZERO);
        let lay = |columns: usize| {
            let rows = count.div_ceil(columns);
            let whole = |length: f32| (length * pixels).floor() / pixels;
            let high = whole(size.y / length(rows));
            let card = egui::vec2(whole(size.x / length(columns)), high.max(least));
            let (asked, scale, foot) = fit(card, bars);
            let sheet = Self {
                columns,
                rows,
                card,
                scale,
                foot,
                bars,
            };
            // Twentieths: what differs less looks the same.
            #[allow(clippy::cast_possible_truncation, reason = "at most 20")]
            let worth = (asked.min(1.0) * foot.worth() * 20.0).round() as i32;
            let empty = columns * rows - count;
            let unusual = columns.abs_diff(USUAL);
            let order = (high < least, -worth, empty, unusual, rows);
            (order, sheet)
        };
        let fits = |columns: &usize| *columns == 1 || size.x / length(*columns) >= MIN_WIDTH;
        let ways = (1..=count).take_while(fits).map(lay);
        let best = ways.min_by_key(|(order, _)| *order);
        best.map_or_else(|| lay(1).1, |(_, sheet)| sheet)
    }

    /// How high all rows are.
    pub(crate) fn height(&self) -> f32 {
        self.card.y * length(self.rows)
    }

    /// Where the card with this `index` is when the first begins at `origin`.
    pub(crate) fn cell(&self, origin: egui::Pos2, index: usize) -> egui::Rect {
        let (column, row) = (index % self.columns, index / self.columns);
        let from = egui::vec2(self.card.x * length(column), self.card.y * length(row));
        egui::Rect::from_min_size(origin + from, self.card)
    }

    /// Where the parts of the card in `cell` are; `None` when it has no room
    /// inside its edge.
    pub(crate) fn parts(&self, cell: egui::Rect) -> Option<Parts> {
        let content = cell.shrink2(PADDING * self.scale);
        if !content.is_positive() {
            return None;
        }
        let across = |top: f32, height: f32| {
            egui::Rect::from_x_y_ranges(content.x_range(), top..=top + height)
        };
        let head = across(content.top(), HEAD * self.scale);
        let line = LINE * self.scale;
        // From the bottom up: the time, then the path over it.
        let nth = |number: f32| across(content.bottom() - number * line, line);
        let (path, time) = match self.foot {
            Foot::PathAndTime => (Some(nth(2.0)), Some(nth(1.0))),
            Foot::Time => (None, Some(nth(1.0))),
            Foot::Nothing => (None, None),
        };
        let gap = GAP * self.scale;
        let under = path.or(time);
        let bottom = under.map_or(content.bottom(), |line| line.top() - gap);
        let top = head.bottom() + gap;
        let band = across(top, (bottom - top).max(0.0));
        let (value, below) = (VALUE * self.scale, BAR_GAP * self.scale);
        let bar = if self.bars { BAR * self.scale } else { 0.0 };
        let block = if self.bars {
            value + below + bar
        } else {
            value
        };
        let first = (band.center().y - block / 2.0).max(band.top());
        let value = across(first, value);
        Some(Parts {
            content,
            head,
            band,
            value,
            bar: self.bars.then(|| across(value.bottom() + below, bar)),
            path,
            time,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of a card from the top down.
    fn down(parts: &Parts) -> Vec<egui::Rect> {
        let some = [Some(parts.head), Some(parts.value), parts.bar];
        let some = some.into_iter().chain([parts.path, parts.time]);
        some.flatten().collect()
    }

    /// Widths and heights of views from a sliver to a whole 4K screen.
    fn areas() -> impl Iterator<Item = egui::Vec2> {
        let widths = (1..=26_u16).map(|step| f32::from(step) * 97.3);
        widths.flat_map(|x| (1..=30_u16).map(move |step| egui::vec2(x, f32::from(step) * 47.7)))
    }

    #[test]
    fn no_part_of_a_card_ever_runs_into_another() {
        for area in areas() {
            for count in 1..=24 {
                for bars in [false, true] {
                    let sheet = Sheet::new(count, area, bars, 1.5);
                    let Some(parts) = sheet.parts(sheet.cell(egui::Pos2::ZERO, 0)) else {
                        continue;
                    };
                    let what = format!("{count} in {area:?}: {sheet:?} {parts:?}");
                    let parts_down = down(&parts);
                    for two in parts_down.windows(2) {
                        assert!(two[0].bottom() <= two[1].top() + 0.02, "{what}");
                    }
                    for part in &parts_down {
                        assert!(parts.content.expand(0.02).contains_rect(*part), "{what}");
                    }
                    assert!(parts.band.expand(0.02).contains_rect(parts.value), "{what}");
                }
            }
        }
    }

    #[test]
    fn every_card_has_the_same_size_and_is_beside_the_next() {
        for area in areas() {
            for count in [1, 2, 5, 8, 13] {
                let sheet = Sheet::new(count, area, true, 1.5);
                let cells: Vec<_> = (0..count)
                    .map(|index| sheet.cell(egui::pos2(10.0, 20.0), index))
                    .collect();
                for (index, cell) in cells.iter().enumerate() {
                    assert!((cell.size() - sheet.card).length() < 0.01, "{sheet:?}");
                    let right = 10.0 + area.x + 0.02;
                    assert!(cell.right() <= right, "{sheet:?} in {area:?}");
                    let others = cells.iter().skip(index + 1);
                    let over = |other: &egui::Rect| cell.shrink(0.05).intersects(*other);
                    assert!(!others.clone().any(over), "{sheet:?}");
                }
                // Whole pixels, one and a half for each point.
                for side in [sheet.card.x * 1.5, sheet.card.y * 1.5] {
                    assert!((side - side.round()).abs() < 0.01, "{sheet:?}");
                }
            }
        }
    }

    #[test]
    fn eight_cards_in_a_low_wide_view_stand_four_by_two_at_a_readable_size() {
        // As reported on 2026-12-23: three by three they were 80 points high.
        let sheet = Sheet::new(8, egui::vec2(1_910.0, 240.0), true, 1.5);
        assert_eq!((sheet.columns, sheet.rows), (4, 2));
        assert_eq!(sheet.foot, Foot::PathAndTime);
        assert!(sheet.scale > 0.9, "{sheet:?}");
    }

    #[test]
    fn cards_with_room_stand_three_side_by_side_and_leave_few_places_empty() {
        let grid = |count: usize| {
            let sheet = Sheet::new(count, egui::vec2(1_240.0, 540.0), false, 1.0);
            (sheet.columns, sheet.rows)
        };
        assert_eq!(grid(1), (1, 1));
        assert_eq!(grid(2), (2, 1));
        assert_eq!(grid(3), (3, 1));
        assert_eq!(grid(4), (2, 2));
        assert_eq!(grid(5), (3, 2));
        assert_eq!(grid(6), (3, 2));
        assert_eq!(grid(9), (3, 3));
        assert_eq!(grid(0), (1, 1));
    }

    #[test]
    fn a_card_is_full_size_from_400_by_129_and_grows_beyond_166() {
        let scale = |x: f32, y: f32| fit(egui::vec2(x, y), true).1;
        assert!((scale(400.0, 166.0) - 1.0).abs() < 1e-6);
        assert!((scale(400.0, 129.0) - 1.0).abs() < 1e-6);
        // Narrow, and tall: the width rules.
        assert!((scale(320.0, 310.0) - 0.8).abs() < 1e-6);
        assert!((scale(640.0, 600.0) - 1.6).abs() < 1e-6);
        assert!((scale(4_000.0, 4_000.0) - MAX_SCALE).abs() < 1e-6);
        assert!((scale(10.0, 10.0) - MIN_SCALE).abs() < 1e-6);
    }

    #[test]
    fn a_shorter_card_gives_up_the_path_then_the_time() {
        let foot = |high: f32| fit(egui::vec2(500.0, high), true).2;
        assert_eq!(foot(112.0), Foot::PathAndTime);
        assert_eq!(foot(105.0), Foot::Time);
        assert_eq!(foot(90.0), Foot::Nothing);
    }

    #[test]
    fn cards_without_room_keep_the_least_size_and_the_view_scrolls() {
        let area = egui::vec2(500.0, 120.0);
        let sheet = Sheet::new(24, area, true, 1.0);
        assert!(sheet.height() > area.y);
        assert!((sheet.scale - MIN_SCALE).abs() < 0.01, "{sheet:?}");
        assert!(sheet.card.y >= 67.9, "{sheet:?}");
        // With room for all none scrolls.
        let sheet = Sheet::new(24, egui::vec2(1_900.0, 900.0), true, 1.0);
        assert!(sheet.height() <= 900.0);
    }
}
