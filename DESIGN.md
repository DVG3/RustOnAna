# RustOnAna Design System

**Direction: dark-pastel neo-brutalism.** Ink surfaces, square corners, thick ink outlines and hard
unblurred offset shadows. Pastel blocks (lavender, mint, rose, butter, powder blue) carry active,
selected and primary-action states, with ink text on top of pastel. The anatomy specimen stays the
hero in the viewport; the chrome is loud but flat and geometric.
Every token lives in `crates/anatomy-app/src/theme.rs`; every icon is painted by
`crates/anatomy-app/src/icons.rs`.

Read this before changing UI code. If a new visual need is not covered here, extend the tokens
and helpers instead of adding one-off colors or sizes.

---

## Palette (semantic tokens)

### Surfaces

| Token | Hex / value | Use |
|---|---|---|
| `BG_DEEP` | `#0D0C12` | 3D viewport, recessed tracks, TextEdit interiors |
| `BG_PANEL` | `#16151D` | Side panels, top bar, modal surface |
| `BG_CARD` | `#211F2C` | Raised controls, context blocks, tags, filtered sections |
| `BG_HOVER` | `#2E2A3D` | Hover fill for rows, buttons, menus |
| `BORDER` | `#4A4363` | Functional 1 px separators |
| `BORDER_STRONG` | `#6B6388` | Hover / resting control outlines (2 px) |
| `OUTLINE` | `#060509` | Thick 2 px outlines and hard offset shadows |

### Text

| Token | Hex | Use |
|---|---|---|
| `TEXT` | `#F1EEE8` | Primary labels, titles, values |
| `TEXT_DIM` | `#B7B0C6` | Secondary copy, descriptions, metadata |
| `TEXT_FAINT` | `#8C85A0` | Counts, placeholder copy, disabled state |

### Accent and semantics (pastel blocks)

| Token | Hex | Meaning |
|---|---|---|
| `ACCENT` | `#C3B1E1` | Lavender: primary action fill, active/selected block fill, focus |
| `ACCENT_SOFT` | `#E2D8F5` | Pale lavender text accent on dark surfaces (never on pastel) |
| `ACCENT_DARK` | `#443A5E` | Deep lavender: text selection behind light text |
| `ON_ACCENT` | `#0B0A10` | Ink text/icons sitting on a pastel fill |
| `FOCUS_COLOR` | `#EFE0A2` | Butter: warnings/highlights |
| `INFO_COLOR` | `#A9C7EE` | Powder blue: system tags, Wikipedia link, informational timer fill |
| `VARIANT_COLOR` | `#EFE0A2` | Butter: variant structure labels/tags |
| `OK_COLOR` | `#A8D8C0` | Mint: correct answer, success feedback |
| `ERR_COLOR` | `#E3A8BC` | Dusty rose: incorrect answer, danger text |
| `ERR_BG` / `ERR_BORDER` | `#E3A8BC` / `#060509` | Danger button fill/border (rose block, ink text) |

Viewport overlays are separate tokens: `OVERLAY_BG` (`rgba(16,14,22,228)`), `OVERLAY_SOFT`,
`OVERLAY_BORDER` (lavender `rgba(195,177,225,140)`), `OVERLAY_SHADOW`, `OVERLAY_RIM`, and
`HELP_BG` (`rgba(18,16,24,248)`). Axis colors: `AXIS_X #E3A8BC`, `AXIS_Y #A8D8C0`,
`AXIS_Z #A9C7EE`.

### Pastel is a state block

Use `ACCENT` fill with `ON_ACCENT` text/icons for:

- the one primary action in a view (`theme::primary_button`),
- active tool, active tab, selected row, selected toggle,
- help/overlay active buttons.

Never put `TEXT`/`ACCENT_SOFT` on a pastel fill — pastel blocks always carry ink text. Do not use
pastel accents as decorative headings or borders; they mark interactive state or outcome only.
Keep `OK_COLOR` and `ERR_COLOR` for outcomes only.

---

## Typography

System faces: Segoe UI regular + semibold, plus Segoe UI Black (`seguibl.ttf`) exposed as the
heavy display family (`theme::display_family()` / `theme::display_font()`); DejaVu fallbacks on
Linux. Semibold is a real custom font family, exposed through `theme::semibold_family()` /
`theme::semibold_font()`. `RichText::strong()` alone only strengthens color in egui, so headings,
titles, buttons, and labels that need weight must call `.strong().family(theme::semibold_family())`
(display titles use `display_family()`).

| Token | Size | Use |
|---|---|---|
| `FONT_MICRO` | 11 px | Metadata, counts, section labels, tags, captions (minimum size) |
| `FONT_META` | 12.5 px | Secondary copy, descriptions, compact buttons |
| `FONT_BODY` | 14 px | Body copy, standard controls, dialog text, primary buttons |
| `FONT_TITLE` | 18 px | Panel/dialog titles, top-bar wordmark, selected structure title |
| `FONT_DISPLAY` | 22 px | Question prompt, score/hero emphasis |
| `FONT_HERO` | 36 px | Splash and result percentage only |

Section labels (`theme::section_label`) are uppercase tracked monospace. Use
`FontFamily::Monospace` only for data: counts, coordinates, tabular numbers, tracked labels. Never
use Unicode/emoji glyphs as icons; add a painted icon to `icons.rs` instead.

---

## Shape, spacing, motion

- Radii: `RADIUS_SM = RADIUS_MD = RADIUS_LG = 0` — square corners everywhere.
- Outlines: `BORDER_W = 2` px ink (`OUTLINE`) on panels, cards and interactive controls; 1 px
  `BORDER` only for functional separators.
- Hard shadows: `theme::hard_shadow(dx, dy)` (blur 0, spread 0, ink) on cards, modals, the top-bar
  wordmark and painted active controls. No blurred shadows.
- Spacing rhythm: 2, 4, 6, 8, 10, 12, 16, 24 px. Panels use inner margin `14` horizontal,
  `10` vertical; top bar `14` horizontal, `8` vertical.
- Comfortable control heights: 26 px compact chips, 28 px icon/toggle/tool buttons, 34 px primary
  buttons, 28 px tree rows. Painted active controls cast a 2 px hard shadow.
- No gradients, glass, or animated chrome. The scene is the only visual effect; the sole exception
  is the **Select highlight** in the viewport (pulsing cyan-white x-ray glow on the selected
  structure, see below). Do not add glow or gradients to UI chrome.
- **Motion budget:** only the selection highlight pulse animates (1.2 s sine at ~30 fps while a
  glow target exists). It runs in the fullscreen post pass over cached scene textures, so pulse
  frames never re-run geometry. Everything else is static.

---

## Shared components (`theme.rs`)

| Helper | Pattern |
|---|---|
| `primary_button` | Filled `ACCENT`, `ON_ACCENT` text, 2 px ink outline, min height 34. One per view. |
| `danger_button` | Rose (`ERR_BG`) fill, 2 px ink outline, `ON_ACCENT` label. |
| `icon_button` | Square click target; transparent at rest, `BG_HOVER` hover, `ACCENT` block + ink icon + hard shadow active. |
| `tool_button` | Icon + optional label inside a `track_frame` track; active = `ACCENT` block, ink icon/label. |
| `segment_button` | Text-only tab/choice inside a track; active = `ACCENT` block + ink text. |
| `ghost_button` | Text + optional icon, no resting chrome; active = `ACCENT` block + ink text. |
| `toggle_button` | Compact icon + label state toggle (`BG_CARD` → `ACCENT` block). |
| `tag` / `tag_button` | Small non-interactive/clickable label with `FONT_MICRO`, 2 px ink outline. |
| `dialog_header` | Display title + right-aligned close icon + separator. |
| `section_label` | Micro, uppercase, tracked monospace `TEXT_DIM` section heading. |
| `track_frame` / `segmented_frame` | Recessed `BG_DEEP` track with 2 px `BORDER_STRONG` outline. |
| `card_frame` | `BG_CARD` block with 2 px ink outline and 4 px hard shadow. |

Reuse these instead of recreating buttons with inline fills/strokes. Widget states are defined
once in `theme::setup` and `theme::paint_brutal`: inactive → `BG_CARD` + 2 px ink outline + 3 px
hard shadow; hover → `BG_HOVER` + `ACCENT` outline + 4 px hard shadow; pressed → content shifts
`+2,+2` px (`theme::press_offset`) and shadow collapses to 0; active → `ACCENT` fill + `ON_ACCENT`
text/icon + ink outline; disabled → dim fill, `TEXT_FAINT` text, no shadow.

### Top bar & structure chooser

- Top bar, left to right: wordmark, study/exam switch, tool track (`Select, Knife, Fade, Isolate,
  Landmark`; exam allows Select + Knife while answering and during feedback, and only Select on the
  finished screen), then right-aligned language, more menu, inspector toggle and primary
  exam/back action.
- Left panel uses a two-pane taxonomy chooser in study mode:
  - **Pane 1** — system root buttons and, in Levels tab, the existing detail-level controls.
  - **Pane 2** — virtualized list of structures belonging to the active root system. Opens when a
    system is chosen, or automatically when selection comes from the viewport/search; clicking a
    row selects it and focuses the camera. Collapses automatically below ~220 px of remaining width.
  - **Search** replaces pane 1 with flat results (name + system subline); clearing search returns
    to the chooser. The Levels tab keeps its original layout, and the exam picker stays nested.

### Dialogs

- Header via `theme::dialog_header`; body top margin 8; footer separated by `separator`.
- Footer: secondary/cancel on the left, primary action on the right (or danger on the left for
  destructive actions such as `Delete landmark`).
- Escape closes; close `X` mirrors Cancel. Scroll long bodies with `ScrollArea::vertical`.
- Group content with `theme::section_label` and spacing/separation rather than nesting cards.
  One context block (e.g. landmark's structure card) is acceptable; cards inside cards are not.
- Never print raw URLs. Use a descriptive link (`View on Wikipedia`) with the URL in the tooltip.

### Viewport overlays

- Bottom-left: contextual tool strip (icon + tool name + short hint). Do not duplicate the tool
  name as a top-left badge.
- Bottom-right: orientation gizmo plus a compact track of undo/redo, camera, visibility and help
  actions. Undo/Redo are real buttons (not shortcut-only) and share the same enabled rule as the
  shortcuts, so they remain usable on touch/Android. Exclude overlay rects from picking and
  click-to-select.
- Hovered structure name chip appears near the cursor in **study mode only** (never in exams).
- Help (`?`) toggles a bilingual controls panel; Escape closes it.
- Scene resets (`Show all`, exam start/next/wrong-review) use `reset_scene`: all anatomy visible,
  helper overlays/fascia/reference nodes hidden, clean selection/hover/fade/isolate.
- Exam panel exposes a compact **Systems** list with whole-system eye toggles only (no
  per-structure rows) while answering and during feedback. The scene resets on the next question.
- Knife works in exam while answering and during answer feedback so the student can hide blocking
  structures and inspect the highlighted correct answer. Moving to the next question resets the
  scene and switches back to Select.

### Select highlight

- **Purpose:** make the selected structure unmistakably readable even when buried behind other
  anatomy (Minecraft-style glowing / x-ray), while keeping the normal cyan selection tint. There
  is **no separate highlight mode, button, or shortcut** — it is part of normal Select.
- **When it glows (`App::highlight_target` in `ui_viewport.rs`):**
  - **Study:** the selected structure automatically glows whenever the Select tool is active.
    Switching to Knife/Fade/Isolate/Landmark leaves only the plain cyan tint; clearing the
    selection or hiding the selected structure stops the glow and redraws the scene clean.
  - **Exam:** no glow while answering. In feedback after a structure question, the **correct
    answer** glows (including wrong answers and timeouts) so the student can see what they should
    have picked; their own pick keeps the plain cyan selection tint. Landmark questions do not
    glow.
- **Look:** cyan-white glow — white-hot outline core, cool cyan outer halo, and a faint
  see-through fill over the whole projected silhouette. Colors live in `anatomy-render`'s
  `post.wgsl` (`highlight_glow`), not in `theme.rs`; they must stay in the cyan-white family to
  harmonise with the selection tint.
- **Pulse:** smooth sine, ~1.2 s full cycle, dim phase still clearly visible (`theme`-free formula
  `highlight_pulse` in `ui_viewport.rs`). Repaint is requested at ~33 ms while a glow target is
  visible; otherwise the app returns to render-on-demand.
- **Rendering:** a depth-independent silhouette mask pass (`vs_mask`/`fs_mask` in `shaders.wgsl`,
  `R8Unorm` texture in `Target`) rasterises only the highlighted structure; the post pass samples
  it with `textureLoad` rings to build outline and halo. Scene changes (camera, visibility,
  selection, glow target on/off, size) rebuild the scene + mask; pulse-only frames rewrite globals
  and rerun only the post pass.

### Android / touch adaptation

- Android uses the same egui layout and theme tokens, with touch sizing switched on at compile
  time: tool buttons 36 px tall (compact 36 px), segment/tag/ghost/toggle controls 34–36 px,
  icon buttons at least 38 px, primary buttons 42 px, and the viewport action overlay 42 px
  targets. Desktop dimensions stay 26–34 px as before.
- Touch gestures in the viewport: one-finger drag orbits, two-finger drag pans, pinch zooms,
  tap selects / submits / drops a pin, double-tap focuses. The two-finger gesture suppresses the
  single-finger orbit and the wheel/zoom path so zoom is applied once. Mouse orbit/pan/zoom is
  unchanged on desktop.
- On Android viewports narrower than 760 logical px, the bottom-left tool hint strip is hidden
  (the 5-button overlay needs the room); the Help panel documents the touch controls instead.
- On Android portrait widths below 960 logical px, opening the Details panel hides the chooser
  column so the 3D view remains usable; closing Details restores it. `sys_max` reserves 344 px
  so the enlarged overlay and gizmo always fit.
- `Icon` rendering and corner radii are shared. Help copy on Android describes touch gestures
  rather than mouse/keyboard controls; desktop help keeps its keyboard shortcuts.
- Android `RustOnAnaActivity` (a `NativeActivity` subclass) hosts the same app via a separate cdylib; fullscreen is provided by the
  manifest theme. Back maps to Escape. The first launch copies the APK-bundled pack to private
  storage with progress, then starts the unchanged loader.
- Soft keyboard / IME: an off-screen `BridgeEditText` provides the real Android `InputConnection`;
  composing, commit and delete callbacks are mirrored into egui as IME events and the focused
  field's text/cursor is synced back into the editor. Backspacing during composition edits the
  shadow composing range, restarts input and swallows the restart echo so deleted characters are
  not resurrected. While a text field has focus the left panel width is locked so search results
  cannot expand it.

---

## Copy and bilingual rules

- Every user-facing string goes through `theme::tr(lang, en, vi)`; keep EN/VI parity and concise
  action-oriented labels.
- Product descriptor is **“3D anatomy atlas”** / **“Atlas giải phẫu 3D”**.
- Landmark kinds: **Study note** / **Exam spot**; exam setup and counts use the same terms.
- Depth levels: `Hidden, Overview, Simplified, Standard, Detailed, Full` (never `L0–L5` in UI).
- Errors name the problem and the recovery (e.g. pass `--pack <dir>` or set `RUSTONANA_PACK`).
- Use `·` for inline metadata separators and `→` only for a text flow, never as an icon.

---

## Checklist for UI changes

1. Use only `theme::*` tokens and helpers; no raw `Color32::from_rgb`, numeric radii, or one-off
   font sizes outside `theme.rs`.
2. Add new icons to `icons.rs` on the normalized 2x2 grid with the same stroke weight.
3. Keep `cargo check --workspace` warning-free and `cargo test --workspace` green.
4. Visually verify at **1600×900** and **1366×768**, plus a compact width (800×600): default,
   selected structure, search/results or empty state, filters, Levels, exam setup/running/finished,
   settings, landmark dialog, help panel.
5. Refresh `docs/screenshot.png` (1600×933, app client area) after visible changes.
