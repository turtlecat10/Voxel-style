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
    OpenInventory,
    OpenInfoHud,
    Hotbar1,
    Hotbar2,
    Hotbar3,
    Hotbar4,
    Hotbar5,
    Hotbar6,
    Hotbar7,
    Hotbar8,
    Hotbar9,
    Hotbar0,
    Pause,
}

impl KeybindAction {
    pub const ALL: [Self; 18] = [
        Self::MoveForward,
        Self::MoveBackward,
        Self::MoveLeft,
        Self::MoveRight,
        Self::Jump,
        Self::OpenInventory,
        Self::OpenInfoHud,
        Self::Hotbar1,
        Self::Hotbar2,
        Self::Hotbar3,
        Self::Hotbar4,
        Self::Hotbar5,
        Self::Hotbar6,
        Self::Hotbar7,
        Self::Hotbar8,
        Self::Hotbar9,
        Self::Hotbar0,
        Self::Pause,
    ];

    pub const fn default_key(self) -> KeyCode {
        match self {
            Self::MoveForward => KeyCode::KeyW,
            Self::MoveBackward => KeyCode::KeyS,
            Self::MoveLeft => KeyCode::KeyA,
            Self::MoveRight => KeyCode::KeyD,
            Self::Jump => KeyCode::Space,
            Self::OpenInventory => KeyCode::KeyE,
            Self::OpenInfoHud => KeyCode::KeyH,
            Self::Hotbar1 => KeyCode::Digit1,
            Self::Hotbar2 => KeyCode::Digit2,
            Self::Hotbar3 => KeyCode::Digit3,
            Self::Hotbar4 => KeyCode::Digit4,
            Self::Hotbar5 => KeyCode::Digit5,
            Self::Hotbar6 => KeyCode::Digit6,
            Self::Hotbar7 => KeyCode::Digit7,
            Self::Hotbar8 => KeyCode::Digit8,
            Self::Hotbar9 => KeyCode::Digit9,
            Self::Hotbar0 => KeyCode::Digit0,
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
            Self::OpenInventory => "OPEN INVENTORY",
            Self::OpenInfoHud => "TOGGLE INFO HUD",
            Self::Hotbar1 => "HOTBAR SLOT 1",
            Self::Hotbar2 => "HOTBAR SLOT 2",
            Self::Hotbar3 => "HOTBAR SLOT 3",
            Self::Hotbar4 => "HOTBAR SLOT 4",
            Self::Hotbar5 => "HOTBAR SLOT 5",
            Self::Hotbar6 => "HOTBAR SLOT 6",
            Self::Hotbar7 => "HOTBAR SLOT 7",
            Self::Hotbar8 => "HOTBAR SLOT 8",
            Self::Hotbar9 => "HOTBAR SLOT 9",
            Self::Hotbar0 => "HOTBAR SLOT 0",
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
            Self::OpenInventory => "TOGGLE THE INVENTORY SCREEN",
            Self::OpenInfoHud => "TOGGLE THE INFO HUD OVERLAY",
            Self::Hotbar1 => "SELECT HOTBAR SLOT 1",
            Self::Hotbar2 => "SELECT HOTBAR SLOT 2",
            Self::Hotbar3 => "SELECT HOTBAR SLOT 3",
            Self::Hotbar4 => "SELECT HOTBAR SLOT 4",
            Self::Hotbar5 => "SELECT HOTBAR SLOT 5",
            Self::Hotbar6 => "SELECT HOTBAR SLOT 6",
            Self::Hotbar7 => "SELECT HOTBAR SLOT 7",
            Self::Hotbar8 => "SELECT HOTBAR SLOT 8",
            Self::Hotbar9 => "SELECT HOTBAR SLOT 9",
            Self::Hotbar0 => "SELECT HOTBAR SLOT 0",
            Self::Pause => "TOGGLE THE PAUSE MENU",
        }
    }

    pub const fn hotbar_slot_index(self) -> Option<usize> {
        match self {
            Self::Hotbar1 => Some(0),
            Self::Hotbar2 => Some(1),
            Self::Hotbar3 => Some(2),
            Self::Hotbar4 => Some(3),
            Self::Hotbar5 => Some(4),
            Self::Hotbar6 => Some(5),
            Self::Hotbar7 => Some(6),
            Self::Hotbar8 => Some(7),
            Self::Hotbar9 => Some(8),
            Self::Hotbar0 => Some(9),
            _ => None,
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
            Self::OpenInventory | Self::OpenInfoHud | Self::Pause => {
                let _ = (world, dt);
            }
            _ => { let _ = (world, dt); }
        }
    }

    pub fn execute_triggered(
        self, 
        toggle_inventory: &mut impl FnMut(),
        toggle_info_hud: &mut impl FnMut(),
        toggle_pause: &mut impl FnMut(),
        select_hotbar: &mut impl FnMut(usize),
    ) -> bool {
        match self {
            Self::OpenInventory => {
                toggle_inventory();
                true
            }
            Self::OpenInfoHud => {
                toggle_info_hud();
                true
            }
            Self::Pause => {
                toggle_pause();
                true
            }
            other if other.hotbar_slot_index().is_some() => {
                if let Some(idx) = other.hotbar_slot_index() {
                    select_hotbar(idx);
                }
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
        KeyCode::Digit0 => "0".to_string(),
        KeyCode::Digit1 => "1".to_string(),
        KeyCode::Digit2 => "2".to_string(),
        KeyCode::Digit3 => "3".to_string(),
        KeyCode::Digit4 => "4".to_string(),
        KeyCode::Digit5 => "5".to_string(),
        KeyCode::Digit6 => "6".to_string(),
        KeyCode::Digit7 => "7".to_string(),
        KeyCode::Digit8 => "8".to_string(),
        KeyCode::Digit9 => "9".to_string(),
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
        mut toggle_inventory: impl FnMut(),
        mut toggle_info_hud: impl FnMut(),
        mut toggle_pause: impl FnMut(),
        mut select_hotbar: impl FnMut(usize),
    ) -> bool {
        for &action in &KeybindAction::ALL {
            if self.key_for(action) == code && action.execute_triggered(&mut toggle_inventory, &mut toggle_info_hud, &mut toggle_pause, &mut select_hotbar) {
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