//! Kira audio: rain and city ambience loops, a crowd loop that swells during
//! fights, and one-shot effects from `Sfx` messages.

use bevy::prelude::*;
use bevy_kira_audio::prelude::*;

use crate::{components::Sfx, states::GameState};

#[derive(Resource)]
struct Sounds {
    rain: Handle<AudioSource>,
    city: Handle<AudioSource>,
    crowd: Handle<AudioSource>,
    cheer: Handle<AudioSource>,
    whistle: Handle<AudioSource>,
    hit: Handle<AudioSource>,
    swing: Handle<AudioSource>,
    block: Handle<AudioSource>,
    fall: Handle<AudioSource>,
    step: Handle<AudioSource>,
    door: Handle<AudioSource>,
}

#[derive(Resource, Default)]
struct CrowdLoop(Option<Handle<AudioInstance>>);

fn load(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(Sounds {
        rain: server.load("audio/rain_loop.wav"),
        city: server.load("audio/city_loop.wav"),
        crowd: server.load("audio/crowd_loop.wav"),
        cheer: server.load("audio/crowd_cheer.wav"),
        whistle: server.load("audio/whistle.wav"),
        hit: server.load("audio/hit.wav"),
        swing: server.load("audio/swing.wav"),
        block: server.load("audio/block.wav"),
        fall: server.load("audio/body_fall.wav"),
        step: server.load("audio/footstep.wav"),
        door: server.load("audio/door.wav"),
    });
}

fn start_ambience(audio: Res<Audio>, sounds: Res<Sounds>) {
    audio.play(sounds.rain.clone()).looped().with_volume(-9.0);
    audio.play(sounds.city.clone()).looped().with_volume(-20.0);
}

fn crowd_in(audio: Res<Audio>, sounds: Res<Sounds>, mut crowd: ResMut<CrowdLoop>) {
    let h = audio
        .play(sounds.crowd.clone())
        .looped()
        .with_volume(-16.0)
        .fade_in(AudioTween::linear(std::time::Duration::from_secs(2)))
        .handle();
    crowd.0 = Some(h);
}

fn crowd_out(mut crowd: ResMut<CrowdLoop>, mut instances: ResMut<Assets<AudioInstance>>) {
    if let Some(h) = crowd.0.take()
        && let Some(mut i) = instances.get_mut(&h)
    {
        i.stop(AudioTween::linear(std::time::Duration::from_secs(3)));
    }
}

fn play_sfx(
    mut events: MessageReader<Sfx>,
    audio: Res<Audio>,
    sounds: Res<Sounds>,
    mut n: Local<u32>,
) {
    for ev in events.read() {
        *n = n.wrapping_add(1);
        let wobble = 1.0 + ((*n * 37 % 11) as f64 - 5.0) * 0.012;
        let (h, db) = match ev {
            Sfx::Whistle => (&sounds.whistle, -4.0),
            Sfx::Hit => (&sounds.hit, -2.0),
            Sfx::Swing => (&sounds.swing, -10.0),
            Sfx::Block => (&sounds.block, -4.0),
            Sfx::BodyFall => (&sounds.fall, -2.0),
            Sfx::Cheer => (&sounds.cheer, -5.0),
            Sfx::Footstep => (&sounds.step, -24.0),
            Sfx::Door => (&sounds.door, -6.0),
        };
        audio
            .play(h.clone())
            .with_volume(db)
            .with_playback_rate(wobble);
    }
}

pub fn plugin(app: &mut App) {
    app.init_resource::<CrowdLoop>()
        .add_systems(Startup, load)
        .add_systems(OnExit(GameState::Loading), start_ambience)
        .add_systems(OnEnter(GameState::Fighting), crowd_in)
        .add_systems(OnExit(GameState::Fighting), crowd_out)
        .add_systems(Update, play_sfx);
}
