//! Smooth, realistic-proportioned (slender ~7-head adult explorer) articulated 3D humanoid rig.
//! Zero chibi / zero blocky cubes: sculpted tapered limbs, wide-brim explorer hat, leather backpack,
//! rolled bedroll, and hierarchical walk/idle/axe-swing animation planted cleanly on the terrain heightfield.

use std::f32::consts::PI;

use game_kit_gfx::{GfxDevice, TextureId};
use gizbox_core::{Heightfield, Mat4, MeshData, Vec3};
use gizbox_render::{DrawItem, GizboxRenderer, GpuMesh, MaterialKind};

use crate::meshes::{add_beam, add_box, add_ellipsoid, add_tapered_tube, build_contact_disc};

#[derive(Clone, Copy, Debug)]
pub struct HumanoidStyle {
    pub tunic: [f32; 3],
    pub trousers: [f32; 3],
    pub hat: [f32; 3],
    pub skin: [f32; 3],
    pub pack: [f32; 3],
    pub boots: [f32; 3],
    pub wide_straw_hat: bool,
    pub carry_staff: bool,
}

impl HumanoidStyle {
    /// Little Hunter (小猎人): olive-khaki canvas field tunic, brown leather pack & boots, expedition safari hat, hand axe.
    pub fn explorer() -> Self {
        Self {
            tunic: [0.43, 0.49, 0.34],
            trousers: [0.35, 0.39, 0.28],
            hat: [0.45, 0.50, 0.34],
            skin: [0.85, 0.67, 0.53],
            pack: [0.46, 0.30, 0.17],
            boots: [0.29, 0.19, 0.12],
            wide_straw_hat: false,
            carry_staff: false,
        }
    }

    /// Travelling Merchant (补给商 洛伊): warm ochre coat, wide woven straw hat, heavy trade pack, wooden walking staff.
    pub fn merchant() -> Self {
        Self {
            tunic: [0.56, 0.47, 0.31],
            trousers: [0.32, 0.28, 0.22],
            hat: [0.78, 0.66, 0.42],
            skin: [0.82, 0.63, 0.48],
            pack: [0.42, 0.27, 0.15],
            boots: [0.26, 0.18, 0.12],
            wide_straw_hat: true,
            carry_staff: true,
        }
    }
}

pub struct HumanoidRig {
    torso_pack: GpuMesh,
    head_hat: GpuMesh,
    upper_arm: GpuMesh,
    forearm: GpuMesh,
    thigh: GpuMesh,
    calf: GpuMesh,
    boot: GpuMesh,
    tool: GpuMesh,
    static_idle: GpuMesh,
    contact: GpuMesh,
    soft_shadow_tex: TextureId,
    carry_staff: bool,
    handheld: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct HumanoidPose {
    pub pos: Vec3,
    pub yaw: f32,
    pub walk_phase: f32,
    pub speed_blend: f32,
    pub chop_t: f32,
    pub time: f32,
    pub scale: f32,
}

impl HumanoidRig {
    pub fn create(
        gpu: &mut GfxDevice,
        renderer: &GizboxRenderer,
        style: HumanoidStyle,
        label: &str,
    ) -> Result<Self, String> {
        Self::create_lod(gpu, renderer, style, label, false)
    }

    pub fn create_lod(
        gpu: &mut GfxDevice,
        renderer: &GizboxRenderer,
        style: HumanoidStyle,
        label: &str,
        handheld: bool,
    ) -> Result<Self, String> {
        let seg_hi = if handheld { 6usize } else { 12 };
        let seg_mid = if handheld { 6usize } else { 10 };
        let seg_lo = if handheld { 5usize } else { 8 };
        let stk_hi = if handheld { 4usize } else { 8 };
        let stk_mid = if handheld { 4usize } else { 6 };
        let ring_hi = if handheld { 2usize } else { 4 };

        // 1. Tailored torso + hips + leather belt + weathered leather backpack merged into 1 draw!
        let mut torso = MeshData::new();
        // Pelvis / hips
        add_ellipsoid(&mut torso, 0.155, 0.11, 0.115, stk_mid, seg_hi, style.trousers, Mat4::translation(Vec3::new(0.0, 0.0, 0.0)), |_| 1.0);
        // Waist to broad shoulders
        add_tapered_tube(
            &mut torso,
            0.02,
            0.48,
            0.145,
            0.195,
            seg_hi,
            ring_hi,
            [style.tunic[0] * 0.92, style.tunic[1] * 0.92, style.tunic[2] * 0.92],
            style.tunic,
            false,
            true,
            Mat4::scale(Vec3::new(1.0, 1.0, 0.68)),
        );
        // Tailored field jacket lower skirt hem
        add_tapered_tube(
            &mut torso,
            -0.14,
            0.06,
            0.175,
            0.150,
            seg_hi,
            1,
            [style.tunic[0] * 0.85, style.tunic[1] * 0.85, style.tunic[2] * 0.85],
            style.tunic,
            false,
            false,
            Mat4::scale(Vec3::new(1.0, 1.0, 0.72)),
        );
        // Leather waist belt
        add_tapered_tube(
            &mut torso,
            0.01,
            0.075,
            0.158,
            0.158,
            seg_hi,
            1,
            style.boots,
            style.boots,
            false,
            false,
            Mat4::scale(Vec3::new(1.0, 1.0, 0.72)),
        );
        // Warm explorer terracotta neckerchief / scarf + leather belt satchel!
        add_tapered_tube(
            &mut torso,
            0.44,
            0.51,
            0.135,
            0.115,
            seg_mid,
            1,
            [0.74, 0.30, 0.20],
            [0.80, 0.34, 0.22],
            false,
            true,
            Mat4::scale(Vec3::new(1.0, 1.0, 0.84)),
        );
        if !handheld {
            add_ellipsoid(&mut torso, 0.055, 0.068, 0.042, 6, 8, style.pack, Mat4::translation(Vec3::new(-0.16, 0.01, 0.05)), |_| 1.0);
            add_ellipsoid(&mut torso, 0.025, 0.028, 0.022, 5, 8, [0.88, 0.72, 0.34], Mat4::translation(Vec3::new(0.0, 0.04, 0.115)), |_| 1.0);
        }
        // Shoulders smoothly rounded
        for &s in &[-1.0f32, 1.0] {
            add_ellipsoid(&mut torso, 0.085, 0.085, 0.08, stk_mid, seg_mid, style.tunic, Mat4::translation(Vec3::new(s * 0.195, 0.43, 0.0)), |_| 1.0);
        }

        // 2. Sculpted weathered leather backpack + canvas bedroll strapped onto the same torso mesh!
        add_ellipsoid(
            &mut torso,
            0.16,
            0.22,
            0.11,
            stk_hi,
            seg_hi,
            style.pack,
            Mat4::translation(Vec3::new(0.0, 0.27, -0.17)),
            |_| 1.0,
        );
        add_ellipsoid(
            &mut torso,
            0.15,
            0.07,
            0.10,
            stk_mid,
            seg_mid,
            [style.pack[0] * 1.15, style.pack[1] * 1.15, style.pack[2] * 1.12],
            Mat4::translation(Vec3::new(0.0, 0.42, -0.16)),
            |_| 1.0,
        );
        add_tapered_tube(
            &mut torso,
            -0.19,
            0.19,
            0.068,
            0.068,
            seg_mid,
            1,
            [0.64, 0.58, 0.45],
            [0.64, 0.58, 0.45],
            true,
            true,
            Mat4::translation(Vec3::new(0.0, 0.08, -0.20)).mul(Mat4::rotation_z(PI * 0.5)),
        );

        // 3. Neck, sculpted realistic adult head, dark hair braid, and contoured wide-brim explorer/straw hat
        let mut head = MeshData::new();
        add_tapered_tube(&mut head, 0.0, 0.10, 0.052, 0.048, seg_lo, 1, style.skin, style.skin, false, false, Mat4::IDENTITY);
        add_ellipsoid(&mut head, 0.095, 0.118, 0.105, stk_hi, seg_hi, style.skin, Mat4::translation(Vec3::new(0.0, 0.17, 0.01)), |_| 1.0);
        add_ellipsoid(&mut head, 0.098, 0.095, 0.102, stk_mid, seg_mid, [0.24, 0.15, 0.09], Mat4::translation(Vec3::new(0.0, 0.20, -0.02)), |_| 1.0);
        if !style.wide_straw_hat {
            add_beam(&mut head, Vec3::new(0.0, 0.14, -0.09), Vec3::new(0.0, -0.06, -0.13), 0.032, [0.24, 0.15, 0.09]);
        }
        let brim_r = if style.wide_straw_hat { 0.265 } else { 0.225 };
        add_tapered_tube(
            &mut head,
            0.22,
            0.255,
            brim_r,
            brim_r * 0.62,
            if handheld { 9 } else { 16 },
            1,
            [style.hat[0] * 0.90, style.hat[1] * 0.90, style.hat[2] * 0.88],
            style.hat,
            true,
            false,
            Mat4::translation(Vec3::new(0.0, 0.0, 0.005)).mul(Mat4::rotation_x(-0.06)),
        );
        add_tapered_tube(
            &mut head,
            0.245,
            0.285,
            0.125,
            0.122,
            if handheld { 8 } else { 14 },
            1,
            style.boots,
            style.boots,
            false,
            false,
            Mat4::IDENTITY,
        );
        add_ellipsoid(
            &mut head,
            0.118,
            0.095,
            0.122,
            stk_mid,
            if handheld { 8 } else { 14 },
            [style.hat[0] * 1.06, style.hat[1] * 1.06, style.hat[2] * 1.04],
            Mat4::translation(Vec3::new(0.0, 0.30, 0.0)),
            |_| 1.0,
        );

        // 4. Upper arm (pivot at shoulder y=0, extends down to -0.27)
        let mut upper_arm = MeshData::new();
        add_tapered_tube(&mut upper_arm, -0.27, 0.0, 0.050, 0.064, seg_lo, 1, style.tunic, style.tunic, true, true, Mat4::IDENTITY);

        // 5. Forearm + hand (pivot at elbow y=0, extends down to -0.28)
        let mut forearm = MeshData::new();
        add_tapered_tube(&mut forearm, -0.22, 0.0, 0.036, 0.047, seg_lo, 1, style.skin, style.skin, true, true, Mat4::IDENTITY);
        add_ellipsoid(&mut forearm, 0.038, 0.045, 0.034, stk_mid, seg_lo, style.skin, Mat4::translation(Vec3::new(0.0, -0.25, 0.01)), |_| 1.0);

        // 6. Thigh (pivot at hip y=0, extends down to -0.40)
        let mut thigh = MeshData::new();
        add_tapered_tube(&mut thigh, -0.40, 0.0, 0.064, 0.088, seg_mid, 1, style.trousers, style.trousers, true, true, Mat4::IDENTITY);

        // 7a. Calf (pivot at knee y=0, extends down to ankle at y=-0.34)
        let mut calf = MeshData::new();
        add_tapered_tube(&mut calf, -0.25, 0.0, 0.052, 0.064, seg_mid, 1, style.trousers, style.trousers, false, true, Mat4::IDENTITY);
        add_tapered_tube(&mut calf, -0.35, -0.23, 0.053, 0.058, seg_mid, 1, style.boots, [style.boots[0] * 1.1, style.boots[1] * 1.1, style.boots[2] * 1.1], true, true, Mat4::IDENTITY);

        // 7b. Articulated Explorer Boot (pivot at ankle y=0, flat rubber sole at y=-0.10!)
        let mut boot = MeshData::new();
        add_tapered_tube(&mut boot, -0.09, 0.01, 0.056, 0.054, seg_mid, 1, style.boots, style.boots, true, true, Mat4::IDENTITY);
        add_ellipsoid(&mut boot, 0.058, 0.044, 0.112, stk_mid, seg_mid, style.boots, Mat4::translation(Vec3::new(0.0, -0.065, 0.058)), |_| 1.0);
        add_box(&mut boot, Vec3::new(0.0, -0.094, 0.048), Vec3::new(0.122, 0.028, 0.235), [0.11, 0.08, 0.06]);

        // 8. Tool: Woodcutter's steel hand-axe OR merchant walking staff
        let mut tool = MeshData::new();
        if style.carry_staff {
            add_beam(&mut tool, Vec3::new(0.0, -0.92, 0.0), Vec3::new(0.0, 0.65, 0.0), 0.024, [0.58, 0.44, 0.28]);
        } else {
            add_beam(&mut tool, Vec3::new(0.0, -0.10, 0.0), Vec3::new(0.0, 0.56, 0.0), 0.022, [0.68, 0.50, 0.30]);
            add_ellipsoid(
                &mut tool,
                0.024,
                0.085,
                0.115,
                stk_mid,
                seg_mid,
                [0.58, 0.63, 0.66],
                Mat4::translation(Vec3::new(0.0, 0.52, 0.065)),
                |_| 1.0,
            );
        }

        // 9. Pre-merged single-draw idle character mesh (lets idle NPCs like Merchant render in 1 draw instead of 14!)
        let mut static_idle = MeshData::new();
        let hip_y = 0.858f32;
        let root_idle = Mat4::translation(Vec3::new(0.0, hip_y, 0.0));
        static_idle.append_transformed(&torso, root_idle, [1.0; 3]);
        static_idle.append_transformed(&head, root_idle.mul(Mat4::translation(Vec3::new(0.0, 0.49, 0.01))), [1.0; 3]);
        for &sgn in &[-1.0f32, 1.0] {
            let th_m = root_idle.mul(Mat4::translation(Vec3::new(sgn * 0.092, -0.02, 0.0)));
            let ca_m = th_m.mul(Mat4::translation(Vec3::new(0.0, -0.39, 0.0)));
            let bo_m = ca_m.mul(Mat4::translation(Vec3::new(0.0, -0.34, 0.0)));
            static_idle.append_transformed(&thigh, th_m, [1.0; 3]);
            static_idle.append_transformed(&calf, ca_m, [1.0; 3]);
            static_idle.append_transformed(&boot, bo_m, [1.0; 3]);

            let is_right = sgn > 0.0;
            let arm_pitch = if is_right && style.carry_staff { -0.32 } else { 0.0 };
            let elbow = if is_right && style.carry_staff { -0.72 } else { -0.22 };
            let ua_m = root_idle
                .mul(Mat4::translation(Vec3::new(sgn * 0.20, 0.42, 0.0)))
                .mul(Mat4::rotation_z(sgn * 0.14))
                .mul(Mat4::rotation_x(arm_pitch));
            let fa_m = ua_m.mul(Mat4::translation(Vec3::new(0.0, -0.26, 0.0))).mul(Mat4::rotation_x(elbow));
            static_idle.append_transformed(&upper_arm, ua_m, [1.0; 3]);
            static_idle.append_transformed(&forearm, fa_m, [1.0; 3]);
            if is_right {
                let tm = fa_m
                    .mul(Mat4::translation(Vec3::new(0.0, -0.24, 0.04)))
                    .mul(Mat4::rotation_x(if style.carry_staff { 0.55 } else { 1.15 }));
                static_idle.append_transformed(&tool, tm, [1.0; 3]);
            }
        }

        let contact = build_contact_disc(1.0);

        Ok(Self {
            torso_pack: renderer.upload_mesh(gpu, &torso, &format!("{label}_torso_pack"))?,
            head_hat: renderer.upload_mesh(gpu, &head, &format!("{label}_head"))?,
            upper_arm: renderer.upload_mesh(gpu, &upper_arm, &format!("{label}_uarm"))?,
            forearm: renderer.upload_mesh(gpu, &forearm, &format!("{label}_farm"))?,
            thigh: renderer.upload_mesh(gpu, &thigh, &format!("{label}_thigh"))?,
            calf: renderer.upload_mesh(gpu, &calf, &format!("{label}_calf"))?,
            boot: renderer.upload_mesh(gpu, &boot, &format!("{label}_boot"))?,
            tool: renderer.upload_mesh(gpu, &tool, &format!("{label}_tool"))?,
            static_idle: renderer.upload_mesh(gpu, &static_idle, &format!("{label}_idle"))?,
            contact: renderer.upload_mesh(gpu, &contact, &format!("{label}_contact"))?,
            soft_shadow_tex: renderer.soft_shadow_texture(),
            carry_staff: style.carry_staff,
            handheld,
        })
    }

    /// Emit a stationary idle NPC as ONE single GPU draw call + 1 soft ground contact shadow!
    /// Saves 28+ draw calls per frame on Mali-G31 MC1 handhelds while preserving identical look & grounding.
    pub fn emit_static_idle(&self, pose: &HumanoidPose, terrain: &Heightfield, out: &mut Vec<DrawItem>) {
        let s = pose.scale;
        let gy = terrain.height_at(pose.pos.x, pose.pos.z);
        out.push(Self::ground_decal_draw(
            self.contact,
            self.soft_shadow_tex,
            terrain,
            pose.pos.x,
            pose.pos.z,
            -100.0,
            0.58 * s,
            0.54,
        ));
        let model = Mat4::translation(Vec3::new(pose.pos.x, gy - 0.025 * s, pose.pos.z))
            .mul(Mat4::rotation_y(pose.yaw))
            .mul(Mat4::scale(Vec3::new(s, s, s)));
        let mut d = DrawItem::opaque(self.static_idle, model, MaterialKind::Canvas, gy);
        d.roughness = 0.80;
        out.push(d);
    }

    pub fn contact_mesh(&self) -> GpuMesh {
        self.contact
    }

    pub fn is_handheld(&self) -> bool {
        self.handheld
    }

    pub fn soft_shadow_tex(&self) -> TextureId {
        self.soft_shadow_tex
    }

    /// Build a terrain-aligned transform placing a soft Gaussian ground-contact shadow flush on the slope.
    pub fn ground_decal_draw(
        contact_mesh: GpuMesh,
        soft_shadow_tex: TextureId,
        terrain: &Heightfield,
        x: f32,
        z: f32,
        min_floor_y: f32,
        radius: f32,
        alpha: f32,
    ) -> DrawItem {
        let ty = terrain.height_at(x, z);
        let on_deck = min_floor_y > ty + 0.06;
        let gy = if on_deck { min_floor_y } else { ty };
        let n = if on_deck { Vec3::Y } else { terrain.normal_at(x, z).normalize() };
        let right = Vec3::new(0.0, 0.0, 1.0).cross(n).normalize();
        let fwd = n.cross(right).normalize();
        let pos = Vec3::new(x, gy, z) + n * 0.022;
        let model = Mat4 {
            cols: [
                [right.x * radius, right.y * radius, right.z * radius, 0.0],
                [n.x, n.y, n.z, 0.0],
                [fwd.x * radius, fwd.y * radius, fwd.z * radius, 0.0],
                [pos.x, pos.y, pos.z, 1.0],
            ],
        };
        let mut d = DrawItem::opaque(contact_mesh, model, MaterialKind::Solid, gy);
        d.albedo_tex = Some(soft_shadow_tex);
        d.tint = [0.02, 0.025, 0.02, alpha.clamp(0.0, 0.90)];
        d.roughness = 0.98;
        d.metallic = 1.0; // eliminates Fresnel sky rim so contact shadow stays rich & dark at all viewing angles!
        d.normal_strength = 0.0;
        d.double_sided = true;
        d.cast_shadow = false;
        d
    }

    /// Emit all articulated 3D limb draw calls with exact analytic foot-to-terrain planting
    /// and terrain-conforming soft Gaussian sole & body contact shadows!
    pub fn emit(&self, pose: &HumanoidPose, terrain: &Heightfield, out: &mut Vec<DrawItem>) {
        let s = pose.scale;
        let sb = pose.speed_blend.clamp(0.0, 1.0);
        let phase = pose.walk_phase;

        // Zero-slip brisk walk cycle (`stride = 0.52 rad` -> exact step length = 0.805m, full cycle = 1.61m!)
        // +rot_x swings limb BACKWARD (-Z), -rot_x swings limb FORWARD (+Z)
        let stride = phase.sin() * 0.52 * sb;
        let twist = phase.sin() * 0.12 * sb;
        let lean_fwd = 0.06 * sb + (pose.chop_t * PI).sin() * 0.20;

        // Compute exact articulated hip -> knee -> ankle -> flat-sole transforms so the stance boot
        // stays FLAT on the sand with ZERO floating and ZERO tiptoe hover!
        let base_root = Mat4::translation(pose.pos)
            .mul(Mat4::rotation_y(pose.yaw))
            .mul(Mat4::scale(Vec3::new(s, s, s)));

        let leg_params = [(-1.0f32, stride), (1.0, -stride)];
        let mut leg_local_mats = [(Mat4::IDENTITY, Mat4::IDENTITY, Mat4::IDENTITY); 2];
        let mut foot_world_rel = [Vec3::ZERO; 2];
        let mut clearances = [0.0f32; 2];

        let on_deck = pose.pos.y > terrain.height_at(pose.pos.x, pose.pos.z) + 0.06;

        for (i, &(sgn, leg_p)) in leg_params.iter().enumerate() {
            // Forward/stance leg stays straighter; trailing push-off leg bends cleanly backward at the knee
            let knee = (leg_p.max(0.0) * 0.76 + (-leg_p).max(0.0) * 0.10 + 0.03 * sb).min(0.84);
            // Ankle counter-rotates so the boot sole stays FLAT parallel to the ground during stance!
            let is_swing_back = (leg_p * 1.8).clamp(0.0, 1.0);
            let ankle = -(leg_p + knee) * (1.0 - 0.35 * is_swing_back);

            let thigh_l = Mat4::translation(Vec3::new(sgn * 0.092, -0.02, 0.0)).mul(Mat4::rotation_x(leg_p));
            let calf_l = thigh_l.mul(Mat4::translation(Vec3::new(0.0, -0.39, 0.0))).mul(Mat4::rotation_x(knee));
            let boot_l = calf_l.mul(Mat4::translation(Vec3::new(0.0, -0.34, 0.0))).mul(Mat4::rotation_x(ankle));
            leg_local_mats[i] = (thigh_l, calf_l, boot_l);

            // Measure exact heel & toe contact height directly on the heightfield (or elevated porch deck!)
            let heel = base_root.mul(boot_l).transform_point(Vec3::new(0.0, -0.108, -0.05));
            let toe = base_root.mul(boot_l).transform_point(Vec3::new(0.0, -0.108, 0.14));
            let sole = if heel.y <= toe.y { heel } else { toe };
            foot_world_rel[i] = Vec3::new((heel.x + toe.x) * 0.5, sole.y, (heel.z + toe.z) * 0.5);
            let ground_under_foot = if on_deck {
                pose.pos.y
            } else {
                terrain.height_at(foot_world_rel[i].x, foot_world_rel[i].z)
            };
            clearances[i] = sole.y - ground_under_foot;
        }

        // Standing still: match downhill foot (`max` clearance) so NEITHER boot ever hovers above a slope!
        // Walking: match planted stance foot (`min` clearance) so the supporting boot locks solidly onto sand!
        let min_c = clearances[0].min(clearances[1]);
        let max_c = clearances[0].max(clearances[1]);
        let move_t = (sb / 0.16).clamp(0.0, 1.0);
        let ref_clearance = max_c * (1.0 - move_t) + min_c * move_t;
        let embed = if on_deck { 0.008 } else { 0.026 };
        let plant_shift_y = -ref_clearance - embed * s;
        let root = Mat4::translation(pose.pos + Vec3::new(0.0, plant_shift_y, 0.0))
            .mul(Mat4::rotation_y(pose.yaw))
            .mul(Mat4::scale(Vec3::new(s, s, s)));

        let body_m = root.mul(Mat4::rotation_y(twist)).mul(Mat4::rotation_x(lean_fwd));
        let head_m = body_m
            .mul(Mat4::translation(Vec3::new(0.0, 0.49, 0.01)))
            .mul(Mat4::rotation_y(-twist * 0.6))
            .mul(Mat4::rotation_x(-lean_fwd * 0.45));

        let gy = pose.pos.y;
        let deck_y = if on_deck { pose.pos.y } else { -100.0 };

        // 1. Rich terrain-conforming soft Gaussian contact AO under character (+ sole shadows on desktop)
        out.push(Self::ground_decal_draw(
            self.contact,
            self.soft_shadow_tex,
            terrain,
            pose.pos.x,
            pose.pos.z,
            deck_y,
            if self.handheld { 0.62 * s } else { 0.58 * s },
            if self.handheld { 0.56 } else { 0.46 },
        ));
        if !self.handheld {
            for i in 0..2 {
                let fx = foot_world_rel[i].x;
                let fz = foot_world_rel[i].z;
                let foot_y = foot_world_rel[i].y + plant_shift_y;
                let fg = if on_deck { pose.pos.y } else { terrain.height_at(fx, fz) };
                let lift = (foot_y - fg).max(0.0);
                let sole_alpha = 0.74 * (1.0 - (lift / 0.20).clamp(0.0, 1.0));
                if sole_alpha > 0.06 {
                    out.push(Self::ground_decal_draw(
                        self.contact,
                        self.soft_shadow_tex,
                        terrain,
                        fx,
                        fz,
                        deck_y,
                        (0.25 + lift * 0.35) * s,
                        sole_alpha,
                    ));
                }
            }
        }

        let hh = self.handheld;
        let mut push = |mesh: GpuMesh, model: Mat4, mat: MaterialKind, rough: f32, cast_shadow: bool| {
            let mut item = DrawItem::opaque(mesh, model, mat, gy);
            item.roughness = rough;
            item.cast_shadow = cast_shadow;
            out.push(item);
        };

        push(self.torso_pack, body_m, MaterialKind::Canvas, 0.80, true);
        push(self.head_hat, head_m, MaterialKind::Canvas, 0.80, true);

        for &(thigh_l, calf_l, boot_l) in &leg_local_mats {
            let thigh_m = root.mul(thigh_l);
            let calf_m = root.mul(calf_l);
            let boot_m = root.mul(boot_l);
            push(self.thigh, thigh_m, MaterialKind::Canvas, 0.86, true);
            push(self.calf, calf_m, MaterialKind::Canvas, 0.82, !hh);
            push(self.boot, boot_m, MaterialKind::Wood, 0.62, !hh);
        }

        // Left & Right Arms (elbows flex FORWARD = negative rot_x!)
        let chop_swing = if pose.chop_t > 0.001 {
            let p = pose.chop_t;
            if p < 0.42 {
                -(p / 0.42) * 2.15
            } else {
                -2.15 + ((p - 0.42) / 0.58) * 2.75
            }
        } else {
            0.0
        };

        for &(sgn, is_right) in &[(-1.0f32, false), (1.0, true)] {
            let arm_pitch = if is_right && pose.chop_t > 0.001 {
                chop_swing
            } else if is_right && self.carry_staff {
                -0.32
            } else {
                (if is_right { -stride } else { stride }) * 0.68
            };
            let elbow = if is_right && pose.chop_t > 0.001 {
                -0.45
            } else if is_right && self.carry_staff {
                -0.72
            } else {
                -(0.22 + sb * 0.24)
            };
            let uarm_m = body_m
                .mul(Mat4::translation(Vec3::new(sgn * 0.20, 0.42, 0.0)))
                .mul(Mat4::rotation_z(sgn * 0.14))
                .mul(Mat4::rotation_x(arm_pitch));
            let farm_m = uarm_m
                .mul(Mat4::translation(Vec3::new(0.0, -0.26, 0.0)))
                .mul(Mat4::rotation_x(elbow));
            push(self.upper_arm, uarm_m, MaterialKind::Canvas, 0.85, !hh);
            push(self.forearm, farm_m, MaterialKind::Solid, 0.76, !hh);

            if is_right {
                let tool_m = farm_m
                    .mul(Mat4::translation(Vec3::new(0.0, -0.24, 0.04)))
                    .mul(Mat4::rotation_x(if self.carry_staff { 0.55 } else { 1.15 }));
                push(self.tool, tool_m, MaterialKind::Wood, 0.52, !hh);
            }
        }
    }
}
