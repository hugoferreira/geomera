//! Local equality rank, mobility, and branch-sensitive diagnostics.
use super::*;

#[derive(Default)]
pub(super) struct RankCache {
    scale: f64,
    components: Vec<Option<Arc<CachedComponent>>>,
}

struct CachedComponent {
    columns: Vec<usize>,
    values: Vec<f64>,
    edges: Vec<(Relation, Vec<usize>)>,
    result: RankResult,
}

impl CachedComponent {
    fn matches(&self, graph: &Graph<'_>, x: &[f64], block: &Block) -> bool {
        self.columns == block.columns
            && self
                .values
                .iter()
                .zip(&block.columns)
                .all(|(value, &i)| value.to_bits() == x[i].to_bits())
            && self.edges.len() == block.edges.len()
            && self
                .edges
                .iter()
                .zip(&block.edges)
                .all(|((relation, parameters), &i)| {
                    let edge = &graph.edges[i];
                    *relation == edge.constraint.relation && *parameters == edge.parameters
                })
    }
}

#[derive(Default)]
struct Block {
    columns: Vec<usize>,
    edges: Vec<usize>,
}

fn blocks(graph: &Graph<'_>, count: usize) -> Vec<Block> {
    let mut sets = ParentSets((0..count).collect());
    for edge in &graph.edges {
        if !edge.constraint.soft {
            sets.link(&edge.parameters);
        }
    }
    let mut blocks = Vec::<Block>::new();
    let mut block_for_root = vec![None; count + 1];
    for (i, edge) in graph
        .edges
        .iter()
        .enumerate()
        .filter(|(_, edge)| !edge.constraint.soft)
    {
        let root = edge.parameters.first().map_or(count, |&i| sets.root(i));
        let block = *block_for_root[root].get_or_insert_with(|| {
            blocks.push(Block::default());
            blocks.len() - 1
        });
        blocks[block].edges.push(i);
    }
    for column in 0..count {
        if let Some(block) = block_for_root[sets.root(column)] {
            blocks[block].columns.push(column);
        }
    }
    blocks
}

struct RankResult {
    count: usize,
    mobile: Vec<bool>,
    dependent: Vec<usize>,
}

struct Workspace {
    probe: Vec<f64>,
    jacobian: Vec<f64>,
    local: Vec<usize>,
}

impl Workspace {
    fn new(x: &[f64]) -> Self {
        Self {
            probe: x.to_vec(),
            jacobian: Vec::new(),
            local: vec![0; x.len()],
        }
    }

    fn analyze(
        &mut self,
        graph: &Graph<'_>,
        columns: &[usize],
        edges: &[usize],
        mobility: bool,
        diagnostics: bool,
    ) -> RankResult {
        for (local, &column) in columns.iter().enumerate() {
            self.local[column] = local;
        }
        let mut basis: Vec<Vec<f64>> = Vec::new();
        let mut dependent = Vec::new();
        let mut row = vec![0.0; columns.len()];
        for (ordinal, &i) in edges.iter().enumerate() {
            if basis.len() == columns.len() && !diagnostics {
                break;
            }
            let edge = &graph.edges[i];
            let residual = graph.differentiate(
                &edge.constraint.relation,
                &edge.parameters,
                &mut self.probe,
                &mut self.jacobian,
                true,
            );
            if residual.equality_count == 0 {
                continue;
            }
            let width = edge.parameters.len();
            let previous = basis.len();
            for local in 0..residual.equality_count {
                row.fill(0.0);
                for (&index, &value) in edge
                    .parameters
                    .iter()
                    .zip(&self.jacobian[local * width..][..width])
                {
                    row[self.local[index]] = value;
                }
                let initial = squared_norm(&row).sqrt();
                for _ in 0..2 {
                    for direction in &basis {
                        let projection: f64 = row.iter().zip(direction).map(|(a, b)| a * b).sum();
                        if projection != 0.0 {
                            for (a, b) in row.iter_mut().zip(direction) {
                                *a -= projection * b;
                            }
                        }
                    }
                }
                let norm = squared_norm(&row).sqrt();
                if norm > 1e-7 * initial.max(1.0) {
                    row.iter_mut().for_each(|value| *value /= norm);
                    basis.push(row.clone());
                }
            }
            if diagnostics && previous == basis.len() {
                dependent.push(ordinal);
            }
        }
        let mobile = if mobility {
            (0..columns.len())
                .map(|i| {
                    basis.len() < columns.len()
                        && basis.iter().map(|row| row[i].powi(2)).sum::<f64>() < 1.0 - 1e-7
                })
                .collect()
        } else {
            Vec::new()
        };
        RankResult {
            count: basis.len(),
            mobile,
            dependent,
        }
    }
}

fn assign_mobility(sketch: &Sketch, mobile: &[bool], axes: &mut SketchMobility) {
    axes.points = (0..sketch.points.len())
        .map(|point| point_pair(2 * point).map(|i| mobile[i]))
        .collect();
    axes.circles = (0..sketch.circles.len())
        .map(|circle| {
            let start = sketch.circle_offset(circle);
            [start, start + 1, start + 2].map(|i| mobile[i])
        })
        .collect();
    axes.arc_sweeps = (0..sketch.arcs.len())
        .map(|arc| mobile[sketch.arc_offset(arc)])
        .collect();
    axes.curve_sweeps = sketch
        .curves
        .iter()
        .map(|curve| {
            curve
                .definition
                .sweep_slot()
                .is_some_and(|slot| mobile[sketch.curve_sweep_offset(slot)])
        })
        .collect();
}

pub(super) fn rank(
    graph: &Graph<'_>,
    x: &[f64],
    mobility: Option<&mut SketchMobility>,
    diagnostics: bool,
) -> (usize, Vec<Diagnostic>) {
    let edges: Vec<_> = graph
        .edges
        .iter()
        .enumerate()
        .filter_map(|(i, edge)| (!edge.constraint.soft).then_some(i))
        .collect();
    let columns: Vec<_> = (0..x.len()).collect();
    let result =
        Workspace::new(x).analyze(graph, &columns, &edges, mobility.is_some(), diagnostics);
    if let Some(axes) = mobility {
        assign_mobility(graph.sketch, &result.mobile, axes);
    }
    let dependent: Vec<_> = result.dependent.iter().map(|&i| edges[i]).collect();
    (result.count, diagnose_dependent_rows(graph, x, &dependent))
}

impl RankCache {
    pub(super) fn analyze(
        &self,
        graph: &Graph<'_>,
        x: &[f64],
        affected: &[bool],
        mut publish: Option<(&mut SketchMobility, &mut Self)>,
    ) -> (usize, Vec<Diagnostic>) {
        let mut workspace = Workspace::new(x);
        let mut count = 0;
        let mut dependent = Vec::new();
        let mut mobile = if publish.is_some() {
            vec![true; x.len()]
        } else {
            Vec::new()
        };
        if let Some((_, cache)) = &mut publish {
            cache.scale = graph.scale;
            cache.components.resize_with(x.len(), || None);
        }
        for block in blocks(graph, x.len()) {
            let cached = block
                .columns
                .first()
                .and_then(|&i| self.components.get(i))
                .and_then(Option::as_ref)
                .filter(|entry| {
                    self.scale == graph.scale
                        && !block
                            .columns
                            .iter()
                            .any(|&i| affected.get(i) == Some(&true))
                        && entry.matches(graph, x, &block)
                });
            let computed = cached.is_none().then(|| {
                workspace.analyze(
                    graph,
                    &block.columns,
                    &block.edges,
                    publish.is_some(),
                    publish.is_some(),
                )
            });
            let summary = cached
                .map(|entry| &entry.result)
                .or(computed.as_ref())
                .unwrap();
            count += summary.count;
            if let Some((_, output)) = &mut publish {
                for (&i, &can_move) in block.columns.iter().zip(&summary.mobile) {
                    mobile[i] = can_move;
                }
                dependent.extend(summary.dependent.iter().map(|&i| block.edges[i]));
                if let Some(&first) = block.columns.first() {
                    output.components[first] = Some(match cached {
                        Some(entry) => Arc::clone(entry),
                        None => Arc::new(CachedComponent {
                            values: block.columns.iter().map(|&i| x[i]).collect(),
                            columns: block.columns,
                            edges: block
                                .edges
                                .iter()
                                .map(|&i| {
                                    let edge = &graph.edges[i];
                                    (edge.constraint.relation.clone(), edge.parameters.clone())
                                })
                                .collect(),
                            result: computed.unwrap(),
                        }),
                    });
                }
            }
        }
        if let Some((axes, _)) = publish {
            assign_mobility(graph.sketch, &mobile, axes);
            dependent.sort_unstable();
        }
        (count, diagnose_dependent_rows(graph, x, &dependent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_rank_and_mobility_across_edits_to_a_coupled_assembly() {
        let source = "sketch assemblies
    grid 5
    point A, B, C, D, E, F, G, H, Free
    line Rail = A -- B
    line Rise = B -- C
    construction line Track = A -- D
    line OtherRail = E -- F
    line OtherRise = F -- G
    construction line OtherTrack = E -- H
    circle Ring, OtherRing
    constrain
        A = origin
        D = (0, 20)
        distance B Track = -10
        horizontal Rail
        perpendicular Rail Rise
        C.y = 5
        snap B, C
        Ring.center = midpoint(A, C)
        Ring.radius = 2
        E = (30, 0)
        H = (30, 20)
        distance F OtherTrack = -10
        horizontal OtherRail
        perpendicular OtherRail OtherRise
        G.y = 5
        G.y = 5
        snap F, G
        OtherRing.center = midpoint(E, G)
        OtherRing.radius = 2
        Free.y = 12
";
        let first = parse(source).unwrap();
        let second =
            parse(&source.replace("distance B Track = -10", "distance B Track = -15")).unwrap();
        let third = parse(&source.replace(
            "        E = (30, 0)",
            "        # other assembly\n        E = (30, 0)",
        ))
        .unwrap();
        let initial = solve(&first);
        let warm = incremental::refine(&first, &second, &initial, &RankCache::default(), &|| false)
            .expect("first edit builds the rank cache");
        let updated = incremental::refine(&second, &third, &warm.report, &warm.rank, &|| false)
            .expect("second edit reuses rank");
        let retained = warm.rank.components[8].as_ref().unwrap();
        assert!(retained.columns.len() >= 8);
        assert!(Arc::ptr_eq(
            retained,
            updated.rank.components[8].as_ref().unwrap()
        ));
        assert!(!Arc::ptr_eq(
            warm.rank.components[0].as_ref().unwrap(),
            updated.rank.components[0].as_ref().unwrap()
        ));
        let mut mobility = SketchMobility::default();
        let fresh = solve_until(&third, &|| false, Some(&mut mobility)).unwrap();
        assert_eq!(updated.report.status, SolveStatus::Underdetermined);
        assert_eq!(updated.report.status, fresh.status);
        assert_eq!(updated.report.degrees_of_freedom, Some(1));
        assert_eq!(updated.report.degrees_of_freedom, fresh.degrees_of_freedom);
        assert_eq!(updated.mobility.points, mobility.points);
        assert_eq!(updated.mobility.points[8], [true, false]);
        assert_eq!(updated.mobility.circles, mobility.circles);
        let diagnostics = |report: &SolveReport| {
            report
                .diagnostics
                .iter()
                .map(|d| (d.code, d.line))
                .collect::<Vec<_>>()
        };
        assert_eq!(diagnostics(&updated.report), diagnostics(&fresh));
        assert_ne!(diagnostics(&updated.report), diagnostics(&warm.report));
    }
}
