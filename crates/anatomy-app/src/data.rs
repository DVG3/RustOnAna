//! Runtime data bundle built from a loaded pack: search index, bounds,
//! subtree counts and CPU raycasting helpers.

use anatomy_core::{Anatomy, Bounds, SceneState, SearchIndex};
use anatomy_data::LoadedPack;
use glam::Vec3;

pub struct Loaded {
    pub pack: LoadedPack,
    pub search: SearchIndex,
    /// Bounding box of the anatomy itself (reference helpers excluded).
    pub bounds: Bounds,
    pub total_triangles: usize,
}

impl Loaded {
    pub fn new(pack: LoadedPack) -> Self {
        let anatomy = &pack.anatomy;
        let search = SearchIndex::build(anatomy);
        let bounds = compute_bounds(anatomy);
        let total_triangles = anatomy.structures.iter().map(|s| s.triangle_count as usize).sum();
        Self {
            pack,
            search,
            bounds,
            total_triangles,
        }
    }

    pub fn anatomy(&self) -> &Anatomy {
        &self.pack.anatomy
    }

    /// Raycast the triangles of a single structure. Returns `(t, point, normal)`.
    pub fn raycast_structure(&self, sid: u32, origin: Vec3, dir: Vec3) -> Option<(f32, Vec3, Vec3)> {
        self.raycast_structure_before(sid, origin, dir, f32::INFINITY)
    }

    /// Like `raycast_structure`, but ignores hits farther than `max_t`.
    fn raycast_structure_before(
        &self,
        sid: u32,
        origin: Vec3,
        dir: Vec3,
        max_t: f32,
    ) -> Option<(f32, Vec3, Vec3)> {
        let sm = self.pack.meshes.get(sid as usize)?;
        let verts = &self.pack.vertices;
        let indices = &self.pack.indices;
        let mut best: Option<(f32, Vec3, Vec3)> = None;
        let mut limit = max_t;
        for prim in &sm.primitives {
            let start = prim.index_start as usize;
            let end = start + prim.index_count as usize;
            if end > indices.len() {
                continue;
            }
            let mut i = start;
            while i + 2 < end {
                let ia = indices[i] as usize;
                let ib = indices[i + 1] as usize;
                let ic = indices[i + 2] as usize;
                i += 3;
                let (Some(va), Some(vb), Some(vc)) =
                    (verts.get(ia), verts.get(ib), verts.get(ic))
                else {
                    continue;
                };
                let p0 = Vec3::from_array(va.pos);
                let p1 = Vec3::from_array(vb.pos);
                let p2 = Vec3::from_array(vc.pos);
                if let Some((t, u, v)) = ray_triangle(origin, dir, p0, p1, p2) {
                    if t < limit {
                        let n0 = Vec3::from_array(va.normal);
                        let n1 = Vec3::from_array(vb.normal);
                        let n2 = Vec3::from_array(vc.normal);
                        let n = (n0 * (1.0 - u - v) + n1 * u + n2 * v).normalize_or_zero();
                        let n = if n.length_squared() < 0.5 { n0.normalize_or_zero() } else { n };
                        best = Some((t, origin + dir * t, n));
                        limit = t;
                    }
                }
            }
        }
        best
    }

    /// Nearest visible hit for picking (hover / click / landmarks). Candidate
    /// structures are collected by AABB, sorted front-to-back and tested with a
    /// shrinking distance limit so occluded geometry is rejected early.
    pub fn raycast_any_visible(
        &self,
        scene: &SceneState,
        origin: Vec3,
        dir: Vec3,
    ) -> Option<(u32, f32, Vec3, Vec3)> {
        let anatomy = &self.pack.anatomy;
        let mut cands: Vec<(f32, u32)> = Vec::new();
        for s in &anatomy.structures {
            if !scene.is_visible(s.id) {
                continue;
            }
            let b = &s.bbox;
            let min = Vec3::from_array(b.min);
            let max = Vec3::from_array(b.max);
            if let Some(t) = ray_aabb_entry(origin, dir, min, max) {
                cands.push((t, s.id));
            }
        }
        cands.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(u32, f32, Vec3, Vec3)> = None;
        for (entry_t, sid) in cands {
            let max_t = best.map_or(f32::INFINITY, |(_, t, _, _)| t);
            if entry_t >= max_t {
                break;
            }
            if let Some((t, p, n)) = self.raycast_structure_before(sid, origin, dir, max_t) {
                best = Some((sid, t, p, n));
            }
        }
        best
    }
}

fn compute_bounds(anatomy: &Anatomy) -> Bounds {
    let mut body: Option<Bounds> = None;
    let mut all: Option<Bounds> = None;
    for s in &anatomy.structures {
        if s.bbox.radius() <= 1e-5 {
            continue;
        }
        match &mut all {
            Some(b) => b.union(&s.bbox),
            None => all = Some(s.bbox),
        }
        if !s.systems.is_empty() {
            match &mut body {
                Some(b) => b.union(&s.bbox),
                None => body = Some(s.bbox),
            }
        }
    }
    body.or(all).unwrap_or(Bounds {
        min: [-0.35, -0.2, 0.0],
        max: [0.35, 0.2, 1.75],
    })
}

/// Möller–Trumbore, two-sided. Returns `(t, u, v)`.
fn ray_triangle(origin: Vec3, dir: Vec3, p0: Vec3, p1: Vec3, p2: Vec3) -> Option<(f32, f32, f32)> {
    let e1 = p1 - p0;
    let e2 = p2 - p0;
    let pv = dir.cross(e2);
    let det = e1.dot(pv);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = origin - p0;
    let u = tv.dot(pv) * inv;
    if !(-1e-5..=1.00001).contains(&u) {
        return None;
    }
    let qv = tv.cross(e1);
    let v = dir.dot(qv) * inv;
    if v < -1e-5 || u + v > 1.00001 {
        return None;
    }
    let t = e2.dot(qv) * inv;
    if t > 1e-4 {
        Some((t, u, v))
    } else {
        None
    }
}

/// Ray / AABB slab test; returns the entry distance (0 when the origin is
/// inside the box) or `None` when the ray misses.
fn ray_aabb_entry(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = f32::INFINITY;
    for axis in 0..3 {
        let o = origin[axis];
        let d = dir[axis];
        let lo = min[axis];
        let hi = max[axis];
        if d.abs() < 1e-9 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (lo - o) * inv;
            let mut t2 = (hi - o) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}
