//! Core domain types and logic for the anatomy learning app.
//!
//! This crate is platform-agnostic (no GPU, no windowing) so it can be reused
//! by the desktop app today and by an Android shell later.

pub mod camera;
pub mod model;
pub mod search;
pub mod state;

pub use camera::{Damped, DampedVec3, OrbitCamera, project_to_screen};
pub use model::*;
pub use search::{normalize, SearchHit, SearchIndex};
pub use state::{SceneState, StructureState};
