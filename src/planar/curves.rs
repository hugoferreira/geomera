//! Intrinsic and relational constraints on parametric curves.
use super::*;
use crate::curve_geometry::{CurveDefinition, Ellipse, Hyperbola, Parabola, full_ellipse};
use std::f64::consts::TAU;

pub(crate) fn ellipse_tips(sketch: &Sketch, curve: usize) -> Option<[usize; 3]> {
    match sketch.curves[curve].definition {
        CurveDefinition::Ellipse {
            center,
            major,
            minor,
        } => Some([center, major, minor]),
        CurveDefinition::EllipseTrim { guide, .. } => ellipse_tips(sketch, guide),
        _ => None,
    }
}

pub(crate) fn solve_curve(
    sketch: &Sketch,
    index: usize,
    point: impl Fn(usize) -> Position,
    read: impl Fn(usize) -> f64,
) -> SolvedCurve {
    let curve = &sketch.curves[index];
    let shape = match curve.definition {
        CurveDefinition::Ellipse {
            center,
            major,
            minor,
        } => full_ellipse(Ellipse::from_tips(
            point(center),
            point(major),
            point(minor),
        )),
        CurveDefinition::EllipseTrim {
            guide,
            start,
            sweep_slot,
            ..
        } => {
            let [center, major, minor] = ellipse_tips(sketch, guide)
                .expect("full ellipse guide")
                .map(&point);
            let ellipse = Ellipse::from_tips(center, major, minor);
            ellipse.shape(
                ellipse.parameter(point(start)),
                read(sketch.curve_sweep_offset(sweep_slot)),
            )
        }
        CurveDefinition::Parabola {
            vertex,
            focus,
            start,
            end,
        } => {
            let conic = Parabola::from_focus(point(vertex), point(focus));
            conic.shape(conic.parameter(point(start)), conic.parameter(point(end)))
        }
        CurveDefinition::Hyperbola {
            center,
            vertex,
            conjugate,
            start,
            end,
        } => {
            let conic = Hyperbola::from_tips(point(center), point(vertex), point(conjugate));
            conic.shape(conic.parameter(point(start)), conic.parameter(point(end)))
        }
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
        let [center, major, minor] = ellipse_tips(sketch, index)
            .expect("ellipse trim")
            .map(position);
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
        let [center, major, minor] = ellipse_tips(self.sketch, index)
            .expect("ellipse receiver")
            .map(|index| self.point(PointRef::Point(index)));
        Ellipse::from_tips(center, major, minor)
    }

    fn curve_point(&self, index: usize) -> Position {
        self.point(PointRef::Point(index))
    }

    pub(super) fn parabola(&self, vertex: usize, focus: usize) -> Parabola {
        Parabola::from_focus(self.curve_point(vertex), self.curve_point(focus))
    }

    pub(super) fn hyperbola(&self, center: usize, vertex: usize, conjugate: usize) -> Hyperbola {
        Hyperbola::from_tips(
            self.curve_point(center),
            self.curve_point(vertex),
            self.curve_point(conjugate),
        )
    }

    pub(super) fn conic_size(&self, index: usize, size: ConicSize) -> f64 {
        match (self.sketch.curves[index].definition, size) {
            (CurveDefinition::Parabola { vertex, focus, .. }, ConicSize::Focal) => self
                .curve_point(focus)
                .minus(self.curve_point(vertex))
                .norm(),
            (CurveDefinition::Hyperbola { center, vertex, .. }, ConicSize::Transverse) => self
                .curve_point(vertex)
                .minus(self.curve_point(center))
                .norm(),
            (
                CurveDefinition::Hyperbola {
                    center, conjugate, ..
                },
                ConicSize::Conjugate,
            ) => self
                .curve_point(conjugate)
                .minus(self.curve_point(center))
                .norm(),
            _ => unreachable!("conic size receiver checked by parser"),
        }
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
            CurveDefinition::Parabola {
                vertex,
                focus,
                start,
                end,
            } => {
                let conic = self.parabola(vertex, focus);
                Residuals::equalities(ResidualValues::from_slice(&[
                    conic.residual(self.curve_point(start)),
                    conic.residual(self.curve_point(end)),
                ]))
            }
            CurveDefinition::Hyperbola {
                center,
                vertex,
                conjugate,
                start,
                end,
            } => {
                let conic = self.hyperbola(center, vertex, conjugate);
                let conjugate_tip = self.curve_point(conjugate).minus(conic.center);
                Residuals::equalities(ResidualValues::from_slice(&[
                    conic.transverse.unit().dot(conjugate_tip.unit()),
                    conic.residual(self.curve_point(start)),
                    conic.residual(self.curve_point(end)),
                ]))
            }
        }
    }

    pub(super) fn valid_curve(&self, index: usize) -> bool {
        let definition = self.sketch.curves[index].definition;
        let nonzero = |value: f64| value * self.scale > 1e-9;
        if let Some([start, end]) = definition.endpoints()
            && !nonzero(self.curve_point(end).minus(self.curve_point(start)).norm())
        {
            return false;
        }
        match definition {
            CurveDefinition::Ellipse { .. } | CurveDefinition::EllipseTrim { .. } => {
                let ellipse = self.ellipse(index);
                let (major, minor) = (ellipse.major.norm(), ellipse.minor.norm());
                let sweep = self.curve_sweep(index).abs();
                nonzero(major)
                    && nonzero(minor)
                    && minor <= major * (1.0 + 1e-9)
                    && (definition.endpoints().is_none() || (sweep > 0.0 && sweep < TAU))
            }
            CurveDefinition::Parabola {
                vertex,
                focus,
                start,
                end,
            } => {
                let conic = self.parabola(vertex, focus);
                let [a, b] = [start, end].map(|i| conic.at(conic.parameter(self.curve_point(i))));
                nonzero(conic.quadratic.norm()) && nonzero(b.minus(a).norm())
            }
            CurveDefinition::Hyperbola {
                center,
                vertex,
                conjugate,
                start,
                end,
            } => {
                let conic = self.hyperbola(center, vertex, conjugate);
                let [a, b] = [start, end].map(|i| conic.at(conic.parameter(self.curve_point(i))));
                nonzero(conic.transverse.norm())
                    && nonzero(conic.conjugate.norm())
                    && nonzero(b.minus(a).norm())
            }
        }
    }

    pub(super) fn curve_incidence(
        &self,
        point: Position,
        index: usize,
        bounded: bool,
    ) -> Residuals {
        let interval = |residual: f64, parameter: f64, a: f64, b: f64| {
            Residuals::equalities(ResidualValues::from_slice(&[residual])).with_bounds(
                bounded
                    .then_some([
                        (a.min(b) - parameter).max(0.0),
                        (parameter - a.max(b)).max(0.0),
                    ])
                    .into_iter()
                    .flatten(),
            )
        };
        match self.sketch.curves[index].definition {
            CurveDefinition::Parabola {
                vertex,
                focus,
                start,
                end,
            } => {
                let conic = self.parabola(vertex, focus);
                interval(
                    conic.residual(point),
                    conic.parameter(point),
                    conic.parameter(self.curve_point(start)),
                    conic.parameter(self.curve_point(end)),
                )
            }
            CurveDefinition::Hyperbola {
                center,
                vertex,
                conjugate,
                start,
                end,
            } => {
                let conic = self.hyperbola(center, vertex, conjugate);
                interval(
                    conic.residual(point),
                    conic.parameter(point),
                    conic.parameter(self.curve_point(start)),
                    conic.parameter(self.curve_point(end)),
                )
            }
            definition => {
                let ellipse = self.ellipse(index);
                let local = ellipse.local(point);
                let rows = Residuals::equalities(ResidualValues::from_slice(&[local.norm() - 1.0]));
                if bounded && let Some([start, _]) = definition.endpoints() {
                    let start = ellipse.local(self.curve_point(start));
                    rows.with_bounds([outside_sweep(start, local, self.curve_sweep(index))])
                } else {
                    rows
                }
            }
        }
    }

    pub(super) fn curve_tangent(&self, point: Position, index: usize) -> Position {
        match self.sketch.curves[index].definition {
            CurveDefinition::Parabola {
                vertex,
                focus,
                start,
                end,
            } => {
                let conic = self.parabola(vertex, focus);
                let direction = (conic.parameter(self.curve_point(end))
                    - conic.parameter(self.curve_point(start)))
                .signum();
                conic
                    .derivative(conic.parameter(point))
                    .unit()
                    .scaled(direction)
            }
            CurveDefinition::Hyperbola {
                center,
                vertex,
                conjugate,
                start,
                end,
            } => {
                let conic = self.hyperbola(center, vertex, conjugate);
                let direction = (conic.parameter(self.curve_point(end))
                    - conic.parameter(self.curve_point(start)))
                .signum();
                conic
                    .derivative(conic.parameter(point))
                    .unit()
                    .scaled(direction)
            }
            _ => {
                let ellipse = self.ellipse(index);
                ellipse
                    .derivative(ellipse.parameter(point))
                    .unit()
                    .scaled(self.curve_sweep(index).signum())
            }
        }
    }

    pub(super) fn conic_focus(&self, index: usize, first: bool) -> Position {
        let (center, axis, distance) = match self.sketch.curves[index].definition {
            CurveDefinition::Hyperbola {
                center,
                vertex,
                conjugate,
                ..
            } => {
                let conic = self.hyperbola(center, vertex, conjugate);
                (
                    conic.center,
                    conic.transverse,
                    conic.transverse.norm().hypot(conic.conjugate.norm()),
                )
            }
            _ => {
                let ellipse = self.ellipse(index);
                let a = ellipse.major.norm();
                let b = ellipse.minor.norm();
                (
                    ellipse.center,
                    ellipse.major,
                    ((a - b) * (a + b)).max(0.0).sqrt(),
                )
            }
        };
        let sign = if first { 1.0 } else { -1.0 };
        center.plus(axis.unit().scaled(sign * distance))
    }
}
