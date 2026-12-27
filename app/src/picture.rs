//! # Picture
//!
//! A plot as a picture file, SVG or PNG. The picture is made from the shapes
//! the plot painted, not from the screen: what lies over the plot (a notice, a
//! menu) is not in it, and its lines and letters stay sharp at any size. The
//! PNG is the SVG drawn at [`PNG_SCALE`] times its size, so the two are the
//! same picture.
//!
//! Text is written as the outlines of its letters, so a picture looks the same
//! where Octant's fonts are not installed.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/picture.rs` | Entry | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`request`] | fn | asks the dock to keep what a view paints; the pointer leaves the window first, so no hover box is in the picture |
//! | [`capture`] | fn | paints a view's content through a closure, and keeps the shapes when that view was asked for |
//! | [`take`] | fn | the shapes kept, once they are |
//! | [`forget`] | fn | withdraws a request |
//! | [`Painted`] | struct | the shapes, the area they are in and the color behind them; [`Painted::svg`], [`Painted::png`] |
//! | [`Format`] | enum | SVG or PNG; [`Format::of`] reads it from a path |
//! | [`file_name`] | fn | the name suggested for a plot's picture |
//! | [`PNG_SCALE`] | const | pixels of a PNG per point |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `eframe::egui` (its shapes and laid out text); `skrifa` (the outlines of letters, the crate egui draws them with); `egui_extras::image` (draws the SVG); [`crate::theme`] (the fonts, the color behind a plot) |
//! | Used by | [`crate::ui::dock`] ([`capture`]); [`crate::files`] (the command, the dialog and the worker) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::ViewId;
use crate::theme;
use eframe::egui;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

/// Pixels of a PNG per point of the plot.
pub(crate) const PNG_SCALE: f32 = 2.0;

/// The kind of picture file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    /// Shapes, sharp at any size.
    Svg,
    /// Pixels.
    Png,
}

impl Format {
    /// Returns the format the extension of `path` names.
    pub(crate) fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        if extension.eq_ignore_ascii_case("svg") {
            Some(Self::Svg)
        } else if extension.eq_ignore_ascii_case("png") {
            Some(Self::Png)
        } else {
            None
        }
    }
}

/// Returns the name suggested for the picture of the plot titled `title`: the
/// title without what a file name may not hold.
pub(crate) fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let name = name.trim_matches([' ', '.']);
    let name = if name.is_empty() { "plot" } else { name };
    format!("{name}.png")
}

/// What one plot painted.
#[derive(Clone, Debug)]
pub(crate) struct Painted {
    /// The plot's area.
    area: egui::Rect,
    /// The color behind it.
    background: egui::Color32,
    /// Its shapes, the first at the back.
    shapes: Vec<egui::epaint::ClippedShape>,
}

/// Where a request is.
#[derive(Clone)]
enum Request {
    /// The view is painted this many more times before it is kept: a plot
    /// draws the hover of the frame before, so one frame must pass without
    /// the pointer.
    Waiting(ViewId, u8),
    /// The view was painted.
    Done(Arc<Painted>),
}

/// Where the request is kept.
fn slot() -> egui::Id {
    egui::Id::new("octant_picture")
}

/// Asks for what `view` paints. The pointer leaves the window until it moves
/// again.
pub(crate) fn request(context: &egui::Context, view: ViewId) {
    context.input_mut(|input| input.pointer = egui::PointerState::default());
    context.data_mut(|data| data.insert_temp(slot(), Request::Waiting(view, 1)));
    context.request_repaint();
}

/// Withdraws the request.
pub(crate) fn forget(context: &egui::Context) {
    context.data_mut(|data| data.remove::<Request>(slot()));
}

/// Returns what the view asked for painted, once, when it has.
pub(crate) fn take(context: &egui::Context) -> Option<Arc<Painted>> {
    context.data_mut(|data| match data.get_temp::<Request>(slot()) {
        Some(Request::Done(painted)) => {
            data.remove::<Request>(slot());
            Some(painted)
        }
        _ => None,
    })
}

/// Paints `view` in `area` with `paint`, and keeps its shapes when they were
/// asked for.
pub(crate) fn capture(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    paint: impl FnOnce(&mut egui::Ui),
) {
    let context = ui.ctx().clone();
    let left = match context.data(|data| data.get_temp::<Request>(slot())) {
        Some(Request::Waiting(asked, left)) if asked == view => left,
        _ => return paint(ui),
    };
    if left > 0 {
        context.data_mut(|data| data.insert_temp(slot(), Request::Waiting(view, left - 1)));
        context.request_repaint();
        return paint(ui);
    }
    let layer = ui.layer_id();
    let from = context.graphics(|graphics| graphics.get(layer).map_or(0, |list| list.next_idx().0));
    paint(ui);
    let shapes = context.graphics(|graphics| {
        graphics.get(layer).map_or_else(Vec::new, |list| {
            list.all_entries().skip(from).cloned().collect()
        })
    });
    let painted = Painted {
        area,
        background: theme::active_palette(&context).plot_background,
        shapes,
    };
    context.data_mut(|data| data.insert_temp(slot(), Request::Done(Arc::new(painted))));
    context.request_repaint();
}

impl Painted {
    /// Returns the picture as an SVG document.
    pub(crate) fn svg(&self) -> String {
        let size = self.area.size();
        let fonts = theme::font_definitions();
        let mut svg = Svg {
            text: format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{0}\" height=\"{1}\" \
                 viewBox=\"0 0 {0} {1}\">\n",
                number(size.x),
                number(size.y)
            ),
            origin: self.area.min,
            fonts: &fonts,
        };
        svg.rect(self.area, &filled(self.background));
        let mut clip = self.area;
        let mut clips = 0_usize;
        for shape in &self.shapes {
            let wanted = shape.clip_rect.intersect(self.area);
            if !wanted.is_positive() {
                continue;
            }
            if wanted != clip {
                if clip != self.area {
                    svg.text.push_str("</g>\n");
                }
                clip = wanted;
                if clip != self.area {
                    clips += 1;
                    let _ = write!(svg.text, "<clipPath id=\"clip{clips}\">");
                    svg.rect(clip, "");
                    let _ = writeln!(svg.text, "</clipPath><g clip-path=\"url(#clip{clips})\">");
                }
            }
            svg.shape(&shape.shape);
        }
        if clip != self.area {
            svg.text.push_str("</g>\n");
        }
        svg.text.push_str("</svg>\n");
        svg.text
    }

    /// Returns the picture as a PNG file.
    ///
    /// # Errors
    ///
    /// Says why when it is too large to draw.
    #[allow(
        clippy::default_trait_access,
        reason = "the options are a type of resvg, which Octant does not depend on by name"
    )]
    pub(crate) fn png(&self) -> Result<Vec<u8>, String> {
        use eframe::icon_data::IconDataExt as _;
        let image = egui_extras::image::load_svg_bytes_with_size(
            self.svg().as_bytes(),
            egui::SizeHint::Scale(PNG_SCALE.into()),
            &Default::default(),
        )?;
        let side = |side: usize| u32::try_from(side).map_err(|error| error.to_string());
        egui::IconData {
            width: side(image.size[0])?,
            height: side(image.size[1])?,
            rgba: image
                .pixels
                .iter()
                .flat_map(egui::Color32::to_srgba_unmultiplied)
                .collect(),
        }
        .to_png_bytes()
    }
}

/// Returns `value` with at most two decimals; a place that is not a number is 0.
fn number(value: f32) -> String {
    let value = if value.is_finite() { value } else { 0.0 };
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// Returns the attributes `name` (`fill` or `stroke`) of `color`.
fn colored(name: &str, color: egui::Color32) -> String {
    let [red, green, blue, alpha] = color.to_srgba_unmultiplied();
    match alpha {
        0 => format!(" {name}=\"none\""),
        255 => format!(" {name}=\"#{red:02x}{green:02x}{blue:02x}\""),
        _ => format!(
            " {name}=\"#{red:02x}{green:02x}{blue:02x}\" {name}-opacity=\"{:.3}\"",
            f32::from(alpha) / 255.0
        ),
    }
}

/// Returns the attributes of an area filled with `color`.
fn filled(color: egui::Color32) -> String {
    colored("fill", color)
}

/// Returns the attributes of an area filled with `fill` and outlined with
/// `stroke`.
fn stroked(fill: egui::Color32, stroke: egui::Stroke) -> String {
    if stroke.is_empty() {
        return filled(fill);
    }
    format!(
        "{}{} stroke-width=\"{}\"",
        filled(fill),
        colored("stroke", stroke.color),
        number(stroke.width)
    )
}

/// An SVG document being written.
struct Svg<'a> {
    /// The document so far.
    text: String,
    /// The place on the screen that is the picture's top left corner.
    origin: egui::Pos2,
    /// The fonts the text was laid out with.
    fonts: &'a egui::FontDefinitions,
}

impl Svg<'_> {
    /// Writes a rectangle with `attributes`.
    fn rect(&mut self, rect: egui::Rect, attributes: &str) {
        let min = rect.min - self.origin;
        let _ = writeln!(
            self.text,
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{attributes}/>",
            number(min.x),
            number(min.y),
            number(rect.width()),
            number(rect.height())
        );
    }

    /// Writes the path through `points` with `attributes`.
    fn path(&mut self, points: &[egui::Pos2], closed: bool, attributes: &str) {
        if points.len() < 2 {
            return;
        }
        self.text.push_str("<path d=\"");
        for (index, point) in points.iter().enumerate() {
            let command = if index == 0 { 'M' } else { 'L' };
            let at = *point - self.origin;
            let _ = write!(self.text, "{command}{} {}", number(at.x), number(at.y));
        }
        let end = if closed { "Z" } else { "" };
        let _ = writeln!(self.text, "{end}\"{attributes}/>");
    }

    /// Writes an ellipse with `attributes`.
    fn ellipse(&mut self, center: egui::Pos2, radius: egui::Vec2, attributes: &str) {
        let center = center - self.origin;
        let _ = writeln!(
            self.text,
            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"{attributes}/>",
            number(center.x),
            number(center.y),
            number(radius.x),
            number(radius.y)
        );
    }

    /// Writes one of egui's shapes. A plot paints no curve and no callback.
    fn shape(&mut self, shape: &egui::Shape) {
        use egui::Shape;
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| self.shape(shape)),
            Shape::Circle(circle) => self.ellipse(
                circle.center,
                egui::Vec2::splat(circle.radius),
                &stroked(circle.fill, circle.stroke),
            ),
            Shape::Ellipse(ellipse) => self.ellipse(
                ellipse.center,
                ellipse.radius,
                &stroked(ellipse.fill, ellipse.stroke),
            ),
            Shape::LineSegment { points, stroke } => {
                self.path(points, false, &stroked(egui::Color32::TRANSPARENT, *stroke));
            }
            Shape::Path(path) => {
                let color = match path.stroke.color {
                    egui::epaint::ColorMode::Solid(color) => color,
                    egui::epaint::ColorMode::UV(_) => egui::Color32::TRANSPARENT,
                };
                let stroke = egui::Stroke::new(path.stroke.width, color);
                let attributes =
                    format!("{} stroke-linejoin=\"round\"", stroked(path.fill, stroke));
                self.path(&path.points, path.closed, &attributes);
            }
            Shape::Rect(rect) if rect.stroke.is_empty() => {
                self.rect(rect.rect, &filled(rect.fill));
            }
            Shape::Rect(rect) => {
                let half = rect.stroke.width / 2.0;
                let outline = match rect.stroke_kind {
                    egui::StrokeKind::Inside => rect.rect.shrink(half),
                    egui::StrokeKind::Middle => rect.rect,
                    egui::StrokeKind::Outside => rect.rect.expand(half),
                };
                self.rect(outline, &stroked(rect.fill, rect.stroke));
            }
            Shape::Text(text) => self.galley(text),
            Shape::Mesh(mesh) => self.mesh(mesh),
            Shape::Noop
            | Shape::QuadraticBezier(_)
            | Shape::CubicBezier(_)
            | Shape::Callback(_) => {}
        }
    }

    /// Writes a mesh: a trace's strip as one outline a stretch, any other
    /// triangle by triangle.
    fn mesh(&mut self, mesh: &egui::Mesh) {
        if let Some(stretches) = strip_outlines(mesh) {
            for (color, outline) in stretches {
                self.path(&outline, true, &filled(color));
            }
            return;
        }
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let corner = |index: usize| mesh.vertices[triangle[index] as usize];
            let corners = [corner(0), corner(1), corner(2)];
            self.path(
                &corners.map(|corner| corner.pos),
                true,
                &filled(corners[0].color),
            );
        }
    }

    /// Writes laid out text: its letters as outlines, one path for each run of
    /// one color.
    fn galley(&mut self, shape: &egui::epaint::TextShape) {
        let sections = &shape.galley.job.sections;
        let turn = egui::emath::Rot2::from_angle(shape.angle);
        let (mut section, mut byte) = (0_usize, 0_usize);
        let mut runs: Vec<(egui::Color32, String)> = Vec::new();
        for row in &shape.galley.rows {
            for glyph in &row.row.glyphs {
                while sections
                    .get(section + 1)
                    .is_some_and(|next| byte >= next.byte_range.start.0)
                {
                    section += 1;
                }
                byte += glyph.chr.len_utf8();
                let Some(format) = sections.get(section).map(|section| &section.format) else {
                    return;
                };
                let own = (row.row.visuals.mesh.vertices)
                    .get(glyph.first_vertex as usize)
                    .map_or(format.color, |vertex| vertex.color);
                let color = match shape.override_text_color {
                    Some(color) => color,
                    None if own == egui::Color32::PLACEHOLDER => shape.fallback_color,
                    None => own,
                }
                .gamma_multiply(shape.opacity_factor);
                let place = turn * (row.pos.to_vec2() + glyph.pos.to_vec2());
                let mut pen = Pen {
                    text: String::new(),
                    at: (shape.pos + place - self.origin).to_pos2(),
                    turn,
                };
                draw_letter(self.fonts, &format.font_id, glyph.chr, &mut pen);
                match runs.last_mut() {
                    Some((last, path)) if *last == color => path.push_str(&pen.text),
                    _ => runs.push((color, pen.text)),
                }
            }
            byte += usize::from(row.ends_with_newline);
        }
        for (color, path) in runs.iter().filter(|(_, path)| !path.is_empty()) {
            let _ = writeln!(self.text, "<path d=\"{path}\"{}/>", filled(*color));
        }
    }
}

/// Draws the letter `chr` of `font` with `pen`, from the first font of the
/// family that has it, as egui does.
fn draw_letter(fonts: &egui::FontDefinitions, font: &egui::FontId, chr: char, pen: &mut Pen) {
    let names = fonts.families.get(&font.family).into_iter().flatten();
    for data in names.filter_map(|name| fonts.font_data.get(name)) {
        let Ok(face) = FontRef::from_index(&data.font, data.index) else {
            continue;
        };
        let Some(glyph) = face.charmap().map(chr) else {
            continue;
        };
        if let Some(outline) = face.outline_glyphs().get(glyph) {
            let size = Size::new(font.size * data.tweak.scale);
            let settings = DrawSettings::unhinted(size, LocationRef::default());
            let _ = outline.draw(settings, pen);
        }
        return;
    }
}

/// Writes a letter's outline as SVG path commands.
struct Pen {
    /// The commands so far.
    text: String,
    /// Where the letter's origin is in the picture.
    at: egui::Pos2,
    /// How the text is turned.
    turn: egui::emath::Rot2,
}

impl Pen {
    /// Writes `command` and its points, given in the letter's own directions
    /// (up is positive).
    fn write(&mut self, command: char, points: &[(f32, f32)]) {
        self.text.push(command);
        for (index, (x, y)) in points.iter().enumerate() {
            let at = self.at + self.turn * egui::vec2(*x, -*y);
            let gap = if index > 0 { " " } else { "" };
            let _ = write!(self.text, "{gap}{} {}", number(at.x), number(at.y));
        }
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.write('M', &[(x, y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.write('L', &[(x, y)]);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.write('Q', &[(cx0, cy0), (x, y)]);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.write('C', &[(cx0, cy0), (cx1, cy1), (x, y)]);
    }

    fn close(&mut self) {
        self.text.push('Z');
    }
}

/// Returns the outlines of a decimated trace's strip (see `Strip` in
/// `app/src/ui/views/plot/overlay.rs`), one for each of its stretches with its
/// color, or `None` when `mesh` is not one: rows of four vertices, clear at
/// both ends and of one color between, each joined to the next or not. The
/// outline runs half way over the fading edge, which is where the line ends.
fn strip_outlines(mesh: &egui::Mesh) -> Option<Vec<(egui::Color32, Vec<egui::Pos2>)>> {
    /// The vertices of one column.
    type Row = [egui::epaint::Vertex; 4];
    let (rows, rest) = mesh.vertices.as_chunks::<4>();
    let clear = egui::Color32::TRANSPARENT;
    let is_row =
        |row: &Row| row[0].color == clear && row[3].color == clear && row[1].color == row[2].color;
    if rows.is_empty() || !rest.is_empty() || !rows.iter().all(is_row) {
        return None;
    }
    let mut joined = vec![false; rows.len()];
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let first = triangle.iter().min()? / 4;
        let last = triangle.iter().max()? / 4;
        if last != first + 1 {
            return None;
        }
        joined[first as usize] = true;
    }
    let edge = |row: &Row, side: usize| row[side].pos.lerp(row[side + 1].pos, 0.5);
    let mut stretches = Vec::new();
    let mut start = 0;
    for end in 0..rows.len() {
        if joined[end] {
            continue;
        }
        let stretch = &rows[start..=end];
        let mut outline: Vec<_> = stretch.iter().map(|row| edge(row, 0)).collect();
        outline.extend(stretch.iter().rev().map(|row| edge(row, 2)));
        stretches.push((stretch[0][1].color, outline));
        start = end + 1;
    }
    Some(stretches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_format_is_read_from_the_extension() {
        assert_eq!(Format::of(Path::new("a.svg")), Some(Format::Svg));
        assert_eq!(Format::of(Path::new("a.PNG")), Some(Format::Png));
        assert_eq!(Format::of(Path::new("a.jpg")), None);
        assert_eq!(Format::of(Path::new("a")), None);
    }

    #[test]
    fn a_suggested_name_is_one_a_file_may_have() {
        assert_eq!(
            file_name("hop/altitude, baro +2"),
            "hop-altitude, baro +2.png"
        );
        assert_eq!(file_name("a:b*?"), "a-b--.png");
        assert_eq!(file_name(" .. "), "plot.png");
    }

    #[test]
    fn numbers_are_short_and_always_numbers() {
        assert_eq!(number(1.0), "1");
        assert_eq!(number(-0.001), "0");
        assert_eq!(number(12.5), "12.5");
        assert_eq!(number(100.0), "100");
        assert_eq!(number(f32::NAN), "0");
        assert_eq!(number(f32::INFINITY), "0");
    }

    /// A picture of `shape`, clipped to `clip`, over black.
    fn painted(area: egui::Rect, clip: egui::Rect, shape: egui::Shape) -> Painted {
        Painted {
            area,
            background: egui::Color32::BLACK,
            shapes: vec![egui::epaint::ClippedShape {
                clip_rect: clip,
                shape,
            }],
        }
    }

    #[test]
    fn a_mesh_that_is_no_strip_is_written_as_triangles() {
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(10.0, 10.0));
        let mut mesh = egui::Mesh::default();
        mesh.add_colored_rect(area.shrink(2.0), egui::Color32::RED);
        assert!(strip_outlines(&mesh).is_none());
        let svg = painted(area, area, egui::Shape::mesh(mesh)).svg();
        assert_eq!(svg.matches("fill=\"#ff0000\"").count(), 2, "{svg}");
    }

    #[test]
    fn a_picture_starts_at_the_plots_corner_and_keeps_the_clipping() {
        let area = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(40.0, 20.0));
        let lane = egui::Rect::from_min_size(egui::pos2(110.0, 50.0), egui::vec2(100.0, 20.0));
        let stroke = egui::Shape::line_segment(
            [egui::pos2(100.0, 60.0), egui::pos2(140.0, 60.0)],
            egui::Stroke::new(1.0_f32, egui::Color32::WHITE),
        );
        let painted = painted(area, lane, stroke);
        let svg = painted.svg();
        assert!(svg.contains("d=\"M0 10L40 10\""), "{svg}");
        assert!(
            svg.contains("<rect x=\"10\" y=\"0\" width=\"30\" height=\"20\"/>"),
            "{svg}"
        );
        let image = eframe::icon_data::from_png_bytes(&painted.png().unwrap()).unwrap();
        assert_eq!((image.width, image.height), (80, 40));
        let pixel = |x: usize, y: usize| image.rgba[(y * 80 + x) * 4];
        assert_eq!(pixel(4, 20), 0, "outside the lane");
        assert_eq!(pixel(40, 20), 255, "on the line");
    }
}
