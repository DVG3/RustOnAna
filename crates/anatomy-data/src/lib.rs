//! Pack persistence: runtime model buffers, i18n files and pack loading.

pub mod i18n;
pub mod loader;

use bytemuck::{Pod, Zeroable};

/// Interleaved vertex uploaded straight to the GPU.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

/// One primitive (submesh) of a structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimDef {
    /// Index into `Anatomy::materials`.
    pub material_slot: u16,
    /// Global index into `LoadedPack::indices`.
    pub index_start: u32,
    pub index_count: u32,
}

/// GPU-ready slice layout for one structure in the global buffers.
#[derive(Debug, Clone, Default)]
pub struct StructureMesh {
    pub vertex_start: u32,
    pub vertex_count: u32,
    /// Global index range covering all primitives of this structure.
    pub index_start: u32,
    pub index_count: u32,
    pub primitives: Vec<PrimDef>,
    pub triangle_count: u32,
}

/// A loaded anatomy pack: metadata + geometry.
pub struct LoadedPack {
    pub anatomy: anatomy_core::Anatomy,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Indexed by structure id (same length as `anatomy.structures`).
    pub meshes: Vec<StructureMesh>,
    pub root_dir: std::path::PathBuf,
}
