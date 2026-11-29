//! Input: held controls (`Intent`) and buffered presses (`InputBuffer`).
//!
//! Keys are read every rendered frame, but gameplay runs on the fixed tick
//! (see `states.rs`), so a press is never lost between ticks. Each press is
//! kept for `InputBuffer::WINDOW` seconds of game time and consumed as soon
//! as the current move allows it; when several are waiting, the newest wins.

use bevy::prelude::*;

use crate::{Settings, components::Press, states::GameSet};

/// Controls that are held rather than pressed.
#[derive(Resource, Default, Debug, Clone)]
pub struct Intent {
    /// x = right, y = forward (down the street)
    pub mv: Vec2,
    pub run: bool,
    pub block: bool,
}

/// Recent presses, newest last, with their age in seconds of game time.
#[derive(Resource, Default, Debug)]
pub struct InputBuffer {
    entries: Vec<(Press, f32)>,
}

impl InputBuffer {
    /// How long a press waits to be used.
    pub const WINDOW: f32 = 0.15;

    pub fn push(&mut self, p: Press) {
        self.entries.push((p, 0.0));
    }

    /// Is `p` waiting?
    pub fn has(&self, p: Press) -> bool {
        self.entries.iter().any(|(q, _)| *q == p)
    }

    /// Use `p` if it is waiting (clears every copy of it).
    pub fn take(&mut self, p: Press) -> bool {
        let had = self.has(p);
        self.entries.retain(|(q, _)| *q != p);
        had
    }

    /// Use the newest waiting press that `accept` maps to something. That
    /// press and every older action press are dropped (the last press wins;
    /// mashing doesn't leave a queue behind).
    pub fn take_latest<T>(&mut self, mut accept: impl FnMut(Press) -> Option<T>) -> Option<T> {
        let (i, out) = self
            .entries
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, (p, _))| accept(*p).map(|o| (i, o)))?;
        let mut idx = 0;
        self.entries.retain(|(p, _)| {
            let keep = idx > i || !is_action(*p);
            idx += 1;
            keep
        });
        Some(out)
    }

    fn age(&mut self, dt: f32) {
        for (_, age) in &mut self.entries {
            *age += dt;
        }
        self.entries.retain(|(_, age)| *age <= Self::WINDOW);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

fn is_action(p: Press) -> bool {
    matches!(p, Press::Jab | Press::Kick | Press::Throw | Press::Dodge)
}

/// Every rendered frame: held controls, plus any new presses into the buffer.
pub fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    settings: Res<Settings>,
    mut intent: ResMut<Intent>,
    mut buffer: ResMut<InputBuffer>,
) {
    if settings.autoplay {
        return;
    }
    let held = |k: &[KeyCode]| k.iter().any(|k| keys.pressed(*k));
    let mut mv = Vec2::ZERO;
    if held(&[KeyCode::KeyW, KeyCode::ArrowUp]) {
        mv.y += 1.0;
    }
    if held(&[KeyCode::KeyS, KeyCode::ArrowDown]) {
        mv.y -= 1.0;
    }
    if held(&[KeyCode::KeyD, KeyCode::ArrowRight]) {
        mv.x += 1.0;
    }
    if held(&[KeyCode::KeyA, KeyCode::ArrowLeft]) {
        mv.x -= 1.0;
    }
    intent.mv = mv.clamp_length_max(1.0);
    intent.run = held(&[KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    intent.block = held(&[KeyCode::Space]);

    let presses = [
        (Press::Jab, &[KeyCode::KeyJ][..], Some(MouseButton::Left)),
        (Press::Kick, &[KeyCode::KeyK], Some(MouseButton::Right)),
        (Press::Throw, &[KeyCode::KeyL, KeyCode::KeyF], None),
        (Press::Dodge, &[KeyCode::KeyC, KeyCode::AltLeft], None),
        (Press::Confront, &[KeyCode::KeyE], None),
        (Press::Start, &[KeyCode::Enter], None),
    ];
    for (press, ks, button) in presses {
        if keys.any_just_pressed(ks.iter().copied())
            || button.is_some_and(|b| mouse.just_pressed(b))
        {
            buffer.push(press);
        }
    }
}

/// End of every tick: presses get older and expire.
fn age_buffer(time: Res<Time>, mut buffer: ResMut<InputBuffer>) {
    buffer.age(time.delta_secs());
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Intent>()
        .init_resource::<InputBuffer>()
        .add_systems(PreUpdate, read_input.after(bevy::input::InputSystems))
        .add_systems(FixedUpdate, age_buffer.after(GameSet::Reputation));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_press_wins_and_drops_older_actions() {
        let mut b = InputBuffer::default();
        b.push(Press::Jab);
        b.push(Press::Confront);
        b.push(Press::Kick);
        assert_eq!(
            b.take_latest(Press::base_move),
            Some(crate::components::Move::Kick)
        );
        assert!(!b.has(Press::Jab));
        assert!(b.has(Press::Confront));
    }

    #[test]
    fn unusable_newest_press_falls_back_to_older_one() {
        let mut b = InputBuffer::default();
        b.push(Press::Jab);
        b.push(Press::Throw);
        let got = b.take_latest(|p| (p == Press::Jab).then_some(p));
        assert_eq!(got, Some(Press::Jab));
        // The newer throw is still waiting (maybe she gets close in time).
        assert!(b.has(Press::Throw));
    }

    #[test]
    fn presses_expire() {
        let mut b = InputBuffer::default();
        b.push(Press::Jab);
        b.age(0.1);
        assert!(b.has(Press::Jab));
        b.age(0.1);
        assert!(!b.has(Press::Jab));
    }
}
