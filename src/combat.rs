//! combat_resolve: advances attacks, finds what they hit (Avian shape query),
//! applies blocks, counters, throws, knockouts and courage breaks, and ends
//! fights.

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    anim::{Anim, Clip},
    components::*,
    npc::{Fight, HState, Harasser, Knockdown, LINES_FLEE, LINES_GLOAT, unmark},
    ragdoll::MakeRagdoll,
    reputation::{NightStats, RepEvent, Reputation},
    states::{GameSet, GameState, on_street},
};

/// How a fight ended, for the crowd and the HUD.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FightOutcome {
    Knockout,
    HeRan,
    MaraDown,
}

#[derive(SystemParam)]
struct Outputs<'w> {
    say: MessageWriter<'w, Say>,
    popup: MessageWriter<'w, Popup>,
    sfx: MessageWriter<'w, Sfx>,
    rep_events: MessageWriter<'w, RepEvent>,
    outcome: MessageWriter<'w, FightOutcome>,
    ragdoll: MessageWriter<'w, MakeRagdoll>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn combat_resolve(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
    mut fight: ResMut<Fight>,
    mut rng: ResMut<Rng>,
    rep: Res<Reputation>,
    mut stats: ResMut<NightStats>,
    spatial: SpatialQuery,
    collider_of: Query<&ColliderOf>,
    mut attackers: Query<(Entity, &mut Attack, &Transform, Has<Player>)>,
    mut player: Query<(Entity, &Transform, &mut Health, Has<Blocking>), With<Player>>,
    mut harassers: Query<
        (
            &Transform,
            &mut Harasser,
            &mut Health,
            &mut Courage,
            Has<Telegraph>,
            Has<Stunned>,
        ),
        Without<Player>,
    >,
    mut anims: Query<&mut Anim>,
    out: Outputs,
) {
    let Outputs {
        mut say,
        mut popup,
        mut sfx,
        mut rep_events,
        mut outcome,
        mut ragdoll,
    } = out;
    let dt = time.delta_secs();
    let Ok((player_e, player_t, mut player_hp, player_blocking)) = player.single_mut() else {
        return;
    };
    let player_t = *player_t;

    // Collect hits first (attacks can't borrow their targets mutably at once).
    let mut hits: Vec<(Entity, Entity, Move, Vec3)> = Vec::new();
    // Animation changes, applied at the end (one mutable Anim query).
    let mut replays: Vec<(Entity, Clip)> = Vec::new();
    for (e, mut attack, t, is_player) in &mut attackers {
        attack.t += dt;
        if !attack.resolved && attack.t >= attack.hit_frame {
            attack.resolved = true;
            let fwd = forward_of(t);
            let spec = attack.kind.spec();
            if is_player {
                // Sphere where the fist/foot lands.
                let centre = t.translation + fwd * spec.reach * 0.7 + Vec3::Y * 1.1;
                let filter =
                    SpatialQueryFilter::from_mask(Layer::Character).with_excluded_entities([e]);
                let target = spatial
                    .shape_intersections(&Collider::sphere(0.5), centre, Quat::IDENTITY, &filter)
                    .into_iter()
                    .filter_map(|c| collider_of.get(c).ok().map(|o| o.body))
                    .find(|b| {
                        harassers.get(*b).is_ok_and(|(_, h, ..)| {
                            h.active()
                                && h.state != HState::Lurking
                                && h.state != HState::Approaching
                        })
                    });
                if let Some(target) = target {
                    hits.push((e, target, attack.kind, fwd));
                }
            } else {
                let to = player_t.translation - t.translation;
                if to.length() < spec.reach + 0.35 && fwd.dot(to.normalize_or_zero()) > 0.3 {
                    hits.push((e, player_e, attack.kind, fwd));
                }
            }
        }
        if attack.t >= attack.duration {
            let queued = attack.queued;
            commands.entity(e).remove::<Attack>();
            if let (Some(q), true) = (queued, *state.get() == GameState::Fighting || is_player) {
                commands.entity(e).insert(Attack::new(q));
                replays.push((e, q.spec().clip));
                sfx.write(Sfx::Swing);
            }
        }
    }

    for (attacker, target, kind, fwd) in hits {
        let spec = kind.spec();
        if target == player_e {
            // ---- He hits Mara ----
            let Ok((ht, mut h, _, _, _, _)) = harassers.get_mut(attacker) else {
                continue;
            };
            let facing = forward_of(&player_t)
                .dot((ht.translation - player_t.translation).normalize_or_zero())
                > 0.2;
            if player_blocking && facing {
                sfx.write(Sfx::Block);
                if kind == Move::Hook {
                    commands
                        .entity(attacker)
                        .insert(Stunned(Timer::from_seconds(1.25, TimerMode::Once)))
                        .remove::<Attack>();
                    replays.push((attacker, Clip::Stagger));
                    popup.write(Popup {
                        at: ht.translation + Vec3::Y * 2.0,
                        text: "BLOCKED - he's open!".into(),
                        color: Color::srgb(0.5, 0.9, 1.0),
                    });
                }
                player_hp.hp -= 1.0;
                continue;
            }
            player_hp.hp -= spec.damage;
            fight.damage_taken += spec.damage;
            sfx.write(Sfx::Hit);
            replays.push((player_e, Clip::Hit));
            if player_hp.hp <= 0.0 {
                player_hp.hp = 0.0;
                h.set(HState::Gloating);
                say.write(Say {
                    who: attacker,
                    text: rng.pick(&LINES_GLOAT).to_string(),
                    harasser: true,
                });
                fight.opponent = None;
                stats.downed += 1;
                outcome.write(FightOutcome::MaraDown);
                next.set(GameState::Downed);
                info!("Mara went down");
            }
        } else {
            // ---- Mara hits him ----
            let Ok((ht, mut h, mut hp, mut courage, telegraphed, stunned)) =
                harassers.get_mut(target)
            else {
                continue;
            };
            let at = ht.translation + Vec3::Y * 2.0;
            let mut dmg = spec.damage;
            if telegraphed {
                dmg *= 1.6;
                commands
                    .entity(target)
                    .remove::<(Attack, Telegraph)>()
                    .insert(Stunned(Timer::from_seconds(0.8, TimerMode::Once)));
                if let Some(g) = h.glow.take() {
                    commands.entity(g).despawn();
                }
                popup.write(Popup {
                    at,
                    text: "COUNTER!".into(),
                    color: Color::srgb(1.0, 0.85, 0.2),
                });
            } else if stunned {
                dmg *= 1.3;
            }
            // Strike first: hitting a marked man starts the fight.
            if *state.get() == GameState::Walking && h.state != HState::Fighting {
                fight.opponent = Some(target);
                fight.damage_taken = 0.0;
                h.set(HState::Fighting);
                h.attack_cd = 1.1;
                next.set(GameState::Fighting);
                popup.write(Popup {
                    at: at + Vec3::Y * 0.3,
                    text: "Strike first".into(),
                    color: Color::WHITE,
                });
                info!("Mara struck first");
            }
            hp.hp -= dmg;
            courage.0 -= dmg * 1.15 + rep.0 as f32 * 0.04;
            if kind == Move::Throw {
                sfx.write(Sfx::BodyFall);
                commands
                    .entity(target)
                    .insert((
                        Knockdown(0.0),
                        Stunned(Timer::from_seconds(2.8, TimerMode::Once)),
                    ))
                    .remove::<(Attack, Telegraph)>();
                replays.push((target, Clip::Fall));
                popup.write(Popup {
                    at,
                    text: "THROW".into(),
                    color: Color::srgb(1.0, 0.85, 0.2),
                });
            } else {
                sfx.write(Sfx::Hit);
                replays.push((
                    target,
                    if telegraphed {
                        Clip::Stagger
                    } else {
                        Clip::Hit
                    },
                ));
            }

            if hp.hp <= 0.0 {
                h.set(HState::KnockedOut);
                unmark(&mut commands, target, &mut h);
                ragdoll.write(MakeRagdoll {
                    root: target,
                    impulse: fwd * 3.5 + Vec3::Y * 1.5,
                });
                rep_events.write(RepEvent {
                    amount: 15,
                    reason: "Knockout",
                });
                stats.knockouts += 1;
                stats.handled += 1;
                finish_win(
                    &mut fight,
                    &mut next,
                    &mut rep_events,
                    &mut outcome,
                    FightOutcome::Knockout,
                );
                info!("knockout");
            } else if courage.0 <= 0.0 && kind != Move::Throw {
                h.set(HState::Fleeing);
                unmark(&mut commands, target, &mut h);
                commands
                    .entity(target)
                    .remove::<(Attack, Stunned, Knockdown)>();
                say.write(Say {
                    who: target,
                    text: rng.pick(&LINES_FLEE).to_string(),
                    harasser: true,
                });
                rep_events.write(RepEvent {
                    amount: 10,
                    reason: "He ran",
                });
                stats.ran += 1;
                stats.handled += 1;
                finish_win(
                    &mut fight,
                    &mut next,
                    &mut rep_events,
                    &mut outcome,
                    FightOutcome::HeRan,
                );
                info!("he ran");
            }
        }
    }

    for (e, clip) in replays {
        if let Ok(mut a) = anims.get_mut(e) {
            a.replay(clip);
        }
    }
}

fn finish_win(
    fight: &mut Fight,
    next: &mut NextState<GameState>,
    rep_events: &mut MessageWriter<RepEvent>,
    outcome: &mut MessageWriter<FightOutcome>,
    how: FightOutcome,
) {
    if fight.damage_taken <= 0.0 {
        rep_events.write(RepEvent {
            amount: 10,
            reason: "Untouched",
        });
    }
    fight.opponent = None;
    outcome.write(how);
    next.set(GameState::Walking);
}

/// Hit reactions shouldn't stick: return Mara to her stance after a flinch.
fn player_hit_recovery(mut q: Query<&mut Anim, (With<Player>, Without<Attack>)>) {
    for mut a in &mut q {
        if a.current() == Clip::Hit && a.elapsed > 0.4 {
            a.play(Clip::FightIdle);
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_message::<FightOutcome>().add_systems(
        Update,
        (combat_resolve, player_hit_recovery)
            .chain()
            .in_set(GameSet::CombatResolve)
            .run_if(on_street),
    );
}
