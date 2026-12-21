// Gizbox 2D HUD & FontAtlas CJK text shader (top-left pixel coordinates).
struct UiFrame {
    // (inv_w, inv_h, 0.0, 0.0)
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_ui: UiFrame;

@group(1) @binding(0) var u_tex: texture_2d<f32>;
@group(1) @binding(1) var u_smp: sampler;

struct In {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(inp: In) -> Out {
    let ndc_x = inp.pos.x * u_ui.screen.x * 2.0 - 1.0;
    let ndc_y = 1.0 - inp.pos.y * u_ui.screen.y * 2.0;
    var out: Out;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.uv = inp.uv;
    out.color = inp.color;
    return out;
}

@fragment
fn fs_main(inp: Out) -> @location(0) vec4<f32> {
    let tex = textureSample(u_tex, u_smp, inp.uv);
    let col = tex * inp.color;
    if (col.a < 0.005) {
        discard;
    }
    return col;
}
