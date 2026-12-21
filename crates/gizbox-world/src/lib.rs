//! Data-driven chunked 2.5D worlds, frustum culling, live prop editing, NavGrid A*, and triggers.

pub mod chunks;
pub mod nav;
pub mod schema;
pub mod triggers;

pub use chunks::{ChunkCell, ChunkCoord, ChunkedWorld, DamageOutcome, PropId, WorldProp};
pub use nav::NavGrid;
pub use schema::{PortalSpec, PropSpec, TriggerSpec, WorldSpec};
pub use triggers::{TriggerEvent, TriggerSystem};
