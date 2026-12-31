use super::rank::RankCache;
use super::*;
use std::cell::Cell;
use std::collections::HashMap;

/// Keeps the last solved document for incremental preview edits.
#[derive(Default)]
pub struct PreviewSolver {
    cached: Option<(Sketch, Arc<SolveReport>)>,
    failed: Option<(Sketch, Arc<SolveReport>)>,
    mobility: SketchMobility,
    rank: RankCache,
    current_feasible: bool,
}

impl PreviewSolver {
    /// Solve a validated revision, reusing coordinates when the solve inputs match.
    pub fn solve(&mut self, sketch: Sketch) -> Arc<SolveReport> {
        self.solve_until(sketch, || false)
            .expect("solve without cancellation")
    }

    /// A cancelled revision produces no report and leaves the previous cache available.
    pub fn solve_until(
        &mut self,
        sketch: Sketch,
        cancelled: impl Fn() -> bool,
    ) -> Option<Arc<SolveReport>> {
        let stopped = Cell::new(false);
        let cancelled = || {
            if stopped.get() || cancelled() {
                stopped.set(true);
                return true;
            }
            false
        };
        if cancelled() {
            return None;
        }
        let reused = self
            .failed
            .iter()
            .chain(&self.cached)
            .find_map(|(previous, report)| reuse_report(report, previous, &sketch));
        let (report, analysis) = match reused {
            Some(report) => (report, None),
            None => {
                let updated = self.cached.as_ref().and_then(|(previous, report)| {
                    if previous.units == sketch.units && same_entity_slots(previous, &sketch) {
                        incremental::refine(previous, &sketch, report, &self.rank, &cancelled)
                    } else {
                        None
                    }
                });
                if let Some(refined) = updated {
                    (
                        Arc::new(refined.report),
                        Some((refined.mobility, refined.rank)),
                    )
                } else {
                    let mut mobility = SketchMobility::default();
                    let report = Arc::new(solve_until(&sketch, &cancelled, Some(&mut mobility))?);
                    (report, Some((mobility, RankCache::default())))
                }
            }
        };
        if cancelled() {
            return None;
        }
        self.current_feasible = report.status.is_feasible();
        if self.current_feasible {
            if let Some((mobility, rank)) = analysis {
                self.mobility = mobility;
                self.rank = rank;
            }
            self.cached = Some((sketch, Arc::clone(&report)));
            self.failed = None;
        } else {
            self.failed = Some((sketch, Arc::clone(&report)));
        }
        Some(report)
    }

    /// Whether a feasible preview is available to start an in-frame solve.
    pub fn can_solve_drag_in_frame(&self) -> bool {
        self.cached.is_some()
    }

    /// Build and validate a uniquely driven sketch without numerical search.
    pub fn try_solve_direct_drag(&mut self, sketch: &Sketch) -> Option<Arc<SolveReport>> {
        if !small_drag_sketch(sketch) {
            return None;
        }
        let mut parameters: Vec<_> = drag_targets(sketch).into_iter().collect::<Option<_>>()?;
        let vertices = planar::coincident_vertices(sketch);
        if contradiction(sketch, &vertices).is_some() {
            return None;
        }
        let graph = Graph::new(sketch, &vertices);
        for value in &mut parameters[..sketch.arc_offset(0)] {
            *value /= graph.scale;
        }
        let mut geometry = graph.geometry(&parameters, &[], None);
        let mut evaluated = Vec::new();
        let max_residual = graph.checked_geometry(&geometry, &mut evaluated)?.hard_max;
        let mut mobility = SketchMobility::default();
        let (equality_rank, mut diagnostics) = rank(&graph, &evaluated, Some(&mut mobility), true);
        if equality_rank != parameters.len() {
            return None;
        }
        diagnostics.extend(graph.refresh_derived(&mut geometry));
        let report = Arc::new(SolveReport {
            status: SolveStatus::Solved,
            degrees_of_freedom: Some(0),
            max_residual: Some(max_residual),
            diagnostics,
            geometry: Some(geometry),
            alternatives: Vec::new(),
        });
        self.mobility = mobility;
        self.rank = RankCache::default();
        self.cached = Some((sketch.clone(), Arc::clone(&report)));
        self.failed = None;
        self.current_feasible = true;
        Some(report)
    }

    /// Follow a retained solution through a small edit, with bounded search.
    /// The result is drawing geometry. A normal solve supplies the committed
    /// report, diagnostics, and alternative branches.
    pub fn try_refine_drag(
        &self,
        sketch: &Sketch,
        hint: &Geometry,
        point: usize,
        cancelled: impl Fn() -> bool,
    ) -> Option<Geometry> {
        let (previous, _) = self.cached.as_ref()?;
        if cancelled()
            || previous.grid != sketch.grid
            || point >= sketch.points.len()
            || !same_geometry_layout(previous, sketch)
            || !same_entity_slots(previous, sketch)
        {
            return None;
        }
        let vertices = planar::coincident_vertices(sketch);
        if contradiction(sketch, &vertices).is_some() || cancelled() {
            return None;
        }
        let graph = Graph::new(sketch, &vertices);
        let sites = lattice::RetainedSites::new(sketch, &vertices);
        let affected = incremental::drag_component(&graph, point_pair(2 * point), &sites);
        let mut previous_world = Vec::new();
        write_parameters(hint, 1.0, &mut previous_world);
        if previous_world.len() != affected.len() || cancelled() {
            return None;
        }
        let linear = sketch.arc_offset(0);
        let normalized = |index, value| {
            if index < linear {
                value / graph.scale
            } else {
                value
            }
        };
        let mut initial = Vec::with_capacity(affected.len());
        let mut known = Vec::with_capacity(affected.len());
        let mut world = Vec::with_capacity(affected.len());
        for (index, target) in drag_targets(sketch).into_iter().enumerate() {
            let previous = previous_world[index];
            let dirty = affected[index];
            let driven = dirty.then_some(target).flatten();
            initial.push(normalized(index, driven.unwrap_or(previous)));
            known.push(!dirty || driven.is_some());
            world.push((!dirty).then_some(previous));
        }
        planar::curves::seed_spline_points(sketch, &mut initial, &mut known, &affected);
        seed_drag_midpoints(sketch, &mut initial, &mut known);
        let parameters = refine_drag_values(&graph, initial, &known, &cancelled)?;
        let make_geometry = |parameters: &[f64], world: &[Option<f64>]| {
            if cancelled() {
                return None;
            }
            let geometry =
                graph.geometry_for_scope(parameters, &[], Some((hint, world)), Some(&affected));
            graph.checked_geometry(&geometry, &mut Vec::new())?;
            Some(geometry)
        };
        let mut geometry = if let Some(search) = sites.search(sketch, &affected) {
            let nearest = search.nearest_pins(&graph, &parameters)?;
            let mut pinned = known.clone();
            let mut site_columns = vec![false; known.len()];
            for &(offset, _) in &nearest {
                pinned[offset..offset + 2].fill(true);
                site_columns[offset..offset + 2].fill(true);
            }
            let fixed_edges: Vec<_> = graph
                .edges
                .iter()
                .filter(|edge| {
                    !edge.constraint.soft
                        && edge.parameters.iter().all(|&i| pinned[i])
                        && edge.parameters.iter().any(|&i| site_columns[i])
                })
                .collect();
            let attempt = |pins: &[(usize, Position)]| {
                if cancelled() {
                    return None;
                }
                let mut initial = parameters.clone();
                let mut exact = world.clone();
                for &(offset, target) in pins {
                    for (index, value) in [(offset, target.x), (offset + 1, target.y)] {
                        exact[index] = Some(value);
                        initial[index] = value / graph.scale;
                    }
                }
                if violates_fixed_edge(&graph, &fixed_edges, &initial) {
                    return None;
                }
                let solved = refine_drag_values(&graph, initial, &pinned, &cancelled)?;
                make_geometry(&solved, &exact)
            };
            attempt(&nearest).or_else(|| {
                if cancelled() {
                    return None;
                }
                search
                    .drag_proposals(&graph, &parameters, &known)
                    .iter()
                    .find_map(|assignment| {
                        let pins: Vec<_> = search.pins(sketch, assignment).collect();
                        (pins != nearest).then(|| attempt(&pins)).flatten()
                    })
            })?
        } else {
            make_geometry(&parameters, &world)?
        };
        graph.refresh_derived(&mut geometry);
        (!cancelled()).then_some(geometry)
    }

    /// Attach local point mobility from the latest completed preview solve.
    pub fn populate_source_mobility(&self, map: &mut SourceMap) {
        if self.current_feasible {
            map.mobility.clone_from(&self.mobility);
        } else {
            map.mobility = SketchMobility::default();
        }
    }
}

// A midpoint between known coordinates is itself directly driven.
fn seed_drag_midpoints(sketch: &Sketch, values: &mut [f64], known: &mut [bool]) {
    use planar::PointRef;
    for row in sketch.active_constraints().filter(|row| !row.soft) {
        let (point, a, b) = match row.relation {
            Relation::Midpoint(circle, a, b) => (
                PointRef::Center(circle),
                PointRef::Point(a),
                PointRef::Point(b),
            ),
            Relation::Planar(Planar::Midpoint(point, a, b)) => (point, a, b),
            _ => continue,
        };
        let Some(offset) = point.offset(sketch) else {
            continue;
        };
        for axis in 0..2 {
            if known[offset + axis] {
                continue;
            }
            let coordinate = |point: PointRef| match point.offset(sketch) {
                Some(index) => known[index + axis].then_some(values[index + axis]),
                None => Some(0.0),
            };
            if let Some((a, b)) = coordinate(a).zip(coordinate(b)) {
                values[offset + axis] = a.midpoint(b);
                known[offset + axis] = true;
            }
        }
    }
}

fn refine_drag_values(
    graph: &Graph<'_>,
    mut initial: Vec<f64>,
    known: &[bool],
    cancelled: &impl Fn() -> bool,
) -> Option<Vec<f64>> {
    let active = ActiveColumns::new(initial.len(), (0..initial.len()).filter(|&i| !known[i]));
    if active.parameters.len() > 20 || cancelled() {
        return None;
    }
    if active.parameters.is_empty() {
        return Some(initial);
    }
    let scoped = Graph {
        sketch: graph.sketch,
        point_vertices: graph.point_vertices,
        scale: graph.scale,
        edges: graph
            .edges
            .iter()
            .filter(|edge| edge.parameters.iter().any(|&i| active.contains(i)))
            .cloned()
            .collect(),
    };
    let mut workspace = SolverWorkspace {
        active: Some(active),
        ..Default::default()
    };
    if scoped.edges.iter().any(|edge| edge.constraint.soft) {
        initial = workspace.improve(&scoped, initial, 0.02, 8, cancelled)?;
    }
    workspace.improve(&scoped, initial, 0.0, 10, cancelled)
}

fn drag_targets(sketch: &Sketch) -> Vec<Option<f64>> {
    let mut driven = vec![None; sketch.parameter_count()];
    for constraint in sketch.active_constraints().filter(|row| !row.soft) {
        match constraint.relation {
            Relation::Planar(Planar::Sweep(arc, angle)) => {
                driven[sketch.arc_offset(arc)] = Some(angle.to_radians());
            }
            Relation::Planar(Planar::CurveSweep(curve, angle)) => {
                if let Some(slot) = sketch.curves[curve].definition.sweep_slot() {
                    driven[sketch.curve_sweep_offset(slot)] = Some(angle.to_radians());
                }
            }
            Relation::Planar(Planar::CoordinateDifference(axis, first, second, value)) => {
                use planar::{Axis, PointRef};
                let target = match (first, second) {
                    (PointRef::Origin, other) => other.offset(sketch).map(|i| (i, value)),
                    (other, PointRef::Origin) => other.offset(sketch).map(|i| (i, -value)),
                    _ => None,
                };
                if let Some((offset, value)) = target {
                    driven[offset + usize::from(axis == Axis::Y)] = Some(value);
                }
            }
            _ => {}
        }
        for (circle, radius) in constraint.relation.radius_locks() {
            driven[sketch.circle_offset(circle) + 2] = Some(radius);
        }
        for (point, target) in constraint.relation.point_locks() {
            if let Some(offset) = point.offset(sketch) {
                driven[offset] = Some(target.x);
                driven[offset + 1] = Some(target.y);
            }
        }
    }
    driven
}

fn small_drag_sketch(sketch: &Sketch) -> bool {
    use crate::curve_geometry::CurveDefinition;
    // Bound the work done on the UI thread. Trimmed rational splines can
    // search for stationary points even during validation.
    sketch.parameter_count() <= 48
        && sketch.lines.len() <= 16
        && sketch.constraints.len() <= 32
        && sketch.references.len() <= 8
        && sketch.hatch_annotations.len() <= 4
        && sketch.circles.len() + sketch.arcs.len() + sketch.curves.len() <= 6
        && !sketch.has_grid_constraints()
        && sketch.curves.iter().all(|curve| match &curve.definition {
            CurveDefinition::Spline {
                controls, degree, ..
            } => controls.len() <= 6 && *degree <= 3,
            CurveDefinition::SplineTrim { .. } => false,
            _ => true,
        })
}

fn reuse_report(
    report: &Arc<SolveReport>,
    previous: &Sketch,
    sketch: &Sketch,
) -> Option<Arc<SolveReport>> {
    if previous.grid != sketch.grid && sketch.has_grid_constraints() {
        return None;
    }
    if same_solve_inputs(previous, sketch) {
        if same_render_settings(previous, sketch) {
            return Some(Arc::clone(report));
        }
        let mut refreshed = (**report).clone();
        refresh_presentation(&mut refreshed, previous, sketch, false, false);
        return Some(Arc::new(refreshed));
    }
    if !same_parameter_layout(previous, sketch) || !same_entity_slots(previous, sketch) {
        return None;
    }
    let labels_changed = !same_entity_metadata(previous, sketch);
    if previous
        .constraints
        .iter()
        .zip(&sketch.constraints)
        .any(|(old, new)| {
            old.disabled != new.disabled || old.soft != new.soft || old.relation != new.relation
        })
    {
        return reuse_independent_radii(report, previous, sketch, labels_changed).map(Arc::new);
    }
    if !labels_changed
        && same_render_settings(previous, sketch)
        && report.status != SolveStatus::Inconsistent
        && !report.diagnostics.iter().any(has_solver_line)
    {
        return Some(Arc::clone(report));
    }
    refresh_metadata((**report).clone(), previous, sketch, labels_changed, false).map(Arc::new)
}

fn same_solve_inputs(a: &Sketch, b: &Sketch) -> bool {
    // Exact match lets presentation-only edits bypass metadata reconciliation.
    a.name == b.name
        && a.units == b.units
        && a.points == b.points
        && a.lines == b.lines
        && a.circles == b.circles
        && a.arcs == b.arcs
        && a.curves == b.curves
        && a.constraints == b.constraints
}

fn same_render_settings(a: &Sketch, b: &Sketch) -> bool {
    a.grid == b.grid
        && a.render == b.render
        && a.dimension_annotations == b.dimension_annotations
        && a.drafting_annotations == b.drafting_annotations
        && a.hatch_annotations == b.hatch_annotations
        && a.references == b.references
}

fn same_entity_metadata(a: &Sketch, b: &Sketch) -> bool {
    a.name == b.name
        && a.points == b.points
        && a.circles == b.circles
        && a.lines == b.lines
        && a.arcs
            .iter()
            .zip(&b.arcs)
            .all(|(a, b)| a.declaration == b.declaration && a.style == b.style)
        && a.curves
            .iter()
            .zip(&b.curves)
            .all(|(a, b)| a.declaration == b.declaration)
}

fn same_parameter_layout(a: &Sketch, b: &Sketch) -> bool {
    same_geometry_layout(a, b) && a.constraints.len() == b.constraints.len()
}

fn same_geometry_layout(a: &Sketch, b: &Sketch) -> bool {
    // Geometry indices must retain their roles. Check relation inputs separately.
    same_entity_counts(a, b)
        && a.curves
            .iter()
            .zip(&b.curves)
            .all(|(a, b)| a.definition.same_geometry_inputs(&b.definition))
        && a.lines
            .iter()
            .zip(&b.lines)
            .all(|(a, b)| (a.start, a.end) == (b.start, b.end))
        && a.arcs
            .iter()
            .zip(&b.arcs)
            .all(|(a, b)| (a.start, a.end, a.center) == (b.start, b.end, b.center))
}

fn same_entity_counts(a: &Sketch, b: &Sketch) -> bool {
    a.units == b.units
        && a.points.len() == b.points.len()
        && a.circles.len() == b.circles.len()
        && a.lines.len() == b.lines.len()
        && a.arcs.len() == b.arcs.len()
        && a.curves.len() == b.curves.len()
}

fn entity_names(sketch: &Sketch) -> impl Iterator<Item = (&str, SourceEntity)> {
    sketch
        .points
        .iter()
        .enumerate()
        .map(|(index, point)| (point.name.as_str(), SourceEntity::Point(index)))
        .chain(
            sketch
                .circles
                .iter()
                .enumerate()
                .map(|(index, circle)| (circle.name.as_str(), SourceEntity::Circle(index))),
        )
        .chain(
            sketch
                .lines
                .iter()
                .enumerate()
                .map(|(index, line)| (line.declaration.name.as_str(), SourceEntity::Line(index))),
        )
        .chain(
            sketch
                .arcs
                .iter()
                .enumerate()
                .map(|(index, arc)| (arc.declaration.name.as_str(), SourceEntity::Arc(index))),
        )
        .chain(
            sketch.curves.iter().enumerate().map(|(index, curve)| {
                (curve.declaration.name.as_str(), SourceEntity::Curve(index))
            }),
        )
}

fn same_entity_slots(a: &Sketch, b: &Sketch) -> bool {
    fn unchanged_prefix<T>(a: &[T], b: &[T], name: impl Fn(&T) -> &str) -> bool {
        a.len() == b.len() || a.iter().zip(b).all(|(a, b)| name(a) == name(b))
    }
    if !unchanged_prefix(&a.points, &b.points, |point| &point.name)
        || !unchanged_prefix(&a.circles, &b.circles, |circle| &circle.name)
        || !unchanged_prefix(&a.lines, &b.lines, |line| &line.declaration.name)
        || !unchanged_prefix(&a.arcs, &b.arcs, |arc| &arc.declaration.name)
        || !unchanged_prefix(&a.curves, &b.curves, |curve| &curve.declaration.name)
    {
        return false;
    }
    if entity_names(a).eq(entity_names(b)) {
        return true;
    }
    let old_slots: HashMap<_, _> = entity_names(a).collect();
    entity_names(b).all(|(name, slot)| old_slots.get(name).is_none_or(|&old| old == slot))
}

fn reuse_independent_radii(
    report: &SolveReport,
    previous: &Sketch,
    sketch: &Sketch,
    labels_changed: bool,
) -> Option<SolveReport> {
    if !report.status.is_feasible() {
        return None;
    }
    let mut radii = SmallVec::<[(usize, f64); 2]>::new();
    for (old, new) in previous.constraints.iter().zip(&sketch.constraints) {
        if old.disabled != new.disabled {
            return None;
        }
        if old.disabled || old.soft == new.soft && old.relation == new.relation {
            continue;
        }
        match (&old.relation, &new.relation) {
            (Relation::Diameter(circle, _), Relation::Diameter(updated, diameter))
                if !old.soft && !new.soft && circle == updated =>
            {
                radii.push((*circle, diameter / 2.0));
            }
            _ => return None,
        }
    }

    // Diameter targets do not change coincidence. Both revisions can use these vertices.
    let vertices = planar::coincident_vertices(sketch);
    let previous_scale = Graph::normalization_scale(previous, &vertices);
    let graph = Graph::new(sketch, &vertices);
    if graph.scale != previous_scale {
        return None;
    }
    for &(circle, _) in &radii {
        let parameter = sketch.circle_offset(circle) + 2;
        // Include soft constraints and all intrinsic relations. The changed
        // scalar must occur only in its own hard diameter row.
        let mut uses = graph
            .edges
            .iter()
            .filter(|edge| edge.parameters.contains(&parameter));
        uses.next()?;
        if uses.next().is_some() {
            return None;
        }
    }

    let mut updated = report.clone();
    let mut primary_residual = None;
    let mut parameters = Vec::with_capacity(sketch.parameter_count());
    for geometry in updated.geometry.iter_mut().chain(&mut updated.alternatives) {
        for &(circle, radius) in &radii {
            geometry.circles[circle].radius = radius;
        }
        crate::references::refresh(geometry, sketch);
        let residual = graph.checked_geometry(geometry, &mut parameters)?.hard_max;
        // An independent affine radius row keeps its rank and leaves the
        // other dimensions and preference costs unchanged on every branch.
        primary_residual.get_or_insert(residual);
    }
    updated.max_residual = Some(primary_residual?);
    let boundaries_changed = radii
        .iter()
        .any(|(circle, _)| !sketch.circles[*circle].construction);
    refresh_metadata(
        updated,
        previous,
        sketch,
        labels_changed,
        boundaries_changed,
    )
}

fn refresh_metadata(
    mut report: SolveReport,
    previous: &Sketch,
    sketch: &Sketch,
    labels_changed: bool,
    boundaries_changed: bool,
) -> Option<SolveReport> {
    if report.status == SolveStatus::Inconsistent {
        // A contradiction can mention a second statement or a declaration name.
        // Run the same direct checks to regenerate it without numerical search.
        report.diagnostics = vec![contradiction(sketch, &planar::coincident_vertices(sketch))?];
        return Some(report);
    }
    if report.diagnostics.iter().any(has_solver_line) {
        let mut lines = HashMap::new();
        for (old, new) in previous
            .constraints
            .iter()
            .zip(&sketch.constraints)
            .map(|(old, new)| (old.line, new.line))
            .chain(
                previous
                    .arcs
                    .iter()
                    .zip(&sketch.arcs)
                    .map(|(old, new)| (old.source_line, new.source_line)),
            )
            .chain(
                previous
                    .curves
                    .iter()
                    .zip(&sketch.curves)
                    .map(|(old, new)| (old.source_line, new.source_line)),
            )
        {
            // One intersection row can become two explicit incidence rows.
            // Rebuild diagnostics when one old location now has two destinations.
            if lines
                .insert(old, new)
                .is_some_and(|previous| previous != new)
            {
                return None;
            }
        }
        for diagnostic in report
            .diagnostics
            .iter_mut()
            .filter(|item| has_solver_line(item))
        {
            diagnostic.line = Some(*lines.get(&diagnostic.line?)?);
        }
    }
    refresh_presentation(
        &mut report,
        previous,
        sketch,
        labels_changed,
        boundaries_changed,
    );
    Some(report)
}

fn has_solver_line(diagnostic: &Diagnostic) -> bool {
    matches!(
        diagnostic.code,
        "redundant"
            | "locally_dependent"
            | "branch_selection"
            | "residual"
            | "grid_search"
            | "extension_hit"
            | "ambiguous_trim"
    ) && diagnostic.line.is_some()
}

fn refresh_presentation(
    report: &mut SolveReport,
    previous: &Sketch,
    sketch: &Sketch,
    labels_changed: bool,
    boundaries_changed: bool,
) {
    let topology_changed = boundaries_changed
        || labels_changed
            && (previous
                .lines
                .iter()
                .zip(&sketch.lines)
                .any(|(a, b)| a.declaration.construction != b.declaration.construction)
                || previous
                    .arcs
                    .iter()
                    .zip(&sketch.arcs)
                    .any(|(a, b)| a.declaration.construction != b.declaration.construction)
                || previous
                    .curves
                    .iter()
                    .zip(&sketch.curves)
                    .any(|(a, b)| a.declaration.construction != b.declaration.construction)
                || previous
                    .circles
                    .iter()
                    .zip(&sketch.circles)
                    .any(|(a, b)| a.construction != b.construction));
    let profile_names_changed = labels_changed && !entity_names(previous).eq(entity_names(sketch));
    let refresh_profile_diagnostics = topology_changed
        || profile_names_changed
            && report
                .diagnostics
                .iter()
                .any(topology::is_profile_diagnostic);
    let hatches_changed =
        topology_changed || previous.hatch_annotations != sketch.hatch_annotations;
    let dimensions_changed = previous.dimension_annotations != sketch.dimension_annotations;
    let drafting_changed = previous.drafting_annotations != sketch.drafting_annotations;
    let refresh = |geometry: &mut Geometry| {
        if labels_changed {
            refresh_labels(geometry, sketch);
        }
        geometry.render = sketch.render;
        geometry.grid = sketch.grid;
        if dimensions_changed {
            geometry
                .dimension_annotations
                .clone_from(&sketch.dimension_annotations);
        }
        if drafting_changed {
            geometry
                .drafting_annotations
                .clone_from(&sketch.drafting_annotations);
        }
    };
    let Some(primary) = &mut report.geometry else {
        return;
    };
    let mut profile_diagnostics = None;
    for (branch, geometry) in std::iter::once(&mut *primary)
        .chain(&mut report.alternatives)
        .enumerate()
    {
        refresh(geometry);
        if topology_changed || branch == 0 && refresh_profile_diagnostics {
            let diagnostics = topology::refresh_profiles(geometry);
            if branch == 0 {
                profile_diagnostics = Some(diagnostics);
            }
        }
        if hatches_changed {
            topology::hatching::refresh(geometry, &sketch.hatch_annotations);
        }
        if previous.references != sketch.references || topology_changed || boundaries_changed {
            crate::references::refresh(geometry, sketch);
        }
    }
    if let Some(profiles) = profile_diagnostics {
        report
            .diagnostics
            .retain(|diagnostic| !topology::is_profile_diagnostic(diagnostic));
        replace_render_diagnostics(
            &mut report.diagnostics,
            profiles,
            &primary.hatch_diagnostics,
        );
    } else if hatches_changed {
        replace_render_diagnostics(
            &mut report.diagnostics,
            Vec::new(),
            &primary.hatch_diagnostics,
        );
    }
}

fn replace_render_diagnostics(
    diagnostics: &mut Vec<Diagnostic>,
    profiles: Vec<Diagnostic>,
    hatches: &[Diagnostic],
) {
    let remaining_dof = if diagnostics
        .last()
        .is_some_and(|item| item.code == "underdetermined")
    {
        diagnostics.pop()
    } else {
        None
    };
    diagnostics.retain(|item| !topology::hatching::is_hatch_diagnostic(item));
    diagnostics.extend(profiles);
    diagnostics.extend_from_slice(hatches);
    diagnostics.extend(remaining_dof);
}

fn refresh_labels(geometry: &mut Geometry, sketch: &Sketch) {
    geometry.name.clone_from(&sketch.name);
    for (solved, declared) in geometry.points.iter_mut().zip(&sketch.points) {
        solved.name.clone_from(&declared.name);
        solved.construction = declared.construction;
    }
    for (solved, declared) in geometry.circles.iter_mut().zip(&sketch.circles) {
        solved.name.clone_from(&declared.name);
        solved.construction = declared.construction;
    }
    for (solved, declared) in geometry.lines.iter_mut().zip(&sketch.lines) {
        solved.name.clone_from(&declared.declaration.name);
        solved.construction = declared.declaration.construction;
        solved.style = declared.style;
    }
    for (solved, declared) in geometry.arcs.iter_mut().zip(&sketch.arcs) {
        solved.name.clone_from(&declared.declaration.name);
        solved.construction = declared.declaration.construction;
        solved.style = declared.style;
    }
    for (solved, declared) in geometry.curves.iter_mut().zip(&sketch.curves) {
        solved.name.clone_from(&declared.declaration.name);
        solved.construction = declared.declaration.construction;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimmed_grid_drag_retries_a_joint_site_when_the_nearest_row_fails() {
        let source = include_str!("../../tests/fixtures/drag/trimmed_grid_retry.geom");
        // An explicit valid starting assignment avoids the full lattice
        // search on every test run. The edited sketch leaves both sites free.
        let pinned = |source: &str| {
            source
                .replace("Gate.x = 0", "Gate = (0, 2)")
                .replace("Mate.x = 1", "Mate = (1, 2)")
        };
        let prior = parse(&pinned(source)).unwrap();
        let mut preview = PreviewSolver::default();
        let report = preview.solve(prior.clone());
        let original = report.geometry.as_ref().unwrap();
        let point = original
            .points
            .iter()
            .position(|point| point.name == "B")
            .unwrap();
        let edited = source.replace("B.y = 5.6", "B.y = 5.95");
        let revised = parse(&edited).unwrap();
        let moved = preview
            .try_refine_drag(&revised, original, point, || false)
            .unwrap();

        let find = |geometry: &Geometry, name: &str| {
            geometry
                .points
                .iter()
                .find(|point| point.name == name)
                .unwrap()
                .position
        };
        let lower = find(&moved, "M0").y + 0.01;
        let nearest = moved
            .grid
            .unwrap()
            .nearest(Position::new(0.0, lower), [false, true])
            .unwrap();
        assert_eq!(nearest.y, 1.5);
        assert!(nearest.y < lower);
        assert_eq!(find(&moved, "Gate"), Position::new(0.0, 2.0));
        assert_eq!(find(&moved, "Mate"), Position::new(1.0, 2.0));
        assert!(lattice::matches_grid(&revised, &moved));

        let fresh = solve(&parse(&pinned(&edited)).unwrap()).geometry.unwrap();
        assert_eq!(moved.profiles.len(), 5);
        for (old, new) in original.curves[2..].iter().zip(&moved.curves[2..]) {
            assert_eq!(old.shape, new.shape);
        }
        let actual = crate::hatch_strokes(&moved, 0.0);
        let expected = crate::hatch_strokes(&fresh, 0.0);
        assert_eq!(actual.len(), expected.len());
        for (actual, expected) in actual.iter().flatten().zip(expected.iter().flatten()) {
            assert!(actual.minus(*expected).norm() < 1e-6);
        }
        let impossible = parse(&edited.replace("Gate.x = 0", "Gate = (0, 1.5)")).unwrap();
        assert!(
            preview
                .try_refine_drag(&impossible, original, point, || false)
                .is_none()
        );
        assert!(Arc::ptr_eq(&preview.solve(prior), &report));
    }

    #[rstest::rstest]
    #[case(GridShape::Square, 5.0, 0.0)]
    #[case(GridShape::Triangular, 4.330127018922193, 0.0)]
    #[case(GridShape::Hexagonal, 4.330127018922193, 0.5)]
    fn lattice_drag_finds_new_sites_and_retains_the_other_frames(
        #[case] shape: GridShape,
        #[case] height: f64,
        #[case] x_offset: f64,
    ) {
        let mut source = include_str!("../../tests/fixtures/drag/grid_frames.geom")
            .replace("square", shape.spelling())
            .replace(
                ".y = 5
",
                &format!(
                    ".y = {height}
"
                ),
            );
        for (point, x) in [("B", 10), ("B1", 40), ("B2", 70), ("B3", 100), ("B4", 130)] {
            source = source.replace(
                &format!(
                    "{point}.x = {x}
"
                ),
                &format!(
                    "{point}.x = {}
",
                    f64::from(x) + x_offset
                ),
            );
        }
        let previous = parse(&source).unwrap();
        let mut preview = PreviewSolver::default();
        let report = preview.solve(previous.clone());
        let original = report.geometry.as_ref().unwrap();
        let from = format!(
            "B.x = {}
",
            10.0 + x_offset
        );
        let revised = parse(&source.replace(
            &from,
            "B.x = 12
",
        ))
        .unwrap();
        let moved = preview
            .try_refine_drag(&revised, original, 1, || false)
            .unwrap();
        let fresh = solve(&revised);
        assert_eq!(fresh.status, SolveStatus::Solved, "{:?}", fresh.diagnostics);
        let expected = fresh.geometry.unwrap();
        assert_eq!(moved.points[1].position, expected.points[1].position);
        assert_eq!(moved.points[2].position, expected.points[2].position);
        assert!(lattice::matches_grid(&revised, &moved));
        assert_eq!(moved.profiles.len(), expected.profiles.len());
        for (old, new) in original.points[4..].iter().zip(&moved.points[4..]) {
            assert_eq!(old.position, new.position);
        }
        let actual_hatches = crate::hatch_strokes(&moved, 0.0);
        let expected_hatches = crate::hatch_strokes(&expected, 0.0);
        assert_eq!(actual_hatches.len(), expected_hatches.len());
        for (a, b) in actual_hatches
            .iter()
            .flatten()
            .zip(expected_hatches.iter().flatten())
        {
            assert!(a.minus(*b).norm() < 1e-6);
        }
        let off_grid = parse(&source.replace(
            &from,
            "B.x = 12.125
",
        ))
        .unwrap();
        assert!(
            preview
                .try_refine_drag(&off_grid, original, 1, || false)
                .is_none()
        );
        assert!(Arc::ptr_eq(&preview.solve(previous), &report));
    }

    #[test]
    fn trimmed_spline_drag_retains_other_panels_and_matches_a_fresh_solve() {
        let source = include_str!("../../tests/fixtures/drag/trimmed_panels.geom");
        let mut preview = PreviewSolver::default();
        let preceding = preview.solve(parse(source).unwrap());
        let original = preceding.geometry.as_ref().unwrap();
        let source = source.replace("B = (-1, 4)", "B = (-1, 4.8)");
        let revised = parse(&source).unwrap();
        let point = original
            .points
            .iter()
            .position(|item| item.name == "B")
            .unwrap();
        let moved = preview
            .try_refine_drag(&revised, original, point, || false)
            .unwrap();
        for (old, new) in original.points[7..].iter().zip(&moved.points[7..]) {
            assert_eq!(old.position, new.position);
        }
        for (old, new) in original.curves[2..].iter().zip(&moved.curves[2..]) {
            assert_eq!(old.shape, new.shape);
        }
        let fresh = solve(&revised).geometry.unwrap();
        assert_eq!(moved.profiles.len(), 5);
        assert_eq!(moved.profiles.len(), fresh.profiles.len());
        for (old, new) in moved.curves.iter().zip(&fresh.curves) {
            for t in [0.0, 0.3, 1.0] {
                assert!(old.point_at(t).minus(new.point_at(t)).norm() < 1e-6);
            }
        }
        let actual = crate::hatch_strokes(&moved, 0.0);
        let expected = crate::hatch_strokes(&fresh, 0.0);
        assert_eq!(actual.len(), expected.len());
        for (a, b) in actual.iter().flatten().zip(expected.iter().flatten()) {
            assert!(a.minus(*b).norm() < 1e-6);
        }
    }

    #[rstest::rstest]
    #[case(include_str!("../../tests/fixtures/drag/coupled_lines.geom"), "B = (4, 0)", "B = (4, 0.5)")]
    #[case(include_str!("../../tests/fixtures/drag/coupled_arc.geom"), "B.y = -2", "B.y = -1.5")]
    #[case(include_str!("../../tests/fixtures/drag/coupled_mixed.geom"), "B = (1, 4.3)", "B = (1, 4.8)")]
    fn continued_drag_matches_fresh_geometry_without_publishing_a_report(
        #[case] source: &str,
        #[case] original: &str,
        #[case] moved: &str,
    ) {
        let mut preview = PreviewSolver::default();
        let sketch = parse(source).unwrap();
        let prior = preview.solve(sketch.clone());
        let hint = prior.geometry.as_ref().unwrap();
        let revised = parse(&source.replace(original, moved)).unwrap();
        assert!(preview.try_solve_direct_drag(&revised).is_none());
        let point = hint
            .points
            .iter()
            .position(|point| point.name == "B")
            .unwrap();
        assert!(
            preview
                .try_refine_drag(&revised, hint, point, || true)
                .is_none()
        );
        let actual = preview
            .try_refine_drag(&revised, hint, point, || false)
            .unwrap();
        let fresh = solve(&revised);
        assert_eq!(fresh.status, SolveStatus::Solved, "{:?}", fresh.diagnostics);
        let expected = fresh.geometry.as_ref().unwrap();
        for (a, b) in actual.points.iter().zip(&expected.points) {
            assert!(a.position.minus(b.position).norm() < 1e-7, "{a:?} {b:?}");
        }
        for (a, b) in actual.arcs.iter().zip(&expected.arcs) {
            assert!((a.sweep - b.sweep).abs() < 1e-7);
            assert!((a.radius - b.radius).abs() < 1e-7);
        }
        assert_eq!(actual.profiles.len(), 1);
        assert_eq!(actual.profiles.len(), expected.profiles.len());
        let strokes = crate::hatch_strokes(&actual, 0.0);
        let expected_strokes = crate::hatch_strokes(expected, 0.0);
        assert_eq!(strokes.len(), expected_strokes.len());
        for (a, b) in strokes
            .iter()
            .flatten()
            .zip(expected_strokes.iter().flatten())
        {
            assert!(a.minus(*b).norm() < 1e-7);
        }
        assert!(Arc::ptr_eq(&preview.solve(sketch), &prior));
    }

    #[rstest::rstest]
    #[case(
        "sketch line_drag
    point A, B
    line Edge = A -- B
    constrain
        A = origin
        B.x = 4
        B.y = 2"
    )]
    #[case(
        "sketch arc_drag
    point L, R, O, B
    arc Cap = L -- R around O
    line Left = B -- L
    line Right = R -- B
    constrain
        L = (-3, 0)
        R = (3, 0)
        O = origin
        B = (0, 2)
        Cap.sweep = -180
    render
        hatch Cap spacing 0.25"
    )]
    #[case(
        "sketch spline_drag
    point A, B, C, D
    spline Edge = controls A, B, C, D
    line Chord = D -- A
    constrain
        A = origin
        B = (1, 2)
        C = (3, 2)
        D = (4, 0)
    render
        hatch Edge spacing 0.25"
    )]
    fn direct_drag_checks_each_geometry_family_against_a_fresh_solve(#[case] source: &str) {
        let mut preview = PreviewSolver::default();
        let sketch = parse(source).unwrap();
        let fresh = solve(&sketch);
        preview.solve(sketch.clone());
        let direct = preview.try_solve_direct_drag(&sketch).unwrap();
        assert_eq!(direct.status, fresh.status);
        assert_eq!(direct.degrees_of_freedom, fresh.degrees_of_freedom);
        assert!(direct.alternatives.is_empty());
        let actual = direct.geometry.as_ref().unwrap();
        let expected = fresh.geometry.as_ref().unwrap();
        assert_eq!(actual.profiles.len(), expected.profiles.len());
        let actual_hatch = crate::hatch_strokes(actual, 0.0);
        let expected_hatch = crate::hatch_strokes(expected, 0.0);
        assert_eq!(actual_hatch.len(), expected_hatch.len());
        for (a, b) in actual_hatch
            .iter()
            .flatten()
            .zip(expected_hatch.iter().flatten())
        {
            assert!(a.minus(*b).norm() < 1e-8);
        }
    }

    #[test]
    fn direct_ellipse_drag_matches_fresh_geometry_and_declines_unproven_drafts() {
        let source = include_str!("../../examples/elliptic-trim.geom");
        let mut preview = PreviewSolver::default();
        preview.solve(parse(source).unwrap());
        assert!(preview.can_solve_drag_in_frame());
        let edited = source.replace("B = (0, 2)", "B = (0, 2.8)");
        let sketch = parse(&edited).unwrap();
        let report = preview.try_solve_direct_drag(&sketch).unwrap();
        let fresh = solve(&sketch);
        assert_eq!(report.status, fresh.status);
        assert_eq!(report.degrees_of_freedom, fresh.degrees_of_freedom);
        assert!(report.alternatives.is_empty());
        let (actual, expected) = (
            report.geometry.as_ref().unwrap(),
            fresh.geometry.as_ref().unwrap(),
        );
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert!(
                actual.curves[1]
                    .point_at(t)
                    .minus(expected.curves[1].point_at(t))
                    .norm()
                    < 1e-8
            );
        }
        let actual_hatch = crate::hatch_strokes(actual, 0.0);
        let expected_hatch = crate::hatch_strokes(expected, 0.0);
        assert_eq!(actual_hatch.len(), expected_hatch.len());
        for (a, b) in actual_hatch
            .iter()
            .flatten()
            .zip(expected_hatch.iter().flatten())
        {
            assert!(a.minus(*b).norm() < 1e-8);
        }
        for draft in [
            edited.replace("B = (0, 2.8)", "B = (0, 5)"),
            edited.replace(
                "        Rim.sweep = -90
",
                "",
            ),
        ] {
            assert!(
                preview
                    .try_solve_direct_drag(&parse(&draft).unwrap())
                    .is_none()
            );
            assert!(Arc::ptr_eq(&preview.solve(sketch.clone()), &report));
        }
    }
}
