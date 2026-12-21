//! Skeletal animation, glTF/GLB skinning, bone sockets, and HD-2D billboard sprites.

pub mod billboard;
pub mod rigged_glb;
pub mod skeleton;

pub use billboard::{
    billboard_model_matrix, build_billboard_quad, build_ground_ring,
    generate_quest_spirit_sprite_rgba,
};
pub use rigged_glb::generate_island_fox_glb;
pub use skeleton::{AnimClip, SkeletonInstance, SkinnedModel, SkinnedVertex};
