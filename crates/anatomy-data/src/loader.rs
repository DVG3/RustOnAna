//! Pack loader: anatomy.json (+ vi overlay) and model.glb into GPU-ready buffers.

use crate::i18n::ViNames;
use crate::{LoadedPack, PrimDef, StructureMesh, Vertex};
use anatomy_core::Anatomy;
use anyhow::{Context, Result, anyhow};
use std::collections::HashMap;
use std::path::Path;

/// Load only the metadata (fast, no geometry).
pub fn load_anatomy(dir: &Path) -> Result<Anatomy> {
    let text = std::fs::read_to_string(dir.join("anatomy.json"))
        .with_context(|| format!("reading {}/anatomy.json", dir.display()))?;
    let mut anatomy: Anatomy = serde_json::from_str(&text).context("parsing anatomy.json")?;
    let vi_path = dir.join("i18n").join("vi.json");
    if vi_path.exists() {
        let vi = ViNames::load(&vi_path)?;
        crate::i18n::apply_vi(&mut anatomy, &vi);
    }
    Ok(anatomy)
}

/// Load a full pack: metadata + geometry.
pub fn load_pack(dir: &Path) -> Result<LoadedPack> {
    let anatomy = load_anatomy(dir)?;
    let glb_path = dir.join("model.glb");
    let (doc, buffers, _images) = gltf::import(&glb_path)
        .with_context(|| format!("importing {}", glb_path.display()))?;

    let nodes: Vec<gltf::Node> = doc.nodes().collect();
    let mut node_by_name: HashMap<String, usize> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if let Some(name) = n.name() {
            node_by_name.insert(name.to_string(), i);
        }
    }

    let mat_slot_by_name: HashMap<&str, u16> = anatomy
        .materials
        .iter()
        .enumerate()
        .map(|(i, m)| (m.name.as_str(), i as u16))
        .collect();

    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut meshes: Vec<StructureMesh> = Vec::with_capacity(anatomy.structures.len());
    let mut missing_meshes = 0usize;

    for s in &anatomy.structures {
        let mut sm = StructureMesh {
            vertex_start: vertices.len() as u32,
            ..Default::default()
        };
        let sm_index_start = indices.len() as u32;
        let Some(&ni) = node_by_name.get(&s.slug) else {
            missing_meshes += 1;
            meshes.push(sm);
            continue;
        };
        let Some(mesh) = nodes[ni].mesh() else {
            missing_meshes += 1;
            meshes.push(sm);
            continue;
        };

        // Cache vertex ranges per POSITION accessor so primitives sharing one
        // accessor don't duplicate the vertex data.
        let mut acc_cache: HashMap<usize, u32> = HashMap::new();
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let mat_name = prim.material().name().unwrap_or("");
            let slot = mat_slot_by_name.get(mat_name).copied().unwrap_or(0);

            let pos_acc = prim
                .attributes()
                .find(|(sem, _)| *sem == gltf::Semantic::Positions)
                .map(|(_, a)| a.index());

            let base = if let Some(b) = pos_acc.and_then(|k| acc_cache.get(&k).copied()) {
                b
            } else {
                let positions: Vec<[f32; 3]> = reader
                    .read_positions()
                    .ok_or_else(|| anyhow!("primitives without POSITION in '{}'", s.slug))?
                    .collect();
                let normals: Vec<[f32; 3]> = match reader.read_normals() {
                    Some(n) => n.collect(),
                    None => vec![[0.0, 1.0, 0.0]; positions.len()],
                };
                if normals.len() != positions.len() {
                    return Err(anyhow!("normal count mismatch in '{}'", s.slug));
                }
                let base = vertices.len() as u32;
                vertices.extend(
                    positions
                        .iter()
                        .zip(normals.iter())
                        .map(|(p, n)| Vertex { pos: *p, normal: *n }),
                );
                if let Some(k) = pos_acc {
                    acc_cache.insert(k, base);
                }
                base
            };

            let prim_indices: Vec<u32> = reader
                .read_indices()
                .ok_or_else(|| anyhow!("primitive without indices in '{}'", s.slug))?
                .into_u32()
                .collect();
            let idx_start = indices.len() as u32;
            indices.extend(prim_indices.iter().map(|i| i.wrapping_add(base)));
            sm.primitives.push(PrimDef {
                material_slot: slot,
                index_start: idx_start,
                index_count: prim_indices.len() as u32,
            });
        }
        sm.vertex_count = vertices.len() as u32 - sm.vertex_start;
        sm.index_start = sm_index_start;
        sm.index_count = indices.len() as u32 - sm_index_start;
        sm.triangle_count = sm.index_count / 3;
        meshes.push(sm);
    }

    log::info!(
        "pack '{}' loaded: {} structures ({} missing meshes), {} vertices, {} triangles",
        anatomy.pack_id,
        anatomy.structures.len(),
        missing_meshes,
        vertices.len(),
        indices.len() / 3
    );

    Ok(LoadedPack {
        anatomy,
        vertices,
        indices,
        meshes,
        root_dir: dir.to_path_buf(),
    })
}
