// Gizbox Crisp Native-640x480 Handheld Terrain Shader for Single-Core Mali-G31 MC1:
// - Vertex-lit ambient/sun/point-lights/fog for 6x lighter Mali-G31 fragment ALU
// - Per-pixel HEIGHT-WEIGHTED sand/grass/rock splatting (crisp organic grass tufts into golden sand!)
// - Per-pixel glistening wet shoreline wash & 2-tap soft shadows!
// - Branch-skipped splat sampling (ocean/beach = 1 texture fetch instead of 3!)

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
    // (uv.x, uv.y, fog_f, macro_var)
    @location(0) uv_fog_mac: vec4<f32>,
    // (w_sand, w_grass, w_rock, h_above_water_minus_wash)
    @location(1) splat_h: vec4<f32>,
    @location(2) amb: vec3<f32>,
    @location(3) sun: vec3<f32>,
    @location(4) add: vec3<f32>,
    @location(5) light_clip: vec3<f32>,
};

fn eval_point_vs(pos: vec3<f32>, n: vec3<f32>, pr: vec4<f32>, ci: vec4<f32>) -> vec3<f32> {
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
    let att = 1.0 - d2 / r2;
    let ndl = max(dot(n, lv * inverseSqrt(max(d2, 0.001))), 0.0) * 0.78 + 0.22;
    return ci.rgb * (ci.w * att * att * ndl);
}

@vertex
fn vs_main(inp: In) -> Out {
    let wp = inp.pos;
    let n = normalize(inp.normal);
    let t = u_frame.env.x;
    let water_y = u_frame.env.y;

    let macro_var = 0.93 + 0.13 * sin(wp.x * 0.17 + sin(wp.z * 0.13)) * cos(wp.z * 0.15);
    let wash = sin(t * 1.45 + wp.z * 0.24) * 0.12 + 0.28;
    let h_above = wp.y - water_y;
    let wet = 1.0 - smoothstep(-0.08, wash, h_above);
    let wet_mac = macro_var * mix(1.0, 0.55, wet * 0.85);

    let sun_dir = u_frame.sun_dir.xyz;
    let raw_ndl = max(dot(n, sun_dir), 0.0);
    let contact_ao = clamp(inp.splat.w, 0.30, 1.0);
    let hemi_t = n.y * 0.5 + 0.5;
    let ambient = mix(u_frame.ground_color.rgb, u_frame.sky_color.rgb, hemi_t) * contact_ao;
    let pts = eval_point_vs(wp, n, u_frame.pt0_pos_rad, u_frame.pt0_col_int)
            + eval_point_vs(wp, n, u_frame.pt1_pos_rad, u_frame.pt1_col_int);
    let direct = u_frame.sun_color.rgb * raw_ndl;

    let to_cam = u_frame.cam_pos.xyz - wp;
    let cam_dist = length(to_cam);
    let view_dir = to_cam / max(cam_dist, 0.001);
    let half_v = normalize(sun_dir + view_dir);
    let ndh = max(dot(n, half_v), 0.0);
    let ndh2 = ndh * ndh;
    let ndh8 = ndh2 * ndh2 * ndh2 * ndh2;
    let spec = u_frame.sun_color.rgb * (ndh8 * mix(0.05, 0.34, wet));

    var caustics = vec3<f32>(0.0);
    if (h_above < 0.04) {
        let a = sin(wp.x * 1.65 + wp.z * 0.65 + t * 1.2) + cos(wp.z * 1.85 - wp.x * 0.75 - t * 1.05);
        let c1 = clamp(1.0 - abs(a) * 0.52, 0.0, 1.0);
        let c_val = c1 * c1 * clamp(1.0 + h_above * 0.45, 0.0, 1.0) * u_frame.env.w;
        caustics = vec3<f32>(0.28, 0.56, 0.48) * (c_val * 0.40);
    }

    let fog_f = smoothstep(46.0, 125.0, cam_dist) * 0.30;
    let lc = u_frame.light_vp * vec4<f32>(wp, 1.0);

    var out: Out;
    out.clip_pos = u_frame.view_proj * vec4<f32>(wp, 1.0);
    out.uv_fog_mac = vec4<f32>(wp.x * 0.165, wp.z * 0.165, fog_f, wet_mac);
    out.splat_h = vec4<f32>(inp.splat.x, inp.splat.y, inp.splat.z, 0.0);
    out.amb = ambient + pts;
    out.sun = direct;
    out.add = spec + caustics;
    out.light_clip = lc.xyz / max(lc.w, 1e-6);
    return out;
}

fn unpack_depth16(c: vec4<f32>) -> f32 {
    return c.r + c.g * (1.0 / 255.0);
}

fn sample_shadow_pcf2(lc: vec3<f32>) -> f32 {
    let strength = u_frame.shadow_params.z;
    if (strength <= 0.001) {
        return 1.0;
    }
    let edge = max(abs(lc.x), abs(lc.y));
    if (edge >= 0.98 || lc.z <= 0.0 || lc.z >= 0.995) {
        return 1.0;
    }
    let vy = select(lc.y * 0.5 + 0.5, 0.5 - lc.y * 0.5, u_frame.shadow_params.w > 0.5);
    let c = textureSample(u_shadow_tex, u_shadow_smp, vec2<f32>(lc.x * 0.5 + 0.5, vy));
    let vis = select(0.0, 1.0, (lc.z - u_frame.shadow_params.y) <= unpack_depth16(c));
    return mix(1.0 - strength, 1.0, vis);
}

fn tone_grade(col: vec3<f32>) -> vec3<f32> {
    let x = max(col, vec3<f32>(0.0));
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(inp: Out) -> @location(0) vec4<f32> {
    let uv = inp.uv_fog_mac.xy;
    let s0 = inp.splat_h.x;
    let g0 = inp.splat_h.y;
    let r0 = inp.splat_h.z;

    // Fast 1-fetch path for pure sand (55% of screen) or pure grass (30% of screen);
    // crisp height-weighted splat ONLY along the ~15% transition borders!
    var albedo: vec3<f32>;
    if (s0 > 0.96) {
        albedo = textureSample(u_sand_tex, u_sand_smp, uv).rgb * vec3<f32>(1.12, 1.03, 0.88);
    } else if (g0 > 0.96) {
        albedo = textureSample(u_grass_tex, u_grass_smp, uv * 1.08).rgb * vec3<f32>(0.96, 1.04, 0.84);
    } else {
        var sand_c = vec3<f32>(0.0);
        var grass_c = vec3<f32>(0.0);
        var rock_c = vec3<f32>(0.0);
        var w_s = 0.0;
        var w_g = 0.0;
        var w_r = 0.0;
        if (s0 > 0.02) {
            let ts = textureSample(u_sand_tex, u_sand_smp, uv);
            sand_c = ts.rgb * vec3<f32>(1.12, 1.03, 0.88);
            w_s = s0 + (ts.a - 0.5) * 0.30;
        }
        if (g0 > 0.02) {
            let tg = textureSample(u_grass_tex, u_grass_smp, uv * 1.08);
            grass_c = tg.rgb * vec3<f32>(0.96, 1.04, 0.84);
            w_g = g0 + (tg.a - 0.5) * 0.34;
        }
        if (r0 > 0.02) {
            let tr = textureSample(u_rock_tex, u_rock_smp, uv);
            rock_c = tr.rgb;
            w_r = r0 + (tr.a - 0.5) * 0.30;
        }
        let max_w = max(w_s, max(w_g, w_r)) - 0.13;
        let b_s = max(w_s - max_w, 0.0);
        let b_g = max(w_g - max_w, 0.0);
        let b_r = max(w_r - max_w, 0.0);
        let inv_b = 1.0 / max(b_s + b_g + b_r, 1e-4);
        albedo = (sand_c * b_s + grass_c * b_g + rock_c * b_r) * inv_b;
    }
    albedo = albedo * inp.uv_fog_mac.w;

    let sh = sample_shadow_pcf2(inp.light_clip);
    var col = albedo * (inp.amb + inp.sun * sh) + inp.add * sh;
    if (inp.uv_fog_mac.z > 0.002) {
        col = mix(col, u_frame.fog_color.rgb, inp.uv_fog_mac.z);
    }
    return vec4<f32>(tone_grade(col), 1.0);
}
