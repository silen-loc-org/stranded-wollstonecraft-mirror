//! Rain: a few thousand additive streaks recycled in a box around the camera.

use bevy::{light::NotShadowCaster, prelude::*};

use crate::{camera::MainCamera, components::Rng};

const DROPS: usize = 2600;
const HALF: f32 = 16.0;

#[derive(Component)]
struct Drop {
    speed: f32,
}

fn spawn_rain(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(Cuboid::new(0.008, 0.6, 0.008));
    let mat = mats.add(StandardMaterial {
        base_color: Color::srgba(0.55, 0.6, 0.7, 0.22),
        emissive: LinearRgba::rgb(0.35, 0.38, 0.45),
        alpha_mode: AlphaMode::Add,
        unlit: true,
        ..default()
    });
    let mut rng = Rng::new(77);
    for _ in 0..DROPS {
        commands.spawn((
            Drop {
                speed: rng.range(11.0, 15.0),
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat.clone()),
            NotShadowCaster,
            Transform::from_xyz(
                rng.range(-HALF, HALF),
                rng.range(0.0, 14.0),
                rng.range(-HALF, HALF),
            )
            .with_rotation(Quat::from_rotation_z(0.08)),
        ));
    }
}

fn fall(
    time: Res<Time>,
    cam: Query<&Transform, (With<MainCamera>, Without<Drop>)>,
    mut drops: Query<(&Drop, &mut Transform)>,
    mut rng: Local<Option<Rng>>,
) {
    let Ok(cam) = cam.single() else { return };
    let rng = rng.get_or_insert_with(|| Rng::new(99));
    let dt = time.delta_secs();
    let c = cam.translation;
    for (d, mut t) in &mut drops {
        t.translation.y -= d.speed * dt;
        t.translation.x += 1.0 * dt;
        if t.translation.y < 0.0 {
            t.translation = Vec3::new(
                c.x + rng.range(-HALF, HALF),
                rng.range(10.0, 14.0),
                c.z + rng.range(-HALF, HALF),
            );
        }
        // Keep the box centred on the camera as it travels.
        let dx = t.translation.x - c.x;
        let dz = t.translation.z - c.z;
        if dx.abs() > HALF {
            t.translation.x -= 2.0 * HALF * dx.signum();
        }
        if dz.abs() > HALF {
            t.translation.z -= 2.0 * HALF * dz.signum();
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_rain)
        .add_systems(Update, fall);
}
