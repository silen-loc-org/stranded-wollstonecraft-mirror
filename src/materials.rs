//! Custom WGSL materials, swapped in for the glTF StandardMaterials that
//! Blender tagged with Skein components:
//!
//!   wollstonecraft::WetSurface  -> WetMaterial  (assets/shaders/wet_street.wesl)
//!   wollstonecraft::SkinSurface -> SkinMaterial (assets/shaders/skin.wesl)
//!   wollstonecraft::HairSurface -> HairMaterial (assets/shaders/hair.wesl)
//!
//! Each extension keeps the original StandardMaterial (textures, roughness,
//! normal maps) as its base, so the art authored in Blender is preserved.

use std::collections::HashMap;

use bevy::{
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

use crate::{
    Settings,
    components::{HairSurface, SkinSurface, WetSurface},
};

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct WetExt {
    /// x wetness, y puddles, z rain intensity, w ripple cell size (m)
    #[uniform(100)]
    pub params: Vec4,
    /// x = elapsed seconds, for the ripple animation
    #[uniform(100)]
    pub clock: Vec4,
}

impl MaterialExtension for WetExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/wet_street.wesl".into()
    }
    fn deferred_fragment_shader() -> ShaderRef {
        "shaders/wet_street.wesl".into()
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct SkinExt {
    /// x subsurface, y rim
    #[uniform(100)]
    pub params: Vec4,
    #[uniform(100)]
    pub scatter: Vec4,
    #[uniform(100)]
    pub rim_color: Vec4,
}

impl MaterialExtension for SkinExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/skin.wesl".into()
    }
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct HairExt {
    /// x shift, y highlight, z exponent
    #[uniform(100)]
    pub params: Vec4,
    /// direction towards the key light
    #[uniform(100)]
    pub key_dir: Vec4,
}

impl MaterialExtension for HairExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/hair.wesl".into()
    }
}

pub type WetMaterial = ExtendedMaterial<StandardMaterial, WetExt>;
pub type SkinMaterial = ExtendedMaterial<StandardMaterial, SkinExt>;
pub type HairMaterial = ExtendedMaterial<StandardMaterial, HairExt>;

/// One custom material per source material, shared by every instance.
#[derive(Resource, Default)]
struct Swapped {
    wet: HashMap<AssetId<StandardMaterial>, Handle<WetMaterial>>,
    skin: HashMap<AssetId<StandardMaterial>, Handle<SkinMaterial>>,
    hair: HashMap<AssetId<StandardMaterial>, Handle<HairMaterial>>,
}

/// Current rain strength, fed to the wet shader.
pub const RAIN: f32 = 1.0;

fn swap_wet(
    mut commands: Commands,
    q: Query<(Entity, &WetSurface, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
    mut wet: ResMut<Assets<WetMaterial>>,
    mut swapped: ResMut<Swapped>,
) {
    for (entity, tag, mat) in &q {
        let id = mat.0.id();
        let handle = swapped.wet.entry(id).or_insert_with(|| {
            let base = standard.get(id).cloned().unwrap_or_default();
            info!("material swap: wet street ({:?})", tag);
            wet.add(ExtendedMaterial {
                base,
                extension: WetExt {
                    params: Vec4::new(tag.wetness, tag.puddles, RAIN, 0.55),
                    clock: Vec4::ZERO,
                },
            })
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle.clone()));
    }
}

fn swap_skin(
    mut commands: Commands,
    q: Query<(Entity, &SkinSurface, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
    mut skin: ResMut<Assets<SkinMaterial>>,
    mut swapped: ResMut<Swapped>,
) {
    for (entity, tag, mat) in &q {
        let id = mat.0.id();
        let handle = swapped.skin.entry(id).or_insert_with(|| {
            let mut base = standard.get(id).cloned().unwrap_or_default();
            // Forward-only so the shader can work on the lit colour.
            base.opaque_render_method = OpaqueRendererMethod::Forward;
            base.perceptual_roughness = 0.52;
            base.reflectance = 0.35;
            info!("material swap: skin ({:?})", tag);
            skin.add(ExtendedMaterial {
                base,
                extension: SkinExt {
                    params: Vec4::new(tag.subsurface, tag.rim, 0.0, 0.0),
                    scatter: Vec4::new(1.0, 0.25, 0.15, 0.0),
                    rim_color: Vec4::new(0.45, 0.55, 0.75, 0.0),
                },
            })
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle.clone()));
    }
}

fn swap_hair(
    mut commands: Commands,
    q: Query<(Entity, &HairSurface, &MeshMaterial3d<StandardMaterial>)>,
    standard: Res<Assets<StandardMaterial>>,
    mut hair: ResMut<Assets<HairMaterial>>,
    mut swapped: ResMut<Swapped>,
    settings: Res<Settings>,
) {
    let forward = settings.forward;
    for (entity, tag, mat) in &q {
        let id = mat.0.id();
        let handle = swapped.hair.entry(id).or_insert_with(|| {
            let mut base = standard.get(id).cloned().unwrap_or_default();
            let tint = match tag.tint.as_slice() {
                [r, g, b, ..] => Color::linear_rgb(*r, *g, *b),
                _ => Color::linear_rgb(0.1, 0.07, 0.05),
            };
            base.base_color = tint;
            base.opaque_render_method = OpaqueRendererMethod::Forward;
            // Alpha-to-coverage needs MSAA (forward mode); deferred uses a mask.
            base.alpha_mode = if forward {
                AlphaMode::AlphaToCoverage
            } else {
                AlphaMode::Mask(0.4)
            };
            base.double_sided = true;
            base.cull_mode = None;
            base.perceptual_roughness = 0.5;
            info!(
                "material swap: hair ({:?}) texture={}",
                tag,
                base.base_color_texture.is_some()
            );
            hair.add(ExtendedMaterial {
                base,
                extension: HairExt {
                    params: Vec4::new(tag.shift, tag.highlight, 80.0, 0.0),
                    key_dir: Vec3::new(-0.3, 0.8, 0.5).normalize().extend(0.0),
                },
            })
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle.clone()));
    }
}

fn tick_wet_clock(time: Res<Time>, swapped: Res<Swapped>, mut wet: ResMut<Assets<WetMaterial>>) {
    let t = time.elapsed_secs() % 1000.0;
    for h in swapped.wet.values() {
        if let Some(mut m) = wet.get_mut(h) {
            m.extension.clock.x = t;
        }
    }
}

pub fn plugin(app: &mut App) {
    app.add_plugins((
        MaterialPlugin::<WetMaterial>::default(),
        MaterialPlugin::<SkinMaterial>::default(),
        MaterialPlugin::<HairMaterial>::default(),
    ))
    .register_type::<WetSurface>()
    .register_type::<SkinSurface>()
    .register_type::<HairSurface>()
    .init_resource::<Swapped>()
    // Systems rather than On<Add> observers: when a glTF scene is cloned
    // into the world, the Skein tag can land before the mesh material does.
    .add_systems(PostUpdate, (swap_wet, swap_skin, swap_hair))
    .add_systems(Update, tick_wet_clock);
}
