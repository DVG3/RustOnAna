# AGENTS.md

RustOnAna is a Rust desktop 3D anatomy viewer/study app (eframe/egui + custom wgpu renderer) built around the Z-Anatomy model. No README/CI/lint config; the workspace manifests, `anatomy-cli` source, and crate module docs are the source of truth.

## Commands

- Run the app (expects `assets/packs/za-anatomy/`): `cargo run --release --bin anatomy-app` (or `Run RustOnAna.bat`, which sets UTF-8 codepage). `--pack DIR` or `RUSTONANA_PACK` overrides pack discovery.
- Tests: `cargo test --workspace` (fast unit tests with synthetic fixtures, no pack/assets needed).
- Single test: `cargo test -p anatomy-app exam::tests::total_timer_keeps_running_during_feedback`.
- Workspace Rust: edition 2024, `rust-version = "1.95"` in `Cargo.toml`. Dev profile already uses `opt-level = 1` (deps `2`), so dev binaries are optimized.

## Pack pipeline (rebuild is expensive, ~hundreds of MB)

1. Raw export (needs Blender 5.1 + `Startup.blend` from `Z-Anatomy.zip`; writes `structures.json`, `geometry.bin`, `materials.json`, `tree.json`, `notes.json`, `translations.json`, `report.json`):
   `blender -b Startup.blend --python tools/zanatomy_export/export.py -- --out assets/raw/za`
2. Build runtime pack (`anatomy.json`, `model.glb`, `manifest.toml`, `build_report.json`, `i18n/names_vi.jsonl`):
   `cargo run --release --bin anatomy-cli -- pack build [--raw DIR] [--out DIR] [--error F] [--ratio F] [--min-tris N]`
   Defaults are relative to repo root (`assets/raw/za` -> `assets/packs/za-anatomy`), so run from the root.

`assets/raw` and `assets/packs` are gitignored generated output, but the working tree ships them prebuilt.

## Crates

- `anatomy-core` — platform-agnostic domain model, search, camera, `SceneState` (no GPU/windowing; intended for reuse by a future Android shell).
- `anatomy-data` — pack loading (`loader.rs`), GPU-ready `LoadedPack` buffers, i18n overlay/JSONL helpers.
- `anatomy-render` — custom wgpu renderer: offscreen color/normal/depth targets + FXAA/contour post pass, displayed by egui as an image. Shaders are embedded with `include_str!`.
- `anatomy-app` — binary-only crate (no `lib.rs`; unit tests run in the bin harness). UI is split across `src/app/ui_*.rs`. Exam logic in `exam.rs`, tree flattening in `tree.rs`, CPU picking/raycasting in `data.rs`, persistent user data in `store.rs`.
- `anatomy-cli` — offline pack builder and i18n tooling (`pack build`, `i18n export-names|import-names|export-notes`, `info`).

## Invariants and gotchas

- World convention: metres, right-handed Z-up (matches Blender directly; GLB writer does not swizzle axes). `body_height_m` drives exam landmark tolerance.
- Structure `slug` is a stable key used by GLB node names, `i18n/vi.json`, and user landmarks/presets in `%APPDATA%/RustOnAna/store.json`. Changing slug generation in `pack.rs` breaks existing translations and saved landmarks.
- `anatomy.json` stores English names only. Vietnamese translations live as an overlay in `assets/packs/za-anatomy/i18n/vi.json`, applied at load time (keys: structure/node slugs, system number strings).
- `pack build` regenerates `i18n/names_vi.jsonl` with empty `vi` values (from un-overlaid anatomy) and overwrites the pack files it writes; keep real translations in `vi.json`. Use `anatomy-cli i18n export-names` to get a JSONL that includes the current `vi` column, and `i18n import-names --file FILE` to merge `key`+`vi`/`translation` records back into `vi.json`. Translation keys are `s:<slug>`, `n:<slug>`, `sys:<number>`.
- GLB loader matches each structure's mesh by node name == `slug` and primitive materials by material `name`; keep `GlbBuilder` and `loader.rs` in sync.
- Renderer is render-on-demand keyed on `SceneState::revision`; any new scene mutation must call `touch()` (see `anatomy-core/src/state.rs`) or the GPU pass is skipped. Picking is CPU raycasting in `anatomy-app`, not a GPU id-buffer.
- UI strings are bilingual inline via `theme::tr(lang, en, vi)`; there is no external string table. Windows fonts are loaded from `C:\Windows\Fonts` if present (silently falls back).
- `store.json` is written under `%APPDATA%/RustOnAna/` (falls back to `./rustonana_store.json`).
- UI styling uses semantic tokens/helpers in `crates/anatomy-app/src/theme.rs` and painted icons in `src/icons.rs`; see `DESIGN.md` before changing UI. Avoid raw color literals, ad-hoc radii/sizes, and Unicode/emoji glyphs as icons.
