"""Magpie, a small survey rover, and the yard it drives in: `blender -b --factory-startup -P magpie.py -- <out.glb>`.

An original design; every size is an estimate. 1.1 m long, 0.8 m across, the mast 1.25 m high. Given in (right,
ahead, up), m, from the ground under its middle; the file has the nose at +z, the top at +y and the right at -x.
Parts that move, each with its origin on its axis: Steer_FL/FR, Wheel_FL/FR on them and Wheel_BL/BR, Mast (turns
about the upright), Head on it (nods) and Lidar (spins). The place Yard has its origin where the rover's metres
begin, at the dock; east is +x of its shapes and north +y.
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
    "Shell": ((.80, .81, .80), .38, 0, None), "Ink": ((.028, .031, .036), .55, .1, None), "Blue": ((.02, .16, .42), .35, .1, None), "Seam": ((.10, .11, .12), .6, .2, None), "Alloy": ((.55, .56, .58), .34, .9, None),
    "Tyre": ((.020, .020, .021), .92, 0, None), "Lens": ((.01, .015, .03), .05, 0, None), "Stop": ((.70, .03, .02), .4, 0, None), "Yellow": ((.86, .52, .03), .5, 0, None), "Beam": ((.95, .93, .85), .3, 0, None),
    "Cone": ((.88, .20, .02), .6, 0, None), "Paint": ((.76, .76, .73), .7, 0, None), "Yard_top": ((.135, .135, .14), .92, 0, "paved"), "Slab": ((.42, .41, .39), .85, 0, "paved"), "Wood": ((.45, .31, .17), .8, 0, None),
    "Box_red": ((.42, .06, .04), .55, .1, None), "Box_blue": ((.04, .17, .30), .55, .1, None), "Box_green": ((.06, .24, .16), .55, .1, None),
})
BASE, TRACK, TYRE = .66, .62, .165                                  # between the axles, between the wheels, a wheel's radius

def loft(s, rings, paint, caps=("Ink", "Ink"), smooth=False):
    """Skin over closed rings of points, given clockwise as seen from ahead, from back to front."""
    n = len(rings[0])
    for k, (a, b) in enumerate(zip(rings, rings[1:])):
        for i in range(n):
            j = (i + 1) % n; q = [a[i], a[j], b[j], b[i]]; mid = sum((Vector(p) for p in a + b), Vector()) / (2 * n)
            e = (Vector(q[1]) - Vector(q[0])).cross(Vector(q[3]) - Vector(q[0])); s.face(q if e.dot(sum((Vector(p) for p in q), Vector()) / 4 - mid) > 0 else q[::-1], paint(k, i) if callable(paint) else paint, smooth)
    for r, other, m in ((rings[0], rings[1], caps[0]), (rings[-1], rings[-2], caps[1])):
        e = (Vector(r[1]) - Vector(r[0])).cross(Vector(r[2]) - Vector(r[0])); s.face(r if e.dot(Vector(r[0]) - Vector(other[0])) > 0 else r[::-1], m)
def slab(y, w, z0, z1, c, d):
    """A section with cut corners: half width w, from z0 to z1, corners c below and d above."""
    return [(-w + c, y, z0), (w - c, y, z0), (w, y, z0 + c), (w, y, z1 - d), (w - d, y, z1), (-w + d, y, z1), (-w, y, z1 - d), (-w, y, z0 + c)]
def pipe(s, points, r, m, n=14):
    """A round tube along the points, with a ball at each bend."""
    for a, b in zip(points, points[1:]): a, b = Vector(a), Vector(b); s.lathe([(0, r), ((b - a).length, r)], m, n, tuple(a), tuple(b - a))
    for p in points: s.lathe([(-r, 0), (-r * .7, r * .71), (0, r), (r * .7, r * .71), (r, 0)], m, n, p)

def body():
    s = Shape(); S = [(-.50, .150, .235, .335, .02, .03), (-.47, .185, .205, .365, .04, .05), (-.30, .200, .190, .385, .05, .06), (.12, .200, .190, .385, .05, .06), (.33, .190, .195, .355, .05, .06), (.47, .160, .225, .305, .04, .04), (.50, .135, .240, .290, .02, .02)]
    side = lambda k, i: "Ink" if i in (0, 1, 7) else "Blue" if k in (1,) and i in (2, 6, 3, 5, 4) else "Shell"
    loft(s, [slab(*q) for q in S], side)
    for y in (-.30, .12):                                           # the joints of the shell, a hair above it
        w, z0, z1, c, d = [q for q in S if q[0] == y][0][1:]; r = [slab(y + e, w + .0015, z0 - .0015, z1 + .0015, c, d) for e in (-.003, .003)]; loft(s, r, "Seam", ("Seam", "Seam"))
    s.box((-.13, -.27, .385), (.13, .08, .392), "Ink"); s.box((-.115, -.255, .392), (.115, .065, .3935), "Cells"); [s.box((-.115, -.255 + k * .064, .3935), (.115, -.252 + k * .064, .3942), "Alloy") for k in range(1, 5)]   # solar cells on the deck
    for x in (-.165, .165):                                         # rails to carry it by
        pipe(s, [(x, -.27, .37), (x, -.27, .425), (x, .09, .425), (x, .09, .37)], .009, "Ink")
    for y, way in ((.525, 1), (-.525, -1)):                         # bumpers
        pipe(s, [(-.19, y - way * .06, .235), (-.17, y, .235), (.17, y, .235), (.19, y - way * .06, .235)], .017, "Ink"); [s.beam((x, y, .235), (x, y - way * .07, .26), .02, "Alloy") for x in (-.09, .09)]
    for x in (-.095, .095):                                         # lamps ahead and behind
        s.lathe([(0, .031), (.012, .031), (.012, .026)], "Alloy", 28, (x, .497, .268), (0, 1, 0)); s.lathe([(.010, .026), (.014, 0)], "Beam", 28, (x, .497, .268), (0, 1, 0)); s.box((x - .035, -.506, .275), (x + .035, -.498, .29), "Stop")
    s.box((-.05, .498, .252), (.05, .503, .284), "Seam"); [s.lathe([(0, .010), (.004, .010), (.004, 0)], "Lens", 16, (x, .503, .268), (0, 1, 0)) for x in (-.028, .028)]
    s.lathe([(0, .036), (.012, .036), (.012, .020)], "Yellow", 28, (.0, -.40, .371)); s.lathe([(.012, .014), (.024, .014), (.026, .026), (.038, .024), (.042, 0)], "Stop", 28, (.0, -.40, .371))     # the button that stops it
    for x, h in ((-.12, .46), (.12, .34)): s.lathe([(0, .014), (.03, .012), (.034, .005), (h, .003), (h, 0)], "Ink", 14, (x, -.43, .358))                                                           # antennas
    s.lathe([(0, .045), (.018, .045), (.03, .034), (.033, 0)], "Shell", 32, (.09, .20, .372))                                                                                                      # the satellite receiver
    for x in (-1, 1):                                               # arms, with a joint at the body and a leg to each wheel
        s.lathe([(0, .060), (.032, .060), (.040, .048), (.040, 0)], "Alloy", 32, (x * .196, -.02, .262), (x, 0, 0)); X = x * .245
        for y, z in ((BASE / 2, .30), (-BASE / 2, .30)):
            ring = lambda p, w, h: [(X + dx * w, p[0], p[1] + dz * h) for dx, dz in ((-1, -.5), (-.5, -1), (.5, -1), (1, -.5), (1, .5), (.5, 1), (-.5, 1), (-1, .5))]
            q = [ring(a, w, h) for a, w, h in (((-.02, .262), .017, .036), ((-.02 + (y + .02) * .55, .292), .015, .026), ((y, z), .015, .024))]; loft(s, q, "Ink", ("Ink", "Ink"))
            s.lathe([(-.03, .026), (.03, .026)], "Alloy", 24, (X, y, z + .002)); s.lathe([(.03, .026), (.036, .018), (.036, 0)], "Alloy", 24, (X, y, z + .002)); s.lathe([(-.03, 0), (-.03, .026)], "Alloy", 24, (X, y, z + .002))
        s.box((x * .262 - .002, -.13, .268), (x * .262 + .002, -.03, .284), "Blue")
        a = -BASE / 2; knuckle(s, (X, a, 0), x)
    s.lathe([(0, .052), (.012, .052), (.016, .036), (.05, .030), (.05, 0)], "Alloy", 36, (0, .205, .372)); s.put("Body", parent="Magpie")

def knuckle(s, at, x):
    """What holds a wheel under the end of its arm: an upright beside it, from (0, 0, 0) on the ground."""
    ax, ay, az = at; p = lambda u, v, w: (ax + u, ay + v, az + w)
    s.lathe([(0, .020), (.09, .020)], "Alloy", 20, p(0, 0, .185)); s.box(p(-.018, -.022, TYRE - .03), p(.018, .022, .215), "Ink")
    s.lathe([(0, .045), (.028, .045), (.028, 0)], "Alloy", 28, p(x * .012, 0, TYRE), (x, 0, 0))

def wheel(name, at, parent, x):
    """A wheel with a hub motor and tread, its axis across."""
    s = Shape(); w = .105; r = TYRE; A = (1, 0, 0)
    s.lathe([(-w / 2, r * .62), (-w / 2, r * .88), (-w * .36, r * .955), (w * .36, r * .955), (w / 2, r * .88), (w / 2, r * .62)], "Tyre", 56, (0, 0, 0), A)
    for k in range(22):                                             # the tread, in two rows that point ahead
        for side in (-1, 1):
            t = TAU * (k + (.5 if side > 0 else 0)) / 22; f = lambda u, d, h: (u, math.sin(t + d) * h, math.cos(t + d) * h); a, b, l, h = side * .004, side * w * .47, .075, r * .93
            lo = [f(a, -l + .07, h), f(b, -l, h), f(b, l * .35, h), f(a, l * .35 + .07, h)]; hi = [f(a, -l + .08, r), f(b * .97, -l + .01, r * .985), f(b * .97, l * .25, r * .985), f(a, l * .25 + .07, r)]
            for q in [hi] + [[lo[i], lo[(i + 1) % 4], hi[(i + 1) % 4], hi[i]] for i in range(4)]:
                e = (Vector(q[1]) - Vector(q[0])).cross(Vector(q[2]) - Vector(q[0])); m = sum((Vector(v) for v in q), Vector()) / 4; c = sum((Vector(v) for v in lo + hi), Vector()) / 8 - Vector(f(0, 0, .01)); s.face(q if e.dot(m - c) > 0 else q[::-1], "Tyre")
    for side in (-1, 1):                                            # rims, spokes and the motor
        o = side * w / 2; s.lathe([(0, r * .64), (.004, r * .64), (.004, r * .57), (-.022, r * .55)], "Alloy", 48, (o, 0, 0), (side, 0, 0)); s.lathe([(-.022, r * .56), (-.022, 0)], "Ink", 48, (o, 0, 0), (side, 0, 0))
        for k in range(6):
            t = TAU * k / 6; d = Vector((0, math.cos(t), math.sin(t))); c = Vector((side, 0, 0)).cross(d); at0 = Vector((o - side * .020, 0, 0))
            q = [tuple(at0 + d * a + c * b + Vector((side * h, 0, 0))) for a, b, h in ((r * .20, -.016, .014), (r * .20, .016, .014), (r * .585, .009, .014), (r * .585, -.009, .014))]; e = (Vector(q[1]) - Vector(q[0])).cross(Vector(q[2]) - Vector(q[0])); s.face(q if e.x * side > 0 else q[::-1], "Alloy")
            for i in range(4): j = (i + 1) % 4; z = [tuple(Vector(q[i]) - Vector((side * .014, 0, 0))), tuple(Vector(q[j]) - Vector((side * .014, 0, 0))), q[j], q[i]]; s.face(z, "Alloy"); s.face(z[::-1], "Alloy")
        s.lathe([(-.020, r * .26), (.000, r * .26), (.006, r * .20), (.006, 0)], "Blue" if side == x else "Alloy", 36, (o, 0, 0), (side, 0, 0))
    s.put(name, at, parent)

def wheels():
    for tag, x in (("L", -1), ("R", 1)):
        X = x * .245; k = Shape(); knuckle(k, (0, 0, -TYRE), x); k.put("Steer_F" + tag, (X, BASE / 2, TYRE), "Magpie")
        wheel("Wheel_F" + tag, (x * .097, 0, 0), "Steer_F" + tag, x); wheel("Wheel_B" + tag, (X + x * .097, -BASE / 2, TYRE), "Magpie", x)

def mast():
    s = Shape(); s.lathe([(0, .030), (.02, .026), (.60, .021), (.62, .034), (.65, .034), (.65, 0)], "Shell", 32); s.lathe([(.20, .0245), (.20, .0265), (.24, .0265), (.24, .0245)], "Blue", 32)
    for x in (-1, 1): s.box((x * .098 - .008, -.03, .650), (x * .098 + .008, .03, .775), "Ink")
    s.box((-.106, -.03, .645), (.106, .03, .662), "Ink"); s.put("Mast", (0, .205, .42), "Magpie")
    h = Shape(); loft(h, [[(x * k, y, z * k) for x, y, z in slab(y, .086, -.040, .040, .014, .014)] for y, k in ((-.055, .82), (-.045, 1), (.050, 1), (.062, .94))], lambda k, i: "Shell", ("Seam", "Ink"))
    for x in (-.052, .052): h.lathe([(0, .025), (.016, .025), (.016, .020)], "Alloy", 28, (x, .061, .004), (0, 1, 0)); h.lathe([(.010, .021), (.015, 0)], "Lens", 28, (x, .061, .004), (0, 1, 0))
    h.lathe([(0, .012), (.010, .012), (.010, 0)], "Lens", 20, (0, .061, .004), (0, 1, 0)); h.box((-.02, .060, -.030), (.02, .064, -.022), "Beam"); h.lathe([(-.1, .014), (.1, .014)], "Alloy", 20, (0, 0, 0), (1, 0, 0)); h.put("Head", (0, 0, .735), "Mast")
    p = Shape(); p.lathe([(0, .020), (.05, .020)], "Alloy", 20, (0, -.055, .372)); p.lathe([(.05, .050), (.062, .054), (.062, 0)], "Ink", 40, (0, -.055, .372)); p.put("Post", parent="Magpie")
    t = Shape(); t.lathe([(0, .050), (.012, .050), (.012, .046), (.046, .046), (.046, .050), (.060, .050), (.066, .042), (.066, 0)], "Ink", 40); t.box((-.022, .044, .014), (.022, .048, .044), "Lens"); t.box((-.022, -.048, .014), (.022, -.044, .044), "Lens"); t.box((-.006, -.03, .0662), (.006, .03, .0668), "Blue"); t.put("Lidar", (0, -.055, .436), "Magpie")

def cone(s, x, y):
    s.box((x - .16, y - .16, 0), (x + .16, y + .16, .025), "Cone"); s.lathe([(.025, .115), (.20, .080)], "Cone", 28, (x, y, 0)); s.lathe([(.20, .080), (.32, .056)], "Paint", 28, (x, y, 0)); s.lathe([(.32, .056), (.48, .024), (.48, 0)], "Cone", 28, (x, y, 0))
def container(s, x, y, m, z=0.):
    """A 6.1 m container that lies north to south, its corner at (x, y)."""
    w, l, h = 2.44, 6.06, 2.59; s.box((x + .05, y + .05, z + .12), (x + w - .05, y + l - .05, z + h - .05), m)
    for a, b in ((x, y), (x + w - .16, y), (x, y + l - .16), (x + w - .16, y + l - .16)): s.box((a, b, z), (a + .16, b + .16, z + h), m)
    for e in (x, x + w - .1): s.box((e, y, z), (e + .1, y + l, z + .16), m); s.box((e, y, z + h - .12), (e + .1, y + l, z + h), m)
    for e in (y, y + l - .1): s.box((x, e, z), (x + w, e + .1, z + .16), m); s.box((x, e, z + h - .12), (x + w, e + .1, z + h), m)
    for k in range(19):
        v = y + .32 + k * .30
        for e, d in ((x + .05, -.035), (x + w - .05, .035)): a, b = sorted((e, e + d)); s.box((a, v, z + .16), (b, v + .15, z + h - .12), m)
    for k in range(4): u = x + .42 + k * .52; pipe(s, [(u, y - .01, z + .2), (u, y - .01, z + h - .2)], .02, "Alloy", 10)
    s.box((x + w / 2 - .01, y - .002, z + .16), (x + w / 2 + .01, y + .06, z + h - .12), "Seam")
def pallet(s, x, y, boxes):
    for k in range(5): s.box((x, y + k * .24, .10), (x + 1.2, y + .16 + k * .24, .13), "Wood")
    for u in (0, .52, 1.06): s.box((x + u, y, 0), (x + u + .14, y + 1.12, .10), "Wood")
    for u, v, w, l, h, z, m in boxes: s.box((x + u, y + v, .13 + z), (x + u + w, y + v + l, .13 + z + h), m); s.box((x + u - .002, y + v + l / 2 - .03, .13 + z), (x + u + w + .002, y + v + l / 2 + .03, .13 + z + h + .002), "Yellow")

# The bridge the rover drives over, from west to east: x at the foot of each ramp and at its top, y at its middle, height, width.
BRIDGE = (6.0, 8.4, 10.4, 12.8, 9.0, .60, 1.7)
def yard():
    s = Shape(); places.land(s, -.06, 1500); flat = lambda x0, y0, x1, y1, z, m: s.face([(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], m)
    s.box((-9, -9, -.5), (25, 21, 0), "Yard_top"); s.box((-9.4, -9.4, -.5), (25.4, 21.4, -.03), "Slab"); flat(25, 1, 60, 7, -.02, "Yard_top"); flat(56, -200, 62, 240, -.02, "Asphalt")
    for x in range(-6, 25, 6): flat(x - .012, -9, x + .012, 21, .002, "Seam")
    for y in range(-6, 21, 6): flat(-9, y - .012, 25, y + .012, .002, "Seam")
    # The dock: a bay with a charger behind it.
    for x in (-.75, .69): flat(x, -.9, x + .06, 1.1, .004, "Paint")
    flat(-.75, -.96, .75, -.9, .004, "Paint"); s.box((-.45, -1.55, 0), (.45, -1.15, .10), "Slab"); s.box((-.36, -1.5, .10), (.36, -1.2, 1.25), "Shell"); s.box((-.36, -1.202, .95), (.36, -1.196, 1.05), "Blue"); s.box((-.24, -1.197, .60), (.24, -1.192, .86), "Lens"); s.box((-.09, -1.2, .19), (.09, -.92, .31), "Ink"); s.lathe([(0, .05), (.09, .05), (.10, 0)], "Beam", 24, (0, -1.35, 1.25))
    # Its way round is painted at the corners, and the cones stand where it weaves.
    for k in range(4): cone(s, 4.5 + k * 3.0, 0.0)
    x0, x1, x2, x3, y, h, w = BRIDGE; a, b = y - w / 2, y + w / 2
    for v in (a, b):                                                # the bridge: a girder at each side, planks between
        out = -1 if v == a else 1; q = lambda o: [(x0, v + o, 0), (x3, v + o, 0), (x2, v + o, h), (x1, v + o, h)]; g = q(out * .06); f = q(0)
        s.face(g if out < 0 else g[::-1], "Yellow"); s.face(f if out > 0 else f[::-1], "Yellow"); s.face([(x0, v, .0), (x0, v + out * .06, .0), (x1, v + out * .06, h + .07), (x1, v, h + .07)][:: -out], "Yellow"); s.face([(x1, v, h + .07), (x1, v + out * .06, h + .07), (x2, v + out * .06, h + .07), (x2, v, h + .07)][:: -out], "Yellow"); s.face([(x2, v, h + .07), (x2, v + out * .06, h + .07), (x3, v + out * .06, 0), (x3, v, 0)][:: -out], "Yellow")
        for u0, u1, z0, z1 in ((x0, x1, 0, h + .07), (x1, x2, h + .07, h + .07), (x2, x3, h + .07, 0)):
            r = [(u0, v + out * .06, z0 - .07 if z0 else 0), (u1, v + out * .06, z1 - .07 if z1 else 0), (u1, v + out * .06, z1), (u0, v + out * .06, z0)]; s.face(r if out < 0 else r[::-1], "Yellow"); r = [(p[0], v, p[2]) for p in r]; s.face(r if out > 0 else r[::-1], "Yellow")
        for u in (x1, (x1 + x2) / 2, x2): pipe(s, [(u, v + out * .03, h), (u, v + out * .03, h + .75)], .02, "Alloy", 12)
        pipe(s, [(x1, v + out * .03, h + .75), (x2, v + out * .03, h + .75)], .02, "Alloy", 12)
    for u0, u1, z0, z1 in ((x0, x1, 0, h), (x1, x2, h, h), (x2, x3, h, 0)):
        n = 12
        for k in range(n):
            t0, t1 = k / n, (k + .93) / n; p, r = u0 + (u1 - u0) * t0, u0 + (u1 - u0) * t1; e, g = z0 + (z1 - z0) * t0, z0 + (z1 - z0) * t1; s.face([(p, a, e), (r, a, g), (r, b, g), (p, b, e)], "Wood"); s.face([(p, b, e - .03), (r, b, g - .03), (r, a, g - .03), (p, a, e - .03)], "Wood")
    container(s, -7.6, 11.5, "Box_blue"); container(s, -4.6, 11.7, "Box_red"); container(s, -6.2, 11.6, "Box_green", 2.59); container(s, 20.6, 9.0, "Box_red"); container(s, 20.7, -6.8, "Box_blue")
    pallet(s, 15.6, 13.6, ((.05, .05, .55, .5, .45, 0, "Wood"), (.62, .05, .5, .5, .6, 0, "Wood"), (.1, .58, .9, .5, .4, 0, "Ink"))); pallet(s, 17.4, 14.2, ((.1, .1, 1., .9, .7, 0, "Wood"), (.25, .2, .6, .6, .4, .7, "Shell"))); pallet(s, -7.2, -5.8, ((.05, .05, 1.1, 1., .8, 0, "Ink"),)); pallet(s, -7.1, -4.0, ((.1, .1, .5, .9, .5, 0, "Wood"), (.65, .1, .45, .9, .7, 0, "Wood")))
    # The hall behind it, open to the yard, with its lamps and a fence round the rest.
    s.box((-9, 23, -.1), (27, 40, 6.4), "Grey_wall"); s.box((-9.2, 22.8, 6.4), (27.2, 40.2, 6.9), "Shell"); s.box((-9.02, 22.96, 0), (27.02, 23, .9), "Ink")
    for k in range(3): x = -5 + k * 10.4; s.box((x, 22.92, 0), (x + 5.4, 22.99, 4.6), "Shell"); [s.box((x, 22.90, .55 + q * .57), (x + 5.4, 22.93, .58 + q * .57), "Seam") for q in range(7)]; s.box((x + 2.3, 22.6, 5.2), (x + 3.1, 22.95, 5.4), "Beam"); s.box((x - .12, 22.88, 0), (x, 22.99, 4.72), "Yellow"); s.box((x + 5.4, 22.88, 0), (x + 5.52, 22.99, 4.72), "Yellow")
    for k in range(18):
        x = -10 + k * 2.12; pipe(s, [(x, -10.2, -.1), (x, -10.2, 1.9)], .03, "Alloy", 10)
        if k < 17: [s.beam((x, -10.2, z), (x + 2.12, -10.2, z), .02, "Alloy") for z in (.1, .55, 1.0, 1.45, 1.88)]; [s.beam((x + q * .212, -10.2, .1), (x + q * .212, -10.2, 1.88), .010, "Alloy") for q in range(1, 10)]
    for x, y in ((-9.8, 6), (25.8, -9.8)): s.lathe([(-.1, .16), (.4, .16), (.45, .07), (7.5, .045)], "Alloy", 20, (x, y, 0)); s.beam((x, y, 7.4), (x + (1.2 if x < 0 else -1.2), y + .3, 7.6), .08, "Alloy"); q = x + (1.2 if x < 0 else -1.2); s.box((q - .3, y + .1, 7.52), (q + .3, y + .5, 7.62), "Ink"); s.box((q - .26, y + .14, 7.50), (q + .26, y + .46, 7.52), "Beam")
    s.put("Yard")

if __name__ == "__main__":
    out, *_ = sys.argv[sys.argv.index("--") + 1:]; bpy.ops.wm.read_factory_settings(use_empty=True)
    root = Shape(); root.beam((0, 0, .3), (0, .01, .3), .001, "Seam"); root.put("Magpie"); body(); wheels(); mast(); yard()
    print("faces", sum(len(o.data.polygons) for o in bpy.data.objects), "parts", len(bpy.data.objects))
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_yup=True, export_extras=True)
