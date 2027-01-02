mod support;

use geomera::{
    BRACKET, Bounds, DimensionId, DimensionViewport, Position, SolveStatus, SourceEntity,
    dimension_drawings, parse, parse_with_source_map, preview_dimension_drawings, render_dxf,
    render_svg, solve,
};
use rstest::rstest;
use support::{solve_source, solved};

#[rstest]
#[case("", 0)]
#[case("    render\n        dimensions on\n", 5)]
#[case("    render\n        dimension AB.length\n", 1)]
#[case("    render\n        dimensions on\n        dimension AB.length\n", 1)]
#[case("    render\n        dimensions off\n        dimension AB.length\n", 0)]
#[case("    render\n        dimension AB.length\n        dimensions off\n", 0)]
#[case(
    "    render\n        dimensions on\n        dimension AB.length\n    render\n        dimensions on\n",
    1
)]
fn rows_select_dimensions_and_the_toggle_controls_visibility(
    #[case] render: &str,
    #[case] count: usize,
) {
    let source = BRACKET.split("    render").next().unwrap();
    let source = format!("{source}{render}");
    let result = solve_source(&source);
    let geometry = result.geometry.unwrap();
    assert_eq!(result.degrees_of_freedom, Some(0));
    assert_eq!(result.alternatives.len(), 3);
    assert_eq!(
        dimension_drawings(&geometry, 1.0, |_| (4.0, 1.0)).len(),
        count
    );
    assert_eq!(
        geometry.dimension_annotations.len(),
        usize::from(render.contains("dimension AB.length"))
    );
}

#[rstest]
#[case("dimensions", "on", "off", "")]
#[case("dimensions", "off", "on", "    render\n")]
#[case("construction", "on", "off", "    render\n")]
#[case("construction", "off", "on", "")]
fn opposing_render_switches_report_both_settings(
    #[case] option: &str,
    #[case] first: &str,
    #[case] second: &str,
    #[case] block: &str,
) {
    let source = format!(
        "sketch toggles\n    render\n        {option} {first}\n{block}        {option} {second}\n"
    );
    let error = parse(&source).unwrap_err();
    assert_eq!(error.line, Some(source.lines().count()));
    assert_eq!(
        error.message,
        format!("'{option} {second}' conflicts with '{option} {first}' on line 3.")
    );
}

#[test]
fn explicit_dimensions_resolve_forward_and_keyword_named_operands() {
    let source = "sketch placements
    render
        dimension above.length above
        dimension projection(left, B, X) below
        dimension H.radius
    point A, B, left
    line above = B -- A
    circle H
    constrain
        A = (0, 0)
        B = (10, 0)
        left = (13, 3)
        H = (4, 8) radius 2
";
    let geometry = solved(source);
    let drawings = dimension_drawings(&geometry, 1.0, |_| (4.0, 1.0));
    let [length, distance, radius] = drawings.as_slice() else {
        panic!("unexpected dimensions");
    };
    assert_eq!(length.label, "10 mm");
    assert!(length.anchor.y > 0.0);
    assert_eq!(distance.label, "-3 mm");
    assert!(distance.anchor.y < 3.0);
    assert_eq!(radius.label, "R2 mm");
}

#[test]
fn unsupported_operands_fail_on_the_annotation_row() {
    let setup = "sketch invalid
    point A, B, O
    arc Cap = A -- B around O
    circle H
    render
";
    for row in [
        "dimension Cap.length",
        "dimension H.radius above",
        "dimension distance(A)",
    ] {
        let error = parse(&format!("{setup}        {row}")).unwrap_err();
        assert_eq!(error.line, Some(6));
    }
}

#[test]
fn a_zero_projection_displays_unsigned_zero() {
    let source = "sketch zero_projection
    point A, B, C, D
    construction line Axis = C -- D
    constrain
        A = (0, 1)
        B = origin
        Axis = (1, 0) -- (0, 0)
    render
        dimension projection(A, B, Axis)
";
    let geometry = solved(source);
    let drawings = dimension_drawings(&geometry, 1.0, |_| (4.0, 1.0));
    assert_eq!(drawings[0].label, "0 mm");
}

#[rstest]
#[case("", false)]
#[case("        Cap.sweep = 270\n", true)]
fn contact_annotations_respect_the_selected_arc_direction_and_explicit_support(
    #[case] sweep: &str,
    #[case] clockwise: bool,
) {
    let source = "sketch contact
    point A, B, O, L, R, P
    arc Cap = A -- B around O
    line Edge = L -- R
    constrain
        Cap = (4, 0) -- (0, 4) around (0, 0)
        Edge = (-5, 0) -- (5, 0)
        P = (-4, 0)
";
    let source = format!("{source}{sweep}");
    let baseline = solve_source(&source);
    let source = format!(
        "{source}    render\n        dimension angle(Edge, Cap, P)\n        dimension angle(Edge, Cap.support, P)"
    );
    let result = solve_source(&source);
    assert_eq!(result.degrees_of_freedom, baseline.degrees_of_freedom);
    assert!(result.alternatives.is_empty());
    assert!(baseline.alternatives.is_empty());
    let geometry = result.geometry.as_ref().unwrap();
    assert_eq!(geometry.arcs[0].sweep < 0.0, clockwise);
    let bounds = Bounds {
        min: Position { x: -30.0, y: -30.0 },
        max: Position { x: 30.0, y: 30.0 },
    };
    let (drawings, hidden) = preview_dimension_drawings(
        geometry,
        0.25,
        DimensionViewport {
            canvas: bounds,
            labels: bounds,
        },
        |_| (1.2, 0.25),
    );
    assert_eq!(hidden, 0);
    assert_eq!(drawings.len(), if clockwise { 2 } else { 1 });
    for drawing in drawings {
        assert_eq!(drawing.label, if clockwise { "-90°" } else { "90°" });
        assert_eq!(drawing.arc.unwrap().center, Position { x: -4.0, y: 0.0 });
    }
}

#[test]
fn contact_annotations_link_matching_constraint_and_point_references() {
    let source = "sketch joint
    point A, B, at
    line Edge = A -- B
    circle H
    constrain
        Edge = (-4, 0) -- (4, 0)
        H = (0, 0) radius 2
        at = (2, 0)
        angle(Edge, H, at) = -90
    render
        dimension angle(Edge, H, at)
";
    let (sketch, map) = parse_with_source_map(source).unwrap();
    let dimension = map.dimension(DimensionId::Annotation(11)).unwrap();
    assert_eq!(dimension.target.as_ref().unwrap().literal, Some(-90.0));
    assert_eq!(
        dimension.entities,
        [
            SourceEntity::Line(0),
            SourceEntity::Circle(0),
            SourceEntity::Point(2)
        ]
    );
    let geometry = solve(&sketch).geometry.unwrap();
    let drawing = &dimension_drawings(&geometry, 0.25, |_| (1.2, 0.25))[0];
    assert_eq!(drawing.label, "-90°");
    assert_eq!(drawing.arc.unwrap().center, Position { x: 2.0, y: 0.0 });
}

#[test]
fn only_line_support_extends_a_contact_beyond_the_segment() {
    let source = "sketch extensions
    point A, B, P
    line Edge = A -- B
    constrain
        Edge = (0, 2) -- (1, 1)
        P = (2, 0)
    render
        dimension angle(Edge, X, P)
        dimension angle(Edge.support, X, P)
";
    let geometry = solved(source);
    let drawings = dimension_drawings(&geometry, 0.25, |_| (1.2, 0.25));
    assert_eq!(drawings.len(), 1);
    assert_eq!(drawings[0].id, DimensionId::Annotation(9));
    assert_eq!(drawings[0].label, "-45°");
}

#[test]
fn contact_tolerance_scales_with_small_geometry() {
    let source = "sketch small_contact
    point A, B, P
    line Tiny = A -- B
    constrain
        Tiny = (0, 0) -- (0.00000002, 0)
        P = (0, 0.00000002)
    render
        dimension angle(Tiny, Y, P)
        dimension angle(Tiny, Y, A)
";
    let geometry = solved(source);
    let drawings = dimension_drawings(&geometry, 1e-9, |_| (5e-9, 1e-9));
    assert_eq!(drawings.len(), 1);
    assert_eq!(drawings[0].id, DimensionId::Annotation(9));
}

#[test]
fn labels_distinguish_reference_measurements_and_unmet_targets() {
    let geometry = solved(include_str!("../examples/dimension-targets.geom"));
    let drawings = dimension_drawings(&geometry, 0.4, |label| (label.len() as f64 * 0.19, 0.4));
    let labels: Vec<_> = drawings
        .iter()
        .map(|drawing| drawing.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "Target 14 mm / measured 12 mm",
            "5 mm",
            "Target R3 mm / measured R2 mm"
        ]
    );
    assert_eq!(
        drawings[1].label_description().as_deref(),
        Some("Reference measurement · 5 mm")
    );
    let svg = render_svg(&geometry);
    assert!(svg.contains(
        "<desc>Preference · Target 14 mm / measured 12 mm. Reference measurement · 5 mm."
    ));
    assert!(svg.contains(">Target R3 mm / measured R2 mm</text>"));
    assert!(render_dxf(&geometry).contains("Target 14 mm / measured 12 mm"));
}

#[test]
fn angle_expression_targets_follow_the_selected_branch() {
    let source = include_str!("../examples/linkage-branches.geom")
        .replace(
            "prefer Joint.y = 18",
            "prefer angle(X, Base) = angle(X, LeftArm)",
        )
        .replace(
            "dimension Base.length\n        dimension LeftArm.length",
            "dimension angle(X, Base)",
        );
    let report = solve_source(&source);
    assert_eq!(report.status, SolveStatus::Solved);
    assert_eq!(report.alternatives.len(), 1);
    for geometry in report.geometry.iter().chain(&report.alternatives) {
        let drawing = &dimension_drawings(geometry, 0.4, |_| (4.0, 0.4))[0];
        let target = if geometry.points[2].position.y > 0.0 {
            "-51.318°"
        } else {
            "51.318°"
        };
        assert_eq!(drawing.label, format!("Target {target} / measured 0°"));
    }
}

#[test]
fn solver_noise_on_zero_projection_does_not_create_a_second_value() {
    let source = "sketch zero_target
    point A, B
    line Edge = A -- B
    constrain
        A = origin
        Edge.length = 12
        projection(A, B, X) = 0
    render
        dimension projection(A, B, X)
";
    let geometry = solved(source);
    let drawing = &dimension_drawings(&geometry, 0.4, |_| (2.0, 0.4))[0];
    assert_eq!(drawing.label, "0 mm");
    assert_eq!(
        drawing.label_description().as_deref(),
        Some("Driving dimension · 0 mm")
    );
}

#[test]
fn fixed_dimensions_keep_shared_and_separate_baselines_across_zoom() {
    let source = "sketch offsets
    point A, B, C
    line Top = B -- A
    constrain
        Top = (24, 3) -- (0, 3)
        C = (42, 8)
    render
        dimension Top.length above 12
        dimension projection(B, C, X) above 12
        dimension projection(C, B, Y) right 20
";
    let geometry = solved(source);
    let bounds = Bounds {
        min: Position { x: -60.0, y: -60.0 },
        max: Position { x: 100.0, y: 100.0 },
    };
    for height in [0.2, 1.0, 2.5] {
        let (drawings, hidden) = preview_dimension_drawings(
            &geometry,
            height,
            DimensionViewport {
                canvas: bounds,
                labels: bounds,
            },
            |_| (height * 5.0, height),
        );
        assert_eq!(hidden, 0, "at text height {height}");
        let [length, horizontal, vertical] = drawings.as_slice() else {
            panic!("expected three dimensions")
        };
        assert_eq!(length.anchor.y, 15.0);
        assert_eq!(horizontal.anchor.y, 15.0);
        assert_ne!(length.anchor.x, horizontal.anchor.x);
        assert_eq!(vertical.anchor.x, 62.0);
    }
}

#[test]
fn fixed_zero_projection_uses_its_axis_and_parallel_side_is_diagnosed() {
    let source = "sketch projected
    point A, B
    line Edge = A -- B
    constrain
        Edge = (2, 0) -- (2, 8)
    render
        dimension projection(A, B, X) above 12
        dimension Edge.length above 12
";
    let geometry = solved(source);
    let drawings = dimension_drawings(&geometry, 0.25, |_| (1.2, 0.25));
    let [zero] = drawings.as_slice() else {
        panic!("expected only the zero projection")
    };
    assert_eq!(zero.label, "0 mm");
    assert_eq!(zero.anchor.y, 12.0);
    let svg = geomera::render_svg_with_diagnostics(&geometry);
    assert!(svg.data.contains(">0 mm</text>"));
    let [diagnostic] = svg.diagnostics.as_slice() else {
        panic!("expected one placement failure")
    };
    assert_eq!(diagnostic.code, "dimension_placement");
    assert_eq!(diagnostic.line, Some(8));
}

#[rstest]
#[case("dimension Edge.length above 0")]
#[case("dimension Edge.length above -2")]
#[case("dimension Edge.length 12")]
#[case("dimension H.radius above 12")]
fn invalid_fixed_dimensions_are_rejected_on_the_render_row(#[case] row: &str) {
    let source = format!(
        "sketch invalid\n    point A, B\n    line Edge = A -- B\n    circle H\n    render\n        {row}"
    );
    assert_eq!(parse(&source).unwrap_err().line, Some(6));
}

#[test]
fn section_diameters_keep_projected_placement_and_show_unsigned_values() {
    let source = "sketch section
    point A, B
    constrain
        A = (2, 12)
        B = (6, 0)
        prefer projection(A, B, Y) = -14
    render
        dimension diameter(A, B, Y) right 6
        dimension diameter(B, A, Y) right 6
";
    let (sketch, map) = parse_with_source_map(source).unwrap();
    let solved = solve(&sketch);
    assert_eq!(solved.degrees_of_freedom, Some(0));
    let geometry = solved.geometry.unwrap();
    let drawings = dimension_drawings(&geometry, 0.25, |text| (text.len() as f64 * 0.15, 0.25));
    let [forward, reverse] = drawings.as_slice() else {
        panic!("expected two diameter spans")
    };
    assert_eq!(forward.label, "Target Ø14 mm / measured Ø12 mm");
    assert_eq!(reverse.label, "Ø12 mm");
    assert_eq!(forward.anchor.x, 8.0);
    assert_eq!(reverse.anchor.x, 12.0);
    let source = map.dimension(forward.id).unwrap();
    assert_eq!(source.target.as_ref().unwrap().literal, Some(-14.0));
    assert!(map.dimension(reverse.id).unwrap().target.is_none());
    assert!(render_dxf(&geometry).contains("Target %%c14 mm / measured %%c12 mm"));
}

#[test]
fn aligned_section_diameters_reuse_reversed_distance_targets() {
    let source = "sketch aligned
    point A, B
    constrain
        A = (0, 0)
        B = (8, 0)
        distance(A, B) = 8
    render
        dimension diameter(B, A) above
";
    let (sketch, map) = parse_with_source_map(source).unwrap();
    let geometry = solve(&sketch).geometry.unwrap();
    let drawing = &dimension_drawings(&geometry, 0.25, |_| (1.2, 0.25))[0];
    assert_eq!(drawing.label, "Ø8 mm");
    assert_eq!(
        map.dimension(drawing.id)
            .unwrap()
            .target
            .as_ref()
            .unwrap()
            .literal,
        Some(8.0)
    );
    assert!(render_svg(&geometry).contains(">Ø8 mm</text>"));
    assert!(parse(&source.replace("distance(A, B) = 8", "diameter(A, B) = 8")).is_err());
}

#[test]
fn signed_measurement_forms_share_constraints_references_and_dimensions() {
    let source = "sketch signed_dimensions
    point A, B, P
    line Rail = A -- B
    reference clearance = offset(P, Rail)
    reference reach = projection(A, P, X)
    constrain
        Rail = (0, 0) -- (10, 0)
        offset(P, Rail) = -5
        projection(A, P, X) = 2 * offset(P, Rail) + 14
    render
        dimension offset(P, Rail) left
        dimension projection(A, P, X) below";
    let geometry = solved(source);
    assert!((geometry.reference_measurements[0].value.unwrap() + 5.0).abs() < 1e-6);
    assert!((geometry.reference_measurements[1].value.unwrap() - 4.0).abs() < 1e-6);
    let drawings = dimension_drawings(&geometry, 0.4, |_| (4.0, 0.4));
    let labels: Vec<_> = drawings
        .iter()
        .map(|drawing| drawing.label.as_str())
        .collect();
    assert_eq!(labels, ["-5 mm", "4 mm"]);
}
