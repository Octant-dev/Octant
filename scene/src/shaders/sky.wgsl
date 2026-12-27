// The sky: day or a low sun near the ground; black, with the Earth's bright
// edge and stars, above the air.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

/// How far the eye has left the air behind, 0 to 1.
fn space() -> f32 {
  return smoothstep(10.0, 62.0, view.zenith.w);
}

/// 1 by day, 0 with the sun low.
fn day() -> f32 {
  return smoothstep(0.30, 0.50, view.sun.y);
}

fn sunlight() -> vec3<f32> {
  let through_air = mix(vec3(4.6, 3.35, 2.25), vec3(5.2, 4.9, 4.4), day());
  return mix(through_air, vec3(5.6, 5.4, 5.1), space());
}

/// The height of the horizon, as the y of a direction; it sinks as one climbs.
fn horizon() -> f32 {
  let r = EARTH_RADIUS / (EARTH_RADIUS + max(view.zenith.w, 0.01));
  return -sqrt(1.0 - r * r);
}

/// How fast the Earth's bright edge fades with the direction: it is as thick
/// from everywhere, so the farther the horizon, the thinner it looks.
fn edge_fades() -> f32 {
  let to_horizon = sqrt(max(view.zenith.w, 0.0) * (2.0 * EARTH_RADIUS + max(view.zenith.w, 0.0)));
  let away = 1.0 + max(view.zenith.w, 0.0) / EARTH_RADIUS;
  return max(46.0, to_horizon / 39.0 * mix(1.0, away * 0.6, aloft()));
}

/// The light from direction `d`, blurred by `soft`, without clouds and stars.
fn sky(d: vec3<f32>, soft: f32) -> vec3<f32> {
  let rise = d.y - horizon() * (1.0 - soft);
  let toward = max(dot(normalize(vec3(d.x, 0.02, d.z)), normalize(vec3(view.sun.x, 0.0, view.sun.z))), 0.0);

  // With the sun low: warm at the horizon towards it, violet above, then dark.
  let edge = mix(vec3(0.40, 0.36, 0.46), vec3(1.75, 0.78, 0.30), pow(toward, 1.6));
  let violet = mix(vec3(0.22, 0.24, 0.40), vec3(0.62, 0.36, 0.34), toward);
  let rosy = mix(edge, violet, smoothstep(0.0, 0.22, rise));
  let evening = mix(rosy, vec3(0.030, 0.075, 0.19), smoothstep(0.08, 0.75, rise));
  let noon = mix(vec3(0.62, 0.78, 0.98), vec3(0.060, 0.185, 0.52), pow(clamp(rise, 0.0, 1.0), 0.55));
  let over = mix(evening, noon, day());

  // Below the horizon lies something like a hazy sea; only blurred light sees it.
  let near = mix(edge, vec3(0.60, 0.76, 0.96), day()) * 0.55;
  let deep = mix(vec3(0.018, 0.036, 0.070) + edge * 0.04, vec3(0.012, 0.075, 0.15), day());
  let under = mix(near, deep, pow(smoothstep(0.0, 0.30, -rise), 0.6));
  let air = mix(over, under, smoothstep(0.004 + soft * 0.4, -0.004 - soft * 0.5, rise));

  // From above the air: its thin bright edge, and the lit Earth.
  let x = d.y - horizon();
  let lit = clamp(view.sun.y * 1.6 + 0.25, 0.0, 1.0);
  // Where the ray is lowest: the air there is lit as the ground under it.
  let lowest = up_there(d, -(EARTH_RADIUS + view.zenith.w) * min(d.y, 0.0));
  let bright = mix(vec3(0.22, 0.52, 1.25), AIR * daylight(lowest), aloft());
  let limb = bright * exp(-max(x, 0.0) * mix(edge_fades(), 6.0, soft))
    * smoothstep(-0.05 - soft * 0.3, mix(0.004, 0.0, aloft()) + soft * 0.3, x);
  let ball = mix(vec3(0.035, 0.085, 0.19), vec3(0.30, 0.46, 0.70), exp(min(x, 0.0) * 7.0))
    * smoothstep(mix(0.003, 0.0, aloft()) + soft * 0.35, -0.004 - soft * 0.35, x);

  let glare = pow(max(dot(d, view.sun.xyz), 0.0), mix(1500.0, 6.0, sqrt(soft))) * mix(5.0, 0.35, soft);
  return mix(air, (limb + ball) * lit, space()) + sunlight() * glare * mix(0.35, 1.0, space());
}

/// The light that falls from all sides on a dull surface facing `n`. In the
/// air, haze, clouds and the ground take most of the blue out of it.
fn ambient(n: vec3<f32>) -> vec3<f32> {
  let light = sky(n, 1.0);
  let white = vec3(1.08, 1.0, 0.90) * dot(light, vec3(0.30, 0.45, 0.25)) * 1.25;
  return mix(light, white, 0.62 * (1.0 - space()));
}

/// Broken cloud: large weather decides where, four sizes of noise the edge.
fn cloud(at: vec2<f32>, layer: f32) -> f32 {
  let bend = cloudy(vec3(at * 0.21, layer)) - 0.5;
  let p = at + bend * 0.55;
  let n = cloudy(vec3(p * 0.5, layer)).r * 0.40
    + cloudy(vec3(p * 1.3, layer + 0.2)).g * 0.28
    + cloudy(vec3(p * 3.9, layer + 0.4)).r * 0.19
    + cloudy(vec3(p * 11.0, layer + 0.6)).g * 0.13;
  return smoothstep(0.46, 0.80, n + bend.x * 0.30);
}

fn stars(d: vec3<f32>) -> vec3<f32> {
  let h = hash(floor(d * 330.0));
  let near = smoothstep(0.40, 0.0, length(fract(d * 330.0) - 0.5));
  let b = (h - 0.996) * 250.0;
  return vec3(0.8, 0.88, 1.0) * step(0.996, h) * near * b * b * b * 2.2
    * smoothstep(0.03, 0.16, d.y - horizon());
}

/// All that is behind the model along `d`.
fn behind(d: vec3<f32>) -> vec3<f32> {
  let ground = reach(d, 0.0);
  if (ground > 0.0) { return earth(d, ground); }
  var c = sky(d, 0.0);
  // The clouds overhead are some 10 km up: gone when one is through them.
  let below = 1.0 - smoothstep(5.0, 13.0, view.zenith.w);
  if (below > 0.0 && d.y > 0.0) {
    let toward = pow(max(dot(d, view.sun.xyz), 0.0), 2.0);
    let evening = mix(vec3(0.40, 0.27, 0.30), vec3(2.3, 1.05, 0.48), toward);
    let light = mix(evening, vec3(1.25, 1.27, 1.30), day());
    let at = d.xz / (d.y + 0.10) * vec2(0.55, 0.26) + view.eye.w * 0.0015;
    c = mix(c, light, cloud(at, 0.3) * smoothstep(0.0, 0.10, d.y) * 0.66 * below);
  }
  if (space() > 0.0) { c += stars(d) * space(); }
  return c;
}

@fragment fn fs_sky(i: Full) -> @location(0) vec4<f32> {
  return vec4(behind(normalize(ray(i.uv))), 1.0);
}
