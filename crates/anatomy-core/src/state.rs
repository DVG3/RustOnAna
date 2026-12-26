//! Scene interaction state: visibility, fade, isolate, selection.

use crate::model::Anatomy;

pub const FADE_OPACITY: f32 = 0.30;
const HISTORY_LIMIT: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StructureState {
    pub visible: bool,
    /// true = faded to 30% opacity.
    pub faded: bool,
}

impl Default for StructureState {
    fn default() -> Self {
        Self {
            visible: true,
            faded: false,
        }
    }
}

impl StructureState {
    pub fn opacity(&self) -> f32 {
        if self.faded { FADE_OPACITY } else { 1.0 }
    }
}

#[derive(Debug, Clone)]
struct SceneSnapshot {
    states: Vec<StructureState>,
    selected: Option<u32>,
    isolate_backup: Option<Vec<StructureState>>,
    isolate_target: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct SceneState {
    pub states: Vec<StructureState>,
    pub selected: Option<u32>,
    pub hovered: Option<u32>,
    isolate_backup: Option<Vec<StructureState>>,
    isolate_target: Option<u32>,
    /// Undo / redo history for study tools (knife, fade, isolate).
    undo_stack: Vec<SceneSnapshot>,
    redo_stack: Vec<SceneSnapshot>,
    /// Monotonic counter bumped on any change that affects rendering.
    pub revision: u64,
}

impl SceneState {
    pub fn new(structure_count: usize) -> Self {
        Self {
            states: vec![StructureState::default(); structure_count],
            ..Default::default()
        }
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn snapshot(&self) -> SceneSnapshot {
        SceneSnapshot {
            states: self.states.clone(),
            selected: self.selected,
            isolate_backup: self.isolate_backup.clone(),
            isolate_target: self.isolate_target,
        }
    }

    fn restore(&mut self, snap: SceneSnapshot) {
        self.states = snap.states;
        self.selected = snap.selected;
        self.isolate_backup = snap.isolate_backup;
        self.isolate_target = snap.isolate_target;
        self.hovered = None;
    }

    fn record_undo(&mut self) {
        let snap = self.snapshot();
        self.undo_stack.push(snap);
        if self.undo_stack.len() > HISTORY_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// Undo the last study-tool action (knife, fade, isolate).
    pub fn undo(&mut self) -> bool {
        let Some(snap) = self.undo_stack.pop() else {
            return false;
        };
        let current = self.snapshot();
        self.redo_stack.push(current);
        if self.redo_stack.len() > HISTORY_LIMIT {
            self.redo_stack.remove(0);
        }
        self.restore(snap);
        self.touch();
        true
    }

    /// Redo the last undone study-tool action.
    pub fn redo(&mut self) -> bool {
        let Some(snap) = self.redo_stack.pop() else {
            return false;
        };
        let current = self.snapshot();
        self.undo_stack.push(current);
        if self.undo_stack.len() > HISTORY_LIMIT {
            self.undo_stack.remove(0);
        }
        self.restore(snap);
        self.touch();
        true
    }

    pub fn reset(&mut self) {
        for s in &mut self.states {
            *s = StructureState::default();
        }
        self.hovered = None;
        self.isolate_backup = None;
        self.isolate_target = None;
        self.clear_history();
        self.touch();
    }

    /// Restore a subset of structures to their default state (visible, not
    /// faded) without touching any other structure. Used by the per-system
    /// exam reset so hidden systems keep their knife cuts / fades untouched.
    pub fn reset_structures(&mut self, ids: &[u32]) {
        let mut changed = false;
        for &id in ids {
            if let Some(s) = self.states.get_mut(id as usize) {
                if !s.visible || s.faded {
                    *s = StructureState::default();
                    changed = true;
                }
            }
        }
        self.hovered = None;
        if let Some(sel) = self.selected {
            if !self.is_visible(sel) {
                self.selected = None;
                changed = true;
            }
        }
        self.clear_history();
        if changed {
            self.touch();
        }
    }

    pub fn ensure_len(&mut self, n: usize) {
        if self.states.len() != n {
            self.states.resize(n, StructureState::default());
            self.clear_history();
            self.touch();
        }
    }

    pub fn state(&self, id: u32) -> StructureState {
        self.states.get(id as usize).copied().unwrap_or_default()
    }

    pub fn is_visible(&self, id: u32) -> bool {
        self.state(id).visible
    }

    pub fn opacity(&self, id: u32) -> f32 {
        let s = self.state(id);
        if s.visible { s.opacity() } else { 0.0 }
    }

    pub fn select(&mut self, id: Option<u32>) {
        if self.selected != id {
            self.selected = id;
            self.touch();
        }
    }

    pub fn set_hovered(&mut self, id: Option<u32>) {
        if self.hovered != id {
            self.hovered = id;
            self.touch();
        }
    }

    /// Toggle visibility of one structure (tree eye icon / show-hidden list).
    pub fn toggle_visible(&mut self, id: u32) {
        if let Some(s) = self.states.get_mut(id as usize) {
            s.visible = !s.visible;
            if !s.visible {
                s.faded = false;
            }
            self.clear_history();
            self.touch();
        }
    }

    pub fn set_visible(&mut self, id: u32, visible: bool) {
        if let Some(s) = self.states.get_mut(id as usize) {
            if s.visible != visible {
                s.visible = visible;
                if !visible {
                    s.faded = false;
                }
                self.clear_history();
                self.touch();
            }
        }
    }

    /// Knife tool: hide a structure (only the clicked mesh itself).
    /// Recorded in the undo/redo history.
    pub fn knife_hide(&mut self, id: u32) {
        let Some(&prev) = self.states.get(id as usize) else {
            return;
        };
        if !prev.visible {
            return;
        }
        self.record_undo();
        if let Some(s) = self.states.get_mut(id as usize) {
            s.visible = false;
            s.faded = false;
        }
        if self.selected == Some(id) {
            self.selected = None;
        }
        self.touch();
    }

    /// Fade tool: toggle 30% fade on a structure. Un-hides it if hidden.
    pub fn toggle_fade(&mut self, id: u32) {
        if id as usize >= self.states.len() {
            return;
        }
        self.record_undo();
        if let Some(s) = self.states.get_mut(id as usize) {
            if !s.visible {
                s.visible = true;
                s.faded = true;
            } else {
                s.faded = !s.faded;
            }
        }
        self.touch();
    }

    pub fn is_isolating(&self) -> Option<u32> {
        self.isolate_target
    }

    /// Isolate tool: show only `id`. Calling again on the isolated structure
    /// restores the previous visibility snapshot. Recorded in undo history.
    pub fn toggle_isolate(&mut self, id: u32) {
        if self.isolate_target == Some(id) {
            self.exit_isolate();
            return;
        }
        if id as usize >= self.states.len() {
            return;
        }
        self.record_undo();
        if self.isolate_backup.is_none() {
            self.isolate_backup = Some(self.states.clone());
        }
        for (i, s) in self.states.iter_mut().enumerate() {
            if i as u32 == id {
                *s = StructureState::default();
            } else {
                s.visible = false;
                s.faded = false;
            }
        }
        self.isolate_target = Some(id);
        self.hovered = None;
        self.touch();
    }

    fn clear_isolate_raw(&mut self) {
        if let Some(backup) = self.isolate_backup.take() {
            if backup.len() == self.states.len() {
                self.states = backup;
            }
            self.isolate_target = None;
            self.hovered = None;
            self.touch();
        } else if self.isolate_target.is_some() {
            self.isolate_target = None;
            self.touch();
        }
    }

    /// Exit isolate mode and restore the previous scene (undoable).
    pub fn exit_isolate(&mut self) {
        if self.isolate_backup.is_none() && self.isolate_target.is_none() {
            return;
        }
        self.record_undo();
        self.clear_isolate_raw();
    }

    /// Apply a batch of visibility changes (used by detail-level changes).
    /// This is a bulk view update, not a study-tool action: it is not pushed to
    /// the undo stack, and clears stale undo/redo entries.
    pub fn apply_visibility_batch(&mut self, changes: &[(u32, bool)]) {
        let mut changed = false;
        let isolating = self.isolate_target;
        for &(id, want) in changes {
            if let Some(backup) = self.isolate_backup.as_mut() {
                if let Some(bs) = backup.get_mut(id as usize) {
                    if bs.visible != want {
                        bs.visible = want;
                        if !want {
                            bs.faded = false;
                        }
                        changed = true;
                    }
                }
            }
            if let Some(target) = isolating {
                // Isolated structure is always shown; other structures stay hidden.
                if id == target {
                    if let Some(s) = self.states.get_mut(id as usize) {
                        if !s.visible {
                            s.visible = true;
                            s.faded = false;
                            changed = true;
                        }
                    }
                }
            } else if let Some(s) = self.states.get_mut(id as usize) {
                if s.visible != want {
                    s.visible = want;
                    if !want {
                        s.faded = false;
                    }
                    changed = true;
                }
            }
        }
        if changed {
            if let Some(sel) = self.selected {
                if !self.is_visible(sel) {
                    self.selected = None;
                }
            }
            if let Some(h) = self.hovered {
                if !self.is_visible(h) {
                    self.hovered = None;
                }
            }
            self.clear_history();
            self.touch();
        }
    }

    /// Backwards-compatible alias for exiting isolate mode.
    pub fn clear_isolate(&mut self) {
        self.exit_isolate();
    }

    /// Show every structure and clear fade / isolate.
    pub fn show_all(&mut self) {
        self.clear_isolate_raw();
        for s in &mut self.states {
            s.visible = true;
            s.faded = false;
        }
        self.clear_history();
        self.touch();
    }

    pub fn hide_all(&mut self) {
        self.clear_isolate_raw();
        for s in &mut self.states {
            s.visible = false;
            s.faded = false;
        }
        self.hovered = None;
        self.clear_history();
        self.touch();
    }

    /// Show / hide every structure inside a taxonomy node (recursive).
    pub fn set_node_visible(&mut self, anatomy: &Anatomy, node: u32, visible: bool) {
        let mut ids = Vec::new();
        anatomy.structures_in_node(node, &mut ids);
        let mut changed = false;
        for id in ids {
            if let Some(s) = self.states.get_mut(id as usize) {
                if s.visible != visible {
                    s.visible = visible;
                    if !visible {
                        s.faded = false;
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.hovered = None;
            if let Some(sel) = self.selected {
                if !self.is_visible(sel) {
                    self.selected = None;
                }
            }
            self.clear_history();
            self.touch();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knife_undo_redo_roundtrip() {
        let mut scene = SceneState::new(3);
        scene.knife_hide(1);
        scene.knife_hide(2);
        assert!(!scene.is_visible(1));
        assert!(!scene.is_visible(2));
        assert!(scene.is_visible(0));

        assert!(scene.undo());
        assert!(scene.is_visible(2));
        assert!(!scene.is_visible(1));
        assert!(scene.undo());
        assert!(scene.is_visible(1));
        assert!(!scene.undo());
        assert!(!scene.can_undo());

        assert!(scene.redo());
        assert!(!scene.is_visible(1));
        assert!(scene.is_visible(2));
        assert!(scene.redo());
        assert!(!scene.is_visible(2));
        assert!(!scene.redo());
    }

    #[test]
    fn knife_new_cut_clears_redo_and_skips_hidden() {
        let mut scene = SceneState::new(3);
        scene.knife_hide(0);
        assert!(scene.undo());
        assert!(scene.can_redo());
        scene.knife_hide(1);
        assert!(!scene.can_redo());
        assert!(!scene.redo());

        let rev = scene.revision;
        scene.knife_hide(1); // already hidden -> no-op
        assert_eq!(scene.revision, rev);
        assert_eq!(scene.undo_stack.len(), 1);
    }

    #[test]
    fn knife_undo_restores_selection_and_fade() {
        let mut scene = SceneState::new(2);
        scene.toggle_fade(0);
        scene.select(Some(0));
        scene.knife_hide(0);
        assert_eq!(scene.selected, None);
        assert!(scene.undo());
        assert_eq!(scene.selected, Some(0));
        assert!(scene.state(0).visible);
        assert!(scene.state(0).faded);
    }

    #[test]
    fn fade_undo_redo() {
        let mut scene = SceneState::new(2);
        scene.toggle_fade(0);
        assert!(scene.state(0).faded);
        assert!(scene.undo());
        assert!(!scene.state(0).faded);
        assert!(scene.redo());
        assert!(scene.state(0).faded);
        scene.toggle_fade(0);
        assert!(!scene.state(0).faded);
    }

    #[test]
    fn isolate_undo_redo_and_exit() {
        let mut scene = SceneState::new(3);
        scene.toggle_isolate(1);
        assert_eq!(scene.is_isolating(), Some(1));
        assert!(scene.is_visible(1));
        assert!(!scene.is_visible(0));
        assert!(!scene.is_visible(2));

        // Undo isolate -> all visible again.
        assert!(scene.undo());
        assert_eq!(scene.is_isolating(), None);
        assert!(scene.is_visible(0) && scene.is_visible(1) && scene.is_visible(2));

        // Redo isolate -> isolated again.
        assert!(scene.redo());
        assert_eq!(scene.is_isolating(), Some(1));
        assert!(!scene.is_visible(0));

        // Esc-style exit is also undoable.
        scene.exit_isolate();
        assert_eq!(scene.is_isolating(), None);
        assert!(scene.is_visible(0));
        assert!(scene.undo());
        assert_eq!(scene.is_isolating(), Some(1));
    }

    #[test]
    fn mixed_tool_history_undoes_in_order() {
        let mut scene = SceneState::new(3);
        scene.knife_hide(0);
        scene.toggle_fade(1);
        scene.toggle_isolate(2);
        assert_eq!(scene.is_isolating(), Some(2));

        assert!(scene.undo()); // undo isolate
        assert_eq!(scene.is_isolating(), None);
        assert!(scene.state(1).faded);
        assert!(!scene.is_visible(0));

        assert!(scene.undo()); // undo fade
        assert!(!scene.state(1).faded);
        assert!(!scene.is_visible(0));

        assert!(scene.undo()); // undo knife
        assert!(scene.is_visible(0));
        assert!(!scene.undo());
    }

    #[test]
    fn scene_resets_clear_history() {
        let mut scene = SceneState::new(2);
        scene.knife_hide(0);
        scene.show_all();
        assert!(!scene.can_undo());
        assert!(!scene.can_redo());
        scene.knife_hide(1);
        scene.reset();
        assert!(!scene.can_undo());
    }

    #[test]
    fn visibility_batch_shared_state_and_isolate_override() {
        let mut scene = SceneState::new(3);
        scene.select(Some(0));
        scene.apply_visibility_batch(&[(0, false), (1, true), (2, false)]);
        assert!(!scene.is_visible(0));
        assert!(scene.is_visible(1));
        assert!(!scene.is_visible(2));
        assert_eq!(scene.selected, None, "hidden selection must be cleared");
        assert!(!scene.can_undo(), "detail level changes are not undoable");

        // Isolating target 2 keeps it visible even if the level batch hides it,
        // and updates the backup so exit_isolate follows the level.
        scene.apply_visibility_batch(&[(0, true), (1, true), (2, true)]);
        scene.toggle_isolate(2);
        scene.apply_visibility_batch(&[(2, false)]);
        assert!(scene.is_visible(2), "isolate overrides detail visibility");
        scene.exit_isolate();
        assert!(!scene.is_visible(2), "backup reflects level change");
        assert!(scene.is_visible(0) && scene.is_visible(1));
    }
}
