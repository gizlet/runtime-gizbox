//! High-craft smooth 3D mesh builders for `gizbox` 2.5D worlds (terrain, animated water,
//! organic boulders, swaying starburst coconut palms, bushes, firewood, tents, thatched huts,
//! split-rail fences, stone campfires, clinker rowboats, farm hens, and articulated characters).

use std::f32::consts::{PI, TAU};

use gizbox_core::{
    fbm2, hash2, smoothstep, Heightfield, Mat4, MeshData, TerrainVertex, Vec3, WaterVertex,
    WorldVertex,
};

fn push_tri(m: &mut MeshData, a: u32, b: u32, c: u32) {
    m.indices.extend_from_slice(&[a, b, c]);
}

/// Build the 3D terrain mesh directly from a `Heightfield`.
pub fn build_terrain_mesh(hf: &Heightfield) -> (Vec<TerrainVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(hf.cols * hf.rows);
    for r in 0..hf.rows {
        for c in 0..hf.cols {
            let (x, z) = hf.grid_xz(c, r);
            let y = hf.heights[hf.idx(c, r)];
            let n = hf.normal_at(x, z);
            let splat = hf.splats[hf.idx(c, r)];
            verts.push(TerrainVertex {
                pos: [x, y, z],
                normal: n.to_array(),
                uv: [c as f32 / (hf.cols - 1) as f32, r as f32 / (hf.rows - 1) as f32],
                splat,
            });
        }
    }
    let mut indices = Vec::with_capacity((hf.cols - 1) * (hf.rows - 1) * 6);
    for r in 0..(hf.rows - 1) {
        for c in 0..(hf.cols - 1) {
            let i00 = (r * hf.cols + c) as u32;
            let i10 = (r * hf.cols + c + 1) as u32;
            let i01 = ((r + 1) * hf.cols + c) as u32;
            let i11 = ((r + 1) * hf.cols + c + 1) as u32;
            // CCW when viewed from +Y (above)
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }
    (verts, indices)
}

/// Build the live ocean & cove lagoon water plane storing local ground elevation & lagoon calm factor.
pub fn build_water_mesh(hf: &Heightfield, cols: usize, rows: usize, lagoon_fn: impl Fn(f32, f32) -> f32) -> (Vec<WaterVertex>, Vec<u32>) {
    let mut verts = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        let v = r as f32 / (rows - 1) as f32;
        let z = hf.min_z + v * (hf.max_z - hf.min_z);
        for c in 0..cols {
            let u = c as f32 / (cols - 1) as f32;
            let x = hf.min_x + u * (hf.max_x - hf.min_x);
            let gy = hf.height_at(x, z);
            let lag = lagoon_fn(x, z).clamp(0.0, 1.0);
            verts.push(WaterVertex {
                pos: [x, hf.water_level, z],
                info: [gy, lag, 0.0, 0.0],
            });
        }
    }
    let mut indices = Vec::with_capacity((cols - 1) * (rows - 1) * 6);
    let dry_cutoff = hf.water_level + 0.14;
    for r in 0..(rows - 1) {
        for c in 0..(cols - 1) {
            let i00 = (r * cols + c) as u32;
            let i10 = (r * cols + c + 1) as u32;
            let i01 = ((r + 1) * cols + c) as u32;
            let i11 = ((r + 1) * cols + c + 1) as u32;
            // Cull completely dry inland quads so Mali-G31 never shades buried water pixels!
            if verts[i00 as usize].info[0] > dry_cutoff
                && verts[i10 as usize].info[0] > dry_cutoff
                && verts[i01 as usize].info[0] > dry_cutoff
                && verts[i11 as usize].info[0] > dry_cutoff
            {
                continue;
            }
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }
    (verts, indices)
}

/// Smooth tapered cylinder / capsule along local Y from `y0` to `y1`, with optional bottom AO & caps.
pub fn add_tapered_tube(
    m: &mut MeshData,
    y0: f32,
    y1: f32,
    r0: f32,
    r1: f32,
    segs: usize,
    rings: usize,
    col0: [f32; 3],
    col1: [f32; 3],
    cap_bottom: bool,
    cap_top: bool,
    xform: Mat4,
) {
    let base = m.vertices.len() as u32;
    let ring_stride = (segs + 1) as u32;
    for ri in 0..=rings {
        let t = ri as f32 / rings as f32;
        let y = y0 + (y1 - y0) * t;
        let rad = r0 + (r1 - r0) * t;
        let col = [
            col0[0] + (col1[0] - col0[0]) * t,
            col0[1] + (col1[1] - col0[1]) * t,
            col0[2] + (col1[2] - col0[2]) * t,
            0.0,
        ];
        for si in 0..=segs {
            let u = si as f32 / segs as f32;
            let a = u * TAU;
            let (sa, ca) = a.sin_cos();
            let lp = Vec3::new(ca * rad, y, sa * rad);
            let slope = (r0 - r1) / (y1 - y0).max(1e-4);
            let ln = Vec3::new(ca, slope, sa).normalize();
            let p = xform.transform_point(lp);
            let n = xform.transform_normal(ln);
            m.vertices.push(WorldVertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv: [u * 2.0, t * 2.0],
                color: col,
            });
        }
    }
    for ri in 0..rings {
        for si in 0..segs {
            let a = base + ri as u32 * ring_stride + si as u32;
            let b = a + 1;
            let c = a + ring_stride;
            let d = c + 1;
            // CCW outward winding
            push_tri(m, a, c, b);
            push_tri(m, b, c, d);
        }
    }
    if cap_top && r1 > 1e-4 {
        let center = m.vertices.len() as u32;
        let p = xform.transform_point(Vec3::new(0.0, y1, 0.0));
        let n = xform.transform_normal(Vec3::Y);
        m.vertices.push(WorldVertex {
            pos: p.to_array(),
            normal: n.to_array(),
            uv: [0.5, 0.5],
            color: [col1[0], col1[1], col1[2], 0.0],
        });
        let ring_start = m.vertices.len() as u32;
        for si in 0..=segs {
            let a = si as f32 / segs as f32 * TAU;
            let (sa, ca) = a.sin_cos();
            let lp = xform.transform_point(Vec3::new(ca * r1, y1, sa * r1));
            m.vertices.push(WorldVertex {
                pos: lp.to_array(),
                normal: n.to_array(),
                uv: [0.5 + ca * 0.45, 0.5 + sa * 0.45],
                color: [col1[0], col1[1], col1[2], 0.0],
            });
        }
        for si in 0..segs as u32 {
            push_tri(m, center, ring_start + si + 1, ring_start + si);
        }
    }
    if cap_bottom && r0 > 1e-4 {
        let center = m.vertices.len() as u32;
        let p = xform.transform_point(Vec3::new(0.0, y0, 0.0));
        let n = xform.transform_normal(-Vec3::Y);
        m.vertices.push(WorldVertex {
            pos: p.to_array(),
            normal: n.to_array(),
            uv: [0.5, 0.5],
            color: [col0[0], col0[1], col0[2], 0.0],
        });
        let ring_start = m.vertices.len() as u32;
        for si in 0..=segs {
            let a = si as f32 / segs as f32 * TAU;
            let (sa, ca) = a.sin_cos();
            let lp = xform.transform_point(Vec3::new(ca * r0, y0, sa * r0));
            m.vertices.push(WorldVertex {
                pos: lp.to_array(),
                normal: n.to_array(),
                uv: [0.5 + ca * 0.45, 0.5 + sa * 0.45],
                color: [col0[0], col0[1], col0[2], 0.0],
            });
        }
        for si in 0..segs as u32 {
            push_tri(m, center, ring_start + si, ring_start + si + 1);
        }
    }
}

/// Smooth ellipsoid / sculpted sphere helper (used for boulders, coconuts, hens, character head/joints).
pub fn add_ellipsoid(
    m: &mut MeshData,
    rx: f32,
    ry: f32,
    rz: f32,
    stacks: usize,
    slices: usize,
    color: [f32; 3],
    xform: Mat4,
    sculpt: impl Fn(Vec3) -> f32,
) {
    let base = m.vertices.len() as u32;
    let stride = (slices + 1) as u32;
    for st in 0..=stacks {
        let v = st as f32 / stacks as f32;
        let phi = v * PI;
        let sp = phi.sin();
        let cp = phi.cos();
        for sl in 0..=slices {
            let u = sl as f32 / slices as f32;
            let theta = u * TAU;
            let (st_, ct_) = theta.sin_cos();
            let dir = Vec3::new(sp * ct_, cp, sp * st_);
            let disp = sculpt(dir);
            let lp = Vec3::new(dir.x * rx * disp, dir.y * ry * disp, dir.z * rz * disp);
            let p = xform.transform_point(lp);
            let n = xform.transform_normal(Vec3::new(dir.x / rx.max(1e-3), dir.y / ry.max(1e-3), dir.z / rz.max(1e-3)).normalize());
            // Subtle bottom AO so rounded forms feel weighty
            let ao = 0.72 + 0.28 * (dir.y * 0.5 + 0.5);
            m.vertices.push(WorldVertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv: [u * 2.0, v * 2.0],
                color: [color[0] * ao, color[1] * ao, color[2] * ao, 0.0],
            });
        }
    }
    for st in 0..stacks {
        for sl in 0..slices {
            let a = base + st as u32 * stride + sl as u32;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            push_tri(m, a, b, c);
            push_tri(m, b, d, c);
        }
    }
}

/// Sculpted organic coastal boulder with flat-seated bottom ready to embed into beach sand or seabed.
pub fn build_boulder(seed: i32, rx: f32, ry: f32, rz: f32, tint: [f32; 3]) -> MeshData {
    build_boulder_lod(seed, rx, ry, rz, tint, false)
}

pub fn build_boulder_lod(seed: i32, rx: f32, ry: f32, rz: f32, tint: [f32; 3], handheld: bool) -> MeshData {
    let mut m = MeshData::new();
    let ox = hash2(seed, 17) * 20.0;
    let oz = hash2(seed, 53) * 20.0;
    add_ellipsoid(
        &mut m,
        rx,
        ry,
        rz,
        if handheld { 5 } else { 10 },
        if handheld { 7 } else { 14 },
        tint,
        Mat4::translation(Vec3::new(0.0, ry * 0.42, 0.0)),
        |d| {
            let n = fbm2(d.x * 2.3 + ox + d.y * 1.1, d.z * 2.3 + oz - d.y * 0.9, 3);
            let flat = if d.y < -0.2 { 0.85 } else { 1.0 };
            (0.76 + n * 0.44) * flat
        },
    );
    recompute_smooth_normals(&mut m);
    m
}

pub fn recompute_smooth_normals(m: &mut MeshData) {
    let mut acc = vec![Vec3::ZERO; m.vertices.len()];
    for tri in m.indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        let p0 = Vec3::new(m.vertices[i0].pos[0], m.vertices[i0].pos[1], m.vertices[i0].pos[2]);
        let p1 = Vec3::new(m.vertices[i1].pos[0], m.vertices[i1].pos[1], m.vertices[i1].pos[2]);
        let p2 = Vec3::new(m.vertices[i2].pos[0], m.vertices[i2].pos[1], m.vertices[i2].pos[2]);
        let n = (p1 - p0).cross(p2 - p0);
        acc[i0] += n;
        acc[i1] += n;
        acc[i2] += n;
    }
    for (v, n) in m.vertices.iter_mut().zip(acc.into_iter()) {
        v.normal = n.normalize().to_array();
    }
}

/// Realistic curved tropical coconut palm tree: returns `(trunk_and_coconuts, starburst_fronds)`.
/// Trunk extends `-0.4m` below `y = 0` so it embeds firmly into sloped sandy/grassy ground!
pub fn build_palm_tree(seed: i32, height: f32, lean_x: f32, lean_z: f32) -> (MeshData, MeshData) {
    build_palm_tree_lod(seed, height, lean_x, lean_z, false)
}

pub fn build_palm_tree_lod(seed: i32, height: f32, lean_x: f32, lean_z: f32, handheld: bool) -> (MeshData, MeshData) {
    let mut trunk = MeshData::new();
    let rings = if handheld { 5usize } else { 11usize };
    let segs = if handheld { 5usize } else { 9usize };
    let stride = (segs + 1) as u32;

    let spine = |t: f32| -> Vec3 {
        let y = -0.45 + (height + 0.45) * t;
        let curve = t * t;
        Vec3::new(lean_x * curve, y, lean_z * curve)
    };

    for ri in 0..=rings {
        let t = ri as f32 / rings as f32;
        let c = spine(t);
        let c_next = spine((t + 0.05).min(1.0));
        let tang = (c_next - c).normalize();
        let side = tang.cross(Vec3::new(0.0, 0.0, 1.0)).normalize();
        let fwd = side.cross(tang).normalize();

        // Swollen root flare at base + palm bark ring ridges
        let root_flare = (1.0 - smoothstep(0.0, 0.22, t)) * 0.14;
        let ring_bump = ((t * 14.0 * TAU).sin() * 0.5 + 0.5) * 0.018;
        let rad = 0.22 * (1.0 - 0.56 * t) + root_flare + ring_bump;
        let sway = (t * t * 0.25).clamp(0.0, 0.28);
        let ao = 0.65 + 0.35 * smoothstep(0.0, 0.25, t);
        let col = [0.86 * ao, 0.78 * ao, 0.68 * ao, sway];

        for si in 0..=segs {
            let u = si as f32 / segs as f32;
            let (sa, ca) = (u * TAU).sin_cos();
            let dir = side * ca + fwd * sa;
            let p = c + dir * rad;
            trunk.vertices.push(WorldVertex {
                pos: p.to_array(),
                normal: dir.to_array(),
                uv: [u * 2.0, t * height * 1.1],
                color: col,
            });
        }
    }
    for ri in 0..rings {
        for si in 0..segs {
            let a = (ri as u32) * stride + si as u32;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            push_tri(&mut trunk, a, b, c);
            push_tri(&mut trunk, b, d, c);
        }
    }

    // Cluster of tropical coconuts tucked neatly under the palm crown
    let crown = spine(1.0);
    let nut_cnt = if handheld { 3 } else { 5 };
    for k in 0..nut_cnt {
        let ang = k as f32 * (TAU / nut_cnt as f32) + hash2(seed, k) * 0.5;
        let cp = crown + Vec3::new(ang.cos() * 0.21, -0.22 - (k % 2) as f32 * 0.05, ang.sin() * 0.21);
        add_ellipsoid(
            &mut trunk,
            0.135,
            0.155,
            0.125,
            if handheld { 3 } else { 6 },
            if handheld { 5 } else { 8 },
            [0.48, 0.38, 0.19],
            Mat4::translation(cp),
            |_| 1.0,
        );
    }

    // Lush arched V-folded 3D tropical palm fronds across 3 rich tiers!
    let mut fronds = MeshData::new();
    let tiers: [(usize, f32, f32, f32, f32); 3] = if handheld {
        [
            (2, 0.78, 2.48, 1.18, 0.44),
            (5, 0.34, 3.12, 1.28, 0.72),
            (3, -0.05, 2.86, 1.20, 0.96),
        ]
    } else {
        [
            (5, 0.78, 2.48, 1.12, 0.44),  // Upper young sunlit fronds rising gracefully
            (8, 0.34, 3.12, 1.24, 0.72),  // Broad lush mid canopy plume
            (6, -0.05, 2.86, 1.14, 0.96), // Lower gracefully drooping fringe
        ]
    };
    let segs_l = if handheld { 3usize } else { 7usize };
    let mut fidx = 0i32;
    for (tier_i, &(count, pitch0, len_base, width_base, droop)) in tiers.iter().enumerate() {
        for k in 0..count {
            fidx += 1;
            let yaw = (k as f32 / count as f32) * TAU
                + tier_i as f32 * 0.48
                + (hash2(seed + fidx, 91) - 0.5) * 0.22;
            let len = len_base * (0.88 + hash2(seed + fidx, 103) * 0.24);
            let half_w = width_base * 0.5 * (0.92 + hash2(seed + fidx, 109) * 0.18);
            let dir = Vec3::new(yaw.cos(), 0.0, yaw.sin());
            let side = Vec3::new(-yaw.sin(), 0.0, yaw.cos());
            // Upper tier catches warmer golden sunlight; lower tier sits slightly deeper emerald
            let tier_sun = match tier_i { 0 => 1.12, 1 => 1.02, _ => 0.90 };
            let shade = (0.88 + hash2(seed + fidx, 127) * 0.22) * tier_sun;

            let base = fronds.vertices.len() as u32;
            for si in 0..=segs_l {
                let t = si as f32 / segs_l as f32;
                let reach = t * len;
                let arc_y = t * pitch0 * len * 0.58 - t * t * droop * len * 0.46;
                let center = crown + dir * reach + Vec3::new(0.0, arc_y, 0.0);
                // Natural V-trough fold gives sunlit catchlights & rich dimensional volume from overhead
                let drop_edge = -0.17 * half_w * (0.35 + 0.65 * t);
                let sway = (0.16 + t * t * 0.85).clamp(0.0, 1.0);
                let tint = [shade * 1.06, shade * 1.04, shade * 0.88, sway];

                let p_l = center - side * half_w + Vec3::new(0.0, drop_edge, 0.0);
                let p_m = center + Vec3::new(0.0, 0.04, 0.0);
                let p_r = center + side * half_w + Vec3::new(0.0, drop_edge, 0.0);

                let n_l = (Vec3::Y - side * 0.35 + dir * (t * 0.25)).normalize();
                let n_m = (Vec3::Y + dir * (t * 0.20)).normalize();
                let n_r = (Vec3::Y + side * 0.35 + dir * (t * 0.25)).normalize();

                fronds.vertices.push(WorldVertex { pos: p_l.to_array(), normal: n_l.to_array(), uv: [0.0, t], color: tint });
                fronds.vertices.push(WorldVertex { pos: p_m.to_array(), normal: n_m.to_array(), uv: [0.5, t], color: tint });
                fronds.vertices.push(WorldVertex { pos: p_r.to_array(), normal: n_r.to_array(), uv: [1.0, t], color: tint });
            }
            for si in 0..segs_l as u32 {
                let r0 = base + si * 3;
                let r1 = r0 + 3;
                push_tri(&mut fronds, r0, r1, r0 + 1);
                push_tri(&mut fronds, r0 + 1, r1, r1 + 1);
                push_tri(&mut fronds, r0 + 1, r1 + 1, r0 + 2);
                push_tri(&mut fronds, r0 + 2, r1 + 1, r1 + 2);
            }
        }
    }

    (trunk, fronds)
}

/// Lush multi-layered 3D tropical coastal bush (alpha-cutout crossed leaf domes, rooted into soil).
pub fn build_bush(seed: i32, radius: f32) -> MeshData {
    let mut m = MeshData::new();
    let cards = 9usize;
    for k in 0..cards {
        let ang = k as f32 * (TAU / cards as f32) + hash2(seed, k as i32) * 0.5;
        let tilt = 0.28 + hash2(seed + 13, k as i32) * 0.52;
        let r = radius * (0.72 + hash2(seed + 29, k as i32) * 0.36);
        let off = Vec3::new(ang.cos() * radius * 0.28, radius * 0.28, ang.sin() * radius * 0.28);
        let xf = Mat4::translation(off)
            .mul(Mat4::rotation_y(ang))
            .mul(Mat4::rotation_x(tilt));
        let shade = 0.80 + hash2(seed + 41, k as i32) * 0.32;
        let base = m.vertices.len() as u32;
        let corners = [
            ([-r, -r * 0.4, 0.0], [0.0, 1.0], 0.15),
            ([r, -r * 0.4, 0.0], [1.0, 1.0], 0.15),
            ([r, r * 0.85, 0.0], [1.0, 0.0], 0.55),
            ([-r, r * 0.85, 0.0], [0.0, 0.0], 0.55),
        ];
        for &(lp, uv, sway) in &corners {
            let p = xf.transform_point(Vec3::new(lp[0], lp[1], lp[2]));
            let n = (p - Vec3::new(0.0, -0.3, 0.0)).normalize();
            m.vertices.push(WorldVertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv,
                color: [shade, shade * 1.04, shade * 0.92, sway],
            });
        }
        push_tri(&mut m, base, base + 1, base + 2);
        push_tri(&mut m, base, base + 2, base + 3);
    }
    m
}

/// Realistic stacked firewood log pile (bottom row half-buried in sand, warm cut end-grain caps!).
pub fn build_firewood_pile() -> MeshData {
    build_firewood_pile_lod(false)
}

pub fn build_firewood_pile_lod(handheld: bool) -> MeshData {
    let mut m = MeshData::new();
    let rows: &[(usize, f32)] = if handheld {
        &[(3, 0.06), (2, 0.30), (1, 0.52)]
    } else {
        &[(4, 0.05), (3, 0.29), (2, 0.51), (1, 0.72)]
    };
    let segs = if handheld { 5usize } else { 8usize };
    let mut idx = 0i32;
    for &(cnt, y) in rows {
        for k in 0..cnt {
            idx += 1;
            let spread = (k as f32 - (cnt as f32 - 1.0) * 0.5) * 0.29;
            let len = 1.12 + (hash2(idx, 11) - 0.5) * 0.16;
            let rad = 0.135 + (hash2(idx, 23) - 0.5) * 0.025;
            let yaw = (hash2(idx, 37) - 0.5) * 0.12;
            let xf = Mat4::translation(Vec3::new(spread, y, (hash2(idx, 43) - 0.5) * 0.10))
                .mul(Mat4::rotation_y(yaw))
                .mul(Mat4::rotation_x(PI * 0.5));
            let bark = 0.84 + hash2(idx, 59) * 0.26;
            // Bark body
            add_tapered_tube(
                &mut m,
                -len * 0.5,
                len * 0.5,
                rad,
                rad * 0.92,
                segs,
                if handheld { 1 } else { 2 },
                [0.82 * bark, 0.72 * bark, 0.58 * bark],
                [0.86 * bark, 0.76 * bark, 0.62 * bark],
                handheld,
                handheld,
                xf,
            );
            if !handheld {
                // Warm sunlit pale cut end-grain caps
                add_tapered_tube(
                    &mut m,
                    len * 0.495,
                    len * 0.505,
                    rad * 0.90,
                    rad * 0.88,
                    8,
                    1,
                    [1.32, 1.14, 0.86],
                    [1.36, 1.18, 0.88],
                    false,
                    true,
                    xf,
                );
                add_tapered_tube(
                    &mut m,
                    -len * 0.505,
                    -len * 0.495,
                    rad * 0.96,
                    rad * 0.98,
                    8,
                    1,
                    [1.24, 1.06, 0.80],
                    [1.24, 1.06, 0.80],
                    true,
                    false,
                    xf,
                );
            }
        }
    }
    m
}

/// Exquisite crafted 3D expedition A-frame canvas tent: returns `(timber_poles, plank_deck, canvas_body)`.
/// Features raised slatted wood platform, curved ridge drape, extended front awning, sewn trim, rolled flaps & bedroll inside!
pub fn build_tent() -> (MeshData, MeshData, MeshData) {
    build_tent_lod(false)
}

pub fn build_tent_lod(handheld: bool) -> (MeshData, MeshData, MeshData) {
    let mut poles = MeshData::new();
    let mut planks = MeshData::new();
    let mut canvas = MeshData::new();

    let half_w = 1.24f32;
    let half_l = 1.52f32;
    let deck_y = 0.12f32;
    let peak_h = 1.98f32;

    // 1. Slatted timber ground platform keeping the tent cozy & dry above meadow grass
    let n_slats = if handheld { 4usize } else { 7usize };
    for k in 0..n_slats {
        let x = -half_w + 0.16 + k as f32 * ((2.0 * half_w - 0.32) / (n_slats - 1) as f32);
        add_box(
            &mut planks,
            Vec3::new(x, deck_y * 0.5 - 0.02, 0.12),
            Vec3::new(if handheld { 0.58 } else { 0.32 }, 0.14, half_l * 2.15),
            [0.86, 0.78, 0.66],
        );
    }
    // Two cross sleeper beams sunk slightly into the ground
    for &z in &[-half_l * 0.72, half_l * 0.72] {
        add_box(&mut poles, Vec3::new(0.0, 0.0, z), Vec3::new(half_w * 2.08, 0.14, 0.14), [0.58, 0.48, 0.36]);
    }

    // 2. Crossed bark-textured ridge poles with rope lashing collars & front awning props
    for &z in &[-half_l, half_l] {
        for &sgn in &[-1.0f32, 1.0] {
            let p0 = Vec3::new(sgn * (half_w + 0.06), -0.28, z);
            let p1 = Vec3::new(-sgn * 0.24, peak_h + 0.38, z);
            add_beam(&mut poles, p0, p1, 0.058, [0.76, 0.65, 0.50]);
        }
        // Rope lashing wrap right at pole intersection
        add_ellipsoid(&mut poles, 0.12, 0.10, 0.12, 6, 10, [0.85, 0.75, 0.55], Mat4::translation(Vec3::new(0.0, peak_h + 0.05, z)), |_| 1.0);
    }
    add_beam(
        &mut poles,
        Vec3::new(0.0, peak_h, -half_l - 0.18),
        Vec3::new(0.0, peak_h, half_l + 0.68),
        0.056,
        [0.72, 0.62, 0.48],
    );
    // Front canopy awning upright poles
    for &sgn in &[-1.0f32, 1.0] {
        add_beam(
            &mut poles,
            Vec3::new(sgn * 0.96, -0.22, half_l + 0.66),
            Vec3::new(sgn * 0.96, 1.38, half_l + 0.66),
            0.042,
            [0.78, 0.68, 0.54],
        );
    }
    // 6 ground wooden tent stakes & taut guy ropes
    for &z in &[-half_l * 0.80, 0.0, half_l * 0.80] {
        for &sgn in &[-1.0f32, 1.0] {
            let stake = Vec3::new(sgn * (half_w + 0.48), -0.18, z);
            let stake_top = Vec3::new(sgn * (half_w + 0.53), 0.20, z);
            add_beam(&mut poles, stake, stake_top, 0.028, [0.64, 0.52, 0.40]);
            let eave = Vec3::new(sgn * (half_w * 0.86), 0.46, z);
            add_beam(&mut poles, eave, stake_top, 0.013, [0.92, 0.85, 0.70]);
        }
    }

    // 3. Subdivided softly-draped weathered canvas body + extended front awning canopy
    let segs_z = if handheld { 4usize } else { 8usize };
    let segs_s = if handheld { 3usize } else { 5usize };
    for &sgn in &[-1.0f32, 1.0] {
        let base = canvas.vertices.len() as u32;
        let stride = (segs_s + 1) as u32;
        for iz in 0..=segs_z {
            let vz = iz as f32 / segs_z as f32;
            let z = -half_l + vz * (2.0 * half_l);
            let sag_z = (vz * PI).sin();
            for is in 0..=segs_s {
                let vs = is as f32 / segs_s as f32;
                let sag_s = (vs * PI).sin();
                let sag = sag_z * sag_s * 0.085;
                let x = sgn * (vs * half_w - sag * 0.65);
                let y = peak_h * (1.0 - vs) + (deck_y - 0.06) * vs - sag * 0.42;
                let n = Vec3::new(sgn * (peak_h - deck_y), half_w, 0.0).normalize();
                let ao = 0.76 + 0.24 * (1.0 - vs);
                // Sewn leather ridge cap strip along top & warm canvas body below
                let col = if is == 0 {
                    [0.62, 0.50, 0.36, 0.0]
                } else {
                    [ao * 1.04, ao * 1.00, ao * 0.92, 0.0]
                };
                canvas.vertices.push(WorldVertex {
                    pos: [x, y, z],
                    normal: n.to_array(),
                    uv: [vz * 2.2, vs * 2.0],
                    color: col,
                });
            }
        }
        for iz in 0..segs_z as u32 {
            for is in 0..segs_s as u32 {
                let a = base + iz * stride + is;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                if sgn > 0.0 {
                    push_tri(&mut canvas, a, c, b);
                    push_tri(&mut canvas, b, c, d);
                } else {
                    push_tri(&mut canvas, a, b, c);
                    push_tri(&mut canvas, b, d, c);
                }
            }
        }
    }

    // Extended front shaded awning porch canopy (+Z)
    for &sgn in &[-1.0f32, 1.0] {
        let p0 = Vec3::new(0.0, peak_h, half_l);
        let p1 = Vec3::new(0.0, peak_h - 0.06, half_l + 0.66);
        let p2 = Vec3::new(sgn * 0.98, 1.36, half_l + 0.66);
        let p3 = Vec3::new(sgn * 0.94, 1.32, half_l);
        let n = (p1 - p0).cross(p2 - p0).normalize().to_array();
        let b = canvas.vertices.len() as u32;
        for (p, uv) in [(p0, [0.0, 0.0]), (p1, [0.8, 0.0]), (p2, [0.8, 1.0]), (p3, [0.0, 1.0])] {
            canvas.vertices.push(WorldVertex { pos: p.to_array(), normal: n, uv, color: [0.98, 0.93, 0.84, 0.0] });
        }
        if sgn > 0.0 {
            push_tri(&mut canvas, b, b + 1, b + 2);
            push_tri(&mut canvas, b, b + 2, b + 3);
        } else {
            push_tri(&mut canvas, b, b + 2, b + 1);
            push_tri(&mut canvas, b, b + 3, b + 2);
        }
    }

    let add_tri_face = |m: &mut MeshData, p0: Vec3, p1: Vec3, p2: Vec3, col: [f32; 3]| {
        let n = (p1 - p0).cross(p2 - p0).normalize().to_array();
        let b = m.vertices.len() as u32;
        m.vertices.push(WorldVertex { pos: p0.to_array(), normal: n, uv: [0.5, 0.0], color: [col[0], col[1], col[2], 0.0] });
        m.vertices.push(WorldVertex { pos: p1.to_array(), normal: n, uv: [0.0, 1.0], color: [col[0], col[1], col[2], 0.0] });
        m.vertices.push(WorldVertex { pos: p2.to_array(), normal: n, uv: [1.0, 1.0], color: [col[0], col[1], col[2], 0.0] });
        push_tri(m, b, b + 1, b + 2);
    };
    add_tri_face(
        &mut canvas,
        Vec3::new(0.0, peak_h, -half_l),
        Vec3::new(-half_w, deck_y - 0.04, -half_l),
        Vec3::new(half_w, deck_y - 0.04, -half_l),
        [0.86, 0.81, 0.72],
    );
    add_tri_face(
        &mut canvas,
        Vec3::new(0.0, peak_h - 0.10, half_l - 0.16),
        Vec3::new(half_w * 0.72, deck_y, half_l - 0.16),
        Vec3::new(-half_w * 0.72, deck_y, half_l - 0.16),
        [0.14, 0.12, 0.10],
    );
    // Rolled-up tie-back door curtains + cozy terracotta sleeping roll peeking inside!
    for &sgn in &[-1.0f32, 1.0] {
        add_beam(
            &mut canvas,
            Vec3::new(0.0, peak_h - 0.06, half_l + 0.02),
            Vec3::new(sgn * (half_w * 0.78), deck_y + 0.04, half_l + 0.05),
            0.095,
            [0.95, 0.89, 0.78],
        );
    }
    add_tapered_tube(
        &mut canvas,
        -0.46,
        0.46,
        0.13,
        0.13,
        10,
        2,
        [0.74, 0.36, 0.24],
        [0.74, 0.36, 0.24],
        true,
        true,
        Mat4::translation(Vec3::new(-0.22, deck_y + 0.16, half_l - 0.42)).mul(Mat4::rotation_z(PI * 0.5)),
    );

    (poles, planks, canvas)
}

/// Exquisite crafted tropical thatched island cottage ("小而美 · 精致"!):
/// returns `(planks_deck_and_walls, bark_posts_and_trim, curved_flared_thatch_roof)`.
/// Features raised stilt timber porch, 3 front steps, porch railings, framed doorway, propped louver shutter window,
/// curved multi-tier flaring thatch roof with carved ridge pole & crossed roof finials, plus hanging lantern bracket!
pub fn build_hut() -> (MeshData, MeshData, MeshData) {
    build_hut_lod(false)
}

pub fn build_hut_lod(handheld: bool) -> (MeshData, MeshData, MeshData) {
    let mut planks = MeshData::new();
    let mut bark = MeshData::new();
    let mut thatch = MeshData::new();

    let hw = 1.62f32;
    let hl = 1.75f32;
    let deck_y = 0.42f32;
    let wall_h = deck_y + 1.56f32;
    let peak_h = wall_h + 1.68f32;
    let porch_z = hl + 0.92f32;
    let post_segs = if handheld { 4usize } else { 8usize };

    // 1. Sturdy timber stilt foundation posts driven -0.65m into terrain, stopping cleanly under the plank deck!
    for &x in &[-hw - 0.12, 0.0, hw + 0.12] {
        for &z in &[-hl - 0.08, 0.0, hl, porch_z] {
            add_tapered_tube(
                &mut bark,
                -0.65,
                deck_y - 0.08,
                0.12,
                0.105,
                post_segs,
                1,
                [0.48, 0.38, 0.28],
                [0.70, 0.58, 0.44],
                false,
                true,
                Mat4::translation(Vec3::new(x, 0.0, z)),
            );
        }
    }

    // 2. Raised weathered oak plank deck (covering cabin floor + open front veranda porch!)
    let deck_w = (hw + 0.22) * 2.0;
    let deck_len = porch_z + hl + 0.24;
    let deck_cz = (porch_z - hl) * 0.5;
    add_box(
        &mut planks,
        Vec3::new(0.0, deck_y - 0.05, deck_cz),
        Vec3::new(deck_w, 0.14, deck_len),
        [0.92, 0.85, 0.74],
    );
    // Front 3 timber porch steps leading smoothly down onto the sunlit meadow!
    for step in 0..3 {
        let sy = deck_y - 0.14 - step as f32 * 0.15;
        let sz = porch_z + 0.20 + step as f32 * 0.26;
        add_box(
            &mut planks,
            Vec3::new(0.0, sy, sz),
            Vec3::new(1.18, 0.10, 0.28),
            [0.96 - step as f32 * 0.06, 0.88 - step as f32 * 0.06, 0.75 - step as f32 * 0.05],
        );
    }

    // 3. Porch corner columns, diagonal timber knee-braces, rustic split handrail & cozy porch bench!
    for &sgn in &[-1.0f32, 1.0] {
        // Tall porch roof support column
        add_tapered_tube(
            &mut bark,
            deck_y,
            wall_h + 0.06,
            0.105,
            0.095,
            8,
            2,
            [0.72, 0.60, 0.46],
            [0.78, 0.66, 0.52],
            false,
            true,
            Mat4::translation(Vec3::new(sgn * (hw + 0.06), 0.0, porch_z - 0.06)),
        );
        // Handcrafted diagonal timber knee-braces supporting the front porch eave beam!
        add_beam(
            &mut bark,
            Vec3::new(sgn * (hw + 0.06), wall_h - 0.42, porch_z - 0.06),
            Vec3::new(sgn * (hw - 0.30), wall_h - 0.02, porch_z - 0.06),
            0.042,
            [0.72, 0.58, 0.42],
        );
        add_beam(
            &mut bark,
            Vec3::new(sgn * (hw + 0.06), wall_h - 0.42, porch_z - 0.06),
            Vec3::new(sgn * (hw + 0.06), wall_h - 0.02, porch_z - 0.44),
            0.042,
            [0.72, 0.58, 0.42],
        );
        // Side porch rail & front rail flanking steps + lower knee-rail
        add_beam(
            &mut bark,
            Vec3::new(sgn * (hw + 0.06), deck_y + 0.62, hl),
            Vec3::new(sgn * (hw + 0.06), deck_y + 0.62, porch_z - 0.06),
            0.046,
            [0.86, 0.76, 0.62],
        );
        add_beam(
            &mut bark,
            Vec3::new(sgn * (hw + 0.06), deck_y + 0.62, porch_z - 0.06),
            Vec3::new(sgn * 0.66, deck_y + 0.62, porch_z - 0.06),
            0.046,
            [0.86, 0.76, 0.62],
        );
        add_beam(
            &mut bark,
            Vec3::new(sgn * (hw + 0.06), deck_y + 0.30, porch_z - 0.06),
            Vec3::new(sgn * 0.66, deck_y + 0.30, porch_z - 0.06),
            0.032,
            [0.76, 0.66, 0.52],
        );
        add_tapered_tube(
            &mut bark,
            deck_y,
            deck_y + 0.72,
            0.06,
            0.055,
            7,
            1,
            [0.74, 0.64, 0.50],
            [0.82, 0.72, 0.56],
            false,
            true,
            Mat4::translation(Vec3::new(sgn * 0.66, 0.0, porch_z - 0.06)),
        );
    }
    // Horizontal front porch header beam & exposed side eave beams
    add_beam(
        &mut bark,
        Vec3::new(-(hw + 0.16), wall_h - 0.02, porch_z - 0.06),
        Vec3::new(hw + 0.16, wall_h - 0.02, porch_z - 0.06),
        0.068,
        [0.68, 0.55, 0.40],
    );
    // Cozy weathered plank veranda bench tucked neatly on the right side of the porch!
    add_box(&mut planks, Vec3::new(1.12, deck_y + 0.34, hl + 0.38), Vec3::new(0.86, 0.07, 0.36), [0.96, 0.84, 0.66]);
    for &bx in &[0.80f32, 1.44] {
        add_box(&mut bark, Vec3::new(bx, deck_y + 0.17, hl + 0.38), Vec3::new(0.08, 0.34, 0.32), [0.64, 0.52, 0.38]);
    }
    // Lantern hanging arm projecting cleanly from the front-left porch column!
    add_beam(
        &mut bark,
        Vec3::new(-(hw + 0.06), wall_h - 0.30, porch_z - 0.06),
        Vec3::new(-(hw + 0.06), wall_h - 0.22, porch_z + 0.44),
        0.042,
        [0.76, 0.64, 0.48],
    );

    // 4. Timber-framed weathered plank cabin walls + framed open doorway + propped side louver shutter window!
    let wall_mid_y = (deck_y + wall_h) * 0.5;
    let wall_span_h = wall_h - deck_y;
    // Left, right & back plank walls
    add_box(&mut planks, Vec3::new(-hw, wall_mid_y, 0.0), Vec3::new(0.16, wall_span_h, hl * 2.0), [0.84, 0.76, 0.64]);
    add_box(&mut planks, Vec3::new(hw, wall_mid_y, 0.0), Vec3::new(0.16, wall_span_h, hl * 2.0), [0.86, 0.78, 0.66]);
    add_box(&mut planks, Vec3::new(0.0, wall_mid_y, -hl), Vec3::new(hw * 2.0, wall_span_h, 0.16), [0.80, 0.72, 0.60]);
    // Front wall split around framed open doorway
    add_box(&mut planks, Vec3::new(-1.05, wall_mid_y, hl), Vec3::new(1.14, wall_span_h, 0.16), [0.88, 0.80, 0.68]);
    add_box(&mut planks, Vec3::new(1.05, wall_mid_y, hl), Vec3::new(1.14, wall_span_h, 0.16), [0.88, 0.80, 0.68]);
    add_box(&mut planks, Vec3::new(0.0, wall_h - 0.16, hl), Vec3::new(1.02, 0.34, 0.16), [0.88, 0.80, 0.68]);
    // Heavy carved doorframe posts + lintel + cozy furnished interior (woven terracotta rug & wooden table!)
    add_box(&mut bark, Vec3::new(-0.50, wall_mid_y, hl + 0.04), Vec3::new(0.13, wall_span_h, 0.18), [0.58, 0.46, 0.34]);
    add_box(&mut bark, Vec3::new(0.50, wall_mid_y, hl + 0.04), Vec3::new(0.13, wall_span_h, 0.18), [0.58, 0.46, 0.34]);
    add_box(&mut bark, Vec3::new(0.0, wall_h - 0.30, hl + 0.05), Vec3::new(1.16, 0.14, 0.20), [0.60, 0.48, 0.35]);
    // Cozy woven terracotta rug & rustic wooden craft table inside the cottage (revealed when roof turns translucent!)
    add_box(&mut planks, Vec3::new(0.0, deck_y + 0.03, 0.15), Vec3::new(1.55, 0.03, 1.35), [0.84, 0.42, 0.26]);
    add_box(&mut planks, Vec3::new(0.55, deck_y + 0.62, -1.05), Vec3::new(1.25, 0.08, 0.65), [0.96, 0.84, 0.66]);
    for &(tx, tz) in &[(0.02f32, -1.30f32), (1.08, -1.30), (0.02, -0.80), (1.08, -0.80)] {
        add_box(&mut bark, Vec3::new(tx, deck_y + 0.31, tz), Vec3::new(0.08, 0.62, 0.08), [0.60, 0.48, 0.34]);
    }

    // Framed side window with dark glass + propped-open wooden shutter on the visible -X wall!
    add_box(&mut bark, Vec3::new(-hw - 0.07, wall_mid_y + 0.08, 0.15), Vec3::new(0.10, 0.72, 0.82), [0.56, 0.44, 0.32]);
    add_box(&mut bark, Vec3::new(-hw - 0.09, wall_mid_y + 0.08, 0.15), Vec3::new(0.06, 0.56, 0.64), [0.18, 0.14, 0.11]);
    // Tilted open wooden shutter awning over the side window + prop stick
    let shutter_xf = Mat4::translation(Vec3::new(-hw - 0.10, wall_mid_y + 0.42, 0.15))
        .mul(Mat4::rotation_z(-0.82));
    let mut shutter_m = MeshData::new();
    add_box(&mut shutter_m, Vec3::new(0.0, -0.32, 0.0), Vec3::new(0.07, 0.64, 0.68), [0.88, 0.74, 0.56]);
    planks.append_transformed(&shutter_m, shutter_xf, [1.0, 1.0, 1.0]);
    add_beam(
        &mut bark,
        Vec3::new(-hw - 0.08, wall_mid_y - 0.20, 0.15),
        Vec3::new(-hw - 0.48, wall_mid_y + 0.16, 0.15),
        0.022,
        [0.72, 0.60, 0.44],
    );

    // Corner structural log columns + horizontal eave rafters
    for &x in &[-hw - 0.04, hw + 0.04] {
        for &z in &[-hl - 0.04, hl + 0.04] {
            add_tapered_tube(
                &mut bark,
                deck_y - 0.04,
                wall_h + 0.08,
                0.11,
                0.10,
                8,
                1,
                [0.64, 0.52, 0.38],
                [0.72, 0.60, 0.45],
                false,
                true,
                Mat4::translation(Vec3::new(x, 0.0, z)),
            );
        }
    }

    // 5. Handcrafted 3-course overlapping, sun-baked golden palm-thatch roof with organically
    //    ragged wavy eave hems + exposed weathered timber rafters underneath!
    let eave_x = hw + 0.86;
    let z_back = -hl - 0.58;
    let z_front = porch_z + 0.52;
    let eave_y = wall_h - 0.28;
    let segs_z = if handheld { 8usize } else { 16usize };

    // Three stepped overlapping thatch courses (lower skirt, mid layer, upper crest cap)
    let courses: &[(f32, f32, f32, f32)] = &[
        (0.00, 0.42, 0.14, 1.08), // Upper thick thatch layer near ridge
        (0.32, 0.72, 0.07, 1.00), // Mid overlapping straw course
        (0.60, 1.00, 0.00, 0.92), // Lower overhanging ragged eave skirt
    ];

    for (ci, &(vs0, vs1, lift, lum)) in courses.iter().enumerate() {
        let segs_s = if handheld { 2usize } else { 4usize };
        for &sgn in &[-1.0f32, 1.0] {
            let base = thatch.vertices.len() as u32;
            let stride = (segs_s + 1) as u32;
            for iz in 0..=segs_z {
                let vz = iz as f32 / segs_z as f32;
                let z = z_back + vz * (z_front - z_back);
                let saddle = -(vz * PI).sin() * 0.08;
                // Natural hand-cut straw rag wave along the bottom hem of each course!
                let rag = (hash2(iz as i32 + ci as i32 * 31, if sgn > 0.0 { 11 } else { 29 }) - 0.5) * 0.14;
                for is in 0..=segs_s {
                    let lt = is as f32 / segs_s as f32;
                    let is_hem = is == segs_s;
                    let vs = (vs0 + (vs1 - vs0) * lt + if is_hem { rag * 0.35 } else { 0.0 }).clamp(0.0, 1.05);
                    let flare_y = (vs.min(1.0) * PI).sin() * (-0.18);
                    let flare_x = vs.powf(0.92) * eave_x + if is_hem { 0.04 } else { 0.0 };
                    let thick = lift + (1.0 - lt) * 0.03 + if is_hem { 0.04 } else { 0.0 };
                    let x = sgn * flare_x;
                    let y = peak_h * (1.0 - vs) + eave_y * vs + flare_y + saddle * (1.0 - vs * 0.5) + thick;
                    let ao = (0.76 + 0.24 * (1.0 - lt * 0.45)) * lum;
                    // Warm sun-baked golden honey straw tint (transforms cool grey reed scan into golden island thatch!)
                    thatch.vertices.push(WorldVertex {
                        pos: [x, y, z],
                        normal: [sgn * 0.68, 0.74, 0.0],
                        uv: [vz * 3.2, vs * 2.4],
                        color: [ao * 1.42, ao * 1.16, ao * 0.76, 0.0],
                    });
                }
            }
            for iz in 0..segs_z as u32 {
                for is in 0..segs_s as u32 {
                    let a = base + iz * stride + is;
                    let b = a + 1;
                    let c = a + stride;
                    let d = c + 1;
                    if sgn > 0.0 {
                        push_tri(&mut thatch, a, c, b);
                        push_tri(&mut thatch, b, c, d);
                    } else {
                        push_tri(&mut thatch, a, b, c);
                        push_tri(&mut thatch, b, d, c);
                    }
                }
            }
        }
    }
    recompute_smooth_normals(&mut thatch);

    // Bundled woven golden thatch ridge crest + bamboo cross-binders!
    add_beam(
        &mut thatch,
        Vec3::new(0.0, peak_h + 0.16, z_back - 0.08),
        Vec3::new(0.0, peak_h + 0.16, z_front + 0.08),
        0.22,
        [1.34, 1.06, 0.68],
    );
    // Exposed weathered timber rafters poking out along the eaves + crossed rustic gable finials!
    if !handheld {
        for ir in 0..6 {
            let t = ir as f32 / 5.0;
            let rz = z_back + 0.18 + t * (z_front - z_back - 0.36);
            for &sgn in &[-1.0f32, 1.0] {
                add_beam(
                    &mut bark,
                    Vec3::new(sgn * (hw * 0.5), peak_h * 0.5 + wall_h * 0.5 - 0.10, rz),
                    Vec3::new(sgn * (eave_x + 0.06), eave_y - 0.10, rz),
                    0.040,
                    [0.62, 0.50, 0.36],
                );
            }
        }
    }
    for &z in &[z_back + 0.06, z_front - 0.06] {
        for &sgn in &[-1.0f32, 1.0] {
            add_beam(
                &mut bark,
                Vec3::new(sgn * (eave_x + 0.06), eave_y - 0.04, z),
                Vec3::new(-sgn * 0.32, peak_h + 0.50, z),
                0.058,
                [0.72, 0.58, 0.42],
            );
        }
        // Timber gable fill triangle tucked cleanly under roof overhang
        let s = if z > 0.0 { 1.0 } else { -1.0 };
        let b = planks.vertices.len() as u32;
        let p0 = Vec3::new(0.0, peak_h - 0.06, if z > 0.0 { hl } else { -hl });
        let p1 = Vec3::new(-hw * s, wall_h - 0.04, if z > 0.0 { hl } else { -hl });
        let p2 = Vec3::new(hw * s, wall_h - 0.04, if z > 0.0 { hl } else { -hl });
        let n = [0.0, 0.0, s];
        planks.vertices.push(WorldVertex { pos: p0.to_array(), normal: n, uv: [0.5, 0.0], color: [0.76, 0.68, 0.56, 0.0] });
        planks.vertices.push(WorldVertex { pos: p1.to_array(), normal: n, uv: [0.0, 1.0], color: [0.72, 0.64, 0.52, 0.0] });
        planks.vertices.push(WorldVertex { pos: p2.to_array(), normal: n, uv: [1.0, 1.0], color: [0.72, 0.64, 0.52, 0.0] });
        push_tri(&mut planks, b, b + 1, b + 2);
    }

    (planks, bark, thatch)
}

/// Hand-hewn split-rail timber fence segment along local X (`-len/2..+len/2`), posts buried `-0.35m` below ground!
pub fn build_fence_segment(len: f32) -> MeshData {
    build_fence_segment_lod(len, false)
}

pub fn build_fence_segment_lod(len: f32, handheld: bool) -> MeshData {
    let mut m = MeshData::new();
    let half = len * 0.5;
    let p_segs = if handheld { 5usize } else { 7usize };
    // Two sturdy rough-hewn vertical posts sunk deep into sand/grass
    add_tapered_tube(
        &mut m,
        -0.38,
        1.04,
        0.095,
        0.082,
        p_segs,
        1,
        [0.64, 0.56, 0.44],
        [0.92, 0.84, 0.70],
        false,
        true,
        Mat4::translation(Vec3::new(-half, 0.0, 0.0)),
    );
    add_tapered_tube(
        &mut m,
        -0.38,
        1.08,
        0.092,
        0.080,
        p_segs,
        1,
        [0.64, 0.56, 0.44],
        [0.94, 0.86, 0.72],
        false,
        true,
        Mat4::translation(Vec3::new(half, 0.0, 0.0)),
    );
    // Two horizontal split rails spanning across posts with hemp rope lashings at every joint!
    add_beam(
        &mut m,
        Vec3::new(-half - 0.16, 0.82, 0.03),
        Vec3::new(half + 0.16, 0.85, 0.02),
        0.056,
        [0.96, 0.88, 0.74],
    );
    add_beam(
        &mut m,
        Vec3::new(-half - 0.14, 0.44, -0.02),
        Vec3::new(half + 0.14, 0.42, 0.03),
        0.054,
        [0.86, 0.78, 0.65],
    );
    // Hemp rope lashing wraps where rails cross the posts
    for &px in &[-half, half] {
        for &py in &[0.83f32, 0.43] {
            add_ellipsoid(
                &mut m,
                0.11,
                0.085,
                0.115,
                if handheld { 3 } else { 5 },
                if handheld { 5 } else { 8 },
                [0.94, 0.84, 0.60],
                Mat4::translation(Vec3::new(px, py, 0.01)),
                |_| 1.0,
            );
        }
    }
    m
}

/// Charming small weathered oak plank jetty / landing pier for the cove lagoon:
/// returns `(plank_deck, mossy_timber_pilings_and_bollard)`.
pub fn build_wooden_jetty() -> (MeshData, MeshData) {
    let mut planks = MeshData::new();
    let mut pilings = MeshData::new();
    let len = 2.75f32;
    let half_w = 0.62f32;
    let deck_y = 0.28f32;

    // 6 weathered timber pilings driven deep into the lagoon bed
    for &z in &[-0.95f32, 0.0, 1.05] {
        for &sgn in &[-1.0f32, 1.0] {
            let is_bollard = z > 0.8 && sgn > 0.0;
            let top_y = if is_bollard { deck_y + 0.56 } else { deck_y + 0.18 };
            add_tapered_tube(
                &mut pilings,
                -1.65,
                top_y,
                0.105,
                0.092,
                8,
                2,
                [0.34, 0.32, 0.24],
                [0.74, 0.64, 0.50],
                false,
                true,
                Mat4::translation(Vec3::new(sgn * (half_w - 0.06), 0.0, z)),
            );
            if is_bollard {
                // Coiled mooring rope around the outer bollard post!
                add_ellipsoid(
                    &mut pilings,
                    0.135,
                    0.07,
                    0.135,
                    6,
                    10,
                    [0.95, 0.84, 0.58],
                    Mat4::translation(Vec3::new(sgn * (half_w - 0.06), deck_y + 0.34, z)),
                    |_| 1.0,
                );
            }
        }
    }
    // Two longitudinal stringer beams under deck
    for &sgn in &[-1.0f32, 1.0] {
        add_box(
            &mut pilings,
            Vec3::new(sgn * (half_w - 0.14), deck_y - 0.09, 0.05),
            Vec3::new(0.11, 0.11, len),
            [0.62, 0.52, 0.38],
        );
    }
    // 10 individually slightly varied weathered oak deck planks with authentic narrow gaps
    for k in 0..10 {
        let z = -len * 0.46 + k as f32 * (len / 9.8);
        let jx = (hash2(k, 17) - 0.5) * 0.04;
        let shade = 0.86 + hash2(k, 43) * 0.20;
        add_box(
            &mut planks,
            Vec3::new(jx, deck_y, z),
            Vec3::new(half_w * 2.04, 0.075, 0.23),
            [shade * 0.96, shade * 0.88, shade * 0.74],
        );
    }
    (planks, pilings)
}

/// Handcrafted curved oak-stave island storage barrel with forged iron bands:
/// returns `(oak_staves_body, forged_iron_hoops)`.
pub fn build_wooden_barrel() -> (MeshData, MeshData) {
    build_wooden_barrel_lod(false)
}

pub fn build_wooden_barrel_lod(handheld: bool) -> (MeshData, MeshData) {
    let mut wood = MeshData::new();
    let mut hoops = MeshData::new();
    let h = 0.84f32;
    let rings = if handheld { 4usize } else { 8usize };
    let segs = if handheld { 8usize } else { 14usize };
    let stride = (segs + 1) as u32;

    // Bulging oak-stave barrel body
    for ri in 0..=rings {
        let t = ri as f32 / rings as f32;
        let y = t * h;
        let bulge = (t * PI).sin();
        let rad = 0.245 + 0.068 * bulge;
        let ao = 0.72 + 0.28 * (0.35 + 0.65 * t);
        for si in 0..=segs {
            let u = si as f32 / segs as f32;
            let a = u * TAU;
            let (sa, ca) = a.sin_cos();
            let stave_rib = ((u * 12.0 * TAU).cos() * 0.5 + 0.5) * 0.006;
            let r = rad + stave_rib;
            let n = Vec3::new(ca, (0.5 - t) * 0.36, sa).normalize();
            wood.vertices.push(WorldVertex {
                pos: [ca * r, y, sa * r],
                normal: n.to_array(),
                uv: [u * 2.5, t * 1.6],
                color: [ao * 1.02, ao * 0.88, ao * 0.70, 0.0],
            });
        }
    }
    for ri in 0..rings as u32 {
        for si in 0..segs as u32 {
            let a = ri * stride + si;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            push_tri(&mut wood, a, c, b);
            push_tri(&mut wood, b, c, d);
        }
    }
    // Recessed oak lid + raised top rim lip
    add_tapered_tube(
        &mut wood,
        h - 0.05,
        h - 0.02,
        0.238,
        0.238,
        segs,
        1,
        [0.82, 0.70, 0.54],
        [0.86, 0.74, 0.58],
        false,
        true,
        Mat4::IDENTITY,
    );
    // Forged dark-iron barrel hoops wrapping cleanly around the staves
    for &t in &[0.12f32, 0.32, 0.68, 0.88] {
        let y = t * h;
        let rad = 0.245 + 0.068 * (t * PI).sin() + 0.011;
        add_tapered_tube(
            &mut hoops,
            y - 0.024,
            y + 0.024,
            rad,
            rad,
            segs,
            1,
            [0.24, 0.23, 0.22],
            [0.28, 0.27, 0.25],
            false,
            false,
            Mat4::IDENTITY,
        );
    }
    (wood, hoops)
}

/// Stone-ring campfire: returns `(stone_ring_and_ash, logs_mesh, glowing_ember_core)`.
pub fn build_campfire() -> (MeshData, MeshData, MeshData) {
    build_campfire_lod(false)
}

pub fn build_campfire_lod(handheld: bool) -> (MeshData, MeshData, MeshData) {
    let mut stones = MeshData::new();
    let mut logs = MeshData::new();
    let mut embers = MeshData::new();

    // River boulders embedded in a natural circle (3x5 low-poly on Handheld saves >3,200 tris!)
    let n_stones = if handheld { 8 } else { 13 };
    for k in 0..n_stones {
        let ang = k as f32 * (TAU / n_stones as f32) + (hash2(k, 7) - 0.5) * 0.12;
        let rad = 0.84 + (hash2(k, 19) - 0.5) * 0.10;
        let sx = 0.24 + hash2(k, 31) * 0.08;
        let sy = 0.18 + hash2(k, 43) * 0.07;
        let sz = 0.22 + hash2(k, 59) * 0.07;
        let xf = Mat4::translation(Vec3::new(ang.cos() * rad, -0.04, ang.sin() * rad))
            .mul(Mat4::rotation_y(ang));
        if handheld {
            add_ellipsoid(
                &mut stones,
                sx,
                sy,
                sz,
                3,
                5,
                [0.92, 0.88, 0.82],
                xf.mul(Mat4::translation(Vec3::new(0.0, sy * 0.42, 0.0))),
                |d| 0.85 + 0.24 * fbm2(d.x * 2.1 + k as f32, d.z * 2.1, 2),
            );
        } else {
            let stone = build_boulder(300 + k, sx, sy, sz, [0.92, 0.88, 0.82]);
            stones.append_transformed(&stone, xf, [1.0, 1.0, 1.0]);
        }
    }
    // Dark charred earth/ash pit mound inside stone ring
    add_ellipsoid(
        &mut stones,
        0.78,
        0.10,
        0.78,
        if handheld { 4 } else { 6 },
        if handheld { 8 } else { 12 },
        [0.18, 0.15, 0.13],
        Mat4::translation(Vec3::new(0.0, 0.02, 0.0)),
        |_| 1.0,
    );

    // 5 crossed firewood logs leaning into the glowing center
    for k in 0..5 {
        let ang = k as f32 * (TAU / 5.0) + 0.3;
        let p0 = Vec3::new(ang.cos() * 0.62, 0.03, ang.sin() * 0.62);
        let p1 = Vec3::new(-ang.cos() * 0.16, 0.44 + (k % 2) as f32 * 0.08, -ang.sin() * 0.16);
        add_beam(&mut logs, p0, p1, 0.075, [0.52, 0.36, 0.24]);
    }

    // Glowing molten-orange ember bed core
    add_ellipsoid(
        &mut embers,
        0.38,
        0.14,
        0.38,
        if handheld { 4 } else { 6 },
        if handheld { 7 } else { 10 },
        [1.0, 0.55, 0.14],
        Mat4::translation(Vec3::new(0.0, 0.14, 0.0)),
        |d| 0.85 + 0.3 * fbm2(d.x * 4.0, d.z * 4.0, 2),
    );

    (stones, logs, embers)
}

/// Graceful clinker-curved wooden rowboat (tapered bow & stern, hollow interior, 3 benches, 2 oars).
pub fn build_rowboat() -> MeshData {
    build_rowboat_lod(false)
}

pub fn build_rowboat_lod(handheld: bool) -> MeshData {
    let mut m = MeshData::new();
    let len = 3.2f32;
    let max_w = 0.72f32;
    let depth = 0.54f32;
    let segs_l = if handheld { 7usize } else { 12usize };
    let segs_c = if handheld { 5usize } else { 8usize };

    // Cross-section from port gunwale (-1) -> keel (0) -> starboard gunwale (+1)
    let hull_pt = |u: f32, s: f32, inner: bool| -> Vec3 {
        let z = (u - 0.5) * len;
        let beam_env = (u * PI).sin().powf(0.68);
        let sheer = ((u - 0.5).abs() * 2.0).powf(2.0) * 0.20;
        let w = max_w * beam_env * if inner { 0.89 } else { 1.0 };
        let x = s * w;
        let y_bot = -0.18 + sheer * 0.45 + if inner { 0.07 } else { 0.0 };
        let y_top = depth + sheer;
        let y = y_bot + (y_top - y_bot) * s.abs().powf(1.65);
        Vec3::new(x, y, z)
    };

    for &inner in &[false, true] {
        let base = m.vertices.len() as u32;
        let stride = (segs_c + 1) as u32;
        for il in 0..=segs_l {
            let u = il as f32 / segs_l as f32;
            for ic in 0..=segs_c {
                let v = ic as f32 / segs_c as f32;
                let s = v * 2.0 - 1.0;
                let p = hull_pt(u, s, inner);
                let shade = if inner { 0.62 + 0.24 * s.abs() } else { 0.78 + 0.22 * s.abs() };
                m.vertices.push(WorldVertex {
                    pos: p.to_array(),
                    normal: [0.0, 1.0, 0.0],
                    uv: [u * 3.0, v * 2.0],
                    color: [shade * 0.96, shade * 0.88, shade * 0.76, 0.0],
                });
            }
        }
        for il in 0..segs_l as u32 {
            for ic in 0..segs_c as u32 {
                let a = base + il * stride + ic;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                if inner {
                    push_tri(&mut m, a, b, c);
                    push_tri(&mut m, b, d, c);
                } else {
                    push_tri(&mut m, a, c, b);
                    push_tri(&mut m, b, c, d);
                }
            }
        }
    }
    recompute_smooth_normals(&mut m);

    // 3 wooden seat thwarts across hull
    for &u in &[0.26f32, 0.50, 0.74] {
        let z = (u - 0.5) * len;
        let bw = max_w * (u * PI).sin().powf(0.68) * 1.72;
        add_box(&mut m, Vec3::new(0.0, 0.32, z), Vec3::new(bw, 0.06, 0.26), [0.95, 0.86, 0.72]);
    }
    // 2 wooden oars resting along the gunwales
    for &sgn in &[-1.0f32, 1.0] {
        add_beam(
            &mut m,
            Vec3::new(sgn * 0.34, 0.42, -1.05),
            Vec3::new(sgn * 0.62, 0.56, 1.15),
            0.032,
            [1.04, 0.92, 0.74],
        );
        add_box(
            &mut m,
            Vec3::new(sgn * 0.66, 0.58, 1.28),
            Vec3::new(0.14, 0.03, 0.42),
            [1.08, 0.95, 0.76],
        );
    }

    m
}

/// Smooth handcrafted sculpted 3D farm hen with folded wings, fanned tail, comb, wattles & warm cream plumage.
pub fn build_hen() -> MeshData {
    build_hen_lod(false)
}

pub fn build_hen_lod(handheld: bool) -> MeshData {
    let mut m = MeshData::new();
    let (sh, sl, mh, ml) = if handheld { (4usize, 6usize, 3usize, 5usize) } else { (8usize, 12usize, 6usize, 10usize) };
    // Plump warm cream-buff feathered torso
    add_ellipsoid(&mut m, 0.165, 0.155, 0.225, sh, sl, [0.97, 0.93, 0.84], Mat4::translation(Vec3::new(0.0, 0.25, 0.0)), |_| 1.0);
    // Sculpted folded side wings with warm golden-cream shading
    for &sgn in &[-1.0f32, 1.0] {
        add_ellipsoid(
            &mut m,
            0.055,
            0.105,
            0.165,
            mh,
            ml,
            [0.89, 0.82, 0.70],
            Mat4::translation(Vec3::new(sgn * 0.135, 0.26, -0.02))
                .mul(Mat4::rotation_z(sgn * -0.18))
                .mul(Mat4::rotation_x(-0.15)),
            |_| 1.0,
        );
    }
    // Upright curved neck & head
    add_ellipsoid(&mut m, 0.075, 0.11, 0.08, mh, ml, [0.99, 0.96, 0.89], Mat4::translation(Vec3::new(0.0, 0.40, 0.16)), |_| 1.0);
    add_ellipsoid(&mut m, 0.066, 0.068, 0.076, mh, ml, [1.0, 0.97, 0.91], Mat4::translation(Vec3::new(0.0, 0.49, 0.19)), |_| 1.0);
    // Tiny glossy dark eyes (desktop close-up detail)
    if !handheld {
        for &sgn in &[-1.0f32, 1.0] {
            add_ellipsoid(&mut m, 0.012, 0.012, 0.012, 4, 6, [0.08, 0.07, 0.06], Mat4::translation(Vec3::new(sgn * 0.054, 0.505, 0.225)), |_| 1.0);
        }
    }
    // Bright crimson comb & tiny twin wattles under beak
    add_ellipsoid(&mut m, 0.022, 0.048, 0.060, mh, ml, [0.88, 0.16, 0.12], Mat4::translation(Vec3::new(0.0, 0.56, 0.19)), |_| 1.0);
    if !handheld {
        add_ellipsoid(&mut m, 0.024, 0.028, 0.020, 4, 6, [0.85, 0.14, 0.11], Mat4::translation(Vec3::new(0.0, 0.445, 0.245)), |_| 1.0);
    }
    // Warm golden-orange beak
    add_tapered_tube(
        &mut m,
        0.0,
        0.078,
        0.026,
        0.004,
        if handheld { 4 } else { 6 },
        1,
        [0.94, 0.65, 0.16],
        [0.98, 0.74, 0.22],
        false,
        true,
        Mat4::translation(Vec3::new(0.0, 0.48, 0.25)).mul(Mat4::rotation_x(PI * 0.52)),
    );
    // Layered fanned tail feathers
    for &ang in if handheld { &[-0.16f32, 0.16][..] } else { &[-0.22f32, 0.0, 0.22][..] } {
        add_ellipsoid(
            &mut m,
            0.055,
            0.135,
            0.045,
            mh,
            ml,
            [0.86, 0.78, 0.66],
            Mat4::translation(Vec3::new(ang * 0.18, 0.37, -0.21))
                .mul(Mat4::rotation_y(ang))
                .mul(Mat4::rotation_x(-0.48)),
            |_| 1.0,
        );
    }
    // Two slender golden-yellow legs & feet
    for &sx in &[-0.055f32, 0.055] {
        add_beam(&mut m, Vec3::new(sx, -0.02, 0.01), Vec3::new(sx, 0.15, 0.0), 0.016, [0.88, 0.68, 0.24]);
    }
    m
}

/// Helper: smooth tapered beam between two arbitrary 3D points.
pub fn add_beam(m: &mut MeshData, a: Vec3, b: Vec3, radius: f32, color: [f32; 3]) {
    let d = b - a;
    let len = d.length();
    if len < 1e-4 {
        return;
    }
    let up = d * (1.0 / len);
    let ref_v = if up.y.abs() < 0.95 { Vec3::Y } else { Vec3::new(1.0, 0.0, 0.0) };
    let right = up.cross(ref_v).normalize();
    let fwd = right.cross(up).normalize();
    let xform = Mat4 {
        cols: [
            [right.x, right.y, right.z, 0.0],
            [up.x, up.y, up.z, 0.0],
            [fwd.x, fwd.y, fwd.z, 0.0],
            [a.x, a.y, a.z, 1.0],
        ],
    };
    add_tapered_tube(m, 0.0, len, radius, radius * 0.94, 7, 1, color, color, true, true, xform);
}

/// Helper: simple axis-aligned box for wooden planks/thwarts/interior dark backing.
pub fn add_box(m: &mut MeshData, center: Vec3, size: Vec3, color: [f32; 3]) {
    let hx = size.x * 0.5;
    let hy = size.y * 0.5;
    let hz = size.z * 0.5;
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.0, 1.0, 0.0], [[-hx, hy, -hz], [-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz]]),
        ([0.0, -1.0, 0.0], [[-hx, -hy, hz], [-hx, -hy, -hz], [hx, -hy, -hz], [hx, -hy, hz]]),
        ([1.0, 0.0, 0.0], [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]]),
        ([-1.0, 0.0, 0.0], [[-hx, -hy, -hz], [-hx, -hy, hz], [-hx, hy, hz], [-hx, hy, -hz]]),
        ([0.0, 0.0, 1.0], [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]]),
        ([0.0, 0.0, -1.0], [[hx, -hy, -hz], [-hx, -hy, -hz], [-hx, hy, -hz], [hx, hy, -hz]]),
    ];
    let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for (n, pts) in faces {
        let base = m.vertices.len() as u32;
        for (p, uv) in pts.iter().zip(uvs.iter()) {
            m.vertices.push(WorldVertex {
                pos: [center.x + p[0], center.y + p[1], center.z + p[2]],
                normal: n,
                uv: *uv,
                color: [color[0], color[1], color[2], 0.0],
            });
        }
        push_tri(m, base, base + 1, base + 2);
        push_tri(m, base, base + 2, base + 3);
    }
}

/// Compact crafted PBR-ready low-poly camp props for handheld mode (merge into shared Planks/Wood/Solid
/// batches with ZERO extra GPU draw calls and refined miniature detail!).
pub fn build_crate_lite() -> MeshData {
    let mut m = MeshData::new();
    // Recessed inner slats + raised corner framing posts & diagonal timber cross-brace
    add_box(&mut m, Vec3::new(0.0, 0.28, 0.0), Vec3::new(0.50, 0.50, 0.50), [0.84, 0.74, 0.58]);
    for &y in &[0.04f32, 0.52] {
        add_box(&mut m, Vec3::new(0.0, y, 0.0), Vec3::new(0.58, 0.07, 0.58), [0.96, 0.85, 0.68]);
    }
    for &sx in &[-0.255f32, 0.255] {
        for &sz in &[-0.255f32, 0.255] {
            add_box(&mut m, Vec3::new(sx, 0.28, sz), Vec3::new(0.07, 0.54, 0.07), [0.92, 0.81, 0.64]);
        }
    }
    m
}

pub fn build_chest_lite() -> (MeshData, MeshData) {
    let mut wood = MeshData::new();
    let mut brass = MeshData::new();
    add_box(&mut wood, Vec3::new(0.0, 0.20, 0.0), Vec3::new(0.84, 0.40, 0.50), [0.74, 0.52, 0.34]);
    // Curved arched timber chest lid
    add_tapered_tube(
        &mut wood,
        -0.42,
        0.42,
        0.245,
        0.245,
        8,
        1,
        [0.82, 0.58, 0.38],
        [0.82, 0.58, 0.38],
        true,
        true,
        Mat4::translation(Vec3::new(0.0, 0.40, 0.0)).mul(Mat4::rotation_z(PI * 0.5)),
    );
    for &x in &[-0.30f32, 0.30] {
        add_box(&mut brass, Vec3::new(x, 0.22, 0.0), Vec3::new(0.06, 0.44, 0.53), [0.84, 0.68, 0.30]);
        add_tapered_tube(
            &mut brass,
            -0.03,
            0.03,
            0.256,
            0.256,
            8,
            1,
            [0.88, 0.72, 0.34],
            [0.88, 0.72, 0.34],
            false,
            false,
            Mat4::translation(Vec3::new(x, 0.40, 0.0)).mul(Mat4::rotation_z(PI * 0.5)),
        );
    }
    add_box(&mut brass, Vec3::new(0.0, 0.38, 0.265), Vec3::new(0.11, 0.13, 0.04), [0.95, 0.78, 0.36]);
    (wood, brass)
}

pub fn build_stump_lite() -> MeshData {
    let mut m = MeshData::new();
    add_tapered_tube(&mut m, -0.08, 0.54, 0.34, 0.25, 7, 1, [0.58, 0.46, 0.34], [0.92, 0.78, 0.58], false, true, Mat4::IDENTITY);
    m
}

pub fn build_basket_lite(r: f32, h: f32, tint: [f32; 3]) -> MeshData {
    let mut m = MeshData::new();
    add_tapered_tube(&mut m, 0.0, h, r * 0.78, r, 7, 1, [tint[0] * 0.85, tint[1] * 0.85, tint[2] * 0.85], tint, false, true, Mat4::IDENTITY);
    m
}

pub fn build_lantern_frame_lite() -> MeshData {
    let mut m = MeshData::new();
    add_box(&mut m, Vec3::new(0.0, 0.04, 0.0), Vec3::new(0.24, 0.06, 0.24), [0.44, 0.34, 0.24]);
    add_box(&mut m, Vec3::new(0.0, 0.40, 0.0), Vec3::new(0.26, 0.07, 0.26), [0.46, 0.36, 0.24]);
    for &sx in &[-0.10f32, 0.10] {
        for &sz in &[-0.10f32, 0.10] {
            add_box(&mut m, Vec3::new(sx, 0.22, sz), Vec3::new(0.03, 0.34, 0.03), [0.40, 0.30, 0.22]);
        }
    }
    m
}

/// Unit XZ quad (`[-radius..+radius]`, UV `[0..1]`) used with `soft_shadow_texture()` for
/// smooth terrain-conforming Gaussian ground-contact AO shadows (zero hard polygon edge!).
pub fn build_contact_disc(radius: f32) -> MeshData {
    let mut m = MeshData::new();
    let pts = [
        ([-radius, 0.0, -radius], [0.0, 0.0]),
        ([-radius, 0.0,  radius], [0.0, 1.0]),
        ([ radius, 0.0,  radius], [1.0, 1.0]),
        ([ radius, 0.0, -radius], [1.0, 0.0]),
    ];
    for &(pos, uv) in &pts {
        m.vertices.push(WorldVertex {
            pos,
            normal: [0.0, 1.0, 0.0],
            uv,
            color: [1.0, 1.0, 1.0, 0.0],
        });
    }
    push_tri(&mut m, 0, 1, 2);
    push_tri(&mut m, 0, 2, 3);
    m
}
