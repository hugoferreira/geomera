mod support;

use geomera::{Boundary, LineStyle, PathEdge, SolveStatus, parse, solve};
use rstest::rstest;
use std::f64::consts::{FRAC_PI_2, PI};
use support::solve_source;

fn feasible(source: &str) -> geomera::Geometry {
    let report = solve_source(source);
    assert!(report.status.is_feasible(), "{report:?}");
    report.geometry.unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

#[rstest]
#[case(-270, 10, false, true)]
#[case(270, -10, false, true)]
#[case(-270, 10, true, false)]
fn along_enforces_order_and_direction_on_major_guides(
    #[case] sweep: i32,
    #[case] y: i32,
    #[case] reverse: bool,
    #[case] expected: bool,
) {
    let endpoints = if reverse { "D -- B" } else { "B -- D" };
    let source = format!(
        "sketch portion
    point A, B, C, D, O
    arc Part = {endpoints}
    constrain
        along Part Guide
        A = (10, 0)
        B = (0, {y})
        D = (-10, 0)
        O = origin
        Guide.sweep = {sweep}
    construction arc Guide = A -- C around O"
    );
    let report = solve_source(&source);
    assert_eq!(report.status.is_feasible(), expected, "{report:?}");
    if let Some(geometry) = report.geometry {
        assert_eq!(report.status, SolveStatus::Solved);
        assert!(report.alternatives.is_empty());
        close(geometry.arcs[0].sweep, (y as f64).signum() * FRAC_PI_2);
        assert_eq!(geometry.arcs[0].center, geometry.arcs[1].center);
    }
}

#[test]
fn along_can_infer_centers_through_a_chain_and_use_guide_endpoints() {
    let source = "sketch chain
    point A, B, C, D, O
    arc Inner = A -- B
    arc Outer = A -- C
    construction arc Guide = A -- D around O
    constrain
        along Inner Outer
        along Outer Guide
        A = (10, 0)
        B = (0, 10)
        C = (-10, 0)
        O = origin
        Guide.sweep = -270";
    let report = solve_source(source);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    assert!(report.alternatives.is_empty());
    let geometry = report.geometry.unwrap();
    assert!(geometry.arcs.iter().all(|arc| arc.center == 4));
    close(geometry.arcs[0].sweep, FRAC_PI_2);
    close(geometry.arcs[1].sweep, PI);
}

#[rstest]
#[case(0, true)]
#[case(1, false)]
fn along_honors_an_explicit_center(#[case] center_x: i32, #[case] expected: bool) {
    let source = format!(
        "sketch center
    point A, B, C, O, Center
    arc Part = A -- B around Center
    construction arc Guide = A -- C around O
    constrain
        A = (10, 0)
        B = (0, 10)
        O = origin
        Center = ({center_x}, 0)
        Guide.sweep = -180
        along Part Guide"
    );
    let report = solve_source(&source);
    assert_eq!(report.status.is_feasible(), expected, "{report:?}");
    if let Some(geometry) = report.geometry {
        close(geometry.arcs[0].sweep, FRAC_PI_2);
    }
}

#[rstest]
#[case("", "", 3, "needs 'around CENTER' or an 'along' guide")]
#[case("", "        along A1 B1\n        along B1 A1", 3, "A1 -> B1 -> A1")]
#[case(
    " around O",
    "        prefer along A1 B1",
    6,
    "'along' is a hard constraint"
)]
#[case("", "        prefer along A1 B1", 6, "'along' is a hard constraint")]
#[case(" around O", "        along A1 A1", 6, "two distinct entities")]
#[case(
    " around O",
    "        along A1 B1.support",
    6,
    "requires bounded lines or arcs"
)]
#[case(" around O", "        along A1 P", 6, "declared line or arc named 'P'")]
fn along_reports_missing_centers_or_invalid_guides(
    #[case] center: &str,
    #[case] constraints: &str,
    #[case] line: usize,
    #[case] message: &str,
) {
    let center_b = if constraints.contains("along B1 A1") {
        ""
    } else {
        " around O"
    };
    let source = format!(
        "sketch invalid\n    point P, Q, R, O\n    arc A1 = P -- Q{center}\n    arc B1 = P -- R{center_b}\n    constrain\n{constraints}"
    );
    let error = parse(&source).unwrap_err();
    assert_eq!(error.line, Some(line));
    assert!(error.message.contains(message), "{error}");
}

#[test]
fn multiple_guides_require_an_explicit_center() {
    let source = "sketch multiple
    point P, Q, R, O
    arc Part = P -- Q
    arc First = P -- R around O
    arc Second = P -- R around O
    constrain
        along Part First
        along Part Second";
    let error = parse(source).unwrap_err();
    assert_eq!(error.line, Some(8));
    assert!(error.message.contains("has multiple guides"));
    assert!(parse(&source.replace("Part = P -- Q", "Part = P -- Q around O")).is_ok());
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

#[rstest]
#[case("A -- B", FRAC_PI_2)]
#[case("B -- A", 3.0 * FRAC_PI_2)]
fn default_arc_travels_counterclockwise_in_endpoint_order(
    #[case] endpoints: &str,
    #[case] sweep: f64,
) {
    let source = format!(
        "sketch directed_arc
    point A, B, O
    arc Cap = {endpoints} around O
    constrain
        A = (4, 0)
        B = (0, 4)
        O = origin"
    );
    let report = solve_source(&source);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    assert!(report.alternatives.is_empty());
    close(report.geometry.unwrap().arcs[0].sweep, sweep);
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
    First.length = 1.5707963267948966 * Reference.length
    Second.length = First.length + 6.283185307179586
    distance(First.start, First.end) = 5.656854249492381",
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
    Cap = (4, 0) -- (0, 4) around (0, 0)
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
    Cap = (4, 0) -- (-4, 0) around (0, 0)
    Edge = (-8, 4) -- (8, 4)
    H.center = (0, 7)
    H.radius = 3
    P = (0, 4)
    tangent Edge Cap right at P
    angle(Edge, Cap, P) = 180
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
    Outer = (4, 0) -- (0, 4) around (0, 0)
    Inner = (4, 0) -- (2, 2) around (2, 0)
    P = Outer.start
    Inner.start = P
    tangent Outer Inner internal at P
    angle(Outer, Inner, P) = 0";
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
    Upper = (4, 0) -- (-4, 0) around (0, 0)
    Baseline = (-6, 6) -- (6, 6)
    Inner.radius = 2
    Inner.center = Lower.center
    symmetric Upper Lower about X
    gap(Baseline, Upper, right) = 2
";
    let geometry = feasible(setup);
    close(geometry.arcs[1].sweep, -PI);
    close(geometry.circles[0].center.x, 0.0);
    close(geometry.circles[0].center.y, 0.0);
    assert!(
        solve_source(&format!("{setup}    gap(Baseline, Lower, right) = 2"))
            .geometry
            .is_none()
    );
    let supported = format!("{setup}    gap(Baseline, Lower.support, right) = 2");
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
    Outer = (4, 0) -- (0, 4) around (0, 0)
    Inner = (-2, 0) -- (0, -2) around (0, 0)
    Outer.sweep = -90
    Inner.sweep = -90
";
    let blocked = format!("{setup}    gap(Outer, Inner, internal) = 2");
    assert!(solve_source(&blocked).geometry.is_none());
    for relation in [
        "gap(Outer.support, Inner, internal) = 2",
        "gap(Outer, Inner.support, internal) = 2",
        "gap(Outer.support, Inner.support, internal) = 2",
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
fn supporting_is_an_ordinary_name_and_old_qualifiers_are_rejected() {
    let source = "sketch qualifiers
  point A, B, C, D, O
  line right = A -- B
  arc Cap = C -- D around O
  constrain
    gap(supporting, Cap, right) = 3";
    for relation in [
        "gap(supporting, Cap, right) = 3",
        "on C supporting right",
        "tangent supporting right Cap",
    ] {
        assert!(parse(&source.replace("gap(supporting, Cap, right) = 3", relation)).is_err());
    }
    let with_name = source.replace("  arc Cap", "  line supporting = A -- B\n  arc Cap");
    assert!(parse(&with_name).is_ok());
    let explicit = source.replace("supporting, Cap, right", "right, Cap.support, right");
    assert!(parse(&explicit).is_ok());
}

#[test]
fn tangency_extends_only_the_operands_marked_support() {
    let source = "sketch support
  point A, B, C, D, O
  line Base = A -- B
  arc Cap = C -- D around O
  constrain
    Base = (1, -2) -- (3, -2)
    Cap = (2, 0) -- (0, 2) around (0, 0)
    Cap.sweep = -90
";
    for relation in ["tangent Base.support Cap", "tangent Base Cap.support"] {
        assert!(
            !solve_source(&format!("{source}    {relation}"))
                .status
                .is_feasible()
        );
    }
    assert!(
        solve_source(&format!("{source}    tangent Base.support Cap.support"))
            .status
            .is_feasible()
    );
}

#[test]
fn bounded_gap_qualifier_does_not_reserve_the_name_supporting() {
    let geometry = feasible(
        "sketch keyword_name
  point A, B
  line supporting = A -- B
  circle H
  constrain
    supporting = (0, 0) -- (7, 0)
    H.center = (0, -5)
    H.radius = 2
    gap(supporting, H, right) = 3",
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
    Cap = (4, 0) -- (-4, 0) around (0, 0)
";
    let unwelded = feasible(&format!("{setup}    Chord = (-4, 0) -- (4, 0)"));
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
        "Cap = (8, 0) -- (0, 4) around (0, 0)",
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

#[rstest]
#[case(-270, "A P", true)]
#[case(-270, "P B", true)]
#[case(-270, "B P", false)]
#[case(-270, "P Q", false)]
#[case(90, "A P", false)]
#[case(270, "A B", true)]
#[case(270, "B A", false)]
fn strict_order_follows_the_bounded_signed_sweep(
    #[case] sweep: i32,
    #[case] order: &str,
    #[case] feasible: bool,
) {
    let b = if sweep == 270 { "(0, 5)" } else { "(0, -5)" };
    let source = format!(
        "sketch arc_order
    point O, A, B, P, Q
    arc Cap = A -- B around O
    constrain
        O = origin
        A = (5, 0)
        B = {b}
        P = (0, 5)
        Q = (0, 5)
        Cap.sweep = {sweep}
        before {order} on Cap"
    );
    let report = solve_source(&source);
    assert_eq!(report.status.is_feasible(), feasible, "{report:?}");
}

#[test]
fn sweep_bounds_select_the_clockwise_branch_without_a_new_equality() {
    let source = "sketch sweep_bound
    point A, B, O
    arc Cap = A -- B around O
    constrain
        O = origin
        A = (5, 0)
        B = (0, -5)
        Cap.sweep >= 30
        Cap.sweep <= 120";
    let report = solve_source(source);
    assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
    assert_eq!(report.degrees_of_freedom, Some(0));
    let arc = &report.geometry.unwrap().arcs[0];
    assert!((arc.sweep.to_degrees() + 90.0).abs() < 1e-6);
    assert!(report.alternatives.is_empty());
}

#[test]
fn explicitly_coincident_points_cannot_be_strictly_ordered() {
    let source = "sketch order_conflict
    point O, A, B, P, Q
    arc Cap = A -- B around O
    constrain
        O = origin
        A = (5, 0)
        B = (0, 5)
        P = A
        Q = P
        before P Q on Cap";
    let report = solve_source(source);
    assert_eq!(report.status, SolveStatus::Inconsistent);
    assert_eq!(report.diagnostics[0].line, Some(10));
}

#[rstest]
#[case("Cap.sweep >= 360")]
#[case("Cap.sweep <= -360")]
#[case("Cap.sweep >= 0\n        Cap.sweep <= 0")]
fn bounds_excluding_all_valid_sweeps_are_inconsistent(#[case] bounds: &str) {
    let sketch = parse(&format!(
        "sketch impossible_sweep
    point A, B, O
    arc Cap = A -- B around O
    constrain
        {bounds}"
    ))
    .unwrap();
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Inconsistent);
    assert!(report.diagnostics[0].line.is_some());
}

#[rstest]
#[case("(2, 0)", "(0, 2)", "", "", Some(FRAC_PI_2))]
#[case("(0, 2)", "(0, -2)", "", "", Some(PI))]
#[case("(0, -2)", "(2, 0)", "", "", Some(FRAC_PI_2))]
#[case("(0, 2)", "(2, 0)", "", "", Some(3.0 * FRAC_PI_2))]
#[case("(2, 0)", "(0, 2)", "Guide.sweep = 180", "", Some(-3.0 * FRAC_PI_2))]
#[case("(2, 0)", "(0, 2)", "", "along Slice Guide", Some(FRAC_PI_2))]
#[case("(0, 2)", "(0, -2)", "", "along Slice Guide", None)]
#[case("(2, 0)", "(0, 3)", "", "", None)]
fn guided_arc_follows_the_supporting_circle_unless_bounded_by_along(
    #[case] start: &str,
    #[case] end: &str,
    #[case] direction: &str,
    #[case] bound: &str,
    #[case] sweep: Option<f64>,
) {
    let source = format!(
        "sketch slice
    point A, B, O, P, Q
    arc Slice = Guide from P to Q
    construction arc Guide = A -- B around O
    constrain
        Guide = (2, 0) -- (-2, 0) around (0, 0)
        P = {start}
        Q = {end}
        {direction}
        {bound}"
    );
    let (sketch, map) = geomera::parse_with_source_map(&source).unwrap();
    assert_eq!(map.constraints()[0].kind, geomera::ConstraintKind::ArcFrom);
    let report = solve(&sketch);
    if let Some(sweep) = sweep {
        assert_eq!(report.status, SolveStatus::Solved, "{report:?}");
        assert!(report.alternatives.is_empty());
        let geometry = report.geometry.unwrap();
        close(geometry.arcs[0].sweep, sweep);
        assert_eq!(geometry.arcs[0].center, geometry.arcs[1].center);
    } else {
        assert!(report.geometry.is_none(), "{report:?}");
    }
}

#[test]
fn guided_arc_chain_extends_in_the_direction_of_its_original_guide() {
    let geometry = feasible(
        "sketch guide_chain
    point A, B, O, P, Q
    arc Extended = Trim from A to Q
    construction arc Trim = Guide from A to P
    construction arc Guide = A -- B around O
    constrain
        Guide = (10, 0) -- (0, 10) around (0, 0)
        P = (6, 8)
        Q = (-10, 0)",
    );
    close(geometry.arcs[0].sweep, PI);
    close(geometry.arcs[1].sweep, 8.0_f64.atan2(6.0));
    close(geometry.arcs[2].sweep, FRAC_PI_2);
    assert!(geometry.arcs.iter().all(|arc| arc.center == 2));
}
