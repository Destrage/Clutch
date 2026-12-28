# Realistic-style drafts: hard-surface heads made of panels that follow one head shape.
import bpy, math, sys, glob, os
from mathutils import Vector
OUT = sys.argv[sys.argv.index("--") + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene; R = math.radians
def mat(name, hexc, rough, metal=0, coat=0, glow=0, wear=None, bump=0, scale=6):
    c = [((int(hexc[i:i+2], 16) / 255) ** 2.2) for i in (0, 2, 4)] + [1]
    m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; L = nt.links
    b = next(n for n in nt.nodes if n.type == 'BSDF_PRINCIPLED'); I = b.inputs
    I['Base Color'].default_value = c; I['Metallic'].default_value = metal; I['Roughness'].default_value = rough; I['Coat Weight'].default_value = coat; I['Coat Roughness'].default_value = .04
    if glow: I['Emission Color'].default_value = c; I['Emission Strength'].default_value = glow; return m
    co = nt.nodes.new('ShaderNodeTexCoord'); n = nt.nodes.new('ShaderNodeTexNoise'); n.inputs['Scale'].default_value = scale; n.inputs['Detail'].default_value = 10; L.new(co.outputs['Object'], n.inputs['Vector'])
    r = nt.nodes.new('ShaderNodeMapRange'); r.inputs['From Min'].default_value = .3; r.inputs['From Max'].default_value = .7; r.inputs['To Min'].default_value = max(rough - .1, .02); r.inputs['To Max'].default_value = rough + .16
    L.new(n.outputs[0], r.inputs['Value']); L.new(r.outputs[0], I['Roughness'])
    if wear:
        w = nt.nodes.new('ShaderNodeTexNoise'); w.inputs['Scale'].default_value = 3.2; w.inputs['Detail'].default_value = 14; w.inputs['Roughness'].default_value = .72; L.new(co.outputs['Object'], w.inputs['Vector'])
        k = nt.nodes.new('ShaderNodeMapRange'); k.inputs['From Min'].default_value = .57; k.inputs['From Max'].default_value = .66; L.new(w.outputs[0], k.inputs['Value'])
        x = nt.nodes.new('ShaderNodeMix'); x.data_type = 'RGBA'; wc = [((int(wear[i:i+2], 16) / 255) ** 2.2) for i in (0, 2, 4)] + [1]
        cs = [s for s in x.inputs if s.type == 'RGBA']; cs[0].default_value = c; cs[1].default_value = wc; L.new(k.outputs[0], x.inputs[0]); L.new(next(s for s in x.outputs if s.type == 'RGBA'), I['Base Color'])
    if bump:
        u = nt.nodes.new('ShaderNodeBump'); u.inputs['Strength'].default_value = bump; u.inputs['Distance'].default_value = .03; L.new(n.outputs[0], u.inputs['Height']); L.new(u.outputs[0], I['Normal'])
    return m
def shape(lon, lat, k):
    """Point on the head: lon 0 = front, lat 0 = middle (degrees)."""
    a, b = R(lon), R(lat); cb = math.copysign(abs(math.cos(b)) ** k['sq'], math.cos(b)); z = math.sin(b)
    jaw = 1 - k['taper'] * max(0, -z) ** 1.5
    return Vector((k['x'] * cb * math.sin(a) * jaw, -k['y'] * cb * math.cos(a) * (1 - k['taper'] * .35 * max(0, -z)), k['z'] * z))
def mesh(vs, fs, m, thick=0, bev=0, sub=0):
    me = bpy.data.meshes.new('m'); me.from_pydata(vs, [], fs); me.update(); o = bpy.data.objects.new('o', me); sc.collection.objects.link(o); me.materials.append(m)
    for p in me.polygons: p.use_smooth = True
    if thick: s = o.modifiers.new('s', 'SOLIDIFY'); s.thickness = thick; s.offset = 1
    if bev: b = o.modifiers.new('b', 'BEVEL'); b.width = bev; b.segments = 4; b.limit_method = 'ANGLE'; b.angle_limit = R(50)
    if bev: w = o.modifiers.new('w', 'WEIGHTED_NORMAL'); w.keep_sharp = True
    return o
def panel(k, lon, lat, m, off=0, thick=.05, pts=None, n=44, rnd=.25, bev=.014):
    """A plate on the head; `pts` = 4 corners (lon,lat) TL TR BR BL, else a rectangle."""
    q = pts or [(lon[0], lat[1]), (lon[1], lat[1]), (lon[1], lat[0]), (lon[0], lat[0])]; vs = []; fs = []
    for j in range(n + 1):
        for i in range(n + 1):
            u, v = 2 * i / n - 1, 2 * j / n - 1
            uu = u * (1 - rnd * (1 - math.sqrt(max(0, 1 - v * v / 2)))); vv = v * (1 - rnd * (1 - math.sqrt(max(0, 1 - u * u / 2))))
            s, t = (uu + 1) / 2, (vv + 1) / 2
            lo = (q[0][0] * (1 - s) + q[1][0] * s) * t + (q[3][0] * (1 - s) + q[2][0] * s) * (1 - t); la = (q[0][1] * (1 - s) + q[1][1] * s) * t + (q[3][1] * (1 - s) + q[2][1] * s) * (1 - t)
            p = shape(lo, la, k); vs.append(p + p.normalized() * off)
    for j in range(n):
        for i in range(n): a = j * (n + 1) + i; fs.append((a, a + 1, a + n + 2, a + n + 1))
    return mesh(vs, fs, m, thick, bev)
def both(k, pts, m, **a): return [panel(k, None, None, m, pts=[(s * x, y) for x, y in (pts if s > 0 else [pts[1], pts[0], pts[3], pts[2]])], **a) for s in (1, -1)]
def core(k, m, sc_=.985):
    n, h = 96, 64; vs = [shape(360 * i / n, -89.9 + 179.8 * j / h, k) * sc_ for j in range(h + 1) for i in range(n)]
    return mesh(vs, [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(h) for i in range(n)], m)
def disc(p, rad, h, m, rot=(0, 90, 0), bev=.02):
    bpy.ops.mesh.primitive_cylinder_add(vertices=72, radius=rad, depth=h, location=p, rotation=[R(a) for a in rot]); o = bpy.context.object; o.data.materials.append(m)
    b = o.modifiers.new('b', 'BEVEL'); b.width = bev; b.segments = 4; b.limit_method = 'ANGLE'; bpy.ops.object.shade_smooth_by_angle(angle=R(40)); return o
def on(k, lon, lat, rad, h, m, off=0):
    p = shape(lon, lat, k); d = p.normalized(); e = d.to_track_quat('Z', 'Y').to_euler(); return disc(p + d * off, rad, h, m, [math.degrees(a) for a in e], min(rad, h) * .3)
BLK, RUB = mat('black', '08090b', .5), mat('rubber', '15171a', .75, bump=.3, scale=60)
def knight():
    k = dict(x=.9, y=1.0, z=1.25, sq=.42, taper=.12)
    st = mat('steel', '9aa0a8', .3, 1, wear='4a4038', bump=.35, scale=5); br = mat('brass', 'b98a3a', .3, 1, wear='5a3c18', bump=.2); core(k, BLK, .95)
    panel(k, (-179.9, 179.9), (16, 89), st, thick=.05, n=120, rnd=0); panel(k, (-179.9, 179.9), (-62, 4), st, thick=.05, n=120, rnd=0)
    both(k, [(62, 17), (180, 17), (180, 3), (62, 3)], st, rnd=0); panel(k, (-7, 7), (-58, 40), br, off=.05, thick=.035, rnd=.1); both(k, [(5, 27), (72, 21), (72, 15), (5, 18)], br, off=.05, thick=.035, rnd=.1); both(k, [(5, 3), (72, 5), (72, -1), (5, -5)], br, off=.05, thick=.035, rnd=.1)
    for s in (-1, 1):
        for r in range(4):
            for c in range(4 - r % 2): on(k, s * (17 + c * 9 + (r % 2) * 4.5), -14 - r * 8, .026, .03, BLK, .045)
        for t in range(5): on(k, s * (14 + t * 13), 23.5 - t * 1.2, .024, .04, br, .09)
    for t in range(28): on(k, t * 360 / 28, -56, .024, .04, st, .06)
def soldier():
    k = dict(x=.92, y=1.05, z=1.12, sq=.8, taper=.3)
    pt = mat('paint', '4a5460', .42, .3, wear='8d9298', bump=.12, scale=30); dk = mat('dark', '1d2126', .5, .5, bump=.15, scale=40); vz = mat('visor', '3a0d08', .05, .75, 1); am = mat('amber', 'ff8a1e', .3, glow=6); core(k, dk, .97)
    panel(k, None, None, vz, pts=[(-58, 24), (58, 24), (40, -8), (-40, -8)], off=-.01, thick=.05, n=70)
    panel(k, (-15, 15), (31, 86), pt, off=.02, thick=.07, rnd=.05); both(k, [(19, 86), (88, 86), (76, 28), (17, 31)], pt, thick=.07, rnd=.08); both(k, [(92, 86), (178, 86), (178, 26), (80, 28)], pt, thick=.06, rnd=.05)
    both(k, [(66, 22), (108, 22), (104, -34), (49, -14)], pt, thick=.08); both(k, [(112, 22), (178, 22), (178, -42), (108, -36)], pt, thick=.05, rnd=.08); both(k, [(17, -14), (45, -15), (60, -50), (24, -56)], pt, off=.03, thick=.08); panel(k, (-13, 13), (-54, -13), dk, off=.05, thick=.09)
    for i in range(4): panel(k, (-9, 9), (-46 + i * 8, -43 + i * 8), BLK, off=.135, thick=.012, rnd=.05, n=10, bev=.003)
    for s in (-1, 1): disc((s * .97, .0, .02), .25, .16, dk); disc((s * 1.06, 0, .02), .16, .06, pt); disc((s * 1.1, 0, .02), .05, .03, am); on(k, s * 38, -34, .1, .09, dk, .12); on(k, s * 38, -34, .065, .02, BLK, .17)
    both(k, [(24, 38), (50, 37), (50, 34), (24, 35)], am, off=.075, thick=.012, n=14, bev=.003)
def racer():
    k = dict(x=.93, y=1.12, z=1.08, sq=.86, taper=.14)
    wh = mat('gloss white', 'e9ebee', .12, 0, 1); bl = mat('gloss blue', '0b3fae', .12, .2, 1); og = mat('gloss orange', 'ff5a12', .14, 0, 1); vz = mat('smoke visor', '0b0d14', .03, .6, 1); cf = mat('carbon', '16181b', .3, .3, 1, bump=.5, scale=70); core(k, RUB, .96)
    panel(k, (-179.9, 179.9), (29, 89.5), wh, n=130, rnd=0); both(k, [(83, 30), (179.9, 30), (179.9, -48), (83, -48)], wh, rnd=0); panel(k, (-84, 84), (-52, -12), wh, n=90, rnd=0, thick=.06)
    panel(k, (-80, 80), (-9, 30), vz, off=.02, thick=.05, n=90, rnd=.12); panel(k, (-79, 79), (25.5, 30.5), og, off=.075, thick=.008, n=70, rnd=.02, bev=.002)
    panel(k, None, None, bl, pts=[(-9, 88), (9, 88), (12, 32), (-12, 32)], off=.055, thick=.005, rnd=0, bev=0); both(k, [(15, 88), (24, 88), (25, 32), (17, 32)], og, off=.055, thick=.005, rnd=0, bev=0); both(k, [(30, -14), (112, 6), (112, -14), (22, -40)], bl, off=.062, thick=.005, rnd=0, bev=0); both(k, [(24, -44), (112, -18), (112, -24), (24, -49)], og, off=.062, thick=.005, rnd=0, bev=0)
    panel(k, (-15, 15), (-38, -25), cf, off=.06, thick=.03)
    for i in range(3): panel(k, (-11, 11), (-36 + i * 3.6, -34.2 + i * 3.6), BLK, off=.09, thick=.008, n=10, rnd=.1, bev=.002)
    for s in (-1, 1): p = shape(s * 84, 9, k); disc(p * 1.05, .15, .09, cf); disc(p * 1.1, .07, .05, og)
    panel(k, (-26, 26), (62, 74), cf, off=.055, thick=.05)
def android():
    k = dict(x=.82, y=.98, z=1.2, sq=.95, taper=.34)
    ce = mat('ceramic', 'd9dcdf', .22, 0, .8, wear='b9b4ac', bump=.05); gm = mat('gunmetal', '2b2f35', .3, 1, bump=.2, scale=40); cu = mat('copper', 'b5683a', .28, 1); cy = mat('eye', '39d5ff', .2, glow=9); core(k, gm, .93)
    panel(k, None, None, ce, pts=[(-34, 84), (34, 84), (52, 22), (-52, 22)], thick=.06, rnd=.12); both(k, [(40, 84), (100, 84), (100, 14), (57, 21)], ce, thick=.05, rnd=.1); both(k, [(104, 84), (178, 84), (178, -20), (104, 14)], ce, thick=.05, rnd=.06)
    both(k, [(12, 1), (56, 13), (66, -22), (22, -30)], ce, off=.02, thick=.06, rnd=.3); panel(k, None, None, ce, pts=[(-7, 18), (7, 18), (11, -18), (-11, -18)], off=.05, thick=.08, rnd=.3); panel(k, None, None, ce, pts=[(-20, -39), (20, -39), (24, -66), (-24, -66)], off=.02, thick=.07, rnd=.3); both(k, [(30, -35), (70, -26), (76, -52), (32, -62)], ce, thick=.06, rnd=.25)
    for s in (-1, 1): on(k, s * 25, 9.5, .15, .1, BLK, -.03); on(k, s * 25, 9.5, .1, .04, gm, .03); on(k, s * 25, 9.5, .062, .03, cy, .05); disc((s * .84, 0, .03), .22, .16, gm); disc((s * .93, 0, .03), .14, .05, cu); disc((s * .96, 0, .03), .05, .04, cy)
    for i in range(7): panel(k, (-15 + i * 4.6, -12.6 + i * 4.6), (-36, -28), cu, off=.0, thick=.03, n=8, bev=.004)
    panel(k, (-1.2, 1.2), (30, 74), cy, off=.055, thick=.01, n=20, rnd=0, bev=.002)
for i, f in enumerate([knight, soldier, racer, android]):
    before = set(bpy.data.objects); f(); piv = bpy.data.objects.new('p', None); sc.collection.objects.link(piv)
    for o in set(bpy.data.objects) - before - {piv}: o.parent = piv
    piv.rotation_euler = (0, 0, R(-24 if i % 2 else 24)); piv.location = ((i - 1.5) * 2.65, 0, 0)
def light(p, e, s, c):
    l = bpy.data.lights.new('l', 'AREA'); l.energy = e; l.size = s; l.color = c; o = bpy.data.objects.new('l', l); o.location = p; o.rotation_euler = (-Vector(p)).to_track_quat('-Z', 'Y').to_euler(); sc.collection.objects.link(o)
light((-6, -8, 7), 900, 4, (1, .95, .88)); light((8, -6, 1), 350, 4, (.7, .82, 1)); light((0, 7, 6), 1500, 7, (.65, .75, 1))
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; nt = w.node_tree; bg = next(n for n in nt.nodes if n.type == 'BACKGROUND'); bg.inputs[1].default_value = .75
h = glob.glob(os.path.join(bpy.utils.resource_path('LOCAL'), 'datafiles', 'studiolights', 'world', 'studio.*'))
if h:
    e = nt.nodes.new('ShaderNodeTexEnvironment'); e.image = bpy.data.images.load(h[0]); lp = nt.nodes.new('ShaderNodeLightPath'); mx = nt.nodes.new('ShaderNodeMix'); mx.data_type = 'RGBA'; cs = [s for s in mx.inputs if s.type == 'RGBA']; cs[1].default_value = (.03, .033, .045, 1)
    nt.links.new(lp.outputs['Is Camera Ray'], mx.inputs[0]); nt.links.new(e.outputs[0], cs[0]); nt.links.new(next(s for s in mx.outputs if s.type == 'RGBA'), bg.inputs[0])
print('environment', h)
c = bpy.data.cameras.new('c'); c.lens = 85; co = bpy.data.objects.new('c', c); co.location = (0, -26, 1.2); co.rotation_euler = (R(87.4), 0, 0); sc.collection.objects.link(co); sc.camera = co
sc.render.engine = 'BLENDER_EEVEE'; sc.eevee.taa_render_samples = 64; sc.eevee.use_raytracing = True; sc.render.resolution_x = 2000; sc.render.resolution_y = 660; sc.view_settings.view_transform = 'AgX'; sc.view_settings.look = 'AgX - Medium High Contrast'; sc.render.filepath = OUT; bpy.ops.render.render(write_still=True)
