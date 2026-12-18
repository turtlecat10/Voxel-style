use glam::{Mat4, Vec3};
// use winit::keyboard::KeyCode;

pub struct Camera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub aspect: f32,
    pub sensitivity: f32,
    pub fov_degrees: f32,
}

impl Camera {
    pub fn new(aspect: f32) -> Self {
        Self {
            position: Vec3::new(24.0, 20.0, 24.0),
            yaw: -135.0_f32.to_radians(),
            pitch: -30.0_f32.to_radians(),
            aspect,
            sensitivity: 0.0025,
            fov_degrees: 70.0,
        }
    }

    pub fn set_fov_degrees(&mut self, fov: f32) {
        self.fov_degrees = fov.clamp(40.0, 110.0);
    }

    pub fn build_view_projection_matrix(&self) -> Mat4 {
        let forward = Vec3::new(
            self.yaw.cos() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.sin() * self.pitch.cos(),
        ).normalize();

        let view = Mat4::look_to_rh(self.position, forward, Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_degrees.to_radians(), self.aspect, 0.1, 400.0);
        proj * view
    }

    // pub fn process_mouse(&mut self, dx: f64, dy: f64) {
    //     self.yaw += (dx as f32) * self.sensitivity;
    //     self.pitch -= (dy as f32) * self.sensitivity;

    //     let max_pitch = 89.0_f32.to_radians();
    //     self.pitch = self.pitch.clamp(-max_pitch, max_pitch);
    // }

    // pub fn process_key(&mut self, key: KeyCode, dt: f32) {
    //     let speed = 15.0 * dt;
    //     let forward = Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()).normalize();
    //     let right = forward.cross(Vec3::Y).normalize();

    //     match key {
    //         KeyCode::KeyW => self.position += forward * speed,
    //         KeyCode::KeyS => self.position -= forward * speed,
    //         KeyCode::KeyA => self.position -= right * speed,
    //         KeyCode::KeyD => self.position += right * speed,
    //         KeyCode::Space => self.position.y += speed,
    //         KeyCode::ShiftLeft => self.position.y -= speed,
    //         _ => {}
    //     }
    // }
}