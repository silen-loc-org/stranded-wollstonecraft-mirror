//! HUD (reputation, distance home, health, opponent bars, prompts,
//! subtitles), world-anchored popups and speech, the intro card and the
//! night summary at the door.

use bevy::prelude::*;

use crate::{
    anim::Anim,
    camera::MainCamera,
    components::*,
    level::LevelMarkers,
    npc::{Fight, HState, Harasser},
    reputation::{NightStats, Reputation},
    states::{GameSet, GameState},
};

/// UI that belongs to one night and is cleared when a new walk starts.
#[derive(Component)]
pub struct Ephemeral;

#[derive(Component)]
struct HudRoot;
#[derive(Component)]
struct IntroRoot;
#[derive(Component)]
struct SummaryRoot;
#[derive(Component)]
struct DownedRoot;
#[derive(Component)]
struct LoadingRoot;
#[derive(Component)]
struct RepText;
#[derive(Component)]
struct HomeText;
#[derive(Component)]
struct PlayerBar;
#[derive(Component)]
struct OppPanel;
#[derive(Component)]
struct OppBar;
#[derive(Component)]
struct CourageBar;
#[derive(Component)]
struct Subtitle(f32);
#[derive(Component)]
struct Prompt;
#[derive(Component)]
struct Feed;
#[derive(Component)]
struct SummaryText;
#[derive(Component)]
struct IntroRep;

/// Text pinned to a world position (or following an entity's head).
#[derive(Component)]
struct WorldText {
    at: Vec3,
    follow: Option<Entity>,
    age: f32,
    life: f32,
}

const INK: Color = Color::srgb(0.93, 0.93, 0.9);
const DIM: Color = Color::srgba(0.85, 0.87, 0.9, 0.7);
const TEAL: Color = Color::srgb(0.25, 0.8, 0.75);
const RED: Color = Color::srgb(1.0, 0.3, 0.25);

fn text(s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    )
}

fn bar(marker: impl Component, color: Color, width: f32) -> impl Bundle {
    (
        Node {
            width: px(width),
            height: px(8),
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.12)),
        children![(
            marker,
            Node {
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(color)
        )],
    )
}

fn setup(mut commands: Commands) {
    // Loading card.
    commands.spawn((
        LoadingRoot,
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgb(0.01, 0.012, 0.02)),
        children![text("Loading Kestrel Avenue...", 22.0, DIM)],
    ));

    // HUD.
    commands
        .spawn((
            HudRoot,
            Node {
                width: percent(100),
                height: percent(100),
                position_type: PositionType::Absolute,
                ..default()
            },
            Visibility::Hidden,
        ))
        .with_children(|hud| {
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(24),
                    top: px(20),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4),
                    ..default()
                },
                children![
                    (RepText, text("REPUTATION 0", 20.0, TEAL)),
                    (HomeText, text("HOME 260 m", 16.0, DIM)),
                ],
            ));
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(24),
                    bottom: px(24),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    ..default()
                },
                children![text("MARA", 14.0, DIM), bar(PlayerBar, TEAL, 240.0)],
            ));
            hud.spawn((
                OppPanel,
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    top: px(20),
                    left: percent(50),
                    margin: UiRect::left(px(-150)),
                    width: px(300),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(5),
                    align_items: AlignItems::Center,
                    ..default()
                },
                children![
                    text("HIM", 14.0, RED),
                    bar(OppBar, RED, 300.0),
                    text("nerve", 11.0, DIM),
                    bar(CourageBar, Color::srgb(1.0, 0.75, 0.3), 300.0),
                ],
            ));
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(70),
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(10),
                    ..default()
                },
                children![
                    (Subtitle(0.0), text("", 22.0, INK)),
                    (Prompt, text("", 16.0, DIM))
                ],
            ));
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(24),
                    top: px(20),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    ..default()
                },
                children![(Feed, text("", 15.0, Color::srgb(0.45, 1.0, 0.75)))],
            ));
        });

    // Intro card.
    commands.spawn((
        IntroRoot,
        Visibility::Hidden,
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            padding: UiRect::left(px(90)),
            row_gap: px(14),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
        children![
            text("WOLLSTONECRAFT", 64.0, INK),
            text("Kestrel Avenue, 11:40 pm. Rain. Home is 260 metres away.", 20.0, DIM),
            (IntroRep, text("", 18.0, TEAL)),
            text(
                "WASD walk  |  Shift run  |  E confront  |  J / LMB jab (twice: cross)\nK / RMB kick  |  L / F throw (close)  |  Space block  |  C / Alt dodge\nHe glows red before a big hook: block it, dodge it, or hit him during the wind-up.",
                15.0,
                DIM
            ),
            text("Press Enter to walk home", 22.0, INK),
        ],
    ));

    // Summary card.
    commands.spawn((
        SummaryRoot,
        Visibility::Hidden,
        Node {
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            padding: UiRect::left(px(90)),
            row_gap: px(12),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
        children![
            text("1147 KESTREL", 48.0, TEAL),
            (SummaryText, text("", 20.0, INK)),
            text("Press Enter to walk it again", 20.0, DIM),
        ],
    ));

    // Downed overlay.
    commands.spawn((
        DownedRoot,
        Visibility::Hidden,
        Node {
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(Color::srgba(0.35, 0.0, 0.0, 0.25)),
        children![text("Down. Get up.", 34.0, INK)],
    ));
}

fn show_for_state(
    state: Res<State<GameState>>,
    mut loading: Query<
        &mut Visibility,
        (
            With<LoadingRoot>,
            Without<HudRoot>,
            Without<IntroRoot>,
            Without<SummaryRoot>,
            Without<DownedRoot>,
        ),
    >,
    mut hud: Query<
        &mut Visibility,
        (
            With<HudRoot>,
            Without<IntroRoot>,
            Without<SummaryRoot>,
            Without<DownedRoot>,
        ),
    >,
    mut intro: Query<&mut Visibility, (With<IntroRoot>, Without<SummaryRoot>, Without<DownedRoot>)>,
    mut summary: Query<&mut Visibility, (With<SummaryRoot>, Without<DownedRoot>)>,
    mut downed: Query<&mut Visibility, With<DownedRoot>>,
) {
    if !state.is_changed() {
        return;
    }
    let s = *state.get();
    let vis = |on: bool| {
        if on {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for mut v in &mut loading {
        *v = vis(s == GameState::Loading);
    }
    for mut v in &mut hud {
        *v = vis(matches!(
            s,
            GameState::Walking | GameState::Fighting | GameState::Downed
        ));
    }
    for mut v in &mut intro {
        *v = vis(s == GameState::Intro);
    }
    for mut v in &mut summary {
        *v = vis(s == GameState::NightSummary);
    }
    for mut v in &mut downed {
        *v = vis(s == GameState::Downed);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_hud(
    time: Res<Time>,
    state: Res<State<GameState>>,
    rep: Res<Reputation>,
    stats: Res<NightStats>,
    markers: Res<LevelMarkers>,
    fight: Res<Fight>,
    player: Query<(&Transform, &Health), With<Player>>,
    harassers: Query<(&Transform, &Harasser, &Health, &Courage, Has<Marked>), Without<Player>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<RepText>>,
        Query<&mut Text, With<HomeText>>,
        Query<(&mut Text, &mut TextColor, &mut Subtitle)>,
        Query<&mut Text, With<Prompt>>,
        Query<&mut Text, With<Feed>>,
        Query<&mut Text, With<IntroRep>>,
        Query<&mut Text, With<SummaryText>>,
    )>,
    mut bars: ParamSet<(
        Query<&mut Node, With<PlayerBar>>,
        Query<&mut Node, With<OppBar>>,
        Query<&mut Node, With<CourageBar>>,
    )>,
    mut opp_panel: Query<&mut Visibility, With<OppPanel>>,
) {
    let s = *state.get();
    for mut t in &mut texts.p0() {
        t.0 = format!("REPUTATION {}", rep.0);
    }
    for mut t in &mut texts.p5() {
        t.0 = if rep.0 > 0 {
            format!(
                "Reputation {}: more of them back down when you confront them.",
                rep.0
            )
        } else {
            String::new()
        };
    }
    for mut t in &mut texts.p6() {
        t.0 = format!(
            "Harassers handled   {}\nKnockouts           {}\nRan from you        {}\nTalked down         {}\nLeft alone          {}\nTimes you went down {}\n\nReputation  +{}   (total {})",
            stats.handled,
            stats.knockouts,
            stats.ran,
            stats.talked_down,
            stats.ignored,
            stats.downed,
            stats.rep_gained,
            rep.0
        );
    }
    let Ok((pt, ph)) = player.single() else {
        return;
    };
    let left = (markers.total() - markers.progress(pt.translation)).max(0.0);
    for mut t in &mut texts.p1() {
        t.0 = format!("HOME {left:.0} m");
    }
    for mut n in &mut bars.p0() {
        n.width = percent(ph.frac() * 100.0);
    }

    // Subtitle fades.
    for (mut t, mut c, mut sub) in &mut texts.p2() {
        sub.0 -= time.delta_secs();
        if sub.0 <= 0.0 {
            t.0.clear();
        }
        c.0 = c.0.with_alpha(sub.0.clamp(0.0, 1.0));
    }

    // Context prompt.
    let near = harassers
        .iter()
        .filter(|(t, h, ..)| {
            t.translation.distance(pt.translation) < 4.5
                && matches!(h.state, HState::Harassing | HState::Gloating)
        })
        .count()
        > 0;
    let prompt = match s {
        GameState::Walking if near => "[E] Confront     [J] Strike first     or keep walking",
        GameState::Fighting => {
            "[J] jab/cross  [K] kick  [L] throw  [Space] block  [C] dodge  |  red glow = hook coming"
        }
        _ => "",
    };
    for mut t in &mut texts.p3() {
        t.0 = prompt.to_string();
    }
    for mut t in &mut texts.p4() {
        t.0 = stats
            .feed
            .iter()
            .rev()
            .take(4)
            .map(|(a, r)| format!("+{a} {r}"))
            .collect::<Vec<_>>()
            .join("\n");
    }

    // Opponent bars.
    let opp = fight.opponent.and_then(|o| harassers.get(o).ok());
    for mut v in &mut opp_panel {
        *v = if opp.is_some() && s == GameState::Fighting {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
    if let Some((_, _, hp, courage, _)) = opp {
        for mut n in &mut bars.p1() {
            n.width = percent(hp.frac() * 100.0);
        }
        for mut n in &mut bars.p2() {
            n.width = percent((courage.0 / 100.0).clamp(0.0, 1.0) * 100.0);
        }
    }
}

fn spawn_speech(
    mut commands: Commands,
    mut says: MessageReader<Say>,
    mut popups: MessageReader<Popup>,
    mut subtitle: Query<(&mut Text, &mut Subtitle)>,
    speakers: Query<&Transform>,
) {
    for s in says.read() {
        if let Ok((mut t, mut sub)) = subtitle.single_mut() {
            t.0 = format!("{}{}", if s.harasser { "HIM: " } else { "" }, s.text);
            sub.0 = 3.5;
        }
        let at = speakers
            .get(s.who)
            .map(|t| t.translation)
            .unwrap_or_default();
        commands.spawn((
            Ephemeral,
            WorldText {
                at,
                follow: Some(s.who),
                age: 0.0,
                life: 2.8,
            },
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            text(
                s.text.clone(),
                if s.harasser { 17.0 } else { 15.0 },
                if s.harasser {
                    Color::srgb(1.0, 0.55, 0.5)
                } else {
                    INK
                },
            ),
        ));
    }
    for p in popups.read() {
        commands.spawn((
            Ephemeral,
            WorldText {
                at: p.at,
                follow: None,
                age: 0.0,
                life: 1.6,
            },
            Node {
                position_type: PositionType::Absolute,
                ..default()
            },
            text(p.text.clone(), 22.0, p.color),
        ));
    }
}

fn place_world_text(
    mut commands: Commands,
    time: Res<Time>,
    cam: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    owners: Query<&GlobalTransform, With<Anim>>,
    mut q: Query<(
        Entity,
        &mut WorldText,
        &mut Node,
        &mut TextColor,
        &ComputedNode,
    )>,
) {
    let Ok((camera, cam_t)) = cam.single() else {
        return;
    };
    for (e, mut w, mut node, mut color, computed) in &mut q {
        w.age += time.delta_secs();
        if w.age > w.life {
            commands.entity(e).despawn();
            continue;
        }
        let base = match w.follow.and_then(|f| owners.get(f).ok()) {
            Some(g) => g.translation() + Vec3::Y * 2.05,
            None => w.at,
        };
        let world = base + Vec3::Y * (w.age * 0.25);
        match camera.world_to_viewport(cam_t, world) {
            Ok(v) => {
                let size = computed.size() * computed.inverse_scale_factor();
                node.left = px(v.x - size.x * 0.5);
                node.top = px(v.y - size.y);
                let fade = ((w.life - w.age) / 0.5).clamp(0.0, 1.0);
                color.0 = color.0.with_alpha(fade);
            }
            Err(_) => color.0 = color.0.with_alpha(0.0),
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(
        Update,
        (show_for_state, spawn_speech, update_hud, place_world_text)
            .chain()
            .in_set(GameSet::Ui),
    );
}
