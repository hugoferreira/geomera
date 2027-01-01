use crate::help::drawing::{self, LabelPosition, Sketch, arc_point};
use eframe::egui::{Align2, FontId, Painter, Rect, Stroke, pos2, vec2};
use egui_pop_core::theme::Tokens;
use geomera::ConstraintKind as Kind;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Before,
    After,
}

impl Stage {
    fn pick<T>(self, before: T, after: T) -> T {
        match self {
            Self::Before => before,
            Self::After => after,
        }
    }
}

pub(in crate::help) fn preview(kind: Kind, painter: &Painter, rect: Rect, tokens: &Tokens) {
    let split = rect.center().x;
    painter.vline(
        split,
        rect.y_range(),
        Stroke::new(1.0, tokens.border.default),
    );
    for (stage, panel) in [
        (
            Stage::Before,
            Rect::from_min_max(rect.min, pos2(split, rect.max.y)),
        ),
        (
            Stage::After,
            Rect::from_min_max(pos2(split, rect.min.y), rect.max),
        ),
    ] {
        let grid = panel.shrink2(vec2(6.0, 5.0));
        // Keep a common scale so changes in size and position can be compared.
        let scale = ((grid.width() - 6.0) / 120.0).clamp(0.01, 1.0);
        let center = panel.center() + vec2(0.0, 8.0);
        let columns = (-5..=5).map(|col| center.x + col as f32 * 12.0 * scale);
        let rows = (-2..=2).map(|row| center.y + row as f32 * 12.0 * scale);
        drawing::grid(
            painter,
            Rect::from_min_max(grid.left_top() + vec2(0.0, 16.0), grid.right_bottom()),
            columns,
            rows,
            tokens,
        );
        painter.text(
            panel.left_top() + vec2(8.0, 5.0),
            Align2::LEFT_TOP,
            stage.pick("Before", "After"),
            FontId::proportional(11.0),
            tokens.text.muted,
        );
        let ink = stage.pick(tokens.text.default, tokens.accent.default);
        let sketch = Sketch::new(painter.with_clip_rect(panel), center, scale, ink, tokens);
        example(&sketch, kind, stage);
    }
}

fn example(sketch: &Sketch, kind: Kind, stage: Stage) {
    use LabelPosition::{Above, Below};
    let a = (24.0, 34.0);
    let ab = |b| {
        sketch.line(a, b);
        sketch.point(a, "A", Below);
        sketch.point(b, "B", Above);
    };
    match kind {
        Kind::Horizontal => {
            if stage == Stage::After {
                sketch.guide((11.0, 34.0), (109.0, 34.0));
            }
            ab(stage.pick((96.0, 13.0), (96.0, 34.0)));
        }
        Kind::Vertical => ab(stage.pick((75.0, 8.0), (24.0, 8.0))),
        Kind::Fixed => {
            sketch.guide((14.0, 34.0), (107.0, 34.0));
            sketch.guide((56.0, 1.0), (56.0, 50.0));
            sketch.point(stage.pick((83.0, 13.0), (56.0, 34.0)), "A", Above);
            sketch.label((59.0, 38.0), "(0, 0)", Align2::LEFT_TOP);
        }
        Kind::Rigid => {
            let (a, b) = if stage == Stage::After {
                ((36.0, 41.0), (84.0, 21.0))
            } else {
                ((24.0, 29.0), (89.0, 29.0))
            };
            sketch.line(a, b);
            sketch.point(a, "A", Below);
            sketch.point(b, "B", Above);
            sketch.label((57.0, 24.0), stage.pick("5", "4"), Align2::CENTER_BOTTOM);
        }
        Kind::Coincident => {
            if stage == Stage::After {
                sketch.point((60.0, 27.0), "A, B", Below);
            } else {
                sketch.point((34.0, 30.0), "A", Below);
                sketch.point((81.0, 17.0), "B", Above);
            }
        }
        Kind::Midpoint | Kind::Incidence => {
            sketch.line(a, (96.0, 34.0));
            sketch.point(a, "A", Below);
            sketch.point((96.0, 34.0), "B", Below);
            if kind == Kind::Midpoint {
                sketch.point(stage.pick((76.0, 14.0), (60.0, 34.0)), "M", Above);
            } else {
                sketch.point(stage.pick((72.0, 14.0), (72.0, 34.0)), "P", Above);
            }
        }
        Kind::Along | Kind::Continue | Kind::Collinear | Kind::Parallel | Kind::Perpendicular => {
            let (guide_a, guide_b, c, d) = match kind {
                Kind::Along => ((16.0, 36.0), (104.0, 36.0), (40.0, 36.0), (81.0, 36.0)),
                Kind::Continue => ((16.0, 36.0), (52.0, 36.0), (52.0, 36.0), (103.0, 36.0)),
                Kind::Collinear => ((16.0, 36.0), (47.0, 36.0), (65.0, 36.0), (103.0, 36.0)),
                Kind::Parallel => ((16.0, 36.0), (92.0, 36.0), (40.0, 14.0), (103.0, 14.0)),
                Kind::Perpendicular => ((16.0, 36.0), (103.0, 36.0), (68.0, 36.0), (68.0, 3.0)),
                _ => unreachable!(),
            };
            let (c, d) = if stage == Stage::After {
                (c, d)
            } else {
                ((55.0, 9.0), (100.0, 24.0))
            };
            sketch.guide(guide_a, guide_b);
            sketch.line(c, d);
            sketch.label((23.0, 42.0), "AB", Align2::CENTER_TOP);
            sketch.label((d.0 + 5.0, d.1 + 3.0), "CD", Align2::LEFT_TOP);
        }
        Kind::ArcFrom => {
            let center = (60.0, 47.0);
            let radius = 33.0;
            let start = 0.0;
            let end = stage.pick(0.9, PI);
            sketch.arc(center, radius, start, FRAC_PI_2);
            sketch.arc(center, radius, start, end);
            sketch.point(arc_point(center, radius, start), "P", Below);
            sketch.point(arc_point(center, radius, end), "Q", Below);
        }
        Kind::ArcOrder => {
            let center = (60.0, 40.0);
            sketch.arc(center, 35.0, PI, -PI);
            let angles = stage.pick([0.64, 2.4], [2.4, 0.64]);
            for (angle, name) in angles.into_iter().zip(["P", "Q"]) {
                sketch.point(arc_point(center, 35.0, angle), name, Above);
            }
            sketch.label((60.0, 37.0), "Cap →", Align2::CENTER_TOP);
        }
        Kind::Extended => {
            sketch.line((12.0, 36.0), (51.0, 36.0));
            sketch.line((86.0, 8.0), (86.0, 48.0));
            sketch.label((29.0, 40.0), "AB", Align2::CENTER_TOP);
            sketch.label((92.0, 11.0), "CD", Align2::LEFT_TOP);
            if stage == Stage::After {
                sketch.guide((51.0, 36.0), (86.0, 36.0));
                sketch.point((86.0, 36.0), "Hit", Above);
            }
        }
        Kind::Coordinate => {
            sketch.guide((24.0, 1.0), (24.0, 49.0));
            sketch.guide((24.0, 40.0), (108.0, 40.0));
            let x = stage.pick((48.0, 20.0), (84.0, 20.0));
            sketch.guide(x, (x.0, 40.0));
            sketch.point(x, "P", Above);
            sketch.label(
                (x.0, 41.0),
                stage.pick("x = 2", "x = 5"),
                Align2::CENTER_TOP,
            );
        }
        Kind::Symmetric => {
            sketch.guide((60.0, 1.0), (60.0, 50.0));
            sketch.point((29.0, 30.0), "A", Below);
            sketch.point(stage.pick((98.0, 13.0), (91.0, 30.0)), "B", Below);
            sketch.label((66.0, 7.0), "Y", Align2::LEFT_TOP);
        }
        Kind::Length | Kind::Distance => {
            let b = stage.pick((69.0, 34.0), (96.0, 34.0));
            if kind == Kind::Length {
                sketch.line(a, b);
            } else {
                sketch.guide(a, b);
            }
            sketch.point(a, "A", Below);
            sketch.point(b, "B", Below);
            sketch.label(
                ((a.0 + b.0) / 2.0, 27.0),
                stage.pick("5", "8"),
                Align2::CENTER_BOTTOM,
            );
        }
        Kind::Radius | Kind::Diameter => {
            let center = (60.0, 26.0);
            let r = stage.pick(10.0, 20.0);
            sketch.circle(center, r);
            let (start, value) = if kind == Kind::Radius {
                (center, stage.pick("1", "2"))
            } else {
                ((60.0 - r, 26.0), stage.pick("2", "4"))
            };
            sketch.guide(start, (60.0 + r, 26.0));
            sketch.label((60.0 + r + 8.0, 26.0), value, Align2::LEFT_CENTER);
            sketch.label((20.0, 26.0), "H", Align2::LEFT_CENTER);
        }
        Kind::Angle => {
            let a = (24.0, 14.0);
            let angle = stage.pick(-TAU / 36.0, -TAU / 12.0);
            let b = arc_point(a, 63.0, angle);
            sketch.guide(a, (106.0, 14.0));
            sketch.line(a, b);
            sketch.point(a, "A", Below);
            sketch.point(b, "B", Below);
            sketch.arc(a, 35.0, 0.0, angle);
            sketch.label(
                (68.0, 11.0),
                stage.pick("10°", "30°"),
                Align2::CENTER_BOTTOM,
            );
        }
        Kind::Sweep => {
            let center = (56.0, 43.0);
            let r = 36.0;
            let sweep = stage.pick(PI / 4.0, FRAC_PI_2);
            sketch.guide(center, arc_point(center, r, 0.0));
            sketch.guide(center, arc_point(center, r, sweep));
            sketch.arc(center, r, 0.0, sweep);
            sketch.label((57.0, 46.0), stage.pick("−45°", "−90°"), Align2::CENTER_TOP);
        }
        Kind::Snap => {
            // The mini canvas grid crosses at multiples of 12 from its center.
            sketch.point(stage.pick((68.0, 19.0), (72.0, 24.0)), "P", Above);
        }
        Kind::Gap | Kind::Tangent => {
            let y = if stage == Stage::Before {
                14.0
            } else if kind == Kind::Gap {
                24.0
            } else {
                31.0
            };
            sketch.line((15.0, 44.0), (111.0, 44.0));
            sketch.circle((66.0, y), 13.0);
            sketch.label((25.0, 47.0), "AB", Align2::CENTER_TOP);
            sketch.label((85.0, y), "H", Align2::LEFT_CENTER);
            if y < 31.0 {
                sketch.guide((66.0, y + 13.0), (66.0, 44.0));
                if kind == Kind::Gap {
                    sketch.label((70.0, 46.0), stage.pick("2.4", "1"), Align2::CENTER_TOP);
                }
            } else {
                sketch.dot((66.0, 44.0));
            }
        }
        Kind::Continuity => {
            sketch.spline([(11.0, 41.0), (31.0, 8.0), (44.0, 12.0), (59.0, 24.0)]);
            let next = if stage == Stage::After {
                [(59.0, 24.0), (74.0, 36.0), (94.0, 42.0), (110.0, 18.0)]
            } else {
                [(59.0, 24.0), (75.0, 9.0), (96.0, 7.0), (110.0, 18.0)]
            };
            sketch.spline(next);
            sketch.dot((59.0, 24.0));
            sketch.label((29.0, 28.0), "First", Align2::CENTER_TOP);
            sketch.label((93.0, 40.0), "Next", Align2::CENTER_TOP);
        }
        Kind::Refraction => {
            let hit = (60.0, 24.0);
            sketch.guide((12.0, 24.0), (108.0, 24.0));
            sketch.guide((60.0, 0.0), (60.0, 51.0));
            sketch.line((30.0, 5.0), hit);
            sketch.line(hit, stage.pick((90.0, 43.0), (70.25, 46.0)));
            sketch.point(hit, "B", Above);
        }
    }
}
