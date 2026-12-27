// The model: its corners, its materials and the light on them.
//
// Copyright (c) 2026 Arturo de los Rios.
// Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

struct Corner {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) normal: vec3<f32>,
  @location(2) uv: vec2<f32>,
  @location(3) @interpolate(flat) material: u32,
  @location(4) here: vec3<f32>,     // on the part's own axes
  @location(5) facing: vec3<f32>,   // the normal on those
};

@vertex fn vs(
  @location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) ids: vec2<u32>,
) -> Corner {
  let part = parts[ids.x];
  let world = part * vec4(p, 1.0);
  return Corner(view.clip * world, world.xyz, (part * vec4(n, 0.0)).xyz, uv, ids.y, p, n);
}

@vertex fn vs_shadow(@location(0) p: vec3<f32>, @location(3) ids: vec2<u32>) -> @builtin(position) vec4<f32> {
  return view.sun_clip * parts[ids.x] * vec4(p, 1.0);
}

/// The share of light from `l` that a surface sends to `v` (GGX).
fn shine(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, base: vec3<f32>, metal: f32, rough: f32) -> vec3<f32> {
  let h = normalize(l + v);
  let nl = max(dot(n, l), 0.0);
  let nv = max(dot(n, v), 0.001);
  let nh = max(dot(n, h), 0.0);
  let a = rough * rough;
  let a2 = a * a;
  let d = nh * nh * (a2 - 1.0) + 1.0;
  let k = a * 0.5 + 0.02;
  let straight = mix(vec3(0.04), base, metal);
  let fresnel = straight + (1.0 - straight) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
  let mirror = fresnel * a2 / (3.1416 * d * d) * 0.25 / ((nl * (1.0 - k) + k) * (nv * (1.0 - k) + k));
  return (base * (1.0 - metal) * (1.0 - fresnel) / 3.1416 + min(mirror, vec3(24.0))) * nl;
}

fn skin_color(skin: f32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
  if (skin == 1.0) { return textureSampleGrad(skin1, wrap, uv, dx, dy).rgb; }
  if (skin == 2.0) { return textureSampleGrad(skin2, wrap, uv, dx, dy).rgb; }
  return textureSampleGrad(skin3, wrap, uv, dx, dy).rgb;
}

/// Roughness in y, metal in z.
fn skin_surface(skin: f32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec4<f32> {
  if (skin == 1.0) { return textureSampleGrad(skin1_orm, wrap, uv, dx, dy); }
  if (skin == 2.0) { return textureSampleGrad(skin2_orm, wrap, uv, dx, dy); }
  return textureSampleGrad(skin3_orm, wrap, uv, dx, dy);
}

struct Surface {
  base: vec3<f32>,
  metal: f32,
  rough: f32,
  normal: vec3<f32>,
  earth: f32,          // how far it has become the Earth's own ground, 0 to 1
};

/// A thin sheet is never quite flat: its reflections ripple.
fn sheet(s: Surface, uv: vec2<f32>) -> Surface {
  var o = s;
  let r = cloudy(vec3(uv.x * 9.0, uv.y * 4.0, 0.2)) - 0.5;
  o.normal = normalize(s.normal + vec3(r.x, r.y, -r.x) * 0.035 * (0.3 + s.metal));
  return o;
}

/// Tiles in a picture: its dark joints are read as grooves. `px` and `py` are
/// how the place changes from one point of the picture to the next.
fn tiles(s: Surface, skin: f32, uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, px: vec3<f32>, py: vec3<f32>) -> Surface {
  var o = s;
  let grey = vec3(0.35, 0.4, 0.25);
  let here = sqrt(dot(s.base, grey));
  let hx = clamp(sqrt(dot(skin_color(skin, uv + dx, dx, dy), grey)) - here, -0.12, 0.12);
  let hy = clamp(sqrt(dot(skin_color(skin, uv + dy, dx, dy), grey)) - here, -0.12, 0.12);
  let a = cross(py, s.normal);
  let b = cross(s.normal, px);
  let det = dot(px, a);
  if (abs(det) > 1e-12) {
    o.normal = normalize(abs(det) * s.normal - sign(det) * (hx * a + hy * b) * 0.022);
  }
  let r = cloudy(vec3(uv * 21.0, 0.4)) - 0.5;
  o.metal = 0.0;
  o.rough += r.x * 0.16;
  o.base *= 1.0 + r.y * 0.10;
  return o;
}

/// Black tiles without a picture: joints and small differences, from the
/// part's own axes. `e` is how much `q` changes from point to point.
fn black_tiles(s: Surface, q: vec2<f32>, e: vec2<f32>) -> Surface {
  var o = s;
  let g = abs(fract(q) - 0.5);
  let joint = max(smoothstep(0.478 - e.x, 0.5, g.x), smoothstep(0.478 - e.y, 0.5, g.y))
    * smoothstep(0.35, 0.10, max(e.x, e.y));
  let tone = hash(vec3(floor(q), 3.0));
  o.base = s.base * (1.6 + tone * 1.5) * (1.0 - joint * 0.75);
  o.rough = 0.46 + tone * 0.20 + joint * 0.2;
  return o;
}

/// Ground: patches of four sizes; where it is `open` and green, bare sand and
/// scrub too. `gone` is how far away it is, `reaches` how far it goes.
fn ground(s: Surface, q: vec2<f32>, gone: f32, open: bool, reaches: f32) -> Surface {
  var o = s;
  let far = cloudy(vec3(q / 610.0, dot(q, vec2(0.31, 0.95)) / 3100.0)).r;
  let mid = mix(cloudy(vec3(q / 83.0, dot(q, vec2(0.95, -0.31)) / 470.0)).g, 0.5, smoothstep(700.0, 5000.0, gone) * 0.8);
  let near = mix(cloudy(vec3(q / 9.0, 0.8)).r, 0.5, smoothstep(60.0, 420.0, gone));
  let fine = mix(cloudy(vec3(q / 0.9, 0.3)).g, 0.5, smoothstep(12.0, 70.0, gone));
  let wild = select(0.0, step(s.base.r, s.base.g), open);
  let bare = smoothstep(0.46, 0.72, far * 0.45 + mid * 0.38 + near * 0.12 + fine * 0.05) * wild;
  let scrub = smoothstep(0.40, 0.72, near * 0.4 + mid * 0.4 + fine * 0.2) * wild;
  let uneven = (far + mid + near * 0.7 + fine * 0.7 - 1.7) * mix(0.20, 0.8, wild);
  o.base = mix(s.base * (1.0 - 0.55 * scrub), vec3(0.42, 0.36, 0.25), bare) * (1.0 + uneven);
  if (open) { o.earth = smoothstep(0.35, 0.92, length(q) / max(reaches, 1.0)); }
  return o;
}

/// The fire's own light, from three points along it.
fn firelight(p: vec3<f32>, s: Surface, v: vec3<f32>) -> vec3<f32> {
  var c = vec3(0.0);
  if (view.fire.w <= 0.0) { return c; }
  for (var k = 0; k < 3; k++) {
    let to = view.base.xyz + view.axis.xyz * (3.0 + 11.0 * f32(k)) - p;
    let d2 = dot(to, to);
    let l = to / sqrt(d2);
    c += shine(s.normal, v, l, s.base, s.metal, max(s.rough, 0.35)) * view.fire.rgb * view.fire.w
      * smoothstep(-0.05, 0.5, dot(view.axis.xyz, l)) / (d2 + 12.0);
  }
  return c;
}

@fragment fn fs(i: Corner, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
  let m = materials[i.material];
  let skin = m.params.z;
  let finish = m.params.w;
  // The side of the part's box that this place is on, for tiles without a picture.
  let f = abs(i.facing);
  let side = select(select(i.here.xy, i.here.xz, f.y > f.z), i.here.yz, f.x > max(f.y, f.z)) / 0.31;
  // How things change to the next point is only known here, before any branch.
  let dx = dpdx(i.uv);
  let dy = dpdy(i.uv);
  let px = dpdx(i.world);
  let py = dpdy(i.world);
  let side_step = fwidth(side);

  let to_eye = view.eye.xyz - i.world;
  let away = length(to_eye);
  let v = to_eye / away;

  var s = Surface(m.color.rgb, m.params.x, m.params.y, normalize(i.normal), 0.0);
  if (!front) { s.normal = -s.normal; }
  if (skin > 0.0) {
    let o = skin_surface(skin, i.uv, dx, dy);
    s.base = skin_color(skin, i.uv, dx, dy);
    s.rough = o.g;
    s.metal = o.b;
    if (finish == SHEET) { s = sheet(s, i.uv); }
    if (finish == TILES) { s = tiles(s, skin, i.uv, dx, dy, px, py); }
  }
  if (finish == BLACK_TILES) { s = black_tiles(s, side, side_step); }
  if (finish == GROUND || finish == PAVED) { s = ground(s, i.here.xz, away, finish == GROUND, m.color.w); }
  s.rough = clamp(s.rough, 0.12, 1.0);

  let straight = mix(vec3(0.04), s.base, s.metal);
  let grazing = pow(1.0 - max(dot(s.normal, v), 0.0), 5.0);
  let mirror = straight + (max(vec3(1.0 - s.rough), straight) - straight) * grazing;
  var c = shine(s.normal, v, view.sun.xyz, s.base, s.metal, s.rough) * sunlight() * lit(i.world, s.normal);
  c += s.base * (1.0 - s.metal) * ambient(s.normal) * 0.75;
  c += sky(reflect(-v, s.normal), s.rough) * mirror;
  c += firelight(i.world, s, v);
  c += glowing(i.world, s.normal);

  if (s.earth > 0.0) {   // towards its edge the model's ground becomes the Earth's
    let t = away / 1000.0;
    let p = place_on_earth(-v, t);
    let point = point_size(-v, t);
    let beside = i.world.xz - view.eye.xz;
    c = mix(c, lit_ground(ground_at(p, point, beside), p, -v, up_there(-v, t), point, 1.0), s.earth);
  }
  // Far things lie behind air and cloud, and are gone where the ground curves away.
  if (away > 200.0) { c = veiled(c, -v, away / 1000.0, air_along(away / 1000.0)); }
  let gone = smoothstep(9000.0, 18000.0, away);
  if (gone > 0.0) { c = mix(c, behind(-v), gone); }
  return vec4(c, 1.0);
}
