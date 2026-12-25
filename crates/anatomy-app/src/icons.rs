//! Hand-drawn stroke icon set used across the app.
//!
//! Icons are painted with `egui::Painter` on a normalized 2x2 grid centered in
//! the supplied rect so they stay crisp at any DPI and never depend on a symbol
//! font being installed. Keep every icon on the same stroke weight and padding.

use eframe::egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Select,
    Knife,
    Fade,
    Isolate,
    Landmark,
    Close,
    Reset,
    Undo,
    Redo,
    ChevronRight,
    ChevronDown,
    Eye,
    EyeOff,
    CircleHalf,
    Dot,
    Crosshair,
    Filter,
    Search,
    Help,
    More,
    PanelRight,
}

/// Allocate a square slot and paint `icon` centered in it.
pub fn show(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    draw(ui.painter(), rect, icon, color);
    resp
}

/// Paint `icon` into the largest centered square inside `rect`.
pub fn draw(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    if s <= 0.5 {
        return;
    }
    let c = rect.center();
    let u = s * 0.34;
    let stroke = Stroke::new((s * 0.09).clamp(1.2, 2.0), color);
    let pt = |x: f32, y: f32| pos2(c.x + x * u, c.y + y * u);

    let polyline = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|&(x, y)| pt(x, y)).collect();
        painter.add(Shape::line(pts, stroke));
    };
    let closed_polyline = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|&(x, y)| pt(x, y)).collect();
        painter.add(Shape::closed_line(pts, stroke));
    };

    match icon {
        Icon::Select => {
            closed_polyline(&[
                (-0.55, -0.85),
                (-0.55, 0.55),
                (-0.18, 0.22),
                (0.08, 0.85),
                (0.38, 0.72),
                (0.12, 0.12),
                (0.6, 0.08),
            ]);
        }
        Icon::Knife => {
            // Scalpel: handle + angled blade.
            painter.line_segment([pt(-0.8, 0.8), pt(-0.05, 0.05)], stroke);
            closed_polyline(&[(-0.12, 0.02), (0.55, -0.65), (0.85, -0.85), (0.45, -0.2)]);
        }
        Icon::Fade | Icon::CircleHalf => {
            painter.circle_stroke(c, u * 0.8, stroke);
            let mut half = Vec::with_capacity(16);
            half.push(pt(0.0, -0.8));
            for i in 1..=12 {
                let a = -PI * 0.5 + PI * i as f32 / 12.0;
                half.push(pt(a.cos() * 0.8, a.sin() * 0.8));
            }
            let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80);
            painter.add(Shape::convex_polygon(half, fill, Stroke::NONE));
        }
        Icon::Isolate => {
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                painter.line_segment([pt(sx * 0.85, sy * 0.85), pt(sx * 0.3, sy * 0.85)], stroke);
                painter.line_segment([pt(sx * 0.85, sy * 0.85), pt(sx * 0.85, sy * 0.3)], stroke);
            }
            painter.circle_filled(c, u * 0.18, color);
        }
        Icon::Landmark => {
            let pin_center = pt(0.0, -0.25);
            painter.circle_stroke(pin_center, u * 0.5, stroke);
            painter.line_segment([pt(-0.35, 0.1), pt(0.0, 0.85)], stroke);
            painter.line_segment([pt(0.35, 0.1), pt(0.0, 0.85)], stroke);
            painter.circle_filled(pin_center, u * 0.16, color);
        }
        Icon::Close => {
            painter.line_segment([pt(-0.65, -0.65), pt(0.65, 0.65)], stroke);
            painter.line_segment([pt(0.65, -0.65), pt(-0.65, 0.65)], stroke);
        }
        Icon::Reset => {
            // Home plate.
            polyline(&[(-0.8, -0.05), (0.0, -0.8), (0.8, -0.05)]);
            polyline(&[(-0.55, -0.05), (-0.55, 0.75), (0.55, 0.75), (0.55, -0.05)]);
            polyline(&[(-0.16, 0.75), (-0.16, 0.35), (0.16, 0.35), (0.16, 0.75)]);
        }
        Icon::Undo | Icon::Redo => {
            // U-turn arrow; Redo mirrors Undo horizontally.
            let sx = if icon == Icon::Undo { 1.0 } else { -1.0 };
            polyline(&[(-0.4 * sx, -0.15), (-0.85 * sx, 0.25), (-0.4 * sx, 0.65)]);
            polyline(&[
                (-0.85 * sx, 0.25),
                (-0.1 * sx, 0.25),
                (0.25 * sx, 0.1),
                (0.5 * sx, -0.2),
                (0.55 * sx, -0.75),
            ]);
        }
        Icon::ChevronRight => {
            polyline(&[(-0.35, -0.55), (0.3, 0.0), (-0.35, 0.55)]);
        }
        Icon::ChevronDown => {
            polyline(&[(-0.55, -0.3), (0.0, 0.35), (0.55, -0.3)]);
        }
        Icon::Eye | Icon::EyeOff => {
            let mut points = Vec::with_capacity(26);
            for i in 0..=12 {
                let t = -1.0 + 2.0 * i as f32 / 12.0;
                points.push(pt(t * 0.95, -0.6 * (1.0 - t * t)));
            }
            for i in (0..12).rev() {
                let t = -1.0 + 2.0 * i as f32 / 12.0;
                points.push(pt(t * 0.95, 0.6 * (1.0 - t * t)));
            }
            painter.add(Shape::closed_line(points, stroke));
            painter.circle_stroke(c, u * 0.28, stroke);
            painter.circle_filled(c, u * 0.12, color);
            if icon == Icon::EyeOff {
                painter.line_segment([pt(-0.85, 0.8), pt(0.85, -0.8)], stroke);
            }
        }
        Icon::Dot => {
            painter.circle_filled(c, u * 0.42, color);
        }
        Icon::Crosshair => {
            painter.circle_stroke(c, u * 0.65, stroke);
            for (dx, dy) in [(1.0_f32, 0.0_f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                painter.line_segment([pt(dx * 0.65, dy * 0.65), pt(dx * 0.95, dy * 0.95)], stroke);
            }
            painter.circle_filled(c, u * 0.14, color);
        }
        Icon::Filter => {
            closed_polyline(&[
                (-0.85, -0.65),
                (0.85, -0.65),
                (0.22, 0.0),
                (0.22, 0.75),
                (-0.22, 0.52),
                (-0.22, 0.0),
            ]);
        }
        Icon::Search => {
            painter.circle_stroke(pt(-0.15, -0.15), u * 0.55, stroke);
            painter.line_segment([pt(0.22, 0.22), pt(0.82, 0.82)], stroke);
        }
        Icon::Help => {
            painter.circle_stroke(c, u * 0.85, stroke);
            polyline(&[
                (-0.34, -0.18),
                (-0.2, -0.4),
                (0.0, -0.46),
                (0.24, -0.38),
                (0.32, -0.16),
                (0.22, 0.06),
                (0.04, 0.16),
                (0.0, 0.36),
            ]);
            painter.circle_filled(pt(0.0, 0.62), u * 0.11, color);
        }
        Icon::More => {
            for x in [-0.55_f32, 0.0, 0.55] {
                painter.circle_filled(pt(x, 0.0), u * 0.2, color);
            }
        }
        Icon::PanelRight => {
            closed_polyline(&[(-0.82, -0.65), (0.82, -0.65), (0.82, 0.65), (-0.82, 0.65)]);
            painter.line_segment([pt(0.22, -0.65), pt(0.22, 0.65)], stroke);
        }
    }
}
