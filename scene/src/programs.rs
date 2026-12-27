//! # Graphics programs
//!
//! Builds the programs the graphics card runs from the shaders in `scene/src/shaders`,
//! and binds what each of them reads.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/programs.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Pipes` | struct | every program of a picture |
//! | `group` | fn | what a program reads |
//! | `OUT`, `LIGHT`, `DEPTH` | const | the formats drawn into |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::device::Card;
use crate::model::CORNER;
use crate::threads::each;
use wgpu::{BindingResource as Bound, TextureFormat as Format};

/// The picture's format.
pub(crate) const OUT: Format = Format::Rgba8UnormSrgb;
/// The format light is added up in.
pub(crate) const LIGHT: Format = Format::Rgba16Float;
/// The format of depths.
pub(crate) const DEPTH: Format = Format::Depth32Float;
/// The programs, by subject.
const SHADERS: &str = concat!(
    include_str!("shaders/view.wgsl"),
    include_str!("shaders/earth.wgsl"),
    include_str!("shaders/sky.wgsl"),
    include_str!("shaders/model.wgsl"),
    include_str!("shaders/fire.wgsl"),
    include_str!("shaders/heat.wgsl"),
    include_str!("shaders/flown.wgsl"),
    include_str!("shaders/relief.wgsl"),
    include_str!("shaders/finish.wgsl"),
);

/// The programs. A clone is the same ones.
#[derive(Clone)]
pub(crate) struct Pipes {
    /// The model.
    pub(crate) model: wgpu::RenderPipeline,
    /// The shadows.
    pub(crate) cast: wgpu::RenderPipeline,
    /// The real ground.
    pub(crate) land: wgpu::RenderPipeline,
    /// The sky.
    pub(crate) sky: wgpu::RenderPipeline,
    /// The thrusters' puffs.
    pub(crate) puff: wgpu::RenderPipeline,
    /// The engines' fire.
    pub(crate) fire: wgpu::RenderPipeline,
    /// What is bright enough to glow.
    pub(crate) bright: wgpu::RenderPipeline,
    /// Halves a picture.
    pub(crate) down: wgpu::RenderPipeline,
    /// Adds the half back.
    pub(crate) up: wgpu::RenderPipeline,
    /// The path flown: the wall, the line along its foot and that along its top.
    pub(crate) path: [wgpu::RenderPipeline; 3],
    /// The film curve.
    pub(crate) last: wgpu::RenderPipeline,
}

impl Pipes {
    /// Builds the programs, side by side: the model's takes 2 s, as long as all
    /// the others together.
    pub(crate) fn new(card: &Card) -> Result<Self, String> {
        let device = &card.device;
        let module = card.checked(|| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("scene"),
                source: wgpu::ShaderSource::Wgsl(SHADERS.into()),
            })
        })?;
        let full = |fragment, format, lays| Program {
            vertex: "vs_full",
            fragment: Some(fragment),
            format,
            samples: 1,
            depth: None,
            lays,
        };
        // The picture's depth is 1 in front and 0 far away; the shadow's is the other way round.
        let nearer = Some(wgpu::CompareFunction::Greater);
        let scene = |vertex, fragment, depth, lays| Program {
            vertex,
            fragment: Some(fragment),
            format: LIGHT,
            samples: 4,
            depth,
            lays,
        };
        let path = |vertex, fragment| Program {
            vertex,
            fragment: Some(fragment),
            format: OUT,
            samples: 4,
            depth: nearer,
            lays: Lays::Over,
        };
        let cast = Program {
            vertex: "vs_shadow",
            fragment: None,
            format: LIGHT,
            samples: 1,
            depth: Some(wgpu::CompareFunction::Less),
            lays: Lays::Instead,
        };
        let far = Some(wgpu::CompareFunction::GreaterEqual);
        let programs = [
            scene("vs", "fs", nearer, Lays::Instead),
            cast,
            scene("vs_full", "fs_sky", far, Lays::Instead),
            scene("vs_puff", "fs_puff", nearer, Lays::Added),
            full("fs_fire", LIGHT, Lays::Instead),
            full("fs_bright", LIGHT, Lays::Instead),
            full("fs_down", LIGHT, Lays::Instead),
            full("fs_up", LIGHT, Lays::Added),
            path("vs_wall", "fs_wall"),
            path("vs_foot", "fs_foot"),
            path("vs_top", "fs_top"),
            full("fs_final", OUT, Lays::Instead),
            scene("vs_land", "fs_land", nearer, Lays::Instead),
        ];
        let build = |program: Program| card.checked(|| program.build(device, &module));
        let [model, cast, sky, puff, fire, bright, down, up, wall, foot, top, last, land] =
            each(programs, build);
        Ok(Self {
            model: model?,
            cast: cast?,
            land: land?,
            sky: sky?,
            puff: puff?,
            fire: fire?,
            bright: bright?,
            down: down?,
            up: up?,
            path: [wall?, foot?, top?],
            last: last?,
        })
    }
}

/// How what a program draws goes with what is there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lays {
    /// In place of it.
    Instead,
    /// Added to it.
    Added,
    /// Over it, by its alpha, which its colors were multiplied with.
    Over,
}

/// What makes one program different from the others.
struct Program {
    /// The function that places corners.
    vertex: &'static str,
    /// The function that colours points.
    fragment: Option<&'static str>,
    /// The format it draws into.
    format: Format,
    /// Samples a point.
    samples: u32,
    /// How depth is compared, if it is.
    depth: Option<wgpu::CompareFunction>,
    /// How it goes with what is there.
    lays: Lays,
}

impl Program {
    /// Builds it.
    fn build(&self, device: &wgpu::Device, module: &wgpu::ShaderModule) -> wgpu::RenderPipeline {
        let mesh = matches!(self.vertex, "vs" | "vs_shadow");
        let corner = [Some(wgpu::VertexBufferLayout {
            array_stride: CORNER as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32x2],
        })];
        let kept = match self.lays {
            Lays::Instead => None,
            Lays::Added => Some(wgpu::BlendFactor::One),
            Lays::Over => Some(wgpu::BlendFactor::OneMinusSrcAlpha),
        };
        let blend = kept.map(|kept| wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: kept,
            operation: wgpu::BlendOperation::Add,
        });
        let targets = [Some(wgpu::ColorTargetState {
            format: self.format,
            blend: blend.map(|both| wgpu::BlendState {
                color: both,
                alpha: both,
            }),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.fragment.unwrap_or(self.vertex)),
            layout: None,
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(self.vertex),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: if mesh { &corner } else { &[] },
            },
            fragment: self.fragment.map(|name| wgpu::FragmentState {
                module,
                entry_point: Some(name),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: self.depth.map(|compare| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(mesh || self.vertex == "vs_land"),
                depth_compare: Some(compare),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 0,
                    slope_scale: if self.fragment.is_none() { 1.5 } else { 0.0 },
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState {
                count: self.samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        })
    }
}

/// What a program reads.
pub(crate) fn group(
    device: &wgpu::Device,
    pipe: &wgpu::RenderPipeline,
    bound: &[(u32, Bound<'_>)],
) -> wgpu::BindGroup {
    let entries: Vec<_> = bound
        .iter()
        .map(|(binding, resource)| wgpu::BindGroupEntry {
            binding: *binding,
            resource: resource.clone(),
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &entries,
    })
}
