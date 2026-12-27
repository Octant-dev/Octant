// The Earth as a flat map: land and sea in the colors asked for, or as
// photographed, with a coast that stays sharp however near one looks.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

struct Map {
  /// The place in the middle, across and down the coast picture; whether the
  /// outlines were drawn for this picture; nothing.
  middle: vec4<f32>,
  /// Points of the coast picture for each point across and down, half the
  /// picture's size.
  step: vec4<f32>,
  /// Colors, in light, not in the screen's steps. The sea's last number is how
  /// much of the photograph shows, the land's how much of its light and dark.
  sea: vec4<f32>,
  land: vec4<f32>,
  coast: vec4<f32>,
};

@group(0) @binding(0) var<uniform> map: Map;
@group(0) @binding(1) var smooth_wrap: sampler;
@group(0) @binding(2) var land_map: texture_2d<f32>;
@group(0) @binding(3) var sea_map: texture_2d<f32>;
@group(0) @binding(4) var coast_map: texture_2d<f32>;
@group(0) @binding(5) var near_map: texture_2d<f32>;
@group(0) @binding(6) var smooth_end: sampler;

@vertex
fn vs_map(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

/// How much of the ground is land around `at`, from the outlines drawn for this
/// picture, and how fast that changes from one point to the next: the mean of
/// the points around, so that the edge is known to a part of a point.
fn from_near(at: vec2<f32>) -> vec2<f32> {
  let size = vec2<f32>(textureDimensions(near_map));
  let a = textureSampleLevel(near_map, smooth_end, (at + vec2(-0.5, -0.5)) / size, 0.0).r;
  let b = textureSampleLevel(near_map, smooth_end, (at + vec2(0.5, -0.5)) / size, 0.0).r;
  let c = textureSampleLevel(near_map, smooth_end, (at + vec2(-0.5, 0.5)) / size, 0.0).r;
  let d = textureSampleLevel(near_map, smooth_end, (at + vec2(0.5, 0.5)) / size, 0.0).r;
  return vec2((a + b + c + d) * 0.25, length(vec2(b + d - a - c, c + d - a - b)) * 0.5);
}

/// How much of their color the photographs keep.
const CALM: f32 = 0.72;

fn light_of(c: vec3<f32>) -> f32 { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }

@fragment
fn fs_map(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
  let away = (at.xy - map.step.zw) * map.step.xy;
  let size = vec2<f32>(textureDimensions(coast_map));
  let uv = (map.middle.xy + away) / size;
  // Points of the coast picture under one point of this one.
  let point = max(map.step.x, map.step.y);
  let level = log2(max(point, 1.0));
  let from_far = textureSampleLevel(coast_map, smooth_wrap, uv, level).r;
  let seen = select(vec2(from_far, length(vec2(dpdx(from_far), dpdy(from_far)))), from_near(at.xy), map.middle.z > 0.0);
  let share = seen.x;
  // How far the coast is, in points of this picture.
  let past = (share - 0.5) / max(seen.y, 1e-5);
  // Seen from far a point holds many coasts: its share says more than an edge.
  let far = smoothstep(1.0, 3.0, point);
  let land = mix(clamp(past + 0.5, 0.0, 1.0), smoothstep(0.25, 0.75, share), far);
  // Nothing lies past the poles.
  if (uv.y < 0.0 || uv.y > 1.0) { return vec4(0.0); }

  // The photographs are half as fine as the coast.
  let photo_level = max(level - 1.0, 0.0);
  let ground = textureSampleLevel(land_map, smooth_wrap, uv, photo_level).rgb;
  let water = textureSampleLevel(sea_map, smooth_wrap, uv, max(photo_level - 1.0, 0.0)).rgb;
  let around = textureSampleLevel(land_map, smooth_wrap, uv, photo_level + 5.0).rgb;
  // Deserts are a little lighter than forests, and ridges than valleys.
  let relief = clamp((light_of(ground) - 0.10) * 1.6 + (light_of(ground) - light_of(around)) * 2.0, -0.5, 0.9);
  let plain_land = map.land.rgb * (1.0 + relief * map.land.w);
  // Seen from far the sea is lighter over a shelf. From near there is only
  // shelf in sight, and the coast is clearest against a plain sea.
  let shelf = textureSampleLevel(coast_map, smooth_wrap, uv, max(level, 4.5)).r * 0.6
    + textureSampleLevel(coast_map, smooth_wrap, uv, max(level, 6.0)).r * 0.4;
  let shown = smoothstep(0.0, 0.7, shelf) * smoothstep(0.1, 1.0, point) * 0.28;
  let plain_sea = mix(map.sea.rgb, map.land.rgb, shown);

  // Tracks and names are to stand out from the photographs.
  let sea = mix(plain_sea, mix(vec3(light_of(water)), water, CALM), map.sea.w);
  let dry = mix(plain_land, mix(vec3(light_of(ground)), ground, CALM), map.sea.w);
  var c = mix(sea, dry, land);
  // From far the points that are partly land are the line.
  let edge = smoothstep(0.1, 0.5, min(share, 1.0 - share)) * 0.45;
  let line = mix(1.0 - smoothstep(0.5, 1.4, abs(past)), edge, far) * map.coast.w;
  c = mix(c, map.coast.rgb, line);
  return vec4(c, 1.0);
}
