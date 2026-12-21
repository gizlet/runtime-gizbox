//! `gizbox` — Cross-platform 2.5D true-3D game runtime & `.gbx` package tool.
//!
//! Usage:
//!   gizbox run [--save <dir>] [--quality desktop|handheld] [--shot <dir>] [--bench <N>] [--fps-log] <game.gbx | game_dir>
//!   gizbox pack [--profile handheld|desktop] [--etc2] <game_dir> -o <out.gbx>
//!   gizbox inspect <game.gbx | game_dir>

mod prefabs;
mod runtime;
mod scripted;

use gizbox::core::GbxPackage;
use gizbox::render::QualityProfile;
use gizbox::BUILTIN_CAST;
use gizbox_pack::{pack_game_dir, CookProfile, PackOptions};
use runtime::{run_game, RunOptions};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
Gizbox 2.5D Engine Runtime (io.gizlet.runtime-gizbox)

USAGE:
  gizbox run [OPTIONS] <game.gbx | game_dir>
  gizbox pack [--profile handheld|desktop] [--etc2] <game_dir> -o <out.gbx>
  gizbox inspect <game.gbx | game_dir>
  gizbox cast
  gizbox init <out_dir> [--template coop|arpg|shooter]
  gizbox --version | --help

RUN OPTIONS:
  --save <dir>               Writable save directory (default: $GIZLET_SAVE_DIR or ./gizbox_save)
  --quality desktop|handheld Force rendering profile (default: auto-detect)
  --width <px> --height <px> Override window/viewport size
  --shot <dir>               Headless multi-angle + UI regression screenshot capture
  --bench <frames>           Run N frames, print FPS/draw/tri telemetry, and exit
  --fps-log                  Log 1 Hz FPS/CPU/draw/tri telemetry to stderr";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if matches!(args[0].as_str(), "-V" | "--version") {
        println!("gizbox {} (io.gizlet.runtime-gizbox)", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let res = match args[0].as_str() {
        "run" => cmd_run(&args[1..]),
        "pack" => cmd_pack(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "cast" => cmd_cast(),
        "init" => cmd_init(&args[1..]),
        // Convenience: `gizbox path/to/game.gbx` implies `gizbox run`
        _ => cmd_run(&args),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("gizbox: error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_run(args: &[String]) -> Result<(), String> {
    let mut entry: Option<PathBuf> = None;
    let mut save_dir = env::var("GIZLET_SAVE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("gizbox_save"));
    let mut quality: Option<QualityProfile> = None;
    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut shot_dir: Option<PathBuf> = None;
    let mut bench_frames: Option<u32> = None;
    let mut fps_log = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--save" => {
                i += 1;
                save_dir = PathBuf::from(args.get(i).ok_or("--save requires a directory")?);
            }
            "--quality" => {
                i += 1;
                let q = args.get(i).ok_or("--quality requires desktop|handheld")?;
                quality = Some(match q.as_str() {
                    "handheld" => QualityProfile::Handheld,
                    "desktop" => QualityProfile::Desktop,
                    other => return Err(format!("unknown quality profile {other:?}")),
                });
            }
            "--width" => {
                i += 1;
                width = Some(
                    args.get(i)
                        .ok_or("--width requires pixels")?
                        .parse()
                        .map_err(|_| "invalid --width")?,
                );
            }
            "--height" => {
                i += 1;
                height = Some(
                    args.get(i)
                        .ok_or("--height requires pixels")?
                        .parse()
                        .map_err(|_| "invalid --height")?,
                );
            }
            "--shot" => {
                i += 1;
                shot_dir = Some(PathBuf::from(args.get(i).ok_or("--shot requires a directory")?));
            }
            "--bench" => {
                i += 1;
                bench_frames = Some(
                    args.get(i)
                        .ok_or("--bench requires frame count")?
                        .parse()
                        .map_err(|_| "invalid --bench")?,
                );
            }
            "--fps-log" => fps_log = true,
            a if a.starts_with("--quality=") => {
                let q = &a["--quality=".len()..];
                quality = Some(if q == "handheld" {
                    QualityProfile::Handheld
                } else {
                    QualityProfile::Desktop
                });
            }
            a if a.starts_with('-') => return Err(format!("unrecognized option {a:?}")),
            pos => entry = Some(PathBuf::from(pos)),
        }
        i += 1;
    }

    let entry_path = entry.ok_or_else(|| format!("missing <game.gbx | game_dir>\n\n{USAGE}"))?;
    run_game(RunOptions {
        entry_path,
        save_dir,
        quality,
        width,
        height,
        shot_dir,
        bench_frames,
        fps_log,
    })
}

fn cmd_pack(args: &[String]) -> Result<(), String> {
    let mut profile = CookProfile::Handheld;
    let mut etc2 = false;
    let mut input_dir: Option<PathBuf> = None;
    let mut output_gbx: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--profile" => {
                i += 1;
                let p = args.get(i).ok_or("--profile requires handheld|desktop")?;
                profile = match p.as_str() {
                    "handheld" => CookProfile::Handheld,
                    "desktop" => CookProfile::Desktop,
                    other => return Err(format!("unknown profile {other:?}")),
                };
            }
            "--etc2" => etc2 = true,
            "-o" | "--output" => {
                i += 1;
                output_gbx = Some(PathBuf::from(args.get(i).ok_or("-o requires output .gbx path")?));
            }
            a if a.starts_with('-') => return Err(format!("unrecognized pack option {a:?}")),
            pos => input_dir = Some(PathBuf::from(pos)),
        }
        i += 1;
    }

    let dir = input_dir.ok_or("missing <game_dir>")?;
    let out = output_gbx.unwrap_or_else(|| PathBuf::from("game.gbx"));
    let mut opts = PackOptions::for_profile(profile);
    opts.generate_etc2_sidecar = etc2;
    let report = pack_game_dir(&dir, &out, &opts)?;
    println!(
        "Packed {} -> {} ({:.2} MiB, {} files, {} textures resized, {} normal/rough maps stripped, {} ETC2 blocks)",
        report.game_id,
        out.display(),
        report.total_bytes as f64 / (1024.0 * 1024.0),
        report.file_count,
        report.textures_resized,
        report.maps_stripped,
        report.etc2_blocks_encoded,
    );
    for w in &report.warnings {
        eprintln!("warning: {w}");
    }
    Ok(())
}

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    let path = args.first().ok_or("missing <game.gbx | game_dir>")?;
    let pkg = GbxPackage::open(PathBuf::from(path).as_path())?;
    let m = pkg.manifest();
    let files = pkg.list_files();
    println!("Gizbox Package: {}", pkg.source_path().display());
    println!("  ID:           {}", m.id);
    println!("  Name:         {} ({})", m.name, m.name_zh.as_deref().unwrap_or("-"));
    println!("  Version:      {}", m.version);
    println!("  Entry Script: {}", m.entry_script);
    println!("  Init Scene:   {}", m.initial_scene.as_deref().unwrap_or("scenes/cove.json"));
    println!("  Archive Mode: {}", if pkg.is_archive() { "packed .gbx" } else { "loose directory" });
    println!("  File Count:   {}", files.len());
    for f in files.iter().take(20) {
        println!("    - {f}");
    }
    if files.len() > 20 {
        println!("    ... (+{} more)", files.len() - 20);
    }
    Ok(())
}

fn cmd_cast() -> Result<(), String> {
    println!("Built-in Gizbox Character Cast ({} reusable 3D actors):", BUILTIN_CAST.len());
    println!("{:<12} {:<18} {:<16} {:<14} {}", "ID", "Name (ZH)", "Name (EN)", "Default Weapon", "Role");
    println!("{}", "-".repeat(82));
    for c in BUILTIN_CAST {
        println!("{:<12} {:<18} {:<16} {:<14} {}", c.id, c.name_zh, c.name_en, c.default_weapon, c.role);
    }
    println!("\nSwappable hand weapons: none, axe, staff, sword, greatsword, blaster, shotgun, laser, wrench");
    println!("Terrain presets:        island_cove, interior, flat_meadow, dungeon_crypt, neon_arena, coop_temple");
    Ok(())
}

fn cmd_init(args: &[String]) -> Result<(), String> {
    let mut out_dir: Option<PathBuf> = None;
    let mut template = "arpg".to_string();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--template" | "-t" => {
                i += 1;
                template = args.get(i).ok_or("--template requires coop|arpg|shooter|tactics|sushi")?.clone();
            }
            a if a.starts_with('-') => return Err(format!("unrecognized init option {a:?}")),
            pos => out_dir = Some(PathBuf::from(pos)),
        }
        i += 1;
    }
    let dir = out_dir.ok_or("usage: gizbox init <out_dir> [--template coop|arpg|shooter|tactics|sushi]")?;
    fs::create_dir_all(dir.join("scenes")).map_err(|e| format!("mkdir scenes: {e}"))?;
    fs::create_dir_all(dir.join("scripts")).map_err(|e| format!("mkdir scripts: {e}"))?;
    let (preset, input_mode, lighting, bgm, hero) = match template.as_str() {
        "coop" => ("coop_temple", "coop", "temple", "coop", "spark_red"),
        "shooter" => ("neon_arena", "twin_stick", "neon", "neon", "gunner"),
        "tactics" => ("tactics_grid", "single", "tactics", "tactics", "knight"),
        "sushi" | "overeaten" => ("sushi_room", "single", "sushi", "sushi", "rogue"),
        _ => ("dungeon_crypt", "single", "dungeon", "dungeon", "knight"),
    };
    let game_json = format!(
        r#"{{
  "id": "dev.creator.my-gizbox-game",
  "name": "My Gizbox Game",
  "name_zh": "我的 Gizbox 作品",
  "version": "0.1.0",
  "entry_script": "scripts/main.lua",
  "initial_scene": "scenes/main.json",
  "window_title": "My Gizbox Game",
  "mode": "scripted",
  "input_mode": "{input_mode}",
  "lighting": "{lighting}",
  "bgm": "{bgm}",
  "camera_distance": 26.0,
  "camera_pitch_deg": 56.0
}}
"#
    );
    let scene_json = format!(
        r#"{{
  "name": "Starter Arena",
  "terrain_preset": "{preset}",
  "chunk_size": 32.0,
  "player_spawn": [0.0, 2.0],
  "props": [
    {{ "prefab": "torch_sconce", "x": -5.0, "z": -4.0, "collider_radius": 0.45 }},
    {{ "prefab": "torch_sconce", "x": 5.0, "z": -4.0, "collider_radius": 0.45 }}
  ]
}}
"#
    );
    let lua_src = format!(
        r#"-- Starter Gizbox v0.3 Lua 5.4 script (template: {template})
local hero = nil

function on_init()
    hero = gbx.actor.spawn({{ model = "{hero}", team = "player", x = 0, z = 2, hp = 100, max_hp = 100 }})
    gbx.ui.toast("欢迎来到你的 Gizbox 3D 游戏！", 2.5)
end

function on_update(dt)
    local p1 = gbx.input.player(1)
    gbx.actor.move(hero, p1.move_x * 6.0, -p1.move_y * 6.0, dt, true)
    local h = gbx.actor.get(hero)
    if h then
        gbx.camera.set(h.x, 0.7, h.z, 26.0, 56.0, 0.0)
        gbx.ui.set_hud({{
            custom_left = "我的 Gizbox 作品",
            hp = h.hp, max_hp = h.max_hp,
            time_label = "试玩",
            prompt_hint = "[左摇杆/WASD] 移动  [A] 行动  [Start] 菜单"
        }})
    end
end
"#
    );
    fs::write(dir.join("game.json"), game_json).map_err(|e| format!("write game.json: {e}"))?;
    fs::write(dir.join("scenes/main.json"), scene_json).map_err(|e| format!("write scene: {e}"))?;
    fs::write(dir.join("scripts/main.lua"), lua_src).map_err(|e| format!("write main.lua: {e}"))?;
    println!("Initialized Gizbox v0.3 project ({template}) at {}", dir.display());
    println!("  Run:  gizbox run {}", dir.display());
    println!("  Pack: gizbox pack {} -o game.gbx", dir.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use gizbox::core::GbxPackage;
    use gizbox::script::{SaveStore, ScriptRuntime};
    use gizbox::ui::UiEvent;
    use gizbox::world::WorldSpec;
    use std::path::Path;

    #[test]
    fn validates_example_little_hunter_scenes_and_lua_flow() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/little-hunter");
        let pkg = GbxPackage::open(&dir).expect("open examples/little-hunter");
        assert_eq!(pkg.manifest().id, "io.gizlet.little-hunter");

        // Validate both scenes parse cleanly
        let cove: WorldSpec =
            serde_json::from_str(&pkg.read_text("scenes/cove.json").unwrap()).unwrap();
        let hut: WorldSpec =
            serde_json::from_str(&pkg.read_text("scenes/hut_interior.json").unwrap()).unwrap();
        assert!(!cove.props.is_empty());
        assert!(!hut.props.is_empty());

        // Execute main.lua through title screen -> start -> gameplay -> build menu -> arithmetic trade!
        let save_dir = std::env::temp_dir().join("gizbox_example_test_save");
        let _ = std::fs::remove_dir_all(&save_dir);
        let rt = ScriptRuntime::new(SaveStore::new(&save_dir)).unwrap();
        let lua_src = pkg.read_text(&pkg.manifest().entry_script).unwrap();
        rt.load_script("scripts/main.lua", &lua_src).unwrap();
        rt.call_init().unwrap();
        assert!(!rt.drain_commands().is_empty());

        // Frame 1 renders custom Title Cover; pressing A enters live Shelter Cove!
        let mut snap = gizbox::script::ScriptSnapshot {
            screen_w: 640,
            screen_h: 480,
            ..Default::default()
        };
        snap.players[0].a_pressed = true;
        rt.set_snapshot(snap);
        rt.call_update(1.0 / 30.0).unwrap();
        assert!(!rt.drain_commands().is_empty());

        rt.call_update(1.0 / 30.0).unwrap();
        assert!(!rt.drain_commands().is_empty());

        rt.call_ui_event(&UiEvent::TradeSubmit {
            trade_id: "z1".into(),
            paid: 17,
            expected: 17,
        })
        .unwrap();
        assert!(!rt.drain_commands().is_empty());
        let _ = std::fs::remove_dir_all(&save_dir);
    }

    #[test]
    fn validates_all_scripted_cross_genre_demos() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for demo in ["twin-sparks", "ember-dungeon", "neon-breach", "ember-tactics", "overeaten-gbx"] {
            let dir = root.join(demo);
            let pkg = GbxPackage::open(&dir).unwrap_or_else(|e| panic!("open {demo}: {e}"));
            assert_eq!(pkg.manifest().mode.as_deref(), Some("scripted"));
            let scene_rel = pkg.manifest().initial_scene.as_deref().unwrap();
            let spec: WorldSpec = serde_json::from_str(&pkg.read_text(scene_rel).unwrap())
                .unwrap_or_else(|e| panic!("parse scene {demo}: {e}"));
            assert!(!spec.props.is_empty(), "{demo} should define scene props");

            let save_dir = std::env::temp_dir().join(format!("gizbox_demo_test_{demo}"));
            let _ = std::fs::remove_dir_all(&save_dir);
            let rt = ScriptRuntime::new(SaveStore::new(&save_dir)).unwrap();
            let lua_src = pkg.read_text(&pkg.manifest().entry_script).unwrap();
            rt.load_script("scripts/main.lua", &lua_src).unwrap();
            rt.call_init().unwrap();
            let init_cmds = rt.drain_commands();
            assert!(!init_cmds.is_empty(), "{demo} on_init must spawn actors / HUD");
            rt.call_update(1.0 / 30.0).unwrap();
            let upd_cmds = rt.drain_commands();
            assert!(!upd_cmds.is_empty(), "{demo} on_update must drive camera/HUD");
            let _ = std::fs::remove_dir_all(&save_dir);
        }
    }
}
