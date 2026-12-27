"""The large icons, made in Blender 5 without its window. The outlines come from make.py, `jobs`.

    blender -b --factory-startup -P tools/brand/scene.py -- <jobs> <where the pictures go> [name ...] [size=768] [samples=96]

Without names it makes all of them. A second or two for each on a graphics card.
"""
import json
import math
import sys
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.geometry import delaunay_2d_cdt

words = sys.argv[sys.argv.index("--") + 1:]
JOBS, OUT = Path(words[0]).resolve(), Path(words[1]).resolve()
GIVEN = dict(size="768", samples="96") | dict(word.split("=", 1) for word in words[2:] if "=" in word)
NAMES = [word for word in words[2:] if "=" not in word]
ROOT = None

# ---- forms


def linear(colour):
    parts = (int(colour[i:i + 2], 16) / 255 for i in (1, 3, 5))
    return tuple(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in parts) + (1.0,)


def place(point):
    """From the field of 100 x 100, y down, to ten units, y up."""
    return (point[0] - 50) / 10, (50 - point[1]) / 10


def clear():
    global ROOT
    for thing in list(bpy.data.objects):
        bpy.data.objects.remove(thing)
    for kind in (bpy.data.meshes, bpy.data.curves, bpy.data.materials, bpy.data.lights, bpy.data.cameras):
        for thing in list(kind):
            kind.remove(thing)
    ROOT = bpy.data.objects.new("root", None)
    bpy.context.scene.collection.objects.link(ROOT)


def solid(name, mesh, matter, z=0.0, angle=32):
    thing = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(thing)
    thing.location.z = z
    mesh.shade_smooth()
    mesh.set_sharp_from_angle(angle=math.radians(angle))
    mesh.materials.clear()
    mesh.materials.append(matter)
    thing.parent = ROOT
    return thing


def inside(point, ring):
    x, y = point
    odd = False
    for (x0, y0), (x1, y1) in zip(ring, ring[1:] + ring[:1]):
        if (y0 > y) != (y1 > y) and x < (x1 - x0) * (y - y0) / (y1 - y0) + x0:
            odd = not odd
    return odd


def oriented(rings):
    """Outlines run one way and holes the other: which way an edge is rounded depends on it."""
    area = lambda ring: sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(ring, ring[1:] + ring[:1]))
    rings = [[tuple(point) for point in ring] for ring in rings]
    for at, ring in enumerate(rings):
        deep = sum(inside(ring[0], other) for i, other in enumerate(rings) if i != at)
        yield ring if (area(ring) > 0) == (deep % 2 == 0) else ring[::-1]


def cap(mesh, edges):
    """Fills loops that lie in one plane and leaves their holes open. The filling of Blender's own curves loses some letters."""
    if not edges:
        return
    link = {}
    for edge in edges:
        for a, b in (edge.verts, reversed(edge.verts)):
            link.setdefault(a, []).append(b)
    corners = list(link)
    number = {corner: at for at, corner in enumerate(corners)}
    loops, seen = [], set()
    for corner in corners:
        loop, before, now = [], None, corner
        while now not in seen:
            seen.add(now)
            loop.append(now)
            more = [other for other in link[now] if other is not before and other not in seen]
            before, now = now, (more[0] if more else corner)
        if len(loop) > 2:
            loops.append(loop)
    points = [Vector((corner.co.x, corner.co.y)) for corner in corners]
    lines = [(number[a], number[b]) for loop in loops for a, b in zip(loop, loop[1:] + loop[:1])]
    out, _, faces, sources, _, _ = delaunay_2d_cdt(points, lines, [], 0, 1e-7)
    rings = [[(corner.co.x, corner.co.y) for corner in loop] for loop in loops]
    known = {at: corners[source[0]] for at, source in enumerate(sources) if source}
    z = edges[0].verts[0].co.z
    for face in faces:
        middle = sum((out[i] for i in face), Vector((0, 0))) / len(face)
        if sum(inside(middle, ring) for ring in rings) % 2 == 0:
            continue
        face = [known.get(i) or mesh.verts.new((out[i].x, out[i].y, z)) for i in face]
        if len(set(face)) == len(face):
            try:
                mesh.faces.new(face)
            except ValueError:
                pass


def slab(name, rings, depth, bevel, z, matter, steps=6):
    """A plate over an outline with its holes; its edges are rounded, and its middle lies at `z`."""
    curve = bpy.data.curves.new(name, "CURVE")
    curve.dimensions, curve.fill_mode = "2D", "BOTH"
    curve.extrude, curve.bevel_depth, curve.bevel_resolution, curve.offset = max(0, depth / 2 - bevel), bevel, steps, -bevel
    for ring in oriented(rings):
        line = curve.splines.new("POLY")
        line.points.add(len(ring) - 1)
        for point, at in zip(line.points, ring):
            point.co = (*place(at), 0, 1)
        line.use_cyclic_u = True
    thing = bpy.data.objects.new(name, curve)
    bpy.context.scene.collection.objects.link(thing)
    bpy.context.view_layer.update()
    data = bpy.data.meshes.new_from_object(thing.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    bpy.data.objects.remove(thing)
    mesh = bmesh.new()
    mesh.from_mesh(data)
    bmesh.ops.remove_doubles(mesh, verts=mesh.verts, dist=1e-5)
    top = max(corner.co.z for corner in mesh.verts)
    flat = [face for face in mesh.faces if all(abs(abs(v.co.z) - top) < 1e-5 for v in face.verts) and len({v.co.z > 0 for v in face.verts}) == 1]
    bmesh.ops.delete(mesh, geom=flat, context="FACES")
    for side in (1, -1):
        rim = lambda side=side: [edge for edge in mesh.edges if edge.is_boundary and all(v.co.z * side > 0 for v in edge.verts)]
        before = len(mesh.faces)
        cap(mesh, rim())
        if len(mesh.faces) == before or len(rim()) > 2:  # loops that touch themselves
            bmesh.ops.triangle_fill(mesh, use_beauty=True, use_dissolve=False, edges=rim())
    bmesh.ops.remove_doubles(mesh, verts=mesh.verts, dist=1e-4)
    bmesh.ops.recalc_face_normals(mesh, faces=mesh.faces)
    mesh.to_mesh(data)
    mesh.free()
    return solid(name, data, matter, z)


def made_of(name, corners, faces, matter, angle):
    data = bpy.data.meshes.new(name)
    data.from_pydata(corners, [], faces)
    mesh = bmesh.new()
    mesh.from_mesh(data)
    bmesh.ops.remove_doubles(mesh, verts=mesh.verts, dist=1e-5)
    bmesh.ops.recalc_face_normals(mesh, faces=mesh.faces)
    mesh.to_mesh(data)
    mesh.free()
    return solid(name, data, matter, 0, angle)


def rod(name, a, b, r, matter, around=64, soft=0.25):
    """A round bar from a to b, its ends a little rounded."""
    a, b = Vector(a), Vector(b)
    long = (b - a).length
    c = min(soft * r, long / 2)
    turn = [math.pi / 2 * i / 5 for i in range(6)]
    rows = [(0, 0)] + [(r - c + c * math.sin(t), c - c * math.cos(t)) for t in turn]
    rows += [(r - c + c * math.cos(t), long - c + c * math.sin(t)) for t in turn] + [(0, long)]
    corners = [(p * math.cos(2 * math.pi * k / around), p * math.sin(2 * math.pi * k / around), z) for p, z in rows for k in range(around)]
    faces = [(j * around + k, j * around + (k + 1) % around, (j + 1) * around + (k + 1) % around, (j + 1) * around + k) for j in range(len(rows) - 1) for k in range(around)]
    thing = made_of(name, corners, faces, matter, 40)
    thing.matrix_basis = Matrix.Translation(a) @ (b - a).to_track_quat("Z", "Y").to_matrix().to_4x4()


def ball(name, at, r, matter):
    data = bpy.data.meshes.new(name)
    mesh = bmesh.new()
    bmesh.ops.create_uvsphere(mesh, u_segments=96, v_segments=64, radius=r)
    mesh.to_mesh(data)
    mesh.free()
    solid(name, data, matter, 0, 180).location = at


def rounded(corners, steps=14):
    """(x, y, radius) in the field -> points in units."""
    out = []
    for i, (x, y, r) in enumerate(corners):
        (ax, ay, _), (bx, by, _) = corners[i - 1], corners[(i + 1) % len(corners)]
        a, b = Vector((ax - x, ay - y)), Vector((bx - x, by - y))
        la, lb = a.length, b.length
        a, b = a / la, b / lb
        half = math.acos(max(-1, min(1, a.dot(b)))) / 2
        cut = min(r / math.tan(half), la / 2, lb / 2)
        r = cut * math.tan(half)
        middle = (a + b).normalized() * (r / math.sin(half)) + Vector((x, y))
        start, end = Vector((x, y)) + a * cut - middle, Vector((x, y)) + b * cut - middle
        t = math.atan2(start.y, start.x)
        way = (math.atan2(end.y, end.x) - t + math.pi) % (2 * math.pi) - math.pi
        out += [place((middle.x + r * math.cos(t + way * k / steps), middle.y + r * math.sin(t + way * k / steps))) for k in range(steps + 1)]
    return out


def corner(page, top, matter, lift=0.40, thick=0.16, bevel=0.075, rings=28):
    """The folded corner of the page: a thin leaf that rises from the fold."""
    x1, y0, fold = page["x1"], page["y0"], page["fold"]
    outline = rounded([(x1 - fold + 0.6, y0 + 0.3, 1.6), (x1 - 0.3, y0 + fold - 0.6, 1.6), (x1 - fold + 0.6, y0 + fold - 0.6, fold / 4)])
    a, b = Vector(place((x1 - fold, y0))), Vector(place((x1, y0 + fold)))
    away = Vector((a.y - b.y, b.x - a.x)).normalized()
    if away.dot(Vector(place((x1 - fold, y0 + fold))) - a) < 0:
        away = -away

    def height(x, y):
        far = max(0, (Vector((x, y)) - a).dot(away)) / (fold / 24 * 1.77)
        return top + 0.10 + lift * math.sin(min(1, far) * math.pi * 0.62)

    n = len(outline)
    cx, cy = sum(x for x, _ in outline) / n, sum(y for _, y in outline) / n
    reach = min(math.hypot(x - cx, y - cy) for x, y in outline)
    rows = [(k / rings * (1 - bevel / reach), thick / 2) for k in range(1, rings + 1)]
    rows += [(1 - bevel / reach * (1 - math.sin(t)), thick / 2 - bevel * (1 - math.cos(t))) for t in (math.pi / 2 * i / 8 for i in range(1, 9))]
    rows += [(share, -z) for share, z in reversed(rows)]
    points = [(cx + (x - cx) * share, cy + (y - cy) * share, z) for share, z in rows for x, y in outline]
    corners = [(x, y, height(x, y) + z) for x, y, z in points]
    faces = [(k * n + i, k * n + (i + 1) % n, (k + 1) * n + (i + 1) % n, (k + 1) * n + i) for k in range(len(rows) - 1) for i in range(n)]
    for z, first in ((thick / 2, 0), (-thick / 2, (len(rows) - 1) * n)):
        corners.append((cx, cy, height(cx, cy) + z))
        faces += [(len(corners) - 1, first + i, first + (i + 1) % n) for i in range(n)]
    made_of("corner", corners, faces, matter, 50)


# ---- what things are made of


def matter(name, colour, rough, spec=0.5, coat=0.0, coat_rough=0.1, sheen=0.0, tooth=None, light=0.0):
    """`tooth`: the fine grain of moulded plastic (scale, strength). `light`: a little of its own, as a marker has."""
    out = bpy.data.materials.new(name)
    if not out.node_tree or not any(node.type == "BSDF_PRINCIPLED" for node in out.node_tree.nodes):
        out.use_nodes = True
    tree = out.node_tree
    shader = next(node for node in tree.nodes if node.type == "BSDF_PRINCIPLED")
    values = {"Base Color": linear(colour), "Roughness": rough, "Specular IOR Level": spec, "Coat Weight": coat, "Coat Roughness": coat_rough,
              "Sheen Weight": sheen, "Sheen Roughness": 0.4}
    for key, value in values.items():
        shader.inputs[key].default_value = value
    if light:
        shader.inputs["Emission Color"].default_value = linear(colour)
        path, mix = tree.nodes.new("ShaderNodeLightPath"), tree.nodes.new("ShaderNodeMath")
        mix.operation = "MULTIPLY"
        mix.inputs[1].default_value = light
        tree.links.new(path.outputs["Is Camera Ray"], mix.inputs[0])
        tree.links.new(mix.outputs[0], shader.inputs["Emission Strength"])
    if tooth:
        at, noise, bump = (tree.nodes.new(kind) for kind in ("ShaderNodeTexCoord", "ShaderNodeTexNoise", "ShaderNodeBump"))
        noise.inputs["Scale"].default_value, noise.inputs["Detail"].default_value = tooth[0], 3
        bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value = tooth[1], 0.003
        tree.links.new(at.outputs["Object"], noise.inputs["Vector"])
        tree.links.new(noise.outputs[0], bump.inputs["Height"])
        tree.links.new(bump.outputs[0], shader.inputs["Normal"])
    return out


def pins(job, colour, z):
    gloss = matter("pin", colour, 0.14, coat=1, coat_rough=0.03)
    for i, one in enumerate(job["pins"]):
        a, b = ((*place(point), z) for point in one["line"])
        rod(f"bar{i}", a, b, job["bar"] / 20, gloss)
        ball(f"ball{i}", (*place(one["ball"]), z), job["ball"] / 10, gloss)


# ---- light and camera


def lamp(at, wide, high, power):
    data = bpy.data.lights.new("lamp", "AREA")
    data.shape, data.size, data.size_y, data.energy = "RECTANGLE", wide, high, power
    thing = bpy.data.objects.new("lamp", data)
    bpy.context.scene.collection.objects.link(thing)
    thing.location = at
    thing.rotation_euler = (-Vector(at)).to_track_quat("-Z", "Y").to_euler()
    thing.visible_camera = False


def studio(side, top, low, level):
    """`side`: the second lamp stands low, or glossy letters mirror it and lose half their black."""
    lamp((-8, 11, 12), 9, 7, 1200)
    lamp((14, -7, 8), 5, 10, side)
    lamp((-14, -2, 4), 1.8, 13, 420)
    lamp((14, 0, 2), 1.8, 14, 700)
    lamp((0, 15, 3), 15, 2.5, top)
    lamp((0, -14, 4), 13, 1.8, low)
    world = bpy.data.worlds.new("world")
    bpy.context.scene.world = world
    if not world.node_tree or not any(node.type == "BACKGROUND" for node in world.node_tree.nodes):
        world.use_nodes = True
    ground = next(node for node in world.node_tree.nodes if node.type == "BACKGROUND")
    ground.inputs["Color"].default_value, ground.inputs["Strength"].default_value = (1, 1, 1, 1), level


def turn(x, y, z):
    parts = (Matrix.Rotation(math.radians(angle), 3, axis) for angle, axis in ((x, "X"), (y, "Y"), (z, "Z")))
    a, b, c = parts
    ROOT.rotation_euler = (a @ b @ c).to_euler()
    bpy.context.view_layer.update()


def frame(only, fill, far=44):
    """The camera stands far off and is fitted to the things named: every page stands in the same place."""
    scene = bpy.context.scene
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    scene.collection.objects.link(camera)
    scene.camera = camera
    graph = bpy.context.evaluated_depsgraph_get()
    seen = []
    for thing in scene.objects:
        if thing.type == "MESH" and thing.name.split(".")[0] in only:
            thing = thing.evaluated_get(graph)
            points = np.empty(len(thing.data.vertices) * 3, np.float32)
            thing.data.vertices.foreach_get("co", points)
            matrix = np.array(thing.matrix_world)
            seen.append(points.reshape(-1, 3) @ matrix[:3, :3].T + matrix[:3, 3])
    seen = np.concatenate(seen)
    u, v = seen[:, 0] / (far - seen[:, 2]), seen[:, 1] / (far - seen[:, 2])
    span = max(u.max() - u.min(), v.max() - v.min())
    camera.location = (0, 0, far)
    camera.data.sensor_width = 24
    camera.data.lens = 24 / span * fill
    camera.data.shift_x, camera.data.shift_y = (u.max() + u.min()) / 2 / span * fill, (v.max() + v.min()) / 2 / span * fill


def shoot(name):
    scene = bpy.context.scene
    render, cycles = scene.render, scene.cycles
    render.engine = "CYCLES"
    render.resolution_x = render.resolution_y = int(GIVEN["size"])
    render.film_transparent = True
    render.image_settings.file_format, render.image_settings.color_mode = "PNG", "RGBA"
    render.filepath = str(OUT / f"{name}.png")
    cycles.samples, cycles.use_denoising, cycles.max_bounces, cycles.sample_clamp_indirect = int(GIVEN["samples"]), True, 24, 8
    cycles.use_adaptive_sampling, cycles.adaptive_threshold = True, 0.01
    known = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("METAL", "OPTIX", "CUDA", "HIP"):
        try:
            known.compute_device_type = kind
        except TypeError:
            continue
        known.get_devices()
        for device in known.devices:
            device.use = device.type == kind
        cycles.device = "GPU"
        break
    scene.view_settings.view_transform = "Khronos PBR Neutral"
    bpy.ops.render.render(write_still=True)
    print("DONE", name, flush=True)


# ---- the two kinds of icons


def file(job):
    strip, bar = job["colours"]
    top = 0.31
    slab("page", job["page"], 0.62, 0.14, 0, matter("page", "#FBFBFA", 0.5, 0.35, tooth=(70, 0.05)), 8)
    corner(job["fold"], top, matter("corner", "#DDE0E4", 0.5))
    if job["lines"]:
        grey = matter("print", "#DADDE1", 0.7)
        for i, ring in enumerate(job["lines"]):
            slab(f"line{i}", ring, 0.02, 0.004, top + 0.008, grey, 2)
    slab("strip", job["strip"], 0.20, 0.06, top + 0.09, matter("strip", strip, 0.36, coat=0.6, coat_rough=0.12, light=0.17), 6)
    slab("word", job["word"], 0.16, 0.035, top + 0.24, matter("ink", "#101417", 0.34, coat=0.5, coat_rough=0.15), 5)
    pins(job, bar, top + 0.30)
    turn(-14, 20, -5)
    studio(700, 1300, 320, 0.40)
    frame(("page", "corner", "ball0", "ball1"), 0.95)


def sign(job):
    slab("tile", job["tile"], 1.7, 0.5, -0.85, matter("tile", "#19C877", 0.40, 0.42, sheen=0.12, tooth=(110, 0.05)), 16)
    slab("strip", job["strip"], 0.34, 0.10, 0.16, matter("strip", "#FFFFFF", 0.32, coat=0.6, coat_rough=0.10), 8)
    ink = matter("ink", "#101417", 0.5, 0.35)
    for i, ring in enumerate(job["words"]):
        slab(f"word{i}", ring, 0.24, 0.05, 0.42, ink, 6)
    pins(job, "#0F1512", 0.46)
    studio(520, 1500, 300, 0.42)
    frame(("tile",), 0.985)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for name in NAMES or sorted(path.stem for path in JOBS.glob("*.json")):
        clear()
        job = json.loads((JOBS / f"{name}.json").read_text("utf8"))
        sign(job) if name == "sign" else file(job)
        shoot(name)
