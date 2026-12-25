//! Top toolbar and the left study sidebar: search, filters, mode tabs,
//! breadcrumb and the virtualized taxonomy tree.

use super::{App, NavMode, Tool};
use crate::icons::{self, Icon};
use crate::theme::{self, tr};
use crate::tree::{self, TreeRow};
use anatomy_core::Lang;
use eframe::egui::{
    self, Align, Color32, CursorIcon, FontFamily, FontId, Layout, RichText, ScrollArea, Stroke,
    UiBuilder, Vec2,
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
            ui.spacing_mut().item_spacing.x = if compact { 6.0 } else { 10.0 };
            ui.label(
                RichText::new("RustOnAna")
                    .size(theme::FONT_TITLE)
                    .strong()
                    .family(theme::semibold_family())
                    .color(theme::TEXT),
            );
            if !compact {
                ui.label(
                    RichText::new(tr(lang, "3D anatomy atlas", "Atlas giải phẫu 3D"))
                        .size(theme::FONT_META)
                        .color(theme::TEXT_DIM),
                );
            }

            let exam = self.exam_active();
            let tools: &[Tool] = if exam {
                &[Tool::Select, Tool::Knife]
            } else {
                &Tool::ALL
            };
            egui::Frame::NONE
                .fill(theme::BG_DEEP)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .corner_radius(theme::RADIUS_MD)
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        for &tool in tools {
                            let active = self.tool == tool;
                            let resp = theme::tool_button(
                                ui,
                                tool.icon(),
                                tool.label(lang),
                                active,
                                true,
                                compact,
                            )
                            .on_hover_text(format!(
                                "{} ({})  —  {}",
                                tool.label(lang),
                                tool.glyph(),
                                tool.hint(lang)
                            ));
                            if resp.clicked() {
                                self.set_tool(tool);
                            }
                        }
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = if compact { 4.0 } else { 6.0 };

                if self.exam.is_some() {
                    let finished = self
                        .exam
                        .as_ref()
                        .is_some_and(|e| e.session.phase == crate::exam::Phase::Finished);
                    let label = if finished {
                        tr(lang, "Back to study", "Quay lại học")
                    } else {
                        tr(lang, "Exit exam", "Thoát bài thi")
                    };
                    let btn = theme::danger_button(
                        RichText::new(label)
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::TEXT),
                    );
                    if ui.add(btn).clicked() {
                        if finished {
                            self.exit_exam();
                        } else if let Some(exam) = self.exam.as_mut() {
                            exam.exit_confirm = true;
                        }
                    }
                    if let Some(exam) = &self.exam {
                        let total = exam.session.total_questions();
                        let index = (exam.session.index + 1).min(total);
                        ui.label(
                            RichText::new(format!("{index} / {total}"))
                                .size(theme::FONT_META)
                                .strong()
                                .family(theme::semibold_family())
                                .color(theme::ACCENT_SOFT),
                        );
                    }
                } else {
                    let start = theme::primary_button(
                        RichText::new(tr(lang, "Exam", "Kiểm tra"))
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::ON_ACCENT),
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

                    if theme::icon_button(
                        ui,
                        Icon::PanelRight,
                        28.0,
                        theme::TEXT_DIM,
                        self.inspector_open,
                        true,
                    )
                    .on_hover_text(tr(lang, "Toggle details panel", "Bật/tắt bảng chi tiết"))
                    .clicked()
                    {
                        self.inspector_open = !self.inspector_open;
                    }

                    let more = theme::icon_button(
                        ui,
                        Icon::More,
                        28.0,
                        theme::TEXT_DIM,
                        false,
                        true,
                    )
                    .on_hover_text(tr(lang, "More", "Thêm"));
                    let mut open_settings = false;
                    let mut open_about = false;
                    egui::Popup::menu(&more).show(|ui| {
                        ui.set_min_width(164.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let settings = ui.add(
                            egui::Button::new(
                                RichText::new(tr(lang, "Settings", "Cài đặt"))
                                    .size(theme::FONT_BODY),
                            )
                            .frame(false)
                            .min_size(Vec2::new(150.0, 28.0)),
                        );
                        if settings.clicked() {
                            open_settings = true;
                            ui.close();
                        }
                        let about = ui.add(
                            egui::Button::new(
                                RichText::new(tr(lang, "About", "Giới thiệu"))
                                    .size(theme::FONT_BODY),
                            )
                            .frame(false)
                            .min_size(Vec2::new(150.0, 28.0)),
                        );
                        if about.clicked() {
                            open_about = true;
                            ui.close();
                        }
                    });
                    if open_settings {
                        self.show_settings = true;
                    }
                    if open_about {
                        self.show_about = true;
                    }
                }

                let lang_label = if lang == Lang::Vi { "VI" } else { "EN" };
                if theme::ghost_button(ui, None, lang_label, false, true)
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
            });
        });
    }

    pub fn ui_sidebar(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let has_levels = self
            .data
            .as_ref()
            .map(|d| d.anatomy().has_detail_levels())
            .unwrap_or(false);

        // ---- search box ---------------------------------------------------
        ui.horizontal(|ui| {
            let has_text = !self.search_query.is_empty();
            let width = ui.available_width() - if has_text { 24.0 } else { 0.0 };
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text(tr(lang, "Search structures (EN / VI)…", "Tìm cấu trúc (EN / VI)…"))
                    .desired_width(width),
            );
            if resp.changed() {
                self.search_dirty = true;
            }
            if has_text
                && theme::icon_button(ui, Icon::Close, 20.0, theme::TEXT_DIM, false, true).clicked()
            {
                self.search_query.clear();
                self.search_dirty = true;
            }
        });
        ui.add_space(6.0);

        // ---- mode switch + filters toggle ---------------------------------
        ui.horizontal(|ui| {
            egui::Frame::NONE
                .fill(theme::BG_DEEP)
                .stroke(Stroke::new(1.0, theme::BORDER))
                .corner_radius(theme::RADIUS_MD)
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        if theme::segment_button(
                            ui,
                            tr(lang, "Tree", "Cây phân loại"),
                            self.nav_mode == NavMode::Tree,
                            true,
                        )
                        .clicked()
                            && self.nav_mode != NavMode::Tree
                        {
                            self.nav_mode = NavMode::Tree;
                            self.save_store();
                        }
                        let lvl_resp = theme::segment_button(
                            ui,
                            tr(lang, "Levels", "Mức độ chi tiết"),
                            self.nav_mode == NavMode::Levels,
                            has_levels,
                        );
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
                });
            if self.nav_mode == NavMode::Tree {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let active_count = self.filter_systems.len()
                        + usize::from(self.only_visible)
                        + usize::from(self.depth_limit > 0);
                    let label = if active_count > 0 {
                        format!("{} · {}", tr(lang, "Filters", "Bộ lọc"), active_count)
                    } else {
                        tr(lang, "Filters", "Bộ lọc").to_owned()
                    };
                    if theme::ghost_button(
                        ui,
                        Some(Icon::Filter),
                        &label,
                        self.filters_open,
                        true,
                    )
                    .on_hover_text(tr(
                        lang,
                        "Show or hide filters",
                        "Hiện hoặc ẩn bộ lọc",
                    ))
                    .clicked()
                    {
                        self.filters_open = !self.filters_open;
                    }
                });
            }
        });

        if !self.search_query.trim().is_empty() {
            ui.add_space(6.0);
            self.ui_search_results(ui);
            return;
        }

        if self.nav_mode == NavMode::Levels {
            ui.add_space(6.0);
            self.ui_levels_panel(ui);
            return;
        }

        if self.filters_open {
            ui.add_space(6.0);
            self.ui_filters_panel(ui);
        }

        ui.add_space(6.0);

        // ---- breadcrumb in a fixed-height slot (no tree jump) -------------
        let mut expand_node: Option<u32> = None;
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                if let Some(sel) = self.scene.selected {
                    if let Some(data) = self.data.as_ref() {
                        let anatomy = data.anatomy();
                        if let Some(s) = anatomy.structures.get(sel as usize) {
                            let path: Vec<String> = anatomy
                                .node_path(s.node)
                                .into_iter()
                                .map(|n| anatomy.node_name(n, lang))
                                .collect();
                            let sname = anatomy.structure_name(sel, lang);
                            let full_path = if path.is_empty() {
                                sname.clone()
                            } else {
                                format!("{} / {}", path.join(" / "), sname)
                            };
                            let short = if path.len() > 2 {
                                format!(
                                    "… / {} / {} / {}",
                                    path[path.len() - 2],
                                    path[path.len() - 1],
                                    sname
                                )
                            } else {
                                full_path.clone()
                            };
                            let resp = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(short)
                                            .size(theme::FONT_MICRO)
                                            .color(theme::TEXT_DIM),
                                    )
                                    .sense(egui::Sense::click())
                                    .truncate(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(format!(
                                    "{}\n{}",
                                    full_path,
                                    tr(lang, "Click to reveal in tree", "Nhấp để hiện trong cây")
                                ));
                            if resp.clicked() {
                                expand_node = Some(s.node);
                            }
                        }
                    }
                } else {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "No structure selected",
                            "Chưa chọn cấu trúc",
                        ))
                        .size(theme::FONT_MICRO)
                        .color(theme::TEXT_FAINT),
                    );
                }
            },
        );
        if let Some(n) = expand_node {
            if let Some(data) = self.data.as_ref() {
                tree::expand_ancestors(data.anatomy(), n, &mut self.tree_expanded);
            }
        }
        ui.separator();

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
            .show_rows(ui, 28.0, rows.len(), |ui, range| {
                for i in range {
                    let row_width = ui.available_width();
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
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(row_width, 28.0),
                                egui::Sense::hover(),
                            );
                            let row_hovered = ui.rect_contains_pointer(rect);
                            if row_hovered {
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(theme::RADIUS_SM),
                                    theme::BG_HOVER,
                                );
                            }
                            let mut row = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(rect.shrink2(Vec2::new(3.0, 0.0)))
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            row.spacing_mut().item_spacing.x = 3.0;
                            row.add_space(2.0 + depth as f32 * 13.0);
                            if has_children {
                                let arrow = if expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                };
                                if theme::icon_button(
                                    &mut row,
                                    arrow,
                                    18.0,
                                    theme::TEXT_DIM,
                                    false,
                                    true,
                                )
                                .clicked()
                                {
                                    actions.push(TreeAction::ToggleExpand(node));
                                }
                            } else {
                                row.add_space(18.0);
                            }
                            let fully_visible = total > 0 && vis == total;
                            let state_icon = if total == 0 || vis == 0 {
                                Icon::EyeOff
                            } else if fully_visible {
                                Icon::Eye
                            } else {
                                Icon::CircleHalf
                            };
                            if total > 0 && (!fully_visible || row_hovered) {
                                let gc = if vis == 0 {
                                    theme::TEXT_FAINT
                                } else if fully_visible {
                                    theme::TEXT_DIM
                                } else {
                                    theme::INFO_COLOR
                                };
                                if theme::icon_button(
                                    &mut row,
                                    state_icon,
                                    18.0,
                                    gc,
                                    false,
                                    true,
                                )
                                .on_hover_text(tr(
                                    lang,
                                    "Click to show / hide this folder",
                                    "Nhấp để hiện / ẩn thư mục này",
                                ))
                                .clicked()
                                {
                                    actions.push(TreeAction::SetNodeVisible(node, vis != total));
                                }
                            } else {
                                row.add_space(18.0);
                            }
                            let color = if is_root {
                                theme::ACCENT_SOFT
                            } else {
                                theme::TEXT
                            };
                            let mut rich = RichText::new(name)
                                .size(if is_root {
                                    theme::FONT_BODY
                                } else {
                                    theme::FONT_META
                                })
                                .strong()
                                .color(color);
                            if is_root {
                                rich = rich.family(theme::semibold_family());
                            }
                            let count_w = 46.0;
                            let name_w = (row.available_width() - count_w).max(40.0);
                            let lr = row
                                .add_sized(
                                    [name_w, 20.0],
                                    egui::Label::new(rich)
                                        .sense(egui::Sense::click())
                                        .truncate(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if lr.clicked() && has_children {
                                actions.push(TreeAction::ToggleExpand(node));
                            }
                            let count_text = if flat && has_children {
                                format!("({count} …)")
                            } else {
                                format!("({count})")
                            };
                            row.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(count_text)
                                        .size(theme::FONT_MICRO)
                                        .monospace()
                                        .color(theme::TEXT_FAINT),
                                );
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
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(row_width, 28.0),
                                egui::Sense::hover(),
                            );
                            let row_hovered = ui.rect_contains_pointer(rect);
                            if selected {
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(theme::RADIUS_SM),
                                    theme::ACCENT_DARK,
                                );
                            } else if row_hovered {
                                ui.painter().rect_filled(
                                    rect,
                                    egui::CornerRadius::same(theme::RADIUS_SM),
                                    theme::BG_HOVER,
                                );
                            }
                            let mut row = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(rect.shrink2(Vec2::new(3.0, 0.0)))
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            row.spacing_mut().item_spacing.x = 3.0;
                            row.add_space(2.0 + depth as f32 * 13.0);
                            row.add_space(18.0);
                            if !visible || row_hovered {
                                let state_icon = if visible { Icon::Eye } else { Icon::EyeOff };
                                let gc = if visible {
                                    theme::TEXT_DIM
                                } else {
                                    theme::TEXT_FAINT
                                };
                                if theme::icon_button(
                                    &mut row,
                                    state_icon,
                                    18.0,
                                    gc,
                                    false,
                                    true,
                                )
                                .on_hover_text(tr(lang, "Show / hide", "Hiện / ẩn"))
                                .clicked()
                                {
                                    actions.push(TreeAction::ToggleVisible(id));
                                }
                            } else {
                                row.add_space(18.0);
                            }
                            let text_color = if selected {
                                theme::ACCENT_SOFT
                            } else if !visible {
                                theme::TEXT_DIM
                            } else if variant {
                                theme::VARIANT_COLOR
                            } else {
                                theme::TEXT
                            };
                            let mut rich =
                                RichText::new(name).size(theme::FONT_META).color(text_color);
                            if selected {
                                rich = rich.strong().family(theme::semibold_family());
                            }
                            let var_w = if variant { 34.0 } else { 0.0 };
                            let name_w = (row.available_width() - var_w).max(40.0);
                            let lr = row
                                .add_sized(
                                    [name_w, 20.0],
                                    egui::Label::new(rich)
                                        .sense(egui::Sense::click())
                                        .truncate(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if row_hovered {
                                hovered = Some(id);
                            }
                            if lr.clicked() {
                                actions.push(TreeAction::Select(id, false));
                            }
                            if lr.double_clicked() {
                                actions.push(TreeAction::Select(id, true));
                            }
                            if variant {
                                theme::tag(&mut row, "var", theme::VARIANT_COLOR);
                            }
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

    fn ui_filters_panel(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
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
        egui::Frame::NONE
            .fill(theme::BG_DEEP)
            .stroke(Stroke::new(1.0, theme::BORDER))
            .corner_radius(theme::RADIUS_MD)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(lang, "Systems", "Hệ cơ quan"))
                            .size(theme::FONT_MICRO)
                            .strong()
                            .family(theme::semibold_family())
                            .color(theme::TEXT_DIM),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let active_count = self.filter_systems.len()
                            + usize::from(self.only_visible)
                            + usize::from(self.depth_limit > 0);
                        if active_count > 0
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(tr(lang, "Clear", "Xoá lọc"))
                                            .size(theme::FONT_MICRO)
                                            .color(theme::TEXT_DIM),
                                    )
                                    .frame(false)
                                    .small(),
                                )
                                .on_hover_text(tr(
                                    lang,
                                    "Clear all filters",
                                    "Xoá tất cả bộ lọc",
                                ))
                                .clicked()
                        {
                            self.filter_systems.clear();
                            self.only_visible = false;
                            self.depth_limit = 0;
                            self.search_dirty = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    for (i, name) in systems {
                        let sel = self.filter_systems.contains(&i);
                        let btn = egui::Button::new(
                            RichText::new(name)
                                .size(theme::FONT_MICRO)
                                .color(if sel { theme::ACCENT_SOFT } else { theme::TEXT_DIM }),
                        )
                        .fill(if sel { theme::ACCENT_DARK } else { theme::BG_CARD })
                        .stroke(Stroke::new(
                            1.0,
                            if sel { theme::ACCENT } else { theme::BORDER },
                        ))
                        .corner_radius(theme::RADIUS_SM)
                        .min_size(Vec2::new(0.0, 24.0));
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
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(
                            &mut self.only_visible,
                            RichText::new(tr(
                                lang,
                                "Only visible structures",
                                "Chỉ cấu trúc đang hiện",
                            ))
                            .size(theme::FONT_META),
                        )
                        .changed()
                    {
                        self.search_dirty = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let current = depth_label(lang, self.depth_limit);
                        egui::ComboBox::from_id_salt("depth_select")
                            .width(136.0)
                            .selected_text(
                                RichText::new(format!(
                                    "{}: {}",
                                    tr(lang, "Depth", "Độ sâu"),
                                    current
                                ))
                                .size(theme::FONT_META),
                            )
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.depth_limit,
                                    0,
                                    depth_label(lang, 0),
                                );
                                for d in 1..=5usize {
                                    ui.selectable_value(
                                        &mut self.depth_limit,
                                        d,
                                        depth_label(lang, d),
                                    );
                                }
                            });
                    });
                });
            });
    }

    fn ui_search_results(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        self.refresh_search();
        let query = self.search_query.trim().to_owned();
        if self.search_results.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                let _ = icons::show(ui, Icon::Search, 26.0, theme::TEXT_FAINT);
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "No matching structures",
                        "Không tìm thấy cấu trúc",
                    ))
                    .size(theme::FONT_BODY)
                    .strong()
                    .family(theme::semibold_family())
                    .color(theme::TEXT_DIM),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(tr(
                            lang,
                            "Try another term, or clear filters to widen the search.",
                            "Thử từ khoá khác hoặc xoá bộ lọc để tìm rộng hơn.",
                        ))
                        .size(theme::FONT_META)
                        .color(theme::TEXT_FAINT),
                    )
                    .wrap(),
                );
            });
            return;
        }
        ui.label(
            RichText::new(format!(
                "{} {}",
                self.search_results.len(),
                tr(lang, "results", "kết quả")
            ))
            .size(theme::FONT_MICRO)
            .color(theme::TEXT_DIM),
        );
        ui.add_space(2.0);
        let hits = self.search_results.clone();
        let mut pick: Option<(u32, bool)> = None;
        ScrollArea::vertical()
            .id_salt("search_results")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for hit in &hits {
                    let Some(data) = self.data.as_ref() else {
                        break;
                    };
                    let anatomy = data.anatomy();
                    let Some(s) = anatomy.structures.get(hit.structure as usize) else {
                        continue;
                    };
                    let name = anatomy.structure_name(hit.structure, lang);
                    let systems: String = s
                        .systems
                        .iter()
                        .filter_map(|&i| anatomy.systems.get(i as usize))
                        .map(|x| x.name(lang))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let selected = self.scene.selected == Some(hit.structure);
                    let visible = self.scene.is_visible(hit.structure);
                    let row_width = ui.available_width();
                    let (rect, row_resp) = ui.allocate_exact_size(
                        Vec2::new(row_width, 44.0),
                        egui::Sense::click(),
                    );
                    let row_hovered = row_resp.hovered() || ui.rect_contains_pointer(rect);
                    let row_resp = if row_hovered {
                        row_resp.on_hover_cursor(CursorIcon::PointingHand)
                    } else {
                        row_resp
                    };
                    let painter = ui.painter();
                    if selected {
                        painter.rect_filled(
                            rect,
                            egui::CornerRadius::same(theme::RADIUS_SM),
                            theme::ACCENT_DARK,
                        );
                    } else if row_hovered {
                        painter.rect_filled(
                            rect,
                            egui::CornerRadius::same(theme::RADIUS_SM),
                            theme::BG_HOVER,
                        );
                    }
                    {
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .max_rect(rect.shrink2(Vec2::new(8.0, 4.0)))
                                .layout(Layout::top_down(Align::Min)),
                        );
                        child.spacing_mut().item_spacing.y = 1.0;
                        let base_color = if selected {
                            theme::ACCENT_SOFT
                        } else if !visible {
                            theme::TEXT_DIM
                        } else {
                            theme::TEXT
                        };
                        let base_font = if selected {
                            theme::semibold_font(theme::FONT_BODY)
                        } else {
                            FontId::new(theme::FONT_BODY, FontFamily::Proportional)
                        };
                        let match_color = if selected {
                            theme::TEXT
                        } else {
                            theme::ACCENT_SOFT
                        };
                        let job = highlight_job(
                            &name,
                            &query,
                            base_font,
                            base_color,
                            match_color,
                        );
                        child.add(egui::Label::new(job).truncate());
                        let mut sub = if visible {
                            systems
                        } else {
                            format!("{} · {}", systems, tr(lang, "hidden", "đang ẩn"))
                        };
                        if s.variant {
                            sub = format!(
                                "{} · {}",
                                sub,
                                tr(lang, "variant", "biến thể")
                            );
                        }
                        child.add(
                            egui::Label::new(
                                RichText::new(sub)
                                    .size(theme::FONT_MICRO)
                                    .color(theme::TEXT_FAINT),
                            )
                            .truncate(),
                        );
                    }
                    if row_resp.clicked() {
                        pick = Some((hit.structure, false));
                    }
                    if row_resp.double_clicked() {
                        pick = Some((hit.structure, true));
                    }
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

        theme::section_label(ui, tr(lang, "Detail levels", "Mức độ chi tiết"));
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(
                RichText::new(tr(
                    lang,
                    "Choose how much of each system to show, from Hidden to Full. Shared with the tree and the Knife/Fade/Isolate tools.",
                    "Chọn mức hiển thị cho từng hệ cơ quan, từ Ẩn đến Đầy đủ. Dùng chung với cây phân loại và Dao mổ/Làm mờ/Cô lập.",
                ))
                .size(theme::FONT_MICRO)
                .color(theme::TEXT_DIM),
            )
            .wrap(),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for (level, en, vi) in [
                (0u8, "Hide all", "Ẩn tất cả"),
                (1, "Overview", "Khái quát"),
                (3, "Standard", "Tiêu chuẩn"),
                (5, "Full detail", "Đầy đủ"),
            ] {
                if ui.small_button(tr(lang, en, vi)).clicked() {
                    self.set_all_system_levels(level);
                }
            }
        });
        ui.add_space(4.0);
        ui.separator();

        let mut change: Option<(usize, u8)> = None;
        ScrollArea::vertical()
            .id_salt("levels_panel")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (si, name, cum, total) in &rows {
                    let cur = self.system_level(*si);
                    let cur_idx = cur.clamp(0, 5) as usize;
                    let visible_count = if cur_idx == 0 { 0 } else { cum[cur_idx - 1] };
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let value = format!(
                            "{} · {}/{}",
                            level_name(lang, cur),
                            visible_count,
                            total
                        );
                        let value_w = 104.0;
                        let name_w = (ui.available_width() - value_w - 4.0).max(100.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(name_w, 18.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(name)
                                            .size(theme::FONT_META)
                                            .color(theme::TEXT),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(value)
                                    .size(theme::FONT_MICRO)
                                    .color(theme::TEXT_DIM),
                            );
                        });
                    });
                    let mut level = cur;
                    let slider_w = ui.available_width().max(80.0);
                    let resp = ui.add_sized(
                        [slider_w, 18.0],
                        egui::Slider::new(&mut level, 0..=5)
                            .show_value(false)
                            .step_by(1.0),
                    );
                    if resp.changed() && level != cur {
                        change = Some((*si, level));
                    }
                }
            });
        if let Some((si, lvl)) = change {
            self.set_system_level(si, lvl);
        }
    }
}

fn level_name(lang: Lang, level: u8) -> &'static str {
    match level.clamp(0, 5) {
        0 => tr(lang, "Hidden", "Ẩn"),
        1 => tr(lang, "Overview", "Khái quát"),
        2 => tr(lang, "Simplified", "Đơn giản"),
        3 => tr(lang, "Standard", "Tiêu chuẩn"),
        4 => tr(lang, "Detailed", "Chi tiết"),
        _ => tr(lang, "Full", "Đầy đủ"),
    }
}

fn depth_label(lang: Lang, depth: usize) -> String {
    if depth == 0 {
        tr(lang, "Full tree", "Toàn bộ cây").to_owned()
    } else if lang == Lang::Vi {
        format!("{depth} cấp")
    } else if depth == 1 {
        "1 level".to_owned()
    } else {
        format!("{depth} levels")
    }
}

fn highlight_job(
    text: &str,
    query: &str,
    base_font: FontId,
    base_color: Color32,
    match_color: Color32,
) -> egui::text::LayoutJob {
    use egui::text::{LayoutJob, TextFormat};
    let base_fmt = TextFormat {
        font_id: base_font,
        color: base_color,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    let needle = query.trim().to_lowercase();
    if !needle.is_empty() {
        let lower = text.to_lowercase();
        if let Some(start) = lower.find(&needle) {
            let end = start + needle.len();
            if end <= text.len()
                && text.is_char_boundary(start)
                && text.is_char_boundary(end)
            {
                if start > 0 {
                    job.append(&text[..start], 0.0, base_fmt.clone());
                }
                job.append(
                    &text[start..end],
                    0.0,
                    TextFormat {
                        font_id: theme::semibold_font(theme::FONT_BODY),
                        color: match_color,
                        ..Default::default()
                    },
                );
                if end < text.len() {
                    job.append(&text[end..], 0.0, base_fmt);
                }
                return job;
            }
        }
    }
    job.append(text, 0.0, base_fmt);
    job
}
