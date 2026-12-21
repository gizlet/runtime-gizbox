//! 5-Pass real-time 2.5D PBR renderer on top of `game-kit-gfx` (OpenGL 3.3 / GLES 3.0 / Vulkan 1.3).
//! Supports per-material Diffuse + Tangent-Space Normal Map + Packed Roughness, 2048x2048 PCF Shadow Map,
//! animated ocean & surf foam, 3D particles, and CJK coastal-glass HUD.

use std::path::Path;

use game_kit_gfx::{
    slice_as_bytes, Bindings, BlendState, BufferDesc, BufferId, BufferKind, BufferUsage, CullMode,
    DepthState, Filter, FrontFace, GfxDevice, GfxPod, IndexType, PassAction, PipelineDesc,
    PipelineId, PolygonOffset, Primitive, RenderTargetDesc, RenderTargetId, SamplerDesc, ShaderId,
    TextureDesc, TextureFormat, TextureId, TextureMip, VertexAttr, VertexBufferLayout,
    VertexFormat, VertexStep, Wrap,
};
use gizbox_core::{
    IsoCamera, Mat4, MeshData, ParticleVertex, TerrainVertex, Vec3, WaterVertex, WorldVertex,
};
use image::imageops::FilterType;

use crate::hud::HudCanvas;
use crate::shaders_gen;
use crate::textures;

/// Hardware quality profile allowing the same `gizbox` game to run crisply on both
/// high-DPI desktop GPUs and constrained RK3326 Mali-G31 MP2 Gizlet handhelds (`640x480`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityProfile {
    Desktop,
    Handheld,
}

impl QualityProfile {
    pub fn detect() -> Self {
        if let Ok(v) = std::env::var("GIZBOX_QUALITY") {
            match v.to_ascii_lowercase().as_str() {
                "handheld" | "lite" | "low" => return Self::Handheld,
                "desktop" | "high" => return Self::Desktop,
                _ => {}
            }
        }
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            Self::Handheld
        } else {
            Self::Desktop
        }
    }

    pub fn shadow_res(self) -> u32 {
        if let Ok(v) = std::env::var("GIZBOX_SHADOW_RES") {
            if let Ok(n) = v.parse::<u32>() {
                return n.clamp(128, 2048);
            }
        }
        match self {
            Self::Desktop => 2048,
            Self::Handheld => 448,
        }
    }

    pub fn shadows_enabled(self) -> bool {
        if let Ok(v) = std::env::var("GIZBOX_SHADOW") {
            if matches!(v.as_str(), "0" | "false" | "off") {
                return false;
            }
        }
        true
    }

    /// 3D scene internal resolution scale (`1.0` native pixel-perfect on both Desktop and Handheld 640x480!).
    pub fn render_scale(self) -> f32 {
        if let Ok(v) = std::env::var("GIZBOX_3D_SCALE") {
            if let Ok(s) = v.parse::<f32>() {
                return s.clamp(0.45, 1.0);
            }
        }
        1.0
    }

    pub fn tex_max_dim(self) -> u32 {
        match self {
            Self::Desktop => 512,
            Self::Handheld => 384,
        }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
struct WorldVtxPod(WorldVertex);
unsafe impl GfxPod for WorldVtxPod {}

#[derive(Clone, Copy)]
#[repr(C)]
struct TerrainVtxPod(TerrainVertex);
unsafe impl GfxPod for TerrainVtxPod {}

#[derive(Clone, Copy)]
#[repr(C)]
struct WaterVtxPod(WaterVertex);
unsafe impl GfxPod for WaterVtxPod {}

#[derive(Clone, Copy)]
#[repr(C)]
struct ParticleVtxPod(ParticleVertex);
unsafe impl GfxPod for ParticleVtxPod {}

#[derive(Clone, Copy)]
#[repr(C)]
struct ShadowFrameUbo {
    light_vp: Mat4,
    env: [f32; 4],
}
unsafe impl GfxPod for ShadowFrameUbo {}

#[derive(Clone, Copy)]
#[repr(C)]
struct ShadowDrawUbo {
    model: Mat4,
    params: [f32; 4],
}
unsafe impl GfxPod for ShadowDrawUbo {}

#[derive(Clone, Copy)]
#[repr(C)]
struct FrameUbo {
    view_proj: Mat4,
    light_vp: Mat4,
    cam_pos: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sky_color: [f32; 4],
    ground_color: [f32; 4],
    fog_color: [f32; 4],
    env: [f32; 4],
    shadow_params: [f32; 4],
    pt0_pos_rad: [f32; 4],
    pt0_col_int: [f32; 4],
    pt1_pos_rad: [f32; 4],
    pt1_col_int: [f32; 4],
    occluder_focus: [f32; 4],
}
unsafe impl GfxPod for FrameUbo {}

#[derive(Clone, Copy)]
#[repr(C)]
struct DrawUbo {
    model: Mat4,
    tint: [f32; 4],
    params: [f32; 4],
    emissive_ground: [f32; 4],
    pbr: [f32; 4],
    extra: [f32; 4],
}
unsafe impl GfxPod for DrawUbo {}

#[derive(Clone, Copy)]
#[repr(C)]
struct ParticleFrameUbo {
    view_proj: Mat4,
}
unsafe impl GfxPod for ParticleFrameUbo {}

#[derive(Clone, Copy)]
#[repr(C)]
struct BlitUbo {
    params: [f32; 4],
}
unsafe impl GfxPod for BlitUbo {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialKind {
    Wood,
    Planks,
    Rock,
    Canvas,
    Thatch,
    PalmFrond,
    BushLeaf,
    Sand,
    Grass,
    Solid,
}

#[derive(Clone, Copy, Debug)]
pub struct PointLight {
    pub pos: Vec3,
    pub radius: f32,
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for PointLight {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            radius: 1.0,
            color: [1.0, 0.6, 0.2],
            intensity: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LightingState {
    pub sun_dir: Vec3,
    pub sun_color: [f32; 3],
    pub sky_color: [f32; 3],
    pub ground_color: [f32; 3],
    pub fog_color: [f32; 3],
    pub shadow_strength: f32,
    pub day_factor: f32,
    pub wind_strength: f32,
    pub pt0: PointLight,
    pub pt1: PointLight,
    /// `(player_x, player_y + 1.05, player_z, cutaway_radius)` for translucent roof/canopy fade.
    pub occluder_focus: [f32; 4],
}

impl LightingState {
    /// Warm crisp sunlit tropical afternoon (sun from upper-right, casting crisp lower-left shadows).
    pub fn tropical_day() -> Self {
        Self {
            sun_dir: Vec3::new(0.72, 0.58, -0.38).normalize(),
            sun_color: [1.54, 1.36, 1.04],
            sky_color: [0.38, 0.52, 0.62],
            ground_color: [0.32, 0.25, 0.17],
            fog_color: [0.46, 0.68, 0.68],
            shadow_strength: 0.78,
            day_factor: 1.0,
            wind_strength: 1.0,
            pt0: PointLight::default(),
            pt1: PointLight::default(),
            occluder_focus: [0.0; 4],
        }
    }

    pub fn golden_dusk() -> Self {
        Self {
            sun_dir: Vec3::new(0.84, 0.36, -0.40).normalize(),
            sun_color: [1.48, 0.84, 0.46],
            sky_color: [0.32, 0.30, 0.44],
            ground_color: [0.24, 0.16, 0.12],
            fog_color: [0.48, 0.38, 0.36],
            shadow_strength: 0.72,
            day_factor: 0.55,
            wind_strength: 0.85,
            pt0: PointLight::default(),
            pt1: PointLight::default(),
            occluder_focus: [0.0; 4],
        }
    }

    pub fn campfire_night() -> Self {
        Self {
            sun_dir: Vec3::new(-0.45, 0.72, -0.52).normalize(),
            sun_color: [0.24, 0.32, 0.48],
            sky_color: [0.10, 0.15, 0.26],
            ground_color: [0.06, 0.08, 0.13],
            fog_color: [0.04, 0.09, 0.16],
            shadow_strength: 0.42,
            day_factor: 0.12,
            wind_strength: 0.65,
            pt0: PointLight::default(),
            pt1: PointLight::default(),
            occluder_focus: [0.0; 4],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GpuMesh {
    pub vbo: BufferId,
    pub ibo: BufferId,
    pub index_count: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct DrawItem {
    pub mesh: GpuMesh,
    pub model: Mat4,
    pub material: MaterialKind,
    /// Optional custom PBR albedo texture (used by loaded glTF models).
    pub albedo_tex: Option<TextureId>,
    /// Optional custom packed Tangent-Space Normal (RGB) + Roughness (A) texture.
    pub normal_tex: Option<TextureId>,
    pub tint: [f32; 4],
    pub roughness: f32,
    pub metallic: f32,
    pub normal_strength: f32,
    pub uv_scale: f32,
    pub foliage_sss: f32,
    pub wind_scale: f32,
    pub alpha_cutoff: f32,
    pub double_sided: bool,
    pub cast_shadow: bool,
    pub ground_y: f32,
    pub emissive: [f32; 3],
    pub emissive_strength: f32,
    /// `0.0` = never cutaway, `1.0` = tree/foliage canopy cutaway, `2.0` = building/roof cutaway.
    pub occluder_fade: f32,
}

impl DrawItem {
    pub fn opaque(mesh: GpuMesh, model: Mat4, material: MaterialKind, ground_y: f32) -> Self {
        Self {
            mesh,
            model,
            material,
            albedo_tex: None,
            normal_tex: None,
            tint: [1.0, 1.0, 1.0, 1.0],
            roughness: 0.85,
            metallic: 0.0,
            normal_strength: 0.85,
            uv_scale: 1.0,
            foliage_sss: 0.0,
            wind_scale: 0.0,
            alpha_cutoff: 0.0,
            double_sided: false,
            cast_shadow: true,
            ground_y,
            emissive: [0.0; 3],
            emissive_strength: 0.0,
            occluder_fade: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub pos: Vec3,
    pub size: f32,
    pub color: [f32; 4],
    pub additive: bool,
}

pub struct GizboxRenderer {
    handheld_lite: bool,
    shadows_enabled: bool,
    render_scale: f32,

    sh_shadow_opaque: ShaderId,
    sh_shadow_alpha: ShaderId,
    sh_terrain: ShaderId,
    sh_world_opaque: ShaderId,
    sh_world_cutout: ShaderId,
    sh_water: ShaderId,
    sh_particle: ShaderId,
    sh_ui: ShaderId,
    sh_blit: ShaderId,

    pipe_shadow_opaque: PipelineId,
    pipe_shadow_alpha: PipelineId,
    pipe_terrain: PipelineId,
    pipe_world_opaque: PipelineId,
    pipe_world_cutout_cull: PipelineId,
    pipe_world_foliage: PipelineId,
    pipe_world_blend: PipelineId,
    pipe_water: PipelineId,
    pipe_particle_alpha: PipelineId,
    pipe_particle_add: PipelineId,
    pipe_ui: PipelineId,
    pipe_blit: PipelineId,

    shadow_rt: RenderTargetId,
    shadow_res: u32,
    scene_rt: Option<(RenderTargetId, u32, u32)>,
    tex_sand: TextureId,
    tex_grass: TextureId,
    tex_rock: TextureId,
    tex_rock_nor: TextureId,
    tex_water_noise: TextureId,
    tex_wood: TextureId,
    tex_wood_nor: TextureId,
    tex_planks: TextureId,
    tex_planks_nor: TextureId,
    tex_canvas: TextureId,
    tex_thatch: TextureId,
    tex_thatch_nor: TextureId,
    tex_palm_frond: TextureId,
    tex_bush_leaf: TextureId,
    tex_white: TextureId,
    tex_flat_nor: TextureId,
    tex_soft_shadow: TextureId,

    terrain_mesh: Option<GpuMesh>,
    water_mesh: Option<GpuMesh>,
    water_level: f32,

    part_vbo: BufferId,
    part_ibo: BufferId,
    pub hud: HudCanvas,
    pub last_draw_calls: u32,
    pub last_triangles: u32,
}

impl GizboxRenderer {
    pub fn new(gpu: &mut GfxDevice) -> Result<Self, String> {
        Self::new_with_quality(gpu, QualityProfile::detect())
    }

    pub fn new_with_quality(gpu: &mut GfxDevice, quality: QualityProfile) -> Result<Self, String> {
        let handheld_lite = quality == QualityProfile::Handheld;
        let shadows_enabled = quality.shadows_enabled();
        let render_scale = quality.render_scale();
        let shadow_res = quality.shadow_res();

        let sh_shadow_opaque = gpu.create_shader(&shaders_gen::SHADOW_OPAQUE)?;
        let sh_shadow_alpha = gpu.create_shader(&shaders_gen::SHADOW_ALPHA)?;
        let sh_terrain = gpu.create_shader(if handheld_lite {
            &shaders_gen::TERRAIN_LITE
        } else {
            &shaders_gen::TERRAIN
        })?;
        let sh_world_opaque = gpu.create_shader(if handheld_lite {
            &shaders_gen::WORLD_LITE_OPAQUE
        } else {
            &shaders_gen::WORLD
        })?;
        let sh_world_cutout = if handheld_lite {
            gpu.create_shader(&shaders_gen::WORLD_LITE_CUTOUT)?
        } else {
            sh_world_opaque
        };
        let sh_water = gpu.create_shader(if handheld_lite {
            &shaders_gen::WATER_LITE
        } else {
            &shaders_gen::WATER
        })?;
        let sh_particle = gpu.create_shader(&shaders_gen::PARTICLE)?;
        let sh_ui = gpu.create_shader(&shaders_gen::UI)?;
        let sh_blit = gpu.create_shader(&shaders_gen::BLIT)?;

        let world_layout = [VertexBufferLayout {
            stride: std::mem::size_of::<WorldVertex>() as u32,
            step: VertexStep::PerVertex,
            attrs: &[
                VertexAttr { location: 0, offset: 0, format: VertexFormat::Float3 },
                VertexAttr { location: 1, offset: 12, format: VertexFormat::Float3 },
                VertexAttr { location: 2, offset: 24, format: VertexFormat::Float2 },
                VertexAttr { location: 3, offset: 32, format: VertexFormat::Float4 },
            ],
        }];
        let terrain_layout = [VertexBufferLayout {
            stride: std::mem::size_of::<TerrainVertex>() as u32,
            step: VertexStep::PerVertex,
            attrs: &[
                VertexAttr { location: 0, offset: 0, format: VertexFormat::Float3 },
                VertexAttr { location: 1, offset: 12, format: VertexFormat::Float3 },
                VertexAttr { location: 2, offset: 24, format: VertexFormat::Float2 },
                VertexAttr { location: 3, offset: 32, format: VertexFormat::Float4 },
            ],
        }];
        let water_layout = [VertexBufferLayout {
            stride: std::mem::size_of::<WaterVertex>() as u32,
            step: VertexStep::PerVertex,
            attrs: &[
                VertexAttr { location: 0, offset: 0, format: VertexFormat::Float3 },
                VertexAttr { location: 1, offset: 12, format: VertexFormat::Float4 },
            ],
        }];
        let particle_layout = [VertexBufferLayout {
            stride: std::mem::size_of::<ParticleVertex>() as u32,
            step: VertexStep::PerVertex,
            attrs: &[
                VertexAttr { location: 0, offset: 0, format: VertexFormat::Float3 },
                VertexAttr { location: 1, offset: 12, format: VertexFormat::Float2 },
                VertexAttr { location: 2, offset: 20, format: VertexFormat::Float4 },
            ],
        }];
        let ui_layout = [VertexBufferLayout {
            stride: std::mem::size_of::<gizbox_core::UiVertex>() as u32,
            step: VertexStep::PerVertex,
            attrs: &[
                VertexAttr { location: 0, offset: 0, format: VertexFormat::Float2 },
                VertexAttr { location: 1, offset: 8, format: VertexFormat::Float2 },
                VertexAttr { location: 2, offset: 16, format: VertexFormat::Float4 },
            ],
        }];

        let pipe_shadow_opaque = gpu.create_pipeline(&PipelineDesc {
            shader: sh_shadow_opaque,
            vertex_buffers: &world_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::Back,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_WRITE,
            polygon_offset: Some(PolygonOffset { factor: 0.75, units: 1.0 }),
            has_depth_attachment: true,
            label: "shadow_opaque",
            ..Default::default()
        })?;
        let pipe_shadow_alpha = gpu.create_pipeline(&PipelineDesc {
            shader: sh_shadow_alpha,
            vertex_buffers: &world_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_WRITE,
            polygon_offset: Some(PolygonOffset { factor: 0.75, units: 1.0 }),
            has_depth_attachment: true,
            label: "shadow_alpha",
            ..Default::default()
        })?;
        let pipe_terrain = gpu.create_pipeline(&PipelineDesc {
            shader: sh_terrain,
            vertex_buffers: &terrain_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::Back,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_WRITE,
            has_depth_attachment: true,
            label: "terrain",
            ..Default::default()
        })?;
        let pipe_world_opaque = gpu.create_pipeline(&PipelineDesc {
            shader: sh_world_opaque,
            vertex_buffers: &world_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::Back,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_WRITE,
            has_depth_attachment: true,
            label: "world_opaque",
            ..Default::default()
        })?;
        let pipe_world_cutout_cull = gpu.create_pipeline(&PipelineDesc {
            shader: sh_world_cutout,
            vertex_buffers: &world_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::Back,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_WRITE,
            has_depth_attachment: true,
            label: "world_cutout_cull",
            ..Default::default()
        })?;
        let pipe_world_foliage = gpu.create_pipeline(&PipelineDesc {
            shader: sh_world_cutout,
            vertex_buffers: &world_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_WRITE,
            has_depth_attachment: true,
            label: "world_foliage",
            ..Default::default()
        })?;
        let pipe_world_blend = gpu.create_pipeline(&PipelineDesc {
            shader: sh_world_opaque,
            vertex_buffers: &world_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_READ,
            blend: Some(BlendState::ALPHA),
            has_depth_attachment: true,
            label: "world_blend",
            ..Default::default()
        })?;
        let pipe_water = gpu.create_pipeline(&PipelineDesc {
            shader: sh_water,
            vertex_buffers: &water_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            front_face: FrontFace::Ccw,
            depth: DepthState::LESS_READ,
            blend: Some(BlendState::ALPHA),
            has_depth_attachment: true,
            label: "water",
            ..Default::default()
        })?;
        let pipe_particle_alpha = gpu.create_pipeline(&PipelineDesc {
            shader: sh_particle,
            vertex_buffers: &particle_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            depth: DepthState::LESS_READ,
            blend: Some(BlendState::ALPHA),
            has_depth_attachment: true,
            label: "particle_alpha",
            ..Default::default()
        })?;
        let pipe_particle_add = gpu.create_pipeline(&PipelineDesc {
            shader: sh_particle,
            vertex_buffers: &particle_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            depth: DepthState::LESS_READ,
            blend: Some(BlendState::ADDITIVE),
            has_depth_attachment: true,
            label: "particle_add",
            ..Default::default()
        })?;
        let pipe_ui = gpu.create_pipeline(&PipelineDesc {
            shader: sh_ui,
            vertex_buffers: &ui_layout,
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            depth: DepthState::DISABLED,
            blend: Some(BlendState::ALPHA),
            has_depth_attachment: true,
            label: "hud_ui",
            ..Default::default()
        })?;
        let pipe_blit = gpu.create_pipeline(&PipelineDesc {
            shader: sh_blit,
            vertex_buffers: &[],
            primitive: Primitive::Triangles,
            cull: CullMode::None,
            depth: DepthState::DISABLED,
            blend: None,
            has_depth_attachment: true,
            label: "scene_blit",
            ..Default::default()
        })?;

        let shadow_rt = gpu.create_render_target(&RenderTargetDesc {
            width: shadow_res,
            height: shadow_res,
            with_depth: true,
            sampler: SamplerDesc::nearest_clamp(),
            label: "gizbox_shadow_rt",
        })?;

        let water_noise_dim = if quality == QualityProfile::Handheld { 384 } else { 512 };
        let frond_dim = if quality == QualityProfile::Handheld { 384 } else { 512 };
        let tex_sand = Self::upload_rgba(gpu, 256, 256, &textures::gen_sand_rgba(256), true, "sand")?;
        let tex_grass = Self::upload_rgba(gpu, 256, 256, &textures::gen_grass_rgba(256), true, "grass")?;
        let tex_rock = Self::upload_rgba(gpu, 256, 256, &textures::gen_rock_rgba(256), true, "rock")?;
        let tex_water_noise = Self::upload_rgba(gpu, water_noise_dim, water_noise_dim, &textures::gen_water_noise_rgba(water_noise_dim), true, "water_noise")?;
        let tex_wood = Self::upload_rgba(gpu, 256, 256, &textures::gen_wood_rgba(256), true, "wood")?;
        let tex_planks = Self::upload_rgba(gpu, 256, 256, &textures::gen_wood_rgba(256), true, "planks")?;
        let tex_canvas = Self::upload_rgba(gpu, 256, 256, &textures::gen_canvas_rgba(256), true, "canvas")?;
        let tex_thatch = Self::upload_rgba(gpu, 256, 256, &textures::gen_thatch_rgba(256), true, "thatch")?;
        let tex_palm_frond = Self::upload_rgba(gpu, frond_dim, frond_dim, &textures::gen_palm_frond_rgba(frond_dim), false, "palm_frond")?;
        let tex_bush_leaf = Self::upload_rgba(gpu, 256, 256, &textures::gen_bush_leaf_rgba(256), false, "bush_leaf")?;
        let tex_white = Self::upload_rgba(gpu, 4, 4, &textures::gen_white_rgba(), false, "white")?;

        let flat_nor: Vec<u8> = [128u8, 128, 255, 220].repeat(16);
        let tex_flat_nor = Self::upload_rgba(gpu, 4, 4, &flat_nor, false, "flat_nor")?;
        let tex_soft_shadow = Self::upload_rgba(gpu, 128, 128, &textures::gen_soft_shadow_rgba(128), false, "soft_shadow")?;

        let part_vbo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Vertex,
            usage: BufferUsage::Stream,
            size: 64 * 1024,
            data: None,
            label: "gizbox_part_vbo",
        })?;
        let part_ibo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Index,
            usage: BufferUsage::Stream,
            size: 32 * 1024,
            data: None,
            label: "gizbox_part_ibo",
        })?;

        let hud = HudCanvas::new(gpu)?;

        Ok(Self {
            handheld_lite,
            shadows_enabled,
            render_scale,
            sh_shadow_opaque,
            sh_shadow_alpha,
            sh_terrain,
            sh_world_opaque,
            sh_world_cutout,
            sh_water,
            sh_particle,
            sh_ui,
            sh_blit,
            pipe_shadow_opaque,
            pipe_shadow_alpha,
            pipe_terrain,
            pipe_world_opaque,
            pipe_world_cutout_cull,
            pipe_world_foliage,
            pipe_world_blend,
            pipe_water,
            pipe_particle_alpha,
            pipe_particle_add,
            pipe_ui,
            pipe_blit,
            shadow_rt,
            shadow_res,
            scene_rt: None,
            tex_sand,
            tex_grass,
            tex_rock,
            tex_rock_nor: tex_flat_nor,
            tex_water_noise,
            tex_wood,
            tex_wood_nor: tex_flat_nor,
            tex_planks,
            tex_planks_nor: tex_flat_nor,
            tex_canvas,
            tex_thatch,
            tex_thatch_nor: tex_flat_nor,
            tex_palm_frond,
            tex_bush_leaf,
            tex_white,
            tex_flat_nor,
            tex_soft_shadow,
            terrain_mesh: None,
            water_mesh: None,
            water_level: 0.0,
            part_vbo,
            part_ibo,
            hud,
            last_draw_calls: 0,
            last_triangles: 0,
        })
    }

    pub fn flat_normal_texture(&self) -> TextureId {
        self.tex_flat_nor
    }

    pub fn white_texture(&self) -> TextureId {
        self.tex_white
    }

    pub fn soft_shadow_texture(&self) -> TextureId {
        self.tex_soft_shadow
    }

    /// Decodes a PNG/JPEG image from `.gbx` bytes and uploads it as a clamped UI/icon texture.
    pub fn load_ui_texture_bytes(
        gpu: &mut GfxDevice,
        bytes: &[u8],
        max_dim: u32,
        label: &str,
    ) -> Result<TextureId, String> {
        let mut img = image::load_from_memory(bytes)
            .map_err(|e| format!("decode ui image {label}: {e}"))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        if w > max_dim || h > max_dim {
            let scale = (max_dim as f32 / w.max(h) as f32).min(1.0);
            let nw = ((w as f32 * scale).round() as u32).max(1);
            let nh = ((h as f32 * scale).round() as u32).max(1);
            img = image::imageops::resize(&img, nw, nh, FilterType::Triangle);
        }
        let (fw, fh) = img.dimensions();
        Self::upload_rgba(gpu, fw, fh, img.as_raw(), false, label)
    }

    pub fn upload_rgba(
        gpu: &mut GfxDevice,
        w: u32,
        h: u32,
        data: &[u8],
        repeat: bool,
        label: &str,
    ) -> Result<TextureId, String> {
        let sampler = if repeat {
            if QualityProfile::detect() == QualityProfile::Handheld {
                // GL_LINEAR_MIPMAP_NEAREST (4-tap bilinear instead of 8-tap trilinear = 2x faster on Mali-G31!)
                SamplerDesc {
                    min_filter: Filter::Linear,
                    mag_filter: Filter::Linear,
                    mip_filter: Some(Filter::Nearest),
                    wrap_u: Wrap::Repeat,
                    wrap_v: Wrap::Repeat,
                }
            } else {
                SamplerDesc::linear_repeat_mips()
            }
        } else {
            SamplerDesc::linear_clamp()
        };
        gpu.create_texture(&TextureDesc {
            width: w,
            height: h,
            format: TextureFormat::Rgba8,
            sampler,
            mips: &[TextureMip { width: w, height: h, data }],
            generate_mipmaps: repeat,
            label,
        })
    }

    /// Load a real scanned PBR texture set (Diffuse + optional Normal + optional Roughness) from disk,
    /// resizing cleanly to `max_dim` for crisp 60 FPS rendering on both macOS and Gizlet.
    pub fn load_pbr_from_files(
        &mut self,
        gpu: &mut GfxDevice,
        kind: MaterialKind,
        diff_path: &Path,
        nor_path: Option<&Path>,
        rough_path: Option<&Path>,
        max_dim: u32,
    ) -> Result<(), String> {
        let mut diff_img = image::open(diff_path)
            .map_err(|e| format!("open {}: {e}", diff_path.display()))?
            .to_rgba8();
        if diff_img.width() > max_dim || diff_img.height() > max_dim {
            diff_img = image::imageops::resize(&diff_img, max_dim, max_dim, FilterType::Triangle);
        }
        let (w, h) = diff_img.dimensions();

        // Pack luminance micro-height into terrain diffuse alpha for crisp height-weighted splatting!
        if matches!(kind, MaterialKind::Sand | MaterialKind::Grass | MaterialKind::Rock) {
            for px in diff_img.pixels_mut() {
                let lum = (px[0] as f32 * 0.299 + px[1] as f32 * 0.587 + px[2] as f32 * 0.114).clamp(0.0, 255.0) as u8;
                px[3] = lum;
            }
        }

        let diff_tex = Self::upload_rgba(gpu, w, h, diff_img.as_raw(), true, "pbr_diff")?;

        let nor_tex = if let Some(np) = nor_path.filter(|p| p.exists()) {
            let mut nimg = image::open(np)
                .map_err(|e| format!("open {}: {e}", np.display()))?
                .to_rgba8();
            if nimg.width() != w || nimg.height() != h {
                nimg = image::imageops::resize(&nimg, w, h, FilterType::Triangle);
            }
            if let Some(rp) = rough_path.filter(|p| p.exists()) {
                let mut rimg = image::open(rp)
                    .map_err(|e| format!("open {}: {e}", rp.display()))?
                    .to_luma8();
                if rimg.width() != w || rimg.height() != h {
                    rimg = image::imageops::resize(&rimg, w, h, FilterType::Triangle);
                }
                for (npx, rpx) in nimg.pixels_mut().zip(rimg.pixels()) {
                    npx[3] = rpx[0];
                }
            } else {
                for npx in nimg.pixels_mut() {
                    npx[3] = 210;
                }
            }
            Some(Self::upload_rgba(gpu, w, h, nimg.as_raw(), true, "pbr_nor")?)
        } else {
            None
        };

        let replace = |gpu: &mut GfxDevice, slot: &mut TextureId, new_t: TextureId, keep: TextureId| {
            if *slot != keep {
                gpu.destroy_texture(*slot);
            }
            *slot = new_t;
        };
        let flat = self.tex_flat_nor;
        match kind {
            MaterialKind::Sand => replace(gpu, &mut self.tex_sand, diff_tex, flat),
            MaterialKind::Grass => replace(gpu, &mut self.tex_grass, diff_tex, flat),
            MaterialKind::Rock => {
                replace(gpu, &mut self.tex_rock, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_rock_nor, nt, flat);
                }
            }
            MaterialKind::Wood => {
                replace(gpu, &mut self.tex_wood, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_wood_nor, nt, flat);
                }
            }
            MaterialKind::Planks => {
                replace(gpu, &mut self.tex_planks, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_planks_nor, nt, flat);
                }
            }
            MaterialKind::Thatch => {
                replace(gpu, &mut self.tex_thatch, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_thatch_nor, nt, flat);
                }
            }
            MaterialKind::Canvas => replace(gpu, &mut self.tex_canvas, diff_tex, flat),
            _ => gpu.destroy_texture(diff_tex),
        }
        Ok(())
    }

    pub fn load_pbr_from_bytes(
        &mut self,
        gpu: &mut GfxDevice,
        kind: MaterialKind,
        diff_bytes: &[u8],
        nor_bytes: Option<&[u8]>,
        rough_bytes: Option<&[u8]>,
        max_dim: u32,
    ) -> Result<(), String> {
        let mut diff_img = image::load_from_memory(diff_bytes)
            .map_err(|e| format!("decode diffuse texture: {e}"))?
            .to_rgba8();
        if diff_img.width() > max_dim || diff_img.height() > max_dim {
            diff_img = image::imageops::resize(&diff_img, max_dim, max_dim, FilterType::Triangle);
        }
        let (w, h) = diff_img.dimensions();

        if matches!(kind, MaterialKind::Sand | MaterialKind::Grass | MaterialKind::Rock) {
            for px in diff_img.pixels_mut() {
                let lum = (px[0] as f32 * 0.299 + px[1] as f32 * 0.587 + px[2] as f32 * 0.114)
                    .clamp(0.0, 255.0) as u8;
                px[3] = lum;
            }
        }
        let diff_tex = Self::upload_rgba(gpu, w, h, diff_img.as_raw(), true, "pbr_diff")?;

        let nor_tex = if !self.handheld_lite {
            if let Some(nb) = nor_bytes {
                let mut nimg = image::load_from_memory(nb)
                    .map_err(|e| format!("decode normal texture: {e}"))?
                    .to_rgba8();
                if nimg.width() != w || nimg.height() != h {
                    nimg = image::imageops::resize(&nimg, w, h, FilterType::Triangle);
                }
                if let Some(rb) = rough_bytes {
                    let mut rimg = image::load_from_memory(rb)
                        .map_err(|e| format!("decode roughness texture: {e}"))?
                        .to_luma8();
                    if rimg.width() != w || rimg.height() != h {
                        rimg = image::imageops::resize(&rimg, w, h, FilterType::Triangle);
                    }
                    for (npx, rpx) in nimg.pixels_mut().zip(rimg.pixels()) {
                        npx[3] = rpx[0];
                    }
                } else {
                    for npx in nimg.pixels_mut() {
                        npx[3] = 210;
                    }
                }
                Some(Self::upload_rgba(gpu, w, h, nimg.as_raw(), true, "pbr_nor")?)
            } else {
                None
            }
        } else {
            None
        };

        let replace = |gpu: &mut GfxDevice, slot: &mut TextureId, new_t: TextureId, keep: TextureId| {
            if *slot != keep {
                gpu.destroy_texture(*slot);
            }
            *slot = new_t;
        };
        let flat = self.tex_flat_nor;
        match kind {
            MaterialKind::Sand => replace(gpu, &mut self.tex_sand, diff_tex, flat),
            MaterialKind::Grass => replace(gpu, &mut self.tex_grass, diff_tex, flat),
            MaterialKind::Rock => {
                replace(gpu, &mut self.tex_rock, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_rock_nor, nt, flat);
                }
            }
            MaterialKind::Wood => {
                replace(gpu, &mut self.tex_wood, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_wood_nor, nt, flat);
                }
            }
            MaterialKind::Planks => {
                replace(gpu, &mut self.tex_planks, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_planks_nor, nt, flat);
                }
            }
            MaterialKind::Thatch => {
                replace(gpu, &mut self.tex_thatch, diff_tex, flat);
                if let Some(nt) = nor_tex {
                    replace(gpu, &mut self.tex_thatch_nor, nt, flat);
                }
            }
            MaterialKind::Canvas => replace(gpu, &mut self.tex_canvas, diff_tex, flat),
            _ => gpu.destroy_texture(diff_tex),
        }
        Ok(())
    }

    pub fn upload_mesh(&self, gpu: &mut GfxDevice, data: &MeshData, label: &str) -> Result<GpuMesh, String> {
        let pods: Vec<WorldVtxPod> = data.vertices.iter().copied().map(WorldVtxPod).collect();
        let vbo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Vertex,
            usage: BufferUsage::Immutable,
            size: 0,
            data: Some(slice_as_bytes(&pods)),
            label,
        })?;
        let ibo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Index,
            usage: BufferUsage::Immutable,
            size: 0,
            data: Some(slice_as_bytes(&data.indices)),
            label,
        })?;
        Ok(GpuMesh {
            vbo,
            ibo,
            index_count: data.indices.len() as u32,
        })
    }

    /// Creates a dynamic-vertex GPU mesh whose vertices can be updated per-frame (e.g. skeletal skinning).
    pub fn upload_dynamic_mesh(&self, gpu: &mut GfxDevice, data: &MeshData, label: &str) -> Result<GpuMesh, String> {
        let pods: Vec<WorldVtxPod> = data.vertices.iter().copied().map(WorldVtxPod).collect();
        let byte_len = std::mem::size_of_val(pods.as_slice()).max(std::mem::size_of::<WorldVtxPod>());
        let vbo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Vertex,
            usage: BufferUsage::Dynamic,
            size: byte_len,
            data: None,
            label,
        })?;
        if !pods.is_empty() {
            gpu.update_buffer(vbo, slice_as_bytes(&pods));
        }
        let ibo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Index,
            usage: BufferUsage::Immutable,
            size: 0,
            data: Some(slice_as_bytes(&data.indices)),
            label,
        })?;
        Ok(GpuMesh {
            vbo,
            ibo,
            index_count: data.indices.len() as u32,
        })
    }

    /// Streams updated vertices into a dynamic `GpuMesh` (used for animated skinned characters).
    pub fn update_mesh_vertices(&self, gpu: &mut GfxDevice, mesh: GpuMesh, vertices: &[WorldVertex]) {
        if vertices.is_empty() {
            return;
        }
        let pods: Vec<WorldVtxPod> = vertices.iter().copied().map(WorldVtxPod).collect();
        gpu.update_buffer(mesh.vbo, slice_as_bytes(&pods));
    }

    /// Creates a pre-allocated streaming GPU mesh whose vertices AND indices can be updated per-frame
    /// (used for P1 dynamic batching of tactics tiles, ground rings, beams, and projectiles!).
    pub fn create_stream_mesh(
        &self,
        gpu: &mut GfxDevice,
        max_verts: usize,
        max_indices: usize,
        label: &str,
    ) -> Result<GpuMesh, String> {
        let vbo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Vertex,
            usage: BufferUsage::Stream,
            size: max_verts.max(16) * std::mem::size_of::<WorldVtxPod>(),
            data: None,
            label,
        })?;
        let ibo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Index,
            usage: BufferUsage::Stream,
            size: max_indices.max(24) * std::mem::size_of::<u32>(),
            data: None,
            label,
        })?;
        Ok(GpuMesh {
            vbo,
            ibo,
            index_count: 0,
        })
    }

    /// Uploads a dynamically batched frame's vertices and indices into a streaming `GpuMesh`.
    pub fn update_stream_mesh(
        &self,
        gpu: &mut GfxDevice,
        mesh: &mut GpuMesh,
        vertices: &[WorldVertex],
        indices: &[u32],
    ) {
        if vertices.is_empty() || indices.is_empty() {
            mesh.index_count = 0;
            return;
        }
        let pods: Vec<WorldVtxPod> = vertices.iter().copied().map(WorldVtxPod).collect();
        gpu.update_buffer(mesh.vbo, slice_as_bytes(&pods));
        gpu.update_buffer(mesh.ibo, slice_as_bytes(indices));
        mesh.index_count = indices.len() as u32;
    }

    /// Releases a GPU mesh's vertex and index buffers cleanly (used during dirty-chunk rebuilds).
    pub fn destroy_mesh(&self, gpu: &mut GfxDevice, mesh: GpuMesh) {
        gpu.destroy_buffer(mesh.vbo);
        gpu.destroy_buffer(mesh.ibo);
    }

    pub fn set_terrain(
        &mut self,
        gpu: &mut GfxDevice,
        terrain_verts: &[TerrainVertex],
        terrain_idx: &[u32],
        water_verts: &[WaterVertex],
        water_idx: &[u32],
        water_level: f32,
    ) -> Result<(), String> {
        if let Some(old) = self.terrain_mesh.take() {
            gpu.destroy_buffer(old.vbo);
            gpu.destroy_buffer(old.ibo);
        }
        if let Some(old) = self.water_mesh.take() {
            gpu.destroy_buffer(old.vbo);
            gpu.destroy_buffer(old.ibo);
        }
        let tv: Vec<TerrainVtxPod> = terrain_verts.iter().copied().map(TerrainVtxPod).collect();
        let tvbo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Vertex,
            usage: BufferUsage::Immutable,
            size: 0,
            data: Some(slice_as_bytes(&tv)),
            label: "terrain_vbo",
        })?;
        let tibo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Index,
            usage: BufferUsage::Immutable,
            size: 0,
            data: Some(slice_as_bytes(terrain_idx)),
            label: "terrain_ibo",
        })?;
        self.terrain_mesh = Some(GpuMesh {
            vbo: tvbo,
            ibo: tibo,
            index_count: terrain_idx.len() as u32,
        });

        let wv: Vec<WaterVtxPod> = water_verts.iter().copied().map(WaterVtxPod).collect();
        let wvbo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Vertex,
            usage: BufferUsage::Immutable,
            size: 0,
            data: Some(slice_as_bytes(&wv)),
            label: "water_vbo",
        })?;
        let wibo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Index,
            usage: BufferUsage::Immutable,
            size: 0,
            data: Some(slice_as_bytes(water_idx)),
            label: "water_ibo",
        })?;
        self.water_mesh = Some(GpuMesh {
            vbo: wvbo,
            ibo: wibo,
            index_count: water_idx.len() as u32,
        });
        self.water_level = water_level;
        Ok(())
    }

    fn resolve_textures(&self, d: &DrawItem) -> (TextureId, TextureId) {
        let (def_a, def_n) = match d.material {
            MaterialKind::Wood => (self.tex_wood, self.tex_wood_nor),
            MaterialKind::Planks => (self.tex_planks, self.tex_planks_nor),
            MaterialKind::Rock => (self.tex_rock, self.tex_rock_nor),
            MaterialKind::Canvas => (self.tex_canvas, self.tex_flat_nor),
            MaterialKind::Thatch => (self.tex_thatch, self.tex_thatch_nor),
            MaterialKind::PalmFrond => (self.tex_palm_frond, self.tex_flat_nor),
            MaterialKind::BushLeaf => (self.tex_bush_leaf, self.tex_flat_nor),
            MaterialKind::Sand => (self.tex_sand, self.tex_flat_nor),
            MaterialKind::Grass => (self.tex_grass, self.tex_flat_nor),
            MaterialKind::Solid => (self.tex_white, self.tex_flat_nor),
        };
        (d.albedo_tex.unwrap_or(def_a), d.normal_tex.unwrap_or(def_n))
    }

    pub fn render_frame(
        &mut self,
        gpu: &mut GfxDevice,
        target: Option<RenderTargetId>,
        viewport_w: u32,
        viewport_h: u32,
        time: f32,
        camera: &IsoCamera,
        lighting: &LightingState,
        draws: &[DrawItem],
        particles: &[Particle],
    ) {
        let aspect = viewport_w as f32 / viewport_h.max(1) as f32;
        let eye = camera.eye();
        let view_proj = camera.view_proj(aspect);

        let shadow_center = Vec3::new(camera.target.x, 0.5, camera.target.z);
        let sun_dir = lighting.sun_dir.normalize();
        let light_eye = shadow_center + sun_dir * 45.0;
        let light_view = Mat4::look_at_rh(light_eye, shadow_center, Vec3::Y);
        let light_proj = if self.handheld_lite {
            // Tighter handheld shadow frustum gives ~1.7x sharper shadow texel density at 512x512!
            Mat4::ortho_rh_zo(-18.5, 18.5, -17.5, 17.5, 14.0, 78.0)
        } else {
            Mat4::ortho_rh_zo(-24.0, 24.0, -22.0, 22.0, 14.0, 78.0)
        };
        let light_vp = light_proj.mul(light_view);

        let mut draw_calls = 0u32;
        let mut triangles = 0u32;

        // Pass 1: Directional Shadow Map (`2048x2048` desktop / `384x384` hero-only handheld)
        if self.shadows_enabled {
            let mut pass = gpu.begin_pass(Some(self.shadow_rt), PassAction::clear([1.0, 1.0, 1.0, 1.0]));
            pass.set_viewport(0, 0, self.shadow_res as i32, self.shadow_res as i32);
            let s_frame = ShadowFrameUbo {
                light_vp,
                env: [time, lighting.wind_strength, 0.0, 0.0],
            };
            let mut cur_pipe: Option<PipelineId> = None;
            for d in draws {
                if !d.cast_shadow {
                    continue;
                }
                let pipe = if d.alpha_cutoff > 0.01 { self.pipe_shadow_alpha } else { self.pipe_shadow_opaque };
                if cur_pipe != Some(pipe) {
                    pass.set_pipeline(pipe);
                    pass.set_uniform(0, &s_frame);
                    cur_pipe = Some(pipe);
                }
                pass.set_uniform(
                    1,
                    &ShadowDrawUbo {
                        model: d.model,
                        params: [d.alpha_cutoff, d.wind_scale, 0.0, 0.0],
                    },
                );
                let (albedo_tex, _) = self.resolve_textures(d);
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[d.mesh.vbo],
                    index_buffer: Some((d.mesh.ibo, IndexType::U32, 0)),
                    textures: &[albedo_tex],
                    ..Default::default()
                });
                pass.draw_indexed(0, d.mesh.index_count, 1);
                draw_calls += 1;
                triangles += d.mesh.index_count / 3;
            }
        }

        let (p_alpha_cnt, p_add_offset, p_add_cnt) = self.upload_particles(gpu, camera, particles);
        self.hud.upload(gpu);

        // Optional scaled offscreen 3D RenderTarget (`448x336` -> `640x480` on Mali-G31 MC1)
        let use_scaled_rt = self.render_scale < 0.99;
        let (scene_target, scene_w, scene_h) = if use_scaled_rt {
            let sw = (((viewport_w as f32 * self.render_scale).round() as u32) & !3).max(160);
            let sh = (((viewport_h as f32 * self.render_scale).round() as u32) & !3).max(120);
            let need_new = match self.scene_rt {
                Some((_, cw, ch)) => cw != sw || ch != sh,
                None => true,
            };
            if need_new {
                if let Some((old_rt, _, _)) = self.scene_rt.take() {
                    gpu.destroy_render_target(old_rt);
                }
                if let Ok(rt) = gpu.create_render_target(&RenderTargetDesc {
                    width: sw,
                    height: sh,
                    with_depth: true,
                    sampler: SamplerDesc::linear_clamp(),
                    label: "gizbox_scene_rt",
                }) {
                    self.scene_rt = Some((rt, sw, sh));
                }
            }
            if let Some((rt, cw, ch)) = self.scene_rt {
                (Some(rt), cw, ch)
            } else {
                (target, viewport_w, viewport_h)
            }
        } else {
            (target, viewport_w, viewport_h)
        };

        let shadow_tex = gpu.render_target_texture(self.shadow_rt);
        let origin_tl = if gpu.caps().origin_top_left { 1.0 } else { 0.0 };
        let eff_shadow_strength = if self.shadows_enabled { lighting.shadow_strength } else { 0.0 };

        let frame_ubo = FrameUbo {
            view_proj,
            light_vp,
            cam_pos: [eye.x, eye.y, eye.z, 1.0],
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, 0.0],
            sun_color: [lighting.sun_color[0], lighting.sun_color[1], lighting.sun_color[2], 1.0],
            sky_color: [lighting.sky_color[0], lighting.sky_color[1], lighting.sky_color[2], 1.0],
            ground_color: [lighting.ground_color[0], lighting.ground_color[1], lighting.ground_color[2], 1.0],
            fog_color: [lighting.fog_color[0], lighting.fog_color[1], lighting.fog_color[2], 1.0],
            env: [time, self.water_level, lighting.wind_strength, lighting.day_factor],
            shadow_params: [
                1.0 / self.shadow_res as f32,
                if self.handheld_lite { 0.0014 } else { 0.00065 },
                eff_shadow_strength,
                origin_tl,
            ],
            pt0_pos_rad: [lighting.pt0.pos.x, lighting.pt0.pos.y, lighting.pt0.pos.z, lighting.pt0.radius],
            pt0_col_int: [lighting.pt0.color[0], lighting.pt0.color[1], lighting.pt0.color[2], lighting.pt0.intensity],
            pt1_pos_rad: [lighting.pt1.pos.x, lighting.pt1.pos.y, lighting.pt1.pos.z, lighting.pt1.radius],
            pt1_col_int: [lighting.pt1.color[0], lighting.pt1.color[1], lighting.pt1.color[2], lighting.pt1.intensity],
            occluder_focus: lighting.occluder_focus,
        };

        let bg = lighting.fog_color;
        {
            let mut pass = gpu.begin_pass(scene_target, PassAction::clear([bg[0] * 0.2, bg[1] * 0.35, bg[2] * 0.42, 1.0]));
            pass.set_viewport(0, 0, scene_w as i32, scene_h as i32);

            if let Some(tm) = self.terrain_mesh {
                pass.set_pipeline(self.pipe_terrain);
                pass.set_uniform(0, &frame_ubo);
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[tm.vbo],
                    index_buffer: Some((tm.ibo, IndexType::U32, 0)),
                    textures: &[self.tex_sand, self.tex_grass, self.tex_rock, shadow_tex],
                    ..Default::default()
                });
                pass.draw_indexed(0, tm.index_count, 1);
                draw_calls += 1;
                triangles += tm.index_count / 3;
            }

            // Opaque 3D meshes (batched static world + dynamic characters/props)
            // On Handheld, non-cutaway opaque meshes use `WORLD_LITE_OPAQUE` (zero discard -> hardware Early-Z!)
            let mut cur_pipe: Option<PipelineId> = None;
            for d in draws {
                if d.alpha_cutoff > 0.01 || d.tint[3] < 0.99 {
                    continue;
                }
                let (albedo_tex, normal_tex) = self.resolve_textures(d);
                let pipe = if d.double_sided {
                    self.pipe_world_foliage
                } else if self.handheld_lite && d.occluder_fade > 0.05 {
                    self.pipe_world_cutout_cull
                } else {
                    self.pipe_world_opaque
                };
                if cur_pipe != Some(pipe) {
                    pass.set_pipeline(pipe);
                    pass.set_uniform(0, &frame_ubo);
                    cur_pipe = Some(pipe);
                }
                pass.set_uniform(
                    1,
                    &DrawUbo {
                        model: d.model,
                        tint: d.tint,
                        params: [0.0, d.wind_scale, d.roughness, d.emissive_strength],
                        emissive_ground: [d.emissive[0], d.emissive[1], d.emissive[2], d.ground_y],
                        pbr: [d.normal_strength, d.uv_scale, d.metallic, d.foliage_sss],
                        extra: [d.occluder_fade, 0.0, 0.0, 0.0],
                    },
                );
                let tex_2 = [albedo_tex, shadow_tex];
                let tex_3 = [albedo_tex, normal_tex, shadow_tex];
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[d.mesh.vbo],
                    index_buffer: Some((d.mesh.ibo, IndexType::U32, 0)),
                    textures: if self.handheld_lite { &tex_2 } else { &tex_3 },
                    ..Default::default()
                });
                pass.draw_indexed(0, d.mesh.index_count, 1);
                draw_calls += 1;
                triangles += d.mesh.index_count / 3;
            }

            // Alpha-cutout 3D foliage (batched island trees, ferns, grass tufts, palms)
            for d in draws {
                if d.alpha_cutoff <= 0.01 {
                    continue;
                }
                let (albedo_tex, normal_tex) = self.resolve_textures(d);
                if cur_pipe != Some(self.pipe_world_foliage) {
                    pass.set_pipeline(self.pipe_world_foliage);
                    pass.set_uniform(0, &frame_ubo);
                    cur_pipe = Some(self.pipe_world_foliage);
                }
                pass.set_uniform(
                    1,
                    &DrawUbo {
                        model: d.model,
                        tint: d.tint,
                        params: [d.alpha_cutoff, d.wind_scale, d.roughness, d.emissive_strength],
                        emissive_ground: [d.emissive[0], d.emissive[1], d.emissive[2], d.ground_y],
                        pbr: [d.normal_strength, d.uv_scale, d.metallic, d.foliage_sss.max(0.8)],
                        extra: [d.occluder_fade, 0.0, 0.0, 0.0],
                    },
                );
                let tex_2 = [albedo_tex, shadow_tex];
                let tex_3 = [albedo_tex, normal_tex, shadow_tex];
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[d.mesh.vbo],
                    index_buffer: Some((d.mesh.ibo, IndexType::U32, 0)),
                    textures: if self.handheld_lite { &tex_2 } else { &tex_3 },
                    ..Default::default()
                });
                pass.draw_indexed(0, d.mesh.index_count, 1);
                draw_calls += 1;
                triangles += d.mesh.index_count / 3;
            }

            // Alpha-blended world details (contact shadows & lantern glass)
            for d in draws {
                if d.alpha_cutoff > 0.01 || d.tint[3] >= 0.99 {
                    continue;
                }
                let (albedo_tex, normal_tex) = self.resolve_textures(d);
                if cur_pipe != Some(self.pipe_world_blend) {
                    pass.set_pipeline(self.pipe_world_blend);
                    pass.set_uniform(0, &frame_ubo);
                    cur_pipe = Some(self.pipe_world_blend);
                }
                pass.set_uniform(
                    1,
                    &DrawUbo {
                        model: d.model,
                        tint: d.tint,
                        params: [0.0, d.wind_scale, d.roughness, d.emissive_strength],
                        emissive_ground: [d.emissive[0], d.emissive[1], d.emissive[2], d.ground_y],
                        pbr: [d.normal_strength, d.uv_scale, d.metallic, d.foliage_sss],
                        extra: [d.occluder_fade, 0.0, 0.0, 0.0],
                    },
                );
                let tex_2 = [albedo_tex, shadow_tex];
                let tex_3 = [albedo_tex, normal_tex, shadow_tex];
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[d.mesh.vbo],
                    index_buffer: Some((d.mesh.ibo, IndexType::U32, 0)),
                    textures: if self.handheld_lite { &tex_2 } else { &tex_3 },
                    ..Default::default()
                });
                pass.draw_indexed(0, d.mesh.index_count, 1);
                draw_calls += 1;
                triangles += d.mesh.index_count / 3;
            }

            // Live Animated Tropical Ocean & Lagoon Water
            if let Some(wm) = self.water_mesh {
                pass.set_pipeline(self.pipe_water);
                pass.set_uniform(0, &frame_ubo);
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[wm.vbo],
                    index_buffer: Some((wm.ibo, IndexType::U32, 0)),
                    textures: &[self.tex_water_noise],
                    ..Default::default()
                });
                pass.draw_indexed(0, wm.index_count, 1);
                draw_calls += 1;
                triangles += wm.index_count / 3;
            }

            // 3D Particles
            let p_ubo = ParticleFrameUbo { view_proj };
            if p_alpha_cnt > 0 {
                pass.set_pipeline(self.pipe_particle_alpha);
                pass.set_uniform(0, &p_ubo);
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[self.part_vbo],
                    index_buffer: Some((self.part_ibo, IndexType::U32, 0)),
                    ..Default::default()
                });
                pass.draw_indexed(0, p_alpha_cnt, 1);
                draw_calls += 1;
                triangles += p_alpha_cnt / 3;
            }
            if p_add_cnt > 0 {
                pass.set_pipeline(self.pipe_particle_add);
                pass.set_uniform(0, &p_ubo);
                pass.set_bindings(&Bindings {
                    vertex_buffers: &[self.part_vbo],
                    index_buffer: Some((self.part_ibo, IndexType::U32, 0)),
                    ..Default::default()
                });
                pass.draw_indexed(p_add_offset, p_add_cnt, 1);
                draw_calls += 1;
                triangles += p_add_cnt / 3;
            }

            // When rendering 1:1 (Desktop), draw HUD right inside the same pass!
            if scene_target == target {
                self.hud.draw(&mut pass, self.pipe_ui, viewport_w, viewport_h);
            }
        }

        // Pass 3 (Handheld scaled 3D): bilinear-upscale 448x336 3D scene to 640x480 + crisp native HUD!
        if scene_target != target {
            if let Some((srt, _, _)) = self.scene_rt {
                let scene_tex = gpu.render_target_texture(srt);
                let mut pass = gpu.begin_pass(target, PassAction::clear([0.0, 0.0, 0.0, 1.0]));
                pass.set_viewport(0, 0, viewport_w as i32, viewport_h as i32);
                pass.set_pipeline(self.pipe_blit);
                pass.set_uniform(0, &BlitUbo { params: [origin_tl, 0.0, 0.0, 0.0] });
                pass.set_bindings(&Bindings {
                    textures: &[scene_tex],
                    ..Default::default()
                });
                pass.draw(0, 3, 1);
                draw_calls += 1;
                triangles += 1;
                self.hud.draw(&mut pass, self.pipe_ui, viewport_w, viewport_h);
            }
        }
        self.last_draw_calls = draw_calls;
        self.last_triangles = triangles;
    }

    fn upload_particles(&self, gpu: &mut GfxDevice, cam: &IsoCamera, particles: &[Particle]) -> (u32, u32, u32) {
        if particles.is_empty() {
            return (0, 0, 0);
        }
        let eye = cam.eye();
        let fwd = (cam.target - eye).normalize();
        let right = fwd.cross(Vec3::Y).normalize();
        let up = right.cross(fwd).normalize();

        let mut verts: Vec<ParticleVtxPod> = Vec::with_capacity(particles.len() * 4);
        let mut indices: Vec<u32> = Vec::with_capacity(particles.len() * 6);

        let push_part = |verts: &mut Vec<ParticleVtxPod>, indices: &mut Vec<u32>, p: &Particle| {
            let b = verts.len() as u32;
            let r = right * p.size;
            let u = up * p.size;
            let c0 = p.pos - r - u;
            let c1 = p.pos + r - u;
            let c2 = p.pos + r + u;
            let c3 = p.pos - r + u;
            verts.push(ParticleVtxPod(ParticleVertex { pos: c0.to_array(), uv: [0.0, 1.0], color: p.color }));
            verts.push(ParticleVtxPod(ParticleVertex { pos: c1.to_array(), uv: [1.0, 1.0], color: p.color }));
            verts.push(ParticleVtxPod(ParticleVertex { pos: c2.to_array(), uv: [1.0, 0.0], color: p.color }));
            verts.push(ParticleVtxPod(ParticleVertex { pos: c3.to_array(), uv: [0.0, 0.0], color: p.color }));
            indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        };

        let mut alpha_list: Vec<&Particle> = particles.iter().filter(|p| !p.additive).collect();
        alpha_list.sort_by(|a, b| {
            let da = (a.pos - eye).dot(a.pos - eye);
            let db = (b.pos - eye).dot(b.pos - eye);
            db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
        });
        for p in alpha_list {
            push_part(&mut verts, &mut indices, p);
        }
        let alpha_cnt = indices.len() as u32;

        let add_offset = alpha_cnt;
        for p in particles.iter().filter(|p| p.additive) {
            push_part(&mut verts, &mut indices, p);
        }
        let add_cnt = indices.len() as u32 - add_offset;

        gpu.update_buffer(self.part_vbo, slice_as_bytes(&verts));
        gpu.update_buffer(self.part_ibo, slice_as_bytes(&indices));
        (alpha_cnt, add_offset, add_cnt)
    }

    pub fn destroy(&mut self, gpu: &mut GfxDevice) {
        self.hud.destroy(gpu);
        if let Some(m) = self.terrain_mesh.take() {
            gpu.destroy_buffer(m.vbo);
            gpu.destroy_buffer(m.ibo);
        }
        if let Some(m) = self.water_mesh.take() {
            gpu.destroy_buffer(m.vbo);
            gpu.destroy_buffer(m.ibo);
        }
        gpu.destroy_buffer(self.part_vbo);
        gpu.destroy_buffer(self.part_ibo);
        let flat = self.tex_flat_nor;
        for t in [
            self.tex_sand, self.tex_grass, self.tex_rock, self.tex_water_noise, self.tex_wood,
            self.tex_planks, self.tex_canvas, self.tex_thatch, self.tex_palm_frond, self.tex_bush_leaf,
            self.tex_white,
        ] {
            gpu.destroy_texture(t);
        }
        for nt in [self.tex_rock_nor, self.tex_wood_nor, self.tex_planks_nor, self.tex_thatch_nor] {
            if nt != flat {
                gpu.destroy_texture(nt);
            }
        }
        gpu.destroy_texture(flat);
        gpu.destroy_texture(self.tex_soft_shadow);
        gpu.destroy_render_target(self.shadow_rt);
        if let Some((srt, _, _)) = self.scene_rt.take() {
            gpu.destroy_render_target(srt);
        }
        for p in [
            self.pipe_shadow_opaque, self.pipe_shadow_alpha, self.pipe_terrain, self.pipe_world_opaque,
            self.pipe_world_cutout_cull, self.pipe_world_foliage, self.pipe_world_blend, self.pipe_water,
            self.pipe_particle_alpha, self.pipe_particle_add, self.pipe_ui, self.pipe_blit,
        ] {
            gpu.destroy_pipeline(p);
        }
        gpu.destroy_shader(self.sh_shadow_opaque);
        gpu.destroy_shader(self.sh_shadow_alpha);
        gpu.destroy_shader(self.sh_terrain);
        gpu.destroy_shader(self.sh_world_opaque);
        if self.sh_world_cutout != self.sh_world_opaque {
            gpu.destroy_shader(self.sh_world_cutout);
        }
        gpu.destroy_shader(self.sh_water);
        gpu.destroy_shader(self.sh_particle);
        gpu.destroy_shader(self.sh_ui);
        gpu.destroy_shader(self.sh_blit);
    }
}
