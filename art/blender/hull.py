"""Hull: five long edges run from the canopy to the stern; armour lies between them, machinery shows under them."""
import os
from parts import *

LN = {  # right-hand edges: y, x, z. Knots slide back from the spine to the rim, so the cross seams sweep like an arrow
    'M': [(4.35, 0, 1.30), (2.7, 0, 1.78), (1.4, 0, 2.05), (-1.9, 0, 2.34), (-4.8, 0, 2.02), (-7.2, 0, 1.32), (-8.0, 0, 1.1)],                    # crest
    'S': [(4.35, .50, 1.30), (2.7, .74, 1.78), (.9, .98, 2.05), (-2.4, 1.16, 2.14), (-5.3, 1.04, 1.74), (-7.2, .82, 1.20), (-8.0, .7, 1.0)],       # spine
    'W': [(4.35, 1.32, .76), (2.35, 1.66, 1.10), (.1, 2.66, 1.32), (-3.1, 3.12, 1.16), (-5.9, 2.72, .90), (-7.2, 2.34, .70), (-8.0, 2.12, .60)],   # brow
    'R': [(4.35, 1.50, .00), (2.9, 1.82, .30), (1.0, 2.98, .46), (-2.7, 3.86, .32), (-5.2, 3.64, .28), (-7.2, 3.06, .20), (-8.0, 2.62, .24)],      # rim
    'T': [(4.35, 1.36, -.06), (2.9, 1.55, .10), (1.0, 2.40, .16), (-2.7, 3.22, .08), (-3.2, 2.70, .08), (-4.8, 2.70, .06), (-5.2, 3.02, .04), (-7.2, 2.56, .0)],
    'C': [(4.35, 1.22, -.62), (2.9, 1.55, -.74), (1.0, 2.62, -.82), (-2.7, 3.44, -.86), (-3.2, 2.92, -.86), (-4.8, 2.92, -.82), (-5.2, 3.22, -.80), (-7.2, 2.70, -.55)],   # chine
    'K': [(4.35, .70, -1.00), (2.9, .90, -1.36), (1.0, 1.25, -1.66), (-2.7, 1.60, -1.74), (-5.2, 1.46, -1.46), (-7.2, 1.20, -.96)]}              # keel
def pt(l, y): q = LN[l][::-1]; ys = [a[0] for a in q]; return np.array([np.interp(y, ys, [a[1] for a in q]), y, np.interp(y, ys, [a[2] for a in q])])
mx = lambda p: np.asarray(p) * (-1, 1, 1)
def band(l, k, y1, y0, k1=None, k0=None): return Patch(pt(l, y0), pt(k, y0 if k0 is None else k0), pt(k, y1 if k1 is None else k1), pt(l, y1))   # k1, k0: other ends on the second edge
def spine(y1, y0): return Patch(mx(pt('S', y0)), pt('S', y0), pt('S', y1), mx(pt('S', y1)))
def belly(y1, y0): return Patch(pt('K', y0), mx(pt('K', y0)), mx(pt('K', y1)), pt('K', y1))
def fr(P, poly): return [(u * P.w, v * P.h) for u, v in poly]
def skin(b, P, z=0, th=.05, m=HUL): b.put(P.warp(prism(full(P), th, .002, z - th)), m)
def bay(b, P, x0, y0, x1, y1, d=.30, top=.12, seed=0, fr_=.07):
    """Deep opening with a frame, walls and ordered machinery on its floor."""
    o = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]; c = [(x0 + .0, y0), (x1, y0), (x1, y1), (x0, y1)]
    for (a, e), s in (((( x0, (y0 + y1) / 2), (y1 - y0)), 0), (((x1, (y0 + y1) / 2), (y1 - y0)), 0), ((((x0 + x1) / 2, y0), (x1 - x0)), 1), ((((x0 + x1) / 2, y1), (x1 - x0)), 1)):
        b.put(box(e + fr_ if s else fr_, fr_ if s else e + fr_, d + top + .02, .016), SUB, P.at(*a, -d))
    machine(b, P, x0, y0, x1, y1, -d, seed, min(.18, d * .6))
def louvres(b, P, poly, n, depth=.16, along='y', m=SUB, lit=None, th=.12, tilt=40, fw=.09):
    """Long intake: many-sided frame around slanted blades; lit = a thin line deep between the blades."""
    p = ccw(poly); q = offs(p, fw); k = len(p); z = lambda a, h: np.column_stack([a, np.full(k, h)]); rings = [z(p, -.06), z(p, th - .02), z(offs(p, .02), th), z(offs(p, fw - .012), th), z(q, th - .015), z(q, -depth)]
    b.put(P.warp(G(np.concatenate(rings), [(r * k + i, r * k + (i + 1) % k, (r + 1) * k + (i + 1) % k, (r + 1) * k + i) for r in range(5) for i in range(k)])), ARM); b.put(P.warp(G(z(q, -depth), [tuple(range(k))])), BLK)
    lo, hi = q.min(0), q.max(0); a = 1 if along == 'y' else 0; L = hi[a] - lo[a]
    for i in range(n):
        t = lo[a] + (i + .5) * L / n; w = []                       # span of the opening at this blade
        for (u, v) in zip(q, np.roll(q, -1, 0)):
            if (u[a] > t) != (v[a] > t): w.append(u[1 - a] + (v[1 - a] - u[1 - a]) * (t - u[a]) / (v[a] - u[a]))
        if len(w) < 2: continue
        c = (min(w) + max(w)) / 2; l = max(w) - min(w); K = P.at(*((c, t) if a else (t, c)), -depth * .35, 0 if a else 90) @ R('x', tilt)
        b.put(box(l, L / n * 1.15, .022, .006), m, K)
        if lit is not None and i % 2 == 0: b.put(box(l * .55, .016, .012, .002), lit, P.at(*((c, t + L / n * .5) if a else (t + L / n * .5, c)), -depth + .01, 0 if a else 90))
def bulk(b, y, poly, sgn, th=.10, style='step', m=ARM, m2=SUB):
    """Closing wall in a cross plane; poly in (x, z); sgn = side it faces along y."""
    F = frame((0, y, 0), (-sgn, 0, 0), (0, sgn, 0)); p = ccw([(-sgn * x, z) for x, z in poly]); lo, hi = p.min(0), p.max(0); P = Patch(*[(F @ (*q, 0, 1))[:3] for q in ((lo[0], lo[1]), (hi[0], lo[1]), (hi[0], hi[1]), (lo[0], hi[1]))])
    slab(b, P, p - lo, style, th, m, m2, 0); return P, lo, sgn
def dash(b, P, x, y, z, rot=0): b.put(box(.20, .035, .012, .003), ORG, P.at(x, y, z, rot))

def half(b):
    """Right half."""
    for l, k, ys in (('T', 'C', (4.35, 2.9, 1.0, -2.7, -3.2, -4.8, -5.2, -7.2)), ('C', 'K', (4.35, 2.9, 1.0, -2.7, -3.2, -4.8, -5.2, -7.2))):
        for y1, y0 in zip(ys, ys[1:]):
            if y1 != 1.0: skin(b, band(l, k, y1, y0))
    A, B_, C_, D_, E_ = (band('S', 'W', *q) for q in ((4.35, 2.7, 4.35, 2.35), (2.7, .9, 2.35, .1), (.9, -2.4, .1, -3.1), (-2.4, -5.3, -3.1, -5.9), (-5.3, -7.2, -5.9, -7.2)))
    for P in (A, B_, D_, E_): skin(b, P)
    skin(b, C_, -.30)
    # ---- upper slope, spine to brow: a few wide plates, raised where they overlap
    P = A; W, H = P.w, P.h; slab(b, P, full(P), 'calm', .11, PNT); t = slab(b, P, fr(P, [(0, 0), (1, 0), (1, .46), (.62, .62), (0, .62)]), 'calm', .05, PNT, None, 0, .11, .05)
    slab(b, P, cut_rect(W * .28, H * .16, W * .76, H * .36, (.05,) * 4), 'calm', .03, ARM, None, 0, t); b.put(box(.16, .04, .03, .008), SUB, P.at(W * .52, H * .26, t + .03)); vent(b, P, W * .62, H * .80, .26, .20, .11, 4)
    P = B_; W, H = P.w, P.h
    slab(b, P, full(P), 'calm', .10)
    t = slab(b, P, fr(P, [(.05, .34), (.30, .20), (1.0, .20), (1.0, .82), (.88, .95), (.05, .95)]), 'calm', .09, ARM, None, 0, .10, .06)   # epaulette over the front arm
    dash(b, P, W * .92, H * .60, t, 90)
    groove(b, P, fr(P, [(.05, .74), (.42, .74), (.56, .84), (1, .84)]), t, .016)
    P = C_; W, H = P.w, P.h                                         # long six-sided intake, parallel to the brow
    ho = [(.36, .20), (.74, .20), (.88, .29), (.88, .68), (.74, .78), (.36, .66)]; louvres(b, P, fr(P, ho), 17, .24, 'y', SUB, HOT, .17)
    slab(b, P, fr(P, [(0, 0), (1, 0), (1, .29), (.88, .29), (.74, .20), (.36, .20), (.36, .52), (0, .60)]), 'calm', .12, riv=.06)
    slab(b, P, fr(P, [(0, .60), (.36, .52), (.36, .66), (.74, .78), (.88, .68), (1, .68), (1, 1), (0, 1)]), 'calm', .15, riv=.06)
    groove(b, P, fr(P, [(.02, .86), (.50, .86), (.60, .92), (.98, .92)]), .15, .014)
    b.put(P.warp(prism(fr(P, [(.89, .29), (1, .29), (1, .68), (.89, .68)]), .16, .02, -.04)), SUB)
    slab(b, P, fr(P, [(.07, .06), (.62, .06), (.62, .13), (.27, .13), (.27, .44), (.07, .50)]), 'step', .035, ARM, None, 0, .12)
    P = D_; W, H = P.w, P.h
    slab(b, P, full(P), 'calm', .11); t = slab(b, P, fr(P, [(.06, .50), (.30, .38), (1, .38), (1, 1), (.06, 1)]), 'calm', .08, ARM, None, 0, .11, .06)
    for i in range(5): b.put(box(.62, .07, .055, .016), SUB if i % 2 else ARM, P.at(W * .74, H * (.62 + i * .046), t - .01, 14))
    groove(b, P, fr(P, [(.20, .97), (.20, .72), (.32, .60), (.32, .41)]), t, .014)
    slab(b, P, fr(P, [(.40, .10), (.84, .10), (.84, .22), (.72, .28), (.40, .28)]), 'tray', .045, ARM, SUB, 0, .11); vent(b, P, W * .60, H * .185, .42, .24, .08, 5); dash(b, P, W * .90, H * .48, t, 90)
    P = E_; W, H = P.w, P.h
    slab(b, P, fr(P, [(0, .46), (.50, .46), (.66, .34), (1, .34), (1, 1), (0, 1)]), 'calm', .13, riv=.06); slab(b, P, fr(P, [(0, 0), (1, 0), (1, .34), (.66, .34), (.50, .46), (0, .46)]), 'step', .10, PNT)
    # ---- shields, brow to rim: neck cheek, long shoulder shield, tail quarter
    P = band('W', 'R', 4.35, 2.95, 4.35, 2.95); skin(b, P, 0, .10, SUB); slab(b, P, fr(P, [(0, 0), (.82, 0), (1, .16), (1, 1), (0, 1)]), 'step', .12, PNT)
    P = band('W', 'R', 1.35, .1, 1.0, -.5); W, H = P.w, P.h; skin(b, P, 0, .10, SUB); slab(b, P, fr(P, [(0, 0), (1, 0), (1, .80), (.80, 1), (0, 1)]), 'calm', .17, riv=.06)
    P = band('W', 'R', .1, -2.7, -.5, -2.7); W, H = P.w, P.h; skin(b, P, 0, .10, SUB)
    slab(b, P, fr(P, [(0, .26), (.40, .26), (.72, .14), (1, .14), (1, 1), (0, 1)]), 'calm', .15, riv=.06); slab(b, P, fr(P, [(0, .02), (.80, .02), (1, .06), (1, .14), (.72, .14), (.40, .26), (0, .26)]), 'line', .12, ARM)
    slab(b, P, fr(P, [(.36, .36), (.78, .36), (.78, .60), (.66, .68), (.36, .68)]), 'tray', .045, ARM, SUB, 0, .15); machine(b, P, W * .46, H * .41, W * .68, H * .59, .14, 5, .05)
    P = band('W', 'R', -5.2, -5.9, -5.2, -6.2); skin(b, P, 0, .10, SUB); slab(b, P, fr(P, [(0, 0), (1, 0), (1, .84), (.80, 1), (0, 1)]), 'calm', .16, riv=.06)
    P = band('W', 'R', -5.9, -7.2, -6.2, -7.2); W, H = P.w, P.h; skin(b, P, 0, .10, SUB); slab(b, P, full(P), 'calm', .13); slab(b, P, fr(P, [(.30, .12), (.82, .12), (.82, .60), (.62, .78), (.30, .78)]), 'step', .04, ARM, None, 0, .13)
    P2 = band('W', 'R', -7.2, -7.98); skin(b, P2, 0, .10, SUB); slab(b, P2, fr(P2, [(0, .10), (.18, .0), (.80, .0), (1, .20), (1, 1), (0, 1)]), 'step', .12, PNT)
    b.put(box(.05, .26, .05, .008), LAMP, P2.at(P2.w * .5, .0, .02) @ R('z', 90))
    # dark rail between spine and slope: the longest line of the ship
    n = [4.0, 2.7, .9, -2.4, -5.3, -7.15]
    for ya, yb in zip(n, n[1:]):
        p, q = pt('S', ya) + (0, 0, .06), pt('S', yb) + (0, 0, .06); beam(b, p, q, .17, .17, SUB, (.25, 0, 1), .03); beam(b, p, q, .05, .185, ARM, (.25, 0, 1), .01); m_ = max(1, int((ya - yb) / 1.1))
        for i in range(m_): e = p + (q - p) * (i + .5) / m_; beam(b, e, e + (q - p) * .22 / np.linalg.norm(q - p), .24, .20, ARM, (.25, 0, 1), .03, .01)
    # brow edge from the canopy to the stern, rim lip under each shield
    n = [4.0, 2.35, .1, -3.1, -5.9, -7.2, -7.95]
    for ya, yb in zip(n, n[1:]): beam(b, pt('W', ya) + (0, 0, .05), pt('W', yb) + (0, 0, .05), .19, .19, ARM, (.45, 0, 1), .035)
    for n in ((4.3, 2.95), (1.0, -2.7), (-5.2, -7.2, -7.95)):
        for ya, yb in zip(n, n[1:]): beam(b, pt('R', ya) + (0, 0, -.02), pt('R', yb) + (0, 0, -.02), .15, .25, SUB, U, .035)
    # machinery wall under the brow at both arm roots
    for (y1, y0), sd in (((2.9, 1.0), 1), ((-2.7, -5.2), 2)):
        top0, top1 = pt('W', y0) + (-.12, 0, -.04), pt('W', y1) + (-.12, 0, -.04); lo0, lo1 = pt('C', max(y0, -4.8)) * (1, 0, 1) + (-.22, y0, .14), pt('C', min(y1, -3.2) if y1 < 0 else y1) * (1, 0, 1) + (-.22, y1, .14)
        if sd == 1: lo0 = np.array([1.95, y0, -.70])
        P = Patch(top0, lo0, lo1, top1); machine(b, P, .02, .04, P.w - .02, P.h - .04, -.12, 11 + sd, .22)
        for v in (.03, .97): b.put(P.warp(prism(cut_rect(0, v * P.h - .06, P.w, v * P.h + .06), .34, .02, -.12)), ARM)
    # cross walls that close the shields at the arm roots
    for y, s in ((1.0, 1), (-2.7, -1), (-5.2, 1)):
        w, r, c = pt('W', y), pt('R', y), pt('C', y); bulk(b, y, [(w[0] - .5, w[2] - .06), (w[0], w[2] - .02), (r[0] - .02, r[2] - .08), (r[0] - .16, r[2] - .22), (c[0] - .02, c[2] + .02), (c[0] - .9, c[2] - .10)], s, .07, 'step', ARM, SUB)
    # ---- flank under the rim: dark, recessed, mechanical
    for y1, y0, sd in ((4.3, 2.95, 1), (-5.24, -7.16, 3)):
        P = band('T', 'C', y1, y0); W, H = P.w, P.h
        if sd == 1: slab(b, P, fr(P, [(.02, .02), (.98, .02), (.98, .98), (.02, .98)]), 'step', .08, ARM); b.put(box(.05, .34, .02, .004), STRIP, P.at(W * .5, H * .62, .125))
        else: machine(b, P, .02, .02, W - .02, H - .02, -.02, 8, .18)
    # ---- belly, chine to keel: quiet slanted plates over a pipe channel
    ys = (4.35, 2.9, 1.0, -2.7, -5.2, -7.2)
    for i, (y1, y0) in enumerate(zip(ys, ys[1:])):
        if i == 2: continue
        P = band('C', 'K', y1, y0); W, H = P.w, P.h; g = .16 / W
        b.put(P.warp(prism(cut_rect(-.02, 0, .16, H), .20, .035, -.02)), ARM)
        if i in (2, 3):
            slab(b, P, fr(P, [(g, .50), (.62, .50), (.80, .40), (1, .40), (1, 1), (g, 1)]), 'calm', .13); slab(b, P, fr(P, [(g, 0), (1, 0), (1, .40), (.80, .40), (.62, .50), (g, .50)]), ('line', 'calm')[i % 2], .10)
        else: slab(b, P, fr(P, [(g, 0), (1, 0), (1, .84), (.82, 1), (g, 1)]), ('step', 'calm', 0, 0, 'step')[i], .12, ARM)
    P = band('C', 'K', 2.9, 1.0); lamp(b, P.at(P.w * .78, P.h * .30, .12), .10)
    P = band('C', 'K', -5.2, -7.2); lamp(b, P.at(P.w * .50, P.h * .16, .165), .075)

def deck(b):
    """Centre line: spine, exhaust, belly channel, stern."""
    for y1, y0 in ((4.35, 2.9), (2.9, 1.0), (1.0, -2.7), (-2.7, -5.2), (-5.2, -7.2)): skin(b, belly(y1, y0))
    # behind the cabin: a deep machinery opening, then three pairs of plates folded along the crest
    P = spine(2.7, .9); W, H = P.w, P.h; c = W / 2; x = .44; skin(b, P, -.30); f = lambda u, v: (c + s * u * W / 2, v * H)
    bay(b, P, c - x, H * .34, c + x, H * .86, .27, .12, 21)
    for s in (-1, 1):
        k = (x + .04) / (W / 2); slab(b, P, [f(k, .30), f(1, .0), f(1, 1), f(k, 1)], 'calm', .13); slab(b, P, [f(0, .278), f(1, 0), f(k, .30), f(0, .30)], 'calm', .13, ARM) if False else None
    slab(b, P, [(c - x - .02, H * .13), (c, H * .278), (c + x + .02, H * .13), (c + x + .02, H * .31), (c - x - .02, H * .31)], 'calm', .13)
    slab(b, P, cut_rect(c - x - .03, H * .88, c + x + .03, H, (.08, .08, 0, 0)), 'calm', .11, PNT)
    for s in (1, -1):
        def fold(y1, y0, k1, k0):
            P = band('M', 'S', y1, y0, k1, k0); return P if s > 0 else Patch(*[mx(q) for q in (P.p[1], P.p[0], P.p[3], P.p[2])])
        g = lambda P, q: [((u if s > 0 else 1 - u) * P.w, v * P.h) for u, v in q]
        P = fold(1.4, -1.9, .9, -2.4); W, H = P.w, P.h; skin(b, P); slab(b, P, full(P), 'calm', .12)
        slab(b, P, g(P, [(0, .16), (.62, .16), (.70, .22), (.50, .90), (0, .90)]), 'calm', .07, ARM, None, 0, .12)
        slab(b, P, g(P, [(.10, .50), (.50, .50), (.44, .74), (.30, .82), (.10, .82)]), 'step', .035, ARM, None, 0, .19)
        groove(b, P, g(P, [(.0, .42), (.60, .42)]), .19, .014); groove(b, P, g(P, [(.0, .30), (.30, .30), (.40, .22), (.40, .17)]), .19, .014)
        P = fold(-1.9, -4.8, -2.4, -5.3); skin(b, P); slab(b, P, g(P, [(0, .0), (1, 0), (1, 1), (0, 1)]), 'calm', .11)
        slab(b, P, g(P, [(.30, .74), (.92, .74), (.92, .95), (0, .95), (0, .90)]), 'calm', .06, ARM, None, 0, .11)
        P = fold(-4.8, -7.2, -5.3, -7.2); skin(b, P); slab(b, P, full(P), 'calm', .13); slab(b, P, g(P, [(.0, .10), (.46, .10), (.74, .28), (.74, .80), (0, .86)]), 'line', .05, ARM, SUB, 0, .13)
    # exhaust block, low and six-sided, across the crest
    zc = pt('M', -3.7)[2]; F = T(0, -3.55, zc - .10) @ R('x', 6.5); hx = lambda k, h=1: [(a * k, v * k * h) for a, v in ((-.52, -.52), (.52, -.52), (.88, 0), (.52, .52), (-.52, .52), (-.88, 0))]
    Q = Patch(*[(F @ (u, v, .30, 1))[:3] for u, v in ((-1, -1), (1, -1), (1, 1), (-1, 1))]); louvres(b, Q, [(1 + a, 1 + v) for a, v in hx(1)], 5, .20, 'y', ARM, HOT, .13, 34, .12)
    p, q = ccw(hx(1.0)), ccw(hx(1.16)); z = lambda a, h: np.column_stack([a, np.full(6, h)]); b.put(G(np.concatenate([z(q, -.25), z(q, .16), z(offs(q, .03), .19), z(offs(p, .0), .19), z(p, .30)]), [(r * 6 + i, r * 6 + (i + 1) % 6, r * 6 + 6 + (i + 1) % 6, r * 6 + 6 + i) for r in range(4) for i in range(6)]), SUB, F)
    for i in range(6): a, d = q[i], q[(i + 1) % 6]; m = (a + d) / 2; b.put(box(np.linalg.norm(d - a) * .5, .10, .12, .02), ARM, F @ T(m[0], m[1], .10) @ R('z', math.degrees(math.atan2(*(d - a)[::-1]))))
    # sensor mast, off centre, folded back
    K = T(.80, -1.5, 2.36); b.put(box(.24, .34, .10, .03), SUB, K); b.put(box(.14, .16, .10, .02), ARM, K @ T(0, 0, .09)); b.put(prism([(-.10, 0), (.12, 0), (-.18, .62), (-.27, .62)], .035, .010, -.0175, True), ARM, K @ T(0, 0, .14) @ R('z', 90) @ R('x', 90)); b.put(dome(.022, .03, 14, 4), LAMP, K @ T(0, -.225, .755))
    # belly: keel channel and doors
    for i, (y1, y0) in enumerate(((4.35, 2.9), (2.9, 1.0), (1.0, -2.7), (-2.7, -5.2), (-5.2, -7.2))):
        P = belly(y1, y0); W, H = P.w, P.h; c = W / 2; machine(b, P, c - .26, .0, c + .26, H, .0, 40 + i, .12)
        for s in (-1, 1):
            q = [(c + s * u, v) for u, v in ((.33, 0), (W / 2, 0), (W / 2, H), (.33, H))]
            slab(b, P, q, ('calm', 'step', 'calm', 'line', 'calm')[i], .13); b.put(P.warp(prism(cut_rect(c + s * .29 - .045, 0, c + s * .29 + .045, H), .21, .02)), ARM)
            if i == 2:
                slab(b, P, [(c + s * u, v * H) for u, v in ((.50, .12), (W / 2 - .16, .12), (W / 2 - .16, .52), (W / 2 - .30, .58), (.50, .58))], 'step', .04, ARM, None, 0, .13)
                lamp(b, P.at(c + s * .80, H * .86, .13), .10)
    # stern: wall, one wide grille, two recessed frames, a sill
    y = -7.2; s, w, r, t, k_, kk = (pt(l, y) for l in 'SWRTCK'); o = [(p[0], p[2]) for p in (s, w, (2.62, y, .30), k_, kk)]; o = o + [(-x, z) for x, z in o[::-1]]
    F = frame((0, y, 0), (-1, 0, 0), (0, -1, 0)); b.put(prism([(-x, z) for x, z in o], .30, .02, -.24), SUB, F)
    Q = Patch(*[(F @ (x, z, .06, 1))[:3] for x, z in ((-3, -1), (3, -1), (3, 1), (-3, 1))]); f = lambda q: [(3 + a, 1 + v) for a, v in q]
    slab(b, Q, f([(-.80, 1.12), (-2.20, .66), (-2.42, .34), (-1.72, .52), (1.72, .52), (2.42, .34), (2.20, .66), (.80, 1.12)]), 'step', .16, ARM, None, .0)
    louvres(b, Q, f([(-1.62, .46), (-1.98, .18), (-1.62, -.12), (1.62, -.12), (1.98, .18), (1.62, .46)]), 5, .20, 'y', ARM, HOT, .22, 30, .12)
    for s in (-1, 1): slab(b, Q, f([(s * a, v) for a, v in ((2.06, .18), (2.42, .28), (2.60, -.46), (1.40, -.80), (1.20, -.18), (1.70, -.18))]), 'tray', .15, ARM, SUB, .0); lamp(b, Q.at(3 + s * 1.98, 1 - .28, .10), .075)
    slab(b, Q, f([(-1.10, -.18), (1.10, -.18), (1.30, -.80), (1.05, -.92), (-1.05, -.92), (-1.30, -.80)]), 'step', .12, ARM, SUB, .0)
    for i in (-1, 1): b.put(box(.05, .34, .05, .01), STL, Q.at(3 + i * .55, .46, .16)); piston(b, (F @ (i * .92, -.80, .20, 1))[:3], (F @ (i * .78, -.26, .20, 1))[:3], .045)

# ---------- canopy ----------
CV = {'a': (.50, 4.35, 1.30), 'b': (.72, 5.05, 1.12), 'c': (.42, 5.95, .70), 'd': (.50, 6.62, .16), 'e': (0, 6.86, -.10), 'f': (1.24, 5.15, .60), 'g': (1.32, 4.35, .76), 'h': (.96, 6.18, -.02), 'i': (1.36, 5.45, -.02), 'j': (1.50, 4.35, .0), 'k': (0, 6.52, -.52), 'l': (.56, 6.26, -.54), 'm': (1.10, 5.55, -.56), 'n': (1.22, 4.35, -.62), 'o': (0, 5.55, -.96), 'p': (.72, 5.05, -.96), 'q': (.70, 4.35, -1.0)}
def V_(k): return np.array(CV[k[-1]]) * ((-1, 1, 1) if k[0] == '-' else (1, 1, 1))
PANES = [['a', 'b', 'c', '-c', '-b', '-a'], ['c', 'd', 'e', '-d', '-c'], ['a', 'g', 'f', 'b'], ['b', 'f', 'i', 'h', 'd', 'c'], ['g', 'j', 'i', 'f'], ['d', 'h', 'l', 'k', 'e']]
SHELL = [['h', 'i', 'm', 'l'], ['i', 'j', 'n', 'm'], ['l', 'm', 'p', 'o', 'k'], ['m', 'n', 'q', 'p'], ['o', 'p', 'q', '-q', '-p']]
MAIN = {frozenset(x) for x in ('ab', 'bc', 'cd', 'de', 'gf', 'fi', 'ih', 'hd', 'ji')}
TURN = float(os.environ.get('TURN', 0))
def mosaic(turn=0.0):
    """Forty-two facets, twelve of five sides and thirty of six, wrapped on the nose and cut off at the neck. Returns lists of points."""
    f = (1 + 5 ** .5) / 2; V = [unit(np.array(q, float)) for a in (1, -1) for c in (f, -f) for q in ((0, a, c), (a, c, 0), (c, 0, a))]; n = len(V); e = min(np.linalg.norm(V[0] - v) for v in V[1:]) * 1.01
    T3 = [(i, j, k) for i in range(n) for j in range(i) for k in range(j) if max(np.linalg.norm(V[i] - V[j]), np.linalg.norm(V[j] - V[k]), np.linalg.norm(V[i] - V[k])) < e]; cen, own = [], {}
    for t in T3:
        m = [unit(V[t[i]] + V[t[(i + 1) % 3]]) for i in range(3)]
        for q in ((V[t[0]], m[0], m[2]), (V[t[1]], m[0], m[1]), (V[t[2]], m[1], m[2]), tuple(m)):
            c = unit(sum(q)); cen.append(c)
            for v in q: own.setdefault(tuple(np.round(v, 4)), []).append(len(cen) - 1)
    a = math.radians(turn); X_ = np.array([[1, 0, 0], [0, math.cos(a), -math.sin(a)], [0, math.sin(a), math.cos(a)]]); out = []
    for v, ids in own.items():
        v = np.array(v); h = unit(np.cross(v, (.31, .52, .77))); w = np.cross(v, h); ids = sorted(ids, key=lambda i: math.atan2(cen[i] @ w, cen[i] @ h)); q = [X_ @ cen[i] for i in ids]; r = []
        for i, p_ in enumerate(q):                                # cut at the neck
            o_ = q[i - 1]
            if (o_[1] > 0) != (p_[1] > 0): r.append(o_ + (p_ - o_) * (o_[1] / (o_[1] - p_[1])))
            if p_[1] > 0: r.append(p_)
        if len(r) < 3 or max(p_[1] for p_ in r) < .10: continue
        out.append([np.array([1.46 * np.sign(x) * abs(x) ** .94, 4.36 + 2.50 * y ** 1.04, (1.34 if zz > 0 else 1.0) * np.sign(zz) * abs(zz) ** .92 - .10 * y * y]) for x, y, zz in r])
    return out
def canopy(b, g, inn):
    """Nose lantern: a mosaic of cut panes held by thin bars, closed plates at the chin."""
    o = np.array([0, 5.0, .1]); seen = {}; node = {}; key = lambda v: tuple(np.round(v, 2) + 0.0)
    for r in mosaic(TURN):
        c = np.mean(r, 0); n = sum(np.cross(r[i - 1] - c, r[i] - c) for i in range(len(r))); n = unit(n if n.dot(c - o) > 0 else -n); F = frame(c, X if abs(n[0]) < .9 else Y, n); pl = ccw([tuple((np.linalg.inv(F) @ (*v, 1))[:2]) for v in r]); glass = c[2] > -.42
        if glass: g.put(prism(pl, .018, .004, -.03), GLS, F)
        else: b.put(prism(pl, .05, .004, -.08), SUB, F); b.put(prism(offs(pl, .05), .05, .014, -.03), ARM, F)
        for a, d in zip(r, r[1:] + r[:1]):
            if np.linalg.norm(a - d) > .03: seen.setdefault(frozenset((key(a), key(d))), [a, d, np.zeros(3)])[2] += n; [node.setdefault(key(q), [q, np.zeros(3)])[1].__iadd__(n) for q in (a, d)]
    for a, d, n in seen.values(): n = unit(n); beam(b, a, d, .074, .090, ARM, n, .020, .018)
    for q, n in node.values():
        if q[1] > 4.5: b.put(lathe([(0, -.03), (.058, -.03), (.064, -.02), (.064, .052), (.050, .064), (0, .064)], 6), ARM, frame(q, X if abs(n[0]) < .9 * np.linalg.norm(n) else Y, unit(n)))
    for s in (1, -1):                                             # ribs carried back into the hull
        for l, k, w in (('S', 'a', .17), ('W', 'g', .17), ('R', 'j', .17)):
            m = np.array([s, 1, 1]); A, D = V_(k) * m, pt(l, 3.55) * m; n = unit((A - (0, 4.35, .1)) * (1, 0, 1)); beam(b, A + n * .02, D + n * .05, w, .20, ARM, n, .035, .03); beam(b, A + n * .02, A * .45 + D * .55 + n * .036, .05, .21, SUB, n, .008, .032)
        for (p, q) in (('a', 'g'), ('g', 'j'), ('j', 'n'), ('n', 'q')):
            A, D = (V_(k) * (s, 1, 1) for k in (p, q)); n = unit(((A + D) / 2 - (0, 4.35, .1)) * (1, 0, 1)); beam(b, A, D, .22, .16, ARM, n, .03, .02)
    beam(b, V_('a') * (-1, 1, 1), V_('a'), .22, .16, ARM, U, .03, .02)
    # roof light over the crew room: one long six-sided pane in the neck
    P = spine(4.35, 2.7); W, H = P.w, P.h; c = W / 2; hx = lambda k: [(c + a * k, H * .50 + v * k) for a, v in ((-.26, -.56), (.26, -.56), (.44, 0), (.26, .56), (-.26, .56), (-.44, 0))]
    p, q = ccw([(W * u, H * v) for u, v in ((.02, 0), (.98, 0), (.98, .5), (.98, 1), (.02, 1), (.02, .5))]), ccw(hx(1)); z = lambda a, h: np.column_stack([a, np.full(6, h)]); rg = [z(p, -.05), z(p, .10), z(offs(p, .02), .12), z(offs(q, -.02), .12), z(q, .10), z(q, -.05)]
    b.put(P.warp(G(np.concatenate(rg), [(r * 6 + i, r * 6 + (i + 1) % 6, (r + 1) * 6 + (i + 1) % 6, (r + 1) * 6 + i) for r in range(5) for i in range(6)])), ARM); g.put(P.warp(prism(hx(1.02), .018, .004, .045)), GLS)
    for a, d in zip(q, np.roll(q, -1, 0)): beam(b, P.map(np.array([(*a, .13)]))[0], P.map(np.array([(*d, .13)]))[0], .10, .10, ARM, P.nrm, .024)
    b.put(P.warp(prism([(c - .43, H * .5 - .028), (c + .43, H * .5 - .028), (c + .43, H * .5 + .028), (c - .43, H * .5 + .028)], .09, .012, .06)), ARM)
    # chin fairing: two recessed landing lamps
    for s in (-1, 1):
        K = frame((s * .36, 6.02, -.80), (1, 0, 0), (0, .80, -.60)); b.put(box(.34, .24, .16, .05), ARM, K @ T(0, 0, -.06)); b.put(ring(.075, .105, .06, .115, .008, 28), SUB, K); b.put(disc(.076, .085, .01, 28), LAMP, K)
    # cabin: floor, walls, bulkhead, seats, desk
    fl = -.36; box_ = lambda x, y, z, ch, m, M: inn.put(box(x, y, z, ch), m, M)
    inn.put(prism([(-1.40, 2.92), (1.40, 2.92), (1.30, 4.4), (1.12, 5.4), (.62, 6.25), (-.62, 6.25), (-1.12, 5.4), (-1.30, 4.4)], .06, .01), INT, T(0, 0, fl))
    for i in range(8): box_(1.7 - .10 * max(0, i - 5), .36, .02, .008, INT if i % 3 else SUB, T(0, 3.15 + i * .40, fl + .06))
    box_(2.2, .08, 1.40, .01, INT, T(0, 2.98, fl)); box_(1.3, .08, 1.95, .01, INT, T(0, 2.98, fl)); box_(.74, .10, 1.45, .05, SUB, T(0, 3.02, fl)); box_(.60, .12, 1.30, .05, INT, T(0, 3.02, fl + .04)); box_(.30, .13, .07, .004, SCR, T(0, 3.02, fl + 1.42))
    for s in (-1, 1):
        for i in range(3): box_(.30, .40, .74, .04, INT, T(s * 1.04, 3.35 + i * .46, fl)); box_(.02, .28, .16, .004, SCR, T(s * .885, 3.35 + i * .46, fl + .46))
        for x, y, k in ((.40, 5.00, 1), (.36, 3.70, .92)):          # two seats forward, two under the roof light
            K = T(s * x, y, fl) @ S(k); inn.put(disc(.10, .26, .01, 20), SUB, K); box_(.50, .50, .13, .045, INT, K @ T(0, .02, .26)); box_(.50, .15, .74, .06, INT, K @ T(0, -.24, .34) @ R('x', 12)); box_(.30, .13, .22, .045, SUB, K @ T(0, -.41, 1.06)); box_(.36, .05, .5, .02, SUB, K @ T(0, -.165, .42) @ R('x', 12))
            for u in (-1, 1): box_(.08, .38, .07, .02, SUB, K @ T(u * .28, .04, .46))
        box_(.62, .34, .50, .05, SUB, T(s * .42, 5.72, fl) @ R('z', -s * 14))
    box_(.30, .80, .40, .05, SUB, T(0, 5.30, fl)); inn.put(prism([(.86 * x, 5.93 + dy) for x, dy in ((-1, 0), (1, 0), (.94, .045), (-.94, .045))], .03, .004, fl + .50), SCR)
