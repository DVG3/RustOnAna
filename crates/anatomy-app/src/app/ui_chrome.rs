//! Top toolbar and the left study sidebar: search, system chips, filters,
//! breadcrumb and the virtualized taxonomy tree.

use super::{App, NavMode, Tool, reset_scene};
use crate::theme::{self, tr};
use crate::tree::{self, TreeRow};
use anatomy_core::Lang;
use eframe::egui::{
    self, Align, Color32, CursorIcon, Layout, RichText, ScrollArea, Stroke, Vec2,
};

enum TreeAction {
    ToggleExpand(u32),
    SetNodeVisible(u32, bool),
    ToggleVisible(u32),
    Select(u32, bool),
}

impl App {
    pub fn ui_topbar(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let compact = ui.available_width() < 980.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = if compact { 4.0 } else { 6.0 };
            ui.label(
                RichText::new("RustOnAna")
                    .size(if compact { 16.0 } else { 18.0 })
                    .strong()
                    .color(theme::ACCENT),
            );
            if !compact {
                ui.label(
                    RichText::new(tr(lang, "3D Anatomy", "Giải phẫu 3D"))
                        .size(12.0)
                        .color(theme::TEXT_DIM),
                );
            }
            ui.add_space(if compact { 2.0 } else { 8.0 });
            ui.separator();
            ui.add_space(if compact { 2.0 } else { 6.0 });

            let exam = self.exam_active();
            for tool in Tool::ALL {
                let allowed = !exam || matches!(tool, Tool::Select | Tool::Knife);
                let active = self.tool == tool;
                let fg = if active {
                    Color32::from_rgb(24, 18, 6)
                } else if allowed {
                    theme::TEXT
                } else {
                    theme::TEXT_DIM
                };
                let text = if compact {
                    tool.glyph().to_string()
                } else {
                    format!("{}  {}", tool.glyph(), tool.label(lang))
                };
                let btn = egui::Button::new(RichText::new(text).size(13.0).strong().color(fg))
                    .fill(if active { theme::ACCENT } else { theme::BG_CARD })
                    .stroke(Stroke::new(
                        1.0,
                        if active { theme::ACCENT_SOFT } else { theme::BORDER },
                    ))
                    .corner_radius(7)
                    .min_size(Vec2::new(if compact { 32.0 } else { 0.0 }, 30.0));
                let resp = ui
                    .add_enabled(allowed, btn)
                    .on_hover_text(format!("{}  ({})", tool.label(lang), tool.hint(lang)));
                if resp.clicked() {
                    self.set_tool(tool);
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(exam) = &self.exam {
                    let finished = exam.session.phase == crate::exam::Phase::Finished;
                    let label = if finished {
                        tr(lang, "Back to study", "Quay lại học")
                    } else {
                        tr(lang, "Exit exam", "Thoát bài thi")
                    };
                    let btn = egui::Button::new(RichText::new(label).strong().color(theme::TEXT))
                        .fill(Color32::from_rgb(70, 32, 36))
                        .stroke(Stroke::new(1.0, theme::ERR_COLOR))
                        .corner_radius(7)
                        .min_size(Vec2::new(0.0, 30.0));
                    if ui.add(btn).clicked() {
                        if finished {
                            self.exit_exam();
                        } else if let Some(exam) = self.exam.as_mut() {
                            exam.exit_confirm = true;
                        }
                    }
                } else {
                    let start = theme::primary_button(
                        RichText::new(tr(lang, "Exam", "Kiểm tra"))
                            .strong()
                            .color(Color32::from_rgb(24, 18, 6)),
                    );
                    if ui
                        .add(start)
                        .on_hover_text(tr(
                            lang,
                            "Open the exam setup dialog",
                            "Mở hộp thoại tạo bài kiểm tra",
                        ))
                        .clicked()
                    {
                        self.exam_dialog_open = true;
                    }
                    let settings_hint = tr(
                        lang,
                        "Render settings (colors, performance, contours, cavity darkening, contrast)",
                        "Cài đặt hiển thị (màu, hiệu năng, viền nét, làm tối hốc, độ tương phản)",
                    );
                    if compact {
                        if ui
                            .button(RichText::new("⚙").size(15.0))
                            .on_hover_text(settings_hint)
                            .clicked()
                        {
                            self.show_settings = true;
                        }
                    } else if ui
                        .button(tr(lang, "Settings", "Cài đặt"))
                        .on_hover_text(settings_hint)
                        .clicked()
                    {
                        self.show_settings = true;
                    }
                    let about_hint = tr(
                        lang,
                        "About this app and model credits",
                        "Thông tin ứng dụng và bản quyền mô hình",
                    );
                    if compact {
                        if ui
                            .button(RichText::new("ⓘ").size(15.0))
                            .on_hover_text(about_hint)
                            .clicked()
                        {
                            self.show_about = true;
                        }
                    } else if ui
                        .button(tr(lang, "About", "Giới thiệu"))
                        .on_hover_text(about_hint)
                        .clicked()
                    {
                        self.show_about = true;
                    }
                }

                let lang_label = if lang == Lang::Vi { "VI" } else { "EN" };
                if ui
                    .add(
                        egui::Button::new(RichText::new(lang_label).strong().color(theme::ACCENT_SOFT))
                            .fill(theme::ACCENT_DARK)
                            .stroke(Stroke::new(1.0, theme::ACCENT))
                            .corner_radius(7)
                            .min_size(Vec2::new(36.0, 30.0)),
                    )
                    .on_hover_text(tr(
                        lang,
                        "Switch language (English / Tiếng Việt)",
                        "Đổi ngôn ngữ (English / Tiếng Việt)",
                    ))
                    .clicked()
                {
                    self.lang = self.lang.toggle();
                    self.save_store();
                }

                if let Some(exam) = &self.exam {
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            (exam.session.index + 1).min(exam.session.total_questions()),
                            exam.session.total_questions()
                        ))
                        .size(12.5)
                        .strong()
                        .color(theme::ACCENT_SOFT),
                    );
                } else {
                    let reset_hint = tr(
                        lang,
                        "Reset camera and show every anatomy structure (reference helpers stay hidden)",
                        "Đặt lại camera và hiện toàn bộ cấu trúc giải phẫu (ẩn đường/mặt phẳng tham chiếu)",
                    );
                    let reset_clicked = if compact {
                        ui.button(RichText::new("⟲").size(15.0))
                            .on_hover_text(reset_hint)
                            .clicked()
                    } else {
                        ui.button(tr(lang, "Reset view", "Đặt lại góc nhìn"))
                            .on_hover_text(reset_hint)
                            .clicked()
                    };
                    if reset_clicked {
                        self.cam.reset();
                        if let Some(data) = self.data.as_ref() {
                            reset_scene(data.anatomy(), &mut self.scene);
                        } else {
                            self.scene.show_all();
                            self.scene.select(None);
                        }
                        self.reapply_levels_after_reset();
                    }
                    if !compact {
                        if let Some(data) = &self.data {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {:.2}M △",
                                    data.pack.anatomy.structures.len(),
                                    data.total_triangles as f64 / 1_000_000.0
                                ))
                                .size(11.5)
                                .color(theme::TEXT_DIM),
                            );
                        }
                    }
                }
            });
        });
    }

    pub fn ui_sidebar(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;

        // ---- display mode: Tree ⇄ Levels -----------------------------------
        let has_levels = self
            .data
            .as_ref()
            .map(|d| d.anatomy().has_detail_levels())
            .unwrap_or(false);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    self.nav_mode == NavMode::Tree,
                    RichText::new(tr(lang, "Tree", "Cây phân loại")).size(12.0),
                )
                .clicked()
                && self.nav_mode != NavMode::Tree
            {
                self.nav_mode = NavMode::Tree;
                self.save_store();
            }
            let lvl_resp = ui
                .add_enabled_ui(has_levels, |ui| {
                    ui.selectable_label(
                        self.nav_mode == NavMode::Levels,
                        RichText::new(tr(lang, "Levels", "Mức độ chi tiết")).size(12.0),
                    )
                })
                .inner;
            let lvl_resp = if has_levels {
                lvl_resp
            } else {
                lvl_resp.on_hover_text(tr(
                    lang,
                    "This pack has no detail-level data",
                    "Gói này chưa có dữ liệu mức độ chi tiết",
                ))
            };
            if lvl_resp.clicked() && self.nav_mode != NavMode::Levels {
                self.nav_mode = NavMode::Levels;
                self.save_store();
            }
        });
        ui.add_space(2.0);

        // ---- search box ---------------------------------------------------
        ui.horizontal(|ui| {
            let has_text = !self.search_query.is_empty();
            let width = ui.available_width() - if has_text { 30.0 } else { 0.0 };
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text(tr(lang, "Search structures (EN / VI)…", "Tìm cấu trúc (EN / VI)…"))
                    .desired_width(width),
            );
            if resp.changed() {
                self.search_dirty = true;
            }
            if has_text && ui.small_button("✕").clicked() {
                self.search_query.clear();
                self.search_dirty = true;
            }
        });

        // ---- Levels mode: detail panel (search results stay available) ------
        if self.nav_mode == NavMode::Levels {
            if !self.search_query.trim().is_empty() {
                self.ui_search_results(ui);
            } else {
                self.ui_levels_panel(ui);
            }
            return;
        }

        // ---- system chips -------------------------------------------------
        let systems: Vec<(u16, String)> = match &self.data {
            Some(d) => d
                .anatomy()
                .systems
                .iter()
                .enumerate()
                .map(|(i, s)| (i as u16, s.name(lang).to_string()))
                .collect(),
            None => Vec::new(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
            for (i, name) in systems {
                let sel = self.filter_systems.contains(&i);
                let btn = egui::Button::new(
                    RichText::new(name)
                        .size(11.5)
                        .color(if sel { theme::ACCENT_SOFT } else { theme::TEXT_DIM }),
                )
                .fill(if sel { theme::ACCENT_DARK } else { theme::BG_CARD })
                .stroke(Stroke::new(1.0, if sel { theme::ACCENT } else { theme::BORDER }))
                .corner_radius(12)
                .min_size(Vec2::new(0.0, 22.0));
                if ui.add(btn).clicked() {
                    if sel {
                        self.filter_systems.remove(&i);
                    } else {
                        self.filter_systems.insert(i);
                    }
                    self.search_dirty = true;
                }
            }
        });

        // ---- filters ------------------------------------------------------
        ui.horizontal(|ui| {
            if ui
                .checkbox(
                    &mut self.only_visible,
                    RichText::new(tr(lang, "Only visible structures", "Chỉ cấu trúc đang hiện")).size(12.0),
                )
                .changed()
            {
                self.search_dirty = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cur = match self.depth_limit {
                    0 => tr(lang, "Full", "Đầy đủ").to_string(),
                    n => n.to_string(),
                };
                egui::ComboBox::from_id_salt("depth_select")
                    .width(118.0)
                    .selected_text(
                        RichText::new(format!("{}: {}", tr(lang, "Depth", "Độ sâu"), cur)).size(12.0),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.depth_limit, 0, tr(lang, "Full tree", "Toàn bộ cây"));
                        for d in 1..=5usize {
                            ui.selectable_value(&mut self.depth_limit, d, format!("{d}"));
                        }
                    });
            });
        });

        // ---- breadcrumb of selected structure ------------------------------
        if let Some(sel) = self.scene.selected {
            if let Some(data) = self.data.as_ref() {
                let anatomy = data.anatomy();
                if let Some(s) = anatomy.structures.get(sel as usize) {
                    let path: Vec<(u32, String)> = anatomy
                        .node_path(s.node)
                        .into_iter()
                        .map(|n| (n, anatomy.node_name(n, lang)))
                        .collect();
                    let sname = anatomy.structure_name(sel, lang);
                    let mut expand_node: Option<u32> = None;
                    egui::Frame::NONE
                        .fill(theme::BG_CARD)
                        .corner_radius(7)
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
                                for (node, name) in &path {
                                    let r = ui.add(
                                        egui::Button::new(
                                            RichText::new(name).size(11.0).color(theme::TEXT_DIM),
                                        )
                                        .frame(false)
                                        .small(),
                                    );
                                    if r.clicked() {
                                        expand_node = Some(*node);
                                    }
                                    ui.label(RichText::new("›").size(11.0).color(theme::TEXT_DIM));
                                }
                                ui.label(
                                    RichText::new(&sname)
                                        .size(11.5)
                                        .strong()
                                        .color(theme::ACCENT_SOFT),
                                );
                            });
                        });
                    if let Some(n) = expand_node {
                        tree::expand_ancestors(anatomy, n, &mut self.tree_expanded);
                    }
                }
            }
        }

        ui.add_space(2.0);
        ui.separator();

        // ---- search results or tree ----------------------------------------
        if !self.search_query.trim().is_empty() {
            self.ui_search_results(ui);
            return;
        }

        // ---- taxonomy tree -------------------------------------------------
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let filter = if self.filter_systems.is_empty() {
            None
        } else {
            Some(&self.filter_systems)
        };
        let rows = tree::flatten(
            data.anatomy(),
            &self.tree_expanded,
            self.depth_limit,
            filter,
        );
        let vis_counts = tree::visibility_counts(data.anatomy(), &self.scene);
        let mut actions: Vec<TreeAction> = Vec::new();
        let mut hovered: Option<u32> = None;
        ScrollArea::vertical()
            .id_salt("taxonomy_tree")
            .auto_shrink([false, false])
            .show_rows(ui, 25.0, rows.len(), |ui, range| {
                for i in range {
                    match rows[i] {
                        TreeRow::Node {
                            node,
                            depth,
                            has_children,
                            expanded,
                            flat,
                            count,
                        } => {
                            let Some(data) = self.data.as_ref() else {
                                continue;
                            };
                            let anatomy = data.anatomy();
                            let name = anatomy.node_name(node, lang);
                            let (vis, total) = vis_counts
                                .get(node as usize)
                                .copied()
                                .unwrap_or((0, 0));
                            let is_root = depth == 0;
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.horizontal(|ui| {
                                    ui.add_space(2.0 + depth as f32 * 13.0);
                                    if has_children {
                                        let arrow = if expanded { "▾" } else { "▸" };
                                        let r = ui.add(
                                            egui::Button::new(
                                                RichText::new(arrow)
                                                    .size(11.0)
                                                    .color(theme::TEXT_DIM),
                                            )
                                            .frame(false)
                                            .min_size(Vec2::new(16.0, 18.0)),
                                        );
                                        if r.clicked() {
                                            actions.push(TreeAction::ToggleExpand(node));
                                        }
                                    } else {
                                        ui.add_space(18.0);
                                    }
                                    let glyph = if total == 0 || vis == 0 {
                                        "○"
                                    } else if vis == total {
                                        "◉"
                                    } else {
                                        "◐"
                                    };
                                    let gc = if total > 0 && vis == total {
                                        theme::INFO_COLOR
                                    } else {
                                        theme::TEXT_DIM
                                    };
                                    let er = ui
                                        .add(
                                            egui::Button::new(RichText::new(glyph).size(11.5).color(gc))
                                                .frame(false)
                                                .min_size(Vec2::new(16.0, 18.0)),
                                        )
                                        .on_hover_text(tr(
                                            lang,
                                            "Click to show / hide this folder",
                                            "Nhấp để hiện / ẩn thư mục này",
                                        ));
                                    if er.clicked() {
                                        actions.push(TreeAction::SetNodeVisible(node, vis != total));
                                    }
                                    let color = if is_root {
                                        theme::ACCENT_SOFT
                                    } else {
                                        theme::TEXT
                                    };
                                    let label = if flat && has_children {
                                        format!("{name}  ({count} ⋯)")
                                    } else {
                                        format!("{name}  ({count})")
                                    };
                                    let lr = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(label)
                                                    .size(if is_root { 13.5 } else { 12.5 })
                                                    .strong()
                                                    .color(color),
                                            )
                                            .sense(egui::Sense::click())
                                            .truncate(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if lr.clicked() && has_children {
                                        actions.push(TreeAction::ToggleExpand(node));
                                    }
                                });
                            });
                        }
                        TreeRow::Structure { id, depth, .. } => {
                            let Some(data) = self.data.as_ref() else {
                                continue;
                            };
                            let anatomy = data.anatomy();
                            let Some(s) = anatomy.structures.get(id as usize) else {
                                continue;
                            };
                            let name = anatomy.structure_name(id, lang);
                            let selected = self.scene.selected == Some(id);
                            let visible = self.scene.is_visible(id);
                            let variant = s.variant;
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.horizontal(|ui| {
                                    ui.add_space(2.0 + depth as f32 * 13.0);
                                    ui.add_space(18.0);
                                    let glyph = if visible { "◉" } else { "○" };
                                    let gc = if visible {
                                        theme::INFO_COLOR
                                    } else {
                                        theme::TEXT_DIM
                                    };
                                    let er = ui
                                        .add(
                                            egui::Button::new(RichText::new(glyph).size(11.0).color(gc))
                                                .frame(false)
                                                .min_size(Vec2::new(16.0, 18.0)),
                                        )
                                        .on_hover_text(tr(lang, "Show / hide", "Hiện / ẩn"));
                                    if er.clicked() {
                                        actions.push(TreeAction::ToggleVisible(id));
                                    }
                                    let text_color = if selected {
                                        theme::ACCENT_SOFT
                                    } else if !visible {
                                        theme::TEXT_DIM
                                    } else if variant {
                                        Color32::from_rgb(196, 181, 253)
                                    } else {
                                        theme::TEXT
                                    };
                                    let mut rich = RichText::new(name).size(12.5).color(text_color);
                                    if selected {
                                        rich = rich.strong();
                                    }
                                    let lr = ui
                                        .add(
                                            egui::Label::new(rich)
                                                .sense(egui::Sense::click())
                                                .truncate(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if lr.hovered() {
                                        hovered = Some(id);
                                    }
                                    if lr.clicked() {
                                        actions.push(TreeAction::Select(id, false));
                                    }
                                    if lr.double_clicked() {
                                        actions.push(TreeAction::Select(id, true));
                                    }
                                    if variant {
                                        ui.label(
                                            RichText::new("var")
                                                .size(9.5)
                                                .color(Color32::from_rgb(167, 139, 250)),
                                        );
                                    }
                                });
                            });
                        }
                    }
                }
            });

        if let Some(h) = hovered {
            self.scene.set_hovered(Some(h));
        }
        for act in actions {
            match act {
                TreeAction::ToggleExpand(n) => {
                    if !self.tree_expanded.remove(&n) {
                        self.tree_expanded.insert(n);
                    }
                }
                TreeAction::SetNodeVisible(n, vis) => {
                    if let Some(data) = self.data.as_ref() {
                        let anatomy = data.anatomy();
                        self.scene.set_node_visible(anatomy, n, vis);
                    }
                }
                TreeAction::ToggleVisible(id) => self.scene.toggle_visible(id),
                TreeAction::Select(id, focus) => {
                    self.select_structure(id, focus);
                    if focus {
                        self.tool = Tool::Select;
                    }
                }
            }
        }
    }

    fn ui_search_results(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        self.refresh_search();
        ui.label(
            RichText::new(format!(
                "{} {}",
                self.search_results.len(),
                tr(lang, "results", "kết quả")
            ))
            .size(11.5)
            .color(theme::TEXT_DIM),
        );
        let hits = self.search_results.clone();
        let mut pick: Option<(u32, bool)> = None;
        ScrollArea::vertical()
            .id_salt("search_results")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for hit in &hits {
                    let Some(data) = self.data.as_ref() else {
                        break;
                    };
                    let anatomy = data.anatomy();
                    let Some(s) = anatomy.structures.get(hit.structure as usize) else {
                        continue;
                    };
                    let name = anatomy.structure_name(hit.structure, lang);
                    let sys: String = s
                        .systems
                        .iter()
                        .filter_map(|&i| anatomy.systems.get(i as usize))
                        .map(|x| x.name(lang))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let selected = self.scene.selected == Some(hit.structure);
                    let color = if selected {
                        theme::ACCENT_SOFT
                    } else if !self.scene.is_visible(hit.structure) {
                        theme::TEXT_DIM
                    } else {
                        theme::TEXT
                    };
                    let prefix = if selected { "● " } else { "" };
                    let resp = ui
                        .add(
                            egui::Label::new(
                                RichText::new(format!("{prefix}{name}")).size(13.0).color(color),
                            )
                            .sense(egui::Sense::click())
                            .wrap(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if resp.clicked() {
                        pick = Some((hit.structure, false));
                    }
                    if resp.double_clicked() {
                        pick = Some((hit.structure, true));
                    }
                    ui.label(RichText::new(&sys).size(10.5).color(theme::TEXT_DIM));
                    ui.add_space(2.0);
                }
            });
        if let Some((id, focus)) = pick {
            self.select_structure(id, focus);
            if focus {
                self.tool = Tool::Select;
            }
            self.search_query.clear();
        }
    }

    fn ui_levels_panel(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let rows: Vec<(usize, String, [usize; 5], usize)> = {
            let Some(data) = self.data.as_ref() else {
                return;
            };
            let anatomy = data.anatomy();
            if !anatomy.has_detail_levels() {
                ui.label(tr(
                    lang,
                    "This pack has no detail-level data. Use Tree mode.",
                    "Gói này chưa có dữ liệu mức độ chi tiết. Hãy dùng chế độ Cây phân loại.",
                ));
                return;
            }
            anatomy
                .systems
                .iter()
                .enumerate()
                .map(|(si, sys)| {
                    let mut added = [0usize; 5];
                    let mut total = 0usize;
                    for s in &anatomy.structures {
                        if s.systems.contains(&(si as u16)) {
                            let l = s.detail_level.clamp(1, 5) as usize;
                            added[l - 1] += 1;
                            total += 1;
                        }
                    }
                    let mut cum = [0usize; 5];
                    let mut acc = 0;
                    for i in 0..5 {
                        acc += added[i];
                        cum[i] = acc;
                    }
                    (si, sys.name(lang).to_string(), cum, total)
                })
                .collect()
        };

        ui.label(
            RichText::new(tr(lang, "Detail levels", "Mức độ chi tiết"))
                .size(13.0)
                .strong(),
        );
        ui.label(
            RichText::new(tr(
                lang,
                "0 = hidden, 1 = overview, 5 = full. Shared with Tree mode and Knife/Fade/Isolate.",
                "0 = ẩn hệ, 1 = khái quát, 5 = đầy đủ. Dùng chung với Cây phân loại và Dao mổ/Làm mờ/Cô lập.",
            ))
            .size(11.0)
            .color(theme::TEXT_DIM),
        );
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .small_button(tr(lang, "Off L0", "Tắt L0"))
                .clicked()
            {
                self.set_all_system_levels(0);
            }
            if ui
                .small_button(tr(lang, "Basic L1", "Cơ bản L1"))
                .clicked()
            {
                self.set_all_system_levels(1);
            }
            if ui
                .small_button(tr(lang, "Medium L3", "Trung bình L3"))
                .clicked()
            {
                self.set_all_system_levels(3);
            }
            if ui
                .small_button(tr(lang, "Full L5", "Đầy đủ L5"))
                .clicked()
            {
                self.set_all_system_levels(5);
            }
        });
        ui.separator();

        let mut change: Option<(usize, u8)> = None;
        ScrollArea::vertical()
            .id_salt("levels_panel")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (si, name, cum, total) in &rows {
                    let cur = self.system_level(*si);
                    let cur_idx = cur.clamp(0, 5) as usize;
                    let visible_count = if cur_idx == 0 { 0 } else { cum[cur_idx - 1] };
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [112.0, 18.0],
                            egui::Label::new(
                                RichText::new(name).size(11.5).color(theme::TEXT),
                            )
                            .truncate(),
                        )
                        .on_hover_text(format!("L{} · {}/{}", cur, visible_count, total));
                        let text_w = 78.0;
                        let slider_w = (ui.available_width() - text_w).max(70.0);
                        let mut level = cur;
                        let resp = ui.add_sized(
                            [slider_w, 18.0],
                            egui::Slider::new(&mut level, 0..=5)
                                .show_value(false)
                                .step_by(1.0),
                        );
                        if resp.changed() && level != cur {
                            change = Some((*si, level));
                        }
                        ui.label(
                            RichText::new(format!("L{} · {}/{}", cur, visible_count, total))
                                .size(10.0)
                                .color(theme::TEXT_DIM),
                        );
                    });
                }
            });
        if let Some((si, lvl)) = change {
            self.set_system_level(si, lvl);
        }
    }
}
