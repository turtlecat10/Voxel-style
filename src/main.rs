mod camera;
mod gui;
mod mesher;
mod player;
mod renderer;
mod voxel;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use camera::Camera;
use gui::{GuiAction, GuiState};
use mesher::ChunkMeshCache;
use player::{Player, TICK_DT};
use renderer::Renderer;
use voxel::{Block, Chunk};

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    chunk: Chunk,
    mesh_cache: ChunkMeshCache,
    gui: GuiState,
    player:Player,
    camera: Camera,
    pressed_keys: HashSet<KeyCode>,
    last_time: Instant,
    tick_accumulator: f32,
    paused: bool,
}

impl App {
    fn new() -> Self {
        let chunk = Chunk::new_terrain();
        let player = Player::new(chunk.find_spawn_pos());
        let mut camera = Camera::new(16.0 / 9.0);
        player.sync_camera(&mut camera);
        let gui = GuiState::build_pause_menu(1280.0, 720.0, camera.fov_degrees);

        Self {
            window: None,
            renderer: None,
            chunk,
            mesh_cache: ChunkMeshCache::new(),
            gui,
            player,
            camera,
            pressed_keys: HashSet::new(),
            last_time: Instant::now(),
            tick_accumulator: 0.0,
            paused: false,
        }
    }

    fn center_cursor(window: &Window) {
        let size = window.inner_size();
        let center = PhysicalPosition::new(size.width as f64 / 2.0, size.height as f64 / 2.0);
        let _ = window.set_cursor_position(center);
    }

    fn apply_cursor_state(window: &Window, paused: bool) {
        if paused {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
        } else {
            if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
                let _ = window.set_cursor_grab(CursorGrabMode::Confined);
            }
            window.set_cursor_visible(false);
            Self::center_cursor(window);
        }
    }

    fn set_paused(&mut self, paused: bool){
        self.paused = paused;
        self.last_time = Instant::now();
        self.tick_accumulator = 0.0;
        self.pressed_keys.clear();
        if let Some(window) = &self.window {
            let size = window.inner_size();
            if self.paused {
                self.gui.relayout(size.width.max(1) as f32, size.height.max(1) as f32);
            }
            Self::apply_cursor_state(window, self.paused);
            window.request_redraw();
        }
    }

    fn apply_gui_action(&mut self, action: GuiAction) {
        match action {
            GuiAction::Resume => self.set_paused(false),
            GuiAction::SetFov(fov) => {
                self.camera.set_fov_degrees(fov);
                if let Some(renderer) = &self.renderer {
                    renderer.update_camera(&self.camera);
                }
            }
        }
    }

    fn refresh_chunk_mesh_if_dirty(&mut self) {
        if self.chunk.needs_remesh {
            let (vertices, indices) = self.mesh_cache.update_and_build(&self.chunk);
            if let Some(renderer) = &mut self.renderer {
                renderer.update_mesh(&vertices, &indices);
            }
            self.chunk.clear_dirty_tracking();
        }
    }

    fn advance_ticks(&mut self) {
        let now = Instant::now();
        let frame_dt = (now - self.last_time).as_secs_f32().min(0.25);
        self.last_time = now;

        if self.paused {
            return;
        }

        self.tick_accumulator += frame_dt;
        let mut ran_tick = false;
        while self.tick_accumulator >= TICK_DT {
            self.player.tick(&self.pressed_keys, &self.chunk, TICK_DT);
            self.tick_accumulator -= TICK_DT;
            ran_tick = true;
        }

        if ran_tick {
            self.player.sync_camera(&mut self.camera);
            if let Some(renderer) = &self.renderer {
                renderer.update_camera(&self.camera);
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes().with_title("Rush Voxel Game");
            let window = Arc::new(event_loop.create_window(attrs).unwrap());
            let size = window.inner_size();
            self.camera.aspect = size.width.max(1) as f32 / size.height.max(1) as f32;

            // let chunk = Chunk::new_terrain();
            let (vertices, indices) = self.mesh_cache.update_and_build(&self.chunk);
            self.chunk.clear_dirty_tracking();
            let renderer = pollster::block_on(Renderer::new(
                window.clone(),
                &vertices,
                &indices,
                &self.camera,
            ));

            self.last_time = Instant::now();
            Self::apply_cursor_state(&window, self.paused);
            window.request_redraw();

            self.window = Some(window);
            self.renderer = Some(renderer);
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        if self.paused {
            return;
        }

        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            self.player.look(dx, dy, self.camera.sensitivity);
            self.player.sync_camera(&mut self.camera);
            if let Some(renderer) = &self.renderer {
                renderer.update_camera(&self.camera);
            }
            if let Some(window) = &self.window {
                Self::center_cursor(window);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                if !self.paused {
                    self.set_paused(true);
                }
            }
            WindowEvent::Resized(physical_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(physical_size.width, physical_size.height);
                    if physical_size.height > 0 {
                        self.camera.aspect = physical_size.width as f32 / physical_size.height as f32;
                        renderer.update_camera(&self.camera);
                    }
                }
                self.gui.relayout(physical_size.width.max(1) as f32, physical_size.height.max(1) as f32);
                if !self.paused && let Some(window) = &self.window {
                    Self::center_cursor(window);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.paused && let Some(action) = self.gui.on_cursor_moved(position.x as f32, position.y as f32) {
                    self.apply_gui_action(action);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                match state {
                    ElementState::Pressed => {
                        if self.paused {
                            let pos = self.gui.cursor_pos;
                            if let Some(action) = self.gui.on_mouse_press(pos[0], pos[1]) {
                                self.apply_gui_action(action);
                            }
                        } else if let Some((bx, by, bz)) = self.player.raycast_target_block(&self.chunk, 6.0) {
                            self.chunk.set_block(bx, by, bz, Block::air());
                            self.refresh_chunk_mesh_if_dirty();
                        }
                    }
                    ElementState::Released => {
                        if self.paused {
                            self.gui.on_mouse_release();
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput {
                event: 
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                if code == KeyCode::Escape && state == ElementState::Pressed {
                    self.set_paused(!self.paused);
                    return;
                }

                match state {
                    ElementState::Pressed => {
                        self.pressed_keys.insert(code);
                    }
                    ElementState::Released => {
                        self.pressed_keys.remove(&code);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                self.advance_ticks();
                if let (Some(renderer), Some(window)) = (&mut self.renderer, &self.window){
                    match renderer.render(self.paused, Some(&self.gui.root), self.gui.cursor_pos) {
                        Ok(_) => {}
                        Err(wgpu::SurfaceError::Lost) => {
                            let size = window.inner_size();
                            renderer.resize(size.width, size.height);
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(e) => eprintln!("Render Error: {:?}", e),
                    }
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    event_loop.run_app(&mut app).unwrap();
}
