use crate::help::Declaration;
use eframe::egui::{self, Color32, Painter, Rect, Response, Stroke, Ui, Vec2, pos2};
use egui_pop_core::theme::Tokens;
use geomera::ConstraintKind as Kind;

/// Semantic glyphs drawn in a 24-unit square.
#[derive(Clone, Copy)]
pub(super) enum Icon {
    Brand,
    Copy,
    Save,
    ZoomIn,
    ZoomOut,
    Fit,
    GridLines,
    GridPoints,
    GridOff,
    Constraints,
    Point,
    PointProperty,
    Origin,
    Constraint(Kind),
    Declaration(Declaration),
}

impl Icon {
    pub const TOOL_SIZE: f32 = 18.0;
    pub const TARGET: Vec2 = Vec2::new(28.0, 26.0);

    pub fn button(
        self,
        ui: &mut Ui,
        tokens: &Tokens,
        label: &str,
        enabled: bool,
        selected: bool,
    ) -> Response {
        let response = ui.add_enabled(
            enabled,
            egui::Button::new("")
                .min_size(Self::TARGET)
                .selected(selected)
                .frame_when_inactive(false),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, label)
        });
        let ink = if !enabled {
            tokens.text.muted.gamma_multiply(0.55)
        } else if selected {
            tokens.accent.default
        } else {
            tokens.text.strong
        };
        self.paint(
            ui.painter(),
            Rect::from_center_size(response.rect.center(), Vec2::splat(Self::TOOL_SIZE)),
            ink,
        );
        response.on_hover_text(label).on_disabled_hover_text(label)
    }

    pub fn menu<R>(
        self,
        ui: &mut Ui,
        tokens: &Tokens,
        label: &str,
        selected: bool,
        contents: impl FnOnce(&mut Ui) -> R,
    ) -> Option<R> {
        let response = self.button(ui, tokens, label, true, selected);
        egui::Popup::menu(&response)
            .show(contents)
            .map(|response| response.inner)
    }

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
            Self::Brand => {
                path(&[
                    (12.0, 2.5),
                    (21.0, 7.5),
                    (21.0, 16.5),
                    (12.0, 21.5),
                    (3.0, 16.5),
                    (3.0, 7.5),
                    (12.0, 2.5),
                ]);
                path(&[(3.0, 16.5), (21.0, 7.5)]);
                dot(12.0, 12.0);
            }
            Self::Copy => {
                path(&[
                    (9.0, 5.0),
                    (19.0, 5.0),
                    (19.0, 17.0),
                    (9.0, 17.0),
                    (9.0, 5.0),
                ]);
                path(&[(5.0, 9.0), (5.0, 21.0), (15.0, 21.0)]);
            }
            Self::Save => {
                path(&[
                    (4.0, 4.0),
                    (16.0, 4.0),
                    (20.0, 8.0),
                    (20.0, 20.0),
                    (4.0, 20.0),
                    (4.0, 4.0),
                ]);
                path(&[(8.0, 4.0), (8.0, 10.0), (15.0, 10.0), (15.0, 4.0)]);
                path(&[(8.0, 20.0), (8.0, 14.0), (16.0, 14.0), (16.0, 20.0)]);
            }
            Self::ZoomIn | Self::ZoomOut => {
                circle(10.5, 10.5, 6.0);
                path(&[(15.0, 15.0), (20.0, 20.0)]);
                path(&[(7.5, 10.5), (13.5, 10.5)]);
                if matches!(self, Self::ZoomIn) {
                    path(&[(10.5, 7.5), (10.5, 13.5)]);
                }
            }
            Self::Fit => {
                path(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
                path(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
                path(&[(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]);
                path(&[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]);
                path(&[
                    (8.0, 9.0),
                    (16.0, 9.0),
                    (16.0, 15.0),
                    (8.0, 15.0),
                    (8.0, 9.0),
                ]);
            }
            Self::GridLines | Self::GridOff => {
                path(&[
                    (5.0, 5.0),
                    (19.0, 5.0),
                    (19.0, 19.0),
                    (5.0, 19.0),
                    (5.0, 5.0),
                ]);
                path(&[(12.0, 5.0), (12.0, 19.0)]);
                path(&[(5.0, 12.0), (19.0, 12.0)]);
                if matches!(self, Self::GridOff) {
                    path(&[(3.0, 21.0), (21.0, 3.0)]);
                }
            }
            Self::GridPoints => {
                for y in [5.0, 12.0, 19.0] {
                    for x in [5.0, 12.0, 19.0] {
                        dot(x, y);
                    }
                }
            }
            Self::Constraints => {
                path(&[(5.0, 7.0), (19.0, 7.0)]);
                path(&[(5.0, 17.0), (19.0, 17.0)]);
                dot(9.0, 7.0);
                dot(15.0, 17.0);
            }
            Self::Point => circle(12.0, 12.0, 3.0),
            Self::PointProperty => {
                path(&[(5.0, 7.0), (5.0, 17.0), (19.0, 17.0)]);
                dot(5.0, 17.0);
            }
            Self::Origin => {
                path(&[(4.0, 12.0), (20.0, 12.0)]);
                path(&[(12.0, 4.0), (12.0, 20.0)]);
                dot(12.0, 12.0);
            }
            Self::Declaration(kind) => match kind {
                Declaration::Point => dot(12.0, 12.0),
                Declaration::Line => {
                    path(&[(4.0, 18.0), (20.0, 6.0)]);
                    dot(4.0, 18.0);
                    dot(20.0, 6.0);
                }
                Declaration::Arc => {
                    path(&[
                        (5.0, 19.0),
                        (6.1, 13.6),
                        (9.1, 9.1),
                        (13.6, 6.1),
                        (19.0, 5.0),
                    ]);
                    dot(5.0, 19.0);
                    dot(19.0, 5.0);
                }
                Declaration::Circle => {
                    circle(12.0, 12.0, 7.4);
                    dot(12.0, 12.0);
                }
                Declaration::Ellipse => {
                    painter.add(egui::epaint::EllipseShape::stroke(
                        rect.center(),
                        Vec2::new(9.0, 5.9) * unit,
                        stroke,
                    ));
                    dot(12.0, 12.0);
                }
                Declaration::Parabola => {
                    path(&[
                        (18.0, 4.0),
                        (11.5, 7.0),
                        (8.0, 10.0),
                        (7.2, 12.0),
                        (8.0, 14.0),
                        (11.5, 17.0),
                        (18.0, 20.0),
                    ]);
                    dot(12.0, 12.0);
                }
                Declaration::Hyperbola => {
                    path(&[
                        (20.5, 4.0),
                        (16.1, 8.0),
                        (14.4, 12.0),
                        (16.1, 16.0),
                        (20.5, 20.0),
                    ]);
                    dot(7.0, 12.0);
                }
                Declaration::Spline => {
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                        [(4.0, 18.0), (8.0, 2.0), (15.0, 21.0), (20.0, 6.0)].map(point),
                        false,
                        Color32::TRANSPARENT,
                        stroke,
                    ));
                    dot(4.0, 18.0);
                    dot(20.0, 6.0);
                }
            },
            Self::Constraint(kind) => match kind {
                Kind::Snap => {
                    for x in [7.0, 17.0] {
                        for y in [7.0, 17.0] {
                            dot(x, y);
                        }
                    }
                    dot(12.0, 12.0);
                }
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
                Kind::Angle | Kind::Sweep | Kind::Refraction => {
                    path(&[(19.0, 18.0), (5.0, 18.0), (15.0, 5.0)]);
                    path(&[(10.0, 12.0), (12.5, 14.0), (13.5, 18.0)]);
                }
                Kind::Along | Kind::ArcFrom | Kind::Extended | Kind::Continue | Kind::ArcOrder => {
                    path(&[(3.0, 12.0), (21.0, 12.0)]);
                    path(&[(17.0, 8.0), (21.0, 12.0), (17.0, 16.0)]);
                    dot(
                        match kind {
                            Kind::Extended => 21.0,
                            Kind::Continue => 3.0,
                            _ => 8.0,
                        },
                        12.0,
                    );
                }
                Kind::Tangent | Kind::Continuity => {
                    circle(12.0, 11.0, 6.0);
                    path(&[(4.0, 17.0), (20.0, 17.0)]);
                }
            },
        }
    }
}
