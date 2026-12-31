"""The jet of an engine, as glowing gas."""
import bpy, math
from mathutils import Matrix
from mats import N
JL = 5.2
def jet_mat(L):
    """Glowing gas: solid white core with shock diamonds, gold sheath at the lip, lilac then violet edge torn into tongues. Local z runs from 0 to -JL."""
    k = N('jet'); M = lambda *a: a[0] if len(a) == 1 else k.math('MULTIPLY', a[0], M(*a[1:])); A = lambda a, b: k.math('ADD', a, b); inv = lambda a: k.math('SUBTRACT', 1.0, a)
    o = k.n('ShaderNodeTexCoord').outputs['Object']; x, y, z = k.n('ShaderNodeSeparateXYZ', i0=o).outputs; rn = k.n('ShaderNodeSeparateColor', i0=k.n('ShaderNodeObjectInfo').outputs['Color']).outputs[0]; fl = k.n('ShaderNodeValue'); fl.name = 'flow'; zf = k.math('ADD', z, fl.outputs[0]); seed = M(rn, 40.0)
    t = M(z, -1.0 / JL, k.math('MULTIPLY_ADD', rn, .20, .94))                                                  # each jet has its own length
    x = A(x, M(t, t, k.math('SUBTRACT', rn, .5), .55)); r = k.math('SQRT', A(M(x, x), M(y, y))); rr = k.math('MAXIMUM', r, .02)
    tex = lambda v, sc, d, ro: k.noise(k.n('ShaderNodeMapping', Vector=v, Scale=sc).outputs[0], 1.0, d, ro)
    ring = k.n('ShaderNodeCombineXYZ', i0=A(k.math('DIVIDE', x, rr), seed), i1=k.math('DIVIDE', y, rr), i2=zf).outputs[0]; body = k.n('ShaderNodeCombineXYZ', i0=A(x, seed), i1=y, i2=zf).outputs[0]
    tip = k.noise(k.n('ShaderNodeMapping', Vector=body, Scale=(1.25, 1.25, .10)).outputs[0], 1.0, 1.5, .4); end = k.ramp(tip, .36, .64, .56, 1.10); cut = k.ramp(k.math('SUBTRACT', t, end), .0, -.13); tongue = tex(ring, (1.05, 1.05, .12), 2.0, .45); fil = tex(body, (5.5, 5.5, .50), 6.0, .66); puff = tex(body, (1.9, 1.9, .85), 6.0, .66)
    R_ = M(k.math('MULTIPLY_ADD', k.ramp(t, 0, .35), .08, .74), A(1.0, M(k.math('SUBTRACT', tongue, .5), k.ramp(t, .0, .30, .10, .95))), inv(M(k.ramp(t, .50, .92), k.ramp(tongue, .42, .58, 1.0, .12))))
    u = A(k.math('DIVIDE', r, k.math('MAXIMUM', R_, .03)), M(k.math('SUBTRACT', puff, .5), k.ramp(t, .0, .5, .12, .85)))
    dia = 0.0
    for c, g in ((.075, 1.0), (.165, .75), (.255, .5)): d = A(k.math('ABSOLUTE', k.math('SUBTRACT', t, c)), M(r, .055)); dia = A(M(k.ramp(d, .034, .012), g), dia) if dia else M(k.ramp(d, .034, .012), g)
    core = M(k.ramp(u, .98, .60), k.ramp(t, .30, .08), k.ramp(fil, .28, .60, .55, 1.15)); warm = M(k.ramp(u, .98, .55), k.ramp(t, .70, .36), k.ramp(t, .02, .16), k.ramp(fil, .28, .62, .25, 1.25)); lil = M(cut, k.ramp(u, 1.00, .50), k.ramp(t, .40, .66), k.ramp(t, 1.0, .74), k.ramp(fil, .32, .62, .10, 1.3)); vio = M(cut, k.ramp(u, .66, .88), k.ramp(u, 1.14, .92), k.ramp(t, .04, .20, .2, 1.0), k.ramp(t, 1.05, .80), k.ramp(fil, .32, .64, .25, 1.3))
    sc = lambda c, f, g: k.n('ShaderNodeVectorMath', {'operation': 'SCALE'}, i0=c, Scale=M(f, g)).outputs[0]; add = lambda a, *b: k.n('ShaderNodeVectorMath', i0=a, i1=add(*b)).outputs[0] if b else a
    col = add(sc((1.0, .86, .74), M(core, A(M(dia, 1.5), .9)), 5.0), sc((1.0, .52, .20), M(warm, A(M(dia, .8), .9), cut), 3.4), sc((.42, .16, 1.0), lil, 1.5), sc((.26, .09, 1.0), vio, 2.2)); e = k.n('ShaderNodeEmission', Color=k.n('ShaderNodeVectorMath', {'operation': 'SCALE'}, i0=col, Scale=k.ramp(z, -L, -L * .80)).outputs[0], Strength=1.0); e.name = 'jet'; e.inputs[1].default_value = 1.0; return k.out(None, e.outputs[0])
def jet_mesh(cut, force):
    import bmesh; m = jet_mat(cut); m.node_tree.nodes['jet'].inputs[1].default_value = force; me = bpy.data.meshes.new('jet'); b = bmesh.new(); bmesh.ops.create_cone(b, cap_ends=True, segments=32, radius1=1.7, radius2=1.05, depth=cut, matrix=Matrix.Translation((0, 0, -cut / 2))); b.to_mesh(me); b.free(); me.materials.append(m); return me
