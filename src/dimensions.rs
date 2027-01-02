//! Shared graphical layout for sketch dimensions in y-up drawing coordinates.

use crate::arc_geometry::{
    angle_travel, directed_tangent, outside_sweep, point_on_circle, shortest_turn,
};
use crate::curve_geometry::{Ellipse, Hyperbola, Parabola};
use crate::planar::{
    Angle, AngleTarget, ConicSize, Direction, EllipseAxis, Locus, Measure, MeasureTarget,
    Measurements, PointRef,
};
use crate::{
    Bounds, CurveShape, Diagnostic, Geometry, Planar, Position, Relation, SourceEntity, diagnostic,
    view_bounds,
};
use serde::Serialize;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// A source dimension row whose operands are resolved to sketch entities.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct DimensionAnnotation {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) named_reference: bool,
    pub source_line: usize,
    pub(crate) measure: DimensionMeasure,
    #[serde(flatten)]
    pub(crate) placement: DimensionPlacement,
    #[serde(skip_serializing_if = "DimensionFormat::is_default")]
    pub(crate) format: DimensionFormat,
    /// Unique matching dimensional constraint, when one exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<DimensionDriver>,
    #[serde(skip)]
    pub(crate) expression: Option<DimensionExpression>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DimensionFormat {
    Default,
    DiameterSpan,
}

impl DimensionFormat {
    fn is_default(&self) -> bool {
        *self == Self::Default
    }

    fn value(self, value: f64) -> f64 {
        match self {
            Self::Default => value,
            Self::DiameterSpan => value.abs(),
        }
    }
}

/// Source identity and target of a dimensional constraint linked to an annotation.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct DimensionDriver {
    /// One-based source line, matching the constraint line in the typed sketch.
    pub constraint_line: usize,
    /// Target as written, in sketch units or signed degrees. Expressions have no literal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub literal: Option<f64>,
    /// True when this constraint is a preference.
    pub soft: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DimensionExpression {
    Constant(f64),
    Linear(MeasureTarget),
    Angle(Angle),
}

impl DimensionExpression {
    pub(crate) fn from_relation(relation: &Relation, measure: DimensionMeasure) -> Option<Self> {
        match *relation {
            Relation::Length(_, value) => Some(Self::Constant(value)),
            Relation::Diameter(_, value) => Some(Self::Constant(
                if matches!(measure, DimensionMeasure::Linear(Measure::Radius(_))) {
                    value / 2.0
                } else {
                    value
                },
            )),
            Relation::Planar(Planar::Sweep(_, degrees) | Planar::CurveSweep(_, degrees)) => {
                Some(Self::Constant(-degrees))
            }
            Relation::Planar(Planar::Measure(_, target)) => Some(match target.measure {
                Some(_) => Self::Linear(target),
                None => Self::Constant(target.offset),
            }),
            Relation::Planar(
                Planar::Angle(_, AngleTarget::Angle(angle))
                | Planar::ContactAngle(_, _, _, AngleTarget::Angle(angle)),
            ) => Some(Self::Angle(angle)),
            _ => None,
        }
    }
}

impl DimensionAnnotation {
    fn target(self, geometry: &Geometry) -> Option<f64> {
        let target = match self.expression {
            Some(DimensionExpression::Constant(value)) => value,
            Some(DimensionExpression::Linear(target)) => {
                target.factor * geometry.measure(target.measure?) + target.offset
            }
            Some(DimensionExpression::Angle(angle)) => {
                let (cosine, sine) = geometry.angle(angle);
                -shortest_turn(cosine, sine).to_degrees()
            }
            None => self.driver?.literal?,
        };
        target.is_finite().then_some(target)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum DimensionMeasure {
    Linear(Measure),
    Angular(AngularMeasure),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", content = "operands", rename_all = "snake_case")]
pub(crate) enum AngularMeasure {
    Angle(Angle),
    Contact(Locus, Locus, PointRef),
    Sweep(usize),
    CurveSweep(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DimensionSide {
    Auto,
    Above,
    Below,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(crate) struct DimensionPlacement {
    pub side: DimensionSide,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<f64>,
}

impl DimensionPlacement {
    pub(crate) const AUTO: Self = Self {
        side: DimensionSide::Auto,
        offset: None,
    };
}

impl DimensionSide {
    fn direction(self) -> Option<Position> {
        match self {
            Self::Auto => None,
            Self::Above => Some(Position::new(0.0, 1.0)),
            Self::Below => Some(Position::new(0.0, -1.0)),
            Self::Left => Some(Position::new(-1.0, 0.0)),
            Self::Right => Some(Position::new(1.0, 0.0)),
        }
    }
}

enum Graphic {
    Linear {
        anchors: [Position; 2],
        endpoints: [Position; 2],
        value: f64,
        placement: DimensionPlacement,
        projection: Option<Position>,
    },
    Angular {
        curve: DimensionArc,
        source: AngularSource,
    },
    Leader {
        curve: DimensionArc,
        tip: Position,
        direction: Position,
        prefix: &'static str,
        value: f64,
    },
}

#[derive(Clone, Copy)]
struct LinearLane {
    tangent: Position,
    offset: Position,
}

impl Graphic {
    fn placement_priority(&self) -> u8 {
        match self {
            Self::Linear { placement, .. } if placement.offset.is_some() => 0,
            Self::Linear { placement, .. } if placement.side != DimensionSide::Auto => 1,
            _ => 2,
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Self::Linear {
                endpoints: [a, b], ..
            } => b.minus(a).norm(),
            Self::Angular { .. } | Self::Leader { .. } => f64::INFINITY,
        }
    }

    fn touches(&self, viewport: Bounds) -> bool {
        match *self {
            Self::Linear { anchors, .. } => crosses_box(anchors, viewport),
            Self::Angular { curve, source } => match source {
                AngularSource::Sweep => curve.touches(viewport),
                AngularSource::Directions { anchors, .. } => {
                    anchors
                        .into_iter()
                        .flatten()
                        .any(|segment| crosses_box(segment, viewport))
                        || (anchors == [None, None] && crosses_box([curve.center; 2], viewport))
                }
            },
            Self::Leader { curve, .. } => curve.touches(viewport),
        }
    }

    fn can_flip(&self) -> bool {
        matches!(
            self,
            Self::Linear {
                placement: DimensionPlacement::AUTO,
                ..
            }
        )
    }

    fn fixed_lane(&self) -> Result<Option<LinearLane>, &'static str> {
        let Self::Linear {
            endpoints,
            projection,
            placement,
            ..
        } = *self
        else {
            return Ok(None);
        };
        let Some(offset) = placement.offset else {
            return Ok(None);
        };
        let run = endpoints[1].minus(endpoints[0]);
        let tangent = if run.norm() > 0.0 {
            run.unit()
        } else {
            projection.ok_or("the measured span has no direction")?
        };
        let normal = Position::new(-tangent.y, tangent.x);
        let sign = placement
            .side
            .direction()
            .map_or(0.0, |side| side.dot(normal));
        if sign.abs() <= 1e-8 {
            return Err("the placement side is parallel to the measured span");
        }
        Ok(Some(LinearLane {
            tangent,
            offset: normal.scaled(sign.signum() * offset),
        }))
    }

    fn value(&self) -> f64 {
        match *self {
            Self::Linear { value, .. } | Self::Leader { value, .. } => value,
            Self::Angular { curve, .. } => -curve.sweep.to_degrees(),
        }
    }

    fn format_value(&self, value: f64, units: crate::Units, format: DimensionFormat) -> String {
        let value = dimension_number(value);
        match self {
            Self::Angular { .. } => format!("{value}°"),
            Self::Leader { prefix, .. } => format!("{prefix}{value} {units}"),
            Self::Linear { .. } => {
                let prefix = if format == DimensionFormat::DiameterSpan {
                    "Ø"
                } else {
                    ""
                };
                format!("{prefix}{value} {units}")
            }
        }
    }

    fn label(&self, geometry: &Geometry, annotation: Option<&DimensionAnnotation>) -> String {
        let format = annotation.map_or(DimensionFormat::Default, |annotation| annotation.format);
        let measured = format.value(self.value());
        let shown = self.format_value(measured, geometry.units, format);
        let Some(target) = annotation.and_then(|annotation| annotation.target(geometry)) else {
            return shown;
        };
        let target = format.value(target);
        let requested = self.format_value(target, geometry.units, format);
        let delta = target - measured;
        let agrees = match self {
            Self::Angular {
                source: AngularSource::Directions { .. },
                ..
            } => ((delta + 180.0).rem_euclid(360.0) - 180.0).abs() <= 1e-7,
            Self::Angular {
                source: AngularSource::Sweep,
                ..
            } => delta.abs() <= 1e-7,
            Self::Linear { anchors, .. } => {
                let span = anchors[1].minus(anchors[0]).norm();
                delta.abs() <= linear_label_tolerance(target.abs().max(span))
            }
            _ => delta.abs() <= linear_label_tolerance(target.abs().max(measured.abs())),
        };
        if agrees || requested == shown {
            requested
        } else {
            format!("Target {requested} / measured {shown}")
        }
    }

    fn layout(
        &self,
        middle: Position,
        height: f64,
        size: (f64, f64),
        shift: f64,
        flip: bool,
        viewport: Option<Bounds>,
    ) -> Layout {
        match *self {
            Self::Linear {
                anchors,
                endpoints,
                placement,
                ..
            } => {
                let span = endpoints[1].minus(endpoints[0]);
                if span.norm() == 0.0 {
                    return radial(endpoints[0], Position::new(0.6, 0.8), height, size, shift);
                }
                let tangent = span.unit();
                let normal = Position::new(-tangent.y, tangent.x);
                let outward = endpoints[0]
                    .midpoint(endpoints[1])
                    .minus(middle)
                    .dot(normal);
                let side = placement
                    .side
                    .direction()
                    .map_or(0.0, |direction| direction.dot(normal));
                let side = if side.abs() > 1e-8 { side } else { outward };
                let normal = if (side > 0.0) != flip {
                    normal
                } else {
                    normal.scaled(-1.0)
                };
                linear(anchors, endpoints, normal, height, size, shift, viewport)
            }
            Self::Angular { curve, source } => angular_layout(curve, source, height, size, shift),
            Self::Leader { tip, direction, .. } => radial(tip, direction, height, size, shift),
        }
    }

    fn layout_fixed(
        &self,
        lane: LinearLane,
        height: f64,
        size: (f64, f64),
        label: LinearLabel,
    ) -> Layout {
        let Self::Linear {
            anchors, endpoints, ..
        } = *self
        else {
            unreachable!("only linear dimensions have a fixed lane");
        };
        linear_on_lane(anchors, endpoints, lane, height, size, label)
    }
}

fn linear_label_tolerance(scale: f64) -> f64 {
    // Preserve differences that survive ordinary three-decimal formatting.
    (1e-9 * scale).min(0.0005)
}

/// Stable identity of a dimension within the current source revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionId {
    Automatic(SourceEntity),
    /// One-based source line of an explicit render row.
    Annotation(usize),
}

/// A laid-out dimension with open arrowheads and a horizontal label.
#[derive(Debug, Clone)]
pub struct DimensionDrawing {
    pub id: DimensionId,
    pub strokes: Vec<[Position; 2]>,
    pub arc: Option<DimensionArc>,
    pub anchor: Position,
    pub label: String,
    pub label_bounds: Bounds,
    label_role: Option<&'static str>,
    baseline: Option<[Position; 2]>,
    fixed: bool,
}

impl DimensionDrawing {
    /// Identifies the role and value of an explicit annotation for accessible output.
    pub fn label_description(&self) -> Option<String> {
        self.label_role
            .map(|role| format!("{role} · {}", self.label))
    }
}

/// Lay out dimension graphics at the requested text height in sketch units.
///
/// Supply the label width and height in sketch units, including any background
/// padding the renderer draws around it.
pub fn dimension_drawings(
    geometry: &Geometry,
    text_height: f64,
    measure: impl Fn(&str) -> (f64, f64),
) -> Vec<DimensionDrawing> {
    layout_dimensions(geometry, text_height, None, None, measure).drawings
}

/// Canvas bounds and the inset area available for preview labels in sketch units.
#[derive(Debug, Clone, Copy)]
pub struct DimensionViewport {
    pub canvas: Bounds,
    pub labels: Bounds,
}

/// Lay out visible dimension graphics within a preview viewport.
///
/// The count includes annotations with visible measured geometry whose labels
/// could not be placed inside the viewport.
pub fn preview_dimension_drawings(
    geometry: &Geometry,
    text_height: f64,
    viewport: DimensionViewport,
    measure: impl Fn(&str) -> (f64, f64),
) -> (Vec<DimensionDrawing>, usize) {
    let layout = preview_dimension_layout(geometry, text_height, viewport, measure);
    (layout.drawings, layout.hidden)
}

/// Laid-out dimensions and placement diagnostics for the requested view.
#[derive(Default)]
pub struct DimensionLayout {
    pub drawings: Vec<DimensionDrawing>,
    pub hidden: usize,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn preview_dimension_layout(
    geometry: &Geometry,
    text_height: f64,
    viewport: DimensionViewport,
    measure: impl Fn(&str) -> (f64, f64),
) -> DimensionLayout {
    layout_dimensions(geometry, text_height, Some(viewport), None, measure)
}

pub(crate) fn export_dimension_layout(
    geometry: &Geometry,
    text_height: f64,
    bounds: Bounds,
) -> DimensionLayout {
    layout_dimensions(geometry, text_height, None, Some(bounds), |label| {
        estimated_label(label, text_height)
    })
}

fn layout_dimensions(
    geometry: &Geometry,
    text_height: f64,
    viewport: Option<DimensionViewport>,
    bounds: Option<Bounds>,
    measure: impl Fn(&str) -> (f64, f64),
) -> DimensionLayout {
    if !geometry.render.dimensions || !text_height.is_finite() || text_height <= 0.0 {
        return DimensionLayout::default();
    }

    let visible = |construction: bool| geometry.render.construction || !construction;
    let position = |point: usize| geometry.points[point].position;
    let bounds = bounds.unwrap_or_else(|| view_bounds(geometry));
    let middle = bounds.min.midpoint(bounds.max);
    let lines = geometry
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| visible(line.construction));
    let circles = geometry
        .circles
        .iter()
        .enumerate()
        .filter(|(_, circle)| visible(circle.construction));
    let arcs = geometry
        .arcs
        .iter()
        .enumerate()
        .filter(|(_, arc)| visible(arc.construction));
    let line_points = |line: &crate::SolvedLine| [position(line.start), position(line.end)];
    let mut obstacles: Vec<_> = lines.clone().map(|(_, line)| line_points(line)).collect();
    for (_, circle) in circles.clone() {
        outline(&mut obstacles, |fraction| {
            point_on_circle(circle.center, circle.radius, fraction * TAU)
        });
    }
    for (_, arc) in arcs.clone() {
        outline(&mut obstacles, |fraction| arc.point_at(geometry, fraction));
    }
    for curve in geometry
        .curves
        .iter()
        .filter(|curve| visible(curve.construction))
    {
        outline(&mut obstacles, |fraction| curve.point_at(fraction));
    }
    obstacles.extend(crate::drafting::strokes(geometry).map(|(segment, _)| segment));
    obstacles.extend(crate::drafting::cutting_spans(geometry).map(|(span, _, _)| span));
    let mut reserved = Vec::new();
    for cut in crate::cutting_plane_drawings(geometry, text_height, &measure) {
        obstacles.extend(cut.strokes);
        reserved.extend(cut.label_bounds);
    }
    let graphics: Vec<_> = if geometry.dimension_annotations.is_empty() {
        lines
            .map(|(index, line)| {
                (
                    DimensionId::Automatic(SourceEntity::Line(index)),
                    distance(line_points(line), DimensionPlacement::AUTO),
                    None,
                )
            })
            .chain(circles.map(|(index, _)| {
                (
                    DimensionId::Automatic(SourceEntity::Circle(index)),
                    round(geometry, Measure::Diameter(index)),
                    None,
                )
            }))
            .chain(arcs.map(|(index, _)| {
                (
                    DimensionId::Automatic(SourceEntity::Arc(index)),
                    round(geometry, Measure::ArcRadius(index)),
                    None,
                )
            }))
            .collect()
    } else {
        geometry
            .dimension_annotations
            .iter()
            .filter_map(|annotation| {
                Some((
                    DimensionId::Annotation(annotation.source_line),
                    graphic(geometry, *annotation)?,
                    Some(annotation),
                ))
            })
            .collect()
    };
    let mut order: Vec<_> = graphics.iter().enumerate().collect();
    order.sort_by(|(_, (_, a, _)), (_, (_, b, _))| {
        a.placement_priority()
            .cmp(&b.placement_priority())
            .then_with(|| a.length().total_cmp(&b.length()))
    });
    let placement = Placement {
        obstacles: &obstacles,
        reserved: &reserved,
        bounds,
        viewport: viewport.map(|view| view.labels),
        height: text_height,
    };
    let mut drawings = Vec::new();
    let mut hidden = 0;
    let mut diagnostics = Vec::new();
    for (index, (id, graphic, annotation)) in order {
        let row = annotation.map(|annotation| annotation.source_line);
        let fixed = match graphic.fixed_lane() {
            Ok(fixed) => fixed,
            Err(message) => {
                diagnostics.push(diagnostic("dimension_placement", row, message));
                continue;
            }
        };
        if fixed.is_none() && viewport.is_some_and(|viewport| !graphic.touches(viewport.canvas)) {
            continue;
        }
        let label = graphic.label(geometry, *annotation);
        let label = if annotation.is_some_and(|row| row.named_reference) {
            format!("({label})")
        } else {
            label
        };
        let size = measure(&label);
        let layout = if let Some(lane) = fixed {
            let candidate = |label| graphic.layout_fixed(lane, text_height, size, label);
            let first = candidate(LinearLabel::Within(placement.viewport, 0.0));
            if viewport.is_some_and(|viewport| {
                !overlap(viewport.canvas, first.label_bounds)
                    && !first
                        .strokes
                        .iter()
                        .any(|&edge| crosses_box(edge, viewport.canvas))
            }) {
                continue;
            }
            let (layout, collision) =
                placement.place_fixed(&drawings, candidate, first, lane.tangent);
            if collision {
                diagnostics.push(diagnostic(
                    "dimension_collision",
                    row,
                    "fixed dimension label still overlaps after layout",
                ));
            }
            layout
        } else {
            let candidate = |shift, flip| {
                graphic.layout(middle, text_height, size, shift, flip, placement.viewport)
            };
            placement.place(&drawings, candidate, graphic.can_flip())
        };
        if let Some(layout) = layout {
            drawings.push((
                index,
                DimensionDrawing {
                    id: *id,
                    strokes: layout.strokes,
                    arc: layout.arc,
                    anchor: layout.anchor,
                    label,
                    label_bounds: layout.label_bounds,
                    label_role: annotation.map(|annotation| match annotation.driver {
                        Some(driver) if driver.soft => "Preference",
                        Some(_) => "Driving dimension",
                        None => "Reference measurement",
                    }),
                    baseline: layout.baseline,
                    fixed: fixed.is_some(),
                },
            ));
        } else {
            hidden += 1;
        }
    }
    drawings.sort_by_key(|(index, _)| *index);
    DimensionLayout {
        drawings: drawings.into_iter().map(|(_, drawing)| drawing).collect(),
        hidden,
        diagnostics,
    }
}

fn distance(points: [Position; 2], placement: DimensionPlacement) -> Graphic {
    Graphic::Linear {
        anchors: points,
        endpoints: points,
        value: points[1].minus(points[0]).norm(),
        placement,
        projection: None,
    }
}

fn graphic(geometry: &Geometry, annotation: DimensionAnnotation) -> Option<Graphic> {
    let resolve = |point| geometry.point(point);
    let placement = annotation.placement;
    let measure = match annotation.measure {
        DimensionMeasure::Linear(measure) => measure,
        DimensionMeasure::Angular(measure) => return angular(geometry, measure),
    };
    Some(match measure {
        Measure::Length(index) => {
            let (a, b) = geometry.endpoints(index);
            distance([a, b], placement)
        }
        Measure::Distance(a, b) => distance([resolve(a), resolve(b)], placement),
        Measure::Offset(point, along) => {
            let point = resolve(point);
            let (origin, direction) = geometry.frame(along);
            let normal = Position::new(-direction.y, direction.x);
            let value = point.minus(origin).dot(normal);
            let foot = point.minus(normal.scaled(value));
            Graphic::Linear {
                anchors: [foot, point],
                endpoints: [foot, point],
                value,
                placement,
                projection: Some(normal),
            }
        }
        Measure::Projection(a, b, along) => {
            let points = [resolve(a), resolve(b)];
            let (_, direction) = geometry.frame(along);
            let value = points[1].minus(points[0]).dot(direction);
            Graphic::Linear {
                anchors: points,
                endpoints: [points[0], points[0].plus(direction.scaled(value))],
                value,
                placement,
                projection: Some(direction),
            }
        }
        Measure::EllipseAxis(index, axis) => match geometry.curves[index].shape {
            CurveShape::Ellipse {
                center,
                major,
                minor,
                ..
            } => {
                let vector = match axis {
                    EllipseAxis::Major => major,
                    EllipseAxis::Minor => minor,
                };
                distance([center, center.plus(vector)], placement)
            }
            _ => return None,
        },
        Measure::ConicSize(index, size) => {
            let (origin, vector) = match (&geometry.curves[index].shape, size) {
                (
                    CurveShape::Parabola {
                        vertex, quadratic, ..
                    },
                    ConicSize::Focal,
                ) => (vertex, quadratic),
                (
                    CurveShape::Hyperbola {
                        center, transverse, ..
                    },
                    ConicSize::Transverse,
                ) => (center, transverse),
                (
                    CurveShape::Hyperbola {
                        center, conjugate, ..
                    },
                    ConicSize::Conjugate,
                ) => (center, conjugate),
                _ => return None,
            };
            distance([*origin, origin.plus(*vector)], placement)
        }
        other => round(geometry, other),
    })
}

fn round(geometry: &Geometry, measure: Measure) -> Graphic {
    let diameter = matches!(measure, Measure::Diameter(_) | Measure::ArcDiameter(_));
    let curve = match measure {
        Measure::Radius(index) | Measure::Diameter(index) => {
            let circle = &geometry.circles[index];
            DimensionArc {
                center: circle.center,
                radius: circle.radius,
                start: 0.8_f64.atan2(0.6),
                sweep: TAU,
            }
        }
        Measure::ArcRadius(index) | Measure::ArcDiameter(index) => {
            let arc = &geometry.arcs[index];
            DimensionArc {
                center: geometry.points[arc.center].position,
                radius: arc.radius,
                start: arc.start_angle(geometry),
                sweep: arc.sweep,
            }
        }
        _ => unreachable!("a radial dimension resolves to a circle or arc"),
    };
    let (tip, direction) = match measure {
        Measure::Radius(_) | Measure::Diameter(_) => {
            let direction = Position::new(0.6, 0.8);
            (curve.center.plus(direction.scaled(curve.radius)), direction)
        }
        _ => {
            let tip = curve.point_at(0.5);
            (tip, tip.minus(curve.center).unit())
        }
    };
    let radius = curve.radius;
    let (prefix, value) = if diameter {
        ("Ø", 2.0 * radius)
    } else {
        ("R", radius)
    };
    Graphic::Leader {
        curve,
        tip,
        direction,
        prefix,
        value,
    }
}

/// Circular stroke for an angular dimension in y-up sketch coordinates.
#[derive(Debug, Clone, Copy)]
pub struct DimensionArc {
    pub center: Position,
    pub radius: f64,
    /// Start bearing in radians counterclockwise from the positive X axis.
    pub start: f64,
    /// Signed sweep in radians, with positive values counterclockwise.
    pub sweep: f64,
}

impl DimensionArc {
    /// Position at a fraction of the directed sweep.
    pub fn point_at(self, fraction: f64) -> Position {
        point_on_circle(self.center, self.radius, self.start + self.sweep * fraction)
    }

    pub(crate) fn extrema(self) -> impl Iterator<Item = Position> {
        [self.point_at(0.0), self.point_at(1.0)].into_iter().chain(
            [0.0, FRAC_PI_2, PI, -FRAC_PI_2]
                .into_iter()
                .filter(move |&angle| {
                    angle_travel(self.start, self.sweep, angle) <= self.sweep.abs()
                })
                .map(move |angle| point_on_circle(self.center, self.radius, angle)),
        )
    }

    fn touches(self, bounds: Bounds) -> bool {
        let inside = |point| crosses_box([point, point], bounds);
        if inside(self.point_at(0.0)) || inside(self.point_at(1.0)) {
            return true;
        }
        let on_arc = |x: f64, y: f64| {
            inside(self.center.plus(Position::new(x, y)))
                && angle_travel(self.start, self.sweep, y.atan2(x)) <= self.sweep.abs() + 1e-9
        };
        let cross = |offset: f64| {
            (offset.abs() <= self.radius)
                .then(|| ((self.radius - offset.abs()) * (self.radius + offset.abs())).sqrt())
        };
        [bounds.min.x, bounds.max.x].into_iter().any(|edge| {
            let x = edge - self.center.x;
            cross(x).is_some_and(|y| on_arc(x, y) || on_arc(x, -y))
        }) || [bounds.min.y, bounds.max.y].into_iter().any(|edge| {
            let y = edge - self.center.y;
            cross(y).is_some_and(|x| on_arc(x, y) || on_arc(-x, y))
        })
    }
}

#[derive(Clone, Copy)]
enum AngularSource {
    Sweep,
    Directions {
        anchors: [Option<[Position; 2]>; 2],
        reach: [f64; 2],
    },
}

fn directed_sweep(a: Position, b: Position) -> f64 {
    shortest_turn(a.dot(b), a.cross(b))
}

pub(crate) fn angular_value(geometry: &Geometry, measure: AngularMeasure) -> Option<f64> {
    if let AngularMeasure::CurveSweep(index) = measure {
        return match geometry.curves.get(index)?.shape {
            CurveShape::Ellipse { sweep, .. } => Some(-sweep.to_degrees()),
            _ => None,
        };
    }
    match angular(geometry, measure)? {
        Graphic::Angular { curve, .. } => Some(-curve.sweep.to_degrees()),
        _ => None,
    }
}

fn angular(geometry: &Geometry, measure: AngularMeasure) -> Option<Graphic> {
    let point = |index: usize| geometry.points[index].position;
    let (curve, source) = match measure {
        AngularMeasure::CurveSweep(_) => return None,
        AngularMeasure::Sweep(index) => {
            let arc = &geometry.arcs[index];
            (
                DimensionArc {
                    center: point(arc.center),
                    radius: arc.radius,
                    start: arc.start_angle(geometry),
                    sweep: arc.sweep,
                },
                AngularSource::Sweep,
            )
        }
        AngularMeasure::Angle(angle) => {
            let direction = |direction| match direction {
                Direction::XAxis => (Position::new(1.0, 0.0), None),
                Direction::YAxis => (Position::new(0.0, 1.0), None),
                Direction::Line(index) => {
                    let line = &geometry.lines[index];
                    let segment = [point(line.start), point(line.end)];
                    (segment[1].minus(segment[0]).unit(), Some(segment))
                }
            };
            let (a, first) = direction(angle.from);
            let (b, second) = direction(angle.to);
            let cross = a.cross(b);
            let mut center = second
                .or(first)
                .map_or(Position::new(0.0, 0.0), |line| line[0]);
            let span = [first, second]
                .into_iter()
                .flatten()
                .map(|[from, to]| to.minus(from).norm())
                .fold(0.0, f64::max);
            if let (Some([from, _]), Some([to, _])) = (first, second)
                && cross.abs() > 1e-9
            {
                let distance = to.minus(from).cross(b) / cross;
                let intersection = from.plus(a.scaled(distance));
                if distance.abs() <= 2.0 * span && intersection.minus(to).norm() <= 2.0 * span {
                    center = intersection;
                }
            }
            let forward_reach = |line: Option<[Position; 2]>, ray: Position| {
                line.map_or(0.0, |line| {
                    let [from, to] = line.map(|point| point.minus(center));
                    if ray.cross(from).abs() <= 1e-8 * span && ray.dot(from) <= 1e-8 * span {
                        ray.dot(to).max(0.0)
                    } else {
                        0.0
                    }
                })
            };
            (
                DimensionArc {
                    center,
                    radius: 0.32 * span,
                    start: a.y.atan2(a.x),
                    sweep: directed_sweep(a, b),
                },
                AngularSource::Directions {
                    anchors: [first, second],
                    reach: [forward_reach(first, a), forward_reach(second, b)],
                },
            )
        }
        AngularMeasure::Contact(first, second, point) => {
            let center = geometry.point(point);
            let (a, a_span, a_reach) = contact_ray(geometry, first, center)?;
            let (b, b_span, b_reach) = contact_ray(geometry, second, center)?;
            (
                DimensionArc {
                    center,
                    radius: 0.32 * a_span.max(b_span),
                    start: a.y.atan2(a.x),
                    sweep: directed_sweep(a, b),
                },
                AngularSource::Directions {
                    anchors: [Some([center; 2]), None],
                    reach: [a_reach, b_reach],
                },
            )
        }
    };
    Some(Graphic::Angular { curve, source })
}

// Return the tangent, a local size for placement, and any forward line
// already drawn from the contact point that can serve as an extension ray.
fn contact_ray(geometry: &Geometry, locus: Locus, point: Position) -> Option<(Position, f64, f64)> {
    let tolerance = |span: f64| 1e-7 * span + 32.0 * f64::EPSILON * point.norm();
    match locus {
        Locus::XAxis => (point.y.abs() <= tolerance(point.x.abs())).then_some((
            Position::new(1.0, 0.0),
            0.0,
            0.0,
        )),
        Locus::YAxis => (point.x.abs() <= tolerance(point.y.abs())).then_some((
            Position::new(0.0, 1.0),
            0.0,
            0.0,
        )),
        Locus::Line(index) | Locus::Segment(index) => {
            let line = &geometry.lines[index];
            let start = geometry.points[line.start].position;
            let edge = geometry.points[line.end].position.minus(start);
            let length = edge.norm();
            let direction = edge.unit();
            let offset = point.minus(start);
            let along = direction.dot(offset);
            let perpendicular = direction.cross(offset).abs();
            let epsilon = tolerance(length);
            if perpendicular > epsilon
                || matches!(locus, Locus::Segment(_))
                    && !(-epsilon..=length + epsilon).contains(&along)
            {
                return None;
            }
            let reach = if along >= -epsilon && (geometry.render.construction || !line.construction)
            {
                (length - along).max(0.0)
            } else {
                0.0
            };
            Some((direction, length, reach))
        }
        Locus::Circle(_) | Locus::Arc(_) | Locus::SupportingArc(_) => {
            let (center, radius, direction) = match locus {
                Locus::Circle(index) => {
                    let circle = &geometry.circles[index];
                    (circle.center, circle.radius, 1.0)
                }
                Locus::Arc(index) | Locus::SupportingArc(index) => {
                    let arc = &geometry.arcs[index];
                    let center = geometry.points[arc.center].position;
                    let from = geometry.points[arc.start].position.minus(center);
                    if matches!(locus, Locus::Arc(_))
                        && outside_sweep(from, point.minus(center), arc.sweep) > 1e-7
                    {
                        return None;
                    }
                    (center, arc.radius, arc.sweep.signum())
                }
                _ => unreachable!("round contact locus"),
            };
            let radial = point.minus(center);
            let length = radial.norm();
            (length > 0.0 && (length - radius).abs() <= tolerance(radius))
                .then(|| (directed_tangent(radial, direction), radius, 0.0))
        }
        Locus::Curve(index) | Locus::SupportingCurve(index) => {
            let curve = geometry.curves.get(index)?;
            let [start, end] = curve.shape.interval();
            let (phase, span, outside) = match curve.shape {
                CurveShape::Ellipse {
                    center,
                    major,
                    minor,
                    start,
                    sweep,
                } => {
                    let ellipse = Ellipse {
                        center,
                        major,
                        minor,
                    };
                    let phase = ellipse.parameter(point);
                    let travel = angle_travel(start, sweep, phase);
                    let outside = (travel - sweep.abs()).min(TAU - travel);
                    (phase, major.norm(), outside > 1e-7)
                }
                CurveShape::Parabola {
                    vertex,
                    tangent,
                    quadratic,
                    ..
                } => {
                    let parabola = Parabola {
                        vertex,
                        tangent,
                        quadratic,
                    };
                    let phase = parabola.parameter(point);
                    (phase, quadratic.norm(), outside_interval(phase, start, end))
                }
                CurveShape::Hyperbola {
                    center,
                    transverse,
                    conjugate,
                    ..
                } => {
                    let hyperbola = Hyperbola {
                        center,
                        transverse,
                        conjugate,
                    };
                    let phase = hyperbola.parameter(point);
                    (
                        phase,
                        transverse.norm(),
                        outside_interval(phase, start, end),
                    )
                }
                CurveShape::Spline { .. } => {
                    let phase = curve.parameter_near(point, matches!(locus, Locus::Curve(_)))?;
                    let bounds = curve.bounds();
                    (phase, bounds.max.minus(bounds.min).norm(), false)
                }
            };
            let fraction = (phase - start) / (end - start);
            if (matches!(locus, Locus::Curve(_)) && outside)
                || point.minus(curve.point_at(fraction)).norm() > tolerance(span)
            {
                return None;
            }
            let tangent = if matches!(curve.shape, CurveShape::Spline { .. }) {
                curve.spline_contact_direction(point, matches!(locus, Locus::Curve(_)))?
            } else {
                curve.tangent_at(fraction)
            };
            (tangent.norm() > 0.0).then_some((tangent, span, 0.0))
        }
    }
}

fn outside_interval(parameter: f64, start: f64, end: f64) -> bool {
    let epsilon = 1e-7 * (end - start).abs() + 32.0 * f64::EPSILON * start.abs().max(end.abs());
    !(start.min(end) - epsilon..=start.max(end) + epsilon).contains(&parameter)
}

fn angular_layout(
    mut arc: DimensionArc,
    source: AngularSource,
    height: f64,
    size: (f64, f64),
    shift: f64,
) -> Layout {
    let measured_radius = arc.radius;
    let bearing = arc.start + 0.5 * arc.sweep;
    let direction = point_on_circle(Position::new(0.0, 0.0), 1.0, bearing);
    arc.radius = match source {
        AngularSource::Sweep => measured_radius + 1.25 * height + shift,
        AngularSource::Directions { .. } => measured_radius.max(2.5 * height) + shift,
    };
    let middle = arc.point_at(0.5);
    if arc.sweep.abs() * arc.radius < 1.2 * height {
        let mut layout = radial(middle, direction, height, size, 0.0);
        let reach = match source {
            AngularSource::Sweep => measured_radius,
            AngularSource::Directions { reach, .. } => reach[0].min(reach[1]),
        };
        if reach < arc.radius {
            layout.stroke(arc.center.plus(direction.scaled(reach)), middle);
        }
        return layout;
    }
    let label_clearance = 0.5 * (size.0 * direction.x.abs() + size.1 * direction.y.abs());
    let mut layout = Layout::new(
        middle.plus(direction.scaled(label_clearance + 0.35 * height)),
        size,
    );
    layout.arc = Some(arc);
    for (fraction, sign) in [(0.0, 1.0), (1.0, -1.0)] {
        let tip = arc.point_at(fraction);
        let ray = tip.minus(arc.center).unit();
        let tangent = Position::new(-ray.y, ray.x).scaled(arc.sweep.signum() * sign);
        layout.arrow(tip, tangent, height);
        let reach = match source {
            AngularSource::Sweep => measured_radius + 0.20 * height,
            AngularSource::Directions { reach, .. } => reach[usize::from(sign < 0.0)],
        };
        let end = arc.radius + 0.27 * height;
        if reach < end {
            layout.stroke(
                arc.center.plus(ray.scaled(reach)),
                arc.center.plus(ray.scaled(end)),
            );
        }
    }
    layout
}

fn outline(obstacles: &mut Vec<[Position; 2]>, point: impl Fn(f64) -> Position) {
    let mut from = point(0.0);
    for step in 1..=32 {
        let to = point(f64::from(step) / 32.0);
        obstacles.push([from, to]);
        from = to;
    }
}

struct Placement<'a> {
    obstacles: &'a [[Position; 2]],
    reserved: &'a [Bounds],
    bounds: Bounds,
    viewport: Option<Bounds>,
    height: f64,
}

impl Placement<'_> {
    fn available(
        &self,
        drawings: &[(usize, DimensionDrawing)],
        layout: &Layout,
        fixed: bool,
    ) -> bool {
        self.viewport
            .is_none_or(|viewport| contains(viewport, layout.label_bounds))
            && drawings.iter().all(|(_, previous)| {
                !overlap(layout.label_bounds, previous.label_bounds)
                    && (fixed || !shared_lane(layout.baseline, previous.baseline, self.height))
                    && (!(fixed || previous.fixed)
                        || (!strokes_cross_box(&previous.strokes, layout.label_bounds)
                            && !strokes_cross_box(&layout.strokes, previous.label_bounds)))
            })
            && self
                .obstacles
                .iter()
                .all(|&edge| !crosses_box(edge, layout.label_bounds))
            && self
                .reserved
                .iter()
                .all(|&bounds| !overlap(bounds, layout.label_bounds))
    }

    fn place_fixed(
        &self,
        drawings: &[(usize, DimensionDrawing)],
        candidate: impl Fn(LinearLabel) -> Layout,
        first: Layout,
        tangent: Position,
    ) -> (Option<Layout>, bool) {
        let available = |layout: &Layout| self.available(drawings, layout, true);
        if available(&first) {
            return (Some(first), false);
        }
        let label = first.label_bounds.max.minus(first.label_bounds.min);
        let step = tangent.x.abs() * label.x + tangent.y.abs() * label.y + self.height;
        let nearby = (1..=12).flat_map(|n| {
            let slide = f64::from(n) * step;
            [
                LinearLabel::Within(self.viewport, -slide),
                LinearLabel::Within(self.viewport, slide),
            ]
        });
        let outside = (0..=12).flat_map(|n| {
            let gap = f64::from(n) * step;
            [LinearLabel::Before(gap), LinearLabel::After(gap)]
        });
        let alternative = nearby.chain(outside).map(candidate).find(available);
        match alternative {
            Some(layout) => (Some(layout), false),
            None if self.viewport.is_none() => (Some(first), true),
            None => (None, false),
        }
    }

    fn place(
        &self,
        drawings: &[(usize, DimensionDrawing)],
        candidate: impl Fn(f64, bool) -> Layout,
        can_flip: bool,
    ) -> Option<Layout> {
        let available = |layout: &Layout| self.available(drawings, layout, false);
        let first = candidate(0.0, false);
        if available(&first) {
            return Some(first);
        }
        let label_size = first.label_bounds.max.minus(first.label_bounds.min);
        let label_span = label_size.norm();
        let lane_span = if self.viewport.is_some() {
            let axis = first.baseline.map_or_else(
                || {
                    candidate(self.height, false)
                        .anchor
                        .minus(first.anchor)
                        .unit()
                },
                |[a, b]| {
                    let edge = b.minus(a).unit();
                    Position::new(-edge.y, edge.x)
                },
            );
            axis.x.abs() * label_size.x + axis.y.abs() * label_size.y
        } else {
            label_span
        };
        let step = (self.height * 1.8).max(lane_span);
        let flips = [false, true]
            .into_iter()
            .take(if self.viewport.is_some() && can_flip {
                2
            } else {
                1
            });
        let nearby = flips
            .flat_map(|flip| {
                let candidate = &candidate;
                (0..=12).map(move |lane| candidate(f64::from(lane) * step, flip))
            })
            .find(available);
        nearby.or_else(|| {
            self.viewport.is_none().then(|| {
                // Export can expand its bounds to show every requested annotation.
                let reach = std::iter::once(self.bounds)
                    .chain(drawings.iter().map(|(_, drawing)| drawing.label_bounds))
                    .map(|occupied| {
                        let a = occupied.min.minus(first.anchor);
                        let b = occupied.max.minus(first.anchor);
                        a.x.abs().max(b.x.abs()).hypot(a.y.abs().max(b.y.abs()))
                    })
                    .fold(0.0, f64::max);
                candidate(reach + label_span + step, false)
            })
        })
    }
}

fn contains(outer: Bounds, inner: Bounds) -> bool {
    outer.min.x <= inner.min.x
        && inner.max.x <= outer.max.x
        && outer.min.y <= inner.min.y
        && inner.max.y <= outer.max.y
}

fn shared_lane(first: Option<[Position; 2]>, second: Option<[Position; 2]>, height: f64) -> bool {
    let (Some([a, b]), Some([c, d])) = (first, second) else {
        return false;
    };
    let edge = b.minus(a);
    let tangent = edge.unit();
    let relative = c.minus(a);
    let offset = tangent.cross(relative).abs();
    let alignment = tangent.cross(d.minus(c).unit()).abs();
    let c = tangent.dot(relative);
    let d = tangent.dot(d.minus(a));
    alignment < 1e-6 && offset < height * 0.8 && c.max(d) > 0.0 && c.min(d) < edge.norm()
}

fn crosses_box(edge: [Position; 2], bounds: Bounds) -> bool {
    clip_interval(edge, bounds).is_some()
}

fn strokes_cross_box(strokes: &[[Position; 2]], bounds: Bounds) -> bool {
    strokes.iter().any(|&edge| crosses_box(edge, bounds))
}

fn clip_interval([a, b]: [Position; 2], bounds: Bounds) -> Option<(f64, f64)> {
    if bounds.min.x > bounds.max.x || bounds.min.y > bounds.max.y {
        return None;
    }
    let edge = b.minus(a);
    let mut enter: f64 = 0.0;
    let mut leave: f64 = 1.0;
    for (start, delta, min, max) in [
        (a.x, edge.x, bounds.min.x, bounds.max.x),
        (a.y, edge.y, bounds.min.y, bounds.max.y),
    ] {
        if delta == 0.0 {
            if start < min || start > max {
                return None;
            }
        } else {
            let first = (min - start) / delta;
            let second = (max - start) / delta;
            enter = enter.max(first.min(second));
            leave = leave.min(first.max(second));
        }
    }
    (enter <= leave).then_some((enter, leave))
}

struct Layout {
    arc: Option<DimensionArc>,
    strokes: Vec<[Position; 2]>,
    baseline: Option<[Position; 2]>,
    anchor: Position,
    label_bounds: Bounds,
}

impl Layout {
    fn new(anchor: Position, size: (f64, f64)) -> Self {
        let half = Position::new(size.0 / 2.0, size.1 / 2.0);
        Self {
            arc: None,
            strokes: Vec::new(),
            baseline: None,
            anchor,
            label_bounds: Bounds {
                min: anchor.minus(half),
                max: anchor.plus(half),
            },
        }
    }

    fn stroke(&mut self, from: Position, to: Position) {
        self.strokes.push([from, to]);
    }

    fn arrow(&mut self, tip: Position, back: Position, height: f64) {
        let tail = tip.plus(back.scaled(0.48 * height));
        let wing = Position::new(-back.y, back.x).scaled(0.20 * height);
        self.stroke(tip, tail.plus(wing));
        self.stroke(tip, tail.minus(wing));
    }
}

fn linear(
    anchors: [Position; 2],
    endpoints: [Position; 2],
    normal: Position,
    height: f64,
    size: (f64, f64),
    shift: f64,
    viewport: Option<Bounds>,
) -> Layout {
    let lane = LinearLane {
        tangent: endpoints[1].minus(endpoints[0]).unit(),
        offset: normal.scaled(1.25 * height + shift),
    };
    linear_on_lane(
        anchors,
        endpoints,
        lane,
        height,
        size,
        LinearLabel::Within(viewport, 0.0),
    )
}

#[derive(Clone, Copy)]
enum LinearLabel {
    Within(Option<Bounds>, f64),
    Before(f64),
    After(f64),
}

fn linear_on_lane(
    anchors: [Position; 2],
    endpoints: [Position; 2],
    lane: LinearLane,
    height: f64,
    size: (f64, f64),
    label: LinearLabel,
) -> Layout {
    let run = endpoints[1].minus(endpoints[0]);
    let LinearLane { offset, tangent } = lane;
    let [start, end] = endpoints.map(|point| point.plus(offset));
    let space = (tangent.x.abs() * size.0 + tangent.y.abs() * size.1) / 2.0 + 0.18 * height;
    let fits = matches!(label, LinearLabel::Within(..))
        && end.minus(start).norm() >= 2.0 * space + 1.2 * height;
    let anchor = if fits && let LinearLabel::Within(viewport, slide) = label {
        let interval = viewport.and_then(|bounds| {
            let half = Position::new(size.0 / 2.0, size.1 / 2.0);
            clip_interval(
                [start, end],
                Bounds {
                    min: bounds.min.plus(half),
                    max: bounds.max.minus(half),
                },
            )
        });
        let margin = (space + 0.6 * height) / run.norm();
        let preferred = 0.5 + slide / run.norm();
        let fraction = interval
            .and_then(|(enter, leave)| {
                let enter = enter.max(margin);
                let leave = leave.min(1.0 - margin);
                (enter <= leave).then(|| preferred.clamp(enter, leave))
            })
            .unwrap_or_else(|| preferred.clamp(margin.min(0.5), (1.0 - margin).max(0.5)));
        if fraction == 0.5 {
            start.midpoint(end)
        } else {
            start.plus(run.scaled(fraction))
        }
    } else {
        match label {
            LinearLabel::Before(gap) => start.minus(tangent.scaled(space + 0.8 * height + gap)),
            LinearLabel::After(gap) => end.plus(tangent.scaled(space + 0.8 * height + gap)),
            LinearLabel::Within(..) => end.plus(tangent.scaled(space + 0.8 * height)),
        }
    };
    let mut layout = Layout::new(anchor, size);
    layout.baseline = Some([start, end]);
    for (point, baseline) in anchors.into_iter().zip([start, end]) {
        let ray = baseline.minus(point);
        if ray.norm() > 0.2 * height {
            let direction = ray.unit();
            layout.stroke(
                point.plus(direction.scaled(0.20 * height)),
                baseline.plus(direction.scaled(0.27 * height)),
            );
        }
    }
    if fits {
        layout.stroke(start, anchor.minus(tangent.scaled(space)));
        layout.stroke(anchor.plus(tangent.scaled(space)), end);
        layout.arrow(start, tangent, height);
        layout.arrow(end, tangent.scaled(-1.0), height);
    } else {
        if matches!(label, LinearLabel::Before(_)) {
            layout.stroke(
                anchor.plus(tangent.scaled(space)),
                end.plus(tangent.scaled(0.65 * height)),
            );
        } else {
            layout.stroke(
                start.minus(tangent.scaled(0.65 * height)),
                anchor.minus(tangent.scaled(space)),
            );
        }
        layout.arrow(start, tangent.scaled(-1.0), height);
        layout.arrow(end, tangent, height);
    }
    layout
}

fn radial(tip: Position, direction: Position, height: f64, size: (f64, f64), shift: f64) -> Layout {
    let elbow = tip.plus(direction.scaled(height + shift));
    let horizontal = Position::new(if direction.x < 0.0 { -1.0 } else { 1.0 }, 0.0);
    let end = elbow.plus(horizontal.scaled(0.50 * height));
    let anchor = end.plus(horizontal.scaled(size.0 / 2.0 + 0.18 * height));
    let mut layout = Layout::new(anchor, size);
    layout.stroke(tip, elbow);
    layout.stroke(elbow, end);
    layout.arrow(tip, direction, height);
    layout
}

fn overlap(a: Bounds, b: Bounds) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}

pub(crate) fn estimated_label(label: &str, height: f64) -> (f64, f64) {
    (label.chars().count() as f64 * 0.65 * height, height)
}

fn dimension_number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    if value.abs() < 0.001 {
        return format!("{value:.3e}");
    }
    format!("{value:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use crate::test_support::{ROUNDED_SLOT, solve_geometry};
    use rstest::rstest;

    #[test]
    fn fixed_export_collision_keeps_the_baseline_and_reports_the_annotation() {
        let source = "sketch blocked
    point A, B, C, D
    line Edge = A -- B
    line Blocker = C -- D
    constrain
        Edge = (0, 0) -- (12, 0)
        Blocker = (-200, 8) -- (200, 8)
    render
        dimension Edge.length above 8
";
        let geometry = solve_geometry(source);
        let layout = layout_dimensions(&geometry, 0.25, None, None, |_| (2.0, 0.25));
        assert_eq!(layout.drawings[0].anchor.y, 8.0);
        assert_eq!(layout.diagnostics.len(), 1);
        assert_eq!(layout.diagnostics[0].code, "dimension_collision");
        assert_eq!(layout.diagnostics[0].line, Some(9));
    }

    #[test]
    fn fixed_preview_slides_a_label_on_its_baseline_around_an_obstacle() {
        let source = "sketch middle
    point A, B, C, D
    line Edge = A -- B
    line Obstacle = C -- D
    constrain
        Edge = (0, 0) -- (60, 0)
        Obstacle = (30, 7) -- (30, 9)
    render
        dimension Edge.length above 8
";
        let geometry = solve_geometry(source);
        let bounds = Bounds {
            min: Position::new(15.0, 5.0),
            max: Position::new(45.0, 11.0),
        };
        let layout = preview_dimension_layout(
            &geometry,
            0.25,
            DimensionViewport {
                canvas: bounds,
                labels: bounds,
            },
            |_| (2.0, 0.25),
        );
        assert_eq!(layout.hidden, 0);
        assert_eq!(layout.drawings[0].anchor.y, 8.0);
        assert!((layout.drawings[0].anchor.x - 30.0).abs() > 1.0);
    }

    #[test]
    fn overlapping_fixed_baselines_warn_when_a_stroke_crosses_a_previous_label() {
        let source = "sketch nested
    point A, B, C
    line Edge = A -- B
    constrain
        Edge = (0, 0) -- (60, 0)
        C = (20, 0)
    render
        dimension projection(A, C, X) below 10
        dimension Edge.length below 10
";
        let geometry = solve_geometry(source);
        let layout = layout_dimensions(&geometry, 0.25, None, None, |_| (2.0, 0.25));
        assert_eq!(layout.drawings.len(), 2);
        assert_eq!(layout.diagnostics[0].code, "dimension_collision");
        assert_eq!(layout.diagnostics[0].line, Some(9));
    }

    #[test]
    fn automatic_lane_avoids_strokes_through_a_fixed_label() {
        let source = "sketch mixed
    point A, B, D, E
    line Edge = A -- B
    constrain
        Edge = (0, 0) -- (100, 0)
        D = (45.625, -30)
        E = (45.625, -4)
    render
        dimension Edge.length below 10
        dimension projection(D, E, Y) right
";
        let geometry = solve_geometry(source);
        let layout = layout_dimensions(&geometry, 3.5, None, None, |label| {
            estimated_label(label, 3.5)
        });
        let [fixed, automatic] = layout.drawings.as_slice() else {
            panic!("expected both dimensions")
        };
        assert_eq!(fixed.anchor, Position::new(50.0, -10.0));
        assert!(
            automatic
                .strokes
                .iter()
                .all(|&edge| !crosses_box(edge, fixed.label_bounds))
        );
    }

    #[rstest]
    #[case(1.3)]
    #[case(2.52)]
    #[case(12.0)]
    fn rounded_slot_labels_stay_apart_at_preview_scales(#[case] scale: f64) {
        let geometry = solve_geometry(ROUNDED_SLOT);
        let text_height = 12.0 / scale;
        let drawings = dimension_drawings(&geometry, text_height, |label| {
            (label.len() as f64 * 7.0 / scale + 8.0 / scale, 18.0 / scale)
        });
        let [top, bottom, right, left] = drawings.as_slice() else {
            panic!("the slot has four size dimensions");
        };
        assert_eq!(top.label, "30 mm");
        assert_eq!(bottom.label, "30 mm");
        let bounds = view_bounds(&geometry);
        assert!(top.anchor.y > bounds.max.y);
        assert!(bottom.anchor.y < bounds.min.y);
        for (index, drawing) in drawings.iter().enumerate() {
            for previous in &drawings[..index] {
                assert!(!overlap(drawing.label_bounds, previous.label_bounds));
            }
        }
        for (index, drawing) in [right, left].into_iter().enumerate() {
            assert_eq!(drawing.label, "R5 mm");
            assert_eq!(
                drawing.strokes[0][0],
                geometry.arcs[index].point_at(&geometry, 0.5)
            );
        }
    }

    #[test]
    fn overlapping_spans_get_separate_lanes_with_the_shorter_span_inside() {
        let source = "sketch nested
    point A, B, C, D
    line Longer = A -- B
    line Shorter = C -- D
    constrain
        Longer = (0, 0) -- (25, 0)
        Shorter = (5, 0) -- (25, 0)
    render
        dimensions on
";
        let geometry = solve_geometry(source);
        let drawings = dimension_drawings(&geometry, 1.0, |_| (2.0, 5.0));
        let [longer, shorter] = drawings.as_slice() else {
            panic!("both line dimensions must be visible");
        };
        assert!(longer.anchor.y < shorter.anchor.y);
        assert!(!overlap(longer.label_bounds, shorter.label_bounds));
        assert!(!shared_lane(longer.baseline, shorter.baseline, 1.0));
    }

    #[test]
    fn diameter_label_avoids_a_nearby_stroke() {
        let source = "sketch clearance
    point A, B
    line Nearby = A -- B
    circle Hole
    constrain
        Nearby = (0, 4.8) -- (10, 4.8)
        Hole = (0, 0) radius 5
    render
        dimensions on
";
        let geometry = solve_geometry(source);
        let drawings = dimension_drawings(&geometry, 1.0, |label| estimated_label(label, 1.0));
        let stroke = [
            geometry.points[geometry.lines[0].start].position,
            geometry.points[geometry.lines[0].end].position,
        ];
        assert_eq!(drawings[1].label, "Ø10 mm");
        assert!(!crosses_box(stroke, drawings[1].label_bounds));
    }

    fn dimensioned_edge(length: u32) -> String {
        format!(
            "sketch edge
    point A, B
    line Edge = A -- B
    constrain
        Edge = (0, 0) -- ({length}, 0)
    render
        dimension Edge.length"
        )
    }

    #[test]
    fn preview_can_flip_an_automatic_dimension_but_respects_an_explicit_side() {
        let source = dimensioned_edge(10);
        let viewport = Bounds {
            min: Position::new(-2.0, -0.3),
            max: Position::new(12.0, 3.0),
        };
        let render = |source: &str| {
            let geometry = solve_geometry(source);
            preview_dimension_drawings(
                &geometry,
                1.0,
                DimensionViewport {
                    canvas: viewport,
                    labels: viewport,
                },
                |_| (4.0, 1.0),
            )
        };
        let (drawings, hidden) = render(&source);
        assert_eq!(hidden, 0);
        assert!(drawings[0].anchor.y > 0.0);
        assert!(contains(viewport, drawings[0].label_bounds));

        let (drawings, hidden) = render(&format!("{source} below"));
        assert_eq!(hidden, 1);
        assert!(drawings.is_empty());
    }

    #[test]
    fn preview_keeps_labels_for_panned_geometry_visible_under_the_readout() {
        let geometry = solve_geometry(&dimensioned_edge(100));
        let viewport = DimensionViewport {
            canvas: Bounds {
                min: Position::new(60.0, -1.0),
                max: Position::new(80.0, 8.0),
            },
            labels: Bounds {
                min: Position::new(61.0, 0.5),
                max: Position::new(79.0, 7.0),
            },
        };
        let (drawings, hidden) =
            preview_dimension_drawings(&geometry, 1.0, viewport, |_| (4.0, 1.0));
        assert_eq!(hidden, 0);
        assert_eq!(drawings.len(), 1);
        assert!(contains(viewport.labels, drawings[0].label_bounds));
        assert!(drawings[0].anchor.x > 60.0);
    }

    #[test]
    fn preview_counts_visible_round_geometry_with_an_offscreen_leader() {
        let geometry = solve_geometry(
            "sketch hole
    circle Hole
    constrain
        Hole.center = origin
        Hole.radius = 10
    render
        dimension Hole.radius",
        );
        let bounds = Bounds {
            min: Position::new(-10.1, -1.0),
            max: Position::new(-9.9, 1.0),
        };
        let viewport = DimensionViewport {
            canvas: bounds,
            labels: bounds,
        };
        let (drawings, hidden) =
            preview_dimension_drawings(&geometry, 1.0, viewport, |_| (4.0, 1.0));
        assert!(drawings.is_empty());
        assert_eq!(hidden, 1);

        let upper_left = DimensionArc {
            center: Position::new(0.0, 0.0),
            radius: 10.0,
            start: FRAC_PI_2,
            sweep: FRAC_PI_2 + 0.2,
        };
        assert!(upper_left.touches(bounds));
        assert!(
            !DimensionArc {
                sweep: -upper_left.sweep,
                ..upper_left
            }
            .touches(bounds)
        );
    }

    #[test]
    fn preview_excludes_offscreen_measurements_from_hidden_count() {
        let geometry = solve_geometry(crate::BRACKET);
        let viewport = Bounds {
            min: Position::new(1000.0, 1000.0),
            max: Position::new(1200.0, 1200.0),
        };
        let (drawings, hidden) = preview_dimension_drawings(
            &geometry,
            1.0,
            DimensionViewport {
                canvas: viewport,
                labels: viewport,
            },
            |_| (4.0, 1.0),
        );
        assert!(drawings.is_empty());
        assert_eq!(hidden, 0);
    }

    #[test]
    fn angular_rows_keep_degrees_and_disambiguate_direction_names() {
        let geometry = solve_geometry(
            "sketch angles
    render
        dimension angle(right, left)
        dimension angle(X, left)
        dimension angle(X, right)
        dimension angle(X, Back)
        dimension angle(X, Y)
    point O, R, D, B
    line right = O -- R
    line left = O -- D
    line Back = O -- B
    constrain
        O = origin
        R = (10, 0)
        D = (0, -10)
        B = (-10, 0)",
        );
        let drawings = dimension_drawings(&geometry, 0.5, |label| estimated_label(label, 0.5));
        assert_eq!(
            drawings
                .iter()
                .map(|drawing| drawing.label.as_str())
                .collect::<Vec<_>>(),
            ["90°", "90°", "0°", "180°", "-90°"]
        );
        assert!(drawings[2].arc.is_none());
        let bounds = Bounds {
            min: Position::new(-100.0, -100.0),
            max: Position::new(100.0, 100.0),
        };
        let (drawings, hidden) = preview_dimension_drawings(
            &geometry,
            0.5,
            DimensionViewport {
                canvas: bounds,
                labels: bounds,
            },
            |label| estimated_label(label, 0.5),
        );
        assert_eq!(hidden, 0);
        assert_eq!(drawings.last().unwrap().label, "-90°");
    }

    #[test]
    fn angular_rows_hold_major_sweeps_and_use_true_arcs_in_exports() {
        let source = "sketch sweep
    point A, B, O
    arc Cap = A -- B around O
    constrain
        A = (10, 0)
        B = (0, 10)
        O = origin
        Cap.sweep = 270
    render
        dimension Cap.sweep";
        let geometry = solve_geometry(source);
        let drawings = dimension_drawings(&geometry, 0.5, |label| estimated_label(label, 0.5));
        assert_eq!(drawings[0].label, "270°");
        let curve = drawings[0].arc.unwrap();
        assert!(curve.sweep < -PI);
        assert!(curve.extrema().any(|point| point.x < -10.0));
        let svg = crate::render_svg(&geometry);
        assert_eq!(svg.matches("<path ").count(), 2);
        assert!(svg.contains(">270°</text>"));
        let dxf = crate::render_dxf(&geometry);
        assert!(dxf.contains("0\nARC\n100\nAcDbEntity\n8\nDIMENSIONS"));
        assert!(dxf.contains("270%%d"));
        let opposite = source
            .replace("B = (0, 10)", "B = (0, -10)")
            .replace("Cap.sweep = 270", "Cap.sweep = -270");
        let geometry = solve_geometry(&opposite);
        let drawings = dimension_drawings(&geometry, 0.5, |label| estimated_label(label, 0.5));
        assert_eq!(drawings[0].label, "-270°");
        assert!(drawings[0].arc.unwrap().sweep > PI);
        let error = parse(&source.replace("dimension Cap.sweep", "dimension Cap.sweep above"))
            .expect_err("explicit sweep placement");
        assert!(error.message.contains("automatic placement"));
    }

    #[test]
    fn short_dimensions_put_labels_outside_the_arrow_span() {
        let start = Position::new(0.0, 0.0);
        let end = Position::new(4.0, 0.0);
        let drawing = linear(
            [start, end],
            [start, end],
            Position::new(0.0, 1.0),
            1.0,
            (6.0, 1.0),
            0.0,
            None,
        );
        assert!(drawing.label_bounds.min.x > end.x);
        assert!(
            drawing
                .strokes
                .iter()
                .any(|[a, b]| a.x == start.x && b.x < start.x)
        );
        assert!(
            drawing
                .strokes
                .iter()
                .any(|[a, b]| a.x == end.x && b.x > end.x)
        );
    }

    #[test]
    fn ellipse_dimensions_use_semi_axes_and_directed_contact() {
        let sketch = crate::parse("sketch dimensions\n    point A, B").unwrap();
        let mut geometry = crate::solve(&sketch).geometry.unwrap();
        geometry.curves.push(crate::SolvedCurve {
            name: "Trim".into(),
            construction: false,
            endpoints: Some([0, 1]),
            shape: CurveShape::Ellipse {
                center: Position::new(0.0, 0.0),
                major: Position::new(4.0, 0.0),
                minor: Position::new(0.0, 2.0),
                start: 0.0,
                sweep: -FRAC_PI_2,
            },
        });
        let dimension = |measure| DimensionAnnotation {
            named_reference: false,
            source_line: 1,
            measure,
            placement: DimensionPlacement::AUTO,
            format: DimensionFormat::Default,
            driver: None,
            expression: None,
        };
        for (axis, size) in [(EllipseAxis::Major, 4.0), (EllipseAxis::Minor, 2.0)] {
            let measure = DimensionMeasure::Linear(Measure::EllipseAxis(0, axis));
            assert_eq!(
                graphic(&geometry, dimension(measure)).unwrap().value(),
                size
            );
        }
        let top = Position::new(0.0, 2.0);
        assert!(contact_ray(&geometry, Locus::Curve(0), top).is_none());
        let supported = contact_ray(&geometry, Locus::SupportingCurve(0), top).unwrap();
        assert!(supported.0.x > 1.0 - 1e-12);
        assert_eq!(
            angular_value(&geometry, AngularMeasure::CurveSweep(0)),
            Some(90.0)
        );
        assert!(
            graphic(
                &geometry,
                dimension(DimensionMeasure::Angular(AngularMeasure::CurveSweep(0)))
            )
            .is_none()
        );
    }

    #[test]
    fn conic_contact_checked_against_trim_orientation_and_branch() {
        let sketch = crate::parse("sketch conic_dimensions\n    point A, B").unwrap();
        let mut geometry = crate::solve(&sketch).geometry.unwrap();
        geometry.curves = vec![
            crate::SolvedCurve {
                name: "Parabola".into(),
                construction: false,
                endpoints: Some([0, 1]),
                shape: CurveShape::Parabola {
                    vertex: Position::new(0.0, 0.0),
                    tangent: Position::new(1.0, 0.0),
                    quadratic: Position::new(0.0, 0.25),
                    start: 2.0,
                    end: -2.0,
                },
            },
            crate::SolvedCurve {
                name: "Hyperbola".into(),
                construction: false,
                endpoints: Some([0, 1]),
                shape: CurveShape::Hyperbola {
                    center: Position::new(0.0, 0.0),
                    transverse: Position::new(3.0, 0.0),
                    conjugate: Position::new(0.0, 2.0),
                    start: -1.0,
                    end: 1.0,
                },
            },
        ];
        let beyond = Position::new(3.0, 2.25);
        assert!(contact_ray(&geometry, Locus::Curve(0), beyond).is_none());
        let tangent = contact_ray(&geometry, Locus::SupportingCurve(0), beyond)
            .unwrap()
            .0;
        assert!(tangent.x < 0.0 && tangent.y < 0.0);
        let reverse_branch = Position::new(-3.0, 0.0);
        assert!(contact_ray(&geometry, Locus::SupportingCurve(1), reverse_branch).is_none());

        for (index, size, expected) in [
            (0, ConicSize::Focal, 0.25),
            (1, ConicSize::Transverse, 3.0),
            (1, ConicSize::Conjugate, 2.0),
        ] {
            let annotation = DimensionAnnotation {
                named_reference: false,
                source_line: 1,
                measure: DimensionMeasure::Linear(Measure::ConicSize(index, size)),
                placement: DimensionPlacement::AUTO,
                format: DimensionFormat::Default,
                driver: None,
                expression: None,
            };
            assert_eq!(graphic(&geometry, annotation).unwrap().value(), expected);
        }
    }

    #[test]
    fn spline_contact_annotation_uses_a_point_on_its_visible_trim_or_support() {
        let sketch = crate::parse("sketch spline_dimensions\n    point A, B").unwrap();
        let mut geometry = crate::solve(&sketch).geometry.unwrap();
        geometry.curves = vec![crate::SolvedCurve {
            name: "Trim".into(),
            construction: false,
            endpoints: Some([0, 1]),
            shape: CurveShape::Spline {
                degree: 2,
                controls: vec![
                    Position::new(2.0, 0.0),
                    Position::new(2.0, 2.0),
                    Position::new(0.0, 2.0),
                ],
                weights: vec![1.0, 2.0_f64.sqrt().recip(), 1.0],
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
                start: 0.0,
                end: 0.5,
            },
        }];
        let beyond = Position::new(0.0, 2.0);
        assert!(contact_ray(&geometry, Locus::Curve(0), beyond).is_none());
        let tangent = contact_ray(&geometry, Locus::SupportingCurve(0), beyond)
            .unwrap()
            .0;
        assert!(tangent.x < -1.0 + 1e-12);
        assert!(
            contact_ray(
                &geometry,
                Locus::SupportingCurve(0),
                Position::new(2.0, 2.0)
            )
            .is_none()
        );
    }
}
