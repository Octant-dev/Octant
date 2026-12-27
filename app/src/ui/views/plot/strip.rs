//! # Plot Strips
//!
//! A trace of many samples as triangles: a strip that covers each column of
//! pixels from its least value to its greatest. And the memory of the strips,
//! which is used again from frame to frame.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/strip.rs` | UI views | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Strip`] | struct | a strip under construction: `column` adds one, `end` ends a stretch, `into_mesh` gives the triangles |
//! | [`Spare`] | struct | the meshes of earlier frames: `take` gives one that is no longer drawn, `keep` remembers one that is |
//! | [`spare`] | fn | the one of a window |
//! | [`PIECE`] | const | the vertices from which strips go on in another mesh |
//! | [`apart`] | fn | the painter of one of several meshes, so that egui does not join them |
//! | [`tend`] | fn | forgets the meshes no frame has used lately; called once per frame |
//!
//! ## Why the memory is kept
//!
//! 64 traces are about 10 MB of triangles, 60 times a second. A program that
//! asks the system for that much each time gets it as empty pages, one by one,
//! which took longer than working out what goes in them, on one thread and even
//! more on several. egui draws a mesh by reference, so the mesh of two frames ago
//! is free again.
//!
//! egui copies the mesh once more, into one it makes each frame, and joins those
//! that lie next to each other. Windows gives a program new pages for each block of
//! half a megabyte or more, so a plot's strips are cut into pieces that stay below
//! that ([`PIECE`]), and neighbors are kept [`apart`].
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui::Mesh` |
//! | Used by | [`super::trace`]; [`crate::app`] (`tend`) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How far a column reaches out of its neighbor for a step between the two,
/// points; half the neighbor's height is added to it.
const STEP: f32 = 2.0;
/// The vertices from which a plot's strips go on in another mesh: 20 bytes each,
/// and with half as much again it stays below the 0.5 MB from which Windows
/// gives a program new pages for every block (see above).
pub(super) const PIECE: usize = 16_000;
/// How many frames a mesh is kept that none has used.
const KEPT_FRAMES: u8 = 10;

/// Meshes whose memory is used again, each with how many frames ago it was drawn.
#[derive(Debug, Default)]
pub(crate) struct Spare(Mutex<Vec<(u8, Arc<egui::Mesh>)>>);

impl Spare {
    /// Returns the meshes.
    fn all(&self) -> MutexGuard<'_, Vec<(u8, Arc<egui::Mesh>)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns an empty mesh, with the memory of one nothing draws any more.
    pub(super) fn take(&self) -> egui::Mesh {
        let mut all = self.all();
        let free = all
            .iter()
            .position(|(_, mesh)| Arc::strong_count(mesh) == 1);
        let mut mesh = free
            .and_then(|index| Arc::into_inner(all.swap_remove(index).1))
            .unwrap_or_default();
        // Not `Mesh::clear`: it gives the memory of the vertices back.
        mesh.vertices.clear();
        mesh.indices.clear();
        mesh
    }

    /// Returns `mesh` to draw, and remembers it.
    pub(super) fn keep(&self, mesh: egui::Mesh) -> Arc<egui::Mesh> {
        let mesh = Arc::new(mesh);
        self.all().push((0, Arc::clone(&mesh)));
        mesh
    }
}

/// Where a window keeps its [`Spare`].
fn spare_id() -> egui::Id {
    egui::Id::new("spare_strips")
}

/// Returns the meshes kept for the window of `context`. They hold nothing but
/// memory, so they live in egui's, not in the state.
pub(super) fn spare(context: &egui::Context) -> Arc<Spare> {
    context.data_mut(|data| {
        data.get_temp_mut_or_default::<Arc<Spare>>(spare_id())
            .clone()
    })
}

/// Forgets the meshes no frame has used for [`KEPT_FRAMES`].
pub(crate) fn tend(context: &egui::Context) {
    if let Some(spare) = context.data(|data| data.get_temp::<Arc<Spare>>(spare_id())) {
        spare.all().retain_mut(|(age, _)| {
            *age += 1;
            *age <= KEPT_FRAMES
        });
    }
}

/// Returns `painter` for the mesh number `number` of a plot, whose clip differs
/// from that of the one before by less than a pixel can show: egui joins
/// neighbors with the same clip into one large mesh, which is what [`PIECE`] is
/// to prevent.
pub(super) fn apart(painter: &egui::Painter, number: usize) -> egui::Painter {
    let mut clip = painter.clip_rect();
    if number % 2 == 1 {
        clip.max.x = clip.max.x.next_down();
    }
    painter.with_clip_rect(clip)
}

/// The last column of a [`Strip`], while its stretch goes on.
#[derive(Clone, Copy)]
struct Before {
    /// Its upper end.
    top: f32,
    /// Its lower end.
    bottom: f32,
    /// The place of its last value.
    last: f32,
    /// Where the strip has got to.
    at: f32,
    /// How far it goes on for the column to be a pixel wide.
    until: f32,
    /// Whether the column is the stretch's first.
    first: bool,
    /// Whether the column begins at `at`, with no width yet.
    open: bool,
}

/// Decimated traces as strips: one row of four vertices a column, joined to
/// the row before. A line that goes up and down each column gives the same
/// picture with three times the triangles.
///
/// Where the trace is steep, a slope between two columns would reach the full
/// height at a point, which the middle of no pixel need meet: a peak would be
/// drawn too low, and a jump with breaks. So a column that reaches far out of
/// its neighbor begins, or ends, with a step, and is a pixel wide.
pub(super) struct Strip {
    /// The strips so far.
    mesh: egui::Mesh,
    /// The trace's color.
    color: egui::Color32,
    /// Half the height of the solid part of a flat stretch.
    solid: f32,
    /// The same with the edge, over which the color fades.
    fade: f32,
    /// Half a pixel, points.
    half: f32,
    /// The column before, while the stretch goes on.
    before: Option<Before>,
}

impl Strip {
    /// A trace drawn with `stroke`, its edges fading over `feather` points, to
    /// add to `mesh`.
    pub(super) fn new(mesh: egui::Mesh, stroke: egui::Stroke, feather: f32) -> Self {
        let solid = (stroke.width - feather).max(0.0) / 2.0;
        Self {
            mesh,
            color: stroke.color,
            solid,
            fade: solid + feather.min(stroke.width),
            half: feather / 2.0,
            before: None,
        }
    }

    /// Adds the column at `x` that spans `top` to `bottom` and ends at
    /// `last`. It also reaches to the last value of the column before, so no
    /// jump between two columns is open.
    pub(super) fn column(&mut self, x: f32, top: f32, bottom: f32, last: f32) {
        let half = self.half;
        let Some(before) = self.before else {
            self.row(x, top, bottom);
            self.before = Some(Before {
                top,
                bottom,
                last,
                at: x,
                until: x + half,
                first: true,
                open: false,
            });
            return;
        };
        let (top, bottom) = (top.min(before.last), bottom.max(before.last));
        // How far each of the two reaches out of the other.
        let more = (before.top - top).max(bottom - before.bottom).max(0.0);
        let less = (top - before.top).max(before.bottom - bottom).max(0.0);
        let step = if more - less > STEP + (before.bottom - before.top) / 2.0 {
            let from = if before.open { before.until } else { before.at };
            Some(from.max(x - half))
        } else if less - more > STEP + (bottom - top) / 2.0 {
            if before.first {
                self.widen(half);
            }
            Some(before.until)
        } else {
            None
        };
        if let Some(edge) = step {
            self.row(edge, before.top, before.bottom);
            self.join();
            self.row(edge, top, bottom);
        }
        let from = step.unwrap_or(before.at);
        // A step to a column that stands out is the beginning of its pixel.
        let open = step.is_some() && x - half <= from;
        if !open {
            self.row(x.max(from), top, bottom);
            self.join();
        }
        let at = if open { from } else { x.max(from) };
        self.before = Some(Before {
            top,
            bottom,
            last,
            at,
            until: (x + half).max(if open { at + 2.0 * half } else { at + half }),
            first: false,
            open,
        });
    }

    /// Moves the last row to the left by `by`.
    fn widen(&mut self, by: f32) {
        let rows = self.mesh.vertices.len();
        for vertex in &mut self.mesh.vertices[rows - 4..] {
            vertex.pos.x -= by;
        }
    }

    /// Adds the four vertices of a column.
    fn row(&mut self, x: f32, top: f32, bottom: f32) {
        let clear = egui::Color32::TRANSPARENT;
        let vertex = |y: f32, color: egui::Color32| egui::epaint::Vertex {
            pos: egui::pos2(x, y),
            uv: egui::epaint::WHITE_UV,
            color,
        };
        // All at once: a plot has thousands of these.
        self.mesh.vertices.extend_from_slice(&[
            vertex(top - self.fade, clear),
            vertex(top - self.solid, self.color),
            vertex(bottom + self.solid, self.color),
            vertex(bottom + self.fade, clear),
        ]);
    }

    /// Joins the last two columns.
    fn join(&mut self) {
        // A plot has far fewer than 2^32 vertices: `u32` is egui's index.
        #[allow(clippy::cast_possible_truncation)]
        let end = self.mesh.vertices.len() as u32;
        // Four corners a row, `from` the one before to `to` the last.
        let (from, to) = (end - 8, end - 4);
        let corners = |edge: u32| {
            let [left, right] = [from + edge, to + edge];
            [left, left + 1, right, left + 1, right, right + 1]
        };
        for edge in 0..3 {
            self.mesh.indices.extend_from_slice(&corners(edge));
        }
    }

    /// Ends the stretch: the next column starts another. A stretch of one
    /// column is a bar as wide as the line.
    pub(super) fn end(&mut self) {
        let Some(before) = self.before.take() else {
            return;
        };
        let until = if before.first {
            let half = f32::midpoint(self.solid, self.fade);
            self.widen(half);
            before.at + half
        } else if before.open {
            before.until
        } else {
            return;
        };
        self.row(until, before.top, before.bottom);
        self.join();
    }

    /// Returns the triangles.
    pub(super) fn into_mesh(self) -> egui::Mesh {
        self.mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_is_used_again_once_nothing_draws_it_and_forgotten_after_a_while() {
        let context = egui::Context::default();
        let spare = spare(&context);
        let mut mesh = spare.take();
        mesh.reserve_vertices(1_000);
        let drawn = spare.keep(mesh);
        assert_eq!(spare.take().vertices.capacity(), 0, "it is being drawn");
        drop(drawn);
        assert!(spare.take().vertices.capacity() >= 1_000);
        assert!(spare.all().is_empty(), "taken");
        drop(spare.keep(egui::Mesh::default()));
        let frame = || {
            tend(&context);
            spare.all().len()
        };
        let kept: Vec<usize> = (0..15).map(|_| frame()).collect();
        assert_eq!((kept[0], kept[14]), (1, 0), "{kept:?}");
    }

    #[test]
    fn a_strip_holds_every_extreme_closes_jumps_and_draws_a_lone_column() {
        let stroke = egui::Stroke::new(2.0_f32, egui::Color32::WHITE);
        let mut strip = Strip::new(egui::Mesh::default(), stroke, 1.0);
        strip.column(1.0, 10.0, 20.0, 12.0);
        // A jump down the screen: the column reaches back to 12, and is a
        // pixel wide.
        strip.column(2.0, 40.0, 50.0, 45.0);
        strip.end();
        let rows = |strip: &Strip| -> Vec<(f32, f32, f32)> {
            let vertices = strip.mesh.vertices.chunks(4);
            vertices
                .map(|row| (row[0].pos.x, row[1].pos.y, row[2].pos.y))
                .collect()
        };
        let jump = [
            (1.0, 9.5, 20.5),
            (1.5, 9.5, 20.5),
            (1.5, 11.5, 50.5),
            (2.5, 11.5, 50.5),
        ];
        assert_eq!(rows(&strip), jump);
        // Two of the three spaces between the rows: a step has no width.
        assert_eq!(strip.mesh.indices.len(), 36);

        // A slope goes from column to column, as steep as it is.
        strip.column(4.0, 0.0, 40.0, 40.0);
        strip.column(5.0, 40.0, 80.0, 80.0);
        strip.end();
        assert_eq!(rows(&strip)[4..], [(4.0, -0.5, 40.5), (5.0, 39.5, 80.5)]);

        // Alone between two gaps: a bar as wide as the line, joined to nothing.
        strip.column(9.0, 30.0, 35.0, 30.0);
        strip.end();
        assert_eq!(rows(&strip)[6..], [(8.0, 29.5, 35.5), (10.0, 29.5, 35.5)]);
        assert_eq!(strip.mesh.indices.len(), 72);
        assert!(strip.mesh.is_valid());
        strip.end();
        assert_eq!(strip.mesh.vertices.len(), 32, "nothing to end");
    }

    /// Where `mesh` covers the middle of each pixel from 0 to `pixels`: the top
    /// and the bottom. As a graphics card has it, a middle on an edge belongs to
    /// what is right of it.
    fn covered(mesh: &egui::Mesh, pixels: u8) -> Vec<(f32, f32)> {
        let corner = |index: &u32| mesh.vertices[*index as usize].pos;
        let sides = |of: &[u32]| [(of[0], of[1]), (of[1], of[2]), (of[2], of[0])];
        let middles = (0..pixels).map(|pixel| f32::from(pixel) + 0.5);
        let at = |middle: f32| {
            let crossed = mesh.indices.chunks(3).flat_map(sides).filter_map(|(a, b)| {
                let (a, b) = (corner(&a), corner(&b));
                let part = (middle - a.x) / (b.x - a.x);
                (a.x.min(b.x)..a.x.max(b.x))
                    .contains(&middle)
                    .then_some(a.y + (b.y - a.y) * part)
            });
            crossed.fold((f32::INFINITY, f32::NEG_INFINITY), |(top, bottom), y| {
                (top.min(y), bottom.max(y))
            })
        };
        middles.map(at).collect()
    }

    /// Columns about a pixel apart, each a little off its place, as the first
    /// samples of columns are, all moved by `shift` of a pixel.
    fn strip_of(columns: &[(f32, f32, f32)], shift: f32) -> egui::Mesh {
        let stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
        let mut strip = Strip::new(egui::Mesh::default(), stroke, 1.0);
        let off = [0.0, 0.45, 0.1, 0.3, 0.0, 0.4, 0.2].into_iter().cycle();
        for (index, ((top, bottom, last), off)) in columns.iter().zip(off).enumerate() {
            let place = f32::from(u8::try_from(index).unwrap());
            strip.column(place + off + shift, *top, *bottom, *last);
        }
        strip.end();
        assert!(strip.mesh.is_valid());
        strip.mesh
    }

    #[test]
    fn a_spike_is_seen_whole_and_a_jump_has_no_breaks_wherever_they_lie_in_a_pixel() {
        let flat = (100.0, 100.0, 100.0);
        for at in 3..10 {
            let mut spike = vec![flat; 14];
            spike[at] = (10.0, 100.0, 100.0);
            // Up in one column and down again seven later.
            let mut jump = vec![flat; 7 + at];
            jump.extend([(10.0, 10.0, 10.0); 7]);
            jump.extend([flat; 7]);
            for shift in 0..20_u8 {
                let shift = f32::from(shift) / 20.0;
                let seen = covered(&strip_of(&spike, shift), 13);
                let whole = |&&(top, bottom): &&(f32, f32)| top <= 10.0 && bottom >= 100.0;
                let high = |&&(top, _): &&(f32, f32)| top < 90.0;
                let widths = (
                    seen.iter().filter(whole).count(),
                    seen.iter().filter(high).count(),
                );
                assert_eq!(widths, (1, 1), "a spike at {at} moved {shift}: {seen:?}");

                let pixels = u8::try_from(jump.len()).unwrap() - 1;
                let seen = covered(&strip_of(&jump, shift), pixels);
                for two in seen[2..].windows(2) {
                    let [(top, bottom), (next_top, next_bottom)] = two else {
                        unreachable!()
                    };
                    let meet = top <= next_bottom && next_top <= bottom;
                    assert!(meet, "a jump at {at} moved {shift}: {seen:?}");
                }
                assert_eq!(seen[2..].iter().filter(whole).count(), 2, "up and down");
            }
        }
    }

    #[test]
    #[ignore = "a measurement"]
    fn the_cost_of_a_strip() {
        let stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
        // A noise that needs no generator, and a spike in every eighth column.
        let noise = |index: u16| f32::from(index.wrapping_mul(40_503) >> 8) / 8.0;
        for (name, each) in [("noise", u16::MAX), ("spikes", 8)] {
            let column = |index: u16| {
                let up = if index % each == each - 1 { 200.0 } else { 0.0 };
                let (top, bottom) = (300.0 - noise(index) - up, 320.0 + noise(index + 7));
                (f32::from(index), top, bottom, f32::midpoint(top, bottom))
            };
            let columns: Vec<_> = (0..2_000).map(column).collect();
            let began = std::time::Instant::now();
            let mut vertices = 0;
            for _ in 0..1_000 {
                let mut strip = Strip::new(egui::Mesh::default(), stroke, 1.0);
                for (x, top, bottom, last) in &columns {
                    strip.column(*x, *top, *bottom, *last);
                }
                strip.end();
                vertices = std::hint::black_box(strip.mesh).vertices.len();
            }
            let each = began.elapsed() / 1_000;
            println!("{name}: {each:?} for 2 000 columns, {vertices} vertices");
        }
    }
}
