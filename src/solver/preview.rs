use super::*;
use std::collections::HashMap;

/// Keeps the last solved document so presentation edits can reuse its geometry.
#[derive(Default)]
pub struct PreviewSolver {
    cached: Option<(Sketch, Arc<SolveReport>)>,
    point_mobility: Vec<[bool; 2]>,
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
        if cancelled() {
            return None;
        }
        let reused = self
            .cached
            .as_ref()
            .and_then(|(previous, report)| reuse_report(report, previous, &sketch));
        let (report, new_mobility) = if let Some(report) = reused {
            (report, None)
        } else {
            let mut point_mobility = Vec::new();
            let report = Arc::new(solve_until(&sketch, &cancelled, Some(&mut point_mobility))?);
            (report, Some(point_mobility))
        };
        if cancelled() {
            return None;
        }
        if let Some(point_mobility) = new_mobility {
            self.point_mobility = point_mobility;
        }
        self.cached = Some((sketch, Arc::clone(&report)));
        Some(report)
    }

    /// Attach local point mobility from the latest completed preview solve.
    pub fn populate_source_mobility(&self, map: &mut SourceMap) {
        map.point_mobility.clone_from(&self.point_mobility);
    }
}

fn reuse_report(
    report: &Arc<SolveReport>,
    previous: &Sketch,
    sketch: &Sketch,
) -> Option<Arc<SolveReport>> {
    if same_solve_inputs(previous, sketch) {
        if same_render_settings(previous, sketch) {
            return Some(Arc::clone(report));
        }
        let mut refreshed = (**report).clone();
        refresh_presentation(&mut refreshed, previous, sketch, false);
        return Some(Arc::new(refreshed));
    }
    if !same_numeric_inputs(previous, sketch) || !same_entity_slots(previous, sketch) {
        return None;
    }
    let labels_changed = !same_entity_metadata(previous, sketch);
    if !labels_changed
        && same_render_settings(previous, sketch)
        && report.status != SolveStatus::Inconsistent
        && !report.diagnostics.iter().any(has_solver_line)
    {
        return Some(Arc::clone(report));
    }
    refresh_metadata(report, previous, sketch, labels_changed).map(Arc::new)
}

fn same_solve_inputs(a: &Sketch, b: &Sketch) -> bool {
    // Exact match lets presentation-only edits bypass metadata reconciliation.
    a.name == b.name
        && a.units == b.units
        && a.points == b.points
        && a.lines == b.lines
        && a.circles == b.circles
        && a.arcs == b.arcs
        && a.constraints == b.constraints
}

fn same_render_settings(a: &Sketch, b: &Sketch) -> bool {
    a.render == b.render
        && a.dimension_annotations == b.dimension_annotations
        && a.hatch_annotations == b.hatch_annotations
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
}

fn same_numeric_inputs(a: &Sketch, b: &Sketch) -> bool {
    // Operand indices and the order of residual rows and seed inputs must agree.
    a.units == b.units
        && a.points.len() == b.points.len()
        && a.circles.len() == b.circles.len()
        && a.lines.len() == b.lines.len()
        && a.lines
            .iter()
            .zip(&b.lines)
            .all(|(a, b)| (a.start, a.end) == (b.start, b.end))
        && a.arcs.len() == b.arcs.len()
        && a.arcs
            .iter()
            .zip(&b.arcs)
            .all(|(a, b)| (a.start, a.end, a.center) == (b.start, b.end, b.center))
        && a.constraints.len() == b.constraints.len()
        && a.constraints
            .iter()
            .zip(&b.constraints)
            .all(|(a, b)| a.soft == b.soft && a.relation == b.relation)
}

fn entity_names(sketch: &Sketch) -> impl Iterator<Item = (&str, usize)> {
    // Counts and entity-kind order are checked by same_numeric_inputs.
    sketch
        .points
        .iter()
        .chain(&sketch.circles)
        .chain(sketch.lines.iter().map(|line| &line.declaration))
        .chain(sketch.arcs.iter().map(|arc| &arc.declaration))
        .enumerate()
        .map(|(slot, declaration)| (declaration.name.as_str(), slot))
}

fn same_entity_slots(a: &Sketch, b: &Sketch) -> bool {
    if entity_names(a).eq(entity_names(b)) {
        return true;
    }
    let old_slots: HashMap<_, _> = entity_names(a).collect();
    entity_names(b).all(|(name, slot)| old_slots.get(name).is_none_or(|&old| old == slot))
}

fn refresh_metadata(
    report: &SolveReport,
    previous: &Sketch,
    sketch: &Sketch,
    labels_changed: bool,
) -> Option<SolveReport> {
    let mut report = report.clone();
    if report.status == SolveStatus::Inconsistent {
        // A contradiction can mention a second statement or a declaration name.
        // Run the same direct checks to regenerate it without numerical search.
        report.diagnostics = vec![contradiction(sketch, &planar::coincident_vertices(sketch))?];
        return Some(report);
    }
    if report.diagnostics.iter().any(has_solver_line) {
        let lines: HashMap<_, _> = previous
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
            .collect();
        for diagnostic in report
            .diagnostics
            .iter_mut()
            .filter(|item| has_solver_line(item))
        {
            diagnostic.line = Some(*lines.get(&diagnostic.line?)?);
        }
    }
    refresh_presentation(&mut report, previous, sketch, labels_changed);
    Some(report)
}

fn has_solver_line(diagnostic: &Diagnostic) -> bool {
    matches!(diagnostic.code, "redundant" | "residual") && diagnostic.line.is_some()
}

fn refresh_presentation(
    report: &mut SolveReport,
    previous: &Sketch,
    sketch: &Sketch,
    labels_changed: bool,
) {
    let topology_changed = labels_changed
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
    let refresh = |geometry: &mut Geometry| {
        if labels_changed {
            refresh_labels(geometry, sketch);
        }
        geometry.render = sketch.render;
        if previous.dimension_annotations != sketch.dimension_annotations {
            geometry
                .dimension_annotations
                .clone_from(&sketch.dimension_annotations);
        }
    };
    let Some(primary) = &mut report.geometry else {
        return;
    };
    refresh(primary);
    let profile_diagnostics = if refresh_profile_diagnostics {
        let (profiles, diagnostics) = refresh_profiles(primary);
        primary.profiles = profiles;
        Some(diagnostics)
    } else {
        None
    };
    for geometry in &mut report.alternatives {
        refresh(geometry);
        if topology_changed {
            geometry.profiles = refresh_profiles(geometry).0;
        }
    }
    if hatches_changed {
        for geometry in std::iter::once(&mut *primary).chain(&mut report.alternatives) {
            (geometry.hatch_regions, geometry.hatch_diagnostics) =
                topology::hatching::resolve(geometry, &sketch.hatch_annotations);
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

fn refresh_profiles(geometry: &Geometry) -> (Vec<Profile>, Vec<Diagnostic>) {
    let vertices = if geometry.point_vertices.is_empty() {
        Cow::Owned((0..geometry.points.len()).collect())
    } else {
        Cow::Borrowed(geometry.point_vertices.as_slice())
    };
    topology::profiles(geometry, &vertices)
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
}
