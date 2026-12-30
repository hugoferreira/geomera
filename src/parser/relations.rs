//! Resolve constraint operands and lower source forms into the typed IR.
use super::parameters::{self, QuantityKind};
use super::{Entity, syntax};
use crate::curve_geometry::CurveDefinition;
use crate::dimensions::{
    AngularMeasure, DimensionAnnotation, DimensionExpression, DimensionFormat, DimensionMeasure,
    DimensionPlacement, DimensionSide,
};
use crate::drafting::{CutSide, DraftingAnnotation, DraftingFeature};
use crate::syntax::{
    Keyword as K, Property, Symbol as S, Token,
    Token::{Punct, Word},
};
use crate::topology::hatching::{HatchAnnotation, HatchBoundary};
use crate::{Diagnostic, Grid, GridShape, Planar, Position, Relation, Sketch, planar};
use planar::{
    Angle, AngleTarget, Axis, BoundDirection, BoundSubject, CircleBranch, Gap, Locus, Measure,
    MeasureTarget, PointRef, Pose, RigidPose, RoundCurve, Side, Symmetry,
};
use std::collections::{HashMap, HashSet};

pub(super) struct OperandReader<'a> {
    pub(super) entities: &'a HashMap<String, Entity>,
    pub(super) parameters: &'a parameters::Values<'a>,
    pub(super) sketch: &'a Sketch,
    pub(super) line: usize,
}

impl OperandReader<'_> {
    pub(super) fn dimension_expression(
        &self,
        relation: &Relation,
        measure: DimensionMeasure,
        source: &str,
    ) -> Result<Option<DimensionExpression>, Diagnostic> {
        if matches!(
            relation,
            Relation::Planar(
                Planar::Angle(_, AngleTarget::Degrees(_))
                    | Planar::ContactAngle(_, _, _, AngleTarget::Degrees(_))
            )
        ) {
            // Solver angles are normalized. Keep the author's signed target for display.
            let text = source.split('#').next().unwrap_or_default();
            let expression: Vec<_> = crate::syntax::tokens(text)
                .map(|(token, _)| token)
                .skip_while(|token| *token != Punct(S::Equal))
                .skip(1)
                .collect();
            let value = self.scalar(&expression, QuantityKind::Angle)?;
            Ok(Some(DimensionExpression::Constant(value)))
        } else {
            Ok(DimensionExpression::from_relation(relation, measure))
        }
    }

    pub(super) fn drafting_annotation(
        &self,
        tokens: &[Token<'_>],
    ) -> Result<DraftingAnnotation, Diagnostic> {
        let feature = match tokens {
            [Word(K::Centerline), a, b] => {
                let (a, b) = (self.point_ref(a.text())?, self.point_ref(b.text())?);
                if a == b {
                    return Err(self.error("a centerline needs two distinct point references"));
                }
                DraftingFeature::Centerline(a, b)
            }
            [Word(K::Centermark), name] => match self.entities.get(name.text()) {
                Some(Entity::Circle(index)) => DraftingFeature::CircleCenter(*index),
                Some(Entity::Arc(index)) => DraftingFeature::ArcCenter(*index),
                _ => return Err(self.error("expected a circle or arc for the center mark")),
            },
            [
                Word(K::Cutline),
                label,
                start,
                end,
                Word(side @ (K::Left | K::Right)),
            ] => {
                if !super::identifier(label.text()) {
                    return Err(self.error("expected a cutting-plane label"));
                }
                let (start, end) = (self.point_ref(start.text())?, self.point_ref(end.text())?);
                if start == end {
                    return Err(self.error("a cutting plane needs two distinct point references"));
                }
                DraftingFeature::Cutline {
                    label: label.text().into(),
                    start,
                    end,
                    side: if *side == K::Left {
                        CutSide::Left
                    } else {
                        CutSide::Right
                    },
                }
            }
            [Word(K::Centerline), ..] => {
                return Err(self.error("expected 'centerline POINT POINT'"));
            }
            [Word(K::Cutline), ..] => {
                return Err(self.error("expected 'cutline LABEL POINT POINT left' or 'cutline LABEL POINT POINT right'"));
            }
            _ => return Err(self.error("expected 'centermark CIRCLE_OR_ARC'")),
        };
        Ok(DraftingAnnotation {
            source_line: self.line,
            feature,
            coincident: false,
        })
    }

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
            return Err(self.error("'extended' takes a declared line or arc guide and a point or bounded curve; remove '.support'"));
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

    fn supporting_line(&self, name: &str) -> Result<Locus, Diagnostic> {
        Ok(match K::parse(name) {
            Some(K::XAxis) => Locus::XAxis,
            Some(K::YAxis) => Locus::YAxis,
            _ => Locus::Line(self.segment(name)?),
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
            _ => self.supporting_line(name),
        }
    }

    fn supporting_locus(&self, name: &str) -> Result<Locus, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Arc(index)) => Ok(Locus::SupportingArc(*index)),
            Some(Entity::Curve(index)) => Ok(Locus::SupportingCurve(*index)),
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
        self.positive_dimension(self.number(text)?)
    }

    fn positive_dimension(&self, number: f64) -> Result<f64, Diagnostic> {
        if number < 1e-6 {
            return Err(self.error("dimensions must be at least 0.000001"));
        }
        Ok(number)
    }

    fn scalar(&self, tokens: &[Token<'_>], kind: QuantityKind) -> Result<f64, Diagnostic> {
        // The single-literal form remains the common path for sketches.
        if let [token] = tokens
            && !super::identifier(token.text())
        {
            return self.number(token.text());
        }
        parameters::evaluate(tokens, self.sketch.units, self.line, |name| {
            self.parameters
                .get(name)
                .copied()
                .ok_or_else(|| parameters::unknown(name, self.line, self.entities))
        })?
        .as_target(kind, self.line)
    }

    pub(super) fn grid(&self, tokens: &[Token<'_>]) -> Result<Grid, Diagnostic> {
        let (spacing, shape) = match tokens {
            [spacing] => (spacing, GridShape::Square),
            [spacing, shape] => {
                let shape = GridShape::from_source(shape.text())
                    .ok_or_else(|| self.error("expected square, triangular or hexagonal grid"))?;
                (spacing, shape)
            }
            _ => return Err(self.error("expected a grid spacing and optional shape")),
        };
        let spacing = self.dimension(spacing.text())?;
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

    fn measure(&self, tokens: &[Token<'_>]) -> Result<Measure, Diagnostic> {
        let p = |name: &Token<'_>| self.point_ref(name.text());
        Ok(match tokens {
            [Word(K::Length), name] => match self.entities.get(name.text()) {
                Some(Entity::Arc(index)) => Measure::ArcLength(*index),
                _ => Measure::Length(self.segment(name.text())?),
            },
            [Word(K::Distance), point] => Measure::Distance(PointRef::Origin, p(point)?),
            [Word(K::Distance), a, b]
                if matches!(self.entities.get(b.text()), Some(Entity::Line(_)))
                    || matches!(b, Word(K::XAxis | K::YAxis)) =>
            {
                Measure::Offset(p(a)?, self.supporting_line(b.text())?)
            }
            [Word(K::Distance), a, b] => self.point_span(a, b, None)?,
            [Word(K::Distance), a, b, Word(K::Along), axis] => self.point_span(a, b, Some(axis))?,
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
            Some(axis) => Ok(Measure::Projection(
                a,
                b,
                self.supporting_line(axis.text())?,
            )),
            None => Ok(Measure::Distance(a, b)),
        }
    }

    pub(super) fn reference_measure(
        &self,
        tokens: &[Token<'_>],
    ) -> Result<crate::references::ReferenceMeasure, Diagnostic> {
        use crate::references::ReferenceMeasure as R;
        Ok(match tokens {
            [Word(operation @ (K::Area | K::Perimeter)), selector] => {
                let boundary = self.boundary_selector(selector.text())?;
                if *operation == K::Area {
                    R::Area(boundary)
                } else {
                    R::Perimeter(boundary)
                }
            }
            [Word(K::Diameter), a, b] => R::DiameterSpan(self.point_span(a, b, None)?),
            [Word(K::Diameter), a, b, Word(K::Along), axis] => {
                R::DiameterSpan(self.point_span(a, b, Some(axis))?)
            }
            [Word(K::Angle), ..] => {
                R::Dimension(DimensionMeasure::Angular(self.angular_measure(tokens)?))
            }
            [token] if let Some((name, Property::Sweep)) = Property::split(token.text()) => {
                R::Dimension(DimensionMeasure::Angular(self.sweep_measure(name)?))
            }
            _ => R::Dimension(DimensionMeasure::Linear(self.measure(tokens)?)),
        })
    }

    fn boundary_selector(&self, name: &str) -> Result<HatchBoundary, Diagnostic> {
        match self.entities.get(name) {
            Some(Entity::Line(index)) => Ok(HatchBoundary::Line(*index)),
            Some(Entity::Arc(index)) => Ok(HatchBoundary::Arc(*index)),
            Some(Entity::Circle(index)) => Ok(HatchBoundary::Circle(*index)),
            Some(Entity::Curve(index)) => Ok(HatchBoundary::Curve(*index)),
            _ => Err(self.error(format!(
                "expected a line, arc or circle on a profile's outer boundary, got '{name}'"
            ))),
        }
    }

    pub(super) fn hatch_annotation(
        &self,
        tokens: &[Token<'_>],
    ) -> Result<HatchAnnotation, Diagnostic> {
        let [selector, settings @ ..] = tokens else {
            return Err(self.error("expected a curve on the outer boundary after 'hatch'"));
        };
        let boundary = match self.entities.get(selector.text()) {
            Some(Entity::Line(index)) => HatchBoundary::Line(*index),
            Some(Entity::Arc(index)) => HatchBoundary::Arc(*index),
            Some(Entity::Circle(index)) => HatchBoundary::Circle(*index),
            Some(Entity::Curve(index)) => HatchBoundary::Curve(*index),
            _ => {
                return Err(self.error(format!(
                    "expected a declared line, arc or circle for hatching, got '{}'",
                    selector.text()
                )));
            }
        };
        let (mut angle, mut spacing) = (None, None);
        let mut settings = settings;
        while let [key, rest @ ..] = settings {
            let setting = match key {
                Word(K::Angle) => &mut angle,
                Word(K::Spacing) => &mut spacing,
                _ => return Err(self.error("expected an optional hatch angle or spacing")),
            };
            if setting.is_some() {
                return Err(self.error(format!("duplicate hatch {}", key.text())));
            }
            let (sign, value, remaining) = match rest {
                [Punct(S::Subtract), value, remaining @ ..] => (-1.0, value, remaining),
                [Punct(S::Add), value, remaining @ ..] | [value, remaining @ ..] => {
                    (1.0, value, remaining)
                }
                [] => return Err(self.error(format!("expected a number after '{}'", key.text()))),
            };
            if value.text().starts_with(['+', '-']) {
                return Err(self.error(format!("expected a single sign for hatch {}", key.text())));
            }
            let number = sign * self.number(value.text())?;
            if matches!(key, Word(K::Spacing)) && number <= 0.0 {
                return Err(self.error("hatch spacing must be positive"));
            }
            *setting = Some(number);
            settings = remaining;
        }
        Ok(HatchAnnotation {
            source_line: self.line,
            boundary,
            angle,
            spacing,
        })
    }

    pub(super) fn dimension_annotation(
        &self,
        tokens: &[Token<'_>],
    ) -> Result<DimensionAnnotation, Diagnostic> {
        let angular = match tokens {
            [Word(K::Angle), ..] => Some(self.angular_measure(tokens)?),
            [token, suffix @ ..]
                if let Some((name, Property::Sweep)) = Property::split(token.text()) =>
            {
                if !suffix.is_empty() {
                    return Err(self.error("arc sweep annotations use automatic placement"));
                }
                let measure = self.sweep_measure(name)?;
                if matches!(measure, AngularMeasure::CurveSweep(_)) {
                    return Err(self.error("an elliptical sweep is a parameter angle; use a named reference measurement"));
                }
                Some(measure)
            }
            _ => None,
        };
        if let Some(angular) = angular {
            return Ok(DimensionAnnotation {
                measure: DimensionMeasure::Angular(angular),
                placement: DimensionPlacement::AUTO,
                format: DimensionFormat::Default,
                source_line: self.line,
                named_reference: false,
                driver: None,
                expression: None,
            });
        }
        let arity = match tokens {
            [Word(K::Length), _, ..] => 2,
            [Word(K::Distance | K::Diameter), _, _, Word(K::Along), _, ..] => 5,
            [Word(K::Distance | K::Diameter), _, _, Word(K::Along)] => {
                return Err(self.error("expected a line or axis after 'along'"));
            }
            [Word(K::Distance | K::Diameter), _, _, ..] => 3,
            [Word(K::Diameter), ..] => {
                return Err(self.error("expected two opposite point references after 'diameter'"));
            }
            [token, ..] if Property::measured_size(token.text()).is_some() => 1,
            _ => {
                return Err(
                    self.error("expected a length, distance, radius, diameter, angle or arc sweep")
                );
            }
        };
        let (operand, suffix) = tokens.split_at(arity);
        let (measure, format) = match operand {
            [Word(K::Diameter), a, b] => {
                (self.point_span(a, b, None)?, DimensionFormat::DiameterSpan)
            }
            [Word(K::Diameter), a, b, Word(K::Along), axis] => (
                self.point_span(a, b, Some(axis))?,
                DimensionFormat::DiameterSpan,
            ),
            _ => (self.measure(operand)?, DimensionFormat::Default),
        };
        let (side, offset_tokens) = match suffix {
            [] => (DimensionSide::Auto, &[][..]),
            [Word(K::Above), rest @ ..] => (DimensionSide::Above, rest),
            [Word(K::Below), rest @ ..] => (DimensionSide::Below, rest),
            [Word(K::Left), rest @ ..] => (DimensionSide::Left, rest),
            [Word(K::Right), rest @ ..] => (DimensionSide::Right, rest),
            _ => {
                return Err(
                    self.error("expected an optional dimension side: above, below, left or right")
                );
            }
        };
        let offset = match offset_tokens {
            [] => None,
            [number] => {
                let offset = self.number(number.text())?;
                if offset <= 0.0 {
                    return Err(self.error("dimension offset must be positive"));
                }
                Some(offset)
            }
            _ => return Err(self.error("expected a single dimension offset after the side")),
        };
        match measure {
            Measure::Length(_)
            | Measure::Distance(_, _)
            | Measure::Projection(..)
            | Measure::EllipseAxis(..)
            | Measure::ConicSize(..) => {}
            Measure::Radius(_)
            | Measure::Diameter(_)
            | Measure::ArcRadius(_)
            | Measure::ArcDiameter(_)
                if side == DimensionSide::Auto => {}
            Measure::Radius(_)
            | Measure::Diameter(_)
            | Measure::ArcRadius(_)
            | Measure::ArcDiameter(_) => {
                return Err(self.error("radius and diameter annotations use automatic placement"));
            }
            _ => {
                return Err(
                    self.error("this measurement does not have graphical dimension notation yet")
                );
            }
        }
        Ok(DimensionAnnotation {
            measure: DimensionMeasure::Linear(measure),
            placement: DimensionPlacement { side, offset },
            format,
            source_line: self.line,
            named_reference: false,
            driver: None,
            expression: None,
        })
    }

    fn target_measure(&self, tokens: &[Token<'_>]) -> Result<MeasureTarget, Diagnostic> {
        let (tokens, factor) = match tokens {
            [factor, Punct(S::Multiply), rest @ ..] => (
                rest,
                self.scalar(std::slice::from_ref(factor), QuantityKind::Scalar)?,
            ),
            _ => (tokens, 1.0),
        };
        let offset_at = tokens.iter().position(|token| {
            matches!(token, Punct(S::Add | S::Subtract | S::Line | S::DashedLine))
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
        let target = if starts_measure(rhs)
            || matches!(rhs, [_, Punct(S::Multiply), rest @ ..] if starts_measure(rest))
        {
            self.target_measure(rhs)?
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
            [Word(K::Angle), direction, ..] if !matches!(direction, Punct(_)) => {
                AngleTarget::Angle(self.angle(rhs)?)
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
        match tokens {
            [Word(K::Angle), a, b, Word(K::At), p] => Ok(AngularMeasure::Contact(
                self.locus(a.text())?,
                self.locus(b.text())?,
                self.point_ref(p.text())?,
            )),
            _ => self.angle(tokens).map(AngularMeasure::Angle),
        }
    }

    fn contact_pair(
        &self,
        operands: &[Token<'_>],
        tangent: bool,
    ) -> Result<(Gap, bool), Diagnostic> {
        let plain = self.pair(operands, tangent, false);
        let [Word(K::Supporting), rest @ ..] = operands else {
            return plain;
        };
        let legacy = self.pair(rest, tangent, true);
        match (plain, legacy) {
            (Ok(_), Ok(_)) => Err(self
                .error("ambiguous 'supporting' qualifier; use '.support' on the intended operand")),
            (Ok(pair), _) | (_, Ok(pair)) => Ok(pair),
            (_, Err(error)) => Err(error),
        }
    }

    fn pair(
        &self,
        operands: &[Token<'_>],
        tangent: bool,
        legacy_support: bool,
    ) -> Result<(Gap, bool), Diagnostic> {
        let [a, b, modifiers @ ..] = operands else {
            return Err(self.error("expected two lines, circles or arcs"));
        };
        let (a, b) = (self.locus(a.text())?, self.locus(b.text())?);
        let line = |locus| match locus {
            Locus::Line(index) => Some((index, false)),
            Locus::Segment(index) => Some((index, !legacy_support)),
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
            && !legacy_support
        {
            if tangent {
                return Err(self.error("use 'collinear' for two lines"));
            }
            return Ok((Gap::Lines { first, second }, false));
        }
        if let Some(((line, bounded), curve)) =
            line(a).zip(round(b)).or_else(|| line(b).zip(round(a)))
        {
            let side = match modifiers {
                [] => Side::Either,
                [Word(K::Left)] => Side::Left,
                [Word(K::Right)] => Side::Right,
                _ => return Err(self.error("expected optional 'left' or 'right'")),
            };
            let pair = match curve {
                RoundCurve::Circle(circle) if !legacy_support || tangent => {
                    Gap::LineCircle { line, circle, side }
                }
                RoundCurve::Arc(arc) => Gap::LineArc {
                    line,
                    arc,
                    side,
                    supporting: legacy_support,
                },
                RoundCurve::SupportingArc(arc) => Gap::LineArc {
                    line,
                    arc,
                    side,
                    supporting: true,
                },
                _ => return Err(self.error("'supporting' gap requires an arc")),
            };
            return Ok((pair, bounded));
        }
        if let Some((first, second)) = round(a).zip(round(b))
            && first.supporting() != second.supporting()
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
                (RoundCurve::Circle(first), RoundCurve::Circle(second)) if !legacy_support => {
                    Gap::Circles {
                        first,
                        second,
                        branch,
                    }
                }
                (RoundCurve::Circle(_), RoundCurve::Circle(_)) => {
                    return Err(self.error("'supporting' requires a line or arc"));
                }
                _ => Gap::Curves {
                    first,
                    second,
                    branch,
                    supporting: legacy_support,
                },
            };
            return Ok((pair, !legacy_support));
        }
        Err(self.error("expected a compatible pair of distinct lines, circles or arcs"))
    }

    fn tangent(&self, operands: &[Token<'_>]) -> Result<Planar, Diagnostic> {
        let (operands, contact) = match operands {
            [rest @ .., Word(K::At), point] => (rest, Some(self.point_ref(point.text())?)),
            tokens => (tokens, None),
        };
        let (pair, bounded) = self.contact_pair(operands, true)?;
        Ok(Planar::Tangent {
            pair,
            contact,
            bounded,
        })
    }

    fn position(&self, x: &Token<'_>, y: &Token<'_>) -> Result<Position, Diagnostic> {
        let coordinate = |value| self.scalar(std::slice::from_ref(value), QuantityKind::Length);
        Ok(Position::new(coordinate(x)?, coordinate(y)?))
    }

    fn fixed_entity(&self, name: &str, values: &[Token<'_>]) -> Result<Planar, Diagnostic> {
        let mut pose = Pose::default();
        let (values, center) = match values {
            [
                rest @ ..,
                Word(K::Around),
                Punct(S::Open),
                x,
                Punct(S::Comma),
                y,
                Punct(S::Close),
            ] => (rest, Some(self.position(x, y)?)),
            _ => (values, None),
        };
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
                let a = self.position(x, y)?;
                let b = self.position(u, v)?;
                let (start, end) = if let Some(center) = center {
                    let arc = &self.sketch.arcs[self.arc(name)?];
                    let ra = a.minus(center).norm();
                    let rb = b.minus(center).norm();
                    if ra <= 1e-9 || rb <= 1e-9 || (ra - rb).abs() > 1e-8 * ra.max(rb).max(1.0) {
                        return Err(self.error("fixed arc endpoints must be on the same circle"));
                    }
                    pose.points.push((PointRef::Point(arc.center), center));
                    (arc.start, arc.end)
                } else {
                    let line = &self.sketch.lines[self.segment(name)?];
                    (line.start, line.end)
                };
                if b.minus(a).norm() <= 1e-9 {
                    return Err(self.error("a fixed line or arc must have distinct endpoints"));
                }
                pose.points
                    .extend([(PointRef::Point(start), a), (PointRef::Point(end), b)]);
            }
            [
                Punct(S::Open),
                x,
                Punct(S::Comma),
                y,
                Punct(S::Close),
                Word(K::Radius),
                radius,
            ] if center.is_none() => {
                let circle = self.circle(name)?;
                pose.points
                    .push((PointRef::Center(circle), self.position(x, y)?));
                let radius = self.scalar(std::slice::from_ref(radius), QuantityKind::Length)?;
                pose.radii.push((circle, self.positive_dimension(radius)?));
            }
            _ => {
                return Err(self.error("expected line endpoints, arc endpoints and center, or a circle center and radius"));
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
                    pose.points.push((point, reader.position(x, y)?));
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
                    let size = reader.scalar(std::slice::from_ref(value), QuantityKind::Length)?;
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
            [Word(K::Gap), operands @ ..] => {
                BoundSubject::Gap(self.contact_pair(operands, false)?.0)
            }
            _ => BoundSubject::Measure(self.measure(lhs)?),
        };
        let target = if starts_measure(rhs)
            || matches!(rhs, [_, Punct(S::Multiply), rest @ ..] if starts_measure(rest))
        {
            self.target_measure(rhs)?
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
                        self.contact_pair(&lhs[1..], false)?.0,
                        self.scalar(rhs, QuantityKind::Length)?,
                    )));
                }
                [Word(K::Angle), _, ..] => return self.angle_relation(lhs, rhs),
                [Word(K::Length) | Word(K::Distance), _, ..] => {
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
        let fixed = |target: PointRef, position| match target {
            PointRef::Point(index) => Relation::Fix(index, position),
            _ => Relation::Planar(Planar::FixPoint(target, position)),
        };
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
                return Ok(fixed(p(point)?, self.position(x, y)?));
            }
            [entity, Punct(S::Equal), values @ ..] if matches!(values, [Punct(S::Open), ..]) => {
                self.fixed_entity(entity.text(), values)?
            }
            [Word(K::Horizontal), name] => return Ok(Relation::Horizontal(line(name)?)),
            [Word(K::Vertical), name] => return Ok(Relation::Vertical(line(name)?)),
            [Word(K::Parallel), a, b] => {
                return Ok(Relation::Parallel(line(a)?, line(b)?));
            }
            [Word(K::Perpendicular), a, b] => {
                return Ok(Relation::Perpendicular(line(a)?, line(b)?));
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
            [
                target,
                Punct(S::Equal),
                Word(K::Midpoint),
                Punct(S::Open),
                arc,
                Punct(S::Close),
            ] => Planar::ArcMidpoint(p(target)?, self.arc(arc.text())?),
            [point, Punct(S::Equal), target]
                if let Some((name, focus @ (Property::Focus1 | Property::Focus2))) =
                    Property::split(target.text()) =>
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
                        Planar::HyperbolaFocus(p(point)?, index, first)
                    }
                    CurveDefinition::Ellipse { .. } | CurveDefinition::EllipseTrim { .. } => {
                        Planar::EllipseFocus(p(point)?, index, first)
                    }
                    _ => return Err(self.error("numbered foci require an ellipse or hyperbola")),
                }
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
            [a, Punct(S::Equal), b] => match (p(a)?, p(b)?) {
                (PointRef::Center(circle), PointRef::Point(point)) => {
                    return Ok(Relation::Center(circle, point));
                }
                (a, b) => Planar::Coincident(a, b),
            },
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
                BoundSubject::Measure(Measure::Offset(
                    p(point)?,
                    self.supporting_line(line.text())?,
                )),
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
            [Word(K::On), point, Word(K::Supporting), name] => {
                Planar::On(p(point)?, self.supporting_locus(name.text())?)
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

fn starts_measure(tokens: &[Token<'_>]) -> bool {
    match tokens {
        [Word(K::Length | K::Distance), operand, ..] => !matches!(operand, Punct(_)),
        [property, ..] => Property::measured_size(property.text()).is_some(),
        [] => false,
    }
}
