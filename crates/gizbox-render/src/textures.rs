//! Seamless toroidal procedural PBR surface textures (albedo + micro-height + alpha-cutout palm frond).
//! Pure Rust, zero external files, mathematically seamless tiling across any 3D surface.

#[inline]
fn hash_tile(ix: i32, iy: i32, period: i32, seed: u32) -> f32 {
    let wx = ix.rem_euclid(period) as u32;
    let wy = iy.rem_euclid(period) as u32;
    let mut n = wx.wrapping_mul(374_761_393)
        ^ wy.wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_442_695_041);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn tile_noise(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let x = u * period as f32;
    let y = v * period as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash_tile(ix, iy, period, seed);
    let b = hash_tile(ix + 1, iy, period, seed);
    let c = hash_tile(ix, iy + 1, period, seed);
    let d = hash_tile(ix + 1, iy + 1, period, seed);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}

fn tile_fbm(u: f32, v: f32, base_period: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    let mut p = base_period;
    for oct in 0..octaves {
        sum += tile_noise(u, v, p, seed.wrapping_add(oct * 97)) * amp;
        norm += amp;
        p *= 2;
        amp *= 0.5;
    }
    sum / norm.max(1e-5)
}

fn tile_voronoi(u: f32, v: f32, period: i32, seed: u32) -> (f32, f32) {
    let x = u * period as f32;
    let y = v * period as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let mut d1 = 9.0f32;
    let mut d2 = 9.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let ox = hash_tile(cx, cy, period, seed);
            let oy = hash_tile(cx, cy, period, seed.wrapping_add(313));
            let px = cx as f32 + ox - x;
            let py = cy as f32 + oy - y;
            let d = (px * px + py * py).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2)
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Seamless sunlit golden tropical beach sand with subtle wind ripples & shell/quartz micro-grain.
/// Alpha carries micro-height for splat blending & normal detail.
pub fn gen_sand_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            let warp = tile_fbm(u, v, 4, 3, 11) * 0.25;
            let ripple = ((u * 8.0 + v * 2.0 + warp * 3.0) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let macro_n = tile_fbm(u, v, 6, 4, 23);
            let fine = tile_noise(u, v, 64, 41);
            let speck = tile_noise(u, v, 128, 73);

            let mut r = 0.88 + (macro_n - 0.5) * 0.12 + (ripple - 0.5) * 0.065 + (fine - 0.5) * 0.06;
            let mut g = 0.75 + (macro_n - 0.5) * 0.11 + (ripple - 0.5) * 0.055 + (fine - 0.5) * 0.05;
            let mut b = 0.50 + (macro_n - 0.5) * 0.09 + (ripple - 0.5) * 0.042 + (fine - 0.5) * 0.04;

            // Occasional tiny pale shell chips & dark mineral pebbles
            if speck > 0.965 {
                r += 0.11;
                g += 0.10;
                b += 0.09;
            } else if speck < 0.032 {
                r *= 0.68;
                g *= 0.66;
                b *= 0.64;
            }

            let h = (0.45 * ripple + 0.35 * macro_n + 0.20 * fine).clamp(0.0, 1.0);
            let i = ((y * size + x) * 4) as usize;
            out[i] = to_u8(r);
            out[i + 1] = to_u8(g);
            out[i + 2] = to_u8(b);
            out[i + 3] = to_u8(h);
        }
    }
    out
}

/// Seamless lush sunlit coastal meadow grass with warm soil patches & fine grass blade clumps.
pub fn gen_grass_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            let patch = tile_fbm(u, v, 5, 4, 101);
            let tuft = tile_fbm(u, v, 18, 4, 131);
            let blade = tile_noise(u, v, 128, 157);
            let dry = ((patch - 0.53) * 2.8).clamp(0.0, 1.0);

            // Deep, natural olive-emerald tropical coastal meadow (NOT bright pastel neon green!)
            let mut r = 0.19 + tuft * 0.15 + blade * 0.05;
            let mut g = 0.30 + tuft * 0.19 + blade * 0.07;
            let mut b = 0.09 + tuft * 0.06 + blade * 0.025;

            // Sunlit dry sandy-earth tufts blended naturally into meadow
            r = r * (1.0 - dry * 0.62) + 0.50 * (dry * 0.62);
            g = g * (1.0 - dry * 0.62) + 0.42 * (dry * 0.62);
            b = b * (1.0 - dry * 0.62) + 0.21 * (dry * 0.62);

            let h = (0.25 + 0.45 * tuft + 0.30 * blade - dry * 0.18).clamp(0.0, 1.0);
            let i = ((y * size + x) * 4) as usize;
            out[i] = to_u8(r);
            out[i + 1] = to_u8(g);
            out[i + 2] = to_u8(b);
            out[i + 3] = to_u8(h);
        }
    }
    out
}

/// Seamless weathered warm coastal volcanic rock & amber-grey reef stone.
pub fn gen_rock_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            let (d1, d2) = tile_voronoi(u, v, 10, 211);
            let crack = ((d2 - d1) * 5.0).clamp(0.0, 1.0);
            let n = tile_fbm(u, v, 8, 4, 229);
            let grit = tile_noise(u, v, 80, 251);
            let moss = ((tile_fbm(u, v, 6, 3, 277) - 0.62) * 3.0).clamp(0.0, 1.0);

            let shade = 0.52 + 0.48 * crack;
            let mut r = (0.48 + (n - 0.5) * 0.22 + (grit - 0.5) * 0.08) * shade;
            let mut g = (0.41 + (n - 0.5) * 0.18 + (grit - 0.5) * 0.07) * shade;
            let mut b = (0.31 + (n - 0.5) * 0.14 + (grit - 0.5) * 0.06) * shade;

            // Subtle warm olive moss tucked into crevices
            r = r * (1.0 - moss * 0.35) + 0.28 * (moss * 0.35);
            g = g * (1.0 - moss * 0.35) + 0.38 * (moss * 0.35);
            b = b * (1.0 - moss * 0.35) + 0.16 * (moss * 0.35);

            let h = (0.55 * crack + 0.30 * n + 0.15 * grit).clamp(0.0, 1.0);
            let i = ((y * size + x) * 4) as usize;
            out[i] = to_u8(r);
            out[i + 1] = to_u8(g);
            out[i + 2] = to_u8(b);
            out[i + 3] = to_u8(h);
        }
    }
    out
}

/// Seamless water ripple slope (R, G) + organic feathery ocean seafoam turbulence (B).
pub fn gen_water_noise_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            let rx = tile_fbm(u, v, 8, 4, 307);
            let rz = tile_fbm(u, v, 8, 4, 353);
            // Domain-warped multi-octave frothy ocean foam (organic wisps, NOT geometric giraffe cells!)
            let wu = (u + (rx - 0.5) * 0.14).rem_euclid(1.0);
            let wv = (v + (rz - 0.5) * 0.14).rem_euclid(1.0);
            let f1 = tile_fbm(wu, wv, 10, 5, 419);
            let f2 = tile_fbm(u, v, 24, 3, 463);
            let (d1, d2) = tile_voronoi(wu, wv, 18, 389);
            let lace = 1.0 - ((d2 - d1) * 3.8).clamp(0.0, 1.0);
            let foam = (f1 * 0.56 + f2 * 0.26 + lace * f1 * 0.34).clamp(0.0, 1.0);

            let i = ((y * size + x) * 4) as usize;
            out[i] = to_u8(rx);
            out[i + 1] = to_u8(rz);
            out[i + 2] = to_u8(foam);
            out[i + 3] = 255;
        }
    }
    out
}

/// Seamless fibrous rough weathered tropical timber & palm bark.
pub fn gen_wood_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            let streak = tile_fbm(u, v * 0.25, 16, 4, 503);
            let ring = ((u * 26.0 + streak * 4.2) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let groove = tile_noise(u, v, 32, 541);
            let tone = 0.55 + 0.30 * streak + 0.15 * ring * groove;

            let i = ((y * size + x) * 4) as usize;
            out[i] = to_u8(0.56 * tone);
            out[i + 1] = to_u8(0.41 * tone);
            out[i + 2] = to_u8(0.26 * tone);
            out[i + 3] = 255;
        }
    }
    out
}

/// Seamless weathered woven expedition tent canvas / cloth linen.
pub fn gen_canvas_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            let wx = ((u * 96.0) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let wy = ((v * 96.0) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let weave = 0.94 + 0.06 * (wx * 0.5 + wy * 0.5);
            let stain = tile_fbm(u, v, 6, 4, 601);
            let crease = tile_fbm(u, v, 14, 3, 641);
            let t = weave * (0.84 + 0.24 * stain) * (0.93 + 0.12 * crease);

            let i = ((y * size + x) * 4) as usize;
            out[i] = to_u8(0.84 * t);
            out[i + 1] = to_u8(0.77 * t);
            out[i + 2] = to_u8(0.63 * t);
            out[i + 3] = 255;
        }
    }
    out
}

/// Seamless layered dried tropical palm thatch roofing.
pub fn gen_thatch_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            // Horizontal overlapping thatch courses + crisp vertical straw fibers
            let tier = ((v * 6.0).fract()).powf(0.45);
            let straw = tile_fbm(u * 2.5, v * 0.35, 24, 4, 701);
            let fiber = tile_noise(u, v, 96, 733);
            let shade = (0.45 + 0.55 * tier) * (0.72 + 0.36 * straw) * (0.86 + 0.24 * fiber);

            let i = ((y * size + x) * 4) as usize;
            out[i] = to_u8(0.68 * shade);
            out[i + 1] = to_u8(0.54 * shade);
            out[i + 2] = to_u8(0.32 * shade);
            out[i + 3] = 255;
        }
    }
    out
}

/// Refined botanical coconut palm frond alpha-cutout texture (naturally curved drooping leaflets,
/// subtle organic splits & sunlit golden-olive veins — eliminates rigid geometric sawtooth look!).
pub fn gen_palm_frond_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    for y in 0..size {
        let v = y as f32 * inv; // 0 = base near crown, 1 = pointed tip
        for x in 0..size {
            let u = x as f32 * inv;
            let dx = (u - 0.5).abs() * 2.0; // 0 at spine, 1 at outer tip

            // Graceful organic almond frond envelope
            let env_start = ((v - 0.05) / 0.16).clamp(0.0, 1.0).powf(0.8);
            let env_end = ((0.985 - v) / 0.52).clamp(0.0, 1.0).powf(0.68);
            let max_w = (env_start * env_end).max(0.0) * 0.95;

            // Warm sunlit woody golden-green rachis spine
            let spine_w = 0.042 * (1.0 - v * 0.72);
            let in_spine = dx < spine_w && v > 0.01 && v < 0.985;

            // Lush curved swept leaflets (full overlapping tropical plumes, warm sunlit golden-olive!)
            let sweep = dx.powf(1.30) * 3.15 + dx * 0.85;
            let blade_coord = v * 25.0 - sweep;
            let blade_idx = blade_coord.floor();
            let blade_f = blade_coord - blade_idx;
            let side_id = if u > 0.5 { 1 } else { 0 };

            // Natural per-leaflet length & fullness jitter (plus occasional tiny breeze-split gap)
            let j_len = (hash_tile(blade_idx as i32, side_id, 64, 821) - 0.5) * 0.16;
            let j_gap = hash_tile(blade_idx as i32, side_id + 5, 64, 829);
            let eff_max_w = (max_w + j_len * max_w).clamp(0.0, 0.98);
            let blade_rel_x = (dx / eff_max_w.max(0.02)).clamp(0.0, 1.3);

            // Lush overlapping leaflet base tapering to crisp feathery tip
            let taper = (1.0 - blade_rel_x.powf(1.35) * 0.72).clamp(0.0, 1.0);
            let half_thick = (0.48 * taper * if j_gap < 0.05 { 0.55 } else { 1.0 }).clamp(0.0, 0.49);
            let in_leaflet = dx <= eff_max_w && v > 0.05 && (blade_f - 0.5).abs() < half_thick;

            let i = ((y * size + x) * 4) as usize;
            if in_spine || in_leaflet {
                let n = tile_fbm(u, v, 14, 3, 853);
                let tip_sun = (blade_rel_x * 0.56 + v * 0.44).clamp(0.0, 1.0);
                let leaf_var = 0.90 + hash_tile(blade_idx as i32, side_id + 11, 64, 877) * 0.22;
                let (mut r, mut g, mut b) = if in_spine {
                    (0.60, 0.64, 0.20)
                } else {
                    // Rich warm golden-emerald tropical palm foliage (harmonizes seamlessly with island_tree canopies!)
                    let center_dist = (blade_f - 0.5).abs() / half_thick.max(0.01);
                    let fold = 1.12 - center_dist * 0.26;
                    let r0 = (0.24 + 0.36 * tip_sun + (n - 0.5) * 0.07) * fold * leaf_var;
                    let g0 = (0.40 + 0.34 * tip_sun + (n - 0.5) * 0.08) * fold * leaf_var;
                    let b0 = (0.05 + 0.07 * tip_sun) * fold * leaf_var;
                    (r0, g0, b0)
                };
                let base_ao = 0.62 + 0.38 * (v * 2.2).clamp(0.0, 1.0);
                r *= base_ao;
                g *= base_ao;
                b *= base_ao;
                out[i] = to_u8(r);
                out[i + 1] = to_u8(g);
                out[i + 2] = to_u8(b);
                out[i + 3] = 255;
            } else {
                out[i] = to_u8(0.20);
                out[i + 1] = to_u8(0.36);
                out[i + 2] = to_u8(0.08);
                out[i + 3] = 0;
            }
        }
    }
    out
}

/// Crisp alpha-cutout tropical bush leaf cluster texture.
pub fn gen_bush_leaf_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / size as f32;
    let leaves: [(f32, f32, f32, f32, f32); 11] = [
        (0.50, 0.50, 0.22, 0.13, 0.0),
        (0.28, 0.44, 0.20, 0.12, 0.45),
        (0.72, 0.44, 0.20, 0.12, -0.45),
        (0.35, 0.26, 0.19, 0.11, 0.9),
        (0.65, 0.26, 0.19, 0.11, -0.9),
        (0.50, 0.20, 0.18, 0.11, 1.57),
        (0.24, 0.66, 0.20, 0.12, -0.5),
        (0.76, 0.66, 0.20, 0.12, 0.5),
        (0.42, 0.74, 0.19, 0.11, -1.1),
        (0.60, 0.74, 0.19, 0.11, 1.1),
        (0.50, 0.62, 0.20, 0.12, 0.2),
    ];
    for y in 0..size {
        let v = y as f32 * inv;
        for x in 0..size {
            let u = x as f32 * inv;
            let mut hit = false;
            let mut shade = 0.0f32;
            for (k, &(cx, cy, rx, ry, ang)) in leaves.iter().enumerate() {
                let dx = u - cx;
                let dy = v - cy;
                let (s, c) = ang.sin_cos();
                let lx = (dx * c - dy * s) / rx;
                let ly = (dx * s + dy * c) / ry;
                let d2 = lx * lx + ly * ly;
                if d2 < 1.0 {
                    hit = true;
                    let vein = 1.0 - (ly.abs() * 0.25);
                    let ls = (0.72 + 0.28 * (1.0 - d2)) * vein * (0.86 + 0.14 * ((k % 3) as f32 / 2.0));
                    if ls > shade {
                        shade = ls;
                    }
                }
            }
            let i = ((y * size + x) * 4) as usize;
            if hit {
                let n = tile_fbm(u, v, 10, 3, 911);
                out[i] = to_u8((0.14 + 0.10 * n) * shade);
                out[i + 1] = to_u8((0.36 + 0.14 * n) * shade);
                out[i + 2] = to_u8((0.09 + 0.04 * n) * shade);
                out[i + 3] = 255;
            } else {
                out[i] = to_u8(0.16);
                out[i + 1] = to_u8(0.36);
                out[i + 2] = to_u8(0.10);
                out[i + 3] = 0;
            }
        }
    }
    out
}

pub fn gen_white_rgba() -> Vec<u8> {
    vec![255u8; 4 * 4 * 4]
}

/// Smooth Gaussian radial ground-contact AO shadow blob (zero hard edge, pure dark earth shadow).
pub fn gen_soft_shadow_rgba(size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let inv = 1.0 / (size - 1).max(1) as f32;
    for y in 0..size {
        let ny = y as f32 * inv * 2.0 - 1.0;
        for x in 0..size {
            let nx = x as f32 * inv * 2.0 - 1.0;
            let r2 = nx * nx + ny * ny;
            let r = r2.sqrt();
            // Smooth Gaussian core tapering cleanly to exact 0 before the quad border (r = 0.96)
            let edge = 1.0 - ((r - 0.62) / 0.34).clamp(0.0, 1.0);
            let edge_s = edge * edge * (3.0 - 2.0 * edge);
            let a = ((-r2 * 3.8).exp() * edge_s).clamp(0.0, 1.0);
            let i = ((y * size + x) * 4) as usize;
            out[i] = 10;
            out[i + 1] = 12;
            out[i + 2] = 9;
            out[i + 3] = to_u8(a);
        }
    }
    out
}
