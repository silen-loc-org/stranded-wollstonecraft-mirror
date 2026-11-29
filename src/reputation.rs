//! Reputation: earned per encounter, carried across walks (saved to disk), and
//! the per-night stats shown at the door.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    components::{Player, Popup},
    states::{GameSet, GameState},
};

#[derive(Resource, Default, Debug)]
pub struct Reputation(pub i32);

#[derive(Message, Clone, Copy, Debug)]
pub struct RepEvent {
    pub amount: i32,
    pub reason: &'static str,
}

#[derive(Resource, Default, Debug, Clone)]
pub struct NightStats {
    pub encounters: u32,
    pub handled: u32,
    pub knockouts: u32,
    pub ran: u32,
    pub talked_down: u32,
    pub ignored: u32,
    pub downed: u32,
    pub rep_gained: i32,
    /// Most recent rewards, newest last (for the HUD feed).
    pub feed: Vec<(i32, &'static str)>,
}

#[derive(Serialize, Deserialize, Default)]
struct Profile {
    reputation: i32,
    nights_walked: u32,
}

fn profile_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share"))
        })?;
    Some(base.join("wollstonecraft").join("profile.ron"))
}

fn load_profile() -> Profile {
    profile_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| ron::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_profile(rep: i32, nights: u32) {
    let Some(path) = profile_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let profile = Profile {
        reputation: rep,
        nights_walked: nights,
    };
    if let Ok(s) = ron::ser::to_string_pretty(&profile, Default::default())
        && let Err(e) = std::fs::write(&path, s)
    {
        warn!("could not save profile to {}: {e}", path.display());
    }
}

#[derive(Resource, Default)]
pub struct NightsWalked(pub u32);

fn load(mut commands: Commands) {
    let p = load_profile();
    info!(
        "profile: reputation {} after {} nights",
        p.reputation, p.nights_walked
    );
    commands.insert_resource(Reputation(p.reputation));
    commands.insert_resource(NightsWalked(p.nights_walked));
}

fn apply_rewards(
    mut events: MessageReader<RepEvent>,
    mut rep: ResMut<Reputation>,
    stats: Option<ResMut<NightStats>>,
    nights: Res<NightsWalked>,
    player: Query<&Transform, With<Player>>,
    mut popup: MessageWriter<Popup>,
) {
    let Some(mut stats) = stats else { return };
    let mut changed = false;
    for (i, ev) in events.read().enumerate() {
        rep.0 += ev.amount;
        stats.rep_gained += ev.amount;
        stats.feed.push((ev.amount, ev.reason));
        changed = true;
        if let Ok(t) = player.single() {
            popup.write(Popup {
                at: t.translation + Vec3::Y * (2.2 + i as f32 * 0.35),
                text: format!("+{} {}", ev.amount, ev.reason),
                color: Color::srgb(0.45, 1.0, 0.75),
            });
        }
        info!("reputation +{} ({}) -> {}", ev.amount, ev.reason, rep.0);
    }
    if changed {
        save_profile(rep.0, nights.0);
    }
}

fn night_finished(mut nights: ResMut<NightsWalked>, rep: Res<Reputation>) {
    nights.0 += 1;
    save_profile(rep.0, nights.0);
}

pub fn plugin(app: &mut App) {
    app.add_message::<RepEvent>()
        .init_resource::<NightStats>()
        .add_systems(Startup, load)
        .add_systems(FixedUpdate, apply_rewards.in_set(GameSet::Reputation))
        .add_systems(OnEnter(GameState::NightSummary), night_finished);
}
