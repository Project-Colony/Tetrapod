"""Layers of the PC window, cut from the same world and cameras as the approved pictures (pc.py).

    layers.py "NAME key=value ..." ...

NAME is a window of pc.JOBS, or dust, or jet. Keys:
  light=soir|aube     the evening (dark themes) or the morning (light themes)
  layers=a,b,...      any of monde.LAYERS; crate0, crate1 (the window with one crate); terrace; dust;
                      flat, bank, creek (the tidal flat from straight above, without and with its creek)
  out=NAME            file names out/NAME.layer.png and out/NAME.json
  w=, spp=            pixels across, samples
  fire=0|1, ramp=0    put into the moment (engines lit or out, ramp closed)
  crates=0            no crates on the ground in the waiting window
  pair=0              one ship in the flight, not two
  prints=neutral      grey cards where the user's pictures go
  border=1            the ship layer only inside its box, at this scale of the frame
  heaps=near|far      dust: the near or the far rolls
  head=, dist=, ...   numbers of monde.shot
"""
import sys, os, math, json
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import bpy, numpy as np
from mathutils import Vector, Matrix
import monde, place, pc, jet, post

pc.JOBS['dust'] = ('climb', (1100, 720), monde.WIDE['climb'], None, {}, {})
BASE_PAL = {k: dict(v) for k, v in monde.PAL.items()}
GROUND = {}                                                        # flat: where the camera looks and how wide
TILE = (0.0, 40.0, 60.0, 2048, 2048)                               # flight frame x, y (metres from the chosen picture), width, pixels
STRIP = (0.0, -8.5, 60.0, 2048, 820)                               # the creek that crosses the flight from time to time


def neutral():
    """A plain grey picture for the cards, so that their light and shadow can be laid over any picture."""
    p = HERE + '/out/neutral.png'
    if not os.path.exists(p):
        i = bpy.data.images.new('neutral', 64, 85); i.pixels.foreach_set(np.full(64 * 85 * 4, .75, np.float32)); i.filepath_raw = p; i.file_format = 'PNG'; i.save(); bpy.data.images.remove(i)
    return p


def only(keep, s, B, solids, shadows=()):
    """Nothing but these objects in the picture; shadows: objects that catch the shadows and nothing else."""
    for o in bpy.data.objects:
        if o.type in ('MESH', 'VOLUME', 'CURVE') and o not in keep and o not in shadows: o.hide_render = True
    for o in keep: o.hide_render = False; o.visible_camera = True; o.is_holdout = False
    for o in shadows: o.hide_render = False; o.visible_camera = True; o.is_shadow_catcher = True
    s.render.film_transparent = True


def crate(i):
    """The whole window with one crate on the ground and not the other: cut.py keeps what the crate changes, its shadow,
    its reflection and the light of its gauge on the stone included."""
    def f(s, B, solids, cam):
        bpy.data.objects[f'crate_{1 - i}'].hide_render = True; s.render.film_transparent = False; return 'full'
    return f


def terrace(s, B, solids, cam):
    O = bpy.data.objects; only({O['islet'], O['islet_bed'], O['markers_device']}, s, B, solids); return 'ship'


def dust(s, B, solids, cam):
    only({bpy.data.objects['rolls']}, s, B, solids); return 'steam'


def ground(kind):
    """The tidal flat seen straight from above, without perspective: the whole tile, or the strip of a creek."""
    def f(s, B, solids, cam):
        O = bpy.data.objects; flat = O['flat']
        if 'creek' not in GROUND: GROUND['creek'] = flat.data.materials[0]
        if 'dry' not in GROUND:                                    # the same sand without creeks
            before = set(O); place.flat(GROUND['P'], creeks=False); new = [o for o in O if o not in before][0]; GROUND['dry'] = new.data.materials[0]; bpy.data.objects.remove(new, do_unlink=True)
            for n in GROUND['creek'].node_tree.nodes:              # the values shot() gave the world (view from above, start of the haze)
                if n.type == 'VALUE' and n.name in GROUND['dry'].node_tree.nodes: GROUND['dry'].node_tree.nodes[n.name].outputs[0].default_value = n.outputs[0].default_value
        flat.data.materials[0] = GROUND['creek'] if kind == 'creek' else GROUND['dry']
        x, y, width, px, py = STRIP if kind in ('creek', 'bank') else TILE
        keep = {flat} | {o for o in B['mist'] if o.name.startswith('fog')}
        for o in bpy.data.objects:
            if o.type in ('MESH', 'VOLUME') and o not in keep: o.hide_render = True
            if o.type == 'LIGHT' and o.data.type != 'SUN': o.hide_render = True
        for o in keep: o.hide_render = False; o.visible_camera = True
        c = s.camera; p = place.W0 + place.TURN.to_3x3() @ Vector((x, y, 0)); c.data.type = 'ORTHO'; c.data.sensor_fit = 'HORIZONTAL'; c.data.ortho_scale = width; c.data.shift_x = c.data.shift_y = 0; c.data.dof.use_dof = False
        c.location = (p.x, p.y, 60.0); c.rotation_euler = (0, 0, place.UP - math.pi / 2); s.render.resolution_x, s.render.resolution_y = px, py; s.render.film_transparent = False
        GROUND['frame'] = dict(x=x, y=y, width=width, px=px, py=py); return 'full'
    return f


monde.CUSTOM.update(crate0=crate(0), crate1=crate(1), terrace=terrace, dust=dust, flat=ground('flat'), creek=ground('creek'), bank=ground('bank'))


def single_jet(out, above):
    """One jet alone on black: upright as seen from the side, or tilted as the flight shows it from above."""
    monde.load('soir'); monde.clear(); s = bpy.context.scene
    for o in bpy.data.objects:
        if o.type in ('MESH', 'VOLUME', 'CURVE', 'LIGHT'): o.hide_render = True
    w = bpy.data.worlds.new('black'); w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (0, 0, 0, 1); s.world = w
    me = jet.jet_mesh(5.6, 1.3); j = place.link(bpy.data.objects.new('jet_one', me)); j.color[0] = .5; place.set_value('flow', 0.0)
    if above: j.rotation_euler = (math.radians(-monde.TILT), 0, 0)
    c = bpy.data.cameras.new('cam'); o = place.link(bpy.data.objects.new('cam', c)); c.type = 'ORTHO'; c.sensor_fit = 'VERTICAL'; s.camera = o
    if above: o.location = (0, -2.4, 30); o.rotation_euler = (0, 0, 0); c.ortho_scale = 6.4; size = (448, 1024)
    else: o.location = (0, -30, -2.9); o.rotation_euler = (math.pi / 2, 0, 0); c.ortho_scale = 7.0; size = (448, 1120)
    monde.cycles(s, 64); s.render.resolution_x, s.render.resolution_y = size; s.render.film_transparent = False
    f = s.render.image_settings; f.file_format = 'OPEN_EXR'; f.color_mode = 'RGBA'; f.color_depth = '16'; e = out + '.exr'; s.render.filepath = e; bpy.ops.render.render(write_still=True)
    post.finish(e, out + '.png', monde.PAL['soir'], 0, size[0], 'full'); os.remove(e); print('RENDER jet', out)


def job(words):
    name = words[0]; a = dict(x.split('=', 1) for x in words[1:]); out = f"{HERE}/out/{a.pop('out', name)}"
    if name == 'jet': return single_jet(out, a.get('above') == '1')
    st, dp, cam, ex, tune, view = pc.JOBS[name]; light = a.pop('light', 'soir'); layers = a.pop('layers', 'full').split(',')
    monde.PAL.clear(); monde.PAL.update({k: dict(v) for k, v in BASE_PAL.items()}); place.HEAPS[:] = HEAPS0
    monde.OVERRIDE.clear(); monde.BORDER.clear()
    for k in ('fire', 'ramp'):
        if k in a: monde.OVERRIDE[k] = float(a.pop(k))
    if a.pop('crates', '1') == '0': ex = None
    if a.pop('pair', '1') == '0' and ex == 'pair': ex = 'over'
    pictures = [neutral()] * 5 if a.pop('prints', '') == 'neutral' else None
    if 'border' in a: monde.BORDER['ship'] = (float(a.pop('border')), lambda B: B['ship'])
    heaps = a.pop('heaps', None)
    if heaps: place.HEAPS[:] = [h for h in HEAPS0 if (h[1] < 30) == (heaps == 'near')]
    if name == 'dust': monde.PAL[light]['steam_col'] = (.8, .8, .8, 1)
    a = {**tune, **{k: float(v) for k, v in a.items()}}; asp = dp[0] / dp[1]; pc.extra[0], pc.ASP[0] = ex, asp; x, y, th = a.pop('x', cam[0]), a.pop('y', cam[1]), a.pop('th', cam[2]); monde._loaded[0] = None
    monde.VIEW.update({k: dict(v) for k, v in pc.BASE.items()}); monde.VIEW['flight' if st == 'arrival' else st].update(view)
    if asp > .9: monde.WIDE['flight' if st == 'arrival' else st] = (x, y, th)
    else: monde.VIEW[st].update(x=x, y=y, th=th / min(1, asp / (390 / 844)))
    monde.PRINTS = pc.folk() if ex == 'prints' else pc.ALBUM; monde.CABIN = pc.CABIN
    kw = {k: a.pop(k) for k in ('dist', 'ahead', 'drop', 'head', 'near') if k in a}
    if name == 'route': m = monde.moment(15, dist=kw['dist']); b, _ = monde.beacon(); kw['ahead'] = pc.reach(monde.Cam(monde.view(15, asp), m['pos'], asp), m['pos'], m['head'] + b)
    GROUND['P'] = {**monde.PAL[light], **{k: v for k, v in a.items() if k not in ('w', 'spp')}}
    i = monde.shot(st, w=int(a.pop("w", 825)), dp=dp, spp=int(a.pop("spp", 16)), light=light, layers=layers, out=out, no_prints=pictures is None, pictures=pictures, tune=a, **kw)
    i.update(pc.info2); i['hour'] = light
    if 'frame' in GROUND: i['ground'] = GROUND.pop('frame')
    json.dump(i, open(out + '.json', 'w'), indent=1)


HEAPS0 = list(place.HEAPS)
for j in sys.argv[sys.argv.index('--') + 1:]: job(j.split())
