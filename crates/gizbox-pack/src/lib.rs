//! Offline `.gbx` game package cooker & budget validator powered by `game-kit-pack`.
//!
//! Converts any loose Gizbox game directory (`game.json`, `scenes/*.json`, `scripts/*.lua`,
//! `assets/*`) into a deterministic `.gbx` archive tuned for either `Handheld` (384px textures,
//! optional ETC2 validation, skipping normal/roughness maps) or `Desktop` (1024px full PBR).

use gizbox_core::GameManifest;
use image::imageops::FilterType;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookProfile {
    Desktop,
    Handheld,
}

#[derive(Clone, Debug)]
pub struct PackOptions {
    pub profile: CookProfile,
    pub max_tex_dim: u32,
    pub strip_normal_rough_maps: bool,
    pub generate_etc2_sidecar: bool,
}

impl PackOptions {
    pub fn for_profile(profile: CookProfile) -> Self {
        match profile {
            CookProfile::Desktop => Self {
                profile,
                max_tex_dim: 1024,
                strip_normal_rough_maps: false,
                generate_etc2_sidecar: false,
            },
            CookProfile::Handheld => Self {
                profile,
                max_tex_dim: 384,
                strip_normal_rough_maps: true,
                generate_etc2_sidecar: false,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct PackReport {
    pub game_id: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub textures_resized: usize,
    pub maps_stripped: usize,
    pub etc2_blocks_encoded: usize,
    pub warnings: Vec<String>,
}

/// Validates and packs a game project directory into a deterministic `.gbx` archive.
pub fn pack_game_dir(
    project_dir: &Path,
    output_gbx: &Path,
    opts: &PackOptions,
) -> Result<PackReport, String> {
    let manifest_path = project_dir.join("game.json");
    if !manifest_path.is_file() {
        return Err(format!("missing game.json in {}", project_dir.display()));
    }
    let manifest_raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read game.json: {e}"))?;
    let manifest: GameManifest = serde_json::from_str(&manifest_raw)
        .map_err(|e| format!("invalid game.json: {e}"))?;

    let entry_script = project_dir.join(&manifest.entry_script);
    if !entry_script.is_file() {
        return Err(format!(
            "entry_script {:?} not found in {}",
            manifest.entry_script,
            project_dir.display()
        ));
    }

    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut textures_resized = 0usize;
    let mut maps_stripped = 0usize;
    let mut etc2_blocks_encoded = 0usize;
    let mut warnings = Vec::new();

    collect_and_cook(
        project_dir,
        project_dir,
        opts,
        &mut entries,
        &mut textures_resized,
        &mut maps_stripped,
        &mut etc2_blocks_encoded,
        &mut warnings,
    )?;

    if let Some(parent) = output_gbx.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("create output dir: {e}"))?;
        }
    }

    let fh = fs::File::create(output_gbx)
        .map_err(|e| format!("create {}: {e}", output_gbx.display()))?;
    let mut zw = zip::ZipWriter::new(fh);
    let fixed_time = zip::DateTime::from_date_and_time(2026, 1, 1, 0, 0, 0)
        .unwrap_or_else(|_| zip::DateTime::default());

    for (rel, data) in &entries {
        let lower = rel.to_ascii_lowercase();
        let method = if lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".png")
            || lower.ends_with(".ogg")
            || lower.ends_with(".mp3")
        {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        let zopts = zip::write::SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(fixed_time)
            .unix_permissions(0o644);
        zw.start_file(rel, zopts)
            .map_err(|e| format!("zip start {rel}: {e}"))?;
        zw.write_all(data)
            .map_err(|e| format!("zip write {rel}: {e}"))?;
    }
    zw.finish().map_err(|e| format!("zip finish: {e}"))?;

    let total_bytes = fs::metadata(output_gbx).map(|m| m.len()).unwrap_or(0);
    if opts.profile == CookProfile::Handheld && total_bytes > 24 * 1024 * 1024 {
        warnings.push(format!(
            "Handheld .gbx is {:.1} MiB (> 24 MiB recommendation); consider trimming textures",
            total_bytes as f64 / (1024.0 * 1024.0)
        ));
    }

    Ok(PackReport {
        game_id: manifest.id,
        file_count: entries.len(),
        total_bytes,
        textures_resized,
        maps_stripped,
        etc2_blocks_encoded,
        warnings,
    })
}

#[allow(clippy::too_many_arguments)]
fn collect_and_cook(
    root: &Path,
    dir: &Path,
    opts: &PackOptions,
    out: &mut BTreeMap<String, Vec<u8>>,
    textures_resized: &mut usize,
    maps_stripped: &mut usize,
    etc2_blocks_encoded: &mut usize,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let mut items: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("read_dir {}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .collect();
    items.sort_by_key(|e| e.file_name());

    for entry in items {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "target" || name == "dist" {
            continue;
        }
        if p.is_dir() {
            collect_and_cook(
                root,
                &p,
                opts,
                out,
                textures_resized,
                maps_stripped,
                etc2_blocks_encoded,
                warnings,
            )?;
            continue;
        }
        if !p.is_file() {
            continue;
        }
        let rel = p
            .strip_prefix(root)
            .map_err(|e| format!("strip_prefix: {e}"))?
            .to_string_lossy()
            .replace('\\', "/");
        let lower = rel.to_ascii_lowercase();

        // Handheld optimization: skip unused PBR normal/roughness/AO textures (Mali-G31 vertex-lit shader ignores them).
        if opts.strip_normal_rough_maps
            && (lower.contains("_nor_")
                || lower.contains("_arm_")
                || lower.contains("_rough_")
                || lower.ends_with("_nor.jpg")
                || lower.ends_with("_rough.jpg"))
        {
            *maps_stripped += 1;
            continue;
        }

        let raw = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
        if lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png") {
            match image::load_from_memory(&raw) {
                Ok(img) => {
                    let (w, h) = (img.width(), img.height());
                    let max_d = opts.max_tex_dim;
                    if w > max_d || h > max_d {
                        let resized = img.resize(max_d, max_d, FilterType::Triangle);
                        let mut enc = Vec::new();
                        if lower.ends_with(".png") {
                            resized
                                .write_to(&mut std::io::Cursor::new(&mut enc), image::ImageFormat::Png)
                                .map_err(|e| format!("encode png {rel}: {e}"))?;
                        } else {
                            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut enc, 86);
                            encoder
                                .encode_image(&resized.to_rgb8())
                                .map_err(|e| format!("encode jpeg {rel}: {e}"))?;
                        }
                        *textures_resized += 1;
                        if opts.generate_etc2_sidecar {
                            let rgba = resized.to_rgba8();
                            let etc2 = game_kit_pack::etc2::encode_etc2_level(
                                rgba.as_raw(),
                                rgba.width(),
                                rgba.height(),
                                game_kit_pack::etc2::Etc2Format::Rgba8Eac,
                            );
                            *etc2_blocks_encoded += etc2.len() / 16;
                            out.insert(format!("{rel}.etc2"), etc2);
                        }
                        out.insert(rel, enc);
                        continue;
                    }
                }
                Err(e) => {
                    warnings.push(format!("skipped image resize for {rel}: {e}"));
                }
            }
        }
        out.insert(rel, raw);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gizbox_core::GbxPackage;

    #[test]
    fn packs_deterministic_handheld_gbx_and_strips_normal_maps() {
        let dir = std::env::temp_dir().join("gizbox_pack_test_proj");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("scripts")).unwrap();
        fs::create_dir_all(dir.join("assets/textures")).unwrap();
        fs::write(
            dir.join("game.json"),
            r#"{"id":"io.gizlet.sample","name":"Sample","entry_script":"scripts/main.lua"}"#,
        )
        .unwrap();
        fs::write(dir.join("scripts/main.lua"), "function on_init() end\n").unwrap();
        fs::write(dir.join("assets/textures/wood_nor_gl_1k.jpg"), b"unused").unwrap();

        let out1 = std::env::temp_dir().join("gizbox_pack_1.gbx");
        let out2 = std::env::temp_dir().join("gizbox_pack_2.gbx");
        let r1 = pack_game_dir(&dir, &out1, &PackOptions::for_profile(CookProfile::Handheld)).unwrap();
        let r2 = pack_game_dir(&dir, &out2, &PackOptions::for_profile(CookProfile::Handheld)).unwrap();
        assert_eq!(r1.maps_stripped, 1);
        assert_eq!(r2.maps_stripped, 1);
        assert_eq!(fs::read(&out1).unwrap(), fs::read(&out2).unwrap());

        let pkg = GbxPackage::open(&out1).unwrap();
        assert_eq!(pkg.manifest().id, "io.gizlet.sample");
        assert!(!pkg.exists("assets/textures/wood_nor_gl_1k.jpg"));

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_file(&out1);
        let _ = fs::remove_file(&out2);
    }
}
