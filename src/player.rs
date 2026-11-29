//! Mara: movement (shared kinematic move-and-slide for everyone), starting
//! her moves from the input buffer, the downed sequence and reaching home.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    Settings,
    anim::{Anim, CharacterLibrary, Clip, ModelId, spawn_character},
    components::*,
    input::{InputBuffer, Intent},
    level::LevelMarkers,
    npc::{EncounterPlan, Fight, Harasser},
    ragdoll::RagdollPart,
    reputation::NightStats,
    states::{GameSet, GameState, on_street},
    ui::Ephemeral,
};

pub const WALK_SPEED: f32 = 1.7;
pub const RUN_SPEED: f32 = 3.9;

pub fn spawn_body_collider(commands: &mut Commands, root: Entity) {
    let child = commands
        .spawn((
            Collider::capsule(CAPSULE_RADIUS, CAPSULE_LENGTH),
            CollisionLayers::new(
                Layer::Character,
                [Layer::World, Layer::Character, Layer::Ragdoll],
            ),
            Transform::from_xyz(0.0, CAPSULE_CENTER, 0.0),
        ))
        .id();
    commands.entity(root).add_child(child).insert((
        RigidBody::Kinematic,
        BodyCollider(child),
        Mover::default(),
    ));
}

/// Enter on the intro or summary screen starts a fresh walk home.
#[allow(clippy::too_many_arguments)]
pub fn begin_night(
    mut commands: Commands,
    mut buffer: ResMut<InputBuffer>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
    lib: Res<CharacterLibrary>,
    markers: Res<LevelMarkers>,
    settings: Res<Settings>,
    old: Query<Entity, Or<(With<Player>, With<Npc>, With<RagdollPart>, With<Ephemeral>)>>,
    mut nights: Local<u64>,
) {
    if !matches!(state.get(), GameState::Intro | GameState::NightSummary)
        || !buffer.take(Press::Start)
    {
        return;
    }
    buffer.clear();
    for e in &old {
        commands.entity(e).despawn();
    }
    *nights += 1;
    let seed = settings.seed.wrapping_add(*nights * 7919);
    let spawn = markers.spawn();
    let player = spawn_character(
        &mut commands,
        &lib,
        ModelId::Mara,
        Transform::from_translation(spawn)
            .with_rotation(Quat::from_rotation_y(std::f32::consts::PI)),
    );
    commands.entity(player).insert((Player, Health::new(100.0)));
    spawn_body_collider(&mut commands, player);
    commands.insert_resource(Rng::new(seed));
    commands.insert_resource(EncounterPlan::new(seed));
    commands.insert_resource(NightStats::default());
    commands.insert_resource(Fight::default());
    commands.insert_resource(Downed::default());
    info!("night #{} begins (seed {seed})", *nights);
    next.set(GameState::Walking);
}

/// How fast Mara reaches the speed she wants (m/s²): quick to start, quicker
/// to stop, so she has some weight without feeling sluggish.
const ACCEL: f32 = 14.0;
const DECEL: f32 = 22.0;
/// Speeds while fighting: shuffling with the guard up, and walking.
const BLOCK_SPEED: f32 = 0.6;
const FIGHT_SPEED: f32 = 1.4;
/// Drift the player can still steer with while recovering from a strike.
const RECOVERY_DRIFT: f32 = 0.35;
/// A strike thrown with a hittable man this close, and roughly ahead,
/// turns her onto him so that strikes on the move land where intended.
const AIM_RANGE: f32 = 2.4;
/// Cosine of the half-angle of that cone (about 60°).
const AIM_COS: f32 = 0.5;
/// A throw needs a hittable man this close.
const THROW_RANGE: f32 = 1.5;
/// Walk clip speed (m/s) at playback speed 1, used to keep the feet planted.
const WALK_CLIP_SPEED: f32 = 1.45;
const RUN_CLIP_SPEED: f32 = 3.4;

/// What Mara does with the press the buffer hands over.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Strike(Move),
    Dodge,
}

/// Mara's steering, facing and moves.
///
/// Each tick she takes at most one press from the input buffer, as soon as
/// what she is doing allows it:
/// - idle: any strike or a dodge;
/// - in a strike's cancel window: the chains listed in its `MoveSpec`;
/// - in its recovery (after `defend_cancel`): a dodge, or a held block;
/// - late in a dodge: any strike.
///
/// Moves are decided first: a strike started this tick owns the animation
/// and the movement, even though its `Attack` component only lands when the
/// commands are applied.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn player_control(
    mut commands: Commands,
    time: Res<Time>,
    intent: Res<Intent>,
    mut buffer: ResMut<InputBuffer>,
    state: Res<State<GameState>>,
    fight: Res<Fight>,
    mut player: Query<
        (
            Entity,
            &Transform,
            &mut Mover,
            &mut Anim,
            Option<&Attack>,
            Option<&mut Dodge>,
            Option<&Stunned>,
            Option<&Blocking>,
            &mut Health,
        ),
        With<Player>,
    >,
    others: Query<&Transform, Without<Player>>,
    harassers: Query<(&Transform, &Harasser), Without<Player>>,
    mut sfx: MessageWriter<Sfx>,
) {
    let Ok((e, t, mut mover, mut anim, attack, mut dodge, stunned, blocking, mut health)) =
        player.single_mut()
    else {
        return;
    };
    let dt = time.delta_secs();
    let game = *state.get();
    let fighting = game == GameState::Fighting;
    let downed = game == GameState::Downed;
    let opponent = fight.opponent.and_then(|o| others.get(o).ok());
    // Forward is down the street (-Z).
    let dir = Vec3::new(intent.mv.x, 0.0, -intent.mv.y);
    let moving = dir.length_squared() > 0.01;
    let fwd = forward_of(t);

    // ---- Where things stand ----
    if let Some(d) = dodge.as_deref_mut() {
        d.t += dt;
    }
    let dodge_t = dodge
        .as_deref()
        .map(|d| d.t)
        .filter(|t| *t < DODGE.duration);
    if dodge.is_some() && dodge_t.is_none() {
        commands.entity(e).remove::<Dodge>();
    }
    // A finished strike counts as no strike (combat removes it this tick).
    let mut current = attack.filter(|a| a.phase() != Phase::Done);
    let can_act = stunned.is_none() && !downed;

    let throw_ok = harassers
        .iter()
        .any(|(ht, h)| h.hittable() && ht.translation.distance(t.translation) < THROW_RANGE);
    let usable = |m: Move| (m != Move::Throw || throw_ok).then_some(Action::Strike(m));
    let base = |p: Press| match p {
        Press::Dodge => Some(Action::Dodge),
        _ => p.base_move().and_then(usable),
    };

    // ---- Take a press from the buffer ----
    let action = if !can_act {
        None
    } else if let Some(a) = current {
        let (chain, defend) = (a.chain_open(), a.defend_open());
        buffer.take_latest(|p| match p {
            Press::Dodge => defend.then_some(Action::Dodge),
            _ if chain => a
                .spec()
                .chains
                .iter()
                .find(|(q, _)| *q == p)
                .and_then(|(_, m)| usable(*m)),
            _ => None,
        })
    } else if let Some(dodge_in) = dodge_t {
        if dodge_in >= DODGE.attack_cancel {
            buffer.take_latest(|p| if p == Press::Dodge { None } else { base(p) })
        } else {
            None
        }
    } else {
        buffer.take_latest(base)
    };

    // Holding block cancels a strike's recovery (fights only).
    if action.is_none() && fighting && intent.block && current.is_some_and(|a| a.defend_open()) {
        commands.entity(e).remove::<Attack>();
        current = None;
    }

    let mut started = None;
    let mut dodge_dir = dodge.as_deref().map(|d| d.dir);
    match action {
        Some(Action::Strike(m)) => {
            debug!("strike {m:?} (from {:?})", current.map(|a| (a.kind, a.t)));
            started = Some(m);
            current = None;
            commands
                .entity(e)
                .insert(Attack::new(m))
                .remove::<(Blocking, Dodge)>();
            anim.replay(m.spec().clip);
            sfx.write(Sfx::Swing);
        }
        Some(Action::Dodge) => {
            debug!("dodge (from {:?})", current.map(|a| (a.kind, a.t)));
            // Step where she is steering; with no direction, step back.
            let d = if moving { dir.normalize() } else { -fwd };
            dodge_dir = Some(d);
            current = None;
            commands
                .entity(e)
                .insert(Dodge {
                    t: 0.0,
                    dir: d,
                    slipped: false,
                })
                .remove::<(Attack, Blocking)>();
            anim.replay(Clip::Dodge);
            sfx.write(Sfx::Footstep);
        }
        None => {}
    }
    let dodging = matches!(action, Some(Action::Dodge)) || (started.is_none() && dodge_t.is_some());
    let dodge_t = if matches!(action, Some(Action::Dodge)) {
        Some(0.0)
    } else {
        dodge_t
    };
    let busy = started.is_some() || current.is_some() || dodging || stunned.is_some() || downed;

    // Soft aim: turn a new strike onto the nearest hittable man ahead.
    let aim = started.and_then(|_| {
        if fighting {
            return opponent.map(|o| yaw_of(o.translation - t.translation));
        }
        let look = if moving { dir.normalize() } else { fwd };
        harassers
            .iter()
            .filter(|(_, h)| h.hittable())
            .filter_map(|(ht, _)| {
                let to = (ht.translation - t.translation).with_y(0.0);
                let d = to.length();
                (d > 1e-3 && d < AIM_RANGE && look.dot(to / d) > AIM_COS).then_some((d, to))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, to)| yaw_of(to))
    });

    // ---- Blocking (fights only) ----
    let wants_block = fighting && intent.block && !busy;
    if wants_block && blocking.is_none() {
        commands.entity(e).insert(Blocking);
    } else if !wants_block && blocking.is_some() {
        commands.entity(e).remove::<Blocking>();
    }

    // ---- Movement ----
    if let (true, Some(d), Some(dt_in)) = (dodging, dodge_dir, dodge_t) {
        // A dodge sets the velocity outright: a burst that eases off.
        let k = (1.0 - dt_in / DODGE.duration).max(0.0);
        mover.velocity = d * DODGE.speed * k;
    } else {
        let target = if downed || stunned.is_some() {
            Vec3::ZERO
        } else if let Some(m) = started {
            // Step into a new strike along where it is aimed.
            let along = aim.map_or(fwd, |y| Vec3::new(y.sin(), 0.0, y.cos()));
            along * m.spec().step
        } else if let Some(a) = current {
            match a.phase() {
                Phase::Startup | Phase::Active => fwd * a.spec().step,
                _ => dir * RECOVERY_DRIFT,
            }
        } else {
            let speed = if wants_block {
                BLOCK_SPEED
            } else if fighting {
                FIGHT_SPEED
            } else if intent.run {
                RUN_SPEED
            } else {
                WALK_SPEED
            };
            dir * speed
        };
        let rate = if target.length_squared() > mover.velocity.length_squared() {
            ACCEL
        } else {
            DECEL
        };
        mover.velocity = mover.velocity.move_towards(target, rate * dt);
    }

    mover.face = match opponent {
        Some(o) if fighting => Some(yaw_of(o.translation - t.translation)),
        _ if started.is_some() => aim.or(mover.face),
        // Hold the heading through a move, a dodge or a stagger.
        _ if busy => mover.face,
        _ if moving => Some(yaw_of(dir)),
        _ => None,
    };

    if game == GameState::Walking && health.hp < health.max {
        health.hp = (health.hp + 4.0 * dt).min(health.max);
    }

    // ---- Locomotion clips when not mid-move ----
    if busy || anim.flinching() {
        return;
    }
    let v = mover.velocity.length();
    if fighting {
        if wants_block {
            anim.play(Clip::Block);
            anim.speed = 1.0;
        } else if v > 0.6 {
            // Real steps: walk, backwards when retreating, guard otherwise.
            anim.play(Clip::Walk);
            let back = mover.velocity.dot(fwd) < -0.3 * v;
            anim.speed = v / WALK_CLIP_SPEED * if back { -1.0 } else { 1.0 };
        } else {
            anim.play(Clip::FightIdle);
            anim.speed = 1.0;
        }
    } else if v < 0.1 {
        anim.play(Clip::Idle);
        anim.speed = 1.0;
    } else if v < 2.6 {
        anim.play(Clip::Walk);
        anim.speed = v / WALK_CLIP_SPEED;
    } else {
        anim.play(Clip::Run);
        anim.speed = v / RUN_CLIP_SPEED;
    }
}

/// Kinematic move-and-slide for every character with a `Mover`.
fn move_characters(
    time: Res<Time>,
    mut q: Query<(Entity, &mut Transform, &mut Mover, &BodyCollider)>,
    colliders: Query<&Collider>,
    move_and_slide: MoveAndSlide,
) {
    let dt = time.delta_secs();
    for (e, mut t, mut mover, body) in &mut q {
        let v = (mover.velocity + mover.push).with_y(0.0);
        mover.push *= (-FEEL.push_decay * dt).exp();
        if mover.push.length_squared() < 1e-4 {
            mover.push = Vec3::ZERO;
        }
        if v.length_squared() > 1e-6 {
            if let Ok(collider) = colliders.get(body.0) {
                let filter = SpatialQueryFilter::from_mask([Layer::World, Layer::Character])
                    .with_excluded_entities([e, body.0]);
                let start = t.translation + Vec3::Y * CAPSULE_CENTER;
                let out = move_and_slide.move_and_slide(
                    collider,
                    start,
                    Quat::IDENTITY,
                    v,
                    time.delta(),
                    &MoveAndSlideConfig::default(),
                    &filter,
                    |_| MoveAndSlideHitResponse::Accept,
                );
                t.translation = out.position - Vec3::Y * CAPSULE_CENTER;
                t.translation.y = 0.0;
            } else {
                t.translation += v * dt;
            }
        }
        if let Some(target) = mover.face {
            let (cur, _, _) = t.rotation.to_euler(EulerRot::YXZ);
            let mut delta = target - cur;
            while delta > std::f32::consts::PI {
                delta -= std::f32::consts::TAU;
            }
            while delta < -std::f32::consts::PI {
                delta += std::f32::consts::TAU;
            }
            let k = 1.0 - (-14.0 * dt).exp();
            t.rotation = Quat::from_rotation_y(cur + delta * k);
        }
    }
}

/// Fall, stay down, get back up.
#[derive(Resource, Default)]
pub struct Downed {
    pub t: f32,
}

fn downed_sequence(
    time: Res<Time>,
    mut downed: ResMut<Downed>,
    mut next: ResMut<NextState<GameState>>,
    mut player: Query<(&mut Anim, &mut Health, &mut Mover), With<Player>>,
) {
    let Ok((mut anim, mut health, mut mover)) = player.single_mut() else {
        return;
    };
    mover.velocity = Vec3::ZERO;
    downed.t += time.delta_secs();
    let t = downed.t;
    if t < 0.6 {
        anim.play(Clip::Fall);
    } else if t < 2.8 {
        anim.play(Clip::Down);
    } else if t < 4.2 {
        anim.play(Clip::GetUp);
    } else {
        health.hp = health.max * 0.45;
        downed.t = 0.0;
        next.set(GameState::Walking);
    }
}

fn reset_downed(
    mut downed: ResMut<Downed>,
    mut commands: Commands,
    p: Query<Entity, With<Player>>,
) {
    downed.t = 0.0;
    if let Ok(e) = p.single() {
        commands
            .entity(e)
            .remove::<(Attack, Blocking, Stunned, Dodge)>();
    }
}

fn reach_home(
    markers: Res<LevelMarkers>,
    player: Query<&Transform, With<Player>>,
    mut next: ResMut<NextState<GameState>>,
    mut sfx: MessageWriter<Sfx>,
) {
    let Ok(t) = player.single() else { return };
    let home = markers.home();
    if Vec2::new(t.translation.x - home.x, t.translation.z - home.z).length() < 2.2 {
        sfx.write(Sfx::Door);
        next.set(GameState::NightSummary);
    }
}

fn footsteps(
    time: Res<Time>,
    mut acc: Local<f32>,
    player: Query<&Mover, With<Player>>,
    mut sfx: MessageWriter<Sfx>,
) {
    let Ok(m) = player.single() else { return };
    let v = m.velocity.length();
    if v < 0.2 {
        *acc = 0.0;
        return;
    }
    *acc += time.delta_secs() * v / 0.75;
    if *acc >= 1.0 {
        *acc -= 1.0;
        sfx.write(Sfx::Footstep);
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Downed>()
        .add_message::<Say>()
        .add_message::<Popup>()
        .add_message::<Sfx>()
        .add_systems(FixedUpdate, begin_night.in_set(GameSet::Input))
        .add_systems(
            FixedUpdate,
            (
                player_control.run_if(on_street),
                downed_sequence.run_if(in_state(GameState::Downed)),
                move_characters.run_if(on_street),
                reach_home.run_if(in_state(GameState::Walking)),
                footsteps.run_if(on_street),
            )
                .chain()
                .in_set(GameSet::Movement),
        )
        .add_systems(OnEnter(GameState::Downed), reset_downed);
}
