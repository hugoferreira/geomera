//! Resolve constraint operands and lower source forms into the typed IR.
use super::contact_syntax::{ContactForm, ContactPath};
use super::parameters::{self, QuantityKind};
use super::{Entity, EntityNames, midpoint_call, syntax};
use crate::curve_geometry::CurveDefinition;
use crate::dimensions::AngularMeasure;
use crate::syntax::{
    Keyword as K, MeasurementArguments, Property, Symbol as S, Token,
    Token::{Punct, Word},
    measurement_arguments,
};
use crate::{Diagnostic, Grid, GridShape, Planar, Position, Relation, Sketch, planar};
use planar::{
    Angle, AngleTarget, Axis, BoundDirection, BoundSubject, CircleBranch, Direction, Gap, Locus,
    Measure, MeasureTarget, PointRef, Pose, RigidPose, RoundCurve, Side, Symmetry,
};
use std::collections::{HashMap, HashSet};

mod annotations;

struct MeasurementCall<'source, 'tokens> {
    operation: K,
    operands: smallvec::SmallVec<[Token<'source>; 3]>,
    tail: &'tokens [Token<'source>],
}

pub(super) struct OperandReader<'a> {
    pub(super) entities: &'a EntityNames<'a>,
    pub(super) parameters: &'a parameters::Values<'a>,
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

    pub(super) fn extended(
        &self,
        hit: &str,
        guide: &str,
        target: &str,
    ) -> Result<Relation, Diagnostic> {
        use planar::{ExtensionGuide, ExtensionTarget};
        if [guide, target]
            .iter()
            .any(|name| matches!(Property::split(name), Some((_, Property::Support))))
        {
            return Err(self.error("'extended' takes a declared line or arc guide and a point or bounded path; remove '.support'"));
        }
        let (guide, end) = match self.entities.get(guide).copied() {
            Some(Entity::Line(index)) => {
                (ExtensionGuide::Line(index), self.sketch.lines[index].end)
            }
            Some(Entity::Arc(index)) => (ExtensionGuide::Arc(index), self.sketch.arcs[index].end),
            _ => return Err(self.error(format!("expected a declared line or arc named '{guide}'"))),
        };
        let hit = self.point_ref(hit)?;
        if hit == PointRef::Point(end) {
            return Err(self.error("an extended point must be distinct from the guide end"));
        }
        let target = match self.entities.get(target) {
            Some(Entity::Line(index)) => ExtensionTarget::Path(Locus::Segment(*index)),
            Some(Entity::Circle(index)) => ExtensionTarget::Path(Locus::Circle(*index)),
            Some(Entity::Arc(index)) => ExtensionTarget::Path(Locus::Arc(*index)),
            _ => ExtensionTarget::Point(self.point_ref(target)?),
        };
        if target == ExtensionTarget::Point(hit) {
            return Err(self.error("an extended point needs a different target point"));
        }
        Ok(Relation::Planar(Planar::Extended { hit, guide, target }))
    }

    fn circle(&self, name: &str) -> Result<usize, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Circle(index)) => Ok(*index),
            _ => Err(self.error(format!("expected a declared circle named '{name}'"))),
        }
    }

    fn curve(&self, name: &str) -> Option<RoundCurve> {
        match self.entities.get(name) {
            Some(Entity::Circle(index)) => Some(RoundCurve::Circle(*index)),
            Some(Entity::Arc(index)) => Some(RoundCurve::Arc(*index)),
            _ => None,
        }
    }

    fn arc(&self, name: &str) -> Result<usize, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Arc(index)) => Ok(*index),
            _ => Err(self.error(format!("expected a declared arc named '{name}'"))),
        }
    }

    pub(super) fn arc_from(&self, part: &str, guide: &str) -> Result<Planar, Diagnostic> {
        Ok(Planar::ArcFrom(self.arc(part)?, self.arc(guide)?))
    }

    pub(super) fn guided(
        &self,
        operation: K,
        operands: &[Token<'_>],
    ) -> Result<Planar, Diagnostic> {
        let keyword = Word(operation).text();
        let [part, guide] = operands else {
            return Err(self.error(format!("expected '{keyword} PART GUIDE'")));
        };
        if let Some(token) = operands
            .iter()
            .find(|token| matches!(Property::split(token.text()), Some((_, Property::Support))))
        {
            return Err(self.error(format!(
                "'{keyword}' requires bounded lines or arcs; remove '.support' from '{}'",
                token.text()
            )));
        }
        let curve = |name: &str| match self.entities.get(name).copied() {
            Some(entity @ (Entity::Line(_) | Entity::Arc(_))) => Ok(entity),
            _ => Err(self.error(format!("expected a declared line or arc named '{name}'"))),
        };
        let part = curve(part.text())?;
        let guide = curve(guide.text())?;
        if part == guide {
            return Err(self.error(format!("'{keyword}' requires two distinct entities")));
        }
        match (operation, part, guide) {
            (K::Along, Entity::Line(part), Entity::Line(guide)) => {
                Ok(Planar::LineAlong(part, guide))
            }
            (K::Along, Entity::Arc(part), Entity::Arc(guide)) => Ok(Planar::ArcAlong(part, guide)),
            (K::Continue, Entity::Line(part), Entity::Line(guide)) => {
                Ok(Planar::LineContinue(part, guide))
            }
            (K::Continue, Entity::Arc(part), Entity::Arc(guide)) => {
                Ok(Planar::ArcContinue(part, guide))
            }
            _ => Err(self.error(format!("'{keyword}' requires two lines or two arcs"))),
        }
    }

    fn parametric_curve(&self, name: &str) -> Result<usize, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Curve(index)) => Ok(*index),
            _ => Err(self.error(format!("expected a declared curve named '{name}'"))),
        }
    }

    fn ellipse(&self, name: &str) -> Result<usize, Diagnostic> {
        let index = self.parametric_curve(name)?;
        if planar::curves::ellipse_tips(self.sketch, index).is_none() {
            return Err(self.error(format!("expected an ellipse named '{name}'")));
        }
        Ok(index)
    }

    fn sweep_measure(&self, name: &str) -> Result<AngularMeasure, Diagnostic> {
        if let Some(Entity::Curve(index)) = self.entities.get(name) {
            if self.sketch.curves[*index].definition.sweep_slot().is_some() {
                return Ok(AngularMeasure::CurveSweep(*index));
            }
            return Err(self.error("only a trimmed ellipse has a sweep target"));
        }
        self.arc(name).map(AngularMeasure::Sweep)
    }

    fn point_ref(&self, name: &str) -> Result<PointRef, Diagnostic> {
        if let Some((name, property @ (Property::Focus | Property::Vertex))) = Property::split(name)
        {
            let index = self.parametric_curve(name)?;
            let point = match (&self.sketch.curves[index].definition, property) {
                (CurveDefinition::Parabola { focus, .. }, Property::Focus) => focus,
                (
                    CurveDefinition::Parabola { vertex, .. }
                    | CurveDefinition::Hyperbola { vertex, .. },
                    Property::Vertex,
                ) => vertex,
                _ => return Err(self.error("this curve has no named point for that property")),
            };
            return Ok(PointRef::Point(*point));
        }
        if let Some((name, Property::Center)) = Property::split(name) {
            if let Some(Entity::Curve(index)) = self.entities.get(name) {
                let center = match self.sketch.curves[*index].definition {
                    CurveDefinition::Hyperbola { center, .. } => center,
                    _ => planar::curves::ellipse_tips(self.sketch, *index)
                        .map(|points| points[0])
                        .ok_or_else(|| self.error("this curve has no center point"))?,
                };
                return Ok(PointRef::Point(center));
            }
            return self
                .curve(name)
                .map(|curve| curve.center(self.sketch))
                .ok_or_else(|| {
                    self.error(format!("expected a declared circle or arc named '{name}'"))
                });
        }
        if let Some((entity, endpoint @ (Property::Start | Property::End))) = Property::split(name)
        {
            let (start, end) = match self.entities.get(entity) {
                Some(Entity::Arc(index)) => {
                    let arc = &self.sketch.arcs[*index];
                    (arc.start, arc.end)
                }
                Some(Entity::Curve(index)) => {
                    let [start, end] = self.sketch.curves[*index]
                        .definition
                        .endpoints()
                        .ok_or_else(|| self.error("a full ellipse has no start or end point"))?;
                    (start, end)
                }
                _ => {
                    let line = &self.sketch.lines[self.segment(entity)?];
                    (line.start, line.end)
                }
            };
            return Ok(PointRef::Point(if endpoint == Property::Start {
                start
            } else {
                end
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

    fn direction(&self, name: &str) -> Result<Direction, Diagnostic> {
        Ok(match K::parse(name) {
            Some(K::XAxis) => Direction::XAxis,
            Some(K::YAxis) => Direction::YAxis,
            _ => Direction::Line(self.segment(name)?),
        })
    }

    fn locus(&self, name: &str) -> Result<Locus, Diagnostic> {
        if let Some((name, Property::Support)) = Property::split(name) {
            return match self.entities.get(name) {
                Some(Entity::Line(index)) => Ok(Locus::Line(*index)),
                Some(Entity::Arc(index)) => Ok(Locus::SupportingArc(*index)),
                Some(Entity::Curve(index)) => Ok(Locus::SupportingCurve(*index)),
                _ => Err(self.error("'.support' requires a declared line, arc, or ellipse")),
            };
        }
        match self.entities.get(name) {
            Some(Entity::Line(index)) => Ok(Locus::Segment(*index)),
            Some(Entity::Circle(index)) => Ok(Locus::Circle(*index)),
            Some(Entity::Arc(index)) => Ok(Locus::Arc(*index)),
            Some(Entity::Curve(index)) => Ok(Locus::Curve(*index)),
            _ => self.direction(name).map(Locus::from),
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

    fn positive_dimension(&self, number: f64) -> Result<f64, Diagnostic> {
        if number < 1e-6 {
            return Err(self.error("dimensions must be at least 0.000001"));
        }
        Ok(number)
    }

    pub(super) fn scalar(
        &self,
        tokens: &[Token<'_>],
        kind: QuantityKind,
    ) -> Result<f64, Diagnostic> {
        // The single-literal form remains the common path for sketches.
        if let [token] = tokens
            && !super::identifier(token.text())
        {
            return self.number(token.text());
        }
        parameters::evaluate(tokens, self.sketch.units, self.line, |name| {
            self.parameter(name)
        })?
        .as_target(kind, self.line)
    }

    fn parameter(&self, name: &str) -> Result<parameters::Quantity, Diagnostic> {
        self.parameters
            .get(name)
            .copied()
            .ok_or_else(|| parameters::unknown(name, self.line, self.entities))
    }

    pub(super) fn scalar_prefix<'t, 's>(
        &self,
        tokens: &'t [Token<'s>],
        kind: QuantityKind,
    ) -> Result<(f64, &'t [Token<'s>]), Diagnostic> {
        let (value, rest) =
            parameters::evaluate_prefix(tokens, self.sketch.units, self.line, |name| {
                self.parameter(name)
            })?;
        Ok((value.as_target(kind, self.line)?, rest))
    }

    pub(super) fn grid(&self, tokens: &[Token<'_>]) -> Result<Grid, Diagnostic> {
        let (spacing, tail) = self.scalar_prefix(tokens, QuantityKind::Length)?;
        let shape = match tail {
            [] => GridShape::Square,
            [shape] if let Some(shape) = GridShape::from_source(shape.text()) => shape,
            _ => {
                return Err(
                    self.error("expected square, triangular or hexagonal after the grid spacing")
                );
            }
        };
        let spacing = self.positive_dimension(spacing)?;
        Grid::new(shape, spacing).ok_or_else(|| self.error("invalid grid spacing"))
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
            (Some(Entity::Arc(a)), Some(Entity::Arc(b))) => {
                let (first, second) = (*a, *b);
                let (a, b) = (&self.sketch.arcs[first], &self.sketch.arcs[second]);
                let flips_direction = matches!(symmetry, Symmetry::Mirror(_)) != reversed;
                let (start, end) = if reversed {
                    (b.end, b.start)
                } else {
                    (b.start, b.end)
                };
                let pairs = [(a.start, start), (a.end, end), (a.center, b.center)];
                Ok(Planar::ArcSymmetric {
                    pairs: pairs.map(|(a, b)| (PointRef::Point(a), PointRef::Point(b))),
                    symmetry,
                    first,
                    second,
                    flips_direction,
                })
            }
            _ if reversed => Err(self.error("'reversed' requires two lines or two arcs")),
            _ => Ok(Planar::Symmetric(
                vec![(self.point_ref(a)?, self.point_ref(b)?)],
                symmetry,
            )),
        }
    }

    fn call<'source, 'tokens>(
        &self,
        tokens: &'tokens [Token<'source>],
    ) -> Result<MeasurementCall<'source, 'tokens>, Diagnostic> {
        let [Word(operation), args @ ..] = tokens else {
            return Err(self.error("expected a measurement"));
        };
        if let MeasurementArguments::Complete(operands, rest) =
            measurement_arguments(*operation, args)
        {
            return Ok(MeasurementCall {
                operation: *operation,
                operands,
                tail: rest,
            });
        }
        let signature = operation
            .measurement_signature()
            .ok_or_else(|| self.error("expected a measurement"))?
            .example;
        let replacement = self.legacy_measurement(tokens);
        Err(self.error(match replacement {
            Some(replacement) => format!("use '{replacement}' for this measurement"),
            None => format!("expected {signature}"),
        }))
    }

    fn legacy_measurement(&self, tokens: &[Token<'_>]) -> Option<String> {
        if matches!(tokens.get(1), Some(Punct(S::Open))) {
            return None;
        }
        let name = |token: &Token<'_>| token.text().to_owned();
        Some(match tokens {
            [Word(K::Length), path, ..] => format!("{}.length", name(path)),
            [Word(K::Distance), a, b, Word(K::Along), axis, ..]
            | [Word(K::Projection), a, b, Word(K::Along), axis, ..] => {
                format!("projection({}, {}, {})", name(a), name(b), name(axis))
            }
            [Word(K::Distance), point, direction, ..]
                if matches!(direction, Word(K::XAxis | K::YAxis))
                    || matches!(self.entities.get(direction.text()), Some(Entity::Line(_))) =>
            {
                format!("offset({}, {})", name(point), name(direction))
            }
            [Word(K::Offset), point, Word(K::From), direction, ..] => {
                format!("offset({}, {})", name(point), name(direction))
            }
            [Word(K::Distance), a, b, ..] => format!("distance({}, {})", name(a), name(b)),
            [Word(K::Distance), point] => format!("distance(origin, {})", name(point)),
            [Word(K::Angle), a, b, Word(K::At), point, ..] => {
                format!("angle({}, {}, {})", name(a), name(b), name(point))
            }
            [Word(K::Angle), a, b] => format!("angle({}, {})", name(a), name(b)),
            [Word(K::Angle), direction] => format!("angle(X, {})", name(direction)),
            [Word(K::Gap), a, b, branch, ..] => {
                format!("gap({}, {}, {})", name(a), name(b), name(branch))
            }
            [Word(K::Gap), a, b] => format!("gap({}, {})", name(a), name(b)),
            [Word(K::Diameter), a, b, Word(K::Along), axis, ..] => {
                format!("diameter({}, {}, {})", name(a), name(b), name(axis))
            }
            [Word(K::Diameter), a, b, ..] => format!("diameter({}, {})", name(a), name(b)),
            [Word(op @ (K::Area | K::Perimeter)), path, ..] => {
                format!("{}({})", op.spelling(), name(path))
            }
            _ => return None,
        })
    }

    fn measure(&self, tokens: &[Token<'_>]) -> Result<Measure, Diagnostic> {
        if let [Word(op), next, ..] = tokens {
            if *op == K::Length && !matches!(next, Punct(_)) {
                return Err(self.error(format!("use '{}.length' for path length", next.text())));
            }
            let MeasurementCall {
                operation,
                operands,
                tail,
            } = self.call(tokens)?;
            if !tail.is_empty() {
                return Err(self.error("unexpected text after measurement"));
            }
            return match (operation, operands.as_slice()) {
                (K::Distance, [a, b]) => {
                    if self.direction(b.text()).is_ok() {
                        return Err(self.error(format!(
                            "distance requires two point references; use 'offset({}, {})' for a signed offset",
                            a.text(), b.text()
                        )));
                    }
                    self.point_span(a, b, None)
                }
                (K::Offset, [point, direction]) => Ok(Measure::Offset(
                    self.point_ref(point.text())?,
                    self.direction(direction.text())?,
                )),
                (K::Projection, [a, b, axis]) => self.point_span(a, b, Some(axis)),
                _ => Err(self.error("expected a linear driving measurement")),
            };
        }
        Ok(match tokens {
            [property] if let Some((name, Property::Length)) = Property::split(property.text()) => {
                match self.entities.get(name) {
                    Some(Entity::Arc(index)) => Measure::ArcLength(*index),
                    _ => Measure::Length(self.segment(name)?),
                }
            }
            [property]
                if let Some((name, axis @ (Property::Major | Property::Minor))) =
                    Property::split(property.text()) =>
            {
                Measure::EllipseAxis(
                    self.ellipse(name)?,
                    if axis == Property::Major {
                        planar::EllipseAxis::Major
                    } else {
                        planar::EllipseAxis::Minor
                    },
                )
            }
            [property]
                if let Some((
                    name,
                    size @ (Property::Focal | Property::Transverse | Property::Conjugate),
                )) = Property::split(property.text()) =>
            {
                use planar::ConicSize;
                let index = self.parametric_curve(name)?;
                let size = match (&self.sketch.curves[index].definition, size) {
                    (CurveDefinition::Parabola { .. }, Property::Focal) => ConicSize::Focal,
                    (CurveDefinition::Hyperbola { .. }, Property::Transverse) => {
                        ConicSize::Transverse
                    }
                    (CurveDefinition::Hyperbola { .. }, Property::Conjugate) => {
                        ConicSize::Conjugate
                    }
                    _ => return Err(self.error("that size is not defined for this conic")),
                };
                Measure::ConicSize(index, size)
            }
            [property] => {
                let Some((name, kind)) = Property::circle_size(property.text()) else {
                    return Err(self.error("expected a length, distance, radius or diameter"));
                };
                match (self.curve(name), kind) {
                    (Some(RoundCurve::Circle(index)), Property::Radius) => Measure::Radius(index),
                    (Some(RoundCurve::Circle(index)), Property::Diameter) => {
                        Measure::Diameter(index)
                    }
                    (Some(RoundCurve::Arc(index)), Property::Radius) => Measure::ArcRadius(index),
                    (Some(RoundCurve::Arc(index)), Property::Diameter) => {
                        Measure::ArcDiameter(index)
                    }
                    _ => {
                        return Err(
                            self.error(format!("expected a declared circle or arc named '{name}'"))
                        );
                    }
                }
            }
            _ => return Err(self.error("expected a length, distance, radius or diameter")),
        })
    }

    fn point_span(
        &self,
        a: &Token<'_>,
        b: &Token<'_>,
        axis: Option<&Token<'_>>,
    ) -> Result<Measure, Diagnostic> {
        let (a, b) = (self.point_ref(a.text())?, self.point_ref(b.text())?);
        match axis {
            Some(axis) => Ok(Measure::Projection(a, b, self.direction(axis.text())?)),
            None => Ok(Measure::Distance(a, b)),
        }
    }

    fn target_measure(
        &self,
        tokens: &[Token<'_>],
        factor: Option<&[Token<'_>]>,
    ) -> Result<MeasureTarget, Diagnostic> {
        let factor = factor
            .map(|tokens| self.scalar(tokens, QuantityKind::Scalar))
            .transpose()?
            .unwrap_or(1.0);
        let offset_at = syntax::top_level_tokens(tokens).find_map(|(index, token)| {
            matches!(token, Punct(S::Add | S::Subtract | S::Line | S::DashedLine)).then_some(index)
        });
        let (tokens, offset) = if let Some(index) = offset_at {
            (
                &tokens[..index],
                self.scalar(&tokens[index..], QuantityKind::Length)?,
            )
        } else {
            (tokens, 0.0)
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
        let target =
            if let Some((factor, measure)) = syntax::measurement_factor(rhs, starts_measure) {
                self.target_measure(measure, Some(factor))?
            } else if starts_measure(rhs) {
                self.target_measure(rhs, None)?
            } else {
                let number = self.scalar(rhs, QuantityKind::Length)?;
                match measure {
                    Measure::Length(line) => {
                        return Ok(Relation::Length(line, self.positive_dimension(number)?));
                    }
                    Measure::Diameter(circle) => {
                        return Ok(Relation::Diameter(circle, self.positive_dimension(number)?));
                    }
                    Measure::Radius(circle) => {
                        return Ok(Relation::Diameter(
                            circle,
                            2.0 * self.positive_dimension(number)?,
                        ));
                    }
                    _ => {}
                }
                let value = match measure {
                    Measure::ArcLength(_)
                    | Measure::ArcRadius(_)
                    | Measure::ArcDiameter(_)
                    | Measure::EllipseAxis(..)
                    | Measure::ConicSize(..) => self.positive_dimension(number)?,
                    _ => number,
                };
                if matches!(measure, Measure::Distance(..)) && value < 0.0 {
                    return Err(self.error("point distance must be nonnegative"));
                }
                MeasureTarget {
                    measure: None,
                    factor: 0.0,
                    offset: value,
                }
            };
        Ok(Relation::Planar(Planar::Measure(measure, target)))
    }

    fn angle(&self, from: Token<'_>, to: Token<'_>) -> Result<Angle, Diagnostic> {
        Ok(Angle {
            from: self.direction(from.text())?,
            to: self.direction(to.text())?,
        })
    }

    fn angle_relation(&self, lhs: &[Token<'_>], rhs: &[Token<'_>]) -> Result<Relation, Diagnostic> {
        let target = match rhs {
            tokens if starts_angle(tokens) => {
                let MeasurementCall { operands, tail, .. } = self.call(tokens)?;
                let ([from, to], []) = (operands.as_slice(), tail) else {
                    return Err(
                        self.error("an angle target needs two directions in 'angle(FROM, TO)'")
                    );
                };
                AngleTarget::Angle(self.angle(*from, *to)?)
            }
            tokens => {
                AngleTarget::Degrees((-self.scalar(tokens, QuantityKind::Angle)?).rem_euclid(360.0))
            }
        };
        let relation = match self.angular_measure(lhs)? {
            AngularMeasure::Contact(a, b, point) => Planar::ContactAngle(a, b, point, target),
            AngularMeasure::Angle(angle) => Planar::Angle(angle, target),
            AngularMeasure::Sweep(_) | AngularMeasure::CurveSweep(_) => {
                unreachable!("angle rows do not parse sweep operands")
            }
        };
        Ok(Relation::Planar(relation))
    }

    fn angular_measure(&self, tokens: &[Token<'_>]) -> Result<AngularMeasure, Diagnostic> {
        let MeasurementCall { operands, tail, .. } = self.call(tokens)?;
        match (operands.as_slice(), tail) {
            ([a, b, point], []) => Ok(AngularMeasure::Contact(
                self.locus(a.text())?,
                self.locus(b.text())?,
                self.point_ref(point.text())?,
            )),
            ([from, to], []) => self.angle(*from, *to).map(AngularMeasure::Angle),
            _ => Err(self.error("unexpected text after angle measurement")),
        }
    }

    fn gap(&self, tokens: &[Token<'_>]) -> Result<Gap, Diagnostic> {
        let MeasurementCall { operands, tail, .. } = self.call(tokens)?;
        if !tail.is_empty() {
            return Err(self.error("unexpected text after gap measurement"));
        }
        self.pair(&operands, false).map(|(gap, _)| gap)
    }

    fn pair(&self, operands: &[Token<'_>], tangent: bool) -> Result<(Gap, bool), Diagnostic> {
        let [a, b, modifiers @ ..] = operands else {
            return Err(self.error("expected two lines, circles or arcs"));
        };
        let (a, b) = (self.locus(a.text())?, self.locus(b.text())?);
        let form = ContactPath::of(a).pair(ContactPath::of(b), tangent);
        let line = |locus| match locus {
            Locus::Line(index) => Some((index, false)),
            Locus::Segment(index) => Some((index, true)),
            _ => None,
        };
        let round = |locus| match locus {
            Locus::Circle(index) => Some(RoundCurve::Circle(index)),
            Locus::Arc(index) => Some(RoundCurve::Arc(index)),
            Locus::SupportingArc(index) => Some(RoundCurve::SupportingArc(index)),
            _ => None,
        };
        if let Some(((first, _), (second, _))) = line(a).zip(line(b))
            && modifiers.is_empty()
        {
            if tangent {
                return Err(self.error("use 'collinear' for two lines"));
            }
            return Ok((Gap::Lines { first, second }, false));
        }
        if let Some(((line, bounded), curve)) =
            line(a).zip(round(b)).or_else(|| line(b).zip(round(a)))
            && form == Some(ContactForm::Side)
        {
            let side = match modifiers {
                [] => Side::Either,
                [Word(K::Left)] => Side::Left,
                [Word(K::Right)] => Side::Right,
                _ => return Err(self.error("expected optional 'left' or 'right'")),
            };
            let pair = match curve {
                RoundCurve::Circle(circle) => Gap::LineCircle { line, circle, side },
                RoundCurve::Arc(arc) => Gap::LineArc {
                    line,
                    arc,
                    side,
                    supporting: false,
                },
                RoundCurve::SupportingArc(arc) => Gap::LineArc {
                    line,
                    arc,
                    side,
                    supporting: true,
                },
            };
            return Ok((pair, bounded));
        }
        if let Some((first, second)) = round(a).zip(round(b))
            && first.supporting() != second.supporting()
            && form == Some(ContactForm::Branch)
        {
            let branch = match modifiers {
                [Word(K::External)] => CircleBranch::External,
                [Word(K::Internal)] => CircleBranch::Internal,
                _ => {
                    return Err(
                        self.error("expected 'external' or 'internal' between round curves")
                    );
                }
            };
            let pair = match (first, second) {
                (RoundCurve::Circle(first), RoundCurve::Circle(second)) => Gap::Circles {
                    first,
                    second,
                    branch,
                },
                _ => Gap::Curves {
                    first,
                    second,
                    branch,
                    supporting: false,
                },
            };
            return Ok((pair, true));
        }
        Err(self.error("expected a compatible pair of distinct lines, circles or arcs"))
    }

    fn tangent(&self, operands: &[Token<'_>]) -> Result<Planar, Diagnostic> {
        let (operands, contact) = match operands {
            [rest @ .., Word(K::At), point] => (rest, Some(self.point_ref(point.text())?)),
            tokens => (tokens, None),
        };
        let (pair, bounded) = self.pair(operands, true)?;
        Ok(Planar::Tangent {
            pair,
            contact,
            bounded,
        })
    }

    fn position(&self, [x, y]: [&[Token<'_>]; 2]) -> Result<Position, Diagnostic> {
        let coordinate = |value| self.scalar(value, QuantityKind::Length);
        Ok(Position::new(coordinate(x)?, coordinate(y)?))
    }

    pub(super) fn placement(
        &self,
        target: &str,
        values: &[Token<'_>],
    ) -> Result<Relation, Diagnostic> {
        let p = |name: &Token<'_>| self.point_ref(name.text());
        let target_point = || self.point_ref(target);
        let fixed = |point: PointRef, position| match point {
            PointRef::Point(index) => Relation::Fix(index, position),
            _ => Relation::Planar(Planar::FixPoint(point, position)),
        };
        let relation = match values {
            [Word(K::Origin)] => return Ok(fixed(target_point()?, Position::new(0.0, 0.0))),
            [Punct(S::Open), ..] => {
                let (position, tail) = syntax::coordinate_tuple(values)
                    .ok_or_else(|| self.error("expected a coordinate pair '(X, Y)'"))?;
                if tail.is_empty() {
                    return Ok(fixed(target_point()?, self.position(position)?));
                }
                self.fixed_entity(target, position, tail)?
            }
            _ if let Some(arguments) = midpoint_call(values) => match arguments {
                [a, Punct(S::Comma), b, Punct(S::Close)] => match (target_point()?, p(a)?, p(b)?) {
                    (PointRef::Center(circle), PointRef::Point(a), PointRef::Point(b)) => {
                        return Ok(Relation::Midpoint(circle, a, b));
                    }
                    (target, a, b) => Planar::Midpoint(target, a, b),
                },
                [arc, Punct(S::Close)] => {
                    Planar::ArcMidpoint(target_point()?, self.arc(arc.text())?)
                }
                _ => return Err(self.error("expected midpoint(POINT, POINT) or midpoint(ARC)")),
            },
            [focus_ref]
                if let Some((name, focus @ (Property::Focus1 | Property::Focus2))) =
                    Property::split(focus_ref.text()) =>
            {
                let index = self.parametric_curve(name)?;
                if matches!(
                    self.sketch.curves[index].definition,
                    CurveDefinition::Parabola { .. }
                ) {
                    return Err(self.error("use .focus to refer to the parabola's named focus"));
                }
                let first = focus == Property::Focus1;
                match self.sketch.curves[index].definition {
                    CurveDefinition::Hyperbola { .. } => {
                        Planar::HyperbolaFocus(target_point()?, index, first)
                    }
                    CurveDefinition::Ellipse { .. } | CurveDefinition::EllipseTrim { .. } => {
                        Planar::EllipseFocus(target_point()?, index, first)
                    }
                    _ => return Err(self.error("numbered foci require an ellipse or hyperbola")),
                }
            }
            [point] => match (target_point()?, p(point)?) {
                (PointRef::Center(circle), PointRef::Point(point)) => {
                    return Ok(Relation::Center(circle, point));
                }
                (a, b) => Planar::Coincident(a, b),
            },
            _ => {
                return Err(
                    self.error("expected a point reference, coordinate pair or midpoint call")
                );
            }
        };
        Ok(Relation::Planar(relation))
    }

    fn fixed_entity(
        &self,
        name: &str,
        first: [&[Token<'_>]; 2],
        tail: &[Token<'_>],
    ) -> Result<Planar, Diagnostic> {
        let mut pose = Pose::default();
        let expected = || {
            self.error(
                "expected line endpoints, arc endpoints and center, or a circle center and radius",
            )
        };
        let a = self.position(first)?;
        match tail {
            [Punct(S::Line), rest @ ..] => {
                let (second, tail) = syntax::coordinate_tuple(rest).ok_or_else(expected)?;
                let b = self.position(second)?;
                let (start, end) = match tail {
                    [Word(K::Around), rest @ ..] => {
                        let (center, []) = syntax::coordinate_tuple(rest).ok_or_else(expected)?
                        else {
                            return Err(expected());
                        };
                        let center = self.position(center)?;
                        let arc = &self.sketch.arcs[self.arc(name)?];
                        let ra = a.minus(center).norm();
                        let rb = b.minus(center).norm();
                        if ra <= 1e-9 || (ra - rb).abs() > 1e-8 * ra.max(rb).max(1.0) {
                            return Err(
                                self.error("fixed arc endpoints must be on the same circle")
                            );
                        }
                        pose.points.push((PointRef::Point(arc.center), center));
                        (arc.start, arc.end)
                    }
                    [] => {
                        let line = &self.sketch.lines[self.segment(name)?];
                        (line.start, line.end)
                    }
                    _ => return Err(expected()),
                };
                if b.minus(a).norm() <= 1e-9 {
                    return Err(self.error("a fixed line or arc must have distinct endpoints"));
                }
                pose.points
                    .extend([(PointRef::Point(start), a), (PointRef::Point(end), b)]);
            }
            [Word(K::Radius), radius @ ..] => {
                let circle = self.circle(name)?;
                pose.points.push((PointRef::Center(circle), a));
                let radius = self.scalar(radius, QuantityKind::Length)?;
                pose.radii.push((circle, self.positive_dimension(radius)?));
            }
            _ => return Err(expected()),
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
                [name, Punct(S::Equal), tokens @ ..]
                    if let Some((position, [])) = syntax::coordinate_tuple(tokens) =>
                {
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
                    pose.points.push((point, reader.position(position)?));
                }
                [property, Punct(S::Equal), value @ ..]
                    if Property::circle_size(property.text()).is_some() =>
                {
                    let (name, kind) = Property::circle_size(property.text()).unwrap();
                    let circle = reader.circle(name)?;
                    if radii.insert(circle, *line).is_some() {
                        return Err(
                            reader.error(format!("duplicate rigid group size for '{name}'"))
                        );
                    }
                    let size = reader.scalar(value, QuantityKind::Length)?;
                    let size = reader.positive_dimension(size)?;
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

    fn bound_relation(
        &self,
        lhs: &[Token<'_>],
        direction: BoundDirection,
        rhs: &[Token<'_>],
    ) -> Result<Relation, Diagnostic> {
        if matches!(lhs.first(), Some(Word(K::Angle))) {
            let degrees = self.scalar(rhs, QuantityKind::Angle)?;
            let relation = match self.angular_measure(lhs)? {
                AngularMeasure::Angle(angle) => Planar::AngleBound(angle, direction, degrees),
                AngularMeasure::Contact(a, b, point) => {
                    Planar::ContactAngleBound(a, b, point, direction, degrees)
                }
                AngularMeasure::Sweep(_) | AngularMeasure::CurveSweep(_) => {
                    unreachable!("angle statements have directed operands")
                }
            };
            return Ok(Relation::Planar(relation));
        }
        if let [token] = lhs
            && let Some((name, Property::Sweep)) = Property::split(token.text())
        {
            return Ok(Relation::Planar(Planar::SweepBound(
                self.arc(name)?,
                direction,
                self.scalar(rhs, QuantityKind::Angle)?,
            )));
        }
        let subject = match lhs {
            [Word(K::Gap), _next, ..] => BoundSubject::Gap(self.gap(lhs)?),
            _ => BoundSubject::Measure(self.measure(lhs)?),
        };
        let target =
            if let Some((factor, measure)) = syntax::measurement_factor(rhs, starts_measure) {
                self.target_measure(measure, Some(factor))?
            } else if starts_measure(rhs) {
                self.target_measure(rhs, None)?
            } else {
                MeasureTarget {
                    measure: None,
                    factor: 0.0,
                    offset: self.scalar(rhs, QuantityKind::Length)?,
                }
            };
        if let BoundSubject::Measure(Measure::Length(line)) = subject
            && direction == BoundDirection::AtLeast
            && target.measure.is_none()
        {
            return Ok(Relation::MinLength(
                line,
                self.positive_dimension(target.offset)?,
            ));
        }
        Ok(Relation::Planar(Planar::Bound(subject, direction, target)))
    }

    pub(super) fn relation(&self, tokens: &[Token<'_>]) -> Result<Relation, Diagnostic> {
        if let Some((index, Punct(operator))) = tokens
            .iter()
            .enumerate()
            .find(|(_, token)| matches!(token, Punct(S::AtLeast | S::AtMost)))
        {
            let direction = if *operator == S::AtLeast {
                BoundDirection::AtLeast
            } else {
                BoundDirection::AtMost
            };
            return self.bound_relation(&tokens[..index], direction, &tokens[index + 1..]);
        }
        if let Some(equal) = tokens
            .iter()
            .position(|token| matches!(token, Punct(S::Equal)))
        {
            let (lhs, rhs) = (&tokens[..equal], &tokens[equal + 1..]);
            match lhs {
                [Word(K::Gap), _, ..] => {
                    return Ok(Relation::Planar(Planar::Gap(
                        self.gap(lhs)?,
                        self.scalar(rhs, QuantityKind::Length)?,
                    )));
                }
                [Word(K::Angle), _, ..] => return self.angle_relation(lhs, rhs),
                [
                    Word(K::Length | K::Distance | K::Offset | K::Projection),
                    _,
                    ..,
                ] => {
                    return self.measure_relation(lhs, rhs);
                }
                [property] if Property::measured_size(property.text()).is_some() => {
                    return self.measure_relation(lhs, rhs);
                }
                [property]
                    if let Some((name, Property::Sweep)) = Property::split(property.text()) =>
                {
                    let measure = self.sweep_measure(name)?;
                    let degrees = self.scalar(rhs, QuantityKind::Angle)?;
                    if !(0.0 < degrees.abs() && degrees.abs() < 360.0) {
                        return Err(
                            self.error("the sweep magnitude must be between 0 and 360 degrees")
                        );
                    }
                    return Ok(Relation::Planar(match measure {
                        AngularMeasure::Sweep(index) => Planar::Sweep(index, -degrees),
                        AngularMeasure::CurveSweep(index) => Planar::CurveSweep(index, -degrees),
                        _ => unreachable!("sweep properties resolve to swept entities"),
                    }));
                }
                [attribute]
                    if let Some((point, property @ (Property::X | Property::Y))) =
                        Property::split(attribute.text()) =>
                {
                    let axis = if property == Property::X {
                        Axis::X
                    } else {
                        Axis::Y
                    };
                    return Ok(Relation::Planar(Planar::CoordinateDifference(
                        axis,
                        PointRef::Origin,
                        self.point_ref(point)?,
                        self.scalar(rhs, QuantityKind::Length)?,
                    )));
                }
                _ => {}
            }
        }
        let p = |name: &Token<'_>| self.point_ref(name.text());
        let line = |name: &Token<'_>| self.segment(name.text());
        let relation = match tokens {
            [Word(K::Snap), points @ ..] if !matches!(points.first(), Some(Punct(S::Equal))) => {
                if self.sketch.grid.is_none() {
                    return Err(self.error("'snap' requires a grid declaration"));
                }
                if points.is_empty() || points.len() % 2 == 0 {
                    return Err(self.error(
                        "expected a comma-separated list of point references after 'snap'",
                    ));
                }
                let mut references = Vec::new();
                for (index, token) in points.iter().enumerate() {
                    if index % 2 == 0 {
                        let point = p(token)?;
                        if !references.contains(&point) {
                            references.push(point);
                        }
                    } else if *token != Punct(S::Comma) {
                        return Err(self.error("expected a comma between point references"));
                    }
                }
                return Ok(Relation::Snap(references));
            }
            [target, Punct(S::Equal), values @ ..] => {
                return self.placement(target.text(), values);
            }
            [Word(K::Horizontal), name] => return Ok(Relation::Horizontal(line(name)?)),
            [Word(K::Vertical), name] => return Ok(Relation::Vertical(line(name)?)),
            [Word(K::Parallel), a, b] => {
                return Ok(Relation::Parallel(line(a)?, line(b)?));
            }
            [Word(K::Perpendicular), a, b] => {
                return Ok(Relation::Perpendicular(line(a)?, line(b)?));
            }
            [Word(K::Tangent), a, b, Word(K::At), point]
                if [a, b].into_iter().any(|operand| {
                    let name =
                        Property::split(operand.text()).map_or(operand.text(), |(name, _)| name);
                    matches!(self.entities.get(name), Some(Entity::Curve(_)))
                }) =>
            {
                Planar::CurveTangent(self.locus(a.text())?, self.locus(b.text())?, p(point)?)
            }
            [
                Word(K::Refract),
                incident,
                outgoing,
                Word(K::At),
                hit,
                Word(K::Across),
                surface,
                Word(K::Ratio),
                ratio @ ..,
            ] => {
                let incident = self.segment(incident.text())?;
                let refracted = self.segment(outgoing.text())?;
                let interface = match self.locus(surface.text())? {
                    Locus::Segment(index) => planar::RefractionInterface::Segment(index),
                    Locus::Line(index) => planar::RefractionInterface::SupportingLine(index),
                    _ => return Err(self.error("refraction needs a straight interface")),
                };
                let surface = match interface {
                    planar::RefractionInterface::Segment(index)
                    | planar::RefractionInterface::SupportingLine(index) => index,
                };
                if incident == refracted || incident == surface || refracted == surface {
                    return Err(self.error(
                        "refraction needs distinct incoming, outgoing, and interface lines",
                    ));
                }
                let ratio = self.scalar(ratio, QuantityKind::Scalar)?;
                if ratio <= 0.0 {
                    return Err(self.error("the outgoing-to-incoming index ratio must be positive"));
                }
                Planar::Refract(planar::Refraction {
                    incident,
                    refracted,
                    interface,
                    contact: p(hit)?,
                    ratio,
                })
            }
            [Word(K::Refract), ..] if !matches!(tokens.get(1), Some(Punct(S::Equal))) => {
                return Err(self.error(
                    "expected 'refract INCOMING OUTGOING at HIT across INTERFACE ratio VALUE'",
                ));
            }
            [Word(K::Tangent), operands @ ..] if !matches!(operands, [Punct(S::Equal), ..]) => {
                self.tangent(operands)?
            }
            [Word(K::On), point, curve, Word(K::At), parameter @ ..] => {
                let locus = self.locus(curve.text())?;
                let index = match locus {
                    Locus::Curve(index) | Locus::SupportingCurve(index)
                        if self.sketch.curves[index].definition.is_spline() =>
                    {
                        index
                    }
                    _ => {
                        return Err(
                            self.error("an explicit 'on ... at' parameter requires a spline")
                        );
                    }
                };
                let parameter = self.scalar(parameter, QuantityKind::Scalar)?;
                let [start, end] = planar::curves::spline_domain(self.sketch, index);
                if !(start..=end).contains(&parameter) {
                    return Err(
                        self.error("the parameter is outside the spline's authored knot interval")
                    );
                }
                Planar::SplineAt(
                    p(point)?,
                    index,
                    parameter,
                    matches!(locus, Locus::Curve(_)),
                )
            }
            [
                Word(K::Smooth),
                first,
                second,
                Word(mode @ (K::Tangent | K::Derivative | K::Curvature)),
            ] => {
                let (first, second) = (
                    self.parametric_curve(first.text())?,
                    self.parametric_curve(second.text())?,
                );
                if first == second
                    || ![first, second]
                        .into_iter()
                        .all(|index| self.sketch.curves[index].definition.is_spline())
                {
                    return Err(self.error("'smooth' requires two distinct splines"));
                }
                let continuity = match mode {
                    K::Tangent => planar::SplineContinuity::Tangent,
                    K::Derivative => planar::SplineContinuity::Derivative,
                    K::Curvature => planar::SplineContinuity::Curvature,
                    _ => unreachable!(),
                };
                Planar::SmoothSplines(first, second, continuity)
            }
            [Word(K::Before), first, second, Word(K::On), arc] => {
                let (first, second) = (p(first)?, p(second)?);
                if first == second {
                    return Err(self.error("'before' needs distinct point references"));
                }
                Planar::ArcBefore(first, second, self.arc(arc.text())?)
            }
            [Word(side @ (K::Left | K::Right)), point, Word(K::Of), line] => Planar::Bound(
                BoundSubject::Measure(Measure::Offset(p(point)?, self.direction(line.text())?)),
                if *side == K::Left {
                    BoundDirection::AtLeast
                } else {
                    BoundDirection::AtMost
                },
                MeasureTarget {
                    measure: None,
                    factor: 0.0,
                    offset: 0.0,
                },
            ),
            [Word(K::On), point, name] => Planar::On(p(point)?, self.locus(name.text())?),
            [Word(operation @ (K::Along | K::Continue)), operands @ ..] => {
                self.guided(*operation, operands)?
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
                    Symmetry::Mirror(self.direction(mirror.text())?),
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

fn starts_measure(tokens: &[Token<'_>]) -> bool {
    match tokens {
        [
            Word(K::Length | K::Distance | K::Offset | K::Projection),
            operand,
            ..,
        ] => !matches!(operand, Punct(symbol) if *symbol != S::Open),
        [property, ..] => Property::measured_size(property.text()).is_some(),
        [] => false,
    }
}

fn starts_angle(tokens: &[Token<'_>]) -> bool {
    matches!(tokens, [Word(K::Angle), operand, ..] if !matches!(operand, Punct(symbol) if *symbol != S::Open))
}
