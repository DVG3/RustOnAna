//! Exam setup modal, preset management prompts, start confirmation and
//! exit confirmation.

use super::{App, ExamPrompt};
use crate::exam;
use crate::icons::Icon;
use crate::store::{ExamKind, ExamPreset, Landmark, PoolMode, TimerMode};
use crate::theme::{self, tr};
use crate::tree::{self, TreeRow, Tri};
use anatomy_core::{Anatomy, Lang};
use eframe::egui::{self, Align, Key, Layout, RichText, ScrollArea, TextEdit, Vec2};
use std::collections::HashSet;

fn modal_header(ui: &mut egui::Ui, lang: Lang, title: &str) -> bool {
    theme::dialog_header(ui, title, tr(lang, "Close", "Đóng"))
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    theme::section_label(ui, text);
    ui.add_space(3.0);
}

/// Checkbox list of candidate region nodes; `selected` holds the picked ids.
fn region_grid(
    ui: &mut egui::Ui,
    id_salt: &str,
    lang: Lang,
    anatomy: &Anatomy,
    candidates: &[u32],
    selected: &mut Vec<u32>,
) {
    ScrollArea::vertical()
        .id_salt(id_salt)
        .max_height(150.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            if candidates.is_empty() {
                ui.label(
                    RichText::new(tr(lang, "No regions available", "Không có vùng nào"))
                        .size(theme::FONT_META)
                        .color(theme::TEXT_DIM),
                );
                return;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 3.0);
                for &r in candidates {
                    let mut on = selected.contains(&r);
                    let name = anatomy.node_name(r, lang);
                    if ui
                        .checkbox(&mut on, RichText::new(name).size(theme::FONT_META))
                        .changed()
                    {
                        if on {
                            selected.push(r);
                        } else {
                            selected.retain(|&x| x != r);
                        }
                    }
                }
            });
        });
}

fn toggle_spec_node(anatomy: &Anatomy, node: u32, tri: Tri, checked: &mut HashSet<String>) {
    let mut slugs: Vec<&str> = Vec::new();
    tree::subtree_slugs(anatomy, node, &mut slugs);
    let check = tri != Tri::Checked;
    for slug in slugs {
        if check {
            checked.insert(slug.to_owned());
        } else {
            checked.remove(slug);
        }
    }
}

fn trim_name(s: &str) -> String {
    s.trim().to_owned()
}

/// Small two-button row for confirmation modals.
fn confirm_buttons(
    ui: &mut egui::Ui,
    lang: Lang,
    cancel_label: &str,
    ok_label: &str,
    ok_enabled: bool,
    danger: bool,
) -> (bool, bool) {
    let mut cancel = false;
    let mut ok = false;
    ui.horizontal(|ui| {
        if ui.button(cancel_label).clicked() {
            cancel = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let btn = if danger {
                theme::danger_button(
                    RichText::new(ok_label)
                        .strong()
                        .family(theme::semibold_family())
                        .color(theme::ON_ACCENT),
                )
            } else {
                theme::primary_button(
                    RichText::new(ok_label)
                        .strong()
                        .family(theme::semibold_family())
                        .color(theme::ON_ACCENT),
                )
            };
            if ui.add_enabled(ok_enabled, btn).clicked() {
                ok = true;
            }
            let _ = lang;
        });
    });
    (cancel, ok)
}

enum SetupAction {
    None,
    Close,
    SelectPreset(i32),
    ToggleMode(PoolMode),
    ToggleSystem(u16),
    SystemSelectAll,
    SystemDeselectAll,
    SpecSelectAll,
    SpecClearAll,
    SaveAs,
    Rename,
    Delete,
    Start,
}

impl App {
    pub fn ui_exam_modals(&mut self, ctx: &egui::Context) {
        self.ui_exam_setup(ctx);
        self.ui_save_prompt(ctx);
        self.ui_start_confirm(ctx);
        self.ui_exit_confirm(ctx);
    }

    fn ui_exam_setup(&mut self, ctx: &egui::Context) {
        if !self.exam_dialog_open {
            return;
        }
        let lang = self.lang;
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let anatomy = data.anatomy();
        let landmarks: &[Landmark] = &self.store.landmarks;
        let preset_names: Vec<String> = self.store.presets.iter().map(|p| p.name.clone()).collect();
        let preset_idx = self.preset_idx;
        let dirty = self.preset_dirty();
        let cfg = &mut self.exam_cfg;
        let spec_checked = &mut self.spec_checked;
        let spec_expanded = &mut self.spec_expanded;
        let mut action = SetupAction::None;
        let mut preset_sel: i32 = match preset_idx {
            Some(i) => i as i32,
            None => -1,
        };

        let screen_h = ctx.content_rect().height();
        let screen_w = ctx.content_rect().width();
        let body_h = (screen_h * 0.60).clamp(220.0, 560.0);
        let modal_w = 760.0f32.min((screen_w - 36.0).max(300.0));

        egui::Modal::new(egui::Id::unique("exam_setup_modal")).show(ctx, |ui| {
            ui.set_width(modal_w);

            // ---- header ---------------------------------------------------
            if modal_header(ui, lang, tr(lang, "New exam", "Bài kiểm tra mới")) {
                action = SetupAction::Close;
            }

            // ---- presets --------------------------------------------------
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "Preset", "Mẫu đề"))
                        .size(theme::FONT_META)
                        .color(theme::TEXT_DIM),
                );
                let selected_text = if preset_sel >= 0 {
                    preset_names
                        .get(preset_sel as usize)
                        .cloned()
                        .unwrap_or_else(|| tr(lang, "Custom (unsaved)", "Tuỳ chỉnh (chưa lưu)").to_owned())
                } else {
                    tr(lang, "Custom (unsaved)", "Tuỳ chỉnh (chưa lưu)").to_owned()
                };
                egui::ComboBox::from_id_salt("exam_preset_combo")
                    .width(260.0)
                    .selected_text(RichText::new(selected_text).size(theme::FONT_BODY))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut preset_sel,
                            -1,
                            tr(lang, "Custom (unsaved)", "Tuỳ chỉnh (chưa lưu)"),
                        );
                        for (i, name) in preset_names.iter().enumerate() {
                            ui.selectable_value(&mut preset_sel, i as i32, name);
                        }
                    });
                if preset_idx.is_none() || dirty {
                    let label = if preset_idx.is_some() {
                        tr(lang, "Save as…", "Lưu thành…")
                    } else {
                        tr(lang, "Save preset", "Lưu mẫu đề")
                    };
                    if ui.button(label).clicked() {
                        action = SetupAction::SaveAs;
                    }
                }
                if preset_idx.is_some() {
                    if ui
                        .button(tr(lang, "Rename", "Đổi tên"))
                        .on_hover_text(tr(lang, "Rename the selected preset", "Đổi tên mẫu đề đang chọn"))
                        .clicked()
                    {
                        action = SetupAction::Rename;
                    }
                    if ui
                        .add(theme::danger_button(
                            RichText::new(tr(lang, "Delete", "Xoá"))
                                .strong()
                                .family(theme::semibold_family())
                                .color(theme::ON_ACCENT),
                        ))
                        .clicked()
                    {
                        action = SetupAction::Delete;
                    }
                }
            });
            if preset_idx.is_some() && dirty {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "A saved preset cannot be overwritten — use “Save as…” to keep your changes.",
                        "Không ghi đè mẫu đề đã lưu — dùng “Lưu thành…” để giữ thay đổi.",
                    ))
                    .size(theme::FONT_MICRO)
                    .color(theme::ACCENT_SOFT),
                );
            }
            if preset_sel != match preset_idx {
                Some(i) => i as i32,
                None => -1,
            } {
                action = SetupAction::SelectPreset(preset_sel);
            }

            ui.add_space(6.0);

            // ---- scrolling body ------------------------------------------
            ScrollArea::vertical()
                .id_salt("exam_setup_body")
                .max_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // ---- exam type -------------------------------------
                    theme::section_label(ui, tr(lang, "Exam type", "Loại câu hỏi"));
                    ui.add_space(4.0);
                    theme::segmented_frame().show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (kind, label) in [
                                (ExamKind::Locate, tr(lang, "Locate", "Tìm cấu trúc")),
                                (ExamKind::Writing, tr(lang, "Writing", "Viết tên")),
                                (
                                    ExamKind::MultipleChoice,
                                    tr(lang, "Multiple choices", "Trắc nghiệm"),
                                ),
                            ] {
                                let on = cfg.kind == kind;
                                if theme::segment_button(ui, label, on, true).clicked() && !on {
                                    cfg.kind = kind;
                                }
                            }
                        });
                    });
                    match cfg.kind {
                        ExamKind::Locate => {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "A name is shown; click the matching structure in the 3D viewport.",
                                    "Tên cấu trúc được hiển thị; nhấp cấu trúc tương ứng trong khung 3D.",
                                ))
                                .size(theme::FONT_MICRO)
                                .color(theme::TEXT_DIM),
                            );
                        }
                        ExamKind::Writing => {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "The target structure glows in the 3D viewport. Use Knife to expose it, then type its name in English or Vietnamese.",
                                    "Cấu trúc cần tìm phát sáng trong khung 3D. Dùng Dao mổ để lộ nó, rồi nhập tên bằng tiếng Anh hoặc tiếng Việt.",
                                ))
                                .size(theme::FONT_MICRO)
                                .color(theme::TEXT_DIM),
                            );
                            ui.add_space(4.0);
                            ui.checkbox(
                                &mut cfg.strict_writing,
                                RichText::new(tr(
                                    lang,
                                    "Strict grading (only exact answers count)",
                                    "Chấm nghiêm ngặt (chỉ đáp án chính xác mới tính đúng)",
                                ))
                                .size(theme::FONT_META),
                            )
                            .on_hover_text(tr(
                                lang,
                                "Off: minor typos, missing side/type, spacing, word order and unguarded missing diacritics are accepted with a yellow warning. On: only exact answers count. Hard mistakes (wrong side, wrong type, opposite modifier, wrong number, confused structure, guarded diacritics) are always wrong.",
                                "Tắt: lỗi chính tả nhỏ, thiếu bên/loại, dấu cách, thứ tự từ và thiếu dấu tiếng Việt không bị chặn sẽ được chấp nhận kèm cảnh báo vàng. Bật: chỉ đáp án chính xác mới tính đúng. Lỗi nghiêm trọng (sai bên, sai loại, sai từ đối lập, sai số hiệu, nhầm cấu trúc, thiếu dấu bị chặn) luôn tính sai.",
                            ));
                        }
                        ExamKind::MultipleChoice => {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "The target structure glows in the 3D viewport. Use Knife to expose it, then pick the correct name out of five choices.",
                                    "Cấu trúc cần tìm phát sáng trong khung 3D. Dùng Dao mổ để lộ nó, rồi chọn tên đúng trong năm lựa chọn.",
                                ))
                                .size(theme::FONT_MICRO)
                                .color(theme::TEXT_DIM),
                            );
                        }
                    }
                    ui.add_space(10.0);

                    // ---- question source -------------------------------
                    theme::section_label(ui, tr(lang, "Question pool", "Nguồn câu hỏi"));
                    ui.add_space(4.0);
                    theme::segmented_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (mode, label) in [
                                (PoolMode::System, tr(lang, "By system", "Theo hệ cơ quan")),
                                (
                                    PoolMode::Specification,
                                    tr(lang, "By structure tree", "Theo cây cấu trúc"),
                                ),
                            ] {
                                let on = cfg.mode == mode;
                                if theme::segment_button(ui, label, on, true).clicked() && !on {
                                    action = SetupAction::ToggleMode(mode);
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);

                    match cfg.mode {
                        PoolMode::System => {
                            section_title(
                                ui,
                                tr(lang, "Systems", "Hệ cơ quan"),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
                                let mut clicked: Option<u16> = None;
                                for (i, sys) in anatomy.systems.iter().enumerate() {
                                    let idx = i as u16;
                                    let mut on = cfg.systems.contains(&idx);
                                    let name = sys.name(lang);
                                    if ui
                                        .checkbox(&mut on, RichText::new(name).size(theme::FONT_BODY))
                                        .changed()
                                    {
                                        clicked = Some(idx);
                                    }
                                }
                                if let Some(c) = clicked {
                                    action = SetupAction::ToggleSystem(c);
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .button(tr(lang, "Select all", "Chọn tất cả"))
                                    .clicked()
                                {
                                    action = SetupAction::SystemSelectAll;
                                }
                                if ui
                                    .button(tr(lang, "Deselect all", "Bỏ chọn tất cả"))
                                    .clicked()
                                {
                                    action = SetupAction::SystemDeselectAll;
                                }
                            });

                            let systems = cfg.systems.clone();
                            if systems.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Pick at least one system to build the question pool.",
                                        "Chọn ít nhất một hệ cơ quan để tạo danh sách câu hỏi.",
                                    ))
                                    .size(theme::FONT_META)
                                    .color(theme::TEXT_DIM),
                                );
                            } else if systems.len() == 1 {
                                let s = systems[0];
                                let idx = cfg
                                    .regions_by_system
                                    .iter()
                                    .position(|(k, _)| *k == s)
                                    .unwrap_or_else(|| {
                                        cfg.regions_by_system.push((s, Vec::new()));
                                        cfg.regions_by_system.len() - 1
                                    });
                                let cands = exam::system_regions(anatomy, &[s]);
                                let sys_name = anatomy
                                    .systems
                                    .get(s as usize)
                                    .map(|x| x.name(lang).to_string())
                                    .unwrap_or_default();
                                ui.add_space(8.0);
                                section_title(
                                    ui,
                                    &format!(
                                        "{} — {}",
                                        tr(lang, "Regions", "Vùng cơ thể"),
                                        sys_name
                                    ),
                                );
                                let mut sel = cfg.regions_by_system[idx].1.clone();
                                region_grid(
                                    ui,
                                    &format!("regions_single_{s}"),
                                    lang,
                                    anatomy,
                                    &cands,
                                    &mut sel,
                                );
                                cfg.regions_by_system[idx].1 = sel;
                            } else {
                                let shared_all = exam::shared_regions(anatomy, &systems);
                                if !shared_all.is_empty() {
                                    ui.add_space(8.0);
                                    section_title(
                                        ui,
                                        &format!(
                                            "{} ({})",
                                            tr(
                                                lang,
                                                "Shared regions — all selected systems",
                                                "Vùng dùng chung — mọi hệ đã chọn"
                                            ),
                                            shared_all.len()
                                        ),
                                    );
                                    let mut sel = cfg.regions_shared.clone();
                                    region_grid(
                                        ui,
                                        "regions_shared",
                                        lang,
                                        anatomy,
                                        &shared_all,
                                        &mut sel,
                                    );
                                    cfg.regions_shared = sel;
                                }
                                for &s in &systems {
                                    let idx = cfg
                                        .regions_by_system
                                        .iter()
                                        .position(|(k, _)| *k == s)
                                        .unwrap_or_else(|| {
                                            cfg.regions_by_system.push((s, Vec::new()));
                                            cfg.regions_by_system.len() - 1
                                        });
                                    let cands: Vec<u32> = exam::system_regions(anatomy, &[s])
                                        .into_iter()
                                        .filter(|r| !shared_all.contains(r))
                                        .collect();
                                    let sys_name = anatomy
                                        .systems
                                        .get(s as usize)
                                        .map(|x| x.name(lang).to_string())
                                        .unwrap_or_default();
                                    ui.add_space(8.0);
                                    section_title(
                                        ui,
                                        &format!("{} — {}", tr(lang, "Regions", "Vùng cơ thể"), sys_name),
                                    );
                                    if cands.is_empty() {
                                        ui.label(
                                            RichText::new(tr(
                                                lang,
                                                "Every region of this system is shared with the other selected systems.",
                                                "Mọi vùng của hệ này đều dùng chung với các hệ đã chọn.",
                                            ))
                                            .size(theme::FONT_MICRO)
                                            .color(theme::TEXT_DIM),
                                        );
                                    } else {
                                        let mut sel = cfg.regions_by_system[idx].1.clone();
                                        region_grid(
                                            ui,
                                            &format!("regions_sys_{s}"),
                                            lang,
                                            anatomy,
                                            &cands,
                                            &mut sel,
                                        );
                                        cfg.regions_by_system[idx].1 = sel;
                                    }
                                }
                            }
                        }
                        PoolMode::Specification => {
                            ui.horizontal(|ui| {
                                section_title(ui, tr(lang, "Structures", "Cấu trúc"));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .button(tr(lang, "Deselect all", "Bỏ chọn tất cả"))
                                        .clicked()
                                    {
                                        action = SetupAction::SpecClearAll;
                                    }
                                    if ui
                                        .button(tr(lang, "Select all", "Chọn tất cả"))
                                        .clicked()
                                    {
                                        action = SetupAction::SpecSelectAll;
                                    }
                                });
                            });
                            let rows = tree::flatten(anatomy, spec_expanded, 0, None);
                            let checked_counts = tree::checked_counts(anatomy, spec_checked);
                            let mut toggle_node: Option<(u32, Tri)> = None;
                            let mut toggle_struct: Option<(String, bool)> = None;
                            let mut expand_node: Option<u32> = None;
                            ScrollArea::vertical()
                                .id_salt("spec_tree")
                                .max_height(320.0)
                                .auto_shrink([false, true])
                                .show_rows(ui, 25.0, rows.len(), |ui, range| {
                                    for i in range {
                                        match &rows[i] {
                                            TreeRow::Node {
                                                node,
                                                depth,
                                                has_children,
                                                expanded,
                                                count,
                                                ..
                                            } => {
                                                let node = *node;
                                                let tri = tree::tri_for(
                                                    checked_counts
                                                        .get(node as usize)
                                                        .copied()
                                                        .unwrap_or(0),
                                                    *count,
                                                );
                                                let mut tmp = tri == Tri::Checked;
                                                ui.horizontal(|ui| {
                                                    ui.add_space(2.0 + *depth as f32 * 14.0);
                                                    if *has_children {
                                                        let arrow = if *expanded {
                                                            Icon::ChevronDown
                                                        } else {
                                                            Icon::ChevronRight
                                                        };
                                                        if theme::icon_button(
                                                            ui,
                                                            arrow,
                                                            18.0,
                                                            theme::TEXT_DIM,
                                                            false,
                                                            true,
                                                        )
                                                        .clicked()
                                                        {
                                                            expand_node = Some(node);
                                                        }
                                                    } else {
                                                        ui.add_space(18.0);
                                                    }
                                                    let resp = ui
                                                        .add(
                                                            egui::Checkbox::without_text(&mut tmp)
                                                                .indeterminate(tri == Tri::Partial),
                                                        )
                                                        .on_hover_text(tr(
                                                            lang,
                                                            "Check / uncheck every structure in this folder",
                                                            "Chọn / bỏ chọn mọi cấu trúc trong thư mục này",
                                                        ));
                                                    if resp.changed() {
                                                        toggle_node = Some((node, tri));
                                                    }
                                                    let cc = checked_counts
                                                        .get(node as usize)
                                                        .copied()
                                                        .unwrap_or(0);
                                                    let is_root = *depth == 0;
                                                    let mut rich = RichText::new(format!(
                                                        "{}  ({}/{})",
                                                        anatomy.node_name(node, lang),
                                                        cc,
                                                        count
                                                    ))
                                                    .size(if is_root {
                                                        theme::FONT_BODY
                                                    } else {
                                                        theme::FONT_META
                                                    })
                                                    .strong()
                                                    .color(if is_root {
                                                        theme::ACCENT_SOFT
                                                    } else {
                                                        theme::TEXT
                                                    });
                                                    if is_root {
                                                        rich = rich.family(theme::semibold_family());
                                                    }
                                                    let lr = ui.add(
                                                        egui::Label::new(rich)
                                                            .sense(egui::Sense::click())
                                                            .truncate(),
                                                    );
                                                    if lr.clicked() && *has_children {
                                                        expand_node = Some(node);
                                                    }
                                                });
                                            }
                                            TreeRow::Structure { id, depth, .. } => {
                                                let id = *id;
                                                let s = match anatomy.structures.get(id as usize) {
                                                    Some(s) => s,
                                                    None => continue,
                                                };
                                                let mut on = spec_checked.contains(s.slug.as_str());
                                                let variant = s.variant;
                                                ui.horizontal(|ui| {
                                                    ui.add_space(2.0 + *depth as f32 * 14.0 + 16.0);
                                                    if ui
                                                        .add(egui::Checkbox::without_text(&mut on))
                                                        .changed()
                                                    {
                                                        toggle_struct =
                                                            Some((s.slug.clone(), on));
                                                    }
                                                    let mut rich = RichText::new(anatomy.structure_name(
                                                        id, lang,
                                                    ))
                                                    .size(theme::FONT_META)
                                                    .color(if variant {
                                                        theme::VARIANT_COLOR
                                                    } else {
                                                        theme::TEXT
                                                    });
                                                    if on {
                                                        rich = rich.color(theme::ACCENT_SOFT);
                                                    }
                                                    let lr = ui.add(
                                                        egui::Label::new(rich)
                                                            .sense(egui::Sense::click())
                                                            .truncate(),
                                                    );
                                                    if lr.clicked() {
                                                        toggle_struct =
                                                            Some((s.slug.clone(), !on));
                                                    }
                                                    let side_badge = match s.side {
                                                        anatomy_core::Side::Left => Some("L"),
                                                        anatomy_core::Side::Right => Some("R"),
                                                        anatomy_core::Side::None => None,
                                                    };
                                                    if let Some(badge) = side_badge {
                                                        ui.label(
                                                            RichText::new(badge)
                                                                .size(theme::FONT_META - 1.0)
                                                                .color(theme::TEXT_DIM),
                                                        );
                                                    }
                                                    if variant {
                                                        theme::tag(
                                                            ui,
                                                            "var",
                                                            theme::VARIANT_COLOR,
                                                        );
                                                    }
                                                });
                                            }
                                        }
                                    }
                                });
                            if let Some((node, tri)) = toggle_node {
                                toggle_spec_node(anatomy, node, tri, spec_checked);
                            }
                            if let Some((slug, on)) = toggle_struct {
                                if on {
                                    spec_checked.insert(slug);
                                } else {
                                    spec_checked.remove(&slug);
                                }
                            }
                            if let Some(node) = expand_node {
                                if !spec_expanded.remove(&node) {
                                    spec_expanded.insert(node);
                                }
                            }
                        }
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // ---- options -------------------------------------------
                    section_title(ui, tr(lang, "Options", "Tuỳ chọn"));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(16.0, 4.0);
                        ui.checkbox(
                            &mut cfg.include_variants,
                            RichText::new(tr(
                                lang,
                                "Include variant structures",
                                "Bao gồm cấu trúc biến thể",
                            ))
                            .size(theme::FONT_META),
                        )
                        .on_hover_text(tr(
                            lang,
                            "Variants are inconstant / parenthetical structures flagged in the model.",
                            "Biến thể là các cấu trúc không hằng định / trong ngoặc được đánh dấu trong mô hình.",
                        ));
                        if cfg.kind == ExamKind::Locate {
                            let n_landmarks = landmarks
                                .iter()
                                .filter(|l| l.kind == crate::store::LandmarkKind::Structure)
                                .count();
                            ui.checkbox(
                                &mut cfg.include_landmarks,
                                RichText::new(format!(
                                    "{} ({})",
                                    tr(lang, "Include exam spots", "Bao gồm điểm thi"),
                                    n_landmarks
                                ))
                                .size(theme::FONT_META),
                            )
                            .on_hover_text(tr(
                                lang,
                                "Exam spots created from landmarks become click-the-spot questions.",
                                "Điểm mốc loại “Điểm thi” sẽ thành câu hỏi nhấp đúng vị trí.",
                            ));
                        }
                    });

                    // penalty ratio: shown as percent of body height plus cm
                    if cfg.kind == ExamKind::Locate {
                        ui.add_space(8.0);
                        let mut inv = if cfg.penalty_ratio > 1e-4 {
                            (1.0 / cfg.penalty_ratio).round() as i32
                        } else {
                            100
                        };
                        inv = inv.clamp(5, 100);
                        ui.label(
                            RichText::new(tr(lang, "Landmark tolerance", "Dung sai điểm mốc"))
                                .size(theme::FONT_BODY)
                                .strong()
                                .family(theme::semibold_family())
                                .color(theme::TEXT),
                        );
                        ui.add_space(2.0);
                        ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(160.0);
                        if ui
                            .add(egui::Slider::new(&mut inv, 5..=100).show_value(false))
                            .on_hover_text(tr(
                                lang,
                                "Correct if the placed dot is closer than body height / N to the landmark.",
                                "Đúng nếu điểm đặt cách điểm mốc ít hơn chiều cao cơ thể / N.",
                            ))
                            .changed()
                        {
                            cfg.penalty_ratio = 1.0 / inv as f32;
                        }
                        let ratio = 1.0 / inv as f32;
                        let cm = anatomy.body_height_m * ratio * 100.0;
                        ui.label(
                            RichText::new(format!(
                                "{} {:.1}% {} (≈ {:.0} cm)",
                                tr(lang, "Within", "Trong"),
                                ratio * 100.0,
                                tr(lang, "of body height", "chiều cao cơ thể"),
                                cm
                            ))
                            .size(theme::FONT_META)
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::ACCENT_SOFT),
                        );
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "A placed dot counts as correct inside this radius.",
                                "Điểm đặt trong bán kính này được tính là đúng.",
                            ))
                            .size(theme::FONT_MICRO)
                            .color(theme::TEXT_DIM),
                        );
                    }

                    // ---- timer ---------------------------------------------
                    ui.add_space(8.0);
                    theme::section_label(ui, tr(lang, "Timer", "Hẹn giờ"));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("timer_mode_combo")
                            .width(170.0)
                            .selected_text(match cfg.timer_mode {
                                TimerMode::None => tr(lang, "No timer", "Không hẹn giờ"),
                                TimerMode::Total => tr(lang, "Total exam time", "Tổng thời gian"),
                                TimerMode::PerQuestion => {
                                    tr(lang, "Per question", "Mỗi câu hỏi")
                                }
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut cfg.timer_mode,
                                    TimerMode::None,
                                    tr(lang, "No timer", "Không hẹn giờ"),
                                );
                                ui.selectable_value(
                                    &mut cfg.timer_mode,
                                    TimerMode::Total,
                                    tr(lang, "Total exam time", "Tổng thời gian"),
                                );
                                ui.selectable_value(
                                    &mut cfg.timer_mode,
                                    TimerMode::PerQuestion,
                                    tr(lang, "Per question", "Mỗi câu hỏi"),
                                );
                            });
                        match cfg.timer_mode {
                            TimerMode::None => {}
                            TimerMode::Total => {
                                ui.add(
                                    egui::DragValue::new(&mut cfg.total_seconds)
                                        .range(30..=14400)
                                        .speed(5.0)
                                        .suffix(if lang == Lang::Vi { " giây" } else { " s" }),
                                );
                                let m = cfg.total_seconds / 60;
                                let s = cfg.total_seconds % 60;
                                ui.label(
                                    RichText::new(format!("{m}:{s:02}"))
                                        .size(theme::FONT_META)
                                        .color(theme::TEXT_DIM),
                                );
                            }
                            TimerMode::PerQuestion => {
                                ui.add(
                                    egui::DragValue::new(&mut cfg.per_question_seconds)
                                        .range(3..=600)
                                        .speed(1.0)
                                        .suffix(if lang == Lang::Vi { " giây" } else { " s" }),
                                );
                            }
                        }
                    });
                });

            // ---- footer: live structure count + start ---------------------
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
            let mut snap = cfg.clone();
            snap.spec_checked = spec_checked.iter().cloned().collect();
            let pool = exam::collect_pool(anatomy, &snap, landmarks);
            let n_struct = pool.structures.len();
            let n_land = pool.landmark_ids.len();
            let spots_allowed = snap.kind == ExamKind::Locate;
            ui.horizontal(|ui| {
                let total = n_struct + n_land;
                let counts = if spots_allowed {
                    format!(
                        "{} {n_struct} · {} {n_land}",
                        tr(lang, "structures", "cấu trúc"),
                        tr(lang, "exam spots", "điểm thi"),
                    )
                } else {
                    format!("{} {n_struct}", tr(lang, "structures", "cấu trúc"))
                };
                ui.label(
                    RichText::new(format!(
                        "{}: {total}   ({counts})",
                        tr(lang, "Questions", "Số câu hỏi"),
                    ))
                    .size(theme::FONT_BODY)
                    .strong()
                    .family(theme::semibold_family())
                    .color(if total > 0 {
                        theme::ACCENT_SOFT
                    } else {
                        theme::ERR_COLOR
                    }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let start = theme::primary_button(
                        RichText::new(tr(lang, "Start exam", "Bắt đầu"))
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::ON_ACCENT),
                    );
                    if ui
                        .add_enabled(total > 0, start)
                        .on_hover_text(tr(
                            lang,
                            "Start the exam. The scene resets to default first.",
                            "Bắt đầu bài kiểm tra. Cảnh sẽ được đặt lại mặc định trước.",
                        ))
                        .clicked()
                    {
                        action = SetupAction::Start;
                    }
                    if ui.button(tr(lang, "Cancel", "Huỷ")).clicked() {
                        action = SetupAction::Close;
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                action = SetupAction::Close;
            }
        });

        match action {
            SetupAction::None => {}
            SetupAction::Close => {
                self.exam_dialog_open = false;
            }
            SetupAction::SelectPreset(i) => {
                if i < 0 {
                    self.preset_idx = None;
                    self.preset_base = None;
                } else {
                    self.apply_preset(i as usize);
                }
            }
            SetupAction::ToggleMode(m) => self.toggle_mode(m),
            SetupAction::ToggleSystem(s) => self.toggle_system(s),
            SetupAction::SystemSelectAll => self.system_select_all(),
            SetupAction::SystemDeselectAll => self.system_deselect_all(),
            SetupAction::SpecSelectAll => self.spec_select_all(),
            SetupAction::SpecClearAll => self.spec_clear_all(),
            SetupAction::SaveAs => {
                let base = self
                    .preset_idx
                    .and_then(|i| self.store.presets.get(i))
                    .map(|p| format!("{} copy", p.name))
                    .unwrap_or_else(|| "My exam".to_owned());
                self.exam_prompt = ExamPrompt::SaveAs {
                    name: base,
                    start_after: false,
                };
            }
            SetupAction::Rename => {
                if let Some(p) = self.preset_idx.and_then(|i| self.store.presets.get(i)) {
                    self.exam_prompt = ExamPrompt::Rename {
                        name: p.name.clone(),
                    };
                }
            }
            SetupAction::Delete => {
                if let Some(idx) = self.preset_idx {
                    self.delete_preset(idx);
                }
            }
            SetupAction::Start => self.try_start_exam(),
        }
    }

    fn ui_save_prompt(&mut self, ctx: &egui::Context) {
        let prompt = std::mem::take(&mut self.exam_prompt);
        if matches!(prompt, ExamPrompt::None) {
            return;
        }
        let lang = self.lang;
        let mut cancel = false;
        let mut confirm = false;
        let mut name = match &prompt {
            ExamPrompt::SaveAs { name, .. } | ExamPrompt::Rename { name } => name.clone(),
            ExamPrompt::None => String::new(),
        };
        let is_rename = matches!(prompt, ExamPrompt::Rename { .. });
        let start_after = matches!(prompt, ExamPrompt::SaveAs { start_after: true, .. });
        let max_w = (ctx.content_rect().width() - 36.0).max(280.0);
        let mut prompt = prompt;
        let _ = &mut prompt;
        egui::Modal::new(egui::Id::unique("exam_prompt_modal")).show(ctx, |ui| {
            ui.set_width(420.0f32.min(max_w));
            let title = if is_rename {
                tr(lang, "Rename preset", "Đổi tên mẫu đề")
            } else {
                tr(lang, "Save preset as", "Lưu mẫu đề thành")
            };
            if modal_header(ui, lang, title) {
                cancel = true;
            }
            ui.label(
                RichText::new(if is_rename {
                    tr(lang, "New preset name", "Tên mẫu đề mới")
                } else {
                    tr(lang, "Preset name", "Tên mẫu đề")
                })
                .size(theme::FONT_META)
                .color(theme::TEXT_DIM),
            );
            let resp = ui.add(
                TextEdit::singleline(&mut name)
                    .hint_text(tr(lang, "e.g. Upper limb — bones", "vd. Chi trên — xương"))
                    .desired_width(f32::INFINITY),
            );
            if !resp.has_focus() && !resp.lost_focus() {
                resp.request_focus();
            }
            crate::android_ime::note_focus(ui.ctx(), &resp, &mut name);
            let trimmed = trim_name(&name);
            if trimmed.is_empty() {
                ui.label(
                    RichText::new(tr(lang, "Enter a name.", "Hãy nhập tên."))
                        .size(theme::FONT_MICRO)
                        .color(theme::ERR_COLOR),
                );
            }
            ui.add_space(8.0);
            let (c, o) = confirm_buttons(
                ui,
                lang,
                tr(lang, "Cancel", "Huỷ"),
                if is_rename {
                    tr(lang, "Rename", "Đổi tên")
                } else {
                    tr(lang, "Save", "Lưu")
                },
                !trimmed.is_empty(),
                false,
            );
            if c {
                cancel = true;
            }
            if o {
                confirm = true;
            }
            if ui.input(|i| i.key_pressed(Key::Enter)) && !trimmed.is_empty() {
                confirm = true;
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancel = true;
            }
        });
        if confirm {
            let name = trim_name(&name);
            if is_rename {
                if let Some(idx) = self.preset_idx {
                    if let Some(p) = self.store.presets.get_mut(idx) {
                        p.name = name;
                    }
                    self.save_store();
                }
            } else {
                let mut cfg = self.snapshot_config();
                cfg.spec_checked.sort();
                let idx = self.store.presets.len();
                self.store.presets.push(ExamPreset {
                    name,
                    config: cfg.clone(),
                });
                self.preset_idx = Some(idx);
                self.preset_base = Some(cfg);
                self.save_store();
                if start_after {
                    self.begin_exam();
                }
            }
            self.exam_prompt = ExamPrompt::None;
        } else if cancel {
            self.exam_prompt = ExamPrompt::None;
        } else {
            // Still open: put the edited fields back.
            match &mut prompt {
                ExamPrompt::SaveAs { name: n, .. } | ExamPrompt::Rename { name: n } => {
                    *n = name;
                }
                ExamPrompt::None => {}
            }
            self.exam_prompt = prompt;
        }
    }

    fn ui_start_confirm(&mut self, ctx: &egui::Context) {
        if !self.confirm_start_save {
            return;
        }
        let lang = self.lang;
        let has_preset = self.preset_idx.is_some();
        let mut save = false;
        let mut start_anyway = false;
        let mut cancel = false;
        let max_w = (ctx.content_rect().width() - 36.0).max(280.0);
        egui::Modal::new(egui::Id::unique("exam_start_confirm_modal")).show(ctx, |ui| {
            ui.set_width(460.0f32.min(max_w));
            if modal_header(
                ui,
                lang,
                tr(lang, "Save this exam setup?", "Lưu thiết lập bài kiểm tra?"),
            ) {
                cancel = true;
            }
            ui.label(
                RichText::new(if has_preset {
                    tr(
                        lang,
                        "This preset has unsaved changes. Save it as a new preset before starting, or start without saving.",
                        "Mẫu đề này có thay đổi chưa lưu. Hãy lưu thành mẫu đề mới trước khi bắt đầu, hoặc bắt đầu không lưu.",
                    )
                } else {
                    tr(
                        lang,
                        "This exam setup is not saved as a preset yet. Save it before starting, or start without saving.",
                        "Thiết lập bài kiểm tra này chưa được lưu thành mẫu đề. Hãy lưu trước khi bắt đầu, hoặc bắt đầu không lưu.",
                    )
                })
                .size(theme::FONT_BODY)
                .color(theme::TEXT),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button(tr(lang, "Cancel", "Huỷ")).clicked() {
                    cancel = true;
                }
                if ui
                    .button(tr(lang, "Start without saving", "Bắt đầu không lưu"))
                    .clicked()
                {
                    start_anyway = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = theme::primary_button(
                        RichText::new(tr(lang, "Save preset…", "Lưu mẫu đề…"))
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::ON_ACCENT),
                    );
                    if ui.add(b).clicked() {
                        save = true;
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                cancel = true;
            }
        });
        if save {
            let base = self
                .preset_idx
                .and_then(|i| self.store.presets.get(i))
                .map(|p| format!("{} copy", p.name))
                .unwrap_or_else(|| "My exam".to_owned());
            self.exam_prompt = ExamPrompt::SaveAs {
                name: base,
                start_after: true,
            };
        } else if start_anyway {
            self.confirm_start_save = false;
            self.begin_exam();
        } else if cancel {
            self.confirm_start_save = false;
        }
    }

    fn ui_exit_confirm(&mut self, ctx: &egui::Context) {
        let Some(exam) = self.exam.as_ref() else {
            return;
        };
        if !exam.exit_confirm {
            return;
        }
        let lang = self.lang;
        let mut close = false;
        let mut exit = false;
        let max_w = (ctx.content_rect().width() - 36.0).max(280.0);
        egui::Modal::new(egui::Id::unique("exam_exit_confirm_modal")).show(ctx, |ui| {
            ui.set_width(420.0f32.min(max_w));
            if modal_header(ui, lang, tr(lang, "Exit exam?", "Thoát bài kiểm tra?")) {
                close = true;
            }
            ui.label(
                RichText::new(tr(
                    lang,
                    "Your current answers and progress in this exam session will be lost.",
                    "Các câu trả lời và tiến độ hiện tại của bài kiểm tra sẽ bị mất.",
                ))
                .size(theme::FONT_BODY)
                .color(theme::TEXT),
            );
            ui.add_space(12.0);
            let (c, o) = confirm_buttons(
                ui,
                lang,
                tr(lang, "Keep studying", "Tiếp tục làm bài"),
                tr(lang, "Exit exam", "Thoát bài thi"),
                true,
                true,
            );
            if c {
                close = true;
            }
            if o {
                exit = true;
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
        });
        if exit {
            self.exit_exam();
        } else if close {
            if let Some(exam) = self.exam.as_mut() {
                exam.exit_confirm = false;
            }
        }
    }
}
