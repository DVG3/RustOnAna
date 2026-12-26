//! Bridge between the loaded anatomy pack and the pure-Rust offline grader.
//!
//! Builds one [`Grader`] per exam session from every structure in the pack
//! (canonical English, Vietnamese overlay, and curated aliases). Also provides
//! the exam-strictness configuration and localized human-readable reason text.

use anatomy_core::{Anatomy, Lang, Side as CoreSide};
use anatomy_grader::{GradeCfg, GradeResult, GradeVerdict, Grader, Reason, Side, TargetEntry};
use std::collections::HashMap;
use std::sync::OnceLock;

const ALIASES_JSON: &str = include_str!("exam_aliases.json");

fn alias_table() -> &'static HashMap<String, Vec<String>> {
    static TABLE: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str::<HashMap<String, Vec<String>>>(ALIASES_JSON)
            .unwrap_or_default()
    })
}

fn strip_side_suffix(slug: &str) -> Option<&str> {
    for suffix in ["-left", "-right", "-l", "-r"] {
        if let Some(base) = slug.strip_suffix(suffix) {
            if !base.is_empty() && !base.ends_with('-') {
                return Some(base);
            }
        }
    }
    None
}

fn side_of(side: CoreSide) -> Side {
    match side {
        CoreSide::Left => Side::Left,
        CoreSide::Right => Side::Right,
        CoreSide::None => Side::None,
    }
}

/// Alias list for a structure slug: exact slug first, then the side-stripped
/// base slug (so curated aliases apply to both left and right copies).
pub fn aliases_for(slug: &str) -> Vec<String> {
    let table = alias_table();
    if let Some(v) = table.get(slug) {
        return v.clone();
    }
    if let Some(base) = strip_side_suffix(slug) {
        if let Some(v) = table.get(base) {
            return v.clone();
        }
    }
    Vec::new()
}

/// Build the grader for the whole pack. Cost is paid once when an exam starts.
pub fn build_grader(anatomy: &Anatomy) -> Grader {
    let mut entries = Vec::with_capacity(anatomy.structures.len());
    for s in &anatomy.structures {
        let mut names = Vec::with_capacity(4);
        names.push(s.name_en.clone());
        if let Some(vi) = s.name_vi.as_deref() {
            if !vi.trim().is_empty() && vi != s.name_en {
                names.push(vi.to_owned());
            }
        }
        for alias in aliases_for(&s.slug) {
            if !alias.trim().is_empty() && !names.iter().any(|n| n == &alias) {
                names.push(alias);
            }
        }
        let system = s
            .systems
            .first()
            .and_then(|&i| anatomy.systems.get(i as usize))
            .map(|info| info.name_en.clone())
            .unwrap_or_default();
        let region = s
            .regions
            .first()
            .map(|&r| anatomy.node_name(r, Lang::En))
            .unwrap_or_default();
        entries.push(TargetEntry {
            id: s.slug.clone(),
            canonical_en: s.name_en.clone(),
            canonical_vi: s
                .name_vi
                .as_deref()
                .filter(|v| !v.trim().is_empty())
                .map(str::to_owned),
            names,
            side: side_of(s.side),
            structure_type: String::new(),
            identifiers: Vec::new(),
            region,
            system,
        });
    }
    Grader::new(entries)
}

/// Strictness config for a Writing exam (`strict_writing` toggle).
pub fn grade_cfg(strict_writing: bool) -> GradeCfg {
    if strict_writing {
        GradeCfg::exam()
    } else {
        GradeCfg::practice()
    }
}

/// Human-readable reason line for feedback cards.
pub fn reason_text(lang: Lang, reason: Reason, verdict: GradeVerdict) -> String {
    let vi = lang == Lang::Vi;
    match (reason, verdict) {
        (Reason::Exact, _) | (_, GradeVerdict::Exact) => {
            if vi { "Chính xác" } else { "Exact" }.to_owned()
        }
        (Reason::EmptyAnswer, _) => {
            if vi { "Chưa nhập câu trả lời" } else { "No answer entered" }.to_owned()
        }
        (Reason::MissingLaterality, GradeVerdict::AcceptedWithWarning) => {
            if vi {
                "Đúng, nhưng thiếu bên (trái/phải)"
            } else {
                "Correct, but the side (left/right) is missing"
            }
            .to_owned()
        }
        (Reason::MissingLaterality, _) => {
            if vi {
                "Thiếu bên (trái/phải)"
            } else {
                "Missing side (left/right)"
            }
            .to_owned()
        }
        (Reason::OppositeLaterality, _) => {
            if vi {
                "Sai bên (trái/phải)"
            } else {
                "Wrong side (left/right)"
            }
            .to_owned()
        }
        (Reason::MissingStructureType, GradeVerdict::AcceptedWithWarning) => {
            if vi {
                "Đúng, nhưng nên ghi rõ loại cấu trúc (mạch, dây thần kinh, cơ, ...)"
            } else {
                "Correct, but include the structure type (artery, nerve, muscle, ...)"
            }
            .to_owned()
        }
        (Reason::MissingStructureType, _) => {
            if vi {
                "Thiếu loại cấu trúc"
            } else {
                "Missing structure type"
            }
            .to_owned()
        }
        (Reason::StructureTypeMismatch, _) => {
            if vi {
                "Sai loại cấu trúc"
            } else {
                "Wrong structure type"
            }
            .to_owned()
        }
        (Reason::OppositeModifier, _) => {
            if vi {
                "Sai từ chỉ hướng / đối lập (trước–sau, trên–dưới, ...)"
            } else {
                "Opposite modifier (anterior/posterior, superior/inferior, ...)"
            }
            .to_owned()
        }
        (Reason::IdentifierMismatch, _) => {
            if vi {
                "Sai số hiệu / tầng (C3, C4, dây thần kinh số ...)"
            } else {
                "Wrong number / level (C3, C4, cranial nerve ...)"
            }
            .to_owned()
        }
        (Reason::ConfusedWithOtherStructure, _) => {
            if vi {
                "Nhầm với một cấu trúc khác"
            } else {
                "Confused with another structure"
            }
            .to_owned()
        }
        (Reason::Typo, GradeVerdict::AcceptedWithWarning) => {
            if vi {
                "Đúng, nhưng có lỗi chính tả nhỏ"
            } else {
                "Correct, but contains a minor typo"
            }
            .to_owned()
        }
        (Reason::Typo, _) => {
            if vi { "Sai chính tả" } else { "Typo" }.to_owned()
        }
        (Reason::Spacing, GradeVerdict::AcceptedWithWarning) => {
            if vi {
                "Đúng, nhưng cách đặt dấu cách chưa chuẩn"
            } else {
                "Correct, but spacing differs from the standard name"
            }
            .to_owned()
        }
        (Reason::Spacing, _) => {
            if vi { "Sai dấu cách" } else { "Spacing mismatch" }.to_owned()
        }
        (Reason::WordOrder, GradeVerdict::AcceptedWithWarning) => {
            if vi {
                "Đúng, nhưng thứ tự từ khác tên chuẩn"
            } else {
                "Correct, but the word order differs from the standard name"
            }
            .to_owned()
        }
        (Reason::WordOrder, _) => {
            if vi { "Sai thứ tự từ" } else { "Word order" }.to_owned()
        }
        (Reason::MissingDiacritics, GradeVerdict::AcceptedWithWarning) => {
            if vi {
                "Đúng, nhưng thiếu dấu tiếng Việt"
            } else {
                "Correct, but Vietnamese diacritics are missing"
            }
            .to_owned()
        }
        (Reason::MissingDiacritics, _) => {
            if vi {
                "Thiếu dấu tiếng Việt"
            } else {
                "Missing diacritics"
            }
            .to_owned()
        }
        (Reason::DiacriticGuard, _) => {
            if vi {
                "Thiếu dấu làm từ bị nhầm nghĩa — không được chấp nhận"
            } else {
                "Missing diacritics change the meaning — not accepted"
            }
            .to_owned()
        }
        (Reason::Incorrect, _) => {
            if vi { "Chưa đúng" } else { "Incorrect" }.to_owned()
        }
    }
}

/// Short detail of a GradeResult for the feedback panel, including
/// "Did you mean?" suggestions already mapped to localized names by the caller.
pub fn grade_detail(grade: &GradeResult, lang: Lang, suggestion_names: &[String]) -> String {
    let mut text = reason_text(lang, grade.reason, grade.verdict);
    if !suggestion_names.is_empty() {
        let prefix = if lang == Lang::Vi {
            "Có phải bạn muốn nói:"
        } else {
            "Did you mean:"
        };
        text.push('\n');
        text.push_str(prefix);
        text.push(' ');
        text.push_str(&suggestion_names.join(", "));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy_core::{Structure, SystemInfo};

    fn writing_anatomy() -> Anatomy {
        Anatomy {
            systems: vec![SystemInfo {
                number: 0,
                name_en: "Cardio".into(),
                name_vi: Some("Tuần hoàn".into()),
            }],
            structures: vec![Structure {
                id: 0,
                slug: "radial-artery-l".into(),
                name_en: "Radial artery".into(),
                name_vi: Some("Động mạch quay".into()),
                side: CoreSide::Left,
                systems: vec![0],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn aliases_apply_to_side_stripped_slug() {
        let left = aliases_for("radial-artery-l");
        let right = aliases_for("radial-artery-r");
        assert!(left.contains(&"arteria radialis".to_owned()));
        assert_eq!(left, right);
        assert!(aliases_for("no-such-structure").is_empty());
    }

    #[test]
    fn build_grader_uses_pack_names_aliases_and_infers_type() {
        let anatomy = writing_anatomy();
        let grader = build_grader(&anatomy);
        assert_eq!(grader.len(), 1);
        let entry = grader.entry("radial-artery-l").expect("entry present");
        assert_eq!(entry.structure_type, "artery");
        assert_eq!(entry.system, "Cardio");

        let practice = grade_cfg(false);
        let strict = grade_cfg(true);
        // English canonical with side.
        let r = grader.grade("radial-artery-l", "left radial artery", &practice);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        // Curated Latin alias without/with side.
        let r = grader.grade("radial-artery-l", "arteria radialis", &practice);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::MissingLaterality);
        let r = grader.grade("radial-artery-l", "arteria radialis left", &practice);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        // Vietnamese canonical regardless of UI language.
        let r = grader.grade("radial-artery-l", "Động mạch quay trái", &strict);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        // Missing side is a warning in practice and wrong in strict mode.
        assert_eq!(
            grader
                .grade("radial-artery-l", "radial artery", &practice)
                .verdict,
            GradeVerdict::AcceptedWithWarning
        );
        assert_eq!(
            grader
                .grade("radial-artery-l", "radial artery", &strict)
                .verdict,
            GradeVerdict::Wrong
        );
    }

    /// Smoke test against the real pack, skipped when generated assets are
    /// absent (clean checkout / CI).
    #[test]
    fn real_pack_smoke_when_assets_present() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/packs/za-anatomy");
        if !dir.join("anatomy.json").exists() {
            return;
        }
        let anatomy = anatomy_data::loader::load_anatomy(&dir).expect("load pack anatomy");
        let grader = build_grader(&anatomy);
        assert_eq!(grader.len(), anatomy.structures.len());
        for s in &anatomy.structures {
            assert!(
                grader.entry(&s.slug).is_some(),
                "missing grader entry for {}",
                s.slug
            );
        }

        let practice = grade_cfg(false);
        let strict = grade_cfg(true);
        let cases: &[(&str, &str, GradeVerdict, Option<GradeVerdict>)] = &[
            ("radial-artery-l", "left radial artery", GradeVerdict::Exact, None),
            ("radial-artery-l", "Động mạch quay trái", GradeVerdict::Exact, None),
            ("radial-artery-l", "Right radial artery", GradeVerdict::Wrong, None),
            ("radial-artery-l", "left radial artey", GradeVerdict::AcceptedWithWarning, Some(GradeVerdict::Wrong)),
            ("radial-artery-l", "dong mach quay trai", GradeVerdict::AcceptedWithWarning, Some(GradeVerdict::Wrong)),
            ("radial-artery-l", "muscle", GradeVerdict::Wrong, None),
            ("sciatic-nerve-l", "ischiadic nerve left", GradeVerdict::Exact, None),
            ("vagus-nerve-x-l", "vagus", GradeVerdict::AcceptedWithWarning, Some(GradeVerdict::Wrong)),
            ("facial-nerve-vii-l", "CN VII", GradeVerdict::AcceptedWithWarning, Some(GradeVerdict::Wrong)),
            ("femoral-artery-l", "left femoral vein", GradeVerdict::Wrong, None),
        ];
        for &(slug, text, practice_verdict, strict_verdict) in cases {
            let r = grader.grade(slug, text, &practice);
            assert_eq!(r.verdict, practice_verdict, "{slug} <= {text:?}");
            if let Some(expected) = strict_verdict {
                assert_eq!(
                    grader.grade(slug, text, &strict).verdict,
                    expected,
                    "strict {slug} <= {text:?}"
                );
            }
        }
    }

    #[test]
    fn reason_text_is_localized() {
        let en = reason_text(Lang::En, Reason::MissingLaterality, GradeVerdict::Wrong);
        let vi = reason_text(Lang::Vi, Reason::MissingLaterality, GradeVerdict::Wrong);
        assert!(en.to_lowercase().contains("missing"));
        assert!(vi != en);
        assert!(reason_text(Lang::En, Reason::Exact, GradeVerdict::Exact).contains("Exact"));
    }
}
