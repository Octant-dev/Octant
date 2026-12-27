//! # Map
//!
//! Draws a part of the Earth as a flat map, off screen: how far east goes
//! across and how far north goes up, both by the degree.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/map.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`MapView`] | struct | which part of the Earth, how large the picture is, and its colors |
//! | [`MapColors`] | struct | the colors of the sea, the land and the coast, or how much of the photographs |
//! | [`MapRenderer::new`] | fn | makes ready to draw maps on the graphics device of a [`Studio`] |
//! | [`MapRenderer::draw`] | fn | draws one picture and waits for it |
//!
//! ## Design
//!
//! The maps are those of the 3D view (see `scene/assets/earth`), whose picture
//! of the coast has points 4.9 km wide. Seen from nearer than that, the part
//! shown is drawn from the outlines themselves (see [`crate::coast`]), so that
//! the coast is sharp, and right to about 100 m, however near one looks.
//!
//! East of 180° E the map goes on with 180° W, as often as it is asked for.
//! Past the poles the picture is empty.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::card::{sampler, store};
use crate::coast::Coast;
use crate::device::{Card, Picture, Sheet};
use crate::programs::{group, OUT};
use crate::studio::{Earth, Studio};
use wgpu::{BindingResource as Bound, TextureFormat as Format, TextureUsages as Usage};

/// Numbers of the shader's `Map`.
const NUMBERS: usize = 20;
/// The one that says whether the outlines are drawn.
const NEAR: usize = 2;

/// The colors of a map: red, green and blue, as on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapColors {
    /// The sea.
    pub sea: [u8; 3],
    /// The land.
    pub land: [u8; 3],
    /// The line between them.
    pub coast: [u8; 3],
    /// How much of the photographs shows in place of the colors, 0 to 1.
    pub photograph: f32,
    /// How strongly forests, deserts and ridges show in the land's color, 0 to 1.
    pub relief: f32,
}

/// Which part of the Earth to draw, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapView {
    /// The latitude and longitude in the middle, degrees.
    pub middle: [f64; 2],
    /// Degrees from the bottom to the top, and from the left to the right.
    pub span: [f64; 2],
    /// Points across and down.
    pub size: [u32; 2],
    /// The colors.
    pub colors: MapColors,
}

/// A graphics device with the Earth's map on it.
pub struct MapRenderer {
    /// The device.
    card: Card,
    /// The program.
    pipe: wgpu::RenderPipeline,
    /// The shader's `Map`.
    numbers: wgpu::Buffer,
    /// The Earth.
    earth: Earth,
    /// Reads the Earth, which goes around.
    wrap: wgpu::Sampler,
    /// Reads what ends at its edge.
    clamped: wgpu::Sampler,
    /// The outlines, for what is seen from near.
    coast: Coast,
    /// What is drawn into, for the last size asked for.
    target: Option<Target>,
}

/// What a picture of one size needs.
struct Target {
    /// The finished picture.
    sheet: Sheet,
    /// The land's share, drawn from the outlines.
    near: wgpu::Texture,
    /// What the program reads.
    group: wgpu::BindGroup,
}

impl MapRenderer {
    /// Makes ready to draw maps on the graphics device of `studio`.
    ///
    /// # Errors
    ///
    /// Says in words why there is no map: no device, or one that refuses it.
    pub fn new(studio: &Studio) -> Result<Self, String> {
        let equipment = studio.equipment()?;
        let earth = equipment.earth()?;
        let card = equipment.card.clone();
        let device = &card.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("map"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/map.wgsl").into()),
        });
        let pipe = pipe(device, &module);
        let numbers = store(
            device,
            &card.queue,
            &[0; NUMBERS * 4],
            wgpu::BufferUsages::UNIFORM,
        );
        card.check()?;
        Ok(Self {
            pipe,
            numbers,
            earth,
            wrap: sampler(device, wgpu::AddressMode::Repeat, 1, false),
            clamped: sampler(device, wgpu::AddressMode::ClampToEdge, 1, false),
            coast: Coast::read(),
            target: None,
            card,
        })
    }

    /// The graphics device's name.
    #[must_use]
    pub fn device_name(&self) -> &str {
        &self.card.info.name
    }

    /// Draws one picture and waits for it.
    ///
    /// # Errors
    ///
    /// When the graphics device was lost or refuses the work.
    pub fn draw(&mut self, view: &MapView) -> Result<Picture, String> {
        let size = Sheet::allowed(view.size);
        let target = match self.target.take().filter(|target| target.sheet.is_of(size)) {
            Some(target) => target,
            None => self.target(size),
        };
        let numbers = numbers(view, size, self.earth.points);
        if numbers[NEAR] > 0.0 {
            let share = self.coast.share(view.middle, view.span, size);
            self.card.queue.write_texture(
                target.near.as_image_copy(),
                &share,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size[0]),
                    rows_per_image: None,
                },
                target.near.size(),
            );
        }
        let bytes: Vec<u8> = numbers.into_iter().flat_map(f32::to_le_bytes).collect();
        self.card.queue.write_buffer(&self.numbers, 0, &bytes);
        let mut encoder = self
            .card
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.sheet.view(),
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &target.group, &[]);
            pass.draw(0..3, 0..1);
        }
        target.sheet.copy(&mut encoder);
        let sent = self.card.queue.submit([encoder.finish()]);
        let picture = target.sheet.read(&self.card, sent);
        self.target = Some(target);
        picture
    }

    /// Makes what a picture of this size needs.
    fn target(&self, size: [u32; 2]) -> Target {
        let device = &self.card.device;
        let near = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("coast from near"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Format::R8Unorm,
            usage: Usage::TEXTURE_BINDING | Usage::COPY_DST,
            view_formats: &[],
        });
        let share = near.create_view(&wgpu::TextureViewDescriptor::default());
        let mut bound = vec![
            (0, self.numbers.as_entire_binding()),
            (1, Bound::Sampler(&self.wrap)),
            (5, Bound::TextureView(&share)),
            (6, Bound::Sampler(&self.clamped)),
        ];
        bound.extend((2..).zip(self.earth.pictures.iter().map(Bound::TextureView)));
        Target {
            sheet: Sheet::new(device, size),
            group: group(device, &self.pipe, &bound),
            near,
        }
    }
}

/// Builds the program.
fn pipe(device: &wgpu::Device, module: &wgpu::ShaderModule) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("map"),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_map"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_map"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(OUT.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The shader's `Map` for a picture of `size`, with a coast picture of `points`
/// across and down.
// What is rounded here is less than a thousandth of a point of the picture.
#[allow(clippy::cast_possible_truncation)]
fn numbers(view: &MapView, size: [u32; 2], points: [f64; 2]) -> [f32; NUMBERS] {
    let [latitude, longitude] = view.middle;
    let middle = [
        (longitude + 180.0).rem_euclid(360.0) / 360.0 * points[0],
        (90.0 - latitude) / 180.0 * points[1],
    ];
    let [width, height] = size.map(f64::from);
    let step = [
        view.span[1] / 360.0 * points[0] / width,
        view.span[0] / 180.0 * points[1] / height,
    ];
    let colors = &view.colors;
    let [sea, land, coast] = [colors.sea, colors.land, colors.coast].map(|c| c.map(light));
    let places = [
        middle[0],
        middle[1],
        if step[0].max(step[1]) < 1.0 { 1.0 } else { 0.0 },
        0.0,
        step[0],
        step[1],
        width / 2.0,
        height / 2.0,
    ];
    let mut numbers = [0.0; NUMBERS];
    for (number, place) in numbers.iter_mut().zip(places) {
        *number = place as f32;
    }
    let inks = [
        (sea, colors.photograph),
        (land, colors.relief),
        (coast, 1.0),
    ];
    for (row, (color, last)) in numbers[8..].chunks_mut(4).zip(inks) {
        row[..3].copy_from_slice(&color);
        row[3] = last;
    }
    numbers
}

/// How much light a screen's step `c` stands for, 0 to 1.
fn light(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A map in three plain colors.
    fn view(middle: [f64; 2], span: [f64; 2], size: [u32; 2]) -> MapView {
        MapView {
            middle,
            span,
            size,
            colors: MapColors {
                sea: [0, 0, 255],
                land: [255, 0, 0],
                coast: [0, 255, 0],
                photograph: 0.0,
                relief: 0.0,
            },
        }
    }

    #[test]
    fn land_and_sea_are_where_they_should_be_all_around_the_earth() {
        // CI has no graphics device: then there is nothing to draw with.
        let Ok(mut renderer) = MapRenderer::new(&Studio::default()) else {
            return;
        };
        for turn in [-360.0, 0.0, 720.0] {
            let whole = view([0.0, turn], [200.0, 360.0], [720, 400]);
            let picture = renderer.draw(&whole).unwrap();
            assert_eq!(picture.size, [720, 400]);
            let color = |latitude: f64, longitude: f64| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let [x, y] = [(longitude + 180.0) * 2.0, (100.0 - latitude) * 2.0]
                    .map(|place| place as usize);
                let at = (y * 720 + x) * 4;
                <[u8; 4]>::try_from(&picture.pixels[at..at + 4]).unwrap()
            };
            for (name, latitude, longitude) in [
                ("Brazil", -10.0, -55.0),
                ("Chad", 15.0, 18.0),
                ("Australia", -25.0, 134.0),
            ] {
                let [red, _, blue, _] = color(latitude, longitude);
                assert!(red > 200 && blue < 60, "{name}: {red} {blue}");
            }
            for (name, latitude, longitude) in
                [("the Pacific", 0.0, -140.0), ("the Atlantic", 30.0, -45.0)]
            {
                let [red, _, blue, _] = color(latitude, longitude);
                assert!(blue > 200 && red < 60, "{name}: {red} {blue}");
            }
            assert_eq!(color(95.0, 0.0)[3], 0, "past the pole");
        }
        // From near, by the outlines: the Cape is land, and the sea beside it is not.
        let near = view([28.5, -80.5], [0.5, 0.5], [500, 500]);
        let picture = renderer.draw(&near).unwrap();
        let color = |x: usize, y: usize| picture.pixels[(y * 500 + x) * 4];
        assert!(color(145, 142) > 200, "28.608 N, 80.605 W");
        assert!(color(300, 300) < 60, "28.45 N, 80.45 W");
    }
}
