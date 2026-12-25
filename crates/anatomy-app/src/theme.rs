//! Visual theme, semantic tokens, fonts and shared widget helpers.
//!
//! Phase 1 foundation: cool graphite surfaces, one restrained cyan/teal accent
//! reserved for primary actions, active tools, selection and focus, plus a
//! consistent type scale and painted icon buttons. Keep UI code on these tokens
//! instead of hard-coded colors or radii.

use anatomy_core::Lang;
use crate::icons::{self, Icon};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily,
    FontId, Layout, Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind, Style,
    TextStyle, Ui, Vec2, Visuals, pos2,
};
use std::sync::Arc;

// ---- palette: cool clinical graphite ---------------------------------------

pub const ACCENT: Color32 = Color32::from_rgb(76, 201, 192);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(166, 232, 226);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(16, 48, 46);
pub const ON_ACCENT: Color32 = Color32::from_rgb(5, 29, 28);

pub const TEXT: Color32 = Color32::from_rgb(230, 237, 242);
pub const TEXT_DIM: Color32 = Color32::from_rgb(147, 161, 173);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(112, 124, 136);

pub const BG_PANEL: Color32 = Color32::from_rgb(16, 20, 24);
pub const BG_DEEP: Color32 = Color32::from_rgb(10, 13, 16);
pub const BG_CARD: Color32 = Color32::from_rgb(23, 28, 34);
pub const BG_HOVER: Color32 = Color32::from_rgb(32, 40, 50);
pub const BORDER: Color32 = Color32::from_rgb(38, 48, 58);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(52, 65, 78);

pub const OK_COLOR: Color32 = Color32::from_rgb(94, 207, 158);
pub const ERR_COLOR: Color32 = Color32::from_rgb(240, 120, 120);
pub const INFO_COLOR: Color32 = Color32::from_rgb(119, 169, 214);
pub const VARIANT_COLOR: Color32 = Color32::from_rgb(160, 172, 214);

pub const ERR_BG: Color32 = Color32::from_rgb(46, 24, 28);
pub const ERR_BORDER: Color32 = Color32::from_rgb(120, 50, 58);

// ---- viewport overlay tokens -----------------------------------------------

pub const OVERLAY_BG: Color32 = Color32::from_rgba_unmultiplied_const(8, 12, 16, 195);
pub const OVERLAY_SOFT: Color32 = Color32::from_rgba_unmultiplied_const(8, 12, 16, 130);
pub const OVERLAY_BORDER: Color32 =
    Color32::from_rgba_unmultiplied_const(255, 255, 255, 22);
pub const OVERLAY_SHADOW: Color32 =
    Color32::from_rgba_unmultiplied_const(2, 5, 7, 190);
pub const OVERLAY_RIM: Color32 =
    Color32::from_rgba_unmultiplied_const(255, 255, 255, 210);
pub const HELP_BG: Color32 = Color32::from_rgba_unmultiplied_const(12, 17, 22, 242);
pub const AXIS_X: Color32 = Color32::from_rgb(224, 122, 122);
pub const AXIS_Y: Color32 = Color32::from_rgb(111, 207, 151);
pub const AXIS_Z: Color32 = Color32::from_rgb(106, 169, 224);

// ---- shape & type scale ----------------------------------------------------

pub const RADIUS_SM: u8 = 4;
pub const RADIUS_MD: u8 = 6;
pub const RADIUS_LG: u8 = 8;

pub const FONT_MICRO: f32 = 11.0;
pub const FONT_META: f32 = 12.0;
pub const FONT_BODY: f32 = 13.5;
pub const FONT_TITLE: f32 = 17.0;
pub const FONT_DISPLAY: f32 = 21.0;
pub const FONT_HERO: f32 = 32.0;

const SEMIBOLD_FAMILY: &str = "semibold";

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

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    load_system_fonts(&mut fonts);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);

    let spacing = egui::style::Spacing {
        item_spacing: Vec2::new(8.0, 6.0),
        button_padding: Vec2::new(10.0, 5.0),
        interact_size: Vec2::new(36.0, 28.0),
        indent: 16.0,
        window_margin: Margin::same(14),
        combo_width: 130.0,
        ..Default::default()
    };

    let mut v = Visuals::dark();
    v.panel_fill = BG_PANEL;
    v.window_fill = BG_PANEL;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(RADIUS_LG);
    v.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    v.extreme_bg_color = BG_DEEP;
    v.faint_bg_color = BG_CARD;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = INFO_COLOR;
    v.warn_fg_color = ACCENT;
    v.error_fg_color = ERR_COLOR;
    v.selection.bg_fill = ACCENT_DARK;
    v.selection.stroke = Stroke::new(1.0, ACCENT);

    let base = egui::style::WidgetVisuals {
        bg_fill: BG_CARD,
        weak_bg_fill: BG_CARD,
        bg_stroke: Stroke::new(1.0, BORDER),
        corner_radius: CornerRadius::same(RADIUS_SM),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    v.widgets.noninteractive = egui::style::WidgetVisuals {
        bg_fill: BG_PANEL,
        weak_bg_fill: BG_PANEL,
        bg_stroke: Stroke::new(1.0, BORDER),
        corner_radius: CornerRadius::same(RADIUS_SM),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    v.widgets.inactive = base;
    v.widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: BG_HOVER,
        weak_bg_fill: BG_HOVER,
        bg_stroke: Stroke::new(1.0, BORDER_STRONG),
        fg_stroke: Stroke::new(1.0, TEXT),
        ..base
    };
    v.widgets.active = egui::style::WidgetVisuals {
        bg_fill: ACCENT_DARK,
        weak_bg_fill: ACCENT_DARK,
        bg_stroke: Stroke::new(1.0, ACCENT),
        fg_stroke: Stroke::new(1.0, ACCENT_SOFT),
        ..base
    };
    v.widgets.open = egui::style::WidgetVisuals {
        bg_fill: BG_HOVER,
        weak_bg_fill: BG_HOVER,
        bg_stroke: Stroke::new(1.0, BORDER_STRONG),
        ..base
    };

    let style = Style {
        text_styles: [
            (TextStyle::Heading, semibold_font(FONT_TITLE)),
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
                FontId::new(12.0, FontFamily::Monospace),
            ),
        ]
        .into(),
        spacing,
        visuals: v,
        ..Default::default()
    };

    ctx.all_styles_mut(|s| *s = style.clone());
}

/// Panel frame with panel fill, border and comfortable inner margins.
pub fn panel_frame(style: &Style) -> egui::Frame {
    egui::Frame::side_top_panel(style)
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(Margin::symmetric(12, 10))
}

/// Shared dialog header: title on the left, close button on the right, then a
/// separator. Returns `true` when the close button was clicked.
pub fn dialog_header(ui: &mut Ui, title: &str, close_hint: &str) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(FONT_TITLE)
                .strong()
                .family(semibold_family())
                .color(TEXT),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, Icon::Close, 24.0, TEXT_DIM, false, true)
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

/// Small tracked section label used inside dialogs and panels.
pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(FONT_MICRO)
            .strong()
            .family(semibold_family())
            .color(TEXT_DIM)
            .extra_letter_spacing(0.6),
    );
}

/// Recessed track behind a compact segmented choice.
pub fn segmented_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_DEEP)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::same(3))
}

/// RGBA helper for overlays drawn with the egui painter.
pub fn color_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

// ---- shared controls -------------------------------------------------------

/// The single filled accent button, reserved for the primary action of a view.
pub fn primary_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .min_size(Vec2::new(0.0, 32.0))
}

/// Destructive outline button on a quiet danger surface.
pub fn danger_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(ERR_BG)
        .stroke(Stroke::new(1.0, ERR_BORDER))
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .min_size(Vec2::new(0.0, 30.0))
}

/// Square icon-only button with a quiet hover surface and accent active state.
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
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let hovered = enabled && resp.hovered();
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), ACCENT_DARK);
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS_SM),
            Stroke::new(1.0, ACCENT),
            StrokeKind::Inside,
        );
    } else if hovered {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), BG_HOVER);
    }
    let color = if !enabled {
        TEXT_FAINT
    } else if active {
        ACCENT_SOFT
    } else if hovered {
        TEXT
    } else {
        tint
    };
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat((size * 0.64).max(10.0)));
    icons::draw(painter, icon_rect, icon, color);
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Toolbar button with a painted icon and an optional text label. Drawn for a
/// segmented track: transparent at rest, hovered cap, accent-tinted active cap.
pub fn tool_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    active: bool,
    enabled: bool,
    compact: bool,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let text_galley = if compact {
        None
    } else {
        Some(ui.painter().layout_no_wrap(
            label.to_owned(),
            semibold_font(FONT_BODY),
            TEXT,
        ))
    };
    let icon_size = 15.0;
    let gap = 6.0;
    let width = if let Some(galley) = &text_galley {
        (10.0 + icon_size + gap + galley.size().x + 10.0).max(54.0)
    } else {
        30.0
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), sense);
    let hovered = enabled && resp.hovered();
    let (fill, fg) = if active {
        (ACCENT_DARK, ACCENT_SOFT)
    } else if !enabled {
        (Color32::TRANSPARENT, TEXT_FAINT)
    } else if hovered {
        (BG_HOVER, TEXT)
    } else {
        (Color32::TRANSPARENT, TEXT_DIM)
    };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), fill);
    }
    let content_w = match &text_galley {
        Some(galley) => icon_size + gap + galley.size().x,
        None => icon_size,
    };
    let start_x = rect.center().x - content_w * 0.5;
    let icon_rect = Rect::from_center_size(
        pos2(start_x + icon_size * 0.5, rect.center().y),
        Vec2::splat(icon_size),
    );
    icons::draw(painter, icon_rect, icon, fg);
    if let Some(galley) = text_galley {
        painter.galley(
            pos2(start_x + icon_size + gap, rect.center().y - galley.size().y * 0.5),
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

/// Compact segmented-control tab (e.g. Tree / Levels).
pub fn segment_button(ui: &mut egui::Ui, label: &str, active: bool, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        semibold_font(FONT_META),
        TEXT,
    );
    let width = (galley.size().x + 20.0).max(44.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), sense);
    let hovered = enabled && resp.hovered();
    let (fill, fg) = if active {
        (ACCENT_DARK, ACCENT_SOFT)
    } else if !enabled {
        (Color32::TRANSPARENT, TEXT_FAINT)
    } else if hovered {
        (BG_HOVER, TEXT)
    } else {
        (Color32::TRANSPARENT, TEXT_DIM)
    };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), fill);
    }
    painter.galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Text + optional leading icon button with no resting chrome.
pub fn ghost_button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        semibold_font(FONT_META),
        TEXT,
    );
    let icon_size = 13.0;
    let gap = 5.0;
    let icon_w = if icon.is_some() { icon_size + gap } else { 0.0 };
    let width = galley.size().x + icon_w + 16.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), sense);
    let hovered = enabled && resp.hovered();
    let (fill, fg) = if active {
        (ACCENT_DARK, ACCENT_SOFT)
    } else if hovered {
        (BG_HOVER, TEXT)
    } else {
        (Color32::TRANSPARENT, if enabled { TEXT_DIM } else { TEXT_FAINT })
    };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(RADIUS_SM), fill);
    }
    let mut x = rect.center().x - (galley.size().x + icon_w) * 0.5;
    if let Some(icon) = icon {
        let ir = Rect::from_center_size(
            pos2(x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        icons::draw(painter, ir, icon, fg);
        x += icon_w;
    }
    painter.galley(
        pos2(x, rect.center().y - galley.size().y * 0.5),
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
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        semibold_font(FONT_META),
        TEXT,
    );
    let icon_size = 13.0;
    let gap = 5.0;
    let width = galley.size().x + icon_size + gap + 18.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    let hovered = resp.hovered();
    let fg = if active { ACCENT_SOFT } else { TEXT };
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(RADIUS_SM),
        if active {
            ACCENT_DARK
        } else if hovered {
            BG_HOVER
        } else {
            BG_CARD
        },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_SM),
        Stroke::new(
            1.0,
            if active {
                ACCENT
            } else if hovered {
                BORDER_STRONG
            } else {
                BORDER
            },
        ),
        StrokeKind::Inside,
    );
    let x = rect.center().x - (icon_size + gap + galley.size().x) * 0.5;
    let ir = Rect::from_center_size(
        pos2(x + icon_size * 0.5, rect.center().y),
        Vec2::splat(icon_size),
    );
    icons::draw(painter, ir, icon, fg);
    painter.galley(
        pos2(x + icon_size + gap, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Small non-interactive tag label.
pub fn tag(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .inner_margin(Margin::symmetric(6, 2))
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
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        FontId::new(FONT_META, FontFamily::Proportional),
        color,
    );
    let icon_size = 11.0;
    let icon_gap = 5.0;
    let icon_w = if icon.is_some() {
        icon_size + icon_gap
    } else {
        0.0
    };
    let width = galley.size().x + icon_w + 16.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(RADIUS_SM),
        if hovered { BG_HOVER } else { BG_CARD },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS_SM),
        Stroke::new(1.0, if hovered { BORDER_STRONG } else { BORDER }),
        StrokeKind::Inside,
    );
    let mut x = rect.min.x + 8.0;
    if let Some(icon) = icon {
        let ir = Rect::from_center_size(
            pos2(x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        icons::draw(painter, ir, icon, color);
        x += icon_w;
    }
    painter.galley(
        pos2(x, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    if hovered {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}
