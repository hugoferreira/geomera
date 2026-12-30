//! Evaluated parametric geometry shared by the solver, topology, and drawing.
use crate::arc_geometry::angle_travel;
use crate::{Bounds, Declaration, Position};
use serde::Serialize;
use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Curve {
    pub declaration: Declaration,
    pub source_line: usize,
    pub definition: CurveDefinition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
}

impl CurveDefinition {
    pub(crate) fn endpoints(self) -> Option<[usize; 2]> {
        match self {
            Self::Ellipse { .. } => None,
            Self::EllipseTrim { start, end, .. } => Some([start, end]),
        }
    }

    pub(crate) fn sweep_slot(self) -> Option<usize> {
        match self {
            Self::Ellipse { .. } => None,
            Self::EllipseTrim { sweep_slot, .. } => Some(sweep_slot),
        }
    }
}

/// Shape data in sketch units. Ellipse axes are perpendicular world vectors.
/// The minor vector is 90 degrees counterclockwise from the major vector.
/// Ellipse angles are eccentric parameters, in radians.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CurveShape {
    Ellipse {
        center: Position,
        major: Position,
        minor: Position,
        start: f64,
        sweep: f64,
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

impl SolvedCurve {
    fn ellipse(&self) -> (Ellipse, f64, f64) {
        match self.shape {
            CurveShape::Ellipse {
                center,
                major,
                minor,
                start,
                sweep,
            } => (
                Ellipse {
                    center,
                    major,
                    minor,
                },
                start,
                sweep,
            ),
        }
    }

    /// Position at a fraction of the curve's parameter interval.
    pub fn point_at(&self, fraction: f64) -> Position {
        let (ellipse, start, sweep) = self.ellipse();
        ellipse.at(start + sweep * fraction)
    }

    /// Exact axis-aligned bounds of the drawn interval.
    pub fn bounds(&self) -> Bounds {
        let (ellipse, start, sweep) = self.ellipse();
        let a = ellipse.at(start);
        let b = ellipse.at(start + sweep);
        let mut bounds = Bounds {
            min: Position::new(a.x.min(b.x), a.y.min(b.y)),
            max: Position::new(a.x.max(b.x), a.y.max(b.y)),
        };
        let x_angle = ellipse.minor.x.atan2(ellipse.major.x);
        let y_angle = ellipse.minor.y.atan2(ellipse.major.y);
        for angle in [x_angle, x_angle + PI, y_angle, y_angle + PI] {
            if angle_travel(start, sweep, angle) <= sweep.abs() {
                let point = ellipse.at(angle);
                bounds.min.x = bounds.min.x.min(point.x);
                bounds.min.y = bounds.min.y.min(point.y);
                bounds.max.x = bounds.max.x.max(point.x);
                bounds.max.y = bounds.max.y.max(point.y);
            }
        }
        bounds
    }

    /// Polygonal drawing over the parameter interval. Segments are planned
    /// from a chord-error estimate in sketch units and capped for display.
    pub fn polyline(&self, tolerance: f64) -> Vec<Position> {
        let (ellipse, _, sweep) = self.ellipse();
        let radius = ellipse.major.norm().max(ellipse.minor.norm());
        let count = (sweep.abs() * (radius / (8.0 * tolerance.max(f64::MIN_POSITIVE))).sqrt())
            .ceil() as usize;
        let count = count.clamp(4, 16_384);
        (0..=count)
            .map(|i| self.point_at(i as f64 / count as f64))
            .collect()
    }

    /// Signed integral of position cross tangent along this curve.
    pub fn twice_area(&self, origin: Position) -> f64 {
        let (ellipse, start, sweep) = self.ellipse();
        let a = ellipse.at(start).minus(origin);
        let b = ellipse.at(start + sweep).minus(origin);
        let sector = if sweep.abs() < 0.01 {
            let square = sweep * sweep;
            sweep * square / 6.0 * (1.0 - square / 20.0 + square * square / 840.0)
        } else {
            sweep - sweep.sin()
        };
        a.cross(b) + ellipse.major.cross(ellipse.minor) * sector
    }

    /// Arc length in sketch units, using adaptive quadrature.
    pub fn length(&self) -> f64 {
        let (ellipse, start, sweep) = self.ellipse();
        let (a, b) = if sweep < 0.0 {
            (start + sweep, start)
        } else {
            (start, start + sweep)
        };
        let speed = |t: f64| ellipse.derivative(t).norm();
        // Split at principal directions, where the speed reaches its extrema.
        let mut knots = vec![a];
        for k in -8..=8 {
            let t = k as f64 * PI / 2.0;
            if t > a && t < b {
                knots.push(t);
            }
        }
        knots.push(b);
        let tolerance = ellipse.major.norm().max(ellipse.minor.norm()) * 1e-11;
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
