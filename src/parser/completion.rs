use super::*;
use crate::syntax::Property;
use std::ops::Range;

/// The operand currently being entered in a point constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointCompletionContext {
    Placement,
    MidpointFirst { allows_arc: bool },
    MidpointSecond,
}

/// The sketch language role of a point constraint suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PointSuggestionKind {
    Midpoint,
    Point,
    Property,
    Arc,
    Origin,
    Coordinates,
}

/// Suggestions from the point placement and midpoint grammar.
#[derive(Debug)]
pub struct PointCompletion {
    pub context: PointCompletionContext,
    /// Byte range in the current line, including any suffix of the operand.
    pub replace: Range<usize>,
    pub items: Vec<(String, PointSuggestionKind)>,
}

/// The sketch language role of an operand suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OperandSuggestionKind {
    Line,
    Circle,
    Arc,
    Ellipse,
    Parabola,
    Hyperbola,
    Spline,
    Axis,
    Point,
    PointProperty,
    Support,
    Origin,
    Keyword,
}

/// The position of a partially typed operand in a constraint statement.
pub struct ConstraintOperandSite<'a> {
    operation: K,
    arguments: Vec<Token<'a>>,
    prefix: &'a str,
    replace: Range<usize>,
    followed_by_at: bool,
}

/// Suggestions for an operand in a directional, incidence, or length constraint.
pub struct ConstraintOperandCompletion {
    pub constraint: ConstraintKind,
    /// Byte range in the current line, including any suffix of the operand.
    pub replace: Range<usize>,
    pub items: Vec<(String, OperandSuggestionKind)>,
}

#[derive(Clone, Copy)]
enum OperandSlot {
    Lines,
    LinesOrPoints,
    LinesOrArcs,
    Points,
    Loci,
    SupportingLoci,
    SplineLoci,
    Arcs,
    OnKeyword,
    None,
}

impl ConstraintOperandSite<'_> {
    /// Identify a supported operand position before reading the rest of the sketch.
    pub fn at(line: &str, byte: usize) -> Option<ConstraintOperandSite<'_>> {
        let replace = operand_range(line, byte)?;
        let tokens = statement_tokens(&line[..replace.start]);
        let [Word(operation), arguments @ ..] = constraint_body(&tokens) else {
            return None;
        };
        if !matches!(
            operation,
            K::Parallel
                | K::Perpendicular
                | K::Horizontal
                | K::Vertical
                | K::Collinear
                | K::On
                | K::Before
                | K::Length
        ) || arguments.iter().any(|token| matches!(token, Punct(_)))
        {
            return None;
        }
        let followed_by_at = matches!(
            syntax::tokens(line[replace.end..].split('#').next().unwrap_or_default()).next(),
            Some((Word(K::At), _))
        );
        Some(ConstraintOperandSite {
            operation: *operation,
            arguments: arguments.to_vec(),
            prefix: &line[replace.start..byte],
            replace,
            followed_by_at,
        })
    }

    /// Resolve suggestions using declarations in an unfinished sketch.
    pub fn complete(self, source: &str, row: usize) -> Option<ConstraintOperandCompletion> {
        use OperandSlot as Slot;
        use OperandSuggestionKind as Kind;
        let entities = constraint_entities(source, row)?;
        let point = |token: &Token<'_>| is_point_reference(&entities, token.text());
        let line = |token: &Token<'_>| {
            entities
                .get(token.text())
                .is_some_and(|entity| entity.declaration == K::Line)
        };
        let (constraint, slot) = match (self.operation, self.arguments.as_slice()) {
            (op @ (K::Parallel | K::Perpendicular), arguments) => {
                let slot = match arguments {
                    [] => Slot::Lines,
                    [first] if line(first) => Slot::Lines,
                    _ => Slot::None,
                };
                let constraint = if op == K::Parallel {
                    ConstraintKind::Parallel
                } else {
                    ConstraintKind::Perpendicular
                };
                (constraint, slot)
            }
            (op @ (K::Horizontal | K::Vertical), arguments) => {
                let slot = match arguments {
                    [] => Slot::LinesOrPoints,
                    [first] if point(first) => Slot::Points,
                    _ => Slot::None,
                };
                let constraint = if op == K::Horizontal {
                    ConstraintKind::Horizontal
                } else {
                    ConstraintKind::Vertical
                };
                (constraint, slot)
            }
            (K::Collinear, arguments) => (
                ConstraintKind::Collinear,
                match arguments {
                    [] => Slot::LinesOrPoints,
                    [first] if line(first) => Slot::Lines,
                    [first] if point(first) => Slot::Points,
                    [first, second] if point(first) && point(second) => Slot::Points,
                    _ => Slot::None,
                },
            ),
            (K::On, arguments) => (
                ConstraintKind::Incidence,
                match arguments {
                    [] => Slot::Points,
                    [first] if point(first) && self.followed_by_at => Slot::SplineLoci,
                    [first] if point(first) => Slot::Loci,
                    [first, Word(K::Supporting)] if point(first) => Slot::SupportingLoci,
                    _ => Slot::None,
                },
            ),
            (K::Before, arguments) => (
                ConstraintKind::ArcOrder,
                match arguments {
                    [] => Slot::Points,
                    [first] if point(first) => Slot::Points,
                    [first, second] if first != second && point(first) && point(second) => {
                        Slot::OnKeyword
                    }
                    [first, second, Word(K::On)]
                        if first != second && point(first) && point(second) =>
                    {
                        Slot::Arcs
                    }
                    _ => Slot::None,
                },
            ),
            (K::Length, []) => (ConstraintKind::Length, Slot::LinesOrArcs),
            (K::Length, _) => (ConstraintKind::Length, Slot::None),
            _ => return None,
        };
        let mut items = Vec::new();
        let mut push = |name: String, kind| {
            let repeats_first = matches!(
                (self.operation, self.arguments.as_slice()),
                (K::Before, [first]) if first.text() == name
            );
            if !repeats_first && matches_prefix(&name, self.prefix) {
                items.push((name, kind));
            }
        };
        if matches!(slot, Slot::Points | Slot::LinesOrPoints) {
            for (&name, &entity) in &entities {
                if entity.declaration == K::Point {
                    push(name.into(), Kind::Point);
                }
                for &property in entity.point_properties() {
                    push(
                        format!("{name}.{}", property.spelling()),
                        Kind::PointProperty,
                    );
                }
            }
            push(K::Origin.spelling().into(), Kind::Origin);
        }
        for (&name, &entity) in &entities {
            let kind = match entity.declaration {
                K::Line => Kind::Line,
                K::Circle => Kind::Circle,
                K::Arc => Kind::Arc,
                K::Ellipse => Kind::Ellipse,
                K::Parabola => Kind::Parabola,
                K::Hyperbola => Kind::Hyperbola,
                K::Spline => Kind::Spline,
                _ => continue,
            };
            let valid = match slot {
                Slot::Lines | Slot::LinesOrPoints => kind == Kind::Line,
                Slot::LinesOrArcs => matches!(kind, Kind::Line | Kind::Arc),
                Slot::Loci => true,
                Slot::SupportingLoci => kind != Kind::Circle,
                Slot::SplineLoci => entity.declaration == K::Spline,
                Slot::Arcs => kind == Kind::Arc,
                _ => false,
            };
            if valid {
                push(name.into(), kind);
                if matches!(slot, Slot::Loci | Slot::SplineLoci) && kind != Kind::Circle {
                    push(
                        format!("{name}.{}", Property::Support.spelling()),
                        Kind::Support,
                    );
                }
            }
        }
        match slot {
            Slot::Loci | Slot::SupportingLoci => {
                for axis in [K::XAxis, K::YAxis] {
                    push(axis.spelling().into(), Kind::Axis);
                }
            }
            Slot::OnKeyword => push(K::On.spelling().into(), Kind::Keyword),
            _ => {}
        }
        items
            .sort_unstable_by(|(a, a_kind), (b, b_kind)| a_kind.cmp(b_kind).then_with(|| a.cmp(b)));
        Some(ConstraintOperandCompletion {
            constraint,
            replace: self.replace,
            items,
        })
    }
}

fn operand_range(line: &str, byte: usize) -> Option<Range<usize>> {
    let before = line.get(..byte)?;
    if before.contains('#') {
        return None;
    }
    let operand_char = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.');
    let start = before.trim_end_matches(operand_char).len();
    let end = byte + line[byte..].len() - line[byte..].trim_start_matches(operand_char).len();
    Some(start..end)
}

fn statement_tokens(line: &str) -> Vec<Token<'_>> {
    syntax::tokens(line).map(|(token, _)| token).collect()
}

fn constraint_body<'a, 't>(tokens: &'t [Token<'a>]) -> &'t [Token<'a>] {
    let (_, body) = constraint_disabled(tokens);
    match body {
        [Word(K::Prefer), rest @ ..] if !matches!(rest.first(), Some(Punct(S::Equal))) => rest,
        _ => body,
    }
}

fn matches_prefix(name: &str, prefix: &str) -> bool {
    name.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Complete the right side of a point constraint in an unfinished sketch.
/// `row` is zero-based and `byte` is a byte offset within that line.
pub fn complete_point_constraint(source: &str, row: usize, byte: usize) -> Option<PointCompletion> {
    let line = source.lines().nth(row)?;
    let replace = operand_range(line, byte)?;
    let (start, end) = (replace.start, replace.end);
    let prefix = &line[start..byte];
    let tokens = statement_tokens(&line[..start]);
    let tokens = constraint_body(&tokens);
    let [target, Punct(S::Equal), rhs @ ..] = tokens else {
        return None;
    };
    let (context, first) = match (rhs, midpoint_call(rhs)) {
        ([], _) => (PointCompletionContext::Placement, None),
        (_, Some([])) => (
            PointCompletionContext::MidpointFirst {
                allows_arc: !line[end..].trim_start().starts_with(','),
            },
            None,
        ),
        (_, Some([point, Punct(S::Comma)])) => {
            (PointCompletionContext::MidpointSecond, Some(point.text()))
        }
        _ => return None,
    };
    let entities = constraint_entities(source, row)?;
    let target = target.text();
    if !is_point_reference(&entities, target) {
        return None;
    }
    let mut items = Vec::new();
    let mut push = |text: String, kind| {
        if text != target && matches_prefix(&text, prefix) {
            items.push((text, kind));
        }
    };
    use PointSuggestionKind as Kind;
    if first.is_none_or(|point| is_point_reference(&entities, point)) {
        if context == PointCompletionContext::Placement {
            push(K::Midpoint.spelling().into(), Kind::Midpoint);
        }
        for (&name, &entity) in &entities {
            if entity.declaration == K::Point {
                push(name.into(), Kind::Point);
            }
            for &property in entity.point_properties() {
                push(format!("{name}.{}", property.spelling()), Kind::Property);
            }
            if context == (PointCompletionContext::MidpointFirst { allows_arc: true })
                && entity.declaration == K::Arc
            {
                push(name.into(), Kind::Arc);
            }
            if context == PointCompletionContext::Placement
                && matches!(entity.declaration, K::Ellipse | K::Hyperbola)
            {
                for property in [Property::Focus1, Property::Focus2] {
                    push(format!("{name}.{}", property.spelling()), Kind::Property);
                }
            }
        }
        push(K::Origin.spelling().into(), Kind::Origin);
        if context == PointCompletionContext::Placement && prefix.is_empty() {
            push("(x, y)".into(), Kind::Coordinates);
        }
    }
    items.sort_unstable_by(|(a, a_kind), (b, b_kind)| a_kind.cmp(b_kind).then_with(|| a.cmp(b)));
    Some(PointCompletion {
        context,
        replace,
        items,
    })
}

#[derive(Clone, Copy)]
struct DeclarationKind {
    declaration: K,
    ellipse_trim: bool,
}

impl DeclarationKind {
    fn point_properties(self) -> &'static [Property] {
        use Property::{Center, End, Focus, Start, Vertex};
        match self.declaration {
            K::Line | K::Spline => &[Start, End],
            K::Circle => &[Center],
            K::Arc => &[Start, End, Center],
            K::Ellipse if self.ellipse_trim => &[Start, End, Center],
            K::Ellipse => &[Center],
            K::Parabola => &[Start, End, Focus, Vertex],
            K::Hyperbola => &[Start, End, Center, Vertex],
            _ => &[],
        }
    }
}

fn is_point_reference(entities: &HashMap<&str, DeclarationKind>, text: &str) -> bool {
    if let Some((name, property)) = Property::split(text) {
        return entities
            .get(name)
            .is_some_and(|entity| entity.point_properties().contains(&property));
    }
    text == K::Origin.spelling()
        || entities
            .get(text)
            .is_some_and(|entity| entity.declaration == K::Point)
}

fn constraint_entities(source: &str, row: usize) -> Option<HashMap<&str, DeclarationKind>> {
    let mut lines = source.lines().enumerate().filter_map(|(index, line)| {
        let line = line.split('#').next().unwrap_or_default().trim_end();
        let content = line.trim_start_matches(' ');
        (!content.is_empty()).then_some((index, line.len() - content.len(), content))
    });
    let (_, 0, header) = lines.next()? else {
        return None;
    };
    if !matches!(syntax::tokens(header).next(), Some((Word(K::Sketch), _))) {
        return None;
    }
    let mut lines = lines.peekable();
    let body_indent = lines.peek()?.1;
    let mut in_constraints = false;
    let mut constraint_indent = None;
    let mut entities = HashMap::new();
    for (index, indent, line) in lines {
        if index == row
            && (!in_constraints
                || indent <= body_indent
                || constraint_indent.is_some_and(|base| base != indent))
        {
            return None;
        }
        if indent > body_indent {
            if in_constraints {
                constraint_indent.get_or_insert(indent);
            }
            continue;
        }
        in_constraints = indent == body_indent && line == K::Constrain.spelling();
        constraint_indent = None;
        if indent != body_indent || in_constraints {
            continue;
        }
        let mut tokens = syntax::tokens(line).map(|(token, _)| token);
        let head = match tokens.next() {
            Some(Word(K::Construction)) => tokens.next(),
            head => head,
        };
        let Some(Word(declaration)) = head else {
            continue;
        };
        let kind = DeclarationKind {
            declaration,
            ellipse_trim: declaration == K::Ellipse && tokens.nth(3) == Some(Word(K::From)),
        };
        for (name, _) in source_entity_names(line).filter(|(name, _)| identifier(name)) {
            entities.entry(name).or_insert(kind);
        }
    }
    Some(entities)
}

#[cfg(test)]
mod tests {
    use super::*;
    use PointSuggestionKind as Kind;

    const SOURCE: &str = "sketch demo\n    point A, C, O\n    line AC = A -- C\n    arc Cap = A -- C around O\n    circle H\n    constrain\n";

    fn operands(prefix: &str) -> Vec<String> {
        let row = format!("        {prefix}");
        let site = ConstraintOperandSite::at(&row, row.len()).unwrap();
        site.complete(&format!("{SOURCE}{row}"), 6)
            .unwrap()
            .items
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    }

    #[test]
    fn filters_operands_by_constraint_and_preceding_operands() {
        for (prefix, expected) in [
            ("parallel ", &["AC"][..]),
            ("perpendicular AC ", &["AC"]),
            ("prefer parallel Cap ", &[]),
            (
                "disabled on A ",
                &["AC", "H", "Cap", "X", "Y", "AC.support", "Cap.support"],
            ),
            ("on A supporting ", &["AC", "Cap", "X", "Y"]),
            ("on A H.", &[]),
            ("vertical AC ", &[]),
            ("collinear AC ", &["AC"]),
            ("before A C ", &["on"]),
            ("before A C on ", &["Cap"]),
            ("length ", &["AC", "Cap"]),
        ] {
            assert_eq!(operands(prefix), expected, "{prefix}");
        }
        for prefix in ["on ", "horizontal A ", "collinear A C "] {
            assert_eq!(
                operands(prefix),
                [
                    "A",
                    "C",
                    "O",
                    "AC.end",
                    "AC.start",
                    "Cap.center",
                    "Cap.end",
                    "Cap.start",
                    "H.center",
                    "origin"
                ],
                "{prefix}"
            );
        }
        for operand in operands("on A ") {
            assert!(
                parse(&format!("{SOURCE}        on A {operand}")).is_ok(),
                "{operand}"
            );
        }
    }

    #[test]
    fn completes_dotted_loci_and_respects_a_following_spline_parameter() {
        let source = SOURCE.replace(
            "    constrain",
            "    spline Route = controls A, C, O, A\n    constrain",
        );
        let row = "        on A Route.sup at 0.5";
        let cursor = row.find("sup").unwrap();
        let site = ConstraintOperandSite::at(row, cursor).unwrap();
        let completion = site.complete(&format!("{source}{row}"), 7).unwrap();
        assert_eq!(
            completion.items,
            [("Route.support".into(), OperandSuggestionKind::Support)]
        );
        assert_eq!(&row[completion.replace], "Route.sup");
        assert!(ConstraintOperandSite::at("        # on A ", 15).is_none());
        assert!(ConstraintOperandSite::at("        length AC = 4", 21).is_none());
    }

    #[test]
    fn suggested_point_placements_and_midpoint_operands_parse() {
        for (prefix, expected, context) in [
            ("H.center = ", "midpoint", PointCompletionContext::Placement),
            (
                "H.center = midpoint(",
                "Cap",
                PointCompletionContext::MidpointFirst { allows_arc: true },
            ),
            (
                "H.center = midpoint(A, ",
                "C",
                PointCompletionContext::MidpointSecond,
            ),
        ] {
            let row = format!("        {prefix}");
            let completion =
                complete_point_constraint(&format!("{SOURCE}{row}"), 6, row.len()).unwrap();
            assert_eq!(completion.context, context);
            assert!(completion.items.iter().any(|(item, _)| item == expected));
            for (item, kind) in completion.items {
                let tail = match (context, kind) {
                    (_, Kind::Midpoint) => "midpoint(A, C)".to_owned(),
                    (_, Kind::Coordinates) => "(0, 0)".to_owned(),
                    (PointCompletionContext::Placement, _) => item,
                    (PointCompletionContext::MidpointFirst { .. }, Kind::Arc)
                    | (PointCompletionContext::MidpointSecond, _) => format!("{item})"),
                    (PointCompletionContext::MidpointFirst { .. }, _) => format!("{item}, C)"),
                };
                assert!(
                    parse(&format!("{SOURCE}{row}{tail}")).is_ok(),
                    "{row}{tail}"
                );
            }
        }
    }

    #[test]
    fn completion_replaces_the_dotted_operand_and_respects_the_remaining_arguments() {
        let row = "        disabled prefer H.center = midpoint(Cap.cen, C)";
        let byte = row.find(".cen,").unwrap() + 2;
        let completion = complete_point_constraint(&format!("{SOURCE}{row}"), 6, byte).unwrap();
        assert_eq!(&row[completion.replace], "Cap.cen");
        assert_eq!(completion.items, [("Cap.center".into(), Kind::Property)]);
        assert_eq!(
            completion.context,
            PointCompletionContext::MidpointFirst { allows_arc: false }
        );

        let row = "        H.center = midpoint(Cap, ";
        let completion =
            complete_point_constraint(&format!("{SOURCE}{row}"), 6, row.len()).unwrap();
        assert!(completion.items.is_empty());

        let row = "        H.radius = ";
        assert!(complete_point_constraint(&format!("{SOURCE}{row}"), 6, row.len()).is_none());
    }
}
