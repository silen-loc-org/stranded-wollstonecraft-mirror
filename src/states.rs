use bevy::{prelude::*, state::state::StateTransition};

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

/// Gameplay ticks at a fixed rate so that move timings, hit windows and the
/// input buffer behave the same at any frame rate. Character transforms are
/// interpolated between ticks (Avian's `PhysicsInterpolationPlugin`), so
/// movement still renders smoothly at high refresh rates.
pub const TICK_HZ: f64 = 60.0;

/// The order from the design: each set runs after the previous one.
/// `Input` … `Reputation` run on the fixed tick (`FixedUpdate`); `Camera`
/// and `Ui` run every rendered frame (`Update`).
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
    app.init_state::<GameState>()
        .insert_resource(Time::<Fixed>::from_hz(TICK_HZ))
        .configure_sets(
            FixedUpdate,
            (
                GameSet::Input,
                GameSet::Movement,
                GameSet::HarassTrigger,
                GameSet::NpcAi,
                GameSet::CombatResolve,
                GameSet::CrowdReact,
                GameSet::Reputation,
            )
                .chain(),
        )
        .configure_sets(Update, (GameSet::Camera, GameSet::Ui).chain());
    app.add_systems(Update, log_state_changes)
        .add_systems(FixedLast, apply_state_transitions);
}

/// Apply a state change at the end of the tick that asked for it. Bevy only
/// runs `StateTransition` once per frame, but a slow frame runs several
/// ticks, and the next tick must already see the new state (a knockout must
/// not count twice, Enter must not start two nights).
fn apply_state_transitions(world: &mut World) {
    world.run_schedule(StateTransition);
}

fn log_state_changes(state: Res<State<GameState>>) {
    if state.is_changed() {
        info!("state -> {:?}", state.get());
    }
}
