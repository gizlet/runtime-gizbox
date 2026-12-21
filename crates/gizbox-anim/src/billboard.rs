//! HD-2D Billboard Sprite cards & ground interaction rings for 2.5D RPG scenes.

use gizbox_core::{Heightfield, Mat4, MeshData, Vec3, WorldVertex};

/// Generates a Y-axis upright quad (`[-0.5..0.5] × [0..1]`) for HD-2D billboard sprites
/// that orient toward the camera yaw and cast real directional shadows.
pub fn build_billboard_quad() -> MeshData {
    let n = [0.0, 0.25, 0.968];
    let c = [1.0, 1.0, 1.0, 0.0];
    MeshData {
        vertices: vec![
            WorldVertex { pos: [-0.5, 0.0, 0.0], normal: n, uv: [0.0, 1.0], color: c },
            WorldVertex { pos: [0.5, 0.0, 0.0], normal: n, uv: [1.0, 1.0], color: c },
            WorldVertex { pos: [0.5, 1.0, 0.0], normal: n, uv: [1.0, 0.0], color: c },
            WorldVertex { pos: [-0.5, 1.0, 0.0], normal: n, uv: [0.0, 0.0], color: c },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}

/// Computes a billboard model matrix anchored on the ground at `pos` facing `camera_yaw_rad`.
pub fn billboard_model_matrix(pos: Vec3, width: f32, height: f32, camera_yaw_rad: f32) -> Mat4 {
    Mat4::translation(pos)
        .mul(Mat4::rotation_y(camera_yaw_rad))
        .mul(Mat4::scale(Vec3::new(width, height, 1.0)))
}

/// Builds a glowing terrain-conforming ground ring (for NPC/tree/chest/portal interaction highlight).
pub fn build_ground_ring(hf: &Heightfield, cx: f32, cz: f32, inner_r: f32, outer_r: f32, segs: usize) -> MeshData {
    let segs = segs.max(12);
    let mut vertices = Vec::with_capacity(segs * 2);
    let mut indices = Vec::with_capacity(segs * 6);
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        let ix = cx + ca * inner_r;
        let iz = cz + sa * inner_r;
        let ox = cx + ca * outer_r;
        let oz = cz + sa * outer_r;
        let iy = hf.height_at(ix, iz) + 0.08;
        let oy = hf.height_at(ox, oz) + 0.08;
        vertices.push(WorldVertex {
            pos: [ix - cx, iy - hf.height_at(cx, cz), iz - cz],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            color: [1.0, 0.94, 0.48, 0.0],
        });
        vertices.push(WorldVertex {
            pos: [ox - cx, oy - hf.height_at(cx, cz), oz - cz],
            normal: [0.0, 1.0, 0.0],
            uv: [1.0, 0.0],
            color: [1.0, 0.84, 0.28, 0.0],
        });
    }
    for i in 0..segs {
        let n = (i + 1) % segs;
        let a = (i * 2) as u32;
        let b = (i * 2 + 1) as u32;
        let c = (n * 2 + 1) as u32;
        let d = (n * 2) as u32;
        // Counter-clockwise when viewed from +Y so front-face culling keeps the ring visible!
        indices.extend_from_slice(&[a, c, b, a, d, c]);
    }
    MeshData { vertices, indices }
}

/// Generates a crisp 32×32 procedural RGBA sprite texture (e.g. quest exclamation / island lantern spirit)
/// so HD-2D billboard sprites work out of the box even with zero external PNGs.
pub fn generate_quest_spirit_sprite_rgba() -> (u32, u32, Vec<u8>) {
    let w = 32u32;
    let h = 32u32;
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let fx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let fy = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
            // Cute floating warm-turquoise island wisp with bright golden core & tiny wings
            let body_d = (fx * 1.15).hypot(fy * 1.15 + 0.05);
            let wing_l = ((fx + 0.52) * 1.8).hypot((fy + 0.08) * 2.4);
            let wing_r = ((fx - 0.52) * 1.8).hypot((fy + 0.08) * 2.4);
            let eye_l = ((fx + 0.16) * 8.5).hypot((fy + 0.06) * 7.0);
            let eye_r = ((fx - 0.16) * 8.5).hypot((fy + 0.06) * 7.0);

            let idx = ((y * w + x) * 4) as usize;
            if eye_l < 1.0 || eye_r < 1.0 {
                out[idx..idx + 4].copy_from_slice(&[24, 34, 42, 255]);
            } else if body_d < 0.56 {
                let t = (1.0 - body_d / 0.56).clamp(0.0, 1.0);
                let r = (120.0 + 135.0 * t) as u8;
                let g = (232.0 + 22.0 * t) as u8;
                let b = (198.0 + 48.0 * t) as u8;
                out[idx..idx + 4].copy_from_slice(&[r, g, b, 255]);
            } else if wing_l < 0.58 || wing_r < 0.58 {
                out[idx..idx + 4].copy_from_slice(&[255, 232, 148, 235]);
            }
        }
    }
    (w, h, out)
}
