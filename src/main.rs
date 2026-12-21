mod camera;
mod gui;
mod keybinds;
mod mesher;
mod player;
mod renderer;
mod voxel;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use camera::Camera;
use gui::{GuiAction, GuiState};
use keybinds::Keybinds;
use mesher::ChunkMeshCache;
use player::{Player, TICK_DT};
use renderer::Renderer;
use voxel::{Block, World};

const MAX_NEW_CHUNKS_PER_FRAME: usize = 8;

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    mesh_caches: HashMap<(i32, i32), ChunkMeshCache>,
    gui: GuiState,
    keybinds: Keybinds,
    player: Player,  
    camera: Camera,
    pressed_keys: HashSet<KeyCode>,
    last_time: Instant,
    tick_accumulator: f32,
    paused: bool,
    has_pending_chunks: bool,
}

impl App {
    fn new() -> Self {
        let mut world = World::new();
        world.sync_around_pos(glam::Vec3::new(0.5, 10.0, 0.5), None);
        let spawn = world.find_spawn_pos();
        let (_, _, has_pending_chunks) = world.sync_around_pos(spawn, None);
        let player = Player::new(spawn);
        let mesh_caches = world.chunks.keys().map(|&k| (k, ChunkMeshCache::new())).collect();
        let mut camera = Camera::new(16.0 / 9.0);
        player.sync_camera(&mut camera);
        let gui = GuiState::build_pause_menu(1280.0, 720.0, camera.fov_degrees);

        Self {
            window: None,
            renderer: None,
            world,
            mesh_caches,
            gui,
            keybinds: Keybinds::default(),
            player,
            camera,
            pressed_keys: HashSet::new(),
            last_time: Instant::now(),
            tick_accumulator: 0.0,
            paused: false,
            has_pending_chunks,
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
                self.gui.open_pause_menu(self.camera.fov_degrees, &self.keybinds);
                self.gui.relayout_with_keybinds(
                    size.width.max(1) as f32,
                    size.height.max(1) as f32,
                    self.camera.fov_degrees,
                    &self.keybinds,
                );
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
            GuiAction::OpenKeybinds => {
                self.gui.open_keybinds_menu(self.camera.fov_degrees, &self.keybinds);
            }
            GuiAction::OpenPauseMenu => {
                self.gui.open_pause_menu(self.camera.fov_degrees, &self.keybinds);
            }
            GuiAction::StartRebind(kb_action) => {
                self.gui.set_listening_action(Some(kb_action), self.camera.fov_degrees, &self.keybinds);
            }
            GuiAction::ResetKeybind(kb_action) => {
                self.keybinds.reset_key(kb_action);
                if self.gui.listening_action() == Some(kb_action) {
                    self.gui.set_listening_action(None, self.camera.fov_degrees, &self.keybinds);
                } else {
                    self.gui.rebuild(self.camera.fov_degrees, &self.keybinds);
                }
            }
        }
    }

    fn sync_chunks_around_player(&mut self, max_generate: Option<usize>) {
        let (loaded, unloaded, has_more) = self.world.sync_around_pos(self.player.position, max_generate);
        self.has_pending_chunks = has_more;
        if loaded.is_empty() && unloaded.is_empty() {
            return;
        }

        for coord in unloaded {
            self.mesh_caches.remove(&coord);
            if let Some(renderer) = &mut self.renderer {
                renderer.remove_chunk_mesh(coord);
            }
        }

        for coord in loaded {
            self.mesh_caches.insert(coord, ChunkMeshCache::new());
            if let Some(chunk) = self.world.chunks.get_mut(&coord) {
                let origin = chunk.world_origin();
                let cache = self.mesh_caches.get_mut(&coord).unwrap();
                let (vertices, indices) = cache.update_and_build(chunk);
                chunk.clear_dirty_tracking();
                if let Some(renderer) = &mut self.renderer {
                    renderer.insert_or_update_chunk_mesh(
                        coord,
                        [origin.x, origin.y, origin.z],
                        &vertices,
                        &indices,
                    );
                }
            }
        }
    }

    fn refresh_chunk_mesh_if_dirty(&mut self) {
        for (&coord, chunk) in self.world.chunks.iter_mut() {
            if chunk.needs_remesh {
                let origin = chunk.world_origin();
                let cache = self.mesh_caches.entry(coord).or_insert_with(ChunkMeshCache::new);
                let (vertices, indices) = cache.update_and_build(chunk);
                if let Some(renderer) = &mut self.renderer {
                    renderer.insert_or_update_chunk_mesh(
                        coord,
                        [origin.x, origin.y, origin.z],
                        &vertices,
                        &indices,
                    );
                }
                chunk.clear_dirty_tracking();
            }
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
            self.keybinds.execute_tick(&self.pressed_keys, &mut self.player, &self.world, TICK_DT);
            self.tick_accumulator -= TICK_DT;
            ran_tick = true;
        }

        if ran_tick {
            self.sync_chunks_around_player(Some(MAX_NEW_CHUNKS_PER_FRAME));
            self.player.sync_camera(&mut self.camera);
            if let Some(renderer) = &self.renderer {
                renderer.update_camera(&self.camera);
            }
        } else if self.has_pending_chunks {
            self.sync_chunks_around_player(Some(MAX_NEW_CHUNKS_PER_FRAME));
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

            let mut chunks_data = Vec::with_capacity(self.world.chunks.len());
            for (&coord, chunk) in self.world.chunks.iter_mut() {
                let origin = chunk.world_origin();
                let cache = self.mesh_caches.entry(coord).or_insert_with(ChunkMeshCache::new);
                let (vertices, indices) = cache.update_and_build(chunk);
                chunk.clear_dirty_tracking();
                chunks_data.push((coord, [origin.x, origin.y, origin.z], vertices, indices));
            }
            let renderer = pollster::block_on(Renderer::new(
                window.clone(),
                &chunks_data,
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
            WindowEvent::MouseWheel { delta, .. } => {
                if self.paused {
                    let scroll_y = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 36.0,
                    };
                    self.gui.on_scroll(scroll_y, self.camera.fov_degrees, &self.keybinds);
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
                self.gui.relayout_with_keybinds(physical_size.width.max(1) as f32, physical_size.height.max(1) as f32, self.camera.fov_degrees, &self.keybinds,);
                if !self.paused && let Some(window) = &self.window {
                    Self::center_cursor(window);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.paused && let Some(action) = self.gui.on_cursor_moved(
                    position.x as f32,
                    position.y as f32,
                    Instant::now(),
                    self.camera.fov_degrees,
                    &self.keybinds,
                ) {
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
                        } else if let Some((bx, by, bz)) = self.player.raycast_target_block(&self.world, 6.0) {
                            self.world.set_block(bx, by, bz, Block::air());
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
                        logical_key,
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                if self.paused && self.gui.is_listening_for_key() {
                    if state == ElementState::Pressed {
                        if let Some(target_action) = self.gui.listening_action() {
                            if code != KeyCode::Escape {
                                self.keybinds.set_key(target_action, code);
                            }
                            self.gui.set_listening_action(None, self.camera.fov_degrees, &self.keybinds);
                        }
                    }
                    return;
                }
                if state == ElementState::Pressed {
                    let mut next_paused = self.paused;
                    let mut pause_setter = |p: bool| next_paused = p;
                    if self.keybinds.on_key_pressed(code, &mut self.paused, &mut pause_setter) {
                        self.set_paused(next_paused);
                        return;
                    }
                }

                if self.paused && self.gui.has_focused_text_field() && state == ElementState::Pressed {
                    if code == KeyCode::Backspace {
                        self.gui.on_backspace();
                    } else if let winit::keyboard::Key::Character(s) = logical_key {
                        for ch in s.chars() {
                            self.gui.on_text_input(ch);
                        }
                    }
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
                let target_block = self.player.raycast_target_block(&self.world, 6.0).map(|(x, y, z)| [x, y, z]);
                if let (Some(renderer), Some(window)) = (&mut self.renderer, &self.window){
                    match renderer.render(
                        self.paused,
                        &self.camera,
                        &self.world,
                        target_block,
                        Some(&self.gui.root),
                        self.gui.cursor_pos,
                    ) {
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
