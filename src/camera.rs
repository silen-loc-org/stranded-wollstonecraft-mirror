//! The camera rig: render settings for the rainy-night look, and a camera
//! that follows Mara down the street and frames both fighters in a fight.

use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    camera::{Exposure, Hdr},
    core_pipeline::tonemapping::Tonemapping,
    pbr::{DistanceFog, FogFalloff, ScreenSpaceReflections},
    post_process::bloom::Bloom,
    prelude::*,
};

use crate::{
    Settings,
    components::Player,
    level::LevelMarkers,
    npc::Fight,
    states::{GameSet, GameState},
};

#[derive(Component)]
pub struct MainCamera;

/// Camera shake: hits add trauma, which decays in real time; the offset is
/// trauma² so small hits stay subtle.
#[derive(Resource, Default)]
pub struct Shake {
    trauma: f32,
    /// Offset applied last frame, taken off before the follow step.
    applied: Vec3,
}

impl Shake {
    pub fn add(&mut self, trauma: f32) {
        self.trauma = (self.trauma + trauma).min(1.0);
    }
}

/// Largest shake offset (m) at full trauma.
const SHAKE_AMPLITUDE: f32 = 0.16;
/// Trauma lost per second.
const SHAKE_DECAY: f32 = 2.2;

fn spawn_camera(mut commands: Commands, settings: Res<Settings>) {
    let mut cam = commands.spawn((
        MainCamera,
        Camera3d::default(),
        Hdr,
        Tonemapping::TonyMcMapface,
        Exposure { ev100: 6.2 },
        Bloom {
            intensity: 0.14,
            ..Bloom::NATURAL
        },
        DistanceFog {
            color: Color::srgb(0.035, 0.04, 0.055),
            directional_light_color: Color::srgba(0.4, 0.45, 0.6, 0.3),
            directional_light_exponent: 12.0,
            falloff: FogFalloff::from_visibility_colors(
                130.0,
                Color::srgb(0.05, 0.055, 0.07),
                Color::srgb(0.12, 0.13, 0.16),
            ),
        },
        Transform::from_xyz(-3.0, 3.0, 6.0).looking_at(Vec3::new(-5.0, 1.4, -8.0), Vec3::Y),
    ));
    if settings.forward {
        cam.insert(Msaa::Sample4);
    } else {
        cam.insert((
            Msaa::Off,
            TemporalAntiAliasing::default(),
            ScreenSpaceReflections {
                min_perceptual_roughness: 0.0..0.02,
                max_perceptual_roughness: 0.35..0.55,
                ..default()
            },
        ));
    }
}

#[allow(clippy::type_complexity)]
fn follow(
    time: Res<Time>,
    real: Res<Time<Real>>,
    mut shake: ResMut<Shake>,
    state: Res<State<GameState>>,
    markers: Res<LevelMarkers>,
    fight: Res<Fight>,
    player: Query<&Transform, (With<Player>, Without<MainCamera>)>,
    others: Query<&Transform, (Without<Player>, Without<MainCamera>)>,
    mut cam: Query<&mut Transform, With<MainCamera>>,
) {
    let Ok(mut cam) = cam.single_mut() else {
        return;
    };
    cam.translation -= shake.applied;
    shake.applied = Vec3::ZERO;
    let dt = time.delta_secs();
    let t = time.elapsed_secs();
    let p = player.single().map(|t| t.translation).ok();

    let (eye, look, rate) = match (state.get(), p) {
        (GameState::Loading | GameState::Intro, _) => {
            let s = markers.spawn();
            let eye = s + Vec3::new(2.5 + (t * 0.12).sin() * 1.5, 2.6, 5.5 + (t * 0.12).cos());
            (eye, s + Vec3::new(0.5, 1.6, -14.0), 1.5)
        }
        (GameState::NightSummary, _) => {
            let h = markers.home();
            (
                h + Vec3::new(4.2, 1.7, 3.2),
                h + Vec3::new(0.0, 1.3, 0.0),
                1.2,
            )
        }
        (GameState::Fighting, Some(p)) => {
            let o = fight
                .opponent
                .and_then(|o| others.get(o).ok())
                .map(|t| t.translation)
                .unwrap_or(p + Vec3::NEG_Z);
            let mid = (p + o) * 0.5;
            let axis = (o - p).with_y(0.0).normalize_or(Vec3::NEG_Z);
            // Shoot from the road side so the facades are the backdrop, never in the way.
            let mut side = Vec3::new(-axis.z, 0.0, axis.x);
            if side.x * mid.x > 0.0 {
                side = -side;
            }
            let mut eye = mid + side * 3.4 + Vec3::Z * 1.6 + Vec3::Y * 1.8;
            eye.x = eye.x.clamp(-6.6, 6.6);
            (eye, mid + Vec3::Y * 1.1, 3.0)
        }
        (GameState::Downed, Some(p)) => (p + Vec3::new(2.0, 1.3, 2.4), p + Vec3::Y * 0.4, 2.0),
        (_, Some(p)) => (
            p + Vec3::new(1.0, 2.15, 4.3),
            p + Vec3::new(0.0, 1.35, -4.0),
            3.5,
        ),
        (_, None) => return,
    };
    let k = 1.0 - (-rate * dt).exp();
    cam.translation = cam.translation.lerp(eye, k);
    let target = cam.looking_at(look, Vec3::Y).rotation;
    cam.rotation = cam.rotation.slerp(target, (k * 1.6).min(1.0));

    // Shake on top, in real time so it keeps moving through a hitstop.
    if shake.trauma > 0.0 {
        let s = real.elapsed_secs();
        let n1 = (s * 47.0).sin() * 0.6 + (s * 23.3 + 1.7).sin() * 0.4;
        let n2 = (s * 41.0 + 0.6).sin() * 0.6 + (s * 19.1 + 2.9).sin() * 0.4;
        let amp = SHAKE_AMPLITUDE * shake.trauma * shake.trauma;
        let offset = (cam.right() * n1 + cam.up() * n2) * amp;
        cam.translation += offset;
        shake.applied = offset;
        shake.trauma = (shake.trauma - SHAKE_DECAY * real.delta_secs()).max(0.0);
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Shake>()
        .add_systems(Startup, spawn_camera)
        .add_systems(Update, follow.in_set(GameSet::Camera));
}
