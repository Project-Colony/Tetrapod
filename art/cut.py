"""Cuts the renders of layers.py into the pictures of crates/tetrapod-scene and writes its places.json.

    python3 cut.py RENDERS ASSETS [soir] [aube] [shared]

RENDERS is the out/ folder of layers.py, ASSETS the assets/ folder of the crate. The evening light goes to assets/soir, the
morning (aube in the scripts) to assets/matin, the jets and the dust to assets/. Every picture is WebP at quality 90; a picture
with transparency keeps two transparent pixels round what it shows, so that it never bleeds at its edge when it is scaled.
It also puts the layers of the home back together and prints how far they are from the whole render.
"""
import sys, os, json
import numpy as np
from PIL import Image, ImageFilter

RENDERS, ASSETS = sys.argv[1], sys.argv[2]
WHAT = sys.argv[3:] or ['soir', 'aube', 'shared']
DIRS = {'soir': 'soir', 'aube': 'matin'}
STILL = 1900                                                       # pixels across a still
QUALITY = 90
PAD = 2


def load(path):
    return np.asarray(Image.open(path).convert('RGBA'), np.float32) / 255


def info(path):
    return json.load(open(path))


def save(a, path, alpha=True):
    if alpha: a = a * (a[..., 3:4] > .5 / 255)                    # nothing under what is fully transparent: smaller files
    a = np.clip(np.round(a * 255), 0, 255).astype(np.uint8)
    im = Image.fromarray(a if alpha else a[..., :3], 'RGBA' if alpha else 'RGB')
    im.save(path, 'WEBP', quality=QUALITY, method=6, alpha_quality=100)
    return os.path.getsize(path)


def decoded(path):
    return np.asarray(Image.open(path).convert('RGBA'), np.float32) / 255


def resize(a, w, h):
    """Straight alpha in, straight alpha out; the colours are scaled with their coverage."""
    p = a.copy(); p[..., :3] *= p[..., 3:4]
    ch = [np.asarray(Image.fromarray(p[..., i]).resize((w, h), Image.LANCZOS)) for i in range(4)]
    p = np.clip(np.stack(ch, 2), 0, 1); al = p[..., 3:4]
    p[..., :3] = np.where(al > 1e-4, p[..., :3] / np.maximum(al, 1e-4), 0); return np.clip(p, 0, 1)


def crop(a, region=(0, 0, 1, 1), thr=1.5 / 255):
    """What shows of a transparent layer, with PAD transparent pixels round it. region: the part of the frame this layer covers.
    Returns the picture and its place on the frame (0..1, left, top, right, bottom)."""
    h, w = a.shape[:2]; ys, xs = np.nonzero(a[..., 3] > thr)
    if len(xs) == 0: raise SystemExit('empty layer')
    x0, x1, y0, y1 = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1
    out = np.zeros((y1 - y0 + 2 * PAD, x1 - x0 + 2 * PAD, 4), np.float32); out[PAD:-PAD, PAD:-PAD] = a[y0:y1, x0:x1]
    bx0, by0, bx1, by1 = region; fx = lambda x: bx0 + x / w * (bx1 - bx0); fy = lambda y: by0 + y / h * (by1 - by0)
    return out, [fx(x0 - PAD), fy(y0 - PAD), fx(x1 + PAD), fy(y1 + PAD)]


def solid(a, region):
    """The box of what is opaque in a layer (its glow left out), on the frame."""
    h, w = a.shape[:2]; ys, xs = np.nonzero(a[..., 3] > .5); bx0, by0, bx1, by1 = region
    return [bx0 + xs.min() / w * (bx1 - bx0), by0 + ys.min() / h * (by1 - by0), bx0 + (xs.max() + 1) / w * (bx1 - bx0), by0 + (ys.max() + 1) / h * (by1 - by0)]


def solve(top, under, full, where, least=.02):
    """The colour of a layer that gives `full` back once laid over `under`, where it covers at least `least`."""
    al = top[..., 3:4]; ok = al[..., 0] > least
    if where is not None: ok &= where
    rgb = np.where(ok[..., None], (full[..., :3] - under[..., :3] * (1 - al)) / np.maximum(al, least), top[..., :3])
    out = top.copy(); out[..., :3] = np.clip(rgb, 0, 1); return out


def soft(a, r=2):
    """Haze with its colour smoothed, its coverage kept: the solved colours carry the noise of two renders."""
    k = np.exp(-.5 * (np.arange(-3 * r, 3 * r + 1) / r) ** 2); k /= k.sum()
    def blur(x):
        for ax in (0, 1): x = np.apply_along_axis(lambda v: np.convolve(v, k, mode='same'), ax, x)
        return x
    p = a[..., :3] * a[..., 3:4]; q = np.stack([blur(p[..., i]) for i in range(3)], 2); w = blur(a[..., 3])[..., None]
    out = a.copy(); out[..., :3] = np.where(w > 1e-4, q / np.maximum(w, 1e-4), a[..., :3]); return np.clip(out, 0, 1)


def half(a):
    h, w = a.shape[:2]; return resize(a, max(1, w // 2), max(1, h // 2))


def tile(a, axes):
    """The same picture, made to repeat: each edge meets the middle of the picture, through a soft blend."""
    for ax in axes:
        n = a.shape[ax]; r = np.roll(a, n // 2, ax); t = (np.arange(n) + .5) / n; wgt = np.sin(np.pi * t) ** 2
        shape = [1] * a.ndim; shape[ax] = n; wgt = wgt.reshape(shape)
        if a.shape[-1] == 4:                                       # blend with coverage
            pa, pr = a.copy(), r.copy(); pa[..., :3] *= pa[..., 3:4]; pr[..., :3] *= pr[..., 3:4]; m = pa * wgt + pr * (1 - wgt)
            al = m[..., 3:4]; m[..., :3] = np.where(al > 1e-4, m[..., :3] / np.maximum(al, 1e-4), 0); a = m
        else: a = a * wgt + r * (1 - wgt)
    return a


def over(dst, src, rect):
    """src (straight alpha) laid over dst at rect (fractions of dst)."""
    H, W = dst.shape[:2]; x0, y0, x1, y1 = [round(v * s) for v, s in zip(rect, (W, H, W, H))]; s = resize(src, x1 - x0, y1 - y0)
    cx0, cy0, cx1, cy1 = max(0, x0), max(0, y0), min(W, x1), min(H, y1); s = s[cy0 - y0:cy1 - y0, cx0 - x0:cx1 - x0]; d = dst[cy0:cy1, cx0:cx1]
    d[..., :3] = s[..., :3] * s[..., 3:4] + d[..., :3] * (1 - s[..., 3:4])


PLACES = os.path.join(ASSETS, 'places.json')
places = json.load(open(PLACES)) if os.path.exists(PLACES) else {}
places.update(design=[1100, 720], room=[0, 100, 1100, 420])
SCENES = places.setdefault('scenes', {})
POINTS = ('nose', 'canopy', 'centre', 'stern', 'door', 'FL', 'FR', 'RL', 'RR', 'FL_jet', 'FR_jet', 'RL_jet', 'RR_jet', 'drop_c', 'light', 'light2', 'nose2', 'centre2', 'RL2', 'RR2')
report = []


def scene(key, j, size, light):
    """The entry of a scene in places.json, from the .json of its render. Only the evening fills it: both lights share the cameras."""
    s = SCENES.setdefault(key, {})
    if light != 'soir' and s: return s
    s.update(size=list(size), anchors={k: j[k] for k in POINTS if isinstance(j.get(k), list)}, boxes={}, layers={}, quads={}, numbers={})
    if j.get('horizon') is not None: s['numbers']['horizon'] = j['horizon']
    s['numbers']['metres_per_width'] = j['units_per_width']
    if j.get('drop'): s['boxes']['drop'] = j['drop']
    for i, b in enumerate(j.get('crates', [])): s['boxes'][f'crate-{i + 1}'] = b
    s['boxes']['ship'] = j.get('ship_box') or j['box_ship']
    for n, q in (j.get('prints') or {}).items(): s['quads'][n] = q
    return s


def put(s, light, name, rect):
    if light == 'soir': s['layers'][name] = [round(v, 6) for v in rect]


def still(src, dst):
    a = load(src); h, w = a.shape[:2]; return save(resize(a, STILL, round(STILL * h / w)), dst, alpha=False)


def landed(light, key, out, ship_name='ship'):
    """A scene seen from the ground: ground, the ground without the ship, lamps, ship, steam and its still."""
    D = os.path.join(ASSETS, DIRS[light]); R = os.path.join(RENDERS, light); j = info(f'{R}/{out}.json'); full = load(f'{R}/{out}.png'); H, W = full.shape[:2]
    s = scene(key, j, (W, H), light); n = 0
    n += still(f'{R}/{out}.png', f'{D}/still-{key}.webp')
    empty = load(f'{R}/{out}.empty.png'); ground = load(f'{R}/{out}.ground.png'); n += save(ground, f'{D}/{key}-ground.webp', alpha=False); put(s, light, f'{key}-ground', (0, 0, 1, 1))
    # the ground where the ship stands, without its shadow, its reflection and its light: shown as it leaves
    d = Image.fromarray(np.uint8(np.clip(np.abs(ground[..., :3] - empty[..., :3]).max(2) * 255, 0, 255))).filter(ImageFilter.GaussianBlur(2))
    m = Image.fromarray(np.uint8(np.asarray(d) > 4) * 255).filter(ImageFilter.MaxFilter(9)).filter(ImageFilter.GaussianBlur(4)); clear = empty.copy(); clear[..., 3] = np.asarray(m, np.float32) / 255
    clear, cr = crop(clear); clear = half(half(clear)); n += save(clear, f'{D}/{key}-clear.webp'); put(s, light, f'{key}-clear', cr)
    # Each layer is developed on its own, so its colours miss the glow and the haze the whole render has. Lamps and steam
    # mixed after the development come out too dark. Each takes instead the colour that gives the whole render back over what
    # it covers; the ship keeps its own where steam lies in front of it.
    lam = load(f'{R}/{out}.lamps.png'); raw = load(f'{R}/{out}.ship.png'); steam = load(f'{R}/{out}.steam.png')
    bx0, by0, bx1, by1 = [round(v * q) for v, q in zip(j['box_ship'], (W, H, W, H))]; ship_full = np.zeros_like(full); ship_full[by0:by1, bx0:bx1] = resize(raw, bx1 - bx0, by1 - by0)
    lam = solve(lam, ground, full, (ship_full[..., 3] < .01) & (steam[..., 3] < .01))
    under = ground.copy(); over(under, lam, (0, 0, 1, 1)); ship_full = solve(ship_full, under, full, steam[..., 3] < .01)
    over(under, ship_full, (0, 0, 1, 1)); steam = solve(steam, under, full, None, .15)
    lamps, lr = crop(lam); lamps = half(lamps); n += save(lamps, f'{D}/{key}-lamps.webp'); put(s, light, f'{key}-lamps', lr)
    ship, sr = crop(ship_full); n += save(ship, f'{D}/{key}-{ship_name}.webp'); put(s, light, f'{key}-{ship_name}', sr)
    if light == 'soir': s['boxes']['ship'] = solid(raw, j['box_ship'])
    steam, tr = crop(steam); steam = half(soft(steam)); n += save(steam, f'{D}/{key}-steam.webp'); put(s, light, f'{key}-steam', tr)
    # the layers put back together, from the files as they are shipped
    comp = decoded(f'{D}/{key}-ground.webp').copy()
    for name, rect in ((f'{key}-lamps', lr), (f'{key}-{ship_name}', sr), (f'{key}-steam', tr)): over(comp, decoded(f'{D}/{name}.webp'), rect)
    d = np.abs(comp[..., :3] - full[..., :3]) * 255; report.append(f'{light} {key}: layers put back together differ from the whole render by {d.mean():.2f} levels on average, {(d.max(2) > 16).mean() * 100:.1f} % of pixels by more than 16')
    Image.fromarray(np.uint8(np.clip(comp * 255, 0, 255))).save(os.path.join(RENDERS, f'{light}-{key}-comp.png'))
    return s, n


def one(light, s, src, region, name, shrink=False, top=None):
    D = os.path.join(ASSETS, DIRS[light]); a, r = crop(load(src), region)
    if shrink: a = half(a)
    if top and a.shape[1] > top: a = resize(a, top, round(top * a.shape[0] / a.shape[1]))
    put(s, light, name, r); return save(a, f'{D}/{name}.webp')


total = 0
for light in [w for w in WHAT if w in DIRS]:
    D = os.path.join(ASSETS, DIRS[light]); os.makedirs(D, exist_ok=True); R = os.path.join(RENDERS, light)
    s, n = landed(light, 'home', 'home'); total += n
    s, n = landed(light, 'ramp', 'ramp'); total += n
    for name, src in (('ramp-closed', 'ramp-closed'), ('ramp-fire', 'ramp-fire')): total += one(light, s, f'{R}/{src}.ship.png', info(f'{R}/{src}.json')['box_ship'], name)
    jp = info(f'{R}/ramp-prints.json')
    if light == 'soir': s['quads'] = jp['prints']
    total += one(light, s, f'{R}/ramp-prints.prints.png', (0, 0, 1, 1), 'ramp-prints')
    j = info(f'{R}/waiting.json'); w = scene('waiting', {**j, 'crates': info(f'{R}/waiting-crates.json').get('crates', [])}, Image.open(f'{R}/waiting.png').size, light)
    total += still(f'{R}/waiting.png', f'{D}/still-waiting.webp'); put(w, light, 'still-waiting', (0, 0, 1, 1))
    base = load(f'{R}/waiting.png'); boxes = info(f'{R}/waiting-crates.json')['crates']
    for i in (0, 1):
        a = load(f'{R}/waiting-crates.crate{i}.png'); H, W = a.shape[:2]; d = Image.fromarray(np.uint8(np.clip(np.abs(a[..., :3] - base[..., :3]).max(2) * 255, 0, 255))).filter(ImageFilter.GaussianBlur(2))
        m = Image.fromarray(np.uint8(np.asarray(d) > 4) * 255).filter(ImageFilter.MaxFilter(13)).filter(ImageFilter.GaussianBlur(4))
        # only round the crate: its shadow, its gauge's light and its reflection below it; elsewhere the two renders differ by noise
        x0, y0, x1, y1 = boxes[i]; bw, bh = x1 - x0, y1 - y0; near = np.zeros((H, W), np.uint8)
        near[max(0, round((y0 - .3 * bh) * H)):min(H, round((y1 + .9 * bh) * H)), max(0, round((x0 - .35 * bw) * W)):min(W, round((x1 + .35 * bw) * W))] = 255
        near = np.asarray(Image.fromarray(near).filter(ImageFilter.GaussianBlur(24)), np.float32) / 255; a[..., 3] = np.asarray(m, np.float32) / 255 * near
        c, r = crop(a); put(w, light, f'waiting-crate-{i + 1}', r); total += save(c, f'{D}/waiting-crate-{i + 1}.webp')
    s, n = landed(light, 'landing', 'landing', 'ship-fire'); total += n
    total += one(light, s, f'{R}/landing-nofire.ship.png', info(f'{R}/landing-nofire.json')['box_ship'], 'landing-ship')
    j = info(f'{R}/flight.json'); f = scene('flight', j, Image.open(f'{R}/flight.png').size, light); total += still(f'{R}/flight.png', f'{D}/still-flight.webp')
    j0 = info(f'{R}/flight0.json')
    if light == 'soir':
        f['anchors'].update({'ship0.' + k: j0[k] for k in POINTS if isinstance(j0.get(k), list)})
    total += one(light, f, f'{R}/flight0.ship.png', j0['box_ship'], 'flight-ship')
    g, e = load(f'{R}/flight0.ground.png'), load(f'{R}/flight0.empty.png'); sh = np.clip((g[..., :3].mean(2) * 255 + .5) / (e[..., :3].mean(2) * 255 + .5), 0, 1); ys, xs = np.nonzero(sh < 1 - 3 / 255); H, W = sh.shape
    x0, x1, y0, y1 = max(0, xs.min() - PAD), min(W, xs.max() + 1 + PAD), max(0, ys.min() - PAD), min(H, ys.max() + 1 + PAD); m = sh[y0:y1, x0:x1]; k = min(1.0, 512 / m.shape[1])
    m = np.asarray(Image.fromarray(np.uint8(np.round(m * 255))).resize((round(m.shape[1] * k), round(m.shape[0] * k)), Image.LANCZOS)); Image.fromarray(m).convert('RGB').save(f'{D}/flight-shadow.webp', 'WEBP', quality=QUALITY, method=6); total += os.path.getsize(f'{D}/flight-shadow.webp'); put(f, light, 'flight-shadow', (x0 / W, y0 / H, x1 / W, y1 / H))
    jf = info(f'{R}/flat.json'); gr = jf['ground']
    if light == 'soir': f['numbers'].update(tile_metres=60.0, creek_metres=60.0)
    flat = load(f'{R}/flat.flat.png'); total += save(tile(flat[..., :3], (0, 1)), f'{D}/flight-ground.webp', alpha=False); put(f, light, 'flight-ground', (0, 0, 1, 1))
    c, b = load(f'{R}/flat.creek.png'), load(f'{R}/flat.bank.png'); al = np.clip((np.asarray(Image.fromarray(np.uint8(np.clip(np.abs(c[..., :3] - b[..., :3]).max(2) * 255, 0, 255))).filter(ImageFilter.GaussianBlur(1)), np.float32)[..., None] - 4) / 16, 0, 1); cr = tile(np.concatenate([c[..., :3], al], 2), (1,))
    ys = np.nonzero(cr[..., 3].max(1) > 1.5 / 255)[0]; y0, y1 = max(0, ys.min() - PAD), min(cr.shape[0], ys.max() + 1 + PAD); total += save(cr[y0:y1], f'{D}/flight-creek.webp'); put(f, light, 'flight-creek', (0, y0 / cr.shape[0], 1, y1 / cr.shape[0]))
    j = info(f'{R}/arrival.json'); a = scene('arrival', j, Image.open(f'{R}/arrival.png').size, light); total += still(f'{R}/arrival.png', f'{D}/still-arrival.webp')
    total += one(light, a, f'{R}/arrival.terrace.png', (0, 0, 1, 1), 'flight-terrace', top=1100)
    for key, sc in SCENES.items():
        if key in ('home', 'ramp', 'landing', 'waiting', 'flight', 'arrival'): put(sc, light, f'still-{key}', (0, 0, 1, 1))
if 'shared' in WHAT:
    R = os.path.join(RENDERS, 'shared'); sh = places.setdefault('shared', {})
    for name, width in (('jet', 256), ('jet-above', 256)):
        a = load(f'{R}/{name}.png'); total += save(resize(a, width, round(width * a.shape[0] / a.shape[1])), f'{ASSETS}/{name}.webp', alpha=False)
    for name in ('dust-near', 'dust-far'):
        a = load(f'{R}/{name}.dust.png'); ys = np.nonzero(a[..., 3].max(1) > 1.5 / 255)[0]; a = tile(a[max(0, ys.min() - PAD):ys.max() + 1 + PAD], (1,))
        total += save(resize(a, 1024, round(1024 * a.shape[0] / a.shape[1])), f'{ASSETS}/{name}.webp')
json.dump(places, open(PLACES, 'w'), indent=1)
print('\n'.join(report)); print('written', round(total / 1e6, 2), 'MB this run')
