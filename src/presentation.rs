//! Shared geometry visibility and extents for preview and drawing exports.

use crate::arc_geometry::{angle_travel, point_on_circle};
use crate::{Bounds, Geometry, Position, SolvedArc};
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
    for (index, point) in geometry.points.iter().enumerate() {
        if visible_isolated_point(geometry, index) {
            include(point.position);
        }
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
}

pub(crate) fn visible_arcs(geometry: &Geometry) -> impl Iterator<Item = &SolvedArc> {
    geometry
        .arcs
        .iter()
        .filter(|arc| geometry.render.construction || !arc.construction)
}
