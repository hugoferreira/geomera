use super::*;
use planar::PointRef;
use std::borrow::Cow;
use std::f64::consts::TAU;

const FEASIBILITY: f64 = 1e-9;

/// Equality rows precede inequality violations in the same allocation.
pub(super) struct Residuals {
    values: Vec<f64>,
    equality_count: usize,
}

impl Residuals {
    pub(super) fn equalities(values: Vec<f64>) -> Self {
        Self {
            equality_count: values.len(),
            values,
        }
    }

    pub(super) fn with_bounds(mut self, bounds: impl IntoIterator<Item = f64>) -> Self {
        self.values.extend(bounds);
        self
    }

    pub(super) fn equalities_slice(&self) -> &[f64] {
        &self.values[..self.equality_count]
    }

    pub(super) fn bounds_slice(&self) -> &[f64] {
        &self.values[self.equality_count..]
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

struct Edge<'a> {
    constraint: Cow<'a, Constraint>,
    parameters: Vec<usize>,
}

impl<'a> Graph<'a> {
    fn new(sketch: &'a Sketch, vertices: &'a [usize]) -> Self {
        let mut dimensions: Vec<_> = sketch
            .constraints
            .iter()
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
                .constraints
                .iter()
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
        let scale = dimensions
            .get(dimensions.len() / 2)
            .copied()
            .unwrap_or(20.0);
        let intrinsic = sketch.arcs.iter().enumerate().map(|(index, arc)| {
            Cow::Owned(Constraint {
                line: arc.source_line,
                soft: false,
                relation: Relation::Planar(Planar::CircularArc(index)),
            })
        });
        let edges = intrinsic
            .chain(sketch.constraints.iter().map(Cow::Borrowed))
            .map(|constraint| {
                let point = |index| [2 * index, 2 * index + 1];
                let line = |index: usize| {
                    let line = &sketch.lines[index];
                    [point(line.start), point(line.end)].concat()
                };
                let center = |index| {
                    let offset = sketch.circle_offset(index);
                    [offset, offset + 1]
                };
                let mut parameters = match constraint.relation {
                    Relation::Fix(index, _) => point(index).to_vec(),
                    Relation::Horizontal(index)
                    | Relation::Vertical(index)
                    | Relation::Length(index, _)
                    | Relation::MinLength(index, _) => line(index),
                    Relation::Parallel(a, b) | Relation::Perpendicular(a, b) => {
                        [line(a), line(b)].concat()
                    }
                    Relation::Midpoint(circle, a, b) => {
                        [center(circle), point(a), point(b)].concat()
                    }
                    Relation::Center(circle, p) => [center(circle), point(p)].concat(),
                    Relation::Diameter(circle, _) => vec![sketch.circle_offset(circle) + 2],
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

    fn residual(&self, relation: &Relation, x: &[f64]) -> Residuals {
        let point = |index| position(x, 2 * index);
        let line = |index: usize| {
            let line = &self.sketch.lines[index];
            point(line.end).minus(point(line.start))
        };
        let circle = |index| position(x, self.sketch.circle_offset(index));
        let pair = |position: Position| vec![position.x, position.y];
        let equalities = match *relation {
            Relation::Planar(ref relation) => {
                return relation.residual(&planar::Evaluation {
                    sketch: self.sketch,
                    scale: self.scale,
                    read: &|index| x[index],
                });
            }
            Relation::Fix(index, target) => pair(
                point(index).minus(Position::new(target.x / self.scale, target.y / self.scale)),
            ),
            Relation::Horizontal(index) => vec![line(index).y],
            Relation::Vertical(index) => vec![line(index).x],
            Relation::Parallel(a, b) => {
                vec![line(a).unit().cross(line(b).unit())]
            }
            Relation::Perpendicular(a, b) => {
                vec![line(a).unit().dot(line(b).unit())]
            }
            Relation::Length(index, size) => vec![line(index).norm() - size / self.scale],
            Relation::Midpoint(index, a, b) => {
                pair(circle(index).minus(point(a).midpoint(point(b))))
            }
            Relation::Center(index, p) => pair(circle(index).minus(point(p))),
            Relation::Diameter(index, size) => {
                vec![2.0 * x[self.sketch.circle_offset(index) + 2] - size / self.scale]
            }
            Relation::MinLength(index, size) => {
                let gap = line(index).norm() - size / self.scale;
                return Residuals {
                    values: vec![gap.min(0.0)],
                    equality_count: 0,
                };
            }
        };
        Residuals::equalities(equalities)
    }

    fn linearize(&self, x: &[f64], soft_weight: f64) -> (Vec<f64>, Vec<Vec<f64>>) {
        let mut residuals = Vec::new();
        let mut rows = Vec::new();
        for edge in &self.edges {
            let weight = if edge.constraint.soft {
                soft_weight
            } else {
                1.0
            };
            if weight == 0.0 {
                continue;
            }
            let (residual, mut jacobian) = self.differentiate(edge, x, false);
            residuals.extend(residual.values.into_iter().map(|value| value * weight));
            for value in jacobian.iter_mut().flatten() {
                *value *= weight;
            }
            rows.extend(jacobian);
        }
        (residuals, rows)
    }

    fn differentiate(
        &self,
        edge: &Edge<'_>,
        x: &[f64],
        equalities_only: bool,
    ) -> (Residuals, Vec<Vec<f64>>) {
        let relation = &edge.constraint.relation;
        let residual = self.residual(relation, x);
        let row_count = if equalities_only {
            residual.equality_count
        } else {
            residual.values.len()
        };
        if row_count == 0 {
            return (residual, Vec::new());
        }
        let mut rows = vec![vec![0.0; x.len()]; row_count];
        let mut probe = x.to_vec();
        for &index in &edge.parameters {
            let step = (x[index].abs() * 1e-12).max(1e-6);
            probe[index] = x[index] + step;
            let plus = self.residual(relation, &probe);
            probe[index] = x[index] - step;
            let minus = self.residual(relation, &probe);
            probe[index] = x[index];
            for ((row, plus), minus) in rows.iter_mut().zip(plus.values).zip(minus.values) {
                row[index] = (plus - minus) / (2.0 * step);
            }
        }
        (residual, rows)
    }

    fn metrics(&self, x: &[f64], soft_weight: f64) -> Metrics {
        let mut hard = 0.0_f64;
        let mut hard_cost = 0.0;
        let mut soft_cost = 0.0;
        for edge in &self.edges {
            let residuals = self.residual(&edge.constraint.relation, x).values;
            if edge.constraint.soft {
                soft_cost += squared_norm(&residuals);
            } else {
                hard = hard.max(
                    residuals
                        .iter()
                        .fold(0.0_f64, |max, value| max.max(value.abs())),
                );
                hard_cost += squared_norm(&residuals);
            }
        }
        Metrics {
            hard_max: hard,
            soft_cost,
            cost: hard_cost + soft_weight.powi(2) * soft_cost,
        }
    }

    fn valid_geometry(&self, x: &[f64]) -> bool {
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
            && self
                .edges
                .iter()
                .filter(|edge| !edge.constraint.soft)
                .all(|edge| match &edge.constraint.relation {
                    Relation::Planar(relation) => relation.valid(&planar::Evaluation {
                        sketch: self.sketch,
                        scale: self.scale,
                        read: &|index| x[index],
                    }),
                    _ => true,
                })
    }

    fn geometry(&self, x: &[f64]) -> (Geometry, Vec<Diagnostic>) {
        let sketch = self.sketch;
        let coordinate = |offset| {
            let p = position(x, offset);
            Position::new(p.x * self.scale, p.y * self.scale)
        };
        let mut geometry = Geometry {
            name: sketch.name.clone(),
            units: sketch.units,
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
                        radius: x[offset + 2] * self.scale,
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
                        radius: from.norm() * self.scale,
                        sweep: x[sketch.arc_offset(index)],
                        construction: arc.declaration.construction,
                        style: arc.style,
                    }
                })
                .collect(),
            render: sketch.render,
            dimension_annotations: sketch.dimension_annotations.clone(),
            hatch_regions: Vec::new(),
            hatch_diagnostics: Vec::new(),
            profiles: Vec::new(),
            point_vertices: Vec::new(),
        };
        let (profiles, mut diagnostics) = topology::profiles(&geometry, self.point_vertices);
        if self
            .point_vertices
            .iter()
            .copied()
            .enumerate()
            .any(|(point, vertex)| point != vertex)
        {
            geometry.point_vertices = self.point_vertices.to_vec();
        }
        geometry.profiles = profiles;
        let (hatch_regions, hatch_diagnostics) =
            topology::hatching::resolve(&geometry, &sketch.hatch_annotations);
        geometry.hatch_regions = hatch_regions;
        diagnostics.extend(hatch_diagnostics.iter().cloned());
        geometry.hatch_diagnostics = hatch_diagnostics;
        (geometry, diagnostics)
    }
}

fn position(x: &[f64], index: usize) -> Position {
    Position::new(x[index], x[index + 1])
}

fn squared_norm(values: &[f64]) -> f64 {
    values.iter().map(|value| value * value).sum()
}

impl Relation {
    fn point_locks(&self) -> Vec<(PointRef, Position)> {
        match self {
            Self::Fix(index, position) => vec![(PointRef::Point(*index), *position)],
            Self::Planar(Planar::FixPoint(point, position)) => vec![(*point, *position)],
            Self::Planar(Planar::Fixed(pose)) => pose.points.clone(),
            _ => Vec::new(),
        }
    }

    fn radius_locks(&self) -> Vec<(usize, f64)> {
        match self {
            Self::Diameter(index, diameter) => vec![(*index, diameter / 2.0)],
            Self::Planar(Planar::Fixed(pose)) => pose.radii.clone(),
            Self::Planar(Planar::Rigid(group)) => group.pose.radii.clone(),
            _ => Vec::new(),
        }
    }
}

fn seed(graph: &Graph<'_>, attempt: usize) -> Vec<f64> {
    let sketch = graph.sketch;
    let mut x = Vec::with_capacity(sketch.arc_offset(sketch.arcs.len()));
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
    let hard = sketch
        .constraints
        .iter()
        .filter(|constraint| !constraint.soft);
    for constraint in hard.clone() {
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
    for constraint in hard {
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
    let mut targets = vec![None; sketch.arcs.len()];
    for constraint in &sketch.constraints {
        if let Relation::Planar(Planar::Sweep(index, degrees)) = constraint.relation
            && (!constraint.soft || (attempt > 0 && targets[index].is_none()))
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
        let clockwise = attempt & (1 << (index % 3)) != 0;
        let sweep = targets[index].unwrap_or(if clockwise { initial - TAU } else { initial });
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
    x
}

fn improve(graph: &Graph<'_>, mut x: Vec<f64>, weight: f64, iterations: usize) -> Vec<f64> {
    let mut damping: f64 = 1e-3;
    let mut metrics = graph.metrics(&x, weight);
    for _ in 0..iterations {
        if (weight == 0.0 && metrics.hard_max <= FEASIBILITY / 8.0) || metrics.cost <= 1e-28 {
            break;
        }
        let (residuals, rows) = graph.linearize(&x, weight);
        let mut normal = vec![vec![0.0; x.len()]; x.len()];
        let mut rhs = vec![0.0; x.len()];
        for (residual, row) in residuals.into_iter().zip(rows) {
            for (i, &value) in row.iter().enumerate().filter(|(_, value)| **value != 0.0) {
                rhs[i] -= value * residual;
                for (j, &other) in row[..=i].iter().enumerate() {
                    normal[i][j] += value * other;
                }
            }
        }
        for i in 0..x.len() {
            for j in 0..i {
                normal[j][i] = normal[i][j];
            }
            normal[i][i] += damping * (1.0 + normal[i][i]);
        }
        let Some(delta) = eliminate(normal, rhs) else {
            break;
        };
        let candidate: Vec<_> = x.iter().zip(delta.iter()).map(|(a, b)| a + b).collect();
        let next = graph.metrics(&candidate, weight);
        if next.cost < metrics.cost && candidate.iter().all(|value| value.is_finite()) {
            x = candidate;
            metrics = next;
            damping = (damping / 4.0).max(1e-12);
            if squared_norm(&delta) < 1e-24 {
                break;
            }
        } else {
            damping *= 8.0;
            if damping > 1e12 {
                break;
            }
        }
    }
    x
}

fn eliminate(mut matrix: Vec<Vec<f64>>, mut rhs: Vec<f64>) -> Option<Vec<f64>> {
    let size = rhs.len();
    for col in 0..size {
        let pivot =
            (col..size).max_by(|&a, &b| matrix[a][col].abs().total_cmp(&matrix[b][col].abs()))?;
        matrix.swap(col, pivot);
        rhs.swap(col, pivot);
        let (head, tail) = matrix.split_at_mut(col + 1);
        let pivot_row = &head[col];
        if pivot_row[col].abs() < 1e-15 {
            return None;
        }
        for (offset, row) in tail.iter_mut().enumerate() {
            let factor = row[col] / pivot_row[col];
            for (value, pivot) in row[col..].iter_mut().zip(&pivot_row[col..]) {
                *value -= factor * pivot;
            }
            rhs[col + 1 + offset] -= factor * rhs[col];
        }
    }
    for i in (0..size).rev() {
        rhs[i] = (rhs[i]
            - matrix[i][i + 1..]
                .iter()
                .zip(&rhs[i + 1..])
                .map(|(a, b)| a * b)
                .sum::<f64>())
            / matrix[i][i];
    }
    Some(rhs)
}

fn rank(graph: &Graph<'_>, x: &[f64]) -> (usize, Vec<Diagnostic>) {
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let mut diagnostics = Vec::new();
    for edge in graph.edges.iter().filter(|edge| !edge.constraint.soft) {
        // Only the equality rows remove local degrees of freedom.
        let (_, rows) = graph.differentiate(edge, x, true);
        if rows.is_empty() {
            continue;
        }
        let previous = basis.len();
        for mut row in rows {
            let initial = squared_norm(&row).sqrt();
            for _ in 0..2 {
                for direction in &basis {
                    let projection: f64 = row.iter().zip(direction).map(|(a, b)| a * b).sum();
                    for (a, b) in row.iter_mut().zip(direction) {
                        *a -= projection * b;
                    }
                }
            }
            let norm = squared_norm(&row).sqrt();
            if norm > 1e-7 * initial.max(1.0) {
                row.iter_mut().for_each(|value| *value /= norm);
                basis.push(row);
            }
        }
        if previous == basis.len() {
            diagnostics.push(diagnostic(
                "redundant",
                Some(edge.constraint.line),
                "constraint adds no independent local equality",
            ));
        }
    }
    (basis.len(), diagnostics)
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
    let origin = PointRef::Origin.slot(sketch);
    let mut fixed = vec![None; vertices.len()];
    fixed[vertices[origin]] = Some((Position::new(0.0, 0.0), None));
    let mut radii = vec![None; sketch.circles.len()];
    let mut earlier: Vec<&Constraint> = Vec::new();
    for current in sketch
        .constraints
        .iter()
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
        if matches!(current.relation, Relation::Perpendicular(a, b) if a == b) {
            return Some(diagnostic(
                "inconsistent",
                Some(current.line),
                "a nonzero line cannot be perpendicular to itself",
            ));
        }
        earlier.push(current);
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
    None
}

/// Solve and rank a small constraint graph, using deterministic initial samples.
pub fn solve(sketch: &Sketch) -> SolveReport {
    let vertices = planar::coincident_vertices(sketch);
    if let Some(conflict) = contradiction(sketch, &vertices) {
        return SolveReport {
            status: SolveStatus::Inconsistent,
            degrees_of_freedom: None,
            max_residual: None,
            diagnostics: vec![conflict],
            geometry: None,
            alternatives: Vec::new(),
        };
    }
    let graph = Graph::new(sketch, &vertices);
    let has_preferences = sketch.constraints.iter().any(|constraint| constraint.soft);
    let mut candidates: Vec<(Vec<f64>, f64)> = Vec::new();
    let mut best_trial = (f64::INFINITY, Vec::new());
    for attempt in 0..8 {
        let mut x = improve(&graph, seed(&graph, attempt), 0.0, 80);
        let mut metrics = graph.metrics(&x, 0.0);
        if has_preferences {
            let mut preferred = x.clone();
            for weight in [0.2, 0.02, 0.002] {
                preferred = improve(&graph, preferred, weight, 50);
            }
            preferred = improve(&graph, preferred, 0.0, 60);
            let preferred_metrics = graph.metrics(&preferred, 0.0);
            if preferred_metrics.hard_max <= FEASIBILITY
                && graph.valid_geometry(&preferred)
                && (metrics.hard_max > FEASIBILITY
                    || !graph.valid_geometry(&x)
                    || preferred_metrics.soft_cost < metrics.soft_cost)
            {
                x = preferred;
                metrics = preferred_metrics;
            }
        }
        let Metrics {
            hard_max: residual,
            soft_cost: cost,
            ..
        } = metrics;
        if residual < best_trial.0 {
            best_trial = (residual, x.clone());
        }
        if residual > FEASIBILITY || !graph.valid_geometry(&x) {
            continue;
        }
        let underdetermined = !has_preferences && rank(&graph, &x).0 < x.len();
        if candidates
            .iter()
            .all(|(other, _)| other.iter().zip(&x).any(|(a, b)| (a - b).abs() > 1e-5))
        {
            candidates.push((x.clone(), cost));
        }
        if underdetermined {
            break;
        }
    }
    if candidates.is_empty() {
        let mut diagnostics = vec![diagnostic(
            "unresolved",
            None,
            "no feasible, nondegenerate geometry found by the sampled solver",
        )];
        for edge in graph.edges.iter().filter(|edge| !edge.constraint.soft) {
            let max = graph
                .residual(&edge.constraint.relation, &best_trial.1)
                .values
                .into_iter()
                .fold(0.0_f64, |max, value| max.max(value.abs()));
            if max > FEASIBILITY {
                diagnostics.push(diagnostic(
                    "residual",
                    Some(edge.constraint.line),
                    format!("normalized residual {max:.3e}"),
                ));
            }
        }
        return SolveReport {
            status: SolveStatus::Unresolved,
            degrees_of_freedom: None,
            max_residual: Some(best_trial.0),
            diagnostics,
            geometry: None,
            alternatives: Vec::new(),
        };
    }
    candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (x, _) = &candidates[0];
    let (equality_rank, mut diagnostics) = rank(&graph, x);
    let degrees = x.len() - equality_rank;
    let (geometry, topology_diagnostics) = graph.geometry(x);
    diagnostics.extend(topology_diagnostics);
    let (status, alternatives) = if degrees == 0 {
        (
            SolveStatus::Solved,
            candidates
                .iter()
                .skip(1)
                .filter(|(values, _)| rank(&graph, values).0 == values.len())
                .map(|(values, _)| graph.geometry(values).0)
                .collect(),
        )
    } else {
        diagnostics.push(diagnostic(
            "underdetermined",
            None,
            format!("{degrees} local degrees of freedom remain"),
        ));
        (SolveStatus::Underdetermined, Vec::new())
    };
    SolveReport {
        status,
        degrees_of_freedom: Some(degrees),
        max_residual: Some(graph.metrics(x, 0.0).hard_max),
        diagnostics,
        geometry: Some(geometry),
        alternatives,
    }
}
