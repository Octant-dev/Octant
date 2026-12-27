"""Kestrel, a small rocket that lands on its engine: `blender -b --factory-startup -P kestrel.py -- <out.glb>`.

An original design; every size, mass and shape is an estimate. 15 m long, 1.8 m across. Given in (right,
ahead, up), m, from the middle of mass, with the nose ahead; the file has the nose at +z, the back at +y
and the right at -x. Parts that move, each with its origin on its hinge: Nozzle, Fin_R/B/L/T and
Leg_R/B/L/T (right, belly, left, top) on the body Kestrel. The place Site has the pad it leaves, at its
origin, and the one it lands on, 140 m north and 380 m east of there.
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
    "Shell": ((.80, .80, .78), .38, 0, "sheet"), "Carbon": ((.030, .032, .036), .5, .1, "sheet"), "Amber": ((.86, .30, .02), .42, 0, None), "Seam": ((.13, .14, .15), .6, .2, None),
    "Alloy": ((.52, .53, .55), .34, .9, None), "Bell": ((.21, .18, .16), .36, .95, None), "Soot": ((.025, .023, .022), .85, 0, None), "Lens": ((.02, .03, .06), .06, 0, None),
    "Pad_paint": ((.74, .74, .70), .7, 0, None), "Pad_top": ((.15, .15, .155), .9, 0, "paved"),
})
R, BASE, SHOULDER, TIP = .90, -6.2, 5.9, 8.8
AHEAD = (0, 1, 0)
SIDES = {"R": (1, 0), "B": (0, -1), "L": (-1, 0), "T": (0, 1)}      # outwards, as (right, up)

def nose(q):
    """The radius of the nose at the share q of its length: a tangent ogive with a rounded end."""
    L = TIP - SHOULDER; rho = (R * R + L * L) / (2 * R); return max(0, math.sqrt(max(0, rho * rho - (q * L) ** 2)) + R - rho)
def frame(side):
    """Out, along and across for the side, so that a part drawn once fits all four."""
    x, z = SIDES[side]; out = Vector((x, 0, z)); return out, Vector(AHEAD), out.cross(Vector(AHEAD))
def turned(s, side, faces):
    o, a, c = frame(side)
    for points, m, smooth in faces: s.face([tuple(o * p[0] + a * p[1] + c * p[2]) for p in points], m, smooth)
class Plan:
    """Faces in (out, ahead, across)."""
    def __init__(s): s.f = []
    def face(s, points, m, smooth=False): s.f.append((points, m, smooth))
    def loft(s, rings, m, caps=True):
        n = len(rings[0]); mid = lambda r: sum((Vector(p) for p in r), Vector()) / n
        for a, b in zip(rings, rings[1:]):
            for i in range(n):
                j = (i + 1) % n; q = [a[i], a[j], b[j], b[i]]; k = (Vector(q[1]) - Vector(q[0])).cross(Vector(q[2]) - Vector(q[0]))
                away = sum((Vector(p) for p in q), Vector()) / 4 - (mid(a) + mid(b)) / 2
                s.face(q if k.dot(away) > 0 else q[::-1], m)
        if caps:
            for r, other in ((rings[0], rings[1]), (rings[-1], rings[-2])):
                k = (Vector(r[1]) - Vector(r[0])).cross(Vector(r[2]) - Vector(r[0])); s.face(r if k.dot(mid(r) - mid(other)) > 0 else r[::-1], m)
    def bar(s, a, b, w, h, m, w1=None, h1=None):
        """A bar from a to b, w across and h deep, tapering to w1 and h1."""
        a, b = Vector(a), Vector(b); d = (b - a).normalized(); u = Vector((0, 0, 1)); u = (u - d * u.dot(d)).normalized(); v = d.cross(u); w1, h1 = w1 or w, h1 or h
        ring = lambda p, w, h: [tuple(p + u * x * w / 2 + v * y * h / 2) for x, y in ((1, .6), (.6, 1), (-.6, 1), (-1, .6), (-1, -.6), (-.6, -1), (.6, -1), (1, -.6))]
        s.loft([ring(a, w, h), ring(b, w1, h1)], m)

def body():
    s = Shape(); n = 72; lathe = lambda prof, m, **k: s.lathe(prof, m, n, (0, 0, 0), AHEAD, **k)
    lathe([(BASE, 0), (BASE, R * .97)], "Soot", smooth=False); lathe([(BASE, R * .97), (BASE + .05, R), (-4.3, R)], "Carbon")
    lathe([(-4.3, R), (-4.06, R)], "Amber"); lathe([(-4.06, R), (4.62, R)], "Shell"); lathe([(4.62, R), (SHOULDER, R)], "Carbon")
    steps = [k / 28 for k in range(29)]; prof = [(SHOULDER + q * (TIP - SHOULDER), nose(q)) for q in steps]
    cut = 21; lathe(prof[:3], "Amber"); lathe(prof[2:cut + 1], "Shell"); lathe(prof[cut:-1] + [(TIP - .035, .05), (TIP, 0)], "Carbon")
    for y in (-3.2, -1.05, 1.1, 3.2, 4.62, SHOULDER): s.lathe([(y - .012, R + .0005), (y - .008, R + .006), (y + .008, R + .006), (y + .012, R + .0005)], "Seam", n, (0, 0, 0), AHEAD)
    for deg in (45, 225):                                           # raceways for the lines between the tanks
        t = math.radians(deg); o = Vector((math.cos(t), 0, math.sin(t))); c = Vector((-math.sin(t), 0, math.cos(t))); p = lambda x, y, z: tuple(o * x + Vector(AHEAD) * y + c * z)
        a, b = -5.7, 4.5
        for q in ([(.89, a, -.11), (.89, b, -.11), (.985, b - .2, -.07), (.985, a + .2, -.07)], [(.985, a + .2, .07), (.985, b - .2, .07), (.89, b, .11), (.89, a, .11)], [(.985, a + .2, -.07), (.985, b - .2, -.07), (.985, b - .2, .07), (.985, a + .2, .07)], [(.89, b, -.11), (.89, b, .11), (.985, b - .2, .07), (.985, b - .2, -.07)], [(.89, a, .11), (.89, a, -.11), (.985, a + .2, -.07), (.985, a + .2, .07)]):
            q = [p(*v) for v in q]; k = (Vector(q[1]) - Vector(q[0])).cross(Vector(q[2]) - Vector(q[0])); m = sum((Vector(v) for v in q), Vector()) / 4 - o * .9 - Vector(AHEAD) * sum(v[1] for v in q) / 4
            s.face(q if k.dot(m if m.length > .02 else o) > 0 else q[::-1], "Carbon")
    for deg in (135, 315):                                          # thrusters: a block with four ports, and a camera under it
        t = math.radians(deg); o = Vector((math.cos(t), 0, math.sin(t))); c = Vector((-math.sin(t), 0, math.cos(t)))
        s.lathe([(0, .17), (.05, .16), (.07, .13), (.07, 0)], "Alloy", 32, tuple(o * .885 + Vector((0, 5.3, 0))), tuple(o))
        for x, y in ((.075, 0), (-.075, 0), (0, .075), (0, -.075)): s.lathe([(.0, .034), (.012, .034), (.004, .022), (.004, 0)], "Soot", 14, tuple(o * .953 + c * x + Vector((0, 5.3 + y, 0))), tuple(o))
        s.lathe([(0, .07), (.05, .06), (.05, .042)], "Seam", 20, tuple(o * .89 + Vector((0, 4.35, 0))), tuple(o)); s.lathe([(.045, .042), (.06, 0)], "Lens", 20, tuple(o * .89 + Vector((0, 4.35, 0))), tuple(o))
    for side in SIDES:                                              # what the legs and the fins hang on
        p = Plan(); p.loft([[(.86, y, -.27), (.86, y, .27), (x, y, .20), (x, y, -.20)] for y, x in ((-5.95, .90), (-5.80, 1.02), (-5.42, 1.02), (-5.2, .90))], "Alloy")
        p.loft([[(.86, y, -.10), (.86, y, .10), (x, y, .07), (x, y, -.07)] for y, x in ((5.0, .90), (5.15, .96), (5.65, .96), (5.8, .90))], "Alloy"); turned(s, side, p.f)
        o, a, c = frame(side)
    s.put("Body", parent="Kestrel")

def nozzle():
    """The engine's bell, with its origin where it swings."""
    s = Shape(); back = (0, -1, 0); prof = [(0, .19), (.12, .15), (.2, .15), (.3, .20), (.45, .275), (.65, .345), (.9, .405), (1.0, .42)]
    s.lathe([(-.15, 0), (-.15, .22), (0, .22), (0, .19)], "Alloy", 40, (0, 0, 0), back); s.lathe(prof, "Bell", 56, (0, 0, 0), back); s.lathe([(1.0, .42), (1.0, .40)], "Alloy", 56, (0, 0, 0), back)
    s.lathe([(x, r - .02) for x, r in prof][::-1] + [(.15, 0)], "Soot", 56, (0, 0, 0), back)
    for x, r in ((.42, .268), (.62, .34), (.82, .39)): s.lathe([(x - .018, r), (x - .012, r + .022), (x + .012, r + .022), (x + .018, r)], "Alloy", 56, (0, 0, 0), back)
    for t in (45, 225): c, d = math.cos(math.radians(t)), math.sin(math.radians(t)); s.beam((c * .5, .1, d * .5), (c * .27, -.42, d * .27), .05, "Alloy")
    s.put("Nozzle", (0, -6.0, 0), "Kestrel")

def fins():
    for side in SIDES:
        p = Plan(); ring = lambda x, f, b, h: [(x, f, 0), (x, f - (f - b) * .3, h), (x, b, h * .25), (x, b, -h * .25), (x, f - (f - b) * .3, -h)]
        p.loft([ring(.02, .42, -.42, .040), ring(.62, .33, -.40, .030)], "Carbon"); p.loft([ring(.62, .33, -.40, .030), ring(.80, .30, -.40, .024)], "Amber")
        p.bar((-.10, 0, 0), (.06, 0, 0), .12, .12, "Alloy"); s = Shape(); turned(s, side, p.f); o, a, c = frame(side); s.put("Fin_" + side, tuple(o * .97 + a * 5.4), "Kestrel")

def legs():
    """Drawn out: each foot stands 3 m from the middle and 7.7 m below the middle of mass."""
    for side in SIDES:
        h = Vector((1.02, -5.62)); foot = (3.0 - h.x, -7.7 - h.y); p = Plan(); d = Vector((foot[0], foot[1], 0)).normalized(); e = Vector((d.y, -d.x, 0)); e = e if e.x > 0 else -e
        for z in (1, -1): p.bar((0, 0, z * .17), (foot[0] - d.x * .12, foot[1] - d.y * .12, z * .045), .07, .13, "Carbon", .05, .08)
        for q in (.22, .42, .62): w = .17 + (.045 - .17) * q; c = Vector((foot[0], foot[1], 0)) * q; p.bar((c.x, c.y, -w), (c.x + .001, c.y, w), .05, .05, "Alloy") if False else p.loft([[tuple(c + d * a * .03 + e * b * .03 + Vector((0, 0, z))) for a, b in ((1, 1), (-1, 1), (-1, -1), (1, -1))] for z in (-w, w)], "Alloy")
        m = Vector((foot[0], foot[1], 0)); p.loft([[tuple(m * q + e * -.075 + Vector((0, 0, w * k))) for k in (-1, 1)] + [tuple(m * q + e * -.10 + Vector((0, 0, w * k))) for k in (1, -1)] for q, w in ((.06, .19), (.80, .085))], "Shell")
        p.loft([[tuple(m * q + e * -.077 + Vector((0, 0, w * k))) for k in (-1, 1)] + [tuple(m * q + e * -.103 + Vector((0, 0, w * k))) for k in (1, -1)] for q, w in ((.72, .100), (.80, .090))], "Amber")
        s = Shape(); turned(s, side, p.f); o, a, c = frame(side); at = o * foot[0] + a * foot[1]
        s.lathe([(0, 0), (0, .20), (.05, .22), (.09, .12), (.16, .06), (.16, 0)], "Alloy", 28, tuple(at), AHEAD); s.lathe([(-.17, .07), (.17, .07)], "Alloy", 16, (0, 0, 0), tuple(c)); s.put("Leg_" + side, tuple(o * h.x + a * h.y), "Kestrel")

def ring(s, at, r0, r1, z, m, n=96):
    for i in range(n): f = lambda r, k: (at[0] + r * math.sin(TAU * k / n), at[1] + r * math.cos(TAU * k / n), z); s.face([f(r0, i), f(r1, i), f(r1, i + 1), f(r0, i + 1)][:: -1], m) if r0 else s.face([f(0, i), f(r1, i), f(r1, i + 1)][::-1], m)
def pad(s, at, r, lamp):
    s.lathe([(-.5, r + 1.2), (0, r)], "Concrete", 96, (at[0], at[1], 0)); ring(s, at, 0, r, 0, "Pad_top"); ring(s, at, r - .9, r - .5, .015, "Pad_paint"); ring(s, at, 0, 4.4, .008, "Soot")
    for k in range(lamp): t = TAU * (k + .5) / lamp; x, y = at[0] + (r + 2) * math.sin(t), at[1] + (r + 2) * math.cos(t); s.box((x - .12, y - .12, -.4), (x + .12, y + .12, .28), "Lamp")
def site():
    s = Shape(); places.land(s, -.4, 2600); go, down = (0, 0), (380, 140)
    pad(s, go, 11, 8); pad(s, down, 19, 20)
    flat = lambda x0, y0, x1, y1, z, m: s.face([(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], m)
    ring(s, down, 8.0, 8.6, .02, "Amber"); ring(s, down, 13.0, 13.3, .02, "Pad_paint")
    for a, b in ((-1, 0), (1, 0), (0, -1), (0, 1)): x0, x1 = sorted((a * 6.4, a * 10.4)) if a else (-.3, .3); y0, y1 = sorted((b * 6.4, b * 10.4)) if b else (-.3, .3); flat(down[0] + x0, down[1] + y0, down[0] + x1, down[1] + y1, .025, "Pad_paint")
    flat(-60, -4, -12, 4, -.2, "Asphalt"); flat(-68, -150, -60, 260, -.2, "Asphalt"); flat(-60, 196, 384, 204, -.2, "Asphalt"); flat(376, 160, 384, 196, -.2, "Asphalt")
    s.lattice(-9.5, 9.5, -.4, 19, 1.7, 1.2, 9, .11, "Mast_steel"); s.box((-10.3, 8.7, 19), (-8.7, 10.3, 19.15), "Mast_steel"); s.beam((-9.5, 9.5, 19), (-9.5, 9.5, 25), .09, "Mast_steel")   # the mast with the lines
    s.beam((-8.9, 8.9, 12.6), (-3.4, 3.4, 12.6), .22, "Amber"); s.beam((-8.9, 8.9, 11.6), (-3.4, 3.4, 12.5), .10, "Mast_steel")
    for x, y in ((40, -34), (-34, 40)): s.lattice(x, y, -.4, 32, 2.2, .8, 12, .12, "Mast_steel"); s.beam((x, y, 32), (x, y, 38), .06, "Alloy")
    for k in range(3): x = -112; y = -40 + k * 15; s.lathe([(-6, 0), (-5.6, 1.6), (-4.8, 2.3), (4.8, 2.3), (5.6, 1.6), (6, 0)], "White_paint", 32, (x, y, 2.9), (1, 0, 0)); [s.box((x + e - .25, y - 2, -.4), (x + e + .25, y + 2, 1.6), "Concrete") for e in (-3, 3)]   # propellant tanks
    flat(-124, -52, -98, 4, -.25, "Concrete"); s.box((-130, 120, -.4), (-86, 152, 13), "Grey_wall"); s.box((-86.2, 126, -.4), (-85.8, 146, 10.5), "White_paint"); s.box((-130.2, 120, 11.8), (-85.8, 152.2, 13.1), "Amber")
    s.box((-108, 190, -.4), (-88, 202, 4.5), "White_paint"); s.box((-87.9, 191, 2), (-87.8, 201, 3.6), "Glass"); s.lathe([(0, .5), (3.5, .4), (3.5, 0)], "Mast_steel", 16, (-98, 196, 4.5)); s.lathe([(0, .3), (.4, 1.6), (1.1, 2.5)], "White_paint", 32, (-98, 196, 8.6), (.8, 0, .6)); s.lathe([(1.1, 2.5), (.45, 1.6), (.05, 0)], "Mast_steel", 32, (-98, 196, 8.6), (.8, 0, .6))   # the control room and its dish
    s.put("Site")

if __name__ == "__main__":
    out, *_ = sys.argv[sys.argv.index("--") + 1:]; bpy.ops.wm.read_factory_settings(use_empty=True)
    root = Shape(); root.beam((0, 0, 0), (0, .01, 0), .001, "Seam"); root.put("Kestrel"); body(); nozzle(); fins(); legs(); site()
    print("faces", sum(len(o.data.polygons) for o in bpy.data.objects), "parts", len(bpy.data.objects))
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_yup=True, export_extras=True)
