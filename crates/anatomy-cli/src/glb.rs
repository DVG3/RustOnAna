//! Minimal GLB 2.0 writer for anatomy packs.
//!
//! Layout: every structure becomes one named node + one mesh whose primitives
//! are the material submeshes. All primitives of a mesh share the same
//! POSITION / NORMAL accessors so loaders can cache the vertex block.

use anatomy_core::MaterialDef;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;

pub struct GlbBuilder {
    bin: Vec<u8>,
    buffer_views: Vec<Value>,
    accessors: Vec<Value>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
    pub triangles: usize,
    pub vertices: usize,
}

impl GlbBuilder {
    pub fn new() -> Self {
        Self {
            bin: Vec::new(),
            buffer_views: Vec::new(),
            accessors: Vec::new(),
            meshes: Vec::new(),
            nodes: Vec::new(),
            triangles: 0,
            vertices: 0,
        }
    }

    fn append_view(&mut self, data: &[u8], target: u32) -> (usize, usize) {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(data);
        let idx = self.buffer_views.len();
        self.buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": data.len(),
            "target": target,
        }));
        (idx, offset)
    }

    /// Add one structure mesh. `verts` are `[px,py,pz,nx,ny,nz]`; `prims` are
    /// `(material_slot, indices)` pairs indexing into `verts`.
    pub fn add_structure(&mut self, slug: &str, verts: &[[f32; 6]], prims: &[(u16, Vec<u32>)]) {
        if verts.is_empty() || prims.is_empty() {
            return;
        }
        let n = verts.len();
        let mut pos = Vec::with_capacity(n * 3);
        let mut nor = Vec::with_capacity(n * 3);
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in verts {
            for k in 0..3 {
                pos.push(v[k]);
                nor.push(v[3 + k]);
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
        let pos_bytes: Vec<u8> = pos.iter().flat_map(|f| f.to_le_bytes()).collect();
        let nor_bytes: Vec<u8> = nor.iter().flat_map(|f| f.to_le_bytes()).collect();
        let (pos_bv, _) = self.append_view(&pos_bytes, 34962);
        let (nor_bv, _) = self.append_view(&nor_bytes, 34962);

        let pos_acc = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126,
            "count": n,
            "type": "VEC3",
            "min": min,
            "max": max,
        }));
        let nor_acc = self.accessors.len();
        self.accessors.push(json!({
            "bufferView": nor_bv,
            "componentType": 5126,
            "count": n,
            "type": "VEC3",
        }));

        // Concatenate all indices of the structure into one buffer view.
        let mut all_idx: Vec<u32> = Vec::new();
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        for (_, idx) in prims {
            let start = all_idx.len();
            all_idx.extend_from_slice(idx);
            ranges.push((start, idx.len()));
        }
        let idx_bytes: Vec<u8> = all_idx.iter().flat_map(|i| i.to_le_bytes()).collect();
        let (idx_bv, _) = self.append_view(&idx_bytes, 34963);

        let mut primitives = Vec::with_capacity(prims.len());
        for ((slot, _), (start, count)) in prims.iter().zip(ranges.iter()) {
            if *count == 0 {
                continue;
            }
            let acc = self.accessors.len();
            self.accessors.push(json!({
                "bufferView": idx_bv,
                "byteOffset": start * 4,
                "componentType": 5125,
                "count": count,
                "type": "SCALAR",
            }));
            primitives.push(json!({
                "attributes": { "POSITION": pos_acc, "NORMAL": nor_acc },
                "indices": acc,
                "material": slot,
                "mode": 4,
            }));
            self.triangles += count / 3;
        }
        self.vertices += n;

        let mesh_idx = self.meshes.len();
        self.meshes.push(json!({ "name": slug, "primitives": primitives }));
        self.nodes.push(json!({ "name": slug, "mesh": mesh_idx }));
    }

    pub fn write(&mut self, path: &Path, materials: &[MaterialDef]) -> Result<()> {
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        let mats: Vec<Value> = materials
            .iter()
            .map(|m| {
                json!({
                    "name": m.name,
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [m.base_color[0], m.base_color[1], m.base_color[2], 1.0],
                        "metallicFactor": m.metallic,
                        "roughnessFactor": m.roughness,
                    },
                    "alphaMode": m.alpha_mode,
                    "doubleSided": m.double_sided,
                })
            })
            .collect();
        let node_ids: Vec<usize> = (0..self.nodes.len()).collect();
        let doc = json!({
            "asset": { "version": "2.0", "generator": "anatomy-cli" },
            "scene": 0,
            "scenes": [{ "nodes": node_ids }],
            "nodes": self.nodes,
            "meshes": self.meshes,
            "materials": mats,
            "accessors": self.accessors,
            "bufferViews": self.buffer_views,
            "buffers": [{ "byteLength": self.bin.len() }],
        });
        let mut json_bytes = serde_json::to_vec(&doc)?;
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let bin_len = self.bin.len();
        let total = 12 + 8 + json_bytes.len() + 8 + bin_len;

        let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
        file.write_all(&0x4654_6C67u32.to_le_bytes())?; // "glTF"
        file.write_all(&2u32.to_le_bytes())?;
        file.write_all(&(total as u32).to_le_bytes())?;
        // JSON chunk
        file.write_all(&(json_bytes.len() as u32).to_le_bytes())?;
        file.write_all(&0x4E4F_534Au32.to_le_bytes())?; // "JSON"
        file.write_all(&json_bytes)?;
        // BIN chunk
        file.write_all(&(bin_len as u32).to_le_bytes())?;
        file.write_all(&0x004E_4942u32.to_le_bytes())?; // "BIN\0"
        file.write_all(&self.bin)?;
        file.flush()?;
        if total > u32::MAX as usize {
            bail!("GLB exceeds 4 GiB limit");
        }
        Ok(())
    }
}
