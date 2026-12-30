//! Declaration resolution for analytic and parametric curves.
use super::*;
use crate::curve_geometry::{Curve, CurveDefinition};

#[derive(Clone, Copy)]
enum CurveSource<'a> {
    Axes([&'a str; 3]),
    Trim {
        guide: &'a str,
        start: &'a str,
        end: &'a str,
    },
    Parabola {
        frame: [&'a str; 2],
        ends: [&'a str; 2],
    },
    Hyperbola {
        frame: [&'a str; 3],
        ends: [&'a str; 2],
    },
}

pub(super) struct PendingCurve<'a> {
    declaration: Declaration,
    line: usize,
    source: CurveSource<'a>,
    spans: Option<Vec<SourceSpan>>,
}

pub(super) fn collect<'a>(
    pending: &mut Vec<PendingCurve<'a>>,
    entities: &mut HashMap<String, Entity>,
    map: Option<&mut SourceMap>,
    tokens: &[Token<'a>],
    token_spans: &[std::ops::Range<usize>],
    (line, offset): (usize, usize),
    construction: bool,
) -> Result<(), Diagnostic> {
    let (name, source, operands) = match tokens {
        [
            Word(K::Ellipse),
            name,
            Punct(S::Equal),
            center,
            Word(K::Axes),
            major,
            minor,
        ] => (
            name.text(),
            CurveSource::Axes([center.text(), major.text(), minor.text()]),
            &[3, 5, 6][..],
        ),
        [
            Word(K::Ellipse),
            name,
            Punct(S::Equal),
            guide,
            Word(K::From),
            start,
            Word(K::To),
            end,
        ] => (
            name.text(),
            CurveSource::Trim {
                guide: guide.text(),
                start: start.text(),
                end: end.text(),
            },
            &[3, 5, 7][..],
        ),
        [
            Word(K::Parabola),
            name,
            Punct(S::Equal),
            vertex,
            Word(K::Focus),
            focus,
            Word(K::From),
            start,
            Word(K::To),
            end,
        ] => (
            name.text(),
            CurveSource::Parabola {
                frame: [vertex.text(), focus.text()],
                ends: [start.text(), end.text()],
            },
            &[3, 5, 7, 9][..],
        ),
        [
            Word(K::Hyperbola),
            name,
            Punct(S::Equal),
            center,
            Word(K::Axes),
            vertex,
            conjugate,
            Word(K::From),
            start,
            Word(K::To),
            end,
        ] => (
            name.text(),
            CurveSource::Hyperbola {
                frame: [center.text(), vertex.text(), conjugate.text()],
                ends: [start.text(), end.text()],
            },
            &[3, 5, 6, 8, 10][..],
        ),
        [Word(K::Parabola), ..] => {
            return Err(syntax(
                line,
                "expected 'parabola NAME = VERTEX focus FOCUS from START to END'",
            ));
        }
        [Word(K::Hyperbola), ..] => {
            return Err(syntax(
                line,
                "expected 'hyperbola NAME = CENTER axes VERTEX CONJUGATE from START to END'",
            ));
        }
        _ => {
            return Err(syntax(
                line,
                "expected 'ellipse NAME = CENTER axes MAJOR MINOR' or 'ellipse NAME = GUIDE from START to END'",
            ));
        }
    };
    let entity = Entity::Curve(pending.len());
    declare(entities, name, entity, line)?;
    let spans = map.map(|map| {
        let span = |index: usize| {
            let bytes = &token_spans[index + usize::from(construction)];
            SourceSpan {
                line: line - 1,
                bytes: offset + bytes.start..offset + bytes.end,
            }
        };
        map.declare(entity, span(1));
        operands.iter().copied().map(span).collect()
    });
    pending.push(PendingCurve {
        declaration: Declaration {
            name: name.into(),
            construction,
        },
        line,
        source,
        spans,
    });
    Ok(())
}

pub(super) fn resolve(
    pending: Vec<PendingCurve<'_>>,
    entities: &HashMap<String, Entity>,
    sketch: &mut Sketch,
    mut map: Option<&mut SourceMap>,
) -> Result<(), Diagnostic> {
    for curve in &pending {
        let line = curve.line;
        let (definition, references) = match curve.source {
            CurveSource::Axes(tips) => {
                let [center, major, minor] = [
                    point(entities, tips[0], line)?,
                    point(entities, tips[1], line)?,
                    point(entities, tips[2], line)?,
                ];
                if center == major || center == minor || major == minor {
                    return Err(syntax(
                        line,
                        "an ellipse needs distinct center and axis tip points",
                    ));
                }
                (
                    CurveDefinition::Ellipse {
                        center,
                        major,
                        minor,
                    },
                    [center, major, minor].map(Entity::Point).to_vec(),
                )
            }
            CurveSource::Trim { guide, start, end } => {
                let Some(Entity::Curve(guide)) = entities.get(guide).copied() else {
                    return Err(syntax(
                        line,
                        "expected a declared full ellipse as the trim guide",
                    ));
                };
                if !matches!(pending[guide].source, CurveSource::Axes(_)) {
                    return Err(syntax(line, "a trim guide must be a full ellipse"));
                }
                let (start, end) = (point(entities, start, line)?, point(entities, end, line)?);
                if start == end {
                    return Err(syntax(
                        line,
                        "a trimmed ellipse needs two distinct endpoint names",
                    ));
                }
                let sweep_slot = sketch.curve_sweeps;
                sketch.curve_sweeps += 1;
                if sketch.parameter_count() > MAX_PARAMETERS {
                    return Err(diagnostic(
                        "sketch_limit",
                        Some(line),
                        "at most 96 geometric parameters are supported",
                    ));
                }
                (
                    CurveDefinition::EllipseTrim {
                        guide,
                        start,
                        end,
                        sweep_slot,
                    },
                    vec![
                        Entity::Curve(guide),
                        Entity::Point(start),
                        Entity::Point(end),
                    ],
                )
            }
            CurveSource::Parabola {
                frame: [vertex, focus],
                ends: [start, end],
            } => {
                let (vertex, focus) = (
                    point(entities, vertex, line)?,
                    point(entities, focus, line)?,
                );
                let (start, end) = trim_points(entities, start, end, line)?;
                if vertex == focus {
                    return Err(syntax(
                        line,
                        "a parabola needs distinct vertex and focus points",
                    ));
                }
                (
                    CurveDefinition::Parabola {
                        vertex,
                        focus,
                        start,
                        end,
                    },
                    [vertex, focus, start, end].map(Entity::Point).to_vec(),
                )
            }
            CurveSource::Hyperbola {
                frame: [center, vertex, conjugate],
                ends: [start, end],
            } => {
                let (center, vertex, conjugate) = (
                    point(entities, center, line)?,
                    point(entities, vertex, line)?,
                    point(entities, conjugate, line)?,
                );
                let (start, end) = trim_points(entities, start, end, line)?;
                if center == vertex || center == conjugate || vertex == conjugate {
                    return Err(syntax(
                        line,
                        "a hyperbola needs distinct center, vertex and conjugate tip points",
                    ));
                }
                (
                    CurveDefinition::Hyperbola {
                        center,
                        vertex,
                        conjugate,
                        start,
                        end,
                    },
                    [center, vertex, conjugate, start, end]
                        .map(Entity::Point)
                        .to_vec(),
                )
            }
        };
        if let (Some(map), Some(spans)) = (map.as_deref_mut(), &curve.spans) {
            for (entity, span) in references.into_iter().zip(spans) {
                map.reference(entity, span.clone());
            }
        }
        sketch.curves.push(Curve {
            declaration: curve.declaration.clone(),
            source_line: line,
            definition,
        });
    }
    Ok(())
}

fn trim_points(
    entities: &HashMap<String, Entity>,
    start: &str,
    end: &str,
    line: usize,
) -> Result<(usize, usize), Diagnostic> {
    let (start, end) = (point(entities, start, line)?, point(entities, end, line)?);
    if start == end {
        return Err(syntax(line, "a curve trim needs distinct endpoint names"));
    }
    Ok((start, end))
}
