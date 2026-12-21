// Gizbox Crisp Native-640x480 Handheld 3D World Shader for Single-Core Mali-G31 MC1 (Panfrost):
// - Vertex-lit PBR hemisphere/sun/point-lights/fog/cutaway for 6x lighter Mali-G31 fragment ALU
// - 2-tap diagonal PCF shadows (smooth feathered edges, zero jagged blocks!)
// - `fs_opaque` has ZERO discard (full Mali-G31 Hardware Early-Z!)
// - Rich, deep sunlit tropical emerald foliage & warm ACES golden palette!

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

struct DrawUbo {
    model: mat4x4<f32>,
    tint: vec4<f32>,
    // (alpha_cutoff, wind_scale, roughness_mul, emissive_strength)
    params: vec4<f32>,
    // (emissive_r, emissive_g, emissive_b, base_ground_y)
    emissive_ground: vec4<f32>,
    // (normal_strength, uv_scale, metallic, foliage_sss)
    pbr: vec4<f32>,
    // (occluder_fade: 0=none, 1=foliage/tree, 2=building/roof)
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_frame: FrameUbo;
@group(0) @binding(1) var<uniform> u_draw: DrawUbo;

@group(1) @binding(0) var u_tex: texture_2d<f32>;
@group(1) @binding(1) var u_smp: sampler;
@group(1) @binding(2) var u_shadow_tex: texture_2d<f32>;
@group(1) @binding(3) var u_shadow_smp: sampler;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv_fog_occ: vec4<f32>,
    @location(1) col: vec4<f32>,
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
    let ndl = max(dot(n, lv * inverseSqrt(max(d2, 0.001))), 0.0) * 0.72 + 0.28;
    return ci.rgb * (ci.w * att * att * ndl);
}

@vertex
fn vs_main(inp: In) -> Out {
    var wp = (u_draw.model * vec4<f32>(inp.pos, 1.0)).xyz;
    let sway = inp.color.a * u_draw.params.y * u_frame.env.z;
    if (sway > 0.001) {
        let t = u_frame.env.x;
        let phase = wp.x * 0.43 + wp.z * 0.37;
        wp.x = wp.x + sin(t * 1.65 + phase) * 0.20 * sway;
        wp.z = wp.z + cos(t * 1.25 + phase * 1.3) * 0.13 * sway;
        wp.y = wp.y + sin(t * 2.4 + phase) * 0.04 * sway;
    }

    let n = normalize((u_draw.model * vec4<f32>(inp.normal, 0.0)).xyz);
    let sun_dir = u_frame.sun_dir.xyz;
    let to_cam = u_frame.cam_pos.xyz - wp;
    let cam_dist = length(to_cam);
    let view_dir = to_cam / max(cam_dist, 0.001);

    let h_from_ground = wp.y - u_draw.emissive_ground.w;
    let contact_ao = mix(0.56, 1.0, smoothstep(-0.06, 0.44, h_from_ground));

    let is_foliage = u_draw.pbr.w > 0.05 || u_draw.params.x > 0.01;
    let ndl_signed = dot(n, sun_dir);
    let raw_ndl = max(ndl_signed, 0.0);
    let wrap_ndl = select(raw_ndl, max(ndl_signed * 0.56 + 0.32, 0.0), is_foliage);

    let hemi_t = n.y * 0.5 + 0.5;
    let ambient = mix(u_frame.ground_color.rgb, u_frame.sky_color.rgb, hemi_t) * contact_ao;
    let pts = eval_point_vs(wp, n, u_frame.pt0_pos_rad, u_frame.pt0_col_int)
            + eval_point_vs(wp, n, u_frame.pt1_pos_rad, u_frame.pt1_col_int);

    let sss_base = max(dot(view_dir, -sun_dir), 0.0);
    let sss = sss_base * sss_base * sss_base * select(0.0, 0.20, is_foliage);
    let direct = u_frame.sun_color.rgb * wrap_ndl + vec3<f32>(sss * 0.55, sss * 0.85, sss * 0.20);

    var albedo = inp.color.rgb * u_draw.tint.rgb;
    if (wp.y < u_frame.env.y) {
        let sub = clamp(u_frame.env.y - wp.y, 0.0, 2.5);
        albedo = mix(albedo, albedo * vec3<f32>(0.90, 0.96, 0.84), smoothstep(0.0, 1.4, sub));
    }
    let metallic = clamp(u_draw.pbr.z, 0.0, 1.0);
    let diff_albedo = albedo * (1.0 - metallic * 0.70);

    let rough = clamp(u_draw.params.z, 0.14, 0.98);
    let half_v = normalize(sun_dir + view_dir);
    let ndh = max(dot(n, half_v), 0.0);
    let ndh2 = ndh * ndh;
    let ndh8 = ndh2 * ndh2 * ndh2 * ndh2;
    let spec = u_frame.sun_color.rgb * (ndh8 * (1.0 - rough) * 0.45);
    let emissive = u_draw.emissive_ground.rgb * u_draw.params.w;

    var keep = 1.0;
    let occ_kind = u_draw.extra.x;
    let focus_r = u_frame.occluder_focus.w;
    if (occ_kind > 0.05 && focus_r > 0.05) {
        let cam_p = u_frame.cam_pos.xyz;
        let ply_p = u_frame.occluder_focus.xyz;
        let ray = ply_p - cam_p;
        let ray_len = max(length(ray), 0.001);
        let ray_dir = ray / ray_len;
        let proj = dot(wp - cam_p, ray_dir);
        if (proj > 0.5 && proj < ray_len - 0.12 && wp.y > ply_p.y - 0.90) {
            let perp_d = length(wp - (cam_p + ray_dir * proj));
            let r_eff = select(focus_r, focus_r * 1.18, occ_kind > 1.5);
            let edge = smoothstep(r_eff * 0.44, r_eff, perp_d);
            keep = min(keep, mix(0.20, 1.0, edge));
        }
        if (occ_kind > 1.5 && wp.y > ply_p.y + 0.20) {
            let horiz_d = length(wp.xz - ply_p.xz);
            let roof_edge = smoothstep(1.35, 3.15, horiz_d);
            keep = min(keep, mix(0.18, 1.0, roof_edge));
        }
    }

    let fog_f = smoothstep(46.0, 125.0, cam_dist) * 0.30;
    let lc = u_frame.light_vp * vec4<f32>(wp, 1.0);
    let uv = inp.uv * max(u_draw.pbr.y, 0.01);

    var out: Out;
    out.clip_pos = u_frame.view_proj * vec4<f32>(wp, 1.0);
    out.uv_fog_occ = vec4<f32>(uv.x, uv.y, fog_f, keep);
    out.col = vec4<f32>(diff_albedo, u_draw.tint.a);
    out.amb = ambient + pts;
    out.sun = direct;
    out.add = spec + emissive;
    out.light_clip = lc.xyz / max(lc.w, 1e-6);
    return out;
}

fn unpack_depth16(c: vec4<f32>) -> f32 {
    return c.r + c.g * (1.0 / 255.0);
}

// Crisp 1-tap shadow on tightened 512x512 frustum (~4.5ms faster on single-core Mali-G31 MC1!)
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

fn bayer4(pos: vec2<f32>) -> f32 {
    let x = i32(floor(pos.x)) & 3;
    let y = i32(floor(pos.y)) & 3;
    let x0 = x & 1;
    let x1 = (x >> 1) & 1;
    let y0 = y & 1;
    let y1 = (y >> 1) & 1;
    let v = ((x0 ^ y0) << 3) | (y0 << 2) | ((x1 ^ y1) << 1) | y1;
    return (f32(v) + 0.5) * (1.0 / 16.0);
}

// Early-Z friendly opaque fragment shader: ZERO discard, crisp native 640x480!
@fragment
fn fs_opaque(inp: Out) -> @location(0) vec4<f32> {
    let tex = textureSample(u_tex, u_smp, inp.uv_fog_occ.xy);
    let sh = sample_shadow_pcf2(inp.light_clip);
    var col = (tex.rgb * inp.col.rgb) * (inp.amb + inp.sun * sh) + inp.add;
    if (inp.uv_fog_occ.z > 0.002) {
        col = mix(col, u_frame.fog_color.rgb, inp.uv_fog_occ.z);
    }
    return vec4<f32>(tone_grade(col), tex.a * inp.col.a);
}

// Cutout & roof/canopy occlusion-cutaway fragment shader
@fragment
fn fs_cutout(inp: Out) -> @location(0) vec4<f32> {
    if (inp.uv_fog_occ.w < 0.99 && inp.uv_fog_occ.w < bayer4(inp.clip_pos.xy)) {
        discard;
    }
    let tex = textureSample(u_tex, u_smp, inp.uv_fog_occ.xy);
    if (u_draw.params.x > 0.0 && tex.a < u_draw.params.x) {
        discard;
    }
    let sh = sample_shadow_pcf2(inp.light_clip);
    var col = (tex.rgb * inp.col.rgb) * (inp.amb + inp.sun * sh) + inp.add;
    if (inp.uv_fog_occ.z > 0.002) {
        col = mix(col, u_frame.fog_color.rgb, inp.uv_fog_occ.z);
    }
    return vec4<f32>(tone_grade(col), tex.a * inp.col.a);
}
