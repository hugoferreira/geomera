pub(crate) mod hatching;

use super::*;
use crate::arc_geometry::{angle_travel, point_on_circle};
use smallvec::SmallVec;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub(crate) fn is_profile_diagnostic(diagnostic: &Diagnostic) -> bool {
    matches!(
        diagnostic.code,
        "open_profile" | "invalid_profile" | "intersecting_profiles"
    )
}

pub(crate) fn refresh_profiles(geometry: &mut Geometry) -> Vec<Diagnostic> {
    let (profiles, diagnostics) = profiles(geometry);
    geometry.profiles = profiles;
    diagnostics
}

impl Profile {
    /// Material area in squared sketch units, excluding the immediate holes.
    ///
    /// Use the geometry that contains this profile.
    pub fn area(&self, geometry: &Geometry) -> f64 {
        let boundary_area = |boundary: &Boundary| {
            let mut origin = None;
            let mut twice_area = 0.0;
            visit_boundary_curves(geometry, boundary, |curve| {
                twice_area += curve.twice_area(*origin.get_or_insert_with(|| curve.sample()));
            });
            0.5 * twice_area.abs()
        };
        boundary_area(&self.boundary) - self.holes.iter().map(boundary_area).sum::<f64>()
    }

    /// Length of the outer boundary and all immediate hole boundaries in sketch units.
    ///
    /// Use the geometry that contains this profile.
    pub fn perimeter(&self, geometry: &Geometry) -> f64 {
        let mut length = 0.0;
        for boundary in std::iter::once(&self.boundary).chain(&self.holes) {
            visit_boundary_curves(geometry, boundary, |curve| length += curve.length());
        }
        length
    }
}

fn visit_boundary_curves(geometry: &Geometry, boundary: &Boundary, mut visit: impl FnMut(Curve)) {
    match boundary {
        Boundary::Lines { points, .. } => {
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                visit(Curve::Segment(
                    geometry.points[a].position,
                    geometry.points[b].position,
                ));
            }
        }
        Boundary::Circle { circle } => {
            let circle = &geometry.circles[*circle];
            visit(Curve::Round(Round::circle(circle.center, circle.radius)));
        }
        Boundary::Curve { curve } => visit(path_curve(
            geometry,
            &PathEdge::Curve {
                curve: *curve,
                reversed: false,
            },
        )),
        Boundary::Path { edges } => {
            for edge in edges {
                visit(path_curve(geometry, edge));
            }
        }
    }
}

/// Whether cached profiles and their diagnostics still describe the same boundaries.
pub(crate) fn same_profile_inputs(a: &Geometry, b: &Geometry) -> bool {
    fn endpoint(geometry: &Geometry, point: usize) -> (usize, Position) {
        let vertex = geometry.profile_vertex(point);
        (vertex, geometry.points[vertex].position)
    }

    fn lines(geometry: &Geometry) -> impl Iterator<Item = (usize, &str, [(usize, Position); 2])> {
        geometry
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| !line.construction)
            .map(|(index, line)| {
                let endpoints = [line.start, line.end].map(|point| endpoint(geometry, point));
                (index, line.name.as_str(), endpoints)
            })
    }

    fn arcs(
        geometry: &Geometry,
    ) -> impl Iterator<Item = (usize, &str, [(usize, Position); 2], Round)> {
        geometry
            .arcs
            .iter()
            .enumerate()
            .filter(|(_, arc)| !arc.construction)
            .map(|(index, arc)| {
                let endpoints = [arc.start, arc.end].map(|point| endpoint(geometry, point));
                (
                    index,
                    arc.name.as_str(),
                    endpoints,
                    Round::arc(geometry, arc, false),
                )
            })
    }

    fn circles(geometry: &Geometry) -> impl Iterator<Item = (usize, &str, Position, f64)> {
        geometry
            .circles
            .iter()
            .enumerate()
            .filter(|(_, circle)| !circle.construction)
            .map(|(index, circle)| (index, circle.name.as_str(), circle.center, circle.radius))
    }

    type CurveInput<'a> = (
        usize,
        &'a str,
        Option<[(usize, Position); 2]>,
        &'a CurveShape,
    );

    fn curves(geometry: &Geometry) -> impl Iterator<Item = CurveInput<'_>> {
        geometry
            .curves
            .iter()
            .enumerate()
            .filter(|(_, curve)| !curve.construction)
            .map(|(index, curve)| {
                (
                    index,
                    curve.name.as_str(),
                    curve
                        .endpoints
                        .map(|points| points.map(|point| endpoint(geometry, point))),
                    &curve.shape,
                )
            })
    }

    lines(a).eq(lines(b))
        && arcs(a).eq(arcs(b))
        && circles(a).eq(circles(b))
        && curves(a).eq(curves(b))
}

fn profiles(geometry: &Geometry) -> (Vec<Profile>, Vec<Diagnostic>) {
    let edges: Vec<_> = geometry
        .lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.construction)
        .map(|(line, _)| PathEdge::Line {
            line,
            reversed: false,
        })
        .chain(
            geometry
                .arcs
                .iter()
                .enumerate()
                .filter(|(_, arc)| !arc.construction)
                .map(|(arc, _)| PathEdge::Arc {
                    arc,
                    reversed: false,
                }),
        )
        .chain(
            geometry
                .curves
                .iter()
                .enumerate()
                .filter(|(_, curve)| !curve.construction && curve.endpoints.is_some())
                .map(|(curve, _)| PathEdge::Curve {
                    curve,
                    reversed: false,
                }),
        )
        .collect();
    let canonical_ends =
        |edge: &PathEdge| ends(geometry, edge).map(|point| geometry.profile_vertex(point));
    let mut adjacency = vec![Vec::new(); geometry.points.len()];
    for (index, edge) in edges.iter().enumerate() {
        for vertex in canonical_ends(edge) {
            adjacency[vertex].push(index);
        }
    }
    let mut seen = vec![false; edges.len()];
    let mut boundaries = Vec::new();
    let mut diagnostics = Vec::new();
    for (index, edge) in edges.iter().enumerate() {
        if seen[index] {
            continue;
        }
        let mut component = vec![index];
        seen[index] = true;
        let mut cursor = 0;
        let mut closed = true;
        while let Some(&member) = component.get(cursor) {
            for vertex in canonical_ends(&edges[member]) {
                closed &= adjacency[vertex].len() == 2;
                for &neighbor in &adjacency[vertex] {
                    if !seen[neighbor] {
                        seen[neighbor] = true;
                        component.push(neighbor);
                    }
                }
            }
            cursor += 1;
        }
        let curved = component
            .iter()
            .any(|&index| matches!(edges[index], PathEdge::Arc { .. } | PathEdge::Curve { .. }));
        let (kind, name) = edge_name(geometry, edge);
        if !closed || component.len() < if curved { 2 } else { 3 } {
            diagnostics.push(diagnostic(
                "open_profile",
                None,
                format!("{kind} '{name}' belongs to an open or branched component"),
            ));
            continue;
        }
        let [start, end] = canonical_ends(edge);
        let mut points = vec![start];
        let mut path = vec![directed(edge, false)];
        let mut previous = index;
        let mut vertex = end;
        while vertex != start {
            points.push(vertex);
            let next = adjacency[vertex]
                .iter()
                .copied()
                .find(|&edge| edge != previous)
                .expect("degree two");
            let [a, b] = canonical_ends(&edges[next]);
            let reversed = vertex != a;
            path.push(directed(&edges[next], reversed));
            vertex = if reversed { a } else { b };
            previous = next;
        }

        let position = |vertex: usize| geometry.points[vertex].position;
        let curves: Vec<_> = path.iter().map(|edge| path_curve(geometry, edge)).collect();
        let intersection = curves.iter().enumerate().any(|(i, &left)| {
            curves.iter().enumerate().skip(i + 1).any(|(j, &right)| {
                let mut joints = [Position::new(0.0, 0.0); 2];
                let mut count = 0;
                if j == i + 1 {
                    joints[count] = position(points[j]);
                    count += 1;
                }
                if i == 0 && j == points.len() - 1 {
                    joints[count] = position(points[0]);
                    count += 1;
                }
                touches(left, right, &joints[..count])
            })
        });
        let origin = position(start);
        let twice_area: f64 = curves.iter().map(|curve| curve.twice_area(origin)).sum();
        if intersection || twice_area.abs() <= f64::EPSILON {
            diagnostics.push(diagnostic(
                "invalid_profile",
                None,
                format!("loop through '{name}' intersects itself or has zero area"),
            ));
            continue;
        }
        let boundary = if curved {
            Boundary::Path { edges: path }
        } else {
            let lines = path
                .iter()
                .map(|edge| match *edge {
                    PathEdge::Line { line, .. } => line,
                    PathEdge::Arc { .. } | PathEdge::Curve { .. } => unreachable!("linear path"),
                })
                .collect();
            Boundary::Lines { points, lines }
        };
        boundaries.push((boundary, curves));
    }
    boundaries.extend(
        geometry
            .circles
            .iter()
            .enumerate()
            .filter(|(_, circle)| !circle.construction)
            .map(|(circle, entity)| {
                let curve = Round::circle(entity.center, entity.radius);
                (Boundary::Circle { circle }, vec![Curve::Round(curve)])
            }),
    );

    boundaries.extend(
        geometry
            .curves
            .iter()
            .enumerate()
            .filter(|(_, curve)| !curve.construction && curve.endpoints.is_none())
            .map(|(curve, _)| {
                let edge = PathEdge::Curve {
                    curve,
                    reversed: false,
                };
                (Boundary::Curve { curve }, vec![path_curve(geometry, &edge)])
            }),
    );

    let mut excluded = vec![false; boundaries.len()];
    let mut contains = vec![vec![false; boundaries.len()]; boundaries.len()];
    for (i, a) in boundaries.iter().enumerate() {
        for (j, b) in boundaries.iter().enumerate().skip(i + 1) {
            if a.1
                .iter()
                .any(|&edge| b.1.iter().any(|&other| touches(edge, other, &[])))
            {
                excluded[i] = true;
                excluded[j] = true;
                diagnostics.push(diagnostic(
                    "intersecting_profiles",
                    None,
                    format!(
                        "boundaries '{}' and '{}' touch or cross",
                        name(geometry, &a.0),
                        name(geometry, &b.0)
                    ),
                ));
            } else {
                contains[i][j] = inside(&a.1, b.1[0].sample());
                contains[j][i] = inside(&b.1, a.1[0].sample());
            }
        }
    }

    let parents: Vec<_> = (0..boundaries.len())
        .map(|child| {
            (0..boundaries.len())
                .filter(|&parent| contains[parent][child])
                .max_by_key(|&parent| contains.iter().filter(|row| row[parent]).count())
        })
        .collect();
    let mut profiles = Vec::new();
    for (index, boundary) in boundaries.iter().enumerate() {
        let depth = contains.iter().filter(|row| row[index]).count();
        if depth % 2 == 0
            && !excluded[index]
            && !excluded.iter().enumerate().any(|(other, &excluded)| {
                excluded && (contains[index][other] || contains[other][index])
            })
        {
            let holes = parents
                .iter()
                .enumerate()
                .filter(|(_, parent)| **parent == Some(index))
                .map(|(hole, _)| boundaries[hole].0.clone())
                .collect();
            profiles.push(Profile {
                boundary: boundary.0.clone(),
                holes,
            });
        }
    }
    (profiles, diagnostics)
}

fn edge_name<'a>(geometry: &'a Geometry, edge: &PathEdge) -> (&'static str, &'a str) {
    match *edge {
        PathEdge::Line { line, .. } => ("line", &geometry.lines[line].name),
        PathEdge::Arc { arc, .. } => ("arc", &geometry.arcs[arc].name),
        PathEdge::Curve { curve, .. } => ("curve", &geometry.curves[curve].name),
    }
}

fn name<'a>(geometry: &'a Geometry, boundary: &Boundary) -> &'a str {
    match boundary {
        Boundary::Lines { lines, .. } => &geometry.lines[lines[0]].name,
        Boundary::Path { edges } => edge_name(geometry, &edges[0]).1,
        Boundary::Circle { circle } => &geometry.circles[*circle].name,
        Boundary::Curve { curve } => &geometry.curves[*curve].name,
    }
}

fn ends(geometry: &Geometry, edge: &PathEdge) -> [usize; 2] {
    match *edge {
        PathEdge::Line { line, .. } => [geometry.lines[line].start, geometry.lines[line].end],
        PathEdge::Arc { arc, .. } => [geometry.arcs[arc].start, geometry.arcs[arc].end],
        PathEdge::Curve { curve, .. } => {
            geometry.curves[curve].endpoints.expect("trimmed path edge")
        }
    }
}

fn directed(edge: &PathEdge, reversed: bool) -> PathEdge {
    match *edge {
        PathEdge::Line { line, .. } => PathEdge::Line { line, reversed },
        PathEdge::Arc { arc, .. } => PathEdge::Arc { arc, reversed },
        PathEdge::Curve { curve, .. } => PathEdge::Curve { curve, reversed },
    }
}

fn path_curve<'a>(geometry: &'a Geometry, edge: &PathEdge) -> Curve<'a> {
    match *edge {
        PathEdge::Line { reversed, .. } => {
            let mut points = ends(geometry, edge)
                .map(|index| geometry.points[geometry.profile_vertex(index)].position);
            if reversed {
                points.reverse();
            }
            Curve::Segment(points[0], points[1])
        }
        PathEdge::Arc { arc, reversed } => {
            Curve::Round(Round::arc(geometry, &geometry.arcs[arc], reversed))
        }
        PathEdge::Curve { curve, reversed } => {
            let entity = &geometry.curves[curve];
            let mut endpoints = entity.endpoints.map_or_else(
                || [entity.point_at(0.0); 2],
                |points| {
                    points.map(|point| geometry.points[geometry.profile_vertex(point)].position)
                },
            );
            if reversed {
                endpoints.reverse();
            }
            Curve::Parametric(Parametric {
                entity,
                endpoints,
                reversed,
                rotation: 0.0,
            })
        }
    }
}

#[derive(Clone, Copy)]
enum Curve<'a> {
    Segment(Position, Position),
    Round(Round),
    Parametric(Parametric<'a>),
}

#[derive(Clone, Copy)]
struct Parametric<'a> {
    entity: &'a SolvedCurve,
    endpoints: [Position; 2],
    reversed: bool,
    rotation: f64,
}

impl Parametric<'_> {
    fn rotated(mut self, angle: f64) -> Self {
        self.endpoints = self.endpoints.map(|point| point.rotated(angle));
        self.rotation += angle;
        self
    }

    fn ellipse(self) -> EllipseSpan {
        let CurveShape::Ellipse {
            center,
            major,
            minor,
            mut start,
            mut sweep,
        } = self.entity.shape;
        if self.reversed {
            start += sweep;
            sweep = -sweep;
        }
        EllipseSpan {
            center: center.rotated(self.rotation),
            major: major.rotated(self.rotation),
            minor: minor.rotated(self.rotation),
            start,
            sweep,
            endpoints: self.endpoints,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Round {
    center: Position,
    radius: f64,
    start: f64,
    sweep: f64,
    endpoints: [Position; 2],
}

impl Round {
    fn arc(geometry: &Geometry, arc: &SolvedArc, reversed: bool) -> Self {
        let mut start = arc.start_angle(geometry);
        let mut sweep = arc.sweep;
        let mut endpoints = [arc.start, arc.end].map(|index| geometry.points[index].position);
        if reversed {
            start += sweep;
            sweep = -sweep;
            endpoints.reverse();
        }
        Self {
            center: geometry.points[arc.center].position,
            radius: arc.radius,
            start,
            sweep,
            endpoints,
        }
    }

    fn circle(center: Position, radius: f64) -> Self {
        Self {
            center,
            radius,
            start: 0.0,
            sweep: TAU,
            endpoints: [point_on_circle(center, radius, 0.0); 2],
        }
    }

    fn ellipse(self) -> EllipseSpan {
        EllipseSpan {
            center: self.center,
            major: Position::new(self.radius, 0.0),
            minor: Position::new(0.0, self.radius),
            start: self.start,
            sweep: self.sweep,
            endpoints: self.endpoints,
        }
    }

    fn at(self, travel: f64) -> Position {
        point_on_circle(
            self.center,
            self.radius,
            self.start + travel * self.sweep.signum(),
        )
    }

    fn covers(self, point: Position, tolerance: f64) -> bool {
        let radial = point.minus(self.center);
        let travel = angle_travel(self.start, self.sweep, radial.y.atan2(radial.x));
        let angular = tolerance / self.radius;
        travel <= self.sweep.abs() + angular || travel >= TAU - angular
    }

    fn crossings(self, y: f64) -> impl Iterator<Item = f64> {
        let sweep = self.sweep.abs();
        let mut cuts = [0.0, sweep, sweep, sweep];
        for (slot, angle) in cuts[2..].iter_mut().zip([FRAC_PI_2, -FRAC_PI_2]) {
            *slot = angle_travel(self.start, self.sweep, angle).min(sweep);
        }
        cuts.sort_by(f64::total_cmp);
        let vertical = y - self.center.y;
        let radial_x = ((self.radius - vertical.abs()) * (self.radius + vertical.abs()))
            .max(0.0)
            .sqrt();
        cuts.into_iter()
            .zip(cuts.into_iter().skip(1))
            .filter_map(move |(lo, hi)| {
                let a = if lo == 0.0 {
                    self.endpoints[0]
                } else {
                    self.at(lo)
                };
                let b = if hi == sweep {
                    self.endpoints[1]
                } else {
                    self.at(hi)
                };
                let middle = self.start + ((lo + hi) * 0.5) * self.sweep.signum();
                (lo < hi && (a.y > y) != (b.y > y))
                    .then_some(self.center.x + radial_x.copysign(middle.cos()))
            })
    }
}

#[derive(Clone, Copy)]
struct EllipseSpan {
    center: Position,
    major: Position,
    minor: Position,
    start: f64,
    sweep: f64,
    endpoints: [Position; 2],
}

impl EllipseSpan {
    fn at(self, angle: f64) -> Position {
        let (sine, cosine) = angle.sin_cos();
        self.center
            .plus(self.major.scaled(cosine))
            .plus(self.minor.scaled(sine))
    }

    fn local(self, vector: Position) -> Position {
        Position::new(
            self.major.dot(vector) / self.major.dot(self.major),
            self.minor.dot(vector) / self.minor.dot(self.minor),
        )
    }

    fn covers(self, position: Position, tolerance: f64) -> bool {
        let local = self.local(position.minus(self.center));
        angle_travel(self.start, self.sweep, local.y.atan2(local.x)) <= self.sweep.abs()
            || self
                .endpoints
                .iter()
                .any(|&end| end.minus(position).norm() <= tolerance)
    }

    fn vertical_cuts(self) -> (f64, [f64; 4]) {
        let phase = self.minor.y.atan2(self.major.y);
        let sweep = self.sweep.abs();
        let mut cuts = [
            0.0,
            sweep,
            angle_travel(self.start, self.sweep, phase).min(sweep),
            angle_travel(self.start, self.sweep, phase + PI).min(sweep),
        ];
        cuts.sort_unstable_by(f64::total_cmp);
        (phase, cuts)
    }

    fn y_extents(self) -> [f64; 4] {
        let (_, cuts) = self.vertical_cuts();
        let direction = self.sweep.signum();
        [
            self.endpoints[0].y,
            self.endpoints[1].y,
            self.at(self.start + cuts[1] * direction).y,
            self.at(self.start + cuts[2] * direction).y,
        ]
    }

    fn crossings(self, y: f64) -> SmallVec<[f64; 2]> {
        let (phase, cuts) = self.vertical_cuts();
        let direction = self.sweep.signum();
        let sweep = self.sweep.abs();
        let amplitude = self.major.y.hypot(self.minor.y);
        let angle = ((y - self.center.y) / amplitude).clamp(-1.0, 1.0).acos();
        let endpoint_y = |travel| {
            if travel == 0.0 {
                self.endpoints[0].y
            } else if travel == sweep {
                self.endpoints[1].y
            } else {
                self.at(self.start + travel * direction).y
            }
        };
        cuts.windows(2)
            .filter_map(|pair| {
                let [lo, hi] = [pair[0], pair[1]];
                if lo >= hi || (endpoint_y(lo) > y) == (endpoint_y(hi) > y) {
                    return None;
                }
                let side = (self.start + (lo + hi) * 0.5 * direction - phase).sin();
                Some(self.at(phase + angle.copysign(side)).x)
            })
            .collect()
    }

    fn touches_segment(
        self,
        a: Position,
        b: Position,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        let edge = b.minus(a);
        let local_edge = self.local(edge);
        let length = local_edge.norm();
        let unit = local_edge.scaled(1.0 / length);
        let center = self.local(self.center.minus(a));
        let projection = unit.dot(center);
        let distance = unit.cross(center).abs();
        let local_tolerance =
            tolerance * (unit.y / self.major.norm()).hypot(unit.x / self.minor.norm());
        offsets(1.0, distance, local_tolerance).is_some_and(|solutions| {
            solutions.into_iter().any(|offset| {
                let t = (projection + offset) / length;
                let margin = tolerance / edge.norm();
                if !(-margin..=1.0 + margin).contains(&t) {
                    return false;
                }
                let point = a.plus(edge.scaled(t));
                self.covers(point, tolerance) && unexpected(point)
            })
        })
    }

    fn is_near(self, point: Position, tolerance: f64) -> bool {
        if self
            .endpoints
            .iter()
            .any(|&end| point.minus(end).norm() <= tolerance)
        {
            return true;
        }
        let local = self.local(point.minus(self.center));
        if (local.norm() - 1.0).abs() * self.major.norm().min(self.minor.norm()) > tolerance {
            return false;
        }

        // Radial projection in unit-circle coordinates is a cheap initial
        // estimate. Refine in world coordinates for eccentric ellipses.
        let mut angle = local.y.atan2(local.x);
        for _ in 0..4 {
            let (sine, cosine) = angle.sin_cos();
            let radial = self.major.scaled(cosine).plus(self.minor.scaled(sine));
            let projected = self.center.plus(radial);
            let offset = projected.minus(point);
            if offset.norm() <= tolerance && self.covers(projected, tolerance) {
                return true;
            }
            let tangent = self.minor.scaled(cosine).minus(self.major.scaled(sine));
            let derivative = tangent.dot(tangent) - offset.dot(radial);
            if derivative <= 0.0 {
                break;
            }
            angle -= offset.dot(tangent) / derivative;
        }
        false
    }

    fn touches_ellipse(
        self,
        target: Self,
        tolerance: f64,
        unexpected: impl Fn(Position) -> bool,
    ) -> bool {
        let delta = self.center.minus(target.center);
        let extent = |ellipse: Self| {
            Position::new(
                ellipse.major.x.hypot(ellipse.minor.x),
                ellipse.major.y.hypot(ellipse.minor.y),
            )
        };
        let extent = extent(self).plus(extent(target));
        if delta.x.abs() > extent.x + tolerance || delta.y.abs() > extent.y + tolerance {
            return false;
        }
        let center = target.local(delta);
        let major = target.local(self.major);
        let minor = target.local(self.minor);
        // On each half-turn substitute q = tan(angle / 2). After clearing
        // the denominator, the target's implicit ellipse equation is quartic.
        for rotation in [0.0, PI] {
            let sign = rotation.cos();
            let a = center.plus(major.scaled(sign));
            let b = minor.scaled(2.0 * sign);
            let c = center.minus(major.scaled(sign));
            let coefficients = [
                a.dot(a) - 1.0,
                2.0 * a.dot(b),
                b.dot(b) + 2.0 * a.dot(c) - 2.0,
                2.0 * b.dot(c),
                c.dot(c) - 1.0,
            ];
            if coefficients
                .iter()
                .all(|value| value.abs() <= 64.0 * f64::EPSILON)
            {
                // Coincident supports can still describe disjoint trims or
                // share only their declared endpoints.
                return self
                    .endpoints
                    .into_iter()
                    .chain([self.at(self.start + self.sweep / 2.0)])
                    .any(|point| unexpected(point) && target.covers(point, tolerance))
                    || target
                        .endpoints
                        .into_iter()
                        .chain([target.at(target.start + target.sweep / 2.0)])
                        .any(|point| unexpected(point) && self.covers(point, tolerance));
            }
            if polynomial_roots(&coefficients).into_iter().any(|q| {
                let point = self.at(rotation + 2.0 * q.atan());
                unexpected(point)
                    && self.covers(point, tolerance)
                    && target.covers(point, tolerance)
            }) {
                return true;
            }

            // Solver noise can split a tangent pair or leave a small gap.
            // The stationary points of the uncleared implicit equation
            // P(q)/(1+q²)² identify where to check world-space distance.
            let [d0, d1, d2, d3, d4] = coefficients;
            let stationary = [
                d1,
                2.0 * d2 - 4.0 * d0,
                3.0 * (d3 - d1),
                4.0 * d4 - 2.0 * d2,
                -d3,
            ];
            if polynomial_roots(&stationary).into_iter().any(|q| {
                let point = self.at(rotation + 2.0 * q.atan());
                unexpected(point)
                    && self.covers(point, tolerance)
                    && target.is_near(point, tolerance)
            }) {
                return true;
            }
        }
        self.endpoints
            .into_iter()
            .any(|point| unexpected(point) && target.is_near(point, tolerance))
            || target
                .endpoints
                .into_iter()
                .any(|point| unexpected(point) && self.is_near(point, tolerance))
    }
}

// Isolate all real roots in [-1, 1]. The roots of the derivative partition
// the interval into monotone pieces, including stationary (tangent) roots.
fn polynomial_roots(coefficients: &[f64]) -> SmallVec<[f64; 4]> {
    let scale = coefficients
        .iter()
        .map(|value| value.abs())
        .fold(0.0, f64::max);
    if scale == 0.0 {
        return SmallVec::new();
    }
    let tolerance = 64.0 * f64::EPSILON;
    let mut polynomial: SmallVec<[f64; 5]> =
        coefficients.iter().map(|value| value / scale).collect();
    while polynomial
        .last()
        .is_some_and(|value| value.abs() <= tolerance)
    {
        polynomial.pop();
    }
    match polynomial.as_slice() {
        [] | [_] => return SmallVec::new(),
        [constant, slope] => {
            let root = -constant / slope;
            return if (-1.0 - tolerance..=1.0 + tolerance).contains(&root) {
                SmallVec::from_slice(&[root.clamp(-1.0, 1.0)])
            } else {
                SmallVec::new()
            };
        }
        _ => {}
    }
    let derivative: SmallVec<[f64; 4]> = polynomial
        .iter()
        .enumerate()
        .skip(1)
        .map(|(degree, value)| degree as f64 * value)
        .collect();
    let evaluate = |x| {
        polynomial
            .iter()
            .rev()
            .fold(0.0_f64, |sum, &term| sum.mul_add(x, term))
    };
    let mut roots = SmallVec::new();
    let mut lo = -1.0;
    let mut a = evaluate(lo);
    if a.abs() <= tolerance {
        roots.push(lo);
    }
    for hi in polynomial_roots(&derivative)
        .into_iter()
        .filter(|root| root.abs() < 1.0)
        .chain([1.0])
    {
        let b = evaluate(hi);
        if b.abs() <= tolerance {
            roots.push(hi);
        } else if a.abs() > tolerance && a.is_sign_positive() != b.is_sign_positive() {
            let (mut left, mut right) = (lo, hi);
            for _ in 0..52 {
                let mid = (left + right) * 0.5;
                if evaluate(mid).is_sign_positive() == a.is_sign_positive() {
                    left = mid;
                } else {
                    right = mid;
                }
            }
            roots.push((left + right) * 0.5);
        }
        lo = hi;
        a = b;
    }
    roots
}

impl Curve<'_> {
    fn sample(self) -> Position {
        match self {
            Self::Segment(a, _) => a,
            Self::Round(round) => round.endpoints[0],
            Self::Parametric(curve) => curve.endpoints[0],
        }
    }

    fn size(self) -> f64 {
        match self {
            Self::Segment(a, b) => b.minus(a).norm(),
            Self::Round(round) => round.radius,
            Self::Parametric(curve) => curve.ellipse().major.norm(),
        }
    }

    fn length(self) -> f64 {
        match self {
            Self::Segment(a, b) => b.minus(a).norm(),
            Self::Round(round) => round.radius * round.sweep.abs(),
            Self::Parametric(curve) => curve.entity.length(),
        }
    }

    fn twice_area(self, origin: Position) -> f64 {
        match self {
            Self::Segment(a, b) => a.minus(origin).cross(b.minus(origin)),
            Self::Round(round) => {
                let [a, b] = round.endpoints.map(|point| point.minus(origin));
                let sweep = round.sweep;
                // Evaluate the sine difference without cancellation for a short arc.
                let segment = if sweep.abs() < 0.01 {
                    let square = sweep * sweep;
                    sweep * square / 6.0 * (1.0 - square / 20.0 + square * square / 840.0)
                } else {
                    sweep - sweep.sin()
                };
                a.cross(b) + round.radius.powi(2) * segment
            }
            Self::Parametric(curve) => {
                let signed = curve.entity.twice_area(origin.rotated(-curve.rotation));
                if curve.reversed { -signed } else { signed }
            }
        }
    }
}

fn inside(boundary: &[Curve<'_>], point: Position) -> bool {
    let crossings: usize = boundary
        .iter()
        .map(|&edge| match edge {
            Curve::Segment(a, b) => usize::from(
                (a.y > point.y) != (b.y > point.y)
                    && point.x < a.x + (b.x - a.x) * (point.y - a.y) / (b.y - a.y),
            ),
            Curve::Round(round) => round.crossings(point.y).filter(|&x| point.x < x).count(),
            Curve::Parametric(curve) => curve
                .ellipse()
                .crossings(point.y)
                .into_iter()
                .filter(|&x| point.x < x)
                .count(),
        })
        .sum();
    crossings % 2 == 1
}

fn touches(a: Curve<'_>, b: Curve<'_>, joints: &[Position]) -> bool {
    let tolerance = 1e-8 * a.size().max(b.size());
    let unexpected = |p: Position| {
        !joints
            .iter()
            .any(|&joint| p.minus(joint).norm() <= tolerance)
    };
    match (a, b) {
        (Curve::Segment(a, b), Curve::Segment(c, d)) => {
            let side = |p: Position, q: Position, r: Position| q.minus(p).cross(r.minus(p));
            let opposite = |x: f64, y: f64| (x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0);
            if opposite(side(a, b, c), side(a, b, d)) && opposite(side(c, d, a), side(c, d, b)) {
                return true;
            }
            [a, b, a.midpoint(b)]
                .into_iter()
                .any(|p| unexpected(p) && distance_to_segment(p, c, d) <= tolerance)
                || [c, d]
                    .into_iter()
                    .any(|p| unexpected(p) && distance_to_segment(p, a, b) <= tolerance)
        }
        (Curve::Segment(a, b), Curve::Round(round))
        | (Curve::Round(round), Curve::Segment(a, b)) => {
            let edge = b.minus(a);
            let length = edge.norm();
            let unit = Position::new(edge.x / length, edge.y / length);
            let center = round.center.minus(a);
            let projection = unit.dot(center);
            let distance = unit.cross(center).abs();
            offsets(round.radius, distance, tolerance).is_some_and(|offsets| {
                offsets.into_iter().any(|offset| {
                    let t = projection + offset;
                    let p = Position::new(a.x + unit.x * t, a.y + unit.y * t);
                    t >= -tolerance
                        && t <= length + tolerance
                        && round.covers(p, tolerance)
                        && unexpected(p)
                })
            })
        }
        (Curve::Parametric(curve), Curve::Segment(a, b))
        | (Curve::Segment(a, b), Curve::Parametric(curve)) => {
            curve.ellipse().touches_segment(a, b, tolerance, unexpected)
        }
        (Curve::Parametric(curve), Curve::Round(round))
        | (Curve::Round(round), Curve::Parametric(curve)) => {
            curve
                .ellipse()
                .touches_ellipse(round.ellipse(), tolerance, unexpected)
        }
        (Curve::Parametric(a), Curve::Parametric(b)) => {
            a.ellipse()
                .touches_ellipse(b.ellipse(), tolerance, unexpected)
        }
        (Curve::Round(a), Curve::Round(b)) => {
            let delta = b.center.minus(a.center);
            let distance = delta.norm();
            if distance <= tolerance {
                return (a.radius - b.radius).abs() <= tolerance
                    && ([a.endpoints[0], a.endpoints[1], a.at(a.sweep.abs() / 2.0)]
                        .into_iter()
                        .any(|p| unexpected(p) && b.covers(p, tolerance))
                        || [b.endpoints[0], b.endpoints[1], b.at(b.sweep.abs() / 2.0)]
                            .into_iter()
                            .any(|p| unexpected(p) && a.covers(p, tolerance)));
            }
            if distance > a.radius + b.radius + tolerance
                || distance < (a.radius - b.radius).abs() - tolerance
            {
                return false;
            }
            let unit = Position::new(delta.x / distance, delta.y / distance);
            let along = 0.5 * (distance + (a.radius - b.radius) * (a.radius + b.radius) / distance);
            let base = Position::new(a.center.x + unit.x * along, a.center.y + unit.y * along);
            offsets(a.radius, along.abs(), tolerance).is_some_and(|offsets| {
                offsets.into_iter().any(|offset| {
                    let p = Position::new(base.x - unit.y * offset, base.y + unit.x * offset);
                    unexpected(p) && a.covers(p, tolerance) && b.covers(p, tolerance)
                })
            })
        }
    }
}

fn offsets(radius: f64, distance: f64, tolerance: f64) -> Option<[f64; 2]> {
    let gap = radius - distance;
    if gap < -tolerance {
        return None;
    }
    let offset = if gap <= tolerance {
        0.0
    } else {
        (gap * (radius + distance)).sqrt()
    };
    Some([-offset, offset])
}

fn distance_to_segment(point: Position, a: Position, b: Position) -> f64 {
    let edge = b.minus(a);
    let offset = point.minus(a);
    let t = (edge.dot(offset) / edge.dot(edge)).clamp(0.0, 1.0);
    offset.minus(Position::new(t * edge.x, t * edge.y)).norm()
}

#[cfg(test)]
mod ellipse_tests {
    use super::*;

    fn ellipse(center: Position, major: Position, minor: Position) -> EllipseSpan {
        EllipseSpan {
            center,
            major,
            minor,
            start: 0.0,
            sweep: TAU,
            endpoints: [center.plus(major); 2],
        }
    }

    #[test]
    fn ellipses_report_tangencies_and_keep_nested_boundaries_separate() {
        let outer = ellipse(
            Position::new(0.0, 0.0),
            Position::new(4.0, 0.0),
            Position::new(0.0, 2.0),
        );
        let hole = |offset, radius| Round::circle(Position::new(offset, 0.0), radius).ellipse();
        let tolerance = 1e-8;
        assert!(!outer.touches_ellipse(hole(0.0, 1.0), tolerance, |_| true));
        assert!(outer.touches_ellipse(hole(5.0, 1.0), tolerance, |_| true));
        assert!(!outer.touches_ellipse(hole(5.01, 1.0), tolerance, |_| true));
        // A line tangent to the top of the ellipse hits once.
        assert!(outer.touches_segment(
            Position::new(-1.0, 2.0),
            Position::new(1.0, 2.0),
            tolerance,
            |_| true,
        ));
    }

    #[test]
    fn hatch_cuts_follow_the_world_heading_of_a_rotated_ellipse() {
        let ellipse = ellipse(
            Position::new(0.0, 0.0),
            Position::new(2.4, 3.2),
            Position::new(-1.6, 1.2),
        );
        let [min, max] = {
            let extents = ellipse.y_extents();
            [
                extents.into_iter().fold(f64::INFINITY, f64::min),
                extents.into_iter().fold(f64::NEG_INFINITY, f64::max),
            ]
        };
        assert!((max - 2.0 * 73.0_f64.sqrt() / 5.0).abs() <= 1e-10);
        assert!((min + max).abs() <= 1e-10);
        let mut crossings = ellipse.crossings(0.0);
        crossings.sort_unstable_by(f64::total_cmp);
        let half_span = 20.0 / 73.0_f64.sqrt();
        assert_eq!(crossings.len(), 2);
        assert!((crossings[0] + half_span).abs() <= 1e-10);
        assert!((crossings[1] - half_span).abs() <= 1e-10);
    }

    #[test]
    fn coincident_supports_honor_their_bounded_sweeps() {
        let mut first = ellipse(
            Position::new(0.0, 0.0),
            Position::new(4.0, 0.0),
            Position::new(0.0, 2.0),
        );
        first.sweep = FRAC_PI_2;
        first.endpoints[1] = first.at(FRAC_PI_2);
        let mut second = first;
        second.start = FRAC_PI_2;
        second.endpoints = [second.at(FRAC_PI_2), second.at(PI)];
        let expected_joint = first.endpoints[1];
        assert!(!first.touches_ellipse(second, 1e-8, |point| {
            point.minus(expected_joint).norm() > 1e-8
        }));
        second.start = FRAC_PI_2 / 2.0;
        second.endpoints = [
            second.at(second.start),
            second.at(second.start + second.sweep),
        ];
        assert!(first.touches_ellipse(second, 1e-8, |_| true));
    }
}
