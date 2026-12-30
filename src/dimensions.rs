//! Shared graphical layout for sketch dimensions in y-up drawing coordinates.

use crate::arc_geometry::{angle_travel, point_on_circle};
use crate::planar::{Locus, Measure, PointRef};
use crate::{Bounds, Geometry, Position, view_bounds};
use serde::Serialize;

/// A source dimension row whose operands are resolved to sketch entities.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct DimensionAnnotation {
    pub source_line: usize,
    pub(crate) measure: Measure,
    pub(crate) side: DimensionSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DimensionSide {
    Auto,
    Above,
    Below,
    Left,
    Right,
}

impl DimensionSide {
    fn direction(self) -> Option<Position> {
        match self {
            Self::Auto => None,
            Self::Above => Some(Position::new(0.0, 1.0)),
            Self::Below => Some(Position::new(0.0, -1.0)),
            Self::Left => Some(Position::new(-1.0, 0.0)),
            Self::Right => Some(Position::new(1.0, 0.0)),
        }
    }
}

enum Graphic {
    Linear {
        anchors: [Position; 2],
        endpoints: [Position; 2],
        value: f64,
        side: DimensionSide,
    },
    Leader {
        curve: RoundExtent,
        tip: Position,
        direction: Position,
        prefix: &'static str,
        value: f64,
    },
}

impl Graphic {
    fn automatic(&self) -> bool {
        !matches!(self, Self::Linear { side, .. } if *side != DimensionSide::Auto)
    }

    fn length(&self) -> f64 {
        match *self {
            Self::Linear {
                endpoints: [a, b], ..
            } => b.minus(a).norm(),
            Self::Leader { .. } => f64::INFINITY,
        }
    }

    fn touches(&self, viewport: Bounds) -> bool {
        match *self {
            Self::Linear { anchors, .. } => crosses_box(anchors, viewport),
            Self::Leader { curve, .. } => curve.touches(viewport),
        }
    }

    fn can_flip(&self) -> bool {
        matches!(
            self,
            Self::Linear {
                side: DimensionSide::Auto,
                ..
            }
        )
    }

    fn label(&self, units: crate::Units) -> String {
        let (prefix, value) = match *self {
            Self::Linear { value, .. } => ("", value),
            Self::Leader { prefix, value, .. } => (prefix, value),
        };
        format!("{prefix}{} {units}", dimension_number(value))
    }

    fn layout(
        &self,
        middle: Position,
        height: f64,
        size: (f64, f64),
        shift: f64,
        flip: bool,
        viewport: Option<Bounds>,
    ) -> Layout {
        match *self {
            Self::Linear {
                anchors,
                endpoints,
                side,
                ..
            } => {
                let span = endpoints[1].minus(endpoints[0]);
                if span.norm() == 0.0 {
                    return radial(endpoints[0], Position::new(0.6, 0.8), height, size, shift);
                }
                let tangent = span.unit();
                let normal = Position::new(-tangent.y, tangent.x);
                let outward = endpoints[0]
                    .midpoint(endpoints[1])
                    .minus(middle)
                    .dot(normal);
                let side = side
                    .direction()
                    .map_or(0.0, |direction| direction.dot(normal));
                let side = if side.abs() > 1e-8 { side } else { outward };
                let normal = if (side > 0.0) != flip {
                    normal
                } else {
                    normal.scaled(-1.0)
                };
                linear(anchors, endpoints, normal, height, size, shift, viewport)
            }
            Self::Leader { tip, direction, .. } => radial(tip, direction, height, size, shift),
        }
    }
}

/// A laid-out dimension with open arrowheads and a horizontal label.
#[derive(Debug, Clone)]
pub struct DimensionDrawing {
    pub strokes: Vec<[Position; 2]>,
    pub anchor: Position,
    pub label: String,
    pub label_bounds: Bounds,
    baseline: Option<[Position; 2]>,
}

/// Lay out dimension graphics at the requested text height in sketch units.
///
/// Supply the label width and height in sketch units, including any background
/// padding the renderer draws around it.
pub fn dimension_drawings(
    geometry: &Geometry,
    text_height: f64,
    measure: impl Fn(&str) -> (f64, f64),
) -> Vec<DimensionDrawing> {
    layout_dimensions(geometry, text_height, None, measure).0
}

/// Canvas bounds and the inset area available for preview labels in sketch units.
#[derive(Debug, Clone, Copy)]
pub struct DimensionViewport {
    pub canvas: Bounds,
    pub labels: Bounds,
}

/// Lay out visible dimension graphics within a preview viewport.
///
/// The count includes annotations with visible measured geometry whose labels
/// could not be placed inside the viewport.
pub fn preview_dimension_drawings(
    geometry: &Geometry,
    text_height: f64,
    viewport: DimensionViewport,
    measure: impl Fn(&str) -> (f64, f64),
) -> (Vec<DimensionDrawing>, usize) {
    layout_dimensions(geometry, text_height, Some(viewport), measure)
}

fn layout_dimensions(
    geometry: &Geometry,
    text_height: f64,
    viewport: Option<DimensionViewport>,
    measure: impl Fn(&str) -> (f64, f64),
) -> (Vec<DimensionDrawing>, usize) {
    if !geometry.render.dimensions || !text_height.is_finite() || text_height <= 0.0 {
        return (Vec::new(), 0);
    }

    let visible = |construction| geometry.render.construction || !construction;
    let position = |point: usize| geometry.points[point].position;
    let bounds = view_bounds(geometry);
    let middle = bounds.min.midpoint(bounds.max);
    let lines = geometry
        .lines
        .iter()
        .filter(|line| visible(line.construction));
    let circles = geometry
        .circles
        .iter()
        .enumerate()
        .filter(|(_, circle)| visible(circle.construction));
    let arcs = geometry
        .arcs
        .iter()
        .enumerate()
        .filter(|(_, arc)| visible(arc.construction));
    let line_points = |line: &crate::SolvedLine| [position(line.start), position(line.end)];
    let mut obstacles: Vec<_> = lines.clone().map(line_points).collect();
    for (_, circle) in circles.clone() {
        outline(&mut obstacles, |fraction| {
            point_on_circle(
                circle.center,
                circle.radius,
                fraction * std::f64::consts::TAU,
            )
        });
    }
    for (_, arc) in arcs.clone() {
        outline(&mut obstacles, |fraction| arc.point_at(geometry, fraction));
    }
    let graphics: Vec<_> = if geometry.dimension_annotations.is_empty() {
        lines
            .map(line_points)
            .map(|points| distance(points, DimensionSide::Auto))
            .chain(circles.map(|(index, _)| round(geometry, Measure::Diameter(index))))
            .chain(arcs.map(|(index, _)| round(geometry, Measure::ArcRadius(index))))
            .collect()
    } else {
        geometry
            .dimension_annotations
            .iter()
            .map(|annotation| graphic(geometry, *annotation))
            .collect()
    };
    let mut order: Vec<_> = graphics.iter().enumerate().collect();
    order.sort_by(|a, b| {
        a.1.automatic()
            .cmp(&b.1.automatic())
            .then_with(|| a.1.length().total_cmp(&b.1.length()))
    });
    let placement = Placement {
        obstacles: &obstacles,
        bounds,
        viewport: viewport.map(|view| view.labels),
        height: text_height,
    };
    let mut drawings = Vec::new();
    let mut hidden = 0;
    for (index, graphic) in order {
        if viewport.is_some_and(|viewport| !graphic.touches(viewport.canvas)) {
            continue;
        }
        let label = graphic.label(geometry.units);
        let size = measure(&label);
        let candidate = |shift, flip| {
            graphic.layout(middle, text_height, size, shift, flip, placement.viewport)
        };
        if let Some(layout) = placement.place(&drawings, candidate, graphic.can_flip()) {
            drawings.push((
                index,
                DimensionDrawing {
                    strokes: layout.strokes,
                    anchor: layout.anchor,
                    label,
                    label_bounds: layout.label_bounds,
                    baseline: layout.baseline,
                },
            ));
        } else {
            hidden += 1;
        }
    }
    drawings.sort_by_key(|(index, _)| *index);
    (
        drawings.into_iter().map(|(_, drawing)| drawing).collect(),
        hidden,
    )
}

fn distance(points: [Position; 2], side: DimensionSide) -> Graphic {
    Graphic::Linear {
        anchors: points,
        endpoints: points,
        value: points[1].minus(points[0]).norm(),
        side,
    }
}

fn graphic(geometry: &Geometry, annotation: DimensionAnnotation) -> Graphic {
    let position = |point: usize| geometry.points[point].position;
    let resolve = |point| match point {
        PointRef::Point(index) => position(index),
        PointRef::Center(index) => geometry.circles[index].center,
        PointRef::Origin => Position::new(0.0, 0.0),
    };
    let side = annotation.side;
    match annotation.measure {
        Measure::Length(index) => {
            let line = &geometry.lines[index];
            distance([position(line.start), position(line.end)], side)
        }
        Measure::Distance(a, b) => distance([resolve(a), resolve(b)], side),
        Measure::Projection(a, b, locus) => {
            let points = [resolve(a), resolve(b)];
            let direction = match locus {
                Locus::XAxis => Position::new(1.0, 0.0),
                Locus::YAxis => Position::new(0.0, 1.0),
                Locus::Line(index) => {
                    let line = &geometry.lines[index];
                    position(line.end).minus(position(line.start)).unit()
                }
                _ => unreachable!("a projection resolves to a line direction"),
            };
            let value = points[1].minus(points[0]).dot(direction);
            Graphic::Linear {
                anchors: points,
                endpoints: [points[0], points[0].plus(direction.scaled(value))],
                value,
                side,
            }
        }
        other => round(geometry, other),
    }
}

fn round(geometry: &Geometry, measure: Measure) -> Graphic {
    let diameter = matches!(measure, Measure::Diameter(_) | Measure::ArcDiameter(_));
    let curve = match measure {
        Measure::Radius(index) | Measure::Diameter(index) => {
            let circle = &geometry.circles[index];
            RoundExtent {
                center: circle.center,
                radius: circle.radius,
                start: 0.8_f64.atan2(0.6),
                sweep: std::f64::consts::TAU,
            }
        }
        Measure::ArcRadius(index) | Measure::ArcDiameter(index) => {
            let arc = &geometry.arcs[index];
            RoundExtent {
                center: geometry.points[arc.center].position,
                radius: arc.radius,
                start: arc.start_angle(geometry),
                sweep: arc.sweep,
            }
        }
        _ => unreachable!("a radial dimension resolves to a circle or arc"),
    };
    let (tip, direction) = match measure {
        Measure::Radius(_) | Measure::Diameter(_) => {
            let direction = Position::new(0.6, 0.8);
            (curve.center.plus(direction.scaled(curve.radius)), direction)
        }
        _ => {
            let tip = curve.point_at(0.5);
            (tip, tip.minus(curve.center).unit())
        }
    };
    let radius = curve.radius;
    let (prefix, value) = if diameter {
        ("Ø", 2.0 * radius)
    } else {
        ("R", radius)
    };
    Graphic::Leader {
        curve,
        tip,
        direction,
        prefix,
        value,
    }
}

#[derive(Clone, Copy)]
struct RoundExtent {
    center: Position,
    radius: f64,
    start: f64,
    sweep: f64,
}

impl RoundExtent {
    fn point_at(self, fraction: f64) -> Position {
        point_on_circle(self.center, self.radius, self.start + self.sweep * fraction)
    }

    fn touches(self, bounds: Bounds) -> bool {
        let inside = |point| crosses_box([point, point], bounds);
        if inside(self.point_at(0.0)) || inside(self.point_at(1.0)) {
            return true;
        }
        let on_arc = |x: f64, y: f64| {
            inside(self.center.plus(Position::new(x, y)))
                && angle_travel(self.start, self.sweep, y.atan2(x)) <= self.sweep.abs() + 1e-9
        };
        let cross = |offset: f64| {
            (offset.abs() <= self.radius)
                .then(|| ((self.radius - offset.abs()) * (self.radius + offset.abs())).sqrt())
        };
        [bounds.min.x, bounds.max.x].into_iter().any(|edge| {
            let x = edge - self.center.x;
            cross(x).is_some_and(|y| on_arc(x, y) || on_arc(x, -y))
        }) || [bounds.min.y, bounds.max.y].into_iter().any(|edge| {
            let y = edge - self.center.y;
            cross(y).is_some_and(|x| on_arc(x, y) || on_arc(-x, y))
        })
    }
}

fn outline(obstacles: &mut Vec<[Position; 2]>, point: impl Fn(f64) -> Position) {
    let mut from = point(0.0);
    for step in 1..=32 {
        let to = point(f64::from(step) / 32.0);
        obstacles.push([from, to]);
        from = to;
    }
}

struct Placement<'a> {
    obstacles: &'a [[Position; 2]],
    bounds: Bounds,
    viewport: Option<Bounds>,
    height: f64,
}

impl Placement<'_> {
    fn place(
        &self,
        drawings: &[(usize, DimensionDrawing)],
        candidate: impl Fn(f64, bool) -> Layout,
        can_flip: bool,
    ) -> Option<Layout> {
        let available = |layout: &Layout| {
            self.viewport
                .is_none_or(|viewport| contains(viewport, layout.label_bounds))
                && drawings.iter().all(|(_, previous)| {
                    !overlap(layout.label_bounds, previous.label_bounds)
                        && !shared_lane(layout.baseline, previous.baseline, self.height)
                })
                && self
                    .obstacles
                    .iter()
                    .all(|&edge| !crosses_box(edge, layout.label_bounds))
        };
        let first = candidate(0.0, false);
        if available(&first) {
            return Some(first);
        }
        let label_size = first.label_bounds.max.minus(first.label_bounds.min);
        let label_span = label_size.norm();
        let lane_span = if self.viewport.is_some() {
            let axis = first.baseline.map_or_else(
                || {
                    candidate(self.height, false)
                        .anchor
                        .minus(first.anchor)
                        .unit()
                },
                |[a, b]| {
                    let edge = b.minus(a).unit();
                    Position::new(-edge.y, edge.x)
                },
            );
            axis.x.abs() * label_size.x + axis.y.abs() * label_size.y
        } else {
            label_span
        };
        let step = (self.height * 1.8).max(lane_span);
        let flips = [false, true]
            .into_iter()
            .take(if self.viewport.is_some() && can_flip {
                2
            } else {
                1
            });
        let nearby = flips
            .flat_map(|flip| {
                let candidate = &candidate;
                (0..=12).map(move |lane| candidate(f64::from(lane) * step, flip))
            })
            .find(available);
        nearby.or_else(|| {
            self.viewport.is_none().then(|| {
                // Export can expand its bounds to show every requested annotation.
                let reach = std::iter::once(self.bounds)
                    .chain(drawings.iter().map(|(_, drawing)| drawing.label_bounds))
                    .map(|occupied| {
                        let a = occupied.min.minus(first.anchor);
                        let b = occupied.max.minus(first.anchor);
                        a.x.abs().max(b.x.abs()).hypot(a.y.abs().max(b.y.abs()))
                    })
                    .fold(0.0, f64::max);
                candidate(reach + label_span + step, false)
            })
        })
    }
}

fn contains(outer: Bounds, inner: Bounds) -> bool {
    outer.min.x <= inner.min.x
        && inner.max.x <= outer.max.x
        && outer.min.y <= inner.min.y
        && inner.max.y <= outer.max.y
}

fn shared_lane(first: Option<[Position; 2]>, second: Option<[Position; 2]>, height: f64) -> bool {
    let (Some([a, b]), Some([c, d])) = (first, second) else {
        return false;
    };
    let edge = b.minus(a);
    let tangent = edge.unit();
    let relative = c.minus(a);
    let offset = tangent.cross(relative).abs();
    let alignment = tangent.cross(d.minus(c).unit()).abs();
    let c = tangent.dot(relative);
    let d = tangent.dot(d.minus(a));
    alignment < 1e-6 && offset < height * 0.8 && c.max(d) > 0.0 && c.min(d) < edge.norm()
}

fn crosses_box(edge: [Position; 2], bounds: Bounds) -> bool {
    clip_interval(edge, bounds).is_some()
}

fn clip_interval([a, b]: [Position; 2], bounds: Bounds) -> Option<(f64, f64)> {
    if bounds.min.x > bounds.max.x || bounds.min.y > bounds.max.y {
        return None;
    }
    let edge = b.minus(a);
    let mut enter: f64 = 0.0;
    let mut leave: f64 = 1.0;
    for (start, delta, min, max) in [
        (a.x, edge.x, bounds.min.x, bounds.max.x),
        (a.y, edge.y, bounds.min.y, bounds.max.y),
    ] {
        if delta == 0.0 {
            if start < min || start > max {
                return None;
            }
        } else {
            let first = (min - start) / delta;
            let second = (max - start) / delta;
            enter = enter.max(first.min(second));
            leave = leave.min(first.max(second));
        }
    }
    (enter <= leave).then_some((enter, leave))
}

struct Layout {
    strokes: Vec<[Position; 2]>,
    baseline: Option<[Position; 2]>,
    anchor: Position,
    label_bounds: Bounds,
}

impl Layout {
    fn new(anchor: Position, size: (f64, f64)) -> Self {
        let half = Position::new(size.0 / 2.0, size.1 / 2.0);
        Self {
            strokes: Vec::new(),
            baseline: None,
            anchor,
            label_bounds: Bounds {
                min: anchor.minus(half),
                max: anchor.plus(half),
            },
        }
    }

    fn stroke(&mut self, from: Position, to: Position) {
        self.strokes.push([from, to]);
    }

    fn arrow(&mut self, tip: Position, back: Position, height: f64) {
        let tail = tip.plus(back.scaled(0.48 * height));
        let wing = Position::new(-back.y, back.x).scaled(0.20 * height);
        self.stroke(tip, tail.plus(wing));
        self.stroke(tip, tail.minus(wing));
    }
}

fn linear(
    anchors: [Position; 2],
    endpoints: [Position; 2],
    normal: Position,
    height: f64,
    size: (f64, f64),
    shift: f64,
    viewport: Option<Bounds>,
) -> Layout {
    let run = endpoints[1].minus(endpoints[0]);
    let tangent = run.unit();
    let offset = normal.scaled(1.25 * height + shift);
    let [start, end] = endpoints.map(|point| point.plus(offset));
    let space = (tangent.x.abs() * size.0 + tangent.y.abs() * size.1) / 2.0 + 0.18 * height;
    let fits = end.minus(start).norm() >= 2.0 * space + 1.2 * height;
    let anchor = if fits {
        let interval = viewport.and_then(|bounds| {
            let half = Position::new(size.0 / 2.0, size.1 / 2.0);
            clip_interval(
                [start, end],
                Bounds {
                    min: bounds.min.plus(half),
                    max: bounds.max.minus(half),
                },
            )
        });
        let margin = (space + 0.6 * height) / run.norm();
        let fraction = interval
            .and_then(|(enter, leave)| {
                let enter = enter.max(margin);
                let leave = leave.min(1.0 - margin);
                (enter <= leave).then(|| 0.5_f64.clamp(enter, leave))
            })
            .unwrap_or(0.5);
        if fraction == 0.5 {
            start.midpoint(end)
        } else {
            start.plus(run.scaled(fraction))
        }
    } else {
        end.plus(tangent.scaled(space + 0.8 * height))
    };
    let mut layout = Layout::new(anchor, size);
    layout.baseline = Some([start, end]);
    for (point, baseline) in anchors.into_iter().zip([start, end]) {
        let ray = baseline.minus(point);
        if ray.norm() > 0.2 * height {
            let direction = ray.unit();
            layout.stroke(
                point.plus(direction.scaled(0.20 * height)),
                baseline.plus(direction.scaled(0.27 * height)),
            );
        }
    }
    if fits {
        layout.stroke(start, anchor.minus(tangent.scaled(space)));
        layout.stroke(anchor.plus(tangent.scaled(space)), end);
        layout.arrow(start, tangent, height);
        layout.arrow(end, tangent.scaled(-1.0), height);
    } else {
        layout.stroke(
            start.minus(tangent.scaled(0.65 * height)),
            anchor.minus(tangent.scaled(space)),
        );
        layout.arrow(start, tangent.scaled(-1.0), height);
        layout.arrow(end, tangent, height);
    }
    layout
}

fn radial(tip: Position, direction: Position, height: f64, size: (f64, f64), shift: f64) -> Layout {
    let elbow = tip.plus(direction.scaled(height + shift));
    let horizontal = Position::new(if direction.x < 0.0 { -1.0 } else { 1.0 }, 0.0);
    let end = elbow.plus(horizontal.scaled(0.50 * height));
    let anchor = end.plus(horizontal.scaled(size.0 / 2.0 + 0.18 * height));
    let mut layout = Layout::new(anchor, size);
    layout.stroke(tip, elbow);
    layout.stroke(elbow, end);
    layout.arrow(tip, direction, height);
    layout
}

fn overlap(a: Bounds, b: Bounds) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}

pub(crate) fn estimated_label(label: &str, height: f64) -> (f64, f64) {
    (label.chars().count() as f64 * 0.65 * height, height)
}

fn dimension_number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if value.abs() < 0.001 {
        return format!("{value:.3e}");
    }
    format!("{value:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, solve};
    use rstest::rstest;

    #[rstest]
    #[case(1.3)]
    #[case(2.52)]
    #[case(12.0)]
    fn rounded_slot_labels_stay_apart_at_preview_scales(#[case] scale: f64) {
        let source = include_str!("../examples/rounded-slot.geom");
        let geometry = solve(&parse(source).unwrap()).geometry.unwrap();
        let text_height = 12.0 / scale;
        let drawings = dimension_drawings(&geometry, text_height, |label| {
            (label.len() as f64 * 7.0 / scale + 8.0 / scale, 18.0 / scale)
        });
        let [top, bottom, right, left] = drawings.as_slice() else {
            panic!("the slot has four size dimensions");
        };
        assert_eq!(top.label, "30 mm");
        assert_eq!(bottom.label, "30 mm");
        let bounds = view_bounds(&geometry);
        assert!(top.anchor.y > bounds.max.y);
        assert!(bottom.anchor.y < bounds.min.y);
        for (index, drawing) in drawings.iter().enumerate() {
            for previous in &drawings[..index] {
                assert!(!overlap(drawing.label_bounds, previous.label_bounds));
            }
        }
        for (index, drawing) in [right, left].into_iter().enumerate() {
            assert_eq!(drawing.label, "R5 mm");
            assert_eq!(
                drawing.strokes[0][0],
                geometry.arcs[index].point_at(&geometry, 0.5)
            );
        }
    }

    #[test]
    fn overlapping_spans_get_separate_lanes_with_the_shorter_span_inside() {
        let source = "sketch nested
    point A, B, C, D
    line Longer = A -- B
    line Shorter = C -- D
    constrain
        fix Longer = (0, 0) -- (25, 0)
        fix Shorter = (5, 0) -- (25, 0)
    render
        dimensions on
";
        let geometry = solve(&parse(source).unwrap()).geometry.unwrap();
        let drawings = dimension_drawings(&geometry, 1.0, |_| (2.0, 5.0));
        let [longer, shorter] = drawings.as_slice() else {
            panic!("both line dimensions must be visible");
        };
        assert!(longer.anchor.y < shorter.anchor.y);
        assert!(!overlap(longer.label_bounds, shorter.label_bounds));
        assert!(!shared_lane(longer.baseline, shorter.baseline, 1.0));
    }

    #[test]
    fn diameter_label_avoids_a_nearby_stroke() {
        let source = "sketch clearance
    point A, B
    line Nearby = A -- B
    circle Hole
    constrain
        fix Nearby = (0, 4.8) -- (10, 4.8)
        fix Hole = (0, 0) radius 5
    render
        dimensions on
";
        let geometry = solve(&parse(source).unwrap()).geometry.unwrap();
        let drawings = dimension_drawings(&geometry, 1.0, |label| estimated_label(label, 1.0));
        let stroke = [
            geometry.points[geometry.lines[0].start].position,
            geometry.points[geometry.lines[0].end].position,
        ];
        assert_eq!(drawings[1].label, "Ø10 mm");
        assert!(!crosses_box(stroke, drawings[1].label_bounds));
    }

    #[test]
    fn preview_can_flip_an_automatic_dimension_but_respects_an_explicit_side() {
        let source = "sketch edge
    point A, B
    line Edge = A -- B
    constrain
        fix Edge = (0, 0) -- (10, 0)
    render
        dimension length Edge";
        let viewport = Bounds {
            min: Position::new(-2.0, -0.3),
            max: Position::new(12.0, 3.0),
        };
        let render = |source| {
            let geometry = solve(&parse(source).unwrap()).geometry.unwrap();
            preview_dimension_drawings(
                &geometry,
                1.0,
                DimensionViewport {
                    canvas: viewport,
                    labels: viewport,
                },
                |_| (4.0, 1.0),
            )
        };
        let (drawings, hidden) = render(source);
        assert_eq!(hidden, 0);
        assert!(drawings[0].anchor.y > 0.0);
        assert!(contains(viewport, drawings[0].label_bounds));

        let (drawings, hidden) = render(&format!("{source} below"));
        assert_eq!(hidden, 1);
        assert!(drawings.is_empty());
    }

    #[test]
    fn preview_keeps_labels_for_panned_geometry_visible_under_the_readout() {
        let geometry = solve(
            &parse(
                "sketch edge
    point A, B
    line Edge = A -- B
    constrain
        fix Edge = (0, 0) -- (100, 0)
    render
        dimension length Edge",
            )
            .unwrap(),
        )
        .geometry
        .unwrap();
        let viewport = DimensionViewport {
            canvas: Bounds {
                min: Position::new(60.0, -1.0),
                max: Position::new(80.0, 8.0),
            },
            labels: Bounds {
                min: Position::new(61.0, 0.5),
                max: Position::new(79.0, 7.0),
            },
        };
        let (drawings, hidden) =
            preview_dimension_drawings(&geometry, 1.0, viewport, |_| (4.0, 1.0));
        assert_eq!(hidden, 0);
        assert_eq!(drawings.len(), 1);
        assert!(contains(viewport.labels, drawings[0].label_bounds));
        assert!(drawings[0].anchor.x > 60.0);
    }

    #[test]
    fn preview_counts_visible_round_geometry_with_an_offscreen_leader() {
        let geometry = solve(
            &parse(
                "sketch hole
    circle Hole
    constrain
        Hole.center = origin
        Hole.radius = 10
    render
        dimension Hole.radius",
            )
            .unwrap(),
        )
        .geometry
        .unwrap();
        let bounds = Bounds {
            min: Position::new(-10.1, -1.0),
            max: Position::new(-9.9, 1.0),
        };
        let viewport = DimensionViewport {
            canvas: bounds,
            labels: bounds,
        };
        let (drawings, hidden) =
            preview_dimension_drawings(&geometry, 1.0, viewport, |_| (4.0, 1.0));
        assert!(drawings.is_empty());
        assert_eq!(hidden, 1);

        let upper_left = RoundExtent {
            center: Position::new(0.0, 0.0),
            radius: 10.0,
            start: std::f64::consts::FRAC_PI_2,
            sweep: std::f64::consts::FRAC_PI_2 + 0.2,
        };
        assert!(upper_left.touches(bounds));
        assert!(
            !RoundExtent {
                sweep: -upper_left.sweep,
                ..upper_left
            }
            .touches(bounds)
        );
    }

    #[test]
    fn preview_excludes_offscreen_measurements_from_hidden_count() {
        let geometry = solve(&parse(crate::BRACKET).unwrap()).geometry.unwrap();
        let viewport = Bounds {
            min: Position::new(1000.0, 1000.0),
            max: Position::new(1200.0, 1200.0),
        };
        let (drawings, hidden) = preview_dimension_drawings(
            &geometry,
            1.0,
            DimensionViewport {
                canvas: viewport,
                labels: viewport,
            },
            |_| (4.0, 1.0),
        );
        assert!(drawings.is_empty());
        assert_eq!(hidden, 0);
    }

    #[test]
    fn short_dimensions_put_labels_outside_the_arrow_span() {
        let start = Position::new(0.0, 0.0);
        let end = Position::new(4.0, 0.0);
        let drawing = linear(
            [start, end],
            [start, end],
            Position::new(0.0, 1.0),
            1.0,
            (6.0, 1.0),
            0.0,
            None,
        );
        assert!(drawing.label_bounds.min.x > end.x);
        assert!(
            drawing
                .strokes
                .iter()
                .any(|[a, b]| a.x == start.x && b.x < start.x)
        );
        assert!(
            drawing
                .strokes
                .iter()
                .any(|[a, b]| a.x == end.x && b.x > end.x)
        );
    }
}
