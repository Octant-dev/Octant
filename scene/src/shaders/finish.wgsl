// From light to picture: the fire is laid over the model, what is bright
// glows, and a film curve brings it all into range.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

/// The fire at `uv`. It is half the picture's size, so at an edge of the model
/// the nearest points of it may belong to what is behind: only those about as
/// far away as this point count.
fn flames_at(uv: vec2<f32>) -> vec4<f32> {
  if (view.forward.w == 0.0) { return vec4(0.0); }
  let last = vec2<i32>(textureDimensions(depth)) - 1;
  let last_flame = vec2<i32>(textureDimensions(flames)) - 1;
  let near_here = textureLoad(depth, min(vec2<i32>(uv * vec2<f32>(last + 1)), last), 0);
  let at = uv * vec2<f32>(last_flame + 1) - 0.5;
  let share = fract(at);
  var sum = vec4(0.0);
  var weights = 0.0;
  for (var k = 0; k < 4; k++) {
    let next = vec2(k & 1, k >> 1u);
    let point = clamp(vec2<i32>(floor(at)) + next, vec2(0), last_flame);
    // Depth is one over the distance: its ratio is the ratio of distances.
    let near_there = textureLoad(depth, min(point * 2 + 1, last), 0);
    let differs = abs(near_there - near_here) / max(max(near_there, near_here), 1e-6);
    let close = mix(1.0 - share, share, vec2<f32>(next));
    let weight = close.x * close.y / (0.02 + differs) + 1e-5;
    sum += textureLoad(flames, point, 0) * weight;
    weights += weight;
  }
  return sum / weights;
}

/// The glow: the bright part, halved five times and added back up.
@fragment fn fs_bright(i: Full) -> @location(0) vec4<f32> {
  let f = textureSampleLevel(flames, clamped, i.uv, 0.0);
  let c = min(textureSampleLevel(picture, clamped, i.uv, 0.0).rgb * (1.0 - f.a) + f.rgb, vec3(40.0));
  let most = max(c.r, max(c.g, c.b));
  return vec4(c * max(most - 1.6, 0.0) / max(most, 1e-3), 1.0);
}

/// The four corners of a point.
fn corner(k: i32) -> vec2<f32> {
  return vec2(f32(k & 1) * 2.0 - 1.0, f32(k >> 1u) * 2.0 - 1.0);
}

@fragment fn fs_down(i: Full) -> @location(0) vec4<f32> {
  let point = 1.0 / vec2<f32>(textureDimensions(picture));
  var c = textureSampleLevel(picture, clamped, i.uv, 0.0).rgb * 4.0;
  for (var k = 0; k < 4; k++) {
    c += textureSampleLevel(picture, clamped, i.uv + point * corner(k), 0.0).rgb;
  }
  return vec4(c / 8.0, 1.0);
}

@fragment fn fs_up(i: Full) -> @location(0) vec4<f32> {
  let point = 1.0 / vec2<f32>(textureDimensions(picture));
  var c = vec3(0.0);
  for (var k = 0; k < 4; k++) {
    c += textureSampleLevel(picture, clamped, i.uv + point * corner(k) * 0.75, 0.0).rgb;
  }
  return vec4(c * 0.25 * 0.85, 1.0);
}

/// The film curve of ACES, S. Hill's fit.
fn film(light: vec3<f32>) -> vec3<f32> {
  var c = mat3x3(0.59719, 0.076, 0.0284, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777) * light;
  c = (c * (c + 0.0245786) - 0.000090537) / (c * (0.983729 * c + 0.4329510) + 0.238081);
  return mat3x3(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602) * c;
}

@fragment fn fs_final(i: Full) -> @location(0) vec4<f32> {
  let f = flames_at(i.uv);
  var c = textureSampleLevel(picture, clamped, i.uv, 0.0).rgb * (1.0 - f.a) + f.rgb;
  c += textureSampleLevel(glow, clamped, i.uv, 0.0).rgb * 0.085;
  let from_middle = i.uv - 0.5;
  c = film(c * 0.92 * (1.0 - dot(from_middle, from_middle) * 0.55));
  let over = textureSampleLevel(layer, clamped, i.uv, 0.0);
  c = clamp(c, vec3(0.0), vec3(1.0)) * (1.0 - over.a) + over.rgb;
  // A little unevenness hides the steps between 255 shades.
  return vec4(clamp(c, vec3(0.0), vec3(1.0)) + (dither(i.clip.xy) - 0.5) / 255.0, 1.0);
}
