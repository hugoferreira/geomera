use eframe::egui::{self, Align2, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2};
use egui_pop_core::theme::Tokens;
use geomera::{Geometry, LineStyle, Position};

pub(super) struct View {
    zoom: f32,
    pan: Vec2,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

impl View {
    pub(super) fn zoom_percent(&self) -> u32 {
        (self.zoom * 100.0).round() as u32
    }

    pub(super) fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(0.1, 30.0);
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, geometry: Option<&Geometry>) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), egui::Sense::drag());
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        let pointer = response.hover_pos();
        if let Some(point) = pointer {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let previous = self.zoom;
                self.zoom_by((scroll * 0.006).exp());
                self.pan +=
                    (point - response.rect.center() - self.pan) * (1.0 - self.zoom / previous);
            }
        }
        let tokens = Tokens::of(ui.ctx());
        let rect = response.rect;
        let background = tokens.surface.sunken;
        painter.rect_filled(rect, 8.0, background);
        let drawing = painter.with_clip_rect(rect.shrink(1.0));
        if let Some(geometry) = geometry {
            let transform = Transform::fit(rect, geometry, self.zoom, self.pan);
            let spacing = draw_grid(&drawing, rect, &transform, &tokens);
            draw_geometry(&drawing, geometry, &transform, &tokens);
            let legend = format!("Grid {} {}", readable_number(spacing), geometry.units);
            draw_label(
                &drawing,
                rect.left_bottom() + Vec2::new(12.0, -12.0),
                Align2::LEFT_BOTTOM,
                &legend,
                tokens.text.muted,
                background,
            );
            if let Some(pointer) = pointer {
                let world = transform.to_world(pointer);
                let coordinates = format!(
                    "X  {}    Y  {}  {}",
                    readable_number(world.x),
                    readable_number(world.y),
                    geometry.units,
                );
                draw_label(
                    &drawing,
                    rect.right_bottom() + Vec2::new(-12.0, -12.0),
                    Align2::RIGHT_BOTTOM,
                    &coordinates,
                    tokens.text.muted,
                    background,
                );
            }
        } else {
            drawing.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "No solved geometry",
                FontId::proportional(16.0),
                tokens.text.muted,
            );
        }
        painter.rect_stroke(
            rect,
            8.0,
            Stroke::new(1.0, tokens.border.default),
            StrokeKind::Inside,
        );
    }
}

struct Transform {
    screen_center: Pos2,
    world_center: Position,
    scale: f64,
}

impl Transform {
    fn fit(rect: Rect, geometry: &Geometry, zoom: f32, pan: Vec2) -> Self {
        let bounds = geomera::view_bounds(geometry);
        let width = (bounds.max.x - bounds.min.x).max(1e-6);
        let height = (bounds.max.y - bounds.min.y).max(1e-6);
        let scale = (f64::from(rect.width()) * 0.69 / width)
            .min(f64::from(rect.height()) * 0.65 / height)
            .max(f64::MIN_POSITIVE)
            * f64::from(zoom);
        Self {
            screen_center: rect.center() + pan,
            world_center: Position {
                x: (bounds.min.x + bounds.max.x) / 2.0,
                y: (bounds.min.y + bounds.max.y) / 2.0,
            },
            scale,
        }
    }

    fn to_screen(&self, point: Position) -> Pos2 {
        Pos2::new(
            self.screen_center.x + ((point.x - self.world_center.x) * self.scale) as f32,
            self.screen_center.y - ((point.y - self.world_center.y) * self.scale) as f32,
        )
    }

    fn to_world(&self, point: Pos2) -> Position {
        Position {
            x: self.world_center.x + f64::from(point.x - self.screen_center.x) / self.scale,
            y: self.world_center.y - f64::from(point.y - self.screen_center.y) / self.scale,
        }
    }
}

fn draw_grid(painter: &Painter, rect: Rect, transform: &Transform, tokens: &Tokens) -> f64 {
    let target = 22.0 / transform.scale;
    let decade = 10_f64.powf(target.log10().floor());
    let spacing = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|step| step * decade)
        .find(|&step| step >= target)
        .unwrap_or(10.0 * decade);
    let step_px = (spacing * transform.scale) as f32;
    let origin = transform.to_screen(Position { x: 0.0, y: 0.0 });
    let background = tokens.surface.sunken;
    let grid = background.lerp_to_gamma(tokens.border.strong, 0.36);
    let major = background.lerp_to_gamma(tokens.border.strong, 0.72);
    if step_px.is_finite() && step_px > 0.0 && origin.is_finite() {
        for (step, color) in [(step_px, grid), (step_px * 5.0, major)] {
            let mut x = rect.left() + (origin.x - rect.left()).rem_euclid(step);
            while x < rect.right() {
                painter.vline(x, rect.y_range(), Stroke::new(1.0, color));
                x += step;
            }
            let mut y = rect.top() + (origin.y - rect.top()).rem_euclid(step);
            while y < rect.bottom() {
                painter.hline(rect.x_range(), y, Stroke::new(1.0, color));
                y += step;
            }
        }
    }
    let x_axis = background.lerp_to_gamma(tokens.status.danger, 0.55);
    let y_axis = background.lerp_to_gamma(tokens.status.success, 0.55);
    if rect.y_range().contains(origin.y) {
        painter.hline(rect.x_range(), origin.y, Stroke::new(1.0, x_axis));
        draw_label(
            painter,
            Pos2::new(rect.right() - 12.0, origin.y - 8.0),
            Align2::RIGHT_BOTTOM,
            "X",
            tokens.status.danger,
            background,
        );
    }
    if rect.x_range().contains(origin.x) {
        painter.vline(origin.x, rect.y_range(), Stroke::new(1.0, y_axis));
        draw_label(
            painter,
            Pos2::new(origin.x + 8.0, rect.top() + 12.0),
            Align2::LEFT_TOP,
            "Y",
            tokens.status.success,
            background,
        );
    }
    spacing
}

fn draw_geometry(painter: &Painter, geometry: &Geometry, transform: &Transform, tokens: &Tokens) {
    let outline = Stroke::new(2.0, tokens.accent.default);
    let guide = Stroke::new(1.25, tokens.text.muted);
    let stroke = |construction| if construction { guide } else { outline };
    for line in geometry
        .lines
        .iter()
        .filter(|line| geometry.render.construction || !line.construction)
    {
        let endpoints = [line.start, line.end]
            .map(|index| transform.to_screen(geometry.points[index].position));
        if line.construction || line.style == LineStyle::Dashed {
            painter.extend(egui::Shape::dashed_line(
                &endpoints,
                stroke(line.construction),
                5.0,
                4.0,
            ));
        } else {
            painter.line_segment(endpoints, outline);
        }
        if !line.construction {
            for endpoint in endpoints {
                painter.circle_filled(endpoint, 2.75, outline.color);
            }
        }
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        let center = transform.to_screen(circle.center);
        painter.circle_stroke(
            center,
            (circle.radius * transform.scale) as f32,
            stroke(circle.construction),
        );
        if geometry.render.dimensions && !circle.construction {
            painter.line_segment([center - Vec2::X * 4.0, center + Vec2::X * 4.0], guide);
            painter.line_segment([center - Vec2::Y * 4.0, center + Vec2::Y * 4.0], guide);
        }
    }
    for arc in geometry
        .arcs
        .iter()
        .filter(|arc| geometry.render.construction || !arc.construction)
    {
        // Keep the curve smooth on high-density displays at the current zoom.
        let screen_radius = arc.radius * transform.scale;
        let step = (1.0 - 0.15 / screen_radius).clamp(0.0, 1.0).acos() * 2.0;
        let count = (arc.sweep.abs() / step).ceil().clamp(2.0, 4096.0) as u32;
        let points: Vec<_> = (0..=count)
            .map(|i| transform.to_screen(arc.point_at(geometry, f64::from(i) / f64::from(count))))
            .collect();
        if arc.construction || arc.style == LineStyle::Dashed {
            painter.extend(egui::Shape::dashed_line(
                &points,
                stroke(arc.construction),
                5.0,
                4.0,
            ));
        } else {
            painter.add(egui::Shape::line(points, outline));
        }
        if !arc.construction {
            for endpoint in [arc.start, arc.end] {
                painter.circle_filled(
                    transform.to_screen(geometry.points[endpoint].position),
                    2.75,
                    outline.color,
                );
            }
        }
    }
    for (index, point) in geometry.points.iter().enumerate() {
        if geomera::visible_isolated_point(geometry, index) {
            painter.circle_filled(
                transform.to_screen(point.position),
                3.0,
                stroke(point.construction).color,
            );
        }
    }
    let dimension = tokens.color("gold.9").unwrap_or(tokens.text.strong);
    for (anchor, label) in geomera::dimensions(geometry, 12.0 / transform.scale) {
        draw_label(
            painter,
            transform.to_screen(anchor),
            Align2::CENTER_CENTER,
            &label,
            dimension,
            tokens.surface.sunken,
        );
    }
}

fn draw_label(
    painter: &Painter,
    position: Pos2,
    align: Align2,
    text: &str,
    color: egui::Color32,
    background: egui::Color32,
) {
    let label = painter.layout_no_wrap(text.into(), FontId::monospace(12.0), color);
    let text_rect = align.anchor_size(position, label.size());
    painter.rect_filled(text_rect.expand2(Vec2::new(4.0, 2.0)), 3.0, background);
    painter.galley(text_rect.min, label, color);
}

fn readable_number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude != 0.0 && !(0.001..1e5).contains(&magnitude) {
        return format!("{value:.2e}");
    }
    format!("{value:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}
