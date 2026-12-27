// What burns: every plume is marched at half the picture's size, inside one
// cone that holds them all. And the thrusters' puffs.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

/// What one place in the fire sends out and how much it hides, for each metre.
struct Burning {
  light: vec3<f32>,
  hides: f32,
};

/// Where in a plume a place is.
struct Inside {
  along: f32,          // from the nozzle
  aside: f32,          // from the middle line
  radius: f32,         // of the nozzle
  power: f32,
  open: f32,           // 1 without air around, where a plume spreads
  ragged: f32,         // noise, -0.5 to 0.5
};

/// The light on white smoke, of which the share `bright` faces the sun.
fn smoke_light(bright: f32) -> vec3<f32> {
  return sunlight() * 0.24 * bright + vec3(0.36, 0.38, 0.42);
}

/// Solid propellant: bright metal smoke, white in its heart.
fn solid(q: Inside) -> Burning {
  let wide = q.radius * 1.02 + q.along * (0.052 + 0.42 * q.open);
  let x = q.aside / wide + q.ragged * (0.34 + 1.7 * smoothstep(0.0, 30.0, q.along));
  let full = 1.0 - smoothstep(0.30, 1.08, x);
  let r2 = q.radius * q.radius;
  let heat = full * exp(-q.along / (33.0 * q.power + 0.1)) * r2 / (r2 + q.open * wide * wide * 0.6);
  let tint = mix(vec3(1.0, 0.26, 0.045), vec3(1.0, 0.72, 0.36), smoothstep(0.10, 0.75, heat));
  // What has burnt out still hides what is behind it, so it is lit like smoke.
  let hides = full * 0.42 * exp(-q.along / 40.0) * q.power * mix(1.0, 0.05, q.open);
  return Burning(tint * heat * (0.22 + heat) * 11.0 * q.power + smoke_light(0.5) * hides, hides);
}

/// Shock diamonds: two cones base to base in every cell, the rear one longer,
/// joined by a thin bright line.
fn diamonds(q: Inside, x: f32, gap: f32) -> f32 {
  let cell = q.along / gap - 0.12 + q.ragged * 0.10;
  let part = fract(cell);
  let taper = select((part - 0.42) / 0.42, (0.42 - part) / 0.24, part < 0.42);
  let edge = 0.50 * (1.0 - taper);
  let cones = smoothstep(edge + 0.20, edge - 0.24, x) * smoothstep(0.0, 0.12, edge)
    * (0.25 + 0.75 * smoothstep(1.0, 0.0, taper));
  let line = 0.16 * smoothstep(0.16, 0.0, x);
  return (cones + line) * exp(-max(cell, 0.0) / 1.9) * step(0.0, cell) * (1.0 - q.open);
}

/// Liquid fuel: clear and blue, with shock diamonds in the air.
fn liquid(q: Inside, hydrogen: bool, air: f32) -> Burning {
  let wide = q.radius * 0.96 + q.along * (0.030 + 0.62 * q.open);
  let x = q.aside / wide;
  let full = 1.0 - smoothstep(0.25, 1.05, x + q.ragged * (0.10 + 0.9 * smoothstep(4.0, 30.0, q.along)));
  let thinner = 1.0 + q.open * (wide * wide / (q.radius * q.radius) - 1.0) * 0.55;
  let fade = exp(-q.along / (mix(17.0, 9.0, q.open) * q.power + 0.1)) / thinner;
  var tint = mix(vec3(0.34, 0.42, 1.0), vec3(1.0, 0.44, 0.17), smoothstep(0.6, 9.0, q.along) * (1.0 - q.open));
  if (hydrogen) { tint = vec3(0.30, 0.50, 1.0); }
  let beat = diamonds(q, x, q.radius * mix(2.7, 7.0, 1.0 - air));
  return Burning(
    (tint * full * fade * mix(1.7, 2.6, q.open) + vec3(1.0, 0.70, 0.60) * beat * 8.0) * q.power,
    full * fade * 0.05 * air,
  );
}

/// Where the ray `rd` from the eye enters and leaves the cone round all
/// plumes; both are 0 when it misses it.
fn through_cone(rd: vec3<f32>) -> vec2<f32> {
  let origin = view.eye.xyz - view.base.xyz;
  let axis = view.axis.xyz;
  let widens = view.right.w;
  let dv = dot(rd, axis);
  let qv = dot(origin, axis);
  let here = view.up.w + widens * qv;
  let a = dot(rd, rd) - dv * dv * (1.0 + widens * widens);
  let b = dot(rd, origin) - dv * qv - widens * dv * here;
  let c = dot(origin, origin) - qv * qv - here * here;
  var near = 0.0;
  var far = 1e4;
  if (a > 0.0) {
    let inside = b * b - a * c;
    if (inside <= 0.0) { return vec2(0.0); }
    near = (-b - sqrt(inside)) / a;
    far = (-b + sqrt(inside)) / a;
  }
  if (abs(dv) > 1e-5) {
    let s0 = -qv / dv;
    let s1 = (view.base.w - qv) / dv;
    near = max(near, min(s0, s1));
    far = min(far, max(s0, s1));
  }
  return vec2(near, far);
}

const STEPS: i32 = 44;

/// rgb is light, a is how much it hides.
@fragment fn fs_fire(i: Full) -> @location(0) vec4<f32> {
  let count = i32(view.forward.w);
  if (count == 0) { discard; }
  let rd = ray(i.uv);
  let cone = through_cone(rd);
  let near = max(cone.x, 0.5);
  let far = min(cone.y, ahead_at(textureLoad(depth, vec2<i32>(i.clip.xy * 2.0), 0)));
  if (far <= near) { discard; }

  let axis = view.axis.xyz;
  let u = normalize(cross(axis, vec3(0.31, 0.2, 0.93)));
  let w = cross(axis, u);
  let air = exp(-view.sun.w / 7.5);
  let open = (1.0 - air) * (1.0 - air);
  let dt = (far - near) / f32(STEPS);
  let len = dt * length(rd);
  let jitter = dither(i.clip.xy);
  let sun = vec3(dot(view.sun.xyz, u), dot(view.sun.xyz, w), dot(view.sun.xyz, axis)) * 2.2;

  var light = vec3(0.0);
  var through = 1.0;
  for (var n = 0; n < STEPS; n++) {
    let p = view.eye.xyz + rd * (near + dt * (f32(n) + jitter));
    let q = p - view.base.xyz;
    let s = dot(q, axis);
    let across = vec2(dot(q, u), dot(q, w));
    let flow = vec3(across / 15.0, s / 24.0 - view.eye.w * 2.1);
    let big = cloudy(flow).r;
    let ragged = big * 0.62 + cloudy(flow * vec3(3.3, 3.3, 2.6)).g * 0.38 - 0.5;

    var sum = Burning(vec3(0.0), 0.0);
    for (var j = 0; j < count; j++) {
      let plume = plumes[j];
      let to = p - plume.at.xyz;
      let along = dot(to, plume.way.xyz);
      if (along < 0.0) { continue; }
      let inside = Inside(along, length(to - plume.way.xyz * along), plume.at.w, plume.power.x, open, ragged);
      var one: Burning;
      if (plume.way.w == SOLID) {
        one = solid(inside);
      } else if (plume.way.w == PLASMA) {
        one = plasma(inside);
      } else {
        one = liquid(inside, plume.way.w == HYDROGEN, air);
      }
      sum.light += one.light;
      sum.hides += one.hides;
    }

    // Exhaust smoke, lit by the sun and by the fire above it.
    let round = 3.6 + s * 0.125;
    let puff = clamp(1.25 - length(across) / round + ragged * 2.3, 0.0, 1.0);
    let smoke = puff * smoothstep(16.0, 66.0, s) * (1.0 - smoothstep(0.62, 1.0, s / view.base.w)) * view.axis.w * 0.30;
    if (smoke > 0.002) {
      let toward = cloudy(flow + vec3(sun.xy / 15.0, sun.z / 24.0)).r;
      let bright = clamp(0.42 + (big - toward) * 3.2 + dot(across / round, normalize(sun.xy)) * 0.55, 0.10, 1.0);
      let glow_above = vec3(1.0, 0.40, 0.12) * 3.4 * exp(-(s - 9.0) / 17.0);
      sum.light += (smoke_light(bright) + glow_above) * smoke;
      sum.hides += smoke;
    }

    let keep = exp(-sum.hides * len);
    light += through * sum.light * select(len, (1.0 - keep) / max(sum.hides, 1e-4), sum.hides > 1e-3);
    through *= keep;
    if (through < 0.015) { break; }
  }
  return vec4(light, 1.0 - through);
}

/// A thruster's puff: a cone of thin gas, thickest where it leaves.
struct Gas {
  @builtin(position) clip: vec4<f32>,
  @location(0) along: f32,
  @location(1) world: vec3<f32>,
  @location(2) normal: vec3<f32>,
};

@vertex fn vs_puff(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Gas {
  let puff = puffs[i];
  let axis = puff.way.xyz;
  let u = normalize(cross(axis, select(vec3(0.0, 1.0, 0.0), vec3(1.0, 0.0, 0.0), abs(axis.y) > 0.9)));
  let w = cross(axis, u);
  // Twelve sides of two triangles each.
  let k = v % 6u;
  let side = v / 6u + select(0u, 1u, k == 1u || k == 2u || k == 4u);
  let end = f32(k == 2u || k == 4u || k == 5u);
  let turn = f32(side) * 6.2831853 / 12.0;
  let out = u * cos(turn) + w * sin(turn);
  let long = puff.at.w * (0.9 + 0.1 * sin(view.eye.w * 90.0 + f32(i) * 2.1));
  let world = puff.at.xyz + axis * end * long + out * puff.at.w * (0.02 + 0.20 * end);
  return Gas(view.clip * vec4(world, 1.0), end, world, out);
}

@fragment fn fs_puff(i: Gas) -> @location(0) vec4<f32> {
  let v = normalize(view.eye.xyz - i.world);
  let face = abs(dot(normalize(i.normal), v));
  let fade = 1.0 - i.along;
  return vec4(vec3(0.75, 0.85, 1.0) * fade * fade * face * face * 1.5, 0.0);
}
