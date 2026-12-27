// The glow of what the air heats, and of the air around it.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

/// The light of a surface at `kelvin`: Planck's law at three wavelengths (610, 550 and 465 nm), over that at
/// 1,900 K. The step from dark to bright is eased, as a camera set for the night side would show it.
fn radiance(kelvin: f32) -> vec3<f32> {
  let over = 1.0 / 1900.0 - 1.0 / max(kelvin, 300.0);
  return vec3(5.0, 1.75, 0.22) * exp(vec3(23587.0, 26160.0, 30942.0) * over * 0.55);
}

/// How much the surface at `p`, facing `n`, glows: hottest where the air strikes it squarely and near the
/// point it strikes first, by the fourth root of the heat a blunt body takes there.
fn glowing(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
  let far = distance(p, view.hot.xyz);
  if (view.hot.w < 700.0 || far > view.wind.w) { return vec3(0.0); }
  let square = max(dot(n, view.wind.xyz), 0.0);
  let kelvin = view.hot.w * pow(square * square + 0.004, 0.125) * pow(1.0 + far * 2.0, -0.125);
  return radiance(kelvin) * smoothstep(view.wind.w, view.wind.w * 0.8, far);
}

/// The glowing air: a thin bright shell where it is stopped, and a pale wake
/// that thins out behind.
fn plasma(q: Inside) -> Burning {
  let far = q.along / q.radius;
  let shell = q.radius * sqrt(0.10 + far * 1.1);
  let x = q.aside / shell + q.ragged * 0.25 * smoothstep(0.0, 4.0, far);
  let edge = exp(-pow((x - 1.0) / 0.16, 2.0)) * exp(-far / 1.7);
  let wake = exp(-x * x * 1.6) * exp(-far / 5.0) * smoothstep(0.5, 3.5, far);
  let light = (vec3(1.0, 0.36, 0.13) * edge * 0.45 + vec3(1.0, 0.46, 0.34) * wake * 0.055) * q.power;
  return Burning(light, dot(light, vec3(0.01)));
}
