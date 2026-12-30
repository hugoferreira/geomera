//! Source identities for consumers that present a sketch beside its solved geometry.

use crate::dimensions::{AngularMeasure, DimensionMeasure};
use crate::planar::{Locus, Measure, PointRef};
use crate::syntax::{self, Property, Symbol, Token};
use crate::{DimensionId, Planar, Relation, Sketch};
use std::ops::Range;

/// An entity's index in the corresponding array of the sketch and solved geometry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceEntity {
    Point(usize),
    Line(usize),
    Circle(usize),
    Arc(usize),
}

/// A single-line span in the parsed source, with a zero-based line and byte columns.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceSpan {
    pub line: usize,
    pub bytes: Range<usize>,
}

/// Source of a dimension shown on the drawing, independent of its layout.
#[derive(Debug)]
pub struct DimensionSource {
    pub id: DimensionId,
    pub annotation: Option<SourceSpan>,
    pub target: Option<DimensionTarget>,
    pub entities: Vec<SourceEntity>,
}

/// A unique target for a drawn measurement, with an optional editable literal.
#[derive(Debug, Clone)]
pub struct DimensionTarget {
    pub statement: SourceSpan,
    pub value: SourceSpan,
    pub literal: Option<f64>,
    pub soft: bool,
}

/// Links from source declarations and their entity references to the validated sketch.
#[derive(Debug, Default)]
pub struct SourceMap {
    declarations: Vec<(SourceEntity, SourceSpan)>,
    references: Vec<(SourceEntity, SourceSpan)>,
    dimensions: Vec<DimensionSource>,
}

impl SourceMap {
    /// Find the entity declared or referenced at the given source byte position.
    pub fn entity_at(&self, line: usize, byte: usize) -> Option<SourceEntity> {
        self.declarations
            .iter()
            .chain(&self.references)
            .find(|(_, span)| span.line == line && span.bytes.contains(&byte))
            .map(|&(entity, _)| entity)
    }

    /// Find the name in an entity's declaration.
    pub fn declaration(&self, entity: SourceEntity) -> Option<&SourceSpan> {
        self.declarations
            .iter()
            .find(|&&(candidate, _)| candidate == entity)
            .map(|(_, span)| span)
    }

    /// Find the source of a laid-out dimension.
    pub fn dimension(&self, id: DimensionId) -> Option<&DimensionSource> {
        self.dimensions.iter().find(|dimension| dimension.id == id)
    }

    /// Find dimensions whose render rows or driving statements cover this byte range.
    pub fn dimensions_at(
        &self,
        line: usize,
        bytes: Range<usize>,
    ) -> impl Iterator<Item = &DimensionSource> {
        self.dimensions.iter().filter(move |dimension| {
            let covers = |span: &SourceSpan| {
                span.line == line && span.bytes.start <= bytes.start && bytes.end <= span.bytes.end
            };
            dimension.annotation.as_ref().is_some_and(covers)
                || dimension
                    .target
                    .as_ref()
                    .is_some_and(|target| covers(&target.statement))
        })
    }

    pub(crate) fn map_dimensions(&mut self, sketch: &Sketch, source: &str) {
        if !sketch.render.dimensions {
            return;
        }
        let lines: Vec<_> = source.lines().collect();
        let targets: Vec<_> = sketch
            .constraints
            .iter()
            .filter_map(|constraint| {
                let line = constraint.line - 1;
                let text = lines[line].split('#').next().unwrap_or_default().trim_end();
                let (measure, target) =
                    dimension_target(&constraint.relation, line, text, constraint.soft)?;
                Some((measure, target))
            })
            .collect();
        let source_of = |id, measure, annotation| {
            let mut matching = targets
                .iter()
                .filter(|(candidate, _)| same_measure(*candidate, measure));
            let target = matching
                .next()
                .filter(|_| matching.next().is_none())
                .map(|(_, target)| target.clone());
            DimensionSource {
                id,
                annotation,
                target,
                entities: measured_entities(measure),
            }
        };
        if sketch.dimension_annotations.is_empty() {
            for &(entity, _) in &self.declarations {
                let (construction, measure) = match entity {
                    SourceEntity::Line(index) => (
                        sketch.lines[index].declaration.construction,
                        Measure::Length(index),
                    ),
                    SourceEntity::Circle(index) => {
                        (sketch.circles[index].construction, Measure::Diameter(index))
                    }
                    SourceEntity::Arc(index) => (
                        sketch.arcs[index].declaration.construction,
                        Measure::ArcRadius(index),
                    ),
                    SourceEntity::Point(_) => continue,
                };
                if sketch.render.construction || !construction {
                    self.dimensions.push(source_of(
                        DimensionId::Automatic(entity),
                        DimensionMeasure::Linear(measure),
                        None,
                    ));
                }
            }
        } else {
            for annotation in &sketch.dimension_annotations {
                let line = annotation.source_line - 1;
                let text = lines[line].split('#').next().unwrap_or_default().trim_end();
                self.dimensions.push(source_of(
                    DimensionId::Annotation(annotation.source_line),
                    annotation.measure,
                    Some(SourceSpan {
                        line,
                        bytes: text.len() - text.trim_start().len()..text.len(),
                    }),
                ));
            }
        }
    }

    pub(crate) fn declare(&mut self, entity: SourceEntity, span: SourceSpan) {
        self.declarations.push((entity, span));
    }

    pub(crate) fn reference(&mut self, entity: SourceEntity, span: SourceSpan) {
        self.references.push((entity, span));
    }
}

fn dimension_target(
    relation: &Relation,
    line: usize,
    text: &str,
    soft: bool,
) -> Option<(DimensionMeasure, DimensionTarget)> {
    let measure = match *relation {
        Relation::Length(index, _) => DimensionMeasure::Linear(Measure::Length(index)),
        // Circle radius literals and diameters share a solver relation. Preserve the source units.
        Relation::Diameter(index, _) => {
            let property = syntax::tokens(text)
                .find_map(|(token, _)| Property::circle_size(token.text()))?
                .1;
            DimensionMeasure::Linear(if property == Property::Radius {
                Measure::Radius(index)
            } else {
                Measure::Diameter(index)
            })
        }
        Relation::Planar(Planar::Measure(measure, _)) => DimensionMeasure::Linear(measure),
        Relation::Planar(Planar::Angle(angle, _)) => {
            DimensionMeasure::Angular(AngularMeasure::Angle(angle))
        }
        Relation::Planar(Planar::Sweep(index, _)) => {
            DimensionMeasure::Angular(AngularMeasure::Sweep(index))
        }
        _ => return None,
    };
    let mut tokens = syntax::tokens(text);
    tokens.find(|(token, _)| matches!(token, Token::Punct(Symbol::Equal)))?;
    let (first, bytes) = tokens.next()?;
    let second = tokens.next();
    let (end, literal) = if let Some((_, second_bytes)) = second {
        (
            tokens
                .last()
                .map_or(second_bytes.end, |(_, bytes)| bytes.end),
            None,
        )
    } else {
        (bytes.end, first.text().parse().ok())
    };
    Some((
        measure,
        DimensionTarget {
            statement: SourceSpan {
                line,
                bytes: text.len() - text.trim_start().len()..text.len(),
            },
            value: SourceSpan {
                line,
                bytes: bytes.start..end,
            },
            literal,
            soft,
        },
    ))
}

fn same_measure(a: DimensionMeasure, b: DimensionMeasure) -> bool {
    a == b
        || matches!((a, b),
        (DimensionMeasure::Linear(Measure::Distance(a, b)), DimensionMeasure::Linear(Measure::Distance(c, d)))
            if a == d && b == c)
}

fn measured_entities(measure: DimensionMeasure) -> Vec<SourceEntity> {
    let point = |reference| match reference {
        PointRef::Origin => None,
        PointRef::Point(index) => Some(SourceEntity::Point(index)),
        PointRef::Center(index) => Some(SourceEntity::Circle(index)),
    };
    let locus = |direction| match direction {
        Locus::XAxis | Locus::YAxis => None,
        Locus::Line(index) | Locus::Segment(index) => Some(SourceEntity::Line(index)),
        Locus::Arc(index) | Locus::SupportingArc(index) => Some(SourceEntity::Arc(index)),
        Locus::Circle(index) => Some(SourceEntity::Circle(index)),
    };
    use DimensionMeasure::{Angular, Linear};
    let entities = match measure {
        Linear(Measure::Length(index)) => [Some(SourceEntity::Line(index)), None, None],
        Linear(Measure::Radius(index) | Measure::Diameter(index)) => {
            [Some(SourceEntity::Circle(index)), None, None]
        }
        Linear(
            Measure::ArcRadius(index) | Measure::ArcDiameter(index) | Measure::ArcLength(index),
        )
        | Angular(AngularMeasure::Sweep(index)) => [Some(SourceEntity::Arc(index)), None, None],
        Linear(Measure::Distance(a, b)) => [point(a), point(b), None],
        Linear(Measure::Projection(a, b, direction)) => [point(a), point(b), locus(direction)],
        Linear(Measure::Offset(a, direction)) => [point(a), locus(direction), None],
        Angular(AngularMeasure::Angle(angle)) => [locus(angle.from), locus(angle.to), None],
    };
    let mut unique = Vec::new();
    for entity in entities.into_iter().flatten() {
        if !unique.contains(&entity) {
            unique.push(entity);
        }
    }
    unique
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_with_source_map;

    #[test]
    fn dimension_sources_distinguish_literal_expression_and_ambiguous_targets() {
        let source = "# détail λ\r\nsketch dims\r\n    point A, B, C\r\n    line AB = A -- B\r\n    line BC = B -- C\r\n    circle Hole\r\n    constrain\r\n        length AB=8e1 # keep\r\n        length BC=length AB-2\r\n        Hole.radius=5\r\n        Hole.radius=5\r\n        prefer angle BC=-30\r\n    render\r\n        dimension length AB\r\n        dimension length BC above\r\n        dimension Hole.radius\r\n        dimension angle BC\r\n";
        let (_, map) = parse_with_source_map(source).unwrap();
        let read = |span: &SourceSpan| &source.lines().nth(span.line).unwrap()[span.bytes.clone()];
        let length = map.dimension(DimensionId::Annotation(14)).unwrap();
        let target = length.target.as_ref().unwrap();
        assert_eq!(read(&target.value), "8e1");
        assert_eq!(target.literal, Some(80.0));
        assert_eq!(read(&target.statement), "length AB=8e1");
        assert_eq!(length.entities, [SourceEntity::Line(0)]);
        assert_eq!(
            map.dimensions_at(target.value.line, target.value.bytes.clone())
                .next()
                .unwrap()
                .id,
            length.id
        );
        let expression = map
            .dimension(DimensionId::Annotation(15))
            .unwrap()
            .target
            .as_ref()
            .unwrap();
        assert_eq!(read(&expression.value), "length AB-2");
        assert!(expression.literal.is_none());
        let radius = map.dimension(DimensionId::Annotation(16)).unwrap();
        assert!(radius.target.is_none());
        assert_eq!(
            read(radius.annotation.as_ref().unwrap()),
            "dimension Hole.radius"
        );

        let angle = map
            .dimension(DimensionId::Annotation(17))
            .unwrap()
            .target
            .as_ref()
            .unwrap();
        assert!(angle.soft);
        assert_eq!(read(&angle.value), "-30");
        assert_eq!(angle.literal, Some(-30.0));
    }

    #[test]
    fn resolves_declarations_and_forward_references_to_exact_name_spans() {
        let source = "# contrôle λ\r\nsketch refs\r\n    construction arc arc = start---end around O # end\r\n    line CD = end--start\r\n    point start, end, O\r\n    circle H\r\n";
        let (_, map) = parse_with_source_map(source).unwrap();
        for (entity, name) in [
            (SourceEntity::Arc(0), "arc"),
            (SourceEntity::Line(0), "CD"),
            (SourceEntity::Point(0), "start"),
            (SourceEntity::Point(1), "end"),
            (SourceEntity::Point(2), "O"),
            (SourceEntity::Circle(0), "H"),
        ] {
            let span = map.declaration(entity).unwrap();
            let line = source.lines().nth(span.line).unwrap();
            assert_eq!(&line[span.bytes.clone()], name);
            assert_eq!(map.entity_at(span.line, span.bytes.start), Some(entity));
            assert_eq!(map.entity_at(span.line, span.bytes.end), None);
        }
        for (line, name, entity) in [
            (2, "start", SourceEntity::Point(0)),
            (2, "end", SourceEntity::Point(1)),
            (2, "O", SourceEntity::Point(2)),
            (3, "end", SourceEntity::Point(1)),
            (3, "start", SourceEntity::Point(0)),
        ] {
            let text = source.lines().nth(line).unwrap();
            assert_eq!(map.entity_at(line, text.find(name).unwrap()), Some(entity));
        }
        let arc_line = source.lines().nth(2).unwrap();
        assert_eq!(map.entity_at(2, arc_line.find("arc").unwrap()), None);
        assert_eq!(map.entity_at(2, arc_line.rfind("end").unwrap()), None);
    }
}
