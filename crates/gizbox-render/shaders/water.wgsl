// Gizbox real-time animated tropical ocean & lagoon water shader:
// rolling swells, Beer-Lambert turquoise-to-deep-teal depth absorption, animated lacy shoreline surf foam,
// Fresnel reflection, and sunlit wave-crest sparkles.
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
    // (ground_y, lagoon_factor, 0.0, 0.0)
    @location(1) info: vec4<f32>,
};

struct Out {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) info: vec4<f32>,
};

@vertex
fn vs_main(inp: In) -> Out {
    let t = u_frame.env.x;
    let ground_y = inp.info.x;
    let lagoon = inp.info.y;
    let base_depth = max(inp.pos.y - ground_y, 0.0);
    let wave_amp = clamp(base_depth * 0.42, 0.0, 1.0) * (1.0 - lagoon * 0.78);

    var wp = inp.pos;
    // Ocean waves roll steadily eastward (+X) toward the golden beach!
    let w1 = sin(wp.x * 0.62 - t * 1.95 + wp.z * 0.22) * 0.11;
    let w2 = cos(wp.x * 0.95 - t * 2.55 - wp.z * 0.34) * 0.05;
    let w3 = sin(wp.z * 0.78 + t * 1.4) * 0.03;
    wp.y = wp.y + (w1 + w2 + w3) * wave_amp;

    var out: Out;
    out.clip_pos = u_frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.info = vec4<f32>(wp.y - ground_y, lagoon, w1 + w2, 0.0);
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
    let wp = inp.world_pos;
    let t = u_frame.env.x;
    let depth = inp.info.x;
    let lagoon = inp.info.y;
    let day = u_frame.env.w;

    if (depth < -0.04) {
        discard;
    }

    // Two opposing scrolling ripple sheets from seamless organic noise texture
    let uv1 = wp.xz * 0.11 + vec2<f32>(-t * 0.045, t * 0.022);
    let uv2 = wp.xz * 0.19 + vec2<f32>(-t * 0.028, -t * 0.035);
    let n1 = textureSample(u_foam_tex, u_foam_smp, uv1);
    let n2 = textureSample(u_foam_tex, u_foam_smp, uv2);

    // Analytic capillary wave normal perturbation
    let nx = (n1.r - 0.5) * 0.42 + (n2.g - 0.5) * 0.30 + cos(wp.x * 0.72 - t * 2.1 + wp.z * 0.24) * 0.18 * (1.0 - lagoon * 0.7);
    let nz = (n1.g - 0.5) * 0.36 - (n2.r - 0.5) * 0.28;
    let n = normalize(vec3<f32>(nx, 1.0, nz));

    let sun_dir = normalize(u_frame.sun_dir.xyz);
    let view_dir = normalize(u_frame.cam_pos.xyz - wp);
    let half_v = normalize(sun_dir + view_dir);

    // Rich tropical reef Beer-Lambert color gradient: luminous turquoise shallows -> deep emerald-teal
    let d_shallow = clamp(depth / 1.55, 0.0, 1.0);
    let d_deep = clamp((depth - 0.95) / 2.4, 0.0, 1.0);
    let shallow_col = mix(vec3<f32>(0.10, 0.62, 0.58), vec3<f32>(0.14, 0.72, 0.68), lagoon);
    let mid_col = vec3<f32>(0.025, 0.36, 0.40);
    let deep_col = vec3<f32>(0.010, 0.13, 0.20);
    var water_col = mix(shallow_col, mid_col, smoothstep(0.0, 1.0, d_shallow));
    water_col = mix(water_col, deep_col, smoothstep(0.0, 1.0, d_deep));

    // Scale water luminance naturally with day/dusk/night sunlight
    let sun_lit = max(dot(n, sun_dir), 0.0) * 0.55 + 0.45;
    water_col = water_col * (u_frame.sky_color.rgb * 0.72 + u_frame.sun_color.rgb * (0.48 * sun_lit));

    // Fresnel sky reflection & crisp shimmering sun glints
    let ndv = max(dot(n, view_dir), 0.0);
    let fresnel = pow(1.0 - ndv, 3.6) * 0.48;
    water_col = mix(water_col, u_frame.sky_color.rgb * 0.95, fresnel);

    let sparkle = pow(max(dot(n, half_v), 0.0), 120.0) * (1.25 * day + 0.22);
    let soft_spec = pow(max(dot(n, half_v), 0.0), 22.0) * 0.20;
    water_col = water_col + u_frame.sun_color.rgb * (sparkle + soft_spec);

    // Organic wispy breaking shoreline surf waves (feathered natural seafoam, NOT net grid!)
    let foam_noise = n1.b * 0.55 + n2.b * 0.45;
    let surf_phase = depth * 6.8 - t * 2.0 + foam_noise * 2.8 + sin(wp.z * 0.32) * 0.7;
    let surf_crest = smoothstep(0.46, 0.96, sin(surf_phase));
    let surf_band = surf_crest * (1.0 - smoothstep(0.06, 0.78, depth)) * smoothstep(0.36, 0.74, foam_noise + 0.14);
    let edge_foam = (1.0 - smoothstep(0.0, 0.13, depth)) * smoothstep(0.32, 0.70, foam_noise);
    let foam = clamp(max(surf_band * (1.0 - lagoon * 0.85), edge_foam * (1.0 - lagoon * 0.55)), 0.0, 0.92);

    let foam_col = mix(vec3<f32>(0.76, 0.86, 0.86), vec3<f32>(1.0, 0.99, 0.95), day)
                 * (u_frame.sky_color.rgb * 0.55 + u_frame.sun_color.rgb * 0.65);
    water_col = mix(water_col, foam_col, foam);

    // Crystal-clear shallow transparency so underwater 3D amber boulders & sand shine through!
    let base_alpha = mix(0.24, 0.94, smoothstep(0.0, 2.1, depth));
    let edge_fade = smoothstep(-0.01, 0.07, depth);
    let alpha = clamp(max(base_alpha, foam * 0.88) * edge_fade, 0.0, 0.97);

    let cam_dist = length(u_frame.cam_pos.xyz - wp);
    let fog_f = smoothstep(46.0, 125.0, cam_dist) * 0.35;
    water_col = mix(water_col, u_frame.fog_color.rgb, fog_f);

    return vec4<f32>(tone_grade(water_col), alpha);
}
