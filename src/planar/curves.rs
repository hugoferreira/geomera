//! Intrinsic and relational constraints on parametric curves.
use super::*;
use crate::curve_geometry::{
    CurveDefinition, Ellipse, Hyperbola, MAX_SKETCH_SPLINE_DEGREE, Parabola, Spline, full_ellipse,
};
use smallvec::SmallVec;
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

/// Include the geometry read by validity checks as well as equality rows.
pub(crate) fn parameters(sketch: &Sketch, index: usize) -> Vec<usize> {
    let definition = &sketch.curves[index].definition;
    let mut points = match *definition {
        CurveDefinition::Ellipse {
            center,
            major,
            minor,
        } => vec![center, major, minor],
        CurveDefinition::EllipseTrim {
            guide, start, end, ..
        } => {
            let [center, major, minor] = ellipse_tips(sketch, guide).expect("ellipse trim");
            vec![center, major, minor, start, end]
        }
        CurveDefinition::Parabola {
            vertex,
            focus,
            start,
            end,
        } => vec![vertex, focus, start, end],
        CurveDefinition::Hyperbola {
            center,
            vertex,
            conjugate,
            start,
            end,
        } => {
            vec![center, vertex, conjugate, start, end]
        }
        CurveDefinition::Spline { ref controls, .. } => controls.clone(),
        CurveDefinition::SplineTrim { start, end, .. } => {
            let mut points = spline_source(sketch, index).controls.to_vec();
            points.extend([start, end]);
            points
        }
    };
    points.sort_unstable();
    points.dedup();
    points
        .into_iter()
        .flat_map(|point| [2 * point, 2 * point + 1])
        .chain(
            definition
                .sweep_slot()
                .map(|slot| sketch.curve_sweep_offset(slot)),
        )
        .collect()
}

pub(super) struct SplineSource<'a> {
    degree: usize,
    pub(super) controls: &'a [usize],
    weights: &'a [f64],
    pub(super) knots: &'a [f64],
}

pub(super) fn spline_source(sketch: &Sketch, curve: usize) -> SplineSource<'_> {
    let definition = &sketch.curves[curve].definition;
    let definition = if let CurveDefinition::SplineTrim { guide, .. } = *definition {
        &sketch.curves[guide].definition
    } else {
        definition
    };
    match definition {
        CurveDefinition::Spline {
            degree,
            controls,
            weights,
            knots,
        } => SplineSource {
            degree: *degree,
            controls,
            weights,
            knots,
        },
        _ => unreachable!("expected a spline"),
    }
}

impl SplineSource<'_> {
    fn with_controls<'a>(&'a self, controls: &'a [Position]) -> Spline<'a> {
        Spline {
            degree: self.degree,
            controls,
            weights: self.weights,
            knots: self.knots,
        }
    }
}

pub(crate) fn spline_domain(sketch: &Sketch, index: usize) -> [f64; 2] {
    let source = spline_source(sketch, index);
    [
        source.knots[source.degree],
        source.knots[source.controls.len()],
    ]
}

fn spline_interval(
    definition: &CurveDefinition,
    spline: &Spline<'_>,
    point: impl Fn(usize) -> Position,
) -> Option<[f64; 2]> {
    let domain = spline.domain();
    if let CurveDefinition::SplineTrim { start, end, .. } = *definition {
        let parameter = |index| {
            let (t, ambiguous) = spline.nearest(point(index), domain)?;
            (!ambiguous).then_some(t)
        };
        Some([parameter(start)?, parameter(end)?])
    } else {
        Some(domain)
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
        CurveDefinition::Spline { .. } | CurveDefinition::SplineTrim { .. } => {
            let source = spline_source(sketch, index);
            let controls: Vec<_> = source.controls.iter().copied().map(&point).collect();
            let spline = source.with_controls(&controls);
            let [start, end] = spline_interval(&curve.definition, &spline, &point)
                .unwrap_or_else(|| spline.domain());
            CurveShape::Spline {
                degree: source.degree,
                controls,
                weights: source.weights.to_vec(),
                knots: source.knots.to_vec(),
                start,
                end,
            }
        }
    };
    SolvedCurve {
        name: curve.declaration.name.clone(),
        construction: curve.declaration.construction,
        endpoints: curve
            .definition
            .endpoints()
            .filter(|[start, end]| start != end),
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

/// Both trim endpoints already have hard incidence at authored parameters.
pub(crate) fn trim_has_explicit_endpoints(sketch: &Sketch, index: usize) -> bool {
    let CurveDefinition::SplineTrim { guide, start, end } = sketch.curves[index].definition else {
        return false;
    };
    [start, end].iter().all(|&endpoint| {
        sketch.active_constraints().any(|row| {
            !row.soft
                && matches!(
                    row.relation,
                    Relation::Planar(Planar::SplineAt(PointRef::Point(point), curve, _, _))
                        if point == endpoint && curve == guide
                )
        })
    })
}

/// Substitute explicit incidence on a fully known spline before refining.
pub(crate) fn seed_spline_points(
    sketch: &Sketch,
    values: &mut [f64],
    known: &mut [bool],
    affected: &[bool],
) {
    for constraint in sketch.active_constraints().filter(|row| !row.soft) {
        let Relation::Planar(Planar::SplineAt(PointRef::Point(point), curve, t, _)) =
            constraint.relation
        else {
            continue;
        };
        let offset = 2 * point;
        if !affected[offset]
            || !matches!(
                sketch.curves[curve].definition,
                CurveDefinition::Spline { .. }
            )
        {
            continue;
        }
        let source = spline_source(sketch, curve);
        if !source
            .controls
            .iter()
            .all(|&point| known[2 * point] && known[2 * point + 1])
        {
            continue;
        }
        let controls: SmallVec<[Position; 8]> = source
            .controls
            .iter()
            .map(|&point| Position::new(values[2 * point], values[2 * point + 1]))
            .collect();
        let target = source.with_controls(&controls).point(t);
        for (index, value) in [target.x, target.y].into_iter().enumerate() {
            let index = offset + index;
            if !known[index] {
                known[index] = true;
                values[index] = value;
            }
        }
    }
}

impl<R: ParameterValues> Evaluation<'_, R> {
    pub(super) fn ellipse(&self, index: usize) -> Ellipse {
        let [center, major, minor] = ellipse_tips(self.sketch, index)
            .expect("ellipse receiver")
            .map(|index| self.point(PointRef::Point(index)));
        Ellipse::from_tips(center, major, minor)
    }

    fn with_spline<T>(&self, index: usize, use_spline: impl FnOnce(Spline<'_>) -> T) -> T {
        let source = spline_source(self.sketch, index);
        let points: SmallVec<[Position; MAX_SKETCH_SPLINE_DEGREE + 1]> = source
            .controls
            .iter()
            .map(|&i| self.curve_point(i))
            .collect();
        use_spline(source.with_controls(&points))
    }

    fn spline_interval(&self, index: usize, spline: &Spline<'_>) -> Option<[f64; 2]> {
        spline_interval(&self.sketch.curves[index].definition, spline, |i| {
            self.curve_point(i)
        })
    }

    pub(crate) fn spline_trim_failure(&self, index: usize) -> Option<&'static str> {
        let CurveDefinition::SplineTrim { start, end, .. } = self.sketch.curves[index].definition
        else {
            return None;
        };
        self.with_spline(index, |spline| {
            [start, end]
                .into_iter()
                .any(|point| {
                    spline
                        .nearest(self.curve_point(point), spline.domain())
                        .is_some_and(|(_, ambiguous)| ambiguous)
                })
                .then_some("spline trim endpoint matches more than one parameter on the guide")
        })
    }

    pub(super) fn spline_incidence_at(
        &self,
        point: Position,
        index: usize,
        parameter: f64,
        bounded: bool,
    ) -> Residuals {
        self.with_spline(index, |spline| {
            let delta = point.minus(spline.point(parameter));
            let rows = Residuals::equalities(ResidualValues::from_slice(&[delta.x, delta.y]));
            if bounded {
                let [lo, hi] = spline.domain();
                let bounds = self
                    .spline_interval(index, &spline)
                    .map_or([1.0; 2], |[a, b]| {
                        [
                            ((a.min(b) - parameter) / (hi - lo)).max(0.0),
                            ((parameter - a.max(b)) / (hi - lo)).max(0.0),
                        ]
                    });
                rows.with_bounds(bounds)
            } else {
                rows
            }
        })
    }

    fn spline_endpoint_derivatives(
        &self,
        index: usize,
        first: bool,
    ) -> Option<(Position, Position)> {
        self.with_spline(index, |spline| {
            let [start, end] = self.spline_interval(index, &spline)?;
            let direction = (end - start).signum();
            let (first_derivative, second) =
                spline.derivatives(if first { start } else { end }, first == (end > start));
            let domain = spline.domain();
            let normalized_speed = first_derivative.norm() * (domain[1] - domain[0]) * self.scale;
            if !normalized_speed.is_finite() || normalized_speed <= 1e-9 {
                return None;
            }
            Some((first_derivative.scaled(direction), second))
        })
    }

    pub(super) fn can_smooth(&self, first: usize, second: usize) -> bool {
        self.spline_endpoint_derivatives(first, false).is_some()
            && self.spline_endpoint_derivatives(second, true).is_some()
    }

    pub(super) fn smooth_splines(
        &self,
        first: usize,
        second: usize,
        continuity: SplineContinuity,
    ) -> Residuals {
        let [_, end] = self.sketch.curves[first].definition.endpoints().unwrap();
        let [start, _] = self.sketch.curves[second].definition.endpoints().unwrap();
        let delta = self.curve_point(end).minus(self.curve_point(start));
        let mut equalities = ResidualValues::from_slice(&[delta.x, delta.y]);
        let derivatives = self
            .spline_endpoint_derivatives(first, false)
            .zip(self.spline_endpoint_derivatives(second, true));
        let Some(((a, a_second), (b, b_second))) = derivatives else {
            // Keep the row layout stable as finite differences cross a stationary endpoint.
            equalities.push(0.0);
            if continuity != SplineContinuity::Tangent {
                equalities.push(0.0);
            }
            return Residuals::equalities(equalities).with_bounds([1.0]);
        };
        let speed = a.norm().max(b.norm()).max(f64::MIN_POSITIVE);
        let forward = a.unit().dot(b.unit());
        let difference = a.minus(b).scaled(speed.recip());
        match continuity {
            SplineContinuity::Derivative => equalities.extend([difference.x, difference.y]),
            SplineContinuity::Tangent | SplineContinuity::Curvature => {
                equalities.push(a.unit().cross(b.unit()));
                if continuity == SplineContinuity::Curvature {
                    let curvature = |v: Position, acceleration: Position| {
                        let speed = v.norm();
                        if speed > 0.0 {
                            v.unit().cross(acceleration) / (speed * speed)
                        } else {
                            0.0
                        }
                    };
                    let (a, b) = (curvature(a, a_second), curvature(b, b_second));
                    equalities.push((a - b) / a.abs().max(b.abs()).max(1.0));
                }
            }
        }
        Residuals::equalities(equalities).with_bounds([(-forward).max(0.0)])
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
        match (&self.sketch.curves[index].definition, size) {
            (CurveDefinition::Parabola { vertex, focus, .. }, ConicSize::Focal) => self
                .curve_point(*focus)
                .minus(self.curve_point(*vertex))
                .norm(),
            (CurveDefinition::Hyperbola { center, vertex, .. }, ConicSize::Transverse) => self
                .curve_point(*vertex)
                .minus(self.curve_point(*center))
                .norm(),
            (
                CurveDefinition::Hyperbola {
                    center, conjugate, ..
                },
                ConicSize::Conjugate,
            ) => self
                .curve_point(*conjugate)
                .minus(self.curve_point(*center))
                .norm(),
            _ => unreachable!("conic size receiver checked by parser"),
        }
    }

    pub(super) fn curve_sweep(&self, index: usize) -> f64 {
        self.sketch.curves[index]
            .definition
            .sweep_slot()
            .map_or(TAU, |slot| {
                self.values.at(self.sketch.curve_sweep_offset(slot))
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
            CurveDefinition::Spline { .. } => Residuals::equalities(ResidualValues::new()),
            CurveDefinition::SplineTrim { start, end, .. } => self.with_spline(index, |spline| {
                let mut rows = ResidualValues::new();
                for i in [start, end] {
                    let point = self.curve_point(i);
                    if let Some((parameter, _)) = spline.nearest(point, spline.domain()) {
                        let delta = point.minus(spline.point(parameter));
                        rows.extend([delta.x, delta.y]);
                    } else {
                        rows.extend([1.0, 1.0]);
                    }
                }
                Residuals::equalities(rows)
            }),
        }
    }

    pub(super) fn valid_curve(&self, index: usize) -> bool {
        let definition = &self.sketch.curves[index].definition;
        let nonzero = |value: f64| value * self.scale > 1e-9;
        if !matches!(definition, CurveDefinition::Spline { .. })
            && let Some([start, end]) = definition.endpoints()
            && !nonzero(self.curve_point(end).minus(self.curve_point(start)).norm())
        {
            return false;
        }
        match *definition {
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
            CurveDefinition::Spline { .. } | CurveDefinition::SplineTrim { .. } => self
                .with_spline(index, |spline| {
                    let Some([a, b]) = self.spline_interval(index, &spline) else {
                        return false;
                    };
                    let [lo, hi] = spline.domain();
                    let moving = spline
                        .controls
                        .windows(2)
                        .any(|pair| nonzero(pair[0].minus(pair[1]).norm()));
                    moving && (a - b).abs() / (hi - lo) > 1e-10
                }),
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
            CurveDefinition::Spline { .. } | CurveDefinition::SplineTrim { .. } => self
                .with_spline(index, |spline| {
                    let interval = if bounded {
                        self.spline_interval(index, &spline)
                            .unwrap_or_else(|| spline.domain())
                    } else {
                        spline.domain()
                    };
                    let Some((parameter, _)) = spline.nearest(point, interval) else {
                        return Residuals::equalities(ResidualValues::from_slice(&[1.0, 1.0]));
                    };
                    let delta = point.minus(spline.point(parameter));
                    Residuals::equalities(ResidualValues::from_slice(&[delta.x, delta.y]))
                }),
            ref definition => {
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

    pub(super) fn curve_tangent(&self, point: Position, index: usize, bounded: bool) -> Position {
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
            CurveDefinition::Spline { .. } | CurveDefinition::SplineTrim { .. } => self
                .with_spline(index, |spline| {
                    let Some([start, end]) = self.spline_interval(index, &spline) else {
                        return Position::new(0.0, 0.0);
                    };
                    let domain = if bounded {
                        [start, end]
                    } else {
                        spline.domain()
                    };
                    spline
                        .contact_direction(point, domain, (end - start).signum())
                        .unwrap_or(Position::new(0.0, 0.0))
                }),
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
