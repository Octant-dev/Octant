//! # Marks over a 3D View
//!
//! What is written over the path flown: where a phase began, where each vehicle
//! is, what the colors say, and what was at the place under the pointer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/marks.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Board`] | struct | the area, the way its picture was taken, and what is written on it so far |
//! | [`Board::legend`] | fn | what the colors say |
//! | [`Board::inks`], [`Board::draw_inks`] | fn | the parts of that, for a card that has more |
//! | [`Board::vehicles`] | fn | a dot and a name at each vehicle |
//! | [`Board::posts`] | fn | a post with its name where each phase began |
//! | [`Board::under`], [`Board::mark`] | fn | the moment of the path under the pointer, and a line there |
//!
//! ## Design
//!
//! All is placed by the [`Sight`] of the picture that is shown, not by where the
//! camera is by now, so it stays on the path while the camera moves.
//!
//! Nothing is written over something else. The names of the vehicles come first,
//! then the phases, those that lasted longest first; one without room is left
//! out until the camera is nearer, and fades rather than blinks.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Flight`], [`Craft`], [`Ink`]; [`Sight`]; [`place_at`]; [`Palette`]; `egui` (painting) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::path::{seconds, Craft, Flight, Ink};
use crate::state::align::to_own;
use crate::state::flights::Side;
use crate::terrain::Ground;
use crate::theme;
use crate::theme::palette::Palette;
use crate::ui::views::plot::text::number_with_unit;
use crate::ui::views::tracks::{altitude_text, place_at};
use eframe::egui;
use octant_origin::Timestamp;
use octant_scene::{Sight, Spot};
use std::sync::Arc;

/// From the edge of the area to what is written there, points.
pub(super) const EDGE: f32 = 8.0;
/// Space around words, points.
pub(super) const PAD: egui::Vec2 = egui::vec2(7.0, 3.0);
/// How high a post is, points.
const POST: f32 = 26.0;
/// From a vehicle to its name, points.
const BESIDE: f32 = 11.0;
/// Side of a color in the legend, points.
const SWATCH: f32 = 9.0;
/// From the left of a color in the legend to what it means, points.
const AFTER: f32 = SWATCH + 6.0;
/// From a part of the legend to the next, points.
const APART: f32 = 14.0;
/// How near the pointer has to be to the path, points.
const REACH: f32 = 8.0;
/// How long a post takes to come and go, seconds.
const FADE: f32 = 0.15;
/// How strong a phase to come is.
const TO_COME: f32 = 0.5;

/// Where things are written over a picture.
pub(crate) struct Board<'a> {
    /// The real ground.
    pub(super) ground: &'a Ground,
    /// Paints in the view's area.
    pub(crate) painter: egui::Painter,
    /// The view's area.
    pub(crate) area: egui::Rect,
    /// How the picture there was taken.
    pub(crate) sight: Sight,
    /// The theme's colors.
    pub(crate) palette: &'a Palette,
    /// What is taken by now.
    pub(crate) taken: Vec<egui::Rect>,
}

/// A color as strong as `share` says.
pub(super) fn weaker(color: egui::Color32, share: f32) -> egui::Color32 {
    color.gamma_multiply(share.clamp(0.0, 1.0))
}

/// How far `point` is from the line from `a` to `b`, and how far along it the
/// nearest place is, 0 to 1.
fn beside(point: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> (f32, f32) {
    let way = b - a;
    let share = ((point - a).dot(way) / way.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (point.distance(a + way * share), share)
}

/// Where between the uprights `a` and `b`, each a foot and a top, `point` is,
/// 0 to 1; `None` when it is outside of the four.
fn within(point: egui::Pos2, a: [egui::Pos2; 2], b: [egui::Pos2; 2]) -> Option<f32> {
    let off = |[foot, top]: [egui::Pos2; 2]| {
        let up = top - foot;
        let long = up.length();
        (long > 0.5).then(|| (point - foot).dot(up.rot90()) / long)
    };
    let (from, to) = (off(a)?, off(b)?);
    if from * to > 0.0 || (from - to).abs() < 1e-3 {
        return None;
    }
    let share = from / (from - to);
    let (foot, top) = (a[0].lerp(b[0], share), a[1].lerp(b[1], share));
    let up = top - foot;
    let height = (point - foot).dot(up) / up.length_sq().max(1e-6);
    (0.0..=1.0).contains(&height).then_some(share)
}

/// A part of what is said of a wall: a color and what it means, or a remark.
type Told = (Option<Ink>, Arc<egui::Galley>);

/// How wide a part is, with the space after it.
fn wide((ink, words): &Told) -> f32 {
    words.size().x + if ink.is_some() { AFTER } else { 0.0 } + APART
}

/// Says how long `every` seconds are.
fn apart(every: f32) -> String {
    let (count, unit) = if every >= 3_600.0 {
        (every / 3_600.0, "h")
    } else if every >= 60.0 {
        (every / 60.0, "min")
    } else {
        (every, "s")
    };
    format!("a line every {count:.0} {unit}")
}

impl Board<'_> {
    /// Where on the screen a place is; `None` when it is not to be seen.
    fn point(&self, [latitude, longitude, altitude]: [f64; 3]) -> Option<egui::Pos2> {
        let [x, y] = self.sight.point(latitude, longitude, altitude)?;
        let size = self.area.size();
        Some(self.area.min + egui::vec2(x * size.x, y * size.y))
    }

    /// Where `craft` was at the moment `at` of the views.
    pub(super) fn place(&self, craft: &Craft<'_>, at: Timestamp) -> Option<egui::Pos2> {
        let place = craft.there(at)?;
        let up = place.altitude + craft.ground;
        self.point([place.latitude, place.longitude, up])
    }

    /// Whether nothing is written in `rect`, which is all in the area.
    pub(super) fn is_free(&self, rect: egui::Rect) -> bool {
        let apart = rect.expand(2.0);
        self.area.contains_rect(rect) && !self.taken.iter().any(|one| one.intersects(apart))
    }

    /// Draws the box that something is written in, `strong` as a share.
    pub(super) fn back(&self, rect: egui::Rect, strong: f32) {
        let back = weaker(self.palette.panel_background, strong * 0.9);
        let edge = egui::Stroke::new(1.0, weaker(self.palette.separator, strong));
        self.painter.rect_filled(rect, theme::SMALL_RADIUS, back);
        let inside = egui::StrokeKind::Inside;
        self.painter
            .rect_stroke(rect, theme::SMALL_RADIUS, edge, inside);
    }

    /// Writes `words` in a box, `strong` as a share.
    pub(super) fn write(&self, rect: egui::Rect, words: &Arc<egui::Galley>, strong: f32) {
        self.back(rect, strong);
        let text = weaker(self.palette.text_primary, strong);
        self.painter
            .galley_with_override_text_color(rect.min + PAD, words.clone(), text);
    }

    /// Lays out `text` in the letters of a mark.
    pub(super) fn words(&self, text: &str) -> Arc<egui::Galley> {
        let font = egui::FontId::new(theme::TEXT_LABEL, theme::medium());
        let color = self.palette.text_primary;
        self.painter.layout_no_wrap(text.to_owned(), font, color)
    }

    /// What the colors of `flight` mean and how far apart its upright lines are,
    /// and how large that is.
    pub(super) fn inks(&self, flight: &Flight) -> (Vec<Told>, egui::Vec2) {
        let font = egui::FontId::proportional(theme::TEXT_LABEL);
        let lay = |text: String, color| self.painter.layout_no_wrap(text, font.clone(), color);
        let mut parts: Vec<Told> = Vec::new();
        for ink in &flight.inks {
            let words = lay(ink.text().to_owned(), self.palette.text_primary);
            parts.push((Some(*ink), words));
        }
        if flight.every > 0.0 {
            parts.push((None, lay(apart(flight.every), self.palette.text_muted)));
        }
        let high = parts.iter().map(|part| part.1.size().y).fold(0.0, f32::max);
        let wide = parts.iter().map(wide).sum::<f32>();
        (parts, egui::vec2((wide - APART).max(0.0), high))
    }

    /// Draws those `parts` from `begin` on, the middle of their left edge.
    pub(super) fn draw_inks(&self, parts: &[Told], begin: egui::Pos2, strong: f32) {
        let mut x = begin.x;
        for part in parts {
            let (ink, words) = part;
            let next = x + wide(part);
            if let Some(ink) = ink {
                let middle = egui::pos2(x + SWATCH / 2.0, begin.y);
                let swatch = egui::Rect::from_center_size(middle, egui::Vec2::splat(SWATCH));
                self.painter
                    .rect_filled(swatch, 0.0, weaker(ink.color(), strong));
                x += AFTER;
            }
            let at = egui::pos2(x, begin.y - words.size().y / 2.0);
            let color = if ink.is_some() {
                self.palette.text_primary
            } else {
                self.palette.text_muted
            };
            let color = weaker(color, strong);
            self.painter
                .galley_with_override_text_color(at, words.clone(), color);
            x = next;
        }
    }

    /// Says at the upper left what the colors of `flight` mean and how far apart
    /// its upright lines are. An area too narrow for it, `less` what is at its
    /// right, has none.
    pub(crate) fn legend(&mut self, flight: &Flight, less: f32, strong: f32) {
        let (parts, size) = self.inks(flight);
        let corner = self.area.min + egui::Vec2::splat(EDGE);
        let size = size + PAD * 2.0 + egui::vec2(0.0, 2.0);
        let rect = egui::Rect::from_min_size(corner, size);
        if parts.is_empty() || rect.right() > self.area.right() - less || !self.is_free(rect) {
            return;
        }
        self.back(rect, strong);
        self.draw_inks(&parts, rect.left_center() + egui::vec2(PAD.x, 0.0), strong);
        self.taken.push(rect);
    }

    /// Marks where each of `crafts` is at the moment `at`, each in its color,
    /// and writes its name and its altitude beside it.
    pub(crate) fn vehicles(
        &mut self,
        crafts: &[Craft<'_>],
        colors: &[egui::Color32],
        at: Timestamp,
        strong: f32,
    ) {
        let there: Vec<_> = crafts
            .iter()
            .zip(colors)
            .filter_map(|(craft, color)| Some((craft, *color, self.place(craft, at)?)))
            .filter(|(_, _, point)| self.area.contains(*point))
            .collect();
        for (_, _, point) in &there {
            let dot = egui::Rect::from_center_size(*point, egui::Vec2::splat(BESIDE));
            self.taken.push(dot);
        }
        for (craft, color, point) in there {
            let edge = egui::Stroke::new(1.5, weaker(egui::Color32::BLACK, strong));
            self.painter.circle(point, 4.5, weaker(color, strong), edge);
            let own = to_own(at, craft.position.source.offset_ns);
            let mut text = craft.position.name.clone();
            if let Some(altitude) = altitude_text(craft.position, own) {
                text = format!("{text}  {altitude}");
            }
            if let Some(above) = above_ground(self.ground, craft, at) {
                text = format!("{text}, {above}");
            }
            let words = self.words(&text);
            let size = words.size() + PAD * 2.0;
            let (aside, up) = (BESIDE + size.x / 2.0, BESIDE + size.y / 2.0);
            // Where there is room: to the right, to the left, below or above.
            let around = [[aside, 0.0], [-aside, 0.0], [0.0, up], [0.0, -up]];
            let boxes = around.map(|off| egui::Rect::from_center_size(point + off.into(), size));
            if let Some(rect) = boxes.into_iter().find(|rect| self.is_free(*rect)) {
                self.write(rect, &words, strong);
                self.taken.push(rect);
            }
        }
    }

    /// Puts a post where each phase of `crafts` began, with its name. Those
    /// after the moment `now` are weaker. Of two flights the first has them.
    pub(crate) fn posts(&mut self, crafts: &[Craft<'_>], now: Timestamp, strong: f32) {
        for craft in crafts.iter().filter(|one| one.side != Some(Side::B)) {
            for phase in &craft.phases {
                let Some(foot) = self.place(craft, phase.at) else {
                    continue;
                };
                let words = self.words(phase.name);
                let size = words.size() + PAD * 2.0;
                let rect =
                    egui::Rect::from_center_size(foot - egui::vec2(0.0, POST + size.y / 2.0), size);
                let free = self.area.contains(foot) && self.is_free(rect);
                if free {
                    self.taken.push(rect);
                }
                let id = egui::Id::new(("scene_post", craft.position.id(), phase.at));
                let context = self.painter.ctx();
                let seen = context.animate_bool_with_time(id, free, FADE);
                if seen <= 0.0 {
                    continue;
                }
                let share = if phase.at > now { TO_COME } else { 1.0 };
                let strong = strong * seen * share;
                let line = egui::Stroke::new(1.0, weaker(self.palette.text_primary, strong * 0.8));
                self.painter
                    .line_segment([foot, rect.center_bottom()], line);
                self.write(rect, &words, strong);
            }
        }
    }

    /// Returns the vehicle, by its place among them, and the moment, in the
    /// seconds of `flight`, of the path under `pointer`: of several the nearest
    /// to the camera. Only its top counts where the `wall` is not to be seen, and
    /// of the second of two flights, which has none.
    pub(crate) fn under(
        &self,
        (flight, crafts): (&Flight, &[Craft<'_>]),
        pointer: egui::Pos2,
        wall: bool,
    ) -> Option<(usize, f32)> {
        let mut found: Option<(f64, usize, f32)> = None;
        for (line, whose) in flight.flown.spots().zip(flight.whose.iter()) {
            let side = crafts.get(*whose).and_then(|craft| craft.side);
            let wall = wall && side != Some(Side::B);
            let ends = |spot: &Spot| {
                let at = |up: f64| self.point([spot.latitude, spot.longitude, up]);
                (at(spot.foot), at(spot.altitude))
            };
            let mut before = None;
            for spot in line {
                let now = (spot, ends(spot));
                let last = before.replace(now);
                let Some((from, (foot, top))) = last else {
                    continue;
                };
                let (to, (next_foot, next_top)) = now;
                let on_top = top.zip(next_top).and_then(|(a, b)| {
                    let (far, share) = beside(pointer, a, b);
                    (far <= REACH).then_some(share)
                });
                let on_wall = || {
                    let uprights = [foot, top, next_foot, next_top];
                    let [Some(a), Some(b), Some(c), Some(d)] = uprights else {
                        return None;
                    };
                    within(pointer, [a, b], [c, d]).filter(|_| wall)
                };
                let Some(share) = on_top.or_else(on_wall) else {
                    continue;
                };
                let away = self
                    .sight
                    .away(from.latitude, from.longitude, from.altitude);
                if found.is_none_or(|(nearest, ..)| away < nearest) {
                    let time = from.seconds + (to.seconds - from.seconds) * share;
                    found = Some((away, *whose, time));
                }
            }
        }
        found.map(|(_, whose, time)| (whose, time))
    }

    /// Marks the place of `craft` at the moment `at` with a dot in `color` and,
    /// where the `wall` shows, an upright line; returns whether it is in sight.
    pub(crate) fn mark(
        &self,
        craft: &Craft<'_>,
        color: egui::Color32,
        at: Timestamp,
        wall: bool,
    ) -> bool {
        let own = to_own(at, craft.position.source.offset_ns);
        let Some(place) = place_at(craft.position, own) else {
            return false;
        };
        let up = place.altitude + craft.ground;
        let end = |up: f64| self.point([place.latitude, place.longitude, up]);
        let Some(top) = end(up) else {
            return false;
        };
        let ground = self.ground.height(place.latitude, place.longitude);
        if let Some(foot) = end(ground.unwrap_or(0.0)).filter(|_| wall) {
            let line = egui::Stroke::new(1.5, egui::Color32::WHITE);
            self.painter.line_segment([foot, top], line);
        }
        let edge = egui::Stroke::new(1.5, egui::Color32::WHITE);
        self.painter.circle(top, 4.5, color, edge);
        true
    }
}

/// Says how high `craft` is above the real ground at the moment `at` of the
/// views; `None` where no elevation file has the ground, or nothing its height.
pub(crate) fn above_ground(ground: &Ground, craft: &Craft<'_>, at: Timestamp) -> Option<String> {
    craft.position.altitude?;
    let place = craft.there(at)?;
    let height = ground.height(place.latitude, place.longitude)?;
    let above = place.altitude + craft.ground - height;
    let text = if above.abs() >= 10_000.0 {
        format!("{:.1} km", above / 1_000.0)
    } else {
        number_with_unit(above.round(), Some("m"))
    };
    Some(format!("{text} above ground"))
}

/// Says when `at` was, seconds from `start` on.
pub(crate) fn time_text(start: i64, at: Timestamp) -> String {
    format!("{:.2} s", seconds(start, at.as_nanos()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_is_hit_between_its_foot_and_its_top_only() {
        let at = |x: f32, y: f32| egui::pos2(x, y);
        // 100 wide; 50 high at its left and 100 at its right.
        let (left, right) = (
            [at(0.0, 200.0), at(0.0, 150.0)],
            [at(100.0, 200.0), at(100.0, 100.0)],
        );
        let share = within(at(25.0, 170.0), left, right).unwrap();
        assert!((share - 0.25).abs() < 1e-4, "{share}");
        assert_eq!(within(at(25.0, 130.0), left, right), None, "over it");
        assert_eq!(within(at(25.0, 210.0), left, right), None, "under it");
        assert_eq!(within(at(-5.0, 170.0), left, right), None, "before it");
        assert_eq!(within(at(105.0, 170.0), left, right), None, "after it");
        let flat = [at(0.0, 200.0); 2];
        assert_eq!(within(at(0.0, 200.0), flat, right), None, "on the ground");
        let (far, share) = beside(at(50.0, 10.0), at(0.0, 0.0), at(100.0, 0.0));
        assert!((far - 10.0).abs() < 1e-4 && (share - 0.5).abs() < 1e-4);
    }

    #[test]
    fn the_distance_of_the_upright_lines_is_said_in_a_round_unit() {
        assert_eq!(apart(10.0), "a line every 10 s");
        assert_eq!(apart(60.0), "a line every 1 min");
        assert_eq!(apart(600.0), "a line every 10 min");
        assert_eq!(apart(3_600.0), "a line every 1 h");
    }
}
