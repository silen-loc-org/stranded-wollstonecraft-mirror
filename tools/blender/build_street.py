"""Lay out Kestrel Avenue, headless.

    blender -b --python tools/blender/build_street.py

Exports assets/models/kestrel_avenue.glb and saves art/kestrel_avenue.blend.

Blender is +Y along the street (Bevy -Z after the glTF Y-up conversion).
The walk starts near y = 0 and ends at the teal door of 1147 Kestrel at
y = 262. Gameplay hooks are Skein components stored as glTF extras:

  wollstonecraft::PlayerSpawn    where Mara starts
  wollstonecraft::HomeDoor       end of the walk
  wollstonecraft::StreetLamp     Bevy spawns a light here (keeps lights in code, not glTF)
  wollstonecraft::StaticCollider Avian builds colliders from the mesh
  wollstonecraft::WetSurface     (material) swapped for the wet-street WGSL material
"""
import math
import os
import random

import bmesh
import bpy
import numpy as np
from mathutils import Vector

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
TEX = os.path.join(ROOT, "assets", "textures")
OUT = os.path.join(ROOT, "assets", "models", "kestrel_avenue.glb")
BLEND = os.path.join(ROOT, "art", "kestrel_avenue.blend")

STREET_START, STREET_END = -20.0, 300.0
HOME_Y = 262.0
ROAD_HALF = 4.0
WALK_OUTER = 7.5
rng = random.Random(1147)


def clear():
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)
    for coll in (bpy.data.meshes, bpy.data.materials, bpy.data.images):
        for item in list(coll):
            coll.remove(item)


def skein(target, *components):
    target["skein"] = [dict([c]) for c in components]


def image(name):
    path = os.path.join(TEX, name)
    img = bpy.data.images.load(path, check_existing=True)
    if "nor" in name or "arm" in name:
        img.colorspace_settings.name = "Non-Color"
    return img


def pbr_material(name, tex_id, *, tint=(1, 1, 1), rough=None, emissive=None,
                 emissive_strength=1.0, wet=None):
    """Poly Haven set -> Principled BSDF the glTF exporter understands."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    uv0 = nt.nodes.new("ShaderNodeUVMap")
    uv0.uv_map = "UVMap"
    if tex_id:
        diff = nt.nodes.new("ShaderNodeTexImage")
        diff.image = image(f"{tex_id}_diff.jpg")
        nt.links.new(uv0.outputs["UV"], diff.inputs["Vector"])
        nt.links.new(diff.outputs["Color"], bsdf.inputs["Base Color"])
        arm = nt.nodes.new("ShaderNodeTexImage")
        arm.image = image(f"{tex_id}_arm.jpg")
        nt.links.new(uv0.outputs["UV"], arm.inputs["Vector"])
        sep = nt.nodes.new("ShaderNodeSeparateColor")
        nt.links.new(arm.outputs["Color"], sep.inputs["Color"])
        nt.links.new(sep.outputs["Green"], bsdf.inputs["Roughness"])
        nt.links.new(sep.outputs["Blue"], bsdf.inputs["Metallic"])
        nor = nt.nodes.new("ShaderNodeTexImage")
        nor.image = image(f"{tex_id}_nor_gl.jpg")
        nt.links.new(uv0.outputs["UV"], nor.inputs["Vector"])
        nmap = nt.nodes.new("ShaderNodeNormalMap")
        nt.links.new(nor.outputs["Color"], nmap.inputs["Color"])
        nt.links.new(nmap.outputs["Normal"], bsdf.inputs["Normal"])
    else:
        bsdf.inputs["Base Color"].default_value = (*tint, 1)
    if rough is not None and not tex_id:
        bsdf.inputs["Roughness"].default_value = rough
    if emissive is not None:
        if isinstance(emissive, str):
            uv1 = nt.nodes.new("ShaderNodeUVMap")
            uv1.uv_map = "Windows"
            em = nt.nodes.new("ShaderNodeTexImage")
            em.image = image(emissive)
            nt.links.new(uv1.outputs["UV"], em.inputs["Vector"])
            nt.links.new(em.outputs["Color"], bsdf.inputs["Emission Color"])
        else:
            bsdf.inputs["Emission Color"].default_value = (*emissive, 1)
        bsdf.inputs["Emission Strength"].default_value = emissive_strength
    m.diffuse_color = (*tint, 1)
    if wet is not None:
        skein(m, ("wollstonecraft::WetSurface", {"wetness": wet[0], "puddles": wet[1]}))
    return m


def window_texture():
    """8 bays x 8 floors of windows; some lit warm, some blue TV-glow, most dark."""
    path = os.path.join(TEX, "windows_emissive.png")
    n, cell = 8, 64
    img = np.zeros((n * cell, n * cell, 4), np.float32)
    img[..., 3] = 1
    r = np.random.default_rng(3)
    for fy in range(n):
        for bx in range(n):
            roll = r.random()
            if roll < 0.55:
                continue
            if roll < 0.9:
                col = np.array([1.0, 0.72, 0.42]) * r.uniform(0.5, 1.0)
            else:
                col = np.array([0.45, 0.6, 1.0]) * r.uniform(0.4, 0.8)
            y0, x0 = fy * cell, bx * cell
            img[y0 + 14:y0 + 52, x0 + 16:x0 + 48, :3] = col
            # Blind / curtain line across some windows.
            if r.random() < 0.4:
                img[y0 + 30:y0 + 52, x0 + 16:x0 + 48, :3] *= 0.35
    im = bpy.data.images.new("windows_emissive", n * cell, n * cell)
    im.pixels.foreach_set(img.ravel())
    im.filepath_raw = path
    im.file_format = "PNG"
    im.save()


def box(name, size, loc, mat, *, uv_scale=3.0, window_uv=None, collider=True, parent=None):
    """Axis-aligned box with world-space UVs (uv_scale metres per tile)."""
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1.0)
    bmesh.ops.scale(bm, vec=Vector(size), verts=bm.verts)
    uv = bm.loops.layers.uv.new("UVMap")
    uv1 = bm.loops.layers.uv.new("Windows") if window_uv else None
    for f in bm.faces:
        n = f.normal
        for loop in f.loops:
            co = loop.vert.co + Vector(loc)
            if abs(n.z) > 0.5:
                u, v = co.x, co.y
            elif abs(n.x) > 0.5:
                u, v = co.y, co.z
            else:
                u, v = co.x, co.z
            loop[uv].uv = (u / uv_scale, v / uv_scale)
            if uv1 is not None:
                loop[uv1].uv = (u / window_uv, (v - 3.2) / window_uv)
    bm.to_mesh(me)
    bm.free()
    obj = bpy.data.objects.new(name, me)
    obj.location = loc
    bpy.context.collection.objects.link(obj)
    obj.data.materials.append(mat)
    if collider:
        skein(obj, ("wollstonecraft::StaticCollider", {"shape": "hull"}))
    if parent:
        obj.parent = parent
    return obj


def plane(name, x0, x1, y0, y1, z, mat, uv_scale):
    me = bpy.data.meshes.new(name)
    bm = bmesh.new()
    nx = max(1, int((x1 - x0) / 4))
    ny = max(1, int((y1 - y0) / 4))
    verts = [[bm.verts.new((x0 + (x1 - x0) * i / nx, y0 + (y1 - y0) * j / ny, z))
              for j in range(ny + 1)] for i in range(nx + 1)]
    uv = bm.loops.layers.uv.new("UVMap")
    for i in range(nx):
        for j in range(ny):
            f = bm.faces.new((verts[i][j], verts[i + 1][j], verts[i + 1][j + 1], verts[i][j + 1]))
            for loop in f.loops:
                loop[uv].uv = (loop.vert.co.x / uv_scale, loop.vert.co.y / uv_scale)
    bm.normal_update()
    bm.to_mesh(me)
    bm.free()
    obj = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(obj)
    obj.data.materials.append(mat)
    for p in obj.data.polygons:
        p.use_smooth = True
    return obj


def empty(name, loc, *components):
    e = bpy.data.objects.new(name, None)
    e.location = loc
    bpy.context.collection.objects.link(e)
    skein(e, *components)
    return e


def build():
    clear()
    os.makedirs(TEX, exist_ok=True)
    window_texture()

    road = pbr_material("Asphalt", "asphalt_02", wet=(0.85, 0.55))
    walk = pbr_material("Pavement", "concrete_pavement", wet=(0.7, 0.35))
    brick = pbr_material("Brick", "red_brick_03", emissive="windows_emissive.png", emissive_strength=6.0)
    plaster = pbr_material("Plaster", "plastered_wall_02", emissive="windows_emissive.png", emissive_strength=6.0)
    curb = pbr_material("Curb", None, tint=(0.32, 0.32, 0.33), rough=0.6, wet=(0.6, 0.0))
    paint = pbr_material("RoadPaint", None, tint=(0.75, 0.75, 0.72), rough=0.5, wet=(0.7, 0.2))
    metal = pbr_material("DarkMetal", None, tint=(0.04, 0.045, 0.05), rough=0.35)
    lamp_glass = pbr_material("LampGlass", None, tint=(1, 0.85, 0.6), emissive=(1.0, 0.78, 0.5),
                              emissive_strength=40.0)
    teal = pbr_material("TealDoor", None, tint=(0.02, 0.38, 0.36), rough=0.3)
    brass = pbr_material("Brass", None, tint=(0.8, 0.6, 0.25), rough=0.25)
    neon = {c: pbr_material(f"Neon_{c}", None, tint=v, emissive=v, emissive_strength=25.0)
            for c, v in {"pink": (1.0, 0.15, 0.55), "cyan": (0.1, 0.85, 1.0),
                         "amber": (1.0, 0.55, 0.1)}.items()}
    shopglow = pbr_material("ShopWindow", None, tint=(0.06, 0.05, 0.045), emissive=(1.0, 0.75, 0.45),
                            emissive_strength=0.3)
    car_paints = [pbr_material(f"CarPaint{i}", None, tint=c, rough=0.18)
                  for i, c in enumerate([(0.35, 0.02, 0.02), (0.02, 0.05, 0.12),
                                         (0.5, 0.5, 0.52), (0.03, 0.03, 0.03)])]
    for m in car_paints:
        m.node_tree.nodes["Principled BSDF"].inputs["Metallic"].default_value = 0.7
    glass = pbr_material("CarGlass", None, tint=(0.01, 0.012, 0.015), rough=0.05)

    # Ground: road, two sidewalks, curbs, lane markings, crossings.
    plane("Road", -ROAD_HALF, ROAD_HALF, STREET_START, STREET_END, 0.0, road, 4.0)
    plane("SidewalkE", ROAD_HALF, WALK_OUTER, STREET_START, STREET_END, 0.0, walk, 2.5)
    plane("SidewalkW", -WALK_OUTER, -ROAD_HALF, STREET_START, STREET_END, 0.0, walk, 2.5)
    length = STREET_END - STREET_START
    for side in (-1, 1):
        box(f"Curb{side}", (0.2, length, 0.05), (side * ROAD_HALF, (STREET_START + STREET_END) / 2, 0.025),
            curb, collider=False)
    y = STREET_START + 2
    while y < STREET_END - 2:
        box("LaneDash", (0.12, 3.0, 0.004), (0, y, 0.002), paint, collider=False)
        y += 7
    for cy in (60.0, 150.0, 230.0):
        for i in range(-3, 4):
            box("Zebra", (0.55, 3.2, 0.004), (i * 1.1, cy, 0.003), paint, collider=False)

    # Facades: a continuous row of buildings each side, with shopfronts and neon.
    for side in (-1, 1):
        y = STREET_START - 10
        while y < STREET_END + 10:
            width = rng.uniform(9, 17)
            height = rng.choice([9.6, 12.8, 16.0, 19.2, 25.6])
            depth = 10
            x = side * (WALK_OUTER + depth / 2)
            mat = brick if rng.random() < 0.55 else plaster
            b = box("Building", (depth, width - 0.15, height), (x, y + width / 2, height / 2), mat,
                    uv_scale=3.0, window_uv=24.0)
            face_x = side * (WALK_OUTER - 0.05)
            # Shopfront: lit window strip at street level.
            if rng.random() < 0.65 and not (side == -1 and abs(y + width / 2 - HOME_Y) < 12):
                box("ShopWindow", (0.08, width * 0.6, 2.2), (face_x, y + width / 2, 1.6), shopglow,
                    collider=False)
            if rng.random() < 0.4:
                col = rng.choice(list(neon))
                box("NeonSign", (0.12, rng.uniform(1.6, 3.0), 0.45),
                    (face_x - side * 0.25, y + width * rng.uniform(0.3, 0.7), rng.uniform(3.4, 4.6)),
                    neon[col], collider=False)
            y += width
        # Cap the far ends so the street feels enclosed.
    box("EndBuildingN", (2 * WALK_OUTER + 30, 10, 22), (0, STREET_END + 8, 11), brick, window_uv=24.0)
    box("EndBuildingS", (2 * WALK_OUTER + 30, 10, 18), (0, STREET_START - 8, 9), plaster, window_uv=24.0)

    # 1147 Kestrel: teal door, brass number plate, porch light.
    door_x = -(WALK_OUTER - 0.06)
    door = box("HomeDoor_1147", (0.14, 1.25, 2.3), (door_x, HOME_Y, 1.15), teal)
    skein(door, ("wollstonecraft::HomeDoor", {"address": "1147 Kestrel Ave"}), ("wollstonecraft::StaticCollider", {"shape": "hull"}))
    box("DoorPlate", (0.03, 0.32, 0.12), (door_x + 0.09, HOME_Y + 0.9, 1.85), brass, collider=False)
    box("DoorStep", (0.6, 1.8, 0.12), (door_x + 0.3, HOME_Y, 0.06), curb, collider=False)
    empty("PorchLight", (door_x + 0.5, HOME_Y, 2.7), ("wollstonecraft::StreetLamp", {"intensity": 60000.0, "range": 9.0, "warm": 1.0}))

    # Street lamps, staggered.
    i = 0
    y = STREET_START + 6
    while y < STREET_END - 4:
        side = 1 if i % 2 == 0 else -1
        x = side * (ROAD_HALF + 0.6)
        box("LampPole", (0.16, 0.16, 6.0), (x, y, 3.0), metal)
        box("LampArm", (1.4, 0.1, 0.1), (x - side * 0.65, y, 5.95), metal, collider=False)
        box("LampHead", (0.55, 0.3, 0.12), (x - side * 1.2, y, 5.85), lamp_glass, collider=False)
        empty("LampLight", (x - side * 1.2, y, 5.7),
              ("wollstonecraft::StreetLamp", {"intensity": 380_000.0, "range": 22.0, "warm": 1.0}))
        i += 1
        y += 18

    # Parked cars along both curbs.
    y = STREET_START + 12
    while y < STREET_END - 12:
        if rng.random() < 0.55:
            side = rng.choice([-1, 1])
            x = side * (ROAD_HALF - 1.15)
            paint_m = rng.choice(car_paints)
            box("CarBody", (1.8, 4.3, 0.75), (x, y, 0.62), paint_m)
            box("CarCabin", (1.6, 2.3, 0.6), (x, y - 0.2, 1.28), glass, collider=False)
            for dy in (-1.4, 1.4):
                for dx in (-0.9, 0.9):
                    box("Wheel", (0.25, 0.65, 0.65), (x + dx, y + dy, 0.33), metal, collider=False)
        y += rng.uniform(9, 16)

    # Street furniture.
    for y in (35, 110, 190):
        box("BusShelterRoof", (1.6, 4.0, 0.08), (5.9, y, 2.5), metal, collider=False)
        box("BusShelterBack", (0.06, 4.0, 2.3), (6.7, y, 1.25), glass)
        box("Bench", (0.5, 2.0, 0.45), (6.3, y, 0.25), metal)
    for y in (22, 80, 140, 205, 248):
        side = rng.choice([-1, 1])
        box("Bin", (0.55, 0.55, 0.95), (side * 7.0, y, 0.48), metal)

    empty("PlayerSpawn", (-5.6, 2.0, 0.0), ("wollstonecraft::PlayerSpawn", {"facing_deg": 0.0}))

    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    os.makedirs(os.path.dirname(BLEND), exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=OUT, export_format="GLB", export_extras=True, export_cameras=False,
        export_lights=False, export_yup=True, export_image_format="AUTO",
        export_texcoords=True, export_normals=True, export_tangents=True,
    )
    bpy.ops.wm.save_as_mainfile(filepath=BLEND)
    n = len([o for o in bpy.data.objects])
    print(f"BUILT street: {n} objects -> {os.path.relpath(OUT, ROOT)}")


if __name__ == "__main__":
    build()
