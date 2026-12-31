use super::{OperandSlot as Slot, *};
use ConstraintKind as Kind;

pub(super) fn supports(keyword: K) -> bool {
    matches!(
        keyword,
        K::Parallel
            | K::Perpendicular
            | K::Horizontal
            | K::Vertical
            | K::Collinear
            | K::On
            | K::Before
            | K::Length
            | K::Distance
            | K::Angle
            | K::Left
            | K::Right
            | K::Along
            | K::Continue
            | K::Symmetric
            | K::Snap
            | K::Smooth
            | K::Refract
            | K::Tangent
            | K::Gap
    )
}

pub(super) fn derived<'a, 't>(body: &'t [Token<'a>]) -> Option<(Operation<'a>, &'t [Token<'a>])> {
    let [
        Word(K::Point),
        target,
        Punct(S::Equal),
        Word(keyword @ (K::Extended | K::Intersection)),
        Punct(S::Open),
        rest @ ..,
    ] = body
    else {
        return None;
    };
    Some((Operation::Derived(*keyword, target.text()), rest))
}

pub(super) fn resolve(
    site: &ConstraintOperandSite<'_>,
    declarations: &Declarations<'_>,
) -> Option<(Kind, Slot)> {
    let args = site.arguments.as_slice();
    let entities = &declarations.entities;
    let point = |token: &Token<'_>| is_point_reference(entities, token.text());
    let declared = |token: &Token<'_>| entities.get(token.text()).map(|entity| entity.declaration);
    let line = |token: &Token<'_>| declared(token) == Some(K::Line);
    let spline = |token: &Token<'_>| declared(token) == Some(K::Spline);
    let direction = |token: &Token<'_>| line(token) || matches!(token, Word(K::XAxis | K::YAxis));
    let locus = |token: &Token<'_>| path(entities, token.text()).is_some();
    let (op, scope) = match site.operation {
        Operation::Derived(..) => (None, Scope::Sketch),
        Operation::Assignment(target, operator) => {
            return assignment(target, operator, args, declarations);
        }
        Operation::RigidMember => {
            return (declarations.scope == Scope::Rigid)
                .then_some((Kind::Rigid, Slot::RigidMembers));
        }
        Operation::Keyword(op) => (Some(op), Scope::Constraint),
    };
    if declarations.scope != scope {
        return None;
    }
    let Some(op) = op else {
        let Operation::Derived(method, _) = site.operation else {
            unreachable!()
        };
        return Some(match method {
            K::Intersection => (
                Kind::Incidence,
                match args {
                    [] => Slot::Loci,
                    [first, Punct(S::Comma)] if locus(first) => Slot::Loci,
                    _ => Slot::None,
                },
            ),
            _ => (
                Kind::Extended,
                match args {
                    [] => Slot::LinesOrArcs,
                    [first, Punct(S::Comma)]
                        if matches!(declared(first), Some(K::Line | K::Arc)) =>
                    {
                        Slot::ExtendedTarget
                    }
                    _ => Slot::None,
                },
            ),
        });
    };
    let answer = match (op, args) {
        (K::Parallel | K::Perpendicular, args) => (
            if op == K::Parallel {
                Kind::Parallel
            } else {
                Kind::Perpendicular
            },
            match args {
                [] => Slot::Lines,
                [first] if line(first) => Slot::Lines,
                _ => Slot::None,
            },
        ),
        (K::Horizontal | K::Vertical, args) => (
            if op == K::Horizontal {
                Kind::Horizontal
            } else {
                Kind::Vertical
            },
            match args {
                [] => Slot::LinesOrPoints,
                [first] if point(first) => Slot::Points,
                _ => Slot::None,
            },
        ),
        (K::Collinear, args) => (
            Kind::Collinear,
            match args {
                [] => Slot::LinesOrPoints,
                [first] if line(first) => Slot::Lines,
                [first] if point(first) => Slot::Points,
                [first, second] if point(first) && point(second) => Slot::Points,
                _ => Slot::None,
            },
        ),
        (K::On, args) => (
            Kind::Incidence,
            match args {
                [] => Slot::Points,
                [first] if point(first) && matches!(site.following.first(), Some(Word(K::At))) => {
                    Slot::SplineLoci
                }
                [first] if point(first) => Slot::Loci,
                [first, Word(K::Supporting)] if point(first) => Slot::SupportingLoci,
                [first, path_token]
                    if point(first)
                        && path_kind(entities, path_token.text()) == Some(K::Spline) =>
                {
                    Slot::Keywords(&[K::At])
                }
                [first, path_token, Word(K::At), rest @ ..]
                    if point(first)
                        && path_kind(entities, path_token.text()) == Some(K::Spline) =>
                {
                    scalar(rest)
                }
                _ => Slot::None,
            },
        ),
        (K::Before, args) => (
            Kind::ArcOrder,
            match args {
                [] => Slot::Points,
                [first] if point(first) => Slot::Points,
                [a, b] if a != b && point(a) && point(b) => Slot::Keywords(&[K::On]),
                [a, b, Word(K::On)] if a != b && point(a) && point(b) => Slot::Arcs,
                _ => Slot::None,
            },
        ),
        (K::Length | K::Distance | K::Angle, args) => {
            let kind = match op {
                K::Length => Kind::Length,
                K::Distance => Kind::Distance,
                _ => Kind::Angle,
            };
            let (lhs, rhs) = split_target(args);
            let slot = if let Some((operator, rhs)) = rhs {
                if valid_measure(op, lhs, declarations) {
                    measure_target(rhs, op == K::Angle, operator, declarations)
                } else {
                    Slot::None
                }
            } else {
                measure_operands(op, lhs, &site.following, declarations)
            };
            (kind, slot)
        }
        (K::Left | K::Right, args) => (
            Kind::Distance,
            match args {
                [] => Slot::Points,
                [first] if point(first) => Slot::Keywords(&[K::Of]),
                [first, Word(K::Of)] if point(first) => Slot::Directions,
                _ => Slot::None,
            },
        ),
        (K::Along | K::Continue, args) => (
            if op == K::Along {
                Kind::Along
            } else {
                Kind::Continue
            },
            match args {
                [] => Slot::LinesOrArcs,
                [first] => match declared(first) {
                    Some(K::Line) => Slot::Lines,
                    Some(K::Arc) => Slot::Arcs,
                    _ => Slot::None,
                },
                _ => Slot::None,
            },
        ),
        (K::Symmetric, args) => (
            Kind::Symmetric,
            match args {
                [] => Slot::LinesArcsOrPoints,
                [first] => match declared(first) {
                    Some(K::Line) => Slot::Lines,
                    Some(K::Arc) => Slot::Arcs,
                    _ if point(first) => Slot::Points,
                    _ => Slot::None,
                },
                [a, b] if symmetric_pair(a, b, declarations) => {
                    Slot::Keywords(&[K::About, K::Around])
                }
                [a, b, Word(K::About)] if symmetric_pair(a, b, declarations) => Slot::Directions,
                [a, b, Word(K::Around)] if symmetric_pair(a, b, declarations) => Slot::Points,
                [a, b, Word(K::About), mirror]
                    if symmetric_paths(a, b, declarations) && direction(mirror) =>
                {
                    Slot::Keywords(&[K::Reversed])
                }
                [a, b, Word(K::Around), center]
                    if symmetric_paths(a, b, declarations) && point(center) =>
                {
                    Slot::Keywords(&[K::Reversed])
                }
                _ => Slot::None,
            },
        ),
        (K::Snap, args) => (
            Kind::Snap,
            if declarations.grid && !site.soft && point_list_prefix(args, point) {
                Slot::Points
            } else {
                Slot::None
            },
        ),
        (K::Smooth, args) => (
            Kind::Continuity,
            match args {
                [] => Slot::Splines,
                [first] if spline(first) => Slot::Splines,
                [first, second] if first != second && spline(first) && spline(second) => {
                    Slot::Keywords(&[K::Tangent, K::Derivative, K::Curvature])
                }
                _ => Slot::None,
            },
        ),
        (K::Refract, args) => (
            Kind::Refraction,
            match args {
                [] => Slot::Lines,
                [first] if line(first) => Slot::Lines,
                [a, b] if a != b && line(a) && line(b) => Slot::Keywords(&[K::At]),
                [a, b, Word(K::At)] if a != b && line(a) && line(b) => Slot::Points,
                [a, b, Word(K::At), hit] if a != b && line(a) && line(b) && point(hit) => {
                    Slot::Keywords(&[K::Across])
                }
                [a, b, Word(K::At), hit, Word(K::Across)]
                    if a != b && line(a) && line(b) && point(hit) =>
                {
                    Slot::Interface
                }
                [a, b, Word(K::At), hit, Word(K::Across), face]
                    if a != b
                        && line(a)
                        && line(b)
                        && point(hit)
                        && path_kind(entities, face.text()) == Some(K::Line)
                        && base_name(face.text()) != a.text()
                        && base_name(face.text()) != b.text() =>
                {
                    Slot::Keywords(&[K::Ratio])
                }
                [
                    a,
                    b,
                    Word(K::At),
                    hit,
                    Word(K::Across),
                    face,
                    Word(K::Ratio),
                    rest @ ..,
                ] if a != b
                    && line(a)
                    && line(b)
                    && point(hit)
                    && path_kind(entities, face.text()) == Some(K::Line)
                    && base_name(face.text()) != a.text()
                    && base_name(face.text()) != b.text() =>
                {
                    scalar(rest)
                }
                _ => Slot::None,
            },
        ),
        (K::Tangent | K::Gap, args) => (
            if op == K::Tangent {
                Kind::Tangent
            } else {
                Kind::Gap
            },
            contact(op == K::Tangent, args, &site.following, declarations),
        ),
        _ => return None,
    };
    Some(answer)
}

fn scalar(args: &[Token<'_>]) -> Slot {
    match args.last() {
        None | Some(Punct(S::Open | S::Add | S::Subtract | S::Multiply | S::Divide | S::Comma)) => {
            Slot::Parameters
        }
        _ => Slot::None,
    }
}

fn assignment(
    target: &str,
    operator: S,
    args: &[Token<'_>],
    declarations: &Declarations<'_>,
) -> Option<(Kind, Slot)> {
    let entities = &declarations.entities;
    if declarations.scope == Scope::Sketch {
        return None;
    }
    let rigid = declarations.scope == Scope::Rigid;
    if is_point_reference(entities, target) {
        if operator != S::Equal || (rigid && target == K::Origin.spelling()) {
            return None;
        }
        let slot = if args.is_empty() {
            Slot::FixedPose(K::Point)
        } else {
            scalar(args)
        };
        return Some((if rigid { Kind::Rigid } else { Kind::Fixed }, slot));
    }
    let kind = if let Some((name, property)) = Property::split(target) {
        let entity = entities.get(name).copied();
        match property {
            Property::X | Property::Y
                if !rigid && operator == S::Equal && is_point_reference(entities, name) =>
            {
                Kind::Coordinate
            }
            Property::Sweep
                if !rigid
                    && entity.is_some_and(|entity| {
                        entity.declaration == K::Arc || entity.ellipse_trim && operator == S::Equal
                    }) =>
            {
                Kind::Sweep
            }
            _ if entity.is_some_and(|entity| {
                entity.size_properties().contains(&property)
                    && (!rigid || entity.declaration == K::Circle && operator == S::Equal)
            }) =>
            {
                if rigid {
                    Kind::Rigid
                } else if property == Property::Diameter {
                    Kind::Diameter
                } else {
                    Kind::Radius
                }
            }
            _ => return None,
        }
    } else if !rigid
        && operator == S::Equal
        && entities
            .get(target)
            .is_some_and(|entity| matches!(entity.declaration, K::Line | K::Circle | K::Arc))
    {
        return Some((
            Kind::Fixed,
            match (entities[target].declaration, args) {
                (K::Circle, [Punct(S::Open), _, Punct(S::Comma), _, Punct(S::Close)]) => {
                    Slot::Keywords(&[K::Radius])
                }
                (
                    K::Arc,
                    [
                        Punct(S::Open),
                        _,
                        Punct(S::Comma),
                        _,
                        Punct(S::Close),
                        Punct(S::Line),
                        Punct(S::Open),
                        _,
                        Punct(S::Comma),
                        _,
                        Punct(S::Close),
                    ],
                ) => Slot::Keywords(&[K::Around]),
                (_, [.., Word(K::Radius)]) => Slot::Parameters,
                (kind, []) => Slot::FixedPose(kind),
                _ => scalar(args),
            },
        ));
    } else {
        return None;
    };
    let slot = if matches!(kind, Kind::Radius | Kind::Diameter) {
        measure_target(args, false, operator, declarations)
    } else {
        scalar(args)
    };
    Some((kind, slot))
}

fn split_target<'a, 't>(args: &'t [Token<'a>]) -> (&'t [Token<'a>], Option<(S, &'t [Token<'a>])>) {
    for (index, token) in args.iter().enumerate() {
        if let Punct(symbol @ (S::Equal | S::AtLeast | S::AtMost)) = token {
            return (&args[..index], Some((*symbol, &args[index + 1..])));
        }
    }
    (args, None)
}

fn measure_target(
    args: &[Token<'_>],
    angles: bool,
    operator: S,
    declarations: &Declarations<'_>,
) -> Slot {
    let args = match args {
        [_, Punct(S::Multiply), rest @ ..] if !angles => rest,
        _ => args,
    };
    match args {
        [] if !angles || operator == S::Equal => Slot::MeasureTarget { angles },
        [Word(op @ (K::Length | K::Distance)), rest @ ..] if !angles => {
            measure_operands(*op, rest, &[], declarations)
        }
        [Word(K::Angle), rest @ ..] if angles && operator == S::Equal => {
            // A comparison target accepts ordinary directions, not a contact angle.
            measure_operands(K::Angle, rest, &[Punct(S::Equal)], declarations)
        }
        _ => scalar(args),
    }
}

fn valid_measure(op: K, args: &[Token<'_>], declarations: &Declarations<'_>) -> bool {
    let entities = &declarations.entities;
    let point = |token: &Token<'_>| is_point_reference(entities, token.text());
    let direction = |token: &Token<'_>| direction(entities, token.text());
    match (op, args) {
        (K::Length, [path]) => entities
            .get(path.text())
            .is_some_and(|entity| matches!(entity.declaration, K::Line | K::Arc)),
        (K::Distance, [p]) => point(p),
        (K::Distance, [a, b]) => point(a) && (point(b) || direction(b)),
        (K::Distance, [a, b, Word(K::Along), axis]) => point(a) && point(b) && direction(axis),
        (K::Angle, [a]) => direction(a),
        (K::Angle, [a, b]) => direction(a) && direction(b),
        (K::Angle, [a, b, Word(K::At), p]) => {
            path(entities, a.text()).is_some() && path(entities, b.text()).is_some() && point(p)
        }
        _ => false,
    }
}

fn measure_operands(
    op: K,
    args: &[Token<'_>],
    following: &[Token<'_>],
    declarations: &Declarations<'_>,
) -> Slot {
    let entities = &declarations.entities;
    let point = |token: &Token<'_>| is_point_reference(entities, token.text());
    let direction_only = matches!(
        following,
        [Punct(S::Equal | S::AtLeast | S::AtMost), ..]
            | [_, Punct(S::Equal | S::AtLeast | S::AtMost), ..]
    );
    match (op, args) {
        (K::Length, []) => Slot::LinesOrArcs,
        (K::Distance, []) => Slot::Points,
        (K::Distance, [first]) if point(first) => Slot::PointsOrDirections,
        (K::Distance, [a, b]) if point(a) && point(b) => Slot::Keywords(&[K::Along]),
        (K::Distance, [a, b, Word(K::Along)]) if point(a) && point(b) => Slot::Directions,
        (K::Angle, []) if direction_only => Slot::Directions,
        (K::Angle, []) => Slot::Loci,
        (K::Angle, [first]) if direction_only && direction(entities, first.text()) => {
            Slot::Directions
        }
        (K::Angle, [first]) if !direction_only && path(entities, first.text()).is_some() => {
            Slot::Loci
        }
        (K::Angle, [a, b])
            if path(entities, a.text()).is_some() && path(entities, b.text()).is_some() =>
        {
            Slot::Keywords(&[K::At])
        }
        (K::Angle, [a, b, Word(K::At)])
            if path(entities, a.text()).is_some() && path(entities, b.text()).is_some() =>
        {
            Slot::Points
        }
        _ => Slot::None,
    }
}

fn direction(entities: &HashMap<&str, DeclarationKind>, name: &str) -> bool {
    matches!(name, "X" | "Y")
        || entities
            .get(name)
            .is_some_and(|entity| entity.declaration == K::Line)
}

fn point_list_prefix(args: &[Token<'_>], point: impl Fn(&Token<'_>) -> bool) -> bool {
    let (pairs, remainder) = args.as_chunks::<2>();
    remainder.is_empty()
        && pairs
            .iter()
            .all(|[operand, comma]| point(operand) && *comma == Punct(S::Comma))
}

fn symmetric_paths(a: &Token<'_>, b: &Token<'_>, declarations: &Declarations<'_>) -> bool {
    let get = |token: &Token<'_>| {
        declarations
            .entities
            .get(token.text())
            .map(|entity| entity.declaration)
    };
    matches!(
        (get(a), get(b)),
        (Some(K::Line), Some(K::Line)) | (Some(K::Arc), Some(K::Arc))
    )
}

fn symmetric_pair(a: &Token<'_>, b: &Token<'_>, declarations: &Declarations<'_>) -> bool {
    symmetric_paths(a, b, declarations)
        || (is_point_reference(&declarations.entities, a.text())
            && is_point_reference(&declarations.entities, b.text()))
}

fn base_name(name: &str) -> &str {
    Property::split(name).map_or(name, |(name, _)| name)
}

fn path_kind(entities: &HashMap<&str, DeclarationKind>, name: &str) -> Option<K> {
    if let Some((base, Property::Support)) = Property::split(name) {
        let kind = entities.get(base)?.declaration;
        return (!matches!(kind, K::Point | K::Circle)).then_some(kind);
    }
    if let Some(axis @ (K::XAxis | K::YAxis)) = K::parse(name) {
        return Some(axis);
    }
    let kind = entities.get(name)?.declaration;
    (kind != K::Point).then_some(kind)
}

fn path(entities: &HashMap<&str, DeclarationKind>, name: &str) -> Option<ContactPath> {
    contact_path(path_kind(entities, name)?)
}

fn contact_path(kind: K) -> Option<ContactPath> {
    Some(match kind {
        K::Line => ContactPath::Line,
        K::Circle => ContactPath::Circle,
        K::Arc => ContactPath::Arc,
        K::Ellipse | K::Parabola | K::Hyperbola | K::Spline => ContactPath::Curve,
        K::XAxis | K::YAxis => ContactPath::Axis,
        _ => return None,
    })
}

fn contact(
    tangent: bool,
    args: &[Token<'_>],
    following: &[Token<'_>],
    declarations: &Declarations<'_>,
) -> Slot {
    let (args, rhs) = split_target(args);
    let entities = &declarations.entities;
    let (legacy, args) = match args {
        [Word(K::Supporting), rest @ ..] if path(entities, K::Supporting.spelling()).is_none() => {
            (true, rest)
        }
        _ => (false, args),
    };
    let (first, second, tail) = match args {
        [] => (None, None, &[][..]),
        [a] => (path(entities, a.text()), None, &[][..]),
        [a, b, tail @ ..] if base_name(a.text()) != base_name(b.text()) => {
            (path(entities, a.text()), path(entities, b.text()), tail)
        }
        _ => return Slot::None,
    };
    if (!args.is_empty() && first.is_none()) || (args.len() >= 2 && second.is_none()) {
        return Slot::None;
    }
    if args.len() < 2 {
        if rhs.is_some() {
            return Slot::None;
        }
        return Slot::Contact(ContactSlot {
            tangent,
            legacy,
            first,
            suffix: match following.first() {
                Some(Word(K::Left | K::Right)) => Some(ContactForm::Side),
                Some(Word(K::External | K::Internal)) => Some(ContactForm::Branch),
                Some(Word(K::At)) => Some(ContactForm::CurveAt),
                _ => None,
            },
            has_curve: declarations
                .entities
                .values()
                .any(|entity| contact_path(entity.declaration) == Some(ContactPath::Curve)),
        });
    }
    let Some(form) = first
        .zip(second)
        .and_then(|(a, b)| a.pair(b, tangent, legacy))
    else {
        return Slot::None;
    };
    let (qualified, rest) = match (form, tail) {
        (ContactForm::Side, [Word(K::Left | K::Right), rest @ ..])
        | (ContactForm::Branch, [Word(K::External | K::Internal), rest @ ..]) => (true, rest),
        _ => (false, tail),
    };
    if let Some((operator, rhs)) = rhs {
        return if !tangent && rest.is_empty() && (qualified || form != ContactForm::Branch) {
            if operator == S::Equal {
                scalar(rhs)
            } else {
                measure_target(rhs, false, operator, declarations)
            }
        } else {
            Slot::None
        };
    }
    match (form, qualified, rest) {
        (ContactForm::Branch, false, []) => Slot::Keywords(&[K::External, K::Internal]),
        (ContactForm::Side, false, []) if tangent => Slot::Keywords(&[K::Left, K::Right, K::At]),
        (ContactForm::Side, false, []) => Slot::Keywords(&[K::Left, K::Right]),
        (ContactForm::Side | ContactForm::Branch, true, []) | (ContactForm::CurveAt, _, [])
            if tangent =>
        {
            Slot::Keywords(&[K::At])
        }
        (ContactForm::Side | ContactForm::CurveAt, _, [Word(K::At)])
        | (ContactForm::Branch, true, [Word(K::At)])
            if tangent =>
        {
            Slot::Points
        }
        _ => Slot::None,
    }
}

impl Slot {
    pub(super) fn accepts_path(self, declaration: K, support: bool) -> bool {
        let axis = matches!(declaration, K::XAxis | K::YAxis);
        let may_support = !matches!(declaration, K::Circle | K::XAxis | K::YAxis);
        match self {
            Self::Lines | Self::LinesOrPoints => declaration == K::Line && !support,
            Self::LinesOrArcs | Self::LinesArcsOrPoints => {
                matches!(declaration, K::Line | K::Arc) && !support
            }
            Self::Loci => !support || may_support,
            Self::SupportingLoci => declaration != K::Circle && !support,
            Self::SplineLoci => declaration == K::Spline,
            Self::Arcs => declaration == K::Arc && !support,
            Self::Directions | Self::PointsOrDirections => {
                (declaration == K::Line || axis) && !support
            }
            Self::ExtendedTarget => matches!(declaration, K::Line | K::Circle | K::Arc) && !support,
            Self::Splines => declaration == K::Spline && !support,
            Self::Interface => declaration == K::Line,
            Self::Contact(slot) => contact_path(declaration)
                .is_some_and(|candidate| (!support || may_support) && slot.accepts(candidate)),
            _ => false,
        }
    }
}

impl ContactSlot {
    fn accepts(self, candidate: ContactPath) -> bool {
        use ContactPath::*;
        let Some(first) = self.first else {
            return match candidate {
                Line | Arc | Circle => true,
                Curve => self.tangent && !self.legacy,
                Axis => self.tangent && !self.legacy && self.has_curve,
            };
        };
        first
            .pair(candidate, self.tangent, self.legacy)
            .is_some_and(|form| {
                self.suffix.is_none_or(|suffix| {
                    form == suffix || (suffix == ContactForm::CurveAt && form == ContactForm::Side)
                })
            })
    }
}

pub(super) fn excluded(site: &ConstraintOperandSite<'_>, name: &str) -> bool {
    use Operation::*;
    let args = site.arguments.as_slice();
    match (site.operation, args) {
        (Keyword(K::Before | K::Along | K::Continue | K::Smooth), [first]) => name == first.text(),
        (Keyword(K::Snap), _) => args.iter().any(|token| token.text() == name),
        (Keyword(K::Refract), [ray]) => ray.text() == name,
        (Keyword(K::Refract), [a, b, Word(K::At), _, Word(K::Across)]) => {
            a.text() == base_name(name) || b.text() == base_name(name)
        }
        (Keyword(K::Tangent | K::Gap), [first] | [Word(K::Supporting), first]) => {
            base_name(first.text()) == base_name(name)
        }
        (Derived(K::Extended, target), [guide, Punct(S::Comma)]) => {
            name == target || name == guide.text()
        }
        _ => false,
    }
}
