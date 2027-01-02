//! Declaration resolution for analytic and parametric curves.
use super::*;
use crate::curve_geometry::{Curve, CurveDefinition, MAX_SKETCH_SPLINE_DEGREE};
use smallvec::{SmallVec, smallvec};

#[derive(Clone)]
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
    Spline {
        controls: Vec<&'a str>,
        explicit: Option<SplineSource<'a>>,
    },
    SplineTrim {
        guide: &'a str,
        start: &'a str,
        end: &'a str,
    },
}

#[derive(Clone)]
struct SplineSource<'a> {
    degree: Token<'a>,
    weights: Vec<SplineScalar<'a>>,
    knots: Vec<SplineScalar<'a>>,
}

type SplineScalar<'a> = SmallVec<[Token<'a>; 2]>;

pub(super) struct PendingCurve<'a> {
    declaration: Declaration,
    line: usize,
    source: CurveSource<'a>,
    spans: Option<Vec<SourceSpan>>,
}

pub(super) fn collect<'source>(
    pending: &mut Vec<PendingCurve<'source>>,
    entities: &mut EntityNames<'source>,
    map: Option<&mut SourceMap>,
    tokens: &[Token<'source>],
    spans: &DeclarationSpans<'_>,
    construction: bool,
) -> Result<(), Diagnostic> {
    let line = spans.line;
    let (name, source, operands): (_, _, SmallVec<[usize; 5]>) = match tokens {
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
            smallvec![3, 5, 6],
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
            smallvec![3, 5, 7],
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
            smallvec![3, 5, 7, 9],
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
            smallvec![3, 5, 6, 8, 10],
        ),
        [
            Word(K::Spline),
            name,
            Punct(S::Equal),
            guide,
            Word(K::From),
            start,
            Word(K::To),
            end,
        ] => (
            name.text(),
            CurveSource::SplineTrim {
                guide: guide.text(),
                start: start.text(),
                end: end.text(),
            },
            smallvec![3, 5, 7],
        ),
        [
            Word(K::Spline),
            name,
            Punct(S::Equal),
            Word(K::Controls),
            tail @ ..,
        ] => {
            let mut controls = Vec::new();
            let mut operands = SmallVec::new();
            let mut rest = tail;
            loop {
                let [point, next @ ..] = rest else {
                    return Err(syntax(line, "expected a named spline control point"));
                };
                if !identifier(point.text()) {
                    return Err(syntax(line, "expected a named spline control point"));
                }
                if map.is_some() {
                    operands.push(tokens.len() - rest.len());
                }
                controls.push(point.text());
                if let [Punct(S::Comma), following @ ..] = next {
                    rest = following;
                } else {
                    rest = next;
                    break;
                }
            }
            let explicit = if rest.is_empty() {
                if controls.len() != 4 {
                    return Err(syntax(
                        line,
                        "the cubic shorthand needs four controls; otherwise supply degree, weights, and knots",
                    ));
                }
                None
            } else {
                let [Word(K::Degree), degree, Word(K::Weights), rest @ ..] = rest else {
                    return Err(syntax(
                        line,
                        "expected 'degree N weights ... knots ...' after controls",
                    ));
                };
                let (weights, rest) = value_list(rest, line)?;
                let [Word(K::Knots), rest @ ..] = rest else {
                    return Err(syntax(line, "expected 'knots' after the spline weights"));
                };
                let (knots, trailing) = value_list(rest, line)?;
                if !trailing.is_empty() {
                    return Err(syntax(line, "expected comma-separated knot values"));
                }
                Some(SplineSource {
                    degree: *degree,
                    weights,
                    knots,
                })
            };
            (
                name.text(),
                CurveSource::Spline { controls, explicit },
                operands,
            )
        }
        [Word(K::Spline), ..] => {
            return Err(syntax(
                line,
                "expected 'spline NAME = controls ...' or 'spline NAME = GUIDE from START to END'",
            ));
        }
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
        let span = |index| spans.get(index).expect("mapped declaration token");
        map.declare(entity, span(1));
        operands.into_iter().map(span).collect()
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
    entities: &EntityNames<'_>,
    sketch: &mut Sketch,
    parameters: &parameters::Values<'_>,
    mut map: Option<&mut SourceMap>,
) -> Result<(), Diagnostic> {
    for curve in &pending {
        let line = curve.line;
        let definition = match &curve.source {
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
                CurveDefinition::Ellipse {
                    center,
                    major,
                    minor,
                }
            }
            CurveSource::Trim { guide, start, end } => {
                let Some(Entity::Curve(guide)) = entities.get(*guide).copied() else {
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
                CurveDefinition::EllipseTrim {
                    guide,
                    start,
                    end,
                    sweep_slot,
                }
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
                CurveDefinition::Parabola {
                    vertex,
                    focus,
                    start,
                    end,
                }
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
                CurveDefinition::Hyperbola {
                    center,
                    vertex,
                    conjugate,
                    start,
                    end,
                }
            }
            CurveSource::Spline { controls, explicit } => {
                let controls: Vec<_> = controls
                    .iter()
                    .map(|name| point(entities, name, line))
                    .collect::<Result<_, _>>()?;
                if controls.len() > MAX_PARAMETERS {
                    return Err(syntax(line, "a spline can have at most 96 controls"));
                }
                let (degree, mut weights, knots) = if let Some(explicit) = explicit {
                    let value = |tokens: &[Token<'_>]| {
                        parameters::evaluate(tokens, sketch.units, line, |name| {
                            parameters
                                .get(name)
                                .copied()
                                .ok_or_else(|| parameters::unknown(name, line, entities))
                        })?
                        .as_target(parameters::QuantityKind::Scalar, line)
                    };
                    let degree = value(&[explicit.degree])?;
                    if degree.fract() != 0.0
                        || !(1.0..=MAX_SKETCH_SPLINE_DEGREE as f64).contains(&degree)
                    {
                        return Err(syntax(
                            line,
                            format!(
                                "spline degree must be an integer from 1 to {MAX_SKETCH_SPLINE_DEGREE}"
                            ),
                        ));
                    }
                    let weights = explicit
                        .weights
                        .iter()
                        .map(|tokens| value(tokens))
                        .collect::<Result<Vec<_>, _>>()?;
                    let knots = explicit
                        .knots
                        .iter()
                        .map(|tokens| value(tokens))
                        .collect::<Result<Vec<_>, _>>()?;
                    (degree as usize, weights, knots)
                } else {
                    (
                        3,
                        vec![1.0; 4],
                        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
                    )
                };
                validate_spline(controls.len(), degree, &weights, &knots, line)?;
                let maximum = weights.iter().copied().fold(0.0, f64::max);
                weights.iter_mut().for_each(|weight| *weight /= maximum);
                if weights
                    .iter()
                    .any(|&weight| weight < f64::MIN_POSITIVE.sqrt())
                {
                    return Err(syntax(
                        line,
                        "relative spline weights exceed numerical precision",
                    ));
                }
                CurveDefinition::Spline {
                    degree,
                    controls,
                    weights,
                    knots,
                }
            }
            CurveSource::SplineTrim { guide, start, end } => {
                let Some(Entity::Curve(guide)) = entities.get(*guide).copied() else {
                    return Err(syntax(line, "expected a declared spline as the trim guide"));
                };
                if !matches!(pending[guide].source, CurveSource::Spline { .. }) {
                    return Err(syntax(
                        line,
                        "a spline trim guide must be an untrimmed spline",
                    ));
                }
                let (start, end) = trim_points(entities, start, end, line)?;
                CurveDefinition::SplineTrim { guide, start, end }
            }
        };
        if let (Some(map), Some(spans)) = (map.as_deref_mut(), &curve.spans) {
            map_references(map, &definition, spans);
        }
        sketch.curves.push(Curve {
            declaration: curve.declaration.clone(),
            source_line: line,
            definition,
        });
    }
    Ok(())
}

fn map_references(map: &mut SourceMap, definition: &CurveDefinition, spans: &[SourceSpan]) {
    let mut references = |guide, points: &[usize]| {
        let mut spans = spans.iter().cloned();
        if let Some(guide) = guide
            && let Some(span) = spans.next()
        {
            map.reference(Entity::Curve(guide), span);
        }
        for (&point, span) in points.iter().zip(spans) {
            map.reference(Entity::Point(point), span);
        }
    };
    match *definition {
        CurveDefinition::Ellipse {
            center,
            major,
            minor,
        } => references(None, &[center, major, minor]),
        CurveDefinition::EllipseTrim {
            guide, start, end, ..
        }
        | CurveDefinition::SplineTrim { guide, start, end } => {
            references(Some(guide), &[start, end])
        }
        CurveDefinition::Parabola {
            vertex,
            focus,
            start,
            end,
        } => references(None, &[vertex, focus, start, end]),
        CurveDefinition::Hyperbola {
            center,
            vertex,
            conjugate,
            start,
            end,
        } => references(None, &[center, vertex, conjugate, start, end]),
        CurveDefinition::Spline { ref controls, .. } => references(None, controls),
    }
}

fn trim_points(
    entities: &EntityNames<'_>,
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

fn value_list<'a, 't>(
    mut tokens: &'t [Token<'a>],
    line: usize,
) -> Result<(Vec<SplineScalar<'a>>, &'t [Token<'a>]), Diagnostic> {
    let mut values = Vec::new();
    loop {
        let size = match tokens {
            [Punct(S::Add | S::Subtract), Token::Text(number), ..]
                if number.parse::<f64>().is_ok() =>
            {
                2
            }
            [Word(_) | Token::Text(_), ..] => 1,
            _ => return Err(syntax(line, "expected a scalar value in the spline list")),
        };
        let next = &tokens[size..];
        values.push(SmallVec::from_slice(&tokens[..size]));
        if let [Punct(S::Comma), following @ ..] = next {
            tokens = following;
        } else {
            return Ok((values, next));
        }
    }
}

fn validate_spline(
    controls: usize,
    degree: usize,
    weights: &[f64],
    knots: &[f64],
    line: usize,
) -> Result<(), Diagnostic> {
    if controls <= degree {
        return Err(syntax(line, "a spline needs more controls than its degree"));
    }
    if weights.len() != controls || weights.iter().any(|&weight| weight <= 0.0) {
        return Err(syntax(
            line,
            "a spline needs one positive weight per control",
        ));
    }
    if knots.len() != controls + degree + 1 || knots.windows(2).any(|knot| knot[0] > knot[1]) {
        return Err(syntax(
            line,
            "a spline needs controls + degree + 1 nondecreasing knots",
        ));
    }
    let (start, end) = (knots[degree], knots[controls]);
    if start >= end
        || knots[..degree].iter().any(|&knot| knot != start)
        || knots[controls + 1..].iter().any(|&knot| knot != end)
    {
        return Err(syntax(
            line,
            "spline knots must be clamped at both ends with a nonempty domain",
        ));
    }
    if !(end - start).is_finite() {
        return Err(syntax(line, "the spline knot interval is too wide"));
    }
    let interior = &knots[degree + 1..controls];
    if interior.iter().any(|&knot| knot == start || knot == end)
        || interior
            .chunk_by(|a, b| a == b)
            .any(|group| group.len() > degree)
    {
        return Err(syntax(
            line,
            "interior knot multiplicity cannot exceed the spline degree",
        ));
    }
    Ok(())
}
