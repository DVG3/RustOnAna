//! Flattening the taxonomy tree for virtualized rendering, plus tri-state
//! helpers used by the exam "Specification" picker.

use anatomy_core::Anatomy;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeRow {
    Node {
        node: u32,
        depth: u16,
        has_children: bool,
        expanded: bool,
        /// This folder is at the depth cutoff: its whole subtree is listed flat.
        flat: bool,
        count: usize,
    },
    Structure {
        id: u32,
        depth: u16,
        flat: bool,
    },
}

/// Build the visible rows of the tree.
///
/// * `expanded`: set of expanded folder node ids.
/// * `depth_limit`: `0` = full hierarchy; `N >= 1` = folders at depth `N` show
///   their descendants as a flat list of structures.
/// * `system_filter`: when non-empty, only roots belonging to those systems
///   are listed (reference roots are hidden).
pub fn flatten(
    anatomy: &Anatomy,
    expanded: &HashSet<u32>,
    depth_limit: usize,
    system_filter: Option<&HashSet<u16>>,
) -> Vec<TreeRow> {
    let mut out = Vec::new();
    let counts: Vec<usize> = {
        // Cheap per-call count computation; trees are small (~2k nodes).
        let mut c = vec![0usize; anatomy.nodes.len()];
        fn count(anatomy: &Anatomy, node: u32, c: &mut [usize], depth: u32) -> usize {
            if depth > 64 {
                return 0;
            }
            let Some(tn) = anatomy.nodes.get(node as usize) else {
                return 0;
            };
            let mut n = tn.structures.len();
            for &ch in &tn.children {
                n += count(anatomy, ch, c, depth + 1);
            }
            if let Some(slot) = c.get_mut(node as usize) {
                *slot = n;
            }
            n
        }
        for &r in &anatomy.roots {
            count(anatomy, r, &mut c, 0);
        }
        c
    };
    for &root in &anatomy.roots {
        let Some(tn) = anatomy.nodes.get(root as usize) else {
            continue;
        };
        if let Some(filter) = system_filter {
            if !filter.is_empty() {
                match tn.system_idx {
                    Some(sys) if filter.contains(&sys) => {}
                    _ => continue,
                }
            }
        }
        walk(
            anatomy,
            root,
            0,
            expanded,
            depth_limit,
            false,
            &counts,
            &mut out,
        );
    }
    out
}

/// Visible / total structure counts for every node subtree, computed in one
/// bottom-up pass (O(nodes + structures)) instead of walking each folder's
/// subtree separately while rendering the tree.
pub fn visibility_counts(
    anatomy: &Anatomy,
    scene: &anatomy_core::SceneState,
) -> Vec<(usize, usize)> {
    fn rec(
        anatomy: &Anatomy,
        scene: &anatomy_core::SceneState,
        node: u32,
        out: &mut [(usize, usize)],
        depth: u32,
    ) -> (usize, usize) {
        if depth > 64 {
            return (0, 0);
        }
        let Some(tn) = anatomy.nodes.get(node as usize) else {
            return (0, 0);
        };
        let mut visible = 0usize;
        let mut total = 0usize;
        for &sid in &tn.structures {
            total += 1;
            if scene.is_visible(sid) {
                visible += 1;
            }
        }
        for &ch in &tn.children {
            let (v, t) = rec(anatomy, scene, ch, out, depth + 1);
            visible += v;
            total += t;
        }
        if let Some(slot) = out.get_mut(node as usize) {
            *slot = (visible, total);
        }
        (visible, total)
    }
    let mut out = vec![(0usize, 0usize); anatomy.nodes.len()];
    for &r in &anatomy.roots {
        rec(anatomy, scene, r, &mut out, 0);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn walk(
    anatomy: &Anatomy,
    node: u32,
    depth: usize,
    expanded: &HashSet<u32>,
    depth_limit: usize,
    parent_flat: bool,
    counts: &[usize],
    out: &mut Vec<TreeRow>,
) {
    let Some(tn) = anatomy.nodes.get(node as usize) else {
        return;
    };
    let count = counts.get(node as usize).copied().unwrap_or(0);
    let flat_here = parent_flat || (depth_limit > 0 && depth >= depth_limit);
    let is_expanded = expanded.contains(&node);
    out.push(TreeRow::Node {
        node,
        depth: depth as u16,
        has_children: count > 0,
        expanded: is_expanded,
        flat: flat_here,
        count,
    });
    if !is_expanded || count == 0 {
        return;
    }
    if flat_here {
        let mut ids = Vec::new();
        anatomy.structures_in_node(node, &mut ids);
        for id in ids {
            out.push(TreeRow::Structure {
                id,
                depth: (depth + 1) as u16,
                flat: true,
            });
        }
        return;
    }
    for &sid in &tn.structures {
        out.push(TreeRow::Structure {
            id: sid,
            depth: (depth + 1) as u16,
            flat: false,
        });
    }
    for &ch in &tn.children {
        walk(
            anatomy,
            ch,
            depth + 1,
            expanded,
            depth_limit,
            false,
            counts,
            out,
        );
    }
}

/// Every structure inside a top-level root's subtree, in tree order.
/// Returns an empty list when `root` is not one of `anatomy.roots`.
pub fn root_structure_ids(anatomy: &Anatomy, root: u32) -> Vec<u32> {
    if !anatomy.roots.contains(&root) {
        return Vec::new();
    }
    let mut ids = Vec::new();
    anatomy.structures_in_node(root, &mut ids);
    ids
}

/// Top-level root (system) that owns a structure, if its primary tree node is
/// attached to a root in `anatomy.roots`.
pub fn root_of_structure(anatomy: &Anatomy, id: u32) -> Option<u32> {
    let s = anatomy.structures.get(id as usize)?;
    let root = *anatomy.node_path(s.node).first()?;
    anatomy.roots.contains(&root).then_some(root)
}

/// Flatten the contents of a single root node (excluding the root row itself),
/// starting at depth `0`. `depth_setting` is `1..=5`:
/// * `1`: flatten every structure in the root (no folders).
/// * `2..=5`: show `depth_setting - 1` folder levels, then flatten structures.
pub fn flatten_subtree(
    anatomy: &Anatomy,
    root: u32,
    expanded: &HashSet<u32>,
    depth_setting: u8,
) -> Vec<TreeRow> {
    let mut out = Vec::new();
    let Some(tn) = anatomy.nodes.get(root as usize) else {
        return out;
    };
    let d = depth_setting.clamp(1, 5);
    if d == 1 {
        let mut ids = Vec::new();
        anatomy.structures_in_node(root, &mut ids);
        for id in ids {
            out.push(TreeRow::Structure {
                id,
                depth: 0,
                flat: true,
            });
        }
        return out;
    }
    let mut counts = vec![0usize; anatomy.nodes.len()];
    fn count(anatomy: &Anatomy, node: u32, c: &mut [usize], depth: u32) -> usize {
        if depth > 64 {
            return 0;
        }
        let Some(tn) = anatomy.nodes.get(node as usize) else {
            return 0;
        };
        let mut n = tn.structures.len();
        for &ch in &tn.children {
            n += count(anatomy, ch, c, depth + 1);
        }
        if let Some(slot) = c.get_mut(node as usize) {
            *slot = n;
        }
        n
    }
    count(anatomy, root, &mut counts, 0);
    let (depth_limit, child_parent_flat) = if d == 2 {
        (0usize, true)
    } else {
        ((d - 2) as usize, false)
    };
    for &ch in &tn.children {
        walk(
            anatomy,
            ch,
            0,
            expanded,
            depth_limit,
            child_parent_flat,
            &counts,
            &mut out,
        );
    }
    for &sid in &tn.structures {
        out.push(TreeRow::Structure {
            id: sid,
            depth: 0,
            flat: false,
        });
    }
    out
}

/// Expand every ancestor folder between a structure and its root so the
/// structure row becomes visible in the collapsible sub-panel.
pub fn expand_ancestors(anatomy: &Anatomy, struct_id: u32, expanded: &mut HashSet<u32>) {
    let Some(s) = anatomy.structures.get(struct_id as usize) else {
        return;
    };
    let mut cur = Some(s.node);
    let mut guard = 0;
    while let Some(ni) = cur {
        guard += 1;
        if guard > 64 {
            break;
        }
        let Some(tn) = anatomy.nodes.get(ni as usize) else {
            break;
        };
        if tn.parent.is_some() {
            expanded.insert(ni);
        }
        cur = tn.parent;
    }
}

pub fn expand_all(anatomy: &Anatomy) -> HashSet<u32> {
    anatomy.nodes.iter().enumerate().map(|(i, _)| i as u32).collect()
}

/// Collect every structure slug inside a node's subtree.
pub fn subtree_slugs<'a>(anatomy: &'a Anatomy, node: u32, out: &mut Vec<&'a str>) {
    let mut ids = Vec::new();
    anatomy.structures_in_node(node, &mut ids);
    for id in ids {
        if let Some(s) = anatomy.structures.get(id as usize) {
            out.push(s.slug.as_str());
        }
    }
}

/// Count checked structures in every node subtree (bottom-up). Used to render
/// tri-state checkboxes in the Specification picker.
pub fn checked_counts(anatomy: &Anatomy, checked: &HashSet<String>) -> Vec<u32> {
    let mut out = vec![0u32; anatomy.nodes.len()];
    fn rec(anatomy: &Anatomy, node: u32, checked: &HashSet<String>, out: &mut [u32], depth: u32) -> u32 {
        if depth > 64 {
            return 0;
        }
        let Some(tn) = anatomy.nodes.get(node as usize) else {
            return 0;
        };
        let mut n = 0u32;
        for &sid in &tn.structures {
            if let Some(s) = anatomy.structures.get(sid as usize) {
                if checked.contains(s.slug.as_str()) {
                    n += 1;
                }
            }
        }
        for &ch in &tn.children {
            n += rec(anatomy, ch, checked, out, depth + 1);
        }
        if let Some(slot) = out.get_mut(node as usize) {
            *slot = n;
        }
        n
    }
    for &r in &anatomy.roots {
        rec(anatomy, r, checked, &mut out, 0);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tri {
    Unchecked,
    Partial,
    Checked,
}

pub fn tri_for(node_checked: u32, node_count: usize) -> Tri {
    if node_count == 0 || node_checked == 0 {
        Tri::Unchecked
    } else if node_checked as usize >= node_count {
        Tri::Checked
    } else {
        Tri::Partial
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy_core::{NodeKind, SceneState, Structure, TreeNode};
    use std::collections::HashSet;

    /// root 0 (system 0) -> [0] (child 2: [1]), [3] (child 3: [2])
    /// root 1 (system 1) -> [3]
    fn anatomy() -> Anatomy {
        let node = |slug: &str, parent: Option<u32>, children: Vec<u32>, structures: Vec<u32>, system_idx: Option<u16>| TreeNode {
            slug: slug.to_owned(),
            parent,
            name_en: slug.to_owned(),
            name_vi: None,
            kind: if children.is_empty() && structures.is_empty() {
                NodeKind::Group
            } else if parent.is_none() {
                NodeKind::System
            } else {
                NodeKind::Group
            },
            children,
            structures,
            system_idx,
            depth: 0,
        };
        Anatomy {
            roots: vec![0, 1],
            nodes: vec![
                node("root_a", None, vec![2, 3], vec![0], Some(0)),
                node("root_b", None, vec![], vec![3], Some(1)),
                node("alpha", Some(0), vec![], vec![1], None),
                node("beta", Some(0), vec![], vec![2], None),
            ],
            structures: (0..4)
                .map(|id| Structure {
                    id,
                    slug: format!("s{id}"),
                    name_en: format!("s{id}"),
                    node: 0,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn flatten_full_tree_lists_structures_then_children() {
        let a = anatomy();
        let mut expanded = HashSet::new();
        expanded.insert(0u32);
        let rows = flatten(&a, &expanded, 0, None);
        // Node0 (collapsed unless expanded), its direct structure, then children
        // 2 and 3 (collapsed). Node1 is collapsed with count 1.
        assert_eq!(
            rows,
            vec![
                TreeRow::Node { node: 0, depth: 0, has_children: true, expanded: true, flat: false, count: 3 },
                TreeRow::Structure { id: 0, depth: 1, flat: false },
                TreeRow::Node { node: 2, depth: 1, has_children: true, expanded: false, flat: false, count: 1 },
                TreeRow::Node { node: 3, depth: 1, has_children: true, expanded: false, flat: false, count: 1 },
                TreeRow::Node { node: 1, depth: 0, has_children: true, expanded: false, flat: false, count: 1 },
            ]
        );
    }

    #[test]
    fn depth_limit_lists_subtree_flat() {
        let a = anatomy();
        let expanded: HashSet<u32> = [0u32, 2].into_iter().collect();
        let rows = flatten(&a, &expanded, 1, None);
        // Node 2 sits at depth 1 with limit 1: it is flat, so its descendants
        // (structure 1) appear as flat structure rows even when unexpanded.
        assert!(matches!(
            rows[0],
            TreeRow::Node { node: 0, flat: false, count: 3, .. }
        ));
        assert_eq!(
            rows[2],
            TreeRow::Node { node: 2, depth: 1, has_children: true, expanded: true, flat: true, count: 1 }
        );
        assert_eq!(rows[3], TreeRow::Structure { id: 1, depth: 2, flat: true });
        // Node 3 is also at the cutoff, and counts as flat even though it has
        // no expanded children.
        assert_eq!(
            rows[4],
            TreeRow::Node { node: 3, depth: 1, has_children: true, expanded: false, flat: true, count: 1 }
        );
    }

    #[test]
    fn system_filter_keeps_only_matching_roots() {
        let a = anatomy();
        let filter: HashSet<u16> = [1u16].into_iter().collect();
        let rows = flatten(&a, &HashSet::new(), 0, Some(&filter));
        assert_eq!(
            rows,
            vec![TreeRow::Node { node: 1, depth: 0, has_children: true, expanded: false, flat: false, count: 1 }]
        );
    }

    #[test]
    fn root_structure_ids_lists_subtree_in_tree_order() {
        let a = anatomy();
        assert_eq!(root_structure_ids(&a, 0), vec![0, 1, 2]);
        assert_eq!(root_structure_ids(&a, 1), vec![3]);
        // Non-root nodes and unknown ids yield nothing.
        assert!(root_structure_ids(&a, 2).is_empty());
        assert!(root_structure_ids(&a, 99).is_empty());
    }

    #[test]
    fn visibility_counts_follow_scene_state() {
        let a = anatomy();
        let mut scene = SceneState::default();
        scene.ensure_len(a.structures.len());
        let counts = visibility_counts(&a, &scene);
        assert_eq!(counts[0], (3, 3));
        assert_eq!(counts[2], (1, 1));
        scene.set_visible(1, false);
        scene.set_visible(3, false);
        let counts = visibility_counts(&a, &scene);
        assert_eq!(counts[0], (2, 3));
        assert_eq!(counts[2], (0, 1));
        assert_eq!(counts[3], (1, 1));
        assert_eq!(counts[1], (0, 1));
        scene.show_all();
        assert_eq!(visibility_counts(&a, &scene)[0], (3, 3));
    }

    #[test]
    fn checked_counts_and_tri_state() {
        let a = anatomy();
        let mut checked: HashSet<String> = ["s1".to_owned()].into_iter().collect();
        let counts = checked_counts(&a, &checked);
        assert_eq!(counts[0], 1);
        assert_eq!(counts[2], 1);
        assert_eq!(counts[3], 0);
        assert_eq!(counts[1], 0);
        assert_eq!(tri_for(counts[2], 1), Tri::Checked);
        assert_eq!(tri_for(counts[3], 1), Tri::Unchecked);
        assert_eq!(tri_for(counts[0], 4), Tri::Partial);
        checked.clear();
        assert_eq!(tri_for(0, 4), Tri::Unchecked);
        assert_eq!(tri_for(0, 0), Tri::Unchecked);
    }
}
