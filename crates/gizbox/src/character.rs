//! Smooth, realistic-proportioned (slender ~7-head adult explorer) articulated 3D humanoid rig.
//! Zero chibi / zero blocky cubes: sculpted tapered limbs, wide-brim explorer hat, leather backpack,
//! rolled bedroll, and hierarchical walk/idle/axe-swing animation planted cleanly on the terrain heightfield.

use std::f32::consts::PI;

use game_kit_gfx::{GfxDevice, TextureId};
use gizbox_core::{Heightfield, Mat4, MeshData, Vec3};
use gizbox_render::{DrawItem, GizboxRenderer, GpuMesh, MaterialKind};

use crate::meshes::{add_beam, add_box, add_ellipsoid, add_tapered_tube, build_contact_disc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HatStyle {
    Explorer,
    WideStraw,
    KnightHelm,
    WizardHat,
    VisorHelm,
    AviatorCap,
    Beret,
    Skull,
    ChefToque,
    Hood,
}

#[derive(Clone, Copy, Debug)]
pub struct HumanoidStyle {
    pub tunic: [f32; 3],
    pub trousers: [f32; 3],
    pub hat: [f32; 3],
    pub skin: [f32; 3],
    pub pack: [f32; 3],
    pub boots: [f32; 3],
    pub scarf: [f32; 3],
    pub hat_style: HatStyle,
    pub wide_straw_hat: bool,
    pub carry_staff: bool,
    pub cape_color: Option<[f32; 3]>,
    pub accent_glow: Option<[f32; 3]>,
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
            scarf: [0.76, 0.32, 0.21],
            hat_style: HatStyle::Explorer,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: None,
            accent_glow: None,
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
            scarf: [0.68, 0.28, 0.18],
            hat_style: HatStyle::WideStraw,
            wide_straw_hat: true,
            carry_staff: true,
            cape_color: None,
            accent_glow: None,
        }
    }

    /// Co-op Hero A — Spark Blaze (星火 · 焰红): vermilion adventurer jacket, cream scarf, aviator cap, warm ember pack.
    pub fn spark_red() -> Self {
        Self {
            tunic: [0.88, 0.30, 0.20],
            trousers: [0.26, 0.28, 0.34],
            hat: [0.82, 0.24, 0.16],
            skin: [0.88, 0.70, 0.56],
            pack: [0.96, 0.64, 0.20],
            boots: [0.28, 0.18, 0.14],
            scarf: [0.98, 0.88, 0.56],
            hat_style: HatStyle::AviatorCap,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: None,
            accent_glow: Some([1.0, 0.56, 0.18]),
        }
    }

    /// Co-op Hero B — Spark Volt (星火 · 蔚蓝): cobalt-teal coat, gold trim, sleek beret, glowing cyan pack.
    pub fn spark_cyan() -> Self {
        Self {
            tunic: [0.16, 0.62, 0.84],
            trousers: [0.20, 0.26, 0.36],
            hat: [0.14, 0.50, 0.76],
            skin: [0.87, 0.69, 0.55],
            pack: [0.24, 0.90, 0.96],
            boots: [0.18, 0.22, 0.30],
            scarf: [0.96, 0.82, 0.34],
            hat_style: HatStyle::Beret,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: None,
            accent_glow: Some([0.24, 0.92, 1.0]),
        }
    }

    /// Dungeon ARPG Hero — Ember Knight (余烬骑士): steel cuirass, crimson cape, crested knight helm.
    pub fn knight() -> Self {
        Self {
            tunic: [0.58, 0.64, 0.72],
            trousers: [0.34, 0.38, 0.44],
            hat: [0.66, 0.71, 0.78],
            skin: [0.82, 0.65, 0.52],
            pack: [0.40, 0.44, 0.50],
            boots: [0.24, 0.26, 0.30],
            scarf: [0.84, 0.20, 0.18],
            hat_style: HatStyle::KnightHelm,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: Some([0.78, 0.16, 0.16]),
            accent_glow: Some([1.0, 0.74, 0.26]),
        }
    }

    /// Dungeon ARPG Hero — Starlight Mage (星辉法师): royal indigo robe, gold rune trim, pointed wizard hat.
    pub fn mage() -> Self {
        Self {
            tunic: [0.24, 0.26, 0.64],
            trousers: [0.18, 0.18, 0.44],
            hat: [0.22, 0.22, 0.58],
            skin: [0.88, 0.72, 0.58],
            pack: [0.38, 0.28, 0.56],
            boots: [0.24, 0.18, 0.28],
            scarf: [0.96, 0.80, 0.30],
            hat_style: HatStyle::WizardHat,
            wide_straw_hat: false,
            carry_staff: true,
            cape_color: Some([0.30, 0.24, 0.72]),
            accent_glow: Some([0.40, 0.86, 1.0]),
        }
    }

    /// Top-Down Shooter Hero — Neon Gunner (霓虹特工): tactical charcoal armor, neon-cyan visor helm.
    pub fn gunner() -> Self {
        Self {
            tunic: [0.24, 0.28, 0.34],
            trousers: [0.18, 0.20, 0.25],
            hat: [0.22, 0.25, 0.32],
            skin: [0.84, 0.66, 0.52],
            pack: [0.20, 0.24, 0.30],
            boots: [0.15, 0.17, 0.22],
            scarf: [0.16, 0.94, 0.96],
            hat_style: HatStyle::VisorHelm,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: None,
            accent_glow: Some([0.16, 0.94, 1.0]),
        }
    }

    /// Classic Dungeon Enemy — Bone Warrior (骸骨战士): ivory skull & ribs, tattered slate mantle.
    pub fn skeleton() -> Self {
        Self {
            tunic: [0.76, 0.74, 0.66],
            trousers: [0.34, 0.32, 0.36],
            hat: [0.84, 0.82, 0.74],
            skin: [0.86, 0.84, 0.76],
            pack: [0.24, 0.22, 0.28],
            boots: [0.24, 0.22, 0.22],
            scarf: [0.46, 0.18, 0.26],
            hat_style: HatStyle::Skull,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: Some([0.28, 0.22, 0.32]),
            accent_glow: Some([1.0, 0.42, 0.18]),
        }
    }

    /// Boss Guardian — Obsidian Golem (黑曜石巨像): heavy volcanic stone armor with glowing magma core.
    pub fn boss_golem() -> Self {
        Self {
            tunic: [0.22, 0.20, 0.26],
            trousers: [0.18, 0.16, 0.22],
            hat: [0.28, 0.24, 0.30],
            skin: [0.30, 0.26, 0.30],
            pack: [0.96, 0.44, 0.14],
            boots: [0.16, 0.14, 0.18],
            scarf: [1.0, 0.48, 0.14],
            hat_style: HatStyle::KnightHelm,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: Some([0.52, 0.14, 0.10]),
            accent_glow: Some([1.0, 0.50, 0.12]),
        }
    }

    /// Sushi Master Chef (寿司主厨): crisp white apron coat, indigo headband/scarf, tall pleated chef toque.
    pub fn chef() -> Self {
        Self {
            tunic: [0.94, 0.93, 0.90],
            trousers: [0.22, 0.25, 0.34],
            hat: [0.97, 0.96, 0.94],
            skin: [0.87, 0.69, 0.55],
            pack: [0.22, 0.28, 0.42],
            boots: [0.20, 0.18, 0.18],
            scarf: [0.20, 0.34, 0.62],
            hat_style: HatStyle::ChefToque,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: None,
            accent_glow: None,
        }
    }

    /// Hooded Rogue / Traveller (夜宵游侠 / 旅人): forest-emerald hooded cloak, amber scarf, agile boots.
    pub fn rogue() -> Self {
        Self {
            tunic: [0.20, 0.46, 0.36],
            trousers: [0.24, 0.22, 0.20],
            hat: [0.18, 0.42, 0.32],
            skin: [0.86, 0.68, 0.54],
            pack: [0.46, 0.30, 0.16],
            boots: [0.26, 0.18, 0.12],
            scarf: [0.94, 0.64, 0.22],
            hat_style: HatStyle::Hood,
            wide_straw_hat: false,
            carry_staff: false,
            cape_color: Some([0.16, 0.38, 0.30]),
            accent_glow: None,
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

/// Optional non-uniform torso/body scaling (used for belly swelling, squash-and-stretch, etc.).
#[derive(Clone, Copy, Debug)]
pub struct BodyScale {
    pub sx: f32,
    pub sy: f32,
    pub sz: f32,
}

impl Default for BodyScale {
    fn default() -> Self {
        Self { sx: 1.0, sy: 1.0, sz: 1.0 }
    }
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
        // Neck scarf / collar accent
        add_tapered_tube(
            &mut torso,
            0.44,
            0.51,
            0.135,
            0.115,
            seg_mid,
            1,
            [style.scarf[0] * 0.92, style.scarf[1] * 0.92, style.scarf[2] * 0.92],
            style.scarf,
            false,
            true,
            Mat4::scale(Vec3::new(1.0, 1.0, 0.84)),
        );
        if let Some(glow) = style.accent_glow {
            add_box(&mut torso, Vec3::new(0.0, 0.28, 0.12), Vec3::new(0.11, 0.08, 0.05), glow);
        }
        if let Some(cape) = style.cape_color {
            add_box(&mut torso, Vec3::new(0.0, 0.06, -0.17), Vec3::new(0.36, 0.68, 0.05), cape);
        }
        if !handheld {
            add_ellipsoid(&mut torso, 0.055, 0.068, 0.042, 6, 8, style.pack, Mat4::translation(Vec3::new(-0.16, 0.01, 0.05)), |_| 1.0);
            add_ellipsoid(&mut torso, 0.025, 0.028, 0.022, 5, 8, [0.88, 0.72, 0.34], Mat4::translation(Vec3::new(0.0, 0.04, 0.115)), |_| 1.0);
        }
        // Shoulders smoothly rounded
        for &s in &[-1.0f32, 1.0] {
            add_ellipsoid(&mut torso, 0.085, 0.085, 0.08, stk_mid, seg_mid, style.tunic, Mat4::translation(Vec3::new(s * 0.195, 0.43, 0.0)), |_| 1.0);
        }

        // 2. Sculpted backpack (omitted on caped heroes to keep silhouette clean!)
        if style.cape_color.is_none() {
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
        }

        // 3. Neck, sculpted realistic head, and distinct silhouette headgear per HatStyle
        let mut head = MeshData::new();
        add_tapered_tube(&mut head, 0.0, 0.10, 0.052, 0.048, seg_lo, 1, style.skin, style.skin, false, false, Mat4::IDENTITY);
        add_ellipsoid(&mut head, 0.095, 0.118, 0.105, stk_hi, seg_hi, style.skin, Mat4::translation(Vec3::new(0.0, 0.17, 0.01)), |_| 1.0);
        match style.hat_style {
            HatStyle::Explorer | HatStyle::WideStraw => {
                add_ellipsoid(&mut head, 0.098, 0.095, 0.102, stk_mid, seg_mid, [0.24, 0.15, 0.09], Mat4::translation(Vec3::new(0.0, 0.20, -0.02)), |_| 1.0);
                if !style.wide_straw_hat {
                    add_beam(&mut head, Vec3::new(0.0, 0.14, -0.09), Vec3::new(0.0, -0.06, -0.13), 0.032, [0.24, 0.15, 0.09]);
                }
                let brim_r = if style.wide_straw_hat { 0.265 } else { 0.225 };
                add_tapered_tube(
                    &mut head, 0.22, 0.255, brim_r, brim_r * 0.62, if handheld { 9 } else { 16 }, 1,
                    [style.hat[0] * 0.90, style.hat[1] * 0.90, style.hat[2] * 0.88], style.hat,
                    true, false, Mat4::translation(Vec3::new(0.0, 0.0, 0.005)).mul(Mat4::rotation_x(-0.06)),
                );
                add_tapered_tube(
                    &mut head, 0.245, 0.285, 0.125, 0.122, if handheld { 8 } else { 14 }, 1,
                    style.boots, style.boots, false, false, Mat4::IDENTITY,
                );
                add_ellipsoid(
                    &mut head, 0.118, 0.095, 0.122, stk_mid, if handheld { 8 } else { 14 },
                    [style.hat[0] * 1.06, style.hat[1] * 1.06, style.hat[2] * 1.04],
                    Mat4::translation(Vec3::new(0.0, 0.30, 0.0)), |_| 1.0,
                );
            }
            HatStyle::KnightHelm => {
                add_ellipsoid(&mut head, 0.122, 0.138, 0.128, stk_hi, seg_hi, style.hat, Mat4::translation(Vec3::new(0.0, 0.19, 0.0)), |_| 1.0);
                // Visor slit + crimson plume crest
                add_box(&mut head, Vec3::new(0.0, 0.175, 0.118), Vec3::new(0.14, 0.036, 0.045), [0.10, 0.11, 0.15]);
                add_box(&mut head, Vec3::new(0.0, 0.33, -0.02), Vec3::new(0.048, 0.13, 0.24), style.scarf);
            }
            HatStyle::WizardHat => {
                let brim_r = 0.255;
                add_tapered_tube(&mut head, 0.22, 0.255, brim_r, brim_r * 0.56, if handheld { 9 } else { 16 }, 1, style.hat, style.hat, true, false, Mat4::IDENTITY);
                add_tapered_tube(&mut head, 0.24, 0.285, 0.128, 0.124, seg_mid, 1, style.scarf, style.scarf, false, false, Mat4::IDENTITY);
                add_tapered_tube(&mut head, 0.27, 0.62, 0.124, 0.012, seg_mid, 2, style.hat, [style.hat[0] * 1.18, style.hat[1] * 1.18, style.hat[2] * 1.25], false, true, Mat4::rotation_x(-0.18));
            }
            HatStyle::VisorHelm => {
                add_ellipsoid(&mut head, 0.118, 0.132, 0.125, stk_hi, seg_hi, style.hat, Mat4::translation(Vec3::new(0.0, 0.19, 0.0)), |_| 1.0);
                let visor_c = style.accent_glow.unwrap_or([0.18, 0.96, 1.0]);
                add_box(&mut head, Vec3::new(0.0, 0.185, 0.11), Vec3::new(0.18, 0.068, 0.06), visor_c);
            }
            HatStyle::AviatorCap => {
                add_ellipsoid(&mut head, 0.112, 0.115, 0.115, stk_mid, seg_mid, style.hat, Mat4::translation(Vec3::new(0.0, 0.22, -0.01)), |_| 1.0);
                // Twin aviator goggles on forehead
                for &sx in &[-0.052f32, 0.052] {
                    add_ellipsoid(&mut head, 0.044, 0.038, 0.036, 4, 6, style.scarf, Mat4::translation(Vec3::new(sx, 0.24, 0.105)), |_| 1.0);
                }
            }
            HatStyle::Beret => {
                add_ellipsoid(&mut head, 0.102, 0.095, 0.105, stk_mid, seg_mid, [0.20, 0.16, 0.14], Mat4::translation(Vec3::new(0.0, 0.20, -0.015)), |_| 1.0);
                add_ellipsoid(&mut head, 0.165, 0.078, 0.155, stk_mid, seg_hi, style.hat, Mat4::translation(Vec3::new(0.03, 0.285, -0.01)).mul(Mat4::rotation_z(-0.20)), |_| 1.0);
                add_ellipsoid(&mut head, 0.032, 0.032, 0.032, 3, 5, style.scarf, Mat4::translation(Vec3::new(0.03, 0.35, -0.01)), |_| 1.0);
            }
            HatStyle::Skull => {
                // Dark glowing eye sockets + iron crown band
                for &sx in &[-0.038f32, 0.038] {
                    add_ellipsoid(&mut head, 0.026, 0.026, 0.025, 3, 5, style.accent_glow.unwrap_or([1.0, 0.42, 0.15]), Mat4::translation(Vec3::new(sx, 0.18, 0.096)), |_| 1.0);
                }
                add_tapered_tube(&mut head, 0.23, 0.27, 0.108, 0.112, seg_mid, 1, [0.32, 0.30, 0.36], [0.32, 0.30, 0.36], false, true, Mat4::IDENTITY);
            }
            HatStyle::ChefToque => {
                // Tall white chef hat with pleated puffy crown
                add_tapered_tube(&mut head, 0.21, 0.34, 0.112, 0.125, seg_hi, 1, style.hat, style.hat, false, false, Mat4::IDENTITY);
                add_ellipsoid(&mut head, 0.145, 0.12, 0.145, stk_mid, seg_hi, style.hat, Mat4::translation(Vec3::new(0.0, 0.38, 0.0)), |_| 1.0);
            }
            HatStyle::Hood => {
                // Soft draped adventurer hood framing the face
                add_ellipsoid(&mut head, 0.126, 0.140, 0.135, stk_hi, seg_hi, style.hat, Mat4::translation(Vec3::new(0.0, 0.19, -0.022)), |_| 1.0);
                add_tapered_tube(&mut head, 0.24, 0.35, 0.11, 0.03, seg_mid, 1, style.hat, style.hat, false, true, Mat4::translation(Vec3::new(0.0, 0.0, -0.06)).mul(Mat4::rotation_x(-0.45)));
            }
        }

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
        self.emit_styled(
            pose,
            terrain,
            Some(self.tool),
            false,
            [1.0, 1.0, 1.0, 1.0],
            [0.0; 3],
            0.0,
            false,
            out,
        );
    }

    /// Flexible multi-genre emitter supporting swappable hand weapons, aim/gun posture,
    /// hit-flash emissive tinting, and ultra-fast 2-draw LOD for swarms of 20+ enemies on V30!
    #[allow(clippy::too_many_arguments)]
    pub fn emit_styled(
        &self,
        pose: &HumanoidPose,
        terrain: &Heightfield,
        weapon_override: Option<GpuMesh>,
        aim_gun_pose: bool,
        tint: [f32; 4],
        emissive: [f32; 3],
        emissive_strength: f32,
        fast_lod: bool,
        out: &mut Vec<DrawItem>,
    ) {
        self.emit_styled_scaled(
            pose,
            BodyScale::default(),
            terrain,
            weapon_override,
            aim_gun_pose,
            tint,
            emissive,
            emissive_strength,
            fast_lod,
            out,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit_styled_scaled(
        &self,
        pose: &HumanoidPose,
        body_scale: BodyScale,
        terrain: &Heightfield,
        weapon_override: Option<GpuMesh>,
        aim_gun_pose: bool,
        tint: [f32; 4],
        emissive: [f32; 3],
        emissive_strength: f32,
        fast_lod: bool,
        out: &mut Vec<DrawItem>,
    ) {
        let s = pose.scale;
        let sb = pose.speed_blend.clamp(0.0, 1.0);
        let phase = pose.walk_phase;

        if fast_lod {
            // Fast 2-draw mob LOD: contact shadow + animated bouncing/tilting body (keeps 20+ enemies at 30 FPS on V30!)
            let gy = terrain.height_at(pose.pos.x, pose.pos.z);
            let on_deck = pose.pos.y > gy + 0.06;
            let base_y = if on_deck { pose.pos.y } else { gy };
            let bob = (phase.sin().abs() * 0.075 * sb) * s;
            let sway = phase.sin() * 0.09 * sb;
            let lunge = (pose.chop_t * PI).sin() * 0.28;
            out.push(Self::ground_decal_draw(
                self.contact,
                self.soft_shadow_tex,
                terrain,
                pose.pos.x,
                pose.pos.z,
                if on_deck { pose.pos.y } else { -100.0 },
                0.58 * s * body_scale.sx.max(body_scale.sz),
                0.52,
            ));
            let model = Mat4::translation(Vec3::new(pose.pos.x, base_y - 0.025 * s + bob, pose.pos.z))
                .mul(Mat4::rotation_y(pose.yaw))
                .mul(Mat4::rotation_z(sway))
                .mul(Mat4::rotation_x(lunge))
                .mul(Mat4::scale(Vec3::new(s * body_scale.sx, s * body_scale.sy, s * body_scale.sz)));
            let mut d = DrawItem::opaque(self.static_idle, model, MaterialKind::Canvas, base_y);
            d.roughness = 0.78;
            d.tint = tint;
            d.emissive = emissive;
            d.emissive_strength = emissive_strength;
            out.push(d);
            return;
        }

        // Zero-slip brisk walk cycle (`stride = 0.52 rad` -> exact step length = 0.805m, full cycle = 1.61m!)
        // +rot_x swings limb BACKWARD (-Z), -rot_x swings limb FORWARD (+Z)
        let stride = phase.sin() * 0.52 * sb;
        let twist = phase.sin() * 0.12 * sb;
        let lean_fwd = 0.06 * sb + (pose.chop_t * PI).sin() * 0.20;

        let base_root = Mat4::translation(pose.pos)
            .mul(Mat4::rotation_y(pose.yaw))
            .mul(Mat4::scale(Vec3::new(s, s, s)));

        let leg_params = [(-1.0f32, stride), (1.0, -stride)];
        let mut leg_local_mats = [(Mat4::IDENTITY, Mat4::IDENTITY, Mat4::IDENTITY); 2];
        let mut foot_world_rel = [Vec3::ZERO; 2];
        let mut clearances = [0.0f32; 2];

        let on_deck = pose.pos.y > terrain.height_at(pose.pos.x, pose.pos.z) + 0.06;

        for (i, &(sgn, leg_p)) in leg_params.iter().enumerate() {
            let knee = (leg_p.max(0.0) * 0.76 + (-leg_p).max(0.0) * 0.10 + 0.03 * sb).min(0.84);
            let is_swing_back = (leg_p * 1.8).clamp(0.0, 1.0);
            let ankle = -(leg_p + knee) * (1.0 - 0.35 * is_swing_back);

            let thigh_l = Mat4::translation(Vec3::new(sgn * 0.092, -0.02, 0.0)).mul(Mat4::rotation_x(leg_p));
            let calf_l = thigh_l.mul(Mat4::translation(Vec3::new(0.0, -0.39, 0.0))).mul(Mat4::rotation_x(knee));
            let boot_l = calf_l.mul(Mat4::translation(Vec3::new(0.0, -0.34, 0.0))).mul(Mat4::rotation_x(ankle));
            leg_local_mats[i] = (thigh_l, calf_l, boot_l);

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
            item.tint = tint;
            item.emissive = emissive;
            item.emissive_strength = emissive_strength;
            out.push(item);
        };

        let torso_m = body_m.mul(Mat4::scale(Vec3::new(body_scale.sx, body_scale.sy, body_scale.sz)));
        push(self.torso_pack, torso_m, MaterialKind::Canvas, 0.80, true);
        push(self.head_hat, head_m, MaterialKind::Canvas, 0.80, true);

        for &(thigh_l, calf_l, boot_l) in &leg_local_mats {
            let thigh_m = root.mul(thigh_l);
            let calf_m = root.mul(calf_l);
            let boot_m = root.mul(boot_l);
            push(self.thigh, thigh_m, MaterialKind::Canvas, 0.86, true);
            push(self.calf, calf_m, MaterialKind::Canvas, 0.82, !hh);
            push(self.boot, boot_m, MaterialKind::Wood, 0.62, !hh);
        }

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
            let arm_pitch = if aim_gun_pose && is_right {
                -1.35 + (pose.chop_t * PI).sin() * 0.25
            } else if aim_gun_pose && !is_right {
                -0.95
            } else if is_right && pose.chop_t > 0.001 {
                chop_swing
            } else if is_right && self.carry_staff {
                -0.32
            } else {
                (if is_right { -stride } else { stride }) * 0.68
            };
            let elbow = if aim_gun_pose {
                -0.18
            } else if is_right && pose.chop_t > 0.001 {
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
                if let Some(wmesh) = weapon_override {
                    let rot_x = if aim_gun_pose {
                        0.02
                    } else if self.carry_staff {
                        0.55
                    } else {
                        1.15
                    };
                    let tool_m = farm_m
                        .mul(Mat4::translation(Vec3::new(0.0, -0.24, 0.04)))
                        .mul(Mat4::rotation_x(rot_x));
                    push(wmesh, tool_m, MaterialKind::Solid, 0.38, !hh);
                }
            }
        }
    }
}
