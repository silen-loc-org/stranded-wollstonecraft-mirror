//! Components shared across systems, plus the Skein components that Blender
//! attaches to glTF nodes and materials (type paths are `wollstonecraft::<Name>`).

use avian3d::prelude::*;
use bevy::prelude::*;

// ---------------------------------------------------------------------------
// Gameplay
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct Player;

/// Anyone walking the street who isn't Mara.
#[derive(Component)]
pub struct Npc {
    /// Spawned as an encounter (vs. an ordinary pedestrian). Kept for
    /// debugging / future systems (rival harassers).
    #[allow(dead_code)]
    pub harasser: bool,
}

/// Red "!" over a man who has harassed Mara: a valid opponent. The timer
/// counts how long he has been marked.
#[derive(Component)]
pub struct Marked(pub Timer);

#[derive(Component, Clone, Copy)]
pub struct Health {
    pub hp: f32,
    pub max: f32,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self { hp: max, max }
    }
    pub fn frac(&self) -> f32 {
        (self.hp / self.max).clamp(0.0, 1.0)
    }
}

/// A harasser's nerve. When it breaks, he runs.
#[derive(Component)]
pub struct Courage(pub f32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Move {
    Jab,
    Cross,
    Kick,
    Throw,
    Hook,
    ThugJab,
}

pub struct MoveSpec {
    pub duration: f32,
    pub hit_frame: f32,
    pub reach: f32,
    pub damage: f32,
    /// Forward step speed (m/s) during the wind-up, so a strike carries weight
    /// and momentum instead of planting her dead still.
    pub step: f32,
    pub clip: crate::anim::Clip,
}

impl Move {
    pub fn spec(self) -> MoveSpec {
        use crate::anim::Clip;
        match self {
            Move::Jab => MoveSpec {
                duration: 0.36,
                hit_frame: 0.11,
                reach: 1.25,
                damage: 7.0,
                step: 0.9,
                clip: Clip::Jab,
            },
            Move::Cross => MoveSpec {
                duration: 0.46,
                hit_frame: 0.15,
                reach: 1.3,
                damage: 11.0,
                step: 1.2,
                clip: Clip::Cross,
            },
            Move::Kick => MoveSpec {
                duration: 0.7,
                hit_frame: 0.29,
                reach: 1.75,
                damage: 15.0,
                step: 0.5,
                clip: Clip::Kick,
            },
            Move::Throw => MoveSpec {
                duration: 1.15,
                hit_frame: 0.62,
                reach: 1.0,
                damage: 26.0,
                step: 0.4,
                clip: Clip::Throw,
            },
            Move::Hook => MoveSpec {
                duration: 1.3,
                hit_frame: 0.82,
                reach: 1.45,
                damage: 22.0,
                step: 0.6,
                clip: Clip::Hook,
            },
            Move::ThugJab => MoveSpec {
                duration: 0.45,
                hit_frame: 0.12,
                reach: 1.25,
                damage: 6.0,
                step: 0.6,
                clip: Clip::Jab,
            },
        }
    }
}

/// An attack in progress. `t` runs from 0 to the move's duration; the hit is
/// resolved once, when `t` passes the hit frame.
#[derive(Component)]
pub struct Attack {
    pub kind: Move,
    pub t: f32,
    pub hit_frame: f32,
    pub duration: f32,
    pub resolved: bool,
    /// Player only: a follow-up queued during this move (jab -> cross).
    pub queued: Option<Move>,
}

impl Attack {
    pub fn new(kind: Move) -> Self {
        let s = kind.spec();
        Self {
            kind,
            t: 0.0,
            hit_frame: s.hit_frame,
            duration: s.duration,
            resolved: false,
            queued: None,
        }
    }
}

/// Wind-up warning before a big hook: he glows red. Hitting him while this is
/// active is a counter hit.
#[derive(Component)]
pub struct Telegraph(pub Timer);

#[derive(Component)]
pub struct Blocking;

/// Can't act: staggered, thrown, or getting up.
#[derive(Component)]
pub struct Stunned(pub Timer);

/// Desired planar velocity for kinematic characters, consumed by movement.
#[derive(Component, Default)]
pub struct Mover {
    pub velocity: Vec3,
    /// Yaw the character should turn towards (radians, 0 = +Z).
    pub face: Option<f32>,
}

/// The child entity holding a character's capsule collider.
#[derive(Component)]
pub struct BodyCollider(pub Entity);

/// The red "!" billboard child.
#[derive(Component)]
pub struct MarkerIcon;

/// Red glow light used for telegraphs.
#[derive(Component)]
pub struct TelegraphGlow;

pub const CAPSULE_RADIUS: f32 = 0.28;
pub const CAPSULE_LENGTH: f32 = 1.1;
pub const CAPSULE_CENTER: f32 = 0.85;

#[derive(PhysicsLayer, Clone, Copy, Debug, Default)]
pub enum Layer {
    #[default]
    World,
    Ground,
    Character,
    Ragdoll,
}

pub fn yaw_of(dir: Vec3) -> f32 {
    f32::atan2(dir.x, dir.z)
}

pub fn forward_of(t: &Transform) -> Vec3 {
    t.rotation * Vec3::Z
}

// ---------------------------------------------------------------------------
// Skein components (authored in Blender, stored in glTF extras)
// ---------------------------------------------------------------------------

#[derive(Component, Reflect, Default, Debug)]
#[reflect(Component, Default)]
#[type_path = "wollstonecraft"]
pub struct StaticCollider {
    pub shape: String,
}

#[derive(Component, Reflect, Default, Debug)]
#[reflect(Component, Default)]
#[type_path = "wollstonecraft"]
pub struct StreetLamp {
    pub intensity: f32,
    pub range: f32,
    pub warm: f32,
}

#[derive(Component, Reflect, Default, Debug)]
#[reflect(Component, Default)]
#[type_path = "wollstonecraft"]
pub struct HomeDoor {
    pub address: String,
}

#[derive(Component, Reflect, Default, Debug)]
#[reflect(Component, Default)]
#[type_path = "wollstonecraft"]
pub struct PlayerSpawn {
    pub facing_deg: f32,
}

#[derive(Component, Reflect, Default, Debug)]
#[reflect(Component, Default)]
#[type_path = "wollstonecraft"]
pub struct WetSurface {
    pub wetness: f32,
    pub puddles: f32,
}

#[derive(Component, Reflect, Default, Debug)]
#[reflect(Component, Default)]
#[type_path = "wollstonecraft"]
pub struct SkinSurface {
    pub subsurface: f32,
    pub rim: f32,
}

#[derive(Component, Reflect, Default, Debug)]
#[reflect(Component, Default)]
#[type_path = "wollstonecraft"]
pub struct HairSurface {
    pub shift: f32,
    pub highlight: f32,
    pub tint: Vec<f32>,
}

// ---------------------------------------------------------------------------
// Small deterministic RNG (xorshift64*), seeded from --seed.
// ---------------------------------------------------------------------------

#[derive(Resource)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next_u64() % items.len() as u64) as usize]
    }
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

/// Someone says something (subtitle + speech bubble).
#[derive(Message, Clone)]
pub struct Say {
    pub who: Entity,
    pub text: String,
    pub harasser: bool,
}

/// Floating text at a world position ("COUNTER!", "+15").
#[derive(Message, Clone)]
pub struct Popup {
    pub at: Vec3,
    pub text: String,
    pub color: Color,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    Whistle,
    Hit,
    Swing,
    Block,
    BodyFall,
    Cheer,
    Footstep,
    Door,
}
