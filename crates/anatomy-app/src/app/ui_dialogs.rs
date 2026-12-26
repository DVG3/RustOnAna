//! Modal dialogs not tied to the exam flow: landmark create/edit, display
//! settings and About.

use super::{App, LandmarkDlg};
use crate::store::LandmarkKind;
use crate::theme::{self, tr};
use eframe::egui::{self, Align, Key, Layout, RichText, ScrollArea, TextEdit};

#[derive(PartialEq, Eq)]
enum Res {
    Open,
    Cancel,
    Save,
    Delete,
}

impl App {
    pub fn ui_modals(&mut self, ctx: &egui::Context) {
        self.ui_landmark_modal(ctx);
        self.ui_settings_modal(ctx);
        self.ui_about_modal(ctx);
        self.ui_exam_modals(ctx);
    }

    fn ui_landmark_modal(&mut self, ctx: &egui::Context) {
        let Some(dlg) = self.landmark_dlg.take() else {
            return;
        };
        let lang = self.lang;
        let (orig_id, structure_id, pos, normal, mut kind, mut name, mut note) = match dlg {
            LandmarkDlg::New {
                pos,
                normal,
                structure,
                kind,
                name,
                note,
            } => (None, Some(structure), Some(pos), Some(normal), kind, name, note),
            LandmarkDlg::Edit {
                id,
                kind,
                name,
                note,
            } => (Some(id), None, None, None, kind, name, note),
        };
        let (model_name, model_sys, model_regions, shown_pos) = {
            if let Some(sid) = structure_id {
                let data = self.data.as_ref();
                match data.and_then(|d| {
                    let a = d.anatomy();
                    a.structures.get(sid as usize).map(|s| {
                        (
                            a.structure_name(sid, lang),
                            s.systems
                                .first()
                                .map(|&i| a.system_name(i, lang))
                                .unwrap_or_default(),
                            a.structure_region_labels(s, lang).join(", "),
                        )
                    })
                }) {
                    Some((n, sy, rg)) => (n, sy, rg, pos),
                    None => (String::new(), String::new(), String::new(), pos),
                }
            } else if let Some(id) = orig_id {
                match self.store.landmarks.iter().find(|l| l.id == id) {
                    Some(l) => (
                        l.structure_name.clone(),
                        l.system_name.clone(),
                        String::new(),
                        Some(l.pos),
                    ),
                    None => (String::new(), String::new(), String::new(), None),
                }
            } else {
                (String::new(), String::new(), String::new(), None)
            }
        };

        let mut res = Res::Open;
        let max_w = (ctx.content_rect().width() - 36.0).max(280.0);
        egui::Modal::new(egui::Id::unique("landmark_modal")).show(ctx, |ui| {
            ui.set_width(440.0f32.min(max_w));
            let title = if orig_id.is_some() {
                tr(lang, "Edit landmark", "Sửa điểm mốc")
            } else {
                tr(lang, "Add landmark", "Thêm điểm mốc")
            };
            if theme::dialog_header(ui, title, tr(lang, "Close", "Đóng")) {
                res = Res::Cancel;
            }

            if !model_name.is_empty() {
                theme::card_frame()
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(&model_name)
                                .size(theme::FONT_BODY)
                                .strong()
                                .family(theme::semibold_family())
                                .color(theme::TEXT),
                        );
                        if !model_sys.is_empty() {
                            ui.label(
                                RichText::new(&model_sys)
                                    .size(theme::FONT_META)
                                    .color(theme::INFO_COLOR),
                            );
                        }
                        if !model_regions.is_empty() {
                            ui.label(
                                RichText::new(&model_regions)
                                    .size(theme::FONT_MICRO)
                                    .color(theme::TEXT_DIM),
                            );
                        }
                        if let Some(p) = shown_pos {
                            ui.label(
                                RichText::new(format!(
                                    "x {:.3}   y {:.3}   z {:.3} m",
                                    p[0], p[1], p[2]
                                ))
                                .size(theme::FONT_MICRO)
                                .color(theme::TEXT_DIM)
                                .monospace(),
                            );
                        }
                    });
                ui.add_space(10.0);
            }

            // ---- type: study note vs exam spot --------------------------------
            theme::section_label(ui, tr(lang, "Type", "Loại"));
            ui.add_space(4.0);
            theme::segmented_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if theme::segment_button(
                        ui,
                        tr(lang, "Study note", "Ghi chú học tập"),
                        kind == LandmarkKind::Note,
                        true,
                    )
                    .clicked()
                    {
                        kind = LandmarkKind::Note;
                    }
                    if theme::segment_button(
                        ui,
                        tr(lang, "Exam spot", "Điểm thi"),
                        kind == LandmarkKind::Structure,
                        true,
                    )
                    .clicked()
                        && kind != LandmarkKind::Structure
                    {
                        kind = LandmarkKind::Structure;
                        if name.trim().is_empty() {
                            name = model_name.clone();
                        }
                    }
                });
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(match kind {
                        LandmarkKind::Note => tr(
                            lang,
                            "A private study pin with your own note.",
                            "Ghim học tập cá nhân kèm ghi chú của bạn.",
                        ),
                        LandmarkKind::Structure => tr(
                            lang,
                            "Included in exams: students click this spot on the model.",
                            "Dùng trong bài kiểm tra: người học nhấp đúng vị trí này trên mô hình.",
                        ),
                    })
                    .size(theme::FONT_MICRO)
                    .color(theme::TEXT_DIM),
                )
                .wrap(),
            );
            ui.add_space(10.0);

            theme::section_label(ui, tr(lang, "Name", "Tên"));
            ui.add_space(3.0);
            let name_resp = ui.add(
                TextEdit::singleline(&mut name)
                    .hint_text(if model_name.is_empty() {
                        tr(lang, "Landmark name", "Tên điểm mốc")
                    } else {
                        model_name.as_str()
                    })
                    .desired_width(f32::INFINITY),
            );
            crate::android_ime::note_focus(ui.ctx(), &name_resp, &mut name);
            ui.add_space(8.0);
            theme::section_label(
                ui,
                tr(lang, "Note (optional)", "Ghi chú (không bắt buộc)"),
            );
            ui.add_space(3.0);
            let note_resp = ui.add(
                TextEdit::multiline(&mut note)
                    .hint_text(tr(lang, "Write a note…", "Viết ghi chú…"))
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            crate::android_ime::note_focus(ui.ctx(), &note_resp, &mut note);
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if orig_id.is_some() {
                    let del = theme::danger_button(
                        RichText::new(tr(lang, "Delete landmark", "Xoá điểm mốc"))
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::ON_ACCENT),
                    );
                    if ui.add(del).clicked() {
                        res = Res::Delete;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let can_save = !name.trim().is_empty();
                    let save = theme::primary_button(
                        RichText::new(tr(lang, "Save", "Lưu"))
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::ON_ACCENT),
                    );
                    if ui.add_enabled(can_save, save).clicked() {
                        res = Res::Save;
                    }
                    if ui.button(tr(lang, "Cancel", "Huỷ")).clicked() {
                        res = Res::Cancel;
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                res = Res::Cancel;
            }
        });

        match res {
            Res::Open => {
                // Still editing: keep the draft so the next frame shows it.
                let rebuilt = match (orig_id, structure_id, pos, normal) {
                    (Some(id), _, _, _) => LandmarkDlg::Edit {
                        id,
                        kind,
                        name,
                        note,
                    },
                    (None, Some(structure), Some(pos), Some(normal)) => LandmarkDlg::New {
                        pos,
                        normal,
                        structure,
                        kind,
                        name,
                        note,
                    },
                    _ => return,
                };
                self.landmark_dlg = Some(rebuilt);
            }
            Res::Cancel => {
                self.landmark_dlg = None;
            }
            Res::Save => {
                let rebuilt = match (orig_id, structure_id, pos, normal) {
                    (Some(id), _, _, _) => LandmarkDlg::Edit {
                        id,
                        kind,
                        name,
                        note,
                    },
                    (None, Some(structure), Some(pos), Some(normal)) => LandmarkDlg::New {
                        pos,
                        normal,
                        structure,
                        kind,
                        name,
                        note,
                    },
                    _ => return,
                };
                self.commit_landmark(rebuilt);
                self.landmark_dlg = None;
            }
            Res::Delete => {
                if let Some(id) = orig_id {
                    self.delete_landmark(id);
                }
                self.landmark_dlg = None;
            }
        }
    }

    fn ui_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let lang = self.lang;
        let mut close = false;
        let mut changed = false;
        let max_w = (ctx.content_rect().width() - 36.0).max(280.0);
        let body_h = (ctx.content_rect().height() - 230.0).clamp(200.0, 620.0);
        egui::Modal::new(egui::Id::unique("settings_modal")).show(ctx, |ui| {
            ui.set_width(460.0f32.min(max_w));
            if theme::dialog_header(
                ui,
                tr(lang, "Display settings", "Cài đặt hiển thị"),
                tr(lang, "Close", "Đóng"),
            ) {
                close = true;
            }
            ui.label(
                RichText::new(tr(
                    lang,
                    "Adjust shading, outlines and controls in real time.",
                    "Điều chỉnh độ đổ bóng, đường viền và điều khiển theo thời gian thực.",
                ))
                .size(theme::FONT_META)
                .color(theme::TEXT_DIM),
            );
            ui.add_space(10.0);

            ScrollArea::vertical()
                .id_salt("settings_scroll")
                .max_height(body_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 12.0).max(160.0);

                    // ---- appearance ------------------------------------------
                    theme::section_label(ui, tr(lang, "Appearance", "Hiển thị"));
                    ui.add_space(6.0);

                    let mut pastel = self.store.settings.pastel;
                    if ui
                        .checkbox(
                            &mut pastel,
                            RichText::new(tr(
                                lang,
                                "Pastel anatomical colors",
                                "Màu giải phẫu pastel",
                            ))
                            .size(theme::FONT_BODY)
                            .strong()
                            .family(theme::semibold_family()),
                        )
                        .changed()
                    {
                        self.store.settings.pastel = pastel;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Muted studio palette instead of the raw Z-Anatomy material colors.",
                            "Bảng màu dịu kiểu studio thay cho màu vật liệu Z-Anatomy gốc.",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(10.0);

                    let mut contours_pct = (self.store.settings.contours * 100.0).round();
                    ui.label(
                        RichText::new(format!(
                            "{} · {:.0}%",
                            tr(lang, "Contours", "Đường viền"),
                            contours_pct
                        ))
                        .size(theme::FONT_BODY)
                        .strong()
                        .family(theme::semibold_family()),
                    );
                    if ui
                        .add(
                            egui::Slider::new(&mut contours_pct, 0.0..=150.0)
                                .step_by(5.0)
                                .show_value(false),
                        )
                        .changed()
                    {
                        self.store.settings.contours = contours_pct / 100.0;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Strength of silhouette and crease ink outlines.",
                            "Độ đậm của đường viền bao ngoài và nếp gấp.",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(10.0);

                    let mut cavity_pct = (self.store.settings.cavity * 100.0).round();
                    ui.label(
                        RichText::new(format!(
                            "{} · {:.0}%",
                            tr(lang, "Cavity darkening", "Làm tối hốc"),
                            cavity_pct
                        ))
                        .size(theme::FONT_BODY)
                        .strong()
                        .family(theme::semibold_family()),
                    );
                    if ui
                        .add(
                            egui::Slider::new(&mut cavity_pct, 0.0..=150.0)
                                .step_by(5.0)
                                .show_value(false),
                        )
                        .changed()
                    {
                        self.store.settings.cavity = cavity_pct / 100.0;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Darkens grooves, sulci, and crevices between adjacent structures.",
                            "Làm tối các rãnh, khe và chỗ tiếp giáp giữa các cấu trúc.",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(10.0);

                    let mut contrast_pct = (self.store.settings.contrast * 100.0).round();
                    ui.label(
                        RichText::new(format!(
                            "{} · {:.0}%",
                            tr(lang, "Contrast", "Độ tương phản"),
                            contrast_pct
                        ))
                        .size(theme::FONT_BODY)
                        .strong()
                        .family(theme::semibold_family()),
                    );
                    if ui
                        .add(
                            egui::Slider::new(&mut contrast_pct, 50.0..=150.0)
                                .step_by(5.0)
                                .show_value(false),
                        )
                        .changed()
                    {
                        self.store.settings.contrast = contrast_pct / 100.0;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Separates lit highlights from shadows across curved surfaces.",
                            "Tăng giảm chênh lệch giữa vùng sáng và vùng tối trên bề mặt cong.",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);

                    // ---- rendering -------------------------------------------
                    theme::section_label(ui, tr(lang, "Rendering", "Kết xuất"));
                    ui.add_space(6.0);

                    let mut msaa = self.store.settings.msaa;
                    ui.label(
                        RichText::new(tr(lang, "Anti-aliasing", "Kháng răng cưa"))
                            .size(theme::FONT_BODY)
                            .strong()
                            .family(theme::semibold_family()),
                    );
                    ui.add_space(3.0);
                    theme::segmented_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if theme::segment_button(
                                ui,
                                tr(lang, "Off", "Tắt"),
                                msaa == 1,
                                true,
                            )
                            .clicked()
                            {
                                msaa = 1;
                            }
                            if theme::segment_button(ui, "4× MSAA", msaa == 4, true).clicked() {
                                msaa = 4;
                            }
                        });
                    });
                    if msaa != self.store.settings.msaa {
                        self.store.settings.msaa = msaa;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "4× MSAA smooths geometry edges during camera movement (slightly heavier on the GPU).",
                            "4× MSAA làm mượt cạnh hình khi xoay camera (tốn GPU hơn một chút).",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(10.0);

                    let mut render_scale = self.store.settings.render_scale;
                    ui.label(
                        RichText::new(tr(lang, "Render resolution", "Độ phân giải render"))
                            .size(theme::FONT_BODY)
                            .strong()
                            .family(theme::semibold_family()),
                    );
                    ui.add_space(3.0);
                    theme::segmented_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (scale, label) in [(1.0_f32, "1.0×"), (1.25, "1.25×"), (1.5, "1.5×")] {
                                let on = (render_scale - scale).abs() < 1e-4;
                                if theme::segment_button(ui, label, on, true).clicked() {
                                    render_scale = scale;
                                }
                            }
                        });
                    });
                    if (render_scale - self.store.settings.render_scale).abs() > 1e-4 {
                        self.store.settings.render_scale = render_scale;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Lower values are faster and softer; 1.5× is the sharpest.",
                            "Giá trị thấp chạy nhanh và mềm hơn; 1.5× sắc nét nhất.",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(10.0);

                    let mut fast_moving = self.store.settings.fast_moving;
                    if ui
                        .checkbox(
                            &mut fast_moving,
                            RichText::new(tr(
                                lang,
                                "Fast while moving",
                                "Tăng tốc khi xoay/zoom",
                            ))
                            .size(theme::FONT_BODY)
                            .strong()
                            .family(theme::semibold_family()),
                        )
                        .changed()
                    {
                        self.store.settings.fast_moving = fast_moving;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Temporarily disables MSAA, contours, and cavity during camera motion, then restores full quality when idle.",
                            "Tạm tắt MSAA, viền và hốc khi xoay/zoom, rồi trả lại chất lượng đầy đủ khi dừng.",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);

                    // ---- controls --------------------------------------------
                    theme::section_label(ui, tr(lang, "Controls", "Điều khiển"));
                    ui.add_space(6.0);

                    let mut touchpad = self.store.settings.touchpad;
                    if ui
                        .checkbox(
                            &mut touchpad,
                            RichText::new(tr(
                                lang,
                                "Touchpad controls",
                                "Điều khiển bằng touchpad",
                            ))
                            .size(theme::FONT_BODY)
                            .strong()
                            .family(theme::semibold_family()),
                        )
                        .changed()
                    {
                        self.store.settings.touchpad = touchpad;
                        changed = true;
                    }
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Two-finger swipe orbits, two-finger pinch zooms (Shift+swipe pans). Mouse wheel keeps zooming when off.",
                            "Lướt 2 ngón để xoay, chụm 2 ngón để zoom (Shift+lướt để pan). Khi tắt, con lăn chuột vẫn zoom.",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_DIM),
                    );
                });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button(tr(lang, "Reset to defaults", "Đặt lại mặc định"))
                    .clicked()
                {
                    self.store.settings.contours = 1.0;
                    self.store.settings.cavity = 1.0;
                    self.store.settings.contrast = 1.0;
                    self.store.settings.pastel = true;
                    self.store.settings.msaa = 4;
                    self.store.settings.fast_moving = true;
                    self.store.settings.render_scale = 1.5;
                    self.store.settings.touchpad = false;
                    changed = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(theme::primary_button(
                            RichText::new(tr(lang, "Close", "Đóng"))
                                .strong()
                                .family(theme::semibold_family())
                                .color(theme::ON_ACCENT),
                        ))
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });
        if changed {
            self.save_store();
        }
        if close || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_settings = false;
        }
    }

    fn ui_about_modal(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let lang = self.lang;
        let (pack_name, structures, tris, notes) = match &self.data {
            Some(d) => (
                d.anatomy().display_name.clone(),
                d.anatomy().structures.len(),
                d.total_triangles,
                d.anatomy().notes.len(),
            ),
            None => (String::new(), 0, 0, 0),
        };
        let mut close = false;
        let max_w = (ctx.content_rect().width() - 36.0).max(280.0);
        let body_h = (ctx.content_rect().height() - 230.0).clamp(180.0, 500.0);
        egui::Modal::new(egui::Id::unique("about_modal")).show(ctx, |ui| {
            ui.set_width(500.0f32.min(max_w));
            if theme::dialog_header(
                ui,
                tr(lang, "About RustOnAna", "Giới thiệu RustOnAna"),
                tr(lang, "Close", "Đóng"),
            ) {
                close = true;
            }
            ui.label(
                RichText::new(tr(
                    lang,
                    "Offline 3D anatomy atlas for study.",
                    "Atlas giải phẫu 3D ngoại tuyến để học tập.",
                ))
                .size(theme::FONT_BODY)
                .color(theme::TEXT_DIM),
            );
            ui.add_space(10.0);

            ScrollArea::vertical()
                .id_salt("about_scroll")
                .max_height(body_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(&pack_name)
                            .size(theme::FONT_BODY)
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::TEXT),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} {} · {:.2}M {} · {} {}",
                            structures,
                            tr(lang, "structures", "cấu trúc"),
                            tris as f64 / 1_000_000.0,
                            tr(lang, "triangles", "tam giác"),
                            notes,
                            tr(lang, "notes", "ghi chú")
                        ))
                        .size(theme::FONT_META)
                        .color(theme::TEXT_DIM),
                    );
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(10.0);
                    theme::section_label(
                        ui,
                        tr(lang, "Credits & licenses", "Ghi công & giấy phép"),
                    );
                    ui.add_space(6.0);
                    let lines: Vec<String> = vec![
                        tr(
                            lang,
                            "3D models: Z-Anatomy (CC BY-SA 4.0, Lluís Vinent Juanico) based on BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International.",
                            "Mô hình 3D: Z-Anatomy (CC BY-SA 4.0, Lluís Vinent Juanico) dựa trên BodyParts3D, © The Database Center for Life Science, giấy phép CC Attribution 4.0 International.",
                        )
                        .to_owned(),
                        tr(
                            lang,
                            "Anatomical descriptions are derived from Wikipedia (CC BY-SA 4.0). Only the exported model and data from Z-Anatomy are used; see README.md for full attribution and modification details.",
                            "Mô tả giải phẫu tham khảo từ Wikipedia (CC BY-SA 4.0). Chỉ mô hình và dữ liệu xuất từ Z-Anatomy được sử dụng; xem README.md để biết đầy đủ ghi công và thay đổi.",
                        )
                        .to_owned(),
                        tr(
                            lang,
                            "Rendered with Rust, egui/eframe and wgpu. Pack metadata is stored separately so new GLB model packs can be added as plugins later.",
                            "Hiển thị bằng Rust, egui/eframe và wgpu. Siêu dữ liệu gói được lưu riêng để có thể thêm gói mô hình GLB mới dưới dạng plugin sau này.",
                        )
                        .to_owned(),
                    ];
                    for l in lines {
                        ui.add(
                            egui::Label::new(
                                RichText::new(l).size(theme::FONT_META).color(theme::TEXT),
                            )
                            .wrap(),
                        );
                        ui.add_space(8.0);
                    }
                });

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(theme::primary_button(
                        RichText::new(tr(lang, "Close", "Đóng"))
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::ON_ACCENT),
                    ))
                    .clicked()
                {
                    close = true;
                }
            });
        });
        if close || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_about = false;
        }
    }
}
