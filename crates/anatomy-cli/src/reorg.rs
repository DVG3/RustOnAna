//! `pack reorganize`: reorganize an existing `anatomy.json` into a clean,
//! textbook / TA2 category hierarchy without touching `model.glb` or any
//! structure `slug` / `id`.

use crate::pack::slugify;
use anatomy_core::{Anatomy, NodeKind, Side, SystemInfo, TreeNode};
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;

const TA2_SYSTEMS: &[&str] = &[
    "Skeletal system",
    "Joints & Ligaments",
    "Muscular system",
    "Muscle Attachments",
    "Cardiovascular system",
    "Lymphatic system",
    "Nervous system",
    "Sense organs",
    "Respiratory system",
    "Digestive system",
    "Urinary system",
    "Reproductive system",
    "Endocrine system",
    "Integumentary system",
    "Regions of human body",
];

const REFERENCE_ROOT_NAME: &str = "Reference";

fn strip_blender_suffix(name: &str) -> (String, Option<Side>) {
    let trimmed = name.trim();
    for (suf, side) in [
        (".l", Some(Side::Left)),
        (".r", Some(Side::Right)),
        (".L", Some(Side::Left)),
        (".R", Some(Side::Right)),
        (".t", None),
        (".T", None),
    ] {
        if let Some(stem) = trimmed.strip_suffix(suf) {
            return (stem.trim().to_string(), side);
        }
    }
    (trimmed.to_string(), None)
}

fn fix_node_label(name: &str) -> String {
    match name {
        "Trigeminal nerve (IV)" => "Trigeminal nerve (V)".to_string(),
        "Genital systems" => "Reproductive system".to_string(),
        "Endocrine glands" => "Endocrine system".to_string(),
        "Joints" => "Joints & Ligaments".to_string(),
        other => other.to_string(),
    }
}

fn node_path_names(anatomy: &Anatomy, mut ni: u32) -> Vec<String> {
    let mut parts = Vec::new();
    let mut guard = 0;
    while guard < 64 {
        guard += 1;
        let Some(n) = anatomy.nodes.get(ni as usize) else {
            break;
        };
        parts.push(n.name_en.clone());
        match n.parent {
            Some(p) => ni = p,
            None => break,
        }
    }
    parts.reverse();
    parts
}

/// Classify a body region broadly from structure name + 3D bounding-box center
/// (Z-up metres, body roughly Z=0..1.74m, midline X≈0).
fn classify_attachment_region(name_lc: &str, bbox: &anatomy_core::Bounds) -> &'static str {
    let cx = (bbox.min[0] + bbox.max[0]) * 0.5;
    let cz = (bbox.min[2] + bbox.max[2]) * 0.5;

    // 1. Strong anatomical name hints
    if name_lc.contains("hallucis")
        || name_lc.contains("pedis")
        || name_lc.contains("of foot")
        || name_lc.contains("plantar")
        || name_lc.contains("tibial")
        || name_lc.contains("fibular")
        || name_lc.contains("perone")
        || name_lc.contains("gastrocnemius")
        || name_lc.contains("soleus")
        || name_lc.contains("popliteus")
        || name_lc.contains("quadriceps")
        || name_lc.contains("femor")
        || name_lc.contains("sartorius")
        || name_lc.contains("gracilis")
        || name_lc.contains("pectineus")
        || name_lc.contains("glute")
        || name_lc.contains("piriformis")
        || name_lc.contains("obturator")
        || name_lc.contains("gemell")
        || name_lc.contains("biceps femoris")
        || name_lc.contains("semitendinosus")
        || name_lc.contains("semimembranosus")
        || name_lc.contains("adductor longus")
        || name_lc.contains("adductor brevis")
        || name_lc.contains("adductor magnus")
        || name_lc.contains("adductor minimus")
        || name_lc.contains("tensor fasciae latae")
        || name_lc.contains("quadratus femoris")
        || name_lc.contains("extensor digitorum longus")
        || name_lc.contains("extensor digitorum brevis")
        || name_lc.contains("flexor digitorum longus")
        || name_lc.contains("flexor digitorum brevis")
        || name_lc.contains("quadratus plantae")
    {
        return "Lower limb";
    }
    if name_lc.contains("pollicis")
        || name_lc.contains("of hand")
        || name_lc.contains("palmar")
        || name_lc.contains("carpi")
        || name_lc.contains("radial")
        || name_lc.contains("ulnar")
        || name_lc.contains("brachi")
        || name_lc.contains("pronator")
        || name_lc.contains("supinator")
        || name_lc.contains("anconeus")
        || name_lc.contains("deltoid")
        || name_lc.contains("supraspinatus")
        || name_lc.contains("infraspinatus")
        || name_lc.contains("subscapularis")
        || name_lc.contains("teres ")
        || name_lc.contains("coracobrachialis")
        || name_lc.contains("triceps")
        || name_lc.contains("biceps")
        || name_lc.contains("flexor digitorum superficialis")
        || name_lc.contains("flexor digitorum profundus")
        || name_lc.contains("extensor digitorum")
        || name_lc.contains("extensor indicis")
        || name_lc.contains("thenar")
        || name_lc.contains("hypothenar")
        || name_lc.contains("lumbrical")
        || name_lc.contains("interosse")
        || name_lc.contains("opponens digiti minimi")
        || name_lc.contains("abductor digiti minimi")
        || name_lc.contains("flexor digiti minimi")
    {
        return "Upper limb";
    }
    if name_lc.contains("head")
        || name_lc.contains("capitis")
        || name_lc.contains("tempor")
        || name_lc.contains("masseter")
        || name_lc.contains("pterygoid")
        || name_lc.contains("digastric")
        || name_lc.contains("mylohyoid")
        || name_lc.contains("stylohyoid")
        || name_lc.contains("geniohyoid")
        || name_lc.contains("sternocleidomastoid")
        || name_lc.contains("scalen")
        || name_lc.contains("colli")
        || name_lc.contains("cervic")
        || name_lc.contains("platysma")
        || name_lc.contains("hyoid")
        || name_lc.contains("tongue")
        || name_lc.contains("gloss")
        || name_lc.contains("pharyn")
        || name_lc.contains("laryn")
        || name_lc.contains("palat")
        || name_lc.contains("ocular")
        || name_lc.contains("orbit")
        || name_lc.contains("oculi")
        || name_lc.contains("oris")
        || name_lc.contains("nasal")
        || name_lc.contains("buccinator")
        || name_lc.contains("mentalis")
        || name_lc.contains("zygomatic")
        || name_lc.contains("frontalis")
        || name_lc.contains("occipital")
        || name_lc.contains("auricul")
        || name_lc.contains("longus capitis")
        || name_lc.contains("longus colli")
        || name_lc.contains("splenius")
        || name_lc.contains("rectus capitis")
        || name_lc.contains("obliquus capitis")
    {
        return "Head & Neck";
    }
    if name_lc.contains("thorac")
        || name_lc.contains("pectoral")
        || name_lc.contains("intercostal")
        || name_lc.contains("serratus")
        || name_lc.contains("subclavi")
        || name_lc.contains("diaphragm")
        || name_lc.contains("abdom")
        || name_lc.contains("oblique")
        || name_lc.contains("transversus")
        || name_lc.contains("quadratus lumborum")
        || name_lc.contains("psoas")
        || name_lc.contains("iliacus")
        || name_lc.contains("iliopsoas")
        || name_lc.contains("latissimus")
        || name_lc.contains("trapezius")
        || name_lc.contains("rhomboid")
        || name_lc.contains("levator scapulae")
        || name_lc.contains("erector spinae")
        || name_lc.contains("iliocostalis")
        || name_lc.contains("longissimus")
        || name_lc.contains("spinalis")
        || name_lc.contains("multifidus")
        || name_lc.contains("semispinalis")
        || name_lc.contains("rotator")
        || name_lc.contains("coccyge")
        || name_lc.contains("levator ani")
        || name_lc.contains("pelv")
        || name_lc.contains("perine")
    {
        return "Trunk";
    }

    // 2. Fallback: 3D bbox position (right-handed Z-up, ~1.74m tall)
    if cz >= 1.44 {
        "Head & Neck"
    } else if cz < 0.88 {
        "Lower limb"
    } else if cx.abs() >= 0.17 {
        "Upper limb"
    } else {
        "Trunk"
    }
}

/// Classify a lymphatic structure into a body region sub-folder.
fn classify_lymphatic_group(
    name_lc: &str,
    old_region_names: &[String],
    bbox: &anatomy_core::Bounds,
) -> &'static str {
    if name_lc.contains("thymus")
        || name_lc.contains("spleen")
        || name_lc.contains("splenic")
        || name_lc.contains("bone marrow")
    {
        return "Primary lymphoid organs";
    }
    if name_lc.contains("axillary")
        || name_lc.contains("brachial")
        || name_lc.contains("cubital")
        || name_lc.contains("epitrochlear")
        || name_lc.contains("supratrochlear")
        || name_lc.contains("deltopectoral")
        || name_lc.contains("infraclavicular")
        || name_lc.contains("upper limb")
    {
        return "Upper limb";
    }
    if name_lc.contains("inguinal")
        || name_lc.contains("popliteal")
        || name_lc.contains("tibial")
        || name_lc.contains("fibular")
        || name_lc.contains("lacunar")
        || name_lc.contains("femoral")
        || name_lc.contains("lower limb")
    {
        return "Lower limb";
    }
    if name_lc.contains("parotid")
        || name_lc.contains("submandibular")
        || name_lc.contains("submental")
        || name_lc.contains("mastoid")
        || name_lc.contains("occipital")
        || name_lc.contains("facial")
        || name_lc.contains("jugular")
        || name_lc.contains("cervical")
        || name_lc.contains("supraclavicular")
        || name_lc.contains("retropharyngeal")
        || name_lc.contains("prelaryngeal")
        || name_lc.contains("pretracheal")
        || name_lc.contains("paratracheal")
        || name_lc.contains("tonsil")
        || name_lc.contains("buccal")
        || name_lc.contains("lingual")
    {
        return "Head & Neck";
    }
    if name_lc.contains("tracheobronchial")
        || name_lc.contains("bronchopulmonary")
        || name_lc.contains("mediastinal")
        || name_lc.contains("intercostal")
        || name_lc.contains("parasternal")
        || name_lc.contains("brachiocephalic")
        || name_lc.contains("phrenic")
        || name_lc.contains("pulmonary")
        || name_lc.contains("thoracic")
        || name_lc.contains("mammary")
        || name_lc.contains("pectoral")
        || name_lc.contains("subscapular")
    {
        return "Thorax";
    }
    if name_lc.contains("iliac")
        || name_lc.contains("lumbar")
        || name_lc.contains("aortic")
        || name_lc.contains("coeliac")
        || name_lc.contains("celiac")
        || name_lc.contains("gastric")
        || name_lc.contains("pyloric")
        || name_lc.contains("pancreatic")
        || name_lc.contains("hepatic")
        || name_lc.contains("mesenteric")
        || name_lc.contains("colic")
        || name_lc.contains("appendicular")
        || name_lc.contains("rectal")
        || name_lc.contains("sacral")
        || name_lc.contains("gluteal")
        || name_lc.contains("epigastric")
        || name_lc.contains("vesical")
        || name_lc.contains("uterine")
    {
        return "Abdomen & Pelvis";
    }

    // Check preserved raw region tags from `.bak`
    let has_reg = |kw: &str| old_region_names.iter().any(|r| r.to_lowercase().contains(kw));
    if has_reg("head") || has_reg("neck") {
        return "Head & Neck";
    }
    if has_reg("upper limb") {
        return "Upper limb";
    }
    if has_reg("lower limb") {
        return "Lower limb";
    }
    if has_reg("thorax") {
        return "Thorax";
    }
    if has_reg("abdomen") || has_reg("pelvis") {
        return "Abdomen & Pelvis";
    }

    // Fallback: Z-height
    let cz = (bbox.min[2] + bbox.max[2]) * 0.5;
    if cz >= 1.44 {
        "Head & Neck"
    } else if cz >= 1.22 {
        "Thorax"
    } else if cz >= 0.88 {
        "Abdomen & Pelvis"
    } else {
        "Lower limb"
    }
}

/// Classify a structure into `(target_system_idx_or_none_for_ref, sub_path)`.
/// `sub_path` is the folder path beneath the top-level root (may be empty or
/// multiple levels).
fn classify_structure(
    anatomy: &Anatomy,
    struct_id: u32,
    old_region_names: &[String],
) -> (Option<u16>, Vec<String>) {
    let s = &anatomy.structures[struct_id as usize];
    let name_lc = s.name_en.to_lowercase();
    let path = node_path_names(anatomy, s.node);
    let old_root = path.first().map(String::as_str).unwrap_or("");
    let old_sub: Vec<String> = path.iter().skip(1).map(|p| fix_node_label(p)).collect();

    // Helper for system index lookup by exact name in TA2_SYSTEMS
    let sys = |target: &str| -> Option<u16> {
        TA2_SYSTEMS
            .iter()
            .position(|&n| n == target)
            .map(|i| i as u16)
    };

    // --- 1. Explicit fixes for known Z-Anatomy raw misplacements ---
    if name_lc == "lymph node" || name_lc.ends_with("lymph node") {
        return (
            sys("Lymphatic system"),
            vec![classify_lymphatic_group(&name_lc, old_region_names, &s.bbox).to_string()],
        );
    }
    if name_lc == "coronal planes" || name_lc.contains("coronal plane") {
        return (None, vec!["Reference planes".to_string()]);
    }
    if name_lc.contains("axillary line")
        || name_lc.contains("median line")
        || name_lc.contains("paravertebral line")
        || name_lc.contains("midclavicular line")
        || name_lc.contains("scapular line")
    {
        return (None, vec!["Reference lines".to_string()]);
    }
    if name_lc.contains("parathyroid") {
        return (sys("Endocrine system"), vec!["Parathyroid glands".to_string()]);
    }

    // --- 2. Check the structure's original `systems` tag ---
    let old_sys_name = s
        .systems
        .first()
        .and_then(|&si| anatomy.systems.get(si as usize))
        .map(|si| si.name_en.as_str());

    // Muscles that were stolen into Nervous system & Sense organs!
    if old_sys_name == Some("Muscular system") && old_root == "Nervous system & Sense organs" {
        return (sys("Muscular system"), vec!["Muscles".to_string()]);
    }
    // Lymphoid organs that were stolen into Visceral systems!
    if old_sys_name == Some("Lymphoid organs") {
        return (
            sys("Lymphatic system"),
            vec![classify_lymphatic_group(&name_lc, old_region_names, &s.bbox).to_string()],
        );
    }

    // --- 3. Route by original top-level root ---
    match old_root {
        "Skeletal system" => {
            if name_lc.contains("cells of ethmoid") {
                return (sys("Skeletal system"), vec!["Cranium".to_string(), "Ethmoid bone".to_string()]);
            }
            let cleaned: Vec<String> = old_sub.into_iter().filter(|p| p != "Other").collect();
            (sys("Skeletal system"), cleaned)
        }
        "Muscular insertions" => {
            let region = classify_attachment_region(&name_lc, &s.bbox);
            let kind = if name_lc.contains("(origin") {
                "Origins"
            } else {
                "Insertions"
            };
            (
                sys("Muscle Attachments"),
                vec![region.to_string(), kind.to_string()],
            )
        }
        "Joints" => {
            let cleaned: Vec<String> = old_sub
                .into_iter()
                .filter(|p| p != "Other" && p != "Joints & Ligaments")
                .collect();
            (sys("Joints & Ligaments"), cleaned)
        }
        "Muscular system" => {
            let cleaned: Vec<String> = old_sub.into_iter().filter(|p| p != "Other").collect();
            (sys("Muscular system"), cleaned)
        }
        "Cardiovascular system" => {
            let cleaned: Vec<String> = old_sub.into_iter().filter(|p| p != "Other").collect();
            (sys("Cardiovascular system"), cleaned)
        }
        "Lymphoid organs" => (
            sys("Lymphatic system"),
            vec![classify_lymphatic_group(&name_lc, old_region_names, &s.bbox).to_string()],
        ),
        "Nervous system & Sense organs" => {
            let first_sub = old_sub.first().map(String::as_str).unwrap_or("");
            if first_sub == "Sense organs"
                || name_lc.contains("eyeball")
                || name_lc.contains("cornea")
                || name_lc.contains("retina")
                || name_lc.contains("cochlea")
                || name_lc.contains("sclera")
                || name_lc.contains("iris")
                || name_lc.contains("lens")
            {
                let rest: Vec<String> = old_sub
                    .into_iter()
                    .filter(|p| p != "Sense organs" && p != "Other")
                    .collect();
                (sys("Sense organs"), rest)
            } else {
                let rest: Vec<String> = old_sub.into_iter().filter(|p| p != "Other").collect();
                (sys("Nervous system"), rest)
            }
        }
        "Visceral systems" => {
            let first_sub = old_sub.first().map(String::as_str).unwrap_or("");
            match first_sub {
                "Respiratory system" => {
                    let rest = old_sub.into_iter().skip(1).filter(|p| p != "Other").collect();
                    (sys("Respiratory system"), rest)
                }
                "Digestive system" => {
                    let rest = old_sub.into_iter().skip(1).filter(|p| p != "Other").collect();
                    (sys("Digestive system"), rest)
                }
                "Urinary system" => {
                    let rest = old_sub.into_iter().skip(1).filter(|p| p != "Other").collect();
                    (sys("Urinary system"), rest)
                }
                "Reproductive system" | "Genital systems" => {
                    let rest = old_sub.into_iter().skip(1).filter(|p| p != "Other").collect();
                    (sys("Reproductive system"), rest)
                }
                "Endocrine system" | "Endocrine glands" => {
                    let rest = old_sub.into_iter().skip(1).filter(|p| p != "Other").collect();
                    (sys("Endocrine system"), rest)
                }
                "Lymphoid system" => (
                    sys("Lymphatic system"),
                    vec![classify_lymphatic_group(&name_lc, old_region_names, &s.bbox).to_string()],
                ),
                _ => {
                    // Unclassified visceral items (e.g. nasopharynx, meso-appendix, mucosa of nasal cavity)
                    if name_lc.contains("pharynx") || name_lc.contains("nasal") {
                        (sys("Respiratory system"), vec![])
                    } else if name_lc.contains("appendix") || name_lc.contains("palate") {
                        (sys("Digestive system"), vec![])
                    } else {
                        (sys("Digestive system"), old_sub.into_iter().filter(|p| p != "Other").collect())
                    }
                }
            }
        }
        "Regions of human body" => {
            let first_sub = old_sub.first().map(String::as_str).unwrap_or("");
            if first_sub == "Integument" {
                let rest = old_sub.into_iter().skip(1).filter(|p| p != "Other").collect();
                (sys("Integumentary system"), rest)
            } else {
                let rest = old_sub.into_iter().filter(|p| p != "Other").collect();
                (sys("Regions of human body"), rest)
            }
        }
        _ => {
            let rest = old_sub.into_iter().filter(|p| p != "Other").collect();
            (None, rest)
        }
    }
}

struct NewTree {
    nodes: Vec<TreeNode>,
    used_slugs: HashSet<String>,
    child_by_name: HashMap<(u32, String), u32>,
}

impl NewTree {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            used_slugs: HashSet::new(),
            child_by_name: HashMap::new(),
        }
    }

    fn unique_slug(&mut self, base: &str) -> String {
        let base = if base.is_empty() { "node" } else { base };
        if self.used_slugs.insert(base.to_string()) {
            return base.to_string();
        }
        let mut n = 2;
        loop {
            let cand = format!("{base}-{n}");
            if self.used_slugs.insert(cand.clone()) {
                return cand;
            }
            n += 1;
        }
    }

    fn push_root(&mut self, name: &str, kind: NodeKind, system_idx: Option<u16>) -> u32 {
        let slug = self.unique_slug(&slugify(name));
        let id = self.nodes.len() as u32;
        self.nodes.push(TreeNode {
            slug,
            parent: None,
            name_en: name.to_string(),
            name_vi: None,
            kind,
            children: Vec::new(),
            structures: Vec::new(),
            system_idx,
            depth: 0,
        });
        id
    }

    fn ensure_child(&mut self, parent: u32, name: &str, kind: NodeKind) -> u32 {
        let key = (parent, name.to_string());
        if let Some(&id) = self.child_by_name.get(&key) {
            return id;
        }
        let depth = self.nodes[parent as usize].depth + 1;
        let slug = self.unique_slug(&slugify(name));
        let id = self.nodes.len() as u32;
        self.nodes.push(TreeNode {
            slug,
            parent: Some(parent),
            name_en: name.to_string(),
            name_vi: None,
            kind,
            children: Vec::new(),
            structures: Vec::new(),
            system_idx: None,
            depth,
        });
        self.nodes[parent as usize].children.push(id);
        self.child_by_name.insert(key, id);
        id
    }
}

/// Reorganize `anatomy` in memory into the TA2 textbook hierarchy.
pub fn reorganize_anatomy(anatomy: &mut Anatomy) {
    let old_nodes_count = anatomy.nodes.len();
    let old_systems_count = anatomy.systems.len();

    // 1. Clean structure names & infer missing L/R side
    let mut suffixes_cleaned = 0usize;
    let mut sides_inferred = 0usize;
    for s in &mut anatomy.structures {
        let (clean, inferred_side) = strip_blender_suffix(&s.name_en);
        if clean != s.name_en {
            s.name_en = clean;
            suffixes_cleaned += 1;
        }
        if s.side == Side::None {
            if let Some(sd) = inferred_side {
                s.side = sd;
                sides_inferred += 1;
            } else if s.slug.ends_with("-l") {
                s.side = Side::Left;
                sides_inferred += 1;
            } else if s.slug.ends_with("-r") {
                s.side = Side::Right;
                sides_inferred += 1;
            }
        }
    }

    // 2. Build new roots
    let mut nt = NewTree::new();
    let new_systems: Vec<SystemInfo> = TA2_SYSTEMS
        .iter()
        .enumerate()
        .map(|(i, &name)| SystemInfo {
            number: (i + 1) as u32,
            name_en: name.to_string(),
            name_vi: None,
        })
        .collect();

    let mut roots: Vec<u32> = Vec::with_capacity(TA2_SYSTEMS.len() + 1);
    for (i, &name) in TA2_SYSTEMS.iter().enumerate() {
        roots.push(nt.push_root(name, NodeKind::System, Some(i as u16)));
    }
    let ref_root = nt.push_root(REFERENCE_ROOT_NAME, NodeKind::Reference, None);
    roots.push(ref_root);

    // 3. Classify & place every structure (preserving region tags by name)
    let mut old_region_names: Vec<Vec<String>> = Vec::with_capacity(anatomy.structures.len());
    for s in &anatomy.structures {
        let names = s
            .regions
            .iter()
            .filter_map(|&ri| anatomy.nodes.get(ri as usize).map(|n| n.name_en.clone()))
            .collect();
        old_region_names.push(names);
    }

    let struct_count = anatomy.structures.len();
    for id in 0..struct_count {
        let (target_sys, sub_path) = classify_structure(anatomy, id as u32, &old_region_names[id]);
        let root = match target_sys {
            Some(si) => roots[si as usize],
            None => ref_root,
        };
        let child_kind = match target_sys {
            Some(si) if TA2_SYSTEMS[si as usize] == "Regions of human body" => NodeKind::Region,
            None => NodeKind::Reference,
            _ => NodeKind::Group,
        };
        let mut cur = root;
        for seg in sub_path {
            // Skip redundant segment matching the root name itself
            if cur == root && seg.eq_ignore_ascii_case(&nt.nodes[root as usize].name_en) {
                continue;
            }
            cur = nt.ensure_child(cur, &seg, child_kind);
        }
        nt.nodes[cur as usize].structures.push(id as u32);
        let s = &mut anatomy.structures[id];
        s.node = cur;
        s.systems = match target_sys {
            Some(si) => vec![si],
            None => vec![],
        };
        s.regions.clear();
    }

    // Remap preserved region tags onto the new Regions of human body nodes.
    let mut region_id_by_name: HashMap<String, u32> = HashMap::new();
    for (i, n) in nt.nodes.iter().enumerate() {
        if n.kind == NodeKind::Region {
            region_id_by_name
                .entry(n.name_en.to_lowercase())
                .or_insert(i as u32);
        }
    }
    for (id, names) in old_region_names.into_iter().enumerate() {
        let mut remapped: Vec<u32> = Vec::new();
        for name in names {
            if let Some(&rid) = region_id_by_name.get(&name.to_lowercase()) {
                if !remapped.contains(&rid) {
                    remapped.push(rid);
                }
            }
        }
        remapped.sort_unstable();
        anatomy.structures[id].regions = remapped;
    }

    // 4. Sort children alphabetically and structures by (name_en, side, slug)
    let structures = &anatomy.structures;
    for ni in 0..nt.nodes.len() {
        let mut ids = std::mem::take(&mut nt.nodes[ni].structures);
        ids.sort_by(|&a, &b| {
            let sa = &structures[a as usize];
            let sb = &structures[b as usize];
            sa.name_en
                .to_lowercase()
                .cmp(&sb.name_en.to_lowercase())
                .then_with(|| (sa.side as u8).cmp(&(sb.side as u8)))
                .then_with(|| sa.slug.cmp(&sb.slug))
        });
        nt.nodes[ni].structures = ids;

        let mut ch = std::mem::take(&mut nt.nodes[ni].children);
        ch.sort_by(|&a, &b| {
            nt.nodes[a as usize]
                .name_en
                .to_lowercase()
                .cmp(&nt.nodes[b as usize].name_en.to_lowercase())
        });
        nt.nodes[ni].children = ch;
    }

    anatomy.systems = new_systems;
    anatomy.nodes = nt.nodes;
    anatomy.roots = roots;

    println!(
        "[reorg] systems: {} -> {} (+1 Reference), nodes: {} -> {} (all non-empty), suffixes cleaned: {}, sides inferred: {}",
        old_systems_count,
        anatomy.systems.len(),
        old_nodes_count,
        anatomy.nodes.len(),
        suffixes_cleaned,
        sides_inferred
    );
}

/// Load `dir/anatomy.json`, create `anatomy.json.bak` once, reorganize, and write back.
pub fn reorganize_pack(dir: &Path) -> Result<()> {
    let anat_path = dir.join("anatomy.json");
    let bak_path = dir.join("anatomy.json.bak");
    if !bak_path.exists() {
        std::fs::copy(&anat_path, &bak_path)
            .with_context(|| format!("backing up {} -> {}", anat_path.display(), bak_path.display()))?;
        println!("[reorg] backup created: {}", bak_path.display());
    }
    let text = std::fs::read_to_string(&bak_path)
        .with_context(|| format!("reading {}", bak_path.display()))?;
    let mut anatomy: Anatomy = serde_json::from_str(&text)
        .with_context(|| format!("parsing {}", bak_path.display()))?;
    reorganize_anatomy(&mut anatomy);
    let out = serde_json::to_vec(&anatomy).context("serializing anatomy.json")?;
    std::fs::write(&anat_path, out)
        .with_context(|| format!("writing {}", anat_path.display()))?;
    println!("[reorg] wrote {}", anat_path.display());
    Ok(())
}
