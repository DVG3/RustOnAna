//! Scene interaction state: visibility, fade, isolate, selection.

use crate::model::Anatomy;

pub const FADE_OPACITY: f32 = 0.30;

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

#[derive(Debug, Clone, Copy, PartialEq)]
struct KnifeCut {
    id: u32,
    prev: StructureState,
    prev_selected: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct SceneState {
    pub states: Vec<StructureState>,
    pub selected: Option<u32>,
    pub hovered: Option<u32>,
    isolate_backup: Option<Vec<StructureState>>,
    isolate_target: Option<u32>,
    /// Knife-tool undo / redo history (structure cuts only).
    knife_undo: Vec<KnifeCut>,
    knife_redo: Vec<KnifeCut>,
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

    fn clear_knife_history(&mut self) {
        self.knife_undo.clear();
        self.knife_redo.clear();
    }

    pub fn reset(&mut self) {
        for s in &mut self.states {
            *s = StructureState::default();
        }
        self.hovered = None;
        self.isolate_backup = None;
        self.isolate_target = None;
        self.clear_knife_history();
        self.touch();
    }

    pub fn ensure_len(&mut self, n: usize) {
        if self.states.len() != n {
            self.states.resize(n, StructureState::default());
            self.clear_knife_history();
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
            self.clear_knife_history();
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
                self.clear_knife_history();
                self.touch();
            }
        }
    }

    /// Knife tool: hide a structure (only the clicked mesh itself).
    /// Recorded in the knife undo/redo history.
    pub fn knife_hide(&mut self, id: u32) {
        let Some(&prev) = self.states.get(id as usize) else {
            return;
        };
        if !prev.visible {
            return;
        }
        let prev_selected = self.selected;
        self.knife_undo.push(KnifeCut {
            id,
            prev,
            prev_selected,
        });
        self.knife_redo.clear();
        if let Some(s) = self.states.get_mut(id as usize) {
            s.visible = false;
            s.faded = false;
        }
        if self.selected == Some(id) {
            self.selected = None;
        }
        self.touch();
    }

    pub fn can_undo_knife(&self) -> bool {
        !self.knife_undo.is_empty()
    }

    pub fn can_redo_knife(&self) -> bool {
        !self.knife_redo.is_empty()
    }

    /// Undo the last knife cut: restore that structure's previous state.
    pub fn undo_knife(&mut self) -> bool {
        let Some(cut) = self.knife_undo.pop() else {
            return false;
        };
        if let Some(s) = self.states.get_mut(cut.id as usize) {
            *s = cut.prev;
        }
        if cut.prev_selected == Some(cut.id) && self.selected.is_none() {
            self.selected = Some(cut.id);
        }
        self.knife_redo.push(cut);
        self.touch();
        true
    }

    /// Redo the last undone knife cut.
    pub fn redo_knife(&mut self) -> bool {
        let Some(mut cut) = self.knife_redo.pop() else {
            return false;
        };
        let Some(&current) = self.states.get(cut.id as usize) else {
            return false;
        };
        if !current.visible {
            return false;
        }
        cut.prev = current;
        cut.prev_selected = self.selected;
        if let Some(s) = self.states.get_mut(cut.id as usize) {
            s.visible = false;
            s.faded = false;
        }
        if self.selected == Some(cut.id) {
            self.selected = None;
        }
        self.knife_undo.push(cut);
        self.touch();
        true
    }

    /// Fade tool: toggle 30% fade on a structure. Un-hides it if hidden.
    pub fn toggle_fade(&mut self, id: u32) {
        if let Some(s) = self.states.get_mut(id as usize) {
            if !s.visible {
                s.visible = true;
                s.faded = true;
            } else {
                s.faded = !s.faded;
            }
            self.clear_knife_history();
            self.touch();
        }
    }

    pub fn is_isolating(&self) -> Option<u32> {
        self.isolate_target
    }

    /// Isolate tool: show only `id`. Calling again on the isolated structure
    /// (or `clear_isolate`) restores the previous visibility snapshot.
    pub fn toggle_isolate(&mut self, id: u32) {
        if self.isolate_target == Some(id) {
            self.clear_isolate();
            return;
        }
        if self.isolate_backup.is_none() {
            self.isolate_backup = Some(self.states.clone());
        }
        self.clear_knife_history();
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

    pub fn clear_isolate(&mut self) {
        if let Some(backup) = self.isolate_backup.take() {
            if backup.len() == self.states.len() {
                self.states = backup;
            }
            self.isolate_target = None;
            self.clear_knife_history();
            self.touch();
        }
    }

    /// Show every structure and clear fade / isolate.
    pub fn show_all(&mut self) {
        self.clear_isolate();
        for s in &mut self.states {
            s.visible = true;
            s.faded = false;
        }
        self.clear_knife_history();
        self.touch();
    }

    pub fn hide_all(&mut self) {
        self.clear_isolate();
        for s in &mut self.states {
            s.visible = false;
            s.faded = false;
        }
        self.hovered = None;
        self.clear_knife_history();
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
            self.clear_knife_history();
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

        assert!(scene.undo_knife());
        assert!(scene.is_visible(2));
        assert!(!scene.is_visible(1));
        assert!(scene.undo_knife());
        assert!(scene.is_visible(1));
        assert!(!scene.undo_knife());
        assert!(!scene.can_undo_knife());

        assert!(scene.redo_knife());
        assert!(!scene.is_visible(1));
        assert!(scene.is_visible(2));
        assert!(scene.redo_knife());
        assert!(!scene.is_visible(2));
        assert!(!scene.redo_knife());
    }

    #[test]
    fn knife_new_cut_clears_redo_and_skips_hidden() {
        let mut scene = SceneState::new(3);
        scene.knife_hide(0);
        assert!(scene.undo_knife());
        assert!(scene.can_redo_knife());
        scene.knife_hide(1);
        assert!(!scene.can_redo_knife());
        assert!(!scene.redo_knife());

        let rev = scene.revision;
        scene.knife_hide(1); // already hidden -> no-op
        assert_eq!(scene.revision, rev);
        assert_eq!(scene.knife_undo.len(), 1);
    }

    #[test]
    fn knife_undo_restores_selection_and_fade() {
        let mut scene = SceneState::new(2);
        scene.toggle_fade(0);
        scene.select(Some(0));
        scene.knife_hide(0);
        assert_eq!(scene.selected, None);
        assert!(scene.undo_knife());
        assert_eq!(scene.selected, Some(0));
        assert!(scene.state(0).visible);
        assert!(scene.state(0).faded);
    }

    #[test]
    fn scene_resets_clear_knife_history() {
        let mut scene = SceneState::new(2);
        scene.knife_hide(0);
        scene.show_all();
        assert!(!scene.can_undo_knife());
        assert!(!scene.can_redo_knife());
        scene.knife_hide(1);
        scene.reset();
        assert!(!scene.can_undo_knife());
    }
}
