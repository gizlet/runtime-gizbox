//! Data-driven JSON world, scene, prefab, trigger, and portal schemas.

use serde::{Deserialize, Serialize};

/// Complete data-driven 2.5D world / scene definition (loaded from `scenes/*.json` inside `.gbx`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldSpec {
    pub name: String,
    #[serde(default)]
    pub name_zh: Option<String>,
    /// `"island_cove"` or `"interior"` or `"flat_meadow"`
    #[serde(default = "default_terrain_preset")]
    pub terrain_preset: String,
    #[serde(default = "default_world_size")]
    pub width: f32,
    #[serde(default = "default_world_size")]
    pub depth: f32,
    #[serde(default = "default_water_level")]
    pub water_level: f32,
    #[serde(default = "default_chunk_size")]
    pub chunk_size: f32,
    #[serde(default = "default_spawn")]
    pub player_spawn: [f32; 2],
    #[serde(default = "default_time_of_day")]
    pub initial_hour: f32,
    #[serde(default)]
    pub props: Vec<PropSpec>,
    #[serde(default)]
    pub triggers: Vec<TriggerSpec>,
    #[serde(default)]
    pub portals: Vec<PortalSpec>,
    #[serde(default)]
    pub ambient_bgm: Option<String>,
}

fn default_terrain_preset() -> String {
    "island_cove".into()
}
fn default_world_size() -> f32 {
    84.0
}
fn default_water_level() -> f32 {
    -0.06
}
fn default_chunk_size() -> f32 {
    16.0
}
fn default_spawn() -> [f32; 2] {
    [4.6, 10.6]
}
fn default_time_of_day() -> f32 {
    10.5
}

/// Static or mutable prop placed in the world.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PropSpec {
    /// Prefab identifier (e.g. `"palm"`, `"hut"`, `"tent"`, `"campfire"`, `"crate"`, `"chest"`,
    /// `"fence"`, `"barrel"`, `"boulder"`, `"wood_pile"`, `"bush"`, `"rowboat"`, `"notice_board"`).
    pub prefab: String,
    pub x: f32,
    pub z: f32,
    #[serde(default)]
    pub y_offset: f32,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default = "default_one")]
    pub scale: f32,
    #[serde(default)]
    pub variant: usize,
    #[serde(default)]
    pub collider_radius: f32,
    /// When true, roof/canopy fades via Bayer 4x4 cutaway when player walks underneath.
    #[serde(default)]
    pub cutaway: bool,
    /// Optional interactive tag (e.g. `"tree"`, `"chest"`, `"campfire"`, `"hut_door"`, `"notice"`).
    #[serde(default)]
    pub interact_tag: Option<String>,
    #[serde(default)]
    pub interact_label: Option<String>,
    /// Optional harvest/destructible HP (0 = indestructible).
    #[serde(default)]
    pub hp: i32,
}

fn default_one() -> f32 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TriggerSpec {
    pub id: String,
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PortalSpec {
    pub id: String,
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    pub target_scene: String,
    pub target_spawn: [f32; 2],
    #[serde(default)]
    pub label: Option<String>,
}

impl Default for WorldSpec {
    fn default() -> Self {
        Self {
            name: "Untitled World".into(),
            name_zh: None,
            terrain_preset: default_terrain_preset(),
            width: default_world_size(),
            depth: default_world_size(),
            water_level: default_water_level(),
            chunk_size: default_chunk_size(),
            player_spawn: default_spawn(),
            initial_hour: default_time_of_day(),
            props: Vec::new(),
            triggers: Vec::new(),
            portals: Vec::new(),
            ambient_bgm: None,
        }
    }
}
