//! Resolve constraint operands and lower source forms into the typed IR.
use super::{Entity, syntax};
use crate::syntax::{
    Keyword as K, Property, Symbol as S, Token,
    Token::{Punct, Word},
};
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
        if let Some((name, Property::Center)) = Property::split(name) {
            return Ok(PointRef::Center(self.circle(name)?));
        }
        if let Some((line, endpoint @ (Property::Start | Property::End))) = Property::split(name) {
            let line = &self.sketch.lines[self.segment(line)?];
            return Ok(PointRef::Point(if endpoint == Property::Start {
                line.start
            } else {
                line.end
            }));
        }
        if let Some(Entity::Point(index)) = self.entities.get(name) {
            return Ok(PointRef::Point(*index));
        }
        if K::parse(name) == Some(K::Origin) {
            return Ok(PointRef::Origin);
        }
        Err(self.error(format!("expected a point reference, got '{name}'")))
    }

    fn supporting_line(&self, name: &str) -> Result<Locus, Diagnostic> {
        Ok(match (K::parse(name), self.entities.get(name)) {
            (Some(K::XAxis), None) => Locus::XAxis,
            (Some(K::YAxis), None) => Locus::YAxis,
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

    fn measure(&self, tokens: &[Token<'_>]) -> Result<Measure, Diagnostic> {
        let p = |name: &Token<'_>| self.point_ref(name.text());
        Ok(match tokens {
            [Word(K::Length), name] => Measure::Length(self.segment(name.text())?),
            [Word(K::Distance), point] => Measure::Distance(PointRef::Origin, p(point)?),
            [Word(K::Distance), a, b]
                if matches!(self.entities.get(b.text()), Some(Entity::Line(_)))
                    || (matches!(b, Word(K::XAxis | K::YAxis))
                        && !self.entities.contains_key(b.text())) =>
            {
                Measure::Offset(p(a)?, self.supporting_line(b.text())?)
            }
            [Word(K::Distance), a, b] => Measure::Distance(p(a)?, p(b)?),
            [Word(K::Distance), a, b, Word(K::Along), axis] => {
                Measure::Projection(p(a)?, p(b)?, self.supporting_line(axis.text())?)
            }
            [property] => match Property::circle_size(property.text()) {
                Some((name, Property::Radius)) => Measure::Radius(self.circle(name)?),
                Some((name, Property::Diameter)) => Measure::Diameter(self.circle(name)?),
                _ => return Err(self.error("expected a length, distance, radius or diameter")),
            },
            _ => return Err(self.error("expected a length, distance, radius or diameter")),
        })
    }

    fn target_measure(&self, tokens: &[Token<'_>]) -> Result<MeasureTarget, Diagnostic> {
        let (tokens, factor) = match tokens {
            [factor, Punct(S::Multiply), rest @ ..] => (rest, self.number(factor.text())?),
            _ => (tokens, 1.0),
        };
        let (tokens, offset) = match tokens {
            [rest @ .., Punct(S::Add), value] => (rest, self.number(value.text())?),
            [rest @ .., Punct(S::Subtract), value] => (rest, -self.number(value.text())?),
            _ => (tokens, 0.0),
        };
        Ok(MeasureTarget {
            measure: Some(self.measure(tokens)?),
            factor,
            offset,
        })
    }

    fn measure_relation(
        &self,
        lhs: &[Token<'_>],
        rhs: &[Token<'_>],
    ) -> Result<Relation, Diagnostic> {
        let measure = self.measure(lhs)?;
        let target = match rhs {
            [number] if Property::circle_size(number.text()).is_none() => {
                match measure {
                    Measure::Length(line) => {
                        return Ok(Relation::Length(line, self.dimension(number.text())?));
                    }
                    Measure::Diameter(circle) => {
                        return Ok(Relation::Diameter(circle, self.dimension(number.text())?));
                    }
                    Measure::Radius(circle) => {
                        return Ok(Relation::Diameter(
                            circle,
                            2.0 * self.dimension(number.text())?,
                        ));
                    }
                    _ => {}
                }
                let value = self.number(number.text())?;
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

    fn angle(&self, tokens: &[Token<'_>]) -> Result<Angle, Diagnostic> {
        let (from, to) = match tokens {
            [Word(K::Angle), to] => (Locus::XAxis, to),
            [Word(K::Angle), from, to] => (self.supporting_line(from.text())?, to),
            _ => return Err(self.error("expected an angle with one or two directions")),
        };
        Ok(Angle {
            from,
            to: self.supporting_line(to.text())?,
        })
    }

    fn angle_relation(&self, lhs: &[Token<'_>], rhs: &[Token<'_>]) -> Result<Relation, Diagnostic> {
        let target = match rhs {
            [number] => AngleTarget::Degrees(self.number(number.text())?.rem_euclid(360.0)),
            tokens => AngleTarget::Angle(self.angle(tokens)?),
        };
        let relation = match lhs {
            [Word(K::Angle), a, b, Word(K::At), p] => Planar::ContactAngle(
                self.locus(a.text())?,
                self.locus(b.text())?,
                self.point_ref(p.text())?,
                target,
            ),
            _ => Planar::Angle(self.angle(lhs)?, target),
        };
        Ok(Relation::Planar(relation))
    }

    fn gap(&self, operands: &[Token<'_>]) -> Result<Gap, Diagnostic> {
        let [a, b, modifiers @ ..] = operands else {
            return Err(self.error("expected two lines or circles"));
        };
        match (self.entities.get(a.text()), self.entities.get(b.text())) {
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
                    [Word(K::Left)] => Side::Left,
                    [Word(K::Right)] => Side::Right,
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
                    [Word(K::External)] => CircleBranch::External,
                    [Word(K::Internal)] => CircleBranch::Internal,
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

    fn tangent(&self, operands: &[Token<'_>]) -> Result<Planar, Diagnostic> {
        let (operands, bounded) = match operands {
            [Word(K::Supporting), rest @ ..] => (rest, false),
            tokens => (tokens, true),
        };
        let (operands, contact) = match operands {
            [rest @ .., Word(K::At), point] => (rest, Some(self.point_ref(point.text())?)),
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

    fn fixed(&self, name: &str, values: &[Token<'_>]) -> Result<Planar, Diagnostic> {
        let mut pose = Pose::default();
        match values {
            [
                Punct(S::Open),
                x,
                Punct(S::Comma),
                y,
                Punct(S::Close),
                Punct(S::Line),
                Punct(S::Open),
                u,
                Punct(S::Comma),
                v,
                Punct(S::Close),
            ] => {
                let line = &self.sketch.lines[self.segment(name)?];
                let a = self.position(x.text(), y.text())?;
                let b = self.position(u.text(), v.text())?;
                if b.minus(a).norm() <= 1e-9 {
                    return Err(self.error("a fixed line must have distinct endpoints"));
                }
                pose.points = vec![
                    (PointRef::Point(line.start), a),
                    (PointRef::Point(line.end), b),
                ];
            }
            [
                Punct(S::Open),
                x,
                Punct(S::Comma),
                y,
                Punct(S::Close),
                Word(K::Radius),
                radius,
            ] => {
                let circle = self.circle(name)?;
                pose.points
                    .push((PointRef::Center(circle), self.position(x.text(), y.text())?));
                pose.radii.push((circle, self.dimension(radius.text())?));
            }
            _ => {
                return Err(self.error("expected two line endpoints or a circle center and radius"));
            }
        }
        Ok(Planar::Fixed(pose))
    }

    pub(super) fn rigid(
        &self,
        members: &[(usize, Vec<Token<'_>>)],
    ) -> Result<Relation, Diagnostic> {
        let mut pose = Pose::default();
        let mut points = HashSet::new();
        let mut radii = HashMap::new();
        for (line, member) in members {
            let reader = Self {
                line: *line,
                ..*self
            };
            match member.as_slice() {
                [
                    name,
                    Punct(S::Equal),
                    Punct(S::Open),
                    x,
                    Punct(S::Comma),
                    y,
                    Punct(S::Close),
                ] => {
                    let point = reader.point_ref(name.text())?;
                    if point == PointRef::Origin {
                        return Err(reader.error(
                            "a rigid group member must be a declared point, endpoint or center",
                        ));
                    }
                    if !points.insert(point) {
                        return Err(
                            reader.error(format!("duplicate rigid group point '{}'", name.text()))
                        );
                    }
                    pose.points
                        .push((point, reader.position(x.text(), y.text())?));
                }
                [property, Punct(S::Equal), value]
                    if Property::circle_size(property.text()).is_some() =>
                {
                    let (name, kind) = Property::circle_size(property.text()).unwrap();
                    let circle = reader.circle(name)?;
                    if radii.insert(circle, *line).is_some() {
                        return Err(
                            reader.error(format!("duplicate rigid group size for '{name}'"))
                        );
                    }
                    let size = reader.dimension(value.text())?;
                    pose.radii.push((
                        circle,
                        if kind == Property::Diameter {
                            size / 2.0
                        } else {
                            size
                        },
                    ));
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

    pub(super) fn relation(&self, tokens: &[Token<'_>]) -> Result<Relation, Diagnostic> {
        if let Some(equal) = tokens
            .iter()
            .position(|token| matches!(token, Punct(S::Equal)))
        {
            let (lhs, rhs) = (&tokens[..equal], &tokens[equal + 1..]);
            match lhs {
                [Word(K::Gap), _, ..] => {
                    let [value] = rhs else {
                        return Err(self.error("expected a numeric gap"));
                    };
                    return Ok(Relation::Planar(Planar::Gap(
                        self.gap(&lhs[1..])?,
                        self.number(value.text())?,
                    )));
                }
                [Word(K::Angle), _, ..] => return self.angle_relation(lhs, rhs),
                [Word(K::Length) | Word(K::Distance), _, ..] => {
                    return self.measure_relation(lhs, rhs);
                }
                [property] if Property::circle_size(property.text()).is_some() => {
                    return self.measure_relation(lhs, rhs);
                }
                _ => {}
            }
        }
        let p = |name: &Token<'_>| self.point_ref(name.text());
        let line = |name: &Token<'_>| self.segment(name.text());
        let fixed = |target: PointRef, position| match target {
            PointRef::Point(index) => Relation::Fix(index, position),
            _ => Relation::Planar(Planar::FixPoint(target, position)),
        };
        let relation = match tokens {
            [point, Punct(S::Equal), Word(K::Origin)] => {
                return Ok(fixed(p(point)?, Position::new(0.0, 0.0)));
            }
            [
                point,
                Punct(S::Equal),
                Punct(S::Open),
                x,
                Punct(S::Comma),
                y,
                Punct(S::Close),
            ] => {
                return Ok(fixed(p(point)?, self.position(x.text(), y.text())?));
            }
            [Word(K::Horizontal), name] => return Ok(Relation::Horizontal(line(name)?)),
            [Word(K::Vertical), name] => return Ok(Relation::Vertical(line(name)?)),
            [Word(K::Parallel), a, b] => {
                return Ok(Relation::Parallel(line(a)?, line(b)?));
            }
            [Word(K::Perpendicular), a, b] => {
                return Ok(Relation::Perpendicular(line(a)?, line(b)?));
            }
            [Word(K::Length), name, Punct(S::AtLeast), value] => {
                return Ok(Relation::MinLength(
                    line(name)?,
                    self.dimension(value.text())?,
                ));
            }
            [
                target,
                Punct(S::Equal),
                Word(K::Midpoint),
                Punct(S::Open),
                a,
                Punct(S::Comma),
                b,
                Punct(S::Close),
            ] => match (p(target)?, p(a)?, p(b)?) {
                (PointRef::Center(circle), PointRef::Point(a), PointRef::Point(b)) => {
                    return Ok(Relation::Midpoint(circle, a, b));
                }
                (target, a, b) => Planar::Midpoint(target, a, b),
            },
            [attribute, Punct(S::Equal), value]
                if matches!(
                    Property::split(attribute.text()),
                    Some((_, Property::X | Property::Y))
                ) =>
            {
                let (point, axis) = Property::split(attribute.text()).unwrap();
                Planar::CoordinateDifference(
                    if axis == Property::X {
                        Axis::X
                    } else {
                        Axis::Y
                    },
                    PointRef::Origin,
                    self.point_ref(point)?,
                    self.number(value.text())?,
                )
            }
            [a, Punct(S::Equal), b] => match (p(a)?, p(b)?) {
                (PointRef::Center(circle), PointRef::Point(point)) => {
                    return Ok(Relation::Center(circle, point));
                }
                (a, b) => Planar::Coincident(a, b),
            },
            [Word(K::Fix), name, Punct(S::Equal), values @ ..] => {
                self.fixed(name.text(), values)?
            }
            [Word(K::Tangent), operands @ ..] if !matches!(operands, [Punct(S::Equal), ..]) => {
                self.tangent(operands)?
            }
            [Word(K::On), point, name] => Planar::On(p(point)?, self.locus(name.text())?),
            [Word(K::On), point, Word(K::Supporting), name] => {
                Planar::On(p(point)?, Locus::Line(line(name)?))
            }
            [axis @ (Word(K::Horizontal) | Word(K::Vertical)), a, b] => {
                Planar::CoordinateDifference(
                    if matches!(axis, Word(K::Horizontal)) {
                        Axis::Y
                    } else {
                        Axis::X
                    },
                    p(a)?,
                    p(b)?,
                    0.0,
                )
            }
            [Word(K::Collinear), a, b] => Planar::CollinearLines(line(a)?, line(b)?),
            [Word(K::Collinear), a, b, c] => Planar::CollinearPoints(p(a)?, p(b)?, p(c)?),
            [Word(K::Symmetric), a, b, Word(K::About), mirror, rest @ ..]
                if matches!(rest, [] | [Word(K::Reversed)]) =>
            {
                self.symmetric(
                    a.text(),
                    b.text(),
                    Symmetry::Mirror(self.supporting_line(mirror.text())?),
                    !rest.is_empty(),
                )?
            }
            [Word(K::Symmetric), a, b, Word(K::Around), center, rest @ ..]
                if matches!(rest, [] | [Word(K::Reversed)]) =>
            {
                self.symmetric(
                    a.text(),
                    b.text(),
                    Symmetry::Central(p(center)?),
                    !rest.is_empty(),
                )?
            }
            _ => return Err(self.error("unrecognized constraint")),
        };
        Ok(Relation::Planar(relation))
    }
}
