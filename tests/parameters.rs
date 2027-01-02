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

#[test]
fn one_scalar_grammar_drives_geometry_and_drawing() {
    let source = "sketch plate
    grid triangular / 2 triangular
    point A, B, C, D
    line Base = A -- B
    line Right = B -- C
    line Top = C -- D
    line Left = D -- A
    circle Bore
    constrain
        A = (-(width / 2), 0)
        B = (+width / 2, 0)
        C = (+width / 2, height)
        D = (-(width / 2), height)
        Bore = (0, (height / 2)) radius bore / 2
        disabled prefer A = (-3e1 mm, 0)
    reference span = Base.length
    render
        dimension (span) below (margin + 2 mm)
        hatch Base spacing spacing / 2 angle (angle - 5 deg)
    units cm
    param triangular = 1 cm
    param width = 8 cm
    param height = width / 2
    param bore = 1 cm
    param margin = width / 10
    param spacing = 4 mm
    param angle = 50 deg";
    let sketch = parse(source).unwrap();
    let grid = sketch.grid().unwrap();
    assert_eq!(grid.shape(), geomera::GridShape::Triangular);
    assert_eq!(grid.spacing(), 0.5);
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(report.degrees_of_freedom, Some(0));
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.profiles.len(), 1);
    assert_eq!(geometry.circles[0].radius, 0.5);
    let as_literal = source.replace("below (margin + 2 mm)", "below 1 cm");
    let literal = solve(&parse(&as_literal).unwrap()).geometry.unwrap();
    assert_eq!(
        geomera::render_svg(&geometry),
        geomera::render_svg(&literal)
    );
    assert_eq!(geometry.hatch_regions.len(), 1);
    assert!(!geomera::hatch_strokes(&geometry, 0.0).is_empty());

    let before = source.replace("    grid triangular / 2 triangular\n", "");
    let reordered =
        format!("{before}\n    grid triangular / 2 triangular\n    param unrelated = 7");
    let alternative = solve(&parse(&reordered).unwrap()).geometry.unwrap();
    assert_eq!(
        geomera::render_svg(&geometry),
        geomera::render_svg(&alternative)
    );
}

#[test]
fn an_affine_measurement_has_one_measured_value_and_a_scalar_factor() {
    let source = "sketch affine
    point A, B, C, D
    line Edge = A -- B
    line Gauge = C -- D
    param stretch = 3
    constrain
        A = origin
        angle(X, Edge) = 0
        Gauge = (0, 5) -- (10, 5)
        Edge.length = (stretch - 1) * distance(C, D) + 2 mm
        Edge.length >= (stretch + 1) / 2 * Gauge.length - 1 mm";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Solved);
    assert!((report.geometry.unwrap().points[1].position.x - 22.0).abs() < 1e-8);
}

#[test]
fn point_initializers_keep_identity_and_lower_as_hard_placements() {
    let source = "sketch triangle
    point A = origin
    point B = (1 cm, 0)
    point C = (0, 10)
    point Alias = A
    construction point M = midpoint(Base.start, Base.end)
    point O = Hole.center
    line Base = A -- B
    line Right = B -- C
    line Left = C -- Alias
    circle Hole
    constrain
        Hole.center = (2, 2)
        Hole.radius = 1";
    let (sketch, map) = parse_with_source_map(source).unwrap();
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved);
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.point_vertices[0], geometry.point_vertices[3]);
    assert_ne!(geometry.point_vertices[0], geometry.point_vertices[4]);
    assert_eq!(geometry.profiles.len(), 1);
    assert!((geometry.points[4].position.x - 5.0).abs() < 1e-8);
    assert!((geometry.points[5].position.x - 2.0).abs() < 1e-8);
    let row = source.lines().nth(5).unwrap();
    let base = row.find("Base.start").unwrap();
    assert_eq!(map.entity_at(5, base), Some(geomera::SourceEntity::Line(0)));
    let midpoint = map.constraint_at(5, base..base + 4).unwrap();
    assert_eq!(midpoint.kind, geomera::ConstraintKind::Midpoint);
    assert!(!midpoint.soft && !midpoint.disabled);

    let independent = source.replace("point Alias = A", "point Alias = (0, 0)");
    let coincident_positions = solve(&parse(&independent).unwrap()).geometry.unwrap();
    assert!(coincident_positions.point_vertices.is_empty());
    let a = coincident_positions.points[0].position;
    let alias = coincident_positions.points[3].position;
    assert!((a.x - alias.x).hypot(a.y - alias.y) < 1e-8);
    assert!(
        coincident_positions
            .profiles
            .iter()
            .all(|profile| profile.holes.is_empty())
    );
}

#[test]
fn fixed_and_rigid_poses_share_arithmetic_and_keep_their_distinct_freedom() {
    let source = "sketch poses
    param size = 1 cm
    point A, B, O, U, V, P
    arc Cap = A -- B around O
    line Edge = U --- V
    circle Hole
    constrain
        Cap = ((size / 2), 0) -- (0, size / 2) around (0, 0)
        Edge = (0, -size) -- (size, -size)
        rigid
            P = (3e0 mm + 1 mm, --2)
            Hole.center = (size / 2, 1)
            Hole.diameter = size / (1 + 1)";
    let report = solve(&parse(source).unwrap());
    assert_eq!(report.status, SolveStatus::Underdetermined);
    assert_eq!(report.degrees_of_freedom, Some(3));
    let geometry = report.geometry.unwrap();
    assert_eq!(geometry.points[0].position.x, 5.0);
    assert!((geometry.circles[0].radius - 2.5).abs() < 1e-7);
}

#[rstest]
#[case("grid 4 deg", "expected a length")]
#[case("grid 1 - 2", "dimensions must be at least")]
#[case("grid (2 + 3 triangular", "expected ')'")]
#[case("point P = ((2 + 3), 4, 5)", "unexpected ','")]
#[case("point P = (1, 2 deg)", "expected a length")]
#[case("point P = midpoint(A, midpoint(A, B))", "expected midpoint")]
#[case("point P = intersection(A)", "expected 'intersection")]
#[case(
    "spline S = controls A, B, C degree 5 / 2 weights 1, 1, 1 knots 0, 0, 0, 1, 1, 1",
    "integer"
)]
#[case(
    "spline S = controls A, B, C degree 2 weights 1, 1 - 1, 1 knots 0, 0, 0, 1, 1, 1",
    "positive weight"
)]
#[case("render\n        hatch Edge angle 2 cm", "expected an angle")]
#[case("render\n        hatch Edge spacing 0 mm", "spacing must be positive")]
#[case(
    "render\n        hatch Edge angle 3 deg angle 4 deg",
    "duplicate hatch angle"
)]
#[case(
    "render\n        dimension Edge.length below 1 deg",
    "expected a length"
)]
#[case(
    "render\n        dimension Edge.length below 2 - 3",
    "offset must be positive"
)]
#[case(
    "constrain\n        Edge.length = (2 mm) * Edge.length",
    "expected a unitless number"
)]
fn value_errors_report_their_statement(#[case] statement: &str, #[case] message: &str) {
    let source =
        format!("sketch invalid\n    point A, B, C\n    line Edge = A -- B\n    {statement}");
    let error = parse(&source).unwrap_err();
    assert_eq!(error.line, Some(source.lines().count()));
    assert!(error.message.contains(message), "{error}");
}

proptest::proptest! {
    #[test]
    fn tuple_arithmetic_matches_a_literal_in_the_same_units(x in -1000i32..1000, y in -1000i32..1000) {
        let literal = format!("sketch values\n    point P = ({x}, {y})");
        let value = format!(
            "sketch values\n    param both = ({x} + {y})\n    point P = ((both -- -{y}), -(-({y} * 2)) / 2)"
        );
        let position = |source| solve(&parse(source).unwrap()).geometry.unwrap().points[0].position;
        proptest::prop_assert_eq!(position(&literal), position(&value));
    }
}

#[test]
fn completion_offers_values_and_qualifiers_at_expression_boundaries() {
    use geomera::{CompletionIndex, CompletionQuery, SourceCompletion};

    let start = "sketch complete
    param pitch = 5
    param weights = 1
    point A, B, C
    line Edge = A -- B
";
    let invalid = "    A = (pi";
    let partial = format!("{start}{invalid}");
    let index = CompletionIndex::from_source(&partial);
    assert!(
        CompletionQuery::at(invalid, invalid.len())
            .unwrap()
            .complete(&index, partial.lines().count() - 1)
            .is_none()
    );
    assert!(parse(&format!("{start}    A = (pitch, 0)")).is_err());
    let cases = [
        ("    grid pitch / ", "pitch", " triangular"),
        ("    units m\n    grid 2e8 m ", "triangular", ""),
        ("    grid (pitch / 2) ", "triangular", ""),
        ("    param size = -", "pitch", ""),
        ("    point intersection = ", "intersection", "(X, Y)"),
        ("    point M = ", "midpoint", "(A, B)"),
        ("    construction point M = midpoint(A, ", "B", ")"),
        ("    point Q = ((pitch / ", "pitch", "), 0)"),
        (
            "    spline S = controls A, B, C degree 1 + ",
            "weights",
            " weights 1, 1, 1 knots 0, 0, 0, 1, 1, 1",
        ),
        (
            "    spline S = controls A, B, C degree 1 + weights ",
            "weights",
            " 1, 1, 1 knots 0, 0, 0, 1, 1, 1",
        ),
        (
            "    spline S = controls A, B, C degree 2 weights 1, (weights / ",
            "weights",
            "), 1 knots 0, 0, 0, 1, 1, 1",
        ),
        (
            "    render\n        hatch Edge angle (45 deg - 5 deg) ",
            "spacing",
            " 1 mm",
        ),
        (
            "    render\n        hatch Edge angle 45 deg spacing pitch / ",
            "pitch",
            "",
        ),
        (
            "    render\n        dimension Edge.length below (2 * ",
            "pitch",
            ")",
        ),
        (
            "    constrain\n        Edge.length = distance(A, B) + ",
            "pitch",
            "",
        ),
        (
            "    param distance = 5\n    constrain\n        Edge.length = 2 * distance + ",
            "pitch",
            "",
        ),
        (
            "    constrain\n        Edge.length = (pitch + 1) * ",
            "distance(",
            "A, B)",
        ),
    ];
    // Exercise both the partial source and the actual parser accepting the suggested token.
    for (row, expected, suffix) in cases {
        let partial = format!("{start}{row}");
        let line = partial.lines().last().unwrap();
        let index = CompletionIndex::from_source(&partial);
        let completion = CompletionQuery::at(line, line.len())
            .unwrap()
            .complete(&index, partial.lines().count() - 1)
            .unwrap_or_else(|| panic!("no completion for {row:?}"));
        let names = match completion {
            SourceCompletion::Point(c) => c
                .items
                .into_iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>(),
            SourceCompletion::Constraint(c) => c.items.into_iter().map(|(name, _)| name).collect(),
            SourceCompletion::Declaration(c) => c.items.into_iter().map(|(name, _)| name).collect(),
        };
        assert!(
            names.iter().any(|name| name == expected),
            "{row:?}: {names:?}"
        );
        let complete = format!("{partial}{expected}{suffix}");
        parse(&complete).unwrap_or_else(|error| panic!("{complete}: {error}"));
    }
}

#[test]
fn highlighting_treats_contextual_words_as_names_inside_expressions() {
    use geomera::{SourceHighlight, source_highlights};
    for (row, expected) in [
        ("    grid 2e8 m triangular", vec!["grid", "triangular"]),
        (
            "    grid triangular / 2 triangular",
            vec!["grid", "triangular"],
        ),
        (
            "        hatch Base angle (spacing - 1 deg) spacing spacing / 2",
            vec!["hatch", "angle", "spacing"],
        ),
        (
            "    spline S = controls A, B, C degree (weights + 1) weights 1, knots, 1 knots 0, 0, 0, 1, 1, 1",
            vec!["controls", "degree", "weights", "knots"],
        ),
        ("    point M = midpoint(A, B)", vec!["midpoint"]),
    ] {
        let keywords: Vec<_> = source_highlights(row)
            .filter_map(|highlight| match highlight {
                SourceHighlight::Keyword(bytes) => Some(&row[bytes]),
                _ => None,
            })
            .collect();
        assert_eq!(keywords, expected, "{row}");
    }
}

#[test]
fn an_oversized_spline_coefficient_list_reports_its_count() {
    let source = format!(
        "sketch knots\n    point A, B, C\n    spline S = controls A, B, C degree 2 weights 1, 1, 1 knots {}0",
        "0, ".repeat(20_000)
    );
    let error = parse(&source).unwrap_err();
    assert_eq!(error.line, Some(3));
    assert!(error.message.contains("nondecreasing knots"));
}

#[test]
fn circle_diameter_references_offer_automatic_placement_only() {
    use geomera::{CompletionIndex, CompletionQuery, SourceCompletion};
    let sketch = "sketch choices
    param margin = 4
    circle H
    reference bore = H.diameter
    render
        dimension (bore) ";
    let row = sketch.lines().count() - 1;
    let line = sketch.lines().last().unwrap();
    let index = CompletionIndex::from_source(sketch);
    let Some(SourceCompletion::Constraint(completion)) = CompletionQuery::at(line, line.len())
        .unwrap()
        .complete(&index, row)
    else {
        panic!("missing dimension completion");
    };
    assert!(completion.items.is_empty());
    assert!(parse(sketch).is_ok());
}

#[test]
fn initialized_intersection_retains_both_branches_and_a_shared_source_row() {
    let source = "sketch crossing
    units cm
    point A = (-size, 0)
    point B = (size, 0)
    construction line at = A --- B
    point P = intersection(at, Ring)
    circle Ring
    constrain
        Ring = (0, 0) radius size / 2
        prefer P.x = size / 2
        disabled P = origin
    param size = 20 mm";
    let (sketch, map) = parse_with_source_map(source).unwrap();
    let report = solve(&sketch);
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(report.degrees_of_freedom, Some(0));
    assert_eq!(report.alternatives.len(), 1);
    let x = |branch| report.branch_geometry(branch).unwrap().points[2].position.x;
    assert!((x(0) - 1.0).abs() < 1e-8);
    assert!((x(1) + 1.0).abs() < 1e-8);
    let crossing = map
        .constraints()
        .iter()
        .filter(|row| row.statement.line == 5)
        .collect::<Vec<_>>();
    assert_eq!(crossing.len(), 1);
    assert_eq!(crossing[0].kind, geomera::ConstraintKind::Incidence);
    assert_eq!(crossing[0].entities.len(), 3);
}
