//! `gizbox` — Cross-platform 2.5D true-3D game runtime & `.gbx` package tool.
//!
//! Usage:
//!   gizbox run [--save <dir>] [--quality desktop|handheld] [--shot <dir>] [--bench <N>] [--fps-log] <game.gbx | game_dir>
//!   gizbox pack [--profile handheld|desktop] [--etc2] <game_dir> -o <out.gbx>
//!   gizbox inspect <game.gbx | game_dir>

mod prefabs;
mod runtime;

use gizbox::core::GbxPackage;
use gizbox::render::QualityProfile;
use gizbox_pack::{pack_game_dir, CookProfile, PackOptions};
use runtime::{run_game, RunOptions};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
Gizbox 2.5D Engine Runtime (io.gizlet.runtime-gizbox)

USAGE:
  gizbox run [OPTIONS] <game.gbx | game_dir>
  gizbox pack [--profile handheld|desktop] [--etc2] <game_dir> -o <out.gbx>
  gizbox inspect <game.gbx | game_dir>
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

        // Execute main.lua through init, merchant dialog, arithmetic trade, and camp building
        let save_dir = std::env::temp_dir().join("gizbox_example_test_save");
        let _ = std::fs::remove_dir_all(&save_dir);
        let rt = ScriptRuntime::new(SaveStore::new(&save_dir)).unwrap();
        let lua_src = pkg.read_text(&pkg.manifest().entry_script).unwrap();
        rt.load_script("scripts/main.lua", &lua_src).unwrap();
        rt.call_init().unwrap();
        assert!(!rt.drain_commands().is_empty());

        rt.call_interact("npc", 1, "merchant", 5.55, -7.35).unwrap();
        assert!(!rt.drain_commands().is_empty());

        rt.call_ui_event(&UiEvent::TradeSubmit {
            trade_id: "order_1".into(),
            paid: 27,
            expected: 27,
        })
        .unwrap();
        assert!(!rt.drain_commands().is_empty());

        rt.call_menu_button().unwrap();
        assert!(!rt.drain_commands().is_empty());
        let _ = std::fs::remove_dir_all(&save_dir);
    }
}
