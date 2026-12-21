//! 2D Walkable Surface Navigation Grid (`NavGrid`) + 8-directional A* Pathfinding
//! with corner-cutting guards, nearest-walkable snapping, and line-of-sight smoothing.

use gizbox_core::{Collider2D, Heightfield, Vec2};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Clone, Debug)]
pub struct NavGrid {
    pub cols: usize,
    pub rows: usize,
    pub cell_size: f32,
    pub origin_x: f32,
    pub origin_z: f32,
    /// `true` = walkable, `false` = blocked (water, cliff, or prop obstacle).
    walkable: Vec<bool>,
    /// Static terrain walkability mask (before dynamic props/fences are stamped).
    terrain_walkable: Vec<bool>,
}

#[derive(Clone, Copy, PartialEq)]
struct OpenNode {
    idx: usize,
    f_cost: f32,
}

impl Eq for OpenNode {}

impl Ord for OpenNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by f_cost
        other
            .f_cost
            .partial_cmp(&self.f_cost)
            .unwrap_or(Ordering::Equal)
            .then_with(|| self.idx.cmp(&other.idx))
    }
}

impl PartialOrd for OpenNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl NavGrid {
    /// Builds a `NavGrid` from a terrain `Heightfield`, blocking deep water and steep cliffs.
    pub fn from_heightfield(
        hf: &Heightfield,
        cell_size: f32,
        min_walk_y: f32,
        max_slope_ny: f32,
    ) -> Self {
        let cell_size = cell_size.max(0.25);
        let width = (hf.max_x - hf.min_x).max(1.0);
        let depth = (hf.max_z - hf.min_z).max(1.0);
        let cols = ((width / cell_size).ceil() as usize).max(4);
        let rows = ((depth / cell_size).ceil() as usize).max(4);
        let origin_x = hf.min_x;
        let origin_z = hf.min_z;
        let mut terrain_walkable = vec![true; cols * rows];

        for r in 0..rows {
            for c in 0..cols {
                let wx = origin_x + (c as f32 + 0.5) * cell_size;
                let wz = origin_z + (r as f32 + 0.5) * cell_size;
                let h = hf.height_at(wx, wz);
                let n = hf.normal_at(wx, wz);
                let ok = h >= min_walk_y && n.y >= max_slope_ny;
                terrain_walkable[r * cols + c] = ok;
            }
        }
        let walkable = terrain_walkable.clone();
        Self {
            cols,
            rows,
            cell_size,
            origin_x,
            origin_z,
            walkable,
            terrain_walkable,
        }
    }

    /// Re-stamps all active dynamic/static prop colliders onto the terrain walkability mask.
    pub fn rebuild_obstacles(&mut self, colliders: &[Collider2D], agent_radius: f32) {
        self.walkable.copy_from_slice(&self.terrain_walkable);
        let pad = agent_radius.max(0.15);
        for col in colliders {
            let eff_r = col.radius + pad;
            let eff_r2 = eff_r * eff_r;
            let min_c = (((col.x - eff_r - self.origin_x) / self.cell_size).floor() as isize)
                .clamp(0, self.cols as isize - 1) as usize;
            let max_c = (((col.x + eff_r - self.origin_x) / self.cell_size).ceil() as isize)
                .clamp(0, self.cols as isize - 1) as usize;
            let min_r = (((col.z - eff_r - self.origin_z) / self.cell_size).floor() as isize)
                .clamp(0, self.rows as isize - 1) as usize;
            let max_r = (((col.z + eff_r - self.origin_z) / self.cell_size).ceil() as isize)
                .clamp(0, self.rows as isize - 1) as usize;
            for r in min_r..=max_r {
                let wz = self.origin_z + (r as f32 + 0.5) * self.cell_size;
                let dz = wz - col.z;
                for c in min_c..=max_c {
                    let wx = self.origin_x + (c as f32 + 0.5) * self.cell_size;
                    let dx = wx - col.x;
                    if dx * dx + dz * dz <= eff_r2 {
                        self.walkable[r * self.cols + c] = false;
                    }
                }
            }
        }
    }

    pub fn world_to_cell(&self, x: f32, z: f32) -> (usize, usize) {
        let c = (((x - self.origin_x) / self.cell_size).floor() as isize)
            .clamp(0, self.cols as isize - 1) as usize;
        let r = (((z - self.origin_z) / self.cell_size).floor() as isize)
            .clamp(0, self.rows as isize - 1) as usize;
        (c, r)
    }

    pub fn cell_center(&self, c: usize, r: usize) -> Vec2 {
        Vec2::new(
            self.origin_x + (c as f32 + 0.5) * self.cell_size,
            self.origin_z + (r as f32 + 0.5) * self.cell_size,
        )
    }

    pub fn is_cell_walkable(&self, c: usize, r: usize) -> bool {
        c < self.cols && r < self.rows && self.walkable[r * self.cols + c]
    }

    pub fn is_walkable(&self, x: f32, z: f32) -> bool {
        let (c, r) = self.world_to_cell(x, z);
        self.is_cell_walkable(c, r)
    }

    fn nearest_walkable_cell(&self, sc: usize, sr: usize, max_ring: usize) -> Option<(usize, usize)> {
        if self.is_cell_walkable(sc, sr) {
            return Some((sc, sr));
        }
        for ring in 1..=max_ring {
            let mut best: Option<((usize, usize), usize)> = None;
            let r_i = ring as isize;
            for dr in -r_i..=r_i {
                for dc in -r_i..=r_i {
                    if dr.abs() != r_i && dc.abs() != r_i {
                        continue;
                    }
                    let nc = sc as isize + dc;
                    let nr = sr as isize + dr;
                    if nc >= 0
                        && nr >= 0
                        && (nc as usize) < self.cols
                        && (nr as usize) < self.rows
                        && self.is_cell_walkable(nc as usize, nr as usize)
                    {
                        let d2 = (dc * dc + dr * dr) as usize;
                        if best.is_none_or(|(_, bd)| d2 < bd) {
                            best = Some(((nc as usize, nr as usize), d2));
                        }
                    }
                }
            }
            if let Some((cell, _)) = best {
                return Some(cell);
            }
        }
        None
    }

    /// Finds a smoothed 2D waypoint path from `start` to `goal` using 8-directional A*.
    pub fn find_path(&self, start: Vec2, goal: Vec2) -> Vec<Vec2> {
        let (sc0, sr0) = self.world_to_cell(start.x, start.y);
        let (gc0, gr0) = self.world_to_cell(goal.x, goal.y);
        let Some((sc, sr)) = self.nearest_walkable_cell(sc0, sr0, 6) else {
            return Vec::new();
        };
        let Some((gc, gr)) = self.nearest_walkable_cell(gc0, gr0, 8) else {
            return Vec::new();
        };
        if sc == gc && sr == gr {
            return vec![self.cell_center(gc, gr)];
        }

        let total = self.cols * self.rows;
        let start_idx = sr * self.cols + sc;
        let goal_idx = gr * self.cols + gc;

        let mut g_score = vec![f32::INFINITY; total];
        let mut came_from = vec![usize::MAX; total];
        let mut closed = vec![false; total];
        let mut open = BinaryHeap::new();

        let heuristic = |c: usize, r: usize| -> f32 {
            let dx = (c as f32 - gc as f32).abs();
            let dy = (r as f32 - gr as f32).abs();
            let min_d = dx.min(dy);
            let max_d = dx.max(dy);
            (max_d - min_d) + min_d * std::f32::consts::SQRT_2
        };

        g_score[start_idx] = 0.0;
        open.push(OpenNode {
            idx: start_idx,
            f_cost: heuristic(sc, sr),
        });

        const DIRS: [(isize, isize, f32); 8] = [
            (1, 0, 1.0),
            (-1, 0, 1.0),
            (0, 1, 1.0),
            (0, -1, 1.0),
            (1, 1, std::f32::consts::SQRT_2),
            (-1, 1, std::f32::consts::SQRT_2),
            (1, -1, std::f32::consts::SQRT_2),
            (-1, -1, std::f32::consts::SQRT_2),
        ];

        let mut expansions = 0usize;
        let max_expansions = 4096;
        let mut found = false;

        while let Some(cur) = open.pop() {
            if cur.idx == goal_idx {
                found = true;
                break;
            }
            if closed[cur.idx] {
                continue;
            }
            closed[cur.idx] = true;
            expansions += 1;
            if expansions >= max_expansions {
                break;
            }

            let cc = (cur.idx % self.cols) as isize;
            let cr = (cur.idx / self.cols) as isize;
            let cur_g = g_score[cur.idx];

            for &(dc, dr, step_cost) in &DIRS {
                let nc = cc + dc;
                let nr = cr + dr;
                if nc < 0 || nr < 0 || nc as usize >= self.cols || nr as usize >= self.rows {
                    continue;
                }
                let ncu = nc as usize;
                let nru = nr as usize;
                if !self.is_cell_walkable(ncu, nru) {
                    continue;
                }
                // Prevent diagonal corner cutting through blocked adjacent cells.
                if dc != 0 && dr != 0 {
                    if !self.is_cell_walkable((cc + dc) as usize, cr as usize)
                        || !self.is_cell_walkable(cc as usize, (cr + dr) as usize)
                    {
                        continue;
                    }
                }
                let nidx = nru * self.cols + ncu;
                if closed[nidx] {
                    continue;
                }
                let tentative = cur_g + step_cost;
                if tentative < g_score[nidx] {
                    came_from[nidx] = cur.idx;
                    g_score[nidx] = tentative;
                    open.push(OpenNode {
                        idx: nidx,
                        f_cost: tentative + heuristic(ncu, nru),
                    });
                }
            }
        }

        if !found {
            return Vec::new();
        }

        let mut raw_cells = Vec::new();
        let mut cur = goal_idx;
        while cur != usize::MAX {
            raw_cells.push((cur % self.cols, cur / self.cols));
            if cur == start_idx {
                break;
            }
            cur = came_from[cur];
        }
        raw_cells.reverse();

        let smooth = self.smooth_cells(&raw_cells);
        smooth
            .into_iter()
            .skip(1)
            .map(|(c, r)| self.cell_center(c, r))
            .collect()
    }

    fn has_line_of_sight(&self, a: (usize, usize), b: (usize, usize)) -> bool {
        let x0 = a.0 as f32 + 0.5;
        let y0 = a.1 as f32 + 0.5;
        let x1 = b.0 as f32 + 0.5;
        let y1 = b.1 as f32 + 0.5;
        let steps = ((x1 - x0).hypot(y1 - y0) * 2.0).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let cx = (x0 + (x1 - x0) * t).floor() as usize;
            let cy = (y0 + (y1 - y0) * t).floor() as usize;
            if !self.is_cell_walkable(cx, cy) {
                return false;
            }
        }
        true
    }

    fn smooth_cells(&self, path: &[(usize, usize)]) -> Vec<(usize, usize)> {
        if path.len() <= 2 {
            return path.to_vec();
        }
        let mut out = vec![path[0]];
        let mut anchor = 0usize;
        while anchor + 1 < path.len() {
            let mut next = anchor + 1;
            for cand in (anchor + 2)..path.len() {
                if self.has_line_of_sight(path[anchor], path[cand]) {
                    next = cand;
                } else {
                    break;
                }
            }
            out.push(path[next]);
            anchor = next;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn astar_routes_cleanly_around_wall_obstacle() {
        let mut hf = Heightfield::new(32, 32, -16.0, 16.0, -16.0, 16.0, 0.0);
        for h in &mut hf.heights {
            *h = 1.0;
        }
        let mut nav = NavGrid::from_heightfield(&hf, 1.0, 0.0, 0.5);
        // Place a solid wall of colliders at x=0 across z=-4..4
        let mut cols = Vec::new();
        for z in -4..=4 {
            cols.push(Collider2D {
                x: 0.0,
                z: z as f32,
                radius: 0.65,
            });
        }
        nav.rebuild_obstacles(&cols, 0.25);
        assert!(!nav.is_walkable(0.0, 0.0));

        let path = nav.find_path(Vec2::new(-5.0, 0.0), Vec2::new(5.0, 0.0));
        assert!(!path.is_empty(), "A* must route around the wall");
        assert!((path.last().unwrap().x - 5.0).abs() <= 1.2);
        // Ensure no waypoint passes through the blocked center wall
        for wp in &path {
            assert!(nav.is_walkable(wp.x, wp.y));
        }
    }
}
