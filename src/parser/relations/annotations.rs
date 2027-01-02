//! Resolve drafting annotations and reference measurements.
use super::{
    AngleTarget, Diagnostic, Entity, Measure, MeasurementCall, OperandReader, Planar, QuantityKind,
    Relation,
};
use crate::dimensions::{
    AngularMeasure, DimensionAnnotation, DimensionExpression, DimensionFormat, DimensionMeasure,
    DimensionPlacement, DimensionSide,
};
use crate::drafting::{CutSide, DraftingAnnotation, DraftingFeature};
use crate::references::ReferenceMeasure;
use crate::syntax::{
    self, Keyword as K, Property, Symbol as S, Token,
    Token::{Punct, Word},
};
use crate::topology::hatching::{HatchAnnotation, HatchBoundary};

impl OperandReader<'_> {
    pub(in crate::parser) fn dimension_expression(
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
            let expression: Vec<_> = syntax::tokens(text)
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

    pub(in crate::parser) fn drafting_annotation(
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
                if !super::super::identifier(label.text()) {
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

    pub(in crate::parser) fn reference_measure(
        &self,
        tokens: &[Token<'_>],
    ) -> Result<ReferenceMeasure, Diagnostic> {
        use ReferenceMeasure as R;
        Ok(match tokens {
            [Word(K::Area | K::Perimeter), ..] => {
                let MeasurementCall {
                    operation,
                    operands,
                    tail,
                } = self.call(tokens)?;
                let ([selector], []) = (operands.as_slice(), tail) else {
                    return Err(self.error("unexpected text after profile measurement"));
                };
                let name = selector.text();
                let boundary = self.boundary_selector(name).ok_or_else(|| {
                    self.error(format!(
                        "expected a path on a profile's outer boundary, got '{name}'"
                    ))
                })?;
                if operation == K::Area {
                    R::Area(boundary)
                } else {
                    R::Perimeter(boundary)
                }
            }
            [Word(K::Diameter), ..] => R::DiameterSpan(self.diameter_span(tokens)?),
            [Word(K::Angle), ..] => {
                R::Dimension(DimensionMeasure::Angular(self.angular_measure(tokens)?))
            }
            [token] if let Some((name, Property::Sweep)) = Property::split(token.text()) => {
                R::Dimension(DimensionMeasure::Angular(self.sweep_measure(name)?))
            }
            _ => R::Dimension(DimensionMeasure::Linear(self.measure(tokens)?)),
        })
    }

    fn diameter_span(&self, tokens: &[Token<'_>]) -> Result<Measure, Diagnostic> {
        let MeasurementCall { operands, tail, .. } = self.call(tokens)?;
        match (operands.as_slice(), tail) {
            ([a, b], []) => self.point_span(a, b, None),
            ([a, b, axis], []) => self.point_span(a, b, Some(axis)),
            _ => Err(self.error("unexpected text after diameter span")),
        }
    }

    pub(in crate::parser) fn legacy_unary_dimension(&self, tokens: &[Token<'_>]) -> bool {
        // These retired spellings could have taken precedence over named
        // references. Use the old lookup only to choose a migration hint.
        match tokens {
            [Word(K::Length), path] => {
                matches!(self.entities.get(path.text()), Some(Entity::Line(_)))
            }
            [Word(K::Angle), direction] => self.supporting_line(direction.text()).is_ok(),
            _ => false,
        }
    }

    fn boundary_selector(&self, name: &str) -> Option<HatchBoundary> {
        match self.entities.get(name) {
            Some(Entity::Line(index)) => Some(HatchBoundary::Line(*index)),
            Some(Entity::Arc(index)) => Some(HatchBoundary::Arc(*index)),
            Some(Entity::Circle(index)) => Some(HatchBoundary::Circle(*index)),
            Some(Entity::Curve(index)) => Some(HatchBoundary::Curve(*index)),
            _ => None,
        }
    }

    pub(in crate::parser) fn hatch_annotation(
        &self,
        tokens: &[Token<'_>],
    ) -> Result<HatchAnnotation, Diagnostic> {
        let [selector, settings @ ..] = tokens else {
            return Err(self.error("expected a path on the outer boundary after 'hatch'"));
        };
        let name = selector.text();
        let boundary = self.boundary_selector(name).ok_or_else(|| {
            self.error(format!(
                "expected a declared line, arc or circle for hatching, got '{name}'"
            ))
        })?;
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

    pub(in crate::parser) fn dimension_annotation(
        &self,
        tokens: &[Token<'_>],
    ) -> Result<DimensionAnnotation, Diagnostic> {
        let (operand, suffix) = match tokens {
            [Word(K::Length), path, ..] => {
                return Err(self.error(format!(
                    "use 'dimension {}.length' for path length",
                    path.text()
                )));
            }
            [Word(op), ..] if op.measurement_signature().is_some() => {
                let call = self.call(tokens)?;
                tokens.split_at(tokens.len() - call.tail.len())
            }
            [token, ..]
                if Property::measured_size(token.text()).is_some()
                    || matches!(Property::split(token.text()), Some((_, Property::Sweep))) =>
            {
                tokens.split_at(1)
            }
            _ => {
                return Err(
                    self.error("expected a measurement or a named reference in 'dimension (NAME)'")
                );
            }
        };
        let (measure, format) = match self.reference_measure(operand)? {
            ReferenceMeasure::Dimension(DimensionMeasure::Angular(angular)) => {
                if matches!(angular, AngularMeasure::CurveSweep(_)) {
                    return Err(self.error("an elliptical sweep is a parameter angle without graphical dimension notation"));
                }
                if !suffix.is_empty() {
                    return Err(self.error("angular annotations use automatic placement"));
                }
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
            ReferenceMeasure::Dimension(DimensionMeasure::Linear(measure)) => {
                (measure, DimensionFormat::Default)
            }
            ReferenceMeasure::DiameterSpan(measure) => (measure, DimensionFormat::DiameterSpan),
            ReferenceMeasure::Area(_) | ReferenceMeasure::Perimeter(_) => {
                return Err(
                    self.error("profile reference values do not have graphical dimension notation")
                );
            }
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
            | Measure::Offset(..)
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
}
