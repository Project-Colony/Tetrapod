"""The cameras of the PC window, on the world of monde.py. pc.py "NAME w=825 spp=16 [x= y= th=]" ... writes out/NAME.png and .json; layers.py uses the same cameras."""
import sys, os, json, math, random
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import monde, place, ship, bpy, numpy as np
from mathutils import Vector, Matrix, Euler
from kit import *; from parts import *; import kit
G0, rad = place.G, math.radians
extra, info2, ASP = [None], {}, [1.0]
FL_ = place.link
# name: (state, frame, wide camera (x, y, half height) of that state, extra, numbers of the light and place, camera of the state)
JOBS = {
 'accueil': ('home', (1100, 720), (.368, .474, .42), 'drop', {}, {'az': -61.5, 'el': 9.6}),
 'rampe':   ('ramp', (1100, 720), (.42, .335, .43), 'prints', {'shade': 1.12}, {}),
 'route':   ('flight', (1100, 720), (.345, .403, .325), 'pair', {'dist': 158}, {}),
 'arrive':  ('arrival', (1100, 720), (.42, .43, .335), 'over', {'near': 1, 'ahead': 11.5}, {}),
 'demande': ('landing', (1100, 720), (.335, .54, .395), 'alone', {}, {}),
 'attente': ('ramp', (1100, 720), (.46, .335, .44), 'crates', {}, {}),
 'petite':  ('home', (480, 640), (.50, .315, .400), None, {}, {}),
 'personne':('home', (480, 640), (.50, .340, .500), 'quiet', {'steam': .30, 'studio': .55, 'pane': 0, 'expo': (-.15, .30), 'sun': (2.2, (1.0, .42, .20)), 'gold': (5000, (1.0, .42, .20))}, {'az': -68.5})}
monde.B_LAMPS = tuple((n, l, a, s, w * (1.14 if n == 'key' else 1), *q) for n, l, a, s, w, *q in monde.B_LAMPS)      # a little more sun on the ship in flight
LIGHTS = .1444                                                     # height in the window of the lights of the devices in flight
def reach(cam, pos, bearing, y=LIGHTS):
    """Metres from the ship to a light that stands at this height of the window."""
    a, b = 5.0, 60.0
    for _ in range(40): r = (a + b) / 2; p = Vector((pos.x, pos.y, place.SEA + .5)) + place.heading(bearing) * r; a, b = (a, r) if cam.project(p)[1] < y else (r, b)
    return r
def edge(cam, m, B):
    """Cool light from the right, on the hull only, so that its plates read in relief."""
    F = monde.frame_b(m); hull = place.only('hull only', [o for o in B['ship'] if o.name == 'hull' or o.name.startswith(('arm_', 'ramp_'))])
    place.area('cool_b', (13, 1, 8), (0, 0, 0), 4, 2700, (.46, .42, 1.0), M=F).light_linking.receiver_collection = hull; monde.set_value('start', cam.dist + 2.7)      # the haze begins behind the ship, as on the phone
def quiet(cam, keep=((.12, .52), (.87, .56))):
    """Nobody answers: the landing lamps are out, but for the two nearest to these places of the window."""
    import bmesh; O = bpy.data.objects
    for q in bpy.data.materials:
        if q.name.startswith('screen'): q.node_tree.nodes['power'].inputs[1].default_value = .5
    L = [l for l in O if l.type == 'LIGHT' and l.name.startswith('marker')]; stay = [min(L, key=lambda l: math.dist(cam.project(l.location), k)).location.copy() for k in keep]; near = lambda v: any(math.hypot(v.x - q.x, v.y - q.y) < .6 for q in stay)
    for l in L:
        if not near(l.location): l.data.energy = 0
    for n in ('markers_own', 'markers_visitor'): me = O[n].data; bm = bmesh.new(); bm.from_mesh(me); bmesh.ops.delete(bm, geom=[v for v in bm.verts if not near(v.co)], context='VERTS'); bm.to_mesh(me); bm.free()
def drop(cam, B, mid=(.785, .637), R=3.6, power=4):
    """The place where files are dropped: a ring of light set in the stone, in six parts."""
    c = cam.at(*mid, G0); b = Builder(); K = kit.T(c.x, c.y, G0 + .03); t0 = math.degrees(math.atan2(cam.r.y, cam.r.x)); V = [np.array((c.x + R * math.cos(rad(t)), c.y + R * math.sin(rad(t)), G0)) for t in range(0, 360, 10)]
    for i in range(6):
        t = t0 + 60 * i; b.put(ring(R - .14, R + .14, 0, .075, .02, 120, t - 25, t + 25), SUB, K); b.put(ring(R - .045, R + .045, .06, .115, .012, 120, t - 22, t + 22), STRIP, K); b.put(ring(R - .52, R - .46, 0, .05, .01, 120, t - 9, t + 9), STL, K)
        for d in (-14, 14): l = place.point('droplight', (c.x + R * math.cos(rad(t + d)), c.y + R * math.sin(rad(t + d)), G0 + .45), 3.4 * power, (1, .46, .14), .14); l.visible_glossy = False
    M = list(bpy.data.objects['hull'].data.materials); s = M[STRIP].copy(); s.name = 'dropstrip'; s.node_tree.nodes['power'].inputs[1].default_value = power; M[STRIP] = s; o = b.obj('drop', M, 40); B['lamps'].add(o)
    O = bpy.data.objects; me = O['markers_own'].data; import bmesh; bm = bmesh.new(); bm.from_mesh(me); near = lambda v: math.hypot(v.x - c.x, v.y - c.y) < R + .2; bmesh.ops.delete(bm, geom=[v for v in bm.verts if near(v.co)], context='VERTS'); bm.to_mesh(me); bm.free()      # no landing lamp in the middle of it
    for l in O:
        if l.type == 'LIGHT' and l.name.startswith('marker') and near(l.location): l.data.energy = 0
    q = [cam.project(v) for v in V]; info2['drop'] = [min(a for a, _ in q), min(a for _, a in q), max(a for a, _ in q), max(a for _, a in q)]; info2['drop_c'] = cam.project((c.x, c.y, G0))
def crate(fill, seed, L=2.7, W=1.6, H=1.45):
    """A cargo container of the ship: frame of posts, plated faces, straps, a gauge of eight lamps on the front (fill of them lit)."""
    import parts; parts.rnd = random.Random(seed); b = Builder(); z0 = .16; M_ = lambda o, x, z: frame(o, x, z)
    b.put(box(L - .12, W - .12, H - .10, .03), SUB, kit.T(0, 0, z0 + .05))
    for sx in (-1, 1):
        for sy in (-1, 1):
            x, y = sx * (L / 2 - .09), sy * (W / 2 - .09); b.put(box(.17, .17, H, .03, .045), ARM, kit.T(x, y, z0))
            for z in (z0 - .03, z0 + H - .20): b.put(box(.25, .25, .23, .035, .06), STL, kit.T(x, y, z)); b.put(disc(.045, .012, .003, 18), BLK, frame((x, y + sy * .125, z + .115), (1, 0, 0), (0, sy, 0))); b.put(disc(.045, .012, .003, 18), BLK, frame((x + sx * .125, y, z + .115), (0, 1, 0), (sx, 0, 0)))
            b.put(box(.30, .30, .07, .02, .07), RUB, kit.T(x, y, 0)); b.put(disc(.07, .16, .01, 16), STL, kit.T(x, y, .03))
    for sy in (-1, 1):
        for z in (z0 + .06, z0 + H - .06): beam(b, (-L / 2 + .15, sy * (W / 2 - .08), z), (L / 2 - .15, sy * (W / 2 - .08), z), .13, .12, ARM)
    for sx in (-1, 1):
        for z in (z0 + .06, z0 + H - .06): beam(b, (sx * (L / 2 - .08), -W / 2 + .15, z), (sx * (L / 2 - .08), W / 2 - .15, z), .13, .12, ARM)
    lo, hi = z0 + .13, z0 + H - .13; a, c = L / 2 - .20, W / 2 - .20
    for sy in (-1, 1):                                             # long faces
        y = sy * (W / 2 - .07); P = Patch(*[(sx * a * -sy, y, z) for sx, z in ((-1, lo), (1, lo), (1, hi), (-1, hi))])
        if P.nrm[1] * sy < 0: P = Patch(*[(sx * a * sy, y, z) for sx, z in ((-1, lo), (1, lo), (1, hi), (-1, hi))])
        w, h = P.w, P.h; pl = lambda x0, y0, x1, y1, st='calm', t=.05, m=ARM, m2=None, riv=0, cut=.05: slab(b, P, cut_rect(x0 * w, y0 * h, x1 * w, y1 * h, (cut,) * 4), st, t, m, m2, .008, 0, riv)
        pl(0, 0, .20, 1, 'step', .045, riv=.05); pl(.80, 0, 1, 1, 'step', .045, riv=.05); pl(.21, .70, .79, 1, 'calm', .05, HUL if False else ARM, riv=.05); pl(.21, 0, .79, .22, 'calm', .05, ARM, riv=.05)
        machine(b, P, .215 * w, .24 * h, .785 * w, .68 * h, .0, seed, .05); pl(.25, .29, .60, .63, 'calm', .085, ARM, cut=.04); groove(b, P, [(.27 * w, .46 * h), (.58 * w, .46 * h)], .086, .010)
        g = P.at(.425 * w, .85 * h, .052); b.put(box(1.02, .17, .02, .02, .05), BLK, g)     # gauge
        for i in range(8): b.put(box(.095, .085, .036, .012), STRIP if i < round(fill * 8) else SUB, g @ kit.T((i - 3.5) * .122, 0, .004))
        lamp(b, P.at(.70 * w, .46 * h, .05), .070, LAMP if fill else STL); hatch(b, P.at(.10 * w, .74 * h, .095), .11); vent(b, P, .90 * w, .72 * h, .26, .24, .092, 5); vent(b, P, .10 * w, .26 * h, .26, .20, .092, 4); dots(b, P, .90 * w, .26 * h, 4, 3, .094, .05, .013); ticks(b, P, .245 * w, .12 * h, .052, 5)
        for x in (.21, .79): b.put(P.warp(prism(cut_rect((x - .018) * w, -.13, (x + .018) * w, h + .13), .075, .012)), BRZ); b.put(P.warp(prism(cut_rect((x - .035) * w, .40 * h, (x + .035) * w, .56 * h, (.02,) * 4), .115, .015)), STL)
    for sx in (-1, 1):                                             # short faces: a handle in a hollow
        x = sx * (L / 2 - .07); P = Patch(*[(x, sy * c * sx, z) for sy, z in ((-1, lo), (1, lo), (1, hi), (-1, hi))]); w, h = P.w, P.h
        slab(b, P, cut_rect(0, .62 * h, w, h, (.05,) * 4), 'calm', .05, ARM, None, .008, 0, .05); slab(b, P, cut_rect(0, 0, w, .60 * h, (.05,) * 4), 'tray', .05, ARM, SUB, .008); b.put(tube(curve([P.at(w * u, h * v, z)[:3, 3] for u, v, z in ((.28, .24, .0), (.28, .26, .12), (.36, .28, .15), (.64, .28, .15), (.72, .26, .12), (.72, .24, .0))]), .028, 12), STL); vent(b, P, .5 * w, .81 * h, .5 * w, .20, .052, 4)
    top = Patch((-a, -c, z0 + H - .07), (a, -c, z0 + H - .07), (a, c, z0 + H - .07), (-a, c, z0 + H - .07)); w, h = top.w, top.h
    slab(b, top, cut_rect(0, 0, .34 * w, h, (.06,) * 4), 'line', .06, ARM); slab(b, top, cut_rect(.66 * w, 0, w, h, (.06,) * 4), 'line', .06, ARM); slab(b, top, cut_rect(.35 * w, 0, .65 * w, h, (.06,) * 4), 'sunk', .07, ARM, SUB); hatch(b, top.at(.5 * w, .5 * h, .02), .26)
    for x in (.21, .79): b.put(top.warp(prism(cut_rect((x - .018) * w, -.17, (x + .018) * w, h + .17), .085, .012)), BRZ)
    return b
INK = 9
def crates(cam, B, at=((.215, .600, .62, 14), (.727, .600, 0, -18))):
    """Parcels on the terrace. The gauge of each says how much has arrived."""
    M = list(bpy.data.objects['hull'].data.materials); s = M[STRIP].copy(); s.name = 'gauge'; s.node_tree.nodes['power'].inputs[1].default_value = 9; M[STRIP] = s; info2['crates'] = []
    for i, (x, y, fill, turn) in enumerate(at):
        p = cam.at(x, y, G0 + .03); o = crate(fill, 5 + i).obj(f'crate_{i}', M, 34); f = math.atan2(cam.r.y, cam.r.x) + rad(turn); o.matrix_world = Matrix.Translation((p.x, p.y, G0 + .03)) @ Matrix.Rotation(f, 4, 'Z') @ Matrix.Scale(1.12, 4); B['ground'].add(o); bpy.context.view_layer.update()
        q = [cam.project(o.matrix_world @ Vector(v)) for v in o.bound_box]; info2['crates'].append([min(a for a, _ in q), min(a for _, a in q), max(a for a, _ in q), max(a for _, a in q)])
        n = o.matrix_world.to_3x3() @ Vector((0, -1, 0)); c = Vector((p.x, p.y, G0)) + n.normalized() * 1.25
        if fill: l = place.point('gaugelight', (c.x, c.y, G0 + 1.25), 36, (1, .48, .16), .25); l.visible_glossy = False
        a = place.area('crate_key', Vector((p.x, p.y, G0)) + Vector((-cam.f.x * 7 - cam.r.x * 5, -cam.f.y * 7 - cam.r.y * 5, 6.5)), (p.x, p.y, G0 + .8), 2.5, 520, (1, .80, .62)); a.light_linking.receiver_collection = place.only(f'crate {i}', [o])
        a = place.area('crate_rim', Vector((p.x, p.y, G0)) + Vector((cam.f.x * 6 + cam.r.x * 5, cam.f.y * 6 + cam.r.y * 5, 4.0)), (p.x, p.y, G0 + .8), 3, 700, (1, .62, .44)); a.light_linking.receiver_collection = place.only(f'crate rim {i}', [o])
def pair(cam, m, B, at=(.755, .475), head=30.0, size=.68):
    """A second ship on its way to a second light: copies of ship, fire and lamps, moved together."""
    O = bpy.data.objects; root = O['ship']; bpy.context.view_layer.update(); z = m['pos'].z - 1.0; p = cam.at(*at, z); turn = Matrix.Translation(p) @ Matrix.Rotation(rad(m['head'] - head), 4, 'Z') @ Matrix.Scale(size, 4) @ Matrix.Translation(-m['pos'])
    kin = [root, *root.children_recursive]; lone = [o for o in O if o.type == 'LIGHT' and o.parent is None and o.name.split('.')[0].endswith('_b')]; twin = {}; W = {o: o.matrix_world.copy() for o in kin + lone}
    for o in kin + lone: c = place.link(o.copy()); twin[o] = c; c.parent = None
    for o in kin + lone: twin[o].matrix_world = turn @ W[o]
    done = {}
    for o, c in twin.items():
        if o.get('fixed'): del c['fixed']
        if o.type != 'LIGHT' or o.name.startswith('sun_b'): continue
        c.data = o.data.copy(); c.data.energy *= size ** 2; r = o.light_linking.receiver_collection
        if r:
            if r not in done: done[r] = place.only('twin ' + r.name, [twin.get(x, x) for x in r.objects]) if any(x in twin for x in r.objects) else r
            c.light_linking.receiver_collection = done[r]
    for o in lone:
        if o.name.startswith('sun_b'): bpy.data.objects.remove(twin.pop(o), do_unlink=True)      # the sun reaches both already
    q = Vector((p.x, p.y, place.SEA + .5)) + place.heading(head - 1.5) * reach(cam, p, head - 1.5); B['lamps'].add(monde.device(q, .9)); info2['light2'] = cam.project(q); info2['nose2'] = cam.project(twin[root].matrix_world @ Vector((0, 6.8, .2))); info2['centre2'] = cam.project(p)
    for t in ('RL', 'RR'): info2[t + '2'] = cam.project(twin[O[f'pod_{t}_tilt']].matrix_world @ Vector((0, 0, -2.2)))
old = monde.engines
def engines(m, V, P, B, tame, reach):
    old(m, V, P, B, tame, reach); info2.clear(); bpy.context.view_layer.update()
    if extra[0] == 'alone':
        for o in [B['roots'][1], *B['roots'][1].children_recursive]: o.hide_render = True
        for n in bpy.context.scene.world.node_tree.nodes:                  # no disc of the sun behind the words of the list
            if n.type == 'MATH' and abs(n.inputs[1].default_value - 11.5) < .01: n.inputs[1].default_value = n.inputs[2].default_value = 0
        B['ship'] -= set(B['roots'][1].children_recursive); return
    cam = monde.Cam(V, m['pos'], ASP[0])
    if extra[0] == 'drop': drop(cam, B)
    if extra[0] == 'crates': crates(cam, B)
    if extra[0] == 'prints': drop(cam, B, (.785, .610), 2.85, 7)
    if extra[0] == 'quiet': quiet(cam)
    if extra[0] in ('pair', 'over'): edge(cam, m, B)
    if extra[0] == 'pair': pair(cam, m, B)
monde.engines = engines
# prints of this window: centre (0..1), height in dp, metres over the ground, turn, lean, roll. The last two are on the ramp, as in monde.PRINTS
FOLK = (('mer', .170, .572, 146, .06, 20, -9, 3), ('chemin', .290, .580, 115, .07, 24, -9, -3), ('facade', .385, .548, 85, .10, 28, -9, 4))
def folk():
    """The same places in the numbers of monde.PRINTS, which speaks of the phone's frame."""
    W = monde.Cam(monde.view(3, ASP[0]), (0, 0, 0), ASP[0]); c = monde.Cam(monde.VIEW['ramp'], (0, 0, 0), 390 / 844); o = []
    for n, x, y, h, up, *turn in FOLK: u, v = c.project(W.at(x, y + h / 1440, G0 + up)); o.append((n, u * 390, v * 844, h * .75 / 1100 * W.th / c.th * 390, up, *turn))
    return tuple(o) + ALBUM[3:]
isle = monde.islet
def islet(P, at):
    """The terrace of the other device, in the evening light it needs to be seen from above."""
    isle(P, at); O = bpy.data.objects; to = place.only('isle', [O['islet'], O['islet_bed']])
    for loc, w, c in (((-9, 6, 9), 17000, (1.0, .56, .40)), ((10, -4, 8), 6500, (.62, .50, 1.0))): q = Vector((at.x, at.y, G0)); l = place.area('isle_light', q + place.TURN.to_3x3() @ Vector(loc), q, 6, w, c); l.visible_glossy = False; l.light_linking.receiver_collection = to
monde.islet = islet
BASE = {k: dict(v) for k, v in monde.VIEW.items()}; ALBUM, CABIN = monde.PRINTS, monde.CABIN
def job(words):
    name = words[0]; st, dp, cam, ex, tune, view = JOBS[name]; a = {**tune, **{k: float(v) for k, v in (x.split('=') for x in words[1:])}}; asp = dp[0] / dp[1]; extra[0], ASP[0] = ex, asp; x, y, th = a.pop('x', cam[0]), a.pop('y', cam[1]), a.pop('th', cam[2]); monde._loaded[0] = None
    monde.VIEW.update({k: dict(v) for k, v in BASE.items()}); monde.VIEW['flight' if st == 'arrival' else st].update(view, **({'az': a.pop('az')} if 'az' in a else {}))
    if asp > .9: monde.WIDE['flight' if st == 'arrival' else st] = (x, y, th)
    else: monde.VIEW[st].update(x=x, y=y, th=th / min(1, asp / (390 / 844)))
    monde.PRINTS = folk() if ex == 'prints' else ALBUM; monde.CABIN = tuple((*c[:3], c[3] * (.04 if ex == 'quiet' else 1)) for c in CABIN)
    out = f'{HERE}/out/{name}'; kw = {k: a.pop(k) for k in ('dist', 'ahead', 'drop', 'head', 'near') if k in a}; files = {'prints': [f'{HERE}/img/{n}.png' for n in ('a', 'b', 'c', 'd', 'e')]}.get(ex) if os.path.exists(f'{HERE}/img/a.png') else None
    if ex == 'pair': m = monde.moment(15, dist=kw['dist']); b, _ = monde.beacon(); kw['ahead'] = reach(monde.Cam(monde.view(15, asp), m['pos'], asp), m['pos'], m['head'] + b)
    i = monde.shot(st, w=int(a.pop('w', 825)), dp=dp, spp=int(a.pop('spp', 16)), out=out, no_prints=ex == 'crates', pictures=files, tune=a, **kw); i.update(info2); json.dump(i, open(out + '.json', 'w'), indent=1)
if __name__ == '__main__':
    for j in sys.argv[sys.argv.index('--') + 1:]: job(j.split())
