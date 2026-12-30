use geomera::{Boundary, LineStyle, PathEdge, SolveStatus, parse, solve};
use rstest::rstest;
use std::f64::consts::{FRAC_PI_2, PI};

fn solve_source(source: &str) -> geomera::SolveReport {
    solve(&parse(source).expect("the source should parse"))
}

fn feasible(source: &str) -> geomera::Geometry {
    let report = solve_source(source);
    assert!(report.status.is_feasible(), "{report:?}");
    report.geometry.unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

#[test]
fn signed_sweep_radius_and_midpoint_infer_a_major_arc() {
    let geometry = feasible(
        "sketch major
  construction point O
  point A, B, M
  construction arc Major = A --- B around O
  constrain
    O = origin
    A = (4, 0)
    Major.sweep = 270
    Major.diameter = 8
    M = midpoint(Major)",
    );
    let arc = &geometry.arcs[0];
    assert!(arc.construction);
    assert_eq!(arc.style, LineStyle::Dashed);
    close(arc.radius, 4.0);
    close(arc.sweep, -3.0 * FRAC_PI_2);
    close(geometry.points[arc.end].position.x, 0.0);
    close(geometry.points[arc.end].position.y, 4.0);
    close(geometry.points[3].position.x, -8.0_f64.sqrt());
    close(geometry.points[3].position.y, -8.0_f64.sqrt());
}

#[test]
fn unconstrained_direction_can_offer_both_arc_sweeps() {
    let source = "sketch two_sweeps
  point A, B, O
  arc Cap = A -- B around O
  constrain
    fix Cap = (4, 0) -- (0, 4) around (0, 0)";
    let report = solve_source(source);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let sweeps: Vec<_> = report
        .geometry
        .iter()
        .chain(&report.alternatives)
        .map(|geometry| geometry.arcs[0].sweep)
        .collect();
    assert_eq!(sweeps.len(), 2);
    assert!(sweeps.iter().any(|sweep| (sweep - FRAC_PI_2).abs() < 1e-6));
    assert!(
        sweeps
            .iter()
            .any(|sweep| (sweep + 3.0 * FRAC_PI_2).abs() < 1e-6)
    );
    let legacy = source.replace("around O", "around O clockwise");
    assert!(parse(&legacy).unwrap_err().message.contains("Cap.sweep"));
}

#[rstest]
#[case::small(1e-6)]
#[case::centimeter(0.01)]
#[case::large(1e8)]
fn fixed_radial_coordinates_supply_scale_without_a_radius_dimension(#[case] radius: f64) {
    let source = format!(
        "sketch arc_scale
  point A, B, O
  arc Cap = A -- B around O
  constrain
    O = origin
    A = ({radius}, 0)
    Cap.sweep = -90",
    );
    let report = solve_source(&source);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    let geometry = report.geometry.unwrap();
    let end = geometry.points[geometry.arcs[0].end].position;
    close(end.x / radius, 0.0);
    close(end.y / radius, 1.0);
}

#[test]
fn arc_lengths_compare_with_lines_and_arcs_and_chords_use_endpoints() {
    let geometry = feasible(
        "sketch measures
  point A, B, O, C, D, Q, S, T
  arc First = A -- B around O
  arc Second = C -- D around Q
  line Reference = S -- T
  circle H
  constrain
    O = origin
    A = (4, 0)
    C = (0, 12)
    Q = (0, 8)
    S = (0, 20)
    T = (4, 20)
    H.center = (20, 0)
    First.sweep = -90
    Second.sweep = 180
    H.radius = First.radius
    Second.radius = H.radius
    length First = 1.5707963267948966 * length Reference
    length Second = length First + 6.283185307179586
    distance First.start First.end = 5.656854249492381",
    );
    close(geometry.arcs[0].sweep, FRAC_PI_2);
    close(geometry.arcs[1].sweep, -PI);
    close(geometry.arcs[1].radius, 4.0);
    close(geometry.circles[0].radius, 4.0);
}

#[test]
fn arc_incidence_distinguishes_a_bounded_arc_from_its_support() {
    let setup = "sketch incidence
  point A, B, O, P
  arc Cap = A -- B around O
  constrain
    fix Cap = (4, 0) -- (0, 4) around (0, 0)
    Cap.sweep = -90
    P = (-4, 0)
";
    assert!(
        solve_source(&format!("{setup}    on P Cap"))
            .geometry
            .is_none()
    );
    let geometry = feasible(&format!("{setup}    on P Cap.support"));
    close(geometry.arcs[0].radius, 4.0);
    let endpoint = setup.replace("P = (-4, 0)", "P = (4, 0)");
    assert!(
        solve_source(&format!("{endpoint}    on P Cap"))
            .status
            .is_feasible()
    );
}

#[test]
fn tangency_and_contact_angle_use_the_sweep_at_named_points() {
    let setup = "sketch tangent
  point A, B, O, L, R, P
  line Edge = L -- R
  arc Cap = A -- B around O
  circle H
  constrain
    fix Cap = (4, 0) -- (-4, 0) around (0, 0)
    fix Edge = (-8, 4) -- (8, 4)
    H.center = (0, 7)
    H.radius = 3
    P = (0, 4)
    tangent Edge Cap right at P
    angle Edge Cap at P = 180
    tangent Cap H external at P
";
    assert!(solve_source(setup).status.is_feasible());
    let clockwise = format!("{setup}    Cap.sweep = 180");
    assert!(solve_source(&clockwise).geometry.is_none());

    let setup = "sketch internal
  point A, B, O, C, D, Q, P
  arc Outer = A -- B around O
  arc Inner = C -- D around Q
  constrain
    fix Outer = (4, 0) -- (0, 4) around (0, 0)
    fix Inner = (4, 0) -- (2, 2) around (2, 0)
    P = Outer.start
    Inner.start = P
    tangent Outer Inner internal at P
    angle Outer Inner at P = 0";
    assert!(solve_source(setup).status.is_feasible());
}

#[test]
fn arc_symmetry_concentricity_and_clearance_use_selected_branches() {
    let setup = "sketch mirror
  point A, B, O, C, D, Q, U, V
  arc Upper = A -- B around O
  arc Lower = C -- D around Q
  line Baseline = U -- V
  circle Inner
  constrain
    fix Upper = (4, 0) -- (-4, 0) around (0, 0)
    fix Baseline = (-6, 6) -- (6, 6)
    Inner.radius = 2
    Inner.center = Lower.center
    symmetric Upper Lower about x_axis
    gap Baseline Upper right = 2
";
    let geometry = feasible(setup);
    close(geometry.arcs[1].sweep, -PI);
    close(geometry.circles[0].center.x, 0.0);
    close(geometry.circles[0].center.y, 0.0);
    assert!(
        solve_source(&format!("{setup}    gap Baseline Lower right = 2"))
            .geometry
            .is_none()
    );
    let supported = format!("{setup}    gap Baseline Lower.support right = 2");
    assert!(solve_source(&supported).status.is_feasible());
    let incompatible = format!("{setup}    Lower.sweep = -180");
    assert!(!solve_source(&incompatible).status.is_feasible());
}

#[test]
fn concentric_gap_requires_a_shared_ray_for_bounded_arcs() {
    let setup = "sketch concentric
  point A, B, C, D, O
  arc Outer = A -- B around O
  arc Inner = C -- D around O
  constrain
    fix Outer = (4, 0) -- (0, 4) around (0, 0)
    fix Inner = (-2, 0) -- (0, -2) around (0, 0)
    Outer.sweep = -90
    Inner.sweep = -90
";
    let blocked = format!("{setup}    gap Outer Inner internal = 2");
    assert!(solve_source(&blocked).geometry.is_none());
    for relation in [
        "gap Outer.support Inner internal = 2",
        "gap Outer Inner.support internal = 2",
        "gap Outer.support Inner.support internal = 2",
        "gap supporting Outer Inner internal = 2",
    ] {
        assert!(
            solve_source(&format!("{setup}    {relation}"))
                .status
                .is_feasible()
        );
    }
    let shared_endpoint = blocked.replace("(-2, 0) -- (0, -2)", "(0, 2) -- (-2, 0)");
    assert!(solve_source(&shared_endpoint).status.is_feasible());
}

#[test]
fn ambiguous_legacy_support_is_rejected_instead_of_rebound() {
    let source = "sketch qualifiers
  point A, B, C, D, O
  line right = A -- B
  arc Cap = C -- D around O
  constrain
    gap supporting Cap right = 3";
    assert!(parse(source).is_ok());
    let with_name = source.replace("  arc Cap", "  line supporting = A -- B\n  arc Cap");
    let error = parse(&with_name).unwrap_err();
    assert!(error.message.contains("ambiguous 'supporting'"));
    let explicit = with_name.replace("supporting Cap right", "Cap.support right");
    assert!(parse(&explicit).is_ok());
}

#[test]
fn tangency_extends_only_the_operands_marked_support() {
    let source = "sketch support
  point A, B, C, D, O
  line Base = A -- B
  arc Cap = C -- D around O
  constrain
    fix Base = (1, -2) -- (3, -2)
    fix Cap = (2, 0) -- (0, 2) around (0, 0)
    Cap.sweep = -90
";
    for relation in ["tangent Base.support Cap", "tangent Base Cap.support"] {
        assert!(
            !solve_source(&format!("{source}    {relation}"))
                .status
                .is_feasible()
        );
    }
    for relation in [
        "tangent Base.support Cap.support",
        "tangent supporting Base Cap",
    ] {
        assert!(
            solve_source(&format!("{source}    {relation}"))
                .status
                .is_feasible()
        );
    }
}

#[test]
fn bounded_gap_qualifier_does_not_reserve_the_name_supporting() {
    let geometry = feasible(
        "sketch keyword_name
  point A, B
  line supporting = A -- B
  circle H
  constrain
    fix supporting = (0, 0) -- (7, 0)
    H.center = (0, -5)
    H.radius = 2
    gap supporting H right = 3",
    );
    close(geometry.circles[0].radius, 2.0);
}

#[test]
fn explicit_endpoint_coincidence_welds_an_arc_to_a_line() {
    let setup = "sketch half
  point A, B, O, C, D
  arc Cap = A -- B around O
  line Chord = D -- C
  constrain
    fix Cap = (4, 0) -- (-4, 0) around (0, 0)
";
    let unwelded = feasible(&format!("{setup}    fix Chord = (-4, 0) -- (4, 0)"));
    assert!(unwelded.profiles.is_empty());
    let geometry = feasible(&format!(
        "{setup}    C = Cap.start
    D = Cap.end"
    ));
    let [profile] = geometry.profiles.as_slice() else {
        panic!("expected one closed profile, got {:?}", geometry.profiles);
    };
    let Boundary::Path { edges } = &profile.boundary else {
        panic!("expected a mixed path, got {:?}", profile.boundary);
    };
    assert_eq!(edges.len(), 2);
    assert!(
        edges
            .iter()
            .any(|edge| matches!(edge, PathEdge::Arc { arc: 0, .. }))
    );
    assert!(
        edges
            .iter()
            .any(|edge| matches!(edge, PathEdge::Line { line: 0, .. }))
    );
}

#[test]
fn invalid_arc_operands_and_proven_geometric_contradictions_are_diagnostic() {
    let setup = "sketch invalid
  point A, B, O
  arc Cap = A -- B around O
  constrain
";
    for relation in [
        "Cap.sweep = 0",
        "Cap.sweep = -360",
        "Cap.sweep = 360",
        "Cap.radius = -2",
        "A = midpoint(B)",
        "fix Cap = (8, 0) -- (0, 4) around (0, 0)",
    ] {
        let diagnostic = parse(&format!("{setup}    {relation}")).unwrap_err();
        assert_eq!(diagnostic.line, Some(5), "{relation}");
    }
    for relations in [
        "A = B",
        "A = origin
    O = origin
    B = (0, 4)",
        "A = (8, 0)
    B = (0, 4)
    O = origin",
        "A = (1, 0)
    B = (1.000000005, 0)
    O = origin",
        "Cap.radius = 2
    Cap.diameter = 8",
        "Cap.sweep = 90
    Cap.sweep = 180",
    ] {
        let report = solve_source(&format!("{setup}    {relations}"));
        assert_eq!(
            report.status,
            SolveStatus::Inconsistent,
            "{relations}: {report:?}"
        );
    }
    let open = solve_source(&format!(
        "{setup}    O = origin
    A = (4, 0)"
    ));
    assert_eq!(open.status, SolveStatus::Underdetermined);
    assert_eq!(open.degrees_of_freedom, Some(1));
}
