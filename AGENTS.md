# AGENTS.md

RustOnAna is a Rust desktop + Android 3D anatomy viewer/study app (eframe/egui + custom wgpu renderer) built around the Z-Anatomy model. No README/CI/lint config; the workspace manifests, `anatomy-cli` source, and crate module docs are the source of truth.

## Commands

- Run the app (expects `assets/packs/za-anatomy/`): `cargo run --release --bin anatomy-app` (or `Run RustOnAna.bat`, which sets UTF-8 codepage). `--pack DIR` or `RUSTONANA_PACK` overrides pack discovery.
- Tests: `cargo test --workspace` (fast unit tests with synthetic fixtures, no pack/assets needed).
- Single test: `cargo test -p anatomy-app exam::tests::total_timer_keeps_running_during_feedback`.
- Workspace Rust: edition 2024, `rust-version = "1.95"` in `Cargo.toml`. Dev profile already uses `opt-level = 1` (deps `2`), so dev binaries are optimized.
- Android build (arm64-v8a only; needs `cargo-ndk`):
  - `.\tools\android\build.ps1 -Variant Debug` -> `dist\RustOnAna-Debug-android-arm64.apk` (runs `cargo ndk ... build --release -p anatomy-android --lib`, then Gradle through JDK 17 via Java directly because `gradlew.bat` mangles this repo's Unicode path).
  - `.\tools\android\install.ps1 -Variant Debug` installs and launches via `D:\MyPrograms\Android\platform-tools\adb.exe`; `-Logs` clears and dumps logcat.
  - `.\tools\android\build.ps1 -Variant Debug -SkipRust` repackages only. Device logs: `adb -s <serial> logcat -s RustOnAna`.
  - Android env: NDK `28.2.13676358` under `ANDROID_HOME\ndk`, JDK 17 under `D:\Programming\Tools\jdk17`, `android.overridePathCheck=true` (repo path has Vietnamese characters).

## Pack pipeline (rebuild is expensive, ~hundreds of MB)

1. Raw export (needs Blender 5.1 + `Startup.blend` from `Z-Anatomy.zip`; writes `structures.json`, `geometry.bin`, `materials.json`, `tree.json`, `notes.json`, `translations.json`, `report.json`):
   `blender -b Startup.blend --python tools/zanatomy_export/export.py -- --out assets/raw/za`
2. Build runtime pack (`anatomy.json`, `model.glb`, `manifest.toml`, `build_report.json`, `i18n/names_vi.jsonl`):
   `cargo run --release --bin anatomy-cli -- pack build [--raw DIR] [--out DIR] [--error F] [--ratio F] [--min-tris N]`
   Defaults are relative to repo root (`assets/raw/za` -> `assets/packs/za-anatomy`), so run from the root.

`assets/raw` and `assets/packs` are gitignored generated output, but the working tree ships them prebuilt.

## Crates

- `anatomy-core` — platform-agnostic domain model, search, camera, `SceneState` (no GPU/windowing; shared by desktop and Android).
- `anatomy-data` — pack loading (`loader.rs`), GPU-ready `LoadedPack` buffers, i18n overlay/JSONL helpers.
- `anatomy-render` — custom wgpu renderer: offscreen color/normal/depth targets + FXAA/contour post pass, displayed by egui as an image. Shaders are embedded with `include_str!`.
- `anatomy-app` — shared app library + desktop binary (`main.rs` calls `run_desktop`). UI is split across `src/app/ui_*.rs`. Exam logic in `exam.rs`, tree flattening in `tree.rs`, CPU picking/raycasting in `data.rs`, persistent user data in `store.rs`, Android asset extraction/paths in `platform.rs`, Android soft-keyboard (IME) bridge in `android_ime.rs`. Target-gated Android deps (`jni`, `android-activity`) live here; `run_android(app)` is the Android entry.
- `anatomy-android` — tiny `cdylib` (`libanatomy_app_android.so`) exporting `android_main`, initializing logcat and calling `anatomy_app::run_android`. Keeping it separate avoids building a cdylib on desktop and prevents Cargo target-name collisions.
- `anatomy-cli` — offline pack builder and i18n tooling (`pack build`, `i18n export-names|import-names|export-notes`, `info`).

## Invariants and gotchas

- World convention: metres, right-handed Z-up (matches Blender directly; GLB writer does not swizzle axes). `body_height_m` drives exam landmark tolerance.
- Structure `slug` is a stable key used by GLB node names, `i18n/vi.json`, and user landmarks/presets in `%APPDATA%/RustOnAna/store.json`. Changing slug generation in `pack.rs` breaks existing translations and saved landmarks.
- `anatomy.json` stores English names only. Vietnamese translations live as an overlay in `assets/packs/za-anatomy/i18n/vi.json`, applied at load time (keys: structure/node slugs, system number strings).
- `pack build` regenerates `i18n/names_vi.jsonl` with empty `vi` values (from un-overlaid anatomy) and overwrites the pack files it writes; keep real translations in `vi.json`. Use `anatomy-cli i18n export-names` to get a JSONL that includes the current `vi` column, and `i18n import-names --file FILE` to merge `key`+`vi`/`translation` records back into `vi.json`. Translation keys are `s:<slug>`, `n:<slug>`, `sys:<number>`.
- GLB loader matches each structure's mesh by node name == `slug` and primitive materials by material `name`; keep `GlbBuilder` and `loader.rs` in sync.
- Renderer is render-on-demand keyed on `SceneState::revision`; any new scene mutation must call `touch()` (see `anatomy-core/src/state.rs`) or the GPU pass is skipped. Picking is CPU raycasting in `anatomy-app`, not a GPU id-buffer.
- UI strings are bilingual inline via `theme::tr(lang, en, vi)`; there is no external string table. Windows fonts are loaded from `C:\Windows\Fonts` if present (silently falls back); Android uses egui's bundled fonts, which cover Vietnamese.
- `store.json` is written under `%APPDATA%/RustOnAna/` on Windows, `$XDG_DATA_HOME/RustOnAna/` on Linux (falls back to `./rustonana_store.json`); on Android it is `files/store.json` in app-private storage, and the pack is extracted once to `files/packs/za-anatomy` from APK assets (`assets/za-anatomy/...`). Gradle stages only `manifest.toml`, `anatomy.json`, `i18n/vi.json`, `model.glb`; keep `platform.rs::PACK_ASSETS` in sync.
- eframe's `accesskit` feature must stay off: eframe 0.38 rejects it with `android-native-activity` (it only builds with `android-game-activity`). Android uses `RustOnAnaActivity` (`android/app/src/main/java/com/rustonana/app/RustOnAnaActivity.java`), a Java `NativeActivity` subclass with `android:hasCode="true"` and manifest `lib_name=anatomy_app_android`. `crates/anatomy-android` is a separate cdylib so desktop builds stay a plain bin+rlib.
- Android soft keyboard / IME: winit 0.30's Android backend only forwards hardware key events and never emits `WindowEvent::Ime`; composing keyboards (Vietnamese Telex/VNI) need a real `InputConnection`. `RustOnAnaActivity` attaches an off-screen `BridgeEditText` and wraps its `EditableInputConnection`: `setComposingText`/`commitText`/`finishComposingText`/`deleteSurroundingText` are sent over JNI to `android_ime.rs` and injected as `egui::Event::Ime` at the start of `App::ui`; focus changes sync the active egui TextEdit text/cursor into the hidden editor. When backspacing an active preedit, Java edits the shadow composing span, sends a shorter preedit, calls `InputMethodManager.restartInput`, and swallows the restart echo (`finishComposingText`/`commitText` of the old preedit) so Gboard does not resurrect the deleted character or duplicate the word. Any new text input must use `TextEdit` + `crate::android_ime::note_focus(ui.ctx(), &resp, &text)` after `ui.add(...)`. The left sidebar locks its width while `ctx.egui_wants_keyboard_input()` so long search results do not expand it while typing. Physical keyboard events handled by `BridgeEditText.onKeyDown` go through `nativeImeKey`/`nativeImeCommit` and are consumed so NativeActivity does not apply them twice.
- Touch input: egui-winit emits `Event::Touch` and synthesizes the primary pointer from the first finger. One-finger drag orbits only while `input.any_touches()`; two-finger `InputState::multi_touch()` handles pan+zoom and suppresses single-finger orbit and the normal wheel/zoom block. Do not also apply `zoom_delta()` during two-finger gestures (double zoom). Android Back arrives as `Key::BrowserBack` and is converted to a synthetic `Escape` in `App::logic`.
- UI styling uses semantic tokens/helpers in `crates/anatomy-app/src/theme.rs` and painted icons in `src/icons.rs`; see `DESIGN.md` before changing UI. Avoid raw color literals, ad-hoc radii/sizes, and Unicode/emoji glyphs as icons.
