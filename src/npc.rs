//! Pedestrians, encounter pacing (`harass_trigger`) and harasser AI
//! (`npc_ai`): approach, harass, lose interest, back down, square up, fight,
//! run, gloat.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    anim::{Anim, CharacterLibrary, Clip, ModelId, spawn_character},
    components::*,
    input::InputBuffer,
    level::{LevelMarkers, SIDEWALK_X, WALL_X},
    player::spawn_body_collider,
    reputation::{NightStats, RepEvent, Reputation},
    states::{GameSet, GameState, on_street},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HarassKind {
    Catcall,
    Follow,
    Block,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HState {
    /// Catcaller waiting by a wall.
    Lurking,
    /// Closing in (follow / block).
    Approaching,
    /// Marked, talking at her.
    Harassing,
    /// Lost interest or backed down: walking off.
    Leaving,
    Fighting,
    Fleeing,
    /// She went down: he gloats, still marked.
    Gloating,
    KnockedOut,
}

#[derive(Component)]
pub struct Harasser {
    pub kind: HarassKind,
    pub state: HState,
    pub t: f32,
    pub ignore_t: f32,
    pub next_line: f32,
    pub attack_cd: f32,
    pub icon: Option<Entity>,
    pub glow: Option<Entity>,
}

impl Harasser {
    pub fn set(&mut self, s: HState) {
        if self.state != s {
            self.state = s;
            self.t = 0.0;
        }
    }
    pub fn active(&self) -> bool {
        !matches!(
            self.state,
            HState::Leaving | HState::Fleeing | HState::KnockedOut
        )
    }

    /// Mara's strikes can land on him (he has engaged her and is still in it).
    pub fn hittable(&self) -> bool {
        self.active() && !matches!(self.state, HState::Lurking | HState::Approaching)
    }
}

#[derive(Component)]
pub struct Pedestrian {
    /// +1 walks down the street (-Z), -1 walks up it.
    pub dir: f32,
    pub speed: f32,
    pub lane: f32,
    /// Where to stand while watching a fight.
    pub spectate: Option<Vec3>,
    pub cheer: f32,
}

/// Thrown or knocked down: Fall -> Down -> GetUp, then back to it.
#[derive(Component)]
pub struct Knockdown(pub f32);

/// The current fight.
#[derive(Resource, Default)]
pub struct Fight {
    pub opponent: Option<Entity>,
    pub damage_taken: f32,
}

/// Where along the walk the encounters happen, and of which kind.
#[derive(Resource)]
pub struct EncounterPlan {
    pub triggers: Vec<(f32, HarassKind)>,
    pub next: usize,
}

impl EncounterPlan {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0xE11C);
        let kinds = [HarassKind::Catcall, HarassKind::Follow, HarassKind::Block];
        // Calm stretch, encounter, calm stretch... with some jitter.
        let triggers = [28.0, 82.0, 138.0, 196.0]
            .iter()
            .enumerate()
            .map(|(i, at)| {
                // First three cover each kind once, in random order; the 4th is random.
                let kind = if i < 3 {
                    kinds[(i + (seed as usize % 3)) % 3]
                } else {
                    *rng.pick(&kinds)
                };
                (at + rng.range(-6.0, 6.0), kind)
            })
            .collect();
        Self { triggers, next: 0 }
    }
}

#[derive(Resource)]
pub struct MarkerAssets {
    bar: Handle<Mesh>,
    dot: Handle<Mesh>,
    mat: Handle<StandardMaterial>,
}

fn setup_marker_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(MarkerAssets {
        bar: meshes.add(Cuboid::new(0.07, 0.24, 0.07)),
        dot: meshes.add(Cuboid::new(0.07, 0.07, 0.07)),
        mat: mats.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.1, 0.08),
            emissive: LinearRgba::rgb(60.0, 3.0, 2.0),
            unlit: true,
            ..default()
        }),
    });
}

pub const LINES_CATCALL: [&str; 3] = [
    "Ayy, smile for me, gorgeous!",
    "Damn! Where you going looking like that?",
    "Hey baby, come over here!",
];
pub const LINES_FOLLOW: [&str; 3] = [
    "Hey. Hey! Where you headed? I'll walk you.",
    "Don't be like that, I'm just talking.",
    "Slow down, I just wanna talk.",
];
pub const LINES_BLOCK: [&str; 3] = [
    "Whoa, whoa. Where you going? Talk to me.",
    "Nah, you're not getting by till you smile.",
    "What, you too good to talk to me?",
];
pub const LINES_GIVE_UP: [&str; 3] = [
    "Whatever. Stuck up.",
    "Fine. Your loss.",
    "Pfft. Forget you.",
];
pub const LINES_BACK_DOWN: [&str; 3] = [
    "Alright, alright! Chill. I'm going.",
    "Okay! Sorry. Damn.",
    "Easy! I was just playing.",
];
pub const LINES_SQUARE_UP: [&str; 3] = ["Or what?", "You think you're tough?", "Make me."];
pub const LINES_FLEE: [&str; 3] = ["Okay, okay! I'm out!", "You're crazy!", "Get away from me!"];
pub const LINES_GLOAT: [&str; 3] = ["Stay down.", "Should've smiled.", "Not so tough now."];

fn lines(kind: HarassKind) -> &'static [&'static str] {
    match kind {
        HarassKind::Catcall => &LINES_CATCALL,
        HarassKind::Follow => &LINES_FOLLOW,
        HarassKind::Block => &LINES_BLOCK,
    }
}

pub fn mark(commands: &mut Commands, assets: &MarkerAssets, e: Entity, h: &mut Harasser) {
    if h.icon.is_some() {
        return;
    }
    let icon = commands
        .spawn((
            MarkerIcon,
            Transform::from_xyz(0.0, 2.25, 0.0),
            Visibility::default(),
        ))
        .with_children(|c| {
            c.spawn((
                Mesh3d(assets.bar.clone()),
                MeshMaterial3d(assets.mat.clone()),
                Transform::from_xyz(0.0, 0.1, 0.0),
            ));
            c.spawn((
                Mesh3d(assets.dot.clone()),
                MeshMaterial3d(assets.mat.clone()),
                Transform::from_xyz(0.0, -0.1, 0.0),
            ));
        })
        .id();
    commands
        .entity(e)
        .add_child(icon)
        .insert(Marked(Timer::from_seconds(9999.0, TimerMode::Once)));
    h.icon = Some(icon);
}

pub fn unmark(commands: &mut Commands, e: Entity, h: &mut Harasser) {
    if let Some(icon) = h.icon.take() {
        commands.entity(icon).despawn();
    }
    if let Some(glow) = h.glow.take() {
        commands.entity(glow).despawn();
    }
    commands.entity(e).remove::<(Marked, Telegraph)>();
}

// ---------------------------------------------------------------------------
// harass_trigger: pacing encounters along the walk
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn harass_trigger(
    mut commands: Commands,
    lib: Res<CharacterLibrary>,
    markers: Res<LevelMarkers>,
    plan: Option<ResMut<EncounterPlan>>,
    mut rng: ResMut<Rng>,
    mut stats: ResMut<NightStats>,
    player: Query<&Transform, With<Player>>,
    harassers: Query<&Harasser>,
) {
    let Some(mut plan) = plan else { return };
    let Ok(p) = player.single() else { return };
    if harassers.iter().any(|h| h.active()) || plan.next >= plan.triggers.len() {
        return;
    }
    let (at, kind) = plan.triggers[plan.next];
    let progress = markers.progress(p.translation);
    if progress < at {
        return;
    }
    plan.next += 1;
    stats.encounters += 1;
    let side = if p.translation.x < 0.0 { -1.0 } else { 1.0 };
    let (pos, yaw, state, clip) = match kind {
        HarassKind::Catcall => (
            Vec3::new(side * (WALL_X - 0.45), 0.0, p.translation.z - 15.0),
            if side < 0.0 {
                std::f32::consts::FRAC_PI_2
            } else {
                -std::f32::consts::FRAC_PI_2
            },
            HState::Lurking,
            Clip::Idle,
        ),
        HarassKind::Follow => (
            Vec3::new(side * (SIDEWALK_X - 0.3), 0.0, p.translation.z + 12.0),
            std::f32::consts::PI,
            HState::Approaching,
            Clip::Walk,
        ),
        HarassKind::Block => (
            Vec3::new(side * (SIDEWALK_X - 0.8), 0.0, p.translation.z - 16.0),
            0.0,
            HState::Approaching,
            Clip::Walk,
        ),
    };
    let model = *rng.pick(&ModelId::MEN);
    let e = spawn_character(
        &mut commands,
        &lib,
        model,
        Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(yaw)),
    );
    commands.entity(e).insert((
        Npc { harasser: true },
        Health::new(100.0),
        Courage(100.0),
        Harasser {
            kind,
            state,
            t: 0.0,
            ignore_t: 0.0,
            next_line: 0.0,
            attack_cd: 1.2,
            icon: None,
            glow: None,
        },
    ));
    spawn_body_collider(&mut commands, e);
    commands.entity(e).queue(move |mut ent: EntityWorldMut| {
        if let Some(mut a) = ent.get_mut::<Anim>() {
            a.play(clip);
        }
    });
    info!("encounter #{} ({kind:?}) at {:.0} m", plan.next, progress);
}

// ---------------------------------------------------------------------------
// npc_ai
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn harasser_ai(
    mut commands: Commands,
    time: Res<Time>,
    mut buffer: ResMut<InputBuffer>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
    mut fight: ResMut<Fight>,
    mut rng: ResMut<Rng>,
    rep: Res<Reputation>,
    marker_assets: Res<MarkerAssets>,
    mut stats: ResMut<NightStats>,
    markers: Res<LevelMarkers>,
    player: Query<(&Transform, &Mover), (With<Player>, Without<Harasser>)>,
    mut hs: Query<
        (
            Entity,
            &Transform,
            &mut Harasser,
            &mut Mover,
            &mut Anim,
            Option<&Stunned>,
            Option<&Attack>,
            Option<&Knockdown>,
        ),
        Without<Player>,
    >,
    mut say: MessageWriter<Say>,
    mut sfx: MessageWriter<Sfx>,
    mut rep_events: MessageWriter<RepEvent>,
) {
    let Ok((pt, pmover)) = player.single() else {
        return;
    };
    let p = pt.translation;
    let dt = time.delta_secs();
    let player_speed = pmover.velocity.length();
    let game = *state.get();

    for (e, t, mut h, mut mover, mut anim, stunned, attack, knockdown) in &mut hs {
        h.t += dt;
        let pos = t.translation;
        let to_her = p - pos;
        let dist = to_her.length();
        let flat_dir = Vec3::new(to_her.x, 0.0, to_her.z).normalize_or_zero();
        mover.velocity = Vec3::ZERO;
        let mut speak = |h: &mut Harasser, pool: &[&str], rng: &mut Rng| {
            say.write(Say {
                who: e,
                text: rng.pick(pool).to_string(),
                harasser: true,
            });
            h.next_line = rng.range(4.0, 6.0);
        };

        match h.state {
            HState::Lurking => {
                mover.face = Some(yaw_of(flat_dir));
                anim.play(Clip::Idle);
                if dist < 7.0 {
                    sfx.write(Sfx::Whistle);
                    let kind = h.kind;
                    speak(&mut h, lines(kind), &mut rng);
                    mark(&mut commands, &marker_assets, e, &mut h);
                    h.set(HState::Harassing);
                }
            }
            HState::Approaching => {
                let (target, trigger) = match h.kind {
                    HarassKind::Follow => (p + Vec3::Z * 1.8, 2.8),
                    _ => (p, 4.2),
                };
                let d = target - pos;
                mover.velocity = Vec3::new(d.x, 0.0, d.z).normalize_or_zero() * 2.6;
                mover.face = Some(yaw_of(mover.velocity));
                anim.play(Clip::Walk);
                anim.speed = 1.7;
                if dist < trigger {
                    let kind = h.kind;
                    speak(&mut h, lines(kind), &mut rng);
                    mark(&mut commands, &marker_assets, e, &mut h);
                    h.set(HState::Harassing);
                }
                if h.t > 25.0 {
                    h.set(HState::Leaving);
                }
            }
            HState::Harassing => {
                mover.face = Some(yaw_of(flat_dir));
                let (target, max_speed) = match h.kind {
                    HarassKind::Catcall => (pos, 0.0),
                    // He tails her; if she turns and walks at him, he holds his ground.
                    HarassKind::Follow if pmover.velocity.dot(-to_her) > 0.3 => (pos, 0.0),
                    HarassKind::Follow => (p + Vec3::Z * 1.7, (player_speed + 0.6).min(3.2)),
                    HarassKind::Block => (p + Vec3::NEG_Z * 1.35, 3.2),
                };
                let d = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
                if d.length() > 0.35 && max_speed > 0.0 {
                    mover.velocity = d.normalize() * max_speed.min(d.length() * 3.0);
                    anim.play(Clip::Walk);
                    anim.speed = mover.velocity.length() / 1.45;
                } else {
                    anim.play(Clip::Talk);
                    anim.speed = 1.0;
                }
                // Ignoring him: walking on / walking past.
                let ignoring = match h.kind {
                    HarassKind::Catcall => dist > 8.0,
                    HarassKind::Follow => player_speed > 0.6 && pmover.velocity.dot(-to_her) <= 0.0,
                    HarassKind::Block => {
                        markers.progress(p) > markers.progress(pos) + 1.0 || player_speed > 0.6
                    }
                };
                if ignoring {
                    h.ignore_t += dt;
                }
                let patience = match h.kind {
                    HarassKind::Catcall => 2.5,
                    HarassKind::Follow => 11.0,
                    HarassKind::Block => 8.0,
                };
                h.next_line -= dt;
                if h.ignore_t > patience {
                    speak(&mut h, &LINES_GIVE_UP, &mut rng);
                    unmark(&mut commands, e, &mut h);
                    h.set(HState::Leaving);
                    stats.ignored += 1;
                    info!("harasser lost interest");
                } else if h.next_line <= 0.0 && dist < 9.0 {
                    let kind = h.kind;
                    speak(&mut h, lines(kind), &mut rng);
                }
                // Confront (E).
                if dist < 4.0 && game == GameState::Walking && buffer.take(Press::Confront) {
                    let chance = (0.3 + rep.0 as f32 * 0.005).clamp(0.3, 0.85);
                    if rng.chance(chance) {
                        speak(&mut h, &LINES_BACK_DOWN, &mut rng);
                        unmark(&mut commands, e, &mut h);
                        h.set(HState::Leaving);
                        rep_events.write(RepEvent {
                            amount: 6,
                            reason: "Talked down",
                        });
                        stats.talked_down += 1;
                        stats.handled += 1;
                        info!("confront: he backed down (chance {chance:.2})");
                    } else {
                        speak(&mut h, &LINES_SQUARE_UP, &mut rng);
                        start_fight(&mut fight, &mut next, e, &mut h);
                        info!("confront: he squared up (chance {chance:.2})");
                    }
                }
            }
            HState::Gloating => {
                mover.face = Some(yaw_of(flat_dir));
                anim.play(Clip::Taunt);
                if game == GameState::Walking {
                    if dist < 4.0 && buffer.take(Press::Confront) {
                        speak(&mut h, &LINES_SQUARE_UP, &mut rng);
                        start_fight(&mut fight, &mut next, e, &mut h);
                    } else if dist > 22.0 {
                        unmark(&mut commands, e, &mut h);
                        h.set(HState::Leaving);
                    } else if dist > 3.0 {
                        // Hangs around, a few metres off.
                        let d = Vec3::new(to_her.x, 0.0, to_her.z);
                        mover.velocity = d.normalize_or_zero() * 0.9;
                        anim.play(Clip::Walk);
                        anim.speed = 0.7;
                    }
                }
            }
            HState::Leaving => {
                // Walk back up the street, away from her.
                let away = Vec3::new(0.0, 0.0, 1.0);
                mover.velocity = away * 1.5;
                mover.face = Some(yaw_of(away));
                anim.play(Clip::Walk);
                anim.speed = 1.0;
                if dist > 45.0 {
                    commands.entity(e).despawn();
                }
            }
            HState::Fleeing => {
                let away = Vec3::new(-flat_dir.x * 0.3, 0.0, 1.0).normalize();
                mover.velocity = away * 5.0;
                mover.face = Some(yaw_of(away));
                anim.play(Clip::Run);
                anim.speed = 1.4;
                if dist > 50.0 {
                    commands.entity(e).despawn();
                }
            }
            HState::KnockedOut => {
                if dist > 70.0 {
                    commands.entity(e).despawn();
                }
            }
            HState::Fighting => {
                if game != GameState::Fighting {
                    continue;
                }
                mover.face = Some(yaw_of(flat_dir));
                if let Some(k) = knockdown {
                    anim.play(if k.0 < 0.6 {
                        Clip::Fall
                    } else if k.0 < 1.5 {
                        Clip::Down
                    } else {
                        Clip::GetUp
                    });
                    continue;
                }
                if stunned.is_some() || attack.is_some() || anim.flinching() {
                    continue;
                }
                let (want_close, want_far) = (1.15, 1.6);
                if dist > want_far {
                    mover.velocity = flat_dir * 1.7;
                    anim.play(Clip::Walk);
                    anim.speed = 1.1;
                } else if dist < want_close {
                    mover.velocity = -flat_dir * 1.0;
                    anim.play(Clip::FightIdle);
                } else {
                    // Circle a little.
                    let side = Vec3::new(-flat_dir.z, 0.0, flat_dir.x);
                    mover.velocity = side * 0.45 * (h.t * 0.7).sin().signum();
                    anim.play(Clip::FightIdle);
                    anim.speed = 1.0;
                }
                h.attack_cd -= dt;
                if h.attack_cd <= 0.0 && dist < 1.9 {
                    let hook = rng.chance(0.65);
                    let m = if hook { Move::Hook } else { Move::ThugJab };
                    commands.entity(e).insert(Attack::new(m));
                    anim.replay(m.spec().clip);
                    if hook {
                        let glow = commands
                            .spawn((
                                TelegraphGlow,
                                PointLight {
                                    intensity: 90_000.0,
                                    range: 3.5,
                                    color: Color::srgb(1.0, 0.05, 0.03),
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 1.3, 0.35),
                            ))
                            .id();
                        commands
                            .entity(e)
                            .add_child(glow)
                            .insert(Telegraph(Timer::from_seconds(
                                m.spec().startup - 0.05,
                                TimerMode::Once,
                            )));
                        h.glow = Some(glow);
                    } else {
                        sfx.write(Sfx::Swing);
                    }
                    h.attack_cd = rng.range(1.3, 2.6);
                }
                h.next_line -= dt;
                if h.next_line <= 0.0 && rng.chance(0.3) {
                    speak(
                        &mut h,
                        &["Come on then!", "That all you got?", "You'll regret this."],
                        &mut rng,
                    );
                }
            }
        }
    }
}

pub fn start_fight(
    fight: &mut Fight,
    next: &mut NextState<GameState>,
    e: Entity,
    h: &mut Harasser,
) {
    fight.opponent = Some(e);
    fight.damage_taken = 0.0;
    h.set(HState::Fighting);
    h.attack_cd = 1.0;
    next.set(GameState::Fighting);
}

fn tick_status(
    mut commands: Commands,
    time: Res<Time>,
    mut stunned: Query<(Entity, &mut Stunned)>,
    mut knocked: Query<(Entity, &mut Knockdown)>,
    mut telegraphs: Query<(Entity, &mut Telegraph, Option<&mut Harasser>)>,
    mut marked: Query<&mut Marked>,
) {
    let dt = time.delta();
    for (e, mut s) in &mut stunned {
        if s.0.tick(dt).is_finished() {
            commands.entity(e).remove::<Stunned>();
        }
    }
    for (e, mut k) in &mut knocked {
        k.0 += dt.as_secs_f32();
        if k.0 > 2.8 {
            commands.entity(e).remove::<Knockdown>();
        }
    }
    for (e, mut tg, h) in &mut telegraphs {
        if tg.0.tick(dt).is_finished() {
            commands.entity(e).remove::<Telegraph>();
            if let Some(mut h) = h
                && let Some(g) = h.glow.take()
            {
                commands.entity(g).despawn();
            }
        }
    }
    for mut m in &mut marked {
        m.0.tick(dt);
    }
}

// ---------------------------------------------------------------------------
// Pedestrians
// ---------------------------------------------------------------------------

const PEDESTRIANS: usize = 22;
const WINDOW_AHEAD: f32 = 70.0;
const WINDOW_BEHIND: f32 = 35.0;

fn spawn_pedestrians(
    mut commands: Commands,
    lib: Res<CharacterLibrary>,
    mut rng: ResMut<Rng>,
    player: Query<&Transform, Added<Player>>,
) {
    let Ok(p) = player.single() else { return };
    for i in 0..PEDESTRIANS {
        let z = p.translation.z + WINDOW_BEHIND
            - (WINDOW_AHEAD + WINDOW_BEHIND) * (i as f32 + rng.f32()) / PEDESTRIANS as f32;
        if (z - p.translation.z).abs() < 4.0 {
            continue;
        }
        spawn_pedestrian(&mut commands, &lib, &mut rng, z);
    }
}

fn spawn_pedestrian(commands: &mut Commands, lib: &CharacterLibrary, rng: &mut Rng, z: f32) {
    let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let dir = if rng.chance(0.55) { 1.0 } else { -1.0 };
    let lane = side * rng.range(4.6, 6.7);
    let model = *rng.pick(&ModelId::PEDESTRIANS);
    let yaw = if dir > 0.0 { std::f32::consts::PI } else { 0.0 };
    let e = spawn_character(
        commands,
        lib,
        model,
        Transform::from_xyz(lane, 0.0, z).with_rotation(Quat::from_rotation_y(yaw)),
    );
    commands.entity(e).insert((
        Npc { harasser: false },
        Pedestrian {
            dir,
            speed: rng.range(1.1, 1.55),
            lane,
            spectate: None,
            cheer: 0.0,
        },
        RigidBody::Kinematic,
    ));
    // Collider so Mara bumps into people (they don't path around each other).
    let col = commands
        .spawn((
            Collider::capsule(CAPSULE_RADIUS, CAPSULE_LENGTH),
            CollisionLayers::new(Layer::Character, [Layer::Character, Layer::Ragdoll]),
            Transform::from_xyz(0.0, CAPSULE_CENTER, 0.0),
        ))
        .id();
    commands.entity(e).add_child(col);
}

fn walk_pedestrians(
    time: Res<Time>,
    mut rng: ResMut<Rng>,
    player: Query<&Transform, (With<Player>, Without<Pedestrian>)>,
    mut peds: Query<(&mut Transform, &mut Pedestrian, &mut Anim)>,
) {
    let Ok(p) = player.single() else { return };
    let dt = time.delta_secs();
    for (mut t, mut ped, mut anim) in &mut peds {
        if ped.spectate.is_some() {
            continue; // crowd.rs drives spectators
        }
        // Recycle people who fall out of the window around Mara.
        let rel = t.translation.z - p.translation.z;
        if rel > WINDOW_BEHIND + 5.0 {
            t.translation.z = p.translation.z - WINDOW_AHEAD + rng.range(-5.0, 0.0);
            ped.dir = if rng.chance(0.5) { 1.0 } else { -1.0 };
        } else if rel < -(WINDOW_AHEAD + 5.0) {
            t.translation.z = p.translation.z + WINDOW_BEHIND + rng.range(0.0, 5.0);
        }
        // Step aside for Mara.
        let mut target_x = ped.lane;
        let dz = p.translation.z - t.translation.z;
        if dz.abs() < 2.5 && (p.translation.x - t.translation.x).abs() < 1.0 {
            target_x = ped.lane
                + if p.translation.x > t.translation.x {
                    -1.2
                } else {
                    1.2
                };
        }
        t.translation.x += (target_x - t.translation.x) * (1.0 - (-3.0 * dt).exp());
        t.translation.z -= ped.dir * ped.speed * dt;
        let yaw = if ped.dir > 0.0 {
            std::f32::consts::PI
        } else {
            0.0
        };
        t.rotation = t
            .rotation
            .slerp(Quat::from_rotation_y(yaw), 1.0 - (-6.0 * dt).exp());
        anim.play(Clip::Walk);
        anim.speed = ped.speed / 1.45;
    }
}

/// Keep the "!" facing the camera and pulse it while he winds up.
fn billboard_markers(
    time: Res<Time>,
    cam: Query<&GlobalTransform, With<Camera3d>>,
    mut icons: Query<(&mut Transform, &GlobalTransform, &ChildOf), With<MarkerIcon>>,
    tele: Query<(), With<Telegraph>>,
    parents: Query<&GlobalTransform, Without<MarkerIcon>>,
) {
    let Ok(cam) = cam.single() else { return };
    for (mut t, gt, child_of) in &mut icons {
        let to_cam = cam.translation() - gt.translation();
        let world_yaw = yaw_of(Vec3::new(to_cam.x, 0.0, to_cam.z));
        let parent_yaw = parents
            .get(child_of.parent())
            .map(|p| {
                p.to_scale_rotation_translation()
                    .1
                    .to_euler(EulerRot::YXZ)
                    .0
            })
            .unwrap_or(0.0);
        t.rotation = Quat::from_rotation_y(world_yaw - parent_yaw);
        let pulse = if tele.contains(child_of.parent()) {
            1.6 + 0.4 * (time.elapsed_secs() * 18.0).sin()
        } else {
            1.0 + 0.08 * (time.elapsed_secs() * 4.0).sin()
        };
        t.scale = Vec3::splat(pulse);
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Fight>()
        .insert_resource(Rng::new(1147))
        .add_systems(Startup, setup_marker_assets)
        .add_systems(
            FixedUpdate,
            harass_trigger
                .in_set(GameSet::HarassTrigger)
                .run_if(in_state(GameState::Walking)),
        )
        .add_systems(
            FixedUpdate,
            (
                spawn_pedestrians,
                walk_pedestrians,
                harasser_ai,
                tick_status,
            )
                .chain()
                .in_set(GameSet::NpcAi)
                .run_if(on_street),
        )
        .add_systems(Update, billboard_markers.run_if(on_street));
}
