"""Petrel, an uncrewed high-speed research aircraft: `blender -b --factory-startup -P petrel.py -- <out.glb> [picture.png]`.

An original design; every size, mass and shape is an estimate. 22 m long, 11 m across. Given in (right,
ahead, up), m, from the centre of mass; the file has the nose at +z, the top at +y and the right at -x.
Parts that move, each with its origin on its hinge: Foreplane_L/R, Elevon_L/R, Tip_L/R, Rudder, Gear_N/L/R,
Door_N/L/R, Petal_1..12 on the body Petrel.
"""
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
import math, os, sys
import bpy
from mathutils import Vector
sys.path.insert(0, os.environ.get("PLACES", os.path.dirname(os.path.abspath(__file__))))
import places
from places import Shape, TAU
sys.dont_write_bytecode = True
places.PAINTS.update({
    "Skin": ((.74, .75, .76), .42, .05, "sheet"), "Skin_grey": ((.30, .32, .35), .45, .1, "sheet"), "Belly": ((.055, .058, .064), .6, 0, "black-tiles"),
    "Edge": ((.03, .032, .036), .5, .1, None), "Orange": ((.85, .17, .02), .45, 0, None), "Seam": ((.16, .17, .18), .6, .2, None), "Hot_metal": ((.24, .20, .17), .38, .9, None),
    "Duct": ((.02, .02, .022), .8, 0, None), "Tyre": ((.018, .018, .018), .9, 0, None), "Leg": ((.62, .64, .66), .35, .7, None), "Well": ((.50, .47, .30), .7, 0, None), "Lens": ((.02, .03, .06), .06, 0, None),
})
# The body's sections: ahead, half width, height of the edge, top above it, belly below it, how square the top is.
BODY = [(11.0, .02, -.10, .02, .02, 2.), (10.2, .17, -.10, .13, .10, 2.), (9.0, .42, -.10, .30, .20, 2.), (7.4, .72, -.09, .50, .32, 2.1), (5.6, .98, -.07, .68, .43, 2.2), (3.8, 1.16, -.05, .80, .52, 2.3),
        (2.0, 1.28, -.03, .86, .60, 2.4), (0., 1.36, 0, .90, .66, 2.5), (-2., 1.40, 0, .92, .68, 2.5), (-4., 1.38, 0, .92, .66, 2.4), (-6., 1.28, 0, .90, .60, 2.3), (-8., 1.10, .02, .86, .52, 2.1), (-9.4, .92, .05, .80, .46, 2.)]
SEAMS = [8.6, 6.6, 4.7, 2.9, .9, -1.1, -3.0, -4.9, -6.9, -8.7]

def section(y):
    for a, b in zip(BODY, BODY[1:]):
        if a[0] >= y >= b[0]:
            t = (a[0] - y) / (a[0] - b[0]); return [p + (q - p) * t for p, q in zip(a, b)]
def skin(y, t):
    """The body's surface at `ahead` y and angle t: 0 is the right edge, a quarter turn the top."""
    _, w, z, up, low, n = section(y); c, s = math.cos(t), math.sin(t); p = lambda v, k: math.copysign(abs(v) ** (2 / k), v)
    return (w * p(c, n if s >= 0 else 3.4), y, z + (up * p(s, n) if s >= 0 else low * p(s, 3.4)))
def body(s):
    ys = sorted({b[0] for b in BODY} | {11 - k * .4 for k in range(52)} | {q + d for q in SEAMS for d in (-.008, .008)}, reverse=True); ys = [y for y in ys if y >= -9.4]; n = 56
    for a, b in zip(ys, ys[1:]):
        mid = (a + b) / 2; seam = a - b < .02
        for i in range(n):
            t0, t1 = TAU * i / n, TAU * (i + 1) / n; deg = 360 * (i + .5) / n
            m = "Belly" if deg > 184 and deg < 356 else "Orange" if 7.6 < mid < 8.2 or -8.6 < mid < -7.7 else "Edge" if mid > 10.2 else "Skin_grey" if 62 < deg < 118 and mid < 7.6 else "Skin"
            s.face([skin(a, t0), skin(b, t0), skin(b, t1), skin(a, t1)], "Seam" if seam and mid < 10 else m, True)
    s.beam((0, 10.9, -.10), (0, 12.2, -.10), .035, "Leg"); s.beam((0, 12.2, -.1), (0, 12.6, -.1), .018, "Hot_metal")   # the air data probe

def hump(s):
    """The intake on the back, its duct and the engine bay that ends in the nozzle."""
    P = [(1.6, .74, .66, .46), (1.2, .77, .66, .50), (0, .82, .64, .58), (-2, .88, .60, .62), (-4, .92, .52, .62), (-6, .92, .40, .60), (-8, .88, .22, .62), (-9.4, .82, .05, .74)]
    n = 28
    def ring(q, i, k=1.):
        y, w, z, h = q; t = math.pi * i / n; c, v = math.cos(t), math.sin(t); f = lambda x: math.copysign(abs(x) ** .72, x); return (w * f(c) * k, y - (0 if q is not P[0] else v * -.55), z + h * f(v) * k)
    for j, (a, b) in enumerate(zip(P, P[1:])):
        for i in range(n):
            m = "Orange" if j == 0 else "Skin_grey" if 8 <= i < 20 else "Skin"
            s.face([ring(a, i), ring(b, i), ring(b, i + 1), ring(a, i + 1)], m, True)
    inner = [ring(P[0], i, .90) for i in range(n + 1)]; outer = [ring(P[0], i) for i in range(n + 1)]
    deep = [(x * .8, y - 2.4, .70 + (z - .70) * .7) for x, y, z in inner]
    for i in range(n): s.face([outer[i + 1], inner[i + 1], inner[i], outer[i]], "Edge"); s.face([inner[i + 1], deep[i + 1], deep[i], inner[i]], "Duct", True)
    s.face(deep, "Duct"); s.face([inner[0], inner[-1], deep[-1], deep[0]], "Duct")
    s.box((-.035, -1.0, .70), (.035, 1.5, 1.12), "Edge", .9)                                             # a splitter in the intake
    for y in (-3.2, -5.0):                                                                               # louvres over the engine bay
        for k in range(7): s.box((-.34, y - k * .13, 1.02 if y > -4 else .93), (.34, y - k * .13 + .05, 1.245 if y > -4 else 1.105), "Edge")

def wing(s, root, tip, side, thick, m, edge="Edge", low="Belly"):
    """A flat panel between two chords, each (right, front, back, up): sharp in front, blunt behind."""
    def chord(c, share):
        x, f, b, z = c; L = f - b; h = thick * share
        return [(side * x, f, z), (side * x, f - .06 * L, z + h * .30), (side * x, f - .45 * L, z + h * .5), (side * x, b, z + h * .16), (side * x, b, z - h * .16), (side * x, f - .45 * L, z - h * .5), (side * x, f - .06 * L, z - h * .30)]
    a, b = chord(root, 1), chord(tip, (tip[1] - tip[2]) / (root[1] - root[2]) if root[1] > root[2] else 1); paint = [edge, m, m, edge, low, low, edge]; k = len(a)
    for i in range(k):
        q = [a[i], a[(i + 1) % k], b[(i + 1) % k], b[i]]; s.face(q[::-1] if side > 0 else q, paint[i])
    s.face(a if side > 0 else a[::-1], edge); s.face(b[::-1] if side > 0 else b, edge)
def strip(s, p, q, w, m, up=(0, 0, 1)):
    p, q = Vector(p), Vector(q); a = (q - p).cross(Vector(up)).normalized() * w / 2; s.face([tuple(p - a), tuple(p + a), tuple(q + a), tuple(q - a)], m)

HINGE, FOLD = -6.9, 3.7                              # where the elevons and the wingtips turn
def front(x): return 1.9 - (x - 1.0) * 1.62          # the wing's front edge
def wings(s):
    for side in (1, -1):
        wing(s, (1.0, front(1.0), HINGE, -.02), (FOLD, front(FOLD), HINGE, -.02), side, .34, "Skin")
        for x in (1.9, 2.8): strip(s, (side * x, front(x) - .9, .152), (side * x, HINGE + .1, .09), .016, "Seam")
        strip(s, (side * 1.5, -1.9, .163), (side * 3.6, -4.6, .125), .22, "Orange")
        s.box((side * 2.62 - .06, HINGE - .1, -.20), (side * 2.62 + .06, HINGE + 1.3, -.05), "Skin_grey")        # an elevon's actuator
        e = Shape(); wing(e, (0, 0, -1.35, 0), (2.26, 0, -1.35, 0), side, .16, "Skin"); wing(e, (1.95, -.001, -1.352, 0), (2.262, -.001, -1.352, 0), side, .164, "Orange"); e.put("Elevon_" + "LR"[side > 0], (side * 1.42, HINGE - .02, -.02), "Petrel")
        t = Shape(); f = front(FOLD); wing(t, (0, f, HINGE, 0), (1.8, f - 2.9, HINGE - .5, 0), side, .20, "Orange")
        t.lathe([(0, .02), (.05, .05), (.2, .05), (.25, 0)], "Lens", 12, (side * 1.72, f - 2.86, 0), (0, -1, 0)); t.v = [(x, y, z) for x, y, z in t.v]
        t.put("Tip_" + "LR"[side > 0], (side * (FOLD + .01), 0, -.02), "Petrel")
        c = Shape(); wing(c, (0, .75, -.55, 0), (1.45, -.35, -.75, 0), side, .09, "Skin", low="Skin_grey"); wing(c, (1.05, -.045, -.695, 0), (1.452, -.351, -.752, 0), side, .064, "Orange", low="Orange"); c.lathe([(-.05, .13), (.03, .11), (.03, 0)], "Seam", 20, (0, 0, 0), (side, 0, 0))
        c.put("Foreplane_" + "LR"[side > 0], (side * .80, 6.4, .06), "Petrel")

def upright(s, low, high, thick, m):
    """The fin: like a wing, standing; each chord is (up, front, back)."""
    t = Shape(); wing(t, (low[0], low[1], low[2], 0), (high[0], high[1], high[2], 0), 1, thick, m, low=m)
    for f, k, sm in zip(t.f, t.m, t.smooth):
        s.face([(lambda p: (-p[2], -p[1], -p[0]))((t.v[i][0], t.v[i][1], t.v[i][2])) for i in f], t.names[k], sm)
def fin(s):
    upright(s, (.95, -4.2, -8.0), (3.7, -7.2, -8.0), .26, "Skin")
    upright(s, (2.6, -6.0, -8.001), (3.1, -6.545, -8.001), .30, "Orange")
    r = Shape(); upright(r, (.12, 0, -1.05), (2.55, 0, -.95), .10, "Skin_grey"); r.put("Rudder", (0, -8.03, 1.1), "Petrel")

def nozzle(s):
    o = (0, -9.4, .40); back = (0, -1, 0)
    s.lathe([(-.05, .80), (.35, .72), (.36, .62), (-.6, .60), (-1.8, .52), (-1.8, 0)], "Hot_metal", 48, o, back); s.lathe([(-1.78, .50), (-1.70, .30), (-1.45, 0)], "Duct", 32, o, back)
    for k in range(12):
        a = TAU * k / 12; r = Vector((math.cos(a), 0, math.sin(a))); u = Vector((-math.sin(a), 0, math.cos(a))); p = Shape(); f = lambda y, d, w: tuple(u * w + r * d + Vector((0, -y, 0)))
        lo = [f(0, 0, -.175), f(0, 0, .175), f(.62, -.10, .145), f(.62, -.10, -.145)]; hi = [f(0, .035, -.175), f(0, .035, .175), f(.62, -.08, .145), f(.62, -.08, -.145)]
        p.face(hi, "Hot_metal"); p.face(lo[::-1], "Duct")
        for i in range(4): j = (i + 1) % 4; p.face([lo[i], lo[j], hi[j], hi[i]], "Hot_metal")
        p.put(f"Petal_{k + 1}", (r.x * .665, -9.74, .40 + r.z * .665), "Petrel")

def patch(s, y0, y1, x0, x1, out, m, at=(0, 0, 0), rim=None):
    """A piece of the belly from y0 back to y1 and x0 to x1 (shares of its width), `out` m below it, about `at`."""
    def p(i, k, d=0.):
        y = y0 + (y1 - y0) * i / 8; c = x0 + (x1 - x0) * k / 8; t = 1.5 * math.pi + math.copysign(math.asin(min(1, abs(c) ** 1.7)), c); q = skin(y, t); return (q[0] - at[0], q[1] - at[1], q[2] - out + d - at[2])
    for i in range(8):
        for k in range(8): q = [p(i, k), p(i, k + 1), p(i + 1, k + 1), p(i + 1, k)]; s.face(q if x1 > x0 else q[::-1], m, True)
        if rim:
            for q in ([p(i, 0), p(i + 1, 0), p(i + 1, 0, .03), p(i, 0, .03)], [p(i, 8), p(i + 1, 8), p(i + 1, 8, .03), p(i, 8, .03)], [p(0, i), p(0, i + 1), p(0, i + 1, .03), p(0, i, .03)], [p(8, i), p(8, i + 1), p(8, i + 1, .03), p(8, i, .03)]): s.face(q, rim); s.face(q[::-1], rim)
            for k in range(8): q = [p(i, k, .03), p(i + 1, k, .03), p(i + 1, k + 1, .03), p(i, k + 1, .03)]; s.face(q if x1 > x0 else q[::-1], rim, True)
def edge_of(y, c): return skin(y, 1.5 * math.pi + math.copysign(math.asin(abs(c) ** 1.7), c))

def wheel(s, at, r, w): s.lathe([(-w / 2, 0), (-w / 2, r * .55)], "Leg", 32, at, (1, 0, 0)); s.lathe([(-w / 2, r * .55), (-w / 2, r * .9), (-w * .3, r), (w * .3, r), (w / 2, r * .9), (w / 2, r * .55)], "Tyre", 40, at, (1, 0, 0)); s.lathe([(w / 2, r * .55), (w / 2, 0)], "Leg", 32, at, (1, 0, 0))
def gear(s):
    """Legs drawn down; the nose leg folds ahead about x, the main legs inwards about the line ahead."""
    g = Shape(); g.lathe([(0, .075), (.75, .075), (.75, .05), (1.50, .05)], "Leg", 20, (0, 0, 0), (0, 0, -1)); g.beam((0, .5, -.1), (0, 0, -.85), .05, "Leg"); g.beam((-.24, 0, -1.50), (.24, 0, -1.50), .06, "Leg")
    for x in (-.17, .17): wheel(g, (x, 0, -1.50), .27, .15)
    g.lathe([(0, .07), (.06, .07), (.07, 0)], "Lamp", 16, (0, .1, -.9), (0, 1, 0)); g.put("Gear_N", (0, 5.0, -.15), "Petrel")
    for x in (-1, 1):
        h = edge_of(5.4, x * .32); d = Shape(); patch(d, 6.4, 4.4, x * .32, x * .004, .034, "Belly", h, "Well"); d.put("Door_N" + "LR"[x > 0], h, "Petrel")
        m = Shape(); m.lathe([(0, .10), (.8, .10), (.8, .065), (1.35, .065)], "Leg", 20, (0, 0, 0), (0, 0, -1)); m.beam((-x * .12, .12, -.12), (0, 0, -.8), .06, "Leg"); m.beam((0, .42, -.12), (0, 0, -.7), .05, "Leg"); wheel(m, (x * .17, 0, -1.37), .40, .26); m.put("Gear_" + "LR"[x > 0], (x * 1.75, -1.1, -.14), "Petrel")
        h = edge_of(-1.1, x * .92); d = Shape(); patch(d, -.55, -1.65, x * .92, x * .24, .034, "Belly", h, "Well"); d.put("Door_" + "LR"[x > 0], h, "Petrel")
    patch(s, 6.38, 4.42, -.31, .31, .003, "Duct")
    for x in (-1, 1):                                                # a fairing over each main leg's hinge, open below
        P = [(.15, .02, .02), (-.35, .17, .16), (-.75, .21, .22), (-1.45, .21, .22), (-2.0, .15, .14), (-2.7, .02, .02)]; n = 14
        ring = lambda q, i: (x * 1.72 + q[1] * math.cos(math.pi * i / n), q[0], -.10 - q[2] * math.sin(math.pi * i / n))
        for p, q in zip(P, P[1:]):
            for i in range(n): s.face([ring(p, i), ring(p, i + 1), ring(q, i + 1), ring(q, i)], "Belly", True)
    for x in (-1, 1): patch(s, -.57, -1.63, x * .25, x * .91, .003, "Duct")

def details(s):
    for y, a in ((9.4, 70), (9.4, 110), (8.9, 90), (4.2, 60), (4.2, 120)): s.lathe([(0, .035), (.012, .03), (.012, 0)], "Seam", 12, skin(y, math.radians(a)), (0, 0, 1))
    s.lathe([(-.16, .2), (0, .2), (.09, .16), (.16, .09), (.18, 0)], "Lens", 32, (0, 8.0, -.36), (0, 0, -1))      # the camera under the nose
    for y, h in ((3.2, .30), (-3.2, .34)): s.box((-.015, y - .22, -.60 - h + .1), (.015, y + .12, -.55), "Orange", .8)  # antennas
    for x in (1, -1):
        for y, z in ((3.0, 5.2),): s.face([(lambda p: (p[0] * 1.004, p[1], p[2] * 1.004 + .003))(skin(q, math.radians(d if x > 0 else 180 - d))) for q, d in ((z, 22), (y, 22), (y, 44), (z, 44))][::x], "Skin_grey")
        for k in range(4): strip(s, (x * (1.7 + k * .1), -5.0, .125), (x * (1.7 + k * .1), -5.5, .115), .03, "Seam")

def build():
    s = Shape(); body(s); hump(s); fin_holder = Shape(); wings_later = s
    nozzle_static = s; o = (0, 0, 0)
    root = Shape(); root.beam((0, 0, 0), (0, .01, 0), .001, "Seam"); root.put("Petrel")
    wings(s); fin(s); nozzle(s); gear(s); details(s); s.put("Airframe", parent="Petrel"); places.build("Runway")

if __name__ == "__main__":
    out, *picture = sys.argv[sys.argv.index("--") + 1:]; bpy.ops.wm.read_factory_settings(use_empty=True); build()
    print("faces", sum(len(o.data.polygons) for o in bpy.data.objects), "parts", len(bpy.data.objects))
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_yup=True, export_extras=True)
