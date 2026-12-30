use std::collections::HashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

use crate::mesher::ChunkMeshBuckets;

use crate::camera::Camera;
use crate::gui::{compute_gui_scale, GuiButton, GuiElement, GuiLabel, GuiScreen, GuiTextField, Rect, hotbar_slot_rects, inventory_grid_rects, ScreenMode};
use crate::info_hud::{HudSide, InfoLineConfig};
use crate::inventory::{Inventory, ItemStack, HOTBAR_SLOTS, HOTBAR_START_INDEX, INVENTORY_SLOTS};
use crate::voxel::{VoxelVertex, World, BlockKind, BLOCK_TEX_SIZE, ITEM_ENTITY_SIZE};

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
    rot: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ChunkOffsetUniform {
    offset: [f32; 3],
    _pad: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ItemEntityVertex {
    pos: [f32; 3],
    uv: [f32; 2],
    tex_layer: u32,
    shade: f32,
}

pub struct GpuDrawBuffer {
    pub vertex_buffer: Option<wgpu::Buffer>,
    pub index_buffer: Option<wgpu::Buffer>,
    pub num_indices: u32,
}

pub struct ChunkMeshGpu {
    pub offset: [f32; 3],
    pub opaque: GpuDrawBuffer,
    pub alpha_cutout: GpuDrawBuffer,
    pub translucent: GpuDrawBuffer,
    pub offset_buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    opaque_pipeline: wgpu::RenderPipeline,
    cutout_pipeline: wgpu::RenderPipeline,
    translucent_pipeline: wgpu::RenderPipeline,
    item_pipeline: wgpu::RenderPipeline,
    overlay_pipeline: wgpu::RenderPipeline,
    depth_view: wgpu::TextureView,
    camera_buffer: wgpu::Buffer,
    camera_bind_group_layout: wgpu::BindGroupLayout,
    camera_bind_group: wgpu::BindGroup,
    chunk_bind_group_layout: wgpu::BindGroupLayout,
    texture_bind_group: wgpu::BindGroup,
    overlay_buffer: wgpu::Buffer,
    overlay_bind_group: wgpu::BindGroup,
    gui_quad_vertex_buffer: wgpu::Buffer,
    gui_quad_index_buffer: wgpu::Buffer,
    gui_instance_buffer: Option<wgpu::Buffer>,
    gui_instance_capacity: usize,
    chunk_meshes: HashMap<(i32, i32), ChunkMeshGpu>,
}

impl Renderer {
    pub async fn new(
        window: Arc<Window>,
        chunks_data: &[((i32, i32), [f32; 3], ChunkMeshBuckets)],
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

        let camera_bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
            label: Some("cameraa_bind_group_layout"),
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &camera_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
            label: Some("camera_bind_group"),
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

        let (texture_bind_group_layout, texture_bind_group) = Self::create_texture_array(&device, &queue);

        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Render Pipeline Layout"),
            bind_group_layouts: &[&chunk_bind_group_layout, &texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        let make_voxel_pipeline = |label: &str, fs_entry: &str, depth_write: bool, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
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
                    entry_point: Some(fs_entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: config.format,
                        blend: Some(blend),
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
                    depth_write_enabled: depth_write,
                    depth_compare: wgpu::CompareFunction::Less,
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let opaque_pipeline = make_voxel_pipeline("Voxel Opaque Pipeline", "fs_main", true, wgpu::BlendState::REPLACE);
        let cutout_pipeline = make_voxel_pipeline("Voxel Cutout Pipeline", "fs_cutout", true, wgpu::BlendState::REPLACE);
        let translucent_pipeline = make_voxel_pipeline("Voxel Translucent Pipeline", "fs_translucent", false, wgpu::BlendState::ALPHA_BLENDING);

        let item_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Item Entity Shader"),
            source: wgpu::ShaderSource::Wgsl(r#"
                struct CameraUniform {
                    view_proj: mat4x4<f32>,
                };
                @group(0) @binding(0) var<uniform> camera: CameraUniform;
                @group(1) @binding(0) var tex_array: texture_2d_array<f32>;
                @group(1) @binding(1) var tex_sampler: sampler;
                struct ItemIn {
                    @location(0) pos: vec3<f32>,
                    @location(1) uv: vec2<f32>,
                    @location(2) tex_layer: u32,
                    @location(3) shade: f32,
                };
                struct ItemOut {
                    @builtin(position) clip_pos: vec4<f32>,
                    @location(0) uv: vec2<f32>,
                    @location(1) @interpolate(flat) tex_layer: u32,
                    @location(2) shade: f32,
                };
                @vertex fn vs_item(in: ItemIn) -> ItemOut {
                    var out: ItemOut;
                    out.clip_pos = camera.view_proj * vec4<f32>(in.pos, 1.0);
                    out.uv = in.uv;
                    out.tex_layer = in.tex_layer;
                    out.shade = in.shade;
                    return out;
                }
                @fragment fn fs_item(in: ItemOut) -> @location(0) vec4<f32> {
                    let tex = textureSample(tex_array, tex_sampler, in.uv, i32(in.tex_layer));
                    if (tex.a < 0.1) { discard; }
                    return vec4<f32>(tex.rgb * in.shade, tex.a);
                }
                "#.into(),
            ),
        });

        let item_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Item Pipeline Layout"),
            bind_group_layouts: &[&camera_bind_group_layout, &texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        let item_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Item Entity Pipeline"),
            layout: Some(&item_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &item_shader,
                entry_point: Some("vs_item"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ItemEntityVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x3 },
                        wgpu::VertexAttribute { offset: 12, shader_location: 1, format: wgpu::VertexFormat::Float32x2 },
                        wgpu::VertexAttribute { offset: 20, shader_location: 2, format: wgpu::VertexFormat::Uint32 },
                        wgpu::VertexAttribute { offset: 24, shader_location: 3, format: wgpu::VertexFormat::Float32 },
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &item_shader,
                entry_point: Some("fs_item"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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

        let (overlay_buffer, overlay_bind_group, overlay_pipeline, gui_quad_vertex_buffer, gui_quad_index_buffer) = Self::create_overlay(&device, &config);

        let mut chunk_meshes = HashMap::with_capacity(chunks_data.len());
        for (coord, offset, buckets) in chunks_data {
            chunk_meshes.insert(
                *coord,
                Self::build_chunk_gpu(
                    &device,
                    &chunk_bind_group_layout,
                    &camera_buffer,
                    *offset,
                    buckets,
                ),
            );
        }

        Self {
            surface,
            device,
            queue,
            config,
            opaque_pipeline,
            cutout_pipeline,
            translucent_pipeline,
            item_pipeline,
            overlay_pipeline,
            depth_view,
            camera_buffer,
            camera_bind_group_layout,
            camera_bind_group,
            chunk_bind_group_layout,
            texture_bind_group,
            overlay_buffer,
            overlay_bind_group,
            gui_quad_vertex_buffer,
            gui_quad_index_buffer,
            gui_instance_buffer: None,
            gui_instance_capacity: 0,
            chunk_meshes,
        }
    }

    fn build_bucket_gpu(
        device: &wgpu::Device,
        label_prefix: &str,
        vertices: &[VoxelVertex],
        indices: &[u32],
    ) -> GpuDrawBuffer {
        if indices.is_empty() || vertices.is_empty() {
            return GpuDrawBuffer {
                vertex_buffer: None,
                index_buffer: None,
                num_indices: 0,
            }
        }
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label_prefix} Vertex Buffer")),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label_prefix} Index Buffer")),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        GpuDrawBuffer {
            vertex_buffer: Some(vertex_buffer),
            index_buffer: Some(index_buffer),
            num_indices: indices.len() as u32,
        }
    }

    fn build_chunk_gpu(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        camera_buffer: &wgpu::Buffer,
        offset: [f32; 3],
        buckets: &ChunkMeshBuckets,
    ) -> ChunkMeshGpu {
        let offset_uniform = ChunkOffsetUniform {
            offset,
            _pad: 0.0,
        };
        let offset_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Chunk Offset Buffer"),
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
        ChunkMeshGpu {
            offset,
            opaque: Self::build_bucket_gpu(device, "Opaque", &buckets.opaque.vertices, &buckets.opaque.indices),
            alpha_cutout: Self::build_bucket_gpu(device, "Cutout", &buckets.alpha_cutout.vertices, &buckets.alpha_cutout.indices),
            translucent: Self::build_bucket_gpu(device, "Translucent", &buckets.translucent.vertices, &buckets.translucent.indices),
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
        buckets: &ChunkMeshBuckets,
    ) {
        if let Some(cm) = self.chunk_meshes.get_mut(&coord) {
            cm.offset = offset;
            let offset_uniform = ChunkOffsetUniform { offset, _pad: 0.0 };
            self.queue.write_buffer(&cm.offset_buffer, 0, bytemuck::bytes_of(&offset_uniform));
            cm.opaque = Self::build_bucket_gpu(&self.device, "Opaque", &buckets.opaque.vertices, &buckets.opaque.indices);
            cm.alpha_cutout = Self::build_bucket_gpu(&self.device, "Cutout", &buckets.alpha_cutout.vertices, &buckets.alpha_cutout.indices);
            cm.translucent = Self::build_bucket_gpu(&self.device, "Translucent", &buckets.translucent.vertices, &buckets.translucent.indices);
        } else {
            self.chunk_meshes.insert(
                coord,
                Self::build_chunk_gpu(
                    &self.device,
                    &self.chunk_bind_group_layout,
                    &self.camera_buffer,
                    offset,
                    buckets,
                ),
            );
        }
    }

    pub fn remove_chunk_mesh(&mut self, coord: (i32, i32)) {
        self.chunk_meshes.remove(&coord);
    }

    fn glyph_rows(ch: char) -> [u8; 7] {
        match ch.to_ascii_uppercase() {
            'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
            'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
            'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
            'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
            'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
            'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
            'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
            'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
            'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
            'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
            'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
            'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
            'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
            'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
            'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
            'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
            'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
            'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
            'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
            'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
            'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
            'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
            'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],

            '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
            '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
            '3' => [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
            '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
            '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
            '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
            '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
            '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
            '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],

            ' ' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
            '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
            '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
            '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
            ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000],
            '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
            '?' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b00000, 0b00100],
            '/' => [0b00001, 0b00010, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
            '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
            ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
            ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
            
            _ => [0b11111, 0b10001, 0b10101, 0b10101, 0b10101, 0b10001, 0b11111],
        }
    }

    fn push_rect(out: &mut Vec<GuiQuadInstance>, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        out.push(GuiQuadInstance {
            rect: [x, y, w, h],
            color,
            rot: 0.0,
        });
    }

    fn push_clipped_rect(
        out: &mut Vec<GuiQuadInstance>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
        clip: Option<Rect>,
    ) {
        let Some(c) = clip else {
            Self::push_rect(out, x, y, w, h, color);
            return;
        };
        let x0 = x.max(c.x);
        let y0 = y.max(c.y);
        let x1 = (x + w).min(c.x + c.w);
        let y1 = (y + h).min(c.y + c.h);
        if x1 > x0 && y1 > y0 {
            Self::push_rect(out, x0, y0, x1 - x0, y1 - y0, color);
        }
    }

    fn push_text_in_bounds(
        text: &str,
        bounds: Rect,
        x: f32,
        y: f32,
        scale: f32,
        color: [f32; 4],
        out: &mut Vec<GuiQuadInstance>,
        clip: Option<Rect>,
    ) {
        let pixel_w = scale.round().max(1.0);
        let char_w = 5.0 * pixel_w;
        let advance = 6.0 * pixel_w;
        let mut cursor_x = x.round();
        let base_y = y.round();

        for ch in text.chars() {
            if cursor_x + char_w > bounds.x + bounds.w + 2.0 {
                break;
            }
            let rows = Self::glyph_rows(ch);
            for (r, bits) in rows.iter().enumerate() {
                for c in 0..5 {
                    if ((bits >> (4 - c)) & 1) == 1 {
                        let px = cursor_x + c as f32 * pixel_w;
                        let py = base_y + r as f32 * pixel_w;
                        if px + pixel_w <= bounds.x + bounds.w + 0.5 && py + pixel_w <= bounds.y + bounds.h + 0.5 {
                            Self::push_clipped_rect(out, px, py, pixel_w, pixel_w, color, clip);
                        }
                    }
                }
            }
            cursor_x += advance;
        }
    }

    fn push_centered_text(
        text: &str,
        bounds: Rect,
        scale: f32,
        color: [f32; 4],
        out: &mut Vec<GuiQuadInstance>,
        clip: Option<Rect>,
    ) {
        let count = text.chars().count() as f32;
        if count <= 0.0 {
            return;
        }
        let pixel_w = scale.round().max(1.0);
        let text_w = (count * 6.0 - 1.0) * pixel_w;
        let text_h = 7.0 * pixel_w;
        let start_x = (bounds.x + (bounds.w - text_w) * 0.5).round();
        let start_y = (bounds.y + (bounds.h - text_h) * 0.5).round();
        Self::push_text_in_bounds(text, bounds, start_x, start_y, pixel_w, color, out, clip);
    }

    fn push_label_quads(lbl: &GuiLabel, out: &mut Vec<GuiQuadInstance>, clip: Option<Rect>) {
        if lbl.centered {
            Self::push_centered_text(&lbl.text, lbl.rect, lbl.scale, lbl.color, out, clip);
        } else {
            let text_h = 7.0 * lbl.scale.max(1.0);
            let start_y = lbl.rect.y + (lbl.rect.h - text_h) * 0.5;
            Self::push_text_in_bounds(&lbl.text, lbl.rect, lbl.rect.x, start_y, lbl.scale, lbl.color, out, clip);
        }
    }

    fn push_text_field_quads(tf: &GuiTextField, out: &mut Vec<GuiQuadInstance>, clip: Option<Rect>) {
        let bg = if tf.has_error{
            tf.invalid_bg_color
        } else if tf.focused {
            tf.focused_bg_color
        } else {
            tf.bg_color
        };
        let border_col = if tf.has_error {
            tf.invalid_border_color
        } else {
            tf.border_color
        };
        Self::push_clipped_rect(out, tf.rect.x, tf.rect.y, tf.rect.w, tf.rect.h, bg, clip);

        let bw = if tf.has_error { 2.5 } else { 1.5 };
        Self::push_clipped_rect(out, tf.rect.x, tf.rect.y, tf.rect.w, bw, border_col, clip);
        Self::push_clipped_rect(out, tf.rect.x, tf.rect.y + tf.rect.h - bw, tf.rect.w, bw, border_col, clip);
        Self::push_clipped_rect(out, tf.rect.x, tf.rect.y, bw, tf.rect.h, border_col, clip);
        Self::push_clipped_rect(out, tf.rect.x + tf.rect.w - bw, tf.rect.y, bw, tf.rect.h, border_col, clip);

        let scale = tf.text_scale.max(1.0);
        let pad_x = 8.0 * (scale * 0.5).max(0.5);
        let text_h = 7.0 * scale;
        let ty = tf.rect.y + (tf.rect.h - text_h) * 0.5;
        let inner = Rect::new(tf.rect.x + pad_x, tf.rect.y + 2.0, (tf.rect.w - pad_x * 2.0).max(0.0), (tf.rect.h - 4.0).max(0.0),);

        let borrowed_text = tf.text.borrow();
        if borrowed_text.is_empty() {
            Self::push_text_in_bounds(&tf.placeholder, inner, inner.x, ty, scale, tf.placeholder_color, out, clip);
        } else {
            let txt_col = if tf.has_error { [1.0, 0.2, 0.72, 1.0] } else { tf.text_color };
            Self::push_text_in_bounds(&borrowed_text, inner, inner.x, ty, scale, txt_col, out, clip);
        }

        if tf.focused {
            let blink_on = ((std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) / 500) % 2) == 0;
            if blink_on {
                let pixel_w = scale.round().max(1.0);
                let advance = 6.0 * pixel_w;
                let caret_char = tf.cursor_pos.min(borrowed_text.chars().count());
                let caret_x = inner.x.round() + caret_char as f32 * advance;
                let caret_w = ((2.0 * (scale * 0.5).max(0.75)) as f32).max(1.5);
                let caret_h = 7.0 * pixel_w + 2.0;
                let caret_y = ty.round() - 1.0;
                if caret_x >= inner.x && caret_x <= inner.x + inner.w {
                    Self::push_clipped_rect(out, caret_x, caret_y, caret_w, caret_h, [0.95, 0.98, 1.0, 0.95], clip);
                }
            }
        }
    }

    fn push_button_quads(btn: &GuiButton, cursor: [f32; 2], out: &mut Vec<GuiQuadInstance>, clip: Option<Rect>) {
        let can_hover = clip.is_none_or(|c| c.contains(cursor[0], cursor[1]));
        let hovered = can_hover && btn.rect.contains(cursor[0], cursor[1]); 
        let col = if hovered { btn.hover_color } else { btn.color }; 
        Self::push_clipped_rect(out, btn.rect.x, btn.rect.y, btn.rect.w, btn.rect.h, col, clip); 
        Self::push_centered_text(&btn.label, btn.rect, btn.text_scale, btn.text_color, out, clip); 
    }

    fn collect_gui_quads(
        el: &GuiElement,
        cursor: [f32; 2],
        out: &mut Vec<GuiQuadInstance>,
        clip: Option<Rect>
    ) {
        match el {
            GuiElement::Panel { rect, color, children } => {
                Self::push_clipped_rect(out, rect.x, rect.y, rect.w, rect.h, *color, clip);
                for child in children {
                    Self::collect_gui_quads(child, cursor, out, clip);
                }
            }
            GuiElement::ScrollArea { rect, color, scroll_y, element_size, gap, items, scale, children } => {
                Self::push_clipped_rect(out, rect.x, rect.y, rect.w, rect.h, *color, clip);
                let child_clip = Some(match clip {
                    Some(c) => Rect::new(
                        rect.x.max(c.x),
                        rect.y.max(c.y),
                        (rect.x + rect.w).min(c.x + c.w) - rect.x.max(c.x),
                        (rect.y + rect.h).min(c.y + c.h) - rect.y.max(c.y),
                    ),
                    None => *rect,
                });
                for item in items {
                    if item.bg_color[3] > 0.0 {
                        Self::push_clipped_rect(out, item.rect.x, item.rect.y, item.rect.w, item.rect.h, item.bg_color, child_clip);
                    }
                    for lbl in &item.labels {
                        Self::push_label_quads(lbl, out, child_clip);
                    }
                    for btn in &item.buttons {
                        Self::push_button_quads(btn, cursor, out, child_clip);
                    }
                    for tf in &item.text_fields {
                        Self::push_text_field_quads(tf, out, child_clip);
                    }
                }
                for child in children {
                    Self::collect_gui_quads(child, cursor, out, child_clip);
                }
                let count = if !items.is_empty() { items.len() as f32 } else { children.len() as f32 };
                let content_height = if count > 0.0 {
                    count * *element_size + (count - 1.0).max(0.0) * *gap
                } else {
                    0.0
                };
                if content_height > rect.h && content_height > 0.0 {
                    let bar_w = 6.0 * scale.max(0.5);
                    let bar_x = rect.x + rect.w - bar_w - 2.0 * scale.max(0.5);
                    let ratio = (rect.h / content_height).clamp(0.15, 1.0);
                    let thumb_h = rect.h * ratio;
                    let max_scroll = (content_height - rect.h).max(1.0);
                    let thumb_y = rect.y + (*scroll_y / max_scroll).clamp(0.0, 1.0) * (rect.h - thumb_h);
                    Self::push_clipped_rect(out, bar_x, thumb_y, bar_w, thumb_h, [0.55, 0.58, 0.65, 0.85], child_clip);
                }
            }
            GuiElement::Button(btn) => {
                Self::push_button_quads(btn, cursor, out, clip);
                // let can_hover = clip.is_none_or(|c| c.contains(cursor[0], cursor[1]));
                // let hovered = can_hover && btn.rect.contains(cursor[0], cursor[1]);
                // let col = if hovered { btn.hover_color } else { btn.color };
                // Self::push_clipped_rect(out, btn.rect.x, btn.rect.y, btn.rect.w, btn.rect.h, col, clip);
                // Self::push_centered_text(&btn.label, btn.rect, btn.text_scale, btn.text_color, out, clip);
            }
            GuiElement::Slider(slider) => {
                let s = slider.scale.max(1.0);
                let txt_scale = 2.0 * s;
                let small_scale: f32 = 1.5 * s;
                if !slider.label.is_empty() {
                    let lbl_rect = Rect::new(slider.track.x, slider.track.y - 22.0 * s, slider.track.w * 0.6, 18.0 * s);
                    Self::push_text_in_bounds(&slider.label, lbl_rect, lbl_rect.x, lbl_rect.y + 2.0 * s, txt_scale, slider.label_color, out, clip);
                }
                if slider.show_value {
                    let val_str = slider.format_number(slider.value);
                    let px_scale = txt_scale.round().max(1.0);
                    let val_w = (val_str.chars().count() as f32 * 6.0 - 1.0) * px_scale;
                    let val_rect = Rect::new(
                        slider.track.x + slider.track.w * 0.5,
                        slider.track.y - 22.0 * s,
                        slider.track.w * 0.5,
                        18.0 * s
                    );
                    let start_x = (val_rect.x + val_rect.w - val_w).max(val_rect.x);
                    Self::push_text_in_bounds(
                        &val_str, 
                        val_rect, 
                        start_x,
                        val_rect.y + 2.0 * s,
                        txt_scale, 
                        slider.value_color,
                        out, 
                        clip,
                    );
                }
                let t = slider.normalized();
                let fill_w = slider.track.w * t;
                let knob_w = 12.0 * s;
                let knob_h = slider.track.h + 10.0 * s;
                let knob_x = (slider.track.x + fill_w - knob_w * 0.5).clamp(slider.track.x, slider.track.x + slider.track.w - knob_w);
                let knob_y = slider.track.y + (slider.track.h - knob_h) * 0.5;

                Self::push_clipped_rect(out, slider.track.x, slider.track.y, slider.track.w, slider.track.h, slider.track_color, clip);
                if fill_w > 0.0 {
                    Self::push_clipped_rect(out, slider.track.x, slider.track.y, fill_w, slider.track.h, slider.fill_color, clip);
                }
                Self::push_clipped_rect(out, knob_x, knob_y, knob_w, knob_h, slider.knob_color, clip);

                if slider.show_min_max {
                    let min_str = slider.format_number(slider.min);
                    let max_str = slider.format_number(slider.max);
                    let bounds_y = knob_y + knob_h + 4.0 * s;

                    let min_px = small_scale.round().max(1.0);
                    let max_px = small_scale.round().max(1.0);
                    let min_w = (min_str.chars().count() as f32 * 6.0) * min_px;
                    let max_w = (max_str.chars().count() as f32 * 6.0) * max_px;

                    let min_rect = Rect::new(slider.track.x, bounds_y, min_w.max(1.0) + 4.0 * s, 14.0 * s);
                    let max_x = (slider.track.x + slider.track.w - max_w).max(slider.track.x);
                    let max_rect = Rect::new(max_x, bounds_y, max_w.max(1.0) + 4.0 * s, 14.0 * s);

                    Self::push_text_in_bounds(&min_str, min_rect, min_rect.x, min_rect.y, small_scale, slider.value_color, out, clip);
                    Self::push_text_in_bounds(&max_str, max_rect, max_x, max_rect.y, small_scale, slider.value_color, out, clip);
                }
            }
            GuiElement::TextField(tf) => {
                Self::push_text_field_quads(tf, out, clip);
            }
            GuiElement::Label(lbl) => {
                Self::push_label_quads(lbl, out, clip);
            }
        }
    }

    fn push_convex_quad(
        p0: glam::Vec2,
        p1: glam::Vec2,
        p2: glam::Vec2,
        p3: glam::Vec2,
        color: [f32; 4],
        out: &mut Vec<GuiQuadInstance>
    ) {
        let min_x = p0.x.min(p1.x).min(p2.x).min(p3.x);
        let max_x = p0.x.max(p1.x).max(p2.x).max(p3.x);
        let min_y = p0.y.min(p1.y).min(p2.y).min(p3.y);
        let max_y = p0.y.max(p1.y).max(p2.y).max(p3.y);
        let w = (max_x - min_x).max(1.0);
        let h = (max_y - min_y).max(1.0);
        let steps = (w.max(h).ceil() as usize).clamp(4, 24);

        let edge_x = |a: glam::Vec2, b: glam::Vec2, y: f32| -> Option<f32> {
            let dy = b.y - a.y;
            if dy.abs() < 1e-4 {
                return None;
            }
            let min_yy = a.y.min(b.y);
            let max_yy = a.y.max(b.y);
            if y < min_yy || y > max_yy {
                return None;
            }
            let t = (y - a.y) / dy;
            Some(a.x + t  * (b.x - a.x))
        };

        for i in 0..steps {
            let y0 = min_y + (i as f32 / steps as f32) * (max_y - min_y);
            let y1 = min_y + ((i + 1) as f32 / steps as f32) * (max_y - min_y);
            let ym = (y0 + y1) * 0.5;
            let mut xs = Vec::with_capacity(4);
            for (a, b) in [(p0, p1), (p1, p2), (p2, p3), (p3, p0)] {
                if let Some(x_hit) = edge_x(a, b, ym) {
                    xs.push(x_hit);
                }
            }
            if xs.len() >= 2 {
                xs.sort_by(|a, b| a.total_cmp(b));
                let x_left = xs[0];
                let x_right = *xs.last().unwrap();
                if x_right - x_left > 0.25  && y1 - y0 > 0.25 {
                    Self::push_rect(out, x_left, y0, x_right - x_left, y1 - y0, color);
                }
            }
        }
    }

    fn push_textured_face(
        quad3d: [glam::Vec3; 4],
        texels: &[[[f32; 4]; BLOCK_TEX_SIZE]; BLOCK_TEX_SIZE],
        shade: f32,
        project: &impl Fn(glam::Vec3) -> Option<glam::Vec2>,
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let n = BLOCK_TEX_SIZE as f32;
        let u_vec = quad3d[1] - quad3d[0];
        let v_vec = quad3d[3] - quad3d[0];
        for ty in 0..BLOCK_TEX_SIZE {
            let v0 = ty as f32 / n;
            let v1 = (ty + 1) as f32 / n;
            for tx in 0..BLOCK_TEX_SIZE {
                let u0 = tx as f32 / n;
                let u1 = (tx + 1) as f32 / n;

                let w00 = quad3d[0] + u_vec * u0 + v_vec * v0;
                let w10 = quad3d[0] + u_vec * u1 + v_vec * v0;
                let w11 = quad3d[0] + u_vec * u1 + v_vec * v1;
                let w01 = quad3d[0] + u_vec * u0 + v_vec * v1;

                let (Some(p0), Some(p1), Some(p2), Some(p3)) = (
                    project(w00),
                    project(w10),
                    project(w11),
                    project(w01),
                ) else {
                    continue;
                };

                let base = texels[ty][tx];
                let shaded = [
                    (base[0] * shade).clamp(0.0, 1.0),
                    (base[1] * shade).clamp(0.0, 1.0),
                    (base[2] * shade).clamp(0.0, 1.0),
                    base[3],
                ];

                Self::push_convex_quad(p0, p1, p2, p3, shaded, out);
            }
        }
    }

    fn build_item_entities_3d_mesh(world: &World) -> (Vec<ItemEntityVertex>, Vec<u32>) {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        let half = ITEM_ENTITY_SIZE * 0.5;

        let item_layers = |kind: BlockKind| -> Option<(u32, u32)> {
            match kind {
                BlockKind::Grass => Some((0, 1)),
                BlockKind::Dirt => Some((2, 2)),
                BlockKind::Stone => Some((3, 3)),
                BlockKind::Air => None,
            }
        };

        for chunk in world.chunks.values() {
            for ent in &chunk.item_entities {
                let Some((top_layer, side_layer)) = item_layers(ent.kind) else { continue };
                let c = ent.position;
                let p000 = [c.x - half, c.y - half, c.z - half];
                let p100 = [c.x + half, c.y - half, c.z - half];
                let p110 = [c.x + half, c.y + half, c.z - half];
                let p010 = [c.x - half, c.y + half, c.z - half];
                let p001 = [c.x - half, c.y - half, c.z + half];
                let p101 = [c.x + half, c.y - half, c.z + half];
                let p111 = [c.x + half, c.y + half, c.z + half];
                let p011 = [c.x - half, c.y + half, c.z + half];

                let faces: [([[f32; 3]; 4], u32, f32, [[f32; 2]; 4]); 6] = [
                    ([p011, p111, p110, p010], top_layer, 1.0, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
                    ([p000, p100, p101, p001], side_layer, 0.55, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
                    ([p101, p100, p110, p111], side_layer, 0.72, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]),
                    ([p000, p001, p011, p010], side_layer, 0.78, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]),
                    ([p001, p101, p111, p011], side_layer, 0.86, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]),
                    ([p100, p000, p010, p110], side_layer, 0.65, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]),
                ];

                for (quad, layer, shade, uvs) in faces {
                    let base = verts.len() as u32;
                    for i in 0..4 {
                        verts.push(ItemEntityVertex {
                            pos: quad[i],
                            uv: uvs[i],
                            tex_layer: layer,
                            shade,
                        });
                    }
                    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }

        (verts, indices)
    }


    fn push_textured_face_2d(
        origin: glam::Vec2,
        u_axis: glam::Vec2,
        v_axis: glam::Vec2,
        texels: &[[[f32; 4]; BLOCK_TEX_SIZE]; BLOCK_TEX_SIZE],
        shade: f32,
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let n = BLOCK_TEX_SIZE as f32;
        // let u_vec = quad3d[1] - quad3d[0];
        // let v_vec = quad3d[3] - quad3d[0];
        for ty in 0..BLOCK_TEX_SIZE {
            let v0 = ty as f32 / n;
            let v1 = (ty + 1) as f32 / n;
            // let vm = (v0 + v1) * 0.5;
            for tx in 0..BLOCK_TEX_SIZE {
                let u0 = tx as f32 / n;
                let u1 = (tx + 1) as f32 / n;

                let p0 = origin + u_axis * u0 + v_axis * v0;
                let p1 = origin + u_axis * u1 + v_axis * v0;
                let p2 = origin + u_axis * u1 + v_axis * v1;
                let p3 = origin + u_axis * u0 + v_axis * v1;
                // let um = (u0 + u1) * 0.5;

                // let center3d = quad3d[0] + u_vec * um + v_vec * vm;
                // if world.is_segment_occluded(camera.position, center3d) {
                //     continue;
                // }

                // let w00 = quad3d[0] + u_vec * u0 + v_vec * v0;
                // let w10 = quad3d[0] + u_vec * u1 + v_vec * v0;
                // let w11 = quad3d[0] + u_vec * u1 + v_vec * v1;
                // let w01 = quad3d[0] + u_vec * u0 + v_vec * v1;

                // let (Some(p0), Some(p1), Some(p2), Some(p3)) = (
                //     project(w00),
                //     project(w10),
                //     project(w11),
                //     project(w01),
                // ) else {
                //     continue;
                // };

                let base = texels[ty][tx];
                let shaded = [
                    (base[0] * shade).clamp(0.0, 1.0),
                    (base[1] * shade).clamp(0.0, 1.0),
                    (base[2] * shade).clamp(0.0, 1.0),
                    base[3],
                ];

                Self::push_convex_quad(p0, p1, p2, p3, shaded, out);
            }
        }
    }

    fn push_isometric_item_icon(
        kind: BlockKind,
        slot: Rect,
        s: f32,
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let (Some(top_tex), Some(side_tex)) = (kind.generate_face_pixels(true), kind.generate_face_pixels(false)) else {
            return;
        };

        let cx = slot.x + slot.w * 0.5;
        let cy = slot.y + slot.h * 0.5 - 1.0 * s;
        let r = (slot.w * 0.28).max(7.0 * s);
        let half_h = r * 0.5;
        let edge_h = r * 0.92;

        let top_c = glam::Vec2::new(cx, cy - r * 0.85);
        let right_c = glam::Vec2::new(cx + r, cy - r * 0.85 + half_h);
        let front_c = glam::Vec2::new(cx, cy - r * 0.85 + r);
        let left_c = glam::Vec2::new(cx - r, cy - r * 0.85 + half_h);

        let right_bot = glam::Vec2::new(right_c.x, right_c.y + edge_h);
        let front_bot = glam::Vec2::new(front_c.x, front_c.y + edge_h);
        let left_bot = glam::Vec2::new(left_c.x, left_c.y + edge_h);

        let draw_mini_face = |origin: glam::Vec2, u_ax: glam::Vec2, v_ax: glam::Vec2, tex: &[[[f32; 4]; BLOCK_TEX_SIZE]; BLOCK_TEX_SIZE], shade: f32, o: &mut Vec<GuiQuadInstance>| {
            let n = BLOCK_TEX_SIZE as f32;
            for ty in 0..BLOCK_TEX_SIZE {
                let v0 = ty as f32 / n;
                let v1 = (ty + 1) as f32 / n;
                for tx in 0..BLOCK_TEX_SIZE {
                    let u0 = tx as f32 / n;
                    let u1 = (tx + 1) as f32 / n;
                    let p0 = origin + u_ax * u0 + v_ax * v0;
                    let p1 = origin + u_ax * u1 + v_ax * v0;
                    let p2 = origin + u_ax * u1 + v_ax * v1;
                    let p3 = origin + u_ax * u0 + v_ax * v1;
                    let base = tex[ty][tx];
                    let col = [(base[0] * shade).clamp(0.0, 1.0), (base[1] * shade).clamp(0.0, 1.0), (base[2] * shade).clamp(0.0, 1.0), base[3]];
                    let min_x = p0.x.min(p1.x).min(p2.x).min(p3.x);
                    let max_x = p0.x.max(p1.x).max(p2.x).max(p3.x);
                    let min_y = p0.y.min(p1.y).min(p2.y).min(p3.y);
                    let max_y = p0.y.max(p1.y).max(p2.y).max(p3.y);
                    if max_x - min_x > 0.25 && max_y - min_y > 0.25 {
                        Self::push_rect(o, min_x, min_y, max_x - min_x, max_y - min_y, col);
                    }
                }
            }
        };

        draw_mini_face(top_c, right_c - top_c, left_c - top_c, &top_tex, 1.0, out);
        draw_mini_face(left_c, front_c - left_c, left_bot - left_c, &side_tex, 0.84, out);
        draw_mini_face(front_c, right_c - front_c, front_bot - front_c, &side_tex, 0.68, out);

        let outline_col = [0.06, 0.07, 0.09, 0.92];
        let lw = (1.15 * s).max(1.0);
        for (a, b) in [
            (top_c, right_c),
            (right_c, front_c),
            (front_c, left_c),
            (left_c, top_c),
            (left_c, left_bot),
            (front_c, front_bot),
            (right_c, right_bot),
            (left_bot, front_bot),
            (front_bot, right_bot),
        ] {
            Self::push_oriented_segment(a, b,  lw, outline_col, out);
        }
    }
   
    // fn push_item_entities_quads(
    //     &self,
    //     camera: &Camera,
    //     world: &World,
    //     out: &mut Vec<GuiQuadInstance>,
    // ) {
    //     let vp = camera.build_view_projection_matrix();
    //     let w = self.config.width as f32;
    //     let h = self.config.height as f32;
    //     let s = compute_gui_scale(w, h);
    //     let half = ITEM_ENTITY_SIZE * 0.5;
    //     let project = |p: glam::Vec3| -> Option<glam::Vec2> {
    //         let clip = vp * glam::Vec4::new(p.x, p.y, p.z, 1.0);
    //         if clip.w > 0.01 {
    //             let ndc = clip.truncate() / clip.w;
    //             Some(glam::Vec2::new(
    //                 (ndc.x * 0.5 + 0.5) * w,
    //                 (1.0 - (ndc.y * 0.5 + 0.5)) * h,
    //             ))
    //         } else {
    //             None
    //         }
    //     };
    //     for chunk in world.chunks.values() {
    //         for ent in &chunk.item_entities {
    //             if world.is_segment_occluded(camera.position, ent.position) {
    //                 continue;
    //             }
    //             let (Some(top_tex), Some(side_tex)) = (
    //                 ent.kind.generate_face_pixels(true),
    //                 ent.kind.generate_face_pixels(false),
    //             ) else {
    //                 continue;
    //             };
    //             let c = ent.position;
    //             let p000 = glam::Vec3::new(c.x - half, c.y - half, c.z - half);
    //             let p100 = glam::Vec3::new(c.x + half, c.y - half, c.z - half);
    //             let p110 = glam::Vec3::new(c.x + half, c.y + half, c.z - half);
    //             let p010 = glam::Vec3::new(c.x - half, c.y + half, c.z - half);
    //             let p001 = glam::Vec3::new(c.x - half, c.y - half, c.z + half);
    //             let p101 = glam::Vec3::new(c.x + half, c.y - half, c.z + half);
    //             let p111 = glam::Vec3::new(c.x + half, c.y + half, c.z + half);
    //             let p011 = glam::Vec3::new(c.x - half, c.y + half, c.z + half);
    //             let faces: [([glam::Vec3; 4], glam::Vec3, &[[[f32; 4]; 16]; 16], f32); 6] = [
    //                 ([p011, p111, p110, p010], glam::Vec3::Y, &top_tex, 1.0),
    //                 ([p000, p100, p101, p001], -glam::Vec3::Y, &side_tex, 0.55),
    //                 ([p101, p100, p110, p111], glam::Vec3::X, &side_tex, 0.72),
    //                 ([p000, p001, p011, p010], -glam::Vec3::X, &side_tex, 0.78),
    //                 ([p001, p101, p111, p011], glam::Vec3::Z, &side_tex, 0.86),
    //                 ([p100, p000, p010, p110], -glam::Vec3::Z, &side_tex, 0.65),
    //             ];
    //             for (quad3d, normal, tex, shade) in faces {
    //                 let face_center = (quad3d[0] + quad3d[1] + quad3d[2] + quad3d[3]) * 0.25;
    //                 if (camera.position - face_center).dot(normal) <= 0.0 {
    //                     continue;
    //                 }
    //                 Self::push_textured_face(quad3d, tex, shade, &project, out);
    //                 let lw = (1.0 * s).max(0.75);
    //                 for (a3, b3) in [
    //                     (quad3d[0], quad3d[1]),
    //                     (quad3d[1], quad3d[2]),
    //                     (quad3d[2], quad3d[3]),
    //                     (quad3d[3], quad3d[0]),
    //                 ] {
    //                     // let occluded = world.is_segment_occluded(camera.position, a3)
    //                     //     || world.is_segment_occluded(camera.position, b3)
    //                     //     || world.is_segment_occluded(camera.position, a3.lerp(b3, 0.5));
    //                     // if occluded {
    //                     //     continue;
    //                     // }
    //                     if let (Some(a), Some(b)) = (project(a3), project(b3)) {
    //                         Self::push_oriented_segment(a, b, lw, [0.06, 0.07, 0.09, 0.85], out);
    //                     }
    //                 }
    //             }
    //         }
    //     }
    // }

    fn push_item_stack_quads(
        stack:ItemStack,
        slot: Rect,
        s: f32,
        out: &mut Vec<GuiQuadInstance>,
    ) {
        if stack.kind == BlockKind::Air || stack.count == 0 {
            return;
        }
        Self::push_isometric_item_icon(stack.kind, slot, s, out);

        let count_str = stack.count.to_string();
        let count_scale = 1.35 * s;
        let count_w = (count_str.chars().count() as f32 * 6.0 - 1.0) * count_scale;
        let count_h = 7.0 * count_scale;
        let cx = slot.x + slot.w - count_w - 4.0 * s;
        let cy = slot.y + slot.h - count_h - 3.0 * s;
        Self::push_text_in_bounds(
            &count_str,
            slot,
            cx,
            cy,
            count_scale,
            [1.0, 1.0, 0.9, 1.0],
            out,
            None,
        );
    }

    fn push_hover_tooltip_quads(
        &self,
        name: &str,
        cursor_pos: [f32; 2],
        s: f32,
        out: &mut Vec<GuiQuadInstance>,
    ) {
        if name.is_empty() {
            return;
        }
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let text_scale = (1.5 * s).max(1.0);
        let pad_x = 8.0 * s;
        let pad_y = 6.0 * s;
        let text_w = (name.chars().count() as f32 * 6.0 - 1.0) * text_scale;
        let text_h = 7.0 * text_scale;
        let box_w = text_w + pad_x * 2.0;
        let box_h = text_h + pad_y * 2.0;

        let offset = 12.0 * s;
        let mut bx = cursor_pos[0] + offset;
        let mut by = cursor_pos[1] - box_h - 4.0 * s;
        if bx + box_w > w - 4.0 * s {
            bx = (cursor_pos[0] - box_w - offset).max(4.0 * s);
        }
        if by < 4.0 * s {
            by = (cursor_pos[1] + offset).min((h - box_h - 4.0 * s).max(4.0 * s));
        }

        let rect = Rect::new(bx, by, box_w, box_h);
        let border = (1.5 * s).max(1.0);
        Self::push_rect(out, rect.x, rect.y, rect.w, rect.h, [0.08, 0.09, 0.12, 0.96]);
        Self::push_rect(out, rect.x, rect.y, rect.w, border, [0.75, 0.92, 1.0, 0.95]);
        Self::push_rect(out, rect.x, rect.y + rect.h - border, rect.w, border, [0.75, 0.92, 1.0, 0.95]);
        Self::push_rect(out, rect.x, rect.y, border, rect.h, [0.75, 0.92, 1.0, 0.95]);
        Self::push_rect(out, rect.x + rect.w - border, rect.y, border, rect.h, [0.75, 0.92, 1.0, 0.95]);
        Self::push_text_in_bounds(name, rect, rect.x + pad_x, rect.y + pad_y, text_scale, [0.98, 0.99, 1.0, 1.0], out, None);
    }

    fn push_hotbar_quads(
        &self,
        inventory: &Inventory,
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let s = compute_gui_scale(w, h);
        let hb_rects = hotbar_slot_rects(w, h);
        let bw = 2.0 * s.max(0.75);

        for i in 0..HOTBAR_SLOTS {
            let rect = hb_rects[i];
            let is_selected = i == inventory.selected_hotbar;
            let bg = if is_selected {
                [0.24, 0.25, 0.30, 0.88]
            } else {
                [0.12, 0.13, 0.16, 0.82]
            };
            let border = if is_selected {
                [1.0, 0.92, 0.35, 0.95]
            } else {
                [0.35, 0.37, 0.42, 0.85]
            };

            Self::push_rect(out, rect.x, rect.y, rect.w, rect.h, bg);
            Self::push_rect(out, rect.x, rect.y, rect.w, bw, border);
            Self::push_rect(out, rect.x, rect.y + rect.h - bw, rect.w, bw, border);
            Self::push_rect(out, rect.x, rect.y, bw, rect.h, border);
            Self::push_rect(out, rect.x + rect.w - bw, rect.y, bw, rect.h, border);

            if let Some(stack) = inventory.slots[HOTBAR_START_INDEX + i] {
                Self::push_item_stack_quads(stack, rect, s, out);
            }
        }
    }

    fn push_inventory_quads(
        &self,
        inventory: &Inventory,
        cursor_pos: [f32; 2],
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let s = compute_gui_scale(w, h);

        Self::push_rect(out, 0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.55]);
        let (slot_rects, panel) = inventory_grid_rects(w, h);
        Self::push_rect(out, panel.x, panel.y, panel.w, panel.h, [0.14, 0.14, 0.17, 0.94]);
        Self::push_text_in_bounds(
            "INVENTORY",
            panel,
            panel.x + 18.0 * s,
            panel.y + 12.0 * s,
            1.75 * s,
            [0.96, 0.97, 1.0, 1.0],
            out,
            None,
        );

        let bw = 1.5 * s.max(0.75);
        for idx in 0..INVENTORY_SLOTS {
            let rect = slot_rects[idx];
            let hovered = rect.contains(cursor_pos[0], cursor_pos[1]);
            let is_hotbar = idx >= HOTBAR_START_INDEX;
            let bg = if hovered {
                [0.30, 0.32, 0.38, 0.95]
            } else if is_hotbar {
                [0.18, 0.20, 0.24, 0.92]
            } else {
                [0.10, 0.11, 0.14, 0.90]
            };
            let border = if hovered {
                [0.75, 0.92, 1.0, 0.95]
            } else {
                [0.34, 0.36, 0.42, 0.85]
            };

            Self::push_rect(out, rect.x, rect.y, rect.w, rect.h, bg);
            Self::push_rect(out, rect.x, rect.y, rect.w, bw, border);
            Self::push_rect(out, rect.x, rect.y + rect.h - bw, rect.w, bw, border);
            Self::push_rect(out, rect.x, rect.y, bw, rect.h, border);
            Self::push_rect(out, rect.x + rect.w - bw, rect.y, bw, rect.h, border);

            if let Some(stack) = inventory.slots[idx] {
                Self::push_item_stack_quads(stack, rect, s, out);
            }
        }
        
        if let Some(held) = inventory.cursor_stack {
            let held_rect = Rect::new(
                cursor_pos[0] - 20.0 * s,
                cursor_pos[1] - 20.0 * s,
                40.0 * s,
                40.0 * s,
            );
            Self::push_item_stack_quads(held, held_rect, s, out);
        }
    }

    fn push_info_hud_quads(
        &self,
        hud_lines: &[(InfoLineConfig, String)],
        out: &mut Vec<GuiQuadInstance>,
    ) {
        if hud_lines.is_empty() {
            return;
        }
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let s = compute_gui_scale(w, h);
        let text_scale: f32 = (1.4 * s).max(1.0);
        let pixel_w = text_scale.round().max(1.0);
        let line_h = 7.0 * pixel_w + 5.0 * s;
        let margin_x = 12.0 * s;
        let start_y = 12.0 * s;

        let mut left_row = 0usize;
        let mut right_row = 0usize;

        for (cfg, text) in hud_lines {
            let char_count = text.chars().count() as f32;
            let text_w = (char_count * 6.0 - 1.0).max(0.0) * pixel_w;
            let (x, y) = match cfg.side {
                HudSide::Left => {
                    let row_y = start_y + left_row as f32 * line_h;
                    left_row += 1;
                    (margin_x, row_y)
                }
                HudSide::Right => {
                    let row_y = start_y + right_row as f32 * line_h;
                    right_row += 1;
                    ((w - margin_x - text_w).max(margin_x), row_y)
                }
            };

            let bg_rect = Rect::new(x - 4.0 * s, y - 2.0 * s, text_w + 8.0 * s, 7.0 * pixel_w + 4.0 * s);
            Self::push_rect(out, bg_rect.x, bg_rect.y, bg_rect.w, bg_rect.h, [0.05, 0.06, 0.08, 0.65]);
            Self::push_text_in_bounds(text, Rect::new(0.0, 0.0, w, h), x, y, text_scale, cfg.color, out, None);
        }
    }

    fn push_crosshair_quads(&self, out: &mut Vec<GuiQuadInstance>) {
        let s = compute_gui_scale(self.config.width as f32, self.config.height as f32);
        let cx = self.config.width as f32 * 0.5;
        let cy = self.config.height as f32 * 0.5;
        let arm_len = 10.0 * s;
        let thickness = 2.0 * s;
        let color = [1.0, 1.0, 1.0, 0.9];

        Self::push_rect(out, cx - arm_len, cy - thickness * 0.5, arm_len * 2.0, thickness, color);
        Self::push_rect(out, cx - thickness * 0.5, cy - arm_len, thickness, arm_len * 2.0, color);
    }

    fn first_occluding_hit(
        cam_pos: glam::Vec3,
        target_pt: glam::Vec3,
        target_block: [i32; 3],
        world: &World,
    ) -> Option<glam::Vec3> {
        let delta = target_pt - cam_pos;
        let seg_len = delta.length();
        if seg_len < 1e-4 {
            return None;
        }
        let dir = delta / seg_len;

        let mut x = cam_pos.x.floor() as i32;
        let mut y = cam_pos.y.floor() as i32;
        let mut z = cam_pos.z.floor() as i32;

        let step_x = if dir.x > 0.0 { 1 } else if dir.x < 0.0 { -1 } else { 0 };
        let step_y = if dir.y > 0.0 { 1 } else if dir.y < 0.0 { -1 } else { 0 };
        let step_z = if dir.z > 0.0 { 1 } else if dir.z < 0.0 { -1 } else { 0 };

        let t_delta_x = if step_x != 0 { (1.0 / dir.x).abs() } else { f32::INFINITY };
        let t_delta_y = if step_y != 0 { (1.0 / dir.y).abs() } else { f32::INFINITY };
        let t_delta_z = if step_z != 0 { (1.0 / dir.z).abs() } else { f32::INFINITY };

        let mut t_max_x = if step_x > 0 {
            ((x + 1) as f32 - cam_pos.x) / dir.x
        } else if step_x < 0 {
            (x as f32 - cam_pos.x) / dir.x
        } else {
            f32::INFINITY
        };

        let mut t_max_y = if step_y > 0 {
            ((y + 1) as f32 - cam_pos.y) / dir.y
        } else if step_y < 0 {
            (y as f32 - cam_pos.y) / dir.y
        } else {
            f32::INFINITY
        };

        let mut t_max_z = if step_z > 0 {
            ((z + 1) as f32 - cam_pos.z) / dir.z
        } else if step_z < 0 {
            (z as f32 - cam_pos.z) / dir.z
        } else {
            f32::INFINITY
        };
        
        let stop_t = (seg_len - 0.02).max(0.0);
        let mut t_current = 0.0_f32;
        loop {
            if [x, y, z] != target_block && world.is_solid_at(x, y, z){
                return Some(cam_pos + dir * t_current);
            }

            if t_max_x < t_max_y {
                if t_max_x < t_max_z  {
                    if t_max_x >= stop_t {
                        break;
                    }
                    t_current = t_max_x;
                    x += step_x;
                    t_max_x += t_delta_x;
                } else {
                    if t_max_z >= stop_t {
                        break;
                    }
                    t_current = t_max_z;
                    z += step_z;
                    t_max_z += t_delta_z;
                }
            } else if t_max_y < t_max_z {
                if t_max_y >= stop_t {
                    break;
                }
                t_current = t_max_y;
                y += step_y;
                t_max_y += t_delta_y;
            } else {
                if t_max_z >= stop_t {
                    break;
                }
                t_current = t_max_z;
                z += step_z;
                t_max_z += t_delta_z;
            }
        }
        None
    }

    fn push_oriented_segment(
        p0: glam::Vec2,
        p1: glam::Vec2,
        thickness: f32,
        color: [f32; 4],
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let delta = p1 - p0;
        let len = delta.length();
        if len < 0.25 {
            return;
        }
        let angle = delta.y.atan2(delta.x);
        out.push(GuiQuadInstance {
            rect: [p0.x, p0.y, len, thickness],
            color,
            rot: angle,
        });
    }

    fn push_target_block_highlight_quads(
        &self, 
        camera: &Camera,
        world: &World,
        target_block: [i32; 3],
        out: &mut Vec<GuiQuadInstance>,
    ) {
        let vp = camera.build_view_projection_matrix();
        let w = self.config.width as f32;
        let h = self.config.height as f32;
        let s = compute_gui_scale(w, h);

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

        let center = (min_b + max_b) * 0.5;
        let half = (max_b - min_b) * 0.5;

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

        let faces: [(glam::Vec3, glam::Vec3, [usize; 4]); 6] = [
            (center + glam::Vec3::Y * half.y, glam::Vec3::Y, [2, 6, 10, 11]),
            (center - glam::Vec3::Y * half.y, -glam::Vec3::Y, [0, 4, 8, 9]),
            (center + glam::Vec3::X * half.x, glam::Vec3::X, [1, 5, 9, 10]),
            (center - glam::Vec3::X * half.x, -glam::Vec3::X, [3, 7, 8, 11]),
            (center + glam::Vec3::Z * half.z, glam::Vec3::Z, [4, 5, 6, 7]),
            (center - glam::Vec3::Z * half.z, -glam::Vec3::Z, [0, 1, 2, 3]),
        ];

        let mut visible_edge_mask = [false; 12];
        for (face_center, normal, edge_ids) in faces {
            let to_cam = camera.position - face_center;
            if to_cam.dot(normal) > 1e-4 {
                for &eid in &edge_ids {
                    visible_edge_mask[eid] = true;
                }
            }
        }

        let project = |p: glam::Vec3| -> Option<glam::Vec2> {
            let clip = vp * glam::Vec4::new(p.x, p.y, p.z, 1.0);
            if clip.w > 0.01 {
                let ndc = clip.truncate() / clip.w;
                Some(glam::Vec2::new(
                    (ndc.x * 0.5 + 0.5) * w,
                    (1.0 - (ndc.y * 0.5 + 0.5)) * h,
                ))
            } else {
                None
            }
        };

        const EDGES: [(usize, usize); 12] = [
            (0, 1), (1, 2), (2, 3), (3, 0),
            (4, 5), (5, 6), (6, 7), (7, 4),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ];

        let outer_color = [0.04, 0.08, 0.10, 0.92];
        let inner_color = [0.45, 0.95, 1.0, 0.95];
        let outer_thickness = 3.5 * s.max(0.75);
        let inner_thickness = 1.6 * s.max(0.75);
        let sub_steps = 64usize;

        for (idx, (a, b)) in EDGES.iter().enumerate() {
            if !visible_edge_mask[idx] {
                continue;
            }
            let p0_3d = corners[*a];
            let p1_3d = corners[*b];

            for step in 0..sub_steps {
                let t0 = step as f32 / sub_steps as f32;
                let t1 = (step + 1) as f32 / sub_steps as f32;
                let pt0 = p0_3d.lerp(p1_3d, t0);
                let pt1 = p0_3d.lerp(p1_3d, t1);
                let mid = pt0.lerp(pt1, 0.5);

                if Self::first_occluding_hit(camera.position, pt0, target_block, world).is_some() 
                    || Self::first_occluding_hit(camera.position, mid, target_block, world).is_some()
                    || Self::first_occluding_hit(camera.position, pt1, target_block, world).is_some() 
                {
                    continue;
                }

                if let (Some(s0), Some(s1)) = (project(pt0), project(pt1)) {
                    Self::push_oriented_segment(s0, s1, outer_thickness, outer_color, out);
                    Self::push_oriented_segment(s0, s1, inner_thickness, inner_color, out);
                }
            }
        }
    }

    
    pub fn render(
        &mut self,
        screen_mode: ScreenMode,
        camera: &Camera,
        world: &World,
        inventory: &Inventory,
        hud_lines: &[(InfoLineConfig, String)],
        target_block: Option<[i32; 3]>,
        gui_panels: &[(GuiScreen, GuiElement)],
        cursor_pos: [f32; 2],
    ) -> Result<(), wgpu::SurfaceError> {
        let uniform = GuiUniform {
            screen_size: [self.config.width as f32, self.config.height as f32],
            _pad: [0.0, 0.0],
        };
        self.queue.write_buffer(&self.overlay_buffer, 0, bytemuck::bytes_of(&uniform));

        let (item_verts, item_indices) = Self::build_item_entities_3d_mesh(world);

        let mut gui_instances = Vec::new();
        match screen_mode {
            ScreenMode::Playing => {
                self.push_crosshair_quads(&mut gui_instances);
                if let Some(tb) = target_block {
                    self.push_target_block_highlight_quads(camera, world, tb, &mut gui_instances);
                }
                self.push_hotbar_quads(inventory, &mut gui_instances);
                self.push_info_hud_quads(hud_lines, &mut gui_instances);
            }
            ScreenMode::Inventory => {
                self.push_inventory_quads(inventory, cursor_pos, &mut gui_instances);
                self.push_hotbar_quads(inventory, &mut gui_instances);
                self.push_info_hud_quads(hud_lines, &mut gui_instances);
            }
            ScreenMode::Paused => {
                // if let Some((_screen, panel_root)) = gui_panels.last() {
                //     Self::collect_gui_quads(panel_root, cursor_pos, &mut gui_instances, None);
                // }
            }
        }

        // let mut sorted_panels: Vec<&(GuiScreen, GuiElement)> = gui_panels.iter().collect();
        // sorted_panels.sort_by_key(|(screen, _)| screen.priority());
        for (_screen, panel_root) in gui_panels.iter() {
            Self::collect_gui_quads(panel_root, cursor_pos, &mut gui_instances, None);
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

            render_pass.set_pipeline(&self.opaque_pipeline);
            render_pass.set_bind_group(1, &self.texture_bind_group, &[]);
            for cm in self.chunk_meshes.values() {
                if cm.opaque.num_indices > 0 {
                    if let (Some(vb), Some(ib)) = (&cm.opaque.vertex_buffer, &cm.opaque.index_buffer) {
                        render_pass.set_bind_group(0, &cm.bind_group, &[]);
                        render_pass.set_vertex_buffer(0, vb.slice(..));
                        render_pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        render_pass.draw_indexed(0..cm.opaque.num_indices, 0, 0..1);
                    }
                }
            }

            render_pass.set_pipeline(&self.cutout_pipeline);
            for cm in self.chunk_meshes.values() {
                if cm.alpha_cutout.num_indices > 0 {
                    if let (Some(vb), Some(ib)) = (&cm.alpha_cutout.vertex_buffer, &cm.alpha_cutout.index_buffer) {
                        render_pass.set_bind_group(0, &cm.bind_group, &[]);
                        render_pass.set_vertex_buffer(0, vb.slice(..));
                        render_pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        render_pass.draw_indexed(0..cm.alpha_cutout.num_indices, 0, 0..1);
                    }
                }
            }

            render_pass.set_pipeline(&self.translucent_pipeline);
            let mut sorted_translucent: Vec<&ChunkMeshGpu> = self.chunk_meshes.values().filter(|cm| cm.translucent.num_indices > 0).collect();
            sorted_translucent.sort_by(|a, b| {
                let ca = glam::Vec3::from_array(a.offset) + glam::Vec3::splat(8.0);
                let cb = glam::Vec3::from_array(b.offset) + glam::Vec3::splat(8.0);
                let da = camera.position.distance_squared(ca);
                let db = camera.position.distance_squared(cb);
                db.total_cmp(&da)
            });
            for cm in sorted_translucent {
                if let (Some(vb), Some(ib)) = (&cm.translucent.vertex_buffer, &cm.translucent.index_buffer) {
                    render_pass.set_bind_group(0, &cm.bind_group, &[]);
                    render_pass.set_vertex_buffer(0, vb.slice(..));
                    render_pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    render_pass.draw_indexed(0..cm.translucent.num_indices, 0, 0..1);
                }
            }
        }

        if !item_indices.is_empty() && !item_verts.is_empty() && screen_mode != ScreenMode::Paused {
            let item_vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Item Entity Vertex Buffer"),
                contents: bytemuck::cast_slice(&item_verts),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let item_ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Item Entity Index Buffer"),
                contents: bytemuck::cast_slice(&item_indices),
                usage: wgpu::BufferUsages::INDEX,
            });

            let mut item_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Item Entities Depth Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            item_pass.set_pipeline(&self.item_pipeline);
            item_pass.set_bind_group(0, &self.camera_bind_group, &[]);
            item_pass.set_bind_group(1, &self.texture_bind_group, &[]);
            item_pass.set_vertex_buffer(0, item_vb.slice(..));
            item_pass.set_index_buffer(item_ib.slice(..), wgpu::IndexFormat::Uint32);
            item_pass.draw_indexed(0..item_indices.len() as u32, 0, 0..1);
        }

        if !gui_instances.is_empty(){
            if self.gui_instance_capacity < gui_instances.len() {
                let new_cap = gui_instances.len().next_power_of_two().max(64);
                self.gui_instance_buffer = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("GUI Instance Buffer"),
                    size: (new_cap * std::mem::size_of::<GuiQuadInstance>()) as wgpu::BufferAddress,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }));
                self.gui_instance_capacity = new_cap;
            }

            if let Some(instance_buffer) = &self.gui_instance_buffer {
                self.queue.write_buffer(instance_buffer, 0, bytemuck::cast_slice(&gui_instances));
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
                            wgpu::VertexAttribute {
                                offset: 32,
                                shader_location: 3,
                                format: wgpu::VertexFormat::Float32,
                            }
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