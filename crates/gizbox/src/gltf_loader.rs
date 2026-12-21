//! Clean standard glTF 2.0 / GLB 3D model loader for `gizbox`.
//! Features:
//! - `KHR_texture_transform` UV support
//! - Multi-variant asset pack splitting (`load_gltf_variants`)
//! - Automatic `game-kit-pack::meshopt` QEM decimation, 2-tri leaf-card canopy baking & branch filtering
//! - Fast binary `.gxm` disk cache (`assets/cooked/*.gxm`) skipping multi-MB `.bin` parses on startup
//! - Automatic companion 1K PNG Alpha-map attachment & black-keyed JPEG foliage cutout recovery
//! - Direct `StaticBatcher` integration collapsing hundreds of static props into ~25 GPU draw calls!

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use game_kit_gfx::{GfxDevice, TextureId};
use gizbox_core::{Mat4, MeshData, Vec3, WorldVertex};
use gizbox_render::{DrawItem, GizboxRenderer, GpuMesh, MaterialKind};
use gltf::material::AlphaMode;
use image::imageops::FilterType;

use crate::mesh_opt::{
    decimate_solid_mesh, load_cooked_cache, save_cooked_cache, simplify_branch_components,
    simplify_leaf_canopy, CookedModel, CookedPart, StaticBatcher,
};

#[derive(Clone, Debug)]
pub struct ModelPart {
    pub mesh: GpuMesh,
    pub cpu: MeshData,
    pub albedo: TextureId,
    pub normal_rough: TextureId,
    pub base_color: [f32; 4],
    pub roughness: f32,
    pub metallic: f32,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub is_foliage: bool,
}

#[derive(Clone, Debug)]
pub struct GltfModel {
    pub parts: Vec<ModelPart>,
    pub height: f32,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct GltfLoadOptions {
    /// Max dimension (px) for embedded/referenced PBR textures.
    pub max_tex_dim: u32,
    /// Automatically compute smooth height-based wind sway (`color.a`) for foliage/trees.
    pub wind_sway_from_y: Option<f32>,
    /// Override scale baked directly into normalized model vertices.
    pub bake_scale: f32,
    /// Center the model's XZ bounding box onto `(0, 0)`.
    pub center_xz: bool,
    /// Max triangles per solid mesh part after `game-kit-pack::meshopt` QEM decimation.
    pub max_part_tris: usize,
    /// Target oriented 2-tri leaf cards when simplifying ultra-dense VFX tree canopies.
    pub target_leaves: usize,
    /// Scale multiplier applied to each kept leaf card so canopy fullness stays lush!
    pub leaf_scale: f32,
}

impl Default for GltfLoadOptions {
    fn default() -> Self {
        Self {
            max_tex_dim: 512,
            wind_sway_from_y: None,
            bake_scale: 1.0,
            center_xz: true,
            max_part_tris: 1100,
            target_leaves: 1450,
            leaf_scale: 2.55,
        }
    }
}

impl GltfModel {
    pub fn total_tris(&self) -> usize {
        self.parts.iter().map(|p| p.cpu.indices.len() / 3).sum()
    }

    pub fn emit(&self, model: Mat4, ground_y: f32, tint: [f32; 3], wind_scale: f32, out: &mut Vec<DrawItem>) {
        for p in &self.parts {
            let mut d = DrawItem::opaque(p.mesh, model, MaterialKind::Solid, ground_y);
            d.albedo_tex = Some(p.albedo);
            d.normal_tex = Some(p.normal_rough);
            d.tint = [
                p.base_color[0] * tint[0],
                p.base_color[1] * tint[1],
                p.base_color[2] * tint[2],
                p.base_color[3],
            ];
            d.roughness = p.roughness;
            d.metallic = p.metallic;
            d.normal_strength = if p.is_foliage { 0.65 } else { 0.92 };
            d.alpha_cutoff = p.alpha_cutoff;
            d.double_sided = p.double_sided;
            d.wind_scale = if p.is_foliage { wind_scale } else { wind_scale * 0.25 };
            d.foliage_sss = if p.is_foliage { 0.88 } else { 0.0 };
            out.push(d);
        }
    }

    /// Push this static glTF instance directly into a `StaticBatcher` (collapsing hundreds of draw calls!).
    pub fn batch_into(
        &self,
        batcher: &mut StaticBatcher,
        model: Mat4,
        ground_y: f32,
        tint: [f32; 3],
        wind_scale: f32,
        cast_shadow: bool,
        emissive: [f32; 3],
        emissive_strength: f32,
        occluder_fade: f32,
    ) {
        for p in &self.parts {
            batcher.push(
                &p.cpu,
                model,
                MaterialKind::Solid,
                Some(p.albedo),
                Some(p.normal_rough),
                [
                    p.base_color[0] * tint[0],
                    p.base_color[1] * tint[1],
                    p.base_color[2] * tint[2],
                    p.base_color[3],
                ],
                p.roughness,
                p.metallic,
                if p.is_foliage { 0.65 } else { 0.92 },
                if p.is_foliage { 0.88 } else { 0.0 },
                if p.is_foliage { wind_scale } else { wind_scale * 0.25 },
                p.alpha_cutoff,
                p.double_sided,
                cast_shadow,
                ground_y,
                emissive,
                emissive_strength,
                occluder_fade,
            );
        }
    }
}

fn gltf_mat4(m: [[f32; 4]; 4]) -> Mat4 {
    Mat4 { cols: m }
}

fn apply_tex_transform(uv: [f32; 2], tt: Option<&gltf::texture::TextureTransform<'_>>) -> [f32; 2] {
    if let Some(t) = tt {
        let s = t.scale();
        let o = t.offset();
        let (sr, cr) = t.rotation().sin_cos();
        let u = uv[0] * s[0];
        let v = uv[1] * s[1];
        [u * cr - v * sr + o[0], u * sr + v * cr + o[1]]
    } else {
        uv
    }
}

fn resize_if_needed(rgba: image::RgbaImage, max_dim: u32) -> image::RgbaImage {
    if rgba.width() > max_dim || rgba.height() > max_dim {
        let scale = max_dim as f32 / rgba.width().max(rgba.height()) as f32;
        let nw = (rgba.width() as f32 * scale).round().max(1.0) as u32;
        let nh = (rgba.height() as f32 * scale).round().max(1.0) as u32;
        image::imageops::resize(&rgba, nw, nh, FilterType::Triangle)
    } else {
        rgba
    }
}

fn load_image_rgba(
    base_dir: &Path,
    img: gltf::Image<'_>,
    buffers: &[Vec<u8>],
    max_dim: u32,
) -> Result<image::RgbaImage, String> {
    let raw = match img.source() {
        gltf::image::Source::View { view, .. } => {
            let buf = buffers.get(view.buffer().index()).ok_or("missing gltf image buffer")?;
            let start = view.offset();
            let end = start + view.length();
            image::load_from_memory(&buf[start..end])
                .map_err(|e| format!("decode gltf embedded image: {e}"))?
        }
        gltf::image::Source::Uri { uri, .. } => {
            let p = base_dir.join(uri);
            image::open(&p).map_err(|e| format!("open {}: {e}", p.display()))?
        }
    };
    Ok(resize_if_needed(raw.to_rgba8(), max_dim))
}

fn load_albedo_with_alpha(
    base_dir: &Path,
    img: gltf::Image<'_>,
    buffers: &[Vec<u8>],
    max_dim: u32,
    wants_alpha: bool,
) -> Result<image::RgbaImage, String> {
    let mut rgba = if wants_alpha {
        if let gltf::image::Source::Uri { uri, .. } = img.source() {
            let png_candidate = if uri.ends_with(".jpg") {
                Some(base_dir.join(format!("{}.png", &uri[..uri.len() - 4])))
            } else {
                None
            };
            if let Some(ref pc) = png_candidate {
                if pc.exists() {
                    if let Ok(im) = image::open(pc) {
                        resize_if_needed(im.to_rgba8(), max_dim)
                    } else {
                        load_image_rgba(base_dir, img.clone(), buffers, max_dim)?
                    }
                } else {
                    load_image_rgba(base_dir, img.clone(), buffers, max_dim)?
                }
            } else {
                load_image_rgba(base_dir, img.clone(), buffers, max_dim)?
            }
        } else {
            load_image_rgba(base_dir, img.clone(), buffers, max_dim)?
        }
    } else {
        load_image_rgba(base_dir, img.clone(), buffers, max_dim)?
    };

    if !wants_alpha {
        return Ok(rgba);
    }

    let min_alpha = rgba.pixels().map(|p| p[3]).min().unwrap_or(255);
    if min_alpha < 245 {
        return Ok(rgba);
    }

    if let gltf::image::Source::Uri { uri, .. } = img.source() {
        let mut candidates = Vec::new();
        if uri.contains("_diff") {
            let a_base = uri.replace("_diff", "_alpha");
            if let Some(stem) = a_base.strip_suffix(".jpg").or_else(|| a_base.strip_suffix(".png")) {
                candidates.push(base_dir.join(format!("{stem}.png")));
                candidates.push(base_dir.join(format!("{stem}.jpg")));
            }
        }
        if let Some(name) = img.name() {
            if let Some((_, suffix)) = name.split_once('-') {
                candidates.push(base_dir.join("textures").join(format!("{suffix}_1k.png")));
                candidates.push(base_dir.join("textures").join(format!("{suffix}_1k.jpg")));
                candidates.push(base_dir.join("textures").join(format!("{suffix}.png")));
            }
        }
        for cp in candidates {
            if cp.exists() {
                if let Ok(am) = image::open(&cp) {
                    let mut am_rgba = am.to_rgba8();
                    if am_rgba.dimensions() != rgba.dimensions() {
                        am_rgba = image::imageops::resize(&am_rgba, rgba.width(), rgba.height(), FilterType::Triangle);
                    }
                    for (px, apx) in rgba.pixels_mut().zip(am_rgba.pixels()) {
                        px[3] = apx[0];
                    }
                    return Ok(rgba);
                }
            }
        }
    }

    let (w, h) = rgba.dimensions();
    let corners = [
        rgba.get_pixel(0, 0),
        rgba.get_pixel(w - 1, 0),
        rgba.get_pixel(0, h - 1),
        rgba.get_pixel(w - 1, h - 1),
    ];
    let dark_corners = corners.iter().filter(|p| p[0].max(p[1]).max(p[2]) < 22).count();
    if dark_corners >= 2 {
        for px in rgba.pixels_mut() {
            let max_c = px[0].max(px[1]).max(px[2]) as f32;
            if max_c <= 10.0 {
                px[3] = 0;
            } else {
                let a = ((max_c - 10.0) / 22.0).clamp(0.0, 1.0);
                px[3] = (a * 255.0) as u8;
                if a < 0.95 && a > 0.25 {
                    let boost = (1.0 / a.max(0.45)).min(1.65);
                    px[0] = ((px[0] as f32 * boost).min(255.0)) as u8;
                    px[1] = ((px[1] as f32 * boost).min(255.0)) as u8;
                    px[2] = ((px[2] as f32 * boost).min(255.0)) as u8;
                }
            }
        }
    }
    Ok(rgba)
}

struct PrimInstance {
    mesh_idx: usize,
    prim_idx: usize,
    xform: Mat4,
}

fn collect_node_prims(node: gltf::Node<'_>, parent: Mat4, out: &mut Vec<PrimInstance>) {
    let local = gltf_mat4(node.transform().matrix());
    let world = parent.mul(local);
    if let Some(mesh) = node.mesh() {
        for (pi, _) in mesh.primitives().enumerate() {
            out.push(PrimInstance {
                mesh_idx: mesh.index(),
                prim_idx: pi,
                xform: world,
            });
        }
    }
    for child in node.children() {
        collect_node_prims(child, world, out);
    }
}

struct SharedGltfCache {
    albedo_cache: HashMap<(usize, bool), TextureId>,
    nor_cache: HashMap<(Option<usize>, Option<usize>), TextureId>,
}

fn cache_file_path(gltf_path: &Path, tag: &str, opts: GltfLoadOptions) -> PathBuf {
    let stem = gltf_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("model");
    let cooked_dir = gltf_path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|assets| assets.join("cooked"))
        .unwrap_or_else(|| gltf_path.parent().unwrap_or_else(|| Path::new(".")).join("cooked"));
    cooked_dir.join(format!(
        "{stem}_{tag}_t{}_l{}.gxm",
        opts.max_part_tris, opts.target_leaves
    ))
}

fn cook_instances_geometry(
    doc: &gltf::Gltf,
    buffers: &[Vec<u8>],
    instances: &[PrimInstance],
    opts: GltfLoadOptions,
) -> Result<CookedModel, String> {
    let meshes: Vec<gltf::Mesh<'_>> = doc.meshes().collect();
    let materials: Vec<gltf::Material<'_>> = doc.materials().collect();
    let mut parts: Vec<CookedPart> = Vec::new();
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;

    for inst in instances {
        let mesh = &meshes[inst.mesh_idx];
        let Some(prim) = mesh.primitives().nth(inst.prim_idx) else {
            continue;
        };
        let reader = prim.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
        let Some(pos_it) = reader.read_positions() else {
            continue;
        };
        let positions: Vec<[f32; 3]> = pos_it.collect();
        let normals: Vec<[f32; 3]> = reader
            .read_normals()
            .map(|it| it.collect())
            .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
        let uvs: Vec<[f32; 2]> = reader
            .read_tex_coords(0)
            .map(|tc| tc.into_f32().collect())
            .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
        let colors: Vec<[f32; 4]> = reader
            .read_colors(0)
            .map(|c| c.into_rgba_f32().collect())
            .unwrap_or_else(|| vec![[1.0, 1.0, 1.0, 1.0]; positions.len()]);

        let mat_idx = prim.material().index();
        let tt = mat_idx
            .and_then(|mi| materials.get(mi))
            .and_then(|m| m.pbr_metallic_roughness().base_color_texture())
            .and_then(|info| info.texture_transform());

        let mut data = MeshData::new();
        data.vertices.reserve(positions.len());
        for i in 0..positions.len() {
            let lp = Vec3::new(positions[i][0], positions[i][1], positions[i][2]);
            let wp = inst.xform.transform_point(lp) * opts.bake_scale;
            let wn = inst.xform.transform_normal(Vec3::new(normals[i][0], normals[i][1], normals[i][2]));
            min_x = min_x.min(wp.x);
            max_x = max_x.max(wp.x);
            min_y = min_y.min(wp.y);
            max_y = max_y.max(wp.y);
            min_z = min_z.min(wp.z);
            max_z = max_z.max(wp.z);
            let uv = apply_tex_transform(uvs[i], tt.as_ref());
            data.vertices.push(WorldVertex {
                pos: wp.to_array(),
                normal: wn.to_array(),
                uv,
                color: [colors[i][0], colors[i][1], colors[i][2], 0.0],
            });
        }
        if let Some(ind_reader) = reader.read_indices() {
            data.indices.extend(ind_reader.into_u32());
        } else {
            data.indices.extend(0..positions.len() as u32);
        }
        parts.push(CookedPart { data, mat_idx });
    }

    if !min_y.is_finite() {
        return Err("gltf contains no geometry".to_string());
    }
    let height = (max_y - min_y).max(0.01);
    let cx = if opts.center_xz { (min_x + max_x) * 0.5 } else { 0.0 };
    let cz = if opts.center_xz { (min_z + max_z) * 0.5 } else { 0.0 };
    let mut max_r2 = 0.0f32;
    for rp in &mut parts {
        for v in &mut rp.data.vertices {
            v.pos[0] -= cx;
            v.pos[1] -= min_y;
            v.pos[2] -= cz;
            let r2 = v.pos[0] * v.pos[0] + v.pos[2] * v.pos[2];
            if r2 > max_r2 {
                max_r2 = r2;
            }
        }
    }
    let radius = max_r2.sqrt();
    if let Some(start_y) = opts.wind_sway_from_y {
        for rp in &mut parts {
            for v in &mut rp.data.vertices {
                let rel = ((v.pos[1] - start_y) / (height - start_y).max(0.25)).clamp(0.0, 1.0);
                let radial = (v.pos[0] * v.pos[0] + v.pos[2] * v.pos[2]).sqrt() / radius.max(0.25);
                v.color[3] = (rel * (0.35 + 0.65 * radial)).clamp(0.0, 1.0);
            }
        }
    }

    // Real-time geometry cooking: turn multi-million-triangle VFX scans into crisp game-ready LOD meshes!
    for rp in &mut parts {
        let orig_tris = rp.data.indices.len() / 3;
        let mat = rp.mat_idx.and_then(|i| materials.get(i));
        let mname = mat.and_then(|m| m.name()).unwrap_or("").to_lowercase();
        let is_leaf_canopy = mname.contains("leaf") || mname.contains("leaves");
        let is_branches = mname.contains("branch");
        let is_small_foliage = mname.contains("fern")
            || mname.contains("grass")
            || mname.contains("shrub")
            || mname.contains("calathea")
            || mname.contains("plant");

        if is_leaf_canopy && orig_tris > opts.target_leaves * 3 {
            simplify_leaf_canopy(&mut rp.data, opts.target_leaves, opts.leaf_scale);
        } else if is_branches && orig_tris > 12_000 {
            simplify_branch_components(&mut rp.data, 38, opts.max_part_tris.min(950));
        } else if is_small_foliage && orig_tris > opts.max_part_tris {
            decimate_solid_mesh(&mut rp.data, opts.max_part_tris);
        } else if orig_tris > opts.max_part_tris {
            decimate_solid_mesh(&mut rp.data, opts.max_part_tris);
        }
    }

    Ok(CookedModel { height, radius, parts })
}

fn upload_cooked_model(
    gpu: &mut GfxDevice,
    renderer: &GizboxRenderer,
    base_dir: &Path,
    doc: &gltf::Gltf,
    buffers: &[Vec<u8>],
    cooked: CookedModel,
    opts: GltfLoadOptions,
    cache: &mut SharedGltfCache,
    label_prefix: &str,
) -> Result<GltfModel, String> {
    let materials: Vec<gltf::Material<'_>> = doc.materials().collect();
    let mut parts = Vec::with_capacity(cooked.parts.len());

    for (pi, rp) in cooked.parts.into_iter().enumerate() {
        let mat = rp.mat_idx.and_then(|i| materials.get(i));
        let (base_color, roughness, metallic, alpha_cutoff, double_sided, is_foliage, albedo_tex, normal_tex) =
            if let Some(m) = mat {
                let pbr = m.pbr_metallic_roughness();
                let bc = pbr.base_color_factor();
                let rough = pbr.roughness_factor();
                let metal = pbr.metallic_factor();
                let mname = m.name().unwrap_or("").to_lowercase();
                let name_foliage = mname.contains("leaf")
                    || mname.contains("leaves")
                    || mname.contains("fern")
                    || mname.contains("grass")
                    || mname.contains("shrub")
                    || mname.contains("calathea")
                    || mname.contains("foliage")
                    || mname.contains("plant");
                let wants_alpha = matches!(m.alpha_mode(), AlphaMode::Mask | AlphaMode::Blend) || name_foliage;
                let cut = if wants_alpha {
                    m.alpha_cutoff().unwrap_or(0.42).clamp(0.25, 0.55)
                } else {
                    0.0
                };
                let foliage = wants_alpha;
                let dbl = m.double_sided() || foliage;

                let a_tex = if let Some(info) = pbr.base_color_texture() {
                    let img_idx = info.texture().source().index();
                    let key = (img_idx, wants_alpha);
                    if let Some(&tid) = cache.albedo_cache.get(&key) {
                        tid
                    } else {
                        let rgba = load_albedo_with_alpha(
                            base_dir,
                            info.texture().source(),
                            buffers,
                            opts.max_tex_dim,
                            wants_alpha,
                        )?;
                        let (w, h) = rgba.dimensions();
                        let tid = GizboxRenderer::upload_rgba(gpu, w, h, rgba.as_raw(), true, "gltf_albedo")?;
                        cache.albedo_cache.insert(key, tid);
                        tid
                    }
                } else {
                    renderer.white_texture()
                };

                let n_img_idx = m.normal_texture().map(|t| t.texture().source().index());
                let mr_img_idx = pbr.metallic_roughness_texture().map(|t| t.texture().source().index());
                // Handheld `world_lite` does not sample tangent-space normal maps — skip decoding them for faster boot & smaller .gzl!
                let load_nor = gizbox_render::QualityProfile::detect() != gizbox_render::QualityProfile::Handheld;
                let n_tex = if load_nor && (n_img_idx.is_some() || mr_img_idx.is_some()) {
                    let key = (n_img_idx, mr_img_idx);
                    if let Some(&tid) = cache.nor_cache.get(&key) {
                        tid
                    } else {
                        let mut n_rgba = if let Some(nt) = m.normal_texture() {
                            load_image_rgba(base_dir, nt.texture().source(), buffers, opts.max_tex_dim)
                                .unwrap_or_else(|_| image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128, 255, 255])))
                        } else {
                            image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128, 255, 255]))
                        };
                        if let Some(mrt) = pbr.metallic_roughness_texture() {
                            if let Ok(mut mr) = load_image_rgba(base_dir, mrt.texture().source(), buffers, opts.max_tex_dim) {
                                if n_rgba.width() == 4 && mr.width() > 4 {
                                    n_rgba = image::RgbaImage::from_pixel(
                                        mr.width(),
                                        mr.height(),
                                        image::Rgba([128, 128, 255, 255]),
                                    );
                                } else if mr.dimensions() != n_rgba.dimensions() {
                                    mr = image::imageops::resize(&mr, n_rgba.width(), n_rgba.height(), FilterType::Triangle);
                                }
                                for (npx, mpx) in n_rgba.pixels_mut().zip(mr.pixels()) {
                                    npx[3] = mpx[1];
                                }
                            }
                        } else {
                            let r_byte = (rough.clamp(0.0, 1.0) * 255.0) as u8;
                            for npx in n_rgba.pixels_mut() {
                                npx[3] = r_byte;
                            }
                        }
                        let (w, h) = n_rgba.dimensions();
                        let tid = GizboxRenderer::upload_rgba(gpu, w, h, n_rgba.as_raw(), true, "gltf_nor")?;
                        cache.nor_cache.insert(key, tid);
                        tid
                    }
                } else {
                    renderer.flat_normal_texture()
                };

                (bc, if mr_img_idx.is_some() { 1.0 } else { rough }, metal, cut, dbl, foliage, a_tex, n_tex)
            } else {
                ([1.0; 4], 0.85, 0.0, 0.0, false, false, renderer.white_texture(), renderer.flat_normal_texture())
            };

        let gpu_mesh = renderer.upload_mesh(gpu, &rp.data, &format!("{label_prefix}_{pi}"))?;
        parts.push(ModelPart {
            mesh: gpu_mesh,
            cpu: rp.data,
            albedo: albedo_tex,
            normal_rough: normal_tex,
            base_color,
            roughness,
            metallic,
            alpha_cutoff,
            double_sided,
            is_foliage,
        });
    }

    Ok(GltfModel {
        parts,
        height: cooked.height,
        radius: cooked.radius,
    })
}

fn load_buffers(base_dir: &Path, doc: &gltf::Gltf) -> Result<Vec<Vec<u8>>, String> {
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    for buf in doc.buffers() {
        match buf.source() {
            gltf::buffer::Source::Bin => {
                buffers.push(doc.blob.clone().ok_or("missing GLB binary blob")?);
            }
            gltf::buffer::Source::Uri(uri) => {
                let bp = base_dir.join(uri);
                buffers.push(fs::read(&bp).map_err(|e| format!("read {}: {e}", bp.display()))?);
            }
        }
    }
    Ok(buffers)
}

/// Load a standard `.gltf` or `.glb` file as a single combined, QEM-optimized `GltfModel`
/// (with automatic `.gxm` cooked geometry caching!).
pub fn load_gltf_model(
    gpu: &mut GfxDevice,
    renderer: &GizboxRenderer,
    path: &Path,
    opts: GltfLoadOptions,
) -> Result<GltfModel, String> {
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let doc = gltf::Gltf::open(path).map_err(|e| format!("open gltf {}: {e}", path.display()))?;
    let cpath = cache_file_path(path, "m", opts);

    let (cooked, buffers) = if let Some(mut list) = load_cooked_cache(&cpath) {
        if let Some(m) = list.pop() {
            let need_bin = doc.blob.is_some();
            let bufs = if need_bin { load_buffers(base_dir, &doc)? } else { Vec::new() };
            (m, bufs)
        } else {
            let bufs = load_buffers(base_dir, &doc)?;
            let mut instances = Vec::new();
            if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
                for node in scene.nodes() { collect_node_prims(node, Mat4::IDENTITY, &mut instances); }
            }
            let c = cook_instances_geometry(&doc, &bufs, &instances, opts)?;
            let _ = save_cooked_cache(&cpath, &[CookedModel { height: c.height, radius: c.radius, parts: Vec::new() }]);
            (c, bufs)
        }
    } else {
        let bufs = load_buffers(base_dir, &doc)?;
        let mut instances = Vec::new();
        if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
            for node in scene.nodes() {
                collect_node_prims(node, Mat4::IDENTITY, &mut instances);
            }
        } else {
            for node in doc.nodes() {
                collect_node_prims(node, Mat4::IDENTITY, &mut instances);
            }
        }
        let c = cook_instances_geometry(&doc, &bufs, &instances, opts)?;
        let _ = save_cooked_cache(&cpath, std::slice::from_ref(&c));
        (c, bufs)
    };

    let mut cache = SharedGltfCache {
        albedo_cache: HashMap::new(),
        nor_cache: HashMap::new(),
    };
    upload_cooked_model(gpu, renderer, base_dir, &doc, &buffers, cooked, opts, &mut cache, "gltf_m")
}

/// Load a multi-variant glTF asset pack splitting EACH top-level scene node into its own
/// XZ-centered, `y = 0`-grounded, QEM-optimized `GltfModel` sharing GPU textures (with `.gxm` cache!).
pub fn load_gltf_variants(
    gpu: &mut GfxDevice,
    renderer: &GizboxRenderer,
    path: &Path,
    mut opts: GltfLoadOptions,
) -> Result<Vec<GltfModel>, String> {
    opts.center_xz = true;
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let doc = gltf::Gltf::open(path).map_err(|e| format!("open gltf {}: {e}", path.display()))?;
    let cpath = cache_file_path(path, "v", opts);

    let (cooked_list, buffers) = if let Some(list) = load_cooked_cache(&cpath) {
        let need_bin = doc.blob.is_some();
        let bufs = if need_bin { load_buffers(base_dir, &doc)? } else { Vec::new() };
        (list, bufs)
    } else {
        let bufs = load_buffers(base_dir, &doc)?;
        let root_nodes: Vec<gltf::Node<'_>> = if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
            scene.nodes().collect()
        } else {
            doc.nodes().collect()
        };
        let mut list = Vec::new();
        for node in root_nodes {
            let mut instances = Vec::new();
            collect_node_prims(node, Mat4::IDENTITY, &mut instances);
            if instances.is_empty() {
                continue;
            }
            if let Ok(c) = cook_instances_geometry(&doc, &bufs, &instances, opts) {
                list.push(c);
            }
        }
        if !list.is_empty() {
            let _ = save_cooked_cache(&cpath, &list);
        }
        (list, bufs)
    };

    if cooked_list.is_empty() {
        return Err(format!("gltf {} yielded no variants", path.display()));
    }

    let mut cache = SharedGltfCache {
        albedo_cache: HashMap::new(),
        nor_cache: HashMap::new(),
    };
    let mut models = Vec::with_capacity(cooked_list.len());
    for (ni, cooked) in cooked_list.into_iter().enumerate() {
        models.push(upload_cooked_model(
            gpu,
            renderer,
            base_dir,
            &doc,
            &buffers,
            cooked,
            opts,
            &mut cache,
            &format!("gltf_v{ni}"),
        )?);
    }
    Ok(models)
}
