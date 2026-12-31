"""Procedural materials; the order follows the index constants in parts.py."""
import bpy

class N:
    def __init__(s, name):
        s.m = bpy.data.materials.new(name); s.m.use_nodes = True; s.t = s.m.node_tree; s.t.nodes.clear()
    def n(s, kind, props=None, **ins):
        k = s.t.nodes.new(kind)
        for a, v in (props or {}).items(): setattr(k, a, v)
        for a, v in ins.items():
            i = k.inputs[int(a[1:]) if a[0] == 'i' and a[1:].isdigit() else a.replace('_', ' ')]
            if isinstance(v, bpy.types.NodeSocket): s.t.links.new(v, i)
            else: i.default_value = v
        return k
    def math(s, op, a, b=0.0, c=0.0): return s.n('ShaderNodeMath', {'operation': op}, i0=a, i1=b, i2=c).outputs[0]
    def ramp(s, v, lo, hi, a=0.0, b=1.0): return s.n('ShaderNodeMapRange', {'interpolation_type': 'SMOOTHSTEP'}, i0=v, i1=lo, i2=hi, i3=a, i4=b).outputs[0]
    def mix(s, f, a, b, mode='MIX'):
        k = s.n('ShaderNodeMix', {'data_type': 'RGBA', 'blend_type': mode}); 
        for i, v in ((0, f), (6, a), (7, b)):
            if isinstance(v, bpy.types.NodeSocket): s.t.links.new(v, k.inputs[i])
            else: k.inputs[i].default_value = v if i == 0 else (*v[:3], 1)
        return k.outputs[2]
    def noise(s, co, scale, detail=4.0, rough=.55): return s.n('ShaderNodeTexNoise', Vector=co, Scale=scale, Detail=detail, Roughness=rough).outputs[0]
    def out(s, sh, vol=None):
        o = s.n('ShaderNodeOutputMaterial')
        if sh: s.t.links.new(sh, o.inputs[0])
        if vol: s.t.links.new(vol, o.inputs[1])
        return s.m

def metal(name, base, wear, met=.6, rough=.50, var=.22, wearing=1.0, dirt=.8, bevel=.011, dust=.17, heat=False, axis=False):
    """Painted or bare metal that has served: chipped edges, streaks running aft and down, brown dust on top, soot by the nozzle."""
    k = N(name); M = lambda *a: a[0] if len(a) == 1 else k.math('MULTIPLY', a[0], M(*a[1:])); A = lambda a, b: k.math('ADD', a, b); inv = lambda a: k.math('SUBTRACT', 1.0, a)
    g = k.n('ShaderNodeNewGeometry'); ob = k.n('ShaderNodeTexCoord').outputs['Object']; oi = k.n('ShaderNodeObjectInfo').outputs['Random']; isl = g.outputs['Random Per Island']
    co = k.n('ShaderNodeVectorMath', i0=ob, i1=k.n('ShaderNodeCombineXYZ', i0=M(oi, 31.0), i1=M(oi, 17.0)).outputs[0]).outputs[0]
    nz = k.n('ShaderNodeSeparateXYZ', i0=g.outputs['Normal']).outputs[2]; z = k.n('ShaderNodeSeparateXYZ', i0=ob).outputs[2]; map_ = lambda sc, rot=(0, 0, 0): k.n('ShaderNodeMapping', Vector=co, Scale=sc, Rotation=rot).outputs[0]
    big = k.noise(co, .75, 3.0); big2 = k.noise(map_((2.1, .62, 1.6)), 1.25, 6.0, .68); mid = k.noise(co, 6.5, 6.0, .65); fine = k.noise(co, 38.0, 5.0, .7); scr = k.noise(map_((3.0, 3.0, 60.0), (.5, .3, .2)), 2.2, 3.0, .6)
    bv = k.n('ShaderNodeBevel', {'samples': 4}, Radius=bevel); bw = k.n('ShaderNodeBevel', {'samples': 4}, Radius=.034); dot = lambda n: inv(k.n('ShaderNodeVectorMath', {'operation': 'DOT_PRODUCT'}, i0=n.outputs[0], i1=g.outputs['Normal']).outputs['Value'])
    ao = k.n('ShaderNodeAmbientOcclusion', {'samples': 5}, Distance=.20).outputs['AO']; open_ = k.ramp(ao, .45, .80)
    e1 = M(k.ramp(dot(bv), .012, .10), k.ramp(mid, .36, .60), k.ramp(big, .34, .58, .30, 1.0)); e2 = M(k.ramp(dot(bw), .010, .09), k.ramp(k.noise(co, 15.0, 6.0, .75), .50, .60), k.ramp(big2, .46, .62)); chips = M(k.ramp(fine, .67, .73), k.ramp(big2, .54, .68), .7); lines = M(k.ramp(scr, .70, .76), k.ramp(big, .5, .7), .30)
    w = M(k.math('MINIMUM', A(M(A(e1, e2), open_), A(chips, lines)), 1.0), wearing)
    dm = M(k.ramp(ao, .82, .22), k.ramp(mid, .25, .6, .45, 1.0), dirt); up = k.ramp(nz, .35, .85); side_ = k.ramp(k.math('ABSOLUTE', nz), .75, .35)
    run = A(M(up, k.ramp(k.noise(map_((6.5, .40, .9)), 1.0, 5.0, .6), .53, .70)), M(side_, k.ramp(k.noise(map_((8.0, 8.0, .55)), 1.0, 5.0, .6), .52, .68))); run = M(run, k.ramp(big2, .40, .60), .42)
    du = M(k.ramp(nz, .15, .90), k.ramp(A(M(fine, .25), A(M(mid, .35), M(big2, .4))), .40, .60, .50, 1.0), dust)
    if heat: du = k.math('MAXIMUM', du, M(k.ramp(z, -1.1, -2.0), k.ramp(mid, .36, .62, .1, 1.0), .24))
    v = A(1.0 - var, M(A(M(isl, 1.2), M(mid, .8)), var)); c = k.mix(1.0, base, k.n('ShaderNodeCombineColor', i0=v, i1=v, i2=v).outputs[0], 'MULTIPLY')
    c = k.mix(M(k.ramp(big, .40, .70), .14), c, (base[0] * 1.45 + .008, base[1] * 1.28 + .005, base[2] * 1.12 + .002)); c = k.mix(run, c, (.009, .008, .007)); c = k.mix(w, c, wear); c = k.mix(dm, c, (.014, .010, .008)); c = k.mix(du, c, (.155, .105, .066))
    ro = A(A(rough - .13, M(fine, .12)), k.ramp(big2, .36, .66, .0, .13)); ro = A(ro, M(A(dm, A(du, run)), .35)); ro = k.math('SUBTRACT', ro, M(w, .12))
    if heat == 2:                                                 # straw, then violet, then soot towards the jet
        h = A(z, M(k.math('SUBTRACT', mid, .5), .22)); c = k.mix(M(k.ramp(h, -1.72, -1.90), k.ramp(h, -2.06, -1.94), .34), c, (.30, .19, .08)); c = k.mix(M(k.ramp(h, -1.88, -2.02), k.ramp(h, -2.22, -2.06), .42), c, (.10, .085, .22)); pass
    if heat: h = A(z, M(k.math('SUBTRACT', mid, .5), .5)); s_ = M(k.ramp(h, -1.70, -2.20), .80); c = k.mix(s_, c, (.010, .009, .009)); ro = A(ro, M(s_, .3))
    me = k.math('MAXIMUM', M(inv(k.math('MAXIMUM', dm, M(du, 2.5))), met), w)
    hgt = A(A(fine, M(w, -.6)), M(k.noise(map_((1, 1, 1)), 2.4, 2.0, .5), .9))
    if axis: hgt = A(hgt, M(k.noise(map_((2.0, 2.0, 70.0)), 1.5, 2.0), 1.6))      # turning marks
    bp = k.n('ShaderNodeBump', Strength=.14, Distance=.005, Height=hgt, Normal=bv.outputs[0]).outputs[0]
    p = k.n('ShaderNodeBsdfPrincipled', Base_Color=c, Metallic=me, Roughness=k.math('MINIMUM', ro, .92), Normal=bp); return k.out(p.outputs[0])

def glow(name, col, power, hot=None):
    k = N(name); e = k.n('ShaderNodeEmission', Color=(*col, 1), Strength=power); e.name = 'power'; return k.out(e.outputs[0])

def make(heat=False):
    """Sixteen materials in the order of parts.py. heat: the pod set, burnt towards its nozzle."""
    m = [None] * 16; q = dict(heat=heat)
    m[0] = metal('armour', (.027, .031, .036), (.34, .355, .37), .72, .46, **q)
    m[1] = metal('structure', (.014, .016, .019), (.24, .24, .24), .75, .42, .3, dust=.10, **q)
    m[2] = metal('steel', (.25, .265, .285), (.50, .51, .52), 1.0, .37, .35, .5, .85, dust=.10, axis=True, heat=2 * heat)
    m[3] = metal('bronze', (.25, .140, .064), (.52, .36, .21), 1.0, .38, .35, .6, .8, dust=.10, heat=2 * heat)
    k = N('rubber'); co = k.n('ShaderNodeTexCoord').outputs['Object']; p = k.n('ShaderNodeBsdfPrincipled', Base_Color=(.012, .012, .013, 1), Roughness=k.ramp(k.noise(co, 20.0), .3, .7, .42, .7)); m[4] = k.out(p.outputs[0])
    m[5] = glow('lamp', (1.0, .20, .028), 6.5); m[6] = glow('strip', (1.0, .30, .055), 7.5)
    m[7] = metal('slate', (.074, .087, .100), (.40, .42, .44), .55, .44, .22, **q)
    m[8] = metal('orange', (.42, .10, .018), (.25, .25, .25), .1, .5, .3, 1.0, .9, **q)
    k = N('ink'); m[9] = k.out(k.n('ShaderNodeBsdfPrincipled', Base_Color=(.003, .003, .0035, 1), Roughness=.8).outputs[0])
    # amber pane: tinted, dusty, faintly alive
    k = N('amber'); co = k.n('ShaderNodeTexCoord').outputs['Object']; isl = k.n('ShaderNodeNewGeometry').outputs['Random Per Island']; no = k.noise(k.n('ShaderNodeMapping', Vector=co, Scale=(9, 9, 2.5), Rotation=(.3, .2, 0)).outputs[0], 1.6, 8.0, .72); fr = k.n('ShaderNodeFresnel', IOR=1.5).outputs[0]
    tint = k.mix(isl, (1.0, .66, .26), (1.0, .55, .17)); tr = k.n('ShaderNodeBsdfTransparent', Color=tint).outputs[0]
    gl = k.n('ShaderNodeBsdfGlossy', Color=(1, .93, .85, 1), Roughness=k.ramp(no, .3, .8, .03, .20)).outputs[0]; a = k.n('ShaderNodeMixShader', i0=k.math('MULTIPLY', fr, .30), i1=tr, i2=gl).outputs[0]
    # the air of the cabin glows: honey in the middle, deep orange at the rim, each pane a little different
    x, y, z = k.n('ShaderNodeSeparateXYZ', i0=co).outputs; q = lambda a, c, w: k.math('POWER', k.math('MULTIPLY', k.math('SUBTRACT', a, c), 1 / w), 2.0); r = k.math('SQRT', k.math('ADD', q(x, 0, 1.45), q(y, 4.9, 1.95)))
    vv = k.n('ShaderNodeMath', {'operation': 'MULTIPLY'}, i0=k.math('MULTIPLY', k.ramp(r, .0, 1.05, .30, .05), k.math('MULTIPLY_ADD', isl, 1.1, .45)), i1=1.0); vv.name = 'power'
    lit = k.n('ShaderNodeEmission', Color=k.mix(k.ramp(r, .05, 1.0), (1.0, .50, .12), (1.0, .235, .018)), Strength=vv.outputs[0]).outputs[0]
    du = k.n('ShaderNodeEmission', Color=(1.0, .24, .03, 1), Strength=.12).outputs[0]; df = k.n('ShaderNodeBsdfDiffuse', Color=(.11, .045, .015, 1)).outputs[0]; df = k.n('ShaderNodeAddShader', i0=df, i1=du).outputs[0]
    m[10] = k.out(k.n('ShaderNodeMixShader', i0=k.ramp(no, .42, .80, .02, .10), i1=k.n('ShaderNodeAddShader', i0=a, i1=lit).outputs[0], i2=df).outputs[0])
    m[11] = metal('cabin', (.16, .115, .075), (.4, .3, .2), .3, .5); m[12] = glow('screen', (1.0, .46, .11), 3.2)
    # nozzle: dark burnt metal that turns white hot with the engine value
    k = N('nozzle'); co = k.n('ShaderNodeTexCoord').outputs['Object']; no = k.noise(co, 9.0, 6.0); e = k.n('ShaderNodeEmission', Color=(1, .55, .25, 1), Strength=0.0); e.name = 'power'
    p = k.n('ShaderNodeBsdfPrincipled', Base_Color=k.mix(no, (.05, .04, .045), (.16, .10, .07)), Metallic=.9, Roughness=k.ramp(no, .3, .7, .3, .55)); m[13] = k.out(k.n('ShaderNodeAddShader', i0=p.outputs[0], i1=e.outputs[0]).outputs[0])
    m[14] = metal('white', (.50, .50, .48), (.1, .1, .1), 0, .6, .3, .6); m[15] = metal('under', (.012, .013, .015), (.10, .10, .10), .6, .55, .3, .5)
    return m
