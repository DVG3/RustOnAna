//! Multi-language (English + Vietnamese) fuzzy search with Vietnamese
//! diacritic folding (`đ -> d`, tone marks removed).

use crate::model::{Anatomy, Lang};
use crate::state::SceneState;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Fold a string to a normalized, accent-free, lowercase, space-separated key.
///
/// * Unicode NFD + remove combining marks (all Vietnamese tones + accents)
/// * `đ`/`Đ` -> `d`
/// * punctuation collapsed to single spaces
pub fn normalize(input: &str) -> String {
    let lower = input.to_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut pending_space = false;
    for ch in lower.nfd() {
        if is_combining_mark(ch) {
            continue;
        }
        let ch = match ch {
            'đ' => 'd',
            '\u{00F0}' => 'd', // ð
            _ => ch,
        };
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            out.push(ch);
        } else {
            pending_space = true;
        }
    }
    out
}

#[derive(Debug, Clone)]
struct Entry {
    id: u32,
    en: String,
    vi: String,
    systems: Vec<u16>,
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub structure: u32,
    pub score: i32,
    /// `true` when the best match came from the Vietnamese name.
    pub matched_vi: bool,
}

pub struct SearchIndex {
    entries: Vec<Entry>,
}

impl SearchIndex {
    pub fn build(anatomy: &Anatomy) -> Self {
        let mut entries = Vec::with_capacity(anatomy.structures.len());
        for s in &anatomy.structures {
            let en_full = anatomy.structure_name(s.id, Lang::En);
            let vi_full = anatomy.structure_name(s.id, Lang::Vi);
            entries.push(Entry {
                id: s.id,
                en: normalize(&en_full),
                vi: normalize(&vi_full),
                systems: s.systems.clone(),
            });
        }
        Self { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Fuzzy search across EN + VI names.
    ///
    /// * `systems`: empty = all systems, otherwise whitelist of system indices.
    /// * `scene`: when `Some`, `only_visible = true` skips hidden structures.
    pub fn search(
        &self,
        anatomy: &Anatomy,
        query: &str,
        systems: &[u16],
        scene: Option<(&SceneState, bool)>,
        limit: usize,
    ) -> Vec<SearchHit> {
        let needle = normalize(query);
        if needle.is_empty() {
            return Vec::new();
        }
        let tokens: Vec<&str> = needle.split_whitespace().collect();
        let mut hits: Vec<SearchHit> = Vec::new();
        for e in &self.entries {
            if !systems.is_empty() && !e.systems.iter().any(|s| systems.contains(s)) {
                continue;
            }
            if let Some((st, true)) = scene {
                if !st.is_visible(e.id) {
                    continue;
                }
            }
            let en_score = score_tokens(&e.en, &tokens);
            let vi_score = score_tokens(&e.vi, &tokens);
            let (score, matched_vi) = match (en_score, vi_score) {
                (Some(a), Some(b)) => {
                    if b > a {
                        (Some(b), true)
                    } else {
                        (Some(a), false)
                    }
                }
                (Some(a), None) => (Some(a), false),
                (None, Some(b)) => (Some(b), true),
                (None, None) => (None, false),
            };
            if let Some(score) = score {
                // Prefer shorter names when scores tie, and prefer exact full match.
                let tie = if e.en == needle || e.vi == needle { 50_000 } else { 0 };
                hits.push(SearchHit {
                    structure: e.id,
                    score: score + tie,
                    matched_vi,
                });
            }
        }
        let _ = anatomy;
        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.structure.cmp(&b.structure))
        });
        hits.truncate(limit);
        hits
    }
}

fn score_tokens(hay: &str, tokens: &[&str]) -> Option<i32> {
    let mut total = 0i32;
    for t in tokens {
        total += token_score(hay, t)?;
    }
    Some(total)
}

fn token_score(hay: &str, token: &str) -> Option<i32> {
    if token.is_empty() {
        return Some(0);
    }
    if let Some(pos) = hay.find(token) {
        let boundary = pos == 0 || hay.as_bytes()[pos - 1] == b' ';
        let word_end = pos + token.len() == hay.len() || hay.as_bytes()[pos + token.len()] == b' ';
        let mut score = 1000 - (pos as i32) * 2 + (token.len() as i32) * 12;
        if boundary {
            score += 350;
        }
        if word_end {
            score += 150;
        }
        if pos == 0 {
            score += 120;
        }
        return Some(score);
    }
    // Subsequence fallback ("dngmch" -> "dong mach").
    let hay_chars: Vec<char> = hay.chars().collect();
    let mut hi = 0usize;
    let mut gaps = 0i32;
    let mut last_match: Option<usize> = None;
    let mut first_match = 0usize;
    for (ti, tc) in token.chars().enumerate() {
        let mut found = None;
        while hi < hay_chars.len() {
            if hay_chars[hi] == tc {
                found = Some(hi);
                break;
            }
            hi += 1;
        }
        let f = found?;
        if ti == 0 {
            first_match = f;
        }
        if let Some(lm) = last_match {
            gaps += (f - lm - 1) as i32;
        }
        last_match = Some(f);
        hi = f + 1;
    }
    Some(200 - gaps * 3 - first_match as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_vietnamese() {
        assert_eq!(normalize("Động mạch chủ"), "dong mach chu");
        assert_eq!(normalize("Xương đùi"), "xuong dui");
        assert_eq!(normalize("ĐẦU"), "dau");
        assert_eq!(normalize("  Phổi  (trái) "), "phoi trai");
        assert_eq!(normalize("Femur (left)"), "femur left");
    }

    #[test]
    fn token_scores() {
        let hay = "dong mach chu";
        assert!(token_score(hay, "dong").unwrap() > 0);
        assert!(token_score(hay, "mach").unwrap() > 0);
        assert!(token_score(hay, "xx").is_none());
        // prefix match beats mid-word match
        let a = token_score("xuong dui", "xuong").unwrap();
        let b = token_score("xuong dui", "dui").unwrap();
        assert!(a > b);
    }
}
