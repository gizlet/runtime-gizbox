//! Generic v0.3 Scripted Game Runtime (`mode = "scripted"` in `game.json`).
//!
//! Hosts ANY multi-genre `.gbx` game authored purely in JSON + Lua 5.4:
//! - Co-op Puzzle Adventures (2 physical gamepads OR single-handheld dual-stick co-op!)
//! - Torchlight / Diablo Dungeon ARPGs (melee arcs, spells, glowing loot pillars, Boss fights)
//! - Top-Down Twin-Stick Shooters (360° aim, soft auto-aim, projectiles, cover collision, waves)
//!
//! All combat math, projectile physics, collision sliding, built-in character cast rendering,
//! and VFX batching run in native Rust to stay locked at 30.0 FPS on R36S V30 Mali-G31!

use std::collections::HashMap;
use std::env;
use std::f32::consts::{PI, TAU};
use std::fs;
use std::time::{Duration, Instant};

use gizbox::anim::{generate_island_fox_glb, SkeletonInstance, SkinnedModel};
use gizbox::audio::AudioSystem;
use gizbox::core::{hash2, Frustum, GbxPackage, Heightfield, IsoCamera, Mat4, MeshData, Vec2, Vec3, WorldVertex};
use gizbox::gfx::{BackendPreference, GfxDevice, RenderTargetDesc, SamplerDesc, TextureId};
use gizbox::host::input::{Button, InputHost};
use gizbox::host::sdl::{
    SdlEvent, WindowConfig, SCANCODE_A, SCANCODE_D, SCANCODE_DOWN, SCANCODE_E, SCANCODE_I,
    SCANCODE_J, SCANCODE_K, SCANCODE_L, SCANCODE_LEFT, SCANCODE_LSHIFT, SCANCODE_M, SCANCODE_O,
    SCANCODE_Q, SCANCODE_RIGHT, SCANCODE_S, SCANCODE_SPACE, SCANCODE_T, SCANCODE_U, SCANCODE_UP,
    SCANCODE_W,
};
use gizbox::render::{
    DrawItem, GizboxRenderer, GpuMesh, LightingState, MaterialKind, Particle, PointLight, QualityProfile,
};
use gizbox::script::{
    ActorSnap, EngineCommand, PlayerInputSnap, PropSnap, SaveStore, ScriptRuntime, ScriptSnapshot,
};
use gizbox::ui::{MinimapDot, UiInput, UiSystem, WorldBadge};
use gizbox::world::{ChunkCoord, ChunkedWorld, NavGrid, PropSpec, TriggerSystem, WorldSpec};
use gizbox::{BodyScale, CastRegistry, HumanoidPose, HumanoidRig, WeaponKind};

use crate::prefabs::{bake_chunk_draws, build_terrain_preset, PackageAssetDir, PrefabLibrary};
use crate::runtime::RunOptions;

const SCANCODE_ENTER: usize = 40;
const SCANCODE_ESC: usize = 41;
const SCANCODE_BACKSPACE: usize = 42;
const SCANCODE_TAB: usize = 43;

struct FxPuff {
    pos: Vec3,
    vel: Vec3,
    age: f32,
    life: f32,
    base_size: f32,
    additive: bool,
    color: [f32; 3],
}

struct RuntimeActor {
    id: u64,
    model: String,
    team: String,
    tag: String,
    pos: Vec3,
    y_offset: f32,
    yaw: f32,
    scale: f32,
    scale_xyz: [f32; 3],
    hp: f32,
    max_hp: f32,
    radius: f32,
    weapon: String,
    color: [f32; 3],
    label: Option<String>,
    show_hp: bool,
    fast_lod: bool,
    walk_phase: f32,
    speed_blend: f32,
    swing_t: f32,
    flash_t: f32,
    knock_vel: Vec2,
    alive: bool,
}

struct Projectile {
    owner: u64,
    team: String,
    tag: String,
    pos: Vec3,
    vx: f32,
    vz: f32,
    radius: f32,
    damage: f32,
    life: f32,
    color: [f32; 3],
    scale: f32,
    pierce: bool,
    explosive_radius: f32,
    hit_ids: Vec<u64>,
}

struct FrameBeam {
    p0: Vec3,
    p1: Vec3,
    color: [f32; 3],
    width: f32,
}

struct FrameRing {
    x: f32,
    z: f32,
    radius: f32,
    color: [f32; 3],
}

struct FrameTile {
    x: f32,
    z: f32,
    size: f32,
    color: [f32; 3],
}

struct FrameLootBeam {
    x: f32,
    z: f32,
    color: [f32; 3],
    height: f32,
}

enum CustomUiDraw {
    Rect { x: f32, y: f32, w: f32, h: f32, color: [f32; 4] },
    Panel { x: f32, y: f32, w: f32, h: f32, bg: [f32; 4], border: [f32; 4], border_w: f32 },
    Text { x: f32, y: f32, size: f32, text: String, color: [f32; 4], centered: bool },
    Image { path: String, x: f32, y: f32, w: f32, h: f32, alpha: f32 },
}

/// P1 Dynamic FX Batcher: collapses dozens of tiles, rings, beams, loot pillars & projectiles
/// into 1 GPU draw call per unique emissive color bucket (zero per-frame GPU buffer allocs!).
const FX_POOL_BUCKETS: usize = 8;
const FX_BUCKET_MAX_VERTS: usize = 3072;
const FX_BUCKET_MAX_INDICES: usize = 9216;

struct FxBucket {
    key: ([u8; 3], bool),
    color: [f32; 3],
    emissive_strength: f32,
    double_sided: bool,
    verts: Vec<WorldVertex>,
    indices: Vec<u32>,
}

struct DynamicFxPool {
    meshes: Vec<GpuMesh>,
    buckets: Vec<FxBucket>,
}

impl DynamicFxPool {
    fn new(gpu: &mut GfxDevice, renderer: &GizboxRenderer) -> Result<Self, String> {
        let mut meshes = Vec::with_capacity(FX_POOL_BUCKETS);
        for i in 0..FX_POOL_BUCKETS {
            meshes.push(renderer.create_stream_mesh(
                gpu,
                FX_BUCKET_MAX_VERTS,
                FX_BUCKET_MAX_INDICES,
                &format!("fx_batch_{i}"),
            )?);
        }
        Ok(Self {
            meshes,
            buckets: Vec::with_capacity(FX_POOL_BUCKETS),
        })
    }

    fn begin_frame(&mut self) {
        self.buckets.clear();
    }

    fn push_mesh(
        &mut self,
        src: &MeshData,
        xform: Mat4,
        color: [f32; 3],
        emissive_strength: f32,
        double_sided: bool,
    ) -> bool {
        let qk = (
            [
                (color[0].clamp(0.0, 1.0) * 12.0).round() as u8,
                (color[1].clamp(0.0, 1.0) * 12.0).round() as u8,
                (color[2].clamp(0.0, 1.0) * 12.0).round() as u8,
            ],
            double_sided,
        );
        let idx = if let Some(pos) = self.buckets.iter().position(|b| b.key == qk) {
            pos
        } else if self.buckets.len() < FX_POOL_BUCKETS {
            self.buckets.push(FxBucket {
                key: qk,
                color,
                emissive_strength,
                double_sided,
                verts: Vec::with_capacity(256),
                indices: Vec::with_capacity(512),
            });
            self.buckets.len() - 1
        } else {
            return false;
        };
        let b = &mut self.buckets[idx];
        if b.verts.len() + src.vertices.len() > FX_BUCKET_MAX_VERTS
            || b.indices.len() + src.indices.len() > FX_BUCKET_MAX_INDICES
        {
            return false;
        }
        b.emissive_strength = b.emissive_strength.max(emissive_strength);
        let origin = xform.transform_point(Vec3::ZERO);
        let base = b.verts.len() as u32;
        for v in &src.vertices {
            let p = xform.transform_point(Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
            let n = (xform.transform_point(Vec3::new(v.normal[0], v.normal[1], v.normal[2])) - origin).normalize();
            b.verts.push(WorldVertex {
                pos: p.to_array(),
                normal: n.to_array(),
                uv: v.uv,
                color: v.color,
            });
        }
        for &ix in &src.indices {
            b.indices.push(base + ix);
        }
        true
    }

    fn flush(&mut self, gpu: &mut GfxDevice, renderer: &GizboxRenderer, out: &mut Vec<DrawItem>) {
        for (i, b) in self.buckets.iter().enumerate() {
            if b.indices.is_empty() {
                continue;
            }
            let gm = &mut self.meshes[i];
            renderer.update_stream_mesh(gpu, gm, &b.verts, &b.indices);
            let mut d = DrawItem::opaque(*gm, Mat4::IDENTITY, MaterialKind::Solid, 0.0);
            d.tint = [b.color[0], b.color[1], b.color[2], 1.0];
            d.emissive = b.color;
            d.emissive_strength = b.emissive_strength;
            d.double_sided = b.double_sided;
            d.cast_shadow = false;
            out.push(d);
        }
    }

    fn destroy(&mut self, gpu: &mut GfxDevice, renderer: &GizboxRenderer) {
        for gm in self.meshes.drain(..) {
            renderer.destroy_mesh(gpu, gm);
        }
    }
}

fn is_custom_gltf_path(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".glb") || l.ends_with(".gltf")
}

struct ScriptScene {
    spec: WorldSpec,
    hf: Heightfield,
    world: ChunkedWorld,
    nav: NavGrid,
    _triggers: TriggerSystem,
    chunk_draws: HashMap<ChunkCoord, Vec<DrawItem>>,
    torch_positions: Vec<Vec3>,
}

impl ScriptScene {
    fn walkable_height_at(&self, x: f32, z: f32) -> f32 {
        let ty = self.hf.height_at(x, z);
        if let Some(by) = self.world.bridge_height_at(x, z) {
            return ty.max(by);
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
        let cols = self.world.colliders();
        self.nav.rebuild_obstacles(&cols, 0.30);
    }
}

fn load_script_scene(
    pkg: &GbxPackage,
    pkg_root: &std::path::Path,
    scene_rel: &str,
    lib: &mut PrefabLibrary,
    gpu: &mut GfxDevice,
    renderer: &mut GizboxRenderer,
    handheld: bool,
) -> Result<ScriptScene, String> {
    let raw = pkg.read_text(scene_rel)?;
    let spec: WorldSpec =
        serde_json::from_str(&raw).map_err(|e| format!("invalid scene {scene_rel}: {e}"))?;

    let (mut hf, _tv_u, _ti_u, wv, wi) = build_terrain_preset(&spec, handheld);
    let mut world = ChunkedWorld::new(spec.chunk_size);
    let mut torch_positions = Vec::new();
    for p in &spec.props {
        if is_custom_gltf_path(&p.prefab) {
            let _ = lib.ensure_custom_gltf(gpu, renderer, pkg_root, &p.prefab);
        }
        let ao_r = (p.collider_radius * 1.45).max(0.65);
        hf.stamp_contact_ao(p.x, p.z, ao_r, 0.38);
        if p.prefab == "torch_sconce" || p.prefab == "campfire" || p.prefab == "paper_lantern" {
            torch_positions.push(Vec3::new(p.x, hf.height_at(p.x, p.z) + 1.65, p.z));
        }
        world.place_prop(p.clone(), &hf);
    }

    let (tv, ti) = gizbox::meshes::build_terrain_mesh(&hf);
    renderer.set_terrain(gpu, &tv, &ti, &wv, &wi, hf.water_level)?;
    let nav = NavGrid::from_heightfield(&hf, 0.70, -0.10, 0.72);
    let triggers = TriggerSystem::new(spec.triggers.clone(), spec.portals.clone());
    let mut st = ScriptScene {
        spec,
        hf,
        world,
        nav,
        _triggers: triggers,
        chunk_draws: HashMap::new(),
        torch_positions,
    };
    st.flush_dirty_chunks(gpu, renderer, lib);
    Ok(st)
}

fn lighting_for_preset(
    preset: &str,
    time_mode: u8,
    torches: &[Vec3],
    light_overrides: &[Option<PointLight>; 2],
    focus_pos: Vec3,
    t: f32,
) -> LightingState {
    let flick = 1.0 + (t * 8.1).sin() * 0.09 + (t * 16.3).cos() * 0.05;
    let mut l = match preset {
        "dungeon" => {
            let mut d = LightingState::campfire_night();
            d.sun_dir = Vec3::new(0.42, 0.84, -0.34).normalize();
            d.sun_color = [0.36, 0.38, 0.54];
            d.sky_color = [0.12, 0.14, 0.24];
            d.ground_color = [0.10, 0.08, 0.08];
            d.fog_color = [0.06, 0.05, 0.09];
            d.shadow_strength = 0.84;
            d.day_factor = 0.18;
            d.wind_strength = 0.0;
            let p0 = torches.first().copied().unwrap_or(Vec3::new(-4.5, 1.8, -2.5));
            let p1 = torches.get(1).copied().unwrap_or(Vec3::new(4.5, 1.8, -2.5));
            d.pt0 = PointLight {
                pos: p0,
                radius: 16.0,
                color: [1.0, 0.54, 0.16],
                intensity: 3.4 * flick,
            };
            d.pt1 = PointLight {
                pos: p1,
                radius: 16.0,
                color: [1.0, 0.50, 0.16],
                intensity: 3.1 * flick,
            };
            d
        }
        "neon" => {
            let mut n = LightingState::campfire_night();
            n.sun_dir = Vec3::new(0.36, 0.86, -0.35).normalize();
            n.sun_color = [0.42, 0.54, 0.72];
            n.sky_color = [0.12, 0.20, 0.34];
            n.ground_color = [0.08, 0.10, 0.16];
            n.fog_color = [0.04, 0.06, 0.12];
            n.shadow_strength = 0.82;
            n.day_factor = 0.28;
            n.wind_strength = 0.0;
            n.pt0 = PointLight {
                pos: Vec3::new(focus_pos.x, focus_pos.y + 2.2, focus_pos.z),
                radius: 14.0,
                color: [0.22, 0.88, 1.0],
                intensity: 2.3,
            };
            n.pt1 = PointLight {
                pos: Vec3::new(0.0, 2.5, -5.0),
                radius: 15.0,
                color: [1.0, 0.42, 0.16],
                intensity: 2.4,
            };
            n
        }
        "tactics" => {
            let mut tc = LightingState::tropical_day();
            tc.sun_dir = Vec3::new(0.45, 0.82, -0.34).normalize();
            tc.sun_color = [1.54, 1.44, 1.24];
            tc.sky_color = [0.42, 0.58, 0.78];
            tc.ground_color = [0.22, 0.24, 0.20];
            tc.fog_color = [0.50, 0.68, 0.78];
            tc.shadow_strength = 0.78;
            tc.pt0 = PointLight {
                pos: torches.first().copied().unwrap_or(Vec3::new(-6.0, 2.0, -4.0)),
                radius: 14.0,
                color: [1.0, 0.62, 0.24],
                intensity: 1.8 * flick,
            };
            tc.pt1 = PointLight {
                pos: torches.get(1).copied().unwrap_or(Vec3::new(6.0, 2.0, -4.0)),
                radius: 14.0,
                color: [0.34, 0.84, 1.0],
                intensity: 1.5,
            };
            tc
        }
        "sushi" => {
            let mut su = LightingState::golden_dusk();
            su.sun_dir = Vec3::new(0.38, 0.86, -0.34).normalize();
            su.sun_color = [1.32, 1.18, 0.96];
            su.sky_color = [0.38, 0.42, 0.52];
            su.ground_color = [0.26, 0.20, 0.14];
            su.fog_color = [0.20, 0.18, 0.24];
            su.shadow_strength = 0.66;
            su.day_factor = 0.68;
            su.wind_strength = 0.0;
            su.pt0 = PointLight {
                pos: torches.first().copied().unwrap_or(Vec3::new(-4.8, 2.2, -3.5)),
                radius: 18.0,
                color: [1.0, 0.68, 0.30],
                intensity: 2.8 * flick,
            };
            su.pt1 = PointLight {
                pos: torches.get(1).copied().unwrap_or(Vec3::new(4.8, 2.2, 3.5)),
                radius: 18.0,
                color: [1.0, 0.64, 0.28],
                intensity: 2.6 * flick,
            };
            su
        }
        "sushi_dark" => {
            // Overeaten Room 4 Lantern Night mode: dramatic dark izakaya lit by paper lanterns & player glow!
            let mut sd = LightingState::campfire_night();
            sd.sun_dir = Vec3::new(0.32, 0.88, -0.34).normalize();
            sd.sun_color = [0.22, 0.26, 0.42];
            sd.sky_color = [0.08, 0.10, 0.18];
            sd.ground_color = [0.07, 0.06, 0.08];
            sd.fog_color = [0.04, 0.04, 0.08];
            sd.shadow_strength = 0.86;
            sd.day_factor = 0.14;
            sd.wind_strength = 0.0;
            sd.pt0 = PointLight {
                pos: Vec3::new(focus_pos.x, focus_pos.y + 2.0, focus_pos.z),
                radius: 9.5,
                color: [1.0, 0.72, 0.34],
                intensity: 3.6 * flick,
            };
            sd.pt1 = PointLight {
                pos: Vec3::new(0.0, 2.4, 0.0),
                radius: 12.0,
                color: [1.0, 0.48, 0.20],
                intensity: 2.5 * flick,
            };
            sd
        }
        "temple" => {
            let mut tp = LightingState::tropical_day();
            tp.sun_color = [1.56, 1.44, 1.18];
            tp.sky_color = [0.44, 0.62, 0.74];
            tp.fog_color = [0.54, 0.78, 0.82];
            tp.pt0 = PointLight {
                pos: Vec3::new(-6.0, 2.0, 0.0),
                radius: 11.0,
                color: [1.0, 0.62, 0.24],
                intensity: 1.4,
            };
            tp.pt1 = PointLight {
                pos: Vec3::new(6.0, 2.0, 0.0),
                radius: 11.0,
                color: [0.26, 0.90, 1.0],
                intensity: 1.4,
            };
            tp
        }
        _ => match time_mode % 3 {
            1 => LightingState::golden_dusk(),
            2 => LightingState::campfire_night(),
            _ => LightingState::tropical_day(),
        },
    };
    if let Some(ov0) = light_overrides[0] {
        l.pt0 = ov0;
    }
    if let Some(ov1) = light_overrides[1] {
        l.pt1 = ov1;
    }
    l.occluder_focus = [focus_pos.x, focus_pos.y + 1.1, focus_pos.z, 2.8];
    l
}

/// Multi-gamepad + single-handheld dual-stick co-op input router.
struct MultiInputState {
    prev: [PlayerInputSnap; 2],
    prev_kb_start: bool,
    prev_kb_select: bool,
    prev_up: bool,
    prev_down: bool,
    prev_left: bool,
    prev_right: bool,
}

impl Default for MultiInputState {
    fn default() -> Self {
        Self {
            prev: [PlayerInputSnap::default(); 2],
            prev_kb_start: false,
            prev_kb_select: false,
            prev_up: false,
            prev_down: false,
            prev_left: false,
            prev_right: false,
        }
    }
}

fn deadzone(v: f32) -> f32 {
    if v.abs() < 0.18 { 0.0 } else { v.clamp(-1.0, 1.0) }
}

fn read_multi_input(
    state: &mut MultiInputState,
    win: &gizbox::host::sdl::SdlWindow,
    input_host: &mut InputHost,
    input_mode: &str,
    coop_shared: bool,
) -> (
    [PlayerInputSnap; 2],
    usize,
    bool, // exit_chord
    bool, // edge_start
    bool, // edge_select
    UiInput,
) {
    let now = win.now_seconds();
    let inp = input_host.read(win, now);
    let sdl_pads = win.read_pads();
    let pad_count = inp.controllers.len().max(sdl_pads.len());
    let kb = win.keyboard_state();
    let kd = |sc: usize| kb.get(sc).copied().unwrap_or(0) != 0;

    let exit_chord = inp.guide || (inp.mapped.down(Button::Start) && inp.mapped.down(Button::Select));
    let kb_start = kd(SCANCODE_ESC);
    let kb_select = kd(SCANCODE_M);
    let edge_start = inp.presses[Button::Start as usize] || (kb_start && !state.prev_kb_start);
    let edge_select = inp.presses[Button::Select as usize] || (kb_select && !state.prev_kb_select);
    state.prev_kb_start = kb_start;
    state.prev_kb_select = kb_select;

    let mut players = [PlayerInputSnap::default(); 2];

    if sdl_pads.len() >= 2 {
        // True 2-physical-gamepad local co-op!
        for pi in 0..2 {
            let sp = &sdl_pads[pi];
            let p = &mut players[pi];
            let mut mx = deadzone(sp.axes[0]);
            let mut my = -deadzone(sp.axes[1]);
            if sp.buttons[13] { mx -= 1.0; }
            if sp.buttons[14] { mx += 1.0; }
            if sp.buttons[11] { my += 1.0; }
            if sp.buttons[12] { my -= 1.0; }
            p.move_x = mx.clamp(-1.0, 1.0);
            p.move_y = my.clamp(-1.0, 1.0);
            p.aim_x = deadzone(sp.axes[2]);
            p.aim_y = -deadzone(sp.axes[3]);
            p.a = sp.buttons[0];
            p.b = sp.buttons[1];
            p.x = sp.buttons[2];
            p.y = sp.buttons[3];
            p.l1 = sp.buttons[9];
            p.r1 = sp.buttons[10];
            p.l2 = sp.axes[4] > 0.35;
            p.r2 = sp.axes[5] > 0.35;
        }
    } else if input_mode == "coop" && coop_shared {
        // Single-device Dual-Stick Co-op (Left hand = Hero A, Right hand = Hero B!)
        let (lx, ly) = inp.mapped.sticks[0];
        let (rx, ry) = inp.mapped.sticks[1];

        // Player 1: Left Stick / D-Pad / WASD + L1/L2 + E/Q
        let mut p1x = deadzone(lx);
        let mut p1y = -deadzone(ly);
        if inp.mapped.down(Button::Left) || kd(SCANCODE_A) { p1x -= 1.0; }
        if inp.mapped.down(Button::Right) || kd(SCANCODE_D) { p1x += 1.0; }
        if inp.mapped.down(Button::Up) || kd(SCANCODE_W) { p1y += 1.0; }
        if inp.mapped.down(Button::Down) || kd(SCANCODE_S) { p1y -= 1.0; }
        players[0].move_x = p1x.clamp(-1.0, 1.0);
        players[0].move_y = p1y.clamp(-1.0, 1.0);
        players[0].a = inp.mapped.down(Button::L1) || kd(SCANCODE_E) || kd(SCANCODE_Q);
        players[0].b = inp.mapped.down(Button::L2) || kd(SCANCODE_LSHIFT);
        players[0].l1 = inp.mapped.down(Button::L1);
        players[0].l2 = inp.mapped.down(Button::L2);

        // Player 2: Right Stick / IJKL / Arrow Keys + R1/R2/A/B + U/O/Space
        let mut p2x = deadzone(rx);
        let mut p2y = -deadzone(ry);
        if kd(SCANCODE_J) || kd(SCANCODE_LEFT) { p2x -= 1.0; }
        if kd(SCANCODE_L) || kd(SCANCODE_RIGHT) { p2x += 1.0; }
        if kd(SCANCODE_I) || kd(SCANCODE_UP) { p2y += 1.0; }
        if kd(SCANCODE_K) || kd(SCANCODE_DOWN) { p2y -= 1.0; }
        players[1].move_x = p2x.clamp(-1.0, 1.0);
        players[1].move_y = p2y.clamp(-1.0, 1.0);
        players[1].a = inp.mapped.down(Button::R1)
            || inp.mapped.down(Button::A)
            || kd(SCANCODE_SPACE)
            || kd(SCANCODE_U)
            || kd(SCANCODE_O);
        players[1].b = inp.mapped.down(Button::R2) || inp.mapped.down(Button::B);
        players[1].r1 = inp.mapped.down(Button::R1);
        players[1].r2 = inp.mapped.down(Button::R2);
    } else {
        // Standard Single-Player / Twin-Stick Action (ARPG & Top-Down Shooter!)
        let (lx, ly) = inp.mapped.sticks[0];
        let (rx, ry) = inp.mapped.sticks[1];
        let mut mx = deadzone(lx);
        let mut my = -deadzone(ly);
        if inp.mapped.down(Button::Left) || kd(SCANCODE_A) { mx -= 1.0; }
        if inp.mapped.down(Button::Right) || kd(SCANCODE_D) { mx += 1.0; }
        if inp.mapped.down(Button::Up) || kd(SCANCODE_W) { my += 1.0; }
        if inp.mapped.down(Button::Down) || kd(SCANCODE_S) { my -= 1.0; }

        let mut ax = deadzone(rx);
        let mut ay = -deadzone(ry);
        if kd(SCANCODE_LEFT) || kd(SCANCODE_J) { ax -= 1.0; }
        if kd(SCANCODE_RIGHT) || kd(SCANCODE_L) { ax += 1.0; }
        if kd(SCANCODE_UP) || kd(SCANCODE_I) { ay += 1.0; }
        if kd(SCANCODE_DOWN) || kd(SCANCODE_K) { ay -= 1.0; }

        let p = &mut players[0];
        p.move_x = mx.clamp(-1.0, 1.0);
        p.move_y = my.clamp(-1.0, 1.0);
        p.aim_x = ax.clamp(-1.0, 1.0);
        p.aim_y = ay.clamp(-1.0, 1.0);
        p.a = inp.mapped.down(Button::A) || kd(SCANCODE_SPACE) || kd(SCANCODE_E) || kd(SCANCODE_ENTER);
        p.b = inp.mapped.down(Button::B) || kd(SCANCODE_LSHIFT) || kd(SCANCODE_BACKSPACE);
        p.x = inp.mapped.down(Button::X) || kd(SCANCODE_Q) || kd(SCANCODE_TAB);
        p.y = inp.mapped.down(Button::Y) || kd(SCANCODE_T);
        p.l1 = inp.mapped.down(Button::L1);
        p.r1 = inp.mapped.down(Button::R1);
        p.l2 = inp.mapped.down(Button::L2);
        p.r2 = inp.mapped.down(Button::R2);
    }

    // Compute rising edge presses cleanly for both players (including discrete D-pad/stick directions for Tactics!)
    for pi in 0..2 {
        let cur = &mut players[pi];
        let prev = state.prev[pi];
        cur.a_pressed = cur.a && !prev.a;
        cur.b_pressed = cur.b && !prev.b;
        cur.x_pressed = cur.x && !prev.x;
        cur.y_pressed = cur.y && !prev.y;
        cur.l1_pressed = cur.l1 && !prev.l1;
        cur.r1_pressed = cur.r1 && !prev.r1;
        cur.l2_pressed = cur.l2 && !prev.l2;
        cur.r2_pressed = cur.r2 && !prev.r2;
        cur.up_pressed = cur.move_y > 0.55 && prev.move_y <= 0.55;
        cur.down_pressed = cur.move_y < -0.55 && prev.move_y >= -0.55;
        cur.left_pressed = cur.move_x < -0.55 && prev.move_x >= -0.55;
        cur.right_pressed = cur.move_x > 0.55 && prev.move_x <= 0.55;
        state.prev[pi] = *cur;
    }

    // UI modal navigation input
    let (lx, ly) = inp.mapped.sticks[0];
    let cur_up = inp.mapped.down(Button::Up) || ly < -0.55 || kd(SCANCODE_W) || kd(SCANCODE_UP);
    let cur_down = inp.mapped.down(Button::Down) || ly > 0.55 || kd(SCANCODE_S) || kd(SCANCODE_DOWN);
    let cur_left = inp.mapped.down(Button::Left) || lx < -0.55 || kd(SCANCODE_A) || kd(SCANCODE_LEFT);
    let cur_right = inp.mapped.down(Button::Right) || lx > 0.55 || kd(SCANCODE_D) || kd(SCANCODE_RIGHT);
    let ui_in = UiInput {
        up: cur_up && !state.prev_up,
        down: cur_down && !state.prev_down,
        left: cur_left && !state.prev_left,
        right: cur_right && !state.prev_right,
        confirm: players[0].a_pressed || players[1].a_pressed,
        cancel: players[0].b_pressed || edge_start,
        mouse_x: 0.0,
        mouse_y: 0.0,
        mouse_clicked: false,
    };
    state.prev_up = cur_up;
    state.prev_down = cur_down;
    state.prev_left = cur_left;
    state.prev_right = cur_right;

    (players, pad_count, exit_chord, edge_start, edge_select, ui_in)
}

fn spawn_fx_burst(puffs: &mut Vec<FxPuff>, kind: &str, x: f32, y: f32, z: f32, count: usize) {
    let (col, additive) = match kind {
        "fire" | "ember" | "explosion" => ([1.0, 0.52, 0.14], true),
        "cyan" | "laser" | "spark" => ([0.24, 0.94, 1.0], true),
        "gold" | "loot" | "crit" => ([1.0, 0.88, 0.30], true),
        "blood" | "hit" => ([1.0, 0.34, 0.24], true),
        "purple" | "arcane" => ([0.72, 0.40, 1.0], true),
        _ => ([0.90, 0.88, 0.82], false),
    };
    for i in 0..count.min(28) {
        let a = (i as f32 / count.max(1) as f32) * TAU;
        let spd = 1.6 + (i % 4) as f32 * 0.55;
        puffs.push(FxPuff {
            pos: Vec3::new(x, y + 0.45, z),
            vel: Vec3::new(a.cos() * spd, 1.8 + (i % 3) as f32 * 0.55, a.sin() * spd),
            age: 0.0,
            life: 0.48 + (i % 3) as f32 * 0.12,
            base_size: if kind == "explosion" { 0.42 } else { 0.22 },
            additive,
            color: col,
        });
    }
}

fn make_prop_snaps(world: &ChunkedWorld) -> Vec<PropSnap> {
    world
        .all_props()
        .filter(|p| p.spec.interact_tag.is_some() || p.max_hp > 0)
        .map(|p| PropSnap {
            id: p.id,
            prefab: p.spec.prefab.clone(),
            tag: p.spec.interact_tag.clone().unwrap_or_else(|| p.spec.prefab.clone()),
            label: p.spec.interact_label.clone().unwrap_or_default(),
            x: p.spec.x,
            z: p.spec.z,
            hp: p.hp,
        })
        .collect()
}

fn make_actor_snaps(actors: &[RuntimeActor]) -> Vec<ActorSnap> {
    actors
        .iter()
        .map(|a| ActorSnap {
            id: a.id,
            model: a.model.clone(),
            team: a.team.clone(),
            tag: a.tag.clone(),
            x: a.pos.x,
            y: a.pos.y,
            z: a.pos.z,
            yaw: a.yaw,
            hp: a.hp,
            max_hp: a.max_hp,
            radius: a.radius,
            alive: a.alive,
            weapon: a.weapon.clone(),
        })
        .collect()
}

fn move_actor_with_collision(
    actor: &mut RuntimeActor,
    nx: f32,
    nz: f32,
    scene: &ScriptScene,
    others: &[(u64, f32, f32, f32)],
) {
    let mut cx = nx.clamp(scene.hf.min_x + 1.2, scene.hf.max_x - 1.2);
    let mut cz = nz.clamp(scene.hf.min_z + 1.2, scene.hf.max_z - 1.2);
    for col in scene.world.colliders() {
        let dx = cx - col.x;
        let dz = cz - col.z;
        let min_d = col.radius + actor.radius;
        let d2 = dx * dx + dz * dz;
        if d2 < min_d * min_d && d2 > 1e-6 {
            let d = d2.sqrt();
            cx = col.x + (dx / d) * min_d;
            cz = col.z + (dz / d) * min_d;
        }
    }
    for &(oid, ox, oz, orad) in others {
        if oid == actor.id {
            continue;
        }
        let dx = cx - ox;
        let dz = cz - oz;
        let min_d = (orad + actor.radius) * 0.85;
        let d2 = dx * dx + dz * dz;
        if d2 < min_d * min_d && d2 > 1e-6 {
            let d = d2.sqrt();
            let push = (min_d - d) * 0.45;
            cx += (dx / d) * push;
            cz += (dz / d) * push;
        }
    }
    let cy = scene.walkable_height_at(cx, cz);
    if cy >= -0.05 {
        actor.pos = Vec3::new(cx, cy, cz);
    } else {
        // Try sliding along X or Z independently along water edges!
        let cy_x = scene.walkable_height_at(cx, actor.pos.z);
        let cy_z = scene.walkable_height_at(actor.pos.x, cz);
        if cy_x >= -0.05 {
            actor.pos = Vec3::new(cx, cy_x, actor.pos.z);
        } else if cy_z >= -0.05 {
            actor.pos = Vec3::new(actor.pos.x, cy_z, cz);
        }
    }
}

pub fn run_scripted_game(opts: RunOptions, pkg: GbxPackage) -> Result<(), String> {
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
        "[gizbox] live start (scripted): quality={:?} screen={}x{} backend={:?} renderer=\"{}\" version=\"{}\" entry={}",
        quality, dw, dh, caps.backend, caps.renderer_name, caps.version_name, opts.entry_path.display()
    );

    let mut renderer = GizboxRenderer::new_with_quality(&mut gpu, quality)?;
    let common_cjk = "双星奇旅余烬地牢霓虹突围星火战棋自助大胃王小猎人荒岛牧场物语星火焰红蔚蓝骑士法师特工灵狐骸骨史莱姆安保机兵黑曜石巨像\
        寿司主厨旅人铁胃消化夜宵游侠狼吞蛮王骷髅三文鱼金枪鱼章鱼鲜虾玉子烧海胆金箔刺身回转传送带饱腹度红线消化中\
        开张单环双环顺序榻榻米高台暗夜灯笼摇摆渡船进院结账账单评价三星目标连击盘分饱撑爆\
        回合我方敌方高地加成击退坠崖火球狙击待机结束旋转视角移动攻击选人技能\
        小鸡绵羊小鹿野猪灰狼温顺凶猛喂食驯服牧场鸡蛋羊毛烤肉浆果木材木栅栏帐篷篝火睡觉第天清晨晴午暮色星夜\
        老周阿花海盗商船码头到达离开算账硬币声誉信誉精准小费不够花危险深林海滩营地护卫\
        关卡波次得分金币经验等级血量魔力弹药武器切枪挥砍旋风斩火球术翻滚冲刺脉冲步枪霰弹激光炮\
        双人同屏双摇杆配合双手柄同步踩机关能量桥充能水晶传送门通关胜利阵亡重开暂停继续退出\
        暴击传说神装炽焰巨剑星辉法杖暴走机甲左摇杆右摇杆方向键确认取消菜单声音静音恢复\
        0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz★☆♥¥×+-·:/[]()▶!?.,，。！？%→";
    renderer.hud.preseed_text(&mut gpu, common_cjk, &[12.0, 14.0, 16.0, 20.0]);

    let mut lib = PrefabLibrary::load(&mut gpu, &mut renderer, &assets_dir, quality)?;
    let cast = CastRegistry::load(&mut gpu, &renderer, handheld)?;
    let mut fx_pool = DynamicFxPool::new(&mut gpu, &renderer)?;
    let mut ui_textures: HashMap<String, TextureId> = HashMap::new();
    let mut custom_ui: Vec<CustomUiDraw> = Vec::with_capacity(32);
    let fox_glb_bytes = pkg
        .read_bytes("assets/models/island_fox.glb")
        .unwrap_or_else(|_| generate_island_fox_glb());
    let fox_model = SkinnedModel::from_glb_bytes(&fox_glb_bytes)?;
    let mut fox_skel = SkeletonInstance::new(&fox_model);
    let fox_gpu_mesh = renderer.upload_dynamic_mesh(&mut gpu, &fox_model.bind_pose_mesh(), "scripted_fox")?;
    let mut fox_verts: Vec<WorldVertex> = Vec::with_capacity(fox_model.vertices.len());
    fox_skel.play(&fox_model, "Walk", true, 0.0);

    let initial_scene = manifest
        .initial_scene
        .clone()
        .unwrap_or_else(|| "scenes/main.json".into());
    let mut scene = load_script_scene(
        &pkg,
        &asset_dir_guard.root,
        &initial_scene,
        &mut lib,
        &mut gpu,
        &mut renderer,
        handheld,
    )?;
    let mut lighting_preset = manifest.lighting.clone().unwrap_or_else(|| {
        match scene.spec.terrain_preset.as_str() {
            "dungeon_crypt" => "dungeon",
            "neon_arena" => "neon",
            "coop_temple" => "temple",
            "tactics_grid" => "tactics",
            "sushi_room" => "sushi",
            _ => "tropical",
        }
        .into()
    });
    let input_mode = manifest.input_mode.clone().unwrap_or_else(|| "single".into());
    let mut coop_shared = true;

    let mut audio = if headless {
        AudioSystem::disabled()
    } else {
        AudioSystem::try_open(&win)
    };
    if let Some(ref bgm) = manifest.bgm {
        audio.start_bgm_theme(bgm, 0.52);
    }

    let mut ui = UiSystem::new();
    let save_store = SaveStore::new(&opts.save_dir);
    let script = ScriptRuntime::new(save_store.clone())?;
    {
        let hf_clone = scene.hf.clone();
        script.set_height_fn(move |x, z| hf_clone.height_at(x, z));
    }
    let lua_src = pkg.read_text(&manifest.entry_script)?;
    script.load_script(&manifest.entry_script, &lua_src)?;

    let mut camera = IsoCamera::new(Vec3::new(0.0, 0.6, 0.0));
    camera.pitch = manifest.camera_pitch_deg.unwrap_or(58.0).to_radians();
    camera.distance = manifest.camera_distance.unwrap_or(27.0);
    camera.fov_y_deg = 35.0;
    let mut cam_target_desired = camera.target;
    let mut cam_dist_desired = camera.distance;
    let mut cam_pitch_desired = camera.pitch;
    let mut cam_yaw_desired = camera.yaw;

    let mut actors: Vec<RuntimeActor> = Vec::with_capacity(48);
    let mut projectiles: Vec<Projectile> = Vec::with_capacity(64);
    let mut puffs: Vec<FxPuff> = Vec::with_capacity(128);
    let mut beams: Vec<FrameBeam> = Vec::with_capacity(16);
    let mut rings: Vec<FrameRing> = Vec::with_capacity(16);
    let mut tiles: Vec<FrameTile> = Vec::with_capacity(64);
    let mut loot_beams: Vec<FrameLootBeam> = Vec::with_capacity(16);
    let mut light_overrides: [Option<PointLight>; 2] = [None, None];
    let mut time_mode: u8 = 0;
    let mut sim_time: f32 = 0.0;
    let mut shake_intensity: f32 = 0.0;
    let mut shake_timer: f32 = 0.0;
    let mut hitstop_timer: f32 = 0.0;
    let mut rng_seq: i32 = 7;
    let mut quit_requested = false;

    // Drain & execute Lua commands cleanly
    #[allow(clippy::too_many_arguments)]
    let process_cmds = |cmds: Vec<EngineCommand>,
                        scene: &mut ScriptScene,
                        lib: &mut PrefabLibrary,
                        gpu: &mut GfxDevice,
                        renderer: &mut GizboxRenderer,
                        ui: &mut UiSystem,
                        custom_ui: &mut Vec<CustomUiDraw>,
                        ui_textures: &mut HashMap<String, TextureId>,
                        audio: &mut AudioSystem,
                        actors: &mut Vec<RuntimeActor>,
                        projectiles: &mut Vec<Projectile>,
                        puffs: &mut Vec<FxPuff>,
                        beams: &mut Vec<FrameBeam>,
                        rings: &mut Vec<FrameRing>,
                        tiles: &mut Vec<FrameTile>,
                        loot_beams: &mut Vec<FrameLootBeam>,
                        light_overrides: &mut [Option<PointLight>; 2],
                        lighting_preset: &mut String,
                        time_mode: &mut u8,
                        cam_target_desired: &mut Vec3,
                        cam_dist_desired: &mut f32,
                        cam_pitch_desired: &mut f32,
                        cam_yaw_desired: &mut f32,
                        shake_intensity: &mut f32,
                        shake_timer: &mut f32,
                        hitstop_timer: &mut f32,
                        rng_seq: &mut i32,
                        quit_requested: &mut bool,
                        pending_damaged: &mut Vec<(u64, f32, String, String, f32)>,
                        pending_died: &mut Vec<(u64, String, String, f32, f32)>|
     -> Result<(), String> {
        for cmd in cmds {
            match cmd {
                EngineCommand::LoadScene { path, .. } => {
                    scene.destroy_chunks(gpu, renderer);
                    *scene = load_script_scene(&pkg, &asset_dir_guard.root, &path, lib, gpu, renderer, handheld)?;
                    let hf_clone = scene.hf.clone();
                    script.set_height_fn(move |x, z| hf_clone.height_at(x, z));
                    projectiles.clear();
                    audio.play_sfx("portal", 0.8);
                }
                EngineCommand::PlaceProp {
                    prefab, x, z, yaw, scale, collider_radius, hp, interact_tag, interact_label,
                } => {
                    if is_custom_gltf_path(&prefab) {
                        let _ = lib.ensure_custom_gltf(gpu, renderer, &asset_dir_guard.root, &prefab);
                    }
                    scene.world.place_prop(
                        PropSpec {
                            prefab, x, z, y_offset: 0.0, yaw, scale, variant: 0,
                            collider_radius, cutaway: false, interact_tag, interact_label, hp,
                        },
                        &scene.hf,
                    );
                    scene.flush_dirty_chunks(gpu, renderer, lib);
                }
                EngineCommand::RemoveProp { id } => {
                    let _ = scene.world.remove_prop(id);
                    scene.flush_dirty_chunks(gpu, renderer, lib);
                }
                EngineCommand::RemovePropsByTag { tag } => {
                    if scene.world.remove_props_by_tag(&tag) > 0 {
                        scene.flush_dirty_chunks(gpu, renderer, lib);
                    }
                }
                EngineCommand::DamageProp { id, damage } => {
                    let _ = scene.world.damage_prop(id, damage);
                    scene.flush_dirty_chunks(gpu, renderer, lib);
                }
                EngineCommand::SetTimeMode(m) => *time_mode = m % 3,
                EngineCommand::SetLightingPreset(p) => *lighting_preset = p,
                EngineCommand::SpawnParticles { kind, x, y, z, count } => {
                    spawn_fx_burst(puffs, &kind, x, y, z, count);
                }
                EngineCommand::PlayCompanionAnim { .. } => {}
                EngineCommand::SpawnActor(sa) => {
                    if is_custom_gltf_path(&sa.model) {
                        let _ = lib.ensure_custom_gltf(gpu, renderer, &asset_dir_guard.root, &sa.model);
                    }
                    let y = scene.walkable_height_at(sa.x, sa.z);
                    actors.push(RuntimeActor {
                        id: sa.id,
                        model: sa.model,
                        team: sa.team,
                        tag: sa.tag,
                        pos: Vec3::new(sa.x, y, sa.z),
                        y_offset: sa.y_offset,
                        yaw: sa.yaw,
                        scale: sa.scale,
                        scale_xyz: [1.0, 1.0, 1.0],
                        hp: sa.hp,
                        max_hp: sa.max_hp,
                        radius: sa.radius,
                        weapon: sa.weapon,
                        color: sa.color,
                        label: sa.label,
                        show_hp: sa.show_hp,
                        fast_lod: sa.fast_lod,
                        walk_phase: 0.0,
                        speed_blend: 0.0,
                        swing_t: 0.0,
                        flash_t: 0.0,
                        knock_vel: Vec2::ZERO,
                        alive: true,
                    });
                }
                EngineCommand::DespawnActor { id } => {
                    actors.retain(|a| a.id != id);
                }
                EngineCommand::ClearActors => {
                    actors.clear();
                    projectiles.clear();
                }
                EngineCommand::SetActorPos { id, x, z, yaw } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.pos = Vec3::new(x, scene.walkable_height_at(x, z), z);
                        if let Some(yv) = yaw {
                            a.yaw = yv;
                        }
                    }
                }
                EngineCommand::MoveActor { id, dx, dz, dt, face_move } => {
                    let others: Vec<(u64, f32, f32, f32)> = actors
                        .iter()
                        .filter(|a| a.alive)
                        .map(|a| (a.id, a.pos.x, a.pos.z, a.radius))
                        .collect();
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id && a.alive) {
                        let spd = dx.hypot(dz);
                        if spd > 0.01 {
                            let nx = a.pos.x + dx * dt;
                            let nz = a.pos.z + dz * dt;
                            move_actor_with_collision(a, nx, nz, scene, &others);
                            if face_move {
                                let target_yaw = dx.atan2(dz);
                                let mut diff = target_yaw - a.yaw;
                                while diff > PI { diff -= TAU; }
                                while diff < -PI { diff += TAU; }
                                a.yaw += diff * (dt * 15.0).min(1.0);
                            }
                            a.walk_phase += dt * (spd * 1.85).clamp(4.0, 12.0);
                            a.speed_blend = (a.speed_blend + dt * 10.0).min(1.0);
                        } else {
                            a.speed_blend = (a.speed_blend - dt * 10.0).max(0.0);
                        }
                    }
                }
                EngineCommand::MoveActorToward { id, tx, tz, speed, dt } => {
                    let others: Vec<(u64, f32, f32, f32)> = actors
                        .iter()
                        .filter(|a| a.alive)
                        .map(|a| (a.id, a.pos.x, a.pos.z, a.radius))
                        .collect();
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id && a.alive) {
                        let dx = tx - a.pos.x;
                        let dz = tz - a.pos.z;
                        let dist = dx.hypot(dz);
                        if dist > 0.12 {
                            let vx = (dx / dist) * speed;
                            let vz = (dz / dist) * speed;
                            move_actor_with_collision(a, a.pos.x + vx * dt, a.pos.z + vz * dt, scene, &others);
                            a.yaw = vx.atan2(vz);
                            a.walk_phase += dt * (speed * 2.1).clamp(4.0, 11.0);
                            a.speed_blend = (a.speed_blend + dt * 8.0).min(1.0);
                        } else {
                            a.speed_blend = (a.speed_blend - dt * 8.0).max(0.0);
                        }
                    }
                }
                EngineCommand::SetActorWeapon { id, weapon } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.weapon = weapon;
                    }
                }
                EngineCommand::SetActorModel { id, model } => {
                    if is_custom_gltf_path(&model) {
                        let _ = lib.ensure_custom_gltf(gpu, renderer, &asset_dir_guard.root, &model);
                    }
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.model = model;
                    }
                }
                EngineCommand::SetActorAnim { id, speed_blend, swing_t, flash_t } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.speed_blend = speed_blend;
                        if let Some(s) = swing_t {
                            a.swing_t = s;
                        }
                        if let Some(fl) = flash_t {
                            a.flash_t = fl;
                        }
                    }
                }
                EngineCommand::SetActorHp { id, hp, max_hp } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.hp = hp;
                        if let Some(m) = max_hp {
                            a.max_hp = m;
                        }
                        a.alive = a.hp > 0.0;
                    }
                }
                EngineCommand::SetActorColor { id, color } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.color = color;
                    }
                }
                EngineCommand::SetActorLabel { id, label } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.label = label;
                    }
                }
                EngineCommand::SetActorScaleXyz { id, sx, sy, sz } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.scale_xyz = [sx.clamp(0.2, 3.5), sy.clamp(0.2, 3.5), sz.clamp(0.2, 3.5)];
                    }
                }
                EngineCommand::SetActorYOffset { id, y_off } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id) {
                        a.y_offset = y_off;
                    }
                }
                EngineCommand::DamageActor { id, amount, knock_x, knock_z, is_crit } => {
                    if let Some(a) = actors.iter_mut().find(|a| a.id == id && a.alive) {
                        a.hp -= amount;
                        a.flash_t = 0.16;
                        a.knock_vel = Vec2::new(knock_x, knock_z);
                        let col = if is_crit {
                            [1.0, 0.90, 0.24, 1.0]
                        } else if a.team == "player" {
                            [1.0, 0.34, 0.28, 1.0]
                        } else {
                            [1.0, 0.96, 0.88, 1.0]
                        };
                        let txt = if is_crit {
                            format!("暴击 -{:.0}!", amount)
                        } else {
                            format!("-{:.0}", amount)
                        };
                        ui.push_popup(a.pos + Vec3::new(0.0, 1.65, 0.0), txt, col);
                        spawn_fx_burst(puffs, if is_crit { "gold" } else { "hit" }, a.pos.x, a.pos.y + 0.5, a.pos.z, if is_crit { 10 } else { 5 });
                        pending_damaged.push((a.id, amount, a.team.clone(), a.tag.clone(), a.hp));
                        if a.hp <= 0.0 {
                            a.alive = false;
                            pending_died.push((a.id, a.team.clone(), a.tag.clone(), a.pos.x, a.pos.z));
                        }
                    }
                }
                EngineCommand::MeleeArc {
                    attacker, x, z, yaw, radius, arc_deg, damage, knockback, target_team, crit_chance, color,
                } => {
                    if let Some(att) = actors.iter_mut().find(|a| a.id == attacker) {
                        att.swing_t = 0.32;
                    }
                    let half_arc = (arc_deg.to_radians() * 0.5).max(0.2);
                    let fwd_x = yaw.sin();
                    let fwd_z = yaw.cos();
                    let mut hit_any = false;
                    let mut crit_any = false;
                    // Draw a visual slash ring burst
                    rings.push(FrameRing { x, z, radius: radius * 0.85, color });
                    for a in actors.iter_mut() {
                        if !a.alive || a.id == attacker || a.team != target_team {
                            continue;
                        }
                        let dx = a.pos.x - x;
                        let dz = a.pos.z - z;
                        let dist = dx.hypot(dz);
                        if dist > radius + a.radius {
                            continue;
                        }
                        let ok_angle = if arc_deg >= 350.0 || dist < 0.35 {
                            true
                        } else {
                            let dot = (dx * fwd_x + dz * fwd_z) / dist.max(1e-4);
                            dot.clamp(-1.0, 1.0).acos() <= half_arc
                        };
                        if !ok_angle {
                            continue;
                        }
                        *rng_seq = rng_seq.wrapping_add(1);
                        let is_crit = hash2(*rng_seq, a.id as i32) < crit_chance;
                        let dmg = if is_crit { damage * 1.75 } else { damage };
                        let inv_d = 1.0 / dist.max(0.05);
                        a.hp -= dmg;
                        a.flash_t = 0.18;
                        a.knock_vel = Vec2::new(dx * inv_d * knockback, dz * inv_d * knockback);
                        hit_any = true;
                        crit_any |= is_crit;
                        let col = if is_crit { [1.0, 0.90, 0.22, 1.0] } else { [1.0, 0.96, 0.88, 1.0] };
                        ui.push_popup(
                            a.pos + Vec3::new(0.0, 1.7, 0.0),
                            if is_crit { format!("暴击 -{:.0}!", dmg) } else { format!("-{:.0}", dmg) },
                            col,
                        );
                        spawn_fx_burst(puffs, if is_crit { "gold" } else { "fire" }, a.pos.x, a.pos.y + 0.5, a.pos.z, if is_crit { 10 } else { 6 });
                        pending_damaged.push((a.id, dmg, a.team.clone(), a.tag.clone(), a.hp));
                        if a.hp <= 0.0 {
                            a.alive = false;
                            pending_died.push((a.id, a.team.clone(), a.tag.clone(), a.pos.x, a.pos.z));
                        }
                    }
                    if hit_any {
                        audio.play_sfx(if crit_any { "crit" } else { "hit" }, 0.82);
                        *shake_intensity = shake_intensity.max(if crit_any { 0.48 } else { 0.24 });
                        *shake_timer = shake_timer.max(0.14);
                        if crit_any {
                            *hitstop_timer = hitstop_timer.max(0.045);
                        }
                    }
                }
                EngineCommand::SpawnProjectile {
                    owner, team, tag, x, y, z, vx, vz, radius, damage, life, color, scale, pierce, explosive_radius,
                } => {
                    projectiles.push(Projectile {
                        owner, team, tag, pos: Vec3::new(x, y, z), vx, vz, radius, damage, life, color, scale, pierce, explosive_radius,
                        hit_ids: Vec::new(),
                    });
                }
                EngineCommand::DrawBeam { x0, y0, z0, x1, y1, z1, color, width } => {
                    beams.push(FrameBeam {
                        p0: Vec3::new(x0, y0, z0),
                        p1: Vec3::new(x1, y1, z1),
                        color,
                        width,
                    });
                }
                EngineCommand::DrawRing { x, z, radius, color } => {
                    rings.push(FrameRing { x, z, radius, color });
                }
                EngineCommand::DrawTile { x, z, size, color } => {
                    tiles.push(FrameTile { x, z, size, color });
                }
                EngineCommand::DrawLootBeam { x, z, color, height } => {
                    loot_beams.push(FrameLootBeam { x, z, color, height });
                }
                EngineCommand::SetLight { slot, x, y, z, radius, color, intensity } => {
                    light_overrides[slot.min(1) as usize] = Some(PointLight {
                        pos: Vec3::new(x, y, z),
                        radius,
                        color,
                        intensity,
                    });
                }
                EngineCommand::CameraShake { intensity, duration } => {
                    *shake_intensity = shake_intensity.max(intensity);
                    *shake_timer = shake_timer.max(duration);
                }
                EngineCommand::Hitstop { secs } => {
                    *hitstop_timer = hitstop_timer.max(secs);
                }
                EngineCommand::SetCamera { x, y, z, distance, pitch_deg, yaw } => {
                    *cam_target_desired = Vec3::new(x, y, z);
                    if let Some(d) = distance { *cam_dist_desired = d; }
                    if let Some(p) = pitch_deg { *cam_pitch_desired = p.to_radians(); }
                    if let Some(yv) = yaw { *cam_yaw_desired = yv; }
                }
                EngineCommand::FollowCameraPair { x1, z1, x2, z2, min_dist, max_dist } => {
                    let mx = (x1 + x2) * 0.5;
                    let mz = (z1 + z2) * 0.5;
                    let sep = (x1 - x2).hypot(z1 - z2);
                    *cam_target_desired = Vec3::new(mx, 0.7, mz);
                    *cam_dist_desired = (min_dist + sep * 1.15).clamp(min_dist, max_dist);
                }
                EngineCommand::OpenDialog(d) => ui.open_dialog(d),
                EngineCommand::OpenMenu(m) => ui.open_menu(m),
                EngineCommand::OpenTrade(t) => ui.open_trade(t),
                EngineCommand::CloseUi => ui.close_overlay(),
                EngineCommand::SetHud(h) => ui.hud = h,
                EngineCommand::SetMinimapVisible(v) => ui.show_minimap = v,
                EngineCommand::Toast { text, secs } => ui.toast(text, secs),
                EngineCommand::Popup { x, y, z, text, color } => ui.push_popup(Vec3::new(x, y, z), text, color),
                EngineCommand::PlaySfx { name, volume } => audio.play_sfx(&name, volume),
                EngineCommand::PlaySfx3d { name, x, z, volume } => audio.play_sfx_3d(&name, x, z, volume),
                EngineCommand::StartBgm { gain, theme } => audio.start_bgm_theme(&theme, gain),
                EngineCommand::PlayBgmFile { path, gain } => {
                    if let Ok(bytes) = pkg.read_bytes(&path) {
                        let _ = audio.start_bgm_bytes(&path, &bytes, gain);
                    }
                }
                EngineCommand::PlaySfxFile { path, volume } => {
                    if let Ok(bytes) = pkg.read_bytes(&path) {
                        let _ = audio.play_sfx_bytes(&path, &bytes, volume);
                    }
                }
                EngineCommand::UiDrawRect { x, y, w, h, color } => {
                    custom_ui.push(CustomUiDraw::Rect { x, y, w, h, color });
                }
                EngineCommand::UiDrawPanel { x, y, w, h, bg, border, border_w } => {
                    custom_ui.push(CustomUiDraw::Panel { x, y, w, h, bg, border, border_w });
                }
                EngineCommand::UiDrawText { x, y, size, text, color, centered } => {
                    custom_ui.push(CustomUiDraw::Text { x, y, size, text, color, centered });
                }
                EngineCommand::UiDrawImage { path, x, y, w, h, alpha } => {
                    if !ui_textures.contains_key(&path) {
                        if let Ok(bytes) = pkg.read_bytes(&path) {
                            let max_dim = if handheld { 640 } else { 1024 };
                            if let Ok(tid) = GizboxRenderer::load_ui_texture_bytes(gpu, &bytes, max_dim, &path) {
                                ui_textures.insert(path.clone(), tid);
                            }
                        }
                    }
                    custom_ui.push(CustomUiDraw::Image { path, x, y, w, h, alpha });
                }
                EngineCommand::RequestQuit => *quit_requested = true,
            }
        }
        Ok(())
    };

    // Call Lua on_init!
    script.set_snapshot(ScriptSnapshot {
        scene_name: scene.spec.name.clone(),
        prop_count: scene.world.prop_count(),
        visible_chunks: scene.chunk_draws.len(),
        fps: 30.0,
        coop_shared,
        screen_w: dw as u32,
        screen_h: dh as u32,
        props: make_prop_snaps(&scene.world),
        ..Default::default()
    });
    script.call_init()?;
    let mut pending_damaged = Vec::new();
    let mut pending_died = Vec::new();
    process_cmds(
        script.drain_commands(), &mut scene, &mut lib, &mut gpu, &mut renderer, &mut ui,
        &mut custom_ui, &mut ui_textures, &mut audio,
        &mut actors, &mut projectiles, &mut puffs, &mut beams, &mut rings, &mut tiles, &mut loot_beams,
        &mut light_overrides, &mut lighting_preset, &mut time_mode, &mut cam_target_desired,
        &mut cam_dist_desired, &mut cam_pitch_desired, &mut cam_yaw_desired, &mut shake_intensity,
        &mut shake_timer, &mut hitstop_timer, &mut rng_seq, &mut quit_requested,
        &mut pending_damaged, &mut pending_died,
    )?;
    camera.target = cam_target_desired;
    camera.distance = cam_dist_desired;
    camera.pitch = cam_pitch_desired;
    camera.yaw = cam_yaw_desired;

    // Shared render-frame builder (used by both live loop and headless `--shot`!)
    #[allow(clippy::too_many_arguments)]
    let build_and_render = |gpu: &mut GfxDevice,
                            renderer: &mut GizboxRenderer,
                            lib: &PrefabLibrary,
                            fx_pool: &mut DynamicFxPool,
                            target: Option<gizbox::gfx::RenderTargetId>,
                            vw: u32,
                            vh: u32,
                            sim_time: f32,
                            camera: &IsoCamera,
                            lighting: &LightingState,
                            scene: &ScriptScene,
                            actors: &[RuntimeActor],
                            projectiles: &[Projectile],
                            beams: &[FrameBeam],
                            rings: &[FrameRing],
                            tiles: &[FrameTile],
                            loot_beams: &[FrameLootBeam],
                            puffs: &[FxPuff],
                            fox_skel: &SkeletonInstance,
                            fox_verts: &mut Vec<WorldVertex>,
                            ui: &mut UiSystem,
                            custom_ui: &[CustomUiDraw],
                            ui_textures: &HashMap<String, TextureId>,
                            active_draws: &mut Vec<DrawItem>,
                            part_list: &mut Vec<Particle>| {
        let aspect = vw as f32 / vh.max(1) as f32;
        let vp = camera.view_proj(aspect);
        let frustum = Frustum::from_view_proj(vp);

        active_draws.clear();
        for coord in scene.world.visible_chunks(&frustum) {
            if let Some(list) = scene.chunk_draws.get(&coord) {
                active_draws.extend_from_slice(list);
            }
        }

        // Update world badges + minimap dots from live actors
        ui.world_badges.clear();
        ui.minimap_dots.clear();
        let mut focus_pos = camera.target;
        let mut fox_skinned_done = false;

        for a in actors {
            if !a.alive {
                continue;
            }
            if a.team == "player" {
                focus_pos = a.pos;
            }
            let dot_col = match a.team.as_str() {
                "player" => [0.35, 0.96, 1.0, 1.0],
                "enemy" => [1.0, 0.34, 0.28, 1.0],
                "loot" => [1.0, 0.88, 0.28, 1.0],
                _ => [0.90, 0.90, 0.82, 0.9],
            };
            ui.minimap_dots.push(MinimapDot {
                x: a.pos.x,
                z: a.pos.z,
                color: dot_col,
                radius: if a.team == "player" { 2.8 } else { 2.1 },
            });

            if a.label.is_some() || (a.show_hp && a.hp < a.max_hp) {
                ui.world_badges.push(WorldBadge {
                    world_pos: a.pos + Vec3::new(0.0, 1.85 * a.scale, 0.0),
                    text: a.label.clone().unwrap_or_else(|| format!("{:.0}", a.hp.max(0.0))),
                    color: if a.team == "loot" {
                        [1.0, 0.92, 0.42, 1.0]
                    } else {
                        [0.98, 0.96, 0.90, 0.95]
                    },
                    hp_ratio: if a.show_hp && a.max_hp > 0.0 {
                        Some((a.hp / a.max_hp).clamp(0.0, 1.0))
                    } else {
                        None
                    },
                    highlighted: a.team == "loot" || a.team == "player",
                });
            }

            let flash_em = if a.flash_t > 0.0 {
                ([1.0, 1.0, 1.0], 2.4)
            } else {
                ([0.0; 3], 0.0)
            };

            match a.model.as_str() {
                "fox" => {
                    if !fox_skinned_done {
                        fox_skel.skin_into(&fox_model, fox_verts, handheld);
                        renderer.update_mesh_vertices(gpu, fox_gpu_mesh, fox_verts);
                        fox_skinned_done = true;
                    }
                    let fm = Mat4::trs(a.pos, a.yaw, 0.0, 0.0, Vec3::new(1.15 * a.scale, 1.15 * a.scale, 1.15 * a.scale));
                    let mut d = DrawItem::opaque(fox_gpu_mesh, fm, MaterialKind::Solid, a.pos.y);
                    d.emissive = flash_em.0;
                    d.emissive_strength = flash_em.1;
                    active_draws.push(d);
                }
                "slime" => {
                    let squish = 1.0 + (sim_time * 5.8 + a.id as f32).sin() * 0.12;
                    let hop = ((sim_time * 5.8 + a.id as f32).sin().max(0.0)) * 0.16 * a.scale;
                    active_draws.push(HumanoidRig::ground_decal_draw(
                        cast.contact_mesh, renderer.soft_shadow_texture(), &scene.hf,
                        a.pos.x, a.pos.z, -100.0, 0.56 * a.scale, 0.50,
                    ));
                    let sm = Mat4::trs(
                        a.pos + Vec3::new(0.0, hop, 0.0),
                        a.yaw, 0.0, 0.0,
                        Vec3::new(a.scale / squish.sqrt(), a.scale * squish, a.scale / squish.sqrt()),
                    );
                    let mut d = DrawItem::opaque(cast.slime_mesh, sm, MaterialKind::Solid, a.pos.y);
                    d.tint = [a.color[0], a.color[1], a.color[2], 1.0];
                    d.roughness = 0.28;
                    d.emissive = if a.flash_t > 0.0 { [1.0; 3] } else { [a.color[0] * 0.25, a.color[1] * 0.25, a.color[2] * 0.25] };
                    d.emissive_strength = if a.flash_t > 0.0 { 2.4 } else { 0.45 };
                    active_draws.push(d);
                }
                "drone" => {
                    let hover = (sim_time * 4.5 + a.id as f32).sin() * 0.14;
                    active_draws.push(HumanoidRig::ground_decal_draw(
                        cast.contact_mesh, renderer.soft_shadow_texture(), &scene.hf,
                        a.pos.x, a.pos.z, -100.0, 0.52 * a.scale, 0.44,
                    ));
                    let dm = Mat4::trs(a.pos + Vec3::new(0.0, hover, 0.0), a.yaw, 0.0, 0.0, Vec3::new(a.scale, a.scale, a.scale));
                    let mut d = DrawItem::opaque(cast.drone_mesh, dm, MaterialKind::Solid, a.pos.y);
                    d.roughness = 0.35;
                    d.metallic = 0.45;
                    d.emissive = flash_em.0;
                    d.emissive_strength = flash_em.1;
                    active_draws.push(d);
                }
                "hen" | "sheep" | "deer" | "boar" | "wolf" => {
                    let mesh = match a.model.as_str() {
                        "sheep" => cast.sheep_mesh,
                        "deer" => cast.deer_mesh,
                        "boar" => cast.boar_mesh,
                        "wolf" => cast.wolf_mesh,
                        _ => lib.hen_mesh,
                    };
                    let hop = a.walk_phase.sin().abs() * 0.08 * a.speed_blend * a.scale;
                    let sway = a.walk_phase.sin() * 0.06 * a.speed_blend;
                    active_draws.push(HumanoidRig::ground_decal_draw(
                        cast.contact_mesh, renderer.soft_shadow_texture(), &scene.hf,
                        a.pos.x, a.pos.z, -100.0, 0.56 * a.scale, 0.48,
                    ));
                    let am = Mat4::translation(a.pos + Vec3::new(0.0, a.y_offset + hop, 0.0))
                        .mul(Mat4::rotation_y(a.yaw))
                        .mul(Mat4::rotation_z(sway))
                        .mul(Mat4::scale(Vec3::new(
                            a.scale * a.scale_xyz[0],
                            a.scale * a.scale_xyz[1],
                            a.scale * a.scale_xyz[2],
                        )));
                    let mut d = DrawItem::opaque(mesh, am, MaterialKind::Solid, a.pos.y);
                    d.tint = [a.color[0], a.color[1], a.color[2], 1.0];
                    d.emissive = flash_em.0;
                    d.emissive_strength = flash_em.1;
                    active_draws.push(d);
                }
                "plate" => {
                    let pp = a.pos + Vec3::new(0.0, a.y_offset, 0.0);
                    let pm = Mat4::trs(
                        pp,
                        a.yaw,
                        0.0,
                        0.0,
                        Vec3::new(a.scale * a.scale_xyz[0], a.scale * a.scale_xyz[1], a.scale * a.scale_xyz[2]),
                    );
                    let mut d = DrawItem::opaque(cast.plate_mesh, pm, MaterialKind::Solid, pp.y);
                    d.tint = [a.color[0], a.color[1], a.color[2], 1.0];
                    d.roughness = 0.26;
                    d.metallic = 0.08;
                    let is_gold = a.tag == "gold" || a.color[0] > 0.92 && a.color[1] > 0.78 && a.color[2] < 0.35;
                    d.emissive = if a.flash_t > 0.0 {
                        [1.0; 3]
                    } else if is_gold {
                        [1.0, 0.84, 0.24]
                    } else {
                        [a.color[0] * 0.16, a.color[1] * 0.16, a.color[2] * 0.16]
                    };
                    d.emissive_strength = if a.flash_t > 0.0 { 2.2 } else if is_gold { 1.15 } else { 0.30 };
                    active_draws.push(d);
                }
                "loot" => {
                    let bob = 0.35 + (sim_time * 3.8 + a.id as f32).sin() * 0.14;
                    let gm = Mat4::trs(a.pos + Vec3::new(0.0, bob + a.y_offset, 0.0), sim_time * 2.4 + a.id as f32, 0.0, 0.0, Vec3::new(a.scale, a.scale, a.scale));
                    let mut d = DrawItem::opaque(cast.loot_gem_mesh, gm, MaterialKind::Solid, a.pos.y);
                    d.tint = [a.color[0], a.color[1], a.color[2], 1.0];
                    d.emissive = a.color;
                    d.emissive_strength = 1.6;
                    d.cast_shadow = false;
                    active_draws.push(d);
                }
                other => {
                    if let Some(cm) = lib.custom_models.get(other) {
                        let hop = a.walk_phase.sin().abs() * 0.07 * a.speed_blend * a.scale;
                        active_draws.push(HumanoidRig::ground_decal_draw(
                            cast.contact_mesh, renderer.soft_shadow_texture(), &scene.hf,
                            a.pos.x, a.pos.z, -100.0, (cm.radius * 1.15).max(0.45) * a.scale, 0.46,
                        ));
                        let xm = Mat4::trs(
                            a.pos + Vec3::new(0.0, a.y_offset + hop, 0.0),
                            a.yaw, 0.0, 0.0,
                            Vec3::new(a.scale * a.scale_xyz[0], a.scale * a.scale_xyz[1], a.scale * a.scale_xyz[2]),
                        );
                        cm.emit(xm, a.pos.y, a.color, 0.0, active_draws);
                    } else if let Some(rig) = cast.humanoids.get(other).or_else(|| cast.humanoids.get("ranger")) {
                        let wk = WeaponKind::from_name(&a.weapon);
                        let wmesh = cast.weapon_mesh(wk);
                        let pose = HumanoidPose {
                            pos: a.pos + Vec3::new(0.0, a.y_offset, 0.0),
                            yaw: a.yaw,
                            walk_phase: a.walk_phase,
                            speed_blend: a.speed_blend,
                            chop_t: if a.swing_t > 0.0 { 1.0 - (a.swing_t / 0.32).clamp(0.0, 1.0) } else { 0.0 },
                            time: sim_time,
                            scale: a.scale,
                        };
                        rig.emit_styled_scaled(
                            &pose,
                            BodyScale { sx: a.scale_xyz[0], sy: a.scale_xyz[1], sz: a.scale_xyz[2] },
                            &scene.hf,
                            wmesh,
                            wk.is_gun(),
                            [a.color[0], a.color[1], a.color[2], 1.0],
                            flash_em.0,
                            flash_em.1,
                            a.fast_lod && handheld,
                            active_draws,
                        );
                    }
                }
            }
        }

        // P1 Dynamic FX Batching: pack all projectiles, beams, rings, tactics tiles & loot pillars
        // into <= 8 streaming GPU draw calls (1 draw per unique emissive color bucket!).
        fx_pool.begin_frame();
        for pr in projectiles {
            let pm = Mat4::trs(pr.pos, 0.0, 0.0, 0.0, Vec3::new(pr.scale, pr.scale, pr.scale));
            if !fx_pool.push_mesh(&cast.orb_cpu, pm, pr.color, 2.4, false) {
                let mut d = DrawItem::opaque(cast.orb_mesh, pm, MaterialKind::Solid, pr.pos.y);
                d.tint = [pr.color[0], pr.color[1], pr.color[2], 1.0];
                d.emissive = pr.color;
                d.emissive_strength = 2.4;
                d.cast_shadow = false;
                active_draws.push(d);
            }
        }
        for b in beams {
            let diff = b.p1 - b.p0;
            let len = diff.length();
            if len < 0.05 {
                continue;
            }
            let yaw = diff.x.atan2(diff.z);
            let horiz = diff.x.hypot(diff.z);
            let pitch = (-diff.y).atan2(horiz.max(1e-4));
            let bm = Mat4::translation(b.p0)
                .mul(Mat4::rotation_y(yaw))
                .mul(Mat4::rotation_x(pitch))
                .mul(Mat4::scale(Vec3::new(b.width, b.width, len)));
            if !fx_pool.push_mesh(&cast.beam_cpu, bm, b.color, 2.4, false) {
                let mut d = DrawItem::opaque(cast.beam_mesh, bm, MaterialKind::Solid, b.p0.y);
                d.tint = [b.color[0], b.color[1], b.color[2], 1.0];
                d.emissive = b.color;
                d.emissive_strength = 2.4;
                d.cast_shadow = false;
                active_draws.push(d);
            }
        }
        for r in rings {
            let ry = scene.walkable_height_at(r.x, r.z);
            let rm = Mat4::trs(Vec3::new(r.x, ry + 0.02, r.z), 0.0, 0.0, 0.0, Vec3::new(r.radius, 1.0, r.radius));
            if !fx_pool.push_mesh(&cast.ring_cpu, rm, r.color, 1.9, true) {
                let mut d = DrawItem::opaque(cast.ring_mesh, rm, MaterialKind::Solid, ry);
                d.tint = [r.color[0], r.color[1], r.color[2], 1.0];
                d.emissive = r.color;
                d.emissive_strength = 1.9;
                d.double_sided = true;
                d.cast_shadow = false;
                active_draws.push(d);
            }
        }
        for tl in tiles {
            let ty = scene.walkable_height_at(tl.x, tl.z);
            let y_lift = if tl.size > 1.88 { 0.048 } else { 0.032 };
            let tm = Mat4::trs(Vec3::new(tl.x, ty + y_lift, tl.z), 0.0, 0.0, 0.0, Vec3::new(tl.size, 1.0, tl.size));
            if !fx_pool.push_mesh(&cast.tile_cpu, tm, tl.color, 1.45, false) {
                let mut d = DrawItem::opaque(cast.tile_mesh, tm, MaterialKind::Solid, ty);
                d.tint = [tl.color[0], tl.color[1], tl.color[2], 0.85];
                d.emissive = tl.color;
                d.emissive_strength = 1.45;
                d.cast_shadow = false;
                active_draws.push(d);
            }
        }
        for lb in loot_beams {
            let ry = scene.walkable_height_at(lb.x, lb.z);
            let lm = Mat4::trs(Vec3::new(lb.x, ry, lb.z), sim_time * 1.4, 0.0, 0.0, Vec3::new(1.0, lb.height, 1.0));
            if !fx_pool.push_mesh(&cast.loot_beam_cpu, lm, lb.color, 2.3, false) {
                let mut d = DrawItem::opaque(cast.loot_beam_mesh, lm, MaterialKind::Solid, ry);
                d.tint = [lb.color[0], lb.color[1], lb.color[2], 0.55];
                d.emissive = lb.color;
                d.emissive_strength = 2.3;
                d.cast_shadow = false;
                active_draws.push(d);
            }
        }
        fx_pool.flush(gpu, renderer, active_draws);

        part_list.clear();
        for p in puffs {
            let u = (p.age / p.life).clamp(0.0, 1.0);
            let alpha = (1.0 - u) * (u * 5.0).min(1.0) * if p.additive { 0.88 } else { 0.45 };
            part_list.push(Particle {
                pos: p.pos,
                size: p.base_size * (0.75 + u * 1.0),
                color: [p.color[0], p.color[1], p.color[2], alpha],
                additive: p.additive,
            });
        }

        renderer.hud.begin();
        let draw_custom = |hud: &mut gizbox::render::HudCanvas| {
            for item in custom_ui {
                match item {
                    CustomUiDraw::Rect { x, y, w, h, color } => hud.rect(*x, *y, *w, *h, *color),
                    CustomUiDraw::Panel { x, y, w, h, bg, border, border_w } => {
                        hud.bordered_panel(*x, *y, *w, *h, *bg, *border, *border_w);
                    }
                    CustomUiDraw::Text { x, y, size, text, color, centered } => {
                        if *centered {
                            hud.text_centered(*x, *y, *size, text, *color);
                        } else {
                            hud.text(*x, *y, *size, text, *color);
                        }
                    }
                    CustomUiDraw::Image { path, x, y, w, h, alpha } => {
                        if let Some(&tid) = ui_textures.get(path) {
                            hud.image(tid, *x, *y, *w, *h, [1.0, 1.0, 1.0, *alpha]);
                        }
                    }
                }
            }
        };
        if ui.is_modal_open() {
            draw_custom(&mut renderer.hud);
            ui.draw(&mut renderer.hud, vp, focus_pos, vw, vh);
        } else {
            ui.draw(&mut renderer.hud, vp, focus_pos, vw, vh);
            draw_custom(&mut renderer.hud);
        }
        renderer.render_frame(gpu, target, vw, vh, sim_time, camera, lighting, active_draws, part_list);
    };

    let mut active_draws: Vec<DrawItem> = Vec::with_capacity(192);
    let mut part_list: Vec<Particle> = Vec::with_capacity(128);

    // Step simulation helper shared between headless `--shot` and live loop
    #[allow(clippy::too_many_arguments)]
    let step_sim = |dt: f32,
                    players: [PlayerInputSnap; 2],
                    pad_count: usize,
                    coop_shared: bool,
                    sim_time: &mut f32,
                    scene: &mut ScriptScene,
                    lib: &mut PrefabLibrary,
                    gpu: &mut GfxDevice,
                    renderer: &mut GizboxRenderer,
                    ui: &mut UiSystem,
                    custom_ui: &mut Vec<CustomUiDraw>,
                    ui_textures: &mut HashMap<String, TextureId>,
                    audio: &mut AudioSystem,
                    screen_w: u32,
                    screen_h: u32,
                    actors: &mut Vec<RuntimeActor>,
                    projectiles: &mut Vec<Projectile>,
                    puffs: &mut Vec<FxPuff>,
                    beams: &mut Vec<FrameBeam>,
                    rings: &mut Vec<FrameRing>,
                    tiles: &mut Vec<FrameTile>,
                    loot_beams: &mut Vec<FrameLootBeam>,
                    light_overrides: &mut [Option<PointLight>; 2],
                    lighting_preset: &mut String,
                    time_mode: &mut u8,
                    cam_target_desired: &mut Vec3,
                    cam_dist_desired: &mut f32,
                    cam_pitch_desired: &mut f32,
                    cam_yaw_desired: &mut f32,
                    camera: &mut IsoCamera,
                    shake_intensity: &mut f32,
                    shake_timer: &mut f32,
                    hitstop_timer: &mut f32,
                    rng_seq: &mut i32,
                    quit_requested: &mut bool,
                    fox_skel: &mut SkeletonInstance|
     -> Result<(), String> {
        beams.clear();
        rings.clear();
        tiles.clear();
        loot_beams.clear();
        custom_ui.clear();
        *light_overrides = [None, None];
        *sim_time += dt;

        // Tick actor timers & knockback
        let others: Vec<(u64, f32, f32, f32)> = actors
            .iter()
            .filter(|a| a.alive)
            .map(|a| (a.id, a.pos.x, a.pos.z, a.radius))
            .collect();
        for a in actors.iter_mut() {
            if a.swing_t > 0.0 { a.swing_t = (a.swing_t - dt).max(0.0); }
            if a.flash_t > 0.0 { a.flash_t = (a.flash_t - dt).max(0.0); }
            if a.knock_vel.length() > 0.08 {
                let nx = a.pos.x + a.knock_vel.x * dt;
                let nz = a.pos.z + a.knock_vel.y * dt;
                move_actor_with_collision(a, nx, nz, scene, &others);
                let damp = 1.0 - (dt * 9.0).min(0.95);
                a.knock_vel = Vec2::new(a.knock_vel.x * damp, a.knock_vel.y * damp);
            }
        }
        fox_skel.update(&fox_model, dt, 10.0, handheld);

        // Tick projectiles & collision against walls + actors
        let mut proj_hits: Vec<(String, u64, f32, f32)> = Vec::new();
        let mut pending_damaged: Vec<(u64, f32, String, String, f32)> = Vec::new();
        let mut pending_died: Vec<(u64, String, String, f32, f32)> = Vec::new();
        let cols = scene.world.colliders();
        let mut i = 0;
        while i < projectiles.len() {
            let mut remove = false;
            {
                let pr = &mut projectiles[i];
                pr.pos.x += pr.vx * dt;
                pr.pos.z += pr.vz * dt;
                pr.life -= dt;
                if pr.life <= 0.0
                    || pr.pos.x < scene.hf.min_x + 0.8
                    || pr.pos.x > scene.hf.max_x - 0.8
                    || pr.pos.z < scene.hf.min_z + 0.8
                    || pr.pos.z > scene.hf.max_z - 0.8
                {
                    remove = true;
                }
                if !remove {
                    for c in &cols {
                        let d = (pr.pos.x - c.x).hypot(pr.pos.z - c.z);
                        if d < c.radius + pr.radius * 0.7 {
                            spawn_fx_burst(puffs, "spark", pr.pos.x, pr.pos.y, pr.pos.z, 5);
                            remove = true;
                            break;
                        }
                    }
                }
                if !remove {
                    for a in actors.iter_mut() {
                        if !a.alive || a.id == pr.owner || a.team == pr.team || a.team == "loot" || a.team == "neutral" {
                            continue;
                        }
                        if pr.hit_ids.contains(&a.id) {
                            continue;
                        }
                        let d = (pr.pos.x - a.pos.x).hypot(pr.pos.z - a.pos.z);
                        if d < a.radius + pr.radius {
                            pr.hit_ids.push(a.id);
                            a.hp -= pr.damage;
                            a.flash_t = 0.14;
                            let vlen = pr.vx.hypot(pr.vz).max(0.1);
                            a.knock_vel = Vec2::new((pr.vx / vlen) * 2.2, (pr.vz / vlen) * 2.2);
                            let col = if a.team == "player" { [1.0, 0.34, 0.28, 1.0] } else { [1.0, 0.94, 0.56, 1.0] };
                            ui.push_popup(a.pos + Vec3::new(0.0, 1.65, 0.0), format!("-{:.0}", pr.damage), col);
                            spawn_fx_burst(puffs, if pr.explosive_radius > 0.1 { "explosion" } else { "spark" }, pr.pos.x, pr.pos.y, pr.pos.z, 7);
                            audio.play_sfx(if a.team == "player" { "hurt" } else { "hit" }, 0.72);
                            proj_hits.push((pr.tag.clone(), a.id, pr.pos.x, pr.pos.z));
                            pending_damaged.push((a.id, pr.damage, a.team.clone(), a.tag.clone(), a.hp));
                            if a.hp <= 0.0 {
                                a.alive = false;
                                pending_died.push((a.id, a.team.clone(), a.tag.clone(), a.pos.x, a.pos.z));
                            }
                            if !pr.pierce {
                                remove = true;
                                break;
                            }
                        }
                    }
                }
                // Explosive AoE splash on impact
                if remove && pr.explosive_radius > 0.2 {
                    let ex = pr.pos.x;
                    let ez = pr.pos.z;
                    let erad = pr.explosive_radius;
                    let edmg = pr.damage * 0.75;
                    let pteam = pr.team.clone();
                    let powner = pr.owner;
                    rings.push(FrameRing { x: ex, z: ez, radius: erad, color: [1.0, 0.56, 0.14] });
                    spawn_fx_burst(puffs, "explosion", ex, 0.5, ez, 14);
                    *shake_intensity = shake_intensity.max(0.45);
                    *shake_timer = shake_timer.max(0.18);
                    for a in actors.iter_mut() {
                        if !a.alive || a.id == powner || a.team == pteam || a.team == "loot" || a.team == "neutral" {
                            continue;
                        }
                        if pr.hit_ids.contains(&a.id) {
                            continue;
                        }
                        let d = (a.pos.x - ex).hypot(a.pos.z - ez);
                        if d <= erad + a.radius {
                            a.hp -= edmg;
                            a.flash_t = 0.16;
                            ui.push_popup(a.pos + Vec3::new(0.0, 1.65, 0.0), format!("-{:.0}", edmg), [1.0, 0.68, 0.22, 1.0]);
                            pending_damaged.push((a.id, edmg, a.team.clone(), a.tag.clone(), a.hp));
                            if a.hp <= 0.0 {
                                a.alive = false;
                                pending_died.push((a.id, a.team.clone(), a.tag.clone(), a.pos.x, a.pos.z));
                            }
                        }
                    }
                }
            }
            if remove {
                projectiles.swap_remove(i);
            } else {
                i += 1;
            }
        }

        // Update particles
        for p in puffs.iter_mut() {
            p.age += dt;
            p.pos += p.vel * dt;
        }
        puffs.retain(|p| p.age < p.life);

        // Push fresh snapshot & invoke Lua callbacks
        let first_p = actors.iter().find(|a| a.team == "player" && a.alive);
        script.set_snapshot(ScriptSnapshot {
            player_x: first_p.map_or(0.0, |a| a.pos.x),
            player_y: first_p.map_or(0.0, |a| a.pos.y),
            player_z: first_p.map_or(0.0, |a| a.pos.z),
            player_yaw: first_p.map_or(0.0, |a| a.yaw),
            scene_name: scene.spec.name.clone(),
            time_mode: *time_mode,
            prop_count: scene.world.prop_count(),
            visible_chunks: scene.chunk_draws.len(),
            fps: ui.last_fps,
            sim_time: *sim_time,
            pad_count,
            coop_shared,
            screen_w,
            screen_h,
            players,
            actors: make_actor_snaps(actors),
            props: make_prop_snaps(&scene.world),
        });

        for (tag, tid, x, z) in proj_hits {
            let _ = script.call_projectile_hit(&tag, tid, x, z);
        }
        for (id, dmg, team, tag, hp_left) in pending_damaged.drain(..) {
            let _ = script.call_actor_damaged(id, dmg, &team, &tag, hp_left);
        }
        for (id, team, tag, x, z) in pending_died.drain(..) {
            let _ = script.call_actor_died(id, &team, &tag, x, z);
        }
        let _ = script.call_update(dt);

        process_cmds(
            script.drain_commands(), scene, lib, gpu, renderer, ui, custom_ui, ui_textures, audio, actors, projectiles, puffs,
            beams, rings, tiles, loot_beams, light_overrides, lighting_preset, time_mode,
            cam_target_desired, cam_dist_desired, cam_pitch_desired, cam_yaw_desired,
            shake_intensity, shake_timer, hitstop_timer, rng_seq, quit_requested,
            &mut pending_damaged, &mut pending_died,
        )?;
        // Dispatch deaths triggered by synchronous MeleeArc / DamageActor right away
        for (id, dmg, team, tag, hp_left) in pending_damaged.drain(..) {
            let _ = script.call_actor_damaged(id, dmg, &team, &tag, hp_left);
        }
        for (id, team, tag, x, z) in pending_died.drain(..) {
            let _ = script.call_actor_died(id, &team, &tag, x, z);
        }
        let follow_cmds = script.drain_commands();
        if !follow_cmds.is_empty() {
            process_cmds(
                follow_cmds, scene, lib, gpu, renderer, ui, custom_ui, ui_textures, audio, actors, projectiles, puffs,
                beams, rings, tiles, loot_beams, light_overrides, lighting_preset, time_mode,
                cam_target_desired, cam_dist_desired, cam_pitch_desired, cam_yaw_desired,
                shake_intensity, shake_timer, hitstop_timer, rng_seq, quit_requested,
                &mut pending_damaged, &mut pending_died,
            )?;
        }

        // Smooth camera follow + smooth shortest-arc yaw orbit + screen shake
        camera.target = camera.target.lerp(*cam_target_desired, (dt * 7.0).min(1.0));
        camera.distance += (*cam_dist_desired - camera.distance) * (dt * 6.0).min(1.0);
        camera.pitch += (*cam_pitch_desired - camera.pitch) * (dt * 6.0).min(1.0);
        let mut yaw_diff = *cam_yaw_desired - camera.yaw;
        while yaw_diff > PI { yaw_diff -= TAU; }
        while yaw_diff < -PI { yaw_diff += TAU; }
        camera.yaw += yaw_diff * (dt * 8.0).min(1.0);
        if *shake_timer > 0.0 {
            *shake_timer = (*shake_timer - dt).max(0.0);
            let sx = (*sim_time * 57.0).sin() * *shake_intensity;
            let sz = (*sim_time * 73.0).cos() * *shake_intensity;
            camera.target.x += sx;
            camera.target.z += sz;
            *shake_intensity *= (1.0 - dt * 6.0).max(0.0);
        }

        // Remove dead enemy/loot actors from memory after death callbacks ran
        actors.retain(|a| a.alive || a.team == "player");
        Ok(())
    };

    // Headless automated multi-shot verification (`--shot <dir>`) for ANY scripted `.gbx` game!
    if let Some(shot_dir) = opts.shot_dir.clone() {
        fs::create_dir_all(&shot_dir).map_err(|e| format!("create shot dir: {e}"))?;
        let shot_rt = gpu.create_render_target(&RenderTargetDesc {
            width: win_w,
            height: win_h,
            with_depth: true,
            sampler: SamplerDesc::linear_clamp(),
            label: "gizbox_scripted_shot_rt",
        })?;

        let shot_plan: &[(&str, usize, [PlayerInputSnap; 2])] = &[
            ("01_opening", 10, [PlayerInputSnap::default(); 2]),
            (
                "02_action",
                28,
                [
                    PlayerInputSnap { move_x: 0.85, move_y: 0.45, aim_x: 0.85, aim_y: 0.35, a: true, a_pressed: true, ..Default::default() },
                    PlayerInputSnap { move_x: -0.75, move_y: 0.55, a: true, a_pressed: true, ..Default::default() },
                ],
            ),
            (
                "03_showcase",
                32,
                [
                    PlayerInputSnap { move_x: 0.25, move_y: 0.85, aim_x: 0.0, aim_y: 1.0, x: true, x_pressed: true, y: true, y_pressed: true, a: true, ..Default::default() },
                    PlayerInputSnap { move_x: -0.35, move_y: 0.85, a: true, ..Default::default() },
                ],
            ),
        ];

        for &(name, steps, mut p_in) in shot_plan {
            for s in 0..steps {
                let mut cur_in = p_in;
                if s > 0 {
                    for pi in 0..2 {
                        cur_in[pi].a_pressed = s % 10 == 0 && p_in[pi].a;
                        cur_in[pi].x_pressed = false;
                        cur_in[pi].y_pressed = s == 14 && p_in[pi].y;
                    }
                }
                step_sim(
                    1.0 / 30.0, cur_in, 1, true, &mut sim_time, &mut scene, &mut lib, &mut gpu, &mut renderer,
                    &mut ui, &mut custom_ui, &mut ui_textures, &mut audio, win_w, win_h,
                    &mut actors, &mut projectiles, &mut puffs, &mut beams,
                    &mut rings, &mut tiles, &mut loot_beams, &mut light_overrides, &mut lighting_preset,
                    &mut time_mode, &mut cam_target_desired, &mut cam_dist_desired, &mut cam_pitch_desired,
                    &mut cam_yaw_desired, &mut camera, &mut shake_intensity, &mut shake_timer, &mut hitstop_timer,
                    &mut rng_seq, &mut quit_requested, &mut fox_skel,
                )?;
                ui.update(1.0 / 30.0, UiInput::default());
                p_in[0].x_pressed = false;
            }
            let lighting = lighting_for_preset(&lighting_preset, time_mode, &scene.torch_positions, &light_overrides, camera.target, sim_time);
            build_and_render(
                &mut gpu, &mut renderer, &lib, &mut fx_pool, Some(shot_rt), win_w, win_h, sim_time, &camera, &lighting,
                &scene, &actors, &projectiles, &beams, &rings, &tiles, &loot_beams, &puffs, &fox_skel,
                &mut fox_verts, &mut ui, &custom_ui, &ui_textures, &mut active_draws, &mut part_list,
            );
            gpu.commit();
            let out_ppm = shot_dir.join(format!("{name}.ppm"));
            gpu.save_target_ppm(shot_rt, win_w, win_h, &out_ppm)?;
            println!(
                "[gizbox] shot {} ({}x{}) draws={} tris={}",
                out_ppm.display(), win_w, win_h, renderer.last_draw_calls, renderer.last_triangles
            );
        }

        gpu.destroy_render_target(shot_rt);
        fx_pool.destroy(&mut gpu, &renderer);
        for (_, tid) in ui_textures.drain() {
            gpu.destroy_texture(tid);
        }
        scene.destroy_chunks(&mut gpu, &renderer);
        renderer.destroy_mesh(&mut gpu, fox_gpu_mesh);
        renderer.destroy(&mut gpu);
        return Ok(());
    }

    // Interactive / Bench Main Loop
    let mut input_host = InputHost::new();
    let mut multi_in = MultiInputState::default();
    let mut frame_count = 0u32;
    let mut fps_frames = 0u32;
    let mut fps_window_start = Instant::now();
    let mut cpu_ms_accum = 0.0f64;
    let mut last_tick = Instant::now();

    'main: loop {
        let frame_start = Instant::now();
        let raw_dt = frame_start.duration_since(last_tick).as_secs_f32();
        last_tick = frame_start;
        let dt = raw_dt.clamp(0.001, 0.05);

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
                _ => {}
            }
        }

        let (players, pad_count, exit_chord, edge_start, edge_select, ui_in) =
            read_multi_input(&mut multi_in, &win, &mut input_host, &input_mode, coop_shared);
        if exit_chord {
            break 'main;
        }
        if edge_select {
            if input_mode == "coop" && pad_count < 2 {
                coop_shared = !coop_shared;
                ui.toast(
                    if coop_shared {
                        "双人模式：单机左右双摇杆同时操控"
                    } else {
                        "双人模式：单手切换操控（[L1]换人）"
                    },
                    2.4,
                );
            } else {
                audio.toggle_mute(&win);
                ui.toast(if audio.is_muted() { "声音已静音" } else { "声音已恢复" }, 1.6);
            }
        }

        if edge_start && !ui.is_modal_open() {
            ui.open_pause(save_store.exists("slot1"));
            audio.play_sfx("ui_ok", 0.65);
        } else if ui.is_modal_open() {
            if ui_in.up || ui_in.down || ui_in.left || ui_in.right {
                audio.play_sfx("ui_move", 0.6);
            }
            if ui_in.confirm { audio.play_sfx("ui_ok", 0.72); }
            else if ui_in.cancel { audio.play_sfx("ui_cancel", 0.68); }
            let evs = ui.update(dt, ui_in);
            for ev in &evs {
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
            let ui_cmds = script.drain_commands();
            if !ui_cmds.is_empty() {
                process_cmds(
                    ui_cmds, &mut scene, &mut lib, &mut gpu, &mut renderer, &mut ui,
                    &mut custom_ui, &mut ui_textures, &mut audio, &mut actors, &mut projectiles,
                    &mut puffs, &mut beams, &mut rings, &mut tiles, &mut loot_beams,
                    &mut light_overrides, &mut lighting_preset, &mut time_mode,
                    &mut cam_target_desired, &mut cam_dist_desired, &mut cam_pitch_desired,
                    &mut cam_yaw_desired, &mut shake_intensity, &mut shake_timer,
                    &mut hitstop_timer, &mut rng_seq, &mut quit_requested,
                    &mut pending_damaged, &mut pending_died,
                )?;
            }
        } else {
            ui.update(dt, UiInput::default());
            if hitstop_timer > 0.0 {
                hitstop_timer = (hitstop_timer - dt).max(0.0);
            } else {
                step_sim(
                    dt, players, pad_count, coop_shared, &mut sim_time, &mut scene, &mut lib, &mut gpu,
                    &mut renderer, &mut ui, &mut custom_ui, &mut ui_textures, &mut audio, dw as u32, dh as u32,
                    &mut actors, &mut projectiles, &mut puffs,
                    &mut beams, &mut rings, &mut tiles, &mut loot_beams, &mut light_overrides,
                    &mut lighting_preset, &mut time_mode, &mut cam_target_desired,
                    &mut cam_dist_desired, &mut cam_pitch_desired, &mut cam_yaw_desired, &mut camera,
                    &mut shake_intensity, &mut shake_timer, &mut hitstop_timer, &mut rng_seq,
                    &mut quit_requested, &mut fox_skel,
                )?;
            }
        }

        if quit_requested {
            break 'main;
        }

        audio.set_listener(camera.target.x, camera.target.z, 0.55, 0.35, 0.0);
        audio.pump(&win, dt);

        let cur_w = dw as u32;
        let cur_h = dh as u32;
        let lighting = lighting_for_preset(
            &lighting_preset, time_mode, &scene.torch_positions, &light_overrides, camera.target, sim_time,
        );
        let cpu_before = Instant::now();
        build_and_render(
            &mut gpu, &mut renderer, &lib, &mut fx_pool, None, cur_w, cur_h, sim_time, &camera, &lighting,
            &scene, &actors, &projectiles, &beams, &rings, &tiles, &loot_beams, &puffs, &fox_skel,
            &mut fox_verts, &mut ui, &custom_ui, &ui_textures, &mut active_draws, &mut part_list,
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
                    "[gizbox] {:.1} FPS ({:.1} ms | cpu={:.1} ms) | draws={} | tris={} | actors={} | scene={}",
                    fps, avg_ms, avg_cpu, renderer.last_draw_calls, renderer.last_triangles, actors.len(), scene.spec.name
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

    fx_pool.destroy(&mut gpu, &renderer);
    for (_, tid) in ui_textures.drain() {
        gpu.destroy_texture(tid);
    }
    scene.destroy_chunks(&mut gpu, &renderer);
    renderer.destroy_mesh(&mut gpu, fox_gpu_mesh);
    renderer.destroy(&mut gpu);
    Ok(())
}
