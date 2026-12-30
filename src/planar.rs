//! Typed operands and residuals for planar sketch relations.
use super::*;
use std::cell::RefCell;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
pub(super) enum Symmetry {
    Mirror(Locus),
    Central(PointRef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(super) enum Measure {
    Length(usize),
    Distance(PointRef, PointRef),
    Offset(PointRef, Locus),
    Projection(PointRef, PointRef, Locus),
    Radius(usize),
    Diameter(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(super) struct MeasureTarget {
    pub measure: Option<Measure>,
    pub factor: f64,
    pub offset: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Angle {
    pub from: Locus,
    pub to: Locus,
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

    fn residual(&self, state: &Evaluation<'_>) -> Vec<f64> {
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

    fn valid(&self, state: &Evaluation<'_>) -> bool {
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
    On(PointRef, Locus),
    CoordinateDifference(Axis, PointRef, PointRef, f64),
    CollinearPoints(PointRef, PointRef, PointRef),
    CollinearLines(usize, usize),
    Symmetric(Vec<(PointRef, PointRef)>, Symmetry),
    Measure(Measure, MeasureTarget),
    Angle(Angle, AngleTarget),
    ContactAngle(Locus, Locus, PointRef, AngleTarget),
    Gap(Gap, f64),
    Tangent {
        pair: Gap,
        contact: Option<PointRef>,
        bounded: bool,
    },
}

impl Planar {
    pub(super) fn equality_rows(&self, total: usize) -> usize {
        match self {
            Self::On(_, Locus::Segment(_)) => 1,
            Self::ContactAngle(a, b, _, _) => {
                total
                    - 2 * usize::from(matches!(a, Locus::Segment(_)))
                    - 2 * usize::from(matches!(b, Locus::Segment(_)))
            }
            Self::Gap(
                Gap::LineCircle {
                    side: Side::Left | Side::Right,
                    ..
                },
                _,
            )
            | Self::Gap(
                Gap::Circles {
                    branch: CircleBranch::Internal,
                    ..
                },
                _,
            ) => total - 1,
            Self::Tangent {
                pair: Gap::LineCircle { .. },
                bounded: true,
                ..
            } => total - 2,
            _ => total,
        }
    }

    pub(super) fn dimension_scale(&self) -> Option<f64> {
        let value = match self {
            Self::Measure(_, target) => target.offset,
            Self::Gap(_, gap) => *gap,
            _ => return None,
        };
        (value.abs() >= 1e-6).then_some(value.abs())
    }

    pub(super) fn valid(&self, state: &Evaluation<'_>) -> bool {
        match *self {
            Self::Tangent {
                pair:
                    Gap::Circles {
                        first,
                        second,
                        branch: CircleBranch::Internal,
                    },
                ..
            } => {
                state.radius(first) > state.radius(second)
                    && state
                        .point(PointRef::Center(first))
                        .minus(state.point(PointRef::Center(second)))
                        .norm()
                        * state.scale
                        > 1e-9
            }
            Self::Rigid(ref pose) => pose.valid(state),
            _ => true,
        }
    }

    pub(super) fn parameters(&self, sketch: &Sketch) -> Vec<usize> {
        // Every operand is read through this accessor, including those in inactive bounds.
        let parameters = RefCell::new(Vec::new());
        self.residual(&Evaluation {
            sketch,
            scale: 1.0,
            read: &|index| {
                parameters.borrow_mut().push(index);
                0.0
            },
        });
        parameters.into_inner()
    }

    pub(super) fn residual(&self, state: &Evaluation<'_>) -> Vec<f64> {
        let point = |reference| state.point(reference);
        let pair = |p: Position| vec![p.x, p.y];
        match self {
            Self::Measure(Measure::Distance(a, b), target)
                if target.measure.is_none() && target.offset == 0.0 =>
            {
                pair(point(*b).minus(point(*a)))
            }
            Self::Measure(measure, target) => {
                let value = target.measure.map_or(0.0, |rhs| state.measure(rhs));
                vec![state.measure(*measure) - target.factor * value - target.offset / state.scale]
            }
            Self::Angle(angle, target) => {
                let (cos, sin) = state.angle(*angle);
                state.angle_residual(cos, sin, *target)
            }
            Self::ContactAngle(a, b, p, target) => {
                let p = point(*p);
                let a_tangent = state.tangent_direction(*a, p);
                let b_tangent = state.tangent_direction(*b, p);
                let mut rows = state.angle_residual(
                    a_tangent.dot(b_tangent),
                    a_tangent.cross(b_tangent),
                    *target,
                );
                let a_rows = state.incidence(p, *a);
                let b_rows = state.incidence(p, *b);
                rows.extend([a_rows[0], b_rows[0]]);
                rows.extend(&a_rows[1..]);
                rows.extend(&b_rows[1..]);
                rows
            }
            Self::Gap(gap, value) => {
                let mut rows = state.gap(*gap);
                match *gap {
                    Gap::LineCircle {
                        circle,
                        side: Side::Left | Side::Right,
                        ..
                    } => {
                        rows.push((rows[0] + state.radius(circle)).min(0.0));
                    }
                    Gap::Circles {
                        first,
                        second,
                        branch: CircleBranch::Internal,
                    } => {
                        rows.push((state.radius(first) - state.radius(second)).min(0.0));
                    }
                    _ => {}
                }
                rows[0] -= value / state.scale;
                rows
            }
            Self::Tangent {
                pair,
                contact,
                bounded,
            } => state.tangent(*pair, *contact, *bounded),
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
            Self::On(p, locus) => state.incidence(point(*p), *locus),
            Self::CoordinateDifference(axis, a, b, value) => {
                let delta = point(*b).minus(point(*a));
                let component = match axis {
                    Axis::X => delta.x,
                    Axis::Y => delta.y,
                };
                vec![component - value / state.scale]
            }
            Self::CollinearPoints(a, b, p) => {
                let a = point(*a);
                vec![point(*b).minus(a).unit().cross(point(*p).minus(a))]
            }
            Self::CollinearLines(a, b) => {
                let (start, direction) = state.frame(Locus::Line(*a));
                let (p, q) = state.endpoints(*b);
                vec![
                    direction.cross(p.minus(start)),
                    direction.cross(q.minus(start)),
                ]
            }
            Self::Symmetric(pairs, symmetry) => {
                let reflect = |p: Position| match *symmetry {
                    Symmetry::Central(center) => point(center).scaled(2.0).minus(p),
                    Symmetry::Mirror(locus) => {
                        let (start, direction) = state.frame(locus);
                        let offset = p.minus(start);
                        start
                            .plus(direction.scaled(2.0 * offset.dot(direction)))
                            .minus(offset)
                    }
                };
                pairs
                    .iter()
                    .flat_map(|&(a, b)| pair(point(b).minus(reflect(point(a)))))
                    .collect()
            }
        }
    }
}

pub(super) struct Evaluation<'a> {
    pub sketch: &'a Sketch,
    pub scale: f64,
    pub read: &'a dyn Fn(usize) -> f64,
}

impl Evaluation<'_> {
    fn point(&self, reference: PointRef) -> Position {
        match reference.offset(self.sketch) {
            Some(offset) => Position::new((self.read)(offset), (self.read)(offset + 1)),
            None => Position::new(0.0, 0.0),
        }
    }

    fn radius(&self, circle: usize) -> f64 {
        (self.read)(self.sketch.circle_offset(circle) + 2)
    }

    fn radii_residual(&self, pose: &Pose) -> Vec<f64> {
        pose.radii
            .iter()
            .map(|&(circle, radius)| self.radius(circle) - radius / self.scale)
            .collect()
    }

    fn endpoints(&self, line: usize) -> (Position, Position) {
        let line = &self.sketch.lines[line];
        (
            self.point(PointRef::Point(line.start)),
            self.point(PointRef::Point(line.end)),
        )
    }

    fn frame(&self, locus: Locus) -> (Position, Position) {
        let origin = Position::new(0.0, 0.0);
        match locus {
            Locus::XAxis => (origin, Position::new(1.0, 0.0)),
            Locus::YAxis => (origin, Position::new(0.0, 1.0)),
            Locus::Line(line) | Locus::Segment(line) => {
                let (a, b) = self.endpoints(line);
                (a, b.minus(a).unit())
            }
            Locus::Circle(_) => unreachable!("a circle has no supporting line"),
        }
    }

    fn measure(&self, measure: Measure) -> f64 {
        match measure {
            Measure::Length(index) => {
                let (a, b) = self.endpoints(index);
                b.minus(a).norm()
            }
            Measure::Distance(a, b) => self.point(b).minus(self.point(a)).norm(),
            Measure::Offset(point, locus) => {
                let (a, dir) = self.frame(locus);
                dir.cross(self.point(point).minus(a))
            }
            Measure::Projection(a, b, locus) => {
                let (_, dir) = self.frame(locus);
                dir.dot(self.point(b).minus(self.point(a)))
            }
            Measure::Radius(index) => self.radius(index),
            Measure::Diameter(index) => 2.0 * self.radius(index),
        }
    }

    fn angle(&self, angle: Angle) -> (f64, f64) {
        let (_, a) = self.frame(angle.from);
        let (_, b) = self.frame(angle.to);
        (a.dot(b), a.cross(b))
    }

    fn angle_residual(&self, cos: f64, sin: f64, target: AngleTarget) -> Vec<f64> {
        let (target_cos, target_sin) = match target {
            AngleTarget::Degrees(degrees) => {
                let (sin, cos) = degrees.to_radians().sin_cos();
                (cos, sin)
            }
            AngleTarget::Angle(angle) => self.angle(angle),
        };
        vec![cos - target_cos, sin - target_sin]
    }

    fn tangent_direction(&self, locus: Locus, at: Position) -> Position {
        match locus {
            Locus::Circle(circle) => {
                let radial = at.minus(self.point(PointRef::Center(circle))).unit();
                Position::new(-radial.y, radial.x)
            }
            _ => self.frame(locus).1,
        }
    }

    fn gap(&self, gap: Gap) -> Vec<f64> {
        match gap {
            Gap::Lines { first, second } => {
                let (a, direction) = self.frame(Locus::Line(first));
                let (b, other) = self.frame(Locus::Line(second));
                vec![direction.cross(b.minus(a)), direction.cross(other)]
            }
            Gap::LineCircle { line, circle, side } => {
                let (a, direction) = self.frame(Locus::Line(line));
                let offset = direction.cross(self.point(PointRef::Center(circle)).minus(a));
                let offset = match side {
                    Side::Either => offset.abs(),
                    Side::Left => offset,
                    Side::Right => -offset,
                };
                vec![offset - self.radius(circle)]
            }
            Gap::Circles {
                first,
                second,
                branch,
            } => {
                let a = self.point(PointRef::Center(first));
                let b = self.point(PointRef::Center(second));
                let distance = b.minus(a).norm();
                vec![match branch {
                    CircleBranch::External => distance - self.radius(first) - self.radius(second),
                    CircleBranch::Internal => self.radius(first) - self.radius(second) - distance,
                }]
            }
        }
    }

    fn tangent(&self, pair: Gap, contact: Option<PointRef>, bounded: bool) -> Vec<f64> {
        let mut rows = self.gap(pair);
        match pair {
            Gap::LineCircle { line, circle, .. } => {
                let (a, b) = self.endpoints(line);
                let edge = b.minus(a);
                let dir = edge.unit();
                let along = dir.dot(self.point(PointRef::Center(circle)).minus(a));
                if let Some(point) = contact {
                    let delta = self.point(point).minus(a.plus(dir.scaled(along)));
                    rows.extend([delta.x, delta.y]);
                }
                if bounded {
                    rows.extend([along.min(0.0), (along - edge.norm()).max(0.0)]);
                }
            }
            Gap::Circles { first, second, .. } => {
                if let Some(point) = contact {
                    let a = self.point(PointRef::Center(first));
                    let b = self.point(PointRef::Center(second));
                    let delta = self
                        .point(point)
                        .minus(a.plus(b.minus(a).unit().scaled(self.radius(first))));
                    rows.extend([delta.x, delta.y]);
                }
            }
            Gap::Lines { .. } => unreachable!("line-line tangency uses collinearity"),
        }
        rows
    }

    fn incidence(&self, point: Position, locus: Locus) -> Vec<f64> {
        match locus {
            Locus::Circle(circle) => {
                let center = self.point(PointRef::Center(circle));
                vec![point.minus(center).norm() - self.radius(circle)]
            }
            Locus::Segment(line) => {
                let (a, b) = self.endpoints(line);
                let edge = b.minus(a);
                let direction = edge.unit();
                let delta = point.minus(a);
                let along = direction.dot(delta);
                vec![
                    direction.cross(delta),
                    along.min(0.0),
                    (along - edge.norm()).max(0.0),
                ]
            }
            _ => {
                let (start, direction) = self.frame(locus);
                vec![direction.cross(point.minus(start))]
            }
        }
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
    for constraint in sketch
        .constraints
        .iter()
        .filter(|constraint| !constraint.soft)
    {
        let (a, b) = match constraint.relation {
            Relation::Planar(Planar::Coincident(a, b)) => (a, b),
            Relation::Center(circle, point) => (PointRef::Center(circle), PointRef::Point(point)),
            _ => continue,
        };
        let a = root(&parents, a.slot(sketch));
        let b = root(&parents, b.slot(sketch));
        parents[a.max(b)] = a.min(b);
    }
    (0..parents.len())
        .map(|index| root(&parents, index))
        .collect()
}
