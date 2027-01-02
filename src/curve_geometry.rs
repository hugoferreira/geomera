//! Evaluated parametric geometry shared by the solver, topology, and drawing.
use crate::arc_geometry::angle_travel;
use crate::{Bounds, Declaration, Position};
use serde::Serialize;
use std::f64::consts::{PI, TAU};
mod spline;
pub(crate) use spline::{Spline, collapsed_spline_is_ambiguous};

pub(crate) const MAX_SKETCH_SPLINE_DEGREE: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Curve {
    pub declaration: Declaration,
    pub source_line: usize,
    pub definition: CurveDefinition,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum CurveDefinition {
    Ellipse {
        center: usize,
        major: usize,
        minor: usize,
    },
    EllipseTrim {
        guide: usize,
        start: usize,
        end: usize,
        #[serde(skip)]
        sweep_slot: usize,
    },
    Parabola {
        vertex: usize,
        focus: usize,
        start: usize,
        end: usize,
    },
    Hyperbola {
        center: usize,
        vertex: usize,
        conjugate: usize,
        start: usize,
        end: usize,
    },
    Spline {
        degree: usize,
        controls: Vec<usize>,
        weights: Vec<f64>,
        knots: Vec<f64>,
    },
    SplineTrim {
        guide: usize,
        start: usize,
        end: usize,
    },
}

impl CurveDefinition {
    pub(crate) fn endpoints(&self) -> Option<[usize; 2]> {
        match *self {
            Self::Ellipse { .. } => None,
            Self::EllipseTrim { start, end, .. }
            | Self::Parabola { start, end, .. }
            | Self::Hyperbola { start, end, .. }
            | Self::SplineTrim { start, end, .. } => Some([start, end]),
            Self::Spline { ref controls, .. } => Some([controls[0], *controls.last()?]),
        }
    }

    pub(crate) fn sweep_slot(&self) -> Option<usize> {
        match *self {
            Self::EllipseTrim { sweep_slot, .. } => Some(sweep_slot),
            _ => None,
        }
    }

    pub(crate) fn same_geometry_inputs(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::EllipseTrim {
                    guide: a,
                    start: p,
                    end: q,
                    ..
                },
                Self::EllipseTrim {
                    guide: b,
                    start: r,
                    end: s,
                    ..
                },
            ) => (a, p, q) == (b, r, s),
            _ => self == other,
        }
    }

    pub(crate) fn is_spline(&self) -> bool {
        matches!(self, Self::Spline { .. } | Self::SplineTrim { .. })
    }
}

/// Shape data in sketch units. Ellipse axes are perpendicular world vectors.
/// The minor vector is 90 degrees counterclockwise from the major vector.
/// Ellipse angles are eccentric parameters, in radians.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CurveShape {
    Ellipse {
        center: Position,
        major: Position,
        minor: Position,
        start: f64,
        sweep: f64,
    },
    Parabola {
        vertex: Position,
        tangent: Position,
        quadratic: Position,
        start: f64,
        end: f64,
    },
    Hyperbola {
        center: Position,
        transverse: Position,
        conjugate: Position,
        start: f64,
        end: f64,
    },
    Spline {
        degree: usize,
        controls: Vec<Position>,
        weights: Vec<f64>,
        knots: Vec<f64>,
        start: f64,
        end: f64,
    },
}

/// A named parametric curve in a solved sketch.
#[derive(Debug, Clone, Serialize)]
pub struct SolvedCurve {
    pub name: String,
    pub construction: bool,
    /// Source point indices in traversal order. Closed ellipses have no endpoints.
    pub endpoints: Option<[usize; 2]>,
    pub shape: CurveShape,
}

#[derive(Clone, Copy)]
pub(crate) struct Ellipse {
    pub(crate) center: Position,
    pub(crate) major: Position,
    pub(crate) minor: Position,
}

impl Ellipse {
    pub(crate) fn from_tips(center: Position, major: Position, minor: Position) -> Self {
        let major = major.minus(center);
        let direction = major.unit();
        let minor = Position::new(-direction.y, direction.x).scaled(minor.minus(center).norm());
        Self {
            center,
            major,
            minor,
        }
    }

    pub(crate) fn local(self, point: Position) -> Position {
        let delta = point.minus(self.center);
        let project = |axis: Position| {
            let length = axis.norm();
            if length > 0.0 {
                delta.dot(axis.unit()) / length
            } else {
                0.0
            }
        };
        Position::new(project(self.major), project(self.minor))
    }

    pub(crate) fn parameter(self, point: Position) -> f64 {
        let local = self.local(point);
        local.y.atan2(local.x)
    }

    pub(crate) fn at(self, phase: f64) -> Position {
        let (sin, cos) = phase.sin_cos();
        self.center
            .plus(self.major.scaled(cos))
            .plus(self.minor.scaled(sin))
    }

    pub(crate) fn derivative(self, phase: f64) -> Position {
        let (sin, cos) = phase.sin_cos();
        self.major.scaled(-sin).plus(self.minor.scaled(cos))
    }

    pub(crate) fn shape(self, start: f64, sweep: f64) -> CurveShape {
        CurveShape::Ellipse {
            center: self.center,
            major: self.major,
            minor: self.minor,
            start,
            sweep,
        }
    }
}

fn projection(vector: Position, axis: Position) -> f64 {
    let length = axis.norm();
    if length > 0.0 {
        vector.dot(axis.unit()) / length
    } else {
        0.0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Parabola {
    pub(crate) vertex: Position,
    pub(crate) tangent: Position,
    pub(crate) quadratic: Position,
}

impl Parabola {
    pub(crate) fn from_focus(vertex: Position, focus: Position) -> Self {
        let quadratic = focus.minus(vertex);
        let tangent = Position::new(2.0 * quadratic.y, -2.0 * quadratic.x);
        Self {
            vertex,
            tangent,
            quadratic,
        }
    }

    pub(crate) fn parameter(self, point: Position) -> f64 {
        projection(point.minus(self.vertex), self.tangent)
    }

    pub(crate) fn residual(self, point: Position) -> f64 {
        let t = self.parameter(point);
        projection(point.minus(self.vertex), self.quadratic) - t * t
    }

    pub(crate) fn at(self, t: f64) -> Position {
        self.vertex
            .plus(self.tangent.scaled(t))
            .plus(self.quadratic.scaled(t * t))
    }

    pub(crate) fn derivative(self, t: f64) -> Position {
        self.tangent.plus(self.quadratic.scaled(2.0 * t))
    }

    pub(crate) fn shape(self, start: f64, end: f64) -> CurveShape {
        CurveShape::Parabola {
            vertex: self.vertex,
            tangent: self.tangent,
            quadratic: self.quadratic,
            start,
            end,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Hyperbola {
    pub(crate) center: Position,
    pub(crate) transverse: Position,
    pub(crate) conjugate: Position,
}

impl Hyperbola {
    pub(crate) fn from_tips(center: Position, vertex: Position, tip: Position) -> Self {
        let ellipse = Ellipse::from_tips(center, vertex, tip);
        Self {
            center,
            transverse: ellipse.major,
            conjugate: ellipse.minor,
        }
    }

    pub(crate) fn parameter(self, point: Position) -> f64 {
        projection(point.minus(self.center), self.conjugate).asinh()
    }

    pub(crate) fn residual(self, point: Position) -> f64 {
        let delta = point.minus(self.center);
        // Use the positive square root to retain the branch chosen by the vertex.
        projection(delta, self.transverse) - projection(delta, self.conjugate).hypot(1.0)
    }

    pub(crate) fn at(self, t: f64) -> Position {
        self.center
            .plus(self.transverse.scaled(t.cosh()))
            .plus(self.conjugate.scaled(t.sinh()))
    }

    pub(crate) fn derivative(self, t: f64) -> Position {
        self.transverse
            .scaled(t.sinh())
            .plus(self.conjugate.scaled(t.cosh()))
    }

    pub(crate) fn shape(self, start: f64, end: f64) -> CurveShape {
        CurveShape::Hyperbola {
            center: self.center,
            transverse: self.transverse,
            conjugate: self.conjugate,
            start,
            end,
        }
    }
}

impl CurveShape {
    pub(crate) fn interval(&self) -> [f64; 2] {
        match *self {
            Self::Ellipse { start, sweep, .. } => [start, start + sweep],
            Self::Parabola { start, end, .. }
            | Self::Hyperbola { start, end, .. }
            | Self::Spline { start, end, .. } => [start, end],
        }
    }

    pub(crate) fn spline(&self) -> Option<Spline<'_>> {
        let Self::Spline {
            degree,
            controls,
            weights,
            knots,
            ..
        } = self
        else {
            return None;
        };
        Some(Spline {
            degree: *degree,
            controls,
            weights,
            knots,
        })
    }

    fn at(&self, t: f64) -> Position {
        match *self {
            Self::Ellipse {
                center,
                major,
                minor,
                ..
            } => Ellipse {
                center,
                major,
                minor,
            }
            .at(t),
            Self::Parabola {
                vertex,
                tangent,
                quadratic,
                ..
            } => Parabola {
                vertex,
                tangent,
                quadratic,
            }
            .at(t),
            Self::Hyperbola {
                center,
                transverse,
                conjugate,
                ..
            } => Hyperbola {
                center,
                transverse,
                conjugate,
            }
            .at(t),
            Self::Spline { .. } => self.spline().unwrap().point(t),
        }
    }

    fn derivative(&self, t: f64, from_right: bool) -> Position {
        match *self {
            Self::Ellipse {
                center,
                major,
                minor,
                ..
            } => Ellipse {
                center,
                major,
                minor,
            }
            .derivative(t),
            Self::Parabola {
                vertex,
                tangent,
                quadratic,
                ..
            } => Parabola {
                vertex,
                tangent,
                quadratic,
            }
            .derivative(t),
            Self::Hyperbola {
                center,
                transverse,
                conjugate,
                ..
            } => Hyperbola {
                center,
                transverse,
                conjugate,
            }
            .derivative(t),
            Self::Spline { .. } => self.spline().unwrap().derivatives(t, from_right).0,
        }
    }
}

impl SolvedCurve {
    /// Position at a fraction of the curve's parameter interval.
    pub fn point_at(&self, fraction: f64) -> Position {
        let [start, end] = self.shape.interval();
        self.shape.at(start + (end - start) * fraction)
    }

    /// Unit tangent oriented from the declared start toward the declared end.
    pub fn tangent_at(&self, fraction: f64) -> Position {
        let [start, end] = self.shape.interval();
        self.shape
            .derivative(
                start + (end - start) * fraction,
                if fraction >= 1.0 {
                    end < start
                } else {
                    end >= start
                },
            )
            .unit()
            .scaled((end - start).signum())
    }

    /// Exact Bézier spans of the bounded curve, ordered by traversal.
    pub fn bezier_spans(&self) -> Vec<Vec<(Position, f64)>> {
        if let Some(spline) = self.shape.spline() {
            return spline.bezier_spans(self.shape.interval());
        }
        self.rational_quadratic()
            .map_or_else(Vec::new, |points| vec![points.into()])
    }

    /// Find the nearest native spline parameter on the trim or full domain.
    /// Ambiguous projection at equally near branches has no unique answer.
    pub fn parameter_near(&self, point: Position, bounded: bool) -> Option<f64> {
        let spline = self.shape.spline()?;
        let domain = if bounded {
            self.shape.interval()
        } else {
            spline.domain()
        };
        let (parameter, ambiguous) = spline.nearest(point, domain)?;
        (!ambiguous).then_some(parameter)
    }

    pub(crate) fn spline_contact_direction(
        &self,
        point: Position,
        bounded: bool,
    ) -> Option<Position> {
        let spline = self.shape.spline()?;
        let [a, b] = self.shape.interval();
        let domain = if bounded { [a, b] } else { spline.domain() };
        spline.contact_direction(point, domain, (b - a).signum())
    }

    /// Exact axis-aligned bounds of the drawn interval.
    pub fn bounds(&self) -> Bounds {
        let [start, end] = self.shape.interval();
        let a = self.shape.at(start);
        let b = self.shape.at(end);
        let mut bounds = Bounds {
            min: Position::new(a.x.min(b.x), a.y.min(b.y)),
            max: Position::new(a.x.max(b.x), a.y.max(b.y)),
        };
        if let Some(spline) = self.shape.spline() {
            return spline.bounds([start, end], bounds);
        }
        let mut include = |t| {
            let point = self.shape.at(t);
            bounds.min.x = bounds.min.x.min(point.x);
            bounds.min.y = bounds.min.y.min(point.y);
            bounds.max.x = bounds.max.x.max(point.x);
            bounds.max.y = bounds.max.y.max(point.y);
        };
        match self.shape {
            CurveShape::Ellipse {
                major,
                minor,
                sweep,
                ..
            } => {
                let x = minor.x.atan2(major.x);
                let y = minor.y.atan2(major.y);
                for t in [x, x + PI, y, y + PI] {
                    if angle_travel(start, sweep, t) <= sweep.abs() {
                        include(t);
                    }
                }
            }
            CurveShape::Parabola {
                tangent, quadratic, ..
            } => {
                for t in [
                    -tangent.x / (2.0 * quadratic.x),
                    -tangent.y / (2.0 * quadratic.y),
                ] {
                    if t >= start.min(end) && t <= start.max(end) {
                        include(t);
                    }
                }
            }
            CurveShape::Hyperbola {
                transverse,
                conjugate,
                ..
            } => {
                for t in [
                    (-conjugate.x / transverse.x).atanh(),
                    (-conjugate.y / transverse.y).atanh(),
                ] {
                    if t >= start.min(end) && t <= start.max(end) {
                        include(t);
                    }
                }
            }
            CurveShape::Spline { .. } => unreachable!("handled by spline bounds"),
        }
        bounds
    }

    /// Polygonal drawing over the parameter interval. Segments are planned
    /// from a chord-error estimate in sketch units and capped for display.
    pub fn polyline(&self, tolerance: f64) -> Vec<Position> {
        self.polyline_with_error(tolerance).0
    }

    /// Polygonal geometry and a conservative distance bound in sketch units.
    pub fn polyline_with_error(&self, tolerance: f64) -> (Vec<Position>, f64) {
        if let Some(spline) = self.shape.spline() {
            return spline.polyline(self.shape.interval(), tolerance);
        }
        let [start, end] = self.shape.interval();
        let curvature_bound = match self.shape {
            CurveShape::Ellipse { major, minor, .. } => major.norm().max(minor.norm()),
            CurveShape::Parabola { quadratic, .. } => 2.0 * quadratic.norm(),
            CurveShape::Hyperbola {
                transverse,
                conjugate,
                ..
            } => {
                let t = start.abs().max(end.abs());
                transverse.norm() * t.cosh() + conjugate.norm() * t.sinh()
            }
            CurveShape::Spline { .. } => unreachable!("handled by adaptive spline flattening"),
        };
        let count = ((end - start).abs()
            * (curvature_bound / (8.0 * tolerance.max(f64::MIN_POSITIVE))).sqrt())
        .ceil() as usize;
        let count = count.clamp(4, 16_384);
        (
            (0..=count)
                .map(|i| self.point_at(i as f64 / count as f64))
                .collect(),
            curvature_bound * ((end - start) / count as f64).powi(2) / 8.0,
        )
    }

    /// Exact weighted quadratic Bézier representation of a parabolic or hyperbolic trim.
    pub fn rational_quadratic(&self) -> Option<[(Position, f64); 3]> {
        let [start, end] = self.shape.interval();
        let a = self.shape.at(start);
        let b = self.shape.at(end);
        let half = (end - start) / 2.0;
        let (middle, weight) = match self.shape {
            CurveShape::Ellipse { .. } | CurveShape::Spline { .. } => return None,
            CurveShape::Parabola { .. } => (
                a.plus(self.shape.derivative(start, end >= start).scaled(half)),
                1.0,
            ),
            CurveShape::Hyperbola { center, .. } => {
                let weight = half.cosh();
                let middle = self.shape.at(start + half).minus(center);
                (center.plus(middle.scaled(weight.recip())), weight)
            }
        };
        Some([(a, 1.0), (middle, weight), (b, 1.0)])
    }

    /// Signed integral of position cross tangent along this curve.
    pub fn twice_area(&self, origin: Position) -> f64 {
        if let Some(spline) = self.shape.spline() {
            return spline.twice_area(self.shape.interval(), origin);
        }
        let [start, end] = self.shape.interval();
        let a = self.shape.at(start).minus(origin);
        let b = self.shape.at(end).minus(origin);
        let span = end - start;
        let segment = match self.shape {
            CurveShape::Ellipse {
                major,
                minor,
                sweep,
                ..
            } => {
                let difference = if sweep.abs() < 0.01 {
                    let square = sweep * sweep;
                    sweep * square / 6.0 * (1.0 - square / 20.0 + square * square / 840.0)
                } else {
                    sweep - sweep.sin()
                };
                major.cross(minor) * difference
            }
            CurveShape::Parabola {
                tangent, quadratic, ..
            } => tangent.cross(quadratic) * span.powi(3) / 3.0,
            CurveShape::Hyperbola {
                transverse,
                conjugate,
                ..
            } => {
                let difference = if span.abs() < 0.01 {
                    let square = span * span;
                    -span * square / 6.0 * (1.0 + square / 20.0 + square * square / 840.0)
                } else {
                    span - span.sinh()
                };
                transverse.cross(conjugate) * difference
            }
            CurveShape::Spline { .. } => unreachable!("handled by spline integration"),
        };
        a.cross(b) + segment
    }

    /// Arc length in sketch units, using adaptive quadrature.
    pub fn length(&self) -> f64 {
        if let Some(spline) = self.shape.spline() {
            return spline.length(self.shape.interval());
        }
        let [start, end] = self.shape.interval();
        let (a, b) = (start.min(end), start.max(end));
        let speed = |t: f64| self.shape.derivative(t, true).norm();
        let mut knots = vec![a];
        if matches!(self.shape, CurveShape::Ellipse { .. }) {
            // Split at principal directions, where the speed reaches its extrema.
            for k in -8..=8 {
                let t = k as f64 * PI / 2.0;
                if t > a && t < b {
                    knots.push(t);
                }
            }
        }
        knots.push(b);
        let tolerance = self
            .point_at(1.0)
            .minus(self.point_at(0.0))
            .norm()
            .max(speed(a))
            .max(speed(b))
            * 1e-11;
        knots
            .windows(2)
            .map(|range| integrate(&speed, range[0], range[1], tolerance))
            .sum()
    }
}

fn integrate(f: &impl Fn(f64) -> f64, a: f64, b: f64, tolerance: f64) -> f64 {
    fn simpson(step: f64, values: [f64; 3]) -> f64 {
        step * (values[0] + 4.0 * values[1] + values[2]) / 6.0
    }

    fn refine(
        f: &impl Fn(f64) -> f64,
        [a, b]: [f64; 2],
        values: [f64; 3],
        estimate: f64,
        tolerance: f64,
        depth: usize,
    ) -> f64 {
        let midpoint = (a + b) / 2.0;
        let left = [values[0], f((a + midpoint) / 2.0), values[1]];
        let right = [values[1], f((midpoint + b) / 2.0), values[2]];
        let first = simpson(midpoint - a, left);
        let second = simpson(b - midpoint, right);
        let difference = first + second - estimate;
        if depth == 0 || difference.abs() <= 15.0 * tolerance {
            return first + second + difference / 15.0;
        }
        refine(f, [a, midpoint], left, first, tolerance / 2.0, depth - 1)
            + refine(f, [midpoint, b], right, second, tolerance / 2.0, depth - 1)
    }

    let values = [f(a), f((a + b) / 2.0), f(b)];
    refine(f, [a, b], values, simpson(b - a, values), tolerance, 18)
}

pub(crate) fn full_ellipse(ellipse: Ellipse) -> CurveShape {
    ellipse.shape(0.0, TAU)
}
