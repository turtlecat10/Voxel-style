struct GuiUniform {
    screen_size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> gui_uniform: GuiUniform;

struct VsIn {
    @location(0) corner: vec2<f32>,
    @location(1) rect: vec4<f32>,
    @location(2) color: vec4<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
// fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
//     var positions = array<vec2<f32>, 3>(
//         vec2<f32>(-1.0, -1.0),
//         vec2<f32>(3.0, -1.0),
//         vec2<f32>(-1.0, 3.0)
//     );
//     var uvs = array<vec2<f32>, 3>(
//         vec2<f32>(0.0, 1.0),
//         vec2<f32>(2.0, 1.0),
//         vec2<f32>(0.0, -1.0)
//     );

//     var out: VsOut;
//     out.pos = vec4<f32>(positions[vid], 0.0, 1.0);
//     out.uv = uvs[vid];
//     return out;
// }

fn vs_main(in: VsIn) -> VsOut {
    let px= in.rect.xy + in.corner * in.rect.zw;
    let ndc_x = (px.x / gui_uniform.screen_size.x) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y / gui_uniform.screen_size.y) * 2.0;

    var out: VsOut;
    out.pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.color = in.color;
    return out;

}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return in.color;
}