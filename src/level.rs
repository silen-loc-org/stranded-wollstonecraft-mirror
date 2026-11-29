//! Kestrel Avenue: spawns the Blender-built street and turns its Skein
//! components into engine objects (colliders, lights, spawn and home markers).

use avian3d::prelude::*;
use bevy::{
    light::CascadeShadowConfigBuilder, prelude::*, world_serialization::WorldInstanceReady,
};

use crate::{
    components::{HomeDoor, Layer, PlayerSpawn, StaticCollider, StreetLamp},
    loading::StreetAssets,
    states::GameState,
};

/// Street geometry the gameplay relies on (Bevy space: the walk goes to -Z).
pub const SIDEWALK_X: f32 = 5.6;
pub const WALL_X: f32 = 7.3;

/// Emissive strengths from Blender are relative; scale them into nits so
/// windows, lamps and neon bloom at the night exposure.
const EMISSIVE_BOOST: f32 = 28.0;

#[derive(Resource, Default, Debug)]
pub struct LevelMarkers {
    pub home: Option<Vec3>,
    pub spawn: Option<Vec3>,
    pub spawn_yaw: f32,
}

impl LevelMarkers {
    pub fn home(&self) -> Vec3 {
        self.home.unwrap_or(Vec3::new(-7.3, 0.0, -262.0))
    }
    pub fn spawn(&self) -> Vec3 {
        self.spawn.unwrap_or(Vec3::new(-SIDEWALK_X, 0.0, -2.0))
    }
    /// Metres walked along the street from the spawn point.
    pub fn progress(&self, p: Vec3) -> f32 {
        self.spawn().z - p.z
    }
    pub fn total(&self) -> f32 {
        self.spawn().z - self.home().z
    }
}

#[derive(Component)]
pub struct Street;

fn spawn_street(
    mut commands: Commands,
    street: Res<StreetAssets>,
    existing: Query<(), With<Street>>,
) {
    if !existing.is_empty() {
        return;
    }
    commands
        .spawn((
            Name::new("Kestrel Avenue"),
            Street,
            WorldAssetRoot(street.scene.clone()),
        ))
        .observe(boost_emissive);

    // Ground plane collider for ragdolls (characters move kinematically).
    commands.spawn((
        Name::new("Ground"),
        RigidBody::Static,
        Collider::cuboid(80.0, 1.0, 420.0),
        CollisionLayers::new(Layer::Ground, LayerMask::ALL),
        Transform::from_xyz(0.0, -0.5, -140.0),
    ));

    // Moonlight through rain: dim, cold, and the only shadow caster.
    commands.spawn((
        Name::new("Moon"),
        DirectionalLight {
            illuminance: 120.0,
            color: Color::srgb(0.62, 0.7, 1.0),
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance: 70.0,
            first_cascade_far_bound: 12.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(0.0, 10.0, 0.0).looking_to(Vec3::new(0.35, -0.8, -0.45), Vec3::Y),
    ));
}

fn boost_emissive(
    ready: On<WorldInstanceReady>,
    children: Query<&Children>,
    mats: Query<&MeshMaterial3d<StandardMaterial>>,
    mut assets: ResMut<Assets<StandardMaterial>>,
) {
    let boost = std::env::var("WSC_EMISSIVE_BOOST")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(EMISSIVE_BOOST);
    let mut seen = std::collections::HashSet::new();
    for e in children.iter_descendants(ready.entity) {
        let Ok(m) = mats.get(e) else { continue };
        if !seen.insert(m.0.id()) {
            continue;
        }
        if let Some(mut mat) = assets.get_mut(&m.0) {
            let e = mat.emissive;
            if e.red + e.green + e.blue > 0.0 {
                mat.emissive = LinearRgba::rgb(e.red * boost, e.green * boost, e.blue * boost);
            }
        }
    }
    info!("street ready: boosted {} materials", seen.len());
}

fn on_static_collider(add: On<Add<StaticCollider>>, mut commands: Commands) {
    commands.entity(add.entity).insert((
        RigidBody::Static,
        ColliderConstructorHierarchy::new(ColliderConstructor::ConvexHullFromMesh),
    ));
}

fn on_street_lamp(add: On<Add<StreetLamp>>, mut commands: Commands, lamps: Query<&StreetLamp>) {
    let Ok(lamp) = lamps.get(add.entity) else {
        return;
    };
    let color = Color::srgb(
        1.0,
        0.72 + 0.1 * (1.0 - lamp.warm),
        0.45 + 0.3 * (1.0 - lamp.warm),
    );
    let light = if lamp.range < 10.0 {
        commands
            .spawn((
                PointLight {
                    intensity: lamp.intensity,
                    range: lamp.range,
                    color,
                    ..default()
                },
                Transform::default(),
            ))
            .id()
    } else {
        commands
            .spawn((
                SpotLight {
                    intensity: lamp.intensity,
                    range: lamp.range,
                    color,
                    outer_angle: 1.15,
                    inner_angle: 0.55,
                    ..default()
                },
                // Spot lights shine along -Z; tip it to point at the ground.
                Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
            ))
            .id()
    };
    commands.entity(add.entity).add_child(light);
}

fn on_home_door(
    add: On<Add<HomeDoor>>,
    q: Query<(&HomeDoor, &Transform)>,
    mut markers: ResMut<LevelMarkers>,
) {
    if let Ok((door, t)) = q.get(add.entity) {
        markers.home = Some(t.translation);
        info!("home door '{}' at {:?}", door.address, t.translation);
    }
}

fn on_player_spawn(
    add: On<Add<PlayerSpawn>>,
    q: Query<(&PlayerSpawn, &Transform)>,
    mut markers: ResMut<LevelMarkers>,
) {
    if let Ok((spawn, t)) = q.get(add.entity) {
        markers.spawn = Some(t.translation);
        markers.spawn_yaw = spawn.facing_deg.to_radians();
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<LevelMarkers>()
        .register_type::<StaticCollider>()
        .register_type::<StreetLamp>()
        .register_type::<HomeDoor>()
        .register_type::<PlayerSpawn>()
        .add_observer(on_static_collider)
        .add_observer(on_street_lamp)
        .add_observer(on_home_door)
        .add_observer(on_player_spawn)
        .add_systems(OnExit(GameState::Loading), spawn_street);
}
