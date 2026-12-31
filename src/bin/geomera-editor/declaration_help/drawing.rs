use super::Declaration;
use crate::constraint_help::{
    inset,
    sketch::{Point, Sketch},
};
use eframe::egui::{self, Align2, Color32, Painter, Rect, Sense, Stroke, Ui, vec2};
use egui_pop_core::theme::Tokens;
use std::f32::consts::{FRAC_PI_2, TAU};

pub(super) fn icon(kind: Declaration, painter: &Painter, rect: Rect, ink: Color32) {
    let unit = rect.width().min(rect.height()) / 24.0;
    let center = rect.center();
    let pos = |(x, y)| center + vec2(x, y) * unit;
    let stroke = Stroke::new(1.7 * unit, ink);
    let path = |points: &[Point]| {
        painter.add(egui::Shape::line(
            points.iter().copied().map(pos).collect(),
            stroke,
        ));
    };
    let dot = |point| painter.circle_filled(pos(point), 1.7 * unit, ink);
    match kind {
        Declaration::Point => {
            dot((0.0, 0.0));
        }
        Declaration::Line => {
            let ends = [(-8.0, 6.0), (8.0, -6.0)];
            path(&ends);
            ends.into_iter().for_each(|point| {
                dot(point);
            });
        }
        Declaration::Arc => {
            path(&[
                (-7.0, 7.0),
                (-5.9, 1.6),
                (-2.9, -2.9),
                (1.6, -5.9),
                (7.0, -7.0),
            ]);
            dot((-7.0, 7.0));
            dot((7.0, -7.0));
        }
        Declaration::Circle => {
            painter.circle_stroke(center, 7.4 * unit, stroke);
            dot((0.0, 0.0));
        }
        Declaration::Ellipse => {
            painter.add(egui::epaint::EllipseShape::stroke(
                center,
                vec2(9.0, 5.9) * unit,
                stroke,
            ));
            dot((0.0, 0.0));
        }
        Declaration::Parabola => {
            path(&[
                (6.0, -8.0),
                (-0.5, -5.0),
                (-4.0, -2.0),
                (-4.8, 0.0),
                (-4.0, 2.0),
                (-0.5, 5.0),
                (6.0, 8.0),
            ]);
            dot((0.0, 0.0));
        }
        Declaration::Hyperbola => {
            path(&[(8.5, -8.0), (4.1, -4.0), (2.4, 0.0), (4.1, 4.0), (8.5, 8.0)]);
            dot((-5.0, 0.0));
        }
        Declaration::Spline => {
            let points = [(-8.0, 6.0), (-4.0, -10.0), (3.0, 9.0), (8.0, -6.0)];
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                points.map(pos),
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
            dot(points[0]);
            dot(points[3]);
        }
    }
}

pub(super) fn preview(kind: Declaration, ui: &mut Ui, tokens: &Tokens) {
    inset(tokens).inner_margin(0.0).show(ui, |ui| {
        let (response, painter) =
            ui.allocate_painter(vec2(ui.available_width(), 94.0), Sense::hover());
        let grid = response.rect.shrink(6.0);
        let center = grid.center();
        let spacing = 14.0;
        let columns = (grid.width() / (2.0 * spacing)) as i32;
        let rows = (grid.height() / (2.0 * spacing)) as i32;
        let grid_stroke = Stroke::new(1.0, tokens.border.default.gamma_multiply(0.45));
        for col in -columns..=columns {
            painter.vline(center.x + spacing * col as f32, grid.y_range(), grid_stroke);
        }
        for row in -rows..=rows {
            painter.hline(grid.x_range(), center.y + spacing * row as f32, grid_stroke);
        }

        let scale = (grid.width() / 128.0).clamp(0.01, 1.35);
        let sketch = Sketch::new(
            painter.with_clip_rect(response.rect),
            center,
            scale,
            tokens.accent.default,
            tokens,
        );
        draw(kind, &sketch);
    });
}

fn draw(kind: Declaration, sketch: &Sketch) {
    let above = Align2::CENTER_BOTTOM;
    let below = Align2::CENTER_TOP;
    match kind {
        Declaration::Point => {
            sketch.point((36.0, 32.0), "A", below);
            sketch.point((83.0, 14.0), "B", above);
        }
        Declaration::Line => {
            let (a, b) = ((14.0, 36.0), (107.0, 13.0));
            sketch.line(a, b);
            sketch.point(a, "A", below);
            sketch.point(b, "B", above);
        }
        Declaration::Arc => {
            let (a, b, o) = ((48.0, 6.0), (82.0, 40.0), (48.0, 40.0));
            sketch.guide(o, a);
            sketch.guide(o, b);
            sketch.arc(o, 34.0, FRAC_PI_2, -FRAC_PI_2);
            sketch.point(a, "A", above);
            sketch.point(b, "B", below);
            sketch.point(o, "O", below);
        }
        Declaration::Circle => {
            let center = (43.0, 24.0);
            sketch.circle(center, 22.0);
            sketch.guide(center, (65.0, 24.0));
            sketch.point(center, "H.center", below);
            sketch.label((69.0, 24.0), "H.radius", Align2::LEFT_CENTER);
        }
        Declaration::Ellipse => {
            let (o, a, b) = ((55.0, 26.0), (93.0, 26.0), (55.0, 9.0));
            sketch.outline((0..=36).map(|step| {
                let (sin, cos) = (TAU * step as f32 / 36.0).sin_cos();
                (o.0 + 38.0 * cos, o.1 + 17.0 * sin)
            }));
            sketch.guide(o, a);
            sketch.guide(o, b);
            sketch.point(o, "O", below);
            sketch.point(a, "A", below);
            sketch.point(b, "B", above);
        }
        Declaration::Parabola => {
            let point = |y: f32| (48.0 + (y - 24.0).powi(2) / 24.0, y);
            sketch.outline((0..=16).map(|step| point(6.0 + 36.0 * step as f32 / 16.0)));
            sketch.guide(point(24.0), (86.0, 24.0));
            sketch.point(point(24.0), "V", below);
            sketch.point((54.0, 24.0), "F", above);
            sketch.point(point(6.0), "P", above);
            sketch.point(point(42.0), "Q", below);
        }
        Declaration::Hyperbola => {
            let o = (30.0, 24.0);
            let point = |y: f32| (o.0 + 21.0 * (1.0 + ((y - o.1) / 11.0).powi(2)).sqrt(), y);
            let (a, b) = (point(24.0), (30.0, 13.0));
            sketch.outline((0..=16).map(|step| point(6.0 + 36.0 * step as f32 / 16.0)));
            sketch.guide(o, a);
            sketch.guide(o, b);
            sketch.point(o, "O", below);
            sketch.point(a, "A", below);
            sketch.point(b, "B", above);
            sketch.point(point(6.0), "P", above);
            sketch.point(point(42.0), "Q", below);
        }
        Declaration::Spline => {
            let [a, b, c, d] = [(16.0, 37.0), (38.0, 4.0), (82.0, 44.0), (103.0, 15.0)];
            sketch.guide(a, b);
            sketch.guide(b, c);
            sketch.guide(c, d);
            sketch.spline([a, b, c, d]);
            sketch.point(a, "A", below);
            sketch.point(b, "B", above);
            sketch.point(c, "C", below);
            sketch.point(d, "D", above);
        }
    }
}
