use glam::Vec3;

use crate::player::Player;
use crate::voxel::{BlockKind, World, CHUNK_SIZE};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum InfoLineKind {
    PlayerPos,
    ChunkPos,
    Speed,
    ViewAngle,
    BlockViewed,
}

impl InfoLineKind {
    pub const ALL: [Self; 5] = [
        Self::PlayerPos,
        Self::ChunkPos,
        Self::Speed,
        Self::ViewAngle,
        Self::BlockViewed,
    ];

    pub const fn default_label(self) -> &'static str {
        match self {
            Self::PlayerPos => "POS",
            Self::ChunkPos => "CHUNK",
            Self::Speed => "SPD",
            Self::ViewAngle => "ANGLE",
            Self::BlockViewed => "TARGET",
        }
    }

    pub const fn default_line_index(self) -> usize {
        match self {
            Self::PlayerPos => 0,
            Self::ChunkPos => 1,
            Self::Speed => 2,
            Self::ViewAngle => 3,
            Self::BlockViewed => 4,
        }
    }

    pub const fn default_format(self) -> &'static str {
        match self {
            Self::PlayerPos => ".2f, .2f, .2f",
            Self::ChunkPos => ".0f, .0f, .0f",
            Self::Speed => ".2f, .2f, .2f, .2f",
            Self::ViewAngle => ".1f, .1f",
            Self::BlockViewed => ".0f, .0f, .0f",
        }
    }

    pub const fn default_side(self) -> HudSide {
        HudSide::Left
    }

    pub const fn default_color(self) -> [f32; 4] {
        match self {
            Self::PlayerPos => [0.45, 0.95, 0.55, 1.0],
            Self::ChunkPos => [0.55, 0.85, 1.0, 1.0],
            Self::Speed => [1.0, 0.85, 0.35, 1.0],
            Self::ViewAngle => [0.95, 0.65, 1.0, 1.0],
            Self::BlockViewed => [1.0, 0.60, 0.45, 1.0],
        }
    }
}

pub fn is_valid_line_index(text: &str) -> Option<usize> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<usize>().ok().filter(|&v| v <= 32)
}

pub fn is_valid_format_spec(fmt_spec: &str) -> bool {
    let trimmed = fmt_spec.trim();
    if trimmed.is_empty() {
        return false;
    }
    let parts: Vec<&str> = trimmed.split(',').collect();
    for p in parts {
        let tok = p.trim();
        if tok.is_empty() {
            return false;
        }
        let num_part = tok.strip_prefix('.').unwrap_or(tok).trim_end_matches(['f', 'F']);
        if num_part.is_empty() || num_part.parse::<usize>().is_err() {
            return false;
        }
    }
    true
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum HudSide {
    Left,
    Right,
}

impl HudSide {
    pub const fn toggled(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InfoLineConfig {
    pub kind: InfoLineKind,
    pub label: String,
    pub enabled: bool,
    pub line_index: usize,
    pub format: String,
    pub side: HudSide,
    pub color: [f32; 4],
}

impl InfoLineConfig {
    pub fn from_kind(kind: InfoLineKind) -> Self {
        Self {
            kind,
            label: kind.default_label().to_string(),
            enabled: true,
            line_index: kind.default_line_index(),
            format: kind.default_format().to_string(),
            side: kind.default_side(),
            color: kind.default_color(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct InfoHudConfig {
    pub hud_visible: bool,
    pub lines: [InfoLineConfig; InfoLineKind::ALL.len()],
    pub last_pos: Vec3,
    pub speed_xyz: Vec3,
    pub speed_abs: f32,
}

impl Default for InfoHudConfig {
    fn default() -> Self {
        Self::new()
    }
}

impl InfoHudConfig {
    pub fn new() -> Self {
        Self {
            hud_visible: true,
            lines: InfoLineKind::ALL.map(InfoLineConfig::from_kind),
            last_pos: Vec3::ZERO,
            speed_xyz: Vec3::ZERO,
            speed_abs: 0.0,
        }
    }

    pub fn line_mut(&mut self, kind: InfoLineKind) -> &mut InfoLineConfig {
        self.lines.iter_mut().find(|l| l.kind == kind).unwrap()
    }

    pub fn line(&self, kind: InfoLineKind) -> &InfoLineConfig {
        self.lines.iter().find(|l| l.kind == kind).unwrap()
    }

    pub fn record_player_step(&mut self, current_pos: Vec3, dt: f32) {
        if dt > 1e-6 {
            self.speed_xyz = (current_pos - self.last_pos) / dt;
            self.speed_abs = self.speed_xyz.length();
        }
        self.last_pos = current_pos;
    }

    pub fn reset_speed_baseline(&mut self, current_pos: Vec3) {
        self.last_pos = current_pos;
        self.speed_xyz = Vec3::ZERO;
        self.speed_abs = 0.0;
    }

    pub fn formatted_lines(&self, player: &Player, world: &World) -> Vec<(InfoLineConfig, String)> {
        if !self.hud_visible {
            return Vec::new();
        }

        let mut entries: Vec<(InfoLineConfig, String)> = Vec::new();
        for cfg in &self.lines {
            if !cfg.enabled {
                continue;
            }
            let fmt_to_use = if is_valid_format_spec(&cfg.format) {
                cfg.format.as_str()
            } else {
                cfg.kind.default_format()
            };
            let idx_to_use = if cfg.line_index <= 32 {
                cfg.line_index
            } else {
                cfg.kind.default_line_index()
            };
            let body = match cfg.kind {
                InfoLineKind::PlayerPos => format_floats(
                    fmt_to_use,
                    &[player.position.x, player.position.y, player.position.z],
                ),
                InfoLineKind::ChunkPos => {
                    let wx = player.position.x.floor() as i32;
                    let wy = player.position.y.floor() as i32;
                    let wz = player.position.z.floor() as i32;
                    let cx = wx.div_euclid(CHUNK_SIZE as i32) as f32;
                    let cy = wy.div_euclid(CHUNK_SIZE as i32) as f32;
                    let cz = wz.div_euclid(CHUNK_SIZE as i32) as f32;
                    format_floats(fmt_to_use, &[cx, cy, cz])
                }
                InfoLineKind::Speed => format_floats(
                    fmt_to_use,
                    &[
                        self.speed_xyz.x,
                        self.speed_xyz.y,
                        self.speed_xyz.z,
                        self.speed_abs,
                    ],
                ),
                InfoLineKind::ViewAngle => format_floats(
                    fmt_to_use,
                    &[player.yaw.to_degrees(), player.pitch.to_degrees()],
                ),
                InfoLineKind::BlockViewed => match player.raycast_target_block(world, 6.0) {
                    Some((bx, by, bz)) => {
                        let kind_name = world.get_block(bx, by, bz).map(|b| b.kind.display_name()).filter(|s| !s.is_empty()).unwrap_or("BLOCK");
                        let coords = format_floats(fmt_to_use, &[bx as f32, by as f32, bz as f32]);
                        format!("{kind_name} ({coords})")
                    }
                    None => "NONE".to_string(),
                },
            };

            let prefix = if cfg.label.trim().is_empty() {
                String::new()
            } else {
                format!("{}: ", cfg.label.trim())
            };
            let mut line_cfg = cfg.clone();
            line_cfg.line_index = idx_to_use;
            entries.push((cfg.clone(), format!("{prefix}{body}")));
        }

        entries.sort_by_key(|(cfg, _)| cfg.line_index);
        entries
    }

    pub fn toggle_hud_visible(&mut self) {
        self.hud_visible = !self.hud_visible;
    }
}

pub fn format_floats(fmt_spec: &str, values: &[f32]) -> String {
    let tokens: Vec<&str> = fmt_spec
        .split(',').map(str::trim)
        .filter(|s| !s.is_empty()).collect();

    let formatted: Vec<String> = values.iter().enumerate()
        .map(|(i, &val)| {
            let raw_tok = tokens.get(i)
                .copied().or_else(|| tokens.last().copied())
                .unwrap_or(".2f");
            format_single_float(raw_tok, val)
        }).collect();

    formatted.join(" / ")
}

fn format_single_float(tok: &str, val: f32) -> String {
    let trimmed = tok.trim();
    let num_part = trimmed.strip_prefix('.').unwrap_or(trimmed).trim_end_matches(['f', 'F']);
    if let Ok(decimals) = num_part.parse::<usize>() {
        let clamped = decimals.min(8);
        format!("{val:.*}", clamped)
    } else {
        format!("{val:.2}")
    }
}