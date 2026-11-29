//! Mara: input, movement (shared kinematic move-and-slide for everyone),
//! starting her moves, the downed sequence and reaching home.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    Settings,
    anim::{Anim, CharacterLibrary, Clip, ModelId, spawn_character},
    components::*,
    level::LevelMarkers,
    npc::{EncounterPlan, Fight, Harasser},
    ragdoll::RagdollPart,
    reputation::NightStats,
    states::{GameSet, GameState, on_street},
    ui::Ephemeral,
};

pub const WALK_SPEED: f32 = 1.7;
pub const RUN_SPEED: f32 = 3.9;

/// What the player wants this frame, from the keyboard/mouse or the bot.
#[derive(Resource, Default, Debug, Clone)]
pub struct Intent {
    /// x = right, y = forward (down the street)
    pub mv: Vec2,
    pub run: bool,
    pub jab: bool,
    pub kick: bool,
    pub throw: bool,
    pub block: bool,
    pub confront: bool,
    pub start: bool,
}

pub fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    settings: Res<Settings>,
    mut intent: ResMut<Intent>,
) {
    *intent = Intent::default();
    if settings.autoplay {
        return;
    }
    let mut mv = Vec2::ZERO;
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        mv.y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        mv.y -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        mv.x += 1.0;
    }
    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        mv.x -= 1.0;
    }
    intent.mv = mv.clamp_length_max(1.0);
    intent.run = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    intent.jab = keys.just_pressed(KeyCode::KeyJ) || mouse.just_pressed(MouseButton::Left);
    intent.kick = keys.just_pressed(KeyCode::KeyK) || mouse.just_pressed(MouseButton::Right);
    intent.throw = keys.just_pressed(KeyCode::KeyL) || keys.just_pressed(KeyCode::KeyF);
    intent.block = keys.pressed(KeyCode::Space);
    intent.confront = keys.just_pressed(KeyCode::KeyE);
    intent.start = keys.just_pressed(KeyCode::Enter);
}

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
    intent: Res<Intent>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
    lib: Res<CharacterLibrary>,
    markers: Res<LevelMarkers>,
    settings: Res<Settings>,
    old: Query<Entity, Or<(With<Player>, With<Npc>, With<RagdollPart>, With<Ephemeral>)>>,
    mut nights: Local<u64>,
) {
    if !intent.start || !matches!(state.get(), GameState::Intro | GameState::NightSummary) {
        return;
    }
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
/// Walk clip speed (m/s) at playback speed 1, used to keep the feet planted.
const WALK_CLIP_SPEED: f32 = 1.45;
const RUN_CLIP_SPEED: f32 = 3.4;

/// Mara's steering, facing and moves.
///
/// Moves are decided first: a strike started this frame owns the animation
/// and the movement, even though its `Attack` component only lands when the
/// commands are applied.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn player_control(
    mut commands: Commands,
    time: Res<Time>,
    intent: Res<Intent>,
    state: Res<State<GameState>>,
    fight: Res<Fight>,
    mut player: Query<
        (
            Entity,
            &Transform,
            &mut Mover,
            &mut Anim,
            Option<&mut Attack>,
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
    let Ok((e, t, mut mover, mut anim, mut attack, stunned, blocking, mut health)) =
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

    // ---- Moves ----
    let wanted = if intent.jab {
        Some(Move::Jab)
    } else if intent.kick {
        Some(Move::Kick)
    } else if intent.throw {
        let close = opponent.is_some_and(|o| o.translation.distance(t.translation) < 1.5);
        close.then_some(Move::Throw)
    } else {
        None
    };
    let mut started = None;
    if let Some(m) = wanted
        && stunned.is_none()
        && !downed
    {
        match attack.as_deref_mut() {
            None => {
                started = Some(m);
                commands
                    .entity(e)
                    .insert(Attack::new(m))
                    .remove::<Blocking>();
                anim.replay(m.spec().clip);
                sfx.write(Sfx::Swing);
            }
            // Buffer one follow-up. Jab twice for jab -> cross; anything
            // else chains as pressed once the current move ends.
            Some(a) if a.queued.is_none() && a.t > 0.08 => {
                a.queued = Some(if a.kind == Move::Jab && m == Move::Jab {
                    Move::Cross
                } else {
                    m
                });
            }
            _ => {}
        }
    }
    let attack = attack.as_deref();
    let busy = started.is_some() || attack.is_some() || stunned.is_some() || downed;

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
    let target = if downed || stunned.is_some() {
        Vec3::ZERO
    } else if let Some(m) = started {
        // Step into a new strike along where it is aimed.
        let along = aim.map_or(fwd, |y| Vec3::new(y.sin(), 0.0, y.cos()));
        along * m.spec().step
    } else if let Some(a) = attack {
        if a.t < a.hit_frame {
            fwd * a.kind.spec().step
        } else {
            dir * RECOVERY_DRIFT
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

    mover.face = match opponent {
        Some(o) if fighting => Some(yaw_of(o.translation - t.translation)),
        _ if started.is_some() => aim.or(mover.face),
        // Hold the heading through a move or a stagger.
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
    for (e, mut t, mover, body) in &mut q {
        let v = Vec3::new(mover.velocity.x, 0.0, mover.velocity.z);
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
        commands.entity(e).remove::<(Attack, Blocking, Stunned)>();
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
    app.init_resource::<Intent>()
        .init_resource::<Downed>()
        .add_message::<Say>()
        .add_message::<Popup>()
        .add_message::<Sfx>()
        .add_systems(
            Update,
            (read_input, begin_night).chain().in_set(GameSet::Input),
        )
        .add_systems(
            Update,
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
