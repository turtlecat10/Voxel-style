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

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum GuiAction {
    Resume,
    SetFov(f32),
}

#[derive(Clone, Debug)]
pub struct GuiButton {
    pub rect: Rect,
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
pub enum GuiElement {
    Panel {
        rect: Rect,
        color: [f32; 4],
        children: Vec<GuiElement>,
    },
    Button(GuiButton),
    Slider(GuiSlider),
}

pub struct GuiState {
    pub root: GuiElement,
    pub cursor_pos: [f32; 2],
}

impl GuiState {
    pub fn build_pause_menu(width: f32, height: f32, current_fov: f32) -> Self {
        let panel_w = 340.0;
        let panel_h = 200.0;
        let panel_x = (width - panel_w) * 0.5;
        let panel_y = (height - panel_h) * 0.5;

        let slider_w = 260.0;
        let slider_h = 14.0;
        let slider_x = panel_x + (panel_w - slider_w) * 0.5;
        let slider_y = panel_y + 48.0;

        let btn_w = 200.0;
        let btn_h = 42.0;
        let btn_x = panel_x + (panel_w - btn_w) * 0.5;
        let btn_y = panel_y + 112.0;

        let root = GuiElement::Panel {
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
                            rect: Rect::new(btn_x, btn_y, btn_w, btn_h),
                            color: [0.26, 0.26, 0.30, 1.0],
                            hover_color: [0.38, 0.38, 0.44, 1.0],
                            action: GuiAction::Resume,
                        }),
                    ],
                },
            ],
        };

        Self {
            root,
            cursor_pos: [width * 0.5, height * 0.5],
        }
    }

    pub fn relayout(&mut self, width: f32, height: f32) {
        let fov = self.fov_value().unwrap_or(70.0);
        *self = Self::build_pause_menu(width, height, fov);
    }

    pub fn fov_value(&self) -> Option<f32> {
        fn find_fov(el: &GuiElement) -> Option<f32> {
            match el {
                GuiElement::Slider(s) => Some(s.value),
                GuiElement::Panel { children, .. } => children.iter().find_map(find_fov),
                GuiElement::Button(_) => None,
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
}