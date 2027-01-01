"""Pieces of the ship. x right, y nose, z up, metres."""
import math, random
import numpy as np
from kit import *
ARM, SUB, STL, BRZ, RUB, LAMP, STRIP, PNT, ORG, BLK, GLS, INT, SCR, HOT, WHT, HUL = range(16)
rnd = random.Random(7)
Z = np.zeros(3); X, Y, U = np.eye(3)

# ---------- detail laid on a facet ----------
def bolts(b, P, pts, z, r=.0095, m=SUB):
    for x, y in pts: b.put(bolt(r, r * .7), m, P.at(x, y, z, rnd.random() * 60))

def inside(p, x, y):
    p = np.asarray(p); r = False
    for (a, c), (d, e) in zip(p, np.roll(p, 1, 0)):
        if (c > y) != (e > y) and x < (d - a) * (y - c) / (e - c) + a: r = not r
    return r

def groove(b, P, pts, z, w=.012, m=BLK):
    """Engraved line: a thin black strip, joints covered."""
    pts = [np.asarray(q, float) for q in pts]
    for p, q in zip(pts, pts[1:]):
        d = unit(q - p) * w / 2; n = np.array([-d[1], d[0]])
        b.put(P.warp(G([(*(k), z + .0012) for k in (p - d - n, q + d - n, q + d + n, p - d + n)], [(0, 1, 2, 3)])), m)

def vent(b, P, x, y, w, h, z, n=6, rot=0, m=SUB, glow=None):
    M = P.at(x, y, z, rot); f = .035
    b.put(box(w, h, .006, .002), BLK, M)
    if glow is not None: b.put(box(w * .8, h * .75, .008, .001), glow, M)
    for s in (-1, 1):
        b.put(box(w, f, .045, .01), m, M @ T(0, s * (h - f) / 2)); b.put(box(f, h, .045, .01), m, M @ T(s * (w - f) / 2, 0))
    for i in range(n):
        b.put(box(w - 2 * f, .7 * (h - 2 * f) / n, .012, .003), STL if n < 4 else m, M @ T(0, -h / 2 + f + (i + .5) * (h - 2 * f) / n, .014) @ R('x', 32))

def lamp(b, P_or_M, r=.075, m=LAMP):
    """Round orange lamp in a stepped collar."""
    M = P_or_M
    b.put(ring(r * 1.55, r * 2.1, 0, r * .35, .006, 32), SUB, M); b.put(ring(r * 1.12, r * 1.5, 0, r * .6, .006, 32), STL, M)
    b.put(disc(r * 1.5, .004, .001, 32), BLK, M); b.put(dome(r, r * .55, 24, 5), m, M @ T(0, 0, .004))
    for i in range(6): b.put(bolt(r * .13, r * .1), STL, M @ R('z', i * 60) @ T(r * 1.82, 0, r * .35))

def hatch(b, M, r=.16, m=SUB):
    b.put(ring(r * .92, r * 1.12, 0, .028, .008, 36), m, M); b.put(disc(r * .86, .02, .006, 36), ARM, M)
    b.put(box(r * 1.25, r * .3, .036, .008), m, M @ R('z', rnd.choice((20, 45, 70)))); b.put(ring(r * .55, r * .6, 0, .0215, .001, 32), BLK, M)
    for i in range(8): b.put(bolt(r * .06, .01), STL, M @ R('z', i * 45 + 22) @ T(r * 1.02, 0, .028))

def greeble(b, P, x0, y0, x1, y1, z=0, dens=1.0, hi=.08):
    """Machinery bed: boxes, cylinders and pipes laid on a grid, larger along the long side."""
    w, h = x1 - x0, y1 - y0
    if w < .05 or h < .05: return
    n = int(max(3, w * h * 42 * dens))
    for _ in range(n):
        k = rnd.random(); lx, ly = (rnd.uniform(.05, .22), rnd.uniform(.03, .09)); 
        if h > w: lx, ly = ly, lx
        lx, ly = min(lx, w), min(ly, h); x, y = rnd.uniform(x0 + lx / 2, x1 - lx / 2), rnd.uniform(y0 + ly / 2, y1 - ly / 2)
        t = rnd.uniform(.25, 1) * hi; M = P.at(x, y, z)
        if k < .62:
            b.put(box(lx, ly, t, .007), rnd.choice((SUB, SUB, SUB, STL, ARM, BRZ)), M)
            if k < .3: b.put(box(lx * .6, ly * .5, t + .014, .004), rnd.choice((SUB, STL)), M)
        elif k < .75: r = min(lx, ly) * .5; b.put(disc(r, t, .006, 14), rnd.choice((STL, SUB, BRZ)), M); b.put(disc(r * .6, t + .012, .004, 12), SUB, M)
        else:
            r = rnd.uniform(.008, .02); a = np.array([x0, y, z + hi * .6]) if w > h else np.array([x, y0, z + hi * .6]); e = a.copy(); e[0 if w > h else 1] = x1 if w > h else y1
            c = curve([a, a * .7 + e * .3 + (0, 0, .01), a * .3 + e * .7, e], 5); g = tube(P.map(c), r, 7); b.put(g, rnd.choice((RUB, STL, BRZ, RUB)))

def offs(p, d):
    """Inward offset that keeps the number of corners: an edge that would turn over shrinks to one point."""
    p = ccw(p); n = len(p); q = offset(p, d)
    for _ in range(3):
        bad = [i for i in range(n) if np.dot(q[(i + 1) % n] - q[i], p[(i + 1) % n] - p[i]) < 0]
        if not bad: break
        for i in bad:
            a, b, c, e = q[i - 1], p[i] - p[i - 1], q[(i + 2) % n], p[(i + 2) % n] - p[(i + 1) % n]; k = b[0] * e[1] - b[1] * e[0]
            m = (q[i] + q[(i + 1) % n]) / 2 if abs(k) < 1e-6 else a + b * (((c - a)[0] * e[1] - (c - a)[1] * e[0]) / k)
            q[i] = q[(i + 1) % n] = m
    return q

STY = {  # section of a plate from its rim inwards: (inset, height over the seat); t is the plate height
    'calm': lambda t: [(0, -.06), (0, t - .022), (.022, t)],
    'line': lambda t: [(0, -.06), (0, t - .022), (.022, t), (.13, t), (.134, t - .018), (.150, t - .018), (.154, t)],
    'step': lambda t: [(0, -.06), (0, t - .022), (.022, t), (.12, t), (.165, t + .045)],
    'sunk': lambda t: [(0, -.06), (0, t - .022), (.022, t), (.13, t), (.175, t - .055)],
    'tray': lambda t: [(0, -.06), (0, t - .022), (.022, t), (.09, t), (.11, t - .07), (.17, t - .07), (.19, t - .03)]}
def slab(b, P, poly, style='calm', t=.12, m=ARM, m2=None, gap=.012, z=0, riv=0):
    """Armour plate: one closed solid whose section follows a style. Returns the height of its middle."""
    p = offs(poly, gap); sec = STY[style](t); wmin = min(p.max(0) - p.min(0)); sq = min(1, .36 * wmin / sec[-1][0]); sec = [(i if i <= .022 else .022 + (i - .022) * sq, h) for i, h in sec]     # a small plate gets a narrow border
    n = len(p); r = [np.column_stack([offs(p, i) if i else p, np.full(n, h + z)]) for i, h in sec]
    f = lambda k0, k1: [(k * n + i, k * n + (i + 1) % n, (k + 1) * n + (i + 1) % n, (k + 1) * n + i) for k in range(k0, k1) for i in range(n)]; K = len(r) - 1
    q = K if m2 is None else K - 1; v = np.concatenate(r); fc = f(0, q); cap = tuple(range(K * n, K * n + n))
    if m2 is None: b.put(P.warp(G(v, fc + [cap])), m)
    else: b.put(P.warp(G(v, fc)), m); b.put(P.warp(G(v[(K - 1) * n:], f(0, 1) + [tuple(range(n, 2 * n))])), m2)
    if riv:                                                       # sunk screws along the longer edges, dark, only seen from close
        q = offs(p, riv)
        for a, d in zip(q, np.roll(q, -1, 0)):
            l = np.linalg.norm(d - a); n_ = int(l / .17)
            if l > .6: bolts(b, P, [a + (d - a) * (i + .5) / n_ for i in range(n_)], sec[2][1] - .0045)
    return sec[-1][1] + z

def armour(b, P, poly, t=.07, z=.05, m=ARM, detail=0, ch=.018, bolt_r=.0095, inner=False):
    """Small thick plate with a chamfer; quiet corner screws only when asked by detail."""
    poly = ccw(poly); b.put(P.warp(prism(poly, t + z, ch)), m); top = t + z
    if detail: bolts(b, P, offset(poly, .05), top - .004, bolt_r, SUB)
    return top

def dots(b, P, x, y, nx, ny, z, d=.045, r=.013, rot=0):
    for i in range(nx):
        for j in range(ny): b.put(disc(r, .002, .0005, 10), BLK, P.at(x, y, z, rot) @ T((i - nx / 2 + .5) * d + (j % 2) * d / 2, (j - ny / 2 + .5) * d * .87))

def ticks(b, P, x, y, z, n=4, m=WHT, w=.012, h=.06, rot=0):
    for i in range(n): b.put(box(w, h, .0025, .0005), m, P.at(x, y, z, rot) @ T(i * w * 2.4, 0) @ R('z', -20))

def beam(b, p, q, w, h, m, up=U, ch=.012, z0=0):
    """Rectangular bar from p to q."""
    p, q = np.asarray(p, float), np.asarray(q, float); L = np.linalg.norm(q - p); d = (q - p) / L; up = np.asarray(up, float); up = up - d * up.dot(d)
    M = frame(p, d, up); y = M[:3, 1]
    b.put(prism(cut_rect(0, -w / 2, L, w / 2, (ch,) * 4), h, ch, both=True), m, M @ T(0, 0, z0 - h / 2))

def rod(b, p, q, r, m, n=16):
    p, q = np.asarray(p, float), np.asarray(q, float); b.put(disc(r, np.linalg.norm(q - p), r * .2, n), m, frame(p, (.3, .5, .1), q - p))

def piston(b, p, q, r=.05):
    p, q = np.asarray(p, float), np.asarray(q, float); L = np.linalg.norm(q - p); M = frame(p, (.2, .1, 1), q - p)
    b.put(lathe([(0, 0), (r, 0), (r, L * .5), (r * 1.25, L * .5 + .005), (r * 1.25, L * .56), (r * .8, L * .57), (0, L * .57)], 20), SUB, M)
    b.put(ring(r, r * 1.2, L * .1, L * .15, .004, 20), BRZ, M); b.put(ring(r, r * 1.15, L * .3, L * .33, .004, 20), STL, M)
    b.put(disc(r * .58, L, .004, 16), STL, M)
    for z in (0, L): b.put(lathe([(0, -r * .9), (r * .95, -r * .9), (r * 1.15, -r * .6), (r * 1.15, r * .6), (r * .95, r * .9), (0, r * .9)], 18), SUB, M @ T(0, 0, z) @ R('x', 90))

def cable(b, pts, r=.03, rib=14, m=RUB, ends=True):
    c = curve(pts, 10); b.put(tube(c, r, 10, rib, .14), m)
    if ends:
        for i, s in ((0, 1), (-1, -1)):
            d = (c[1] - c[0]) if i == 0 else (c[-2] - c[-1]); M = frame(c[i], (.1, .3, .2), d)
            b.put(lathe([(0, -.02), (r * 1.5, -.02), (r * 1.5, .06), (r * 1.15, .09), (0, .09)], 14), STL, M); b.put(ring(r, r * 1.35, .1, .14, .004, 14), BRZ, M)

def machine(b, P, x0, y0, x1, y1, z=0, seed=0, hi=.12):
    """Ordered machinery along the long side of a bed: a row of ribs, pipes in clamps, a few tanks."""
    rg = random.Random(seed); w, h = x1 - x0, y1 - y0; lon = h > w; L, B = (h, w) if lon else (w, h)
    at = (lambda s, t, z=0, r=0: P.at(x0 + t, y0 + s, z, 90 + r)) if lon else (lambda s, t, z=0, r=0: P.at(x0 + s, y0 + t, z, r))
    line = lambda t, zz, r, m, n=8, a=0, e=1: b.put(tube(P.map(np.array([((x0 + t, y0 + u * L, zz) if lon else (x0 + u * L, y0 + t, zz)) for u in np.linspace(a, e, n)])), r, 12), m)
    b.put(P.warp(prism(cut_rect(x0, y0, x1, y1), .03, .004, z - .03)), BLK); n = max(2, int(L / .17))
    for i in range(n): b.put(box(.055, B * .96, hi * (.62 if i % 4 else .95), .012), SUB, at((i + .5) * L / n, B / 2, z))
    k = max(1, int(B / .17)); used = 0
    for j in range(k):
        t = (j + .5) * B / k; q = rg.random(); r = min(.055, B / k * .36) * rg.uniform(.7, 1.05)
        if q < .30 and L > .7:                                    # tank with domed ends and straps
            a = rg.uniform(.05, .35) * L; l = min(L - a - .05, rg.uniform(.45, .9)); r = min(.085, B / k * .46)
            K = at(a, t, z + hi * .7) @ R('y', 90); b.put(lathe([(0, 0), (r * .6, .01), (r * .92, .05), (r, .10), (r, l - .10), (r * .92, l - .05), (r * .6, l - .01), (0, l)], 24), rg.choice((SUB, BRZ, ARM)), K)
            for u in (.25, .75): b.put(ring(r * .98, r * 1.10, l * u - .02, l * u + .02, .004, 24), STL if u < .5 else SUB, K)
            line(t, z + hi * .55, .018, RUB)
        else: line(t, z + hi * .72, r, rg.choice((STL, SUB, SUB, BRZ, RUB)))
    for i in range(max(1, int(L / .55))): b.put(box(.085, B * .92, hi * 1.05, .018), ARM, at((i + .5) * L / max(1, int(L / .55)), B / 2, z)); 

# ---------- engine pod: barrel on the z axis, jet towards -z, arm towards +x ----------
def side(b, poly, w, m, az=0, t=0, ch=.012):
    """Profile given in (radius, height), thickness w across, turned by az around the pod."""
    g = prism(poly, w, ch, both=True); v = g[0]; b.put((np.column_stack([v[:, 0], -(v[:, 2] - w / 2) + t, v[:, 1]]), g[1], g[2]), m, R('z', az))

T16 = math.tan(math.radians(11.25))
ROWS = [(1.02, .78), (.66, 1.00), (.12, 1.13), (-.88, 1.17), (-1.22, 1.16), (-2.00, 1.03)]   # height, distance of the flat faces from the axis
def rad(z): q = ROWS[::-1]; return float(np.interp(z, [a for a, _ in q], [r for _, r in q]))
def face(az, z0, z1, a0=-1, a1=1, dr=0):
    """Flat facet of the sixteen-sided barrel between heights z0 < z1; a0..a1 = part of its width, or more to span several."""
    P = lambda a, z: (R('z', az) @ np.array([rad(z) + dr, a * rad(z) * T16, z, 1]))[:3]; return Patch(P(a0, z0), P(a1, z0), P(a1, z1), P(a0, z1))
full = lambda P: [(0, 0), (P.w, 0), (P.w, P.h), (0, P.h)]

def boss_out(b, M):
    """Outer bearing cap: the only turned face on the flanks, with one lit arc below."""
    b.put(lathe([(0, .9), (.80, .9), (.80, 1.16), (.77, 1.20), (.66, 1.22), (.64, 1.26), (0, 1.26)], 72), SUB, M)
    b.put(lathe([(.50, 1.2), (.62, 1.2), (.62, 1.36), (.60, 1.39), (.53, 1.42), (.50, 1.40)], 80), ARM, M); b.put(ring(.625, .655, 1.24, 1.30, .006, 80), STL, M)
    b.put(ring(.475, .495, 1.22, 1.375, .004, 80), BLK, M); b.put(ring(.36, .47, 1.2, 1.36, .016, 72), SUB, M); b.put(ring(.455, .474, 1.36, 1.378, .003, 72, -118, -62), STRIP, M)
    b.put(disc(.36, 1.27, .01, 60), SUB, M); b.put(lathe([(.16, 1.27), (.30, 1.27), (.27, 1.36), (.19, 1.42), (.16, 1.42)], 60), ARM, M); b.put(ring(.30, .32, 1.27, 1.30, .004, 60), STL, M)
    b.put(disc(.16, 1.37, .01, 40), SUB, M); b.put(ring(.10, .13, 1.37, 1.39, .004, 40), STL, M); b.put(disc(.09, 1.385, .008, 32), LAMP, M)
    for i in range(12): b.put(box(.05, .022, .03, .004), SUB, M @ R('z', i * 30) @ T(.415, 0, 1.355))
    for i in range(60): b.put(box(.035, .022, .05, .005), SUB if i % 5 else STL, M @ R('z', i * 6) @ T(.695, 0, 1.20))
    for i in range(24): b.put(bolt(.010, .008), SUB, M @ R('z', i * 15 + 7.5) @ T(.575, 0, 1.392))
    for i in range(8): b.put(box(.12, .16, .15, .018), ARM, M @ R('z', i * 45 + 22.5) @ T(.725, 0, 1.13))

def scoop(b, az):
    """Air intake under a faceted hood: deep trapezoid mouth with upright vanes."""
    P = face(az, -.84, .30, -2.75, 2.75, .0); c, h = P.w / 2, P.h; K = lambda x, y: (c + x, y)
    mouth = [K(-.36, .16), K(.36, .16), K(.45, .30), K(.45, .60), K(-.45, .60), K(-.45, .30)]
    b.put(P.warp(prism(offset(ccw(mouth), -.05), .02, .003, .015)), BLK)
    for i in range(4): b.put(box(.90, .13, .022, .006), SUB if i % 2 else ARM, P.at(c, .215 + i * .105, .045) @ R('x', 38))
    for s in (-1, 1): b.put(box(.035, .46, .16, .008), SUB, P.at(c + s * .15, .39, .02))
    for s in (-1, 1): b.put(P.warp(prism([K(s * x, y) for x, y in ((.44, .10), (.58, .20), (.58, .74), (.46, .74), (.46, .28), (.36, .10))], .24, .024)), ARM)
    b.put(P.warp(prism([K(-.40, .02), K(.40, .02), K(.46, .10), K(.38, .17), K(-.38, .17), K(-.46, .10)], .24, .026)), ARM); b.put(P.warp(prism([K(-.22, .07), K(.22, .07), K(.22, .11), K(-.22, .11)], .252, .004)), STL)
    # hood: one folded plate from the crown down over the mouth
    r = R('z', az); V = lambda x, y, z: (r @ np.array([x, y, z, 1]))[:3]
    A, B_, C_ = Patch(V(1.27, -.55, -.05), V(1.27, .55, -.05), V(1.02, .46, .52), V(1.02, -.46, .52)), Patch(V(1.40, -.42, -.30), V(1.40, .42, -.30), V(1.27, .55, -.05), V(1.27, -.55, -.05)), None
    for Q, st, m in ((A, 'step', ARM), (B_, 'calm', PNT)): slab(b, Q, full(Q), st, .07, m, gap=.004)
    for s in (-1, 1):
        side(b, [(1.02, .50), (1.28, -.05), (1.41, -.30), (1.30, -.30), (1.14, -.12), (.98, .30)], .05, SUB, az, s * .46, .010)
    slab(b, B_, [(.10, B_.h * .22), (B_.w * .62, B_.h * .22), (B_.w * .55, B_.h * .76), (.10, B_.h * .76)], 'calm', .022, PNT, None, 0, .07); b.put(box(.16, .045, .03, .01), STL, B_.at(B_.w * .80, B_.h * .5, .065))
    bolts(b, A, [(A.w * u, A.h * v) for u in (.07, .93) for v in (.12, .88)], .066, .011); groove(b, B_, [(B_.w * .68, B_.h * .1), (B_.w * .62, B_.h * .9)], .07, .010)

def pod(b):
    core = [(0, 1.0)] + [(r * .955 / math.cos(math.radians(11.25)), z - .03) for z, r in ROWS] + [(0, -2.02)]; b.put(lathe(core[::-1], 16), SUB, R('z', 11.25))
    # top: the fan that breathes in, one slim ring of light
    b.put(lathe([(.62, .9), (.86, .9), (.86, 1.03), (.82, 1.09), (.74, 1.11), (.68, 1.09), (.64, 1.02)], 96), ARM); b.put(ring(.775, .80, 1.09, 1.125, .006, 96), STL); b.put(ring(.60, .645, .9, 1.06, .008, 96), SUB); b.put(disc(.60, .93, .003, 64), BLK)
    for i in range(17): b.put(box(.40, .12, .012, .004), SUB, R('z', i * 360 / 17) @ T(.40, 0, .985) @ R('x', 36))
    b.put(ring(.555, .568, .97, 1.035, .003, 96), HOT); b.put(lathe([(0, .9), (.23, .9), (.23, 1.0), (.20, 1.06), (.12, 1.10), (0, 1.115)], 40), ARM); b.put(ring(.225, .25, .95, 1.01, .004, 48), STL)
    for i in range(3): b.put(box(.44, .055, .06, .014), ARM, R('z', i * 120 + 15) @ T(.42, 0, 1.02))
    # crown plates and flanks between the ribs
    for q in range(4):
        az = 90 * q
        for d in (-22.5, 0, 22.5):
            P = face(az + d, .68, 1.0); t = slab(b, P, full(P), 'calm', .075, ARM if d else PNT, gap=.008); w, h = P.w, P.h
            if d: b.put(box(.20, .05, .022, .006), SUB, P.at(w / 2, h * .30, t - .004)); bolts(b, P, [(w * .22, h * .72), (w * .78, h * .72)], t - .004, .010)
            else: vent(b, P, w / 2, h * .42, .22, .15, t - .02, 4)
        for d in (-22.5, 22.5):
            P = face(az + d, .10, .64); t = slab(b, P, full(P), 'calm', .07, ARM, gap=.010, riv=.035); w, h = P.w, P.h; e = 1 if d > 0 else -1
            slab(b, P, [(w / 2 + e * x, y * h) for x, y in ((-.17, .10), (.10, .10), (.10, .52), (.02, .62), (-.17, .62))], 'step', .028, SUB, None, 0, t); groove(b, P, [(w * .08, h * .80), (w * .45, h * .80), (w * .60, h * .72), (w * .92, h * .72)], t, .010)
            P = face(az + d, -.86, .06)
            if q % 2: continue
            t = slab(b, P, full(P), 'calm', .07, ARM, gap=.010, riv=.035); w, h = P.w, P.h
            slab(b, P, cut_rect(w * .20, h * .10, w * .80, h * .46, (.03, .03, .08, .03)), 'step', .03, SUB, None, 0, t)
            for i in range(5): b.put(box(w * .52, .022, .02, .005), SUB, P.at(w / 2, h * (.56 + .05 * i), t - .004))
        if q == 2: boss_out(b, R('z', az) @ T(0, 0, .02) @ R('y', 90)); P = face(az, -.86, -.74); 
        if q % 2: scoop(b, az)
    # collar: one belt that ties ribs and skirt together
    k = 1 / math.cos(math.radians(11.25))
    b.put(lathe([(1.0, -1.24), (1.20 * k, -1.24), (1.25 * k, -1.18), (1.25 * k, -.97), (1.20 * k, -.90), (1.0, -.90)], 16), ARM, R('z', 11.25))
    b.put(lathe([(1.2, -1.105), (1.262 * k, -1.105), (1.262 * k, -1.045), (1.2, -1.045)], 16), BRZ, R('z', 11.25))
    for i in range(16):
        a = i * 22.5 + 11.25; K = R('z', a) @ T(1.25, 0, -1.075) @ R('y', 90)
        if i % 4 in (1, 2): continue
        b.put(box(.20, .10, .045, .012), SUB, K); bolts_ = [b.put(bolt(.011, .008), STL, K @ T(x, 0, .045)) for x in (-.06, .06)]
    for i in range(16):
        P = face(i * 22.5, -1.24, -.90, dr=.085)
        if i % 4 != 2: groove(b, P, [(.06, P.h * .30), (P.w - .06, P.h * .30)], .0, .010); b.put(box(.12, .04, .02, .005), SUB, P.at(P.w * .5, P.h * .82, -.002))
    # skirt: upright pipes in deep slots between narrow armour staves
    for i in range(16):
        a = i * 22.5
        if i % 4 == 2: continue
        P = face(a, -1.98, -1.26); w, h = P.w, P.h
        if i % 4 == 0:
            slab(b, P, [(.03, .02), (w - .03, .02), (w - .03, h - .12), (w - .10, h - .03), (.10, h - .03), (.03, h - .12)], 'step', .085, ARM, gap=0)
            b.put(box(.16, .035, .02, .004), STRIP if i % 8 == 0 else STL, P.at(w / 2, h * .70, .13)); b.put(box(.20, .03, .03, .006), SUB, P.at(w / 2, h * .28, .125)); b.put(box(.20, .03, .03, .006), SUB, P.at(w / 2, h * .40, .125))
        else:
            for x, r, m in ((.07, .050, SUB), (.17, .046, STL), (.27, .052, SUB), (.365, .040, BRZ)): b.put(tube(P.map(np.array([(x if i % 4 == 1 else w - x, y, .045) for y in np.linspace(0, h, 4)])), r, 12), m)
            for y in (.10, .60): b.put(box(w * 1.02, .11, .115, .018), ARM, P.at(w / 2, y * h / .72, .01))
    # four ribs: from the crown over the barrel to the foot, one piece each
    for i in range(4):
        az = 45 + 90 * i; o = [(.84, 1.10), (1.06, .84), (1.24, .46), (1.34, .10), (1.37, -.40), (1.37, -.90), (1.43, -1.06), (1.43, -1.40), (1.36, -1.74), (1.20, -1.84), (1.0, -1.84), (1.0, .40), (.76, .96)]
        for s in (-1, 1): side(b, [(x - .035, z) for x, z in o], .085, SUB, az, s * .155, .012); side(b, o, .075, ARM, az, s * .085, .016)
        side(b, [(x - .055, z - .01) for x, z in o], .10, BLK, az, 0, .004)
        side(b, [(.90, 1.10), (1.11, .85), (1.29, .47), (1.355, .24), (1.30, .22), (1.22, .42), (1.03, .78), (.86, 1.0)], .20, PNT, az, 0, .022)      # brow over the shoulder
        side(b, [(1.40, -.52), (1.435, -.60), (1.435, -.90), (1.49, -1.04), (1.49, -1.40), (1.42, -1.62), (1.34, -1.62), (1.34, -.52)], .22, ARM, az, 0, .024)
        K = R('z', az) @ T(1.355, 0, -.14) @ R('y', 90); b.put(box(.26, .04, .02, .004), STRIP, K)
        for z in (.10, -.36): b.put(box(.05, .16, .04, .010), SUB, R('z', az) @ T(rad(z) + .20, 0, z) @ R('y', 90))
        for s in (-1, 1):
            for z in (.30, .12, -.06, -.24, -.42, -.60, -.78, -1.14, -1.30, -1.46): b.put(bolt(.013, .010), STL if z in (.30, -.42, -1.14) else SUB, R('z', az) @ T(rad(z) + (.13 if z > -1 else .185), s * .196, z) @ R('x', -90 * s))
        for z in (-.62, -.72, -.82): b.put(box(.022, .14, .02, .005), SUB, R('z', az) @ T(1.432, 0, z) @ R('y', 90))
        b.put(box(.04, .20, .02, .005), STL, R('z', az) @ T(1.485, 0, -1.22) @ R('y', 90))
        for s in (-1, 1):
            c = [(R('z', az) @ np.array([rad(z) + .07, s * y, z, 1]))[:3] for z, y in ((.55, .24), (.1, .255), (-.45, .255), (-.92, .25))]; b.put(tube(curve(c, 5), .026, 8), RUB if s > 0 else SUB)
            for z in (.30, -.05, -.40, -.75): b.put(ring(.022, .040, -.03, .03, .006, 14), BRZ if s < 0 else SUB, R('z', az) @ T(rad(z) + .07, s * .252, z))
    # nozzle: flange, lugs, short dark petals tucked inside
    z = Builder(); z.put(ring(.84, 1.10, -2.32, -2.18, .025, 72), SUB); z.put(ring(.84, 1.13, -2.31, -2.25, .012, 72), STL); z.put(ring(.84, 1.06, -2.46, -2.31, .022, 72), ARM); z.put(ring(.84, 1.075, -2.415, -2.375, .008, 72), BRZ)
    for i in range(20): z.put(box(.09, .13, .17, .018), ARM if i % 2 else SUB, R('z', i * 18) @ T(1.08, 0, -2.40))
    for i in range(20):
        o = i % 2; K = R('z', i * 18) @ frame((.88 + .03 * o, 0, -2.42), (0, 1, 0), (1, 0, .14)) @ R('z', 180); pt = [(-.125, 0), (.125, 0), (.13, .12), (.10, .19), (-.10, .19), (-.13, .12)]
        z.put(prism(pt, .035, .010, both=True), SUB if o else STL, K); z.put(box(.10, .05, .055, .008), ARM, K @ T(0, .05))
    z.put(lathe([(.97, -2.38), (.88, -2.57), (.85, -2.56), (.80, -2.40), (.70, -2.22), (.58, -2.08), (.0, -2.0)], 72), HOT)
    for r, h in ((.80, -2.44), (.70, -2.28), (.58, -2.14)): z.put(ring(r - .03, r + .015, h - .02, h + .02, .006, 72), HOT)
    z.put(lathe([(0, -2.02), (.30, -2.04), (.26, -2.2), (.12, -2.38), (0, -2.44)], 40), HOT)
    for i in range(12): z.put(box(.34, .02, .10, .004), HOT, R('z', i * 30) @ T(.44, 0, -2.2))
    b.merge(z, T(0, 0, .19))

def claw(b, az, u):
    """Landing foot under a rib, drawn in (radius, height): two broad toes, a heel and a flat sole. u: 1 standing, 0 folded, or between."""
    h, k, f, tip = (np.array(p) * u + np.array(q) * (1 - u) for p, q in zip(((1.24, -1.60), (1.67, -1.80), (1.62, -2.36), 0), ((1.24, -1.60), (1.36, -1.80), (1.27, -1.98), -78))); landed = u > .02; mid = lambda a, c: a * u + c * (1 - u)
    def link(p, q, w0, w1, wide, m):
        d = unit(q - p); n = np.array([-d[1], d[0]]); L = np.linalg.norm(q - p)
        side(b, [p + n * w0 - d * .06, p - n * w0 - d * .06, p - n * w0 + d * L * .4, q - n * w1 + d * .05, q + n * w1 + d * .05, p + n * w0 * 1.1 + d * L * .4], wide, m, az, 0, .022)
        for s in (-1, 1): side(b, [p + n * w0 * .55 + d * .05, p - n * w0 * .55 + d * .05, q - n * w1 * .55 - d * .05, q + n * w1 * .55 - d * .05], .03, SUB, az, s * (wide / 2 + .008), .008)
    def joint(p, r, w):
        M = R('z', az) @ T(p[0], w / 2, p[1]) @ R('x', 90); b.put(disc(r, w, .016, 32), SUB, M)
        for q in (M @ T(0, 0, w), M @ R('x', 180)): b.put(disc(r * .5, .018, .006, 24), ARM, q)
    for s in (-1, 1): side(b, [(1.0, -1.36), (1.30, -1.42), (1.42, -1.54), (1.38, -1.70), (1.24, -1.78), (1.0, -1.78)], .09, ARM, az, s * .27, .018)
    link(h, k, .17, .15, .38, ARM); joint(h, .14, mid(.62, .40)); joint(k, .16, mid(.44, .36))
    link(k, f, .17, .13, .32, ARM); joint(f, .13, mid(.46, .30))
    if landed:
        dl = unit(f - k); nl = np.array([-dl[1], dl[0]]); side(b, [k + nl * .15 + dl * .14, k + nl * .20 + dl * .20, f + nl * .16 - dl * .18, f + nl * .10 - dl * .08], .20, PNT, az, 0, .014)
        for s in (-1, 1): r3 = lambda p, y: (R('z', az) @ np.array([p[0], y, p[1], 1]))[:3]; piston(b, r3((1.22, -1.80), s * .10), r3(f + (-.10, .16), s * .10), .036)
    F = R('z', az) @ T(f[0], 0, f[1]) @ R('y', -tip)
    def put3(poly, w, m, M, ch): g = prism(poly, w, ch, both=True); v = g[0]; b.put((np.column_stack([v[:, 0], -(v[:, 2] - w / 2), v[:, 1]]), g[1], g[2]), m, M)
    for s in (-1, 1):
        M = F @ T(0, s * .108, 0) @ R('z', s * mid(9, 5))
        put3([(-.08, .10), (.10, .13), (.24, .07), (.43, -.08), (.45, -.14), (.45, -.19), (-.06, -.19), (-.12, -.08)], .185, ARM, M, .024)
        put3([(-.03, -.17), (.47, -.17), (.47, -.215), (.43, -.23), (-.01, -.23)], .205, STL, M, .010); put3([(.05, .13), (.13, .155), (.26, .10), (.36, .015), (.33, .0), (.22, .07)], .10, PNT, M, .010)
    put3([(-.05, .05), (.12, .07), (.27, -.02), (.40, -.12), (.40, -.20), (-.05, -.20)], .14, SUB, F, .012)
    put3([(.03, .06), (-.12, .06), (-.27, -.09), (-.30, -.19), (-.02, -.19)], .20, ARM, F, .022); put3([(-.02, -.17), (-.32, -.17), (-.32, -.21), (-.29, -.23), (-.03, -.23)], .23, STL, F, .010)

# ---------- arm: from the hull to the pod ----------
PK = 1.13                                                         # size of a pod against the drawing above
def arm(b, s, e, p):
    """Short heavy joint: two armoured decks with pipes between them, an upright hinge drum, a collared stub into the pod."""
    s, e, p = (np.asarray(q, float) for q in (s, e, p)); d = unit((e - s) * (1, 1, 0)); L = np.linalg.norm((e - s)[:2]); M = frame(s, d, U)
    pl = lambda z, up=1: Patch(*[(M @ (x, y, z, 1))[:3] for x, y in (((-1, -1), (L + 1, -1), (L + 1, 1), (-1, 1)) if up > 0 else ((-1, 1), (L + 1, 1), (L + 1, -1), (-1, -1)))])
    o = [(-.7, -.66), (L * .30, -.70), (L * .62, -.56), (L + .10, -.52), (L + .42, -.30), (L + .42, .30), (L + .10, .52), (L * .62, .56), (L * .30, .70), (-.7, .66)]; sh = lambda q: [(x + 1, y + 1) for x, y in q]
    b.put(prism(offset(ccw(o), .13), .56, .02, -.28), SUB, M)
    A = pl(.26); t = slab(b, A, sh(o), 'step', .16, ARM, gap=0)
    B2 = pl(-.26, -1); slab(b, B2, sh([(x, -y) for x, y in o]), 'step', .16, ARM, gap=0)
    slab(b, A, sh([(-.45, -.36), (L * .30, -.38), (L * .45, -.30), (L * .45, .30), (L * .30, .38), (-.45, .36)]), 'tray', .05, PNT, SUB, 0, t)
    K = A.at(1 + L * .22, 1, t + .02); b.put(box(.20, .20, .05, .02, .035), ARM, K); b.put(box(.05, .15, .065, .01), STL, K)   # square latch
    for y in (-1, 1):
        for r, z, m in ((.052, .13, SUB), (.040, .02, BRZ), (.046, -.10, RUB)):
            b.put(tube(curve([(M @ (x, y * w, z, 1))[:3] for x, w in ((-.6, .62), (L * .30, .62), (L * .62, .50), (L + .10, .46), (L + .3, .34))], 6), r, 12), m)
        for x in (-.1, L * .35, L * .75): b.put(box(.09, .13, .42, .016), ARM, M @ T(x, y * (.60 if x < L * .5 else .50), -.21))
    E = T(*e); b.put(lathe([(0, -.70), (.34, -.70), (.40, -.64), (.40, -.52), (.50, -.48), (.53, -.44), (.53, .44), (.50, .48), (.40, .52), (.40, .60), (.35, .66), (0, .66)], 64), SUB, E)
    for z0, z1, r, m in ((-.40, -.26, .57, ARM), (-.16, .16, .59, ARM), (.26, .40, .57, ARM), (-.23, -.19, .555, STL), (.19, .23, .555, STL)): b.put(ring(r - .1, r, z0, z1, .016, 64), m, E)
    for i in range(12): b.put(box(.05, .10, .24, .012), SUB, E @ R('z', i * 30) @ T(.585, 0, -.12))
    b.put(ring(.22, .34, -.76, -.68, .016, 48), ARM, E); b.put(disc(.22, .03, .004, 40, -.72), BLK, E); b.put(hexa(.12, .05, .012), SUB, E @ T(0, 0, -.76))
    b.put(ring(.21, .29, .64, .70, .012, 48), ARM, E); b.put(ring(.115, .165, .655, .69, .006, 48), SUB, E); b.put(dome(.10, .035, 32, 5, .655), LAMP, E)
    f = unit(p - e); D = np.linalg.norm(p - e); a, z = .42, D - 1.17 * PK; K = frame(e, U, f)      # stub: from the drum to the barrel
    b.put(disc(.36, D - 1.0, .01, 48), SUB, K); b.put(lathe([(0, .40), (.46, .40), (.50, .44), (.50, .60), (.46, .64), (0, .64)], 56), ARM, K)
    x = .68
    while x < z - .16: b.put(ring(.34, .42, x, x + .055, .014, 56), SUB if int(round(x * 100)) % 3 else STL, K); x += .085
    b.put(lathe([(.3, z - .16), (.54, z - .16), (.60, z - .10), (.62, z + .02), (.72, z + .06), (.76, z + .12), (.76, z + .30), (.3, z + .30)], 72), ARM, K); b.put(ring(.60, .645, z - .055, z - .01, .008, 72), STL, K)
    for i in range(8): b.put(box(.10, .15, .16, .018), SUB, K @ R('z', i * 45 + 22.5) @ T(.655, 0, z - .02))
    for i in (40, 140, 220, 320): r = R('z', i); piston(b, (K @ r @ np.array([.50, 0, .50, 1]))[:3], (K @ r @ np.array([.56, 0, z - .02, 1]))[:3], .045)
    w = M[:3, 1]
    for j, (y, r) in enumerate(((.38, .062), (-.02, .045), (-.36, .055))):   # hanging hoses
        q = s + d * .25 + w * y - U * .40; c = p - f * 1.22 * PK - U * .78 + w * y * .6
        cable(b, [q, q + d * .22 - U * .20, (q + c) / 2 - U * (.36 + .07 * j), c - d * .20 - U * .12, c + f * .14], r, 16)
