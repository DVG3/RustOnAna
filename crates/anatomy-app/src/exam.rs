//! Exam logic: question pools, sessions, timers, scoring.

use crate::store::{ExamConfig, ExamKind, Landmark, LandmarkKind, PoolMode, TimerMode};
use anatomy_core::{Anatomy, Lang};
use anatomy_grader::{GradeCfg, GradeResult, GradeVerdict, Grader, Reason};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub enum Question {
    /// A structure question. `options` holds the five choice ids for a
    /// multiple-choice question (one of them is `target`) and is empty for
    /// Locate and Writing questions.
    Structure { target: u32, options: Vec<u32> },
    /// Click the surface within `penalty_ratio * body_height` of `anchor`.
    Landmark {
        name: String,
        anchor: [f32; 3],
    },
}

impl Question {
    pub fn is_landmark(&self) -> bool {
        matches!(self, Question::Landmark { .. })
    }
    pub fn structure_target(&self) -> Option<u32> {
        match self {
            Question::Structure { target, .. } => Some(*target),
            Question::Landmark { .. } => None,
        }
    }
}

/// User input for the current question, interpreted according to the question
/// and the configured exam kind.
#[derive(Debug, Clone, Copy)]
pub enum AnswerInput<'a> {
    /// Locate: structure picked in the viewport.
    Picked(Option<u32>),
    /// Landmark: surface point placed in the viewport.
    Point(Option<[f32; 3]>),
    /// Multiple choice: selected option id.
    Choice(Option<u32>),
    /// Writing: typed name (English or Vietnamese).
    Text(&'a str),
}

#[derive(Debug, Clone)]
pub struct QResult {
    pub question: Question,
    /// Structure chosen by the user (Locate / Multiple choice).
    pub chosen: Option<u32>,
    /// Surface point placed by the user (landmark questions).
    pub point: Option<[f32; 3]>,
    pub correct: bool,
    pub timed_out: bool,
    /// `distance / body_height` for landmark questions.
    pub ratio: Option<f32>,
    /// Writing: the text the user typed.
    pub typed: Option<String>,
    /// Writing: deterministic grader output.
    pub grade: Option<GradeResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Answering,
    Feedback,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tick {
    None,
    QuestionTimeout,
    ExamTimeout,
}

pub struct ExamSession {
    pub config: ExamConfig,
    pub questions: Vec<Question>,
    pub index: usize,
    pub results: Vec<QResult>,
    pub phase: Phase,
    pub total_remaining: Option<f32>,
    pub q_remaining: f32,
    /// Current dot placed by the user for landmark questions.
    pub chosen_point: Option<[f32; 3]>,
    pub elapsed: f32,
    pub started_total_seconds: Option<f32>,
}

pub struct Pool {
    pub structures: Vec<u32>,
    pub landmark_ids: Vec<u32>,
}

impl Pool {
    pub fn total(&self) -> usize {
        self.structures.len() + self.landmark_ids.len()
    }
}

/// Resolve a landmark's anchor structure id from its stable slug.
pub fn resolve_landmarks(landmarks: &[Landmark], anatomy: &Anatomy) -> HashMap<u32, u32> {
    let by_slug: HashMap<&str, u32> = anatomy
        .structures
        .iter()
        .map(|s| (s.slug.as_str(), s.id))
        .collect();
    landmarks
        .iter()
        .filter_map(|l| by_slug.get(l.structure_slug.as_str()).map(|&id| (l.id, id)))
        .collect()
}

/// Region node ids used by structures of the selected systems, sorted.
pub fn system_regions(anatomy: &Anatomy, systems: &[u16]) -> Vec<u32> {
    let set: HashSet<u16> = systems.iter().copied().collect();
    let mut used: HashSet<u32> = HashSet::new();
    for s in &anatomy.structures {
        if s.systems.iter().any(|x| set.contains(x)) {
            for &r in &s.regions {
                used.insert(r);
            }
        }
    }
    let mut out: Vec<u32> = used.into_iter().collect();
    out.sort_by_key(|&r| anatomy.node_name(r, anatomy_core::Lang::En).to_lowercase());
    out
}

/// Regions used by every one of the selected systems (intersection), sorted.
pub fn shared_regions(anatomy: &Anatomy, systems: &[u16]) -> Vec<u32> {
    let mut sets: Vec<HashSet<u32>> = Vec::new();
    for &sys in systems {
        let mut set = HashSet::new();
        for s in &anatomy.structures {
            if s.systems.contains(&sys) {
                for &r in &s.regions {
                    set.insert(r);
                }
            }
        }
        sets.push(set);
    }
    if sets.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<u32> = sets[0]
        .iter()
        .copied()
        .filter(|r| sets[1..].iter().all(|set| set.contains(r)))
        .collect();
    out.sort_by_key(|&r| anatomy.node_name(r, anatomy_core::Lang::En).to_lowercase());
    out
}

/// Bring an exam config into canonical shape for the System pool mode:
/// validates system indices and expands an empty region selection into the
/// explicit "all regions" selection so that unchecking works predictably.
pub fn normalize_config(anatomy: &Anatomy, cfg: &mut ExamConfig) {
    let n_sys = anatomy.systems.len() as u16;
    let mut systems: Vec<u16> = cfg.systems.iter().copied().filter(|s| *s < n_sys).collect();
    systems.sort_unstable();
    systems.dedup();
    cfg.systems = systems;
    cfg.regions_by_system.retain(|(s, _)| cfg.systems.contains(s));
    cfg.regions_shared.sort_unstable();
    cfg.regions_shared.dedup();
    if cfg.mode != PoolMode::System {
        return;
    }
    match cfg.systems.len() {
        0 => {
            cfg.regions_shared.clear();
            cfg.regions_by_system.clear();
        }
        1 => {
            let s = cfg.systems[0];
            cfg.regions_shared.clear();
            cfg.regions_by_system.retain(|(k, _)| *k == s);
            if !cfg.regions_by_system.iter().any(|(k, _)| *k == s) {
                let all = system_regions(anatomy, &[s]);
                cfg.regions_by_system.push((s, all));
            }
            for (_, rs) in cfg.regions_by_system.iter_mut() {
                rs.sort_unstable();
                rs.dedup();
            }
        }
        _ => {
            let shared = shared_regions(anatomy, &cfg.systems);
            let shared_set: HashSet<u32> = shared.iter().copied().collect();
            if cfg.regions_shared.is_empty() && cfg.regions_by_system.is_empty() {
                // Fresh multi-system config: every region checked.
                cfg.regions_shared = shared.clone();
                for &s in &cfg.systems {
                    let own: Vec<u32> = system_regions(anatomy, &[s])
                        .into_iter()
                        .filter(|r| !shared_set.contains(r))
                        .collect();
                    cfg.regions_by_system.push((s, own));
                }
            } else {
                cfg.regions_shared.retain(|r| shared_set.contains(r));
                for &s in &cfg.systems {
                    let own_cands: HashSet<u32> = system_regions(anatomy, &[s])
                        .into_iter()
                        .filter(|r| !shared_set.contains(r))
                        .collect();
                    if let Some((_, rs)) = cfg.regions_by_system.iter_mut().find(|(k, _)| *k == s) {
                        rs.retain(|r| own_cands.contains(r));
                        rs.sort_unstable();
                        rs.dedup();
                    } else {
                        let mut own: Vec<u32> = own_cands.into_iter().collect();
                        own.sort_unstable();
                        cfg.regions_by_system.push((s, own));
                    }
                }
            }
        }
    }
}

/// Change the selected systems while carrying the user's region choices over
/// to the new shared / per-system layout.
///
/// * A region that was already a candidate is checked again iff it was
///   checked before (shared check or the system's own check).
/// * Regions introduced by a newly added system default to checked.
/// * Keeping a single system resets its region list to "all regions".
pub fn reconfigure_systems(anatomy: &Anatomy, cfg: &mut ExamConfig, new_systems: Vec<u16>) {
    let n_sys = anatomy.systems.len() as u16;
    let mut ns: Vec<u16> = new_systems.into_iter().filter(|s| *s < n_sys).collect();
    ns.sort_unstable();
    ns.dedup();
    let old_systems = cfg.systems.clone();
    if ns == old_systems {
        normalize_config(anatomy, cfg);
        return;
    }

    // Snapshot what used to be checked.
    let old_shared: HashSet<u32> = cfg.regions_shared.iter().copied().collect();
    let old_own: HashMap<u16, HashSet<u32>> = cfg
        .regions_by_system
        .iter()
        .map(|(s, rs)| (*s, rs.iter().copied().collect()))
        .collect();
    let mut old_candidates: HashSet<u32> = old_shared.clone();
    for &s in &old_systems {
        if let Some(set) = old_own.get(&s) {
            old_candidates.extend(set.iter().copied());
        }
        old_candidates.extend(system_regions(anatomy, &[s]));
    }
    let kept: HashSet<u16> = ns.iter().copied().collect();
    let was_enabled = |r: u32| -> bool {
        if !old_candidates.contains(&r) {
            return true; // newly available region → default checked
        }
        old_shared.contains(&r)
            || old_own
                .iter()
                .any(|(s, set)| kept.contains(s) && set.contains(&r))
    };

    cfg.systems = ns;
    cfg.regions_shared.clear();
    cfg.regions_by_system.clear();
    match cfg.systems.len() {
        0 => {}
        1 => {
            let s = cfg.systems[0];
            cfg.regions_by_system.push((s, system_regions(anatomy, &[s])));
        }
        _ => {
            let shared = shared_regions(anatomy, &cfg.systems);
            let shared_set: HashSet<u32> = shared.iter().copied().collect();
            cfg.regions_shared = shared
                .iter()
                .copied()
                .filter(|&r| was_enabled(r))
                .collect();
            for &s in &cfg.systems {
                let own: Vec<u32> = system_regions(anatomy, &[s])
                    .into_iter()
                    .filter(|r| !shared_set.contains(r) && was_enabled(*r))
                    .collect();
                cfg.regions_by_system.push((s, own));
            }
        }
    }
}

pub fn collect_pool(anatomy: &Anatomy, config: &ExamConfig, landmarks: &[Landmark]) -> Pool {
    let mut structures: Vec<u32> = Vec::new();
    match config.mode {
        PoolMode::System => {
            let sys_set: HashSet<u16> = config.systems.iter().copied().collect();
            let shared: HashSet<u32> = config.regions_shared.iter().copied().collect();
            let mut by_sys: HashMap<u16, HashSet<u32>> = HashMap::new();
            for (s, rs) in &config.regions_by_system {
                if sys_set.contains(s) {
                    by_sys.entry(*s).or_default().extend(rs.iter().copied());
                }
            }
            let has_entries = !config.regions_shared.is_empty()
                || config
                    .regions_by_system
                    .iter()
                    .any(|(s, _)| sys_set.contains(s));
            let any_region_filter = has_entries;
            let mut sys_has_regions: HashMap<u16, bool> = HashMap::new();
            let mut sys_all_checked: HashMap<u16, bool> = HashMap::new();
            for &sy in &config.systems {
                let avail = system_regions(anatomy, &[sy]);
                let has_reg = !avail.is_empty();
                sys_has_regions.insert(sy, has_reg);
                if has_reg {
                    let all_on = avail.iter().all(|r| {
                        shared.contains(r)
                            || by_sys.get(&sy).map_or(false, |set| set.contains(r))
                    });
                    sys_all_checked.insert(sy, all_on);
                } else {
                    sys_all_checked.insert(sy, true);
                }
            }
            for s in &anatomy.structures {
                if !config.include_variants && s.variant {
                    continue;
                }
                let matching: Vec<u16> = s
                    .systems
                    .iter()
                    .copied()
                    .filter(|x| sys_set.contains(x))
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                let passes_region = if !any_region_filter {
                    true
                } else if s.regions.is_empty() {
                    // Untagged structures pass when their system has no regions at all
                    // or when the user kept all of that system's available regions checked.
                    matching.iter().any(|sy| {
                        !sys_has_regions.get(sy).copied().unwrap_or(false)
                            || sys_all_checked.get(sy).copied().unwrap_or(false)
                    })
                } else {
                    let in_shared = s.regions.iter().any(|r| shared.contains(r));
                    in_shared
                        || matching.iter().any(|sy| {
                            by_sys
                                .get(sy)
                                .map_or(false, |set| s.regions.iter().any(|r| set.contains(r)))
                        })
                };
                if !passes_region {
                    continue;
                }
                structures.push(s.id);
            }
        }
        PoolMode::Specification => {
            let checked: HashSet<&str> = config.spec_checked.iter().map(String::as_str).collect();
            for s in &anatomy.structures {
                if !config.include_variants && s.variant {
                    continue;
                }
                if checked.contains(s.slug.as_str()) {
                    structures.push(s.id);
                }
            }
        }
    }
    let mut landmark_ids: Vec<u32> = Vec::new();
    // Writing and Multiple choice only ask about structures; exam spots are
    // dropped even if an older preset still has `include_landmarks` set.
    if config.kind == ExamKind::Locate && config.include_landmarks {
        let lookup = resolve_landmarks(landmarks, anatomy);
        let in_pool: HashSet<u32> = structures.iter().copied().collect();
        for l in landmarks {
            if l.kind != LandmarkKind::Structure {
                continue;
            }
            if let Some(&sid) = lookup.get(&l.id) {
                if in_pool.contains(&sid) {
                    landmark_ids.push(l.id);
                }
            }
        }
    }
    Pool {
        structures,
        landmark_ids,
    }
}

/// Small xorshift PRNG for shuffling questions / choices.
struct Rng {
    state: u64,
}

impl Rng {
    fn new() -> Self {
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15)
            | 1;
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        Self { state: seed }
    }
    fn next(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = (self.next() as usize) % (i + 1);
            items.swap(i, j);
        }
    }
}

/// Pick four plausible distractors for a multiple-choice question.
///
/// Preference order: same inferred structure type, then same system, then any
/// other structure. Candidates whose accepted names overlap the target (for
/// example the opposite-side copy or a duplicate pack entry) are excluded so
/// every question has exactly one correct answer.
fn mc_options(anatomy: &Anatomy, target: u32, grader: Option<&Grader>, rng: &mut Rng) -> Vec<u32> {
    const CHOICES: usize = 5;
    let Some(ts) = anatomy.structures.get(target as usize) else {
        return vec![target];
    };
    let target_id = ts.slug.as_str();
    let target_type = grader
        .and_then(|g| g.entry(target_id))
        .map(|e| e.structure_type.clone())
        .unwrap_or_default();
    let target_sys: HashSet<u16> = ts.systems.iter().copied().collect();
    let target_name = ts.name_en.to_lowercase();

    let mut tiers: [Vec<u32>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for s in &anatomy.structures {
        if s.id == target {
            continue;
        }
        if s.name_en.to_lowercase() == target_name {
            continue;
        }
        if let Some(g) = grader {
            if g.conflicts_with(target_id, &s.slug) {
                continue;
            }
        }
        let stype = grader
            .and_then(|g| g.entry(&s.slug))
            .map(|e| e.structure_type.as_str())
            .unwrap_or("");
        if !s.variant && !target_type.is_empty() && stype == target_type {
            tiers[0].push(s.id);
        } else if !s.variant
            && !target_sys.is_empty()
            && s.systems.iter().any(|x| target_sys.contains(x))
        {
            tiers[1].push(s.id);
        } else if !s.variant {
            tiers[2].push(s.id);
        } else {
            tiers[3].push(s.id);
        }
    }
    let mut picked: Vec<u32> = Vec::with_capacity(CHOICES - 1);
    let same_answer = |anatomy: &Anatomy, a: u32, b: u32| -> bool {
        let (Some(sa), Some(sb)) = (
            anatomy.structures.get(a as usize),
            anatomy.structures.get(b as usize),
        ) else {
            return false;
        };
        if sa.name_en.trim().to_lowercase() == sb.name_en.trim().to_lowercase() {
            return true;
        }
        match (
            sa.name_vi.as_deref().map(str::trim).filter(|v| !v.is_empty()),
            sb.name_vi.as_deref().map(str::trim).filter(|v| !v.is_empty()),
        ) {
            (Some(va), Some(vb)) if va.to_lowercase() == vb.to_lowercase() => return true,
            _ => {}
        }
        if let Some(g) = grader {
            if g.conflicts_with(&sa.slug, &sb.slug) {
                return true;
            }
        }
        false
    };
    for tier in tiers.iter_mut() {
        rng.shuffle(tier);
        for &id in tier.iter() {
            if picked.len() >= CHOICES - 1 {
                break;
            }
            if same_answer(anatomy, target, id)
                || picked.iter().any(|&p| same_answer(anatomy, p, id))
            {
                continue;
            }
            picked.push(id);
        }
        if picked.len() >= CHOICES - 1 {
            break;
        }
    }
    let mut options = Vec::with_capacity(CHOICES);
    options.push(target);
    options.extend(picked);
    rng.shuffle(&mut options);
    options
}

/// Build questions for a pool, shuffled with a small deterministic PRNG seeded
/// from the wall clock. For Multiple choice each structure question gets five
/// options generated with the grader (`None` falls back to pack heuristics).
pub fn build_questions(
    anatomy: &Anatomy,
    pool: &Pool,
    landmarks: &[Landmark],
    kind: ExamKind,
    grader: Option<&Grader>,
) -> Vec<Question> {
    let mut qs: Vec<Question> = Vec::with_capacity(pool.total());
    let mut rng = Rng::new();
    for &id in &pool.structures {
        let options = if kind == ExamKind::MultipleChoice {
            mc_options(anatomy, id, grader, &mut rng)
        } else {
            Vec::new()
        };
        qs.push(Question::Structure {
            target: id,
            options,
        });
    }
    if kind == ExamKind::Locate {
        for &lid in &pool.landmark_ids {
            if let Some(l) = landmarks.iter().find(|l| l.id == lid) {
                qs.push(Question::Landmark {
                    name: l.name.clone(),
                    anchor: l.pos,
                });
            }
        }
    }
    rng.shuffle(&mut qs);
    qs
}

fn loose_name(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Minimal backup when no grader is available (unit tests / missing pack):
/// exact case-insensitive English or Vietnamese name match.
fn fallback_grade(anatomy: &Anatomy, target: u32, text: &str) -> GradeResult {
    let answer = loose_name(text);
    if answer.is_empty() {
        return GradeResult {
            verdict: GradeVerdict::Wrong,
            reason: Reason::EmptyAnswer,
            matched: None,
            suggestions: Vec::new(),
        };
    }
    let en = loose_name(&anatomy.structure_name(target, Lang::En));
    let vi = loose_name(&anatomy.structure_name(target, Lang::Vi));
    if answer == en || answer == vi {
        GradeResult {
            verdict: GradeVerdict::Exact,
            reason: Reason::Exact,
            matched: Some(String::new()),
            suggestions: Vec::new(),
        }
    } else {
        GradeResult {
            verdict: GradeVerdict::Wrong,
            reason: Reason::Incorrect,
            matched: None,
            suggestions: Vec::new(),
        }
    }
}

impl ExamSession {
    pub fn new(config: ExamConfig, questions: Vec<Question>) -> Self {
        let total = match config.timer_mode {
            TimerMode::Total => Some(config.total_seconds as f32),
            _ => None,
        };
        let q = match config.timer_mode {
            TimerMode::PerQuestion => config.per_question_seconds as f32,
            _ => 0.0,
        };
        let phase = if questions.is_empty() {
            Phase::Finished
        } else {
            Phase::Answering
        };
        Self {
            config,
            questions,
            index: 0,
            results: Vec::new(),
            phase,
            total_remaining: total,
            q_remaining: q,
            chosen_point: None,
            elapsed: 0.0,
            started_total_seconds: total,
        }
    }

    pub fn total_questions(&self) -> usize {
        self.questions.len()
    }

    pub fn current(&self) -> Option<&Question> {
        self.questions.get(self.index)
    }

    pub fn correct_count(&self) -> usize {
        self.results.iter().filter(|r| r.correct).count()
    }

    pub fn wrong_questions(&self) -> Vec<Question> {
        self.results
            .iter()
            .filter(|r| !r.correct)
            .map(|r| r.question.clone())
            .collect()
    }

    /// Advance timers. Returns a timeout event when a countdown hits zero.
    /// The total-exam countdown keeps running during feedback; the per-question
    /// countdown only runs while answering.
    pub fn tick_outcome(&mut self, dt: f32) -> Tick {
        if self.phase == Phase::Finished {
            return Tick::None;
        }
        self.elapsed += dt;
        if let Some(rem) = &mut self.total_remaining {
            *rem -= dt;
            if *rem <= 0.0 {
                *rem = 0.0;
                return Tick::ExamTimeout;
            }
        }
        if self.phase == Phase::Answering && self.config.timer_mode == TimerMode::PerQuestion {
            self.q_remaining -= dt;
            if self.q_remaining <= 0.0 {
                self.q_remaining = 0.0;
                return Tick::QuestionTimeout;
            }
        }
        Tick::None
    }

    /// Submit the current answer. Returns whether it was correct.
    ///
    /// `input` is interpreted according to the current question and
    /// `self.config.kind`: Locate uses `Picked`, Multiple choice uses `Choice`,
    /// Writing uses `Text` (graded with `grader`), Landmark uses `Point`.
    pub fn submit(
        &mut self,
        anatomy: &Anatomy,
        input: AnswerInput<'_>,
        timed_out: bool,
        grader: Option<&Grader>,
    ) -> bool {
        if self.phase != Phase::Answering {
            return false;
        }
        let Some(question) = self.current().cloned() else {
            self.phase = Phase::Finished;
            return false;
        };
        let mut chosen = None;
        let mut used_point = None;
        let mut ratio = None;
        let mut correct = false;
        let mut typed = None;
        let mut grade = None;
        match &question {
            Question::Structure { target, .. } => {
                if self.config.kind == ExamKind::Writing {
                    let text = match input {
                        AnswerInput::Text(t) => t,
                        _ => "",
                    };
                    typed = Some(text.trim().to_owned());
                    if timed_out {
                        grade = Some(GradeResult {
                            verdict: GradeVerdict::Wrong,
                            reason: if text.trim().is_empty() {
                                Reason::EmptyAnswer
                            } else {
                                Reason::Incorrect
                            },
                            matched: None,
                            suggestions: Vec::new(),
                        });
                    } else {
                        let slug = anatomy
                            .structures
                            .get(*target as usize)
                            .map(|s| s.slug.as_str())
                            .unwrap_or("");
                        let result = match grader {
                            Some(g) => {
                                let cfg: GradeCfg =
                                    crate::exam_grader::grade_cfg(self.config.strict_writing);
                                g.grade(slug, text, &cfg)
                            }
                            None => fallback_grade(anatomy, *target, text),
                        };
                        correct = result.verdict != GradeVerdict::Wrong;
                        grade = Some(result);
                    }
                } else if !timed_out {
                    match self.config.kind {
                        ExamKind::Locate => {
                            chosen = match input {
                                AnswerInput::Picked(id) => id,
                                _ => None,
                            };
                            correct = chosen == Some(*target);
                        }
                        ExamKind::MultipleChoice => {
                            chosen = match input {
                                AnswerInput::Choice(id) => id,
                                _ => None,
                            };
                            correct = chosen == Some(*target);
                        }
                        ExamKind::Writing => unreachable!(),
                    }
                }
            }
            Question::Landmark { anchor, .. } => {
                if !timed_out {
                    used_point = match input {
                        AnswerInput::Point(p) => p,
                        _ => None,
                    }
                    .or(self.chosen_point);
                    if let Some(p) = used_point {
                        let d = ((p[0] - anchor[0]).powi(2)
                            + (p[1] - anchor[1]).powi(2)
                            + (p[2] - anchor[2]).powi(2))
                        .sqrt();
                        let r = d / anatomy.body_height_m.max(0.01);
                        ratio = Some(r);
                        correct = r < self.config.penalty_ratio;
                    }
                }
            }
        }
        self.results.push(QResult {
            question,
            chosen,
            point: used_point,
            correct,
            timed_out,
            ratio,
            typed,
            grade,
        });
        self.phase = Phase::Feedback;
        correct
    }

    pub fn next(&mut self) {
        if self.phase != Phase::Feedback {
            return;
        }
        self.index += 1;
        self.chosen_point = None;
        if self.config.timer_mode == TimerMode::PerQuestion {
            self.q_remaining = self.config.per_question_seconds as f32;
        }
        if self.index >= self.questions.len() {
            self.phase = Phase::Finished;
        } else {
            self.phase = Phase::Answering;
        }
    }

    pub fn finish(&mut self) {
        self.phase = Phase::Finished;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anatomy_core::{NodeKind, Side, Structure, SystemInfo, TreeNode};

    fn sys(name: &str) -> SystemInfo {
        SystemInfo {
            number: 0,
            name_en: name.to_owned(),
            name_vi: None,
        }
    }

    fn region(id: u32, name: &str) -> TreeNode {
        TreeNode {
            slug: format!("r{id}"),
            name_en: name.to_owned(),
            kind: NodeKind::Region,
            ..Default::default()
        }
    }

    fn structure(
        id: u32,
        slug: &str,
        systems: Vec<u16>,
        regions: Vec<u32>,
        variant: bool,
    ) -> Structure {
        Structure {
            id,
            slug: slug.to_owned(),
            name_en: slug.to_owned(),
            side: Side::None,
            variant,
            systems,
            regions,
            ..Default::default()
        }
    }

    /// Muscular (0): Thorax / Arm / Leg. Cardio (1): Thorax / Arm / Groin.
    /// Nervous (2): no regions at all.
    fn anatomy() -> Anatomy {
        Anatomy {
            body_height_m: 1.75,
            systems: vec![sys("Muscular"), sys("Cardio"), sys("Empty")],
            nodes: vec![
                region(0, "Head"),
                region(1, "Thorax"),
                region(2, "Arm"),
                region(3, "Leg"),
                region(4, "Groin"),
            ],
            structures: vec![
                structure(0, "muscle_thorax", vec![0], vec![1], false),
                structure(1, "muscle_arm", vec![0], vec![2], false),
                structure(2, "muscle_leg", vec![0], vec![3], false),
                structure(3, "heart", vec![1], vec![1], false),
                structure(4, "artery_arm", vec![1], vec![2], false),
                structure(5, "artery_groin", vec![1], vec![4], false),
                structure(6, "variant_muscle", vec![0], vec![1], true),
            ],
            ..Default::default()
        }
    }

    fn landmark(id: u32, slug: &str, kind: LandmarkKind, pos: [f32; 3]) -> Landmark {
        Landmark {
            id,
            name: format!("pin{id}"),
            note: String::new(),
            structure_slug: slug.to_owned(),
            structure_name: String::new(),
            system_name: String::new(),
            pos,
            normal: [0.0, 0.0, 1.0],
            kind,
        }
    }

    fn pool_ids(a: &Anatomy, cfg: &ExamConfig) -> (Vec<u32>, Vec<u32>) {
        let pool = collect_pool(a, cfg, &[]);
        let mut s = pool.structures;
        s.sort_unstable();
        (s, pool.landmark_ids)
    }

    #[test]
    fn region_partitions() {
        let a = anatomy();
        // Sorted by English region name: Arm(2), Leg(3), Thorax(1).
        assert_eq!(system_regions(&a, &[0]), vec![2, 3, 1]);
        assert_eq!(system_regions(&a, &[1]), vec![2, 4, 1]);
        assert_eq!(shared_regions(&a, &[0, 1]), vec![2, 1]);
        assert!(shared_regions(&a, &[0, 1, 2]).is_empty());
    }

    #[test]
    fn single_system_pool_filters_variants_and_regions() {
        let a = anatomy();
        let mut cfg = ExamConfig {
            systems: vec![0],
            ..Default::default()
        };
        normalize_config(&a, &mut cfg);
        // Normalized per-system lists are sorted by numeric region id.
        assert_eq!(cfg.regions_by_system, vec![(0, vec![1, 2, 3])]);
        assert!(cfg.regions_shared.is_empty());
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 1, 2]);

        cfg.include_variants = true;
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 1, 2, 6]);

        cfg.include_variants = false;
        // Uncheck "Leg".
        cfg.regions_by_system[0].1.retain(|&r| r != 3);
        normalize_config(&a, &mut cfg);
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 1]);

        // Uncheck every region → empty pool, not "all regions".
        cfg.regions_by_system[0].1.clear();
        normalize_config(&a, &mut cfg);
        assert_eq!(pool_ids(&a, &cfg).0, Vec::<u32>::new());
    }

    #[test]
    fn system_changes_carry_region_choices() {
        let a = anatomy();
        let mut cfg = ExamConfig::default();
        normalize_config(&a, &mut cfg);
        // Single Muscular with "Leg" unchecked.
        cfg.regions_by_system[0].1.retain(|&r| r != 3);

        // Add Cardio: shared = {Arm, Thorax} checked, Muscular own = {Leg}
        // unchecked, Cardio's new Groin region defaults to checked.
        reconfigure_systems(&a, &mut cfg, vec![0, 1]);
        assert_eq!(cfg.systems, vec![0, 1]);
        assert_eq!(cfg.regions_shared, vec![2, 1]);
        assert_eq!(cfg.regions_by_system, vec![(0, vec![]), (1, vec![4])]);
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 1, 3, 4, 5]);

        // Uncheck the shared "Arm" region.
        cfg.regions_shared.retain(|&r| r != 2);
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 3, 5]);

        // Add the region-less Empty system: shared shrinks to none. Thorax was
        // shared-and-checked, so both systems keep it as an own region; Arm
        // was unchecked and stays off; Leg stays off.
        reconfigure_systems(&a, &mut cfg, vec![0, 1, 2]);
        assert!(cfg.regions_shared.is_empty());
        // Own lists follow the English-name order of `system_regions`:
        // Cardio's regions are Arm(2), Groin(4), Thorax(1).
        assert_eq!(
            cfg.regions_by_system,
            vec![(0, vec![1]), (1, vec![4, 1]), (2, vec![])]
        );
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 3, 5]);

        // Remove Empty again: Thorax becomes shared and stays checked; Arm
        // becomes own-only and stays unchecked.
        reconfigure_systems(&a, &mut cfg, vec![0, 1]);
        assert_eq!(cfg.regions_shared, vec![1]);
        assert_eq!(
            cfg.regions_by_system,
            vec![(0, vec![]), (1, vec![4])]
        );
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 3, 5]);

        // Dropping down to a single system resets its region list to all.
        reconfigure_systems(&a, &mut cfg, vec![1]);
        assert!(cfg.regions_shared.is_empty());
        assert_eq!(cfg.regions_by_system, vec![(1, vec![2, 4, 1])]);
        assert_eq!(pool_ids(&a, &cfg).0, vec![3, 4, 5]);
    }

    #[test]
    fn fresh_multi_system_starts_with_everything_checked() {
        let a = anatomy();
        let mut cfg = ExamConfig {
            systems: vec![0, 1],
            mode: PoolMode::System,
            ..Default::default()
        };
        normalize_config(&a, &mut cfg);
        assert_eq!(cfg.regions_shared, vec![2, 1]);
        assert_eq!(cfg.regions_by_system, vec![(0, vec![3]), (1, vec![4])]);
        assert_eq!(pool_ids(&a, &cfg).0, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn specification_pool_uses_checked_slugs() {
        let a = anatomy();
        let mut cfg = ExamConfig {
            mode: PoolMode::Specification,
            spec_checked: vec![
                "muscle_arm".to_owned(),
                "variant_muscle".to_owned(),
                "heart".to_owned(),
                "does_not_exist".to_owned(),
            ],
            ..Default::default()
        };
        assert_eq!(pool_ids(&a, &cfg).0, vec![1, 3]);
        cfg.include_variants = true;
        assert_eq!(pool_ids(&a, &cfg).0, vec![1, 3, 6]);
    }

    #[test]
    fn landmarks_join_pool_only_as_structure_landmarks_in_pool() {
        let a = anatomy();
        let landmarks = vec![
            landmark(10, "muscle_thorax", LandmarkKind::Structure, [0.0, 0.0, 1.2]),
            landmark(11, "muscle_arm", LandmarkKind::Note, [0.0, 0.0, 1.1]),
            landmark(12, "artery_groin", LandmarkKind::Structure, [0.0, 0.0, 0.9]),
            landmark(13, "missing_slug", LandmarkKind::Structure, [0.0, 0.0, 0.8]),
        ];
        let mut cfg = ExamConfig {
            systems: vec![0],
            include_landmarks: true,
            ..Default::default()
        };
        normalize_config(&a, &mut cfg);
        let pool = collect_pool(&a, &cfg, &landmarks);
        assert_eq!(pool.landmark_ids, vec![10]);
        let qs = build_questions(&a, &pool, &landmarks, ExamKind::Locate, None);
        assert_eq!(qs.len(), 4); // 3 structures + 1 landmark
        let lm = qs
            .iter()
            .find_map(|q| match q {
                Question::Landmark { name, anchor } => Some((name.clone(), *anchor)),
                _ => None,
            })
            .expect("landmark question");
        assert_eq!(lm.0, "pin10");
        assert_eq!(lm.1, [0.0, 0.0, 1.2]);

        cfg.include_landmarks = false;
        assert!(collect_pool(&a, &cfg, &landmarks).landmark_ids.is_empty());
    }

    #[test]
    fn structure_questions_score_and_review() {
        let a = anatomy();
        let qs = vec![
            Question::Structure {
                target: 0,
                options: Vec::new(),
            },
            Question::Landmark {
                name: "pin".into(),
                anchor: [0.0, 0.0, 1.0],
            },
            Question::Landmark {
                name: "pin".into(),
                anchor: [0.0, 0.0, 1.0],
            },
            Question::Structure {
                target: 2,
                options: Vec::new(),
            },
        ];
        let cfg = ExamConfig {
            penalty_ratio: 0.05,
            ..Default::default()
        };
        let mut s = ExamSession::new(cfg, qs);
        assert_eq!(s.phase, Phase::Answering);
        assert_eq!(s.total_questions(), 4);

        // Wrong structure answer.
        assert!(!s.submit(&a, AnswerInput::Picked(Some(1)), false, None));
        assert_eq!(s.phase, Phase::Feedback);
        assert_eq!(s.results[0].chosen, Some(1));
        // Submit in feedback is ignored.
        assert!(!s.submit(&a, AnswerInput::Picked(Some(0)), false, None));
        assert_eq!(s.results.len(), 1);
        s.next();
        assert_eq!(s.phase, Phase::Answering);
        assert_eq!(s.index, 1);

        // Landmark within tolerance: 0.08 / 1.75 = 0.0457 < 0.05.
        assert!(s.submit(
            &a,
            AnswerInput::Point(Some([0.0, 0.0, 1.08])),
            false,
            None
        ));
        assert_eq!(s.results[1].chosen, None);
        assert!(s.results[1].correct);
        assert!((s.results[1].ratio.unwrap() - 0.08 / 1.75).abs() < 1e-6);
        s.next();

        // Outside tolerance: 0.09 / 1.75 = 0.0514 > 0.05.
        assert!(!s.submit(
            &a,
            AnswerInput::Point(Some([0.0, 0.0, 1.09])),
            false,
            None
        ));
        assert!(!s.results[2].correct);
        assert_eq!(s.results[2].point, Some([0.0, 0.0, 1.09]));
        s.next();

        // Last question: structure submitted with nothing selected.
        assert!(!s.submit(&a, AnswerInput::Picked(None), false, None));
        assert_eq!(s.results[3].chosen, None);
        s.next();
        assert_eq!(s.phase, Phase::Finished);
        assert_eq!(s.results.len(), 4);
        assert_eq!(s.correct_count(), 1);

        let wrong = s.wrong_questions();
        assert_eq!(wrong.len(), 3);
        assert!(matches!(
            wrong[0],
            Question::Structure { target: 0, .. }
        ));
        assert!(matches!(wrong[1], Question::Landmark { .. }));
        assert!(matches!(
            wrong[2],
            Question::Structure { target: 2, .. }
        ));
        // Further ticks after finishing do nothing.
        assert_eq!(s.tick_outcome(5.0), Tick::None);
    }

    #[test]
    fn landmark_uses_chosen_point_and_timeout_overrides() {
        let a = anatomy();
        let cfg = ExamConfig {
            penalty_ratio: 0.05,
            ..Default::default()
        };
        let qs = vec![
            Question::Landmark {
                name: "pin".into(),
                anchor: [0.0, 0.0, 1.0],
            },
            Question::Landmark {
                name: "pin".into(),
                anchor: [0.0, 0.0, 1.0],
            },
        ];
        let mut s = ExamSession::new(cfg, qs);
        // Fallback to the dot placed in the viewport.
        s.chosen_point = Some([0.01, 0.0, 1.01]);
        assert!(s.submit(&a, AnswerInput::Point(None), false, None));
        assert!(s.results[0].correct);
        s.next();
        assert_eq!(s.chosen_point, None);

        // A timeout is always wrong, even with a perfect dot / selection.
        s.chosen_point = Some([0.0, 0.0, 1.0]);
        assert!(!s.submit(
            &a,
            AnswerInput::Point(Some([0.0, 0.0, 1.0])),
            true,
            None
        ));
        assert!(s.results[1].timed_out);
        assert!(!s.results[1].correct);
        assert_eq!(s.results[1].point, None);
    }

    #[test]
    fn total_timer_keeps_running_during_feedback() {
        let a = anatomy();
        let cfg = ExamConfig {
            timer_mode: TimerMode::Total,
            total_seconds: 10,
            ..Default::default()
        };
        let qs = vec![
            Question::Structure {
                target: 0,
                options: Vec::new(),
            },
            Question::Structure {
                target: 1,
                options: Vec::new(),
            },
        ];
        let mut s = ExamSession::new(cfg, qs);
        assert_eq!(s.total_remaining, Some(10.0));
        assert_eq!(s.q_remaining, 0.0);
        assert_eq!(s.tick_outcome(4.0), Tick::None);
        assert!(s.submit(&a, AnswerInput::Picked(Some(0)), false, None));
        assert_eq!(s.phase, Phase::Feedback);
        assert_eq!(s.tick_outcome(3.0), Tick::None);
        assert_eq!(s.total_remaining, Some(3.0));
        assert_eq!(s.tick_outcome(3.0), Tick::ExamTimeout);
        assert_eq!(s.total_remaining, Some(0.0));
        // Finishing stops the clock.
        s.finish();
        assert_eq!(s.tick_outcome(1.0), Tick::None);
        assert_eq!(s.elapsed, 10.0);
    }

    #[test]
    fn per_question_timer_expires_and_resets() {
        let a = anatomy();
        let cfg = ExamConfig {
            timer_mode: TimerMode::PerQuestion,
            per_question_seconds: 5,
            ..Default::default()
        };
        let qs = vec![
            Question::Structure {
                target: 0,
                options: Vec::new(),
            },
            Question::Structure {
                target: 1,
                options: Vec::new(),
            },
        ];
        let mut s = ExamSession::new(cfg, qs);
        assert_eq!(s.total_remaining, None);
        assert_eq!(s.q_remaining, 5.0);
        assert_eq!(s.tick_outcome(2.0), Tick::None);
        assert_eq!(s.tick_outcome(3.0), Tick::QuestionTimeout);
        assert_eq!(s.q_remaining, 0.0);
        // Timed-out submit is wrong even with the right structure selected.
        assert!(!s.submit(&a, AnswerInput::Picked(Some(0)), true, None));
        s.next();
        assert_eq!(s.phase, Phase::Answering);
        assert_eq!(s.q_remaining, 5.0);

        assert_eq!(s.tick_outcome(1.0), Tick::None);
        assert!(s.submit(&a, AnswerInput::Picked(Some(1)), false, None));
        // Feedback pauses the per-question countdown.
        assert_eq!(s.tick_outcome(100.0), Tick::None);
        assert_eq!(s.q_remaining, 4.0);
        s.next();
        assert_eq!(s.phase, Phase::Finished);
    }

    #[test]
    fn writing_and_mc_drop_landmarks_and_mc_has_five_unique_options() {
        let a = anatomy();
        let grader = crate::exam_grader::build_grader(&a);
        let landmarks = vec![landmark(
            10,
            "muscle_thorax",
            LandmarkKind::Structure,
            [0.0, 0.0, 1.2],
        )];
        let pool = Pool {
            structures: vec![0, 1, 2, 3, 4, 5],
            landmark_ids: vec![10],
        };
        for kind in [ExamKind::Writing, ExamKind::MultipleChoice] {
            let cfg = ExamConfig {
                kind,
                include_landmarks: true,
                ..Default::default()
            };
            let collected = collect_pool(&a, &cfg, &landmarks);
            assert!(
                collected.landmark_ids.is_empty(),
                "landmarks are dropped for {kind:?}"
            );
        }
        let qs = build_questions(
            &a,
            &pool,
            &landmarks,
            ExamKind::MultipleChoice,
            Some(&grader),
        );
        assert_eq!(qs.len(), 6);
        for q in &qs {
            assert!(!q.is_landmark());
            let Question::Structure { target, options } = q else {
                panic!("structure question expected");
            };
            assert_eq!(options.len(), 5, "five answers for target {target}");
            assert!(options.contains(target));
            let mut uniq = options.clone();
            uniq.sort_unstable();
            uniq.dedup();
            assert_eq!(uniq.len(), 5, "no duplicate choices");
            let mut names: Vec<String> = options
                .iter()
                .map(|&id| a.structure_name(id, Lang::En))
                .collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), 5, "every choice has a distinct name");
        }

        // Writing questions carry no options.
        let wq = build_questions(&a, &pool, &landmarks, ExamKind::Writing, Some(&grader));
        for q in &wq {
            let Question::Structure { options, .. } = q else {
                panic!("structure question expected");
            };
            assert!(options.is_empty());
        }
    }

    #[test]
    fn multiple_choice_submit_scores_selected_option() {
        let a = anatomy();
        let cfg = ExamConfig {
            kind: ExamKind::MultipleChoice,
            ..Default::default()
        };
        let qs = vec![
            Question::Structure {
                target: 0,
                options: vec![0, 1, 2, 3, 4],
            },
            Question::Structure {
                target: 1,
                options: vec![1, 0, 2, 3, 4],
            },
        ];
        let mut s = ExamSession::new(cfg, qs);
        assert!(s.submit(&a, AnswerInput::Choice(Some(0)), false, None));
        assert_eq!(s.results[0].chosen, Some(0));
        assert!(s.results[0].grade.is_none());
        s.next();
        assert!(!s.submit(&a, AnswerInput::Choice(Some(2)), false, None));
        assert_eq!(s.results[1].chosen, Some(2));
        assert!(!s.results[1].correct);
        s.next();
        assert_eq!(s.phase, Phase::Finished);
    }

    fn writing_anatomy() -> Anatomy {
        Anatomy {
            body_height_m: 1.75,
            systems: vec![sys("Cardio")],
            structures: vec![Structure {
                id: 0,
                slug: "radial-artery-l".into(),
                name_en: "Radial artery".into(),
                name_vi: Some("Động mạch quay".into()),
                side: Side::Left,
                systems: vec![0],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn writing_grades_bilingual_with_practice_and_strict_toggle() {
        let a = writing_anatomy();
        let grader = crate::exam_grader::build_grader(&a);
        let question = Question::Structure {
            target: 0,
            options: Vec::new(),
        };
        let qs = vec![question.clone(), question];
        let mut cfg = ExamConfig {
            kind: ExamKind::Writing,
            strict_writing: false,
            ..Default::default()
        };
        let mut s = ExamSession::new(cfg.clone(), qs.clone());
        assert!(s.submit(
            &a,
            AnswerInput::Text("radial artery"),
            false,
            Some(&grader)
        ));
        let g = s.results[0].grade.as_ref().unwrap();
        assert_eq!(g.verdict, GradeVerdict::AcceptedWithWarning);
        assert_eq!(g.reason, Reason::MissingLaterality);
        assert_eq!(s.results[0].typed.as_deref(), Some("radial artery"));

        // Vietnamese exact name is accepted with diacritics regardless of UI language.
        s.next();
        assert!(s.submit(
            &a,
            AnswerInput::Text("Động mạch quay (trái)"),
            false,
            Some(&grader)
        ));
        let g = s.results[1].grade.as_ref().unwrap();
        assert_eq!(g.verdict, GradeVerdict::Exact);
        assert_eq!(g.reason, Reason::Exact);

        // Strict mode turns missing side into wrong, exact English/Vietnamese still pass.
        cfg.strict_writing = true;
        let mut s = ExamSession::new(cfg, qs);
        assert!(!s.submit(
            &a,
            AnswerInput::Text("radial artery"),
            false,
            Some(&grader)
        ));
        let g = s.results[0].grade.as_ref().unwrap();
        assert_eq!(g.verdict, GradeVerdict::Wrong);
        assert_eq!(g.reason, Reason::MissingLaterality);
        s.next();
        assert!(s.submit(
            &a,
            AnswerInput::Text("left radial artery"),
            false,
            Some(&grader)
        ));
        assert_eq!(
            s.results[1].grade.as_ref().unwrap().verdict,
            GradeVerdict::Exact
        );
    }
}
