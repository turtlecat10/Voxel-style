use glam::Vec3;
use std::collections::HashSet;
use winit::keyboard::KeyCode;

use crate::camera::Camera;
use crate::voxel::{Block, World};

pub const PLAYER_WIDTH: f32 = 0.7;
pub const PLAYER_DEPTH: f32 = 0.7;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const PLAYER_EYE_HEIGHT: f32 = 1.62;

pub const TICKS_PER_SECOND: f32 = 25.0;
pub const TICK_DT: f32 = 1.0 / TICKS_PER_SECOND;
const VOID_Y_THRESHOLD: f32 = -8.0;

pub struct Player {
    pub position: Vec3,
    pub spawn_pos: Vec3,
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
            spawn_pos,
            velocity: Vec3::ZERO,
            yaw: -135.0_f32.to_radians(),
            pitch: -20.0_f32.to_radians(),
            on_ground: false,
            move_speed: 5.5,
            jump_velocity: 7.5,
            gravity: 22.0,
        }
    }

    pub fn respawn_if_out_of_bounds(&mut self) -> bool {
        if self.position.y < VOID_Y_THRESHOLD {
            self.position = self.spawn_pos;
            self.velocity = Vec3::ZERO;
            self.on_ground = false;
            return true;
        }
        false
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

    pub fn look_dir(&self) -> Vec3 {
        Vec3::new(
            self.yaw.cos() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.sin() * self.pitch.cos(),
        ).normalize()
    }

    pub fn raycast_target_block(&self, world: &World, max_distance: f32) -> Option<(i32, i32, i32)> {
        let origin = self.position + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
        let dir = self.look_dir();

        let mut x = origin.x.floor() as i32;
        let mut y = origin.y.floor() as i32;
        let mut z = origin.z.floor() as i32;

        let step_x = if dir.x > 0.0 { 1 } else if dir.x < 0.0 { -1 } else { 0 };
        let step_y = if dir.y > 0.0 { 1 } else if dir.y < 0.0 { -1 } else { 0 };
        let step_z = if dir.z > 0.0 { 1 } else if dir.z < 0.0 { -1 } else { 0 };

        let t_delta_x = if step_x != 0 { (1.0 / dir.x).abs() } else { f32::INFINITY };
        let t_delta_y = if step_y != 0 { (1.0 / dir.y).abs() } else { f32::INFINITY };
        let t_delta_z = if step_z != 0 { (1.0 / dir.z).abs() } else { f32::INFINITY };

        let mut t_max_x = if step_x > 0 {
            ((x + 1) as f32 - origin.x) / dir.x
        } else if step_x < 0 {
            (x as f32 - origin.x) / dir.x
        } else {
            f32::INFINITY
        };

        let mut t_max_y = if step_y > 0 {
            ((y + 1) as f32 - origin.y) / dir.y
        } else if step_y < 0 {
            (y as f32 - origin.y) / dir.y
        } else {
            f32::INFINITY
        };

        let mut t_max_z = if step_z > 0 {
            ((z + 1) as f32 - origin.z) / dir.z
        } else if step_z < 0 {
            (z as f32 - origin.z) / dir.z
        } else {
            f32::INFINITY
        };

        let mut dist = 0.0;
        loop {
            if let Some(block) = world.get_block(x, y, z) && block != Block::air() && block.is_solid() {
                return Some((x, y, z));
            }

            if t_max_x < t_max_y {
                if t_max_x < t_max_z {
                    dist = t_max_x;
                    if dist > max_distance {
                        break;
                    }
                    x += step_x;
                    t_max_x += t_delta_x;
                } else {
                    dist = t_max_z;
                    if dist > max_distance {
                        break;
                    }
                    z += step_z;
                    t_max_z += t_delta_z;
                }
            } else if t_max_y < t_max_z {
                dist = t_max_y;
                if dist > max_distance {
                    break;
                }
                y += step_y;
                t_max_y += t_delta_y;
            } else {
                dist = t_max_z;
                if dist > max_distance {
                    break;
                }
                z += step_z;
                t_max_z += t_delta_z;
            }
        }

        None
    }

    pub fn tick(&mut self, keys: &HashSet<KeyCode>, world: &World, dt: f32) {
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

        self.move_x(self.velocity.x * dt, world);
        self.move_z(self.velocity.z * dt, world);
        self.move_y(self.velocity.y * dt, world);
    }

    fn half_w(&self) -> f32 {
        PLAYER_WIDTH * 0.5
    }

    fn half_d(&self) -> f32 {
        PLAYER_DEPTH * 0.5
    }

    fn overlaps_blocks(&self, pos: Vec3, world: &World) -> bool {
        let min_x = (pos.x - self.half_w()).floor() as i32;
        let max_x = (pos.x + self.half_w() - 1e-4).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
        let min_z = (pos.z - self.half_d()).floor() as i32;
        let max_z = (pos.z + self.half_d() - 1e-4).floor() as i32;

        for x in min_x..=max_x {
            for y in min_y..=max_y {
                for z in min_z..=max_z {
                    if world.is_solid_at(x, y, z) {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn move_x(&mut self, dx: f32, world: &World) {
        if dx == 0.0 {
            return;
        }
        let mut next = self.position;
        next.x += dx;
        if !self.overlaps_blocks(next, world){
            self.position.x = next.x;
        } else if dx > 0.0 {
            let min_y = self.position.y.floor() as i32;
            let max_y = (self.position.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
            let min_z = (self.position.z - self.half_d()).floor() as i32;
            let max_z = (self.position.z + self.half_w() - 1e-4).floor() as i32;
            let start_x = (self.position.x + self.half_w() - 1e-4).floor() as i32;
            let end_x = (next.x + self.half_w() - 1e-4).floor() as i32;
            'hit_pos_x: for bx in start_x ..= end_x {
                for y in min_y..=max_y {
                    for z in min_z..=max_z {
                        if world.is_solid_at(bx, y, z) {
                            self.position.x = bx as f32 - self.half_w() - 1e-4;
                            break 'hit_pos_x;
                        }
                    }
                }
            }
            self.velocity.x = 0.0;
        } else {
            let min_y = self.position.y.floor() as i32;
            let max_y = (self.position.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
            let min_z = (self.position.z - self.half_d()).floor() as i32;
            let max_z = (self.position.z + self.half_d() - 1e-4).floor() as i32;
            let start_x = (self.position.x - self.half_w()).floor() as i32;
            let end_x = (next.x - self.half_w()).floor() as i32;
            'hit_neg_x: for bx in (end_x..=start_x).rev() {
                for y in min_y..=max_y {
                    for z in min_z..=max_z {
                        if world.is_solid_at(bx, y, z) {
                            self.position.x = (bx + 1) as f32 + self.half_w();
                            break 'hit_neg_x;
                        }
                    }
                }
            }
            self.velocity.x = 0.0;
        }
    }

    fn move_z(&mut self, dz: f32, world: &World) {
        if dz == 0.0 {
            return;
        }
        let mut next = self.position;
        next.z += dz;
        if !self.overlaps_blocks(next, world) {
            self.position.z = next.z;
        } else if dz > 0.0 {
            let min_x = (self.position.x - self.half_w()).floor() as i32;
            let max_x = (self.position.x + self.half_w() - 1e-4).floor() as i32;
            let min_y = self.position.y.floor() as i32;
            let max_y = (self.position.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
            let start_z = (self.position.y + self.half_d() - 1e-4).floor() as i32;
            let end_z = (next.z + self.half_d() - 1e-4).floor() as i32;
            'hit_pos_z: for bz in start_z..=end_z {
                for x in min_x..=max_x {
                    for y in min_y..=max_y {
                        if world.is_solid_at(x, y, bz) {
                            self.position.z = bz as f32 - self.half_d() - 1e-4;
                            break 'hit_pos_z;
                        }
                    }
                }
            }
            self.velocity.z = 0.0;
        } else {
            let min_x = (self.position.x - self.half_w()).floor() as i32;
            let max_x = (self.position.x + self.half_w() - 1e-4).floor() as i32;
            let min_y = self.position.y.floor() as i32;
            let max_y = (self.position.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
            let start_z = (self.position.z - self.half_d()).floor() as i32;
            let end_z = (next.z - self.half_d()).floor() as i32;
            'hit_neg_z: for bz in (end_z..=start_z).rev() {
                for x in min_x..=max_x {
                    for y in min_y..=max_y {
                        if world.is_solid_at(x, y, bz) {
                            self.position.z = (bz + 1) as f32 + self.half_d();
                            break 'hit_neg_z;
                        }
                    }
                }
            }
            self.velocity.z = 0.0;
        }
    }

    fn move_y(&mut self, dy: f32, world: &World) {
        let mut next = self.position;
        next.y += dy;

        if !self.overlaps_blocks(next, world) {
            self.position.y = next.y;
            self.on_ground = false;
        } else {
            if dy < 0.0 {
                let min_x = (self.position.x - self.half_w()).floor() as i32;
                let max_x = (self.position.x + self.half_w() - 1e-4).floor() as i32;
                let min_z = (self.position.z - self.half_d()).floor() as i32;
                let max_z = (self.position.z + self.half_d() - 1e-4).floor() as i32;
                let start_y = self.position.y.floor() as i32;
                let end_y = next.y.floor() as i32;
                'hit_neg_y: for by in (end_y..=start_y).rev() {
                    for x in min_x..=max_x {
                        for z in min_z..=max_z {
                            if world.is_solid_at(x, by, z) {
                                self.position.y = (by + 1) as f32;
                                self.on_ground = true;
                                break 'hit_neg_y;
                            }
                        }
                    }
                }
            } else if dy > 0.0 {
                let min_x = (self.position.x - self.half_w()).floor() as i32;
                let max_x = (self.position.x + self.half_w() - 1e-4).floor() as i32;
                let min_z = (self.position.z - self.half_d()).floor() as i32;
                let max_z = (self.position.z + self.half_d() - 1e-4).floor() as i32;
                let start_y = (self.position.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
                let end_y = (next.y + PLAYER_HEIGHT - 1e-4).floor() as i32;
                'hit_pos_y: for by in start_y..=end_y {
                    for x in min_x..=max_x {
                        for z in min_z..=max_z {
                            if world.is_solid_at(x, by, z) {
                                self.position.y = by as f32 - PLAYER_HEIGHT - 1e-4;
                                break 'hit_pos_y;
                            }
                        }
                    }
                }
            }
            self.velocity.y = 0.0;
        }
    }

    pub fn try_jump (&mut self) {
        if self.on_ground {
            self.velocity.y = self.jump_velocity;
            self.on_ground = false;
        }
    }

    pub fn step_with_move_input(&mut self, wish_dir: Vec3, world: &World, dt: f32) {
        let dir = if wish_dir.length_squared() > 0.0 {
            wish_dir.normalize()
        } else {
            Vec3::ZERO
        };

        self.velocity.x = dir.x * self.move_speed;
        self.velocity.z = dir.z * self.move_speed;
        self.velocity.y -= self.gravity*dt;

        self.move_x(self.velocity.x * dt, world);
        self.move_z(self.velocity.z * dt, world);
        self.move_y(self.velocity.y * dt, world);
        self.respawn_if_out_of_bounds();
    }
}