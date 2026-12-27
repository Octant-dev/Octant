//! # Map Marks
//!
//! What is written on a map: the lines of latitude and longitude, the scale,
//! and the vehicles with their names.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/map/marks.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Pen`] | struct | what the marks are painted with |
//! | [`Pen::grid`] | fn | the lines of latitude and longitude with their degrees |
//! | [`Pen::scale`] | fn | a bar of a round length, and the place under the pointer |
//! | [`Pen::vehicles`] | fn | the vehicles and their names |
//! | [`Vehicle`] | struct | a vehicle where it is |
//! | [`place_text`] | fn | a latitude and a longitude as text |
//!
//! ## Design
//!
//! **Names do not cover one another**, nor a vehicle. They are put beside their vehicles in
//! the order of the data, which does not change, and one that would cover an
//! earlier one goes below it. It moves there rather than jumps, so vehicles
//! that pass each other do not make their names flicker.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Frame`]; [`Fix`]; [`Palette`]; `egui` (painting) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::Frame;
use crate::state::views::MapLook;
use crate::theme;
use crate::theme::palette::Palette;
use crate::ui::views::track::{Bounds, Fix};
use eframe::egui;

/// The degrees between two lines, and the decimals they are written with.
const STEPS: [(f64, usize); 17] = [
    (30.0, 0),
    (15.0, 0),
    (10.0, 0),
    (5.0, 0),
    (2.0, 0),
    (1.0, 0),
    (0.5, 1),
    (0.2, 1),
    (0.1, 1),
    (0.05, 2),
    (0.02, 2),
    (0.01, 2),
    (0.005, 3),
    (0.002, 3),
    (0.001, 3),
    (0.0005, 4),
    (0.0001, 4),
];
/// Least points between two lines.
const APART: f64 = 90.0;
/// Longest the scale's bar is, points.
const BAR: f64 = 110.0;
/// Space between a map's edge and what is written there, points.
const EDGE: f32 = 8.0;
/// With more degrees than this in sight one scale does not hold for the map.
const ONE_SCALE: f64 = 100.0;
/// Meters in a degree of latitude.
const DEGREE: f64 = 111_195.0;
/// What a vehicle takes up, across and down, points.
const MARK: f32 = 16.0;
/// From a vehicle to its name, points.
const BESIDE: f32 = 13.0;
/// How long a name takes to move out of another's way, seconds.
const MOVING: f32 = 0.15;

/// A vehicle where it is.
#[derive(Clone, Debug)]
pub(crate) struct Vehicle {
    /// What it is told apart by from one frame to the next.
    pub(crate) id: egui::Id,
    /// What is written beside it.
    pub(crate) text: String,
    /// Its color.
    pub(crate) color: egui::Color32,
    /// Where it is.
    pub(crate) place: Fix,
    /// Where it was shortly before, when it moves.
    pub(crate) from: Option<Fix>,
}

/// What the marks are painted with.
pub(crate) struct Pen<'a> {
    /// Paints in the map's area.
    pub(crate) painter: egui::Painter,
    /// What the map shows.
    pub(crate) frame: Frame,
    /// The theme's colors.
    pub(crate) palette: &'a Palette,
    /// How the Earth looks.
    pub(crate) look: MapLook,
}

/// Returns the lines to draw between `low` and `high`, at least [`APART`]
/// with `points` in a degree, and the decimals of their degrees.
#[allow(clippy::cast_possible_truncation, reason = "as many as fit in a panel")]
fn lines(low: f64, high: f64, points: f64) -> (Vec<f64>, usize) {
    let fits = |(step, _): &&(f64, usize)| step * points >= APART;
    let (step, decimals) = STEPS.iter().rev().find(fits).copied().unwrap_or(STEPS[0]);
    let (first, last) = ((low / step).ceil() as i32, (high / step).floor() as i32);
    let at = (first..=last).map(|line| f64::from(line) * step);
    (at.collect(), decimals)
}

/// Returns `degrees` with `decimals` and the letter of its side: that of
/// `sides` for more than 0 or for less.
fn degrees_text(degrees: f64, decimals: usize, sides: [&str; 2]) -> String {
    let text = format!("{:.decimals$}\u{b0}", degrees.abs());
    // Neither side of the equator, nor of where the days begin and end.
    if text.trim_start_matches(['0', '.']) == "\u{b0}" || text == "180\u{b0}" {
        return text;
    }
    let side = sides[usize::from(degrees < 0.0)];
    format!("{text} {side}")
}

/// Returns a latitude as text.
fn latitude_text(latitude: f64, decimals: usize) -> String {
    degrees_text(latitude, decimals, ["N", "S"])
}

/// Returns a longitude, from any time around, as text.
fn longitude_text(longitude: f64, decimals: usize) -> String {
    let within = (longitude + 180.0).rem_euclid(360.0) - 180.0;
    degrees_text(within, decimals, ["E", "W"])
}

/// Returns a place as text, `28.6080° N, 80.6040° W`.
pub(crate) fn place_text(latitude: f64, longitude: f64, decimals: usize) -> String {
    format!(
        "{}, {}",
        latitude_text(latitude, decimals),
        longitude_text(longitude, decimals)
    )
}

/// Returns the longest round length that is at most `most` meters, as text and
/// in meters.
fn round_length(most: f64) -> (String, f64) {
    let ten = 10.0_f64.powf(most.max(1e-3).log10().floor());
    let times = [5.0, 2.0, 1.0].into_iter().find(|by| by * ten <= most);
    let length = ten * times.unwrap_or(1.0);
    let text = if length >= 1_000.0 {
        format!("{} km", length / 1_000.0)
    } else {
        format!("{length} m")
    };
    (text, length)
}

impl Pen<'_> {
    /// Returns where in the area the Earth is: all of it, unless the area is so
    /// high for its width that there is room past the poles.
    pub(crate) fn earth(&self) -> egui::Rect {
        let rect = self.frame.rect;
        let pole = |latitude| self.frame.point_of(latitude, 0.0).y;
        let from_pole_to_pole = egui::Rangef::new(pole(90.0), pole(-90.0));
        egui::Rect::from_x_y_ranges(
            rect.x_range(),
            from_pole_to_pole.intersection(rect.y_range()),
        )
    }

    /// Returns the color of what is written at the height `y`, and of the shade
    /// around it that keeps it readable there: on the Earth, or past a pole on
    /// the panel.
    fn words(&self, y: f32) -> (egui::Color32, egui::Color32) {
        if !self.earth().y_range().contains(y) {
            return (self.palette.text_muted, self.palette.plot_background);
        }
        match self.look {
            MapLook::Drawn => (self.palette.text_muted, self.palette.map_sea),
            MapLook::Satellite => (egui::Color32::from_gray(230), egui::Color32::from_gray(10)),
        }
    }

    /// Writes `text` on the ground and returns where it is.
    fn write(&self, at: egui::Pos2, align: egui::Align2, text: String) -> egui::Rect {
        let font = egui::FontId::proportional(theme::TEXT_LABEL);
        let plain = egui::Color32::PLACEHOLDER;
        let galley = self.painter.layout_no_wrap(text, font, plain);
        let rect = align.anchor_size(at, galley.size());
        let (color, shade) = self.words(rect.center().y);
        for off in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
            let there = rect.min + egui::Vec2::from(off);
            let shade = shade.gamma_multiply(0.7);
            self.painter
                .galley_with_override_text_color(there, galley.clone(), shade);
        }
        self.painter.galley(rect.min, galley, color);
        rect
    }

    /// Paints the lines of latitude and longitude, and writes their degrees at
    /// the left and at the bottom.
    pub(crate) fn grid(&self) {
        let (frame, rect) = (&self.frame, self.frame.rect);
        let seen = frame.bounds();
        let (low, high) = (seen.low[0].max(-90.0), seen.high[0].min(90.0));
        let line = match self.look {
            MapLook::Drawn => self.palette.text_primary.gamma_multiply(0.09),
            MapLook::Satellite => egui::Color32::from_white_alpha(38),
        };
        let line = egui::Stroke::new(1.0, line);
        // Below the south pole, where that is in sight.
        let foot = (rect.bottom() - EDGE).min(frame.point_of(-90.0, 0.0).y + 20.0);
        let (across, decimals) = lines(low, high, frame.up);
        for latitude in across {
            let y = frame.point_of(latitude, 0.0).y;
            self.painter.hline(rect.x_range(), y, line);
            // Clear of the longitudes below and of the edge above.
            if y > rect.top() + 18.0 && y < foot - 20.0 {
                let at = egui::pos2(rect.left() + EDGE, y - 1.0);
                let text = latitude_text(latitude, decimals);
                self.write(at, egui::Align2::LEFT_BOTTOM, text);
            }
        }
        let (north, south) = (frame.point_of(high, 0.0).y, frame.point_of(low, 0.0).y);
        let (up, decimals) = lines(seen.low[1], seen.high[1], frame.across);
        for longitude in up {
            let x = frame.point_of(0.0, longitude).x;
            self.painter.vline(x, north..=south, line);
            if x > rect.left() + EDGE && x < rect.right() - 60.0 {
                let text = longitude_text(longitude, decimals);
                self.write(egui::pos2(x + 4.0, foot), egui::Align2::LEFT_BOTTOM, text);
            }
        }
    }

    /// Paints a bar of a round length at the lower right, above the longitudes,
    /// and writes the place under `pointer` beside it.
    #[allow(clippy::cast_possible_truncation, reason = "a length on the screen")]
    pub(crate) fn scale(&self, pointer: Option<egui::Pos2>) {
        let (frame, rect) = (&self.frame, self.frame.rect);
        let corner = rect.right_bottom() - egui::vec2(EDGE + 2.0, EDGE + 20.0);
        let mut left = corner.x;
        if frame.place.height <= ONE_SCALE {
            let meters = DEGREE * frame.place.latitude.to_radians().cos().max(0.01) / frame.across;
            let (text, length) = round_length(BAR * meters);
            let long = (length / meters) as f32;
            let (color, shade) = self.words(corner.y);
            let ends = [corner - egui::vec2(long, 0.0), corner];
            let up = egui::vec2(0.0, -4.0);
            let bar = vec![ends[0] + up, ends[0], ends[1], ends[1] + up];
            let wide = egui::Stroke::new(3.5, shade.gamma_multiply(0.7));
            self.painter.add(egui::Shape::line(bar.clone(), wide));
            let thin = egui::Stroke::new(1.5, color);
            self.painter.add(egui::Shape::line(bar, thin));
            let over = egui::pos2(corner.x - long / 2.0, corner.y - 3.0);
            self.write(over, egui::Align2::CENTER_BOTTOM, text);
            left -= long + 16.0;
        }
        let place = pointer.map(|at| frame.at(at));
        if let Some([latitude, longitude]) = place.filter(|place| place[0].abs() <= 90.0) {
            // As many decimals as a point of the screen is worth.
            let finer = |places: &i32| 10.0_f64.powi(*places) < frame.up;
            let decimals = (0..6).take_while(finer).count();
            let text = place_text(latitude, longitude, decimals);
            self.write(
                egui::pos2(left, corner.y + 3.0),
                egui::Align2::RIGHT_BOTTOM,
                text,
            );
        }
    }

    /// Paints `vehicles`, one that moves as an arrow that points where it goes,
    /// each with its name beside it.
    pub(crate) fn vehicles(&self, vehicles: &[Vehicle]) {
        // Each with the time around the Earth it is on: its names move apart.
        let places: Vec<(&Vehicle, egui::Pos2, egui::Id)> = vehicles
            .iter()
            .flat_map(|vehicle| {
                let at = [vehicle.place.latitude, vehicle.place.longitude];
                let turns = self.frame.turns(&Bounds { low: at, high: at });
                turns.enumerate().map(move |(nth, turn)| {
                    let point = self.frame.point_of(at[0], at[1] + turn);
                    (vehicle, point, vehicle.id.with(("name", nth)))
                })
            })
            .collect();
        let mark = |point| egui::Rect::from_center_size(point, egui::Vec2::splat(MARK));
        let mut taken: Vec<egui::Rect> = places.iter().map(|place| mark(place.1)).collect();
        for (vehicle, point, id) in &places {
            self.name(vehicle, *point, *id, &mut taken);
        }
        // Over the names, the first on top.
        for (vehicle, point, _) in places.iter().rev() {
            self.vehicle(vehicle, *point);
        }
    }

    /// Paints one vehicle at `point`.
    fn vehicle(&self, vehicle: &Vehicle, point: egui::Pos2) {
        let edge = egui::Stroke::new(1.5, self.palette.panel_background);
        let toward = vehicle.from.map(|from| {
            let (from, to) = (from, vehicle.place.beside(&from));
            let before = self.frame.point_of(from.latitude, from.longitude);
            let now = self.frame.point_of(to.latitude, to.longitude);
            (now - before).normalized()
        });
        let Some(ahead) = toward.filter(|way| way.length_sq() > 0.5) else {
            self.painter.circle(point, 5.0, vehicle.color, edge);
            return;
        };
        let aside = ahead.rot90();
        let corners = vec![
            point + ahead * 9.0,
            point - ahead * 6.0 + aside * 6.0,
            point - ahead * 6.0 - aside * 6.0,
        ];
        self.painter
            .add(egui::Shape::convex_polygon(corners, vehicle.color, edge));
    }

    /// Writes the name of `vehicle` beside `point`, clear of those `taken`; `id`
    /// is that of its way there.
    fn name(
        &self,
        vehicle: &Vehicle,
        point: egui::Pos2,
        id: egui::Id,
        taken: &mut Vec<egui::Rect>,
    ) {
        let font = egui::FontId::new(theme::TEXT_LABEL, theme::medium());
        let words = self
            .painter
            .layout_no_wrap(vehicle.text.clone(), font, vehicle.color);
        let size = words.size() + egui::vec2(10.0, 4.0);
        let area = self.frame.rect;
        let left = if point.x + BESIDE + size.x > area.right() {
            point.x - BESIDE - size.x
        } else {
            point.x + BESIDE
        };
        let beside = egui::pos2(left, point.y - size.y / 2.0);
        // The name of a vehicle in sight is in sight whole.
        let within = if area.contains(point) {
            area.y_range()
        } else {
            egui::Rangef::EVERYTHING
        };
        let wanted = clear(egui::Rect::from_min_size(beside, size), taken, within);
        taken.push(wanted);
        let moved = self
            .painter
            .ctx()
            .animate_value_with_time(id, wanted.top() - beside.y, MOVING);
        let rect = egui::Rect::from_min_size(beside + egui::vec2(0.0, moved), size);
        if moved.abs() > size.y {
            let near = egui::pos2(rect.left(), rect.center().y);
            let line = egui::Stroke::new(1.0, vehicle.color.gamma_multiply(0.6));
            self.painter.line_segment([point, near], line);
        }
        let back = self.palette.panel_background.gamma_multiply(0.82);
        self.painter.rect_filled(rect, theme::SMALL_RADIUS, back);
        self.painter
            .galley(rect.min + egui::vec2(5.0, 2.0), words, vehicle.color);
    }
}

/// Returns where `rect` is `within` the heights in sight and clear of those
/// `taken`: below the ones it would cover, or above them where there is no room
/// below.
fn clear(rect: egui::Rect, taken: &[egui::Rect], within: egui::Rangef) -> egui::Rect {
    let down = |rect: egui::Rect, by: f32| rect.translate(egui::vec2(0.0, by));
    let rect = down(rect, (within.max - rect.bottom()).min(0.0));
    let rect = down(rect, (within.min - rect.top()).max(0.0));
    let past = |up: bool| {
        let mut rect = rect;
        // Each time it goes past one, and there are only so many.
        for _ in 0..taken.len() {
            let covers = |other: &&egui::Rect| other.shrink(0.5).intersects(rect);
            let Some(other) = taken.iter().find(covers) else {
                break;
            };
            let by = if up {
                other.top() - 2.0 - rect.bottom()
            } else {
                other.bottom() + 2.0 - rect.top()
            };
            rect = down(rect, by);
        }
        rect
    };
    let below = past(false);
    if below.bottom() <= within.max {
        return below;
    }
    let above = past(true);
    if above.top() >= within.min {
        above
    } else {
        below
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::views::MapPlace;

    #[test]
    fn degrees_are_written_with_their_side() {
        assert_eq!(latitude_text(28.608, 1), "28.6\u{b0} N");
        assert_eq!(latitude_text(-0.04, 1), "0.0\u{b0}");
        assert_eq!(longitude_text(279.4, 1), "80.6\u{b0} W");
        assert_eq!(longitude_text(540.0, 0), "180\u{b0}");
        assert_eq!(place_text(-33.9, 18.4, 2), "33.90\u{b0} S, 18.40\u{b0} E");
    }

    #[test]
    fn the_lines_are_round_and_never_crowded() {
        let (all, decimals) = lines(-90.0, 90.0, 400.0 / 180.0);
        assert_eq!((all.len(), decimals), (7, 0), "30 degrees at most");
        let mut points = 3.0;
        while points < 1e6 {
            let (at, _) = lines(-1_000.0 / points, 1_000.0 / points, points);
            assert!((2..=23).contains(&at.len()), "{} at {points}", at.len());
            points *= 1.3;
        }
    }

    #[test]
    fn the_scale_is_a_round_length() {
        assert_eq!(round_length(7_300.0), ("5 km".to_owned(), 5_000.0));
        assert_eq!(round_length(1_999.0), ("1 km".to_owned(), 1_000.0));
        assert_eq!(round_length(260.0), ("200 m".to_owned(), 200.0));
    }

    #[test]
    fn past_a_pole_a_photograph_is_on_the_panel_of_the_theme() {
        let ctx = egui::Context::default();
        // Twice as high as the Earth is there: a quarter past either pole.
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 600.0));
        let place = MapPlace {
            latitude: 0.0,
            longitude: 0.0,
            height: 360.0,
        };
        for palette in [&theme::palette::DARK, &theme::palette::LIGHT] {
            let pen = |place| Pen {
                painter: ctx.layer_painter(egui::LayerId::background()),
                frame: Frame::new(rect, place),
                palette,
                look: MapLook::Satellite,
            };
            let high = pen(place);
            assert_eq!(high.earth().y_range(), egui::Rangef::new(150.0, 450.0));
            let panel = (palette.text_muted, palette.plot_background);
            assert_eq!((high.words(100.0), high.words(470.0)), (panel, panel));
            assert_ne!(high.words(300.0), panel);
            // Nearer to it the Earth is everywhere.
            let near = pen(MapPlace {
                height: 60.0,
                ..place
            });
            assert_eq!(near.earth(), rect);
        }
    }

    #[test]
    fn names_come_to_rest_though_their_vehicles_are_seen_twice() {
        let ctx = egui::Context::default();
        theme::install(&ctx, crate::state::ColorScheme::Dark);
        let fix = |longitude: f64| Fix {
            time: 0,
            latitude: 0.0,
            longitude,
            altitude: 0.0,
        };
        let vehicle = |name: &str, longitude: f64| Vehicle {
            id: egui::Id::new(name),
            text: name.to_owned(),
            color: egui::Color32::WHITE,
            place: fix(longitude),
            from: None,
        };
        // At the right edge there is room beside the first and none beside the
        // second, whose name goes to the left and has to make way.
        let vehicles = [vehicle("one", 0.0), vehicle("the other of the two", 20.0)];
        for width in (700..1_100).step_by(20) {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, 300.0));
            let place = MapPlace {
                latitude: 0.0,
                longitude: 180.0,
                height: 180.0,
            };
            for step in 0..90 {
                let input = egui::RawInput {
                    screen_rect: Some(rect),
                    time: Some(f64::from(width) * 100.0 + f64::from(step) / 60.0),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let pen = Pen {
                        painter: ui.painter_at(rect),
                        frame: Frame::new(rect, place),
                        palette: theme::active_palette(ui.ctx()),
                        look: MapLook::Drawn,
                    };
                    pen.vehicles(&vehicles);
                });
                output.textures_delta.clear();
                let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
                let rests = delay > std::time::Duration::from_secs(1);
                assert!(rests || step < 80, "{width} points across");
            }
        }
    }

    #[test]
    fn names_make_room_for_each_other() {
        let at = |y: f32| egui::Rect::from_min_size(egui::pos2(0.0, y), egui::vec2(80.0, 18.0));
        let mut taken = Vec::new();
        for y in [100.0, 101.0, 99.0, 300.0] {
            let rect = clear(at(y), &taken, egui::Rangef::EVERYTHING);
            assert!(taken
                .iter()
                .all(|other: &egui::Rect| !other.shrink(0.5).intersects(rect)));
            taken.push(rect);
        }
        assert_eq!(taken[0], at(100.0));
        assert_eq!(taken[3], at(300.0), "one that is clear stays");
    }

    #[test]
    fn names_at_an_edge_stay_in_sight() {
        let at = |y: f32| egui::Rect::from_min_size(egui::pos2(0.0, y), egui::vec2(80.0, 18.0));
        let within = egui::Rangef::new(0.0, 200.0);
        assert_eq!(clear(at(190.0), &[], within), at(182.0));
        assert_eq!(clear(at(-9.0), &[], within), at(0.0));
        // Three at the bottom: the first is there, the others go above it.
        let mut taken: Vec<egui::Rect> = Vec::new();
        for y in [190.0, 185.0, 191.0] {
            let rect = clear(at(y), &taken, within);
            assert!(within.contains(rect.top()) && within.contains(rect.bottom()));
            assert!(taken
                .iter()
                .all(|other| !other.shrink(0.5).intersects(rect)));
            taken.push(rect);
        }
    }
}
