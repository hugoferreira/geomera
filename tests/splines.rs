mod support;

use geomera::{SolveStatus, parse};
use rstest::rstest;
use support::{solve_source, solved};

const CUBIC: &str = include_str!("../examples/cubic-transition.geom");
const RATIONAL: &str = include_str!("../examples/rational-quarter-circle.geom");

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn a_cubic_has_the_expected_point_and_directed_derivative() {
    let geometry = solved(CUBIC);
    let midpoint = geometry.points[7].position;
    near(midpoint.x, 3.0);
    near(midpoint.y, 2.25);
    let tangent = geometry.curves[0].tangent_at(0.5);
    near(tangent.y / tangent.x, -0.25);
    assert_eq!(geometry.curves[0].bezier_spans().len(), 1);
}

#[test]
fn rational_incidence_uses_the_authored_knot_domain() {
    let source = RATIONAL
        .replace("0, 0, 0, 1, 1, 1", "2, 2, 2, 4, 4, 4")
        .replace("on P Rim at 0.5", "on P Rim at 3");
    let geometry = solved(&source);
    let midpoint = geometry.points[4].position;
    near(midpoint.x, 2.0_f64.sqrt());
    near(midpoint.y, 2.0_f64.sqrt());
    near(geometry.profiles[0].area(&geometry), std::f64::consts::PI);
    assert!(parse(&source.replace("at 3", "at 0.5")).is_err());
    let start = solved(&source.replace("at 3", "at 2")).points[4].position;
    let end = solved(&source.replace("at 3", "at 4")).points[4].position;
    near(start.x, 2.0);
    near(start.y, 0.0);
    near(end.x, 0.0);
    near(end.y, 2.0);
}

#[test]
fn inserting_an_interior_knot_preserves_the_rational_circle() {
    let declaration = RATIONAL
        .lines()
        .find(|line| line.starts_with("    spline Rim ="))
        .expect("rational gallery sketch declares its rim");
    let source = RATIONAL.replace("point O, A, B, C, P", "point O, A, B, D, C, P")
        .replace(declaration,
            "    spline Rim = controls A, B, D, C degree 2 weights 1, half_weight, half_weight, 1 knots 0, 0, 0, 0.5, 1, 1, 1")
        .replace("    point O", "    param half_weight = (1+w)/2
    point O")
        .replace("B = (2, 2)", "B = (2, 0.8284271247461902)
        D = (0.8284271247461902, 2)");
    let initial = solved(RATIONAL);
    let refined = solved(&source);
    assert_eq!(refined.curves[0].bezier_spans().len(), 2);
    for i in 0..=20 {
        let t = f64::from(i) / 20.0;
        let a = initial.curves[0].point_at(t);
        let b = refined.curves[0].point_at(t);
        near(a.x, b.x);
        near(a.y, b.y);
    }
}

#[rstest]
#[case("E = (7, -1)", "tangent", true)]
#[case("E = (7, -1)", "derivative", false)]
#[case("E = (5, 1)", "tangent", false)]
#[case("E = (6, 0)", "tangent", false)]
#[case("E = (8, -2)", "curvature", true)]
fn join_modes_distinguish_direction_speed_and_signed_curvature(
    #[case] handle: &str,
    #[case] mode: &str,
    #[case] feasible: bool,
) {
    let source = CUBIC
        .replace("E = (8, -2)", handle)
        .replace("Next derivative", &format!("Next {mode}"));
    assert_eq!(solve_source(&source).status.is_feasible(), feasible);
}

#[rstest]
#[case("Trim", 0.1, false)]
#[case("Trim.support", 0.1, true)]
#[case("Trim", 0.5, true)]
fn a_reversed_trim_and_its_support_share_the_same_knot_coordinates(
    #[case] curve: &str,
    #[case] t: f64,
    #[case] feasible: bool,
) {
    let source = format!(
        "sketch spline_trim
    point A, B, C, D, P, Q, R
    construction spline Guide = controls A, B, C, D
    spline Trim = Guide from Q to P
    constrain
        A = origin
        B = (2, 4)
        C = (4, 2)
        D = (6, 0)
        on P Guide at 0.25
        on Q Guide at 0.75
        on R {curve} at {t}"
    );
    let report = solve_source(&source);
    assert_eq!(report.status.is_feasible(), feasible, "{report:?}");
    if let Some(geometry) = report.geometry {
        near(geometry.curves[1].point_at(0.0).x, 4.5);
        near(geometry.curves[1].point_at(1.0).x, 1.5);
        assert!(geometry.curves[1].tangent_at(0.5).x < 0.0);
    }
}

#[rstest]
#[case("weights 1, 0, 1", "knots 0, 0, 0, 1, 1, 1")]
#[case("weights 1, 1", "knots 0, 0, 0, 1, 1, 1")]
#[case("weights 1, 1, 1", "knots 0, 0, 0, 1, 0, 1")]
#[case("weights 1, 1, 1", "knots 0, 0, 0, 0, 0, 0")]
#[case("weights 1, 1, 1", "knots -1e308, -1e308, -1e308, 1e308, 1e308, 1e308")]
fn invalid_rational_data_is_diagnosed_at_the_declaration(
    #[case] weights: &str,
    #[case] knots: &str,
) {
    let source = format!(
        "sketch invalid
    point A, B, C
    spline S = controls A, B, C degree 2 {weights} {knots}"
    );
    assert_eq!(parse(&source).unwrap_err().line, Some(3));
}

#[test]
fn trimming_at_a_self_intersection_reports_ambiguous_parameters() {
    let source = "sketch ambiguous_trim
    point A, B, C, D, P
    construction spline Guide = controls A, B, C, D
    spline Rim = Guide from P to D
    constrain
        A = origin
        B = (3, 3)
        C = (-2, 3)
        D = (1, 0)
        P = (0.5, 0.5625)";
    let report = solve_source(source);
    assert!(!report.status.is_feasible());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == "ambiguous_trim" && d.line == Some(4))
    );
}

#[test]
fn an_interior_corner_has_no_single_contact_tangent() {
    let source = "sketch kink
    point A, B, C, U, V
    spline Bend = controls A, B, C degree 1 weights 1, 1, 1 knots 0, 0, 0.5, 1, 1
    line Edge = U -- V
    constrain
        A = origin
        B = (1, 0)
        C = (1, 1)
        Edge = (1, -1) -- (1, 1)
        tangent Edge Bend at B";
    assert!(!solve_source(source).status.is_feasible());

    let source = source
        .replace(
            "    line Edge",
            "    spline Upright = Bend from B to C
    line Edge",
        )
        .replace("Edge Bend at B", "Edge Upright at B");
    assert_eq!(solve_source(&source).status, SolveStatus::Solved);
}

#[test]
fn tangent_continuity_is_independent_of_knot_domain_scale() {
    let source = "sketch scaled_knots
    point A, J, B
    spline First = controls A, J degree 1 weights 1, 1 knots 0, 0, 1000000000, 1000000000
    spline Next = controls J, B degree 1 weights 1, 1 knots 0, 0, 1, 1
    constrain
        A = origin
        J = (0.25, 0)
        B = (0.5, 0)
        smooth First Next tangent";
    assert_eq!(solve_source(source).status, SolveStatus::Solved);
    let derivative = source.replace("Next tangent", "Next derivative");
    assert!(!solve_source(&derivative).status.is_feasible());
}

#[test]
fn clustered_knots_keep_different_trim_parameters_distinct() {
    let source = "sketch clustered_trim
    point A, B, C, D
    construction spline Guide = controls A, B, A, C, D degree 1 weights 1, 1, 1, 1, 1 knots 0, 0, 0.00000001, 0.00000002, 0.00000003, 1, 1
    spline Trim = Guide from A to C
    constrain
        A = origin
        B = (1, 0)
        C = (0, 1)
        D = (1, 1)";
    let report = solve_source(source);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| item.code == "ambiguous_trim")
    );
}

#[test]
fn extreme_weights_cannot_create_nonfinite_geometry() {
    let error = parse(
        "sketch extreme
    point A, B
    spline Edge = controls A, B degree 1 weights 5e-324, 1 knots 0, 0, 1, 1",
    )
    .unwrap_err();
    assert!(error.message.contains("precision"), "{error}");
}

#[test]
fn spline_modifier_spellings_remain_available_as_names() {
    let source = "sketch contextual
    point degree, B, C, D
    spline controls = controls degree, B, C, D
    spline Part = controls from degree to D
    constrain
        degree = origin
        B = (2, 4)
        C = (4, 2)
        D = (6, 0)";
    let geometry = solved(source);
    near(geometry.curves[1].point_at(1.0).x, 6.0);
}

#[test]
fn a_tiny_knot_domain_does_not_turn_an_interior_contact_into_an_endpoint() {
    let source = "sketch small_domain
    point A, B, C, P, U, V
    spline Bend = controls A, B, C degree 1 weights 1, 1, 1 knots 0, 0, 5e-15, 1e-14, 1e-14
    line Edge = U -- V
    constrain
        A = origin
        B = (1, 0)
        C = (1, 1)
        P = (1, 0.5)
        Edge = (1, 0) -- (1, 1)
        tangent Edge Bend at P";
    assert_eq!(solve_source(source).status, SolveStatus::Solved);
}

#[test]
fn explicit_knots_can_start_with_signed_literals() {
    let source = "sketch negative_knots
    point A, B, P
    spline Edge = controls A, B degree 1 weights +1, 1 knots -2, -2, -1, -1
    constrain
        A = origin
        B = (4, 0)
        on P Edge at -1.5";
    let report = solve_source(source);
    assert!(report.status.is_feasible(), "{report:?}");
    near(report.geometry.unwrap().points[2].position.x, 2.0);
}

#[test]
fn explicit_endpoint_parameters_do_not_hide_an_ambiguous_trim() {
    let source = "sketch crossing_trim
    point A, B, C, D, P, Q
    construction spline Guide = controls A, B, C, D degree 1 weights 1, 1, 1, 1 knots 0, 0, 0.25, 0.75, 1, 1
    spline Rim = Guide from P to Q
    constrain
        A = (-1, -1)
        B = (1, 1)
        C = (-1, 1)
        D = (1, -1)
        on P Guide at 0.125
        on Q Guide at 0.5
        P = origin
        Q = (0, 1)";
    let report = solve_source(source);
    assert!(!report.status.is_feasible());
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| item.code == "ambiguous_trim"),
        "{report:?}"
    );
}

#[test]
fn public_curve_shapes_support_degrees_above_the_sketch_limit() {
    use geomera::{CurveShape, Position, SolvedCurve};

    let degree = 10;
    let curve = SolvedCurve {
        name: "Straight spline".into(),
        construction: false,
        endpoints: None,
        shape: CurveShape::Spline {
            degree,
            controls: (0..=degree)
                .map(|index| Position {
                    x: index as f64,
                    y: 2.0 * index as f64,
                })
                .collect(),
            weights: vec![1.0; degree + 1],
            knots: [vec![0.0; degree + 1], vec![1.0; degree + 1]].concat(),
            start: 0.75,
            end: 0.25,
        },
    };

    let middle = curve.point_at(0.5);
    near(middle.x, 5.0);
    near(middle.y, 10.0);
    let tangent = curve.tangent_at(0.5);
    assert!(tangent.x < 0.0);
    near(tangent.y / tangent.x, 2.0);
    let bounds = curve.bounds();
    near(bounds.min.x, 2.5);
    near(bounds.max.y, 15.0);
    near(curve.length(), 5.0 * 5.0_f64.sqrt());
    assert_eq!(curve.polyline(1e-8).len(), 2);
    near(curve.parameter_near(middle, true).unwrap(), 0.5);
}
