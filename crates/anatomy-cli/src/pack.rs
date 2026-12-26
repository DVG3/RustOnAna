//! `pack build`: turn raw Blender export data into a runtime anatomy pack
//! (`anatomy.json`, `model.glb`, `manifest.toml`, i18n export).

use crate::glb::GlbBuilder;
use anatomy_core::{
    Anatomy, Bounds, MaterialDef, NodeKind, Note, Side, Structure, SystemInfo, TreeNode,
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

// ---------------------------------------------------------------------------
// raw input types (produced by tools/zanatomy_export/export.py)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawStructure {
    object_name: String,
    data_name: String,
    base_name: String,
    #[serde(default)]
    display_en: Option<String>,
    #[serde(default)]
    variant_marker: Option<String>,
    #[serde(default)]
    side: Option<String>,
    canonical_en: String,
    #[serde(default)]
    variant: bool,
    #[serde(default)]
    collections: Vec<String>,
    #[serde(default)]
    materials: Vec<String>,
    triangle_count: u32,
    #[serde(default)]
    submeshes: Vec<RawSubmesh>,
    bbox_min: [f32; 3],
    bbox_max: [f32; 3],
    geom_offset: u64,
    geom_bytes: u64,
    #[serde(default)]
    hidden_default: bool,
}

#[derive(Deserialize)]
struct RawSubmesh {
    index_count: u32,
}

#[derive(Deserialize)]
struct RawMaterial {
    #[serde(default = "default_color")]
    base_color: [f32; 3],
    #[serde(default = "default_rough")]
    roughness: f32,
    #[serde(default)]
    metallic: f32,
    #[serde(default = "default_alpha")]
    alpha: f32,
    #[serde(default)]
    resolved: bool,
}

fn default_color() -> [f32; 3] {
    [0.62, 0.62, 0.62]
}
fn default_rough() -> f32 {
    0.55
}
fn default_alpha() -> f32 {
    1.0
}

#[derive(Deserialize, Clone)]
struct RawTreeNode {
    name: String,
    #[serde(default)]
    english: Option<String>,
    #[serde(default)]
    parent: Option<String>,
    #[serde(default)]
    in_region_branch: bool,
    #[serde(default)]
    in_reference_branch: bool,
}

#[derive(Deserialize)]
struct RawSystem {
    number: u32,
    name: String,
    collection: String,
}

#[derive(Deserialize)]
struct RawTree {
    nodes: Vec<RawTreeNode>,
    systems: Vec<RawSystem>,
    #[serde(default)]
    bonus_collection: Option<String>,
    #[serde(default)]
    reference_root: Option<String>,
}

#[derive(Deserialize)]
struct RawNote {
    name: String,
    text: String,
}

pub struct BuildOpts {
    pub raw: std::path::PathBuf,
    pub out: std::path::PathBuf,
    pub error: f32,
    pub ratio: f32,
    pub min_tris: usize,
    pub min_target: usize,
    pub overrides: Option<std::path::PathBuf>,
}

impl Default for BuildOpts {
    fn default() -> Self {
        Self {
            raw: "assets/raw/za".into(),
            out: "assets/packs/za-anatomy".into(),
            error: 0.006,
            ratio: 0.45,
            min_tris: 400,
            min_target: 80,
            overrides: None,
        }
    }
}

// ---------------------------------------------------------------------------
// naming helpers
// ---------------------------------------------------------------------------

fn clean_space(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_name(s: &str) -> String {
    let mut t = clean_space(s.trim().trim_matches('\''));
    if let Some(pos) = t.find(": ") {
        let (head, rest) = t.split_at(pos);
        if !head.is_empty() && head.chars().all(|c| c.is_ascii_digit()) {
            t = clean_space(&rest[2..]);
        }
    }
    t.trim_matches('\'').trim().to_string()
}

fn display_clean(s: &str) -> String {
    let replaced = s.replace('*', "").replace("//", "");
    let t = clean_space(&replaced);
    t.trim().to_string()
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        } else {
            pending_dash = true;
        }
    }
    out
}

fn hash64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

// ---------------------------------------------------------------------------
// tree builder
// ---------------------------------------------------------------------------

struct TreeBuilder {
    nodes: Vec<TreeNode>,
    used_slugs: HashSet<String>,
    children_of: HashMap<String, Vec<String>>,
    raw_by_name: HashMap<String, RawTreeNode>,
    pub collection_node: HashMap<String, u32>,
    pub region_set: HashSet<String>,
    pub reference_set: HashSet<String>,
    pub system_roots: Vec<u32>,
    pub reference_root: u32,
    pub system_by_collection: HashMap<String, u16>,
    pub fallback_nodes: HashMap<u32, u32>,
    pub roots: Vec<u32>,
}

impl TreeBuilder {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            used_slugs: HashSet::new(),
            children_of: HashMap::new(),
            raw_by_name: HashMap::new(),
            collection_node: HashMap::new(),
            region_set: HashSet::new(),
            reference_set: HashSet::new(),
            system_roots: Vec::new(),
            reference_root: 0,
            system_by_collection: HashMap::new(),
            fallback_nodes: HashMap::new(),
            roots: Vec::new(),
        }
    }

    fn unique_slug(&mut self, base: &str) -> String {
        let base = if base.is_empty() { "node" } else { base };
        if !self.used_slugs.contains(base) {
            self.used_slugs.insert(base.to_string());
            return base.to_string();
        }
        let mut n = 2;
        loop {
            let cand = format!("{base}-{n}");
            if !self.used_slugs.contains(&cand) {
                self.used_slugs.insert(cand.clone());
                return cand;
            }
            n += 1;
        }
    }

    fn push_node(
        &mut self,
        name_en: String,
        kind: NodeKind,
        parent: Option<u32>,
        system_idx: Option<u16>,
        depth: u16,
    ) -> u32 {
        let slug = self.unique_slug(&slugify(&name_en));
        let id = self.nodes.len() as u32;
        self.nodes.push(TreeNode {
            slug,
            parent,
            name_en,
            name_vi: None,
            kind,
            children: Vec::new(),
            structures: Vec::new(),
            system_idx,
            depth,
        });
        if let Some(p) = parent {
            self.nodes[p as usize].children.push(id);
        }
        id
    }

    fn add_subtree(&mut self, parent: u32, raw_name: &str, kind: NodeKind) -> u32 {
        let raw = match self.raw_by_name.get(raw_name) {
            Some(r) => r.clone(),
            None => {
                let name = clean_name(raw_name);
                let id = self.push_node(name, kind, Some(parent), None, self.nodes[parent as usize].depth + 1);
                self.collection_node.insert(raw_name.to_string(), id);
                return id;
            }
        };
        let name = raw
            .english
            .as_deref()
            .map(clean_name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| clean_name(raw_name));
        let depth = self.nodes[parent as usize].depth + 1;
        let id = self.push_node(name, kind, Some(parent), None, depth);
        self.collection_node.insert(raw_name.to_string(), id);
        if let Some(kids) = self.children_of.get(raw_name).cloned() {
            for k in kids {
                self.add_subtree(id, &k, kind);
            }
        }
        id
    }

    fn root_of(&self, mut id: u32) -> u32 {
        while let Some(p) = self.nodes[id as usize].parent {
            id = p;
        }
        id
    }

    fn other_bucket(&mut self, root: u32) -> u32 {
        if let Some(&id) = self.fallback_nodes.get(&root) {
            return id;
        }
        let root_slug = self.nodes[root as usize].slug.clone();
        let kind = match self.nodes[root as usize].kind {
            NodeKind::Reference => NodeKind::Reference,
            _ => NodeKind::Group,
        };
        let slug = self.unique_slug(&format!("{root_slug}-other"));
        let id = self.nodes.len() as u32;
        let depth = self.nodes[root as usize].depth + 1;
        self.nodes.push(TreeNode {
            slug,
            parent: Some(root),
            name_en: "Other".to_string(),
            name_vi: None,
            kind,
            children: Vec::new(),
            structures: Vec::new(),
            system_idx: None,
            depth,
        });
        self.nodes[root as usize].children.push(id);
        self.fallback_nodes.insert(root, id);
        id
    }
}

fn bonus_system_number(bonus_child: &str) -> Option<u32> {
    let n = clean_name(bonus_child).to_lowercase();
    if n.starts_with("skeletal") {
        Some(1)
    } else if n.starts_with("muscular insertion") {
        Some(2)
    } else if n.starts_with("arthrology") || n.starts_with("joint") {
        Some(3)
    } else if n.starts_with("muscular system") {
        Some(4)
    } else if n.starts_with("cardiovascular") {
        Some(5)
    } else if n.starts_with("lymphoid") {
        Some(6)
    } else if n.starts_with("nervous") {
        Some(7)
    } else if n.starts_with("visceral") {
        Some(8)
    } else if n.starts_with("regions of human body") {
        Some(9)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// geometry helpers
// ---------------------------------------------------------------------------

fn rd_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
fn rd_f32(b: &[u8]) -> f32 {
    f32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

// ---------------------------------------------------------------------------
// main build
// ---------------------------------------------------------------------------

/// Fill small boundary loops (missing wall patches / tube openings) in a
/// structure mesh.
///
/// Z-Anatomy has a few meshes with missing patches (e.g. the stomach has a
/// 52-edge hole in its anterior wall). We cap boundary loops whose enclosed
/// area is below 15% of the structure's total surface area: this closes missing
/// patches and open tube ends while leaving intentionally open sheets (fascia,
/// membranes), whose boundary loop accounts for most of their area, untouched.
/// The result is deterministic (edges are processed in sorted order).
/// Returns the number of capped loops.
fn cap_openings(verts: &mut Vec<[f32; 6]>, prims: &mut Vec<(u16, Vec<u32>)>) -> usize {
    if prims.is_empty() || verts.is_empty() {
        return 0;
    }
    struct EdgeInfo {
        count: u32,
        a: u32,
        b: u32,
        prim: u16,
    }
    struct CapLoop {
        prim: u16,
        ring: Vec<u32>,
        cap_n: [f32; 3],
    }

    // Weld vertices by quantized position (0.1 mm) to recover connectivity.
    const Q: f32 = 1e4;
    let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(verts.len());
    let mut welded: Vec<u32> = Vec::with_capacity(verts.len());
    let mut wpos: Vec<[f32; 3]> = Vec::new();
    let mut wn: Vec<[f32; 3]> = Vec::new();
    for v in verts.iter() {
        let key = (
            (v[0] * Q).round() as i64,
            (v[1] * Q).round() as i64,
            (v[2] * Q).round() as i64,
        );
        let next = wpos.len() as u32;
        let id = *weld.entry(key).or_insert(next);
        if id == next {
            wpos.push([v[0], v[1], v[2]]);
            wn.push([0.0; 3]);
        }
        welded.push(id);
        let n = &mut wn[id as usize];
        n[0] += v[3];
        n[1] += v[4];
        n[2] += v[5];
    }

    let mut edges: HashMap<(u32, u32), EdgeInfo> = HashMap::new();
    let mut total_area = 0.0f64;
    for (pi, (_, idx)) in prims.iter().enumerate() {
        let mut t = 0usize;
        while t + 2 < idx.len() {
            let (i0, i1, i2) = (idx[t] as usize, idx[t + 1] as usize, idx[t + 2] as usize);
            t += 3;
            if i0 >= verts.len() || i1 >= verts.len() || i2 >= verts.len() {
                continue;
            }
            let p0 = &verts[i0];
            let p1 = &verts[i1];
            let p2 = &verts[i2];
            let ux = (p1[0] - p0[0]) as f64;
            let uy = (p1[1] - p0[1]) as f64;
            let uz = (p1[2] - p0[2]) as f64;
            let vx = (p2[0] - p0[0]) as f64;
            let vy = (p2[1] - p0[1]) as f64;
            let vz = (p2[2] - p0[2]) as f64;
            let cx = uy * vz - uz * vy;
            let cy = uz * vx - ux * vz;
            let cz = ux * vy - uy * vx;
            total_area += 0.5 * (cx * cx + cy * cy + cz * cz).sqrt();

            let ids = [welded[i0], welded[i1], welded[i2]];
            for k in 0..3 {
                let a = ids[k];
                let b = ids[(k + 1) % 3];
                if a == b {
                    continue;
                }
                let key = if a < b { (a, b) } else { (b, a) };
                match edges.entry(key) {
                    std::collections::hash_map::Entry::Occupied(mut e) => {
                        e.get_mut().count += 1;
                    }
                    std::collections::hash_map::Entry::Vacant(v) => {
                        v.insert(EdgeInfo {
                            count: 1,
                            a,
                            b,
                            prim: pi as u16,
                        });
                    }
                }
            }
        }
    }
    if total_area <= 0.0 {
        return 0;
    }

    // Boundary half-edges (exactly one adjacent triangle), sorted for a
    // deterministic traversal.
    let mut bedges: Vec<(u32, u32, u16)> = edges
        .values()
        .filter(|e| e.count == 1)
        .map(|e| (e.a, e.b, e.prim))
        .collect();
    if bedges.is_empty() {
        return 0;
    }
    bedges.sort_unstable();

    let mut out_edges: Vec<Vec<usize>> = vec![Vec::new(); wpos.len()];
    let mut in_deg: Vec<u32> = vec![0; wpos.len()];
    for (i, &(a, b, _)) in bedges.iter().enumerate() {
        out_edges[a as usize].push(i);
        in_deg[b as usize] += 1;
    }

    let mut used = vec![false; bedges.len()];
    let mut caps: Vec<CapLoop> = Vec::new();
    for start_e in 0..bedges.len() {
        if used[start_e] {
            continue;
        }
        let start_v = bedges[start_e].0;
        let mut seq: Vec<u32> = Vec::new();
        let mut cur = start_e;
        let mut ok = true;
        loop {
            if used[cur] {
                ok = false;
                break;
            }
            used[cur] = true;
            let (a, b, _) = bedges[cur];
            seq.push(a);
            if b == start_v {
                break;
            }
            if in_deg[b as usize] != 1 {
                ok = false;
                break;
            }
            let Some(&next) = out_edges[b as usize].iter().find(|&&j| !used[j]) else {
                ok = false;
                break;
            };
            cur = next;
        }
        let n = seq.len();
        if !ok || n < 3 {
            continue;
        }
        // Newell area vector of the directed loop.
        let (mut nx, mut ny, mut nz) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..n {
            let a = wpos[seq[i] as usize];
            let b = wpos[seq[(i + 1) % n] as usize];
            let (ax, ay, az) = (a[0] as f64, a[1] as f64, a[2] as f64);
            let (bx, by, bz) = (b[0] as f64, b[1] as f64, b[2] as f64);
            nx += ay * bz - az * by;
            ny += az * bx - ax * bz;
            nz += ax * by - ay * bx;
        }
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        if len < 1e-12 {
            continue;
        }
        let area = 0.5 * len;
        if area >= 0.15 * total_area {
            continue;
        }
        // Existing faces wind around the hole opposite to the cap's outward
        // normal.
        let cap_n = [(-nx / len) as f32, (-ny / len) as f32, (-nz / len) as f32];
        caps.push(CapLoop {
            prim: bedges[start_e].2,
            ring: seq,
            cap_n,
        });
    }
    if caps.is_empty() {
        return 0;
    }

    let capped = caps.len();
    for cap in caps {
        let n = cap.ring.len();
        let (mut cx, mut cy, mut cz) = (0.0f32, 0.0f32, 0.0f32);
        for &vi in &cap.ring {
            let p = wpos[vi as usize];
            cx += p[0];
            cy += p[1];
            cz += p[2];
        }
        let inv = 1.0 / n as f32;
        let center_idx = verts.len() as u32;
        verts.push([
            cx * inv,
            cy * inv,
            cz * inv,
            cap.cap_n[0],
            cap.cap_n[1],
            cap.cap_n[2],
        ]);
        let ring_base = center_idx + 1;
        for &vi in &cap.ring {
            let p = wpos[vi as usize];
            let s = wn[vi as usize];
            let sl = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
            let mut nn = if sl > 1e-8 {
                [
                    s[0] / sl * 0.5 + cap.cap_n[0] * 0.5,
                    s[1] / sl * 0.5 + cap.cap_n[1] * 0.5,
                    s[2] / sl * 0.5 + cap.cap_n[2] * 0.5,
                ]
            } else {
                cap.cap_n
            };
            let nl = (nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]).sqrt().max(1e-8);
            nn = [nn[0] / nl, nn[1] / nl, nn[2] / nl];
            verts.push([p[0], p[1], p[2], nn[0], nn[1], nn[2]]);
        }
        let idx = &mut prims[cap.prim as usize].1;
        for i in 0..n {
            let a = ring_base + i as u32;
            let b = ring_base + ((i + 1) % n) as u32;
            // Reversed boundary direction -> cap faces outward like the wall.
            idx.push(b);
            idx.push(a);
            idx.push(center_idx);
        }
    }
    capped
}

pub fn build(opts: &BuildOpts) -> Result<()> {
    let t0 = Instant::now();
    let raw = &opts.raw;
    std::fs::create_dir_all(&opts.out)?;

    let raw_structures: Vec<RawStructure> = serde_json::from_str(
        &std::fs::read_to_string(raw.join("structures.json")).context("reading structures.json")?,
    )?;
    let raw_materials: HashMap<String, RawMaterial> = serde_json::from_str(
        &std::fs::read_to_string(raw.join("materials.json")).context("reading materials.json")?,
    )?;
    let raw_tree: RawTree = serde_json::from_str(
        &std::fs::read_to_string(raw.join("tree.json")).context("reading tree.json")?,
    )?;
    let raw_notes: Vec<RawNote> = serde_json::from_str(
        &std::fs::read_to_string(raw.join("notes.json")).context("reading notes.json")?,
    )?;
    let raw_notes: Vec<RawNote> = raw_notes
        .into_iter()
        .filter(|n| !n.text.trim().is_empty())
        .collect();
    println!(
        "[build] raw: {} structures, {} materials, {} tree nodes, {} notes",
        raw_structures.len(),
        raw_materials.len(),
        raw_tree.nodes.len(),
        raw_notes.len()
    );

    // ---- materials (only those actually used by renderables) ----------
    let mut used_mats: BTreeSet<String> = BTreeSet::new();
    for s in &raw_structures {
        for m in &s.materials {
            used_mats.insert(m.clone());
        }
    }
    let mut materials: Vec<MaterialDef> = Vec::new();
    let mut mat_slot: HashMap<String, u16> = HashMap::new();
    let mut unresolved_used: Vec<String> = Vec::new();
    for name in &used_mats {
        let rm = raw_materials.get(name);
        let (base_color, roughness, metallic, alpha, resolved) = match rm {
            Some(m) => (m.base_color, m.roughness, m.metallic, m.alpha, m.resolved),
            None => ([0.62, 0.62, 0.62], 0.55, 0.0, 1.0, false),
        };
        if !resolved {
            unresolved_used.push(name.clone());
        }
        let slot = materials.len() as u16;
        mat_slot.insert(name.clone(), slot);
        materials.push(MaterialDef {
            name: name.clone(),
            base_color,
            roughness,
            metallic,
            alpha_mode: if alpha < 0.99 { "BLEND".into() } else { "OPAQUE".into() },
            double_sided: true,
        });
    }
    println!(
        "[build] materials used: {} ({} unresolved -> fallback colour)",
        materials.len(),
        unresolved_used.len()
    );

    // ---- taxonomy tree -------------------------------------------------
    let mut tb = TreeBuilder::new();
    for n in &raw_tree.nodes {
        if let Some(p) = &n.parent {
            tb.children_of.entry(p.clone()).or_default().push(n.name.clone());
        }
        tb.raw_by_name.insert(n.name.clone(), n.clone());
        if n.in_region_branch {
            tb.region_set.insert(n.name.clone());
        }
        if n.in_reference_branch {
            tb.reference_set.insert(n.name.clone());
        }
    }

    let mut systems: Vec<SystemInfo> = Vec::new();
    let mut system_index_by_number: HashMap<u32, u16> = HashMap::new();
    for (i, rs) in raw_tree.systems.iter().enumerate() {
        systems.push(SystemInfo {
            number: rs.number,
            name_en: clean_name(&rs.name),
            name_vi: None,
        });
        system_index_by_number.insert(rs.number, i as u16);
        tb.system_by_collection.insert(rs.collection.clone(), i as u16);
    }
    // System root nodes
    for (i, sys) in systems.iter().enumerate() {
        let root = tb.push_node(sys.name_en.clone(), NodeKind::System, None, Some(i as u16), 0);
        tb.system_roots.push(root);
        tb.roots.push(root);
    }
    let reference_root = tb.push_node(
        "Reference lines, planes & movements".to_string(),
        NodeKind::Reference,
        None,
        None,
        0,
    );
    tb.reference_root = reference_root;
    tb.roots.push(reference_root);

    // Map Bonus collection subtrees onto system roots
    if let Some(bonus) = &raw_tree.bonus_collection {
        let bonus_kids = tb.children_of.get(bonus).cloned().unwrap_or_default();
        for child in bonus_kids {
            let cname = clean_name(&child);
            if let Some(num) = bonus_system_number(&child) {
                let Some(&sys_idx) = system_index_by_number.get(&num) else {
                    continue;
                };
                let root = tb.system_roots[sys_idx as usize];
                tb.collection_node.insert(child.clone(), root);
                let kids = tb.children_of.get(&child).cloned().unwrap_or_default();
                let is_region = num == 9;
                for k in kids {
                    tb.add_subtree(root, &k, if is_region { NodeKind::Region } else { NodeKind::Group });
                }
            } else if raw_tree
                .reference_root
                .as_deref()
                .map(|r| clean_name(r) == cname)
                .unwrap_or(false)
            {
                tb.collection_node.insert(child.clone(), reference_root);
                let kids = tb.children_of.get(&child).cloned().unwrap_or_default();
                for k in kids {
                    tb.add_subtree(reference_root, &k, NodeKind::Reference);
                }
            }
        }
    }
    println!(
        "[build] tree: {} nodes ({} region tags, {} reference nodes)",
        tb.nodes.len(),
        tb.region_set.len(),
        tb.reference_set.len()
    );

    // ---- notes lookup --------------------------------------------------
    let mut note_by_name: HashMap<&str, usize> = HashMap::new();
    for (i, n) in raw_notes.iter().enumerate() {
        note_by_name.entry(n.name.as_str()).or_insert(i);
    }
    let mut note_remap: HashMap<usize, u32> = HashMap::new();
    let mut notes: Vec<Note> = Vec::new();

    // ---- structures ----------------------------------------------------
    struct Pre {
        raw_i: usize,
        slug: String,
        canonical: String,
        object_name: String,
    }
    let mut pre: Vec<Pre> = Vec::new();
    for (i, s) in raw_structures.iter().enumerate() {
        if s.triangle_count == 0 || s.submeshes.is_empty() {
            continue;
        }
        let base = s.base_name.as_str();
        let mut slug = slugify(base);
        if let Some(m) = &s.variant_marker {
            if !slug.is_empty() {
                slug.push('-');
            }
            slug.push_str(&slugify(m));
        }
        if let Some(sd) = &s.side {
            if !slug.is_empty() {
                slug.push('-');
            }
            slug.push_str(sd);
        }
        if slug.is_empty() {
            slug = format!("unnamed-{:08x}", hash64(&s.canonical_en) as u32);
        }
        pre.push(Pre {
            raw_i: i,
            slug,
            canonical: s.canonical_en.clone(),
            object_name: s.object_name.clone(),
        });
    }
    pre.sort_by(|a, b| {
        a.slug
            .cmp(&b.slug)
            .then_with(|| a.canonical.cmp(&b.canonical))
            .then_with(|| a.object_name.cmp(&b.object_name))
    });

    let mut used_struct_slugs: HashSet<String> = HashSet::new();
    let mut structures: Vec<Structure> = Vec::with_capacity(pre.len());
    let mut node_structs: HashMap<u32, Vec<u32>> = HashMap::new();

    for p in &pre {
        let s = &raw_structures[p.raw_i];
        // unique slug
        let mut slug = p.slug.clone();
        if used_struct_slugs.contains(&slug) {
            let mut n = 2;
            loop {
                let cand = format!("{}-{}", p.slug, n);
                if !used_struct_slugs.contains(&cand) {
                    slug = cand;
                    break;
                }
                n += 1;
            }
        }
        used_struct_slugs.insert(slug.clone());

        let id = structures.len() as u32;

        // systems
        let mut sys_set: Vec<u16> = Vec::new();
        for c in &s.collections {
            if let Some(&si) = tb.system_by_collection.get(c) {
                if !sys_set.contains(&si) {
                    sys_set.push(si);
                }
            }
        }
        sys_set.sort_unstable();

        // regions
        let mut regions: Vec<u32> = Vec::new();
        for c in &s.collections {
            if tb.region_set.contains(c) {
                if let Some(&ni) = tb.collection_node.get(c) {
                    if tb.nodes[ni as usize].kind == NodeKind::Region && !regions.contains(&ni) {
                        regions.push(ni);
                    }
                }
            }
        }
        regions.sort_unstable();

        // primary node: deepest Group node within the structure's own system root
        let allowed_roots: HashSet<u32> = sys_set
            .iter()
            .map(|&si| tb.system_roots[si as usize])
            .collect();
        let mut best: Option<(u16, u32)> = None;
        for c in &s.collections {
            if tb.region_set.contains(c) || tb.reference_set.contains(c) {
                continue;
            }
            if let Some(&ni) = tb.collection_node.get(c) {
                let n = &tb.nodes[ni as usize];
                if n.kind == NodeKind::Group
                    && (allowed_roots.is_empty() || allowed_roots.contains(&tb.root_of(ni)))
                {
                    let take = match best {
                        None => true,
                        Some((bd, bi)) => n.depth > bd || (n.depth == bd && ni < bi),
                    };
                    if take {
                        best = Some((n.depth, ni));
                    }
                }
            }
        }
        let primary = if let Some((_, ni)) = best {
            ni
        } else if let Some(&si) = sys_set.first() {
            let num = systems[si as usize].number;
            if num == 9 && !regions.is_empty() {
                *regions
                    .iter()
                    .max_by_key(|&&ni| tb.nodes[ni as usize].depth)
                    .unwrap()
            } else {
                let root = tb.system_roots[si as usize];
                tb.other_bucket(root)
            }
        } else {
            // reference / unassigned: deepest reference node if any
            let mut deepest: Option<(u16, u32)> = None;
            for c in &s.collections {
                if tb.reference_set.contains(c) {
                    if let Some(&ni) = tb.collection_node.get(c) {
                        if ni != tb.reference_root && tb.nodes[ni as usize].kind == NodeKind::Reference {
                            let d = tb.nodes[ni as usize].depth;
                            if deepest.map(|(bd, _)| d > bd).unwrap_or(true) {
                                deepest = Some((d, ni));
                            }
                        }
                    }
                }
            }
            match deepest {
                Some((_, ni)) => ni,
                None => tb.other_bucket(tb.reference_root),
            }
        };

        // name
        let raw_display = s
            .display_en
            .clone()
            .unwrap_or_else(|| s.base_name.clone());
        let has_star = raw_display.contains('*') || s.base_name.contains('*');
        let name_en = {
            let cleaned = display_clean(&raw_display);
            if cleaned.is_empty() {
                clean_name(&s.base_name)
            } else {
                cleaned
            }
        };
        let variant = s.variant || has_star || s.variant_marker.is_some();

        // note
        let mut note_id = None;
        const NOTE_KEYS: [&str; 3] = ["base_name", "data_name", "canonical_en"];
        for key in NOTE_KEYS {
            let lookup = match key {
                "base_name" => Some(s.base_name.as_str()),
                "data_name" => Some(s.data_name.as_str()),
                "canonical_en" => Some(s.canonical_en.as_str()),
                _ => None,
            };
            if let Some(name) = lookup {
                if let Some(&raw_note_i) = note_by_name.get(name) {
                    let nid = *note_remap.entry(raw_note_i).or_insert_with(|| {
                        let rn = &raw_notes[raw_note_i];
                        let nid = notes.len() as u32;
                        let text = rn.text.trim().to_string();
                        let source_url = text
                            .split_whitespace()
                            .find(|w| w.starts_with("http://") || w.starts_with("https://"))
                            .map(|w| w.trim_end_matches(['.', ',', ')', ']']).to_string());
                        notes.push(Note {
                            id: nid,
                            title: clean_space(&rn.name),
                            text,
                            source_url,
                        });
                        nid
                    });
                    note_id = Some(nid);
                    break;
                }
            }
        }

        let prim_mats: Vec<String> = s.materials.clone();
        let prim_counts: Vec<u32> = s.submeshes.iter().map(|sm| sm.index_count).collect();

        structures.push(Structure {
            id,
            slug,
            name_en,
            name_vi: None,
            side: match s.side.as_deref() {
                Some("l") => Side::Left,
                Some("r") => Side::Right,
                _ => Side::None,
            },
            variant,
            node: primary,
            systems: sys_set.clone(),
            regions: regions.clone(),
            materials: prim_mats,
            primitive_index_counts: prim_counts,
            bbox: Bounds {
                min: s.bbox_min,
                max: s.bbox_max,
            },
            hidden_default: s.hidden_default,
            note_id,
            triangle_count: s.triangle_count,
            detail_level: 5,
        });
        node_structs.entry(primary).or_default().push(id);
    }
    for (ni, ids) in node_structs {
        tb.nodes[ni as usize].structures = ids;
    }
    // fallback "Other" buckets created during placement live at the end; sort
    // each node's structures by name so the tree is deterministic.
    let nodes_snapshot_len = tb.nodes.len();
    for ni in 0..nodes_snapshot_len {
        let mut ids = std::mem::take(&mut tb.nodes[ni].structures);
        ids.sort_by(|&a, &b| {
            let sa = &structures[a as usize];
            let sb = &structures[b as usize];
            sa.name_en
                .to_lowercase()
                .cmp(&sb.name_en.to_lowercase())
                .then_with(|| sa.slug.cmp(&sb.slug))
        });
        tb.nodes[ni].structures = ids;
    }
    let mut anatomy = Anatomy {
        format_version: 1,
        pack_id: "za-anatomy".to_string(),
        display_name: "Z-Anatomy".to_string(),
        credit: "Models: Z-Anatomy (CC BY-SA 4.0, Lluís Vinent Juanico) based on BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International. Notes: Wikipedia (CC BY-SA 4.0).".to_string(),
        body_height_m: 0.0,
        systems,
        nodes: tb.nodes,
        roots: tb.roots,
        structures,
        materials,
        notes,
        detail_level_version: 0,
    };

    // body height: Z extent of system-tagged structures
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    for s in &anatomy.structures {
        if s.systems.is_empty() {
            continue;
        }
        for k in 0..3 {
            bmin[k] = bmin[k].min(s.bbox.min[k]);
            bmax[k] = bmax[k].max(s.bbox.max[k]);
        }
    }
    anatomy.body_height_m = ((bmax[2] - bmin[2]) * 100.0).round() / 100.0;
    let overrides = opts.overrides.clone().or_else(|| {
        let p = std::path::PathBuf::from("tools/detail_levels/overrides.toml");
        p.exists().then_some(p)
    });
    crate::detail::assign_detail_levels(&mut anatomy, overrides.as_deref())?;

    // ---- geometry: decimate submeshes + write GLB ----------------------
    let geo_bytes = std::fs::read(raw.join("geometry.bin")).context("reading geometry.bin")?;
    let raw_index: HashMap<&str, usize> = raw_structures
        .iter()
        .enumerate()
        .map(|(i, s)| (s.object_name.as_str(), i))
        .collect();
    // pre sorted structures keep pointer to raw index via lookup by (slug?) -> we need raw_i per structure.
    // Recompute mapping from structure slug is lossy; instead store raw reference by sorted order:
    // p.raw_i holds raw index (see pre). Recreate order:
    // Since `pre` was sorted and every entry produced one structure, iterate `pre` again.
    // (structures vector is in the same order as `pre`.)
    let _ = raw_index;
    if pre.len() != anatomy.structures.len() {
        bail!("internal error: structure count mismatch");
    }

    let mut glb = GlbBuilder::new();
    let mut tris_before = 0usize;
    let mut tris_after = 0usize;
    let mut verts_after = 0usize;
    let mut simplify_submeshes = 0usize;
    let mut holes_capped = 0usize;

    for (si, p) in pre.iter().enumerate() {
        let s = &raw_structures[p.raw_i];
        let slug = &anatomy.structures[si].slug;
        let off = s.geom_offset as usize;
        let len = s.geom_bytes as usize;
        let buf = geo_bytes
            .get(off..off + len)
            .ok_or_else(|| anyhow::anyhow!("geometry slice out of bounds for {}", s.object_name))?;
        let vc = rd_u32(&buf[0..4]) as usize;
        let ic = rd_u32(&buf[4..8]) as usize;
        let nsub = rd_u32(&buf[8..12]) as usize;
        let mut cur = 12;
        let mut verts: Vec<[f32; 6]> = Vec::with_capacity(vc);
        for _ in 0..vc {
            let mut v = [0f32; 6];
            for k in 0..6 {
                v[k] = rd_f32(&buf[cur..cur + 4]);
                cur += 4;
            }
            verts.push(v);
        }
        let mut raw_idx: Vec<u32> = Vec::with_capacity(ic);
        for _ in 0..ic {
            raw_idx.push(rd_u32(&buf[cur..cur + 4]));
            cur += 4;
        }
        let mut subs: Vec<(u16, usize, usize)> = Vec::with_capacity(nsub);
        for _ in 0..nsub {
            let slot = rd_u32(&buf[cur..cur + 4]) as usize;
            let start = rd_u32(&buf[cur + 4..cur + 8]) as usize;
            let count = rd_u32(&buf[cur + 8..cur + 12]) as usize;
            cur += 12;
            let mat_name = s.materials.get(slot).map(String::as_str).unwrap_or("");
            let global = *mat_slot.get(mat_name).unwrap_or(&0);
            subs.push((global, start, count));
        }

        let struct_tris = ic / 3;
        tris_before += struct_tris;

        // simplify each submesh independently
        let mut sub_prims: Vec<(u16, Vec<u32>)> = Vec::with_capacity(subs.len());
        let mut simplified_any = false;
        for (global, start, count) in subs {
            let mut idx: Vec<u32> = raw_idx[start..start + count].to_vec();
            let tris = idx.len() / 3;
            if tris >= opts.min_tris && struct_tris >= opts.min_tris {
                let target = ((tris as f32 * opts.ratio) as usize).max(opts.min_target);
                if target + 20 < tris {
                    let vbytes: &[u8] = bytemuck::cast_slice(&verts);
                    if let Ok(adapter) = meshopt::VertexDataAdapter::new(vbytes, 24, 0) {
                        let mut result_error = 0.0f32;
                        let new_idx = meshopt::simplify(
                            &idx,
                            &adapter,
                            target * 3,
                            opts.error,
                            meshopt::SimplifyOptions::None,
                            Some(&mut result_error),
                        );
                        if new_idx.len() >= 3 && new_idx.len() < idx.len() {
                            idx = new_idx;
                            simplified_any = true;
                            simplify_submeshes += 1;
                        }
                    }
                }
            }
            sub_prims.push((global, idx));
        }
        let _ = simplified_any;

        // compact vertices across all primitives
        let mut remap: Vec<u32> = vec![u32::MAX; verts.len()];
        let mut out_verts: Vec<[f32; 6]> = Vec::new();
        let mut out_prims: Vec<(u16, Vec<u32>)> = Vec::with_capacity(sub_prims.len());
        for (global, idx) in sub_prims {
            let mut out_idx: Vec<u32> = Vec::with_capacity(idx.len());
            for &i in &idx {
                let r = &mut remap[i as usize];
                if *r == u32::MAX {
                    *r = out_verts.len() as u32;
                    out_verts.push(verts[i as usize]);
                }
                out_idx.push(*r);
            }
            out_prims.push((global, out_idx));
        }
        // Close small missing patches / open tube ends so solid organs do not
        // show holes through their wall.
        holes_capped += cap_openings(&mut out_verts, &mut out_prims);
        let t_after: usize = out_prims.iter().map(|(_, idx)| idx.len() / 3).sum();
        tris_after += t_after;
        verts_after += out_verts.len();
        glb.add_structure(slug, &out_verts, &out_prims);

        // update structure stats to match the shipped mesh
        anatomy.structures[si].triangle_count = t_after as u32;
        anatomy.structures[si].primitive_index_counts =
            out_prims.iter().map(|(_, idx)| idx.len() as u32).collect();

        if (si + 1) % 500 == 0 {
            println!(
                "[build] geometry {}/{}: tris {} -> {}, elapsed {:.1}s",
                si + 1,
                pre.len(),
                tris_before,
                tris_after,
                t0.elapsed().as_secs_f32()
            );
        }
    }

    let glb_path = opts.out.join("model.glb");
    glb.write(&glb_path, &anatomy.materials)?;
    println!(
        "[build] GLB written: {:.1} MB ({} tris, {} verts, {} submeshes simplified) in {:.1}s",
        std::fs::metadata(&glb_path)?.len() as f64 / 1e6,
        glb.triangles,
        glb.vertices,
        simplify_submeshes,
        t0.elapsed().as_secs_f32()
    );
    anatomy.body_height_m = ((bmax[2] - bmin[2]) * 100.0).round() / 100.0;

    // ---- save anatomy.json ---------------------------------------------
    let anat_path = opts.out.join("anatomy.json");
    let anat_json = serde_json::to_vec(&anatomy)?;
    std::fs::write(&anat_path, &anat_json)?;

    // ---- manifest.toml --------------------------------------------------
    let manifest = format!(
        "id = \"{id}\"\nname = \"{name}\"\nversion = \"0.1.0\"\nformat_version = 1\nlicense = \"Models: Z-Anatomy (CC BY-SA 4.0, Lluís Vinent Juanico); BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International; notes: Wikipedia (CC BY-SA 4.0)\"\nbody_height_m = {bh:.4}\nstructures = {ns}\nsystems = {nsys}\nnodes = {nnodes}\ntriangles = {tris}\nvertices = {verts}\nnotes = {nnotes}\nsource = \"Z-Anatomy Startup.blend (Blender 5.1 headless export)\"\n",
        id = anatomy.pack_id,
        name = anatomy.display_name,
        bh = anatomy.body_height_m,
        ns = anatomy.structures.len(),
        nsys = anatomy.systems.len(),
        nnodes = anatomy.nodes.len(),
        tris = glb.triangles,
        verts = glb.vertices,
        nnotes = anatomy.notes.len(),
    );
    std::fs::write(opts.out.join("manifest.toml"), manifest)?;

    // ---- build report ----------------------------------------------------
    let mut sys_counts: HashMap<String, usize> = HashMap::new();
    let mut region_missing = 0usize;
    let mut variant_count = 0usize;
    for s in &anatomy.structures {
        if s.variant {
            variant_count += 1;
        }
        if s.regions.is_empty() {
            region_missing += 1;
        }
        for si in &s.systems {
            *sys_counts.entry(anatomy.systems[*si as usize].name_en.clone()).or_default() += 1;
        }
    }
    let report = serde_json::json!({
        "pack_id": anatomy.pack_id,
        "structures": anatomy.structures.len(),
        "systems": anatomy.systems.len(),
        "nodes": anatomy.nodes.len(),
        "roots": anatomy.roots.iter().map(|&r| anatomy.nodes[r as usize].name_en.clone()).collect::<Vec<_>>(),
        "materials": anatomy.materials.len(),
        "unresolved_materials": unresolved_used,
        "notes": anatomy.notes.len(),
        "structures_with_note": anatomy.structures.iter().filter(|s| s.note_id.is_some()).count(),
        "variants": variant_count,
        "structures_without_region": region_missing,
        "structures_per_system": sys_counts,
        "region_nodes": tb.region_set.len(),
        "tris_before": tris_before,
        "tris_after": tris_after,
        "vertices_after": verts_after,
        "triangles_glb": glb.triangles,
        "submeshes_simplified": simplify_submeshes,
        "holes_capped": holes_capped,
        "glb_bytes": std::fs::metadata(&glb_path)?.len(),
        "anatomy_json_bytes": anat_json.len(),
        "body_bbox_min": bmin,
        "body_bbox_max": bmax,
        "body_height_m": anatomy.body_height_m,
        "elapsed_sec": (t0.elapsed().as_secs_f32() * 10.0).round() / 10.0,
    });
    std::fs::write(
        opts.out.join("build_report.json"),
        serde_json::to_string_pretty(&report)?,
    )?;

    // ---- i18n export (names) ---------------------------------------------
    let entries = anatomy_data::i18n::export_entries(&anatomy);
    let i18n_path = opts.out.join("i18n").join("names_vi.jsonl");
    anatomy_data::i18n::write_entries_jsonl(&entries, &i18n_path)?;

    println!(
        "[build] DONE in {:.1}s: {} structures, {} tris (from {}), {} verts, {} notes, {} i18n entries",
        t0.elapsed().as_secs_f32(),
        anatomy.structures.len(),
        glb.triangles,
        tris_before,
        glb.vertices,
        anatomy.notes.len(),
        entries.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (n x n) quad grid in the XY plane, CCW winding with +Z normals.
    fn grid(n: usize) -> (Vec<[f32; 6]>, Vec<(u16, Vec<u32>)>) {
        let side = n + 1;
        let mut verts = Vec::new();
        for y in 0..side {
            for x in 0..side {
                verts.push([x as f32, y as f32, 0.0, 0.0, 0.0, 1.0]);
            }
        }
        let mut idx = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let v = |x: usize, y: usize| (y * side + x) as u32;
                idx.extend_from_slice(&[v(x, y), v(x + 1, y), v(x + 1, y + 1)]);
                idx.extend_from_slice(&[v(x, y), v(x + 1, y + 1), v(x, y + 1)]);
            }
        }
        (verts, vec![(0, idx)])
    }

    #[test]
    fn caps_small_hole_in_mesh() {
        let (mut verts, mut prims) = grid(4);
        // Remove one interior cell (2 triangles) to create a small hole.
        let cut_cell = 1 * 4 + 1;
        let idx = std::mem::take(&mut prims[0].1);
        let mut kept = Vec::new();
        for cell in 0..16usize {
            if cell == cut_cell {
                continue;
            }
            kept.extend_from_slice(&idx[cell * 6..cell * 6 + 6]);
        }
        prims[0].1 = kept;
        let tris_before = prims[0].1.len() / 3;
        let capped = cap_openings(&mut verts, &mut prims);
        assert_eq!(capped, 1, "the interior hole must be capped");
        let idx = &prims[0].1;
        assert_eq!(
            idx.len() / 3,
            tris_before + 4,
            "4-edge loop -> fan of 4 triangles"
        );
        // Cap triangles must face +Z like the surrounding sheet.
        for t in (tris_before * 3..idx.len()).step_by(3) {
            let p0 = &verts[idx[t] as usize];
            let p1 = &verts[idx[t + 1] as usize];
            let p2 = &verts[idx[t + 2] as usize];
            let cz = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p1[1] - p0[1]) * (p2[0] - p0[0]);
            assert!(cz > 0.0, "cap triangle winding must match the wall");
        }
    }

    #[test]
    fn leaves_open_sheet_untouched() {
        let (mut verts, mut prims) = grid(3);
        let idx_len = prims[0].1.len();
        let v_len = verts.len();
        let capped = cap_openings(&mut verts, &mut prims);
        assert_eq!(capped, 0, "open sheets must not be filled");
        assert_eq!(prims[0].1.len(), idx_len);
        assert_eq!(verts.len(), v_len);
    }
}
