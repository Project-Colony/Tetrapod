"""Small hard-surface kit: every piece is closed, chamfered geometry gathered in one builder."""
import math, random
import numpy as np

def T(x=0, y=0, z=0):
    m = np.eye(4); m[:3, 3] = (x, y, z); return m
def S(x, y=None, z=None):
    y = x if y is None else y; z = x if z is None else z
    return np.diag([x, y, z, 1.0]).astype(float)
def R(axis, deg):
    c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg)); m = np.eye(4)
    i, j = {'x': (1, 2), 'y': (2, 0), 'z': (0, 1)}[axis]
    m[i, i] = c; m[j, j] = c; m[i, j] = -s; m[j, i] = s; return m
def unit(v):
    v = np.asarray(v, float); return v / (np.linalg.norm(v) or 1)
def frame(o, x, z):
    """Matrix with origin o, local z along z, local x as near x as possible."""
    z = unit(z); x = np.asarray(x, float); x = x - z * x.dot(z)
    if np.linalg.norm(x) < 1e-6: x = np.cross(z, (0.3, 1, 0.2))
    x = unit(x); m = np.eye(4); m[:3, 0] = x; m[:3, 1] = np.cross(z, x); m[:3, 2] = z; m[:3, 3] = o; return m

class Builder:
    def __init__(s): s.v, s.l, s.n, s.m, s.c = [], [], [], [], 0
    def put(s, g, mat, M=None):
        v, l, n = g
        if M is not None:
            v = v @ M[:3, :3].T + M[:3, 3]
            if np.linalg.det(M[:3, :3]) < 0:
                o, st = [], 0
                for k in n: o.append(l[st:st + k][::-1]); st += k
                l = np.concatenate(o)
        s.v.append(v); s.l.append(l + s.c); s.n.append(n); s.m.append(np.full(len(n), mat, np.int32)); s.c += len(v)
    def merge(s, o, M=None):
        """Copy another builder's content, moved by M."""
        for v, l, n, m in o.parts(): s.put((v, l, n), m, M)
    def parts(s):
        b = 0
        for v, l, n, m in zip(s.v, s.l, s.n, s.m):
            yield v, l - b, n, int(m[0]); b += len(v)
    def obj(s, name, mats, angle=32):
        import bpy
        v, l, n, m = (np.concatenate(a) for a in (s.v, s.l, s.n, s.m))
        me = bpy.data.meshes.new(name); me.vertices.add(len(v)); me.vertices.foreach_set('co', v.astype(np.float32).ravel())
        me.loops.add(len(l)); me.loops.foreach_set('vertex_index', l.astype(np.int32))
        me.polygons.add(len(n)); st = np.concatenate([[0], np.cumsum(n)[:-1]]).astype(np.int32)
        me.polygons.foreach_set('loop_start', st)
        for x in mats: me.materials.append(x)
        me.polygons.foreach_set('material_index', m); me.update(calc_edges=True); me.validate()
        me.polygons.foreach_set('use_smooth', np.ones(len(me.polygons), bool)); me.set_sharp_from_angle(angle=math.radians(angle))
        o = bpy.data.objects.new(name, me); bpy.context.scene.collection.objects.link(o); return o

def G(v, faces):
    return np.asarray(v, float).reshape(-1, 3), np.array([i for f in faces for i in f], np.int64), np.array([len(f) for f in faces], np.int32)

def offset(p, d):
    """Move a counter-clockwise outline inward by d."""
    p = np.asarray(p, float); a = p - np.roll(p, 1, 0); b = np.roll(p, -1, 0) - p
    a /= np.maximum(np.linalg.norm(a, axis=1), 1e-9)[:, None]; b /= np.maximum(np.linalg.norm(b, axis=1), 1e-9)[:, None]
    na = np.stack([-a[:, 1], a[:, 0]], 1); nb = np.stack([-b[:, 1], b[:, 0]], 1)
    k = na + nb; q = np.maximum(1 + (na * nb).sum(1), .35)
    return p + k / q[:, None] * d

def ccw(p):
    p = np.asarray(p, float); x, y = p.T
    return p if (x * np.roll(y, -1) - y * np.roll(x, -1)).sum() > 0 else p[::-1]

def prism(poly, h, ch=.012, z0=0, both=False):
    p = ccw(poly); n = len(p); ch = min(ch, h * .45); q = offset(p, ch)
    z = lambda a, k: np.column_stack([a, np.full(n, k)])
    rings = ([z(q, z0), z(p, z0 + ch)] if both else [z(p, z0)]) + [z(p, z0 + h - ch), z(q, z0 + h)]
    f = [tuple(range(n))[::-1]]
    for r in range(len(rings) - 1):
        for i in range(n):
            j = (i + 1) % n; f.append((r * n + i, r * n + j, r * n + n + j, r * n + n + i))
    f.append(tuple(range((len(rings) - 1) * n, len(rings) * n)))
    return G(np.concatenate(rings), f)

def cut_rect(x0, y0, x1, y1, c=(0, 0, 0, 0)):
    """Rectangle with cut corners; c = cut at (x0y0, x1y0, x1y1, x0y1)."""
    a, b, d, e = c; o = []
    o += [(x0, y0 + a), (x0 + a, y0)] if a else [(x0, y0)]
    o += [(x1 - b, y0), (x1, y0 + b)] if b else [(x1, y0)]
    o += [(x1, y1 - d), (x1 - d, y1)] if d else [(x1, y1)]
    o += [(x0 + e, y1), (x0, y1 - e)] if e else [(x0, y1)]
    return o

def box(x, y, z, ch=.012, corner=0):
    """Box centred in x and y, standing on z=0."""
    c = corner or min(ch, x * .2, y * .2)
    return prism(cut_rect(-x / 2, -y / 2, x / 2, y / 2, (c,) * 4), z, ch, both=True)

def lathe(prof, n=48, a0=0, a1=360):
    """Turn a (radius, z) outline around z. Outline goes from the axis or inside, outward and back."""
    p = np.asarray(prof, float); k = len(p); full = abs(a1 - a0) >= 359.9
    m = n if full else max(2, int(n * abs(a1 - a0) / 360) + 1)
    t = np.radians(np.linspace(a0, a1, m, endpoint=not full))
    v = np.stack([np.outer(np.cos(t), p[:, 0]), np.outer(np.sin(t), p[:, 0]), np.tile(p[:, 1], (m, 1))], 2).reshape(-1, 3)
    f = []
    for i in range(m if full else m - 1):
        j = (i + 1) % m
        for q in range(k - 1):
            a, b, c, d = i * k + q, j * k + q, j * k + q + 1, i * k + q + 1
            if p[q, 0] < 1e-6 and p[q + 1, 0] < 1e-6: continue
            f.append((a, b, c) if p[q + 1, 0] < 1e-6 else (a, c, d) if p[q, 0] < 1e-6 else (a, b, c, d))
    if not full: f += [tuple(range(k)), tuple(range((m - 1) * k, m * k))[::-1]]
    return G(v, f)

def ring(r0, r1, z0, z1, ch=.01, n=48, a0=0, a1=360):
    c = min(ch, (r1 - r0) * .4, (z1 - z0) * .4)
    return lathe([(r0, z0 + c), (r0 + c, z0), (r1 - c, z0), (r1, z0 + c), (r1, z1 - c), (r1 - c, z1), (r0 + c, z1), (r0, z1 - c), (r0, z0 + c)], n, a0, a1)
def disc(r, h, ch=.01, n=32, z0=0):
    c = min(ch, h * .45, r * .4); return lathe([(0, z0), (r, z0), (r, z0 + h - c), (r - c, z0 + h), (0, z0 + h)], n)
def dome(r, h, n=32, k=6, z0=0):
    a = np.linspace(0, math.pi / 2, k); return lathe([(0, z0), (r, z0)] + [(r * math.cos(t), z0 + h * math.sin(t)) for t in a[1:-1]] + [(0, z0 + h)], n)
def bolt(r=.02, h=.014): return prism([(r * math.cos(math.radians(60 * i)), r * math.sin(math.radians(60 * i))) for i in range(6)], h, r * .3)
def hexa(r, h, ch=.01, rot=0): return prism([(r * math.cos(math.radians(60 * i + rot)), r * math.sin(math.radians(60 * i + rot))) for i in range(6)], h, ch)

def curve(pts, seg=10):
    """Catmull-Rom through the points."""
    p = [np.asarray(q, float) for q in pts]; p = [2 * p[0] - p[1]] + p + [2 * p[-1] - p[-2]]; o = []
    for i in range(1, len(p) - 2):
        a, b, c, d = p[i - 1:i + 3]
        for t in np.linspace(0, 1, seg, endpoint=False):
            o.append(.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return np.array(o + [p[-2]])

def tube(path, r, n=10, rib=0, ribd=.15):
    """Pipe along a path; rib = number of rings per unit length, for armoured hose."""
    p = np.asarray(path, float)
    if rib:
        L = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(p, axis=0), axis=1))]); k = max(4, int(L[-1] * rib)) * 4
        s = np.linspace(0, L[-1], k + 1); p = np.column_stack([np.interp(s, L, p[:, i]) for i in range(3)])
        rr = r * (1 - ribd * (np.arange(k + 1) % 4 >= 2))
    else: rr = np.full(len(p), r)
    d = np.gradient(p, axis=0); d /= np.maximum(np.linalg.norm(d, axis=1), 1e-9)[:, None]
    u = unit(np.cross(d[0], (.12, .31, .94))) ; v = []; a = np.linspace(0, 2 * math.pi, n, endpoint=False)
    for i in range(len(p)):
        u = unit(u - d[i] * u.dot(d[i])); w = np.cross(d[i], u)
        v.append(p[i] + rr[i] * (np.outer(np.cos(a), u) + np.outer(np.sin(a), w)))
    m = len(p); f = [(i * n + j, i * n + (j + 1) % n, (i + 1) * n + (j + 1) % n, (i + 1) * n + j) for i in range(m - 1) for j in range(n)]
    f += [tuple(range(n))[::-1], tuple(range((m - 1) * n, m * n))]
    return G(np.concatenate(v), f)

class Patch:
    """Four-sided facet a,b,c,d (counter-clockwise from outside). Local x runs a to b, y runs a to d, z is out; metres."""
    def __init__(s, a, b, c, d):
        s.p = [np.asarray(q, float) for q in (a, b, c, d)]; a, b, c, d = s.p
        s.w = (np.linalg.norm(b - a) + np.linalg.norm(c - d)) / 2; s.h = (np.linalg.norm(d - a) + np.linalg.norm(c - b)) / 2
        s.nrm = unit(np.cross(c - a, d - b))
    def map(s, v):
        a, b, c, d = s.p; u = (v[:, 0] / s.w)[:, None]; t = (v[:, 1] / s.h)[:, None]
        return a * (1 - u) * (1 - t) + b * u * (1 - t) + c * u * t + d * (1 - u) * t + s.nrm * v[:, 2:3]
    def warp(s, g): return s.map(g[0]), g[1], g[2]
    def at(s, x, y, z=0, rot=0):
        o, px = s.map(np.array([[x, y, z], [x + .01, y, z]], float)); return frame(o, px - o, s.nrm) @ R('z', rot)
