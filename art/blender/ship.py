"""The one ship of Tetrapod. ship.py builds it and saves tetrapod_colony_v2.blend: landed, ramp shut.
Moving parts: pods (tilt), arms (swing round their drum), feet (fold), left flank (ramp in two leaves)."""
import bpy, sys, os, time
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
from hull import *; import mats
ARMS = {  # hull end, drum, pod when landed; then pod in flight as angle round the drum, distance, height
    'F': ((1.95, 2.02, .08), (3.12, 2.62, .10), (5.12, 3.05, .24), (31, 2.68, .24)), 'R': ((2.72, -3.92, .02), (3.90, -4.10, .06), (5.98, -4.40, .24), (-27, 2.45, .24))}
CLAW = {'F': (-22, 60, 128, 202), 'R': (-22, 50, 130, 202)}        # landing toes, right side
LO, HI, L1, L2 = -1.44, .12, 1.54, 1.50                            # sill and lintel of the hold, the two leaves of the ramp
SLOPE = 21.5
def pod_at(n, u):
    """Place of a right-hand pod; u: 0 landed, 1 swung out for flight."""
    s, e, p, (a1, d1, z1) = ARMS[n]; a0, d0 = math.degrees(math.atan2(p[1] - e[1], p[0] - e[0])), math.hypot(p[0] - e[0], p[1] - e[1]); a, d = math.radians(a0 + (a1 - a0) * u), d0 + (d1 - d0) * u
    return np.array([e[0] + d * math.cos(a), e[1] + d * math.sin(a), p[2] + (z1 - p[2]) * u])
def arm_mesh(n, u, M, name):
    b = Builder(); arm(b, ARMS[n][0], ARMS[n][1], pod_at(n, u)); o = b.obj(name, M); me = o.data; bpy.data.objects.remove(o); return me
def claw_mesh(u, MP, name):
    b = Builder(); claw(b, 0, u); o = b.obj(name, MP); me = o.data; bpy.data.objects.remove(o); return me
FL = frame((-3.10, -.85, 0), (-.216, -.976, 0), (-.976, .216, 0))   # left flank: x to the stern, y up, z out
def leaf(L, w, first):
    """One leaf of the ramp, lying along x, walked on from above; its underside is the outer door."""
    q = Builder(); q.put(prism(cut_rect(0, -w / 2, L, w / 2, (0, .20, .20, 0) if not first else (0, 0, 0, 0)), .10, .02, -.10), ARM)
    for s in (-1, 1):
        q.put(box(L - .06, .14, .15, .03), SUB, T(L / 2, s * (w / 2 - .07), -.03)); q.put(box(L - .22, .035, .02, .004), STRIP, T(L / 2, s * (w / 2 - .07), .12))
        for x in ((.02,) if first else (.0, L - .02)): q.put(disc(.085, .20, .02, 24), SUB, T(x, s * (w / 2 - .07) - .10, .03) @ R('x', -90))
    for k in range(int((L - .16) / .24) + 1): q.put(box(.07, w - .42, .035, .01), STL, T(.14 + k * .24, 0, 0))
    if first:                                                     # what one sees when it is shut: a plated door with one lit slot
        P = Patch((.0, w / 2, -.10), (L, w / 2, -.10), (L, -w / 2, -.10), (.0, -w / 2, -.10)); f = lambda a: [(u * P.w, v * P.h) for u, v in a]
        slab(q, P, f([(.03, .02), (.97, .02), (.97, .30), (.86, .335), (.03, .335)]), 'step', .06, ARM); slab(q, P, f([(.03, .345), (.86, .345), (.86, .655), (.03, .655)]), 'tray', .06, ARM, SUB); slab(q, P, f([(.03, .665), (.86, .665), (.97, .70), (.97, .98), (.03, .98)]), 'step', .06, ARM)
        machine(q, P, P.w * .22, P.h * .40, P.w * .68, P.h * .60, .02, 5, .05); q.put(box(.045, .40, .02, .004), STRIP, P.at(P.w * .92, P.h * .5, .03))
    return q
def flank(q, open_):
    """Left cargo module, flush with the flank: a thick frame, a lit hold behind it (or a shut door), a plated floor under it."""
    F = lambda *a: FL @ T(*a); lo, hi = LO, HI; out = cut_rect(-1.90, lo - .22, 1.90, hi + .24, (.30,) * 4); inn = cut_rect(-1.50, lo, 1.50, hi, (.18, .18, .22, .22)); a, i = ccw(out), ccw(inn); z = lambda p, t: np.column_stack([p, np.full(len(p), t)])
    R_ = [z(a, -.75), z(a, .06), z(offs(a, .05), .11), z(offs(i, -.05), .11), z(i, .06), z(i, -.9)]; n = len(a); q.put(G(np.concatenate(R_), [(r * n + j, r * n + (j + 1) % n, (r + 1) * n + (j + 1) % n, (r + 1) * n + j) for r in range(5) for j in range(n)]), ARM, FL)
    for j in range(n):                                            # plates and light round the frame
        p, t = (a[j] + i[j]) / 2, (a[(j + 1) % n] + i[(j + 1) % n]) / 2; L = np.linalg.norm(t - p); K = F(*((p + t) / 2), .10) @ R('z', math.degrees(math.atan2(*(t - p)[::-1]))); q.put(box(L * .62, .15, .06, .015), SUB, K)
        if L > 1.0: q.put(box(L * .5, .035, .03, .006), STRIP, K @ T(0, 0, .05))
    # belly of the module: flat floor to the keel, one wedge in front and one behind
    mxl = lambda p: np.asarray(p) * (-1, 1, 1); w = lambda x, y, z_: (FL @ (x, y, z_, 1))[:3]; bo, y0, y1 = lo - .20, -2.7, 1.0
    A, B_ = w(-1.88, bo, .0), w(1.88, bo, .0); C_, D_ = mxl(pt('K', y0)) - (0, 0, .03), mxl(pt('K', y1)) - (0, 0, .03); P = Patch(A, B_, C_, D_); W, H = P.w, P.h
    if P.nrm[2] > 0: P = Patch(B_, A, D_, C_)
    skin(q, P); slab(q, P, fr(P, [(0, 0), (1, 0), (1, .46), (.62, .46), (.50, .36), (0, .36)]), 'calm', .09, riv=.06); slab(q, P, fr(P, [(0, .36), (.50, .36), (.62, .46), (1, .46), (1, 1), (0, 1)]), 'step', .11); slab(q, P, fr(P, [(.10, .08), (.40, .08), (.40, .28), (.10, .28)]), 'tray', .04, ARM, SUB, 0, .09)
    E1, E2 = w(-1.88, -.80, .0), w(1.88, -.80, .0)
    for top, foot, yy in ((E1, (A, D_), 1.95), (E2, (B_, C_), -3.35)):
        c, k = mxl(pt('C', yy)) + (0, 0, -.12), mxl(pt('K', yy)) + (0, 0, -.12); m = np.array([-1.5, (yy + foot[0][1]) / 2, -.9])
        for q4 in ((foot[0], foot[1], k, c), (top, foot[0], c, c * .7 + top * .3)):
            Q = Patch(*q4); Q = Q if Q.nrm.dot(np.mean(q4, 0) - m) > 0 else Patch(*[q4[i_] for i_ in (1, 0, 3, 2)]); skin(q, Q, 0, .06); slab(q, Q, full(Q), 'calm', .06, ARM)
    if not open_: q.merge(leaf(L1, 2.90, True), HINGE @ R('y', -90)); return
    W, Hh, D = 3.0, hi - lo, 2.4
    for y_, m in ((lo, INT), (hi, SUB)): q.put(box(W, .06, D, .01), m, F(0, y_, -D))
    for s in (-1, 1): q.put(box(.06, Hh, D, .01), INT, F(s * W / 2, (lo + hi) / 2, -D))
    q.put(box(W, Hh, .06, .01), INT, F(0, (lo + hi) / 2, -D))
    for k in range(5):
        for s in (-1, 1): q.put(box(.10, Hh, .10, .02), SUB, F(s * (W / 2 - .06), (lo + hi) / 2, -.35 - k * .5))
        q.put(box(W, .09, .10, .02), SUB, F(0, hi - .07, -.35 - k * .5)); q.put(box(W * .55, .03, .05, .006), SCR, F(0, hi - .13, -.35 - k * .5))
    for k in range(4): q.put(box(.50, .34 + .1 * (k % 2), .5, .04), (SUB, ARM)[k % 2], F(-W / 2 + .45 + k * .72, lo + .22, -D + .1)); q.put(box(.18, .03, .02, .004), STRIP, F(-W / 2 + .45 + k * .72, lo + .30, -D + .61))
_h = (FL @ (0, LO, 0, 1))[:3]; HINGE = np.eye(4); HINGE[:3, 0] = FL[:3, 2]; HINGE[:3, 2] = (0, 0, 1); HINGE[:3, 1] = np.cross((0, 0, 1), FL[:3, 2]); HINGE[:3, 3] = _h
def ramp_turn(u):
    """Angles of the two leaves. u: 0 shut, 1 on the ground. The outer leaf folds first when it closes."""
    s = lambda a, b: (lambda t: t * t * (3 - 2 * t))(min(1, max(0, (u - a) / (b - a)))); return -90 + (90 + SLOPE) * s(0, .55), -180 * (1 - s(.40, 1))
def build():
    t0 = time.time(); bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; M = mats.make(); MP = mats.make(True); from mathutils import Matrix
    h = Builder(); r = Builder(); half(r); h.merge(r); h.merge(r, S(-1, 1, 1)); deck(h); g = Builder(); inn = Builder(); canopy(h, g, inn); flank(h, True); d = Builder(); flank(d, False); h.merge(d, S(-1, 1, 1))
    def root(name, par=None): o = bpy.data.objects.new(name, None); sc.collection.objects.link(o); o.parent = par; return o
    def inst(name, me, par): o = bpy.data.objects.new(name, me); sc.collection.objects.link(o); o.parent = par; return o
    ship = root('ship')
    for b, n in ((h, 'hull'), (g, 'panes'), (inn, 'cabin')): b.obj(n, M).parent = ship
    a, b_ = ramp_turn(0); r0 = root('ramp_hinge', ship); r0.matrix_local = Matrix(HINGE); r1 = root('ramp_1', r0); r1.rotation_euler.y = math.radians(a); leaf(L1, 2.90, True).obj('ramp_leaf_1', M).parent = r1; r2 = root('ramp_2', r1); r2.location = (L1, 0, .16); r2.rotation_euler.y = math.radians(b_); o = leaf(L2, 2.90, False).obj('ramp_leaf_2', M); o.parent = r2; o.location.z = -.16
    pb = Builder(); pod(pb); po = pb.obj('pod', MP); me = po.data; bpy.data.objects.remove(po); cl = [claw_mesh(u, MP, 'claw_' + n) for u, n in ((0, 'folded'), (1, 'landed'))]; am = {n: [arm_mesh(n, u, M, f'arm_{n}_{k}') for u, k in ((0, 'landed'), (1, 'flight'))] for n in ARMS}
    for q in (*cl, *[x for v in am.values() for x in v]): q.use_fake_user = True
    for n in ARMS:
        for sx in (1, -1):
            tag = n + ('R' if sx > 0 else 'L'); e = np.array(ARMS[n][1]); p = pod_at(n, 0); E = root('pod_' + tag, ship); E.location = p * (sx, 1, 1); E.rotation_euler.z = math.atan2(e[1] - p[1], (e[0] - p[0]) * sx)
            c = inst('arm_pod_' + tag, am[n][0], ship); c.scale.x = sx; T_ = root('pod_' + tag + '_tilt', E); T_['side'] = sx; T_.scale = (PK,) * 3; inst('barrel_' + tag, me, T_)
            for i, az in enumerate(CLAW[n]): c = inst(f'claw_{i}_{tag}', cl[1], T_); c.rotation_euler.z = math.radians(az if sx > 0 else 180 - az) - E.rotation_euler.z
    print('RENDER ship', {m.name: len(m.polygons) for m in bpy.data.meshes}, 'TIME', round(time.time() - t0, 1)); bpy.ops.wm.save_as_mainfile(filepath=HERE + '/tetrapod_colony_v2.blend', compress=True)
if __name__ == '__main__': build()
