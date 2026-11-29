"""Build every character for Wollstonecraft, headless.

    blender -b --python tools/blender/build_characters.py [-- --only mara]

Per character:
  1. MPFB generates the body from macro sliders (gender, age, muscle, ...).
  2. MPFB fits its "mixamo" rig (Mixamo bone names, so mocap drops in).
  3. Clothes are painted onto the body by bone region and pushed out a few
     millimetres, eyes are added, and Mara gets hair cards.
  4. The fight / locomotion clips from animlib are baked as actions.
  5. Materials carry Skein components (wollstonecraft::SkinSurface, wollstonecraft::HairSurface) so
     Bevy swaps in the custom WGSL materials at load time.
  6. Export to assets/models/<name>.glb, and save art/<name>.blend for
     hand-editing in Blender (with the Skein and MPFB add-ons).
"""
import math
import os
import random
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import animlib  # noqa: E402

from bl_ext.blender_org.mpfb.services.humanservice import HumanService  # noqa: E402
from bl_ext.blender_org.mpfb.services.targetservice import TargetService  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
MODELS = os.path.join(ROOT, "assets", "models")
TEXTURES = os.path.join(ROOT, "assets", "textures")
ART = os.path.join(ROOT, "art")
P = animlib.P

# Region -> bone list. A face goes to the region of its dominant bone.
REGIONS = {
    "shoes": ["LeftFoot", "LeftToeBase", "RightFoot", "RightToeBase"],
    "pants": ["Hips", "LeftUpLeg", "LeftLeg", "RightUpLeg", "RightLeg"],
    "top": ["Spine", "Spine1", "Spine2", "LeftShoulder", "RightShoulder",
            "LeftArm", "RightArm", "LeftForeArm", "RightForeArm"],
}
# Garments are the body surface, smoothed (hides anatomy: nipples, toes,
# groin) and pushed out along the normal. (smoothing passes, inflate metres)
GARMENT = {"shoes": (45, 0.017), "pants": (6, 0.006), "top": (14, 0.011)}

CHARACTERS = {
    "mara": dict(
        macro=dict(gender=0.0, age=0.45, muscle=0.68, weight=0.42, height=0.55,
                   proportions=0.7, cupsize=0.45, firmness=0.6,
                   race=dict(caucasian=0.35, african=0.25, asian=0.4)),
        skin=(0.62, 0.45, 0.36), top=(0.07, 0.24, 0.26), top_rough=0.35,
        pants=(0.08, 0.09, 0.13), shoes=(0.82, 0.82, 0.8), hair=(0.09, 0.05, 0.035),
        hair_cards=dict(count=420, length=0.24, bangs=0.08), short_hair=False),
    "man_a": dict(  # stocky
        macro=dict(gender=1.0, age=0.55, muscle=0.55, weight=0.75, height=0.5,
                   proportions=0.5, race=dict(caucasian=0.7, african=0.1, asian=0.2)),
        skin=(0.7, 0.52, 0.42), top=(0.32, 0.06, 0.06), top_rough=0.8,
        pants=(0.17, 0.16, 0.14), shoes=(0.05, 0.05, 0.05), hair=(0.12, 0.09, 0.06),
        hair_cards=None, short_hair=True),
    "man_b": dict(  # lanky
        macro=dict(gender=1.0, age=0.4, muscle=0.4, weight=0.35, height=0.8,
                   proportions=0.6, race=dict(caucasian=0.2, african=0.7, asian=0.1)),
        skin=(0.36, 0.23, 0.16), top=(0.42, 0.3, 0.05), top_rough=0.85,
        pants=(0.05, 0.07, 0.14), shoes=(0.75, 0.75, 0.75), hair=(0.03, 0.025, 0.02),
        hair_cards=None, short_hair=True),
    "man_c": dict(  # average
        macro=dict(gender=1.0, age=0.5, muscle=0.6, weight=0.5, height=0.6,
                   proportions=0.5, race=dict(caucasian=0.3, african=0.1, asian=0.6)),
        skin=(0.66, 0.5, 0.38), top=(0.22, 0.26, 0.16), top_rough=0.9,
        pants=(0.06, 0.07, 0.09), shoes=(0.2, 0.12, 0.08), hair=(0.04, 0.035, 0.03),
        hair_cards=None, short_hair=True),
    "woman_a": dict(
        macro=dict(gender=0.0, age=0.6, muscle=0.45, weight=0.55, height=0.45,
                   proportions=0.5, race=dict(caucasian=0.6, african=0.2, asian=0.2)),
        skin=(0.72, 0.56, 0.46), top=(0.32, 0.06, 0.1), top_rough=0.7,
        pants=(0.1, 0.1, 0.11), shoes=(0.08, 0.06, 0.05), hair=(0.45, 0.3, 0.17),
        hair_cards=dict(count=360, length=0.16, bangs=0.06), short_hair=False),
    "woman_b": dict(
        macro=dict(gender=0.1, age=0.35, muscle=0.5, weight=0.4, height=0.6,
                   proportions=0.6, race=dict(caucasian=0.1, african=0.8, asian=0.1)),
        skin=(0.42, 0.27, 0.19), top=(0.1, 0.24, 0.19), top_rough=0.6,
        pants=(0.2, 0.22, 0.3), shoes=(0.9, 0.9, 0.9), hair=(0.02, 0.015, 0.012),
        hair_cards=dict(count=380, length=0.12, bangs=0.05), short_hair=False),
}


def clear_scene():
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)
    for coll in (bpy.data.meshes, bpy.data.armatures, bpy.data.materials,
                 bpy.data.actions, bpy.data.images):
        for item in list(coll):
            coll.remove(item)


def make_material(name, color, rough, skein=None, metallic=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*color, 1)
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Metallic"].default_value = metallic
    m.diffuse_color = (*color, 1)  # viewport / workbench preview colour
    if skein:
        m["skein"] = skein
    return m


def hair_texture():
    """Strand mask: RGB = slight strand variation, A = card coverage."""
    path = os.path.join(TEXTURES, "hair_strands.png")
    w, h = 256, 512
    rng = np.random.default_rng(7)
    img = np.zeros((h, w, 4), np.float32)
    v = np.linspace(0, 1, h)[:, None]           # 0 = root (bottom row in Blender), 1 = tip
    for _ in range(140):
        x = rng.uniform(0, w)
        width = rng.uniform(1.2, 3.2)
        end = rng.uniform(0.55, 1.0)
        wobble = rng.uniform(0, 6.28)
        xs = x + 3 * np.sin(v * 6 + wobble)
        cols = np.arange(w)[None, :]
        d = np.abs(cols - xs)
        strand = np.clip(1 - d / width, 0, 1) * (v < end)
        taper = np.clip((end - v) / 0.25, 0, 1)
        img[..., 3] = np.maximum(img[..., 3], strand * taper)
        img[..., 0] = np.maximum(img[..., 0], strand * rng.uniform(0.75, 1.0))
    edge = np.clip(np.minimum(np.arange(w), w - 1 - np.arange(w)) / 24, 0, 1)[None, :]
    img[..., 3] *= edge
    img[..., 1] = img[..., 0]
    img[..., 2] = img[..., 0]
    image = bpy.data.images.new("hair_strands", w, h, alpha=True)
    image.pixels.foreach_set(img.ravel())
    image.filepath_raw = path
    image.file_format = "PNG"
    image.save()
    return image


def bake_shape_keys(obj):
    if obj.data.shape_keys is None:
        return
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.shape_key_remove(all=True, apply_mix=True)


def group_centroid(obj, group_name):
    gi = obj.vertex_groups[group_name].index
    pts = [obj.data.vertices[v.index].co for v in obj.data.vertices
           if any(g.group == gi and g.weight > 0.5 for g in v.groups)]
    c = sum(pts, Vector()) / len(pts)
    radius = max((p - c).length for p in pts)
    return c, radius


def delete_helpers(obj):
    body = obj.vertex_groups["body"].index
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    deform = bm.verts.layers.deform.verify()
    doomed = [v for v in bm.verts if body not in v[deform] or v[deform][body] < 0.5]
    bmesh.ops.delete(bm, geom=doomed, context="VERTS")
    bm.to_mesh(obj.data)
    bm.free()
    for m in list(obj.modifiers):
        if m.type == "MASK":
            obj.modifiers.remove(m)
    keep = {P + b for b in animlib.BODY_BONES} | {g.name for g in obj.vertex_groups if g.name.startswith(P)}
    keep.add("scalp")
    for g in list(obj.vertex_groups):
        if g.name not in keep:
            obj.vertex_groups.remove(g)


def dominant_bones(obj):
    names = {g.index: g.name for g in obj.vertex_groups}
    dom = []
    for v in obj.data.vertices:
        best, bw = None, 0.0
        for g in v.groups:
            n = names[g.group]
            if n.startswith(P) and g.weight > bw:
                best, bw = n[len(P):], g.weight
        dom.append(best)
    return dom


def paint_clothes(obj, spec):
    mats = {
        "skin": make_material("Skin", spec["skin"], 0.5, [{"wollstonecraft::SkinSurface": {"subsurface": 0.6, "rim": 0.35}}]),
        "top": make_material("Top", spec["top"], spec["top_rough"]),
        "pants": make_material("Pants", spec["pants"], 0.85),
        "shoes": make_material("Shoes", spec["shoes"], 0.55),
        "scalp": make_material("ScalpHair", spec["hair"], 0.6) if spec["short_hair"]
        else make_material("Scalp", tuple(c * 1.2 for c in spec["hair"]), 0.7),
    }
    order = ["skin", "top", "pants", "shoes", "scalp"]
    for k in order:
        obj.data.materials.append(mats[k])
    dom = dominant_bones(obj)
    region_of = {}
    for region, bones in REGIONS.items():
        for b in bones:
            region_of[b] = region
    scalp_gi = obj.vertex_groups["scalp"].index
    scalp = {v.index for v in obj.data.vertices if any(g.group == scalp_gi and g.weight > 0.5 for g in v.groups)}

    vert_regions = [set() for _ in obj.data.vertices]
    for poly in obj.data.polygons:
        votes = {}
        for vi in poly.vertices:
            r = region_of.get(dom[vi], "skin")
            votes[r] = votes.get(r, 0) + 1
        region = max(votes, key=votes.get)
        if all(vi in scalp for vi in poly.vertices):
            region = "scalp"
        # Bare hands: forearm faces near the wrist stay sleeves, hands are skin.
        poly.material_index = order.index(region)
        for vi in poly.vertices:
            vert_regions[vi].add(region)

    # Smooth each garment's interior vertices, then inflate it, so it reads as
    # fabric over the body (with a natural cuff where it meets skin).
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.verts.ensure_lookup_table()
    for region, (passes, push) in GARMENT.items():
        verts = [bm.verts[i] for i, regs in enumerate(vert_regions) if regs == {region}]
        for _ in range(passes):
            bmesh.ops.smooth_vert(bm, verts=verts, factor=0.6,
                                  use_axis_x=True, use_axis_y=True, use_axis_z=True)
        bm.normal_update()
        for v in verts:
            v.co += v.normal * push
    bm.to_mesh(obj.data)
    bm.free()
    return mats


def add_eyes(obj, rig, eyes):
    head_gi = obj.vertex_groups[P + "Head"].index
    eye_mat = make_material("Eyes", (0.03, 0.025, 0.02), 0.08)
    sclera = make_material("Sclera", (0.75, 0.72, 0.68), 0.15)
    parts = []
    for centre, radius in eyes:
        bpy.ops.mesh.primitive_uv_sphere_add(segments=16, ring_count=10, radius=radius * 0.92,
                                             location=centre)
        s = bpy.context.active_object
        s.data.materials.append(sclera)
        s.data.materials.append(eye_mat)
        for poly in s.data.polygons:
            # Front cap (facing -Y) is the iris.
            if (poly.center.y) < -radius * 0.55:
                poly.material_index = 1
        parts.append(s)
    return parts, (eye_mat, sclera)


def hair_cards(obj, spec, rng, brow_z):
    """Hair cards rooted on the scalp, draped under gravity around a head sphere."""
    hc = spec["hair_cards"]
    gi = obj.vertex_groups["scalp"].index
    roots = [(v.co.copy(), v.normal.copy()) for v in obj.data.vertices
             if any(g.group == gi and g.weight > 0.5 for g in v.groups)]
    head_pts = [r[0] for r in roots]
    centre = sum(head_pts, Vector()) / len(head_pts)
    centre.z -= 0.05
    radius = max((p - centre).length for p in head_pts) + 0.006
    front_y = min(p.y for p in head_pts)

    bm = bmesh.new()
    uv = bm.loops.layers.uv.new("UVMap")
    segs = 6
    for _ in range(hc["count"]):
        root, normal = roots[rng.randrange(len(roots))]
        frontness = (root.y - front_y) / 0.18   # 0 at forehead, ~1 at back
        length = hc["bangs"] + (hc["length"] - hc["bangs"]) * min(1, max(0, frontness * 1.3))
        length *= rng.uniform(0.8, 1.1)
        width = rng.uniform(0.018, 0.03)
        side = normal.cross(Vector((0, 0, 1)))
        if side.length < 1e-3:
            side = Vector((1, 0, 0))
        side.normalize()
        pts = []
        p = root + normal * 0.004
        if frontness < 0.22:
            # Bangs: sweep forward/down and stop above the brows.
            d = (normal * 0.5 + Vector((0, -0.35, -1))).normalized()
            length = min(length, max(0.02, root.z - brow_z))
        else:
            d = (normal * 0.3 + Vector((0, 0.3, -1))).normalized()
        step = length / segs
        for s in range(segs + 1):
            pts.append(p.copy())
            d = (d + Vector((0, 0.04, -0.6))).normalized()
            p = p + d * step
            off = p - centre
            if off.length < radius + 0.004 * s:
                p = centre + off.normalized() * (radius + 0.004 * s)
        row_l, row_r = [], []
        for s, q in enumerate(pts):
            w = width * (1 - 0.5 * s / segs)
            row_l.append(bm.verts.new(q - side * w / 2))
            row_r.append(bm.verts.new(q + side * w / 2))
        for s in range(segs):
            f = bm.faces.new((row_l[s], row_r[s], row_r[s + 1], row_l[s + 1]))
            vs = (s / segs, s / segs, (s + 1) / segs, (s + 1) / segs)
            us = (0, 1, 1, 0)
            for loop, uu, vv in zip(f.loops, us, vs):
                loop[uv].uv = (uu, vv)
    me = bpy.data.meshes.new("HairCards")
    bm.to_mesh(me)
    bm.free()
    hair = bpy.data.objects.new("HairCards", me)
    bpy.context.collection.objects.link(hair)

    mat = bpy.data.materials.new("Hair")
    mat.use_nodes = True
    mat.diffuse_color = (*spec["hair"], 1)
    nt = mat.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = bpy.data.images.get("hair_strands") or hair_texture()
    # Strands are greyscale; Bevy multiplies in the tint from wollstonecraft::HairSurface.
    nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
    nt.links.new(tex.outputs["Alpha"], bsdf.inputs["Alpha"])
    bsdf.inputs["Roughness"].default_value = 0.45
    mat["skein"] = [{"wollstonecraft::HairSurface": {"shift": 0.08, "highlight": 0.6,
                                         "tint": [*spec["hair"]]}}]
    hair.data.materials.append(mat)
    return hair


def build(name, spec):
    clear_scene()
    rng = random.Random(name)
    macro = TargetService.get_default_macro_info_dict()
    for k, v in spec["macro"].items():
        if k == "race":
            macro["race"] = dict(v)
        else:
            macro[k] = v
    body = HumanService.create_human(scale=0.1, macro_detail_dict=macro, detailed_helpers=True)
    rig = HumanService.add_builtin_rig(body, "mixamo")
    rig.name = rig.data.name = name
    bake_shape_keys(body)
    eyes = [group_centroid(body, "helper-l-eye"), group_centroid(body, "helper-r-eye")]
    delete_helpers(body)
    body.name = body.data.name = name + "_body"
    paint_clothes(body, spec)

    parts, _ = add_eyes(body, rig, eyes)
    if spec["hair_cards"]:
        brow_z = max(c.z for c, _ in eyes) + 0.03
        parts.append(hair_cards(body, spec, rng, brow_z))
    head = P + "Head"
    for part in parts:
        vg = part.vertex_groups.new(name=head)
        vg.add(list(range(len(part.data.vertices))), 1.0, "REPLACE")
    bpy.ops.object.select_all(action="DESELECT")
    for part in parts:
        part.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = body
    bpy.ops.object.join()
    body.data.update()

    animlib.bake_all(rig)

    # Smooth shading for the body (MPFB ships flat by default in some builds).
    for poly in body.data.polygons:
        poly.use_smooth = True

    os.makedirs(MODELS, exist_ok=True)
    os.makedirs(ART, exist_ok=True)
    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    body.select_set(True)
    out = os.path.join(MODELS, name + ".glb")
    bpy.ops.export_scene.gltf(
        filepath=out, export_format="GLB", use_selection=True,
        export_extras=True, export_animations=True, export_animation_mode="ACTIONS",
        export_skins=True, export_def_bones=False, export_force_sampling=True,
        export_frame_step=1, export_optimize_animation_size=False,
        export_yup=True, export_apply=False, export_cameras=False, export_lights=False,
        export_image_format="AUTO",
    )
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(ART, name + ".blend"))
    tris = sum(len(p.vertices) - 2 for p in body.data.polygons)
    print(f"BUILT {name}: {len(body.data.vertices)} verts, {tris} tris, "
          f"{len(animlib.CLIPS)} clips -> {os.path.relpath(out, ROOT)}")


def main():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    only = argv[argv.index("--only") + 1].split(",") if "--only" in argv else list(CHARACTERS)
    os.makedirs(TEXTURES, exist_ok=True)
    for name in only:
        build(name, CHARACTERS[name])


if __name__ == "__main__":
    main()
