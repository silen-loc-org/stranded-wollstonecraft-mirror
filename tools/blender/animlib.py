"""Pose authoring for the MPFB "mixamo" rig, in character space.

Poses are written as limb *directions* and torso angles, not raw bone
rotations, so they read like a choreography sheet:

    "arm_l": ((1, 0.05, 0.05), (1, -0.05, 0.05))   # upper arm, forearm

Direction tuples are (forward, outward, up). "Outward" is mirrored per side,
so the same numbers on arm_l and arm_r give a symmetric pose. Arm directions
are relative to the chest, leg directions relative to the hips, so a torso
twist carries the limbs with it.

The solver turns each pose into Blender pose-bone quaternions:

    W_bone  = armature-space rotation from the bone's rest pose
    basis   = R_rest^-1 * W_parent^-1 * W_bone * R_rest

These clips are hand-authored stand-ins. The rig uses Mixamo bone names, so
Mixamo / Rokoko / Move.ai clips can replace any of them without code changes:
keep the clip names (see CLIPS) and re-export.
"""
import math

import bpy
from mathutils import Quaternion, Vector

FPS = 30
P = "mixamorig:"

# Character axes in Blender armature space (MPFB humans face -Y, left is +X).
FWD = Vector((0, -1, 0))
LEFT = Vector((1, 0, 0))
UP = Vector((0, 0, 1))

BODY_BONES = [
    "Hips", "Spine", "Spine1", "Spine2", "Neck", "Head",
    "LeftShoulder", "LeftArm", "LeftForeArm", "LeftHand",
    "RightShoulder", "RightArm", "RightForeArm", "RightHand",
    "LeftUpLeg", "LeftLeg", "LeftFoot", "LeftToeBase",
    "RightUpLeg", "RightLeg", "RightFoot", "RightToeBase",
]


def cvec(spec, side=1):
    f, o, u = spec
    v = FWD * f + LEFT * (o * side) + UP * u
    return v.normalized()


def euler(twist=0.0, bend=0.0, side=0.0):
    """Torso-style rotation: twist turns left (+), bend leans forward (+),
    side tilts toward the character's left (+)."""
    q = Quaternion(UP, math.radians(twist))
    q = q @ Quaternion(LEFT, math.radians(bend))
    q = q @ Quaternion(FWD, math.radians(-side))
    return q


def frac(q, t):
    return Quaternion().slerp(q, t)


class Solver:
    def __init__(self, rig):
        self.rig = rig
        self.rest = {}
        self.dir = {}
        for b in rig.data.bones:
            self.rest[b.name] = b.matrix_local.to_quaternion()
            self.dir[b.name] = (b.tail_local - b.head_local).normalized()

    def solve(self, pose):
        """pose dict -> {bone: (basis_quat)} plus hips location."""
        W = {}
        hips_rot = euler(**pose.get("hips_rot", {}))
        W["Hips"] = hips_rot

        spine = euler(**pose.get("spine", {}))
        third = frac(spine, 1 / 3)
        W["Spine"] = W["Hips"] @ third
        W["Spine1"] = W["Spine"] @ third
        W["Spine2"] = W["Spine1"] @ third
        W["Neck"] = W["Spine2"] @ euler(**pose.get("neck", {}))
        W["Head"] = W["Neck"] @ euler(**pose.get("head", {}))

        chest = W["Spine2"]
        for side_name, s in (("Left", 1), ("Right", -1)):
            key = "arm_l" if s == 1 else "arm_r"
            upper, fore = pose.get(key, REST_ARM)
            W[side_name + "Shoulder"] = chest
            W[side_name + "Arm"] = self.aim(side_name + "Arm", chest @ cvec(upper, s))
            W[side_name + "ForeArm"] = self.aim(side_name + "ForeArm", chest @ cvec(fore, s))
            W[side_name + "Hand"] = W[side_name + "ForeArm"]

            key = "leg_l" if s == 1 else "leg_r"
            thigh, shin = pose.get(key, REST_LEG)
            W[side_name + "UpLeg"] = self.aim(side_name + "UpLeg", hips_rot @ cvec(thigh, s))
            W[side_name + "Leg"] = self.aim(side_name + "Leg", hips_rot @ cvec(shin, s))
            if pose.get("feet_flat", True):
                # Keep soles level: only the hips' yaw reaches the feet.
                yaw = Quaternion(UP, math.radians(pose.get("hips_rot", {}).get("twist", 0.0)))
                W[side_name + "Foot"] = yaw
            else:
                W[side_name + "Foot"] = W[side_name + "Leg"]
            W[side_name + "ToeBase"] = W[side_name + "Foot"]

        out = {}
        for short in BODY_BONES:
            name = P + short
            bone = self.rig.data.bones[name]
            parent_w = W.get(bone.parent.name[len(P):], Quaternion()) if bone.parent else Quaternion()
            r = self.rest[name]
            out[name] = r.inverted() @ parent_w.inverted() @ W[short] @ r

        f, l, u = pose.get("hips_loc", (0, 0, 0))
        offset = FWD * f + LEFT * l + UP * u
        hips_loc = self.rest[P + "Hips"].inverted() @ offset
        return out, hips_loc

    def aim(self, short, target_dir):
        return self.dir[P + short].rotation_difference(target_dir)


REST_ARM = ((0.05, 0.2, -1), (0.3, 0.05, -1))
REST_LEG = ((0.0, 0.08, -1), (0.0, 0.04, -1))


def bake_clip(rig, solver, name, keys, loop):
    """keys: list of (time_seconds, pose). Creates one Blender action."""
    action = bpy.data.actions.new(name)
    action.use_fake_user = True
    rig.animation_data_create()
    rig.animation_data.action = action
    prev = {}
    for t, pose in keys:
        frame = 1 + round(t * FPS)
        rots, loc = solver.solve(pose)
        for bone_name, q in rots.items():
            pb = rig.pose.bones[bone_name]
            pb.rotation_mode = "QUATERNION"
            if bone_name in prev and prev[bone_name].dot(q) < 0:
                q = -q
            prev[bone_name] = q
            pb.rotation_quaternion = q
            pb.keyframe_insert("rotation_quaternion", frame=frame)
        hips = rig.pose.bones[P + "Hips"]
        hips.location = loc
        hips.keyframe_insert("location", frame=frame)
    for fc in _fcurves(action):
        for kp in fc.keyframe_points:
            kp.interpolation = "BEZIER"
            kp.easing = "EASE_IN_OUT" if not loop else "AUTO"
    return action


def _fcurves(action):
    # Blender 5.x layered actions keep curves in channelbags.
    if hasattr(action, "layers") and len(action.layers):
        for layer in action.layers:
            for strip in layer.strips:
                for bag in strip.channelbags:
                    yield from bag.fcurves
    elif hasattr(action, "fcurves"):
        yield from action.fcurves


def mix(a, b, t):
    """Linear blend of two pose dicts (for in-betweens)."""
    out = {}
    for k in set(a) | set(b):
        va, vb = a.get(k), b.get(k)
        if va is None or vb is None:
            out[k] = va if vb is None else vb
        elif isinstance(va, dict):
            keys = set(va) | set(vb)
            out[k] = {kk: va.get(kk, 0) * (1 - t) + vb.get(kk, 0) * t for kk in keys}
        elif isinstance(va, bool):
            out[k] = va if t < 0.5 else vb
        elif isinstance(va[0], (int, float)):
            out[k] = tuple(x * (1 - t) + y * t for x, y in zip(va, vb))
        else:
            out[k] = tuple(tuple(x * (1 - t) + y * t for x, y in zip(pa, pb)) for pa, pb in zip(va, vb))
    return out


# --------------------------------------------------------------------------
# Choreography. Arm entries are (upper arm, forearm); leg entries (thigh, shin).
# --------------------------------------------------------------------------

STAND = {
    "arm_l": REST_ARM, "arm_r": REST_ARM,
    "leg_l": REST_LEG, "leg_r": REST_LEG,
}

GUARD = {
    "hips_loc": (0, 0, -0.05),
    "hips_rot": {"twist": 18},
    "spine": {"twist": -12, "bend": 8},
    "head": {"twist": -6, "bend": 6},
    "arm_l": ((0.5, 0.35, -0.75), (0.55, -0.38, 0.75)),
    "arm_r": ((0.25, 0.45, -0.8), (0.45, -0.5, 0.8)),
    "leg_l": ((0.22, 0.12, -1), (0.05, 0.1, -1)),
    "leg_r": ((-0.2, 0.15, -1), (-0.32, 0.1, -1)),
}


def walk_cycle(period, stride, lean, arm_swing, bend_arms):
    keys = []
    for i, phase in enumerate([0, 0.25, 0.5, 0.75, 1.0]):
        s = math.cos(phase * 2 * math.pi)  # +1: left leg forward
        passing = abs(math.sin(phase * 2 * math.pi))
        fore_l = (bend_arms, 0.05, -1) if bend_arms < 0.5 else (bend_arms, -0.05, -0.15)
        keys.append((phase * period, {
            "hips_loc": (0, 0, -0.025 + 0.02 * passing),
            "hips_rot": {"twist": -6 * s},
            "spine": {"twist": 9 * s, "bend": lean},
            "arm_l": ((-arm_swing * s, 0.16, -1), fore_l),
            "arm_r": ((arm_swing * s, 0.16, -1), fore_l),
            "leg_l": ((stride * s, 0.08, -1), (stride * s - 0.45 * max(0.0, -s) - 0.25 * passing, 0.05, -1)),
            "leg_r": ((-stride * s, 0.08, -1), (-stride * s - 0.45 * max(0.0, s) - 0.25 * passing, 0.05, -1)),
        }))
    return keys


def clips():
    jab_out = dict(GUARD, spine={"twist": -22, "bend": 10},
                   arm_l=((1, 0.06, 0.06), (1, -0.04, 0.06)))
    cross_out = dict(GUARD, hips_rot={"twist": -5}, spine={"twist": 30, "bend": 12},
                     arm_r=((1, -0.12, 0.1), (1, -0.08, 0.06)),
                     leg_r=((-0.15, 0.15, -1), (-0.15, 0.1, -1)))
    kick_chamber = dict(GUARD, hips_loc=(0, 0, 0.0), spine={"twist": -10, "bend": -6},
                        leg_r=((0.85, 0.05, 0.15), (0.25, 0.0, -1)), feet_flat=False)
    kick_out = dict(kick_chamber, spine={"twist": -10, "bend": -14},
                    leg_r=((0.95, 0.05, 0.4), (1, 0.0, 0.3)))
    block = dict(GUARD, spine={"twist": -5, "bend": 14}, head={"bend": 18},
                 arm_l=((0.65, 0.3, -0.15), (0.12, -0.3, 1)),
                 arm_r=((0.65, 0.3, -0.15), (0.12, -0.3, 1)))
    grab = dict(GUARD, hips_loc=(0.05, 0, -0.06), spine={"twist": 0, "bend": 15},
                arm_l=((1, 0.25, -0.1), (1, -0.1, -0.05)),
                arm_r=((1, 0.25, -0.1), (1, -0.1, -0.05)))
    load = dict(grab, hips_loc=(0.1, 0, -0.2), hips_rot={"twist": 95},
                spine={"twist": 15, "bend": 30},
                leg_l=((0.1, 0.2, -1), (-0.25, 0.1, -1)),
                leg_r=((0.15, 0.2, -1), (-0.2, 0.1, -1)),
                arm_l=((0.7, 0.4, -0.3), (0.3, -0.8, -0.3)),
                arm_r=((0.9, -0.1, -0.2), (0.2, -0.9, -0.3)))
    throw = dict(load, hips_loc=(0.1, 0, -0.25), hips_rot={"twist": 110},
                 spine={"twist": 30, "bend": 70},
                 arm_l=((0.3, 0.3, -1), (0.2, -0.5, -1)),
                 arm_r=((0.4, -0.2, -1), (0.1, -0.7, -1)))
    wind = dict(GUARD, hips_rot={"twist": 25}, spine={"twist": -40, "bend": 2},
                arm_r=((-0.35, 0.85, -0.25), (0.55, 0.15, 0.6)))
    hook = dict(GUARD, hips_rot={"twist": -15}, spine={"twist": 42, "bend": 12},
                arm_r=((0.75, 0.6, 0.12), (0.35, -0.95, 0.1)))
    hit = dict(GUARD, hips_loc=(-0.05, 0, -0.04), spine={"twist": -15, "bend": -22},
               head={"bend": -28, "twist": 18},
               arm_l=((0.2, 0.7, -0.6), (0.4, 0.3, -0.4)),
               arm_r=((0.1, 0.7, -0.7), (0.3, 0.3, -0.5)))
    stagger = dict(hit, spine={"twist": 5, "bend": 25}, head={"bend": 20},
                   arm_l=REST_ARM, arm_r=REST_ARM)
    fall_mid = dict(hit, hips_loc=(-0.25, 0, -0.45), hips_rot={"bend": -45},
                    leg_l=((0.6, 0.1, -1), (-0.1, 0.05, -1)),
                    leg_r=((0.3, 0.1, -1), (-0.4, 0.05, -1)), feet_flat=False)
    down = {"hips_loc": (-0.55, 0, -0.74), "hips_rot": {"bend": -88, "side": 6},
            "spine": {"bend": -4}, "head": {"bend": 10, "twist": 25},
            "arm_l": ((0.0, 0.8, -0.6), (0.3, 0.6, -0.4)),
            "arm_r": ((0.1, 0.6, -0.8), (0.4, 0.2, -0.7)),
            "leg_l": ((0.0, 0.12, -1), (0.0, 0.1, -1)),
            "leg_r": ((0.15, 0.06, -1), (-0.2, 0.08, -1)), "feet_flat": False}
    sit = {"hips_loc": (-0.3, 0, -0.62), "hips_rot": {"bend": -30},
           "spine": {"bend": 45}, "head": {"bend": 10},
           "arm_l": ((-0.4, 0.4, -1), (0.0, 0.1, -1)),
           "arm_r": ((0.6, 0.3, -0.5), (0.7, -0.2, -0.1)),
           "leg_l": ((0.9, 0.12, 0.2), (0.3, 0.05, -1)),
           "leg_r": ((1, 0.1, 0.0), (0.5, 0.05, -1)), "feet_flat": False}
    crouch = dict(STAND, hips_loc=(0.05, 0, -0.35), spine={"bend": 40},
                  leg_l=((0.8, 0.15, -0.6), (-0.6, 0.1, -1)),
                  leg_r=((0.5, 0.15, -0.8), (-0.8, 0.1, -1)),
                  arm_r=((0.6, 0.3, -1), (0.3, 0.1, -1)))
    taunt_a = dict(STAND, spine={"bend": -10}, head={"bend": -12, "side": 10},
                   arm_l=((0.25, 0.9, -0.15), (0.5, 0.6, 0.35)),
                   arm_r=((0.25, 0.9, -0.15), (0.5, 0.6, 0.35)))
    taunt_b = dict(taunt_a, hips_loc=(0, 0, 0.03), spine={"bend": -16, "twist": 8},
                   head={"bend": -18, "side": -6},
                   arm_l=((0.35, 1, 0.05), (0.4, 0.7, 0.6)),
                   arm_r=((0.35, 1, 0.05), (0.4, 0.7, 0.6)))
    talk_a = dict(STAND, hips_rot={"twist": 6}, spine={"twist": -6, "bend": 3}, head={"bend": -4},
                  arm_r=((0.45, 0.35, -0.6), (0.8, -0.1, 0.35)))
    talk_b = dict(talk_a, spine={"twist": 4, "bend": 5}, head={"bend": 4, "twist": 8},
                  arm_r=((0.55, 0.3, -0.45), (0.9, 0.2, 0.25)))
    idle_a = dict(STAND, spine={"bend": 1})
    idle_b = dict(STAND, hips_loc=(0, 0, 0.005), spine={"bend": -2, "side": 1.5}, head={"twist": 5})
    bounce = dict(GUARD, hips_loc=(0, 0, -0.08))
    # Slip: drop the hips, bend the knees and roll the torso off the line,
    # hands tight to the head.
    slip = dict(block, hips_loc=(0, 0, -0.17), hips_rot={"twist": 8},
                spine={"twist": -10, "bend": 26, "side": 14}, head={"bend": 12, "side": 8},
                leg_l=((0.38, 0.14, -1), (-0.12, 0.1, -1)),
                leg_r=((0.1, 0.16, -1), (-0.38, 0.1, -1)))

    return {
        "Idle": ([(0, idle_a), (1.6, idle_b), (3.2, idle_a)], True),
        "Walk": (walk_cycle(1.0, 0.36, 2, 0.28, 0.25), True),
        "Run": (walk_cycle(0.66, 0.62, 12, 0.6, 0.9), True),
        "FightIdle": ([(0, GUARD), (0.45, bounce), (0.9, GUARD)], True),
        "Jab": ([(0, GUARD), (0.1, jab_out), (0.16, jab_out), (0.36, GUARD)], False),
        "Cross": ([(0, GUARD), (0.14, cross_out), (0.2, cross_out), (0.46, GUARD)], False),
        "Kick": ([(0, GUARD), (0.16, kick_chamber), (0.28, kick_out), (0.38, kick_out),
                  (0.52, kick_chamber), (0.7, GUARD)], False),
        "Throw": ([(0, GUARD), (0.15, grab), (0.4, load), (0.62, throw), (0.8, throw),
                   (1.15, GUARD)], False),
        "Block": ([(0, GUARD), (0.08, block), (0.5, block)], True),
        "Hook": ([(0, GUARD), (0.5, wind), (0.65, wind), (0.82, hook), (0.95, hook),
                  (1.3, GUARD)], False),
        "Hit": ([(0, GUARD), (0.07, hit), (0.2, hit), (0.45, GUARD)], False),
        "Dodge": ([(0, GUARD), (0.07, slip), (0.24, slip), (0.36, GUARD)], False),
        "Stagger": ([(0, GUARD), (0.15, stagger), (0.9, stagger), (1.2, GUARD)], False),
        "Fall": ([(0, hit), (0.25, fall_mid), (0.6, down)], False),
        "Down": ([(0, down), (1.5, dict(down, spine={"bend": -2})), (3.0, down)], True),
        "GetUp": ([(0, down), (0.5, sit), (1.0, crouch), (1.4, STAND)], False),
        "Taunt": ([(0, taunt_a), (0.5, taunt_b), (1.0, taunt_a), (1.6, taunt_a)], True),
        "Talk": ([(0, talk_a), (0.6, talk_b), (1.2, talk_a)], True),
    }


CLIPS = list(clips().keys())


def bake_all(rig):
    solver = Solver(rig)
    made = []
    for name, (keys, loop) in clips().items():
        made.append(bake_clip(rig, solver, name, keys, loop))
    rig.animation_data.action = None
    for pb in rig.pose.bones:
        pb.rotation_quaternion = Quaternion()
        pb.location = Vector()
    return made
