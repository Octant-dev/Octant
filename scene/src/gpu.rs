//! # Renderer
//!
//! Draws a scene off screen, in a [`Studio`], and reads the picture back.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/gpu.rs` | Scene | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Renderer::new`] | fn | puts a scene on the graphics device of a studio |
//! | [`Renderer::draw`] | fn | draws one picture and waits for it |
//! | [`Shot`] | struct | a picture and how it was taken |
//! | [`Renderer::device_name`] | fn | the device's name, for the log |
//!
//! ## Design
//!
//! The ground is the Earth itself (see [`crate::earth`]), drawn behind the model.
//! One picture is: the shadows the sun throws; the model and the sky, at four
//! samples a point; the thrusters' puffs; the fire, marched at half the width
//! and height; the glow, halved five times and added back; the path flown, on a
//! layer of its own (see [`crate::curtain`]); and the film curve.
//! The model is one draw: every corner names its part, whose matrix the card
//! looks up.
//!
//! A graphics chip inside the processor draws the scene at 0.6 of the width and
//! height and stretches it, which keeps such a computer fluent.
//!
//! The device itself, and how a picture comes back from it, are in
//! [`crate::device`]; what all scenes share there is in [`crate::studio`].
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::card::{picture, sampler, store, texture};
use crate::curtain::{Curtain, Layer};
use crate::description::{Fuel, Scene, MAX_FIRES, MAX_JETS};
use crate::device::{Card, Picture, Sheet};
use crate::math::{cross, dot, mul, unit, Mat, Vec3};
use crate::model::{Model, MAX_SKINS};
use crate::pose::{Pose, View};
use crate::programs::{group, Pipes, DEPTH, LIGHT, OUT};
use crate::relief::{shown, Relief, Terrain};
use crate::sight::{aspect, tangent, Sight};
use crate::studio::Studio;
use crate::threads::{each, joined};
use std::sync::Arc;
use wgpu::{BindingResource as Bound, TextureFormat as Format, TextureUsages as Usage};

/// Points along the side of the shadow picture.
const SHADOW: u32 = 2_048;
/// How many times the glow is halved.
const LEVELS: u32 = 6;
/// Numbers of the shader's `View`.
const VIEW: usize = 92;
/// The nearest the camera sees, m. There is no farthest: depth is one over the distance.
const NEAR: f32 = 0.5;
/// Most fires in one picture: the scene's, and the air that glows in an entry.
const MAX_PLUMES: usize = MAX_FIRES + 1;
/// Numbers of the shader's `Plume`.
const PLUME: usize = 12;
/// Corners of one puff: twelve sides of two triangles.
const PUFF: u32 = 72;

/// Numbers as the bytes the card reads.
fn bytes(numbers: impl IntoIterator<Item = f32>) -> Vec<u8> {
    numbers.into_iter().flat_map(f32::to_le_bytes).collect()
}

/// A picture and how it was taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    /// The picture.
    pub picture: Picture,
    /// Where on it a place is.
    pub sight: Sight,
}

/// A graphics device with a scene on it.
pub struct Renderer {
    /// The device.
    card: Card,
    /// The share of the width and height that is drawn.
    share: f32,
    /// The programs.
    pipes: Pipes,
    /// The buffers and pictures of the scene.
    held: Held,
    /// What the model's program reads.
    scene: wgpu::BindGroup,
    /// What the sky's program reads.
    sky: wgpu::BindGroup,
    /// What the shadow's program reads.
    cast: wgpu::BindGroup,
    /// What the puffs' program reads.
    puff: wgpu::BindGroup,
    /// The path flown.
    curtain: Curtain,
    /// The real ground; made for the first picture with one.
    terrain: Option<Terrain>,
    /// The Earth's pictures, for its program.
    earth: [wgpu::TextureView; 3],
    /// Compares depths in the shadow.
    test: wgpu::Sampler,
    /// What the last pass lays over a picture without a path: nothing.
    clear: wgpu::TextureView,
    /// The pictures drawn into, for the last size asked for.
    target: Option<Target>,
}

/// The scene's buffers and pictures on the device.
struct Held {
    /// The corners.
    corners: wgpu::Buffer,
    /// The triangles.
    triangles: wgpu::Buffer,
    /// How many corners the triangles name.
    count: u32,
    /// The shader's `View`.
    view: wgpu::Buffer,
    /// Every part's matrix.
    parts: wgpu::Buffer,
    /// The fires.
    plumes: wgpu::Buffer,
    /// The puffs.
    puffs: wgpu::Buffer,
    /// The shadows.
    shadow: wgpu::TextureView,
    /// Noise that repeats without a seam.
    noise: wgpu::TextureView,
    /// Reads pictures that repeat.
    wrap: wgpu::Sampler,
    /// Reads pictures that end at their edge.
    clamped: wgpu::Sampler,
}

/// The pictures drawn into.
struct Target {
    /// The finished picture.
    sheet: Sheet,
    /// Light, four samples a point.
    color: wgpu::TextureView,
    /// Light, one sample a point.
    resolved: wgpu::TextureView,
    /// Depth.
    depth: wgpu::TextureView,
    /// Fire.
    flames: wgpu::TextureView,
    /// Glow, each half the one before.
    glow: Vec<wgpu::TextureView>,
    /// What the fire's program reads.
    fire: wgpu::BindGroup,
    /// What the bright pass reads.
    bright: wgpu::BindGroup,
    /// What each halving reads.
    down: Vec<wgpu::BindGroup>,
    /// What each adding back reads.
    up: Vec<wgpu::BindGroup>,
    /// What the last pass reads.
    last: wgpu::BindGroup,
    /// The path's layer, and what the last pass reads with it; made for the
    /// first picture with a path.
    layer: Option<(Layer, wgpu::BindGroup)>,
}

impl Renderer {
    /// Puts `scene` on the graphics device of `studio`.
    ///
    /// # Errors
    ///
    /// Says in words why there is no picture: no device, or one too small for
    /// the scene.
    pub fn new(studio: &Studio, scene: &Scene) -> Result<Self, String> {
        let equipment = studio.equipment()?;
        let card = equipment.card.clone();
        let (device, queue, info) = (&card.device, &card.queue, &card.info);
        let model = &scene.model;
        let most = device.limits().max_buffer_size;
        if model.corners.len() as u64 > most || model.triangles.len() as u64 * 4 > most {
            return Err(format!("the model is too large for {}", info.name));
        }
        // Side by side: the first scene of a studio waits for its programs.
        let (pipes, earth, skins, noise) = std::thread::scope(|on| {
            let pipes = on.spawn(|| equipment.pipes());
            let earth = on.spawn(|| equipment.earth());
            let skins = on.spawn(|| skins(&card, model));
            let noise = equipment.noise();
            (joined(pipes), joined(earth), joined(skins), noise)
        });
        let (pipes, earth, skins) = (pipes?, earth?.pictures, skins?);
        let held = Held::new(device, queue, model, noise?);
        let materials = store(
            device,
            queue,
            &bytes(model.materials.iter().flatten().copied()),
            wgpu::BufferUsages::STORAGE,
        );
        let test = sampler(device, wgpu::AddressMode::ClampToEdge, 1, true);
        let mut bound = vec![
            (0, held.view.as_entire_binding()),
            (1, held.parts.as_entire_binding()),
            (2, materials.as_entire_binding()),
            (7, Bound::Sampler(&held.wrap)),
            (8, Bound::TextureView(&held.shadow)),
            (9, Bound::Sampler(&test)),
            (10, Bound::TextureView(&held.noise)),
        ];
        for (binding, picture) in [3, 4, 5, 6, 17, 18].into_iter().zip(&skins) {
            bound.push((binding, Bound::TextureView(picture)));
        }
        let of_earth = || (20..).zip(earth.iter().map(Bound::TextureView));
        bound.extend(of_earth());
        let group = |pipe, bound: &[(u32, Bound<'_>)]| group(device, pipe, bound);
        let scene_group = group(&pipes.model, &bound);
        let mut far = vec![
            (0, held.view.as_entire_binding()),
            (7, Bound::Sampler(&held.wrap)),
            (8, Bound::TextureView(&held.shadow)),
            (9, Bound::Sampler(&test)),
            (10, Bound::TextureView(&held.noise)),
        ];
        far.extend(of_earth());
        let sky = group(&pipes.sky, &far);
        let cast = group(
            &pipes.cast,
            &[
                (0, held.view.as_entire_binding()),
                (1, held.parts.as_entire_binding()),
            ],
        );
        let puff = group(
            &pipes.puff,
            &[
                (0, held.view.as_entire_binding()),
                (19, held.puffs.as_entire_binding()),
            ],
        );
        let clear = picture(device, queue, &image::RgbaImage::new(1, 1), OUT);
        let curtain = Curtain::new(device, queue);
        card.check()?;
        Ok(Self {
            share: if info.device_type == wgpu::DeviceType::DiscreteGpu {
                1.0
            } else {
                0.6
            },
            card,
            pipes,
            held,
            scene: scene_group,
            sky,
            cast,
            puff,
            curtain,
            terrain: None,
            earth,
            test,
            clear,
            target: None,
        })
    }

    /// The graphics device's name.
    #[must_use]
    pub fn device_name(&self) -> &str {
        &self.card.info.name
    }

    /// Draws one picture of `scene`, which must be the one the renderer was
    /// made with, and waits for it.
    ///
    /// # Errors
    ///
    /// When the graphics device was lost or refuses the work.
    pub fn draw(&mut self, scene: &Scene, view: &View) -> Result<Shot, String> {
        let size = Sheet::allowed(view.size);
        let mut target = match self.target.take().filter(|target| target.sheet.is_of(size)) {
            Some(target) => target,
            None => self.target(size),
        };
        let pose = Pose::new(scene, view);
        let write = |buffer, data: Vec<u8>| self.card.queue.write_buffer(buffer, 0, &data);
        write(&self.held.view, bytes(numbers(&pose, view.seconds, size)));
        write(
            &self.held.parts,
            bytes(pose.parts.iter().flatten().copied()),
        );
        write(&self.held.plumes, bytes(plumes(&pose)));
        write(
            &self.held.puffs,
            bytes(pose.puffs.iter().flat_map(|p| {
                let (at, way) = (p.at, p.direction);
                [at[0], at[1], at[2], p.length, way[0], way[1], way[2], 0.0]
            })),
        );
        let puffs = u32::try_from(pose.puffs.len()).unwrap_or(0);
        if let Some(path) = &view.path {
            let card = (&self.card.device, &self.card.queue);
            let with = (&self.pipes, &self.held.view);
            self.curtain.set(card, with, (path, &pose, self.share));
            if target.layer.is_none() {
                let layer = Layer::new(card.0, self.drawn(size));
                let light = [&target.resolved, &target.flames, &target.glow[0]];
                let last = self.last(&target.depth, light, &layer.resolved);
                target.layer = Some((layer, last));
            }
        }
        let relief = shown(view.relief.as_ref(), &pose);
        if let Some(relief) = relief {
            self.land(relief, &pose);
        }
        let with = (view.path.is_some(), relief.is_some());
        let sent = self.submit(&target, puffs, with);
        let picture = target.sheet.read(&self.card, sent);
        self.target = Some(target);
        Ok(Shot {
            picture: picture?,
            sight: Sight::of(&pose, size),
        })
    }

    /// Takes the real ground for the picture `pose`.
    fn land(&mut self, relief: &Arc<Relief>, pose: &Pose) {
        let (device, queue) = (&self.card.device, &self.card.queue);
        let terrain = self.terrain.get_or_insert_with(|| {
            let mut bound = vec![
                (0, self.held.view.as_entire_binding()),
                (7, Bound::Sampler(&self.held.wrap)),
                (8, Bound::TextureView(&self.held.shadow)),
                (9, Bound::Sampler(&self.test)),
                (10, Bound::TextureView(&self.held.noise)),
            ];
            bound.extend((20..).zip(self.earth.iter().map(Bound::TextureView)));
            Terrain::new((device, queue), &self.pipes, &bound, relief)
        });
        terrain.set(queue, relief, pose);
    }

    /// Sends the work of one picture to the device, with the path flown and with
    /// the real ground or not.
    fn submit(
        &self,
        target: &Target,
        puffs: u32,
        (path, land): (bool, bool),
    ) -> wgpu::SubmissionIndex {
        let mut encoder = self
            .card
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: Some(deep(&self.held.shadow, 1.0)),
                ..Default::default()
            });
            self.model(&mut pass, &self.pipes.cast, &self.cast);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color,
                    resolve_target: Some(&target.resolved),
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(deep(&target.depth, 0.0)),
                ..Default::default()
            });
            self.model(&mut pass, &self.pipes.model, &self.scene);
            if let Some(terrain) = self.terrain.as_ref().filter(|_| land) {
                terrain.draw(&mut pass, &self.pipes);
            }
            pass.set_pipeline(&self.pipes.sky);
            pass.set_bind_group(0, &self.sky, &[]);
            pass.draw(0..3, 0..1);
            if puffs > 0 {
                pass.set_pipeline(&self.pipes.puff);
                pass.set_bind_group(0, &self.puff, &[]);
                pass.draw(0..PUFF, 0..puffs);
            }
        }
        let layer = target.layer.as_ref().filter(|_| path);
        if let Some((layer, _)) = layer {
            self.curtain
                .draw(&mut encoder, &self.pipes, (layer, &target.depth));
        }
        let mut full = |to: &wgpu::TextureView, pipe, group, keep: bool| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: to,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: if keep {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        };
        let (pipes, glow) = (&self.pipes, &target.glow);
        full(&target.flames, &pipes.fire, &target.fire, false);
        full(&glow[0], &pipes.bright, &target.bright, false);
        for (to, group) in glow[1..].iter().zip(&target.down) {
            full(to, &pipes.down, group, false);
        }
        for (to, group) in glow.iter().zip(&target.up).rev() {
            full(to, &pipes.up, group, true);
        }
        let last = layer.map_or(&target.last, |(_, last)| last);
        full(&target.sheet.view(), &pipes.last, last, false);
        target.sheet.copy(&mut encoder);
        self.card.queue.submit([encoder.finish()])
    }

    /// Draws the model with `pipe`.
    fn model(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipe: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
    ) {
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, group, &[]);
        pass.set_vertex_buffer(0, self.held.corners.slice(..));
        pass.set_index_buffer(self.held.triangles.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.held.count, 0, 0..1);
    }

    /// How many points are drawn for a finished picture of this size.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn drawn(&self, size: [u32; 2]) -> [u32; 2] {
        size.map(|side| ((side as f32 * self.share).round() as u32).max(1))
    }

    /// What the last pass reads: the depth, the light, the fire and the glow,
    /// and what it lays `over` them.
    fn last(
        &self,
        depth: &wgpu::TextureView,
        [light, flames, glow]: [&wgpu::TextureView; 3],
        over: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        group(
            &self.card.device,
            &self.pipes.last,
            &[
                (0, self.held.view.as_entire_binding()),
                (12, Bound::TextureView(depth)),
                (13, Bound::TextureView(light)),
                (14, Bound::TextureView(flames)),
                (15, Bound::TextureView(glow)),
                (16, Bound::Sampler(&self.held.clamped)),
                (25, Bound::TextureView(over)),
            ],
        )
    }

    /// The pictures for a finished picture of this size.
    fn target(&self, size: [u32; 2]) -> Target {
        let device = &self.card.device;
        let [width, height] = self.drawn(size);
        let make = |w: u32, h: u32, samples, format, usage| {
            texture(device, [w.max(1), h.max(1)], samples, format, usage)
        };
        let seen = Usage::TEXTURE_BINDING;
        let color = make(width, height, 4, LIGHT, Usage::empty());
        let resolved = make(width, height, 1, LIGHT, seen);
        let depth = make(width, height, 4, DEPTH, seen);
        let flames = make(width.div_ceil(2), height.div_ceil(2), 1, LIGHT, seen);
        let glow: Vec<_> = (1..=LEVELS)
            .map(|i| make(width >> i, height >> i, 1, LIGHT, seen))
            .collect();
        let smooth = || (16, Bound::Sampler(&self.held.clamped));
        let from = |pipe, t| group(device, pipe, &[(13, Bound::TextureView(t)), smooth()]);
        Target {
            sheet: Sheet::new(device, size),
            fire: group(
                device,
                &self.pipes.fire,
                &[
                    (0, self.held.view.as_entire_binding()),
                    (7, Bound::Sampler(&self.held.wrap)),
                    (10, Bound::TextureView(&self.held.noise)),
                    (11, self.held.plumes.as_entire_binding()),
                    (12, Bound::TextureView(&depth)),
                ],
            ),
            bright: group(
                device,
                &self.pipes.bright,
                &[
                    (13, Bound::TextureView(&resolved)),
                    (14, Bound::TextureView(&flames)),
                    smooth(),
                ],
            ),
            down: glow[..glow.len() - 1]
                .iter()
                .map(|t| from(&self.pipes.down, t))
                .collect(),
            up: glow[1..].iter().map(|t| from(&self.pipes.up, t)).collect(),
            last: self.last(&depth, [&resolved, &flames, &glow[0]], &self.clear),
            layer: None,
            color,
            resolved,
            depth,
            flames,
            glow,
        }
    }
}

/// A depth picture, cleared to `far`.
fn deep(view: &wgpu::TextureView, far: f32) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(far),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

impl Held {
    /// Puts the model on the device, beside the `noise` that is there.
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &Model,
        noise: wgpu::TextureView,
    ) -> Self {
        let storage = wgpu::BufferUsages::STORAGE;
        let triangles: Vec<u8> = model
            .triangles
            .iter()
            .flat_map(|index| index.to_le_bytes())
            .collect();
        let store = |data: &[u8], usage| store(device, queue, data, usage);
        Self {
            corners: store(&model.corners, wgpu::BufferUsages::VERTEX),
            triangles: store(&triangles, wgpu::BufferUsages::INDEX),
            count: u32::try_from(model.triangles.len()).unwrap_or(u32::MAX),
            view: store(&[0; VIEW * 4], wgpu::BufferUsages::UNIFORM),
            parts: store(&vec![0; model.nodes.len() * 64], storage),
            plumes: store(&[0; MAX_PLUMES * PLUME * 4], storage),
            puffs: store(&[0; MAX_JETS * 32], storage),
            shadow: texture(device, [SHADOW; 2], 1, DEPTH, Usage::TEXTURE_BINDING),
            noise,
            wrap: sampler(device, wgpu::AddressMode::Repeat, 8, false),
            clamped: sampler(device, wgpu::AddressMode::ClampToEdge, 1, false),
        }
    }
}

/// Puts the model's pictures on the device, with white in place of those it does
/// not have.
fn skins(card: &Card, model: &Model) -> Result<Vec<wgpu::TextureView>, String> {
    let white = image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4]));
    let places: [usize; MAX_SKINS * 2] = std::array::from_fn(|i| i);
    let made = each(places, |i| {
        let map = model.skins.get(i / 2).map_or(&white, |skin| &skin[i % 2]);
        let format = if i % 2 == 0 { OUT } else { Format::Rgba8Unorm };
        card.checked(|| picture(&card.device, &card.queue, map, format))
    });
    made.into_iter().collect()
}

/// The fires as the shader reads them.
fn plumes(pose: &Pose) -> Vec<f32> {
    pose.plumes
        .iter()
        .flat_map(|p| {
            let (at, way) = (p.at, p.direction);
            let fuel = match p.fuel {
                Fuel::Solid => 0.0,
                Fuel::Methane => 1.0,
                Fuel::Hydrogen => 2.0,
                Fuel::Plasma => 3.0,
            };
            [
                at[0], at[1], at[2], p.radius, way[0], way[1], way[2], fuel, p.power, 0.0, 0.0, 0.0,
            ]
        })
        .collect()
}

/// A matrix from its rows.
fn rows(rows: [[f32; 4]; 4]) -> Mat {
    std::array::from_fn(|i| rows[i % 4][i / 4])
}

/// The shader's `View`: the camera, the sun's view for the shadows, the sky and
/// the light the fire throws.
#[allow(clippy::cast_possible_truncation)]
fn numbers(pose: &Pose, seconds: f64, size: [u32; 2]) -> Vec<f32> {
    let aspect = aspect(size);
    let eye = pose.eye;
    let [right, up, forward] = pose.axes();
    let tan = tangent(aspect);
    let row = |axis: Vec3, from: Vec3| [axis[0], axis[1], axis[2], -dot(axis, from)];
    let last = [0.0, 0.0, 0.0, 1.0];
    let project = rows([
        [1.0 / (tan * aspect), 0.0, 0.0, 0.0],
        [0.0, 1.0 / tan, 0.0, 0.0],
        [0.0, 0.0, 0.0, NEAR],
        [0.0, 0.0, 1.0, 0.0],
    ]);
    let look = rows([row(right, eye), row(up, eye), row(forward, eye), last]);
    let mut out = mul(&project, &look).to_vec();

    let sun = pose.sun;
    let away = sun.map(|c| -c);
    let across = unit(cross(away, [0.1, 0.2, 0.97]));
    let along = cross(across, away);
    let reach = (pose.distance * 0.75).clamp(3.0, 80.0);
    let fit = |axis: Vec3, half: f32, middle: f32| {
        let mut r = row(axis, pose.at).map(|c| c / half);
        r[3] += middle;
        r
    };
    out.extend(rows([
        fit(across, reach, 0.0),
        fit(along, reach, 0.0),
        // Deeper behind than before, for the shadow on the ground.
        fit(away, reach * 4.0, 0.25),
        last,
    ]));

    let (base, axis, [length, first, widening]) = pose.cone();
    let air = pose.air();
    let thin = (1.0 - air) * (1.0 - air);
    let strongest = |fuel: Fuel| {
        pose.plumes
            .iter()
            .filter(|p| p.fuel == fuel)
            .map(|p| p.power * (p.radius / 0.8).min(1.0))
            .fold(0.0, f32::max)
    };
    let solid = strongest(Fuel::Solid);
    let light = solid.max(strongest(Fuel::Methane) * 0.35);
    // An hour is long enough for the clouds, and small enough to stay exact.
    let time = seconds.rem_euclid(3_600.0) as f32;
    let flicker = 1.0 + 0.05 * (time * 41.0).sin() + 0.04 * (time * 67.0).sin();
    let four = |a: Vec3, w: f32| [a[0], a[1], a[2], w];
    let [east, zenith, south] = pose.place.axes();
    for part in [
        four(eye, time),
        four(right.map(|c| c * tan * aspect), widening),
        four(up.map(|c| c * tan), first),
        four(forward, pose.plumes.len() as f32),
        four(sun, pose.altitude),
        four(base, length),
        four(axis, solid.min(1.0) * air),
        [
            1.0,
            0.52,
            0.22,
            520.0 * light * flicker * (1.0 - 0.8 * thin),
        ],
        four(east, 2.0 * tan / size[1].max(1) as f32),
        four(zenith, pose.eye_height),
        four(south, NEAR),
        pose.site(),
        four(pose.glow.at, pose.glow.temperature),
        four(pose.glow.from, pose.glow.reach),
        four(pose.place.anchor(), 0.0),
    ] {
        out.extend(part);
    }
    debug_assert_eq!(out.len(), VIEW);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::description::tests::TEXT;
    use crate::flown::{Flown, Line, Look, Path, Spot};
    use crate::model::tests::tiny;
    use crate::pose::{Camera, Whole};
    use crate::values::Sample;
    use std::sync::Arc;

    #[test]
    fn a_picture_shows_the_model_the_sky_and_the_fire() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        // A computer without graphics has nothing to test here.
        let Ok(mut renderer) = Renderer::new(&Studio::default(), &scene) else {
            return;
        };
        let mut shot = |pressure: f64, size| {
            let view = View {
                values: scene
                    .wanted()
                    .iter()
                    .map(|w| (w.channel == "pressure").then(|| Sample::steady(pressure)))
                    .collect(),
                seconds: 1.0,
                camera: Camera::default(),
                path: None,
                relief: None,
                size,
            };
            renderer.draw(&scene, &view).unwrap().picture
        };
        let quiet = shot(0.0, [160, 90]);
        assert_eq!(quiet.pixels.len(), 160 * 90 * 4);
        assert!(quiet.pixels.chunks(4).all(|p| p[3] == 255));
        assert_eq!(quiet, shot(0.0, [160, 90]), "the same again");
        assert_ne!(quiet, shot(100.0, [160, 90]), "fire is seen");
        assert_eq!(shot(0.0, [33, 47]).size, [33, 47], "any size");
    }

    /// A flight 400 km to the north from the vehicle's place, 80 km up, in red.
    fn northward(look: Look) -> Arc<Flown> {
        let at = |latitude, seconds| Spot {
            latitude,
            longitude: 2.5,
            altitude: 80_000.0,
            foot: 0.0,
            seconds,
            color: [240, 96, 90],
        };
        let spots = vec![at(47.0, 0.0), at(50.6, 100.0)];
        Arc::new(Flown::new(&[Line { spots, look }], None, None).unwrap())
    }

    /// A picture of all of `flown` from its side at the moment `now`, with a
    /// blue edge; without the path when that is `None`.
    fn from_its_side(
        (scene, renderer): (&Scene, &mut Renderer),
        flown: &Arc<Flown>,
        now: Option<f32>,
    ) -> Shot {
        let path = |now| Path {
            flown: Arc::clone(flown),
            now,
            every: 0.0,
            edge: [60, 110, 250],
            scale: 1.0,
        };
        let whole = Whole {
            share: 1.0,
            heading: flown.side(),
            height: 20.0,
            distance: None,
        };
        let view = View {
            values: vec![None; scene.wanted().len()],
            seconds: 1.0,
            camera: Camera {
                whole: Some(whole),
                ..Camera::default()
            },
            path: now.map(path),
            relief: None,
            size: [320, 180],
        };
        renderer.draw(scene, &view).unwrap()
    }

    /// The red, green and blue where `sight` has the place this share of the way
    /// along [`northward`] and this far up.
    fn color_at(shot: &Shot, share: f64, up: f64) -> [i32; 3] {
        let point = shot.sight.point(47.0 + 3.6 * share, 2.5, up);
        let [x, y] = point.unwrap();
        assert!((0.0..1.0).contains(&x) && (0.0..1.0).contains(&y));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let [x, y] = [x * 320.0, y * 180.0].map(|at| at as usize);
        let first = (y * 320 + x) * 4;
        std::array::from_fn(|k| i32::from(shot.picture.pixels[first + k]))
    }

    /// How much redder than anything else it is there.
    fn red_at(shot: &Shot, share: f64, up: f64) -> i32 {
        let [red, green, blue] = color_at(shot, share, up);
        red - i32::midpoint(green, blue)
    }

    #[test]
    fn of_two_flights_one_has_an_edge_of_its_color_and_the_other_no_wall() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let Ok(mut renderer) = Renderer::new(&Studio::default(), &scene) else {
            return;
        };
        let mut shot = |look| {
            let flown = northward(look);
            from_its_side((&scene, &mut renderer), &flown, Some(100.0))
        };
        let [wall, edged, bare] = [Look::Wall, Look::Edged, Look::Bare].map(&mut shot);
        let (middle, top) = (50_000.0, 80_000.0);
        assert!(red_at(&wall, 0.5, middle) > 60 && red_at(&wall, 0.5, top) > 60);
        assert_eq!(color_at(&edged, 0.5, middle), color_at(&wall, 0.5, middle));
        // Against the same spot without it: how sharp so thin a line is depends
        // on what draws it, a graphics card or the processor.
        let bluer = |shot| {
            let [red, _, blue] = color_at(shot, 0.5, top);
            blue - red
        };
        let (with, without) = (bluer(&edged), bluer(&wall));
        assert!(with > without + 60, "{with} against {without}");
        assert!(red_at(&bare, 0.5, middle) < 10, "no wall");
        assert!(red_at(&bare, 0.5, top) > 20, "but its line");
    }

    #[test]
    fn the_path_flown_stands_in_its_colors_where_the_sight_says() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let Ok(mut renderer) = Renderer::new(&Studio::default(), &scene) else {
            return;
        };
        let flown = northward(Look::Wall);
        let mut shot = |now| from_its_side((&scene, &mut renderer), &flown, now);
        let without = shot(None);
        let seen = shot(Some(50.0));
        let was = red_at(&seen, 0.25, 60_000.0);
        let to_come = red_at(&seen, 0.75, 60_000.0);
        assert!(was > 60, "{was}");
        assert!(to_come < was - 25, "{to_come} after {was}");
        assert!(to_come > red_at(&seen, 0.75, 110_000.0) + 15, "{to_come}");
        assert!(red_at(&seen, 0.25, 110_000.0) < 10, "nothing over the wall");
        assert_eq!(shot(None), without, "it is not kept");
        // It goes from the left to the right.
        let across = |latitude| seen.sight.point(latitude, 2.5, 0.0).unwrap()[0];
        assert!(across(47.0) < 0.3 && across(50.6) > 0.7);
    }

    #[test]
    fn a_mountain_stands_where_the_heights_say_and_the_camera_above_it() {
        // It stands where the scene has its height from a value.
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let Ok(mut renderer) = Renderer::new(&Studio::default(), &scene) else {
            return;
        };
        let altitude = scene.vehicles[0].altitude;
        let mut shot = |relief: Option<Relief>, up: f64| {
            let mut values = vec![None; scene.wanted().len()];
            if let Some(index) = altitude {
                values[index] = Some(Sample::steady(up));
            }
            let view = View {
                values,
                seconds: 1.0,
                camera: Camera::default(),
                path: None,
                relief: relief.map(Arc::new),
                size: [160, 90],
            };
            renderer.draw(&scene, &view).unwrap()
        };
        assert!(altitude.is_some());
        let bare = shot(None, 500.0);
        let [latitude, longitude, height] = bare.sight.eye();
        let ground = |up: f64| Relief::new([latitude, longitude], move |_, _, _| Some(up));
        // Level ground at the sea's height is the Earth as it was, seen just so high.
        assert!((shot(ground(0.0), 500.0).sight.eye()[2] - height).abs() < 0.01);
        // A wall across the way the camera looks hides the horizon.
        let wall = Relief::new([latitude, longitude], |north, _, _| {
            Some(if north > latitude + 0.02 {
                3_000.0
            } else {
                0.0
            })
        });
        let top = |shot: &Shot| shot.picture.pixels[..160 * 4 * 8].to_vec();
        assert_ne!(top(&shot(wall, 500.0)), top(&bare));
        let high = shot(ground(2_000.0), 500.0).sight.eye()[2];
        assert!((high - 2_001.5).abs() < 0.1, "over the ground: {high}");
        assert_eq!(shot(None, 500.0), bare, "it is not kept");
    }

    #[test]
    fn from_far_above_no_cloud_and_no_mirrored_sun_lies_over_the_earth() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let Ok(mut renderer) = Renderer::new(&Studio::default(), &scene) else {
            return;
        };
        let flown = northward(Look::Wall);
        let size = [320_u16, 180];
        let shot = renderer.draw(
            &scene,
            &View {
                values: vec![None; scene.wanted().len()],
                seconds: 1.0,
                camera: Camera {
                    whole: Some(Whole {
                        share: 1.0,
                        heading: flown.side(),
                        height: 60.0,
                        distance: Some(3_000_000.0),
                    }),
                    ..Camera::default()
                },
                path: Some(Path {
                    flown: Arc::clone(&flown),
                    now: 50.0,
                    every: 0.0,
                    edge: [0; 3],
                    scale: 1.0,
                }),
                relief: None,
                size: size.map(u32::from),
            },
        );
        let shot = shot.unwrap();
        let mut seen = 0;
        // Over the open sea: on land there is snow, which is white too.
        for latitude in 32..60 {
            for longitude in -26..-11 {
                let place = [latitude, longitude].map(f64::from);
                let Some([x, y]) = shot.sight.point(place[0], place[1], 0.0) else {
                    continue;
                };
                if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
                    continue;
                }
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let [x, y] = [x * f32::from(size[0]), y * f32::from(size[1])].map(|at| at as usize);
                let first = (y * usize::from(size[0]) + x) * 4;
                let color = &shot.picture.pixels[first..first + 3];
                let white = color.iter().min().unwrap();
                assert!(*white < 130, "{color:?} at {latitude} N, {longitude} E");
                seen += 1;
            }
        }
        assert!(seen > 200, "{seen}");
    }

    #[test]
    fn what_the_graphics_device_refuses_is_said_in_words() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let Ok(mut renderer) = Renderer::new(&Studio::default(), &scene) else {
            return;
        };
        let view = View {
            values: vec![None; scene.wanted().len()],
            seconds: 0.0,
            camera: Camera::default(),
            path: None,
            relief: None,
            size: [64, 64],
        };
        let small = renderer.held.view.size();
        // One number more than the buffer holds.
        let queue = renderer.card.queue.clone();
        queue.write_buffer(&renderer.held.view, small, &[0; 4]);
        let reason = renderer.draw(&scene, &view).unwrap_err();
        assert!(reason.contains("cannot draw this"), "{reason}");
        assert!(
            renderer.draw(&scene, &view).is_ok(),
            "the next one is drawn"
        );
    }

    #[test]
    fn scenes_that_share_a_studio_draw_side_by_side_as_each_would_alone() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let studio = Studio::default();
        let view = |seconds: f64| View {
            values: vec![Some(Sample::steady(100.0)); scene.wanted().len()],
            seconds,
            camera: Camera::default(),
            path: None,
            relief: None,
            size: [160, 90],
        };
        let alone = |seconds: f64| {
            let mut renderer = Renderer::new(&Studio::default(), &scene).ok()?;
            renderer.draw(&scene, &view(seconds)).ok()
        };
        let (Some(first), Some(second)) = (alone(1.0), alone(2.0)) else {
            return;
        };
        assert_ne!(first, second);
        std::thread::scope(|on| {
            for (seconds, expected) in [(1.0, &first), (2.0, &second)] {
                let (studio, scene, view) = (&studio, &scene, &view);
                on.spawn(move || {
                    let mut renderer = Renderer::new(studio, scene).unwrap();
                    for _ in 0..20 {
                        assert_eq!(&renderer.draw(scene, &view(seconds)).unwrap(), expected);
                    }
                });
            }
            // One that asks for what it may not have is no trouble to the others.
            on.spawn(|| {
                let mut renderer = Renderer::new(&studio, &scene).unwrap();
                for _ in 0..20 {
                    let small = renderer.held.view.size();
                    let queue = &renderer.card.queue;
                    queue.write_buffer(&renderer.held.view, small, &[0; 4]);
                    assert!(renderer.draw(&scene, &view(1.0)).is_err());
                }
            });
        });
    }

    #[test]
    fn the_most_fires_a_scene_may_have_burn_through_a_hot_entry() {
        let fire = "[[fire]]\npart = \"Body\"\nradius = 0.5\npower = \"a/pressure\"\nfull = 100\n";
        let heat = "[heat]\npart = \"Body\"\nat = [0, 0, 1]\nreach = 2\ntemperature = \"a/hot\"\n";
        let text = format!("{TEXT}{}{heat}", fire.repeat(MAX_FIRES - 1));
        let scene = Scene::read(&text, &tiny()).unwrap();
        let view = View {
            values: vec![Some(Sample::steady(2_500.0)); scene.wanted().len()],
            seconds: 1.0,
            camera: Camera::default(),
            path: None,
            relief: None,
            size: [64, 64],
        };
        assert_eq!(
            plumes(&Pose::new(&scene, &view)).len(),
            MAX_PLUMES * PLUME,
            "every fire, and the glowing air"
        );
        // A computer without graphics has no buffer to overrun.
        if let Ok(mut renderer) = Renderer::new(&Studio::default(), &scene) {
            assert!(renderer.draw(&scene, &view).is_ok());
        }
    }
}
