use geomera::{DimensionId, parse, parse_with_source_map, render_svg, solve};
use rstest::rstest;

const SETUP: &str = "sketch measurements
    point A, B, P
    line Rail = A -- B
    circle Hole
    constrain
        Rail = (0, 0) -- (10, 0)
        Hole = (5, 5) radius 2
        P = (3, -4)
";

#[rstest]
#[case("length Rail = 10", "Rail.length")]
#[case("Rail.length = length Rail", "Rail.length")]
#[case("distance P = 5", "distance(origin, P)")]
#[case("distance P Rail = -4", "offset(P, Rail)")]
#[case("distance P X = -4", "offset(P, X)")]
#[case("distance A P along X = 3", "projection(A, P, X)")]
#[case("projection A P along X = 3", "projection(A, P, X)")]
#[case("offset P from Rail = -4", "offset(P, Rail)")]
#[case("angle Rail = 0", "angle(X, Rail)")]
#[case("angle Rail X = 0", "angle(Rail, X)")]
#[case("angle Rail Hole at P = 0", "angle(Rail, Hole, P)")]
#[case("gap Rail Hole left = 3", "gap(Rail, Hole, left)")]
fn retired_constraints_report_a_replacement(#[case] row: &str, #[case] replacement: &str) {
    let source = format!("{SETUP}        {row}");
    let error = parse(&source).unwrap_err();
    assert_eq!(error.line, Some(9));
    assert!(error.message.contains(replacement), "{}", error.message);
}

#[rstest]
#[case("distance(A) = 5")]
#[case("distance(A B) = 5")]
#[case("distance(A, B,) = 10")]
#[case("distance(A, B, X) = 10")]
#[case("distance(A, Rail) = 10")]
#[case("angle(Rail) = 0")]
#[case("angle(Rail, X, P, B) = 0")]
#[case("offset(P, A) = 4")]
#[case("projection(A, P) = 3")]
#[case("gap(Rail, Hole, above) = 3")]
#[case("diameter(A, B) = 10")]
#[case("Hole.length = 5")]
#[case("Rail.length = distance(A, B) + distance(A, P)")]
fn rejects_bad_arity_operand_kind_and_solver_expression(#[case] row: &str) {
    let source = format!("{SETUP}        {row}");
    assert_eq!(parse(&source).unwrap_err().line, Some(9), "{row}");
}

#[test]
fn keyword_names_and_forward_references_have_lexically_defined_roles() {
    let front = "sketch names
    render
        dimension angle(angle, X)
        dimension (length) below
    reference length = angle.length
    constrain
        A = origin
        angle(X, angle) = 0
        angle.length = 2 * distance(origin, left) - 2 mm / 2
        left = (2, 0)
";
    let tail = "    point A, B, left
    line angle = A -- B
";
    let extra_line = "    point C, D
    line below = C -- D
    constrain
        below = (0, 5) -- (40, 5)
";
    let arc = "    point C, D, O
    arc below = C -- D around O
    constrain
        below = (1, 0) -- (0, 1) around (0, 0)
";
    for (declarations, expected) in [
        (tail.to_owned(), "dimension (length)"),
        (format!("{tail}{arc}"), "dimension (length)"),
        (format!("{tail}{extra_line}"), "dimension below.length"),
    ] {
        let source = format!("{front}{declarations}");
        let report = solve(&parse(&source).unwrap());
        let geometry = report.geometry.unwrap();
        assert!((geometry.reference_measurements[0].value.unwrap() - 3.0).abs() < 1e-8);
        assert!(render_svg(&geometry).contains(">(3 mm)</text>"));
        let legacy = source.replace("dimension (length) below", "dimension length below");
        let err = parse(&legacy).unwrap_err();
        assert_eq!(err.line, Some(4));
        assert!(err.message.contains(expected), "{}", err.message);
    }
}

#[test]
fn angle_named_parameter_and_call_can_share_a_statement() {
    let source = "sketch angle_parameter
    param angle = 20 deg
    point A, B
    line Rail = A -- B
    constrain
        A = origin
        angle(X, Rail) = angle + 5 deg
        Rail.length = 10
";
    let report = solve(&parse(source).unwrap());
    assert!(report.status.is_feasible());
    let tip = report.geometry.unwrap().points[1].position;
    assert!((tip.y + 10.0 * 25_f64.to_radians().sin()).abs() < 1e-8);
}

#[test]
fn graphical_comparisons_retain_original_source_bytes_for_edits() {
    let source = format!(
        "{SETUP}        prefer projection(A, P, X) = -2 # keep\n    render\n        dimension projection(A, P, X) below\n"
    );
    let (_, map) = parse_with_source_map(&source).unwrap();
    let target = map
        .dimension(DimensionId::Annotation(11))
        .unwrap()
        .target
        .as_ref()
        .unwrap();
    let span = &target.value;
    assert_eq!(
        &source.lines().nth(span.line).unwrap()[span.bytes.clone()],
        "-2"
    );
    let edited = source.replace("= -2 # keep", "= -3 # keep");
    let (_, map) = parse_with_source_map(&edited).unwrap();
    assert_eq!(
        map.dimension(DimensionId::Annotation(11))
            .unwrap()
            .target
            .as_ref()
            .unwrap()
            .literal,
        Some(-3.0)
    );
}
