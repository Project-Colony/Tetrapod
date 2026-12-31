"""Tetrapod: one ship, one terrace, one evening. Call shot(...), or layers.py from a shell. Times are seconds of the film:
0 home, 3 ramp open, 5.25 ramp closing, 7.45 engines, 7.9 lift, 8.8 climb, 12.4 camera swinging over, 15 flight from above, then 14 m/s."""
import os, sys, json, math, time
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE); os.environ['OPTIX_CACHE_PATH'] = os.environ['CUDA_CACHE_PATH'] = HERE + '/cache'
import bpy, numpy as np
from mathutils import Vector, Matrix, Euler
import place, ship, jet, post
from kit import *; from place import *; from mats import N
rad, deg = math.radians, math.degrees
STATES = {'home': 0.0, 'ramp': 3.0, 'closing': 5.25, 'engines': 7.45, 'lift': 7.9, 'climb': 8.8, 'over': 12.4, 'flight': 15.0, 'arrival': 15.0, 'landing': None}
CRUISE = 14.0
def ease(T, keys):
    """Smooth curve through (time, value) that never passes beyond its points."""
    x, y = zip(*keys)
    if T <= x[0]: return y[0]
    if T >= x[-1]: return y[-1]
    d = [(y[i + 1] - y[i]) / (x[i + 1] - x[i]) for i in range(len(x) - 1)]; m = [0.0] + [0.0 if a * b <= 0 else 2 * a * b / (a + b) for a, b in zip(d, d[1:])] + [0.0]; i = max(j for j in range(len(x) - 1) if x[j] <= T); h = x[i + 1] - x[i]; t = (T - x[i]) / h
    return y[i] * (2 * t ** 3 - 3 * t ** 2 + 1) + h * m[i] * (t ** 3 - 2 * t * t + t) + y[i + 1] * (3 * t * t - 2 * t ** 3) + h * m[i + 1] * (t ** 3 - t * t)
# ---------- cameras: bearing, look down, height over the target (deg), distance, target (from the ship), place of the target on the screen (0..1), half width (tangent) on a phone
VIEW = {
 'home':    dict(az=-63.9, down=0, el=8.24, dist=27.23, at=(.35, -.2, 0), x=.4769, y=.3531, th=.3414),
 'ramp':    dict(az=-23.0, down=0, el=9.06, dist=24.12, at=(-2.2, -.6, -.4), x=.5205, y=.2630, th=.3621),
 'engines': dict(az=-66.0, down=0, el=1.05, dist=27.43, at=(.35, -.2, -.6), x=.4500, y=.3600, th=.3700),
 'climb':   dict(az=-66.7, down=0, el=-15.1, dist=28.40, at=(.35, -.2, -.6), x=.4308, y=.2820, th=.3828),
 'flight':  dict(az=-78.5, down=77.147, el=74.19, dist=58.86, at=tuple(TURN.to_3x3() @ Vector((-.2, 0, 0))), x=.5, y=.4290, th=.16818),
 'landing': dict(az=-12.0, down=0, el=4.84, dist=27.27, at=(0, 0, 0), x=.515, y=.346, th=.3423)}
# in a wide window: place of the target, half height (tangent)
WIDE = {'home': (.43, .50, .400), 'ramp': (.44, .44, .430), 'engines': (.44, .50, .420), 'climb': (.44, .40, .480), 'flight': (.50, .46, .275), 'landing': (.40, .50, .400)}
KEYS = ((0, 'home'), (2.4, 'ramp'), (4.7, 'ramp'), (6.8, 'engines'), (8.8, 'climb'), (15, 'flight'))
MIDDLE = {'el': ((11.0, 14), (13.0, 50)), 'down': ((11.0, 9), (13.0, 48)), 'dist': ((11.0, 34), (13.0, 47)), 'y': ((11.0, .42), (13.0, .43)), 'th': ((11.0, .36), (13.0, .27)), 'az': ((11.0, -70),)}
def height(T): return ease(T, ((6.9, 0), (7.3, .25), (8.0, 2.8), (8.8, 7.9), (10.5, 15), (12.5, 17), (15, SEA + 2.72 + 4.5)))
def view(T, aspect, name=None):
    """Numbers of the camera at this time, for a frame of this shape (width / height)."""
    wide = aspect > .9; q = lambda n: {**VIEW[n], **(dict(x=WIDE[n][0], y=WIDE[n][1], th=WIDE[n][2] * aspect) if wide else dict(th=VIEW[n]['th'] * min(1, aspect / (390 / 844))))}
    if name: return q(name)
    V = {}
    for c in ('az', 'down', 'el', 'dist', 'x', 'y', 'th'):
        k = [(t, q(n)[c]) for t, n in KEYS] + [(t, v * (aspect if c == 'th' and wide else 1) * (1.05 if c == 'th' and wide else 1)) for t, v in MIDDLE.get(c, ())]
        if c == 'el': k += [(t, deg(math.atan2(-.1 - height(t) + .6, 27.4))) for t in (7.3, 7.7, 8.1, 8.5)]
        V[c] = ease(T, sorted(k))
    V['at'] = tuple(ease(T, [(t, q(n)['at'][i]) for t, n in KEYS]) for i in range(3)); return V
class Cam:
    def __init__(s, V, pos, aspect):
        a, e = rad(V['az']), rad(V['el']); s.f = Vector((math.cos(a), math.sin(a), 0)); s.r = s.f.cross(Vector((0, 0, 1))); T_ = Vector(pos) + Vector(V['at']); s.C = T_ - s.f * (V['dist'] * math.cos(e)) + Vector((0, 0, V['dist'] * math.sin(e))); s.rot = Euler((math.pi / 2 - rad(V['down']), 0, a - math.pi / 2)); s.R = s.rot.to_matrix(); s.th, s.asp, s.dist, s.sx, s.sy = V['th'], aspect, V['dist'], 0, 0
        u, v = s.project(T_); s.sx, s.sy = u - V['x'], (V['y'] - v) / aspect
    def project(s, P):
        """Place on the screen, 0..1 from the upper left corner."""
        q = s.R.transposed() @ (Vector(P) - s.C); return .5 - q.x / q.z / 2 / s.th - s.sx, .5 + (q.y / q.z / 2 / s.th + s.sy) * s.asp
    def ray(s, x, y): return s.R @ Vector(((x - .5 + s.sx) * 2 * s.th, ((.5 - y) / s.asp + s.sy) * 2 * s.th, -1))
    def at(s, x, y, z): r = s.ray(x, y); return s.C + r * ((z - s.C.z) / r.z)
    def obj(s, col):
        c = bpy.data.cameras.new('cam'); o = link(bpy.data.objects.new('cam', c), col); o.location = s.C; o.rotation_euler = s.rot; c.sensor_fit = 'HORIZONTAL'; c.sensor_width = 36; c.lens = 18 / s.th; c.shift_x, c.shift_y = s.sx, s.sy; c.clip_end = 4000; return o
# ---------- the ship at a given moment
TILT = 58.0
def attitude(yaw, pitch=0, roll=0): return TURN.to_3x3() @ Euler((rad(pitch), rad(roll), rad(yaw)), 'ZXY').to_matrix()
def moment(T, head=13.0, dist=None):
    """Everything that moves, at time T of the film."""
    s = ease(T, ((9.0, 0), (10.5, 7), (12.5, 60), (14.0, 135), (15.0, FAR))) if T < 15 else FAR + CRUISE * (T - 15)
    if dist is not None: s = dist
    sway = head if T >= 15 else 13.0; p = heading(13) * min(s, FAR) + heading(sway) * max(0, s - FAR); m = dict(T=T, s=s, pos=Vector((p.x, p.y, height(T))), head=sway)
    m['turn'] = ease(T, ((8.9, 168.5), (13.6, -sway))); m['pitch'] = ease(T, ((8.9, 0), (11.2, -9), (14, -6))); m['roll'] = ease(T, ((8.9, 0), (11.2, 13), (14, 9 if sway >= 0 else -9))); m['rot'] = attitude(m['turn'], m['pitch'], m['roll'])
    m['fold'] = ease(T, ((8.3, 0), (10.2, 1))); m['swing'] = ease(T, ((10, 0), (12.6, 1))); m['tilt'] = ease(T, ((8.8, 0), (13.2, 1))); m['ramp'] = ease(T, ((.6, 0), (2.4, 1), (4.5, 1), (6.0, 0))); m['prints'] = None if T < 1.9 or T > 4.65 else ease(T, ((3.0, 0), (4.65, 1))); m['show'] = ease(T, ((1.9, 0), (2.6, 1)))
    m['fire'] = ease(T, ((5.9, 0), (6.3, .10), (7.0, .60), (7.9, 1))); m['over'] = ease(T, ((10.8, 0), (13.6, 1))); m['lift'] = ease(T, ((6.0, 0), (8.3, 1))); m['steam'] = ease(T, ((6.0, 1), (6.65, 0))); m['grow'] = ease(T, ((6.2, 0), (7.0, .07), (7.8, .55), (8.7, 1))); m['fade'] = ease(T, ((8.9, 0), (12.4, 1))); m['fstop'] = math.exp(ease(T, ((0, math.log(1.3)), (2.4, math.log(2.8)), (8.8, math.log(2.6)), (12, math.log(22))))); return m
def beacon():
    """Bearing and distance of the light of the device in the chosen picture of the flight."""
    c = Cam(VIEW['flight'], (0, 0, SEA + 7.22), 390 / 844); p = c.at(240 / 390, 186 / 844, SEA + .5); q = TURN.to_3x3().transposed() @ p; return deg(math.atan2(q.x, q.y)) - 13.0, math.hypot(q.x, q.y)
def toes(m, cam):
    """In the finished flight the four engines draw parallel lines on the screen: each is toed in by a degree or so."""
    f = Cam(view(15, cam.asp), m['pos'], cam.asp); R_ = attitude(-m['head'], -6, 9 if m['head'] >= 0 else -9); out = {}
    def lean(p, d): a, b = (f.project(m['pos'] + R_ @ Vector(u)) for u in (p, Vector(p) - Vector(d))); return deg(math.atan2((b[0] - a[0]) * f.asp, b[1] - a[1]))
    turn = lambda t: Matrix.Rotation(rad(t), 3, 'Z') @ Matrix.Rotation(rad(-TILT), 3, 'X'); goal = lean((0, 0, 0), (0, -2, 0)); off = lambda a: (a - goal + 180) % 360 - 180
    for n in 'FR':
        for sx in (1, -1):
            p = Vector(ship.pod_at(n, 1) * (sx, 1, 1)); g = lambda t: off(lean(p, turn(t) @ Vector((0, 0, -2.0)))); t0, t1 = 0.0, 3.0
            for _ in range(8): e0, e1 = g(t0), g(t1); t0, t1 = t1, t1 - e1 * (t1 - t0) / (e1 - e0) if abs(e1 - e0) > 1e-9 else t1
            out[n + ('R' if sx > 0 else 'L')] = max(-14, min(14, t1))
    return out
def pose(m, cam, root='ship'):
    """Puts every moving part of the ship where moment m wants it."""
    O = bpy.data.objects; o = O[root]; o.matrix_world = Matrix.Translation(m['pos']) @ m['rot'].to_4x4(); hull = O['hull'].data.materials; pod = O['barrel_FL'].data.materials; toe = toes(m, cam) if m['tilt'] else {}
    claw = bpy.data.meshes['claw_landed'] if m['fold'] == 0 else bpy.data.meshes['claw_folded'] if m['fold'] == 1 else ship.claw_mesh(1 - m['fold'], list(pod), 'claw_now')
    arms = {n: bpy.data.meshes[f'arm_{n}_landed'] if m['swing'] == 0 else bpy.data.meshes[f'arm_{n}_flight'] if m['swing'] == 1 else ship.arm_mesh(n, m['swing'], list(hull), f'arm_{n}_now') for n in 'FR'}
    for n in 'FR':
        for sx in (1, -1):
            t = n + ('R' if sx > 0 else 'L'); E = O['pod_' + t]; e, p = np.array(ship.ARMS[n][1]), ship.pod_at(n, m['swing']); E.location = p * (sx, 1, 1); a = math.atan2(e[1] - p[1], (e[0] - p[0]) * sx); E.rotation_euler = (0, 0, a); O['arm_pod_' + t].data = arms[n]; r = Matrix.Rotation(a, 3, 'Z'); q = O[f'pod_{t}_tilt']; q.rotation_mode = 'QUATERNION'
            q.rotation_quaternion = (r.inverted() @ Matrix.Rotation(rad(toe.get(t, 0) * m['tilt']), 3, 'Z') @ Matrix.Rotation(rad(-TILT * m['tilt'] * m.get('lean', 1)), 3, 'X') @ r).to_quaternion()
            for i, az in enumerate(ship.CLAW[n]): c = O[f'claw_{i}_{t}']; c.data = claw; g = (180 - az if sx < 0 else az) - deg(a); g1 = 45 + 90 * i; c.rotation_euler.z = rad(g + (((g1 - g) + 180) % 360 - 180) * m['fold'])
    a, b = ship.ramp_turn(m['ramp']); O['ramp_1'].rotation_euler.y = rad(a); O['ramp_2'].rotation_euler.y = rad(b)
# ---------- light, fire, prints
A_LAMPS = (('key', (-11, 9, 13), (0, 0, 0), 5, 4300 * .62, (1.0, .78, .56)), ('rim', (10, -13, 8), (0, 0, 0), 7, 4600 * .75, (.52, .68, 1.0)), ('rose', (14, 11, 2), (0, 0, -.5), 7, 2300 * .24, (.66, .62, 1.0)), ('strip', (0, -13, 13), (0, 0, 0), 14, 700, (.86, .92, 1.0), 1.6), ('bounce', (-3, 6, -13), (0, 0, 0), 14, 2600 * .30, (1.0, .56, .40)), ('front', (-3, 24, 1), (0, 0, 0), 9, 1700 * 1.25, (1.0, .82, .70)), ('sky', (0, 3, 20), (0, 0, 0), 15, 2000 * .45, (.92, .93, 1.0)))
A_LIFT = {'bounce': .10 / .30, 'front': .30 / 1.25, 'rose': .04 / .24, 'sky': .30 / .45}
B_LAMPS = (('key', (-12, 12, 12), (0, 0, 0), 5, 6500, (1.0, .72, .48)), ('rim', (12, -8, 10), (0, 0, 0), 7, 2900, (.78, .76, .92)), ('edge', (-15, -1, 6), (0, 0, 0), 5, 2600, (1.0, .42, .36)), ('strip', (0, 16, 10), (0, 0, 0), 14, 5500, (1.0, .78, .62), 2), ('sky', (0, -2, 24), (0, 0, 0), 13, 300, (.80, .86, 1.0)))
CABIN = ((0, 5.15, .85, 46), (.5, 5.9, .15, 14), (-.5, 5.9, .15, 14), (0, 3.6, 1.25, 34), (0, 4.4, .9, 22))
def frame_b(m): r = TURN.copy(); r.translation = Vector((m['pos'].x, m['pos'].y, SEA + 2.72)) - TURN.to_3x3() @ Vector((.2, 0, 0)); return r
SEED = {'FL': .75, 'FR': .25, 'RL': .26, 'RR': .55}
def lights(m, V, cam, P, base):
    O = bpy.data.objects; k = m['over']; st = P['studio']; tr = Matrix.Translation(m['pos']) @ Matrix.Rotation(rad(V['az'] + 180 - 120.466), 4, 'Z'); tint = lambda c: tuple(a * b for a, b in zip(c, P['tint'])) if P['tint'] else c
    panes = only('no glare', base['panes'] | {O['flat']}, True); dry = only('not on the water', [O['flat']], True); body = base['ship'] - base['panes']; calm = only('calm', [O['slabs'], O['bed'], O['flat']], True)
    if k < 1:
        for n, loc, at, sz, w, c, *sy in A_LAMPS:
            o = area(n, loc, at, sz, w * st * (1 - k) * (1 + (A_LIFT.get(n, 1) - 1) * m['lift']), tint(c), *sy, M=tr)
            o.light_linking.receiver_collection = panes if n in ('key', 'front', 'rose', 'bounce') else dry
        d = sun_dir(3.4) * 26 + Vector((0, 0, 3)); o = area('gold', d, (0, 0, 0), 13, P['gold'][0] * (1 - k), P['gold'][1], M=Matrix.Translation(m['pos'])); o.light_linking.receiver_collection = calm
        o = sunlight('sun', sun_dir(P.get('sun_el', 3.4)), P['sun'][0] * (1 - k), P['sun'][1], 1.2); o.light_linking.receiver_collection = calm; o = sunlight('sun_low', sun_dir(P.get('sun_el', 3.4)), P['sun'][0] * .33 * (1 - k), P['sun'][1], 14.0); o.light_linking.receiver_collection = only('the terrace', [O['slabs']])      # a wider sun for the wet stone: warm, without a blinding streak
    if k > 0:
        lit = only('ship only', body); B = frame_b(m)
        for n, loc, at, sz, w, c, *sy in B_LAMPS: area(n + '_b', loc, at, sz, w * k * P.get('studio_b', st), tint(c), *sy, M=B).light_linking.receiver_collection = lit
        sunlight('sun_b', sun_dir(P.get('sun_b_el', 27.5)), P['sun_b'][0] * k, P['sun_b'][1], 4.0)
        q = point('nose', (0, 7.4, .9), 130 * k, (1, .50, .16), .5, O['ship'])
    g = 1.0 + .6 * k; bpy.data.materials['amber'].node_tree.nodes['power'].inputs[1].default_value = P.get('pane', .11) + (1.6 - P.get('pane', .11)) * k
    for q in bpy.data.materials:
        if q.name.startswith('screen'): q.node_tree.nodes['power'].inputs[1].default_value = 3.0 * g
    for r in base['roots']:
        for x, y, z, w in CABIN: point('cabin', (x, y, z), w * g, (1.0, .76, .42), .10, r)
        f = ship.FL; u = m['ramp'] if r.name == 'ship' else 0
        if u > .02:
            for z_ in (-.5, -1.5): point('hold', (f @ (0, -.35, z_, 1))[:3], 60 * min(1, u * 3), (1, .56, .22), .3, r)
            o = area('spill', Vector((f @ (0, -.45, -.3, 1))[:3]), Vector((f @ (0, G, 3.0, 1))[:3]), 1.4, 210 * u, (1, .52, .20), M=r.matrix_world)
def engines(m, V, P, base, tame, reach):
    """Four jets, white then cream then violet, and the light they throw. tame: part of that light kept by the hull."""
    O = bpy.data.objects; f = m['fire']; k = m['over']
    for q in bpy.data.materials:
        if q.name.startswith('nozzle'): q.node_tree.nodes['power'].inputs[1].default_value = (14 if q.name.endswith('.001') else .45) * min(1, f * 1.6)
    if f <= 0: return
    me = jet.jet_mesh(5.6, (1.3 - .2 * k) * min(1, .55 + f)); set_value('flow', 11.0 * ((m['T'] or 0) % 40)); hull = {o for o in base['ship'] if o.name in ('hull', 'cabin', 'ramp_leaf_1', 'ramp_leaf_2') or o.name.startswith('arm_')}; sets = [(only('jets on pods', base['ship'] - hull - base['panes']), 1.0), (only('jets on hull', hull), tame)] + ([(only('jets on ground', (base['ground'] | base['steam']) - {O['flat']}), 1 - k)] if k < 1 else [])
    for t in ('FL', 'FR', 'RL', 'RR'):
        T_ = O[f'pod_{t}_tilt']; j = link(bpy.data.objects.new('jet_' + t, me)); j.parent = T_; j.location = (0, 0, -2.20); j.visible_glossy = k < .02; j.color[0] = P.get('seed_' + t, SEED[t]); w = m.get('reach', 1.0) * (1 + (reach[t[0]] - 1) * m['tilt']); j.scale = (1, 1, max(.03, f * w)); base['jets'].add(j)
        for col, a in sets:
            if a < .002: continue
            q = [point('jetlight', (0, 0, -3.4), 1000 * f * a, (1, .58, .30), .5, T_), point('jetviolet', (0, 0, -5.6), 420 * f * a * (1 - .7 * k), (.5, .3, 1), .6, T_)] + [point('lip', (1.95 * math.cos(b), 1.95 * math.sin(b), -2.55), 34 * f * a, (1, .52, .20), .28, T_) for b in (0, math.pi / 2, math.pi, 4.712)]
            for l in q: l.light_linking.receiver_collection = col
        if k > 0:
            B = frame_b(m); p = B.inverted() @ T_.matrix_world.translation; g = -2.72
            for d, w, c, r in (((.8, -5.5, 1.2), 110, (.62, .34, 1.0), 1.5), ((.3, -3.0, 1.4), 55, (1.0, .55, .28), 1.2)): l = point('wash', B @ Vector((p.x + d[0], p.y + d[1], g + d[2])), w * k * f * m.get('open', 1), c, r); l.visible_glossy = False
PRINTS = (('mer', 68, 421, 80, .12, 14, -10, 3), ('chemin', 167, 402, 64, .22, 22, -10, -3), ('facade', 236, 359, 44, .42, 30, -10, 4), ('champ', None, .62, .80, .55, 26, -9, -5), ('tasse', None, .16, .62, .40, 20, -8, 4))   # name, x and foot (dp) or place along the ramp, width (dp or m), height over the ground, turn, lean, roll
def card(name, img, w):
    """A photo as a thin glass plate with round corners, lit by itself and by the hold."""
    h = w * 4 / 3; r = w * .07; p = []
    for cx, cy, a in ((w / 2 - r, h / 2 - r, 0), (-w / 2 + r, h / 2 - r, 90), (-w / 2 + r, -h / 2 + r, 180), (w / 2 - r, -h / 2 + r, 270)): p += [(cx + r * math.cos(rad(a + t)), cy + r * math.sin(rad(a + t))) for t in range(0, 91, 15)]
    b = Builder(); b.put(prism(p, w * .022, w * .006, 0, True), 0); k = N('photo'); co = k.n('ShaderNodeTexCoord').outputs['Object']; im = bpy.data.images.load(img, check_existing=True); uv = k.n('ShaderNodeMapping', Vector=co, Location=(.5, .5, 0), Scale=(1 / w, 1 / h, 1)).outputs[0]; t = k.n('ShaderNodeTexImage', {'image': im, 'extension': 'EXTEND', 'interpolation': 'Cubic'}, Vector=uv).outputs[0]
    ge = k.n('ShaderNodeNewGeometry'); to = k.n('ShaderNodeVectorMath', {'operation': 'SUBTRACT'}, i0=(-3.9, -.85, -.6), i1=ge.outputs['Position']).outputs[0]; dist = k.n('ShaderNodeVectorMath', {'operation': 'LENGTH'}, i0=to).outputs['Value']; side = k.n('ShaderNodeVectorMath', {'operation': 'DOT_PRODUCT'}, i0=ge.outputs['Normal'], i1=k.n('ShaderNodeVectorMath', {'operation': 'NORMALIZE'}, i0=to).outputs[0]).outputs['Value']; near = k.ramp(dist, 11.0, 1.5, .25, 1.0)
    ox = k.n('ShaderNodeSeparateXYZ', i0=co).outputs[0]; warm = k.math('MULTIPLY', k.ramp(dist, 8.0, 1.5, 0, .55), k.ramp(k.math('DIVIDE', ox, w), -.5, .5, .35, 1.0)); lit = k.mix(warm, t, k.n('ShaderNodeVectorMath', {'operation': 'MULTIPLY'}, i0=t, i1=(1.9, .95, .42)).outputs[0])
    m = k.n('ShaderNodeBsdfPrincipled', Base_Color=k.mix(.4, (0, 0, 0), t), Roughness=.55, Emission_Color=lit, Emission_Strength=.74, Coat_Weight=.03, Coat_Roughness=.05).outputs[0]; nz = k.n('ShaderNodeSeparateXYZ', i0=k.n('ShaderNodeTexCoord').outputs['Normal']).outputs[2]; rim = k.n('ShaderNodeBsdfPrincipled', Base_Color=(.10, .09, .09, 1), Roughness=.3, Emission_Color=(1, .56, .24, 1), Emission_Strength=k.math('MULTIPLY', k.ramp(side, .15, .8), k.math('MULTIPLY', near, 2.6))).outputs[0]
    return b.obj(name, [k.out(k.n('ShaderNodeMixShader', i0=k.ramp(nz, .70, .95), i1=rim, i2=m).outputs[0])], 30)
def shadow(p, w, turn, dark):
    k = N('shadow'); u, v, _ = k.n('ShaderNodeSeparateXYZ', i0=k.n('ShaderNodeTexCoord').outputs['Object']).outputs; q = lambda t, a: k.math('POWER', k.math('DIVIDE', t, a), 2.0); d = k.math('SQRT', k.math('ADD', q(u, .72), q(v, .34))); m = k.out(k.n('ShaderNodeMixShader', i0=k.math('MULTIPLY', k.ramp(d, 1.0, .35), dark), i1=k.n('ShaderNodeBsdfTransparent').outputs[0], i2=k.n('ShaderNodeBsdfDiffuse', Color=(.004, .003, .004, 1)).outputs[0]).outputs[0])
    me = bpy.data.meshes.new('shadow'); me.from_pydata([(-.75, -.36, 0), (.75, -.36, 0), (.75, .36, 0), (-.75, .36, 0)], [], [(0, 1, 2, 3)]); me.materials.append(m); o = link(bpy.data.objects.new('shadow', me)); o.location = p; o.rotation_euler = (0, 0, turn); o.scale = (w, w, 1); return o
def prints(m, base, pictures=None, dark=1.0):
    """The prints on their way to the hold. pictures: five files (3:4) to show instead of the album. Returns their corners."""
    c = Cam(VIEW['ramp'], (0, 0, 0), 390 / 844); walk = []; b = Matrix(((*c.r, 0), (0, 0, 1, 0), (*(-c.f), 0), (0, 0, 0, 1))).transposed(); H_ = Matrix(ship.HINGE) @ Matrix.Rotation(rad(ship.SLOPE), 4, 'Y'); out = {}
    for img, x, y, w, up, tu, le, ro in PRINTS:
        if x is None: q = H_ @ Vector((y * 3.04, 0, .05)); walk.append((q + Vector((0, 0, up * w + w * 4 / 6)), w, tu, le, ro, 1.0))
        else: foot = c.at(x / 390, y / 844, G + up); dp = (foot - c.C).dot(c.f); w_ = w / 390 * 2 * c.th * dp; walk.append((foot + Vector((0, 0, w_ * 4 / 6)), w_, tu, le, ro, up))
    F = Matrix(ship.FL); walk += [(F @ Vector((0, -.80, -.7)), .56, 14, -4, 0, 1), (F @ Vector((0, -.80, -1.9)), .5, 8, 0, 0, 1)]
    for i, (img, *_ ) in enumerate(PRINTS):
        u = i + m['prints'] * (6 - i); j = min(5, int(u)); f = u - j; keys = range(len(walk)); g = lambda s: ease(u, [(n, s(walk[n])) for n in keys]); p = Vector([g(lambda q, a=a: q[0][a]) for a in range(3)]); w = g(lambda q: q[1]); up = g(lambda q: q[5])
        if u > 5.9: continue
        s = max(.02, m['show']); M_ = Matrix.Translation(p) @ b @ Matrix.Rotation(rad(g(lambda q: q[2])), 4, 'Y') @ Matrix.Rotation(rad(g(lambda q: q[3])), 4, 'X') @ Matrix.Rotation(rad(g(lambda q: q[4])), 4, 'Z') @ Matrix.Scale(s, 4); o = card('photo_' + img, pictures[i] if pictures else f'{HERE}/img/p-{img}.png', w); o.matrix_world = M_; base['prints'].add(o); out[img] = [M_ @ Vector((a * w / 2, b_ * w * 2 / 3, w * .022)) for a, b_ in ((-1, 1), (1, 1), (1, -1), (-1, -1))]
        if up < .7: q = p + c.f * -w * .12; base['prints'].add(shadow((q.x, q.y, G + .07), w * s, math.atan2(c.r.y, c.r.x) + rad(g(lambda q_: q_[2])), (.85 - up) * dark))
    return out
def device(p, power=1.0, known=True):
    """The light of a device, low over the ground."""
    col = (1, .50, .18) if known else (.80, .78, 1.0); k = N('dev'); m = k.out(k.n('ShaderNodeEmission', Color=(*col, 1), Strength=(60 if known else 26) * power).outputs[0]); bpy.ops.mesh.primitive_uv_sphere_add(radius=.16 if known else .13, location=p); o = bpy.context.object; o.name = 'device'; o.visible_glossy = False; o.data.materials.append(m); l = point('devl', (p[0], p[1], p[2] + .5), (380 if known else 160) * power, col, .3); l.visible_glossy = False; return o
# ---------- one picture
_loaded = [None]
def load(light):
    """Ship and place, kept from one frame to the next."""
    if _loaded[0] == light: return
    bpy.ops.wm.open_mainfile(filepath=HERE + '/tetrapod_colony_v2.blend'); place.build(PAL[light]); markers('own', (0, 0), range(12, 372, 45)); markers('visitor', VISITOR, (20, 80, 130, 175, 290, 340)); _loaded[0] = light
    for o in bpy.data.objects: o['fixed'] = 1
def clear():
    for o in [o for o in bpy.data.objects if not o.get('fixed')]: bpy.data.objects.remove(o, do_unlink=True)
    for c in list(bpy.data.collections):
        if not c.name.startswith('far rocks'): bpy.data.collections.remove(c)
    bpy.data.orphans_purge(do_recursive=True)
    for o in bpy.data.objects: o.hide_render = False; o.is_holdout = False; o.visible_camera = True
    for o in bpy.data.objects:
        if o.type == 'LIGHT': o.visible_camera = False
def cycles(s, spp):
    p = bpy.context.preferences.addons['cycles'].preferences; p.compute_device_type = 'OPTIX'; p.get_devices()
    for x in p.devices: x.use = x.type == 'OPTIX'
    s.render.engine = 'CYCLES'; c = s.cycles; c.device = 'GPU'; c.samples = spp; c.use_denoising = True; c.denoiser = 'OPENIMAGEDENOISE'; c.denoising_use_gpu = True; c.denoising_input_passes = 'RGB_ALBEDO_NORMAL'; c.use_adaptive_sampling = True; c.adaptive_threshold = .012; c.max_bounces = 7; c.diffuse_bounces = 3; c.glossy_bounces = 4; c.transparent_max_bounces = 16; c.sample_clamp_indirect = 6; c.caustics_reflective = c.caustics_refractive = False; c.blur_glossy = .5
    c.volume_biased = True; c.volume_max_steps = 320;
LAYERS = ('full', 'ground', 'empty', 'lamps', 'ship', 'steam', 'jets', 'prints')
# Hooks of the layer renders (art/blender/layers.py): values put into the moment, layers drawn sharper inside a border, layers of
# their own (name: function(scene, B, solids, cam) that sets what is seen and returns how post.finish develops it).
OVERRIDE, BORDER, CUSTOM = {}, {}, {}
def bbox(cam, objs, margin=.02):
    """Box of these objects on the frame, 0..1 from the upper left, with a margin, kept inside the frame."""
    q = [cam.project(o.matrix_world @ Vector(c)) for o in objs for c in o.bound_box]; x0, y0, x1, y1 = min(a for a, _ in q), min(b for _, b in q), max(a for a, _ in q), max(b for _, b in q)
    return [max(0.0, x0 - margin), max(0.0, y0 - margin), min(1.0, x1 + margin), min(1.0, y1 + margin)]
def shot(state='home', w=1170, dp=(390, 844), spp=48, light='soir', layers=('full',), out=None, t=None, head=13.0, dist=None, ahead=None, near=0.0, drop=.12, pictures=None, no_prints=False, tune=None, blur=0.0):
    """Renders one moment. state: a name of STATES; t: seconds of the film instead. dp: size of the frame; w: pixels across.
    head, dist: heading on the screen (degrees, 0 up, clockwise) and metres flown; ahead: metres to the light of the device; near 0..1: end of the flight, over the terrace of the device; drop 0..1: height of the landing ship.
    layers: any of LAYERS. Writes out(.layer).png and .json (places of nose, pods, light, prints, 0..1)."""
    t0 = time.time(); P = {**PAL[light], **(tune or {})}; asp = dp[0] / dp[1]; load(light); clear(); s = bpy.context.scene; T = t if t is not None else STATES[state]; landing = T is None; O = bpy.data.objects
    B = dict(ship=set(), panes={O['panes']}, ground={o for o in O if o.type == 'MESH' and o.name.split('.')[0].rstrip('0123456789') in ('slabs', 'bed', 'flat', 'mesa')}, jets=set(), steam=set(), prints=set(), lamps={o for o in O if o.name.startswith('markers_')}, mist=set(), roots=[O['ship']])
    if landing:
        z = 12 * drop; m = moment(6.9); m.update(pos=VISITOR + Vector((0, 0, z)), rot=Matrix.Rotation(rad(-12 + 207 - 90), 3, 'Z'), fire=ease(z, ((0, .05), (1.4, 1.0), (12, 1))), reach=ease(z, ((0, .3), (1.4, .42), (6, 1.0))), lift=0, steam=1.0, grow=0, fade=0, fstop=1.3, T=None); V = view(0, asp, 'landing'); tgt = VISITOR + Vector((0, 0, 1.4 + (z - 1.4) * .55)); V['at'] = (0, 0, 0)
        kin = [o for o in O if o == O['ship'] or o.parent]; twin = {}                 # the ship of this device stays where it is, a second one comes down
        for o in kin: c = link(o.copy()); c['fixed'] = 0; del c['fixed']; twin[o] = c
        for o, c in twin.items(): c.parent = twin.get(o.parent); c.matrix_parent_inverse = o.matrix_parent_inverse
        q0 = moment(0); B['panes'].add(twin[O['panes']]); B['roots'].append(twin[O['ship']])
    else:
        m = moment(T, head, dist); V = view(T, asp); tgt = m['pos']
        side = abs(math.sin(rad(m['head'])) - math.sin(rad(13))) * k0 if (k0 := float(T >= 15 and asp < .9)) else 0.0; V['th'] *= 1 + .45 * side        # flying across a narrow screen: step back a little
        if near: m['lean'] = 1 - .55 * near; m['open'] = 1 - near; m['fire'] = 1 - .35 * near; m['pos'].z += 3 * near
    m.update(OVERRIDE); cam = Cam(V, tgt, asp)
    if landing: pose(q0, cam); [setattr(twin[o], a, getattr(o, a)) for o in twin for a in ('location', 'scale', 'rotation_mode', 'rotation_euler')]; [setattr(twin[o], 'rotation_quaternion', o.rotation_quaternion.copy()) for o in twin]; twin[O['ship']].matrix_world = O['ship'].matrix_world.copy()
    pose(m, cam); bpy.context.view_layer.update(); k = m['over']; set_value('over', k); set_value('start', cam.dist + (2.7 if asp < .9 else -.5) + 5 * near)
    B['ship'] = {o for o in O if o.type == 'MESH' and o.parent}; pods = [O[f'pod_{x}'].matrix_world.translation.copy() for x in ('FR', 'FL', 'RR', 'RL')]; s.cycles.volume_step_rate = 1.3 if k == 0 else .6; s.cycles.volume_bounces = 1
    if m['steam'] > 0 and T is not None or landing: B['steam'].add(steam(pods, m['pos'], m['steam'] * P.get('steam', 1.0)))
    tops = None
    if m['grow'] > 0 and m['fade'] < 1: L_ = Cam(VIEW['climb'], (0, 0, 7.9), 390 / 844); home = [(Vector(ship.pod_at(n, 0) * (sx, 1, 1))) for n, sx in (('F', 1), ('F', -1), ('R', 1), ('R', -1))]; tops = rolls(L_.C, L_.f, m['grow'], m['fade'], home, P.get('steam_col', (.80, .73, .71, 1))); B['steam'].add(O['rolls']); s.cycles.volume_bounces = 3
    lights(m, V, cam, P, B); reach = {'F': P.get('front', .70), 'R': 1.0}; engines(m, V, P, B, (1.0 if landing else 1 - .985 * m['lift']) * (1 - k) + P.get('tame', .30) * k, reach)
    if tops and 0 < m['fire'] and T < 8.4:                        # the first fire, squeezed between nozzle and stone
        for p in pods: point('kindle', (p.x, p.y, G + .30 + .3 * m['pos'].z), 2600 * m['fire'] * (1 - smooth(T, 7.4, 8.4)), (1, .74, .56), .5)
    if tops and m['fire'] > 0:
        far_ = only('all but the hull', [o for o in B['ship'] if o.name in ('hull', 'panes', 'cabin') or o.name.startswith(('arm_', 'ramp_'))], True)
        for p, h in zip(home, tops):
            for up_, pw, c_ in ((1.1, 1300, (.34, .18, 1.0)), (.35, 170, (.92, .78, 1.0))): point('pool', (p.x, p.y, G + h + up_), pw * m['fire'] * (1 - m['fade']) * max(m['grow'], .35), c_, .45).light_linking.receiver_collection = far_
    info = {}
    if m.get('prints') is not None and not no_prints and not landing: info['prints'] = {n: [cam.project(q) for q in c] for n, c in prints(m, B, pictures, P.get('shade', 1.0)).items()}
    if k > 0:
        b, r = beacon(); r *= 1 - .28 * side; r = ahead if ahead is not None else r + (15.5 - r) * near; p = Vector((m['pos'].x, m['pos'].y, 0)) + heading(m['head'] + b) * r; p.z = (SEA if near == 0 else SEA + (G - SEA) * min(1, near * 3)) + .5; B['lamps'].add(device(p, k * (1 + .6 * near))); info['light'] = cam.project(p)
        if near: before = set(O); islet(P, p); markers('device', (p.x, p.y), range(20, 380, 45), 9.0, 1 + 3 * near); B['ground'] |= {O['islet'], O['islet_bed']}; B['lamps'].add(O['markers_device']); l = area('pad', (p.x - 5, p.y + 3, G + 9), (p.x, p.y, G), 5, 3600 * near, (1, .56, .44)); l.visible_glossy = False; l.light_linking.receiver_collection = only('pad', [O['islet'], O['islet_bed']])
        W = heading(m['head']) * (m['s'] - FAR); q = TURN.to_3x3().transposed() @ W; o = fog(frame_b(m), P.get('fog', .30) * k * (1 - .6 * near), (q.x, q.y)); B['mist'].add(o)
    fade = 1 - smooth(V['down'], 6, 30)
    if fade > 0:
        for d_, hh, al in ((60, 5, .55), (120, 13, .62), (260, 34, .72), (520, 60, .66)): B['mist'].add(mist(cam.C, cam.f, d_, SEA + .4, hh, P['mist'], al * fade * P.get('misty', 1), d_ * .13 + 3))
    c = cam.obj(s.collection); s.camera = c; c.data.dof.use_dof = m['fstop'] < 20; c.data.dof.focus_distance = max(1, cam.dist - 2); c.data.dof.aperture_fstop = m['fstop']
    cycles(s, spp); s.render.resolution_x, s.render.resolution_y = w, round(w / asp); s.render.resolution_percentage = 100; X = O['ship'].matrix_world; pr = lambda v: cam.project(X @ Vector(v)); info.update(nose=pr((0, 6.8, .2)), canopy=pr((0, 5.0, 1.2)), centre=pr((0, 0, 0)), stern=pr((0, -8, .8)), door=pr((ship.FL @ (0, -.6, 0, 1))[:3]), **{x: cam.project(O[f'pod_{x}_tilt'].matrix_world @ Vector((0, 0, 0))) for x in ('FL', 'FR', 'RL', 'RR')}, **{x + '_jet': cam.project(O[f'pod_{x}_tilt'].matrix_world @ Vector((0, 0, -2.2))) for x in ('FL', 'FR', 'RL', 'RR')}, horizon=.5 + (math.tan(rad(-V['down'])) / 2 / cam.th + cam.sy) * asp if V['down'] < 60 else None, units_per_width=2 * cam.th * cam.dist)
    out = out or f'{HERE}/r/{state}-{light}-{dp[0]}x{dp[1]}'; os.makedirs(os.path.dirname(out), exist_ok=True); json.dump(info, open(out + '.json', 'w'), indent=1); print('TIME build', round(time.time() - t0, 1))
    solids = B['ship'] | B['jets'] | B['steam'] | B['prints'] | B['ground'] | B['lamps'] | B['mist']
    info['ship_box'] = bbox(cam, [o for o in B['ship'] if not o.hide_render], 0)
    for y in layers:
        t1 = time.time(); f = s.render.image_settings; f.file_format = 'OPEN_EXR'; f.color_mode = 'RGBA'; f.color_depth = '16'; clean = y in ('full', 'ground', 'empty'); s.render.film_transparent = not clean; hidden = []
        for o in solids: o.is_holdout = False; o.visible_camera = True; o.hide_render = False
        if y in ('ground', 'empty'):                               # the place, with or without the shadow and the light of the ship
            for o in B['ship'] | B['jets'] | B['steam'] | B['prints'] | B['lamps']: o.visible_camera = False; o.hide_render = y == 'empty' and o not in B['lamps']
        elif not clean and y not in CUSTOM:
            keep = B[y]
            for o in solids - keep: o.visible_camera = False
            for o in (B['ship'] if y in ('jets', 'steam', 'prints') else ()): o.is_holdout = True; o.visible_camera = True
        for l in O:
            if l.type == 'LIGHT' and y == 'empty' and l.name.split('.')[0] in ('jetlight', 'jetviolet', 'lip', 'wash', 'pool', 'cabin', 'hold', 'spill', 'nose'): l.hide_render = True; hidden.append(l)
        mode = CUSTOM[y](s, B, solids, cam) if y in CUSTOM else y; r = s.render; size = (r.resolution_x, r.resolution_y)
        if y in BORDER:                                            # only the box of the ship, at a finer scale
            f_, objs = BORDER[y]; b_ = bbox(cam, [o for o in objs(B) if not o.hide_render]); info['box_' + y] = b_; r.resolution_x, r.resolution_y = round(size[0] * f_), round(size[1] * f_); r.use_border = r.use_crop_to_border = True; r.border_min_x, r.border_max_x, r.border_min_y, r.border_max_y = b_[0], b_[2], 1 - b_[3], 1 - b_[1]
        s.render.filepath = e = f'{out}{"" if y == "full" else "." + y}.exr'; bpy.ops.render.render(write_still=True); [setattr(l, 'hide_render', False) for l in hidden]; post.finish(e, e[:-3] + 'png', P, k, r.resolution_x, mode); print('RENDER', state, y, round(time.time() - t1, 1), 's')
        r.use_border = r.use_crop_to_border = False; r.resolution_x, r.resolution_y = size
    json.dump(info, open(out + '.json', 'w'), indent=1)
    return info
