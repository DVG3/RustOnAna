//! 3D viewport: offscreen wgpu scene rendered into an egui image, camera
//! input, CPU picking, landmark pins and exam markers.

use super::{App, Tool, reset_scene};
use crate::exam::{Phase, Question};
use crate::icons::{self, Icon};
use crate::store::ExamKind;
use crate::theme::{self, tr};
use anatomy_core::project_to_screen;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2,
    pos2, vec2,
};
use glam::{Mat4, Vec3};
use std::time::{Duration, Instant};

/// Smooth highlight pulse in `0..=1` (dimmest at t = 0, brightest at half of
/// the 1.2 s cycle).
pub(super) fn highlight_pulse(t: f64) -> f32 {
    const PERIOD_SECS: f64 = 1.2;
    let phase = t.rem_euclid(PERIOD_SECS) / PERIOD_SECS * std::f64::consts::TAU;
    (0.5 - 0.5 * phase.cos()) as f32
}

/// In exam feedback, structure questions always glow the correct answer so the
/// student can see what they should have picked (their own pick keeps the plain
/// selection tint). Landmark questions have no glow target.
fn feedback_correct_structure(res: &crate::exam::QResult) -> Option<u32> {
    match &res.question {
        Question::Structure { target, .. } => Some(*target),
        Question::Landmark { .. } => None,
    }
}

fn project_point(vp: Mat4, rect: Rect, p: [f32; 3]) -> Option<Pos2> {
    let (u, v, _) = project_to_screen(vp, Vec3::from_array(p))?;
    Some(Pos2::new(
        rect.min.x + u * rect.width(),
        rect.min.y + v * rect.height(),
    ))
}

fn ray_from_px(vp: Mat4, px: (f32, f32), size: (u32, u32)) -> (Vec3, Vec3) {
    let nx = (px.0 / size.0.max(1) as f32) * 2.0 - 1.0;
    let ny = 1.0 - (px.1 / size.1.max(1) as f32) * 2.0;
    let inv = vp.inverse();
    let p0 = inv.project_point3(Vec3::new(nx, ny, 0.0));
    let p1 = inv.project_point3(Vec3::new(nx, ny, 1.0));
    (p0, (p1 - p0).normalize_or_zero())
}

fn draw_marker_dot(painter: &egui::Painter, p: Pos2, color: Color32, radius: f32) {
    painter.circle_filled(p, radius + 2.0, theme::OVERLAY_SHADOW);
    painter.circle_filled(p, radius, color);
    painter.circle_stroke(p, radius + 2.0, Stroke::new(1.2, theme::OVERLAY_RIM));
}

impl App {
    /// Structure that should currently receive the pulsing x-ray glow.
    /// - Study: the selected structure while the Select tool is active.
    /// - Exam: during feedback for a structure question, the correct answer.
    fn highlight_target(&self) -> Option<u32> {
        match self.exam.as_ref() {
            None => {
                if self.tool == Tool::Select {
                    self.scene.selected
                } else {
                    None
                }
            }
            Some(exam) => {
                if exam.session.phase == Phase::Feedback {
                    exam.session
                        .results
                        .last()
                        .and_then(feedback_correct_structure)
                } else if exam.session.phase == Phase::Answering
                    && exam.session.config.kind != ExamKind::Locate
                {
                    // Writing / Multiple choice: the structure to name glows
                    // while the student exposes it with Knife and answers.
                    exam.session.current().and_then(|q| q.structure_target())
                } else {
                    None
                }
            }
        }
    }

    /// Nearest visible structure under the viewport pixel `px` (relative to
    /// the rendered rect, origin top-left) via CPU raycast.
    fn pick_structure(&self, vp: Mat4, px: (f32, f32), size: (u32, u32)) -> Option<u32> {
        let data = self.data.as_ref()?;
        let (origin, dir) = ray_from_px(vp, px, size);
        data.raycast_any_visible(&self.scene, origin, dir)
            .map(|(id, _, _, _)| id)
    }

    fn ray_hit(
        &self,
        structure: Option<u32>,
        vp: Mat4,
        px: (f32, f32),
        size: (u32, u32),
    ) -> Option<(u32, Vec3, Vec3)> {
        let data = self.data.as_ref()?;
        let (origin, dir) = ray_from_px(vp, px, size);
        if let Some(id) = structure {
            if let Some((_, p, n)) = data.raycast_structure(id, origin, dir) {
                return Some((id, p, n));
            }
        }
        data.raycast_any_visible(&self.scene, origin, dir)
            .map(|(id, _, p, n)| (id, p, n))
    }

    fn handle_viewport_click(
        &mut self,
        vp: Mat4,
        px: (f32, f32),
        size: (u32, u32),
        click_pos: Pos2,
        pins: &[(u32, Pos2)],
    ) {
        let exam_info = self.exam.as_ref().map(|e| {
            (
                e.session.phase,
                e.session.config.kind,
                e.session.current().cloned(),
            )
        });

        // Pin hit test in study mode (Select / Landmark tools).
        if exam_info.is_none() && matches!(self.tool, Tool::Select | Tool::Landmark) {
            let hit = pins
                .iter()
                .map(|(id, p)| (*id, p.distance(click_pos)))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((id, _)) = hit {
                self.open_edit_landmark(id);
                return;
            }
        }

        let picked: Option<u32> = self.pick_structure(vp, px, size);

        // ---- exam mode ---------------------------------------------------
        if let Some((phase, kind, question)) = exam_info {
            if self.tool == Tool::Knife {
                // Knife works while answering and after answer feedback so the
                // student can hide blocking structures and inspect the answer.
                // In Writing / Multiple choice the highlighted target itself is
                // protected; every other structure can still be cut.
                if matches!(phase, Phase::Answering | Phase::Feedback)
                    && let Some(id) = picked
                {
                    let protected = kind != ExamKind::Locate
                        && question
                            .as_ref()
                            .and_then(|q| q.structure_target())
                            == Some(id);
                    if !protected {
                        self.scene.knife_hide(id);
                    }
                }
                return;
            }
            if phase != Phase::Answering {
                return;
            }
            match question {
                Some(Question::Structure { .. }) => {
                    if kind == ExamKind::Locate {
                        self.scene.select(picked);
                    }
                }
                Some(Question::Landmark { .. }) => {
                    if let Some(id) = picked {
                        if let Some((_, p, _)) = self.ray_hit(Some(id), vp, px, size) {
                            if let Some(exam) = self.exam.as_mut() {
                                exam.session.chosen_point = Some(p.to_array());
                            }
                        }
                    }
                }
                None => {}
            }
            return;
        }

        // ---- study mode ---------------------------------------------------
        match self.tool {
            Tool::Select => {
                self.scene.select(picked);
                // Keep tree hover in sync with fresh selection.
            }
            Tool::Knife => {
                if let Some(id) = picked {
                    self.scene.knife_hide(id);
                }
            }
            Tool::Fade => {
                if let Some(id) = picked {
                    self.scene.toggle_fade(id);
                }
            }
            Tool::Isolate => {
                if let Some(id) = picked {
                    self.scene.toggle_isolate(id);
                }
            }
            Tool::Landmark => {
                if let Some(id) = picked {
                    if let Some((sid, p, n)) = self.ray_hit(Some(id), vp, px, size) {
                        self.open_new_landmark(sid, p.to_array(), n.to_array());
                    }
                }
            }
        }
    }

    pub fn ui_viewport(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let lang = self.lang;
        let avail = ui.available_size();
        if avail.x < 16.0 || avail.y < 16.0 {
            return;
        }
        let (rect, resp) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        // Bottom-right overlay: undo / redo / reset camera / show all / help,
        // next to the gizmo. Touch devices get larger targets.
        let touch = cfg!(target_os = "android");
        let gizmo_center = pos2(
            rect.right() - if touch { 48.0 } else { 46.0 },
            rect.bottom() - if touch { 48.0 } else { 46.0 },
        );
        let overlay_btn = if touch { 42.0 } else { 26.0 };
        let overlay_pad = if touch { 5.0 } else { 4.0 };
        let overlay_gap = if touch { 5.0 } else { 4.0 };
        let overlay_count = 5.0_f32;
        let overlay_width =
            overlay_btn * overlay_count + overlay_gap * (overlay_count - 1.0) + overlay_pad * 2.0;
        let overlay_group = Rect::from_min_size(
            pos2(
                rect.right() - if touch { 88.0 } else { 80.0 } - overlay_width,
                gizmo_center.y - (overlay_btn + overlay_pad * 2.0) * 0.5,
            ),
            vec2(overlay_width, overlay_btn + overlay_pad * 2.0),
        );

        // Build the help panel contents up front so its rect can be excluded from
        // viewport picking and click-to-select.
        let help_width = ((rect.width() - 24.0).max(200.0)).min(480.0);
        let help_items: Vec<(std::sync::Arc<egui::Galley>, f32)> = if self.help_open {
            let wrap = help_width - 24.0;
            let heading_font = theme::semibold_font(theme::FONT_MICRO);
            let body_font = FontId::new(theme::FONT_META, egui::FontFamily::Proportional);
            let view_lines: Vec<String> = if cfg!(target_os = "android") {
                vec![
                    tr(
                        lang,
                        "Orbit: one-finger drag  ·  Pan: two-finger drag",
                        "Xoay: kéo một ngón  ·  Di chuyển: kéo hai ngón",
                    )
                    .to_owned(),
                    tr(
                        lang,
                        "Zoom: pinch  ·  Tap: select  ·  Double-tap: focus",
                        "Thu phóng: chụm hai ngón  ·  Chạm: chọn  ·  Chạm đúp: lấy nét",
                    )
                    .to_owned(),
                ]
            } else if self.store.settings.touchpad {
                vec![
                    tr(
                        lang,
                        "Orbit: two-finger swipe  ·  Pan: Shift + two-finger swipe",
                        "Xoay: lướt hai ngón  ·  Di chuyển: Shift + lướt hai ngón",
                    )
                    .to_owned(),
                    tr(
                        lang,
                        "Zoom: pinch or Ctrl + wheel  ·  Focus: double-click",
                        "Thu phóng: chụm hai ngón hoặc Ctrl + con lăn  ·  Lấy nét: nhấp đúp",
                    )
                    .to_owned(),
                ]
            } else {
                vec![
                    tr(
                        lang,
                        "Orbit: middle mouse, right mouse, or Alt + drag",
                        "Xoay: chuột giữa, chuột phải hoặc Alt + kéo",
                    )
                    .to_owned(),
                    tr(
                        lang,
                        "Pan: Shift + drag  ·  Zoom: mouse wheel or pinch",
                        "Di chuyển: Shift + kéo  ·  Thu phóng: con lăn hoặc chụm",
                    )
                    .to_owned(),
                    tr(
                        lang,
                        "Focus: double-click a structure",
                        "Lấy nét: nhấp đúp vào một cấu trúc",
                    )
                    .to_owned(),
                ]
            };
            let sections: Vec<(&str, Vec<String>)> = vec![
                (tr(lang, "VIEW", "GÓC NHÌN"), view_lines),
                (
                    tr(lang, "TOOLS", "CÔNG CỤ"),
                    vec![
                        tr(
                            lang,
                            "V Select · K Knife · F Fade · I Isolate · L Landmark",
                            "V Chọn · K Dao mổ · F Làm mờ · I Cô lập · L Điểm mốc",
                        )
                        .to_owned(),
                        tr(
                            lang,
                            "Select glows the selected structure, visible through other structures",
                            "Chọn phát sáng cấu trúc đang chọn, nhìn xuyên qua các cấu trúc khác",
                        )
                        .to_owned(),
                        tr(
                            lang,
                            "Undo / Redo buttons in the corner · Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z",
                            "Nút Hoàn tác / Làm lại ở góc · Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z",
                        )
                        .to_owned(),
                        tr(
                            lang,
                            "Esc clears the selection or exits isolate",
                            "Esc bỏ chọn hoặc thoát cô lập",
                        )
                        .to_owned(),
                    ],
                ),
                (
                    tr(lang, "EXAM", "BÀI THI"),
                    vec![
                        tr(
                            lang,
                            "Enter submits the answer, then advances after feedback",
                            "Enter nộp câu trả lời, rồi chuyển câu sau phản hồi",
                        )
                        .to_owned(),
                        tr(
                            lang,
                            "Knife (K) works while answering and after feedback to hide structures; visible systems reset each question, hidden ones stay untouched",
                            "Dao mổ (K) dùng được khi trả lời và sau phản hồi để ẩn cấu trúc; hệ đang hiện đặt lại mỗi câu, hệ đang ẩn giữ nguyên",
                        )
                        .to_owned(),
                        tr(
                            lang,
                            "Show / hide whole systems in the exam panel; Undo / Redo buttons or Ctrl+Z / Ctrl+Y",
                            "Hiện / ẩn cả hệ trong bảng bài thi; nút Hoàn tác / Làm lại hoặc Ctrl+Z / Ctrl+Y",
                        )
                        .to_owned(),
                    ],
                ),
            ];
            let mut items = Vec::new();
            for (si, (title, lines)) in sections.iter().enumerate() {
                if si > 0 {
                    items.push((
                        painter.layout(String::new(), body_font.clone(), theme::TEXT, wrap),
                        7.0,
                    ));
                }
                items.push((
                    painter.layout(
                        title.to_string(),
                        heading_font.clone(),
                        theme::ACCENT_SOFT,
                        wrap,
                    ),
                    3.0,
                ));
                for line in lines {
                    items.push((
                        painter.layout(line.clone(), body_font.clone(), theme::TEXT, wrap),
                        3.0,
                    ));
                }
            }
            items
        } else {
            Vec::new()
        };
        let help_content_h: f32 = help_items.iter().map(|(g, gap)| g.size().y + gap).sum();
        let help_hint_h = 25.0_f32;
        let help_rect = if self.help_open {
            let panel_h = help_content_h + 20.0;
            let top = (rect.bottom() - 12.0 - help_hint_h - 8.0 - panel_h).max(rect.min.y + 12.0);
            Rect::from_min_size(pos2(rect.min.x + 12.0, top), vec2(help_width, panel_h))
        } else {
            Rect::NOTHING
        };

        // ---- camera input -------------------------------------------------
        let mods = ui.input(|i| i.modifiers);
        let delta = resp.drag_delta();
        let mut camera_interacting = resp.dragged();
        let multi_touch = ui.input(|i| i.multi_touch());
        let two_finger = multi_touch.filter(|m| m.num_touches >= 2);
        let touch_dragging =
            resp.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.any_touches());

        if let Some(mt) = two_finger {
            // Two-finger gesture: pinch to zoom, drag to pan. Suppress the
            // single-finger orbit while two fingers are on the glass.
            if (mt.zoom_delta - 1.0).abs() > 1e-4 {
                self.cam.distance_goal = (self.cam.distance_goal / mt.zoom_delta).clamp(0.10, 6.5);
            }
            if mt.translation_delta != Vec2::ZERO {
                let d = mt.translation_delta;
                self.cam.pan(d.x, d.y, rect.height());
            }
            self.last_hover_pick = None;
            camera_interacting = true;
        } else if delta != Vec2::ZERO {
            let orbit_drag = resp.dragged_by(egui::PointerButton::Middle)
                || resp.dragged_by(egui::PointerButton::Secondary)
                || (resp.dragged_by(egui::PointerButton::Primary) && mods.alt);
            let pan_drag =
                (resp.dragged_by(egui::PointerButton::Primary) && mods.shift && !mods.alt)
                    || (orbit_drag && mods.shift);
            if pan_drag {
                self.cam.pan(delta.x, delta.y, rect.height());
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                self.last_hover_pick = None;
                camera_interacting = true;
            } else if orbit_drag {
                self.cam.orbit(delta.x, delta.y);
                ui.ctx().set_cursor_icon(egui::CursorIcon::AllScroll);
                self.last_hover_pick = None;
                camera_interacting = true;
            } else if touch_dragging {
                // One-finger touch drag orbits the model, matching the
                // familiar "grab and turn" gesture on a tablet.
                self.cam.orbit(delta.x * 1.15, delta.y * 1.15);
                self.last_hover_pick = None;
                camera_interacting = true;
            }
        }
        if resp.hovered() {
            let (scroll, zoom) = ui.input(|i| {
                if two_finger.is_some() {
                    (Vec2::ZERO, 1.0)
                } else {
                    (i.smooth_scroll_delta, i.zoom_delta())
                }
            });
            if self.store.settings.touchpad {
                // Touchpad mode: two-finger swipe orbits, Shift+swipe pans,
                // and two-finger pinch (or Ctrl+wheel pinch) zooms.
                if scroll != Vec2::ZERO {
                    if mods.shift {
                        self.cam.pan(scroll.x, scroll.y, rect.height());
                    } else {
                        let sensitivity = 0.55;
                        self.cam
                            .orbit(scroll.x * sensitivity, scroll.y * sensitivity);
                    }
                    self.last_hover_pick = None;
                    camera_interacting = true;
                }
            } else if scroll.y.abs() > 0.0 {
                // Mouse mode: wheel scroll zooms as before.
                self.cam.zoom(scroll.y * 0.0065);
                self.last_hover_pick = None;
                camera_interacting = true;
            }
            if (zoom - 1.0).abs() > 1e-4 {
                self.cam.distance_goal = (self.cam.distance_goal / zoom).clamp(0.10, 6.5);
                self.last_hover_pick = None;
                camera_interacting = true;
            }
        }

        // ---- adaptive quality: fast while the camera moves ------------------
        let fast_mode =
            self.store.settings.fast_moving && (camera_interacting || self.cam.is_moving());
        let base_scale = self.store.settings.render_scale.clamp(1.0, 1.5);
        let render_scale = if fast_mode {
            base_scale.min(1.0)
        } else {
            base_scale
        };
        let target_w = (rect.width() * render_scale).round().max(1.0) as u32;
        let target_h = (rect.height() * render_scale).round().max(1.0) as u32;
        let scale_x = target_w as f32 / rect.width().max(1.0);
        let scale_y = target_h as f32 / rect.height().max(1.0);
        let highlight_target = self
            .highlight_target()
            .filter(|&id| self.scene.is_visible(id));
        let pulse = if highlight_target.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
            highlight_pulse(ui.input(|i| i.time))
        } else {
            0.0
        };
        let render_settings = anatomy_render::RenderSettings {
            contours: if fast_mode {
                0.0
            } else {
                self.store.settings.contours
            },
            cavity: if fast_mode {
                0.0
            } else {
                self.store.settings.cavity
            },
            contrast: self.store.settings.contrast,
            pastel: self.store.settings.pastel,
            highlight: highlight_target,
            pulse,
        };
        let msaa = if fast_mode {
            1
        } else {
            self.store.settings.msaa
        };
        // Make sure the full-quality frame is painted after movement stops.
        if self.fast_render_active && !fast_mode {
            ui.ctx().request_repaint();
        }
        self.fast_render_active = fast_mode;

        // ---- target texture: resize + register / refresh with egui --------
        let target_changed = {
            let Some(renderer) = self.renderer.as_mut() else {
                return;
            };
            renderer.resize(target_w, target_h, msaa)
        };
        if target_changed || self.tex_id.is_none() || self.tex_size != (target_w, target_h) {
            if let Some(rs) = frame.wgpu_render_state() {
                if let Some(renderer) = self.renderer.as_ref() {
                    if let Some(view) = renderer.target_view() {
                        let mut r = rs.renderer.write();
                        let id = match self.tex_id {
                            Some(id) => {
                                r.update_egui_texture_from_wgpu_texture(
                                    &rs.device,
                                    view,
                                    wgpu::FilterMode::Linear,
                                    id,
                                );
                                id
                            }
                            None => r.register_native_texture(
                                &rs.device,
                                view,
                                wgpu::FilterMode::Linear,
                            ),
                        };
                        drop(r);
                        self.tex_id = Some(id);
                        self.tex_size = (target_w, target_h);
                    }
                }
            }
        }
        let Some(tex_id) = self.tex_id else {
            return;
        };

        let aspect = target_w as f32 / target_h as f32;
        let vp = self.cam.view_projection(aspect);
        let eye = self.cam.eye();
        let (near, far) = self.cam.near_far();
        // Fixed world-space studio lights (front view looks from -Y, Z-up):
        // warm key from upper-left-front, cool fill from right/back/up.
        let key_dir = Vec3::new(-3.0, -4.0, 4.0).normalize();
        let fill_dir = Vec3::new(2.0, 3.0, 3.0).normalize();

        // ---- hover picking (throttled) -------------------------------------
        let exam_phase = self.exam.as_ref().map(|e| e.session.phase);
        let hover_ok = self.tool == Tool::Select
            && !self.cam.is_moving()
            && !resp.dragged()
            && match (
                exam_phase,
                self.exam.as_ref().and_then(|e| e.session.current()),
            ) {
                (None, _) => true,
                (Some(Phase::Answering), Some(Question::Structure { .. })) => self
                    .exam
                    .as_ref()
                    .is_some_and(|e| e.session.config.kind == ExamKind::Locate),
                _ => false,
            };
        let hover_px = resp
            .hover_pos()
            .filter(|p| {
                rect.contains(*p)
                    && !overlay_group.contains(*p)
                    && !(self.help_open && help_rect.contains(*p))
            })
            .map(|p| ((p.x - rect.min.x) * scale_x, (p.y - rect.min.y) * scale_y));
        if hover_ok {
            if let Some(px) = hover_px {
                let now = Instant::now();
                let moved = self.last_hover_pick.map_or(true, |(lp, _)| {
                    (lp.0 - px.0).abs() + (lp.1 - px.1).abs() > 1.5
                });
                let cooled = self
                    .last_hover_pick
                    .map_or(true, |(_, t)| now.duration_since(t).as_millis() >= 32);
                if moved && cooled {
                    let id = self.pick_structure(vp, px, (target_w, target_h));
                    self.last_hover_pick = Some((px, now));
                    self.scene.set_hovered(id);
                } else if moved {
                    ui.ctx().request_repaint_after(Duration::from_millis(32));
                }
            }
        } else if hover_px.is_none() && exam_phase != Some(Phase::Feedback) {
            self.scene.set_hovered(None);
            self.last_hover_pick = None;
        }

        // ---- render ---------------------------------------------------------
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.render(
                vp,
                eye,
                key_dir,
                fill_dir,
                near,
                far,
                render_settings,
                &self.scene,
            );
        }
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(tex_id, rect, uv, Color32::WHITE);

        // ---- landmark pins (study mode) -------------------------------------
        let mut pin_centers: Vec<(u32, Pos2)> = Vec::new();
        if self.exam.is_none() {
            for lm in &self.store.landmarks {
                let Some(p) = project_point(vp, rect, lm.pos) else {
                    continue;
                };
                if !rect.contains(p) {
                    continue;
                }
                let color = match lm.kind {
                    crate::store::LandmarkKind::Note => theme::INFO_COLOR,
                    crate::store::LandmarkKind::Structure => theme::ACCENT,
                };
                let head = pos2(p.x, p.y - 11.0);
                painter.line_segment(
                    [p, pos2(p.x, p.y - 7.0)],
                    Stroke::new(1.6, theme::OVERLAY_SHADOW),
                );
                painter.circle_filled(head, 6.5, theme::OVERLAY_SHADOW);
                painter.circle_filled(head, 5.0, color);
                painter.circle_stroke(head, 5.0, Stroke::new(1.2, theme::OVERLAY_RIM));
                painter.circle_filled(p, 2.0, theme::OVERLAY_RIM);
                pin_centers.push((lm.id, head));
            }
        }

        // ---- exam markers ---------------------------------------------------
        if let Some(exam) = &self.exam {
            let session = &exam.session;
            if let Some(Question::Landmark { anchor, .. }) = session.current() {
                if let Some(cp) = session.chosen_point {
                    if let Some(p) = project_point(vp, rect, cp) {
                        draw_marker_dot(&painter, p, theme::ACCENT_SOFT, 5.0);
                    }
                }
                if session.phase == Phase::Feedback {
                    if let Some(res) = session.results.last() {
                        if res.question.is_landmark() {
                            let ap = project_point(vp, rect, *anchor);
                            if let Some(ap) = ap {
                                let rc = theme::OK_COLOR;
                                painter.circle_filled(ap, 8.5, theme::OVERLAY_SHADOW);
                                painter.circle_stroke(ap, 8.0, Stroke::new(2.6, rc));
                                painter.line_segment(
                                    [pos2(ap.x - 4.0, ap.y), pos2(ap.x + 4.0, ap.y)],
                                    Stroke::new(2.0, rc),
                                );
                                painter.line_segment(
                                    [pos2(ap.x, ap.y - 4.0), pos2(ap.x, ap.y + 4.0)],
                                    Stroke::new(2.0, rc),
                                );
                            }
                            let cp = res.point.and_then(|q| project_point(vp, rect, q));
                            if let Some(cp) = cp {
                                let c = if res.correct {
                                    theme::OK_COLOR
                                } else {
                                    theme::ERR_COLOR
                                };
                                draw_marker_dot(&painter, cp, c, 5.0);
                                if let Some(ap) = ap {
                                    painter.line_segment(
                                        [ap, cp],
                                        Stroke::new(1.6, theme::color_alpha(c, 190)),
                                    );
                                    let mid = pos2((ap.x + cp.x) * 0.5, (ap.y + cp.y) * 0.5 - 12.0);
                                    let txt = match res.ratio {
                                        Some(r) => format!(
                                            "{:.1}% / {:.1}%",
                                            r * 100.0,
                                            session.config.penalty_ratio * 100.0
                                        ),
                                        None => String::new(),
                                    };
                                    let galley = painter.layout_no_wrap(
                                        txt,
                                        theme::semibold_font(theme::FONT_META),
                                        theme::TEXT,
                                    );
                                    let bg = Rect::from_center_size(
                                        mid - vec2(0.0, -0.0),
                                        galley.size() + vec2(10.0, 5.0),
                                    );
                                    painter.rect_filled(
                                        bg,
                                        CornerRadius::same(theme::RADIUS_SM),
                                        theme::OVERLAY_BG,
                                    );
                                    painter.galley(
                                        pos2(
                                            bg.center().x - galley.size().x * 0.5,
                                            bg.center().y - galley.size().y * 0.5,
                                        ),
                                        galley,
                                        Color32::WHITE,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // ---- orientation gizmo (neutral instrument) ---------------------------
        let (right, up) = self.cam.right_up();
        let origin = gizmo_center;
        painter.circle_filled(origin, 27.0, theme::OVERLAY_SOFT);
        painter.circle_stroke(origin, 27.0, Stroke::new(1.0, theme::OVERLAY_BORDER));
        let axes = [
            (Vec3::X, theme::AXIS_X, "X"),
            (Vec3::Y, theme::AXIS_Y, "Y"),
            (Vec3::Z, theme::AXIS_Z, "Z"),
        ];
        for (axis, color, label) in axes {
            let x = axis.dot(right);
            let y = axis.dot(up);
            let neg_tip = pos2(origin.x - x * 11.0, origin.y + y * 11.0);
            painter.line_segment(
                [origin, neg_tip],
                Stroke::new(1.0, theme::color_alpha(color, 80)),
            );
            let tip = pos2(origin.x + x * 18.0, origin.y - y * 18.0);
            painter.line_segment([origin, tip], Stroke::new(2.0, color));
            painter.circle_filled(tip, 2.8, color);
            let lp = pos2(origin.x + x * 30.0, origin.y - y * 30.0);
            painter.text(
                lp,
                Align2::CENTER_CENTER,
                label,
                FontId::new(theme::FONT_MICRO, egui::FontFamily::Proportional),
                color,
            );
        }
        painter.circle_filled(origin, 2.0, theme::TEXT_DIM);

        // ---- overlay: reset camera / show all / help (bottom-right) -----------
        painter.rect_filled(
            overlay_group.translate(vec2(3.0, 3.0)),
            CornerRadius::same(theme::RADIUS_MD),
            theme::OVERLAY_SHADOW,
        );
        painter.rect_filled(
            overlay_group,
            CornerRadius::same(theme::RADIUS_MD),
            theme::OVERLAY_BG,
        );
        painter.rect_stroke(
            overlay_group,
            CornerRadius::same(theme::RADIUS_MD),
            Stroke::new(theme::BORDER_W, theme::OVERLAY_BORDER),
            StrokeKind::Inside,
        );
        let make_btn_rect = |i: f32| {
            Rect::from_min_size(
                pos2(
                    overlay_group.min.x + overlay_pad + i * (overlay_btn + overlay_gap),
                    overlay_group.min.y + overlay_pad,
                ),
                Vec2::splat(overlay_btn),
            )
        };
        let undo_rect = make_btn_rect(0.0);
        let redo_rect = make_btn_rect(1.0);
        let reset_rect = make_btn_rect(2.0);
        let show_rect = make_btn_rect(3.0);
        let help_btn_rect = make_btn_rect(4.0);
        let can_undo = self.history_allowed() && self.scene.can_undo();
        let can_redo = self.history_allowed() && self.scene.can_redo();
        let undo_resp = ui
            .interact(
                undo_rect,
                ui.scope_id().with("viewport_undo"),
                if can_undo {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            )
            .on_hover_text(tr(lang, "Undo (Ctrl+Z)", "Hoàn tác (Ctrl+Z)"));
        let undo_resp = if can_undo {
            undo_resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            undo_resp
        };
        let redo_resp = ui
            .interact(
                redo_rect,
                ui.scope_id().with("viewport_redo"),
                if can_redo {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            )
            .on_hover_text(tr(
                lang,
                "Redo (Ctrl+Y / Ctrl+Shift+Z)",
                "Làm lại (Ctrl+Y / Ctrl+Shift+Z)",
            ));
        let redo_resp = if can_redo {
            redo_resp.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            redo_resp
        };
        let reset_resp = ui
            .interact(
                reset_rect,
                ui.scope_id().with("viewport_reset_camera"),
                egui::Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tr(lang, "Reset camera", "Đặt lại camera"));
        let show_resp = ui
            .interact(
                show_rect,
                ui.scope_id().with("viewport_show_all"),
                egui::Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tr(
                lang,
                "Show all structures (reference helpers stay hidden)",
                "Hiện toàn bộ cấu trúc (ẩn đường/mặt phẳng tham chiếu)",
            ));
        let help_resp = ui
            .interact(
                help_btn_rect,
                ui.scope_id().with("viewport_help"),
                egui::Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tr(lang, "Controls & shortcuts", "Điều khiển & phím tắt"));
        for (rect_btn, resp_btn, icon_btn, active, enabled) in [
            (undo_rect, &undo_resp, Icon::Undo, false, can_undo),
            (redo_rect, &redo_resp, Icon::Redo, false, can_redo),
            (reset_rect, &reset_resp, Icon::Reset, false, true),
            (show_rect, &show_resp, Icon::Eye, false, true),
            (help_btn_rect, &help_resp, Icon::Help, self.help_open, true),
        ] {
            if active {
                painter.rect_filled(
                    rect_btn,
                    CornerRadius::same(theme::RADIUS_SM),
                    theme::ACCENT,
                );
                painter.rect_stroke(
                    rect_btn,
                    CornerRadius::same(theme::RADIUS_SM),
                    Stroke::new(theme::BORDER_W, theme::OUTLINE),
                    StrokeKind::Inside,
                );
            } else if enabled && resp_btn.hovered() {
                painter.rect_filled(
                    rect_btn,
                    CornerRadius::same(theme::RADIUS_SM),
                    theme::BG_HOVER,
                );
                painter.rect_stroke(
                    rect_btn,
                    CornerRadius::same(theme::RADIUS_SM),
                    Stroke::new(theme::BORDER_W, theme::BORDER_STRONG),
                    StrokeKind::Inside,
                );
            }
            let tint = if active {
                theme::ON_ACCENT
            } else if !enabled {
                theme::TEXT_FAINT
            } else if resp_btn.hovered() {
                theme::TEXT
            } else {
                theme::TEXT_DIM
            };
            icons::draw(&painter, rect_btn.shrink(5.0), icon_btn, tint);
        }
        if undo_resp.clicked() {
            self.undo_scene();
        }
        if redo_resp.clicked() {
            self.redo_scene();
        }
        if reset_resp.clicked() {
            self.cam.reset();
        }
        if show_resp.clicked() {
            if let Some(data) = self.data.as_ref() {
                let anatomy = data.anatomy();
                reset_scene(anatomy, &mut self.scene);
            } else {
                self.scene.show_all();
                self.scene.select(None);
            }
            self.reapply_levels_after_reset();
        }
        if help_resp.clicked() {
            self.help_open = !self.help_open;
        }

        // ---- help panel (bottom-left, above the tool status strip) ------------
        if self.help_open {
            painter.rect_filled(
                help_rect,
                CornerRadius::same(theme::RADIUS_MD),
                theme::HELP_BG,
            );
            painter.rect_stroke(
                help_rect,
                CornerRadius::same(theme::RADIUS_MD),
                Stroke::new(theme::BORDER_W, theme::OVERLAY_BORDER),
                StrokeKind::Inside,
            );
            let mut y = help_rect.min.y + 10.0;
            let x = help_rect.min.x + 12.0;
            for (galley, gap) in &help_items {
                let h = galley.size().y;
                if h > 0.0 {
                    painter.galley(pos2(x, y), galley.clone(), theme::TEXT);
                }
                y += h + gap;
            }
        }

        // ---- tool hint strip (bottom-left) -------------------------------------
        let hint_text = format!(
            "{}  ·  {}",
            self.tool.label(lang),
            self.tool.short_hint(lang)
        );
        let hint_galley = painter.layout_no_wrap(
            hint_text,
            FontId::new(theme::FONT_META, egui::FontFamily::Proportional),
            theme::TEXT_DIM,
        );
        let hint_icon = 13.0_f32;
        let hint_gap = 6.0_f32;
        let hint_pad_x = 9.0_f32;
        let hint_pad_y = 5.0_f32;
        // On touch devices the hint strip is hidden when the viewport is too
        // narrow to fit it beside the enlarged button overlay.
        let show_hint = !cfg!(target_os = "android") || rect.width() >= 760.0;
        let hint_rect = if show_hint {
            Rect::from_min_size(
                pos2(
                    rect.min.x + 12.0,
                    rect.bottom() - 12.0 - (hint_galley.size().y + hint_pad_y * 2.0),
                ),
                vec2(
                    hint_galley.size().x + hint_icon + hint_gap + hint_pad_x * 2.0,
                    hint_galley.size().y + hint_pad_y * 2.0,
                ),
            )
        } else {
            Rect::NOTHING
        };
        if show_hint {
            painter.rect_filled(
                hint_rect,
                CornerRadius::same(theme::RADIUS_MD),
                theme::OVERLAY_BG,
            );
            painter.rect_stroke(
                hint_rect,
                CornerRadius::same(theme::RADIUS_MD),
                Stroke::new(theme::BORDER_W, theme::OVERLAY_BORDER),
                StrokeKind::Inside,
            );
            let hint_icon_rect = Rect::from_center_size(
                pos2(
                    hint_rect.min.x + hint_pad_x + hint_icon * 0.5,
                    hint_rect.center().y,
                ),
                Vec2::splat(hint_icon),
            );
            icons::draw(&painter, hint_icon_rect, self.tool.icon(), theme::TEXT_DIM);
            painter.galley(
                pos2(
                    hint_rect.min.x + hint_pad_x + hint_icon + hint_gap,
                    hint_rect.center().y - hint_galley.size().y * 0.5,
                ),
                hint_galley,
                theme::TEXT_DIM,
            );
        }

        // ---- hovered structure label near the cursor (study mode only) --------
        if self.exam.is_none() {
            if let Some(pointer) = ui.ctx().pointer_hover_pos() {
                let blocked = overlay_group.contains(pointer)
                    || hint_rect.contains(pointer)
                    || (self.help_open && help_rect.contains(pointer));
                if rect.contains(pointer) && !blocked && !resp.dragged() {
                    if let Some(id) = self.scene.hovered {
                        if self.scene.is_visible(id) {
                            if let Some(data) = self.data.as_ref() {
                                let name = data.anatomy().structure_name(id, lang);
                                let galley = painter.layout_no_wrap(
                                    name.to_string(),
                                    theme::semibold_font(theme::FONT_META),
                                    theme::TEXT,
                                );
                                let size = galley.size() + vec2(16.0, 8.0);
                                let mut x = pointer.x + 16.0;
                                let mut y = pointer.y + 18.0;
                                if x + size.x > rect.right() - 10.0 {
                                    x = pointer.x - 16.0 - size.x;
                                }
                                if y + size.y > rect.bottom() - 10.0 {
                                    y = pointer.y - 16.0 - size.y;
                                }
                                let chip = Rect::from_min_size(pos2(x, y), size);
                                painter.rect_filled(
                                    chip,
                                    CornerRadius::same(theme::RADIUS_SM),
                                    theme::HELP_BG,
                                );
                                painter.rect_stroke(
                                    chip,
                                    CornerRadius::same(theme::RADIUS_SM),
                                    Stroke::new(theme::BORDER_W, theme::OVERLAY_BORDER),
                                    StrokeKind::Inside,
                                );
                                painter.galley(chip.min + vec2(8.0, 4.0), galley, theme::TEXT);
                            }
                        }
                    }
                }
            }
        }

        // ---- click / double-click actions ------------------------------------
        if let Some(pos) = resp.interact_pointer_pos() {
            let over_ui = overlay_group.contains(pos)
                || hint_rect.contains(pos)
                || (self.help_open && help_rect.contains(pos));
            if !over_ui {
                let px = (
                    (pos.x - rect.min.x) * scale_x,
                    (pos.y - rect.min.y) * scale_y,
                );
                if resp.double_clicked() && self.exam.is_none() {
                    let mut id = self.scene.hovered;
                    if id.is_none() {
                        id = self.pick_structure(vp, px, (target_w, target_h));
                    }
                    if let Some(id) = id {
                        self.select_structure(id, true);
                        self.tool = Tool::Select;
                    }
                } else if resp.clicked() {
                    self.handle_viewport_click(vp, px, (target_w, target_h), pos, &pin_centers);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{feedback_correct_structure, highlight_pulse};
    use crate::exam::{QResult, Question};

    #[test]
    fn highlight_pulse_cycles_smoothly_within_unit_range() {
        let period = 1.2;
        assert!(highlight_pulse(0.0).abs() < 1e-6);
        assert!((highlight_pulse(period * 0.5) - 1.0).abs() < 1e-6);
        assert!((highlight_pulse(period) - highlight_pulse(0.0)).abs() < 1e-6);
        for i in 0..=120 {
            let p = highlight_pulse(period * i as f64 / 60.0);
            assert!((0.0..=1.0).contains(&p));
        }
    }

    #[test]
    fn feedback_glow_targets_correct_answer_not_chosen_structure() {
        let result = |question: Question, chosen: Option<u32>, correct: bool| QResult {
            question,
            chosen,
            point: None,
            correct,
            timed_out: false,
            ratio: None,
            typed: None,
            grade: None,
        };
        let structure = |target: u32| Question::Structure {
            target,
            options: Vec::new(),
        };
        assert_eq!(
            feedback_correct_structure(&result(structure(5), Some(3), false)),
            Some(5)
        );
        assert_eq!(
            feedback_correct_structure(&result(structure(5), Some(5), true)),
            Some(5)
        );
        assert_eq!(
            feedback_correct_structure(&result(structure(5), None, false)),
            Some(5)
        );
        assert_eq!(
            feedback_correct_structure(&result(
                Question::Landmark {
                    name: "x".into(),
                    anchor: [0.0; 3],
                },
                Some(3),
                false
            )),
            None
        );
    }
}
