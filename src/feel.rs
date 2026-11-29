//! Hit feedback: hitstop, camera shake and a flash where a strike lands.
//!
//! Hitstop pauses virtual time, so the fixed gameplay tick, animation and
//! everything else timed by `Time` freezes for a few frames; it is counted
//! down in real time. The input buffer doesn't age while paused, so presses
//! made during a hitstop are still there when the game resumes.

use bevy::prelude::*;

use crate::{
    camera::Shake,
    combat::{Impact, ImpactKind},
    components::FEEL,
};

#[derive(Resource, Default)]
pub struct Hitstop {
    left: f32,
}

#[derive(Resource)]
struct FlashAssets {
    mesh: Handle<Mesh>,
    hit: Handle<StandardMaterial>,
    counter: Handle<StandardMaterial>,
    mara: Handle<StandardMaterial>,
    block: Handle<StandardMaterial>,
    slip: Handle<StandardMaterial>,
}

/// A short-lived spark + light at the point of impact (real-time lifetime,
/// so it shows during the hitstop).
#[derive(Component)]
struct Flash {
    age: f32,
    life: f32,
    size: f32,
    peak: f32,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |r: f32, g: f32, b: f32| {
        // Additive (so forward-rendered) and brighter than white, so it
        // blooms over whatever it sits on.
        mats.add(StandardMaterial {
            base_color: Color::linear_rgb(r * 6.0, g * 6.0, b * 6.0),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            fog_enabled: false,
            ..default()
        })
    };
    commands.insert_resource(FlashAssets {
        mesh: meshes.add(Sphere::new(1.0).mesh().ico(2).expect("ico sphere")),
        hit: glow(1.0, 0.9, 0.75),
        counter: glow(1.0, 0.75, 0.15),
        mara: glow(1.0, 0.25, 0.2),
        block: glow(0.45, 0.85, 1.0),
        slip: glow(0.6, 1.0, 0.7),
    });
}

fn on_impact(
    mut commands: Commands,
    mut impacts: MessageReader<Impact>,
    mut stop: ResMut<Hitstop>,
    mut time: ResMut<Time<Virtual>>,
    mut shake: ResMut<Shake>,
    assets: Res<FlashAssets>,
    globals: Query<&GlobalTransform>,
) {
    for i in impacts.read() {
        debug!("impact {:?} weight {:.2}", i.kind, i.weight);
        let w = i.weight;
        let scaled = FEEL.hitstop_min + (FEEL.hitstop_max - FEEL.hitstop_min) * w;
        // (hitstop s, shake trauma, light colour, light intensity, spark size, material)
        let (hitstop, trauma, color, intensity, size, mat) = match i.kind {
            ImpactKind::Hit => (
                scaled,
                0.22 + 0.3 * w,
                Color::srgb(1.0, 0.9, 0.75),
                60_000.0,
                0.10 + 0.06 * w,
                &assets.hit,
            ),
            ImpactKind::Counter => (
                FEEL.hitstop_max,
                0.6,
                Color::srgb(1.0, 0.75, 0.2),
                120_000.0,
                0.2,
                &assets.counter,
            ),
            ImpactKind::OnMara => (
                scaled,
                0.35 + 0.35 * w,
                Color::srgb(1.0, 0.3, 0.25),
                45_000.0,
                0.12,
                &assets.mara,
            ),
            ImpactKind::Blocked => (
                FEEL.hitstop_min,
                0.15,
                Color::srgb(0.45, 0.85, 1.0),
                40_000.0,
                0.09,
                &assets.block,
            ),
            ImpactKind::Slipped => (
                0.0,
                0.0,
                Color::srgb(0.6, 1.0, 0.7),
                15_000.0,
                0.06,
                &assets.slip,
            ),
        };
        if hitstop > 0.0 {
            stop.left = stop.left.max(hitstop);
            time.pause();
        }
        shake.add(trauma);
        // Parented to whoever was hit, so the flash rides the knockback.
        let parent = globals.get(i.target).ok();
        let local = parent.map_or(i.at, |g| g.affine().inverse().transform_point3(i.at));
        let flash = commands
            .spawn((
                Flash {
                    age: 0.0,
                    life: 0.14,
                    size,
                    peak: intensity,
                },
                PointLight {
                    intensity,
                    range: 2.5,
                    color,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Mesh3d(assets.mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(local).with_scale(Vec3::splat(size * 0.4)),
            ))
            .id();
        if parent.is_some() {
            commands.entity(i.target).add_child(flash);
        }
    }
}

fn tick_hitstop(real: Res<Time<Real>>, mut stop: ResMut<Hitstop>, mut time: ResMut<Time<Virtual>>) {
    if stop.left > 0.0 {
        stop.left -= real.delta_secs();
        if stop.left <= 0.0 {
            stop.left = 0.0;
            time.unpause();
        }
    }
}

fn fade_flashes(
    mut commands: Commands,
    real: Res<Time<Real>>,
    mut flashes: Query<(Entity, &mut Flash, &mut PointLight, &mut Transform)>,
) {
    for (e, mut f, mut light, mut t) in &mut flashes {
        f.age += real.delta_secs();
        let x = (f.age / f.life).clamp(0.0, 1.0);
        if x >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        light.intensity = f.peak * (1.0 - x) * (1.0 - x);
        // The spark pops out fast, then shrinks away.
        let s = if x < 0.25 {
            x / 0.25
        } else {
            1.0 - (x - 0.25) / 0.75
        };
        t.scale = Vec3::splat(f.size * (0.4 + 0.6 * s));
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Hitstop>()
        .add_systems(Startup, setup)
        .add_systems(Update, (tick_hitstop, on_impact, fade_flashes).chain());
}
