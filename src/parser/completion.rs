use super::contact_syntax::{ContactForm, ContactPath};
use super::*;
use crate::syntax::{MeasurementContext as MeasureContext, Property};
use std::borrow::Cow;
use std::ops::Range;

mod declarations;
mod forms;
mod index;

pub use index::CompletionIndex;
use index::{Declarations, EntityNames};
use smallvec::SmallVec;

pub use declarations::{DeclarationCompletion, DeclarationOperandSite};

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
    Construction,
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
    Parameter,
    Number,
    FixedPose,
    Keyword,
}

/// The position of a partially typed operand in a constraint statement.
pub struct ConstraintOperandSite<'a> {
    operation: Operation<'a>,
    arguments: StatementTokens<'a>,
    following: StatementTokens<'a>,
    prefix: &'a str,
    replace: Range<usize>,
    soft: bool,
}

#[derive(Clone, Copy)]
enum Operation<'a> {
    Keyword(K),
    Assignment(&'a str, S),
    Derived(K, &'a str),
    Reference,
    Dimension,
    RigidMember,
}

/// Suggestions for an operand in a constraint.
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
    SplineLoci,
    Arcs,
    Directions,
    OuterPaths,
    LinesArcsOrPoints,
    ExtendedTarget,
    Splines,
    Interface,
    RigidMembers,
    Contact(ContactSlot),
    Keywords(&'static [K]),
    Parameters,
    Measurement(MeasureContext),
    References,
    FixedPose(K),
    None,
}

#[derive(Clone, Copy)]
struct ContactSlot {
    tangent: bool,
    first: Option<ContactPath>,
    suffix: Option<ContactForm>,
    has_curve: bool,
    allows_branch: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Sketch,
    Constraint,
    Rigid,
    Render,
}

/// A grammar completion result independent of any editor widget.
pub enum SourceCompletion {
    Declaration(DeclarationCompletion),
    Point(PointCompletion),
    Constraint(ConstraintOperandCompletion),
}

/// The possible grammar positions on the cursor's line. Build this before
/// updating a source index so ordinary keyword completion needs no index work.
pub struct CompletionQuery<'a> {
    line: &'a str,
    declaration: Option<DeclarationOperandSite<'a>>,
    point: Option<PointCompletionSite<'a>>,
    constraint: Option<ConstraintOperandSite<'a>>,
}

impl<'a> CompletionQuery<'a> {
    pub fn at(line: &'a str, byte: usize) -> Option<Self> {
        let declaration = DeclarationOperandSite::at(line, byte);
        let point = PointCompletionSite::at(line, byte);
        let constraint = ConstraintOperandSite::at(line, byte);
        (declaration.is_some() || point.is_some() || constraint.is_some()).then_some(Self {
            line,
            declaration,
            point,
            constraint,
        })
    }

    /// Resolve the query against the current source revision.
    pub fn complete(self, index: &CompletionIndex, row: usize) -> Option<SourceCompletion> {
        let declarations = index.declarations(row, self.line)?;
        if let Some(completion) = self.point.and_then(|site| site.resolve(&declarations)) {
            return Some(SourceCompletion::Point(completion));
        }
        if let Some(completion) = self
            .declaration
            .and_then(|site| site.resolve(&declarations))
        {
            return Some(SourceCompletion::Declaration(completion));
        }
        self.constraint
            .and_then(|site| site.resolve(&declarations))
            .map(SourceCompletion::Constraint)
    }
}

impl ConstraintOperandSite<'_> {
    /// Identify a supported operand position before reading the rest of the sketch.
    pub fn at(line: &str, byte: usize) -> Option<ConstraintOperandSite<'_>> {
        let replace = operand_range(line, byte)?;
        let tokens = statement_tokens(&line[..replace.start]);
        let body = constraint_body(&tokens);
        let soft = constraint_disabled(&tokens).1.len() != body.len();
        let (operation, arguments) = match body {
            [Word(K::Point), name, Punct(S::Equal), rest @ ..]
            | [
                Word(K::Construction),
                Word(K::Point),
                name,
                Punct(S::Equal),
                rest @ ..,
            ] => {
                let declaration = &body[usize::from(matches!(body[0], Word(K::Construction)))..];
                forms::derived(declaration)
                    .unwrap_or((Operation::Assignment(name.text(), S::Equal), rest))
            }
            [
                target,
                Punct(operator @ (S::Equal | S::AtLeast | S::AtMost)),
                rest @ ..,
            ] => (Operation::Assignment(target.text(), *operator), rest),
            [Word(K::Reference), _, Punct(S::Equal), rest @ ..] => (Operation::Reference, rest),
            [Word(K::Dimension), rest @ ..] => (Operation::Dimension, rest),
            [Word(keyword), rest @ ..] if forms::supports(*keyword) => {
                (Operation::Keyword(*keyword), rest)
            }
            [] => (Operation::RigidMember, body),
            _ => return None,
        };
        let following = statement_tokens(line[replace.end..].split('#').next().unwrap_or_default());
        Some(ConstraintOperandSite {
            operation,
            arguments: SmallVec::from_slice(arguments),
            following,
            prefix: &line[replace.start..byte],
            replace,
            soft,
        })
    }

    /// Resolve suggestions using declarations in an unfinished sketch.
    pub fn complete(self, source: &str, row: usize) -> Option<ConstraintOperandCompletion> {
        let line = source.lines().nth(row)?;
        let index = CompletionIndex::from_source(source);
        self.resolve(&index.declarations(row, line)?)
    }

    fn resolve(self, declarations: &Declarations<'_>) -> Option<ConstraintOperandCompletion> {
        use OperandSlot as Slot;
        use OperandSuggestionKind as Kind;
        let entities = declarations.entities;
        let (constraint, slot) = forms::resolve(&self, declarations)?;
        let mut items = Vec::new();
        let mut push = |name: Cow<'_, str>, kind| {
            if matches_prefix(&name, self.prefix) && !forms::excluded(&self, &name) {
                items.push((name.into_owned(), kind));
            }
        };
        if matches!(
            slot,
            Slot::Points
                | Slot::LinesOrPoints
                | Slot::LinesArcsOrPoints
                | Slot::ExtendedTarget
                | Slot::RigidMembers
        ) {
            for (name, &entity) in entities {
                let name = name.as_ref();
                if entity.declaration == K::Point {
                    push(name.into(), Kind::Point);
                }
                for &property in entity.point_properties() {
                    if let Some(qualified) = qualified_match(name, property, self.prefix) {
                        push(qualified.into(), Kind::PointProperty);
                    }
                }
                if matches!(slot, Slot::RigidMembers) && entity.declaration == K::Circle {
                    for property in [Property::Radius, Property::Diameter] {
                        if let Some(qualified) = qualified_match(name, property, self.prefix) {
                            push(qualified.into(), Kind::PointProperty);
                        }
                    }
                }
            }
            if !matches!(slot, Slot::RigidMembers) {
                push(K::Origin.spelling().into(), Kind::Origin);
            }
        }
        for (name, &entity) in entities {
            let name = name.as_ref();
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
            if slot.accepts_path(entity.declaration, false) {
                push(name.into(), kind);
            }
            if slot.accepts_path(entity.declaration, true)
                && let Some(qualified) = qualified_match(name, Property::Support, self.prefix)
            {
                push(qualified.into(), Kind::Support);
            }
            if matches!(
                slot,
                Slot::Measurement(
                    MeasureContext::LinearTarget
                        | MeasureContext::Dimension
                        | MeasureContext::Reference
                )
            ) {
                let properties = entity.size_properties().iter().copied().chain(
                    (matches!(
                        slot,
                        Slot::Measurement(MeasureContext::Dimension | MeasureContext::Reference)
                    ) && entity.declaration == K::Arc
                        || matches!(slot, Slot::Measurement(MeasureContext::Reference))
                            && entity.ellipse_trim)
                        .then_some(Property::Sweep),
                );
                for property in properties {
                    if matches!(slot, Slot::Measurement(MeasureContext::Dimension))
                        && !entity.has_graphical_measurement(property)
                    {
                        continue;
                    }
                    if let Some(qualified) = qualified_match(name, property, self.prefix) {
                        push(qualified.into(), Kind::PointProperty);
                    }
                }
            }
        }
        for axis in [K::XAxis, K::YAxis] {
            if slot.accepts_path(axis, false) {
                push(axis.spelling().into(), Kind::Axis);
            }
        }
        let keywords = match slot {
            Slot::Measurement(context) => context.keywords(),
            Slot::Keywords(keywords) => keywords,
            _ => &[],
        };
        for keyword in keywords {
            let name = keyword.spelling();
            let item = if keyword.measurement_signature().is_some()
                && !matches!(self.following.first(), Some(Punct(S::Open)))
            {
                format!("{name}(").into()
            } else {
                name.into()
            };
            push(item, Kind::Keyword);
        }
        if matches!(slot, Slot::References) {
            for reference in declarations.references {
                push(reference.as_ref().into(), Kind::PointProperty);
            }
        }
        if matches!(
            slot,
            Slot::Parameters
                | Slot::Measurement(MeasureContext::AngleTarget | MeasureContext::LinearTarget)
        ) {
            for parameter in declarations.parameters {
                push(parameter.as_ref().into(), Kind::Parameter);
            }
        }
        if let Slot::FixedPose(kind) = slot {
            let pose = match kind {
                K::Line => "(0, 0) -- (1, 0)",
                K::Circle => "(0, 0) radius 1",
                K::Arc => "(1, 0) -- (0, 1) around (0, 0)",
                _ => "(0, 0)",
            };
            push(pose.into(), Kind::FixedPose);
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

type StatementTokens<'a> = SmallVec<[Token<'a>; 12]>;

fn statement_tokens(line: &str) -> StatementTokens<'_> {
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

fn qualified_match(name: &str, property: Property, prefix: &str) -> Option<String> {
    let property = property.spelling();
    let matches = if prefix.len() <= name.len() {
        matches_prefix(name, prefix)
    } else {
        prefix
            .split_at_checked(name.len())
            .is_some_and(|(owner, suffix)| {
                name.eq_ignore_ascii_case(owner)
                    && suffix
                        .strip_prefix('.')
                        .is_some_and(|suffix| matches_prefix(property, suffix))
            })
    };
    matches.then(|| format!("{name}.{property}"))
}

/// Complete the right side of a point constraint in an unfinished sketch.
/// `row` is zero-based and `byte` is a byte offset within that line.
pub fn complete_point_constraint(source: &str, row: usize, byte: usize) -> Option<PointCompletion> {
    let line = source.lines().nth(row)?;
    let site = PointCompletionSite::at(line, byte)?;
    let index = CompletionIndex::from_source(source);
    site.resolve(&index.declarations(row, line)?)
}

struct PointCompletionSite<'a> {
    context: PointCompletionContext,
    replace: Range<usize>,
    prefix: &'a str,
    target: &'a str,
    first: Option<&'a str>,
    declaration: bool,
}

impl<'a> PointCompletionSite<'a> {
    fn at(line: &'a str, byte: usize) -> Option<Self> {
        let replace = operand_range(line, byte)?;
        let (start, end) = (replace.start, replace.end);
        let prefix = &line[start..byte];
        let tokens = statement_tokens(&line[..start]);
        let tokens = constraint_body(&tokens);
        let (target, rhs, declaration) = match tokens {
            [target, Punct(S::Equal), rhs @ ..] => (target, rhs, false),
            [Word(K::Point), target, Punct(S::Equal), rhs @ ..]
            | [
                Word(K::Construction),
                Word(K::Point),
                target,
                Punct(S::Equal),
                rhs @ ..,
            ] => (target, rhs, true),
            _ => return None,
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
        Some(Self {
            context,
            replace,
            prefix,
            target: target.text(),
            first,
            declaration,
        })
    }

    fn resolve(self, declarations: &Declarations<'_>) -> Option<PointCompletion> {
        let Self {
            context,
            replace,
            prefix,
            target,
            first,
            declaration,
        } = self;
        let scope = if declaration {
            Scope::Sketch
        } else {
            Scope::Constraint
        };
        if declarations.scope != scope {
            return None;
        }
        let entities = declarations.entities;
        if !declaration && !is_point_reference(entities, target) {
            return None;
        }
        let mut items = Vec::new();
        let mut push = |text: Cow<'_, str>, kind| {
            if text != target && matches_prefix(&text, prefix) {
                items.push((text.into_owned(), kind));
            }
        };
        use PointSuggestionKind as Kind;
        if first.is_none_or(|point| is_point_reference(entities, point)) {
            if context == PointCompletionContext::Placement {
                push(K::Midpoint.spelling().into(), Kind::Midpoint);
                if declaration {
                    for method in [K::Intersection, K::Extended] {
                        push(method.spelling().into(), Kind::Construction);
                    }
                }
            }
            for (name, &entity) in entities {
                let name = name.as_ref();
                if entity.declaration == K::Point {
                    push(name.into(), Kind::Point);
                }
                for &property in entity.point_properties() {
                    if let Some(qualified) = qualified_match(name, property, prefix) {
                        push(qualified.into(), Kind::Property);
                    }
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
                        if let Some(qualified) = qualified_match(name, property, prefix) {
                            push(qualified.into(), Kind::Property);
                        }
                    }
                }
            }
            push(K::Origin.spelling().into(), Kind::Origin);
            if context == PointCompletionContext::Placement && prefix.is_empty() {
                push("(x, y)".into(), Kind::Coordinates);
            }
        }
        items
            .sort_unstable_by(|(a, a_kind), (b, b_kind)| a_kind.cmp(b_kind).then_with(|| a.cmp(b)));
        Some(PointCompletion {
            context,
            replace,
            items,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DeclarationKind {
    declaration: K,
    ellipse_trim: bool,
    trim_guide: bool,
}

impl DeclarationKind {
    fn size_properties(self) -> &'static [Property] {
        use Property::*;
        match self.declaration {
            K::Line => &[Length],
            K::Circle => &[Radius, Diameter],
            K::Arc => &[Radius, Diameter, Length],
            K::Ellipse => &[Major, Minor],
            K::Parabola => &[Focal],
            K::Hyperbola => &[Transverse, Conjugate],
            _ => &[],
        }
    }

    fn has_graphical_measurement(self, property: Property) -> bool {
        matches!((self.declaration, property), (K::Arc, Property::Sweep))
            || self.size_properties().contains(&property)
                && (self.declaration, property) != (K::Arc, Property::Length)
    }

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

fn is_point_reference(entities: &EntityNames, text: &str) -> bool {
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

    const CONTACT_SOURCE: &str = "sketch contact
    param span = 5
    grid 1
    point A, B, C, D, P, O
    line AB = A -- B
    line CD = C -- D
    arc Cap = A -- B around O
    circle Hole
    circle Rim
    ellipse Oval = O axes A B
    spline Bend = controls A, B, C, D
    spline Tail = controls D, C, B, A
    constrain
";

    fn contact_operands(prefix: &str) -> Vec<String> {
        let row = format!("        {prefix}");
        let site = ConstraintOperandSite::at(&row, row.len()).unwrap();
        site.complete(
            &format!("{CONTACT_SOURCE}{row}"),
            CONTACT_SOURCE.lines().count(),
        )
        .unwrap()
        .items
        .into_iter()
        .map(|(name, _)| name)
        .collect()
    }

    #[test]
    fn tangency_and_clearance_use_distinct_path_pairs_and_qualifiers() {
        let paths = contact_operands("tangent AB ");
        assert_eq!(
            paths,
            [
                "Hole",
                "Rim",
                "Cap",
                "Oval",
                "Bend",
                "Tail",
                "Bend.support",
                "Cap.support",
                "Oval.support",
                "Tail.support"
            ]
        );
        for path in paths {
            let source = format!("{CONTACT_SOURCE}        tangent AB {path} at P");
            assert!(parse(&source).is_ok(), "tangent AB {path} at P");
        }
        for (prefix, expected) in [
            ("tangent AB CD ", &[][..]),
            ("tangent AB Hole ", &["at", "left", "right"]),
            ("tangent AB Bend ", &["at"]),
            ("tangent Cap Hole ", &["external", "internal"]),
            ("tangent Cap Hole at ", &[]),
            (
                "gap(AB, ",
                &["CD", "Hole", "Rim", "Cap", "CD.support", "Cap.support"],
            ),
            ("gap(AB, CD, ", &[]),
            ("gap(AB, Hole, ", &["left", "right"]),
        ] {
            assert_eq!(contact_operands(prefix), expected, "{prefix}");
        }
        assert!(!contact_operands("tangent Cap ").contains(&"Cap.support".to_owned()));
        assert!(contact_operands("tangent Cap Hole internal at ").contains(&"P".to_owned()));
    }

    #[test]
    fn remaining_constraint_forms_suggest_the_next_operand_or_keyword() {
        for (prefix, expected) in [
            ("along AB ", &["CD"][..]),
            ("continue AB ", &["CD"]),
            ("smooth Bend ", &["Tail"]),
            ("smooth Bend Tail ", &["curvature", "derivative", "tangent"]),
            ("refract AB ", &["CD"]),
            ("refract AB CD ", &["at"]),
            ("refract AB CD at P ", &["across"]),
            ("refract AB CD at P across ", &[]),
            ("left P ", &["of"]),
            ("left P of ", &["AB", "CD", "X", "Y"]),
            ("projection(A, B, ", &["AB", "CD", "X", "Y"]),
            ("AB.length = 2 * offset(P, ", &["AB", "CD", "X", "Y"]),
            ("symmetric AB ", &["AB", "CD"]),
            ("symmetric A B ", &["about", "around"]),
            ("symmetric AB CD about X ", &["reversed"]),
            ("AB = ", &["(0, 0) -- (1, 0)"]),
            ("Hole = (0, 0) ", &["radius"]),
            ("Hole = (0, 0) radius ", &["span"]),
            ("A.x = ", &["span"]),
            ("Cap.sweep = ", &["span"]),
            ("angle(X, AB) = ", &["span", "angle("]),
            ("distance(origin, A) = AB.", &["AB.length"]),
            ("on P Bend ", &["at"]),
        ] {
            assert_eq!(contact_operands(prefix), expected, "{prefix}");
        }
        assert!(!contact_operands("snap A, ").contains(&"A".to_owned()));
        assert!(contact_operands("snap A, ").contains(&"P".to_owned()));
        assert!(contact_operands("prefer snap ").is_empty());
        assert!(!contact_operands("angle(AB, ").contains(&"A".to_owned()));
    }

    #[test]
    fn completion_uses_existing_argument_delimiters_and_roles() {
        for (row, prefix, expected) in [
            ("        angle(R, AB) = 10", "R", &[][..]),
            ("        angle(, AB) = 10", "", &["AB", "CD", "X", "Y"]),
            (
                "        gap(AB, , left) = 3",
                "",
                &["Hole", "Rim", "Cap", "Cap.support"],
            ),
        ] {
            let cursor = row.find('(').unwrap()
                + 1
                + if row.starts_with("        gap") {
                    "AB, ".len()
                } else {
                    prefix.len()
                };
            let site = ConstraintOperandSite::at(row, cursor).unwrap();
            let completed = site
                .complete(
                    &format!("{CONTACT_SOURCE}{row}"),
                    CONTACT_SOURCE.lines().count(),
                )
                .unwrap();
            let names: Vec<_> = completed
                .items
                .iter()
                .map(|(name, _)| name.as_str())
                .collect();
            assert_eq!(names, expected, "{row}");
            for name in names {
                let mut statement = row.to_owned();
                statement.replace_range(completed.replace.clone(), name);
                assert!(
                    parse(&format!("{CONTACT_SOURCE}{statement}")).is_ok(),
                    "{statement}"
                );
            }
        }
    }

    #[test]
    fn annotation_completion_filters_measurements_without_graphical_notation() {
        let source = CONTACT_SOURCE.replace(
            "    constrain\n",
            "    reference length = AB.length
    reference arclen = Cap.length
    reference sweep = Cap.sweep
    reference material = area(AB)
    render
",
        );
        for (row, expected) in [
            ("        dimension (", &["length", "sweep"][..]),
            (
                "        dimension Cap.",
                &["Cap.diameter", "Cap.radius", "Cap.sweep"],
            ),
        ] {
            let names: Vec<_> = ConstraintOperandSite::at(row, row.len())
                .unwrap()
                .complete(&format!("{source}{row}"), source.lines().count())
                .unwrap()
                .items
                .into_iter()
                .map(|(name, _)| name)
                .collect();
            assert_eq!(names, expected);
        }
    }

    #[test]
    fn rigid_members_and_derived_points_use_their_own_scope() {
        let rigid = "            Hole.";
        let source = format!("{CONTACT_SOURCE}        rigid\n{rigid}");
        let site = ConstraintOperandSite::at(rigid, rigid.len()).unwrap();
        let completion = site
            .complete(&source, CONTACT_SOURCE.lines().count() + 1)
            .unwrap();
        let labels: Vec<_> = completion
            .items
            .iter()
            .map(|(label, _)| label.as_str())
            .collect();
        assert_eq!(labels, ["Hole.center", "Hole.diameter", "Hole.radius"]);

        let (source, _) = CONTACT_SOURCE.rsplit_once("    constrain").unwrap();
        let derived = "    construction point Hit = extended(AB, ";
        let site = ConstraintOperandSite::at(derived, derived.len()).unwrap();
        let completion = site
            .complete(&format!("{source}{derived}"), source.lines().count())
            .unwrap();
        let labels: Vec<_> = completion
            .items
            .iter()
            .map(|(label, _)| label.as_str())
            .collect();
        for name in ["CD", "Hole", "Cap", "P"] {
            assert!(labels.contains(&name), "{name}");
        }
        for name in ["AB", "Cap.support", "Bend", "X", "Hit"] {
            assert!(!labels.contains(&name), "{name}");
        }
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
            ("on A supporting ", &[]),
            ("on A H.", &[]),
            ("vertical AC ", &[]),
            ("collinear AC ", &["AC"]),
            ("before A C ", &["on"]),
            ("before A C on ", &["Cap"]),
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
        assert!(operands("AC.length = 4").is_empty());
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
