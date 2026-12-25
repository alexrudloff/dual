# The small reactor on the agents' Activity tab, rendered with Blender: blender -b -P reactor.py -- OUT [FRAME]
# A loop of light on black; the display server colours it.
import bpy, math, sys, random, numpy as np
from mathutils import Vector, Matrix
out, *only = sys.argv[sys.argv.index("--") + 1:]; k = .5
random.seed(4); TAU = math.tau
bpy.ops.wm.read_factory_settings(use_empty=True); sc = bpy.context.scene; col = sc.collection
CYAN, ICE = (.05, .55, 1), (.45, .85, 1)

def glow(c, s):
    m = bpy.data.materials.new("g"); m.use_nodes = True; n = m.node_tree; n.nodes.clear()
    e = n.nodes.new("ShaderNodeEmission"); e.inputs[0].default_value = (*c, 1); e.inputs[1].default_value = s
    n.links.new(e.outputs[0], n.nodes.new("ShaderNodeOutputMaterial").inputs[0]); return m
def mesh(v, f, m, parent=None):
    d = bpy.data.meshes.new("m"); d.from_pydata(v, [], f); d.materials.append(m); o = bpy.data.objects.new("o", d); col.objects.link(o); o.parent = parent; return o
def band(r0, r1, z0, z1, a0, a1, m, parent=None):
    """A piece of a ring with a square section."""
    n = max(2, int(abs(a1 - a0) / TAU * 180)); v = []
    for i in range(n + 1):
        a = a0 + (a1 - a0) * i / n
        for r, z in ((r0, z0), (r1, z0), (r1, z1), (r0, z1)): v.append((r * math.cos(a), r * math.sin(a), z))
    f = [(i * 4 + j, i * 4 + (j + 1) % 4, i * 4 + 4 + (j + 1) % 4, i * 4 + 4 + j) for i in range(n) for j in range(4)] + [(0, 1, 2, 3), (n * 4 + 3, n * 4 + 2, n * 4 + 1, n * 4)]
    return mesh(v, f, m, parent)
def empty(parent=None):
    o = bpy.data.objects.new("e", None); col.objects.link(o); o.parent = parent; return o
def wires(sub, r, thick, m, parent):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=sub, radius=r); o = bpy.context.object; o.data.materials.append(m); o.parent = parent
    w = o.modifiers.new("w", "WIREFRAME"); w.thickness = thick; return o
def dots(ps, r, m, parent):
    v, f = [], []
    for p in ps:
        i = len(v); v += [(p[0] + r * x, p[1] + r * y, p[2] + r * z) for x, y, z in ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))]
        f += [(i + a, i + b, i + c) for a in (0, 1) for b in (2, 3) for c in (4, 5)]
    return mesh(v, f, m, parent)

cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); col.objects.link(cam); sc.camera = cam
cam.location = (0, -12.6, 5.6); cam.data.lens = 32
cam.rotation_euler = (Vector((0, 0, 1.25)) - cam.location).to_track_quat("-Z", "Y").to_euler()
W, H = 1920, 1080
sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = W, H, int(100 * k)
sc.render.image_settings.file_format = "OPEN_EXR"; sc.render.image_settings.color_depth = "16"
sc.view_settings.view_transform = "Raw" if "Raw" in [v.name for v in type(sc.view_settings).bl_rna.properties["view_transform"].enum_items] else "Standard"
world = bpy.data.worlds.new("w"); sc.world = world; world.use_nodes = True; world.node_tree.nodes["Background"].inputs[0].default_value = (0, 0, 0, 1) if "Background" in world.node_tree.nodes else (0, 0, 0, 1)

MID = 2.05  # how high the reactor hovers
def reactor(root):
    """Everything that moves; `turns` are whole symmetries, so that the loop closes."""
    turning = []
    def ring(r, w, h, segs, fill, m, tilt=(0, 0), steps=1, sway=0):
        a = empty(root); a.location = (0, 0, MID); a.rotation_euler = (tilt[0], tilt[1], 0)
        b = empty(a)
        for i in range(segs): band(r, r + w, -h, h, TAU * i / segs, TAU * (i + fill) / segs, m, b)
        turning.append((b, TAU / segs * steps)); 
        if sway: turning.append((a, sway))
        return b
    ring(1.72, .022, .035, 3, .82, glow(CYAN, 5), (math.radians(62), 0), 1, TAU)
    ring(1.50, .018, .03, 4, .7, glow(ICE, 7), (math.radians(-48), math.radians(24)), -1, -TAU)
    ring(1.32, .05, .006, 72, .5, glow(CYAN, 5), (math.radians(80), math.radians(-30)), 8, TAU)
    ring(1.96, .01, .01, 1, 1, glow(CYAN, 3), (0, 0))
    ring(2.05, .07, .006, 120, .4, glow(CYAN, 2.6), (0, 0), 8)
    ring(1.62, .008, .008, 1, 1, glow(CYAN, 2), (math.radians(35), math.radians(50)), 1, TAU)
    ring(1.84, .008, .008, 2, .7, glow(CYAN, 2.4), (math.radians(-70), math.radians(-20)), 1, -TAU)
    ring(2.24, .016, .018, 6, .36, glow(ICE, 7), (0, 0), -2)
    c = empty(root); c.location = (0, 0, MID)
    a = wires(3, .92, .007, glow(CYAN, 1.5), c); turning.append((a, TAU / 5))
    b = wires(2, .62, .010, glow(ICE, 3), c); turning.append((b, -TAU / 5 * 2))
    bpy.ops.mesh.primitive_uv_sphere_add(radius=.27, segments=48, ring_count=24); s = bpy.context.object; s.data.materials.append(glow(ICE, 26)); s.parent = c
    sparks = empty(c); ps = []
    for _ in range(110):
        v = Vector([random.gauss(0, 1) for _ in range(3)]).normalized() * random.uniform(.98, 1.34); ps += [Matrix.Rotation(TAU * i / 5, 3, "Z") @ v for i in range(5)]
    dots(ps, .008, glow(ICE, 7), sparks); turning.append((sparks, TAU / 5))
    return turning

def blur(a, s):
    f = lambda n: np.exp(-2 * (math.pi * np.fft.fftfreq(n) * s) ** 2)
    h, w = a.shape; p = min(int(s * 3), 200); a = np.pad(a, p)
    return np.fft.ifft2(np.fft.fft2(a) * f(a.shape[0])[:, None] * f(a.shape[1])[None]).real[p:p + h, p:p + w]
def shot(path):
    sc.render.filepath = path + ".exr"; bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(path + ".exr"); w, h = im.size; a = np.empty(w * h * 4, np.float32); im.pixels.foreach_get(a); bpy.data.images.remove(im)
    import os; os.remove(path + ".exr"); return a.reshape(h, w, 4)[..., :3]
def save(a, path, q=88):
    h, w = a.shape[:2]; im = bpy.data.images.new("x", w, h); im.colorspace_settings.name = "Non-Color"
    b = np.ones((h, w, 4), np.float32); b[..., :3] = a if a.ndim == 3 else a[..., None]; im.pixels.foreach_set(b.ravel())
    s = sc.render.image_settings; im.file_format = "JPEG"; im.filepath_raw = path; im.save(quality=q) if "quality" in im.bl_rna.functions["save"].parameters else im.save(); bpy.data.images.remove(im)

for e in ("BLENDER_EEVEE", "BLENDER_EEVEE_NEXT"):
    try: sc.render.engine = e
    except TypeError: pass
sc.eevee.taa_render_samples = 24
turning = reactor(empty())
n, crop = 180, (650, 1270, 329, 949)
sc.render.use_border = sc.render.use_crop_to_border = True
sc.render.border_min_x, sc.render.border_max_x, sc.render.border_min_y, sc.render.border_max_y = crop[0] / W, crop[1] / W, crop[2] / H, crop[3] / H
base = [(o, o.rotation_euler.copy()) for o, _ in turning]
for f in [int(x) for x in only] or range(n):
    for (o, r), (_, t) in zip(base, turning): o.rotation_euler = (r[0], r[1], r[2] + t * f / n)
    a = shot(f"{out}/{f}") @ np.array([.3, .4, .3], np.float32); b = a.copy()
    for s, g in ((2.5 * k, .30), (9 * k, .22), (34 * k, .20)): b += g * blur(np.minimum(a, 14), s)
    # Fade towards the edge of the cut-out.
    h, w = b.shape; y, x = np.mgrid[0:h, 0:w]; e = np.minimum(np.minimum(x, w - 1 - x) / (w * .16), 1) * np.minimum(np.minimum(y, h - 1 - y) / (h * .10), 1)
    # What is not there is black, so that it costs nothing to draw.
    save(np.clip((1 - np.exp(-b * .36 * e)) ** (1 / 1.45), 0, 1), f"{out}/{f:03}.jpg", 80)
# All in one file: how many, how large each is, and then they.
if not only:
    js = [open(f"{out}/{f:03}.jpg", "rb").read() for f in range(n)]
    open(f"{out}/reactor.loop", "wb").write(b"".join(len(j).to_bytes(4, "little") for j in [js] + js) + b"".join(js))
