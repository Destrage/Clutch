import bpy, math, sys
from mathutils import Vector
OUT = sys.argv[sys.argv.index("--") + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
mats = {}
def M(hexc, rough=.45, metal=0, glow=0):
    k = (hexc, rough, metal, glow)
    if k not in mats:
        c = [((int(hexc[i:i+2], 16) / 255) ** 2.2) for i in (0, 2, 4)] + [1]
        m = bpy.data.materials.new(hexc); m.use_nodes = True
        b = next(n for n in m.node_tree.nodes if n.type == 'BSDF_PRINCIPLED')
        b.inputs['Base Color'].default_value = c; b.inputs['Roughness'].default_value = rough; b.inputs['Metallic'].default_value = metal
        if glow: b.inputs['Emission Color'].default_value = c; b.inputs['Emission Strength'].default_value = glow
        mats[k] = m
    return mats[k]
ORG = Vector((0, 0, 0))
def fin(m, s, r, smooth=True):
    o = bpy.context.object; o.scale = s; o.rotation_euler = [math.radians(a) for a in r]; o.data.materials.append(m)
    if smooth: bpy.ops.object.shade_smooth()
    return o
def ball(p, s, m, r=(0, 0, 0)):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=48, ring_count=32, location=ORG + Vector(p)); return fin(m, s if hasattr(s, '__len__') else (s,) * 3, r)
def box(p, s, m, r=(0, 0, 0), bev=.12):
    bpy.ops.mesh.primitive_cube_add(size=2, location=ORG + Vector(p)); o = fin(m, s, r, False)
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    b = o.modifiers.new('b', 'BEVEL'); b.width = bev; b.segments = 5; bpy.ops.object.shade_smooth(); return o
def cyl(p, rad, h, m, r=(0, 0, 0), top=None, bev=.04):
    bpy.ops.mesh.primitive_cone_add(vertices=64, radius1=rad, radius2=rad if top is None else top, depth=h, location=ORG + Vector(p)); o = fin(m, (1, 1, 1), r, False)
    if bev: b = o.modifiers.new('b', 'BEVEL'); b.width = bev; b.segments = 4; b.limit_method = 'ANGLE'
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(40)); return o
def tor(p, a, b, m, r=(0, 0, 0), s=(1, 1, 1)):
    bpy.ops.mesh.primitive_torus_add(major_radius=a, minor_radius=b, major_segments=64, minor_segments=20, location=ORG + Vector(p)); return fin(m, s, r)
W, K = M('ffffff', .15), M('15131a', .12)
def eyes(y, z, dx=.36, s=.25, iris='15131a', lid=None, white=W):
    for sx in (-1, 1):
        ball((sx * dx, y, z), (s, s * .55, s * 1.15), white)
        ball((sx * dx * .94, y - s * .38, z), (s * .56, s * .3, s * .68), M(iris, .1))
        ball((sx * dx * .94, y - s * .53, z), (s * .32, s * .2, s * .42), K)
        ball((sx * dx * .94 + s * .2, y - s * .72, z + s * .28), s * .12, M('ffffff', .1, 0, 2))
        if lid: ball((sx * dx, y + .015, z + s * .42), (s * 1.12, s * .68, s * .9), lid, (0, sx * 12, 0))
def mouth(y, z, w=.3, h=.17, teeth=True):
    ball((0, y, z), (w, .09, h), M('4a1020', .5)); ball((0, y - .05, z - h * .45), (w * .55, .06, h * .42), M('f0607a', .4))
    if teeth: box((0, y - .06, z + h * .62), (w * .55, .04, h * .2), W, bev=.03)
def brows(y, z, m, dx=.36, a=12, w=.22):
    for sx in (-1, 1): box((sx * dx, y, z), (w, .06, .055), m, (0, sx * a, 0), .05)
def knight():
    st, dk, au, rd = M('aab4c4', .28, .9), M('0a0b10', .6), M('e8b23a', .25, .9), M('d8293a', .55)
    ball((0, 0, .15), (.98, 1.02, 1.05), st); cyl((0, 0, -.45), .97, 1.1, st, top=.98); tor((0, 0, -1), .97, .08, au)
    box((0, -.9, .22), (.72, .16, .13), dk, bev=.08); eyes(-1.02, .22, .34, .12, '59d8ff', white=M('59d8ff', .3, 0, 5))
    box((0, -1.02, -.25), (.07, .1, .75), au, bev=.05); box((0, -.97, .43), (.8, .13, .07), au, bev=.05)
    for sx in (-1, 1):
        for i in range(3): box((sx * .36, -.98, -.2 - i * .18), (.17, .05, .035), dk, bev=.03)
        cyl((sx * .99, 0, .15), .2, .14, au, (0, 90, 0))
    for i in range(7): t = i / 6; ball((0, -.35 + t * 1.45, 1.25 + math.sin(t * 2.6) * .45 - t * .35), (.16, .3, .33 - .1 * t), rd)
def soldier():
    g, d, v = M('566273', .45, .3), M('23282e', .5, .4), M('2a1030', .05, .7)
    ball((0, 0, .1), (1.02, 1.05, 1.08), g); ball((0, -.32, .1), (.85, .83, .56), v); tor((0, -.62, .1), .76, .09, d, (90, 0, 0), (1.06, .74, 1))
    box((0, -.82, -.68), (.42, .3, .24), d, bev=.12)
    for sx in (-1, 1): cyl((sx * .48, -.98, -.72), .2, .3, d, (90, 0, 0)); cyl((sx * 1.02, 0, .1), .32, .2, d, (0, 90, 0)); cyl((sx * 1.13, 0, .1), .15, .08, M('ff9d2e', .3, 0, 3), (0, 90, 0))
    box((0, 0, 1.12), (.16, .75, .1), d, bev=.08); cyl((.95, .1, .95), .03, .9, d); ball((.95, .1, 1.42), .07, M('ff4040', .3, 0, 5))
def ninja():
    c, s, r = M('2a2f4a', .8), M('f0b98c', .5), M('e0304a', .6)
    ball((0, 0, 0), (1, .98, 1.08), c); ball((0, -.25, .14), (.82, .78, .33), s); eyes(-.95, .14, .34, .19, '5a3520'); brows(-1.06, .4, M('1c1512'), a=20)
    tor((0, 0, .56), .86, .1, r, s=(1, 1, 1.7)); box((0, -.93, .57), (.3, .05, .14), M('c8d0dc', .25, .9), bev=.05)
    for sx in (-1, 1): box((.55 + sx * .16, .95, .42 - sx * .1), (.42, .05, .1), r, (0, 25 + sx * 14, 30), .04)
    ball((0, -.55, -.42), (.7, .52, .42), c)
def zombie():
    s, d = M('8fbf6a', .6), M('5c8246', .7)
    ball((0, 0, .15), (.98, .95, 1), s); ball((0, -.18, -.5), (.72, .72, .55), s); ball((.42, -.35, .78), (.38, .4, .3), M('e88aa0', .35)); tor((.42, -.42, .72), .38, .05, M('a03045', .5), (28, 20, 0))
    for i in range(3): tor((.42, -.45, .86 + i * .05), .12 + i * .06, .045, M('d06a86', .35), (35 + i * 15, 20 + i * 20, 0))
    ball((-.38, -.86, .22), (.3, .18, .32), W); ball((-.38, -1.02, .22), .1, M('d02020', .2)); ball((.38, -.85, .18), (.22, .16, .22), M('fff2a0', .2)); ball((.38, -.99, .16), .06, K)
    for sx, z in ((-1, .22), (1, .18)): tor((sx * .38, -.84, z), .29 if sx < 0 else .23, .055, d, (90, 0, 0))
    mouth(-.88, -.5, .4, .2, False)
    for x, z in ((-.24, -.38), (-.04, -.36), (.22, -.38), (.1, -.64), (-.18, -.62)): box((x, -.97, z), (.055, .04, .08), M('f0e6b0', .4), bev=.02)
    for sx in (-1, 1): ball((sx * .98, 0, .1), (.13, .2, .28), s)
    for i in range(3): box((-.72, -.62 - i * .02, -.1 - i * .13), (.13, .03, .025), d, (0, 0, -40), .02)
def racer():
    r, w, v = M('e8283c', .12, .1), M('f8f8fa', .15), M('20264a', .03, .7)
    ball((0, .03, .1), (1.05, 1.1, 1.08), r); box((0, -.05, 1.02), (.2, .78, .17), w, bev=.14); ball((0, -.36, .2), (.9, .83, .42), v); tor((0, -.62, .2), .8, .06, K, (90, 0, 0), (1.05, .56, 1))
    ball((0, -.45, -.5), (.75, .72, .42), w); box((0, -1.12, -.5), (.24, .08, .09), K, bev=.05)
    for sx in (-1, 1): cyl((sx * 1.02, -.12, .2), .17, .12, M('ffc832', .25, .5), (0, 90, 0)); box((sx * .5, -1.02, -.5), (.1, .08, .07), K, (0, 0, sx * 25), .04)
    box((.32, -1.17, .33), (.26, .012, .035), M('ffffff', .1, 0, 2), (0, -18, 14), .01)
def robot():
    b, d, g = M('5ab4e8', .3, .35), M('10202e', .15), M('6affd8', .3, 0, 6)
    box((0, 0, 0), (.98, .85, .85), b, bev=.3); box((0, -.8, .06), (.78, .12, .58), d, bev=.2)
    for sx in (-1, 1): ball((sx * .34, -.94, .2), (.15, .05, .22), g); cyl((sx * 1.05, 0, 0), .3, .2, M('f5a83a', .3, .3), (0, 90, 0)); cyl((sx * .7, -.86, -.7), .06, .1, d, (90, 0, 0))
    for i in range(7): box((-.3 + i * .1, -.94, -.24 - .07 * math.sin(i / 6 * math.pi)), (.035, .03, .05 + .05 * (i % 2)), g, bev=.015)
    cyl((0, 0, 1), .05, .45, M('b8c4d0', .25, .9)); ball((0, 0, 1.32), .16, M('ff5a5a', .3, 0, 4)); tor((0, 0, .85), .2, .06, d)
def fox():
    o, w, d = M('f5822a', .6), M('fff4e6', .6), M('38221c', .5)
    ball((0, 0, 0), (1.02, .92, .92), o)
    for sx in (-1, 1): ball((sx * .5, -.36, -.28), (.5, .55, .45), w); cyl((sx * .62, .05, .98), .38, .95, o, (0, sx * 16, 0), top=.03); cyl((sx * .62, -.12, .92), .24, .66, d, (6, sx * 16, 0), top=.02)
    ball((0, -.85, -.26), (.36, .46, .26), w); ball((0, -1.28, -.14), (.14, .11, .1), K); ball((0, -.72, .02), (.2, .5, .2), o); eyes(-.82, .22, .42, .21, 'c86a10'); mouth(-1.05, -.5, .17, .1, False)
def alien():
    g = M('b48cf0', .35)
    ball((0, 0, .35), (1.05, .95, .92), g); ball((0, -.1, -.4), (.62, .66, .66), g)
    for sx in (-1, 1): ball((sx * .43, -.8, .16), (.33, .17, .43), K, (0, sx * 24, 0)); ball((sx * .43 + .1, -.96, .34), .08, M('ffffff', .1, 0, 3)); cyl((sx * .45, 0, 1.35), .04, .5, g, (0, sx * 22, 0)); ball((sx * .56, 0, 1.62), .14, M('8affc0', .3, 0, 4))
    mouth(-.76, -.52, .2, .11, False)
    for p in ((.3, -.52, .95), (.05, -.6, 1.02), (-.25, -.55, .97)): ball(p, (.09, .06, .07), M('8a5cd0', .4))
def cube():
    s, h = M('f2bd8a', .6), M('4a7fe0', .6)
    box((0, 0, -.05), (.9, .85, .9), s, bev=.07); box((0, .03, .72), (.96, .93, .32), h, bev=.06); box((0, -1.1, .48), (.9, .35, .06), h, bev=.05); box((0, -.93, .72), (.2, .05, .16), M('ffd23c', .4), bev=.03)
    for sx in (-1, 1): box((sx * .4, -.86, .08), (.2, .04, .2), W, bev=.02); box((sx * .33, -.9, .06), (.11, .03, .13), K, bev=.02)
    box((0, -.87, -.52), (.36, .04, .15), M('4a1020'), bev=.02); box((0, -.9, -.43), (.28, .03, .05), W, bev=.01); box((0, -.93, -.2), (.13, .1, .09), M('dc9f6c', .6), bev=.03)
def prop():
    for a, c in ((0, 'f04040'), (180, '38a860')):
        x = math.radians(a); ball((.42 * math.cos(x), 0, 1.98), (.42, .13, .03), M(c, .35), (14, 0, a))
    cyl((0, 0, 1.85), .035, .3, M('c8d0dc', .3, .8)); ball((0, 0, 2), .08, M('ffc832', .3))
def peanut():
    p, d = M('d9a05c', .7), M('b57d3e', .8)
    bpy.ops.object.metaball_add(type='BALL', location=ORG); o = bpy.context.object; o.data.resolution = .06; o.data.elements[0].radius = 1.32; o.data.elements[0].co = (0, 0, .42); e = o.data.elements.new(); e.radius = 1.5; e.co = (0, 0, -.72)
    bpy.ops.object.convert(target='MESH'); o = bpy.context.object; o.data.materials.clear(); o.data.materials.append(p); bpy.ops.object.shade_smooth()
    t = bpy.data.textures.new('v', 'VORONOI'); t.noise_scale = .3; m = o.modifiers.new('d', 'DISPLACE'); m.texture = t; m.strength = .07
    eyes(-.88, .38, .32, .27, '3a9a50'); brows(-1.0, .8, M('5c3a18'), .32, -14); mouth(-1.08, -.5, .42, .24)
    hat = [M('f04040', .5), M('ffc832', .5), M('38a860', .5), M('3c78e8', .5)]
    bpy.ops.mesh.primitive_uv_sphere_add(segments=48, ring_count=24, location=ORG + Vector((0, 0, 1.02))); h = bpy.context.object; h.scale = (.86, .86, .72)
    for m in hat: h.data.materials.append(m)
    for f in h.data.polygons: f.material_index = int((math.atan2(f.center.y, f.center.x) + math.pi) / (2 * math.pi) * 8) % 4
    bpy.ops.object.shade_smooth(); ball((0, -.86, .98), (.55, .34, .05), hat[0], (10, 0, 0)); prop()
def toast():
    c, b = M('a85f22', .75), M('f3cf8c', .8)
    for m, k, y in ((c, 1, 0), (b, .87, -.12)):
        box((0, y, -.2), (.92 * k, .26, .85 * k), m, bev=.2); 
        for sx in (-1, 1): ball((sx * .46 * k, y, .62 * k - .02), (.58 * k, .27, .42 * k), m)
        box((0, y, .6 * k), (.5 * k, .26, .35 * k), m, bev=.1)
    box((.3, -.42, .72), (.3, .1, .22), M('ffe45a', .25), (0, 14, 0), .08); ball((.14, -.4, .5), (.09, .06, .24), M('ffe45a', .2)); eyes(-.42, .12, .36, .25, '6a4020'); mouth(-.4, -.46, .32, .2)
    for sx in (-1, 1): ball((sx * .66, -.38, -.22), (.14, .04, .09), M('f59078', .6))
def roll():
    p = M('f7f5f2', .9); cyl((0, 0, -.05), .98, 1.9, p, bev=.12); cyl((0, 0, .91), .4, .04, M('8a6238', .8)); cyl((0, 0, .935), .32, .03, M('3a2614', .9))
    for r in (.55, .7, .84): tor((0, 0, .905), r, .008, M('d4d0ca', .9))
    box((.93, -.35, -.62), (.04, .52, .98), p, (0, 0, 4), .03); eyes(-.93, .22, .36, .26, '3c78e8', lid=p); mouth(-.93, -.42, .26, .15); brows(-1.04, .66, M('6a6470'), .36, 10)
    for sx in (-1, 1): ball((sx * .66, -.78, -.14), (.13, .05, .08), M('f8a8b0', .6), (0, 0, sx * 38))
chars = [knight, soldier, ninja, zombie, racer, robot, fox, alien, cube, toast]
for i, f in enumerate(chars):
    ORG = Vector((0, 0, 0)); before = set(bpy.data.objects); f()
    piv = bpy.data.objects.new('p', None); sc.collection.objects.link(piv); bpy.context.view_layer.update()
    for o in set(bpy.data.objects) - before - {piv}: o.parent = piv
    piv.rotation_euler = (0, 0, math.radians(-16 if i % 2 else 16)); piv.location = ((i % 4 - 1.5) * 3.2, 0, (1 - i // 4) * 3.75 - (.25 if f in (peanut,) else 0))
def light(p, e, s, c):
    l = bpy.data.lights.new('l', 'AREA'); l.energy = e; l.size = s; l.color = c; o = bpy.data.objects.new('l', l); o.location = p; o.rotation_euler = (-Vector(p)).to_track_quat('-Z', 'Y').to_euler(); sc.collection.objects.link(o)
light((-8, -13, 9), 2600, 7, (1, .96, .9)); light((10, -10, 1), 900, 8, (.75, .85, 1)); light((0, 9, 9), 2600, 9, (.7, .75, 1))
w = bpy.data.worlds.new('w'); sc.world = w; w.use_nodes = True; bg = next(n for n in w.node_tree.nodes if n.type == 'BACKGROUND'); bg.inputs[0].default_value = (.055, .06, .1, 1); bg.inputs[1].default_value = 2.2
c = bpy.data.cameras.new('c'); c.type = 'ORTHO'; c.ortho_scale = 13.6; co = bpy.data.objects.new('c', c); co.location = (0, -30, 2.2); co.rotation_euler = (math.radians(86.2), 0, 0); sc.collection.objects.link(co); sc.camera = co
sc.render.engine = 'BLENDER_EEVEE'; sc.eevee.taa_render_samples = 48; sc.render.resolution_x = 1760; sc.render.resolution_y = 1540; sc.view_settings.view_transform = 'Standard'; sc.render.filepath = OUT; bpy.ops.render.render(write_still=True)
