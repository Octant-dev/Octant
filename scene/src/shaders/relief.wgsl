// The real ground: grids of heights around the eye, each twice as wide and half
// as fine as the one inside it. Every grid leaves out what the finer one covers.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

/// Points along a side of a grid, and grids; relief.rs has the same.
const SIDE: i32 = 257;
const GRIDS: i32 = 8;

struct Relief {
  first: array<vec4<f32>, 8>,   // the first point's latitude and longitude from the eye's, and
                                // from one point to the next, radians
  within: array<vec4<i32>, 8>,  // where the first point is in the next grid, column and row
  eye: vec4<f32>,               // sine and cosine of the eye's latitude
  flats: array<vec4<f32>, 4>,   // the model's own grounds, from the eye, m; w: how far they reach
  levels: vec4<f32>,            // how high those are over the sea, m
};

@group(0) @binding(26) var<uniform> relief: Relief;
@group(0) @binding(27) var<storage, read> heights: array<f32>;

struct Land {
  @builtin(position) clip: vec4<f32>,
  @location(0) p: vec3<f32>,        // from the eye, m
  @location(1) normal: vec3<f32>,
  @location(2) height: f32,         // over the sea, m
};

/// The height at a point of a grid; at its edge that of the point nearest to it.
fn post(grid: i32, at: vec2<i32>) -> f32 {
  let q = clamp(at, vec2(0), vec2(SIDE - 1));
  return heights[(grid * SIDE + q.y) * SIDE + q.x];
}

/// The place of the ground at `height` over the point of a grid, from the eye,
/// m. Written with the small differences alone, so that it is exact beside it.
fn place_of(grid: i32, at: vec2<i32>, height: f32) -> vec3<f32> {
  let first = relief.first[grid];
  let north = first.x + f32(at.y) * first.z;
  let east = first.y + f32(at.x) * first.w;
  // The cosine of the latitude there.
  let c = relief.eye.y * cos(north) - relief.eye.x * sin(north);
  let half_n = sin(north * 0.5);
  let half_e = sin(east * 0.5);
  let falls = 2.0 * half_n * half_n + 2.0 * relief.eye.y * c * half_e * half_e;
  let r = EARTH_RADIUS * 1000.0 + height;
  return vec3(
    r * c * sin(east),
    height - view.zenith.w * 1000.0 - r * falls,
    -r * (sin(north) + 2.0 * relief.eye.x * c * half_e * half_e),
  );
}

/// How steeply the ground rises to the east and to the south there.
fn slope_of(grid: i32, at: vec2<i32>) -> vec2<f32> {
  let step = relief.first[grid];
  let c = relief.eye.y * cos(step.x + f32(at.y) * step.z) - relief.eye.x * sin(step.x + f32(at.y) * step.z);
  let wide = 2.0 * EARTH_RADIUS * 1000.0 * vec2(step.w * max(c, 0.01), step.z);
  return vec2(
    post(grid, at + vec2(1, 0)) - post(grid, at - vec2(1, 0)),
    post(grid, at - vec2(0, 1)) - post(grid, at + vec2(0, 1)),
  ) / wide;
}

@vertex fn vs_land(@builtin(vertex_index) i: u32, @builtin(instance_index) g: u32) -> Land {
  let grid = i32(g);
  let at = vec2(i32(i) % SIDE, i32(i) / SIDE);
  var height = post(grid, at);
  var slope = slope_of(grid, at);
  // Towards its edge a grid takes on the shape of the next, so that they meet;
  // the last one runs out into the ball.
  let out = abs(at - vec2(SIDE / 2));
  let edge = smoothstep(0.75, 1.0, f32(max(out.x, out.y)) / f32(SIDE / 2));
  if (edge > 0.0) {
    var other = 0.0;
    var other_slope = vec2(0.0);
    if (grid + 1 < GRIDS) {
      let a = relief.within[grid].xy + at / 2;
      let b = relief.within[grid].xy + (at + 1) / 2;
      other = (post(grid + 1, a) + post(grid + 1, vec2(b.x, a.y)) + post(grid + 1, vec2(a.x, b.y)) + post(grid + 1, b)) / 4.0;
      other_slope = (slope_of(grid + 1, a) + slope_of(grid + 1, b)) / 2.0;
    }
    height = mix(height, other, edge);
    slope = mix(slope, other_slope, edge);
  }
  // The model's own ground, a launch site or a runway, lies on level land.
  let there = place_of(grid, at, 0.0);
  for (var k = 0; k < 4; k++) {
    let own = relief.flats[k];
    if (own.w <= 0.0) { continue; }
    let level = 1.0 - smoothstep(1.0, 2.0, distance(there.xz, own.xz) / own.w);
    height = mix(height, relief.levels[k] - 0.5, level);
    slope *= 1.0 - level;
  }
  let p = place_of(grid, at, height);
  let up = normalize(p + vec3(0.0, EARTH_RADIUS * 1000.0 + view.zenith.w * 1000.0, 0.0));
  return Land(on_picture(p), p, normalize(up - vec3(slope.x, 0.0, slope.y)), height);
}

@fragment fn fs_land(i: Land) -> @location(0) vec4<f32> {
  let away = length(i.p);
  let d = i.p / away;
  let t = away / 1000.0;
  let p = place_on_earth(d, t);
  let up = up_there(d, t);
  let n = normalize(i.normal);
  let point = t * view.east.w / sqrt(clamp(-dot(d, n), 0.03, 1.0));
  var ground = ground_at(p, point, i.p.xz);
  // Nothing grows where it is steep, nor above the tree line, which is lower
  // towards the poles: bare rock.
  let line = 4100.0 * (1.0 - pow(min(abs(normalize(p).z), 1.0), 3.0) * 1.25) - 300.0;
  let uneven = grain(p, 5.0, point) * 0.5 + grain(p, 1.1, point) * 0.7 + grain(p, 0.27, point) * 0.5;
  let bare = smoothstep(-450.0, 350.0, i.height - max(line, 300.0) + uneven * 900.0);
  let steep = smoothstep(0.10, 0.34, 1.0 - dot(n, up) + grain(p, 0.27, point) * 0.10 + grain(p, 1.1, point) * 0.06);
  let light = dot(ground.color, vec3(0.30, 0.59, 0.11));
  let rock = vec3(1.08, 1.0, 0.90) * (0.10 + light * 0.75) * (1.0 + grain(p.yzx, 0.09, point) * 0.7 + grain(p, 0.5, point) * 0.5);
  ground.color = mix(ground.color, rock, max(steep * 0.8, bare * 0.85) * ground.land);
  let clean = globe(ground.color, d, up);
  let c = lit_ground(ground, p, d, normalize(mix(up, n, ground.land)), point, lit(view.eye.xyz + i.p, n));
  return vec4(mix(veiled(c, d, t, air_to_ground(d, t)), clean, aloft()), 1.0);
}
