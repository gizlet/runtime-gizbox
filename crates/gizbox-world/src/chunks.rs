//! Spatial `ChunkedWorld` partitioning props into `chunk_size × chunk_size` cells
//! with frustum culling and localized dirty-chunk rebuilds for live chopping/building.

use crate::schema::PropSpec;
use gizbox_core::{Aabb3, Collider2D, Frustum, Heightfield, Vec3};
use std::collections::{BTreeMap, BTreeSet};

pub type PropId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkCoord {
    pub cx: i32,
    pub cz: i32,
}

#[derive(Clone, Debug)]
pub struct WorldProp {
    pub id: PropId,
    pub spec: PropSpec,
    pub chunk: ChunkCoord,
    pub world_y: f32,
    pub hp: i32,
    pub max_hp: i32,
    pub shake_timer: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DamageOutcome {
    NotFound,
    Indestructible,
    Hit { remaining_hp: i32 },
    Destroyed { prefab: String },
}

#[derive(Clone, Debug)]
pub struct ChunkCell {
    pub coord: ChunkCoord,
    pub bounds: Aabb3,
    pub prop_ids: Vec<PropId>,
    pub dirty: bool,
    pub revision: u64,
}

/// Manages all static & mutable world props partitioned by spatial chunks.
pub struct ChunkedWorld {
    pub chunk_size: f32,
    next_id: PropId,
    props: BTreeMap<PropId, WorldProp>,
    chunks: BTreeMap<ChunkCoord, ChunkCell>,
    dirty_chunks: BTreeSet<ChunkCoord>,
    revision_counter: u64,
}

impl ChunkedWorld {
    pub fn new(chunk_size: f32) -> Self {
        Self {
            chunk_size: chunk_size.max(4.0),
            next_id: 1,
            props: BTreeMap::new(),
            chunks: BTreeMap::new(),
            dirty_chunks: BTreeSet::new(),
            revision_counter: 1,
        }
    }

    pub fn coord_for(&self, x: f32, z: f32) -> ChunkCoord {
        let half = self.chunk_size * 0.5;
        ChunkCoord {
            cx: ((x + half) / self.chunk_size).floor() as i32,
            cz: ((z + half) / self.chunk_size).floor() as i32,
        }
    }

    pub fn chunk_bounds(&self, coord: ChunkCoord) -> Aabb3 {
        let half = self.chunk_size * 0.5;
        let x0 = coord.cx as f32 * self.chunk_size - half;
        let z0 = coord.cz as f32 * self.chunk_size - half;
        // Pad horizontally by 3.5m for overhanging palm fronds/hut eaves and vertically -2..14m.
        Aabb3::new(
            Vec3::new(x0 - 3.5, -2.5, z0 - 3.5),
            Vec3::new(x0 + self.chunk_size + 3.5, 14.0, z0 + self.chunk_size + 3.5),
        )
    }

    pub fn place_prop(&mut self, spec: PropSpec, hf: &Heightfield) -> PropId {
        let id = self.next_id;
        self.next_id += 1;
        let coord = self.coord_for(spec.x, spec.z);
        let world_y = hf.height_at(spec.x, spec.z) + spec.y_offset;
        let hp = spec.hp;
        let prop = WorldProp {
            id,
            spec,
            chunk: coord,
            world_y,
            hp,
            max_hp: hp,
            shake_timer: 0.0,
        };
        self.props.insert(id, prop);
        let bounds = self.chunk_bounds(coord);
        let cell = self.chunks.entry(coord).or_insert_with(|| ChunkCell {
            coord,
            bounds,
            prop_ids: Vec::new(),
            dirty: true,
            revision: 0,
        });
        cell.prop_ids.push(id);
        cell.dirty = true;
        self.dirty_chunks.insert(coord);
        id
    }

    pub fn remove_prop(&mut self, id: PropId) -> Option<WorldProp> {
        let prop = self.props.remove(&id)?;
        if let Some(cell) = self.chunks.get_mut(&prop.chunk) {
            cell.prop_ids.retain(|&p| p != id);
            cell.dirty = true;
        }
        self.dirty_chunks.insert(prop.chunk);
        Some(prop)
    }

    pub fn remove_props_by_tag(&mut self, tag: &str) -> usize {
        let ids: Vec<PropId> = self
            .props
            .values()
            .filter(|p| p.spec.interact_tag.as_deref() == Some(tag))
            .map(|p| p.id)
            .collect();
        let count = ids.len();
        for id in ids {
            let _ = self.remove_prop(id);
        }
        count
    }

    /// Returns the deck height if `(x, z)` lies on top of an active `"bridge_tile"` prop.
    pub fn bridge_height_at(&self, x: f32, z: f32) -> Option<f32> {
        for p in self.props.values() {
            if p.spec.prefab != "bridge_tile" {
                continue;
            }
            let sc = p.spec.scale.max(0.1);
            let dx = x - p.spec.x;
            let dz = z - p.spec.z;
            let (sy, cy) = (-p.spec.yaw).sin_cos();
            let lx = dx * cy + dz * sy;
            let lz = -dx * sy + dz * cy;
            if lx.abs() <= 1.72 * sc && lz.abs() <= 1.38 * sc {
                return Some(0.72 + p.spec.y_offset);
            }
        }
        None
    }

    pub fn damage_prop(&mut self, id: PropId, damage: i32) -> DamageOutcome {
        let Some(prop) = self.props.get_mut(&id) else {
            return DamageOutcome::NotFound;
        };
        if prop.max_hp <= 0 {
            return DamageOutcome::Indestructible;
        }
        prop.hp -= damage.max(1);
        prop.shake_timer = 0.28;
        if prop.hp <= 0 {
            let prefab = prop.spec.prefab.clone();
            let _ = self.remove_prop(id);
            DamageOutcome::Destroyed { prefab }
        } else {
            DamageOutcome::Hit {
                remaining_hp: prop.hp,
            }
        }
    }

    pub fn tick(&mut self, dt: f32) {
        for prop in self.props.values_mut() {
            if prop.shake_timer > 0.0 {
                prop.shake_timer = (prop.shake_timer - dt).max(0.0);
            }
        }
    }

    pub fn get(&self, id: PropId) -> Option<&WorldProp> {
        self.props.get(&id)
    }

    pub fn all_props(&self) -> impl Iterator<Item = &WorldProp> {
        self.props.values()
    }

    pub fn prop_count(&self) -> usize {
        self.props.len()
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn props_in_chunk(&self, coord: ChunkCoord) -> Vec<&WorldProp> {
        let Some(cell) = self.chunks.get(&coord) else {
            return Vec::new();
        };
        cell.prop_ids
            .iter()
            .filter_map(|id| self.props.get(id))
            .collect()
    }

    /// Drains all chunk coordinates that need GPU batch re-baking after placements/removals.
    pub fn take_dirty_chunks(&mut self) -> Vec<ChunkCoord> {
        let out: Vec<ChunkCoord> = self.dirty_chunks.iter().copied().collect();
        self.dirty_chunks.clear();
        for coord in &out {
            if let Some(cell) = self.chunks.get_mut(coord) {
                cell.dirty = false;
                self.revision_counter += 1;
                cell.revision = self.revision_counter;
            }
        }
        out
    }

    pub fn mark_all_dirty(&mut self) {
        for (&coord, cell) in &mut self.chunks {
            cell.dirty = true;
            self.dirty_chunks.insert(coord);
        }
    }

    /// Returns all chunks whose padded AABB intersects `frustum`.
    pub fn visible_chunks(&self, frustum: &Frustum) -> Vec<ChunkCoord> {
        self.chunks
            .values()
            .filter(|c| !c.prop_ids.is_empty() && frustum.intersects_aabb(&c.bounds))
            .map(|c| c.coord)
            .collect()
    }

    /// Collects all active 2D footprint colliders for walking collision & NavGrid baking.
    pub fn colliders(&self) -> Vec<Collider2D> {
        self.props
            .values()
            .filter(|p| p.spec.collider_radius > 0.05)
            .map(|p| Collider2D {
                x: p.spec.x,
                z: p.spec.z,
                radius: p.spec.collider_radius,
            })
            .collect()
    }

    /// Finds the nearest interactive prop within `max_radius` of `(x, z)`.
    pub fn nearest_interactable(&self, x: f32, z: f32, max_radius: f32) -> Option<(&WorldProp, f32)> {
        let max_sq = max_radius * max_radius;
        let mut best: Option<(&WorldProp, f32)> = None;
        for prop in self.props.values() {
            if prop.spec.interact_tag.is_none() && prop.max_hp <= 0 {
                continue;
            }
            let dx = prop.spec.x - x;
            let dz = prop.spec.z - z;
            let d2 = dx * dx + dz * dz;
            if d2 <= max_sq {
                let dist = d2.sqrt();
                if best.is_none_or(|(_, bd)| dist < bd) {
                    best = Some((prop, dist));
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gizbox_core::IsoCamera;

    #[test]
    fn dirty_chunk_rebuild_isolates_modified_chunk_only() {
        let hf = Heightfield::new(16, 16, -32.0, 32.0, -32.0, 32.0, 0.0);
        let mut world = ChunkedWorld::new(16.0);
        let a = world.place_prop(
            PropSpec {
                prefab: "palm".into(),
                x: 2.0,
                z: 2.0,
                hp: 3,
                collider_radius: 0.4,
                ..serde_json::from_str(r#"{"prefab":"palm","x":2,"z":2}"#).unwrap()
            },
            &hf,
        );
        let _b = world.place_prop(
            PropSpec {
                prefab: "crate".into(),
                x: 24.0,
                z: 24.0,
                ..serde_json::from_str(r#"{"prefab":"crate","x":24,"z":24}"#).unwrap()
            },
            &hf,
        );
        assert_eq!(world.take_dirty_chunks().len(), 2);
        assert!(world.take_dirty_chunks().is_empty());

        // Chop down prop `a` -> only chunk (0, 0) becomes dirty, NOT chunk (1, 1)!
        assert_eq!(world.damage_prop(a, 1), DamageOutcome::Hit { remaining_hp: 2 });
        assert!(world.take_dirty_chunks().is_empty());
        assert_eq!(
            world.damage_prop(a, 2),
            DamageOutcome::Destroyed { prefab: "palm".into() }
        );
        let dirty = world.take_dirty_chunks();
        assert_eq!(dirty, vec![ChunkCoord { cx: 0, cz: 0 }]);
    }

    #[test]
    fn frustum_culling_filters_out_distant_chunks() {
        let hf = Heightfield::new(16, 16, -64.0, 160.0, -64.0, 160.0, 0.0);
        let mut world = ChunkedWorld::new(16.0);
        world.place_prop(serde_json::from_str(r#"{"prefab":"hut","x":0,"z":0}"#).unwrap(), &hf);
        world.place_prop(serde_json::from_str(r#"{"prefab":"hut","x":120,"z":120}"#).unwrap(), &hf);
        let cam = IsoCamera {
            target: Vec3::ZERO,
            ..IsoCamera::default()
        };
        let frustum = Frustum::from_view_proj(cam.view_proj(4.0 / 3.0));
        let vis = world.visible_chunks(&frustum);
        assert!(vis.contains(&ChunkCoord { cx: 0, cz: 0 }));
        assert!(!vis.contains(&ChunkCoord { cx: 7, cz: 7 }));
    }
}
