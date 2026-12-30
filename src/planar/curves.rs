//! Intrinsic and relational constraints on parametric curves.
use super::*;
use crate::curve_geometry::{CurveDefinition, Ellipse, full_ellipse};
use std::f64::consts::TAU;

pub(crate) fn ellipse_tips(sketch: &Sketch, curve: usize) -> [usize; 3] {
    match sketch.curves[curve].definition {
        CurveDefinition::Ellipse {
            center,
            major,
            minor,
        } => [center, major, minor],
        CurveDefinition::EllipseTrim { guide, .. } => ellipse_tips(sketch, guide),
    }
}

pub(crate) fn solve_curve(
    sketch: &Sketch,
    index: usize,
    point: impl Fn(usize) -> Position,
    read: impl Fn(usize) -> f64,
) -> SolvedCurve {
    let [center, major, minor] = ellipse_tips(sketch, index).map(&point);
    let ellipse = Ellipse::from_tips(center, major, minor);
    let curve = &sketch.curves[index];
    let shape = match curve.definition {
        CurveDefinition::Ellipse { .. } => full_ellipse(ellipse),
        CurveDefinition::EllipseTrim {
            start, sweep_slot, ..
        } => ellipse.shape(
            ellipse.parameter(point(start)),
            read(sketch.curve_sweep_offset(sweep_slot)),
        ),
    };
    SolvedCurve {
        name: curve.declaration.name.clone(),
        construction: curve.declaration.construction,
        endpoints: curve.definition.endpoints(),
        shape,
    }
}

pub(crate) fn seed_trims(sketch: &Sketch, x: &mut Vec<f64>, attempt: usize) {
    let position = |index: usize| Position::new(x[2 * index], x[2 * index + 1]);
    let mut sweeps = vec![0.0; sketch.curve_sweeps];
    for (index, curve) in sketch.curves.iter().enumerate() {
        let CurveDefinition::EllipseTrim {
            start,
            end,
            sweep_slot,
            ..
        } = curve.definition
        else {
            continue;
        };
        let [center, major, minor] = ellipse_tips(sketch, index).map(position);
        let ellipse = Ellipse::from_tips(center, major, minor);
        let delta =
            (ellipse.parameter(position(end)) - ellipse.parameter(position(start))).rem_euclid(TAU);
        let delta = if delta < 1e-12 { TAU / 4.0 } else { delta };
        sweeps[sweep_slot] = if attempt & (1 << (sweep_slot % 3)) == 0 {
            delta
        } else {
            delta - TAU
        };
    }
    for constraint in sketch.active_constraints() {
        if let Relation::Planar(Planar::CurveSweep(index, degrees)) = constraint.relation
            && (!constraint.soft || attempt > 0)
            && let Some(slot) = sketch.curves[index].definition.sweep_slot()
        {
            sweeps[slot] = degrees.to_radians();
        }
    }
    x.extend(sweeps);
}

impl Evaluation<'_> {
    pub(super) fn ellipse(&self, index: usize) -> Ellipse {
        let [center, major, minor] =
            ellipse_tips(self.sketch, index).map(|index| self.point(PointRef::Point(index)));
        Ellipse::from_tips(center, major, minor)
    }

    pub(super) fn curve_sweep(&self, index: usize) -> f64 {
        self.sketch.curves[index]
            .definition
            .sweep_slot()
            .map_or(TAU, |slot| {
                (self.read)(self.sketch.curve_sweep_offset(slot))
            })
    }

    pub(super) fn intrinsic_curve(&self, index: usize) -> Residuals {
        match self.sketch.curves[index].definition {
            CurveDefinition::Ellipse {
                center,
                major,
                minor,
            } => {
                let [center, major, minor] =
                    [center, major, minor].map(|i| self.point(PointRef::Point(i)));
                let a = major.minus(center);
                let b = minor.minus(center);
                let (major, minor) = (a.norm(), b.norm());
                let maximum = major.max(minor);
                let order = if maximum > 0.0 {
                    (major - minor) / maximum
                } else {
                    0.0
                };
                Residuals::equalities(ResidualValues::from_slice(&[a.unit().dot(b.unit())]))
                    .with_bounds([order.min(0.0)])
            }
            CurveDefinition::EllipseTrim { start, end, .. } => {
                let ellipse = self.ellipse(index);
                let a = ellipse.local(self.point(PointRef::Point(start)));
                let b = ellipse.local(self.point(PointRef::Point(end)));
                let sweep = self.curve_sweep(index);
                let delta = b.minus(a.rotated(sweep));
                Residuals::equalities(ResidualValues::from_slice(&[
                    a.norm() - 1.0,
                    delta.x,
                    delta.y,
                ]))
            }
        }
    }

    pub(super) fn valid_curve(&self, index: usize) -> bool {
        let definition = self.sketch.curves[index].definition;
        let ellipse = self.ellipse(index);
        let (major, minor) = (ellipse.major.norm(), ellipse.minor.norm());
        if major * self.scale <= 1e-9 || minor * self.scale <= 1e-9 || minor > major * (1.0 + 1e-9)
        {
            return false;
        }
        definition.endpoints().is_none_or(|ends| {
            let sweep = self.curve_sweep(index).abs();
            let [start, end] = ends.map(|i| self.point(PointRef::Point(i)));
            sweep > 0.0 && sweep < TAU && end.minus(start).norm() * self.scale > 1e-9
        })
    }

    pub(super) fn curve_incidence(
        &self,
        point: Position,
        index: usize,
        bounded: bool,
    ) -> Residuals {
        let ellipse = self.ellipse(index);
        let local = ellipse.local(point);
        let rows = Residuals::equalities(ResidualValues::from_slice(&[local.norm() - 1.0]));
        if bounded && let Some([start, _]) = self.sketch.curves[index].definition.endpoints() {
            let start = ellipse.local(self.point(PointRef::Point(start)));
            let sweep = self.curve_sweep(index);
            let violation = outside_sweep(start, local, sweep);
            rows.with_bounds([violation])
        } else {
            rows
        }
    }

    pub(super) fn curve_tangent(&self, point: Position, index: usize) -> Position {
        let ellipse = self.ellipse(index);
        ellipse
            .derivative(ellipse.parameter(point))
            .unit()
            .scaled(self.curve_sweep(index).signum())
    }
}
