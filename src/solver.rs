use super::*;
use crate::source_map::SketchMobility;
use planar::PointRef;
use smallvec::SmallVec;
use std::borrow::Cow;
use std::f64::consts::TAU;
use std::sync::Arc;

mod arc_direction;
mod drag;
mod driven;
mod incremental;
mod lattice;
mod preview;
mod rank;
pub use preview::PreviewSolver;
use rank::rank;

const FEASIBILITY: f64 = 1e-9;
const BRANCH_LIMIT: usize = 8;
const BRANCH_TOLERANCE: f64 = 1e-5;

// Most relations produce at most four rows. Larger poses can spill without
// imposing a fixed limit on the residual count.
pub(super) type ResidualValues = SmallVec<[f64; 4]>;

/// Equality rows precede inequality violations in the same buffer.
pub(super) struct Residuals {
    values: ResidualValues,
    equality_count: usize,
}

impl Residuals {
    pub(super) fn equalities(values: ResidualValues) -> Self {
        Self {
            equality_count: values.len(),
            values,
        }
    }

    pub(super) fn with_bounds(mut self, bounds: impl IntoIterator<Item = f64>) -> Self {
        self.values.extend(bounds);
        self
    }

    fn max_abs(&self) -> f64 {
        self.values.iter().copied().fold(0.0_f64, |max, value| {
            if value.is_finite() {
                max.max(value.abs())
            } else {
                f64::INFINITY
            }
        })
    }

    pub(super) fn equalities_slice(&self) -> &[f64] {
        &self.values[..self.equality_count]
    }

    pub(super) fn bounds_slice(&self) -> &[f64] {
        &self.values[self.equality_count..]
    }
}

struct ParentSets(Vec<usize>);

impl ParentSets {
    fn root(&mut self, mut index: usize) -> usize {
        while self.0[index] != index {
            let parent = self.0[index];
            self.0[index] = self.0[parent];
            index = parent;
        }
        index
    }

    fn link(&mut self, parameters: &[usize]) {
        let Some((&first, others)) = parameters.split_first() else {
            return;
        };
        let root = self.root(first);
        for &parameter in others {
            let other = self.root(parameter);
            self.0[other] = root;
        }
    }
}

struct Metrics {
    hard_max: f64,
    soft_cost: f64,
    cost: f64,
}

struct Graph<'a> {
    sketch: &'a Sketch,
    point_vertices: &'a [usize],
    scale: f64,
    edges: Vec<Edge<'a>>,
}

#[derive(Clone)]
struct Edge<'a> {
    constraint: Cow<'a, Constraint>,
    parameters: Vec<usize>,
}

impl<'a> Graph<'a> {
    fn new(sketch: &'a Sketch, vertices: &'a [usize]) -> Self {
        let scale = Self::normalization_scale(sketch, vertices);
        let directions = arc_direction::directions(sketch);
        let intrinsic =
            sketch
                .arcs
                .iter()
                .zip(directions)
                .enumerate()
                .map(|(index, (arc, direction))| {
                    Cow::Owned(Constraint {
                        line: arc.source_line,
                        soft: false,
                        disabled: false,
                        relation: Relation::Planar(Planar::CircularArc {
                            index,
                            default_counterclockwise: direction.default_counterclockwise,
                            seed_clockwise: direction.seed_clockwise,
                        }),
                    })
                });
        let intrinsic_curves = sketch.curves.iter().enumerate().map(|(index, curve)| {
            Cow::Owned(Constraint {
                line: curve.source_line,
                soft: false,
                disabled: false,
                relation: Relation::Planar(Planar::IntrinsicCurve(index)),
            })
        });
        let edges = intrinsic
            .chain(intrinsic_curves)
            .chain(
                sketch
                    .active_constraints()
                    .filter(|constraint| !matches!(constraint.relation, Relation::Snap(_)))
                    .map(Cow::Borrowed),
            )
            .map(|constraint| {
                let point = |index| point_pair(2 * index);
                let line = |index: usize| {
                    let line = &sketch.lines[index];
                    [point(line.start), point(line.end)]
                };
                let center = |index| point_pair(sketch.circle_offset(index));
                let mut parameters = match constraint.relation {
                    Relation::Fix(index, _) => point(index).to_vec(),
                    Relation::Horizontal(index)
                    | Relation::Vertical(index)
                    | Relation::Length(index, _)
                    | Relation::MinLength(index, _) => line(index).as_flattened().to_vec(),
                    Relation::Parallel(a, b) | Relation::Perpendicular(a, b) => {
                        [line(a), line(b)].as_flattened().as_flattened().to_vec()
                    }
                    Relation::Midpoint(circle, a, b) => {
                        [center(circle), point(a), point(b)].as_flattened().to_vec()
                    }
                    Relation::Center(circle, p) => {
                        [center(circle), point(p)].as_flattened().to_vec()
                    }
                    Relation::Diameter(circle, _) => vec![sketch.circle_offset(circle) + 2],
                    Relation::Snap(_) => unreachable!("site membership is checked in world space"),
                    Relation::Planar(ref relation) => relation.parameters(sketch),
                };
                parameters.sort_unstable();
                parameters.dedup();
                Edge {
                    constraint,
                    parameters,
                }
            })
            .collect();
        Self {
            sketch,
            point_vertices: &vertices[..sketch.points.len()],
            scale,
            edges,
        }
    }

    fn without_implied_trim_rows(&self) -> Option<Self> {
        let implied = |edge: &Edge<'_>| {
            matches!(
                edge.constraint.relation,
                Relation::Planar(Planar::IntrinsicCurve(index))
                    if planar::curves::trim_has_explicit_endpoints(self.sketch, index)
            )
        };
        self.edges.iter().any(implied).then(|| Self {
            edges: self
                .edges
                .iter()
                .filter(|edge| !implied(edge))
                .cloned()
                .collect(),
            sketch: self.sketch,
            point_vertices: self.point_vertices,
            scale: self.scale,
        })
    }

    fn normalization_scale(sketch: &Sketch, vertices: &[usize]) -> f64 {
        let mut dimensions: Vec<_> = sketch
            .active_constraints()
            .filter(|constraint| !constraint.soft)
            .filter_map(|constraint| match constraint.relation {
                Relation::Length(_, size)
                | Relation::Diameter(_, size)
                | Relation::MinLength(_, size) => Some(size),
                Relation::Planar(ref relation) => relation.dimension_scale(),
                _ => None,
            })
            .collect();
        if dimensions.is_empty() && !sketch.arcs.is_empty() {
            let mut locked = vec![None; vertices.len()];
            locked[vertices[PointRef::Origin.slot(sketch)]] = Some(Position::new(0.0, 0.0));
            for (point, position) in sketch
                .active_constraints()
                .filter(|constraint| !constraint.soft)
                .flat_map(|constraint| constraint.relation.point_locks())
            {
                locked[vertices[point.slot(sketch)]] = Some(position);
            }
            for arc in &sketch.arcs {
                let [start, end, center] =
                    [arc.start, arc.end, arc.center].map(|point| locked[vertices[point]]);
                if let Some(center) = center {
                    dimensions.extend(
                        [start, end]
                            .into_iter()
                            .flatten()
                            .map(|endpoint| endpoint.minus(center).norm())
                            .filter(|radius| *radius > 1e-9),
                    );
                }
            }
        }
        dimensions.sort_by(f64::total_cmp);
        dimensions
            .get(dimensions.len() / 2)
            .copied()
            .unwrap_or(20.0)
    }

    fn residual(&self, relation: &Relation, x: &[f64]) -> Residuals {
        let point = |index| position(x, 2 * index);
        let line = |index: usize| {
            let line = &self.sketch.lines[index];
            point(line.end).minus(point(line.start))
        };
        let circle = |index| position(x, self.sketch.circle_offset(index));
        let pair = |position: Position| ResidualValues::from_slice(&[position.x, position.y]);
        let equalities = match *relation {
            Relation::Planar(ref relation) => {
                return relation.residual(&planar::Evaluation {
                    sketch: self.sketch,
                    scale: self.scale,
                    values: x,
                });
            }
            Relation::Fix(index, target) => pair(
                point(index).minus(Position::new(target.x / self.scale, target.y / self.scale)),
            ),
            Relation::Horizontal(index) => ResidualValues::from_slice(&[line(index).y]),
            Relation::Vertical(index) => ResidualValues::from_slice(&[line(index).x]),
            Relation::Parallel(a, b) => {
                ResidualValues::from_slice(&[line(a).unit().cross(line(b).unit())])
            }
            Relation::Perpendicular(a, b) => {
                ResidualValues::from_slice(&[line(a).unit().dot(line(b).unit())])
            }
            Relation::Length(index, size) => {
                ResidualValues::from_slice(&[line(index).norm() - size / self.scale])
            }
            Relation::Midpoint(index, a, b) => {
                pair(circle(index).minus(point(a).midpoint(point(b))))
            }
            Relation::Center(index, p) => pair(circle(index).minus(point(p))),
            Relation::Diameter(index, size) => {
                let diameter = 2.0 * x[self.sketch.circle_offset(index) + 2];
                ResidualValues::from_slice(&[diameter - size / self.scale])
            }
            Relation::MinLength(index, size) => {
                let gap = line(index).norm() - size / self.scale;
                return Residuals {
                    values: ResidualValues::from_slice(&[gap.min(0.0)]),
                    equality_count: 0,
                };
            }
            Relation::Snap(_) => unreachable!("site membership is checked in world space"),
        };
        Residuals::equalities(equalities)
    }

    // Store derivatives only for the parameters this edge can read. The
    // caller reuses the probe and output buffers across edges.
    fn differentiate(
        &self,
        relation: &Relation,
        parameters: &[usize],
        probe: &mut [f64],
        rows: &mut Vec<f64>,
        equalities_only: bool,
    ) -> Residuals {
        let residual = self.residual(relation, probe);
        let row_count = if equalities_only {
            residual.equality_count
        } else {
            residual.values.len()
        };
        let columns = parameters.len();
        rows.resize(row_count * columns, 0.0);
        if row_count == 0 {
            return residual;
        }
        for (col, &index) in parameters.iter().enumerate() {
            let value = probe[index];
            let step = (value.abs() * 1e-12).max(1e-6);
            probe[index] = value + step;
            let plus = self.residual(relation, probe);
            probe[index] = value - step;
            let minus = self.residual(relation, probe);
            debug_assert_eq!(plus.values.len(), residual.values.len());
            debug_assert_eq!(minus.values.len(), residual.values.len());
            probe[index] = value;
            for (row, (plus, minus)) in plus
                .values
                .iter()
                .zip(&minus.values)
                .take(row_count)
                .enumerate()
            {
                rows[row * columns + col] = (plus - minus) / (2.0 * step);
            }
        }
        residual
    }

    fn metrics(&self, x: &[f64], soft_weight: f64) -> Metrics {
        let mut hard = 0.0_f64;
        let mut hard_cost = 0.0;
        let mut soft_cost = 0.0;
        for edge in &self.edges {
            let residuals = self.residual(&edge.constraint.relation, x);
            if edge.constraint.soft {
                soft_cost += squared_norm(&residuals.values);
            } else {
                hard = hard.max(residuals.max_abs());
                hard_cost += squared_norm(&residuals.values);
            }
        }
        Metrics {
            hard_max: hard,
            soft_cost,
            cost: hard_cost + soft_weight.powi(2) * soft_cost,
        }
    }

    fn valid_entities(&self, x: &[f64]) -> bool {
        x.iter().all(|value| value.is_finite())
            && self.sketch.lines.iter().all(|line| {
                position(x, 2 * line.start)
                    .minus(position(x, 2 * line.end))
                    .norm()
                    * self.scale
                    > 1e-9
            })
            && (0..self.sketch.circles.len())
                .all(|index| x[self.sketch.circle_offset(index) + 2] * self.scale > 1e-9)
            && self.sketch.arcs.iter().enumerate().all(|(index, arc)| {
                let start = position(x, 2 * arc.start);
                let end = position(x, 2 * arc.end);
                let center = position(x, 2 * arc.center);
                let from = start.minus(center);
                let to = end.minus(center);
                let sweep = x[self.sketch.arc_offset(index)].abs();
                sweep > 0.0
                    && sweep < TAU
                    && [from, to, end.minus(start)]
                        .iter()
                        .all(|offset| offset.norm() * self.scale > 1e-9)
            })
    }

    fn valid_relation(&self, relation: &Relation, x: &[f64]) -> bool {
        match relation {
            Relation::Planar(relation) => relation.valid(&planar::Evaluation {
                sketch: self.sketch,
                scale: self.scale,
                values: x,
            }),
            _ => true,
        }
    }

    fn valid_geometry(&self, x: &[f64]) -> bool {
        self.valid_entities(x)
            && self
                .edges
                .iter()
                .filter(|edge| !edge.constraint.soft)
                .all(|edge| self.valid_relation(&edge.constraint.relation, x))
    }

    fn geometry(
        &self,
        x: &[f64],
        pins: &[(PointRef, Position)],
        retained: Option<(&Geometry, &[Option<f64>])>,
    ) -> Geometry {
        self.geometry_for_scope(x, pins, retained, None)
    }

    fn geometry_for_scope(
        &self,
        x: &[f64],
        pins: &[(PointRef, Position)],
        retained: Option<(&Geometry, &[Option<f64>])>,
        affected: Option<&[bool]>,
    ) -> Geometry {
        let sketch = self.sketch;
        let scalar = |index| {
            retained
                .and_then(|(_, world)| world[index])
                .unwrap_or(x[index] * self.scale)
        };
        let coordinate = |offset| {
            // Preserve the chosen world-space site through normalization.
            if let Some((_, target)) = pins
                .iter()
                .find(|(point, _)| point.offset(sketch) == Some(offset))
            {
                return *target;
            }
            Position::new(scalar(offset), scalar(offset + 1))
        };
        // Grid pins can provide new world-space values. Use a dependency
        // mask to distinguish their curves from retained ones.
        let reusable_curves =
            retained.filter(|_| affected.is_some() || !sketch.has_grid_constraints());
        let mut geometry = Geometry {
            name: sketch.name.clone(),
            units: sketch.units,
            grid: sketch.grid,
            points: sketch
                .points
                .iter()
                .enumerate()
                .map(|(index, entity)| SolvedPoint {
                    name: entity.name.clone(),
                    construction: entity.construction,
                    position: coordinate(2 * index),
                })
                .collect(),
            lines: sketch
                .lines
                .iter()
                .map(|line| SolvedLine {
                    name: line.declaration.name.clone(),
                    construction: line.declaration.construction,
                    start: line.start,
                    end: line.end,
                    style: line.style,
                })
                .collect(),
            circles: sketch
                .circles
                .iter()
                .enumerate()
                .map(|(index, entity)| {
                    let offset = sketch.circle_offset(index);
                    SolvedCircle {
                        name: entity.name.clone(),
                        construction: entity.construction,
                        center: coordinate(offset),
                        radius: scalar(offset + 2),
                    }
                })
                .collect(),
            arcs: sketch
                .arcs
                .iter()
                .enumerate()
                .map(|(index, arc)| {
                    let center = position(x, 2 * arc.center);
                    let from = position(x, 2 * arc.start).minus(center);
                    SolvedArc {
                        name: arc.declaration.name.clone(),
                        start: arc.start,
                        end: arc.end,
                        center: arc.center,
                        radius: retained
                            .filter(|(_, world)| world[sketch.arc_offset(index)].is_some())
                            .map_or(from.norm() * self.scale, |(previous, _)| {
                                previous.arcs[index].radius
                            }),
                        sweep: retained
                            .and_then(|(_, world)| world[sketch.arc_offset(index)])
                            .unwrap_or(x[sketch.arc_offset(index)]),
                        construction: arc.declaration.construction,
                        style: arc.style,
                    }
                })
                .collect(),
            curves: (0..sketch.curves.len())
                .map(|index| {
                    let reusable = reusable_curves.and_then(|(previous, world)| {
                        planar::curves::parameters(sketch, index)
                            .iter()
                            .all(|&parameter| {
                                world[parameter].is_some()
                                    && affected.is_none_or(|columns| !columns[parameter])
                            })
                            .then(|| previous.curves.get(index))
                            .flatten()
                    });
                    let mut curve = reusable.map_or_else(
                        || {
                            planar::curves::solve_curve(
                                sketch,
                                index,
                                |point| coordinate(2 * point),
                                |slot| x[slot],
                            )
                        },
                        |curve| {
                            let mut curve = curve.clone();
                            let declaration = &sketch.curves[index].declaration;
                            curve.name.clone_from(&declaration.name);
                            curve.construction = declaration.construction;
                            curve
                        },
                    );
                    if matches!(
                        sketch.curves[index].definition,
                        crate::curve_geometry::CurveDefinition::Spline { .. }
                    ) && let Some([start, end]) = curve.endpoints
                        && self.point_vertices[start] == self.point_vertices[end]
                    {
                        curve.endpoints = None;
                    }
                    curve
                })
                .collect(),
            render: sketch.render,
            dimension_annotations: sketch.dimension_annotations.clone(),
            drafting_annotations: sketch.drafting_annotations.clone(),
            hatch_regions: Vec::new(),
            hatch_diagnostics: Vec::new(),
            profiles: Vec::new(),
            reference_measurements: Vec::new(),
            point_vertices: Vec::new(),
        };
        if self
            .point_vertices
            .iter()
            .copied()
            .enumerate()
            .any(|(point, vertex)| point != vertex)
        {
            geometry.point_vertices = self.point_vertices.to_vec();
        }
        geometry
    }

    fn refresh_derived(&self, geometry: &mut Geometry) -> Vec<Diagnostic> {
        let mut diagnostics = topology::refresh_profiles(geometry);
        topology::hatching::refresh(geometry, &self.sketch.hatch_annotations);
        crate::references::refresh(geometry, self.sketch);
        diagnostics.extend_from_slice(&geometry.hatch_diagnostics);
        diagnostics
    }

    fn write_parameters(&self, geometry: &Geometry, result: &mut Vec<f64>) {
        write_parameters(geometry, self.scale, result);
    }

    fn checked_geometry(&self, geometry: &Geometry, parameters: &mut Vec<f64>) -> Option<Metrics> {
        self.write_parameters(geometry, parameters);
        let metrics = self.metrics(parameters, 0.0);
        (metrics.hard_max <= FEASIBILITY
            && self.valid_geometry(parameters)
            && lattice::matches_grid(self.sketch, geometry))
        .then_some(metrics)
    }
}

fn write_parameters(geometry: &Geometry, scale: f64, result: &mut Vec<f64>) {
    result.clear();
    for point in &geometry.points {
        result.extend([point.position.x / scale, point.position.y / scale]);
    }
    for circle in &geometry.circles {
        result.extend([
            circle.center.x / scale,
            circle.center.y / scale,
            circle.radius / scale,
        ]);
    }
    result.extend(geometry.arcs.iter().map(|arc| arc.sweep));
    result.extend(
        geometry
            .curves
            .iter()
            .filter_map(|curve| match curve.shape {
                CurveShape::Ellipse { sweep, .. } if curve.endpoints.is_some() => Some(sweep),
                _ => None,
            }),
    );
}

fn same_parameters(a: &[f64], b: &[f64]) -> bool {
    a.iter()
        .zip(b)
        .all(|(a, b)| (a - b).abs() <= BRANCH_TOLERANCE)
}

fn point_pair(offset: usize) -> [usize; 2] {
    [offset, offset + 1]
}

fn position(x: &[f64], index: usize) -> Position {
    Position::new(x[index], x[index + 1])
}

fn squared_norm(values: &[f64]) -> f64 {
    values.iter().map(|value| value * value).sum()
}

impl Relation {
    pub(crate) fn point_locks(&self) -> impl Iterator<Item = (PointRef, Position)> {
        let (single, group): (_, &[_]) = match self {
            Self::Fix(index, position) => (Some((PointRef::Point(*index), *position)), &[]),
            Self::Planar(Planar::FixPoint(point, position)) => (Some((*point, *position)), &[]),
            Self::Planar(Planar::Fixed(pose)) => (None, &pose.points),
            _ => (None, &[]),
        };
        single.into_iter().chain(group.iter().copied())
    }

    fn radius_locks(&self) -> impl Iterator<Item = (usize, f64)> {
        let (single, group): (_, &[_]) = match self {
            Self::Diameter(index, diameter) => (Some((*index, diameter / 2.0)), &[]),
            Self::Planar(Planar::Fixed(pose)) => (None, &pose.radii),
            Self::Planar(Planar::Rigid(group)) => (None, &group.pose.radii),
            _ => (None, &[]),
        };
        single.into_iter().chain(group.iter().copied())
    }
}

fn seed(graph: &Graph<'_>, attempt: usize) -> Vec<f64> {
    let sketch = graph.sketch;
    let mut x = Vec::with_capacity(sketch.parameter_count());
    let count = sketch.points.len().max(3) as f64;
    let rotation = (attempt / 4) as f64 * 0.49;
    let sx = if attempt & 1 == 0 { 1.0 } else { -1.0 };
    let sy = if attempt & 2 == 0 { 1.0 } else { -1.0 };
    for index in 0..sketch.points.len() {
        let angle = std::f64::consts::TAU * (index as f64 / count - 0.375) + rotation;
        x.extend([sx * angle.cos(), sy * angle.sin()]);
    }
    for index in 0..sketch.circles.len() {
        let radius = index as f64 * 0.7;
        let offset = if attempt == 0 { 0.0 } else { 0.3 };
        x.extend([
            sx * (radius * rotation.cos() + offset),
            sy * (radius * rotation.sin() + offset),
            0.25,
        ]);
    }
    let hard = || {
        sketch
            .active_constraints()
            .filter(|constraint| !constraint.soft)
    };
    for constraint in hard() {
        if let Relation::Planar(Planar::Rigid(group)) = &constraint.relation {
            let reference = group.pose.points[0].1;
            let (sin, cos) = (attempt as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
            for &(point, target) in &group.pose.points {
                if let Some(offset) = point.offset(sketch) {
                    let delta = target.minus(reference);
                    x[offset] = (reference.x + delta.x * cos - delta.y * sin) / graph.scale;
                    x[offset + 1] = (reference.y + delta.x * sin + delta.y * cos) / graph.scale;
                }
            }
        }
    }
    let mut locked = vec![false; sketch.points.len()];
    for constraint in hard() {
        for (point, target) in constraint.relation.point_locks() {
            if let PointRef::Point(index) = point {
                locked[graph.point_vertices[index]] = true;
            }
            if let Some(offset) = point.offset(sketch) {
                x[offset] = target.x / graph.scale;
                x[offset + 1] = target.y / graph.scale;
            }
        }
        for (circle, radius) in constraint.relation.radius_locks() {
            x[sketch.circle_offset(circle) + 2] = radius / graph.scale;
        }
    }
    let clockwise: Vec<_> = graph
        .edges
        .iter()
        .filter_map(|edge| {
            if let Relation::Planar(Planar::CircularArc { seed_clockwise, .. }) =
                edge.constraint.relation
            {
                Some(seed_clockwise)
            } else {
                None
            }
        })
        .collect();
    let mut targets = vec![None; sketch.arcs.len()];
    for constraint in sketch.active_constraints() {
        if let Relation::Planar(Planar::Sweep(index, degrees)) = constraint.relation
            && (!constraint.soft
                || (attempt > 0 && targets[index].is_none() && clockwise[index] == (degrees < 0.0)))
        {
            targets[index] = Some(degrees.to_radians());
        }
    }
    for (index, arc) in sketch.arcs.iter().enumerate() {
        let center = position(&x, 2 * arc.center);
        let from = position(&x, 2 * arc.start).minus(center);
        let to = position(&x, 2 * arc.end).minus(center);
        let initial = from.angle_to(to).rem_euclid(TAU);
        let initial = if initial == 0.0 || initial == TAU {
            std::f64::consts::FRAC_PI_2
        } else {
            initial
        };
        let sweep = targets[index].unwrap_or(if clockwise[index] {
            initial - TAU
        } else {
            initial
        });
        let fixed = |point: usize| locked[graph.point_vertices[point]];
        if targets[index].is_some() && fixed(arc.center) {
            let update = match (fixed(arc.start), fixed(arc.end)) {
                (true, false) => Some((arc.end, center.plus(from.rotated(sweep)))),
                (false, true) => Some((arc.start, center.plus(to.rotated(-sweep)))),
                _ => None,
            };
            if let Some((point, target)) = update {
                x[2 * point] = target.x;
                x[2 * point + 1] = target.y;
            }
        }
        x.push(sweep);
    }
    let mut continuations = SmallVec::<[(usize, usize); 4]>::new();
    for edge in &graph.edges {
        match &edge.constraint.relation {
            Relation::Planar(relation @ Planar::Extended { target, .. }) => {
                if let Some((PointRef::Point(point), position)) =
                    relation.extended_seed(&planar::Evaluation {
                        sketch,
                        scale: graph.scale,
                        values: x.as_slice(),
                    })
                    && (!locked[graph.point_vertices[point]]
                        || matches!(target, planar::ExtensionTarget::Point(_)))
                {
                    x[2 * point] = position.x;
                    x[2 * point + 1] = position.y;
                }
            }
            Relation::Planar(Planar::ArcContinue(part, guide)) => {
                continuations.push((*part, *guide));
            }
            _ => {}
        }
    }
    for (part, guide) in continuations {
        if targets[part].is_some() {
            continue;
        }
        let tail = &sketch.arcs[part];
        let start = position(&x, 2 * sketch.arcs[guide].end);
        let center = position(&x, 2 * tail.center);
        let end = position(&x, 2 * tail.end);
        let direction = x[sketch.arc_offset(guide)].signum();
        let travel = (start.minus(center).angle_to(end.minus(center)) * direction).rem_euclid(TAU);
        if travel > 0.0 {
            x[sketch.arc_offset(part)] = travel * direction;
        }
    }
    planar::curves::seed_trims(sketch, &mut x, attempt);
    x
}

#[derive(Default)]
struct SolverWorkspace {
    probe: Vec<f64>,
    jacobian: Vec<f64>,
    normal: Vec<f64>,
    rhs: Vec<f64>,
    candidate: Vec<f64>,
    active: Option<ActiveColumns>,
    column_ends: Vec<usize>,
}

struct ActiveColumns {
    parameters: Vec<usize>,
    index: Vec<usize>,
}

impl ActiveColumns {
    fn new(count: usize, parameters: impl Iterator<Item = usize>) -> Self {
        let parameters: Vec<_> = parameters.collect();
        let mut index = vec![usize::MAX; count];
        for (local, &parameter) in parameters.iter().enumerate() {
            index[parameter] = local;
        }
        Self { parameters, index }
    }

    fn without_pins(
        count: usize,
        parameters: impl Iterator<Item = usize>,
        offsets: impl Iterator<Item = usize>,
    ) -> Self {
        let mut pinned = vec![false; count];
        for offset in offsets {
            pinned[offset..offset + 2].fill(true);
        }
        Self::new(count, parameters.filter(|&i| !pinned[i]))
    }

    fn fixed_hard_edges<'a, 's>(&self, graph: &'a Graph<'s>) -> Vec<&'a Edge<'s>> {
        graph
            .edges
            .iter()
            .filter(|edge| {
                !edge.constraint.soft && edge.parameters.iter().all(|&i| !self.contains(i))
            })
            .collect()
    }

    fn contains(&self, parameter: usize) -> bool {
        self.index[parameter] != usize::MAX
    }
}

fn elimination_column_ends(graph: &Graph<'_>, active: Option<&ActiveColumns>) -> Vec<usize> {
    let count = active.map_or(graph.sketch.parameter_count(), |active| {
        active.parameters.len()
    });
    let mut sets = ParentSets((0..count).collect());
    let mut free = SmallVec::<[usize; 8]>::new();
    for edge in &graph.edges {
        if let Some(active) = active {
            free.clear();
            free.extend(
                edge.parameters
                    .iter()
                    .map(|&index| active.index[index])
                    .filter(|&index| index != usize::MAX),
            );
            sets.link(&free);
        } else {
            sets.link(&edge.parameters);
        }
    }
    let mut ends = vec![0; count];
    for column in 0..count {
        ends[sets.root(column)] = column + 1;
    }
    // A pivot and any fill it introduces stay within the same component.
    // Keep global column and row order, including for interleaved components.
    let mut ends_by_column: Vec<_> = (0..count).map(|column| ends[sets.root(column)]).collect();
    if ends_by_column.iter().all(|&end| end == count) {
        ends_by_column.clear();
    }
    ends_by_column
}

fn violates_fixed_edge(graph: &Graph<'_>, edges: &[&Edge<'_>], values: &[f64]) -> bool {
    edges
        .iter()
        .any(|edge| graph.residual(&edge.constraint.relation, values).max_abs() > FEASIBILITY)
}

impl SolverWorkspace {
    fn refine_candidate(
        &mut self,
        graph: &Graph<'_>,
        initial: Vec<f64>,
        has_preferences: bool,
        cancelled: &impl Fn() -> bool,
    ) -> Option<Vec<f64>> {
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.parameters.is_empty())
        {
            return (!cancelled()).then_some(initial);
        }
        let x = self.improve(graph, initial, 0.0, 80, cancelled)?;
        if !has_preferences {
            return Some(x);
        }
        let metrics = graph.metrics(&x, 0.0);
        let mut preferred = x.clone();
        for weight in [0.2, 0.02, 0.002] {
            preferred = self.improve(graph, preferred, weight, 50, cancelled)?;
        }
        preferred = self.improve(graph, preferred, 0.0, 60, cancelled)?;
        let best = graph.metrics(&preferred, 0.0);
        if best.hard_max <= FEASIBILITY
            && graph.valid_geometry(&preferred)
            && (metrics.hard_max > FEASIBILITY
                || !graph.valid_geometry(&x)
                || best.soft_cost < metrics.soft_cost)
        {
            return Some(preferred);
        }
        Some(x)
    }

    fn improve(
        &mut self,
        graph: &Graph<'_>,
        mut x: Vec<f64>,
        soft_weight: f64,
        iterations: usize,
        cancelled: &impl Fn() -> bool,
    ) -> Option<Vec<f64>> {
        let n = self
            .active
            .as_ref()
            .map_or(x.len(), |active| active.parameters.len());
        self.probe.resize(x.len(), 0.0);
        self.normal.resize(n * n, 0.0);
        self.rhs.resize(n, 0.0);
        self.candidate.resize(x.len(), 0.0);
        let mut damping: f64 = 1e-3;
        let mut metrics = graph.metrics(&x, soft_weight);
        for _ in 0..iterations {
            if cancelled() {
                return None;
            }
            if (soft_weight == 0.0 && metrics.hard_max <= FEASIBILITY / 8.0)
                || metrics.cost <= 1e-28
            {
                break;
            }
            self.assemble(graph, &x, soft_weight, damping);
            let solved = eliminate(&mut self.normal, &mut self.rhs, &self.column_ends);
            if !self.column_ends.is_empty()
                && (!solved || self.rhs.iter().any(|value| !value.is_finite()))
            {
                // In exceptional arithmetic, multiplying by a structural zero
                // can still propagate a nonfinite value. Retry the original solve.
                self.assemble(graph, &x, soft_weight, damping);
                if !eliminate(&mut self.normal, &mut self.rhs, &[]) {
                    break;
                }
            } else if !solved {
                break;
            }
            if let Some(active) = &self.active {
                self.candidate.copy_from_slice(&x);
                for (&index, &delta) in active.parameters.iter().zip(&self.rhs) {
                    self.candidate[index] += delta;
                }
            } else {
                for ((candidate, &value), &delta) in
                    self.candidate.iter_mut().zip(&x).zip(&self.rhs)
                {
                    *candidate = value + delta;
                }
            }
            let next = graph.metrics(&self.candidate, soft_weight);
            if next.cost < metrics.cost && self.candidate.iter().all(|value| value.is_finite()) {
                std::mem::swap(&mut x, &mut self.candidate);
                metrics = next;
                damping = (damping / 4.0).max(1e-12);
                if squared_norm(&self.rhs) < 1e-24 {
                    break;
                }
            } else {
                damping *= 8.0;
                if damping > 1e12 {
                    break;
                }
            }
        }
        Some(x)
    }

    fn assemble(&mut self, graph: &Graph<'_>, x: &[f64], soft_weight: f64, damping: f64) {
        let n = self.rhs.len();
        self.probe.copy_from_slice(x);
        self.normal.fill(0.0);
        self.rhs.fill(0.0);
        let mut free = SmallVec::<[usize; 8]>::new();
        for edge in &graph.edges {
            let weight = if edge.constraint.soft {
                soft_weight
            } else {
                1.0
            };
            if weight == 0.0 {
                continue;
            }
            let columns = if let Some(active) = &self.active {
                free.clear();
                free.extend(
                    edge.parameters
                        .iter()
                        .copied()
                        .filter(|&i| active.contains(i)),
                );
                free.as_slice()
            } else {
                &edge.parameters
            };
            if columns.is_empty() {
                continue;
            }
            let residuals = graph.differentiate(
                &edge.constraint.relation,
                columns,
                &mut self.probe,
                &mut self.jacobian,
                false,
            );
            for (&residual, row) in residuals
                .values
                .iter()
                .zip(self.jacobian.chunks_exact_mut(columns.len()))
            {
                let residual = residual * weight;
                for value in row.iter_mut() {
                    *value *= weight;
                }
                for (col, (&i, &value)) in columns.iter().zip(row.iter()).enumerate() {
                    if value == 0.0 {
                        continue;
                    }
                    let i = self.active.as_ref().map_or(i, |active| active.index[i]);
                    self.rhs[i] -= value * residual;
                    let normal_row = &mut self.normal[i * n..][..n];
                    for (&j, &other) in columns[..=col].iter().zip(&row[..=col]) {
                        let j = self.active.as_ref().map_or(j, |active| active.index[j]);
                        normal_row[j] += value * other;
                    }
                }
            }
        }
        for i in 0..n {
            for j in 0..i {
                self.normal[j * n + i] = self.normal[i * n + j];
            }
            self.normal[i * n + i] += damping * (1.0 + self.normal[i * n + i]);
        }
    }
}

fn eliminate(matrix: &mut [f64], rhs: &mut [f64], column_ends: &[usize]) -> bool {
    let size = rhs.len();
    for col in 0..size {
        let end = column_ends.get(col).copied().unwrap_or(size);
        let pivot = (col..end)
            .max_by(|&a, &b| {
                matrix[a * size + col]
                    .abs()
                    .total_cmp(&matrix[b * size + col].abs())
            })
            .unwrap_or(col);
        if pivot != col {
            let (head, tail) = matrix.split_at_mut(pivot * size);
            head[col * size..][..size].swap_with_slice(&mut tail[..size]);
            rhs.swap(col, pivot);
        }
        let (head, tail) = matrix.split_at_mut((col + 1) * size);
        let pivot_row = &head[col * size + col..col * size + end];
        let diagonal = pivot_row[0];
        if diagonal.abs() < 1e-15 {
            return false;
        }
        let current = rhs[col];
        for (row, target) in tail.chunks_exact_mut(size).zip(&mut rhs[col + 1..end]) {
            if row[col] == 0.0 {
                continue;
            }
            let factor = row[col] / diagonal;
            for (value, pivot) in row[col..end].iter_mut().zip(pivot_row) {
                *value -= factor * pivot;
            }
            *target -= factor * current;
        }
    }
    for i in (0..size).rev() {
        let row = &matrix[i * size..][..size];
        rhs[i] = (rhs[i]
            - row[i + 1..]
                .iter()
                .zip(&rhs[i + 1..])
                .map(|(a, b)| a * b)
                .sum::<f64>())
            / row[i];
    }
    true
}

fn diagnose_dependent_rows(
    graph: &Graph<'_>,
    values: &[f64],
    dependent: &[usize],
) -> Vec<Diagnostic> {
    let mut selectors = SmallVec::<[usize; 4]>::new();
    if !dependent.is_empty() && !graph.sketch.arcs.is_empty() {
        let mut probe = values.to_vec();
        for (arc, definition) in graph.sketch.arcs.iter().enumerate() {
            let column = graph.sketch.arc_offset(arc);
            if !dependent
                .iter()
                .any(|&index| graph.edges[index].parameters.contains(&column))
            {
                continue;
            }
            // Try the complementary sweep through the same endpoints.
            let sweep = values[column];
            probe[column] = sweep - TAU.copysign(sweep);
            if graph.valid_entities(&probe) {
                let violations: SmallVec<[usize; 4]> = graph
                    .edges
                    .iter()
                    .enumerate()
                    .filter(|(_, edge)| {
                        let constraint = &edge.constraint;
                        !constraint.soft
                            && (!graph.valid_relation(&constraint.relation, &probe)
                                || graph.residual(&constraint.relation, &probe).max_abs()
                                    > FEASIBILITY)
                    })
                    .map(|(index, _)| index)
                    .collect();
                match violations.as_slice() {
                    &[index] if dependent.contains(&index) => selectors.push(index),
                    [_, _, ..] => {
                        // A point defined on the arc may need to move with it,
                        // along with geometry constrained to that point.
                        if let Some(&index) = violations.iter().find(|&&index| {
                            dependent.contains(&index)
                                && matches!(graph.edges[index].constraint.relation,
                                    Relation::Planar(Planar::Sweep(target, _)) if target == arc)
                        }) && complementary_arc_is_feasible(
                            graph,
                            &probe,
                            index,
                            column,
                            [definition.start, definition.end, definition.center],
                        ) {
                            selectors.push(index);
                        }
                    }
                    _ => {}
                }
            }
            probe[column] = sweep;
        }
    }
    dependent.iter().map(|&index| {
        let constraint = &graph.edges[index].constraint;
        let duplicate = graph.edges[..index].iter().any(|edge| {
            !edge.constraint.soft && edge.constraint.relation == constraint.relation
        });
        let (code, message) = if duplicate {
            ("redundant", "constraint repeats an earlier hard constraint")
        } else if selectors.contains(&index) {
            ("branch_selection", "constraint rules out another arc sweep through the same endpoints")
        } else {
            ("locally_dependent", "constraint adds no independent local equality and may still limit feasible geometry")
        };
        diagnostic(code, Some(constraint.line), message)
    }).collect()
}

fn complementary_arc_is_feasible(
    graph: &Graph<'_>,
    probe: &[f64],
    selector: usize,
    sweep: usize,
    fixed_points: [usize; 3],
) -> bool {
    let trial = Graph {
        sketch: graph.sketch,
        point_vertices: graph.point_vertices,
        scale: graph.scale,
        edges: graph
            .edges
            .iter()
            .enumerate()
            .filter(|(index, edge)| *index != selector && !edge.constraint.soft)
            .map(|(_, edge)| edge.clone())
            .collect(),
    };
    let mut connected = ParentSets((0..probe.len()).collect());
    for edge in &trial.edges {
        connected.link(&edge.parameters);
    }
    let root = connected.root(sweep);
    let active = ActiveColumns::without_pins(
        probe.len(),
        (0..probe.len()).filter(|&i| i != sweep && connected.root(i) == root),
        fixed_points.into_iter().map(|point| 2 * point),
    );
    if violates_fixed_edge(&trial, &active.fixed_hard_edges(&trial), probe) {
        return false;
    }
    let mut workspace = SolverWorkspace {
        active: Some(active),
        ..Default::default()
    };
    workspace
        .improve(&trial, probe.to_vec(), 0.0, 24, &|| false)
        .is_some_and(|values| {
            trial.metrics(&values, 0.0).hard_max <= FEASIBILITY && trial.valid_geometry(&values)
        })
}

fn contradiction(sketch: &Sketch, vertices: &[usize]) -> Option<Diagnostic> {
    for line in &sketch.lines {
        if vertices[line.start] == vertices[line.end] {
            return Some(diagnostic(
                "inconsistent",
                None,
                format!("coincidence collapses line '{}'", line.declaration.name),
            ));
        }
    }
    for arc in &sketch.arcs {
        let [start, end, center] = [arc.start, arc.end, arc.center].map(|index| vertices[index]);
        if start == end || start == center || end == center {
            return Some(diagnostic(
                "inconsistent",
                Some(arc.source_line),
                format!("coincidence collapses arc '{}'", arc.declaration.name),
            ));
        }
    }
    for (index, curve) in sketch.curves.iter().enumerate() {
        if let Some([center, major, minor]) = planar::curves::ellipse_tips(sketch, index)
            .map(|points| points.map(|point| vertices[point]))
            && (center == major || center == minor || major == minor)
        {
            return Some(diagnostic(
                "inconsistent",
                Some(curve.source_line),
                "coincidence collapses the ellipse axes",
            ));
        }
        if !matches!(
            curve.definition,
            crate::curve_geometry::CurveDefinition::Spline { .. }
        ) && let Some([start, end]) = curve.definition.endpoints()
            && vertices[start] == vertices[end]
        {
            return Some(diagnostic(
                "inconsistent",
                Some(curve.source_line),
                "coincidence collapses the curve trim endpoints",
            ));
        }
    }
    let origin = PointRef::Origin.slot(sketch);
    let mut fixed = vec![None; vertices.len()];
    fixed[vertices[origin]] = Some((Position::new(0.0, 0.0), None));
    let mut radii = vec![None; sketch.circles.len()];
    let mut earlier: Vec<&Constraint> = Vec::new();
    for current in sketch
        .active_constraints()
        .filter(|constraint| !constraint.soft)
    {
        for (point, position) in current.relation.point_locks() {
            let index = vertices[point.slot(sketch)];
            if let Some((earlier_position, earlier_line)) = fixed[index]
                && position != earlier_position
            {
                let message = earlier_line.map_or_else(
                    || "constraint conflicts with the sketch origin".into(),
                    |line| format!("constraint conflicts with line {line}"),
                );
                return Some(diagnostic("inconsistent", Some(current.line), message));
            }
            fixed[index] = Some((position, Some(current.line)));
        }
        for (circle, radius) in current.relation.radius_locks() {
            if let Some((earlier_radius, earlier_line)) = radii[circle]
                && radius != earlier_radius
            {
                return Some(diagnostic(
                    "inconsistent",
                    Some(current.line),
                    format!("constraint conflicts with line {earlier_line}"),
                ));
            }
            radii[circle] = Some((radius, current.line));
        }
        for previous in &earlier {
            use Relation::*;
            let conflicts = match (&previous.relation, &current.relation) {
                (Length(a, p), Length(b, q)) => a == b && p != q,
                (Length(a, p), MinLength(b, q)) | (MinLength(b, q), Length(a, p)) => {
                    a == b && p < q
                }
                (
                    MinLength(a, min),
                    Planar(crate::Planar::Bound(
                        planar::BoundSubject::Measure(planar::Measure::Length(b)),
                        planar::BoundDirection::AtMost,
                        max,
                    )),
                )
                | (
                    Planar(crate::Planar::Bound(
                        planar::BoundSubject::Measure(planar::Measure::Length(b)),
                        planar::BoundDirection::AtMost,
                        max,
                    )),
                    MinLength(a, min),
                ) => a == b && max.measure.is_none() && *min > max.offset,
                (Horizontal(a), Vertical(b)) | (Vertical(b), Horizontal(a)) => a == b,
                (Parallel(a, b), Perpendicular(c, d)) | (Perpendicular(c, d), Parallel(a, b)) => {
                    (a == c && b == d) || (a == d && b == c)
                }
                (Planar(a), Planar(b)) => a.contradicts(b),
                _ => false,
            };
            if conflicts {
                return Some(diagnostic(
                    "inconsistent",
                    Some(current.line),
                    format!("constraint conflicts with line {}", previous.line),
                ));
            }
        }
        if let Relation::Planar(Planar::SweepBound(_, direction, value)) = current.relation
            && match direction {
                planar::BoundDirection::AtLeast => value >= 360.0,
                planar::BoundDirection::AtMost => value <= -360.0,
            }
        {
            return Some(diagnostic(
                "inconsistent",
                Some(current.line),
                "sweep bound leaves no sweep with magnitude less than 360 degrees",
            ));
        }
        if let Relation::Planar(
            Planar::AngleBound(_, direction, value)
            | Planar::ContactAngleBound(_, _, _, direction, value),
        ) = current.relation
            && match direction {
                planar::BoundDirection::AtLeast => value > 180.0,
                planar::BoundDirection::AtMost => value <= -180.0,
            }
        {
            return Some(diagnostic(
                "inconsistent",
                Some(current.line),
                "angle bound leaves no signed shortest turn between -180 and 180 degrees",
            ));
        }
        if let Relation::Planar(Planar::ArcBefore(a, b, _)) = current.relation
            && vertices[a.slot(sketch)] == vertices[b.slot(sketch)]
        {
            return Some(diagnostic(
                "inconsistent",
                Some(current.line),
                "coincident points cannot have a strict order on an arc",
            ));
        }
        if matches!(current.relation, Relation::Perpendicular(a, b) if a == b) {
            return Some(diagnostic(
                "inconsistent",
                Some(current.line),
                "a nonzero line cannot be perpendicular to itself",
            ));
        }
        earlier.push(current);
    }
    for curve in &sketch.curves {
        let crate::curve_geometry::CurveDefinition::Ellipse {
            center,
            major,
            minor,
        } = curve.definition
        else {
            continue;
        };
        let [Some((center, _)), Some((major, _)), Some((minor, _))] =
            [center, major, minor].map(|point| fixed[vertices[point]])
        else {
            continue;
        };
        let a = major.minus(center);
        let b = minor.minus(center);
        if a.norm() <= 1e-9
            || b.norm() <= 1e-9
            || b.norm() > a.norm() * (1.0 + FEASIBILITY)
            || a.unit().dot(b.unit()).abs() > FEASIBILITY
        {
            return Some(diagnostic(
                "inconsistent",
                Some(curve.source_line),
                "fixed ellipse axes must be nonzero, perpendicular, and ordered major first",
            ));
        }
    }
    for constraint in sketch
        .active_constraints()
        .filter(|constraint| !constraint.soft)
    {
        let Relation::Planar(Planar::On(
            point,
            planar::Locus::Curve(index) | planar::Locus::SupportingCurve(index),
        )) = constraint.relation
        else {
            continue;
        };
        let Some([Some((center, _)), Some((major, _)), Some((minor, _))]) =
            planar::curves::ellipse_tips(sketch, index)
                .map(|points| points.map(|point| fixed[vertices[point]]))
        else {
            continue;
        };
        let Some((position, _)) = fixed[vertices[point.slot(sketch)]] else {
            continue;
        };
        let ellipse = crate::curve_geometry::Ellipse::from_tips(center, major, minor);
        if (ellipse.local(position).norm() - 1.0).abs() > FEASIBILITY {
            return Some(diagnostic(
                "inconsistent",
                Some(constraint.line),
                "fixed point does not lie on the supporting ellipse",
            ));
        }
    }
    for arc in &sketch.arcs {
        let [Some((start, _)), Some((end, _)), Some((center, _))] =
            [arc.start, arc.end, arc.center].map(|index| fixed[vertices[index]])
        else {
            continue;
        };
        let a = start.minus(center).norm();
        let b = end.minus(center).norm();
        let sweep = start.minus(center).angle_to(end.minus(center));
        if a <= 1e-9
            || b <= 1e-9
            || start.minus(end).norm() <= 1e-9
            || sweep == 0.0
            || (a - b).abs() > 1e-8 * a.max(b).max(1.0)
        {
            return Some(diagnostic(
                "inconsistent",
                Some(arc.source_line),
                format!("fixed points do not form arc '{}'", arc.declaration.name),
            ));
        }
    }
    let mut extensions = earlier
        .iter()
        .filter_map(|constraint| {
            if let Relation::Planar(relation @ Planar::Extended { .. }) = &constraint.relation {
                Some((constraint.line, relation))
            } else {
                None
            }
        })
        .peekable();
    if extensions.peek().is_some() {
        let scale = Graph::normalization_scale(sketch, vertices);
        let mut values = vec![None; sketch.parameter_count()];
        let mut record_point = |point: PointRef| {
            if let Some(offset) = point.offset(sketch)
                && let Some((position, _)) = fixed[vertices[point.slot(sketch)]]
            {
                values[offset] = Some(position.x / scale);
                values[offset + 1] = Some(position.y / scale);
            }
        };
        for point in (0..sketch.points.len())
            .map(PointRef::Point)
            .chain((0..sketch.circles.len()).map(PointRef::Center))
        {
            record_point(point);
        }
        for (index, radius) in radii.iter().enumerate() {
            values[sketch.circle_offset(index) + 2] = radius.map(|(radius, _)| radius / scale);
        }
        for constraint in &earlier {
            if let Relation::Planar(Planar::Sweep(index, degrees)) = constraint.relation {
                values[sketch.arc_offset(index)] = Some(degrees.to_radians());
            }
        }
        for (line, relation) in extensions {
            let fully_fixed = std::cell::Cell::new(true);
            let failure = relation.extension_failure(&planar::Evaluation {
                sketch,
                scale,
                values: (&|index: usize| {
                    values[index].unwrap_or_else(|| {
                        fully_fixed.set(false);
                        0.0
                    })
                }) as &dyn Fn(usize) -> f64,
            });
            if let Some(message) = failure
                && fully_fixed.get()
            {
                return Some(diagnostic("extension_hit", Some(line), message));
            }
        }
    }
    None
}

/// Solve and rank a small constraint graph, using deterministic initial samples.
pub fn solve(sketch: &Sketch) -> SolveReport {
    solve_until(sketch, &|| false, None).expect("solve without cancellation")
}

fn solve_until(
    sketch: &Sketch,
    cancelled: &impl Fn() -> bool,
    mobility: Option<&mut SketchMobility>,
) -> Option<SolveReport> {
    if sketch.has_grid_constraints() {
        return lattice::solve(sketch, cancelled, mobility);
    }
    solve_continuous(sketch, cancelled, mobility, None, &[])
}

fn solve_continuous(
    sketch: &Sketch,
    cancelled: &impl Fn() -> bool,
    mobility: Option<&mut SketchMobility>,
    hint: Option<&Geometry>,
    pins: &[(PointRef, Position)],
) -> Option<SolveReport> {
    if cancelled() {
        return None;
    }
    let vertices = planar::coincident_vertices(sketch);
    if let Some(conflict) = contradiction(sketch, &vertices) {
        return Some(SolveReport {
            status: SolveStatus::Inconsistent,
            degrees_of_freedom: None,
            max_residual: None,
            diagnostics: vec![conflict],
            geometry: None,
            alternatives: Vec::new(),
        });
    }
    let graph = Graph::new(sketch, &vertices);
    let reduced = graph.without_implied_trim_rows();
    let refinement = reduced.as_ref().unwrap_or(&graph);
    let has_preferences = sketch
        .active_constraints()
        .any(|constraint| constraint.soft);
    let mut candidates: Vec<(Vec<f64>, f64)> = Vec::new();
    let mut best_trial = (f64::INFINITY, Vec::new());
    let count = sketch.parameter_count();
    let mut workspace = SolverWorkspace::default();
    let fixed_edges = if pins.is_empty() {
        Vec::new()
    } else {
        let active = ActiveColumns::without_pins(
            count,
            0..count,
            pins.iter().filter_map(|(point, _)| point.offset(sketch)),
        );
        let fixed = active.fixed_hard_edges(&graph);
        workspace.active = Some(active);
        fixed
    };
    workspace.column_ends = elimination_column_ends(&graph, workspace.active.as_ref());
    let attempts = if hint.is_some() { 1 } else { 8 };
    for attempt in 0..attempts {
        let mut initial = if let Some(hint) = hint {
            let mut initial = Vec::new();
            graph.write_parameters(hint, &mut initial);
            initial
        } else {
            seed(&graph, attempt)
        };
        for &(point, target) in pins {
            if let Some(offset) = point.offset(sketch) {
                initial[offset] = target.x / graph.scale;
                initial[offset + 1] = target.y / graph.scale;
            }
        }
        let mut retry = None;
        let mut x = if hint.is_some() && violates_fixed_edge(&graph, &fixed_edges, &initial) {
            initial
        } else {
            retry = reduced.as_ref().map(|_| initial.clone());
            workspace.refine_candidate(refinement, initial, has_preferences, cancelled)?
        };
        let mut metrics = graph.metrics(&x, 0.0);
        let mut feasible = metrics.hard_max <= FEASIBILITY && graph.valid_geometry(&x);
        if !feasible && let Some(initial) = retry {
            // Keep the ordinary search available when removing a duplicate
            // residual changes convergence. Validation always uses all rows.
            x = workspace.refine_candidate(&graph, initial, has_preferences, cancelled)?;
            metrics = graph.metrics(&x, 0.0);
            feasible = metrics.hard_max <= FEASIBILITY && graph.valid_geometry(&x);
        }
        if !feasible {
            if candidates.is_empty() && (best_trial.1.is_empty() || metrics.hard_max < best_trial.0)
            {
                best_trial = (metrics.hard_max, x);
            }
            continue;
        }
        let cost = metrics.soft_cost;
        let underdetermined =
            attempt + 1 < attempts && !has_preferences && rank(&graph, &x, None, false).0 < x.len();
        if candidates
            .iter()
            .all(|(other, _)| !same_parameters(other, &x))
        {
            candidates.push((x, cost));
        }
        if underdetermined {
            break;
        }
    }
    if cancelled() {
        return None;
    }
    if candidates.is_empty() {
        let mut diagnostics = vec![diagnostic(
            "unresolved",
            None,
            "no feasible, nondegenerate geometry found by the sampled solver",
        )];
        for edge in graph.edges.iter().filter(|edge| !edge.constraint.soft) {
            if let Relation::Planar(Planar::IntrinsicCurve(index)) = edge.constraint.relation
                && let Some(message) = (planar::Evaluation {
                    sketch,
                    scale: graph.scale,
                    values: best_trial.1.as_slice(),
                })
                .spline_trim_failure(index)
            {
                diagnostics.push(diagnostic(
                    "ambiguous_trim",
                    Some(edge.constraint.line),
                    message,
                ));
                continue;
            }
            if let Relation::Planar(relation) = &edge.constraint.relation
                && let Some(message) = relation.extension_failure(&planar::Evaluation {
                    sketch,
                    scale: graph.scale,
                    values: best_trial.1.as_slice(),
                })
            {
                diagnostics.push(diagnostic(
                    "extension_hit",
                    Some(edge.constraint.line),
                    message,
                ));
                continue;
            }
            let max = graph
                .residual(&edge.constraint.relation, &best_trial.1)
                .max_abs();
            if max > FEASIBILITY {
                diagnostics.push(diagnostic(
                    "residual",
                    Some(edge.constraint.line),
                    format!("normalized residual {max:.3e}"),
                ));
            }
        }
        return Some(SolveReport {
            status: SolveStatus::Unresolved,
            degrees_of_freedom: None,
            max_residual: Some(best_trial.0),
            diagnostics,
            geometry: None,
            alternatives: Vec::new(),
        });
    }
    candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (x, _) = &candidates[0];
    let (equality_rank, mut diagnostics) = rank(&graph, x, mobility, true);
    let degrees = x.len() - equality_rank;
    let mut geometry = graph.geometry(x, pins, None);
    diagnostics.extend(graph.refresh_derived(&mut geometry));
    let (status, alternatives) = if degrees == 0 {
        let mut alternatives = Vec::new();
        for (values, _) in candidates.iter().skip(1) {
            if cancelled() {
                return None;
            }
            if rank(&graph, values, None, false).0 == values.len() {
                let mut alternate = graph.geometry(values, pins, None);
                graph.refresh_derived(&mut alternate);
                alternatives.push(alternate);
            }
        }
        (SolveStatus::Solved, alternatives)
    } else {
        diagnostics.push(diagnostic(
            "underdetermined",
            None,
            format!("{degrees} local degrees of freedom remain"),
        ));
        (SolveStatus::Underdetermined, Vec::new())
    };
    Some(SolveReport {
        status,
        degrees_of_freedom: Some(degrees),
        max_residual: Some(graph.metrics(x, 0.0).hard_max),
        diagnostics,
        geometry: Some(geometry),
        alternatives,
    })
}

#[cfg(test)]
mod elimination_tests {
    use super::{ActiveColumns, Graph, eliminate, elimination_column_ends};
    use crate::{parse, planar};

    #[test]
    fn elimination_components_use_the_columns_left_after_pins() {
        let sketch = parse(
            "sketch split
    point A, B, C, D, E
    constrain
        A = (1, 2)
        B = midpoint(A, D)
        C = midpoint(A, E)",
        )
        .unwrap();
        let vertices = planar::coincident_vertices(&sketch);
        let graph = Graph::new(&sketch, &vertices);
        assert!(elimination_column_ends(&graph, None).is_empty());
        let count = sketch.parameter_count();
        let active = ActiveColumns::without_pins(count, 0..count, [0].into_iter());
        assert_eq!(
            elimination_column_ends(&graph, Some(&active)),
            [6, 6, 8, 8, 6, 6, 8, 8]
        );
    }

    #[test]
    fn elimination_keeps_global_pivot_order_for_interleaved_components() {
        let matrix = [
            1.0, 0.0, 2.0, 0.0, 0.0, 4.0, 0.0, 1.0, 2.0, 0.0, 6.0, 0.0, 0.0, 1.0, 0.0, 3.0,
        ];
        let rhs = [1.0, 2.0, 3.0, 4.0];
        let (mut dense, mut expected) = (matrix, rhs);
        let (mut sparse, mut actual) = (matrix, rhs);
        assert!(eliminate(&mut dense, &mut expected, &[]));
        assert!(eliminate(&mut sparse, &mut actual, &[3, 4, 3, 4]));
        assert_eq!(dense.map(f64::to_bits), sparse.map(f64::to_bits));
        assert_eq!(expected.map(f64::to_bits), actual.map(f64::to_bits));
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;
    use crate::test_support::ROUNDED_SLOT;
    use std::cell::Cell;

    fn reuse_without_search(solver: &mut PreviewSolver, sketch: Sketch) -> Arc<SolveReport> {
        let checks = Cell::new(0);
        let report = solver
            .solve_until(sketch, || {
                checks.set(checks.get() + 1);
                checks.get() > 2
            })
            .expect("incremental update should complete without entering numerical search");
        assert_eq!(checks.get(), 2);
        report
    }

    fn diagnostic_rows(report: &SolveReport) -> Vec<(&'static str, Option<usize>, &str)> {
        report
            .diagnostics
            .iter()
            .map(|item| (item.code, item.line, item.message.as_str()))
            .collect()
    }

    #[test]
    fn declared_grid_edits_refresh_every_branch_without_search() {
        let mut solver = PreviewSolver::default();
        let original = solver.solve(parse(BRACKET).unwrap());
        let source = BRACKET.replace("units mm", "units mm\n    grid 2.5 triangular");
        let sketch = parse(&source).unwrap();
        let grid = sketch.grid();
        let updated = reuse_without_search(&mut solver, sketch);
        assert!(!original.alternatives.is_empty());
        for branch in 0..=original.alternatives.len() {
            let old = original.branch_geometry(branch).unwrap();
            let new = updated.branch_geometry(branch).unwrap();
            assert!(old.grid.is_none());
            assert_eq!(new.grid, grid);
            assert_eq!(render_svg(old), render_svg(new));
        }
        let cleared = reuse_without_search(&mut solver, parse(BRACKET).unwrap());
        assert!(cleared.geometry.as_ref().unwrap().grid.is_none());
    }

    #[test]
    fn drafting_edits_refresh_all_preview_branches_without_search() {
        let mut solver = PreviewSolver::default();
        let before = solver.solve(parse(BRACKET).unwrap());
        let source = format!("{BRACKET}\n        centerline A C\n        centermark H");
        let updated = reuse_without_search(&mut solver, parse(&source).unwrap());
        assert_eq!(updated.alternatives.len(), before.alternatives.len());
        for branch in 0..=before.alternatives.len() {
            let geometry = updated.branch_geometry(branch).unwrap();
            let prior = before.branch_geometry(branch).unwrap();
            assert_eq!(geometry.drafting_annotations.len(), 2);
            assert_eq!(geometry.points[2].position, prior.points[2].position);
            assert_eq!(geometry.profiles.len(), prior.profiles.len());
        }
    }

    #[test]
    fn moving_only_the_driving_constraint_updates_links_without_search() {
        let source = BRACKET.replace("dimensions on", "dimension AB.length");
        let before = source.replace("AB.length = 80\n", "AB.length = 80\n        # main span\n");
        let after = source.replace(
            "        AB.length = 80",
            "        # main span\n        AB.length = 80",
        );
        let mut solver = PreviewSolver::default();
        let initial = solver.solve(parse(&before).unwrap());
        let refreshed = reuse_without_search(&mut solver, parse(&after).unwrap());
        for branch in 0..=initial.alternatives.len() {
            let old = initial.branch_geometry(branch).unwrap();
            let new = refreshed.branch_geometry(branch).unwrap();
            let old_annotation = old.dimension_annotations[0];
            let new_annotation = new.dimension_annotations[0];
            assert_eq!(old_annotation.source_line, new_annotation.source_line);
            assert_eq!(
                old_annotation.driver.unwrap().constraint_line + 1,
                new_annotation.driver.unwrap().constraint_line
            );
            assert_eq!(render_svg(old), render_svg(new));
        }
    }

    #[test]
    fn failed_edits_keep_the_last_feasible_coordinates_for_recovery() {
        let mut solver = PreviewSolver::default();
        let old = solver.solve(parse(BRACKET).unwrap());
        let conflicting = BRACKET.replace("BC.length = 40", "AB.length = 40");
        assert_eq!(
            solver.solve(parse(&conflicting).unwrap()).status,
            SolveStatus::Inconsistent
        );
        let recovered = reuse_without_search(&mut solver, parse(BRACKET).unwrap());
        assert!(Arc::ptr_eq(&recovered, &old));
    }

    #[test]
    fn hard_snap_invalidates_cached_geometry_when_grid_spacing_or_shape_changes() {
        let source = "sketch lattice\n    grid 5\n    point P\n    constrain\n        P = (0, 5)\n        snap P";
        let mut solver = PreviewSolver::default();
        let accepted = solver.solve(parse(source).unwrap());
        assert!(accepted.status.is_feasible());
        for replacement in ["grid 4", "grid 5 hexagonal"] {
            let changed = parse(&source.replace("grid 5", replacement)).unwrap();
            let report = solver.solve(changed);
            assert_eq!(report.status, SolveStatus::Inconsistent);
            assert!(report.geometry.is_none());
            assert!(solver.solve(parse(source).unwrap()).status.is_feasible());
        }
    }

    #[test]
    fn an_independent_radius_edit_retains_all_branches_and_their_other_coordinates() {
        let source = BRACKET.replace("dimensions on", "hatch AB\n        dimension H.diameter");
        let mut solver = PreviewSolver::default();
        let original = solver.solve(parse(&source).unwrap());
        let sized = source
            .replace("H.diameter = 10", "H.radius = 9")
            .replace("circle H", "circle Hole")
            .replace("H.", "Hole.");
        let sketch = parse(&format!("# source line shifts too\n{sized}")).unwrap();
        let preview = reuse_without_search(&mut solver, sketch.clone());
        let fresh = solve(&sketch);
        assert_eq!(preview.status, fresh.status);
        assert_eq!(preview.degrees_of_freedom, fresh.degrees_of_freedom);
        assert_eq!(diagnostic_rows(&preview), diagnostic_rows(&fresh));
        assert!(preview.max_residual.unwrap() <= FEASIBILITY);
        assert!(!original.alternatives.is_empty());
        assert_eq!(original.alternatives.len(), preview.alternatives.len());
        for branch in 0..=preview.alternatives.len() {
            let before = original.branch_geometry(branch).unwrap();
            let after = preview.branch_geometry(branch).unwrap();
            assert!(
                before
                    .points
                    .iter()
                    .zip(&after.points)
                    .all(|(a, b)| a.position == b.position)
            );
            assert_eq!(before.circles[0].center, after.circles[0].center);
            assert_eq!(after.circles[0].radius, 9.0);
            assert_eq!(after.circles[0].name, "Hole");
            assert!(render_svg(after).contains("Ø18"));
            assert_eq!(after.profiles[0].holes.len(), 1);
            assert!(!after.hatch_regions.is_empty());
        }
    }

    #[test]
    fn isolated_radius_edits_rebuild_intersections_and_hatching() {
        let source = "sketch plate
    point A, B, C, D
    line AB = A -- B
    line BC = B -- C
    line CD = C -- D
    line DA = D -- A
    circle H
    constrain
        AB = (0, 0) -- (80, 0)
        CD = (80, 40) -- (0, 40)
        AB.length = 80
        BC.length = 40
        H.center = (40, 10)
        H.diameter = 10
    render
        hatch AB";
        let mut solver = PreviewSolver::default();
        let original = solver.solve(parse(source).unwrap());
        assert_eq!(
            original.geometry.as_ref().unwrap().profiles[0].holes.len(),
            1
        );
        let sketch = parse(&source.replace("diameter = 10", "diameter = 30")).unwrap();
        let preview = reuse_without_search(&mut solver, sketch.clone());
        let geometry = preview.geometry.as_ref().unwrap();
        assert!(geometry.profiles.is_empty());
        assert!(geometry.hatch_regions.is_empty());
        assert!(
            preview
                .diagnostics
                .iter()
                .any(|item| item.code == "intersecting_profiles")
        );
        assert_eq!(diagnostic_rows(&preview), diagnostic_rows(&solve(&sketch)));
        let restored = reuse_without_search(&mut solver, parse(source).unwrap());
        assert_eq!(
            render_svg(restored.geometry.as_ref().unwrap()),
            render_svg(original.geometry.as_ref().unwrap())
        );
    }

    #[test]
    fn multiple_independent_radii_keep_underdetermined_centers_and_mobility() {
        let source = "sketch floating
    point P
    circle A, B, C
    constrain
        A.diameter = 4
        B.diameter = 6
        C.diameter = 20";
        let (sketch, mut map) = parse_with_source_map(source).unwrap();
        let mut solver = PreviewSolver::default();
        let original = solver.solve(sketch);
        solver.populate_source_mobility(&mut map);
        assert_eq!(map.point_mobility(0), [true; 2]);
        let changed = source
            .replace("A.diameter = 4", "A.diameter = 5")
            .replace("C.diameter = 20", "C.diameter = 22");
        let (sketch, mut map) = parse_with_source_map(&changed).unwrap();
        let preview = reuse_without_search(&mut solver, sketch);
        assert_eq!(preview.status, SolveStatus::Underdetermined);
        assert_eq!(preview.degrees_of_freedom, original.degrees_of_freedom);
        solver.populate_source_mobility(&mut map);
        assert_eq!(map.point_mobility(0), [true; 2]);
        let before = original.geometry.as_ref().unwrap();
        let after = preview.geometry.as_ref().unwrap();
        assert_eq!(before.points[0].position, after.points[0].position);
        assert!(
            before
                .circles
                .iter()
                .zip(&after.circles)
                .all(|(a, b)| a.center == b.center)
        );
        assert_eq!(after.circles[0].radius, 2.5);
        assert_eq!(after.circles[1].radius, before.circles[1].radius);
        assert_eq!(after.circles[2].radius, 11.0);
    }

    #[test]
    fn coupled_radius_edits_and_normalization_changes_use_full_search() {
        for extra in [
            "tangent H J external",
            "J.diameter = H.diameter",
            "prefer H.radius = 5",
        ] {
            let source = format!(
                "sketch paired\n    circle H, J, K\n    constrain\n        H.center = origin\n        H.diameter = 10\n        K.diameter = 20\n        {extra}\n"
            );
            assert_radius_edit_runs_search(&source, "12");
        }
        assert_radius_edit_runs_search(BRACKET, "60");
    }

    fn assert_radius_edit_runs_search(source: &str, diameter: &str) {
        let mut solver = PreviewSolver::default();
        let original = solver.solve(parse(source).unwrap());
        assert!(
            original.status.is_feasible(),
            "{source}: {:?}",
            original.diagnostics
        );
        let changed =
            parse(&source.replace("H.diameter = 10", &format!("H.diameter = {diameter}"))).unwrap();
        let checks = Cell::new(0);
        assert!(
            solver
                .solve_until(changed.clone(), || {
                    checks.set(checks.get() + 1);
                    checks.get() > 2
                })
                .is_none(),
            "{source}: required full search but returned from cache"
        );
        assert!(Arc::ptr_eq(
            &original,
            &solver.solve(parse(source).unwrap())
        ));
        let updated = solver.solve(changed.clone());
        assert_eq!(updated.status, solve(&changed).status);
    }

    #[test]
    fn renames_keep_all_branches_and_refresh_export_names() {
        let mut solver = PreviewSolver::default();
        let original = solver.solve(parse(BRACKET).unwrap());
        let renamed = BRACKET
            .replace("sketch bracket", "sketch flange")
            .replace("AB", "Base")
            .replace("point A,", "point Anchor,")
            .replace("A --", "Anchor --")
            .replace("-- A\n", "-- Anchor\n")
            .replace("A = origin", "Anchor = origin")
            .replace("midpoint(A,", "midpoint(Anchor,")
            .replace("circle H", "circle Bore")
            .replace("H.", "Bore.");
        let sketch = parse(&renamed).unwrap();
        let preview = reuse_without_search(&mut solver, sketch.clone());
        let fresh = solve(&sketch);
        assert!(!original.alternatives.is_empty());
        assert_eq!(original.alternatives.len(), preview.alternatives.len());
        for branch in 0..=preview.alternatives.len() {
            let before = original.branch_geometry(branch).unwrap();
            let after = preview.branch_geometry(branch).unwrap();
            assert!(
                before
                    .points
                    .iter()
                    .zip(&after.points)
                    .all(|(a, b)| a.position == b.position)
            );
            assert_eq!(after.name, "flange");
            assert_eq!(after.points[0].name, "Anchor");
            assert_eq!(after.lines[0].name, "Base");
            assert_eq!(after.circles[0].name, "Bore");
            assert_eq!(
                render_svg(after),
                render_svg(fresh.branch_geometry(branch).unwrap())
            );
        }
    }

    #[test]
    fn construction_and_line_style_edits_refresh_topology_and_hatching() {
        let source = BRACKET.replace(
            "dimensions on",
            "dimensions on\n        hatch AB\n        hatch H",
        );
        let mut solver = PreviewSolver::default();
        let original = solver.solve(parse(&source).unwrap());
        let updated = source
            .replace("circle H", "construction circle H")
            .replace("A -- B", "A --- B");
        let sketch = parse(&updated).unwrap();
        let preview = reuse_without_search(&mut solver, sketch.clone());
        let fresh = solve(&sketch);
        assert_eq!(diagnostic_rows(&preview), diagnostic_rows(&fresh));
        for branch in 0..=preview.alternatives.len() {
            let before = original.branch_geometry(branch).unwrap();
            let after = preview.branch_geometry(branch).unwrap();
            assert_eq!(before.profiles[0].holes.len(), 1);
            assert!(after.profiles[0].holes.is_empty());
            assert_eq!(after.lines[0].style, LineStyle::Dashed);
            assert_eq!(
                render_svg(after),
                render_svg(fresh.branch_geometry(branch).unwrap())
            );
        }
    }

    #[test]
    fn metadata_refresh_matches_fresh_diagnostics_for_failed_solves() {
        for (edit, expected) in [
            ("AB.length = 90", SolveStatus::Inconsistent),
            ("B = (80, 1)", SolveStatus::Unresolved),
        ] {
            let source = BRACKET.replace("A = origin", &format!("A = origin\n        {edit}"));
            let mut solver = PreviewSolver::default();
            assert_eq!(solver.solve(parse(&source).unwrap()).status, expected);
            let shifted = format!("# new header\n{}", source.replace("AB", "Base"));
            let sketch = parse(&shifted).unwrap();
            let preview = reuse_without_search(&mut solver, sketch.clone());
            assert_eq!(preview.status, expected);
            assert_eq!(diagnostic_rows(&preview), diagnostic_rows(&solve(&sketch)));
        }
    }

    #[test]
    fn refreshes_profile_diagnostic_names_in_their_original_order() {
        let source =
            "sketch demo\n    point A, B\n    line Edge = A -- B\n    render\n        hatch Edge\n";
        let mut solver = PreviewSolver::default();
        solver.solve(parse(source).unwrap());
        let sketch = parse(&source.replace("Edge", "Span")).unwrap();
        let preview = reuse_without_search(&mut solver, sketch.clone());
        assert!(
            preview
                .diagnostics
                .iter()
                .any(|item| item.message.contains("'Span'"))
        );
        assert_eq!(diagnostic_rows(&preview), diagnostic_rows(&solve(&sketch)));
    }

    #[test]
    fn reordered_named_entities_do_not_reuse_results_by_slot() {
        let mut solver = PreviewSolver::default();
        solver.solve(parse("sketch order\n    point A, B\n").unwrap());
        let checks = Cell::new(0);
        let report = solver.solve_until(parse("sketch order\n    point B, A\n").unwrap(), || {
            checks.set(checks.get() + 1);
            checks.get() > 2
        });
        assert!(
            report.is_none(),
            "retained names moved to other solver slots"
        );
    }

    #[test]
    fn switching_from_an_axis_to_a_named_line_changes_the_numeric_inputs() {
        let source = "sketch alias\n    point A, B, C\n    line Guide = A -- B\n    constrain\n        A = origin\n        B = (0, 20)\n        C = (4, 0)\n        on C X\n";
        let mut solver = PreviewSolver::default();
        assert!(solver.solve(parse(source).unwrap()).status.is_feasible());
        let sketch = parse(&source.replace("on C X", "on C Guide")).unwrap();
        let preview = solver.solve(sketch.clone());
        let fresh = solve(&sketch);
        assert_eq!(preview.status, SolveStatus::Unresolved);
        assert_eq!(diagnostic_rows(&preview), diagnostic_rows(&fresh));
    }

    #[test]
    fn cancelled_metadata_refresh_keeps_the_original_report_and_mobility() {
        let source = include_str!("../examples/drag-point.geom");
        let (sketch, mut map) = parse_with_source_map(source).unwrap();
        let mut solver = PreviewSolver::default();
        let original = solver.solve(sketch.clone());
        solver.populate_source_mobility(&mut map);
        assert_eq!(map.point_mobility(1), [true, false]);
        let checks = Cell::new(0);
        let renamed = parse(&source.replace("sketch guide", "sketch renamed")).unwrap();
        assert!(
            solver
                .solve_until(renamed, || {
                    checks.set(checks.get() + 1);
                    checks.get() == 2
                })
                .is_none()
        );
        assert!(Arc::ptr_eq(&solver.solve(sketch), &original));
        solver.populate_source_mobility(&mut map);
        assert_eq!(map.point_mobility(1), [true, false]);
    }

    #[test]
    fn presentation_edits_reuse_the_solved_coordinates_and_refresh_branch_data() {
        let mut solver = PreviewSolver::default();
        let initial = solver.solve(parse(BRACKET).unwrap());
        let comment = BRACKET.replace("AB.length = 80", "AB.length = 80 # main span");
        let unchanged = solver.solve(parse(&comment).unwrap());
        assert!(Arc::ptr_eq(&initial, &unchanged));
        let shifted = reuse_without_search(
            &mut solver,
            parse(&format!("# Shift every statement\n{comment}")).unwrap(),
        );
        assert!(Arc::ptr_eq(&initial, &shifted));

        let presentation = comment.replace(
            "dimensions on",
            "dimension AB.length above\n        hatch H",
        );
        let sketch = parse(&presentation).unwrap();
        let reused = solver.solve(sketch.clone());
        let fresh = solve(&sketch);
        assert_eq!(initial.alternatives.len(), reused.alternatives.len());
        for branch in 0..=reused.alternatives.len() {
            let previous = initial.branch_geometry(branch).unwrap();
            let updated = reused.branch_geometry(branch).unwrap();
            for (before, after) in previous.points.iter().zip(&updated.points) {
                assert_eq!(before.position, after.position);
            }
            assert_eq!(
                render_svg(updated),
                render_svg(fresh.branch_geometry(branch).unwrap())
            );
            let warnings = |report: &SolveReport| {
                report
                    .diagnostics_for_branch(branch)
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            };
            assert_eq!(warnings(&reused), warnings(&fresh));
            assert!(
                warnings(&reused)
                    .iter()
                    .any(|warning| warning.contains("hatch selector is on a hole"))
            );
        }

        let changed = comment.replace("AB.length = 80", "AB.length = 94");
        let updated = solver.solve(parse(&changed).unwrap());
        let [a, b, ..] = updated.geometry.as_ref().unwrap().points.as_slice() else {
            panic!("bracket endpoints");
        };
        assert!((b.position.minus(a.position).norm() - 94.0).abs() < 1e-6);
    }

    #[test]
    fn cancellation_stops_an_in_progress_solve_without_replacing_the_cache() {
        let mut solver = PreviewSolver::default();
        let initial = solver.solve(parse(BRACKET).unwrap());
        let changed = BRACKET.replace("AB.length = 80", "AB.length = 95");
        let checks = Cell::new(0);
        let result = solver.solve_until(parse(&changed).unwrap(), || {
            checks.set(checks.get() + 1);
            checks.get() == 4
        });
        assert!(
            result.is_none(),
            "a cancelled refinement must not publish partial geometry"
        );
        assert_eq!(checks.get(), 4);
        let restored = solver.solve(parse(BRACKET).unwrap());
        assert!(Arc::ptr_eq(&initial, &restored));
    }

    #[test]
    fn inserted_lines_refresh_constraint_diagnostics() {
        let source = ROUNDED_SLOT;
        let mut solver = PreviewSolver::default();
        let original = solver.solve(parse(source).unwrap());
        let shifted =
            reuse_without_search(&mut solver, parse(&format!("# comment\n{source}")).unwrap());
        let old_lines: Vec<_> = original
            .diagnostics
            .iter()
            .filter_map(|item| item.line)
            .collect();
        let new_lines: Vec<_> = shifted
            .diagnostics
            .iter()
            .filter_map(|item| item.line)
            .collect();
        assert!(!old_lines.is_empty());
        assert_eq!(
            new_lines,
            old_lines.iter().map(|line| line + 1).collect::<Vec<_>>()
        );
    }
}
