//! One animation driver for every character. Gameplay code only says which
//! clip it wants (`Anim::play`); this module owns the AnimationGraph,
//! AnimationTransitions and cross-fades.

use std::{collections::HashMap, time::Duration};

use bevy::{prelude::*, world_serialization::WorldInstanceReady};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Clip {
    Idle,
    Walk,
    Run,
    FightIdle,
    Jab,
    Cross,
    Kick,
    Throw,
    Block,
    Hook,
    Hit,
    Dodge,
    Stagger,
    Fall,
    Down,
    GetUp,
    Taunt,
    Talk,
}

impl Clip {
    pub const ALL: [Clip; 18] = [
        Clip::Idle,
        Clip::Walk,
        Clip::Run,
        Clip::FightIdle,
        Clip::Jab,
        Clip::Cross,
        Clip::Kick,
        Clip::Throw,
        Clip::Block,
        Clip::Hook,
        Clip::Hit,
        Clip::Dodge,
        Clip::Stagger,
        Clip::Fall,
        Clip::Down,
        Clip::GetUp,
        Clip::Taunt,
        Clip::Talk,
    ];

    /// Name of the glTF animation (the Blender action name).
    pub fn gltf_name(self) -> &'static str {
        match self {
            Clip::Idle => "Idle",
            Clip::Walk => "Walk",
            Clip::Run => "Run",
            Clip::FightIdle => "FightIdle",
            Clip::Jab => "Jab",
            Clip::Cross => "Cross",
            Clip::Kick => "Kick",
            Clip::Throw => "Throw",
            Clip::Block => "Block",
            Clip::Hook => "Hook",
            Clip::Hit => "Hit",
            Clip::Dodge => "Dodge",
            Clip::Stagger => "Stagger",
            Clip::Fall => "Fall",
            Clip::Down => "Down",
            Clip::GetUp => "GetUp",
            Clip::Taunt => "Taunt",
            Clip::Talk => "Talk",
        }
    }

    pub fn looping(self) -> bool {
        matches!(
            self,
            Clip::Idle
                | Clip::Walk
                | Clip::Run
                | Clip::FightIdle
                | Clip::Block
                | Clip::Down
                | Clip::Taunt
                | Clip::Talk
        )
    }

    fn fade(self) -> f32 {
        match self {
            Clip::Jab | Clip::Cross | Clip::Kick | Clip::Hit => 0.06,
            Clip::Dodge => 0.05,
            Clip::Throw | Clip::Hook | Clip::Block | Clip::Stagger => 0.1,
            Clip::Fall => 0.08,
            _ => 0.22,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelId {
    Mara,
    ManA,
    ManB,
    ManC,
    WomanA,
    WomanB,
}

impl ModelId {
    pub const ALL: [ModelId; 6] = [
        ModelId::Mara,
        ModelId::ManA,
        ModelId::ManB,
        ModelId::ManC,
        ModelId::WomanA,
        ModelId::WomanB,
    ];
    pub const MEN: [ModelId; 3] = [ModelId::ManA, ModelId::ManB, ModelId::ManC];
    pub const PEDESTRIANS: [ModelId; 5] = [
        ModelId::ManA,
        ModelId::ManB,
        ModelId::ManC,
        ModelId::WomanA,
        ModelId::WomanB,
    ];

    pub fn path(self) -> &'static str {
        match self {
            ModelId::Mara => "models/mara.glb",
            ModelId::ManA => "models/man_a.glb",
            ModelId::ManB => "models/man_b.glb",
            ModelId::ManC => "models/man_c.glb",
            ModelId::WomanA => "models/woman_a.glb",
            ModelId::WomanB => "models/woman_b.glb",
        }
    }
}

pub struct ModelAssets {
    pub scene: Handle<WorldAsset>,
    pub graph: Handle<AnimationGraph>,
    pub nodes: HashMap<Clip, AnimationNodeIndex>,
}

#[derive(Resource, Default)]
pub struct CharacterLibrary(pub HashMap<ModelId, ModelAssets>);

#[derive(Component)]
pub struct Anim {
    pub model: ModelId,
    pub want: Clip,
    pub speed: f32,
    playing: Option<Clip>,
    restart: bool,
    pub player: Option<Entity>,
    /// Seconds since the current clip started.
    pub elapsed: f32,
    /// Set when ragdolled: the driver lets go of the skeleton.
    pub frozen: bool,
}

impl Anim {
    pub fn new(model: ModelId, clip: Clip) -> Self {
        Self {
            model,
            want: clip,
            speed: 1.0,
            playing: None,
            restart: false,
            player: None,
            elapsed: 0.0,
            frozen: false,
        }
    }

    /// Switch to `clip` (no-op if it is already playing). A new clip starts at
    /// normal speed; set `speed` afterwards to change it.
    pub fn play(&mut self, clip: Clip) {
        if self.want != clip {
            self.want = clip;
            self.elapsed = 0.0;
            self.speed = 1.0;
        }
    }

    /// Start `clip` from the beginning, at normal speed, even if it is
    /// already playing. Moves are timed against speed 1, so a strike never
    /// inherits the walk or run playback rate.
    pub fn replay(&mut self, clip: Clip) {
        self.want = clip;
        self.restart = true;
        self.elapsed = 0.0;
        self.speed = 1.0;
    }

    /// Still inside a hit flinch (don't override it with locomotion).
    pub fn flinching(&self) -> bool {
        matches!(self.want, Clip::Hit) && self.elapsed < 0.4
    }

    pub fn current(&self) -> Clip {
        self.want
    }
}

/// Bone name -> entity, filled when the character's scene is instantiated.
#[derive(Component, Default)]
pub struct Skeleton {
    pub bones: HashMap<String, Entity>,
}

impl Skeleton {
    pub fn bone(&self, short: &str) -> Option<Entity> {
        self.bones.get(&format!("mixamorig:{short}")).copied()
    }
}

/// Spawn a character root. The glTF scene becomes its children; the
/// animation player is wired up once the instance is ready.
pub fn spawn_character(
    commands: &mut Commands,
    lib: &CharacterLibrary,
    model: ModelId,
    transform: Transform,
) -> Entity {
    let assets = &lib.0[&model];
    commands
        .spawn((
            Name::new(format!("{model:?}")),
            transform,
            Visibility::default(),
            WorldAssetRoot(assets.scene.clone()),
            Anim::new(model, Clip::Idle),
            Skeleton::default(),
        ))
        .observe(on_character_ready)
        .id()
}

fn on_character_ready(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    players: Query<(), With<AnimationPlayer>>,
    names: Query<&Name>,
    mut chars: Query<(&mut Anim, &mut Skeleton)>,
    lib: Res<CharacterLibrary>,
) {
    let root = ready.entity;
    let Ok((mut anim, mut skeleton)) = chars.get_mut(root) else {
        return;
    };
    for e in children.iter_descendants(root) {
        if players.contains(e) && anim.player.is_none() {
            anim.player = Some(e);
            commands.entity(e).insert((
                AnimationGraphHandle(lib.0[&anim.model].graph.clone()),
                AnimationTransitions::new(),
            ));
        }
        if let Ok(name) = names.get(e)
            && name.as_str().starts_with("mixamorig:")
        {
            skeleton.bones.insert(name.as_str().to_string(), e);
        }
    }
}

fn drive_animations(
    time: Res<Time>,
    lib: Res<CharacterLibrary>,
    mut chars: Query<&mut Anim>,
    mut players: Query<(&mut AnimationPlayer, &mut AnimationTransitions)>,
) {
    let dt = time.delta_secs();
    for mut anim in &mut chars {
        anim.elapsed += dt;
        let Some(pe) = anim.player else { continue };
        let Ok((mut player, mut transitions)) = players.get_mut(pe) else {
            continue;
        };
        if anim.frozen {
            if anim.playing.is_some() {
                player.stop_all();
                anim.playing = None;
            }
            continue;
        }
        let nodes = &lib.0[&anim.model].nodes;
        let want = anim.want;
        if anim.playing != Some(want) || anim.restart {
            let node = nodes[&want];
            let active = transitions.play(&mut player, node, Duration::from_secs_f32(want.fade()));
            active.replay();
            if want.looping() {
                active.repeat();
            }
            active.set_speed(anim.speed);
            anim.playing = Some(want);
            anim.restart = false;
        } else if let Some(active) = player.animation_mut(nodes[&want]) {
            active.set_speed(anim.speed);
        }
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<CharacterLibrary>().add_systems(
        PostUpdate,
        drive_animations.before(bevy::app::AnimationSystems),
    );
}
