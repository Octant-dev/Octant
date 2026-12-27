// The Earth below: a ball at its true size and distance, with real coasts and
// colors, clouds over it and air in front of it. Lengths are in kilometres.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

const EARTH_RADIUS: f32 = 6371.0;
/// Height of the clouds one looks down on.
const CLOUD_HEIGHT: f32 = 4.5;
/// The height over which the air thins to 1/e.
const AIR_DEPTH: f32 = 8.0;
/// How far one sees through the air at the ground.
const CLEAR_AIR: f32 = 85.0;
/// The color of the air seen from far above, where it is thickest.
const AIR: vec3<f32> = vec3(0.24, 0.60, 1.42);
/// Size of a point of the pictures at the equator.
const LAND_POINT: f32 = 9.8;
const COAST_POINT: f32 = 4.9;

@group(0) @binding(20) var land_map: texture_2d<f32>;
@group(0) @binding(21) var sea_map: texture_2d<f32>;
@group(0) @binding(22) var coast_map: texture_2d<f32>;

/// How far the ray `d` goes from the eye to the ball `low` above the sea, or
/// -1 when it misses it or the eye is below it. Written so that it stays exact
/// for an eye a few metres up.
fn reach(d: vec3<f32>, low: f32) -> f32 {
  let height = view.zenith.w - low;
  let radius = EARTH_RADIUS + low;
  let b = (radius + height) * d.y;
  let c = height * (2.0 * radius + height);
  let inside = b * b - c;
  if (height <= 0.0 || b >= 0.0 || inside < 0.0) { return -1.0; }
  return c / (sqrt(inside) - b);
}

/// How far the eye is above all weather, 0 to 1. From there the Earth is drawn
/// as a clean globe: land and sea under a haze, without clouds and without the
/// sun's mirror image, which would hide the path flown.
fn aloft() -> f32 {
  return smoothstep(40.0, 220.0, view.zenith.w);
}

/// How bright the ground is by day where up is `up`, seen from far above.
fn daylight(up: vec3<f32>) -> f32 {
  return clamp(0.22 + 0.86 * max(dot(up, view.sun.xyz), 0.0), 0.0, 1.0);
}

/// The place `t` along the ray `d`, from the Earth's middle: x to 0 E, y to
/// 90 E, z to the north pole.
fn place_on_earth(d: vec3<f32>, t: f32) -> vec3<f32> {
  let q = d * t;
  return view.zenith.xyz * (EARTH_RADIUS + view.zenith.w + q.y) + view.east.xyz * q.x + view.south.xyz * q.z;
}

/// Uneven ground of a given size at `p`, -0.5 to 0.5; it fades to 0 before it
/// is finer than `point`, the size of a point of the picture there.
fn grain(p: vec3<f32>, size: f32, point: f32) -> f32 {
  let kept = 1.0 - smoothstep(size * 0.03, size * 0.14, point);
  if (kept <= 0.0) { return 0.0; }
  return (textureSampleLevel(noise, wrap, p / size, 0.0).r - 0.5) * kept;
}

/// Which way is up at the place `t` along the ray `d`: the Earth is round.
fn up_there(d: vec3<f32>, t: f32) -> vec3<f32> {
  let q = d * t;
  return normalize(vec3(q.x, EARTH_RADIUS + view.zenith.w + q.y, q.z));
}

/// The size of a point of the picture on ground seen along `d` from `t` away.
fn point_size(d: vec3<f32>, t: f32) -> f32 {
  return t * view.east.w / sqrt(clamp(-dot(d, up_there(d, t)), 0.03, 1.0));
}

/// The pattern of the ground close by repeats after this many metres;
/// earth.rs has the same.
const PATCH: f32 = 1024.0;

/// The ground's color `c` as one sees it from close by: grass, dry grass and
/// bare soil. `beside` is how far east and south of the eye it is, m.
fn close_by(c: vec3<f32>, beside: vec2<f32>, point: f32) -> vec3<f32> {
  let near = 1.0 - smoothstep(0.002, 0.03, point);
  if (near <= 0.0) { return c; }
  let p = (view.anchor.xyz + view.east.xyz * beside.x + view.south.xyz * beside.y) / 1000.0;
  // Each size divides the patch, and none divides another.
  let size = PATCH / 1000.0;
  let field = grain(p, size / 7.0, point);
  let bush = grain(p.yzx, size / 31.0, point);
  let tuft = grain(p, size / 127.0, point);
  let blade = grain(p.zxy, size / 683.0, point);
  let bare = smoothstep(0.02, 0.30, field * 0.7 + bush * 0.6 + tuft * 0.35);
  let light = dot(c, vec3(0.30, 0.59, 0.11));
  let soil = mix(c, vec3(1.22, 1.0, 0.70) * light, 0.75) * 1.75;
  let turf = mix(c, vec3(0.92, 1.10, 0.50) * light, 0.6) * 1.55;
  let uneven = 1.0 + field * 0.35 + bush * 0.5 + tuft * 0.5 + blade * 0.55;
  return mix(c, mix(turf, soil, bare) * uneven, near);
}

struct Ground { color: vec3<f32>, land: f32 };

/// The ground's own color at `p`, and how much of it is land. `beside` is how
/// far east and south of the eye that is, m.
fn ground_at(p: vec3<f32>, point: f32, beside: vec2<f32>) -> Ground {
  let n = normalize(p);
  let uv = vec2(atan2(n.y, n.x) / 6.2831853 + 0.5, 0.5 - asin(clamp(n.z, -1.0, 1.0)) / 3.1415927);
  let large = grain(p, 90.0, point);
  let middle = grain(p, 21.0, point);
  let small = grain(p, 5.0, point);
  let fine = grain(p, 1.1, point);
  let finest = grain(p, 0.27, point);

  // The coast is where the picture is one half; a little unevenness gives it
  // the detail the picture is too coarse for.
  var share = textureSampleLevel(coast_map, wrap, uv, log2(max(point / COAST_POINT, 1.0))).r;
  // The model's own ground is land, even on a spit too narrow for the picture.
  if (view.site.w > 0.0) {
    let away = distance(n * EARTH_RADIUS, view.site.xyz) / view.site.w;
    if (away < 2.0) { share = mix(share, 1.0, smoothstep(1.5, 0.9, away * (1.0 + (small + middle) * 0.8))); }
  }
  let near_coast = 4.0 * share * (1.0 - share);
  let edge = share - 0.5 + (middle * 0.20 + small * 0.16 + fine * 0.09) * near_coast;
  let soft = clamp(point / 12.0, 0.004, 0.5);
  let land = smoothstep(-soft, soft, edge);

  // From high up the picture's own colors are what one looks at.
  let own = 1.0 - 0.6 * aloft();
  let detail = (large * 0.35 + middle * 0.55 + small * 0.60 + fine * 0.50 + finest * 0.45) * own;
  var earth = textureSampleLevel(land_map, wrap, uv, log2(max(point / LAND_POINT, 1.0))).rgb * 1.35;
  let dry = vec3(0.30, 0.25, 0.16) * (0.5 + dot(earth, vec3(1.4)));
  earth = mix(earth, dry, clamp(small + fine + 0.10, 0.0, 0.5) * own) * (1.0 + detail * 1.1);
  earth = close_by(earth, beside, point);
  let beach = smoothstep(max(0.024 + small * 0.04, 0.006), 0.0, edge) * (1.0 - smoothstep(0.2, 0.9, point));
  earth = mix(earth, vec3(0.56, 0.50, 0.39), beach * 0.7);

  var sea = textureSampleLevel(sea_map, wrap, uv, log2(max(point / (LAND_POINT * 2.0), 1.0))).rgb;
  let shallow = smoothstep(-0.30, 0.0, edge) * (1.0 - smoothstep(1.0, 6.0, point));
  sea = mix(sea * 0.9, vec3(0.05, 0.22, 0.26), shallow * 0.45) * (1.0 + (large + middle) * 0.25);
  return Ground(mix(sea, earth, land), land);
}

/// The ground lit by the sky and `sunny` of the sun, seen along `d` where up is `up`.
fn lit_ground(ground: Ground, p: vec3<f32>, d: vec3<f32>, up: vec3<f32>, point: f32, sunny: f32) -> vec3<f32> {
  var c = ground.color * (sunlight() * max(dot(up, view.sun.xyz), 0.0) / 3.1416 * sunny + ambient(up) * 1.15);
  if (ground.land < 1.0) {
    // Waves: each point of the sea is many small mirrors.
    let swell = vec3(grain(p + view.eye.w * 0.004, 1.7, point), 0.0, grain(p.zxy - view.eye.w * 0.003, 2.3, point)) * 0.10;
    let mirrored = reflect(d, normalize(up + swell));
    let fresnel = 0.02 + 0.98 * pow(1.0 - clamp(-dot(d, up), 0.0, 1.0), 4.4);
    let glitter = pow(max(dot(mirrored, view.sun.xyz), 0.0), 45.0) * 0.08;
    c += (1.0 - aloft()) * (sky(normalize(vec3(mirrored.x, abs(mirrored.y) + 0.02, mirrored.z)), 0.5) * fresnel * 0.6 + sunlight() * glitter) * (1.0 - ground.land);
  }
  return c;
}

/// How thick the cloud over `p` is: none below 0, closed from 0.25. Weather hundreds of kilometres wide
/// decides where, smaller sizes shape it.
fn cloud_depth(p: vec3<f32>, point: f32) -> f32 {
  // Waves, not noise: the card reads noise in steps, which would show as squares.
  let bend = sin(p.yzx / 330.0 + vec3(0.4, 1.9, 3.1)) * 95.0 + sin(p.zxy / 145.0 + vec3(2.2, 0.3, 4.4)) * 45.0;
  let q = p + bend;
  let weather = grain(q, 3300.0, 0.0);
  let shape = grain(q, 760.0, point) * 0.62 + grain(q.yzx, 210.0, point) * 0.42 + grain(q, 62.0, point) * 0.26
    + grain(q.zxy, 17.0, point) * 0.16 + grain(q, 4.6, point) * 0.09;
  return weather * 0.75 + shape - 0.07;
}

/// How much air, as if all of it were as thick as at the ground, lies on `t`
/// of a ray to the ground, km.
fn air_along(t: f32) -> f32 {
  let height = max(view.zenith.w, 0.001);
  return t * AIR_DEPTH / height * (1.0 - exp(-height / AIR_DEPTH));
}

/// The same all the way to the ground, `t` away along `d`. From far above, the
/// ray meets the ground at a flatter angle than it leaves the eye.
fn air_to_ground(d: vec3<f32>, t: f32) -> f32 {
  let slope = max(-dot(d, up_there(d, t)), 0.03);
  return mix(air_along(t), AIR_DEPTH / slope, smoothstep(30.0, 200.0, view.zenith.w));
}

/// The light `c` that comes along `d` through `air`, km.
fn through_air(c: vec3<f32>, d: vec3<f32>, air: f32) -> vec3<f32> {
  // Air is as bright as the sky just over the horizon.
  let rise = horizon() + 0.004;
  let level = normalize(d.xz + vec2(1e-5, 0.0)) * sqrt(max(1.0 - rise * rise, 0.0));
  return mix(c, sky(vec3(level.x, rise, level.y), 0.0), 1.0 - exp(-air / CLEAR_AIR));
}

/// Puts the clouds and `air` between the eye and `c`, `t` away along `d`.
fn veiled(c: vec3<f32>, d: vec3<f32>, t: f32, air: f32) -> vec3<f32> {
  var light = c;
  let to = reach(d, CLOUD_HEIGHT);
  if (to > 0.0 && to < t && aloft() < 1.0) {
    let p = place_on_earth(d, to);
    let point = point_size(d, to);
    // No clouds in the face of an eye that is passing through them.
    let depth = cloud_depth(p, point);
    let cover = smoothstep(0.0, 0.25, depth) * smoothstep(0.1, 2.5, view.zenith.w - CLOUD_HEIGHT) * (1.0 - aloft());
    if (cover > 0.0) {
      let toward = view.east.xyz * view.sun.x + view.south.xyz * view.sun.z;
      let ahead = cloud_depth(p + toward * 7.0, point);
      let bright = clamp(0.86 + (depth - ahead) * 1.6 + (depth - 0.2) * 0.35, 0.5, 1.2);
      let white = (sunlight() * max(dot(up_there(d, to), view.sun.xyz), 0.05) * 0.30 + vec3(0.16, 0.20, 0.28)) * bright;
      light = mix(light, white, cover * 0.94);
    }
  }
  return through_air(light, d, air);
}

/// The ground's own color `c` as seen from far above along `d`, where up is `up`.
/// The flatter one looks through the air, the more of it there is; at the
/// globe's edge there is nothing else, so it goes over into the air beyond.
fn globe(c: vec3<f32>, d: vec3<f32>, up: vec3<f32>) -> vec3<f32> {
  let haze = pow(1.0 - clamp(-dot(d, up), 0.0, 1.0), 4.4);
  return mix(c * 2.1 + vec3(0.006, 0.014, 0.040), AIR, haze) * daylight(up);
}

/// The Earth along the ray `d`, `t` away.
fn earth(d: vec3<f32>, t: f32) -> vec3<f32> {
  let p = place_on_earth(d, t);
  let point = point_size(d, t);
  let up = up_there(d, t);
  // The same place in the model's world, for its pattern and the vehicle's shadow.
  let from_eye = d * t * 1000.0;
  let ground = ground_at(p, point, from_eye.xz);
  let clean = globe(ground.color, d, up);
  if (aloft() >= 1.0) { return clean; }
  var c = lit_ground(ground, p, d, up, point, lit(view.eye.xyz + from_eye, up));
  if (view.zenith.w > CLOUD_HEIGHT) {
    let slant = CLOUD_HEIGHT / max(dot(up, view.sun.xyz), 0.2);
    let shade = p + (view.east.xyz * view.sun.x + view.south.xyz * view.sun.z) * slant;
    c *= 1.0 - 0.5 * smoothstep(0.0, 0.25, cloud_depth(shade, max(point, 3.0))) * smoothstep(0.1, 2.5, view.zenith.w - CLOUD_HEIGHT) * (1.0 - aloft());
  }
  return mix(veiled(c, d, t, air_to_ground(d, t)), clean, aloft());
}
