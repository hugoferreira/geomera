use super::*;
use rstest::rstest;

const COUPLED: &str = "sketch coupled_curves
    units mm
    param w = 0.7071067811865476
    point O, A, B
    point S, U, V, W, P, Q, R
    point M, F, J, K
    point H, HX, HY, G, I
    construction ellipse Guide = O axes A B
    ellipse Rim = Guide from A to B
    line Base = O -- A
    line Side = B -- O
    spline Nose = controls U, V, W degree 2 weights 1, w, 1 knots 0, 0, 0, 1, 1, 1
    construction spline Part = Nose from P to Q
    line Foot = S -- U
    line Flank = W -- S
    parabola Mirror = M focus F from J to K
    line Chord = K -- J
    hyperbola Section = H axes HX HY from G to I
    line Cap = I -- G
    reference nose_area = area Nose
    constrain
        O = (-8, 0)
        B = (-8, 2)
        horizontal Base
        distance O A along X >= 1
        Guide.major = 4
        Rim.sweep = -90
        S = origin
        U = (2, 0)
        V = (2, 2)
        W = (0, 2)
        on P Nose at 0.25
        on Q Nose at 0.75
        on R Part at 0.5
        M = (8, 0)
        F = (8, 1)
        J.x = 6
        K.x = 10
        H = (16, 0)
        HX = (19, 0)
        HY = (16, 2)
        G.y = -2
        I.y = 2
    render
        hatch Rim spacing 0.25
        hatch Nose spacing 0.25
        hatch Mirror spacing 0.25
        hatch Section spacing 0.25
";

fn diagnostics(report: &SolveReport) -> Vec<(&str, Option<usize>)> {
    report
        .diagnostics
        .iter()
        .map(|item| (item.code, item.line))
        .collect()
}

fn compare(scoped: &SolveReport, fresh: &SolveReport) {
    assert_eq!(
        scoped.status,
        SolveStatus::Solved,
        "{:?}",
        scoped.diagnostics
    );
    assert_eq!(scoped.status, fresh.status, "{:?}", fresh.diagnostics);
    assert_eq!(scoped.degrees_of_freedom, fresh.degrees_of_freedom);
    assert_eq!(diagnostics(scoped), diagnostics(fresh));
    assert_eq!(scoped.alternatives.len(), fresh.alternatives.len());
    let (scoped, fresh) = (
        scoped.geometry.as_ref().unwrap(),
        fresh.geometry.as_ref().unwrap(),
    );
    for (a, b) in scoped.points.iter().zip(&fresh.points) {
        assert!(a.position.minus(b.position).norm() < 1e-6, "{a:?} {b:?}");
    }
    for (a, b) in scoped.curves.iter().zip(&fresh.curves) {
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert!(
                a.point_at(t).minus(b.point_at(t)).norm() < 1e-6,
                "{a:?} {b:?}"
            );
        }
    }
    assert_eq!(scoped.profiles.len(), 4);
    assert_eq!(scoped.profiles.len(), fresh.profiles.len());
    for (a, b) in scoped.profiles.iter().zip(&fresh.profiles) {
        assert!((a.area(scoped) - b.area(fresh)).abs() < 1e-6);
        assert!((a.perimeter(scoped) - b.perimeter(fresh)).abs() < 1e-6);
    }
    assert_eq!(scoped.hatch_regions, fresh.hatch_regions);
    let strokes = |g| crate::hatch_strokes(g, 0.0);
    let (a, b) = (strokes(scoped), strokes(fresh));
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        for (a, b) in a.iter().zip(b) {
            assert!(a.minus(*b).norm() < 1e-6);
        }
    }
}

#[rstest]
#[case("Guide.major = 4", "Guide.major = 4.5", 0..3)]
#[case("F = (8, 1)", "F = (8, 1.3)", 10..14)]
#[case("HX = (19, 0)", "HX = (19.4, 0)", 14..19)]
#[case("0.7071067811865476", "0.8", 3..10)]
#[case("0, 0, 0, 1, 1, 1", "0, 0, 0, 2, 2, 2", 3..10)]
#[case("Part = Nose from P to Q", "Part = Nose from Q to P", 3..10)]
fn numerical_curve_edits_match_fresh_solves_and_keep_other_components_exact(
    #[case] old: &str,
    #[case] new: &str,
    #[case] active_points: std::ops::Range<usize>,
) {
    let previous = parse(COUPLED).unwrap();
    let revised = parse(&COUPLED.replace(old, new)).unwrap();
    let before = solve(&previous);
    assert_eq!(
        before.status,
        SolveStatus::Solved,
        "{:?}",
        before.diagnostics
    );
    let refined = refine(&previous, &revised, &before, &RankCache::default(), &|| {
        false
    })
    .expect("curve edit should refine its component");
    let mut mobility = SketchMobility::default();
    let fresh = solve_until(&revised, &|| false, Some(&mut mobility)).unwrap();
    compare(&refined.report, &fresh);
    assert_eq!(refined.mobility.points, mobility.points);
    assert_eq!(refined.mobility.curve_sweeps, mobility.curve_sweeps);
    let before = before.geometry.unwrap();
    let after = refined.report.geometry.unwrap();
    for (i, (a, b)) in before.points.iter().zip(after.points).enumerate() {
        if !active_points.contains(&i) {
            assert_eq!(a.position, b.position);
        }
    }
}

#[test]
fn inserted_ellipse_sweep_retains_a_later_trims_two_branches() {
    let old = "sketch shifted_sweeps
    point O, A, B, C, P, Q
    construction ellipse First = O axes A B
    construction ellipse Spare = O axes A B
    construction ellipse Second = C axes P Q
    ellipse Rim = Second from P to Q
    constrain
        O = origin
        A = (4, 0)
        B = (0, 2)
        C = (16, 0)
        P = (20, 0)
        Q = (16, 2)";
    let new = old.replace("Spare = O axes A B", "Spare = First from A to B");
    let new = format!("{new}\n        Spare.sweep = -90");
    let previous = parse(old).unwrap();
    let revised = parse(&new).unwrap();
    let before = solve(&previous);
    let fresh = solve(&revised);
    let refined = refine(&previous, &revised, &before, &RankCache::default(), &|| {
        false
    })
    .unwrap();
    let sweeps = |report: &SolveReport| {
        let mut sweeps: Vec<_> = report
            .geometry
            .iter()
            .chain(&report.alternatives)
            .map(|g| {
                let CurveShape::Ellipse { sweep, .. } = g.curves[3].shape else {
                    unreachable!()
                };
                (sweep.to_degrees().round() as i32, sweep.to_bits())
            })
            .collect();
        sweeps.sort_unstable();
        sweeps
    };
    assert_eq!(refined.report.status, fresh.status);
    assert_eq!(refined.report.degrees_of_freedom, Some(0));
    assert_eq!(sweeps(&refined.report), sweeps(&before));
    assert_eq!(
        sweeps(&fresh)
            .iter()
            .map(|(angle, _)| *angle)
            .collect::<Vec<_>>(),
        [-270, 90]
    );
}

#[test]
fn curve_metadata_edits_refresh_labels_ranges_and_profile_membership() {
    let source = include_str!("../../../examples/elliptic-trim.geom");
    let mut preview = PreviewSolver::default();
    let original = preview.solve(parse(source).unwrap());
    let renamed = format!("# New comment\n{}", source.replace("Rim", "Rounding"));
    let updated = preview.solve(parse(&renamed).unwrap());
    let a = original.geometry.as_ref().unwrap();
    let b = updated.geometry.as_ref().unwrap();
    assert_eq!(a.curves[1].shape, b.curves[1].shape);
    assert_eq!(b.curves[1].name, "Rounding");
    assert_eq!(
        diagnostics(&updated),
        diagnostics(&solve(&parse(&renamed).unwrap()))
    );
    let hidden = renamed
        .replace("    ellipse Rounding", "    construction ellipse Rounding")
        .replace("        hatch Rounding spacing 0.25 angle 0", "");
    let hidden = preview.solve(parse(&hidden).unwrap());
    assert!(hidden.geometry.as_ref().unwrap().curves[1].construction);
    assert!(hidden.geometry.as_ref().unwrap().profiles.is_empty());
}

#[test]
#[ignore = "release timing probe"]
fn coupled_curve_preview_timings() {
    use std::hint::black_box;
    use std::time::Instant;

    const EDITS: usize = 40;
    type Pass = (f64, f64);
    for (label, edit) in [
        (
            "ellipse axis",
            COUPLED.replace("Guide.major = 4", "Guide.major = 4.5"),
        ),
        (
            "spline weight",
            COUPLED.replace("0.7071067811865476", "0.8"),
        ),
    ] {
        let sources = [COUPLED, &edit];
        let run = |incremental| -> Pass {
            let mut preview = PreviewSolver::default();
            preview.solve(parse(COUPLED).unwrap());
            // Warm the retained rank and mobility blocks before timing alternation.
            if incremental {
                preview.solve(parse(&edit).unwrap());
                preview.solve(parse(COUPLED).unwrap());
            }
            let mut solve_time = std::time::Duration::ZERO;
            let start = Instant::now();
            for step in 1..=EDITS {
                let (sketch, mut map) = crate::parse_with_source_map(sources[step % 2]).unwrap();
                let solve_start = Instant::now();
                if incremental {
                    let report = preview.solve(sketch);
                    preview.populate_source_mobility(&mut map);
                    solve_time += solve_start.elapsed();
                    assert_eq!(black_box(report.degrees_of_freedom), Some(0));
                } else {
                    let mut mobility = SketchMobility::default();
                    let report = solve_until(&sketch, &|| false, Some(&mut mobility)).unwrap();
                    map.mobility = mobility;
                    solve_time += solve_start.elapsed();
                    assert_eq!(black_box(report.degrees_of_freedom), Some(0));
                }
                black_box(map);
            }
            let per_edit =
                |duration: std::time::Duration| duration.as_secs_f64() * 1000.0 / EDITS as f64;
            (per_edit(solve_time), per_edit(start.elapsed()))
        };
        let mut fresh = Vec::new();
        let mut scoped = Vec::new();
        for run_index in 0..5 {
            if run_index % 2 == 0 {
                fresh.push(run(false));
                scoped.push(run(true));
            } else {
                scoped.push(run(true));
                fresh.push(run(false));
            }
        }
        let median = |results: Vec<Pass>, stage: fn(Pass) -> f64| {
            let mut values: Vec<_> = results.into_iter().map(stage).collect();
            values.sort_by(f64::total_cmp);
            values[values.len() / 2]
        };
        for (path, result) in [("fresh", fresh), ("scoped", scoped)] {
            println!(
                "{label}, {path}: solve {:.3} ms, preview {:.3} ms",
                median(result.clone(), |(solve, _)| solve),
                median(result, |(_, preview)| preview)
            );
        }
    }
}
