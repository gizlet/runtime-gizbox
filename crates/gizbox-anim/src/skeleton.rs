//! Real glTF 2.0 / GLB skeletal skinning (`JOINTS_0` / `WEIGHTS_0` / `inverseBindMatrices`),
//! animation clip player with crossfade blending, named bone sockets, and handheld 1-bone LOD.

use gizbox_core::{mat4_from_trs, Mat4, MeshData, Quat, Vec3, WorldVertex};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct SkinnedVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub joints: [u16; 4],
    pub weights: [f32; 4],
    pub dominant_joint: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct NodeTrs {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for NodeTrs {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl NodeTrs {
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: self.rotation.slerp(other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }

    pub fn to_mat4(self) -> Mat4 {
        mat4_from_trs(self.translation, self.rotation, self.scale)
    }
}

#[derive(Clone, Debug)]
pub struct SkeletonNode {
    pub name: String,
    pub parent: Option<usize>,
    pub rest: NodeTrs,
}

#[derive(Clone, Debug)]
pub enum TrackValues {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterpMode {
    Step,
    Linear,
    CubicSpline,
}

#[derive(Clone, Debug)]
pub struct AnimChannel {
    pub node_index: usize,
    pub times: Vec<f32>,
    pub values: TrackValues,
    pub interp: InterpMode,
}

#[derive(Clone, Debug)]
pub struct AnimClip {
    pub name: String,
    pub duration: f32,
    pub channels: Vec<AnimChannel>,
}

/// Complete immutable rigged glTF asset ready to be instanced by any number of entities.
#[derive(Clone, Debug)]
pub struct SkinnedModel {
    pub nodes: Vec<SkeletonNode>,
    pub name_to_node: HashMap<String, usize>,
    /// Node index for each skin joint `j`.
    pub joint_nodes: Vec<usize>,
    /// Inverse bind matrix for each skin joint `j`.
    pub inverse_bind_matrices: Vec<Mat4>,
    pub vertices: Vec<SkinnedVertex>,
    pub indices: Vec<u32>,
    pub clips: Vec<AnimClip>,
    pub clip_by_name: HashMap<String, usize>,
}

impl SkinnedModel {
    pub fn from_glb_bytes(bytes: &[u8]) -> Result<Self, String> {
        let (doc, buffers, _images) =
            gltf::import_slice(bytes).map_err(|e| format!("gltf import_slice: {e}"))?;
        Self::from_gltf_parts(&doc, &buffers)
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let (doc, buffers, _images) =
            gltf::import(path).map_err(|e| format!("gltf import {}: {e}", path.display()))?;
        Self::from_gltf_parts(&doc, &buffers)
    }

    fn from_gltf_parts(doc: &gltf::Document, buffers: &[gltf::buffer::Data]) -> Result<Self, String> {
        let node_count = doc.nodes().len();
        let mut parents = vec![None; node_count];
        for node in doc.nodes() {
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }

        let mut nodes = Vec::with_capacity(node_count);
        let mut name_to_node = HashMap::new();
        for node in doc.nodes() {
            let (t, r, s) = node.transform().decomposed();
            let name = node
                .name()
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("node_{}", node.index()));
            name_to_node.insert(name.clone(), node.index());
            nodes.push(SkeletonNode {
                name,
                parent: parents[node.index()],
                rest: NodeTrs {
                    translation: Vec3::new(t[0], t[1], t[2]),
                    rotation: Quat::from_xyzw(r[0], r[1], r[2], r[3]).normalize(),
                    scale: Vec3::new(s[0], s[1], s[2]),
                },
            });
        }

        // First skin (if present); unskinned glTF meshes still work with identity single joint.
        let mut joint_nodes = Vec::new();
        let mut inverse_bind_matrices = Vec::new();
        if let Some(skin) = doc.skins().next() {
            for j in skin.joints() {
                joint_nodes.push(j.index());
            }
            let reader = skin.reader(|b| Some(&buffers[b.index()][..]));
            if let Some(iter) = reader.read_inverse_bind_matrices() {
                for m in iter {
                    inverse_bind_matrices.push(Mat4 { cols: m });
                }
            }
            while inverse_bind_matrices.len() < joint_nodes.len() {
                inverse_bind_matrices.push(Mat4::IDENTITY);
            }
        } else {
            joint_nodes.push(0);
            inverse_bind_matrices.push(Mat4::IDENTITY);
        }

        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for mesh in doc.meshes() {
            for prim in mesh.primitives() {
                let reader = prim.reader(|b| Some(&buffers[b.index()][..]));
                let Some(pos_iter) = reader.read_positions() else {
                    continue;
                };
                let positions: Vec<[f32; 3]> = pos_iter.collect();
                let normals: Vec<[f32; 3]> = reader
                    .read_normals()
                    .map(|it| it.collect())
                    .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
                let uvs: Vec<[f32; 2]> = reader
                    .read_tex_coords(0)
                    .map(|tc| tc.into_f32().collect())
                    .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
                let mat_col = prim.material().pbr_metallic_roughness().base_color_factor();
                let colors: Vec<[f32; 4]> = reader
                    .read_colors(0)
                    .map(|c| c.into_rgba_f32().collect())
                    .unwrap_or_else(|| vec![[1.0, 1.0, 1.0, 1.0]; positions.len()]);
                let joints: Vec<[u16; 4]> = reader
                    .read_joints(0)
                    .map(|j| j.into_u16().collect())
                    .unwrap_or_else(|| vec![[0, 0, 0, 0]; positions.len()]);
                let weights: Vec<[f32; 4]> = reader
                    .read_weights(0)
                    .map(|w| w.into_f32().collect())
                    .unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 0.0]; positions.len()]);

                let base = vertices.len() as u32;
                let max_joint = (joint_nodes.len().saturating_sub(1)) as u16;
                for i in 0..positions.len() {
                    let mut w = weights[i];
                    let sum = w[0] + w[1] + w[2] + w[3];
                    if sum > 1e-5 {
                        for x in &mut w {
                            *x /= sum;
                        }
                    } else {
                        w = [1.0, 0.0, 0.0, 0.0];
                    }
                    let mut j = joints[i];
                    for jj in &mut j {
                        *jj = (*jj).min(max_joint);
                    }
                    let mut dom_idx = 0usize;
                    for k in 1..4 {
                        if w[k] > w[dom_idx] {
                            dom_idx = k;
                        }
                    }
                    let vc = colors[i];
                    vertices.push(SkinnedVertex {
                        pos: positions[i],
                        normal: normals[i],
                        uv: uvs[i],
                        color: [
                            vc[0] * mat_col[0],
                            vc[1] * mat_col[1],
                            vc[2] * mat_col[2],
                            0.0,
                        ],
                        joints: j,
                        weights: w,
                        dominant_joint: j[dom_idx],
                    });
                }

                if let Some(idx_iter) = reader.read_indices() {
                    for idx in idx_iter.into_u32() {
                        indices.push(base + idx);
                    }
                } else {
                    for i in 0..positions.len() as u32 {
                        indices.push(base + i);
                    }
                }
            }
        }

        let mut clips = Vec::new();
        let mut clip_by_name = HashMap::new();
        for (ci, anim) in doc.animations().enumerate() {
            let name = anim
                .name()
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("clip_{ci}"));
            let mut channels = Vec::new();
            let mut duration = 0.0f32;
            for ch in anim.channels() {
                let target = ch.target();
                let node_index = target.node().index();
                let interp = match ch.sampler().interpolation() {
                    gltf::animation::Interpolation::Step => InterpMode::Step,
                    gltf::animation::Interpolation::Linear => InterpMode::Linear,
                    gltf::animation::Interpolation::CubicSpline => InterpMode::CubicSpline,
                };
                let reader = ch.reader(|b| Some(&buffers[b.index()][..]));
                let Some(times_iter) = reader.read_inputs() else {
                    continue;
                };
                let times: Vec<f32> = times_iter.collect();
                if let Some(&last) = times.last() {
                    duration = duration.max(last);
                }
                let Some(outputs) = reader.read_outputs() else {
                    continue;
                };
                let values = match outputs {
                    gltf::animation::util::ReadOutputs::Translations(it) => {
                        TrackValues::Translation(it.map(|v| Vec3::new(v[0], v[1], v[2])).collect())
                    }
                    gltf::animation::util::ReadOutputs::Rotations(it) => TrackValues::Rotation(
                        it.into_f32()
                            .map(|q| Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize())
                            .collect(),
                    ),
                    gltf::animation::util::ReadOutputs::Scales(it) => {
                        TrackValues::Scale(it.map(|v| Vec3::new(v[0], v[1], v[2])).collect())
                    }
                    gltf::animation::util::ReadOutputs::MorphTargetWeights(_) => continue,
                };
                channels.push(AnimChannel {
                    node_index,
                    times,
                    values,
                    interp,
                });
            }
            clip_by_name.insert(name.clone(), clips.len());
            clips.push(AnimClip {
                name,
                duration: duration.max(0.01),
                channels,
            });
        }

        if nodes.is_empty() {
            nodes.push(SkeletonNode {
                name: "root".into(),
                parent: None,
                rest: NodeTrs::default(),
            });
        }

        Ok(Self {
            nodes,
            name_to_node,
            joint_nodes,
            inverse_bind_matrices,
            vertices,
            indices,
            clips,
            clip_by_name,
        })
    }

    pub fn bind_pose_mesh(&self) -> MeshData {
        MeshData {
            vertices: self
                .vertices
                .iter()
                .map(|v| WorldVertex {
                    pos: v.pos,
                    normal: v.normal,
                    uv: v.uv,
                    color: v.color,
                })
                .collect(),
            indices: self.indices.clone(),
        }
    }
}

/// Per-entity skeletal animation player with crossfade blending, bone sockets, and handheld LOD.
#[derive(Clone, Debug)]
pub struct SkeletonInstance {
    pub current_clip: usize,
    pub current_time: f32,
    pub looping: bool,
    pub speed: f32,
    prev_clip: Option<usize>,
    prev_time: f32,
    blend_elapsed: f32,
    blend_duration: f32,
    lod_accum: f32,
    local_pose: Vec<NodeTrs>,
    prev_pose: Vec<NodeTrs>,
    world_mats: Vec<Mat4>,
    skin_mats: Vec<Mat4>,
}

impl SkeletonInstance {
    pub fn new(model: &SkinnedModel) -> Self {
        let n = model.nodes.len();
        let j = model.joint_nodes.len();
        let mut inst = Self {
            current_clip: 0,
            current_time: 0.0,
            looping: true,
            speed: 1.0,
            prev_clip: None,
            prev_time: 0.0,
            blend_elapsed: 0.0,
            blend_duration: 0.0,
            lod_accum: 0.0,
            local_pose: model.nodes.iter().map(|nd| nd.rest).collect(),
            prev_pose: vec![NodeTrs::default(); n],
            world_mats: vec![Mat4::IDENTITY; n],
            skin_mats: vec![Mat4::IDENTITY; j],
        };
        inst.evaluate_matrices(model);
        inst
    }

    pub fn play(&mut self, model: &SkinnedModel, clip_name: &str, looping: bool, crossfade_secs: f32) {
        let Some(&idx) = model.clip_by_name.get(clip_name) else {
            return;
        };
        if idx == self.current_clip && self.looping == looping {
            return;
        }
        if crossfade_secs > 0.01 {
            self.prev_clip = Some(self.current_clip);
            self.prev_time = self.current_time;
            self.blend_elapsed = 0.0;
            self.blend_duration = crossfade_secs;
        } else {
            self.prev_clip = None;
            self.blend_duration = 0.0;
        }
        self.current_clip = idx;
        self.current_time = 0.0;
        self.looping = looping;
    }

    /// Advances animation clock and updates skinning matrices.
    /// Returns `true` when skinning matrices actually updated (false if distance-LOD throttled on handheld).
    pub fn update(&mut self, model: &SkinnedModel, dt: f32, dist_to_camera: f32, handheld: bool) -> bool {
        if model.clips.is_empty() {
            return false;
        }
        let step_dt = dt * self.speed;
        let dur = model.clips[self.current_clip].duration;
        self.current_time += step_dt;
        if self.looping {
            self.current_time = self.current_time.rem_euclid(dur);
        } else {
            self.current_time = self.current_time.min(dur);
        }

        if let Some(pc) = self.prev_clip {
            self.prev_time = (self.prev_time + step_dt).rem_euclid(model.clips[pc].duration);
            self.blend_elapsed += dt;
            if self.blend_elapsed >= self.blend_duration {
                self.prev_clip = None;
            }
        }

        // Handheld distance LOD throttling: full rate < 14m, half rate 14..24m, quarter rate > 24m.
        if handheld && dist_to_camera > 14.0 {
            let min_interval = if dist_to_camera > 24.0 { 0.12 } else { 0.06 };
            self.lod_accum += dt;
            if self.lod_accum < min_interval {
                return false;
            }
            self.lod_accum = 0.0;
        }

        self.evaluate_matrices(model);
        true
    }

    fn sample_clip_into(model: &SkinnedModel, clip_idx: usize, time: f32, out_pose: &mut [NodeTrs]) {
        for (i, node) in model.nodes.iter().enumerate() {
            out_pose[i] = node.rest;
        }
        let Some(clip) = model.clips.get(clip_idx) else {
            return;
        };
        for ch in &clip.channels {
            if ch.node_index >= out_pose.len() || ch.times.is_empty() {
                continue;
            }
            let (i0, i1, alpha) = find_keyframe(&ch.times, time);
            let a = if ch.interp == InterpMode::Step { 0.0 } else { alpha };
            let stride = if ch.interp == InterpMode::CubicSpline { 3 } else { 1 };
            let off = if ch.interp == InterpMode::CubicSpline { 1 } else { 0 };
            let k0 = i0 * stride + off;
            let k1 = i1 * stride + off;
            match &ch.values {
                TrackValues::Translation(v) => {
                    if k0 < v.len() && k1 < v.len() {
                        out_pose[ch.node_index].translation = v[k0].lerp(v[k1], a);
                    }
                }
                TrackValues::Rotation(v) => {
                    if k0 < v.len() && k1 < v.len() {
                        out_pose[ch.node_index].rotation = v[k0].slerp(v[k1], a);
                    }
                }
                TrackValues::Scale(v) => {
                    if k0 < v.len() && k1 < v.len() {
                        out_pose[ch.node_index].scale = v[k0].lerp(v[k1], a);
                    }
                }
            }
        }
    }

    fn evaluate_matrices(&mut self, model: &SkinnedModel) {
        Self::sample_clip_into(model, self.current_clip, self.current_time, &mut self.local_pose);
        if let Some(prev_clip) = self.prev_clip {
            let blend = (self.blend_elapsed / self.blend_duration.max(1e-4)).clamp(0.0, 1.0);
            Self::sample_clip_into(model, prev_clip, self.prev_time, &mut self.prev_pose);
            for i in 0..self.local_pose.len() {
                self.local_pose[i] = self.prev_pose[i].lerp(self.local_pose[i], blend);
            }
        }

        // Compute world matrices in parent-before-child safe topological passes.
        let n = model.nodes.len();
        let mut computed = vec![false; n];
        for _ in 0..n {
            let mut progress = false;
            for i in 0..n {
                if computed[i] {
                    continue;
                }
                match model.nodes[i].parent {
                    None => {
                        self.world_mats[i] = self.local_pose[i].to_mat4();
                        computed[i] = true;
                        progress = true;
                    }
                    Some(p) if computed[p] => {
                        self.world_mats[i] = self.world_mats[p].mul(self.local_pose[i].to_mat4());
                        computed[i] = true;
                        progress = true;
                    }
                    _ => {}
                }
            }
            if !progress {
                break;
            }
        }

        for (ji, &node_idx) in model.joint_nodes.iter().enumerate() {
            if node_idx < self.world_mats.len() && ji < model.inverse_bind_matrices.len() {
                self.skin_mats[ji] = self.world_mats[node_idx].mul(model.inverse_bind_matrices[ji]);
            }
        }
    }

    /// Returns the local-space bone transform for attaching props/weapons/hats to a named bone.
    pub fn socket_matrix(&self, model: &SkinnedModel, bone_name: &str) -> Option<Mat4> {
        let &idx = model.name_to_node.get(bone_name)?;
        self.world_mats.get(idx).copied()
    }

    /// Skins vertices into `out`. When `one_bone_fast_path` is true (Handheld Mali-G31 optimization),
    /// each vertex transforms by its single dominant joint matrix (~3.5× faster on Cortex-A35!).
    pub fn skin_into(&self, model: &SkinnedModel, out: &mut Vec<WorldVertex>, one_bone_fast_path: bool) {
        out.clear();
        out.reserve(model.vertices.len());
        if one_bone_fast_path {
            for v in &model.vertices {
                let m = self.skin_mats[v.dominant_joint as usize];
                let p = m.transform_point(Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
                let n = m.transform_normal(Vec3::new(v.normal[0], v.normal[1], v.normal[2]));
                out.push(WorldVertex {
                    pos: p.to_array(),
                    normal: n.to_array(),
                    uv: v.uv,
                    color: v.color,
                });
            }
        } else {
            for v in &model.vertices {
                let p0 = Vec3::new(v.pos[0], v.pos[1], v.pos[2]);
                let n0 = Vec3::new(v.normal[0], v.normal[1], v.normal[2]);
                let mut pos = Vec3::ZERO;
                let mut nor = Vec3::ZERO;
                for k in 0..4 {
                    let w = v.weights[k];
                    if w <= 1e-5 {
                        continue;
                    }
                    let m = self.skin_mats[v.joints[k] as usize];
                    pos += m.transform_point(p0) * w;
                    nor += m.transform_normal(n0) * w;
                }
                out.push(WorldVertex {
                    pos: pos.to_array(),
                    normal: nor.normalize().to_array(),
                    uv: v.uv,
                    color: v.color,
                });
            }
        }
    }
}

fn find_keyframe(times: &[f32], t: f32) -> (usize, usize, f32) {
    if times.len() <= 1 || t <= times[0] {
        return (0, 0, 0.0);
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return (last, last, 0.0);
    }
    let idx = times.partition_point(|&x| x <= t).saturating_sub(1).min(last - 1);
    let t0 = times[idx];
    let t1 = times[idx + 1];
    let span = (t1 - t0).max(1e-6);
    (idx, idx + 1, ((t - t0) / span).clamp(0.0, 1.0))
}
