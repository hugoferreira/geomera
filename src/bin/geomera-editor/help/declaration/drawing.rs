use super::Declaration;
use crate::help::drawing::{self, LabelPosition, Sketch};
use eframe::egui::{Align2, Painter, Rect};
use egui_pop_core::theme::Tokens;
use std::f32::consts::{FRAC_PI_2, TAU};

pub(in crate::help) fn preview(kind: Declaration, painter: &Painter, rect: Rect, tokens: &Tokens) {
    let grid = rect.shrink(6.0);
    let center = grid.center();
    let spacing = 14.0;
    let columns = (grid.width() / (2.0 * spacing)) as i32;
    let rows = (grid.height() / (2.0 * spacing)) as i32;
    drawing::grid(
        painter,
        grid,
        (-columns..=columns).map(|col| center.x + spacing * col as f32),
        (-rows..=rows).map(|row| center.y + spacing * row as f32),
        tokens,
    );
    let scale = (grid.width() / 128.0).clamp(0.01, 1.35);
    let sketch = Sketch::new(
        painter.clone(),
        center,
        scale,
        tokens.accent.default,
        tokens,
    );
    draw(kind, &sketch);
}

fn draw(kind: Declaration, sketch: &Sketch) {
    use LabelPosition::{Above, Below};
    match kind {
        Declaration::Point => {
            sketch.point((36.0, 32.0), "A", Below);
            sketch.point((83.0, 14.0), "B", Above);
        }
        Declaration::Line => {
            let (a, b) = ((14.0, 36.0), (107.0, 13.0));
            sketch.line(a, b);
            sketch.point(a, "A", Below);
            sketch.point(b, "B", Above);
        }
        Declaration::Arc => {
            let (a, b, o) = ((48.0, 6.0), (82.0, 40.0), (48.0, 40.0));
            sketch.guide(o, a);
            sketch.guide(o, b);
            sketch.arc(o, 34.0, FRAC_PI_2, -FRAC_PI_2);
            sketch.point(a, "A", Above);
            sketch.point(b, "B", Below);
            sketch.point(o, "O", Below);
        }
        Declaration::Circle => {
            let center = (43.0, 24.0);
            sketch.circle(center, 22.0);
            sketch.guide(center, (65.0, 24.0));
            sketch.point(center, "H.center", Below);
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
            sketch.point(o, "O", Below);
            sketch.point(a, "A", Below);
            sketch.point(b, "B", Above);
        }
        Declaration::Parabola => {
            let point = |y: f32| (48.0 + (y - 24.0).powi(2) / 24.0, y);
            sketch.outline((0..=16).map(|step| point(6.0 + 36.0 * step as f32 / 16.0)));
            sketch.guide(point(24.0), (86.0, 24.0));
            sketch.point(point(24.0), "V", Below);
            sketch.point((54.0, 24.0), "F", Above);
            sketch.point(point(6.0), "P", Above);
            sketch.point(point(42.0), "Q", Below);
        }
        Declaration::Hyperbola => {
            let o = (30.0, 24.0);
            let point = |y: f32| (o.0 + 21.0 * (1.0 + ((y - o.1) / 11.0).powi(2)).sqrt(), y);
            let (a, b) = (point(24.0), (30.0, 13.0));
            sketch.outline((0..=16).map(|step| point(6.0 + 36.0 * step as f32 / 16.0)));
            sketch.guide(o, a);
            sketch.guide(o, b);
            sketch.point(o, "O", Below);
            sketch.point(a, "A", Below);
            sketch.point(b, "B", Above);
            sketch.point(point(6.0), "P", Above);
            sketch.point(point(42.0), "Q", Below);
        }
        Declaration::Spline => {
            let [a, b, c, d] = [(16.0, 37.0), (38.0, 4.0), (82.0, 44.0), (103.0, 15.0)];
            sketch.guide(a, b);
            sketch.guide(b, c);
            sketch.guide(c, d);
            sketch.spline([a, b, c, d]);
            sketch.point(a, "A", Below);
            sketch.point(b, "B", Above);
            sketch.point(c, "C", Below);
            sketch.point(d, "D", Above);
        }
    }
}
