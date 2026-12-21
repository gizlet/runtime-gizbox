// Gizbox 4-channel PBR splatted heightfield terrain with real scanned sand/grass/rock textures,
// derivative micro-normal relief, live wet shoreline wash, underwater caustics, 5-tap PCF Shadow Map & campfire light.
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

@group(1) @binding(0) var u_sand_tex: texture_2d<f32>;
@group(1) @binding(1) var u_sand_smp: sampler;
@group(1) @binding(2) var u_grass_tex: texture_2d<f32>;
@group(1) @binding(3) var u_grass_smp: sampler;
@group(1) @binding(4) var u_rock_tex: texture_2d<f32>;
@group(1) @binding(5) var u_rock_smp: sampler;
@group(1) @binding(6) var u_shadow_tex: texture_2d<f32>;
@group(1) @binding(7) var u_shadow_smp: sampler;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) splat: vec4<f32>,
};

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) splat: vec4<f32>,
    @location(4) light_clip: vec3<f32>,
};

@vertex
fn vs_main(inp: In) -> Out {
    var out: Out;
    let wp = vec4<f32>(inp.pos, 1.0);
    out.clip_pos = u_frame.view_proj * wp;
    out.world_pos = inp.pos;
    out.world_n = inp.normal;
    out.uv = inp.uv;
    out.splat = inp.splat;
    let lc = u_frame.light_vp * wp;
    out.light_clip = lc.xyz / max(lc.w, 1e-6);
    return out;
}

fn unpack_depth16(c: vec4<f32>) -> f32 {
    return c.r + c.g * (1.0 / 255.0);
}

fn sample_shadow(lc: vec3<f32>, ndl: f32) -> f32 {
    let strength = u_frame.shadow_params.z;
    if (strength <= 0.001) {
        return 1.0;
    }
    let edge = max(abs(lc.x), abs(lc.y));
    if (edge >= 0.99 || lc.z <= 0.0 || lc.z >= 0.995) {
        return 1.0;
    }
    let vy = select(lc.y * 0.5 + 0.5, 0.5 - lc.y * 0.5, u_frame.shadow_params.w > 0.5);
    let uv = vec2<f32>(lc.x * 0.5 + 0.5, vy);
    let o = u_frame.shadow_params.x * 1.15;
    let bias = u_frame.shadow_params.y * (1.0 + (1.0 - ndl) * 1.45);
    let cur = lc.z - bias;
    var lit = 0.0;
    lit = lit + select(0.0, 1.0, cur <= unpack_depth16(textureSample(u_shadow_tex, u_shadow_smp, uv)));
    lit = lit + select(0.0, 1.0, cur <= unpack_depth16(textureSample(u_shadow_tex, u_shadow_smp, uv + vec2<f32>(-o, -o))));
    lit = lit + select(0.0, 1.0, cur <= unpack_depth16(textureSample(u_shadow_tex, u_shadow_smp, uv + vec2<f32>(o, -o))));
    lit = lit + select(0.0, 1.0, cur <= unpack_depth16(textureSample(u_shadow_tex, u_shadow_smp, uv + vec2<f32>(-o, o))));
    lit = lit + select(0.0, 1.0, cur <= unpack_depth16(textureSample(u_shadow_tex, u_shadow_smp, uv + vec2<f32>(o, o))));
    let vis = lit * 0.2;
    let fade = 1.0 - smoothstep(0.84, 0.98, edge);
    return mix(1.0, mix(1.0 - strength, 1.0, vis), fade);
}

fn eval_point_light(pos: vec3<f32>, n: vec3<f32>, pr: vec4<f32>, ci: vec4<f32>) -> vec3<f32> {
    if (ci.w <= 0.001) {
        return vec3<f32>(0.0);
    }
    let lv = pr.xyz - pos;
    let rad = max(pr.w, 0.5);
    let d2 = dot(lv, lv);
    let r2 = rad * rad;
    if (d2 >= r2) {
        return vec3<f32>(0.0);
    }
    let dist = sqrt(d2);
    let att = 1.0 - dist / rad;
    let ndl = max(dot(n, lv / max(dist, 0.001)), 0.0) * 0.8 + 0.2;
    return ci.rgb * (ci.w * att * att * ndl);
}

fn caustic_pattern(p: vec2<f32>, t: f32) -> f32 {
    let a = sin(p.x * 2.1 + t * 1.2 + sin(p.y * 1.7 - t * 0.9));
    let b = cos(p.y * 2.3 - t * 1.05 + cos(p.x * 1.8 + t * 0.85));
    let c = abs(a + b);
    return pow(clamp(1.0 - c * 0.55, 0.0, 1.0), 3.0);
}

fn tone_grade(col: vec3<f32>) -> vec3<f32> {
    let x = max(col, vec3<f32>(0.0));
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let lum = dot(mapped, vec3<f32>(0.299, 0.587, 0.114));
    return clamp(mix(vec3<f32>(lum), mapped, 1.06), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(inp: Out) -> @location(0) vec4<f32> {
    let wp = inp.world_pos;
    let t = u_frame.env.x;
    let water_y = u_frame.env.y;

    // Dual-scale real scanned PBR textures eliminate any visible tiling pattern
    let uv_s = wp.xz * 0.17;
    let uv_s2 = wp.xz * 0.055 + vec2<f32>(0.37, 0.61);
    let sand_hi = textureSample(u_sand_tex, u_sand_smp, uv_s);
    let sand_lo = textureSample(u_sand_tex, u_sand_smp, uv_s2);
    // Warm sunlit golden honey-sand grade matching Style-1 beach
    let sand_col = mix(sand_hi.rgb, sand_lo.rgb, 0.36) * vec3<f32>(1.12, 1.03, 0.88);

    let uv_g = wp.xz * 0.18;
    let uv_g2 = wp.xz * 0.062 + vec2<f32>(0.19, 0.83);
    let grass_hi = textureSample(u_grass_tex, u_grass_smp, uv_g);
    let grass_lo = textureSample(u_grass_tex, u_grass_smp, uv_g2);
    let grass_col = mix(grass_hi.rgb, grass_lo.rgb, 0.36) * vec3<f32>(0.96, 1.04, 0.84);

    let uv_r = wp.xz * 0.16;
    let rock_s = textureSample(u_rock_tex, u_rock_smp, uv_r);

    let w_sand = max(inp.splat.x, 0.0) + (sand_hi.a - 0.5) * 0.32;
    let w_grass = max(inp.splat.y, 0.0) + (grass_hi.a - 0.5) * 0.36;
    let w_rock = max(inp.splat.z, 0.0) + (rock_s.a - 0.5) * 0.32;
    let max_w = max(w_sand, max(w_grass, w_rock)) - 0.12;
    let b_s = max(w_sand - max_w, 0.0);
    let b_g = max(w_grass - max_w, 0.0);
    let b_r = max(w_rock - max_w, 0.0);
    let sum_b = max(b_s + b_g + b_r, 1e-4);

    var albedo = (sand_col * b_s + grass_col * b_g + rock_s.rgb * b_r) / sum_b;
    let micro_h = (sand_hi.a * b_s + grass_hi.a * b_g + rock_s.a * b_r) / sum_b;

    let macro_var = 0.92 + 0.15 * sin(wp.x * 0.17 + sin(wp.z * 0.13)) * cos(wp.z * 0.15);
    albedo = albedo * macro_var;

    // Rhythmic wet shoreline sand darkening & glossy sheen
    let wash = sin(t * 1.45 + wp.z * 0.24) * 0.12 + 0.28;
    let h_above = wp.y - water_y;
    let wet = 1.0 - smoothstep(-0.08, wash, h_above);
    albedo = mix(albedo, albedo * vec3<f32>(0.54, 0.56, 0.52), wet * 0.85);

    // Crisp screen-space derivative micro-normal from real photographed texture height!
    let n0 = normalize(inp.world_n);
    let dhx = dpdx(micro_h);
    let dhy = dpdy(micro_h);
    let dp1 = dpdx(wp);
    let dp2 = dpdy(wp);
    let relief = clamp((dp1 * dhx + dp2 * dhy) * 5.5, vec3<f32>(-0.35), vec3<f32>(0.35));
    let n = normalize(n0 - relief);

    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let raw_ndl = max(dot(n, sun_dir), 0.0);
    let shadow = sample_shadow(inp.light_clip, max(dot(n0, sun_dir), 0.0));
    let contact_ao = clamp(inp.splat.w, 0.30, 1.0);

    let hemi_t = n.y * 0.5 + 0.5;
    let ambient = mix(u_frame.ground_color.rgb, u_frame.sky_color.rgb, hemi_t) * contact_ao;
    let direct = u_frame.sun_color.rgb * (raw_ndl * shadow);

    let view_dir = normalize(u_frame.cam_pos.xyz - wp);
    let half_v = normalize(sun_dir + view_dir);
    let spec_pow = mix(18.0, 56.0, wet);
    let spec_str = mix(0.05, 0.36, wet);
    let spec = u_frame.sun_color.rgb * (pow(max(dot(n, half_v), 0.0), spec_pow) * spec_str * shadow);

    var caustics = vec3<f32>(0.0);
    if (h_above < 0.02) {
        let sub_depth = clamp(-h_above, 0.0, 3.0);
        let c_val = caustic_pattern(wp.xz * 1.15, t) * exp(-sub_depth * 0.72) * u_frame.env.w;
        caustics = vec3<f32>(0.30, 0.58, 0.50) * (c_val * 0.58 * shadow);
    }

    let pts = eval_point_light(wp, n, u_frame.pt0_pos_rad, u_frame.pt0_col_int)
            + eval_point_light(wp, n, u_frame.pt1_pos_rad, u_frame.pt1_col_int);

    var col = albedo * (ambient + direct + pts) + spec + caustics;

    let cam_dist = length(u_frame.cam_pos.xyz - wp);
    let fog_f = smoothstep(46.0, 125.0, cam_dist) * 0.30;
    col = mix(col, u_frame.fog_color.rgb, fog_f);

    return vec4<f32>(tone_grade(col), 1.0);
}
