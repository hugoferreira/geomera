use super::{SourceEntity as Entity, SourceSpan, locus_entity, measured_entities, point_entity};
use crate::Relation;
use crate::dimensions::{AngularMeasure, DimensionMeasure};
use crate::planar::{
    Angle, AngleTarget, ExtensionGuide, ExtensionTarget, Gap, Measure, Planar, Pose, RoundCurve,
    Symmetry,
};
use crate::syntax::{Keyword, Property, Token, tokens};
use std::collections::HashMap;
use std::ops::Range;

macro_rules! constraint_kinds {
    ($($kind:ident => $label:literal),+ $(,)?) => {
        /// Kind of source relation used for presentation and filtering.
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
        pub enum ConstraintKind { $($kind),+ }

        impl ConstraintKind {
            pub const ALL: &'static [Self] = &[$(Self::$kind),+];

            pub fn label(self) -> &'static str {
                match self { $(Self::$kind => $label),+ }
            }
        }
    };
}

constraint_kinds! {
    Fixed => "Fixed geometry",
    Rigid => "Rigid group",
    Coincident => "Coincident",
    Midpoint => "Midpoint",
    Incidence => "Point on geometry",
    Along => "Along guide",
    ArcFrom => "Arc from guide",
    ArcOrder => "Arc order",
    Continue => "Continuation",
    Extended => "Extended point",
    Horizontal => "Horizontal",
    Vertical => "Vertical",
    Coordinate => "Coordinate",
    Parallel => "Parallel",
    Perpendicular => "Perpendicular",
    Collinear => "Collinear",
    Symmetric => "Symmetric",
    Length => "Length",
    Distance => "Distance",
    Radius => "Radius",
    Diameter => "Diameter",
    Angle => "Angle",
    Sweep => "Arc sweep",
    Snap => "On grid",
    Gap => "Clearance",
    Tangent => "Tangent",
    Continuity => "Spline continuity",
    Refraction => "Refraction",
}

/// A typed relation and the ranges from which it was declared.
#[derive(Debug)]
pub struct ConstraintSource {
    pub statement: SourceSpan,
    pub kind: ConstraintKind,
    pub soft: bool,
    pub disabled: bool,
    pub entities: Vec<Entity>,
    members: Vec<SourceSpan>,
}

impl ConstraintSource {
    pub(super) fn new(
        constraint: &crate::Constraint,
        statement: SourceSpan,
        members: Vec<SourceSpan>,
        text: &str,
        names: &HashMap<String, Entity>,
    ) -> Self {
        let relation = &constraint.relation;
        let (mut kind, mut entities) = operands(relation);
        let prefixes = usize::from(constraint.soft) + usize::from(constraint.disabled);
        let mut operands = tokens(text).map(|(token, _)| token).skip(prefixes);
        let operation = operands.next();
        // Lowering shares a solver relation between these source forms.
        kind = match (kind, operation) {
            (ConstraintKind::Coordinate, Some(Token::Word(Keyword::Horizontal))) => {
                ConstraintKind::Horizontal
            }
            (ConstraintKind::Coordinate, Some(Token::Word(Keyword::Vertical))) => {
                ConstraintKind::Vertical
            }
            (ConstraintKind::Diameter, Some(token))
                if matches!(
                    Property::circle_size(token.text()),
                    Some((_, Property::Radius))
                ) =>
            {
                ConstraintKind::Radius
            }
            (kind, _) => kind,
        };
        // Fixed poses and line symmetry expand named geometry into point operands.
        // Retain the typed IDs of the shapes the author named.
        let shapes = match (relation, operation) {
            (Relation::Planar(Planar::Fixed(_)), name) => [name, None],
            (Relation::Planar(Planar::Symmetric(..)), Some(Token::Word(Keyword::Symmetric))) => {
                [operands.next(), operands.next()]
            }
            _ => [None, None],
        };
        for entity in shapes
            .into_iter()
            .flatten()
            .filter_map(|name| names.get(name.text()))
        {
            if !entities.contains(entity) {
                entities.push(*entity);
            }
        }
        Self {
            statement,
            kind,
            soft: constraint.soft,
            disabled: constraint.disabled,
            entities,
            members,
        }
    }

    pub(super) fn covers(&self, line: usize, bytes: &Range<usize>) -> bool {
        std::iter::once(&self.statement)
            .chain(&self.members)
            .any(|range| {
                range.line == line
                    && range.bytes.start <= bytes.start
                    && bytes.end <= range.bytes.end
            })
    }
}

fn operands(relation: &Relation) -> (ConstraintKind, Vec<Entity>) {
    use ConstraintKind as Kind;
    use Relation as R;

    let mut entities = Vec::new();
    let mut push = |candidate: Option<Entity>| {
        if let Some(entity) = candidate
            && !entities.contains(&entity)
        {
            entities.push(entity);
        }
    };
    let kind = match *relation {
        R::Fix(point, _) => {
            push(Some(Entity::Point(point)));
            Kind::Fixed
        }
        R::Horizontal(line) | R::Vertical(line) | R::Length(line, _) | R::MinLength(line, _) => {
            push(Some(Entity::Line(line)));
            match relation {
                R::Horizontal(_) => Kind::Horizontal,
                R::Vertical(_) => Kind::Vertical,
                _ => Kind::Length,
            }
        }
        R::Parallel(a, b) | R::Perpendicular(a, b) => {
            [a, b]
                .map(Entity::Line)
                .map(Some)
                .into_iter()
                .for_each(&mut push);
            if matches!(relation, R::Parallel(..)) {
                Kind::Parallel
            } else {
                Kind::Perpendicular
            }
        }
        R::Midpoint(circle, a, b) => {
            [Entity::Circle(circle), Entity::Point(a), Entity::Point(b)]
                .map(Some)
                .into_iter()
                .for_each(&mut push);
            Kind::Midpoint
        }
        R::Center(circle, point) => {
            push(Some(Entity::Circle(circle)));
            push(Some(Entity::Point(point)));
            Kind::Coincident
        }
        R::Diameter(index, _) => {
            push(Some(Entity::Circle(index)));
            Kind::Diameter
        }
        R::Snap(ref points) => {
            points.iter().copied().map(point_entity).for_each(&mut push);
            Kind::Snap
        }
        R::Planar(ref planar) => planar_operands(planar, &mut push),
    };
    (kind, entities)
}

fn planar_operands(planar: &Planar, push: &mut impl FnMut(Option<Entity>)) -> ConstraintKind {
    use ConstraintKind as Kind;
    use Planar as P;

    match *planar {
        P::FixPoint(point, _) => {
            push(point_entity(point));
            Kind::Fixed
        }
        P::Fixed(ref pose) => {
            pose_operands(pose, push);
            Kind::Fixed
        }
        P::Rigid(ref rigid) => {
            pose_operands(&rigid.pose, push);
            Kind::Rigid
        }
        P::Coincident(a, b) | P::CoordinateDifference(_, a, b, _) => {
            [a, b].map(point_entity).into_iter().for_each(push);
            match planar {
                P::Coincident(..) => Kind::Coincident,
                _ => Kind::Coordinate,
            }
        }
        P::Midpoint(point, a, b) | P::CollinearPoints(point, a, b) => {
            [point, a, b].map(point_entity).into_iter().for_each(push);
            if matches!(planar, P::Midpoint(..)) {
                Kind::Midpoint
            } else {
                Kind::Collinear
            }
        }
        P::ArcMidpoint(point, arc) => {
            push(point_entity(point));
            push(Some(Entity::Arc(arc)));
            Kind::Midpoint
        }
        P::IntrinsicCurve(curve) | P::CurveSweep(curve, _) => {
            push(Some(Entity::Curve(curve)));
            Kind::Sweep
        }
        P::EllipseFocus(point, curve, _) | P::HyperbolaFocus(point, curve, _) => {
            push(point_entity(point));
            push(Some(Entity::Curve(curve)));
            Kind::Incidence
        }
        P::SplineAt(point, curve, _, _) => {
            push(point_entity(point));
            push(Some(Entity::Curve(curve)));
            Kind::Incidence
        }
        P::SmoothSplines(first, second, _) => {
            push(Some(Entity::Curve(first)));
            push(Some(Entity::Curve(second)));
            Kind::Continuity
        }
        P::CurveTangent(a, b, p) => {
            push(locus_entity(a));
            push(locus_entity(b));
            push(point_entity(p));
            Kind::Tangent
        }
        P::CircularArc { index: arc, .. } | P::Sweep(arc, _) | P::SweepBound(arc, _, _) => {
            push(Some(Entity::Arc(arc)));
            Kind::Sweep
        }
        P::ArcBefore(a, b, arc) => {
            push(point_entity(a));
            push(point_entity(b));
            push(Some(Entity::Arc(arc)));
            Kind::ArcOrder
        }
        P::ArcFrom(part, guide) | P::ArcAlong(part, guide) => {
            push(Some(Entity::Arc(part)));
            push(Some(Entity::Arc(guide)));
            if matches!(planar, P::ArcFrom(..)) {
                Kind::ArcFrom
            } else {
                Kind::Along
            }
        }
        P::LineAlong(part, guide) => {
            for line in [part, guide] {
                push(Some(Entity::Line(line)));
            }
            Kind::Along
        }
        P::Extended { hit, guide, target } => {
            push(point_entity(hit));
            push(Some(match guide {
                ExtensionGuide::Line(index) => Entity::Line(index),
                ExtensionGuide::Arc(index) => Entity::Arc(index),
            }));
            push(match target {
                ExtensionTarget::Point(point) => point_entity(point),
                ExtensionTarget::Path(locus) => locus_entity(locus),
            });
            Kind::Extended
        }
        P::LineContinue(part, guide) => {
            push(Some(Entity::Line(part)));
            push(Some(Entity::Line(guide)));
            Kind::Continue
        }
        P::ArcContinue(part, guide) => {
            push(Some(Entity::Arc(part)));
            push(Some(Entity::Arc(guide)));
            Kind::Continue
        }
        P::On(point, locus) => {
            push(point_entity(point));
            push(locus_entity(locus));
            Kind::Incidence
        }
        P::CollinearLines(a, b) => {
            [a, b]
                .map(Entity::Line)
                .map(Some)
                .into_iter()
                .for_each(push);
            Kind::Collinear
        }
        P::Symmetric(ref pairs, symmetry) => {
            for &(a, b) in pairs {
                push(point_entity(a));
                push(point_entity(b));
            }
            push(symmetry_entity(symmetry));
            Kind::Symmetric
        }
        P::ArcSymmetric {
            first,
            second,
            symmetry,
            ..
        } => {
            push(Some(Entity::Arc(first)));
            push(Some(Entity::Arc(second)));
            push(symmetry_entity(symmetry));
            Kind::Symmetric
        }
        P::Measure(measure, target)
        | P::Bound(crate::planar::BoundSubject::Measure(measure), _, target) => {
            for measure in std::iter::once(measure).chain(target.measure) {
                measured_entities(DimensionMeasure::Linear(measure))
                    .into_iter()
                    .map(Some)
                    .for_each(&mut *push);
            }
            match measure {
                Measure::Length(_) | Measure::ArcLength(_) => Kind::Length,
                Measure::Radius(_)
                | Measure::ArcRadius(_)
                | Measure::EllipseAxis(..)
                | Measure::ConicSize(..) => Kind::Radius,
                Measure::Diameter(_) | Measure::ArcDiameter(_) => Kind::Diameter,
                _ => Kind::Distance,
            }
        }
        P::Angle(..) | P::ContactAngle(..) | P::AngleBound(..) | P::ContactAngleBound(..) => {
            let (angle, target) = match *planar {
                P::Angle(angle, target) => (angle, Some(target)),
                P::AngleBound(angle, _, _) => (angle, None),
                P::ContactAngle(from, to, point, target) => {
                    push(point_entity(point));
                    (Angle { from, to }, Some(target))
                }
                P::ContactAngleBound(from, to, point, _, _) => {
                    push(point_entity(point));
                    (Angle { from, to }, None)
                }
                _ => unreachable!(),
            };
            for direction in std::iter::once(angle).chain(match target {
                Some(AngleTarget::Angle(angle)) => Some(angle),
                _ => None,
            }) {
                measured_entities(DimensionMeasure::Angular(AngularMeasure::Angle(direction)))
                    .into_iter()
                    .map(Some)
                    .for_each(&mut *push);
            }
            Kind::Angle
        }
        P::Refract(refraction) => {
            push(Some(Entity::Line(refraction.incident)));
            push(Some(Entity::Line(refraction.refracted)));
            push(point_entity(refraction.contact));
            let interface = match refraction.interface {
                crate::planar::RefractionInterface::Segment(index)
                | crate::planar::RefractionInterface::SupportingLine(index) => index,
            };
            push(Some(Entity::Line(interface)));
            Kind::Refraction
        }
        P::Gap(pair, _)
        | P::Tangent { pair, .. }
        | P::Bound(crate::planar::BoundSubject::Gap(pair), _, _) => {
            pair_entities(pair)
                .map(Some)
                .into_iter()
                .for_each(&mut *push);
            if let P::Bound(_, _, target) = *planar
                && let Some(measure) = target.measure
            {
                measured_entities(DimensionMeasure::Linear(measure))
                    .into_iter()
                    .map(Some)
                    .for_each(&mut *push);
            }
            if let P::Tangent { contact, .. } = *planar {
                push(contact.and_then(point_entity));
                Kind::Tangent
            } else {
                Kind::Gap
            }
        }
    }
}

fn pose_operands(pose: &Pose, push: &mut impl FnMut(Option<Entity>)) {
    for &(point, _) in &pose.points {
        push(point_entity(point));
    }
    for &(circle, _) in &pose.radii {
        push(Some(Entity::Circle(circle)));
    }
}

fn symmetry_entity(symmetry: Symmetry) -> Option<Entity> {
    match symmetry {
        Symmetry::Mirror(locus) => locus_entity(locus),
        Symmetry::Central(point) => point_entity(point),
    }
}

fn pair_entities(pair: Gap) -> [Entity; 2] {
    match pair {
        Gap::Lines { first, second } => [Entity::Line(first), Entity::Line(second)],
        Gap::LineCircle { line, circle, .. } => [Entity::Line(line), Entity::Circle(circle)],
        Gap::Circles { first, second, .. } => [Entity::Circle(first), Entity::Circle(second)],
        Gap::LineArc { line, arc, .. } => [Entity::Line(line), Entity::Arc(arc)],
        Gap::Curves { first, second, .. } => [first, second].map(|curve| match curve {
            RoundCurve::Circle(index) => Entity::Circle(index),
            RoundCurve::Arc(index) | RoundCurve::SupportingArc(index) => Entity::Arc(index),
        }),
    }
}
