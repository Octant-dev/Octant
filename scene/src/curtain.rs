//! # Curtain
//!
//! Draws the path flown on a layer of its own, which the last pass lays over the
//! picture.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/curtain.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Curtain::set` | fn | takes the path of the next picture; what the card has already is not sent again |
//! | `Curtain::draw` | fn | draws it into a layer, behind the model where that is nearer |
//! | `Layer` | struct | the layer of one size of picture |
//!
//! ## Design
//!
//! The wall's colors say something: that the engines burn, that a limit was
//! passed. The film curve of the last pass would change them with the light
//! around, so the wall is not light in the scene but a layer over it. It is
//! drawn with the depths of the model, so that a vehicle stands before its path;
//! the Earth has none, and hides the wall by its shape.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::card::{store, texture};
use crate::flown::{Flown, Path};
use crate::pose::Pose;
use crate::programs::{group, Pipes, OUT};
use std::sync::Arc;
use wgpu::{BufferUsages, TextureUsages as Usage};

/// Bytes of the shader's `Way`.
const WAY: usize = 64;
/// Corners of one stretch: two triangles.
const STRETCH: u32 = 6;

/// The pictures the path is drawn into.
pub(crate) struct Layer {
    /// Four samples a point.
    color: wgpu::TextureView,
    /// One sample a point.
    pub(crate) resolved: wgpu::TextureView,
}

impl Layer {
    /// One for a picture of this size.
    pub(crate) fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        Self {
            color: texture(device, size, 4, OUT, Usage::empty()),
            resolved: texture(device, size, 1, OUT, Usage::TEXTURE_BINDING),
        }
    }
}

/// The path on the graphics card.
struct Hung {
    /// The path it has.
    flown: Arc<Flown>,
    /// Its spots.
    spots: wgpu::Buffer,
    /// What the programs of the wall, its foot and its top read.
    groups: [wgpu::BindGroup; 3],
}

/// Draws the path flown.
pub(crate) struct Curtain {
    /// The shader's `Way`.
    way: wgpu::Buffer,
    /// The path the card has.
    hung: Option<Hung>,
}

impl Curtain {
    /// One without a path.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            way: store(device, queue, &[0; WAY], BufferUsages::UNIFORM),
            hung: None,
        }
    }

    /// Takes the `path` of the picture `pose`, drawn at `share` of its width
    /// and height.
    pub(crate) fn set(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        (pipes, view): (&Pipes, &wgpu::Buffer),
        (path, pose, share): (&Path, &Pose, f32),
    ) {
        let (parts, rest) = path.flown.origin(pose.origin);
        let parts = parts.into_iter().chain([0]);
        let mut way: Vec<u8> = parts.flat_map(i32::to_le_bytes).collect();
        let numbers = rest.into_iter().chain([
            path.now,
            pose.pulled,
            0.45 + 0.55 * pose.pulled,
            path.every,
            path.scale * share,
        ]);
        let edge = path.edge.map(|part| f32::from(part) / 255.0);
        let numbers = numbers.chain(edge).chain([path.flown.part()]);
        way.extend(numbers.flat_map(f32::to_le_bytes));
        queue.write_buffer(&self.way, 0, &way);

        let bytes = path.flown.bytes();
        if let Some(hung) = &mut self.hung {
            if Arc::ptr_eq(&hung.flown, &path.flown) {
                return;
            }
            if bytes.len() as u64 <= hung.spots.size() {
                queue.write_buffer(&hung.spots, 0, bytes);
                hung.flown = Arc::clone(&path.flown);
                return;
            }
        }
        // Room for as much again: a live path grows with every picture.
        let mut room = bytes.to_vec();
        room.resize(bytes.len() * 2, 0);
        let spots = store(device, queue, &room, BufferUsages::STORAGE);
        let groups = pipes.path.each_ref().map(|pipe| {
            let bound = [
                (0, view.as_entire_binding()),
                (23, self.way.as_entire_binding()),
                (24, spots.as_entire_binding()),
            ];
            group(device, pipe, &bound)
        });
        self.hung = Some(Hung {
            flown: Arc::clone(&path.flown),
            spots,
            groups,
        });
    }

    /// Draws the path into `layer`, behind what `depth` says is nearer.
    pub(crate) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipes: &Pipes,
        (layer, depth): (&Layer, &wgpu::TextureView),
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &layer.color,
                resolve_target: Some(&layer.resolved),
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let Some(hung) = &self.hung else { return };
        for (pipe, group) in pipes.path.iter().zip(&hung.groups) {
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..STRETCH, 0..hung.flown.count() - 1);
        }
    }
}
