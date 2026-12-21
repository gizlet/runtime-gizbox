// Gizbox directional shadow map pass (16-bit RG-packed depth, matches palm wind sway).
struct ShadowFrame {
    light_vp: mat4x4<f32>,
    // (time, wind_strength, 0.0, 0.0)
    env: vec4<f32>,
};

struct ShadowDraw {
    model: mat4x4<f32>,
    // (alpha_cutoff, wind_scale, 0.0, 0.0)
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_frame: ShadowFrame;
@group(0) @binding(1) var<uniform> u_draw: ShadowDraw;

@group(1) @binding(0) var u_tex: texture_2d<f32>;
@group(1) @binding(1) var u_smp: sampler;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) depth: f32,
};

@vertex
fn vs_main(inp: In) -> Out {
    var wp = (u_draw.model * vec4<f32>(inp.pos, 1.0)).xyz;
    let sway = inp.color.a * u_draw.params.y * u_frame.env.y;
    if (sway > 0.001) {
        let t = u_frame.env.x;
        let phase = wp.x * 0.43 + wp.z * 0.37;
        wp.x = wp.x + sin(t * 1.65 + phase) * 0.22 * sway;
        wp.z = wp.z + cos(t * 1.25 + phase * 1.3) * 0.14 * sway;
        wp.y = wp.y + sin(t * 2.4 + phase) * 0.05 * sway;
    }
    let clip = u_frame.light_vp * vec4<f32>(wp, 1.0);
    var out: Out;
    out.clip_pos = clip;
    out.uv = inp.uv;
    out.depth = clip.z / max(clip.w, 1e-6);
    return out;
}

fn pack_depth16(d: f32) -> vec4<f32> {
    let v = clamp(d, 0.0, 0.99998) * 255.0;
    let hi = floor(v);
    let lo = v - hi;
    return vec4<f32>(hi * (1.0 / 255.0), lo, 0.0, 1.0);
}

@fragment
fn fs_opaque(inp: Out) -> @location(0) vec4<f32> {
    return pack_depth16(inp.depth);
}

@fragment
fn fs_alpha(inp: Out) -> @location(0) vec4<f32> {
    let tex = textureSample(u_tex, u_smp, inp.uv);
    if (u_draw.params.x > 0.0 && tex.a < u_draw.params.x) {
        discard;
    }
    return pack_depth16(inp.depth);
}
