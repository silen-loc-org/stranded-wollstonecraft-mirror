"""Render a pose contact sheet for a built character (QA for animations).

    blender -b art/mara.blend --python tools/blender/preview_poses.py -- out.png
"""
import os
import sys

import bpy
from mathutils import Vector

out = sys.argv[sys.argv.index("--") + 1]
CLIPS = [("Idle", 0.0), ("Walk", 0.25), ("Run", 0.25), ("FightIdle", 0.0), ("Jab", 0.13),
         ("Cross", 0.17), ("Kick", 0.33), ("Throw", 0.7), ("Block", 0.3), ("Hook", 0.6),
         ("Hit", 0.15), ("Down", 0.0), ("GetUp", 0.5), ("Taunt", 0.5), ("Talk", 0.3), ("Fall", 0.25)]

rig = next(o for o in bpy.data.objects if o.type == "ARMATURE")
scene = bpy.context.scene
scene.render.engine = "BLENDER_WORKBENCH"
scene.display.shading.light = "STUDIO"
scene.display.shading.color_type = "MATERIAL"
scene.render.resolution_x, scene.render.resolution_y = 320, 400
scene.render.film_transparent = False
cam_data = bpy.data.cameras.new("cam")
cam = bpy.data.objects.new("cam", cam_data)
scene.collection.objects.link(cam)
scene.camera = cam
cam.location = Vector((2.2, -3.2, 1.25))
direction = Vector((0, 0, 0.85)) - cam.location
cam.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
cam_data.lens = 40

tiles = []
tmp = os.path.join(os.path.dirname(out), "_tiles")
os.makedirs(tmp, exist_ok=True)
for name, t in CLIPS:
    rig.animation_data.action = bpy.data.actions[name]
    if hasattr(rig.animation_data, "action_slot") and rig.animation_data.action_slot is None:
        rig.animation_data.action_slot = bpy.data.actions[name].slots[0]
    scene.frame_set(1 + round(t * 30))
    p = os.path.join(tmp, f"{name}.png")
    scene.render.filepath = p
    bpy.ops.render.render(write_still=True)
    tiles.append((name, p))

# Stitch with Blender's image API (4 x 4 grid).
import numpy as np
w, h = scene.render.resolution_x, scene.render.resolution_y
sheet = np.zeros((h * 4, w * 4, 4), np.float32)
for i, (name, p) in enumerate(tiles):
    img = bpy.data.images.load(p)
    px = np.array(img.pixels[:], np.float32).reshape(h, w, 4)
    r, c = 3 - i // 4, i % 4
    sheet[r * h:(r + 1) * h, c * w:(c + 1) * w] = px
res = bpy.data.images.new("sheet", w * 4, h * 4, alpha=True)
res.pixels.foreach_set(sheet.ravel())
res.filepath_raw = out
res.file_format = "PNG"
res.save()
print("SHEET", out, [n for n, _ in tiles])
