//! Wollstonecraft: a walk home on a rainy night, and what Mara does about the
//! men who won't leave her alone.
//!
//! Module map (see docs/SPEC.md for the full design):
//!   states      game states + the per-frame system order
//!   components  shared ECS components (Player, Npc, Marked, Health, ...)
//!   loading     glTF / animation graph / audio loading
//!   level       Kestrel Avenue scene, Skein hooks, lights, camera rig
//!   materials   wet street, skin and hair WGSL materials
//!   anim        animation-graph driver shared by every character
//!   input       held controls + the input buffer
//!   player      Mara's movement and moves
//!   npc         pedestrians, harass_trigger and harasser AI
//!   combat      hit resolution, telegraphs, counters, outcomes
//!   feel        hitstop, camera shake, impact flashes
//!   ragdoll     Avian ragdolls on knockout
//!   crowd       bystanders gather, call out and cheer
//!   reputation  rewards + persistence across walks
//!   camera      follow / fight framing camera
//!   ui          HUD, intro and night summary
//!   audio       Kira ambience and one-shots
//!   rain        rain streaks
//!   autoplay    scripted bot + screenshots for headless QA

// Bevy systems take many parameters and nested query types by design.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod anim;
mod audio;
mod autoplay;
mod camera;
mod combat;
mod components;
mod crowd;
mod feel;
mod input;
mod level;
mod loading;
mod materials;
mod npc;
mod player;
mod ragdoll;
mod rain;
mod reputation;
mod states;
mod ui;

use avian3d::prelude::*;
use bevy::{pbr::DefaultOpaqueRendererMethod, prelude::*, window::WindowResolution};

/// Command-line settings.
#[derive(Resource, Clone, Debug)]
pub struct Settings {
    /// Forward rendering with MSAA (hair uses alpha-to-coverage), no SSR.
    pub forward: bool,
    /// A bot plays the game (for QA / demos).
    pub autoplay: bool,
    /// Write a screenshot every few seconds into this directory.
    pub shots: Option<String>,
    /// Quit after this many seconds.
    pub exit_after: Option<f32>,
    /// Draw Avian collider gizmos.
    pub physics_debug: bool,
    /// Bot never fights back (QA for the downed path).
    pub bot_passive: bool,
    /// Bot only defends: blocks and dodges, never strikes (QA for defence).
    pub bot_defend: bool,
    pub seed: u64,
}

impl Settings {
    fn from_args() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let flag = |name: &str| args.iter().any(|a| a == name);
        let value = |name: &str| {
            args.iter()
                .position(|a| a == name)
                .and_then(|i| args.get(i + 1).cloned())
        };
        Self {
            forward: flag("--forward"),
            autoplay: flag("--autoplay"),
            shots: value("--shots"),
            exit_after: value("--exit-after").and_then(|v| v.parse().ok()),
            physics_debug: flag("--physics-debug"),
            bot_passive: flag("--bot-passive"),
            bot_defend: flag("--bot-defend"),
            seed: value("--seed")
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(1147)
                }),
        }
    }
}

fn main() {
    let settings = Settings::from_args();
    let mut app = App::new();
    if !settings.forward {
        // Deferred is what screen-space reflections need for the wet street.
        app.insert_resource(DefaultOpaqueRendererMethod::deferred());
    }
    app.insert_resource(ClearColor(Color::srgb(0.010, 0.012, 0.020)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb(0.55, 0.62, 0.85),
            brightness: 90.0,
            ..default()
        })
        .insert_resource(settings.clone())
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Wollstonecraft".into(),
                resolution: WindowResolution::new(1600, 900),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            // Gameplay runs on the fixed tick; interpolate every body's
            // transform between ticks so motion stays smooth on screen.
            PhysicsPlugins::default().set(PhysicsInterpolationPlugin::interpolate_all()),
            bevy_kira_audio::AudioPlugin,
            bevy_skein::SkeinPlugin::default(),
        ))
        .add_plugins((
            states::plugin,
            input::plugin,
            loading::plugin,
            materials::plugin,
            level::plugin,
            anim::plugin,
            player::plugin,
            npc::plugin,
            combat::plugin,
            ragdoll::plugin,
            crowd::plugin,
        ))
        .add_plugins((
            reputation::plugin,
            camera::plugin,
            ui::plugin,
            audio::plugin,
            rain::plugin,
            autoplay::plugin,
            feel::plugin,
        ));
    if settings.physics_debug {
        app.add_plugins(PhysicsDebugPlugin);
    }
    app.run();
}
