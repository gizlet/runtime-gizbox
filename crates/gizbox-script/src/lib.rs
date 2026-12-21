//! Sandboxed Lua 5.4 scripting engine (`mlua` vendored) exposing the `gbx.*` API
//! for standalone `.gbx` games running on `runtime-gizbox`.

pub mod save;

pub use save::SaveStore;

use gizbox_ui::{
    DialogChoice, DialogSpec, HudStats, MenuItemSpec, MenuPanelSpec, TradeLineItem, TradeSpec,
    UiEvent,
};
use mlua::{Function, Lua, LuaSerdeExt, Table, Value};
use std::cell::RefCell;
use std::rc::Rc;

/// Read-only per-frame engine snapshot exposed to Lua scripts via `gbx.state()`.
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
    DamageProp {
        id: u64,
        damage: i32,
    },
    SetTimeMode(u8),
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
    OpenDialog(DialogSpec),
    OpenMenu(MenuPanelSpec),
    OpenTrade(TradeSpec),
    CloseUi,
    SetHud(HudStats),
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
    },
    RequestQuit,
}

/// Sandboxed Lua 5.4 runtime hosting a `.gbx` game's `scripts/main.lua`.
pub struct ScriptRuntime {
    lua: Lua,
    commands: Rc<RefCell<Vec<EngineCommand>>>,
    snapshot: Rc<RefCell<ScriptSnapshot>>,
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
        Self::install_gbx_api(&lua, &commands, &snapshot, save_store)
            .map_err(|e| format!("install gbx Lua API: {e}"))?;

        Ok(Self {
            lua,
            commands,
            snapshot,
        })
    }

    fn install_gbx_api(
        lua: &Lua,
        commands: &Rc<RefCell<Vec<EngineCommand>>>,
        snapshot: &Rc<RefCell<ScriptSnapshot>>,
        save_store: SaveStore,
    ) -> mlua::Result<()> {
        let gbx = lua.create_table()?;

        // gbx.state() -> table { player_x, player_y, player_z, player_yaw, scene_name, time_mode, prop_count, visible_chunks, fps }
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
                    Ok(t)
                })?,
            )?;
        }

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
        gbx.set("world", world)?;

        // gbx.entity.*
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
                    let portrait_color: [f32; 3] = tbl
                        .get::<Table>("color")
                        .ok()
                        .map(|c| {
                            [
                                c.get(1).unwrap_or(0.24),
                                c.get(2).unwrap_or(0.45),
                                c.get(3).unwrap_or(0.38),
                            ]
                        })
                        .unwrap_or([0.22, 0.44, 0.36]);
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
                "set_hud",
                lua.create_function(move |_, tbl: Table| {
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
        gbx.set("ui", ui)?;

        // gbx.audio.*
        let audio = lua.create_table()?;
        {
            let q = Rc::clone(commands);
            audio.set(
                "start_bgm",
                lua.create_function(move |_, gain: Option<f32>| {
                    q.borrow_mut().push(EngineCommand::StartBgm {
                        gain: gain.unwrap_or(0.55),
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
        assert_eq!(cmds.len(), 3);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
