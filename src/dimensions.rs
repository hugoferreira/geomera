//! Shared graphical layout for sketch dimensions in y-up drawing coordinates.

use crate::arc_geometry::point_on_circle;
use crate::{Bounds, Geometry, Position, view_bounds};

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
    if !geometry.render.dimensions || !text_height.is_finite() || text_height <= 0.0 {
        return Vec::new();
    }

    let visible = |construction| geometry.render.construction || !construction;
    let position = |point: usize| geometry.points[point].position;
    let bounds = view_bounds(geometry);
    let middle = bounds.min.midpoint(bounds.max);
    let mut linear_spans: Vec<_> = geometry
        .lines
        .iter()
        .filter(|line| visible(line.construction))
        .enumerate()
        .filter_map(|(index, line)| {
            let endpoints = [position(line.start), position(line.end)];
            let length = endpoints[1].minus(endpoints[0]).norm();
            (length > 0.0).then_some((index, endpoints, length))
        })
        .collect();
    let circles = geometry
        .circles
        .iter()
        .filter(|circle| visible(circle.construction));
    let arcs = geometry.arcs.iter().filter(|arc| visible(arc.construction));
    let mut obstacles: Vec<_> = linear_spans
        .iter()
        .map(|(_, endpoints, _)| *endpoints)
        .collect();
    for circle in circles.clone() {
        outline(&mut obstacles, |fraction| {
            point_on_circle(
                circle.center,
                circle.radius,
                fraction * std::f64::consts::TAU,
            )
        });
    }
    for arc in arcs.clone() {
        outline(&mut obstacles, |fraction| arc.point_at(geometry, fraction));
    }
    let mut drawings = Vec::new();
    linear_spans.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut source_order = Vec::with_capacity(linear_spans.len());
    for (index, endpoints, length) in linear_spans {
        source_order.push(index);
        let edge = endpoints[1].minus(endpoints[0]);
        let tangent = edge.scaled(length.recip());
        let normal = Position::new(-tangent.y, tangent.x);
        let midpoint = endpoints[0].midpoint(endpoints[1]);
        let normal = if midpoint.minus(middle).dot(normal) > 0.0 {
            normal
        } else {
            normal.scaled(-1.0)
        };
        let label = format!("{} {}", dimension_number(length), geometry.units);
        let size = measure(&label);
        place(
            &mut drawings,
            &obstacles,
            bounds,
            label,
            text_height,
            |shift| linear(endpoints, tangent, normal, length, text_height, size, shift),
        );
    }
    let mut ordered: Vec<_> = source_order.into_iter().zip(drawings).collect();
    ordered.sort_by_key(|(index, _)| *index);
    let mut drawings: Vec<_> = ordered.into_iter().map(|(_, drawing)| drawing).collect();
    for circle in circles {
        let direction = Position::new(0.6, 0.8);
        let tip = circle.center.plus(direction.scaled(circle.radius));
        let label = format!(
            "Ø{} {}",
            dimension_number(2.0 * circle.radius),
            geometry.units
        );
        let size = measure(&label);
        place(
            &mut drawings,
            &obstacles,
            bounds,
            label,
            text_height,
            |shift| radial(tip, direction, text_height, size, shift),
        );
    }
    for arc in arcs {
        let tip = arc.point_at(geometry, 0.5);
        let direction = tip.minus(position(arc.center)).unit();
        let label = format!("R{} {}", dimension_number(arc.radius), geometry.units);
        let size = measure(&label);
        place(
            &mut drawings,
            &obstacles,
            bounds,
            label,
            text_height,
            |shift| radial(tip, direction, text_height, size, shift),
        );
    }
    drawings
}

fn outline(obstacles: &mut Vec<[Position; 2]>, point: impl Fn(f64) -> Position) {
    let mut from = point(0.0);
    for step in 1..=32 {
        let to = point(f64::from(step) / 32.0);
        obstacles.push([from, to]);
        from = to;
    }
}

fn place(
    drawings: &mut Vec<DimensionDrawing>,
    obstacles: &[[Position; 2]],
    bounds: Bounds,
    label: String,
    height: f64,
    candidate: impl Fn(f64) -> Layout,
) {
    let available = |layout: &Layout| {
        drawings.iter().all(|previous| {
            !overlap(layout.label_bounds, previous.label_bounds)
                && !shared_lane(layout.baseline, previous.baseline, height)
        }) && obstacles
            .iter()
            .all(|&edge| !crosses_box(edge, layout.label_bounds))
    };
    let mut layout = candidate(0.0);
    if !available(&layout) {
        let label_span = layout
            .label_bounds
            .max
            .minus(layout.label_bounds.min)
            .norm();
        let step = (height * 1.8).max(label_span);
        let near = (1..=12)
            .map(|lane| candidate(f64::from(lane) * step))
            .find(&available);
        layout = near.unwrap_or_else(|| {
            // Jump beyond the occupied region for a dense drawing instead of stepping
            // through its entire span at the current text scale.
            let reach = std::iter::once(bounds)
                .chain(drawings.iter().map(|drawing| drawing.label_bounds))
                .map(|occupied| {
                    let a = occupied.min.minus(layout.anchor);
                    let b = occupied.max.minus(layout.anchor);
                    a.x.abs().max(b.x.abs()).hypot(a.y.abs().max(b.y.abs()))
                })
                .fold(0.0, f64::max);
            candidate(reach + label_span + step)
        });
    }
    drawings.push(DimensionDrawing {
        strokes: layout.strokes,
        anchor: layout.anchor,
        label,
        label_bounds: layout.label_bounds,
        baseline: layout.baseline,
    });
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

fn crosses_box([a, b]: [Position; 2], bounds: Bounds) -> bool {
    let edge = b.minus(a);
    let mut enter: f64 = 0.0;
    let mut leave: f64 = 1.0;
    for (start, delta, min, max) in [
        (a.x, edge.x, bounds.min.x, bounds.max.x),
        (a.y, edge.y, bounds.min.y, bounds.max.y),
    ] {
        if delta == 0.0 {
            if start < min || start > max {
                return false;
            }
        } else {
            let first = (min - start) / delta;
            let second = (max - start) / delta;
            enter = enter.max(first.min(second));
            leave = leave.min(first.max(second));
        }
    }
    enter <= leave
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
    endpoints: [Position; 2],
    tangent: Position,
    normal: Position,
    length: f64,
    height: f64,
    size: (f64, f64),
    shift: f64,
) -> Layout {
    let offset = normal.scaled(1.25 * height + shift);
    let [start, end] = endpoints.map(|point| point.plus(offset));
    let space = (tangent.x.abs() * size.0 + tangent.y.abs() * size.1) / 2.0 + 0.18 * height;
    let fits = length >= 2.0 * space + 1.2 * height;
    let anchor = if fits {
        start.midpoint(end)
    } else {
        end.plus(tangent.scaled(space + 0.8 * height))
    };
    let mut layout = Layout::new(anchor, size);
    layout.baseline = Some([start, end]);
    for (point, baseline) in endpoints.into_iter().zip([start, end]) {
        layout.stroke(
            point.plus(normal.scaled(0.20 * height)),
            baseline.plus(normal.scaled(0.27 * height)),
        );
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
    if value < 0.001 {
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
    fn short_dimensions_put_labels_outside_the_arrow_span() {
        let start = Position::new(0.0, 0.0);
        let end = Position::new(4.0, 0.0);
        let drawing = linear(
            [start, end],
            Position::new(1.0, 0.0),
            Position::new(0.0, 1.0),
            4.0,
            1.0,
            (6.0, 1.0),
            0.0,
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
