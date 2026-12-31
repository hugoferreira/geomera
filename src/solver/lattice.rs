//! Bounded search over joint lattice positions, refined by the continuous solver.
use super::*;

const SITES_PER_POINT: usize = 9;
const ASSIGNMENTS_PER_SEED: usize = 16;
const TRIAL_LIMIT: usize = 48;

struct SnapGroup {
    points: Vec<PointRef>,
    line: usize,
    fixed: Option<Position>,
}

/// Site assignments available from a previous feasible branch.
pub(super) struct RetainedSites<'a> {
    vertices: &'a [usize],
    groups: Vec<SnapGroup>,
}

impl<'a> RetainedSites<'a> {
    pub(super) fn new(sketch: &Sketch, vertices: &'a [usize]) -> Self {
        let groups = if sketch.has_grid_constraints() {
            groups(sketch, vertices)
        } else {
            Vec::new()
        };
        Self { vertices, groups }
    }

    pub(super) fn points(&self) -> impl Iterator<Item = PointRef> + '_ {
        self.groups
            .iter()
            .flat_map(|group| group.points.iter().copied())
            .filter(|&point| point != PointRef::Origin)
    }

    pub(super) fn search(&self, sketch: &Sketch, affected: &[bool]) -> Option<SiteSearch<'_>> {
        let groups: Vec<_> = self
            .groups
            .iter()
            .filter(|group| {
                group
                    .points
                    .iter()
                    .any(|point| point.offset(sketch).is_some_and(|offset| affected[offset]))
            })
            .collect();
        if groups.is_empty() {
            return None;
        }
        Some(SiteSearch {
            grid: sketch.grid.expect("snap must have a declared grid"),
            groups,
        })
    }

    fn pinned_sketch(&self, sketch: &Sketch, geometry: &Geometry) -> Sketch {
        let positions: Vec<_> = self
            .groups
            .iter()
            .map(|group| world_position(geometry, group.points[0]))
            .collect();
        with_pins(sketch, &self.groups, &positions).0
    }

    pub(super) fn has_matching_scale(&self, graph: &Graph<'_>, geometry: &Geometry) -> bool {
        graph.sketch.arcs.is_empty()
            || self.points().next().is_none()
            || Graph::normalization_scale(
                &self.pinned_sketch(graph.sketch, geometry),
                self.vertices,
            ) == graph.scale
    }

    pub(super) fn with_rank_graph<T>(
        &self,
        graph: &Graph<'_>,
        geometry: &Geometry,
        analyze: impl FnOnce(&Graph<'_>) -> T,
    ) -> Option<T> {
        if self.points().next().is_none() {
            return Some(analyze(graph));
        }
        let trial = self.pinned_sketch(graph.sketch, geometry);
        let pinned = Graph::new(&trial, self.vertices);
        (pinned.scale == graph.scale).then(|| analyze(&pinned))
    }

    pub(super) fn filter_rank_diagnostics(&self, diagnostics: &mut Vec<Diagnostic>) {
        discard_pin_warnings(diagnostics, &self.groups);
    }
}

pub(super) struct SiteSearch<'a> {
    grid: Grid,
    groups: Vec<&'a SnapGroup>,
}

impl SiteSearch<'_> {
    /// The closest local assignment to the relaxed drawing. The caller
    /// must verify that every hard relation survives the pins.
    pub(super) fn nearest_pins(
        &self,
        graph: &Graph<'_>,
        values: &[f64],
    ) -> Option<Vec<(usize, Position)>> {
        let mut pins = Vec::new();
        for group in &self.groups {
            let target = group.points[0]
                .offset(graph.sketch)
                .map_or(Position::new(0.0, 0.0), |offset| {
                    position(values, offset).scaled(graph.scale)
                });
            let site = match group.fixed {
                Some(fixed) if self.grid.contains(fixed) => fixed,
                Some(_) => return None,
                None => self.grid.nearest(target, [true; 2])?,
            };
            pins.extend(
                group
                    .points
                    .iter()
                    .filter_map(|point| point.offset(graph.sketch).map(|offset| (offset, site))),
            );
        }
        Some(pins)
    }

    pub(super) fn proposals(&self, graph: &Graph<'_>, values: &[f64]) -> Vec<Assignment> {
        assignments(self.grid, self.groups.iter().copied(), |point| {
            point
                .offset(graph.sketch)
                .map_or(Position::new(0.0, 0.0), |offset| {
                    Position::new(
                        values[offset] * graph.scale,
                        values[offset + 1] * graph.scale,
                    )
                })
        })
    }

    pub(super) fn drag_proposals(
        &self,
        graph: &Graph<'_>,
        values: &[f64],
        known: &[bool],
    ) -> Vec<Assignment> {
        assignments_where(
            self.grid,
            self.groups.iter().copied(),
            |point| {
                point
                    .offset(graph.sketch)
                    .map_or(Position::new(0.0, 0.0), |i| {
                        position(values, i).scaled(graph.scale)
                    })
            },
            |group, site| {
                group.points.iter().all(|point| {
                    point.offset(graph.sketch).is_none_or(|offset| {
                        [site.x, site.y]
                            .into_iter()
                            .enumerate()
                            .all(|(axis, value)| {
                                let index = offset + axis;
                                !known[index]
                                    || (values[index] * graph.scale - value).abs()
                                        <= self.grid.spacing() * 1e-9
                            })
                    })
                })
            },
        )
    }

    pub(super) fn pins<'a>(
        &'a self,
        sketch: &'a Sketch,
        assignment: &'a Assignment,
    ) -> impl Iterator<Item = (usize, Position)> + 'a {
        self.groups
            .iter()
            .zip(&assignment.positions)
            .flat_map(move |(group, &position)| {
                group
                    .points
                    .iter()
                    .filter_map(move |point| point.offset(sketch).map(|offset| (offset, position)))
            })
    }
}

pub(super) struct Assignment {
    positions: Vec<Position>,
    distance: f64,
}

struct Candidate {
    report: SolveReport,
    mobility: SketchMobility,
    parameters: Vec<f64>,
    cost: f64,
    sites: Vec<Position>,
}

pub(super) fn solve(
    sketch: &Sketch,
    cancelled: &impl Fn() -> bool,
    mobility_out: Option<&mut SketchMobility>,
) -> Option<SolveReport> {
    if cancelled() {
        return None;
    }
    let grid = sketch.grid.expect("snap must have a declared grid");
    let vertices = planar::coincident_vertices(sketch);
    let groups = groups(sketch, &vertices);
    let mut relaxed = sketch.clone();
    relaxed
        .constraints
        .retain(|constraint| !matches!(constraint.relation, Relation::Snap(_)));
    if let Some(conflict) = contradiction(&relaxed, &vertices) {
        return Some(failure(SolveStatus::Inconsistent, conflict));
    }
    for group in &groups {
        if let Some(fixed) = group.fixed
            && !grid.contains(fixed)
        {
            return Some(if grid.nearest(fixed, [true; 2]).is_some() {
                failure(
                    SolveStatus::Inconsistent,
                    diagnostic(
                        "inconsistent",
                        Some(group.line),
                        "fixed position is off the declared grid",
                    ),
                )
            } else {
                failure(
                    SolveStatus::Unresolved,
                    diagnostic(
                        "grid_search",
                        Some(group.line),
                        "grid sites cannot be resolved at the fixed position",
                    ),
                )
            });
        }
    }

    if let Some(positions) = groups
        .iter()
        .map(|group| group.fixed)
        .collect::<Option<Vec<_>>>()
    {
        let (trial, pins) = with_pins(&relaxed, &groups, &positions);
        let mut mobility = SketchMobility::default();
        let mut report = solve_continuous(&trial, cancelled, Some(&mut mobility), None, &pins)?;
        if let Some(geometry) = &report.geometry {
            let graph = Graph::new(sketch, &vertices);
            let mut parameters = Vec::new();
            let Some(metrics) = graph.checked_geometry(geometry, &mut parameters) else {
                return Some(exhausted(groups[0].line));
            };
            report.max_residual = Some(metrics.hard_max);
            report
                .alternatives
                .retain(|branch| graph.checked_geometry(branch, &mut parameters).is_some());
            if let Some(axes) = mobility_out {
                *axes = mobility;
            }
        }
        discard_pin_warnings(&mut report.diagnostics, &groups);
        return Some(report);
    }

    let guide = solve_continuous(&relaxed, cancelled, None, None, &[])?;
    if !guide.status.is_feasible() {
        return Some(guide);
    }
    let proposals: Vec<_> = guide
        .geometry
        .iter()
        .chain(&guide.alternatives)
        .map(|hint| {
            (
                hint,
                assignments(grid, groups.iter(), |point| world_position(hint, point)),
            )
        })
        .collect();
    let graph = Graph::new(sketch, &vertices);
    let mut candidates = Vec::new();
    let mut rejected = Vec::new();
    let mut precheck = AssignmentPrecheck::new(&graph, &groups);
    for (hint, option) in trials(&proposals) {
        if cancelled() {
            return None;
        }
        if precheck.rejects(&groups, &option.positions) {
            rejected.push((hint, option));
            continue;
        }
        solve_assignment(
            &graph,
            &relaxed,
            &groups,
            hint,
            option,
            &mut candidates,
            cancelled,
        )?;
    }
    // Keep the original search available if the inexpensive test ruled out
    // every surviving trial near a numerical tolerance.
    if candidates.is_empty() {
        for (hint, option) in rejected {
            solve_assignment(
                &graph,
                &relaxed,
                &groups,
                hint,
                option,
                &mut candidates,
                cancelled,
            )?;
        }
    }
    candidates.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    let mut candidates = candidates.into_iter();
    let Some(mut selected) = candidates.next() else {
        return Some(exhausted(groups[0].line));
    };
    if selected.report.status == SolveStatus::Solved {
        selected.report.alternatives.extend(
            candidates
                .filter(|candidate| candidate.report.status == SolveStatus::Solved)
                .filter_map(|candidate| candidate.report.geometry)
                .take(BRANCH_LIMIT - 1),
        );
    }
    if let Some(axes) = mobility_out {
        *axes = selected.mobility;
    }
    discard_pin_warnings(&mut selected.report.diagnostics, &groups);
    Some(selected.report)
}

fn solve_assignment(
    graph: &Graph<'_>,
    relaxed: &Sketch,
    groups: &[SnapGroup],
    hint: &Geometry,
    option: &Assignment,
    candidates: &mut Vec<Candidate>,
    cancelled: &impl Fn() -> bool,
) -> Option<()> {
    let (trial, pins) = with_pins(relaxed, groups, &option.positions);
    let mut mobility = SketchMobility::default();
    let mut report = solve_continuous(&trial, cancelled, Some(&mut mobility), Some(hint), &pins)?;
    if let Some(geometry) = &report.geometry {
        let mut parameters = Vec::new();
        if let Some(metrics) = graph.checked_geometry(geometry, &mut parameters)
            && !candidates.iter().any(|existing| {
                existing.sites == option.positions
                    && same_parameters(&existing.parameters, &parameters)
            })
        {
            report.max_residual = Some(metrics.hard_max);
            candidates.push(Candidate {
                report,
                mobility,
                parameters,
                cost: metrics.soft_cost,
                sites: option.positions.clone(),
            });
        }
    }
    Some(())
}

struct AssignmentPrecheck<'a, 's> {
    graph: &'a Graph<'s>,
    values: Vec<f64>,
    edges: Vec<&'a Edge<'s>>,
}

impl<'a, 's> AssignmentPrecheck<'a, 's> {
    fn new(graph: &'a Graph<'s>, groups: &[SnapGroup]) -> Self {
        use planar::{BoundSubject, Locus, Measure};
        let sketch = graph.sketch;
        let targets = driven::targets(sketch);
        let mut known: Vec<_> = targets.iter().map(Option::is_some).collect();
        let mut values: Vec<_> = targets
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                let value = value.unwrap_or_default();
                if index < sketch.arc_offset(0) {
                    value / graph.scale
                } else {
                    value
                }
            })
            .collect();
        let affected = vec![true; known.len()];
        planar::curves::seed_spline_points(sketch, &mut values, &mut known, &affected);
        driven::seed_midpoints(sketch, &mut values, &mut known);
        let mut snapped = vec![false; values.len()];
        for offset in groups
            .iter()
            .flat_map(|group| &group.points)
            .filter_map(|point| point.offset(sketch))
        {
            snapped[offset..offset + 2].fill(true);
        }
        let edges = graph
            .edges
            .iter()
            .filter(|edge| {
                if edge.constraint.soft
                    || !edge.parameters.iter().any(|&index| snapped[index])
                    || !edge
                        .parameters
                        .iter()
                        .all(|&index| known[index] || snapped[index])
                {
                    return false;
                }
                // Only linear checks, so errors in implied coordinates do not
                // amplify through normalized directions or curved geometry.
                match edge.constraint.relation {
                    Relation::Fix(..)
                    | Relation::Horizontal(_)
                    | Relation::Vertical(_)
                    | Relation::Midpoint(..)
                    | Relation::Planar(
                        Planar::FixPoint(..)
                        | Planar::CoordinateDifference(..)
                        | Planar::Coincident(..)
                        | Planar::Midpoint(..),
                    ) => true,
                    Relation::Planar(Planar::Bound(
                        BoundSubject::Measure(Measure::Projection(
                            _,
                            _,
                            Locus::XAxis | Locus::YAxis,
                        )),
                        _,
                        target,
                    )) => target.measure.is_none(),
                    _ => false,
                }
            })
            .collect();
        Self {
            graph,
            values,
            edges,
        }
    }

    fn rejects(&mut self, groups: &[SnapGroup], positions: &[Position]) -> bool {
        if self.edges.is_empty() {
            return false;
        }
        for (group, &position) in groups.iter().zip(positions) {
            for offset in group
                .points
                .iter()
                .filter_map(|point| point.offset(self.graph.sketch))
            {
                self.values[offset] = position.x / self.graph.scale;
                self.values[offset + 1] = position.y / self.graph.scale;
            }
        }
        // Leave room for the residual tolerance in the hard relations that
        // supplied the inferred coordinates as well as in the tested row.
        let margin = self.graph.edges.len().max(32) as f64 * FEASIBILITY;
        self.edges.iter().any(|edge| {
            let residual = self
                .graph
                .residual(&edge.constraint.relation, &self.values)
                .max_abs();
            residual.is_finite() && residual > margin
        })
    }
}

// Visit the closest option from each relaxed solution before spending the
// remaining budget on more distant sites.
pub(super) fn trials<T>(
    proposals: &[(T, Vec<Assignment>)],
) -> impl Iterator<Item = (&T, &Assignment)> {
    (0..ASSIGNMENTS_PER_SEED)
        .flat_map(move |round| {
            proposals
                .iter()
                .filter_map(move |(hint, options)| options.get(round).map(|option| (hint, option)))
        })
        .take(TRIAL_LIMIT)
}

fn discard_pin_warnings(diagnostics: &mut Vec<Diagnostic>, groups: &[SnapGroup]) {
    // The solver sees individual pins, while the author wrote a single relation
    // that may still constrain a different point from the same list.
    diagnostics.retain(|item| {
        !matches!(
            item.code,
            "redundant" | "locally_dependent" | "branch_selection"
        ) || !groups.iter().any(|group| item.line == Some(group.line))
    });
}

pub(super) fn matches_grid(sketch: &Sketch, geometry: &Geometry) -> bool {
    let Some(grid) = sketch.grid else {
        return true;
    };
    sketch.active_constraints().all(|constraint| {
        let Relation::Snap(points) = &constraint.relation else {
            return true;
        };
        points
            .iter()
            .all(|&point| grid.contains(world_position(geometry, point)))
    })
}

fn world_position(geometry: &Geometry, point: PointRef) -> Position {
    match point {
        PointRef::Point(index) => geometry.points[index].position,
        PointRef::Center(index) => geometry.circles[index].center,
        PointRef::Origin => Position::new(0.0, 0.0),
    }
}

fn exhausted(line: usize) -> SolveReport {
    failure(
        SolveStatus::Unresolved,
        diagnostic(
            "grid_search",
            Some(line),
            "bounded grid search found no feasible assignment",
        ),
    )
}

fn groups(sketch: &Sketch, vertices: &[usize]) -> Vec<SnapGroup> {
    let mut fixed = vec![None; vertices.len()];
    fixed[vertices[PointRef::Origin.slot(sketch)]] = Some(Position::new(0.0, 0.0));
    for (point, position) in sketch
        .active_constraints()
        .filter(|c| !c.soft)
        .flat_map(|c| c.relation.point_locks())
    {
        fixed[vertices[point.slot(sketch)]] = Some(position);
    }
    let mut groups: Vec<SnapGroup> = Vec::new();
    let mut owner = vec![None::<usize>; vertices.len()];
    for constraint in sketch.active_constraints() {
        let Relation::Snap(points) = &constraint.relation else {
            continue;
        };
        for &point in points {
            let vertex = vertices[point.slot(sketch)];
            if let Some(index) = owner[vertex] {
                if !groups[index].points.contains(&point) {
                    groups[index].points.push(point);
                }
            } else {
                owner[vertex] = Some(groups.len());
                groups.push(SnapGroup {
                    points: vec![point],
                    line: constraint.line,
                    fixed: fixed[vertex],
                });
            }
        }
    }
    groups
}

fn assignments<'a>(
    grid: Grid,
    groups: impl Iterator<Item = &'a SnapGroup>,
    target_position: impl Fn(PointRef) -> Position,
) -> Vec<Assignment> {
    assignments_where(grid, groups, target_position, |_, _| true)
}

fn assignments_where<'a>(
    grid: Grid,
    groups: impl Iterator<Item = &'a SnapGroup>,
    target_position: impl Fn(PointRef) -> Position,
    accepts: impl Fn(&SnapGroup, Position) -> bool,
) -> Vec<Assignment> {
    let mut options = vec![Assignment {
        positions: Vec::new(),
        distance: 0.0,
    }];
    for group in groups {
        if let Some(position) = group.fixed {
            if !grid.contains(position) || !accepts(group, position) {
                return Vec::new();
            }
            for option in &mut options {
                option.positions.push(position);
            }
            continue;
        }
        let target = target_position(group.points[0]);
        let Some(site) = grid.nearest(target, [true; 2]) else {
            return Vec::new();
        };
        let spacing = grid.spacing();
        let reach = Position::new(spacing, spacing);
        let bounds = Bounds {
            min: site.minus(reach),
            max: site.plus(reach),
        };
        let mut sites: Vec<_> = grid
            .sites_in(bounds)
            .filter(|&(_, site)| accepts(group, site))
            .map(|(_, candidate)| {
                let distance = candidate.minus(target).scaled(spacing.recip()).norm();
                (candidate, distance.powi(2))
            })
            .collect();
        sites.sort_by(|a, b| a.1.total_cmp(&b.1));
        sites.truncate(SITES_PER_POINT);
        options = options
            .iter()
            .flat_map(|option| {
                sites.iter().map(move |&(position, cost)| {
                    let mut positions = option.positions.clone();
                    positions.push(position);
                    Assignment {
                        positions,
                        distance: option.distance + cost,
                    }
                })
            })
            .collect();
        options.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        options.truncate(ASSIGNMENTS_PER_SEED);
    }
    options
}

fn with_pins(
    relaxed: &Sketch,
    groups: &[SnapGroup],
    positions: &[Position],
) -> (Sketch, Vec<(PointRef, Position)>) {
    let mut trial = relaxed.clone();
    let mut pins = Vec::new();
    for (group, &position) in groups.iter().zip(positions) {
        for &point in &group.points {
            if point == PointRef::Origin {
                continue;
            }
            pins.push((point, position));
            trial.constraints.push(Constraint {
                line: group.line,
                soft: false,
                disabled: false,
                relation: Relation::Planar(Planar::FixPoint(point, position)),
            });
        }
    }
    (trial, pins)
}

fn failure(status: SolveStatus, diagnostic: Diagnostic) -> SolveReport {
    SolveReport {
        status,
        degrees_of_freedom: None,
        max_residual: None,
        diagnostics: vec![diagnostic],
        geometry: None,
        alternatives: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_trim_points_rule_out_the_nearest_grid_row() {
        let source = include_str!("../../tests/fixtures/drag/trimmed_grid_retry.geom");
        let sketch = parse(source).unwrap();
        let vertices = planar::coincident_vertices(&sketch);
        let groups = groups(&sketch, &vertices);
        let graph = Graph::new(&sketch, &vertices);
        let mut check = AssignmentPrecheck::new(&graph, &groups);

        assert!(check.rejects(&groups, &[Position::new(0.0, 1.5), Position::new(1.0, 1.5)]));
        assert!(check.rejects(&groups, &[Position::new(0.0, 2.0), Position::new(1.0, 1.5)]));
        assert!(!check.rejects(&groups, &[Position::new(0.0, 2.0), Position::new(1.0, 2.0)]));
    }
}
