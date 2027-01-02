//! Section hatching derived from closed profile boundaries.
use super::{BoundaryPath, Round, ends};
use crate::{Boundary, Diagnostic, Geometry, PathEdge, Position, diagnostic};
use serde::Serialize;
use std::f64::consts::FRAC_PI_2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
pub(crate) enum HatchBoundary {
    Line(usize),
    Arc(usize),
    Circle(usize),
    Curve(usize),
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub(crate) struct HatchAnnotation {
    pub source_line: usize,
    pub boundary: HatchBoundary,
    pub angle: Option<f64>,
    /// Perpendicular spacing in sketch units.
    pub spacing: Option<f64>,
}

/// A material profile and its resolved hatch pattern.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct HatchRegion {
    pub source_line: usize,
    pub profile: usize,
    /// Clockwise angle in degrees from the sketch X axis.
    pub angle: f64,
    /// Perpendicular spacing in sketch units.
    pub spacing: f64,
}

impl HatchBoundary {
    pub(crate) fn belongs_to(self, boundary: &Boundary) -> bool {
        match (self, boundary) {
            (Self::Line(index), Boundary::Lines { lines, .. }) => lines.contains(&index),
            (Self::Circle(index), Boundary::Circle { circle }) => index == *circle,
            (Self::Curve(index), Boundary::Curve { curve }) => index == *curve,
            (Self::Curve(index), Boundary::Path { edges }) => edges
                .iter()
                .any(|edge| matches!(edge, PathEdge::Curve { curve, .. } if *curve == index)),
            (Self::Line(index), Boundary::Path { edges }) => edges
                .iter()
                .any(|edge| matches!(edge, PathEdge::Line { line, .. } if *line == index)),
            (Self::Arc(index), Boundary::Path { edges }) => edges
                .iter()
                .any(|edge| matches!(edge, PathEdge::Arc { arc, .. } if *arc == index)),
            _ => false,
        }
    }
}

pub(crate) fn is_hatch_diagnostic(diagnostic: &Diagnostic) -> bool {
    matches!(
        diagnostic.code,
        "hatch_region" | "hatch_conflict" | "hatch_density"
    )
}

pub(crate) fn refresh(geometry: &mut Geometry, annotations: &[HatchAnnotation]) {
    (geometry.hatch_regions, geometry.hatch_diagnostics) = resolve(geometry, annotations);
}

fn resolve(
    geometry: &Geometry,
    annotations: &[HatchAnnotation],
) -> (Vec<HatchRegion>, Vec<Diagnostic>) {
    if annotations.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let default_spacing = 2.0 / geometry.units.millimetres();
    let mut regions = vec![None::<HatchRegion>; geometry.profiles.len()];
    let mut conflicts = vec![false; geometry.profiles.len()];
    let mut diagnostics = Vec::new();
    for row in annotations {
        let mut matches = geometry
            .profiles
            .iter()
            .enumerate()
            .filter_map(|(index, profile)| {
                row.boundary.belongs_to(&profile.boundary).then_some(index)
            });
        let profile = match (matches.next(), matches.next()) {
            (Some(index), None) => index,
            (Some(_), Some(_)) => {
                diagnostics.push(diagnostic(
                    "hatch_region",
                    Some(row.source_line),
                    "hatch selector matches multiple outer boundaries",
                ));
                continue;
            }
            (None, _) => {
                let hole = geometry
                    .profiles
                    .iter()
                    .flat_map(|profile| &profile.holes)
                    .any(|hole| row.boundary.belongs_to(hole));
                let message = if hole {
                    "hatch selector is on a hole; select a path on the outer boundary"
                } else {
                    "hatch selector is not on a closed material profile"
                };
                diagnostics.push(diagnostic("hatch_region", Some(row.source_line), message));
                continue;
            }
        };
        let region = HatchRegion {
            source_line: row.source_line,
            profile,
            angle: row.angle.unwrap_or(45.0).rem_euclid(180.0),
            spacing: row.spacing.unwrap_or(default_spacing),
        };
        if let Some(previous) = regions[profile] {
            let angle_delta = (previous.angle - region.angle).abs();
            if angle_delta.min(180.0 - angle_delta) > 1e-9 || previous.spacing != region.spacing {
                conflicts[profile] = true;
                diagnostics.push(diagnostic(
                    "hatch_conflict",
                    Some(row.source_line),
                    format!(
                        "hatch pattern conflicts with the entry on line {}",
                        previous.source_line
                    ),
                ));
            }
        } else {
            regions[profile] = Some(region);
        }
    }
    let mut remaining = 16_384;
    let mut accepted = Vec::new();
    for region in regions
        .into_iter()
        .flatten()
        .filter(|region| !conflicts[region.profile])
    {
        let pattern = Pattern::new(geometry, region);
        if let Some(rows) = pattern
            .rows()
            .filter(|rows| rows.end - rows.start <= 4096 && rows.end - rows.start <= remaining)
        {
            remaining -= rows.end - rows.start;
            accepted.push(region);
        } else {
            diagnostics.push(diagnostic(
                "hatch_density",
                Some(region.source_line),
                "hatch pattern exceeds the supported density; increase spacing",
            ));
        }
    }
    accepted.sort_by_key(|region| region.source_line);
    (accepted, diagnostics)
}

/// Compute clipped hatch strokes in sketch coordinates.
///
/// A positive minimum spacing can omit dense patterns in an interactive view.
pub fn hatch_strokes(geometry: &Geometry, minimum_spacing: f64) -> Vec<[Position; 2]> {
    let mut strokes = Vec::new();
    for &region in &geometry.hatch_regions {
        if region.spacing >= minimum_spacing {
            let profile = &geometry.profiles[region.profile];
            Pattern::new(geometry, region).clip(geometry, &profile.holes, &mut strokes);
        }
    }
    strokes
}

struct Pattern<'a> {
    paths: Vec<BoundaryPath<'a>>,
    rotation: f64,
    spacing: f64,
    min_y: f64,
    max_y: f64,
}

impl<'a> Pattern<'a> {
    fn new(geometry: &'a Geometry, region: HatchRegion) -> Self {
        let rotation = region.angle.to_radians();
        let profile = &geometry.profiles[region.profile];
        let paths = boundary_paths(geometry, &profile.boundary, rotation);
        let (min_y, max_y) = paths
            .iter()
            .flat_map(y_extents)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), y| {
                (min.min(y), max.max(y))
            });
        Self {
            paths,
            rotation,
            spacing: region.spacing,
            min_y,
            max_y,
        }
    }

    fn rows(&self) -> Option<std::ops::Range<i64>> {
        // Shift the lattice by half a spacing and keep its phase in sketch coordinates.
        let first = (self.min_y / self.spacing - 0.5).ceil();
        let end = (self.max_y / self.spacing - 0.5).ceil();
        let limit = (1_u64 << 51) as f64;
        (first.abs() <= limit && end.abs() <= limit).then_some(first as i64..end as i64)
    }

    fn clip(
        mut self,
        geometry: &'a Geometry,
        holes: &[Boundary],
        strokes: &mut Vec<[Position; 2]>,
    ) {
        let Some(rows) = self.rows().filter(|rows| rows.end - rows.start <= 4096) else {
            return;
        };
        let rotation = self.rotation;
        self.paths.extend(
            holes
                .iter()
                .flat_map(|hole| boundary_paths(geometry, hole, rotation)),
        );
        let mut crossings = Vec::new();
        let mut along_boundary = Vec::new();
        for row in rows {
            crossings.clear();
            along_boundary.clear();
            let y = (row as f64 + 0.5) * self.spacing;
            for path in &self.paths {
                match path {
                    BoundaryPath::Segment(a, b) => {
                        if (a.y > y) != (b.y > y) {
                            crossings.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
                        } else if a.y == y && b.y == y {
                            along_boundary.push([a.x.min(b.x), a.x.max(b.x)]);
                        }
                    }
                    BoundaryPath::Round(round) => crossings.extend(round.crossings(y)),
                    BoundaryPath::Parametric(curve) => crossings.extend(curve.crossings(y)),
                    BoundaryPath::Spline(curve) => {
                        crossings.extend(curve.spline.crossings(y));
                        along_boundary.extend(curve.spline.boundary_intervals(y));
                    }
                }
            }
            crossings.sort_unstable_by(f64::total_cmp);
            along_boundary.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
            let mut append = |start, end| {
                if start < end {
                    strokes.push([start, end].map(|x| Position::new(x, y).rotated(-self.rotation)));
                }
            };
            for &[start, end] in crossings.as_chunks::<2>().0 {
                let mut start = start;
                for &[left, right] in &along_boundary {
                    append(start, left.min(end));
                    start = start.max(right);
                    if start >= end {
                        break;
                    }
                }
                append(start, end);
            }
        }
    }
}

fn boundary_paths<'a>(
    geometry: &'a Geometry,
    boundary: &Boundary,
    rotation: f64,
) -> Vec<BoundaryPath<'a>> {
    let point = |index: usize| {
        let vertex = geometry.profile_vertex(index);
        geometry.points[vertex].position.rotated(rotation)
    };
    match boundary {
        Boundary::Lines { points, .. } => points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(&a, &b)| BoundaryPath::Segment(point(a), point(b)))
            .collect(),
        Boundary::Circle { circle } => {
            let circle = &geometry.circles[*circle];
            vec![BoundaryPath::Round(Round::circle(
                circle.center.rotated(rotation),
                circle.radius,
            ))]
        }
        Boundary::Curve { curve } => vec![rotate_parametric(
            geometry,
            &PathEdge::Curve {
                curve: *curve,
                reversed: false,
            },
            rotation,
        )],
        Boundary::Path { edges } => edges
            .iter()
            .map(|edge| match *edge {
                PathEdge::Line { reversed, .. } => {
                    let [a, b] = ends(geometry, edge).map(point);
                    if reversed {
                        BoundaryPath::Segment(b, a)
                    } else {
                        BoundaryPath::Segment(a, b)
                    }
                }
                PathEdge::Arc { arc, reversed } => {
                    let [a, b] = ends(geometry, edge).map(point);
                    let mut round = Round::arc(geometry, &geometry.arcs[arc], reversed);
                    round.start += rotation;
                    round.center = round.center.rotated(rotation);
                    round.endpoints = if reversed { [b, a] } else { [a, b] };
                    BoundaryPath::Round(round)
                }
                PathEdge::Curve { .. } => rotate_parametric(geometry, edge, rotation),
            })
            .collect(),
    }
}

fn rotate_parametric<'a>(
    geometry: &'a Geometry,
    edge: &PathEdge,
    rotation: f64,
) -> BoundaryPath<'a> {
    match super::boundary_path(geometry, edge) {
        BoundaryPath::Parametric(curve) => BoundaryPath::Parametric(curve.rotated(rotation)),
        BoundaryPath::Spline(curve) => BoundaryPath::Spline(curve.rotated(rotation)),
        _ => unreachable!("parametric path edge"),
    }
}

fn y_extents(path: &BoundaryPath<'_>) -> [f64; 4] {
    match path {
        BoundaryPath::Segment(a, b) => [a.y, b.y, a.y, b.y],
        BoundaryPath::Parametric(curve) => curve.y_extents(),
        BoundaryPath::Spline(curve) => curve.spline.y_extents(),
        BoundaryPath::Round(round) => {
            let at = |angle| {
                let travel = crate::arc_geometry::angle_travel(round.start, round.sweep, angle);
                if travel <= round.sweep.abs() {
                    round.at(travel).y
                } else {
                    round.endpoints[0].y
                }
            };
            [
                round.endpoints[0].y,
                round.endpoints[1].y,
                at(FRAC_PI_2),
                at(-FRAC_PI_2),
            ]
        }
    }
}
