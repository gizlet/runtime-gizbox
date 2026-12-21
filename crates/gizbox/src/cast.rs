//! Built-in Gizlet Universe Character Cast & Swappable Weapon Socket Bank.
//!
//! Gives every `.gbx` creator instant access to a curated cast of iconic 3D stylized
//! characters (like Nintendo's Mario cast) and swappable hand weapons — zero external
//! modeling required to prototype Co-op Adventures, Dungeon ARPGs, Twin-Stick Shooters,
//! or Island Survival RPGs!

use std::collections::HashMap;
use std::f32::consts::PI;

use game_kit_gfx::GfxDevice;
use gizbox_core::{Mat4, MeshData, Vec3};
use gizbox_render::{GizboxRenderer, GpuMesh};

use crate::character::{HumanoidRig, HumanoidStyle};
use crate::meshes::{add_beam, add_box, add_ellipsoid, add_tapered_tube, build_contact_disc};

/// Descriptor for a built-in engine character exposed to creators (`gbx.cast.list()` / `gizbox cast`).
#[derive(Clone, Copy, Debug)]
pub struct CastEntry {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub role: &'static str,
    pub default_weapon: &'static str,
}

pub const BUILTIN_CAST: &[CastEntry] = &[
    CastEntry { id: "ranger",     name_zh: "小猎人 · 林恩",   name_en: "Ranger Lynn",    role: "探险/生存主角",     default_weapon: "axe" },
    CastEntry { id: "merchant",   name_zh: "商队老板 · 老周", name_en: "Merchant Zhou",  role: "商人/NPC向导",      default_weapon: "staff" },
    CastEntry { id: "spark_red",  name_zh: "星火 · 焰红",     name_en: "Spark Blaze",    role: "双人合作主角 A",    default_weapon: "wrench" },
    CastEntry { id: "spark_cyan", name_zh: "星火 · 蔚蓝",     name_en: "Spark Volt",     role: "双人合作主角 B",    default_weapon: "wrench" },
    CastEntry { id: "knight",     name_zh: "余烬骑士 · 艾伦", name_en: "Ember Knight",   role: "近战 ARPG 主角",    default_weapon: "sword" },
    CastEntry { id: "mage",       name_zh: "星辉法师 · 莉娜", name_en: "Starlight Mage", role: "法术 ARPG 主角",    default_weapon: "staff" },
    CastEntry { id: "gunner",     name_zh: "霓虹特工 · 凯",   name_en: "Neon Gunner",    role: "双摇杆枪战主角",    default_weapon: "blaster" },
    CastEntry { id: "fox",        name_zh: "灵狐伙伴 · 绒尾", name_en: "Island Fox",     role: "glTF骨骼伙伴",      default_weapon: "none" },
    CastEntry { id: "skeleton",   name_zh: "骸骨战士",        name_en: "Bone Warrior",   role: "地牢/近战敌人",     default_weapon: "sword" },
    CastEntry { id: "slime",      name_zh: "晶核史莱姆",      name_en: "Crystal Slime",  role: "弹性史莱姆怪物",    default_weapon: "none" },
    CastEntry { id: "drone",      name_zh: "安保机兵",        name_en: "Security Drone", role: "悬浮射击无人机",    default_weapon: "none" },
    CastEntry { id: "boss_golem", name_zh: "黑曜石巨像",      name_en: "Obsidian Golem", role: "大型 Boss 单位",    default_weapon: "greatsword" },
    CastEntry { id: "chef",       name_zh: "寿司主厨",        name_en: "Master Chef",    role: "餐厅主厨/NPC",      default_weapon: "none" },
    CastEntry { id: "rogue",      name_zh: "夜宵游侠 · 旅人", name_en: "Night Rogue",    role: "敏捷/大胃王主角",   default_weapon: "none" },
    CastEntry { id: "hen",        name_zh: "农场小鸡",        name_en: "Farm Hen",       role: "温顺动物单位",      default_weapon: "none" },
    CastEntry { id: "sheep",      name_zh: "棉绒小羊",        name_en: "Fluffy Sheep",   role: "温顺牧场动物",      default_weapon: "none" },
    CastEntry { id: "deer",       name_zh: "林间小鹿",        name_en: "Forest Deer",    role: "机警野生动物",      default_weapon: "none" },
    CastEntry { id: "boar",       name_zh: "丛林野猪",        name_en: "Jungle Boar",    role: "冲锋野生动物",      default_weapon: "none" },
    CastEntry { id: "wolf",       name_zh: "深林灰狼",        name_en: "Forest Wolf",    role: "凶猛/可驯服护卫",   default_weapon: "none" },
    CastEntry { id: "plate",      name_zh: "回转寿司盘",      name_en: "Sushi Plate",    role: "可染色美食/道具盘", default_weapon: "none" },
];

/// Built-in swappable right-hand socket weapons/tools usable by any humanoid cast member.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeaponKind {
    None,
    Axe,
    Staff,
    Sword,
    Greatsword,
    Blaster,
    Shotgun,
    Laser,
    Wrench,
}

impl WeaponKind {
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "" | "none" | "unarmed" => Self::None,
            "axe" | "hatchet" => Self::Axe,
            "staff" | "wand" | "arcane_staff" => Self::Staff,
            "sword" | "blade" => Self::Sword,
            "greatsword" | "ember_blade" | "fire_sword" => Self::Greatsword,
            "blaster" | "rifle" | "pistol" | "pulse" => Self::Blaster,
            "shotgun" | "scatter" => Self::Shotgun,
            "laser" | "railgun" | "plasma" => Self::Laser,
            "wrench" | "magnet" | "tool" => Self::Wrench,
            _ => Self::Sword,
        }
    }

    pub fn is_gun(self) -> bool {
        matches!(self, Self::Blaster | Self::Shotgun | Self::Laser)
    }

    pub fn is_staff(self) -> bool {
        matches!(self, Self::Staff)
    }
}

/// Build a sculpted 3D weapon mesh oriented in the character's right-hand socket frame.
pub fn build_weapon_mesh(kind: WeaponKind, handheld: bool) -> MeshData {
    let seg = if handheld { 5usize } else { 8 };
    let stk = if handheld { 4usize } else { 6 };
    let mut m = MeshData::new();
    match kind {
        WeaponKind::None => {}
        WeaponKind::Axe => {
            add_beam(&mut m, Vec3::new(0.0, -0.10, 0.0), Vec3::new(0.0, 0.56, 0.0), 0.022, [0.68, 0.50, 0.30]);
            add_ellipsoid(
                &mut m, 0.024, 0.085, 0.115, stk, seg, [0.58, 0.63, 0.66],
                Mat4::translation(Vec3::new(0.0, 0.52, 0.065)), |_| 1.0,
            );
        }
        WeaponKind::Staff => {
            add_beam(&mut m, Vec3::new(0.0, -0.82, 0.0), Vec3::new(0.0, 0.68, 0.0), 0.026, [0.46, 0.32, 0.20]);
            // Brass collar + glowing sapphire/gold arcane orb
            add_tapered_tube(
                &mut m, 0.60, 0.70, 0.048, 0.072, seg, 1,
                [0.86, 0.70, 0.30], [0.95, 0.80, 0.38], true, true, Mat4::IDENTITY,
            );
            add_ellipsoid(
                &mut m, 0.095, 0.115, 0.095, stk, seg, [0.35, 0.86, 1.0],
                Mat4::translation(Vec3::new(0.0, 0.80, 0.0)), |_| 1.0,
            );
        }
        WeaponKind::Sword => {
            // Wrapped grip + gold crossguard + tapered gleaming steel blade
            add_beam(&mut m, Vec3::new(0.0, -0.14, 0.0), Vec3::new(0.0, 0.08, 0.0), 0.024, [0.36, 0.22, 0.14]);
            add_box(&mut m, Vec3::new(0.0, 0.09, 0.0), Vec3::new(0.045, 0.036, 0.24), [0.88, 0.74, 0.34]);
            add_tapered_tube(
                &mut m, 0.10, 0.92, 0.044, 0.008, 4, 1,
                [0.76, 0.82, 0.90], [0.94, 0.97, 1.0], true, true,
                Mat4::scale(Vec3::new(0.45, 1.0, 1.35)),
            );
        }
        WeaponKind::Greatsword => {
            // Heavy ornate hilt + glowing ember-forged greatsword blade
            add_beam(&mut m, Vec3::new(0.0, -0.22, 0.0), Vec3::new(0.0, 0.10, 0.0), 0.030, [0.28, 0.18, 0.14]);
            add_box(&mut m, Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.065, 0.055, 0.36), [0.95, 0.68, 0.22]);
            add_tapered_tube(
                &mut m, 0.13, 1.24, 0.078, 0.014, 4, 1,
                [1.0, 0.56, 0.16], [1.0, 0.88, 0.38], true, true,
                Mat4::scale(Vec3::new(0.42, 1.0, 1.65)),
            );
        }
        WeaponKind::Blaster => {
            // Sleek pulse rifle pointing along +Y (pitched forward by hand socket)
            add_box(&mut m, Vec3::new(0.0, 0.06, -0.02), Vec3::new(0.075, 0.28, 0.11), [0.24, 0.27, 0.33]);
            add_box(&mut m, Vec3::new(0.0, 0.34, 0.02), Vec3::new(0.065, 0.38, 0.085), [0.34, 0.38, 0.45]);
            // Glowing cyan energy barrel strip
            add_box(&mut m, Vec3::new(0.0, 0.38, 0.058), Vec3::new(0.042, 0.32, 0.035), [0.22, 0.96, 1.0]);
            add_box(&mut m, Vec3::new(0.0, 0.56, 0.02), Vec3::new(0.052, 0.10, 0.052), [0.18, 0.20, 0.25]);
        }
        WeaponKind::Shotgun => {
            // Heavy double-barrel scattergun with warm mahogany stock & brass band
            add_box(&mut m, Vec3::new(0.0, 0.02, -0.03), Vec3::new(0.085, 0.26, 0.12), [0.54, 0.32, 0.18]);
            add_box(&mut m, Vec3::new(0.0, 0.32, 0.01), Vec3::new(0.105, 0.42, 0.095), [0.26, 0.28, 0.32]);
            add_box(&mut m, Vec3::new(0.0, 0.28, 0.048), Vec3::new(0.115, 0.12, 0.045), [0.92, 0.68, 0.22]);
            add_box(&mut m, Vec3::new(0.0, 0.56, 0.015), Vec3::new(0.10, 0.10, 0.068), [1.0, 0.62, 0.18]);
        }
        WeaponKind::Laser => {
            // Twin-rail plasma lance with glowing magenta-cyan core
            add_box(&mut m, Vec3::new(0.0, 0.12, 0.0), Vec3::new(0.095, 0.34, 0.12), [0.22, 0.20, 0.30]);
            add_box(&mut m, Vec3::new(-0.042, 0.46, 0.02), Vec3::new(0.028, 0.52, 0.065), [0.46, 0.48, 0.58]);
            add_box(&mut m, Vec3::new(0.042, 0.46, 0.02), Vec3::new(0.028, 0.52, 0.065), [0.46, 0.48, 0.58]);
            add_box(&mut m, Vec3::new(0.0, 0.44, 0.03), Vec3::new(0.038, 0.48, 0.048), [1.0, 0.32, 0.88]);
        }
        WeaponKind::Wrench => {
            // Co-op magnetic energy wrench / spark wand
            add_beam(&mut m, Vec3::new(0.0, -0.10, 0.0), Vec3::new(0.0, 0.46, 0.0), 0.026, [0.46, 0.50, 0.58]);
            add_box(&mut m, Vec3::new(0.0, 0.48, 0.0), Vec3::new(0.055, 0.075, 0.18), [0.76, 0.80, 0.86]);
            add_box(&mut m, Vec3::new(0.0, 0.57, -0.065), Vec3::new(0.050, 0.12, 0.045), [0.95, 0.78, 0.28]);
            add_box(&mut m, Vec3::new(0.0, 0.57, 0.065), Vec3::new(0.050, 0.12, 0.045), [0.95, 0.78, 0.28]);
            add_ellipsoid(
                &mut m, 0.045, 0.045, 0.045, stk, seg, [0.45, 0.96, 1.0],
                Mat4::translation(Vec3::new(0.0, 0.56, 0.0)), |_| 1.0,
            );
        }
    }
    m
}

/// Sculpted bouncy 3D crystal slime monster (1 GPU draw, supports per-instance tint!).
pub fn build_slime_mesh(handheld: bool) -> MeshData {
    let seg = if handheld { 8usize } else { 14 };
    let stk = if handheld { 5usize } else { 9 };
    let mut m = MeshData::new();
    // Plump dome body with slight base flare
    add_ellipsoid(
        &mut m, 0.46, 0.36, 0.46, stk, seg, [0.92, 0.96, 0.98],
        Mat4::translation(Vec3::new(0.0, 0.30, 0.0)),
        |p| if p.y < 0.0 { 1.12 } else { 0.96 },
    );
    // Cute dark glossy eyes facing +Z
    for &sx in &[-0.14f32, 0.14] {
        add_ellipsoid(
            &mut m, 0.058, 0.072, 0.045, 4, 6, [0.08, 0.10, 0.14],
            Mat4::translation(Vec3::new(sx, 0.34, 0.39)), |_| 1.0,
        );
        add_ellipsoid(
            &mut m, 0.022, 0.024, 0.022, 3, 5, [1.0, 1.0, 1.0],
            Mat4::translation(Vec3::new(sx + 0.018, 0.365, 0.425)), |_| 1.0,
        );
    }
    m
}

/// Hovering armored tactical security drone for Top-Down Shooter / Sci-Fi arenas (1 GPU draw!).
pub fn build_drone_mesh(handheld: bool) -> MeshData {
    let seg = if handheld { 8usize } else { 14 };
    let stk = if handheld { 5usize } else { 8 };
    let mut m = MeshData::new();
    // Armored metallic sphere core
    add_ellipsoid(
        &mut m, 0.36, 0.32, 0.38, stk, seg, [0.26, 0.30, 0.38],
        Mat4::translation(Vec3::new(0.0, 0.95, 0.0)), |_| 1.0,
    );
    // Equatorial trim ring
    add_tapered_tube(
        &mut m, 0.88, 1.00, 0.41, 0.41, seg, 1,
        [0.44, 0.48, 0.56], [0.44, 0.48, 0.56], true, true, Mat4::IDENTITY,
    );
    // Glowing crimson cyclops scanner eye (+Z)
    add_ellipsoid(
        &mut m, 0.13, 0.095, 0.09, 4, 6, [1.0, 0.22, 0.18],
        Mat4::translation(Vec3::new(0.0, 0.96, 0.33)), |_| 1.0,
    );
    // Twin side thruster pods + underside hover ring
    for &sx in &[-0.44f32, 0.44] {
        add_box(&mut m, Vec3::new(sx, 0.95, -0.04), Vec3::new(0.14, 0.22, 0.34), [0.34, 0.38, 0.46]);
        add_box(&mut m, Vec3::new(sx, 0.95, 0.14), Vec3::new(0.06, 0.08, 0.08), [1.0, 0.48, 0.16]);
    }
    add_tapered_tube(
        &mut m, 0.54, 0.68, 0.14, 0.22, seg, 1,
        [0.24, 0.86, 1.0], [0.22, 0.26, 0.32], true, true, Mat4::IDENTITY,
    );
    m
}

/// Faceted glowing crystal/loot drop mesh (1 GPU draw, tinted by rarity color!).
pub fn build_loot_gem_mesh() -> MeshData {
    let mut m = MeshData::new();
    add_tapered_tube(
        &mut m, 0.0, 0.36, 0.02, 0.22, 6, 1,
        [0.90, 0.92, 1.0], [1.0, 1.0, 1.0], true, false, Mat4::IDENTITY,
    );
    add_tapered_tube(
        &mut m, 0.36, 0.72, 0.22, 0.02, 6, 1,
        [1.0, 1.0, 1.0], [0.95, 0.98, 1.0], false, true, Mat4::IDENTITY,
    );
    m
}

/// Vertical glowing Diablo/Torchlight loot beam cylinder (additive/emissive 1 draw!).
pub fn build_pillar_beam_mesh() -> MeshData {
    let mut m = MeshData::new();
    add_tapered_tube(
        &mut m, 0.0, 1.0, 0.16, 0.04, 8, 1,
        [1.0, 1.0, 1.0], [0.85, 0.92, 1.0], false, false, Mat4::IDENTITY,
    );
    m
}

/// Unit glowing sphere mesh for projectiles, fireballs, plasma bolts, and shockwaves (1 draw!).
pub fn build_projectile_orb_mesh(handheld: bool) -> MeshData {
    let mut m = MeshData::new();
    add_ellipsoid(
        &mut m, 1.0, 1.0, 1.0,
        if handheld { 4 } else { 6 },
        if handheld { 6 } else { 10 },
        [1.0, 1.0, 1.0],
        Mat4::IDENTITY,
        |_| 1.0,
    );
    m
}

/// Unit box beam extending along +Z from `0.0` to `1.0` for laser beams & co-op energy tethers!
pub fn build_unit_beam_mesh() -> MeshData {
    let mut m = MeshData::new();
    add_box(&mut m, Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 1.0, 1.0), [1.0, 1.0, 1.0]);
    m
}

/// Flat ground ring mesh (unit outer radius 1.0, inner radius 0.78) for AoE telegraphs & pressure plates.
pub fn build_unit_ring_mesh(segments: usize) -> MeshData {
    let seg = segments.max(12);
    let mut m = MeshData::new();
    let r_in = 0.76f32;
    let r_out = 1.0f32;
    for i in 0..seg {
        let a0 = (i as f32 / seg as f32) * 2.0 * PI;
        let a1 = ((i + 1) as f32 / seg as f32) * 2.0 * PI;
        let (s0, c0) = a0.sin_cos();
        let (s1, c1) = a1.sin_cos();
        let p00 = Vec3::new(c0 * r_in, 0.04, s0 * r_in);
        let p01 = Vec3::new(c0 * r_out, 0.04, s0 * r_out);
        let p11 = Vec3::new(c1 * r_out, 0.04, s1 * r_out);
        let p10 = Vec3::new(c1 * r_in, 0.04, s1 * r_in);
        // Upward-facing CCW winding (+Y normal)
        let base = m.vertices.len() as u32;
        for (p, uv) in [(p00, [0.0, 0.0]), (p10, [1.0, 0.0]), (p11, [1.0, 1.0]), (p01, [0.0, 1.0])] {
            m.vertices.push(gizbox_core::WorldVertex {
                pos: p.to_array(),
                normal: [0.0, 1.0, 0.0],
                uv,
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    m
}

/// Sculpted glazed ceramic sushi plate with rice bed + bright tinted topping (1 GPU draw!).
pub fn build_plate_mesh(handheld: bool) -> MeshData {
    let seg = if handheld { 10usize } else { 16 };
    let mut m = MeshData::new();
    // Glazed outer rim & base (picks up per-instance dish tint color cleanly!)
    add_tapered_tube(
        &mut m, 0.0, 0.06, 0.28, 0.36, seg, 1,
        [0.92, 0.92, 0.94], [1.0, 1.0, 1.0], true, true, Mat4::IDENTITY,
    );
    // Crisp white inner dish well
    add_tapered_tube(
        &mut m, 0.055, 0.075, 0.25, 0.25, seg, 1,
        [0.98, 0.97, 0.94], [0.98, 0.97, 0.94], false, true, Mat4::IDENTITY,
    );
    // Twin sushi rice pillows + sculpted nigiri topping!
    for &ox in &[-0.085f32, 0.085] {
        add_box(&mut m, Vec3::new(ox, 0.115, 0.0), Vec3::new(0.11, 0.075, 0.22), [0.99, 0.98, 0.94]);
        add_box(&mut m, Vec3::new(ox, 0.168, 0.0), Vec3::new(0.125, 0.048, 0.27), [1.0, 0.96, 0.92]);
        // Nori seaweed center belt
        add_box(&mut m, Vec3::new(ox, 0.155, 0.0), Vec3::new(0.132, 0.062, 0.055), [0.12, 0.18, 0.14]);
    }
    m
}

/// Flat glowing square tile (`1.0 × 0.04 × 1.0`) for Tactics SRPG move/attack/cursor highlighting!
pub fn build_unit_tile_mesh() -> MeshData {
    let mut m = MeshData::new();
    // Inner translucent-looking tile pad + slightly raised bright perimeter border
    add_box(&mut m, Vec3::new(0.0, 0.022, 0.0), Vec3::new(0.90, 0.032, 0.90), [1.0, 1.0, 1.0]);
    m
}

/// Sculpted fluffy miniature farm sheep (1 GPU draw!).
pub fn build_sheep_mesh(handheld: bool) -> MeshData {
    let seg = if handheld { 7usize } else { 11 };
    let stk = if handheld { 5usize } else { 7 };
    let mut m = MeshData::new();
    let wool = [0.97, 0.95, 0.89];
    let face = [0.24, 0.21, 0.20];
    // Plump cloud-like wool torso + puff clusters
    add_ellipsoid(&mut m, 0.34, 0.30, 0.44, stk, seg, wool, Mat4::translation(Vec3::new(0.0, 0.50, 0.0)), |_| 1.0);
    add_ellipsoid(&mut m, 0.24, 0.22, 0.26, stk, seg, [0.99, 0.98, 0.94], Mat4::translation(Vec3::new(0.0, 0.62, -0.06)), |_| 1.0);
    add_ellipsoid(&mut m, 0.14, 0.14, 0.15, 4, 6, wool, Mat4::translation(Vec3::new(0.0, 0.52, -0.42)), |_| 1.0);
    // Cute dark head, floppy ears & wool forelock (+Z forward)
    add_ellipsoid(&mut m, 0.16, 0.17, 0.20, stk, seg, face, Mat4::translation(Vec3::new(0.0, 0.62, 0.44)), |_| 1.0);
    add_ellipsoid(&mut m, 0.14, 0.10, 0.12, 4, 6, wool, Mat4::translation(Vec3::new(0.0, 0.76, 0.40)), |_| 1.0);
    for &sx in &[-0.17f32, 0.17] {
        add_ellipsoid(&mut m, 0.08, 0.05, 0.09, 4, 5, face, Mat4::translation(Vec3::new(sx, 0.63, 0.40)), |_| 1.0);
        add_ellipsoid(&mut m, 0.028, 0.032, 0.024, 3, 5, [1.0, 0.98, 0.94], Mat4::translation(Vec3::new(sx * 0.45, 0.66, 0.60)), |_| 1.0);
    }
    // 4 stubby dark hooves planted cleanly at y=0
    for &(lx, lz) in &[(-0.15, 0.22), (0.15, 0.22), (-0.15, -0.22), (0.15, -0.22)] {
        add_tapered_tube(&mut m, 0.0, 0.30, 0.052, 0.062, 6, 1, face, face, true, true, Mat4::translation(Vec3::new(lx, 0.0, lz)));
    }
    m
}

/// Sculpted graceful woodland deer with antlers & white tail (1 GPU draw!).
pub fn build_deer_mesh(handheld: bool) -> MeshData {
    let seg = if handheld { 7usize } else { 10 };
    let stk = if handheld { 5usize } else { 7 };
    let mut m = MeshData::new();
    let coat = [0.76, 0.50, 0.28];
    let belly = [0.95, 0.90, 0.80];
    let hoof = [0.22, 0.16, 0.13];
    // Slender tawny body + pale tail
    add_ellipsoid(&mut m, 0.24, 0.24, 0.46, stk, seg, coat, Mat4::translation(Vec3::new(0.0, 0.68, 0.0)), |_| 1.0);
    add_ellipsoid(&mut m, 0.10, 0.12, 0.10, 4, 6, belly, Mat4::translation(Vec3::new(0.0, 0.72, -0.46)), |_| 1.0);
    // Upright graceful neck + sculpted head
    add_tapered_tube(&mut m, 0.68, 1.08, 0.13, 0.10, seg, 1, coat, coat, false, true, Mat4::translation(Vec3::new(0.0, 0.0, 0.32)));
    add_ellipsoid(&mut m, 0.13, 0.14, 0.22, stk, seg, coat, Mat4::translation(Vec3::new(0.0, 1.12, 0.44)), |_| 1.0);
    add_ellipsoid(&mut m, 0.05, 0.04, 0.04, 3, 5, hoof, Mat4::translation(Vec3::new(0.0, 1.10, 0.64)), |_| 1.0);
    // Branching cream antlers & ears
    for &sx in &[-1.0f32, 1.0] {
        add_beam(&mut m, Vec3::new(sx * 0.07, 1.22, 0.38), Vec3::new(sx * 0.20, 1.54, 0.34), 0.022, [0.90, 0.84, 0.72]);
        add_beam(&mut m, Vec3::new(sx * 0.14, 1.38, 0.36), Vec3::new(sx * 0.24, 1.46, 0.46), 0.018, [0.90, 0.84, 0.72]);
        add_ellipsoid(&mut m, 0.09, 0.045, 0.05, 4, 5, coat, Mat4::translation(Vec3::new(sx * 0.14, 1.20, 0.36)), |_| 1.0);
    }
    // 4 slender legs planted at y=0
    for &(lx, lz) in &[(-0.13, 0.28), (0.13, 0.28), (-0.13, -0.28), (0.13, -0.28)] {
        add_tapered_tube(&mut m, 0.0, 0.56, 0.040, 0.058, 6, 1, hoof, coat, true, true, Mat4::translation(Vec3::new(lx, 0.0, lz)));
    }
    m
}

/// Sculpted chunky wild jungle boar with twin ivory tusks (1 GPU draw!).
pub fn build_boar_mesh(handheld: bool) -> MeshData {
    let seg = if handheld { 7usize } else { 10 };
    let stk = if handheld { 5usize } else { 7 };
    let mut m = MeshData::new();
    let fur = [0.36, 0.22, 0.15];
    let ridge = [0.22, 0.13, 0.10];
    let snout = [0.58, 0.40, 0.34];
    add_ellipsoid(&mut m, 0.34, 0.30, 0.46, stk, seg, fur, Mat4::translation(Vec3::new(0.0, 0.44, 0.0)), |_| 1.0);
    add_box(&mut m, Vec3::new(0.0, 0.72, 0.06), Vec3::new(0.11, 0.14, 0.56), ridge);
    // Snout & curved tusks (+Z)
    add_ellipsoid(&mut m, 0.20, 0.18, 0.22, stk, seg, fur, Mat4::translation(Vec3::new(0.0, 0.44, 0.42)), |_| 1.0);
    add_ellipsoid(&mut m, 0.12, 0.10, 0.10, 4, 6, snout, Mat4::translation(Vec3::new(0.0, 0.40, 0.60)), |_| 1.0);
    for &sx in &[-1.0f32, 1.0] {
        add_beam(&mut m, Vec3::new(sx * 0.11, 0.36, 0.54), Vec3::new(sx * 0.18, 0.52, 0.64), 0.028, [0.96, 0.94, 0.84]);
        add_ellipsoid(&mut m, 0.032, 0.032, 0.032, 3, 5, [1.0, 0.42, 0.18], Mat4::translation(Vec3::new(sx * 0.11, 0.52, 0.56)), |_| 1.0);
    }
    for &(lx, lz) in &[(-0.17, 0.22), (0.17, 0.22), (-0.17, -0.22), (0.17, -0.22)] {
        add_tapered_tube(&mut m, 0.0, 0.26, 0.055, 0.070, 6, 1, ridge, fur, true, true, Mat4::translation(Vec3::new(lx, 0.0, lz)));
    }
    m
}

/// Sculpted sleek forest wolf with pointed ears, bushy tail & amber eyes (1 GPU draw!).
pub fn build_wolf_mesh(handheld: bool) -> MeshData {
    let seg = if handheld { 7usize } else { 10 };
    let stk = if handheld { 5usize } else { 7 };
    let mut m = MeshData::new();
    let fur = [0.40, 0.43, 0.49];
    let chest = [0.76, 0.78, 0.82];
    let dark = [0.22, 0.24, 0.28];
    // Torso + fluffy pale ruff + bushy tail
    add_ellipsoid(&mut m, 0.24, 0.23, 0.48, stk, seg, fur, Mat4::translation(Vec3::new(0.0, 0.56, 0.0)), |_| 1.0);
    add_ellipsoid(&mut m, 0.22, 0.22, 0.22, stk, seg, chest, Mat4::translation(Vec3::new(0.0, 0.62, 0.34)), |_| 1.0);
    add_beam(&mut m, Vec3::new(0.0, 0.58, -0.42), Vec3::new(0.0, 0.44, -0.84), 0.085, fur);
    // Snout, pointed ears & glowing amber eyes (+Z)
    add_ellipsoid(&mut m, 0.17, 0.16, 0.22, stk, seg, fur, Mat4::translation(Vec3::new(0.0, 0.74, 0.48)), |_| 1.0);
    add_ellipsoid(&mut m, 0.09, 0.08, 0.16, 4, 6, chest, Mat4::translation(Vec3::new(0.0, 0.70, 0.66)), |_| 1.0);
    for &sx in &[-1.0f32, 1.0] {
        add_tapered_tube(&mut m, 0.84, 1.04, 0.055, 0.012, 5, 1, fur, dark, false, true, Mat4::translation(Vec3::new(sx * 0.10, 0.0, 0.46)));
        add_ellipsoid(&mut m, 0.032, 0.032, 0.032, 3, 5, [1.0, 0.76, 0.18], Mat4::translation(Vec3::new(sx * 0.09, 0.79, 0.62)), |_| 1.0);
    }
    for &(lx, lz) in &[(-0.14, 0.28), (0.14, 0.28), (-0.14, -0.28), (0.14, -0.28)] {
        add_tapered_tube(&mut m, 0.0, 0.44, 0.045, 0.062, 6, 1, dark, fur, true, true, Mat4::translation(Vec3::new(lx, 0.0, lz)));
    }
    m
}

/// Shared GPU bank holding all built-in Gizlet characters, creatures, weapons, and VFX primitives.
pub struct CastRegistry {
    pub humanoids: HashMap<String, HumanoidRig>,
    pub weapons: HashMap<WeaponKind, GpuMesh>,
    pub slime_mesh: GpuMesh,
    pub drone_mesh: GpuMesh,
    pub plate_mesh: GpuMesh,
    pub sheep_mesh: GpuMesh,
    pub deer_mesh: GpuMesh,
    pub boar_mesh: GpuMesh,
    pub wolf_mesh: GpuMesh,
    pub loot_gem_mesh: GpuMesh,
    pub loot_beam_mesh: GpuMesh,
    pub orb_mesh: GpuMesh,
    pub beam_mesh: GpuMesh,
    pub ring_mesh: GpuMesh,
    pub tile_mesh: GpuMesh,
    pub contact_mesh: GpuMesh,
    // CPU primitive templates for P1 dynamic FX batching (1 draw call per color bucket!)
    pub tile_cpu: MeshData,
    pub ring_cpu: MeshData,
    pub beam_cpu: MeshData,
    pub loot_beam_cpu: MeshData,
    pub orb_cpu: MeshData,
}

impl CastRegistry {
    pub fn load(gpu: &mut GfxDevice, renderer: &GizboxRenderer, handheld: bool) -> Result<Self, String> {
        let mut humanoids = HashMap::new();
        let roster: &[(&str, HumanoidStyle)] = &[
            ("ranger", HumanoidStyle::explorer()),
            ("merchant", HumanoidStyle::merchant()),
            ("spark_red", HumanoidStyle::spark_red()),
            ("spark_cyan", HumanoidStyle::spark_cyan()),
            ("knight", HumanoidStyle::knight()),
            ("mage", HumanoidStyle::mage()),
            ("gunner", HumanoidStyle::gunner()),
            ("skeleton", HumanoidStyle::skeleton()),
            ("boss_golem", HumanoidStyle::boss_golem()),
            ("chef", HumanoidStyle::chef()),
            ("rogue", HumanoidStyle::rogue()),
        ];
        for &(id, style) in roster {
            let rig = HumanoidRig::create_lod(gpu, renderer, style, id, handheld)?;
            humanoids.insert(id.to_string(), rig);
        }

        let mut weapons = HashMap::new();
        for kind in [
            WeaponKind::Axe,
            WeaponKind::Staff,
            WeaponKind::Sword,
            WeaponKind::Greatsword,
            WeaponKind::Blaster,
            WeaponKind::Shotgun,
            WeaponKind::Laser,
            WeaponKind::Wrench,
        ] {
            let mesh = build_weapon_mesh(kind, handheld);
            let gm = renderer.upload_mesh(gpu, &mesh, &format!("weapon_{kind:?}"))?;
            weapons.insert(kind, gm);
        }

        let slime_mesh = renderer.upload_mesh(gpu, &build_slime_mesh(handheld), "cast_slime")?;
        let drone_mesh = renderer.upload_mesh(gpu, &build_drone_mesh(handheld), "cast_drone")?;
        let plate_mesh = renderer.upload_mesh(gpu, &build_plate_mesh(handheld), "cast_plate")?;
        let sheep_mesh = renderer.upload_mesh(gpu, &build_sheep_mesh(handheld), "cast_sheep")?;
        let deer_mesh = renderer.upload_mesh(gpu, &build_deer_mesh(handheld), "cast_deer")?;
        let boar_mesh = renderer.upload_mesh(gpu, &build_boar_mesh(handheld), "cast_boar")?;
        let wolf_mesh = renderer.upload_mesh(gpu, &build_wolf_mesh(handheld), "cast_wolf")?;
        let loot_gem_mesh = renderer.upload_mesh(gpu, &build_loot_gem_mesh(), "cast_loot_gem")?;
        let loot_beam_cpu = build_pillar_beam_mesh();
        let orb_cpu = build_projectile_orb_mesh(handheld);
        let beam_cpu = build_unit_beam_mesh();
        let ring_cpu = build_unit_ring_mesh(if handheld { 16 } else { 24 });
        let tile_cpu = build_unit_tile_mesh();
        let loot_beam_mesh = renderer.upload_mesh(gpu, &loot_beam_cpu, "cast_loot_beam")?;
        let orb_mesh = renderer.upload_mesh(gpu, &orb_cpu, "cast_orb")?;
        let beam_mesh = renderer.upload_mesh(gpu, &beam_cpu, "cast_beam")?;
        let ring_mesh = renderer.upload_mesh(gpu, &ring_cpu, "cast_ring")?;
        let tile_mesh = renderer.upload_mesh(gpu, &tile_cpu, "cast_tile")?;
        let contact_mesh = renderer.upload_mesh(gpu, &build_contact_disc(1.0), "cast_contact")?;

        Ok(Self {
            humanoids,
            weapons,
            slime_mesh,
            drone_mesh,
            plate_mesh,
            sheep_mesh,
            deer_mesh,
            boar_mesh,
            wolf_mesh,
            loot_gem_mesh,
            loot_beam_mesh,
            orb_mesh,
            beam_mesh,
            ring_mesh,
            tile_mesh,
            contact_mesh,
            tile_cpu,
            ring_cpu,
            beam_cpu,
            loot_beam_cpu,
            orb_cpu,
        })
    }

    pub fn weapon_mesh(&self, kind: WeaponKind) -> Option<GpuMesh> {
        self.weapons.get(&kind).copied()
    }
}
