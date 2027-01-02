use geomera::{DimensionId, SolveStatus, dimension_drawings, parse, parse_with_source_map, solve};
use rstest::rstest;

#[test]
fn forward_parameters_drive_geometry_in_sketch_units() {
    let source = "sketch inputs
    param hole = width/8
    param quarter = 90 deg
    point A, B
    line Edge = A -- B
    circle H
    constrain
        A = origin
        angle(X, Edge) = quarter
        Edge.length = width
        H.center = A
        H.diameter = hole
    param width = 80 mm
    units cm
";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    assert!((geometry.points[1].position.y + 8.0).abs() < 1e-8);
    assert!(geometry.points[1].position.x.abs() < 1e-8);
    assert!((geometry.circles[0].radius - 0.5).abs() < 1e-8);
}

#[test]
fn bare_parameters_follow_the_target_units_and_support_compact_arithmetic() {
    let source = "sketch compact
    point A, B, C, D
    line Edge = A -- B
    line Ref = C -- D
    param width = 3+2*5
    param adjustment = -1
    param run = (width--adjustment)/2
    param factor = 2
    constrain
        A = origin
        angle(X, Edge) = 0
        Edge.length = factor*Ref.length+run-1
        Ref = (0, 10) -- (run, 10)
    units cm";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    assert!((geometry.points[1].position.x - 17.0).abs() < 1e-8);
    assert!((geometry.points[3].position.x - 6.0).abs() < 1e-8);
}

#[test]
fn forward_dependency_depth_is_independent_of_parentheses_and_declaration_order() {
    let parentheses = 24;
    let mut definitions: Vec<_> = (0..191)
        .map(|index| {
            format!(
                "    param p{index} = {}p{}{}+1",
                "(".repeat(parentheses),
                index + 1,
                ")".repeat(parentheses),
            )
        })
        .collect();
    definitions.push("    param p191 = 1".into());
    let geometry = |definitions: &[String]| {
        let source = format!(
            "sketch chain\n{}\n    point A\n    constrain\n        A = (p0, 0)",
            definitions.join("\n"),
        );
        solve(&parse(&source).unwrap()).geometry.unwrap()
    };
    let forward = geometry(&definitions);
    definitions.reverse();
    assert_eq!(forward.points[0].position.x, 192.0);
    assert_eq!(
        forward.points[0].position,
        geometry(&definitions).points[0].position
    );
}

#[test]
fn parameter_driven_annotations_show_the_target_without_an_editable_literal() {
    let source = "sketch preferences
    param width = 14
    param turn = 235 deg
    point A, B
    line Edge = A -- B
    constrain
        Edge = (0, 0) -- (12, 0)
        prefer Edge.length = width
        prefer angle(X, Edge) = turn\u{2003} # angle λ
    render
        dimension Edge.length
        dimension angle(X, Edge)
";
    let (sketch, map) = parse_with_source_map(source).unwrap();
    let target = map
        .dimension(DimensionId::Annotation(11))
        .unwrap()
        .target
        .as_ref()
        .unwrap();
    assert!(target.literal.is_none());
    let target_text = &source.lines().nth(target.value.line).unwrap()[target.value.bytes.clone()];
    assert_eq!(target_text, "width");
    let angle = map
        .dimension(DimensionId::Annotation(12))
        .unwrap()
        .target
        .as_ref()
        .unwrap();
    let row = source.lines().nth(angle.value.line).unwrap();
    assert_eq!(&row[angle.value.bytes.clone()], "turn");
    assert_eq!(
        &row[angle.statement.bytes.clone()],
        "prefer angle(X, Edge) = turn"
    );
    assert_eq!(angle.literal, None);
    let from_literal = source.replace("prefer Edge.length = width", "prefer Edge.length = 14");
    let (_, literal_map) = parse_with_source_map(&from_literal).unwrap();
    let literal = literal_map
        .dimension(DimensionId::Annotation(11))
        .unwrap()
        .target
        .as_ref()
        .unwrap();
    assert_eq!(literal.literal, Some(14.0));

    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved);
    let drawings = dimension_drawings(&report.geometry.unwrap(), 0.4, |label| {
        (label.len() as f64 * 0.19, 0.4)
    });
    let labels: Vec<_> = drawings
        .iter()
        .map(|drawing| drawing.label.as_str())
        .collect();
    assert_eq!(
        labels,
        ["Target 14 mm / measured 12 mm", "Target 235° / measured 0°"]
    );
}

#[test]
fn parameter_coordinate_slots_cannot_redirect_an_in_place_edit_to_the_wrong_axis() {
    let source = "sketch positions
    param x = 7
    point A, B, C
    line Edge = B -- C
    constrain
        A = (x, 3)
        Edge = (x, 4) -- (5, x)
        A.x = x+1
";
    let (_, map) = parse_with_source_map(source).unwrap();
    let fragment = |point, axis| {
        let targets = map.point_position(point).unwrap();
        let position = if axis == 'x' { &targets.x } else { &targets.y };
        position
            .iter()
            .map(|target| {
                target
                    .literal
                    .as_ref()
                    .map(|span| &source.lines().nth(span.line).unwrap()[span.bytes.clone()])
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(fragment(0, 'x'), [None, None]);
    assert_eq!(fragment(0, 'y'), [Some("3")]);
    assert_eq!(fragment(1, 'x'), [None]);
    assert_eq!(fragment(1, 'y'), [Some("4")]);
    assert_eq!(fragment(2, 'x'), [Some("5")]);
    assert_eq!(fragment(2, 'y'), [None]);
}

#[rstest]
#[case("    param a = b\n    param b = a", 3, "a -> b -> a")]
#[case("    param a = a", 2, "a -> a")]
#[case("    param a = missing", 2, "unknown parameter 'missing'")]
#[case("    point Width\n    param a = Width", 3, "'Width' is an entity")]
#[case("    param A = 1\n    point A", 2, "already an entity name")]
#[case("    param a = 1\n    param a = 2", 3, "duplicate parameter 'a'")]
#[case("    param origin = 1", 2, "built-in sketch reference")]
#[case("    param a = 80 mm - 2", 2, "require matching units")]
#[case("    param a = 80 mm * 2 deg", 2, "one unitless operand")]
#[case("    param a = 1/0", 2, "cannot divide by zero")]
#[case("    param a = 1e9*2", 2, "within ±1e9")]
#[case("    param a = (1+2", 2, "expected ')'")]
fn invalid_definitions_identify_the_source_line(
    #[case] body: &str,
    #[case] line: usize,
    #[case] expected: &str,
) {
    let error = parse(&format!("sketch inputs\n{body}")).unwrap_err();
    assert_eq!(error.line, Some(line));
    assert!(error.message.contains(expected), "{error}");
}

#[rstest]
#[case("param width = 90 deg", "Edge.length = width", "expected a length")]
#[case("param width = 10 cm", "angle(X, Edge) = width", "expected an angle")]
#[case(
    "param width = 0",
    "Edge.length = width",
    "dimensions must be at least"
)]
#[case(
    "param width = -1",
    "distance(A, B) = width",
    "point distance must be nonnegative"
)]
#[case(
    "param width = 0",
    "Edge.length >= width",
    "dimensions must be at least"
)]
fn targets_preserve_dimension_validation(
    #[case] declaration: &str,
    #[case] constraint: &str,
    #[case] expected: &str,
) {
    let source = format!(
        "sketch invalid\n    {declaration}\n    point A, B\n    line Edge = A -- B\n    constrain\n        {constraint}"
    );
    let error = parse(&source).unwrap_err();
    assert_eq!(error.line, Some(6));
    assert!(error.message.contains(expected), "{error}");
}
