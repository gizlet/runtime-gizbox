//! Sandboxed Lua 5.4 scripting engine (`mlua` vendored) exposing the open `gbx.*` Creator API
//! for standalone `.gbx` games running on `runtime-gizbox` (Adventure, Co-op Puzzle, Dungeon ARPG,
//! Twin-Stick Shooter, and more).

pub mod save;

pub use save::SaveStore;

use gizbox_ui::{
    DialogChoice, DialogSpec, HudStats, MenuItemSpec, MenuPanelSpec, SkillSlotHud, TradeLineItem,
    TradeSpec, UiEvent,
};
use mlua::{Function, Lua, LuaSerdeExt, Table, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Per-player input snapshot (supports 2 physical gamepads OR single-handheld dual-stick co-op!).
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerInputSnap {
    pub move_x: f32,
    pub move_y: f32,
    pub aim_x: f32,
    pub aim_y: f32,
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub l1: bool,
    pub r1: bool,
    pub l2: bool,
    pub r2: bool,
    pub a_pressed: bool,
    pub b_pressed: bool,
    pub x_pressed: bool,
    pub y_pressed: bool,
    pub l1_pressed: bool,
    pub r1_pressed: bool,
    pub l2_pressed: bool,
    pub r2_pressed: bool,
    pub up_pressed: bool,
    pub down_pressed: bool,
    pub left_pressed: bool,
    pub right_pressed: bool,
}

/// Read-only snapshot of a dynamic runtime actor exposed to Lua (`gbx.actor.get/list`).
#[derive(Clone, Debug)]
pub struct ActorSnap {
    pub id: u64,
    pub model: String,
    pub team: String,
    pub tag: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub radius: f32,
    pub alive: bool,
    pub weapon: String,
}

/// Read-only snapshot of an interactable world prop exposed to Lua (`gbx.world.nearest_prop`).
#[derive(Clone, Debug)]
pub struct PropSnap {
    pub id: u64,
    pub prefab: String,
    pub tag: String,
    pub label: String,
    pub x: f32,
    pub z: f32,
    pub hp: i32,
}

/// Read-only per-frame engine snapshot exposed to Lua scripts via `gbx.state()`, `gbx.input.*`, `gbx.actor.*`.
#[derive(Clone, Debug, Default)]
pub struct ScriptSnapshot {
    pub player_x: f32,
    pub player_y: f32,
    pub player_z: f32,
    pub player_yaw: f32,
    pub scene_name: String,
    pub time_mode: u8,
    pub prop_count: usize,
    pub visible_chunks: usize,
    pub fps: f32,
    pub sim_time: f32,
    pub pad_count: usize,
    pub coop_shared: bool,
    pub screen_w: u32,
    pub screen_h: u32,
    pub players: [PlayerInputSnap; 2],
    pub actors: Vec<ActorSnap>,
    pub props: Vec<PropSnap>,
}

/// Specification for spawning a dynamic actor via `gbx.actor.spawn({...})`.
#[derive(Clone, Debug)]
pub struct SpawnActorCmd {
    pub id: u64,
    pub model: String,
    pub team: String,
    pub tag: String,
    pub x: f32,
    pub z: f32,
    pub y_offset: f32,
    pub yaw: f32,
    pub scale: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub radius: f32,
    pub weapon: String,
    pub color: [f32; 3],
    pub label: Option<String>,
    pub show_hp: bool,
    pub fast_lod: bool,
}

/// Commands queued by Lua scripts and executed cleanly by the engine loop.
#[derive(Clone, Debug)]
pub enum EngineCommand {
    LoadScene {
        path: String,
        spawn: Option<[f32; 2]>,
    },
    PlaceProp {
        prefab: String,
        x: f32,
        z: f32,
        yaw: f32,
        scale: f32,
        collider_radius: f32,
        hp: i32,
        interact_tag: Option<String>,
        interact_label: Option<String>,
    },
    RemoveProp {
        id: u64,
    },
    RemovePropsByTag {
        tag: String,
    },
    DamageProp {
        id: u64,
        damage: i32,
    },
    SetTimeMode(u8),
    SetLightingPreset(String),
    SpawnParticles {
        kind: String,
        x: f32,
        y: f32,
        z: f32,
        count: usize,
    },
    PlayCompanionAnim {
        clip: String,
        looping: bool,
    },
    // Generic v0.3 Actor Commands
    SpawnActor(SpawnActorCmd),
    DespawnActor {
        id: u64,
    },
    ClearActors,
    SetActorPos {
        id: u64,
        x: f32,
        z: f32,
        yaw: Option<f32>,
    },
    MoveActor {
        id: u64,
        dx: f32,
        dz: f32,
        dt: f32,
        face_move: bool,
    },
    MoveActorToward {
        id: u64,
        tx: f32,
        tz: f32,
        speed: f32,
        dt: f32,
    },
    SetActorWeapon {
        id: u64,
        weapon: String,
    },
    SetActorModel {
        id: u64,
        model: String,
    },
    SetActorAnim {
        id: u64,
        speed_blend: f32,
        swing_t: Option<f32>,
        flash_t: Option<f32>,
    },
    SetActorHp {
        id: u64,
        hp: f32,
        max_hp: Option<f32>,
    },
    SetActorColor {
        id: u64,
        color: [f32; 3],
    },
    SetActorLabel {
        id: u64,
        label: Option<String>,
    },
    SetActorScaleXyz {
        id: u64,
        sx: f32,
        sy: f32,
        sz: f32,
    },
    SetActorYOffset {
        id: u64,
        y_off: f32,
    },
    DamageActor {
        id: u64,
        amount: f32,
        knock_x: f32,
        knock_z: f32,
        is_crit: bool,
    },
    // Generic v0.3 Combat Commands
    MeleeArc {
        attacker: u64,
        x: f32,
        z: f32,
        yaw: f32,
        radius: f32,
        arc_deg: f32,
        damage: f32,
        knockback: f32,
        target_team: String,
        crit_chance: f32,
        color: [f32; 3],
    },
    SpawnProjectile {
        owner: u64,
        team: String,
        tag: String,
        x: f32,
        y: f32,
        z: f32,
        vx: f32,
        vz: f32,
        radius: f32,
        damage: f32,
        life: f32,
        color: [f32; 3],
        scale: f32,
        pierce: bool,
        explosive_radius: f32,
    },
    // Generic v0.3 FX & Camera Commands
    DrawBeam {
        x0: f32,
        y0: f32,
        z0: f32,
        x1: f32,
        y1: f32,
        z1: f32,
        color: [f32; 3],
        width: f32,
    },
    DrawRing {
        x: f32,
        z: f32,
        radius: f32,
        color: [f32; 3],
    },
    DrawTile {
        x: f32,
        z: f32,
        size: f32,
        color: [f32; 3],
    },
    DrawLootBeam {
        x: f32,
        z: f32,
        color: [f32; 3],
        height: f32,
    },
    SetLight {
        slot: u8,
        x: f32,
        y: f32,
        z: f32,
        radius: f32,
        color: [f32; 3],
        intensity: f32,
    },
    CameraShake {
        intensity: f32,
        duration: f32,
    },
    Hitstop {
        secs: f32,
    },
    SetCamera {
        x: f32,
        y: f32,
        z: f32,
        distance: Option<f32>,
        pitch_deg: Option<f32>,
        yaw: Option<f32>,
    },
    FollowCameraPair {
        x1: f32,
        z1: f32,
        x2: f32,
        z2: f32,
        min_dist: f32,
        max_dist: f32,
    },
    // UI & Audio Commands
    OpenDialog(DialogSpec),
    OpenMenu(MenuPanelSpec),
    OpenTrade(TradeSpec),
    CloseUi,
    SetHud(HudStats),
    SetMinimapVisible(bool),
    Toast {
        text: String,
        secs: f32,
    },
    Popup {
        x: f32,
        y: f32,
        z: f32,
        text: String,
        color: [f32; 4],
    },
    PlaySfx {
        name: String,
        volume: f32,
    },
    PlaySfx3d {
        name: String,
        x: f32,
        z: f32,
        volume: f32,
    },
    StartBgm {
        gain: f32,
        theme: String,
    },
    PlayBgmFile {
        path: String,
        gain: f32,
    },
    PlaySfxFile {
        path: String,
        volume: f32,
    },
    // P0 Free-Form Immediate 2D Canvas & Custom Image UI Commands
    UiDrawRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
    },
    UiDrawPanel {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        bg: [f32; 4],
        border: [f32; 4],
        border_w: f32,
    },
    UiDrawText {
        x: f32,
        y: f32,
        size: f32,
        text: String,
        color: [f32; 4],
        centered: bool,
    },
    UiDrawImage {
        path: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
    },
    RequestQuit,
}

/// Built-in cast metadata exposed to Lua `gbx.cast.list()`.
const CAST_LIST_META: &[(&str, &str, &str, &str)] = &[
    ("ranger", "小猎人 · 林恩", "探险/生存主角", "axe"),
    ("merchant", "商队老板 · 老周", "商人/NPC向导", "staff"),
    ("spark_red", "星火 · 焰红", "双人合作主角 A", "wrench"),
    ("spark_cyan", "星火 · 蔚蓝", "双人合作主角 B", "wrench"),
    ("knight", "余烬骑士 · 艾伦", "近战 ARPG 主角", "sword"),
    ("mage", "星辉法师 · 莉娜", "法术 ARPG 主角", "staff"),
    ("gunner", "霓虹特工 · 凯", "双摇杆枪战主角", "blaster"),
    ("fox", "灵狐伙伴 · 绒尾", "glTF 骨骼伙伴", "none"),
    ("skeleton", "骸骨战士", "地牢/近战敌人", "sword"),
    ("slime", "晶核史莱姆", "弹性史莱姆怪物", "none"),
    ("drone", "安保机兵", "悬浮射击无人机", "none"),
    ("boss_golem", "黑曜石巨像", "大型 Boss 单位", "greatsword"),
    ("chef", "寿司主厨", "餐厅主厨/NPC", "none"),
    ("rogue", "夜宵游侠 · 旅人", "敏捷/大胃王主角", "none"),
    ("hen", "农场小鸡", "温顺动物单位", "none"),
    ("sheep", "棉绒小羊", "温顺牧场动物", "none"),
    ("deer", "林间小鹿", "机警野生动物", "none"),
    ("boar", "丛林野猪", "冲锋野生动物", "none"),
    ("wolf", "深林灰狼", "凶猛/可驯服护卫", "none"),
    ("plate", "回转寿司盘", "可染色美食/道具盘", "none"),
];

fn actor_to_table(lua: &Lua, a: &ActorSnap) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("id", a.id)?;
    t.set("model", a.model.as_str())?;
    t.set("team", a.team.as_str())?;
    t.set("tag", a.tag.as_str())?;
    t.set("x", a.x)?;
    t.set("y", a.y)?;
    t.set("z", a.z)?;
    t.set("yaw", a.yaw)?;
    t.set("hp", a.hp)?;
    t.set("max_hp", a.max_hp)?;
    t.set("radius", a.radius)?;
    t.set("alive", a.alive)?;
    t.set("weapon", a.weapon.as_str())?;
    Ok(t)
}

fn read_rgb(tbl: &Table, key: &str, default: [f32; 3]) -> [f32; 3] {
    tbl.get::<Table>(key)
        .ok()
        .map(|c| {
            [
                c.get(1).unwrap_or(default[0]),
                c.get(2).unwrap_or(default[1]),
                c.get(3).unwrap_or(default[2]),
            ]
        })
        .unwrap_or(default)
}

/// Sandboxed Lua 5.4 runtime hosting a `.gbx` game's `scripts/main.lua`.
pub struct ScriptRuntime {
    lua: Lua,
    commands: Rc<RefCell<Vec<EngineCommand>>>,
    snapshot: Rc<RefCell<ScriptSnapshot>>,
    height_fn: Rc<RefCell<Box<dyn Fn(f32, f32) -> f32>>>,
}

impl ScriptRuntime {
    pub fn new(save_store: SaveStore) -> Result<Self, String> {
        let lua = Lua::new();
        // Sandbox: remove OS shell/filesystem escape vectors while keeping pure Lua math/string/table/utf8/coroutine.
        {
            let globals = lua.globals();
            let _ = globals.set("io", Value::Nil);
            let _ = globals.set("dofile", Value::Nil);
            let _ = globals.set("loadfile", Value::Nil);
            if let Ok(os_tbl) = globals.get::<Table>("os") {
                let _ = os_tbl.set("execute", Value::Nil);
                let _ = os_tbl.set("remove", Value::Nil);
                let _ = os_tbl.set("rename", Value::Nil);
                let _ = os_tbl.set("exit", Value::Nil);
                let _ = os_tbl.set("getenv", Value::Nil);
                let _ = os_tbl.set("setlocale", Value::Nil);
                let _ = os_tbl.set("tmpname", Value::Nil);
            }
            if let Ok(pkg_tbl) = globals.get::<Table>("package") {
                let _ = pkg_tbl.set("loadlib", Value::Nil);
            }
        }

        let commands: Rc<RefCell<Vec<EngineCommand>>> = Rc::new(RefCell::new(Vec::new()));
        let snapshot: Rc<RefCell<ScriptSnapshot>> = Rc::new(RefCell::new(ScriptSnapshot::default()));
        let next_actor_id: Rc<Cell<u64>> = Rc::new(Cell::new(100));
        let height_fn: Rc<RefCell<Box<dyn Fn(f32, f32) -> f32>>> =
            Rc::new(RefCell::new(Box::new(|_, _| 0.0)));
        Self::install_gbx_api(&lua, &commands, &snapshot, &next_actor_id, &height_fn, save_store)
            .map_err(|e| format!("install gbx Lua API: {e}"))?;

        Ok(Self {
            lua,
            commands,
            snapshot,
            height_fn,
        })
    }

    pub fn set_height_fn(&self, f: impl Fn(f32, f32) -> f32 + 'static) {
        *self.height_fn.borrow_mut() = Box::new(f);
    }

    fn install_gbx_api(
        lua: &Lua,
        commands: &Rc<RefCell<Vec<EngineCommand>>>,
        snapshot: &Rc<RefCell<ScriptSnapshot>>,
        next_actor_id: &Rc<Cell<u64>>,
        height_fn: &Rc<RefCell<Box<dyn Fn(f32, f32) -> f32>>>,
        save_store: SaveStore,
    ) -> mlua::Result<()> {
        let gbx = lua.create_table()?;

        // gbx.state()
        {
            let snap = Rc::clone(snapshot);
            gbx.set(
                "state",
                lua.create_function(move |lua, ()| {
                    let s = snap.borrow();
                    let t = lua.create_table()?;
                    t.set("player_x", s.player_x)?;
                    t.set("player_y", s.player_y)?;
                    t.set("player_z", s.player_z)?;
                    t.set("player_yaw", s.player_yaw)?;
                    t.set("scene_name", s.scene_name.as_str())?;
                    t.set("time_mode", s.time_mode)?;
                    t.set("prop_count", s.prop_count)?;
                    t.set("visible_chunks", s.visible_chunks)?;
                    t.set("fps", s.fps)?;
                    t.set("sim_time", s.sim_time)?;
                    t.set("pad_count", s.pad_count)?;
                    t.set("coop_shared", s.coop_shared)?;
                    Ok(t)
                })?,
            )?;
        }

        // gbx.cast.list()
        let cast_tbl = lua.create_table()?;
        cast_tbl.set(
            "list",
            lua.create_function(|lua, ()| {
                let out = lua.create_table()?;
                for (i, &(id, name_zh, role, weapon)) in CAST_LIST_META.iter().enumerate() {
                    let row = lua.create_table()?;
                    row.set("id", id)?;
                    row.set("name_zh", name_zh)?;
                    row.set("role", role)?;
                    row.set("default_weapon", weapon)?;
                    out.set(i + 1, row)?;
                }
                Ok(out)
            })?,
        )?;
        gbx.set("cast", cast_tbl)?;

        // gbx.input.* (supports 1-device dual-stick co-op & 2-gamepad co-op & twin-stick!)
        let input_tbl = lua.create_table()?;
        {
            let snap = Rc::clone(snapshot);
            input_tbl.set(
                "player",
                lua.create_function(move |lua, idx: Option<usize>| {
                    let s = snap.borrow();
                    let pi = idx.unwrap_or(1).saturating_sub(1).min(1);
                    let p = s.players[pi];
                    let t = lua.create_table()?;
                    t.set("move_x", p.move_x)?;
                    t.set("move_y", p.move_y)?;
                    t.set("aim_x", p.aim_x)?;
                    t.set("aim_y", p.aim_y)?;
                    t.set("a", p.a)?;
                    t.set("b", p.b)?;
                    t.set("x", p.x)?;
                    t.set("y", p.y)?;
                    t.set("l1", p.l1)?;
                    t.set("r1", p.r1)?;
                    t.set("l2", p.l2)?;
                    t.set("r2", p.r2)?;
                    t.set("a_pressed", p.a_pressed)?;
                    t.set("b_pressed", p.b_pressed)?;
                    t.set("x_pressed", p.x_pressed)?;
                    t.set("y_pressed", p.y_pressed)?;
                    t.set("l1_pressed", p.l1_pressed)?;
                    t.set("r1_pressed", p.r1_pressed)?;
                    t.set("l2_pressed", p.l2_pressed)?;
                    t.set("r2_pressed", p.r2_pressed)?;
                    t.set("up_pressed", p.up_pressed)?;
                    t.set("down_pressed", p.down_pressed)?;
                    t.set("left_pressed", p.left_pressed)?;
                    t.set("right_pressed", p.right_pressed)?;
                    Ok(t)
                })?,
            )?;
        }
        {
            let snap = Rc::clone(snapshot);
            input_tbl.set(
                "pad_count",
                lua.create_function(move |_, ()| Ok(snap.borrow().pad_count))?,
            )?;
        }
        {
            let snap = Rc::clone(snapshot);
            input_tbl.set(
                "is_coop_shared",
                lua.create_function(move |_, ()| Ok(snap.borrow().coop_shared))?,
            )?;
        }
        gbx.set("input", input_tbl)?;

        // gbx.actor.*
        let actor_tbl = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            let snap = Rc::clone(snapshot);
            let next_id = Rc::clone(next_actor_id);
            actor_tbl.set(
                "spawn",
                lua.create_function(move |_, tbl: Table| {
                    let id = next_id.get();
                    next_id.set(id + 1);
                    let model: String = tbl.get("model").unwrap_or_else(|_| "ranger".into());
                    let team: String = tbl.get("team").unwrap_or_else(|_| "neutral".into());
                    let tag: String = tbl.get("tag").unwrap_or_else(|_| model.clone());
                    let x: f32 = tbl.get("x").unwrap_or(0.0);
                    let z: f32 = tbl.get("z").unwrap_or(0.0);
                    let y_offset: f32 = tbl.get("y_offset").unwrap_or(0.0);
                    let yaw: f32 = tbl.get("yaw").unwrap_or(0.0);
                    let scale: f32 = tbl.get("scale").unwrap_or(1.0);
                    let max_hp: f32 = tbl.get("max_hp").or_else(|_| tbl.get("hp")).unwrap_or(100.0);
                    let hp: f32 = tbl.get("hp").unwrap_or(max_hp);
                    let radius: f32 = tbl.get("radius").unwrap_or(0.42 * scale);
                    let weapon: String = tbl.get("weapon").unwrap_or_else(|_| {
                        match model.as_str() {
                            "knight" => "sword",
                            "mage" | "merchant" => "staff",
                            "gunner" => "blaster",
                            "spark_red" | "spark_cyan" => "wrench",
                            "boss_golem" => "greatsword",
                            "skeleton" => "sword",
                            "ranger" => "axe",
                            _ => "none",
                        }
                        .into()
                    });
                    let color = read_rgb(&tbl, "color", [1.0, 1.0, 1.0]);
                    let label: Option<String> = tbl.get("label").ok();
                    let show_hp: bool = tbl.get("show_hp").unwrap_or(team == "enemy");
                    let fast_lod: bool = tbl.get("fast_lod").unwrap_or(team == "enemy" && model != "boss_golem");

                    snap.borrow_mut().actors.push(ActorSnap {
                        id,
                        model: model.clone(),
                        team: team.clone(),
                        tag: tag.clone(),
                        x,
                        y: 0.0,
                        z,
                        yaw,
                        hp,
                        max_hp,
                        radius,
                        alive: true,
                        weapon: weapon.clone(),
                    });
                    q.borrow_mut().push(EngineCommand::SpawnActor(SpawnActorCmd {
                        id,
                        model,
                        team,
                        tag,
                        x,
                        z,
                        y_offset,
                        yaw,
                        scale,
                        hp,
                        max_hp,
                        radius,
                        weapon,
                        color,
                        label,
                        show_hp,
                        fast_lod,
                    }));
                    Ok(id)
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "despawn",
                lua.create_function(move |_, id: u64| {
                    snap.borrow_mut().actors.retain(|a| a.id != id);
                    q.borrow_mut().push(EngineCommand::DespawnActor { id });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "clear",
                lua.create_function(move |_, ()| {
                    snap.borrow_mut().actors.clear();
                    q.borrow_mut().push(EngineCommand::ClearActors);
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "set_pos",
                lua.create_function(move |_, (id, x, z, yaw): (u64, f32, f32, Option<f32>)| {
                    if let Some(a) = snap.borrow_mut().actors.iter_mut().find(|a| a.id == id) {
                        a.x = x;
                        a.z = z;
                        if let Some(yv) = yaw {
                            a.yaw = yv;
                        }
                    }
                    q.borrow_mut().push(EngineCommand::SetActorPos { id, x, z, yaw });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "move",
                lua.create_function(move |_, (id, dx, dz, dt, face_move): (u64, f32, f32, f32, Option<bool>)| {
                    q.borrow_mut().push(EngineCommand::MoveActor {
                        id,
                        dx,
                        dz,
                        dt,
                        face_move: face_move.unwrap_or(true),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "move_toward",
                lua.create_function(move |_, (id, tx, tz, speed, dt): (u64, f32, f32, f32, f32)| {
                    q.borrow_mut().push(EngineCommand::MoveActorToward {
                        id,
                        tx,
                        tz,
                        speed,
                        dt,
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "set_weapon",
                lua.create_function(move |_, (id, weapon): (u64, String)| {
                    if let Some(a) = snap.borrow_mut().actors.iter_mut().find(|a| a.id == id) {
                        a.weapon = weapon.clone();
                    }
                    q.borrow_mut().push(EngineCommand::SetActorWeapon { id, weapon });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "set_model",
                lua.create_function(move |_, (id, model): (u64, String)| {
                    if let Some(a) = snap.borrow_mut().actors.iter_mut().find(|a| a.id == id) {
                        a.model = model.clone();
                    }
                    q.borrow_mut().push(EngineCommand::SetActorModel { id, model });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "set_anim",
                lua.create_function(
                    move |_, (id, speed_blend, swing_t, flash_t): (u64, f32, Option<f32>, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::SetActorAnim {
                            id,
                            speed_blend,
                            swing_t,
                            flash_t,
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "set_hp",
                lua.create_function(move |_, (id, hp, max_hp): (u64, f32, Option<f32>)| {
                    if let Some(a) = snap.borrow_mut().actors.iter_mut().find(|a| a.id == id) {
                        a.hp = hp;
                        if let Some(m) = max_hp {
                            a.max_hp = m;
                        }
                    }
                    q.borrow_mut().push(EngineCommand::SetActorHp { id, hp, max_hp });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "set_color",
                lua.create_function(move |_, (id, r, g, b): (u64, f32, f32, f32)| {
                    q.borrow_mut().push(EngineCommand::SetActorColor {
                        id,
                        color: [r, g, b],
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "set_label",
                lua.create_function(move |_, (id, label): (u64, Option<String>)| {
                    q.borrow_mut().push(EngineCommand::SetActorLabel { id, label });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "set_scale_xyz",
                lua.create_function(move |_, (id, sx, sy, sz): (u64, f32, f32, f32)| {
                    q.borrow_mut().push(EngineCommand::SetActorScaleXyz { id, sx, sy, sz });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "set_y_offset",
                lua.create_function(move |_, (id, y_off): (u64, f32)| {
                    q.borrow_mut().push(EngineCommand::SetActorYOffset { id, y_off });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            actor_tbl.set(
                "damage",
                lua.create_function(
                    move |_, (id, amount, kx, kz, crit): (u64, f32, Option<f32>, Option<f32>, Option<bool>)| {
                        q.borrow_mut().push(EngineCommand::DamageActor {
                            id,
                            amount,
                            knock_x: kx.unwrap_or(0.0),
                            knock_z: kz.unwrap_or(0.0),
                            is_crit: crit.unwrap_or(false),
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "get",
                lua.create_function(move |lua, id: u64| {
                    let s = snap.borrow();
                    if let Some(a) = s.actors.iter().find(|a| a.id == id) {
                        Ok(Value::Table(actor_to_table(lua, a)?))
                    } else {
                        Ok(Value::Nil)
                    }
                })?,
            )?;
        }
        {
            let snap = Rc::clone(snapshot);
            actor_tbl.set(
                "list",
                lua.create_function(move |lua, team_filter: Option<String>| {
                    let s = snap.borrow();
                    let out = lua.create_table()?;
                    let mut idx = 1usize;
                    for a in &s.actors {
                        if let Some(ref tf) = team_filter {
                            if &a.team != tf {
                                continue;
                            }
                        }
                        out.set(idx, actor_to_table(lua, a)?)?;
                        idx += 1;
                    }
                    Ok(out)
                })?,
            )?;
        }
        gbx.set("actor", actor_tbl)?;

        // gbx.combat.*
        let combat_tbl = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            combat_tbl.set(
                "melee_arc",
                lua.create_function(move |_, tbl: Table| {
                    q.borrow_mut().push(EngineCommand::MeleeArc {
                        attacker: tbl.get("attacker").unwrap_or(0),
                        x: tbl.get("x").unwrap_or(0.0),
                        z: tbl.get("z").unwrap_or(0.0),
                        yaw: tbl.get("yaw").unwrap_or(0.0),
                        radius: tbl.get("radius").unwrap_or(2.4),
                        arc_deg: tbl.get("arc_deg").unwrap_or(140.0),
                        damage: tbl.get("damage").unwrap_or(20.0),
                        knockback: tbl.get("knockback").unwrap_or(2.4),
                        target_team: tbl.get("target_team").unwrap_or_else(|_| "enemy".into()),
                        crit_chance: tbl.get("crit_chance").unwrap_or(0.18),
                        color: read_rgb(&tbl, "color", [1.0, 0.82, 0.36]),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            combat_tbl.set(
                "spawn_projectile",
                lua.create_function(move |_, tbl: Table| {
                    q.borrow_mut().push(EngineCommand::SpawnProjectile {
                        owner: tbl.get("owner").unwrap_or(0),
                        team: tbl.get("team").unwrap_or_else(|_| "player".into()),
                        tag: tbl.get("tag").unwrap_or_else(|_| "bolt".into()),
                        x: tbl.get("x").unwrap_or(0.0),
                        y: tbl.get("y").unwrap_or(0.95),
                        z: tbl.get("z").unwrap_or(0.0),
                        vx: tbl.get("vx").unwrap_or(0.0),
                        vz: tbl.get("vz").unwrap_or(12.0),
                        radius: tbl.get("radius").unwrap_or(0.32),
                        damage: tbl.get("damage").unwrap_or(18.0),
                        life: tbl.get("life").unwrap_or(1.4),
                        color: read_rgb(&tbl, "color", [1.0, 0.72, 0.22]),
                        scale: tbl.get("scale").unwrap_or(0.22),
                        pierce: tbl.get("pierce").unwrap_or(false),
                        explosive_radius: tbl.get("explosive_radius").unwrap_or(0.0),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let snap = Rc::clone(snapshot);
            combat_tbl.set(
                "find_nearest",
                lua.create_function(
                    move |lua, (x, z, team, max_dist): (f32, f32, String, Option<f32>)| {
                        let s = snap.borrow();
                        let max_d = max_dist.unwrap_or(28.0);
                        let mut best: Option<(&ActorSnap, f32)> = None;
                        for a in &s.actors {
                            if !a.alive || a.team != team {
                                continue;
                            }
                            let d = (a.x - x).hypot(a.z - z);
                            if d <= max_d && best.as_ref().is_none_or(|(_, bd)| d < *bd) {
                                best = Some((a, d));
                            }
                        }
                        if let Some((a, d)) = best {
                            let t = actor_to_table(lua, a)?;
                            t.set("dist", d)?;
                            Ok(Value::Table(t))
                        } else {
                            Ok(Value::Nil)
                        }
                    },
                )?,
            )?;
        }
        gbx.set("combat", combat_tbl)?;

        // gbx.fx.*
        let fx_tbl = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            fx_tbl.set(
                "beam",
                lua.create_function(
                    move |_, (x0, y0, z0, x1, y1, z1, r, g, b, width): (f32, f32, f32, f32, f32, f32, Option<f32>, Option<f32>, Option<f32>, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::DrawBeam {
                            x0,
                            y0,
                            z0,
                            x1,
                            y1,
                            z1,
                            color: [r.unwrap_or(0.35), g.unwrap_or(0.92), b.unwrap_or(1.0)],
                            width: width.unwrap_or(0.14),
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            fx_tbl.set(
                "ring",
                lua.create_function(
                    move |_, (x, z, radius, r, g, b): (f32, f32, f32, Option<f32>, Option<f32>, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::DrawRing {
                            x,
                            z,
                            radius,
                            color: [r.unwrap_or(1.0), g.unwrap_or(0.84), b.unwrap_or(0.28)],
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            fx_tbl.set(
                "tile",
                lua.create_function(
                    move |_, (x, z, size, r, g, b): (f32, f32, Option<f32>, Option<f32>, Option<f32>, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::DrawTile {
                            x,
                            z,
                            size: size.unwrap_or(1.88),
                            color: [r.unwrap_or(0.26), g.unwrap_or(0.72), b.unwrap_or(1.0)],
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            fx_tbl.set(
                "loot_beam",
                lua.create_function(
                    move |_, (x, z, r, g, b, height): (f32, f32, f32, f32, f32, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::DrawLootBeam {
                            x,
                            z,
                            color: [r, g, b],
                            height: height.unwrap_or(3.6),
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            fx_tbl.set(
                "light",
                lua.create_function(
                    move |_, (slot, x, y, z, radius, r, g, b, intensity): (u8, f32, f32, f32, f32, f32, f32, f32, f32)| {
                        q.borrow_mut().push(EngineCommand::SetLight {
                            slot: slot.min(1),
                            x,
                            y,
                            z,
                            radius,
                            color: [r, g, b],
                            intensity,
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            fx_tbl.set(
                "shake",
                lua.create_function(move |_, (intensity, duration): (f32, Option<f32>)| {
                    q.borrow_mut().push(EngineCommand::CameraShake {
                        intensity,
                        duration: duration.unwrap_or(0.18),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            fx_tbl.set(
                "hitstop",
                lua.create_function(move |_, secs: f32| {
                    q.borrow_mut().push(EngineCommand::Hitstop {
                        secs: secs.clamp(0.0, 0.12),
                    });
                    Ok(())
                })?,
            )?;
        }
        gbx.set("fx", fx_tbl)?;

        // gbx.camera.*
        let cam_tbl = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            cam_tbl.set(
                "set",
                lua.create_function(
                    move |_, (x, y, z, distance, pitch_deg, yaw): (f32, f32, f32, Option<f32>, Option<f32>, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::SetCamera {
                            x,
                            y,
                            z,
                            distance,
                            pitch_deg,
                            yaw,
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            cam_tbl.set(
                "follow_pair",
                lua.create_function(
                    move |_, (x1, z1, x2, z2, min_dist, max_dist): (f32, f32, f32, f32, Option<f32>, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::FollowCameraPair {
                            x1,
                            z1,
                            x2,
                            z2,
                            min_dist: min_dist.unwrap_or(20.0),
                            max_dist: max_dist.unwrap_or(38.0),
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        gbx.set("camera", cam_tbl)?;

        // gbx.world.*
        let world = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            world.set(
                "load_scene",
                lua.create_function(move |_, (path, sx, sz): (String, Option<f32>, Option<f32>)| {
                    let spawn = match (sx, sz) {
                        (Some(x), Some(z)) => Some([x, z]),
                        _ => None,
                    };
                    q.borrow_mut().push(EngineCommand::LoadScene { path, spawn });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            world.set(
                "place_prop",
                lua.create_function(move |_, tbl: Table| {
                    let prefab: String = tbl.get("prefab")?;
                    let x: f32 = tbl.get("x")?;
                    let z: f32 = tbl.get("z")?;
                    let yaw: f32 = tbl.get("yaw").unwrap_or(0.0);
                    let scale: f32 = tbl.get("scale").unwrap_or(1.0);
                    let collider_radius: f32 = tbl.get("collider_radius").unwrap_or(0.45);
                    let hp: i32 = tbl.get("hp").unwrap_or(0);
                    let interact_tag: Option<String> = tbl.get("interact_tag").ok();
                    let interact_label: Option<String> = tbl.get("interact_label").ok();
                    q.borrow_mut().push(EngineCommand::PlaceProp {
                        prefab,
                        x,
                        z,
                        yaw,
                        scale,
                        collider_radius,
                        hp,
                        interact_tag,
                        interact_label,
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            world.set(
                "remove_prop",
                lua.create_function(move |_, id: u64| {
                    q.borrow_mut().push(EngineCommand::RemoveProp { id });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            world.set(
                "remove_props_by_tag",
                lua.create_function(move |_, tag: String| {
                    q.borrow_mut().push(EngineCommand::RemovePropsByTag { tag });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            world.set(
                "damage_prop",
                lua.create_function(move |_, (id, dmg): (u64, i32)| {
                    q.borrow_mut().push(EngineCommand::DamageProp { id, damage: dmg });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            world.set(
                "set_time_mode",
                lua.create_function(move |_, mode: u8| {
                    q.borrow_mut().push(EngineCommand::SetTimeMode(mode % 3));
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            world.set(
                "set_lighting",
                lua.create_function(move |_, preset: String| {
                    q.borrow_mut().push(EngineCommand::SetLightingPreset(preset));
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            world.set(
                "spawn_particles",
                lua.create_function(move |_, (kind, x, y, z, count): (String, f32, f32, f32, usize)| {
                    q.borrow_mut().push(EngineCommand::SpawnParticles {
                        kind,
                        x,
                        y,
                        z,
                        count: count.min(32),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let hf_cb = Rc::clone(height_fn);
            world.set(
                "height_at",
                lua.create_function(move |_, (x, z): (f32, f32)| Ok((hf_cb.borrow())(x, z)))?,
            )?;
        }
        {
            let snap = Rc::clone(snapshot);
            world.set(
                "nearest_prop",
                lua.create_function(
                    move |lua, (x, z, max_dist, tag_filter): (f32, f32, Option<f32>, Option<String>)| {
                        let s = snap.borrow();
                        let md = max_dist.unwrap_or(2.8);
                        let mut best: Option<(&PropSnap, f32)> = None;
                        for p in &s.props {
                            if let Some(ref tf) = tag_filter {
                                if &p.tag != tf {
                                    continue;
                                }
                            }
                            let d = (p.x - x).hypot(p.z - z);
                            if d <= md && best.as_ref().is_none_or(|(_, bd)| d < *bd) {
                                best = Some((p, d));
                            }
                        }
                        if let Some((p, d)) = best {
                            let t = lua.create_table()?;
                            t.set("id", p.id)?;
                            t.set("prefab", p.prefab.as_str())?;
                            t.set("tag", p.tag.as_str())?;
                            t.set("label", p.label.as_str())?;
                            t.set("x", p.x)?;
                            t.set("z", p.z)?;
                            t.set("hp", p.hp)?;
                            t.set("dist", d)?;
                            Ok(Value::Table(t))
                        } else {
                            Ok(Value::Nil)
                        }
                    },
                )?,
            )?;
        }
        gbx.set("world", world)?;

        // gbx.entity.* (backward-compatible companion anim hook)
        let entity = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            entity.set(
                "play_companion_anim",
                lua.create_function(move |_, (clip, looping): (String, Option<bool>)| {
                    q.borrow_mut().push(EngineCommand::PlayCompanionAnim {
                        clip,
                        looping: looping.unwrap_or(true),
                    });
                    Ok(())
                })?,
            )?;
        }
        gbx.set("entity", entity)?;

        // gbx.ui.*
        let ui = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            ui.set(
                "show_dialog",
                lua.create_function(move |_, tbl: Table| {
                    let id: String = tbl.get("id").unwrap_or_else(|_| "dlg".into());
                    let speaker: String = tbl.get("speaker").unwrap_or_else(|_| "NPC".into());
                    let text: String = tbl.get("text")?;
                    let portrait_badge: String = tbl.get("badge").unwrap_or_default();
                    let portrait_color = read_rgb(&tbl, "color", [0.22, 0.44, 0.36]);
                    let mut choices = Vec::new();
                    if let Ok(ch_tbl) = tbl.get::<Table>("choices") {
                        for pair in ch_tbl.sequence_values::<Table>() {
                            if let Ok(row) = pair {
                                choices.push(DialogChoice {
                                    id: row.get("id").unwrap_or_else(|_| "ok".into()),
                                    label: row.get("label").unwrap_or_else(|_| "确定".into()),
                                });
                            }
                        }
                    }
                    q.borrow_mut().push(EngineCommand::OpenDialog(DialogSpec {
                        id,
                        speaker,
                        portrait_color,
                        portrait_badge,
                        text,
                        choices,
                    }));
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "open_menu",
                lua.create_function(move |_, tbl: Table| {
                    let id: String = tbl.get("id").unwrap_or_else(|_| "menu".into());
                    let title: String = tbl.get("title").unwrap_or_else(|_| "菜单".into());
                    let subtitle: String = tbl.get("subtitle").unwrap_or_default();
                    let mut items = Vec::new();
                    if let Ok(it_tbl) = tbl.get::<Table>("items") {
                        for pair in it_tbl.sequence_values::<Table>() {
                            if let Ok(row) = pair {
                                items.push(MenuItemSpec {
                                    id: row.get("id").unwrap_or_default(),
                                    title: row.get("title").unwrap_or_default(),
                                    subtitle: row.get("subtitle").unwrap_or_default(),
                                    count: row.get("count").ok(),
                                    enabled: row.get("enabled").unwrap_or(true),
                                });
                            }
                        }
                    }
                    q.borrow_mut().push(EngineCommand::OpenMenu(MenuPanelSpec {
                        id,
                        title,
                        subtitle,
                        items,
                    }));
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "open_trade",
                lua.create_function(move |_, tbl: Table| {
                    let id: String = tbl.get("id").unwrap_or_else(|_| "trade".into());
                    let merchant: String = tbl.get("merchant").unwrap_or_else(|_| "商队老板".into());
                    let player_coins: i32 = tbl.get("player_coins").unwrap_or(0);
                    let reputation: i32 = tbl.get("reputation").unwrap_or(3);
                    let hint: String = tbl.get("hint").unwrap_or_default();
                    let mut items = Vec::new();
                    if let Ok(it_tbl) = tbl.get::<Table>("items") {
                        for pair in it_tbl.sequence_values::<Table>() {
                            if let Ok(row) = pair {
                                items.push(TradeLineItem {
                                    name: row.get("name").unwrap_or_default(),
                                    qty: row.get("qty").unwrap_or(1),
                                    unit_price: row.get("unit_price").unwrap_or(1),
                                });
                            }
                        }
                    }
                    q.borrow_mut().push(EngineCommand::OpenTrade(TradeSpec {
                        id,
                        merchant,
                        items,
                        player_coins,
                        reputation,
                        hint,
                    }));
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "close",
                lua.create_function(move |_, ()| {
                    q.borrow_mut().push(EngineCommand::CloseUi);
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "set_minimap",
                lua.create_function(move |_, visible: bool| {
                    q.borrow_mut().push(EngineCommand::SetMinimapVisible(visible));
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "set_hud",
                lua.create_function(move |_, tbl: Table| {
                    let mut skills = Vec::new();
                    if let Ok(sk_tbl) = tbl.get::<Table>("skills") {
                        for pair in sk_tbl.sequence_values::<Table>() {
                            if let Ok(row) = pair {
                                skills.push(SkillSlotHud {
                                    key: row.get("key").unwrap_or_else(|_| "A".into()),
                                    label: row.get("label").unwrap_or_default(),
                                    cd_ratio: row.get("cd_ratio").unwrap_or(0.0),
                                    active: row.get("active").unwrap_or(false),
                                    color: read_rgb(&row, "color", [0.95, 0.78, 0.34]),
                                });
                            }
                        }
                    }
                    q.borrow_mut().push(EngineCommand::SetHud(HudStats {
                        title: tbl.get("title").unwrap_or_else(|_| "Gizbox".into()),
                        scene_label: tbl.get("scene_label").unwrap_or_else(|_| "岛屿".into()),
                        coins: tbl.get("coins").unwrap_or(0),
                        wood: tbl.get("wood").unwrap_or(0),
                        berries: tbl.get("berries").unwrap_or(0),
                        reputation: tbl.get("reputation").unwrap_or(3),
                        max_reputation: tbl.get("max_reputation").unwrap_or(5),
                        time_label: tbl.get("time_label").unwrap_or_else(|_| "晴午".into()),
                        quest_line: tbl.get("quest_line").unwrap_or_default(),
                        prompt_hint: tbl.get("prompt_hint").unwrap_or_default(),
                        custom_left: tbl.get("custom_left").ok(),
                        hp: tbl.get("hp").ok(),
                        max_hp: tbl.get("max_hp").ok(),
                        mp: tbl.get("mp").ok(),
                        max_mp: tbl.get("max_mp").ok(),
                        p1_label: tbl.get("p1_label").ok(),
                        p2_label: tbl.get("p2_label").ok(),
                        hp2: tbl.get("hp2").ok(),
                        max_hp2: tbl.get("max_hp2").ok(),
                        boss_name: tbl.get("boss_name").ok(),
                        boss_hp: tbl.get("boss_hp").ok(),
                        boss_max_hp: tbl.get("boss_max_hp").ok(),
                        skills,
                        banner: tbl.get("banner").ok(),
                    }));
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "toast",
                lua.create_function(move |_, (text, secs): (String, Option<f32>)| {
                    q.borrow_mut().push(EngineCommand::Toast {
                        text,
                        secs: secs.unwrap_or(2.6),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "popup",
                lua.create_function(
                    move |_, (x, y, z, text, r, g, b): (f32, f32, f32, String, Option<f32>, Option<f32>, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::Popup {
                            x,
                            y,
                            z,
                            text,
                            color: [r.unwrap_or(1.0), g.unwrap_or(0.95), b.unwrap_or(0.55), 1.0],
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let snap = Rc::clone(snapshot);
            ui.set(
                "screen_size",
                lua.create_function(move |_, ()| {
                    let s = snap.borrow();
                    Ok((s.screen_w.max(640), s.screen_h.max(480)))
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "draw_rect",
                lua.create_function(
                    move |_, (x, y, w, h, r, g, b, a): (f32, f32, f32, f32, f32, f32, f32, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::UiDrawRect {
                            x,
                            y,
                            w,
                            h,
                            color: [r, g, b, a.unwrap_or(1.0)],
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "draw_panel",
                lua.create_function(
                    move |_, (x, y, w, h, bg, border, border_w): (f32, f32, f32, f32, Option<Table>, Option<Table>, Option<f32>)| {
                        let read4 = |t: Option<Table>, def: [f32; 4]| -> [f32; 4] {
                            t.map(|tb| [
                                tb.get(1).unwrap_or(def[0]),
                                tb.get(2).unwrap_or(def[1]),
                                tb.get(3).unwrap_or(def[2]),
                                tb.get(4).unwrap_or(def[3]),
                            ]).unwrap_or(def)
                        };
                        q.borrow_mut().push(EngineCommand::UiDrawPanel {
                            x,
                            y,
                            w,
                            h,
                            bg: read4(bg, [0.035, 0.115, 0.130, 0.88]),
                            border: read4(border, [0.92, 0.82, 0.56, 0.85]),
                            border_w: border_w.unwrap_or(1.5),
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "draw_text",
                lua.create_function(
                    move |_, (x, y, size, text, r, g, b, a, centered): (f32, f32, f32, String, Option<f32>, Option<f32>, Option<f32>, Option<f32>, Option<bool>)| {
                        q.borrow_mut().push(EngineCommand::UiDrawText {
                            x,
                            y,
                            size,
                            text,
                            color: [r.unwrap_or(1.0), g.unwrap_or(0.98), b.unwrap_or(0.92), a.unwrap_or(1.0)],
                            centered: centered.unwrap_or(false),
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            ui.set(
                "draw_image",
                lua.create_function(
                    move |_, (path, x, y, w, h, alpha): (String, f32, f32, f32, f32, Option<f32>)| {
                        q.borrow_mut().push(EngineCommand::UiDrawImage {
                            path,
                            x,
                            y,
                            w,
                            h,
                            alpha: alpha.unwrap_or(1.0),
                        });
                        Ok(())
                    },
                )?,
            )?;
        }
        gbx.set("ui", ui)?;

        // gbx.audio.*
        let audio = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            audio.set(
                "start_bgm",
                lua.create_function(move |_, (gain, theme): (Option<f32>, Option<String>)| {
                    q.borrow_mut().push(EngineCommand::StartBgm {
                        gain: gain.unwrap_or(0.55),
                        theme: theme.unwrap_or_else(|| "island".into()),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            audio.set(
                "play_sfx",
                lua.create_function(move |_, (name, vol): (String, Option<f32>)| {
                    q.borrow_mut().push(EngineCommand::PlaySfx {
                        name,
                        volume: vol.unwrap_or(0.85),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            audio.set(
                "play_sfx_3d",
                lua.create_function(move |_, (name, x, z, vol): (String, f32, f32, Option<f32>)| {
                    q.borrow_mut().push(EngineCommand::PlaySfx3d {
                        name,
                        x,
                        z,
                        volume: vol.unwrap_or(0.9),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            audio.set(
                "play_bgm_file",
                lua.create_function(move |_, (path, gain): (String, Option<f32>)| {
                    q.borrow_mut().push(EngineCommand::PlayBgmFile {
                        path,
                        gain: gain.unwrap_or(0.55),
                    });
                    Ok(())
                })?,
            )?;
        }
        {
            let q = Rc::clone(commands);
            audio.set(
                "play_sfx_file",
                lua.create_function(move |_, (path, vol): (String, Option<f32>)| {
                    q.borrow_mut().push(EngineCommand::PlaySfxFile {
                        path,
                        volume: vol.unwrap_or(0.85),
                    });
                    Ok(())
                })?,
            )?;
        }
        gbx.set("audio", audio)?;

        // gbx.save.*
        let save_tbl = lua.create_table()?;
        {
            let store = save_store.clone();
            save_tbl.set(
                "exists",
                lua.create_function(move |_, slot: String| Ok(store.exists(&slot)))?,
            )?;
        }
        {
            let store = save_store.clone();
            save_tbl.set(
                "write",
                lua.create_function(move |lua, (slot, val): (String, Value)| {
                    let json_val: serde_json::Value = lua.from_value(val)?;
                    let text = serde_json::to_string_pretty(&json_val)
                        .map_err(mlua::Error::external)?;
                    store.write_json(&slot, &text).map_err(mlua::Error::external)?;
                    Ok(true)
                })?,
            )?;
        }
        {
            let store = save_store;
            save_tbl.set(
                "read",
                lua.create_function(move |lua, slot: String| {
                    let Ok(text) = store.read_json(&slot) else {
                        return Ok(Value::Nil);
                    };
                    let json_val: serde_json::Value =
                        serde_json::from_str(&text).map_err(mlua::Error::external)?;
                    lua.to_value(&json_val)
                })?,
            )?;
        }
        gbx.set("save", save_tbl)?;

        // gbx.quit()
        {
            let q = Rc::clone(commands);
            gbx.set(
                "quit",
                lua.create_function(move |_, ()| {
                    q.borrow_mut().push(EngineCommand::RequestQuit);
                    Ok(())
                })?,
            )?;
        }

        lua.globals().set("gbx", gbx)?;
        Ok(())
    }

    pub fn load_script(&self, name: &str, source: &str) -> Result<(), String> {
        self.lua
            .load(source)
            .set_name(name)
            .exec()
            .map_err(|e| format!("Lua load error in {name}: {e}"))
    }

    pub fn set_snapshot(&self, snap: ScriptSnapshot) {
        *self.snapshot.borrow_mut() = snap;
    }

    pub fn call_init(&self) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_init") {
            f.call::<()>(()).map_err(|e| format!("Lua on_init: {e}"))?;
        }
        Ok(())
    }

    pub fn call_update(&self, dt: f32) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_update") {
            f.call::<()>(dt).map_err(|e| format!("Lua on_update: {e}"))?;
        }
        Ok(())
    }

    pub fn call_interact(&self, kind: &str, id: u64, tag: &str, x: f32, z: f32) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_interact") {
            f.call::<()>((kind, id, tag, x, z))
                .map_err(|e| format!("Lua on_interact: {e}"))?;
        }
        Ok(())
    }

    pub fn call_trigger(&self, trigger_id: &str, entered: bool) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_trigger") {
            f.call::<()>((trigger_id, entered))
                .map_err(|e| format!("Lua on_trigger: {e}"))?;
        }
        Ok(())
    }

    pub fn call_menu_button(&self) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_menu_button") {
            f.call::<()>(()).map_err(|e| format!("Lua on_menu_button: {e}"))?;
        }
        Ok(())
    }

    pub fn call_actor_damaged(&self, id: u64, dmg: f32, team: &str, tag: &str, hp_left: f32) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_actor_damaged") {
            f.call::<()>((id, dmg, team, tag, hp_left))
                .map_err(|e| format!("Lua on_actor_damaged: {e}"))?;
        }
        Ok(())
    }

    pub fn call_actor_died(&self, id: u64, team: &str, tag: &str, x: f32, z: f32) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_actor_died") {
            f.call::<()>((id, team, tag, x, z))
                .map_err(|e| format!("Lua on_actor_died: {e}"))?;
        }
        Ok(())
    }

    pub fn call_projectile_hit(&self, proj_tag: &str, target_id: u64, x: f32, z: f32) -> Result<(), String> {
        if let Ok(f) = self.lua.globals().get::<Function>("on_projectile_hit") {
            f.call::<()>((proj_tag, target_id, x, z))
                .map_err(|e| format!("Lua on_projectile_hit: {e}"))?;
        }
        Ok(())
    }

    pub fn call_ui_event(&self, ev: &UiEvent) -> Result<(), String> {
        let Ok(f) = self.lua.globals().get::<Function>("on_ui_event") else {
            return Ok(());
        };
        match ev {
            UiEvent::DialogChoice {
                dialog_id,
                choice_index,
                choice_id,
            } => f
                .call::<()>(("dialog_choice", dialog_id.as_str(), choice_id.as_str(), *choice_index as i32))
                .map_err(|e| format!("Lua on_ui_event: {e}"))?,
            UiEvent::DialogClosed { dialog_id } => f
                .call::<()>(("dialog_closed", dialog_id.as_str(), "", 0i32))
                .map_err(|e| format!("Lua on_ui_event: {e}"))?,
            UiEvent::MenuAction { panel_id, item_id } => f
                .call::<()>(("menu_action", panel_id.as_str(), item_id.as_str(), 0i32))
                .map_err(|e| format!("Lua on_ui_event: {e}"))?,
            UiEvent::TradeSubmit {
                trade_id,
                paid,
                expected,
            } => f
                .call::<()>(("trade_submit", trade_id.as_str(), *paid, *expected))
                .map_err(|e| format!("Lua on_ui_event: {e}"))?,
            UiEvent::TradeCancelled { trade_id } => f
                .call::<()>(("trade_cancelled", trade_id.as_str(), "", 0i32))
                .map_err(|e| format!("Lua on_ui_event: {e}"))?,
            UiEvent::PauseAction { action_id } => f
                .call::<()>(("pause_action", action_id.as_str(), "", 0i32))
                .map_err(|e| format!("Lua on_ui_event: {e}"))?,
        }
        Ok(())
    }

    pub fn drain_commands(&self) -> Vec<EngineCommand> {
        std::mem::take(&mut *self.commands.borrow_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua54_sandbox_runs_game_callbacks_and_saves_state() {
        let tmp = std::env::temp_dir().join("gizbox_lua_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let rt = ScriptRuntime::new(SaveStore::new(&tmp)).unwrap();
        rt.load_script(
            "main.lua",
            r#"
            assert(io == nil, "sandbox must strip io")
            assert(os.execute == nil, "sandbox must strip os.execute")
            function on_init()
                local cast = gbx.cast.list()
                assert(#cast >= 10, "expected built-in cast catalog")
                local hero = gbx.actor.spawn({ model = "knight", team = "player", x = 1.0, z = 2.0, hp = 120 })
                assert(hero >= 100)
                local h = gbx.actor.get(hero)
                assert(h ~= nil and h.model == "knight")
                gbx.combat.melee_arc({ attacker = hero, x = 1.0, z = 2.0, yaw = 0.0, damage = 25 })
                gbx.fx.beam(0, 1, 0, 5, 1, 0, 0.2, 0.9, 1.0, 0.15)
                gbx.save.write("slot1", { coins = 88, wood = 5 })
                local loaded = gbx.save.read("slot1")
                assert(loaded.coins == 88)
                gbx.audio.play_sfx("coin", 0.9)
                gbx.ui.toast("欢迎来到避风湾", 2.0)
            end
            function on_interact(kind, id, tag, x, z)
                gbx.world.damage_prop(id, 1)
            end
            "#,
        )
        .unwrap();
        rt.call_init().unwrap();
        rt.call_interact("prop", 7, "tree", 3.0, 4.0).unwrap();
        let cmds = rt.drain_commands();
        assert_eq!(cmds.len(), 6);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
