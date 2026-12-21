// Gizbox Crisp Native-640x480 Handheld Ocean & Lagoon Water Shader for Mali-G31 MC1:
// - Vertex-computed Beer-Lambert turquoise-to-deep-teal gradient, Fresnel reflection & fog
// - Dual-scrolling 512px organic ripple sheets -> lacy feathered surf waves & sparkling sunlit glints!

struct FrameUbo {
    view_proj: mat4x4<f32>,
    light_vp: mat4x4<f32>,
    cam_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sky_color: vec4<f32>,
    ground_color: vec4<f32>,
    fog_color: vec4<f32>,
    env: vec4<f32>,
    shadow_params: vec4<f32>,
    pt0_pos_rad: vec4<f32>,
    pt0_col_int: vec4<f32>,
    pt1_pos_rad: vec4<f32>,
    pt1_col_int: vec4<f32>,
    occluder_focus: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_frame: FrameUbo;

@group(1) @binding(0) var u_foam_tex: texture_2d<f32>;
@group(1) @binding(1) var u_foam_smp: sampler;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) info: vec4<f32>,
};

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    // (uv1.x, uv1.y, uv2.x, uv2.y)
    @location(0) uvs: vec4<f32>,
    // pre-lit water RGB + base alpha
    @location(1) water_col: vec4<f32>,
    // pre-lit foam RGB + edge_fade
    @location(2) foam_col: vec4<f32>,
    // (depth, foam_mask, surf_phase_base, shimmer_scale)
    @location(3) anim: vec4<f32>,
    @location(4) fog_f: f32,
};

@vertex
fn vs_main(inp: In) -> Out {
    let t = u_frame.env.x;
    let day = u_frame.env.w;
    let ground_y = inp.info.x;
    let lagoon = inp.info.y;
    let base_depth = max(inp.pos.y - ground_y, 0.0);
    let wave_amp = clamp(base_depth * 0.42, 0.0, 1.0) * (1.0 - lagoon * 0.78);

    var wp = inp.pos;
    let w1 = sin(wp.x * 0.62 - t * 1.95 + wp.z * 0.22) * 0.11;
    let w2 = cos(wp.x * 0.95 - t * 2.55 - wp.z * 0.34) * 0.05;
    wp.y = wp.y + (w1 + w2) * wave_amp;
    let depth = wp.y - ground_y;

    let d_shallow = clamp(depth / 1.55, 0.0, 1.0);
    let d_deep = clamp((depth - 0.95) / 2.4, 0.0, 1.0);
    let shallow_col = mix(vec3<f32>(0.10, 0.62, 0.58), vec3<f32>(0.14, 0.72, 0.68), lagoon);
    let mid_col = vec3<f32>(0.025, 0.36, 0.40);
    let deep_col = vec3<f32>(0.010, 0.13, 0.20);
    var wcol = mix(shallow_col, mid_col, smoothstep(0.0, 1.0, d_shallow));
    wcol = mix(wcol, deep_col, smoothstep(0.0, 1.0, d_deep));

    let sun_lit = max(u_frame.sun_dir.y, 0.0) * 0.55 + 0.45;
    wcol = wcol * (u_frame.sky_color.rgb * 0.72 + u_frame.sun_color.rgb * (0.48 * sun_lit));

    let to_cam = u_frame.cam_pos.xyz - wp;
    let cam_dist = length(to_cam);
    let view_y = clamp(to_cam.y / max(cam_dist, 0.001), 0.0, 1.0);
    let f1 = 1.0 - view_y;
    let fresnel = f1 * f1 * f1 * 0.44;
    wcol = mix(wcol, u_frame.sky_color.rgb * 0.95, fresnel);

    let foam_rgb = mix(vec3<f32>(0.76, 0.86, 0.86), vec3<f32>(1.0, 0.99, 0.95), day)
                 * (u_frame.sky_color.rgb * 0.55 + u_frame.sun_color.rgb * 0.65);

    let base_alpha = mix(0.24, 0.94, smoothstep(0.0, 2.1, depth));
    let edge_fade = smoothstep(-0.01, 0.07, depth);
    let fog_f = smoothstep(46.0, 125.0, cam_dist) * 0.35;
    let surf_phase_base = depth * 6.8 - t * 2.0 + sin(wp.z * 0.32) * 0.7;
    let uv1 = wp.xz * 0.11 + vec2<f32>(-t * 0.045, t * 0.022);
    let uv2 = wp.xz * 0.19 + vec2<f32>(-t * 0.028, -t * 0.035);

    var out: Out;
    out.clip_pos = u_frame.view_proj * vec4<f32>(wp, 1.0);
    out.uvs = vec4<f32>(uv1.x, uv1.y, uv2.x, uv2.y);
    out.water_col = vec4<f32>(wcol, base_alpha);
    out.foam_col = vec4<f32>(foam_rgb, edge_fade);
    out.anim = vec4<f32>(depth, 1.0 - lagoon * 0.82, surf_phase_base, 0.36 * day + 0.08);
    out.fog_f = fog_f;
    return out;
}

fn tone_grade(col: vec3<f32>) -> vec3<f32> {
    let x = max(col, vec3<f32>(0.0));
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let lum = dot(mapped, vec3<f32>(0.299, 0.587, 0.114));
    return clamp(mix(vec3<f32>(lum), mapped, 1.08), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(inp: Out) -> @location(0) vec4<f32> {
    let n1 = textureSample(u_foam_tex, u_foam_smp, inp.uvs.xy);
    let depth = inp.anim.x;
    let foam_mask = inp.anim.y;

    let glint = smoothstep(0.68, 0.96, n1.r) * inp.anim.w;
    var wcol = inp.water_col.rgb + u_frame.sun_color.rgb * glint;

    let foam_noise = n1.b;
    let surf = smoothstep(0.46, 0.96, sin(inp.anim.z + foam_noise * 2.8))
             * (1.0 - smoothstep(0.06, 0.78, depth))
             * smoothstep(0.32, 0.72, foam_noise + 0.14);
    let edge_f = (1.0 - smoothstep(0.0, 0.13, depth)) * smoothstep(0.28, 0.68, foam_noise);
    let foam = clamp(max(surf, edge_f) * foam_mask, 0.0, 0.92);

    wcol = mix(wcol, inp.foam_col.rgb, foam);
    wcol = mix(wcol, u_frame.fog_color.rgb, inp.fog_f);
    let alpha = clamp(max(inp.water_col.a, foam * 0.88) * inp.foam_col.a, 0.0, 0.97);
    return vec4<f32>(tone_grade(wcol), alpha);
}
