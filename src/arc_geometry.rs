use super::{Geometry, Position, SolvedArc};
use std::f64::consts::{PI, TAU};

impl SolvedArc {
    /// Start bearing in radians, measured counterclockwise from the positive X axis.
    pub fn start_angle(&self, geometry: &Geometry) -> f64 {
        let radial = geometry.points[self.start]
            .position
            .minus(geometry.points[self.center].position);
        radial.y.atan2(radial.x)
    }

    /// Position at a fraction of the signed sweep, from zero at the start to one at the end.
    pub fn point_at(&self, geometry: &Geometry, fraction: f64) -> Position {
        point_on_circle(
            geometry.points[self.center].position,
            self.radius,
            self.start_angle(geometry) + self.sweep * fraction,
        )
    }
}

pub(crate) fn point_on_circle(center: Position, radius: f64, angle: f64) -> Position {
    let (y, x) = angle.sin_cos();
    Position::new(center.x + radius * x, center.y + radius * y)
}

pub(crate) fn angle_travel(start: f64, sweep: f64, angle: f64) -> f64 {
    ((angle - start) * sweep.signum()).rem_euclid(TAU)
}

/// Angular distance past the nearest end of a bounded sweep, or zero inside it.
pub(crate) fn outside_sweep(from: Position, radial: Position, sweep: f64) -> f64 {
    let phase = (sweep.signum() * from.angle_to(radial)).rem_euclid(TAU);
    (phase - sweep.abs()).min(TAU - phase).max(0.0)
}

pub(crate) fn directed_tangent(radial: Position, direction: f64) -> Position {
    let radial = radial.unit();
    Position::new(-radial.y, radial.x).scaled(direction)
}

pub(crate) fn shortest_turn(cosine: f64, sine: f64) -> f64 {
    if sine.abs() < 1e-9 {
        if cosine < 0.0 { -PI } else { 0.0 }
    } else {
        sine.atan2(cosine)
    }
}
