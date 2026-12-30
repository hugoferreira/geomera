//! Shared geometry visibility and extents for preview and drawing exports.

use crate::arc_geometry::{angle_travel, point_on_circle};
use crate::{Bounds, Geometry, Position, SolvedArc, SolvedCurve};
use std::f64::consts::FRAC_PI_2;

pub fn view_bounds(geometry: &Geometry) -> Bounds {
    let mut bounds = Bounds {
        min: Position::new(f64::INFINITY, f64::INFINITY),
        max: Position::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
    };
    let mut include = |point: Position| {
        bounds.min.x = bounds.min.x.min(point.x);
        bounds.min.y = bounds.min.y.min(point.y);
        bounds.max.x = bounds.max.x.max(point.x);
        bounds.max.y = bounds.max.y.max(point.y);
    };
    // Visible endpoints are included again by their strokes. Including them
    // here avoids checking each point's connectivity just to find the bounds.
    for point in geometry
        .points
        .iter()
        .filter(|point| geometry.render.construction || !point.construction)
    {
        include(point.position);
    }
    for line in geometry
        .lines
        .iter()
        .filter(|line| geometry.render.construction || !line.construction)
    {
        include(geometry.points[line.start].position);
        include(geometry.points[line.end].position);
    }
    for circle in geometry
        .circles
        .iter()
        .filter(|circle| geometry.render.construction || !circle.construction)
    {
        include(Position::new(
            circle.center.x - circle.radius,
            circle.center.y - circle.radius,
        ));
        include(Position::new(
            circle.center.x + circle.radius,
            circle.center.y + circle.radius,
        ));
    }
    for arc in visible_arcs(geometry) {
        let start_angle = arc.start_angle(geometry);
        include(geometry.points[arc.start].position);
        include(geometry.points[arc.end].position);
        let center = geometry.points[arc.center].position;
        for quadrant in 0..4 {
            let angle = f64::from(quadrant) * FRAC_PI_2;
            if angle_travel(start_angle, arc.sweep, angle) <= arc.sweep.abs() {
                include(point_on_circle(center, arc.radius, angle));
            }
        }
    }
    for curve in visible_curves(geometry) {
        let Bounds { min, max } = curve.bounds();
        include(min);
        include(max);
    }
    for ([start, end], _) in crate::drafting::strokes(geometry) {
        include(start);
        include(end);
    }
    for ([start, end], _, _) in crate::drafting::cutting_spans(geometry) {
        include(start);
        include(end);
    }
    if !bounds.min.x.is_finite() {
        return Bounds {
            min: Position::new(-1.0, -1.0),
            max: Position::new(1.0, 1.0),
        };
    }
    bounds
}

pub fn visible_isolated_point(geometry: &Geometry, index: usize) -> bool {
    let point = &geometry.points[index];
    (geometry.render.construction || !point.construction)
        && !geometry.lines.iter().any(|line| {
            (geometry.render.construction || !line.construction)
                && (line.start == index || line.end == index)
        })
        && !visible_arcs(geometry).any(|arc| arc.start == index || arc.end == index)
        && !visible_curves(geometry)
            .filter_map(|curve| curve.endpoints)
            .any(|endpoints| endpoints.contains(&index))
}

/// Whether each declared point is visible and has no visible stroke endpoint.
pub fn isolated_point_mask(geometry: &Geometry) -> Vec<bool> {
    let construction = geometry.render.construction;
    let mut isolated: Vec<_> = geometry
        .points
        .iter()
        .map(|point| construction || !point.construction)
        .collect();
    let endpoints = geometry
        .lines
        .iter()
        .filter(|line| construction || !line.construction)
        .map(|line| [line.start, line.end])
        .chain(visible_arcs(geometry).map(|arc| [arc.start, arc.end]))
        .chain(visible_curves(geometry).filter_map(|curve| curve.endpoints));
    for [start, end] in endpoints {
        isolated[start] = false;
        isolated[end] = false;
    }
    isolated
}

pub(crate) fn visible_arcs(geometry: &Geometry) -> impl Iterator<Item = &SolvedArc> {
    geometry
        .arcs
        .iter()
        .filter(|arc| geometry.render.construction || !arc.construction)
}

pub(crate) fn visible_curves(geometry: &Geometry) -> impl Iterator<Item = &SolvedCurve> {
    geometry
        .curves
        .iter()
        .filter(|curve| geometry.render.construction || !curve.construction)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_visibility_matches_individual_points_with_construction_on_and_off() {
        let sketch = crate::parse(include_str!("../examples/rounded-slot.geom")).unwrap();
        let mut geometry = crate::solve(&sketch).geometry.unwrap();
        geometry.arcs[0].construction = true;
        geometry.lines[0].construction = true;
        geometry.points[0].construction = true;
        let arc_center = geometry.arcs[0].center;
        for construction in [false, true] {
            geometry.render.construction = construction;
            let expected: Vec<_> = (0..geometry.points.len())
                .map(|index| visible_isolated_point(&geometry, index))
                .collect();
            let actual = isolated_point_mask(&geometry);
            assert_eq!(actual, expected);
            assert_eq!(actual[arc_center], construction);
        }
    }
}
