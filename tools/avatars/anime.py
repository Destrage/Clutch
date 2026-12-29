"""Builds Clutch's anime characters with the tools of build.py:

    blender -b --factory-startup -P tools/avatars/anime.py -- crates/estream-avatar/characters [name ...]

Their materials are shaded like a drawing: `toon` is how bright the shadow is, 1 for none.
Parts named lash_l and lash_r come down as the eye closes; shut_l and shut_r replace the whole eye once it is.
"""
import sys, os
BUILD = os.path.join(os.path.dirname(os.path.abspath(__file__)), "build.py")
AT = sys.argv.index("--") + 2
NAMES = sys.argv[AT:]
sys.argv = sys.argv[:AT] + ["nothing"]
exec(compile(open(BUILD, encoding="utf8").read(), BUILD, "exec"))

def T(c, shade=.7, main=False):
    m = M(c, 1.0, bump=shade, main=main)
    if "bump" in m: del m["bump"], m["bump_scale"]; m["toon"] = float(shade)
    return m
def flat(c): return T(c, 1.0)

HEAD = dict(x=.86, y=.94, z=1.0, sq=.86, taper=.36)

def front(k, x, z, off=0):
    b = math.asin(max(-.999, min(.999, z / k['z']))); low = max(0, -math.sin(b)); cb = math.cos(b) ** k['sq']
    a = math.asin(max(-.99, min(.99, x / (k['x'] * cb * (1 - k['taper'] * low ** 1.5)))))
    p = shape(math.degrees(a), math.degrees(b), k); return p + p.normalized() * off

def decal(k, outline, m, off, c=None, rings=5):
    cx, cz = c or (sum(p[0] for p in outline) / len(outline), sum(p[1] for p in outline) / len(outline)); n = len(outline)
    vs = [front(k, cx, cz, off)]
    for r in range(1, rings + 1): vs += [front(k, cx + (x - cx) * r / rings, cz + (z - cz) * r / rings, off) for x, z in outline]
    fs = [(0, 1 + (i + 1) % n, 1 + i) for i in range(n)]
    for r in range(rings - 1): a, b = 1 + r * n, 1 + (r + 1) * n; fs += [(a + i, a + (i + 1) % n, b + (i + 1) % n, b + i) for i in range(n)]
    o = surface(vs, fs, m)
    # All of them look away from the head.
    me = o.data
    if sum(p.normal.y * p.area for p in me.polygons) > 0: me.flip_normals()
    return o

def oval(cx, cz, w, h, p=2.0, n=36, tilt=0):
    out = []
    for i in range(n):
        t = 2 * math.pi * i / n; x = w * math.copysign(abs(math.cos(t)) ** (2 / p), math.cos(t)); z = h * math.copysign(abs(math.sin(t)) ** (2 / p), math.sin(t))
        q = R(tilt); out.append((cx + x * math.cos(q) - z * math.sin(q), cz + x * math.sin(q) + z * math.cos(q)))
    return out

def stroke(pts, widths):
    """A band along `pts`, tapering to its ends."""
    up, down = [], []
    for i, (x, z) in enumerate(pts):
        a, b = pts[max(0, i - 1)], pts[min(len(pts) - 1, i + 1)]; dx, dz = b[0] - a[0], b[1] - a[1]; l = math.hypot(dx, dz) or 1; w = widths[i]
        up.append((x - dz / l * w, z + dx / l * w)); down.append((x + dz / l * w, z - dx / l * w))
    return up, down

def band(k, pts, widths, m, off):
    up, down = stroke(pts, widths); n = len(pts); vs = [front(k, *p, off) for p in up] + [front(k, *p, off) for p in down]
    o = surface(vs, [(i, i + n, i + n + 1, i + 1) for i in range(n - 1)], m); me = o.data
    if sum(p.normal.y * p.area for p in me.polygons) > 0: me.flip_normals()

def anime_eyes(k, iris, light, dark, lash='2a1a28', x=.31, z=-.1, w=.185, h=.235, tilt=0, sharp=0, slit=False):
    for sx, n in ((-1, 'r'), (1, 'l')):
        c = tuple(front(k, sx * x, z - h * .55)); role('eye_' + n, c)
        decal(k, oval(sx * x, z, w, h, 2.5, tilt=sx * tilt), flat('fbfbff'), .010)
        role('iris_' + n, c); ix = sx * x * .97
        decal(k, oval(ix, z - .005, w * .74, h * .9, 2.2), flat(dark), .03)
        decal(k, oval(ix, z - .03, w * .64, h * .76, 2.2), flat(iris), .036)
        decal(k, oval(ix, z - h * .48, w * .46, h * .3, 2), flat(light), .041)
        decal(k, oval(ix, z + .005, w * (.12 if slit else .27), h * .38, 2), flat(dark), .046)
        role('eye_' + n, c)
        decal(k, oval(ix - w * .28, z + h * .4, w * .24, h * .2), flat('ffffff'), .056)
        decal(k, oval(ix + w * .3, z - h * .42, w * .12, h * .1), flat('ffffff'), .056)
        # Upper lashes: thick, with a wing on the outside; a thin lower line.
        role('lash_' + n, c)
        ts = [i / 16 for i in range(17)]; arc = [(sx * (x - w * 1.02 + 2.12 * w * t), z + h * (.55 + .5 * math.sin(math.pi * min(1, t * 1.02 + .02)) - .12 * t) + sharp * t) for t in ts]
        band(k, arc, [.012 + .034 * math.sin(math.pi * min(1, .12 + t * .8)) for t in ts], flat(lash), .06)
        band(k, [(sx * (x + w * .92), z + h * .5 + sharp), (sx * (x + w * 1.12), z + h * .52 + sharp), (sx * (x + w * 1.3), z + h * .66 + sharp)], [.035, .024, .003], flat(lash), .062)
        # The closed eye: a soft curve that hangs down, with two small lashes outside.
        role('shut_' + n, c); y = z - h * .5
        band(k, [(sx * (x - w + 2 * w * t), y + .085 * (2 * t - 1) ** 2) for t in ts], [.006 + .015 * math.sin(math.pi * (.08 + .8 * t)) for t in ts], flat(lash), .05)
        for t, dx, dz in ((.8, .05, -.035), (.95, .06, -.01)): p = (x - w + 2 * w * t, y + .085 * (2 * t - 1) ** 2); band(k, [(sx * (p[0] + dx * i / 3), p[1] + dz * i / 3) for i in range(4)], [.013, .01, .006, .002], flat(lash), .052)
        role('eye_' + n, c)
        band(k, [(sx * (x - w * .5 + w * 1.2 * t), z - h * (.99 - .1 * t * t)) for t in ts], [.003 + .008 * math.sin(math.pi * t) for t in ts], flat(lash), .03)
    role()

def anime_face(k, skin, brow, a=6, browz=.33, blush='f7a9a4', fang=False, mouthw=.13, bw=.02):
    core(k, T(skin, .8), 1)
    for sx, n in ((-1, 'r'), (1, 'l')):
        role('brow_' + n, tuple(front(k, sx * .33, browz))); ts = [i / 10 for i in range(11)]
        band(k, [(sx * (.18 + .3 * t), browz + math.sin(math.pi * t) * .035 + (t - .5) * .01 * a) for t in ts], [.004 + bw * math.sin(math.pi * (.25 + .7 * t)) for t in ts], flat(brow), .06); role()
        if blush: decal(k, oval(sx * .47, -.4, .1, .045), flat(blush), .008)
    decal(k, oval(0, -.36, .018, .012), flat('d98a7c'), .012)
    c = tuple(front(k, 0, -.6)); role('mouth', c); decal(k, oval(0, -.6, mouthw, .085, 2.3), flat('7a2436'), .012); decal(k, oval(0, -.645, mouthw * .62, .035), flat('ee7f8c'), .018)
    if fang: decal(k, [(.045, -.53), (.095, -.53), (.07, -.59)], flat('ffffff'), .024, rings=2)
    role()

def cap(k, m, line, s=1.09, thick=0):
    n, h = 72, 20; vs = []
    for j in range(h + 1):
        for i in range(n):
            lon = 360 * i / n - 180; lo = line(abs(lon)); p = shape(lon, lo + (89.9 - lo) * j / h, k); q = (1 - j / h); vs.append(p * (s + .03 * math.sin(math.pi * min(1, j / h * 1.4))))
    o = surface(vs, [(j * n + i, j * n + (i + 1) % n, (j + 1) * n + (i + 1) % n, (j + 1) * n + i) for j in range(h) for i in range(n)], m, .05); return o

def curve(pts, n=18):
    ps = [Vector(p) for p in pts]; ps = [ps[0] * 2 - ps[1]] + ps + [ps[-1] * 2 - ps[-2]]; out = []; segs = len(ps) - 3
    for i in range(n + 1):
        u = i / n * segs; s = min(int(u), segs - 1); t = u - s; a, b, c, d = ps[s:s + 4]
        out.append(.5 * ((2 * b) + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return out

def lock(pts, w, m, t=.35, tip=.04, base=.75, peak=.35, n=18, about=(0, 0)):
    """A strand of hair along `pts`: flat, widest at `peak`, pointed at the end."""
    path = curve(pts, n); vs, fs = [], []; sides = 12
    for i, p in enumerate(path):
        u = i / n; g = base + (1 - base) * math.sin(math.pi / 2 * min(1, u / peak)) if u < peak else math.cos(math.pi / 2 * ((u - peak) / (1 - peak))) ** .75; r = max(w * g, w * tip)
        d = (path[min(n, i + 1)] - path[max(0, i - 1)]).normalized(); out = Vector((p.x - about[0], p.y - about[1], p.z * .3)); out = (out - d * out.dot(d)).normalized(); side = d.cross(out)
        for j in range(sides): a = 2 * math.pi * j / sides; vs.append(p + side * math.cos(a) * r + out * math.sin(a) * r * t)
    for i in range(n):
        for j in range(sides): a, b = i * sides + j, i * sides + (j + 1) % sides; fs.append((a, b, b + sides, a + sides))
    fs += [tuple(range(sides))[::-1], tuple(range(n * sides, n * sides + sides))]
    o = surface(vs, fs, m); import bmesh
    b = bmesh.new(); b.from_mesh(o.data); bmesh.ops.recalc_face_normals(b, faces=b.faces); b.to_mesh(o.data); b.free(); return o

def on(k, lon, lat, s): return tuple(shape(lon, lat, k) * s)

def bangs(k, m, items, top=62, s0=1.10, s1=1.13):
    """`items`: (lon at the root, lon at the tip, lat of the tip, width)."""
    for a, b, lat, w in items: lock([on(k, a * .5, top + 12, s0 + .02), on(k, a, top - 14, s1 + .03), on(k, (a + b) / 2, (top - 14 + lat) / 2, s1 + .02), on(k, b, lat, s1 - .03)], w, m, t=.3, peak=.45)

def human_ears(k, skin, long=False):
    for sx in (-1, 1):
        if long: lock([(sx * .74, .02, -.12), (sx * 1.05, .1, .0), (sx * 1.42, .2, .2)], .17, T(skin, .8), t=.3, peak=.25); lock([(sx * .86, -.04, -.1), (sx * 1.08, .03, .02), (sx * 1.3, .1, .14)], .085, T('f0a898', .85), t=.3, peak=.3)
        else: ball((sx * .85, .05, -.16), (.08, .14, .2), T(skin, .8))

def shine(k, m, s, lat=56, a=-46, b=46, h=5):
    # The light band on anime hair, in teeth.
    vs, fs = [], []; n = 40
    for i in range(n + 1):
        u = i / n; lon = a + (b - a) * u; e = math.sin(math.pi * u) ** .5; z = (i % 4) / 4 * 4
        vs += [shape(lon, lat - (h + z) * e, k) * s, shape(lon, lat + (h * .5 + z * .4) * e, k) * s]
    for i in range(n): fs.append((2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1))
    surface(vs, fs, m)

def anime_girl():
    k, h, hd = HEAD, T('f78fb8', .72, True), T('d9689a', .72, True); anime_face(k, 'ffe3d3', 'b8557f'); anime_eyes(k, '9a5be8', 'e3b2ff', '3b1a66'); human_ears(k, 'ffe3d3')
    cap(k, h, lambda l: 40 if l < 50 else max(-58, 40 - (l - 50) * 2.2)); shine(k, flat('ffd3e4'), 1.2, 56)
    bangs(k, h, [(-58, -62, -8, .17), (-40, -44, 8, .19), (-20, -25, 13, .19), (0, -4, 9, .19), (21, 17, 14, .19), (41, 40, 8, .19), (58, 62, -8, .17)])
    for sx in (-1, 1):
        lock([on(k, sx * 66, 40, 1.12), (sx * .95, -.42, -.1), (sx * .93, -.5, -.75), (sx * .78, -.52, -1.35)], .15, h, t=.4, peak=.3)
        # Twin tails with bows.
        for i, (dx, dy, w) in enumerate(((0, 0, .3), (.16, .1, .24), (-.12, .16, .24))): lock([(sx * .86, .22, .62), (sx * (1.28 + dx), .25 + dy, .62), (sx * (1.5 + dx), .24 + dy, -.1), (sx * (1.38 + dx), .16 + dy, -.95), (sx * (1.52 + dx * 1.6), .12 + dy, -1.6)], w, h if i == 0 else hd, t=.65, peak=.4, about=(sx * 1.4, .2))
        r = T('5b6cf0', .7); ball((sx * .97, .08, .74), .1, r); lock([(sx * .97, .02, .76), (sx * 1.06, -.04, 1.0), (sx * 1.12, -.06, 1.2)], .15, r, t=.4, peak=.7, tip=.5, about=(sx * .97, 1)); lock([(sx * .97, .02, .72), (sx * 1.0, -.12, .52), (sx * 1.0, -.16, .34)], .13, r, t=.4, peak=.7, tip=.5, about=(sx * .97, 1))

def anime_boy():
    k = dict(HEAD, taper=.32); h, hd = T('34406e', .62, True), T('263056', .62, True); anime_face(k, 'ffdcc4', '222b4c', a=14, blush=None, mouthw=.12, bw=.028, browz=.27); anime_eyes(k, 'f0a02c', 'ffe08a', '5a2c08', w=.175, h=.185, z=-.1, sharp=.03, lash='1c1a2a'); human_ears(k, 'ffdcc4')
    cap(k, h, lambda l: 42 if l < 48 else max(-44, 42 - (l - 48) * 2.0), 1.08); shine(k, flat('6f83c8'), 1.185, 58, h=4)
    bangs(k, h, [(-60, -66, -14, .15), (-44, -52, 2, .17), (-26, -38, 8, .18), (-8, -16, -2, .17), (8, 10, 10, .16), (26, 32, 4, .18), (44, 54, 0, .17), (60, 68, -16, .15)])
    for lon, lat, l, w in ((-30, 62, .42, .24), (10, 70, .5, .25), (45, 60, .4, .24), (-75, 48, .45, .25), (80, 46, .45, .25), (-120, 58, .5, .28), (120, 58, .5, .28), (180, 66, .55, .3), (-100, 15, .42, .24), (100, 15, .42, .24), (-140, 20, .5, .28), (140, 20, .5, .28), (180, 22, .5, .3), (-150, -20, .4, .26), (150, -20, .4, .26), (180, -24, .4, .28), (-112, -18, .32, .2), (112, -18, .32, .2)):
        p = Vector(on(k, lon, lat, .98)); d = p.normalized(); sw = Vector((d.x * .2 + .12, .1, -.2 if lat < 50 else .1)); lock([p, p + d * l * .6 + sw * l * .3, p + d * l * 1.05 + sw * l], w, h if lat > 30 else hd, t=.5, peak=.2, base=.9)
    # Headset around the head, mic at the mouth.
    b, g = T('e9ecf4', .75), T('38d0c0', .75)
    for i in range(33): a = R(-94 + 188 * i / 32); ball((1.04 * math.sin(a), .06, .02 + 1.22 * math.cos(a)), (.07, .1, .07), b)
    for sx in (-1, 1): cyl((sx * .99, .04, -.14), .27, .2, b, (0, 90, 0), bev=.05); cyl((sx * 1.11, .04, -.14), .17, .06, g, (0, 90, 0))
    for i in range(12): u = i / 11; ball((1.02 - .52 * u ** 1.6, -.1 - .82 * math.sin(u * 1.5), -.3 - .42 * u), .028, b)
    ball((.48, -.93, -.73), (.09, .07, .06), T('2a2e3c', .7))

def anime_cat():
    k, h, w = HEAD, T('f3efe9', .78, True), T('ffffff', .82); anime_face(k, 'ffe6d8', 'a99a92', fang=True); anime_eyes(k, '35c3b4', 'b6fff0', '0d4a52', slit=True, sharp=.02); 
    cap(k, h, lambda l: 40 if l < 52 else max(-52, 40 - (l - 52) * 2.3), 1.1); shine(k, flat('ffffff'), 1.21, 56)
    bangs(k, h, [(-56, -60, -4, .18), (-36, -38, 9, .2), (-14, -16, 12, .2), (8, 5, 8, .2), (28, 28, 12, .2), (48, 50, 6, .19), (60, 64, -6, .16)])
    for sx in (-1, 1):
        for lon, z, wd in ((72, -.82, .22), (95, -.95, .26), (120, -1.0, .28), (148, -1.0, .28), (172, -1.0, .26)): p = shape(sx * lon, 0, k); lock([on(k, sx * lon, 42, 1.08), (p.x * 1.2, p.y * 1.2, -.05), (p.x * 1.16, p.y * 1.16, -.55), (p.x * .86, p.y * .86, z)], wd, h, t=.4, peak=.6)
        # Ears: a thick leaf with a pink inside and a tuft.
        lock([(sx * .42, .02, .82), (sx * .62, .0, 1.2), (sx * .74, -.02, 1.62)], .36, h, t=.4, peak=.15, base=.95, about=(sx * .55, 1)); lock([(sx * .46, -.1, .92), (sx * .62, -.13, 1.2), (sx * .7, -.12, 1.46)], .22, T('ff9db0', .8), t=.35, peak=.15, base=.95, about=(sx * .55, 1))
        for i in range(2): lock([(sx * (.4 + i * .1), -.16, .95), (sx * (.47 + i * .12), -.24, 1.15), (sx * (.5 + i * .14), -.22, 1.32)], .06, w, t=.5, about=(sx * .5, 1))
    tor((0, .06, -1.02), .44, .06, T('e0385c', .7), (6, 0, 0)); ball((0, -.44, -1.12), .13, T('ffcf3c', .7)); box((0, -.56, -1.15), (.09, .02, .014), flat('7a5310'), bev=.005)

def anime_dragon():
    k = dict(HEAD, taper=.38); h, hd = T('cfd6f6', .72, True), T('a9b2e6', .72, True); anime_face(k, 'fbe3dc', '8890c4', a=12); anime_eyes(k, 'e8453c', 'ffc27a', '5a0f1c', slit=True, sharp=.04, h=.215); human_ears(k, 'fbe3dc', True)
    cap(k, h, lambda l: 42 if l < 46 else max(-60, 42 - (l - 46) * 2.2)); shine(k, flat('ffffff'), 1.2, 57)
    bangs(k, h, [(-56, -66, -20, .17), (-38, -50, 0, .18), (-20, -30, 10, .18), (18, 26, 10, .18), (36, 48, 0, .18), (56, 66, -20, .17), (-3, -8, 4, .13)])
    for sx in (-1, 1):
        lock([on(k, sx * 58, 44, 1.12), (sx * .86, -.55, -.2), (sx * .8, -.62, -.9), (sx * .66, -.6, -1.7)], .17, h, t=.4, peak=.3)
        for lon, w in ((105, .3), (135, .34), (165, .34)): p = shape(sx * lon, 0, k); lock([on(k, sx * lon, 40, 1.08), (p.x * 1.22, p.y * 1.22, -.1), (p.x * 1.25, p.y * 1.25, -.9), (p.x * 1.05, p.y * 1.05, -1.75)], w, hd, t=.45, peak=.5)
        # Horns with rings.
        path = curve([(sx * .5, -.12, .86), (sx * .78, -.1, 1.16), (sx * .98, .12, 1.42), (sx * 1.0, .36, 1.78)], 14)
        for i in range(14): a, b = path[i], path[i + 1]; r0, r1 = .19 * (1 - i / 14.6), .19 * (1 - (i + 1) / 14.6); d = b - a; cyl((a + b) / 2, r0 * 1.06, d.length * 1.12, T('3a3350' if i % 2 else '4d4569', .6), [math.degrees(q) for q in d.to_track_quat('Z', 'Y').to_euler()], top=r1, bev=0)
    g = T('ffcc4a', .7)
    for i in range(41): p = Vector(on(k, -80 + 4 * i, 30 - 8 * math.cos(R(-80 + 4 * i)) , 1.2)); ball(p, .028, g)
    p = Vector(on(k, 0, 20, 1.22)); ball(p, (.07, .05, .1), T('ff5a6a', .7))

for f in (anime_girl, anime_boy, anime_cat, anime_dragon):
    if not NAMES or f.__name__ in NAMES: bpy.context.view_layer.update(); export(f)
