//! Loads the street and character glTFs, then builds one AnimationGraph per
//! character model with a node for every clip.

use bevy::prelude::*;

use crate::{
    anim::{CharacterLibrary, Clip, ModelAssets, ModelId},
    states::GameState,
};

#[derive(Resource)]
struct Pending {
    street: Handle<Gltf>,
    models: Vec<(ModelId, Handle<Gltf>)>,
}

#[derive(Resource)]
pub struct StreetAssets {
    pub scene: Handle<WorldAsset>,
}

fn start_loading(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(Pending {
        street: server.load("models/kestrel_avenue.glb"),
        models: ModelId::ALL
            .iter()
            .map(|&m| (m, server.load(m.path())))
            .collect(),
    });
}

fn finish_loading(
    mut commands: Commands,
    server: Res<AssetServer>,
    pending: Option<Res<Pending>>,
    gltfs: Res<Assets<Gltf>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut lib: ResMut<CharacterLibrary>,
    mut next: ResMut<NextState<GameState>>,
) {
    let Some(pending) = pending else { return };
    let all = std::iter::once(&pending.street).chain(pending.models.iter().map(|(_, h)| h));
    for h in all {
        if let Some(bevy::asset::LoadState::Failed(err)) = server.get_load_state(h) {
            panic!("asset failed to load: {err}. Run `make assets` first.");
        }
        if !server.is_loaded_with_dependencies(h) {
            return;
        }
    }

    let street = gltfs.get(&pending.street).expect("street loaded");
    commands.insert_resource(StreetAssets {
        scene: street.default_scene.clone().expect("street has a scene"),
    });

    for (model, handle) in &pending.models {
        let gltf = gltfs.get(handle).expect("model loaded");
        let clips: Vec<Handle<AnimationClip>> = Clip::ALL
            .iter()
            .map(|c| {
                gltf.named_animations
                    .get(c.gltf_name())
                    .unwrap_or_else(|| panic!("{model:?} is missing clip {}", c.gltf_name()))
                    .clone()
            })
            .collect();
        let (graph, nodes) = AnimationGraph::from_clips(clips);
        lib.0.insert(
            *model,
            ModelAssets {
                scene: gltf.default_scene.clone().expect("model has a scene"),
                graph: graphs.add(graph),
                nodes: Clip::ALL.iter().copied().zip(nodes).collect(),
            },
        );
    }
    info!("assets ready: street + {} character models", lib.0.len());
    commands.remove_resource::<Pending>();
    next.set(GameState::Intro);
}

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, start_loading)
        .add_systems(Update, finish_loading.run_if(in_state(GameState::Loading)));
}
