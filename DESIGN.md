# RustOnAna Design System

**Direction: quiet clinical instrument.** The anatomy specimen is the hero; the chrome recedes.
Surfaces are cool graphite, text is neutral bone-white, and one teal accent behaves like a single
lit signal. Every token lives in `crates/anatomy-app/src/theme.rs`; every icon is painted by
`crates/anatomy-app/src/icons.rs`.

Read this before changing UI code. If a new visual need is not covered here, extend the tokens
and helpers instead of adding one-off colors or sizes.

---

## Palette (semantic tokens)

### Surfaces

| Token | Hex / value | Use |
|---|---|---|
| `BG_DEEP` | `#0A0D10` | 3D viewport, recessed tracks, TextEdit interiors |
| `BG_PANEL` | `#101418` | Side panels, top bar, modal surface |
| `BG_CARD` | `#171C22` | Raised controls, context blocks, tags, filtered sections |
| `BG_HOVER` | `#202832` | Hover fill for rows, buttons, menus |
| `BORDER` | `#26303A` | Functional separators and resting control outlines |
| `BORDER_STRONG` | `#34414E` | Hover outlines, help/chip borders, emphasized boxes |

### Text

| Token | Hex | Use |
|---|---|---|
| `TEXT` | `#E6EDF2` | Primary labels, titles, values |
| `TEXT_DIM` | `#93A1AD` | Secondary copy, descriptions, metadata |
| `TEXT_FAINT` | `#707C88` | Counts, placeholder copy, disabled state |

### Accent and semantics

| Token | Hex | Meaning |
|---|---|---|
| `ACCENT` | `#4CC9C0` | Primary action fill, active indicators, focus |
| `ACCENT_SOFT` | `#A6E8E2` | Text on dark accent surfaces, matched search term, selected title |
| `ACCENT_DARK` | `#10302E` | Active tool/tab fill, selected row, selected toggle |
| `ON_ACCENT` | `#051D1C` | Text/icons sitting on an `ACCENT` fill |
| `INFO_COLOR` | `#77A9D6` | System tags, Wikipedia link, informational timer fill |
| `VARIANT_COLOR` | `#A0ACD6` | Variant structure labels/tags |
| `OK_COLOR` | `#5ECF9E` | Correct answer, success feedback |
| `ERR_COLOR` | `#F07878` | Incorrect answer, danger text |
| `ERR_BG` / `ERR_BORDER` | `#2E181C` / `#78323A` | Danger button fill/border |

Viewport overlays are separate tokens: `OVERLAY_BG` (`rgba(8,12,16,195)`), `OVERLAY_SOFT`,
`OVERLAY_BORDER`, `OVERLAY_SHADOW`, `OVERLAY_RIM`, and `HELP_BG` (`rgba(12,17,22,242)`).
Axis colors: `AXIS_X #E07A7A`, `AXIS_Y #6FCF97`, `AXIS_Z #6AA9E0`.

### Accent is signal only

Use `ACCENT` / `ACCENT_DARK` / `ACCENT_SOFT` for:

- the one primary action in a view (`theme::primary_button`),
- active tool, active tab, selected row/toggle,
- focus and matched search text,
- selected structure highlight in the 3D scene.

Do **not** use the accent for brand text, section headings, tree root labels, note headings,
language toggles, or decorative borders. Those use neutral text/surfaces. Keep `OK_COLOR` and
`ERR_COLOR` for outcomes only; never use them as decoration.

---

## Typography

System faces: Segoe UI regular + semibold on Windows (DejaVu Sans fallback on Linux).
Semibold is a real custom font family, exposed through `theme::semibold_family()` /
`theme::semibold_font()`. `RichText::strong()` alone only strengthens color in egui, so headings,
titles, buttons, and labels that need weight must call `.strong().family(theme::semibold_family())`.

| Token | Size | Use |
|---|---|---|
| `FONT_MICRO` | 11 px | Metadata, counts, section labels, tags, captions (minimum size) |
| `FONT_META` | 12 px | Secondary copy, descriptions, compact buttons |
| `FONT_BODY` | 13.5 px | Body copy, standard controls, dialog text, primary buttons |
| `FONT_TITLE` | 17 px | Panel/dialog titles, selected structure title |
| `FONT_DISPLAY` | 21 px | Question prompt, score/hero emphasis |
| `FONT_HERO` | 32 px | Splash and result percentage only |

Use `FontFamily::Monospace` only for data: tree counts, coordinates, tabular numbers. Never use
Unicode/emoji glyphs as icons; add a painted icon to `icons.rs` instead.

---

## Shape, spacing, motion

- Radii: `RADIUS_SM = 4`, `RADIUS_MD = 6`, `RADIUS_LG = 8`. Controls use 4–6 px; modals/tracks 6–8 px.
  Avoid rounded pill shapes except true status tags; avoid new radii.
- Spacing rhythm: 2, 4, 6, 8, 10, 12, 16, 24 px. Panels use inner margin `12` horizontal,
  `10` vertical; top bar `12` horizontal, `8` vertical.
- Comfortable control heights: 24 px compact chips, 28 px icon/toggle/tool buttons, 32 px primary
  buttons, 28 px tree rows.
- No decorative gradients, glow, glass, or animated chrome. The scene is the only visual effect.

---

## Shared components (`theme.rs`)

| Helper | Pattern |
|---|---|
| `primary_button` | Filled `ACCENT`, `ON_ACCENT` text, `RADIUS_MD`, min height 32. One per view. |
| `danger_button` | `ERR_BG` fill, `ERR_BORDER` stroke, `ERR_COLOR` label. |
| `icon_button` | Square click target; transparent at rest, `BG_HOVER` hover, `ACCENT_DARK` active. |
| `tool_button` | Icon + optional label inside a recessed `segmented_frame` track. |
| `segment_button` | Text-only tab/choice inside a track. |
| `ghost_button` | Text + optional icon, no resting chrome. |
| `toggle_button` | Compact icon + label state toggle (`BG_CARD` → `ACCENT_DARK`). |
| `tag` / `tag_button` | Small non-interactive/clickable label with `FONT_MICRO`. |
| `dialog_header` | Dialog title + right-aligned close icon + separator. |
| `section_label` | Micro, tracked, semibold `TEXT_DIM` section heading. |
| `segmented_frame` | Recessed track frame used around segment/tool groups. |

Reuse these instead of recreating buttons with inline fills/strokes. Widget states are defined
once in `theme::setup`: inactive → `BG_CARD/BORDER`; hover → `BG_HOVER/BORDER_STRONG/TEXT`;
active → `ACCENT_DARK/ACCENT/ACCENT_SOFT`; disabled → `TEXT_FAINT`.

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
- Bottom-right: orientation gizmo plus a compact track of camera/visibility/help actions.
  Exclude overlay rects from picking and click-to-select.
- Hovered structure name chip appears near the cursor in **study mode only** (never in exams).
- Help (`?`) toggles a bilingual controls panel; Escape closes it.
- Scene resets (`Show all`, exam start/next/wrong-review) use `reset_scene`: all anatomy visible,
  helper overlays/fascia/reference nodes hidden, clean selection/hover/fade/isolate.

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
