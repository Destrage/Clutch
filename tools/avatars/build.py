"""Builds Clutch's own avatar characters and writes them as GLB files.

    blender -b --factory-startup -P tools/avatars/build.py -- crates/estream-avatar/characters [name ...]

Every head faces -Y (glTF +Z) around the origin; 1 unit is about half a head. Objects are named
`role|material`. Roles the app moves: eye_l and eye_r (squashed when the eye closes), mouth (opened),
look_l and look_r (lights that dim when the eye closes), talk (lights that follow the voice). Left and
right are the picture's own from behind the mask: eye_l is the wearer's left (+X).
Parts named jaw swing down with the mouth, and parts named brow_l and brow_r move with the
eyebrows, and iris_l and iris_r with where the eyes look.
Parts named grin are a mouth that smiles by itself.
Parts named vent are slots in a helmet: they open a little with the mouth but never close.
The closed `body` must hide a face from every side.
Parts for "create your own" (head_*, eyes_*, mouth_*, hat_*, extra_*) go to the folder `parts` next to it.
"""
import bpy, math, os, sys
from mathutils import Matrix, Vector

ARGS = sys.argv[sys.argv.index("--") + 1:]
OUT, ONLY = os.path.abspath(ARGS[0]), ARGS[1:]
R = math.radians
ROLE, PIVOT, ITEMS, MATS = "body", (0, 0, 0), [], {}


def role(name="body", pivot=(0, 0, 0)):
    global ROLE, PIVOT
    ROLE, PIVOT = name, pivot


def linear(h):
    return [((int(h[i:i + 2], 16) / 255 + .055) / 1.055) ** 2.4 if int(h[i:i + 2], 16) > 10 else int(h[i:i + 2], 16) / 255 / 12.92 for i in (0, 2, 4)]


def M(color, rough=.45, metal=0, coat=0, glow=0, wear=None, worn=.5, bump=0, scale=6, main=False):
    key = (color, rough, metal, coat, glow, wear, worn, bump, scale, main)
    if key not in MATS:
        m = bpy.data.materials.new("m%d" % len(MATS)); m.use_nodes = True
        b = next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED').inputs
        b['Base Color'].default_value = linear(color) + [1]; b['Metallic'].default_value = metal; b['Roughness'].default_value = rough
        if coat: m["coat"] = float(coat)
        if glow: m["glow"] = float(glow)
        if wear: m["wear"] = float(worn); m["wear_color"] = linear(wear)
        if bump: m["bump"] = float(bump); m["bump_scale"] = float(scale)
        if main: m["main"] = 1
        MATS[key] = m
    return MATS[key]


def add(o, m, smooth=None):
    o.data.materials.clear(); o.data.materials.append(m)
    if smooth is None: bpy.ops.object.shade_smooth()
    elif smooth: bpy.ops.object.shade_smooth_by_angle(angle=R(smooth))
    ITEMS.append((o, ROLE, PIVOT)); return o


def three(s): return s if hasattr(s, '__len__') else (s,) * 3


def ball(p, s, m, r=(0, 0, 0)):
    s = three(s); n = 40 if max(s) > .6 else 24 if max(s) > .15 else 16
    bpy.ops.mesh.primitive_uv_sphere_add(segments=n, ring_count=n * 2 // 3, location=p, rotation=[R(a) for a in r]); o = bpy.context.object; o.scale = s
    return add(o, m)


def box(p, s, m, r=(0, 0, 0), bev=.12, seg=3):
    bpy.ops.mesh.primitive_cube_add(size=2, location=p, rotation=[R(a) for a in r]); o = bpy.context.object; o.scale = s
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    b = o.modifiers.new('b', 'BEVEL'); b.width = min(bev, min(s) * .95); b.segments = seg; b.harden_normals = False
    add(o, m); w = o.modifiers.new('w', 'WEIGHTED_NORMAL'); w.keep_sharp = True; return o


def cyl(p, rad, h, m, r=(0, 0, 0), top=None, bev=.04):
    bpy.ops.mesh.primitive_cone_add(vertices=40 if rad > .15 else 16, radius1=rad, radius2=rad if top is None else top, depth=h, location=p, rotation=[R(a) for a in r]); o = bpy.context.object
    if bev: b = o.modifiers.new('b', 'BEVEL'); b.width = bev; b.segments = 2; b.limit_method = 'ANGLE'
    return add(o, m, 40)


def tri(p, rad, depth, m, tilt=0):
    bpy.ops.mesh.primitive_cone_add(vertices=3, radius1=rad, radius2=rad, depth=depth); o = bpy.context.object
    o.matrix_world = Matrix.Translation(p) @ Matrix.Rotation(R(tilt), 4, 'Y') @ Matrix.Rotation(R(90), 4, 'X'); b = o.modifiers.new('b', 'BEVEL'); b.width = .04; b.segments = 3
    return add(o, m, 40)


def tor(p, a, b, m, r=(0, 0, 0), s=(1, 1, 1)):
    bpy.ops.mesh.primitive_torus_add(major_radius=a, minor_radius=b, major_segments=48 if a > .3 else 24, minor_segments=12, location=p, rotation=[R(x) for x in r]); o = bpy.context.object; o.scale = s
    return add(o, m)


# ------------------------------------------------ plates that follow one head shape

def shape(lon, lat, k):
    a, b = R(lon), R(lat); cb = math.copysign(abs(math.cos(b)) ** k['sq'], math.cos(b)); z = math.sin(b); low = max(0, -z)
    return Vector((k['x'] * cb * math.sin(a) * (1 - k['taper'] * low ** 1.5), -k['y'] * cb * math.cos(a) * (1 - k['taper'] * .35 * low), k['z'] * z))


def surface(vs, fs, m, thick=0, bev=0):
    me = bpy.data.meshes.new('m'); me.from_pydata(vs, [], fs); me.update(); o = bpy.data.objects.new('o', me); bpy.context.scene.collection.objects.link(o)
    for p in me.polygons: p.use_smooth = True
    me.materials.append(m)
    if thick: s = o.modifiers.new('s', 'SOLIDIFY'); s.thickness = thick; s.offset = 1
    if bev: b = o.modifiers.new('b', 'BEVEL'); b.width = bev; b.segments = 2; b.limit_method = 'ANGLE'; b.angle_limit = R(50); w = o.modifiers.new('w', 'WEIGHTED_NORMAL'); w.keep_sharp = True
    ITEMS.append((o, ROLE, PIVOT)); return o


def plate(k, pts, m, off=0, thick=.05, rnd=.25, bev=.014):
    """`pts`: corners (lon, lat) top left, top right, bottom right, bottom left; lon 0 is the front."""
    wide = max(abs(pts[1][0] - pts[0][0]), abs(pts[2][0] - pts[3][0])); tall = max(abs(pts[0][1] - pts[3][1]), abs(pts[1][1] - pts[2][1]))
    nx, ny = max(6, min(72, int(wide / 5))), max(4, min(24, int(tall / 5))); vs, fs = [], []
    for j in range(ny + 1):
        for i in range(nx + 1):
            u, v = 2 * i / nx - 1, 2 * j / ny - 1
            s = (u * (1 - rnd * (1 - math.sqrt(1 - v * v / 2))) + 1) / 2; t = (v * (1 - rnd * (1 - math.sqrt(1 - u * u / 2))) + 1) / 2
            f = lambda c: (pts[0][c] * (1 - s) + pts[1][c] * s) * t + (pts[3][c] * (1 - s) + pts[2][c] * s) * (1 - t)
            p = shape(f(0), f(1), k); vs.append(p + p.normalized() * off)
    for j in range(ny):
        for i in range(nx): a = j * (nx + 1) + i; fs.append((a, a + 1, a + nx + 2, a + nx + 1))
    return surface(vs, fs, m, thick, bev)


def rect(k, lon, lat, m, **a): return plate(k, [(lon[0], lat[1]), (lon[1], lat[1]), (lon[1], lat[0]), (lon[0], lat[0])], m, **a)


def pair(k, pts, m, **a):
    plate(k, pts, m, **a); q = [pts[1], pts[0], pts[3], pts[2]]; plate(k, [(-x, y) for x, y in q], m, **a)


def core(k, m, s=.985):
    n, h = 48, 32; vs = [shape(360 * i / n, -89.9 + 179.8 * j / h, k) * s for j in range(h + 1) for i in range(n)]
    surface(vs, [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(h) for i in range(n)], m)


def stud(k, lon, lat, rad, h, m, off=0):
    p = shape(lon, lat, k); d = p.normalized(); return cyl(p + d * off, rad, h, m, [math.degrees(a) for a in d.to_track_quat('Z', 'Y').to_euler()], bev=min(rad, h) * .3)


# ------------------------------------------------ cartoon faces

W, K = M('ffffff', .15), M('15131a', .12)


def eyes(y, z, dx=.36, s=.25, iris='15131a', white=W, lid=None):
    for sx, name in ((-1, 'eye_r'), (1, 'eye_l')):
        c = (sx * dx, y, z); role(name, c)
        ball(c, (s, s * .55, s * 1.15), white); role(name.replace('eye', 'iris'), c); ball((sx * dx * .94, y - s * .38, z), (s * .56, s * .3, s * .68), M(iris, .1)); ball((sx * dx * .94, y - s * .53, z), (s * .32, s * .2, s * .42), K)
        ball((sx * dx * .94 + s * .2, y - s * .72, z + s * .28), s * .12, M('ffffff', .1, glow=.6))
        role(name, c)
        if lid: ball((sx * dx, y + .015, z + s * .42), (s * 1.12, s * .68, s * .9), lid, (0, sx * 12, 0))
    role()


def mouth(y, z, w=.3, h=.2, teeth=True, kind='mouth'):
    role(kind, (0, y, z)); ball((0, y, z), (w, .09, h), M('4a1020', .5)); ball((0, y - .05, z - h * .45), (w * .55, .06, h * .42), M('f0607a', .4))
    if teeth: box((0, y - .06, z + h * .62), (w * .55, .04, h * .2), W, bev=.03)
    role()


def brows(y, z, m, dx=.36, a=12, w=.22):
    for sx in (-1, 1): role('brow_l' if sx > 0 else 'brow_r', (sx * dx, y, z)); box((sx * dx, y, z), (w, .06, .055), m, (0, sx * a, 0), .05)
    role()


# ------------------------------------------------ cartoon characters

def knight():
    st, dk, au, rd = M('aab4c4', .28, .85, main=True), M('0a0b10', .6), M('e8b23a', .25, .9), M('d8293a', .55); g = M('59d8ff', .3, glow=1.2)
    k = dict(x=1, y=1.02, z=1.15, sq=.55, taper=0); core(k, st); tor((0, 0, -.98), .9, .09, au)
    plate(k, [(-52, 20), (52, 20), (52, 2), (-52, 2)], dk, off=-.01, thick=.03, rnd=.2)
    for sx, n in ((-1, 'eye_r'), (1, 'eye_l')): role(n, (sx * .34, -1.0, .22)); ball((sx * .34, -1.0, .22), (.13, .08, .15), g); role(n.replace('eye', 'iris'), (sx * .34, -1.0, .22)); ball((sx * .33, -1.07, .22), (.05, .04, .07), K); role()
    rect(k, (-5, 5), (-52, 40), au, off=.02, thick=.09, rnd=.1); rect(k, (-60, 60), (21, 29), au, off=.02, thick=.07, rnd=.1)
    role('vent', (0, -1.0, -.42)); pair(k, [(14, -12), (34, -12), (34, -15), (14, -15)], dk, off=.02, thick=.02); pair(k, [(14, -20), (34, -20), (34, -23), (14, -23)], dk, off=.02, thick=.02); pair(k, [(14, -28), (34, -28), (34, -31), (14, -31)], dk, off=.02, thick=.02); role()
    for sx in (-1, 1): cyl((sx * 1.0, 0, .15), .2, .14, au, (0, 90, 0))
    for i in range(7): t = i / 6; ball((0, -.35 + t * 1.45, 1.25 + math.sin(t * 2.6) * .45 - t * .35), (.16, .3, .33 - .1 * t), rd)


def soldier():
    k = dict(x=1.0, y=1.05, z=1.1, sq=.9, taper=.2)
    g, d, v, am = M('5a6b82', .45, .2, main=True), M('23282e', .5, .4), M('1a0f2e', .05, .6, 1), M('ffa53a', .3, glow=1.5); core(k, g)
    plate(k, [(-62, 30), (62, 30), (46, -8), (-46, -8)], d, off=.0, thick=.06, rnd=.35); plate(k, [(-56, 26), (56, 26), (41, -4), (-41, -4)], v, off=.05, thick=.05, rnd=.35)
    rect(k, (-9, 9), (38, 88), d, off=.0, thick=.07, rnd=.1); role('talk'); pair(k, [(30, -22), (42, -21), (40, -30), (30, -31)], am, off=.09, thick=.03); role()
    plate(k, [(-22, -16), (22, -16), (26, -48), (-26, -48)], d, off=.02, thick=.12, rnd=.3); pair(k, [(26, -15), (48, -14), (46, -40), (28, -44)], d, off=.02, thick=.07, rnd=.4)
    for i in range(3): rect(k, (-12, 12), (-40 + i * 8, -37 + i * 8), K, off=.14, thick=.02)
    for sx in (-1, 1): cyl((sx * 1.0, 0, .08), .32, .2, d, (0, 90, 0)); cyl((sx * 1.11, 0, .08), .14, .08, am, (0, 90, 0))
    cyl((.95, .15, .9), .03, .9, d); ball((.95, .15, 1.38), .07, M('ff4040', .3, glow=1.5))


def ninja():
    k = dict(x=1, y=.98, z=1.08, sq=1, taper=.05)
    c, s, r, st = M('2c3152', .8, main=True), M('f0b98c', .5), M('e0304a', .6), M('c8d0dc', .25, .9); core(k, c)
    plate(k, [(-50, 27), (50, 27), (44, -3), (-44, -3)], s, off=-.012, thick=.03, rnd=.45); plate(k, [(-62, 4), (62, 4), (70, -28), (-70, -28)], c, off=.0, thick=.06, rnd=.2); plate(k, [(-48, -14), (48, -14), (40, -44), (-40, -44)], c, off=.05, thick=.05, rnd=.5)
    eyes(-.93, .2, .34, .2, '5a3520'); brows(-1.03, .47, M('1c1512'), a=-14, w=.2)
    rect(k, (-179.9, 179.9), (30, 42), r, off=.01, thick=.05, rnd=0); rect(k, (-19, 19), (29, 43), st, off=.05, thick=.05, rnd=.1)
    for sx in (-1, 1): box((.35 + sx * .14, 1.06, .5 - sx * .12), (.42, .04, .1), r, (0, 25 + sx * 14, 30), .03); stud(k, sx * 14, 36, .035, .03, M('6a7280', .3, .9), .1)


def zombie():
    s, d = M('8fbf6a', .6, main=True), M('5c8246', .7); ball((0, 0, .08), (1.0, .98, 1.1), s); ball((0, -.12, -.5), (.8, .85, .6), s)
    ball((.42, -.35, .84), (.38, .4, .3), M('e88aa0', .35)); tor((.42, -.42, .78), .38, .05, M('a03045', .5), (28, 20, 0))
    for x, y, z, r in ((.3, -.5, .98, .17), (.52, -.52, .95, .17), (.42, -.33, 1.08, .19), (.62, -.32, .98, .16), (.24, -.26, 1.07, .17), (.44, -.12, 1.07, .18), (.4, -.62, .88, .13)): ball((x, y, z), r, M('f0a0b4', .3))
    for sx, n, rad, col, pup in ((-1, 'eye_r', .3, 'ffffff', 'd02020'), (1, 'eye_l', .23, 'fff2a0', '15131a')):
        c = (sx * .38, -.88, .2); tor((c[0], -.86, c[2]), rad, .055, d, (90, 0, 0)); role(n, c); ball(c, (rad, .17, rad * 1.05), M(col, .2)); role(n.replace('eye', 'iris'), c); ball((c[0], -1.04, c[2]), rad * .33, M(pup, .2)); role()
    role('mouth', (0, -.93, -.45)); ball((0, -.93, -.45), (.4, .1, .22), M('4a1020', .5)); ball((0, -.98, -.55), (.22, .06, .09), M('8a5a70', .4))
    for x, z in ((-.24, -.33), (-.04, -.31), (.22, -.33), (.1, -.59), (-.18, -.57)): box((x, -1.02, z), (.055, .04, .08), M('f0e6b0', .4), bev=.02)
    role()
    for sx in (-1, 1): ball((sx * 1.0, 0, .1), (.13, .2, .28), s)
    for i in range(3): box((.74, -.72, -.08 - i * .12), (.12, .03, .025), d, (0, 30, 40), .02)


def racer():
    k = dict(x=1.02, y=1.12, z=1.08, sq=.88, taper=.12)
    r, w, v, y = M('e8283c', .15, 0, 1, main=True), M('f8f8fa', .15, 0, 1), M('161a38', .04, .6, 1), M('ffc832', .25, .5); core(k, r)
    plate(k, [(-70, 30), (70, 30), (62, -6), (-62, -6)], K, off=.0, thick=.05, rnd=.3); plate(k, [(-65, 27), (65, 27), (57, -3), (-57, -3)], v, off=.04, thick=.05, rnd=.3)
    rect(k, (-14, 14), (34, 89), w, off=.0, thick=.03, rnd=0); pair(k, [(18, 89), (24, 89), (24, 34), (18, 34)], w, off=.0, thick=.03, rnd=0)
    plate(k, [(-52, -12), (52, -12), (46, -46), (-46, -46)], w, off=.0, thick=.07, rnd=.3)
    role('vent', (0, -1.1, -.52)); rect(k, (-13, 13), (-34, -24), K, off=.065, thick=.03); pair(k, [(20, -23), (30, -22), (28, -33), (20, -34)], K, off=.065, thick=.03); role()
    role('talk'); rect(k, (-30, 30), (-1.5, 1), M('5ad8ff', .3, glow=1.3), off=.09, thick=.015); role()
    for sx in (-1, 1): p = shape(sx * 80, 11, k); cyl(p * 1.04, .17, .12, y, (0, 90, 0))


def robot():
    b, d, g = M('5ab4e8', .3, .3, main=True), M('10202e', .15, 0, 1), M('6affd8', .3, glow=1.6)
    box((0, 0, 0), (1.0, .92, .95), b, bev=.3, seg=5); box((0, -.86, .06), (.82, .12, .66), d, bev=.11, seg=4)
    for sx, n in ((-1, 'eye_r'), (1, 'eye_l')):
        role(n, (sx * .34, -.99, .22)); ball((sx * .34, -.99, .22), (.15, .05, .22), g); role()
        cyl((sx * 1.06, 0, 0), .3, .2, M('f5a83a', .3, .3), (0, 90, 0)); cyl((sx * .72, -.94, -.78), .06, .1, d, (90, 0, 0))
    role('mouth', (0, -.99, -.28))
    for i in range(7): box((-.3 + i * .1, -.99, -.28 - .05 * math.sin(i / 6 * math.pi)), (.035, .03, .07 + .05 * (i % 2)), g, bev=.015)
    role(); cyl((0, 0, 1.08), .05, .45, M('b8c4d0', .25, .9)); role('talk'); ball((0, 0, 1.4), .16, M('ff5a5a', .3, glow=1.2)); role(); tor((0, 0, .94), .2, .06, d)


def alien():
    g = M('b48cf0', .35, main=True); ball((0, 0, .28), (1.08, 1.0, 1.0), g); ball((0, -.1, -.42), (.78, .84, .72), g)
    for sx, n in ((-1, 'eye_r'), (1, 'eye_l')):
        c = (sx * .43, -.86, .14); role(n, c); ball(c, (.33, .17, .43), K, (0, sx * 24, 0)); ball((c[0] + .1, -1.02, .32), .08, M('ffffff', .1, glow=.8)); role()
        cyl((sx * .45, 0, 1.38), .04, .5, g, (0, sx * 22, 0)); role('talk'); ball((sx * .56, 0, 1.65), .14, M('8affc0', .3, glow=1.4)); role()
    mouth(-.94, -.55, .22, .16, False)
    for p in ((.3, -.56, 1.02), (.05, -.64, 1.08), (-.25, -.6, 1.04)): ball(p, (.09, .06, .07), M('8a5cd0', .4))


def block():
    s, h = M('f2bd8a', .6), M('4a7fe0', .6, main=True); box((0, 0, -.08), (.95, .92, .98), s, bev=.07); box((0, .03, .8), (1.01, .99, .32), h, bev=.06); box((0, -1.15, .56), (.95, .35, .06), h, bev=.05); box((0, -.98, .8), (.2, .05, .16), M('ffd23c', .4), bev=.03)
    for sx, n in ((-1, 'eye_r'), (1, 'eye_l')): role(n, (sx * .4, -.93, .1)); box((sx * .4, -.93, .1), (.2, .04, .2), W, bev=.02); role(n.replace('eye', 'iris'), (sx * .4, -.93, .1)); box((sx * .34, -.97, .08), (.11, .03, .13), K, bev=.02); role()
    role('mouth', (0, -.94, -.55)); box((0, -.94, -.55), (.36, .04, .18), M('4a1020'), bev=.02); box((0, -.97, -.44), (.28, .03, .05), W, bev=.01); role(); box((0, -1.0, -.22), (.13, .1, .09), M('dc9f6c', .6), bev=.03)


def pirate():
    k = dict(x=1, y=.98, z=1.1, sq=1, taper=.08); s, c, b = M('e2a878', .5), M('c8283c', .7, main=True), M('5a3218', .85, bump=.5, scale=9); core(k, s)
    rect(k, (-179.9, 179.9), (32, 89), c, off=.0, thick=.05, rnd=0); rect(k, (-179.9, 179.9), (28, 35), M('f4ead8', .7), off=.03, thick=.05, rnd=0)
    for a in range(0, 360, 40): stud(k, a, 56, .09, .02, M('f4ead8', .7), .05)
    plate(k, [(-75, -14), (75, -14), (60, -70), (-60, -70)], b, off=-.01, thick=.1, rnd=.3); ball((0, -.95, -.72), (.3, .3, .5), b); eyes(-.92, .2, .35, .22, '2a7a4a'); brows(-1.02, .47, b, a=-10)
    ball((.35, -1.02, .2), (.29, .1, .29), M('16141a', .5)); rect(k, (-179.9, 179.9), (15, 18), M('16141a', .5), off=.0, thick=.03, rnd=0); ball((0, -1.05, -.05), (.17, .16, .14), M('d08e62', .5)); mouth(-1.17, -.43, .22, .14)
    for sx in (-1, 1): ball((sx * .2, -1.1, -.25), (.26, .1, .09), b, (0, sx * 14, 0))
    ball((-1.0, 0, -.02), (.12, .17, .24), s); ball((1.0, 0, -.02), (.12, .17, .24), s); tor((-1.05, 0, -.33), .13, .035, M('f0b83a', .25, .9), (90, 0, 25)); box((.8, .75, .35), (.32, .05, .12), c, (0, 35, -40), .04)


def wizard():
    k = dict(x=.98, y=.96, z=1.08, sq=1, taper=.08); s, h, b, g = M('f0c49c', .5), M('4a3cb0', .7, main=True), M('eef0f6', .8, bump=.6, scale=8), M('ffd34a', .3, .6); core(k, s)
    ball((0, 0, .53), (1.32, 1.32, .09), h, (-4, 0, 0)); cyl((0, 0, .69), 1.0, .46, h, (-4, 0, 0), top=.88); cyl((0, .02, 1.17), .88, .74, h, (-4, 0, 0), top=.45); cyl((.12, .16, 1.7), .46, .62, h, (16, 18, 0), top=.04); tor((0, 0, .66), .98, .08, g, (-4, 0, 0))
    for x, z, r in ((-.4, 1.05, .1), (.3, 1.18, .08), (-.02, 1.4, .07)): rad = .88 - (z - .8) * .58; ball((x, -math.sqrt(rad * rad - x * x) + .06 + (z - 1.16) * .07, z), (r, .05, r), M('ffe27a', .3, glow=.7), (-25, 0, 0))
    eyes(-.88, .12, .33, .2, '3c78e8'); plate(k, [(-80, -16), (80, -16), (60, -80), (-60, -80)], b, off=0, thick=.1, rnd=.3); ball((0, -.72, -.95), (.55, .4, .75), b); ball((0, -.72, -1.55), (.28, .24, .45), b); brows(-1.0, .37, b, a=-14, w=.2); ball((0, -1.04, -.12), (.16, .2, .15), M('e8a880', .5)); mouth(-1.08, -.5, .2, .14)
    for sx in (-1, 1): ball((sx * .28, -1.08, -.3), (.34, .13, .11), b, (0, sx * 18, 0))


def santa():
    k = dict(x=1, y=.98, z=1.08, sq=1, taper=.05); s, h, f = M('f0bd98', .5), M('cf1f30', .75, main=True), M('f7f7fa', .9, bump=.7, scale=9); core(k, s)
    # Hat: a red cone that folds over to the side, a fur rim and a pompom.
    ball((0, .02, .62), (.97, .95, .5), h); at = [(0, .04, 1.0), (.1, .07, 1.3), (.3, .1, 1.52), (.56, .12, 1.58), (.8, .12, 1.42), (.93, .1, 1.16)]
    for i, r in enumerate((.72, .52, .37, .27, .2, .15)):
        ball(at[i], r, h)
        if i: a, b = Vector(at[i - 1]), Vector(at[i]); d = b - a; cyl((a + b) / 2, (.72, .52, .37, .27, .2)[i - 1], d.length, h, [math.degrees(x) for x in d.to_track_quat('Z', 'Y').to_euler()], top=r, bev=0)
    ball((.97, .09, .92), .2, f)
    for a in range(0, 360, 15): ball((.97 * math.sin(R(a)), .02 - .95 * math.cos(R(a)), .68), (.19, .19, .17), f)
    # Beard in curls, moustache, rosy cheeks.
    plate(k, [(-82, -10), (82, -10), (60, -80), (-60, -80)], f, off=0, thick=.1, rnd=.3); ball((0, -.62, -1.0), (.72, .42, .5), f)
    for x, z, r in ((-.78, -.3, .24), (.78, -.3, .24), (-.72, -.62, .27), (.72, -.62, .27), (-.52, -.95, .28), (.52, -.95, .28), (-.26, -1.25, .26), (.26, -1.25, .26), (0, -1.42, .24), (-.32, -.86, .24), (.32, -.86, .24), (0, -1.0, .28)): ball((x, -.98 + abs(x) * .62 + max(0, -z - .8) * .25, z), (r, r * .8, r), f)
    for sx in (-1, 1): ball((sx * .27, -1.1, -.27), (.32, .14, .13), f, (0, sx * 16, 0)); ball((sx * .52, -.86, -.06), (.17, .09, .12), M('ee8478', .6)); ball((sx * 1.0, 0, -.02), (.12, .17, .24), s)
    eyes(-.89, .16, .33, .2, '3f6fb0'); brows(-1.08, .39, f, a=8, w=.2); ball((0, -1.06, -.1), (.17, .18, .15), M('e88a74', .5)); mouth(-1.12, -.52, .24, .15, False, 'grin')


def cat():
    g, l, p = M('6e7690', .65, main=True), M('dfe3ee', .65), M('f090a0', .5); ball((0, 0, 0), (1.08, .98, 1.0), g)
    for sx in (-1, 1):
        cyl((sx * .62, .05, .98), .42, .75, g, (0, sx * 18, 0), top=.04); cyl((sx * .61, -.14, .93), .27, .5, p, (8, sx * 18, 0), top=.03); ball((sx * .2, -.92, -.28), (.27, .22, .21), l)
        for i in range(3):
            # From the cheek outwards, spreading like a fan.
            up = 15 - i * 15; reach = .38; out = math.cos(R(up)) * reach
            cyl((sx * (.4 + out * math.cos(R(14))), -.95 + out * math.sin(R(14)), -.23 - i * .05 + math.sin(R(up)) * reach), .012, reach * 2, l, (0, sx * (90 - up), sx * 14), bev=0)
        for i in range(2): box((sx * .92, -.42, .12 - i * .2), (.05, .2, .04), M('4a5068', .7), (0, 0, sx * -22), .03)
    ball((0, -1.12, -.14), (.09, .07, .06), p); eyes(-.88, .2, .42, .25, '7ad03a'); mouth(-1.02, -.55, .17, .14, False)
    for x in (-.2, 0, .2): box((x, -.6, .82), (.05, .16, .04), M('4a5068', .7), (42, 0, 0), .03)


def pumpkin():
    o, i = M('f07818', .5, main=True), M('ffc23a', .5, glow=1.5); ball((0, 0, 0), (.95, .92, .98), o)
    for a in range(10): t = 2 * math.pi * a / 10; ball((.42 * math.sin(t), .42 * math.cos(t), 0), (.62, .62, .98), o)
    cyl((0, 0, 1.08), .17, .5, M('4a7a30', .8, bump=.5), (0, 14, 0), top=.1)
    for sx, n in ((-1, 'eye_r'), (1, 'eye_l')): role(n, (sx * .4, -.8, .22)); tri((sx * .4, -.9, .26), .36, .3, i, 180 - sx * 20); role()
    role('grin', (0, -1.0, -.42)); ball((0, -.96, -.42), (.58, .16, .2), i)
    for x, z in ((-.28, -.3), (.05, -.27), (.32, -.31), (-.12, -.57), (.2, -.56)): box((x, -1.1, z), (.07, .05, .08), o, bev=.01)
    role()


def toast():
    c, b = M('a85f22', .75, main=True), M('f3cf8c', .8); box((0, 0, -.12), (1.0, .62, .98), c, bev=.25, seg=4)
    for sx in (-1, 1): ball((sx * .5, 0, .74), (.62, .62, .42), c)
    box((0, 0, .78), (.5, .6, .36), c, bev=.2); box((0, -.56, -.12), (.88, .12, .86), b, bev=.11)
    for sx in (-1, 1): ball((sx * .44, -.5, .66), (.52, .18, .36), b)
    box((0, -.55, .7), (.45, .12, .3), b, bev=.1); box((.3, -.74, .84), (.3, .1, .22), M('ffe45a', .25, 0, .6), (0, 14, 0), .08); ball((.14, -.72, .6), (.09, .06, .24), M('ffe45a', .2, 0, .6)); eyes(-.72, .14, .38, .27, '6a4020'); mouth(-.7, -.5, .34, .22)
    for sx in (-1, 1): ball((sx * .7, -.68, -.24), (.14, .04, .09), M('f59078', .6))


# ------------------------------------------------ realistic characters

BLK, RUB = M('08090b', .5), M('15171a', .75, bump=.3, scale=60)


def crusader():
    k = dict(x=.95, y=1.02, z=1.25, sq=.42, taper=.12); st, br = M('9aa0a8', .3, 1, wear='4a4038', worn=.45, bump=.35, scale=5, main=True), M('b98a3a', .3, 1, wear='5a3c18', worn=.45, bump=.2); core(k, BLK, .95)
    rect(k, (-179.9, 179.9), (16, 89), st, rnd=0); rect(k, (-179.9, 179.9), (-62, 4), st, rnd=0); pair(k, [(62, 17), (180, 17), (180, 3), (62, 3)], st, rnd=0)
    rect(k, (-7, 7), (-58, 40), br, off=.05, thick=.035, rnd=.1); pair(k, [(5, 27), (72, 21), (72, 15), (5, 18)], br, off=.05, thick=.035, rnd=.1); pair(k, [(5, 3), (72, 5), (72, -1), (5, -5)], br, off=.05, thick=.035, rnd=.1)
    for sx, n in ((-1, 'look_r'), (1, 'look_l')): p = shape(sx * 24, 9.5, k); role(n, tuple(p)); ball(p * .96, (.13, .06, .035), M('8fd8ff', .3, glow=1.6), (0, 0, sx * 24)); role()
    for s in (-1, 1):
        for r in range(4):
            for c in range(4 - r % 2): stud(k, s * (17 + c * 9 + (r % 2) * 4.5), -14 - r * 8, .026, .03, BLK, .045)
        for t in range(5): stud(k, s * (14 + t * 13), 23.5 - t * 1.2, .024, .04, br, .09)
    for t in range(28): stud(k, t * 360 / 28, -56, .024, .04, st, .06)


def trooper():
    k = dict(x=.96, y=1.05, z=1.14, sq=.8, taper=.26); pt, dk, vz, am = M('4a5460', .42, .3, wear='8d9298', bump=.12, scale=30, main=True), M('1d2126', .5, .5, bump=.15, scale=40), M('3a0d08', .05, .75, 1), M('ff8a1e', .3, glow=2); core(k, dk, .97)
    plate(k, [(-58, 24), (58, 24), (40, -8), (-40, -8)], vz, off=-.01); rect(k, (-15, 15), (31, 86), pt, off=.02, thick=.07, rnd=.05); pair(k, [(19, 86), (88, 86), (76, 28), (17, 31)], pt, thick=.07, rnd=.08); pair(k, [(92, 86), (178, 86), (178, 26), (80, 28)], pt, thick=.06, rnd=.05)
    pair(k, [(66, 22), (108, 22), (104, -34), (49, -14)], pt, thick=.08); pair(k, [(112, 22), (178, 22), (178, -42), (108, -36)], pt, rnd=.08); pair(k, [(17, -14), (45, -15), (60, -50), (24, -56)], pt, off=.03, thick=.08); rect(k, (-13, 13), (-54, -13), dk, off=.05, thick=.09)
    for i in range(4): rect(k, (-9, 9), (-46 + i * 8, -43 + i * 8), BLK, off=.135, thick=.012, rnd=.05, bev=.003)
    for s in (-1, 1): cyl((s * 1.01, 0, .02), .25, .16, dk, (0, 90, 0)); cyl((s * 1.1, 0, .02), .16, .06, pt, (0, 90, 0)); role('talk'); cyl((s * 1.14, 0, .02), .05, .03, am, (0, 90, 0), bev=.01); role(); stud(k, s * 38, -34, .1, .09, dk, .12); stud(k, s * 38, -34, .065, .02, BLK, .17)
    role('talk'); pair(k, [(24, 38), (50, 37), (50, 34), (24, 35)], am, off=.075, thick=.012, bev=.003); role()


def helmet():
    k = dict(x=.97, y=1.12, z=1.1, sq=.86, taper=.14); wh, bl, og, vz, cf = M('e9ebee', .12, 0, 1), M('0b3fae', .12, .2, 1, main=True), M('ff5a12', .14, 0, 1), M('0b0d14', .03, .6, 1), M('16181b', .3, .3, 1, bump=.5, scale=70); core(k, RUB, .96)
    rect(k, (-179.9, 179.9), (29, 89.5), wh, rnd=0); pair(k, [(83, 30), (179.9, 30), (179.9, -48), (83, -48)], wh, rnd=0); rect(k, (-84, 84), (-52, -12), wh, rnd=0, thick=.06); rect(k, (-80, 80), (-9, 30), vz, off=.02, rnd=.12); rect(k, (-79, 79), (25.5, 30.5), og, off=.075, thick=.008, rnd=.02, bev=0)
    flat = dict(thick=.006, rnd=0, bev=0); plate(k, [(-9, 88), (9, 88), (12, 32), (-12, 32)], bl, off=.055, **flat); pair(k, [(15, 88), (24, 88), (25, 32), (17, 32)], og, off=.055, **flat); pair(k, [(30, -14), (112, 6), (112, -14), (22, -40)], bl, off=.064, **flat); pair(k, [(24, -44), (112, -18), (112, -24), (24, -49)], og, off=.064, **flat)
    rect(k, (-15, 15), (-38, -25), cf, off=.06, thick=.03)
    for i in range(3): rect(k, (-11, 11), (-36 + i * 3.6, -34.2 + i * 3.6), BLK, off=.09, thick=.008, rnd=.1, bev=0)
    for s in (-1, 1): p = shape(s * 84, 9, k); cyl(p * 1.05, .15, .09, cf, (0, 90, 0)); cyl(p * 1.1, .07, .05, og, (0, 90, 0))
    rect(k, (-26, 26), (62, 74), cf, off=.055); role('talk'); rect(k, (-34, 34), (-7, -5), M('4ad0ff', .3, glow=2), off=.073, thick=.008, rnd=0, bev=0); role()


def survivor():
    k = dict(x=.96, y=1.02, z=1.15, sq=.9, taper=.18); ru, st, gl, hd, gr = M('2a2d2b', .7, bump=.35, scale=26), M('6a7078', .35, 1, wear='3a2a1c', worn=.5, bump=.2, scale=20), M('0c1512', .04, .5, 1), M('5d6142', .85, wear='46452f', worn=.5, bump=.6, scale=34, main=True), M('9adf5a', .3, glow=1.4); core(k, ru)
    rect(k, (62, 298), (-60, 88), hd, off=.02, thick=.06, rnd=.02); rect(k, (-66, 66), (36, 88), hd, off=.02, thick=.07, rnd=.05); pair(k, [(58, 40), (72, 40), (72, -58), (58, -46)], hd, off=.03, thick=.09, rnd=.1)
    for s, n in ((-1, 'look_r'), (1, 'look_l')):
        stud(k, s * 25, 11, .31, .12, st, .02); stud(k, s * 25, 11, .25, .05, gl, .09); role(n, tuple(shape(s * 25, 11, k))); stud(k, s * 25, 11, .09, .012, gr, .118); role()
        for a in range(8): d = shape(s * 25, 11, k); q = d.normalized().to_track_quat('Z', 'Y'); ball(d * 1.085 + q @ Vector((.28 * math.cos(a * math.pi / 4), .28 * math.sin(a * math.pi / 4), 0)), .022, st)
        plate(k, [(s * 44, 30), (s * 60, 30), (s * 60, 24), (s * 44, 24)][::1] if s > 0 else [(-60, 30), (-44, 30), (-44, 24), (-60, 24)], st, off=.05, thick=.03)
        cyl((s * .5, -.98, -.62), .26, .34, st, (72, 0, s * 38)); cyl((s * .61, -1.12, -.67), .2, .06, BLK, (72, 0, s * 38))
    role('jaw'); cyl((0, -1.12, -.42), .27, .34, ru, (84, 0, 0)); cyl((0, -1.3, -.44), .23, .06, st, (84, 0, 0))
    for i in range(4): box((0, -1.34, -.56 + i * .08), (.16, .02, .018), BLK, bev=.01)
    role(); plate(k, [(-9, 6), (9, 6), (16, -20), (-16, -20)], ru, off=.02, thick=.08, rnd=.3)


# ------------------------------------------------ parts for "create your own"
#
# Every head is closed, hides a face by itself, and has its front at the same place, so all parts fit
# all heads: eyes around (+-.36, -.92, .2), the mouth around (0, -.93, -.45), hats from z = .72 up, above the
# eyebrows. A longer head stretches the hats that follow it closely (`FITTED` in recipe.rs).

def head_round(): core(dict(x=1.02, y=1.0, z=1.1, sq=1, taper=.04), M('f0b98c', .5, main=True)); ears('f0b98c')
def head_square(): box((0, 0, 0), (.96, .94, 1.02), M('f0b98c', .55, main=True), bev=.6, seg=10)
def head_long(): core(dict(x=1.0, y=1.0, z=1.32, sq=.85, taper=.12), M('f0b98c', .5, main=True)); ears('f0b98c')
def head_wide():
    m = M('f0b98c', .5, main=True); ball((0, 0, .1), (1.08, 1.0, 1.02), m); ball((0, -.08, -.42), (1.06, .92, .66), m)
def head_metal():
    m, d = M('8fa4b8', .3, .75, main=True), M('2a323c', .4, .6); core(dict(x=1.0, y=1.0, z=1.08, sq=.6, taper=0), m); tor((0, 0, -.9), .82, .09, d)
    for sx in (-1, 1): cyl((sx * 1.03, 0, .1), .24, .16, d, (0, 90, 0)); cyl((sx * 1.12, 0, .1), .12, .06, m, (0, 90, 0))
def head_furry():
    m = M('b98a5a', .95, bump=.9, scale=11, main=True); core(dict(x=1.05, y=1.0, z=1.08, sq=1, taper=0), m)
    for sx in (-1, 1): ball((sx * .72, .1, .86), (.3, .16, .3), m); ball((sx * .7, -.03, .86), (.18, .08, .18), M('f0c8a0', .8))
def ears(color):
    for sx in (-1, 1): ball((sx * 1.0, 0, .02), (.12, .17, .24), M(color, .5, main=True))


def brow_pair(z=.52, a=8, w=.2): brows(-.95, z, M('2a1c14', .7), a=a, w=w)
def eyes_big():
    look = M('3c78e8', .1, main=True)
    for sx, name in ((-1, 'eye_r'), (1, 'eye_l')):
        c = (sx * .37, -.9, .2); role(name, c); ball(c, (.28, .17, .32), W); role(name.replace('eye', 'iris'), c)
        ball((sx * .35, -1.02, .2), (.16, .08, .19), look); ball((sx * .35, -1.06, .2), (.09, .06, .11), K); ball((sx * .35 + .06, -1.11, .29), .035, M('ffffff', .1, glow=.6))
    brow_pair(.62)
def eyes_small():
    for sx, name in ((-1, 'eye_r'), (1, 'eye_l')):
        c = (sx * .34, -.95, .2); role(name, c); ball(c, (.12, .09, .16), M('15131a', .12, main=True)); ball((c[0] + .04, -1.03, .26), .03, M('ffffff', .1, glow=.6))
    brow_pair(.48, w=.16)
def eyes_sleepy():
    look = M('6a4a30', .1, main=True)
    for sx, name in ((-1, 'eye_r'), (1, 'eye_l')):
        c = (sx * .36, -.9, .17); role(name, c); ball(c, (.25, .15, .25), W); ball((c[0], -.89, .26), (.275, .185, .2), M('8a6a80', .6)); role(name.replace('eye', 'iris'), c)
        ball((sx * .35, -1.0, .1), (.13, .07, .12), look); ball((sx * .35, -1.035, .1), (.07, .05, .07), K)
    brow_pair(.52, -4)
def eyes_angry():
    look = M('e03030', .1, main=True)
    for sx, name in ((-1, 'eye_r'), (1, 'eye_l')):
        c = (sx * .36, -.9, .18); role(name, c); ball(c, (.26, .15, .2), W, (0, sx * -16, 0)); role(name.replace('eye', 'iris'), c)
        ball((sx * .33, -1.0, .17), (.11, .07, .13), look); ball((sx * .33, -1.035, .17), (.055, .05, .075), K)
    brows(-1.0, .43, M('2a1c14', .7), a=-20, w=.26)
def eyes_glow():
    dark, g = M('0c0e14', .15, 0, 1), M('4af0ff', .3, glow=1.8, main=True); box((0, -.9, .2), (.78, .12, .27), dark, bev=.11, seg=4)
    for sx, name in ((-1, 'eye_r'), (1, 'eye_l')): c = (sx * .35, -1.02, .2); role(name, c); box(c, (.2, .04, .12), g, bev=.035); role()
def eyes_one():
    c = (0, -.9, .24); role('eye_l', c); ball(c, (.42, .2, .42), W); role('iris_l', c)
    ball((0, -1.06, .24), (.21, .07, .23), M('7ad03a', .1, main=True)); ball((0, -1.1, .24), (.11, .05, .13), K); ball((.08, -1.14, .35), .045, M('ffffff', .1, glow=.6))
    role('brow_l', (0, -.86, .7)); box((0, -.86, .7), (.34, .07, .06), M('2a1c14', .7), bev=.05); role()


def mouth_simple(): mouth(-.93, -.45, .28, .18)
def mouth_grin():
    mouth(-.93, -.44, .42, .2, False, 'grin'); role('grin', (0, -.93, -.44)); box((0, -1.0, -.34), (.3, .04, .055), W, bev=.02); role()
def mouth_fangs():
    mouth(-.93, -.45, .34, .2, False); role('mouth', (0, -.93, -.45))
    for x in (-.2, .2): cyl((x, -1.01, -.37), .055, .16, M('fffdf0', .3), (180, 0, 0), top=.008, bev=0)
    role()
def mouth_small(): mouth(-.95, -.42, .13, .12, False)
def mouth_robot():
    d, g = M('0c0e14', .15, 0, 1), M('4af0ff', .3, glow=1.6); box((0, -.92, -.45), (.46, .08, .2), d, bev=.07); role('mouth', (0, -1.0, -.45))
    for i in range(6): box((-.3 + i * .12, -1.0, -.45), (.035, .03, .12), g, bev=.012)
    role()
def mouth_beak():
    y = M('f5a020', .4); cyl((0, -1.05, -.28), .24, .42, y, (102, 0, 0), top=.04); role('jaw'); cyl((0, -.98, -.42), .18, .28, y, (92, 0, 0), top=.04); role()


def dome(mats, front, back, top=1.42, x=1.1, y=1.1, n=72, h=12, cut=6):
    """A cap that sits higher in front than behind, made of `cut` panels with seams between them."""
    def at(a, t): rim = (front + back) / 2 + (front - back) / 2 * math.cos(a); c = max(0, math.cos(t)) ** .72; return Vector((x * c * math.sin(a), -y * c * math.cos(a), rim + (top - rim) * math.sin(t)))
    for s in range(cut):
        w = n // cut; vs = [at(R(360 / n * (s * w + i)), R(90 * j / h)) for j in range(h + 1) for i in range(w + 1)]
        surface(vs, [(j * (w + 1) + i, j * (w + 1) + i + 1, (j + 1) * (w + 1) + i + 1, (j + 1) * (w + 1) + i) for j in range(h) for i in range(w)], mats[s % len(mats)], .03)
    return at
def tube(pts, r, m, closed=False, flat=None, n=10):
    """A smooth band along `pts`; `flat` makes it that wide along y instead of round."""
    vs, fs, k = [], [], len(pts)
    for i, p in enumerate(pts):
        a, b = (pts[i - 1], pts[(i + 1) % k]) if closed else (pts[max(0, i - 1)], pts[min(k - 1, i + 1)])
        d = (b - a).normalized(); side = Vector((0, 1, 0)) if flat else d.cross(Vector((0, 0, 1)) if abs(d.z) < .9 else Vector((0, 1, 0))).normalized(); up = side.cross(d).normalized()
        for j in range(n): q = 2 * math.pi * j / n; f = lambda v: math.copysign(abs(v) ** (.5 if flat else 1), v); vs.append(p + side * f(math.cos(q)) * (flat or r) + up * f(math.sin(q)) * r)
    for i in range(k if closed else k - 1):
        for j in range(n): a, b, c = i * n, ((i + 1) % k) * n, (j + 1) % n; fs.append((a + j, a + c, b + c, b + j))
    if not closed: fs += [tuple(range(n))[::-1], tuple(range((k - 1) * n, k * n))]
    o = surface(vs, fs, m); import bmesh
    b = bmesh.new(); b.from_mesh(o.data); bmesh.ops.recalc_face_normals(b, faces=b.faces); b.to_mesh(o.data); b.free(); return o
def rim(at, r, m): tube([at(R(5 * i), 0) for i in range(72)], r, m, True)
def hat_cap():
    c, d = M('d8293a', .7, main=True), M('7a1420', .75); at = dome([c], .76, .34); rim(at, .03, c); ball((0, 0, 1.45), (.09, .09, .045), c)
    for i in range(6): tube([at(R(60 * i), R(90 * j / 14)) * 1.028 for j in range(14)], .012, d)
    for i in range(6): p = at(R(60 * i + 30), R(50)); ball(p * 1.03, .028, d)
    # The visor: starts under the front panels, reaches forward and curves down at the sides.
    def visor(m, lift, inset):
        vs, nx, ny = [], 32, 10
        for j in range(ny + 1):
            for i in range(nx + 1): u = 2 * i / nx - 1; v = j / ny; p = at(R(62 * u), 0); e = max(0, 1 - abs(u) ** 2.6) ** .6; vs.append((p.x * (.98 + .03 * v * e), p.y * .98 - v * (.74 - inset) * e, p.z + lift * e - v * e * (.03 + .24 * abs(u) ** 1.5)))
        surface(vs, [(j * (nx + 1) + i, (j + 1) * (nx + 1) + i, (j + 1) * (nx + 1) + i + 1, j * (nx + 1) + i + 1) for j in range(ny) for i in range(nx)], m, .045)
    visor(c, 0, 0); visor(d, -.03, .03)
def hat_propeller():
    r, y, b = M('d8293a', .6, main=True), M('ffd23c', .6), M('3c78e8', .5); at = dome([r, y], .76, .44, cut=8); rim(at, .055, r); cyl((0, 0, 1.52), .04, .26, b); ball((0, 0, 1.68), .08, y)
    for sx in (-1, 1): ball((sx * .36, 0, 1.68), (.34, .12, .035), b, (sx * 18, 0, 0))
def hat_top():
    c, b = M('1c1a24', .5, main=True), M('d8293a', .5); cyl((0, 0, .8), 1.4, .07, c); tube([Vector((1.4 * math.sin(R(5 * i)), -1.4 * math.cos(R(5 * i)), .8 + .04 * math.sin(R(5 * i)) ** 2)) for i in range(72)], .05, c, True); cyl((0, 0, 1.36), .92, 1.1, c, top=1.0); cyl((0, 0, .95), .945, .22, b)
def hat_crown():
    g, v = M('ffc53a', .22, .95, main=True), M('a01c3a', .85); tor((0, 0, .83), .95, .07, g); cyl((0, 0, .95), .95, .26, g, top=.98); tor((0, 0, 1.08), .98, .035, g)
    # Velvet inside, so that it sits on the head instead of around it.
    ball((0, 0, .95), (.93, .93, .45), v)
    for i in range(9): a = R(i * 40); p = (.98 * math.sin(a), -.98 * math.cos(a)); cyl((p[0], p[1], 1.25), .17, .4, g, top=.02); ball((p[0] * 1.01, p[1] * 1.01, 1.47), .07, M(('e0304a', '3c78e8', '38c070')[i % 3], .1, 0, 1)); ball((p[0] * 1.02, p[1] * 1.02, .95), .055, M('ffffff', .1, 0, 1))
def hat_party():
    c = M('8a5cf0', .5, main=True); cyl((0, 0, 1.36), .66, 1.2, c, top=.03); ball((0, 0, 1.98), .15, M('ffd23c', .8))
    for i in range(14): t = i / 14; a = R(i * 137.5); r = .66 * (1 - t) + .03 * t; ball((r * math.sin(a), -r * math.cos(a), .82 + t * 1.08), .06, M(('ffd23c', '59d8ff', 'ff7ab0')[i % 3], .5))
def hat_headphones():
    c, d = M('30343e', .35, .2, 1, main=True), M('14161a', .8); arc = lambda x, z, most, n=48: [Vector((x * math.sin(R(-most + 2 * most * i / n)), 0, .08 + z * math.cos(R(-most + 2 * most * i / n)))) for i in range(n + 1)]
    # The padding rests on the head.
    tube(arc(1.2, 1.17, 88), .035, c, flat=.15); tube(arc(1.13, 1.1, 48), .05, d, flat=.13)
    for sx in (-1, 1):
        box((sx * 1.21, 0, .3), (.045, .1, .22), M('b8bec8', .3, .8), bev=.03); ball((sx * 1.08, 0, .06), (.13, .34, .38), d); cyl((sx * 1.2, 0, .06), .31, .16, c, (0, 90, 0), bev=.06); cyl((sx * 1.29, 0, .06), .13, .04, M('4af0ff', .3, glow=1.3), (0, 90, 0))
def hat_horns():
    m = M('f2e4c4', .4, main=True)
    for sx in (-1, 1):
        last = None
        for i in range(7):
            t = i / 6; p = Vector((sx * (.62 + .42 * math.sin(t * 1.9)), -.05, .84 + t * .72)); r = .2 * (1 - t) + .025
            if last: d = p - last[0]; cyl((p + last[0]) / 2, last[1], d.length, m, [math.degrees(x) for x in d.to_track_quat('Z', 'Y').to_euler()], top=r, bev=0)
            ball(p, r, m); last = (p, r)
def hat_ears():
    f = M('6e7690', .65, main=True)
    for sx in (-1, 1): cyl((sx * .62, .05, 1.02), .42, .75, f, (0, sx * 18, 0), top=.04); cyl((sx * .61, -.14, .97), .27, .5, M('f090a0', .5), (8, sx * 18, 0), top=.03)
def hat_mohawk():
    # Tufts of hair in one row, from the forehead to the neck, leaning back.
    c, d = M('ff4a9a', .7, main=True), M('d8307c', .75)
    for i in range(22):
        a = R(-38 + i * 7.2); n = Vector((0, math.sin(a), math.cos(a))); p = Vector((0, .98 * n.y, 1.06 * n.z)); up = (n + Vector((0, .35, 0))).normalized(); l = .62 * (.72 + .28 * math.sin(math.pi * min(1, i / 16))) * (1 if i % 2 else .86)
        o = cyl(p + up * l * .42, .2, l, d if i % 3 == 2 else c, [math.degrees(q) for q in up.to_track_quat('Z', 'X').to_euler()], top=.03, bev=0); o.scale = (1, .55, 1)
    tube([Vector((0, .97 * math.sin(R(-44 + 6 * i)), 1.08 * math.cos(R(-44 + 6 * i)))) for i in range(27)], .11, c)


def extra_glasses():
    f, g = M('15131a', .2, 0, 1, main=True), M('15131a', .2, 0, 1)
    for sx in (-1, 1): tor((sx * .37, -1.12, .2), .3, .045, f, (90, 0, 0)); cyl((sx * .86, -.6, .24), .035, 1.0, f, (90, 0, sx * -20))
    cyl((0, -1.13, .24), .035, .2, f, (0, 90, 0))
def extra_shades():
    f = M('101014', .06, .3, 1, main=True)
    for sx in (-1, 1): box((sx * .37, -1.12, .2), (.31, .05, .2), f, (0, 0, sx * 8), .08); cyl((sx * .86, -.6, .28), .035, 1.0, f, (90, 0, sx * -20))
    box((0, -1.13, .3), (.14, .035, .04), f, bev=.02)
def extra_moustache():
    m = M('4a2c18', .85, bump=.5, scale=9, main=True)
    for sx in (-1, 1): ball((sx * .2, -1.04, -.23), (.24, .1, .1), m, (0, sx * 12, 0)); ball((sx * .44, -.97, -.19), (.14, .07, .06), m, (0, sx * -28, 0))
def extra_beard():
    m = M('4a2c18', .85, bump=.6, scale=9, main=True)
    for a in range(-84, 85, 12):
        for t in range(3): z = -.36 - t * .26; s = max(0, 1 - abs(a) / 150); r = math.sqrt(max(0, 1 - (z / 1.25) ** 2)) * (1 + .12 * math.sin(R(2 * a)) ** 2); ball((1.0 * r * math.sin(R(a)), -.94 * r * math.cos(R(a)), z - .16 * s - (.12 if abs(a) < 30 else 0)), (.2, .17, .22), m)
def extra_clown(): ball((0, -1.08, -.06), .2, M('e8283c', .2, 0, 1, main=True))
def extra_patch():
    m = M('16141a', .6, main=True); ball((.37, -1.02, .2), (.32, .12, .33), m); rect(dict(x=1.1, y=1.04, z=1.14, sq=1, taper=0), (-179.9, 179.9), (17, 20), m, off=.0, thick=.03, rnd=0)
def extra_blush():
    for sx in (-1, 1): ball((sx * .58, -.83, -.12), (.17, .07, .1), M('f07888', .6, main=True), (0, 0, sx * 30))
def extra_bandana():
    c = M('d8293a', .7, main=True); plate(dict(x=1.18, y=1.14, z=1.36, sq=.6, taper=.18), [(-95, -2), (95, -2), (70, -84), (-70, -84)], c, off=.0, thick=.05, rnd=.12)


PARTS = [f for n, f in list(globals().items()) if n.split('_')[0] in ('head', 'eyes', 'mouth', 'hat', 'extra') and '_' in n]


STYLES = {'cartoon': [knight, soldier, ninja, zombie, racer, robot, alien, block, pirate, wizard, santa, cat, pumpkin, toast], 'realistic': [crusader, trooper, helmet, survivor]}


def export(f):
    global ITEMS
    ITEMS = []; role(); f(); groups = {}
    for o, r, p in ITEMS: groups.setdefault((r, o.data.materials[0].name), (p, []))[1].append(o)
    made = []; dg = bpy.context.evaluated_depsgraph_get()
    for (r, mat), (pivot, objs) in groups.items():
        # Parts sharing a role move around one point.
        out = []
        for o in objs:
            me = bpy.data.meshes.new_from_object(o.evaluated_get(dg)); me.transform(Matrix.Translation(-Vector(pivot)) @ o.matrix_world); n = bpy.data.objects.new('x', me); bpy.context.scene.collection.objects.link(n); out.append(n)
        bpy.ops.object.select_all(action='DESELECT')
        for n in out: n.select_set(True)
        bpy.context.view_layer.objects.active = out[0]
        if len(out) > 1: bpy.ops.object.join()
        o = bpy.context.view_layer.objects.active; o.name = r + '|' + mat; o.location = pivot; made.append(o)
    for o, _, _ in ITEMS: bpy.data.objects.remove(o)
    bpy.ops.object.select_all(action='DESELECT')
    for o in made: o.select_set(True)
    folder = os.path.join(os.path.dirname(OUT), 'parts') if f in PARTS else OUT; os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, f.__name__ + '.glb')
    bpy.ops.export_scene.gltf(filepath=path, export_format='GLB', use_selection=True, export_extras=True, export_yup=True, export_texcoords=False, export_animations=False, export_skins=False, export_morph=False)
    print('BUILT %-10s %6d triangles %5d KB' % (f.__name__, sum(sum(len(p.vertices) - 2 for p in o.data.polygons) for o in made), os.path.getsize(path) // 1024))
    for o in made: bpy.data.objects.remove(o)


for o in list(bpy.data.objects): bpy.data.objects.remove(o)
os.makedirs(OUT, exist_ok=True)
for fs in [*STYLES.values(), PARTS]:
    for f in fs:
        if not ONLY or f.__name__ in ONLY: bpy.context.view_layer.update(); export(f)
