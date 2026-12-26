//! Top toolbar and the left study chooser: search, filters, mode tabs, the
//! system list (pane 1) and the active system's structure list (pane 2).

use super::{App, NavMode, Tool};
use crate::icons::{self, Icon};
use crate::theme::{self, tr};
use crate::tree;
use anatomy_core::Lang;
use eframe::egui::{
    self, Align, Color32, CursorIcon, FontFamily, FontId, Layout, Rect, RichText, ScrollArea,
    Stroke, UiBuilder, Vec2, pos2,
};

impl App {
    pub fn ui_topbar(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let compact = ui.available_width() < 980.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = if compact { 6.0 } else { 10.0 };
            egui::Frame::NONE
                .fill(theme::ACCENT)
                .stroke(Stroke::new(theme::BORDER_W, theme::OUTLINE))
                .corner_radius(egui::CornerRadius::same(theme::RADIUS_SM))
                .shadow(theme::hard_shadow(2, 2))
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("RustOnAna")
                            .size(theme::FONT_TITLE)
                            .strong()
                            .family(theme::display_family())
                            .color(theme::ON_ACCENT),
                    );
                });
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
            theme::track_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.horizontal(|ui| {
                    for &tool in tools {
                        let active = self.tool == tool;
                        let enabled = self.tool_allowed(tool);
                        let resp = theme::tool_button(
                            ui,
                            tool.icon(),
                            tool.label(lang),
                            active,
                            enabled,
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
                            .color(theme::ON_ACCENT),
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

                    let more =
                        theme::icon_button(ui, Icon::More, 28.0, theme::TEXT_DIM, false, true)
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
                    .hint_text(tr(
                        lang,
                        "Search structures (EN / VI)…",
                        "Tìm cấu trúc (EN / VI)…",
                    ))
                    .desired_width(width),
            );
            let ime_changed =
                crate::android_ime::note_focus(ui.ctx(), &resp, &mut self.search_query);
            if resp.changed() || ime_changed {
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
            theme::segmented_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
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
                    let active_count = self.filter_systems.len() + usize::from(self.only_visible);
                    let label = if active_count > 0 {
                        format!("{} · {}", tr(lang, "Filters", "Bộ lọc"), active_count)
                    } else {
                        tr(lang, "Filters", "Bộ lọc").to_owned()
                    };
                    if theme::ghost_button(ui, Some(Icon::Filter), &label, self.filters_open, true)
                        .on_hover_text(tr(lang, "Show or hide filters", "Hiện hoặc ẩn bộ lọc"))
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

        // ---- system list (pane 1) ------------------------------------------
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let anatomy = data.anatomy();
        let filter = if self.filter_systems.is_empty() {
            None
        } else {
            Some(&self.filter_systems)
        };
        let vis_counts = tree::visibility_counts(anatomy, &self.scene);
        let systems: Vec<(u32, String, usize, usize)> = anatomy
            .roots
            .iter()
            .filter_map(|&root| {
                let tn = anatomy.nodes.get(root as usize)?;
                if let Some(f) = filter {
                    if !f.is_empty() && !tn.system_idx.is_some_and(|s| f.contains(&s)) {
                        return None;
                    }
                }
                let (vis, total) = vis_counts.get(root as usize).copied().unwrap_or((0, 0));
                Some((root, anatomy.node_name(root, lang), vis, total))
            })
            .collect();

        theme::section_label(ui, tr(lang, "Choose a system", "Chọn hệ"));
        ui.add_space(6.0);

        if systems.is_empty() {
            ui.label(
                RichText::new(tr(
                    lang,
                    "No systems match the current filters.",
                    "Không có hệ nào khớp bộ lọc hiện tại.",
                ))
                .size(theme::FONT_META)
                .color(theme::TEXT_FAINT),
            );
            return;
        }

        let active_sys = self.active_system;
        let mut open_sys: Option<u32> = None;
        let mut set_node_vis: Option<(u32, bool)> = None;
        ScrollArea::vertical()
            .id_salt("system_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for (root, name, vis, total) in &systems {
                    let active = active_sys == Some(*root);
                    let row_w = (ui.available_width() - 4.0).max(60.0);
                    let row_h = 46.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, row_h), egui::Sense::click());
                    theme::paint_brutal(ui, rect, &resp, active, true, theme::RADIUS_SM);
                    let hovered = resp.hovered();
                    let content = rect.translate(theme::press_offset(&resp, true));
                    let fg = if active {
                        theme::ON_ACCENT
                    } else {
                        theme::TEXT
                    };
                    let count_color = if active {
                        theme::ON_ACCENT
                    } else {
                        theme::TEXT_FAINT
                    };

                    let eye_size = 24.0;
                    let eye_rect = Rect::from_min_size(
                        pos2(
                            rect.max.x - 6.0 - eye_size,
                            rect.center().y - eye_size * 0.5,
                        ),
                        Vec2::splat(eye_size),
                    );

                    let painter = ui.painter();
                    let count_galley = painter.layout_no_wrap(
                        format!("({total})"),
                        FontId::new(theme::FONT_MICRO, FontFamily::Monospace),
                        count_color,
                    );
                    let count_x = rect.max.x - 6.0 - eye_size - 8.0 - count_galley.size().x;
                    let name_x = content.min.x + 12.0;
                    let name_w = (count_x - name_x - 8.0).max(24.0);
                    let name_galley = theme::trunc_galley(
                        painter,
                        name,
                        theme::semibold_font(theme::FONT_BODY),
                        fg,
                        name_w,
                    );
                    painter.galley(
                        pos2(name_x, content.center().y - name_galley.size().y * 0.5),
                        name_galley,
                        fg,
                    );
                    painter.galley(
                        pos2(count_x, content.center().y - count_galley.size().y * 0.5),
                        count_galley,
                        count_color,
                    );

                    let fully_visible = *total > 0 && *vis == *total;
                    let state_icon = if *total == 0 || *vis == 0 {
                        Icon::EyeOff
                    } else if fully_visible {
                        Icon::Eye
                    } else {
                        Icon::CircleHalf
                    };
                    if *total > 0 && (!fully_visible || hovered || active) {
                        let gc = if active {
                            theme::ON_ACCENT
                        } else if *vis == 0 {
                            theme::TEXT_FAINT
                        } else if fully_visible {
                            theme::TEXT_DIM
                        } else {
                            theme::INFO_COLOR
                        };
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .id_salt(("sys_eye", *root))
                                .max_rect(eye_rect)
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        if theme::icon_button(&mut child, state_icon, eye_size, gc, false, true)
                            .on_hover_text(tr(
                                lang,
                                "Click to show / hide this system",
                                "Nhấp để hiện / ẩn hệ này",
                            ))
                            .clicked()
                        {
                            set_node_vis = Some((*root, *vis != *total));
                        }
                    }

                    let pointer_in_eye = ui.rect_contains_pointer(eye_rect);
                    if resp.clicked() && !pointer_in_eye {
                        open_sys = Some(*root);
                    }
                    if resp.hovered() {
                        resp.on_hover_cursor(CursorIcon::PointingHand);
                    }
                }
            });

        if let Some(root) = open_sys {
            self.active_system = Some(root);
            self.sys_scroll_to = None;
        }
        if let Some((root, vis)) = set_node_vis {
            if let Some(data) = self.data.as_ref() {
                let anatomy = data.anatomy();
                self.scene.set_node_visible(anatomy, root, vis);
            }
        }
    }

    /// Second chooser pane: every structure in the active system, flat and
    /// virtualised. Each row is a brutal block button with an eye toggle.
    pub fn ui_system_structures_panel(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let Some(root) = self.active_system else {
            return;
        };
        let info = self.data.as_ref().and_then(|data| {
            let anatomy = data.anatomy();
            if !anatomy.roots.contains(&root) {
                return None;
            }
            Some((
                anatomy.node_name(root, lang),
                tree::root_structure_ids(anatomy, root),
            ))
        });
        let Some((sys_name, ids)) = info else {
            self.active_system = None;
            self.sys_scroll_to = None;
            return;
        };

        let selected_id = self.scene.selected;
        let selected_pos = selected_id.and_then(|sel| ids.iter().position(|&x| x == sel));
        let selected_name = selected_pos.and_then(|pos| {
            let data = self.data.as_ref()?;
            Some(data.anatomy().structure_name(ids[pos], lang))
        });

        // ---- header --------------------------------------------------------
        let mut close = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = (ui.available_width() - 24.0 - ui.spacing().item_spacing.x).max(40.0);
            ui.allocate_ui_with_layout(
                Vec2::new(w, 26.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&sys_name)
                                .size(theme::FONT_TITLE)
                                .strong()
                                .family(theme::semibold_family())
                                .color(theme::TEXT),
                        )
                        .truncate(),
                    );
                },
            );
            if theme::icon_button(ui, Icon::Close, 24.0, theme::TEXT_DIM, false, true)
                .on_hover_text(tr(lang, "Close this panel", "Đóng bảng này"))
                .clicked()
            {
                close = true;
            }
        });
        let mut meta = format!("{} {}", ids.len(), tr(lang, "structures", "cấu trúc"));
        if let Some(name) = &selected_name {
            meta = format!("{meta} · {name}");
        }
        ui.add(
            egui::Label::new(
                RichText::new(meta)
                    .size(theme::FONT_MICRO)
                    .color(theme::TEXT_DIM),
            )
            .truncate(),
        );
        ui.add_space(6.0);
        let cur_depth = self.store.settings.sys_tree_depth.clamp(1, 5);
        let mut new_depth: Option<u8> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new(tr(lang, "Depth", "Độ sâu"))
                    .size(theme::FONT_MICRO)
                    .color(theme::TEXT_DIM),
            );
            ui.add_space(2.0);
            for d in 1u8..=5 {
                let active = cur_depth == d;
                if theme::segment_button(ui, &d.to_string(), active, true)
                    .on_hover_text(if d == 1 {
                        tr(lang, "Flatten all structures", "Trải phẳng toàn bộ cấu trúc")
                    } else {
                        tr(lang, "Show folders up to this depth", "Hiện nhóm đến độ sâu này")
                    })
                    .clicked()
                    && !active
                {
                    new_depth = Some(d);
                }
            }
        });
        if let Some(d) = new_depth {
            self.store.settings.sys_tree_depth = d;
            self.save_store();
        }
        let sys_depth = self.store.settings.sys_tree_depth.clamp(1, 5);
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        if close {
            self.active_system = None;
            self.sys_scroll_to = None;
            return;
        }

        // ---- collapsible folder tree rows -----------------------------------
        let scroll_to = self.sys_scroll_to.take();
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let anatomy = data.anatomy();
        if let Some(target) = scroll_to {
            tree::expand_ancestors(anatomy, target, &mut self.sys_tree_expanded);
        }
        let rows = tree::flatten_subtree(anatomy, root, &self.sys_tree_expanded, sys_depth);
        let vis_counts = tree::visibility_counts(anatomy, &self.scene);
        let scene = &self.scene;
        let row_h = 32.0;
        let row_gap = 6.0;
        let step = row_h + row_gap;
        let mut area = ScrollArea::vertical()
            .id_salt("system_structures")
            .auto_shrink([false, false]);
        if let Some(target) = scroll_to {
            if let Some(pos) = rows
                .iter()
                .position(|r| matches!(r, tree::TreeRow::Structure { id, .. } if *id == target))
            {
                area = area.vertical_scroll_offset((pos as f32 * step - step).max(0.0));
            }
        }
        let mut pick: Option<(u32, bool)> = None;
        let mut toggle_vis: Option<u32> = None;
        let mut toggle_folder: Option<u32> = None;
        let mut set_folder_vis: Option<(u32, bool)> = None;
        let mut hovered: Option<u32> = None;
        let active_sel = self.scene.selected;
        area.show_rows(ui, step, rows.len(), |ui, range| {
            for i in range {
                let row_w = (ui.available_width() - 4.0).max(60.0);
                match rows[i] {
                    tree::TreeRow::Node {
                        node,
                        depth,
                        expanded,
                        count,
                        ..
                    } => {
                        let indent = (depth as f32 * 12.0).min(72.0);
                        let (vis, total) = vis_counts.get(node as usize).copied().unwrap_or((0, count));
                        let name = anatomy.node_name(node, lang);
                        let (full_rect, _) =
                            ui.allocate_exact_size(Vec2::new(row_w, row_h), egui::Sense::hover());
                        let rect = Rect::from_min_max(
                            pos2(full_rect.min.x + indent, full_rect.min.y),
                            full_rect.max,
                        );
                        let resp = ui.interact(
                            rect,
                            egui::Id::unique(("sys_folder", node)),
                            egui::Sense::click(),
                        );
                        theme::paint_brutal(ui, rect, &resp, false, true, theme::RADIUS_SM);
                        let content = rect.translate(theme::press_offset(&resp, true));
                        let row_hovered = ui.rect_contains_pointer(rect);

                        let chev_size = 16.0;
                        let chev_rect = Rect::from_min_size(
                            pos2(content.min.x + 6.0, content.center().y - chev_size * 0.5),
                            Vec2::splat(chev_size),
                        );
                        icons::draw(
                            ui.painter(),
                            chev_rect,
                            if expanded {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            theme::TEXT_DIM,
                        );

                        let eye_size = 22.0;
                        let eye_rect = Rect::from_min_size(
                            pos2(
                                rect.max.x - 5.0 - eye_size,
                                rect.center().y - eye_size * 0.5,
                            ),
                            Vec2::splat(eye_size),
                        );
                        let count_text = if vis == total {
                            format!("({total})")
                        } else {
                            format!("({vis}/{total})")
                        };
                        let painter = ui.painter();
                        let count_galley = painter.layout_no_wrap(
                            count_text,
                            FontId::new(theme::FONT_MICRO, FontFamily::Monospace),
                            theme::TEXT_FAINT,
                        );
                        let count_x = rect.max.x - 5.0 - eye_size - 6.0 - count_galley.size().x;
                        let name_x = chev_rect.max.x + 6.0;
                        let name_w = (count_x - name_x - 6.0).max(20.0);
                        let name_fg = if vis == 0 {
                            theme::TEXT_DIM
                        } else {
                            theme::TEXT
                        };
                        let name_galley = theme::trunc_galley(
                            painter,
                            &name,
                            theme::semibold_font(theme::FONT_META),
                            name_fg,
                            name_w,
                        );
                        painter.galley(
                            pos2(name_x, content.center().y - name_galley.size().y * 0.5),
                            name_galley,
                            name_fg,
                        );
                        painter.galley(
                            pos2(count_x, content.center().y - count_galley.size().y * 0.5),
                            count_galley,
                            theme::TEXT_FAINT,
                        );

                        let fully_visible = total > 0 && vis == total;
                        if row_hovered || !fully_visible {
                            let state_icon = if total == 0 || vis == 0 {
                                Icon::EyeOff
                            } else if fully_visible {
                                Icon::Eye
                            } else {
                                Icon::CircleHalf
                            };
                            let gc = if vis == 0 {
                                theme::TEXT_FAINT
                            } else {
                                theme::TEXT_DIM
                            };
                            let mut child = ui.new_child(
                                UiBuilder::new()
                                    .id_salt(("folder_eye", node))
                                    .max_rect(eye_rect)
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            if theme::icon_button(&mut child, state_icon, eye_size, gc, false, true)
                                .on_hover_text(tr(lang, "Show / hide group", "Hiện / ẩn nhóm"))
                                .clicked()
                            {
                                set_folder_vis = Some((node, vis == 0));
                            }
                        }

                        let pointer_in_eye = ui.rect_contains_pointer(eye_rect);
                        if resp.clicked() && !pointer_in_eye {
                            toggle_folder = Some(node);
                        }
                        if resp.hovered() && !pointer_in_eye {
                            resp.on_hover_cursor(CursorIcon::PointingHand);
                        }
                    }
                    tree::TreeRow::Structure { id, depth, .. } => {
                        let Some(s) = anatomy.structures.get(id as usize) else {
                            continue;
                        };
                        let indent = (depth as f32 * 12.0).min(72.0);
                        let name = anatomy.structure_name(id, lang);
                        let selected = active_sel == Some(id);
                        let visible = scene.is_visible(id);
                        let variant = s.variant;
                        let side_badge = match s.side {
                            anatomy_core::Side::Left => Some("L"),
                            anatomy_core::Side::Right => Some("R"),
                            anatomy_core::Side::None => None,
                        };
                        let (full_rect, _) =
                            ui.allocate_exact_size(Vec2::new(row_w, row_h), egui::Sense::hover());
                        let rect = Rect::from_min_max(
                            pos2(full_rect.min.x + indent, full_rect.min.y),
                            full_rect.max,
                        );
                        let resp = ui.interact(
                            rect,
                            egui::Id::unique(("sys_struct", id)),
                            egui::Sense::click(),
                        );
                        theme::paint_brutal(ui, rect, &resp, selected, true, theme::RADIUS_SM);
                        let content = rect.translate(theme::press_offset(&resp, true));
                        let row_hovered = ui.rect_contains_pointer(rect);
                        let fg = if selected {
                            theme::ON_ACCENT
                        } else if !visible {
                            theme::TEXT_DIM
                        } else if variant {
                            theme::VARIANT_COLOR
                        } else {
                            theme::TEXT
                        };

                        let eye_size = 22.0;
                        let eye_rect = Rect::from_min_size(
                            pos2(
                                rect.max.x - 5.0 - eye_size,
                                rect.center().y - eye_size * 0.5,
                            ),
                            Vec2::splat(eye_size),
                        );
                        let var_w = if variant { 32.0 } else { 0.0 };
                        let side_w = if side_badge.is_some() { 20.0 } else { 0.0 };
                        let left = content.min.x + 10.0;
                        let name_w = (rect.max.x - 5.0 - eye_size - 6.0 - var_w - side_w - left - 6.0)
                            .max(20.0);
                        let font = if selected {
                            theme::semibold_font(theme::FONT_META)
                        } else {
                            FontId::new(theme::FONT_META, FontFamily::Proportional)
                        };
                        let painter = ui.painter();
                        let galley = theme::trunc_galley(painter, &name, font, fg, name_w);
                        painter.galley(
                            pos2(left, content.center().y - galley.size().y * 0.5),
                            galley,
                            fg,
                        );
                        if let Some(badge) = side_badge {
                            let b_x = rect.max.x - 5.0 - eye_size - 6.0 - var_w - 16.0;
                            let b_color = if selected {
                                theme::ON_ACCENT
                            } else {
                                theme::TEXT_FAINT
                            };
                            let bg = painter.layout_no_wrap(
                                badge.to_owned(),
                                FontId::new(theme::FONT_MICRO, FontFamily::Monospace),
                                b_color,
                            );
                            painter.galley(
                                pos2(b_x, content.center().y - bg.size().y * 0.5),
                                bg,
                                b_color,
                            );
                        }
                        if variant {
                            let tag_w = 28.0;
                            let tag_h = 16.0;
                            let tag_rect = Rect::from_min_size(
                                pos2(
                                    rect.max.x - 5.0 - eye_size - 6.0 - tag_w,
                                    content.center().y - tag_h * 0.5,
                                ),
                                Vec2::new(tag_w, tag_h),
                            );
                            painter.rect_filled(
                                tag_rect,
                                egui::CornerRadius::same(theme::RADIUS_SM),
                                theme::BG_DEEP,
                            );
                            painter.rect_stroke(
                                tag_rect,
                                egui::CornerRadius::same(theme::RADIUS_SM),
                                Stroke::new(theme::BORDER_W, theme::OUTLINE),
                                egui::StrokeKind::Inside,
                            );
                            let tg = painter.layout_no_wrap(
                                "var".to_owned(),
                                FontId::new(theme::FONT_MICRO, FontFamily::Monospace),
                                theme::VARIANT_COLOR,
                            );
                            painter.galley(
                                pos2(
                                    tag_rect.center().x - tg.size().x * 0.5,
                                    tag_rect.center().y - tg.size().y * 0.5,
                                ),
                                tg,
                                theme::VARIANT_COLOR,
                            );
                        }

                        if row_hovered {
                            hovered = Some(id);
                        }
                        if !visible || row_hovered || selected {
                            let state_icon = if visible { Icon::Eye } else { Icon::EyeOff };
                            let gc = if selected {
                                theme::ON_ACCENT
                            } else if visible {
                                theme::TEXT_DIM
                            } else {
                                theme::TEXT_FAINT
                            };
                            let mut child = ui.new_child(
                                UiBuilder::new()
                                    .id_salt(("row_eye", id))
                                    .max_rect(eye_rect)
                                    .layout(Layout::left_to_right(Align::Center)),
                            );
                            if theme::icon_button(&mut child, state_icon, eye_size, gc, false, true)
                                .on_hover_text(tr(lang, "Show / hide", "Hiện / ẩn"))
                                .clicked()
                            {
                                toggle_vis = Some(id);
                            }
                        }
                        let pointer_in_eye = ui.rect_contains_pointer(eye_rect);
                        if !pointer_in_eye {
                            if resp.clicked() {
                                pick = Some((id, false));
                            }
                            if resp.double_clicked() {
                                pick = Some((id, true));
                            }
                        }
                        if resp.hovered() && !pointer_in_eye {
                            resp.on_hover_cursor(CursorIcon::PointingHand);
                        }
                    }
                }
                ui.add_space(row_gap);
            }
        });

        if let Some(node) = toggle_folder {
            if !self.sys_tree_expanded.remove(&node) {
                self.sys_tree_expanded.insert(node);
            }
        }
        if let Some((node, vis)) = set_folder_vis {
            if let Some(data) = self.data.as_ref() {
                let anatomy = data.anatomy();
                self.scene.set_node_visible(anatomy, node, vis);
            }
        }
        if let Some(h) = hovered {
            self.scene.set_hovered(Some(h));
        }
        if let Some(id) = toggle_vis {
            self.scene.toggle_visible(id);
        }
        if let Some((id, focus)) = pick {
            self.select_structure(id, focus);
            if focus {
                self.tool = Tool::Select;
            }
            self.sys_scroll_to = None;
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
        theme::card_frame()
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
                        let active_count =
                            self.filter_systems.len() + usize::from(self.only_visible);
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
                                .on_hover_text(tr(lang, "Clear all filters", "Xoá tất cả bộ lọc"))
                                .clicked()
                        {
                            self.filter_systems.clear();
                            self.only_visible = false;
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
                                .strong()
                                .color(if sel {
                                    theme::ON_ACCENT
                                } else {
                                    theme::TEXT_DIM
                                }),
                        )
                        .fill(if sel { theme::ACCENT } else { theme::BG_CARD })
                        .stroke(Stroke::new(
                            theme::BORDER_W,
                            if sel {
                                theme::OUTLINE
                            } else {
                                theme::BORDER_STRONG
                            },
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
                    let (rect, row_resp) =
                        ui.allocate_exact_size(Vec2::new(row_width, 44.0), egui::Sense::click());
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
                            theme::ACCENT,
                        );
                        painter.rect_stroke(
                            rect,
                            egui::CornerRadius::same(theme::RADIUS_SM),
                            Stroke::new(theme::BORDER_W, theme::OUTLINE),
                            egui::StrokeKind::Inside,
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
                            theme::ON_ACCENT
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
                            theme::ACCENT_DARK
                        } else {
                            theme::ACCENT_SOFT
                        };
                        let job = highlight_job(&name, &query, base_font, base_color, match_color);
                        child.add(egui::Label::new(job).truncate());
                        let mut sub = if visible {
                            systems
                        } else {
                            format!("{} · {}", systems, tr(lang, "hidden", "đang ẩn"))
                        };
                        if s.variant {
                            sub = format!("{} · {}", sub, tr(lang, "variant", "biến thể"));
                        }
                        child.add(
                            egui::Label::new(RichText::new(sub).size(theme::FONT_MICRO).color(
                                if selected {
                                    theme::ON_ACCENT
                                } else {
                                    theme::TEXT_FAINT
                                },
                            ))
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
                        let value =
                            format!("{} · {}/{}", level_name(lang, cur), visible_count, total);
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
            if end <= text.len() && text.is_char_boundary(start) && text.is_char_boundary(end) {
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
