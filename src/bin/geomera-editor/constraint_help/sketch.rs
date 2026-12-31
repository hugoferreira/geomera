use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use egui_pop_core::theme::Tokens;
use geomera::ConstraintKind as Kind;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub(crate) type Point = (f32, f32);

pub(super) fn show(ui: &mut Ui, tokens: &Tokens, kind: Kind) {
    super::inset(tokens).inner_margin(0.0).show(ui, |ui| {
        let (response, painter) =
            ui.allocate_painter(vec2(ui.available_width(), 92.0), Sense::hover());
        let rect = response.rect;
        let split = rect.center().x;
        painter.vline(
            split,
            rect.y_range(),
            Stroke::new(1.0, tokens.border.default),
        );
        for (after, panel, title) in [
            (
                false,
                Rect::from_min_max(rect.min, pos2(split, rect.max.y)),
                "Before",
            ),
            (
                true,
                Rect::from_min_max(pos2(split, rect.min.y), rect.max),
                "After",
            ),
        ] {
            let grid = panel.shrink2(vec2(6.0, 5.0));
            let grid_stroke = Stroke::new(1.0, tokens.border.default.gamma_multiply(0.45));
            // Use the same origin and scale in both panels so changes in size and position read clearly.
            let scale = ((grid.width() - 6.0) / 120.0).clamp(0.01, 1.0);
            let center = panel.center() + vec2(0.0, 8.0);
            for column in -5..=5 {
                let x = center.x + column as f32 * 12.0 * scale;
                painter.vline(x, (grid.top() + 16.0)..=grid.bottom(), grid_stroke);
            }
            for row in -2..=2 {
                let y = center.y + row as f32 * 12.0 * scale;
                painter.hline(grid.x_range(), y, grid_stroke);
            }
            painter.text(
                panel.left_top() + vec2(8.0, 5.0),
                Align2::LEFT_TOP,
                title,
                FontId::proportional(11.0),
                tokens.text.muted,
            );
            let ink = if after {
                tokens.accent.default
            } else {
                tokens.text.default
            };
            let sketch = Sketch::new(painter.with_clip_rect(panel), center, scale, ink, tokens);
            sketch.example(kind, after);
        }
    });
}

pub(crate) struct Sketch {
    painter: Painter,
    origin: Pos2,
    scale: f32,
    ink: Color32,
    guide: Color32,
    text: Color32,
}

impl Sketch {
    pub(crate) fn new(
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

    pub(crate) fn outline(&self, points: impl IntoIterator<Item = Point>) {
        self.painter.add(egui::Shape::line(
            points.into_iter().map(|point| self.pos(point)).collect(),
            Stroke::new(1.8, self.ink),
        ));
    }

    fn pos(&self, (x, y): Point) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    pub(crate) fn line(&self, a: Point, b: Point) {
        self.painter
            .line_segment([self.pos(a), self.pos(b)], Stroke::new(1.8, self.ink));
    }

    pub(crate) fn guide(&self, a: Point, b: Point) {
        let [a, b] = [self.pos(a), self.pos(b)];
        self.painter.extend(egui::Shape::dashed_line(
            &[a, b],
            Stroke::new(1.0, self.guide),
            3.0,
            3.0,
        ));
    }

    pub(crate) fn dot(&self, point: Point) {
        self.painter.circle_filled(self.pos(point), 2.8, self.ink);
    }

    pub(crate) fn point(&self, point: Point, name: &str, align: Align2) {
        self.dot(point);
        self.label(
            (
                point.0,
                point.1
                    + if align == Align2::CENTER_TOP {
                        4.0
                    } else {
                        -4.0
                    },
            ),
            name,
            align,
        );
    }

    pub(crate) fn label(&self, position: Point, text: &str, align: Align2) {
        self.painter.text(
            self.pos(position),
            align,
            text,
            FontId::monospace(10.0),
            self.text,
        );
    }

    pub(crate) fn circle(&self, center: Point, radius: f32) {
        self.painter.circle_stroke(
            self.pos(center),
            radius * self.scale,
            Stroke::new(1.8, self.ink),
        );
    }

    pub(crate) fn arc(&self, center: Point, radius: f32, start: f32, sweep: f32) {
        self.outline(
            (0..=20).map(|step| arc_point(center, radius, start + sweep * step as f32 / 20.0)),
        );
    }

    pub(crate) fn spline(&self, points: [Point; 4]) {
        self.painter
            .add(egui::epaint::CubicBezierShape::from_points_stroke(
                points.map(|point| self.pos(point)),
                false,
                Color32::TRANSPARENT,
                Stroke::new(1.8, self.ink),
            ));
    }

    fn example(&self, kind: Kind, after: bool) {
        let choose = |before, result| if after { result } else { before };
        let top = Align2::CENTER_TOP;
        let bottom = Align2::CENTER_BOTTOM;
        let a = (24.0, 34.0);
        let ab = |b| {
            self.line(a, b);
            self.point(a, "A", top);
            self.point(b, "B", bottom);
        };
        match kind {
            Kind::Horizontal => {
                if after {
                    self.guide((11.0, 34.0), (109.0, 34.0));
                }
                ab(choose((96.0, 13.0), (96.0, 34.0)));
            }
            Kind::Vertical => ab(choose((75.0, 8.0), (24.0, 8.0))),
            Kind::Fixed => {
                self.guide((14.0, 34.0), (107.0, 34.0));
                self.guide((56.0, 1.0), (56.0, 50.0));
                self.point(choose((83.0, 13.0), (56.0, 34.0)), "A", bottom);
                self.label((59.0, 38.0), "(0, 0)", Align2::LEFT_TOP);
            }
            Kind::Rigid => {
                let (a, b) = if after {
                    ((36.0, 41.0), (84.0, 21.0))
                } else {
                    ((24.0, 29.0), (89.0, 29.0))
                };
                self.line(a, b);
                self.point(a, "A", top);
                self.point(b, "B", bottom);
                self.label((57.0, 24.0), if after { "4" } else { "5" }, bottom);
            }
            Kind::Coincident => {
                if after {
                    self.point((60.0, 27.0), "A, B", top);
                } else {
                    self.point((34.0, 30.0), "A", top);
                    self.point((81.0, 17.0), "B", bottom);
                }
            }
            Kind::Midpoint | Kind::Incidence => {
                self.line(a, (96.0, 34.0));
                self.point(a, "A", top);
                self.point((96.0, 34.0), "B", top);
                if kind == Kind::Midpoint {
                    self.point(if after { (60.0, 34.0) } else { (76.0, 14.0) }, "M", bottom);
                } else {
                    self.point(if after { (72.0, 34.0) } else { (72.0, 14.0) }, "P", bottom);
                }
            }
            Kind::Along
            | Kind::Continue
            | Kind::Collinear
            | Kind::Parallel
            | Kind::Perpendicular => {
                let (guide_a, guide_b, c, d) = match kind {
                    Kind::Along => ((16.0, 36.0), (104.0, 36.0), (40.0, 36.0), (81.0, 36.0)),
                    Kind::Continue => ((16.0, 36.0), (52.0, 36.0), (52.0, 36.0), (103.0, 36.0)),
                    Kind::Collinear => ((16.0, 36.0), (47.0, 36.0), (65.0, 36.0), (103.0, 36.0)),
                    Kind::Parallel => ((16.0, 36.0), (92.0, 36.0), (40.0, 14.0), (103.0, 14.0)),
                    Kind::Perpendicular => ((16.0, 36.0), (103.0, 36.0), (68.0, 36.0), (68.0, 3.0)),
                    _ => unreachable!(),
                };
                let (c, d) = if after {
                    (c, d)
                } else {
                    ((55.0, 9.0), (100.0, 24.0))
                };
                self.guide(guide_a, guide_b);
                self.line(c, d);
                self.label((23.0, 42.0), "AB", top);
                self.label((d.0 + 5.0, d.1 + 3.0), "CD", Align2::LEFT_TOP);
            }
            Kind::ArcOrder => {
                let center = (60.0, 40.0);
                self.arc(center, 35.0, PI, -PI);
                let angles = if after { [2.4, 0.64] } else { [0.64, 2.4] };
                for (angle, name) in angles.into_iter().zip(["P", "Q"]) {
                    self.point(arc_point(center, 35.0, angle), name, bottom);
                }
                self.label((60.0, 37.0), "Cap →", top);
            }
            Kind::Extended => {
                self.line((12.0, 36.0), (51.0, 36.0));
                self.line((86.0, 8.0), (86.0, 48.0));
                self.label((29.0, 40.0), "AB", top);
                self.label((92.0, 11.0), "CD", Align2::LEFT_TOP);
                if after {
                    self.guide((51.0, 36.0), (86.0, 36.0));
                    self.point((86.0, 36.0), "Hit", bottom);
                }
            }
            Kind::Coordinate => {
                self.guide((24.0, 1.0), (24.0, 49.0));
                self.guide((24.0, 40.0), (108.0, 40.0));
                let x = choose((48.0, 20.0), (84.0, 20.0));
                self.guide(x, (x.0, 40.0));
                self.point(x, "P", bottom);
                self.label((x.0, 41.0), if after { "x = 5" } else { "x = 2" }, top);
            }
            Kind::Symmetric => {
                self.guide((60.0, 1.0), (60.0, 50.0));
                self.point((29.0, 30.0), "A", top);
                self.point(choose((98.0, 13.0), (91.0, 30.0)), "B", top);
                self.label((66.0, 7.0), "Y", Align2::LEFT_TOP);
            }
            Kind::Length | Kind::Distance => {
                let b = choose((69.0, 34.0), (96.0, 34.0));
                if kind == Kind::Length {
                    self.line(a, b);
                } else {
                    self.guide(a, b);
                }
                self.point(a, "A", top);
                self.point(b, "B", top);
                self.label(
                    ((a.0 + b.0) / 2.0, 27.0),
                    if after { "8" } else { "5" },
                    bottom,
                );
            }
            Kind::Radius | Kind::Diameter => {
                let center = (60.0, 26.0);
                let r = if after { 20.0 } else { 10.0 };
                self.circle(center, r);
                let (start, value) = if kind == Kind::Radius {
                    (center, if after { "2" } else { "1" })
                } else {
                    ((60.0 - r, 26.0), if after { "4" } else { "2" })
                };
                self.guide(start, (60.0 + r, 26.0));
                self.label((60.0 + r + 8.0, 26.0), value, Align2::LEFT_CENTER);
                self.label((20.0, 26.0), "H", Align2::LEFT_CENTER);
            }
            Kind::Angle => {
                let a = (24.0, 14.0);
                let angle = if after { -TAU / 12.0 } else { -TAU / 36.0 };
                let b = arc_point(a, 63.0, angle);
                self.guide(a, (106.0, 14.0));
                self.line(a, b);
                self.point(a, "A", top);
                self.point(b, "B", top);
                self.arc(a, 35.0, 0.0, angle);
                self.label((68.0, 11.0), if after { "30°" } else { "10°" }, bottom);
            }
            Kind::Sweep => {
                let center = (56.0, 43.0);
                let r = 36.0;
                let sweep = if after { FRAC_PI_2 } else { PI / 4.0 };
                self.guide(center, arc_point(center, r, 0.0));
                self.guide(center, arc_point(center, r, sweep));
                self.arc(center, r, 0.0, sweep);
                self.label((57.0, 46.0), if after { "−90°" } else { "−45°" }, top);
            }
            Kind::Snap => {
                // The mini canvas grid crosses at multiples of 12 from its center.
                self.point(choose((68.0, 19.0), (72.0, 24.0)), "P", bottom);
            }
            Kind::Gap | Kind::Tangent => {
                let y = if !after {
                    14.0
                } else if kind == Kind::Gap {
                    24.0
                } else {
                    31.0
                };
                self.line((15.0, 44.0), (111.0, 44.0));
                self.circle((66.0, y), 13.0);
                self.label((25.0, 47.0), "AB", top);
                self.label((85.0, y), "H", Align2::LEFT_CENTER);
                if y < 31.0 {
                    self.guide((66.0, y + 13.0), (66.0, 44.0));
                    if kind == Kind::Gap {
                        self.label((70.0, 46.0), if after { "1" } else { "2.4" }, top);
                    }
                } else {
                    self.dot((66.0, 44.0));
                }
            }
            Kind::Continuity => {
                self.spline([(11.0, 41.0), (31.0, 8.0), (44.0, 12.0), (59.0, 24.0)]);
                let next = if after {
                    [(59.0, 24.0), (74.0, 36.0), (94.0, 42.0), (110.0, 18.0)]
                } else {
                    [(59.0, 24.0), (75.0, 9.0), (96.0, 7.0), (110.0, 18.0)]
                };
                self.spline(next);
                self.dot((59.0, 24.0));
                self.label((29.0, 28.0), "First", top);
                self.label((93.0, 40.0), "Next", top);
            }
            Kind::Refraction => {
                let hit = (60.0, 24.0);
                self.guide((12.0, 24.0), (108.0, 24.0));
                self.guide((60.0, 0.0), (60.0, 51.0));
                self.line((30.0, 5.0), hit);
                self.line(hit, choose((90.0, 43.0), (70.25, 46.0)));
                self.point(hit, "B", Align2::CENTER_BOTTOM);
            }
        }
    }
}

fn arc_point((x, y): Point, radius: f32, angle: f32) -> Point {
    (x + radius * angle.cos(), y - radius * angle.sin())
}
