//! Rendering backend crate for `gizbox`, built directly on `gizlet/game-kit`.

#[rustfmt::skip]
mod shaders_gen;
pub mod hud;
pub mod renderer;
pub mod textures;

pub use hud::HudCanvas;
pub use renderer::{
    DrawItem, GizboxRenderer, GpuMesh, LightingState, MaterialKind, Particle, PointLight,
    QualityProfile,
};
