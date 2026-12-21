//! Minimal coastal-glass 2D HUD & CJK text batcher backed by `game_kit_host::font::FontAtlas`.

use game_kit_gfx::{
    slice_as_bytes, Bindings, BufferDesc, BufferId, BufferKind, BufferUsage, GfxDevice,
    GfxPod, IndexType, Pass, PipelineId, SamplerDesc, TextureDesc, TextureFormat, TextureId,
    TextureMip,
};
use game_kit_host::font::{FontAtlas, FontConfig};
use gizbox_core::UiVertex;

#[derive(Clone, Copy)]
#[repr(C)]
struct UiUniform {
    screen: [f32; 4],
}
unsafe impl GfxPod for UiUniform {}

#[derive(Clone, Copy)]
#[repr(C)]
struct UiVtxPod(UiVertex);
unsafe impl GfxPod for UiVtxPod {}

pub struct HudCanvas {
    pub atlas: FontAtlas,
    tex: TextureId,
    vbo: BufferId,
    ibo: BufferId,
    verts: Vec<UiVtxPod>,
    indices: Vec<u32>,
    batches: Vec<(TextureId, u32, u32)>,
}

impl HudCanvas {
    pub fn new(gpu: &mut GfxDevice) -> Result<Self, String> {
        let atlas = FontAtlas::from_config(&FontConfig::default());
        let (aw, ah) = atlas.atlas_dims();
        let init = atlas.initial_rgba();
        let tex = gpu.create_texture(&TextureDesc {
            width: aw as u32,
            height: ah as u32,
            format: TextureFormat::Rgba8,
            sampler: SamplerDesc::linear_clamp(),
            mips: &[TextureMip {
                width: aw as u32,
                height: ah as u32,
                data: &init,
            }],
            generate_mipmaps: false,
            label: "gizbox_font_atlas",
        })?;
        let vbo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Vertex,
            usage: BufferUsage::Stream,
            size: 192 * 1024,
            data: None,
            label: "gizbox_hud_vbo",
        })?;
        let ibo = gpu.create_buffer(&BufferDesc {
            kind: BufferKind::Index,
            usage: BufferUsage::Stream,
            size: 96 * 1024,
            data: None,
            label: "gizbox_hud_ibo",
        })?;
        Ok(Self {
            atlas,
            tex,
            vbo,
            ibo,
            verts: Vec::with_capacity(2048),
            indices: Vec::with_capacity(3072),
            batches: Vec::with_capacity(16),
        })
    }

    /// Pre-warms glyphs for common CJK + Latin UI strings at startup so opening RPG dialogs
    /// or menus mid-frame never stalls on glyph rasterization on Mali-G31 handhelds.
    pub fn preseed_text(&mut self, gpu: &mut GfxDevice, text: &str, sizes_px: &[f32]) {
        self.atlas.begin_frame();
        for &sz in sizes_px {
            let scale = sz / 8.0;
            self.atlas.layout_text(0.0, 0.0, scale, text, |_, _, _, _, _, _, _, _| {});
        }
        game_kit_gfx::upload_font_atlas_dirty(gpu, &mut self.atlas, self.tex);
    }

    pub fn begin(&mut self) {
        self.atlas.begin_frame();
        self.verts.clear();
        self.indices.clear();
        self.batches.clear();
    }

    fn push_quad_tex(
        &mut self,
        tex: TextureId,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        color: [f32; 4],
    ) {
        let start_idx = self.indices.len() as u32;
        let base = self.verts.len() as u32;
        self.verts.push(UiVtxPod(UiVertex { pos: [x0, y0], uv: [u0, v0], color }));
        self.verts.push(UiVtxPod(UiVertex { pos: [x0, y1], uv: [u0, v1], color }));
        self.verts.push(UiVtxPod(UiVertex { pos: [x1, y1], uv: [u1, v1], color }));
        self.verts.push(UiVtxPod(UiVertex { pos: [x1, y0], uv: [u1, v0], color }));
        self.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        if let Some(last) = self.batches.last_mut() {
            if last.0 == tex {
                last.2 += 6;
                return;
            }
        }
        self.batches.push((tex, start_idx, 6));
    }

    fn push_quad(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, u0: f32, v0: f32, u1: f32, v1: f32, color: [f32; 4]) {
        self.push_quad_tex(self.tex, x0, y0, x1, y1, u0, v0, u1, v1, color);
    }

    /// Draws an arbitrary RGBA texture (PNG/JPG cover art, icons, portraits) in screen coordinates.
    pub fn image(&mut self, tex: TextureId, x: f32, y: f32, w: f32, h: f32, tint: [f32; 4]) {
        self.push_quad_tex(tex, x, y, x + w, y + h, 0.0, 0.0, 1.0, 1.0, tint);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let (wu, wv) = self.atlas.white_uv();
        self.push_quad(x, y, x + w, y + h, wu, wv, wu, wv, color);
    }

    /// Bordered rectangle panel with configurable fill, stroke, and border thickness.
    pub fn bordered_panel(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        bg: [f32; 4],
        border: [f32; 4],
        thickness: f32,
    ) {
        let b = thickness.max(1.0);
        self.rect(x, y, w, h, bg);
        self.rect(x, y, w, b, border);
        self.rect(x, y + h - b, w, b, border);
        self.rect(x, y + b, b, (h - 2.0 * b).max(0.0), border);
        self.rect(x + w - b, y + b, b, (h - 2.0 * b).max(0.0), border);
    }

    /// Translucent dark coastal-glass panel with a thin warm-brass border.
    pub fn glass_panel(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.bordered_panel(
            x,
            y,
            w,
            h,
            [0.035, 0.115, 0.130, 0.82],
            [0.91, 0.81, 0.59, 0.48],
            1.5,
        );
    }

    /// Crisp progress / HP / stamina bar.
    pub fn progress_bar(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        ratio: f32,
        fill: [f32; 4],
        track: [f32; 4],
        border: [f32; 4],
    ) {
        self.bordered_panel(x, y, w, h, track, border, 1.0);
        let fill_w = ((w - 2.0) * ratio.clamp(0.0, 1.0)).max(0.0);
        if fill_w > 0.5 {
            self.rect(x + 1.0, y + 1.0, fill_w, (h - 2.0).max(1.0), fill);
        }
    }

    pub fn text_centered(&mut self, cx: f32, y: f32, size_px: f32, text: &str, color: [f32; 4]) {
        let w = self.measure(text, size_px);
        self.text(cx - w * 0.5, y, size_px, text, color);
    }

    pub fn text(&mut self, x: f32, y: f32, size_px: f32, text: &str, color: [f32; 4]) {
        // `FontAtlas` takes a scale factor relative to its 8px base bitmap metric (1.0 = 8px).
        let scale = size_px / 8.0;
        let shadow = [0.01, 0.03, 0.04, color[3] * 0.85];
        let mut quads = Vec::new();
        self.atlas.layout_text(x, y, scale, text, |x0, y0, x1, y1, u0, v0, u1, v1| {
            quads.push((x0, y0, x1, y1, u0, v0, u1, v1));
        });
        for &(x0, y0, x1, y1, u0, v0, u1, v1) in &quads {
            self.push_quad(x0 + 1.0, y0 + 1.0, x1 + 1.0, y1 + 1.0, u0, v0, u1, v1, shadow);
        }
        for &(x0, y0, x1, y1, u0, v0, u1, v1) in &quads {
            self.push_quad(x0, y0, x1, y1, u0, v0, u1, v1, color);
        }
    }

    pub fn measure(&self, text: &str, size_px: f32) -> f32 {
        self.atlas.measure_text(text, size_px / 8.0)
    }

    pub fn upload(&mut self, gpu: &mut GfxDevice) {
        game_kit_gfx::upload_font_atlas_dirty(gpu, &mut self.atlas, self.tex);
        if !self.verts.is_empty() {
            gpu.update_buffer(self.vbo, slice_as_bytes(&self.verts));
            gpu.update_buffer(self.ibo, slice_as_bytes(&self.indices));
        }
    }

    pub fn draw(&self, pass: &mut Pass<'_>, pipe_ui: PipelineId, width: u32, height: u32) {
        if self.batches.is_empty() {
            return;
        }
        pass.set_pipeline(pipe_ui);
        pass.set_uniform(
            0,
            &UiUniform {
                screen: [1.0 / width.max(1) as f32, 1.0 / height.max(1) as f32, 0.0, 0.0],
            },
        );
        for &(tex, offset, count) in &self.batches {
            pass.set_bindings(&Bindings {
                vertex_buffers: &[self.vbo],
                index_buffer: Some((self.ibo, IndexType::U32, 0)),
                textures: &[tex],
                ..Default::default()
            });
            pass.draw_indexed(offset, count, 1);
        }
    }

    pub fn destroy(&mut self, gpu: &mut GfxDevice) {
        gpu.destroy_buffer(self.vbo);
        gpu.destroy_buffer(self.ibo);
        gpu.destroy_texture(self.tex);
    }
}
