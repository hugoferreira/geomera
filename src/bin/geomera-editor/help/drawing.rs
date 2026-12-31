use super::inset;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, vec2};
use egui_pop_core::theme::Tokens;

pub(super) type Point = (f32, f32);

pub(super) fn preview(ui: &mut Ui, tokens: &Tokens, draw: impl FnOnce(&Painter, Rect)) {
    inset(tokens).inner_margin(0.0).show(ui, |ui| {
        let (response, painter) =
            ui.allocate_painter(vec2(ui.available_width(), 92.0), Sense::hover());
        draw(&painter.with_clip_rect(response.rect), response.rect);
    });
}

pub(super) fn grid(
    painter: &Painter,
    rect: Rect,
    columns: impl IntoIterator<Item = f32>,
    rows: impl IntoIterator<Item = f32>,
    tokens: &Tokens,
) {
    let stroke = Stroke::new(1.0, tokens.border.default.gamma_multiply(0.45));
    for x in columns {
        painter.vline(x, rect.y_range(), stroke);
    }
    for y in rows {
        painter.hline(rect.x_range(), y, stroke);
    }
}

pub(super) fn gridded_sketch(painter: &Painter, rect: Rect, tokens: &Tokens) -> Sketch {
    let rect = rect.shrink(6.0);
    let center = rect.center();
    let spacing = 14.0;
    let columns = (rect.width() / (2.0 * spacing)) as i32;
    let rows = (rect.height() / (2.0 * spacing)) as i32;
    grid(
        painter,
        rect,
        (-columns..=columns).map(|col| center.x + spacing * col as f32),
        (-rows..=rows).map(|row| center.y + spacing * row as f32),
        tokens,
    );
    let scale = (rect.width() / 128.0).clamp(0.01, 1.35);
    Sketch::new(
        painter.clone(),
        center,
        scale,
        tokens.accent.default,
        tokens,
    )
}

#[derive(Clone, Copy)]
pub(super) enum LabelPosition {
    Above,
    Below,
}

pub(super) struct Sketch {
    painter: Painter,
    origin: Pos2,
    scale: f32,
    ink: Color32,
    guide: Color32,
    text: Color32,
}

impl Sketch {
    pub(super) fn new(
        painter: Painter,
        center: Pos2,
        scale: f32,
        ink: Color32,
        tokens: &Tokens,
    ) -> Self {
        Self {
            painter,
            origin: center - vec2(60.0, 24.0) * scale,
            scale,
            ink,
            guide: tokens.text.muted.gamma_multiply(0.68),
            text: tokens.text.strong,
        }
    }

    pub(super) fn outline(&self, points: impl IntoIterator<Item = Point>) {
        self.painter.add(egui::Shape::line(
            points.into_iter().map(|point| self.pos(point)).collect(),
            Stroke::new(1.8, self.ink),
        ));
    }

    fn pos(&self, (x, y): Point) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    pub(super) fn line(&self, a: Point, b: Point) {
        self.painter
            .line_segment([self.pos(a), self.pos(b)], Stroke::new(1.8, self.ink));
    }

    pub(super) fn guide(&self, a: Point, b: Point) {
        let [a, b] = [self.pos(a), self.pos(b)];
        self.painter.extend(egui::Shape::dashed_line(
            &[a, b],
            Stroke::new(1.0, self.guide),
            3.0,
            3.0,
        ));
    }

    pub(super) fn dot(&self, point: Point) {
        self.painter.circle_filled(self.pos(point), 2.8, self.ink);
    }

    pub(super) fn point(&self, point: Point, name: &str, position: LabelPosition) {
        self.dot(point);
        let (offset, anchor) = match position {
            LabelPosition::Above => (-4.0, Align2::CENTER_BOTTOM),
            LabelPosition::Below => (4.0, Align2::CENTER_TOP),
        };
        self.label((point.0, point.1 + offset), name, anchor);
    }

    pub(super) fn label(&self, position: Point, text: &str, align: Align2) {
        self.painter.text(
            self.pos(position),
            align,
            text,
            FontId::monospace(10.0),
            self.text,
        );
    }

    pub(super) fn circle(&self, center: Point, radius: f32) {
        self.painter.circle_stroke(
            self.pos(center),
            radius * self.scale,
            Stroke::new(1.8, self.ink),
        );
    }

    pub(super) fn arc(&self, center: Point, radius: f32, start: f32, sweep: f32) {
        self.outline(
            (0..=20).map(|step| arc_point(center, radius, start + sweep * step as f32 / 20.0)),
        );
    }

    pub(super) fn spline(&self, points: [Point; 4]) {
        self.painter
            .add(egui::epaint::CubicBezierShape::from_points_stroke(
                points.map(|point| self.pos(point)),
                false,
                Color32::TRANSPARENT,
                Stroke::new(1.8, self.ink),
            ));
    }
}
pub(super) fn arc_point((x, y): Point, radius: f32, angle: f32) -> Point {
    (x + radius * angle.cos(), y - radius * angle.sin())
}
