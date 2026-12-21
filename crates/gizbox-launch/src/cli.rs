//! CLI parsing, strict `--entry` validation, writable `--save` sandbox setup,
//! and Runtime 1 launch planning for `gizbox-launch` (`io.gizlet.runtime-gizbox`).
//!
//! Uses Rust `std` only (zero external crates) so it links cleanly as a static
//! `aarch64-unknown-linux-musl` binary (`bin/launch`).

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs;
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub const RUNTIME_ID: &str = "io.gizlet.runtime-gizbox";

pub const FALLBACK_R36S_GAMECONTROLLERCONFIG: &str =
    "19000000010000008811000088010000,r36s_Gamepad,\
a:b1,b:b0,x:b2,y:b3,leftshoulder:b4,rightshoulder:b5,lefttrigger:b6,righttrigger:b7,\
back:b8,start:b9,leftstick:b11,rightstick:b12,dpup:b13,dpdown:b14,dpleft:b15,dpright:b16,\
guide:b10,leftx:a0,lefty:a1,rightx:a2,righty:a3,platform:Linux,";

pub const USAGE: &str = "\
usage: gizbox-launch run --dir=<app_dir> --entry=<rel_entry> --save=<save_dir> [--dry-run] [-- <extra_args...>]
       gizbox-launch --help | -h
       gizbox-launch --version | -V";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandAction {
    Help,
    Version,
    Run(RunConfig),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EnvConfig {
    pub app_dir: Option<PathBuf>,
    pub payload_root: Option<PathBuf>,
    pub save_dir: Option<PathBuf>,
    pub runtime_1: Option<PathBuf>,
    pub runner_root: Option<PathBuf>,
    pub gizbox_bin: Option<PathBuf>,
    pub sdl_videodriver: Option<OsString>,
    pub sdl_audiodriver: Option<OsString>,
    pub gizlet_lang: Option<OsString>,
    pub sdl_gamecontrollerconfig: Option<OsString>,
    pub ld_library_path: Option<OsString>,
    pub dry_run: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunConfig {
    pub dir: PathBuf,
    pub entry: String,
    pub save: PathBuf,
    pub dry_run: bool,
    pub extra_args: Vec<OsString>,
    pub env: EnvConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedEntry {
    pub canon_dir: PathBuf,
    pub entry_path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SandboxDirs {
    pub save_root: PathBuf,
    pub home: PathBuf,
    pub tmp: PathBuf,
    pub cache: PathBuf,
    pub mesa_cache: PathBuf,
    pub config: PathBuf,
    pub data: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(String, OsString)>,
    pub current_dir: PathBuf,
    pub entry_path: PathBuf,
    pub save_dir: PathBuf,
}

fn non_empty_os(map: &HashMap<String, OsString>, key: &str) -> Option<OsString> {
    map.get(key).filter(|v| !v.is_empty()).cloned()
}

fn non_empty_path(map: &HashMap<String, OsString>, key: &str) -> Option<PathBuf> {
    non_empty_os(map, key).map(PathBuf::from)
}

fn is_truthy(val: Option<&OsStr>) -> bool {
    val.and_then(|v| v.to_str())
        .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false)
}

pub fn env_config_from_map(map: &HashMap<String, OsString>) -> EnvConfig {
    EnvConfig {
        app_dir: non_empty_path(map, "GIZLET_APP_DIR"),
        payload_root: non_empty_path(map, "GIZLET_PAYLOAD_ROOT"),
        save_dir: non_empty_path(map, "GIZLET_SAVE_DIR"),
        runtime_1: non_empty_path(map, "GIZLET_RUNTIME_1"),
        runner_root: non_empty_path(map, "GIZLET_RUNNER_ROOT"),
        gizbox_bin: non_empty_path(map, "GIZBOX_BIN"),
        sdl_videodriver: non_empty_os(map, "SDL_VIDEODRIVER"),
        sdl_audiodriver: non_empty_os(map, "SDL_AUDIODRIVER"),
        gizlet_lang: non_empty_os(map, "GIZLET_LANG"),
        sdl_gamecontrollerconfig: non_empty_os(map, "SDL_GAMECONTROLLERCONFIG"),
        ld_library_path: non_empty_os(map, "LD_LIBRARY_PATH"),
        dry_run: is_truthy(non_empty_os(map, "GIZBOX_LAUNCH_DRY_RUN").as_deref()),
    }
}

pub fn env_config_from_process() -> EnvConfig {
    let map: HashMap<String, OsString> = std::env::vars_os()
        .filter_map(|(k, v)| k.into_string().ok().map(|ks| (ks, v)))
        .collect();
    env_config_from_map(&map)
}

#[cfg(unix)]
fn strip_flag_prefix<'a>(arg: &'a OsStr, prefix: &str) -> Option<&'a OsStr> {
    arg.as_bytes()
        .strip_prefix(prefix.as_bytes())
        .map(OsStr::from_bytes)
}

#[cfg(not(unix))]
fn strip_flag_prefix<'a>(arg: &'a OsStr, prefix: &str) -> Option<&'a OsStr> {
    arg.to_str()
        .and_then(|s| s.strip_prefix(prefix))
        .map(OsStr::new)
}

#[cfg(unix)]
fn os_eq(arg: &OsStr, expected: &str) -> bool {
    arg.as_bytes() == expected.as_bytes()
}

#[cfg(not(unix))]
fn os_eq(arg: &OsStr, expected: &str) -> bool {
    arg.to_str() == Some(expected)
}

fn require_utf8(flag: &str, val: &OsStr) -> Result<String, String> {
    val.to_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("{flag} must be valid UTF-8"))
}

/// Validates `--entry`: either `"."` (app root game directory) or a non-empty relative POSIX path
/// with no leading `/`, no `\` or NUL byte, and no empty, `.` or `..` segments.
pub fn validate_entry_path(value: &str) -> Result<String, String> {
    if value == "." {
        return Ok(".".into());
    }
    if value.is_empty() {
        return Err("--entry must not be empty".into());
    }
    if value.starts_with('/') || value.contains('\\') || value.contains('\0') {
        return Err(format!("--entry {value:?} must be a relative POSIX path"));
    }
    for seg in value.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(format!(
                "--entry {value:?} must not contain empty, '.' or '..' segments"
            ));
        }
    }
    Ok(value.to_string())
}

pub fn parse_args(args: &[OsString], env: EnvConfig) -> Result<CommandAction, String> {
    let first = match args.first() {
        Some(a) => a,
        None => return Err(format!("missing subcommand\n{USAGE}")),
    };
    if os_eq(first, "-h") || os_eq(first, "--help") {
        return Ok(CommandAction::Help);
    }
    if os_eq(first, "-V") || os_eq(first, "--version") {
        return Ok(CommandAction::Version);
    }
    if !os_eq(first, "run") {
        return Err(format!("expected 'run' subcommand, got {first:?}\n{USAGE}"));
    }

    let mut dir: Option<PathBuf> = None;
    let mut entry: Option<String> = None;
    let mut save: Option<PathBuf> = None;
    let mut dry_run = env.dry_run;
    let mut extra_args: Vec<OsString> = Vec::new();

    let rest = &args[1..];
    let mut i = 0;
    while i < rest.len() {
        let arg = &rest[i];
        if os_eq(arg, "--") {
            extra_args.extend(rest[i + 1..].iter().cloned());
            break;
        }
        if os_eq(arg, "-h") || os_eq(arg, "--help") {
            return Ok(CommandAction::Help);
        }
        if os_eq(arg, "--dry-run") {
            dry_run = true;
        } else if let Some(val) = strip_flag_prefix(arg, "--dir=") {
            if val.is_empty() {
                return Err("--dir must not be empty".into());
            }
            dir = Some(PathBuf::from(val));
        } else if os_eq(arg, "--dir") {
            i += 1;
            let val = rest.get(i).ok_or("--dir requires a value")?;
            if val.is_empty() {
                return Err("--dir must not be empty".into());
            }
            dir = Some(PathBuf::from(val));
        } else if let Some(val) = strip_flag_prefix(arg, "--entry=") {
            entry = Some(require_utf8("--entry", val)?);
        } else if os_eq(arg, "--entry") {
            i += 1;
            let val = rest.get(i).ok_or("--entry requires a value")?;
            entry = Some(require_utf8("--entry", val)?);
        } else if let Some(val) = strip_flag_prefix(arg, "--save=") {
            if val.is_empty() {
                return Err("--save must not be empty".into());
            }
            save = Some(PathBuf::from(val));
        } else if os_eq(arg, "--save") {
            i += 1;
            let val = rest.get(i).ok_or("--save requires a value")?;
            if val.is_empty() {
                return Err("--save must not be empty".into());
            }
            save = Some(PathBuf::from(val));
        } else {
            return Err(format!("unrecognized option {arg:?}\n{USAGE}"));
        }
        i += 1;
    }

    let dir = dir
        .or_else(|| env.payload_root.clone())
        .or_else(|| env.app_dir.clone())
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| {
            format!("missing --dir (or GIZLET_PAYLOAD_ROOT / GIZLET_APP_DIR)\n{USAGE}")
        })?;
    let entry_raw = entry.ok_or_else(|| format!("missing --entry\n{USAGE}"))?;
    let entry = validate_entry_path(&entry_raw)?;
    let save = save
        .or_else(|| env.save_dir.clone())
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("missing --save (or GIZLET_SAVE_DIR)\n{USAGE}"))?;

    Ok(CommandAction::Run(RunConfig {
        dir,
        entry,
        save,
        dry_run,
        extra_args,
        env,
    }))
}

pub fn resolve_entry(dir: &Path, entry: &str) -> Result<ResolvedEntry, String> {
    let canon_dir = fs::canonicalize(dir)
        .map_err(|e| format!("--dir {} is not accessible: {e}", dir.display()))?;
    if !canon_dir.is_dir() {
        return Err(format!("--dir {} is not a directory", dir.display()));
    }
    let joined = if entry == "." {
        canon_dir.clone()
    } else {
        canon_dir.join(entry)
    };
    let canon_entry = fs::canonicalize(&joined)
        .map_err(|e| format!("--entry {entry:?} not found under {}: {e}", canon_dir.display()))?;
    if !canon_entry.starts_with(&canon_dir) {
        return Err(format!(
            "--entry {entry:?} resolves outside --dir {} ({})",
            canon_dir.display(),
            canon_entry.display()
        ));
    }
    if !canon_entry.is_file() && !canon_entry.is_dir() {
        return Err(format!(
            "--entry {entry:?} ({}) is neither a file nor a directory",
            canon_entry.display()
        ));
    }
    Ok(ResolvedEntry {
        canon_dir,
        entry_path: canon_entry,
    })
}

pub fn prepare_sandbox_dirs(save: &Path) -> SandboxDirs {
    let _ = fs::create_dir_all(save);
    let save_root = fs::canonicalize(save).unwrap_or_else(|_| save.to_path_buf());
    let dirs = SandboxDirs {
        home: save_root.join("home"),
        tmp: save_root.join("tmp"),
        cache: save_root.join("cache"),
        mesa_cache: save_root.join("cache").join("mesa"),
        config: save_root.join("config"),
        data: save_root.join("data"),
        save_root,
    };
    for dir in [
        &dirs.home,
        &dirs.tmp,
        &dirs.cache,
        &dirs.mesa_cache,
        &dirs.config,
        &dirs.data,
    ] {
        let _ = fs::create_dir_all(dir);
    }
    dirs
}

pub fn resolve_gizbox_bin<F>(
    runner_root: Option<&Path>,
    gizbox_bin_env: Option<&Path>,
    self_exe: Option<&Path>,
    is_exec: F,
) -> Result<PathBuf, String>
where
    F: Fn(&Path) -> bool,
{
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(root) = runner_root.filter(|p| !p.as_os_str().is_empty()) {
        candidates.push(root.join("bin").join("gizbox"));
    }
    if let Some(override_bin) = gizbox_bin_env.filter(|p| !p.as_os_str().is_empty()) {
        candidates.push(override_bin.to_path_buf());
    }
    if let Some(exe_dir) = self_exe.and_then(Path::parent) {
        if !exe_dir.as_os_str().is_empty() {
            candidates.push(exe_dir.join("gizbox"));
        }
    }
    for cand in &candidates {
        if is_exec(cand) {
            return Ok(fs::canonicalize(cand).unwrap_or_else(|_| cand.clone()));
        }
    }
    let tried = candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    Err(format!(
        "could not locate executable gizbox binary (checked: {tried})"
    ))
}

pub fn build_sandbox_env(env_cfg: &EnvConfig, dirs: &SandboxDirs) -> Vec<(String, OsString)> {
    let mut out: Vec<(String, OsString)> = vec![
        ("HOME".into(), dirs.home.as_os_str().to_os_string()),
        ("TMPDIR".into(), dirs.tmp.as_os_str().to_os_string()),
        ("XDG_CACHE_HOME".into(), dirs.cache.as_os_str().to_os_string()),
        ("XDG_CONFIG_HOME".into(), dirs.config.as_os_str().to_os_string()),
        ("XDG_DATA_HOME".into(), dirs.data.as_os_str().to_os_string()),
        ("MESA_SHADER_CACHE_DIR".into(), dirs.mesa_cache.as_os_str().to_os_string()),
        ("GIZLET_SAVE_DIR".into(), dirs.save_root.as_os_str().to_os_string()),
    ];
    if env_cfg.sdl_videodriver.is_none() {
        out.push(("SDL_VIDEODRIVER".into(), OsString::from("kmsdrm")));
    }
    if env_cfg.sdl_audiodriver.is_none() {
        out.push(("SDL_AUDIODRIVER".into(), OsString::from("alsa")));
    }
    if env_cfg.gizlet_lang.is_none() {
        out.push(("GIZLET_LANG".into(), OsString::from("zh-CN")));
    }
    if env_cfg.sdl_gamecontrollerconfig.is_none() {
        out.push((
            "SDL_GAMECONTROLLERCONFIG".into(),
            OsString::from(FALLBACK_R36S_GAMECONTROLLERCONFIG),
        ));
    }
    out
}

fn join_lib_path(rt1_lib: &Path, existing: Option<&OsStr>) -> OsString {
    let mut out = rt1_lib.as_os_str().to_os_string();
    if let Some(prev) = existing {
        if !prev.is_empty() {
            out.push(":");
            out.push(prev);
        }
    }
    out
}

pub fn plan_launch<F>(
    cfg: &RunConfig,
    resolved: &ResolvedEntry,
    dirs: &SandboxDirs,
    gizbox_bin: &Path,
    is_exec: F,
) -> LaunchPlan
where
    F: Fn(&Path) -> bool,
{
    let mut engine_args: Vec<OsString> = Vec::with_capacity(6 + cfg.extra_args.len());
    engine_args.push(OsString::from("run"));
    engine_args.push(OsString::from("--save"));
    engine_args.push(dirs.save_root.as_os_str().to_os_string());
    engine_args.extend(cfg.extra_args.iter().cloned());
    engine_args.push(resolved.entry_path.as_os_str().to_os_string());

    let env = build_sandbox_env(&cfg.env, dirs);
    let (program, args) = if let Some(ref rt1) = cfg.env.runtime_1 {
        let gizlet_run = rt1.join("bin").join("gizlet-run");
        let ld_so = rt1.join("lib").join("ld-linux-aarch64.so.1");
        if is_exec(&gizlet_run) {
            let mut a = Vec::with_capacity(1 + engine_args.len());
            a.push(gizbox_bin.as_os_str().to_os_string());
            a.extend(engine_args);
            (gizlet_run, a)
        } else if is_exec(&ld_so) {
            let lib_path = join_lib_path(&rt1.join("lib"), cfg.env.ld_library_path.as_deref());
            let mut a = Vec::with_capacity(3 + engine_args.len());
            a.push(OsString::from("--library-path"));
            a.push(lib_path);
            a.push(gizbox_bin.as_os_str().to_os_string());
            a.extend(engine_args);
            (ld_so, a)
        } else {
            (gizbox_bin.to_path_buf(), engine_args)
        }
    } else {
        (gizbox_bin.to_path_buf(), engine_args)
    };

    LaunchPlan {
        program,
        args,
        env,
        current_dir: resolved.canon_dir.clone(),
        entry_path: resolved.entry_path.clone(),
        save_dir: dirs.save_root.clone(),
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn format_plan_json(plan: &LaunchPlan) -> String {
    let mut out = String::from("{\n");
    out.push_str(&format!(
        "  \"program\": {},\n",
        json_escape(&plan.program.to_string_lossy())
    ));
    out.push_str("  \"args\": [");
    for (i, a) in plan.args.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&json_escape(&a.to_string_lossy()));
    }
    out.push_str("],\n");
    out.push_str(&format!(
        "  \"entry_path\": {},\n",
        json_escape(&plan.entry_path.to_string_lossy())
    ));
    out.push_str(&format!(
        "  \"save_dir\": {}\n",
        json_escape(&plan.save_dir.to_string_lossy())
    ));
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_entry_paths_strictly() {
        assert_eq!(validate_entry_path("game.gbx").unwrap(), "game.gbx");
        assert_eq!(validate_entry_path("data/game.gbx").unwrap(), "data/game.gbx");
        assert_eq!(validate_entry_path(".").unwrap(), ".");
        assert!(validate_entry_path("").is_err());
        assert!(validate_entry_path("/etc/passwd").is_err());
        assert!(validate_entry_path("../game.gbx").is_err());
        assert!(validate_entry_path("a/../b.gbx").is_err());
        assert!(validate_entry_path("a\\b.gbx").is_err());
    }

    #[test]
    fn parses_runner_command_with_passthrough_args() {
        let args: Vec<OsString> = vec![
            "run".into(),
            "--dir=/app".into(),
            "--entry=game.gbx".into(),
            "--save=/save".into(),
            "--".into(),
            "--fps-log".into(),
        ];
        let action = parse_args(&args, EnvConfig::default()).unwrap();
        match action {
            CommandAction::Run(cfg) => {
                assert_eq!(cfg.dir, PathBuf::from("/app"));
                assert_eq!(cfg.entry, "game.gbx");
                assert_eq!(cfg.save, PathBuf::from("/save"));
                assert_eq!(cfg.extra_args, vec![OsString::from("--fps-log")]);
            }
            _ => panic!("expected Run"),
        }
    }

    #[test]
    fn plans_launch_through_runtime1_gizlet_run() {
        let cfg = RunConfig {
            dir: PathBuf::from("/app"),
            entry: "game.gbx".into(),
            save: PathBuf::from("/save"),
            dry_run: true,
            extra_args: vec!["--quality=handheld".into()],
            env: EnvConfig {
                runtime_1: Some(PathBuf::from("/data/device/runtime/1")),
                ..EnvConfig::default()
            },
        };
        let resolved = ResolvedEntry {
            canon_dir: PathBuf::from("/app"),
            entry_path: PathBuf::from("/app/game.gbx"),
        };
        let dirs = SandboxDirs {
            save_root: PathBuf::from("/save"),
            home: PathBuf::from("/save/home"),
            tmp: PathBuf::from("/save/tmp"),
            cache: PathBuf::from("/save/cache"),
            mesa_cache: PathBuf::from("/save/cache/mesa"),
            config: PathBuf::from("/save/config"),
            data: PathBuf::from("/save/data"),
        };
        let plan = plan_launch(
            &cfg,
            &resolved,
            &dirs,
            Path::new("/mnt/runner/bin/gizbox"),
            |p| p == Path::new("/data/device/runtime/1/bin/gizlet-run"),
        );
        assert_eq!(plan.program, PathBuf::from("/data/device/runtime/1/bin/gizlet-run"));
        assert_eq!(plan.args[0], OsString::from("/mnt/runner/bin/gizbox"));
        assert_eq!(plan.args[1], OsString::from("run"));
        assert_eq!(plan.args.last().unwrap(), &OsString::from("/app/game.gbx"));
    }
}
