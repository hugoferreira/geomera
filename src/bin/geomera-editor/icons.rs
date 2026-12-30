use eframe::egui::{Color32, Painter, Rect, Stroke, pos2};
use geomera::ConstraintKind as Kind;

/// Semantic glyphs drawn in a 24-unit square.
#[derive(Clone, Copy)]
pub(super) enum Icon {
    Constraints,
    Constraint(Kind),
}

impl Icon {
    pub fn paint(self, painter: &Painter, rect: Rect, ink: Color32) {
        let unit = rect.width().min(rect.height()) / 24.0;
        let point = |(x, y)| rect.center() + (pos2(x, y) - pos2(12.0, 12.0)) * unit;
        let stroke = Stroke::new((1.7 * unit).max(1.0), ink);
        let path = |points: &[(f32, f32)]| {
            painter.add(eframe::egui::Shape::line(
                points.iter().copied().map(point).collect(),
                stroke,
            ));
        };
        let circle = |x, y, radius| {
            painter.circle_stroke(point((x, y)), radius * unit, stroke);
        };
        let dot = |x, y| {
            painter.circle_filled(point((x, y)), 1.8 * unit, ink);
        };
        match self {
            Self::Constraints => {
                path(&[(5.0, 7.0), (19.0, 7.0)]);
                path(&[(5.0, 17.0), (19.0, 17.0)]);
                dot(9.0, 7.0);
                dot(15.0, 17.0);
            }
            Self::Constraint(kind) => match kind {
                Kind::Fixed | Kind::Rigid => {
                    path(&[
                        (7.0, 10.0),
                        (7.0, 7.0),
                        (9.0, 5.0),
                        (15.0, 5.0),
                        (17.0, 7.0),
                        (17.0, 10.0),
                    ]);
                    path(&[
                        (5.0, 10.0),
                        (19.0, 10.0),
                        (19.0, 19.0),
                        (5.0, 19.0),
                        (5.0, 10.0),
                    ]);
                    if kind == Kind::Fixed {
                        dot(12.0, 14.5);
                    }
                }
                Kind::Coincident => {
                    circle(12.0, 12.0, 6.0);
                    dot(12.0, 12.0);
                }
                Kind::Midpoint | Kind::Incidence | Kind::Coordinate => {
                    path(&[(4.0, 16.0), (20.0, 16.0)]);
                    dot(
                        if kind == Kind::Midpoint { 12.0 } else { 8.0 },
                        if kind == Kind::Coordinate { 8.0 } else { 16.0 },
                    );
                }
                Kind::Horizontal | Kind::Vertical => {
                    let ends = if kind == Kind::Horizontal {
                        [(5.0, 12.0), (19.0, 12.0)]
                    } else {
                        [(12.0, 5.0), (12.0, 19.0)]
                    };
                    path(&ends);
                    for (x, y) in ends {
                        dot(x, y);
                    }
                }
                Kind::Parallel => {
                    path(&[(5.0, 16.0), (15.0, 6.0)]);
                    path(&[(9.0, 20.0), (19.0, 10.0)]);
                }
                Kind::Perpendicular => {
                    path(&[(5.0, 19.0), (19.0, 19.0)]);
                    path(&[(12.0, 5.0), (12.0, 19.0)]);
                }
                Kind::Collinear => {
                    path(&[(4.0, 19.0), (20.0, 5.0)]);
                    dot(12.0, 12.0);
                }
                Kind::Symmetric => {
                    path(&[(12.0, 4.0), (12.0, 20.0)]);
                    path(&[(8.0, 7.0), (4.0, 12.0), (8.0, 17.0)]);
                    path(&[(16.0, 7.0), (20.0, 12.0), (16.0, 17.0)]);
                }
                Kind::Length | Kind::Distance | Kind::Gap => {
                    path(&[(5.0, 12.0), (19.0, 12.0)]);
                    path(&[(9.0, 8.0), (5.0, 12.0), (9.0, 16.0)]);
                    path(&[(15.0, 8.0), (19.0, 12.0), (15.0, 16.0)]);
                }
                Kind::Radius | Kind::Diameter => {
                    circle(12.0, 12.0, 7.0);
                    let inner = if kind == Kind::Radius {
                        (12.0, 12.0)
                    } else {
                        (7.0, 17.0)
                    };
                    path(&[inner, (17.0, 7.0)]);
                }
                Kind::Angle | Kind::Sweep => {
                    path(&[(19.0, 18.0), (5.0, 18.0), (15.0, 5.0)]);
                    path(&[(10.0, 12.0), (12.5, 14.0), (13.5, 18.0)]);
                }
                Kind::Tangent => {
                    circle(12.0, 11.0, 6.0);
                    path(&[(4.0, 17.0), (20.0, 17.0)]);
                }
            },
        }
    }
}
