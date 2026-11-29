//! Knockouts go limp: the skeleton is handed from the animation player to a
//! chain of Avian capsules joined with spherical joints, and each frame the
//! bones are posed from the bodies.

use std::collections::{HashMap, HashSet};

use avian3d::prelude::*;
use bevy::{math::Affine3A, prelude::*, transform::TransformSystems};

use crate::{
    anim::{Anim, Skeleton},
    components::{BodyCollider, Layer, Mover},
};

#[derive(Message, Clone, Copy)]
pub struct MakeRagdoll {
    pub root: Entity,
    pub impulse: Vec3,
}

/// A physics body or joint belonging to a ragdolled character.
#[derive(Component)]
pub struct RagdollPart {
    pub owner: Entity,
}

#[derive(Component)]
pub struct Ragdoll {
    /// (bone, body, body-space offset of the bone)
    links: Vec<(Entity, Entity, Affine3A)>,
    skeleton: HashSet<Entity>,
}

/// (bone, end bone or "" for a fixed length, capsule radius, parent segment)
const SEGMENTS: [(&str, &str, f32, &str); 11] = [
    ("Hips", "Spine1", 0.14, ""),
    ("Spine1", "Neck", 0.15, "Hips"),
    ("Head", "", 0.1, "Spine1"),
    ("LeftArm", "LeftForeArm", 0.055, "Spine1"),
    ("LeftForeArm", "LeftHand", 0.05, "LeftArm"),
    ("RightArm", "RightForeArm", 0.055, "Spine1"),
    ("RightForeArm", "RightHand", 0.05, "RightArm"),
    ("LeftUpLeg", "LeftLeg", 0.08, "Hips"),
    ("LeftLeg", "LeftFoot", 0.065, "LeftUpLeg"),
    ("RightUpLeg", "RightLeg", 0.08, "Hips"),
    ("RightLeg", "RightFoot", 0.065, "RightUpLeg"),
];

fn make_ragdolls(
    mut commands: Commands,
    mut events: MessageReader<MakeRagdoll>,
    mut chars: Query<(&Skeleton, &mut Anim, Option<&BodyCollider>)>,
    globals: Query<&GlobalTransform>,
) {
    for ev in events.read() {
        let Ok((skeleton, mut anim, body_collider)) = chars.get_mut(ev.root) else {
            continue;
        };
        anim.frozen = true;
        if let Some(bc) = body_collider {
            commands.entity(bc.0).despawn();
        }
        commands
            .entity(ev.root)
            .remove::<(BodyCollider, Mover, RigidBody)>();

        let mut bodies: HashMap<&str, (Entity, Vec3)> = HashMap::new();
        let mut links = Vec::new();
        for (bone, end_bone, radius, parent) in SEGMENTS {
            let Some(be) = skeleton.bone(bone) else {
                continue;
            };
            let Ok(g) = globals.get(be) else { continue };
            let start = g.translation();
            let end = if end_bone.is_empty() {
                g.transform_point(Vec3::Y * 0.2)
            } else {
                skeleton
                    .bone(end_bone)
                    .and_then(|e| globals.get(e).ok())
                    .map(|g| g.translation())
                    .unwrap_or(start + Vec3::Y * 0.2)
            };
            let seg = end - start;
            let len = seg.length().max(0.05);
            let rot = Quat::from_rotation_arc(Vec3::Y, seg / len);
            let body_tf = Transform::from_translation((start + end) * 0.5).with_rotation(rot);
            let body = commands
                .spawn((
                    RagdollPart { owner: ev.root },
                    RigidBody::Dynamic,
                    Collider::capsule(radius, (len - 2.0 * radius).max(0.02)),
                    CollisionLayers::new(
                        Layer::Ragdoll,
                        [Layer::World, Layer::Ground, Layer::Character],
                    ),
                    LinearVelocity(ev.impulse),
                    AngularDamping(2.0),
                    LinearDamping(0.3),
                    body_tf,
                ))
                .id();
            let offset = body_tf.compute_affine().inverse() * g.affine();
            links.push((be, body, offset));
            if let Some((parent_body, _)) = bodies.get(parent) {
                let mut joint = SphericalJoint::new(*parent_body, body).with_anchor(start);
                joint.swing_limit = Some(AngleLimit::new(-1.2, 1.2));
                joint.twist_limit = Some(AngleLimit::new(-0.6, 0.6));
                commands.spawn((RagdollPart { owner: ev.root }, joint));
            }
            bodies.insert(bone, (body, start));
        }
        commands.entity(ev.root).insert(Ragdoll {
            links,
            skeleton: skeleton.bones.values().copied().collect(),
        });
    }
}

/// Pose bones from their bodies. Bone locals are solved against their
/// parent's *new* global, walking up through unsimulated bones (Spine, Neck,
/// shoulders) whose local transforms stay as animated.
fn drive_ragdolls(
    ragdolls: Query<&Ragdoll>,
    bodies: Query<&Transform, (With<RagdollPart>, Without<ChildOf>)>,
    mut bones: Query<&mut Transform, (With<ChildOf>, Without<RagdollPart>)>,
    parents: Query<&ChildOf>,
    globals: Query<&GlobalTransform>,
) {
    for ragdoll in &ragdolls {
        let mapped: HashMap<Entity, Affine3A> = ragdoll
            .links
            .iter()
            .filter_map(|(bone, body, offset)| {
                bodies
                    .get(*body)
                    .ok()
                    .map(|bt| (*bone, bt.compute_affine() * *offset))
            })
            .collect();
        let mut updates = Vec::new();
        let mut cache = HashMap::new();
        for (bone, _, _) in &ragdoll.links {
            let Some(g) = mapped.get(bone).copied() else {
                continue;
            };
            let Ok(parent) = parents.get(*bone) else {
                continue;
            };
            let pg = new_global(
                parent.parent(),
                &mapped,
                &ragdoll.skeleton,
                &mut cache,
                &bones,
                &parents,
                &globals,
            );
            updates.push((*bone, pg.inverse() * g));
        }
        for (bone, local) in updates {
            if let Ok(mut t) = bones.get_mut(bone) {
                let (s, r, tr) = local.to_scale_rotation_translation();
                *t = Transform {
                    translation: tr,
                    rotation: r,
                    scale: s,
                };
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn new_global(
    e: Entity,
    mapped: &HashMap<Entity, Affine3A>,
    skeleton: &HashSet<Entity>,
    cache: &mut HashMap<Entity, Affine3A>,
    bones: &Query<&mut Transform, (With<ChildOf>, Without<RagdollPart>)>,
    parents: &Query<&ChildOf>,
    globals: &Query<&GlobalTransform>,
) -> Affine3A {
    if let Some(g) = mapped.get(&e).or_else(|| cache.get(&e)) {
        return *g;
    }
    let fallback = || globals.get(e).map(|g| g.affine()).unwrap_or_default();
    let g = if skeleton.contains(&e) {
        match (parents.get(e), bones.get(e)) {
            (Ok(p), Ok(local)) => {
                let local = local.compute_affine();
                new_global(p.parent(), mapped, skeleton, cache, bones, parents, globals) * local
            }
            _ => fallback(),
        }
    } else {
        fallback()
    };
    cache.insert(e, g);
    g
}

fn cleanup_parts(mut commands: Commands, parts: Query<(Entity, &RagdollPart)>, owners: Query<()>) {
    for (e, part) in &parts {
        if owners.get(part.owner).is_err() {
            commands.entity(e).despawn();
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_message::<MakeRagdoll>()
        .add_systems(Update, (make_ragdolls, cleanup_parts))
        .add_systems(
            PostUpdate,
            drive_ragdolls
                .after(bevy::app::AnimationSystems)
                .after(PhysicsSystems::Writeback)
                .before(TransformSystems::Propagate),
        );
}
