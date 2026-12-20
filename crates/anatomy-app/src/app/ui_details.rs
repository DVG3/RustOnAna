//! Right-hand details panel: selected structure info, quick actions, linked
//! landmarks and the anatomy note (Wikipedia extract).

use super::App;
use crate::store::LandmarkKind;
use crate::theme::{self, tr};
use eframe::egui::{self, Color32, RichText, ScrollArea, Stroke, Vec2};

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
            .join(" › ");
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
            ui.add_space(ui.available_height() * 0.30);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("◎").size(34.0).color(theme::TEXT_DIM));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Select a structure in the viewport or the tree to see its details and notes.",
                        "Chọn một cấu trúc trong khung 3D hoặc cây phân loại để xem chi tiết và ghi chú.",
                    ))
                    .size(13.0)
                    .color(theme::TEXT_DIM),
                );
            });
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
                    .size(19.0)
                    .strong()
                    .color(theme::TEXT),
            );
            if info.variant {
                chip(ui, tr(lang, "variant", "biến thể"), Color32::from_rgb(167, 139, 250));
            }
            if info.faded {
                chip(ui, tr(lang, "faded", "đang mờ"), theme::ACCENT);
            }
            if info.isolating {
                chip(ui, tr(lang, "isolated", "đang cô lập"), theme::INFO_COLOR);
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
            for sys in &info.systems {
                chip(ui, sys, theme::INFO_COLOR);
            }
        });
        if !info.regions.is_empty() {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(tr(lang, "Regions:", "Vùng:"))
                        .size(11.5)
                        .color(theme::TEXT_DIM),
                );
                for r in &info.regions {
                    ui.label(RichText::new(r).size(11.5).color(theme::TEXT));
                }
            });
        }
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(RichText::new(&info.path).size(11.0).color(theme::TEXT_DIM)).wrap(),
        );

        // ---- actions ------------------------------------------------------
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if action_btn(
                ui,
                tr(lang, "Focus", "Lấy nét"),
                tr(lang, "Move the camera to this structure", "Đưa camera tới cấu trúc này"),
                false,
            )
            .clicked()
            {
                act = Some(Act::Focus);
            }
            let hide_label = if info.visible {
                tr(lang, "Hide", "Ẩn")
            } else {
                tr(lang, "Show", "Hiện")
            };
            if action_btn(
                ui,
                hide_label,
                tr(lang, "Toggle visibility of this structure", "Bật/tắt hiển thị cấu trúc này"),
                !info.visible,
            )
            .clicked()
            {
                act = Some(Act::ToggleHide);
            }
            if action_btn(
                ui,
                tr(lang, "Fade 30%", "Mờ 30%"),
                tr(lang, "Toggle 30% transparency", "Bật/tắt độ trong suốt 30%"),
                info.faded,
            )
            .clicked()
            {
                act = Some(Act::ToggleFade);
            }
            let iso_label = if info.isolating {
                tr(lang, "Restore", "Khôi phục")
            } else {
                tr(lang, "Isolate", "Cô lập")
            };
            if action_btn(
                ui,
                iso_label,
                tr(lang, "Show only this structure", "Chỉ hiện riêng cấu trúc này"),
                info.isolating,
            )
            .clicked()
            {
                act = Some(Act::ToggleIsolate);
            }
        });

        if !info.landmarks.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "{} ({})",
                    tr(lang, "Landmarks on this structure", "Điểm mốc trên cấu trúc này"),
                    info.landmarks.len()
                ))
                .size(11.5)
                .color(theme::TEXT_DIM),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                for (lid, lname, kind) in &info.landmarks {
                    let c = match kind {
                        LandmarkKind::Note => theme::INFO_COLOR,
                        LandmarkKind::Structure => theme::ACCENT,
                    };
                    let label = format!("● {lname}");
                    let resp = ui
                        .add(
                            egui::Button::new(RichText::new(label).size(12.0).color(c))
                                .fill(theme::BG_CARD)
                                .corner_radius(7)
                                .small(),
                        )
                        .on_hover_text(tr(
                            lang,
                            "Edit landmark",
                            "Sửa điểm mốc",
                        ));
                    if resp.clicked() {
                        act = Some(Act::EditLandmark(*lid));
                    }
                }
            });
        }

        ui.add_space(8.0);
        ui.separator();

        // ---- notes --------------------------------------------------------
        if let Some((title, text, source)) = &info.note {
            ui.add_space(2.0);
            ui.label(
                RichText::new(title)
                    .size(14.0)
                    .strong()
                    .color(theme::ACCENT_SOFT),
            );
            if let Some(url) = source {
                ui.hyperlink_to(
                    RichText::new(url.as_str()).size(11.0).color(theme::INFO_COLOR),
                    url.as_str(),
                );
            }
            ui.add_space(4.0);
            ScrollArea::vertical()
                .id_salt("note_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(text).size(13.0).color(theme::TEXT)).wrap(),
                    );
                    ui.add_space(12.0);
                });
        } else {
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "No note is available for this structure.",
                    "Chưa có ghi chú cho cấu trúc này.",
                ))
                .size(13.0)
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

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::NONE
        .fill(theme::BG_CARD)
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(color));
        });
}

fn action_btn(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    active: bool,
) -> egui::Response {
    let fg = if active { theme::ACCENT_SOFT } else { theme::TEXT };
    let btn = egui::Button::new(RichText::new(label).size(12.5).color(fg))
        .fill(if active { theme::ACCENT_DARK } else { theme::BG_CARD })
        .stroke(Stroke::new(1.0, if active { theme::ACCENT } else { theme::BORDER }))
        .corner_radius(7)
        .min_size(Vec2::new(0.0, 28.0));
    ui.add(btn).on_hover_text(hint)
}
