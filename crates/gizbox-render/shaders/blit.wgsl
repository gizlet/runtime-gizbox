// Gizbox fullscreen bilinear upscaler blit (renders offscreen 448x336 Handheld 3D FBO cleanly to 640x480!).
struct BlitUbo {
    // (flip_y: 1.0 if origin_top_left else 0.0, unused...)
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_blit: BlitUbo;

@group(1) @binding(0) var u_tex: texture_2d<f32>;
@group(1) @binding(1) var u_smp: sampler;

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> Out {
    // Oversized fullscreen triangle covering NDC [-1, 1] x [-1, 1]
    var pos = vec2<f32>(-1.0, -1.0);
    var uv = vec2<f32>(0.0, 0.0);
    if (vid == 1u) {
        pos = vec2<f32>(3.0, -1.0);
        uv = vec2<f32>(2.0, 0.0);
    } else if (vid == 2u) {
        pos = vec2<f32>(-1.0, 3.0);
        uv = vec2<f32>(0.0, 2.0);
    }
    if (u_blit.params.x > 0.5) {
        uv.y = 1.0 - uv.y;
    }
    var out: Out;
    out.clip_pos = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs_main(inp: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSample(u_tex, u_smp, inp.uv).rgb, 1.0);
}
