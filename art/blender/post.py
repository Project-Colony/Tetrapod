"""Bloom, AgX view and transparent PNG. Light without matter (jets, halos) gets its alpha from its own brightness."""
import bpy, numpy as np
def load(path):
    i = bpy.data.images.load(path); i.colorspace_settings.name = 'Non-Color'; w, h = i.size; a = np.empty(w * h * 4, np.float32); i.pixels.foreach_get(a); bpy.data.images.remove(i); return a.reshape(h, w, 4)
def down(a): 
    h, w = a.shape[0] // 2 * 2, a.shape[1] // 2 * 2; a = a[:h, :w]; return (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4
def up(a, h, w):
    y = np.clip((np.arange(h) + .5) * a.shape[0] / h - .5, 0, a.shape[0] - 1); x = np.clip((np.arange(w) + .5) * a.shape[1] / w - .5, 0, a.shape[1] - 1)
    y0, x0 = y.astype(int), x.astype(int); y1, x1 = np.minimum(y0 + 1, a.shape[0] - 1), np.minimum(x0 + 1, a.shape[1] - 1); fy, fx = (y - y0)[:, None, None], (x - x0)[None, :, None]
    return (a[y0][:, x0] * (1 - fx) + a[y0][:, x1] * fx) * (1 - fy) + (a[y1][:, x0] * (1 - fx) + a[y1][:, x1] * fx) * fy
def blur(a):
    k = np.array([1, 4, 6, 4, 1], np.float32) / 16
    for ax in (0, 1):
        p = np.pad(a, [(2, 2) if i == ax else (0, 0) for i in range(3)], mode='constant'); a = sum(k[i] * np.take(p, range(i, i + a.shape[ax]), axis=ax) for i in range(5))
    return a
def bloom(c, W, thr=1.2, amount=.10):
    l = c.max(2, keepdims=True); b = c * np.clip((l - thr) / np.maximum(l, 1e-6), 0, 1); b = np.minimum(b, 60); h, w = c.shape[:2]; o = np.zeros_like(c); n = max(4, int(np.log2(W)) - 3); t = 0
    for i in range(n):
        if min(b.shape[:2]) < 8: break
        b = blur(down(b) if i else b); g = .62 ** i * 1.0; o += up(blur(b), h, w) * g; t += g
    return o / t * amount * 6
def view_transform(c, expo, look):
    """Scene-linear RGB to display through Blender's own AgX."""
    s = bpy.context.scene; h, w = c.shape[:2]; i = bpy.data.images.new('t', w, h, alpha=False, float_buffer=True); i.colorspace_settings.name = 'Linear Rec.709'
    i.pixels.foreach_set(np.concatenate([np.maximum(c, 0), np.ones((h, w, 1), np.float32)], 2).astype(np.float32).ravel()); v = s.view_settings; v.view_transform = 'AgX'; v.look = look; v.exposure = expo
    f = s.render.image_settings; f.file_format = 'PNG'; f.color_mode = 'RGB'; f.color_depth = '16'; p = bpy.app.tempdir + 'view.png'; i.save_render(p, scene=s); bpy.data.images.remove(i); return load(p)[..., :3]
def layer(exr, V, W):
    """Ship, jets and halos as straight display colour with alpha."""
    a = load(exr); c, al = a[..., :3], np.clip(a[..., 3:4], 0, 1); e, look = V.get('expo', 0), V.get('look', 'AgX - Medium High Contrast'); B = bloom(c, W, amount=V.get('bloom', .07)) * np.array([1.0, .82, 1.0], np.float32); h, w = al.shape[:2]
    if V.get('solid'): rgb = view_transform(c + B, e, look); g = rgb @ np.array([.2126, .7152, .0722], np.float32); return np.concatenate([np.clip(g[..., None] + (rgb - g[..., None]) * V.get('sat', 1), 0, 1), np.ones_like(al)], 2)
    G = np.where(al < .04, c, 0); G = np.maximum(G, np.where(al < .999, up(down(down(G)), h, w), 0)) + B                      # light standing before nothing
    surf = view_transform(np.where(al > .004, c / np.maximum(al, .004), 0) + B, e, look); air = view_transform(np.where(al > .004, G, c + B), e, look); disp = surf * al + air * (1 - al)
    k = np.clip((disp.max(2, keepdims=True) - .012) / .02, 0, 1); disp = disp * np.maximum(al, k); na = np.maximum(al, disp.max(2, keepdims=True)); return np.concatenate([np.where(na > 0, disp / np.maximum(na, 1e-4), 0), na], 2)
def cloud(exr, V):
    """Smoke keeps its own coverage as alpha and its own colour, whatever the ground behind it."""
    a = load(exr); al = np.clip(a[..., 3:4], 0, 1); f = blur(blur(al)); al = al + (f - al) * np.clip(1.5 - np.abs(f - al) / .14, 0, 1); s_ = blur(a); c = s_[..., :3] / np.maximum(s_[..., 3:4], .004); return np.concatenate([view_transform(np.where(s_[..., 3:4] > .004, c, 0), V.get('expo', 0), 'AgX - Base Contrast'), al], 2)
def over(t, b):
    a = t[..., 3:4] + b[..., 3:4] * (1 - t[..., 3:4]); return np.concatenate([(t[..., :3] * t[..., 3:4] + b[..., :3] * b[..., 3:4] * (1 - t[..., 3:4])) / np.maximum(a, 1e-4), a], 2)
def develop(exr, png, V, W, smoke=None):
    out = layer(exr, V, W); h, w = out.shape[:2]
    if smoke: out = over(cloud(smoke, V), out)
    if not V.get('solid'):                                        # nothing is cut by the frame
        y, x = (np.arange(h) + .5) / h, (np.arange(w) + .5) / w; q = lambda t, k: np.clip(t / k, 0, 1) ** 2 * (3 - 2 * np.clip(t / k, 0, 1)); sx = .045 if smoke else .015
        out[..., 3] *= (q(y, .03) * q(1 - y, .012))[:, None] * (q(x, sx) * q(1 - x, sx))[None, :]
    i = bpy.data.images.new('o', w, h, alpha=True); i.colorspace_settings.name = 'sRGB'; i.alpha_mode = 'STRAIGHT'; i.pixels.foreach_set(np.clip(out, 0, 1).astype(np.float32).ravel()); i.filepath_raw = png; i.file_format = 'PNG'; i.save(); print('SAVED', png)

def grade(rgb, sat): g = rgb @ np.array([.2126, .7152, .0722], np.float32); return g[..., None] + (rgb - g[..., None]) * sat
def wisps(a, al, tone, h, w):
    """Cloud alone: its own coverage; thin parts take the colour of the cloud near them, so that no dark rim is left."""
    f = blur(blur(al)); q = blur(a); g = a
    for _ in range(5): g = blur(down(g))
    g = up(blur(g), h, w); r = lambda v: v[..., :3] / np.maximum(v[..., 3:4], .004); t = np.clip((f - .40) / .58, 0, 1); return np.concatenate([tone(np.maximum(r(g), r(q)) * (1 - t) + r(q) * t), f * np.clip(g[..., 3:4] / .02, 0, 1)], 2)
def finish(exr, png, P, k, W, layer):
    """Picture as shown. k: 0 seen from the ground, 1 from above; the two developments of film are mixed between."""
    looks = [(1 - k, 'AgX - Medium High Contrast', 0), (k, 'AgX - Punchy', 1)]; a = load(exr); a[..., :3] = np.nan_to_num(a[..., :3]); c, al = a[..., :3], np.clip(a[..., 3:4], 0, 1); tone = lambda x: sum(w * grade(view_transform(x, P['expo'][i], n), P['sat'][i]) for w, n, i in looks if w > 0); am = P['bloom'][0] * (1 - k) + P['bloom'][1] * k; h, w_ = al.shape[:2]
    if layer in ('full', 'ground', 'empty'): out = np.concatenate([tone(c + bloom(c, W, amount=am) * np.array([1.0, .82, 1.0], np.float32)), np.ones_like(al)], 2)
    elif layer in ('ship', 'prints', 'steam'):                    # matter with the glow of its own lights, as the whole picture has it
        n = np.maximum(al, .004); B = bloom(c, W, amount=am) * np.array([1.0, .82, 1.0], np.float32); out = np.concatenate([tone(np.where(al > .004, c / n + B, 0)), al], 2)
    elif layer == 'wisps': out = wisps(a, al, tone, h, w_)
    else:                                                          # light without matter: its own brightness is its alpha
        d = tone(c + bloom(c, W, amount=am)) - tone(np.zeros_like(c[:1, :1])); d = np.maximum(d, 0); na = np.clip(np.maximum(d.max(2, keepdims=True), al * (layer == 'lamps')), 0, 1); out = np.concatenate([d / np.maximum(na, 1e-4), na], 2)
    out[..., :3] += (np.random.RandomState(1).rand(h, w_, 1) - .5) / 255; i = bpy.data.images.new('o', w_, h, alpha=True); i.colorspace_settings.name = 'sRGB'; i.alpha_mode = 'STRAIGHT'; i.pixels.foreach_set(np.clip(out, 0, 1).astype(np.float32).ravel()); i.filepath_raw = png; i.file_format = 'PNG'; i.save(); bpy.data.images.remove(i); print('SAVED', png)
