//! Visual theme, semantic tokens, fonts and shared widget helpers.
//!
//! Direction: dark-pastel neo-brutalism. Ink surfaces, square corners, thick
//! ink outlines, hard unblurred offset shadows, and pastel blocks for active
//! or selected states (ink text on top of pastel). Keep UI code on these tokens
//! instead of hard-coded colors or radii.

use anatomy_core::Lang;
use crate::icons::{self, Icon};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Layout, Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind, Style,
    TextStyle, Ui, Vec2, Visuals, pos2,
};
use std::sync::Arc;

// ---- palette: dark ink + pastel blocks -------------------------------------

/// Primary pastel block: lavender. Used for active/selected fills and the one
/// primary action per view.
pub const ACCENT: Color32 = Color32::from_rgb(195, 177, 225);
/// Pale lavender text accent for dark surfaces (never on a pastel fill).
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(226, 216, 245);
/// Deep muted lavender: text selection behind light text.
pub const ACCENT_DARK: Color32 = Color32::from_rgb(68, 58, 94);
/// Ink text/icons sitting on a pastel fill.
pub const ON_ACCENT: Color32 = Color32::from_rgb(11, 10, 16);

pub const TEXT: Color32 = Color32::from_rgb(241, 238, 232);
pub const TEXT_DIM: Color32 = Color32::from_rgb(183, 176, 198);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(140, 133, 160);

pub const BG_PANEL: Color32 = Color32::from_rgb(22, 21, 29);
pub const BG_DEEP: Color32 = Color32::from_rgb(13, 12, 18);
pub const BG_CARD: Color32 = Color32::from_rgb(33, 31, 44);
pub const BG_HOVER: Color32 = Color32::from_rgb(46, 42, 61);
/// Functional separators (1 px).
pub const BORDER: Color32 = Color32::from_rgb(74, 67, 99);
/// Hover / resting control outlines (2 px).
pub const BORDER_STRONG: Color32 = Color32::from_rgb(107, 99, 136);
/// Hard ink: thick outlines and hard offset shadows.
pub const OUTLINE: Color32 = Color32::from_rgb(6, 5, 9);

pub const OK_COLOR: Color32 = Color32::from_rgb(168, 216, 192);
pub const ERR_COLOR: Color32 = Color32::from_rgb(227, 168, 188);
pub const INFO_COLOR: Color32 = Color32::from_rgb(169, 199, 238);
pub const VARIANT_COLOR: Color32 = Color32::from_rgb(239, 224, 162);
/// Pastel focus/highlight: butter.
pub const FOCUS_COLOR: Color32 = Color32::from_rgb(239, 224, 162);

/// Danger button fill / border (pastel rose block with ink outline).
pub const ERR_BG: Color32 = Color32::from_rgb(227, 168, 188);
pub const ERR_BORDER: Color32 = OUTLINE;

// ---- viewport overlay tokens -----------------------------------------------

pub const OVERLAY_BG: Color32 = Color32::from_rgba_unmultiplied_const(16, 14, 22, 228);
pub const OVERLAY_SOFT: Color32 = Color32::from_rgba_unmultiplied_const(16, 14, 22, 150);
pub const OVERLAY_BORDER: Color32 =
    Color32::from_rgba_unmultiplied_const(195, 177, 225, 140);
pub const OVERLAY_SHADOW: Color32 =
    Color32::from_rgba_unmultiplied_const(6, 5, 9, 210);
pub const OVERLAY_RIM: Color32 =
    Color32::from_rgba_unmultiplied_const(241, 238, 232, 210);
pub const HELP_BG: Color32 = Color32::from_rgba_unmultiplied_const(18, 16, 24, 248);
pub const AXIS_X: Color32 = Color32::from_rgb(227, 168, 188);
pub const AXIS_Y: Color32 = Color32::from_rgb(168, 216, 192);
pub const AXIS_Z: Color32 = Color32::from_rgb(169, 199, 238);

// ---- shape & type scale ----------------------------------------------------

/// Square corners everywhere (neo-brutalism).
pub const RADIUS_SM: u8 = 0;
pub const RADIUS_MD: u8 = 0;
pub const RADIUS_LG: u8 = 0;

/// Thick outline width for controls, cards and panels.
pub const BORDER_W: f32 = 2.0;
/// Hard shadow offsets (blur 0).
pub const SHADOW_OFFSET: i8 = 4;
pub const SHADOW_SM: f32 = 2.0;

pub const FONT_MICRO: f32 = 11.0;
pub const FONT_META: f32 = 12.5;
pub const FONT_BODY: f32 = 14.0;
pub const FONT_TITLE: f32 = 18.0;
pub const FONT_DISPLAY: f32 = 22.0;
pub const FONT_HERO: f32 = 36.0;

const SEMIBOLD_FAMILY: &str = "semibold";
const DISPLAY_FAMILY: &str = "display";

pub fn tr(lang: Lang, en: &'static str, vi: &'static str) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Vi => vi,
    }
}

/// Custom family mapped to the semibold face (or the regular face if the
/// platform has no semibold cut). Use through `.family(theme::semibold_family())`.
pub fn semibold_family() -> FontFamily {
    FontFamily::Name(SEMIBOLD_FAMILY.into())
}

pub fn semibold_font(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}

/// Heavy display family (Segoe UI Black on Windows, bold fallback elsewhere).
pub fn display_family() -> FontFamily {
    FontFamily::Name(DISPLAY_FAMILY.into())
}

pub fn display_font(size: f32) -> FontId {
    FontId::new(size, display_family())
}

fn add_font(fonts: &mut FontDefinitions, name: &str, paths: &[&str]) -> bool {
    for path in paths {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
            return true;
        }
    }
    false
}

fn load_system_fonts(fonts: &mut FontDefinitions) {
    #[cfg(windows)]
    {
        add_font(fonts, "ui-regular", &[r"C:\Windows\Fonts\segoeui.ttf"]);
        add_font(
            fonts,
            "ui-semibold",
            &[r"C:\Windows\Fonts\seguisb.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
        );
        add_font(
            fonts,
            "ui-display",
            &[r"C:\Windows\Fonts\seguibl.ttf", r"C:\Windows\Fonts\ariblk.ttf"],
        );
        add_font(fonts, "ui-mono", &[r"C:\Windows\Fonts\consola.ttf"]);
    }
    #[cfg(not(windows))]
    {
        add_font(
            fonts,
            "ui-regular",
            &["/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"],
        );
        add_font(
            fonts,
            "ui-semibold",
            &[
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ],
        );
        add_font(
            fonts,
            "ui-display",
            &["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"],
        );
        add_font(
            fonts,
            "ui-mono",
            &["/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"],
        );
    }

    let default_proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut proportional = Vec::new();
    for name in ["ui-regular", "ui-semibold"] {
        if fonts.font_data.contains_key(name) {
            proportional.push(name.to_owned());
        }
    }
    for name in default_proportional {
        if !proportional.contains(&name) {
            proportional.push(name);
        }
    }
    fonts
        .families
        .insert(FontFamily::Proportional, proportional.clone());

    let mut semibold = Vec::new();
    for name in ["ui-semibold", "ui-regular"] {
        if fonts.font_data.contains_key(name) {
            semibold.push(name.to_owned());
        }
    }
    for name in &proportional {
        if !semibold.contains(name) {
            semibold.push(name.clone());
        }
    }
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD_FAMILY.into()), semibold);

    let mut display = Vec::new();
    for name in ["ui-display", "ui-semibold", "ui-regular"] {
        if fonts.font_data.contains_key(name) {
            display.push(name.to_owned());
        }
    }
    for name in &proportional {
        if !display.contains(name) {
            display.push(name.clone());
        }
    }
    fonts
        .families
        .insert(FontFamily::Name(DISPLAY_FAMILY.into()), display);

    let default_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut mono = Vec::new();
    if fonts.font_data.contains_key("ui-mono") {
        mono.push("ui-mono".to_owned());
    }
    for name in default_mono {
        if !mono.contains(&name) {
            mono.push(name);
        }
    }
    fonts.families.insert(FontFamily::Monospace, mono);
}

/// Hard (unblurred) offset shadow used on cards, modals and painted controls.
pub fn hard_shadow(dx: i8, dy: i8) -> egui::epaint::Shadow {
    egui::epaint::Shadow {
        offset: [dx, dy],
        blur: 0,
        spread: 0,
        color: OUTLINE,
    }
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    load_system_fonts(&mut fonts);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);

    let touch = cfg!(target_os = "android");
    let spacing = egui::style::Spacing {
        item_spacing: Vec2::new(10.0, 7.0),
        button_padding: if touch {
            Vec2::new(10.0, 8.0)
        } else {
            Vec2::new(12.0, 6.0)
        },
        interact_size: if touch {
            Vec2::new(44.0, 40.0)
        } else {
            Vec2::new(38.0, 30.0)
        },
        indent: 16.0,
        window_margin: Margin::same(16),
        combo_width: 130.0,
        ..Default::default()
    };

    let mut v = Visuals::dark();
    v.panel_fill = BG_PANEL;
    v.window_fill = BG_PANEL;
    v.window_stroke = Stroke::new(BORDER_W, OUTLINE);
    v.window_corner_radius = CornerRadius::same(RADIUS_LG);
    v.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    v.window_shadow = hard_shadow(SHADOW_OFFSET, SHADOW_OFFSET);
    v.popup_shadow = hard_shadow(SHADOW_OFFSET, SHADOW_OFFSET);
    v.extreme_bg_color = BG_DEEP;
    v.faint_bg_color = BG_CARD;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = INFO_COLOR;
    v.warn_fg_color = FOCUS_COLOR;
    v.error_fg_color = ERR_COLOR;
    v.selection.bg_fill = ACCENT_DARK;
    v.selection.stroke = Stroke::new(1.0, ACCENT);

    let rr = CornerRadius::same(RADIUS_SM);
    let base = egui::style::WidgetVisuals {
        bg_fill: BG_CARD,
        weak_bg_fill: BG_CARD,
        bg_stroke: Stroke::new(BORDER_W, OUTLINE),
        corner_radius: rr,
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    v.widgets.noninteractive = egui::style::WidgetVisuals {
        bg_fill: BG_PANEL,
        weak_bg_fill: BG_PANEL,
        bg_stroke: Stroke::new(1.0, BORDER),
        corner_radius: rr,
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    v.widgets.inactive = base;
    v.widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: BG_HOVER,
        weak_bg_fill: BG_HOVER,
        bg_stroke: Stroke::new(BORDER_W, ACCENT),
        fg_stroke: Stroke::new(1.5, TEXT),
        expansion: 0.0,
        ..base
    };
    v.widgets.active = egui::style::WidgetVisuals {
        bg_fill: ACCENT,
        weak_bg_fill: ACCENT,
        bg_stroke: Stroke::new(BORDER_W, OUTLINE),
        fg_stroke: Stroke::new(1.5, ON_ACCENT),
        expansion: 0.0,
        ..base
    };
    v.widgets.open = egui::style::WidgetVisuals {
        bg_fill: BG_HOVER,
        weak_bg_fill: BG_HOVER,
        bg_stroke: Stroke::new(BORDER_W, ACCENT),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
        ..base
    };

    let style = Style {
        text_styles: [
            (TextStyle::Heading, display_font(FONT_TITLE)),
            (
                TextStyle::Body,
                FontId::new(FONT_BODY, FontFamily::Proportional),
            ),
            (TextStyle::Button, semibold_font(FONT_BODY)),
            (
                TextStyle::Small,
                FontId::new(FONT_MICRO, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(12.5, FontFamily::Monospace),
            ),
        ]
        .into(),
        spacing,
        visuals: v,
        ..Default::default()
    };

    ctx.all_styles_mut(|s| *s = style.clone());
}

/// Panel frame with ink fill, thick ink outline and comfortable inner margins.
pub fn panel_frame(style: &Style) -> egui::Frame {
    egui::Frame::side_top_panel(style)
        .fill(BG_PANEL)
        .stroke(Stroke::new(BORDER_W, OUTLINE))
        .inner_margin(Margin::symmetric(14, 10))
}

/// Raised card / callout block: ink outline, hard shadow, square corners.
pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(BORDER_W, OUTLINE))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .shadow(hard_shadow(4, 4))
        .inner_margin(Margin::same(12))
}

/// Recessed track behind segmented controls and tool groups.
pub fn track_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_DEEP)
        .stroke(Stroke::new(BORDER_W, BORDER_STRONG))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::same(3))
}

/// Shared dialog header: bold display title on the left, close button on the
/// right, then a separator. Returns `true` when the close button was clicked.
pub fn dialog_header(ui: &mut Ui, title: &str, close_hint: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(FONT_TITLE)
                .strong()
                .family(display_family())
                .color(TEXT),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, Icon::Close, 26.0, TEXT_DIM, false, true)
                .on_hover_text(close_hint)
                .clicked()
            {
                close = true;
            }
        });
    });
    ui.add_space(2.0);
    ui.separator();
    ui.add_space(8.0);
    close
}

/// Tracked uppercase monospace section label used inside dialogs and panels.
pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(FONT_MICRO)
            .strong()
            .family(FontFamily::Monospace)
            .color(TEXT_DIM)
            .extra_letter_spacing(1.2),
    );
}

/// Recessed track behind a compact segmented choice.
pub fn segmented_frame() -> egui::Frame {
    track_frame()
}

/// RGBA helper for overlays drawn with the egui painter.
pub fn color_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Content offset for the tactile "press pushes the block down" effect.
pub fn press_offset(resp: &Response, enabled: bool) -> Vec2 {
    if enabled && resp.is_pointer_button_down_on() {
        Vec2::new(2.0, 2.0)
    } else {
        Vec2::ZERO
    }
}

/// Paint a square neo-brutalist block behind an allocated rect.
///
/// Rest: card fill + ink outline + 3 px hard shadow. Hover: hover fill +
/// lavender outline + 4 px hard shadow. Pressed: hover fill + lavender
/// outline, no shadow (the content shifts via [`press_offset`]). Active:
/// lavender fill + ink outline + 3 px hard shadow. Disabled: dim outline,
/// no shadow.
pub fn paint_brutal(
    ui: &Ui,
    rect: Rect,
    resp: &Response,
    active: bool,
    enabled: bool,
    radius: u8,
) {
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let painter = ui.painter();
    let rr = CornerRadius::same(radius);
    let shadow = if !enabled || pressed {
        0.0
    } else if hovered {
        4.0
    } else {
        3.0
    };
    if shadow > 0.0 {
        painter.rect_filled(rect.translate(Vec2::splat(shadow)), rr, OUTLINE);
    }
    let (fill, stroke) = if !enabled {
        (BG_CARD, BORDER)
    } else if active {
        (ACCENT, OUTLINE)
    } else if hovered || pressed {
        (BG_HOVER, ACCENT)
    } else {
        (BG_CARD, OUTLINE)
    };
    painter.rect_filled(rect, rr, fill);
    painter.rect_stroke(rect, rr, Stroke::new(BORDER_W, stroke), StrokeKind::Inside);
}

/// Lay out a single line of text truncated with an ellipsis to `max_w`.
pub fn trunc_galley(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_w: f32,
) -> Arc<egui::Galley> {
    use egui::text::{LayoutJob, TextFormat, TextWrapping};
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = TextWrapping {
        max_width: max_w.max(8.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

// ---- shared controls -------------------------------------------------------

/// The single filled pastel button, reserved for the primary action of a view.
pub fn primary_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    let touch = cfg!(target_os = "android");
    egui::Button::new(text)
        .fill(ACCENT)
        .stroke(Stroke::new(BORDER_W, OUTLINE))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .min_size(Vec2::new(0.0, if touch { 42.0 } else { 34.0 }))
}

/// Destructive pastel rose block with ink outline.
pub fn danger_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    let touch = cfg!(target_os = "android");
    egui::Button::new(text)
        .fill(ERR_BG)
        .stroke(Stroke::new(BORDER_W, ERR_BORDER))
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .min_size(Vec2::new(0.0, if touch { 38.0 } else { 32.0 }))
}

/// Square icon-only button: transparent at rest, outlined on hover, pastel
/// lavender block with ink icon and hard shadow when active.
/// `size` is the click target; the painted icon sits inside it with padding.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    size: f32,
    tint: Color32,
    active: bool,
    enabled: bool,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let size = if cfg!(target_os = "android") {
        size.max(38.0)
    } else {
        size
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let hovered = enabled && resp.hovered();
    let painter = ui.painter();
    let rr = CornerRadius::same(RADIUS_SM);
    if active {
        painter.rect_filled(rect.translate(Vec2::splat(SHADOW_SM)), rr, OUTLINE);
        painter.rect_filled(rect, rr, ACCENT);
        painter.rect_stroke(rect, rr, Stroke::new(BORDER_W, OUTLINE), StrokeKind::Inside);
    } else if hovered {
        painter.rect_filled(rect, rr, BG_HOVER);
        painter.rect_stroke(
            rect,
            rr,
            Stroke::new(BORDER_W, BORDER_STRONG),
            StrokeKind::Inside,
        );
    }
    let color = if !enabled {
        TEXT_FAINT
    } else if active {
        ON_ACCENT
    } else if hovered {
        TEXT
    } else {
        tint
    };
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat((size * 0.62).max(10.0)));
    icons::draw(painter, icon_rect, icon, color);
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Toolbar button with a painted icon and an optional text label. Drawn for a
/// segmented track: transparent at rest, outlined cap on hover, pastel block
/// with ink icon/label and a hard shadow when active.
pub fn tool_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    active: bool,
    enabled: bool,
    compact: bool,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let font = semibold_font(FONT_BODY);
    let text_width = if compact {
        0.0
    } else {
        ui.painter().layout_no_wrap(label.to_owned(), font.clone(), TEXT).size().x
    };
    let touch = cfg!(target_os = "android");
    let icon_size = if touch { 17.0 } else { 15.0 };
    let gap = 6.0;
    let height = if touch { 36.0 } else { 28.0 };
    let width = if compact {
        if touch { 36.0 } else { 32.0 }
    } else {
        (if touch { 12.0 } else { 14.0 } + icon_size + gap + text_width + 14.0).max(58.0)
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    paint_brutal(ui, rect, &resp, active, enabled, RADIUS_SM);
    let hovered = enabled && resp.hovered();
    let fg = if !enabled {
        TEXT_FAINT
    } else if active {
        ON_ACCENT
    } else if hovered {
        TEXT
    } else {
        TEXT_DIM
    };
    let content = rect.translate(press_offset(&resp, enabled));
    let painter = ui.painter();
    let text_galley = if compact {
        None
    } else {
        Some(painter.layout_no_wrap(label.to_owned(), font, fg))
    };
    let content_w = match &text_galley {
        Some(galley) => icon_size + gap + galley.size().x,
        None => icon_size,
    };
    let start_x = content.center().x - content_w * 0.5;
    let icon_rect = Rect::from_center_size(
        pos2(start_x + icon_size * 0.5, content.center().y),
        Vec2::splat(icon_size),
    );
    icons::draw(painter, icon_rect, icon, fg);
    if let Some(galley) = text_galley {
        painter.galley(
            pos2(start_x + icon_size + gap, content.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
    }
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Compact segmented-control tab (e.g. Tree / Levels): active tab is a pastel
/// lavender block with ink text and a hard shadow.
pub fn segment_button(ui: &mut egui::Ui, label: &str, active: bool, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let font = semibold_font(FONT_META);
    let measure = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let width = (measure.size().x + 24.0).max(48.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let touch = cfg!(target_os = "android");
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width, if touch { 34.0 } else { 26.0 }),
        sense,
    );
    paint_brutal(ui, rect, &resp, active, enabled, RADIUS_SM);
    let hovered = enabled && resp.hovered();
    let fg = if !enabled {
        TEXT_FAINT
    } else if active {
        ON_ACCENT
    } else if hovered {
        TEXT
    } else {
        TEXT_DIM
    };
    let content = rect.translate(press_offset(&resp, enabled));
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    painter.galley(
        pos2(
            content.center().x - galley.size().x * 0.5,
            content.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Text + optional leading icon block button (e.g. Filters, language). Resting
/// chrome is a real outlined block with a hard shadow; active is lavender.
pub fn ghost_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let font = semibold_font(FONT_META);
    let measure = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let icon_size = 13.0;
    let gap = 5.0;
    let icon_w = if icon.is_some() { icon_size + gap } else { 0.0 };
    let width = measure.size().x + icon_w + 20.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width, if cfg!(target_os = "android") { 36.0 } else { 28.0 }),
        sense,
    );
    paint_brutal(ui, rect, &resp, active, enabled, RADIUS_SM);
    let hovered = enabled && resp.hovered();
    let fg = if !enabled {
        TEXT_FAINT
    } else if active {
        ON_ACCENT
    } else if hovered {
        TEXT
    } else {
        TEXT_DIM
    };
    let content = rect.translate(press_offset(&resp, enabled));
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    let mut x = content.center().x - (galley.size().x + icon_w) * 0.5;
    if let Some(icon) = icon {
        let ir = Rect::from_center_size(
            pos2(x + icon_size * 0.5, content.center().y),
            Vec2::splat(icon_size),
        );
        icons::draw(painter, ir, icon, fg);
        x += icon_w;
    }
    painter.galley(
        pos2(x, content.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Compact icon + label toggle used for inspector actions and filter chips.
pub fn toggle_button(ui: &mut egui::Ui, icon: Icon, label: &str, active: bool) -> Response {
    let font = semibold_font(FONT_META);
    let measure = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let icon_size = 13.0;
    let gap = 5.0;
    let width = measure.size().x + icon_size + gap + 20.0;
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width, if cfg!(target_os = "android") { 36.0 } else { 28.0 }),
        Sense::click(),
    );
    paint_brutal(ui, rect, &resp, active, true, RADIUS_SM);
    let hovered = resp.hovered();
    let fg = if active { ON_ACCENT } else { TEXT };
    let content = rect.translate(press_offset(&resp, true));
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    let x = content.center().x - (icon_size + gap + galley.size().x) * 0.5;
    let ir = Rect::from_center_size(
        pos2(x + icon_size * 0.5, content.center().y),
        Vec2::splat(icon_size),
    );
    icons::draw(painter, ir, icon, fg);
    painter.galley(
        pos2(x + icon_size + gap, content.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Small non-interactive tag label: square, 2 px ink outline.
pub fn tag(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(BORDER_W, OUTLINE))
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(FONT_MICRO).color(color));
        });
}

/// Small clickable tag with an optional leading icon (e.g. landmark chips).
pub fn tag_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    color: Color32,
) -> Response {
    let font = FontId::new(FONT_META, FontFamily::Proportional);
    let measure = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), color);
    let icon_size = 11.0;
    let icon_gap = 5.0;
    let icon_w = if icon.is_some() {
        icon_size + icon_gap
    } else {
        0.0
    };
    let width = measure.size().x + icon_w + 18.0;
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width, if cfg!(target_os = "android") { 34.0 } else { 26.0 }),
        Sense::click(),
    );
    paint_brutal(ui, rect, &resp, false, true, RADIUS_SM);
    let hovered = resp.hovered();
    let content = rect.translate(press_offset(&resp, true));
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_owned(), font, color);
    let mut x = content.min.x + 9.0;
    if let Some(icon) = icon {
        let ir = Rect::from_center_size(
            pos2(x + icon_size * 0.5, content.center().y),
            Vec2::splat(icon_size),
        );
        icons::draw(painter, ir, icon, color);
        x += icon_w;
    }
    painter.galley(
        pos2(x, content.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}
