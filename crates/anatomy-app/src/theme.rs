//! Visual theme, fonts and tiny UI helpers shared by the app modules.

use anatomy_core::Lang;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    Style, TextStyle, Vec2, Visuals,
};
use std::sync::Arc;

pub const ACCENT: Color32 = Color32::from_rgb(245, 158, 11);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(253, 224, 150);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(70, 50, 18);
pub const TEXT: Color32 = Color32::from_rgb(230, 235, 243);
pub const TEXT_DIM: Color32 = Color32::from_rgb(143, 156, 178);
pub const BG_PANEL: Color32 = Color32::from_rgb(20, 23, 32);
pub const BG_DEEP: Color32 = Color32::from_rgb(11, 13, 18);
pub const BG_CARD: Color32 = Color32::from_rgb(29, 34, 46);
pub const BG_HOVER: Color32 = Color32::from_rgb(42, 49, 66);
pub const BORDER: Color32 = Color32::from_rgb(45, 52, 70);
pub const OK_COLOR: Color32 = Color32::from_rgb(52, 211, 153);
pub const ERR_COLOR: Color32 = Color32::from_rgb(248, 113, 113);
pub const INFO_COLOR: Color32 = Color32::from_rgb(96, 165, 250);

pub fn tr(lang: Lang, en: &'static str, vi: &'static str) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Vi => vi,
    }
}

fn load_system_fonts(fonts: &mut FontDefinitions) {
    #[cfg(windows)]
    let candidates: &[(&str, &str, FontFamily)] = &[
        ("segoe-ui", r"C:\Windows\Fonts\segoeui.ttf", FontFamily::Proportional),
        ("segoe-ui-bold", r"C:\Windows\Fonts\segoeuib.ttf", FontFamily::Proportional),
        ("segoe-ui-semibold", r"C:\Windows\Fonts\seguisb.ttf", FontFamily::Proportional),
        ("consolas", r"C:\Windows\Fonts\consola.ttf", FontFamily::Monospace),
    ];
    #[cfg(not(windows))]
    let candidates: &[(&str, &str, FontFamily)] = &[
        ("dejavu", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", FontFamily::Proportional),
        ("dejavu-mono", "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", FontFamily::Monospace),
    ];

    for (name, path, family) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert((*name).to_owned(), Arc::new(FontData::from_owned(bytes)));
            let list = fonts.families.entry(family.clone()).or_default();
            if !list.iter().any(|n| n == name) {
                list.push((*name).to_owned());
            }
        }
    }
    // Prefer the crisp Windows UI fonts at the front of the proportional list.
    let order = ["segoe-ui", "segoe-ui-bold", "segoe-ui-semibold"];
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        for name in order.iter().rev() {
            if list.iter().any(|n| n == name) {
                list.retain(|n| n != name);
                list.insert(0, (*name).to_owned());
            }
        }
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        if list.iter().any(|n| n == "consolas") {
            list.retain(|n| n != "consolas");
            list.insert(0, "consolas".to_owned());
        }
    }
}

pub fn setup(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    load_system_fonts(&mut fonts);
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::Dark);

    let mut style = Style::default();
    style.text_styles = [
        (TextStyle::Heading, FontId::new(21.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.interact_size = Vec2::new(36.0, 26.0);
    style.spacing.indent = 16.0;
    style.spacing.window_margin = Margin::same(14);
    style.spacing.combo_width = 130.0;

    let mut v = Visuals::dark();
    v.panel_fill = BG_PANEL;
    v.window_fill = BG_PANEL;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = BG_DEEP;
    v.faint_bg_color = BG_CARD;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = INFO_COLOR;
    v.warn_fg_color = ACCENT;
    v.error_fg_color = ERR_COLOR;
    v.selection.bg_fill = Color32::from_rgb(92, 62, 20);
    v.selection.stroke = Stroke::new(1.0, ACCENT_SOFT);

    let base = egui::style::WidgetVisuals {
        bg_fill: BG_CARD,
        weak_bg_fill: BG_CARD,
        bg_stroke: Stroke::new(1.0, BORDER),
        corner_radius: CornerRadius::same(7),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    v.widgets.noninteractive = egui::style::WidgetVisuals {
        bg_fill: BG_PANEL,
        weak_bg_fill: BG_PANEL,
        bg_stroke: Stroke::new(1.0, BORDER),
        corner_radius: CornerRadius::same(7),
        fg_stroke: Stroke::new(1.0, TEXT),
        expansion: 0.0,
    };
    v.widgets.inactive = base.clone();
    v.widgets.hovered = egui::style::WidgetVisuals {
        bg_fill: BG_HOVER,
        weak_bg_fill: BG_HOVER,
        bg_stroke: Stroke::new(1.0, Color32::from_rgb(96, 108, 138)),
        fg_stroke: Stroke::new(1.0, Color32::WHITE),
        ..base.clone()
    };
    v.widgets.active = egui::style::WidgetVisuals {
        bg_fill: ACCENT_DARK,
        weak_bg_fill: ACCENT_DARK,
        bg_stroke: Stroke::new(1.0, ACCENT),
        fg_stroke: Stroke::new(1.0, Color32::WHITE),
        ..base.clone()
    };
    v.widgets.open = egui::style::WidgetVisuals {
        bg_fill: BG_HOVER,
        weak_bg_fill: BG_HOVER,
        bg_stroke: Stroke::new(1.0, BORDER),
        ..base.clone()
    };
    style.visuals = v;

    ctx.all_styles_mut(|s| *s = style.clone());
}

/// Panel frame with panel fill, border and comfortable inner margins.
pub fn panel_frame(style: &Style) -> egui::Frame {
    egui::Frame::side_top_panel(style)
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(Margin::symmetric(12, 10))
}

/// RGBA helper for overlays drawn with the egui painter.
pub fn color_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// A rounded card frame for grouping content.

pub fn primary_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(ACCENT)
        .stroke(Stroke::new(1.0, ACCENT_SOFT))
        .corner_radius(CornerRadius::same(7))
        .min_size(Vec2::new(0.0, 32.0))
}
