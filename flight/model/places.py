"""The places of the demo mission: `blender -b --factory-startup -P places.py -- <out.glb> [Pad Runway Satellite Station]`.

rocket.py calls `build` for the places its flight reaches; run alone, this writes the ones named (all by
default) to a file of their own. Every place is a node with +x left (west), +y up and +z ahead (north), m.

Pad:       a flat table over a flame trench, a tower with three arms, four lightning masts, tanks and an
           assembly building on a sandy cape. Its origin is the middle of the rocket's engine exits.
Runway:    4,572 x 91 m with its markings, shoulders and lights. Its origin is the middle of the runway.
Satellite: a small Earth-observation satellite of 1.1 m, its two arrays on nodes Panel_L and Panel_R.
Station:   a docking port at the end of a station module. Its origin is the middle of the docking ring,
           which faces ahead.
They are simplified, and copy no real place: the sizes of the runway and of the 0.8 m docking passage are
real ones, the rest is estimated.
"""
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
import bpy, bmesh, math, random, sys
from mathutils import Vector
TAU = 2 * math.pi
PAINTS = {  # colour, roughness, metal, finish
    "Cape": ((.20, .22, .10), .95, 0, "ground"), "Sand": ((.52, .44, .31), .95, 0, "ground"), "Concrete": ((.46, .45, .42), .85, 0, "paved"), "Deck": ((.27, .26, .25), .8, 0, "paved"), "Asphalt": ((.103, .10, .10), .9, 0, "paved"),
    "Scorched": ((.10, .09, .085), .95, 0, "paved"), "Mast_steel": ((.42, .43, .45), .5, .4, None), "Dark_steel": ((.07, .075, .08), .55, .4, None), "White_paint": ((.78, .78, .76), .5, 0, None),
    "Grey_wall": ((.34, .37, .41), .7, 0, None), "Red_paint": ((.48, .03, .05), .5, 0, None), "Lamp": ((.95, .85, .6), .4, 0, None), "Foil": ((.80, .50, .16), .5, .6, None),
    "Cells": ((.012, .02, .075), .22, .3, None), "Radiator": ((.85, .86, .88), .3, .2, None), "Glass": ((.01, .012, .02), .08, 0, None), "Cloth": ((.72, .72, .70), .85, 0, "sheet"), "Ring_metal": ((.55, .56, .58), .32, 1, None),
}

class Shape:
    """A mesh given in (east, north, up), or for things in space (right, ahead, up)."""
    def __init__(s, turn=0): s.v, s.f, s.m, s.names, s.smooth, s.turn = [], [], [], [], [], math.radians(turn)
    def paint(s, name):
        if name not in s.names: s.names.append(name)
        return s.names.index(name)
    def face(s, points, m, smooth=False):
        c, d = math.cos(s.turn), math.sin(s.turn); base = len(s.v)              # `turn` is a heading: clockwise from north
        s.v += [(-(x * c + y * d), -(y * c - x * d), z) for x, y, z in points]
        s.f.append(list(range(base, base + len(points)))); s.m.append(s.paint(m)); s.smooth.append(smooth)
    def box(s, a, b, m, top=1.):
        """A box from corner to corner; `top` scales its upper face about the middle."""
        (x0, y0, z0), (x1, y1, z1) = a, b; cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
        lo = [(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0)]; hi = [(cx + (x - cx) * top, cy + (y - cy) * top, z1) for x, y, _ in lo]
        s.face(lo[::-1], m); s.face(hi, m)
        for i in range(4): j = (i + 1) % 4; s.face([lo[i], lo[j], hi[j], hi[i]], m)
    def beam(s, a, b, w, m):
        """A square beam from `a` to `b`, open at its ends."""
        a, b = Vector(a), Vector(b); d = (b - a).normalized(); u = d.cross(Vector((0, 0, 1)) if abs(d.z) < .9 else Vector((1, 0, 0))).normalized() * w / 2; v = d.cross(u)
        c = [u + v, v - u, -u - v, u - v]
        for i in range(4): j = (i + 1) % 4; s.face([tuple(a + c[i]), tuple(a + c[j]), tuple(b + c[j]), tuple(b + c[i])], m)
    def lathe(s, prof, m, n=32, at=(0, 0, 0), axis=(0, 0, 1), smooth=True):
        """Turns (along, radius) points round the line from `at` along `axis`."""
        o, d = Vector(at), Vector(axis).normalized(); a = d.orthogonal().normalized(); b = d.cross(a)
        ring = lambda q, i: tuple(o + d * q[0] + a * (q[1] * math.cos(TAU * i / n)) + b * (q[1] * math.sin(TAU * i / n)))
        for p, q in zip(prof, prof[1:]):
            for i in range(n):
                quad = [ring(p, i), ring(p, i + 1), ring(q, i + 1), ring(q, i)]
                if p[1] < 1e-6: quad = [quad[0], quad[2], quad[3]]
                elif q[1] < 1e-6: quad = quad[:3]
                s.face(quad, m, smooth)
    def ball(s, c, r, m, n=24): s.lathe([(-r * math.cos(math.pi * i / 12), r * math.sin(math.pi * i / 12) if 0 < i < 12 else 0) for i in range(13)], m, n, c)
    def lattice(s, x, y, z0, z1, wide, narrow, bays, leg, m):
        """A square tower: four legs, a frame and crossed braces in every bay."""
        at = lambda k, i: (x + [-1, 1, 1, -1][i % 4] * (wide + (narrow - wide) * k / bays) / 2, y + [-1, -1, 1, 1][i % 4] * (wide + (narrow - wide) * k / bays) / 2, z0 + (z1 - z0) * k / bays)
        for k in range(bays):
            for i in range(4):
                s.beam(at(k, i), at(k + 1, i), leg, m); s.beam(at(k + 1, i), at(k + 1, i + 1), leg * .7, m)
                s.beam(at(k, i), at(k + 1, i + 1), leg * .5, m); s.beam(at(k, i + 1), at(k + 1, i), leg * .5, m)
    def put(s, name, at=(0, 0, 0), parent=None):
        """Makes the node `name`; `at` is in the parent's metres (east, north, up)."""
        me = bpy.data.meshes.new(name); me.from_pydata(s.v, [], s.f)
        for n in s.names: me.materials.append(paint(n))
        for p, m, sm in zip(me.polygons, s.m, s.smooth): p.material_index = m; p.use_smooth = sm
        bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4); bmesh.ops.triangulate(bm, faces=bm.faces)
        for e in bm.edges: e.smooth = len(e.link_faces) == 2 and e.calc_face_angle(0) < math.radians(35)
        bm.to_mesh(me); bm.free(); o = bpy.data.objects.new(name, me); bpy.context.collection.objects.link(o)
        c, d = math.cos(s.turn), math.sin(s.turn); x, y, z = at; o.location = (-(x * c + y * d), -(y * c - x * d), z)
        if parent: o.parent = bpy.data.objects[parent]
        return o

def paint(name):
    if name in bpy.data.materials: return bpy.data.materials[name]
    colour, rough, metal, finish = PAINTS[name]; m = bpy.data.materials.new(name); m.use_nodes = True; p = m.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*colour, 1); p.inputs["Roughness"].default_value = rough; p.inputs["Metallic"].default_value = metal
    if finish: m["finish"] = finish
    return m

def land(s, height, size):
    """Flat ground: a disc whose edge the view fades into the Earth around it."""
    n = 128
    ring = lambda i, share, h: (math.sin(TAU * i / n) * size * share, math.cos(TAU * i / n) * size * share, h)
    steps = [(0, height), (.12, height), (.4, height), (1, height), (1, height - 3)]
    for j, (p, q) in enumerate(zip(steps, steps[1:])):
        for i in range(n):
            quad = [ring(i, *p), ring(i, *q), ring(i + 1, *q), ring(i + 1, *p)]
            s.face(quad[:3] if j == 0 else quad, "Cape")

def pad():
    # Built towards the north-east, where the tower stands: x is then south-east and y north-east. The
    # trench runs along y, and the rocket's engines stand along x.
    s = Shape(45); G, D = -16, -.9                                  # the ground, and the table's top
    land(s, G, 2600)
    for side in (1, -1):                                            # the mound, in two halves beside the trench
        a, b, c = side * 7, side * 46, side * 78; f = lambda *p: s.face(list(p) if side > 0 else list(p)[::-1], "Concrete")
        f((a, -50, -9), (b, -50, -9), (b, 50, -9), (a, 50, -9)); f((a, -50, G), (a, -50, -9), (a, 50, -9), (a, 50, G))
        f((b, -50, -9), (c, -72, G), (c, 72, G), (b, 50, -9)); f((a, -50, G), (c, -72, G), (b, -50, -9), (a, -50, -9)); f((a, 50, -9), (b, 50, -9), (c, 72, G), (a, 50, G))
        s.box((min(a, side * 11), -14, -9), (max(a, side * 11), 14, D - 3.2), "Concrete")
        for y in range(-48, 49, 8): s.beam((side * 7.3, y, -9), (side * 7.3, y, -7.8), .1, "Mast_steel")
        s.beam((side * 7.3, -48, -7.8), (side * 7.3, -15, -7.8), .08, "Mast_steel"); s.beam((side * 7.3, 15, -7.8), (side * 7.3, 48, -7.8), .08, "Mast_steel")
    s.face([(-7, -110, G + .1), (7, -110, G + .1), (7, 110, G + .1), (-7, 110, G + .1)], "Scorched")
    for y in (1, -1): p = [(-7, 0, -9.5), (7, 0, -9.5), (7, y * 11, G + .1), (-7, y * 11, G + .1)]; s.face(p if y < 0 else p[::-1], "Scorched")
    # The table: a deck with a round opening on deep girders.
    n, R, W, N = 48, 5.4, 10.5, 15.5
    def edge(i): t = TAU * i / n; x, y = math.cos(t), math.sin(t); k = 1 / max(abs(x) / W, abs(y) / N); return x * k, y * k
    for i in range(n):
        c0, c1 = [(R * math.cos(TAU * j / n), R * math.sin(TAU * j / n)) for j in (i, i + 1)]; e0, e1 = edge(i), edge(i + 1)
        s.face([(*c0, D), (*e0, D), (*e1, D), (*c1, D)], "Deck"); s.face([(*c1, D - 3.2), (*e1, D - 3.2), (*e0, D - 3.2), (*c0, D - 3.2)], "Dark_steel")
        s.face([(*c1, D), (*c1, D - 3.2), (*c0, D - 3.2), (*c0, D)], "Scorched"); s.face([(*e0, D), (*e0, D - 3.2), (*e1, D - 3.2), (*e1, D)], "Dark_steel")
    for y in (-13, 13):
        s.beam((-W - .1, y, D - 1.6), (W + .1, y, D - 1.6), .5, "Mast_steel")
    for t in (62, 118, 242, 298):                                   # the posts the core stands on, clear of the solid boosters
        x, y = math.cos(math.radians(t)), math.sin(math.radians(t)); s.beam((x * 5.6, y * 5.6, D), (x * 2.75, y * 2.75, 1.0), .55, "Dark_steel"); s.box((x * 5.6 - .6, y * 5.6 - .6, D), (x * 5.6 + .6, y * 5.6 + .6, D + .5), "Dark_steel")
    # The tower and its arms.
    Y = 12.2; s.lattice(0, Y, D, 62, 5, 5, 12, .42, "Mast_steel"); s.box((-1.3, Y - 1.3, D), (1.3, Y + 1.3, 60), "Grey_wall")
    for z in range(4, 62, 5): z = D + (62 - D) * ((z - 4) // 5 + 1) / 12; s.box((-2.7, Y - 2.7, z - .12), (2.7, Y + 2.7, z), "Dark_steel")
    s.beam((0, Y, 62), (0, Y, 71), .3, "Red_paint")
    s.put("Pad")
    for k, (z, reach) in enumerate(((20, 6.3), (39, 6.3), (50.5, 6.3))):   # hinged at the tower's corner, they swing towards the south-east
        a = Shape(45); L = reach
        for zz in (0, 1.7):
            for w in (0, 1.3): a.beam((-w, 0, zz), (-w, -L, zz), .16, "Mast_steel")
        for i in range(5):
            y0, y1 = -L * i / 5, -L * (i + 1) / 5
            for w in (0, 1.3): a.beam((-w, y0, 0), (-w, y1, 1.7), .1, "Mast_steel"); a.beam((-w, y1, 0), (-w, y1, 1.7), .1, "Mast_steel")
            a.beam((0, y1, 1.7), (-1.3, y1, 1.7), .1, "Mast_steel")
        a.box((-1.3, -L, -.06), (0, 0, 0), "Dark_steel"); a.box((-1.5, -L - .35, -.2), (.2, -L, 1.9), "White_paint")
        for w in (.35, .65, .95): a.beam((-w, 0, 2.0), (-w, -L, 1.5), .14, "Dark_steel")
        a.put(f"Arm_{k + 1}", (.65, Y - 2.6, z), "Pad")
    # Around: masts with their wires, tanks, a water tower, roads and the assembly building.
    s = Shape(45); tops = [(x, y, 104) for x, y in ((62, 62), (62, -62), (-62, -62), (-62, 62))]
    for x, y, z in tops: s.lattice(x, y, G, z - 14, 7, 1.6, 14, .34, "Mast_steel"); s.beam((x, y, z - 14), (x, y, z), .35, "White_paint"); s.box((x - 5, y - 5, G - 1), (x + 5, y + 5, G + .8), "Concrete")
    for i in range(4):
        a, b = Vector(tops[i]), Vector(tops[(i + 1) % 4]); line = [a.lerp(b, k / 12) - Vector((0, 0, 9 * 4 * (k / 12) * (1 - k / 12))) for k in range(13)]
        for p, q in zip(line, line[1:]): s.beam(p, q, .07, "Dark_steel")
    for x, y, r in ((-140, 60, 9), (-140, 20, 9), (140, -90, 10)):
        s.ball((x, y, G + r + 3), r, "White_paint", 40)
        for i in range(10): t = TAU * i / 10; s.beam((x + r * .93 * math.cos(t), y + r * .93 * math.sin(t), G), (x + r * .93 * math.cos(t), y + r * .93 * math.sin(t), G + r + 3), .4, "Mast_steel")
        s.lathe([(0, r + 6), (.15, r + 6), (.15, 0)], "Concrete", 40, (x, y, G), smooth=False)
    for i in range(6): s.lathe([(0, 0), (0, 1.6), (18, 1.6), (18, 0)], "White_paint", 20, (128 + i * 5, 40, G + 2.4), (0, 1, 0)); s.box((126.6 + i * 5, 43, G), (129.4 + i * 5, 55, G + 1), "Concrete")
    s.lattice(-95, -70, G, 26, 10, 6, 6, .5, "Mast_steel"); s.lathe([(0, 0), (.3, 6.6), (8, 7), (10.5, 0)], "White_paint", 32, (-95, -70, 26))
    road = lambda x0, y0, x1, y1, m="Asphalt", h=.12: s.box((x0, y0, G - 1), (x1, y1, G + h), m)
    road(78, -9, 620, 9, "Concrete"); road(-420, -4, -78, 4); road(-170, -400, -162, 420); road(170, -330, 178, 9)
    x, y = 640, 0; s.box((x - 60, y - 90, G - 1), (x + 90, y + 90, G + .2), "Concrete"); s.box((x, y - 22, G), (x + 46, y + 22, G + 88), "Grey_wall"); s.box((x - .4, y - 9, G), (x, y + 9, G + 80), "White_paint")
    for z in range(8, 80, 8): s.box((x - .5, y - 9, G + z), (x - .35, y + 9, G + z + .25), "Dark_steel")
    for z in (G + 84, G + 40): s.box((x - .3, y - 22.3, z), (x + 46.3, y + 22.3, z + 1.2), "Dark_steel")
    s.box((x + 46, y - 40, G), (x + 80, y + 30, G + 16), "White_paint"); s.box((x - 40, y + 45, G), (x + 30, y + 75, G + 9), "Grey_wall")
    s.box((-260, 90, G), (-215, 118, G + 8), "White_paint"); s.box((-262, -80, G), (-226, -58, G + 6), "Grey_wall")
    s.put("Grounds", parent="Pad")

def runway():
    s = Shape(); L, W = 4572 / 2, 91.4 / 2; r = Shape(); land(r, -.4, 3600)
    s.v, s.f, s.m, s.names, s.smooth = r.v, r.f, r.m, r.names, r.smooth
    flat = lambda x0, y0, x1, y1, z, m: s.face([(x0, y0, z), (x1, y0, z), (x1, y1, z), (x0, y1, z)], m)
    flat(-W - 15, -L - 305, W + 15, L + 305, -.15, "Asphalt"); flat(-W, -L, W, L, 0, "Concrete")
    for x in range(-3, 4): 
        if x: flat(x * W / 4 - .12, -L, x * W / 4 + .12, L, .02, "Asphalt")
    for y in range(-2250, 2251, 150): flat(-W, y - .12, W, y + .12, .02, "Asphalt")
    for y in range(-2130, 2131, 61): flat(-.45, y - 18, .45, y + 18, .05, "White_paint")
    for e in (1, -1):
        flat(e * W - .5 - e * 1, -L, e * W + .5 - e * 1, L, .05, "White_paint")
        for k in range(8):
            for side in (1, -1): x = side * (4 + k * 4.6); y = e * (L - 30); flat(x - 1, min(y, y - e * 46), x + 1, max(y, y - e * 46), .05, "White_paint")
        for side in (1, -1):
            x = side * 14; y = e * (L - 330); flat(x - 5, min(y, y - e * 46), x + 5, max(y, y - e * 46), .05, "White_paint")
            for back in (152, 457, 610): flat(side * 14 - 3, e * (L - back) - 12, side * 14 + 3, e * (L - back) + 12, .05, "White_paint")
            for k in range(4): s.box((side * (W + 22 + k * 9) - .8, e * (L - 400) - .5, -.4), (side * (W + 22 + k * 9) + .8, e * (L - 400) + .5, .7), "Red_paint" if k > 1 else "Lamp")
        for y in range(1, 6): s.box((-14, e * (L + y * 50) - .3, -.2), (14, e * (L + y * 50) + .3, .35), "Lamp")
    for y in range(-2280, 2281, 60):
        for x in (-W - 3, W + 3): s.box((x - .2, y - .2, -.2), (x + .2, y + .2, .45), "Lamp")
    s.box((W + 15, 300, -1), (W + 190, 320, -.1), "Asphalt"); s.box((W + 190, 180, -1), (W + 420, 440, -.1), "Concrete")
    s.box((W + 300, 250, -.4), (W + 380, 330, 24), "Grey_wall"); s.box((W + 299.6, 262, -.4), (W + 300, 318, 19), "White_paint"); s.box((W + 230, 400, -.4), (W + 240, 410, 26), "White_paint"); s.box((W + 227, 397, 26), (W + 243, 413, 31), "Glass"); s.box((W + 226, 396, 31), (W + 244, 414, 32), "White_paint")
    s.put("Runway")

def satellite():
    s = Shape(); a = .55                                            # the body, looking down
    s.box((-a, -a, -.7), (a, a, .7), "Foil")
    for x in (-a, a): s.box((x - .02, -.42, -.55), (x + .02, .42, .55), "Radiator")
    s.lathe([(0, .3), (.5, .3), (.5, .26), (.06, .24), (.05, 0)], "Dark_steel", 40, (0, 0, -.7), (0, 0, -1)); s.lathe([(0, 0), (.02, .24)], "Glass", 40, (0, 0, -.82), (0, 0, -1))
    s.lathe([(0, .47), (.08, .47), (.08, .42), (0, .42)], "Ring_metal", 48, (0, 0, .7))                 # the ring it was carried by
    s.lathe([(0, .02), (.05, .12), (.12, .22), (.14, .25)], "White_paint", 32, (.3, .55, -.35), (0, 1, 0)); s.beam((-.35, .55, .3), (-.35, .85, .3), .03, "Dark_steel")
    for x in (-.45, .45): s.lathe([(0, .02), (.1, .045)], "Dark_steel", 16, (x, -.55, .5), (0, -1, 0))
    for x, z in ((-.2, .2), (.2, .2)): s.box((x - .07, .55, z - .1), (x + .07, .68, z + .1), "Dark_steel")
    s.put("Satellite")
    for name, side in (("Panel_L", -1), ("Panel_R", 1)):            # they turn about the line through their hinges
        p = Shape(); p.beam((0, 0, 0), (side * .4, 0, 0), .04, "Ring_metal")
        for k in range(3):
            x0, x1 = side * (.42 + k * .82), side * (1.2 + k * .82); lo, hi = min(x0, x1), max(x0, x1); p.box((lo, -.5, -.012), (hi, .5, .012), "White_paint"); p.box((lo + .02, -.48, .012), (hi - .02, .48, .016), "Cells")
            for i in range(1, 6): p.box((lo + (hi - lo) * i / 6 - .004, -.48, .016), (lo + (hi - lo) * i / 6 + .004, .48, .018), "Radiator")
        p.put(name, (side * .55, 0, 0), "Satellite")

def station():
    s = Shape(); Y = (0, 1, 0)                                      # the ring faces ahead; the station lies behind it
    s.lathe([(-.32, .62), (-.06, .60), (-.04, .52), (0, .52), (0, .40), (-.5, .40)], "Ring_metal", 64, (0, 0, 0), Y); s.lathe([(-.5, .40), (-.5, 0)], "White_paint", 48, (0, 0, 0), Y)
    s.lathe([(-.33, .80), (-.10, .80), (-.10, .62)], "Ring_metal", 64, (0, 0, 0), Y)
    for k in range(3):                                              # the guide petals, pointing in, and the laser targets between them
        t = TAU * k / 3 + math.pi / 2; f = lambda r, d, y: (r * math.cos(t + d), y, r * math.sin(t + d)); q = [f(.52, -.32, 0), f(.52, .32, 0), f(.44, .16, .16), f(.44, -.16, .16)]; s.face(q, "Ring_metal"); s.face(q[::-1], "Ring_metal")
        c = f(.72, TAU / 6, -.1); s.box((c[0] - .05, -.1, c[2] - .05), (c[0] + .05, .0, c[2] + .05), "Radiator")
    s.box((-.012, -.49, -.2), (.012, -.485, .2), "Dark_steel"); s.box((-.2, -.49, -.012), (.2, -.485, .012), "Dark_steel")
    s.lathe([(-1.7, 1.15), (-1.2, 1.1), (-.45, .86), (-.33, .80)], "White_paint", 64, (0, 0, 0), Y)
    s.lathe([(-9.2, 1.2), (-8.6, 2.2), (-2.3, 2.2), (-1.7, 1.15)], "Cloth", 64, (0, 0, 0), Y); s.lathe([(-9.2, 1.2), (-9.8, 1.2), (-9.8, 0)], "White_paint", 48, (0, 0, 0), Y)
    for y in (-8.5, -6.4, -4.4, -2.4): s.lathe([(y - .05, 2.2), (y - .05, 2.26), (y + .05, 2.26), (y + .05, 2.2)], "Ring_metal", 64, (0, 0, 0), Y, False)
    for k in range(12):                                             # handrails along the module
        t = TAU * (k + .5) / 12; c, d = math.cos(t), math.sin(t); s.beam((c * 2.36, -7.9, d * 2.36), (c * 2.36, -6.9, d * 2.36), .035, "Lamp"); s.beam((c * 2.36, -4.0, d * 2.36), (c * 2.36, -2.8, d * 2.36), .035, "Lamp")
    s.lathe([(-22, 0), (-22, 1.4), (-21, 2.15), (-11, 2.15), (-9.8, 1.2)], "Cloth", 64, (0, 0, 0), Y)
    for y in (-20.5, -16, -11.5): s.lathe([(y - .06, 2.15), (y - .06, 2.22), (y + .06, 2.22), (y + .06, 2.15)], "Ring_metal", 64, (0, 0, 0), Y, False)
    for y0 in (-30, -14): s.beam((0, -16, 2.1), (0, -16, 5), .5, "Mast_steel")
    for i in range(-14, 14):                                        # the truss across, with its arrays and radiators
        x0, x1 = i * 2.4, (i + 1) * 2.4
        for y, z in ((-17, 5), (-15, 5), (-16, 6.7)): s.beam((x0, y, z), (x1, y, z), .14, "Mast_steel")
        s.beam((x0, -17, 5), (x1, -15, 5), .08, "Mast_steel"); s.beam((x0, -15, 5), (x1, -16, 6.7), .08, "Mast_steel"); s.beam((x0, -16, 6.7), (x1, -17, 5), .08, "Mast_steel")
    for x in (-29, -20, 20, 29):
        for way in (1, -1):
            s.beam((x, -16, 5.8), (x, -16, 5.8 + way * 34), .22, "Mast_steel")
            for side in (-1, 1): lo = x + (side * .3 if side > 0 else -3.7); s.box((lo, -16.03, 5.8 + (way * 4 if way > 0 else -33)), (lo + 3.4, -15.97, 5.8 + (33 if way > 0 else -4)), "Cells")
    for x in (-9, 9): s.box((x - 1.7, -28, 5.3), (x + 1.7, -17.2, 5.42), "Radiator")
    s.put("Station")

def build(*names):
    for name in names: {"Pad": pad, "Runway": runway, "Satellite": satellite, "Station": station}[name]()

if __name__ == "__main__":
    out, *names = sys.argv[sys.argv.index("--") + 1:]; bpy.ops.wm.read_factory_settings(use_empty=True); build(*(names or ("Pad", "Runway", "Satellite", "Station")))
    for o in bpy.data.objects: print(o.name, len(o.data.polygons))
    bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_yup=True, export_extras=True)
