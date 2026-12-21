// Gizbox PBR 3D World Shader: Albedo + Cotangent-Frame Tangent-Space Normal Map + Packed Roughness,
// 5-tap PCF Directional Shadow Map, Foliage Subsurface Backlight, Wind Sway, Contact AO & Campfire Point Lights.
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
    // (player_x, player_y + 1.05, player_z, cutaway_radius)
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
    // (occluder_fade: 0=none, 1=foliage/tree, 2=building/roof; y,z,w unused)
    extra: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_frame: FrameUbo;
@group(0) @binding(1) var<uniform> u_draw: DrawUbo;

@group(1) @binding(0) var u_tex: texture_2d<f32>;
@group(1) @binding(1) var u_smp: sampler;
@group(1) @binding(2) var u_norm_tex: texture_2d<f32>;
@group(1) @binding(3) var u_norm_smp: sampler;
@group(1) @binding(4) var u_shadow_tex: texture_2d<f32>;
@group(1) @binding(5) var u_shadow_smp: sampler;

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) light_clip: vec3<f32>,
};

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
    let wn = normalize((u_draw.model * vec4<f32>(inp.normal, 0.0)).xyz);
    let lc = u_frame.light_vp * vec4<f32>(wp, 1.0);
    var out: Out;
    out.clip_pos = u_frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.world_n = wn;
    out.uv = inp.uv * max(u_draw.pbr.y, 0.01);
    out.color = inp.color;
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

// Screen-space cotangent frame perturbation for real Normal Maps on ANY glTF or procedural mesh!
fn perturb_normal(n: vec3<f32>, wp: vec3<f32>, uv: vec2<f32>, map_n_raw: vec3<f32>, strength: f32) -> vec3<f32> {
    if (strength <= 0.001) {
        return n;
    }
    let dp1 = dpdx(wp);
    let dp2 = dpdy(wp);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let invmax = inverseSqrt(max(max(dot(t, t), dot(b, b)), 1e-8));
    var mn = map_n_raw * 2.0 - vec3<f32>(1.0);
    mn.x = mn.x * strength;
    mn.y = mn.y * strength;
    let world_pert = t * (invmax * mn.x) + b * (invmax * mn.y) + n * max(mn.z, 0.15);
    return normalize(world_pert);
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
    let ndl = max(dot(n, lv / max(dist, 0.001)), 0.0) * 0.78 + 0.22;
    return ci.rgb * (ci.w * att * att * ndl);
}

fn tone_grade(col: vec3<f32>) -> vec3<f32> {
    let x = max(col, vec3<f32>(0.0));
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let lum = dot(mapped, vec3<f32>(0.299, 0.587, 0.114));
    return clamp(mix(vec3<f32>(lum), mapped, 1.06), vec3<f32>(0.0), vec3<f32>(1.0));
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

@fragment
fn fs_main(inp: Out, @builtin(front_facing) front_face: bool) -> @location(0) vec4<f32> {
    let wp = inp.world_pos;

    // Camera-to-player occlusion cutaway: fade obstructing tree canopies, palm fronds & cottage roofs
    // into a crisp translucent see-through veil whenever the Little Hunter walks under or behind them!
    let occ_kind = u_draw.extra.x;
    let focus_r = u_frame.occluder_focus.w;
    if (occ_kind > 0.05 && focus_r > 0.05) {
        let cam_p = u_frame.cam_pos.xyz;
        let ply_p = u_frame.occluder_focus.xyz;
        let ray = ply_p - cam_p;
        let ray_len = max(length(ray), 0.001);
        let ray_dir = ray / ray_len;
        let to_frag = wp - cam_p;
        let proj = dot(to_frag, ray_dir);
        var keep = 1.0;
        if (proj > 0.5 && proj < ray_len - 0.12 && wp.y > ply_p.y - 0.90) {
            let closest = cam_p + ray_dir * proj;
            let perp_d = length(wp - closest);
            let r_eff = select(focus_r, focus_r * 1.18, occ_kind > 1.5);
            let edge = smoothstep(r_eff * 0.44, r_eff, perp_d);
            keep = min(keep, mix(0.20, 1.0, edge));
        }
        // For cottage/tent roofs (`occ_kind > 1.5`), also softly open overhead roof when player steps directly underneath!
        if (occ_kind > 1.5 && wp.y > ply_p.y + 0.20) {
            let horiz_d = length(wp.xz - ply_p.xz);
            let roof_edge = smoothstep(1.35, 3.15, horiz_d);
            keep = min(keep, mix(0.18, 1.0, roof_edge));
        }
        if (keep < 0.99 && keep < bayer4(inp.clip_pos.xy)) {
            discard;
        }
    }

    let tex = textureSample(u_tex, u_smp, inp.uv);
    if (u_draw.params.x > 0.0 && tex.a < u_draw.params.x) {
        discard;
    }
    let norm_rough = textureSample(u_norm_tex, u_norm_smp, inp.uv);

    let n_geo_raw = normalize(inp.world_n);
    let n_geo = select(-n_geo_raw, n_geo_raw, front_face);
    let n = perturb_normal(n_geo, wp, inp.uv, norm_rough.rgb, u_draw.pbr.x);

    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.cam_pos.xyz - wp);

    // Ground-contact AO darkening right where embedded objects enter sand/grass
    let h_from_ground = wp.y - u_draw.emissive_ground.w;
    let contact_ao = mix(0.56, 1.0, smoothstep(-0.06, 0.44, h_from_ground));

    let is_foliage = u_draw.pbr.w > 0.05 || u_draw.params.x > 0.01;
    let raw_ndl = max(dot(n, sun_dir), 0.0);
    let wrap_ndl = select(raw_ndl, max(dot(n, sun_dir) * 0.62 + 0.38, 0.0), is_foliage);
    let shadow = sample_shadow(inp.light_clip, max(dot(n_geo, sun_dir), 0.0));

    let hemi_t = n.y * 0.5 + 0.5;
    let ambient = mix(u_frame.ground_color.rgb, u_frame.sky_color.rgb, hemi_t) * contact_ao;
    let direct = u_frame.sun_color.rgb * (wrap_ndl * shadow);

    // Warm foliage subsurface glow + subtle Fresnel sky rim
    let sss = pow(max(dot(view_dir, -sun_dir), 0.0), 2.5) * select(0.0, 0.32, is_foliage) * shadow;
    let ndv = max(dot(n, view_dir), 0.0);
    let rough = clamp(norm_rough.a * u_draw.params.z, 0.10, 0.98);
    let metallic = clamp(u_draw.pbr.z, 0.0, 1.0);

    var albedo = tex.rgb * inp.color.rgb * u_draw.tint.rgb;
    if (wp.y < u_frame.env.y) {
        let sub = clamp(u_frame.env.y - wp.y, 0.0, 2.5);
        albedo = mix(albedo, albedo * vec3<f32>(0.90, 0.96, 0.84), smoothstep(0.0, 1.4, sub));
    }

    // Crisp micro-facet Blinn-Phong specular driven by real Roughness map & metallic factor
    let half_v = normalize(sun_dir + view_dir);
    let shin = mix(96.0, 8.0, rough * rough);
    let f0 = mix(vec3<f32>(0.045), albedo, metallic);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - ndv, 4.0);
    let spec = u_frame.sun_color.rgb * fresnel * (pow(max(dot(n, half_v), 0.0), shin) * (1.2 - rough * 0.9) * shadow);
    let sky_rim = u_frame.sky_color.rgb * fresnel * ((1.0 - rough * 0.65) * 0.45 * contact_ao);

    let pts = eval_point_light(wp, n, u_frame.pt0_pos_rad, u_frame.pt0_col_int)
            + eval_point_light(wp, n, u_frame.pt1_pos_rad, u_frame.pt1_col_int);

    let diff_albedo = albedo * (1.0 - metallic * 0.72);
    let emissive = u_draw.emissive_ground.rgb * u_draw.params.w;
    var col = diff_albedo * (ambient + direct + pts + vec3<f32>(sss * 0.7, sss, sss * 0.25)) + spec + sky_rim + emissive;

    let cam_dist = length(u_frame.cam_pos.xyz - wp);
    let fog_f = smoothstep(46.0, 125.0, cam_dist) * 0.30;
    col = mix(col, u_frame.fog_color.rgb, fog_f);

    return vec4<f32>(tone_grade(col), tex.a * u_draw.tint.a);
}
