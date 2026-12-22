//! Persistent user data: landmarks, exam presets, settings.
//!
//! Stored as a single JSON document under `%APPDATA%/RustOnAna/store.json`
//! (falls back to `./rustonana_store.json`). Landmarks reference structures
//! by their stable slug so pack rebuilds keep working.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkKind {
    #[default]
    Note,
    Structure,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Landmark {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub note: String,
    /// Stable slug of the structure the pin was placed on.
    pub structure_slug: String,
    #[serde(default)]
    pub structure_name: String,
    #[serde(default)]
    pub system_name: String,
    /// World-space anchor on the surface (metres, Z-up).
    pub pos: [f32; 3],
    #[serde(default)]
    pub normal: [f32; 3],
    #[serde(default)]
    pub kind: LandmarkKind,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimerMode {
    #[default]
    None,
    Total,
    PerQuestion,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PoolMode {
    #[default]
    System,
    Specification,
}

fn default_penalty() -> f32 {
    0.05
}
fn default_total_seconds() -> u32 {
    600
}
fn default_per_question_seconds() -> u32 {
    20
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExamConfig {
    #[serde(default)]
    pub mode: PoolMode,
    /// System indices (0-based into `Anatomy::systems`).
    #[serde(default)]
    pub systems: Vec<u16>,
    /// Multi-system mode: regions shared by all selected systems.
    #[serde(default)]
    pub regions_shared: Vec<u32>,
    /// Regions selected per system (`(system_idx, region_node_ids)`). Single
    /// system exams keep their region selection here under that system.
    /// When all region lists are empty, all regions are included.
    #[serde(default)]
    pub regions_by_system: Vec<(u16, Vec<u32>)>,
    /// In Specification mode: checked structure slugs.
    #[serde(default)]
    pub spec_checked: Vec<String>,
    #[serde(default)]
    pub include_variants: bool,
    #[serde(default)]
    pub include_landmarks: bool,
    #[serde(default = "default_penalty")]
    pub penalty_ratio: f32,
    #[serde(default)]
    pub timer_mode: TimerMode,
    #[serde(default = "default_total_seconds")]
    pub total_seconds: u32,
    #[serde(default = "default_per_question_seconds")]
    pub per_question_seconds: u32,
}

impl Default for ExamConfig {
    fn default() -> Self {
        Self {
            mode: PoolMode::System,
            systems: vec![0],
            regions_shared: Vec::new(),
            regions_by_system: Vec::new(),
            spec_checked: Vec::new(),
            include_variants: false,
            include_landmarks: false,
            penalty_ratio: default_penalty(),
            timer_mode: TimerMode::None,
            total_seconds: default_total_seconds(),
            per_question_seconds: default_per_question_seconds(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExamPreset {
    pub name: String,
    pub config: ExamConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_lang")]
    pub lang: String,
    #[serde(default = "default_true")]
    pub dark: bool,
    #[serde(default = "default_one")]
    pub contours: f32,
    #[serde(default = "default_one")]
    pub cavity: f32,
    #[serde(default = "default_one")]
    pub contrast: f32,
    /// Muted pastel anatomical palette (Three.js-like studio look).
    #[serde(default = "default_true")]
    pub pastel: bool,
    /// Off-screen geometry pass sample count: 1 (off) or 4 (4x MSAA).
    #[serde(default = "default_msaa")]
    pub msaa: u32,
    /// Drop MSAA/contours/cavity and render at 1x while the camera moves.
    #[serde(default = "default_true")]
    pub fast_moving: bool,
    /// Base offscreen render scale multiplier (1.0 ..= 1.5).
    #[serde(default = "default_render_scale")]
    pub render_scale: f32,
    /// Touchpad controls: two-finger swipe orbits, pinch zoom.
    #[serde(default)]
    pub touchpad: bool,
    /// Sidebar display mode: "tree" (default) or "levels".
    #[serde(default = "default_nav_mode")]
    pub nav_mode: String,
    /// Per-system active detail level (0 = hidden..=5) keyed by stable system key (`sys:<number>`).
    #[serde(default)]
    pub system_levels: std::collections::BTreeMap<String, u8>,
}

fn default_lang() -> String {
    "en".into()
}
fn default_true() -> bool {
    true
}
fn default_one() -> f32 {
    1.0
}
fn default_msaa() -> u32 {
    4
}
fn default_render_scale() -> f32 {
    1.5
}
fn default_nav_mode() -> String {
    "tree".into()
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: default_lang(),
            dark: true,
            contours: 1.0,
            cavity: 1.0,
            contrast: 1.0,
            pastel: true,
            msaa: default_msaa(),
            fast_moving: true,
            render_scale: default_render_scale(),
            touchpad: false,
            nav_mode: default_nav_mode(),
            system_levels: std::collections::BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Store {
    #[serde(default)]
    pub landmarks: Vec<Landmark>,
    #[serde(default)]
    pub presets: Vec<ExamPreset>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub next_landmark_id: u32,
}

pub fn default_store_path() -> PathBuf {
    if let Ok(dir) = std::env::var("APPDATA") {
        return PathBuf::from(dir).join("RustOnAna").join("store.json");
    }
    if let Ok(dir) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(dir).join("RustOnAna").join("store.json");
    }
    PathBuf::from("rustonana_store.json")
}

impl Store {
    pub fn load(path: &PathBuf) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                log::warn!("store parse failed ({}), starting fresh", e);
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &PathBuf) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match serde_json::to_string_pretty(self) {
            Ok(text) => {
                if let Err(e) = std::fs::write(path, text) {
                    log::warn!("failed to save store {}: {e}", path.display());
                }
            }
            Err(e) => log::warn!("failed to serialize store: {e}"),
        }
    }
}
