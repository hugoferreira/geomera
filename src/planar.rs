//! Typed operands and residuals for planar sketch relations.
use super::*;
use std::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(super) enum Planar {
    FixPoint(PointRef, Position),
    Coincident(PointRef, PointRef),
    Midpoint(PointRef, PointRef, PointRef),
    On(PointRef, Locus),
    CoordinateDifference(Axis, PointRef, PointRef, f64),
    CollinearPoints(PointRef, PointRef, PointRef),
    CollinearLines(usize, usize),
    Symmetric(Vec<(PointRef, PointRef)>, Symmetry),
    Measure(Measure, MeasureTarget),
    Angle(Angle, AngleTarget),
}

impl Planar {
    pub(super) fn equality_rows(&self, total: usize) -> usize {
        match self {
            Self::On(_, Locus::Segment(_)) => 1,
            _ => total,
        }
    }

    pub(super) fn dimension_scale(&self) -> Option<f64> {
        if let Self::Measure(_, target) = self {
            return (target.offset.abs() >= 1e-6).then_some(target.offset.abs());
        }
        None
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
                let (a, b) = state.angle(*angle);
                let (target_cos, target_sin) = match *target {
                    AngleTarget::Degrees(degrees) => {
                        let (sin, cos) = degrees.to_radians().sin_cos();
                        (cos, sin)
                    }
                    AngleTarget::Angle(rhs) => state.angle(rhs),
                };
                vec![a - target_cos, b - target_sin]
            }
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
