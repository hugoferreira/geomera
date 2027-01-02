//! Typed operands and residuals for planar sketch relations.
use super::*;
use crate::arc_geometry::{directed_tangent, outside_sweep, shortest_turn};
use crate::solver::{ResidualValues, Residuals};
use std::cell::RefCell;

pub(crate) mod curves;
mod extension;
mod refraction;
pub(super) use refraction::{Refraction, RefractionInterface};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
pub(super) enum PointRef {
    Point(usize),
    Center(usize),
    Origin,
}

impl PointRef {
    pub(super) fn slot(self, sketch: &Sketch) -> usize {
        match self {
            Self::Point(index) => index,
            Self::Center(index) => sketch.points.len() + index,
            Self::Origin => sketch.points.len() + sketch.circles.len(),
        }
    }

    pub(super) fn offset(self, sketch: &Sketch) -> Option<usize> {
        match self {
            Self::Point(index) => Some(2 * index),
            Self::Center(index) => Some(sketch.circle_offset(index)),
            Self::Origin => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
pub(super) enum Locus {
    XAxis,
    YAxis,
    Line(usize),
    Segment(usize),
    Circle(usize),
    Arc(usize),
    SupportingArc(usize),
    Curve(usize),
    SupportingCurve(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
pub(super) enum Direction {
    XAxis,
    YAxis,
    Line(usize),
}

impl From<Direction> for Locus {
    fn from(direction: Direction) -> Self {
        match direction {
            Direction::XAxis => Self::XAxis,
            Direction::YAxis => Self::YAxis,
            Direction::Line(index) => Self::Line(index),
        }
    }
}

impl Locus {
    fn direction(self) -> Option<Direction> {
        match self {
            Self::XAxis => Some(Direction::XAxis),
            Self::YAxis => Some(Direction::YAxis),
            Self::Line(index) | Self::Segment(index) => Some(Direction::Line(index)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "operand", rename_all = "snake_case")]
pub(super) enum ExtensionTarget {
    Point(PointRef),
    Path(Locus),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
pub(super) enum ExtensionGuide {
    Line(usize),
    Arc(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
pub(super) enum Symmetry {
    Mirror(Direction),
    Central(PointRef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SplineContinuity {
    Tangent,
    Derivative,
    Curvature,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EllipseAxis {
    Major,
    Minor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ConicSize {
    Focal,
    Transverse,
    Conjugate,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(super) enum Measure {
    Length(usize),
    Distance(PointRef, PointRef),
    Offset(PointRef, Direction),
    Projection(PointRef, PointRef, Direction),
    Radius(usize),
    Diameter(usize),
    ArcLength(usize),
    ArcRadius(usize),
    ArcDiameter(usize),
    EllipseAxis(usize, EllipseAxis),
    ConicSize(usize, ConicSize),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(super) struct MeasureTarget {
    pub measure: Option<Measure>,
    pub factor: f64,
    pub offset: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(super) enum BoundSubject {
    Measure(Measure),
    Gap(Gap),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum BoundDirection {
    AtLeast,
    AtMost,
}

impl BoundDirection {
    fn excludes_angle(self, target: f64, limit: f64) -> bool {
        // Exact angle targets are stored counterclockwise in [0, 360).
        let clockwise = if target < 180.0 {
            -target
        } else {
            360.0 - target
        };
        self.violation(clockwise - limit) != 0.0
    }

    fn angle_violation(self, cosine: f64, sine: f64, degrees: f64) -> f64 {
        self.violation(-shortest_turn(cosine, sine) - degrees.to_radians())
    }

    fn violation(self, delta: f64) -> f64 {
        match self {
            Self::AtLeast => delta.min(0.0),
            Self::AtMost => (-delta).min(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Angle {
    pub from: Direction,
    pub to: Direction,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub(super) enum AngleTarget {
    Degrees(f64),
    Angle(Angle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Side {
    Either,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CircleBranch {
    External,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Gap {
    Lines {
        first: usize,
        second: usize,
    },
    LineCircle {
        line: usize,
        circle: usize,
        side: Side,
    },
    Circles {
        first: usize,
        second: usize,
        branch: CircleBranch,
    },
    LineArc {
        line: usize,
        arc: usize,
        side: Side,
        supporting: bool,
    },
    Curves {
        first: RoundCurve,
        second: RoundCurve,
        branch: CircleBranch,
        supporting: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
pub(super) enum RoundCurve {
    Circle(usize),
    Arc(usize),
    SupportingArc(usize),
}

impl RoundCurve {
    pub(super) fn center(self, sketch: &Sketch) -> PointRef {
        match self {
            Self::Circle(index) => PointRef::Center(index),
            Self::Arc(index) | Self::SupportingArc(index) => {
                PointRef::Point(sketch.arcs[index].center)
            }
        }
    }

    pub(super) fn supporting(self) -> Self {
        match self {
            Self::Arc(index) => Self::SupportingArc(index),
            _ => self,
        }
    }
}

impl Gap {
    fn round_pair(self) -> Option<(RoundCurve, RoundCurve, CircleBranch)> {
        match self {
            Self::Circles {
                first,
                second,
                branch,
            } => Some((
                RoundCurve::Circle(first),
                RoundCurve::Circle(second),
                branch,
            )),
            Self::Curves {
                first,
                second,
                branch,
                supporting,
            } => Some(if supporting {
                (first.supporting(), second.supporting(), branch)
            } else {
                (first, second, branch)
            }),
            _ => None,
        }
    }

    fn line_curve(self) -> Option<(usize, RoundCurve, Side)> {
        match self {
            Self::LineCircle { line, circle, side } => {
                Some((line, RoundCurve::Circle(circle), side))
            }
            Self::LineArc {
                line,
                arc,
                side,
                supporting,
            } => Some((
                line,
                if supporting {
                    RoundCurve::SupportingArc(arc)
                } else {
                    RoundCurve::Arc(arc)
                },
                side,
            )),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(super) struct Pose {
    pub points: Vec<(PointRef, Position)>,
    pub radii: Vec<(usize, f64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(super) struct RigidPose {
    pub pose: Pose,
    anchor: Option<usize>,
}

impl RigidPose {
    pub(super) fn new(pose: Pose) -> Self {
        let reference = pose.points[0].1;
        let anchor = pose
            .points
            .iter()
            .enumerate()
            .skip(1)
            .max_by(|(_, a), (_, b)| {
                a.1.minus(reference)
                    .norm()
                    .total_cmp(&b.1.minus(reference).norm())
            })
            .filter(|(_, point)| point.1 != reference)
            .map(|(index, _)| index);
        Self { pose, anchor }
    }

    fn residual(&self, state: &Evaluation<'_, impl ParameterValues>) -> ResidualValues {
        let (start_ref, start_target) = self.pose.points[0];
        let start = state.point(start_ref);
        let mut rows = state.radii_residual(&self.pose);
        if let Some(anchor) = self.anchor {
            let (end_ref, end_target) = self.pose.points[anchor];
            let actual_edge = state.point(end_ref).minus(start);
            let target_edge = end_target.minus(start_target);
            let actual_axis = actual_edge.unit();
            let target_axis = target_edge.unit();
            rows.push(actual_edge.norm() - target_edge.norm() / state.scale);
            for (index, &(reference, target)) in self.pose.points.iter().enumerate().skip(1) {
                if index == anchor {
                    continue;
                }
                let actual = state.point(reference).minus(start);
                let expected = target.minus(start_target).scaled(1.0 / state.scale);
                rows.extend([
                    actual_axis.dot(actual) - target_axis.dot(expected),
                    actual_axis.cross(actual) - target_axis.cross(expected),
                ]);
            }
        } else {
            for &(reference, _) in self.pose.points.iter().skip(1) {
                let delta = state.point(reference).minus(start);
                rows.extend([delta.x, delta.y]);
            }
        }
        rows
    }

    fn valid(&self, state: &Evaluation<'_, impl ParameterValues>) -> bool {
        self.anchor.is_none_or(|anchor| {
            state
                .point(self.pose.points[0].0)
                .minus(state.point(self.pose.points[anchor].0))
                .norm()
                > 0.0
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(super) enum Planar {
    FixPoint(PointRef, Position),
    Fixed(Pose),
    Rigid(RigidPose),
    Coincident(PointRef, PointRef),
    Midpoint(PointRef, PointRef, PointRef),
    ArcMidpoint(PointRef, usize),
    CircularArc {
        index: usize,
        default_counterclockwise: bool,
        seed_clockwise: bool,
    },
    IntrinsicCurve(usize),
    CurveSweep(usize, f64),
    EllipseFocus(PointRef, usize, bool),
    HyperbolaFocus(PointRef, usize, bool),
    CurveTangent(Locus, Locus, PointRef),
    SplineAt(PointRef, usize, f64, bool),
    SmoothSplines(usize, usize, SplineContinuity),
    Sweep(usize, f64),
    SweepBound(usize, BoundDirection, f64),
    ArcBefore(PointRef, PointRef, usize),
    LineAlong(usize, usize),
    ArcAlong(usize, usize),
    ArcFrom(usize, usize),
    LineContinue(usize, usize),
    ArcContinue(usize, usize),
    Extended {
        hit: PointRef,
        guide: ExtensionGuide,
        target: ExtensionTarget,
    },
    On(PointRef, Locus),
    CoordinateDifference(Axis, PointRef, PointRef, f64),
    CollinearPoints(PointRef, PointRef, PointRef),
    CollinearLines(usize, usize),
    Symmetric(Vec<(PointRef, PointRef)>, Symmetry),
    ArcSymmetric {
        pairs: [(PointRef, PointRef); 3],
        symmetry: Symmetry,
        first: usize,
        second: usize,
        flips_direction: bool,
    },
    Measure(Measure, MeasureTarget),
    Bound(BoundSubject, BoundDirection, MeasureTarget),
    Angle(Angle, AngleTarget),
    AngleBound(Angle, BoundDirection, f64),
    ContactAngleBound(Locus, Locus, PointRef, BoundDirection, f64),
    ContactAngle(Locus, Locus, PointRef, AngleTarget),
    Gap(Gap, f64),
    Refract(Refraction),
    Tangent {
        pair: Gap,
        contact: Option<PointRef>,
        bounded: bool,
    },
}

impl Planar {
    pub(super) fn contradicts(&self, other: &Self) -> bool {
        let constant_size = |measure: Measure, target: MeasureTarget| match measure {
            Measure::ArcRadius(index) if target.measure.is_none() => Some((index, target.offset)),
            Measure::ArcDiameter(index) if target.measure.is_none() => {
                Some((index, target.offset / 2.0))
            }
            _ => None,
        };
        match (self, other) {
            (Self::Sweep(a, p), Self::Sweep(b, q))
            | (Self::CurveSweep(a, p), Self::CurveSweep(b, q)) => a == b && p != q,
            (
                Self::Bound(a, BoundDirection::AtLeast, min),
                Self::Bound(b, BoundDirection::AtMost, max),
            )
            | (
                Self::Bound(b, BoundDirection::AtMost, max),
                Self::Bound(a, BoundDirection::AtLeast, min),
            ) => {
                a == b && min.measure.is_none() && max.measure.is_none() && min.offset > max.offset
            }

            (Self::Sweep(arc, target), Self::SweepBound(other, direction, degrees))
            | (Self::SweepBound(other, direction, degrees), Self::Sweep(arc, target)) => {
                arc == other && direction.violation(-target - degrees) != 0.0
            }
            (
                Self::SweepBound(a, BoundDirection::AtLeast, min),
                Self::SweepBound(b, BoundDirection::AtMost, max),
            )
            | (
                Self::SweepBound(b, BoundDirection::AtMost, max),
                Self::SweepBound(a, BoundDirection::AtLeast, min),
            ) => a == b && (min > max || *min == 0.0 && *max == 0.0),
            (
                Self::AngleBound(a, BoundDirection::AtLeast, min),
                Self::AngleBound(b, BoundDirection::AtMost, max),
            )
            | (
                Self::AngleBound(b, BoundDirection::AtMost, max),
                Self::AngleBound(a, BoundDirection::AtLeast, min),
            ) => a == b && min > max,
            (
                Self::ContactAngleBound(a, b, p, BoundDirection::AtLeast, min),
                Self::ContactAngleBound(c, d, q, BoundDirection::AtMost, max),
            )
            | (
                Self::ContactAngleBound(c, d, q, BoundDirection::AtMost, max),
                Self::ContactAngleBound(a, b, p, BoundDirection::AtLeast, min),
            ) => a == c && b == d && p == q && min > max,
            (
                Self::Angle(a, AngleTarget::Degrees(target)),
                Self::AngleBound(b, direction, limit),
            )
            | (
                Self::AngleBound(b, direction, limit),
                Self::Angle(a, AngleTarget::Degrees(target)),
            ) => a == b && direction.excludes_angle(*target, *limit),
            (
                Self::ContactAngle(a, b, p, AngleTarget::Degrees(target)),
                Self::ContactAngleBound(c, d, q, direction, limit),
            )
            | (
                Self::ContactAngleBound(c, d, q, direction, limit),
                Self::ContactAngle(a, b, p, AngleTarget::Degrees(target)),
            ) => a == c && b == d && p == q && direction.excludes_angle(*target, *limit),
            (Self::Measure(a, p), Self::Measure(b, q)) => {
                let sizes = constant_size(*a, *p).zip(constant_size(*b, *q));
                sizes.is_some_and(|((a, p), (b, q))| a == b && p != q)
                    || matches!((a, b), (Measure::ArcLength(a), Measure::ArcLength(b)) if a == b)
                        && p.measure.is_none()
                        && q.measure.is_none()
                        && p.offset != q.offset
            }
            _ => false,
        }
    }

    pub(super) fn dimension_scale(&self) -> Option<f64> {
        let value = match self {
            Self::Measure(_, target) | Self::Bound(_, _, target) if target.measure.is_none() => {
                target.offset
            }
            Self::Gap(_, gap) => *gap,
            _ => return None,
        };
        (value.abs() >= 1e-6).then_some(value.abs())
    }

    pub(super) fn valid(&self, state: &Evaluation<'_, impl ParameterValues>) -> bool {
        match *self {
            Self::Tangent { pair, .. } => {
                pair.round_pair().is_none_or(|(first, second, branch)| {
                    branch != CircleBranch::Internal || {
                        let (a, ra) = state.curve(first);
                        let (b, rb) = state.curve(second);
                        ra > rb && a.minus(b).norm() * state.scale > 1e-9
                    }
                })
            }
            Self::SmoothSplines(first, second, _) => state.can_smooth(first, second),
            Self::CurveTangent(a, b, p) | Self::ContactAngleBound(a, b, p, _, _) => {
                let point = state.point(p);
                state.tangent_direction(a, point).norm() > 0.0
                    && state.tangent_direction(b, point).norm() > 0.0
            }
            Self::Rigid(ref pose) => pose.valid(state),
            Self::IntrinsicCurve(index) => state.valid_curve(index),
            Self::Refract(refraction) => refraction.valid(state),
            Self::LineAlong(part, guide) | Self::LineContinue(part, guide) => {
                let (start, end) = state.endpoints(part);
                let (first, last) = state.endpoints(guide);
                end.minus(start).dot(last.minus(first)) > 0.0
            }
            Self::CircularArc {
                index,
                default_counterclockwise: true,
                ..
            } => state.sweep(index) > 0.0,
            Self::ArcFrom(part, guide)
            | Self::ArcAlong(part, guide)
            | Self::ArcContinue(part, guide) => state.sweep(part) * state.sweep(guide) > 0.0,
            Self::Extended { guide, target, .. } => state.extension_hit(guide, target).is_ok(),
            _ => true,
        }
    }

    pub(super) fn parameters(&self, sketch: &Sketch) -> Vec<usize> {
        if let Self::IntrinsicCurve(index) = *self {
            return curves::parameters(sketch, index);
        }
        // Every operand is read through this accessor, including those in inactive bounds.
        let parameters = RefCell::new(Vec::new());
        self.residual(&Evaluation {
            sketch,
            scale: 1.0,
            values: (&|index| {
                parameters.borrow_mut().push(index);
                0.0
            }) as &dyn Fn(usize) -> f64,
        });
        parameters.into_inner()
    }

    pub(super) fn residual(&self, state: &Evaluation<'_, impl ParameterValues>) -> Residuals {
        let point = |reference| state.point(reference);
        let pair = |p: Position| ResidualValues::from_slice(&[p.x, p.y]);
        let equalities = match self {
            Self::Measure(Measure::Distance(a, b), target)
                if target.measure.is_none() && target.offset == 0.0 =>
            {
                pair(point(*b).minus(point(*a)))
            }
            Self::Measure(measure, target) => {
                let delta = state.measure(*measure) - state.measure_target(*target);
                ResidualValues::from_slice(&[delta])
            }
            Self::Bound(subject, direction, target) => {
                let target = state.measure_target(*target);
                return match *subject {
                    BoundSubject::Measure(measure) => Residuals::equalities(ResidualValues::new())
                        .with_bounds([direction.violation(state.measure(measure) - target)]),
                    BoundSubject::Gap(gap) => state.gap_residual(gap, target, Some(*direction)),
                };
            }
            Self::Angle(angle, target) => {
                let (cos, sin) = state.angle(*angle);
                state.angle_residual(cos, sin, *target)
            }
            Self::AngleBound(angle, direction, target) => {
                let (cosine, sine) = state.angle(*angle);
                return Residuals::equalities(ResidualValues::new())
                    .with_bounds([direction.angle_violation(cosine, sine, *target)]);
            }
            Self::ContactAngle(a, b, p, target) => {
                return state.contact_angle(*a, *b, point(*p), |cosine, sine| {
                    Residuals::equalities(state.angle_residual(cosine, sine, *target))
                });
            }
            Self::ContactAngleBound(a, b, p, direction, target) => {
                return state.contact_angle(*a, *b, point(*p), |cosine, sine| {
                    Residuals::equalities(ResidualValues::new())
                        .with_bounds([direction.angle_violation(cosine, sine, *target)])
                });
            }
            Self::EllipseFocus(reference, index, first)
            | Self::HyperbolaFocus(reference, index, first) => {
                pair(point(*reference).minus(state.conic_focus(*index, *first)))
            }
            Self::CurveTangent(a, b, p) => {
                return state.contact_angle(*a, *b, point(*p), |_, sine| {
                    Residuals::equalities(ResidualValues::from_slice(&[sine]))
                });
            }
            Self::SplineAt(reference, index, parameter, bounded) => {
                return state.spline_incidence_at(point(*reference), *index, *parameter, *bounded);
            }
            Self::SmoothSplines(first, second, continuity) => {
                return state.smooth_splines(*first, *second, *continuity);
            }
            Self::Gap(gap, value) => return state.gap_residual(*gap, value / state.scale, None),
            Self::Refract(refraction) => return refraction.residual(state),
            Self::Tangent {
                pair,
                contact,
                bounded,
            } => return state.tangent(*pair, *contact, *bounded),
            Self::Fixed(pose) => {
                let mut rows = state.radii_residual(pose);
                for &(reference, target) in &pose.points {
                    let delta = state
                        .point(reference)
                        .minus(target.scaled(1.0 / state.scale));
                    rows.extend([delta.x, delta.y]);
                }
                rows
            }
            Self::Rigid(pose) => pose.residual(state),
            Self::FixPoint(p, target) => pair(point(*p).minus(target.scaled(1.0 / state.scale))),
            Self::Coincident(a, b) => pair(point(*a).minus(point(*b))),
            Self::Midpoint(p, a, b) => pair(point(*p).minus(point(*a).midpoint(point(*b)))),
            Self::ArcMidpoint(p, index) => pair(point(*p).minus(state.arc(*index).midpoint())),
            Self::CircularArc {
                index,
                default_counterclockwise,
                ..
            } => {
                let arc = state.arc(*index);
                let expected = arc.from.rotated(arc.sweep);
                let rows = Residuals::equalities(ResidualValues::from_slice(&[
                    arc.from.norm() - arc.to.norm(),
                    expected.angle_to(arc.to),
                ]));
                return if *default_counterclockwise {
                    rows.with_bounds([(-arc.sweep).max(0.0)])
                } else {
                    rows
                };
            }
            Self::Sweep(index, degrees) => {
                ResidualValues::from_slice(&[state.sweep(*index) - degrees.to_radians()])
            }
            Self::Extended { hit, guide, target } => {
                return state.extension_residual(*hit, *guide, *target);
            }
            Self::LineContinue(part, guide) => {
                let (start, end) = state.endpoints(*part);
                let (first, last) = state.endpoints(*guide);
                let direction = last.minus(first).unit();
                let mut rows = pair(start.minus(last));
                rows.push(direction.cross(end.minus(last)));
                return Residuals::equalities(rows)
                    .with_bounds([direction.dot(end.minus(start)).min(0.0)]);
            }
            Self::ArcContinue(part, guide) => {
                let part = state.arc(*part);
                let guide = state.arc(*guide);
                let mut rows = pair(part.center.minus(guide.center));
                let start = part
                    .center
                    .plus(part.from)
                    .minus(guide.center.plus(guide.to));
                rows.extend([start.x, start.y]);
                let travel = part.sweep * guide.sweep.signum();
                return Residuals::equalities(rows).with_bounds([
                    (-travel).max(0.0),
                    (travel + guide.sweep.abs() - std::f64::consts::TAU).max(0.0),
                ]);
            }
            Self::LineAlong(part, guide) => {
                let (start, end) = state.endpoints(*part);
                let (first, last) = state.endpoints(*guide);
                let edge = last.minus(first);
                let direction = edge.unit();
                let travel = direction.dot(end.minus(start));
                let start = start.minus(first);
                let end = end.minus(first);
                return Residuals::equalities(ResidualValues::from_slice(&[
                    direction.cross(start),
                    direction.cross(end),
                ]))
                .with_bounds([
                    direction.dot(start).min(0.0),
                    travel.min(0.0),
                    (direction.dot(end) - edge.norm()).max(0.0),
                ]);
            }
            Self::IntrinsicCurve(index) => return state.intrinsic_curve(*index),
            Self::CurveSweep(index, degrees) => {
                ResidualValues::from_slice(&[state.curve_sweep(*index) - degrees.to_radians()])
            }
            Self::SweepBound(index, direction, target) => {
                return Residuals::equalities(ResidualValues::new()).with_bounds([
                    direction.violation(-state.sweep(*index) - target.to_radians())
                ]);
            }
            Self::ArcBefore(first, second, index) => {
                let arc = state.arc(*index);
                let a = point(*first).minus(arc.center);
                let b = point(*second).minus(arc.center);
                let [a_phase, b_phase] = [a, b].map(|radial| arc.phase(radial));
                return Residuals::equalities(ResidualValues::from_slice(&[
                    a.norm() - arc.radius(),
                    b.norm() - arc.radius(),
                ]))
                .with_bounds([
                    (-a_phase).max(0.0),
                    (b_phase - arc.sweep.abs()).max(0.0),
                    (a_phase - b_phase + 1e-8).max(0.0),
                ]);
            }
            Self::ArcFrom(part, guide) | Self::ArcAlong(part, guide) => {
                let part = state.arc(*part);
                let guide = state.arc(*guide);
                let mut rows = pair(part.center.minus(guide.center));
                rows.push(part.radius() - guide.radius());
                let travel = part.sweep * guide.sweep.signum();
                let rows = Residuals::equalities(rows);
                if matches!(self, Self::ArcFrom(..)) {
                    return rows.with_bounds([(-travel).max(0.0)]);
                }
                let start = guide.phase(part.from);
                return rows.with_bounds([
                    (-start).max(0.0),
                    (-travel).max(0.0),
                    (start + travel - guide.sweep.abs()).max(0.0),
                ]);
            }
            Self::On(p, locus) => return state.incidence(point(*p), *locus),
            Self::CoordinateDifference(axis, a, b, value) => {
                let delta = point(*b).minus(point(*a));
                let component = match axis {
                    Axis::X => delta.x,
                    Axis::Y => delta.y,
                };
                ResidualValues::from_slice(&[component - value / state.scale])
            }
            Self::CollinearPoints(a, b, p) => {
                let a = point(*a);
                ResidualValues::from_slice(&[point(*b).minus(a).unit().cross(point(*p).minus(a))])
            }
            Self::CollinearLines(a, b) => {
                let (start, direction) = state.frame(Direction::Line(*a));
                let (p, q) = state.endpoints(*b);
                ResidualValues::from_slice(&[
                    direction.cross(p.minus(start)),
                    direction.cross(q.minus(start)),
                ])
            }
            Self::Symmetric(pairs, symmetry) => state.symmetry(pairs, *symmetry),
            Self::ArcSymmetric {
                pairs,
                symmetry,
                first,
                second,
                flips_direction,
            } => {
                let mut rows = state.symmetry(pairs, *symmetry);
                let sign = if *flips_direction { -1.0 } else { 1.0 };
                rows.push(state.sweep(*second) - sign * state.sweep(*first));
                rows
            }
        };
        Residuals::equalities(equalities)
    }
}

pub(super) struct Evaluation<'a, R = &'a [f64]> {
    pub sketch: &'a Sketch,
    pub scale: f64,
    pub values: R,
}

// Numerical refinement reads a parameter slice. Dependency tracing and
// partially fixed geometry use a callback without copying the parameters.
pub(super) trait ParameterValues {
    fn at(&self, index: usize) -> f64;
}

impl ParameterValues for &[f64] {
    fn at(&self, index: usize) -> f64 {
        self[index]
    }
}

impl ParameterValues for &dyn Fn(usize) -> f64 {
    fn at(&self, index: usize) -> f64 {
        self(index)
    }
}

#[derive(Clone, Copy)]
struct ArcSample {
    center: Position,
    from: Position,
    to: Position,
    sweep: f64,
}

impl ArcSample {
    fn radius(self) -> f64 {
        self.from.norm()
    }

    fn midpoint(self) -> Position {
        self.center.plus(self.from.rotated(self.sweep / 2.0))
    }

    // Unwrap around the midpoint to keep both endpoints continuous
    // during refinement, including across the angle branch cut.
    fn phase(self, radial: Position) -> f64 {
        let half_sweep = self.sweep / 2.0;
        half_sweep.abs() + self.from.rotated(half_sweep).angle_to(radial) * self.sweep.signum()
    }

    fn outside(self, radial: Position) -> f64 {
        outside_sweep(self.from, radial, self.sweep)
    }
}

#[derive(Clone, Copy)]
enum Contact {
    None,
    Line {
        point: Position,
        along: f64,
        length: f64,
        curve: RoundCurve,
        radial: Position,
    },
    Curves {
        point: Position,
        first: RoundCurve,
        first_radial: Position,
        second: RoundCurve,
        second_radial: Position,
    },
}

impl Contact {
    fn point(self) -> Option<Position> {
        match self {
            Self::None => None,
            Self::Line { point, .. } | Self::Curves { point, .. } => Some(point),
        }
    }

    fn arc_bounds(self, state: &Evaluation<'_, impl ParameterValues>) -> impl Iterator<Item = f64> {
        let bound = |curve, radial| match curve {
            RoundCurve::Circle(_) | RoundCurve::SupportingArc(_) => None,
            RoundCurve::Arc(index) => Some(state.arc(index).outside(radial)),
        };
        match self {
            Self::None => [None, None],
            Self::Line { curve, radial, .. } => [bound(curve, radial), None],
            Self::Curves {
                first,
                first_radial,
                second,
                second_radial,
                ..
            } => [bound(first, first_radial), bound(second, second_radial)],
        }
        .into_iter()
        .flatten()
    }
}

/// Measurement operands can read either normalized solver parameters or final geometry.
pub(super) trait Measurements {
    fn point(&self, reference: PointRef) -> Position;
    fn endpoints(&self, line: usize) -> (Position, Position);
    fn radius(&self, circle: usize) -> f64;
    fn arc_size(&self, index: usize) -> (f64, f64);
    fn ellipse_axis(&self, index: usize, axis: EllipseAxis) -> f64;
    fn conic_size(&self, index: usize, size: ConicSize) -> f64;

    fn frame(&self, direction: Direction) -> (Position, Position) {
        let origin = Position::new(0.0, 0.0);
        match direction {
            Direction::XAxis => (origin, Position::new(1.0, 0.0)),
            Direction::YAxis => (origin, Position::new(0.0, 1.0)),
            Direction::Line(line) => {
                let (a, b) = self.endpoints(line);
                (a, b.minus(a).unit())
            }
        }
    }

    fn measure(&self, measure: Measure) -> f64 {
        match measure {
            Measure::Length(index) => {
                let (a, b) = self.endpoints(index);
                b.minus(a).norm()
            }
            Measure::Distance(a, b) => self.point(b).minus(self.point(a)).norm(),
            Measure::Offset(point, direction) => {
                let (a, dir) = self.frame(direction);
                dir.cross(self.point(point).minus(a))
            }
            Measure::Projection(a, b, direction) => {
                let (_, dir) = self.frame(direction);
                dir.dot(self.point(b).minus(self.point(a)))
            }
            Measure::Radius(index) => self.radius(index),
            Measure::Diameter(index) => 2.0 * self.radius(index),
            Measure::ArcLength(index) => {
                let (radius, sweep) = self.arc_size(index);
                radius * sweep.abs()
            }
            Measure::ArcRadius(index) => self.arc_size(index).0,
            Measure::ArcDiameter(index) => 2.0 * self.arc_size(index).0,
            Measure::EllipseAxis(index, axis) => self.ellipse_axis(index, axis),
            Measure::ConicSize(index, size) => self.conic_size(index, size),
        }
    }

    fn angle(&self, angle: Angle) -> (f64, f64) {
        let (_, a) = self.frame(angle.from);
        let (_, b) = self.frame(angle.to);
        (a.dot(b), a.cross(b))
    }
}

impl<R: ParameterValues> Measurements for Evaluation<'_, R> {
    fn point(&self, reference: PointRef) -> Position {
        match reference.offset(self.sketch) {
            Some(offset) => Position::new(self.values.at(offset), self.values.at(offset + 1)),
            None => Position::new(0.0, 0.0),
        }
    }

    fn radius(&self, circle: usize) -> f64 {
        self.values.at(self.sketch.circle_offset(circle) + 2)
    }

    fn endpoints(&self, line: usize) -> (Position, Position) {
        let line = &self.sketch.lines[line];
        (
            self.point(PointRef::Point(line.start)),
            self.point(PointRef::Point(line.end)),
        )
    }

    fn arc_size(&self, index: usize) -> (f64, f64) {
        let arc = self.arc(index);
        (arc.radius(), arc.sweep)
    }

    fn ellipse_axis(&self, index: usize, axis: EllipseAxis) -> f64 {
        let ellipse = self.ellipse(index);
        match axis {
            EllipseAxis::Major => ellipse.major.norm(),
            EllipseAxis::Minor => ellipse.minor.norm(),
        }
    }

    fn conic_size(&self, index: usize, size: ConicSize) -> f64 {
        Evaluation::conic_size(self, index, size)
    }
}

impl Measurements for Geometry {
    fn point(&self, reference: PointRef) -> Position {
        match reference {
            PointRef::Point(index) => self.points[index].position,
            PointRef::Center(index) => self.circles[index].center,
            PointRef::Origin => Position::new(0.0, 0.0),
        }
    }

    fn endpoints(&self, line: usize) -> (Position, Position) {
        let line = &self.lines[line];
        (
            self.points[line.start].position,
            self.points[line.end].position,
        )
    }

    fn radius(&self, circle: usize) -> f64 {
        self.circles[circle].radius
    }

    fn arc_size(&self, index: usize) -> (f64, f64) {
        let arc = &self.arcs[index];
        (arc.radius, arc.sweep)
    }

    fn ellipse_axis(&self, index: usize, axis: EllipseAxis) -> f64 {
        match (&self.curves[index].shape, axis) {
            (CurveShape::Ellipse { major, .. }, EllipseAxis::Major) => major.norm(),
            (CurveShape::Ellipse { minor, .. }, EllipseAxis::Minor) => minor.norm(),
            _ => unreachable!("ellipse axis receiver checked by parser"),
        }
    }

    fn conic_size(&self, index: usize, size: ConicSize) -> f64 {
        match (&self.curves[index].shape, size) {
            (CurveShape::Parabola { quadratic, .. }, ConicSize::Focal) => quadratic.norm(),
            (CurveShape::Hyperbola { transverse, .. }, ConicSize::Transverse) => transverse.norm(),
            (CurveShape::Hyperbola { conjugate, .. }, ConicSize::Conjugate) => conjugate.norm(),
            _ => unreachable!("conic size receiver checked by parser"),
        }
    }
}

impl<R: ParameterValues> Evaluation<'_, R> {
    fn arc(&self, index: usize) -> ArcSample {
        let arc = &self.sketch.arcs[index];
        let center = self.point(PointRef::Point(arc.center));
        ArcSample {
            center,
            from: self.point(PointRef::Point(arc.start)).minus(center),
            to: self.point(PointRef::Point(arc.end)).minus(center),
            sweep: self.sweep(index),
        }
    }

    fn sweep(&self, index: usize) -> f64 {
        self.values.at(self.sketch.arc_offset(index))
    }

    fn symmetry(&self, pairs: &[(PointRef, PointRef)], symmetry: Symmetry) -> ResidualValues {
        let reflect = |point: Position| match symmetry {
            Symmetry::Central(center) => self.point(center).scaled(2.0).minus(point),
            Symmetry::Mirror(axis) => {
                let (start, direction) = self.frame(axis);
                let offset = point.minus(start);
                start
                    .plus(direction.scaled(2.0 * offset.dot(direction)))
                    .minus(offset)
            }
        };
        pairs
            .iter()
            .flat_map(|&(a, b)| {
                let delta = self.point(b).minus(reflect(self.point(a)));
                [delta.x, delta.y]
            })
            .collect()
    }

    fn curve(&self, curve: RoundCurve) -> (Position, f64) {
        match curve {
            RoundCurve::Circle(index) => (self.point(PointRef::Center(index)), self.radius(index)),
            RoundCurve::Arc(index) | RoundCurve::SupportingArc(index) => {
                let arc = self.arc(index);
                (arc.center, arc.radius())
            }
        }
    }

    fn radii_residual(&self, pose: &Pose) -> ResidualValues {
        pose.radii
            .iter()
            .map(|&(circle, radius)| self.radius(circle) - radius / self.scale)
            .collect()
    }

    fn angle_residual(&self, cos: f64, sin: f64, target: AngleTarget) -> ResidualValues {
        let (target_cos, target_sin) = match target {
            AngleTarget::Degrees(degrees) => {
                let (sin, cos) = degrees.to_radians().sin_cos();
                (cos, sin)
            }
            AngleTarget::Angle(angle) => self.angle(angle),
        };
        ResidualValues::from_slice(&[cos - target_cos, sin - target_sin])
    }

    fn tangent_direction(&self, locus: Locus, at: Position) -> Position {
        match locus {
            Locus::Curve(index) | Locus::SupportingCurve(index) => {
                self.curve_tangent(at, index, matches!(locus, Locus::Curve(_)))
            }
            Locus::Circle(circle) => {
                directed_tangent(at.minus(self.point(PointRef::Center(circle))), 1.0)
            }
            Locus::Arc(index) | Locus::SupportingArc(index) => {
                let arc = self.arc(index);
                directed_tangent(at.minus(arc.center), arc.sweep.signum())
            }
            _ => self.frame(locus.direction().expect("straight locus")).1,
        }
    }

    fn measure_target(&self, target: MeasureTarget) -> f64 {
        target.factor * target.measure.map_or(0.0, |rhs| self.measure(rhs))
            + target.offset / self.scale
    }

    fn contact_angle(
        &self,
        first: Locus,
        second: Locus,
        position: Position,
        angular: impl FnOnce(f64, f64) -> Residuals,
    ) -> Residuals {
        let a = self.tangent_direction(first, position);
        let b = self.tangent_direction(second, position);
        let angular = angular(a.dot(b), a.cross(b));
        let first = self.incidence(position, first);
        let second = self.incidence(position, second);
        let mut equalities = ResidualValues::from_slice(angular.equalities_slice());
        equalities.extend_from_slice(first.equalities_slice());
        equalities.extend_from_slice(second.equalities_slice());
        Residuals::equalities(equalities).with_bounds(
            first
                .bounds_slice()
                .iter()
                .chain(second.bounds_slice())
                .chain(angular.bounds_slice())
                .copied(),
        )
    }

    fn gap_residual(&self, gap: Gap, target: f64, direction: Option<BoundDirection>) -> Residuals {
        let (mut rows, contact) = self.clearance(gap);
        let mut bounds = ResidualValues::new();
        if let Some((_, curve, Side::Left | Side::Right)) = gap.line_curve() {
            bounds.push((rows[0] + self.curve(curve).1).min(0.0));
        }
        if let Some((first, second, CircleBranch::Internal)) = gap.round_pair() {
            bounds.push((self.curve(first).1 - self.curve(second).1).min(0.0));
        }
        bounds.extend(contact.arc_bounds(self));
        let delta = rows[0] - target;
        if let Some(direction) = direction {
            bounds.push(direction.violation(delta));
            rows.remove(0);
        } else {
            rows[0] = delta;
        }
        Residuals::equalities(rows).with_bounds(bounds)
    }

    fn clearance(&self, gap: Gap) -> (ResidualValues, Contact) {
        if let Some((line, curve, side)) = gap.line_curve() {
            let (a, b) = self.endpoints(line);
            let edge = b.minus(a);
            let direction = edge.unit();
            let (center, radius) = self.curve(curve);
            let relative = center.minus(a);
            let offset = direction.cross(relative);
            let sign = match side {
                Side::Either => offset.signum(),
                Side::Left => 1.0,
                Side::Right => -1.0,
            };
            let along = direction.dot(relative);
            return (
                ResidualValues::from_slice(&[sign * offset - radius]),
                Contact::Line {
                    point: a.plus(direction.scaled(along)),
                    along,
                    length: edge.norm(),
                    curve,
                    radial: Position::new(direction.y, -direction.x).scaled(sign),
                },
            );
        }
        if let Some((first, second, branch)) = gap.round_pair() {
            let (a, ra) = self.curve(first);
            let (b, rb) = self.curve(second);
            let delta = b.minus(a);
            let distance = delta.norm();
            let axis = if distance * self.scale <= 1e-9 {
                self.concentric_axis(first, second, branch)
            } else {
                delta.unit()
            };
            let (value, second_radial) = match branch {
                CircleBranch::External => (distance - ra - rb, axis.scaled(-1.0)),
                CircleBranch::Internal => (ra - rb - distance, axis),
            };
            return (
                ResidualValues::from_slice(&[value]),
                Contact::Curves {
                    point: a.plus(axis.scaled(ra)),
                    first,
                    first_radial: axis,
                    second,
                    second_radial,
                },
            );
        }
        let Gap::Lines { first, second } = gap else {
            unreachable!()
        };
        let (a, direction) = self.frame(Direction::Line(first));
        let (b, other) = self.frame(Direction::Line(second));
        (
            ResidualValues::from_slice(&[direction.cross(b.minus(a)), direction.cross(other)]),
            Contact::None,
        )
    }

    fn concentric_axis(
        &self,
        first: RoundCurve,
        second: RoundCurve,
        branch: CircleBranch,
    ) -> Position {
        let sign = if branch == CircleBranch::Internal {
            1.0
        } else {
            -1.0
        };
        let first = match first {
            RoundCurve::Arc(index) => Some(self.arc(index)),
            RoundCurve::Circle(_) | RoundCurve::SupportingArc(_) => None,
        };
        let second = match second {
            RoundCurve::Arc(index) => Some(self.arc(index)),
            RoundCurve::Circle(_) | RoundCurve::SupportingArc(_) => None,
        };
        // In a coincident-center branch the clearance has no preferred radial direction.
        // If both intervals overlap, at least one endpoint direction is shared.
        first
            .into_iter()
            .flat_map(|arc| [arc.from, arc.to])
            .chain(
                second
                    .into_iter()
                    .flat_map(|arc| [arc.from.scaled(sign), arc.to.scaled(sign)]),
            )
            .min_by(|a, b| {
                let violation = |radial: Position| {
                    first.map_or(0.0, |arc| arc.outside(radial))
                        + second.map_or(0.0, |arc| arc.outside(radial.scaled(sign)))
                };
                violation(*a).total_cmp(&violation(*b))
            })
            .map_or_else(|| Position::new(0.0, 0.0), Position::unit)
    }

    fn tangent(&self, pair: Gap, contact: Option<PointRef>, bounded: bool) -> Residuals {
        let (mut rows, witness) = self.clearance(pair);
        if let Some((reference, point)) = contact.zip(witness.point()) {
            let delta = self.point(reference).minus(point);
            rows.extend([delta.x, delta.y]);
        }
        let residual = Residuals::equalities(rows);
        let line_bounds = match witness {
            Contact::Line { along, length, .. } if bounded => {
                Some([along.min(0.0), (along - length).max(0.0)])
            }
            _ => None,
        };
        residual.with_bounds(
            line_bounds
                .into_iter()
                .flatten()
                .chain(witness.arc_bounds(self)),
        )
    }

    fn incidence(&self, point: Position, locus: Locus) -> Residuals {
        let equalities = match locus {
            Locus::Curve(index) | Locus::SupportingCurve(index) => {
                return self.curve_incidence(point, index, matches!(locus, Locus::Curve(_)));
            }
            Locus::Circle(circle) => {
                let center = self.point(PointRef::Center(circle));
                ResidualValues::from_slice(&[point.minus(center).norm() - self.radius(circle)])
            }
            Locus::Arc(index) | Locus::SupportingArc(index) => {
                let arc = self.arc(index);
                let radial = point.minus(arc.center);
                let rows = Residuals::equalities(ResidualValues::from_slice(&[
                    radial.norm() - arc.radius()
                ]));
                return rows
                    .with_bounds(matches!(locus, Locus::Arc(_)).then(|| arc.outside(radial)));
            }
            Locus::Segment(line) => {
                let (a, b) = self.endpoints(line);
                let edge = b.minus(a);
                let direction = edge.unit();
                let delta = point.minus(a);
                let along = direction.dot(delta);
                return Residuals::equalities(ResidualValues::from_slice(
                    &[direction.cross(delta)],
                ))
                .with_bounds([along.min(0.0), (along - edge.norm()).max(0.0)]);
            }
            _ => {
                let (start, direction) = self.frame(locus.direction().expect("straight locus"));
                ResidualValues::from_slice(&[direction.cross(point.minus(start))])
            }
        };
        Residuals::equalities(equalities)
    }
}

pub(super) fn coincident_vertices(sketch: &Sketch) -> Vec<usize> {
    fn root(parents: &[usize], mut index: usize) -> usize {
        while parents[index] != index {
            index = parents[index];
        }
        index
    }

    let mut parents: Vec<_> = (0..=PointRef::Origin.slot(sketch)).collect();
    let mut join = |a: PointRef, b: PointRef| {
        let a = root(&parents, a.slot(sketch));
        let b = root(&parents, b.slot(sketch));
        parents[a.max(b)] = a.min(b);
    };
    for constraint in sketch
        .active_constraints()
        .filter(|constraint| !constraint.soft)
    {
        let (a, b) = match constraint.relation {
            Relation::Planar(Planar::Coincident(a, b)) => (a, b),
            Relation::Planar(Planar::Extended {
                hit,
                target: ExtensionTarget::Point(point),
                ..
            }) => (hit, point),
            Relation::Planar(Planar::LineContinue(part, guide)) => (
                PointRef::Point(sketch.lines[part].start),
                PointRef::Point(sketch.lines[guide].end),
            ),
            Relation::Planar(Planar::ArcContinue(part, guide)) => (
                PointRef::Point(sketch.arcs[part].start),
                PointRef::Point(sketch.arcs[guide].end),
            ),
            Relation::Planar(Planar::SmoothSplines(first, second, _)) => {
                let [_, end] = sketch.curves[first].definition.endpoints().unwrap();
                let [start, _] = sketch.curves[second].definition.endpoints().unwrap();
                (PointRef::Point(end), PointRef::Point(start))
            }
            Relation::Planar(Planar::Refract(refraction)) => {
                join(
                    PointRef::Point(sketch.lines[refraction.incident].end),
                    refraction.contact,
                );
                join(
                    PointRef::Point(sketch.lines[refraction.refracted].start),
                    refraction.contact,
                );
                continue;
            }
            Relation::Center(circle, point) => (PointRef::Center(circle), PointRef::Point(point)),
            _ => continue,
        };
        join(a, b);
    }
    (0..parents.len())
        .map(|index| root(&parents, index))
        .collect()
}
