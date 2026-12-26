# `anatomy-grader`

Deterministic, offline answer grader for the RustOnAna **Writing** exam type.
It recognises English, Vietnamese and Latin (Terminologia Anatomica) names,
tolerates configurable student mistakes, and hard-rejects clinically meaningful
confusions. No ML model, no network, no LLM: only embedded JSON rule tables and
pure Rust. Typical grade time is well under 1 ms.

The crate is independent of `anatomy-core`. The app builds entries from the
loaded pack in `crates/anatomy-app/src/exam_grader.rs` and calls
`Grader::grade(target_slug, typed_text, &cfg)`.

## Public API at a glance

```rust
let grader = Grader::new(entries);                 // build once per exam session
let cfg = if strict { GradeCfg::exam() } else { GradeCfg::practice() };
let result = grader.grade("radial-artery-l", "left radial artery", &cfg);
```

- `GradeCfg::practice()` — `strict = false`, `allow_omitted_structure_type = true`:
  warning-level differences return `GradeVerdict::AcceptedWithWarning` and
  count as correct (yellow feedback).
- `GradeCfg::exam()` — `strict = true`, `allow_omitted_structure_type = false`:
  only `GradeVerdict::Exact` counts; every warning becomes `Wrong`.
- Hard errors (opposite side, wrong structure type, opposing modifier, wrong
  identifier/level, confused with another structure, guarded missing
  diacritics) are always `Wrong` in both modes.

`GradeResult` carries `verdict`, `reason`, the matched normalized key and up to
a few suggested target ids ("Did you mean?"). `Reason::is_warning()` lists the
soft reasons: `MissingLaterality`, `MissingStructureType`, `Typo`, `Spacing`,
`WordOrder`, `MissingDiacritics`.

## Pipeline

0. **Sanitize** — NFC, lowercase, strip punctuation / `'s`, normalize old/new
   Vietnamese tone placement (`oà`/`òa`, `uỳ`/`ùy`), drop stopwords, fold
   English plurals/irregular nouns.
1. **Expand** — abbreviations (`FDS`, `RCA`, `ant`, single-letter `L`/`R`),
   join spaced prefixes (`sub scapularis` → `subscapularis`), canonicalize
   synonym phrases and structure-type words longest-first
   (`arteria radialis` → `radial artery`, `động mạch` → `artery`,
   `trái` → `left`). Extract laterality, identifiers (`C3`, `V`, `3rd`) and
   modifiers.
2. **Veto gates** — laterality (opposite or "both sides" on a sided target),
   identifiers, structure type, opposing/modifier groups. These fire before
   any fuzzy or synonym match can rescue the answer.
3. **Cross-dataset confusion** — if the normalized answer resolves to another
   known target's accepted key (and not to the target), return
   `ConfusedWithOtherStructure` with that target as suggestion.
4. **Acceptance / fallback** — match against target variants (canonical forms,
   curated aliases, typeless variants). Same letters with different spacing,
   same tokens in different order, and bounded Damerau edit distance on
   same-length non-exempt tokens become warnings; missing/unusual diacritics
   fall back only when the entry is not guarded.

## Rule files (`rules/*.json`)

All rule tables are compiled into the crate with `include_str!`, so desktop and
Android use the exact same data without staging extra pack files. Invalid JSON
panics in tests via `expect`, so always run `cargo test -p anatomy-grader`
after editing.

| File | Shape | Purpose |
| --- | --- | --- |
| `abbreviations.json` | `{ "short": "expansion", ... }` | Uppercase/lowercase abbreviations expanded before canonicalization. |
| `synonyms.json` | `{ "groups": [{ "canonical": "...", "forms": ["..."] }] }` | Equivalence classes across EN/VI/Latin words and phrases. Longest phrase wins. |
| `structure_types.json` | `{ "type_key": ["form", ...] }` | Canonical structure types; used both for lookups and for the type veto / missing-type warning. |
| `veto_groups.json` | `{ "groups": [["anterior", "posterior"], ...] }` | Mutually opposing modifier classes. If the target has a member of a group and the answer names a different member, it is an opposing-modifier error (`left`/`right` group maps to laterality). |
| `morph_prefixes.json` | `{ "prefixes": ["sub", "supra", ...] }` | Prefixes that may be joined onto the following token (`sub scapularis`). |
| `diacritic_guards.json` | `{ "guarded": ["dạ", "dày", "dây", "mắt", ...] }` | Vietnamese words whose missing diacritics collide with another concept. Written without diacritics they are a hard `DiacriticGuard` error. |
| `fuzzy_exempt.json` | `{ "tokens": ["left", "anterior", ...] }` | Tokens that must match exactly (never typo-tolerated): sides, opposing modifiers, ordinals. |
| `stopwords.json` | `{ "words": ["the", "of", "của", ...] }` | Dropped during sanitize. |

### Adding a synonym, abbreviation or type

1. Append the new form to the relevant group in `rules/synonyms.json` (or map
   the short form in `abbreviations.json`).
2. To teach the grader a **new structure type**, add a key + forms in
   `structure_types.json` and mirror the common forms in `synonyms.json`
   (types are also folded through the synonym table).
3. Do not add side words, opposing modifiers or ordinals to `fuzzy_exempt.json`
   unless typo tolerance for them is explicitly desired — widening a veto is
   safer than shrinking it.
4. Add or extend a unit test in `src/lib.rs` (`mod tests`) covering both the
   canonical exact form and the near-miss you are changing. Run:

   ```
   cargo test -p anatomy-grader
   ```

## Per-structure aliases in the app

Curated aliases that only make sense for one pack structure (textbook
nicknames, multi-word Vietnamese/Latin forms, eponyms) live in
`crates/anatomy-app/src/exam_aliases.json`:

```json
{
  "radial-artery": ["arteria radialis", "động mạch quay"],
  "cn-vagus": ["vagus", "dây X", "dây thần kinh số X"]
}
```

- Keys are pack slugs. If the slug has `-l` / `-r` / `-left` / `-right`, the
  bridge looks up the side-stripped base too, so one entry covers both copies.
- Values are appended after the canonical English and Vietnamese names from the
  pack; duplicates and empty strings are ignored.
- Canonical EN/VI names come from `anatomy.json` / the Vietnamese overlay, so
  most structures need no curated alias at all. Only add entries for common
  textbook synonyms, eponyms, or Latin forms not covered by the global synonym
  groups.
- Check that a new key actually exists in the pack (slug typo means the alias
  is silently never loaded):

  ```
  python -c "import json; a=json.load(open('assets/packs/za-anatomy/anatomy.json',encoding='utf-8')); print({s['slug'] for s in a['structures']} & set(json.load(open('crates/anatomy-app/src/exam_aliases.json',encoding='utf-8'))))"
  ```

Structure type and identifiers are inferred automatically from the canonical
English name and aliases (`Radial artery` → `artery`, `C3-C4` / `(X)` →
identifiers). To override, fill `TargetEntry::structure_type` or
`TargetEntry::identifiers` in `exam_grader.rs`.

## Logging near-misses

Every graded answer already returns the data needed for offline tuning:

- `QResult::typed` — exactly what the student typed (trimmed).
- `QResult::grade` — `verdict`, `reason`, `matched` key and `suggestions`.
- `ExamSession::results` keeps the full history, so finished sessions can be
  exported as JSON without touching the grader crate.

Suggested instrumentation while tuning rules (feature-gated / debug builds
only, not for normal exam runs):

```rust
if let Some(g) = &res.grade {
    if g.verdict != anatomy_grader::GradeVerdict::Exact {
        log::info!(
            "grade near-miss target={} typed={:?} verdict={:?} reason={:?} matched={:?} suggestions={:?}",
            target_slug, res.typed, g.verdict, g.reason, g.matched, g.suggestions
        );
    }
}
```

Collect near-misses, group by `reason`, and fix the rules in this order:

1. **`Typo` / `Spacing` / `WordOrder` accepted too readily** → add the
   colliding token / phrase to `fuzzy_exempt.json`, `veto_groups.json` or a
   stricter type rule; add a regression test.
2. **`MissingDiacritics` on a meaning-colliding Vietnamese word** → add the
   accented word to `diacritic_guards.json`.
3. **Genuine synonym / eponym / Latin form marked `Incorrect`** → add to the
   right group in `rules/synonyms.json` (global) or `exam_aliases.json` (one
   structure).
4. **Wrong structure accepted as `ConfusedWithOtherStructure` not firing** →
   check that the other structure's canonical/alias names are in its
   `TargetEntry` and that `accepted_keys` differ by more than spacing.
5. **Multiple-choice duplicate options** → `Grader::conflicts_with(a, b)` tells
   whether two slugs share any accepted key; `mc_options` already excludes
   them, so a reported duplicate usually means aliases overlap and need to be
   made side/type specific.

Do not "fix" near-misses by loosening raw word-overlap or F1 matching: the
grader's contract is that an answer is accepted only when it resolves to the
target through equivalence classes, identifiers/laterality/type checks, or a
bounded edit distance on same-length non-exempt tokens.
