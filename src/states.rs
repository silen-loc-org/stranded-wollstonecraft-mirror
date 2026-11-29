use bevy::prelude::*;

/// `Intro → Walking → Fighting → Downed → NightSummary`, plus asset loading.
#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameState {
    #[default]
    Loading,
    Intro,
    Walking,
    Fighting,
    Downed,
    NightSummary,
}

/// The per-frame order from the design: each set runs after the previous one.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameSet {
    Input,
    Movement,
    HarassTrigger,
    NpcAi,
    CombatResolve,
    CrowdReact,
    Reputation,
    Camera,
    Ui,
}

/// Any state in which the street is live (people walk, the camera follows).
pub fn on_street(state: Res<State<GameState>>) -> bool {
    matches!(
        state.get(),
        GameState::Walking | GameState::Fighting | GameState::Downed
    )
}

pub fn plugin(app: &mut App) {
    app.init_state::<GameState>().configure_sets(
        Update,
        (
            GameSet::Input,
            GameSet::Movement,
            GameSet::HarassTrigger,
            GameSet::NpcAi,
            GameSet::CombatResolve,
            GameSet::CrowdReact,
            GameSet::Reputation,
            GameSet::Camera,
            GameSet::Ui,
        )
            .chain(),
    );
    app.add_systems(Update, log_state_changes);
}

fn log_state_changes(state: Res<State<GameState>>) {
    if state.is_changed() {
        info!("state -> {:?}", state.get());
    }
}
