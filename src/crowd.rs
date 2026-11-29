//! crowd_react: bystanders stop to watch a fight, call out, cheer when Mara
//! wins, then go on their way.

use bevy::prelude::*;

use crate::{
    anim::{Anim, Clip},
    combat::FightOutcome,
    components::*,
    npc::{Fight, Pedestrian},
    states::{GameSet, GameState, on_street},
};

const CALLOUTS: [&str; 7] = [
    "Hey! Leave her alone!",
    "Back off, man!",
    "Whoa, whoa!",
    "Get him!",
    "You got this!",
    "Somebody do something!",
    "He started it!",
];
const CHEERS: [&str; 5] = [
    "YES!",
    "That's right!",
    "Don't come back!",
    "Wooo!",
    "Respect.",
];
const WORRIED: [&str; 3] = ["Oh no...", "Somebody help her!", "Are you okay?"];

#[derive(Default)]
struct CrowdClock {
    callout: f32,
    release: f32,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn crowd_react(
    time: Res<Time>,
    state: Res<State<GameState>>,
    fight: Res<Fight>,
    mut rng: ResMut<Rng>,
    mut clock: Local<CrowdClock>,
    mut outcomes: MessageReader<FightOutcome>,
    player: Query<&Transform, (With<Player>, Without<Pedestrian>)>,
    others: Query<&Transform, (Without<Player>, Without<Pedestrian>)>,
    mut peds: Query<(Entity, &mut Transform, &mut Pedestrian, &mut Anim)>,
    mut say: MessageWriter<Say>,
    mut sfx: MessageWriter<Sfx>,
) {
    let dt = time.delta_secs();
    let Ok(p) = player.single() else { return };
    let opponent = fight.opponent.and_then(|o| others.get(o).ok());
    let centre = match opponent {
        Some(o) => (p.translation + o.translation) * 0.5,
        None => p.translation,
    };

    // Gather when a fight is on.
    if *state.get() == GameState::Fighting && opponent.is_some() {
        clock.release = 0.0;
        for (_, t, mut ped, _) in &mut peds {
            if ped.spectate.is_none() && t.translation.distance(centre) < 24.0 {
                let angle = rng.range(0.0, std::f32::consts::TAU);
                let radius = rng.range(4.0, 6.5);
                let mut spot = centre + Vec3::new(angle.cos(), 0.0, angle.sin()) * radius;
                spot.x = spot.x.clamp(-7.0, 7.0);
                ped.spectate = Some(spot);
            }
        }
        clock.callout -= dt;
        if clock.callout <= 0.0 {
            clock.callout = rng.range(1.8, 3.2);
            let watchers: Vec<Entity> = peds
                .iter()
                .filter(|(_, _, p, _)| p.spectate.is_some())
                .map(|(e, ..)| e)
                .collect();
            if !watchers.is_empty() {
                let who = *rng.pick(&watchers);
                say.write(Say {
                    who,
                    text: rng.pick(&CALLOUTS).to_string(),
                    harasser: false,
                });
            }
        }
    }

    for outcome in outcomes.read() {
        let watchers: Vec<Entity> = peds
            .iter()
            .filter(|(_, _, p, _)| p.spectate.is_some())
            .map(|(e, ..)| e)
            .collect();
        match outcome {
            FightOutcome::Knockout | FightOutcome::HeRan => {
                if !watchers.is_empty() {
                    sfx.write(Sfx::Cheer);
                }
                for (i, &who) in watchers.iter().enumerate().take(3) {
                    say.write(Say {
                        who,
                        text: CHEERS[(i + rng.next_u64() as usize) % CHEERS.len()].to_string(),
                        harasser: false,
                    });
                }
                for (_, _, mut ped, _) in &mut peds {
                    if ped.spectate.is_some() {
                        ped.cheer = rng.range(2.5, 4.0);
                    }
                }
            }
            FightOutcome::MaraDown => {
                if let Some(&who) = watchers.first() {
                    say.write(Say {
                        who,
                        text: rng.pick(&WORRIED).to_string(),
                        harasser: false,
                    });
                }
            }
        }
    }

    // Spectator behaviour.
    if *state.get() != GameState::Fighting {
        clock.release += dt;
    }
    for (_, mut t, mut ped, mut anim) in &mut peds {
        let Some(spot) = ped.spectate else { continue };
        let to_spot = Vec3::new(spot.x - t.translation.x, 0.0, spot.z - t.translation.z);
        if ped.cheer > 0.0 {
            ped.cheer -= dt;
            anim.play(Clip::Taunt);
            anim.speed = 1.3;
        } else if to_spot.length() > 0.3 {
            let step = to_spot.normalize() * 2.0 * dt;
            t.translation += step.clamp_length_max(to_spot.length());
            t.rotation = Quat::from_rotation_y(yaw_of(to_spot));
            anim.play(Clip::Walk);
            anim.speed = 1.3;
            continue;
        } else {
            anim.play(if (t.translation.x * 3.1).sin() > 0.0 {
                Clip::Talk
            } else {
                Clip::Idle
            });
            anim.speed = 1.0;
        }
        let look = centre - t.translation;
        t.rotation = t
            .rotation
            .slerp(Quat::from_rotation_y(yaw_of(look)), 1.0 - (-5.0 * dt).exp());
        if clock.release > 4.5 && ped.cheer <= 0.0 {
            ped.spectate = None;
            ped.lane = t.translation.x.clamp(-6.7, 6.7);
            if ped.lane.abs() < 4.5 {
                ped.lane = 4.8f32.copysign(ped.lane);
            }
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        crowd_react.in_set(GameSet::CrowdReact).run_if(on_street),
    );
}
