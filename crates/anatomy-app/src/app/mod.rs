//! Main application state, eframe integration and shared actions.
//!
//! UI code lives in sibling modules:
//! * `ui_chrome`   — top toolbar, left sidebar (search, chips, tree, breadcrumb)
//! * `ui_viewport` — offscreen 3D view, camera input, picking, overlays
//! * `ui_details`  — right-hand structure details / notes panel
//! * `ui_exam`     — exam setup modal, presets, runtime panel and results
//! * `ui_dialogs`  — landmark dialog, about, generic confirm helpers

mod ui_chrome;
mod ui_details;
mod ui_dialogs;
mod ui_exam;
mod ui_exam_runtime;
mod ui_viewport;

use crate::data::Loaded;
use crate::exam::{self, ExamSession, Phase, Tick};
use crate::icons::Icon;
use crate::store::{
    ExamConfig, ExamKind, Landmark, LandmarkKind, PoolMode, Store, default_store_path,
};
use crate::theme::{self, tr};
use crate::tree;
use anatomy_core::{Anatomy, Lang, OrbitCamera, SceneState, SearchHit};
use anatomy_data::LoadedPack;
use anatomy_grader::Grader;
use anatomy_render::Renderer;
use eframe::egui::{self, Align, Key, Layout, Margin, RichText};
use glam::Vec3;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Knife,
    Fade,
    Isolate,
    Landmark,
}

impl Tool {
    pub fn glyph(self) -> &'static str {
        match self {
            Tool::Select => "V",
            Tool::Knife => "K",
            Tool::Fade => "F",
            Tool::Isolate => "I",
            Tool::Landmark => "L",
        }
    }
    pub fn icon(self) -> Icon {
        match self {
            Tool::Select => Icon::Select,
            Tool::Knife => Icon::Knife,
            Tool::Fade => Icon::Fade,
            Tool::Isolate => Icon::Isolate,
            Tool::Landmark => Icon::Landmark,
        }
    }
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Tool::Select => tr(lang, "Select", "Chọn"),
            Tool::Knife => tr(lang, "Knife", "Dao mổ"),
            Tool::Fade => tr(lang, "Fade", "Làm mờ"),
            Tool::Isolate => tr(lang, "Isolate", "Cô lập"),
            Tool::Landmark => tr(lang, "Landmark", "Điểm mốc"),
        }
    }
    pub fn hint(self, lang: Lang) -> &'static str {
        if cfg!(target_os = "android") {
            return match self {
                Tool::Select => tr(
                    lang,
                    "Tap a structure to select it (double-tap to focus)",
                    "Chạm vào cấu trúc để chọn (chạm đúp để lấy nét)",
                ),
                Tool::Knife => tr(
                    lang,
                    "Tap a structure to hide it. Undo / Redo buttons sit in the 3D view corner",
                    "Chạm vào cấu trúc để ẩn. Nút Hoàn tác / Làm lại nằm ở góc khung 3D",
                ),
                Tool::Fade => tr(
                    lang,
                    "Tap a structure to toggle 30% fade. Undo / Redo buttons sit in the 3D view corner",
                    "Chạm vào cấu trúc để bật/tắt mờ 30%. Nút Hoàn tác / Làm lại nằm ở góc khung 3D",
                ),
                Tool::Isolate => tr(
                    lang,
                    "Tap a structure to show only it; tap it again or press Back to exit isolate",
                    "Chạm vào cấu trúc để chỉ hiện nó; chạm lại hoặc nhấn Quay lại để thoát",
                ),
                Tool::Landmark => tr(
                    lang,
                    "Tap a surface to drop a landmark pin",
                    "Chạm lên bề mặt để ghim điểm mốc",
                ),
            };
        }
        match self {
            Tool::Select => tr(
                lang,
                "Click a structure to select it (double-click to focus)",
                "Nhấp vào cấu trúc để chọn (nhấp đúp để lấy nét)",
            ),
            Tool::Knife => tr(
                lang,
                "Click a structure to hide it (only that structure). Ctrl+Z undo, Ctrl+Y / Ctrl+Shift+Z redo",
                "Nhấp vào cấu trúc để ẩn nó (chỉ cấu trúc đó). Ctrl+Z hoàn tác, Ctrl+Y / Ctrl+Shift+Z làm lại",
            ),
            Tool::Fade => tr(
                lang,
                "Click a structure to toggle 30% fade. Ctrl+Z undo, Ctrl+Y redo",
                "Nhấp vào cấu trúc để bật/tắt làm mờ 30%. Ctrl+Z hoàn tác, Ctrl+Y làm lại",
            ),
            Tool::Isolate => tr(
                lang,
                "Click a structure to show only it; click again or press Esc to exit isolate. Ctrl+Z undo, Ctrl+Y redo",
                "Nhấp vào cấu trúc để cô lập; nhấp lại hoặc nhấn Esc để thoát cô lập. Ctrl+Z hoàn tác, Ctrl+Y làm lại",
            ),
            Tool::Landmark => tr(
                lang,
                "Click a surface to drop a landmark pin",
                "Nhấp lên bề mặt để ghim điểm mốc",
            ),
        }
    }

    /// One-line usage hint for the viewport status strip.
    pub fn short_hint(self, lang: Lang) -> &'static str {
        if cfg!(target_os = "android") {
            return match self {
                Tool::Select => tr(
                    lang,
                    "Tap to select · double-tap to focus",
                    "Chạm để chọn · chạm đúp để lấy nét",
                ),
                Tool::Knife => tr(
                    lang,
                    "Tap to hide a structure · Undo / Redo in the corner",
                    "Chạm để ẩn cấu trúc · Hoàn tác / Làm lại ở góc",
                ),
                Tool::Fade => tr(
                    lang,
                    "Tap to toggle 30% fade",
                    "Chạm để bật/tắt mờ 30%",
                ),
                Tool::Isolate => tr(
                    lang,
                    "Tap to show only that structure · Back to exit",
                    "Chạm để chỉ hiện cấu trúc đó · Quay lại để thoát",
                ),
                Tool::Landmark => tr(
                    lang,
                    "Tap a surface to place a landmark pin",
                    "Chạm lên bề mặt để ghim điểm mốc",
                ),
            };
        }
        match self {
            Tool::Select => tr(
                lang,
                "Click to select · Double-click to focus",
                "Nhấp để chọn · Nhấp đúp để lấy nét",
            ),
            Tool::Knife => tr(
                lang,
                "Click to hide a structure · Ctrl+Z undo",
                "Nhấp để ẩn cấu trúc · Ctrl+Z hoàn tác",
            ),
            Tool::Fade => tr(
                lang,
                "Click to toggle 30% fade",
                "Nhấp để bật/tắt làm mờ 30%",
            ),
            Tool::Isolate => tr(
                lang,
                "Click to show only that structure · Esc to exit",
                "Nhấp để chỉ hiện cấu trúc đó · Esc để thoát",
            ),
            Tool::Landmark => tr(
                lang,
                "Click a surface to place a landmark pin",
                "Nhấp lên bề mặt để ghim điểm mốc",
            ),
        }
    }

    pub const ALL: [Tool; 5] = [
        Tool::Select,
        Tool::Knife,
        Tool::Fade,
        Tool::Isolate,
        Tool::Landmark,
    ];
}

/// Which tools are usable in an exam in the given phase (`None` = study mode).
/// Knife stays available while answering and in answer feedback so the student
/// can uncover structures; only Select is active after the exam is finished.
pub fn tool_allowed_for_phase(phase: Option<Phase>, tool: Tool) -> bool {
    match phase {
        None => true,
        Some(Phase::Answering | Phase::Feedback) => matches!(tool, Tool::Select | Tool::Knife),
        Some(Phase::Finished) => tool == Tool::Select,
    }
}

/// Whether scene undo/redo history may be edited outside study mode.
pub fn history_allowed_for_phase(phase: Option<Phase>) -> bool {
    !matches!(phase, Some(Phase::Finished))
}

pub enum LandmarkDlg {
    New {
        pos: [f32; 3],
        normal: [f32; 3],
        structure: u32,
        kind: LandmarkKind,
        name: String,
        note: String,
    },
    Edit {
        id: u32,
        kind: LandmarkKind,
        name: String,
        note: String,
    },
}

#[derive(Default, Clone, PartialEq, Eq)]
pub enum ExamPrompt {
    #[default]
    None,
    SaveAs {
        name: String,
        start_after: bool,
    },
    Rename {
        name: String,
    },
}

pub struct ExamRuntime {
    pub session: ExamSession,
    pub exit_confirm: bool,
    /// Offline grader built once per exam session from the loaded pack.
    pub grader: Option<Grader>,
    /// Writing: text currently typed in the answer box.
    pub draft: String,
    /// Multiple choice: selected option id, if any.
    pub selected_choice: Option<u32>,
}

/// Study-mode scene/camera state saved when an exam starts so leaving the exam
/// returns the user to exactly where they were.
pub struct StudyRestore {
    pub scene: SceneState,
    pub target_goal: Vec3,
    pub yaw_goal: f32,
    pub pitch_goal: f32,
    pub distance_goal: f32,
}

/// Z-Anatomy ships helper overlays (insertion sheets, joint markers, skin
/// regions and reference planes) that bury the anatomical figure at first
/// sight. They remain one click away in the tree / system chips; a new session
/// starts on the clean musculoskeletal + organ view.
pub const DEFAULT_HIDDEN_ROOTS: &[&str] = &[
    "Muscular insertions",
    "Joints",
    "Regions of human body",
    "Reference lines, planes & movements",
];

pub fn apply_default_visibility(anatomy: &Anatomy, scene: &mut SceneState) {
    for &r in &anatomy.roots {
        let Some(node) = anatomy.nodes.get(r as usize) else {
            continue;
        };
        let overlay = node.kind == anatomy_core::NodeKind::Reference
            || DEFAULT_HIDDEN_ROOTS
                .iter()
                .any(|n| node.name_en.eq_ignore_ascii_case(n));
        if overlay {
            scene.set_node_visible(anatomy, r, false);
        }
    }
    // Hide the dense fascia sheets so the muscle bellies underneath are what
    // the student sees first (fascia stays one click away).
    for (i, node) in anatomy.nodes.iter().enumerate() {
        if node.slug.eq_ignore_ascii_case("fascia") {
            scene.set_node_visible(anatomy, i as u32, false);
        }
    }
}

/// Hide every reference node (lines, planes, movements, orientations, ...).
pub fn hide_reference_nodes(anatomy: &Anatomy, scene: &mut SceneState) {
    for (i, node) in anatomy.nodes.iter().enumerate() {
        if node.kind == anatomy_core::NodeKind::Reference {
            scene.set_node_visible(anatomy, i as u32, false);
        }
    }
}

/// Reset the scene to the clean default anatomy view (all systems visible,
/// helper overlays/fascia/reference nodes hidden), with no selection / hover /
/// fade / isolate and a fresh knife history. Used by the viewport "Show all"
/// action and by exam start / wrong-answer review.
pub fn reset_scene(anatomy: &Anatomy, scene: &mut SceneState) {
    scene.show_all();
    scene.select(None);
    scene.set_hovered(None);
    apply_default_visibility(anatomy, scene);
    hide_reference_nodes(anatomy, scene);
}

/// Per-question exam reset: restore only the systems that are currently
/// visible (undo knife cuts / fades on them), keep every hidden system exactly
/// as the student left it, re-hide default overlays/reference helpers and clear
/// the undo history.
pub fn reset_visible_systems(anatomy: &Anatomy, scene: &mut SceneState) {
    // Leaving isolate first restores the snapshot taken before isolating, so
    // systems that were hidden before stay hidden with their state intact.
    if scene.is_isolating().is_some() {
        scene.exit_isolate();
    }
    let counts = tree::visibility_counts(anatomy, scene);
    // Helper nodes (reference overlays, dense fascia sheets) that were hidden
    // before this reset must stay hidden if the student did not turn them on.
    let helper_hidden: Vec<u32> = anatomy
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            node.kind == anatomy_core::NodeKind::Reference
                || node.slug.eq_ignore_ascii_case("fascia")
        })
        .filter_map(|(i, _)| {
            let (vis, total) = counts.get(i).copied().unwrap_or((0, 0));
            (total > 0 && vis == 0).then_some(i as u32)
        })
        .collect();
    let mut visible_ids: Vec<u32> = Vec::new();
    for &root in &anatomy.roots {
        let (vis, total) = counts.get(root as usize).copied().unwrap_or((0, 0));
        if total == 0 || vis == 0 {
            continue;
        }
        visible_ids.extend(tree::root_structure_ids(anatomy, root));
    }
    scene.reset_structures(&visible_ids);
    for node in helper_hidden {
        scene.set_node_visible(anatomy, node, false);
    }
    scene.select(None);
    scene.set_hovered(None);
}

/// Turn a structure's whole system back on when it is completely hidden, so
/// the Writing / Multiple-choice prompt has a visible highlighted target.
pub fn show_structure_system_if_hidden(anatomy: &Anatomy, scene: &mut SceneState, id: u32) {
    if let Some(root) = tree::root_of_structure(anatomy, id) {
        let ids = tree::root_structure_ids(anatomy, root);
        if !ids.is_empty() && ids.iter().all(|&sid| !scene.is_visible(sid)) {
            scene.set_node_visible(anatomy, root, true);
        }
    }
    // Safety net for default-hidden sub-nodes (e.g. fascia) inside a visible
    // system: the highlighted target itself must always be rendered.
    if anatomy.structures.get(id as usize).is_some() && !scene.is_visible(id) {
        scene.set_visible(id, true);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NavMode {
    Tree,
    Levels,
}

/// Stable store key for a system (independent of display order).
pub fn system_level_key(sys: &anatomy_core::SystemInfo) -> String {
    format!("sys:{}", sys.number)
}

/// Stage reported by the background pack loader.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoadStage {
    /// Android only: copying the bundled pack out of the APK (0..=100%).
    Preparing(u8),
    /// Parsing metadata and geometry.
    Loading,
}

/// Messages sent from the loader thread to the UI.
pub enum LoadMsg {
    Stage(LoadStage),
    Done(Result<LoadedPack, String>),
}

pub struct App {
    pub lang: Lang,

    // ---- loading / GPU -------------------------------------------------
    pub rx: Option<Receiver<LoadMsg>>,
    pub load_stage: LoadStage,
    pub data: Option<Loaded>,
    pub renderer: Option<Renderer>,
    pub tex_id: Option<egui::TextureId>,
    pub tex_size: (u32, u32),
    pub load_err: Option<String>,

    // ---- scene ---------------------------------------------------------
    pub cam: OrbitCamera,
    pub scene: SceneState,
    pub tool: Tool,

    // ---- sidebar state -------------------------------------------------
    pub nav_mode: NavMode,
    /// Root node whose structures are open in the second chooser pane.
    pub active_system: Option<u32>,
    /// Expanded folder nodes inside the second chooser pane.
    pub sys_tree_expanded: HashSet<u32>,
    /// Structure to reveal in the system pane on the next render.
    pub sys_scroll_to: Option<u32>,
    pub search_query: String,
    pub search_results: Vec<SearchHit>,
    pub search_dirty: bool,
    pub filter_systems: HashSet<u16>,
    pub only_visible: bool,
    pub filters_open: bool,
    /// User-controlled details panel; selecting a structure never auto-opens it.
    pub inspector_open: bool,
    pub help_open: bool,

    // ---- store ---------------------------------------------------------
    pub store: Store,
    pub store_path: PathBuf,
    pub show_about: bool,
    pub show_settings: bool,

    // ---- landmark dialog ----------------------------------------------
    pub landmark_dlg: Option<LandmarkDlg>,

    // ---- exam setup / runtime -----------------------------------------
    pub exam_cfg: ExamConfig,
    pub preset_idx: Option<usize>,
    pub preset_base: Option<ExamConfig>,
    pub exam_dialog_open: bool,
    pub spec_expanded: HashSet<u32>,
    pub spec_checked: HashSet<String>,
    pub exam_prompt: ExamPrompt,
    pub confirm_start_save: bool,
    pub exam: Option<ExamRuntime>,
    pub study_restore: Option<StudyRestore>,
    /// Whether the exam panel's whole-system show/hide list is expanded.
    pub exam_systems_open: bool,

    // ---- viewport interaction caches ----------------------------------
    pub last_hover_pick: Option<((f32, f32), Instant)>,
    pub last_hover_pos: Option<(f32, f32)>,
    /// True while the last frame was rendered in low-cost moving mode.
    pub fast_render_active: bool,
    /// Last measured outer width of the left sidebar (keeps it from growing
    /// while the soft keyboard is open on Android).
    pub left_panel_width: f32,
    #[cfg(target_os = "android")]
    pub last_screen_log: Option<(u32, u32, u32)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::setup(&cc.egui_ctx);
        crate::android_ime::init(&cc.egui_ctx);
        let store_path = default_store_path();
        let store = Store::load(&store_path);
        let lang = match store.settings.lang.as_str() {
            "vi" => Lang::Vi,
            _ => Lang::En,
        };
        let (tx, rx) = channel::<LoadMsg>();
        let pack_dir = resolve_pack_dir();
        let initial_stage = if cfg!(target_os = "android") {
            LoadStage::Preparing(0)
        } else {
            LoadStage::Loading
        };
        log::info!("loading pack from {}", pack_dir.display());
        std::thread::spawn(move || {
            let t = Instant::now();
            #[cfg(target_os = "android")]
            {
                if let Err(e) = crate::platform::prepare_pack(&mut |pct| {
                    let _ = tx.send(LoadMsg::Stage(LoadStage::Preparing(pct)));
                }) {
                    log::error!("preparing bundled pack failed: {e:#}");
                    let _ = tx.send(LoadMsg::Done(Err(format!("{e:#}"))));
                    return;
                }
            }
            let _ = tx.send(LoadMsg::Stage(LoadStage::Loading));
            let res = anatomy_data::loader::load_pack(&pack_dir).map_err(|e| format!("{e:#}"));
            match &res {
                Ok(p) => log::info!(
                    "pack '{}' loaded in {:.2}s ({} structures)",
                    p.anatomy.pack_id,
                    t.elapsed().as_secs_f32(),
                    p.anatomy.structures.len()
                ),
                Err(e) => log::error!("pack load failed: {e}"),
            }
            let _ = tx.send(LoadMsg::Done(res));
        });

        let preset_idx = if store.presets.is_empty() {
            None
        } else {
            Some(0)
        };
        let exam_cfg = preset_idx
            .map(|i| store.presets[i].config.clone())
            .unwrap_or_default();
        let spec_checked: HashSet<String> = exam_cfg.spec_checked.iter().cloned().collect();
        let preset_base = preset_idx.map(|i| store.presets[i].config.clone());
        let nav_mode = if store.settings.nav_mode == "levels" {
            NavMode::Levels
        } else {
            NavMode::Tree
        };

        Self {
            lang,
            rx: Some(rx),
            load_stage: initial_stage,
            data: None,
            renderer: None,
            tex_id: None,
            tex_size: (0, 0),
            load_err: None,
            cam: OrbitCamera::new(Vec3::new(0.0, 0.0, 0.9), 3.0),
            scene: SceneState::new(0),
            tool: Tool::Select,
            nav_mode,
            active_system: None,
            sys_tree_expanded: HashSet::new(),
            sys_scroll_to: None,
            search_query: String::new(),
            search_results: Vec::new(),
            search_dirty: true,
            filter_systems: HashSet::new(),
            only_visible: false,
            filters_open: false,
            inspector_open: false,
            help_open: false,
            store,
            store_path,
            show_about: false,
            show_settings: false,
            landmark_dlg: None,
            exam_cfg,
            preset_idx,
            preset_base,
            exam_dialog_open: false,
            spec_expanded: HashSet::new(),
            spec_checked,
            exam_prompt: ExamPrompt::None,
            confirm_start_save: false,
            exam: None,
            study_restore: None,
            exam_systems_open: true,
            last_hover_pick: None,
            last_hover_pos: None,
            fast_render_active: false,
            left_panel_width: 0.0,
            #[cfg(target_os = "android")]
            last_screen_log: None,
        }
    }

    pub fn exam_active(&self) -> bool {
        self.exam.is_some()
    }

    pub fn modal_open(&self) -> bool {
        self.exam_dialog_open
            || self.exam_prompt != ExamPrompt::None
            || self.confirm_start_save
            || self.landmark_dlg.is_some()
            || self.show_about
            || self.exam.as_ref().map_or(false, |e| e.exit_confirm)
    }

    pub fn save_store(&mut self) {
        let lang = if self.lang == Lang::Vi { "vi" } else { "en" };
        self.store.settings.lang = lang.to_owned();
        self.store.settings.nav_mode = match self.nav_mode {
            NavMode::Tree => "tree",
            NavMode::Levels => "levels",
        }
        .to_owned();
        self.store.save(&self.store_path);
    }

    pub fn system_level(&self, si: usize) -> u8 {
        let Some(data) = self.data.as_ref() else {
            return 5;
        };
        let Some(sys) = data.anatomy().systems.get(si) else {
            return 5;
        };
        self.store
            .settings
            .system_levels
            .get(&system_level_key(sys))
            .copied()
            .unwrap_or(5)
            .clamp(0, 5)
    }

    fn compute_level_changes(&self, si: usize, level: u8) -> Option<(String, Vec<(u32, bool)>)> {
        let data = self.data.as_ref()?;
        let anatomy = data.anatomy();
        if !anatomy.has_detail_levels() {
            return None;
        }
        let sys = anatomy.systems.get(si)?;
        let key = system_level_key(sys);
        let mut levels: Vec<u8> = (0..anatomy.systems.len())
            .map(|i| {
                if i == si {
                    level.clamp(0, 5)
                } else {
                    self.system_level(i)
                }
            })
            .collect();
        if levels.len() != anatomy.systems.len() {
            levels.resize(anatomy.systems.len(), 5);
        }
        let mut changes = Vec::new();
        for (idx, s) in anatomy.structures.iter().enumerate() {
            if !s.systems.contains(&(si as u16)) {
                continue;
            }
            let max_level = s
                .systems
                .iter()
                .filter_map(|&x| levels.get(x as usize).copied())
                .max()
                .unwrap_or(5);
            changes.push((idx as u32, s.detail_level <= max_level));
        }
        Some((key, changes))
    }

    pub fn set_system_level(&mut self, si: usize, level: u8) {
        let level = level.clamp(0, 5);
        let Some((key, changes)) = self.compute_level_changes(si, level) else {
            return;
        };
        self.store.settings.system_levels.insert(key, level);
        self.scene.apply_visibility_batch(&changes);
        self.save_store();
    }

    pub fn set_all_system_levels(&mut self, level: u8) {
        let level = level.clamp(0, 5);
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let anatomy = data.anatomy();
        if !anatomy.has_detail_levels() {
            return;
        }
        let keys: Vec<String> = anatomy.systems.iter().map(system_level_key).collect();
        let mut changes = Vec::new();
        for (idx, s) in anatomy.structures.iter().enumerate() {
            if s.systems.is_empty() {
                continue;
            }
            changes.push((idx as u32, s.detail_level <= level));
        }
        for key in keys {
            self.store.settings.system_levels.insert(key, level);
        }
        self.scene.apply_visibility_batch(&changes);
        self.save_store();
    }

    /// Apply stored per-system levels on startup/load for systems that were
    /// explicitly configured by the user (does not override default-hidden
    /// systems the user never touched).
    fn apply_saved_levels_on_load(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let anatomy = data.anatomy();
        if !anatomy.has_detail_levels() {
            if self.nav_mode == NavMode::Levels {
                self.nav_mode = NavMode::Tree;
                self.store.settings.nav_mode = "tree".into();
            }
            return;
        }
        if self.store.settings.system_levels.is_empty() {
            return;
        }
        // If Levels mode was saved but the pack has no levels, handled above.
        let levels: Vec<u8> = anatomy
            .systems
            .iter()
            .enumerate()
            .map(|(i, sys)| {
                self.store
                    .settings
                    .system_levels
                    .get(&system_level_key(sys))
                    .copied()
                    .unwrap_or(self.system_level(i))
                    .clamp(0, 5)
            })
            .collect();
        let saved_keys: std::collections::HashSet<&str> = self
            .store
            .settings
            .system_levels
            .keys()
            .map(String::as_str)
            .collect();
        let mut changes = Vec::new();
        for (idx, s) in anatomy.structures.iter().enumerate() {
            let touches_saved = s.systems.iter().any(|&si| {
                anatomy
                    .systems
                    .get(si as usize)
                    .map(|sys| saved_keys.contains(system_level_key(sys).as_str()))
                    .unwrap_or(false)
            });
            if !touches_saved {
                continue;
            }
            let max_level = s
                .systems
                .iter()
                .filter_map(|&si| levels.get(si as usize).copied())
                .max()
                .unwrap_or(5);
            changes.push((idx as u32, s.detail_level <= max_level));
        }
        self.scene.apply_visibility_batch(&changes);
    }

    /// Re-apply the current detail-level visibility for every system structure
    /// (used after the viewport "Show all" action while not in an exam).
    pub fn reapply_levels_after_reset(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let anatomy = data.anatomy();
        if !anatomy.has_detail_levels() {
            return;
        }
        let levels: Vec<u8> = (0..anatomy.systems.len())
            .map(|i| self.system_level(i))
            .collect();
        let mut changes = Vec::new();
        for (idx, s) in anatomy.structures.iter().enumerate() {
            if s.systems.is_empty() {
                continue;
            }
            let max_level = s
                .systems
                .iter()
                .filter_map(|&si| levels.get(si as usize).copied())
                .max()
                .unwrap_or(5);
            changes.push((idx as u32, s.detail_level <= max_level));
        }
        self.scene.apply_visibility_batch(&changes);
    }

    pub fn exam_phase(&self) -> Option<Phase> {
        self.exam.as_ref().map(|e| e.session.phase)
    }

    pub fn tool_allowed(&self, tool: Tool) -> bool {
        tool_allowed_for_phase(self.exam_phase(), tool)
    }

    pub fn history_allowed(&self) -> bool {
        history_allowed_for_phase(self.exam_phase())
    }

    pub fn undo_scene(&mut self) -> bool {
        if self.history_allowed() {
            self.scene.undo()
        } else {
            false
        }
    }

    pub fn redo_scene(&mut self) -> bool {
        if self.history_allowed() {
            self.scene.redo()
        } else {
            false
        }
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if !self.tool_allowed(tool) {
            return;
        }
        self.tool = tool;
        if tool != Tool::Select {
            self.scene.set_hovered(None);
        }
    }

    pub fn focus_structure(&mut self, id: u32) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let Some(s) = data.anatomy().structures.get(id as usize) else {
            return;
        };
        let b = &s.bbox;
        let center = Vec3::from_array(b.center());
        let radius = b.radius().clamp(0.025, 1.2);
        self.cam.focus(center, radius);
    }

    pub fn select_structure(&mut self, id: u32, focus: bool) {
        // If the structure is below the active detail level, raise its system
        // level(s) so it becomes visible (and consistent in both modes).
        let mut raise: Vec<(usize, u8)> = Vec::new();
        if let Some(data) = self.data.as_ref() {
            let anatomy = data.anatomy();
            if anatomy.has_detail_levels() {
                if let Some(s) = anatomy.structures.get(id as usize) {
                    let need = s.detail_level;
                    for &si in &s.systems {
                        let si = si as usize;
                        if self.system_level(si) < need && !raise.iter().any(|&(x, _)| x == si) {
                            raise.push((si, need));
                        }
                    }
                }
            }
        }
        for (si, lvl) in raise {
            self.set_system_level(si, lvl);
        }
        self.scene.set_visible(id, true);
        self.scene.select(Some(id));
        if focus {
            self.focus_structure(id);
        }
    }

    pub fn on_pack_loaded(&mut self, pack: LoadedPack) {
        let loaded = Loaded::new(pack);
        let b = loaded.bounds;
        let center = Vec3::from_array(b.center());
        let radius = b.radius().max(0.4);
        let half_fov = 18f32.to_radians();
        let dist = (radius / half_fov.tan()) * 1.08;
        let mut cam = OrbitCamera::new(center, dist);
        cam.set_home_orientation(0.32, 0.05);
        self.cam = cam;

        let n = loaded.anatomy().structures.len();
        self.scene = SceneState::new(n);
        apply_default_visibility(loaded.anatomy(), &mut self.scene);
        self.active_system = None;
        self.sys_tree_expanded.clear();
        self.sys_scroll_to = None;
        self.spec_expanded = tree::expand_all(loaded.anatomy());
        self.search_dirty = true;
        self.last_hover_pick = None;

        // Validate / normalize the editor config for this anatomy.
        if let Some(idx) = self.preset_idx {
            if idx < self.store.presets.len() {
                let mut cfg = self.store.presets[idx].config.clone();
                exam::normalize_config(loaded.anatomy(), &mut cfg);
                self.exam_cfg = cfg.clone();
                self.spec_checked = cfg.spec_checked.iter().cloned().collect();
                self.preset_base = Some(cfg);
            }
        } else {
            let anatomy = loaded.anatomy();
            if self.exam_cfg.systems.is_empty() && !anatomy.systems.is_empty() {
                self.exam_cfg.systems.push(0);
            }
            exam::normalize_config(anatomy, &mut self.exam_cfg);
            self.spec_checked = self.exam_cfg.spec_checked.iter().cloned().collect();
            self.preset_base = None;
        }
        self.data = Some(loaded);
        self.apply_saved_levels_on_load();
    }

    // =====================================================================
    // Exam config helpers
    // =====================================================================

    pub fn snapshot_config(&self) -> ExamConfig {
        let mut c = self.exam_cfg.clone();
        c.spec_checked = self.spec_checked.iter().cloned().collect();
        c.spec_checked.sort();
        c.systems.sort_unstable();
        c.systems.dedup();
        c
    }

    pub fn preset_dirty(&self) -> bool {
        match &self.preset_base {
            Some(base) => {
                let mut b = base.clone();
                b.spec_checked.sort();
                b.systems.sort_unstable();
                self.snapshot_config() != b
            }
            None => true,
        }
    }

    pub fn apply_preset(&mut self, idx: usize) {
        let Some(p) = self.store.presets.get(idx) else {
            return;
        };
        let mut cfg = p.config.clone();
        if let Some(d) = self.data.as_ref() {
            exam::normalize_config(d.anatomy(), &mut cfg);
        }
        self.exam_cfg = cfg.clone();
        self.spec_checked = cfg.spec_checked.iter().cloned().collect();
        self.preset_idx = Some(idx);
        self.preset_base = Some(cfg);
    }

    pub fn delete_preset(&mut self, idx: usize) {
        if idx < self.store.presets.len() {
            self.store.presets.remove(idx);
            self.save_store();
        }
        self.preset_idx = None;
        self.preset_base = None;
    }

    pub fn toggle_system(&mut self, sys: u16) {
        let mut next = self.exam_cfg.systems.clone();
        if let Some(pos) = next.iter().position(|&s| s == sys) {
            next.remove(pos);
        } else {
            next.push(sys);
        }
        if let Some(d) = self.data.as_ref() {
            exam::reconfigure_systems(d.anatomy(), &mut self.exam_cfg, next);
        } else {
            self.exam_cfg.systems = next;
        }
    }

    /// Check every region of the current System-mode selection.
    pub fn system_select_all(&mut self) {
        let Some(d) = self.data.as_ref() else {
            return;
        };
        let anatomy = d.anatomy();
        let systems = self.exam_cfg.systems.clone();
        self.exam_cfg.regions_by_system.clear();
        match systems.len() {
            0 => {
                self.exam_cfg.regions_shared.clear();
            }
            1 => {
                let s = systems[0];
                self.exam_cfg.regions_shared.clear();
                self.exam_cfg
                    .regions_by_system
                    .push((s, exam::system_regions(anatomy, &[s])));
            }
            _ => {
                let shared = exam::shared_regions(anatomy, &systems);
                let shared_set: std::collections::HashSet<u32> = shared.iter().copied().collect();
                self.exam_cfg.regions_shared = shared;
                for &s in &systems {
                    let own: Vec<u32> = exam::system_regions(anatomy, &[s])
                        .into_iter()
                        .filter(|r| !shared_set.contains(r))
                        .collect();
                    self.exam_cfg.regions_by_system.push((s, own));
                }
            }
        }
    }

    /// Uncheck every region of the current System-mode selection.
    pub fn system_deselect_all(&mut self) {
        let systems = self.exam_cfg.systems.clone();
        self.exam_cfg.regions_shared.clear();
        self.exam_cfg.regions_by_system.clear();
        for &s in &systems {
            self.exam_cfg.regions_by_system.push((s, Vec::new()));
        }
    }

    pub fn toggle_mode(&mut self, mode: PoolMode) {
        self.exam_cfg.mode = mode;
        if mode == PoolMode::Specification && self.spec_checked.is_empty() {
            self.spec_select_all();
        }
        if mode == PoolMode::System {
            if let Some(d) = self.data.as_ref() {
                exam::normalize_config(d.anatomy(), &mut self.exam_cfg);
            }
        }
    }

    pub fn spec_select_all(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        self.spec_checked = data
            .anatomy()
            .structures
            .iter()
            .map(|s| s.slug.clone())
            .collect();
    }

    pub fn spec_clear_all(&mut self) {
        self.spec_checked.clear();
    }

    // =====================================================================
    // Exam lifecycle
    // =====================================================================

    pub fn try_start_exam(&mut self) {
        let needs_save = self.preset_idx.is_none() || self.preset_dirty();
        if needs_save {
            self.confirm_start_save = true;
        } else {
            self.begin_exam();
        }
    }

    pub fn begin_exam(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let cfg = self.snapshot_config();
        let pool = exam::collect_pool(data.anatomy(), &cfg, &self.store.landmarks);
        if pool.total() == 0 {
            return;
        }
        let kind = cfg.kind;
        let grader = Some(crate::exam_grader::build_grader(data.anatomy()));
        let questions = exam::build_questions(
            data.anatomy(),
            &pool,
            &self.store.landmarks,
            kind,
            grader.as_ref(),
        );
        self.exam_dialog_open = false;
        self.confirm_start_save = false;
        self.exam_prompt = ExamPrompt::None;

        // Remember where the student was so leaving the exam restores it.
        if self.study_restore.is_none() {
            self.study_restore = Some(StudyRestore {
                scene: self.scene.clone(),
                target_goal: self.cam.target_goal,
                yaw_goal: self.cam.yaw_goal,
                pitch_goal: self.cam.pitch_goal,
                distance_goal: self.cam.distance_goal,
            });
        }

        // Scene resets to the exam default at exam start: all anatomy visible
        // (reference helpers hidden), no fade, no isolate, nothing selected,
        // camera home.
        if let Some(data) = self.data.as_ref() {
            reset_scene(data.anatomy(), &mut self.scene);
        } else {
            self.scene.show_all();
            self.scene.select(None);
            self.scene.set_hovered(None);
        }
        self.cam.reset();
        self.tool = Tool::Select;
        self.exam_systems_open = true;
        self.last_hover_pick = None;
        self.landmark_dlg = None;

        self.exam = Some(ExamRuntime {
            session: ExamSession::new(cfg, questions),
            exit_confirm: false,
            grader,
            draft: String::new(),
            selected_choice: None,
        });
        if kind != ExamKind::Locate {
            self.ensure_prompt_target_visible();
        }
    }

    /// Writing / Multiple choice highlight the current structure, so make sure
    /// its system is turned on if it was hidden.
    fn ensure_prompt_target_visible(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let target = self.exam.as_ref().and_then(|e| {
            if e.session.config.kind == ExamKind::Locate || e.session.phase != Phase::Answering {
                return None;
            }
            e.session.current().and_then(|q| q.structure_target())
        });
        if let Some(target) = target {
            show_structure_system_if_hidden(data.anatomy(), &mut self.scene, target);
        }
    }

    pub fn submit_answer(&mut self, timed_out: bool) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let selected = self.scene.selected;
        let Some(exam) = self.exam.as_mut() else {
            return;
        };
        let kind = exam.session.config.kind;
        let point = exam.session.chosen_point;
        let is_landmark = exam.session.current().map_or(false, |q| q.is_landmark());
        let input = if is_landmark {
            crate::exam::AnswerInput::Point(point)
        } else {
            match kind {
                ExamKind::Locate => crate::exam::AnswerInput::Picked(selected),
                ExamKind::MultipleChoice => {
                    crate::exam::AnswerInput::Choice(exam.selected_choice)
                }
                ExamKind::Writing => crate::exam::AnswerInput::Text(exam.draft.as_str()),
            }
        };
        let ExamRuntime {
            session,
            grader,
            ..
        } = exam;
        session.submit(data.anatomy(), input, timed_out, grader.as_ref());
    }

    pub fn advance_question(&mut self) {
        let Some(exam) = self.exam.as_mut() else {
            return;
        };
        if exam.session.phase != Phase::Feedback {
            return;
        }
        exam.session.next();
        exam.draft.clear();
        exam.selected_choice = None;
        // Reset only systems that are currently visible; hidden systems keep
        // their cuts / fades exactly as the student left them.
        if let Some(data) = self.data.as_ref() {
            reset_visible_systems(data.anatomy(), &mut self.scene);
        } else {
            self.scene.select(None);
            self.scene.set_hovered(None);
        }
        // Start each question with Select active so a Knife left over from
        // exploring the previous feedback does not swallow the answer click.
        self.tool = Tool::Select;
        self.last_hover_pick = None;
        self.ensure_prompt_target_visible();
    }

    pub fn review_wrong(&mut self) {
        let Some(exam) = self.exam.as_ref() else {
            return;
        };
        let wrong = exam.session.wrong_questions();
        if wrong.is_empty() {
            return;
        }
        let cfg = exam.session.config.clone();
        let kind = cfg.kind;
        if let Some(data) = self.data.as_ref() {
            reset_scene(data.anatomy(), &mut self.scene);
        } else {
            self.scene.show_all();
            self.scene.select(None);
            self.scene.set_hovered(None);
        }
        self.cam.reset();
        self.tool = Tool::Select;
        self.exam_systems_open = true;
        self.last_hover_pick = None;
        let grader = self.exam.take().and_then(|e| e.grader);
        self.exam = Some(ExamRuntime {
            session: ExamSession::new(cfg, wrong),
            exit_confirm: false,
            grader,
            draft: String::new(),
            selected_choice: None,
        });
        if kind != ExamKind::Locate {
            self.ensure_prompt_target_visible();
        }
    }

    pub fn exit_exam(&mut self) {
        self.exam = None;
        self.tool = Tool::Select;
        self.scene.set_hovered(None);
        self.last_hover_pick = None;
        self.last_hover_pos = None;
        if let Some(restore) = self.study_restore.take() {
            let selected = restore.scene.selected;
            self.scene = restore.scene;
            self.scene.set_hovered(None);
            self.scene.select(selected);
            self.cam.target_goal = restore.target_goal;
            self.cam.yaw_goal = restore.yaw_goal;
            self.cam.pitch_goal = restore.pitch_goal;
            self.cam.distance_goal = restore.distance_goal;
        } else {
            self.scene.select(None);
        }
    }

    // =====================================================================
    // Landmarks
    // =====================================================================

    pub fn open_new_landmark(&mut self, structure: u32, pos: [f32; 3], normal: [f32; 3]) {
        self.landmark_dlg = Some(LandmarkDlg::New {
            pos,
            normal,
            structure,
            kind: LandmarkKind::Note,
            name: String::new(),
            note: String::new(),
        });
    }

    pub fn open_edit_landmark(&mut self, id: u32) {
        if let Some(l) = self.store.landmarks.iter().find(|l| l.id == id) {
            self.landmark_dlg = Some(LandmarkDlg::Edit {
                id: l.id,
                kind: l.kind,
                name: l.name.clone(),
                note: l.note.clone(),
            });
        }
    }

    /// Commit the landmark dialog. `dlg` is consumed.
    pub fn commit_landmark(&mut self, dlg: LandmarkDlg) {
        match dlg {
            LandmarkDlg::New {
                pos,
                normal,
                structure,
                kind,
                name,
                note,
            } => {
                let Some(data) = self.data.as_ref() else {
                    return;
                };
                let anatomy = data.anatomy();
                let Some(s) = anatomy.structures.get(structure as usize) else {
                    return;
                };
                let id = self
                    .store
                    .next_landmark_id
                    .max(self.store.landmarks.iter().map(|l| l.id).max().unwrap_or(0) + 1);
                self.store.next_landmark_id = id + 1;
                let sys = s
                    .systems
                    .first()
                    .map(|&i| anatomy.system_name(i, self.lang))
                    .unwrap_or_default();
                let entry = Landmark {
                    id,
                    name: name.trim().to_owned(),
                    note,
                    structure_slug: s.slug.clone(),
                    structure_name: anatomy.structure_name(structure, self.lang),
                    system_name: sys,
                    pos,
                    normal,
                    kind,
                };
                self.store.landmarks.push(entry);
                self.save_store();
            }
            LandmarkDlg::Edit {
                id,
                kind,
                name,
                note,
            } => {
                if let Some(l) = self.store.landmarks.iter_mut().find(|l| l.id == id) {
                    l.kind = kind;
                    l.name = name.trim().to_owned();
                    l.note = note;
                }
                self.save_store();
            }
        }
    }

    pub fn delete_landmark(&mut self, id: u32) {
        self.store.landmarks.retain(|l| l.id != id);
        self.save_store();
    }

    // =====================================================================
    // Shortcuts
    // =====================================================================

    pub fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if self.modal_open() || self.data.is_none() {
            if !self.modal_open() {
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    self.scene.select(None);
                }
            }
            return;
        }
        if self.help_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.help_open = false;
            return;
        }
        let (undo, redo) = ctx.input(|i| {
            let m = i.modifiers;
            let undo = m.command && !m.shift && !m.alt && i.key_pressed(Key::Z);
            let redo = m.command
                && !m.alt
                && ((m.shift && i.key_pressed(Key::Z)) || (!m.shift && i.key_pressed(Key::Y)));
            (undo, redo)
        });
        if undo || redo {
            // History is editable in study mode and during exam answering /
            // feedback (the same phases where Knife is usable).
            if undo {
                self.undo_scene();
            } else {
                self.redo_scene();
            }
            return;
        }
        let keys = ctx.input(|i| {
            let plain = !i.modifiers.command && !i.modifiers.alt;
            (
                plain && i.key_pressed(Key::V),
                plain && i.key_pressed(Key::K),
                plain && i.key_pressed(Key::F),
                plain && i.key_pressed(Key::I),
                plain && i.key_pressed(Key::L),
                plain && i.key_pressed(Key::Escape),
                plain && i.key_pressed(Key::Enter),
            )
        });
        if keys.0 {
            self.set_tool(Tool::Select);
        }
        if keys.1 {
            self.set_tool(Tool::Knife);
        }
        if keys.2 {
            self.set_tool(Tool::Fade);
        }
        if keys.3 {
            self.set_tool(Tool::Isolate);
        }
        if keys.4 {
            self.set_tool(Tool::Landmark);
        }
        if keys.5 {
            if self.scene.is_isolating().is_some() {
                self.scene.exit_isolate();
            } else {
                self.scene.select(None);
            }
        }
        if keys.6 {
            if let Some(exam) = self.exam.as_ref() {
                match exam.session.phase {
                    Phase::Answering => {
                        let kind = exam.session.config.kind;
                        let ready = match exam.session.current() {
                            Some(crate::exam::Question::Structure { .. }) => match kind {
                                ExamKind::Locate => self.scene.selected.is_some(),
                                ExamKind::Writing => !exam.draft.trim().is_empty(),
                                ExamKind::MultipleChoice => exam.selected_choice.is_some(),
                            },
                            Some(crate::exam::Question::Landmark { .. }) => {
                                exam.session.chosen_point.is_some()
                            }
                            None => false,
                        };
                        if ready {
                            self.submit_answer(false);
                        }
                    }
                    Phase::Feedback => self.advance_question(),
                    Phase::Finished => {}
                }
            }
        }
        self.refresh_search();
    }

    pub fn refresh_search(&mut self) {
        if !self.search_dirty {
            return;
        }
        self.search_dirty = false;
        if self.search_query.trim().is_empty() {
            self.search_results.clear();
            return;
        }
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let systems: Vec<u16> = self.filter_systems.iter().copied().collect();
        let scene = if self.only_visible {
            Some((&self.scene, self.only_visible))
        } else {
            None
        };
        self.search_results =
            data.search
                .search(data.anatomy(), &self.search_query, &systems, scene, 200);
    }
}

fn resolve_pack_dir() -> PathBuf {
    if let Some(dir) = crate::platform::pack_dir() {
        return dir;
    }
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--pack" && i + 1 < args.len() {
            return PathBuf::from(&args[i + 1]);
        }
        i += 1;
    }
    if let Ok(p) = std::env::var("RUSTONANA_PACK") {
        let p = PathBuf::from(p);
        if p.exists() {
            return p;
        }
    }
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        cands.push(cwd.join("assets").join("packs").join("za-anatomy"));
        cands.push(cwd.join("packs").join("za-anatomy"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("assets").join("packs").join("za-anatomy"));
            cands.push(dir.join("packs").join("za-anatomy"));
            cands.push(
                dir.join("..")
                    .join("..")
                    .join("assets")
                    .join("packs")
                    .join("za-anatomy"),
            );
            cands.push(
                dir.join("..")
                    .join("..")
                    .join("..")
                    .join("assets")
                    .join("packs")
                    .join("za-anatomy"),
            );
        }
    }
    for c in &cands {
        if c.join("anatomy.json").exists() {
            return c.clone();
        }
    }
    cands
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("assets").join("packs").join("za-anatomy"))
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Poll the background pack loader.
        if self.rx.is_some() {
            enum Ev {
                Stage(LoadStage),
                Done(Result<LoadedPack, String>),
                Empty,
                Gone,
            }
            let mut events = Vec::new();
            if let Some(rx) = &self.rx {
                loop {
                    match rx.try_recv() {
                        Ok(LoadMsg::Stage(stage)) => events.push(Ev::Stage(stage)),
                        Ok(LoadMsg::Done(res)) => {
                            events.push(Ev::Done(res));
                            break;
                        }
                        Err(TryRecvError::Empty) => {
                            events.push(Ev::Empty);
                            break;
                        }
                        Err(TryRecvError::Disconnected) => {
                            events.push(Ev::Gone);
                            break;
                        }
                    }
                }
            }
            for ev in events {
                match ev {
                    Ev::Stage(stage) => {
                        self.load_stage = stage;
                        ctx.request_repaint();
                    }
                    Ev::Done(Ok(pack)) => {
                        self.rx = None;
                        self.on_pack_loaded(pack);
                    }
                    Ev::Done(Err(e)) => {
                        self.rx = None;
                        self.load_err = Some(e);
                    }
                    Ev::Empty => {
                        ctx.request_repaint_after(Duration::from_millis(80));
                    }
                    Ev::Gone => {
                        self.rx = None;
                        self.load_err = Some("loader thread stopped unexpectedly".to_owned());
                    }
                }
            }
        }

        // Build the GPU renderer once both the pack and wgpu are available.
        if self.renderer.is_none() {
            if let (Some(data), Some(rs)) = (self.data.as_ref(), frame.wgpu_render_state()) {
                self.renderer = Some(Renderer::new(&rs.device, &rs.queue, &data.pack));
                self.tex_id = None;
                self.tex_size = (0, 0);
            }
        }

        let dt = ctx.input(|i| i.stable_dt).clamp(0.0, 0.1);
        self.cam.update(dt);
        if self.cam.is_moving() {
            ctx.request_repaint();
        }

        // Exam timers.
        let mut question_timeout = false;
        if let Some(exam) = self.exam.as_mut() {
            if exam.session.phase != Phase::Finished {
                match exam.session.tick_outcome(dt) {
                    Tick::QuestionTimeout => question_timeout = true,
                    Tick::ExamTimeout => exam.session.finish(),
                    Tick::None => {}
                }
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
        if question_timeout {
            self.submit_answer(true);
        }

        #[cfg(target_os = "android")]
        {
            use eframe::egui::Modifiers;
            let rect = ctx.content_rect();
            let ppp = ctx.pixels_per_point();
            let key = (
                rect.width().round() as u32,
                rect.height().round() as u32,
                (ppp * 100.0).round() as u32,
            );
            if self.last_screen_log != Some(key) {
                log::info!(
                    "screen rect {:.1}x{:.1} logical, pixels_per_point {:.3}, inner {:?}",
                    rect.width(),
                    rect.height(),
                    ppp,
                    ctx.input(|i| i.viewport().inner_rect)
                );
                self.last_screen_log = Some(key);
            }
            // Android Back arrives as BrowserBack; route it through the same
            // Escape handling as desktop modals / help / isolate.
            let back = ctx.input_mut(|i| {
                let modifiers = Modifiers::NONE;
                i.consume_key(modifiers, Key::BrowserBack)
            });
            if back {
                let handles_escape = self.modal_open()
                    || self.help_open
                    || self.scene.selected.is_some()
                    || self.scene.is_isolating().is_some();
                if handles_escape {
                    ctx.input_mut(|i| {
                        i.events.push(egui::Event::Key {
                            key: Key::Escape,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        });
                    });
                } else if let Some(exam) = self.exam.as_mut() {
                    exam.exit_confirm = true;
                } else {
                    // Nothing left to dismiss: Back sends the app to the background.
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        self.handle_shortcuts(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::android_ime::frame_begin(&ctx);
        if self.load_err.is_some() || self.data.is_none() || self.renderer.is_none() {
            self.ui_loading(ui);
            crate::android_ime::frame_end(&ctx);
            return;
        }

        let style = ctx.global_style();
        let typing = ctx.egui_wants_keyboard_input();
        let avail_w = ui.available_width();
        let compact = avail_w < 1080.0;
        let side_default = if avail_w < 880.0 {
            238.0
        } else if avail_w < 1240.0 {
            280.0
        } else {
            320.0
        };
        let side_min: f32 = if avail_w < 880.0 { 200.0 } else { 260.0 };
        let side_max = if compact { 360.0 } else { 480.0 };
        let top_frame = theme::panel_frame(&style).inner_margin(Margin::symmetric(12, 8));
        egui::Panel::top("topbar")
            .frame(top_frame)
            .show(ui, |ui| self.ui_topbar(ui));

        let left_frame = theme::panel_frame(&style);
        // On a touch tablet in portrait, opening the structure details panel
        // hides the chooser column so the 3D viewport keeps a usable width.
        let hide_left_for_inspector = cfg!(target_os = "android")
            && avail_w < 960.0
            && self.exam.is_none()
            && self.inspector_open;
        let locked_left_w = if self.left_panel_width > 0.0 {
            self.left_panel_width
        } else {
            side_default
        };
        let left_min = side_min.min(locked_left_w);
        let left_max = if typing {
            locked_left_w.max(side_min)
        } else {
            side_max
        };
        let left_resp = if hide_left_for_inspector {
            None
        } else {
            Some(
                egui::Panel::left("left_panel")
                    .resizable(!typing)
                    .default_size(side_default)
                    .min_size(left_min)
                    .max_size(left_max)
                    .frame(left_frame)
                    .show(ui, |ui| {
                        if self.exam.is_some() {
                            self.ui_exam_panel(ui);
                        } else {
                            self.ui_sidebar(ui);
                        }
                    }),
            )
        };
        if let Some(r) = left_resp.as_ref() {
            self.left_panel_width = r.response.rect.width();
        }
        let left_w = left_resp.as_ref().map_or(0.0, |r| r.response.rect.width());

        let show_inspector = self.exam.is_none()
            && self.inspector_open
            && (hide_left_for_inspector || avail_w - side_default > 220.0);
        let right_default = if avail_w < 1240.0 { 280.0 } else { 320.0 };

        // Second chooser pane: all structures of the active system. Width is
        // clamped so the viewport keeps a usable strip; on narrow windows the
        // pane auto-collapses (active_system is kept and reopens when wider).
        let show_sys_pane = self.exam.is_none()
            && !hide_left_for_inspector
            && self.nav_mode == NavMode::Tree
            && self.active_system.is_some()
            && self.search_query.trim().is_empty();
        if show_sys_pane {
            let remaining = avail_w - left_w;
            let right_reserve = if show_inspector { right_default } else { 0.0 };
            let sys_max = remaining - right_reserve - 344.0;
            if sys_max >= 220.0 {
                let sys_default = 320.0_f32.min(sys_max);
                let sys_frame = theme::panel_frame(&style);
                egui::Panel::left("system_panel")
                    .resizable(true)
                    .default_size(sys_default)
                    .min_size(220.0)
                    .max_size(sys_max)
                    .frame(sys_frame)
                    .show(ui, |ui| self.ui_system_structures_panel(ui));
            }
        }

        if show_inspector {
            let right_frame = theme::panel_frame(&style);
            egui::Panel::right("right_panel")
                .resizable(true)
                .default_size(right_default)
                .min_size(260.0)
                .max_size(if compact { 360.0 } else { 460.0 })
                .frame(right_frame)
                .show(ui, |ui| {
                    let lang = self.lang;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "Details", "Chi tiết"))
                                .size(theme::FONT_MICRO)
                                .strong()
                                .family(theme::semibold_family())
                                .color(theme::TEXT_DIM),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::icon_button(
                                ui,
                                Icon::Close,
                                22.0,
                                theme::TEXT_DIM,
                                false,
                                true,
                            )
                            .on_hover_text(tr(lang, "Close details panel", "Đóng bảng chi tiết"))
                            .clicked()
                            {
                                self.inspector_open = false;
                            }
                        });
                    });
                    ui.add_space(2.0);
                    ui.separator();
                    self.ui_details(ui);
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&style)
                    .fill(theme::BG_DEEP)
                    .inner_margin(Margin::same(0)),
            )
            .show(ui, |ui| self.ui_viewport(ui, frame));

        self.ui_modals(&ctx);
        crate::android_ime::frame_end(&ctx);
    }
}

impl App {
    fn ui_loading(&mut self, ui: &mut egui::Ui) {
        ui.ctx().request_repaint();
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.global_style())
                    .fill(theme::BG_DEEP)
                    .inner_margin(Margin::same(24)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.32);
                    ui.label(
                        RichText::new("RustOnAna")
                            .size(theme::FONT_HERO)
                            .strong()
                            .family(theme::display_family())
                            .color(theme::ACCENT),
                    );
                    ui.label(
                        RichText::new(tr(self.lang, "3D anatomy atlas", "Atlas giải phẫu 3D"))
                            .size(theme::FONT_BODY)
                            .color(theme::TEXT_DIM),
                    );
                    ui.add_space(28.0);
                    if let Some(err) = &self.load_err {
                        ui.colored_label(
                            theme::ERR_COLOR,
                            tr(
                                self.lang,
                                "Could not load the anatomy pack:",
                                "Không thể tải gói giải phẫu:",
                            ),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).color(theme::TEXT).monospace());
                        ui.add_space(10.0);
                        let recovery = if cfg!(target_os = "android") {
                            tr(
                                self.lang,
                                "Reinstall the app to restore its bundled anatomy data.",
                                "Cài lại ứng dụng để khôi phục dữ liệu giải phẫu đi kèm.",
                            )
                        } else {
                            tr(
                                self.lang,
                                "Pass --pack <dir> or set RUSTONANA_PACK to the pack folder.",
                                "Truyền --pack <thư mục> hoặc đặt RUSTONANA_PACK tới thư mục gói.",
                            )
                        };
                        ui.label(RichText::new(recovery).color(theme::TEXT_DIM));
                    } else {
                        ui.spinner();
                        ui.add_space(8.0);
                        let status = match self.load_stage {
                            LoadStage::Preparing(pct) => tr(
                                self.lang,
                                "Preparing anatomy data… {pct}%",
                                "Đang chuẩn bị dữ liệu giải phẫu… {pct}%",
                            )
                            .replace("{pct}", &pct.to_string()),
                            LoadStage::Loading => {
                                tr(self.lang, "Loading anatomy pack…", "Đang tải gói giải phẫu…")
                                    .to_owned()
                            }
                        };
                        ui.label(RichText::new(status).color(theme::TEXT_DIM));
                    }
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy_core::{NodeKind, Structure, TreeNode};

    fn test_anatomy() -> Anatomy {
        Anatomy {
            nodes: vec![
                TreeNode {
                    slug: "system".into(),
                    name_en: "System".into(),
                    kind: NodeKind::System,
                    structures: vec![0],
                    ..Default::default()
                },
                TreeNode {
                    slug: "reference".into(),
                    name_en: "Reference lines, planes & movements".into(),
                    kind: NodeKind::Reference,
                    children: vec![2],
                    ..Default::default()
                },
                TreeNode {
                    slug: "reference-planes".into(),
                    name_en: "Reference planes".into(),
                    kind: NodeKind::Reference,
                    parent: Some(1),
                    structures: vec![1],
                    ..Default::default()
                },
            ],
            roots: vec![0, 1],
            structures: vec![
                Structure {
                    id: 0,
                    slug: "a".into(),
                    node: 0,
                    ..Default::default()
                },
                Structure {
                    id: 1,
                    slug: "b".into(),
                    node: 2,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn reset_scene_hides_reference_and_restores_visibility() {
        let anatomy = test_anatomy();
        let mut scene = SceneState::new(2);
        scene.knife_hide(0);
        scene.knife_hide(1);
        assert!(scene.can_undo());
        reset_scene(&anatomy, &mut scene);
        assert!(
            scene.is_visible(0),
            "anatomy structure must be visible after reset"
        );
        assert!(!scene.is_visible(1), "reference structure must stay hidden");
        assert!(!scene.can_undo());
        assert!(scene.selected.is_none());
    }

    #[test]
    fn default_visibility_and_reset_keep_reference_hidden() {
        let anatomy = test_anatomy();
        let mut scene = SceneState::new(2);
        apply_default_visibility(&anatomy, &mut scene);
        assert!(scene.is_visible(0));
        assert!(!scene.is_visible(1));
        scene.show_all();
        assert!(scene.is_visible(1));
        reset_scene(&anatomy, &mut scene);
        assert!(scene.is_visible(0));
        assert!(!scene.is_visible(1));
    }

    #[test]
    fn exam_tool_and_history_rules_follow_phase() {
        for phase in [Phase::Answering, Phase::Feedback] {
            let phase = Some(phase);
            assert!(tool_allowed_for_phase(phase, Tool::Select));
            assert!(tool_allowed_for_phase(phase, Tool::Knife));
            for tool in [Tool::Fade, Tool::Isolate, Tool::Landmark] {
                assert!(!tool_allowed_for_phase(phase, tool));
            }
            assert!(history_allowed_for_phase(phase));
        }
        assert!(tool_allowed_for_phase(Some(Phase::Finished), Tool::Select));
        assert!(!tool_allowed_for_phase(Some(Phase::Finished), Tool::Knife));
        assert!(!history_allowed_for_phase(Some(Phase::Finished)));
        for tool in Tool::ALL {
            assert!(tool_allowed_for_phase(None, tool));
        }
        assert!(history_allowed_for_phase(None));
    }

    #[test]
    fn hiding_system_root_is_restored_by_reset_scene() {
        let anatomy = test_anatomy();
        let mut scene = SceneState::new(2);
        reset_scene(&anatomy, &mut scene);
        let root = anatomy.roots[0];
        scene.set_node_visible(&anatomy, root, false);
        assert!(
            !scene.is_visible(0),
            "system's structures must hide together"
        );
        reset_scene(&anatomy, &mut scene);
        assert!(scene.is_visible(0), "reset must restore the system");
        assert!(!scene.is_visible(1), "reference helpers stay hidden");
    }

    /// Two real systems (A with a fascia helper child, B hidden by the
    /// student) plus a reference root. Structure ids:
    /// 0 root A, 1 fascia (under A), 2 muscles (under A), 3/4 system B,
    /// 5 reference.
    fn two_system_anatomy() -> Anatomy {
        Anatomy {
            nodes: vec![
                TreeNode {
                    slug: "system-a".into(),
                    name_en: "System A".into(),
                    kind: NodeKind::System,
                    children: vec![3, 4],
                    structures: vec![0],
                    ..Default::default()
                },
                TreeNode {
                    slug: "system-b".into(),
                    name_en: "System B".into(),
                    kind: NodeKind::System,
                    structures: vec![3, 4],
                    ..Default::default()
                },
                TreeNode {
                    slug: "reference".into(),
                    name_en: "Reference lines, planes & movements".into(),
                    kind: NodeKind::Reference,
                    structures: vec![5],
                    ..Default::default()
                },
                TreeNode {
                    slug: "fascia".into(),
                    name_en: "Fascia".into(),
                    parent: Some(0),
                    structures: vec![1],
                    ..Default::default()
                },
                TreeNode {
                    slug: "muscles".into(),
                    name_en: "Muscles".into(),
                    parent: Some(0),
                    structures: vec![2],
                    ..Default::default()
                },
            ],
            roots: vec![0, 1, 2],
            structures: (0..6)
                .map(|id| Structure {
                    id,
                    slug: format!("s{id}"),
                    node: match id {
                        0 => 0,
                        1 => 3,
                        2 => 4,
                        3 | 4 => 1,
                        _ => 2,
                    },
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn per_question_reset_only_resets_visible_systems() {
        let anatomy = two_system_anatomy();
        let mut scene = SceneState::new(6);
        reset_scene(&anatomy, &mut scene);
        assert!(scene.is_visible(0));
        assert!(!scene.is_visible(1), "fascia helper hidden by default");
        assert!(scene.is_visible(2));
        assert!(scene.is_visible(3) && scene.is_visible(4));
        assert!(!scene.is_visible(5));

        // Student cuts a structure in visible system A, then hides all of
        // system B from the systems panel.
        scene.set_node_visible(&anatomy, 1, false);
        assert!(!scene.is_visible(3) && !scene.is_visible(4));
        scene.knife_hide(2);
        assert!(!scene.is_visible(2));
        assert!(scene.can_undo());

        reset_visible_systems(&anatomy, &mut scene);

        assert!(scene.is_visible(0), "visible system A stays fully visible");
        assert!(scene.is_visible(2), "knife cut in visible system is undone");
        assert!(
            !scene.is_visible(1),
            "default-hidden fascia helper stays hidden inside the reset system"
        );
        assert!(
            !scene.is_visible(3) && !scene.is_visible(4),
            "hidden system B is left untouched"
        );
        assert!(!scene.is_visible(5), "reference helper stays hidden");
        assert!(!scene.can_undo(), "history is cleared");
        assert!(scene.selected.is_none());
    }

    #[test]
    fn hidden_system_reset_after_isolate_keeps_hidden_state() {
        let anatomy = two_system_anatomy();
        let mut scene = SceneState::new(6);
        reset_scene(&anatomy, &mut scene);
        scene.set_node_visible(&anatomy, 1, false);
        // Isolate a muscle in system A (user hid B before isolating).
        scene.toggle_isolate(2);
        assert!(scene.is_isolating().is_some());
        reset_visible_systems(&anatomy, &mut scene);
        assert!(scene.is_isolating().is_none());
        assert!(scene.is_visible(0));
        assert!(scene.is_visible(2));
        assert!(!scene.is_visible(1), "fascia stays hidden");
        assert!(
            !scene.is_visible(3) && !scene.is_visible(4),
            "system B was hidden before isolate and stays hidden"
        );
    }

    #[test]
    fn prompt_target_auto_turns_on_only_a_hidden_system() {
        let anatomy = two_system_anatomy();
        let mut scene = SceneState::new(6);
        reset_scene(&anatomy, &mut scene);
        scene.set_node_visible(&anatomy, 1, false);
        assert_eq!(tree::root_of_structure(&anatomy, 3), Some(1));

        // Target in hidden system B: whole system turns on so it is visible.
        show_structure_system_if_hidden(&anatomy, &mut scene, 3);
        assert!(scene.is_visible(3) && scene.is_visible(4));

        // Target in a partially visible system does not reset other cuts.
        scene.knife_hide(2);
        show_structure_system_if_hidden(&anatomy, &mut scene, 0);
        assert!(!scene.is_visible(2), "partially visible system is not reset");
        assert!(scene.is_visible(0));

        // Safety net: a hidden target inside an otherwise visible system is
        // shown so the Writing / Multiple-choice prompt can highlight it.
        show_structure_system_if_hidden(&anatomy, &mut scene, 2);
        assert!(scene.is_visible(2), "hidden target itself is shown");
        assert!(!scene.is_visible(1), "fascia helper stays hidden");
    }
}
