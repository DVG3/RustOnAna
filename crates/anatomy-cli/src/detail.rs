//! Progressive anatomical detail levels (1 = overview .. 5 = full detail).
//!
//! The raw Z-Anatomy model has no detail-level metadata, so levels are assigned
//! offline from anatomical hierarchy/nomenclature first and only use bounding
//! volume as a tie-breaker within the same tissue group. Bilateral pairs are
//! forced to the same level, muscle/tendon and rib/cartilage complexes stay
//! together, and a small clinical-priority whitelist protects important small
//! structures (pituitary, coronary arteries, cranial nerves III/IV/VI, ossicles,
//! heart valves...). Overrides can be supplied in a TOML file.

use anatomy_core::{Anatomy, Structure};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

pub const DETAIL_LEVEL_VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize, Default)]
struct OverrideFile {
    #[serde(default)]
    overrides: Vec<OverrideRule>,
}

#[derive(Debug, Clone, Deserialize)]
struct OverrideRule {
    #[serde(rename = "match")]
    pattern: String,
    level: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SystemKind {
    Skeletal,
    MuscularInsertions,
    Joints,
    Muscular,
    Cardiovascular,
    Lymphoid,
    Nervous,
    Visceral,
    Regions,
    Other,
}

fn system_kind(name: &str) -> SystemKind {
    let n = name.to_lowercase();
    if n.contains("skeletal") {
        SystemKind::Skeletal
    } else if n.contains("insertion") || n.contains("attachment") {
        SystemKind::MuscularInsertions
    } else if n.contains("joint") {
        SystemKind::Joints
    } else if n.contains("muscular") {
        SystemKind::Muscular
    } else if n.contains("cardiovascular") {
        SystemKind::Cardiovascular
    } else if n.contains("lymph") {
        SystemKind::Lymphoid
    } else if n.contains("nervous") || n.contains("sense") {
        SystemKind::Nervous
    } else if n.contains("visceral")
        || n.contains("respiratory")
        || n.contains("digestive")
        || n.contains("urinary")
        || n.contains("reproductive")
        || n.contains("endocrine")
        || n.contains("integumentary")
    {
        SystemKind::Visceral
    } else if n.contains("region") {
        SystemKind::Regions
    } else {
        SystemKind::Other
    }
}

fn lower(s: &str) -> String {
    s.to_lowercase()
}

fn name_has(s: &Structure, keys: &[&str]) -> bool {
    let n = lower(&s.name_en);
    keys.iter().any(|k| n.contains(k))
}

fn mat_has(s: &Structure, keys: &[&str]) -> bool {
    s.materials.iter().any(|m| {
        let ml = lower(m);
        keys.iter().any(|k| ml.contains(k))
    })
}

fn has_bone(s: &Structure) -> bool {
    s.materials
        .iter()
        .any(|m| lower(m).starts_with("bone"))
}

fn has_teeth(s: &Structure) -> bool {
    mat_has(s, &["teeth", "dentine"])
}

fn has_cartilage(s: &Structure) -> bool {
    mat_has(s, &["cartilage"])
}

fn has_suture(s: &Structure) -> bool {
    mat_has(s, &["suture"])
}

fn has_ligament(s: &Structure) -> bool {
    mat_has(s, &["ligament"])
}

fn has_muscle(s: &Structure) -> bool {
    const ACCESSORY: &[&str] = &[
        "tendon",
        "fascia",
        "bursa",
        "ligament",
        "cartilage",
        "articular capsule",
        "fat",
    ];
    s.materials.iter().any(|m| {
        let ml = lower(m);
        !ACCESSORY.iter().any(|a| ml == *a || ml.starts_with(a))
    })
}

fn is_variant(s: &Structure) -> bool {
    s.variant
}

fn bbox_volume(s: &Structure) -> f64 {
    let e = s.bbox.extent();
    (e[0] as f64) * (e[1] as f64) * (e[2] as f64)
}

/// Small but clinically critical structures must appear early.
fn clinical_level(s: &Structure) -> Option<u8> {
    let n = lower(&s.name_en);
    let critical_l1 = [
        "pituitary",
        "hypophysis",
        "adenohypophysis",
        "neurohypophysis",
        "aortic valve",
        "mitral valve",
        "tricuspid valve",
        "pulmonary valve",
        "heart valve",
        "sinoatrial",
        "atrioventricular",
    ];
    if critical_l1.iter().any(|k| n.contains(k)) {
        return Some(1);
    }
    let critical_l2 = [
        "coronary artery",
        "circumflex artery of heart",
        "anterior interventricular",
        "circle of willis",
        "cerebral arterial circle",
        "oculomotor nerve",
        "trochlear nerve",
        "abducens nerve",
        "incus",
        "malleus",
        "stapes",
    ];
    if critical_l2.iter().any(|k| n.contains(k)) {
        return Some(2);
    }
    None
}

fn skeletal_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if let Some(l) = clinical_level(s) {
        return l;
    }
    let major_bone = [
        "femur",
        "humerus",
        "tibia",
        "fibula",
        "radius",
        "ulna",
        "patella",
        "hip bone",
        "sacrum",
        "coccyx",
        "sternum",
        "rib",
        "vertebra",
        "atlas",
        "axis",
        "frontal bone",
        "parietal bone",
        "occipital bone",
        "temporal bone",
        "sphenoid",
        "ethmoid",
        "maxilla",
        "mandible",
        "zygomatic",
        "nasal bone",
        "lacrimal",
        "vomer",
        "palatine",
        "hyoid",
        "clavicle",
        "scapula",
        "calcaneus",
        "talus",
    ];
    let small_bone = [
        "phalan",
        "carpal",
        "tarsal",
        "metacarpal",
        "metatarsal",
        "sesamoid",
        "incus",
        "malleus",
        "stapes",
        "concha",
        "ethmoid cell",
        "accessory",
    ];
    if has_bone(s) {
        if name_has(s, &major_bone) {
            1
        } else if name_has(s, &small_bone) {
            if name_has(s, &["accessory"]) { 5 } else { 2 }
        } else {
            2
        }
    } else if has_teeth(s) {
        if mat_has(s, &["dentine", "teeth-roots"]) {
            3
        } else {
            2
        }
    } else if has_cartilage(s) {
        if name_has(s, &["costal cartilage"]) {
            // Keep costal cartilages with the ribs so the thoracic cage stays closed.
            1
        } else {
            3
        }
    } else if has_suture(s) {
        4
    } else {
        5
    }
}

fn joints_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if let Some(l) = clinical_level(s) {
        return l;
    }
    if mat_has(s, &["fat"]) {
        return 5;
    }
    if mat_has(s, &["articular capsule"]) {
        return 1;
    }
    if has_cartilage(s) && !has_ligament(s) {
        return 2;
    }
    if has_ligament(s) {
        let major = [
            "cruciate",
            "collateral",
            "inguinal",
            "longitudinal",
            "flavum",
            "interosseous membrane",
            "patellar",
            "sacrotuberous",
            "sacrospinous",
            "meniscus",
        ];
        if name_has(s, &major) {
            return 2;
        }
        // Ligament tree depth tracks joint size (major joints → small ligaments).
        let depth = 4u16; // filled by caller via node depth? fallback
        let _ = depth;
        return 3;
    }
    4
}

fn muscular_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if let Some(l) = clinical_level(s) {
        return l;
    }
    if has_muscle(s) {
        // Assigned later by node depth tier (major/superficial → small/deep).
        return 0;
    }
    if mat_has(s, &["fascia", "bursa", "ligament", "cartilage", "articular capsule"]) {
        return 4;
    }
    if mat_has(s, &["tendon"]) {
        // Standalone tendons; caller links them to their muscle by name.
        return 0;
    }
    4
}

fn cardio_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if let Some(l) = clinical_level(s) {
        return l;
    }
    let heart = [
        "atrium",
        "ventricle",
        "papillary",
        "heart",
        "septum",
        "auricle",
        "valve",
        "chordae",
        "trabecula",
    ];
    if name_has(s, &heart) || mat_has(s, &["trapezius"]) {
        return 1;
    }
    let major_vessel = [
        "aorta",
        "vena cava",
        "carotid",
        "subclavian",
        "jugular",
        "femoral",
        "iliac",
        "brachial",
        "radial",
        "ulnar",
        "basilar",
        "vertebral artery",
        "pulmonary trunk",
        "portal",
        "coronary",
        "cerebral artery",
        "sciatic",
    ];
    if name_has(s, &major_vessel) {
        return 2;
    }
    if name_has(s, &["plexus", "sinus", "anastomosis"]) {
        return 4;
    }
    3
}

fn lymphoid_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if let Some(l) = clinical_level(s) {
        return l;
    }
    if mat_has(s, &["gland", "organ"]) {
        return 1;
    }
    // Lymph node groups: rank by approximate volume inside this system later.
    0
}

fn nervous_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if let Some(l) = clinical_level(s) {
        return l;
    }
    let n = lower(&s.name_en);
    // Internal CNS structures (nuclei, tracts, white matter) → deepest level.
    if mat_has(s, &["white matter", "nucleus"])
        || n.contains("nucleus")
        || n.contains("tract")
        || n.contains("fasciculus")
        || n.contains("commissure")
        || n.contains("lemniscus")
        || n.contains("radiation")
        || n.contains("fornix")
        || n.contains("peduncle")
        || n.contains("internal capsule")
    {
        return 5;
    }
    if mat_has(s, &["nerve"]) || n.contains("nerve") || n.contains("plexus") || n.contains("ganglion") {
        let cranial = [
            "olfactory nerve",
            "optic nerve",
            "oculomotor nerve",
            "trochlear nerve",
            "trigeminal nerve",
            "abducens nerve",
            "facial nerve",
            "vestibulocochlear",
            "glossopharyngeal",
            "vagus nerve",
            "accessory nerve",
            "hypoglossal",
        ];
        if cranial.iter().any(|k| n.contains(k)) {
            return 2;
        }
        if n.contains("plexus") || n.contains("cauda equina") || n.contains("trunk") {
            return 2;
        }
        if n.contains("ganglion") || n.contains("sympathetic") || n.contains("communicating") {
            return 4;
        }
        let major_nerve = [
            "sciatic nerve",
            "femoral nerve",
            "tibial nerve",
            "common fibular",
            "median nerve",
            "radial nerve",
            "ulnar nerve",
            "axillary nerve",
            "obturator nerve",
            "pudendal nerve",
            "musculocutaneous",
            "gluteal nerve",
            "phrenic nerve",
        ];
        if major_nerve.iter().any(|k| n.contains(k)) {
            return 3;
        }
        if n.contains("branch")
            || n.contains("cutaneous")
            || n.contains("muscular")
            || n.contains("articular")
            || n.contains("digital")
            || n.contains("dorsal")
            || n.contains("plantar")
            || n.contains("palmar")
            || n.contains("root")
        {
            return 4;
        }
        return 4;
    }
    // Brain surface, spinal cord, ventricles, eye and sensory organs.
    let eye = ["eye", "cornea", "lens", "retina", "iris", "sclera", "ocular"];
    if eye.iter().any(|k| n.contains(k)) || mat_has(s, &["cornea", "eye"]) {
        return 1;
    }
    if n.contains("spinal cord") || n.contains("ventricle") || n.contains("aqueduct") {
        return 2;
    }
    if mat_has(s, &["brain", "brain-inner", "cerebellum", "lcr"])
        || n.contains("lobe")
        || n.contains("gyrus")
        || n.contains("sulcus")
        || n.contains("brain")
    {
        return 1;
    }
    2
}

fn visceral_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if let Some(l) = clinical_level(s) {
        return l;
    }
    if mat_has(s, &["mucosa", "peritoneum", "fascia", "ligament"])
        || name_has(s, &["omentum", "mesentery", "pleura"])
    {
        return 4;
    }
    if name_has(s, &["segmental bronchus", "segmental"]) {
        return 4;
    }
    if name_has(s, &["bronchus", "bronchi"]) {
        return 3;
    }
    let major_organ = [
        "lung",
        "pleura",
        "liver",
        "stomach",
        "intestine",
        "colon",
        "duodenum",
        "kidney",
        "bladder",
        "spleen",
        "pancrea",
        "gallbladder",
        "esophagus",
        "trachea",
        "thyroid",
        "adrenal",
        "pituitary",
        "hypophysis",
        "uterus",
        "ovary",
        "testis",
        "prostate",
        "penis",
        "vagina",
        "rectum",
        "anus",
        "heart",
        "thymus",
    ];
    if major_organ.iter().any(|k| name_has(s, &[k])) {
        return 1;
    }
    if mat_has(s, &["gland", "organ"]) || name_has(s, &["duct", "ureter", "urethra"]) {
        return 2;
    }
    3
}

fn regions_level(s: &Structure) -> u8 {
    if is_variant(s) {
        return 5;
    }
    if mat_has(s, &["black", "nail"]) {
        return 4;
    }
    0
}

fn norm_tokens(s: &str) -> Vec<String> {
    lower(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 3)
        .filter(|t| {
            !matches!(
                *t,
                "the" | "of" | "muscle" | "muscles" | "tendon" | "aponeurosis" | "part" | "head"
            )
        })
        .map(|t| t.to_string())
        .collect()
}

fn tendon_matches_muscle(tendon: &Structure, muscles: &[&Structure]) -> Option<u8> {
    let t_tokens = norm_tokens(&tendon.name_en);
    if t_tokens.is_empty() {
        return None;
    }
    let mut best: Option<(usize, u8)> = None;
    for m in muscles {
        let mut overlap = 0usize;
        for mt in norm_tokens(&m.name_en) {
            if t_tokens.contains(&mt) {
                overlap += 1;
            }
        }
        if overlap > 0 {
            let lvl = m.detail_level;
            if best.map_or(true, |(b, _)| overlap > b) {
                best = Some((overlap, lvl));
            }
        }
    }
    best.map(|(_, lvl)| lvl)
}

fn symmetry_key(s: &Structure) -> String {
    let mut k = lower(&s.slug);
    if k.ends_with("-l") || k.ends_with("-r") {
        k.truncate(k.len() - 2);
    }
    k
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.to_lowercase();
    let t = text.to_lowercase();
    if !p.contains('*') {
        return t == p;
    }
    let parts: Vec<&str> = p.split('*').collect();
    if !parts.first().map_or(true, |first| t.starts_with(first)) {
        return false;
    }
    if !parts.last().map_or(true, |last| t.ends_with(last)) {
        return false;
    }
    let mut pos = 0usize;
    for part in &parts[1..parts.len().saturating_sub(1)] {
        if let Some(found) = t[pos..].find(part) {
            pos += found + part.len();
        } else {
            return false;
        }
    }
    true
}

fn apply_symmetry(structures: &mut [Structure]) {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, s) in structures.iter().enumerate() {
        groups.entry(symmetry_key(s)).or_default().push(i);
    }
    // Every bilateral/variant pair gets the earliest (minimum) level so both sides
    // always appear together.
    for indices in groups.values() {
        if indices.len() > 1 {
            let min_level = indices
                .iter()
                .map(|&i| structures[i].detail_level)
                .min()
                .unwrap_or(5);
            for &i in indices {
                structures[i].detail_level = min_level;
            }
        }
    }
}

/// Assign detail levels (1..=5) to every structure in `anatomy`.
/// Returns `(system_name, [count_per_level; 5])`.
pub fn assign_detail_levels(
    anatomy: &mut Anatomy,
    overrides_path: Option<&Path>,
) -> Result<Vec<(String, [usize; 5])>> {
    let kinds: Vec<SystemKind> = anatomy
        .systems
        .iter()
        .map(|s| system_kind(&s.name_en))
        .collect();
    let node_depths: Vec<u16> = anatomy.nodes.iter().map(|n| n.depth).collect();

    // 1) Initial nomenclature/material pass.
    for s in &mut anatomy.structures {
        let kind = s
            .systems
            .first()
            .and_then(|&i| kinds.get(i as usize))
            .copied()
            .unwrap_or(SystemKind::Other);
        let mut lvl = match kind {
            SystemKind::Skeletal => skeletal_level(s),
            SystemKind::MuscularInsertions => 5,
            SystemKind::Joints => joints_level(s),
            SystemKind::Muscular => muscular_level(s),
            SystemKind::Cardiovascular => cardio_level(s),
            SystemKind::Lymphoid => lymphoid_level(s),
            SystemKind::Nervous => nervous_level(s),
            SystemKind::Visceral => visceral_level(s),
            SystemKind::Regions => regions_level(s),
            SystemKind::Other => 5,
        };
        // Muscular system: node depth encodes superficial/major → small/deep.
        if kind == SystemKind::Muscular && lvl == 0 {
            let depth = node_depths.get(s.node as usize).copied().unwrap_or(5);
            lvl = match depth {
                0..=2 => 1,
                3 => 2,
                4 => 3,
                5 => 4,
                _ => 5,
            };
        }
        // Ligaments / nodes / skin regions: size as a tie-breaker inside group.
        if kind == SystemKind::Joints && has_ligament(s) {
            let depth = node_depths.get(s.node as usize).copied().unwrap_or(5);
            lvl = match depth {
                0..=3 => 2,
                4..=5 => 3,
                6 => 4,
                _ => 5,
            };
        }
        if kind == SystemKind::Lymphoid && lvl == 0 {
            // handled by volume rank below
            lvl = 0;
        }
        if kind == SystemKind::Regions && lvl == 0 {
            lvl = 0;
        }
        s.detail_level = lvl;
    }

    // 2) Rank lymph nodes and skin regions by bbox volume (tie-breaker only).
    for (si, kind) in kinds.iter().enumerate() {
        if *kind == SystemKind::Lymphoid {
            let mut ids: Vec<usize> = anatomy
                .structures
                .iter()
                .enumerate()
                .filter(|(_, s)| s.systems.contains(&(si as u16)) && s.detail_level == 0)
                .map(|(i, _)| i)
                .collect();
            ids.sort_by(|&a, &b| {
                bbox_volume(&anatomy.structures[b])
                    .total_cmp(&bbox_volume(&anatomy.structures[a]))
                    .then_with(|| anatomy.structures[a].slug.cmp(&anatomy.structures[b].slug))
            });
            let n = ids.len().max(1);
            for (rank, &i) in ids.iter().enumerate() {
                let frac = rank as f64 / n as f64;
                anatomy.structures[i].detail_level = if frac < 0.20 {
                    2
                } else if frac < 0.55 {
                    3
                } else {
                    4
                };
            }
        }
        if *kind == SystemKind::Regions {
            let mut ids: Vec<usize> = anatomy
                .structures
                .iter()
                .enumerate()
                .filter(|(_, s)| s.systems.contains(&(si as u16)) && s.detail_level == 0)
                .map(|(i, _)| i)
                .collect();
            ids.sort_by(|&a, &b| {
                bbox_volume(&anatomy.structures[b])
                    .total_cmp(&bbox_volume(&anatomy.structures[a]))
                    .then_with(|| anatomy.structures[a].slug.cmp(&anatomy.structures[b].slug))
            });
            let n = ids.len().max(1);
            for (rank, &i) in ids.iter().enumerate() {
                let frac = rank as f64 / n as f64;
                anatomy.structures[i].detail_level = if frac < 0.25 {
                    1
                } else if frac < 0.50 {
                    2
                } else if frac < 0.75 {
                    3
                } else {
                    4
                };
            }
        }
    }

    // 3) Link standalone tendons to their muscle belly when names match.
    let muscle_levels: Vec<(String, u8)> = anatomy
        .structures
        .iter()
        .filter(|s| has_muscle(s))
        .map(|s| (s.name_en.clone(), s.detail_level))
        .collect();
    let muscle_refs: Vec<Structure> = anatomy
        .structures
        .iter()
        .filter(|s| has_muscle(s))
        .cloned()
        .collect();
    for s in &mut anatomy.structures {
        if mat_has(s, &["tendon"]) && !has_muscle(s) {
            if let Some(lvl) = tendon_matches_muscle(s, &muscle_refs.iter().collect::<Vec<_>>()) {
                s.detail_level = lvl;
            } else if name_has(s, &["calcaneal", "iliotibial", "patellar", "achilles"]) {
                s.detail_level = 2;
            } else {
                s.detail_level = 4;
            }
        }
    }
    let _ = muscle_levels;

    for s in &mut anatomy.structures {
        if s.detail_level == 0 {
            s.detail_level = 5;
        }
        s.detail_level = s.detail_level.clamp(1, 5);
    }

    // 4) Bilateral symmetry lock.
    apply_symmetry(&mut anatomy.structures);

    // 5) Manual overrides (exact slug/name or wildcard pattern).
    if let Some(path) = overrides_path {
        if path.exists() {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("reading overrides {}", path.display()))?;
            let parsed: OverrideFile = toml::from_str(&text)
                .with_context(|| format!("parsing overrides {}", path.display()))?;
            let rules: Vec<OverrideRule> = parsed
                .overrides
                .into_iter()
                .filter(|r| (1..=5).contains(&r.level))
                .collect();
            for s in &mut anatomy.structures {
                for rule in &rules {
                    if wildcard_match(&rule.pattern, &s.slug)
                        || wildcard_match(&rule.pattern, &s.name_en)
                    {
                        s.detail_level = rule.level;
                    }
                }
            }
            // Overrides on one side still keep bilateral pairs aligned.
            apply_symmetry(&mut anatomy.structures);
        }
    }

    anatomy.detail_level_version = DETAIL_LEVEL_VERSION;

    // Summary per system / level.
    let mut summary = Vec::new();
    for (si, sys) in anatomy.systems.iter().enumerate() {
        let mut counts = [0usize; 5];
        for s in &anatomy.structures {
            if s.systems.contains(&(si as u16)) {
                let l = s.detail_level.clamp(1, 5) as usize;
                counts[l - 1] += 1;
            }
        }
        summary.push((sys.name_en.clone(), counts));
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy_core::{Bounds, Structure, SystemInfo};

    fn structure(id: u32, slug: &str, name: &str, sys: u16, mats: &[&str]) -> Structure {
        Structure {
            id,
            slug: slug.into(),
            name_en: name.into(),
            node: 0,
            systems: vec![sys],
            materials: mats.iter().map(|s| s.to_string()).collect(),
            bbox: Bounds {
                min: [0.0, 0.0, 0.0],
                max: [0.1, 0.1, 0.1],
            },
            ..Default::default()
        }
    }

    #[test]
    fn wildcard_patterns_match() {
        assert!(wildcard_match("pituitary*", "pituitary-gland"));
        assert!(wildcard_match("*coronary*", "left-coronary-artery"));
        assert!(!wildcard_match("pituitary*", "left-coronary-artery"));
        assert!(wildcard_match("exact-slug", "exact-slug"));
    }

    #[test]
    fn assigns_levels_with_symmetry_and_clinical_priority() {
        let mut a = Anatomy {
            systems: vec![
                SystemInfo {
                    number: 1,
                    name_en: "Skeletal system".into(),
                    name_vi: None,
                },
                SystemInfo {
                    number: 2,
                    name_en: "Visceral systems".into(),
                    name_vi: None,
                },
                SystemInfo {
                    number: 3,
                    name_en: "Nervous system & Sense organs".into(),
                    name_vi: None,
                },
            ],
            nodes: vec![anatomy_core::TreeNode::default()],
            roots: vec![0],
            structures: vec![
                structure(0, "femur-l", "Femur.l", 0, &["Bone", "Cartilage"]),
                structure(1, "femur-r", "Femur.r", 0, &["Bone", "Cartilage"]),
                structure(2, "rib-l", "Fifth rib", 0, &["Bone"]),
                structure(
                    3,
                    "costal-cartilage-l",
                    "Costal cartilage of fifth rib",
                    0,
                    &["Cartilage"],
                ),
                structure(4, "pituitary-gland", "Pituitary gland", 1, &["Gland"]),
                structure(5, "coronary-l", "Left coronary artery", 1, &["Artery"]),
                structure(6, "coronary-r", "Right coronary artery", 1, &["Artery"]),
                structure(7, "abducens-l", "Abducens nerve (VI)", 2, &["Nerve-6"]),
                structure(8, "white-matter", "Corticospinal tract", 2, &["White matter"]),
            ],
            ..Default::default()
        };
        let summary = assign_detail_levels(&mut a, None).unwrap();
        assert_eq!(a.detail_level_version, DETAIL_LEVEL_VERSION);
        assert!(summary.len() == 3);
        for s in &a.structures {
            assert!((1..=5).contains(&s.detail_level), "{} -> {}", s.slug, s.detail_level);
        }
        // Bilateral pairs share a level.
        assert_eq!(a.structures[0].detail_level, a.structures[1].detail_level);
        assert_eq!(a.structures[5].detail_level, a.structures[6].detail_level);
        // Clinical priorities / continuity.
        assert_eq!(a.structures[4].detail_level, 1, "pituitary must be early");
        assert_eq!(a.structures[5].detail_level, 2, "coronary artery");
        assert_eq!(a.structures[7].detail_level, 2, "abducens nerve");
        assert_eq!(a.structures[8].detail_level, 5, "CNS tract/white matter");
        assert_eq!(
            a.structures[2].detail_level, a.structures[3].detail_level,
            "rib stays with costal cartilage"
        );
    }
}

/// Write a full CSV report for human audit and print a per-level summary.
pub fn write_report(anatomy: &Anatomy, _summary: &[(String, [usize; 5])], path: &Path) -> Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(f, "system,detail_level,slug,name_en,materials")?;
    for (si, sys) in anatomy.systems.iter().enumerate() {
        for s in &anatomy.structures {
            if s.systems.contains(&(si as u16)) {
                let name = s.name_en.replace('"', "\"\"");
                writeln!(
                    f,
                    "\"{}\",{},\"{}\",\"{}\",\"{}\"",
                    sys.name_en.replace('"', "\"\""),
                    s.detail_level,
                    s.slug,
                    name,
                    s.materials.join(" | ")
                )?;
            }
        }
    }
    f.flush()?;
    Ok(())
}
