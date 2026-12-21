//! Pure-Rust core math, 2.5D high-aerial camera, terrain heightfield, frustum culling,
//! `.gbx` package virtual filesystem, and mesh primitives for `gizbox`.

pub mod math_ext;
pub mod package;

pub use math_ext::{mat4_from_trs, project_world_to_screen, Aabb3, Frustum, Quat};
pub use package::{GameManifest, GbxPackage};

use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn normalize_or_zero(self) -> Self {
        let l = self.length();
        if l > 1e-6 {
            Self::new(self.x / l, self.y / l)
        } else {
            Self::ZERO
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const ONE: Self = Self { x: 1.0, y: 1.0, z: 1.0 };
    pub const Y: Self = Self { x: 0.0, y: 1.0, z: 0.0 };

    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    pub const fn to_array(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn normalize(self) -> Self {
        let l = self.length();
        if l > 1e-6 {
            Self::new(self.x / l, self.y / l, self.z / l)
        } else {
            Self::Y
        }
    }
    pub fn lerp(self, o: Self, t: f32) -> Self {
        self + (o - self) * t
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for Vec3 {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl SubAssign for Vec3 {
    fn sub_assign(&mut self, o: Self) {
        *self = *self - o;
    }
}
impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}
impl Neg for Vec3 {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

/// Column-major 4x4 matrix matching WGSL `mat4x4<f32>`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Mat4 {
    pub cols: [[f32; 4]; 4],
}

impl Mat4 {
    pub const IDENTITY: Self = Self {
        cols: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub fn mul(self, rhs: Self) -> Self {
        let mut out = [[0.0f32; 4]; 4];
        for c in 0..4 {
            for r in 0..4 {
                out[c][r] = self.cols[0][r] * rhs.cols[c][0]
                    + self.cols[1][r] * rhs.cols[c][1]
                    + self.cols[2][r] * rhs.cols[c][2]
                    + self.cols[3][r] * rhs.cols[c][3];
            }
        }
        Self { cols: out }
    }

    pub fn mul_vec4(self, v: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0f32; 4];
        for r in 0..4 {
            out[r] = self.cols[0][r] * v[0]
                + self.cols[1][r] * v[1]
                + self.cols[2][r] * v[2]
                + self.cols[3][r] * v[3];
        }
        out
    }

    pub fn transform_point(self, p: Vec3) -> Vec3 {
        let v = self.mul_vec4([p.x, p.y, p.z, 1.0]);
        Vec3::new(v[0], v[1], v[2])
    }

    pub fn transform_normal(self, n: Vec3) -> Vec3 {
        let v = self.mul_vec4([n.x, n.y, n.z, 0.0]);
        Vec3::new(v[0], v[1], v[2]).normalize()
    }

    pub fn translation(t: Vec3) -> Self {
        Self {
            cols: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [t.x, t.y, t.z, 1.0],
            ],
        }
    }

    pub fn scale(s: Vec3) -> Self {
        Self {
            cols: [
                [s.x, 0.0, 0.0, 0.0],
                [0.0, s.y, 0.0, 0.0],
                [0.0, 0.0, s.z, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn rotation_x(rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            cols: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, c, s, 0.0],
                [0.0, -s, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn rotation_y(rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            cols: [
                [c, 0.0, -s, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [s, 0.0, c, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn rotation_z(rad: f32) -> Self {
        let (s, c) = rad.sin_cos();
        Self {
            cols: [
                [c, s, 0.0, 0.0],
                [-s, c, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }

    pub fn trs(pos: Vec3, yaw: f32, pitch: f32, roll: f32, scale: Vec3) -> Self {
        Self::translation(pos)
            .mul(Self::rotation_y(yaw))
            .mul(Self::rotation_x(pitch))
            .mul(Self::rotation_z(roll))
            .mul(Self::scale(scale))
    }

    /// Right-handed look-at matrix (camera looks down -Z).
    pub fn look_at_rh(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let f = (target - eye).normalize();
        let s = f.cross(up).normalize();
        let u = s.cross(f);
        Self {
            cols: [
                [s.x, u.x, -f.x, 0.0],
                [s.y, u.y, -f.y, 0.0],
                [s.z, u.z, -f.z, 0.0],
                [-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0],
            ],
        }
    }

    /// Right-handed perspective projection with clip-space Z in `[0, 1]` (WGSL / Vulkan / RHI convention).
    pub fn perspective_rh_zo(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (0.5 * fov_y_rad).tan();
        let nf = 1.0 / (near - far);
        Self {
            cols: [
                [f / aspect.max(1e-4), 0.0, 0.0, 0.0],
                [0.0, f, 0.0, 0.0],
                [0.0, 0.0, far * nf, -1.0],
                [0.0, 0.0, far * near * nf, 0.0],
            ],
        }
    }

    /// Right-handed orthographic projection with clip-space Z in `[0, 1]`.
    pub fn ortho_rh_zo(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Self {
        let rl = 1.0 / (right - left);
        let tb = 1.0 / (top - bottom);
        let fn_ = 1.0 / (near - far);
        Self {
            cols: [
                [2.0 * rl, 0.0, 0.0, 0.0],
                [0.0, 2.0 * tb, 0.0, 0.0],
                [0.0, 0.0, fn_, 0.0],
                [-(right + left) * rl, -(top + bottom) * tb, near * fn_, 1.0],
            ],
        }
    }

    /// General 4x4 matrix inverse (for screen-to-world ground raycasting).
    pub fn inverse(self) -> Option<Self> {
        let m = [
            self.cols[0][0], self.cols[0][1], self.cols[0][2], self.cols[0][3],
            self.cols[1][0], self.cols[1][1], self.cols[1][2], self.cols[1][3],
            self.cols[2][0], self.cols[2][1], self.cols[2][2], self.cols[2][3],
            self.cols[3][0], self.cols[3][1], self.cols[3][2], self.cols[3][3],
        ];
        let mut inv = [0.0f32; 16];
        inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15]
            + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
        inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15]
            - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
        inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15]
            + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
        inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14]
            - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
        inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15]
            - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
        inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15]
            + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
        inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15]
            - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
        inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14]
            + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
        inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15]
            + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
        inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15]
            - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
        inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15]
            + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
        inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14]
            - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
        inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11]
            - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
        inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11]
            + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
        inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11]
            - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
        inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10]
            + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];

        let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
        if det.abs() < 1e-8 {
            return None;
        }
        let d = 1.0 / det;
        Some(Self {
            cols: [
                [inv[0] * d, inv[1] * d, inv[2] * d, inv[3] * d],
                [inv[4] * d, inv[5] * d, inv[6] * d, inv[7] * d],
                [inv[8] * d, inv[9] * d, inv[10] * d, inv[11] * d],
                [inv[12] * d, inv[13] * d, inv[14] * d, inv[15] * d],
            ],
        })
    }
}

/// 2.5D high-aerial oblique camera (fixed telephoto perspective, smooth target tracking, ground picking).
#[derive(Clone, Copy, Debug)]
pub struct IsoCamera {
    pub target: Vec3,
    /// Horizontal orbit yaw in radians (0 = looking north along -Z).
    pub yaw: f32,
    /// Elevation pitch in radians (e.g. 64 deg = 1.12 rad high aerial angle).
    pub pitch: f32,
    pub distance: f32,
    pub fov_y_deg: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for IsoCamera {
    fn default() -> Self {
        Self::new(Vec3::ZERO)
    }
}

impl IsoCamera {
    pub fn new(target: Vec3) -> Self {
        Self {
            target,
            yaw: 0.0,
            pitch: 64.0f32.to_radians(),
            distance: 33.0,
            fov_y_deg: 33.0,
            near: 1.0,
            far: 160.0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let sp = self.pitch.sin();
        let offset = Vec3::new(
            self.distance * cp * self.yaw.sin(),
            self.distance * sp,
            self.distance * cp * self.yaw.cos(),
        );
        self.target + offset
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }

    pub fn proj_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh_zo(self.fov_y_deg.to_radians(), aspect, self.near, self.far)
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.proj_matrix(aspect).mul(self.view_matrix())
    }

    /// Screen-space movement basis projected onto the XZ ground plane (so arrow/D-pad always matches screen).
    pub fn ground_axes(&self) -> (Vec3, Vec3) {
        let right = Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin()).normalize();
        let forward = Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos()).normalize();
        (right, forward)
    }

    /// Cast a ray from top-left pixel coordinates `(px, py)` and intersect the terrain heightfield.
    pub fn pick_terrain(
        &self,
        px: f32,
        py: f32,
        viewport_w: f32,
        viewport_h: f32,
        terrain: &Heightfield,
    ) -> Option<Vec3> {
        let aspect = viewport_w / viewport_h.max(1.0);
        let inv_vp = self.view_proj(aspect).inverse()?;
        let ndc_x = (px / viewport_w.max(1.0)) * 2.0 - 1.0;
        let ndc_y = 1.0 - (py / viewport_h.max(1.0)) * 2.0;

        let p0 = inv_vp.mul_vec4([ndc_x, ndc_y, 0.0, 1.0]);
        let p1 = inv_vp.mul_vec4([ndc_x, ndc_y, 1.0, 1.0]);
        if p0[3].abs() < 1e-6 || p1[3].abs() < 1e-6 {
            return None;
        }
        let near_p = Vec3::new(p0[0] / p0[3], p0[1] / p0[3], p0[2] / p0[3]);
        let far_p = Vec3::new(p1[0] / p1[3], p1[1] / p1[3], p1[2] / p1[3]);
        let dir = (far_p - near_p).normalize();

        // Raymarch against heightfield with binary refinement.
        let mut t = 1.0f32;
        let mut prev_t = 1.0f32;
        let mut prev_diff = near_p.y + dir.y * t - terrain.height_at(near_p.x + dir.x * t, near_p.z + dir.z * t);
        for _ in 0..140 {
            t += 0.65;
            let p = near_p + dir * t;
            let diff = p.y - terrain.height_at(p.x, p.z);
            if diff <= 0.0 && prev_diff >= 0.0 {
                let mut lo = prev_t;
                let mut hi = t;
                for _ in 0..8 {
                    let mid = 0.5 * (lo + hi);
                    let mp = near_p + dir * mid;
                    if mp.y - terrain.height_at(mp.x, mp.z) > 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let hit = near_p + dir * (0.5 * (lo + hi));
                return Some(Vec3::new(hit.x, terrain.height_at(hit.x, hit.z), hit.z));
            }
            prev_t = t;
            prev_diff = diff;
        }
        None
    }
}

/// Real 3D terrain heightfield with 4-channel biome splatting (sand, grass, rock, baked contact AO).
#[derive(Clone, Debug)]
pub struct Heightfield {
    pub cols: usize,
    pub rows: usize,
    pub min_x: f32,
    pub max_x: f32,
    pub min_z: f32,
    pub max_z: f32,
    pub water_level: f32,
    pub heights: Vec<f32>,
    /// `(sand, grass, rock, contact_ao)` per grid sample.
    pub splats: Vec<[f32; 4]>,
}

impl Heightfield {
    pub fn new(
        cols: usize,
        rows: usize,
        min_x: f32,
        max_x: f32,
        min_z: f32,
        max_z: f32,
        water_level: f32,
    ) -> Self {
        let n = cols * rows;
        Self {
            cols,
            rows,
            min_x,
            max_x,
            min_z,
            max_z,
            water_level,
            heights: vec![0.0; n],
            splats: vec![[1.0, 0.0, 0.0, 1.0]; n],
        }
    }

    pub fn grid_xz(&self, c: usize, r: usize) -> (f32, f32) {
        let u = c as f32 / (self.cols - 1) as f32;
        let v = r as f32 / (self.rows - 1) as f32;
        (
            self.min_x + u * (self.max_x - self.min_x),
            self.min_z + v * (self.max_z - self.min_z),
        )
    }

    pub fn idx(&self, c: usize, r: usize) -> usize {
        r * self.cols + c
    }

    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let fx = ((x - self.min_x) / (self.max_x - self.min_x)).clamp(0.0, 1.0) * (self.cols - 1) as f32;
        let fz = ((z - self.min_z) / (self.max_z - self.min_z)).clamp(0.0, 1.0) * (self.rows - 1) as f32;
        let c0 = (fx.floor() as usize).min(self.cols - 2);
        let r0 = (fz.floor() as usize).min(self.rows - 2);
        let tx = (fx - c0 as f32).clamp(0.0, 1.0);
        let tz = (fz - r0 as f32).clamp(0.0, 1.0);
        let h00 = self.heights[self.idx(c0, r0)];
        let h10 = self.heights[self.idx(c0 + 1, r0)];
        let h01 = self.heights[self.idx(c0, r0 + 1)];
        let h11 = self.heights[self.idx(c0 + 1, r0 + 1)];
        let a = h00 + (h10 - h00) * tx;
        let b = h01 + (h11 - h01) * tx;
        a + (b - a) * tz
    }

    pub fn normal_at(&self, x: f32, z: f32) -> Vec3 {
        let e = 0.25;
        let hl = self.height_at(x - e, z);
        let hr = self.height_at(x + e, z);
        let hd = self.height_at(x, z - e);
        let hu = self.height_at(x, z + e);
        Vec3::new(hl - hr, 2.0 * e, hd - hu).normalize()
    }

    /// Darken local contact AO in the terrain around an embedded prop/structure so it feels physically seated.
    pub fn stamp_contact_ao(&mut self, cx: f32, cz: f32, radius: f32, strength: f32) {
        let r2 = radius * radius;
        for r in 0..self.rows {
            for c in 0..self.cols {
                let (x, z) = self.grid_xz(c, r);
                let d2 = (x - cx) * (x - cx) + (z - cz) * (z - cz);
                if d2 < r2 {
                    let t = 1.0 - (d2 / r2).sqrt();
                    let factor = 1.0 - strength * t * t;
                    let i = self.idx(c, r);
                    self.splats[i][3] = (self.splats[i][3] * factor).clamp(0.32, 1.0);
                }
            }
        }
    }
}

/// Deterministic fast hash + smooth value noise for procedural terrain and natural prop sculpting.
#[inline]
pub fn hash2(ix: i32, iz: i32) -> f32 {
    let mut n = (ix.wrapping_mul(374_761_393))
        .wrapping_add(iz.wrapping_mul(668_265_263));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) as u32 & 0x00FF_FFFF) as f32 / 16_777_215.0
}

pub fn value_noise2(x: f32, z: f32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash2(ix, iz);
    let b = hash2(ix + 1, iz);
    let c = hash2(ix, iz + 1);
    let d = hash2(ix + 1, iz + 1);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

pub fn fbm2(mut x: f32, mut z: f32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut norm = 0.0;
    for _ in 0..octaves {
        sum += value_noise2(x, z) * amp;
        norm += amp;
        x = x * 2.03 + 17.3;
        z = z * 2.01 - 11.7;
        amp *= 0.5;
    }
    sum / norm.max(1e-5)
}

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Vertex layout for general 3D world meshes (props, foliage, characters).
/// `color.a` carries per-vertex wind sway weight (0 = rigid, >0 = flexible foliage/canopy).
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct WorldVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Vertex layout for 4-channel splatted PBR terrain heightfield.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct TerrainVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// `(sand, grass, rock, contact_ao)`
    pub splat: [f32; 4],
}

/// Vertex layout for animated tropical ocean & lagoon water plane.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct WaterVertex {
    pub pos: [f32; 3],
    /// `(ground_y, shore_dist, lagoon_factor, 0.0)`
    pub info: [f32; 4],
}

/// Vertex layout for camera-facing 3D particles (campfire flames, smoke, dust, pollen).
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct ParticleVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Vertex layout for crisp 2D coastal-glass HUD panels & CJK font atlas quads.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct UiVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<WorldVertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn append(&mut self, other: &MeshData) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    pub fn append_transformed(&mut self, other: &MeshData, xform: Mat4, tint: [f32; 3]) {
        let base = self.vertices.len() as u32;
        for v in &other.vertices {
            let p = xform.transform_point(Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
            let n = xform.transform_normal(Vec3::new(v.normal[0], v.normal[1], v.normal[2]));
            self.vertices.push(WorldVertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv: v.uv,
                color: [
                    v.color[0] * tint[0],
                    v.color[1] * tint[1],
                    v.color[2] * tint[2],
                    v.color[3],
                ],
            });
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }
}

/// 2D circle footprint collider on the ground plane for walking & placement.
#[derive(Clone, Copy, Debug)]
pub struct Collider2D {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
}
