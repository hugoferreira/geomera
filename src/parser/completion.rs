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

/// Complete the right side of a point constraint in an unfinished sketch.
/// `row` is zero-based and `byte` is a byte offset within that line.
pub fn complete_point_constraint(source: &str, row: usize, byte: usize) -> Option<PointCompletion> {
    let line = source.lines().nth(row)?;
    let before = line.get(..byte)?;
    if before.contains('#') {
        return None;
    }
    let operand_char = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.');
    let start = before.trim_end_matches(operand_char).len();
    let end = byte + line[byte..].len() - line[byte..].trim_start_matches(operand_char).len();
    let prefix = &line[start..byte];
    let tokens: Vec<_> = syntax::tokens(&line[..start])
        .map(|(token, _)| token)
        .collect();
    let (_, tokens) = constraint_disabled(&tokens);
    let tokens = match tokens {
        [Word(K::Prefer), rest @ ..] if !matches!(rest.first(), Some(Punct(S::Equal))) => rest,
        _ => tokens,
    };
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
        if text != target
            && text
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
        {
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
        replace: start..end,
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
