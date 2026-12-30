mod camera;
mod gui;
mod keybinds;
mod mesher;
mod player;
mod renderer;
mod voxel;
mod info_hud;
mod inventory;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use camera::Camera;
use gui::{inventory_grid_rects, GuiAction, GuiState, ScreenMode};
use info_hud::InfoHudConfig;
use inventory::Inventory;
use keybinds::Keybinds;
use mesher::{ChunkMeshBuckets, ChunkMeshCache, ChunkNeighbors};
use player::{Player, TICK_DT};
use renderer::Renderer;
use voxel::{Block, World, BlockKind};

const MAX_NEW_CHUNKS_PER_FRAME: usize = 8;

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    world: World,
    mesh_caches: HashMap<(i32, i32), ChunkMeshCache>,
    gui: GuiState,
    keybinds: Rc<RefCell<Keybinds>>,
    info_hud: Rc<RefCell<InfoHudConfig>>,
    inventory: Rc<RefCell<Inventory>>,
    player: Rc<RefCell<Player>>,  
    camera: Rc<RefCell<Camera>>,
    pressed_keys: HashSet<KeyCode>,
    last_time: Instant,
    tick_accumulator: f32,
    screen_mode: Rc<RefCell<ScreenMode>>,
    has_pending_chunks: bool,
}

impl App {
    fn new() -> Self {
        let mut world = World::new();
        world.sync_around_pos(glam::Vec3::new(0.5, 10.0, 0.5), None);
        let spawn = world.find_spawn_pos();
        let (_, _, has_pending_chunks) = world.sync_around_pos(spawn, None);
        let player = Rc::new(RefCell::new(Player::new(spawn)));
        let mut info_hud_inner = {
            let mut h = InfoHudConfig::new();
            h.reset_speed_baseline(spawn);
            h
        };
        let info_hud = Rc::new(RefCell::new(info_hud_inner));
        let mesh_caches = world.chunks.keys().map(|&k| (k, ChunkMeshCache::new())).collect();
        let camera_inner = {
            let mut c = Camera::new(16.0 / 9.0);
            player.borrow().sync_camera(&mut c);
            c
        };
        let mut camera = Rc::new(RefCell::new(camera_inner));
        let fov = camera.borrow().fov_degrees;
        let gui = GuiState::build_pause_menu(1280.0, 720.0, fov, &info_hud);


        Self {
            window: None,
            renderer: None,
            world,
            mesh_caches,
            gui,
            keybinds: Rc::new(RefCell::new(Keybinds::default())),
            info_hud,
            inventory: Rc::new(RefCell::new(Inventory::new())),
            player,
            camera,
            pressed_keys: HashSet::new(),
            last_time: Instant::now(),
            tick_accumulator: 0.0,
            screen_mode: Rc::new(RefCell::new(ScreenMode::Playing)),
            has_pending_chunks,
        }
    }

    fn center_cursor(window: &Window) {
        let size = window.inner_size();
        let center = PhysicalPosition::new(size.width as f64 / 2.0, size.height as f64 / 2.0);
        let _ = window.set_cursor_position(center);
    }

    fn apply_cursor_state(window: &Window, mode: ScreenMode) {
        if mode != ScreenMode::Playing {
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

    fn set_screen_mode(&mut self, mode: ScreenMode){
        *self.screen_mode.borrow_mut() = mode;
        self.last_time = Instant::now();
        self.tick_accumulator = 0.0;
        self.pressed_keys.clear();
        let pos = self.player.borrow().position;
        self.info_hud.borrow_mut().reset_speed_baseline(pos);
        if let Some(window) = &self.window {
            let size = window.inner_size();
            let w = size.width.max(1) as f32;
            let h = size.height.max(1) as f32;
            self.camera.borrow_mut().aspect = w / h;
            let fov = self.camera.borrow().fov_degrees;
            if mode == ScreenMode::Paused {
                self.gui.open_pause_menu(fov, &self.keybinds, &self.info_hud, &self.player, &self.camera);
                self.gui.relayout_with_keybinds(w, h, fov, &self.keybinds, &self.info_hud, &self.player, &self.camera);
            } else {
                self.gui.active_screens.clear();
                self.gui.panels_to_render.clear();
            }
            Self::apply_cursor_state(window, mode);
            window.request_redraw();
        }
    }

    fn toggle_inventory(&mut self) {
        let current = *self.screen_mode.borrow();
        match current {
            ScreenMode::Playing => self.set_screen_mode(ScreenMode::Inventory),
            ScreenMode::Inventory => self.set_screen_mode(ScreenMode::Playing),
            ScreenMode::Paused => {}
        }
    }

    fn toggle_info_hud(&mut self) {
        self.info_hud.borrow_mut().toggle_hud_visible();
        if *self.screen_mode.borrow() == ScreenMode::Paused {
            let fov = self.camera.borrow().fov_degrees;
            self.gui.rebuild(fov, &self.keybinds, &self.info_hud, &self.player, &self.camera);
        }
    }

    fn handle_escape_pressed(&mut self) {
        let current = *self.screen_mode.borrow();
        match current {
            ScreenMode::Playing => self.set_screen_mode(ScreenMode::Paused),
            ScreenMode::Inventory => self.set_screen_mode(ScreenMode::Playing),
            ScreenMode::Paused => {
                // let mut mode = self.screen_mode;
                self.gui.step_back_one_layer(
                    Rc::clone(&self.screen_mode),
                    Rc::clone(&self.camera),
                    Rc::clone(&self.keybinds),
                    Rc::clone(&self.info_hud),
                    &self.player,
                );
                let after = *self.screen_mode.borrow();
                if after != ScreenMode::Paused {
                    self.set_screen_mode(after);
                }
            }
        }
    }

    fn apply_gui_action(&mut self, action: GuiAction) {
        match action {
            GuiAction::SetFov(fov) => {
                self.camera.borrow_mut().set_fov_degrees(fov);
                if let Some(renderer) = &self.renderer {
                    renderer.update_camera(&self.camera.borrow());
                }
            }
            GuiAction::SetGuiScale(scale) => {
                *self.gui.user_gui_scale.borrow_mut() = scale;
                let fov = self.camera.borrow().fov_degrees;
                self.gui.rebuild(fov, &self.keybinds, &self.info_hud, &self.player, &self.camera)
            }
        }
    }

    fn sync_chunks_around_player(&mut self, max_generate: Option<usize>) {
        let pos = self.player.borrow().position;
        let (loaded, unloaded, has_more) = self.world.sync_around_pos(pos, max_generate);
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

        let world_ptr = &self.world as *const World;
        for coord in loaded {
            self.mesh_caches.insert(coord, ChunkMeshCache::new());
            let neighbors = ChunkNeighbors {
                pos_x: unsafe { &*world_ptr }.chunks.get(&(coord.0 + 1, coord.1)),
                neg_x: unsafe { &*world_ptr }.chunks.get(&(coord.0 - 1, coord.1)),
                pos_z: unsafe { &*world_ptr }.chunks.get(&(coord.0, coord.1 + 1)),
                neg_z: unsafe { &*world_ptr }.chunks.get(&(coord.0, coord.1 - 1)),
            };
            if let Some(chunk) = self.world.chunks.get_mut(&coord) {
                let origin = chunk.world_origin();
                let cache = self.mesh_caches.get_mut(&coord).unwrap();
                let buckets = cache.update_and_build(chunk, neighbors);
                chunk.clear_dirty_tracking();
                if let Some(renderer) = &mut self.renderer {
                    renderer.insert_or_update_chunk_mesh(
                        coord,
                        [origin.x, origin.y, origin.z],
                        &buckets,
                    );
                }
            }
        }
    }

    fn refresh_chunk_mesh_if_dirty(&mut self) {
        let dirty_coords: Vec<(i32, i32)> = self.world.chunks.iter().filter_map(|(&coord, chunk)| chunk.needs_remesh.then_some(coord)).collect();
        let world_ptr = &self.world as *const World;
        for coord in dirty_coords {
            let neighbors = ChunkNeighbors {
                pos_x: unsafe { &*world_ptr }.chunks.get(&(coord.0 + 1, coord.1)),
                neg_x: unsafe { &*world_ptr }.chunks.get(&(coord.0 - 1, coord.1)),
                pos_z: unsafe { &*world_ptr }.chunks.get(&(coord.0, coord.1 + 1)),
                neg_z: unsafe { &*world_ptr }.chunks.get(&(coord.0, coord.1 - 1)),
            };
            if let Some(chunk) = self.world.chunks.get_mut(&coord) {
                let origin = chunk.world_origin();
                let cache = self.mesh_caches.entry(coord).or_insert_with(ChunkMeshCache::new);
                let buckets = cache.update_and_build(chunk, neighbors);
                if let Some(renderer) = &mut self.renderer {
                    renderer.insert_or_update_chunk_mesh(
                        coord,
                        [origin.x, origin.y, origin.z],
                        &buckets,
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

        if *self.screen_mode.borrow() != ScreenMode::Playing {
            return;
        }

        self.tick_accumulator += frame_dt;
        let mut ran_tick = false;
        while self.tick_accumulator >= TICK_DT {
            let prev_pos = self.player.borrow().position;
            self.keybinds.borrow().execute_tick(&self.pressed_keys, &mut self.player.borrow_mut(), &self.world, TICK_DT);
            let new_pos = self.player.borrow().position;
            self.world.tick_item_entities(new_pos, TICK_DT, &mut self.inventory.borrow_mut());
            if new_pos.distance_squared(prev_pos) > 100.0 {
                self.info_hud.borrow_mut().reset_speed_baseline(new_pos);
            } else {
                self.info_hud.borrow_mut().record_player_step(new_pos, TICK_DT);
            }
            self.tick_accumulator -= TICK_DT;
            ran_tick = true;
        }

        if ran_tick {
            self.sync_chunks_around_player(Some(MAX_NEW_CHUNKS_PER_FRAME));
            self.player.borrow().sync_camera(&mut self.camera.borrow_mut());
            if let Some(renderer) = &self.renderer {
                renderer.update_camera(&self.camera.borrow());
            }
        } else if self.has_pending_chunks {
            self.sync_chunks_around_player(Some(MAX_NEW_CHUNKS_PER_FRAME));
        }
    }

    fn drop_held_item(&mut self, count: u16) {
        if count == 0 {
            return;
        }
        let (forward, drop_pos) = {
            let p = self.player.borrow();
            let fwd = p.look_dir();
            let pos = p.position + glam::Vec3::new(0.0, 1.2, 0.0) + fwd * 0.65;
            (fwd, pos)
        };
        let mut inv = self.inventory.borrow_mut();
        if count == u16::MAX {
            if let Some(stack) = inv.take_cursor_stack() {
                self.world.spawn_thrown_item_entity(stack.kind, stack.count, drop_pos, forward);
            }
        } else {
            for _ in 0..count {
                if let Some(one) = inv.take_one_from_cursor() {
                    self.world.spawn_thrown_item_entity(one.kind, one.count, drop_pos, forward);
                }
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes().with_title("Rust Voxel Game");
            let window = Arc::new(event_loop.create_window(attrs).unwrap());
            let size = window.inner_size();
            self.camera.borrow_mut().aspect = size.width.max(1) as f32 / size.height.max(1) as f32;

            let coords: Vec<(i32, i32)> = self.world.chunks.keys().copied().collect();
            let world_ptr = &self.world as *const World;
            let mut chunks_data: Vec<((i32, i32), [f32; 3], ChunkMeshBuckets)> = Vec::with_capacity(coords.len());
            for coord in coords {
                let neighbors = ChunkNeighbors {
                    pos_x: unsafe { &*world_ptr }.chunks.get(&(coord.0 + 1, coord.1)),
                    neg_x: unsafe { &*world_ptr }.chunks.get(&(coord.0 - 1, coord.1)),
                    pos_z: unsafe { &*world_ptr }.chunks.get(&(coord.0, coord.1 + 1)),
                    neg_z: unsafe { &*world_ptr }.chunks.get(&(coord.0, coord.1 - 1)),
                };
                if let Some(chunk) = self.world.chunks.get_mut(&coord)  {
                    let origin = chunk.world_origin();
                    let cache = self.mesh_caches.entry(coord).or_insert_with(ChunkMeshCache::new);
                    let buckets = cache.update_and_build(chunk, neighbors);
                    chunk.clear_dirty_tracking();
                    chunks_data.push((coord, [origin.x, origin.y, origin.z], buckets));
                }
            }
            let renderer = pollster::block_on(Renderer::new(
                window.clone(),
                &chunks_data,
                &self.camera.borrow(),
            ));

            let mode = *self.screen_mode.borrow();
            self.last_time = Instant::now();
            Self::apply_cursor_state(&window, mode);
            window.request_redraw();

            self.window = Some(window);
            self.renderer = Some(renderer);
        }
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _device_id: DeviceId, event: DeviceEvent) {
        if *self.screen_mode.borrow() != ScreenMode::Playing {
            return;
        }

        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            let sens = self.camera.borrow().sensitivity;
            self.player.borrow_mut().look(dx, dy, sens);
            self.player.borrow().sync_camera(&mut self.camera.borrow_mut());
            if let Some(renderer) = &self.renderer {
                renderer.update_camera(&self.camera.borrow());
            }
            if let Some(window) = &self.window {
                Self::center_cursor(window);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let mode = *self.screen_mode.borrow();
        let fov = self.camera.borrow().fov_degrees;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                if mode == ScreenMode::Playing {
                    self.set_screen_mode(ScreenMode::Paused);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll_y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 36.0,
                };
                match mode {
                    ScreenMode::Paused => {
                        self.gui.on_scroll(scroll_y, fov, &self.keybinds, &self.info_hud, &self.player, &self.camera);
                    }
                    ScreenMode::Playing | ScreenMode::Inventory => {
                        self.inventory.borrow_mut().scroll_hotbar(scroll_y);
                    }
                }
                // self.gui.on_scroll(scroll_y, self.camera.fov_degrees, &self.keybinds);
            }
            WindowEvent::Resized(physical_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(physical_size.width, physical_size.height);
                    if physical_size.height > 0 {
                        let mut cam = self.camera.borrow_mut();
                        cam.aspect = physical_size.width as f32 / physical_size.height as f32;
                        renderer.update_camera(&cam);
                    }
                }
                self.gui.relayout_with_keybinds(physical_size.width.max(1) as f32, physical_size.height.max(1) as f32, fov, &self.keybinds, &self.info_hud, &self.player, &self.camera,);
                if mode == ScreenMode::Playing && let Some(window) = &self.window {
                    Self::center_cursor(window);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.gui.cursor_pos = [position.x as f32, position.y as f32];
                if mode == ScreenMode::Paused && let Some(action) = self.gui.on_cursor_moved(
                    position.x as f32,
                    position.y as f32,
                    Instant::now(),
                    fov,
                    &self.keybinds,
                    &self.info_hud,
                    &self.player,
                    &self.camera,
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
                        match mode {
                            ScreenMode::Paused => {
                                let pos = self.gui.cursor_pos;
                                let (slider_action, needs_cam) = self.gui.on_mouse_press(
                                    pos[0],
                                    pos[1],
                                    Rc::clone(&self.screen_mode),
                                    Rc::clone(&self.camera),
                                    Rc::clone(&self.keybinds),
                                    Rc::clone(&self.info_hud),
                                    &self.player,
                                );
                                let after_mode = *self.screen_mode.borrow();
                                if after_mode != mode {
                                    self.set_screen_mode(after_mode);
                                }
                                if needs_cam {
                                    if let Some(renderer) = &self.renderer {
                                        renderer.update_camera(&self.camera.borrow());
                                    }
                                }
                                if let Some(act) = slider_action {
                                    self.apply_gui_action(act);
                                }
                            }
                            ScreenMode::Inventory => {
                                if let Some(window) = &self.window {
                                    let size = window.inner_size();
                                    let w = size.width.max(1) as f32;
                                    let h = size.height.max(1) as f32;
                                    let (rects, panel) = inventory_grid_rects(w, h);
                                    let pos = self.gui.cursor_pos;
                                    if let Some(idx) = rects.iter().position(|r| r.contains(pos[0], pos[1])) {
                                        self.inventory.borrow_mut().click_slot(idx);
                                    } else if !panel.contains(pos[0], pos[1]) {
                                        self.drop_held_item(u16::MAX);
                                    }
                                }
                            }
                            ScreenMode::Playing => {
                                let target = self.player.borrow().raycast_target_block(&self.world, 6.0);
                                if let Some((bx, by, bz)) = target{
                                    let broken_kind = self.world.get_block(bx, by, bz).map(|b| b.kind).unwrap_or(BlockKind::Air);
                                    self.world.set_block(bx, by, bz, Block::air());
                                    if broken_kind != BlockKind::Air {
                                        let drop_pos = glam::Vec3::new(bx as f32 + 0.5, by as f32 + 0.25, bz as f32 + 0.5);
                                        self.world.spawn_item_entity(broken_kind, 1, drop_pos);
                                    }
                                    self.refresh_chunk_mesh_if_dirty();
                                }
                            }
                        }
                    }
                    ElementState::Released => {
                        if mode == ScreenMode::Paused {
                            self.gui.on_mouse_release();
                        }
                    }
                }    
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                if mode == ScreenMode::Inventory && let Some(window) = &self.window {
                    let size = window.inner_size();
                    let w = size.width.max(1) as f32;
                    let h = size.height.max(1) as f32;
                    let (_, panel) = inventory_grid_rects(w, h);
                    let pos = self.gui.cursor_pos;
                    if !panel.contains(pos[0], pos[1]) {
                        self.drop_held_item(1);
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
                if mode == ScreenMode::Paused && self.gui.is_listening_for_key() {
                    if state == ElementState::Pressed {
                        if let Some(target_action) = self.gui.listening_action() {
                            if code != KeyCode::Escape {
                                self.keybinds.borrow_mut().set_key(target_action, code);
                            }
                            self.gui.set_listening_action(None, fov, &self.keybinds, &self.info_hud, &self.player, &self.camera);
                        }
                    }
                    return;
                }
                if state == ElementState::Pressed {
                    if code == KeyCode::Escape {
                        self.handle_escape_pressed();
                        return;
                    }

                    let mut toggle_inv = false;
                    let mut toggle_hud = false;
                    let mut toggle_pause = false;
                    let mut selected_slot = None;
                    if self.keybinds.borrow().on_key_pressed(
                        code,
                        || toggle_inv = true,
                        || toggle_hud = true,
                        || toggle_pause = true,
                        |idx| selected_slot = Some(idx),
                    ) {
                        if toggle_pause {
                            self.handle_escape_pressed();
                        } else if toggle_hud {
                            self.toggle_info_hud();
                        } else if toggle_inv && mode != ScreenMode::Paused {
                            self.toggle_inventory();
                        } else if let Some(idx) = selected_slot && mode != ScreenMode::Paused {
                            self.inventory.borrow_mut().select_hotbar(idx);
                        }
                        return;
                    }

                    if mode != ScreenMode::Paused {
                        let hotbar_idx = match code {
                            KeyCode::Digit1 => Some(0),
                            KeyCode::Digit2 => Some(1),
                            KeyCode::Digit3 => Some(2),
                            KeyCode::Digit4 => Some(3),
                            KeyCode::Digit5 => Some(4),
                            KeyCode::Digit6 => Some(5),
                            KeyCode::Digit7 => Some(6),
                            KeyCode::Digit8 => Some(7),
                            KeyCode::Digit9 => Some(8),
                            KeyCode::Digit0 => Some(9),
                            _ => None,
                        };
                        if let Some(idx) = hotbar_idx {
                            self.inventory.borrow_mut().select_hotbar(idx);
                            return;
                        }
                    }
                }

                if mode == ScreenMode::Paused && self.gui.has_focused_text_field() && state == ElementState::Pressed {
                    let ctrl_held = self.pressed_keys.contains(&KeyCode::ControlLeft) || self.pressed_keys.contains(&KeyCode::ControlRight);
                    if matches!(
                        code,
                        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight
                    ) {
                        self.gui.on_text_nav_key(code, ctrl_held);
                    } else if code == KeyCode::Backspace {
                        self.gui.on_backspace(&self.info_hud);
                    } else if let winit::keyboard::Key::Character(s) = logical_key {
                        for ch in s.chars() {
                            self.gui.on_text_input(ch, &self.info_hud);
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
                let target_block = self.player.borrow().raycast_target_block(&self.world, 6.0).map(|(x, y, z)| [x, y, z]);
                let hud_lines = self.info_hud.borrow().formatted_lines(&self.player.borrow(), &self.world);
                if let (Some(renderer), Some(window)) = (&mut self.renderer, &self.window){
                    match renderer.render(
                        mode,
                        &self.camera.borrow(),
                        &self.world,
                        &self.inventory.borrow(),
                        &hud_lines,
                        target_block,
                        &self.gui.panels_to_render,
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