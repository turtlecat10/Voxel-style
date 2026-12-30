use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::camera::Camera;
use crate::info_hud::{is_valid_format_spec, is_valid_line_index, InfoHudConfig, InfoLineKind};
use crate::keybinds::{keycode_display_name, KeybindAction, Keybinds};
use crate::inventory::{HOTBAR_SLOTS, INVENTORY_COLS, INVENTORY_ROWS, INVENTORY_SLOTS};
use crate::player::Player;

const HOVER_DESCRIPTION_DELAY: Duration = Duration::from_secs(1);
const BASE_KEYBIND_ROW_H: f32 = 42.0;
const BASE_KEYBIND_ROW_GAP: f32 = 8.0;
const BASE_INFO_ROW_H: f32 = 40.0;
const BASE_INFO_ROW_GAP: f32 = 6.0;
const BASE_GUI_WIDTH: f32 = 1280.0;
const BASE_GUI_HEIGHT: f32 = 720.0;
pub const MIN_USER_GUI_SCALE: f32 = 0.75;
pub const MAX_USER_GUI_SCALE: f32 = 2.0;

pub fn compute_gui_scale(width: f32, height: f32) -> f32 {
    let sx = width.max(1.0) / BASE_GUI_WIDTH;
    let sy = height.max(1.0) / BASE_GUI_HEIGHT;
    sx.min(sy).max(1.0)
}

pub fn compute_effective_gui_scale(width: f32, height: f32, user_scale: f32) -> f32 {
    (compute_gui_scale(width, height) * user_scale.clamp(MIN_USER_GUI_SCALE, MAX_USER_GUI_SCALE)).max(0.75)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ScreenMode {
    Playing,
    Inventory,
    Paused,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum GuiScreen {
    Pause,
    Keybinds,
    InfoHud,
}

impl GuiScreen {
    pub const ALL: [Self; 3] = [
        Self::InfoHud,
        Self::Keybinds,
        Self::Pause,
    ];

    pub const fn priority(self) -> u32 {
        match self {
            Self::InfoHud => 10,
            Self::Keybinds => 20,
            Self::Pause => 100,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GuiVarRef {
    None,
    PlayerSpeed,
    PlayerSpeedX,
    PlayerSpeedY,
    PlayerSpeedZ,
    PlayerPosX,
    PlayerPosY,
    PlayerPosZ,
    CameraFov,
    KeybindActionRef(KeybindAction),
    InfoLineRef(InfoLineKind),
    InfoLineIndex(InfoLineKind),
    InfoLabel(InfoLineKind),
    InfoFormat(InfoLineKind),
}


#[derive(Copy, Clone, Debug, PartialEq)]
pub enum ElementWidth {
    Fraction(f32),
    Ratio(u32, u32),
    Fixed(f32),
}

impl ElementWidth {
    pub const fn frac(num: u32, den: u32) -> Self {
        Self::Ratio(num, den)
    }

    pub fn resolve(self, container_w: f32, scale: f32) -> f32 {
        match self {
            Self::Fraction(f) => (container_w * f).max(0.0),
            Self::Ratio(num, den) => {
                if den == 0 {
                    0.0
                } else {
                    (container_w * (num as f32 / den as f32)).max(0.0)
                }
            }
            Self::Fixed(px) => (px * scale).max(0.0),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ListElementKind {
    Label,
    Button,
    TextField,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ElementListEntry {
    pub kind: ListElementKind,
    pub width: ElementWidth,
    pub connected: bool,
    pub vars: Vec<GuiVarRef>,
}

impl ElementListEntry {
    pub fn new(kind: ListElementKind, width: ElementWidth, connected: bool, vars: impl IntoIterator<Item = GuiVarRef>) -> Self {
        let collected: Vec<GuiVarRef> = vars.into_iter().filter(|v| *v != GuiVarRef::None).collect();
        Self {
            kind,
            width,
            connected: connected|| !collected.is_empty(),
            vars: collected,
        }
    }

    pub fn label(width: ElementWidth, connected: bool, vars: impl IntoIterator<Item = GuiVarRef>) -> Self {
        Self::new(ListElementKind::Label, width, connected, vars)
    }
    pub fn button(width: ElementWidth, connected: bool, vars: impl IntoIterator<Item = GuiVarRef>) -> Self {
        Self::new(ListElementKind::Button, width, connected, vars)
    }
    pub fn text_field(width: ElementWidth, connected: bool, vars: impl IntoIterator<Item = GuiVarRef>) -> Self {
        Self::new(ListElementKind::TextField, width, connected, vars)
    }
}

#[derive(Clone, Debug)]
pub struct ElementListLayout {
    pub entries: Vec<ElementListEntry>,
    pub gap: f32,
}

impl ElementListLayout {
    pub fn new(entries: Vec<ElementListEntry>, gap: f32) -> Self {
        Self { entries, gap }
    }

    pub fn compute_rects(&self, row_rect: Rect, scale: f32) -> Vec<Rect> {
        let count = self.entries.len();
        if count == 0 {
            return Vec::new();
        }
        let total_gap = self.gap * (count.saturating_sub(1) as f32);
        let usable_w = (row_rect.w - total_gap).max(0.0);
        let mut rects = Vec::with_capacity(count);
        let mut cursor_x = row_rect.x;
        for entry in &self.entries {
            let w = entry.width.resolve(usable_w, scale);
            rects.push(Rect::new(cursor_x, row_rect.y, w, row_rect.h));
            cursor_x += w + self.gap;
        }
        rects
    }
}

#[derive(Debug)]
pub struct GuiVarBinding {
    pub var_ref: GuiVarRef,
    pub target_text: Option<Rc<RefCell<String>>>,
}

impl GuiVarBinding {
    pub fn new(var_ref: GuiVarRef) -> Self {
        Self {
            var_ref,
            target_text: None,
        }
    }

    pub fn with_text_ref(var_ref: GuiVarRef, target_text: Rc<RefCell<String>>) -> Self {
        Self {
            var_ref,
            target_text: Some(target_text),
        }
    }
}

pub struct GuiVarContext<'a> {
    pub player: &'a Rc<RefCell<Player>>,
    pub camera: &'a Rc<RefCell<Camera>>,
    pub info_hud: &'a Rc<RefCell<InfoHudConfig>>,
}

impl<'a> GuiVarContext<'a> {
    pub fn resolve_var(&self, var_ref: GuiVarRef) -> Option<String> {
        let hud = self.info_hud.borrow();
        let cam = self.camera.borrow();
        let ply = self.player.borrow();
        match var_ref {
            GuiVarRef::None => None,
            GuiVarRef::PlayerSpeed => Some(format!("{:.2}", hud.speed_abs)),
            GuiVarRef::PlayerSpeedX => Some(format!("{:.2}", hud.speed_xyz.x)),
            GuiVarRef::PlayerSpeedY => Some(format!("{:.2}", hud.speed_xyz.y)),
            GuiVarRef::PlayerSpeedZ => Some(format!("{:.2}", hud.speed_xyz.z)),
            GuiVarRef::PlayerPosX => Some(format!("{:.2}", ply.position.x)),
            GuiVarRef::PlayerPosY => Some(format!("{:.2}", ply.position.y)),
            GuiVarRef::PlayerPosZ => Some(format!("{:.2}", ply.position.z)),
            GuiVarRef::CameraFov => Some(format!("{:.0}", cam.fov_degrees)),
            GuiVarRef::KeybindActionRef(action) => Some(action.label().to_string()),
            GuiVarRef::InfoLineRef(kind) => Some(format!("{:?}", kind).to_ascii_uppercase()),
            GuiVarRef::InfoLineIndex(kind) => Some(hud.line(kind).line_index.to_string()),
            GuiVarRef::InfoLabel(kind) => Some(hud.line(kind).label.clone()),
            GuiVarRef::InfoFormat(kind) => Some(hud.line(kind).format.clone()),
        }
    }

    pub fn resolve_vars(&self, vars: &[GuiVarRef], sep: &str) -> String {
        vars.iter().filter_map(|&v| self.resolve_var(v))
            .collect::<Vec<_>>().join(sep)
    }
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

    let grid_w = INVENTORY_COLS as f32 * slot_size + (INVENTORY_COLS - 1) as f32 * gap;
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

    pub fn inset(self, pad_x: f32, pad_y: f32) -> Self {
        Self {
            x: self.x + pad_x,
            y: self.y + pad_y,
            w: (self.w - pad_x * 2.0).max(0.0),
            h: (self.h - pad_y * 2.0).max(0.0),
        }
    }
    
    pub fn t_y(self, y: f32, h: f32) -> Self {
        Self { y, h, ..self }
    }
}
pub struct GuiContext<'a> {
    pub screen_mode: Rc<RefCell<ScreenMode>>,
    pub camera: Rc<RefCell<Camera>>,
    pub keybinds: Rc<RefCell<Keybinds>>,
    pub info_hud: Rc<RefCell<InfoHudConfig>>,
    pub active_screens: &'a mut Vec<GuiScreen>,
    pub listening_action: &'a mut Option<KeybindAction>,
    pub user_gui_scale: Rc<RefCell<f32>>,
    pub target_rebind_action: Option<KeybindAction>,
    pub target_line_kind: Option<InfoLineKind>,
    pub needs_renderer_camera_update: bool,
    pub needs_rebuild: bool, 
}

pub type GuiUpdateFn = fn(&mut GuiContext<'_>);

#[derive(Clone)]
pub struct GuiButton {
    pub rect: Rect,
    pub label: String,
    pub var_ref: GuiVarRef,
    pub connected: bool,
    pub vars: Vec<GuiVarRef>,
    pub text_color: [f32; 4],
    pub color: [f32; 4],
    pub hover_color: [f32; 4],
    pub text_scale: f32,
    pub update: GuiUpdateFn,
    pub rebind_action: Option<KeybindAction>,
    pub line_kind: Option<InfoLineKind>,
}

impl std::fmt::Debug for GuiButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuiButton")
            .field("rect", &self.rect)
            .field("label", &self.label)
            .field("var_ref", &self.var_ref)
            .field("connected", &self.connected)
            .field("vars", &self.vars)
            .field("rebind_action", &self.rebind_action)
            .field("line_kind", &self.line_kind)
            .finish()
    }
}

impl GuiButton {
    pub fn new(rect: Rect, label: impl Into<String>, text_scale: f32, update: GuiUpdateFn) -> Self {
        Self {
            rect,
            label: label.into(),
            var_ref: GuiVarRef::None,
            connected: false,
            vars: Vec::new(),
            text_color: [0.96, 0.96, 0.98, 1.0],
            color: [0.26, 0.26, 0.30, 1.0],
            hover_color: [0.38, 0.38, 0.44, 1.0],
            text_scale,
            update,
            rebind_action: None,
            line_kind: None,
        }
    }

    pub fn quick(rect: Rect, label: impl Into<String>, scale: f32, update: GuiUpdateFn) -> Self {
        Self::new(rect ,label, scale, update)
    }

    pub fn with_var(mut self, var_ref: GuiVarRef, vars: &GuiVarContext<'_>) -> Self {
        self.var_ref = var_ref;
        if var_ref != GuiVarRef::None {
            self.connected = true;
            if !self.vars.contains(&var_ref) {
                self.vars.push(var_ref);
            }
        }
        if let Some(val) = vars.resolve_var(var_ref) {
            self.label = val;
        }
        self
    }

    pub fn with_vars(mut self, connected:bool, var_list: impl IntoIterator<Item = GuiVarRef>, vars: &GuiVarContext<'_>) -> Self {
        self.vars = var_list.into_iter().filter(|v| *v != GuiVarRef::None).collect();
        self.connected = connected || !self.vars.is_empty();
        if let Some(&first) = self.vars.first() {
            self.var_ref = first;
            let joined = vars.resolve_vars(&self.vars, " / ");
            if !joined.is_empty() {
                self.label = joined;
            }
        }
        self
    }

    pub fn colors(mut self, color: [f32; 4], hover_color: [f32; 4]) -> Self {
        self.color = color;
        self.hover_color = hover_color;
        self
    }

    pub fn for_action(mut self, action: KeybindAction) -> Self {
        self.rebind_action = Some(action);
        self
    }

    pub fn for_info_line(mut self, kind: InfoLineKind) -> Self {
        self.line_kind = Some(kind);
        self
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
    ctx.active_screens.clear();
    *ctx.listening_action = None;
    *ctx.screen_mode.borrow_mut() = ScreenMode::Playing;
    ctx.needs_rebuild = false;
}

pub fn call_gui(screen: GuiScreen, ctx: &mut GuiContext<'_>) {
    *ctx.listening_action = None;
    ctx.active_screens.retain(|&s| s != screen);
    ctx.active_screens.push(screen);
    // ctx.active_screens.sort_by_key(|s| s.priority());
    ctx.needs_rebuild = true;
}

pub fn close_gui(screen: GuiScreen, ctx: &mut GuiContext<'_>) {
    *ctx.listening_action = None;
    ctx.active_screens.retain(|&s| s != screen);
    // ctx.active_screens.sort_by_key(|s| s.priority());
    let is_paused = *ctx.screen_mode.borrow() == ScreenMode::Paused;
    if ctx.active_screens.is_empty() && is_paused {
        *ctx.screen_mode.borrow_mut() = ScreenMode::Playing;
    }
    ctx.needs_rebuild = true;
}

pub fn open_keybinds_gui(ctx: &mut GuiContext<'_>) {
    call_gui(GuiScreen::Keybinds, ctx);
}

pub fn open_info_hud_gui(ctx: &mut GuiContext<'_>) {
    call_gui(GuiScreen::InfoHud, ctx);
}

pub fn toggle_info_hud_visible(ctx: &mut GuiContext<'_>) {
    ctx.info_hud.borrow_mut().toggle_hud_visible();
    ctx.needs_rebuild = true;
}

pub fn toggle_info_line_enabled(ctx: &mut GuiContext<'_>) {
    if let Some(kind) = ctx.target_line_kind {
        let mut hud = ctx.info_hud.borrow_mut();
        let line = hud.line_mut(kind);
        line.enabled = !line.enabled;
        ctx.needs_rebuild = true;
    }
}

pub fn decrement_info_line_index(ctx: &mut GuiContext<'_>) {
    if let Some(kind) = ctx.target_line_kind {
        let mut hud = ctx.info_hud.borrow_mut();
        let line = hud.line_mut(kind);
        line.line_index = line.line_index.saturating_sub(1);
        ctx.needs_rebuild = true;
    }
}

pub fn increment_info_line_index(ctx: &mut GuiContext<'_>) {
    if let Some(kind) = ctx.target_line_kind {
        let mut hud = ctx.info_hud.borrow_mut();
        let line = hud.line_mut(kind);
        line.line_index = (line.line_index + 1).min(32);
        ctx.needs_rebuild = true;
    }
}

pub fn toggle_info_line_side(ctx: &mut GuiContext<'_>) {
    if let Some(kind) = ctx.target_line_kind {
        let mut hud = ctx.info_hud.borrow_mut();
        let line = hud.line_mut(kind);
        line.side = line.side.toggled();
        ctx.needs_rebuild = true;
    }
}

pub fn go_back_gui(ctx: &mut GuiContext<'_>) {
    *ctx.listening_action = None;
    if let Some(top_screen) = ctx.active_screens.pop() {
        // ctx.active_screens.sort_by_key(|s| s.priority());
        if top_screen == GuiScreen::Pause || ctx.active_screens.is_empty() {
            resume_game(ctx);
        } else {
            ctx.needs_rebuild = true;
        }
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
        ctx.keybinds.borrow_mut().reset_key(action);
        if *ctx.listening_action == Some(action) {
            *ctx.listening_action = None;
        }
        ctx.needs_rebuild = true;
    }
}


#[derive(Copy, Clone, Debug, PartialEq)]
pub enum GuiAction {
    SetFov(f32),
    SetGuiScale(f32),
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
    pub fn new(label: impl Into<String>, track: Rect, min: f32, max: f32, value: f32, scale: f32) -> Self {
        Self {
            label: label.into(),
            label_color: [0.96, 0.96, 0.98, 1.0],
            value_color: [0.80, 0.90, 1.0, 1.0],
            show_value: true,
            show_min_max: true,
            decimals: 0,
            track,
            min,
            max,
            value: value.clamp(min, max),
            scale,
            track_color: [0.28, 0.28, 0.32, 1.0],
            fill_color: [0.25, 0.68, 0.35, 1.0],
            knob_color: [0.95, 0.95, 0.95, 1.0],
            dragging: false,
        }
    }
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TextFieldTarget {
    None,
    InfoLineIndex(InfoLineKind),
    InfoLabel(InfoLineKind),
    InfoFormat(InfoLineKind),
}

#[derive(Clone, Debug)]
pub struct GuiTextField {
    pub rect: Rect,
    pub text: Rc<RefCell<String>>,
    pub placeholder: String,
    pub bg_color: [f32; 4],
    pub focused_bg_color: [f32; 4],
    pub border_color: [f32; 4],
    pub invalid_border_color: [f32; 4],
    pub invalid_bg_color: [f32; 4],
    pub has_error: bool,
    pub text_color: [f32; 4],
    pub placeholder_color: [f32; 4],
    pub text_scale: f32,
    pub focused: bool,
    pub cursor_pos: usize,
    pub max_len: Option<usize>,
    pub target: TextFieldTarget,
    pub var_ref: GuiVarRef,
    pub connected: bool,
    pub vars: Vec<GuiVarRef>,
}

impl GuiTextField {
    pub fn new(rect: Rect, placeholder: impl Into<String>) -> Self {
        let text_scale = (rect.h / 12.0).max(1.0);
        Self {
            rect,
            text: Rc::new(RefCell::new(String::new())),
            placeholder: placeholder.into(),
            bg_color: [0.10, 0.10, 0.12, 0.95],
            focused_bg_color: [0.16, 0.16, 0.20, 0.98],
            border_color: [0.45, 0.45, 0.52, 1.0],
            invalid_border_color: [0.98, 0.22, 0.22, 1.0],
            invalid_bg_color: [0.35, 0.08, 0.08, 0.96],
            has_error: false,
            text_color: [0.96, 0.96, 0.98, 1.0],
            placeholder_color: [0.58, 0.58, 0.64, 1.0],
            text_scale,
            focused: false,
            cursor_pos: 0,
            max_len: None,
            target: TextFieldTarget::None,
            var_ref: GuiVarRef::None,
            connected: false,
            vars: Vec::new(),
        }
    }

    pub fn set_rect_and_scale(&mut self, rect: Rect) {
        self.rect = rect;
        self.text_scale = (rect.h / 12.0).max(1.0);
    }

    pub fn with_max_len(mut self, max_len: usize) -> Self {
        self.max_len = Some(max_len);
        self
    }

    fn char_count(&self) -> usize {
        self.text.borrow().chars().count()
    }

    fn clamp_cursor(&mut self) {
        self.cursor_pos = self.cursor_pos.min(self.char_count());
    }

    fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
        s.char_indices().nth(char_idx).map_or(s.len(), |(b, _)| b)
    }

    pub fn move_cursor_home(&mut self) {
        self.cursor_pos = 0;
    }

    pub fn move_cursor_end(&mut self) {
        self.cursor_pos = self.char_count();
    }

    pub fn move_cursor_left(&mut self) {
        self.clamp_cursor();
        self.cursor_pos = self.cursor_pos.saturating_sub(1);
    }

    pub fn move_cursor_right(&mut self) {
        self.clamp_cursor();
        self.cursor_pos = (self.cursor_pos + 1).min(self.char_count());
    }

    pub fn move_cursor_word_left(&mut self) {
        self.clamp_cursor();
        let chars: Vec<char> = self.text.borrow().chars().collect();
        let mut idx = self.cursor_pos;
        while idx > 0 && chars[idx - 1].is_whitespace() {
            idx -= 1;
        }
        while idx > 0 && !chars[idx - 1].is_whitespace() {
            idx -= 1;
        }
        self.cursor_pos = idx;
    }

    pub fn move_cursor_word_right(&mut self) {
        self.clamp_cursor();
        let chars: Vec<char> = self.text.borrow().chars().collect();
        let len = chars.len();
        let mut idx = self.cursor_pos;
        while idx < len && chars[idx].is_whitespace() {
            idx += 1;
        }
        while idx < len && !chars[idx].is_whitespace() {
            idx += 1
        }
        self.cursor_pos = idx;
    }

    pub fn set_cursor_from_click(&mut self, click_x: f32) {
        let scale = self.text_scale.max(1.0);
        let pad_x = 8.0 * (scale * 0.5).max(0.5);
        let inner_x = self.rect.x + pad_x;
        let pixel_w = scale.round().max(1.0);
        let advance = 6.0 * pixel_w;
        let rel_x = (click_x - inner_x).max(0.0);
        let approx_idx = ((rel_x + advance * 0.5) / advance).floor() as usize;
        self.cursor_pos = approx_idx.min(self.char_count());
    }

    pub fn connect_vars(&mut self, connected: bool, var_list: impl IntoIterator<Item = GuiVarRef>, info_hud: &Rc<RefCell<InfoHudConfig>>) -> &mut Self {
        self.vars = var_list.into_iter().filter(|v| * v != GuiVarRef::None).collect();
        self.connected = connected || !self.vars.is_empty();
        if let Some(&first) = self.vars.first() {
            self.bind_var(first, info_hud);
        }
        self
    }

    pub fn bind_var(&mut self, var_ref: GuiVarRef, info_hud: &Rc<RefCell<InfoHudConfig>>) -> &mut Self{
        self.var_ref = var_ref;
        if var_ref != GuiVarRef::None {
            self.connected = true;
            if !self.vars.contains(&var_ref) {
                self.vars.push(var_ref);
            }
        }
        let hud = info_hud.borrow();
        match var_ref {
            GuiVarRef::InfoLineIndex(kind) => {
                self.target = TextFieldTarget::InfoLineIndex(kind);
                let line = hud.line(kind);
                *self.text.borrow_mut() = hud.line(kind).line_index.to_string();
                self.has_error = is_valid_line_index(&self.text.borrow()).is_none();
            }
            GuiVarRef::InfoLabel(kind) => {
                self.target = TextFieldTarget::InfoLabel(kind);
                let line = hud.line(kind);
                *self.text.borrow_mut() = hud.line(kind).label.clone();
                self.has_error = false;
            }
            GuiVarRef::InfoFormat(kind) => {
                self.target = TextFieldTarget::InfoFormat(kind);
                let line = hud.line(kind);
                *self.text.borrow_mut() = hud.line(kind).format.clone();
                self.has_error = !is_valid_format_spec(&self.text.borrow());
            }
            _ => {}
        }
        drop(hud);
        self.cursor_pos = self.char_count();
        let binding = GuiVarBinding::with_text_ref(var_ref, Rc::clone(&self.text));
        let _ = binding;
        self
    }

    pub fn apply_edit(&mut self, info_hud: &Rc<RefCell<InfoHudConfig>>) {
        let current_text = self.text.borrow().clone();
        let mut binding = GuiVarBinding::with_text_ref(self.var_ref, Rc::clone(&self.text));
        if let Some(dst_rc) = binding.target_text.as_deref()  {
            *dst_rc.borrow_mut() = current_text.clone();
        }
        let mut hud = info_hud.borrow_mut();
        let effective_target = match binding.var_ref {
            GuiVarRef::InfoLineIndex(kind) => TextFieldTarget::InfoLineIndex(kind),
            GuiVarRef::InfoLabel(kind) => TextFieldTarget::InfoLabel(kind),
            GuiVarRef::InfoFormat(kind) => TextFieldTarget::InfoFormat(kind),
            _ => self.target,
        };

        match effective_target {
            TextFieldTarget::InfoLineIndex(kind) => {
                if let Some(parsed) = is_valid_line_index(&current_text) {
                    self.has_error = false;
                    hud.line_mut(kind).line_index = parsed.min(32);
                } else {
                    self.has_error = true;
                    hud.line_mut(kind).line_index = kind.default_line_index();
                }
            }
            TextFieldTarget::InfoLabel(kind) => {
                self.has_error = false;
                hud.line_mut(kind).label = current_text;
            }
            TextFieldTarget::InfoFormat(kind) => {
                if is_valid_format_spec(&current_text) {
                    self.has_error = false;
                    hud.line_mut(kind).format = current_text;
                } else {
                    self.has_error = true;
                    hud.line_mut(kind).format = kind.default_format().to_string();
                }
            }
            TextFieldTarget::None => {
                self.has_error = false;
            }
        }
    }

    pub fn push_char(&mut self, ch: char) {
        self.clamp_cursor();
        let can_insert = !ch.is_control() && self.max_len.is_none_or(|m| self.text.borrow().chars().count() < m);
        if can_insert {
            let mut s= self.text.borrow_mut();
            let byte_idx = Self::char_to_byte_idx(&s, self.cursor_pos);
            s.insert(byte_idx, ch);
            self.cursor_pos += 1;
        }
    }

    pub fn pop_char(&mut self) {
        self.clamp_cursor();
        if self.cursor_pos > 0 {
            let mut s = self.text.borrow_mut();
            let start = Self::char_to_byte_idx(&s, self.cursor_pos - 1);
            let end = Self::char_to_byte_idx(&s, self.cursor_pos);
            s.replace_range(start..end, "");
            self.cursor_pos -= 1;
        }
    }
}

#[derive(Clone, Debug)]
pub struct GuiLabel {
    pub rect: Rect,
    pub text: String,
    pub var_ref: GuiVarRef,
    pub connected: bool,
    pub vars: Vec<GuiVarRef>,
    pub color: [f32; 4],
    pub scale: f32,
    pub centered: bool,
}

impl GuiLabel {
    pub fn new(rect: Rect, text: impl Into<String>, color: [f32; 4], scale: f32, centered: bool) -> Self {
        Self {
            rect,
            text: text.into(),
            var_ref: GuiVarRef::None,
            connected: false,
            vars: Vec::new(),
            color,
            scale,
            centered,
        }
    }

    pub fn with_var(mut self, var_ref: GuiVarRef, vars: &GuiVarContext<'_>) -> Self {
        self.var_ref = var_ref;
        if var_ref != GuiVarRef::None {
            self.connected = true;
            if !self.vars.contains(&var_ref) {
                self.vars.push(var_ref);
            }
        }
        if let Some(val) = vars.resolve_var(var_ref) {
            if self.text.is_empty() {
                self.text = val;
            } else {
                self.text = format!("{}: {val}", self.text);
            }
        }
        self
    }

    pub fn with_vars(mut self, connected: bool, var_list: impl IntoIterator<Item = GuiVarRef>, vars: &GuiVarContext<'_>) -> Self {
        self.vars = var_list.into_iter().filter(|v| *v != GuiVarRef::None).collect();
        self.connected = connected || !self.vars.is_empty();
        if let Some(&first) = self.vars.first() {
            self.var_ref = first;
        }
        let joined = vars.resolve_vars(&self.vars, " / ");
        if !joined.is_empty() {
            if self.text.is_empty() {
                self.text = joined;
            } else {
                self.text = format!("{}: {joined}", self.text);
            }
        }
        self
    }
}

#[derive(Clone, Debug)]
pub struct ScrollAreaItem {
    pub rect: Rect,
    pub bg_color: [f32; 4],
    pub vars: Vec<GuiVarRef>,
    pub elements: Vec<ElementListEntry>,
    pub action: Option<KeybindAction>,
    pub line_kind: Option<InfoLineKind>,
    pub labels: Vec<GuiLabel>,
    pub buttons: Vec<GuiButton>,
    pub text_fields: Vec<GuiTextField>,
}

impl ScrollAreaItem {
    pub fn new(rect: Rect, bg_color: [f32; 4]) -> Self {
        Self {
            rect,
            bg_color,
            vars: Vec::new(),
            elements: Vec::new(),
            action: None,
            line_kind: None,
            labels: Vec::new(),
            buttons: Vec::new(),
            text_fields: Vec::new(),
        }
    }

    pub fn from_element_list(
        rect: Rect,
        bg_color: [f32; 4],
        scale: f32,
        gap: f32,
        entries: Vec<ElementListEntry>,
    ) -> (Self, Vec<Rect>) {
        let mut all_vars = Vec::new();
        for entry in &entries {
            if entry.connected {
                for &v in &entry.vars {
                    if v != GuiVarRef::None && !all_vars.contains(&v) {
                        all_vars.push(v);
                    }
                }
            }
        }
        let layout = ElementListLayout::new(entries.clone(), gap);
        let rects = layout.compute_rects(rect, scale);
        let item = Self {
            rect,
            bg_color,
            vars: all_vars,
            elements: entries,
            action: None,
            line_kind: None,
            labels: Vec::new(),
            buttons: Vec::new(),
            text_fields: Vec::new(),
        };
        (item, rects)
    }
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
        element_size: f32,
        gap: f32,
        items: Vec<ScrollAreaItem>,
        scale: f32,
        children: Vec<GuiElement>,
    },
    Button(GuiButton),
    Slider(GuiSlider),
    TextField(GuiTextField),
    Label(GuiLabel),
}

impl GuiElement {

    pub fn panel(rect: Rect, color: [f32; 4], children: Vec<GuiElement>) -> Self {
        Self::Panel { rect, color, children }
    }

    pub fn scroll_area(
        rect: Rect,
        color: [f32; 4],
        scroll_y: f32,
        element_size: f32,
        gap: f32,
        items: Vec<ScrollAreaItem>,
        scale: f32,
    ) -> Self {
        Self::ScrollArea {
            rect,
            color,
            scroll_y,
            element_size,
            gap,
            items,
            scale,
            children: Vec::new(),
        }
    }

    pub fn label(lbl: GuiLabel) -> Self {
        Self::Label(lbl)
    }

    pub fn button(btn: GuiButton) -> Self {
        Self::Button(btn)
    }

    pub fn text_field(tf: GuiTextField) -> Self {
        Self::TextField(tf)
    }

    pub fn slider(slider: GuiSlider) -> Self {
        Self::Slider(slider)
    }

    pub fn scroll_content_height(&self) -> f32 {
        match self {
            GuiElement::ScrollArea { element_size, gap, items, children, .. } => {
                let count = if  !items.is_empty() {
                    items.len() as f32
                } else {
                    children.len() as f32
                };
                if count > 0.0 {
                    count * *element_size + (count - 1.0).max(0.0) * *gap
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    pub fn max_scroll(&self) -> f32 {
        match self {
            GuiElement::ScrollArea { rect, .. } => (self.scroll_content_height() - rect.h).max(0.0),
            _ => 0.0,
        }
    }

    pub fn clamp_scroll(&mut self) -> f32 {
        let max_x = self.max_scroll();
        if let GuiElement::ScrollArea { scroll_y, .. } = self {
            *scroll_y = scroll_y.clamp(0.0, max_x);
            *scroll_y
        } else {
            0.0
        }
    }
}

#[derive(Copy, Clone, Debug)]
struct KeybindNameHitbox {
    action: KeybindAction,
    rect: Rect,
}

pub struct GuiState {
    pub active_screens: Vec<GuiScreen>,
    pub panels_to_render: Vec<(GuiScreen, GuiElement)>,
    pub cursor_pos: [f32; 2],
    pub user_gui_scale: Rc<RefCell<f32>>,
    listening_action: Option<KeybindAction>,
    screen_size: [f32; 2],
    keybind_name_hitboxes: Vec<KeybindNameHitbox>,
    hovered_action: Option<KeybindAction>,
    hover_started_at: Option<Instant>,
    showing_hovered_description: bool,
    keybinds_scroll_y: f32,
    info_hud_scroll_y: f32,
}

impl GuiState {
    pub fn build_pause_menu(width: f32, height: f32, current_fov: f32, info_hud: &Rc<RefCell<InfoHudConfig>>) -> Self {
        let default_player = Rc::new(RefCell::new(Player::new(glam::Vec3::ZERO)));
        let default_camera = Rc::new(RefCell::new(Camera::new(width.max(1.0) / height.max(1.0))));
        let user_gui_scale = Rc::new(RefCell::new(1.0_f32));
        let mut state = Self {
            active_screens: vec![],
            panels_to_render: Vec::new(),
            cursor_pos: [width * 0.5, height * 0.5],
            user_gui_scale,
            listening_action: None,
            screen_size: [width, height],
            keybind_name_hitboxes: Vec::new(),
            hovered_action: None,
            hover_started_at: None,
            showing_hovered_description: false,
            keybinds_scroll_y: 0.0,
            info_hud_scroll_y: 0.0,
        };
        let default_keybinds = Rc::new(RefCell::new(Keybinds::default()));
        state.rebuild(current_fov, &default_keybinds, info_hud, &default_player, &default_camera);
        state
    }

    pub fn effective_scale(&self) -> f32 {
        compute_effective_gui_scale(self.screen_size[0], self.screen_size[1], *self.user_gui_scale.borrow())
    }

    pub fn current_screen(&self) -> GuiScreen {
        self.active_screens.last().copied().unwrap_or(GuiScreen::Pause)
    }

    pub fn call_panel(
        &mut self,
        screen: GuiScreen,
        current_fov: f32,
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        if !self.active_screens.contains(&screen) {
            self.active_screens.push(screen);
        }
        // self.active_screens.sort_by_key(|s| s.priority());
        self.listening_action = None;
        self.clear_hover();
        self.rebuild(current_fov, keybinds, info_hud, player, camera);
    }

    pub fn step_back_one_layer(
        &mut self, 
        screen_mode: Rc<RefCell<ScreenMode>>,
        camera: Rc<RefCell<Camera>>,
        keybinds: Rc<RefCell<Keybinds>>,
        info_hud: Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
    ) -> bool {
        let mut ctx = GuiContext {
            screen_mode,
            camera: Rc::clone(&camera),
            keybinds: Rc::clone(&keybinds),
            info_hud: Rc::clone(&info_hud),
            active_screens: &mut self.active_screens,
            listening_action: &mut self.listening_action,
            user_gui_scale: Rc::clone(&self.user_gui_scale),
            target_rebind_action: None,
            target_line_kind: None,
            needs_renderer_camera_update: false,
            needs_rebuild: false,
        };
        go_back_gui(&mut ctx);
        let needs_rebuild = ctx.needs_rebuild;
        if needs_rebuild {
            self.keybinds_scroll_y = 0.0;
            self.info_hud_scroll_y = 0.0;
            self.clear_hover();
            let fov = camera.borrow().fov_degrees;
            self.rebuild(fov, &keybinds, &info_hud, player, &camera);
        }
        true
    }

    pub fn open_pause_menu(
        &mut self, 
        current_fov: f32, 
        keybinds: &Rc<RefCell<Keybinds>>, 
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        self.active_screens = vec![GuiScreen::Pause];
        self.listening_action = None;
        self.keybinds_scroll_y = 0.0;
        self.info_hud_scroll_y = 0.0;
        self.clear_hover();
        self.rebuild(current_fov, keybinds, info_hud, player, camera);
    }

    pub fn open_keybinds_menu(
        &mut self, 
        current_fov: f32, 
        keybinds: &Rc<RefCell<Keybinds>>, 
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        self.call_panel(GuiScreen::Keybinds, current_fov, keybinds, info_hud, player, camera);
    }

    pub fn open_info_hud_menu(
        &mut self, 
        current_fov: f32,
        keybinds: &Rc<RefCell<Keybinds>>, 
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        self.call_panel(GuiScreen::InfoHud, current_fov, keybinds, info_hud, player, camera);
    }

    pub fn set_listening_action(
        &mut self, 
        action: Option<KeybindAction>, 
        current_fov: f32, 
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        self.listening_action = action;
        self.rebuild(current_fov, keybinds, info_hud, player, camera);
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
        let s = self.effective_scale();
        let panel_w = 720.0 * s;
        let panel_h = 440.0 * s;
        let panel_x = (self.screen_size[0] - panel_w) * 0.5;
        let panel_y = (self.screen_size[1] - panel_h) * 0.5;
        Rect::new(panel_x + 14.0 * s, panel_y + 52.0 * s, panel_w - 28.0 * s, 272.0 * s)
    }

    fn info_hud_list_viewport(&self) -> Rect {
        let w = self.screen_size[0].max(1.0);
        let h = self.screen_size[1].max(1.0);
        let s = self.effective_scale();
        let pad_x = 12.0 * s;
        let top_y = 78.0 * s;
        let bot_h = 48.0 * s;
        Rect::new(pad_x, top_y, (w - pad_x * 2.0).max(120.0), (h - top_y - bot_h).max(80.0))
    }

    fn find_scroll_area_mut<'a>(el: &'a mut GuiElement, target_rect: Rect) -> Option<&'a mut GuiElement> {
        if let GuiElement::ScrollArea { rect, .. } = el {
            if (rect.x - target_rect.x).abs() < 0.5 && (rect.y - target_rect.y).abs() < 0.5 {
                return Some(el);
            }
        }
        match el {
            GuiElement::ScrollArea { children, .. } | GuiElement::Panel { children, .. }=> {
                for c in children {
                    if let Some(found) = Self::find_scroll_area_mut(c, target_rect) {
                        return Some(found);
                    }
                }
                None
            }
            _ => None
        }
    }

    fn clamp_scroll_for_viewport(&mut self, screen: GuiScreen, viewport: Rect, raw_scroll: f32) -> f32 {
        if let Some((_, panel)) = self.panels_to_render.iter_mut().find(|(s, _)| * s== screen) && let Some(sa) = Self::find_scroll_area_mut(panel, viewport) {
            if let GuiElement::ScrollArea { scroll_y, .. } = sa {
                *scroll_y = raw_scroll;
            }
            return sa.clamp_scroll();
        }
        raw_scroll.max(0.0)
    }

    pub fn on_scroll(
        &mut self, 
        delta_y: f32, 
        current_fov: f32, 
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        let s = self.effective_scale();
        match self.current_screen() {
            GuiScreen::Keybinds => {
                let vp = self.keybinds_list_viewport();
                let next_scroll = self.clamp_scroll_for_viewport(
                    GuiScreen::Keybinds,
                    vp,
                    self.keybinds_scroll_y - delta_y * 36.0 * s,
                );
                if (next_scroll - self.keybinds_scroll_y).abs() > f32::EPSILON {
                    self.keybinds_scroll_y = next_scroll;
                    self.update_hover(Instant::now(), current_fov, keybinds, info_hud, player, camera);
                    self.rebuild(current_fov, keybinds, info_hud, player, camera);
                }
            }
            GuiScreen::InfoHud => {
                let vp = self.info_hud_list_viewport();
                let next_scroll = self.clamp_scroll_for_viewport(
                    GuiScreen::InfoHud,
                    vp,
                    self.info_hud_scroll_y - delta_y * 36.0 * s,
                );
                if (next_scroll - self.info_hud_scroll_y).abs() > f32::EPSILON {
                    self.info_hud_scroll_y = next_scroll;
                    self.rebuild(current_fov, keybinds, info_hud, player, camera);
                }
            }
            GuiScreen::Pause => {}
        }
        
    }

    fn detect_hovered_name(&self, x: f32, y: f32) -> Option<KeybindAction> {
        if !self.active_screens.contains(&GuiScreen::Keybinds) {
            return None;
        }
        let vp = self.keybinds_list_viewport();
        if !vp.contains(x, y) {
            return None;
        }
        self.keybind_name_hitboxes.iter().find(|hb| hb.rect.contains(x, y)).map(|hb| hb.action)
    }

    pub fn update_hover(
        &mut self, 
        now: Instant, 
        current_fov: f32, 
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        let current_hover = self.detect_hovered_name(self.cursor_pos[0], self.cursor_pos[1]);
        if current_hover != self.hovered_action {
            self.hovered_action = current_hover;
            self.hover_started_at = current_hover.map(|_| now);
            if self.showing_hovered_description {
                self.showing_hovered_description = false;
                self.rebuild(current_fov, keybinds, info_hud, player, camera);
            }
            return;
        }

        if let (Some(_action), Some(started)) = (self.hovered_action, self.hover_started_at) {
            let should_show = now.saturating_duration_since(started) >= HOVER_DESCRIPTION_DELAY;
            if should_show != self.showing_hovered_description {
                self.showing_hovered_description = should_show;
                self.rebuild(current_fov, keybinds, info_hud, player, camera);
            }
        }
    }

    fn build_panel(
        &self,
        screen: GuiScreen,
        width: f32,
        height: f32,
        current_fov: f32,
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        vars: &GuiVarContext<'_>,
        hitboxes: &mut Vec<KeybindNameHitbox>,
    ) -> GuiElement {
        let user_scale = *self.user_gui_scale.borrow();
        match screen {
            GuiScreen::Pause => Self::make_pause_root(width, height, current_fov, user_scale, vars),
            GuiScreen::Keybinds => Self::make_keybinds_root(
                width,
                height,
                user_scale,
                &keybinds.borrow(),
                self.listening_action,
                if self.showing_hovered_description {
                    self.hovered_action
                } else {
                    None
                },
                self.keybinds_scroll_y,
                vars,
                hitboxes,
            ),
            GuiScreen::InfoHud => Self::make_info_hud_root(width, height, user_scale, info_hud, self.info_hud_scroll_y, vars),
        }
    }

    pub fn rebuild(
        &mut self,
        current_fov: f32,
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        let width = self.screen_size[0];
        let height = self.screen_size[1];
        self.keybind_name_hitboxes.clear();
        // self.active_screens.sort_by_key(|s| s.priority());

        let vars = GuiVarContext {
            player,
            camera,
            info_hud,
        };

        let mut hitboxes = Vec::new();
        let mut ordered_panels = Vec::with_capacity(self.active_screens.len());
        for &screen in &self.active_screens {
            let mut el = self.build_panel(screen, width, height, current_fov, keybinds, info_hud, &vars, &mut hitboxes);
            if let Some(sa) = Self::find_scroll_area_mut(&mut el, self.keybinds_list_viewport()) {
                sa.clamp_scroll(); 
            }
            if let Some(sa) = Self::find_scroll_area_mut(&mut el, self.info_hud_list_viewport()) {
                sa.clamp_scroll();
            }
            ordered_panels.push((screen, el));
        }
        // ordered_panels.sort_by_key(|(screen, _)| screen.priority());
        self.keybind_name_hitboxes = hitboxes;
        self.panels_to_render = ordered_panels;
    }

    pub fn make_pause_root(width: f32, height: f32, current_fov: f32, user_gui_scale: f32, vars: &GuiVarContext<'_>) -> GuiElement {
        let s = compute_effective_gui_scale(width, height, user_gui_scale);
        let panel_w = (360.0 * s).min((width - 24.0).max(160.0));
        let panel_h = (390.0 * s).min((height - 24.0).max(200.0));
        let panel_x = ((width - panel_w) * 0.5).round();
        let panel_y = ((height - panel_h) * 0.5).round();

        let slider_w = (270.0 * s).min((panel_w - 32.0).max(80.0));
        let slider_h = 14.0 * s;
        let slider_x = panel_x + (panel_w - slider_w) * 0.5;
        let fov_slider_y = panel_y + 52.0 * s;
        let gui_slider_y = panel_y + 104.0 * s;

        let btn_w = (230.0 * s).min((panel_w - 32.0).max(80.0));
        let btn_h = 44.0 * s;
        let btn_x = panel_x + (panel_w - btn_w) * 0.5;
        let resume_y = panel_y + 156.0 * s;
        let keybinds_y = panel_y + 210.0 * s;
        let info_hud_y = panel_y + 264.0 * s;

        let mut gui_scale_slider = GuiSlider::new(
            "GUI SCALE",
            Rect::new(slider_x, gui_slider_y, slider_w, slider_h),
            MIN_USER_GUI_SCALE,
            MAX_USER_GUI_SCALE,
            user_gui_scale,
            s,
        );
        gui_scale_slider.decimals = 2;

        GuiElement::panel(
            Rect::new(0.0, 0.0, width, height),
            [0.0, 0.0, 0.0, 0.55],
            vec![
                GuiElement::panel(
                    Rect::new(panel_x, panel_y, panel_w, panel_h),
                    [0.14, 0.14, 0.16, 0.90],
                    vec![
                        GuiElement::label(
                            GuiLabel::new(
                                Rect::new(panel_x + 12.0 * s, panel_y + 8.0 * s, panel_w - 24.0 * s, 18.0 * s),
                                "SPD",
                                [0.85, 0.90, 0.98, 1.0],
                                1.25 * s,
                                true,
                            ).with_var(GuiVarRef::PlayerSpeed, vars),
                        ),
                        GuiElement::slider(GuiSlider::new(
                            "FOV",
                            Rect::new(slider_x, fov_slider_y, slider_w, slider_h),
                            40.0,
                            110.0,
                            current_fov,
                            s,
                        )),
                        GuiElement::slider(gui_scale_slider),
                        GuiElement::button(
                            GuiButton::quick(Rect::new(btn_x, resume_y, btn_w, btn_h), "RESUME", 2.0 * s, resume_game)
                                .colors([0.26, 0.26, 0.30, 1.0], [0.38, 0.38, 0.44, 1.0]),
                        ),
                        GuiElement::button(
                            GuiButton::quick(Rect::new(btn_x, keybinds_y, btn_w, btn_h), "KEYBINDS", 2.0 * s, open_keybinds_gui)
                                .colors([0.24, 0.30, 0.38, 1.0], [0.34, 0.42, 0.52, 1.0]),
                        ),
                        GuiElement::button( 
                            GuiButton::quick(Rect::new(btn_x, info_hud_y, btn_w, btn_h), "INFO HUD", 2.0 * s, open_info_hud_gui)
                                .colors([0.24, 0.36, 0.34, 1.0], [0.34, 0.48, 0.46, 1.0]),
                        ),
                    ],
                ),
            ],
        )
    }

    fn make_info_hud_root(
        width: f32, 
        height: f32,
        user_gui_scale: f32,
        info_hud: &Rc<RefCell<InfoHudConfig>>, 
        scroll_y: f32,
        vars: &GuiVarContext<'_>,
    ) -> GuiElement {
        let _ = vars;
        let s = compute_effective_gui_scale(width, height, user_gui_scale);
        let panel_w = width.max(240.0);
        let panel_h = height.max(220.0);
        let panel_x = 0.0;
        let panel_y = 0.0;
        let row_h = BASE_INFO_ROW_H * s;
        let row_gap = BASE_INFO_ROW_GAP * s;
        let hud_borrowed = info_hud.borrow();
        let hud_visible = hud_borrowed.hud_visible;

        let mut children = Vec::new();
        children.push(GuiElement::label(
            GuiLabel::new(
                Rect::new(panel_x + 14.0 * s, panel_y + 10.0 * s, panel_w * 0.4, 24.0 * s),
                "INFO HUD",
                [0.98, 0.98, 1.0, 1.0],
                1.8 * s,
                false,
            ),
        ));

        let toggle_w = (220.0 * s).min((panel_w - 36.0 * s).max(100.0));
        let toggle_h = 30.0 * s;
        let toggle_label = if hud_visible { "HUD: VISIBLE" } else { "HUD: HIDDEN" };
        children.push(GuiElement::button(
            GuiButton::quick(
                Rect::new(panel_x + (panel_w - toggle_w) * 0.5, panel_y + 42.0 * s, toggle_w, toggle_h),
                toggle_label,
                1.6 * s,
                toggle_info_hud_visible,
            ).colors(
                if hud_visible { [0.22, 0.42, 0.28, 1.0] } else { [0.42, 0.24, 0.24, 1.0] },
                if hud_visible { [0.30, 0.54, 0.36, 1.0] } else { [0.55, 0.30, 0.30, 1.0] },
            ),
        ));

        let list_top_y = panel_y + 78.0 * s;
        let list_rect = Rect::new(
            panel_x + 12.0 * s,
            list_top_y,
            (panel_w - 28.0 * s).max(120.0),
            (panel_h - 138.0 * s).max(80.0),
        );
        let mut items = Vec::new();

        let mut ordered_kinds: Vec<(usize, usize, InfoLineKind)> = InfoLineKind::ALL.iter().copied()
            .enumerate().map(|(orig_idx, kind)| (hud_borrowed.line(kind).line_index, orig_idx, kind))
            .collect();
        ordered_kinds.sort_by_key(|&(line_idx, orig_idx, _)| (line_idx, orig_idx));

        let mut same_index_counts: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for &(line_idx, _, _) in &ordered_kinds {
            *same_index_counts.entry(line_idx).or_insert(0) += 1;
        }
        let mut same_index_seen: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();

        for (i, &(line_idx, _, kind)) in ordered_kinds.iter().enumerate() {
            let cfg = hud_borrowed.line(kind).clone();
            let ry = list_rect.y + i as f32 * (row_h + row_gap) - scroll_y;
            let rx = list_rect.x + 8.0 * s;
            let rw = (list_rect.w - 24.0 * s).max(120.0);
            let row_rect = Rect::new(rx, ry, rw, row_h);

            let total_in_group = same_index_counts.get(&line_idx).copied().unwrap_or(1);
            let seen_in_group = {
                let c = same_index_seen.entry(line_idx).or_insert(0);
                *c += 1;
                *c
            };
            let num_badge = if total_in_group > 1 {
                format!("{}.{}", line_idx, seen_in_group)
            } else {
                format!("{}", line_idx)
            };

            let entries = vec![
                ElementListEntry::label(ElementWidth::frac(1, 10), false, []),
                ElementListEntry::label(ElementWidth::frac(2, 10), false, []),
                ElementListEntry::button(ElementWidth::frac(1, 10), false, []),
                ElementListEntry::text_field(ElementWidth::frac(1, 10), true, [GuiVarRef::InfoLineIndex(kind)]),
                ElementListEntry::button(ElementWidth::frac(1, 12), false, []),
                ElementListEntry::text_field(ElementWidth::frac(4, 10), true, [GuiVarRef::InfoFormat(kind)]),
            ];

            let (mut item, rects) = ScrollAreaItem::from_element_list(
                row_rect,
                [0.16, 0.17, 0.21, 0.92],
                s,
                8.0 * s,
                entries,
            );
            item.line_kind = Some(kind);
            item.vars = vec![
                GuiVarRef::InfoLineRef(kind),
                GuiVarRef::InfoLineIndex(kind),
                GuiVarRef::InfoLabel(kind),
                GuiVarRef::InfoFormat(kind),
            ];

            item.labels.push(GuiLabel::new(
                rects[0],
                format!("#{}", num_badge),
                [0.75, 0.85, 1.0, 1.0],
                1.4 * s,
                false,
            ));

            item.labels.push(GuiLabel::new(
                rects[1],
                cfg.label.clone(),
                cfg.color,
                1.45 * s,
                false,
            ));

            item.buttons.push(
                GuiButton::quick(rects[2], if cfg.enabled { "ON" } else { "OFF" }, 1.5 * s, toggle_info_line_enabled)
                    .colors(
                        if cfg.enabled { [0.22, 0.42, 0.28, 1.0] } else { [1.0, 0.06, 0.06, 1.0] },
                        if cfg.enabled { [0.30, 0.54, 0.36, 1.0] } else { [0.9, 0.10, 0.30, 1.0] },
                    ).for_info_line(kind),
            );

            let mut idx_tf = GuiTextField::new(rects[3], num_badge.as_str()).with_max_len(4);
            idx_tf.set_rect_and_scale(rects[3]);
            idx_tf.bind_var(GuiVarRef::InfoLineIndex(kind), info_hud);
            item.text_fields.push(idx_tf);

            item.buttons.push(
                GuiButton::quick(rects[4], cfg.side.label(), 1.45 * s, toggle_info_line_side)
                    .colors([0.26, 0.28, 0.34, 1.0], [0.38, 0.41, 0.48, 1.0])
                    .for_info_line(kind),
            );

            let mut fmt_tf = GuiTextField::new(rects[5], "FORMAT (.2f, ...)").with_max_len(48);
            fmt_tf.set_rect_and_scale(rects[5]);
            fmt_tf.bind_var(GuiVarRef::InfoFormat(kind), info_hud);
            item.text_fields.push(fmt_tf);

            items.push(item);
        }

        children.push(GuiElement::scroll_area(
            list_rect,
            [0.10, 0.10, 0.12, 0.75],
            scroll_y,
            row_h,
            row_gap,
            items,
            s,
        ));

        let back_w = 180.0 * s;
        let back_h = 36.0 * s;
        children.push(GuiElement::button(
            GuiButton::quick(
                Rect::new(panel_x + (panel_w - back_w)* 0.5, panel_y + panel_h - 46.0 * s, back_w, back_h),
                "BACK",
                2.0 * s,
                go_back_gui,
            ).colors([0.26, 0.26, 0.30, 1.0],[0.38, 0.38, 0.44, 1.0]),
        ));

        GuiElement::panel(
            Rect::new(0.0, 0.0, width, height),
            [0.0, 0.0, 0.0, 0.55],
            vec![GuiElement::panel(
                Rect::new(panel_x, panel_y, panel_w, panel_h),
                [0.14, 0.14, 0.16, 0.94],
                children,
            )],
        )
    }

    fn make_keybinds_root(
        width: f32,
        height: f32,
        user_gui_scale: f32,
        keybinds: &Keybinds,
        listening: Option<KeybindAction>,
        tooltip_action: Option<KeybindAction>,
        scroll_y: f32,
        vars: &GuiVarContext<'_>,
        hitboxes: &mut Vec<KeybindNameHitbox>,
    ) -> GuiElement {
        let _ = vars;
        let s = compute_effective_gui_scale(width, height, user_gui_scale);
        let panel_w = (720.0 * s).min((width - 24.0).max(240.0));
        let panel_h = (440.0 * s).min((height - 24.0).max(220.0));
        let panel_x = ((width - panel_w) * 0.5).round();
        let panel_y = ((height - panel_h) * 0.5).round();
        let row_h = BASE_KEYBIND_ROW_H * s;
        let row_gap = BASE_KEYBIND_ROW_GAP * s;

        let mut children = Vec::new();
        children.push(GuiElement::label(GuiLabel::new(
            Rect::new(panel_x, panel_y + 14.0 * s, panel_w, 24.0 * s),
            "KEYBINDS",
            [0.98, 0.98, 1.0, 1.0],
            2.0 * s,
            true,
        )));

        let list_h = (272.0 * s).min((panel_h - 140.0 * s).max(80.0));
        let list_rect = Rect::new(panel_x + 14.0 * s, panel_y + 52.0 * s, (panel_w - 28.0 * s).max(120.0), list_h);
        let mut items = Vec::new();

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



            let mut item = ScrollAreaItem::new(Rect::new(list_rect.x, ry, list_rect.w, row_h), [0.0, 0.0, 0.0, 0.0]);
            item.action = Some(action);
            item.vars = vec![GuiVarRef::KeybindActionRef(action)];
            item.elements = vec![
                ElementListEntry::label(ElementWidth::Fraction(0.5), true, [GuiVarRef::KeybindActionRef(action)]),
                ElementListEntry::button(ElementWidth::Fraction(0.32), true, [GuiVarRef::KeybindActionRef(action)]),
                ElementListEntry::button(ElementWidth::Fraction(0.14), false, []),
            ];

            let is_name_hovered = tooltip_action == Some(action);
            item.labels.push(GuiLabel::new(
                name_rect,
                String::new(),
                if is_name_hovered {
                    [0.55, 0.85, 1.0, 1.0]
                } else {
                    [0.96, 0.96, 0.98, 1.0]
                },
                2.0 * s,
                false,
            ).with_var(GuiVarRef::KeybindActionRef(action), vars));

            let bind_text = if is_listening {
                "PRESS A BUTTON".to_string()
            } else {
                keycode_display_name(keybinds.key_for(action))
            };

            item.buttons.push(
                GuiButton::quick(bind_rect, bind_text, 2.0 * s, start_rebind_button)
                    .colors(
                        if is_listening { [0.55, 0.36, 0.12, 1.0] } else { [0.25, 0.27, 0.32, 1.0] },
                        if is_listening { [0.65, 0.44, 0.16, 1.0] } else { [0.36, 0.39, 0.46, 1.0] },
                    ).for_action(action),
            );

            if modified {
                item.buttons.push(
                    GuiButton::quick(reset_rect, "RESET", 2.0 * s, reset_keybind_button)
                        .colors([0.45, 0.22, 0.22, 1.0], [0.60, 0.28, 0.28, 1.0])
                        .for_action(action),
                );
            }

            items.push(item);
        }

        children.push(GuiElement::scroll_area(
            list_rect,
            [0.10, 0.10, 0.12, 0.75],
            scroll_y,
            row_h,
            row_gap,
            items,
            s,
        ));

        if let Some(action) = tooltip_action {
            let tip_w = panel_w - 36.0 * s;
            let tip_h = 28.0 * s;
            let tip_x = panel_x + 18.0 * s;
            let tip_y = panel_y + panel_h - 84.0 * s;
            children.push(GuiElement::panel(
                Rect::new(tip_x, tip_y, tip_w, tip_h),
                [0.08, 0.09, 0.12, 0.98],
                vec![GuiElement::label(GuiLabel::new(
                    Rect::new(tip_x + 10.0, tip_y, tip_w - 20.0 * s, tip_h),
                    action.description().to_string(),
                    [0.95, 0.96, 0.98, 1.0],
                    1.5 * s,
                    false,
                ))],
            ));
        }

        let back_w = 180.0 * s;
        let back_h = 36.0 * s;
        children.push(GuiElement::Button(
            GuiButton::quick(
                Rect::new(panel_x + (panel_w - back_w) * 0.5, panel_y + panel_h - 46.0 * s, back_w, back_h),
                "BACK",
                2.0 * s,
                go_back_gui,
            ).colors([0.26, 0.26, 0.30, 1.0], [0.38, 0.38, 0.44, 1.0]),
        ));

        GuiElement::panel(
            Rect::new(0.0, 0.0, width, height),
            [0.0, 0.0, 0.0, 0.55],
            vec![GuiElement::panel(
                Rect::new(panel_x, panel_y, panel_w, panel_h),
                [0.14, 0.14, 0.16, 0.94],
                children,
        )],
        )
    }

    pub fn relayout_with_keybinds(
        &mut self, 
        width: f32, 
        height: f32, 
        current_fov: f32, 
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) {
        self.screen_size = [width, height];
        self.rebuild(current_fov, keybinds, info_hud, player, camera);
    }

    pub fn fov_value(&self) -> Option<f32> {
        fn find_fov(el: &GuiElement) -> Option<f32> {
            match el {
                GuiElement::Slider(s) if s.label == "FOV" => Some(s.value),
                GuiElement::Panel { children, .. } => children.iter().find_map(find_fov), 
                GuiElement::ScrollArea { items, children, .. } => { 
                    children.iter().find_map(find_fov).or_else(|| { 
                        items.iter().flat_map(|it| it.buttons.iter()).find_map(|_| None) 
                    }) 
                } 
                GuiElement::Button(_) | GuiElement::TextField(_) | GuiElement::Label(_) | GuiElement::Slider(_) => None,
            }
        }
        self.panels_to_render.iter().find_map(|(_, el)| find_fov(el))
    }

    pub fn on_cursor_moved(
        &mut self,
        x: f32,
        y: f32,
        now: Instant,
        current_fov: f32,
        keybinds: &Rc<RefCell<Keybinds>>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
        camera: &Rc<RefCell<Camera>>,
    ) -> Option<GuiAction> {
        self.cursor_pos = [x, y];
        self.update_hover(now, current_fov, keybinds, info_hud, player, camera);
        for (_, panel) in self.panels_to_render.iter_mut().rev() {
            if let Some(act) = Self::handle_move(panel, x) {
                return Some(act);
            }
        }
        None
    }

    fn handle_move(el: &mut GuiElement, x: f32) -> Option<GuiAction> {
        match el {
            GuiElement::Slider(s) if s.dragging => {
                let val = s.set_from_cursor_x(x);
                if s.label == "GUI SCALE" {
                    Some(GuiAction::SetGuiScale(val))
                } else {
                    Some(GuiAction::SetFov(val))
                }
                // Some(GuiAction::SetFov(val))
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
        screen_mode: Rc<RefCell<ScreenMode>>,
        camera: Rc<RefCell<Camera>>,
        keybinds: Rc<RefCell<Keybinds>>,
        info_hud: Rc<RefCell<InfoHudConfig>>,
        player: &Rc<RefCell<Player>>,
    ) -> (Option<GuiAction>, bool) {
        self.cursor_pos = [x, y];
        let mut clicked_button: Option<(GuiUpdateFn, Option<KeybindAction>, Option<InfoLineKind>)> = None;
        let mut slider_action = None;

        for (_, panel) in self.panels_to_render.iter_mut().rev() {
            if let Some(act) = Self::handle_press(panel, x, y, &mut clicked_button, &info_hud) {
                slider_action = Some(act);
            }
            if clicked_button.is_some() || slider_action.is_some() {
                break;
            }
        }
        
        let mut needs_renderer_cam = false;
        if let Some((update_fn, rebind_action, line_kind)) = clicked_button {
            let mut ctx = GuiContext {
                screen_mode,
                camera: Rc::clone(&camera),
                keybinds: Rc::clone(&keybinds),
                info_hud: Rc::clone(&info_hud),
                active_screens: &mut self.active_screens,
                listening_action: &mut self.listening_action,
                user_gui_scale: Rc::clone(&self.user_gui_scale),
                target_rebind_action: rebind_action,
                target_line_kind: line_kind,
                needs_renderer_camera_update: false,
                needs_rebuild: false,
            };
            update_fn(&mut ctx);
            needs_renderer_cam = ctx.needs_renderer_camera_update;
            if ctx.needs_rebuild {
                self.keybinds_scroll_y = 0.0;
                self.clear_hover();
                let fov = camera.borrow().fov_degrees;
                self.rebuild(fov, &keybinds, &info_hud, player, &camera);
            }
        }

        (slider_action, needs_renderer_cam)
    }

    fn handle_press(
        el: &mut GuiElement, 
        x: f32, 
        y: f32,
        clicked_button: &mut Option<(GuiUpdateFn, Option<KeybindAction>, Option<InfoLineKind>)>,
        info_hud: &Rc<RefCell<InfoHudConfig>>,
    ) -> Option<GuiAction> {
        match el {
            GuiElement::Button(btn) if btn.rect.contains(x, y) => {
                *clicked_button = Some((btn.update, btn.rebind_action, btn.line_kind));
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
                    if s.label == "GUI SCALE" {
                        return Some(GuiAction::SetGuiScale(val));
                    } else {
                        return Some(GuiAction::SetFov(val));
                    }
                    // return Some(GuiAction::SetFov(val));
                }
                None
            }
            GuiElement::TextField(tf) => {
                let was_focused = tf.focused;
                tf.focused = tf.rect.contains(x, y);
                if tf.focused {
                    tf.set_cursor_from_click(x);
                } else if was_focused {
                    tf.apply_edit(info_hud);
                }
                None
            }
            GuiElement::ScrollArea { rect, items, children, .. } => {
                if !rect.contains(x, y) {
                    for item in items.iter_mut() {
                        for tf in item.text_fields.iter_mut() {
                            if tf.focused {
                                tf.focused = false;
                                tf.apply_edit(info_hud);
                            }
                        }
                    }
                    return None;
                }
                for item in items.iter_mut().rev() {
                    for tf in item.text_fields.iter_mut().rev() {
                        let was_focused = tf.focused;
                        tf.focused = tf.rect.contains(x, y);
                        if tf.focused {
                            tf.set_cursor_from_click(x);
                        } else if was_focused {
                            tf.apply_edit(info_hud);
                        }
                    }
                    for btn in item.buttons.iter_mut().rev() {
                        if btn.rect.contains(x, y) {
                            *clicked_button = Some((btn.update, btn.rebind_action.or(item.action), btn.line_kind.or(item.line_kind)));
                            return None;
                        }
                    }
                }
                for c in children.iter_mut().rev() {
                    if let Some(act) = Self::handle_press(c, x, y, clicked_button, info_hud) {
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
                    if let Some(act) = Self::handle_press(c, x, y, clicked_button, info_hud) {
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
        for (_, panel) in &mut self.panels_to_render {
            Self::handle_release(panel);
        }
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
                GuiElement::ScrollArea { items, children, .. } => {
                    items.iter().flat_map(|it| it.text_fields.iter()).any(|tf| tf.focused) 
                        || children.iter().any(check) 
                } 
                GuiElement::Panel { children, .. } => children.iter().any(check), 
                _ => false,
            }
        }
        self.panels_to_render.iter().any(|(_, panel)| check(panel))
    }

    pub fn on_text_input(&mut self, ch: char, info_hud: &Rc<RefCell<InfoHudConfig>>) {
        fn push(el: &mut GuiElement, ch: char, info_hud: &Rc<RefCell<InfoHudConfig>>) {
            match el {
                GuiElement::TextField(tf) if tf.focused => {
                    tf.push_char(ch);
                    tf.apply_edit(info_hud);
                }
                GuiElement::ScrollArea { items, children, .. } => {
                    for item in items.iter_mut() {
                        for tf in item.text_fields.iter_mut() {
                            if tf.focused {
                                tf.push_char(ch);
                                tf.apply_edit(info_hud);
                            }
                        }
                    }
                    for c in children {
                        push(c, ch, info_hud);
                    }
                }
                GuiElement::Panel { children, .. } => {
                    for c in children {
                        push(c, ch, info_hud);
                    }
                }
                _ => {}
            }
        }
        for (_, panel) in &mut self.panels_to_render {
            push(panel, ch, info_hud);
        }
    }

    pub fn on_backspace(&mut self, info_hud: &Rc<RefCell<InfoHudConfig>>) {
        fn pop(el: &mut GuiElement, info_hud: &Rc<RefCell<InfoHudConfig>>) {
            match el {
                GuiElement::TextField(tf) if tf.focused => {
                    tf.pop_char();
                    tf.apply_edit(info_hud);
                }
                GuiElement::ScrollArea { items, children, .. } => {
                    for item in items.iter_mut() {
                        for tf in item.text_fields.iter_mut() {
                            if tf.focused {
                                tf.pop_char();
                                tf.apply_edit(info_hud);
                            }
                        }
                    }
                    for c in children {
                        pop(c, info_hud)
                    }
                }
                GuiElement::Panel { children, .. } => {
                    for c in children {
                        pop(c, info_hud);
                    }
                }
                _ => {}
            }
        }
        for (_, panel) in &mut self.panels_to_render {
            pop(panel, info_hud);
        }
    }

    pub fn on_text_nav_key(&mut self, code: winit::keyboard::KeyCode, ctrl_held: bool) {
        fn apply_nav(tf: &mut GuiTextField, code: winit::keyboard::KeyCode, ctrl_held: bool) {
            match code {
                winit::keyboard::KeyCode::ArrowUp => tf.move_cursor_home(),
                winit::keyboard::KeyCode::ArrowDown => tf.move_cursor_end(),
                winit::keyboard::KeyCode::ArrowLeft if ctrl_held => tf.move_cursor_word_left(),
                winit::keyboard::KeyCode::ArrowRight if ctrl_held => tf.move_cursor_word_right(),
                winit::keyboard::KeyCode::ArrowLeft => tf.move_cursor_left(),
                winit::keyboard::KeyCode::ArrowRight => tf.move_cursor_right(),
                _ => {}
            }
        }
        fn nav(el: &mut GuiElement, code: winit::keyboard::KeyCode, ctrl_held: bool) {
            match el {
                GuiElement::TextField(tf) if tf.focused => {
                    apply_nav(tf, code, ctrl_held);
                }
                GuiElement::ScrollArea { items, children, .. } => {
                    for item in items.iter_mut() {
                        for tf in item.text_fields.iter_mut() {
                            if tf.focused {
                                apply_nav(tf, code, ctrl_held)
                            }
                        }
                    }
                    for c in children {
                        nav(c, code, ctrl_held);
                    }
                }
                GuiElement::Panel { children, .. } => {
                    for c in children {
                        nav(c, code, ctrl_held);
                    }
                }
                _ => {}
            }
        }
        for (_, panel) in &mut self.panels_to_render {
            nav(panel, code, ctrl_held);
        }
    }

    fn gui_scale(&self) -> f32 {
        self.effective_scale()
    }
}