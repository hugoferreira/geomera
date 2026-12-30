//! Drawing-only strokes anchored to solved sketch features.

use crate::planar::{Measurements, PointRef};
use crate::{Geometry, Position, SourceEntity};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DraftingAnnotation {
    /// One-based source line of the render row.
    pub source_line: usize,
    #[serde(flatten)]
    pub(crate) feature: DraftingFeature,
    #[serde(skip)]
    pub(crate) coincident: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(crate) enum DraftingFeature {
    Centerline(PointRef, PointRef),
    CircleCenter(usize),
    ArcCenter(usize),
}

impl DraftingAnnotation {
    pub fn centered_entity(self) -> Option<SourceEntity> {
        match self.feature {
            DraftingFeature::CircleCenter(index) => Some(SourceEntity::Circle(index)),
            DraftingFeature::ArcCenter(index) => Some(SourceEntity::Arc(index)),
            DraftingFeature::Centerline(..) => None,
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
    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, parse_with_source_map, solve, view_bounds};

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
