"""The one place of Tetrapod: a basalt terrace at the edge of a tidal flat, far rocks, sky, mist, clouds of steam.
Metres. The ship lands at the origin, nose to +y. Terrace top at G, sea at SEA. Flights leave along ROUTE."""
import bpy, math, random, os
import numpy as np
from mathutils import Vector, Matrix
from kit import *
from mats import N
G_ = G                                                             # mesh maker of the kit; from here on G is the height of the terrace
HERE = os.path.dirname(os.path.abspath(__file__)); G, SEA = -2.70, -3.30
UP = math.radians(-78.5)                                           # what is "up" on the screen when the camera looks down
TURN = Matrix.Rotation(UP - math.pi / 2, 4, 'Z')                   # from the flight frame (y = up on the screen) to the world
FAR = 170.0                                                        # metres flown when the chosen picture of the flight is reached
def heading(h): return TURN.to_3x3() @ Vector((math.sin(math.radians(h)), math.cos(math.radians(h)), 0))
W0 = heading(13) * FAR                                             # ground under the ship in that picture
SUN = Vector((math.cos(math.radians(-39.9)), math.sin(math.radians(-39.9)), 0))
def sun_dir(el): return (SUN + Vector((0, 0, math.tan(math.radians(el))))).normalized()
VISITOR = Vector((1.0, 25.0, 0))                                   # second landing place, on the same terrace
# Two hours of the same place. a: seen from the ground, b: seen from above
PAL = {
 'aube': dict(sky=((1.0, .74, .56), (.86, .70, .67), (.40, .50, .66), (.60, .52, .52), .95, (.9, .55, .35), .35), over=((1.0, .78, .62), (.80, .72, .74), (.46, .56, .72), (.55, .50, .50), 1.15, (1, .75, .55), .5), cloud=((1.12, 1.08, 1.04), (1.5, 1.2, 1.0)),
   steam_col=(.95, .93, .94, 1), misty=.65, shade=.45, air=((.50, .52, .60), (1.0, .78, .62), 210), air_b=((.78, .70, .71), (1.1, .90, .80), 27), rocks=((.58, .52, .56), (.95, .74, .62)), stone=2.2, mist=(.80, .71, .70), sun=(5.0, (1.0, .78, .58)), sun_b=(4.0, (1.0, .86, .72)), rocklit=(3.6, (1.0, .80, .62)), gold=(9000, (1.0, .78, .55)),
   slab=((.17, .16, .16), (.26, .245, .24), (.13, .125, .125), (.32, .30, .28), (.09, .088, .09)), sand=((.46, .38, .34), (.60, .51, .46), (.34, .27, .25), (.30, .245, .23)), pool=((.42, .44, .50), (.26, .32, .40), (.50, .52, .58), (.85, .74, .68)), water=(.05, .07, .08), lamp=1.0, studio=1.3, tint=(.95, 1.0, 1.08), expo=(.35, .25), sat=(1.22, 1.16), bloom=(.06, .07)),
 'soir': dict(sky=((.62, .235, .15), (.120, .050, .098), (.012, .012, .036), (.05, .031, .044), .46, (.80, .33, .19), .24), over=((.85, .34, .20), (.34, .17, .25), (.10, .085, .17), (.17, .10, .13), .75, (1, .62, .42), .62), cloud=((.55, .5, .7), (1.6, .80, .46)),
   air=((.050, .034, .058), (.30, .125, .075), 130), air_b=((.250, .118, .190), (1.0, .38, .30), 27), rocks=((.20, .078, .080), (.34, .135, .080)), stone=1.0, mist=(.115, .056, .070), sun=(5.0, (1.0, .50, .24)), sun_b=(3.0, (1.0, .55, .34)), rocklit=(3.6, (1.0, .56, .36)), gold=(15000, (1.0, .52, .22)),
   slab=((.030, .027, .029), (.050, .043, .043), (.022, .019, .020), (.07, .06, .055), (.010, .009, .010)), sand=((.108, .066, .070), (.182, .116, .116), (.056, .034, .040), (.052, .034, .034)), pool=((.080, .046, .066), (.024, .016, .040), (.105, .062, .120), (.270, .130, .120)), water=(.014, .012, .015), lamp=1.0, studio=1.0, tint=None, expo=(.45, .30), sat=(1.22, 1.15), bloom=(.085, .09)),
}
def smooth(x, a, b): t = min(1, max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t)
def fbm(x, y, seed=0, oct=5, s=1.0):
    """Value noise on arrays."""
    rg = np.random.RandomState(seed); g = rg.rand(256, 256); o = np.zeros_like(x); a, t = 1.0, 0
    for _ in range(oct):
        X_, Y_ = x * s + 131.7, y * s + 77.3; i, j = np.floor(X_).astype(int), np.floor(Y_).astype(int); u, v = X_ - i, Y_ - j; u, v = u * u * (3 - 2 * u), v * v * (3 - 2 * v); q = lambda a_, b_: g[(i + a_) % 256, (j + b_) % 256]
        o += a * ((q(0, 0) * (1 - u) + q(1, 0) * u) * (1 - v) + (q(0, 1) * (1 - u) + q(1, 1) * u) * v); t += a; a *= .5; s *= 2.03
    return o / t
def value(k, name, v): n = k.n('ShaderNodeValue'); n.name = name; n.outputs[0].default_value = v; return n.outputs[0]
def set_value(name, v):
    """Sets every node of that name in the world: 'over' (0 ground view, 1 view from above) and the others."""
    for t in [m.node_tree for m in bpy.data.materials if m.node_tree] + [w.node_tree for w in bpy.data.worlds if w.node_tree]:
        n = t.nodes.get(name)
        if n and n.type == 'VALUE': n.outputs[0].default_value = v
def link(o, col=None): (col or bpy.context.scene.collection).objects.link(o); return o
# ---------- light ----------
def area(name, loc, at, size, power, col, sy=None, M=None):
    d = bpy.data.lights.new(name, 'AREA'); d.shape = 'RECTANGLE'; d.size = size; d.size_y = sy or size; d.energy = power; d.color = col; o = link(bpy.data.objects.new(name, d)); m = Matrix.Translation(loc) @ (Vector(at) - Vector(loc)).to_track_quat('-Z', 'Y').to_matrix().to_4x4(); o.matrix_world = M @ m if M else m; o.visible_camera = False; return o
def point(name, loc, power, col, r=.1, par=None):
    d = bpy.data.lights.new(name, 'POINT'); d.energy = power; d.color = col; d.shadow_soft_size = r; o = link(bpy.data.objects.new(name, d)); o.location = loc; o.parent = par; o.visible_camera = False; return o
def sunlight(name, d_, power, col, angle):
    d = bpy.data.lights.new(name, 'SUN'); d.energy = power; d.color = col; d.angle = math.radians(angle); o = link(bpy.data.objects.new(name, d)); o.rotation_euler = Vector(d_).to_track_quat('Z', 'Y').to_euler(); return o
def only(name, objs, exclude=False):
    c = bpy.data.collections.new(name); [c.objects.link(o) for o in objs]
    if exclude:
        for q in c.collection_objects: q.light_linking.link_state = 'EXCLUDE'
    return c
# ---------- sky and air ----------
def sky(P):
    w = bpy.data.worlds.new('heure'); bpy.context.scene.world = w; w.use_nodes = True; t = w.node_tree; t.nodes.clear(); k = N.__new__(N); k.t = t; d = k.n('ShaderNodeTexCoord').outputs['Generated']; x, y, z = k.n('ShaderNodeSeparateXYZ', i0=d).outputs
    def one(sun, warm, rose, high, low, power, haze, cover):
        """Sky painted by height, a soft sun behind the haze, torn high cloud."""
        r = k.n('ShaderNodeValToRGB', i0=k.math('MULTIPLY_ADD', z, .5, .5)); e = r.color_ramp.elements; e[0].position, e[0].color = .0, (*low, 1); e[1].position, e[1].color = 1.0, (high[0] * .5, high[1] * .55, high[2] * .7, 1)
        for p, c in ((.495, low), (.515, warm), (.58, rose), (.74, high)): e.new(p).color = (*c, 1)
        v = k.math('MAXIMUM', k.n('ShaderNodeVectorMath', {'operation': 'DOT_PRODUCT'}, i0=d, i1=tuple(sun)).outputs['Value'], 0.0); g = k.math('ADD', k.math('MULTIPLY', k.math('POWER', v, 9.0), .9), k.math('ADD', k.math('MULTIPLY', k.math('POWER', v, 90.0), 1.6), k.math('MULTIPLY', k.ramp(v, .99984, .99996), k.math('MULTIPLY_ADD', k.n('ShaderNodeLightPath').outputs['Is Camera Ray'], 11.5, .5))))
        zz = k.math('ADD', k.math('MAXIMUM', z, .02), .12); pl = k.n('ShaderNodeCombineXYZ', i0=k.math('DIVIDE', x, zz), i1=k.math('DIVIDE', y, zz)).outputs[0]; c = k.noise(k.n('ShaderNodeMapping', Vector=pl, Scale=(.50, 1.5, 1), Rotation=(0, 0, .5)).outputs[0], 1.0, 9.0, .60); c = k.math('MULTIPLY', k.ramp(c, .47, .72), k.ramp(z, .03, .16)); a, b = P['cloud']
        col = k.mix(k.math('MULTIPLY', c, cover), r.outputs[0], k.mix(k.ramp(v, .2, .95), tuple(q * f for q, f in zip(rose, a)), b)); return k.n('ShaderNodeBackground', Color=k.n('ShaderNodeVectorMath', i0=col, i1=k.n('ShaderNodeVectorMath', {'operation': 'SCALE'}, i0=haze, Scale=g).outputs[0]).outputs[0], Strength=power).outputs[0]
    m = k.n('ShaderNodeMixShader', i0=value(k, 'over', 0), i1=one(sun_dir(P.get('sun_el', 3.4)), *P['sky']), i2=one(sun_dir(11.3), *P['over'])); t.links.new(m.outputs[0], k.n('ShaderNodeOutputWorld').inputs[0])
def air(k, shader, P, D=None):
    """Haze of the evening. From the ground it thickens with distance; from above it starts past the ship ('start')."""
    g = k.n('ShaderNodeNewGeometry'); dist = k.n('ShaderNodeCameraData').outputs['View Distance']; over = value(k, 'over', 0); dot = lambda s: k.n('ShaderNodeVectorMath', {'operation': 'DOT_PRODUCT'}, i0=g.outputs['Incoming'], i1=tuple(-s)).outputs['Value']
    one = lambda dd, D_: k.math('SUBTRACT', 1.0, k.math('EXPONENT', k.math('DIVIDE', dd, -D_))); (fa, na, da), (fb, nb, db) = P['air'], P['air_b']
    f = k.n('ShaderNodeMix', {'data_type': 'FLOAT'}, i0=over, i2=one(dist, D or da), i3=one(k.math('MAXIMUM', k.math('SUBTRACT', dist, value(k, 'start', 60.0)), 0.0), db)).outputs[0]; c = k.mix(over, k.mix(k.ramp(dot(sun_dir(3.4)), .78, 1.0), fa, na), k.mix(k.ramp(dot(sun_dir(11.3)), .45, 1.0), fb, nb))
    return k.n('ShaderNodeMixShader', i0=k.math('MULTIPLY', f, k.n('ShaderNodeLightPath').outputs['Is Camera Ray']), i1=shader, i2=k.n('ShaderNodeEmission', Color=c, Strength=1.0).outputs[0]).outputs[0]
def mist(cam, f, dist, z, h, col, alpha, seed):
    """Bank of mist: one upright sheet far from the ship, torn by noise and faded on every side."""
    k = N('mist'); uv = k.n('ShaderNodeTexCoord').outputs['UV']; u, v, _ = k.n('ShaderNodeSeparateXYZ', i0=uv).outputs; n = k.noise(k.n('ShaderNodeMapping', Vector=uv, Location=(seed, seed * 2, 0), Scale=(7, 1.6, 1)).outputs[0], 1.0, 8.0, .58)
    top = k.ramp(k.math('ADD', v, k.math('MULTIPLY', k.math('SUBTRACT', n, .5), .9)), .95, .15); a = k.math('MULTIPLY', k.math('MULTIPLY', top, k.ramp(n, .25, .65, .35, 1)), alpha); a = k.math('MULTIPLY', a, k.ramp(v, 0, .40)); e = k.n('ShaderNodeEmission', Color=(*col, 1)).outputs[0]
    m = k.out(k.n('ShaderNodeMixShader', i0=k.math('MULTIPLY', a, k.n('ShaderNodeLightPath').outputs['Is Camera Ray']), i1=k.n('ShaderNodeBsdfTransparent').outputs[0], i2=e).outputs[0]); r_ = f.cross(Vector((0, 0, 1))); c = Vector(cam) + f * dist; w = dist * 1.6; me = bpy.data.meshes.new('mist')
    me.from_pydata([(a_.x, a_.y, z + (h if i > 1 else 0)) for i, a_ in enumerate((c - r_ * w, c + r_ * w, c + r_ * w, c - r_ * w))], [], [(0, 1, 2, 3)]); l = me.uv_layers.new()
    for i, t in enumerate(((0, 0), (1, 0), (1, 1), (0, 1))): l.data[i].uv = t
    me.materials.append(m); return link(bpy.data.objects.new('mist', me))
# ---------- far rocks ----------
def mesa(m, cx, cy, R0, H, seed, z):
    """A worn table of rock: a few broad faces, soft ledges, an uneven top."""
    n, nz = 360, 110; a = np.linspace(0, 2 * math.pi, n, endpoint=False); u = np.concatenate([np.linspace(0, 1, nz), np.ones(24)]); q = np.concatenate([np.zeros(nz), np.linspace(.04, 1, 24)]); A_, U_ = np.meshgrid(a, u); Q_ = np.meshgrid(a, q)[1]; c, s = np.cos(A_), np.sin(A_)
    f = lambda k, sd, vz=0, oc=3: fbm(c * k + 9 + U_ * vz, s * k + 9 - U_ * vz * .6, seed * 7 + sd, oc) - .5
    ph = np.random.RandomState(seed).rand(5) * 6.28; flat = sum(np.abs(np.cos((A_ - p) * k_)) * w_ for p, k_, w_ in zip(ph, (1, 1.5, 2.5), (.10, .16, .12)))
    ht = H * (.62 + .60 * (f(1.2, 3, 0, 2) + .5)) * (1 + .10 * f(3.2, 4)); ht = ht * (1 - Q_ ** .7) + ht[0].mean() * Q_ ** .7; led = sum(w_ * np.clip((U_ - l - f(2.0, 5) * .10) / .07, 0, 1) for l, w_ in ((.30, .09), (.56, .08), (.80, .07))); foot = np.clip(1 - U_ / (.34 + f(2.4, 6) * .20), 0, 1) ** 1.7
    r = R0 * (1.02 - flat * .8 + f(1.6, 1, .1) * .55 - led - .12 * U_ + .75 * foot + f(8, 2, .4, 3) * .16 * (1 - foot * .6) - .10 * np.clip((U_ - .90) / .10, 0, 1) ** 2) * (1 - Q_); h = z + ht * U_ + (fbm(c * r / R0 * 1.6 + 40, s * r / R0 * 1.6 + 40, seed + 3, 3) - .5) * .16 * H * np.clip(Q_ * 3, 0, 1)
    v = np.stack([cx + c * r, cy + s * r * .82, h], 2).reshape(-1, 3); k = len(u); i = np.arange((k - 1) * n); j = i - i % n + (i + 1) % n; fa = np.stack([i, j, j + n, i + n], 1); b = Builder(); b.put((v, fa.ravel(), np.full(len(fa), 4, np.int32)), 0); return b.obj(f'mesa{seed}', [m], 60)
def far_rock(P, dist, H):
    """Stone seen through a lot of evening air: its foot is lost in the haze, its top keeps some shape."""
    k = N('far'); co = k.n('ShaderNodeTexCoord').outputs['Object']; ge = k.n('ShaderNodeNewGeometry'); q = 1 / H; b_ = P['stone']; t = lambda c: tuple(min(1, x * b_) for x in c)
    a = k.noise(k.n('ShaderNodeMapping', Vector=co, Scale=(q * .5, q * .5, q * 9)).outputs[0], 1.0, 5.0, .6); b = k.noise(co, q * 5, 8.0, .62); c = k.mix(k.ramp(a, .40, .62), t((.15, .088, .078)), t((.25, .145, .118))); c = k.mix(k.ramp(b, .42, .68, 0, .6), c, t((.075, .045, .045)))
    p = k.n('ShaderNodeBsdfDiffuse', Color=c, Normal=k.n('ShaderNodeBump', Strength=.6, Distance=H * .035, Height=k.math('ADD', b, k.math('MULTIPLY', a, .5))).outputs[0]).outputs[0]
    v = k.n('ShaderNodeVectorMath', {'operation': 'DOT_PRODUCT'}, i0=ge.outputs['Incoming'], i1=tuple(-sun_dir(3.4))).outputs['Value']; z = k.n('ShaderNodeSeparateXYZ', i0=ge.outputs['Position']).outputs[2]; base = 1 - math.exp(-dist / 620); f = k.ramp(k.math('ADD', z, k.math('MULTIPLY', k.math('SUBTRACT', k.noise(co, q * 1.6, 3.0), .5), H * .35)), G, G + H * .75, min(.97, base + .42), base)
    a_ = k.n('ShaderNodeMixShader', i0=f, i1=p, i2=k.n('ShaderNodeEmission', Color=k.mix(k.ramp(v, .80, 1.0), *P['rocks'])).outputs[0]).outputs[0]; return k.out(k.n('ShaderNodeMixShader', i0=k.ramp(z, G + H * .02, G + H * .24), i1=k.n('ShaderNodeBsdfTransparent').outputs[0], i2=a_).outputs[0])
# distance, bearing in the world (degrees), radius, height, seed. First group stands behind the landed ship, second one on the side of the ramp
ROCKS = ((420, -77.4, 40, 74, 54), (640, -69.9, 46, 50, 55), (820, -53.4, 120, 74, 56), (1500, -61.4, 170, 92, 57), (1900, -80.9, 260, 150, 58)), ((640, -30.5, 44, 40, 56), (900, -24, 80, 44, 57), (1500, -27.5, 170, 84, 58), (1700, -11, 200, 60, 59), (900, -96, 90, 60, 61), (1400, -106, 160, 80, 62), (1300, 14, 130, 70, 63), (430, 2.0, 42, 72, 60))
def rocks(P):
    for n, (set_, d) in enumerate(zip(ROCKS, ((.554, .828, .16), (-.72, -.69, .16)))):
        q = [mesa(far_rock(P, dist, H), dist * math.cos(math.radians(b)) - 11.5 * (n == 0), dist * math.sin(math.radians(b)) + 24 * (n == 0), R0, H, sd, G - 2) for dist, b, R0, H, sd in set_]
        l = sunlight('rocklight', d, *P['rocklit'], 2.0); l.light_linking.receiver_collection = only(f'far rocks {n}', q)
# ---------- terrace ----------
def grid(r, x0, x1, y0, y1):
    out = []; dx, dy = 1.5 * r, math.sqrt(3) * r
    for i in range(int(x0 / dx), int(x1 / dx) + 1):
        for j in range(int(y0 / dy), int(y1 / dy) + 1): out.append((i * dx, j * dy + (i % 2) * dy / 2))
    return np.array(out)
def columns(name, mat, cells, r, seed=0, depth=14, tilt=.05):
    rg = random.Random(seed); b = Builder()
    for x, y, z in cells:
        a = rg.uniform(-5, 5); q = r * rg.uniform(.93, .985); pts = [(q * math.cos(math.radians(60 * i + a)) * rg.uniform(.96, 1.03), q * math.sin(math.radians(60 * i + a)) * rg.uniform(.96, 1.03)) for i in range(6)]
        v, l, n = prism(pts, depth, r * .07); v = v.copy(); top = v[:, 2] > depth * .5; v[top, 2] += (v[top, 0] * rg.uniform(-tilt, tilt) + v[top, 1] * rg.uniform(-tilt, tilt)); v += (x, y, z - depth); b.put((v, l, n), 0)
    return b.obj(name, [mat], 40)
def stone(P):
    """Worn wet basalt."""
    k = N('slab'); co = k.n('ShaderNodeTexCoord').outputs['Object']; ge = k.n('ShaderNodeNewGeometry'); isl = ge.outputs['Random Per Island']; a = k.noise(co, .33, 6, .62); b = k.noise(co, 3.2, 10, .68); f = k.noise(co, 22.0, 6, .7); wet = k.ramp(k.math('ADD', a, k.math('MULTIPLY', k.math('SUBTRACT', b, .5), .25)), .30, .47); c0, c1, c2, c3, c4 = P['slab']
    col = k.mix(k.math('MULTIPLY', isl, .7), c0, c1); col = k.mix(k.ramp(b, .45, .72), col, c2); col = k.mix(k.ramp(f, .60, .75, 0, .5), col, c3); col = k.mix(k.math('MULTIPLY', wet, .75), col, c4)
    bv = k.n('ShaderNodeBevel', {'samples': 4}, Radius=.05).outputs[0]; bp = k.n('ShaderNodeBump', Strength=k.math('MULTIPLY_ADD', wet, -.62, .75), Distance=.035, Height=k.math('ADD', b, k.math('MULTIPLY', f, .5)), Normal=bv).outputs[0]
    return k.out(air(k, k.n('ShaderNodeBsdfPrincipled', Base_Color=col, Roughness=k.math('MULTIPLY_ADD', wet, -.44, .56), Normal=bp).outputs[0], P))
def edge(x, y):
    """Metres inside the terrace (negative: past its edge). The sea lies past two sides that meet at a worn corner."""
    a, b = (np.array((math.cos(math.radians(t)), math.sin(math.radians(t)))) for t in (-88, -14)); da, db = 19.0 - (x * a[0] + y * a[1]), 17.5 - (x * b[0] + y * b[1]); k = 9.0; h = np.clip(.5 + .5 * (db - da) / k, 0, 1); return db * (1 - h) + da * h - k * h * (1 - h) + (fbm(x, y, 9, 3, .10) - .5) * 9
def terrace(P):
    r = 1.75; c = grid(r, -62, 34, -34, 62); x, y = c.T; e = edge(x, y); rn = np.random.RandomState(11).rand(len(x)); n = fbm(x, y, 3, 4, .10); m = stone(P)
    down = np.clip((3.2 - e) / 1.6, 0, 9); h = G + (rn - .5) * .05 - np.floor(down) * (.10 + .10 * rn) - np.clip(-e, 0, 9) * .16 * (rn > .35) + (e < 2.5) * (rn > .90) * .55 - np.clip((e - 8) / 10, 0, 1) * np.clip((np.hypot(x, y) - 14) / 10, 0, 1) * 0
    q = (h > SEA + .07) & (e > -7); columns('slabs', m, np.column_stack([x, y, h])[q], r, 3, 3); w = e > 4.2; puddle('bed', wet_bed(P), c[w], r)
def puddle(name, m, cells, r):
    v = np.array([(x + r * math.cos(math.radians(60 * i)), y + r * math.sin(math.radians(60 * i)), G - .14) for x, y in cells for i in range(6)]); b = Builder(); b.put(G_(v, [tuple(range(i, i + 6)) for i in range(0, len(v), 6)]), 0); return b.obj(name, [m], 40)
def wet_bed(P):
    """Water that sleeps in the joints of the terrace."""
    k = N('bed'); co = k.n('ShaderNodeTexCoord').outputs['Object']; a = k.noise(k.n('ShaderNodeMapping', Vector=co, Scale=(.5, .95, 1), Rotation=(0, 0, .35)).outputs[0], 1.0, 8.0, .58); b = k.noise(co, .11, 4.0, .5)
    bp = k.n('ShaderNodeBump', Strength=k.math('MULTIPLY', k.ramp(b, .35, .65, .25, 1.0), .30), Distance=.10, Height=a).outputs[0]; return k.out(air(k, k.n('ShaderNodeBsdfPrincipled', Base_Color=(*P['water'], 1), Roughness=k.ramp(b, .35, .7, .05, .13), IOR=1.33, Normal=bp).outputs[0], P))
SHORE = 105.0                                                      # metres of open water between the terrace and the tidal flat, along the route
def flat(P, seed=4.0, creeks=True):
    """Sea and tidal sand in one surface. Fine wind ripples, damp edges, winding creeks; beyond the terrace the water stays open."""
    k = N('flat'); M = lambda *a: a[0] if len(a) == 1 else k.math('MULTIPLY', a[0], M(*a[1:])); A = lambda a, b: k.math('ADD', a, b); inv = lambda a: k.math('SUBTRACT', 1.0, a); wo = k.n('ShaderNodeTexCoord').outputs['Object']
    # the ground in the flight frame, so that the picture chosen for the flight is found again at W0
    co = k.n('ShaderNodeMapping', {'vector_type': 'TEXTURE'}, Vector=wo, Location=(W0.x, W0.y, 0), Rotation=(0, 0, UP - math.pi / 2)).outputs[0]; at = k.n('ShaderNodeVectorMath', i0=co, i1=(seed * 31.7, seed * 17.3, 0)).outputs[0]; mp = lambda sc, rot=0: k.n('ShaderNodeMapping', Vector=at, Scale=sc, Rotation=(0, 0, rot)).outputs[0]
    push = lambda sc, am, d=4.0: k.n('ShaderNodeVectorMath', i0=at, i1=k.n('ShaderNodeVectorMath', {'operation': 'SCALE'}, i0=k.n('ShaderNodeTexNoise', Vector=at, Scale=sc, Detail=d).outputs['Color'], Scale=am).outputs[0]).outputs[0]
    x, y0, _ = k.n('ShaderNodeSeparateXYZ', i0=co).outputs; Q = 74.0; num = k.math('ROUND', k.math('DIVIDE', y0, Q)); y = k.math('SUBTRACT', y0, M(num, Q)); xs = A(x, M(num, 41.3)); small = k.noise(mp((.55, .8, 1), .4), 1.0, 6.0, .55); sin = lambda f_, a_, p_: M(k.math('SINE', k.math('MULTIPLY_ADD', xs, f_, p_ + seed)), a_)
    mid_ = A(A(k.math('MULTIPLY_ADD', x, .12, -8.5), sin(.31, 2.3, .6)), A(M(sin(.83, .75, 2.0), k.ramp(k.math('ABSOLUTE', x), 9.0, 18.0, 1.0, .2)), M(k.math('SUBTRACT', k.noise(mp((.22, .22, 1)), 1.0, 3.0), .5), 4.0))); mid_ = A(mid_, M(k.ramp(k.math('ABSOLUTE', x), 9.0, 30.0), k.math('SUBTRACT', k.noise(mp((.045, .02, 1)), 1.0, 3.0, .6), .48), 42.0)); wide = M(k.math('MULTIPLY_ADD', k.noise(mp((.16, .16, 1)), 1.0, 2.0), 3.6, -.35), 1.2)
    creek = k.math('SUBTRACT', k.math('ABSOLUTE', k.math('SUBTRACT', y, mid_)), wide) if creeks else 99.0; shore = M(A(k.math('SUBTRACT', y0, SHORE - FAR), M(k.math('SUBTRACT', k.noise(mp((.035, .06, 1), .3), 1.0, 5.0, .55), .5), 60.0)), .25)
    lvl = A(k.math('MINIMUM', creek, shore), M(k.math('SUBTRACT', small, .5), 1.5)); wet_t = A(M(k.ramp(lvl, .05, -.02), .30), M(k.ramp(lvl, .0, -.95), .66)); damp = k.ramp(lvl, .0, 1.5, 1, 0); foam = M(k.ramp(k.math('ABSOLUTE', k.math('SUBTRACT', lvl, .05)), .05, .0), k.ramp(small, .45, .60)); deep = k.ramp(lvl, .0, -1.5)
    rib = k.n('ShaderNodeTexWave', {'bands_direction': 'Y'}, Vector=push(.30, 2.6), Scale=.72, Distortion=1.6, Detail=2.0, Detail_Scale=1.0, Detail_Roughness=.5).outputs[1]; where = k.ramp(k.noise(mp((.10, .16, 1), .3), 1.0, 4.0, .5), .36, .62, .12, 1.0); fine = k.noise(co, 14.0, 8.0, .75); mid = k.noise(co, 1.5, 6.0, .6)
    h = A(A(M(rib, where, .55), M(fine, .16)), M(mid, .55)); bp = k.n('ShaderNodeBump', Strength=M(k.math('MULTIPLY_ADD', wet_t, -.6, 1.0), k.math('MULTIPLY_ADD', damp, -.30, 1.0)), Distance=.065, Height=h).outputs[0]; rp = k.n('ShaderNodeBump', Strength=.10, Distance=.05, Height=k.noise(mp((2.2, 5.0, 1), .5), 1.0, 4.0, .6)).outputs[0]; s0, s1, s2, s3 = P['sand']; p0, p1, p2, p3 = P['pool']
    dry = k.mix(fine, s0, s1); dry = k.mix(M(k.ramp(rib, .35, .0), where, .45), dry, s2); c = k.mix(damp, dry, s3); c = k.mix(M(foam, .30), c, (.40, .30, .30)); sand = k.n('ShaderNodeBsdfPrincipled', Base_Color=c, Roughness=k.math('MULTIPLY_ADD', damp, -.34, .86), Normal=bp).outputs[0]
    # water from above: a dark bed that holds a little sky, with threads of current
    pool = k.n('ShaderNodeMixShader', i0=.05, i1=k.n('ShaderNodeBsdfDiffuse', Color=(.030, .020, .026, 1)).outputs[0], i2=k.n('ShaderNodeBsdfGlossy', Color=(.80, .66, .82, 1), Roughness=.09, Normal=rp).outputs[0]).outputs[0]; flow = k.noise(k.n('ShaderNodeMapping', Vector=push(.25, 2.0), Scale=(.45, 2.6, 1), Rotation=(0, 0, -math.atan(.12))).outputs[0], 1.0, 4.0, .55)
    gl = M(k.ramp(k.noise(mp((3.0, 16.0, 1), .15), 1.0, 2.0, .5), .66, .74), k.ramp(k.noise(mp((.5, .8, 1)), 1.0, 2.0), .50, .62), k.ramp(x, 1.0, -5.0), 1.6); lit = k.n('ShaderNodeEmission', Color=k.mix(k.ramp(flow, .40, .68), k.mix(deep, p0, p1), k.mix(k.ramp(x, 2.0, -7.0), p2, p3))).outputs[0]; pool = k.n('ShaderNodeAddShader', i0=k.n('ShaderNodeAddShader', i0=pool, i1=lit).outputs[0], i1=k.n('ShaderNodeEmission', Color=(1, .62, .38, 1), Strength=gl).outputs[0]).outputs[0]
    # water from the ground: a mirror of the sky
    b = k.noise(wo, .11, 4.0, .5); wa = k.noise(k.n('ShaderNodeMapping', Vector=wo, Scale=(.5, .95, 1), Rotation=(0, 0, .35)).outputs[0], 1.0, 8.0, .58); wb = k.n('ShaderNodeBump', Strength=M(k.ramp(b, .35, .65, .25, 1.0), .30), Distance=.10, Height=wa).outputs[0]; mirror = k.n('ShaderNodeBsdfPrincipled', Base_Color=(*P['water'], 1), Roughness=k.ramp(b, .35, .7, .05, .13), IOR=1.33, Normal=wb).outputs[0]
    face = k.ramp(k.math('ABSOLUTE', k.n('ShaderNodeSeparateXYZ', i0=k.n('ShaderNodeNewGeometry').outputs['Incoming']).outputs[2]), .35, .80); sea = k.n('ShaderNodeMixShader', i0=face, i1=mirror, i2=pool).outputs[0]; wet = k.n('ShaderNodeMix', {'data_type': 'FLOAT'}, i0=face, i2=k.ramp(lvl, .05, -.25), i3=wet_t).outputs[0]
    sand = k.n('ShaderNodeMixShader', i0=k.math('MULTIPLY_ADD', face, -.72, .72), i1=sand, i2=mirror).outputs[0]                # wet sand seen along the ground shines like the sea
    m = k.out(air(k, k.n('ShaderNodeMixShader', i0=wet, i1=sand, i2=sea).outputs[0], P, 150)); bpy.ops.mesh.primitive_plane_add(size=5000, location=(0, 0, SEA)); o = bpy.context.object; o.name = 'flat'; o.data.materials.append(m)
def islet(P, at):
    """The terrace of the other device, where the flight ends."""
    r = 1.75; c = grid(r, -22, 22, -22, 22); x, y = c.T; d = np.hypot(x, y) + (fbm(x + 50, y, 21, 3, .14) - .5) * 9; rn = np.random.RandomState(5).rand(len(x)); h = G + (rn - .5) * .05 - np.floor(np.clip((d - 9.5) / 1.7, 0, 9)) * (.10 + .10 * rn); q = h > SEA + .07
    o = columns('islet', bpy.data.materials['slab'], np.column_stack([x + 42, y - 31, h])[q], r, 17, 3); o.location = (at.x - 42, at.y + 31, 0); o = puddle('islet_bed', bpy.data.materials['bed'], c[d < 9], r); o.location = (at.x, at.y, 0)
def markers(name, centre, angles, r=11.0, power=1.0):
    """Ring of small lamps round a landing place."""
    b = Builder()
    for t in angles:
        a = math.radians(t); x, y = centre[0] + r * math.cos(a), centre[1] + r * math.sin(a); b.put(lathe([(0, 0), (.16, 0), (.15, .10), (.10, .14), (0, .14)], 20), 1, T(x, y, G - .02)); b.put(lathe([(0, .10), (.085, .13), (.07, .20), (0, .225)], 20), 5, T(x, y, G - .02)); point('marker', (x, y, G + .42), 26 * power, (1, .42, .12), .1)
    M = list(bpy.data.objects['hull'].data.materials); m = M[5].copy(); m.name = 'marker'; m.node_tree.nodes['power'].inputs[1].default_value = 16 * power; M[5] = m; b.obj('markers_' + name, M, 40)
# ---------- steam ----------
def steam(P_, centre, amount=1.0, col=(.93, .94, .96, 1)):
    """What still hangs round a landed ship: a thin sheet under the hull and low billows that roll out from the four pods."""
    g = G - .02; k = N('smoke'); M = lambda *a: a[0] if len(a) == 1 else k.math('MULTIPLY', a[0], M(*a[1:])); A = lambda a, b: k.math('ADD', a, b); Sb = lambda a, b: k.math('SUBTRACT', a, b); mx = lambda a, b: k.math('MAXIMUM', a, b); o = k.n('ShaderNodeTexCoord').outputs['Object']
    wob = lambda v, sc, am: k.n('ShaderNodeVectorMath', i0=v, i1=k.n('ShaderNodeVectorMath', {'operation': 'MULTIPLY_ADD'}, i0=k.n('ShaderNodeTexNoise', Vector=v, Scale=sc, Detail=2.0).outputs['Color'], i1=(am,) * 3, i2=(-am / 2,) * 3).outputs[0]).outputs[0]; q = wob(wob(o, .30, 2.6), 1.1, .9); x, y, z = k.n('ShaderNodeSeparateXYZ', i0=q).outputs; z0 = k.n('ShaderNodeSeparateXYZ', i0=o).outputs[2]; h = Sb(z, g)
    hi = k.noise(k.n('ShaderNodeMapping', Vector=o, Scale=(1, 1, .15)).outputs[0], .30, 2.0, .5); f = k.noise(q, .75, 9.0, .60); f2 = k.noise(q, 2.6, 6.0, .60); tot = None
    for i, p in enumerate(P_):
        dx, dy = Sb(x, p[0]), Sb(y, p[1]); d = k.math('SQRT', A(M(dx, dx), M(dy, dy))); hh = M(k.ramp(hi, .36, .66, .30, 1.7), k.ramp(d, .7, 2.6, .5, 1), k.ramp(d, 4.4, 2.6, .10, 1), (1.0, .8, 1.15, .9)[i]); a = M(k.ramp(k.math('DIVIDE', h, hh), 1.15, .25), k.ramp(d, 4.6, 3.4)); tot = a if tot is None else mx(tot, a)
    ex, ey = M(Sb(x, centre[0]), 1 / 9.4), M(A(Sb(y, centre[1]), .7), 1 / 8.8); tot = mx(tot, M(k.ramp(k.math('SQRT', A(M(ex, ex), M(ey, ey))), 1.0, .55), k.ramp(h, k.ramp(hi, .4, .6, .55, 1.3), .0), .55)); den = Sb(A(M(tot, 1.5), A(M(Sb(f, .5), 2.5), M(Sb(f2, .5), .8))), .62); foot = A(z0, Sb(k.noise(q, .9, 7.0, .62), .5)); den = M(k.ramp(den, .0, .62), k.ramp(tot, .02, .30), k.ramp(foot, g - .35, g + .20))
    m = k.out(None, k.n('ShaderNodeVolumePrincipled', Color=col, Density=M(den, .75 * amount), Anisotropy=.15).outputs[0]); bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, 0)); b = bpy.context.object; b.name = 'smoke'; b.data.transform(Matrix.Translation((centre[0], centre[1] - .5, g + 1.9)) @ Matrix.Diagonal((26, 26, 6.4, 1))); b.data.materials.append(m)
    for c in 'xy': pass
    return b
import itertools; _turn, _last = itertools.count(), []
# x, depth from the lift camera, radius, height of the crest
HEAPS = [(-10.5, 33, 3.6, 2.7), (-5.2, 35, 2.6, 2.2), (-1.2, 33, 4.2, 3.0), (4.4, 35, 2.4, 2.1), (8.0, 32, 3.4, 2.8), (12.6, 34, 3.2, 2.4), (-7.6, 27, 2.6, 1.7), (2.2, 26, 1.7, 1.4), (6.2, 26, 2.9, 2.0), (-2.6, 25, 2.1, 1.5), (10.8, 27, 2.2, 1.7), (-6.8, 20, 1.5, .95), (-3.6, 19, 2.2, 1.15), (.4, 20, 1.3, .75), (3.2, 19, 2.3, 1.2), (6.6, 20, 1.6, .9), (-13.5, 30, 2.8, 1.8), (13.8, 29, 2.8, 1.9), (0, 39, 3.4, 2.2), (-8, 39, 3.0, 1.9), (8, 38, 3.0, 2.0)]
def rolls(C, f, grow, fade, pods, col=(.80, .73, .71, 1), vx=.08):
    """The cloud thrown out by the jets: big round rolls in two depths, lumps on them, torn wisps above. grow 0..1 opens it from under the pods, fade 0..1 thins it. Returns the height of the cloud under each pod."""
    import openvdb; r_ = f.cross(Vector((0, 0, 1))); O = Vector((C.x, C.y, G)); rg = random.Random(7); X0, X1, D0, D1 = -20, 20, 8, 46; nx, nd, nz = int((X1 - X0) / vx), int((D1 - D0) / vx), int(6.4 / vx); F = np.full((nx, nd, nz), -9.0, np.float32); ax = [np.arange(n_, dtype=np.float32) * vx + o_ for n_, o_ in ((nx, X0), (nd, D0), (nz, -.6))]
    foot = [((Vector((p[0], p[1], 0)) - Vector((O.x, O.y, 0))).dot(r_), (Vector((p[0], p[1], 0)) - Vector((O.x, O.y, 0))).dot(f)) for p in pods]
    def ball(x, d, z, R, sq=1.0):
        lo = [max(0, int((c - o_ - e) / vx)) for c, o_, e in ((x, X0, R + 1.6), (d, D0, R + 1.6), (z, -.6, (R + 1.6) * sq))]; hi = [min(n_, int((c - o_ + e) / vx) + 1) for c, o_, e, n_ in ((x, X0, R + 1.6, nx), (d, D0, R + 1.6, nd), (z, -.6, (R + 1.6) * sq, nz))]
        if any(a_ >= b_ for a_, b_ in zip(lo, hi)): return
        S_ = tuple(slice(a_, b_) for a_, b_ in zip(lo, hi)); q = R - np.sqrt((ax[0][S_[0]][:, None, None] - x) ** 2 + (ax[1][S_[1]][None, :, None] - d) ** 2 + ((ax[2][S_[2]][None, None, :] - z) / sq) ** 2); F[S_] = np.maximum(F[S_], q)
    def roll(x, d, R, top):
        p0 = min(foot, key=lambda p: (p[0] - x) ** 2 + (p[1] - d) ** 2); w = .30 + .70 * grow; x, d = p0[0] + (x - p0[0]) * w, p0[1] + (d - p0[1]) * w; R *= .40 + .60 * grow; top *= .25 + .75 * grow ** .8; z = top - R * .62; ball(x, d, z, R, .62)
        for _ in range(16):
            a, e = rg.uniform(0, 6.28), rg.uniform(.05, 1.25); q = R * rg.uniform(.26, .46); p = (x + math.cos(a) * math.cos(e) * R * .86, d + math.sin(a) * math.cos(e) * R * .86, z + math.sin(e) * R * .56); ball(*p, q, .9)
            for _ in range(5): a2, e2 = rg.uniform(0, 6.28), rg.uniform(-.2, 1.4); t = q * rg.uniform(.30, .52); ball(p[0] + math.cos(a2) * math.cos(e2) * q * .9, p[1] + math.sin(a2) * math.cos(e2) * q * .9, p[2] + math.sin(e2) * q * .8, t)
    for q in HEAPS: roll(*q)
    n_ = np.random.RandomState(7); K = [np.fft.fftfreq(m) * m / (m * vx) for m in (nx, nd)] + [np.fft.rfftfreq(nz) * nz / (nz * vx)]; kk = np.sqrt(K[0][:, None, None] ** 2 + K[1][None, :, None] ** 2 + (K[2][None, None, :]) ** 2); w = np.fft.rfftn(n_.standard_normal((nx, nd, nz)).astype(np.float32)); w *= np.where(kk < .22, 0, 1 / np.maximum(kk, .22) ** 1.75); w = np.fft.irfftn(w, s=(nx, nd, nz)).astype(np.float32); w /= w.std()
    h = ax[2][None, None, :]; den = np.clip((F + w * .115 + .03) / .26, 0, 1); den = den * den * (3 - 2 * den); veil = np.clip((F + .62 + w * .52) / 1.6, 0, 1) ** 2 * .085; bay_ = 17.5 + 2.6 * np.sin(ax[0] * .55 + 1) + 1.7 * np.sin(ax[0] * 1.27 + 4); sheet = np.clip(1 - (h - .10 - w * .22) / .5, 0, 1) * np.clip((ax[1][None, :, None] - bay_[:, None, None] + w * 1.3) / 4.5, 0, 1) * .5 * grow
    den = np.maximum(np.maximum(den, veil), sheet); e_ = lambda v, a_, b_, m: np.clip((v - a_) / m, 0, 1) * np.clip((b_ - v) / m, 0, 1); rim = np.sqrt((ax[0][:, None, None] / 18.5) ** 2 + ((ax[1][None, :, None] - 27.5) / 17.0) ** 2) + w * .05; den *= np.clip((1.0 - rim) / .22, 0, 1) ** 1.5 * np.clip((h + .6) / .3, 0, 1)      # no edge: it thins out all round
    if fade: den *= (1 - fade) ** 1.6 * np.clip(1.25 - fade * .9 + w * .35, 0, 1)
    den[den < .004] = 0; g_ = openvdb.FloatGrid(); g_.copyFromArray(den.astype(np.float32)); g_.name = 'density'; g_.gridClass = openvdb.GridClass.FOG_VOLUME; g_.transform = openvdb.createLinearTransform([[vx, 0, 0, 0], [0, vx, 0, 0], [0, 0, vx, 0], [X0, D0, -.6, 1]]); p = f'{HERE}/cache/rolls-{os.getpid()}-{next(_turn)}.vdb'; openvdb.write(p, grids=[g_]); _last and os.remove(_last.pop()); _last.append(p)      # a new name each time: Blender keeps the grids of a file it has read
    v = bpy.data.volumes.new('rolls'); v.filepath = p; o = link(bpy.data.objects.new('rolls', v)); o.matrix_world = Matrix(((r_.x, f.x, 0, O.x), (r_.y, f.y, 0, O.y), (0, 0, 1, O.z), (0, 0, 0, 1))); k = N('rolls'); m = k.out(None, k.n('ShaderNodeVolumePrincipled', Color=col, Density=6.0, Anisotropy=.10).outputs[0]); v.materials.append(m); m.cycles.volume_interpolation = 'CUBIC'; tops = []
    for x, d in foot: i, k_ = int((x - X0) / vx), int((d - D0) / vx); q = den[i, k_] if 0 <= i < nx and 0 <= k_ < nd else np.zeros(nz); tops.append(float(ax[2][np.nonzero(q > .3)[0].max()]) if (q > .3).any() else .5)
    return tops
def fog(M_, dens, shift):
    """Banks of low mist over the tidal flat, thin near the ship and thick ahead."""
    g = -2.72; k = N('fog'); M = lambda *a: a[0] if len(a) == 1 else k.math('MULTIPLY', a[0], M(*a[1:])); co = k.n('ShaderNodeTexCoord').outputs['Object']; y = k.n('ShaderNodeSeparateXYZ', i0=co).outputs[1]; z = k.n('ShaderNodeSeparateXYZ', i0=co).outputs[2]; cw = k.n('ShaderNodeVectorMath', i0=co, i1=(shift[0], shift[1], 0)).outputs[0]
    w = k.n('ShaderNodeVectorMath', i0=cw, i1=k.n('ShaderNodeVectorMath', {'operation': 'SCALE'}, i0=k.n('ShaderNodeTexNoise', Vector=cw, Scale=.10, Detail=3.0).outputs['Color'], Scale=7.0).outputs[0]).outputs[0]; a = k.noise(k.n('ShaderNodeMapping', Vector=w, Scale=(.055, .10, .16)).outputs[0], 1.0, 7.0, .56); b = k.noise(k.n('ShaderNodeMapping', Vector=w, Scale=(.35, .5, .6)).outputs[0], 1.0, 6.0, .6)
    top = k.math('MULTIPLY_ADD', k.ramp(a, .38, .66), 3.2, .25); hh = k.math('DIVIDE', k.math('SUBTRACT', z, g), top); d = M(k.ramp(hh, 1.0, .1), k.ramp(a, .40, .62), k.ramp(b, .34, .62, .10, 1.0), k.ramp(y, 4.0, 26.0, .5, 1.0), dens); m = k.out(None, k.n('ShaderNodeVolumePrincipled', Color=(.90, .78, .98, 1), Density=d, Anisotropy=.55).outputs[0])
    bpy.ops.mesh.primitive_cube_add(size=1); o = bpy.context.object; o.name = 'fog'; o.data.transform(Matrix.Translation((0, 60, g + 2.4)) @ Matrix.Diagonal((150, 200, 4.9, 1))); o.data.materials.append(m); o.matrix_world = M_; return o
def build(P):
    sky(P); rocks(P); terrace(P); flat(P)
