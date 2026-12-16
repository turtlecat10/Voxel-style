use glam::Vec3;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

use crate::camera::Camera;
use crate::voxel::Chunk;

pub const PLAYER_WIDTH: f32 = 0.7;
pub const PLAYER_DEPTH: f32 = 0.7;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const PLAYER_EYE_HEIGHT: f32 = 1.62;

pub const TICKS_PER_SECOND: f32 = 25.0;
pub const TICK_DT: f32 = 1.0 / TICKS_PER_SECOND;

pub struct Player {
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub move_speed: f32,
    pub jump_velocity: f32,
    pub gravity: f32,
}

impl Player {
    pub fn new(spawn_pos: Vec3) -> Self {
        Self {
            position: spawn_pos,
            velocity: Vec3::ZERO,
            yaw: -135.0_f32.to_radians(),
            pitch: -20.0_f32.to_radians(),
            on_ground: false,
            move_speed: 5.5,
            jump_velocity: 7.5,
            gravity: 22.0,
        }
    }

    pub fn look(&mut self, dx: f64, dy: f64, sensitivity: f32) {
        self.yaw += (dx as f32) * sensitivity;
        self.pitch -= (dy as f32) * sensitivity;

        let max_pitch = 89.0_f32.to_radians();
        self.pitch = self.pitch.clamp(-max_pitch, max_pitch);
    }

    pub fn sync_camera(&self, camera: &mut Camera){
        camera.position = self.position + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
        camera.yaw = self.yaw;
        camera.pitch = self.pitch;
    }

    pub fn tick(&mut self, keys: &HashSet<KeyCode>, chunk: &Chunk, dt: f32) {
        let forward = Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();

        let mut wish_dir = Vec3::ZERO;
        if keys.contains(&KeyCode::KeyW) {
            wish_dir += forward;
        }
        if keys.contains(&KeyCode::KeyS) {
            wish_dir -= forward;
        }
        if keys.contains(&KeyCode::KeyD) {
            wish_dir += right;
        }
        if keys.contains(&KeyCode::KeyA) {
            wish_dir -= right;
        }
        if wish_dir.length_squared() > 0.0 {
            wish_dir = wish_dir.normalize();
        }

        self.velocity.x = wish_dir.x * self.move_speed;
        self.velocity.z = wish_dir.z * self.move_speed;

        if keys.contains(&KeyCode::Space) && self.on_ground {
            self.velocity.y = self.jump_velocity;
            self.on_ground = false;
        }

        self.velocity.y -= self.gravity * dt;

        self.move_x(self.velocity.x * dt, chunk);
        self.move_z(self.velocity.z * dt, chunk);
        self.move_y(self.velocity.y * dt, chunk);
    }

    fn half_w(&self) -> f32 {
        PLAYER_WIDTH * 0.5
    }

    fn half_d(&self) -> f32 {
        PLAYER_DEPTH * 0.5
    }

    fn overlaps_blocks(&self, pos: Vec3, chunk: &Chunk) -> bool {
        let min_x = (pos.x - self.half_w()).floor() as i32;
        let max_x = (pos.x + self.half_w() - 1e-4).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
        let min_z = (pos.z - self.half_d()).floor() as i32;
        let max_z = (pos.z + self.half_d() - 1e-4).floor() as i32;

        for x in min_x..=max_x {
            for y in min_y..=max_y {
                for z in min_z..=max_z {
                    if chunk.is_solid_at(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn move_x(&mut self, dx: f32, chunk: &Chunk) {
        if dx == 0.0 {
            return;
        }
        let mut next = self.position;
        next.x += dx;
        if !self.overlaps_blocks(next, chunk){
            self.position.x = next.x;
        } else {
            self.velocity.x = 0.0;
        }
    }

    fn move_z(&mut self, dz: f32, chunk: &Chunk) {
        if dz == 0.0 {
            return;
        }
        let mut next = self.position;
        next.z += dz;
        if !self.overlaps_blocks(next, chunk) {
            self.position.z = next.z;
        } else {
            self.velocity.z = 0.0;
        }
    }

    fn move_y(&mut self, dy: f32, chunk: &Chunk) {
        let mut next = self.position;
        next.y += dy;

        if !self.overlaps_blocks(next, chunk) {
            self.position.y = next.y;
            self.on_ground = false;
        } else {
            if dy < 0.0 {
                let block_top = next.y.floor() + 1.0;
                self.position.y = block_top;
                self.on_ground = true;
            }
            self.velocity.y = 0.0;
        }
    }
}