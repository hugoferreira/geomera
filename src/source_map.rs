//! Source identities for consumers that present a sketch beside its solved geometry.

use crate::curve_geometry::CurveDefinition;
use crate::dimensions::{AngularMeasure, DimensionMeasure};
use crate::planar::{Axis, Direction, Locus, Measure, PointRef};
use crate::syntax::{self, Property, Symbol, Token, rhs_start};
use crate::{DimensionDriver, DimensionId, Planar, Relation, Sketch};
use std::{collections::HashMap, ops::Range};

mod constraints;
pub use constraints::{ConstraintKind, ConstraintSource};

/// Byte columns and token offsets within the parser's 64 KiB source limit.
#[derive(Clone, Copy)]
pub(crate) struct RowRange {
    start: u16,
    end: u16,
}

impl RowRange {
    pub(crate) fn new(range: Range<usize>) -> Self {
        debug_assert!(u16::try_from(range.end).is_ok());
        Self {
            start: range.start as u16,
            end: range.end as u16,
        }
    }

    pub(crate) fn indices(self) -> Range<usize> {
        usize::from(self.start)..usize::from(self.end)
    }
}

/// An entity's index in the corresponding array of the sketch and solved geometry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceEntity {
    Point(usize),
    Line(usize),
    Circle(usize),
    Arc(usize),
    Curve(usize),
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

impl DimensionTarget {
    pub(crate) fn driver(&self) -> DimensionDriver {
        DimensionDriver {
            constraint_line: self.statement.line + 1,
            literal: self.literal,
            soft: self.soft,
        }
    }
}

/// Source of an absolute target for one coordinate of a declared point.
#[derive(Debug)]
pub struct PointPositionTarget {
    pub statement: SourceSpan,
    /// The number that sets the coordinate, when present in the sketch source.
    pub literal: Option<SourceSpan>,
}

/// Absolute targets for a point, in source order on each axis.
#[derive(Debug, Default)]
pub struct PointPositionSource {
    pub x: Vec<PointPositionTarget>,
    pub y: Vec<PointPositionTarget>,
}

/// Where to insert a new constraint in the current source.
#[derive(Debug, Clone, Copy)]
pub struct ConstraintInsertion {
    /// Zero-based line after which to insert.
    pub after_line: usize,
    /// Indentation of a new block header, if the sketch has no constraint block.
    pub header_indent: Option<usize>,
    pub row_indent: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SketchMobility {
    pub points: Vec<[bool; 2]>,
    pub circles: Vec<[bool; 3]>,
    pub arc_sweeps: Vec<bool>,
    pub curve_sweeps: Vec<bool>,
}

/// Links from source declarations and their entity references to the validated sketch.
#[derive(Debug, Default)]
pub struct SourceMap {
    declarations: Vec<(SourceEntity, SourceSpan)>,
    references: Vec<(SourceEntity, SourceSpan)>,
    dimensions: Vec<DimensionSource>,
    constraints: Vec<ConstraintSource>,
    point_positions: HashMap<usize, PointPositionSource>,
    ellipse_drag_axes: HashMap<usize, [bool; 2]>,
    grid_points: Vec<bool>,
    soft_origins: HashMap<usize, SourceSpan>,
    pub(crate) constraint_insertion: Option<ConstraintInsertion>,
    pub(crate) mobility: SketchMobility,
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

    /// Find dimensions whose render rows or driving values cover this byte range.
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
                    .is_some_and(|target| covers(&target.value))
        })
    }

    /// Find the constraint at a source selection, including a rigid group member.
    pub fn constraint_at(&self, line: usize, bytes: Range<usize>) -> Option<&ConstraintSource> {
        self.constraints
            .iter()
            .find(|constraint| constraint.covers(line, &bytes))
    }

    /// List source constraints in their original order.
    pub fn constraints(&self) -> &[ConstraintSource] {
        &self.constraints
    }

    /// Coordinate axes available to an ellipse tip whose perpendicular axis is fixed.
    pub fn ellipse_drag_axes(&self, point: usize) -> [bool; 2] {
        self.ellipse_drag_axes
            .get(&point)
            .copied()
            .unwrap_or([true; 2])
    }

    pub(crate) fn map_ellipse_drag_axes(&mut self, sketch: &Sketch) {
        let frames = sketch
            .curves
            .iter()
            .filter_map(|curve| match curve.definition {
                CurveDefinition::Ellipse {
                    center,
                    major,
                    minor,
                } => Some((center, major, minor)),
                _ => None,
            });
        if frames.clone().next().is_none() {
            return;
        }
        let locks: HashMap<_, _> = sketch
            .active_constraints()
            .filter(|constraint| !constraint.soft)
            .flat_map(|constraint| constraint.relation.point_locks())
            .filter_map(|(reference, position)| match reference {
                PointRef::Point(point) => Some((point, position)),
                _ => None,
            })
            .collect();
        for (center, major, minor) in frames {
            let Some(center) = locks.get(&center) else {
                continue;
            };
            for (tip, other) in [(major, minor), (minor, major)] {
                let Some(other) = locks.get(&other) else {
                    continue;
                };
                let axes = [center.x == other.x, center.y == other.y];
                // A fixed horizontal axis leaves vertical movement on the
                // other tip, and vice versa. Oblique frames use the regular solve.
                if axes[0] != axes[1] {
                    let available = self.ellipse_drag_axes.entry(tip).or_insert([true; 2]);
                    available[0] &= axes[0];
                    available[1] &= axes[1];
                }
            }
        }
    }

    /// Whether a hard lattice constraint reaches this declared point.
    pub fn is_grid_point(&self, point: usize) -> bool {
        self.grid_points.get(point) == Some(&true)
    }

    pub(crate) fn map_grid_points(&mut self, sketch: &Sketch) {
        if !sketch.has_grid_constraints() {
            return;
        }
        let vertices = crate::planar::coincident_vertices(sketch);
        let mut snapped = vec![false; vertices.len()];
        for row in sketch.active_constraints() {
            if let Relation::Snap(points) = &row.relation {
                for &point in points {
                    snapped[vertices[point.slot(sketch)]] = true;
                }
            }
        }
        self.grid_points = vertices[..sketch.points.len()]
            .iter()
            .map(|&vertex| snapped[vertex])
            .collect();
    }

    /// Find a declared point's absolute coordinate targets by its entity index.
    /// Multiple targets on an axis make an edit to that axis ambiguous.
    pub fn point_position(&self, point: usize) -> Option<&PointPositionSource> {
        self.point_positions.get(&point)
    }

    /// A soft position target written as `origin`, unique on at least one axis.
    pub fn soft_origin_target(&self, point: usize) -> Option<&SourceSpan> {
        let position = self.point_position(point)?;
        (position.x.len() == 1 || position.y.len() == 1)
            .then(|| self.soft_origins.get(&point))
            .flatten()
    }

    /// Insertion site for a new top-level constraint row.
    pub fn constraint_insertion(&self) -> Option<ConstraintInsertion> {
        self.constraint_insertion
    }

    /// Axes with motion in the local hard-equality null space of the preview.
    pub fn point_mobility(&self, point: usize) -> [bool; 2] {
        self.mobility.points.get(point).copied().unwrap_or_default()
    }

    /// Whether a circle's center X, center Y, and radius can vary locally.
    pub fn circle_mobility(&self, circle: usize) -> [bool; 3] {
        self.mobility
            .circles
            .get(circle)
            .copied()
            .unwrap_or_default()
    }

    /// Whether an arc's sweep can vary locally.
    pub fn arc_sweep_mobility(&self, arc: usize) -> bool {
        self.mobility
            .arc_sweeps
            .get(arc)
            .copied()
            .unwrap_or_default()
    }

    /// Whether the curve's trim sweep has a local degree of freedom.
    pub fn curve_sweep_mobility(&self, curve: usize) -> bool {
        self.mobility
            .curve_sweeps
            .get(curve)
            .copied()
            .unwrap_or_default()
    }

    pub(crate) fn map_constraint(
        &mut self,
        constraint: &crate::Constraint,
        statement: &SourceSpan,
        members: Vec<SourceSpan>,
        tokens: &[Token<'_>],
        spans: &[RowRange],
        names: &HashMap<&str, SourceEntity>,
    ) {
        if !constraint.disabled {
            self.map_point_position(
                &constraint.relation,
                statement,
                tokens,
                spans,
                constraint.soft,
            );
        }
        let constraint =
            ConstraintSource::new(constraint, statement.clone(), members, tokens, names);
        // A point declared at an intersection lowers to two incidence
        // relations. The editor selects their shared source statement.
        if let Some(previous) = self.constraints.last_mut()
            && previous.statement == constraint.statement
        {
            for entity in constraint.entities {
                if !previous.entities.contains(&entity) {
                    previous.entities.push(entity);
                }
            }
        } else {
            self.constraints.push(constraint);
        }
    }

    fn map_point_position(
        &mut self,
        relation: &Relation,
        statement: &SourceSpan,
        tokens: &[Token<'_>],
        spans: &[RowRange],
        soft: bool,
    ) {
        let start = rhs_start(tokens);
        let rhs = || tokens.iter().copied().zip(spans).skip(start);
        let literal = |(token, bytes): (Token<'_>, &RowRange)| {
            token.text().parse::<f64>().ok().map(|_| bytes.indices())
        };
        let coordinate_pairs = || {
            let mut remaining = tokens.get(start..).unwrap_or_default();
            std::iter::from_fn(move || {
                let tuple = remaining
                    .iter()
                    .position(|token| *token == Token::Punct(Symbol::Open))?;
                let tuple_start = tokens.len() - remaining.len() + tuple;
                let ([x, y], tail) = syntax::coordinate_tuple(&tokens[tuple_start..])?;
                remaining = tail;
                let literal_at = |value: &[Token<'_>], index| {
                    let [token] = value else { return None };
                    literal((*token, spans.get(index)?))
                };
                Some([
                    literal_at(x, tuple_start + 1),
                    literal_at(y, tuple_start + x.len() + 2),
                ])
            })
        };
        let mut target = |point, axis, bytes: Option<Range<usize>>| {
            let position = self.point_positions.entry(point).or_default();
            let targets = match axis {
                Axis::X => &mut position.x,
                Axis::Y => &mut position.y,
            };
            targets.push(PointPositionTarget {
                statement: statement.clone(),
                literal: bytes.map(|bytes| SourceSpan {
                    line: statement.line,
                    bytes,
                }),
            });
        };
        match relation {
            Relation::Fix(point, _) => {
                let [x, y] = coordinate_pairs().next().unwrap_or_default();
                target(*point, Axis::X, x);
                target(*point, Axis::Y, y);
                if soft
                    && let Some((_, bytes)) = rhs()
                        .next()
                        .filter(|(token, _)| *token == Token::Word(syntax::Keyword::Origin))
                {
                    self.soft_origins.insert(
                        *point,
                        SourceSpan {
                            line: statement.line,
                            bytes: bytes.indices(),
                        },
                    );
                }
            }
            Relation::Planar(Planar::CoordinateDifference(
                axis,
                PointRef::Origin,
                PointRef::Point(point),
                _,
            )) => {
                let mut tokens = rhs();
                let value = tokens.next().and_then(literal);
                target(*point, *axis, value.filter(|_| tokens.next().is_none()));
            }
            Relation::Planar(Planar::CoordinateDifference(
                axis,
                PointRef::Point(point),
                PointRef::Origin,
                _,
            )) => target(*point, *axis, None),
            Relation::Planar(Planar::Fixed(pose)) => {
                let mut coordinates = coordinate_pairs();
                // An arc stores its center first in the pose and writes it last in source.
                let points = &pose.points;
                let center_first = usize::from(points.len() == 3);
                for (reference, _) in points[center_first..].iter().chain(&points[..center_first]) {
                    let [x, y] = coordinates.next().unwrap_or_default();
                    if let PointRef::Point(point) = reference {
                        target(*point, Axis::X, x);
                        target(*point, Axis::Y, y);
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn map_dimensions(
        &mut self,
        sketch: &Sketch,
        annotation_span: impl Fn(usize) -> SourceSpan,
        targets: &[(DimensionMeasure, DimensionTarget)],
    ) {
        if !sketch.render.dimensions {
            return;
        }
        let source_of =
            |id, measure, annotation, target: Option<&DimensionTarget>| DimensionSource {
                id,
                annotation,
                target: target.cloned(),
                entities: measured_entities(measure),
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
                    SourceEntity::Point(_) | SourceEntity::Curve(_) => continue,
                };
                if sketch.render.construction || !construction {
                    let measure = DimensionMeasure::Linear(measure);
                    self.dimensions.push(source_of(
                        DimensionId::Automatic(entity),
                        measure,
                        None,
                        unique_dimension_target(targets, measure),
                    ));
                }
            }
        } else {
            for annotation in &sketch.dimension_annotations {
                self.dimensions.push(source_of(
                    DimensionId::Annotation(annotation.source_line),
                    annotation.measure,
                    Some(annotation_span(annotation.source_line)),
                    annotation.driver.and_then(|driver| {
                        targets.iter().find_map(|(_, target)| {
                            (target.statement.line + 1 == driver.constraint_line).then_some(target)
                        })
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

pub(crate) fn dimension_target(
    constraint: &crate::Constraint,
    tokens: &[Token<'_>],
    mapped: Option<(&SourceSpan, &[RowRange])>,
) -> Option<(DimensionMeasure, DimensionTarget)> {
    let measure = match constraint.relation {
        Relation::Length(index, _) => DimensionMeasure::Linear(Measure::Length(index)),
        // Circle radius literals and diameters share a solver relation. Preserve the source units.
        Relation::Diameter(index, _) => {
            let property = tokens
                .iter()
                .find_map(|token| Property::circle_size(token.text()))?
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
        Relation::Planar(Planar::ContactAngle(a, b, point, _)) => {
            DimensionMeasure::Angular(AngularMeasure::Contact(a, b, point))
        }
        Relation::Planar(Planar::Sweep(index, _)) => {
            DimensionMeasure::Angular(AngularMeasure::Sweep(index))
        }
        _ => return None,
    };
    let start = rhs_start(tokens);
    let first = tokens.get(start)?;
    let literal = (tokens.len() == start + 1)
        .then(|| first.text().parse().ok())
        .flatten();
    let line = constraint.line - 1;
    // Only the driver (line, literal and preference) is used during plain parsing.
    let (statement, bytes) = mapped.map_or(
        (SourceSpan { line, bytes: 0..0 }, 0..0),
        |(statement, spans)| {
            (
                statement.clone(),
                usize::from(spans[start].start)..usize::from(spans[tokens.len() - 1].end),
            )
        },
    );
    Some((
        measure,
        DimensionTarget {
            statement,
            value: SourceSpan { line, bytes },
            literal,
            soft: constraint.soft,
        },
    ))
}

pub(crate) fn unique_dimension_target(
    targets: &[(DimensionMeasure, DimensionTarget)],
    measure: DimensionMeasure,
) -> Option<&DimensionTarget> {
    let mut matching = targets
        .iter()
        .filter(|(candidate, _)| same_measure(*candidate, measure));
    let (_, target) = matching.next()?;
    matching.next().is_none().then_some(target)
}

fn same_measure(a: DimensionMeasure, b: DimensionMeasure) -> bool {
    a == b
        || matches!((a, b),
        (DimensionMeasure::Linear(Measure::Distance(a, b)), DimensionMeasure::Linear(Measure::Distance(c, d)))
            if a == d && b == c)
}

fn point_entity(reference: PointRef) -> Option<SourceEntity> {
    match reference {
        PointRef::Origin => None,
        PointRef::Point(index) => Some(SourceEntity::Point(index)),
        PointRef::Center(index) => Some(SourceEntity::Circle(index)),
    }
}

fn direction_entity(direction: Direction) -> Option<SourceEntity> {
    match direction {
        Direction::XAxis | Direction::YAxis => None,
        Direction::Line(index) => Some(SourceEntity::Line(index)),
    }
}

fn locus_entity(direction: Locus) -> Option<SourceEntity> {
    match direction {
        Locus::XAxis | Locus::YAxis => None,
        Locus::Line(index) | Locus::Segment(index) => Some(SourceEntity::Line(index)),
        Locus::Arc(index) | Locus::SupportingArc(index) => Some(SourceEntity::Arc(index)),
        Locus::Circle(index) => Some(SourceEntity::Circle(index)),
        Locus::Curve(index) | Locus::SupportingCurve(index) => Some(SourceEntity::Curve(index)),
    }
}

fn measured_entities(measure: DimensionMeasure) -> Vec<SourceEntity> {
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
        Linear(Measure::EllipseAxis(index, _) | Measure::ConicSize(index, _))
        | Angular(AngularMeasure::CurveSweep(index)) => {
            [Some(SourceEntity::Curve(index)), None, None]
        }
        Linear(Measure::Distance(a, b)) => [point_entity(a), point_entity(b), None],
        Linear(Measure::Projection(a, b, direction)) => [
            point_entity(a),
            point_entity(b),
            direction_entity(direction),
        ],
        Linear(Measure::Offset(a, direction)) => {
            [point_entity(a), direction_entity(direction), None]
        }
        Angular(AngularMeasure::Angle(angle)) => [
            direction_entity(angle.from),
            direction_entity(angle.to),
            None,
        ],
        Angular(AngularMeasure::Contact(a, b, point)) => {
            [locus_entity(a), locus_entity(b), point_entity(point)]
        }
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
    use crate::test_support::{ELLIPTIC_TRIM, ROUNDED_SLOT};

    #[test]
    fn mapped_spans_cover_high_lines_and_columns_at_the_source_limit() {
        let head = "sketch limit\n    point A\n    constrain\n";
        let row = "        A = (1, 2)";
        for padding in ['\n', ' '] {
            let mut source = String::from(head);
            source.extend(std::iter::repeat_n(
                padding,
                64 * 1024 - head.len() - row.len(),
            ));
            source.push_str(row);
            let (_, map) = parse_with_source_map(&source).unwrap();
            let point = map.point_position(0).unwrap();
            let statement = &point.x[0].statement;
            let (line, text) = source.lines().enumerate().last().unwrap();
            assert_eq!(statement.line, line);
            assert_eq!(&text[statement.bytes.clone()], "A = (1, 2)");
            let literal = point.y[0].literal.as_ref().unwrap();
            assert_eq!(literal.line, line);
            assert_eq!(&text[literal.bytes.clone()], "2");
        }
    }

    #[test]
    fn a_lattice_constraint_marks_coincident_point_handles() {
        let source = "sketch snap_source
    grid 0.5
    point A, B, C
    constrain
        B = A
        snap A";
        let (_, map) = parse_with_source_map(source).unwrap();
        assert!(map.is_grid_point(0));
        assert!(map.is_grid_point(1));
        assert!(!map.is_grid_point(2));
    }

    #[test]
    fn ellipse_tip_drag_uses_a_hard_locked_axis_aligned_frame() {
        let (_, map) = parse_with_source_map(ELLIPTIC_TRIM).unwrap();
        assert_eq!(map.ellipse_drag_axes(2), [false, true]);
        assert_eq!(map.ellipse_drag_axes(1), [true, false]);
        for anchor in ["prefer A = (4, 0)", "A = (4, 1)"] {
            let source = ELLIPTIC_TRIM.replace("A = (4, 0)", anchor);
            let (_, map) = parse_with_source_map(&source).unwrap();
            assert_eq!(map.ellipse_drag_axes(2), [true, true]);
        }
    }

    #[test]
    fn point_coordinates_keep_literal_ranges_and_competing_absolute_targets() {
        let source = "sketch position
    point A, B, C, D, E
    line AB = A -- B
    constrain
        prefer AB.start = (-5.0, +2e0) # 保持
        A.x = -11
        B.y = 3
        C = origin
        D = midpoint(A, B)
        rigid
            E = (0, 0)
";
        let (_, map) = parse_with_source_map(source).unwrap();
        let x = &map.point_position(0).unwrap().x;
        let fragment =
            |span: &SourceSpan| &source.lines().nth(span.line).unwrap()[span.bytes.clone()];
        assert_eq!(x.len(), 2);
        assert_eq!(fragment(x[0].literal.as_ref().unwrap()), "-5.0");
        assert_eq!(fragment(&x[0].statement), "prefer AB.start = (-5.0, +2e0)");
        assert_eq!(fragment(x[1].literal.as_ref().unwrap()), "-11");
        let y = &map.point_position(0).unwrap().y;
        assert_eq!(y.len(), 1);
        assert_eq!(fragment(y[0].literal.as_ref().unwrap()), "+2e0");
        let single_axis = map.point_position(1).unwrap();
        assert!(single_axis.x.is_empty());
        assert_eq!(fragment(single_axis.y[0].literal.as_ref().unwrap()), "3");
        let origin = map.point_position(2).unwrap();
        assert!(origin.x[0].literal.is_none());
        assert!(origin.y[0].literal.is_none());
        assert!(map.point_position(3).is_none());
        assert!(map.point_position(4).is_none());
    }

    #[test]
    fn fixed_arc_coordinates_map_in_source_order() {
        let source = "sketch fixed_arc
    point A, B, O
    arc Cap = A -- B around O
    constrain
        Cap = (14, 3) -- (4, 13) around (4, 3)
";
        let (_, map) = parse_with_source_map(source).unwrap();
        for (point, expected) in [("14", "3"), ("4", "13"), ("4", "3")]
            .into_iter()
            .enumerate()
        {
            let position = map.point_position(point).unwrap();
            let fragment = |target: &PointPositionTarget| {
                let span = target.literal.as_ref().unwrap();
                &source.lines().nth(span.line).unwrap()[span.bytes.clone()]
            };
            assert_eq!(
                (fragment(&position.x[0]), fragment(&position.y[0])),
                expected
            );
        }
    }

    #[test]
    fn lowered_relations_keep_the_named_strokes_without_guessing_from_endpoints() {
        let source = "sketch outlines
    point A, B, C, D, O
    line AB = A -- B
    line Duplicate = A -- B
    line CD = C -- D
    arc Cap = C -- D around O
    constrain
        AB = (0, 0) -- (2, 0)
        symmetric AB CD about Y
        Cap = (-2, 0) -- (0, -2) around (0, 0)";
        let (_, map) = parse_with_source_map(source).unwrap();
        let constraints = map.constraints();
        assert!(constraints[0].entities.contains(&SourceEntity::Line(0)));
        assert!(constraints[1].entities.contains(&SourceEntity::Line(0)));
        assert!(constraints[1].entities.contains(&SourceEntity::Line(2)));
        assert!(!constraints[1].entities.contains(&SourceEntity::Line(1)));
        assert!(constraints[2].entities.contains(&SourceEntity::Arc(0)));
    }

    #[test]
    fn a_preferred_pose_keeps_the_named_entity_and_its_endpoint_edits() {
        let source = "sketch pose\n    point A, B\n    line prefer = A -- B\n    constrain\n        prefer prefer = (0, 0) -- (2, 0)\n";
        let (_, map) = parse_with_source_map(source).unwrap();
        let row = &map.constraints()[0];
        assert!(row.soft);
        assert_eq!(row.kind, ConstraintKind::Fixed);
        assert!(row.entities.contains(&SourceEntity::Line(0)));
        let end = map.point_position(1).unwrap().x[0]
            .literal
            .as_ref()
            .unwrap();
        assert_eq!(
            &source.lines().nth(end.line).unwrap()[end.bytes.clone()],
            "2"
        );
    }

    #[test]
    fn rigid_members_and_contact_operands_link_to_their_parsed_constraint() {
        let source = include_str!("../examples/rigid-bracket.geom");
        let (_, map) = parse_with_source_map(source).unwrap();
        let rigid = map
            .constraints()
            .iter()
            .find(|row| row.kind == ConstraintKind::Rigid)
            .unwrap();
        let member = rigid.statement.line + 1;
        let text = source.lines().nth(member).unwrap();
        assert_eq!(
            map.constraint_at(member, text.len()..text.len())
                .unwrap()
                .statement,
            rigid.statement
        );
        assert!(rigid.entities.contains(&SourceEntity::Point(0)));

        let (_, map) = parse_with_source_map(ROUNDED_SLOT).unwrap();
        let tangent = map
            .constraints()
            .iter()
            .find(|row| row.kind == ConstraintKind::Tangent)
            .unwrap();
        assert_eq!(
            tangent.entities,
            [
                SourceEntity::Line(0),
                SourceEntity::Arc(0),
                SourceEntity::Point(1)
            ]
        );
    }

    #[test]
    fn dimension_sources_distinguish_literal_expression_and_ambiguous_targets() {
        let source = "# détail λ\r\nsketch dims\r\n    point A, B, C\r\n    line AB = A -- B\r\n    line BC = B -- C\r\n    circle Hole\r\n    constrain\r\n        AB.length=8e1 # keep\r\n        BC.length=AB.length-2\r\n        Hole.radius=5\r\n        Hole.radius=5\r\n        prefer angle(X, BC)=-30\r\n    render\r\n        dimension AB.length\r\n        dimension BC.length above\r\n        dimension Hole.radius\r\n        dimension angle(X, BC)\r\n";
        let (sketch, map) = parse_with_source_map(source).unwrap();
        assert_eq!(
            sketch.dimension_annotations,
            crate::parse(source).unwrap().dimension_annotations
        );
        for annotation in &sketch.dimension_annotations {
            let dimension = map
                .dimension(DimensionId::Annotation(annotation.source_line))
                .unwrap();
            assert_eq!(
                annotation.driver,
                dimension.target.as_ref().map(DimensionTarget::driver)
            );
        }
        let read = |span: &SourceSpan| &source.lines().nth(span.line).unwrap()[span.bytes.clone()];
        let length = map.dimension(DimensionId::Annotation(14)).unwrap();
        let target = length.target.as_ref().unwrap();
        assert_eq!(read(&target.value), "8e1");
        assert_eq!(target.literal, Some(80.0));
        assert_eq!(read(&target.statement), "AB.length=8e1");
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
        assert_eq!(read(&expression.value), "AB.length-2");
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
