// Gizbox 3D soft radial billboard particles (campfire flames, rising smoke, dust puffs, pollen).
struct ParticleFrame {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> u_frame: ParticleFrame;

struct In {
    @location(0) pos: vec3<f32>,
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
    var out: Out;
    out.clip_pos = u_frame.view_proj * vec4<f32>(inp.pos, 1.0);
    out.uv = inp.uv;
    out.color = inp.color;
    return out;
}

@fragment
fn fs_main(inp: Out) -> @location(0) vec4<f32> {
    let d = length(inp.uv * 2.0 - vec2<f32>(1.0, 1.0));
    let soft = smoothstep(1.0, 0.08, d);
    let a = soft * soft * inp.color.a;
    if (a < 0.008) {
        discard;
    }
    return vec4<f32>(inp.color.rgb, a);
}
