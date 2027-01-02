use super::*;
use OperandSuggestionKind as Kind;
use std::collections::HashSet;

/// A cursor position inside the right-hand side of a geometry declaration.
pub struct DeclarationOperandSite<'a> {
    declaration: K,
    name: &'a str,
    before: StatementTokens<'a>,
    after: StatementTokens<'a>,
    prefix: &'a str,
    replace: Range<usize>,
}

/// Completion rows and the syntax template for the current declaration operand.
pub struct DeclarationCompletion {
    /// Byte range in the current line, including any suffix of the operand.
    pub replace: Range<usize>,
    pub items: Vec<(String, OperandSuggestionKind)>,
    pub syntax: &'static str,
    pub active_operands: &'static [usize],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Point names which share a group must be distinct.
    Point(u8),
    Connector,
    Guide,
    Keyword(K),
}

use Part::{Connector, Guide, Keyword, Point};

struct Form {
    parts: &'static [Part],
    syntax: &'static str,
}

type Suggestions = (Vec<(String, Kind)>, &'static str, &'static [usize]);

const LINE: Form = Form {
    parts: &[Point(0), Connector, Point(0)],
    syntax: "line <name> = <start> -- <end>",
};
const ARC: Form = Form {
    parts: &[Point(0), Connector, Point(0), Keyword(K::Around), Point(0)],
    syntax: "arc <name> = <start> -- <end> around <center>",
};
const LINE_GUIDE: Form = Form {
    parts: &[Guide, Keyword(K::From), Point(0), Keyword(K::To), Point(0)],
    syntax: "line <name> = <guide> from <start> to <end>",
};
const ARC_GUIDE: Form = Form {
    parts: LINE_GUIDE.parts,
    syntax: "arc <name> = <guide> from <start> to <end>",
};
const ELLIPSE: Form = Form {
    parts: &[Point(0), Keyword(K::Axes), Point(0), Point(0)],
    syntax: "ellipse <name> = <center> axes <major> <minor>",
};
const ELLIPSE_TRIM: Form = Form {
    parts: &[Guide, Keyword(K::From), Point(0), Keyword(K::To), Point(0)],
    syntax: "ellipse <name> = <guide> from <start> to <end>",
};
const PARABOLA: Form = Form {
    parts: &[
        Point(0),
        Keyword(K::Focus),
        Point(0),
        Keyword(K::From),
        Point(1),
        Keyword(K::To),
        Point(1),
    ],
    syntax: "parabola <name> = <vertex> focus <focus> from <start> to <end>",
};
const HYPERBOLA: Form = Form {
    parts: &[
        Point(0),
        Keyword(K::Axes),
        Point(0),
        Point(0),
        Keyword(K::From),
        Point(1),
        Keyword(K::To),
        Point(1),
    ],
    syntax: "hyperbola <name> = <center> axes <vertex> <conjugate> from <start> to <end>",
};
const SPLINE_TRIM: Form = Form {
    parts: &[Guide, Keyword(K::From), Point(0), Keyword(K::To), Point(0)],
    syntax: "spline <name> = <guide> from <start> to <end>",
};
const SPLINE_CONTROLS: &str = "spline <name> = controls <point>, …";
const SPLINE_RATIONAL: &str =
    "controls <point>, … degree <degree>\nweights <weight>, … knots <knot>, …";
const PLACEHOLDERS: &[&[usize]] = &[&[0], &[1], &[2], &[3], &[4], &[5], &[6]];

impl DeclarationOperandSite<'_> {
    /// Identify a declaration operand before consulting the rest of the sketch.
    pub fn at(line: &str, byte: usize) -> Option<DeclarationOperandSite<'_>> {
        let mut replace = operand_range(line, byte)?;
        let tokens = statement_tokens(&line[..replace.start]);
        let body = match tokens.as_slice() {
            [Word(K::Construction), rest @ ..] => rest,
            body => body,
        };
        let (declaration, name, before) = match body {
            [
                Word(
                    declaration @ (K::Point
                    | K::Line
                    | K::Arc
                    | K::Ellipse
                    | K::Parabola
                    | K::Hyperbola
                    | K::Spline
                    | K::Param),
                ),
                name,
                Punct(S::Equal),
                before @ ..,
            ] if identifier(name.text()) && (*declaration != K::Point || before.is_empty()) => {
                (*declaration, name.text(), before)
            }
            [Word(declaration @ (K::Grid | K::Hatch)), before @ ..] => (*declaration, "", before),
            _ => return None,
        };
        let mut before = SmallVec::from_slice(before);
        // A single hyphen between points is the start of a connector.
        // In scalar expressions the same token starts a signed operand.
        if matches!(declaration, K::Arc | K::Line)
            && replace.is_empty()
            && line[..byte].ends_with('-')
            && matches!(before.as_slice(), [_, Punct(S::Subtract)])
        {
            before.pop();
            replace.start -= 1;
        }
        // Once the arc's complete center keyword is typed, the next thing
        // to complete is its operand even before the separating space.
        if declaration == K::Arc
            && byte == replace.end
            && &line[replace.clone()] == K::Around.spelling()
            && matches!(before.as_slice(), [_, Punct(S::Line | S::DashedLine), _])
        {
            before.push(Word(K::Around));
            replace.start = byte;
        }
        Some(DeclarationOperandSite {
            declaration,
            name,
            before,
            after: statement_tokens(line[replace.end..].split('#').next().unwrap_or_default()),
            prefix: &line[replace.start..byte],
            replace,
        })
    }

    /// Resolve suggestions from the sketch's declarations, even during edits.
    pub fn complete(self, source: &str, row: usize) -> Option<DeclarationCompletion> {
        let line = source.lines().nth(row)?;
        let index = CompletionIndex::from_source(source);
        self.resolve(&index.declarations(row, line)?)
    }

    pub(super) fn resolve(self, declarations: &Declarations<'_>) -> Option<DeclarationCompletion> {
        let scope = if self.declaration == K::Hatch {
            Scope::Render
        } else {
            Scope::Sketch
        };
        if declarations.scope != scope {
            return None;
        }
        let (items, syntax, active_operands) = match (self.declaration, self.before.as_slice()) {
            (K::Param, values) => (
                scalar_items(values, declarations),
                "param <name> = <expression>",
                &[1][..],
            ),
            (K::Grid, values) => (
                match parameters::expression_tail(values) {
                    Some([]) => keywords(&[K::Square, K::Triangular, K::Hexagonal]),
                    _ => scalar_items(values, declarations),
                },
                "grid <spacing> square | triangular | hexagonal",
                &[0][..],
            ),
            (K::Hatch, [_, options @ ..]) => (
                hatch_options(options, declarations),
                "hatch <outer-path> angle <expression> spacing <expression>",
                &[][..],
            ),
            (K::Hatch, []) => return None,
            (K::Point, []) => (
                self.point_initializers(declarations),
                "point <name> = <placement>\nintersection(<path>, <path>)\nextended(<guide>, <target>)",
                &[1][..],
            ),
            (K::Spline, [Word(K::Controls), tail @ ..]) => {
                spline_operands(tail, declarations, self.prefix)
            }
            _ => self.fixed_forms(declarations),
        };
        Some(DeclarationCompletion {
            replace: self.replace,
            items: items
                .into_iter()
                .filter(|(name, _)| matches_prefix(name, self.prefix))
                .collect(),
            syntax,
            active_operands,
        })
    }

    fn point_initializers(&self, declarations: &Declarations<'_>) -> Vec<(String, Kind)> {
        let mut items = keywords(&[K::Intersection, K::Extended]);
        let placement = PointCompletionSite {
            context: PointCompletionContext::Placement,
            replace: self.replace.clone(),
            prefix: self.prefix,
            target: self.name,
            first: None,
            declaration: true,
        };
        if let Some(placement) = placement.resolve(declarations) {
            items.extend(placement.items.into_iter().map(|(name, kind)| {
                let kind = match kind {
                    PointSuggestionKind::Midpoint => Kind::Keyword,
                    PointSuggestionKind::Point => Kind::Point,
                    PointSuggestionKind::Property => Kind::PointProperty,
                    PointSuggestionKind::Arc => Kind::Arc,
                    PointSuggestionKind::Origin => Kind::Origin,
                    PointSuggestionKind::Coordinates => return ("(0, 0)".into(), Kind::FixedPose),
                };
                (name, kind)
            }));
        }
        items
    }

    fn fixed_forms(&self, declarations: &Declarations<'_>) -> Suggestions {
        let forms: &[Form] = match self.declaration {
            K::Line => &[LINE, LINE_GUIDE],
            K::Arc => &[ARC, ARC_GUIDE],
            K::Ellipse => &[ELLIPSE, ELLIPSE_TRIM],
            K::Parabola => &[PARABOLA],
            K::Hyperbola => &[HYPERBOLA],
            K::Spline => &[SPLINE_TRIM],
            _ => return (Vec::new(), "", &[]),
        };
        let index = self.before.len();
        let mut items = Vec::new();
        let mut syntax = forms[0].syntax;
        let mut active = &[][..];
        if self.declaration == K::Spline && index == 0 && self.after.is_empty() {
            items.extend(keywords(&[K::Controls]));
            syntax = SPLINE_CONTROLS;
        }
        for form in forms {
            let Some(&part) = form.parts.get(index) else {
                continue;
            };
            let mut neighbors = self.before.iter().enumerate().chain(
                self.after
                    .iter()
                    .enumerate()
                    .map(|(offset, token)| (index + 1 + offset, token)),
            );
            let mut used_points = HashSet::new();
            if !neighbors.all(|(index, token)| {
                form.parts.get(index).is_some_and(|role| {
                    self.matches(*role, *token, declarations)
                        && match role {
                            Point(group) => used_points.insert((*group, token.text())),
                            _ => true,
                        }
                })
            }) {
                continue;
            }
            let options = match part {
                Point(group) => entity_items(declarations, K::Point, Kind::Point, |name, _| {
                    matches_prefix(name, self.prefix) && !used_points.contains(&(group, name))
                }),
                Connector => vec![
                    (S::Line.spelling().into(), Kind::Keyword),
                    (S::DashedLine.spelling().into(), Kind::Keyword),
                ],
                Guide => entity_items(
                    declarations,
                    self.declaration,
                    match self.declaration {
                        K::Line => Kind::Line,
                        K::Arc => Kind::Arc,
                        K::Ellipse => Kind::Ellipse,
                        _ => Kind::Spline,
                    },
                    |name, entity| {
                        name != self.name && entity.trim_guide && matches_prefix(name, self.prefix)
                    },
                ),
                Keyword(keyword) => keywords(&[keyword]),
            };
            if options
                .iter()
                .any(|(text, _)| matches_prefix(text, self.prefix))
            {
                syntax = form.syntax;
                active = if matches!(part, Point(_) | Guide) {
                    let operand = form.parts[..index]
                        .iter()
                        .filter(|part| matches!(part, Point(_) | Guide))
                        .count();
                    PLACEHOLDERS[operand + 1]
                } else {
                    &[]
                };
            }
            items.extend(options);
        }
        if index == 0 && self.prefix.is_empty() && self.after.is_empty() {
            match self.declaration {
                K::Line => {
                    syntax = "line <name> = <start> -- <end>\nline <name> = <guide> from <start> to <end>";
                    active = &[1, 4];
                }
                K::Arc => {
                    syntax = "arc <name> = <start> -- <end> around <center>\narc <name> = <guide> from <start> to <end>";
                    active = &[1, 5];
                }
                K::Ellipse => {
                    syntax = "ellipse <name> = <center> axes <major> <minor>\nellipse <name> = <guide> from <start> to <end>";
                    active = &[1, 5];
                }
                K::Spline => {
                    syntax = "spline <name> = controls <point>, …\nspline <name> = <guide> from <start> to <end>";
                    active = &[1, 3];
                }
                _ => {}
            }
        }
        (items, syntax, active)
    }

    fn matches(&self, part: Part, token: Token<'_>, declarations: &Declarations<'_>) -> bool {
        match part {
            Point(_) => declarations
                .entities
                .get(token.text())
                .is_some_and(|entity| entity.declaration == K::Point),
            Guide => {
                token.text() != self.name
                    && declarations
                        .entities
                        .get(token.text())
                        .is_some_and(|entity| {
                            entity.declaration == self.declaration && entity.trim_guide
                        })
            }
            Connector => matches!(token, Punct(S::Line | S::DashedLine)),
            Keyword(keyword) => token == Word(keyword),
        }
    }
}

fn keywords(keywords: &[K]) -> Vec<(String, Kind)> {
    keywords
        .iter()
        .map(|keyword| (keyword.spelling().into(), Kind::Keyword))
        .collect()
}

fn entity_items(
    declarations: &Declarations<'_>,
    declaration: K,
    kind: Kind,
    include: impl Fn(&str, DeclarationKind) -> bool,
) -> Vec<(String, Kind)> {
    let mut items: Vec<_> = declarations
        .entities
        .iter()
        .filter(|(name, entity)| entity.declaration == declaration && include(name, **entity))
        .map(|(name, _)| (name.as_ref().to_owned(), kind))
        .collect();
    items.sort_unstable();
    items
}

fn spline_operands(
    tail: &[Token<'_>],
    declarations: &Declarations<'_>,
    prefix: &str,
) -> Suggestions {
    // Walk the control list first; repeated names are legal, including a
    // repeated start point at the end of a closed spline.
    let mut controls = 0;
    let mut rest = tail;
    let (items, syntax, active): (_, _, &'static [usize]) = loop {
        let [control, after @ ..] = rest else {
            let items = if controls < MAX_PARAMETERS {
                entity_items(declarations, K::Point, Kind::Point, |name, _| {
                    matches_prefix(name, prefix)
                })
            } else {
                Vec::new()
            };
            break (items, SPLINE_CONTROLS, &[1]);
        };
        if !declarations
            .entities
            .get(control.text())
            .is_some_and(|entity| entity.declaration == K::Point)
        {
            return (Vec::new(), SPLINE_CONTROLS, &[]);
        }
        controls += 1;
        if let [Punct(S::Comma), next @ ..] = after {
            rest = next;
        } else {
            break match after {
                [] if controls >= 2 => (keywords(&[K::Degree]), SPLINE_RATIONAL, &[]),
                [Word(K::Degree)] if controls >= 2 => (
                    (1..controls.min(9))
                        .map(|degree| (degree.to_string(), Kind::Number))
                        .chain(parameter_items(declarations))
                        .collect(),
                    SPLINE_RATIONAL,
                    &[1],
                ),
                [Word(K::Degree), degree @ ..] if controls >= 2 => {
                    spline_values(controls, degree, declarations)
                }
                _ => (Vec::new(), SPLINE_CONTROLS, &[]),
            };
        }
    };
    (items, syntax, active)
}

fn spline_values(
    controls: usize,
    tokens: &[Token<'_>],
    declarations: &Declarations<'_>,
) -> Suggestions {
    let Some(remaining) = parameters::expression_tail(tokens) else {
        return (scalar_items(tokens, declarations), SPLINE_RATIONAL, &[1]);
    };
    let degree = match &tokens[..tokens.len() - remaining.len()] {
        [literal] if let Ok(value) = literal.text().parse::<f64>() => {
            if value.fract() != 0.0 || !(1.0..=8.0).contains(&value) || value >= controls as f64 {
                return (Vec::new(), SPLINE_RATIONAL, &[]);
            }
            Some(value as usize)
        }
        _ => None,
    };
    let [Word(K::Weights), values @ ..] = remaining else {
        let items = if remaining.is_empty() {
            keywords(&[K::Weights])
        } else {
            Vec::new()
        };
        return (items, SPLINE_RATIONAL, &[]);
    };
    let (weights, rest) = scalar_list(values);
    let (items, active): (_, &'static [usize]) = match rest {
        Err(partial) if weights < controls => (scalar_items(partial, declarations), &[2]),
        Ok([]) if weights == controls => (keywords(&[K::Knots]), &[]),
        Ok([Word(K::Knots), knots @ ..]) if weights == controls => {
            let (count, rest) = scalar_list(knots);
            match rest {
                Err(partial) if degree.is_none_or(|degree| count < controls + degree + 1) => {
                    (scalar_items(partial, declarations), &[3])
                }
                _ => (Vec::new(), &[]),
            }
        }
        _ => (Vec::new(), &[]),
    };
    (items, SPLINE_RATIONAL, active)
}

fn hatch_options(
    mut options: &[Token<'_>],
    declarations: &Declarations<'_>,
) -> Vec<(String, Kind)> {
    let mut keys = SmallVec::<[K; 2]>::new();
    while let [Word(key @ (K::Angle | K::Spacing)), tokens @ ..] = options {
        if keys.contains(key) {
            return Vec::new();
        }
        keys.push(*key);
        let Some(tail) = parameters::expression_tail(tokens) else {
            return scalar_items(tokens, declarations);
        };
        options = tail;
    }
    if options.is_empty() {
        [K::Angle, K::Spacing]
            .into_iter()
            .filter(|key| !keys.contains(key))
            .map(|key| (key.spelling().into(), Kind::Keyword))
            .collect()
    } else {
        Vec::new()
    }
}

fn scalar_items(tokens: &[Token<'_>], declarations: &Declarations<'_>) -> Vec<(String, Kind)> {
    if forms::expects_scalar_operand(tokens) {
        parameter_items(declarations)
    } else {
        Vec::new()
    }
}

fn parameter_items(declarations: &Declarations<'_>) -> Vec<(String, Kind)> {
    declarations
        .parameters
        .iter()
        .map(|name| (name.as_ref().into(), Kind::Parameter))
        .collect()
}

/// Count completed list elements. An error carries the partial expression.
fn scalar_list<'a, 't>(
    mut values: &'t [Token<'a>],
) -> (usize, Result<&'t [Token<'a>], &'t [Token<'a>]>) {
    let mut count = 0;
    loop {
        let Some(rest) = parameters::expression_tail(values) else {
            return (count, Err(values));
        };
        count += 1;
        if let [Punct(S::Comma), next @ ..] = rest {
            values = next;
        } else {
            return (count, Ok(rest));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "sketch demo
    param w = 1
    point A, B, C, P, Q
    construction point O
    line Edge = A -- B
    arc Cap = A -- B around O
    circle Hole
    ellipse Bore = O axes A B
    ellipse Rim = Bore from P to Q
    spline Belt = controls A, B, C, O
    spline Trim = Belt from P to Q
";

    fn complete(row: &str, byte: usize) -> DeclarationCompletion {
        let site = DeclarationOperandSite::at(row, byte).unwrap();
        site.complete(&format!("{SOURCE}{row}"), SOURCE.lines().count())
            .unwrap()
    }

    fn labels(row: &str) -> Vec<String> {
        let row = format!("    {row}");
        complete(&row, row.len())
            .items
            .into_iter()
            .map(|(label, _)| label)
            .collect()
    }

    #[test]
    fn line_and_arc_operands_only_offer_distinct_named_points() {
        assert_eq!(labels("line AB ="), ["A", "B", "C", "O", "P", "Q", "Edge"]);
        assert_eq!(labels("line AB = Edge "), ["from"]);
        assert_eq!(
            labels("line AB = Edge from A to "),
            ["B", "C", "O", "P", "Q"]
        );
        assert_eq!(labels("construction line AB = A "), ["--", "---"]);
        assert_eq!(labels("line AB = A-"), ["--", "---"]);
        assert_eq!(labels("line AB = A ---"), ["B", "C", "O", "P", "Q"]);
        assert_eq!(labels("arc Cap = A -- B "), ["around"]);
        assert_eq!(labels("arc Cap = A -- B around"), ["C", "O", "P", "Q"]);
        assert_eq!(labels("arc Cap = A -- B around "), ["C", "O", "P", "Q"]);
        assert_eq!(labels("arc Kept = Cap "), ["from"]);
        assert_eq!(
            labels("arc Kept = Cap from P to "),
            ["A", "B", "C", "O", "Q"]
        );
        assert!(labels("arc Cap = A -- A around ").is_empty());
        assert!(labels("arc Cap = Hole -- B around ").is_empty());
        for center in labels("arc Cap = A -- B around ") {
            assert!(parse(&format!("{SOURCE}    arc New = A -- B around {center}")).is_ok());
        }
        let row = "    arc Cap = Bee -- B around O";
        let start = row.find("Bee").unwrap();
        let completion = complete(row, start);
        assert_eq!(&row[completion.replace], "Bee");
        assert_eq!(
            completion
                .items
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["A", "C", "P", "Q"]
        );
    }

    #[test]
    fn conics_and_splines_offer_operands_for_the_selected_declaration_form() {
        for (row, expected) in [
            ("point Hit = int", &["intersection"][..]),
            ("point Hit = ext", &["extended"]),
            ("ellipse New = ", &["A", "B", "C", "O", "P", "Q", "Bore"]),
            ("ellipse New = Bore ", &["from"]),
            ("ellipse New = Rim ", &[]),
            ("ellipse New = O axes A ", &["B", "C", "P", "Q"]),
            ("parabola Mirror = A ", &["focus"]),
            (
                "parabola Mirror = A focus B from A to ",
                &["B", "C", "O", "P", "Q"],
            ),
            ("hyperbola New = O axes A B ", &["from"]),
            ("spline New = ", &["controls", "Belt"]),
            ("spline New = Trim ", &[]),
            ("spline New = Belt from P to ", &["A", "B", "C", "O", "Q"]),
            (
                "spline New = controls A, B, C, ",
                &["A", "B", "C", "O", "P", "Q"],
            ),
            ("spline New = controls A, B, C degree ", &["1", "2", "w"]),
            ("spline New = controls A, B, C degree 2 ", &["weights"]),
            (
                "spline New = controls A, B, C degree 2 weights 1, 1, 1 ",
                &["knots"],
            ),
            (
                "spline New = controls A, B, C degree 2 weights 1, 1, 1 knots 0, ",
                &["w"],
            ),
        ] {
            assert_eq!(labels(row), expected, "{row}");
        }
    }

    #[test]
    fn declarations_use_the_sketch_scope_and_include_forward_point_names() {
        let row = "    line AB = ";
        let source = format!("sketch demo\n{row}\n    point A, B");
        let site = DeclarationOperandSite::at(row, row.len()).unwrap();
        assert_eq!(
            site.complete(&source, 1).unwrap().items,
            [("A".into(), Kind::Point), ("B".into(), Kind::Point)]
        );
        let row = "        line AB = ";
        let source = format!("{SOURCE}    constrain\n{row}");
        let site = DeclarationOperandSite::at(row, row.len()).unwrap();
        assert!(site.complete(&source, SOURCE.lines().count() + 1).is_none());
    }
}
