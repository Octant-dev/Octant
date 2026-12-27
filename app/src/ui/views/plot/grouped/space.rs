//! # Space of a Plot in Lanes
//!
//! Where the parts of a plot in lanes go: a band for each lane, a line for each
//! entry of its legend, and the columns of the legend. Pure functions of the
//! panel's size and of what the parts would like to have.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/grouped/space.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Geometry`], [`geometry`] | struct, fn | where the lanes go: a function of the area and of what they need |
//! | [`Room`] | enum | what one lane needs: a share of the height, or its rows |
//! | [`Columns`], [`columns`] | struct, fn | where the parts of the legend column go |
//! | [`Wants`] | struct | how wide those parts would like to be |
//! | [`curve_margin`], [`legend_lines`] | fn | the air around a lane's curves, and the lines of its legend |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui` (rectangles); [`MARKER`] |
//! | Used by | [`super`], [`super::entries`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::ui::views::plot::legend::MARKER;
use eframe::egui;

/// Space above the lanes, for the caption, the cursor tags and their Δ.
pub(super) const TOP_GUTTER: f32 = 26.0;
/// Space right of the lanes.
pub(super) const RIGHT_GUTTER: f32 = 16.0;
/// Space below the lanes, for the time labels.
pub(super) const BOTTOM_GUTTER: f32 = 28.0;
/// Left edge of the legend entries.
pub(super) const LEGEND_INSET: f32 = 14.0;
/// Height of an on/off or state row.
pub(super) const ROW: f32 = 22.0;
/// Padding above and below a lane's content.
pub(super) const LANE_PAD: f32 = 8.0;
/// Distance from a lane's top to its first legend entry.
pub(super) const LEGEND_FIRST: f32 = 16.0;
/// Distance between legend entries of a number lane.
pub(super) const LEGEND_STEP: f32 = 20.0;
/// The least distance between them, in a short lane.
pub(super) const LEGEND_MIN_STEP: f32 = 13.0;
/// Gap between the marker and the name.
pub(super) const MARKER_GAP: f32 = 6.0;
/// Gap between the names and the values.
pub(super) const NAME_GAP: f32 = 10.0;
/// Gap between the values and the axis labels.
pub(super) const VALUE_GAP: f32 = 12.0;
/// Gap between the axis labels and the lanes' area.
pub(super) const AXIS_GAP: f32 = 8.0;
/// Narrowest a name is shown: under this it is left out rather than cut to
/// an ellipsis alone.
pub(super) const NAME_MIN: f32 = 28.0;
/// The largest share of the panel's width the legend column takes; the names
/// give way first when it is too narrow.
pub(super) const COLUMN_SHARE: f32 = 0.45;
/// Shortest a number lane gets before the plot overflows.
pub(super) const NUMBER_MIN: f32 = 24.0;
/// Space above and below the legend of a number lane as low as it can be.
pub(super) const TIGHT_LANE: f32 = 5.0;
/// Space above and below the rows of a lane in a panel that is too low.
pub(super) const TIGHT_PAD: f32 = 1.0;
/// The share of a low number lane's height left free above its curve, and as
/// much below.
pub(super) const CURVE_MARGIN: f32 = 1.0 / 6.0;

/// Where the parts of a plot in lanes go: a function of the area and of what the
/// lanes need.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Geometry {
    /// The lanes' area, right of the legend column.
    pub(super) body: egui::Rect,
    /// Each lane's band (its separator to the next), top to bottom. All are
    /// inside the body's height: the last may be lower than its rows, and lanes
    /// without a place have none.
    pub(super) bands: Vec<egui::Rect>,
    /// Space above the first row of a lane of rows, and below its last.
    pub(super) pad: f32,
}

/// What a lane needs of the plot's height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Room {
    /// A number lane: an equal share of what the rows leave.
    Share,
    /// A lane of rows, so high together.
    Rows(f32),
}

impl Room {
    /// The height of its rows; none for a number lane.
    fn rows(self) -> Option<f32> {
        match self {
            Self::Share => None,
            Self::Rows(height) => Some(height),
        }
    }
}

/// Returns where `lanes` go in `area`, one under the other, with a legend column
/// `column` wide: the number lanes, whose legends are `deep` lines, share the
/// height that the rows leave. Where they do not fit at [`NUMBER_MIN`] and
/// [`LANE_PAD`], both shrink together as far as the legend allows; what has no
/// place even so is cut off at the body's foot.
pub(super) fn geometry(area: egui::Rect, column: f32, (lanes, deep): (&[Room], usize)) -> Geometry {
    let body = egui::Rect::from_min_max(
        egui::pos2(area.left() + column, area.top() + TOP_GUTTER),
        egui::pos2(
            (area.right() - RIGHT_GUTTER).max(area.left() + column + 1.0),
            (area.bottom() - BOTTOM_GUTTER).max(area.top() + TOP_GUTTER + 1.0),
        ),
    );
    let count = lanes.iter().filter(|room| room.rows().is_none()).count();
    let (numbers, legend) = (count as f32, deep.max(1) as f32);
    // The rows with this space above and below each lane of them.
    let blocks = |pad: f32| {
        let rows = lanes.iter().filter_map(|room| room.rows());
        rows.map(|height| height + 2.0 * pad).sum::<f32>()
    };
    let tight = TIGHT_LANE + LEGEND_MIN_STEP * legend;
    let least = tight.max(NUMBER_MIN);
    let (low, high) = (
        numbers * tight + blocks(TIGHT_PAD),
        numbers * least + blocks(LANE_PAD),
    );
    // How much of the way from the lowest lanes to airy ones there is room for.
    let air = if high > low {
        ((body.height() - low) / (high - low)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let pad = egui::lerp(TIGHT_PAD..=LANE_PAD, air);
    let number = if count == 0 {
        0.0
    } else {
        let shared = (body.height() - blocks(LANE_PAD)) / numbers;
        shared.max(egui::lerp(tight..=least, air))
    };
    let mut bands = Vec::new();
    let mut y = body.top();
    for room in lanes {
        // Less than a line of a lane is no use, except to show one at all.
        let (height, line) = match room {
            Room::Share => (number, LEGEND_MIN_STEP),
            Room::Rows(rows) => (rows + 2.0 * pad, ROW + pad),
        };
        if !bands.is_empty() && y + line.min(height) > body.bottom() + 0.01 {
            break;
        }
        let bottom = (y + height).min(body.bottom());
        bands.push(egui::Rect::from_min_max(
            egui::pos2(area.left(), y),
            egui::pos2(body.right(), bottom),
        ));
        y += height;
    }
    Geometry { body, bands, pad }
}

/// Returns the space left free above the curves of a number lane `height` high,
/// and as much below them: less in a low lane, which needs its height.
pub(super) fn curve_margin(height: f32) -> f32 {
    (height * CURVE_MARGIN).min(LANE_PAD)
}

/// Returns the first line of the legend of a number lane `height` high with
/// `members` channels, from the lane's top, the distance to each next, and how
/// many lines there is room for. They are [`LEGEND_STEP`] apart, closer when the
/// lane is low, never under [`LEGEND_MIN_STEP`], and never leave the lane.
pub(super) fn legend_lines(height: f32, members: usize) -> (f32, f32, usize) {
    let wanted = members.max(1) as f32;
    let step = ((height - LEGEND_FIRST - 2.0) / wanted).clamp(LEGEND_MIN_STEP, LEGEND_STEP);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let fits = ((height - TIGHT_LANE) / step).floor().max(1.0) as usize;
    let below = (members.clamp(1, fits) - 1) as f32 * step;
    (LEGEND_FIRST.min((height - below) / 2.0), step, fits)
}

/// What each part of the legend column would like to be, in points; zero for
/// a part that is switched off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Wants {
    /// The longest name, with its source and chip.
    pub(super) name: f32,
    /// The widest value.
    pub(super) value: f32,
    /// The widest axis label: a lane's tick or a steps row's level.
    pub(super) axis: f32,
    /// Whether a line begins with a value, or with a title, and not a marker.
    pub(super) unmarked: bool,
}

/// Where the parts of the legend column go, left to right: the marker, the
/// names, the values (right-aligned), the axis labels (right-aligned), then
/// the lanes. Each part is drawn clipped to its own range, so nothing in it
/// can reach another part or the lanes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Columns {
    /// Where the marker starts.
    pub(super) marker: f32,
    /// The names, with their sources and chips; empty when they are off or
    /// there is no room.
    pub(super) name: egui::Rangef,
    /// The values; empty when they are off.
    pub(super) value: egui::Rangef,
    /// The axis labels.
    pub(super) axis: egui::Rangef,
    /// From the panel's left edge to the lanes' area.
    pub(super) width: f32,
    /// Whether there are entries at all: with neither names nor values the
    /// column holds only the axis labels, and no markers.
    pub(super) entries: bool,
}

impl Columns {
    /// Returns whether the names show.
    pub(super) fn names(&self) -> bool {
        self.name.span() > 0.0
    }

    /// Returns whether the values show.
    pub(super) fn values(&self) -> bool {
        self.value.span() > 0.0
    }

    /// Where an entry's row ends: after the values, else after the names.
    pub(super) fn entry_end(&self) -> f32 {
        if self.values() {
            self.value.max
        } else if self.names() {
            self.name.max
        } else {
            self.marker + MARKER
        }
    }
}

/// Lays the legend column out from `left` in a panel `width` wide: every
/// part gets what it wants, except the names, which give way (down to
/// [`NAME_MIN`], then not at all) when the column would pass its share of the
/// panel. The values and axis labels are never cut, so numbers stay whole.
pub(super) fn columns(left: f32, width: f32, wants: Wants) -> Columns {
    // With neither names nor values there is nothing to mark: no entries.
    let entries = wants.name > 0.0 || wants.value > 0.0;
    let has_dashes = entries && !wants.unmarked;
    let (marker_room, marker_gap) = if has_dashes {
        (MARKER, MARKER_GAP)
    } else {
        (0.0, 0.0)
    };
    let rest = |name: f32| {
        let mut total = LEGEND_INSET + marker_room;
        if name > 0.0 {
            total += marker_gap + name;
        }
        if wants.value > 0.0 {
            total += NAME_GAP + wants.value;
        }
        total + VALUE_GAP + wants.axis + AXIS_GAP
    };
    let room = (width * COLUMN_SHARE).max(rest(0.0));
    let name = if wants.name > 0.0 {
        let fits = (room - rest(0.0) - marker_gap).min(wants.name);
        if fits >= NAME_MIN.min(wants.name) {
            fits
        } else {
            0.0
        }
    } else {
        0.0
    };
    let marker = left + LEGEND_INSET;
    let mut x = marker + marker_room;
    let name_range = if name > 0.0 {
        x += marker_gap;
        let range = egui::Rangef::new(x, x + name);
        x += name;
        range
    } else {
        egui::Rangef::new(x, x)
    };
    let value_range = if wants.value > 0.0 {
        x += NAME_GAP;
        let range = egui::Rangef::new(x, x + wants.value);
        x += wants.value;
        range
    } else {
        egui::Rangef::new(x, x)
    };
    x += VALUE_GAP;
    let axis = egui::Rangef::new(x, x + wants.axis);
    x += wants.axis + AXIS_GAP;
    Columns {
        marker,
        name: name_range,
        value: value_range,
        axis,
        width: x - left,
        entries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(1000.0, 600.0))
    }

    #[test]
    fn number_lanes_share_what_the_rows_leave() {
        let rows = [Room::Rows(4.0 * ROW), Room::Rows(2.0 * ROW)];
        let lanes = [Room::Share, Room::Share, rows[0], rows[1]];
        let geometry = geometry(area(), 310.0, (&lanes, 1));
        assert_eq!(geometry.bands.len(), 4, "two number lanes, on/off, state");
        let (first, second) = (geometry.bands[0], geometry.bands[1]);
        assert!((first.height() - second.height()).abs() < 1e-3);
        let on_off = 4.0 * ROW + 2.0 * LANE_PAD;
        let states = 2.0 * ROW + 2.0 * LANE_PAD;
        assert!((geometry.bands[2].height() - on_off).abs() < 1e-3);
        assert!((geometry.bands[3].height() - states).abs() < 1e-3);
        let total: f32 = geometry.bands.iter().map(egui::Rect::height).sum();
        assert!((total - geometry.body.height()).abs() < 1e-2, "{total}");
        assert!((geometry.body.left() - 320.0).abs() < 1e-3);
        for pair in geometry.bands.windows(2) {
            assert!((pair[0].bottom() - pair[1].top()).abs() < 1e-3, "touching");
        }
    }

    #[test]
    fn lanes_keep_their_order_whatever_they_need() {
        let rows = Room::Rows(ROW);
        let lanes = [Room::Share, rows, Room::Share, rows];
        let geometry = geometry(area(), 310.0, (&lanes, 1));
        let heights: Vec<f32> = geometry.bands.iter().map(egui::Rect::height).collect();
        assert_eq!(heights.len(), 4);
        assert!((heights[0] - heights[2]).abs() < 1e-3, "{heights:?}");
        assert!((heights[1] - ROW - 2.0 * LANE_PAD).abs() < 1e-3);
        assert!((heights[3] - heights[1]).abs() < 1e-3);
        let total: f32 = heights.iter().sum();
        assert!((total - geometry.body.height()).abs() < 1e-2, "{total}");
    }

    /// The lanes in a panel so high.
    fn in_height(height: f32, lanes: (&[Room], usize)) -> Geometry {
        let size = egui::vec2(800.0, height);
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        geometry(area, 200.0, lanes)
    }

    #[test]
    fn no_lane_ever_reaches_under_the_time_labels() {
        let numbers = [Room::Share; 4];
        let rows = [3.0 * ROW, ROW, ROW].map(Room::Rows);
        let plots = [
            ([&numbers[..], &rows].concat(), 1),
            ([&numbers[..], &rows].concat(), 2),
            (rows.to_vec(), 1),
            ([&numbers[..], &rows[1..2]].concat(), 1),
            ([&numbers[..2], &rows[..2], &numbers[2..]].concat(), 2),
        ];
        for (lanes, lines) in plots {
            let mut before: Option<Geometry> = None;
            for height in 0_u16..700 {
                let now = in_height(f32::from(height), (&lanes, lines));
                let foot = now.body.bottom();
                assert!(!now.bands.is_empty(), "one at least at {height}");
                assert!((now.bands[0].top() - now.body.top()).abs() < 1e-3);
                for band in &now.bands {
                    assert!(band.bottom() <= foot + 0.01, "{height}: {now:?}");
                    assert!(band.height() > 0.0, "{height}: {now:?}");
                }
                for pair in now.bands.windows(2) {
                    assert!((pair[0].bottom() - pair[1].top()).abs() < 0.01, "touching");
                }
                if let Some(before) = before {
                    let grown = now.bands[0].height() - before.bands[0].height();
                    assert!((-0.01..=1.01).contains(&grown), "no jumps at {height}");
                    assert!(now.bands.len() >= before.bands.len(), "none is lost");
                }
                before = Some(now);
            }
        }
    }

    #[test]
    fn a_low_panel_gives_up_the_air_first_and_then_the_last_lanes() {
        // The ascent of the flight: four numbers and the phase.
        let numbers = [Room::Share; 4];
        let lanes = [&numbers[..], &[Room::Rows(ROW)]].concat();
        let ascent = (&lanes[..], 1);
        let gutters = TOP_GUTTER + BOTTOM_GUTTER;
        let airy = in_height(gutters + 4.0 * NUMBER_MIN + ROW + 2.0 * LANE_PAD, ascent);
        assert_eq!(airy.bands.len(), 5);
        assert!((airy.pad - LANE_PAD).abs() < 1e-3);
        assert!((airy.bands[0].height() - NUMBER_MIN).abs() < 1e-3);
        let low = in_height(gutters + 100.0, ascent);
        assert_eq!(low.bands.len(), 5, "all are there: {low:?}");
        assert!(low.pad < LANE_PAD);
        let phase = low.bands[4];
        assert!(
            low.pad + ROW <= phase.height() + 0.01,
            "with its row: {low:?}"
        );
        assert!(
            (phase.bottom() - low.body.bottom()).abs() < 0.01,
            "to the foot"
        );
        let least = TIGHT_LANE + LEGEND_MIN_STEP;
        assert!(low.bands[0].height() >= least);
        let lower = in_height(gutters + 60.0, ascent);
        assert_eq!(lower.bands.len(), 3, "the last lanes go: {lower:?}");
        assert!((lower.bands[0].height() - least).abs() < 1e-3);
    }

    #[test]
    fn a_number_lanes_legend_stays_in_its_lane() {
        for members in 1..=9_usize {
            let least = TIGHT_LANE + LEGEND_MIN_STEP * members.min(2) as f32;
            for more in 0_u16..200 {
                let height = least + f32::from(more);
                let (first, step, fits) = legend_lines(height, members);
                let bottom = first + (members.min(fits) - 1) as f32 * step;
                let what = format!("{members} in {height}: {first} {step} {fits}");
                assert!(first >= LEGEND_MIN_STEP / 2.0, "{what}");
                assert!(bottom + LEGEND_MIN_STEP / 2.0 <= height, "{what}");
                assert!(members == 1 || fits >= 2, "one and the count: {what}");
            }
        }
        // With room it is as it always was.
        let (first, step, fits) = legend_lines(300.0, 3);
        assert!((first - LEGEND_FIRST).abs() < 1e-3 && (step - LEGEND_STEP).abs() < 1e-3);
        assert!(fits >= 3);
    }

    /// The parts of a column never overlap, run left to right, and end where
    /// the lanes start.
    fn assert_ordered(columns: &Columns, left: f32) {
        assert!(columns.marker >= left);
        let marker = if columns.entries { MARKER } else { 0.0 };
        assert!(columns.name.min >= columns.marker + marker - 1e-3);
        assert!(columns.value.min >= columns.name.max - 1e-3, "{columns:?}");
        assert!(columns.axis.min >= columns.value.max - 1e-3, "{columns:?}");
        assert!(left + columns.width >= columns.axis.max + AXIS_GAP - 1e-3);
    }

    #[test]
    fn a_wide_panel_gives_every_part_what_it_wants() {
        let wants = Wants {
            name: 160.0,
            value: 70.0,
            axis: 60.0,
            unmarked: false,
        };
        let columns = columns(10.0, 2000.0, wants);
        assert_ordered(&columns, 10.0);
        assert!((columns.name.span() - 160.0).abs() < 1e-3);
        assert!((columns.value.span() - 70.0).abs() < 1e-3);
        assert!((columns.axis.span() - 60.0).abs() < 1e-3);
    }

    #[test]
    fn a_narrow_panel_cuts_the_names_first_and_never_the_numbers() {
        let wants = Wants {
            name: 160.0,
            value: 70.0,
            axis: 60.0,
            unmarked: false,
        };
        let narrow = columns(0.0, 600.0, wants);
        assert_ordered(&narrow, 0.0);
        assert!(narrow.name.span() < 160.0, "the names give way");
        assert!(narrow.name.span() >= NAME_MIN, "but still show");
        assert!((narrow.value.span() - 70.0).abs() < 1e-3, "values whole");
        assert!(
            (narrow.axis.span() - 60.0).abs() < 1e-3,
            "axis labels whole"
        );
        assert!(narrow.width <= 600.0 * COLUMN_SHARE + 1e-3);
        // Narrower still: no room for a readable name, so none.
        let tiny = columns(0.0, 300.0, wants);
        assert_ordered(&tiny, 0.0);
        assert!(!tiny.names());
        assert!(tiny.values());
    }

    #[test]
    fn switching_parts_off_gives_their_room_to_the_lanes() {
        let all = Wants {
            name: 160.0,
            value: 70.0,
            axis: 60.0,
            unmarked: false,
        };
        let full = columns(0.0, 2000.0, all);
        let no_names = columns(0.0, 2000.0, Wants { name: 0.0, ..all });
        let no_values = columns(0.0, 2000.0, Wants { value: 0.0, ..all });
        let legend_off = columns(
            0.0,
            2000.0,
            Wants {
                name: 0.0,
                value: 0.0,
                ..all
            },
        );
        assert!(no_names.width < full.width && !no_names.names());
        assert!(no_values.width < full.width && !no_values.values());
        assert!(legend_off.width < no_names.width.min(no_values.width));
        assert!(!legend_off.entries, "nothing to mark: no marker column");
        assert!(full.entries && no_names.entries && no_values.entries);
        for columns in [no_names, no_values, legend_off] {
            assert_ordered(&columns, 0.0);
        }
    }

    #[test]
    fn a_legend_without_markers_begins_with_its_titles() {
        let marked = Wants {
            name: 160.0,
            value: 70.0,
            axis: 60.0,
            unmarked: false,
        };
        let unmarked = Wants {
            unmarked: true,
            ..marked
        };
        let (marked, unmarked) = (
            columns(10.0, 2000.0, marked),
            columns(10.0, 2000.0, unmarked),
        );
        assert!((unmarked.name.min - unmarked.marker).abs() < 1e-3);
        assert!((marked.width - unmarked.width - MARKER - MARKER_GAP).abs() < 1e-3);
    }

    #[test]
    fn no_channels_means_no_lanes() {
        let geometry = geometry(area(), 160.0, (&[], 1));
        assert!(geometry.bands.is_empty());
    }
}
