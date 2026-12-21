//! Quaternions, 3D bounding boxes, and 6-plane camera frustum extraction.

use crate::{Mat4, Vec3};

/// Unit quaternion `(x, y, z, w)` for glTF skeletal animation and smooth rotation interpolation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
        w: 1.0,
    };

    pub const fn from_xyzw(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    pub fn from_axis_angle(axis: Vec3, radians: f32) -> Self {
        let a = axis.normalize();
        let half = radians * 0.5;
        let (s, c) = half.sin_cos();
        Self {
            x: a.x * s,
            y: a.y * s,
            z: a.z * s,
            w: c,
        }
    }

    pub fn from_rotation_y(radians: f32) -> Self {
        let half = radians * 0.5;
        let (s, c) = half.sin_cos();
        Self {
            x: 0.0,
            y: s,
            z: 0.0,
            w: c,
        }
    }

    pub fn normalize(self) -> Self {
        let len = (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt();
        if len > 1e-6 {
            Self {
                x: self.x / len,
                y: self.y / len,
                z: self.z / len,
                w: self.w / len,
            }
        } else {
            Self::IDENTITY
        }
    }

    pub fn mul(self, rhs: Self) -> Self {
        Self {
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
        }
    }

    pub fn slerp(self, mut other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mut dot = self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w;
        if dot < 0.0 {
            dot = -dot;
            other = Self::from_xyzw(-other.x, -other.y, -other.z, -other.w);
        }
        if dot > 0.9995 {
            return Self::from_xyzw(
                self.x + (other.x - self.x) * t,
                self.y + (other.y - self.y) * t,
                self.z + (other.z - self.z) * t,
                self.w + (other.w - self.w) * t,
            )
            .normalize();
        }
        let theta_0 = dot.clamp(-1.0, 1.0).acos();
        let sin_theta_0 = theta_0.sin().max(1e-6);
        let theta = theta_0 * t;
        let s0 = (theta_0 - theta).sin() / sin_theta_0;
        let s1 = theta.sin() / sin_theta_0;
        Self::from_xyzw(
            self.x * s0 + other.x * s1,
            self.y * s0 + other.y * s1,
            self.z * s0 + other.z * s1,
            self.w * s0 + other.w * s1,
        )
        .normalize()
    }

    pub fn to_mat4(self) -> Mat4 {
        let q = self.normalize();
        let xx = q.x * q.x;
        let yy = q.y * q.y;
        let zz = q.z * q.z;
        let xy = q.x * q.y;
        let xz = q.x * q.z;
        let yz = q.y * q.z;
        let wx = q.w * q.x;
        let wy = q.w * q.y;
        let wz = q.w * q.z;
        Mat4 {
            cols: [
                [1.0 - 2.0 * (yy + zz), 2.0 * (xy + wz), 2.0 * (xz - wy), 0.0],
                [2.0 * (xy - wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz + wx), 0.0],
                [2.0 * (xz + wy), 2.0 * (yz - wx), 1.0 - 2.0 * (xx + yy), 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        }
    }
}

/// Composes a glTF node TRS transform (`T * R * S`).
pub fn mat4_from_trs(translation: Vec3, rotation: Quat, scale: Vec3) -> Mat4 {
    let r = rotation.to_mat4();
    Mat4 {
        cols: [
            [
                r.cols[0][0] * scale.x,
                r.cols[0][1] * scale.x,
                r.cols[0][2] * scale.x,
                0.0,
            ],
            [
                r.cols[1][0] * scale.y,
                r.cols[1][1] * scale.y,
                r.cols[1][2] * scale.y,
                0.0,
            ],
            [
                r.cols[2][0] * scale.z,
                r.cols[2][1] * scale.z,
                r.cols[2][2] * scale.z,
                0.0,
            ],
            [translation.x, translation.y, translation.z, 1.0],
        ],
    }
}

/// Axis-aligned 3D bounding box for spatial chunk frustum culling and mesh bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb3 {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb3 {
    pub const EMPTY: Self = Self {
        min: Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY),
        max: Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY),
    };

    pub const fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn is_valid(&self) -> bool {
        self.min.x <= self.max.x && self.min.y <= self.max.y && self.min.z <= self.max.z
    }

    pub fn expand_point(&mut self, p: Vec3) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.min.z = self.min.z.min(p.z);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
        self.max.z = self.max.z.max(p.z);
    }

    pub fn expand_aabb(&mut self, other: Self) {
        if other.is_valid() {
            self.expand_point(other.min);
            self.expand_point(other.max);
        }
    }

    pub fn padded(&self, margin: f32) -> Self {
        Self {
            min: Vec3::new(self.min.x - margin, self.min.y - margin, self.min.z - margin),
            max: Vec3::new(self.max.x + margin, self.max.y + margin, self.max.z + margin),
        }
    }
}

/// Six normalized frustum planes `(nx, ny, nz, d)` where `dot(n, p) + d >= 0` is inside.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    pub planes: [[f32; 4]; 6],
}

impl Frustum {
    /// Extracts the 6 clip-space frustum planes from a column-major `view_proj` matrix
    /// (OpenGL / WGSL NDC `x,y in [-1,1]`, `z in [-1,1]` or `[0,1]` conservative).
    pub fn from_view_proj(vp: Mat4) -> Self {
        let row = |r: usize| -> [f32; 4] {
            [vp.cols[0][r], vp.cols[1][r], vp.cols[2][r], vp.cols[3][r]]
        };
        let r0 = row(0);
        let r1 = row(1);
        let r2 = row(2);
        let r3 = row(3);

        let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
        let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
        let norm = |p: [f32; 4]| {
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(1e-6);
            [p[0] / l, p[1] / l, p[2] / l, p[3] / l]
        };

        Self {
            planes: [
                norm(add(r3, r0)), // Left
                norm(sub(r3, r0)), // Right
                norm(add(r3, r1)), // Bottom
                norm(sub(r3, r1)), // Top
                norm(add(r3, r2)), // Near
                norm(sub(r3, r2)), // Far
            ],
        }
    }

    /// Returns `true` if `aabb` intersects or lies inside the frustum.
    pub fn intersects_aabb(&self, aabb: &Aabb3) -> bool {
        if !aabb.is_valid() {
            return false;
        }
        for p in &self.planes {
            let px = if p[0] >= 0.0 { aabb.max.x } else { aabb.min.x };
            let py = if p[1] >= 0.0 { aabb.max.y } else { aabb.min.y };
            let pz = if p[2] >= 0.0 { aabb.max.z } else { aabb.min.z };
            if p[0] * px + p[1] * py + p[2] * pz + p[3] < 0.0 {
                return false;
            }
        }
        true
    }
}

/// Projects a 3D world point to 2D pixel screen coordinates `(x, y, ndc_z)`.
/// Returns `None` if behind the camera.
pub fn project_world_to_screen(
    vp: Mat4,
    world: Vec3,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<(f32, f32, f32)> {
    let x = vp.cols[0][0] * world.x + vp.cols[1][0] * world.y + vp.cols[2][0] * world.z + vp.cols[3][0];
    let y = vp.cols[0][1] * world.x + vp.cols[1][1] * world.y + vp.cols[2][1] * world.z + vp.cols[3][1];
    let z = vp.cols[0][2] * world.x + vp.cols[1][2] * world.y + vp.cols[2][2] * world.z + vp.cols[3][2];
    let w = vp.cols[0][3] * world.x + vp.cols[1][3] * world.y + vp.cols[2][3] * world.z + vp.cols[3][3];
    if w <= 1e-4 {
        return None;
    }
    let nx = x / w;
    let ny = y / w;
    let nz = z / w;
    if nz < -1.05 || nz > 1.05 {
        return None;
    }
    let sx = (nx * 0.5 + 0.5) * viewport_w;
    let sy = (0.5 - ny * 0.5) * viewport_h;
    Some((sx, sy, nz))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IsoCamera;

    #[test]
    fn quat_slerp_and_trs_preserve_identity_and_yaw() {
        let q0 = Quat::IDENTITY;
        let q1 = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mid = q0.slerp(q1, 0.5);
        let m = mat4_from_trs(Vec3::new(1.0, 2.0, 3.0), mid, Vec3::ONE);
        let p = m.transform_point(Vec3::new(1.0, 0.0, 0.0));
        assert!((p.x - (1.0 + std::f32::consts::FRAC_1_SQRT_2)).abs() < 1e-4);
        assert!((p.z - (3.0 - std::f32::consts::FRAC_1_SQRT_2)).abs() < 1e-4);
    }

    #[test]
    fn frustum_accepts_center_and_rejects_far_behind() {
        let cam = IsoCamera::default();
        let vp = cam.view_proj(4.0 / 3.0);
        let frustum = Frustum::from_view_proj(vp);
        let center_box = Aabb3::new(
            cam.target - Vec3::new(2.0, 1.0, 2.0),
            cam.target + Vec3::new(2.0, 3.0, 2.0),
        );
        assert!(frustum.intersects_aabb(&center_box));

        let far_off = Aabb3::new(
            Vec3::new(500.0, 0.0, 500.0),
            Vec3::new(505.0, 5.0, 505.0),
        );
        assert!(!frustum.intersects_aabb(&far_off));
    }
}
