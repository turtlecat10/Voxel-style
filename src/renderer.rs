use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::camera::Camera;
use crate::gui::{GuiElement, Rect};
use crate::voxel::VoxelVertex;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod,  bytemuck::Zeroable)]
struct GuiUniform {
    screen_size: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct GuiQuadInstance {
    rect: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ChunkOffsetUniform {
    offset: [f32; 3],
    _pad: f32,
}

pub struct ChunkMeshGpu {
    pub offset: [f32; 3],
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub num_indices: u32,
    pub offset_buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    render_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    depth_view: wgpu::TextureView,
    camera_buffer: wgpu::Buffer,
    chunk_bind_group_layout: wgpu::BindGroupLayout,
    texture_bind_group: wgpu::BindGroup,
    overlay_buffer: wgpu::Buffer,
    overlay_bind_group: wgpu::BindGroup,
    gui_quad_vertex_buffer: wgpu::Buffer,
    gui_quad_index_buffer: wgpu::Buffer,
    chunk_meshes: HashMap<(i32, i32), ChunkMeshGpu>,
}

impl Renderer {
    pub async fn new(
        window: Arc<Window>,
        chunks_data: &[((i32, i32), [f32; 3], Vec<VoxelVertex>, Vec<u32>)],
        camera: &Camera,
    ) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance.create_surface(window).unwrap();

        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            }).await.unwrap();

        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor::default(), None).await.unwrap();

        let surface_caps = surface.get_capabilities(&adapter);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_caps.formats[0],
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = Self::create_depth_texture(&device, &config);

        let view_proj = camera.build_view_projection_matrix().to_cols_array_2d();
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Camera Buffer"),
            contents: bytemuck::cast_slice(&view_proj),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let chunk_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
            label: Some("chunk_bind_group_layout"),
        });

        // let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        //     layout: &camera_bind_group_layout,
        //     entries: &[wgpu::BindGroupEntry {
        //         binding: 0,
        //         resource: camera_buffer.as_entire_binding(),
        //     }],
        //     label: Some("camera_bind_group"),
        // });

        let (texture_bind_group_layout, texture_bind_group) = Self::create_texture_array(&device, &queue);

        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[&chunk_bind_group_layout, &texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Voxel Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<VoxelVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Uint32,
                    }],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // let (overlay_buffer, overlay_bind_group, overlay_pipeline) = Self::create_overlay(&device, &queue, &config);
        let (overlay_buffer, overlay_bind_group, overlay_pipeline, gui_quad_vertex_buffer, gui_quad_index_buffer,) = Self::create_overlay(&device, &config);

        let mut chunk_meshes = HashMap::with_capacity(chunks_data.len());
        for (coord, offset, vertices, indices) in chunks_data {
            chunk_meshes.insert(
                *coord,
                Self::build_chunk_gpu(
                    &device,
                    &chunk_bind_group_layout,
                    &camera_buffer,
                    *offset,
                    vertices,
                    indices,
                ),
            );
        }

        Self {
            surface,
            device,
            queue,
            config,
            render_pipeline,
            overlay_pipeline,
            depth_view,
            camera_buffer,
            chunk_bind_group_layout,
            texture_bind_group,
            overlay_buffer,
            overlay_bind_group,
            gui_quad_vertex_buffer,
            gui_quad_index_buffer,
            chunk_meshes,
        }
    }

    fn build_chunk_gpu(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        camera_buffer: &wgpu::Buffer,
        offset: [f32; 3],
        vertices: &[VoxelVertex],
        indices: &[u32],
    ) -> ChunkMeshGpu {
        let offset_uniform = ChunkOffsetUniform {
            offset,
            _pad: 0.0,
        };
        let offset_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Chunk OFfset Buffer"),
            contents: bytemuck::bytes_of(&offset_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: offset_buffer.as_entire_binding(),
                },
            ],
            label: Some("chunk_bind_group"),
        });
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Vertex Buffer"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Index Buffer"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        ChunkMeshGpu {
            offset,
            vertex_buffer,
            index_buffer,
            num_indices: indices.len() as u32,
            offset_buffer,
            bind_group,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.depth_view = Self::create_depth_texture(&self.device, &self.config);
            let uniform = GuiUniform {
                screen_size: [width as f32, height as f32],
                _pad: [0.0, 0.0],
            };
            self.queue.write_buffer(&self.overlay_buffer, 0, bytemuck::bytes_of(&uniform));
        }
    }

    pub fn update_camera(&self, camera: &Camera) {
        let view_proj = camera.build_view_projection_matrix().to_cols_array_2d();
        self.queue.write_buffer(&self.camera_buffer, 0, bytemuck::cast_slice(&view_proj));
    }

    pub fn insert_or_update_chunk_mesh(
        &mut self,
        coord: (i32, i32),
        offset: [f32; 3],
        vertices: &[VoxelVertex],
        indices: &[u32],
    ) {
        if let Some(cm) = self.chunk_meshes.get_mut(&coord) {
            cm.vertex_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Vertex Buffer"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            cm.index_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Index Buffer"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            cm.num_indices = indices.len() as u32;
        } else {
            self.chunk_meshes.insert(
                coord,
                Self::build_chunk_gpu(
                    &self.device,
                    &self.chunk_bind_group_layout,
                    &self.camera_buffer,
                    offset,
                    vertices,
                    indices,
                ),
            );
        }
    }

    pub fn remove_chunk_mesh(&mut self, coord: (i32, i32)) {
        self.chunk_meshes.remove(&coord);
    }

    // pub fn update_chunk_mesh(&mut self, chunk_idx: usize, vertices: &[VoxelVertex], indices: &[u32]) {
    //     if let Some(cm) = self.chunk_meshes.get_mut(chunk_idx) {
    //         cm.vertex_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
    //             label: Some("Vertex Buffer"),
    //             contents: bytemuck::cast_slice(vertices),
    //             usage: wgpu::BufferUsages::VERTEX,
    //         });
    //         cm.index_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
    //             label: Some("Index Buffer"),
    //             contents: bytemuck::cast_slice(indices),
    //             usage: wgpu::BufferUsages::INDEX,
    //         });
    //         cm.num_indices = indices.len() as u32;
    //     }
    // }

    fn collect_gui_quads(el: &GuiElement, cursor: [f32; 2], out: &mut Vec<GuiQuadInstance>) {
        match el {
            GuiElement::Panel { rect, color, children } => {
                out.push(GuiQuadInstance {
                    rect: [rect.x, rect.y, rect.w, rect.h],
                    color: *color,
                });
                for child in children {
                    Self::collect_gui_quads(child, cursor, out);
                }
            }
            GuiElement::Button(btn) => {
                let hovered = btn.rect.contains(cursor[0], cursor[1]);
                let col = if hovered { btn.hover_color } else { btn.color };
                out.push(GuiQuadInstance {
                    rect: [btn.rect.x, btn.rect.y, btn.rect.w, btn.rect.h],
                    color: col,
                });
            }
            GuiElement::Slider(slider) => {
                let t = slider.normalized();
                let fill_w = slider.track.w * t;
                let knob_w = 12.0;
                let knob_h = slider.track.h + 10.0;
                let knob_x = (slider.track.x + fill_w - knob_w * 0.5).clamp(slider.track.x, slider.track.x + slider.track.w - knob_w);
                let knob_y = slider.track.y + (slider.track.h - knob_h) * 0.5;

                let track_rect = Rect::new(slider.track.x, slider.track.y, slider.track.w, slider.track.h);
                out.push(GuiQuadInstance {
                    rect: [track_rect.x, track_rect.y, track_rect.w, track_rect.h],
                    color: slider.track_color,
                });
                if fill_w > 0.0 {
                    out.push(GuiQuadInstance {
                        rect: [slider.track.x, slider.track.y, fill_w, slider.track.h],
                        color: slider.fill_color,
                    });
                }
                out.push(GuiQuadInstance {
                    rect: [knob_x, knob_y, knob_w, knob_h],
                    color: slider.knob_color,
                });
            }
        }
    }

    fn push_crosshair_quads(&self, out: &mut Vec<GuiQuadInstance>) {
        let cx = self.config.width as f32 * 0.5;
        let cy = self.config.height as f32 * 0.5;
        let arm_len = 10.0;
        let thickness = 2.0;
        let color = [1.0, 1.0, 1.0, 0.9];

        out.push(GuiQuadInstance {
            rect: [cx - arm_len, cy - thickness * 0.5, arm_len * 2.0, thickness],
            color,
        });

        out.push(GuiQuadInstance {
            rect: [cx - thickness * 0.5, cy - arm_len, thickness, arm_len * 2.0],
            color,
        });
    }

    fn push_line_segment_quad(
        p0: glam::Vec2,
        p1: glam::Vec2,
        thickness: f32,
        color: [f32; 4],
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let delta = p1 - p0;
        let len = delta.length();
        if len < 0.5 {
            return;
        }
        let steps = (len / 4.0).ceil().clamp(1.0, 256.0) as usize;
        for i in 0..steps { 
            let t = (i as f32 + 0.5) / steps as f32;
            let pt = p0 + delta * t;
            out.push(GuiQuadInstance {
                rect: [
                    pt.x - thickness * 0.5,
                    pt.y - thickness * 0.5,
                    thickness,
                    thickness,
                ],
                color,
            });
        }
    }

    fn push_target_block_highlight_quads(
        &self, camera: &Camera,
        target_block: [i32; 3],
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let vp = camera.build_view_projection_matrix();
        let w = self.config.width as f32;
        let h = self.config.height as f32;

        let eps = 0.002;
        let min_b = glam::Vec3::new(
            target_block[0] as f32 - eps,
            target_block[1] as f32 - eps,
            target_block[2] as f32 - eps,
        );
        let max_b = glam::Vec3::new(
            target_block[0] as f32 + 1.0 + eps,
            target_block[1] as f32 + 1.0 + eps,
            target_block[2] as f32 + 1.0 + eps,
        );

        let corners = [
            glam::Vec3::new(min_b.x, min_b.y, min_b.z),
            glam::Vec3::new(max_b.x, min_b.y, min_b.z),
            glam::Vec3::new(max_b.x, max_b.y, min_b.z),
            glam::Vec3::new(min_b.x, max_b.y, min_b.z),
            glam::Vec3::new(min_b.x, min_b.y, max_b.z),
            glam::Vec3::new(max_b.x, min_b.y, max_b.z),
            glam::Vec3::new(max_b.x, max_b.y, max_b.z),
            glam::Vec3::new(min_b.x, max_b.y, max_b.z),
        ];

        let projected: [Option<glam::Vec2>; 8] = corners.map(|c| {
            let clip = vp * glam::Vec4::new(c.x, c.y, c.z, 1.0);
            if clip.w > 0.01 {
                let ndc = clip.truncate() / clip.w;
                Some(glam::Vec2::new(
                    (ndc.x * 0.5 + 0.5) * w,
                    (1.0 - (ndc.y * 0.5 + 0.5)) * h,
                ))
            } else {
                None
            }
        });

        const EDGES: [(usize, usize); 12] = [
            (0, 1), (1, 2), (2, 3), (3, 0),
            (4, 5), (5, 6), (6, 7), (7, 4),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ];

        let edge_color = [0.08, 0.08, 0.08, 0.92];
        let thickness = 2.0;
        for (a, b) in EDGES {
            if let (Some(p0), Some(p1)) = (projected[a], projected[b]) {
                Self::push_line_segment_quad(p0, p1, thickness, edge_color, out);
            }
        }
    }

    pub fn render(
        &mut self,
        paused: bool,
        camera: &Camera,
        target_block: Option<[i32; 3]>,
        gui_root: Option<&GuiElement>,
        cursor_pos: [f32; 2],
    ) -> Result<(), wgpu::SurfaceError> {
        let uniform = GuiUniform {
            screen_size: [self.config.width as f32, self.config.height as f32],
            _pad: [0.0, 0.0],
        };
        self.queue.write_buffer(&self.overlay_buffer, 0, bytemuck::bytes_of(&uniform));

        let mut gui_instances = Vec::new();
        if !paused {
            self.push_crosshair_quads(&mut gui_instances);
            if let Some(tb) = target_block {
                self.push_target_block_highlight_quads(camera, tb, &mut gui_instances);
            }
        } else if let Some(root) = gui_root {
            Self::collect_gui_quads(root, cursor_pos, &mut gui_instances);
        }

        let output = self.surface.get_current_texture()?;
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor{
                label: Some("Voxel Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.53,
                            g: 0.81,
                            b: 0.92,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            // render_pass.set_bind_group(0, &self.camera_bind_group, &[]);
            render_pass.set_bind_group(1, &self.texture_bind_group, &[]);
            for cm in self.chunk_meshes.values() {
                if cm.num_indices > 0 {
                    render_pass.set_bind_group(0, &cm.bind_group, &[]);
                    render_pass.set_vertex_buffer(0, cm.vertex_buffer.slice(..));
                    render_pass.set_index_buffer(cm.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    render_pass.draw_indexed(0..cm.num_indices, 0, 0..1);
                }
            }
        }

        if !gui_instances.is_empty(){
            let instance_buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("GUI Instance Buffer"),
                contents: bytemuck::cast_slice(&gui_instances),
                usage: wgpu::BufferUsages::VERTEX,
            });

            let mut overlay_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Pause Overlay Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            overlay_pass.set_pipeline(&self.overlay_pipeline);
            overlay_pass.set_bind_group(0, &self.overlay_bind_group, &[]);
            overlay_pass.set_vertex_buffer(0, self.gui_quad_vertex_buffer.slice(..));
            overlay_pass.set_vertex_buffer(1, instance_buffer.slice(..));
            overlay_pass.set_index_buffer(self.gui_quad_index_buffer.slice(..), wgpu::IndexFormat::Uint16);
            overlay_pass.draw_indexed(0..6, 0, 0..gui_instances.len() as u32);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        Ok(())
    }

    fn create_overlay(
        device: &wgpu::Device,
        config: &wgpu::SurfaceConfiguration,
    ) -> (wgpu::Buffer, wgpu::BindGroup, wgpu::RenderPipeline, wgpu::Buffer, wgpu::Buffer,) {
        let uniform = GuiUniform {
            screen_size: [config.width as f32, config.height as f32],
            _pad: [0.0, 0.0],
        };
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Overlay Uniform Buffer"),
            contents: bytemuck::bytes_of(&uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
            label: Some("Overlay_bind_group_layout"),
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
            label: Some("overlay_bind_group"),
        });

        let shader = device.create_shader_module(wgpu::include_wgsl!("overlay.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Overlay Pipeline Layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });

        let quad_corners: [[f32; 2]; 4] = [
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
        ];
        let quad_indices: [u16; 6] = [0, 1, 2, 0, 2, 3];

        let quad_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("GUI Quad Corner Buffer"),
            contents: bytemuck::cast_slice(&quad_corners),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let quad_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("GUI Quad Index Buffer"),
            contents: bytemuck::cast_slice(&quad_indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Pause Overlay Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x2,
                        }],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GuiQuadInstance>() as wgpu::BufferAddress,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute {
                                offset: 0,
                                shader_location: 1,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 16,
                                shader_location: 2,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                        ],
                    },
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        (buffer, bind_group, pipeline, quad_vb, quad_ib)
    }

    fn create_depth_texture( device: &wgpu::Device, config: &wgpu::SurfaceConfiguration,) -> wgpu::TextureView {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Depth Texture"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn create_texture_array( device: &wgpu::Device, queue: &wgpu::Queue,) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
        let tex_size = 16u32;
        let layers = 4u32;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Voxel Texture Array"),
            size: wgpu::Extent3d {
                width: tex_size,
                height: tex_size,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        let palettes: [([u8; 4], [u8; 4]); 4] = [
            ([65, 152, 40, 255], [55, 135, 32, 255]),
            ([115, 82, 56, 255], [65, 152, 40, 255]),
            ([115, 82, 56, 255], [98, 68, 45, 255]),
            ([125, 125, 125, 255], [105, 105, 105, 255]),
        ];

        for (layer, (primary, secondary)) in palettes.iter().enumerate() {
            let mut pixels = Vec::with_capacity((tex_size * tex_size * 4) as usize);
            for y in 0..tex_size {
                for x in 0..tex_size {
                    let color = if layer == 1 && y < 4 {
                        secondary
                    } else if (x + y) % 2 == 0 {
                        primary
                    } else {
                        secondary
                    };
                    pixels.extend_from_slice(color);
                }
            }

            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * tex_size),
                    rows_per_image: Some(tex_size),
                },
                wgpu::Extent3d {
                    width: tex_size,
                    height: tex_size,
                    depth_or_array_layers: 1,
                },
            );
        }

        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
            label: Some("texture_bind_group_layout"),
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
            label: Some("texture_bind_group"),
        });

        (layout, bind_group)
    }
}