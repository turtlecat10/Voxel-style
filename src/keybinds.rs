use std::collections::HashSet;
use winit::keyboard::KeyCode;

use crate::player::Player;
use crate::voxel::World;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum KeybindAction {
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,
    Jump,
    Pause,
}

impl KeybindAction {
    pub const ALL: [Self; 6] = [
        Self::MoveForward,
        Self::MoveBackward,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Jump,
        Self::Pause,
    ];

    pub const fn default_key(self) -> KeyCode {
        match self {
            Self::MoveForward => KeyCode::KeyW,
            Self::MoveBackward => KeyCode::KeyS,
            Self::MoveLeft => KeyCode::KeyA,
            Self::MoveRight => KeyCode::KeyD,
            Self::Jump => KeyCode::Space,
            Self::Pause => KeyCode::Escape,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MoveForward => "MOVE FORWARD",
            Self::MoveBackward => "MOVE BACKWARD",
            Self::MoveLeft => "MOVE LEFT",
            Self::MoveRight => "MOVE RIGHT",
            Self::Jump => "JUMP",
            Self::Pause => "PAUSE MENU",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::MoveForward => "MOVE IN THE FORWARD DIRECTION",
            Self::MoveBackward => "MOVE IN THE BACKWARD DIRECTION",
            Self::MoveLeft => "STRAFE TO THE LEFT",
            Self::MoveRight => "STRAFE TO THE RIGHT",
            Self::Jump => "JUMP UPWARD WHEN ON GROUND",
            Self::Pause => "TOGGLE THE PAUSE MENU",
        }
    }

    pub fn execute_held(
        self,
        is_down: bool,
        player: &mut Player,
        world: &World,
        dt: f32,
        move_input: &mut glam::Vec3,
    ) {
        if !is_down {
            return;
        }
        let forward = glam::Vec3::new(player.yaw.cos(), 0.0, player.yaw.sin()).normalize_or_zero();
        let right = forward.cross(glam::Vec3::Y).normalize_or_zero();

        match self {
            Self::MoveForward => *move_input += forward,
            Self::MoveBackward => *move_input -= forward,
            Self::MoveLeft => *move_input -= right,
            Self::MoveRight => *move_input += right,
            Self::Jump => player.try_jump(),
            Self::Pause => {
                let _ = (world, dt);
            }
        }
    }

    pub fn execute_triggered(self, paused: &mut bool, set_paused: &mut impl FnMut(bool)) -> bool {
        match self {
            Self::Pause => {
                set_paused(!*paused);
                true
            }
            _ => false,
        }
    }
}

pub fn keycode_display_name(code: KeyCode) -> String {
    match code {
        KeyCode::Space => "SPACE".to_string(),
        KeyCode::Escape => "ESC".to_string(),
        KeyCode::ShiftLeft => "L-SHIFT".to_string(),
        KeyCode::ShiftRight => "R-SHIFT".to_string(),
        KeyCode::ControlLeft => "L-CTRL".to_string(),
        KeyCode::ControlRight => "R-CTRL".to_string(),
        KeyCode::AltLeft => "L-ALT".to_string(),
        KeyCode::AltRight => "R-ALT".to_string(),
        KeyCode::Enter => "ENTER".to_string(),
        KeyCode::Tab => "TAB".to_string(),
        KeyCode::Backspace => "BACKSPACE".to_string(),
        KeyCode::ArrowUp => "UP".to_string(),
        KeyCode::ArrowDown => "DOWN".to_string(),
        KeyCode::ArrowLeft => "LEFT".to_string(),
        KeyCode::ArrowRight => "RIGHT".to_string(),
        other => format!("{other:?}").to_ascii_uppercase(),
    }
}

#[derive(Clone, Debug)]
pub struct Keybinds {
    bindings: [(KeybindAction, KeyCode); KeybindAction::ALL.len()]
}

impl Default for Keybinds {
    fn default() -> Self {
        Self {
            bindings: KeybindAction::ALL.map(|action| (action, action.default_key())),
        }
    }
}

impl Keybinds {
    pub fn key_for(&self, action: KeybindAction) -> KeyCode {
        self.bindings.iter().find(|(a, _)| *a == action).map(|(_, k)| *k).unwrap_or_else(||action.default_key())
    }

    pub fn set_key(&mut self, action: KeybindAction, key: KeyCode) {
        if let Some((_, slot)) = self.bindings.iter_mut().find(|(a, _)| *a == action) {
            *slot = key;
        }
    }

    pub fn reset_key(&mut self, action: KeybindAction) {
        self.set_key(action, action.default_key());
    }

    pub fn is_modified(&self, action: KeybindAction) -> bool {
        self.key_for(action) != action.default_key()
    }

    pub fn on_key_pressed(
        &self,
        code: KeyCode,
        paused: &mut bool,
        mut set_paused: impl FnMut(bool),
    ) -> bool {
        for &action in &KeybindAction::ALL {
            if self.key_for(action) == code && action.execute_triggered(paused, &mut set_paused) {
                return true;
            }
        }
        false
    }

    pub fn execute_tick(&self, pressed_keys: &HashSet<KeyCode>, player: &mut Player, world: &World, dt: f32) {
        let mut move_input = glam::Vec3::ZERO;
        for &action in &KeybindAction::ALL {
            let is_down = pressed_keys.contains(&self.key_for(action));
            action.execute_held(is_down, player, world, dt, &mut move_input);
        }
        player.step_with_move_input(move_input, world, dt);
    }
}