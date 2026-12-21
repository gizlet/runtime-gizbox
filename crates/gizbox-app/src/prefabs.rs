//! Prefab mesh/glTF library, terrain preset builders (`island_cove`, `interior`, `flat_meadow`),
//! and localized `16m × 16m` chunk GPU batching for `gizbox-app`.

use gizbox::core::{
    fbm2, hash2, smoothstep, GbxPackage, Heightfield, Mat4, MeshData, TerrainVertex, Vec3,
    WaterVertex,
};
use gizbox::gfx::{GfxDevice, TextureId};
use gizbox::gltf_loader::{load_gltf_model, load_gltf_variants, GltfLoadOptions, GltfModel};
use gizbox::meshes;
use gizbox::render::{DrawItem, GizboxRenderer, GpuMesh, MaterialKind, QualityProfile};
use gizbox::world::{ChunkCoord, ChunkedWorld, WorldSpec};
use gizbox::StaticBatcher;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn lagoon_factor(x: f32, z: f32) -> f32 {
    let dx = (x - 9.2) / 5.4;
    let dz = (z + 9.8) / 3.9;
    let d = (dx * dx + dz * dz).sqrt();
    let wobble = (fbm2(x * 0.25 + 3.1, z * 0.25 - 1.7, 3) - 0.5) * 0.30;
    1.0 - smoothstep(0.60, 1.12, d + wobble)
}

pub fn shore_x(z: f32) -> f32 {
    -3.8 + 1.9 * (z * 0.11 + 0.4).sin() + 0.012 * z * z
}

fn dist_to_seg(px: f32, pz: f32, ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let vx = bx - ax;
    let vz = bz - az;
    let wx = px - ax;
    let wz = pz - az;
    let c1 = vx * wx + vz * wz;
    let c2 = (vx * vx + vz * vz).max(1e-5);
    let t = (c1 / c2).clamp(0.0, 1.0);
    let dx = px - (ax + vx * t);
    let dz = pz - (az + vz * t);
    (dx * dx + dz * dz).sqrt()
}

/// Extracted temporary asset directory when running from a packed `.gbx` archive.
pub struct PackageAssetDir {
    pub root: PathBuf,
    cleanup_dir: Option<PathBuf>,
}

impl PackageAssetDir {
    pub fn prepare(pkg: &GbxPackage) -> Result<Self, String> {
        if let Some(dir) = pkg.root_dir() {
            return Ok(Self {
                root: dir.to_path_buf(),
                cleanup_dir: None,
            });
        }
        // Extract assets/ into a per-process temp folder so gltf/cooked `.gxm` loaders work seamlessly.
        let pid = std::process::id();
        let base_tmp = std::env::temp_dir();
        // Best-effort cleanup of stale extracted dirs left by prior SIGKILL/rebooted runs on Linux.
        #[cfg(target_os = "linux")]
        if let Ok(entries) = fs::read_dir(&base_tmp) {
            for ent in entries.flatten() {
                let name = ent.file_name();
                if let Some(s) = name.to_str() {
                    if let Some(old_pid_str) = s.strip_prefix("gizbox_gbx_assets_") {
                        if let Ok(old_pid) = old_pid_str.parse::<u32>() {
                            if old_pid != pid && !Path::new(&format!("/proc/{old_pid}")).exists() {
                                let _ = fs::remove_dir_all(ent.path());
                            }
                        }
                    }
                }
            }
        }
        let tmp = base_tmp.join(format!("gizbox_gbx_assets_{pid}"));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| format!("create temp asset dir: {e}"))?;
        for rel in pkg.list_files() {
            if !rel.starts_with("assets/") {
                continue;
            }
            let dest = tmp.join(&rel);
            if let Some(parent) = dest.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let bytes = pkg.read_bytes(&rel)?;
            fs::write(&dest, bytes).map_err(|e| format!("extract {rel}: {e}"))?;
        }
        Ok(Self {
            root: tmp.clone(),
            cleanup_dir: Some(tmp),
        })
    }
}

impl Drop for PackageAssetDir {
    fn drop(&mut self) {
        if let Some(ref d) = self.cleanup_dir {
            let _ = fs::remove_dir_all(d);
        }
    }
}

/// Shared prefab meshes & glTF models loaded once at startup and reused across all chunks & scenes.
pub struct PrefabLibrary {
    pub handheld: bool,
    pub broadleaf_models: Vec<GltfModel>,
    pub boulder_models: Vec<GltfModel>,
    pub ferns: Vec<GltfModel>,
    pub grasses: Vec<GltfModel>,
    pub shrubs: Vec<GltfModel>,
    pub calatheas: Vec<GltfModel>,
    pub m_chest: Option<GltfModel>,
    pub m_pot: Option<GltfModel>,
    pub m_basket2: Option<GltfModel>,
    pub m_crate: Option<GltfModel>,
    pub m_stump: Option<GltfModel>,

    pub fallback_boulder_m: MeshData,
    pub palm_variants_cpu: Vec<(MeshData, MeshData)>,
    pub log_pile_m: MeshData,
    pub tent_poles_m: MeshData,
    pub tent_planks_m: MeshData,
    pub tent_canvas_m: MeshData,
    pub hut_planks_m: MeshData,
    pub hut_bark_m: MeshData,
    pub hut_thatch_m: MeshData,
    pub jetty_planks_m: MeshData,
    pub jetty_pilings_m: MeshData,
    pub oak_barrel_m: MeshData,
    pub oak_hoops_m: MeshData,
    pub fence_m: MeshData,
    pub cf_stones_m: MeshData,
    pub cf_logs_m: MeshData,
    pub cf_embers_m: MeshData,
    pub crate_lite_m: MeshData,
    pub chest_wood_m: MeshData,
    pub chest_brass_m: MeshData,
    pub stump_lite_m: MeshData,
    pub basket_lite_m: MeshData,
    pub lantern_frame_m: MeshData,
    pub lantern_core_m: MeshData,
    pub notice_board_m: MeshData,
    pub cabin_table_m: MeshData,
    pub cabin_rug_m: MeshData,
    pub cabin_wall_m: MeshData,
    // Multi-genre architectural & interactive prefabs (Dungeon ARPG / Twin-Stick Shooter / Co-op Puzzle)
    pub stone_wall_m: MeshData,
    pub stone_pillar_m: MeshData,
    pub torch_stand_m: MeshData,
    pub torch_flame_m: MeshData,
    pub neon_wall_m: MeshData,
    pub neon_wall_glow_m: MeshData,
    pub neon_crate_m: MeshData,
    pub energy_barrier_m: MeshData,
    pub pressure_plate_m: MeshData,
    pub bridge_tile_m: MeshData,
    pub energy_crystal_m: MeshData,
    pub portal_frame_m: MeshData,
    pub portal_core_m: MeshData,
    pub temple_wall_m: MeshData,
    // Tactics SRPG & Conveyor-Belt Sushi Hall prefabs
    pub conveyor_seg_m: MeshData,
    pub conveyor_belt_m: MeshData,
    pub sushi_stool_m: MeshData,
    pub paper_lantern_m: MeshData,
    pub paper_lantern_glow_m: MeshData,
    pub tatami_mat_m: MeshData,
    pub tactics_cover_m: MeshData,
    pub custom_models: HashMap<String, GltfModel>,
    pub boat_mesh: GpuMesh,
    pub hen_mesh: GpuMesh,
    pub billboard_mesh: GpuMesh,
    pub wisp_tex: TextureId,
    pub charm_mesh: GpuMesh,
}

fn load_pbr_set(
    renderer: &mut GizboxRenderer,
    gpu: &mut GfxDevice,
    tex_dir: &Path,
    kind: MaterialKind,
    stem: &str,
    max_dim: u32,
) {
    let diff = tex_dir.join(format!("{stem}_diff.jpg"));
    let nor = tex_dir.join(format!("{stem}_nor.jpg"));
    let rough = tex_dir.join(format!("{stem}_rough.jpg"));
    if diff.exists() {
        let _ = renderer.load_pbr_from_files(gpu, kind, &diff, Some(&nor), Some(&rough), max_dim);
    }
}

fn try_load_gltf(
    gpu: &mut GfxDevice,
    renderer: &GizboxRenderer,
    assets_dir: &Path,
    rel: &str,
    opts: GltfLoadOptions,
) -> Option<GltfModel> {
    let p = assets_dir.join("models").join(rel);
    if !p.exists() {
        return None;
    }
    load_gltf_model(gpu, renderer, &p, opts).ok()
}

fn try_load_variants(
    gpu: &mut GfxDevice,
    renderer: &GizboxRenderer,
    assets_dir: &Path,
    rel: &str,
    opts: GltfLoadOptions,
) -> Vec<GltfModel> {
    let p = assets_dir.join("models").join(rel);
    if !p.exists() {
        return Vec::new();
    }
    load_gltf_variants(gpu, renderer, &p, opts).unwrap_or_default()
}

impl PrefabLibrary {
    pub fn load(
        gpu: &mut GfxDevice,
        renderer: &mut GizboxRenderer,
        assets_dir: &Path,
        quality: QualityProfile,
    ) -> Result<Self, String> {
        let handheld = quality == QualityProfile::Handheld;
        let pbr_dim = quality.tex_max_dim();

        let tex_dir = assets_dir.join("textures");
        load_pbr_set(renderer, gpu, &tex_dir, MaterialKind::Sand, "coast_sand_01", pbr_dim);
        load_pbr_set(renderer, gpu, &tex_dir, MaterialKind::Grass, "grass_ground", pbr_dim);
        load_pbr_set(renderer, gpu, &tex_dir, MaterialKind::Rock, "aerial_rocks_01", pbr_dim);
        load_pbr_set(renderer, gpu, &tex_dir, MaterialKind::Thatch, "thatch_roof_angled", pbr_dim);
        load_pbr_set(renderer, gpu, &tex_dir, MaterialKind::Planks, "oak_wood_planks", pbr_dim);
        load_pbr_set(renderer, gpu, &tex_dir, MaterialKind::Wood, "bark_brown_01", pbr_dim);

        let tree_opts = if handheld {
            GltfLoadOptions {
                max_tex_dim: 384,
                wind_sway_from_y: Some(1.4),
                bake_scale: 1.0,
                center_xz: true,
                max_part_tris: 145,
                target_leaves: 135,
                leaf_scale: 4.30,
            }
        } else {
            GltfLoadOptions {
                max_tex_dim: 512,
                wind_sway_from_y: Some(1.4),
                bake_scale: 1.0,
                center_xz: true,
                max_part_tris: 900,
                target_leaves: 1450,
                leaf_scale: 2.55,
            }
        };
        let tree_rels: &[&str] = if handheld {
            &[
                "island_tree_01/island_tree_01_1k.gltf",
                "island_tree_02/island_tree_02_1k.gltf",
            ]
        } else {
            &[
                "island_tree_01/island_tree_01_1k.gltf",
                "island_tree_02/island_tree_02_1k.gltf",
                "island_tree_03/island_tree_03_1k.gltf",
            ]
        };
        let mut broadleaf_models = Vec::new();
        for rel in tree_rels {
            if let Some(m) = try_load_gltf(gpu, renderer, assets_dir, rel, tree_opts) {
                broadleaf_models.push(m);
            }
        }

        let rock_opts = GltfLoadOptions {
            max_tex_dim: 384,
            wind_sway_from_y: None,
            bake_scale: 1.0,
            center_xz: true,
            max_part_tris: if handheld { 95 } else { 720 },
            ..Default::default()
        };
        let rock_rels: &[&str] = if handheld {
            &["namaqualand_boulder_03/namaqualand_boulder_03_1k.gltf"]
        } else {
            &[
                "boulder_01/boulder_01_1k.gltf",
                "namaqualand_boulder_02/namaqualand_boulder_02_1k.gltf",
                "namaqualand_boulder_03/namaqualand_boulder_03_1k.gltf",
            ]
        };
        let mut boulder_models = Vec::new();
        for rel in rock_rels {
            if let Some(m) = try_load_gltf(gpu, renderer, assets_dir, rel, rock_opts) {
                boulder_models.push(m);
            }
        }

        let foliage_opts = GltfLoadOptions {
            max_tex_dim: 256,
            wind_sway_from_y: Some(0.06),
            bake_scale: 1.0,
            center_xz: true,
            max_part_tris: if handheld { 55 } else { 650 },
            ..Default::default()
        };
        let ferns = try_load_variants(gpu, renderer, assets_dir, "fern_02/fern_02_1k.gltf", foliage_opts);
        let grasses = try_load_variants(gpu, renderer, assets_dir, "grass_medium_01/grass_medium_01_1k.gltf", foliage_opts);
        let shrubs = try_load_variants(gpu, renderer, assets_dir, "shrub_02/shrub_02_1k.gltf", foliage_opts);
        let calatheas = try_load_variants(gpu, renderer, assets_dir, "calathea_orbifolia_01/calathea_orbifolia_01_1k.gltf", foliage_opts);

        let prop_opts = GltfLoadOptions {
            max_tex_dim: if handheld { 192 } else { 256 },
            wind_sway_from_y: None,
            bake_scale: 1.0,
            center_xz: true,
            max_part_tris: if handheld { 85 } else { 1100 },
            ..Default::default()
        };
        let m_chest = if handheld { None } else { try_load_gltf(gpu, renderer, assets_dir, "treasure_chest/treasure_chest_1k.gltf", prop_opts) };
        let m_pot = try_load_gltf(gpu, renderer, assets_dir, "ceramic_pot/ceramic_pot_1k.gltf", prop_opts);
        let m_basket2 = if handheld { None } else { try_load_gltf(gpu, renderer, assets_dir, "wicker_basket_02/wicker_basket_02_1k.gltf", prop_opts) };
        let m_crate = if handheld { None } else { try_load_gltf(gpu, renderer, assets_dir, "wooden_crate_01/wooden_crate_01_1k.gltf", prop_opts) };
        let m_stump = if handheld { None } else { try_load_gltf(gpu, renderer, assets_dir, "tree_stump_01/tree_stump_01_1k.gltf", prop_opts) };

        let fallback_boulder_m = meshes::build_boulder_lod(11, 0.85, 0.62, 0.78, [1.0, 0.92, 0.78], handheld);
        let mut palm_variants_cpu = Vec::new();
        for (i, &(h, lx, lz)) in [
            (5.6f32, -0.85f32, 0.35f32),
            (6.3, -1.10, -0.42),
            (5.1, 0.68, 0.72),
            (5.9, -0.52, 0.90),
            (4.8, 0.85, -0.50),
        ]
        .iter()
        .enumerate()
        {
            palm_variants_cpu.push(meshes::build_palm_tree_lod(100 + i as i32 * 19, h, lx, lz, handheld));
        }

        let log_pile_m = meshes::build_firewood_pile_lod(handheld);
        let (tent_poles_m, tent_planks_m, tent_canvas_m) = meshes::build_tent_lod(handheld);
        let (hut_planks_m, hut_bark_m, hut_thatch_m) = meshes::build_hut_lod(handheld);
        let (jetty_planks_m, jetty_pilings_m) = meshes::build_wooden_jetty();
        let (oak_barrel_m, oak_hoops_m) = meshes::build_wooden_barrel_lod(handheld);
        let fence_m = meshes::build_fence_segment_lod(2.55, handheld);
        let (cf_stones_m, cf_logs_m, cf_embers_m) = meshes::build_campfire_lod(handheld);
        let crate_lite_m = meshes::build_crate_lite();
        let (chest_wood_m, chest_brass_m) = meshes::build_chest_lite();
        let stump_lite_m = meshes::build_stump_lite();
        let basket_lite_m = meshes::build_basket_lite(0.24, 0.36, [0.96, 0.84, 0.60]);
        let lantern_frame_m = meshes::build_lantern_frame_lite();

        let mut lantern_core_m = MeshData::new();
        meshes::add_ellipsoid(
            &mut lantern_core_m,
            0.065,
            0.095,
            0.065,
            if handheld { 4 } else { 6 },
            if handheld { 6 } else { 8 },
            [1.0, 0.78, 0.34],
            Mat4::IDENTITY,
            |_| 1.0,
        );

        let mut notice_board_m = MeshData::new();
        meshes::add_box(&mut notice_board_m, Vec3::new(-0.48, 0.65, 0.0), Vec3::new(0.12, 1.30, 0.12), [0.58, 0.42, 0.28]);
        meshes::add_box(&mut notice_board_m, Vec3::new(0.48, 0.65, 0.0), Vec3::new(0.12, 1.30, 0.12), [0.58, 0.42, 0.28]);
        meshes::add_box(&mut notice_board_m, Vec3::new(0.0, 1.02, 0.0), Vec3::new(1.12, 0.68, 0.10), [0.82, 0.70, 0.48]);

        let mut cabin_table_m = MeshData::new();
        meshes::add_box(&mut cabin_table_m, Vec3::new(0.0, 0.72, 0.0), Vec3::new(1.80, 0.12, 1.10), [0.76, 0.56, 0.36]);
        for &(lx, lz) in &[(-0.78, -0.42), (0.78, -0.42), (-0.78, 0.42), (0.78, 0.42)] {
            meshes::add_box(&mut cabin_table_m, Vec3::new(lx, 0.36, lz), Vec3::new(0.12, 0.72, 0.12), [0.54, 0.38, 0.24]);
        }

        let mut cabin_rug_m = MeshData::new();
        meshes::add_box(&mut cabin_rug_m, Vec3::new(0.0, 0.02, 0.0), Vec3::new(3.30, 0.04, 2.30), [0.76, 0.28, 0.20]);
        meshes::add_box(&mut cabin_rug_m, Vec3::new(0.0, 0.032, 0.0), Vec3::new(2.60, 0.036, 1.70), [0.92, 0.78, 0.46]);

        let mut cabin_wall_m = MeshData::new();
        // Rich oak plank interior floor + timber perimeter walls
        meshes::add_box(&mut cabin_wall_m, Vec3::new(0.0, -0.02, 0.0), Vec3::new(8.2, 0.06, 7.4), [0.62, 0.45, 0.30]);
        meshes::add_box(&mut cabin_wall_m, Vec3::new(0.0, 1.4, -3.6), Vec3::new(8.4, 2.8, 0.44), [0.68, 0.50, 0.34]);
        meshes::add_box(&mut cabin_wall_m, Vec3::new(-4.1, 1.4, 0.0), Vec3::new(0.44, 2.8, 7.6), [0.64, 0.47, 0.31]);
        meshes::add_box(&mut cabin_wall_m, Vec3::new(4.1, 1.4, 0.0), Vec3::new(0.44, 2.8, 7.6), [0.64, 0.47, 0.31]);

        // Dungeon & Castle stone architecture
        let mut stone_wall_m = MeshData::new();
        meshes::add_box(&mut stone_wall_m, Vec3::new(0.0, 1.15, 0.0), Vec3::new(3.8, 2.30, 0.88), [0.40, 0.39, 0.44]);
        meshes::add_box(&mut stone_wall_m, Vec3::new(0.0, 2.38, 0.0), Vec3::new(3.92, 0.24, 0.98), [0.50, 0.48, 0.52]);
        meshes::add_box(&mut stone_wall_m, Vec3::new(0.0, 0.16, 0.0), Vec3::new(3.92, 0.32, 0.98), [0.32, 0.31, 0.36]);

        let mut stone_pillar_m = MeshData::new();
        meshes::add_box(&mut stone_pillar_m, Vec3::new(0.0, 0.22, 0.0), Vec3::new(1.18, 0.44, 1.18), [0.46, 0.44, 0.48]);
        meshes::add_tapered_tube(
            &mut stone_pillar_m, 0.42, 2.75, 0.44, 0.38, if handheld { 6 } else { 10 }, 1,
            [0.42, 0.41, 0.46], [0.52, 0.50, 0.54], false, false, Mat4::IDENTITY,
        );
        meshes::add_box(&mut stone_pillar_m, Vec3::new(0.0, 2.88, 0.0), Vec3::new(1.16, 0.30, 1.16), [0.54, 0.52, 0.56]);

        let mut torch_stand_m = MeshData::new();
        meshes::add_box(&mut torch_stand_m, Vec3::new(0.0, 0.14, 0.0), Vec3::new(0.68, 0.28, 0.68), [0.34, 0.32, 0.36]);
        meshes::add_tapered_tube(
            &mut torch_stand_m, 0.26, 1.25, 0.16, 0.28, 6, 1,
            [0.24, 0.22, 0.24], [0.36, 0.30, 0.26], true, true, Mat4::IDENTITY,
        );
        let mut torch_flame_m = MeshData::new();
        meshes::add_ellipsoid(
            &mut torch_flame_m, 0.22, 0.34, 0.22, 4, 6, [1.0, 0.72, 0.24],
            Mat4::translation(Vec3::new(0.0, 1.52, 0.0)), |_| 1.0,
        );

        // Sci-Fi / Neon Shooter tactical cover
        let mut neon_wall_m = MeshData::new();
        meshes::add_box(&mut neon_wall_m, Vec3::new(0.0, 0.78, 0.0), Vec3::new(3.2, 1.56, 0.72), [0.22, 0.26, 0.34]);
        meshes::add_box(&mut neon_wall_m, Vec3::new(0.0, 1.60, 0.0), Vec3::new(3.28, 0.14, 0.80), [0.30, 0.35, 0.44]);
        let mut neon_wall_glow_m = MeshData::new();
        meshes::add_box(&mut neon_wall_glow_m, Vec3::new(0.0, 1.26, 0.0), Vec3::new(3.05, 0.11, 0.78), [0.20, 0.95, 1.0]);

        let mut neon_crate_m = MeshData::new();
        meshes::add_box(&mut neon_crate_m, Vec3::new(0.0, 0.56, 0.0), Vec3::new(1.24, 1.12, 1.24), [0.26, 0.30, 0.38]);
        meshes::add_box(&mut neon_crate_m, Vec3::new(0.0, 1.14, 0.0), Vec3::new(1.10, 0.08, 1.10), [0.98, 0.66, 0.18]);

        let mut energy_barrier_m = MeshData::new();
        meshes::add_box(&mut energy_barrier_m, Vec3::new(-1.3, 0.9, 0.0), Vec3::new(0.24, 1.8, 0.24), [0.35, 0.38, 0.46]);
        meshes::add_box(&mut energy_barrier_m, Vec3::new(1.3, 0.9, 0.0), Vec3::new(0.24, 1.8, 0.24), [0.35, 0.38, 0.46]);
        meshes::add_box(&mut energy_barrier_m, Vec3::new(0.0, 0.65, 0.0), Vec3::new(2.4, 0.16, 0.10), [1.0, 0.28, 0.24]);
        meshes::add_box(&mut energy_barrier_m, Vec3::new(0.0, 1.25, 0.0), Vec3::new(2.4, 0.16, 0.10), [1.0, 0.28, 0.24]);

        // Co-op Sky-Temple puzzle prefabs
        let mut pressure_plate_m = MeshData::new();
        meshes::add_box(&mut pressure_plate_m, Vec3::new(0.0, 0.06, 0.0), Vec3::new(1.75, 0.12, 1.75), [0.46, 0.48, 0.54]);
        meshes::add_box(&mut pressure_plate_m, Vec3::new(0.0, 0.13, 0.0), Vec3::new(1.26, 0.08, 1.26), [1.0, 0.88, 0.42]);

        let mut bridge_tile_m = MeshData::new();
        meshes::add_box(&mut bridge_tile_m, Vec3::new(0.0, -0.06, 0.0), Vec3::new(3.2, 0.18, 2.5), [0.22, 0.86, 0.96]);
        meshes::add_box(&mut bridge_tile_m, Vec3::new(0.0, 0.04, -1.16), Vec3::new(3.2, 0.10, 0.14), [0.96, 0.88, 0.46]);
        meshes::add_box(&mut bridge_tile_m, Vec3::new(0.0, 0.04, 1.16), Vec3::new(3.2, 0.10, 0.14), [0.96, 0.88, 0.46]);

        let mut energy_crystal_m = MeshData::new();
        meshes::add_box(&mut energy_crystal_m, Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.92, 0.44, 0.92), [0.44, 0.46, 0.52]);
        meshes::add_tapered_tube(&mut energy_crystal_m, 0.48, 1.25, 0.08, 0.34, 6, 1, [0.95, 0.98, 1.0], [1.0, 1.0, 1.0], true, false, Mat4::IDENTITY);
        meshes::add_tapered_tube(&mut energy_crystal_m, 1.25, 1.95, 0.34, 0.04, 6, 1, [1.0, 1.0, 1.0], [0.90, 0.96, 1.0], false, true, Mat4::IDENTITY);

        let mut portal_frame_m = MeshData::new();
        meshes::add_box(&mut portal_frame_m, Vec3::new(-1.35, 1.4, 0.0), Vec3::new(0.46, 2.8, 0.56), [0.56, 0.52, 0.46]);
        meshes::add_box(&mut portal_frame_m, Vec3::new(1.35, 1.4, 0.0), Vec3::new(0.46, 2.8, 0.56), [0.56, 0.52, 0.46]);
        meshes::add_box(&mut portal_frame_m, Vec3::new(0.0, 2.85, 0.0), Vec3::new(3.35, 0.50, 0.66), [0.64, 0.58, 0.48]);
        let mut portal_core_m = MeshData::new();
        meshes::add_box(&mut portal_core_m, Vec3::new(0.0, 1.35, 0.0), Vec3::new(2.15, 2.45, 0.14), [0.34, 0.94, 0.88]);

        let mut temple_wall_m = MeshData::new();
        meshes::add_box(&mut temple_wall_m, Vec3::new(0.0, 0.65, 0.0), Vec3::new(3.4, 1.30, 0.68), [0.80, 0.74, 0.60]);
        meshes::add_box(&mut temple_wall_m, Vec3::new(0.0, 1.36, 0.0), Vec3::new(3.52, 0.18, 0.78), [0.90, 0.84, 0.68]);

        // Conveyor-belt sushi counter segment (warm hinoki timber skirt + steel rail + conveyor top)
        let mut conveyor_seg_m = MeshData::new();
        meshes::add_box(&mut conveyor_seg_m, Vec3::new(0.0, 0.42, 0.0), Vec3::new(2.22, 0.84, 1.18), [0.68, 0.48, 0.30]);
        meshes::add_box(&mut conveyor_seg_m, Vec3::new(0.0, 0.87, 0.0), Vec3::new(2.26, 0.08, 1.28), [0.82, 0.64, 0.42]);
        // Dark timber trim rails along counter base
        meshes::add_box(&mut conveyor_seg_m, Vec3::new(0.0, 0.08, 0.0), Vec3::new(2.26, 0.16, 1.22), [0.34, 0.22, 0.14]);
        let mut conveyor_belt_m = MeshData::new();
        meshes::add_box(&mut conveyor_belt_m, Vec3::new(0.0, 0.92, 0.0), Vec3::new(2.24, 0.05, 0.68), [0.22, 0.24, 0.28]);
        meshes::add_box(&mut conveyor_belt_m, Vec3::new(0.0, 0.945, -0.36), Vec3::new(2.24, 0.04, 0.06), [0.76, 0.80, 0.86]);
        meshes::add_box(&mut conveyor_belt_m, Vec3::new(0.0, 0.945, 0.36), Vec3::new(2.24, 0.04, 0.06), [0.76, 0.80, 0.86]);

        // Japanese wooden dining bar stool
        let mut sushi_stool_m = MeshData::new();
        meshes::add_box(&mut sushi_stool_m, Vec3::new(0.0, 0.48, 0.0), Vec3::new(0.56, 0.10, 0.56), [0.82, 0.62, 0.38]);
        for &(lx, lz) in &[(-0.20, -0.20), (0.20, -0.20), (-0.20, 0.20), (0.20, 0.20)] {
            meshes::add_box(&mut sushi_stool_m, Vec3::new(lx, 0.23, lz), Vec3::new(0.08, 0.46, 0.08), [0.44, 0.30, 0.18]);
        }

        // Izakaya paper lantern on timber post + warm glowing lantern body
        let mut paper_lantern_m = MeshData::new();
        meshes::add_box(&mut paper_lantern_m, Vec3::new(0.0, 1.10, 0.0), Vec3::new(0.14, 2.20, 0.14), [0.34, 0.22, 0.14]);
        meshes::add_box(&mut paper_lantern_m, Vec3::new(0.22, 2.15, 0.0), Vec3::new(0.56, 0.10, 0.12), [0.34, 0.22, 0.14]);
        meshes::add_box(&mut paper_lantern_m, Vec3::new(0.42, 1.98, 0.0), Vec3::new(0.28, 0.06, 0.28), [0.16, 0.14, 0.16]);
        meshes::add_box(&mut paper_lantern_m, Vec3::new(0.42, 1.48, 0.0), Vec3::new(0.28, 0.06, 0.28), [0.16, 0.14, 0.16]);
        let mut paper_lantern_glow_m = MeshData::new();
        meshes::add_ellipsoid(
            &mut paper_lantern_glow_m, 0.22, 0.28, 0.22,
            if handheld { 5 } else { 8 }, if handheld { 8 } else { 12 },
            [1.0, 0.52, 0.24],
            Mat4::translation(Vec3::new(0.42, 1.73, 0.0)),
            |_| 1.0,
        );

        // Woven tatami floor mat with indigo border
        let mut tatami_mat_m = MeshData::new();
        meshes::add_box(&mut tatami_mat_m, Vec3::new(0.0, 0.03, 0.0), Vec3::new(2.45, 0.06, 1.45), [0.22, 0.26, 0.42]);
        meshes::add_box(&mut tatami_mat_m, Vec3::new(0.0, 0.04, 0.0), Vec3::new(2.24, 0.06, 1.24), [0.68, 0.72, 0.46]);

        // Tactics SRPG half-height stone battlement parapet
        let mut tactics_cover_m = MeshData::new();
        meshes::add_box(&mut tactics_cover_m, Vec3::new(0.0, 0.34, 0.0), Vec3::new(1.88, 0.68, 0.46), [0.58, 0.56, 0.54]);
        for &mx in &[-0.64f32, 0.0, 0.64] {
            meshes::add_box(&mut tactics_cover_m, Vec3::new(mx, 0.80, 0.0), Vec3::new(0.42, 0.26, 0.50), [0.68, 0.65, 0.62]);
        }

        let boat_mesh = renderer.upload_mesh(gpu, &meshes::build_rowboat_lod(handheld), "rowboat")?;
        let hen_mesh = renderer.upload_mesh(gpu, &meshes::build_hen_lod(handheld), "hen")?;
        let billboard_mesh = renderer.upload_mesh(gpu, &gizbox::anim::build_billboard_quad(), "billboard_quad")?;
        let (ww, wh, wrgba) = gizbox::anim::generate_quest_spirit_sprite_rgba();
        let wisp_tex = GizboxRenderer::upload_rgba(gpu, ww, wh, &wrgba, false, "hd2d_wisp")?;

        let mut charm_m = MeshData::new();
        meshes::add_ellipsoid(&mut charm_m, 0.075, 0.075, 0.075, 4, 6, [1.0, 0.88, 0.36], Mat4::IDENTITY, |_| 1.0);
        let charm_mesh = renderer.upload_mesh(gpu, &charm_m, "bone_socket_charm")?;

        Ok(Self {
            handheld,
            broadleaf_models,
            boulder_models,
            ferns,
            grasses,
            shrubs,
            calatheas,
            m_chest,
            m_pot,
            m_basket2,
            m_crate,
            m_stump,
            fallback_boulder_m,
            palm_variants_cpu,
            log_pile_m,
            tent_poles_m,
            tent_planks_m,
            tent_canvas_m,
            hut_planks_m,
            hut_bark_m,
            hut_thatch_m,
            jetty_planks_m,
            jetty_pilings_m,
            oak_barrel_m,
            oak_hoops_m,
            fence_m,
            cf_stones_m,
            cf_logs_m,
            cf_embers_m,
            crate_lite_m,
            chest_wood_m,
            chest_brass_m,
            stump_lite_m,
            basket_lite_m,
            lantern_frame_m,
            lantern_core_m,
            notice_board_m,
            cabin_table_m,
            cabin_rug_m,
            cabin_wall_m,
            stone_wall_m,
            stone_pillar_m,
            torch_stand_m,
            torch_flame_m,
            neon_wall_m,
            neon_wall_glow_m,
            neon_crate_m,
            energy_barrier_m,
            pressure_plate_m,
            bridge_tile_m,
            energy_crystal_m,
            portal_frame_m,
            portal_core_m,
            temple_wall_m,
            conveyor_seg_m,
            conveyor_belt_m,
            sushi_stool_m,
            paper_lantern_m,
            paper_lantern_glow_m,
            tatami_mat_m,
            tactics_cover_m,
            custom_models: HashMap::new(),
            boat_mesh,
            hen_mesh,
            billboard_mesh,
            wisp_tex,
            charm_mesh,
        })
    }

    /// Loads (once, cached by `rel_path`) any custom `.glb`/`.gltf` model inside a `.gbx` package!
    pub fn ensure_custom_gltf(
        &mut self,
        gpu: &mut GfxDevice,
        renderer: &GizboxRenderer,
        pkg_root: &Path,
        rel_path: &str,
    ) -> Option<&GltfModel> {
        if self.custom_models.contains_key(rel_path) {
            return self.custom_models.get(rel_path);
        }
        if rel_path.contains("..") || rel_path.starts_with('/') || rel_path.starts_with('\\') {
            return None;
        }
        let candidates = [
            pkg_root.join(rel_path),
            pkg_root.join("assets").join(rel_path),
            pkg_root.join("assets/models").join(rel_path),
        ];
        let found = candidates.into_iter().find(|p| p.is_file())?;
        let opts = GltfLoadOptions {
            max_tex_dim: if self.handheld { 256 } else { 512 },
            wind_sway_from_y: None,
            bake_scale: 1.0,
            center_xz: true,
            max_part_tris: if self.handheld { 280 } else { 1500 },
            ..Default::default()
        };
        if let Ok(model) = load_gltf_model(gpu, renderer, &found, opts) {
            self.custom_models.insert(rel_path.to_string(), model);
            self.custom_models.get(rel_path)
        } else {
            None
        }
    }
}

/// Builds a terrain heightfield + terrain/water meshes for the given `WorldSpec.terrain_preset`.
pub fn build_terrain_preset(
    spec: &WorldSpec,
    handheld: bool,
) -> (Heightfield, Vec<TerrainVertex>, Vec<u32>, Vec<WaterVertex>, Vec<u32>) {
    match spec.terrain_preset.as_str() {
        "interior" => {
            let mut hf = Heightfield::new(16, 16, -6.0, 6.0, -5.0, 5.0, -4.0);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let idx = hf.idx(c, r);
                    hf.heights[idx] = 0.0;
                    // Warm plank/sand-like cabin floor
                    hf.splats[idx] = [0.85, 0.0, 0.15, 0.92];
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            (hf, tv, ti, Vec::new(), Vec::new())
        }
        "dungeon_crypt" => {
            // Carved stone ARPG crypt hall with outer moat/abyss rim & raised north boss dais!
            let (cols, rows) = if handheld { (34, 30) } else { (72, 64) };
            let mut hf = Heightfield::new(cols, rows, -20.0, 20.0, -18.0, 18.0, -1.6);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let (x, z) = hf.grid_xz(c, r);
                    let idx = hf.idx(c, r);
                    let n = (fbm2(x * 0.24, z * 0.24, 3) - 0.5) * 0.10;
                    let inside = x.abs() <= 14.5 && z.abs() <= 13.5;
                    let dais = x.abs() <= 6.2 && z <= -5.2 && z >= -12.8;
                    let h = if !inside {
                        -1.15
                    } else if dais {
                        0.42 + n * 0.35
                    } else {
                        0.08 + n * 0.35
                    };
                    hf.heights[idx] = h;
                    // Checkerboard flagstone rock + warm dusty grit
                    let tile = (((x * 0.45).floor() as i32 + (z * 0.45).floor() as i32) & 1) as f32;
                    let ao = if inside { 0.80 + tile * 0.14 } else { 0.32 };
                    hf.splats[idx] = [0.24 * (1.0 - tile * 0.3), 0.04, 0.72 + tile * 0.1, ao];
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            (hf, tv, ti, Vec::new(), Vec::new())
        }
        "neon_arena" => {
            // Armored sci-fi deck arena for Twin-Stick Shooter with dark slate tiles & raised perimeter
            let (cols, rows) = if handheld { (34, 30) } else { (72, 64) };
            let mut hf = Heightfield::new(cols, rows, -20.0, 20.0, -17.0, 17.0, -2.0);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let (x, z) = hf.grid_xz(c, r);
                    let idx = hf.idx(c, r);
                    let edge = (x.abs() - 14.8).max(z.abs() - 12.2);
                    hf.heights[idx] = if edge > 0.0 { 0.55 } else { 0.05 };
                    let grid_x = (x * 0.5).fract().abs();
                    let grid_z = (z * 0.5).fract().abs();
                    let is_line = grid_x < 0.08 || grid_z < 0.08;
                    let ao = if is_line { 0.96 } else if edge > 0.0 { 0.52 } else { 0.66 };
                    hf.splats[idx] = [0.12, 0.04, 0.84, ao];
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            (hf, tv, ti, Vec::new(), Vec::new())
        }
        "coop_temple" => {
            // Sunny Twin-Sparks floating sky-garden split into Left Island, Right Island & North Sanctuary over turquoise water!
            let (cols, rows) = if handheld { (40, 34) } else { (96, 80) };
            let mut hf = Heightfield::new(cols, rows, -22.0, 22.0, -18.0, 18.0, 0.0);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let (x, z) = hf.grid_xz(c, r);
                    let idx = hf.idx(c, r);
                    let left_isl = x >= -13.2 && x <= -2.3 && z >= -4.8 && z <= 10.2;
                    let right_isl = x >= 2.3 && x <= 13.2 && z >= -4.8 && z <= 10.2;
                    let north_isl = x >= -10.5 && x <= 10.5 && z >= -13.2 && z <= -7.2;
                    let h = if left_isl || right_isl || north_isl {
                        0.72 + (fbm2(x * 0.14, z * 0.14, 2) - 0.5) * 0.08
                    } else {
                        -1.25
                    };
                    hf.heights[idx] = h;
                    if left_isl || right_isl || north_isl {
                        let grass = if z < -7.2 { 0.25 } else { 0.62 };
                        hf.splats[idx] = [1.0 - grass, grass, 0.10, 0.95];
                    } else {
                        hf.splats[idx] = [0.75, 0.0, 0.25, 0.72];
                    }
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            let (w_cols, w_rows) = if handheld { (24, 20) } else { (64, 56) };
            let (wv, wi) = meshes::build_water_mesh(&hf, w_cols, w_rows, |_, _| 0.45);
            (hf, tv, ti, wv, wi)
        }
        "tactics_grid" => {
            // 10×10 terraced 3D Tactics SRPG chessboard (2.0m per tile, x,z in [-10..10])
            // Features high-ground stone citadels (+25% dmg bonus), central chasm trenches (knockback KO!), and crisp checkerboard shading!
            let (cols, rows) = if handheld { (42, 42) } else { (84, 84) };
            let mut hf = Heightfield::new(cols, rows, -14.0, 14.0, -14.0, 14.0, -0.35);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let (x, z) = hf.grid_xz(c, r);
                    let idx = hf.idx(c, r);
                    let gx = ((x + 10.0) * 0.5).floor() as i32;
                    let gz = ((z + 10.0) * 0.5).floor() as i32;
                    let in_board = (0..10).contains(&gx) && (0..10).contains(&gz);
                    let is_chasm = !in_board || ((gx == 4 || gx == 5) && (gz == 2 || gz == 7));
                    let is_high = in_board
                        && !is_chasm
                        && (((gx == 1 || gx == 2) && (3..=5).contains(&gz))
                            || ((gx == 7 || gx == 8) && (4..=6).contains(&gz))
                            || ((3..=6).contains(&gx) && gz <= 1));
                    let h = if is_chasm {
                        -1.10
                    } else if is_high {
                        1.35
                    } else {
                        0.45
                    };
                    hf.heights[idx] = h;
                    let checker = ((gx + gz) & 1) as f32;
                    if is_chasm {
                        hf.splats[idx] = [0.20, 0.0, 0.80, 0.42];
                    } else if is_high {
                        // Crisp warm sandstone / pale rock citadel tiles
                        hf.splats[idx] = [0.46 - checker * 0.14, 0.04, 0.50 + checker * 0.14, 0.90 + checker * 0.10];
                    } else {
                        // Crisp emerald meadow & stone chessboard tiles
                        hf.splats[idx] = [0.16 + checker * 0.12, 0.68 - checker * 0.14, 0.16 + checker * 0.02, 0.86 + checker * 0.12];
                    }
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            let (w_cols, w_rows) = if handheld { (20, 20) } else { (48, 48) };
            let (wv, wi) = meshes::build_water_mesh(&hf, w_cols, w_rows, |_, _| 0.55);
            (hf, tv, ti, wv, wi)
        }
        "sushi_room" => {
            // Cozy Japanese conveyor-belt sushi dining hall floating on harbor bay water (supports Opening, Twin-Loop, Tatami tier & Ferry rooms!)
            let (cols, rows) = if handheld { (36, 32) } else { (76, 68) };
            let mut hf = Heightfield::new(cols, rows, -14.5, 14.5, -12.0, 12.0, -0.45);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let (x, z) = hf.grid_xz(c, r);
                    let idx = hf.idx(c, r);
                    let inside = x.abs() <= 10.2 && z.abs() <= 8.2;
                    let kitchen = x.abs() <= 2.4 && z.abs() <= 1.7;
                    let tatami = x >= 5.2 && x <= 9.8 && z.abs() <= 5.8;
                    let h = if !inside {
                        -1.20
                    } else if tatami {
                        0.56
                    } else if kitchen {
                        0.02
                    } else {
                        0.12
                    };
                    hf.heights[idx] = h;
                    let tile = (((x * 0.5).floor() as i32 + (z * 0.5).floor() as i32) & 1) as f32;
                    if !inside {
                        hf.splats[idx] = [0.55, 0.0, 0.45, 0.55];
                    } else if tatami {
                        hf.splats[idx] = [0.30, 0.62, 0.08, 0.90 + tile * 0.08];
                    } else if kitchen {
                        hf.splats[idx] = [0.18, 0.04, 0.78, 0.74 + tile * 0.10];
                    } else {
                        // Warm hinoki oak dining floor
                        hf.splats[idx] = [0.76, 0.06, 0.18, 0.86 + tile * 0.10];
                    }
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            let (w_cols, w_rows) = if handheld { (20, 18) } else { (48, 42) };
            let (wv, wi) = meshes::build_water_mesh(&hf, w_cols, w_rows, |_, _| 0.40);
            (hf, tv, ti, wv, wi)
        }
        "flat_meadow" => {
            let (cols, rows) = if handheld { (32, 32) } else { (80, 80) };
            let hw = spec.width * 0.5;
            let hd = spec.depth * 0.5;
            let mut hf = Heightfield::new(cols, rows, -hw, hw, -hd, hd, spec.water_level);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let (x, z) = hf.grid_xz(c, r);
                    let idx = hf.idx(c, r);
                    hf.heights[idx] = 0.65 + (fbm2(x * 0.08, z * 0.08, 3) - 0.5) * 0.45;
                    hf.splats[idx] = [0.15, 0.80, 0.05, 1.0];
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            (hf, tv, ti, Vec::new(), Vec::new())
        }
        _ => {
            // Flagship Shelter Cove tropical island heightfield!
            let (hf_cols, hf_rows) = if handheld { (44, 38) } else { (160, 140) };
            let mut hf = Heightfield::new(hf_cols, hf_rows, -26.0, 28.0, -24.0, 24.0, 0.0);
            for r in 0..hf.rows {
                for c in 0..hf.cols {
                    let (x, z) = hf.grid_xz(c, r);
                    let sx = shore_x(z);
                    let inland = x - sx;
                    let n1 = fbm2(x * 0.08 + 5.2, z * 0.08 - 3.4, 4) - 0.5;
                    let n2 = fbm2(x * 0.22 - 1.8, z * 0.22 + 7.1, 3) - 0.5;

                    let mut h = if inland < 0.0 {
                        let d = -inland;
                        let slope = -(d * 0.21 + smoothstep(3.0, 14.0, d) * 1.35);
                        let shelf = (fbm2(x * 0.16, z * 0.16, 3) - 0.5) * 0.55;
                        (slope + shelf).min(-0.02)
                    } else {
                        let beach = smoothstep(0.0, 5.2, inland) * 1.05;
                        let meadow = smoothstep(4.5, 13.5, inland) * 0.42;
                        let ridge = smoothstep(13.0, 24.0, inland) * 2.45;
                        let south_hill =
                            smoothstep(9.5, 18.0, z) * smoothstep(0.0, 6.0, inland) * 1.35;
                        beach + meadow + ridge + south_hill + n1 * 0.28 + n2 * 0.08
                    };

                    let lag = lagoon_factor(x, z);
                    if lag > 0.001 {
                        let pool_depth = -1.45 + (fbm2(x * 0.25, z * 0.25, 2) - 0.5) * 0.12;
                        h = h * (1.0 - lag) + pool_depth * lag;
                    }
                    let spit_d = ((x - 5.4) * (x - 5.4) / 9.5 + (z + 7.9) * (z + 7.9) / 6.5).sqrt();
                    let spit = 1.0 - smoothstep(0.48, 1.32, spit_d);
                    if spit > 0.01 && lag < 0.45 {
                        h = h.max(0.46 * spit + 0.18);
                    }

                    let idx = hf.idx(c, r);
                    hf.heights[idx] = h;

                    let p_cottage = dist_to_seg(x, z, 4.4, 1.4, 9.2, -2.0);
                    let p_jetty = dist_to_seg(x, z, 8.8, -2.2, 5.8, -7.8);
                    let p_beach = dist_to_seg(x, z, 0.2, 1.8, 3.8, 2.2);
                    let path_d = p_cottage.min(p_jetty).min(p_beach) + n2 * 0.65;
                    let path_sand = (1.0 - smoothstep(0.55, 1.45, path_d)) * 0.65;

                    let lag_sand = smoothstep(0.02, 0.35, lag);
                    let grass_line = inland + n1 * 4.2 + n2 * 1.4 - lag_sand * 8.5 - spit * 4.8;
                    let mut w_grass = smoothstep(4.6, 8.0, grass_line) * smoothstep(0.48, 1.02, h);
                    w_grass *= 1.0 - path_sand;
                    let w_rock = smoothstep(16.5, 23.0, inland) * 0.45
                        + smoothstep(-2.4, -0.5, h)
                            * (1.0 - smoothstep(-0.3, 0.25, h))
                            * 0.32
                            * smoothstep(0.48, 0.72, n1 + 0.5);
                    let w_sand = (1.0 - w_grass).max(0.0);
                    let sum = (w_sand + w_grass + w_rock).max(1e-4);
                    let jungle_ao = 1.0 - smoothstep(11.5, 18.5, inland) * 0.20;
                    hf.splats[idx] = [w_sand / sum, w_grass / sum, w_rock / sum, jungle_ao];
                }
            }
            let (tv, ti) = meshes::build_terrain_mesh(&hf);
            let (w_cols, w_rows) = if handheld { (28, 24) } else { (96, 84) };
            let (wv, wi) = meshes::build_water_mesh(&hf, w_cols, w_rows, lagoon_factor);
            (hf, tv, ti, wv, wi)
        }
    }
}

/// Bakes all props inside a single `16m × 16m` spatial chunk into minimal GPU draw batches.
pub fn bake_chunk_draws(
    world: &ChunkedWorld,
    coord: ChunkCoord,
    lib: &PrefabLibrary,
    hf: &Heightfield,
    gpu: &mut GfxDevice,
    renderer: &GizboxRenderer,
) -> Result<Vec<DrawItem>, String> {
    let props = world.props_in_chunk(coord);
    if props.is_empty() {
        return Ok(Vec::new());
    }
    let handheld = lib.handheld;
    let mut batcher = StaticBatcher::new_with_handheld(handheld);

    let batch_gltf_h = |batcher: &mut StaticBatcher,
                        m: &GltfModel,
                        pos: Vec3,
                        yaw: f32,
                        target_h: f32,
                        stretch_xz: f32,
                        sink: f32,
                        tint: [f32; 3],
                        wind: f32,
                        cast_shadow: bool,
                        occ_fade: f32| {
        let sc = target_h / m.height.max(0.05);
        let xform = Mat4::trs(
            Vec3::new(pos.x, pos.y - sink, pos.z),
            yaw,
            0.0,
            0.0,
            Vec3::new(sc * stretch_xz, sc, sc * stretch_xz),
        );
        m.batch_into(batcher, xform, pos.y, tint, wind, cast_shadow, [0.0; 3], 0.0, occ_fade);
    };

    for prop in props {
        let s = &prop.spec;
        let gy = prop.world_y;
        let pos = Vec3::new(s.x, gy, s.z);
        let sc = s.scale.max(0.1);
        let occ = if s.cutaway { 1.0 } else { 0.0 };

        match s.prefab.as_str() {
            "palm" => {
                let (ref tr, ref fr) = lib.palm_variants_cpu[s.variant % lib.palm_variants_cpu.len()];
                let model = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(tr, model, MaterialKind::Wood, None, None, [1.0; 4], 0.90, 0.0, 0.85, 0.0, 0.65, 0.0, false, true, gy, [0.0; 3], 0.0, 1.0);
                let frond_tint = if handheld { [0.46, 0.58, 0.36, 1.0] } else { [1.0; 4] };
                batcher.push(fr, model, MaterialKind::PalmFrond, None, None, frond_tint, 0.70, 0.0, 0.85, 0.92, 1.0, 0.38, true, true, gy, [0.0; 3], 0.0, 1.0);
            }
            "broadleaf" => {
                if !lib.broadleaf_models.is_empty() {
                    let m = &lib.broadleaf_models[s.variant % lib.broadleaf_models.len()];
                    let tint = match s.variant % 3 {
                        0 => [1.02, 1.08, 0.90],
                        1 => [0.96, 1.04, 0.86],
                        _ => [1.06, 1.06, 0.84],
                    };
                    batch_gltf_h(&mut batcher, m, pos, s.yaw, 5.4 * sc, 1.06, 0.24, tint, 0.72, !handheld, 1.0);
                } else {
                    let (ref tr, ref fr) = lib.palm_variants_cpu[s.variant % lib.palm_variants_cpu.len()];
                    let model = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                    batcher.push(tr, model, MaterialKind::Wood, None, None, [1.0; 4], 0.90, 0.0, 0.85, 0.0, 0.65, 0.0, false, true, gy, [0.0; 3], 0.0, 1.0);
                    batcher.push(fr, model, MaterialKind::PalmFrond, None, None, [0.48, 0.60, 0.36, 1.0], 0.70, 0.0, 0.85, 0.92, 1.0, 0.38, true, true, gy, [0.0; 3], 0.0, 1.0);
                }
            }
            "hut" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.hut_planks_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.86, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 2.0);
                batcher.push(&lib.hut_bark_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.90, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 2.0);
                batcher.push(&lib.hut_thatch_m, m, MaterialKind::Thatch, None, None, [1.0; 4], 0.94, 0.0, 1.20, 0.0, 0.0, 0.0, true, true, gy, [0.0; 3], 0.0, 2.0);
                // Porch glowing lantern
                let l_world = m.transform_point(Vec3::new(-1.68, 1.26, 3.07));
                batcher.push(&lib.lantern_frame_m, Mat4::trs(l_world, s.yaw, 0.0, 0.0, Vec3::ONE), MaterialKind::Wood, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.lantern_core_m, Mat4::translation(l_world + Vec3::new(0.0, 0.22, 0.0)), MaterialKind::Solid, None, None, [1.0; 4], 0.85, 0.0, 0.0, 0.0, 0.0, 0.0, false, false, gy, [1.85, 1.10, 0.36], 2.0, 0.0);
            }
            "tent" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.tent_poles_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 2.0);
                batcher.push(&lib.tent_planks_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.86, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.tent_canvas_m, m, MaterialKind::Canvas, None, None, [1.0; 4], 0.92, 0.0, 0.45, 0.0, 0.0, 0.0, true, true, gy, [0.0; 3], 0.0, 2.0);
            }
            "campfire" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.cf_stones_m, m, MaterialKind::Rock, None, None, [1.0; 4], 0.85, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.cf_logs_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.cf_embers_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.85, 0.0, 0.0, 0.0, 0.0, 0.0, false, false, gy, [1.45, 0.50, 0.08], 1.65, 0.0);
            }
            "fence" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.fence_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, occ);
            }
            "jetty" => {
                let jp = Vec3::new(s.x, hf.water_level + 0.04, s.z);
                let m = Mat4::trs(jp, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.jetty_planks_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.86, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, hf.water_level, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.jetty_pilings_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.90, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, hf.water_level - 0.6, [0.0; 3], 0.0, 0.0);
            }
            "barrel" => {
                let m = Mat4::trs(Vec3::new(s.x, gy - 0.04, s.z), s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.oak_barrel_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.84, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.oak_hoops_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.45, 0.72, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
            }
            "crate" => {
                if let Some(ref crate_m) = lib.m_crate {
                    batch_gltf_h(&mut batcher, crate_m, pos, s.yaw, 0.58 * sc, 1.0, 0.04, [1.46, 1.32, 1.12], 0.0, !handheld, 0.0);
                } else {
                    let m = Mat4::trs(Vec3::new(s.x, gy - 0.02, s.z), s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                    batcher.push(&lib.crate_lite_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.84, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                }
            }
            "chest" => {
                if let Some(ref chest) = lib.m_chest {
                    batch_gltf_h(&mut batcher, chest, pos, s.yaw, 0.60 * sc, 1.0, 0.04, [1.05, 1.00, 0.94], 0.0, !handheld, 0.0);
                } else {
                    let m = Mat4::trs(Vec3::new(s.x, gy - 0.02, s.z), s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                    batcher.push(&lib.chest_wood_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.84, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                    batcher.push(&lib.chest_brass_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.45, 0.72, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                }
            }
            "log_pile" => {
                let m = Mat4::trs(Vec3::new(s.x, gy - 0.05, s.z), s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.log_pile_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 0.0);
            }
            "stump" => {
                if let Some(ref stump) = lib.m_stump {
                    batch_gltf_h(&mut batcher, stump, pos, s.yaw, 0.58 * sc, 1.0, 0.06, [1.04, 0.98, 0.90], 0.0, !handheld, 0.0);
                } else {
                    let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                    batcher.push(&lib.stump_lite_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                }
            }
            "boulder" | "reef_rock" => {
                let is_reef = s.prefab == "reef_rock";
                let tint = if is_reef { [1.14, 0.88, 0.56] } else { [1.04, 0.96, 0.86] };
                if !lib.boulder_models.is_empty() && (!handheld || s.variant % 2 == 0) {
                    let m = &lib.boulder_models[s.variant % lib.boulder_models.len()];
                    batch_gltf_h(&mut batcher, m, pos, s.yaw, sc, 1.16, sc * 0.28, tint, 0.0, !handheld && gy > -0.35, 0.0);
                } else {
                    let m = Mat4::trs(Vec3::new(s.x, gy - 0.18 * sc, s.z), s.yaw, 0.0, 0.0, Vec3::new(sc * 1.15, sc * 0.85, sc * 1.15));
                    batcher.push(&lib.fallback_boulder_m, m, MaterialKind::Rock, None, None, [tint[0], tint[1], tint[2], 1.0], 0.85, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                }
            }
            "basket" => {
                if let Some(ref b2) = lib.m_basket2 {
                    batch_gltf_h(&mut batcher, b2, pos, s.yaw, 0.44 * sc, 1.0, 0.03, [1.24, 1.12, 0.94], 0.0, false, 0.0);
                } else {
                    let m = Mat4::trs(Vec3::new(s.x, gy - 0.02, s.z), s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                    batcher.push(&lib.basket_lite_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.84, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                }
            }
            "pot" => {
                if let Some(ref pot) = lib.m_pot {
                    batch_gltf_h(&mut batcher, pot, pos, s.yaw, 0.50 * sc, 1.0, 0.04, [1.85, 1.30, 0.94], 0.0, false, 0.0);
                }
            }
            "shrub" => {
                if !lib.shrubs.is_empty() {
                    let m = &lib.shrubs[s.variant % lib.shrubs.len()];
                    batch_gltf_h(&mut batcher, m, pos, s.yaw, 1.35 * sc, 1.08, 0.08, [0.98, 1.08, 0.86], 0.55, !handheld, 1.0);
                }
            }
            "calathea" => {
                if !lib.calatheas.is_empty() {
                    let m = &lib.calatheas[s.variant % lib.calatheas.len()];
                    batch_gltf_h(&mut batcher, m, pos, s.yaw, 0.84 * sc, 1.05, 0.05, [1.04, 1.12, 0.92], 0.50, false, 0.0);
                }
            }
            "fern" => {
                if !lib.ferns.is_empty() {
                    let m = &lib.ferns[s.variant % lib.ferns.len()];
                    batch_gltf_h(&mut batcher, m, pos, s.yaw, 0.72 * sc, 1.05, 0.04, [1.04, 1.12, 0.88], 0.55, false, 0.0);
                }
            }
            "grass" => {
                if !lib.grasses.is_empty() {
                    let m = &lib.grasses[s.variant % lib.grasses.len()];
                    batch_gltf_h(&mut batcher, m, pos, s.yaw, 0.44 * sc, 1.05, 0.03, [1.12, 1.22, 0.86], 0.65, false, 0.0);
                }
            }
            "notice_board" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.notice_board_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.86, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
            }
            "cabin_table" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.cabin_table_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.84, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
            }
            "cabin_rug" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.cabin_rug_m, m, MaterialKind::Canvas, None, None, [1.0; 4], 0.92, 0.0, 0.3, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
            }
            "cabin_walls" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.cabin_wall_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
            }
            "stone_wall" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.stone_wall_m, m, MaterialKind::Rock, None, None, [1.0; 4], 0.88, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, occ);
            }
            "stone_pillar" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.stone_pillar_m, m, MaterialKind::Rock, None, None, [1.0; 4], 0.86, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 1.0);
            }
            "torch_sconce" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.torch_stand_m, m, MaterialKind::Rock, None, None, [1.0; 4], 0.80, 0.25, 0.6, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.torch_flame_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.70, 0.0, 0.0, 0.0, 0.0, 0.0, false, false, gy, [1.85, 0.86, 0.22], 2.2, 0.0);
            }
            "neon_wall" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                let glow = if s.variant % 2 == 1 { [1.0, 0.56, 0.14] } else { [0.16, 0.92, 1.0] };
                batcher.push(&lib.neon_wall_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.55, 0.35, 0.4, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.neon_wall_glow_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.35, 0.0, 0.0, 0.0, 0.0, 0.0, false, false, gy, glow, 1.65, 0.0);
            }
            "neon_crate" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.neon_crate_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.52, 0.30, 0.4, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 0.0);
            }
            "energy_barrier" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.energy_barrier_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.40, 0.0, 0.0, 0.0, 0.0, 0.0, false, false, gy, [1.35, 0.26, 0.22], 1.75, 0.0);
            }
            "pressure_plate" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                let glow = match s.variant % 3 {
                    0 => [1.0, 0.48, 0.18],
                    1 => [0.20, 0.92, 1.0],
                    _ => [0.32, 0.98, 0.46],
                };
                batcher.push(&lib.pressure_plate_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.50, 0.20, 0.0, 0.0, 0.0, 0.0, false, false, gy, glow, 0.65, 0.0);
            }
            "bridge_tile" => {
                let bp = Vec3::new(s.x, 0.72 + s.y_offset, s.z);
                let m = Mat4::trs(bp, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.bridge_tile_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.42, 0.15, 0.0, 0.0, 0.0, 0.0, false, false, bp.y, [0.20, 0.88, 1.0], 0.95, 0.0);
            }
            "energy_crystal" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                let glow = match s.variant % 3 {
                    0 => [1.0, 0.46, 0.18],
                    1 => [0.22, 0.92, 1.0],
                    _ => [0.98, 0.86, 0.30],
                };
                batcher.push(&lib.energy_crystal_m, m, MaterialKind::Solid, None, None, [glow[0], glow[1], glow[2], 1.0], 0.35, 0.10, 0.0, 0.0, 0.0, 0.0, false, false, gy, glow, 1.35, 0.0);
            }
            "portal_gate" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.portal_frame_m, m, MaterialKind::Rock, None, None, [1.0; 4], 0.82, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.portal_core_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.30, 0.0, 0.0, 0.0, 0.0, 0.0, true, false, gy, [0.28, 0.96, 0.88], 1.85, 0.0);
            }
            "temple_wall" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.temple_wall_m, m, MaterialKind::Rock, None, None, [1.0; 4], 0.84, 0.0, 0.70, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
            }
            "conveyor_seg" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.conveyor_seg_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.76, 0.0, 0.70, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.conveyor_belt_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.44, 0.35, 0.0, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
            }
            "sushi_stool" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.sushi_stool_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.80, 0.0, 0.70, 0.0, 0.0, 0.0, false, !handheld, gy, [0.0; 3], 0.0, 0.0);
            }
            "paper_lantern" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.paper_lantern_m, m, MaterialKind::Wood, None, None, [1.0; 4], 0.86, 0.0, 0.6, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                batcher.push(&lib.paper_lantern_glow_m, m, MaterialKind::Solid, None, None, [1.0; 4], 0.50, 0.0, 0.0, 0.0, 0.0, 0.0, false, false, gy, [1.80, 0.72, 0.24], 2.1, 0.0);
            }
            "tatami_mat" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.tatami_mat_m, m, MaterialKind::Canvas, None, None, [1.0; 4], 0.90, 0.0, 0.3, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
            }
            "tactics_cover" => {
                let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                batcher.push(&lib.tactics_cover_m, m, MaterialKind::Rock, None, None, [1.0; 4], 0.86, 0.0, 0.85, 0.0, 0.0, 0.0, false, true, gy, [0.0; 3], 0.0, 0.0);
            }
            other => {
                if let Some(cm) = lib.custom_models.get(other) {
                    let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                    cm.batch_into(&mut batcher, m, gy, [1.0; 3], 0.0, !handheld, [0.0; 3], 0.0, occ);
                } else {
                    // Unknown prefab gracefully falls back to a wooden crate so external scenes never crash!
                    let m = Mat4::trs(pos, s.yaw, 0.0, 0.0, Vec3::new(sc, sc, sc));
                    batcher.push(&lib.crate_lite_m, m, MaterialKind::Planks, None, None, [1.0; 4], 0.84, 0.0, 0.85, 0.0, 0.0, 0.0, false, false, gy, [0.0; 3], 0.0, 0.0);
                }
            }
        }
    }

    let _ = hash2(coord.cx, coord.cz);
    batcher.finish(gpu, renderer)
}
