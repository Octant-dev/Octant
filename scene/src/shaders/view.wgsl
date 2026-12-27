// What every program is given: the numbers written by gpu.rs, the pictures,
// and the helpers they share. Lengths are in metres, except on the Earth.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

struct View {
  clip: mat4x4<f32>,
  sun_clip: mat4x4<f32>,
  eye: vec4<f32>,      // w: seconds
  right: vec4<f32>,    // w: how fast the fire's bounding cone widens
  up: vec4<f32>,       // w: the cone's radius at the engines
  forward: vec4<f32>,  // w: number of plumes
  sun: vec4<f32>,      // w: the vehicle's height above the ground, km
  base: vec4<f32>,     // where the fire starts; w: how far it reaches
  axis: vec4<f32>,     // where it points; w: smoke, 0 to 1
  fire: vec4<f32>,     // the light it throws on the vehicle
  east: vec4<f32>,     // east at the eye, from the Earth's middle; w: the angle of one point, radians
  zenith: vec4<f32>,   // up there; w: the eye's height above the ground, km
  south: vec4<f32>,    // south; w: how far away depth 1 is, m
  site: vec4<f32>,     // the middle of the model's ground, from the Earth's middle, km;
                       // w: how far it reaches, km, 0 without
  hot: vec4<f32>,      // the hottest point; w: the temperature there, K
  wind: vec4<f32>,     // where the air comes from that heats it; w: how far from the point it glows
  anchor: vec4<f32>,   // the ground under the eye from the Earth's middle, m, less whole PATCHes
};

struct Material {
  color: vec4<f32>,    // w: how far the ground reaches
  params: vec4<f32>,   // metallic, roughness, skin (0 none), finish (0 plain, or one of these)
};
const SHEET: f32 = 1.0;
const TILES: f32 = 2.0;
const BLACK_TILES: f32 = 3.0;
const GROUND: f32 = 4.0;
const PAVED: f32 = 5.0;

struct Plume {
  at: vec4<f32>,       // w: the nozzle's radius
  way: vec4<f32>,      // w: what burns: 1 methane, or one of these
  power: vec4<f32>,
};
const SOLID: f32 = 0.0;
const HYDROGEN: f32 = 2.0;
const PLASMA: f32 = 3.0;

struct Puff {
  at: vec4<f32>,       // w: length
  way: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> parts: array<mat4x4<f32>>;
@group(0) @binding(2) var<storage, read> materials: array<Material>;
@group(0) @binding(3) var skin1: texture_2d<f32>;
@group(0) @binding(4) var skin1_orm: texture_2d<f32>;
@group(0) @binding(5) var skin2: texture_2d<f32>;
@group(0) @binding(6) var skin2_orm: texture_2d<f32>;
@group(0) @binding(7) var wrap: sampler;
@group(0) @binding(8) var shadow: texture_depth_2d;
@group(0) @binding(9) var shadow_test: sampler_comparison;
@group(0) @binding(10) var noise: texture_3d<f32>;
@group(0) @binding(11) var<storage, read> plumes: array<Plume>;
@group(0) @binding(12) var depth: texture_depth_multisampled_2d;
@group(0) @binding(13) var picture: texture_2d<f32>;
@group(0) @binding(14) var flames: texture_2d<f32>;
@group(0) @binding(15) var glow: texture_2d<f32>;
@group(0) @binding(16) var clamped: sampler;
@group(0) @binding(17) var skin3: texture_2d<f32>;
@group(0) @binding(18) var skin3_orm: texture_2d<f32>;
@group(0) @binding(19) var<storage, read> puffs: array<Puff>;

/// Two unrelated kinds of noise at `p`, 0 to 1; both repeat every 1.
fn cloudy(p: vec3<f32>) -> vec2<f32> {
  return textureSampleLevel(noise, wrap, p, 0.0).rg;
}

/// A number from 0 to 1 that has nothing to do with its neighbours'.
fn hash(p: vec3<f32>) -> f32 {
  var q = fract(p * 0.1031);
  q += dot(q, q.zyx + 31.32);
  return fract((q.x + q.y) * q.z);
}

/// An even, unordered pattern over the points of the picture, 0 to 1.
fn dither(at: vec2<f32>) -> f32 {
  return fract(52.9829189 * fract(dot(at, vec2(0.06711056, 0.00583715))));
}

/// The share of the sun that reaches `p`, whose surface faces `n`.
fn lit(p: vec3<f32>, n: vec3<f32>) -> f32 {
  let q = view.sun_clip * vec4(p + n * 0.05, 1.0);
  let uv = q.xy * vec2(0.5, -0.5) + 0.5;
  if (any(uv < vec2(0.0)) || any(uv > vec2(1.0)) || q.z >= 1.0) { return 1.0; }
  let point = 1.1 / f32(textureDimensions(shadow).x);
  var sum = 0.0;
  for (var i = 0; i < 9; i++) {
    let beside = vec2(f32(i % 3) - 1.0, f32(i / 3) - 1.0) * point;
    sum += textureSampleCompareLevel(shadow, shadow_test, uv + beside, q.z - 0.0004);
  }
  return sum / 9.0;
}

/// How far ahead of the eye the depth `z` is. Depth is 1 in front and 0 far
/// away: so written, it stays exact for kilometres.
fn ahead_at(z: f32) -> f32 {
  return view.south.w / max(z, 1e-9);
}

struct Full {
  @builtin(position) clip: vec4<f32>,
  @location(0) uv: vec2<f32>,
};

/// A triangle that covers the picture, at the far end.
@vertex fn vs_full(@builtin(vertex_index) i: u32) -> Full {
  let p = vec2(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
  return Full(vec4(p, 0.0, 1.0), p * vec2(0.5, -0.5) + 0.5);
}

/// The ray through `uv`, one long along the middle of the view.
fn ray(uv: vec2<f32>) -> vec3<f32> {
  let p = uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
  return view.forward.xyz + view.right.xyz * p.x + view.up.xyz * p.y;
}
