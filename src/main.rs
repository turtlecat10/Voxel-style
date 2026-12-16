mod camera;
mod mesher;
mod renderer;
mod voxel;

use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{DeviceEvent, DeviceId, ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use camera::Camera;
use mesher::mesh_chunk;
use renderer::Renderer;
use voxel::Chunk;

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    camera: Camera,
    last_frame: Instant,
    paused: bool,
}

impl App {
    fn new() -> Self {
        Self {
            window: None,
            renderer: None,
            camera: Camera::new(16.0 / 9.0),
            last_frame: Instant::now(),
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
        self.last_frame = Instant::now();
        if let Some(window) = &self.window {
            Self::apply_cursor_state(window, self.paused);
            window.request_redraw();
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

            let chunk = Chunk::new_terrain();
            let (vertices, indices) = mesh_chunk(&chunk);

            let renderer = pollster::block_on(Renderer::new(
                window.clone(),
                &vertices,
                &indices,
                &self.camera,
            ));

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
            self.camera.process_mouse(dx, dy);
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
                if !self.paused && let Some(window) = &self.window {
                    Self::center_cursor(window);
                }
            }
            WindowEvent::KeyboardInput {
                event: 
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state: ElementState::Pressed,
                        repeat: false,
                        ..
                    },
                ..
            } => {
                if code == KeyCode::Escape {
                    self.set_paused(!self.paused);
                    return;
                }

                if self.paused {
                    return;
                }

                let dt = self.last_frame.elapsed().as_secs_f32().min(0.1);
                self.camera.process_key(code, dt);
                if let Some(renderer) = &self.renderer {
                    renderer.update_camera(&self.camera);
                }
            }
            WindowEvent::RedrawRequested => {
                self.last_frame = Instant::now();
                if let (Some(renderer), Some(window)) = (&mut self.renderer, &self.window){
                    if !self.paused{
                        match renderer.render() {
                            Ok(_) => {}
                            Err(wgpu::SurfaceError::Lost) => {
                                let size = window.inner_size();
                                renderer.resize(size.width, size.height);
                            }
                            Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                            Err(e) => eprintln!("Render Error: {:?}", e),
                        }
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
