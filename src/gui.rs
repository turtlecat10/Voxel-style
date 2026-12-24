use std::time::{Duration, Instant};

use crate::camera::Camera;
use crate::keybinds::{keycode_display_name, KeybindAction, Keybinds};
use crate::inventory::{HOTBAR_SLOTS, INVENTORY_COLS, INVENTORY_ROWS, INVENTORY_SLOTS};

const HOVER_DESCRIPTION_DELAY: Duration = Duration::from_secs(1);
const BASE_KEYBIND_ROW_H: f32 = 42.0;
const BASE_KEYBIND_ROW_GAP: f32 = 8.0;
const BASE_GUI_WIDTH: f32 = 1280.0;
const BASE_GUI_HEIGHT: f32 = 720.0;

pub fn compute_gui_scale(width: f32, height: f32) -> f32 {
    let sx = width.max(1.0) / BASE_GUI_WIDTH;
    let sy = height.max(1.0) / BASE_GUI_HEIGHT;
    sx.min(sy).max(1.0)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScreenMode {
    Playing,
    Inventory,
    Paused,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GuiScreen {
    Pause,
    Keybinds,
}

pub fn hotbar_slot_rects(width: f32, height: f32) -> [Rect; HOTBAR_SLOTS] {
    let s = compute_gui_scale(width, height);
    let slot_size = 44.0 * s;
    let gap = 4.0 * s;
    let total_w = HOTBAR_SLOTS as f32 * slot_size + (HOTBAR_SLOTS - 1) as f32 * gap;
    let start_x = (width - total_w) * 0.5;
    let start_y = height - slot_size - 14.0 * s;

    std::array::from_fn(|i| {
        Rect::new(start_x + i as f32 * (slot_size + gap), start_y, slot_size, slot_size)
    })
}

pub fn inventory_grid_rects(width: f32, height: f32) -> ([Rect; INVENTORY_SLOTS], Rect) {
    let target_panel_h = (height * 0.75).max(180.0);
    let base_s = compute_gui_scale(width, height);

    let pad_top_ratio = 36.0 / 260.0;
    let pad_bottom_ratio = 18.0 / 260.0;
    let hotbar_gap_ratio = 12.0 / 260.0;
    let gap_ratio = 4.0 / 260.0;
    let slot_ratio = 44.0 / 260.0;

    let denom_h = (INVENTORY_ROWS as f32) * slot_ratio + ((INVENTORY_ROWS - 1) as f32) * gap_ratio + hotbar_gap_ratio + pad_top_ratio + pad_bottom_ratio;

    let height_unit = target_panel_h / denom_h.max(1.0);
    let raw_slot_size = height_unit * slot_ratio;
    let max_width_slot = (((width - 32.0).max(80.0)) / (INVENTORY_COLS as f32 * (1.0 + gap_ratio / slot_ratio))).max(16.0);
    let slot_size = raw_slot_size.max(44.0 * base_s).min(max_width_slot).max(16.0);
    let gap = (slot_size * (gap_ratio / slot_ratio)).max(2.0);
    let hotbar_gap = (slot_size * (hotbar_gap_ratio / slot_ratio)).max(6.0);
    let pad_top = (slot_size * (pad_top_ratio / slot_ratio)).max(24.0);
    let pad_bottom = (slot_size * (pad_bottom_ratio / slot_ratio)).max(12.0);

    let grid_w = INVENTORY_COLS as f32 * slot_size + (INVENTORY_COLS -1) as f32 * gap;
    let max_pad_x = ((width - 24.0) - grid_w).max(8.0) * 0.5;
    let pad_x = (slot_size * (18.0 / 44.0)).min(max_pad_x).max(8.0);

    let panel_w = (grid_w + pad_x * 2.0).min(width.max(1.0));
    let panel_h = target_panel_h.min(height.max(1.0));
    let panel_x = ((width - panel_w) * 0.5).round();
    let panel_y = ((height - panel_h) * 0.5).round();

    let origin_x = panel_x + (panel_w - grid_w) * 0.5;
    let origin_y = panel_y + pad_top;

    let rects = std::array::from_fn(|idx| {
        let row = idx / INVENTORY_COLS;
        let col = idx % INVENTORY_COLS;
        let extra_y = if row == INVENTORY_ROWS - 1 { hotbar_gap } else { 0.0 };
        Rect::new(
            origin_x + col as f32 * (slot_size + gap),
            origin_y + row as f32 * (slot_size + gap) + extra_y,
            slot_size,
            slot_size,
        )
    });

    (rects, Rect::new(panel_x, panel_y, panel_w, panel_h))
}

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

pub struct GuiContext<'a> {
    pub screen_mode: &'a mut ScreenMode,
    pub camera: &'a mut Camera,
    pub keybinds: &'a mut Keybinds,
    pub open_guis: &'a mut Vec<GuiScreen>,
    pub listening_action: &'a mut Option<KeybindAction>,
    pub target_rebind_action: Option<KeybindAction>,
    pub needs_renderer_camera_update: bool,
    pub needs_rebuild:bool, 
}

pub type GuiUpdateFn = fn(&mut GuiContext<'_>);

// #[derive(Copy, Clone, Debug, PartialEq)]
//  pub enum GuiAction {
//     Resume,
//     SetFov(f32),
//     OpenKeybinds,
//     OpenPauseMenu,
//     StartRebind(KeybindAction),
//     ResetKeybind(KeybindAction),
// }

#[derive(Clone)]
pub struct GuiButton {
    pub rect: Rect,
    pub label: String,
    pub text_color: [f32; 4],
    pub color: [f32; 4],
    pub hover_color: [f32; 4],
    pub text_scale: f32,
    pub update: GuiUpdateFn,
    pub rebind_action: Option<KeybindAction>,
}

impl std::fmt::Debug for GuiButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuiButton")
            .field("rect", &self.rect)
            .field("label", &self.label)
            .field("rebind_action", &self.rebind_action)
            .finish()
    }
}

impl GuiButton {
    pub fn new(rect: Rect, label: impl Into<String>, text_scale: f32, update: GuiUpdateFn) -> Self {
        Self {
            rect,
            label: label.into(),
            text_color: [0.96, 0.96, 0.98, 1.0],
            color: [0.26, 0.26, 0.30, 1.0],
            hover_color: [0.38, 0.38, 0.44, 1.0],
            text_scale,
            update,
            rebind_action: None,
        }
    }
}

#[macro_export]
macro_rules! button {
    ($rect:expr, label => $label:expr, update => $update:expr $(, scale => $scale:expr, color => $color:expr, hover => $hover:expr)? ) => {{
        let mut btn = $crate::gui::GuiButton::new($rect, $label, 2.0, $update);
        $(
            btn.text_scale = $scale;
            btn.color = $color;
            btn.hover_color = $hover;
        )?
        btn
    }};
}

pub fn resume_game(ctx: &mut GuiContext<'_>) {
    ctx.open_guis.clear();
    *ctx.listening_action = None;
    *ctx.screen_mode = ScreenMode::Playing;
    ctx.needs_rebuild = false;
}

pub fn push_gui(screen: GuiScreen, ctx: &mut GuiContext<'_>) {
    *ctx.listening_action = None;
    if ctx.open_guis.last().copied() != Some(screen) {
        ctx.open_guis.push(screen);
    }
    ctx.needs_rebuild = true;
}

pub fn open_keybinds_gui(ctx: &mut GuiContext<'_>) {
    push_gui(GuiScreen::Keybinds, ctx);
}

pub fn go_back_gui(ctx: &mut GuiContext<'_>) {
    *ctx.listening_action = None;
    if ctx.open_guis.len() > 1 {
        ctx.open_guis.pop();
        ctx.needs_rebuild = true;
    } else {
        resume_game(ctx);
    }
}

pub fn start_rebind_button(ctx: &mut GuiContext<'_>) {
    if let Some(action) = ctx.target_rebind_action {
        *ctx.listening_action = Some(action);
        ctx.needs_rebuild = true;
    }
}

pub fn reset_keybind_button(ctx: &mut GuiContext<'_>) {
    if let Some(action) = ctx.target_rebind_action {
        ctx.keybinds.reset_key(action);
        if *ctx.listening_action == Some(action) {
            *ctx.listening_action = None;
        }
        ctx.needs_rebuild = true;
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum GuiAction {
    SetFov(f32),
}

#[derive(Clone, Debug)]
pub struct GuiSlider {
    pub label: String,
    pub label_color: [f32; 4],
    pub value_color: [f32; 4],
    pub show_value: bool,
    pub show_min_max: bool,
    pub decimals: usize,
    pub track: Rect,
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub scale: f32,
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

    pub fn format_number(&self, v: f32) -> String {
        if self.decimals == 0 {
            format!("{}", v.round() as i64)
        } else {
            format!("{:.*}", self.decimals, v)
        }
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
    pub text_scale: f32,
    pub focused: bool,
    pub max_len: Option<usize>,
}

impl GuiTextField {
    pub fn new(rect: Rect, placeholder: impl Into<String>) -> Self {
        let text_scale = compute_gui_scale(rect.w, rect.h);
        Self {
            rect,
            text: String::new(),
            placeholder: placeholder.into(),
            bg_color: [0.10, 0.10, 0.12, 0.95],
            focused_bg_color: [0.16, 0.16, 0.20, 0.98],
            border_color: [0.45, 0.45, 0.52, 1.0],
            text_color: [0.96, 0.96, 0.98, 1.0],
            placeholder_color: [0.58, 0.58, 0.64, 1.0],
            text_scale,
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
    ScrollArea {
        rect: Rect,
        color: [f32; 4],
        scroll_y: f32,
        content_height: f32,
        scale: f32,
        children: Vec<GuiElement>,
    },
    Button(GuiButton),
    Slider(GuiSlider),
    TextField(GuiTextField),
    Label(GuiLabel),
}

#[derive(Copy, Clone, Debug)]
struct KeybindNameHitbox {
    action: KeybindAction,
    rect: Rect,
}


pub struct GuiState {
    pub root: GuiElement,
    pub cursor_pos: [f32; 2],
    pub open_guis: Vec<GuiScreen>,
    listening_action: Option<KeybindAction>,
    screen_size: [f32; 2],
    keybind_name_hitboxes: Vec<KeybindNameHitbox>,
    hovered_action: Option<KeybindAction>,
    hover_started_at: Option<Instant>,
    showing_hovered_description: bool,
    keybinds_scroll_y: f32,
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
            open_guis: vec![GuiScreen::Pause],
            listening_action: None,
            screen_size: [width, height],
            keybind_name_hitboxes: Vec::new(),
            hovered_action: None,
            hover_started_at: None,
            showing_hovered_description: false,
            keybinds_scroll_y: 0.0,
        };
        state.rebuild(current_fov, &Keybinds::default());
        state
    }

    pub fn current_screen(&self) -> GuiScreen {
        self.open_guis.last().copied().unwrap_or(GuiScreen::Pause)
    }

    pub fn step_back_one_layer(
        &mut self, 
        screen_mode: &mut ScreenMode,
        camera: &mut Camera, 
        keybinds: &mut Keybinds,
    ) -> bool {
        let mut ctx = GuiContext {
            screen_mode,
            camera,
            keybinds,
            open_guis: &mut self.open_guis,
            listening_action: &mut self.listening_action,
            target_rebind_action: None,
            needs_renderer_camera_update: false,
            needs_rebuild: false,
        };
        go_back_gui(&mut ctx);
        let needs_rebuild = ctx.needs_rebuild;
        if needs_rebuild {
            self.keybinds_scroll_y = 0.0;
            self.clear_hover();
            self.rebuild(camera.fov_degrees, keybinds);
        }
        true
    }

    pub fn open_pause_menu(&mut self, current_fov: f32, keybinds: &Keybinds) {
        self.open_guis = vec![GuiScreen::Pause];
        self.listening_action = None;
        self.keybinds_scroll_y = 0.0;
        self.clear_hover();
        self.rebuild(current_fov, keybinds);
    }

    pub fn open_keybinds_menu(&mut self, current_fov: f32, keybinds: &Keybinds) {
        if self.open_guis.is_empty() {
            self.open_guis.push(GuiScreen::Pause);
        }
        if self.open_guis.last().copied() != Some(GuiScreen::Keybinds) {
            self.open_guis.push(GuiScreen::Keybinds);
        }
        self.listening_action = None;
        self.keybinds_scroll_y = 0.0;
        self.clear_hover();
        self.rebuild(current_fov, keybinds);
    }

    pub fn set_listening_action(
        &mut self, 
        action: Option<KeybindAction>, 
        current_fov: f32, 
        keybinds: &Keybinds
    ) {
        self.listening_action = action;
        self.rebuild(current_fov, keybinds);
    }

    pub fn is_listening_for_key(&self) -> bool {
        self.listening_action.is_some()
    }

    pub fn listening_action(&self) -> Option<KeybindAction> {
        self.listening_action
    }

    fn clear_hover(&mut self) {
        self.hovered_action = None;
        self.hover_started_at = None;
        self.showing_hovered_description = false;
    }

    fn keybinds_list_viewport(&self) -> Rect {
        let s = self.gui_scale();
        let panel_w = 720.0 * s;
        let panel_h = 440.0 * s;
        let panel_x = (self.screen_size[0] - panel_w) * 0.5;
        let panel_y = (self.screen_size[1] - panel_h) * 0.5;
        Rect::new(panel_x + 14.0 * s, panel_y + 52.0 * s, panel_w - 28.0 * s, 272.0 * s)
    }

    fn keybinds_max_scroll(&self) -> f32 {
        let s = self.gui_scale();
        let row_h = BASE_KEYBIND_ROW_H * s;
        let row_gap = BASE_KEYBIND_ROW_GAP * s;
        let count = KeybindAction::ALL.len() as f32;
        let content_h = if count > 0.0 {
            count * row_h + (count - 1.0).max(0.0) * row_gap
        } else {
            0.0
        };
        let view_h = self.keybinds_list_viewport().h;
        (content_h - view_h).max(0.0)
    }

    pub fn on_scroll(&mut self, delta_y: f32, current_fov: f32, keybinds: &Keybinds) {
        if self.current_screen() != GuiScreen::Keybinds {
            return;
        }
        let s = self.gui_scale();
        let max_scroll = self.keybinds_max_scroll();
        let next_scroll = (self.keybinds_scroll_y - delta_y * 36.0 * s).clamp(0.0, max_scroll);
        if (next_scroll - self.keybinds_scroll_y).abs() > f32::EPSILON {
            self.keybinds_scroll_y = next_scroll;
            self.update_hover(Instant::now(), current_fov, keybinds);
            self.rebuild(current_fov, keybinds);
        }
    }

    fn detect_hovered_name(&self, x: f32, y: f32) -> Option<KeybindAction> {
        if self.current_screen() != GuiScreen::Keybinds {
            return None;
        }
        let vp = self.keybinds_list_viewport();
        if !vp.contains(x, y) {
            return None;
        }
        self.keybind_name_hitboxes.iter().find(|hb| hb.rect.contains(x, y)).map(|hb| hb.action)
    }

    pub fn update_hover(&mut self, now: Instant, current_fov: f32, keybinds: &Keybinds) {
        let current_hover = self.detect_hovered_name(self.cursor_pos[0], self.cursor_pos[1]);
        if current_hover != self.hovered_action {
            self.hovered_action = current_hover;
            self.hover_started_at = current_hover.map(|_| now);
            if self.showing_hovered_description {
                self.showing_hovered_description = false;
                self.rebuild(current_fov, keybinds);
            }
            return;
        }

        if let (Some(_action), Some(started)) = (self.hovered_action, self.hover_started_at) {
            let should_show = now.saturating_duration_since(started) >= HOVER_DESCRIPTION_DELAY;
            if should_show != self.showing_hovered_description {
                self.showing_hovered_description = should_show;
                self.rebuild(current_fov, keybinds);
            }
        }
    }

    pub fn rebuild(&mut self, current_fov: f32, keybinds: &Keybinds) {
        let width = self.screen_size[0];
        let height = self.screen_size[1];
        self.keybind_name_hitboxes.clear();

        self.root = match self.current_screen() {
            GuiScreen::Pause => Self::make_pause_root(width, height, current_fov),
            GuiScreen::Keybinds => Self::make_keybinds_root(
                width,
                height,
                keybinds, 
                self.listening_action,
                if self.showing_hovered_description {
                    self.hovered_action
                } else {
                    None
                },
                self.keybinds_scroll_y,
                &mut self.keybind_name_hitboxes,
            ),
        }
    }

    pub fn make_pause_root(width: f32, height: f32, current_fov: f32) -> GuiElement {
        let s = compute_gui_scale(width, height);
        let panel_w = (340.0 * s).min((width - 24.0).max(160.0));
        let panel_h = (260.0 * s).min((height - 24.0).max(160.0));
        let panel_x = ((width - panel_w) * 0.5).round();
        let panel_y = ((height - panel_h) * 0.5).round();

        let slider_w = (260.0 * s).min((panel_w - 32.0).max(80.0));
        let slider_h = 14.0 * s;
        let slider_x = panel_x + (panel_w - slider_w) * 0.5;
        let slider_y = panel_y + 52.0 * s;

        let btn_w = (220.0 * s).min((panel_w - 32.0).max(80.0));
        let btn_h = 40.0 * s;
        let btn_x = panel_x + (panel_w - btn_w) * 0.5;
        let resume_y = panel_y + 104.0 * s;
        let keybinds_y = panel_y + 158.0 * s;

        GuiElement::Panel {
            rect: Rect::new(0.0, 0.0, width, height),
            color: [0.0, 0.0, 0.0, 0.55],
            children: vec![
                GuiElement::Panel{
                    rect:Rect::new(panel_x, panel_y, panel_w, panel_h),
                    color: [0.14, 0.14, 0.16, 0.90],
                    children: vec![
                        GuiElement::Slider(GuiSlider {
                            label: "FOV".to_string(),
                            label_color: [0.96, 0.96, 0.98, 1.0],
                            value_color: [0.80, 0.90, 1.0, 1.0],
                            show_value: true,
                            show_min_max: true,
                            decimals: 0,
                            track: Rect::new(slider_x, slider_y, slider_w, slider_h),
                            min: 40.0,
                            max: 110.0,
                            value: current_fov.clamp(40.0, 110.0),
                            scale: s,
                            track_color: [0.28, 0.28, 0.32, 1.0],
                            fill_color: [0.25, 0.68, 0.35, 1.0],
                            knob_color: [0.95, 0.95, 0.95, 1.0],
                            dragging: false,
                        }),
                        GuiElement::Button(button! (
                            Rect::new(btn_x, resume_y, btn_w, btn_h),
                            label => "RESUME",
                            update => resume_game,
                            scale => 2.0 * s,
                            color => [0.26, 0.26, 0.30, 1.0],
                            hover => [0.38, 0.38, 0.44, 1.0]
                        )),
                        GuiElement::Button(button! (
                            Rect::new(btn_x, keybinds_y, btn_w, btn_h),
                            label => "KEYBINDS",
                            update => open_keybinds_gui,
                            scale => 2.0 * s,
                            color => [0.24, 0.30, 0.38, 1.0],
                            hover => [0.34, 0.42, 0.52, 1.0]
                        )),
                    ],
                },
            ],
        }
    }

    fn make_keybinds_root(
        width: f32,
        height: f32,
        keybinds: &Keybinds,
        listening: Option<KeybindAction>,
        tooltip_action: Option<KeybindAction>,
        scroll_y: f32,
        hitboxes: &mut Vec<KeybindNameHitbox>,
    ) -> GuiElement {
        let s = compute_gui_scale(width, height);
        let panel_w = (720.0 * s).min((width - 24.0).max(240.0));
        let panel_h = (440.0 * s).min((height - 24.0).max(220.0));
        let panel_x = ((width - panel_w) * 0.5).round();
        let panel_y = ((height - panel_h) * 0.5).round();
        let row_h = BASE_KEYBIND_ROW_H * s;
        let row_gap = BASE_KEYBIND_ROW_GAP * s;

        let mut children = Vec::new();
        children.push(GuiElement::Label(GuiLabel {
            rect: Rect::new(panel_x, panel_y + 14.0 * s, panel_w, 24.0 * s),
            text: "KEYBINDS".to_string(),
            color: [0.98, 0.98, 1.0, 1.0],
            scale: 2.0 * s,
            centered: true,
        }));

        let list_h = (272.0 * s).min((panel_h - 140.0 * s).max(80.0));
        let list_rect = Rect::new(panel_x + 14.0 * s, panel_y + 52.0 * s, (panel_w - 28.0 * s).max(120.0), list_h);
        let mut row_elements = Vec::new();
        let count = KeybindAction::ALL.len() as f32;
        let content_height = if count > 0.0 {
            count * row_h + (count - 1.0).max(0.0) * row_gap
        } else {
            0.0
        };

        for (i, action) in KeybindAction::ALL.iter().copied().enumerate() {
            let ry = list_rect.y + i as f32 * (row_h + row_gap) - scroll_y;
            let is_listening = listening == Some(action);
            let modified = keybinds.is_modified(action);

            let label_w = (action.label().chars().count() as f32 * 6.0 - 1.0) * (2.0 * s) + 12.0 * s;
            let name_rect = Rect::new(panel_x + 18.0 * s, ry + 6.0 * s, label_w.min(340.0 * s), 28.0 * s);
            let bind_rect = Rect::new(panel_x + 375.0 * s, ry + 4.0 * s, 220.0 * s, row_h - 8.0 * s);
            let reset_rect = Rect::new(panel_x + 608.0 * s, ry + 4.0 * s, 82.0 * s, row_h - 8.0 * s);

            if name_rect.y + name_rect.h >= list_rect.y && name_rect.y <= list_rect.y + list_rect.h {
                hitboxes.push(KeybindNameHitbox {
                    action,
                    rect: name_rect,
                });
            }

            let is_name_hovered = tooltip_action == Some(action);
            row_elements.push(GuiElement::Label(GuiLabel {
                rect: name_rect,
                text: action.label().to_string(),
                color: if is_name_hovered {
                    [0.55, 0.85, 1.0, 1.0]
                } else {
                    [0.96, 0.96, 0.98, 1.0]
                },
                scale: 2.0 * s,
                centered: false,
            }));

            let bind_text = if is_listening {
                "PRESS A BUTTON".to_string()
            } else {
                keycode_display_name(keybinds.key_for(action))
            };

            let mut bind_btn = button!(
                bind_rect,
                label => bind_text,
                update => start_rebind_button,
                scale => 2.0 * s,
                color => if is_listening {
                    [0.55, 0.36, 0.12, 1.0]
                } else {
                    [0.25, 0.27, 0.32, 1.0]
                },
                hover => if is_listening {
                    [0.65, 0.44, 0.16, 1.0]
                } else {
                    [0.36, 0.39, 0.46, 1.0]
                }
            );
            bind_btn.rebind_action = Some(action);
            row_elements.push(GuiElement::Button(bind_btn));

            if modified {
                let mut reset_btn = button!(
                    reset_rect,
                    label => "RESET",
                    update => reset_keybind_button,
                    scale => 2.0 * s,
                    color => [0.45, 0.22, 0.22, 1.0],
                    hover => [0.60, 0.28, 0.28, 1.0]
                );
                reset_btn.rebind_action = Some(action);
                row_elements.push(GuiElement::Button(reset_btn));
            }
        }

        children.push(GuiElement::ScrollArea {
            rect: list_rect,
            color: [0.10, 0.10, 0.12, 0.75],
            scroll_y,
            content_height,
            scale: s,
            children: row_elements,
        });

        if let Some(action) = tooltip_action {
            let tip_w = panel_w - 36.0 * s;
            let tip_h = 28.0 * s;
            let tip_x = panel_x + 18.0 * s;
            let tip_y = panel_y + panel_h - 84.0 * s;
            children.push(GuiElement::Panel {
                rect: Rect::new(tip_x, tip_y, tip_w, tip_h),
                color: [0.08, 0.09, 0.12, 0.98],
                children: vec![GuiElement::Label(GuiLabel {
                    rect: Rect::new(tip_x + 10.0, tip_y, tip_w - 20.0 * s, tip_h),
                    text: action.description().to_string(),
                    color: [0.95, 0.96, 0.98, 1.0],
                    scale: 1.5 * s,
                    centered: false,
                })],
            });
        }

        let back_w = 180.0 * s;
        let back_h = 36.0 * s;
        children.push(GuiElement::Button(button! (
            Rect::new(panel_x + (panel_w - back_w) * 0.5, panel_y + panel_h - 46.0 * s, back_w, back_h),
            label => "BACK",
            update => go_back_gui,
            scale => 2.0 * s,
            color => [0.26, 0.26, 0.30, 1.0],
            hover => [0.38, 0.38, 0.44, 1.0]
        )));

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

    pub fn relayout_with_keybinds(
        &mut self, 
        width: f32, 
        height: f32, 
        current_fov: f32, 
        keybinds: &Keybinds
    ) {
        self.screen_size = [width, height];
        self.rebuild(current_fov, keybinds);
    }

    pub fn fov_value(&self) -> Option<f32> {
        fn find_fov(el: &GuiElement) -> Option<f32> {
            match el {
                GuiElement::Slider(s) => Some(s.value),
                GuiElement::Panel { children, .. } | GuiElement::ScrollArea {children, .. } => {
                    children.iter().find_map(find_fov)
                }
                GuiElement::Button(_) | GuiElement::TextField(_) | GuiElement::Label(_) => None,
            }
        }
        find_fov(&self.root)
    }

    pub fn on_cursor_moved(
        &mut self,
        x: f32,
        y: f32,
        now: Instant,
        current_fov: f32,
        keybinds: &Keybinds,
    ) -> Option<GuiAction> {
        self.cursor_pos = [x, y];
        self.update_hover(now, current_fov, keybinds);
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

    pub fn on_mouse_press(
        &mut self, 
        x: f32, 
        y: f32,
        screen_mode: &mut ScreenMode,
        camera: &mut Camera,
        keybinds: &mut Keybinds,
    ) -> (Option<GuiAction>, bool) {
        self.cursor_pos = [x, y];
        let mut clicked_button: Option<(GuiUpdateFn, Option<KeybindAction>)> = None;
        let slider_action = Self::handle_press(&mut self.root, x, y, &mut clicked_button);

        let mut needs_renderer_cam = false;
        if let Some((update_fn, rebind_action)) = clicked_button {
            let mut ctx = GuiContext {
                screen_mode,
                camera,
                keybinds,
                open_guis: &mut self.open_guis,
                listening_action: &mut self.listening_action,
                target_rebind_action: rebind_action,
                needs_renderer_camera_update: false,
                needs_rebuild: false,
            };
            update_fn(&mut ctx);
            needs_renderer_cam = ctx.needs_renderer_camera_update;
            if ctx.needs_rebuild {
                self.keybinds_scroll_y = 0.0;
                self.clear_hover();
                self.rebuild(camera.fov_degrees, keybinds);
            }
        }

        (slider_action, needs_renderer_cam)
    }

    fn handle_press(
        el: &mut GuiElement, 
        x: f32, 
        y: f32,
        clicked_button: &mut Option<(GuiUpdateFn, Option<KeybindAction>)>,
    ) -> Option<GuiAction> {
        match el {
            GuiElement::Button(btn) if btn.rect.contains(x, y) => {
                *clicked_button = Some((btn.update, btn.rebind_action));
                None
            }
            GuiElement::Slider(s) => {
                let hit_rect = Rect::new(
                    s.track.x - 8.0 * s.scale, 
                    s.track.y - 10.0 * s.scale, 
                    s.track.w + 16.0 * s.scale, 
                    s.track.h + 20.0 * s.scale
                );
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
            GuiElement::ScrollArea { rect, children, .. } => {
                if !rect.contains(x, y) {
                    return None;
                }
                for c in children.iter_mut().rev() {
                    if let Some(act) = Self::handle_press(c, x, y, clicked_button) {
                        return Some(act);
                    }
                    if clicked_button.is_some() {
                        return None;
                    }
                }
                None
            }

            GuiElement::Panel { children, .. } => {
                for c in children.iter_mut().rev() {
                    if let Some(act) = Self::handle_press(c, x, y, clicked_button) {
                        return Some(act);
                    }
                    if clicked_button.is_some() {
                        return None;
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
            GuiElement::Panel { children, .. } | GuiElement::ScrollArea { children, .. } => {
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
                GuiElement::Panel { children, .. } | GuiElement::ScrollArea { children, .. } => {
                    children.iter().any(check)
                }
                _ => false,
            }
        }
        check(&self.root)
    }

    pub fn on_text_input(&mut self, ch: char) {
        fn push(el: &mut GuiElement, ch: char) {
            match el {
                GuiElement::TextField(tf) if tf.focused => tf.push_char(ch),
                GuiElement::Panel { children, .. } | GuiElement::ScrollArea{ children, .. } => {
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
                GuiElement::Panel { children, .. } | GuiElement::ScrollArea { children, .. } => {
                    for c in children {
                        pop(c);
                    }
                }
                _ => {}
            }
        }
        pop(&mut self.root);
    }

    fn gui_scale(&self) -> f32 {
        compute_gui_scale(self.screen_size[0], self.screen_size[1])
    }
}