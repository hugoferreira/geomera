//! Scalar targets and coordinates implied by hard constraints.
use super::*;

pub(super) fn targets(sketch: &Sketch) -> Vec<Option<f64>> {
    let mut driven = vec![None; sketch.parameter_count()];
    for constraint in sketch.active_constraints().filter(|row| !row.soft) {
        match constraint.relation {
            Relation::Planar(Planar::Sweep(arc, angle)) => {
                driven[sketch.arc_offset(arc)] = Some(angle.to_radians());
            }
            Relation::Planar(Planar::CurveSweep(curve, angle)) => {
                if let Some(slot) = sketch.curves[curve].definition.sweep_slot() {
                    driven[sketch.curve_sweep_offset(slot)] = Some(angle.to_radians());
                }
            }
            Relation::Planar(Planar::CoordinateDifference(axis, first, second, value)) => {
                use planar::{Axis, PointRef};
                let target = match (first, second) {
                    (PointRef::Origin, other) => other.offset(sketch).map(|i| (i, value)),
                    (other, PointRef::Origin) => other.offset(sketch).map(|i| (i, -value)),
                    _ => None,
                };
                if let Some((offset, value)) = target {
                    driven[offset + usize::from(axis == Axis::Y)] = Some(value);
                }
            }
            _ => {}
        }
        for (circle, radius) in constraint.relation.radius_locks() {
            driven[sketch.circle_offset(circle) + 2] = Some(radius);
        }
        for (point, target) in constraint.relation.point_locks() {
            if let Some(offset) = point.offset(sketch) {
                driven[offset] = Some(target.x);
                driven[offset + 1] = Some(target.y);
            }
        }
    }
    driven
}

// A midpoint between known coordinates is itself directly driven.
pub(super) fn seed_midpoints(sketch: &Sketch, values: &mut [f64], known: &mut [bool]) {
    use planar::PointRef;
    for row in sketch.active_constraints().filter(|row| !row.soft) {
        let (point, a, b) = match row.relation {
            Relation::Midpoint(circle, a, b) => (
                PointRef::Center(circle),
                PointRef::Point(a),
                PointRef::Point(b),
            ),
            Relation::Planar(Planar::Midpoint(point, a, b)) => (point, a, b),
            _ => continue,
        };
        let Some(offset) = point.offset(sketch) else {
            continue;
        };
        for axis in 0..2 {
            if known[offset + axis] {
                continue;
            }
            let coordinate = |point: PointRef| match point.offset(sketch) {
                Some(index) => known[index + axis].then_some(values[index + axis]),
                None => Some(0.0),
            };
            if let Some((a, b)) = coordinate(a).zip(coordinate(b)) {
                values[offset + axis] = a.midpoint(b);
                known[offset + axis] = true;
            }
        }
    }
}
