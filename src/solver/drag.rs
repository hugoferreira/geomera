//! Bounded solving for transient drag drafts. The preview cache owns committed reports.
use super::*;

pub(super) fn solve_direct(sketch: &Sketch) -> Option<(SolveReport, SketchMobility)> {
    if !small_drag_sketch(sketch) {
        return None;
    }
    let mut parameters: Vec<_> = driven::targets(sketch).into_iter().collect::<Option<_>>()?;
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
    let report = SolveReport {
        status: SolveStatus::Solved,
        degrees_of_freedom: Some(0),
        max_residual: Some(max_residual),
        diagnostics,
        geometry: Some(geometry),
        alternatives: Vec::new(),
    };
    Some((report, mobility))
}

pub(super) fn refine(
    sketch: &Sketch,
    hint: &Geometry,
    point: usize,
    cancelled: impl Fn() -> bool,
) -> Option<Geometry> {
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
    for (index, target) in driven::targets(sketch).into_iter().enumerate() {
        let previous = previous_world[index];
        let dirty = affected[index];
        let driven = dirty.then_some(target).flatten();
        initial.push(normalized(index, driven.unwrap_or(previous)));
        known.push(!dirty || driven.is_some());
        world.push((!dirty).then_some(previous));
    }
    planar::curves::seed_spline_points(sketch, &mut initial, &mut known, &affected);
    driven::seed_midpoints(sketch, &mut initial, &mut known);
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
            lattice::apply_pins(&mut initial, graph.scale, pins.iter().copied());
            lattice::retain_exact_pins(&mut exact, pins);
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

fn small_drag_sketch(sketch: &Sketch) -> bool {
    use crate::curve_geometry::CurveDefinition;
    // Keep interactive validation bounded. Trimmed rational splines can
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
