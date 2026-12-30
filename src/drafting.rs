//! Drawing-only strokes anchored to solved sketch features.

use crate::planar::{Measurements, PointRef};
use crate::{Geometry, Position, SourceEntity};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DraftingAnnotation {
    /// One-based source line of the render row.
    pub source_line: usize,
    #[serde(flatten)]
    pub(crate) feature: DraftingFeature,
    #[serde(skip)]
    pub(crate) coincident: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(crate) enum DraftingFeature {
    Centerline(PointRef, PointRef),
    CircleCenter(usize),
    ArcCenter(usize),
    Cutline {
        label: String,
        start: PointRef,
        end: PointRef,
        side: CutSide,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CutSide {
    Left,
    Right,
}

impl DraftingAnnotation {
    pub fn centered_entity(&self) -> Option<SourceEntity> {
        match self.feature {
            DraftingFeature::CircleCenter(index) => Some(SourceEntity::Circle(index)),
            DraftingFeature::ArcCenter(index) => Some(SourceEntity::Arc(index)),
            DraftingFeature::Centerline(..) | DraftingFeature::Cutline { .. } => None,
        }
    }
}

pub(crate) fn strokes(geometry: &Geometry) -> impl Iterator<Item = ([Position; 2], bool)> {
    geometry
        .drafting_annotations
        .iter()
        .flat_map(|annotation| {
            if let DraftingFeature::Centerline(a, b) = annotation.feature {
                if annotation.coincident {
                    return [None; 2];
                }
                let mut segment = [geometry.point(a), geometry.point(b)];
                segment.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
                return [(segment[0] != segment[1]).then_some((segment, true)), None];
            }
            let (center, radius) = match annotation.feature {
                DraftingFeature::CircleCenter(index) => {
                    let circle = &geometry.circles[index];
                    (circle.center, circle.radius)
                }
                DraftingFeature::ArcCenter(index) => {
                    let arc = &geometry.arcs[index];
                    (geometry.points[arc.center].position, arc.radius)
                }
                DraftingFeature::Centerline(..) => unreachable!(),
                DraftingFeature::Cutline { .. } => return [None; 2],
            };
            let arm = radius * 0.2;
            [Position::new(arm, 0.0), Position::new(0.0, arm)]
                .map(|offset| Some(([center.minus(offset), center.plus(offset)], false)))
        })
        .flatten()
}

/// Expand the long–short pattern with a target period in sketch units.
/// Start and end with a long stroke. The segment budget is independent of zoom.
pub fn drafting_segments(geometry: &Geometry, period: f64) -> Vec<[Position; 2]> {
    if !period.is_finite() || period <= 0.0 {
        return Vec::new();
    }
    let mut segments = Vec::new();
    for ([a, b], centerline) in strokes(geometry) {
        if !centerline {
            segments.push([a, b]);
            continue;
        }
        append_pattern(&mut segments, [a, b], period);
    }
    segments
}

fn append_pattern(segments: &mut Vec<[Position; 2]>, [a, b]: [Position; 2], period: f64) {
    let run = b.minus(a);
    let ideal = run.norm() / period;
    // An even number of periods gives the center a full long dash.
    let cycles = if ideal < 1.5 {
        1
    } else {
        2 * (ideal / 2.0).round().clamp(1.0, 16.0) as u32
    };
    let point = |phase: f64| a.plus(run.scaled(phase / f64::from(cycles)));
    segments.push([a, point(0.23)]);
    for index in 0..cycles {
        let phase = f64::from(index);
        segments.push([point(phase + 0.43), point(phase + 0.57)]);
        segments.push([
            point(phase + 0.77),
            if index + 1 == cycles {
                b
            } else {
                point(phase + 1.23)
            },
        ]);
    }
}

pub(crate) fn cutting_spans(
    geometry: &Geometry,
) -> impl Iterator<Item = ([Position; 2], &str, CutSide)> {
    geometry
        .drafting_annotations
        .iter()
        .filter_map(|annotation| {
            let DraftingFeature::Cutline {
                ref label,
                start,
                end,
                side,
            } = annotation.feature
            else {
                return None;
            };
            let points = [geometry.point(start), geometry.point(end)];
            (!annotation.coincident && points[0] != points[1]).then_some((
                points,
                label.as_str(),
                side,
            ))
        })
}

/// A cutting-plane stroke with two viewing arrows and matching labels.
pub struct CuttingPlaneDrawing<'a> {
    pub strokes: Vec<[Position; 2]>,
    pub label: &'a str,
    pub label_positions: [Position; 2],
    pub label_bounds: [crate::Bounds; 2],
}

pub fn cutting_plane_drawings(
    geometry: &Geometry,
    height: f64,
    measure: impl Fn(&str) -> (f64, f64),
) -> impl Iterator<Item = CuttingPlaneDrawing<'_>> {
    cutting_spans(geometry)
        .filter(move |_| height.is_finite() && height > 0.0)
        .map(move |(points, label, side)| {
            let axis = points[1].minus(points[0]).unit();
            let left = Position::new(-axis.y, axis.x);
            let direction = match side {
                CutSide::Left => left,
                CutSide::Right => left.scaled(-1.0),
            };
            let size = measure(label);
            let half = Position::new(size.0 * 0.5, size.1 * 0.5);
            let clearance = direction.x.abs() * half.x + direction.y.abs() * half.y + 0.25 * height;
            let tail_offset = direction.scaled(-1.5 * height);
            let label_span = axis.x.abs() * size.0 + axis.y.abs() * size.1;
            let separation =
                0.5 * (label_span + 0.25 * height - points[1].minus(points[0]).norm()).max(0.0);
            let mut strokes = Vec::new();
            append_pattern(&mut strokes, points, 3.2 * height);
            let label_positions = std::array::from_fn(|index| {
                let tip = points[index];
                let tail = tip.plus(tail_offset);
                let head = tip.minus(direction.scaled(0.55 * height));
                let wing = axis.scaled(0.25 * height);
                strokes.extend([[tail, tip], [tip, head.plus(wing)], [tip, head.minus(wing)]]);
                let outward = if index == 0 { -separation } else { separation };
                tail.minus(direction.scaled(clearance))
                    .plus(axis.scaled(outward))
            });
            let label_bounds = label_positions.map(|center| crate::Bounds {
                min: center.minus(half),
                max: center.plus(half),
            });
            CuttingPlaneDrawing {
                strokes,
                label,
                label_positions,
                label_bounds,
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, parse_with_source_map, solve, view_bounds};

    #[test]
    fn cutting_plane_direction_survives_reversing_the_span_and_side() {
        let source = "sketch section
    construction point Bottom, Top, left
    constrain
        Bottom = (0, -10)
        Top = (0, 10)
        left = (5, 5)
    render
        cutline left Bottom Top left
";
        let (sketch, map) = parse_with_source_map(source).unwrap();
        assert!(map.entity_at(7, 17).is_none());
        assert!(map.entity_at(7, 25).is_some());
        assert!(map.entity_at(7, 34).is_none());
        let geometry = solve(&sketch).geometry.unwrap();
        let reverse = source.replace("Bottom Top left", "Top Bottom right");
        let reverse = solve(&parse(&reverse).unwrap()).geometry.unwrap();
        let a = cutting_plane_drawings(&geometry, 1.0, |_| (1.0, 1.0))
            .next()
            .unwrap();
        let b = cutting_plane_drawings(&reverse, 1.0, |_| (1.0, 1.0))
            .next()
            .unwrap();
        assert_eq!(a.label, "left");
        assert_eq!(
            a.label_positions,
            [b.label_positions[1], b.label_positions[0]]
        );
        assert!(a.label_positions.iter().all(|point| point.x > 0.0));
        assert!(crate::render_svg(&geometry).contains("class=\"cutting-planes\""));
        assert!(crate::render_dxf(&geometry).contains("\n8\nCUTTING_PLANES\n"));
    }

    #[test]
    fn drafting_operands_resolve_forward_and_leave_solving_unchanged() {
        let source = "sketch drafting
    render
        centerline origin centermark.center
        centermark centermark
        centermark Cap
    construction circle centermark
    construction point A, B, O
    construction arc Cap = A -- B around O
    constrain
        centermark = (10, 0) radius 5
        Cap = (2, 0) -- (0, 2) around (0, 0)
";
        let (sketch, source_map) = parse_with_source_map(source).unwrap();
        assert_eq!(source_map.entity_at(2, 29), Some(SourceEntity::Circle(0)));
        let baseline = source.replace(
            "    render\n        centerline origin centermark.center\n        centermark centermark\n        centermark Cap\n",
            "",
        );
        let plain = solve(&parse(&baseline).unwrap());
        let marked = solve(&sketch);
        assert_eq!(marked.status, plain.status);
        assert_eq!(marked.degrees_of_freedom, plain.degrees_of_freedom);
        assert_eq!(marked.alternatives.len(), plain.alternatives.len());
        let geometry = marked.geometry.unwrap();
        assert_eq!(
            geometry.profiles.len(),
            plain.geometry.unwrap().profiles.len()
        );
        assert!(!geometry.render.construction);
        assert_eq!(drafting_segments(&geometry, 8.0).len(), 7);
        assert!(view_bounds(&geometry).max.x >= 11.0);
    }

    #[test]
    fn centerline_pattern_is_reversal_invariant_and_bounded() {
        let source = "sketch draft
    point B
    constrain
        B = (100, 0)
    render
        centerline origin B
";
        let forward = solve(&parse(source).unwrap()).geometry.unwrap();
        let reverse = solve(&parse(&source.replace("origin B", "B origin")).unwrap())
            .geometry
            .unwrap();
        assert_eq!(
            drafting_segments(&forward, 8.0),
            drafting_segments(&reverse, 8.0)
        );
        assert_eq!(drafting_segments(&forward, 0.001).len(), 65);
        let closed = solve(&parse(&source.replace("(100, 0)", "origin")).unwrap())
            .geometry
            .unwrap();
        assert!(drafting_segments(&closed, 8.0).is_empty());
    }

    #[test]
    fn rejects_lines_as_center_mark_operands() {
        let error = parse("sketch mark\n    point A, B\n    line Edge = A -- B\n    render\n        centermark Edge\n").unwrap_err();
        assert_eq!(error.line, Some(5));
    }

    #[test]
    fn coincident_vertices_do_not_leave_centerline_fragments() {
        let source = "sketch drafting
    point A, B
    circle H
    constrain
        A = (4, 5)
        B = A
        H.center = A
        H.radius = 5
    render
        centerline A B
        centerline A H.center
";
        let geometry = solve(&parse(source).unwrap()).geometry.unwrap();
        assert!(drafting_segments(&geometry, 8.0).is_empty());
    }

    #[test]
    fn fixed_dimension_labels_stay_clear_of_centerlines() {
        let source = "sketch clearance
    point A, B
    construction point C, D
    line Edge = A -- B
    constrain
        Edge = (0, 0) -- (100, 0)
        C = (0, 10)
        D = (100, 10)
    render
        centerline C D
        dimension length Edge above 10
";
        let geometry = solve(&parse(source).unwrap()).geometry.unwrap();
        let drawings = crate::dimension_drawings(&geometry, 0.25, |_| (3.0, 0.25));
        assert_eq!(drawings[0].anchor.y, 10.0);
        assert!(drawings[0].anchor.x < 0.0 || drawings[0].anchor.x > 100.0);
    }
}
