//! Right-hand details inspector: selected structure info, quick actions,
//! linked landmarks and the anatomy note (Wikipedia extract).

use super::App;
use crate::icons::{self, Icon};
use crate::store::LandmarkKind;
use crate::theme::{self, tr};
use eframe::egui::{self, RichText, ScrollArea, Vec2};

enum Act {
    Focus,
    ToggleHide,
    ToggleFade,
    ToggleIsolate,
    EditLandmark(u32),
}

struct Info {
    name: String,
    systems: Vec<String>,
    regions: Vec<String>,
    path: String,
    note: Option<(String, String, Option<String>)>,
    variant: bool,
    visible: bool,
    faded: bool,
    isolating: bool,
    landmarks: Vec<(u32, String, LandmarkKind)>,
}

impl App {
    fn collect_details(&self, sel: u32) -> Option<Info> {
        let data = self.data.as_ref()?;
        let anatomy = data.anatomy();
        let s = anatomy.structures.get(sel as usize)?;
        let lang = self.lang;
        let name = anatomy.structure_name(sel, lang);
        let systems: Vec<String> = s
            .systems
            .iter()
            .filter_map(|&i| anatomy.systems.get(i as usize))
            .map(|x| x.name(lang).to_string())
            .collect();
        let regions: Vec<String> = s
            .regions
            .iter()
            .map(|&r| anatomy.node_name(r, lang))
            .collect();
        let path: String = anatomy
            .node_path(s.node)
            .into_iter()
            .map(|n| anatomy.node_name(n, lang))
            .collect::<Vec<_>>()
            .join(" / ");
        let note = anatomy
            .note_for_structure(sel)
            .map(|n| (n.title.clone(), n.text.clone(), n.source_url.clone()));
        let st = self.scene.state(sel);
        let landmarks = self
            .store
            .landmarks
            .iter()
            .filter(|l| l.structure_slug == s.slug)
            .map(|l| (l.id, l.name.clone(), l.kind))
            .collect();
        Some(Info {
            name,
            systems,
            regions,
            path,
            note,
            variant: s.variant,
            visible: st.visible,
            faded: st.faded,
            isolating: self.scene.is_isolating() == Some(sel),
            landmarks,
        })
    }

    pub fn ui_details(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let Some(sel) = self.scene.selected else {
            ui_details_empty(ui, lang);
            return;
        };
        let Some(info) = self.collect_details(sel) else {
            return;
        };

        let mut act: Option<Act> = None;

        // ---- header -------------------------------------------------------
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(&info.name)
                    .size(theme::FONT_TITLE)
                    .strong()
                    .family(theme::semibold_family())
                    .color(theme::TEXT),
            );
            if info.variant {
                theme::tag(ui, tr(lang, "variant", "biến thể"), theme::VARIANT_COLOR);
            }
            if info.faded {
                theme::tag(ui, tr(lang, "faded", "đang mờ"), theme::ACCENT);
            }
            if info.isolating {
                theme::tag(ui, tr(lang, "isolated", "đang cô lập"), theme::INFO_COLOR);
            }
        });

        if !info.systems.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                for sys in &info.systems {
                    theme::tag(ui, sys, theme::INFO_COLOR);
                }
            });
        }
        if !info.regions.is_empty() {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(tr(lang, "Regions:", "Vùng:"))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                );
                for r in &info.regions {
                    ui.label(RichText::new(r).size(theme::FONT_MICRO).color(theme::TEXT));
                }
            });
        }
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(&info.path)
                    .size(theme::FONT_MICRO)
                    .color(theme::TEXT_DIM),
            )
            .wrap(),
        );

        // ---- actions: one primary action + compact state toggles ----------
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let focus = theme::primary_button(
                RichText::new(tr(lang, "Focus", "Lấy nét"))
                    .size(theme::FONT_BODY)
                    .strong()
                    .family(theme::semibold_family())
                    .color(theme::ON_ACCENT),
            );
            if ui
                .add(focus)
                .on_hover_text(tr(
                    lang,
                    "Move the camera to this structure",
                    "Đưa camera tới cấu trúc này",
                ))
                .clicked()
            {
                act = Some(Act::Focus);
            }
            let hide_label = if info.visible {
                tr(lang, "Hide", "Ẩn")
            } else {
                tr(lang, "Show", "Hiện")
            };
            let hide_icon = if info.visible {
                Icon::EyeOff
            } else {
                Icon::Eye
            };
            if theme::toggle_button(ui, hide_icon, hide_label, !info.visible)
                .on_hover_text(tr(
                    lang,
                    "Toggle visibility of this structure",
                    "Bật/tắt hiển thị cấu trúc này",
                ))
                .clicked()
            {
                act = Some(Act::ToggleHide);
            }
            if theme::toggle_button(
                ui,
                Icon::Fade,
                tr(lang, "Fade 30%", "Mờ 30%"),
                info.faded,
            )
            .on_hover_text(tr(
                lang,
                "Toggle 30% transparency",
                "Bật/tắt độ trong suốt 30%",
            ))
            .clicked()
            {
                act = Some(Act::ToggleFade);
            }
            let iso_label = if info.isolating {
                tr(lang, "Restore", "Khôi phục")
            } else {
                tr(lang, "Isolate", "Cô lập")
            };
            if theme::toggle_button(ui, Icon::Isolate, iso_label, info.isolating)
                .on_hover_text(tr(
                    lang,
                    "Show only this structure",
                    "Chỉ hiện riêng cấu trúc này",
                ))
                .clicked()
            {
                act = Some(Act::ToggleIsolate);
            }
        });

        if !info.landmarks.is_empty() {
            ui.add_space(10.0);
            section_label(
                ui,
                &format!(
                    "{} ({})",
                    tr(lang, "Landmarks on this structure", "Điểm mốc trên cấu trúc này"),
                    info.landmarks.len()
                ),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                for (lid, lname, kind) in &info.landmarks {
                    let c = match kind {
                        LandmarkKind::Note => theme::INFO_COLOR,
                        LandmarkKind::Structure => theme::ACCENT,
                    };
                    if theme::tag_button(ui, Some(Icon::Dot), lname, c)
                        .on_hover_text(tr(lang, "Edit landmark", "Sửa điểm mốc"))
                        .clicked()
                    {
                        act = Some(Act::EditLandmark(*lid));
                    }
                }
            });
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        // ---- note ---------------------------------------------------------
        section_label(ui, tr(lang, "Note", "Ghi chú"));
        ui.add_space(4.0);
        if let Some((title, text, source)) = &info.note {
            ui.label(
                RichText::new(title)
                    .size(theme::FONT_BODY)
                    .strong()
                    .family(theme::semibold_family())
                    .color(theme::TEXT),
            );
            if let Some(url) = source {
                ui.add_space(2.0);
                ui.hyperlink_to(
                    RichText::new(tr(lang, "View on Wikipedia", "Xem trên Wikipedia"))
                        .size(theme::FONT_META)
                        .color(theme::INFO_COLOR),
                    url.as_str(),
                )
                .on_hover_text(url.as_str());
            }
            ui.add_space(6.0);
            ScrollArea::vertical()
                .id_salt("note_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(text).size(theme::FONT_BODY).color(theme::TEXT),
                        )
                        .wrap(),
                    );
                    ui.add_space(12.0);
                });
        } else {
            ui.label(
                RichText::new(tr(
                    lang,
                    "No note is available for this structure.",
                    "Chưa có ghi chú cho cấu trúc này.",
                ))
                .size(theme::FONT_BODY)
                .color(theme::TEXT_DIM),
            );
        }

        match act {
            Some(Act::Focus) => self.focus_structure(sel),
            Some(Act::ToggleHide) => self.scene.toggle_visible(sel),
            Some(Act::ToggleFade) => self.scene.toggle_fade(sel),
            Some(Act::ToggleIsolate) => self.scene.toggle_isolate(sel),
            Some(Act::EditLandmark(id)) => self.open_edit_landmark(id),
            None => {}
        }
    }
}

fn ui_details_empty(ui: &mut egui::Ui, lang: anatomy_core::Lang) {
    ui.add_space(ui.available_height() * 0.16);
    ui.vertical_centered(|ui| {
        let _ = icons::show(ui, Icon::Crosshair, 30.0, theme::TEXT_FAINT);
        ui.add_space(8.0);
        ui.label(
            RichText::new(tr(lang, "No structure selected", "Chưa chọn cấu trúc"))
                .size(theme::FONT_TITLE)
                .strong()
                .family(theme::semibold_family())
                .color(theme::TEXT),
        );
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(tr(
                    lang,
                    "Click a structure in the 3D view or the tree to read its details and notes.",
                    "Nhấp một cấu trúc trong khung 3D hoặc cây phân loại để xem chi tiết và ghi chú.",
                ))
                .size(theme::FONT_META)
                .color(theme::TEXT_DIM),
            )
            .wrap(),
        );
    });
    ui.add_space(20.0);
    egui::Frame::NONE
        .fill(theme::BG_CARD)
        .corner_radius(theme::RADIUS_MD)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            let hints = [
                (
                    Icon::Select,
                    tr(
                        lang,
                        "Click to select · double-click to focus",
                        "Nhấp để chọn · nhấp đúp để lấy nét",
                    ),
                ),
                (
                    Icon::Knife,
                    tr(
                        lang,
                        "Knife (K): hide a blocking structure",
                        "Dao mổ (K): ẩn cấu trúc che khuất",
                    ),
                ),
                (
                    Icon::Landmark,
                    tr(
                        lang,
                        "Landmark (L): drop a study pin on the surface",
                        "Điểm mốc (L): ghim điểm học tập lên bề mặt",
                    ),
                ),
            ];
            for (icon, text) in hints {
                ui.horizontal(|ui| {
                    let _ = icons::show(ui, icon, 14.0, theme::TEXT_DIM);
                    ui.add(
                        egui::Label::new(
                            RichText::new(text)
                                .size(theme::FONT_META)
                                .color(theme::TEXT_DIM),
                        )
                        .wrap(),
                    );
                });
            }
        });
}

fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(theme::FONT_MICRO)
            .strong()
            .family(theme::semibold_family())
            .color(theme::TEXT_DIM),
    );
}
