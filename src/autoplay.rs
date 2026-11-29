//! `--autoplay`: a bot walks Mara home and handles each encounter a
//! different way (confront, strike first, ignore), so every path through the
//! loop runs without a human. `--shots DIR` saves a screenshot every few
//! seconds (works with or without the bot); F12 saves one on demand.
//! `--exit-after SECS` quits.

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};

use crate::{
    Settings,
    components::*,
    input::{InputBuffer, Intent},
    level::SIDEWALK_X,
    npc::{Fight, HState, Harasser},
    states::{GameSet, GameState},
};

#[derive(Default)]
struct Bot {
    state_t: f32,
    last_state: Option<GameState>,
    handled: Vec<Entity>,
    attack_t: f32,
    combo: usize,
    telegraphs_seen: u32,
    /// How this telegraphed hook is answered: block, counter or dodge.
    answer: Answer,
    dodged: bool,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Answer {
    #[default]
    None,
    Block,
    Counter,
    Dodge,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive(
    time: Res<Time>,
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    fight: Res<Fight>,
    mut intent: ResMut<Intent>,
    mut buffer: ResMut<InputBuffer>,
    mut bot: Local<Bot>,
    player: Query<&Transform, With<Player>>,
    harassers: Query<
        (Entity, &Transform, &Harasser, Option<&Attack>, Has<Stunned>),
        Without<Player>,
    >,
) {
    if !settings.autoplay {
        return;
    }
    *intent = Intent::default();
    let mut press = |p: Press, when: bool| {
        if when {
            buffer.push(p);
        }
    };
    let s = *state.get();
    if bot.last_state != Some(s) {
        bot.last_state = Some(s);
        bot.state_t = 0.0;
    }
    bot.state_t += time.delta_secs();
    match s {
        GameState::Intro => press(Press::Start, bot.state_t > 2.0),
        GameState::NightSummary => press(
            Press::Start,
            bot.state_t > 6.0 && settings.exit_after.is_none(),
        ),
        GameState::Walking => {
            let Ok(p) = player.single() else { return };
            intent.mv = Vec2::new(
                ((-SIDEWALK_X + 0.3) - p.translation.x).clamp(-1.0, 1.0) * 0.8,
                1.0,
            );
            // Jog the calm stretches so a full night fits in a short test run.
            intent.run = !harassers
                .iter()
                .any(|(_, t, h, ..)| h.active() && t.translation.distance(p.translation) < 14.0);
            // Deal with whoever is bothering us. Policy cycles per encounter.
            for (e, t, h, ..) in &harassers {
                let d = t.translation.distance(p.translation);
                if !matches!(h.state, HState::Harassing | HState::Gloating) || d > 4.0 {
                    continue;
                }
                if h.state == HState::Gloating {
                    press(Press::Confront, true);
                    continue;
                }
                let idx = match bot.handled.iter().position(|x| *x == e) {
                    Some(i) => i,
                    None => {
                        bot.handled.push(e);
                        bot.handled.len() - 1
                    }
                };
                match idx % 4 {
                    0 => {
                        // Confront: stop, face him, press E.
                        intent.mv = Vec2::ZERO;
                        press(Press::Confront, bot.state_t > 1.5);
                    }
                    1 => {
                        // Strike first: walk at him and jab on the move.
                        let dir = (t.translation - p.translation).with_y(0.0);
                        let n = dir.normalize_or_zero();
                        intent.mv = if dir.length() > 1.0 {
                            Vec2::new(n.x, -n.z)
                        } else {
                            Vec2::ZERO
                        };
                        press(Press::Jab, dir.length() < 1.6);
                    }
                    2 => {
                        // Ignore: keep walking (step round a blocker via the road side).
                        if h.kind == crate::npc::HarassKind::Block && d < 2.5 {
                            intent.mv.x = 1.0;
                        }
                        intent.run = true;
                    }
                    _ => {
                        intent.mv = Vec2::ZERO;
                        press(Press::Confront, bot.state_t > 1.0);
                    }
                }
            }
        }
        GameState::Fighting if settings.bot_passive => {}
        GameState::Fighting => {
            let Ok(p) = player.single() else { return };
            let Some((_, t, _, his_attack, stunned)) =
                fight.opponent.and_then(|o| harassers.get(o).ok())
            else {
                return;
            };
            let dir = (t.translation - p.translation).with_y(0.0);
            let dist = dir.length();
            bot.attack_t -= time.delta_secs();
            // His hook, from the wind-up until it has landed or missed.
            let hook = his_attack.filter(|a| a.kind == Move::Hook && a.phase() <= Phase::Active);
            if let Some(hook) = hook {
                // Answer each hook a different way: block, counter, dodge.
                // A defending bot (--bot-defend) never counters.
                if bot.answer == Answer::None {
                    bot.telegraphs_seen += 1;
                    bot.dodged = false;
                    bot.answer = match (settings.bot_defend, bot.telegraphs_seen % 3) {
                        (true, n) if n % 2 == 0 => Answer::Block,
                        (true, _) => Answer::Dodge,
                        (_, 0) => Answer::Block,
                        (_, 1) => Answer::Counter,
                        _ => Answer::Dodge,
                    };
                }
                match bot.answer {
                    // Counter only during the telegraph (the wind-up).
                    Answer::Counter => {
                        if bot.attack_t <= 0.0 && hook.t < hook.spec().startup - 0.05 {
                            press(Press::Jab, true);
                            bot.attack_t = 0.3;
                        }
                    }
                    Answer::Dodge => {
                        // Step sideways just before it lands.
                        if hook.t > 0.62 && !bot.dodged {
                            let n = dir.normalize_or_zero();
                            intent.mv = Vec2::new(-n.z, -n.x);
                            press(Press::Dodge, true);
                            bot.dodged = true;
                        }
                    }
                    _ => intent.block = true,
                }
                return;
            }
            bot.answer = Answer::None;
            if settings.bot_defend {
                // Hold the guard up against his quick jabs too.
                intent.block = his_attack.is_some();
                return;
            }
            if dist > 1.3 {
                let n = dir.normalize();
                intent.mv = Vec2::new(n.x, -n.z);
            } else if bot.attack_t <= 0.0 {
                let seq = [0, 0, 1, 0, 2];
                press(
                    match seq[bot.combo % seq.len()] {
                        0 => Press::Jab,
                        1 => Press::Kick,
                        _ => Press::Throw,
                    },
                    true,
                );
                bot.combo += 1;
                bot.attack_t = if stunned { 0.35 } else { 0.55 };
            }
        }
        _ => {}
    }
}

#[derive(Default)]
struct Shots {
    t: f32,
    n: u32,
    periodic: u32,
    impacts: u32,
    pending: Vec<(f32, String)>,
}

/// Impact screenshots per run (they catch the hitstop frame and its flash).
const IMPACT_SHOTS: u32 = 6;

#[allow(clippy::too_many_arguments)]
fn screenshots(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<Settings>,
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    mut outcomes: MessageReader<crate::combat::FightOutcome>,
    mut impacts: MessageReader<crate::combat::Impact>,
    mut shots: Local<Shots>,
    mut exit: MessageWriter<AppExit>,
) {
    shots.t += time.delta_secs();
    let dir = settings
        .shots
        .clone()
        .unwrap_or_else(|| "screenshots".into());
    // Extra shots shortly after the interesting moments.
    if settings.shots.is_some() {
        for o in outcomes.read() {
            let t = shots.t;
            shots
                .pending
                .push((t + 0.9, format!("{o:?}").to_lowercase()));
        }
        for i in impacts.read() {
            if shots.impacts < IMPACT_SHOTS {
                shots.impacts += 1;
                let t = shots.t;
                shots
                    .pending
                    .push((t, format!("impact_{:?}", i.kind).to_lowercase()));
            }
        }
        if state.is_changed() {
            let t = shots.t;
            shots
                .pending
                .push((t + 1.2, format!("{:?}", state.get()).to_lowercase()));
        }
    }
    let now = shots.t;
    let due: Vec<String> = shots
        .pending
        .iter()
        .filter(|(t, _)| *t <= now)
        .map(|(_, l)| l.clone())
        .collect();
    shots.pending.retain(|(t, _)| *t > now);
    let periodic = settings.shots.is_some() && shots.t >= 3.0 * (shots.periodic + 1) as f32;
    let mut labels: Vec<String> = due;
    if periodic {
        shots.periodic += 1;
        labels.push("tick".into());
    }
    if keys.just_pressed(KeyCode::F12) {
        labels.push("manual".into());
    }
    for label in labels {
        let _ = std::fs::create_dir_all(&dir);
        let path = format!("{dir}/shot_{:03}_{label}.png", shots.n);
        shots.n += 1;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if let Some(limit) = settings.exit_after
        && time.elapsed_secs() > limit
    {
        exit.write(AppExit::Success);
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        drive
            .in_set(GameSet::Input)
            .before(crate::player::begin_night),
    )
    .add_systems(Update, screenshots);
}
