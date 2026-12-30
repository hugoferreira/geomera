//! Resolve constraint operands and lower source forms into the typed IR.
use super::{Entity, syntax};
use crate::{Diagnostic, Planar, Position, Relation, Sketch, planar};
use planar::{
    Angle, AngleTarget, Axis, CircleBranch, Gap, Locus, Measure, MeasureTarget, PointRef, Pose,
    RigidPose, Side, Symmetry,
};
use std::collections::{HashMap, HashSet};

pub(super) struct OperandReader<'a> {
    pub(super) entities: &'a HashMap<String, Entity>,
    pub(super) sketch: &'a Sketch,
    pub(super) line: usize,
}

impl OperandReader<'_> {
    fn error(&self, message: impl Into<String>) -> Diagnostic {
        syntax(self.line, message)
    }

    fn segment(&self, name: &str) -> Result<usize, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Line(index)) => Ok(*index),
            _ => Err(self.error(format!("expected a declared line named '{name}'"))),
        }
    }

    fn circle(&self, name: &str) -> Result<usize, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Circle(index)) => Ok(*index),
            _ => Err(self.error(format!("expected a declared circle named '{name}'"))),
        }
    }

    fn point_ref(&self, name: &str) -> Result<PointRef, Diagnostic> {
        if let Some(name) = name.strip_suffix(".center") {
            return Ok(PointRef::Center(self.circle(name)?));
        }
        if let Some((line, endpoint @ ("start" | "end"))) = name.rsplit_once('.') {
            let line = &self.sketch.lines[self.segment(line)?];
            return Ok(PointRef::Point(if endpoint == "start" {
                line.start
            } else {
                line.end
            }));
        }
        if let Some(Entity::Point(index)) = self.entities.get(name) {
            return Ok(PointRef::Point(*index));
        }
        if name == "origin" {
            return Ok(PointRef::Origin);
        }
        Err(self.error(format!("expected a point reference, got '{name}'")))
    }

    fn supporting_line(&self, name: &str) -> Result<Locus, Diagnostic> {
        Ok(match (name, self.entities.get(name)) {
            ("x_axis", None) => Locus::XAxis,
            ("y_axis", None) => Locus::YAxis,
            _ => Locus::Line(self.segment(name)?),
        })
    }

    fn locus(&self, name: &str) -> Result<Locus, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Line(index)) => Ok(Locus::Segment(*index)),
            Some(Entity::Circle(index)) => Ok(Locus::Circle(*index)),
            _ => self.supporting_line(name),
        }
    }

    fn number(&self, text: &str) -> Result<f64, Diagnostic> {
        text.parse::<f64>()
            .ok()
            .filter(|number| number.abs() <= 1e9)
            .ok_or_else(|| {
                self.error(format!(
                    "expected a finite number within ±1e9, got '{text}'"
                ))
            })
    }

    fn dimension(&self, text: &str) -> Result<f64, Diagnostic> {
        let number = self.number(text)?;
        if number < 1e-6 {
            return Err(self.error("dimensions must be at least 0.000001"));
        }
        Ok(number)
    }

    fn symmetric(
        &self,
        a: &str,
        b: &str,
        symmetry: Symmetry,
        reversed: bool,
    ) -> Result<Planar, Diagnostic> {
        match (self.entities.get(a), self.entities.get(b)) {
            (Some(Entity::Line(a)), Some(Entity::Line(b))) => {
                let (a, b) = (&self.sketch.lines[*a], &self.sketch.lines[*b]);
                let [start, end] = if reversed {
                    [b.end, b.start]
                } else {
                    [b.start, b.end]
                };
                Ok(Planar::Symmetric(
                    vec![
                        (PointRef::Point(a.start), PointRef::Point(start)),
                        (PointRef::Point(a.end), PointRef::Point(end)),
                    ],
                    symmetry,
                ))
            }
            _ if reversed => Err(self.error("'reversed' requires two lines")),
            _ => Ok(Planar::Symmetric(
                vec![(self.point_ref(a)?, self.point_ref(b)?)],
                symmetry,
            )),
        }
    }

    fn measure(&self, tokens: &[&str]) -> Result<Measure, Diagnostic> {
        let p = |name| self.point_ref(name);
        Ok(match tokens {
            ["length", name] => Measure::Length(self.segment(name)?),
            ["distance", point] => Measure::Distance(PointRef::Origin, p(point)?),
            ["distance", a, b]
                if matches!(self.entities.get(*b), Some(Entity::Line(_)))
                    || (matches!(*b, "x_axis" | "y_axis") && !self.entities.contains_key(*b)) =>
            {
                Measure::Offset(p(a)?, self.supporting_line(b)?)
            }
            ["distance", a, b] => Measure::Distance(p(a)?, p(b)?),
            ["distance", a, b, "along", axis] => {
                Measure::Projection(p(a)?, p(b)?, self.supporting_line(axis)?)
            }
            [property] if property.ends_with(".radius") => {
                Measure::Radius(self.circle(property.strip_suffix(".radius").unwrap())?)
            }
            [property] if property.ends_with(".diameter") => {
                Measure::Diameter(self.circle(property.strip_suffix(".diameter").unwrap())?)
            }
            _ => return Err(self.error("expected a length, distance, radius or diameter")),
        })
    }

    fn target_measure(&self, tokens: &[&str]) -> Result<MeasureTarget, Diagnostic> {
        let (tokens, factor) = match tokens {
            [factor, "*", rest @ ..] => (rest, self.number(factor)?),
            _ => (tokens, 1.0),
        };
        let (tokens, offset) = match tokens {
            [rest @ .., "+", value] => (rest, self.number(value)?),
            [rest @ .., "-", value] => (rest, -self.number(value)?),
            _ => (tokens, 0.0),
        };
        Ok(MeasureTarget {
            measure: Some(self.measure(tokens)?),
            factor,
            offset,
        })
    }

    fn measure_relation(&self, lhs: &[&str], rhs: &[&str]) -> Result<Relation, Diagnostic> {
        let measure = self.measure(lhs)?;
        let target = match rhs {
            [number] if !number.ends_with(".radius") && !number.ends_with(".diameter") => {
                match measure {
                    Measure::Length(line) => {
                        return Ok(Relation::Length(line, self.dimension(number)?));
                    }
                    Measure::Diameter(circle) => {
                        return Ok(Relation::Diameter(circle, self.dimension(number)?));
                    }
                    Measure::Radius(circle) => {
                        return Ok(Relation::Diameter(circle, 2.0 * self.dimension(number)?));
                    }
                    _ => {}
                }
                let value = self.number(number)?;
                if matches!(measure, Measure::Distance(..)) && value < 0.0 {
                    return Err(self.error("point distance must be nonnegative"));
                }
                MeasureTarget {
                    measure: None,
                    factor: 0.0,
                    offset: value,
                }
            }
            tokens => self.target_measure(tokens)?,
        };
        Ok(Relation::Planar(Planar::Measure(measure, target)))
    }

    fn angle(&self, tokens: &[&str]) -> Result<Angle, Diagnostic> {
        let (from, to) = match tokens {
            ["angle", to] => (Locus::XAxis, *to),
            ["angle", from, to] => (self.supporting_line(from)?, *to),
            _ => return Err(self.error("expected an angle with one or two directions")),
        };
        Ok(Angle {
            from,
            to: self.supporting_line(to)?,
        })
    }

    fn angle_relation(&self, lhs: &[&str], rhs: &[&str]) -> Result<Relation, Diagnostic> {
        let target = match rhs {
            [number] => AngleTarget::Degrees(self.number(number)?.rem_euclid(360.0)),
            tokens => AngleTarget::Angle(self.angle(tokens)?),
        };
        let relation = match lhs {
            ["angle", a, b, "at", p] => {
                Planar::ContactAngle(self.locus(a)?, self.locus(b)?, self.point_ref(p)?, target)
            }
            _ => Planar::Angle(self.angle(lhs)?, target),
        };
        Ok(Relation::Planar(relation))
    }

    fn gap(&self, operands: &[&str]) -> Result<Gap, Diagnostic> {
        let [a, b, modifiers @ ..] = operands else {
            return Err(self.error("expected two lines or circles"));
        };
        match (self.entities.get(*a), self.entities.get(*b)) {
            (Some(Entity::Line(first)), Some(Entity::Line(second))) if modifiers.is_empty() => {
                Ok(Gap::Lines {
                    first: *first,
                    second: *second,
                })
            }
            (Some(Entity::Line(line)), Some(Entity::Circle(circle)))
            | (Some(Entity::Circle(circle)), Some(Entity::Line(line))) => {
                let side = match modifiers {
                    [] => Side::Either,
                    ["left"] => Side::Left,
                    ["right"] => Side::Right,
                    _ => return Err(self.error("expected optional 'left' or 'right'")),
                };
                Ok(Gap::LineCircle {
                    line: *line,
                    circle: *circle,
                    side,
                })
            }
            (Some(Entity::Circle(first)), Some(Entity::Circle(second))) if first != second => {
                let branch = match modifiers {
                    ["external"] => CircleBranch::External,
                    ["internal"] => CircleBranch::Internal,
                    _ => {
                        return Err(self.error("expected 'external' or 'internal' between circles"));
                    }
                };
                Ok(Gap::Circles {
                    first: *first,
                    second: *second,
                    branch,
                })
            }
            _ => Err(self.error("expected a compatible pair of distinct lines or circles")),
        }
    }

    fn tangent(&self, operands: &[&str]) -> Result<Planar, Diagnostic> {
        let (operands, bounded) = match operands {
            ["supporting", rest @ ..] => (rest, false),
            tokens => (tokens, true),
        };
        let (operands, contact) = match operands {
            [rest @ .., "at", point] => (rest, Some(self.point_ref(point)?)),
            tokens => (tokens, None),
        };
        let pair = self.gap(operands)?;
        match pair {
            Gap::Lines { .. } => return Err(self.error("use 'collinear' for two lines")),
            Gap::Circles { .. } if !bounded => {
                return Err(self.error("'supporting' requires a line"));
            }
            _ => {}
        }
        Ok(Planar::Tangent {
            pair,
            contact,
            bounded,
        })
    }

    fn position(&self, x: &str, y: &str) -> Result<Position, Diagnostic> {
        Ok(Position::new(self.number(x)?, self.number(y)?))
    }

    fn fixed(&self, name: &str, values: &[&str]) -> Result<Planar, Diagnostic> {
        let mut pose = Pose::default();
        match values {
            ["(", x, ",", y, ")", "--", "(", u, ",", v, ")"] => {
                let line = &self.sketch.lines[self.segment(name)?];
                let a = self.position(x, y)?;
                let b = self.position(u, v)?;
                if b.minus(a).norm() <= 1e-9 {
                    return Err(self.error("a fixed line must have distinct endpoints"));
                }
                pose.points = vec![
                    (PointRef::Point(line.start), a),
                    (PointRef::Point(line.end), b),
                ];
            }
            ["(", x, ",", y, ")", "radius", radius] => {
                let circle = self.circle(name)?;
                pose.points
                    .push((PointRef::Center(circle), self.position(x, y)?));
                pose.radii.push((circle, self.dimension(radius)?));
            }
            _ => {
                return Err(self.error("expected two line endpoints or a circle center and radius"));
            }
        }
        Ok(Planar::Fixed(pose))
    }

    pub(super) fn rigid(&self, members: &[(usize, Vec<&str>)]) -> Result<Relation, Diagnostic> {
        let mut pose = Pose::default();
        let mut points = HashSet::new();
        let mut radii = HashMap::new();
        for (line, member) in members {
            let reader = Self {
                line: *line,
                ..*self
            };
            match member.as_slice() {
                [name, "=", "(", x, ",", y, ")"] => {
                    let point = reader.point_ref(name)?;
                    if point == PointRef::Origin {
                        return Err(reader.error(
                            "a rigid group member must be a declared point, endpoint or center",
                        ));
                    }
                    if !points.insert(point) {
                        return Err(reader.error(format!("duplicate rigid group point '{name}'")));
                    }
                    pose.points.push((point, reader.position(x, y)?));
                }
                [property, "=", value]
                    if property.ends_with(".radius") || property.ends_with(".diameter") =>
                {
                    let (name, kind) = property.rsplit_once('.').unwrap();
                    let circle = reader.circle(name)?;
                    if radii.insert(circle, *line).is_some() {
                        return Err(
                            reader.error(format!("duplicate rigid group size for '{name}'"))
                        );
                    }
                    let size = reader.dimension(value)?;
                    pose.radii
                        .push((circle, if kind == "diameter" { size / 2.0 } else { size }));
                }
                _ => {
                    return Err(
                        reader.error("expected a point assignment or circle size in a rigid group")
                    );
                }
            }
        }
        if pose.points.is_empty() {
            return Err(self.error("a rigid group needs at least one reference point"));
        }
        for &(circle, _) in &pose.radii {
            if !points.contains(&PointRef::Center(circle)) {
                let name = &self.sketch.circles[circle].name;
                return Err(syntax(
                    radii[&circle],
                    format!("a rigid group must give '{name}.center' as well as its size"),
                ));
            }
        }
        Ok(Relation::Planar(Planar::Rigid(RigidPose::new(pose))))
    }

    pub(super) fn relation(&self, tokens: &[&str]) -> Result<Relation, Diagnostic> {
        if let Some(equal) = tokens.iter().position(|token| *token == "=") {
            let (lhs, rhs) = (&tokens[..equal], &tokens[equal + 1..]);
            match lhs {
                ["gap", _, ..] => {
                    let [value] = rhs else {
                        return Err(self.error("expected a numeric gap"));
                    };
                    return Ok(Relation::Planar(Planar::Gap(
                        self.gap(&lhs[1..])?,
                        self.number(value)?,
                    )));
                }
                ["angle", _, ..] => return self.angle_relation(lhs, rhs),
                ["length" | "distance", _, ..] => return self.measure_relation(lhs, rhs),
                [property] if property.ends_with(".radius") || property.ends_with(".diameter") => {
                    return self.measure_relation(lhs, rhs);
                }
                _ => {}
            }
        }
        let p = |name| self.point_ref(name);
        let line = |name| self.segment(name);
        let fixed = |target: PointRef, position| match target {
            PointRef::Point(index) => Relation::Fix(index, position),
            _ => Relation::Planar(Planar::FixPoint(target, position)),
        };
        let relation = match tokens {
            [point, "=", "origin"] => return Ok(fixed(p(point)?, Position::new(0.0, 0.0))),
            [point, "=", "(", x, ",", y, ")"] => {
                return Ok(fixed(p(point)?, self.position(x, y)?));
            }
            ["horizontal", name] => return Ok(Relation::Horizontal(line(name)?)),
            ["vertical", name] => return Ok(Relation::Vertical(line(name)?)),
            ["parallel", a, b] => return Ok(Relation::Parallel(line(a)?, line(b)?)),
            ["perpendicular", a, b] => return Ok(Relation::Perpendicular(line(a)?, line(b)?)),
            ["length", name, ">=", value] => {
                return Ok(Relation::MinLength(line(name)?, self.dimension(value)?));
            }
            [target, "=", "midpoint", "(", a, ",", b, ")"] => match (p(target)?, p(a)?, p(b)?) {
                (PointRef::Center(circle), PointRef::Point(a), PointRef::Point(b)) => {
                    return Ok(Relation::Midpoint(circle, a, b));
                }
                (target, a, b) => Planar::Midpoint(target, a, b),
            },
            [attribute, "=", value] if attribute.ends_with(".x") || attribute.ends_with(".y") => {
                let (point, axis) = attribute.rsplit_once('.').unwrap();
                Planar::CoordinateDifference(
                    if axis == "x" { Axis::X } else { Axis::Y },
                    PointRef::Origin,
                    p(point)?,
                    self.number(value)?,
                )
            }
            [a, "=", b] => match (p(a)?, p(b)?) {
                (PointRef::Center(circle), PointRef::Point(point)) => {
                    return Ok(Relation::Center(circle, point));
                }
                (a, b) => Planar::Coincident(a, b),
            },
            ["fix", name, "=", values @ ..] => self.fixed(name, values)?,
            ["tangent", operands @ ..] if !operands.starts_with(&["="]) => {
                self.tangent(operands)?
            }
            ["on", point, name] => Planar::On(p(point)?, self.locus(name)?),
            ["on", point, "supporting", name] => Planar::On(p(point)?, Locus::Line(line(name)?)),
            [axis @ ("horizontal" | "vertical"), a, b] => Planar::CoordinateDifference(
                if *axis == "horizontal" {
                    Axis::Y
                } else {
                    Axis::X
                },
                p(a)?,
                p(b)?,
                0.0,
            ),
            ["collinear", a, b] => Planar::CollinearLines(line(a)?, line(b)?),
            ["collinear", a, b, c] => Planar::CollinearPoints(p(a)?, p(b)?, p(c)?),
            ["symmetric", a, b, "about", mirror, rest @ ..]
                if matches!(rest, [] | ["reversed"]) =>
            {
                self.symmetric(
                    a,
                    b,
                    Symmetry::Mirror(self.supporting_line(mirror)?),
                    !rest.is_empty(),
                )?
            }
            ["symmetric", a, b, "around", center, rest @ ..]
                if matches!(rest, [] | ["reversed"]) =>
            {
                self.symmetric(a, b, Symmetry::Central(p(center)?), !rest.is_empty())?
            }
            _ => return Err(self.error("unrecognized constraint")),
        };
        Ok(Relation::Planar(relation))
    }
}
