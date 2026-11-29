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

/// Buttons that go through the input buffer (see `input.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Press {
    Jab,
    Kick,
    Throw,
    Dodge,
    Confront,
    Start,
}

impl Press {
    /// The move this button starts when nothing is chaining.
    pub fn base_move(self) -> Option<Move> {
        match self {
            Press::Jab => Some(Move::Jab),
            Press::Kick => Some(Move::Kick),
            Press::Throw => Some(Move::Throw),
            _ => None,
        }
    }
}

/// One row of the move table. Every move runs startup → active → recovery.
/// All times are in seconds.
pub struct MoveSpec {
    /// Wind-up before the strike can connect.
    pub startup: f32,
    /// Window in which it connects (checked every tick).
    pub active: f32,
    /// Coming back to guard.
    pub recovery: f32,
    /// After contact (a hit or a block), how long until the next strike can
    /// cancel the rest of this one.
    pub cancel_on_hit: f32,
    /// On a whiff, how far into the move the next strike can cancel it.
    pub cancel_on_whiff: f32,
    /// How far into recovery a block or a dodge can cancel it.
    pub defend_cancel: f32,
    /// Which press chains into which move inside the cancel window. Presses
    /// not listed here wait for the move to end.
    pub chains: &'static [(Press, Move)],
    pub reach: f32,
    pub damage: f32,
    /// Forward step speed (m/s) during startup and active, so a strike
    /// carries weight and momentum instead of planting her dead still.
    pub step: f32,
    /// Push (m/s) given to whoever it hits.
    pub knockback: f32,
    pub clip: crate::anim::Clip,
}

impl MoveSpec {
    pub fn duration(&self) -> f32 {
        self.startup + self.active + self.recovery
    }
}

const NEVER: f32 = f32::INFINITY;

/// The move table. Tune feel here; the code only reads these numbers.
const JAB: MoveSpec = MoveSpec {
    startup: 0.10,
    active: 0.05,
    recovery: 0.21,
    cancel_on_hit: 0.05,
    cancel_on_whiff: 0.24,
    defend_cancel: 0.0,
    chains: &[
        (Press::Jab, Move::Cross),
        (Press::Kick, Move::Kick),
        (Press::Throw, Move::Throw),
    ],
    reach: 1.25,
    damage: 7.0,
    step: 0.9,
    knockback: 1.6,
    clip: crate::anim::Clip::Jab,
};
const CROSS: MoveSpec = MoveSpec {
    startup: 0.13,
    active: 0.05,
    recovery: 0.28,
    cancel_on_hit: 0.07,
    cancel_on_whiff: 0.32,
    defend_cancel: 0.03,
    chains: &[
        (Press::Jab, Move::Jab),
        (Press::Kick, Move::Kick),
        (Press::Throw, Move::Throw),
    ],
    reach: 1.3,
    damage: 11.0,
    step: 1.2,
    knockback: 2.4,
    clip: crate::anim::Clip::Cross,
};
const KICK: MoveSpec = MoveSpec {
    startup: 0.26,
    active: 0.07,
    recovery: 0.37,
    cancel_on_hit: 0.12,
    cancel_on_whiff: 0.55,
    defend_cancel: 0.08,
    chains: &[(Press::Jab, Move::Jab)],
    reach: 1.75,
    damage: 15.0,
    step: 0.5,
    knockback: 3.2,
    clip: crate::anim::Clip::Kick,
};
const THROW: MoveSpec = MoveSpec {
    startup: 0.58,
    active: 0.06,
    recovery: 0.51,
    cancel_on_hit: NEVER,
    cancel_on_whiff: NEVER,
    defend_cancel: 0.2,
    chains: &[],
    reach: 1.0,
    damage: 26.0,
    step: 0.4,
    knockback: 0.0,
    clip: crate::anim::Clip::Throw,
};
const HOOK: MoveSpec = MoveSpec {
    startup: 0.80,
    active: 0.06,
    recovery: 0.44,
    cancel_on_hit: NEVER,
    cancel_on_whiff: NEVER,
    defend_cancel: NEVER,
    chains: &[],
    reach: 1.45,
    damage: 22.0,
    step: 0.6,
    knockback: 3.0,
    clip: crate::anim::Clip::Hook,
};
const THUG_JAB: MoveSpec = MoveSpec {
    startup: 0.11,
    active: 0.05,
    recovery: 0.29,
    cancel_on_hit: NEVER,
    cancel_on_whiff: NEVER,
    defend_cancel: NEVER,
    chains: &[],
    reach: 1.25,
    damage: 6.0,
    step: 0.6,
    knockback: 1.4,
    clip: crate::anim::Clip::Jab,
};

impl Move {
    pub fn spec(self) -> &'static MoveSpec {
        match self {
            Move::Jab => &JAB,
            Move::Cross => &CROSS,
            Move::Kick => &KICK,
            Move::Throw => &THROW,
            Move::Hook => &HOOK,
            Move::ThugJab => &THUG_JAB,
        }
    }
}

/// Mara's dodge: a quick step out of the way with a short invulnerable window.
pub struct DodgeSpec {
    pub duration: f32,
    /// Speed at the start; it falls off linearly to 0 (distance = speed × duration / 2).
    pub speed: f32,
    /// Hits that would land in this window miss.
    pub invulnerable: (f32, f32),
    /// From here a strike can cancel the rest of the dodge.
    pub attack_cancel: f32,
    /// Slipping his hook leaves him open this long.
    pub punish_window: f32,
}

pub const DODGE: DodgeSpec = DodgeSpec {
    duration: 0.36,
    speed: 6.0,
    invulnerable: (0.02, 0.26),
    attack_cancel: 0.24,
    punish_window: 0.7,
};

/// Hit feedback, in seconds of real time.
pub struct FeelSpec {
    /// Hitstop grows from `min` (lightest hit) to `max` (heaviest).
    pub hitstop_min: f32,
    pub hitstop_max: f32,
    /// Damage at which hitstop and shake reach their maximum.
    pub heavy_damage: f32,
    /// Knockback decay rate (1/s).
    pub push_decay: f32,
    /// Getting hit interrupts Mara's move and stuns her this long.
    pub player_hitstun: f32,
}

pub const FEEL: FeelSpec = FeelSpec {
    hitstop_min: 0.05,
    hitstop_max: 0.08,
    heavy_damage: 26.0,
    push_decay: 9.0,
    player_hitstun: 0.22,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Startup,
    Active,
    Recovery,
    Done,
}

/// An attack in progress. `t` runs from 0 to the move's duration; the hit
/// lands on the first tick of the active window that finds a target.
#[derive(Component)]
pub struct Attack {
    pub kind: Move,
    pub t: f32,
    /// The active window is over (it hit, was blocked, or whiffed).
    pub resolved: bool,
    /// When it made contact (hit or blocked), as a time into the move.
    pub contact: Option<f32>,
}

impl Attack {
    pub fn new(kind: Move) -> Self {
        Self {
            kind,
            t: 0.0,
            resolved: false,
            contact: None,
        }
    }

    pub fn spec(&self) -> &'static MoveSpec {
        self.kind.spec()
    }

    pub fn phase(&self) -> Phase {
        let s = self.spec();
        if self.t < s.startup {
            Phase::Startup
        } else if self.t < s.startup + s.active {
            Phase::Active
        } else if self.t < s.duration() {
            Phase::Recovery
        } else {
            Phase::Done
        }
    }

    /// The next strike may cancel the rest of this one.
    pub fn chain_open(&self) -> bool {
        let s = self.spec();
        match self.contact {
            Some(at) => self.t >= at + s.cancel_on_hit,
            None => self.resolved && self.t >= s.cancel_on_whiff,
        }
    }

    /// A block or a dodge may cancel the rest of this one.
    pub fn defend_open(&self) -> bool {
        let s = self.spec();
        self.t >= s.startup + s.active + s.defend_cancel
    }
}

/// Mara is dodging: `dir` is the unit direction she steps in.
#[derive(Component)]
pub struct Dodge {
    pub t: f32,
    pub dir: Vec3,
    /// A hit was slipped during this dodge (for feedback, once).
    pub slipped: bool,
}

impl Dodge {
    pub fn invulnerable(&self) -> bool {
        let (a, b) = DODGE.invulnerable;
        self.t >= a && self.t < b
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
    /// Knockback on top of `velocity`; it decays on its own.
    pub push: Vec3,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_follow_the_table() {
        let mut a = Attack::new(Move::Jab);
        assert_eq!(a.phase(), Phase::Startup);
        a.t = JAB.startup + 0.01;
        assert_eq!(a.phase(), Phase::Active);
        a.t = JAB.startup + JAB.active + 0.01;
        assert_eq!(a.phase(), Phase::Recovery);
        a.t = JAB.duration();
        assert_eq!(a.phase(), Phase::Done);
    }

    #[test]
    fn chain_opens_sooner_on_contact_than_on_a_whiff() {
        let mut hit = Attack::new(Move::Jab);
        hit.t = 0.11;
        hit.resolved = true;
        hit.contact = Some(0.11);
        assert!(!hit.chain_open());
        hit.t = 0.11 + JAB.cancel_on_hit;
        assert!(hit.chain_open());

        let mut whiff = Attack::new(Move::Jab);
        whiff.resolved = true;
        whiff.t = 0.11 + JAB.cancel_on_hit;
        assert!(!whiff.chain_open());
        whiff.t = JAB.cancel_on_whiff;
        assert!(whiff.chain_open());
    }

    #[test]
    fn defending_cancels_recovery_only() {
        let mut a = Attack::new(Move::Kick);
        a.t = KICK.startup;
        assert!(!a.defend_open());
        a.t = KICK.startup + KICK.active + KICK.defend_cancel;
        assert!(a.defend_open());
        assert!(!Attack::new(Move::Hook).defend_open());
    }

    #[test]
    fn cancel_windows_open_before_the_move_ends() {
        for m in [Move::Jab, Move::Cross, Move::Kick] {
            let s = m.spec();
            assert!(s.startup + s.cancel_on_hit < s.duration(), "{m:?}");
            assert!(s.cancel_on_whiff < s.duration(), "{m:?}");
        }
    }
}
