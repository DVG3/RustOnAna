//! 3D viewport: offscreen wgpu scene rendered into an egui image, camera
//! input, CPU picking, landmark pins and exam markers.

use super::{App, Tool};
use crate::exam::{Phase, Question};
use crate::theme::{self, tr};
use anatomy_core::project_to_screen;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2,
};
use glam::{Mat4, Vec3};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static FPS_OVERLAY: OnceLock<bool> = OnceLock::new();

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
    painter.circle_filled(p, radius + 2.0, Color32::from_black_alpha(190));
    painter.circle_filled(p, radius, color);
    painter.circle_stroke(p, radius + 2.0, Stroke::new(1.2, Color32::from_white_alpha(210)));
}

impl App {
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
        let exam_info = self
            .exam
            .as_ref()
            .map(|e| (e.session.phase, e.session.current().cloned()));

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
        if let Some((phase, question)) = exam_info {
            if phase != Phase::Answering {
                return;
            }
            if self.tool == Tool::Knife {
                if let Some(id) = picked {
                    self.scene.knife_hide(id);
                }
                return;
            }
            match question {
                Some(Question::Structure { .. }) => {
                    self.scene.select(picked);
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

        // ---- camera input -------------------------------------------------
        let mods = ui.input(|i| i.modifiers);
        let delta = resp.drag_delta();
        let mut camera_interacting = resp.dragged();
        if delta != Vec2::ZERO {
            let orbit_drag = resp.dragged_by(egui::PointerButton::Middle)
                || resp.dragged_by(egui::PointerButton::Secondary)
                || (resp.dragged_by(egui::PointerButton::Primary) && mods.alt);
            let pan_drag = (resp.dragged_by(egui::PointerButton::Primary) && mods.shift && !mods.alt)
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
            }
        }
        if resp.hovered() {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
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
        let fast_mode = self.store.settings.fast_moving
            && (camera_interacting || self.cam.is_moving());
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
            && match (exam_phase, self.exam.as_ref().and_then(|e| e.session.current())) {
                (None, _) => true,
                (Some(Phase::Answering), Some(Question::Structure { .. })) => true,
                _ => false,
            };
        let hover_px = resp
            .hover_pos()
            .filter(|p| rect.contains(*p))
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
        let painter = ui.painter_at(rect);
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
                    Stroke::new(1.6, Color32::from_black_alpha(170)),
                );
                painter.circle_filled(head, 6.5, Color32::from_black_alpha(190));
                painter.circle_filled(head, 5.0, color);
                painter.circle_stroke(head, 5.0, Stroke::new(1.2, Color32::from_white_alpha(220)));
                painter.circle_filled(p, 2.0, Color32::from_white_alpha(230));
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
                                painter.circle_filled(ap, 8.5, Color32::from_black_alpha(190));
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
                                let c = if res.correct { theme::OK_COLOR } else { theme::ERR_COLOR };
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
                                        FontId::proportional(12.0),
                                        Color32::WHITE,
                                    );
                                    let bg = Rect::from_center_size(
                                        mid - vec2(0.0, -0.0),
                                        galley.size() + vec2(10.0, 5.0),
                                    );
                                    painter.rect_filled(bg, CornerRadius::same(5), Color32::from_black_alpha(190));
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

        // ---- orientation gizmo ----------------------------------------------
        let (right, up) = self.cam.right_up();
        let origin = pos2(rect.right() - 46.0, rect.bottom() - 46.0);
        painter.circle_filled(origin, 27.0, Color32::from_black_alpha(110));
        painter.circle_stroke(origin, 27.0, Stroke::new(1.0, Color32::from_white_alpha(22)));
        let axes = [
            (Vec3::X, Color32::from_rgb(248, 113, 113), "X"),
            (Vec3::Y, Color32::from_rgb(74, 222, 128), "Y"),
            (Vec3::Z, Color32::from_rgb(96, 165, 250), "Z"),
        ];
        for (axis, color, label) in axes {
            let x = axis.dot(right);
            let y = axis.dot(up);
            let tip = pos2(origin.x + x * 19.0, origin.y - y * 19.0);
            painter.line_segment([origin, tip], Stroke::new(2.0, color));
            painter.circle_filled(tip, 3.2, color);
            let lp = pos2(origin.x + x * 30.0, origin.y - y * 30.0);
            painter.text(
                lp,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.0),
                color,
            );
        }

        // ---- overlay: tool badge (top-left) ---------------------------------
        let show_fps = *FPS_OVERLAY.get_or_init(|| std::env::var_os("RUSTONANA_FPS").is_some());
        let badge = if show_fps {
            let dt = ui.input(|i| i.stable_dt).max(1e-4);
            format!("{} · {}  ·  {:.0} fps", self.tool.glyph(), self.tool.label(lang), 1.0 / dt)
        } else {
            format!("{} · {}", self.tool.glyph(), self.tool.label(lang))
        };
        let badge_galley = painter.layout_no_wrap(
            badge,
            FontId::proportional(13.0),
            theme::ACCENT_SOFT,
        );
        let badge_rect = Rect::from_min_size(
            rect.min + vec2(12.0, 12.0),
            badge_galley.size() + vec2(18.0, 10.0),
        );
        painter.rect_filled(
            badge_rect,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(12, 14, 20, 185),
        );
        painter.rect_stroke(
            badge_rect,
            CornerRadius::same(8),
            Stroke::new(1.0, Color32::from_white_alpha(22)),
            StrokeKind::Inside,
        );
        painter.galley(
            badge_rect.min + vec2(9.0, 5.0),
            badge_galley,
            theme::ACCENT_SOFT,
        );

        // ---- controls hint (bottom-left) ------------------------------------
        let hint = if self.store.settings.touchpad {
            tr(
                lang,
                "2-finger swipe orbit  ·  2-finger pinch zoom  ·  Shift+swipe pan  ·  Double-click focus",
                "Lướt 2 ngón xoay  ·  Chụm 2 ngón zoom  ·  Shift+lướt pan  ·  Nhấp đúp lấy nét",
            )
        } else {
            tr(
                lang,
                "MMB / Alt+LMB orbit  ·  Shift+drag pan  ·  Wheel zoom  ·  Double-click focus",
                "Chuột giữa / Alt+trái xoay  ·  Shift+kéo di chuyển  ·  Cuộn thu phóng  ·  Nhấp đúp lấy nét",
            )
        };
        let hint_color = Color32::from_rgba_unmultiplied(165, 176, 196, 190);
        painter.text(
            pos2(rect.min.x + 14.0, rect.bottom() - 12.0),
            Align2::LEFT_BOTTOM,
            hint,
            FontId::proportional(11.5),
            hint_color,
        );

        // ---- click / double-click actions ------------------------------------
        if let Some(pos) = resp.interact_pointer_pos() {
            let px = ((pos.x - rect.min.x) * scale_x, (pos.y - rect.min.y) * scale_y);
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
