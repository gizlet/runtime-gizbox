//! Full 4-stage `runtime-gizbox` game loop hosting any standalone `.gbx` package or directory.

use crate::prefabs::{bake_chunk_draws, build_terrain_preset, PackageAssetDir, PrefabLibrary};
use gizbox::anim::{
    billboard_model_matrix, build_ground_ring, generate_island_fox_glb, SkeletonInstance,
    SkinnedModel,
};
use gizbox::audio::AudioSystem;
use gizbox::core::{
    hash2, Frustum, GbxPackage, Heightfield, IsoCamera, Mat4, Vec2, Vec3, WorldVertex,
};
use gizbox::gfx::{BackendPreference, GfxDevice, RenderTargetDesc, SamplerDesc};
use gizbox::host::input::{Button, InputHost};
use gizbox::host::sdl::{
    SdlEvent, WindowConfig, SCANCODE_A, SCANCODE_D, SCANCODE_DOWN, SCANCODE_E, SCANCODE_LEFT,
    SCANCODE_Q, SCANCODE_R, SCANCODE_RIGHT, SCANCODE_S, SCANCODE_SPACE, SCANCODE_T, SCANCODE_UP,
    SCANCODE_W, SCANCODE_Z,
};
use gizbox::render::{
    DrawItem, GizboxRenderer, GpuMesh, LightingState, MaterialKind, Particle, PointLight,
    QualityProfile,
};
use gizbox::script::{EngineCommand, SaveStore, ScriptRuntime, ScriptSnapshot};
use gizbox::ui::{MinimapDot, UiInput, UiSystem, WorldBadge};
use gizbox::world::{
    ChunkCoord, ChunkedWorld, DamageOutcome, NavGrid, PropSpec, TriggerEvent, TriggerSystem,
    WorldSpec,
};
use gizbox::{HumanoidPose, HumanoidRig, HumanoidStyle};
use std::collections::HashMap;
use std::env;
use std::f32::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SCANCODE_ENTER: usize = 40;
const SCANCODE_ESC: usize = 41;
const SCANCODE_BACKSPACE: usize = 42;
const SCANCODE_TAB: usize = 43;
const SCANCODE_I: usize = 12;
const SCANCODE_M: usize = 16;

pub struct RunOptions {
    pub entry_path: PathBuf,
    pub save_dir: PathBuf,
    pub quality: Option<QualityProfile>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub shot_dir: Option<PathBuf>,
    pub bench_frames: Option<u32>,
    pub fps_log: bool,
}

struct SmokePuff {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    base_size: f32,
    additive: bool,
    color: [f32; 3],
}

struct RoamingHen {
    pos: Vec3,
    yaw: f32,
    path: Vec<Vec2>,
    wait: f32,
    home: Vec2,
    bob_phase: f32,
}

#[derive(Clone, Debug)]
struct InteractTarget {
    kind: String,
    id: u64,
    tag: String,
    label: String,
    x: f32,
    y: f32,
    z: f32,
    hp_ratio: Option<f32>,
}

struct SceneState {
    spec: WorldSpec,
    hf: Heightfield,
    world: ChunkedWorld,
    nav: NavGrid,
    triggers: TriggerSystem,
    chunk_draws: HashMap<ChunkCoord, Vec<DrawItem>>,
    hut_origin: Option<(Vec3, f32)>,
    campfire_pos: Vec3,
    lantern_pos: Vec3,
    merchant_pos: Option<Vec3>,
    boat_pos: Option<Vec3>,
    hens: Vec<RoamingHen>,
}

impl SceneState {
    fn walkable_height_at(&self, x: f32, z: f32) -> f32 {
        let ty = self.hf.height_at(x, z);
        if let Some((hut_origin, hut_yaw)) = self.hut_origin {
            let dx = x - hut_origin.x;
            let dz = z - hut_origin.z;
            let (sy, cy) = (-hut_yaw).sin_cos();
            let lx = dx * cy + dz * sy;
            let lz = -dx * sy + dz * cy;
            let deck_y = hut_origin.y + 0.44;
            if lx.abs() <= 1.58 && lz >= -1.55 && lz <= 2.78 {
                return ty.max(deck_y);
            }
            if lx.abs() <= 0.74 && lz > 2.78 && lz <= 3.85 {
                let t = 1.0 - ((lz - 2.78) / 1.07).clamp(0.0, 1.0);
                return ty.max(ty + (deck_y - ty) * t);
            }
        }
        ty
    }

    fn destroy_chunks(&mut self, gpu: &mut GfxDevice, renderer: &GizboxRenderer) {
        for (_, draws) in self.chunk_draws.drain() {
            for d in draws {
                renderer.destroy_mesh(gpu, d.mesh);
            }
        }
    }

    fn flush_dirty_chunks(
        &mut self,
        gpu: &mut GfxDevice,
        renderer: &GizboxRenderer,
        lib: &PrefabLibrary,
    ) {
        let dirty = self.world.take_dirty_chunks();
        if dirty.is_empty() {
            return;
        }
        for coord in dirty {
            if let Some(old) = self.chunk_draws.remove(&coord) {
                for d in old {
                    renderer.destroy_mesh(gpu, d.mesh);
                }
            }
            if let Ok(new_draws) = bake_chunk_draws(&self.world, coord, lib, &self.hf, gpu, renderer) {
                if !new_draws.is_empty() {
                    self.chunk_draws.insert(coord, new_draws);
                }
            }
        }
        let mut cols = self.world.colliders();
        if let Some(mp) = self.merchant_pos {
            cols.push(gizbox::core::Collider2D {
                x: mp.x,
                z: mp.z,
                radius: 0.62,
            });
        }
        self.nav.rebuild_obstacles(&cols, 0.32);
    }
}

fn load_scene_state(
    pkg: &GbxPackage,
    scene_rel: &str,
    lib: &PrefabLibrary,
    gpu: &mut GfxDevice,
    renderer: &mut GizboxRenderer,
    handheld: bool,
) -> Result<SceneState, String> {
    let raw = pkg.read_text(scene_rel)?;
    let spec: WorldSpec =
        serde_json::from_str(&raw).map_err(|e| format!("invalid scene {scene_rel}: {e}"))?;

    let (mut hf, _tv_unused, _ti_unused, wv, wi) = build_terrain_preset(&spec, handheld);
    let mut world = ChunkedWorld::new(spec.chunk_size);
    let mut hut_origin = None;
    let mut campfire_pos = Vec3::new(4.35, 0.9, 2.25);
    let mut lantern_pos = Vec3::new(9.0, 2.5, -2.0);
    let mut has_campfire = false;

    let mut decorative_counts: HashMap<String, usize> = HashMap::new();
    for p in &spec.props {
        if handheld {
            let cap = match p.prefab.as_str() {
                "broadleaf" => 5,
                "palm" => 7,
                "reef_rock" => 11,
                "boulder" => 6,
                "shrub" => 6,
                "calathea" => 5,
                "fern" => 7,
                "grass" => 8,
                _ => usize::MAX,
            };
            let cnt = decorative_counts.entry(p.prefab.clone()).or_insert(0);
            if *cnt >= cap {
                continue;
            }
            *cnt += 1;
        }
        let ao_rad = match p.prefab.as_str() {
            "hut" => 3.6,
            "tent" => 2.5,
            "broadleaf" => 2.2,
            "campfire" => 1.5,
            "palm" => 1.35 * p.scale,
            _ => (p.collider_radius * 1.6).max(0.7),
        };
        hf.stamp_contact_ao(p.x, p.z, ao_rad, 0.46);
        let gy = hf.height_at(p.x, p.z);
        if p.prefab == "hut" {
            hut_origin = Some((Vec3::new(p.x, gy, p.z), p.yaw));
            let hm = Mat4::trs(Vec3::new(p.x, gy, p.z), p.yaw, 0.0, 0.0, Vec3::ONE);
            lantern_pos = hm.transform_point(Vec3::new(-1.68, 1.50, 3.07));
        } else if p.prefab == "campfire" {
            campfire_pos = Vec3::new(p.x, gy, p.z);
            has_campfire = true;
        }
        world.place_prop(p.clone(), &hf);
    }

    let (tv, ti) = gizbox::meshes::build_terrain_mesh(&hf);
    renderer.set_terrain(gpu, &tv, &ti, &wv, &wi, hf.water_level)?;

    let min_walk_y = if spec.terrain_preset == "interior" { -1.0 } else { -0.05 };
    let mut nav = NavGrid::from_heightfield(&hf, 0.65, min_walk_y, 0.68);
    let triggers = TriggerSystem::new(spec.triggers.clone(), spec.portals.clone());

    let merchant_pos = if spec.terrain_preset == "island_cove" {
        let (mx, mz) = (5.55, -7.35);
        Some(Vec3::new(mx, hf.height_at(mx, mz), mz))
    } else {
        None
    };
    let boat_pos = if spec.terrain_preset == "island_cove" {
        Some(Vec3::new(9.55, hf.water_level, -10.10))
    } else {
        None
    };
    if !has_campfire && spec.terrain_preset == "interior" {
        campfire_pos = Vec3::new(0.0, 0.35, -2.5);
        lantern_pos = Vec3::new(-2.2, 1.8, -1.8);
    }

    let mut cols = world.colliders();
    if let Some(mp) = merchant_pos {
        cols.push(gizbox::core::Collider2D {
            x: mp.x,
            z: mp.z,
            radius: 0.62,
        });
    }
    nav.rebuild_obstacles(&cols, 0.32);

    let mut hens = Vec::new();
    if spec.terrain_preset == "island_cove" {
        for (i, &(hx, hz)) in [(3.4f32, 1.1f32), (5.3, 2.8), (4.6, 0.6)].iter().enumerate() {
            hens.push(RoamingHen {
                pos: Vec3::new(hx, hf.height_at(hx, hz), hz),
                yaw: i as f32 * 2.1,
                path: Vec::new(),
                wait: 0.5 + i as f32 * 0.7,
                home: Vec2::new(4.4, 1.5),
                bob_phase: i as f32 * 1.9,
            });
        }
    }

    let mut st = SceneState {
        spec,
        hf,
        world,
        nav,
        triggers,
        chunk_draws: HashMap::new(),
        hut_origin,
        campfire_pos,
        lantern_pos,
        merchant_pos,
        boat_pos,
        hens,
    };
    st.flush_dirty_chunks(gpu, renderer, lib);
    Ok(st)
}

fn lighting_for_mode(
    mode: u8,
    scene_preset: &str,
    campfire: Vec3,
    lantern: Vec3,
    player_pos: Vec3,
    t: f32,
) -> LightingState {
    let flick = 1.0 + (t * 7.3).sin() * 0.10 + (t * 15.7).cos() * 0.06;
    if scene_preset == "interior" {
        let mut l = LightingState::golden_dusk();
        l.sun_dir = Vec3::new(0.3, 0.9, -0.3).normalize();
        l.sun_color = [0.85, 0.72, 0.54];
        l.sky_color = [0.30, 0.24, 0.18];
        l.ground_color = [0.22, 0.15, 0.10];
        l.fog_color = [0.10, 0.08, 0.06];
        l.wind_strength = 0.0;
        l.pt0 = PointLight {
            pos: campfire + Vec3::new(0.0, 0.85, 0.0),
            radius: 10.5,
            color: [1.0, 0.60, 0.24],
            intensity: 2.8 * flick,
        };
        l.pt1 = PointLight {
            pos: lantern,
            radius: 8.5,
            color: [1.0, 0.78, 0.42],
            intensity: 1.8,
        };
        l.occluder_focus = [0.0; 4];
        return l;
    }

    let mut l = match mode % 3 {
        1 => LightingState::golden_dusk(),
        2 => LightingState::campfire_night(),
        _ => LightingState::tropical_day(),
    };
    let fire_mul = match mode % 3 {
        0 => 1.3,
        1 => 2.6,
        _ => 3.5,
    };
    let lant_mul = match mode % 3 {
        0 => 0.65,
        1 => 1.7,
        _ => 2.4,
    };
    l.pt0 = PointLight {
        pos: campfire + Vec3::new(0.0, 0.75, 0.0),
        radius: 10.0,
        color: [1.0, 0.52, 0.16],
        intensity: fire_mul * flick,
    };
    l.pt1 = PointLight {
        pos: lantern,
        radius: 6.5,
        color: [1.0, 0.74, 0.28],
        intensity: lant_mul,
    };
    l.occluder_focus = [player_pos.x, player_pos.y + 1.05, player_pos.z, 3.2];
    l
}

pub fn run_game(opts: RunOptions) -> Result<(), String> {
    let pkg = GbxPackage::open(&opts.entry_path)?;
    if pkg.manifest().mode.as_deref() == Some("scripted") {
        return crate::scripted::run_scripted_game(opts, pkg);
    }
    let manifest = pkg.manifest().clone();
    let asset_dir_guard = PackageAssetDir::prepare(&pkg)?;
    let assets_dir = asset_dir_guard.root.join("assets");

    let quality = opts.quality.unwrap_or_else(QualityProfile::detect);
    let handheld = quality == QualityProfile::Handheld;
    let (win_w, win_h) = match (opts.width, opts.height) {
        (Some(w), Some(h)) => (w, h),
        _ if handheld => (640, 480),
        _ => (1120, 840),
    };

    let headless = opts.shot_dir.is_some();
    let mut cfg = WindowConfig::new(&manifest.window_title, win_w as i32, win_h as i32);
    cfg.hidden = headless;
    cfg.high_dpi = !handheld && !headless;
    cfg.resizable = !handheld && !headless;
    cfg.fullscreen_desktop = handheld && !headless;
    if opts.bench_frames.is_some() {
        cfg.vsync = Some(false);
    }

    let (win, mut gpu) = GfxDevice::create_window_and_device(&cfg, BackendPreference::Auto)?;
    let (mut dw, mut dh) = win.drawable_size();
    if dw <= 0 || dh <= 0 {
        dw = win_w as i32;
        dh = win_h as i32;
    }
    gpu.resize(dw as u32, dh as u32);
    let caps = gpu.caps().clone();
    println!(
        "[gizbox] live start: quality={:?} screen={}x{} backend={:?} renderer=\"{}\" version=\"{}\" entry={}",
        quality,
        dw,
        dh,
        caps.backend,
        caps.renderer_name,
        caps.version_name,
        opts.entry_path.display()
    );
    let mut renderer = GizboxRenderer::new_with_quality(&mut gpu, quality)?;

    // Pre-seed common CJK + Latin glyphs so opening RPG dialogs / trade counter never stalls on V30!
    let common_cjk = "小猎人避风湾木屋晴午暮色星夜探索海湾与商队老板对话砍伐椰子树开箱进屋出屋\
        建造背包菜单暂停继续冒险保存读取存档位切换昼暮夜静音恢复声音退出游戏\
        手动算账柜台随身金币声誉本次清单请自己估算或心算总价单价托盘已放硬币\
        你准备支付铜币银币取回清零重摆确认付款给少了会被嫌弃降声誉给多了会亏钱\
        方向键选硬币放上交互切时辰欢迎来到获得木材浆果鲜鱼贝壳麻绳栅栏篝火储物箱\
        灵狐伙伴小岛商人渔夫告示牌宝箱老周船刚靠岸0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz★☆¥×+-·:[]()▶!?.,，。！？";
    renderer.hud.preseed_text(&mut gpu, common_cjk, &[12.0, 14.0, 16.0, 20.0]);

    let lib = PrefabLibrary::load(&mut gpu, &mut renderer, &assets_dir, quality)?;
    let initial_scene = manifest
        .initial_scene
        .clone()
        .unwrap_or_else(|| "scenes/cove.json".into());
    let mut scene = load_scene_state(&pkg, &initial_scene, &lib, &mut gpu, &mut renderer, handheld)?;

    // Articulated Hero + Merchant rigs
    let hunter_rig = HumanoidRig::create_lod(&mut gpu, &renderer, HumanoidStyle::explorer(), "hunter", handheld)?;
    let merchant_rig = HumanoidRig::create_lod(&mut gpu, &renderer, HumanoidStyle::merchant(), "merchant", handheld)?;

    // Real glTF 2.0 Skinned Companion Fox (loaded from `.gbx` if present, else generated GLB!)
    let fox_glb_bytes = pkg
        .read_bytes("assets/models/island_fox.glb")
        .unwrap_or_else(|_| generate_island_fox_glb());
    let fox_model = SkinnedModel::from_glb_bytes(&fox_glb_bytes)?;
    let mut fox_skel = SkeletonInstance::new(&fox_model);
    let fox_gpu_mesh = renderer.upload_dynamic_mesh(&mut gpu, &fox_model.bind_pose_mesh(), "fox_skinned")?;
    let mut fox_verts: Vec<WorldVertex> = Vec::with_capacity(fox_model.vertices.len());
    let mut fox_pos = Vec3::new(
        scene.spec.player_spawn[0] - 1.5,
        scene.walkable_height_at(scene.spec.player_spawn[0] - 1.5, scene.spec.player_spawn[1] + 0.9),
        scene.spec.player_spawn[1] + 0.9,
    );
    let mut fox_yaw = 0.6f32;
    let mut fox_path: Vec<Vec2> = Vec::new();
    let mut fox_repath_cd = 0.0f32;

    let mut ring_mesh: Option<GpuMesh> = None;
    let mut ring_target_key: Option<(String, u64)> = None;

    let mut audio = if headless {
        AudioSystem::disabled()
    } else {
        AudioSystem::try_open(&win)
    };
    let mut ui = UiSystem::new();
    let save_store = SaveStore::new(&opts.save_dir);
    let script = ScriptRuntime::new(save_store.clone())?;
    let lua_src = pkg.read_text(&manifest.entry_script)?;
    script.load_script(&manifest.entry_script, &lua_src)?;

    let mut player_pos = Vec3::new(
        scene.spec.player_spawn[0],
        scene.walkable_height_at(scene.spec.player_spawn[0], scene.spec.player_spawn[1]),
        scene.spec.player_spawn[1],
    );
    let mut player_yaw = 0.65f32;
    let mut walk_phase = 0.0f32;
    let mut speed_blend = 0.0f32;
    let mut chop_timer = 0.0f32;
    let mut player_path: Vec<Vec2> = Vec::new();
    let mut time_mode: u8 = 0;
    let mut sim_time = 1.8f32;
    let mut zoom_close = false;
    let mut fade_alpha = 0.0f32;
    let mut rng_seq = 1i32;

    let mut puffs: Vec<SmokePuff> = Vec::with_capacity(96);
    let mut smoke_cd = 0.0f32;
    let mut flame_cd = 0.0f32;
    let mut dust_cd = 0.0f32;
    let mut step_sfx_cd = 0.0f32;

    let mut camera = IsoCamera::new(Vec3::new(2.2, 0.7, -0.4));
    camera.pitch = 64.0f32.to_radians();
    camera.distance = 34.0;
    camera.fov_y_deg = 34.0;

    script.set_snapshot(ScriptSnapshot {
        player_x: player_pos.x,
        player_y: player_pos.y,
        player_z: player_pos.z,
        player_yaw,
        scene_name: scene.spec.name.clone(),
        time_mode,
        prop_count: scene.world.prop_count(),
        visible_chunks: scene.chunk_draws.len(),
        fps: 30.0,
        ..Default::default()
    });
    script.call_init()?;

    let mut input_host = InputHost::new();
    let mut prev_kb_a = false;
    let mut prev_kb_b = false;
    let mut prev_kb_x = false;
    let mut prev_kb_y = false;
    let mut prev_kb_start = false;
    let mut prev_kb_select = false;
    let mut prev_kb_l1 = false;
    let mut prev_up = false;
    let mut prev_down = false;
    let mut prev_left = false;
    let mut prev_right = false;

    let mut quit_requested = false;
    let mut frame_count = 0u32;
    let mut fps_frames = 0u32;
    let mut fps_window_start = Instant::now();
    let mut cpu_ms_accum = 0.0f64;
    let mut last_tick = Instant::now();
    let mut active_draws: Vec<DrawItem> = Vec::with_capacity(128);
    let mut part_list: Vec<Particle> = Vec::with_capacity(96);

    let process_commands = |cmds: Vec<EngineCommand>,
                            scene: &mut SceneState,
                            gpu: &mut GfxDevice,
                            renderer: &mut GizboxRenderer,
                            ui: &mut UiSystem,
                            audio: &mut AudioSystem,
                            fox_skel: &mut SkeletonInstance,
                            player_pos: &mut Vec3,
                            fox_pos: &mut Vec3,
                            player_path: &mut Vec<Vec2>,
                            fox_path: &mut Vec<Vec2>,
                            time_mode: &mut u8,
                            puffs: &mut Vec<SmokePuff>,
                            fade_alpha: &mut f32,
                            quit_requested: &mut bool|
     -> Result<(), String> {
        for cmd in cmds {
            match cmd {
                EngineCommand::LoadScene { path, spawn } => {
                    scene.destroy_chunks(gpu, renderer);
                    *scene = load_scene_state(&pkg, &path, &lib, gpu, renderer, handheld)?;
                    let sp = spawn.unwrap_or(scene.spec.player_spawn);
                    let sy = scene.walkable_height_at(sp[0], sp[1]);
                    *player_pos = Vec3::new(sp[0], sy, sp[1]);
                    let fx = sp[0] - 1.2;
                    let fz = sp[1] + 0.8;
                    *fox_pos = Vec3::new(fx, scene.walkable_height_at(fx, fz), fz);
                    player_path.clear();
                    fox_path.clear();
                    *fade_alpha = 1.0;
                    audio.play_sfx("portal", 0.85);
                }
                EngineCommand::PlaceProp {
                    prefab,
                    x,
                    z,
                    yaw,
                    scale,
                    collider_radius,
                    hp,
                    interact_tag,
                    interact_label,
                } => {
                    scene.world.place_prop(
                        PropSpec {
                            prefab,
                            x,
                            z,
                            y_offset: 0.0,
                            yaw,
                            scale,
                            variant: 0,
                            collider_radius,
                            cutaway: false,
                            interact_tag,
                            interact_label,
                            hp,
                        },
                        &scene.hf,
                    );
                    scene.flush_dirty_chunks(gpu, renderer, &lib);
                }
                EngineCommand::RemoveProp { id } => {
                    let _ = scene.world.remove_prop(id);
                    scene.flush_dirty_chunks(gpu, renderer, &lib);
                }
                EngineCommand::DamageProp { id, damage } => {
                    let out = scene.world.damage_prop(id, damage);
                    if matches!(out, DamageOutcome::Destroyed { .. }) {
                        scene.flush_dirty_chunks(gpu, renderer, &lib);
                    }
                }
                EngineCommand::SetTimeMode(m) => *time_mode = m % 3,
                EngineCommand::SpawnParticles { kind, x, y, z, count } => {
                    let (col, additive) = match kind.as_str() {
                        "leaf" | "wood" => ([0.52, 0.78, 0.34], false),
                        "gold" | "spark" => ([1.0, 0.86, 0.32], true),
                        "fire" => ([1.0, 0.50, 0.12], true),
                        _ => ([0.92, 0.88, 0.78], false),
                    };
                    for i in 0..count {
                        let a = (i as f32 / count.max(1) as f32) * TAU;
                        puffs.push(SmokePuff {
                            pos: Vec3::new(x, y + 0.5, z),
                            vel: Vec3::new(a.cos() * 1.4, 2.2 + (i % 3) as f32 * 0.4, a.sin() * 1.4),
                            age: 0.0,
                            life: 0.75,
                            base_size: 0.24,
                            additive,
                            color: col,
                        });
                    }
                }
                EngineCommand::PlayCompanionAnim { clip, looping } => {
                    fox_skel.play(&fox_model, &clip, looping, 0.16);
                }
                EngineCommand::OpenDialog(d) => ui.open_dialog(d),
                EngineCommand::OpenMenu(m) => ui.open_menu(m),
                EngineCommand::OpenTrade(t) => ui.open_trade(t),
                EngineCommand::CloseUi => ui.close_overlay(),
                EngineCommand::SetHud(h) => ui.hud = h,
                EngineCommand::Toast { text, secs } => ui.toast(text, secs),
                EngineCommand::Popup { x, y, z, text, color } => {
                    ui.push_popup(Vec3::new(x, y, z), text, color);
                }
                EngineCommand::PlaySfx { name, volume } => audio.play_sfx(&name, volume),
                EngineCommand::PlaySfx3d { name, x, z, volume } => {
                    audio.play_sfx_3d(&name, x, z, volume);
                }
                EngineCommand::StartBgm { gain, theme } => audio.start_bgm_theme(&theme, gain),
                EngineCommand::RequestQuit => *quit_requested = true,
                _ => {}
            }
        }
        Ok(())
    };

    process_commands(
        script.drain_commands(),
        &mut scene,
        &mut gpu,
        &mut renderer,
        &mut ui,
        &mut audio,
        &mut fox_skel,
        &mut player_pos,
        &mut fox_pos,
        &mut player_path,
        &mut fox_path,
        &mut time_mode,
        &mut puffs,
        &mut fade_alpha,
        &mut quit_requested,
    )?;

    // Headless automated multi-shot regression harness (`--shot <dir>`)!
    if let Some(shot_dir) = opts.shot_dir.clone() {
        fs::create_dir_all(&shot_dir).map_err(|e| format!("create shot dir: {e}"))?;
        let shot_rt = gpu.create_render_target(&RenderTargetDesc {
            width: win_w,
            height: win_h,
            with_depth: true,
            sampler: SamplerDesc::linear_clamp(),
            label: "gizbox_shot_rt",
        })?;

        let capture = |name: &str,
                       gpu: &mut GfxDevice,
                       renderer: &mut GizboxRenderer,
                       scene: &SceneState,
                       ui: &UiSystem,
                       camera: &IsoCamera,
                       time_mode: u8,
                       sim_time: f32,
                       player_pos: Vec3,
                       player_yaw: f32,
                       fox_pos: Vec3,
                       fox_yaw: f32,
                       fox_skel: &SkeletonInstance,
                       fox_verts: &mut Vec<WorldVertex>,
                       ring_mesh: Option<(GpuMesh, Vec3)>|
         -> Result<(), String> {
            let lighting = lighting_for_mode(
                time_mode,
                &scene.spec.terrain_preset,
                scene.campfire_pos,
                scene.lantern_pos,
                player_pos,
                sim_time,
            );
            let aspect = win_w as f32 / win_h as f32;
            let vp = camera.view_proj(aspect);
            let frustum = Frustum::from_view_proj(vp);

            let mut draws = Vec::with_capacity(96);
            for coord in scene.world.visible_chunks(&frustum) {
                if let Some(list) = scene.chunk_draws.get(&coord) {
                    draws.extend_from_slice(list);
                }
            }
            if let Some(bp) = scene.boat_pos {
                let bm = Mat4::trs(bp + Vec3::new(0.0, 0.04, 0.0), 0.72, 0.0, 0.0, Vec3::ONE);
                draws.push(DrawItem::opaque(lib.boat_mesh, bm, MaterialKind::Planks, bp.y));
            }
            for h in &scene.hens {
                let hm = Mat4::trs(h.pos, h.yaw, 0.0, 0.0, Vec3::ONE);
                draws.push(DrawItem::opaque(lib.hen_mesh, hm, MaterialKind::Solid, h.pos.y));
            }
            hunter_rig.emit(
                &HumanoidPose {
                    pos: player_pos,
                    yaw: player_yaw,
                    walk_phase: 0.4,
                    speed_blend: 0.2,
                    chop_t: 0.0,
                    time: sim_time,
                    scale: 1.0,
                },
                &scene.hf,
                &mut draws,
            );
            if let Some(mp) = scene.merchant_pos {
                let mpose = HumanoidPose {
                    pos: mp,
                    yaw: 0.35,
                    walk_phase: 0.0,
                    speed_blend: 0.0,
                    chop_t: 0.0,
                    time: sim_time,
                    scale: 1.0,
                };
                if handheld {
                    merchant_rig.emit_static_idle(&mpose, &scene.hf, &mut draws);
                } else {
                    merchant_rig.emit(&mpose, &scene.hf, &mut draws);
                }
                let wm = billboard_model_matrix(
                    mp + Vec3::new(0.7, 1.9 + (sim_time * 2.2).sin() * 0.14, 0.0),
                    0.72,
                    0.72,
                    camera.yaw,
                );
                let mut wd = DrawItem::opaque(lib.billboard_mesh, wm, MaterialKind::Solid, mp.y);
                wd.albedo_tex = Some(lib.wisp_tex);
                wd.alpha_cutoff = 0.35;
                wd.double_sided = true;
                wd.emissive = [0.45, 0.92, 0.78];
                wd.emissive_strength = 0.75;
                draws.push(wd);
            }

            fox_skel.skin_into(&fox_model, fox_verts, handheld);
            renderer.update_mesh_vertices(gpu, fox_gpu_mesh, fox_verts);
            let fox_m = Mat4::trs(fox_pos, fox_yaw, 0.0, 0.0, Vec3::new(1.15, 1.15, 1.15));
            draws.push(DrawItem::opaque(fox_gpu_mesh, fox_m, MaterialKind::Solid, fox_pos.y));
            if let Some(head_sock) = fox_skel.socket_matrix(&fox_model, "head") {
                let cm = fox_m.mul(head_sock).mul(Mat4::translation(Vec3::new(0.0, 0.25, 0.06)));
                let mut cd = DrawItem::opaque(lib.charm_mesh, cm, MaterialKind::Solid, fox_pos.y);
                cd.emissive = [1.0, 0.85, 0.28];
                cd.emissive_strength = 1.8;
                draws.push(cd);
            }

            if let Some((rm, rp)) = ring_mesh {
                let mut rd = DrawItem::opaque(rm, Mat4::translation(rp), MaterialKind::Solid, rp.y);
                rd.cast_shadow = false;
                rd.emissive = [1.0, 0.88, 0.34];
                rd.emissive_strength = 1.6;
                draws.push(rd);
            }

            renderer.hud.begin();
            ui.draw(&mut renderer.hud, vp, player_pos, win_w, win_h);
            renderer.render_frame(
                gpu,
                Some(shot_rt),
                win_w,
                win_h,
                sim_time,
                camera,
                &lighting,
                &draws,
                &[],
            );
            gpu.commit();
            let out_ppm = shot_dir.join(format!("{name}.ppm"));
            gpu.save_target_ppm(shot_rt, win_w, win_h, &out_ppm)?;
            println!(
                "[gizbox] shot {} ({}x{}) draws={} tris={}",
                out_ppm.display(),
                win_w,
                win_h,
                renderer.last_draw_calls,
                renderer.last_triangles
            );
            Ok(())
        };

        fox_skel.play(&fox_model, "Walk", true, 0.0);
        fox_skel.update(&fox_model, 0.20, 8.0, handheld);
        let sample_ring = renderer.upload_mesh(
            &mut gpu,
            &build_ground_ring(&scene.hf, fox_pos.x, fox_pos.z, 0.65, 0.82, 20),
            "shot_ring",
        )?;

        camera.target = Vec3::new(2.2, 0.7, -0.4);
        camera.pitch = 64.0f32.to_radians();
        camera.distance = 34.0;
        ui.world_badges = vec![WorldBadge {
            world_pos: fox_pos + Vec3::new(0.0, 1.05, 0.0),
            text: "[A] 灵狐伙伴".into(),
            color: [1.0, 0.96, 0.78, 1.0],
            hp_ratio: None,
            highlighted: true,
        }];
        capture("01_cove_day", &mut gpu, &mut renderer, &scene, &ui, &camera, 0, sim_time, player_pos, player_yaw, fox_pos, fox_yaw, &fox_skel, &mut fox_verts, Some((sample_ring, fox_pos)))?;

        camera.target = (player_pos + fox_pos) * 0.5 + Vec3::new(0.0, 0.5, 0.0);
        camera.yaw = 0.38;
        camera.pitch = 46.0f32.to_radians();
        camera.distance = 12.5;
        capture("02_closeup_fox_ring", &mut gpu, &mut renderer, &scene, &ui, &camera, 0, sim_time, player_pos, player_yaw, fox_pos, fox_yaw, &fox_skel, &mut fox_verts, Some((sample_ring, fox_pos)))?;

        camera.target = Vec3::new(2.2, 0.7, -0.4);
        camera.yaw = 0.0;
        camera.pitch = 64.0f32.to_radians();
        camera.distance = 32.0;
        let _ = script.call_interact("npc", 0, "merchant", 5.55, -7.35);
        process_commands(script.drain_commands(), &mut scene, &mut gpu, &mut renderer, &mut ui, &mut audio, &mut fox_skel, &mut player_pos, &mut fox_pos, &mut player_path, &mut fox_path, &mut time_mode, &mut puffs, &mut fade_alpha, &mut quit_requested)?;
        ui.update(2.0, UiInput::default());
        capture("03_rpg_dialog", &mut gpu, &mut renderer, &scene, &ui, &camera, 0, sim_time, player_pos, player_yaw, fox_pos, fox_yaw, &fox_skel, &mut fox_verts, None)?;

        let evs = ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        for ev in &evs {
            let _ = script.call_ui_event(ev);
        }
        process_commands(script.drain_commands(), &mut scene, &mut gpu, &mut renderer, &mut ui, &mut audio, &mut fox_skel, &mut player_pos, &mut fox_pos, &mut player_path, &mut fox_path, &mut time_mode, &mut puffs, &mut fade_alpha, &mut quit_requested)?;
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        ui.update(0.016, UiInput { right: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        ui.update(0.016, UiInput { left: true, ..Default::default() });
        ui.update(0.016, UiInput { left: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        ui.update(0.016, UiInput { confirm: true, ..Default::default() });
        capture("04_arithmetic_trade", &mut gpu, &mut renderer, &scene, &ui, &camera, 0, sim_time, player_pos, player_yaw, fox_pos, fox_yaw, &fox_skel, &mut fox_verts, None)?;

        ui.close_overlay();
        let _ = script.call_menu_button();
        process_commands(script.drain_commands(), &mut scene, &mut gpu, &mut renderer, &mut ui, &mut audio, &mut fox_skel, &mut player_pos, &mut fox_pos, &mut player_path, &mut fox_path, &mut time_mode, &mut puffs, &mut fade_alpha, &mut quit_requested)?;
        capture("05_build_menu", &mut gpu, &mut renderer, &scene, &ui, &camera, 0, sim_time, player_pos, player_yaw, fox_pos, fox_yaw, &fox_skel, &mut fox_verts, None)?;

        ui.close_overlay();
        capture("06_cove_night", &mut gpu, &mut renderer, &scene, &ui, &camera, 2, sim_time, player_pos, player_yaw, fox_pos, fox_yaw, &fox_skel, &mut fox_verts, None)?;

        if pkg.exists("scenes/hut_interior.json") {
            process_commands(
                vec![EngineCommand::LoadScene {
                    path: "scenes/hut_interior.json".into(),
                    spawn: None,
                }],
                &mut scene, &mut gpu, &mut renderer, &mut ui, &mut audio, &mut fox_skel,
                &mut player_pos, &mut fox_pos, &mut player_path, &mut fox_path,
                &mut time_mode, &mut puffs, &mut fade_alpha, &mut quit_requested,
            )?;
            camera.target = Vec3::new(0.0, 0.5, -0.5);
            camera.yaw = 0.0;
            camera.pitch = 52.0f32.to_radians();
            camera.distance = 14.5;
            capture("07_cabin_interior", &mut gpu, &mut renderer, &scene, &ui, &camera, 0, sim_time, player_pos, player_yaw, fox_pos, fox_yaw, &fox_skel, &mut fox_verts, None)?;
        }

        renderer.destroy_mesh(&mut gpu, sample_ring);
        gpu.destroy_render_target(shot_rt);
        scene.destroy_chunks(&mut gpu, &renderer);
        renderer.destroy_mesh(&mut gpu, fox_gpu_mesh);
        renderer.destroy(&mut gpu);
        return Ok(());
    }

    // Interactive / Bench main loop!
    'main: loop {
        let frame_start = Instant::now();
        let raw_dt = frame_start.duration_since(last_tick).as_secs_f32();
        last_tick = frame_start;
        let dt = raw_dt.clamp(0.001, 0.05);
        sim_time += dt;
        if fade_alpha > 0.0 {
            fade_alpha = (fade_alpha - dt * 2.2).max(0.0);
        }

        let mut mouse_click: Option<(f32, f32)> = None;
        let mut mouse_pos = (0.0f32, 0.0f32);
        let mut scroll_delta = 0.0f32;
        while let Some(ev) = win.poll_event() {
            match ev {
                SdlEvent::Quit => break 'main,
                SdlEvent::WindowResized(_, _) => {
                    let (nw, nh) = win.drawable_size();
                    if nw > 0 && nh > 0 {
                        dw = nw;
                        dh = nh;
                        gpu.resize(dw as u32, dh as u32);
                    }
                }
                SdlEvent::MouseMotion { x, y, .. } => mouse_pos = (x as f32, y as f32),
                SdlEvent::MouseButtonDown { button: 1, x, y, .. } => {
                    mouse_click = Some((x as f32, y as f32));
                }
                SdlEvent::MouseWheel { y, .. } => scroll_delta += y as f32,
                _ => {}
            }
        }

        let now = win.now_seconds();
        let inp = input_host.read(&win, now);
        if inp.guide || (inp.mapped.down(Button::Start) && inp.mapped.down(Button::Select)) {
            break 'main;
        }

        let kb = win.keyboard_state();
        let kd = |sc: usize| kb.get(sc).copied().unwrap_or(0) != 0;

        let kb_a = kd(SCANCODE_E) || kd(SCANCODE_SPACE) || kd(SCANCODE_ENTER);
        let kb_b = kd(SCANCODE_BACKSPACE);
        let kb_x = kd(SCANCODE_I) || kd(SCANCODE_TAB);
        let kb_y = kd(SCANCODE_T);
        let kb_start = kd(SCANCODE_ESC);
        let kb_select = kd(SCANCODE_M);
        let kb_l1 = kd(SCANCODE_Z);

        let edge_a = inp.presses[Button::A as usize] || (kb_a && !prev_kb_a);
        let edge_b = inp.presses[Button::B as usize] || (kb_b && !prev_kb_b);
        let edge_x = inp.presses[Button::X as usize] || (kb_x && !prev_kb_x);
        let edge_y = inp.presses[Button::Y as usize] || (kb_y && !prev_kb_y);
        let edge_start = inp.presses[Button::Start as usize] || (kb_start && !prev_kb_start);
        let edge_select = inp.presses[Button::Select as usize] || (kb_select && !prev_kb_select);
        let edge_l1 = inp.presses[Button::L1 as usize] || (kb_l1 && !prev_kb_l1);
        let edge_r1 = inp.presses[Button::R1 as usize];

        let (lx, ly) = inp.mapped.sticks[0];
        let cur_up = inp.mapped.down(Button::Up) || ly < -0.55 || kd(SCANCODE_W) || kd(SCANCODE_UP);
        let cur_down = inp.mapped.down(Button::Down) || ly > 0.55 || kd(SCANCODE_S) || kd(SCANCODE_DOWN);
        let cur_left = inp.mapped.down(Button::Left) || lx < -0.55 || kd(SCANCODE_A) || kd(SCANCODE_LEFT);
        let cur_right = inp.mapped.down(Button::Right) || lx > 0.55 || kd(SCANCODE_D) || kd(SCANCODE_RIGHT);

        let edge_up = cur_up && !prev_up;
        let edge_down = cur_down && !prev_down;
        let edge_left = cur_left && !prev_left;
        let edge_right = cur_right && !prev_right;

        prev_kb_a = kb_a;
        prev_kb_b = kb_b;
        prev_kb_x = kb_x;
        prev_kb_y = kb_y;
        prev_kb_start = kb_start;
        prev_kb_select = kb_select;
        prev_kb_l1 = kb_l1;
        prev_up = cur_up;
        prev_down = cur_down;
        prev_left = cur_left;
        prev_right = cur_right;

        if edge_select {
            audio.toggle_mute(&win);
            ui.toast(if audio.is_muted() { "声音已静音" } else { "声音已恢复" }, 1.6);
        }

        if edge_l1 || edge_r1 {
            zoom_close = !zoom_close;
        }
        if scroll_delta.abs() > 0.01 {
            camera.distance = (camera.distance - scroll_delta * 2.0).clamp(12.0, 44.0);
        } else {
            let target_d = if scene.spec.terrain_preset == "interior" {
                14.5
            } else if zoom_close {
                17.5
            } else {
                34.0
            };
            let target_p = if scene.spec.terrain_preset == "interior" {
                52.0f32.to_radians()
            } else if zoom_close {
                48.0f32.to_radians()
            } else {
                64.0f32.to_radians()
            };
            camera.distance += (target_d - camera.distance) * (dt * 6.0).min(1.0);
            camera.pitch += (target_p - camera.pitch) * (dt * 6.0).min(1.0);
        }
        let mut orbit = 0.0f32;
        if kd(SCANCODE_Q) || inp.mapped.sticks[1].0 < -0.35 {
            orbit -= 1.0;
        }
        if kd(SCANCODE_R) || inp.mapped.sticks[1].0 > 0.35 {
            orbit += 1.0;
        }
        camera.yaw += orbit * dt * 1.25;

        let cur_w = dw as u32;
        let cur_h = dh as u32;
        let aspect = cur_w as f32 / cur_h.max(1) as f32;

        if edge_start && !ui.is_modal_open() {
            ui.open_pause(save_store.exists("slot1"));
            audio.play_sfx("ui_ok", 0.65);
        } else if ui.is_modal_open() {
            if edge_up || edge_down || edge_left || edge_right {
                audio.play_sfx("ui_move", 0.65);
            }
            if edge_a {
                audio.play_sfx("ui_ok", 0.75);
            } else if edge_b || edge_start {
                audio.play_sfx("ui_cancel", 0.70);
            }
            let ui_events = ui.update(
                dt,
                UiInput {
                    up: edge_up,
                    down: edge_down,
                    left: edge_left,
                    right: edge_right,
                    confirm: edge_a,
                    cancel: edge_b || edge_start,
                    mouse_x: mouse_pos.0,
                    mouse_y: mouse_pos.1,
                    mouse_clicked: mouse_click.is_some(),
                },
            );
            for ev in &ui_events {
                if let gizbox::ui::UiEvent::PauseAction { action_id } = ev {
                    match action_id.as_str() {
                        "toggle_time" => time_mode = (time_mode + 1) % 3,
                        "toggle_mute" => audio.toggle_mute(&win),
                        "quit" => quit_requested = true,
                        _ => {}
                    }
                }
                let _ = script.call_ui_event(ev);
            }
        } else {
            ui.update(dt, UiInput::default());
            if edge_y {
                time_mode = (time_mode + 1) % 3;
                audio.play_sfx("ui_move", 0.6);
            }
            if edge_x {
                audio.play_sfx("ui_ok", 0.7);
                let _ = script.call_menu_button();
            }

            if let Some((mx, my)) = mouse_click {
                let (lw, lh) = win.drawable_size();
                if let Some(hit) = camera.pick_terrain(mx, my, lw.max(1) as f32, lh.max(1) as f32, &scene.hf) {
                    player_path = scene.nav.find_path(
                        Vec2::new(player_pos.x, player_pos.z),
                        Vec2::new(hit.x, hit.z),
                    );
                }
            }

            let mut ix = lx;
            let mut iy = -ly;
            if inp.mapped.down(Button::Left) || kd(SCANCODE_A) || kd(SCANCODE_LEFT) { ix -= 1.0; }
            if inp.mapped.down(Button::Right) || kd(SCANCODE_D) || kd(SCANCODE_RIGHT) { ix += 1.0; }
            if inp.mapped.down(Button::Up) || kd(SCANCODE_W) || kd(SCANCODE_UP) { iy += 1.0; }
            if inp.mapped.down(Button::Down) || kd(SCANCODE_S) || kd(SCANCODE_DOWN) { iy -= 1.0; }
            let input_xy = Vec2::new(ix.clamp(-1.0, 1.0), iy.clamp(-1.0, 1.0));

            let mut move_dir = Vec3::ZERO;
            if input_xy.length() > 0.14 {
                player_path.clear();
                let (right, fwd) = camera.ground_axes();
                move_dir = (right * input_xy.x + fwd * input_xy.y).normalize();
            } else if let Some(&wp) = player_path.first() {
                let d = Vec3::new(wp.x - player_pos.x, 0.0, wp.y - player_pos.z);
                if d.length() < 0.35 {
                    player_path.remove(0);
                } else {
                    move_dir = d.normalize();
                }
            }

            if chop_timer > 0.0 {
                chop_timer = (chop_timer - dt).max(0.0);
            }
            let moving = move_dir.length() > 0.05 && chop_timer <= 0.01;
            speed_blend += ((if moving { 1.0 } else { 0.0 }) - speed_blend) * (dt * 11.0).min(1.0);
            if moving {
                let speed = 4.35;
                let nx = player_pos.x + move_dir.x * speed * dt;
                let nz = player_pos.z + move_dir.z * speed * dt;
                let target_yaw = move_dir.x.atan2(move_dir.z);
                let mut diff = target_yaw - player_yaw;
                while diff > std::f32::consts::PI { diff -= TAU; }
                while diff < -std::f32::consts::PI { diff += TAU; }
                player_yaw += diff * (dt * 12.0).min(1.0);

                let mut cx = nx.clamp(scene.hf.min_x + 1.5, scene.hf.max_x - 1.5);
                let mut cz = nz.clamp(scene.hf.min_z + 1.5, scene.hf.max_z - 1.5);
                let mut cols = scene.world.colliders();
                if let Some(mp) = scene.merchant_pos {
                    cols.push(gizbox::core::Collider2D { x: mp.x, z: mp.z, radius: 0.62 });
                }
                for col in &cols {
                    let dx = cx - col.x;
                    let dz = cz - col.z;
                    let min_d = col.radius + 0.36;
                    let d2 = dx * dx + dz * dz;
                    if d2 < min_d * min_d && d2 > 1e-6 {
                        let d = d2.sqrt();
                        cx = col.x + (dx / d) * min_d;
                        cz = col.z + (dz / d) * min_d;
                    }
                }
                let cy = scene.walkable_height_at(cx, cz);
                if cy >= -0.22 {
                    player_pos = Vec3::new(cx, cy, cz);
                }
                walk_phase += dt * 7.8;
                step_sfx_cd -= dt;
                if step_sfx_cd <= 0.0 {
                    step_sfx_cd = 0.38;
                    audio.play_sfx("step", 0.32);
                }
                dust_cd -= dt;
                if dust_cd <= 0.0 {
                    dust_cd = 0.14;
                    puffs.push(SmokePuff {
                        pos: player_pos + Vec3::new(0.0, 0.06, 0.0),
                        vel: Vec3::new(0.0, 0.35, 0.0),
                        age: 0.0,
                        life: 0.45,
                        base_size: 0.16,
                        additive: false,
                        color: [0.85, 0.78, 0.62],
                    });
                }
            }

            for tev in scene.triggers.update(player_pos.x, player_pos.z) {
                match tev {
                    TriggerEvent::Entered(id) => { let _ = script.call_trigger(&id, true); }
                    TriggerEvent::Exited(id) => { let _ = script.call_trigger(&id, false); }
                }
            }

            let mut nearest: Option<(InteractTarget, f32)> = None;
            if let Some(portal) = scene.triggers.nearest_portal(player_pos.x, player_pos.z) {
                let d = (portal.x - player_pos.x).hypot(portal.z - player_pos.z);
                nearest = Some((
                    InteractTarget {
                        kind: "portal".into(),
                        id: 0,
                        tag: portal.id.clone(),
                        label: portal.label.clone().unwrap_or_else(|| "进入".into()),
                        x: portal.x,
                        y: scene.walkable_height_at(portal.x, portal.z),
                        z: portal.z,
                        hp_ratio: None,
                    },
                    d,
                ));
            }
            if let Some(mp) = scene.merchant_pos {
                let d = (mp.x - player_pos.x).hypot(mp.z - player_pos.z);
                if d < 2.6 && nearest.as_ref().is_none_or(|(_, bd)| d < *bd) {
                    nearest = Some((
                        InteractTarget {
                            kind: "npc".into(),
                            id: 1,
                            tag: "merchant".into(),
                            label: "商队老板 · 交易".into(),
                            x: mp.x,
                            y: mp.y,
                            z: mp.z,
                            hp_ratio: None,
                        },
                        d,
                    ));
                }
            }
            if let Some((prop, d)) = scene.world.nearest_interactable(player_pos.x, player_pos.z, 2.55) {
                if nearest.as_ref().is_none_or(|(_, bd)| d < *bd) {
                    let tag = prop.spec.interact_tag.clone().unwrap_or_else(|| prop.spec.prefab.clone());
                    let label = prop.spec.interact_label.clone().unwrap_or_else(|| tag.clone());
                    let hp_ratio = if prop.max_hp > 0 { Some(prop.hp as f32 / prop.max_hp as f32) } else { None };
                    nearest = Some((
                        InteractTarget {
                            kind: "prop".into(),
                            id: prop.id,
                            tag,
                            label,
                            x: prop.spec.x,
                            y: prop.world_y,
                            z: prop.spec.z,
                            hp_ratio,
                        },
                        d,
                    ));
                }
            }
            let fox_d = (fox_pos.x - player_pos.x).hypot(fox_pos.z - player_pos.z);
            if fox_d < 2.1 && nearest.is_none() {
                nearest = Some((
                    InteractTarget {
                        kind: "companion".into(),
                        id: 2,
                        tag: "fox".into(),
                        label: "抚摸灵狐伙伴".into(),
                        x: fox_pos.x,
                        y: fox_pos.y,
                        z: fox_pos.z,
                        hp_ratio: None,
                    },
                    fox_d,
                ));
            }

            ui.world_badges.clear();
            if let Some((ref tgt, _)) = nearest {
                let key = (tgt.kind.clone(), tgt.id);
                if ring_target_key.as_ref() != Some(&key) {
                    if let Some(old) = ring_mesh.take() {
                        renderer.destroy_mesh(&mut gpu, old);
                    }
                    if let Ok(m) = renderer.upload_mesh(
                        &mut gpu,
                        &build_ground_ring(&scene.hf, tgt.x, tgt.z, 0.72, 0.90, 20),
                        "interact_ring",
                    ) {
                        ring_mesh = Some(m);
                        ring_target_key = Some(key);
                    }
                }
                ui.world_badges.push(WorldBadge {
                    world_pos: Vec3::new(tgt.x, tgt.y + 1.55, tgt.z),
                    text: format!("[A] {}", tgt.label),
                    color: [1.0, 0.97, 0.78, 1.0],
                    hp_ratio: tgt.hp_ratio,
                    highlighted: true,
                });

                if edge_a {
                    if tgt.kind == "prop" && (tgt.tag == "palm" || tgt.tag == "log_pile" || tgt.tag == "tree") {
                        chop_timer = 0.36;
                    }
                    let _ = script.call_interact(&tgt.kind, tgt.id, &tgt.tag, tgt.x, tgt.z);
                }
            } else {
                if let Some(old) = ring_mesh.take() {
                    renderer.destroy_mesh(&mut gpu, old);
                }
                ring_target_key = None;
                if edge_a {
                    chop_timer = 0.36;
                    audio.play_sfx("chop", 0.55);
                }
            }

            if let Some(mp) = scene.merchant_pos {
                if nearest.as_ref().is_none_or(|(t, _)| t.tag != "merchant") {
                    ui.world_badges.push(WorldBadge {
                        world_pos: mp + Vec3::new(0.0, 2.05, 0.0),
                        text: "商队老板".into(),
                        color: [0.95, 0.92, 0.78, 0.90],
                        hp_ratio: None,
                        highlighted: false,
                    });
                }
            }
        }

        // Companion Fox A* Follow + Skeletal Animation Update
        fox_repath_cd -= dt;
        let fox_to_player = (player_pos.x - fox_pos.x).hypot(player_pos.z - fox_pos.z);
        if fox_to_player > 3.2 && fox_repath_cd <= 0.0 {
            fox_repath_cd = 0.65;
            let goal = Vec2::new(player_pos.x - 1.3, player_pos.z + 1.1);
            fox_path = scene.nav.find_path(Vec2::new(fox_pos.x, fox_pos.z), goal);
        }
        let mut fox_moving = false;
        if let Some(&wp) = fox_path.first() {
            let d = Vec3::new(wp.x - fox_pos.x, 0.0, wp.y - fox_pos.z);
            if d.length() < 0.45 || fox_to_player < 2.2 {
                fox_path.remove(0);
            } else {
                let dir = d.normalize();
                fox_pos.x += dir.x * 3.5 * dt;
                fox_pos.z += dir.z * 3.5 * dt;
                fox_pos.y = scene.walkable_height_at(fox_pos.x, fox_pos.z);
                fox_yaw = dir.x.atan2(dir.z);
                fox_moving = true;
            }
        }
        if fox_moving {
            fox_skel.play(&fox_model, "Walk", true, 0.14);
        } else if fox_skel.current_clip == fox_model.clip_by_name.get("Walk").copied().unwrap_or(99) {
            fox_skel.play(&fox_model, "Idle", true, 0.18);
        }
        let fox_cam_dist = (fox_pos - camera.eye()).length();
        if fox_skel.update(&fox_model, dt, fox_cam_dist, handheld) {
            fox_skel.skin_into(&fox_model, &mut fox_verts, handheld);
            renderer.update_mesh_vertices(&mut gpu, fox_gpu_mesh, &fox_verts);
        }

        // Roaming Hens A* navigation
        for (hi, h) in scene.hens.iter_mut().enumerate() {
            h.bob_phase += dt * 7.0;
            if let Some(&wp) = h.path.first() {
                let d = Vec2::new(wp.x - h.pos.x, wp.y - h.pos.z);
                if d.length() < 0.35 {
                    h.path.remove(0);
                } else {
                    let dir = d.normalize_or_zero();
                    h.pos.x += dir.x * 1.15 * dt;
                    h.pos.z += dir.y * 1.15 * dt;
                    h.pos.y = scene.hf.height_at(h.pos.x, h.pos.z);
                    h.yaw = dir.x.atan2(dir.y);
                }
            } else {
                h.wait -= dt;
                if h.wait <= 0.0 {
                    rng_seq = rng_seq.wrapping_add(1);
                    let ang = hash2(rng_seq + hi as i32 * 13, 31) * TAU;
                    let r = 1.2 + hash2(rng_seq, 77) * 2.8;
                    let gx = h.home.x + ang.cos() * r;
                    let gz = h.home.y + ang.sin() * r;
                    h.path = scene.nav.find_path(Vec2::new(h.pos.x, h.pos.z), Vec2::new(gx, gz));
                    h.wait = 1.8 + hash2(rng_seq, 53) * 2.5;
                }
            }
        }

        // Campfire smoke & sparks
        smoke_cd -= dt;
        if smoke_cd <= 0.0 {
            smoke_cd = 0.22;
            rng_seq = rng_seq.wrapping_add(1);
            let jx = (hash2(rng_seq, 11) - 0.5) * 0.24;
            let jz = (hash2(rng_seq, 23) - 0.5) * 0.24;
            puffs.push(SmokePuff {
                pos: scene.campfire_pos + Vec3::new(jx, 0.58, jz),
                vel: Vec3::new(0.24, 0.95, -0.15),
                age: 0.0,
                life: 2.2,
                base_size: 0.26,
                additive: false,
                color: [0.88, 0.86, 0.82],
            });
        }
        flame_cd -= dt;
        if flame_cd <= 0.0 {
            flame_cd = 0.08;
            rng_seq = rng_seq.wrapping_add(1);
            let jx = (hash2(rng_seq, 41) - 0.5) * 0.28;
            let jz = (hash2(rng_seq, 59) - 0.5) * 0.28;
            puffs.push(SmokePuff {
                pos: scene.campfire_pos + Vec3::new(jx, 0.24, jz),
                vel: Vec3::new(0.0, 1.45, 0.0),
                age: 0.0,
                life: 0.42,
                base_size: 0.25,
                additive: true,
                color: [1.0, 0.58, 0.14],
            });
        }
        for p in &mut puffs {
            p.age += dt;
            p.pos += p.vel * dt;
        }
        puffs.retain(|p| p.age < p.life);

        // Lua tick & command drain
        scene.world.tick(dt);
        script.set_snapshot(ScriptSnapshot {
            player_x: player_pos.x,
            player_y: player_pos.y,
            player_z: player_pos.z,
            player_yaw,
            scene_name: scene.spec.name.clone(),
            time_mode,
            prop_count: scene.world.prop_count(),
            visible_chunks: scene.chunk_draws.len(),
            fps: ui.last_fps,
            ..Default::default()
        });
        let _ = script.call_update(dt);
        process_commands(
            script.drain_commands(),
            &mut scene,
            &mut gpu,
            &mut renderer,
            &mut ui,
            &mut audio,
            &mut fox_skel,
            &mut player_pos,
            &mut fox_pos,
            &mut player_path,
            &mut fox_path,
            &mut time_mode,
            &mut puffs,
            &mut fade_alpha,
            &mut quit_requested,
        )?;
        if quit_requested {
            break 'main;
        }

        // Audio ambience + pump
        let fire_dist = (player_pos.x - scene.campfire_pos.x).hypot(player_pos.z - scene.campfire_pos.z);
        let fire_prox = (1.0 - fire_dist / 14.0).clamp(0.0, 1.0);
        let surf_prox = if scene.spec.terrain_preset == "island_cove" {
            (1.0 - ((player_pos.x + 3.0).abs() / 16.0)).clamp(0.15, 1.0)
        } else {
            0.05
        };
        let night_factor = if time_mode == 2 { 1.0 } else if time_mode == 1 { 0.4 } else { 0.0 };
        audio.set_listener(player_pos.x, player_pos.z, fire_prox, surf_prox, night_factor);
        audio.pump(&win, dt);

        // Camera smooth follow + frustum culling
        let desired_target = if scene.spec.terrain_preset == "interior" {
            Vec3::new(player_pos.x * 0.4, 0.5, player_pos.z * 0.4 - 0.5)
        } else if zoom_close || camera.distance < 24.0 {
            Vec3::new(player_pos.x, player_pos.y + 0.65, player_pos.z)
        } else {
            Vec3::new(player_pos.x * 0.55 + 1.6, 0.7, player_pos.z * 0.55 - 1.2)
        };
        camera.target = camera.target.lerp(desired_target, (dt * 5.5).min(1.0));
        let vp = camera.view_proj(aspect);
        let frustum = Frustum::from_view_proj(vp);

        active_draws.clear();
        for coord in scene.world.visible_chunks(&frustum) {
            if let Some(list) = scene.chunk_draws.get(&coord) {
                active_draws.extend_from_slice(list);
            }
        }
        if let Some(bp) = scene.boat_pos {
            let bob = (sim_time * 1.4).sin() * 0.045;
            let bm = Mat4::trs(bp + Vec3::new(0.0, bob, 0.0), 0.72 + (sim_time * 0.7).sin() * 0.04, 0.0, 0.0, Vec3::ONE);
            active_draws.push(DrawItem::opaque(lib.boat_mesh, bm, MaterialKind::Planks, bp.y));
        }
        for h in &scene.hens {
            let hm = Mat4::trs(h.pos + Vec3::new(0.0, h.bob_phase.sin().abs() * 0.04, 0.0), h.yaw, 0.0, 0.0, Vec3::ONE);
            active_draws.push(DrawItem::opaque(lib.hen_mesh, hm, MaterialKind::Solid, h.pos.y));
        }

        hunter_rig.emit(
            &HumanoidPose {
                pos: player_pos,
                yaw: player_yaw,
                walk_phase,
                speed_blend,
                chop_t: if chop_timer > 0.0 { 1.0 - chop_timer / 0.36 } else { 0.0 },
                time: sim_time,
                scale: 1.0,
            },
            &scene.hf,
            &mut active_draws,
        );
        if let Some(mp) = scene.merchant_pos {
            let mpose = HumanoidPose {
                pos: mp,
                yaw: 0.35,
                walk_phase: 0.0,
                speed_blend: 0.0,
                chop_t: 0.0,
                time: sim_time,
                scale: 1.0,
            };
            if handheld {
                merchant_rig.emit_static_idle(&mpose, &scene.hf, &mut active_draws);
            } else {
                merchant_rig.emit(&mpose, &scene.hf, &mut active_draws);
            }
            let wm = billboard_model_matrix(
                mp + Vec3::new(0.75, 1.9 + (sim_time * 2.4).sin() * 0.14, 0.0),
                0.70,
                0.70,
                camera.yaw,
            );
            let mut wd = DrawItem::opaque(lib.billboard_mesh, wm, MaterialKind::Solid, mp.y);
            wd.albedo_tex = Some(lib.wisp_tex);
            wd.alpha_cutoff = 0.35;
            wd.double_sided = true;
            wd.emissive = [0.45, 0.92, 0.78];
            wd.emissive_strength = 0.75;
            active_draws.push(wd);
        }

        let fox_m = Mat4::trs(fox_pos, fox_yaw, 0.0, 0.0, Vec3::new(1.15, 1.15, 1.15));
        active_draws.push(DrawItem::opaque(fox_gpu_mesh, fox_m, MaterialKind::Solid, fox_pos.y));
        if let Some(head_sock) = fox_skel.socket_matrix(&fox_model, "head") {
            let cm = fox_m.mul(head_sock).mul(Mat4::translation(Vec3::new(0.0, 0.25, 0.06)));
            let mut cd = DrawItem::opaque(lib.charm_mesh, cm, MaterialKind::Solid, fox_pos.y);
            cd.emissive = [1.0, 0.85, 0.28];
            cd.emissive_strength = 1.8;
            active_draws.push(cd);
        }

        if let Some(rm) = ring_mesh {
            if let Some(b) = ui.world_badges.first() {
                let pulse = 1.0 + (sim_time * 5.0).sin() * 0.06;
                let rx = b.world_pos.x;
                let rz = b.world_pos.z;
                let ry = scene.hf.height_at(rx, rz);
                let mut rd = DrawItem::opaque(
                    rm,
                    Mat4::trs(Vec3::new(rx, ry, rz), 0.0, 0.0, 0.0, Vec3::new(pulse, 1.0, pulse)),
                    MaterialKind::Solid,
                    ry,
                );
                rd.cast_shadow = false;
                rd.emissive = [1.0, 0.88, 0.34];
                rd.emissive_strength = 1.5;
                active_draws.push(rd);
            }
        }

        ui.minimap_dots.clear();
        ui.minimap_dots.push(MinimapDot {
            x: fox_pos.x,
            z: fox_pos.z,
            color: [1.0, 0.65, 0.25, 0.95],
            radius: 2.2,
        });
        if let Some(mp) = scene.merchant_pos {
            ui.minimap_dots.push(MinimapDot {
                x: mp.x,
                z: mp.z,
                color: [0.35, 0.95, 0.72, 1.0],
                radius: 2.8,
            });
        }
        for portal in scene.triggers.portals() {
            ui.minimap_dots.push(MinimapDot {
                x: portal.x,
                z: portal.z,
                color: [0.55, 0.80, 1.0, 1.0],
                radius: 2.8,
            });
        }

        part_list.clear();
        for p in &puffs {
            let u = (p.age / p.life).clamp(0.0, 1.0);
            let alpha = (1.0 - u) * (u * 5.0).min(1.0) * if p.additive { 0.85 } else { 0.42 };
            part_list.push(Particle {
                pos: p.pos,
                size: p.base_size * (0.7 + u * 1.1),
                color: [p.color[0], p.color[1], p.color[2], alpha],
                additive: p.additive,
            });
        }

        let lighting = lighting_for_mode(
            time_mode,
            &scene.spec.terrain_preset,
            scene.campfire_pos,
            scene.lantern_pos,
            player_pos,
            sim_time,
        );

        renderer.hud.begin();
        ui.draw(&mut renderer.hud, vp, player_pos, cur_w, cur_h);
        if fade_alpha > 0.01 {
            renderer.hud.rect(0.0, 0.0, cur_w as f32, cur_h as f32, [0.02, 0.05, 0.06, fade_alpha]);
        }

        let cpu_before = Instant::now();
        renderer.render_frame(
            &mut gpu,
            None,
            cur_w,
            cur_h,
            sim_time,
            &camera,
            &lighting,
            &active_draws,
            &part_list,
        );
        gpu.commit();
        cpu_ms_accum += cpu_before.elapsed().as_secs_f64() * 1000.0;
        win.swap();

        frame_count += 1;
        fps_frames += 1;
        let elapsed = fps_window_start.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let fps = fps_frames as f32 / elapsed.as_secs_f32();
            let avg_ms = elapsed.as_secs_f64() * 1000.0 / fps_frames as f64;
            let avg_cpu = cpu_ms_accum / fps_frames as f64;
            ui.last_fps = fps;
            ui.last_draws = renderer.last_draw_calls;
            ui.last_tris = renderer.last_triangles;
            let log_fps = opts.fps_log
                || opts.bench_frames.is_some()
                || env::var("GIZBOX_FPS_LOG").is_ok()
                || (handheld && frame_count <= 240);
            if log_fps {
                eprintln!(
                    "[gizbox] {:.1} FPS ({:.1} ms | cpu={:.1} ms) | draws={} | tris={} | chunks={} | scene={}",
                    fps,
                    avg_ms,
                    avg_cpu,
                    renderer.last_draw_calls,
                    renderer.last_triangles,
                    scene.chunk_draws.len(),
                    scene.spec.name
                );
            }
            fps_frames = 0;
            cpu_ms_accum = 0.0;
            fps_window_start = Instant::now();
        }

        if let Some(limit) = opts.bench_frames {
            if frame_count >= limit {
                break 'main;
            }
        }
    }

    if let Some(rm) = ring_mesh {
        renderer.destroy_mesh(&mut gpu, rm);
    }
    scene.destroy_chunks(&mut gpu, &renderer);
    renderer.destroy_mesh(&mut gpu, fox_gpu_mesh);
    renderer.destroy(&mut gpu);
    Ok(())
}
