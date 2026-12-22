//! Platform-agnostic domain model of an anatomy pack.

use serde::{Deserialize, Serialize};

/// Language used for UI labels and exam prompts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Vi,
}

impl Lang {
    pub fn is_vi(self) -> bool {
        matches!(self, Lang::Vi)
    }
    pub fn toggle(self) -> Self {
        match self {
            Lang::En => Lang::Vi,
            Lang::Vi => Lang::En,
        }
    }
}

/// Anatomical side of a structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    None,
    #[serde(rename = "l")]
    Left,
    #[serde(rename = "r")]
    Right,
}

impl Side {
    pub fn label(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Side::None, _) => "",
            (Side::Left, Lang::En) => "left",
            (Side::Right, Lang::En) => "right",
            (Side::Left, Lang::Vi) => "trái",
            (Side::Right, Lang::Vi) => "phải",
        }
    }
    pub fn from_lr(s: Option<&str>) -> Self {
        match s {
            Some("l") => Side::Left,
            Some("r") => Side::Right,
            _ => Side::None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemInfo {
    pub number: u32,
    pub name_en: String,
    #[serde(default)]
    pub name_vi: Option<String>,
}

impl SystemInfo {
    pub fn name(&self, lang: Lang) -> &str {
        match lang {
            Lang::Vi => self.name_vi.as_deref().unwrap_or(&self.name_en),
            Lang::En => &self.name_en,
        }
    }
    pub fn id(&self) -> String {
        format!("system:{}", self.number)
    }
}

/// Kind of a taxonomy tree node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// Top-level organ system (Skeletal, Muscular, ...).
    #[default]
    System,
    /// Region of the human body (Head, Thorax, Left upper limb, ...).
    Region,
    /// Grouping folder inside a system.
    Group,
    /// Reference lines / planes / movements (non-anatomy helpers).
    Reference,
}

/// A folder in the structure tree.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TreeNode {
    /// Stable slug of the node (used as translation key).
    pub slug: String,
    /// Parent node index (`None` for roots).
    pub parent: Option<u32>,
    pub name_en: String,
    #[serde(default)]
    pub name_vi: Option<String>,
    pub kind: NodeKind,
    /// Ordered children node indices.
    #[serde(default)]
    pub children: Vec<u32>,
    /// Structures placed directly in this node.
    #[serde(default)]
    pub structures: Vec<u32>,
    /// For `System` nodes: index into `Anatomy::systems`.
    #[serde(default)]
    pub system_idx: Option<u16>,
    /// Depth from root (0 = root).
    #[serde(default)]
    pub depth: u16,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Bounds {
    pub fn center(&self) -> [f32; 3] {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
            (self.min[2] + self.max[2]) * 0.5,
        ]
    }
    pub fn extent(&self) -> [f32; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
    pub fn radius(&self) -> f32 {
        let e = self.extent();
        (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt() * 0.5
    }
    pub fn union(&mut self, other: &Bounds) {
        for i in 0..3 {
            self.min[i] = self.min[i].min(other.min[i]);
            self.max[i] = self.max[i].max(other.max[i]);
        }
    }
}

/// One selectable anatomical structure (rendered as a single GLB mesh node).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Structure {
    /// Dense runtime id (index in `Anatomy::structures`).
    pub id: u32,
    /// Stable slug, also the GLB node/mesh name.
    pub slug: String,
    /// English base name without side / variant markers.
    pub name_en: String,
    #[serde(default)]
    pub name_vi: Option<String>,
    pub side: Side,
    /// Inconstant / variant structure (parenthesised name, `.o`, `.e`).
    #[serde(default)]
    pub variant: bool,
    /// Primary tree node.
    pub node: u32,
    /// System indices this structure belongs to.
    #[serde(default)]
    pub systems: Vec<u16>,
    /// Region node indices this structure belongs to.
    #[serde(default)]
    pub regions: Vec<u32>,
    /// Material names, one per GLB primitive (order matters).
    #[serde(default)]
    pub materials: Vec<String>,
    /// Per-primitive index counts (order matches `materials`).
    #[serde(default)]
    pub primitive_index_counts: Vec<u32>,
    #[serde(default)]
    pub bbox: Bounds,
    #[serde(default)]
    pub hidden_default: bool,
    #[serde(default)]
    pub note_id: Option<u32>,
    #[serde(default)]
    pub triangle_count: u32,
    /// Progressive detail level 1..=5 (cumulative: shown when active level >= this).
    #[serde(default = "default_detail_level")]
    pub detail_level: u8,
}

fn default_detail_level() -> u8 {
    5
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MaterialDef {
    pub name: String,
    /// Linear RGB base colour factor.
    pub base_color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    /// `OPAQUE` or `BLEND`.
    pub alpha_mode: String,
    #[serde(default = "default_true")]
    pub double_sided: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Note {
    pub id: u32,
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub source_url: Option<String>,
}

/// The complete pack description (anatomy.json).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Anatomy {
    pub format_version: u32,
    pub pack_id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub credit: String,
    /// Height of the reference body in metres (used for penalty ratio).
    #[serde(default)]
    pub body_height_m: f32,
    #[serde(default)]
    pub systems: Vec<SystemInfo>,
    #[serde(default)]
    pub nodes: Vec<TreeNode>,
    #[serde(default)]
    pub roots: Vec<u32>,
    #[serde(default)]
    pub structures: Vec<Structure>,
    #[serde(default)]
    pub materials: Vec<MaterialDef>,
    #[serde(default)]
    pub notes: Vec<Note>,
    /// 0/absent = pack has no detail-level classification (UI disables Levels mode).
    #[serde(default)]
    pub detail_level_version: u32,
}

impl Anatomy {
    pub fn has_detail_levels(&self) -> bool {
        self.detail_level_version > 0
    }
    pub fn structure_name(&self, id: u32, lang: Lang) -> String {
        let Some(s) = self.structures.get(id as usize) else {
            return String::new();
        };
        let base = match lang {
            Lang::Vi => s.name_vi.as_deref().unwrap_or(&s.name_en),
            Lang::En => &s.name_en,
        };
        match s.side {
            Side::None => base.to_string(),
            side => format!("{base} ({})", side.label(lang)),
        }
    }

    pub fn node_name(&self, id: u32, lang: Lang) -> String {
        let Some(n) = self.nodes.get(id as usize) else {
            return String::new();
        };
        match lang {
            Lang::Vi => n.name_vi.clone().unwrap_or_else(|| n.name_en.clone()),
            Lang::En => n.name_en.clone(),
        }
    }

    pub fn system_name(&self, idx: u16, lang: Lang) -> String {
        self.systems
            .get(idx as usize)
            .map(|s| s.name(lang).to_string())
            .unwrap_or_default()
    }

    /// Path of node indices from root to `node` (inclusive).
    pub fn node_path(&self, node: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut cur = Some(node);
        let mut guard = 0;
        while let Some(n) = cur {
            if guard > 64 {
                break;
            }
            guard += 1;
            let Some(tn) = self.nodes.get(n as usize) else {
                break;
            };
            out.push(n);
            cur = tn.parent;
        }
        out.reverse();
        out
    }

    /// All structures inside a node (recursively).
    pub fn structures_in_node(&self, node: u32, out: &mut Vec<u32>) {
        let Some(tn) = self.nodes.get(node as usize) else {
            return;
        };
        out.extend_from_slice(&tn.structures);
        for &c in &tn.children {
            self.structures_in_node(c, out);
        }
    }

    pub fn structure_region_labels(&self, s: &Structure, lang: Lang) -> Vec<String> {
        s.regions
            .iter()
            .filter_map(|n| self.nodes.get(*n as usize).map(|_| self.node_name(*n, lang)))
            .collect()
    }

    pub fn note_for_structure(&self, id: u32) -> Option<&Note> {
        let s = self.structures.get(id as usize)?;
        let nid = s.note_id?;
        self.notes.iter().find(|n| n.id == nid)
    }
}
