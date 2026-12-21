//! `.gbx` game package virtual filesystem (supports both packed `.gbx` ZIP archives
//! and loose project directories for zero-repack desktop iteration).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Top-level `game.json` manifest inside a `.gbx` package or game project directory.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameManifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_zh: Option<String>,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_entry_script")]
    pub entry_script: String,
    #[serde(default)]
    pub initial_scene: Option<String>,
    #[serde(default = "default_window_title")]
    pub window_title: String,
    #[serde(default = "default_preferred_fps")]
    pub target_fps: u32,
    /// Runtime mode: `"adventure"` (legacy default, e.g. Little Hunter) or `"scripted"`
    /// (100% Lua-driven generic mode for ARPG, Twin-Stick Shooter, Co-op Puzzle, etc.).
    #[serde(default)]
    pub mode: Option<String>,
    /// Input routing mode: `"single"`, `"twin_stick"`, or `"coop"` (dual gamepad + single-handheld dual-stick).
    #[serde(default)]
    pub input_mode: Option<String>,
    /// Default lighting palette: `"tropical"`, `"dungeon"`, `"neon"`, or `"temple"`.
    #[serde(default)]
    pub lighting: Option<String>,
    #[serde(default)]
    pub camera_distance: Option<f32>,
    #[serde(default)]
    pub camera_pitch_deg: Option<f32>,
    #[serde(default)]
    pub bgm: Option<String>,
}

fn default_version() -> String {
    "0.1.0".into()
}
fn default_entry_script() -> String {
    "scripts/main.lua".into()
}
fn default_window_title() -> String {
    "Gizbox Game".into()
}
fn default_preferred_fps() -> u32 {
    60
}

impl Default for GameManifest {
    fn default() -> Self {
        Self {
            id: "dev.gizbox.game".into(),
            name: "Gizbox Game".into(),
            name_zh: None,
            version: default_version(),
            entry_script: default_entry_script(),
            initial_scene: None,
            window_title: default_window_title(),
            target_fps: default_preferred_fps(),
            mode: None,
            input_mode: None,
            lighting: None,
            camera_distance: None,
            camera_pitch_deg: None,
            bgm: None,
        }
    }
}

/// Normalized POSIX path lookup inside a `.gbx` archive or loose project directory.
#[derive(Clone, Debug)]
pub struct GbxPackage {
    source_path: PathBuf,
    manifest: GameManifest,
    /// When loaded from a `.gbx` ZIP archive, all entries are indexed in memory for O(1) reads.
    /// When loaded from a directory, files are read directly from disk relative to `root_dir`.
    archive_files: Option<HashMap<String, Vec<u8>>>,
    root_dir: Option<PathBuf>,
}

fn normalize_rel(path: &str) -> Result<String, String> {
    let trimmed = path.trim().trim_start_matches("./");
    if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err(format!("invalid package path {path:?}"));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(format!("path traversal forbidden in package path {path:?}"));
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err(format!("empty normalized package path {path:?}"));
    }
    Ok(parts.join("/"))
}

impl GbxPackage {
    /// Opens either a packed `.gbx` archive file or an unpacked game project directory.
    pub fn open(path: &Path) -> Result<Self, String> {
        if path.is_dir() {
            Self::open_dir(path)
        } else if path.is_file() {
            Self::open_archive(path)
        } else {
            Err(format!("game entry not found: {}", path.display()))
        }
    }

    fn open_dir(dir: &Path) -> Result<Self, String> {
        let canon = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let manifest_path = canon.join("game.json");
        let manifest = if manifest_path.is_file() {
            let raw = fs::read_to_string(&manifest_path)
                .map_err(|e| format!("failed reading {}: {e}", manifest_path.display()))?;
            serde_json::from_str(&raw)
                .map_err(|e| format!("invalid {}: {e}", manifest_path.display()))?
        } else {
            GameManifest::default()
        };
        Ok(Self {
            source_path: canon.clone(),
            manifest,
            archive_files: None,
            root_dir: Some(canon),
        })
    }

    fn open_archive(file: &Path) -> Result<Self, String> {
        let fh = fs::File::open(file)
            .map_err(|e| format!("failed opening .gbx archive {}: {e}", file.display()))?;
        let mut zip = zip::ZipArchive::new(fh)
            .map_err(|e| format!("invalid .gbx archive {}: {e}", file.display()))?;
        let mut map = HashMap::with_capacity(zip.len());
        for i in 0..zip.len() {
            let mut entry = zip
                .by_index(i)
                .map_err(|e| format!("error reading zip entry {i}: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let norm = normalize_rel(entry.name())?;
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut buf)
                .map_err(|e| format!("error decompressing {norm}: {e}"))?;
            map.insert(norm, buf);
        }
        let manifest = if let Some(raw) = map.get("game.json") {
            let text = std::str::from_utf8(raw)
                .map_err(|e| format!("game.json is not valid UTF-8: {e}"))?;
            serde_json::from_str(text).map_err(|e| format!("invalid game.json in .gbx: {e}"))?
        } else {
            GameManifest::default()
        };
        Ok(Self {
            source_path: file.to_path_buf(),
            manifest,
            archive_files: Some(map),
            root_dir: None,
        })
    }

    pub fn manifest(&self) -> &GameManifest {
        &self.manifest
    }

    pub fn source_path(&self) -> &Path {
        &self.source_path
    }

    pub fn root_dir(&self) -> Option<&Path> {
        self.root_dir.as_deref()
    }

    pub fn is_archive(&self) -> bool {
        self.archive_files.is_some()
    }

    pub fn exists(&self, rel: &str) -> bool {
        let Ok(norm) = normalize_rel(rel) else {
            return false;
        };
        if let Some(ref map) = self.archive_files {
            map.contains_key(&norm)
        } else if let Some(ref root) = self.root_dir {
            root.join(&norm).is_file()
        } else {
            false
        }
    }

    pub fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String> {
        let norm = normalize_rel(rel)?;
        if let Some(ref map) = self.archive_files {
            map.get(&norm)
                .cloned()
                .ok_or_else(|| format!("missing entry {norm:?} in {}", self.source_path.display()))
        } else if let Some(ref root) = self.root_dir {
            let full = root.join(&norm);
            fs::read(&full).map_err(|e| format!("failed reading {}: {e}", full.display()))
        } else {
            Err("uninitialized GbxPackage".into())
        }
    }

    pub fn read_text(&self, rel: &str) -> Result<String, String> {
        let bytes = self.read_bytes(rel)?;
        String::from_utf8(bytes).map_err(|e| format!("{rel:?} is not valid UTF-8: {e}"))
    }

    pub fn list_files(&self) -> Vec<String> {
        if let Some(ref map) = self.archive_files {
            let mut keys: Vec<String> = map.keys().cloned().collect();
            keys.sort();
            keys
        } else if let Some(ref root) = self.root_dir {
            let mut out = Vec::new();
            collect_dir_files(root, root, &mut out);
            out.sort();
            out
        } else {
            Vec::new()
        }
    }
}

fn collect_dir_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_dir_files(root, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn opens_packed_gbx_archive_and_rejects_traversal() {
        let tmp = std::env::temp_dir().join("gizbox_core_test_pkg.gbx");
        {
            let fh = fs::File::create(&tmp).unwrap();
            let mut zw = zip::ZipWriter::new(fh);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file("game.json", opts).unwrap();
            zw.write_all(br#"{"id":"io.gizlet.test","name":"Test","entry_script":"scripts/main.lua"}"#).unwrap();
            zw.start_file("scripts/main.lua", opts).unwrap();
            zw.write_all(b"function init() end\n").unwrap();
            zw.finish().unwrap();
        }
        let pkg = GbxPackage::open(&tmp).unwrap();
        assert!(pkg.is_archive());
        assert_eq!(pkg.manifest().id, "io.gizlet.test");
        assert!(pkg.read_text("scripts/main.lua").unwrap().contains("init"));
        assert!(pkg.read_bytes("../secret").is_err());
        let _ = fs::remove_file(&tmp);
    }
}
