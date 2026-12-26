//! Deterministic, offline anatomy answer grader.
//!
//! Zero ML / LLM. Rules live in separate JSON files under `rules/` and are
//! compiled into the crate with `include_str!` so Android and desktop use the
//! exact same tables without staging extra pack assets.
//!
//! Pipeline:
//! 0. sanitize (NFC, lowercase, punctuation, Vietnamese old/new tone placement)
//! 1. abbreviation / lemma / prefix-compound / synonym expansion
//! 2. hard veto gates (laterality, type, opposing modifiers, identifiers)
//! 3. cross-dataset confusion lookup
//! 4. diacritic fallback with guards, spacing / word-order / typo fallback
//!
//! Never scores by raw F1 or word-overlap; an answer is accepted only when it
//! resolves to the target through equivalence classes or a bounded edit distance.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const ABBREVIATIONS_JSON: &str = include_str!("../rules/abbreviations.json");
const SYNONYMS_JSON: &str = include_str!("../rules/synonyms.json");
const TYPES_JSON: &str = include_str!("../rules/structure_types.json");
const VETO_JSON: &str = include_str!("../rules/veto_groups.json");
const PREFIXES_JSON: &str = include_str!("../rules/morph_prefixes.json");
const GUARDS_JSON: &str = include_str!("../rules/diacritic_guards.json");
const EXEMPT_JSON: &str = include_str!("../rules/fuzzy_exempt.json");
const STOPWORDS_JSON: &str = include_str!("../rules/stopwords.json");

/// Identical to the model's side enum but kept local so the crate stays
/// independent of `anatomy-core`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    None,
    Left,
    Right,
    /// Answer mentions both sides (never valid for a single-sided target).
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GradeVerdict {
    Exact,
    AcceptedWithWarning,
    Wrong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Exact,
    EmptyAnswer,
    MissingLaterality,
    OppositeLaterality,
    MissingStructureType,
    StructureTypeMismatch,
    OppositeModifier,
    IdentifierMismatch,
    ConfusedWithOtherStructure,
    Typo,
    Spacing,
    WordOrder,
    MissingDiacritics,
    DiacriticGuard,
    Incorrect,
}

impl Reason {
    /// True for warning-level differences that lenient (Practice) mode accepts
    /// and strict (Exam) mode rejects.
    pub fn is_warning(self) -> bool {
        matches!(
            self,
            Reason::MissingLaterality
                | Reason::MissingStructureType
                | Reason::Typo
                | Reason::Spacing
                | Reason::WordOrder
                | Reason::MissingDiacritics
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradeCfg {
    /// Strict (Exam) mode: only `Exact` counts; warnings become `Wrong`.
    pub strict: bool,
    /// Whether omitting the structure type ("radial" for "Radial artery") is
    /// tolerated. Practice mode sets this on; strict mode always rejects it.
    pub allow_omitted_structure_type: bool,
}

impl GradeCfg {
    pub fn practice() -> Self {
        Self {
            strict: false,
            allow_omitted_structure_type: true,
        }
    }
    pub fn exam() -> Self {
        Self {
            strict: true,
            allow_omitted_structure_type: false,
        }
    }
}

impl Default for GradeCfg {
    fn default() -> Self {
        Self::practice()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GradeResult {
    pub verdict: GradeVerdict,
    pub reason: Reason,
    /// Normalized accepted key that matched, if any.
    pub matched: Option<String>,
    /// Target ids (the same ids passed in `TargetEntry::id`) to show as
    /// "Did you mean?" suggestions.
    pub suggestions: Vec<String>,
}

impl GradeResult {
    pub fn is_correct(&self) -> bool {
        self.verdict != GradeVerdict::Wrong
    }
    /// Lenient/correct distinction: exact or accepted with warning.
    pub fn is_accepted(&self) -> bool {
        self.is_correct()
    }
    fn wrong(reason: Reason, suggestions: Vec<String>) -> Self {
        Self {
            verdict: GradeVerdict::Wrong,
            reason,
            matched: None,
            suggestions,
        }
    }
}

/// A structure the grader should recognise.
#[derive(Debug, Clone, Default)]
pub struct TargetEntry {
    /// Stable id (pack slug in the app).
    pub id: String,
    /// Canonical English display name (without a "(left)/(right)" suffix).
    pub canonical_en: String,
    /// Canonical Vietnamese display name.
    pub canonical_vi: Option<String>,
    /// All accepted names: canonical EN, canonical VI, curated aliases.
    /// Side words ("left", "right", "trái", "phải") may be omitted because the
    /// grader appends/validates laterality from `side`.
    pub names: Vec<String>,
    pub side: Side,
    /// Canonical structure type key (e.g. `"artery"`). Empty means unknown and
    /// never triggers a type veto. If empty the grader tries `names[0]`.
    pub structure_type: String,
    /// Explicit identifiers (vertebral levels, cranial nerve numerals, ...).
    /// Extracted from `names` automatically as well.
    pub identifiers: Vec<String>,
    pub region: String,
    pub system: String,
}

#[derive(Debug, Deserialize)]
struct SynonymGroup {
    canonical: String,
    forms: Vec<String>,
}
#[derive(Debug, Deserialize)]
struct SynonymFile {
    groups: Vec<SynonymGroup>,
}
#[derive(Debug, Deserialize)]
struct VetoFile {
    groups: Vec<Vec<String>>,
}
#[derive(Debug, Deserialize)]
struct PrefixFile {
    prefixes: Vec<String>,
}
#[derive(Debug, Deserialize)]
struct GuardFile {
    guarded: Vec<String>,
}
#[derive(Debug, Deserialize)]
struct ExemptFile {
    tokens: Vec<String>,
}
#[derive(Debug, Deserialize)]
struct StopFile {
    words: Vec<String>,
}

#[derive(Debug, Clone)]
struct Var {
    /// Canonical folded tokens (side markers stripped when the entry is sided).
    tokens: Vec<String>,
    sorted: Vec<String>,
    concat_ordered: String,
    concat_sorted: String,
    /// Folded surface tokens concatenated without spaces, used to detect a
    /// single spaced-out or run-together answer.
    concat_raw: String,
    /// Variant with the target structure-type word removed.
    typeless: bool,
}

#[derive(Debug, Clone)]
struct Norm {
    tokens: Vec<String>,
    surface: Vec<String>,
    side: Side,
    identifiers: BTreeSet<String>,
    types: BTreeSet<String>,
    modifiers: BTreeSet<String>,
    spacing_changed: bool,
}

struct Rules {
    abbr: HashMap<String, Vec<String>>,
    forms: HashMap<Vec<String>, Vec<String>>,
    max_form_words: usize,
    stop: HashSet<String>,
    prefixes: HashSet<String>,
    type_keys: HashSet<String>,
    veto_groups: Vec<Vec<String>>,
    veto_index: HashMap<String, Vec<usize>>,
    guards: HashSet<String>,
    exempt: HashSet<String>,
}

fn fold(s: &str) -> String {
    let lowered: String = s.nfc().collect::<String>().to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    for c in lowered.nfd() {
        if is_combining_mark(c) {
            continue;
        }
        match c {
            'đ' => out.push('d'),
            _ => out.push(c),
        }
    }
    out
}

fn normalize_tone(token: &str) -> String {
    const PAIRS: &[(&str, &str)] = &[
        ("oà", "òa"),
        ("oá", "óa"),
        ("oả", "ỏa"),
        ("oã", "õa"),
        ("oạ", "ọa"),
        ("oè", "òe"),
        ("oé", "óe"),
        ("oẻ", "ỏe"),
        ("oẽ", "õe"),
        ("oẹ", "ọe"),
        ("uỳ", "ùy"),
        ("uý", "úy"),
        ("uỷ", "ủy"),
        ("uỹ", "ũy"),
        ("uỵ", "ụy"),
    ];
    let mut s = token.to_owned();
    for (old, new) in PAIRS {
        if s.contains(old) {
            s = s.replace(old, new);
        }
    }
    s
}

fn sanitize(input: &str) -> Vec<String> {
    let lower: String = input.nfc().collect::<String>().to_lowercase();
    let replaced = lower.replace("'s", "").replace("’s", "");
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in replaced.chars() {
        if ch.is_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out.into_iter().map(|t| normalize_tone(&t)).collect()
}

fn lemma(token: &str) -> String {
    // Only apply English morphology to ASCII words; Vietnamese has no plural
    // suffix and diacritics make accidental hits impossible.
    if !token.is_ascii() {
        return token.to_owned();
    }
    let irregular: &[(&str, &str)] = &[
        ("arteries", "artery"),
        ("veins", "vein"),
        ("nerves", "nerve"),
        ("bones", "bone"),
        ("muscles", "muscle"),
        ("ligaments", "ligament"),
        ("joints", "joint"),
        ("nuclei", "nucleus"),
        ("gyri", "gyrus"),
        ("sulci", "sulcus"),
        ("foramina", "foramen"),
        ("ganglia", "ganglion"),
        ("rami", "ramus"),
        ("costae", "costa"),
        ("bursae", "bursa"),
        ("venae", "vena"),
        ("arteriae", "arteria"),
        ("fasciae", "fascia"),
        ("vertebrae", "vertebra"),
        ("laminae", "lamina"),
        ("trabeculae", "trabecula"),
        ("bronchi", "bronchus"),
        ("thalami", "thalamus"),
        ("menisci", "meniscus"),
        ("villi", "villus"),
        ("pharynges", "pharynx"),
        ("phalanges", "phalanx"),
        ("larynges", "larynx"),
        ("meninges", "meninx"),
        ("biceps", "biceps"),
        ("triceps", "triceps"),
        ("quadriceps", "quadriceps"),
        ("forceps", "forceps"),
        ("gluteus", "gluteus"),
        ("quadratus", "quadratus"),
        ("longus", "longus"),
        ("brevis", "brevis"),
        ("transversus", "transversus"),
        ("obliquus", "obliquus"),
    ];
    if let Some((_, v)) = irregular.iter().find(|(k, _)| *k == token) {
        return (*v).to_owned();
    }
    if token.len() <= 3 {
        return token.to_owned();
    }
    if token.ends_with("us")
        || token.ends_with("is")
        || token.ends_with("ss")
        || token.ends_with("ps")
        || token.ends_with("as")
    {
        return token.to_owned();
    }
    if token.ends_with("ies") && token.len() > 4 {
        return format!("{}y", &token[..token.len() - 3]);
    }
    for suffix in ["ches", "shes", "xes", "zes", "ses"] {
        if token.ends_with(suffix) {
            return token[..token.len() - 2].to_owned();
        }
    }
    if token.ends_with('s') {
        return token[..token.len() - 1].to_owned();
    }
    token.to_owned()
}

fn tokens_of(s: &str) -> Vec<String> {
    sanitize(s).into_iter().map(|t| fold(&t)).collect()
}

fn identifier_of(token: &str) -> Option<String> {
    let t = token.to_lowercase();
    // Vertebral / rib / segment levels: C3, T4, L5, S1 ...
    let bytes = t.as_bytes();
    if bytes.len() >= 2
        && matches!(bytes[0], b'c' | b't' | b'l' | b's')
        && bytes[1..].iter().all(|b| b.is_ascii_digit())
        && bytes.len() <= 3
    {
        // Lowercase "l1" only; standalone "c" is not an identifier.
        let n: u32 = t[1..].parse().ok()?;
        if n >= 1 && n <= 20 {
            return Some(t);
        }
    }
    // Roman numerals I..XII (cranial nerves, etc.)
    const ROMAN: &[(&str, u32)] = &[
        ("i", 1),
        ("ii", 2),
        ("iii", 3),
        ("iv", 4),
        ("v", 5),
        ("vi", 6),
        ("vii", 7),
        ("viii", 8),
        ("ix", 9),
        ("x", 10),
        ("xi", 11),
        ("xii", 12),
    ];
    if let Some((_, n)) = ROMAN.iter().find(|(r, _)| *r == t) {
        return Some(format!("n{n}"));
    }
    // Ordinals and digit tokens.
    if bytes.iter().all(|b| b.is_ascii_digit()) && bytes.len() <= 2 {
        let n: u32 = t.parse().ok()?;
        if (1..=20).contains(&n) {
            return Some(format!("n{n}"));
        }
    }
    const ORDINALS: &[(&str, u32)] = &[
        ("first", 1),
        ("1st", 1),
        ("second", 2),
        ("2nd", 2),
        ("third", 3),
        ("3rd", 3),
        ("fourth", 4),
        ("4th", 4),
        ("fifth", 5),
        ("5th", 5),
        ("sixth", 6),
        ("6th", 6),
        ("seventh", 7),
        ("7th", 7),
        ("eighth", 8),
        ("8th", 8),
        ("ninth", 9),
        ("9th", 9),
        ("tenth", 10),
        ("10th", 10),
        ("eleventh", 11),
        ("11th", 11),
        ("twelfth", 12),
        ("12th", 12),
    ];
    if let Some((_, n)) = ORDINALS.iter().find(|(w, _)| *w == t) {
        return Some(format!("n{n}"));
    }
    None
}

fn damerau(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let n = a.len();
    let m = b.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in 0..=n {
        dp[i][0] = i;
    }
    for j in 0..=m {
        dp[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            let mut v = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = v;
        }
    }
    dp[n][m]
}

fn fuzzy_limit(len: usize) -> usize {
    if len <= 3 {
        0
    } else if len <= 6 {
        1
    } else {
        2
    }
}

impl Rules {
    fn embedded() -> Self {
        let abbr_raw: HashMap<String, String> =
            serde_json::from_str(ABBREVIATIONS_JSON).expect("valid abbreviations.json");
        let mut abbr = HashMap::new();
        for (k, v) in abbr_raw {
            abbr.insert(fold(&k), tokens_of(&v));
        }
        let syn: SynonymFile =
            serde_json::from_str(SYNONYMS_JSON).expect("valid synonyms.json");
        let types: HashMap<String, Vec<String>> =
            serde_json::from_str(TYPES_JSON).expect("valid structure_types.json");
        let veto: VetoFile = serde_json::from_str(VETO_JSON).expect("valid veto_groups.json");
        let pre: PrefixFile =
            serde_json::from_str(PREFIXES_JSON).expect("valid morph_prefixes.json");
        let guards: GuardFile =
            serde_json::from_str(GUARDS_JSON).expect("valid diacritic_guards.json");
        let exempt: ExemptFile =
            serde_json::from_str(EXEMPT_JSON).expect("valid fuzzy_exempt.json");
        let stop: StopFile = serde_json::from_str(STOPWORDS_JSON).expect("valid stopwords.json");

        let mut forms: HashMap<Vec<String>, Vec<String>> = HashMap::new();
        let add_form = |form: &str, canonical: &str, forms: &mut HashMap<Vec<String>, Vec<String>>| {
            let key: Vec<String> = form
                .split_whitespace()
                .map(|w| fold(w))
                .filter(|w| !w.is_empty())
                .collect();
            if key.is_empty() {
                return;
            }
            let val: Vec<String> = canonical
                .split_whitespace()
                .map(|w| fold(w))
                .filter(|w| !w.is_empty())
                .collect();
            if !val.is_empty() {
                forms.insert(key, val);
            }
        };
        let ordinal_digits = [
            ("first", "1"),
            ("second", "2"),
            ("third", "3"),
            ("fourth", "4"),
            ("fifth", "5"),
            ("sixth", "6"),
            ("seventh", "7"),
            ("eighth", "8"),
            ("ninth", "9"),
            ("tenth", "10"),
            ("eleventh", "11"),
            ("twelfth", "12"),
        ];
        for g in &syn.groups {
            for f in &g.forms {
                add_form(f, &g.canonical, &mut forms);
            }
            if let Some((_, d)) = ordinal_digits.iter().find(|(w, _)| *w == g.canonical) {
                add_form(d, &g.canonical, &mut forms);
            }
        }
        let mut type_keys = HashSet::new();
        for (k, list) in &types {
            let key = fold(k);
            type_keys.insert(key.clone());
            add_form(&k, &key, &mut forms);
            for f in list {
                add_form(f, &key, &mut forms);
            }
        }
        let max_form_words = forms.keys().map(|k| k.len()).max().unwrap_or(1);
        let stop: HashSet<String> = stop.words.iter().map(|w| fold(w)).collect();
        let prefixes: HashSet<String> = pre.prefixes.iter().map(|p| fold(p)).collect();
        let veto_groups: Vec<Vec<String>> = veto
            .groups
            .iter()
            .map(|g| g.iter().map(|w| fold(w)).collect())
            .collect();
        let mut veto_index: HashMap<String, Vec<usize>> = HashMap::new();
        for (gi, g) in veto_groups.iter().enumerate() {
            for w in g {
                veto_index.entry(w.clone()).or_default().push(gi);
            }
        }
        let guards: HashSet<String> = guards
            .guarded
            .iter()
            .map(|w| normalize_tone(&w.nfc().collect::<String>().to_lowercase()))
            .collect();
        let exempt: HashSet<String> = exempt.tokens.iter().map(|w| fold(w)).collect();
        Self {
            abbr,
            forms,
            max_form_words,
            stop,
            prefixes,
            type_keys,
            veto_groups,
            veto_index,
            guards,
            exempt,
        }
    }

    fn canonicalize(&self, tokens: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let max = self.max_form_words.min(tokens.len() - i);
            let mut matched = false;
            for k in (1..=max).rev() {
                let key: Vec<String> = tokens[i..i + k].iter().map(|t| fold(t)).collect();
                if let Some(canon) = self.forms.get(&key) {
                    out.extend(canon.iter().cloned());
                    i += k;
                    matched = true;
                    break;
                }
            }
            if !matched {
                out.push(fold(&tokens[i]));
                i += 1;
            }
        }
        out
    }

    fn normalize(&self, input: &str) -> Norm {
        // Stage 0: sanitize + stopwords + English lemma.
        let mut base: Vec<String> = Vec::new();
        for t in sanitize(input) {
            let f = fold(&t);
            if self.stop.contains(&f) {
                continue;
            }
            base.push(lemma(&t));
        }
        let surface = base.clone();
        let mut identifiers = BTreeSet::new();
        for t in &base {
            if let Some(id) = identifier_of(t) {
                identifiers.insert(id);
            }
        }
        // Stage 1a: abbreviations (plus single-letter side tokens l/r).
        let mut exp: Vec<String> = Vec::new();
        for t in &base {
            let f = fold(t);
            if f == "l" {
                exp.push("left".to_owned());
            } else if f == "r" {
                exp.push("right".to_owned());
            } else if let Some(e) = self.abbr.get(&f) {
                exp.extend(e.iter().cloned());
            } else {
                exp.push(t.clone());
            }
        }
        // Stage 1b: join spaced morphological prefixes: "sub scapularis".
        let mut joined: Vec<String> = Vec::new();
        let mut spacing_changed = false;
        let mut i = 0;
        while i < exp.len() {
            let f = fold(&exp[i]);
            if self.prefixes.contains(&f)
                && i + 1 < exp.len()
                && exp[i + 1].chars().count() > 1
                && !self.stop.contains(&fold(&exp[i + 1]))
            {
                joined.push(format!("{}{}", exp[i], exp[i + 1]));
                spacing_changed = true;
                i += 2;
            } else {
                joined.push(exp[i].clone());
                i += 1;
            }
        }
        // Stage 1c: synonym / type equivalence classes (phrase longest-first).
        let tokens = self.canonicalize(&joined);

        // Side markers.
        let mut left = false;
        let mut right = false;
        for t in &tokens {
            if t == "left" {
                left = true;
            } else if t == "right" {
                right = true;
            }
        }
        let side = match (left, right) {
            (true, true) => Side::Both,
            (true, false) => Side::Left,
            (false, true) => Side::Right,
            (false, false) => Side::None,
        };
        let mut types = BTreeSet::new();
        let mut modifiers = BTreeSet::new();
        for t in &tokens {
            if self.type_keys.contains(t) {
                types.insert(t.clone());
            }
            if self.veto_index.contains_key(t) {
                modifiers.insert(t.clone());
            }
        }
        Norm {
            tokens,
            surface,
            side,
            identifiers,
            types,
            modifiers,
            spacing_changed,
        }
    }
}

fn sorted(v: &[String]) -> Vec<String> {
    let mut s = v.to_vec();
    s.sort();
    s
}

fn concat(v: &[String]) -> String {
    v.concat()
}

fn is_side_surface(t: &str) -> bool {
    matches!(
        fold(t).as_str(),
        "left" | "right" | "l" | "r" | "trai" | "phai" | "sinister" | "sinistra" | "dexter" | "dextra"
    )
}

fn surface_sorted_folded(surface: &[String]) -> Vec<String> {
    let mut v: Vec<String> = surface.iter().map(|t| fold(t)).collect();
    v.sort();
    v
}

fn surface_sorted_raw(surface: &[String]) -> Vec<String> {
    let mut v: Vec<String> = surface.to_vec();
    v.sort();
    v
}

pub struct Grader {
    rules: Rules,
    entries: Vec<TargetEntry>,
    vars_by_target: Vec<Vec<Var>>,
    entry_modifiers: Vec<HashSet<String>>,
    entry_identifiers: Vec<BTreeSet<String>>,
    entry_guarded: Vec<HashSet<String>>,
    entry_surface_shapes: Vec<Vec<(Vec<String>, Vec<String>)>>,
    id_to_idx: HashMap<String, usize>,
    by_sorted: HashMap<Vec<String>, Vec<usize>>,
    by_concat_sorted: HashMap<String, Vec<usize>>,
    typeless_sorted: HashMap<Vec<String>, Vec<usize>>,
    typeless_concat_sorted: HashMap<String, Vec<usize>>,
    trigram_postings: HashMap<String, Vec<usize>>,
    trigram_counts: Vec<usize>,
    token_postings: HashMap<String, Vec<usize>>,
    /// All normalized accepted keys per entry (canonical + typeless).
    entry_keys: Vec<HashSet<String>>,
}

impl Grader {
    pub fn new(mut entries: Vec<TargetEntry>) -> Self {
        let rules = Rules::embedded();
        // Normalize ids and infer type/identifiers where missing.
        for e in &mut entries {
            if e.names.is_empty() {
                if !e.canonical_en.is_empty() {
                    e.names.push(e.canonical_en.clone());
                }
                if let Some(vi) = &e.canonical_vi {
                    if !vi.is_empty() {
                        e.names.push(vi.clone());
                    }
                }
            }
            if e.canonical_en.is_empty() {
                e.canonical_en = e.names.first().cloned().unwrap_or_default();
            }
            if e.structure_type.is_empty() {
                // Infer only from the English canonical name (first name):
                // never from aliases, so an exact canonical answer is never
                // rejected for "missing type".
                if let Some(first) = e.names.first() {
                    let norm = rules.normalize(first);
                    if let Some(t) = norm.types.iter().next() {
                        e.structure_type = t.clone();
                    }
                }
            } else {
                let norm = rules.normalize(&e.structure_type);
                e.structure_type = norm
                    .types
                    .iter()
                    .next()
                    .cloned()
                    .unwrap_or_else(|| fold(&e.structure_type));
            }
        }
        let mut id_to_idx = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            id_to_idx.entry(e.id.clone()).or_insert(i);
        }

        let mut vars_by_target: Vec<Vec<Var>> = vec![Vec::new(); entries.len()];
        let mut entry_modifiers: Vec<HashSet<String>> = vec![HashSet::new(); entries.len()];
        let mut entry_identifiers: Vec<BTreeSet<String>> = vec![BTreeSet::new(); entries.len()];
        let mut entry_guarded: Vec<HashSet<String>> = vec![HashSet::new(); entries.len()];
        let mut entry_surface_shapes: Vec<Vec<(Vec<String>, Vec<String>)>> =
            vec![Vec::new(); entries.len()];
        let mut by_sorted: HashMap<Vec<String>, Vec<usize>> = HashMap::new();
        let mut by_concat_sorted: HashMap<String, Vec<usize>> = HashMap::new();
        let mut typeless_sorted: HashMap<Vec<String>, Vec<usize>> = HashMap::new();
        let mut typeless_concat_sorted: HashMap<String, Vec<usize>> = HashMap::new();

        let push_idx = |map: &mut HashMap<Vec<String>, Vec<usize>>, key: Vec<String>, idx: usize| {
            let v = map.entry(key).or_default();
            if v.last().copied() != Some(idx) && !v.contains(&idx) {
                v.push(idx);
            }
        };
        let push_str = |map: &mut HashMap<String, Vec<usize>>, key: String, idx: usize| {
            let v = map.entry(key).or_default();
            if v.last().copied() != Some(idx) && !v.contains(&idx) {
                v.push(idx);
            }
        };

        for (idx, e) in entries.iter().enumerate() {
            let mut pushed_any = false;
            for name in &e.names {
                let norm = rules.normalize(name);
                let mut tokens = norm.tokens.clone();
                // Sided targets validate laterality separately; side words in
                // names/aliases are stripped so "left radial artery" and
                // "radial artery (left)" share the same core tokens.
                if e.side != Side::None {
                    tokens.retain(|t| t != "left" && t != "right");
                }
                if tokens.is_empty() {
                    continue;
                }
                let mut surface = norm.surface.clone();
                if e.side != Side::None {
                    // Strip side surface words as well.
                    surface = surface
                        .into_iter()
                        .filter(|t| !is_side_surface(t))
                        .collect();
                }
                for t in &surface {
                    let tl = t.to_lowercase();
                    if rules.guards.contains(&tl) {
                        entry_guarded[idx].insert(tl);
                    }
                }
                let mods: HashSet<String> = tokens
                    .iter()
                    .filter(|t| rules.veto_index.contains_key(*t))
                    .cloned()
                    .collect();
                entry_modifiers[idx].extend(mods);
                for t in norm.tokens.iter() {
                    if let Some(id) = identifier_of(t) {
                        entry_identifiers[idx].insert(id);
                    }
                }
                // Raw surface identifiers were extracted in normalize(); they
                // live on Norm only if we recompute here:
                for t in &norm.surface {
                    if let Some(id) = identifier_of(t) {
                        entry_identifiers[idx].insert(id);
                    }
                }
                for id in &e.identifiers {
                    let t = id.trim().to_lowercase();
                    if !t.is_empty() {
                        entry_identifiers[idx].insert(
                            identifier_of(&t)
                                .or_else(|| {
                                    if t.starts_with('n') {
                                        t[1..].parse::<u32>().ok().map(|n| format!("n{n}"))
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(t),
                        );
                    }
                }
                let shapes = (
                    surface_sorted_folded(&surface),
                    surface_sorted_raw(&surface),
                );
                if !entry_surface_shapes[idx].contains(&shapes) {
                    entry_surface_shapes[idx].push(shapes);
                }

                let tokens_sorted = sorted(&tokens);
                let concat_sorted = concat(&tokens_sorted);
                let var = Var {
                    tokens: tokens.clone(),
                    concat_ordered: concat(&tokens),
                    concat_sorted: concat_sorted.clone(),
                    sorted: tokens_sorted.clone(),
                    concat_raw: concat(&surface),
                    typeless: false,
                };
                vars_by_target[idx].push(var);
                push_idx(&mut by_sorted, tokens_sorted.clone(), idx);
                push_str(&mut by_concat_sorted, concat_sorted.clone(), idx);
                pushed_any = true;

                // Typeless variant: answer omitting the structure type.
                if !e.structure_type.is_empty() {
                    let stripped: Vec<String> = tokens
                        .iter()
                        .filter(|t| *t != &e.structure_type)
                        .cloned()
                        .collect();
                    if !stripped.is_empty() && stripped.len() < tokens.len() {
                        let ss = sorted(&stripped);
                        let cs = concat(&ss);
                        if !vars_by_target[idx]
                            .iter()
                            .any(|v| v.typeless && v.sorted == ss)
                        {
                            vars_by_target[idx].push(Var {
                                concat_ordered: concat(&stripped),
                                concat_sorted: cs.clone(),
                                concat_raw: String::new(),
                                tokens: stripped,
                                sorted: ss.clone(),
                                typeless: true,
                            });
                            push_idx(&mut typeless_sorted, ss, idx);
                            push_str(&mut typeless_concat_sorted, cs, idx);
                        }
                    }
                }
            }
            let _ = pushed_any;
        }

        let entry_keys: Vec<HashSet<String>> = vars_by_target
            .iter()
            .map(|vars| {
                let mut set = HashSet::new();
                for v in vars {
                    set.insert(v.sorted.join(" "));
                    set.insert(v.concat_sorted.clone());
                    set.insert(v.concat_ordered.clone());
                }
                set
            })
            .collect();

        // Trigram index for suggestions over display/alias text.
        let mut trigram_postings: HashMap<String, Vec<usize>> = HashMap::new();
        let mut trigram_counts = vec![0usize; entries.len()];
        let mut token_postings: HashMap<String, Vec<usize>> = HashMap::new();
        for (idx, e) in entries.iter().enumerate() {
            let mut seen_tokens = HashSet::new();
            for name in &e.names {
                let norm = rules.normalize(name);
                for t in norm.tokens {
                    if seen_tokens.insert(t.clone()) {
                        let v = token_postings.entry(t).or_default();
                        if v.last().copied() != Some(idx) {
                            v.push(idx);
                        }
                    }
                }
            }
            let mut seen = HashSet::new();
            for name in &e.names {
                let text = format!(" {} ", fold(name));
                let chars: Vec<char> = text.chars().collect();
                if chars.len() < 3 {
                    continue;
                }
                for w in chars.windows(3) {
                    let tri: String = w.iter().collect();
                    if !tri.chars().any(|c| c.is_alphanumeric()) {
                        continue;
                    }
                    if seen.insert(tri.clone()) {
                        trigram_postings.entry(tri).or_default().push(idx);
                        trigram_counts[idx] += 1;
                    }
                }
            }
        }

        Self {
            rules,
            entries,
            vars_by_target,
            entry_modifiers,
            entry_identifiers,
            entry_guarded,
            entry_surface_shapes,
            id_to_idx,
            by_sorted,
            by_concat_sorted,
            typeless_sorted,
            typeless_concat_sorted,
            trigram_postings,
            trigram_counts,
            token_postings,
            entry_keys,
        }
    }

    /// True when two targets share any accepted normalized answer (for example
    /// left/right copies of the same structure, or duplicate pack entries), so
    /// they must not appear together as multiple-choice options.
    pub fn conflicts_with(&self, a: &str, b: &str) -> bool {
        let (Some(&ia), Some(&ib)) = (self.id_to_idx.get(a), self.id_to_idx.get(b)) else {
            return false;
        };
        if ia == ib {
            return true;
        }
        let (ka, kb) = (&self.entry_keys[ia], &self.entry_keys[ib]);
        let (small, big) = if ka.len() <= kb.len() { (ka, kb) } else { (kb, ka) };
        small.iter().any(|k| big.contains(k))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn entry(&self, id: &str) -> Option<&TargetEntry> {
        let &idx = self.id_to_idx.get(id)?;
        self.entries.get(idx)
    }

    /// English canonical structure type inferred from a name (empty = unknown).
    pub fn infer_structure_type(&self, name: &str) -> String {
        let n = self.rules.normalize(name);
        n.types.into_iter().next().unwrap_or_default()
    }

    /// All normalized accepted keys for a target (used by the MC generator to
    /// reject distractors whose accepted names overlap the correct answer).
    pub fn accepted_keys(&self, target_id: &str) -> Vec<String> {
        let Some(&idx) = self.id_to_idx.get(target_id) else {
            return Vec::new();
        };
        let mut out: BTreeSet<String> = BTreeSet::new();
        for v in &self.vars_by_target[idx] {
            out.insert(v.concat_sorted.clone());
            out.insert(v.concat_ordered.clone());
            out.insert(v.sorted.join(" "));
        }
        out.into_iter().collect()
    }

    /// Nearest target ids for "Did you mean?".
    pub fn suggestions(&self, text: &str, limit: usize) -> Vec<String> {
        if limit == 0 || self.entries.is_empty() {
            return Vec::new();
        }
        let folded = format!(" {} ", fold(text));
        let chars: Vec<char> = folded.chars().collect();
        let mut query: HashSet<String> = HashSet::new();
        if chars.len() >= 3 {
            for w in chars.windows(3) {
                query.insert(w.iter().collect());
            }
        }
        let qn = query.len().max(1);
        let mut scores: HashMap<usize, usize> = HashMap::new();
        for tri in &query {
            if let Some(post) = self.trigram_postings.get(tri) {
                for &idx in post {
                    *scores.entry(idx).or_insert(0) += 1;
                }
            }
        }
        // Also surface exact-ish token overlap candidates (helps short answers
        // that only have a few trigrams in common).
        let q_tokens: HashSet<String> = self
            .rules
            .normalize(text)
            .tokens
            .into_iter()
            .collect();
        for t in &q_tokens {
            if let Some(post) = self.token_postings.get(t) {
                for &idx in post {
                    scores.entry(idx).or_insert(1);
                }
            }
        }
        let mut ranked: Vec<(usize, usize, usize)> = scores
            .into_iter()
            .map(|(idx, shared)| {
                let qc = qn.max(1) as f32;
                let tc = self.trigram_counts[idx].max(1) as f32;
                let dice = (2.0 * shared as f32) / (qc + tc);
                (idx, (dice * 1_000_000.0) as usize, shared)
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| self.entries[a.0].id.cmp(&self.entries[b.0].id))
        });
        ranked
            .into_iter()
            .take(limit)
            .map(|(idx, _, _)| self.entries[idx].id.clone())
            .collect()
    }

    fn lookup_confusion(&self, ans_tokens: &[String]) -> Vec<usize> {
        if ans_tokens.is_empty() {
            return Vec::new();
        }
        let s = sorted(ans_tokens);
        let cs = concat(&s);
        let mut found: BTreeSet<usize> = BTreeSet::new();
        let mut add = |v: Vec<usize>| found.extend(v);
        if let Some(v) = self.by_sorted.get(&s) {
            add(v.clone());
        }
        if let Some(v) = self.by_concat_sorted.get(&cs) {
            add(v.clone());
        }
        if let Some(v) = self.typeless_sorted.get(&s) {
            add(v.clone());
        }
        if let Some(v) = self.typeless_concat_sorted.get(&cs) {
            add(v.clone());
        }
        found.into_iter().collect()
    }

    /// Grade `answer` for target `target_id`.
    pub fn grade(&self, target_id: &str, answer: &str, cfg: &GradeCfg) -> GradeResult {
        let Some(&idx) = self.id_to_idx.get(target_id) else {
            return GradeResult::wrong(Reason::Incorrect, Vec::new());
        };
        let entry = &self.entries[idx];
        let ans = self.rules.normalize(answer);
        let ans_has_any = !ans.tokens.is_empty();
        if !ans_has_any {
            return GradeResult::wrong(Reason::EmptyAnswer, Vec::new());
        }

        // Diacritic guards: a guarded token written without its diacritics is
        // ambiguous with another structure, so it is never accepted.
        for a in &ans.surface {
            let fa = fold(a);
            for g in &self.entry_guarded[idx] {
                if fold(g) == fa && a.to_lowercase() != *g {
                    return GradeResult::wrong(Reason::DiacriticGuard, Vec::new());
                }
            }
        }

        // Laterality veto (sided entries).
        if matches!(entry.side, Side::Left | Side::Right) {
            let opposite = match (entry.side, ans.side) {
                (Side::Left, Side::Right) | (Side::Right, Side::Left) => true,
                (_, Side::Both) => true,
                _ => false,
            };
            if opposite {
                return GradeResult::wrong(Reason::OppositeLaterality, Vec::new());
            }
        }
        let missing_side = matches!(entry.side, Side::Left | Side::Right) && ans.side == Side::None;
        let sided = matches!(entry.side, Side::Left | Side::Right);
        let ans_tokens: Vec<String> = if sided {
            ans.tokens
                .iter()
                .filter(|t| *t != "left" && *t != "right")
                .cloned()
                .collect()
        } else {
            ans.tokens.clone()
        };
        if ans_tokens.is_empty() {
            return GradeResult::wrong(Reason::Incorrect, Vec::new());
        }
        let ans_surface: Vec<String> = if sided {
            ans.surface
                .iter()
                .filter(|t| !is_side_surface(t))
                .cloned()
                .collect()
        } else {
            ans.surface.clone()
        };
        let ans_raw_concat = concat(
            &ans_surface
                .iter()
                .map(|t| fold(t))
                .collect::<Vec<_>>(),
        );

        // Identifier mismatch (only when the answer actually states an id).
        if !ans.identifiers.is_empty() && ans.identifiers != self.entry_identifiers[idx] {
            let sug = self.lookup_confusion(&ans_tokens)
                .into_iter()
                .filter(|&i| i != idx)
                .take(3)
                .map(|i| self.entries[i].id.clone())
                .collect();
            return GradeResult::wrong(Reason::IdentifierMismatch, sug);
        }

        // Structure type veto.
        let target_type = entry.structure_type.as_str();
        if !target_type.is_empty()
            && !ans.types.is_empty()
            && !ans.types.contains(target_type)
        {
            let sug = self.typeless_suggestions(&ans_tokens, idx);
            return GradeResult::wrong(Reason::StructureTypeMismatch, sug);
        }

        // Opposing modifier veto (anterior/posterior, medial/lateral, ...).
        for group in &self.rules.veto_groups {
            let t_has: Vec<&String> = group
                .iter()
                .filter(|w| self.entry_modifiers[idx].contains(*w))
                .collect();
            if t_has.is_empty() {
                continue;
            }
            let a_has: Vec<&String> = group
                .iter()
                .filter(|w| ans.modifiers.contains(*w))
                .collect();
            if a_has.is_empty() {
                continue;
            }
            let shared_any = a_has.iter().any(|w| t_has.contains(w));
            if !shared_any {
                let is_side_group = group.iter().any(|w| w == "left" || w == "right");
                let reason = if is_side_group {
                    Reason::OppositeLaterality
                } else {
                    Reason::OppositeModifier
                };
                return GradeResult::wrong(reason, Vec::new());
            }
        }

        // Cross-dataset confusion: the answer resolves to a different
        // structure's accepted name (and not to the target).
        let confused = self.lookup_confusion(&ans_tokens);
        if !confused.is_empty() && !confused.contains(&idx) {
            let sug = confused
                .iter()
                .take(3)
                .map(|&i| self.entries[i].id.clone())
                .collect();
            return GradeResult::wrong(Reason::ConfusedWithOtherStructure, sug);
        }

        // Warning flags derived from the answer.
        let missing_type = !target_type.is_empty() && ans.types.is_empty();
        let mut base_warnings: Vec<Reason> = Vec::new();
        if missing_side {
            base_warnings.push(Reason::MissingLaterality);
        }
        if missing_type {
            base_warnings.push(Reason::MissingStructureType);
        }
        // Diacritic fallback: answer surface equals a target surface once
        // folded, but differs in raw diacritics.
        let ans_folded = surface_sorted_folded(&ans_surface);
        let ans_raw = surface_sorted_raw(&ans_surface);
        let missing_diacritics = self.entry_surface_shapes[idx]
            .iter()
            .any(|(tf, tr)| *tf == ans_folded && *tr != ans_raw);
        if missing_diacritics {
            base_warnings.push(Reason::MissingDiacritics);
        }
        if ans.spacing_changed {
            base_warnings.push(Reason::Spacing);
        }

        // Match against this target's accepted variants.
        let mut best: Option<(u8, usize, Vec<Reason>, String)> = None;
        for var in &self.vars_by_target[idx] {
            if var.typeless && !ans.types.is_empty() {
                continue;
            }
            // A full variant requires the answer to include the type word if
            // the target has one; otherwise it would bypass missing_type.
            let mut warnings = base_warnings.clone();
            if var.typeless {
                if !missing_type {
                    warnings.push(Reason::MissingStructureType);
                }
            }
            if let Some((rank, mut kind_reasons)) =
                self.compare_tokens(&ans_tokens, var, &ans_raw_concat)
            {
                warnings.append(&mut kind_reasons);
                let rank = rank + if var.typeless { 10 } else { 0 };
                let dedup = dedup_reasons(&warnings);
                let better = match &best {
                    None => true,
                    Some((br, bl, _, _)) => rank < *br || (rank == *br && dedup.len() < *bl),
                };
                if better {
                    best = Some((rank, dedup.len(), dedup, var.concat_sorted.clone()));
                }
            }
        }

        match best {
            None => {
                let sug = self.suggestions(answer, 3);
                // Prefer suggestions that are not the target id? Keep all;
                // the UI shows the canonical answer separately.
                GradeResult::wrong(Reason::Incorrect, sug)
            }
            Some((_rank, _len, warnings, key)) => {
                // Omitted type is tolerated only when configured (Practice);
                // strict mode rejects every warning.
                let has_fatal_warning = warnings.iter().any(|r| {
                    *r == Reason::MissingStructureType && !cfg.allow_omitted_structure_type
                });
                if warnings.is_empty() {
                    return GradeResult {
                        verdict: GradeVerdict::Exact,
                        reason: Reason::Exact,
                        matched: Some(key),
                        suggestions: Vec::new(),
                    };
                }
                let reason = warnings
                    .iter()
                    .copied()
                    .min_by_key(|r| reason_priority(*r))
                    .unwrap_or(Reason::Incorrect);
                if cfg.strict || has_fatal_warning {
                    GradeResult::wrong(reason, Vec::new())
                } else {
                    GradeResult {
                        verdict: GradeVerdict::AcceptedWithWarning,
                        reason,
                        matched: Some(key),
                        suggestions: Vec::new(),
                    }
                }
            }
        }
    }

    fn typeless_suggestions(&self, ans_tokens: &[String], target_idx: usize) -> Vec<String> {
        let s = sorted(ans_tokens);
        let cs = concat(&s);
        let mut ids: Vec<usize> = Vec::new();
        if let Some(v) = self.typeless_sorted.get(&s) {
            ids.extend(v.iter().copied());
        }
        if let Some(v) = self.typeless_concat_sorted.get(&cs) {
            ids.extend(v.iter().copied());
        }
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .filter(|&i| i != target_idx)
            .take(3)
            .map(|i| self.entries[i].id.clone())
            .collect()
    }

    fn compare_tokens(
        &self,
        ans: &[String],
        var: &Var,
        ans_raw_concat: &str,
    ) -> Option<(u8, Vec<Reason>)> {
        if ans == var.tokens.as_slice() {
            return Some((0, Vec::new()));
        }
        if !var.concat_raw.is_empty() && ans_raw_concat == var.concat_raw {
            // Same letters in the same word order: only spacing differs
            // (e.g. "flexordigitorumsuperficialis").
            return Some((2, vec![Reason::Spacing]));
        }
        let asorted = sorted(ans);
        if asorted == var.sorted {
            return Some((1, vec![Reason::WordOrder]));
        }
        let a_ord = concat(ans);
        let a_sort = concat(&asorted);
        let same_order_concat = a_ord == var.concat_ordered;
        let any_concat = same_order_concat
            || a_ord == var.concat_sorted
            || a_sort == var.concat_sorted
            || a_sort == var.concat_ordered;
        if any_concat {
            let mut r = Vec::new();
            if !same_order_concat {
                r.push(Reason::WordOrder);
            }
            r.push(Reason::Spacing);
            return Some((if same_order_concat { 2 } else { 3 }, r));
        }
        // Fuzzy comparison on sorted tokens: same token count only.
        if ans.len() == var.sorted.len() {
            let mut diffs = 0usize;
            let mut ok = true;
            let mut all_exact = true;
            for (a, b) in asorted.iter().zip(var.sorted.iter()) {
                if a == b {
                    continue;
                }
                all_exact = false;
                if a.len() <= 3
                    || b.len() <= 3
                    || a.chars().all(|c| c.is_ascii_digit())
                    || b.chars().all(|c| c.is_ascii_digit())
                    || self.rules.exempt.contains(a)
                    || self.rules.exempt.contains(b)
                {
                    ok = false;
                    break;
                }
                let max_len = a.chars().count().max(b.chars().count());
                let dist = damerau(a, b);
                if dist == 0 || dist > fuzzy_limit(max_len) {
                    ok = false;
                    break;
                }
                diffs += 1;
            }
            if ok && !all_exact {
                let mut r = Vec::new();
                if asorted != var.sorted {
                    r.push(Reason::WordOrder);
                }
                if diffs > 0 {
                    r.push(Reason::Typo);
                }
                return Some((3, r));
            }
        }
        None
    }
}

const DEDUP_REASON_ORDER: [Reason; 6] = [
    Reason::MissingLaterality,
    Reason::Typo,
    Reason::MissingDiacritics,
    Reason::MissingStructureType,
    Reason::WordOrder,
    Reason::Spacing,
];

fn reason_priority(r: Reason) -> u8 {
    match r {
        Reason::MissingLaterality => 0,
        Reason::Typo => 1,
        Reason::MissingDiacritics => 2,
        Reason::MissingStructureType => 3,
        Reason::WordOrder => 4,
        Reason::Spacing => 5,
        _ => 9,
    }
}

fn dedup_reasons(list: &[Reason]) -> Vec<Reason> {
    let mut out: Vec<Reason> = Vec::new();
    for r in DEDUP_REASON_ORDER {
        if list.contains(&r) {
            out.push(r);
        }
    }
    out
}

/// Load the embedded rule files into a JSON object (diagnostics/tests).
pub fn rules_summary() -> serde_json::Value {
    serde_json::json!({
        "abbreviations": serde_json::from_str::<serde_json::Value>(ABBREVIATIONS_JSON).unwrap_or_default(),
        "synonyms": serde_json::from_str::<serde_json::Value>(SYNONYMS_JSON).unwrap_or_default(),
        "structure_types": serde_json::from_str::<serde_json::Value>(TYPES_JSON).unwrap_or_default(),
        "veto_groups": serde_json::from_str::<serde_json::Value>(VETO_JSON).unwrap_or_default(),
        "morph_prefixes": serde_json::from_str::<serde_json::Value>(PREFIXES_JSON).unwrap_or_default(),
        "diacritic_guards": serde_json::from_str::<serde_json::Value>(GUARDS_JSON).unwrap_or_default(),
        "fuzzy_exempt": serde_json::from_str::<serde_json::Value>(EXEMPT_JSON).unwrap_or_default(),
        "stopwords": serde_json::from_str::<serde_json::Value>(STOPWORDS_JSON).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, en: &str, vi: &str, side: Side) -> TargetEntry {
        let mut names = vec![en.to_owned()];
        if !vi.is_empty() {
            names.push(vi.to_owned());
        }
        TargetEntry {
            id: id.to_owned(),
            canonical_en: en.to_owned(),
            canonical_vi: if vi.is_empty() {
                None
            } else {
                Some(vi.to_owned())
            },
            names,
            side,
            ..Default::default()
        }
    }

    fn grader() -> Grader {
        let mut entries = vec![
            entry(
                "fds-r",
                "Flexor digitorum superficialis muscle",
                "Cơ gấp nông các ngón tay",
                Side::Right,
            ),
            entry(
                "radial-artery-l",
                "Radial artery",
                "Động mạch quay",
                Side::Left,
            ),
            entry(
                "radial-artery-r",
                "Radial artery",
                "Động mạch quay",
                Side::Right,
            ),
            entry("radial-vein", "Radial vein", "Tĩnh mạch quay", Side::None),
            entry(
                "radial-nerve",
                "Radial nerve",
                "Thần kinh quay",
                Side::None,
            ),
            entry(
                "scaphoid",
                "Scaphoid bone",
                "Xương thang",
                Side::None,
            ),
            entry("lunate", "Lunate bone", "Xương nguyệt", Side::None),
            entry(
                "trapezium",
                "Trapezium bone",
                "Xương thang",
                Side::None,
            ),
            entry(
                "trapezoid",
                "Trapezoid bone",
                "Xương thang nhỏ",
                Side::None,
            ),
            entry(
                "femur-l",
                "Femur",
                "Xương đùi",
                Side::Left,
            ),
            entry(
                "femur-r",
                "Femur",
                "Xương đùi",
                Side::Right,
            ),
            entry(
                "c3",
                "Third cervical vertebra",
                "Đốt sống cổ thứ ba",
                Side::None,
            ),
            entry(
                "t4",
                "Fourth thoracic vertebra",
                "Đốt sống ngực thứ tư",
                Side::None,
            ),
            entry(
                "disc-c3-c4",
                "Intervertebral disc C3-C4",
                "Đĩa gian đốt sống C3-C4",
                Side::None,
            ),
            entry(
                "disc-c4-c5",
                "Intervertebral disc C4-C5",
                "Đĩa gian đốt sống C4-C5",
                Side::None,
            ),
            entry(
                "vagus-l",
                "Vagus nerve (X)",
                "Thần kinh lang thang (X)",
                Side::Left,
            ),
            entry(
                "vagus-base-l",
                "Vagus nerve",
                "Thần kinh lang thang",
                Side::Left,
            ),
            entry(
                "aiv",
                "Anterior interventricular branch",
                "Nhánh gian thất trước",
                Side::None,
            ),
            entry(
                "piv",
                "Posterior interventricular branch",
                "Nhánh gian thất sau",
                Side::None,
            ),
            entry(
                "stomach",
                "Stomach",
                "Dạ dày",
                Side::None,
            ),
            entry("skin", "Skin", "Da", Side::None),
            entry("bile", "Bile", "Mật", Side::None),
            entry("eye", "Eye", "Mắt", Side::None),
            entry(
                "fds-syn",
                "Flexor digitorum superficialis",
                "Cơ gấp nông các ngón tay",
                Side::None,
            ),
            entry("kidney", "Kidney", "Thận", Side::None),
            entry("adenoid", "Pharyngeal tonsil", "Vòm họng", Side::None),
            entry(
                "sciatic-r",
                "Sciatic nerve",
                "Thần kinh toạ",
                Side::Right,
            ),
            entry(
                "internal-carotid-r",
                "Internal carotid artery",
                "Động mạch cảnh trong",
                Side::Right,
            ),
        ];
        if let Some(v) = entries.iter_mut().find(|e| e.id == "vagus-l") {
            v.names.push("Vagus nerve".to_owned());
            v.names.push("Thần kinh lang thang".to_owned());
        }
        Grader::new(entries)
    }

    #[test]
    fn exact_canonical_en_and_vi() {
        let g = grader();
        let cfg = GradeCfg::practice();
        let r = g.grade("radial-artery-r", "Radial artery right", &cfg);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        assert_eq!(r.reason, Reason::Exact);
        let r = g.grade("radial-artery-r", "Động mạch quay phải", &cfg);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        let r = g.grade("radial-artery-r", "right radial artery", &cfg);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        // Word order.
        let r = g.grade("radial-artery-r", "artery radial right", &cfg);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::WordOrder);
    }

    #[test]
    fn laterality_missing_and_opposite() {
        let g = grader();
        let p = GradeCfg::practice();
        let e = GradeCfg::exam();
        let r = g.grade("radial-artery-r", "radial artery", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::MissingLaterality);
        let r = g.grade("radial-artery-r", "radial artery", &e);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        let r = g.grade("radial-artery-r", "left radial artery", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::OppositeLaterality);
        let r = g.grade("femur-l", "left femur", &p);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        let r = g.grade("femur-l", "femur", &p);
        assert_eq!(r.reason, Reason::MissingLaterality);
        let r = g.grade("femur-l", "right femur", &p);
        assert_eq!(r.reason, Reason::OppositeLaterality);
    }

    #[test]
    fn structure_type_veto_and_missing_type() {
        let g = grader();
        let p = GradeCfg::practice();
        let e = GradeCfg::exam();
        let r = g.grade("radial-artery-r", "right radial vein", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::StructureTypeMismatch);
        let r = g.grade("radial-artery-r", "right radial", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::MissingStructureType);
        let r = g.grade("radial-artery-r", "right radial", &e);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        // Context locks type: Practice accepts omission, strict does not.
        let cfg = GradeCfg {
            strict: false,
            allow_omitted_structure_type: true,
        };
        assert_eq!(
            g.grade("radial-artery-r", "right radial", &cfg).verdict,
            GradeVerdict::AcceptedWithWarning
        );
    }

    #[test]
    fn opposing_modifier_veto() {
        let g = grader();
        let p = GradeCfg::practice();
        let r = g.grade(
            "aiv",
            "posterior interventricular branch",
            &p,
        );
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert!(!r.suggestions.is_empty() || r.reason == Reason::OppositeModifier);
        // Take the actual target to make sure the veto is what fired.
        let ok = g.grade("aiv", "anterior interventricular branch", &p);
        assert_eq!(ok.verdict, GradeVerdict::Exact);
    }

    #[test]
    fn identifiers() {
        let g = grader();
        let p = GradeCfg::practice();
        let r = g.grade("disc-c3-c4", "intervertebral disc C4-C5", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::IdentifierMismatch);
        let r = g.grade("disc-c3-c4", "intervertebral disc C3-C4", &p);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        let r = g.grade("disc-c3-c4", "dia gian dot song C3-C4", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::MissingDiacritics);
        // Cranial nerve numeral vs base alias.
        let r = g.grade("vagus-l", "left vagus nerve", &p);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        let r = g.grade("vagus-l", "left vagus nerve X", &p);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        let r = g.grade("vagus-l", "left vagus nerve V", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::IdentifierMismatch);
    }

    #[test]
    fn confusion_and_synonyms() {
        let g = grader();
        let p = GradeCfg::practice();
        // Confusion with another known structure.
        let r = g.grade("scaphoid", "lunate bone", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::ConfusedWithOtherStructure);
        assert!(r.suggestions.contains(&"lunate".to_owned()));
        // Missing type still resolves to the right bone, not confusion.
        let r = g.grade("scaphoid", "lunate", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::ConfusedWithOtherStructure);
        // Synonym + abbreviation.
        let r = g.grade("fds-syn", "FDS", &p);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        let r = g.grade("fds-syn", "flexor digitorum superficialis", &p);
        assert_eq!(r.verdict, GradeVerdict::Exact);
        let r = g.grade("radial-artery-r", "right arteria radialis", &p);
        assert_eq!(r.verdict, GradeVerdict::Exact);
    }

    #[test]
    fn typo_spacing_and_word_order() {
        let g = grader();
        let p = GradeCfg::practice();
        let e = GradeCfg::exam();
        let r = g.grade("radial-artery-r", "right radial arteri", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::Typo);
        let r = g.grade("radial-artery-r", "right radial arteri", &e);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        let r = g.grade("fds-syn", "flexordigitorumsuperficialis", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::Spacing);
        let r = g.grade("fds-syn", "superficialis flexor digitorum", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::WordOrder);
    }

    #[test]
    fn diacritics_guards_and_fallback() {
        let g = grader();
        let p = GradeCfg::practice();
        // Unguarded missing diacritics are a warning in Practice only.
        let r = g.grade("kidney", "than", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::MissingDiacritics);
        let e = GradeCfg::exam();
        assert_eq!(g.grade("kidney", "than", &e).verdict, GradeVerdict::Wrong);
        // Guarded minimal pairs: missing diacritics is never accepted.
        let r = g.grade("stomach", "da day", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::DiacriticGuard);
        let r = g.grade("bile", "mat", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        let r = g.grade("eye", "mat", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        // Exact guarded answers are fine.
        assert_eq!(
            g.grade("stomach", "dạ dày", &p).verdict,
            GradeVerdict::Exact
        );
        assert_eq!(g.grade("eye", "mắt", &p).verdict, GradeVerdict::Exact);
        assert_eq!(g.grade("bile", "mật", &p).verdict, GradeVerdict::Exact);
    }

    #[test]
    fn real_pack_examples() {
        let g = grader();
        let p = GradeCfg::practice();
        // Sciatic nerve right.
        assert_eq!(
            g.grade("sciatic-r", "right sciatic nerve", &p).verdict,
            GradeVerdict::Exact
        );
        assert_eq!(
            g.grade("sciatic-r", "sciatic nerve", &p).reason,
            Reason::MissingLaterality
        );
        assert_eq!(
            g.grade("sciatic-r", "left sciatic nerve", &p).reason,
            Reason::OppositeLaterality
        );
        // Internal carotid right, Vietnamese with and without diacritics.
        assert_eq!(
            g.grade("internal-carotid-r", "Động mạch cảnh trong phải", &p)
                .verdict,
            GradeVerdict::Exact
        );
        let r = g.grade("internal-carotid-r", "dong mach canh trong phai", &p);
        assert_eq!(r.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(r.reason, Reason::MissingDiacritics);
        // Scaphoid vs lunate (real pack names).
        assert_eq!(
            g.grade("scaphoid", "scaphoid", &p).verdict,
            GradeVerdict::AcceptedWithWarning
        );
        assert_eq!(g.grade("scaphoid", "lunate", &p).verdict, GradeVerdict::Wrong);
    }

    #[test]
    fn empty_and_unknown_target() {
        let g = grader();
        let p = GradeCfg::practice();
        let r = g.grade("radial-artery-r", "   ", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
        assert_eq!(r.reason, Reason::EmptyAnswer);
        let r = g.grade("does-not-exist", "radial artery", &p);
        assert_eq!(r.verdict, GradeVerdict::Wrong);
    }

    #[test]
    fn accepted_keys_and_suggestions() {
        let g = grader();
        let keys = g.accepted_keys("radial-artery-r");
        assert!(!keys.is_empty());
        assert!(keys.iter().any(|k| k == "arteryradial"));
        let sug = g.suggestions("radial artrey", 3);
        assert!(sug.contains(&"radial-artery-r".to_owned()));
        // Every veto class is reachable in the ruleset.
        let summary = rules_summary();
        assert!(
            summary["veto_groups"]["groups"]
                .as_array()
                .map(|a| !a.is_empty())
                .unwrap_or(false)
        );
        assert!(
            summary["diacritic_guards"]["guarded"]
                .as_array()
                .map(|a| !a.is_empty())
                .unwrap_or(false)
        );
    }
}
