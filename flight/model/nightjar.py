"""Nightjar, an uncrewed high-speed aircraft: `blender -b --factory-startup -P nightjar.py -- <out.glb>`.

An original design; every size is an estimate. One seamless body that ends in a flat, sharp nose. Given in (right,
ahead, up), m, from the centre of mass; the file has the nose at +z, the top at +y and the right at -x.
"""
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
import math, os, sys
import bpy
import numpy as np
sys.dont_write_bytecode = True
sys.path.insert(0, os.environ.get("PLACES", os.path.dirname(os.path.abspath(__file__))))
import places
from places import Shape, TAU
places.PAINTS.update({
    "Copper": ((.62, .27, .12), .30, .95, None), "Ember": ((1., .24, .03), .4, 0, None), "Duct": ((.012, .012, .014), .8, 0, None), "Bronze": ((.13, .10, .08), .34, .9, None),
    "Tyre": ((.018, .018, .018), .9, 0, None), "Leg": ((.50, .47, .44), .32, .8, None), "Lens": ((.02, .03, .06), .06, 0, None), "Hood": ((.030, .028, .028), .55, .4, None), "Skin": ((1, 1, 1), .4, .5, None),
})
# The outline of the right half: front edge from the nose to the wing's end, then the back edge.
FRONT = [(0, 12.6), (.12, 11.9), (.50, 9.0), (.92, 6.4), (1.45, 4.2), (2.35, 1.9), (4.2, -1.9), (6.6, -7.0)]
BACK = [(0, -8.3), (.9, -9.3), (1.95, -8.5), (3.1, -7.35), (4.2, -7.75), (6.6, -9.3)]
FOLD, HINGE = 4.2, -6.1
at = lambda line, x: float(np.interp(x, [p[0] for p in line], [p[1] for p in line]))
EDGE = np.array(FRONT + BACK[::-1]); SEGS = [(EDGE[i], EDGE[i + 1]) for i in range(len(EDGE) - 1)]

def inside(x, y):
    """How far a point is from the outline, m."""
    x, y = np.abs(np.asarray(x, float)), np.asarray(y, float); best = np.full(np.broadcast(x, y).shape, 1e9)
    for a, b in SEGS:
        d = b - a; t = np.clip(((x - a[0]) * d[0] + (y - a[1]) * d[1]) / (d @ d), 0, 1); best = np.minimum(best, np.hypot(x - a[0] - t * d[0], y - a[1] - t * d[1]))
    return best
bump = lambda v, m, w: np.exp(-((v - m) / w) ** 2)
def top(x, y):
    d = inside(x, y); a = abs(x); u = np.clip(d / 1.5, 0, 1)
    blade = .62 * (1 - (1 - u) ** 2.1)
    ridge = .50 * bump(a, .98, .42) * np.clip((4.5 - y) / 4, 0, 1) * np.clip((y + 9.5) / 1.5, 0, 1)      # over each engine
    spine = .13 * bump(a, 0, .30) * np.clip((1.5 - y) / 3, 0, 1) * np.clip((y + 8) / 5, 0, 1)
    return blade + (ridge + spine) * np.clip(d / .5, 0, 1)
def low(x, y):
    d = inside(x, y); u = np.clip(d / 1.1, 0, 1); keel = .30 * bump(abs(x), 0, 1.1) * np.clip((6.8 - y) / 3, 0, 1) * np.clip((y + 8.5) / 4, 0, 1)
    return -.34 * (1 - (1 - u) ** 2.4) - keel * np.clip(d / .7, 0, 1)

W, H, X0, Y0, Y1 = 2048, 3072, 6.8, -9.6, 12.6
def pictures():
    """The skin: irregular angular panels, copper edges, an ember line, small markings."""
    r = np.random.default_rng(11); gx, gy = np.meshgrid(np.linspace(-X0, X0, W), np.linspace(Y0, Y1, H)); ax = np.abs(gx); d = inside(gx, gy)
    seeds = np.stack([r.uniform(0, 6.8, 95), r.uniform(-9.4, 12.4, 95)], 1); tone = r.uniform(.72, 1.42, 95); n1 = np.full(gx.shape, 1e9); n2 = n1.copy(); who = np.zeros(gx.shape, int)
    for i, (sx, sy) in enumerate(seeds):
        e = np.abs(ax - sx) * 1.25 + np.abs(gy - sy) * .62 + .35 * np.abs((ax - sx) + (gy - sy) * .5); new = e < n1; n2 = np.where(new, n1, np.minimum(n2, e)); who = np.where(new, i, who); n1 = np.where(new, e, n1)
    seam = (n2 - n1) < .022; t = tone[who][..., None]; grain = r.normal(1, .035, gx.shape)[..., None]
    c = np.array([.052, .047, .045]) * t * grain; rough = .34 + .16 * (tone[who] - .7); metal = np.full(gx.shape, .62)
    def lay(mask, col, ro, me): c[mask] = col; rough[mask] = ro; metal[mask] = me
    lay(seam, (.012, .012, .013), .7, .2)
    lay((d > .30) & (d < .335), (1., .20, .02), .4, 0); lay(d < .085, (.60, .26, .11), .28, .95)
    for k in range(5): lay((np.abs(gy - (1.2 - k * .30) + (ax - 2.0) * 1.0) < .055) & (ax > 1.75) & (ax < 2.25), (.60, .26, .11), .3, .9)     # chevrons on the shoulders
    out = []
    lin = lambda v: np.where(v <= .0031308, v * 12.92, 1.055 * np.clip(v, 1e-9, 1) ** (1 / 2.4) - .055)
    for name, rgb, data in (("skin_color", lin(np.clip(c, 0, 1)), False), ("skin_orm", np.stack([np.ones_like(rough), np.clip(rough, 0, 1), metal], -1), True)):
        im = bpy.data.images.new(name, W, H, is_data=data); im.pixels.foreach_set(np.concatenate([rgb, np.ones((H, W, 1))], -1).astype(np.float32).ravel()); im.pack(); out.append(im)
    m = places.paint("Skin"); t = m.node_tree; p = t.nodes["Principled BSDF"]; a, b = [t.nodes.new("ShaderNodeTexImage") for _ in out]; a.image, b.image = out
    s = t.nodes.new("ShaderNodeSeparateColor"); t.links.new(a.outputs[0], p.inputs["Base Color"]); t.links.new(b.outputs[0], s.inputs[0]); t.links.new(s.outputs[1], p.inputs["Roughness"]); t.links.new(s.outputs[2], p.inputs["Metallic"])

def sheet(s, xs, front, back, sides, n, o=(0, 0, 0)):
    """The body's two faces between two lines, closed round the rim; `o` is the part's origin."""
    for side in sides:
        q = lambda x, k, f: (lambda y: (side * x - o[0], y - o[1], float(f(x, y)) - o[2]))(front(x) + (back(x) - front(x)) * (.5 - .5 * math.cos(math.pi * k / n)))
        T = [[q(x, k, top) for k in range(n + 1)] for x in xs]; L = [[q(x, k, low) for k in range(n + 1)] for x in xs]
        def f(p): s.face(p if side > 0 else p[::-1], "Skin", True)
        for i in range(len(xs) - 1):
            for k in range(n): f([T[i][k], T[i][k + 1], T[i + 1][k + 1], T[i + 1][k]]); f([L[i][k], L[i + 1][k], L[i + 1][k + 1], L[i][k + 1]])
            f([T[i][n], L[i][n], L[i + 1][n], T[i + 1][n]]); f([L[i][0], T[i][0], T[i + 1][0], L[i + 1][0]])
        for i, e in ((0, 1), (len(xs) - 1, -1)):
            if i == 0 and xs[0] == 0: continue
            for k in range(n): w = [T[i][k], L[i][k], L[i][k + 1], T[i][k + 1]]; f(w[::e])
def skin(s, name, origin, parent="Nightjar"):
    ob = s.put(name, origin, parent); me = ob.data; uv = me.uv_layers.new(name="skin"); base = ob
    ox, oy = 0., 0.
    while base: ox += base.location.x; oy += base.location.y; base = base.parent
    for l in me.loops: v = me.vertices[l.vertex_index].co; uv.data[l.index].uv = ((-(v.x + ox) + X0) / (2 * X0), (-(v.y + oy) - Y0) / (Y1 - Y0))
    return ob
def spread(a, b, n, *keep): return sorted({round(a + (b - a) * i / n, 4) for i in range(n + 1)} | {k for k in keep if a <= k <= b})

def nozzle(s, x):
    """A flat nozzle sunk into the back, with its glowing throat."""
    y1, w, z = -9.25, .46, .20
    R = [(-6.4, .50, .10, .30), (-7.6, .60, .20, .30), (-8.6, .56, .20, .24), (y1, .50, z, .17)]; n = 40      # ahead, half width, middle, half height
    def ring(q, i): t = TAU * i / n; f = lambda v: math.copysign(abs(v) ** .42, v); return (x + q[1] * f(math.cos(t)), q[0], q[2] + q[3] * f(math.sin(t)))
    for j, (a, b) in enumerate(zip(R, R[1:])):
        for i in range(n): s.face([ring(a, i), ring(b, i), ring(b, i + 1), ring(a, i + 1)], "Copper" if j == 2 else "Bronze", True)
    s.face([ring(R[3], i) for i in range(n)][::-1], "Copper")
    s.face([(x - w, y1 - .005, z - .115), (x + w, y1 - .005, z - .115), (x + w, y1 - .005, z + .115), (x - w, y1 - .005, z + .115)], "Duct")
    for k in range(6): xx = x - w + (k + .5) * 2 * w / 6; s.box((xx - .012, y1 - .02, z - .115), (xx + .012, y1 - .006, z + .115), "Copper")
    for k in range(6): s.box((x - w * .8, -4.1 - k * .22, 1.02 - k * .012), (x + w * .8, -4.0 - k * .22, 1.075 - k * .012), "Duct")
def intake(s):
    """The slot on the back: a low hood that sinks into the body behind it."""
    R = [(3.3, .66, .17), (2.4, .70, .19), (1.0, .66, .16), (-.4, .56, .08), (-1.8, .42, -.06)]; n = 36           # ahead, half width, height over the body
    def ring(q, i, k=1.):
        t = math.pi * i / n; f = lambda v: math.copysign(abs(v) ** .55, v); x = q[1] * f(math.cos(t)) * k
        y = q[0] - (.55 * abs(math.cos(t)) if q is R[0] else 0); b = float(top(x, y)) - .06; return (x, y, b + (float(top(0, q[0])) + q[2] - b) * f(math.sin(t)) * k)
    for a, b in zip(R, R[1:]):
        for i in range(n): s.face([ring(a, i), ring(b, i), ring(b, i + 1), ring(a, i + 1)], "Hood", True)
    out = [ring(R[0], i) for i in range(n + 1)]; lip = [(x * .93, y + .02, z - .035 * math.sin(math.pi * i / n)) for i, (x, y, z) in enumerate(out)]; deep = [(x * .8, y - 1.3, z - .12) for x, y, z in lip]
    for i in range(n): s.face([out[i + 1], lip[i + 1], lip[i], out[i]], "Copper"); s.face([lip[i + 1], deep[i + 1], deep[i], lip[i]], "Duct", True)
    s.face(deep, "Duct")
def wheel(s, c, r, w): s.lathe([(-w / 2, 0), (-w / 2, r * .55)], "Leg", 32, c, (1, 0, 0)); s.lathe([(-w / 2, r * .55), (-w / 2, r * .9), (-w * .3, r), (w * .3, r), (w / 2, r * .9), (w / 2, r * .55)], "Tyre", 40, c, (1, 0, 0)); s.lathe([(w / 2, r * .55), (w / 2, 0)], "Leg", 32, c, (1, 0, 0))
def gear():
    g = Shape(); g.lathe([(0, .08), (.7, .08), (.7, .055), (1.42, .055)], "Leg", 20, (0, 0, 0), (0, 0, -1)); g.beam((0, .5, 0), (0, 0, -.8), .05, "Leg"); g.beam((-.24, 0, -1.42), (.24, 0, -1.42), .06, "Leg")
    for x in (-.17, .17): wheel(g, (x, 0, -1.42), .27, .15)
    g.put("Gear_N", (0, 5.0, -.22), "Nightjar")
    for x in (-1, 1):
        m = Shape(); m.lathe([(0, .11), (.7, .11), (.7, .07), (1.31, .07)], "Leg", 20, (0, 0, 0), (0, 0, -1)); m.beam((0, .45, 0), (0, 0, -.7), .055, "Leg"); wheel(m, (x * .18, 0, -1.31), .40, .26); m.put("Gear_" + "LR"[x > 0], (x * 1.75, -1.1, -.20), "Nightjar")

def build():
    pictures(); r = Shape(); r.beam((0, 0, 0), (0, .01, 0), .001, "Duct"); r.put("Nightjar"); g = .012
    mid = lambda x: HINGE if 1.95 <= x else at(BACK, x)
    s = Shape(); xs = spread(0, 1.94, 34, .42, .95, .9, 1.18, 1.62)
    sheet(s, xs, lambda x: at(FRONT, x), lambda x: at(BACK, x), (1, -1), 90)
    sheet(s, spread(1.94, FOLD - g, 26, 2.35, 3.0), lambda x: at(FRONT, x), lambda x: HINGE, (1, -1), 60); skin(s, "Airframe", (0, 0, 0))
    for side in (1, -1):
        c = "LR"[side > 0]; o = (side * 3.0, HINGE - g, .0); e = Shape(); sheet(e, spread(1.97, FOLD - .03, 22, 3.0), lambda x: HINGE - g, lambda x: at(BACK, x), (side,), 14, o); skin(e, "Elevon_" + c, o)
        o = (side * FOLD, 0, 0); t = Shape(); sheet(t, spread(FOLD + g, 6.6, 24), lambda x: at(FRONT, x), lambda x: at(BACK, x), (side,), 30, o); skin(t, "Tip_" + c, o)
    d = Shape(); intake(d); nozzle(d, .98); nozzle(d, -.98)
    d.lathe([(-.1, .17), (0, .17), (.08, .13), (.14, .07), (.15, 0)], "Lens", 32, (0, 3.6, -.60), (0, 0, -1)); d.put("Details", (0, 0, 0), "Nightjar"); gear(); places.build("Runway")

if __name__ == "__main__":
    out, *_ = sys.argv[sys.argv.index("--") + 1:]; bpy.ops.wm.read_factory_settings(use_empty=True); build()
    print("faces", sum(len(o.data.polygons) for o in bpy.data.objects), "parts", len(bpy.data.objects)); bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_yup=True, export_extras=True)
