"""Gives the launch stack a detailed rocket: `blender -b --factory-startup -P rocket.py -- <launch-stack.glb> <livery folder> <out.glb>`.

The spaceplane, the node names, places and sizes are those of the source model; only the meshes of the
booster, the upper stage, the fairing and the solid boosters are replaced, and the module gets engines. The four engine bells become
nodes of their own, Main_1, Main_2, Upper_1 and Upper_2, that turn about their swivel points: +X for pitch
and -Y for yaw. Shapes of small parts are estimates.
"""
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
import bpy, math, sys, os
from mathutils import Vector
SRC, ART, OUT = sys.argv[sys.argv.index("--") + 1:]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.import_scene.gltf(filepath=SRC)
R0, TAU = 2.7, 2 * math.pi

def material(name, color=(1, 1, 1), rough=.5, metal=0., glow=None, art=False):
    m = bpy.data.materials.new(name); m.use_nodes = True; t = m.node_tree; p = t.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*color, 1); p.inputs["Roughness"].default_value = rough; p.inputs["Metallic"].default_value = metal
    if glow: p.inputs["Emission Color"].default_value = (*glow, 1); p.inputs["Emission Strength"].default_value = 1
    if art:
        c = t.nodes.new("ShaderNodeTexImage"); c.image = bpy.data.images.load(os.path.join(ART, "livery-color.png")); t.links.new(c.outputs[0], p.inputs["Base Color"])
        o = t.nodes.new("ShaderNodeTexImage"); o.image = bpy.data.images.load(os.path.join(ART, "livery-orm.png")); o.image.colorspace_settings.name = "Non-Color"
        s = t.nodes.new("ShaderNodeSeparateColor"); t.links.new(o.outputs[0], s.inputs[0]); t.links.new(s.outputs[1], p.inputs["Roughness"]); t.links.new(s.outputs[2], p.inputs["Metallic"])
    return m
MATS = [material("Livery", art=True), material("Bell", (.20, .185, .17), .34, 1.), material("Bell_inside", (.035, .03, .028), .6, .6), material("Steel", (.55, .55, .56), .3, 1.),
        material("Dark_structure", (.045, .047, .05), .7, .2), material("Gold_foil", (.85, .55, .2), .28, 1.), material("Raceway", (.62, .63, .64), .45, .5), material("White_part", (.8, .8, .78), .5),
        material("Copper", (.72, .38, .22), .3, 1.)]
MATS[0]["finish"] = "sheet"                                     # how the 3D view draws the surface, beyond its pictures
for name, finish in (("TPS_body", "tiles"), ("TPS_black", "black-tiles")): bpy.data.materials[name]["finish"] = finish
LIVERY, BELL, INSIDE, STEEL, DARK, GOLD, RACE, WHITE, COPPER = range(len(MATS))

class Part:
    """A mesh in the vehicle's frame: (x, up the vehicle, z)."""
    def __init__(s): s.v, s.f, s.m, s.uv, s.smooth = [], [], [], [], []
    def face(s, ids, m, uv=None, smooth=True): s.f.append(ids); s.m.append(m); s.uv.append(uv or [(0, 0)] * len(ids)); s.smooth.append(smooth)
    def lathe(s, prof, m, n=96, at=(0, 0), arc=(0, TAU), skin=None, smooth=True, axis=None):
        """Turns (up, radius) points round the vehicle's axis at `at`, or round the line `axis` (base, direction)."""
        full = abs(arc[1] - arc[0] - TAU) < 1e-6; k = n if full else n + 1; base = len(s.v)
        if axis:
            o, d = Vector(axis[0]), Vector(axis[1]).normalized(); a = d.orthogonal().normalized(); b = d.cross(a)
        for up, r in prof:
            for i in range(k):
                t = arc[0] + (arc[1] - arc[0]) * i / n
                if axis: s.v.append(tuple(o + d * up + a * (r * math.cos(t)) + b * (r * math.sin(t))))
                else: s.v.append((at[0] + r * math.cos(t), up, at[1] + r * math.sin(t)))
        for j in range(len(prof) - 1):
            for i in range(n):
                q = (i + 1) % k; ids = [base + j * k + i, base + j * k + q, base + (j + 1) * k + q, base + (j + 1) * k + i]
                uv = None
                if skin:
                    t0, t1 = arc[0] + (arc[1] - arc[0]) * i / n, arc[0] + (arc[1] - arc[0]) * (i + 1) / n
                    uv = [((prof[jj][0] - skin[2]) / 70, skin[0] + skin[1] * t / TAU) for jj, t in ((j, t0), (j, t1), (j + 1, t1), (j + 1, t0))]
                s.face(ids, m, uv, smooth)
    def rod(s, a, b, r, m, n=10): d = Vector(b) - Vector(a); s.lathe([(0, 0), (0, r), (d.length, r), (d.length, 0)], m, n, axis=(a, d))
    def ring(s, up, r, w, m, n=96, at=(0, 0), h=None):
        h = h or w; s.lathe([(up - h, r), (up - h * .7, r + w), (up + h * .7, r + w), (up + h, r)], m, n, at)
    def ball(s, c, r, m, n=20): s.lathe([(-r * math.cos(math.pi * i / 10), max(r * math.sin(math.pi * i / 10), 1e-4)) for i in range(11)], m, n, axis=(c, (0, 1, 0)))
    def strip(s, t, up0, up1, w, h, m, r=R0, at=(0, 0)):
        """A raceway along the vehicle at angle `t`, with sloped ends and bevelled sides."""
        o, e = Vector((math.cos(t), 0, math.sin(t))), Vector((-math.sin(t), 0, math.cos(t))); c = Vector((at[0], 0, at[1])); base = len(s.v); sec = []
        for up, k in ((up0, 0), (up0 + h * 2, 1), (up1 - h * 2, 1), (up1, 0)):
            for a, b in ((-.5, -.06), (-.5, .7 * k), (-.38, k), (.38, k), (.5, .7 * k), (.5, -.06)): s.v.append(tuple(c + o * (r + h * b) + e * (w * a) + Vector((0, up, 0))))
        for j in range(3):
            for i in range(5): p = base + j * 6 + i; s.face([p, p + 1, p + 7, p + 6], m, smooth=False)
    def bell(s, at, up, exit_r, throat_r, length, m=BELL, bands=5, n=56):
        """An engine bell with its exit at `up`, bands round it and a dark inside."""
        curve = [(up + length * q, throat_r + (exit_r - throat_r) * (1 - q ** .62)) for q in [i / 14 for i in range(15)]]
        s.lathe(curve, m, n, at); s.lathe([(up, exit_r), (up - .025, exit_r - .02), (up, exit_r - .05)], STEEL, n, at)
        s.lathe([(a, max(r - .05, .02)) for a, r in curve], INSIDE, n, at)
        for i in range(bands): a, r = curve[1 + i * 2]; s.ring(a, r - .006, .028, STEEL, n, at)
    def put(s, name, origin, parent=None):
        """Makes this the mesh of the node `name`; a new node hangs on `parent`, whose own origin is (0, up, 0)."""
        if parent:
            hung = bpy.data.objects.new(name, bpy.data.meshes.new(name)); bpy.context.collection.objects.link(hung); hung.parent = bpy.data.objects[parent[0]]
            hung.location = (origin[0], -(origin[1] - parent[1]), origin[2])
        me = bpy.data.meshes.new(name); me.from_pydata([(x - origin[0], -(u - origin[1]), z - origin[2]) for x, u, z in s.v], [], s.f)
        for m in MATS: me.materials.append(m)
        l = me.uv_layers.new(name="UVMap")
        for p, m, uv, sm in zip(me.polygons, s.m, s.uv, s.smooth):
            p.material_index = m; p.use_smooth = sm
            for li, q in zip(p.loop_indices, uv): l.data[li].uv = q
        me.validate(); import bmesh
        bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5); bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        for e in bm.edges: e.smooth = not (len(e.link_faces) != 2 or e.calc_face_angle(0) > math.radians(35) or e.link_faces[0].material_index != e.link_faces[1].material_index)
        bm.to_mesh(me); bm.free()
        used = sorted({p.material_index for p in me.polygons}); keep = {m: i for i, m in enumerate(used)}
        idx = [keep[p.material_index] for p in me.polygons]; me.materials.clear()
        for m in used: me.materials.append(MATS[m])
        for p, i in zip(me.polygons, idx): p.material_index = i
        bpy.data.objects[name].data = me
CORE = (0, .75, 0)

# ---- booster: tank, joints, raceways, engine bay and two main engines
b = Part()
b.lathe([(1.0, 2.62), (1.02, R0), (4, R0), (8.72, R0), (16, R0), (24, R0), (33.1, R0), (34.3, R0)], LIVERY, 128, skin=CORE)
b.lathe([(34.3, R0), (34.3, 2.55), (32.5, 2.5), (31.2, 1.6), (30.9, .01)], DARK, 64)
b.lathe([(1.0, 2.62), (1.12, 2.5), (1.55, 2.2), (1.62, .01)], DARK, 64)
for up in (1.1, 8.72, 16.04, 18.5, 28.2, 33.1): b.ring(up, R0 - .004, .035, RACE, 128)
b.strip(math.radians(312), 2.2, 32.6, .42, .2, RACE); b.strip(math.radians(228), 2.2, 32.6, .3, .15, RACE); b.strip(math.radians(48), 2.2, 32.6, .42, .2, RACE); b.strip(math.radians(132), 5, 28, .22, .12, RACE)
for a in (318, 54): t = math.radians(a); b.rod((math.cos(t) * 2.82, 3, math.sin(t) * 2.82), (math.cos(t) * 2.82, 30, math.sin(t) * 2.82), .055, STEEL)
for sx in (1, -1):                                              # engine 1 is on the left, +X
    c = (sx * 1.25, 0); e = Part(); e.bell(c, 0, .95, .17, 1.45); e.ring(1.02, .42, .06, COPPER, 40, c)
    e.lathe([(1.4, .17), (1.5, .3), (1.75, .34), (1.95, .28)], COPPER, 32, c); e.put(f"Main_{1 if sx > 0 else 2}", (c[0], 1.5, 0), ("Booster", 0))
    for k in range(3): t = TAU * k / 3 + .5; b.rod((c[0] + .7 * math.cos(t), .75, .7 * math.sin(t)), (c[0] + 1.02 * math.cos(t), 1.7, 1.02 * math.sin(t)), .05, STEEL)
    b.lathe([(0, .1), (.8, .1)], STEEL, 14, axis=((c[0] + .55, .95, .35), (0, 1, 0))); b.ball((c[0], 1.5, .75), .24, STEEL)
b.put("Booster", (0, 0, 0))

# ---- upper stage: foam-covered tank, equipment, two engines with long bells
u = Part()
u.lathe([(34.32, R0 - .03), (34.36, R0), (38, R0), (42, R0), (45.9, R0), (46.0, R0 - .04)], LIVERY, 128, skin=CORE)
u.lathe([(34.36, R0 - .02), (34.6, 2.3), (34.2, 1.7), (33.95, .9), (33.9, .01)], GOLD, 64)
u.lathe([(46.0, R0 - .04), (46.25, 2.3), (46.6, 1.6), (47.0, .93), (47.0, .7)], STEEL, 64); u.ring(46.98, .9, .06, DARK, 64)
for up in (35.6, 44.6): u.ring(up, R0 - .004, .03, WHITE, 128)
u.strip(math.radians(312), 34.8, 45.4, .36, .16, WHITE); u.strip(math.radians(48), 34.8, 45.4, .36, .16, WHITE)
for sx in (1, -1):
    e = Part(); e.bell((sx * .95, 0), 31.75, .92, .1, 1.95, bands=2); e.lathe([(33.65, .1), (33.75, .22), (34.05, .2)], STEEL, 24, (sx * .95, 0))
    e.put(f"Upper_{1 if sx > 0 else 2}", (sx * .95, 33.75, 0), ("CentaurV", 34.3))
for k in range(6): t = TAU * k / 6 + .52; u.ball((1.75 * math.cos(t), 33.95, 1.75 * math.sin(t)), .3, [GOLD, STEEL][k % 2])
for k in range(12): t = TAU * k / 12; u.rod((2.35 * math.cos(t), 34.5, 2.35 * math.sin(t)), (.9 * math.cos(t + .4), 33.95, .9 * math.sin(t + .4)), .035, DARK, 8)
u.put("CentaurV", (0, 34.3, 0))

# ---- the module's two engines for the way home, beside its docking ring; the source model has none
e = Part()
for x in (1.1, -1.1): e.bell((x, 0), 47.02, .18, .06, .34, bands=1, n=32); e.lathe([(47.34, .06), (47.38, .11), (47.55, .11)], STEEL, 20, (x, 0))
e.put("ModuleEngines", (0, 51.572, 0), ("ShootingStar", 51.572))

# ---- fairing halves with a frame along the split
og = [(46.0, R0), (46.6, R0), (52.4, R0), (59.0, R0)] + [(59 + 8.3 * q, max(R0 * (1 - q ** 2.1) ** .75, .004)) for q in [i / 26 for i in range(1, 27)]]
for i, name in enumerate(("Fairing_A", "Fairing_B")):
    p = Part(); arc = (i * math.pi, (i + 1) * math.pi)
    p.lathe(og, LIVERY, 64, arc=arc, skin=CORE); p.lathe([(a, max(r - .06, .002)) for a, r in og], WHITE, 64, arc=arc)
    for e in arc:
        base = len(p.v); c = (math.cos(e), math.sin(e))
        for a, r in og:
            for k in (r, max(r - .14, .001)): p.v.append((c[0] * k, a, c[1] * k))
        for j in range(len(og) - 1): p.face([base + 2 * j, base + 2 * j + 1, base + 2 * j + 3, base + 2 * j + 2], DARK, smooth=False)
    for up in (47, 49, 51, 53, 55, 57, 59): p.lathe([(up - .05, R0 - .06), (up - .05, R0 - .14), (up + .05, R0 - .14), (up + .05, R0 - .06)], RACE, 64, arc=arc, smooth=False)
    p.put(name, (0, 46.0, 0))

# ---- solid boosters: offset nose, joints, raceway, struts to the core
for i, deg in enumerate((25, 155, 205, 335)):
    p = Part(); t = math.radians(deg); c = (math.cos(t) * (R0 + .85), math.sin(t) * (R0 + .85)); inward = Vector((-math.cos(t), 0, -math.sin(t)))
    p.lathe([(1.0, .74), (1.02, .8), (6.4, .8), (11.3, .8), (16.2, .8), (20.0, .8)] , LIVERY, 48, c, skin=(.0 + .75, .25, 0))
    nose = [(20 + 2.35 * q, .8 * (1 - q ** 1.7) ** .8) for q in [k / 14 for k in range(15)]]; base = len(p.v)
    p.lathe([(a, max(r, .02)) for a, r in nose], LIVERY, 48, c, skin=(.75, .25, 0))
    for v in range(base, len(p.v)):                               # the tip leans toward the core
        x, up, z = p.v[v]; lean = .62 * max(up - 20, 0) / 2.35; p.v[v] = (x + inward.x * lean, up, z + inward.z * lean)
    for up in (1.5, 6.4, 11.3, 16.2, 20.0): p.ring(up, .796, .028, RACE, 48, c)
    p.bell(c, 0, .71, .3, .95, bands=1, n=40); p.lathe([(1.0, .74), (.9, .5), (.88, .3)], DARK, 40, c)
    p.strip(t + 1.2, 1.6, 19.6, .2, .1, WHITE, r=.8, at=c)
    side = Vector((-inward.z, 0, inward.x))
    for up in (4.2, 18.4):
        for k in (-1, 1): a = Vector((c[0], up, c[1])) + inward * .7 + side * .3 * k; q = Vector((-inward.x * (R0 - .02), up + (.25 if up < 9 else -.25), -inward.z * (R0 - .02))) + side * .42 * k; p.rod(a, q, .06, STEEL)
    p.put(f"SRB_{i + 1}", (0, 0, 0))

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import places
places.build("Pad", "Runway")
for o in ("Booster", "CentaurV", "Fairing_A", "Fairing_B", "SRB_1"): w = bpy.data.objects[o]; print(o, tuple(round(v, 3) for v in w.matrix_world.translation), [round(v, 3) for v in w.matrix_world.to_euler()], len(w.data.polygons))
for me in list(bpy.data.meshes):
    if not me.users: bpy.data.meshes.remove(me)
bpy.ops.export_scene.gltf(filepath=OUT, export_format="GLB", export_yup=True, export_extras=True, export_image_format="AUTO")
