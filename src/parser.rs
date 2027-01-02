use super::*;
mod completion;
mod contact_syntax;
mod curves;
mod parameters;
pub(crate) use parameters::expression_tail;
mod relations;

use crate::SourceEntity as Entity;
use crate::dimensions::DimensionExpression;
use crate::planar::AngleTarget;
use crate::source_map::{RowRange, dimension_target, unique_dimension_target};
use parameters::QuantityKind;
use relations::OperandReader;
use smallvec::SmallVec;
use std::collections::HashMap;
use std::ops::Range;
use syntax::{
    Keyword as K, LineTokens, Symbol as S, Token,
    Token::{Punct, Word},
    TokenSpans,
};

pub use completion::{
    CompletionIndex, CompletionQuery, ConstraintOperandCompletion, ConstraintOperandSite,
    DeclarationCompletion, DeclarationOperandSite, OperandSuggestionKind, PointCompletion,
    PointCompletionContext, PointSuggestionKind, SourceCompletion, complete_point_constraint,
};

const MAX_SOURCE_BYTES: usize = 64 * 1024;
const _: () = assert!(MAX_SOURCE_BYTES <= u16::MAX as usize + 1);
const MAX_PARAMETERS: usize = 96;
const MAX_DECLARATIONS: usize = 192;
const MAX_CONSTRAINTS: usize = 192;

type EntityNames<'source> = HashMap<&'source str, Entity>;
struct DeclarationSpans<'a> {
    line: usize,
    indent: usize,
    tokens: &'a [Range<usize>],
}

impl DeclarationSpans<'_> {
    fn get(&self, index: usize) -> Option<SourceSpan> {
        self.tokens.get(index).map(|span| SourceSpan {
            line: self.line - 1,
            bytes: self.indent + span.start..self.indent + span.end,
        })
    }
}

#[derive(Default)]
struct MappedRows {
    rows: SmallVec<[MappedRow; 16]>,
    tokens: SmallVec<[RowRange; 96]>,
}

struct MappedRow {
    line: u16,
    bytes: RowRange,
    tokens: RowRange,
}

impl MappedRows {
    fn push(&mut self, line: usize, bytes: Range<usize>, tokens: &[Range<usize>]) {
        let start = self.tokens.len();
        self.tokens.extend(
            tokens
                .iter()
                .map(|span| RowRange::new(bytes.start + span.start..bytes.start + span.end)),
        );
        // The header and line breaks leave fewer than 64 KiB for
        // any body row, the zero-based line index, or the token arena.
        self.rows.push(MappedRow {
            line: (line - 1) as u16,
            bytes: RowRange::new(bytes),
            tokens: RowRange::new(start..self.tokens.len()),
        });
    }

    fn get(&self, line: usize) -> (SourceSpan, &[RowRange]) {
        let index = self
            .rows
            .binary_search_by_key(&(line - 1), |row| usize::from(row.line))
            .expect("mapped row was recorded during parsing");
        let row = &self.rows[index];
        (
            SourceSpan {
                line: line - 1,
                bytes: row.bytes.indices(),
            },
            &self.tokens[row.tokens.indices()],
        )
    }
}

enum Block {
    Constraints { indent: Option<usize> },
    Render { indent: Option<usize> },
}

#[derive(Default)]
struct RenderSwitches {
    dimensions: Option<(bool, usize)>,
    construction: Option<(bool, usize)>,
}

struct PendingLine<'a> {
    line: usize,
    declaration: Declaration,
    start: &'a str,
    end: &'a str,
    style: LineStyle,
    endpoint_spans: Option<[SourceSpan; 2]>,
}

struct PendingArc<'a> {
    chord: PendingLine<'a>,
    center: Option<&'a str>,
    center_span: Option<SourceSpan>,
}

enum PendingConstraint<'a> {
    Statement(Vec<Token<'a>>),
    PointPlacement(Vec<Token<'a>>),
    ArcFrom {
        part: &'a str,
        guide: &'a str,
    },
    Extended {
        hit: &'a str,
        guide: &'a str,
        target: &'a str,
    },
    Rigid {
        soft: bool,
        disabled: bool,
        indent: Option<usize>,
        members: Vec<(usize, Vec<Token<'a>>)>,
    },
}

pub fn parse(source: &str) -> Result<Sketch, Diagnostic> {
    parse_sketch(source, None)
}

/// Parse a sketch with source ranges for declarations, point references, and dimensions.
pub fn parse_with_source_map(source: &str) -> Result<(Sketch, SourceMap), Diagnostic> {
    let mut map = SourceMap::default();
    let sketch = parse_sketch(source, Some(&mut map))?;
    map.map_ellipse_drag_axes(&sketch);
    map.map_grid_points(&sketch);
    Ok((sketch, map))
}

fn parse_sketch(
    source: &str,
    mut source_map: Option<&mut SourceMap>,
) -> Result<Sketch, Diagnostic> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(diagnostic("sketch_limit", None, "source exceeds 64 KiB"));
    }
    let mut input = source.lines().enumerate().filter_map(|(index, text)| {
        let text = text.split('#').next().unwrap_or_default().trim_end();
        (!text.is_empty()).then_some((index + 1, text))
    });
    let Some((line, header)) = input.next() else {
        return Err(syntax(1, "expected 'sketch NAME'"));
    };
    if header.starts_with(char::is_whitespace) {
        return Err(syntax(line, "the sketch header must start at column 1"));
    }
    let mut header = header.split_whitespace();
    let (Some(operation), Some(name), None) = (header.next(), header.next(), header.next()) else {
        return Err(syntax(line, "expected 'sketch NAME'"));
    };
    if K::parse(operation) != Some(K::Sketch) {
        return Err(syntax(line, "expected 'sketch NAME'"));
    }
    if !identifier(name) {
        return Err(syntax(line, "invalid sketch name"));
    }
    if K::parse(name).is_some_and(K::is_axis) {
        return Err(syntax(
            line,
            format!("'{name}' is a built-in sketch reference. Choose another sketch name."),
        ));
    }

    let mut sketch = Sketch {
        name: name.into(),
        units: Units::default(),
        grid: None,
        points: Vec::new(),
        lines: Vec::new(),
        circles: Vec::new(),
        arcs: Vec::new(),
        curves: Vec::new(),
        curve_sweeps: 0,
        constraints: Vec::new(),
        references: Vec::new(),
        render: RenderOptions::default(),
        dimension_annotations: Vec::new(),
        drafting_annotations: Vec::new(),
        hatch_annotations: Vec::new(),
    };
    let mut entities = HashMap::new();
    let mut bindings = parameters::Bindings::default();
    let mut pending_grid = None;
    let mut pending_lines = Vec::new();
    let mut pending_arcs = Vec::new();
    let mut pending_curves = Vec::new();
    let mut pending_constraints = Vec::new();
    let mut declaration_references = Vec::new();
    let mut pending_dimensions = Vec::new();
    let mut pending_references = Vec::new();
    let mut pending_drafting = Vec::new();
    let mut pending_hatches = Vec::new();
    let mut render_switches = RenderSwitches::default();
    let mut body_indent = None;
    let mut block = None;
    let mut seen_units = false;
    let mut mapped_rows = source_map.is_some().then(MappedRows::default);
    let mut last_line = line;
    for (line, text) in input {
        last_line = line;
        let content = text.trim_start();
        let indent = text.len() - content.len();
        if indent == 0 || text[..indent].bytes().any(|byte| byte != b' ') {
            return Err(syntax(line, "indent the sketch body with spaces"));
        }
        let body_indent = *body_indent.get_or_insert(indent);
        if indent < body_indent {
            return Err(syntax(line, "unexpected indentation"));
        }
        let (tokens, token_spans) = if mapped_rows.is_some() {
            syntax::line_tokens(content)
        } else {
            (
                syntax::tokens(content).map(|(token, _)| token).collect(),
                TokenSpans::new(),
            )
        };
        if indent > body_indent {
            match &mut block {
                Some(Block::Constraints { indent: base }) => {
                    if let Some(rows) = &mut mapped_rows {
                        let keep = base.is_none_or(|base| indent == base);
                        rows.push(
                            line,
                            indent..text.len(),
                            if keep { &token_spans } else { &[] },
                        );
                    }
                    if base.is_none()
                        && let Some(site) = source_map
                            .as_mut()
                            .and_then(|map| map.constraint_insertion.as_mut())
                    {
                        site.row_indent = indent;
                    }
                    collect_constraint(
                        &mut pending_constraints,
                        *base.get_or_insert(indent),
                        indent,
                        line,
                        tokens,
                    )?;
                }
                Some(Block::Render { indent: base }) => {
                    if indent != *base.get_or_insert(indent) {
                        return Err(syntax(line, "unexpected indentation"));
                    }
                    if matches!(tokens.first(), Some(Word(K::Dimension))) {
                        if pending_dimensions.len() == MAX_CONSTRAINTS {
                            return Err(diagnostic(
                                "sketch_limit",
                                Some(line),
                                "at most 192 dimension annotations are supported",
                            ));
                        }
                        if let Some(rows) = &mut mapped_rows {
                            rows.push(line, indent..text.len(), &[]);
                        }
                        pending_dimensions.push((line, tokens.into_vec()));
                    } else if matches!(
                        tokens.first(),
                        Some(Word(K::Centerline | K::Centermark | K::Cutline))
                    ) {
                        if pending_drafting.len() == MAX_DECLARATIONS {
                            return Err(diagnostic(
                                "sketch_limit",
                                Some(line),
                                "at most 192 drafting annotations are supported",
                            ));
                        }
                        if let Some(rows) = &mut mapped_rows {
                            rows.push(line, indent..text.len(), &token_spans);
                        }
                        pending_drafting.push((line, tokens.into_vec()));
                    } else if matches!(tokens.first(), Some(Word(K::Hatch))) {
                        if pending_hatches.len() == MAX_DECLARATIONS {
                            return Err(diagnostic(
                                "sketch_limit",
                                Some(line),
                                "at most 192 hatch annotations are supported",
                            ));
                        }
                        pending_hatches.push((line, tokens.into_vec()));
                    } else {
                        parse_render_option(&mut render_switches, line, &tokens)?;
                    }
                }
                None => return Err(syntax(line, "unexpected indentation")),
            }
            continue;
        }

        block = None;
        let (construction, tokens) = match tokens.as_slice() {
            [Word(K::Construction), rest @ ..] => (true, rest),
            tokens => (false, tokens),
        };
        let spans = DeclarationSpans {
            line,
            indent,
            tokens: token_spans
                .get(usize::from(construction)..)
                .unwrap_or_default(),
        };
        let tokens = match tokens {
            [
                Word(K::Point),
                name,
                Punct(S::Equal),
                Word(method @ (K::Intersection | K::Extended)),
                Punct(S::Open),
                first,
                Punct(S::Comma),
                second,
                Punct(S::Close),
            ] => {
                let count = if *method == K::Intersection { 2 } else { 1 };
                if pending_constraints.len() + count > MAX_CONSTRAINTS {
                    return Err(diagnostic(
                        "sketch_limit",
                        Some(line),
                        "the derived point exceeds the limit of 192 constraints",
                    ));
                }
                if let Some(rows) = &mut mapped_rows {
                    rows.push(line, indent..text.len(), &[]);
                }
                if *method == K::Extended {
                    pending_constraints.push((
                        line,
                        PendingConstraint::Extended {
                            hit: name.text(),
                            guide: first.text(),
                            target: second.text(),
                        },
                    ));
                } else {
                    for operand in [first, second] {
                        pending_constraints.push((
                            line,
                            PendingConstraint::Statement(vec![Word(K::On), *name, *operand]),
                        ));
                    }
                }
                for (index, operand) in [(5, first), (7, second)] {
                    if let Some(span) = spans.get(index) {
                        let operand_name = operand.text();
                        let entity_name = syntax::Property::split(operand_name)
                            .map_or(operand_name, |(name, _)| name);
                        declaration_references.push((entity_name, span));
                    }
                }
                &tokens[..2]
            }
            [Word(K::Point), _, Punct(S::Equal), values @ ..] => {
                if matches!(
                    values,
                    [Word(K::Intersection | K::Extended), Punct(S::Open), ..]
                ) {
                    return Err(syntax(
                        line,
                        "expected 'intersection(FIRST, SECOND)' or 'extended(GUIDE, TARGET)'",
                    ));
                }
                if pending_constraints.len() == MAX_CONSTRAINTS {
                    return Err(diagnostic(
                        "sketch_limit",
                        Some(line),
                        "the initialized point exceeds the limit of 192 constraints",
                    ));
                }
                if let Some(rows) = &mut mapped_rows {
                    rows.push(line, indent..text.len(), &spans.tokens[1..]);
                    // Arithmetic contains no entity references. Collect only
                    // the point or path operands of the placement itself.
                    if !matches!(values, [Punct(S::Open), ..]) {
                        for (index, token) in values.iter().enumerate() {
                            if !identifier(token.text())
                                && syntax::Property::split(token.text()).is_none()
                            {
                                continue;
                            }
                            if index == 0 && midpoint_call(values).is_some() {
                                continue;
                            }
                            if let Some(span) = spans.get(3 + index) {
                                let name = syntax::Property::split(token.text())
                                    .map_or(token.text(), |(name, _)| name);
                                declaration_references.push((name, span));
                            }
                        }
                    }
                }
                pending_constraints.push((
                    line,
                    PendingConstraint::PointPlacement(tokens[1..].to_vec()),
                ));
                &tokens[..2]
            }
            _ => tokens,
        };
        match tokens {
            [Word(K::Constrain)] if !construction => {
                block = Some(Block::Constraints { indent: None });
                if let Some(map) = source_map.as_mut() {
                    map.constraint_insertion = Some(crate::source_map::ConstraintInsertion {
                        after_line: line - 1,
                        header_indent: None,
                        row_indent: indent * 2,
                    });
                }
            }
            [Word(K::Render)] if !construction => block = Some(Block::Render { indent: None }),
            [Word(K::Param), name, Punct(S::Equal), expression @ ..]
                if !construction && !expression.is_empty() =>
            {
                bindings.collect(line, name.text(), expression)?;
            }
            [Word(K::Param), ..] if !construction => {
                return Err(syntax(line, "expected 'param NAME = EXPRESSION'"));
            }
            [Word(K::Reference), name, Punct(S::Equal), measure @ ..]
                if !construction && !measure.is_empty() =>
            {
                validate_name(name.text(), "reference", line)?;
                if pending_references.len() == MAX_DECLARATIONS {
                    return Err(diagnostic(
                        "sketch_limit",
                        Some(line),
                        "at most 192 named references are supported",
                    ));
                }
                pending_references.push((line, name.text(), measure.to_vec()));
            }
            [Word(K::Reference), ..] if !construction => {
                return Err(syntax(line, "expected 'reference NAME = MEASUREMENT'"));
            }
            [Word(K::Grid), args @ ..] if !construction => {
                if pending_grid.is_some() {
                    return Err(syntax(line, "duplicate grid declaration"));
                }
                pending_grid = Some((line, args.to_vec()));
            }
            [Word(K::Units), unit] if !construction && !seen_units => {
                seen_units = true;
                sketch.units = Units::from_source(unit.text())
                    .ok_or_else(|| syntax(line, "expected units mm, cm, m or in"))?;
            }
            [Word(K::Point), names @ ..] | [Word(K::Circle), names @ ..] => {
                let is_point = matches!(tokens[0], Word(K::Point));
                if names.is_empty() || names.len() % 2 == 0 {
                    return Err(syntax(line, "expected a comma-separated list of names"));
                }
                for (index, name) in names.iter().enumerate() {
                    if index % 2 == 1 {
                        if !matches!(name, Punct(S::Comma)) {
                            return Err(syntax(line, "expected ',' between names"));
                        }
                        continue;
                    }
                    if sketch.circle_offset(sketch.circles.len())
                        + pending_arcs.len()
                        + if is_point { 2 } else { 3 }
                        > MAX_PARAMETERS
                    {
                        return Err(diagnostic(
                            "sketch_limit",
                            Some(line),
                            "at most 96 geometric parameters are supported",
                        ));
                    }
                    let entity = if is_point {
                        Entity::Point(sketch.points.len())
                    } else {
                        Entity::Circle(sketch.circles.len())
                    };
                    declare(&mut entities, name.text(), entity, line)?;
                    if let (Some(map), Some(span)) = (&mut source_map, spans.get(index + 1)) {
                        map.declare(entity, span);
                    }
                    let declarations = if is_point {
                        &mut sketch.points
                    } else {
                        &mut sketch.circles
                    };
                    declarations.push(Declaration {
                        name: name.text().into(),
                        construction,
                    });
                }
            }
            [
                Word(kind @ (K::Line | K::Arc)),
                name,
                Punct(S::Equal),
                definition @ ..,
            ] => {
                let is_arc = *kind == K::Arc;
                let (start, end, style, center, endpoint_indices) = match definition {
                    [guide, Word(K::From), start, Word(K::To), end] => {
                        if name.text() == guide.text() {
                            return Err(syntax(
                                line,
                                "a path needs a different entity as its guide",
                            ));
                        }
                        if pending_constraints.len() >= MAX_CONSTRAINTS {
                            return Err(diagnostic(
                                "sketch_limit",
                                Some(line),
                                "the guide relation exceeds the limit of 192 constraints",
                            ));
                        }
                        let pending = if is_arc {
                            PendingConstraint::ArcFrom {
                                part: name.text(),
                                guide: guide.text(),
                            }
                        } else {
                            PendingConstraint::Statement(vec![Word(K::Collinear), *guide, *name])
                        };
                        if let Some(rows) = &mut mapped_rows {
                            rows.push(line, indent..text.len(), &[]);
                        }
                        pending_constraints.push((line, pending));
                        if let Some(span) = spans.get(3) {
                            declaration_references.push((guide.text(), span));
                        }
                        (start, end, LineStyle::Default, None, [5, 7])
                    }
                    [
                        start,
                        operator @ Punct(S::Line | S::DashedLine),
                        end,
                        suffix @ ..,
                    ] => {
                        let center = match suffix {
                            [] => None,
                            [Word(K::Around), center] if is_arc => Some(center.text()),
                            _ if is_arc => {
                                return Err(syntax(
                                    line,
                                    format!(
                                        "expected 'around CENTER'; set the sweep with '{}.sweep' under constrain",
                                        name.text()
                                    ),
                                ));
                            }
                            _ => return Err(syntax(line, "unexpected tokens after line endpoint")),
                        };
                        (start, end, stroke_style(*operator), center, [3, 5])
                    }
                    _ => {
                        let kind = kind.spelling();
                        return Err(syntax(
                            line,
                            format!(
                                "expected '{kind} NAME = START -- END' or '{kind} NAME = GUIDE from START to END'"
                            ),
                        ));
                    }
                };
                let entity = if is_arc {
                    if sketch.circle_offset(sketch.circles.len()) + pending_arcs.len()
                        >= MAX_PARAMETERS
                    {
                        return Err(diagnostic(
                            "sketch_limit",
                            Some(line),
                            "at most 96 geometric parameters are supported",
                        ));
                    }
                    Entity::Arc(pending_arcs.len())
                } else {
                    Entity::Line(pending_lines.len())
                };
                declare(&mut entities, name.text(), entity, line)?;
                if let (Some(map), Some(span)) = (&mut source_map, spans.get(1)) {
                    map.declare(entity, span);
                }
                let chord = PendingLine {
                    line,
                    declaration: Declaration {
                        name: name.text().into(),
                        construction,
                    },
                    start: start.text(),
                    end: end.text(),
                    style,
                    endpoint_spans: spans
                        .get(endpoint_indices[0])
                        .zip(spans.get(endpoint_indices[1]))
                        .map(|(start, end)| [start, end]),
                };
                if is_arc {
                    pending_arcs.push(PendingArc {
                        chord,
                        center,
                        center_span: center.and_then(|_| spans.get(7)),
                    });
                } else {
                    pending_lines.push(chord);
                }
            }
            [
                Word(K::Ellipse | K::Parabola | K::Hyperbola | K::Spline),
                ..,
            ] => {
                curves::collect(
                    &mut pending_curves,
                    &mut entities,
                    source_map.as_deref_mut(),
                    tokens,
                    &spans,
                    construction,
                )?;
            }
            _ => {
                return Err(syntax(
                    line,
                    "expected units, param, point, line, circle, arc, ellipse, parabola, hyperbola, constrain or render",
                ));
            }
        }
    }
    for PendingLine {
        line,
        declaration,
        start,
        end,
        style,
        endpoint_spans,
    } in pending_lines
    {
        let start = point(&entities, start, line)?;
        let end = point(&entities, end, line)?;
        if start == end {
            return Err(syntax(line, "a line needs two distinct point names"));
        }
        if let (Some(map), Some([start_span, end_span])) = (&mut source_map, endpoint_spans) {
            map.reference(SourceEntity::Point(start), start_span);
            map.reference(SourceEntity::Point(end), end_span);
        }
        sketch.lines.push(Line {
            declaration,
            start,
            end,
            style,
        });
    }
    let arc_centers = resolve_arc_centers(&pending_arcs, &pending_constraints, &entities, &sketch)?;
    for (
        PendingArc {
            chord, center_span, ..
        },
        center,
    ) in pending_arcs.into_iter().zip(arc_centers)
    {
        let start = point(&entities, chord.start, chord.line)?;
        let end = point(&entities, chord.end, chord.line)?;
        if start == end || start == center || end == center {
            return Err(syntax(
                chord.line,
                "an arc needs distinct start, end and center points",
            ));
        }
        if let (Some(map), Some([start_span, end_span])) = (&mut source_map, chord.endpoint_spans) {
            map.reference(SourceEntity::Point(start), start_span);
            map.reference(SourceEntity::Point(end), end_span);
            if let Some(span) = center_span {
                map.reference(SourceEntity::Point(center), span);
            }
        }
        sketch.arcs.push(Arc {
            source_line: chord.line,
            declaration: chord.declaration,
            start,
            end,
            center,
            style: chord.style,
        });
    }
    sketch.render.dimensions = render_switches
        .dimensions
        .map_or(!pending_dimensions.is_empty(), |(on, _)| on);
    sketch.render.construction = render_switches.construction.is_some_and(|(on, _)| on);
    let link_dimensions =
        !pending_dimensions.is_empty() || source_map.is_some() && sketch.render.dimensions;
    let mut dimension_targets = Vec::new();
    let mut angle_rows = Vec::new();
    let parameters = bindings.resolve(sketch.units, &entities)?;
    if let Some((line, tokens)) = pending_grid {
        let reader = OperandReader {
            entities: &entities,
            parameters: &parameters,
            sketch: &sketch,
            line,
        };
        sketch.grid = Some(reader.grid(&tokens)?);
    }
    curves::resolve(
        pending_curves,
        &entities,
        &mut sketch,
        &parameters,
        source_map.as_deref_mut(),
    )?;
    for (line, pending) in pending_constraints {
        let reader = OperandReader {
            entities: &entities,
            parameters: &parameters,
            sketch: &sketch,
            line,
        };
        let (disabled, soft, relation, members, tokens) = match pending {
            PendingConstraint::Statement(tokens) => {
                let (disabled, body) = constraint_disabled(&tokens);
                let (soft, body) = match body {
                    [Word(K::Prefer), rest @ ..]
                        if !matches!(rest.first(), Some(Punct(S::Equal))) =>
                    {
                        (true, rest)
                    }
                    _ => (false, body),
                };
                (disabled, soft, reader.relation(body)?, Vec::new(), tokens)
            }
            PendingConstraint::PointPlacement(tokens) => (
                false,
                false,
                reader.placement(tokens[0].text(), &tokens[2..])?,
                Vec::new(),
                tokens,
            ),
            PendingConstraint::ArcFrom { part, guide } => (
                false,
                false,
                Relation::Planar(reader.arc_from(part, guide)?),
                Vec::new(),
                Vec::new(),
            ),
            PendingConstraint::Extended { hit, guide, target } => (
                false,
                false,
                reader.extended(hit, guide, target)?,
                Vec::new(),
                Vec::new(),
            ),
            PendingConstraint::Rigid {
                soft,
                disabled,
                members,
                ..
            } => {
                let relation = reader.rigid(&members)?;
                (disabled, soft, relation, members, Vec::new())
            }
        };
        if soft && matches!(relation, Relation::Snap(_)) {
            return Err(syntax(line, "'snap' is a hard constraint"));
        }
        if soft {
            let operation = match relation {
                Relation::Planar(Planar::Refract(_)) => Some(K::Refract),
                Relation::Planar(Planar::ArcAlong(..) | Planar::LineAlong(..)) => Some(K::Along),
                Relation::Planar(Planar::ArcContinue(..) | Planar::LineContinue(..)) => {
                    Some(K::Continue)
                }
                _ => None,
            };
            if let Some(operation) = operation {
                return Err(syntax(
                    line,
                    format!("'{}' is a hard constraint", Word(operation).text()),
                ));
            }
        }
        let constraint = Constraint {
            line,
            soft,
            disabled,
            relation,
        };
        let row = mapped_rows.as_ref().map(|rows| rows.get(line));
        let row = row.as_ref().map(|(span, tokens)| (span, *tokens));
        if let (Some(map), Some(rows), Some((statement, spans))) =
            (&mut source_map, &mapped_rows, row)
        {
            map.map_constraint(
                &constraint,
                statement,
                members
                    .into_iter()
                    .map(|(line, _)| rows.get(line).0)
                    .collect(),
                &tokens,
                spans,
                &entities,
            );
        }
        if !disabled
            && link_dimensions
            && let Some(target) = dimension_target(&constraint, &tokens, row)
        {
            if target.1.literal.is_none()
                && !pending_dimensions.is_empty()
                && matches!(
                    constraint.relation,
                    Relation::Planar(
                        Planar::Angle(_, AngleTarget::Degrees(_))
                            | Planar::ContactAngle(_, _, _, AngleTarget::Degrees(_))
                    )
                )
            {
                angle_rows.push((line, tokens));
            }
            dimension_targets.push(target);
        }
        sketch.constraints.push(constraint);
    }
    let mut reference_sources = HashMap::new();
    for (line, name, measure) in &pending_references {
        if entities.contains_key(*name) || parameters.contains_key(*name) {
            return Err(syntax(
                *line,
                format!("'{name}' is already an entity or parameter name"),
            ));
        }
        if reference_sources
            .insert(*name, measure.as_slice())
            .is_some()
        {
            return Err(syntax(*line, format!("duplicate reference '{name}'")));
        }
        let reader = OperandReader {
            entities: &entities,
            parameters: &parameters,
            sketch: &sketch,
            line: *line,
        };
        let measure = reader.reference_measure(measure)?;
        sketch
            .references
            .push(crate::references::ReferenceDefinition {
                name: (*name).into(),
                measure,
            });
    }
    for (line, tokens) in pending_dimensions {
        let reader = OperandReader {
            entities: &entities,
            parameters: &parameters,
            sketch: &sketch,
            line,
        };
        let operands = &tokens[1..];
        let mut dimension = match operands {
            [Punct(S::Open), name, Punct(S::Close), placement @ ..] => {
                let measure = reference_sources.get(name.text()).ok_or_else(|| {
                    syntax(
                        line,
                        format!("unknown reference measurement '{}'", name.text()),
                    )
                })?;
                if matches!(measure.first(), Some(Word(K::Area | K::Perimeter))) {
                    return Err(syntax(
                        line,
                        "profile reference values do not have graphical dimension notation",
                    ));
                }
                let expanded: Vec<_> = measure.iter().chain(placement).copied().collect();
                let mut dimension = reader.dimension_annotation(&expanded)?;
                dimension.named_reference = true;
                dimension
            }
            _ => match reader.dimension_annotation(operands) {
                Ok(mut dimension) => {
                    dimension.driver =
                        unique_dimension_target(&dimension_targets, dimension.measure)
                            .map(|target| target.driver());
                    dimension
                }
                Err(error) => {
                    if let [name, suffix @ ..] = operands
                        && matches!(
                            suffix,
                            [] | [Word(K::Above | K::Below | K::Left | K::Right), ..]
                        )
                        && reference_sources.contains_key(name.text())
                        && !reader.legacy_unary_dimension(operands)
                    {
                        return Err(syntax(
                            line,
                            format!(
                                "use 'dimension ({})' to draw this named reference",
                                name.text()
                            ),
                        ));
                    }
                    return Err(error);
                }
            },
        };
        if let Some(driver) = dimension.driver.filter(|driver| driver.literal.is_none())
            && let Some(constraint) = sketch
                .constraints
                .iter()
                .find(|constraint| constraint.line == driver.constraint_line)
        {
            let driver_reader = OperandReader {
                line: driver.constraint_line,
                ..reader
            };
            dimension.expression = match angle_rows
                .iter()
                .find(|(line, _)| *line == driver.constraint_line)
            {
                // Solver angles are normalized. Use the authored signed angle for display.
                Some((_, tokens)) => Some(DimensionExpression::Constant(
                    driver_reader
                        .scalar(&tokens[syntax::rhs_start(tokens)..], QuantityKind::Angle)?,
                )),
                None => DimensionExpression::from_relation(&constraint.relation, dimension.measure),
            };
        }
        sketch.dimension_annotations.push(dimension);
    }
    for (line, tokens) in pending_hatches {
        let reader = OperandReader {
            entities: &entities,
            parameters: &parameters,
            sketch: &sketch,
            line,
        };
        let hatch = reader.hatch_annotation(&tokens[1..])?;
        sketch.hatch_annotations.push(hatch);
    }
    let mut drafting_vertices = None;
    for (line, tokens) in pending_drafting {
        let reader = OperandReader {
            entities: &entities,
            parameters: &parameters,
            sketch: &sketch,
            line,
        };
        let mut annotation = reader.drafting_annotation(&tokens)?;
        if let drafting::DraftingFeature::Centerline(a, b)
        | drafting::DraftingFeature::Cutline {
            start: a, end: b, ..
        } = annotation.feature
        {
            let vertices =
                drafting_vertices.get_or_insert_with(|| planar::coincident_vertices(&sketch));
            annotation.coincident = vertices[a.slot(&sketch)] == vertices[b.slot(&sketch)];
        }
        if let (Some(map), Some(rows)) = (&mut source_map, &mapped_rows) {
            let (_, spans) = rows.get(line);
            let (skip, count) = match annotation.feature {
                drafting::DraftingFeature::Cutline { .. } => (2, 2),
                drafting::DraftingFeature::Centerline(..) => (1, 2),
                _ => (1, 1),
            };
            for (token, bytes) in tokens.iter().zip(spans).skip(skip).take(count) {
                let name =
                    syntax::Property::split(token.text()).map_or(token.text(), |(name, _)| name);
                if let Some(&entity) = entities.get(name) {
                    map.reference(
                        entity,
                        SourceSpan {
                            line: line - 1,
                            bytes: bytes.indices(),
                        },
                    );
                }
            }
        }
        sketch.drafting_annotations.push(annotation);
    }
    if let (Some(map), Some(rows)) = (source_map, mapped_rows) {
        for (name, span) in declaration_references {
            if let Some(&entity) = entities.get(name) {
                map.reference(entity, span);
            }
        }
        if sketch.constraints.len() == MAX_CONSTRAINTS {
            map.constraint_insertion = None;
        } else {
            map.constraint_insertion.get_or_insert_with(|| {
                let indent = body_indent.unwrap_or(4);
                crate::source_map::ConstraintInsertion {
                    after_line: last_line - 1,
                    header_indent: Some(indent),
                    row_indent: indent * 2,
                }
            });
        }
        map.map_dimensions(&sketch, |line| rows.get(line).0, &dimension_targets);
    }
    Ok(sketch)
}

fn resolve_arc_centers(
    arcs: &[PendingArc<'_>],
    constraints: &[(usize, PendingConstraint<'_>)],
    entities: &EntityNames<'_>,
    sketch: &Sketch,
) -> Result<Vec<usize>, Diagnostic> {
    let mut centers = arcs
        .iter()
        .map(|arc| {
            arc.center
                .map(|name| point(entities, name, arc.chord.line))
                .transpose()
        })
        .collect::<Result<Vec<_>, _>>()?;
    if centers.iter().any(Option::is_none) {
        let mut guides = vec![None; arcs.len()];
        let parameters = parameters::Values::new();
        for (line, pending) in constraints {
            if let PendingConstraint::Statement(tokens) = pending
                && let [
                    Word(K::Prefer),
                    Word(operation @ (K::Along | K::Continue)),
                    operands @ ..,
                ] = tokens.as_slice()
                && !matches!(operands.first(), Some(Punct(S::Equal)))
            {
                return Err(syntax(
                    *line,
                    format!("'{}' is a hard constraint", Word(*operation).text()),
                ));
            }
            let reader = OperandReader {
                entities,
                parameters: &parameters,
                sketch,
                line: *line,
            };
            let relation = match pending {
                PendingConstraint::ArcFrom { part, guide } => reader.arc_from(part, guide)?,
                PendingConstraint::Statement(tokens) => {
                    let [Word(operation @ (K::Along | K::Continue)), operands @ ..] =
                        tokens.as_slice()
                    else {
                        continue;
                    };
                    if matches!(operands.first(), Some(Punct(S::Equal))) {
                        continue;
                    }
                    reader.guided(*operation, operands)?
                }
                _ => continue,
            };
            let (part, guide) = match relation {
                Planar::ArcFrom(part, guide)
                | Planar::ArcAlong(part, guide)
                | Planar::ArcContinue(part, guide) => (part, guide),
                _ => continue,
            };
            if centers[part].is_none()
                && guides[part]
                    .replace(guide)
                    .is_some_and(|previous| previous != guide)
            {
                return Err(syntax(
                    *line,
                    format!(
                        "arc '{}' has multiple guides; give its center with 'around CENTER'",
                        arcs[part].chord.declaration.name,
                    ),
                ));
            }
        }
        for index in 0..arcs.len() {
            let mut path = Vec::new();
            let mut cursor = index;
            while centers[cursor].is_none() {
                let arc = &arcs[cursor].chord;
                if let Some(start) = path.iter().position(|&previous| previous == cursor) {
                    let cycle = path[start..]
                        .iter()
                        .copied()
                        .chain([cursor])
                        .map(|index: usize| arcs[index].chord.declaration.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" -> ");
                    return Err(syntax(
                        arc.line,
                        format!("cannot infer an arc center: {cycle}"),
                    ));
                }
                path.push(cursor);
                cursor = guides[cursor].ok_or_else(|| {
                    syntax(
                        arc.line,
                        format!(
                            "arc '{}' needs 'around CENTER' or an 'along' guide or 'continue' guide",
                            arc.declaration.name
                        ),
                    )
                })?;
            }
            let center = centers[cursor];
            for member in path {
                centers[member] = center;
            }
        }
    }
    Ok(centers
        .into_iter()
        .map(|center| center.expect("resolved arc center"))
        .collect())
}

fn stroke_style(operator: Token<'_>) -> LineStyle {
    if matches!(operator, Punct(S::DashedLine)) {
        LineStyle::Dashed
    } else {
        LineStyle::Default
    }
}

fn constraint_disabled<'a, 't>(tokens: &'t [Token<'a>]) -> (bool, &'t [Token<'a>]) {
    match tokens {
        [Word(K::Disabled), rest @ ..] if !matches!(rest.first(), Some(Punct(S::Equal))) => {
            (true, rest)
        }
        _ => (false, tokens),
    }
}

fn midpoint_call<'a, 't>(tokens: &'t [Token<'a>]) -> Option<&'t [Token<'a>]> {
    match tokens {
        [Word(K::Midpoint), Punct(S::Open), arguments @ ..] => Some(arguments),
        _ => None,
    }
}

fn collect_constraint<'a>(
    pending: &mut Vec<(usize, PendingConstraint<'a>)>,
    base_indent: usize,
    indent: usize,
    line: usize,
    tokens: LineTokens<'a>,
) -> Result<(), Diagnostic> {
    match indent.cmp(&base_indent) {
        std::cmp::Ordering::Less => Err(syntax(line, "unexpected indentation")),
        std::cmp::Ordering::Equal => {
            if pending.len() == MAX_CONSTRAINTS {
                return Err(diagnostic(
                    "sketch_limit",
                    Some(line),
                    "at most 192 constraints are supported",
                ));
            }
            let (disabled, body) = constraint_disabled(&tokens);
            let constraint = match body {
                [Word(K::Rigid)] | [Word(K::Prefer), Word(K::Rigid)] => PendingConstraint::Rigid {
                    soft: body.len() == 2,
                    disabled,
                    indent: None,
                    members: Vec::new(),
                },
                _ => PendingConstraint::Statement(tokens.into_vec()),
            };
            pending.push((line, constraint));
            Ok(())
        }
        std::cmp::Ordering::Greater => {
            let Some((
                _,
                PendingConstraint::Rigid {
                    indent: member_indent,
                    members,
                    ..
                },
            )) = pending.last_mut()
            else {
                return Err(syntax(line, "unexpected indentation"));
            };
            if indent != *member_indent.get_or_insert(indent) {
                return Err(syntax(line, "inconsistent rigid group indentation"));
            }
            if members.len() == MAX_PARAMETERS {
                return Err(diagnostic(
                    "sketch_limit",
                    Some(line),
                    "too many rigid group members",
                ));
            }
            members.push((line, tokens.into_vec()));
            Ok(())
        }
    }
}

fn parse_render_option(
    switches: &mut RenderSwitches,
    line: usize,
    tokens: &[Token<'_>],
) -> Result<(), Diagnostic> {
    let [option, value] = tokens else {
        return Err(syntax(
            line,
            "expected 'dimensions on|off' or 'construction on|off'",
        ));
    };
    let on = match value {
        Word(K::On) => true,
        Word(K::Off) => false,
        _ => return Err(syntax(line, "expected 'on' or 'off'")),
    };
    let setting = match option {
        Word(K::Dimensions) => &mut switches.dimensions,
        Word(K::Construction) => &mut switches.construction,
        _ => return Err(syntax(line, "unknown render option")),
    };
    let (first_value, first_line) = *setting.get_or_insert((on, line));
    if first_value != on {
        return Err(syntax(
            line,
            format!(
                "'{} {}' conflicts with '{} {}' on line {first_line}.",
                option.text(),
                value.text(),
                option.text(),
                Word(if first_value { K::On } else { K::Off }).text(),
            ),
        ));
    }
    Ok(())
}

fn syntax(line: usize, message: impl Into<String>) -> Diagnostic {
    diagnostic("invalid_source", Some(line), message)
}

fn identifier(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn validate_name(name: &str, kind: &str, line: usize) -> Result<(), Diagnostic> {
    if !identifier(name) {
        return Err(syntax(line, format!("invalid {kind} name '{name}'")));
    }
    if matches!(K::parse(name), Some(K::Origin | K::XAxis | K::YAxis)) {
        return Err(syntax(
            line,
            format!("'{name}' is a built-in sketch reference. Choose another {kind} name."),
        ));
    }
    Ok(())
}

fn declare<'source>(
    entities: &mut EntityNames<'source>,
    name: &'source str,
    entity: Entity,
    line: usize,
) -> Result<(), Diagnostic> {
    validate_name(name, "entity", line)?;
    if entities.len() == MAX_DECLARATIONS {
        return Err(diagnostic(
            "sketch_limit",
            Some(line),
            "at most 192 entities are supported",
        ));
    }
    if entities.insert(name, entity).is_some() {
        return Err(syntax(line, format!("duplicate entity '{name}'")));
    }
    Ok(())
}

fn point(entities: &EntityNames<'_>, name: &str, line: usize) -> Result<usize, Diagnostic> {
    match entities.get(name) {
        Some(Entity::Point(index)) => Ok(*index),
        _ => Err(syntax(
            line,
            format!("expected a declared point named '{name}'"),
        )),
    }
}
