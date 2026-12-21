//! Spec-compliant glTF 2.0 binary (`.glb`) procedural rigged & animated creature generator.
//!
//! Produces a real skinned 4-bone island fox companion (`root`, `body`, `head`, `tail`) with
//! `JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`, and 3 named animation clips (`Idle`, `Walk`, `Hop`)
//! plus `"head"` and `"tail"` bone sockets — proving end-to-end glTF skeletal skinning live on V30!

use gizbox_core::{Mat4, Vec3};

fn push_box(
    pos: &mut Vec<[f32; 3]>,
    nor: &mut Vec<[f32; 3]>,
    uv: &mut Vec<[f32; 2]>,
    col: &mut Vec<[f32; 4]>,
    jnt: &mut Vec<[u8; 4]>,
    wgt: &mut Vec<[f32; 4]>,
    idx: &mut Vec<u16>,
    center: Vec3,
    half: Vec3,
    color: [f32; 4],
    joint: u8,
) {
    let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
        ([0.0, 0.0, 1.0], [[-1.0, -1.0, 1.0], [1.0, -1.0, 1.0], [1.0, 1.0, 1.0], [-1.0, 1.0, 1.0]]),
        ([0.0, 0.0, -1.0], [[1.0, -1.0, -1.0], [-1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [1.0, 1.0, -1.0]]),
        ([1.0, 0.0, 0.0], [[1.0, -1.0, 1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [1.0, 1.0, 1.0]]),
        ([-1.0, 0.0, 0.0], [[-1.0, -1.0, -1.0], [-1.0, -1.0, 1.0], [-1.0, 1.0, 1.0], [-1.0, 1.0, -1.0]]),
        ([0.0, 1.0, 0.0], [[-1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0]]),
        ([0.0, -1.0, 0.0], [[-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, -1.0, 1.0]]),
    ];
    let fuv = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    for (n, corners) in faces {
        let base = pos.len() as u16;
        for (k, c) in corners.iter().enumerate() {
            pos.push([
                center.x + c[0] * half.x,
                center.y + c[1] * half.y,
                center.z + c[2] * half.z,
            ]);
            nor.push(n);
            uv.push(fuv[k]);
            col.push(color);
            jnt.push([joint, 0, 0, 0]);
            wgt.push([1.0, 0.0, 0.0, 0.0]);
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Builds a valid GLB 2.0 binary of an animated 4-bone tropical island fox companion
/// with joints `[0: root, 1: body, 2: head, 3: tail]` and clips `Idle`, `Walk`, `Hop`.
pub fn generate_island_fox_glb() -> Vec<u8> {
    let mut pos = Vec::new();
    let mut nor = Vec::new();
    let mut uv = Vec::new();
    let mut col = Vec::new();
    let mut jnt = Vec::new();
    let mut wgt = Vec::new();
    let mut idx = Vec::new();

    let fur = [0.88, 0.46, 0.18, 1.0];
    let belly = [0.96, 0.90, 0.80, 1.0];
    let ear_dark = [0.22, 0.14, 0.10, 1.0];
    let tail_tip = [0.98, 0.96, 0.92, 1.0];

    // Joint 1: Body + legs
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.0, 0.34, 0.0), Vec3::new(0.16, 0.13, 0.28), fur, 1);
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.0, 0.24, 0.02), Vec3::new(0.12, 0.05, 0.22), belly, 1);
    for &(lx, lz) in &[(-0.10, 0.17), (0.10, 0.17), (-0.10, -0.17), (0.10, -0.17)] {
        push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(lx, 0.12, lz), Vec3::new(0.045, 0.12, 0.045), ear_dark, 1);
    }
    // Joint 2: Head + snout + twin ears (rest origin at (0, 0.44, 0.26))
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.0, 0.48, 0.32), Vec3::new(0.13, 0.11, 0.13), fur, 2);
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.0, 0.44, 0.47), Vec3::new(0.065, 0.05, 0.08), belly, 2);
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.0, 0.45, 0.55), Vec3::new(0.025, 0.025, 0.02), ear_dark, 2);
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(-0.08, 0.62, 0.30), Vec3::new(0.04, 0.08, 0.03), ear_dark, 2);
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.08, 0.62, 0.30), Vec3::new(0.04, 0.08, 0.03), ear_dark, 2);
    // Joint 3: Fluffy wagging tail (rest origin at (0, 0.36, -0.26))
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.0, 0.40, -0.44), Vec3::new(0.085, 0.085, 0.18), fur, 3);
    push_box(&mut pos, &mut nor, &mut uv, &mut col, &mut jnt, &mut wgt, &mut idx, Vec3::new(0.0, 0.43, -0.60), Vec3::new(0.065, 0.065, 0.09), tail_tip, 3);

    // Compute bounds for POSITION accessor
    let mut pmin = [f32::INFINITY; 3];
    let mut pmax = [f32::NEG_INFINITY; 3];
    for p in &pos {
        for k in 0..3 {
            pmin[k] = pmin[k].min(p[k]);
            pmax[k] = pmax[k].max(p[k]);
        }
    }

    // Build binary buffer (4-byte aligned segments)
    let mut bin: Vec<u8> = Vec::new();
    let align4 = |b: &mut Vec<u8>| {
        while b.len() % 4 != 0 {
            b.push(0);
        }
    };
    let push_f32s = |b: &mut Vec<u8>, vals: &[f32]| -> (usize, usize) {
        align4(b);
        let off = b.len();
        for &v in vals {
            b.extend_from_slice(&v.to_le_bytes());
        }
        (off, b.len() - off)
    };

    let pos_flat: Vec<f32> = pos.iter().flat_map(|v| *v).collect();
    let nor_flat: Vec<f32> = nor.iter().flat_map(|v| *v).collect();
    let uv_flat: Vec<f32> = uv.iter().flat_map(|v| *v).collect();
    let col_flat: Vec<f32> = col.iter().flat_map(|v| *v).collect();
    let wgt_flat: Vec<f32> = wgt.iter().flat_map(|v| *v).collect();

    let (off_pos, len_pos) = push_f32s(&mut bin, &pos_flat);
    let (off_nor, len_nor) = push_f32s(&mut bin, &nor_flat);
    let (off_uv, len_uv) = push_f32s(&mut bin, &uv_flat);
    let (off_col, len_col) = push_f32s(&mut bin, &col_flat);

    align4(&mut bin);
    let off_jnt = bin.len();
    for j in &jnt {
        bin.extend_from_slice(j);
    }
    let len_jnt = bin.len() - off_jnt;

    let (off_wgt, len_wgt) = push_f32s(&mut bin, &wgt_flat);

    align4(&mut bin);
    let off_idx = bin.len();
    for &i in &idx {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let len_idx = bin.len() - off_idx;

    // Inverse bind matrices for joints: 0=root(0,0,0), 1=body(0,0,0), 2=head(0,0.44,0.26), 3=tail(0,0.36,-0.26)
    let ibms = [
        Mat4::IDENTITY,
        Mat4::IDENTITY,
        Mat4::translation(Vec3::new(0.0, -0.44, -0.26)),
        Mat4::translation(Vec3::new(0.0, -0.36, 0.26)),
    ];
    let ibm_flat: Vec<f32> = ibms.iter().flat_map(|m| m.cols.iter().flat_map(|c| *c)).collect();
    let (off_ibm, len_ibm) = push_f32s(&mut bin, &ibm_flat);

    // Animation keyframes (t = 0.0, 0.3, 0.6, 0.9, 1.2)
    let times_idle = [0.0f32, 0.4, 0.8, 1.2];
    let (off_t_idle, len_t_idle) = push_f32s(&mut bin, &times_idle);
    let tail_idle_q: Vec<f32> = [0.22f32, -0.22, 0.22, 0.22]
        .iter()
        .flat_map(|&a| {
            let q = gizbox_core::Quat::from_rotation_y(a);
            [q.x, q.y, q.z, q.w]
        })
        .collect();
    let (off_tail_idle, len_tail_idle) = push_f32s(&mut bin, &tail_idle_q);
    let head_idle_q: Vec<f32> = [0.0f32, 0.14, -0.12, 0.0]
        .iter()
        .flat_map(|&a| {
            let q = gizbox_core::Quat::from_rotation_y(a);
            [q.x, q.y, q.z, q.w]
        })
        .collect();
    let (off_head_idle, len_head_idle) = push_f32s(&mut bin, &head_idle_q);

    // Walk clip: brisk body bob + vigorous tail wag (duration 0.6s)
    let times_walk = [0.0f32, 0.15, 0.30, 0.45, 0.60];
    let (off_t_walk, len_t_walk) = push_f32s(&mut bin, &times_walk);
    let body_walk_t: Vec<f32> = [0.0f32, 0.07, 0.0, 0.07, 0.0]
        .iter()
        .flat_map(|&y| [0.0, y, 0.0])
        .collect();
    let (off_body_walk, len_body_walk) = push_f32s(&mut bin, &body_walk_t);
    let tail_walk_q: Vec<f32> = [-0.42f32, 0.42, -0.42, 0.42, -0.42]
        .iter()
        .flat_map(|&a| {
            let q = gizbox_core::Quat::from_rotation_y(a);
            [q.x, q.y, q.z, q.w]
        })
        .collect();
    let (off_tail_walk, len_tail_walk) = push_f32s(&mut bin, &tail_walk_q);

    // Hop clip: joyful bounce (duration 0.5s)
    let times_hop = [0.0f32, 0.20, 0.50];
    let (off_t_hop, len_t_hop) = push_f32s(&mut bin, &times_hop);
    let body_hop_t = [0.0f32, 0.0, 0.0, 0.0, 0.28, 0.0, 0.0, 0.0, 0.0];
    let (off_body_hop, len_body_hop) = push_f32s(&mut bin, &body_hop_t);

    align4(&mut bin);
    let vcount = pos.len();
    let icount = idx.len();

    let json = format!(
        r#"{{
  "asset":{{"version":"2.0","generator":"runtime-gizbox"}},
  "scene":0,
  "scenes":[{{"nodes":[0,4]}}],
  "nodes":[
    {{"name":"root","children":[1]}},
    {{"name":"body","children":[2,3]}},
    {{"name":"head","translation":[0.0,0.44,0.26]}},
    {{"name":"tail","translation":[0.0,0.36,-0.26]}},
    {{"name":"fox_mesh","mesh":0,"skin":0}}
  ],
  "skins":[{{"joints":[0,1,2,3],"inverseBindMatrices":7}}],
  "materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[1.0,1.0,1.0,1.0],"metallicFactor":0.0,"roughnessFactor":0.85}}}}],
  "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2,"COLOR_0":3,"JOINTS_0":4,"WEIGHTS_0":5}},"indices":6,"material":0}}]}}],
  "animations":[
    {{"name":"Idle","channels":[{{"sampler":0,"target":{{"node":3,"path":"rotation"}}}},{{"sampler":1,"target":{{"node":2,"path":"rotation"}}}}],"samplers":[{{"input":8,"interpolation":"LINEAR","output":9}},{{"input":8,"interpolation":"LINEAR","output":10}}]}},
    {{"name":"Walk","channels":[{{"sampler":0,"target":{{"node":1,"path":"translation"}}}},{{"sampler":1,"target":{{"node":3,"path":"rotation"}}}}],"samplers":[{{"input":11,"interpolation":"LINEAR","output":12}},{{"input":11,"interpolation":"LINEAR","output":13}}]}},
    {{"name":"Hop","channels":[{{"sampler":0,"target":{{"node":1,"path":"translation"}}}}],"samplers":[{{"input":14,"interpolation":"LINEAR","output":15}}]}}
  ],
  "buffers":[{{"byteLength":{blen}}}],
  "bufferViews":[
    {{"buffer":0,"byteOffset":{off_pos},"byteLength":{len_pos}}},
    {{"buffer":0,"byteOffset":{off_nor},"byteLength":{len_nor}}},
    {{"buffer":0,"byteOffset":{off_uv},"byteLength":{len_uv}}},
    {{"buffer":0,"byteOffset":{off_col},"byteLength":{len_col}}},
    {{"buffer":0,"byteOffset":{off_jnt},"byteLength":{len_jnt}}},
    {{"buffer":0,"byteOffset":{off_wgt},"byteLength":{len_wgt}}},
    {{"buffer":0,"byteOffset":{off_idx},"byteLength":{len_idx}}},
    {{"buffer":0,"byteOffset":{off_ibm},"byteLength":{len_ibm}}},
    {{"buffer":0,"byteOffset":{off_t_idle},"byteLength":{len_t_idle}}},
    {{"buffer":0,"byteOffset":{off_tail_idle},"byteLength":{len_tail_idle}}},
    {{"buffer":0,"byteOffset":{off_head_idle},"byteLength":{len_head_idle}}},
    {{"buffer":0,"byteOffset":{off_t_walk},"byteLength":{len_t_walk}}},
    {{"buffer":0,"byteOffset":{off_body_walk},"byteLength":{len_body_walk}}},
    {{"buffer":0,"byteOffset":{off_tail_walk},"byteLength":{len_tail_walk}}},
    {{"buffer":0,"byteOffset":{off_t_hop},"byteLength":{len_t_hop}}},
    {{"buffer":0,"byteOffset":{off_body_hop},"byteLength":{len_body_hop}}}
  ],
  "accessors":[
    {{"bufferView":0,"componentType":5126,"count":{vcount},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},
    {{"bufferView":1,"componentType":5126,"count":{vcount},"type":"VEC3"}},
    {{"bufferView":2,"componentType":5126,"count":{vcount},"type":"VEC2"}},
    {{"bufferView":3,"componentType":5126,"count":{vcount},"type":"VEC4"}},
    {{"bufferView":4,"componentType":5121,"count":{vcount},"type":"VEC4"}},
    {{"bufferView":5,"componentType":5126,"count":{vcount},"type":"VEC4"}},
    {{"bufferView":6,"componentType":5123,"count":{icount},"type":"SCALAR"}},
    {{"bufferView":7,"componentType":5126,"count":4,"type":"MAT4"}},
    {{"bufferView":8,"componentType":5126,"count":4,"type":"SCALAR","min":[0.0],"max":[1.2]}},
    {{"bufferView":9,"componentType":5126,"count":4,"type":"VEC4"}},
    {{"bufferView":10,"componentType":5126,"count":4,"type":"VEC4"}},
    {{"bufferView":11,"componentType":5126,"count":5,"type":"SCALAR","min":[0.0],"max":[0.6]}},
    {{"bufferView":12,"componentType":5126,"count":5,"type":"VEC3"}},
    {{"bufferView":13,"componentType":5126,"count":5,"type":"VEC4"}},
    {{"bufferView":14,"componentType":5126,"count":3,"type":"SCALAR","min":[0.0],"max":[0.5]}},
    {{"bufferView":15,"componentType":5126,"count":3,"type":"VEC3"}}
  ]
}}"#,
        pmin[0],
        pmin[1],
        pmin[2],
        pmax[0],
        pmax[1],
        pmax[2],
        blen = bin.len()
    );

    let mut json_bytes = json.into_bytes();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // JSON
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E4942u32.to_le_bytes()); // BIN
    out.extend_from_slice(&bin);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::{SkeletonInstance, SkinnedModel};

    #[test]
    fn roundtrips_generated_glb_with_skin_clips_and_sockets() {
        let glb = generate_island_fox_glb();
        let model = SkinnedModel::from_glb_bytes(&glb).expect("must parse GLB");
        assert_eq!(model.joint_nodes.len(), 4);
        assert!(model.clip_by_name.contains_key("Idle"));
        assert!(model.clip_by_name.contains_key("Walk"));
        assert!(model.clip_by_name.contains_key("Hop"));

        let mut inst = SkeletonInstance::new(&model);
        inst.play(&model, "Walk", true, 0.15);
        assert!(inst.update(&model, 0.15, 6.0, false));

        // Verify named bone socket moves during Walk
        let head_mat = inst.socket_matrix(&model, "head").expect("head socket");
        assert!(head_mat.cols[3][1] > 0.44);

        // Verify both 4-bone and handheld 1-bone fast skinning produce matching vertex counts
        let mut verts_full = Vec::new();
        let mut verts_lite = Vec::new();
        inst.skin_into(&model, &mut verts_full, false);
        inst.skin_into(&model, &mut verts_lite, true);
        assert_eq!(verts_full.len(), model.vertices.len());
        assert_eq!(verts_lite.len(), model.vertices.len());
    }
}
