//! Refine connected parameters while preserving geometry outside the edit's dependency scope.
use super::rank::RankCache;
use super::*;
use std::collections::HashSet;

struct Layout {
    old_to_joint: Vec<usize>,
    new_to_old: Vec<Option<usize>>,
    joint_count: usize,
}

impl Layout {
    fn new(old: &Sketch, new: &Sketch) -> Self {
        let new_count = new.parameter_count();
        let mut old_to_joint = vec![usize::MAX; old.parameter_count()];
        let mut new_to_old = vec![None; new_count];
        let mut bind = |old_start, new_start, count| {
            for offset in 0..count {
                let old = old_start + offset;
                let new = new_start + offset;
                old_to_joint[old] = new;
                new_to_old[new] = Some(old);
            }
        };
        bind(0, 0, 2 * old.points.len().min(new.points.len()));
        bind(
            old.circle_offset(0),
            new.circle_offset(0),
            3 * old.circles.len().min(new.circles.len()),
        );
        bind(
            old.arc_offset(0),
            new.arc_offset(0),
            old.arcs.len().min(new.arcs.len()),
        );
        // Ellipse sweep slots follow the order of trimmed ellipses, not the
        // curve index. Match the owning declaration before mapping the scalar.
        for (before, after) in old.curves.iter().zip(&new.curves) {
            if let (Some(a), Some(b)) = (
                before.definition.sweep_slot(),
                after.definition.sweep_slot(),
            ) {
                bind(old.curve_sweep_offset(a), new.curve_sweep_offset(b), 1);
            }
        }
        // Keep deleted indices in the union so old dependencies through a
        // removed entity can still invalidate its surviving neighbors.
        let mut joint_count = new_count;
        for parameter in &mut old_to_joint {
            if *parameter == usize::MAX {
                *parameter = joint_count;
                joint_count += 1;
            }
        }
        Self {
            old_to_joint,
            new_to_old,
            joint_count,
        }
    }
}

fn link_geometry(sets: &mut ParentSets, sketch: &Sketch, project: impl Fn(usize) -> usize) {
    // Nondegeneracy checks can couple points even without an explicit relation.
    for line in &sketch.lines {
        let [a, b] = [line.start, line.end].map(|point| 2 * point);
        sets.link(&[a, a + 1, b, b + 1].map(&project));
    }
}

pub(super) fn drag_component(
    graph: &Graph<'_>,
    offsets: [usize; 2],
    sites: &lattice::RetainedSites<'_>,
) -> Vec<bool> {
    let count = graph.sketch.parameter_count();
    let mut sets = ParentSets((0..count).collect());
    sets.link(&offsets);
    for offset in sites
        .points()
        .filter_map(|point| point.offset(graph.sketch))
    {
        sets.link(&point_pair(offset));
    }
    link_geometry(&mut sets, graph.sketch, |index| index);
    for edge in &graph.edges {
        sets.link(&edge.parameters);
    }
    let root = sets.root(offsets[0]);
    (0..count).map(|index| sets.root(index) == root).collect()
}

fn same_edge(a: &Edge<'_>, b: &Edge<'_>, layout: &Layout) -> bool {
    a.constraint.soft == b.constraint.soft
        && a.constraint.relation == b.constraint.relation
        && a.parameters
            .iter()
            .map(|&i| layout.old_to_joint[i])
            .eq(b.parameters.iter().copied())
}

// Use both graphs for invalidation: removing the edge that joined two
// components makes both sides of the former dependency eligible to move.
fn affected_parameters(
    old: &Graph<'_>,
    new: &Graph<'_>,
    layout: &Layout,
    previous_snapped: &HashSet<PointRef>,
    snapped: &HashSet<PointRef>,
) -> Vec<bool> {
    let sketch = new.sketch;
    let count = layout.new_to_old.len();
    let mut sets = ParentSets((0..layout.joint_count).collect());
    let old_parameter = |i: usize| layout.old_to_joint[i];
    link_geometry(&mut sets, old.sketch, old_parameter);
    link_geometry(&mut sets, sketch, |i| i);
    for edge in &old.edges {
        let parameters: SmallVec<[usize; 8]> =
            edge.parameters.iter().map(|&i| old_parameter(i)).collect();
        sets.link(&parameters);
    }
    for edge in &new.edges {
        sets.link(&edge.parameters);
    }

    // A site chooses both coordinates together, even if the continuous
    // constraints on them would otherwise be independent.
    for offset in previous_snapped
        .iter()
        .filter_map(|point| point.offset(old.sketch))
    {
        sets.link(&point_pair(offset).map(old_parameter));
    }
    for offset in snapped.iter().filter_map(|point| point.offset(sketch)) {
        sets.link(&point_pair(offset));
    }

    let mut roots = vec![false; layout.joint_count];
    let mut mark = |parameters: &[usize]| {
        for &parameter in parameters {
            roots[sets.root(parameter)] = true;
        }
    };
    let grid_changed = old.sketch.grid != sketch.grid;
    for point in previous_snapped {
        if (grid_changed || !snapped.contains(point))
            && let Some(offset) = point.offset(old.sketch)
        {
            mark(&point_pair(offset).map(old_parameter));
        }
    }
    for point in snapped {
        if (grid_changed || !previous_snapped.contains(point))
            && let Some(offset) = point.offset(sketch)
        {
            mark(&point_pair(offset));
        }
    }
    for (parameter, old) in layout.new_to_old.iter().enumerate() {
        if old.is_none() {
            mark(&[parameter]);
        }
    }

    let mut matched = vec![false; old.edges.len()];
    for (index, edge) in new.edges.iter().enumerate() {
        let same_at_index = old
            .edges
            .get(index)
            .is_some_and(|other| !matched[index] && same_edge(other, edge, layout));
        let old_index = if same_at_index {
            Some(index)
        } else {
            old.edges
                .iter()
                .enumerate()
                .position(|(i, other)| !matched[i] && same_edge(other, edge, layout))
        };
        if let Some(old_index) = old_index {
            matched[old_index] = true;
        } else {
            mark(&edge.parameters);
        }
        if old.scale != new.scale && edge.constraint.soft {
            // A shared scale change can change the relative weight of unlike
            // preferences even when their source statements are identical.
            mark(&edge.parameters);
        }
    }
    for (edge, matched) in old.edges.iter().zip(matched) {
        if !matched {
            let parameters: SmallVec<[usize; 8]> =
                edge.parameters.iter().map(|&i| old_parameter(i)).collect();
            mark(&parameters);
        }
    }

    // An operand's stored entity index can stay the same while the entity's
    // endpoint or center roles change, including orientation reversal.
    for (old, new) in old.sketch.lines.iter().zip(&sketch.lines) {
        if (old.start, old.end) != (new.start, new.end) {
            for point in [old.start, old.end] {
                mark(&point_pair(2 * point).map(old_parameter));
            }
            for point in [new.start, new.end] {
                mark(&point_pair(2 * point));
            }
        }
    }
    for line in old.sketch.lines.iter().skip(sketch.lines.len()) {
        for point in [line.start, line.end] {
            mark(&point_pair(2 * point).map(old_parameter));
        }
    }
    for line in sketch.lines.iter().skip(old.sketch.lines.len()) {
        for point in [line.start, line.end] {
            mark(&point_pair(2 * point));
        }
    }
    for (index, (old, new)) in old.sketch.arcs.iter().zip(&sketch.arcs).enumerate() {
        if (old.start, old.end, old.center) != (new.start, new.end, new.center) {
            for point in [old.start, old.end, old.center] {
                mark(&point_pair(2 * point).map(old_parameter));
            }
            for point in [new.start, new.end, new.center] {
                mark(&point_pair(2 * point));
            }
            mark(&[sketch.arc_offset(index)]);
        }
    }
    // Spline weights, knots and operand order can change without changing
    // either the relation's curve index or its set of scalar dependencies.
    for i in 0..old.sketch.curves.len().max(sketch.curves.len()) {
        let before = old.sketch.curves.get(i);
        let after = sketch.curves.get(i);
        if before
            .zip(after)
            .is_some_and(|(a, b)| a.definition.same_geometry_inputs(&b.definition))
        {
            continue;
        }
        if before.is_some() {
            let parameters: SmallVec<[usize; 8]> = planar::curves::parameters(old.sketch, i)
                .into_iter()
                .map(old_parameter)
                .collect();
            mark(&parameters);
        }
        if after.is_some() {
            mark(&planar::curves::parameters(sketch, i));
        }
    }
    (0..count)
        .map(|parameter| roots[sets.root(parameter)])
        .collect()
}

struct Candidate<'a> {
    origin: usize,
    parameters: Vec<f64>,
    retained: &'a Geometry,
    world: Vec<Option<f64>>,
    cost: f64,
}

pub(super) struct Refined {
    pub(super) report: SolveReport,
    pub(super) mobility: SketchMobility,
    pub(super) rank: RankCache,
}

pub(super) fn refine(
    previous: &Sketch,
    sketch: &Sketch,
    report: &SolveReport,
    previous_rank: &RankCache,
    cancelled: &impl Fn() -> bool,
) -> Option<Refined> {
    if cancelled() || !report.status.is_feasible() {
        return None;
    }
    let vertices = planar::coincident_vertices(sketch);
    if contradiction(sketch, &vertices).is_some() {
        return None;
    }
    let old_vertices = planar::coincident_vertices(previous);
    let graph = Graph::new(sketch, &vertices);
    let old_graph = Graph::new(previous, &old_vertices);
    let layout = Layout::new(previous, sketch);
    let previous_sites = lattice::RetainedSites::new(previous, &old_vertices);
    let sites = lattice::RetainedSites::new(sketch, &vertices);
    let previous_snapped: HashSet<_> = previous_sites.points().collect();
    let snapped: HashSet<_> = sites.points().collect();
    let affected = affected_parameters(&old_graph, &graph, &layout, &previous_snapped, &snapped);
    let search = sites.search(sketch, &affected);
    let mut site_columns = if snapped.is_empty() {
        Vec::new()
    } else {
        vec![false; affected.len()]
    };
    for offset in snapped.iter().filter_map(|point| point.offset(sketch)) {
        site_columns[offset..offset + 2].fill(true);
    }
    let active = ActiveColumns::new(affected.len(), (0..affected.len()).filter(|&i| affected[i]));
    if active.parameters.len() == affected.len() {
        return None;
    }
    let scoped = Graph {
        sketch,
        point_vertices: graph.point_vertices,
        scale: graph.scale,
        edges: graph
            .edges
            .iter()
            .filter(|edge| edge.parameters.iter().any(|&index| affected[index]))
            .cloned()
            .collect(),
    };
    debug_assert!(
        scoped
            .edges
            .iter()
            .all(|edge| edge.parameters.iter().all(|&index| affected[index]))
    );
    let preferences = scoped.edges.iter().any(|edge| edge.constraint.soft);
    let seeds: Vec<_> = (0..8).map(|attempt| seed(&graph, attempt)).collect();
    let mut workspace = SolverWorkspace {
        active: Some(active),
        ..Default::default()
    };
    let mut candidates = Vec::new();
    let mut prior = Vec::<Vec<Option<f64>>>::new();
    for (origin, retained) in report
        .geometry
        .iter()
        .chain(&report.alternatives)
        .enumerate()
    {
        if !previous_sites.has_matching_scale(&old_graph, retained) {
            return None;
        }
        let mut prior_world = Vec::new();
        write_parameters(retained, 1.0, &mut prior_world);
        let mut initial = seeds[0].clone();
        let mut world = vec![None; affected.len()];
        for (i, source) in layout.new_to_old.iter().enumerate() {
            if let Some(old) = source {
                initial[i] = if i < sketch.arc_offset(0) {
                    prior_world[*old] / graph.scale
                } else {
                    prior_world[*old]
                };
                if !affected[i] {
                    world[i] = Some(prior_world[*old]);
                }
            }
        }
        if prior.iter().any(|seen| {
            seen.iter().zip(&world).enumerate().all(|(i, (a, b))| {
                a.zip(*b).is_none_or(|(a, b)| {
                    if site_columns.get(i) == Some(&true) {
                        return a == b;
                    }
                    let scale = if i < sketch.arc_offset(0) {
                        old_graph.scale
                    } else {
                        1.0
                    };
                    (a - b).abs() / scale <= BRANCH_TOLERANCE
                })
            })
        }) {
            continue;
        }
        prior.push(world.clone());
        let before = candidates.len();
        let mut accept = |values, pins: &[(usize, Position)]| {
            let mut world = world.clone();
            for &(offset, position) in pins {
                world[offset] = Some(position.x);
                world[offset + 1] = Some(position.y);
            }
            push_candidate(
                &graph,
                &mut candidates,
                Candidate {
                    origin,
                    parameters: values,
                    retained,
                    world,
                    cost: 0.0,
                },
                &site_columns,
            );
        };
        let mut relaxed = Vec::<Vec<f64>>::new();
        for sample in std::iter::once(None).chain(seeds.iter().map(Some)).take(
            if affected.iter().any(|&dirty| dirty) {
                9
            } else {
                1
            },
        ) {
            let mut trial = initial.clone();
            if let Some(sample) = sample {
                for (i, &dirty) in affected.iter().enumerate() {
                    if dirty {
                        trial[i] = sample[i];
                    }
                }
            }
            let values = workspace.refine_candidate(&scoped, trial, preferences, cancelled)?;
            if search.is_none() {
                accept(values, &[]);
            } else if scoped.metrics(&values, 0.0).hard_max <= FEASIBILITY
                && graph.valid_geometry(&values)
                && !relaxed.iter().any(|seen| same_parameters(seen, &values))
            {
                relaxed.push(values);
            }
        }
        if let Some(search) = &search {
            search_sites(
                search,
                &scoped,
                &mut workspace,
                relaxed,
                preferences,
                cancelled,
                accept,
            )?;
        }
        if candidates.len() == before {
            // Never discard a previously sampled independent configuration
            // on the strength of a failed local search.
            return None;
        }
    }
    assemble_report(
        &graph,
        &sites,
        candidates,
        report,
        (previous_rank, &affected),
        previous.hatch_annotations == sketch.hatch_annotations,
        cancelled,
    )
}

fn push_candidate<'a>(
    graph: &Graph<'_>,
    candidates: &mut Vec<Candidate<'a>>,
    mut candidate: Candidate<'a>,
    site_columns: &[bool],
) {
    let metrics = graph.metrics(&candidate.parameters, 0.0);
    if metrics.hard_max > FEASIBILITY || !graph.valid_geometry(&candidate.parameters) {
        return;
    }
    if candidates.iter().any(|existing| {
        existing.origin == candidate.origin
            && same_parameters(&existing.parameters, &candidate.parameters)
            && site_columns
                .iter()
                .enumerate()
                .all(|(i, &site)| !site || existing.world[i] == candidate.world[i])
    }) {
        return;
    }
    candidate.cost = metrics.soft_cost;
    candidates.push(candidate);
}

fn search_sites(
    search: &lattice::SiteSearch<'_>,
    graph: &Graph<'_>,
    workspace: &mut SolverWorkspace,
    relaxed: Vec<Vec<f64>>,
    preferences: bool,
    cancelled: &impl Fn() -> bool,
    mut accept: impl FnMut(Vec<f64>, &[(usize, Position)]),
) -> Option<()> {
    let proposals: Vec<_> = relaxed
        .into_iter()
        .map(|values| {
            let options = search.proposals(graph, &values);
            (values, options)
        })
        .collect();
    let mut trials = lattice::trials(&proposals).peekable();
    let Some((_, first)) = trials.peek() else {
        return Some(());
    };
    let active = workspace.active.take().expect("scoped lattice search");
    // Each assignment pins the same coordinates. Remove those columns
    // from both the Jacobian and the normal matrix.
    let free = ActiveColumns::without_pins(
        active.index.len(),
        active.parameters.iter().copied(),
        search.pins(graph.sketch, first).map(|(offset, _)| offset),
    );
    let fixed_edges = free.fixed_hard_edges(graph);
    workspace.active = Some(free);
    let mut pins = Vec::new();
    for (hint, option) in trials {
        if cancelled() {
            return None;
        }
        pins.clear();
        pins.extend(search.pins(graph.sketch, option));
        let mut trial = hint.clone();
        for &(offset, position) in &pins {
            trial[offset] = position.x / graph.scale;
            trial[offset + 1] = position.y / graph.scale;
        }
        // Continuous refinement cannot fix a residual involving only pins.
        if violates_fixed_edge(graph, &fixed_edges, &trial) {
            continue;
        }
        let values = workspace.refine_candidate(graph, trial, preferences, cancelled)?;
        accept(values, &pins);
    }
    workspace.active = Some(active);
    Some(())
}

fn assemble_report(
    graph: &Graph<'_>,
    sites: &lattice::RetainedSites<'_>,
    mut candidates: Vec<Candidate<'_>>,
    previous: &SolveReport,
    (previous_rank, affected): (&RankCache, &[bool]),
    hatches_unchanged: bool,
    cancelled: &impl Fn() -> bool,
) -> Option<Refined> {
    let mut uncovered = candidates
        .iter()
        .map(|candidate| candidate.origin)
        .collect::<std::collections::BTreeSet<_>>();
    candidates.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    let mut candidates = candidates.into_iter();
    let primary = candidates.next()?;
    let mut geometry = graph.geometry(
        &primary.parameters,
        &[],
        Some((primary.retained, &primary.world)),
    );
    let mut values = Vec::new();
    let max_residual = graph.checked_geometry(&geometry, &mut values)?.hard_max;
    let mut mobility = SketchMobility::default();
    let mut rank = RankCache::default();
    let (rank_count, mut diagnostics) = sites.with_rank_graph(graph, &geometry, |pinned| {
        previous_rank.analyze(pinned, &values, affected, Some((&mut mobility, &mut rank)))
    })?;
    sites.filter_rank_diagnostics(&mut diagnostics);
    // Alternatives do not retain their profile diagnostics. Recompute them
    // if an old alternative becomes the current primary.
    let previous_profiles = (primary.origin == 0).then_some(previous.diagnostics.as_slice());
    diagnostics.extend(refresh_candidate_derived(
        graph,
        &mut geometry,
        primary.retained,
        previous_profiles,
        hatches_unchanged,
    ));
    let degrees = values.len() - rank_count;
    let mut alternatives = Vec::new();
    let status = if degrees == 0 {
        // An underdetermined report doesn't retain its discrete alternatives.
        if previous.status == SolveStatus::Underdetermined {
            return None;
        }
        uncovered.remove(&primary.origin);
        let mut deferred = Vec::new();
        for candidate in candidates {
            if uncovered.contains(&candidate.origin) {
                let origin = candidate.origin;
                if let Some(geometry) = checked_alternative(
                    graph,
                    sites,
                    candidate,
                    &mut values,
                    &rank,
                    hatches_unchanged,
                    cancelled,
                )? {
                    alternatives.push(geometry);
                    uncovered.remove(&origin);
                }
            } else {
                deferred.push(candidate);
            }
        }
        if !uncovered.is_empty() {
            return None;
        }
        for candidate in deferred {
            if alternatives.len() == BRANCH_LIMIT - 1 {
                break;
            }
            if let Some(geometry) = checked_alternative(
                graph,
                sites,
                candidate,
                &mut values,
                &rank,
                hatches_unchanged,
                cancelled,
            )? {
                alternatives.push(geometry);
            }
        }
        SolveStatus::Solved
    } else {
        diagnostics.push(diagnostic(
            "underdetermined",
            None,
            format!("{degrees} local degrees of freedom remain"),
        ));
        SolveStatus::Underdetermined
    };
    Some(Refined {
        report: SolveReport {
            status,
            degrees_of_freedom: Some(degrees),
            max_residual: Some(max_residual),
            diagnostics,
            geometry: Some(geometry),
            alternatives,
        },
        mobility,
        rank,
    })
}

// Outer None abandons reuse. Inner None skips a candidate with local freedom.
fn checked_alternative(
    graph: &Graph<'_>,
    sites: &lattice::RetainedSites<'_>,
    candidate: Candidate<'_>,
    values: &mut Vec<f64>,
    rank: &RankCache,
    hatches_unchanged: bool,
    cancelled: &impl Fn() -> bool,
) -> Option<Option<Geometry>> {
    if cancelled() {
        return None;
    }
    let mut geometry = graph.geometry(
        &candidate.parameters,
        &[],
        Some((candidate.retained, &candidate.world)),
    );
    graph.checked_geometry(&geometry, values)?;
    let count = sites.with_rank_graph(graph, &geometry, |pinned| {
        rank.analyze(pinned, values, &[], None).0
    })?;
    if count != values.len() {
        return Some(None);
    }
    // Only the primary contributes profile diagnostics to the report.
    refresh_candidate_derived(
        graph,
        &mut geometry,
        candidate.retained,
        Some(&[]),
        hatches_unchanged,
    );
    Some(Some(geometry))
}

fn refresh_candidate_derived(
    graph: &Graph<'_>,
    geometry: &mut Geometry,
    previous: &Geometry,
    previous_diagnostics: Option<&[Diagnostic]>,
    hatches_unchanged: bool,
) -> Vec<Diagnostic> {
    let Some(previous_diagnostics) =
        previous_diagnostics.filter(|_| topology::same_profile_inputs(geometry, previous))
    else {
        return graph.refresh_derived(geometry);
    };
    geometry.profiles.clone_from(&previous.profiles);
    crate::references::refresh(geometry, graph.sketch);
    if hatches_unchanged && geometry.units == previous.units {
        geometry.hatch_regions.clone_from(&previous.hatch_regions);
        geometry
            .hatch_diagnostics
            .clone_from(&previous.hatch_diagnostics);
    } else {
        topology::hatching::refresh(geometry, &graph.sketch.hatch_annotations);
    }
    previous_diagnostics
        .iter()
        .filter(|item| topology::is_profile_diagnostic(item))
        .chain(&geometry.hatch_diagnostics)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refine(
        previous: &Sketch,
        sketch: &Sketch,
        report: &SolveReport,
        cancelled: &impl Fn() -> bool,
    ) -> Option<(SolveReport, SketchMobility)> {
        let refined = super::refine(previous, sketch, report, &RankCache::default(), cancelled)?;
        Some((refined.report, refined.mobility))
    }

    use rstest::rstest;
    use std::collections::BTreeSet;

    const SOURCE: &str = "sketch components
    point A, B, U, V, O
    line Beam = A -- B
    arc Bend = U -- V around O
    circle H
    constrain
        A = origin
        angle Beam = 0
        length Beam = 12
        U = (44, 0)
        O = (40, 0)
        Bend.sweep = -90
        H.center = (90, 20)
        H.radius = 3
";

    const SNAPPED_RAIL: &str = "sketch lattice
    grid 5 triangular
    point A, B, C
    line Rail = A -- B
    constrain
        A = origin
        horizontal Rail
        B.y = 0
        length Rail = 15
        C = (35, 0)
        snap B
";

    const PROFILE_EDIT: &str = "sketch profile_edit
    point A, B, C, D
    line Witness = A -- B
    construction line Tool = C -- D
    circle Plate, Hole
    constrain
        Witness = (25, 0) -- (33, 0)
        Tool = (10, 30) -- (14, 30)
        Plate = (0, 0) radius 20
        Hole = (2, 0) radius 2
    render
        hatch Plate spacing 2
";

    #[rstest]
    #[case(false)]
    #[case(true)]
    fn moving_a_construction_line_preserves_profile_inputs(#[case] change_hatch: bool) {
        let previous = parse(PROFILE_EDIT).unwrap();
        let before = solve(&previous);
        let mut source = PROFILE_EDIT.replace("(14, 30)", "(14, 35)");
        if change_hatch {
            source = source.replace("spacing 2", "spacing 3");
        }
        let revised = parse(&source).unwrap();
        let (after, _) = refine(&previous, &revised, &before, &|| false).unwrap();
        let fresh = solve(&revised);
        assert_eq!(after.status, fresh.status);
        assert_eq!(after.degrees_of_freedom, fresh.degrees_of_freedom);
        let retained = before.geometry.as_ref().unwrap();
        let updated = after.geometry.as_ref().unwrap();
        let expected = fresh.geometry.as_ref().unwrap();
        assert!(topology::same_profile_inputs(retained, updated));
        assert_ne!(retained.points[3].position, updated.points[3].position);
        assert_eq!(updated.profiles[0].holes.len(), 1);
        assert_eq!(updated.hatch_regions, expected.hatch_regions);
        assert_eq!(
            crate::hatch_strokes(updated, 0.0),
            crate::hatch_strokes(expected, 0.0)
        );
        let diagnostics = |report: &SolveReport| {
            report
                .diagnostics
                .iter()
                .filter(|item| topology::is_profile_diagnostic(item))
                .map(|item| item.message.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(diagnostics(&after), diagnostics(&fresh));
        assert_eq!(diagnostics(&after).len(), 1);
    }

    #[test]
    fn moving_a_visible_circle_rechecks_profile_nesting() {
        let previous = parse(PROFILE_EDIT).unwrap();
        let before = solve(&previous);
        let moved = PROFILE_EDIT.replace("Hole = (2, 0)", "Hole = (30, 12)");
        let revised = parse(&moved).unwrap();
        let (after, _) = refine(&previous, &revised, &before, &|| false).unwrap();
        let fresh = solve(&revised);
        let retained = before.geometry.as_ref().unwrap();
        let updated = after.geometry.as_ref().unwrap();
        let expected = fresh.geometry.as_ref().unwrap();
        assert!(!topology::same_profile_inputs(retained, updated));
        assert_eq!(retained.profiles.len(), 1);
        assert_eq!(updated.profiles.len(), 2);
        assert!(
            updated
                .profiles
                .iter()
                .all(|profile| profile.holes.is_empty())
        );
        assert_eq!(
            crate::hatch_strokes(updated, 0.0),
            crate::hatch_strokes(expected, 0.0)
        );
    }

    #[test]
    fn changing_a_named_dimension_preserves_independent_geometry() {
        let source = SOURCE
            .replace("length Beam = 12", "length Beam = width")
            .replace("    point A", "    param width = 12 mm\n    point A");
        let previous = parse(&source).unwrap();
        let changed = parse(&source.replace("12 mm", "18 mm")).unwrap();
        let before = solve(&previous);
        let fresh = solve(&changed);
        let (updated, _) = refine(&previous, &changed, &before, &|| false)
            .expect("editing a named dimension should refine only its component");

        assert_eq!(updated.status, fresh.status);
        assert_eq!(updated.degrees_of_freedom, fresh.degrees_of_freedom);
        let before = before.geometry.unwrap();
        let updated = updated.geometry.unwrap();
        let fresh = fresh.geometry.unwrap();
        assert!(
            updated.points[1]
                .position
                .minus(fresh.points[1].position)
                .norm()
                < 1e-7
        );
        for (old, retained) in before.points[2..].iter().zip(&updated.points[2..]) {
            assert_eq!(retained.position, old.position);
        }
        assert_eq!(updated.circles[0].center, before.circles[0].center);
        assert_eq!(updated.circles[0].radius, before.circles[0].radius);
    }

    #[rstest]
    #[case("square", "C = (40, 0)", [false, false])]
    #[case("triangular", "C = (40, 0)", [false, false])]
    #[case("hexagonal", "C = (40, 0)", [false, false])]
    #[case("triangular", "C.x = 40", [false, true])]
    fn editing_a_continuous_component_retains_snapped_rail_branches(
        #[case] shape: &str,
        #[case] edited_pin: &str,
        #[case] pin_mobility: [bool; 2],
    ) {
        let source = SNAPPED_RAIL.replace("triangular", shape);
        let previous = parse(&source).unwrap();
        let before = solve(&previous);
        let changed = parse(&source.replace("C = (35, 0)", edited_pin)).unwrap();
        let fresh = solve(&changed);
        let (after, mobility) = refine(&previous, &changed, &before, &|| false)
            .expect("changing only the isolated point should skip lattice search");
        assert_eq!(after.status, fresh.status);
        assert_eq!(after.degrees_of_freedom, fresh.degrees_of_freedom);
        assert_eq!(mobility.points[1], [false, false]);
        assert_eq!(mobility.points[2], pin_mobility);
        let diagnostics = |report: &SolveReport| {
            report
                .diagnostics
                .iter()
                .map(|item| (item.code, item.line))
                .collect::<Vec<_>>()
        };
        assert_eq!(diagnostics(&after), diagnostics(&fresh));
        assert!(
            after
                .diagnostics
                .iter()
                .any(|item| item.code == "locally_dependent")
        );

        let rail_branches = |report: &SolveReport, pin_x: f64| {
            let mut rail = BTreeSet::new();
            for geometry in report.geometry.iter().chain(&report.alternatives) {
                let b = geometry.points[1].position;
                assert!(geometry.grid.unwrap().contains(b));
                assert_eq!(b.y, 0.0);
                assert_eq!(b.x.abs(), 15.0);
                assert!((geometry.points[2].position.x - pin_x).abs() <= 1e-7);
                rail.insert(b.x.to_bits());
            }
            rail
        };
        let updated_rail = rail_branches(&after, 40.0);
        let fresh_rail = rail_branches(&fresh, 40.0);
        if !pin_mobility[1] {
            assert_eq!(updated_rail.len(), 2);
            assert_eq!(updated_rail, rail_branches(&before, 35.0));
            assert_eq!(updated_rail, fresh_rail);
        }
    }

    #[test]
    fn nearby_exact_lattice_sites_remain_distinct_after_local_refinement() {
        let source = "sketch close_sites
    grid 0.000001
    point A, B
    constrain
        B = (7, 9)
        prefer A = origin
        snap A
";
        let previous = parse(source).unwrap();
        let before = solve(&previous);
        assert!(!before.alternatives.is_empty());
        let changed = parse(&source.replace("(7, 9)", "(4, 8)")).unwrap();
        let (after, _) = refine(&previous, &changed, &before, &|| false).unwrap();
        let site_coordinates = |report: &SolveReport| {
            report
                .geometry
                .iter()
                .chain(&report.alternatives)
                .map(|geometry| {
                    assert!(geometry.grid.unwrap().contains(geometry.points[0].position));
                    let Position { x, y } = geometry.points[0].position;
                    [x.to_bits(), y.to_bits()]
                })
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(site_coordinates(&after), site_coordinates(&before));
        assert_eq!(after.degrees_of_freedom, Some(0));
    }

    #[test]
    fn snapped_circle_center_and_mobility_survive_a_shift_in_parameter_offsets() {
        let source = "sketch snapped_circle
    grid 5 hexagonal
    point A
    circle H
    constrain
        A = origin
        prefer H.center = (6.5, 4)
        snap H.center
";
        let previous = parse(source).unwrap();
        let before = solve(&previous);
        let changed = parse(&source.replace("point A", "point A, B")).unwrap();
        let (after, mobility) = refine(&previous, &changed, &before, &|| false).unwrap();
        let fresh = solve(&changed);
        assert_eq!(after.status, fresh.status);
        assert_eq!(after.degrees_of_freedom, fresh.degrees_of_freedom);
        assert_eq!(after.degrees_of_freedom, Some(3));
        assert_eq!(mobility.points, [[false, false], [true, true]]);
        assert_eq!(mobility.circles, [[false, false, true]]);
        let center = after.geometry.unwrap().circles[0].center;
        assert_eq!(center, before.geometry.unwrap().circles[0].center);
        assert_eq!(center, fresh.geometry.unwrap().circles[0].center);
    }

    #[rstest]
    #[case("grid 5 triangular", "grid 4 triangular", false, false)]
    #[case("grid 5 triangular", "grid 5 hexagonal", false, true)]
    #[case("length Rail = 15", "length Rail = 20", false, true)]
    #[case("snap B", "snap B, C", false, true)]
    #[case("snap B", "snap B\n        distance B C = 20", false, false)]
    #[case("snap B\n        distance B C = 20", "snap B", true, false)]
    fn grid_and_dependency_edits_match_fresh_outcomes(
        #[case] original: &str,
        #[case] updated: &str,
        #[case] joined: bool,
        #[case] scoped: bool,
    ) {
        let before = if joined {
            format!("{SNAPPED_RAIL}        distance B C = 20\n")
        } else {
            SNAPPED_RAIL.to_owned()
        };
        let previous = parse(&before).unwrap();
        let changed = parse(&before.replace(original, updated)).unwrap();
        let report = solve(&previous);
        assert!(report.status.is_feasible());
        assert_eq!(
            refine(&previous, &changed, &report, &|| false).is_some(),
            scoped
        );
        let mut preview = PreviewSolver::default();
        preview.solve(previous);
        let after = preview.solve(changed.clone());
        let fresh = solve(&changed);
        assert_eq!(after.status, fresh.status);
        assert_eq!(after.degrees_of_freedom, fresh.degrees_of_freedom);
        let endpoints = |report: &SolveReport| {
            let mut sites: Vec<_> = report
                .geometry
                .iter()
                .chain(&report.alternatives)
                .map(|geometry| geometry.points[1].position.x)
                .collect();
            sites.sort_by(f64::total_cmp);
            sites
        };
        assert_eq!(endpoints(&after), endpoints(&fresh));
    }

    #[rstest]
    #[case("", "", 15.0, false)]
    #[case("", "        distance C F = 25\n", 15.0, true)]
    #[case("        distance C F = 25\n", "", 15.0, true)]
    fn moving_coupled_grid_sites_retains_an_independent_site(
        #[case] old_relation: &str,
        #[case] new_relation: &str,
        #[case] end: f64,
        #[case] connected: bool,
    ) {
        let source = "sketch rails
    grid 5
    point A, B, C, D, E, F, G
    line Rail = A -- B
    line Rise = B -- C
    line Track = A -- D
    line Other = E -- F
    circle Hole
    constrain
        A = origin
        D = (25, 0)
        length Rail = 10
        on B Track
        perpendicular Rail Rise
        C.y = 5
        E = (30, 20)
        horizontal Other
        F.x = 35
        G = (0, 30)
        Hole.center = B
        Hole.radius = 2
        snap B, C, F, Hole.center
";
        let old_span = if old_relation.is_empty() { 10 } else { 15 };
        let old_source = source.replace("Rail = 10", &format!("Rail = {old_span}"));
        let old = parse(&format!("{old_source}{old_relation}")).unwrap();
        let changed = parse(&format!(
            "{}{new_relation}",
            source.replace("Rail = 10", &format!("Rail = {end}"))
        ))
        .unwrap();
        let old_vertices = planar::coincident_vertices(&old);
        let new_vertices = planar::coincident_vertices(&changed);
        let old_sites = lattice::RetainedSites::new(&old, &old_vertices);
        let new_sites = lattice::RetainedSites::new(&changed, &new_vertices);
        let affected = affected_parameters(
            &Graph::new(&old, &old_vertices),
            &Graph::new(&changed, &new_vertices),
            &Layout::new(&old, &changed),
            &old_sites.points().collect(),
            &new_sites.points().collect(),
        );
        assert!(affected[2..6].iter().all(|&dirty| dirty));
        assert_eq!(&affected[10..12], &[connected; 2]);
        assert_eq!(&affected[12..17], &[false, false, true, true, false]);
        let before = solve(&old);
        let (scoped, mobility) = refine(&old, &changed, &before, &|| false).unwrap();
        let mut fresh_mobility = SketchMobility::default();
        let fresh = solve_until(&changed, &|| false, Some(&mut fresh_mobility)).unwrap();
        assert_eq!(scoped.status, SolveStatus::Solved);
        assert_eq!(scoped.status, fresh.status);
        assert_eq!(scoped.degrees_of_freedom, fresh.degrees_of_freedom);
        assert_eq!(mobility.points, fresh_mobility.points);
        assert_eq!(mobility.circles, fresh_mobility.circles);
        let branches = |report: &SolveReport, x| {
            let mut sites = Vec::new();
            for geometry in report.geometry.iter().chain(&report.alternatives) {
                assert_eq!(geometry.points[1].position, Position::new(x, 0.0));
                assert_eq!(geometry.points[2].position, Position::new(x, 5.0));
                assert_eq!(geometry.circles[0].center, Position::new(x, 0.0));
                sites.push(geometry.points[5].position.x);
            }
            sites.sort_by(f64::total_cmp);
            sites
        };
        assert_eq!(branches(&scoped, end), [35.0]);
        assert_eq!(branches(&scoped, end), branches(&before, old_span as f64));
        assert_eq!(branches(&scoped, end), branches(&fresh, end));
    }

    #[test]
    fn snapped_arc_with_a_branch_dependent_scale_uses_full_search() {
        let source = "sketch scaled_arc
    grid 5
    point A, B, O, C
    arc Bend = A -- B around O
    constrain
        O = origin
        Bend.sweep = 90
        prefer A = (5, 0)
        snap A
        C = (30, 20)
";
        let previous = parse(source).unwrap();
        let changed = parse(&source.replace("(30, 20)", "(34, 26)")).unwrap();
        let report = solve(&previous);
        assert!(report.status.is_feasible());
        assert!(refine(&previous, &changed, &report, &|| false).is_none());
        let mut preview = PreviewSolver::default();
        preview.solve(previous);
        let after = preview.solve(changed.clone());
        let fresh = solve(&changed);
        assert_eq!(after.status, fresh.status);
        assert_eq!(after.degrees_of_freedom, fresh.degrees_of_freedom);
        assert_eq!(
            after.geometry.as_ref().unwrap().points[0].position,
            fresh.geometry.as_ref().unwrap().points[0].position
        );
    }

    #[test]
    fn cancelling_grid_refinement_keeps_the_previous_preview() {
        let mut preview = PreviewSolver::default();
        let original = parse(SNAPPED_RAIL).unwrap();
        let before = preview.solve(original.clone());
        let changed = parse(&SNAPPED_RAIL.replace("(35, 0)", "(40, 0)")).unwrap();
        let checks = std::cell::Cell::new(0);
        let interrupted = preview.solve_until(changed.clone(), || {
            checks.set(checks.get() + 1);
            checks.get() >= 3
        });
        assert!(interrupted.is_none());
        assert!(Arc::ptr_eq(&preview.solve(original), &before));
        let after = preview.solve(changed);
        assert_eq!(after.status, before.status);
        assert!((after.geometry.as_ref().unwrap().points[2].position.x - 40.0).abs() < 1e-7);
    }

    #[test]
    fn branch_budget_keeps_each_retained_configuration() {
        let sketch = parse(
            "sketch alternatives
    point A, B, C, D, E, F, U, V
    line AB = A -- B
    line CD = C -- D
    line EF = E -- F
    line UV = U -- V
    constrain
        A = origin
        C = (10, 0)
        E = (20, 0)
        U = (30, 0)
        horizontal AB
        horizontal CD
        horizontal EF
        horizontal UV
        length AB = 1
        length CD = 1
        length EF = 1
        length UV = 1",
        )
        .unwrap();
        let vertices = planar::coincident_vertices(&sketch);
        let graph = Graph::new(&sketch, &vertices);
        let before = solve(&sketch);
        let retained = before.geometry.as_ref().unwrap();
        let candidates = (0..=8)
            .map(|mask| {
                let mut world = vec![None; 16];
                let mut parameters = Vec::new();
                for line in 0..4 {
                    let start = f64::from(line) * 10.0;
                    let direction = if mask & (1 << line) == 0 { 1.0 } else { -1.0 };
                    parameters.extend([
                        start / graph.scale,
                        0.0,
                        (start + direction) / graph.scale,
                        0.0,
                    ]);
                    if line == 3 {
                        world[12..].copy_from_slice(&[
                            Some(start),
                            Some(0.0),
                            Some(start + direction),
                            Some(0.0),
                        ]);
                    }
                }
                Candidate {
                    origin: usize::from(mask == 8),
                    parameters,
                    retained,
                    world,
                    cost: 0.0,
                }
            })
            .collect();
        let sites = lattice::RetainedSites::new(&sketch, &vertices);
        let after = assemble_report(
            &graph,
            &sites,
            candidates,
            &before,
            (&RankCache::default(), &[]),
            true,
            &|| false,
        )
        .unwrap()
        .report;
        assert_eq!(after.alternatives.len(), BRANCH_LIMIT - 1);
        assert!(
            after
                .alternatives
                .iter()
                .any(|geometry| geometry.points[7].position.x == 29.0)
        );
    }

    #[rstest]
    #[case("A = origin", "A = (2, 3)", &[0, 1, 2, 3])]
    #[case("length Beam = 12", "length Beam = 18", &[0, 1, 2, 3])]
    #[case("Bend.sweep = -90", "Bend.sweep = -120", &[4, 5, 6, 7, 8, 9, 13])]
    #[case("H.center = (90, 20)", "H.center = (100, 30)", &[10, 11])]
    #[case("H.radius = 3", "H.radius = 14", &[12])]
    fn numerical_updates_are_scoped_by_dependencies_not_entity_kind(
        #[case] target: &str,
        #[case] replacement: &str,
        #[case] expected_scope: &[usize],
    ) {
        let old = parse(SOURCE).unwrap();
        let new = parse(&SOURCE.replace(target, replacement)).unwrap();
        let layout = Layout::new(&old, &new);
        let old_vertices = planar::coincident_vertices(&old);
        let new_vertices = planar::coincident_vertices(&new);
        let affected = affected_parameters(
            &Graph::new(&old, &old_vertices),
            &Graph::new(&new, &new_vertices),
            &layout,
            &HashSet::new(),
            &HashSet::new(),
        );
        assert_eq!(
            affected
                .iter()
                .enumerate()
                .filter_map(|(i, &dirty)| dirty.then_some(i))
                .collect::<Vec<_>>(),
            expected_scope
        );
        let before = solve(&old);
        let (after, _) = refine(&old, &new, &before, &|| false)
            .expect("the independent geometry should be reused");
        let fresh = solve(&new);
        assert_eq!(after.status, SolveStatus::Solved);
        assert_eq!(after.status, fresh.status);
        assert_eq!(after.degrees_of_freedom, fresh.degrees_of_freedom);
        let mut old_world = Vec::new();
        let mut new_world = Vec::new();
        let mut fresh_world = Vec::new();
        write_parameters(before.geometry.as_ref().unwrap(), 1.0, &mut old_world);
        write_parameters(after.geometry.as_ref().unwrap(), 1.0, &mut new_world);
        write_parameters(fresh.geometry.as_ref().unwrap(), 1.0, &mut fresh_world);
        for (index, &dirty) in affected.iter().enumerate() {
            if !dirty {
                assert_eq!(
                    old_world[index].to_bits(),
                    new_world[index].to_bits(),
                    "parameter {index}"
                );
            }
            assert!(
                (new_world[index] - fresh_world[index]).abs() < 1e-6,
                "parameter {index}"
            );
        }
    }

    #[test]
    fn adding_and_removing_a_point_preserves_circle_and_arc_parameters() {
        let old = parse(SOURCE).unwrap();
        let original = solve(&old);
        let added = SOURCE.replace("point A, B, U, V, O", "point A, B, U, V, O, Q");
        let new = parse(&format!("{added}        Q = (71, 9)")).unwrap();
        let (grown, _) =
            refine(&old, &new, &original, &|| false).expect("append should keep stable indices");
        let (shrunk, _) =
            refine(&new, &old, &grown, &|| false).expect("removal should keep stable indices");
        let before = original.geometry.as_ref().unwrap();
        let after = grown.geometry.as_ref().unwrap();
        assert_eq!(after.points[5].position, Position::new(71.0, 9.0));
        assert_eq!(after.circles[0].center, before.circles[0].center);
        assert_eq!(after.arcs[0].sweep, before.arcs[0].sweep);
        assert_eq!(after.arcs[0].radius, before.arcs[0].radius);
        assert_eq!(
            render_svg(shrunk.geometry.as_ref().unwrap()),
            render_svg(before)
        );
    }

    #[test]
    fn adding_and_removing_a_constraint_invalidates_both_connected_sides() {
        let split = "sketch joint
    point A, B, C
    constrain
        A.x = 1
        B.x = 1
        C = (10, 10)
";
        let joined = format!("{split}        A = B\n");
        for (previous, next) in [(split, joined.as_str()), (joined.as_str(), split)] {
            let old = parse(previous).unwrap();
            let new = parse(next).unwrap();
            let old_vertices = planar::coincident_vertices(&old);
            let new_vertices = planar::coincident_vertices(&new);
            assert_eq!(
                affected_parameters(
                    &Graph::new(&old, &old_vertices),
                    &Graph::new(&new, &new_vertices),
                    &Layout::new(&old, &new),
                    &HashSet::new(),
                    &HashSet::new(),
                ),
                [true, true, true, true, false, false]
            );
            let before = solve(&old);
            let (after, _) =
                refine(&old, &new, &before, &|| false).expect("unrelated point should be reused");
            assert_eq!(after.degrees_of_freedom, solve(&new).degrees_of_freedom);
            assert_eq!(
                after.geometry.unwrap().points[2].position,
                before.geometry.unwrap().points[2].position
            );
        }
    }
}

#[cfg(test)]
mod curve_tests;
