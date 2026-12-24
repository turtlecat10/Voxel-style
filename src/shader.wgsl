struct CameraUniform {
    view_proj: mat4x4<f32>,
};
@group(0) @binding(0)
var<uniform> camera: CameraUniform;

struct ChunkUniform {
    offset: vec3<f32>,
    _pad: f32,
};
@group(0) @binding(1)
var<uniform> chunk_uniform: ChunkUniform;

@group(1) @binding(0)
var tex_array: texture_2d_array<f32>;
@group(1) @binding(1)
var tex_sampler: sampler;

struct VertexInput {
    @location(0) packed_data: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_id: u32,
    @location(2) light: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;

    let x = f32(in.packed_data & 0x1Fu);
    let y = f32((in.packed_data >> 5u) & 0x1Fu);
    let z = f32((in.packed_data >> 10u) & 0x1Fu);
    let normal_id = (in.packed_data >> 15u) & 0x7u;
    let tex_id = (in.packed_data >> 18u) & 0xFFu;

    let world_pos = vec3<f32>(x, y, z) + chunk_uniform.offset;
    out.clip_position = camera.view_proj * vec4<f32>(world_pos, 1.0);
    out.tex_id = tex_id;

    if(normal_id == 0u || normal_id == 1u) {
        out.uv = vec2<f32>(x, z);
    } else if (normal_id == 2u || normal_id == 3u){
        out.uv = vec2<f32>(z, -y);
    } else {
        out.uv = vec2<f32>(x, -y);
    }

    let face_lights = array<f32, 6>(1.0, 0.5, 0.8, 0.8, 0.7, 0.7);
    out.light = face_lights[normal_id];

    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(tex_array, tex_sampler, in.uv, i32(in.tex_id));
    return vec4<f32>(tex_color.rgb * in.light, tex_color.a);
}

@fragment
fn fs_cutout(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(tex_array, tex_sampler, in.uv, i32(in.tex_id));
    if (tex_color.a < 0.5) {
        discard;
    }
    return vec4<f32>(tex_color.rgb * in.light, 1.0);
}

@fragment
fn fs_translucent(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(tex_array, tex_sampler, in.uv, i32(in.tex_id));
    return vec4<f32>(tex_color.rgb * in.light, tex_color.a);
}