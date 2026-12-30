"""Runs one Sand3D program from a text model inside a Blender of its own.

blender -b --factory-startup -Y --offline-mode -P build.py -- LIBRARY PROGRAM OUT LARGEST_MM

The program is written by a model, so it is not trusted. It is read as a syntax
tree first and may use only Sand3D, math and random: no other import, no file,
no private name. That stops accidents and simple attacks. It is not a sandbox:
a flaw in Blender or Sand3D could still be used.
"""
import ast
import json
import math
import random
import sys
import types

LIBRARY, PROGRAM, OUT, LARGEST_MM = sys.argv[sys.argv.index("--") + 1:]

NOT_ALLOWED_FROM_SAND3D = {"export", "trace", "text"}
NOT_ALLOWED_ATTRIBUTES = {
    "format", "format_map", "driver_add", "driver_remove", "keyframe_insert", "id_data",
    "animation_data", "animation_data_create", "bl_rna", "rna_type", "library", "filepath", "bpy", "mathutils",
}
PRIVATE = ("_", "gi_", "cr_", "ag_", "tb_", "f_", "co_", "func_")
BUILTINS = (
    "abs all any bool dict divmod enumerate filter float frozenset int isinstance len list map max min pow print "
    "range reversed round set slice sorted str sum tuple zip True False None ValueError TypeError Exception"
).split()


class Refused(Exception):
    """The program uses something it may not use."""


def check(tree, names):
    for node in ast.walk(tree):
        line = getattr(node, "lineno", 0)
        if isinstance(node, ast.Import):
            for item in node.names:
                if item.name not in ("sand3d", "math", "random"):
                    raise Refused(f"line {line}: import of {item.name}")
        elif isinstance(node, ast.ImportFrom):
            if node.level or node.module not in ("sand3d", "math", "random"):
                raise Refused(f"line {line}: import from {node.module}")
            for item in node.names:
                if item.name.startswith("_") or (node.module == "sand3d" and item.name not in names):
                    raise Refused(f"line {line}: import of {item.name}")
        elif isinstance(node, ast.Attribute):
            if node.attr.startswith(PRIVATE) or node.attr in NOT_ALLOWED_ATTRIBUTES:
                raise Refused(f"line {line}: .{node.attr}")
        elif isinstance(node, ast.Name):
            if node.id.startswith("__"):
                raise Refused(f"line {line}: {node.id}")
        elif isinstance(node, (ast.AsyncFunctionDef, ast.Await, ast.ClassDef, ast.Global, ast.Nonlocal)):
            raise Refused(f"line {line}: {type(node).__name__}")


def module(name, source, names):
    """A copy with only the public functions, not the module itself."""
    copy = types.ModuleType(name)
    for item in names:
        setattr(copy, item, getattr(source, item))
    return copy


def run(source):
    sys.path.insert(0, LIBRARY)
    import sand3d

    names = [n for n in sand3d.__all__ if n not in NOT_ALLOWED_FROM_SAND3D]
    tree = ast.parse(source)
    check(tree, set(names))
    # Dust writes only functions; the first one makes the whole object.
    if not any(isinstance(n, (ast.Expr, ast.Assign)) and any(isinstance(x, ast.Call) for x in ast.walk(n))
               for n in tree.body):
        first = next((n for n in tree.body if isinstance(n, ast.FunctionDef)), None)
        if first is None:
            raise Refused("the program makes nothing")
        tree.body.append(ast.parse(f"{first.name}()").body[0])
    public = lambda m: [n for n in dir(m) if not n.startswith("_") and callable(getattr(m, n)) or n in ("pi", "tau", "e")]
    modules = {
        "sand3d": module("sand3d", sand3d, names),
        "math": module("math", math, [n for n in public(math) if hasattr(math, n)]),
        "random": module("random", random, [n for n in public(random) if hasattr(random, n) and n != "SystemRandom"]),
    }
    import builtins
    safe = {n: getattr(builtins, n) for n in BUILTINS if hasattr(builtins, n)}

    def load(name, *_args, **_kwargs):
        if name not in modules:
            raise ImportError(name)
        return modules[name]

    safe["__import__"] = load
    exec(compile(tree, "<model>", "exec"), {"__builtins__": safe, "__name__": "model"})


def extent(meshes):
    """Lowest and highest corner of all parts together."""
    from mathutils import Vector

    points = [o.matrix_world @ v.co for o in meshes for v in o.data.vertices]
    return (Vector([min(p[i] for p in points) for i in range(3)]),
            Vector([max(p[i] for p in points) for i in range(3)]))


def to_size(bpy, meshes):
    """Programs count in millimetres (or say otherwise); Blender and glTF in metres.
    Models only come close to the asked longest side, so it is set exactly."""
    from mathutils import Matrix
    from sand3d import _core

    bpy.context.view_layer.update()
    low, high = extent(meshes)
    largest = max(high - low)
    factor = _core.MM / 1000
    if int(LARGEST_MM) > 0 and largest > 0:
        factor = int(LARGEST_MM) / 1000 / largest
    objects = list(bpy.context.scene.objects)
    for mesh in {o.data for o in objects if o.type == "MESH"}:
        mesh.transform(Matrix.Scale(factor, 4))
    for ob in objects:
        ob.location *= factor
        ob.matrix_parent_inverse.translation *= factor
    bpy.context.view_layer.update()


def look(bpy, meshes):
    """One picture of the object, without the graphics card's memory."""
    from mathutils import Vector

    low, high = extent(meshes)
    centre, radius = (low + high) / 2, max((high - low).length / 2, 1e-4)
    scene = bpy.context.scene
    camera = bpy.data.objects.new("Camera", bpy.data.cameras.new("Camera"))
    scene.collection.objects.link(camera)
    direction = Vector((1.0, -1.35, 0.8)).normalized()
    distance = radius / math.sin(camera.data.angle_y / 2) * 1.05
    camera.location = centre + direction * distance
    camera.rotation_euler = (-direction).to_track_quat("-Z", "Y").to_euler()
    camera.data.clip_start, camera.data.clip_end = distance / 1000, distance * 10
    scene.camera = camera
    for material in bpy.data.materials:
        shader = material.node_tree and next((n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED"), None)
        if shader:
            material.diffuse_color = shader.inputs["Base Color"].default_value
    if scene.world is None:
        scene.world = bpy.data.worlds.new("World")
    render = scene.render
    render.engine = "BLENDER_WORKBENCH"
    render.resolution_x, render.resolution_y, render.resolution_percentage = 960, 720, 100
    render.film_transparent = False
    shading = scene.display.shading
    shading.light, shading.color_type = "STUDIO", "MATERIAL"
    shading.show_cavity, shading.show_shadows = True, True
    shading.background_type, shading.background_color = "VIEWPORT", (0.16, 0.17, 0.19)
    scene.view_settings.view_transform = "Standard"
    render.image_settings.file_format = "PNG"
    render.filepath = OUT + ".png"
    bpy.ops.render.render(write_still=True)
    return [round(v * 1000, 1) for v in (high - low)]


def main():
    import bpy

    bpy.ops.wm.read_factory_settings(use_empty=True)
    with open(PROGRAM, encoding="utf-8") as file:
        run(file.read())
    meshes = [o for o in bpy.context.scene.objects if o.type == "MESH" and o.data.polygons]
    if not meshes:
        raise Refused("the program makes nothing")
    to_size(bpy, meshes)
    facts = {"parts": len(meshes), "faces": sum(len(o.data.polygons) for o in meshes)}
    bpy.ops.export_scene.gltf(filepath=OUT + ".glb", export_format="GLB")
    # Printers and slicers read STL in millimetres.
    bpy.ops.wm.stl_export(filepath=OUT + ".stl", global_scale=1000.0)
    facts["size_mm"] = look(bpy, meshes)
    bpy.ops.wm.save_as_mainfile(filepath=OUT + ".blend", check_existing=False)
    return facts


if __name__ == "__main__":
    try:
        answer = {"ok": True, **main()}
    except Refused as error:
        answer = {"ok": False, "refused": str(error)}
    except BaseException as error:  # noqa: BLE001 - every reason goes back to the app
        answer = {"ok": False, "error": f"{type(error).__name__}: {error}"[:600]}
    with open(OUT + ".json", "w", encoding="utf-8") as file:
        json.dump(answer, file)
