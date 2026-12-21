//! `gizbox` — Pure-Rust 2.5D (true-3D rendered, fixed high-aerial camera) game engine
//! built on `gizlet/game-kit`, targeting both desktop PBR and Gizlet OS ARM64 handhelds.

pub mod cast;
pub mod character;
pub mod gltf_loader;
pub mod mesh_opt;
pub mod meshes;

pub use cast::{CastEntry, CastRegistry, WeaponKind, BUILTIN_CAST};
pub use character::{BodyScale, HatStyle, HumanoidPose, HumanoidRig, HumanoidStyle};
pub use gltf_loader::{load_gltf_model, load_gltf_variants, GltfLoadOptions, GltfModel, ModelPart};
pub use mesh_opt::StaticBatcher;

pub use game_kit_gfx as gfx;
pub use game_kit_host as host;
pub use gizbox_anim as anim;
pub use gizbox_audio as audio;
pub use gizbox_core as core;
pub use gizbox_render as render;
pub use gizbox_script as script;
pub use gizbox_ui as ui;
pub use gizbox_world as world;
