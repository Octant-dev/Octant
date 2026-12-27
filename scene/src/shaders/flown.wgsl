// The path flown: a wall from the ground up to where the vehicle was, a line
// along its top and one along its foot. Drawn on a layer of its own, which goes
// over the finished picture: its colors mean something and must stay as they are.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

struct Spot {
  top: vec3<i32>,      // from the Earth's middle, in parts of a metre
  seconds: f32,
  foot: vec3<i32>,
  color: u32,          // red, green, blue, and then whether the next spot is joined to it,
                       // its top is in the edge's color, it has no wall
};

struct Way {
  origin: vec4<i32>,   // the middle of the world, as the spots
  rest: vec4<f32>,     // what is left of it, m; w: the moment shown, seconds
  how: vec4<f32>,      // how strong the wall is, how strong the lines, seconds from one
                       // upright line to the next, points for each thickness of 1
  edge: vec4<f32>,     // the color of the edge; w: how long a part is, m
};

@group(0) @binding(23) var<uniform> way: Way;
@group(0) @binding(24) var<storage, read> spots: array<Spot>;
@group(0) @binding(25) var layer: texture_2d<f32>;

/// How strong the part to come is.
const TO_COME: f32 = 0.36;

/// A place in the world around the eye, m.
fn from_eye(at: vec3<i32>) -> vec3<f32> {
  let p = vec3<f32>(at - way.origin.xyz) * way.edge.w - way.rest.xyz;
  return vec3(dot(view.east.xyz, p), dot(view.zenith.xyz, p), dot(view.south.xyz, p)) - view.eye.xyz;
}

/// The same on the picture; w is how far ahead of the eye it is.
fn on_picture(p: vec3<f32>) -> vec4<f32> {
  return view.clip * vec4(p + view.eye.xyz, 1.0);
}

fn light_of(c: vec3<f32>) -> vec3<f32> {
  return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

fn color_of(s: Spot) -> vec3<f32> {
  return light_of(vec3(f32(s.color & 255u), f32((s.color >> 8u) & 255u), f32((s.color >> 16u) & 255u)) / 255.0);
}

fn joined(s: Spot) -> bool { return ((s.color >> 24u) & 1u) != 0u; }
fn edged(s: Spot) -> bool { return ((s.color >> 24u) & 2u) != 0u; }
fn bare(s: Spot) -> bool { return ((s.color >> 24u) & 4u) != 0u; }

/// The share of `p`, seen from the eye, that the Earth does not hide.
fn before_the_earth(p: vec3<f32>) -> f32 {
  let q = p / 1000.0;
  let t = length(q);
  let h = view.zenith.w;
  // Along the line of sight, the point nearest to the Earth's middle.
  let nearest = -(EARTH_RADIUS + h) * q.y / t;
  if (nearest <= 0.0 || nearest >= t) { return 1.0; }
  let height = (h * (2.0 * EARTH_RADIUS + h) - nearest * nearest) / (2.0 * EARTH_RADIUS);
  return smoothstep(-0.1, -0.02, height);
}

struct Walled {
  @builtin(position) clip: vec4<f32>,
  @location(0) p: vec3<f32>,
  @location(1) seconds: f32,
  @location(2) up: f32,            // 0 at the ground, 1 at the vehicle
  @location(3) @interpolate(flat) color: vec3<f32>,
};

/// The wall from one spot to the next.
@vertex fn vs_wall(@builtin(vertex_index) k: u32, @builtin(instance_index) i: u32) -> Walled {
  let a = spots[i];
  var o: Walled;
  if (!joined(a) || bare(a)) { return o; }
  let b = spots[i + 1u];
  let next = k == 1u || k == 2u || k == 4u;
  let top = k == 2u || k == 4u || k == 5u;
  let at = select(select(a.foot, a.top, top), select(b.foot, b.top, top), next);
  o.p = from_eye(at);
  o.clip = on_picture(o.p);
  o.seconds = select(a.seconds, b.seconds, next);
  o.up = select(0.0, 1.0, top);
  o.color = color_of(a);
  return o;
}

@fragment fn fs_wall(i: Walled) -> @location(0) vec4<f32> {
  // How fast time goes on the picture is only known before any branch.
  let quick = max(fwidth(i.seconds), 1e-6);
  var strong = mix(0.26, 0.74, i.up);
  var color = i.color;
  let every = way.how.z;
  if (every > 0.0) {
    let t = i.seconds / every;
    let away = abs(t - round(t)) * every / quick;
    let line = (1.0 - smoothstep(0.25 * way.how.w, 0.25 * way.how.w + 0.9, away))
      * smoothstep(8.0, 20.0, every / quick / way.how.w);
    color = mix(color, vec3(0.9), line * 0.28);
    strong = mix(strong, 0.85, line * 0.35);
  }
  strong *= select(1.0, TO_COME, i.seconds > way.rest.w) * way.how.x * before_the_earth(i.p);
  return vec4(color * strong, strong);
}

struct Lined {
  @builtin(position) clip: vec4<f32>,
  @location(0) p: vec3<f32>,
  @location(1) seconds: f32,
  @location(2) @interpolate(linear) aside: f32,   // from the line's middle, points
  @location(3) @interpolate(flat) color: vec3<f32>,
};

/// Up to how high over its foot, m, the top counts as on the ground, and how much
/// nearer to the eye its line is taken to be then.
const LOW: f32 = 1.0;
const NEARER: f32 = 1.01;

/// Straight to the left of the way from `a` to `b`; 0 when they are one.
fn beside(a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
  let d = b - a;
  let l = length(d);
  return select(vec2(0.0), vec2(-d.y, d.x) / max(l, 1e-9), l > 1e-3);
}

/// How far ahead of the eye `p` is.
fn ahead_of_eye(p: vec3<f32>) -> f32 { return dot(p, view.forward.xyz); }

/// `a`, or where the way from it to `b` comes before the eye.
fn cut(a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
  let near = view.south.w;
  let from_a = ahead_of_eye(a);
  let from_b = ahead_of_eye(b);
  if (from_a >= near || from_b <= near) { return a; }
  return mix(a, b, (near - from_a) / (from_b - from_a));
}

/// The top or the foot of the wall at the spot `i`, from the eye.
fn end_of(i: u32, at_top: bool) -> vec3<f32> {
  return from_eye(select(spots[i].foot, spots[i].top, at_top));
}

/// A line `half` thick to each side along the tops or the feet of the wall.
fn line_at(k: u32, i: u32, at_top: bool, half: f32) -> Lined {
  var o: Lined;
  if (!joined(spots[i])) { return o; }
  let near = view.south.w;
  let begin = end_of(i, at_top);
  let end = end_of(i + 1u, at_top);
  if (max(ahead_of_eye(begin), ahead_of_eye(end)) <= near) { return o; }
  let next = k == 1u || k == 2u || k == 4u;
  let left = k == 2u || k == 4u || k == 5u;
  let p = select(cut(begin, end), cut(end, begin), next);
  o.p = p;
  o.clip = on_picture(p);
  // Half the picture in points: one of them at a length of 1 is view.east.w.
  let half_size = vec2(length(view.right.xyz), length(view.up.xyz)) / view.east.w;
  let here = on_picture(cut(begin, end));
  let there = on_picture(cut(end, begin));
  let own = beside(here.xy / here.w * half_size, there.xy / there.w * half_size);
  // Where two lines meet, both end on the line half way between them.
  var other = vec2(0.0);
  if (next && joined(spots[i + 1u])) {
    let c = end_of(i + 2u, at_top);
    let q = on_picture(c);
    if (ahead_of_eye(c) > near) { other = beside(there.xy / there.w * half_size, q.xy / q.w * half_size); }
  }
  if (!next && i > 0u) {
    if (joined(spots[i - 1u])) {
      let c = end_of(i - 1u, at_top);
      let q = on_picture(c);
      if (ahead_of_eye(c) > near) { other = beside(q.xy / q.w * half_size, here.xy / here.w * half_size); }
    }
  }
  var out = own;
  if (dot(own, other) > 0.2) {
    out = normalize(own + other);
    out /= max(dot(out, own), 0.5);
  }
  o.aside = select(-half, half, left);
  o.clip += vec4(out * o.aside / half_size * o.clip.w, 0.0, 0.0);
  // What went along the ground lies in it: a little nearer, the line shows whole.
  let up = vec3<f32>(spots[i].top - spots[i].foot) * way.edge.w;
  if (dot(up, up) < LOW * LOW) { o.clip.z *= NEARER; }
  o.seconds = select(spots[i].seconds, spots[i + 1u].seconds, next);
  o.color = color_of(spots[i]);
  if (at_top && edged(spots[i])) { o.color = light_of(way.edge.rgb); }
  return o;
}

/// Half the thickness of the line along the top, and with what is around it.
const TOP: f32 = 1.25;
const AROUND: f32 = 2.4;
/// Half the thickness of the line on the ground.
const FOOT: f32 = 0.6;

@vertex fn vs_top(@builtin(vertex_index) k: u32, @builtin(instance_index) i: u32) -> Lined {
  return line_at(k, i, true, AROUND * way.how.w + 1.0);
}

@vertex fn vs_foot(@builtin(vertex_index) k: u32, @builtin(instance_index) i: u32) -> Lined {
  return line_at(k, i, false, FOOT * way.how.w + 1.0);
}

/// The share of a point that a line `half` thick to each side covers.
fn covers(aside: f32, half: f32) -> f32 {
  return clamp(half * way.how.w + 0.5 - abs(aside), 0.0, 1.0);
}

@fragment fn fs_top(i: Lined) -> @location(0) vec4<f32> {
  let strong = select(1.0, TO_COME, i.seconds > way.rest.w) * way.how.y * before_the_earth(i.p);
  let inner = covers(i.aside, TOP);
  let all = max(inner, covers(i.aside, AROUND) * 0.6);
  return vec4(mix(i.color, vec3(1.0), 0.25) * inner, all) * strong;
}

@fragment fn fs_foot(i: Lined) -> @location(0) vec4<f32> {
  let strong = covers(i.aside, FOOT) * way.how.x * before_the_earth(i.p);
  return vec4(i.color, 1.0) * strong * select(0.6, 0.6 * TO_COME, i.seconds > way.rest.w);
}
