use winit::keyboard::KeyCode;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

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
            Self::MoveForward => "MOVE FORWARD",
            Self::MoveBackward => "MOVE BACKWARD",
            Self::MoveLeft => "STRAFE LEFT",
            Self::MoveRight => "STRAFE RIGHT",
            Self::Jump => "LEAP UPWARD",
            Self::Pause => "OPEN OR CLOSE PAUSE MENU",
        }
    }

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
pub struct KeybindConfig {
    pub bindings: [(KeybindAction, KeyCode); 6],
}

impl Default for KeybindConfig {
    fn default() -> Self {
        Self {
            bindings: KeybindAction::ALL.map(|a| (a, a.default_key())),
        }
    }
}

impl KeybindConfig {
    pub fn key_for(&self, action: KeybindAction) -> KeyCode {
        self.bindings.iter().find(|(a, _)| *a == action).map(|(_, k)| *k).unwrap_or_else(|| action.default_key())
    }

    pub fn set_key(&mut self, action: KeybindAction, key:KeyCode) {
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
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum GuiAction {
    Resume,
    SetFov(f32),
    OpenKeybinds,
    OpenPauseMenu,
    StartRebind(KeybindAction),
    ResetKeybind(KeybindAction),
}

#[derive(Clone, Debug)]
pub struct GuiButton {
    pub rect: Rect,
    pub label: String,
    pub text_color: [f32; 4],
    pub color: [f32; 4],
    pub hover_color: [f32; 4],
    pub action: GuiAction,
}

#[derive(Clone, Debug)]
pub struct GuiSlider {
    pub track: Rect,
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub track_color: [f32; 4],
    pub fill_color: [f32; 4],
    pub knob_color: [f32; 4],
    pub dragging: bool,
}

impl GuiSlider {
    pub fn normalized(&self) -> f32 {
        if (self.max - self.min).abs() < f32::EPSILON {
            0.0
        } else {
            ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        }
    }

    pub fn set_from_cursor_x(&mut self, cursor_x: f32) -> f32 {
        let t = ((cursor_x - self.track.x) / self.track.w.max(1.0)).clamp(0.0, 1.0);
        self.value = self.min + t * (self.max - self.min);
        self.value
    }
}

#[derive(Clone, Debug)]
pub struct GuiTextField {
    pub rect: Rect,
    pub text: String,
    pub placeholder: String,
    pub bg_color: [f32; 4],
    pub focused_bg_color: [f32; 4],
    pub border_color: [f32; 4],
    pub text_color: [f32; 4],
    pub placeholder_color: [f32; 4],
    pub focused: bool,
    pub max_len: Option<usize>,
}

impl GuiTextField {
    pub fn new(rect: Rect, placeholder: impl Into<String>) -> Self {
        Self {
            rect,
            text: String::new(),
            placeholder: placeholder.into(),
            bg_color: [0.10, 0.10, 0.12, 0.95],
            focused_bg_color: [0.16, 0.16, 0.20, 0.98],
            border_color: [0.45, 0.45, 0.52, 1.0],
            text_color: [0.96, 0.96, 0.98, 1.0],
            placeholder_color: [0.58, 0.58, 0.64, 1.0],
            focused: false,
            max_len: None,
        }
    }

    pub fn push_char(&mut self, ch: char) {
        if !ch.is_control() && self.max_len.is_none_or(|m| self.text.chars().count() < m) {
            self.text.push(ch);
        }
    }

    pub fn pop_char(&mut self) {
        self.text.pop();
    }
}

#[derive(Clone, Debug)]
pub struct GuiLabel {
    pub rect: Rect,
    pub text: String,
    pub color: [f32; 4],
    pub scale: f32,
    pub centered: bool,
}

#[derive(Clone, Debug)]
pub enum GuiElement {
    Panel {
        rect: Rect,
        color: [f32; 4],
        children: Vec<GuiElement>,
    },
    Button(GuiButton),
    Slider(GuiSlider),
    TextField(GuiTextField),

    Label(GuiLabel),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum MenuScreen {
    Pause,
    Keybinds,
}

pub struct GuiState {
    pub root: GuiElement,
    pub cursor_pos: [f32; 2],
    screen: MenuScreen,
    listening_action: Option<KeybindAction>,
    screen_size: [f32; 2],
}

impl GuiState {
    pub fn build_pause_menu(width: f32, height: f32, current_fov: f32) -> Self {
        let mut state = Self {
            root: GuiElement::Panel {
                rect: Rect::new(0.0, 0.0, width, height),
                color: [0.0, 0.0, 0.0, 0.55],
                children: Vec::new(),
            },
            cursor_pos: [width * 0.5, height * 0.5],
            screen: MenuScreen::Pause,
            listening_action: None,
            screen_size: [width, height],
        };
        state.rebuild(current_fov, &KeybindConfig::default());
        state
    }

    pub fn open_pause_menu(&mut self, current_fov: f32, keybinds: &KeybindConfig) {
        self.screen = MenuScreen::Pause;
        self.listening_action = None;
        self.rebuild(current_fov, keybinds);
    }

    pub fn open_keybinds_menu(&mut self, current_fov: f32, keybinds: &KeybindConfig) {
        self.screen = MenuScreen::Keybinds;
        self.listening_action = None;
        self.rebuild(current_fov, keybinds);
    }

    pub fn set_listening_action(&mut self, action: Option<KeybindAction>, current_fov: f32, keybinds: &KeybindConfig) {
        self.listening_action = action;
        self.rebuild(current_fov, keybinds);
    }

    pub fn is_listening_for_key(&self) -> bool {
        self.listening_action.is_some()
    }

    pub fn listening_action(&self) -> Option<KeybindAction> {
        self.listening_action
    }

    pub fn rebuild(&mut self, current_fov: f32, keybinds: &KeybindConfig) {
        let width = self.screen_size[0];
        let height = self.screen_size[1];

        self.root = match self.screen {
            MenuScreen::Pause => Self::make_pause_root(width, height, current_fov),
            MenuScreen::Keybinds => Self::make_keybinds_root(width, height, keybinds, self.listening_action),
        }
    }

    pub fn make_pause_root(width: f32, height: f32, current_fov: f32) -> GuiElement {
        let panel_w = 340.0;
        let panel_h = 250.0;
        let panel_x = (width - panel_w) * 0.5;
        let panel_y = (height - panel_h) * 0.5;

        let slider_w = 260.0;
        let slider_h = 14.0;
        let slider_x = panel_x + (panel_w - slider_w) * 0.5;
        let slider_y = panel_y + 44.0;

        let btn_w = 220.0;
        let btn_h = 40.0;
        let btn_x = panel_x + (panel_w - btn_w) * 0.5;
        let resume_y = panel_y + 92.0;
        let keybinds_y = panel_y + 146.0;

        GuiElement::Panel {
            rect: Rect::new(0.0, 0.0, width, height),
            color: [0.0, 0.0, 0.0, 0.55],
            children: vec![
                GuiElement::Panel{
                    rect:Rect::new(panel_x, panel_y, panel_w, panel_h),
                    color: [0.14, 0.14, 0.16, 0.90],
                    children: vec![
                        GuiElement::Slider(GuiSlider {
                            track: Rect::new(slider_x, slider_y, slider_w, slider_h),
                            min: 40.0,
                            max: 110.0,
                            value: current_fov.clamp(40.0, 110.0),
                            track_color: [0.28, 0.28, 0.32, 1.0],
                            fill_color: [0.25, 0.68, 0.35, 1.0],
                            knob_color: [0.95, 0.95, 0.95, 1.0],
                            dragging: false,
                        }),
                        GuiElement::Button(GuiButton {
                            rect: Rect::new(btn_x, resume_y, btn_w, btn_h),
                            label: "RESUME".to_string(),
                            text_color: [0.96, 0.96, 0.98, 1.0],
                            color: [0.26, 0.26, 0.30, 1.0],
                            hover_color: [0.38, 0.38, 0.44, 1.0],
                            action: GuiAction::Resume,
                        }),
                        GuiElement::Button(GuiButton {
                            rect: Rect::new(btn_x, keybinds_y, btn_w, btn_h),
                            label: "KEYBINDS".to_string(),
                            text_color: [0.96, 0.96, 0.98, 1.0],
                            color: [0.24, 0.30, 0.38, 1.0],
                            hover_color: [0.34, 0.42, 0.52, 1.0],
                            action: GuiAction::OpenKeybinds,
                        }),
                    ],
                },
            ],
        }
    }

    fn make_keybinds_root(
        width: f32,
        height: f32,
        keybinds: &KeybindConfig,
        listening: Option<KeybindAction>,
    ) -> GuiElement {
        let panel_w = 700.0;
        let panel_h = 430.0;
        let panel_x = (width - panel_w) * 0.5;
        let panel_y = (height - panel_h) * 0.5;

        let mut children = Vec::new();
        children.push(GuiElement::Label(GuiLabel {
            rect: Rect::new(panel_x, panel_y + 14.0, panel_w, 24.0),
            text: "KEYBINDS".to_string(),
            color: [0.98, 0.98, 1.0, 1.0],
            scale: 2.5,
            centered: true,
        }));

        let row_h = 42.0;
        let row_gap = 8.0;
        let start_y = panel_y + 52.0;

        for (i, action) in KeybindAction::ALL.iter().copied().enumerate() {
            let ry = start_y + i as f32 * (row_h + row_gap);
            let is_listening = listening == Some(action);
            let modified = keybinds.is_modified(action);

            let info_rect = Rect::new(panel_x + 18.0, ry, 340.0, row_h);
            let bind_w = 210.0;
            let bind_rect = Rect::new(panel_x + 370.0, ry + 4.0, bind_w, row_h - 8.0);
            let reset_rect = Rect::new(panel_x + 590.0, ry + 4.0, 90.0, row_h - 8.0);

            children.push(GuiElement::Label(GuiLabel {
                rect: Rect::new(info_rect.x, info_rect.y + 4.0, info_rect.w, 16.0),
                text: action.label().to_string(),
                color: [0.96, 0.96, 0.98, 1.0],
                scale: 2.0,
                centered: false,
            }));

            children.push(GuiElement::Label(GuiLabel {
                rect: Rect::new(info_rect.x, info_rect.y + 22.0, info_rect.w, 16.0),
                text: action.description().to_string(),
                color: [0.72, 0.75, 0.80, 1.0],
                scale: 1.5,
                centered: false,
            }));

            let bind_text = if is_listening {
                "PRESS A BUTTON".to_string()
            } else {
                keycode_display_name(keybinds.key_for(action))
            };

            children.push(GuiElement::Button(GuiButton {
                rect: bind_rect,
                label: bind_text,
                text_color: [0.98, 0.98, 1.0, 1.0],
                color: if is_listening {
                    [0.55, 0.36, 0.12, 1.0]
                } else {
                    [0.25, 0.27, 0.32, 1.0]
                },
                hover_color: if is_listening {
                    [0.65, 0.44, 0.16, 1.0]
                } else {
                    [0.36, 0.39, 0.46, 1.0]
                },
                action: GuiAction::StartRebind(action),
            }));

            if modified {
                children.push(GuiElement::Button(GuiButton {
                    rect: reset_rect,
                    label: "RESET".to_string(),
                    text_color: [0.98, 0.98, 1.0, 1.0],
                    color: [0.45, 0.22, 0.22, 1.0],
                    hover_color: [0.60, 0.28, 0.28, 1.0],
                    action: GuiAction::ResetKeybind(action),
                }));
            }
        }

        let back_w = 180.0;
        let back_h = 36.0;
        children.push(GuiElement::Button(GuiButton {
            rect: Rect::new(panel_x + (panel_w - back_w) * 0.5, panel_y + panel_h - 46.0, back_w, back_h),
            label: "BACK".to_string(),
            text_color: [0.96, 0.96, 0.98, 1.0],
            color: [0.26, 0.26, 0.30, 1.0],
            hover_color: [0.38, 0.38, 0.44, 1.0],
            action: GuiAction::OpenPauseMenu,
        }));

        GuiElement::Panel {
            rect: Rect::new(0.0, 0.0, width, height),
            color: [0.0, 0.0, 0.0, 0.55],
            children: vec![GuiElement::Panel {
                rect: Rect::new(panel_x, panel_y, panel_w, panel_h),
                color: [0.14, 0.14, 0.16, 0.94],
                children,
            }],
        }
    }

    pub fn relayout(&mut self, width: f32, height: f32) {
        self.screen_size = [width, height];
        let fov = self.fov_value().unwrap_or(70.0);
        let default_kb = KeybindConfig::default();
        self.rebuild(fov, &default_kb);
    }

    pub fn relayout_with_keybinds(&mut self, width: f32, height: f32, current_fov: f32, keybinds: &KeybindConfig) {
        self.screen_size = [width, height];
        self.rebuild(current_fov, keybinds);
    }

    pub fn fov_value(&self) -> Option<f32> {
        fn find_fov(el: &GuiElement) -> Option<f32> {
            match el {
                GuiElement::Slider(s) => Some(s.value),
                GuiElement::Panel { children, .. } => children.iter().find_map(find_fov),
                GuiElement::Button(_) | GuiElement::TextField(_) | GuiElement::Label(_) => None,
            }
        }
        find_fov(&self.root)
    }

    pub fn on_cursor_moved(&mut self, x: f32, y: f32) -> Option<GuiAction> {
        self.cursor_pos = [x, y];
        Self::handle_move(&mut self.root, x)
    }

    fn handle_move(el: &mut GuiElement, x: f32) -> Option<GuiAction> {
        match el {
            GuiElement::Slider(s) if s.dragging => {
                let val = s.set_from_cursor_x(x);
                Some(GuiAction::SetFov(val))
            }
            GuiElement::Panel { children, .. } => {
                for c in children {
                    if let Some(act) = Self::handle_move(c, x) {
                        return Some(act);
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub fn on_mouse_press(&mut self, x: f32, y: f32) -> Option<GuiAction> {
        self.cursor_pos = [x, y];
        Self::handle_press(&mut self.root, x, y)
    }

    fn handle_press(el: &mut GuiElement, x: f32, y: f32) -> Option<GuiAction> {
        match el {
            GuiElement::Button(btn) if btn.rect.contains(x, y) => Some(btn.action),
            GuiElement::Slider(s) => {
                let hit_rect = Rect::new(s.track.x - 8.0, s.track.y - 10.0, s.track.w + 16.0, s.track.h + 20.0);
                if hit_rect.contains(x, y) {
                    s.dragging = true;
                    let val = s.set_from_cursor_x(x);
                    return Some(GuiAction::SetFov(val));
                }
                None
            }
            GuiElement::TextField(tf) => {
                tf.focused = tf.rect.contains(x, y);
                None
            }
            GuiElement::Panel { children, .. } => {
                for c in children.iter_mut().rev() {
                    if let Some(act) = Self::handle_press(c, x, y) {
                        return Some(act);
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub fn on_mouse_release(&mut self) {
        Self::handle_release(&mut self.root);
    }

    fn handle_release(el: &mut GuiElement) {
        match el {
            GuiElement::Slider(s) => s.dragging = false,
            GuiElement::Panel { children, .. } => {
                for c in children {
                    Self::handle_release(c);
                }
            }
            _ => {}
        }
    }

    pub fn has_focused_text_field(&self) -> bool {
        fn check(el: &GuiElement) -> bool {
            match el {
                GuiElement::TextField(tf) => tf.focused,
                GuiElement::Panel { children, .. } => children.iter().any(check),
                _ => false,
            }
        }
        check(&self.root)
    }

    pub fn on_text_input(&mut self, ch: char) {
        fn push(el: &mut GuiElement, ch: char) {
            match el {
                GuiElement::TextField(tf) if tf.focused => tf.push_char(ch),
                GuiElement::Panel { children, .. } => {
                    for c in children {
                        push(c, ch);
                    }
                }
                _ => {}
            }
        }
        push(&mut self.root, ch);
    }

    pub fn on_backspace(&mut self) {
        fn pop(el: &mut GuiElement) {
            match el {
                GuiElement::TextField(tf) if tf.focused => tf.pop_char(),
                GuiElement::Panel { children, .. } => {
                    for c in children {
                        pop(c);
                    }
                }
                _ => {}
            }
        }
        pop(&mut self.root);
    }
}